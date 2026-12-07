//! Directory-aware placement for standalone CLI generation.
//!
//! An explicit `--output-dir` wins over prompt placement. Otherwise the prompt
//! may name an exact project-relative directory (authorized for creation) or
//! ask the agent to choose a suitable existing directory through a private,
//! bounded, read-only listing tool. Rust keeps raw paths local and exposes only
//! opaque candidate IDs and sanitized structure labels to the model.

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use rig::tool::{Tool, ToolContext, ToolOutput};
use serde_json::json;

use crate::agent::ThinkingProvider;
use crate::workspace;

/// Maximum directory depth below the root to enumerate (root is depth 0).
pub const MAX_DEPTH: usize = 4;

/// Maximum number of candidate directories returned in one listing.
pub const MAX_ENTRIES: usize = 50;

/// Private tool name exposed to the placement agent.
pub const LIST_TOOL_NAME: &str = "list_directories";

/// Directory names that are never listed (hidden, private, dependency, build,
/// and repository metadata trees).
const SKIP_NAMES: &[&str] = &[
    ".git",
    ".svn",
    ".hg",
    ".idea",
    ".vscode",
    ".agents",
    ".plan",
    ".ai",
    ".cache",
    ".next",
    ".nuxt",
    ".turbo",
    ".yarn",
    ".pnpm-store",
    ".cargo",
    ".rustup",
    ".terraform",
    ".serverless",
    ".gradle",
    ".mvn",
    ".venv",
    "venv",
    "env",
    ".env",
    "node_modules",
    "bower_components",
    "vendor",
    "target",
    "dist",
    "build",
    "out",
    "coverage",
    "tmp",
    "temp",
    "__pycache__",
    ".DS_Store",
    "Thumbs.db",
];

/// Conventional directory names that are safe to surface in a structure label.
const SAFE_LABEL_NAMES: &[&str] = &[
    "assets",
    "images",
    "img",
    "media",
    "public",
    "static",
    "web",
    "frontend",
    "src",
    "app",
    "components",
    "marketing",
    "hero",
    "banners",
    "icons",
    "backgrounds",
    "illustrations",
    "graphics",
    "ui",
    "design",
    "brand",
    "logos",
    "photos",
    "gallery",
    "uploads",
    "resources",
    "content",
    "docs",
    "pages",
    "views",
    "layouts",
    "sections",
    "blocks",
    "widgets",
    "cards",
    "buttons",
    "avatars",
    "thumbnails",
    "covers",
    "headers",
    "footers",
    "sliders",
    "carousels",
    "features",
    "testimonials",
    "pricing",
    "about",
    "contact",
    "blog",
    "news",
    "products",
    "services",
    "portfolio",
    "team",
    "clients",
    "partners",
    "faq",
    "legal",
    "privacy",
    "terms",
];

/// Placement keywords that introduce an exact literal directory.
const PLACEMENT_KEYWORDS: &[&str] = &[
    "save under",
    "save in",
    "save to",
    "save into",
    "output to",
    "output in",
    "put in",
    "put into",
    "place in",
    "place into",
    "write to",
    "write in",
    "store in",
    "store under",
];

/// Discovery keywords that ask the agent to choose an existing folder.
const DISCOVERY_KEYWORDS: &[&str] = &[
    "most appropriate",
    "most suitable",
    "suitable",
    "appropriate",
    "existing folder",
    "existing directory",
    "choose a folder",
    "choose a directory",
    "find a folder",
    "find a directory",
    "pick a folder",
    "pick a directory",
    "select a folder",
    "select a directory",
    "best folder",
    "best directory",
];

/// A placement instruction extracted from the prompt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlacementInstruction {
    /// An exact project-relative directory was named (may be missing).
    ExplicitDir(PathBuf),
    /// The user asked the agent to discover an existing directory.
    Discover,
    /// No placement instruction was found.
    None,
}

/// Errors raised while resolving placement.
#[derive(Debug, thiserror::Error)]
pub enum PlacementError {
    #[error(
        "no placement instruction found; name a project-relative directory or use --output-dir"
    )]
    NoInstruction,
    #[error("the placement instruction is ambiguous; name one exact directory or use --output-dir")]
    Ambiguous,
    #[error("invalid output directory: {0}")]
    InvalidDir(#[from] workspace::WorkspaceError),
    #[error("the agent did not select a valid directory")]
    NoCandidate,
    #[error("the agent selected an unknown directory")]
    UnknownCandidate,
    #[error("the agent run exceeded its time budget")]
    TimedOut,
    #[error("the agent failed during placement: {0}")]
    Agent(String),
}

/// A sanitized candidate directory exposed to the model.
#[derive(Debug, Clone)]
pub struct Candidate {
    pub id: String,
    pub label: String,
}

/// Extract a placement instruction from the prompt.
///
/// An exact literal directory is a backtick-delimited token that parses as a
/// safe project-relative directory and appears near a placement keyword. A
/// discovery request is recognized by discovery keywords. If both are present,
/// the explicit literal wins (matching `--output-dir` precedence semantics).
pub fn parse_placement(prompt: &str) -> Result<PlacementInstruction, PlacementError> {
    let lower = prompt.to_lowercase();

    // Collect backtick-delimited literals that look like relative directories.
    let mut literals: Vec<String> = Vec::new();
    let mut chars = prompt.char_indices().peekable();
    while let Some((_, c)) = chars.next() {
        if c != '`' {
            continue;
        }
        let mut token = String::new();
        let mut closed = false;
        for (_, tc) in chars.by_ref() {
            if tc == '`' {
                closed = true;
                break;
            }
            token.push(tc);
        }
        if closed && !token.trim().is_empty() {
            literals.push(token.trim().to_owned());
        }
    }

    // A literal is a valid directory only if it parses as a folder destination
    // (no supported image extension) and is a safe relative path.
    let mut dirs: Vec<PathBuf> = Vec::new();
    for lit in &literals {
        if let Ok(workspace::Destination::Folder { rel_dir }) = workspace::parse_output_path(lit) {
            dirs.push(rel_dir);
        }
    }

    // Only accept a literal when it is near a placement keyword.
    let has_placement_keyword = PLACEMENT_KEYWORDS.iter().any(|k| lower.contains(k));

    if !dirs.is_empty() && has_placement_keyword {
        if dirs.len() > 1 {
            return Err(PlacementError::Ambiguous);
        }
        return Ok(PlacementInstruction::ExplicitDir(dirs.remove(0)));
    }

    if DISCOVERY_KEYWORDS.iter().any(|k| lower.contains(k)) {
        return Ok(PlacementInstruction::Discover);
    }

    Ok(PlacementInstruction::None)
}

/// Enumerate candidate directories beneath `root`, skipping hidden/private/
/// dependency/build/metadata trees and never following links or reparse points.
///
/// Returns the candidates (opaque IDs + sanitized labels) and a truncation
/// flag. The ID-to-path map is kept in Rust and never exposed to the model.
pub fn enumerate_candidates(root: &Path) -> (Vec<Candidate>, bool) {
    let (candidates, _, truncated) = enumerate_with_paths(root);
    (candidates, truncated)
}

/// Enumerate candidates with their relative paths (for ID resolution).
fn enumerate_with_paths(root: &Path) -> (Vec<Candidate>, HashMap<String, PathBuf>, bool) {
    let mut candidates = Vec::new();
    let mut paths = HashMap::new();
    let mut truncated = false;
    walk_with_paths(root, root, 0, &mut candidates, &mut paths, &mut truncated);
    (candidates, paths, truncated)
}

fn walk_with_paths(
    root: &Path,
    dir: &Path,
    depth: usize,
    out: &mut Vec<Candidate>,
    paths: &mut HashMap<String, PathBuf>,
    truncated: &mut bool,
) {
    if depth > MAX_DEPTH || out.len() >= MAX_ENTRIES {
        *truncated = true;
        return;
    }

    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(_) => return,
    };

    for entry in entries.flatten() {
        if out.len() >= MAX_ENTRIES {
            *truncated = true;
            return;
        }
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();

        if name.starts_with('.') || SKIP_NAMES.contains(&name.as_str()) {
            continue;
        }
        if workspace::is_reparse_point(&path) {
            continue;
        }
        let meta = match entry.metadata() {
            Ok(m) => m,
            Err(_) => continue,
        };
        if !meta.is_dir() {
            continue;
        }

        let rel = path.strip_prefix(root).unwrap_or(&path).to_path_buf();
        let label = sanitized_label(&rel, depth + 1);
        let id = format!("c{}", out.len());
        out.push(Candidate {
            id: id.clone(),
            label,
        });
        paths.insert(id, rel);

        walk_with_paths(root, &path, depth + 1, out, paths, truncated);
    }
}

/// Build a sanitized structure label from a relative path, using only safe
/// conventional segment names and a depth fallback for anything else.
fn sanitized_label(rel: &Path, depth: usize) -> String {
    let mut parts: Vec<String> = Vec::new();
    for comp in rel.components() {
        if let Component::Normal(seg) = comp {
            let name = seg.to_string_lossy().to_lowercase();
            if SAFE_LABEL_NAMES.contains(&name.as_str()) {
                parts.push(name);
            }
        }
    }
    if parts.is_empty() {
        format!("project subdirectory (depth {depth})")
    } else {
        parts.join(" ")
    }
}

/// The private directory-listing tool. It returns the pre-enumerated candidate
/// list (opaque IDs + labels) and refuses a second invocation.
struct ListDirectoriesTool {
    candidates: Vec<Candidate>,
    truncated: bool,
    count: Arc<AtomicUsize>,
}

#[derive(Debug, thiserror::Error)]
enum ListToolError {
    #[error("{0}")]
    Message(String),
}

impl Tool for ListDirectoriesTool {
    const NAME: &'static str = LIST_TOOL_NAME;

    type Args = serde_json::Value;
    type Output = ToolOutput;
    type Error = ListToolError;

    fn description(&self) -> String {
        "List candidate output directories in the project. Returns opaque \
         candidate IDs and sanitized structure labels. You may call this tool \
         at most once."
            .to_owned()
    }

    fn parameters(&self) -> serde_json::Value {
        json!({
            "type": "object",
            "properties": {},
            "additionalProperties": false
        })
    }

    async fn call(
        &self,
        _ctx: &mut ToolContext,
        _args: serde_json::Value,
    ) -> Result<ToolOutput, ListToolError> {
        let prev = self.count.fetch_add(1, Ordering::SeqCst);
        if prev > 0 {
            return Err(ListToolError::Message(
                "list_directories was already invoked; refusing a second call".to_owned(),
            ));
        }

        let items: Vec<serde_json::Value> = self
            .candidates
            .iter()
            .map(|c| json!({ "id": c.id, "label": c.label }))
            .collect();

        Ok(ToolOutput::json(json!({
            "candidates": items,
            "truncated": self.truncated
        })))
    }
}

/// Run the discovery agent to select an existing directory, returning the
/// authorized project-relative directory (or `None` when no suitable candidate
/// exists).
pub async fn run_discovery(
    thinking: &dyn ThinkingProvider,
    root: &Path,
    brief: &str,
) -> Result<Option<PathBuf>, PlacementError> {
    let (candidates, paths, truncated) = enumerate_with_paths(root);

    let tool = ListDirectoriesTool {
        candidates,
        truncated,
        count: Arc::new(AtomicUsize::new(0)),
    };

    let model = thinking
        .model()
        .map_err(|e| PlacementError::Agent(e.to_string()))?;

    let agent = rig::AgentBuilder::new(model)
        .preamble(
            "You select an existing project directory for a generated image. \
             Call the list_directories tool once to see candidate directories, \
             then reply with exactly one candidate id (for example `c0`) that \
             best fits the request, or reply with exactly `none` if no \
             candidate is suitable. Do not invent paths or ids.",
        )
        .tool(tool)
        .build();

    let prompt = format!(
        "Choose the most appropriate existing directory for this image \
         request. Reply with only the candidate id or `none`.\n\nRequest:\n{brief}"
    );

    let outcome = tokio::time::timeout(
        crate::agent::AGENT_TIMEOUT,
        agent.prompt(prompt).max_turns(4),
    )
    .await
    .map_err(|_| PlacementError::TimedOut)?;

    let response = outcome.map_err(|e| PlacementError::Agent(e.to_string()))?;
    let text = response.output().trim().to_owned();

    if text.eq_ignore_ascii_case("none") {
        return Ok(None);
    }

    // Accept a bare id, or an id embedded in a short reply.
    let id = text
        .split_whitespace()
        .find(|t| t.starts_with('c') && t[1..].chars().all(|c| c.is_ascii_digit()))
        .map(|t| t.to_owned())
        .ok_or(PlacementError::NoCandidate)?;

    paths
        .get(&id)
        .cloned()
        .ok_or(PlacementError::UnknownCandidate)
        .map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_literal_is_detected() {
        let p = "Create a hero and save under `web/assets/marketing`.";
        assert_eq!(
            parse_placement(p).unwrap(),
            PlacementInstruction::ExplicitDir(PathBuf::from("web/assets/marketing"))
        );
    }

    #[test]
    fn discovery_is_detected() {
        let p = "Create a hero in the most appropriate existing web asset folder.";
        assert_eq!(parse_placement(p).unwrap(), PlacementInstruction::Discover);
    }

    #[test]
    fn no_instruction_is_none() {
        let p = "Create a hero banner.";
        assert_eq!(parse_placement(p).unwrap(), PlacementInstruction::None);
    }

    #[test]
    fn explicit_wins_over_discovery() {
        let p = "Save under `web/assets` or choose the most appropriate folder.";
        assert_eq!(
            parse_placement(p).unwrap(),
            PlacementInstruction::ExplicitDir(PathBuf::from("web/assets"))
        );
    }

    #[test]
    fn ambiguous_literals_are_rejected() {
        let p = "Save under `web/assets` or `public/images`.";
        assert!(matches!(
            parse_placement(p).unwrap_err(),
            PlacementError::Ambiguous
        ));
    }

    #[test]
    fn literal_without_keyword_is_not_placement() {
        let p = "Use a `web/assets` style layout.";
        assert_eq!(parse_placement(p).unwrap(), PlacementInstruction::None);
    }

    #[test]
    fn enumeration_skips_private_and_build_trees() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        std::fs::create_dir_all(root.join("web/assets")).unwrap();
        std::fs::create_dir_all(root.join("node_modules/pkg")).unwrap();
        std::fs::create_dir_all(root.join(".git")).unwrap();
        std::fs::create_dir_all(root.join("dist")).unwrap();
        std::fs::create_dir_all(root.join("src/components")).unwrap();
        std::fs::write(root.join("secret.txt"), b"x").unwrap();

        let (candidates, _) = enumerate_candidates(root);
        let labels: Vec<&str> = candidates.iter().map(|c| c.label.as_str()).collect();
        assert!(labels.contains(&"web assets"));
        assert!(labels.contains(&"src components"));
        assert!(!labels.iter().any(|l| l.contains("node_modules")));
        assert!(!labels.iter().any(|l| l.contains("dist")));
        assert!(!labels.iter().any(|l| l.contains(".git")));
        // No file names are ever returned.
        assert!(!labels.iter().any(|l| l.contains("secret")));
    }

    #[test]
    fn enumeration_skips_reparse_points() {
        let tmp = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(outside.path().join("leak")).unwrap();
        let link = tmp.path().join("linked");
        #[cfg(windows)]
        crate::test_support::make_junction(outside.path(), &link).unwrap();
        #[cfg(not(windows))]
        std::os::unix::fs::symlink(outside.path(), &link).unwrap();

        let (candidates, _) = enumerate_candidates(tmp.path());
        assert!(!candidates.iter().any(|c| c.label.contains("linked")));
    }
}
