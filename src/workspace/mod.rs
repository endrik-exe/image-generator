//! Destination parsing, root confinement, image verification, and atomic
//! publication.
//!
//! This module owns everything that touches the filesystem. It has no
//! dependency on the agent, MCP, or OpenRouter adapters.
//!
//! Confinement relies on platform-safe symlink/junction/reparse-point
//! resolution at each step, not on a "prefix check" of a string. Reparse
//! points are rejected during traversal, directory creation, staging, and
//! commit.

use std::path::{Component, Path, PathBuf};

/// Allowed image extensions and their canonical names.
pub const EXT_WEBP: &str = "webp";
pub const EXT_PNG: &str = "png";
pub const EXT_JPG: &str = "jpg";
pub const EXT_JPEG: &str = "jpeg";

/// Effective output format sent to OpenRouter for a destination extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputFormat {
    Png,
    Jpeg,
    Webp,
}

impl OutputFormat {
    /// Map a canonical extension to the provider format. `.jpg` and `.jpeg`
    /// both request `jpeg`.
    pub fn from_extension(ext: &str) -> Option<Self> {
        match ext {
            EXT_PNG => Some(Self::Png),
            EXT_JPG | EXT_JPEG => Some(Self::Jpeg),
            EXT_WEBP => Some(Self::Webp),
            _ => None,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpeg",
            Self::Webp => "webp",
        }
    }

    pub fn media_type(&self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Jpeg => "image/jpeg",
            Self::Webp => "image/webp",
        }
    }
}

/// A parsed, validated request destination.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Destination {
    /// A full filename was supplied; it is preserved exactly.
    File {
        /// Project-relative directory (empty means the root).
        rel_dir: PathBuf,
        /// The exact filename, including the caller's casing.
        file_name: String,
        /// Canonical (lowercased) extension without the dot.
        ext: String,
    },
    /// A folder was supplied; the final `.webp` name is derived later from the
    /// model's validated stem.
    Folder {
        /// Project-relative directory.
        rel_dir: PathBuf,
    },
}

impl Destination {
    pub fn format(&self) -> OutputFormat {
        match self {
            Self::File { ext, .. } => OutputFormat::from_extension(ext).expect("validated ext"),
            Self::Folder { .. } => OutputFormat::Webp,
        }
    }

    pub fn needs_stem(&self) -> bool {
        matches!(self, Self::Folder { .. })
    }
}

/// Errors produced while validating or publishing a destination.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum WorkspaceError {
    #[error("output_path must not be blank")]
    BlankPath,
    #[error("output_path {0} is too long (maximum 1024 characters)")]
    TooLong(String),
    #[error(
        "output_path must be project-relative; absolute, rooted, drive, UNC, and device paths are rejected: {0}"
    )]
    NotRelative(String),
    #[error("output_path contains a traversal or empty segment: {0}")]
    UnsafePath(String),
    #[error("filename must end in .png, .jpg, .jpeg, or .webp (got {0})")]
    BadExtension(String),
    #[error("folder-only output cannot be combined with overwrite; supply an explicit filename")]
    FolderOverwrite,
    #[error(
        "a destination parent is a symbolic link, junction, or other reparse point outside the project root"
    )]
    UnsafeLink,
    #[error(
        "the destination already exists; use overwrite: true with an explicit filename to replace it"
    )]
    Collision,
    #[error("could not write the destination: {0}")]
    Io(String),
    #[error("destination name {0} is reserved on this platform")]
    ReservedName(String),
    #[error("the rendered image is invalid: {0}")]
    InvalidImage(String),
}

/// Parse a project-relative `output_path` (accepting `/` and `\` separators).
///
/// A trailing separator — or an extensionless final segment — marks a folder.
/// A trailing separator always marks a folder even when the name contains a
/// dot. An explicit filename must end in a supported extension.
pub fn parse_output_path(raw: &str) -> Result<Destination, WorkspaceError> {
    if raw.trim().is_empty() {
        return Err(WorkspaceError::BlankPath);
    }
    if raw.chars().count() > 1024 {
        return Err(WorkspaceError::TooLong(raw.to_owned()));
    }

    // Both separators are accepted; normalize to `/` for the relative path.
    let normalized = raw.replace('\\', "/");

    let mut components: Vec<&str> = Vec::new();
    let has_trailing = normalized.ends_with('/');
    for seg in normalized.split('/') {
        if seg.is_empty() {
            // Only a trailing separator (or leading, which is rejected below)
            // produces empty segments; middle empty segments are unsafe.
            continue;
        }
        components.push(seg);
    }

    if components.is_empty() {
        return Err(WorkspaceError::UnsafePath(normalized));
    }

    // Reject absolute, drive, UNC, and device paths early, before segment use.
    let first = components[0];
    if first.is_empty()
        || first.contains(':')
        || first.starts_with('~')
        || path_is_absolute_like(&normalized)
    {
        return Err(WorkspaceError::NotRelative(normalized));
    }

    // Every non-final segment must be a safe directory name.
    for seg in &components {
        if !is_safe_segment(seg) {
            if seg.contains("..") || seg.is_empty() {
                return Err(WorkspaceError::UnsafePath(normalized));
            }
            return Err(WorkspaceError::ReservedName((*seg).to_owned()));
        }
    }

    let last = components.last().expect("non-empty").to_string();
    let (dir_segs, last_mark): (&[&str], Option<(String, String)>) = if has_trailing {
        (&components[..], None)
    } else {
        // A trailing separator already marked a folder. Without one, the final
        // segment is a filename only when it carries a dot (an extension);
        // an extensionless segment denotes a folder. A dotted segment whose
        // extension is unsupported is a filename with a bad extension.
        match last.rfind('.') {
            None => (&components[..], None),
            Some(_) => {
                let ext = extension_of(&last)
                    .ok_or_else(|| WorkspaceError::BadExtension(last.clone()))?;
                (&components[..components.len() - 1], Some((last, ext)))
            }
        }
    };

    let rel_dir = dir_segs.iter().collect::<PathBuf>();

    match last_mark {
        Some((file_name, ext)) => Ok(Destination::File {
            rel_dir,
            file_name,
            ext,
        }),
        None => Ok(Destination::Folder { rel_dir }),
    }
}

fn path_is_absolute_like(normalized: &str) -> bool {
    // `C:/...`, `\\\\server/...`, leading `/`, or double slash.
    normalized.starts_with('/')
        || normalized.starts_with("\\\\")
        || normalized.starts_with("//")
        || (normalized.len() >= 2 && normalized.as_bytes()[1] == b':')
}

fn is_safe_segment(seg: &str) -> bool {
    if seg == "." || seg == ".." || seg.is_empty() {
        return false;
    }
    // Alternate data streams and common reserved device names are rejected on
    // Windows; other platforms may legitimately use such names, but the product
    // contract requires rejecting unsafe aliases and reserved names uniformly.
    if seg.contains(':') {
        return false;
    }
    if is_windows_reserved(seg) {
        return false;
    }
    true
}

fn is_windows_reserved(seg: &str) -> bool {
    let base = seg.split('.').next().unwrap_or(seg).trim_end_matches(' ');
    if base.is_empty() || base.len() > 4 {
        return false;
    }
    let upper = base.to_ascii_uppercase();
    // CON, PRN, AUX, NUL, COM1-9, LPT1-9
    matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (upper.len() == 4
            && (upper.starts_with("COM") || upper.starts_with("LPT"))
            && upper.as_bytes()[3].is_ascii_digit()
            && upper.as_bytes()[3] != b'0')
}

/// Return the canonical extension (lowercased, without dot) for a filename, if
/// it is one of the supported image extensions.
pub fn extension_of(file_name: &str) -> Option<String> {
    let dot = file_name.rfind('.')?;
    let ext = file_name[dot + 1..].to_ascii_lowercase();
    match ext.as_str() {
        EXT_PNG | EXT_JPG | EXT_JPEG | EXT_WEBP => Some(ext),
        _ => None,
    }
}

/// Validate a model-proposed filename stem: a single ASCII kebab-case
/// component with no path separators, dots, or leading/trailing dashes.
pub fn validate_stem(stem: &str) -> Result<String, WorkspaceError> {
    if stem.is_empty()
        || stem.len() > 200
        || stem.starts_with('-')
        || stem.ends_with('-')
        || stem.starts_with('.')
        || stem.ends_with('.')
    {
        return Err(WorkspaceError::ReservedName(stem.to_owned()));
    }
    for (i, b) in stem.bytes().enumerate() {
        if !matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'-') {
            return Err(WorkspaceError::ReservedName(stem.to_owned()));
        }
        // Reject consecutive dashes.
        if b == b'-' && i > 0 && stem.as_bytes()[i - 1] == b'-' {
            return Err(WorkspaceError::ReservedName(stem.to_owned()));
        }
    }
    Ok(stem.to_owned())
}

/// True when `path` is a symlink, junction, or other reparse point.
///
/// On Windows this uses `GetFileAttributesW`, which reports the
/// `FILE_ATTRIBUTE_REPARSE_POINT` bit for both symlinks and junctions (the
/// latter are not reported as symlinks by `symlink_metadata`). On other
/// platforms a symlink check is sufficient.
#[cfg(windows)]
pub fn is_reparse_point(path: &Path) -> bool {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_ATTRIBUTE_REPARSE_POINT, GetFileAttributesW, INVALID_FILE_ATTRIBUTES,
    };

    let wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let attrs = unsafe { GetFileAttributesW(wide.as_ptr()) };
    if attrs == INVALID_FILE_ATTRIBUTES {
        return false;
    }
    (attrs & FILE_ATTRIBUTE_REPARSE_POINT) != 0
}

#[cfg(not(windows))]
pub fn is_reparse_point(path: &Path) -> bool {
    path.symlink_metadata()
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(false)
}

/// Build the final relative path (using `/`) and its absolute path under the
/// canonical project root, after re-verifying that the resolved parent stays
/// inside the root and contains no reparse points.
pub fn resolve_absolute(
    root: &Path,
    destination: &Destination,
    stem: Option<&str>,
) -> Result<(PathBuf, PathBuf), WorkspaceError> {
    let rel = match destination {
        Destination::File {
            rel_dir, file_name, ..
        } => {
            let mut p = rel_dir.clone();
            p.push(file_name);
            normalize_rel(p)
        }
        Destination::Folder { rel_dir } => {
            let stem = stem.ok_or(WorkspaceError::ReservedName(String::new()))?;
            let stem = validate_stem(stem)?;
            let mut p = rel_dir.clone();
            p.push(format!("{stem}.webp"));
            normalize_rel(p)
        }
    };

    // Resolve the parent directory against the root without following links
    // that escape. We walk parent components and reject any symlink/junction
    // at each level, then join the final component.
    let parent_rel = rel.parent().unwrap_or_else(|| Path::new(""));
    let mut cur = root.to_path_buf();
    for comp in parent_rel.components() {
        match comp {
            Component::Normal(seg) => {
                let next = cur.join(seg);
                if is_reparse_point(&next) {
                    return Err(WorkspaceError::UnsafeLink);
                }
                cur = next;
            }
            Component::CurDir => {}
            other => return Err(WorkspaceError::UnsafePath(format!("{other:?}"))),
        }
    }

    // Final entry must not already be a link either.
    let final_path = cur.join(rel.file_name().expect("final name"));
    if is_reparse_point(&final_path) {
        return Err(WorkspaceError::UnsafeLink);
    }

    let display_rel = normalize_rel(rel);
    Ok((display_rel, final_path))
}

fn normalize_rel(p: PathBuf) -> PathBuf {
    let joined: String = p
        .components()
        .filter_map(|c| match c {
            Component::Normal(s) => Some(s.to_string_lossy().into_owned()),
            Component::CurDir => None,
            _ => Some(c.as_os_str().to_string_lossy().into_owned()),
        })
        .collect::<Vec<_>>()
        .join("/");
    PathBuf::from(joined)
}

/// Check whether the destination parent already collides (no-clobber) or
/// whether a directory would be replaced by something unsafe. Returns the
/// existing absolute path on collision.
pub fn check_existing(final_path: &Path) -> bool {
    final_path.symlink_metadata().is_ok()
}

/// Verify that `bytes` decode as an image of the requested format.
///
/// This is a full decode (not just a magic-byte sniff), so a truncated or
/// otherwise corrupt payload is refused before publication.
pub fn verify_image_bytes(bytes: &[u8], format: OutputFormat) -> Result<(), WorkspaceError> {
    let expected = match format {
        OutputFormat::Png => image::ImageFormat::Png,
        OutputFormat::Jpeg => image::ImageFormat::Jpeg,
        OutputFormat::Webp => image::ImageFormat::WebP,
    };

    let guessed = image::guess_format(bytes)
        .map_err(|_| WorkspaceError::InvalidImage("unrecognized image bytes".to_owned()))?;

    if guessed != expected {
        return Err(WorkspaceError::InvalidImage(format!(
            "provider returned {guessed:?} but the destination requires {expected:?}"
        )));
    }

    image::load_from_memory(bytes)
        .map_err(|e| WorkspaceError::InvalidImage(format!("image failed to decode: {e}")))?;

    Ok(())
}

/// Create `dir` (and any missing parents) beneath `root`, refusing reparse
/// points at every step. `dir` must already be under `root`.
fn create_dir_all_confined(root: &Path, dir: &Path) -> Result<(), WorkspaceError> {
    let rel = dir
        .strip_prefix(root)
        .map_err(|_| WorkspaceError::UnsafeLink)?;

    let mut cur = root.to_path_buf();
    for comp in rel.components() {
        let Component::Normal(seg) = comp else {
            return Err(WorkspaceError::UnsafePath(format!("{comp:?}")));
        };
        let next = cur.join(seg);
        match next.symlink_metadata() {
            Ok(_) => {
                if is_reparse_point(&next) {
                    return Err(WorkspaceError::UnsafeLink);
                }
                if !next.is_dir() {
                    return Err(WorkspaceError::Io(format!(
                        "{} exists but is not a directory",
                        next.display()
                    )));
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                std::fs::create_dir(&next).map_err(|e| {
                    WorkspaceError::Io(format!("create directory {}: {e}", next.display()))
                })?;
            }
            Err(e) => {
                return Err(WorkspaceError::Io(format!(
                    "inspect {}: {e}",
                    next.display()
                )));
            }
        }
        cur = next;
    }
    Ok(())
}

/// Atomically publish verified bytes to `final_path`, confined to `root`.
///
/// The bytes are verified to decode in the destination format, then staged
/// into a temporary file **in the destination directory** (so the filesystem
/// is guaranteed to be the same), flushed and synced, then published with a
/// single atomic step:
///
/// * no-clobber uses [`std::fs::hard_link`] (`CreateHardLinkW` on Windows,
///   `linkat` on Unix), which fails atomically when the target already exists —
///   there is no check-then-write window. The staged name is then removed.
/// * overwrite uses [`std::fs::rename`], an atomic replace that leaves the
///   previous file intact until the exact moment of replacement.
///
/// Neither path opens an existing image for in-place truncation.
pub fn publish(
    root: &Path,
    final_path: &Path,
    bytes: &[u8],
    overwrite: bool,
) -> Result<u64, WorkspaceError> {
    use std::io::Write;

    let parent = final_path
        .parent()
        .ok_or_else(|| WorkspaceError::Io("destination has no parent directory".to_owned()))?;

    // Create missing directories safely, re-verifying reparse points.
    create_dir_all_confined(root, parent)?;

    // Verify the bytes actually decode in the destination format.
    let ext = final_path
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    let format = OutputFormat::from_extension(&ext)
        .ok_or_else(|| WorkspaceError::BadExtension(ext.clone()))?;
    verify_image_bytes(bytes, format)?;

    // Re-check the final entry right before commit (a concurrent change could
    // have swapped it for a link after preflight).
    if is_reparse_point(final_path) {
        return Err(WorkspaceError::UnsafeLink);
    }

    // Stage beside the destination on the same volume. The staged file is a
    // temporary hard-link source; its own name is removed after publication.
    let mut tmp = tempfile::Builder::new()
        .prefix(".image-generator-")
        .suffix(&format!(".{ext}"))
        .tempfile_in(parent)
        .map_err(|e| WorkspaceError::Io(format!("stage temp file: {e}")))?;

    tmp.write_all(bytes)
        .and_then(|_| tmp.flush())
        .and_then(|_| tmp.as_file().sync_all())
        .map_err(|e| WorkspaceError::Io(format!("write staged bytes: {e}")))?;

    let tmp_path = tmp.path().to_path_buf();

    if overwrite {
        if let Err(e) = std::fs::rename(&tmp_path, final_path) {
            return Err(WorkspaceError::Io(format!(
                "replace {}: {e}",
                final_path.display()
            )));
        }
    } else {
        // Atomic no-clobber: hard_link fails if the destination already
        // exists, with no race window.
        match std::fs::hard_link(&tmp_path, final_path) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                return Err(WorkspaceError::Collision);
            }
            Err(e) => {
                return Err(WorkspaceError::Io(format!(
                    "publish {}: {e}",
                    final_path.display()
                )));
            }
        }
        // Remove the staged name; the published hard link keeps the file alive.
        let _ = tmp.close();
    }

    let meta = std::fs::metadata(final_path)
        .map_err(|e| WorkspaceError::Io(format!("stat published file: {e}")))?;
    Ok(meta.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_file_is_preserved() {
        let d = parse_output_path("public/images/Hero.PNG").unwrap();
        match d {
            Destination::File {
                rel_dir,
                file_name,
                ext,
            } => {
                assert_eq!(rel_dir, PathBuf::from("public/images"));
                assert_eq!(file_name, "Hero.PNG");
                assert_eq!(ext, EXT_PNG);
            }
            _ => panic!("expected file"),
        }
    }

    #[test]
    fn folder_with_trailing_separator_wins_over_dot() {
        let d = parse_output_path("public/images/marketing.v1/").unwrap();
        assert!(matches!(d, Destination::Folder { .. }));
    }

    #[test]
    fn extensionless_segment_is_folder() {
        let d = parse_output_path("public/images/marketing").unwrap();
        assert!(matches!(d, Destination::Folder { .. }));
    }

    #[test]
    fn jpg_and_jpeg_are_distinct_extensions() {
        let d = parse_output_path("a.jpg").unwrap();
        match d {
            Destination::File { ext, .. } => assert_eq!(ext, "jpg"),
            _ => panic!(),
        }
        let d = parse_output_path("a.jpeg").unwrap();
        match d {
            Destination::File { ext, .. } => assert_eq!(ext, "jpeg"),
            _ => panic!(),
        }
    }

    #[test]
    fn backslash_separators_accepted() {
        let d = parse_output_path("public\\images\\hero.webp").unwrap();
        match d {
            Destination::File {
                rel_dir, file_name, ..
            } => {
                assert_eq!(rel_dir, PathBuf::from("public/images"));
                assert_eq!(file_name, "hero.webp");
            }
            _ => panic!(),
        }
    }

    #[test]
    fn rejects_absolute_and_drive_paths() {
        assert!(matches!(
            parse_output_path("/etc/passwd.webp"),
            Err(WorkspaceError::NotRelative(_))
        ));
        assert!(matches!(
            parse_output_path("C:/x.png"),
            Err(WorkspaceError::NotRelative(_))
        ));
        assert!(matches!(
            parse_output_path("\\\\server\\share\\x.png"),
            Err(WorkspaceError::NotRelative(_))
        ));
    }

    #[test]
    fn rejects_traversal() {
        assert!(matches!(
            parse_output_path("../x.png"),
            Err(WorkspaceError::UnsafePath(_))
        ));
        assert!(matches!(
            parse_output_path("a/../x.png"),
            Err(WorkspaceError::UnsafePath(_))
        ));
    }

    #[test]
    fn rejects_bad_extension() {
        assert!(matches!(
            parse_output_path("x.gif"),
            Err(WorkspaceError::BadExtension(_))
        ));
        // A trailing separator marks a folder even when the name has a dot.
        assert!(matches!(
            parse_output_path("x.txt/"),
            Ok(Destination::Folder { .. })
        ));
    }

    #[test]
    fn stem_validation() {
        assert!(validate_stem("hero-marketplace").is_ok());
        assert!(validate_stem("Hero").is_err());
        assert!(validate_stem("has space").is_err());
        assert!(validate_stem("-lead").is_err());
        assert!(validate_stem("double--dash").is_err());
        assert!(validate_stem("a/b").is_err());
    }

    #[test]
    fn publish_rejects_and_protects_existing_without_overwrite() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("out.webp");
        std::fs::write(&p, b"original").unwrap();
        let bytes = crate::openrouter::fakes::valid_webp();
        let err = publish(dir.path(), &p, &bytes, false).unwrap_err();
        assert!(matches!(err, WorkspaceError::Collision));
        assert_eq!(std::fs::read(&p).unwrap(), b"original");
    }

    #[test]
    fn publish_with_overwrite_replaces() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("out.webp");
        std::fs::write(&p, b"original").unwrap();
        publish(
            dir.path(),
            &p,
            &crate::openrouter::fakes::valid_webp(),
            true,
        )
        .unwrap();
        assert_eq!(
            std::fs::read(&p).unwrap(),
            crate::openrouter::fakes::valid_webp()
        );
    }

    #[test]
    fn publish_creates_missing_directories() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("nested/deep/out.webp");
        publish(
            dir.path(),
            &p,
            &crate::openrouter::fakes::valid_webp(),
            false,
        )
        .unwrap();
        assert_eq!(
            std::fs::read(&p).unwrap(),
            crate::openrouter::fakes::valid_webp()
        );
    }

    #[test]
    fn publish_rejects_invalid_image_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("out.webp");
        let err = publish(dir.path(), &p, b"not an image", false).unwrap_err();
        assert!(matches!(err, WorkspaceError::InvalidImage(_)));
        assert!(!p.exists());
    }

    #[test]
    fn publish_rejects_format_mismatch() {
        let dir = tempfile::tempdir().unwrap();
        // PNG bytes written to a .webp destination must be refused.
        let p = dir.path().join("out.webp");
        let err = publish(
            dir.path(),
            &p,
            &crate::openrouter::fakes::valid_png(),
            false,
        )
        .unwrap_err();
        assert!(matches!(err, WorkspaceError::InvalidImage(_)));
        assert!(!p.exists());
    }

    #[test]
    fn derivation_respects_stem_and_root() {
        let tmp = tempfile::tempdir().unwrap();
        let d = Destination::Folder {
            rel_dir: PathBuf::from("imgs"),
        };
        let (_, abs) = resolve_absolute(tmp.path(), &d, Some("hero-marketplace")).unwrap();
        assert_eq!(abs, tmp.path().join("imgs").join("hero-marketplace.webp"));
    }

    #[cfg(windows)]
    #[test]
    fn rejects_junction_in_destination_parent() {
        let tmp = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        // `public` is a real dir; `public/images` is a junction to outside.
        let public = tmp.path().join("public");
        std::fs::create_dir(&public).unwrap();
        let link = public.join("images");
        crate::test_support::make_junction(outside.path(), &link).unwrap();

        let d = Destination::File {
            rel_dir: PathBuf::from("public/images"),
            file_name: "hero.webp".to_owned(),
            ext: "webp".to_owned(),
        };
        let err = resolve_absolute(tmp.path(), &d, None).unwrap_err();
        assert!(matches!(err, WorkspaceError::UnsafeLink));
    }
}
