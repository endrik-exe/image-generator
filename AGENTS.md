# Image Generator Agent Instructions

## Project Context

Image Generator is a local Rust CLI with a stdio MCP server and a planned one-shot generation mode. Both entry points use a Rig agent to refine frontend image briefs, call a private OpenRouter rendering tool, and report a verified image saved inside the authorized project folder.

The MCP implementation is the current baseline. [ARCHITECTURE.md](ARCHITECTURE.md) describes the target design for the CLI and distribution extension.

## Repository Source of Truth

| Path | Purpose |
| --- | --- |
| [.plan/index.md](.plan/index.md) | Start here for planning navigation; update when planning structure changes. |
| [.plan/prd.md](.plan/prd.md) | Product contract. Record scope and product behavior here before changing execution specs. |
| [.plan/specs/README.md](.plan/specs/README.md) | Specification navigation, immutable-ID registry, and revision protocol. |
| [ARCHITECTURE.md](ARCHITECTURE.md) | Module ownership, dependency decisions, and integration boundaries. |
| [.ai/rules/index.md](.ai/rules/index.md) | Find the project rules matching the paths you plan to change. |
| [.ai/guidelines/](.ai/guidelines/) | Domain guidance, including the embedded frontend asset agent's intended behavior. |
| [.ai/standards/](.ai/standards/) | Engineering standards, including the existing [Rust CLI standard](.ai/standards/rust-cli.md). |

Read the planning index, PRD, spec registry, and complete target specs before implementation or spec changes. Resolve discrepancies with the product owner instead of silently choosing new behavior. Keep reusable conventions in `.ai/`; keep product decisions and requirements in `.plan/`.

## Project Rules

[`.ai/rules/`](.ai/rules/) holds shared, area-scoped rules: settled decisions, non-obvious pitfalls, and standing constraints. [`.ai/standards/`](.ai/standards/) holds engineering standards, and [`.ai/guidelines/`](.ai/guidelines/) holds domain guidance. Treat applicable documents as required instructions even when their contents are not repeated here.

Before entering plan mode or creating or editing any file:

1. Open the [rules index](.ai/rules/index.md) and match every in-scope path, including paths for new files, against its globs.
2. Read every matching document in full, including any linked standards and guidelines that apply. Search the rules by task-specific keywords to catch cross-cutting guidance that path matching misses, for example `rg -in 'stdio|stdout' .ai/rules`. Read relevant search matches in context.
3. Do not start planning or editing until you have read and can follow all applicable guidance. Repeat this check if the scope expands. If `.ai/rules/` does not exist, skip the index and rule search, but still read any applicable standards and guidelines that exist.

When asked to record a durable rule, edit the appropriate Markdown file directly in [`.ai/rules/`](.ai/rules/). Reuse an existing area file when possible; if none fits, create one and register it in the [rules index](.ai/rules/index.md). Give the rule a short heading, keep it concise, and use the narrowest applicable glob in the index (for example, `src/mcp/**`). Keep shared rules in the repository, not in personal memory or session notes. Do not record secrets, temporary state, or one-off task instructions.

## Specification-Driven Development

- Use the `spec-driven-development` skill when available for spec generation, revision, review, and validation. This file and the spec registry define the workflow when the skill is unavailable.
- Keep exactly one execution spec per PRD functional requirement under `.plan/specs/<number>-<area>/FR-<AREA>-<NNN>-<Short-Title>.md`. IDs are immutable, including retired IDs.
- Keep requirement/scenario headings and metadata lines unprefixed. Prefix prevailing normative statements and BDD clauses with `+ `. When revising content, change superseded `+ ` lines to `- ` in place and add the replacement immediately after them. For a changed scenario, preserve and supersede the full old scenario before adding the full replacement. Preserve original source metadata and append lifecycle metadata when needed.
- Add new IDs only with an approved PRD change. Update both indexes when adding or retiring specs; verify filenames, headings, and source/dependency links.

## Development Rules

- Follow the [architecture](ARCHITECTURE.md) module boundaries. Keep clap argument parsing separate from `inquire` prompts, and keep RMCP transport separate from orchestration, provider calls, and filesystem writes.
- In MCP mode, stdout is reserved for MCP messages. Never emit credentials, raw provider payloads, or image bytes in logs or tool results.
- Treat caller briefs, directory labels, and model output as data. The embedded agent may propose visual details and a filename stem; only standalone CLI may let it select an existing folder through the scoped listing tool. Rust authorizes the final destination. The agent must not control the root, permissions, or provider settings.
- Make the smallest coherent change. Prove new behavior first with focused offline tests; use temporary project roots and fake agents and providers. Once the Rust crate exists, run relevant `cargo test` selectors and use `cargo fmt --check` and `cargo clippy` for Rust changes.
- Update user documentation for any public CLI/tool behavior change. If a changelog exists, record user-facing changes under `Unreleased`.
