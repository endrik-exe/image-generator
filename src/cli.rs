//! Clap 4 command-line parsing for the public modes.
//!
//! `parse()` must never read settings, credentials, or the filesystem: help,
//! version, and invalid-argument reporting are fully static.

use std::path::PathBuf;

use clap::{ArgGroup, Parser};

/// The single top-level command. Exactly one mode must be selected; `--http`
/// is not a real mode and is rejected as an unknown flag by clap.
#[derive(Parser, Debug)]
#[command(
    name = "image-generator",
    version,
    about = "Generate one verified project-local image via OpenRouter (stdio MCP server or one-shot CLI)",
    long_about = None,
    group = ArgGroup::new("mode").multiple(false).required(false)
)]
pub struct Cli {
    /// Serve MCP over stdio using the startup working directory as the project root.
    #[arg(long, group = "mode")]
    pub mcp: bool,

    /// Run the interactive configuration wizard and exit.
    #[arg(long, group = "mode")]
    pub config: bool,

    /// Generate one image without starting MCP or prompting interactively.
    #[arg(short = 'p', long = "prompt", value_name = "PROMPT", group = "mode")]
    pub prompt: Option<String>,

    /// Install the bundled project skill into the startup working directory and exit.
    #[arg(long, group = "mode")]
    pub add_skill: bool,

    /// Project root for one-shot generation (defaults to the startup working directory).
    #[arg(
        long,
        value_name = "DIR",
        requires = "prompt",
        conflicts_with_all = ["mcp", "config", "add_skill"]
    )]
    pub project_dir: Option<PathBuf>,

    /// Project-relative output folder for one-shot generation (overrides the agent's proposed path).
    #[arg(
        long,
        value_name = "RELATIVE_DIR",
        requires = "prompt",
        conflicts_with_all = ["mcp", "config", "add_skill"]
    )]
    pub output_dir: Option<PathBuf>,
}

impl Cli {
    /// Parse the process arguments without touching settings, credentials, or
    /// other runtime state. Help and version exit here via clap's defaults.
    pub fn parse() -> Self {
        <Cli as Parser>::parse()
    }

    /// Parse an explicit argument list (including argv0) for tests.
    pub fn try_parse_from<I, T>(itr: I) -> Result<Self, clap::Error>
    where
        I: IntoIterator<Item = T>,
        T: Into<std::ffi::OsString> + Clone,
    {
        <Cli as Parser>::try_parse_from(itr)
    }

    /// The single mode to run: `None` means "just show help" (handled by
    /// clap's help subcommand when the caller passes no flags).
    pub fn selected_mode(&self) -> Mode {
        match (self.mcp, self.config, self.prompt.is_some(), self.add_skill) {
            (true, false, false, false) => Mode::Mcp,
            (false, true, false, false) => Mode::Config,
            (false, false, true, false) => Mode::Generate,
            (false, false, false, true) => Mode::AddSkill,
            (false, false, false, false) => Mode::Help,
            // clap's `ArgGroup::multiple(false)` makes these unreachable, but
            // remain explicit so a future edit cannot silently pick one.
            _ => Mode::Help,
        }
    }
}

/// The mutually exclusive startup mode resolved after parsing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// No mode selected; print help and exit 0.
    Help,
    /// Serve MCP over stdio.
    Mcp,
    /// Run the interactive configuration wizard.
    Config,
    /// Generate one image without MCP.
    Generate,
    /// Install the bundled project skill.
    AddSkill,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Cli, clap::Error> {
        let mut full = vec!["image-generator"];
        full.extend_from_slice(args);
        Cli::try_parse_from(full)
    }

    #[test]
    fn no_arguments_is_help_mode() {
        // no args => clap returns a Cli with no mode selected; main prints help and exits 0.
        let cli = parse(&[]).unwrap();
        assert_eq!(cli.selected_mode(), Mode::Help);
    }

    #[test]
    fn help_flag_is_help_mode() {
        let err = parse(&["--help"]).unwrap_err();
        assert_eq!(err.kind(), clap::error::ErrorKind::DisplayHelp);
    }

    #[test]
    fn mcp_is_selected() {
        let cli = parse(&["--mcp"]).unwrap();
        assert_eq!(cli.selected_mode(), Mode::Mcp);
    }

    #[test]
    fn config_is_selected() {
        let cli = parse(&["--config"]).unwrap();
        assert_eq!(cli.selected_mode(), Mode::Config);
    }

    #[test]
    fn mcp_and_config_conflict() {
        let err = parse(&["--mcp", "--config"]).unwrap_err();
        assert_eq!(err.kind(), clap::error::ErrorKind::ArgumentConflict);
    }

    #[test]
    fn generate_is_selected() {
        let cli = parse(&["-p", "a hero"]).unwrap();
        assert_eq!(cli.selected_mode(), Mode::Generate);
        assert_eq!(cli.prompt.as_deref(), Some("a hero"));
    }

    #[test]
    fn add_skill_is_selected() {
        let cli = parse(&["--add-skill"]).unwrap();
        assert_eq!(cli.selected_mode(), Mode::AddSkill);
    }

    #[test]
    fn generate_conflicts_with_mcp() {
        let err = parse(&["--mcp", "-p", "a hero"]).unwrap_err();
        assert_eq!(err.kind(), clap::error::ErrorKind::ArgumentConflict);
    }

    #[test]
    fn generate_conflicts_with_config() {
        let err = parse(&["--config", "--prompt", "a hero"]).unwrap_err();
        assert_eq!(err.kind(), clap::error::ErrorKind::ArgumentConflict);
    }

    #[test]
    fn add_skill_conflicts_with_generate() {
        let err = parse(&["--add-skill", "-p", "a hero"]).unwrap_err();
        assert_eq!(err.kind(), clap::error::ErrorKind::ArgumentConflict);
    }

    #[test]
    fn project_dir_requires_prompt() {
        let err = parse(&["--project-dir", "C:\\x"]).unwrap_err();
        assert_eq!(err.kind(), clap::error::ErrorKind::MissingRequiredArgument);
    }

    #[test]
    fn output_dir_requires_prompt() {
        let err = parse(&["--output-dir", "web/assets"]).unwrap_err();
        assert_eq!(err.kind(), clap::error::ErrorKind::MissingRequiredArgument);
    }

    #[test]
    fn add_skill_rejects_generation_dir_flag() {
        let err = parse(&["--add-skill", "--output-dir", "web"]).unwrap_err();
        assert_eq!(err.kind(), clap::error::ErrorKind::ArgumentConflict);
    }

    #[test]
    fn http_is_unknown() {
        let err = parse(&["--http"]).unwrap_err();
        assert_eq!(err.kind(), clap::error::ErrorKind::UnknownArgument);
    }

    #[test]
    fn mcp_with_http_is_unknown() {
        let err = parse(&["--mcp", "--http"]).unwrap_err();
        assert_eq!(err.kind(), clap::error::ErrorKind::UnknownArgument);
    }
}
