//! Offline project-skill installer for `--add-skill`.
//!
//! Installs the bundled Agent Skills template at
//! `.agents/skills/image-generator/SKILL.md` under the startup working
//! directory. It never loads settings or credentials, never runs Cargo, and
//! never contacts a provider. Publication is atomic and no-clobber: identical
//! content is reported as already installed, different content is preserved
//! and reported as a conflict, and unsafe (link/junction) path components are
//! refused.

use std::path::{Component, Path, PathBuf};

/// The bundled skill content, embedded at compile time.
pub const SKILL_CONTENT: &str = include_str!("../.agents/skills/image-generator/SKILL.md");

/// Project-relative install path (always `/`-separated in messages).
pub const SKILL_REL_PATH: &str = ".agents/skills/image-generator/SKILL.md";

/// Outcome of an install attempt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SkillInstallOutcome {
    /// The skill was written for the first time.
    Installed { path: PathBuf },
    /// Identical content was already present; nothing was rewritten.
    AlreadyInstalled { path: PathBuf },
}

/// Errors raised while installing the skill. All variants are safe to surface.
#[derive(Debug, thiserror::Error)]
pub enum SkillError {
    #[error("the skill install path contains a symbolic link, junction, or other reparse point")]
    UnsafeLink,
    #[error("a customized skill already exists at {0}; it was left unchanged")]
    Conflict(String),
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

    // Idempotence: identical content is already installed.
    match std::fs::read(&target) {
        Ok(existing) if existing == SKILL_CONTENT.as_bytes() => {
            return Ok(SkillInstallOutcome::AlreadyInstalled { path: target });
        }
        Ok(_) => {
            return Err(SkillError::Conflict(target.display().to_string()));
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => {
            return Err(SkillError::Io(format!("read {}: {e}", target.display())));
        }
    }

    // Atomic no-clobber publication: stage beside the target, then hard-link.
    // `hard_link` fails atomically if the target appeared concurrently.
    let mut tmp = tempfile::Builder::new()
        .prefix(".image-generator-skill-")
        .suffix(".md")
        .tempfile_in(&cur)
        .map_err(|e| SkillError::Io(format!("stage temp file: {e}")))?;

    use std::io::Write;
    tmp.write_all(SKILL_CONTENT.as_bytes())
        .and_then(|_| tmp.flush())
        .and_then(|_| tmp.as_file().sync_all())
        .map_err(|e| SkillError::Io(format!("write staged skill: {e}")))?;

    let tmp_path = tmp.path().to_path_buf();
    match std::fs::hard_link(&tmp_path, &target) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            return Err(SkillError::Conflict(target.display().to_string()));
        }
        Err(e) => {
            return Err(SkillError::Io(format!("publish {}: {e}", target.display())));
        }
    }
    let _ = tmp.close();

    Ok(SkillInstallOutcome::Installed { path: target })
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
                assert_eq!(std::fs::read(&path).unwrap(), SKILL_CONTENT.as_bytes());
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
