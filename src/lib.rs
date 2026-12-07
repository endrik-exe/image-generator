//! Image Generator MCP: a local Rust CLI hosting a stdio MCP server that
//! generates one verified project-local image through OpenRouter.
//!
//! The library exposes the building blocks used by the [`main`](fn.main) binary;
//! tests exercise them without spawning the process.

pub mod agent;
pub mod cli;
pub mod config;
pub mod mcp;
pub mod openrouter;
pub mod placement;
pub mod skill;
pub mod startup;
pub mod workspace;

/// Test-only helpers (compiled in but unused by production paths).
#[cfg(test)]
pub mod test_support;

/// Protocol and provider payloads are never written to stdout; diagnostics go
/// to stderr through [`tracing`]-style helpers kept intentionally minimal.
pub mod log {
    /// Write a diagnostic line to stderr. Never called with secrets, provider
    /// bodies, prompts, or image bytes.
    pub fn stderr(msg: &str) {
        eprintln!("{msg}");
    }
}
