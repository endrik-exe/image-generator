//! Subprocess tests for CLI mode dispatch, help, conflicts, and the offline
//! `--add-skill` installer. No provider call is made.

use std::process::Command;

fn binary_path() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_BIN_EXE_image-generator"))
}

#[test]
fn help_exits_zero_without_credentials() {
    let exe = binary_path();
    let output = Command::new(&exe)
        .env_remove("OPENROUTER_API_KEY")
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("--mcp"));
    assert!(stdout.contains("--config"));
    assert!(stdout.contains("--prompt"));
    assert!(stdout.contains("--add-skill"));
}

#[test]
fn conflicting_modes_exit_nonzero() {
    let exe = binary_path();
    let output = Command::new(&exe)
        .args(["--mcp", "--config"])
        .env_remove("OPENROUTER_API_KEY")
        .output()
        .unwrap();
    assert!(!output.status.success());
}

#[test]
fn http_is_rejected() {
    let exe = binary_path();
    let output = Command::new(&exe)
        .args(["--http"])
        .env_remove("OPENROUTER_API_KEY")
        .output()
        .unwrap();
    assert!(!output.status.success());
}

#[test]
fn add_skill_installs_offline() {
    let exe = binary_path();
    let tmp = tempfile::tempdir().unwrap();

    let output = Command::new(&exe)
        .arg("--add-skill")
        .current_dir(tmp.path())
        .env_remove("OPENROUTER_API_KEY")
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );

    let skill = tmp.path().join(".agents/skills/image-generator/SKILL.md");
    assert!(skill.exists(), "expected skill at {}", skill.display());
    let content = std::fs::read_to_string(&skill).unwrap();
    assert!(content.contains("name: image-generator"));
    assert!(content.contains("generate-image"));
    assert!(
        content.contains(&format!("version: {}", env!("CARGO_PKG_VERSION"))),
        "expected version field to match the executable version"
    );
}

#[test]
fn add_skill_is_idempotent() {
    let exe = binary_path();
    let tmp = tempfile::tempdir().unwrap();

    let first = Command::new(&exe)
        .arg("--add-skill")
        .current_dir(tmp.path())
        .env_remove("OPENROUTER_API_KEY")
        .output()
        .unwrap();
    assert!(first.status.success());

    let second = Command::new(&exe)
        .arg("--add-skill")
        .current_dir(tmp.path())
        .env_remove("OPENROUTER_API_KEY")
        .output()
        .unwrap();
    assert!(second.status.success());
    let stdout = String::from_utf8_lossy(&second.stdout);
    assert!(stdout.contains("already installed"));
}

#[test]
fn add_skill_preserves_customized_file() {
    let exe = binary_path();
    let tmp = tempfile::tempdir().unwrap();

    // Install first, then customize.
    let first = Command::new(&exe)
        .arg("--add-skill")
        .current_dir(tmp.path())
        .env_remove("OPENROUTER_API_KEY")
        .output()
        .unwrap();
    assert!(first.status.success());

    let skill = tmp.path().join(".agents/skills/image-generator/SKILL.md");
    std::fs::write(&skill, "customized content").unwrap();

    let second = Command::new(&exe)
        .arg("--add-skill")
        .current_dir(tmp.path())
        .env_remove("OPENROUTER_API_KEY")
        .output()
        .unwrap();
    assert!(!second.status.success());
    assert_eq!(
        std::fs::read_to_string(&skill).unwrap(),
        "customized content"
    );
}

#[test]
fn add_skill_upgrades_older_version() {
    let exe = binary_path();
    let tmp = tempfile::tempdir().unwrap();

    // Seed an older-version skill with a valid frontmatter.
    let skill = tmp.path().join(".agents/skills/image-generator/SKILL.md");
    std::fs::create_dir_all(skill.parent().unwrap()).unwrap();
    std::fs::write(
        &skill,
        "---\nname: image-generator\nversion: 0.0.1\ndescription: old\n---\nold body",
    )
    .unwrap();

    let output = Command::new(&exe)
        .arg("--add-skill")
        .current_dir(tmp.path())
        .env_remove("OPENROUTER_API_KEY")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("upgraded skill"));

    let content = std::fs::read_to_string(&skill).unwrap();
    assert!(content.contains(&format!("version: {}", env!("CARGO_PKG_VERSION"))));
    assert!(!content.contains("old body"));
}

#[test]
fn generate_with_invalid_root_fails_before_key_resolution() {
    let exe = binary_path();
    let tmp = tempfile::tempdir().unwrap();
    let missing = tmp.path().join("does-not-exist");

    // Root validation happens before key resolution, so this is deterministic
    // regardless of whether a key is configured in the OS credential store.
    let output = Command::new(&exe)
        .args(["-p", "a hero", "--project-dir"])
        .arg(&missing)
        .arg("--output-dir")
        .arg("web")
        .output()
        .unwrap();

    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("invalid project directory"),
        "stderr={stderr}"
    );
}
