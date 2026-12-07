//! Test-only helpers shared across modules.
//!
//! These are compiled into the library so unit tests in different modules can
//! reuse them. They are never used by production code paths.

/// Create a Windows junction (directory reparse point) from `target` to `link`.
///
/// Junctions can be created without administrator privileges (unlike symlinks,
/// which require Developer Mode or elevation), so tests use `mklink /J`.
#[cfg(windows)]
pub fn make_junction(target: &std::path::Path, link: &std::path::Path) -> std::io::Result<()> {
    use std::process::Command;

    let status = Command::new("cmd")
        .args([
            "/c",
            "mklink",
            "/J",
            &link.to_string_lossy(),
            &target.to_string_lossy(),
        ])
        .status()?;

    if status.success() {
        Ok(())
    } else {
        Err(std::io::Error::other(format!(
            "mklink /J failed with status {status}"
        )))
    }
}

#[cfg(not(windows))]
pub fn make_junction(_target: &std::path::Path, _link: &std::path::Path) -> std::io::Result<()> {
    Ok(())
}
