//! Clap 4 command-line parsing for the three public modes.
//!
//! `parse()` must never read settings, credentials, or the filesystem: help,
//! version, and invalid-argument reporting are fully static.

use clap::{ArgGroup, Parser};

/// The single top-level command. Exactly one mode must be selected; `--http`
/// is not a real mode and is rejected as an unknown flag by clap.
#[derive(Parser, Debug)]
#[command(
    name = "image-generator",
    version,
    about = "Local stdio MCP server that generates one verified project-local image via OpenRouter",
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
        match (self.mcp, self.config) {
            (true, false) => Mode::Mcp,
            (false, true) => Mode::Config,
            (false, false) => Mode::Help,
            // clap's `ArgGroup::multiple(false)` makes this unreachable, but
            // remain explicit so a future edit cannot silently pick one.
            (true, true) => Mode::Help,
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
