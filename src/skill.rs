//! Offline project-skill installer for `--add-skill`.
//!
//! Installs the bundled Agent Skills template at
//! `.agents/skills/image-generator/SKILL.md` under the startup working
//! directory. It never loads settings or credentials, never runs Cargo, and
//! never contacts a provider. The bundled template carries a `version` field
//! in its frontmatter; installation is version-aware:
//!
//! - No existing file: install fresh.
//! - Identical content: report already installed.
//! - Existing file with a lower version: overwrite (upgrade).
//! - Existing file with an equal or higher version, or no version: preserve
//!   and report a conflict.
//!
//! Publication is atomic and unsafe (link/junction) path components are
//! refused.

use std::path::{Component, Path, PathBuf};

/// The bundled skill template, embedded at compile time. The `__VERSION__`
/// placeholder in its frontmatter is substituted at runtime.
pub const SKILL_CONTENT: &str = include_str!("../.agents/skills/image-generator/SKILL.md");

/// The crate version, used as the skill's version identifier.
pub const SKILL_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Project-relative install path (always `/`-separated in messages).
pub const SKILL_REL_PATH: &str = ".agents/skills/image-generator/SKILL.md";

const VERSION_PLACEHOLDER: &str = "__VERSION__";

/// The bundled skill content with the version placeholder substituted.
pub fn skill_content() -> String {
    SKILL_CONTENT.replace(VERSION_PLACEHOLDER, SKILL_VERSION)
}

/// Extract the `version` value from a skill file's YAML frontmatter, if any.
fn parse_skill_version(content: &str) -> Option<String> {
    let mut lines = content.lines();
    if lines.next().map(str::trim) != Some("---") {
        return None;
    }
    for line in lines {
        let line = line.trim();
        if line == "---" {
            break;
        }
        if let Some(rest) = line.strip_prefix("version:") {
            let value = rest.trim().trim_matches('"').trim_matches('\'');
            if !value.is_empty() {
                return Some(value.to_owned());
            }
        }
    }
    None
}

/// Outcome of an install attempt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SkillInstallOutcome {
    /// The skill was written for the first time.
    Installed { path: PathBuf },
    /// Identical content was already present; nothing was rewritten.
    AlreadyInstalled { path: PathBuf },
    /// An older version was replaced with the bundled version.
    Upgraded {
        path: PathBuf,
        from: String,
        to: String,
    },
}

/// Errors raised while installing the skill. All variants are safe to surface.
#[derive(Debug, thiserror::Error)]
pub enum SkillError {
    #[error("the skill install path contains a symbolic link, junction, or other reparse point")]
    UnsafeLink,
    #[error("a customized skill already exists at {0}; it was left unchanged")]
    Conflict(String),
    #[error("an installed skill at {0} is newer than this executable; it was left unchanged")]
    NewerInstalled(String),
    #[error("could not install the skill: {0}")]
    Io(String),
}

/// Install the bundled skill under `root`, returning the outcome.
pub fn install_skill(root: &Path) -> Result<SkillInstallOutcome, SkillError> {
    let rel = Path::new(".agents")
        .join("skills")
        .join("image-generator")
        .join("SKILL.md");

    // Walk each parent component, refusing any link/junction/reparse point and
    // creating missing directories only after the component is verified safe.
    let mut cur = root.to_path_buf();
    let parents = rel.parent().expect("skill path has a parent");
    for comp in parents.components() {
        let Component::Normal(seg) = comp else {
            return Err(SkillError::Io(format!(
                "unexpected path component {comp:?}"
            )));
        };
        let next = cur.join(seg);
        match next.symlink_metadata() {
            Ok(meta) => {
                if meta.file_type().is_symlink() {
                    return Err(SkillError::UnsafeLink);
                }
                if !meta.is_dir() {
                    return Err(SkillError::Io(format!(
                        "{} exists but is not a directory",
                        next.display()
                    )));
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                std::fs::create_dir(&next).map_err(|e| {
                    SkillError::Io(format!("create directory {}: {e}", next.display()))
                })?;
            }
            Err(e) => {
                return Err(SkillError::Io(format!("inspect {}: {e}", next.display())));
            }
        }
        cur = next;
    }

    let target = cur.join("SKILL.md");

    // The final entry must not already be a link.
    if target
        .symlink_metadata()
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(false)
    {
        return Err(SkillError::UnsafeLink);
    }

    let bundled = skill_content();

    // Decide whether to install, upgrade, or preserve based on the existing
    // file's version identifier.
    let existing = match std::fs::read(&target) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return publish(
                &cur,
                &target,
                &bundled,
                false,
                SkillInstallOutcome::Installed {
                    path: target.clone(),
                },
            );
        }
        Err(e) => {
            return Err(SkillError::Io(format!("read {}: {e}", target.display())));
        }
    };

    // Identical content is already installed.
    if existing == bundled.as_bytes() {
        return Ok(SkillInstallOutcome::AlreadyInstalled { path: target });
    }

    let existing_text = String::from_utf8_lossy(&existing);
    let existing_version = parse_skill_version(&existing_text);

    match existing_version {
        Some(installed) => {
            let installed = semver::Version::parse(&installed)
                .map_err(|_| SkillError::Conflict(target.display().to_string()))?;
            let current = semver::Version::parse(SKILL_VERSION)
                .map_err(|_| SkillError::Io("invalid bundled skill version".to_owned()))?;
            if current > installed {
                publish(
                    &cur,
                    &target,
                    &bundled,
                    true,
                    SkillInstallOutcome::Upgraded {
                        path: target.clone(),
                        from: installed.to_string(),
                        to: current.to_string(),
                    },
                )
            } else if current < installed {
                Err(SkillError::NewerInstalled(target.display().to_string()))
            } else {
                // Same version but different content: a customized file.
                Err(SkillError::Conflict(target.display().to_string()))
            }
        }
        None => Err(SkillError::Conflict(target.display().to_string())),
    }
}

/// Atomically publish `content` to `target`, returning `outcome` on success.
///
/// `overwrite` selects the publication primitive: `false` uses a no-clobber
/// hard link (fresh install), `true` uses an atomic rename (upgrade).
fn publish(
    dir: &Path,
    target: &Path,
    content: &str,
    overwrite: bool,
    outcome: SkillInstallOutcome,
) -> Result<SkillInstallOutcome, SkillError> {
    // Stage beside the target on the same volume, then publish atomically.
    let mut tmp = tempfile::Builder::new()
        .prefix(".image-generator-skill-")
        .suffix(".md")
        .tempfile_in(dir)
        .map_err(|e| SkillError::Io(format!("stage temp file: {e}")))?;

    use std::io::Write;
    tmp.write_all(content.as_bytes())
        .and_then(|_| tmp.flush())
        .and_then(|_| tmp.as_file().sync_all())
        .map_err(|e| SkillError::Io(format!("write staged skill: {e}")))?;

    let tmp_path = tmp.path().to_path_buf();
    if overwrite {
        if let Err(e) = std::fs::rename(&tmp_path, target) {
            return Err(SkillError::Io(format!("replace {}: {e}", target.display())));
        }
    } else {
        match std::fs::hard_link(&tmp_path, target) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                return Err(SkillError::Conflict(target.display().to_string()));
            }
            Err(e) => {
                return Err(SkillError::Io(format!("publish {}: {e}", target.display())));
            }
        }
        let _ = tmp.close();
    }

    Ok(outcome)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installs_into_fresh_project() {
        let tmp = tempfile::tempdir().unwrap();
        let outcome = install_skill(tmp.path()).unwrap();
        match outcome {
            SkillInstallOutcome::Installed { path } => {
                assert!(path.ends_with(".agents/skills/image-generator/SKILL.md"));
                assert_eq!(std::fs::read(&path).unwrap(), skill_content().as_bytes());
            }
            other => panic!("expected Installed, got {other:?}"),
        }
    }

    #[test]
    fn reinstall_identical_is_idempotent() {
        let tmp = tempfile::tempdir().unwrap();
        install_skill(tmp.path()).unwrap();
        let outcome = install_skill(tmp.path()).unwrap();
        assert!(matches!(
            outcome,
            SkillInstallOutcome::AlreadyInstalled { .. }
        ));
    }

    #[test]
    fn preserves_customized_skill() {
        let tmp = tempfile::tempdir().unwrap();
        install_skill(tmp.path()).unwrap();
        let target = tmp.path().join(".agents/skills/image-generator/SKILL.md");
        std::fs::write(&target, "custom content").unwrap();
        let err = install_skill(tmp.path()).unwrap_err();
        assert!(matches!(err, SkillError::Conflict(_)));
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "custom content");
    }

    #[test]
    fn upgrades_older_version() {
        let tmp = tempfile::tempdir().unwrap();
        let target = tmp.path().join(".agents/skills/image-generator/SKILL.md");
        std::fs::create_dir_all(target.parent().unwrap()).unwrap();
        std::fs::write(
            &target,
            "---\nname: image-generator\nversion: 0.0.1\ndescription: old\n---\nold body",
        )
        .unwrap();

        let outcome = install_skill(tmp.path()).unwrap();
        match outcome {
            SkillInstallOutcome::Upgraded { path, from, to } => {
                assert!(path.ends_with(".agents/skills/image-generator/SKILL.md"));
                assert_eq!(from, "0.0.1");
                assert_eq!(to, SKILL_VERSION);
                assert_eq!(std::fs::read(&path).unwrap(), skill_content().as_bytes());
            }
            other => panic!("expected Upgraded, got {other:?}"),
        }
    }

    #[test]
    fn preserves_newer_version() {
        let tmp = tempfile::tempdir().unwrap();
        let target = tmp.path().join(".agents/skills/image-generator/SKILL.md");
        std::fs::create_dir_all(target.parent().unwrap()).unwrap();
        let newer = "99.0.0";
        let content = format!(
            "---\nname: image-generator\nversion: {newer}\ndescription: newer\n---\nnewer body"
        );
        std::fs::write(&target, &content).unwrap();

        let err = install_skill(tmp.path()).unwrap_err();
        assert!(matches!(err, SkillError::NewerInstalled(_)));
        assert_eq!(std::fs::read_to_string(&target).unwrap(), content);
    }

    #[test]
    fn preserves_same_version_with_different_content() {
        let tmp = tempfile::tempdir().unwrap();
        let target = tmp.path().join(".agents/skills/image-generator/SKILL.md");
        std::fs::create_dir_all(target.parent().unwrap()).unwrap();
        let content = format!(
            "---\nname: image-generator\nversion: {SKILL_VERSION}\ndescription: customized\n---\ncustom body"
        );
        std::fs::write(&target, &content).unwrap();

        let err = install_skill(tmp.path()).unwrap_err();
        assert!(matches!(err, SkillError::Conflict(_)));
        assert_eq!(std::fs::read_to_string(&target).unwrap(), content);
    }

    #[cfg(windows)]
    #[test]
    fn rejects_junction_in_path() {
        let tmp = tempfile::tempdir().unwrap();
        // Create a real directory outside the install path, then junction it in.
        let outside = tempfile::tempdir().unwrap();
        let agents = tmp.path().join(".agents");
        std::fs::create_dir(&agents).unwrap();
        let link = agents.join("skills");
        crate::test_support::make_junction(outside.path(), &link).unwrap();
        let err = install_skill(tmp.path()).unwrap_err();
        assert!(matches!(err, SkillError::UnsafeLink));
    }
}
