# Standalone CLI Generation and crates.io Release

| Field | Value |
| --- | --- |
| Date | 2026-12-07 |
| Status | PRD revision 0.3 approved for implementation across all four sprints; published to crates.io as `image-generator-mcp` v0.1.0 on 2026-12-07. Next release is v0.1.1 (caller-supplied project styling in the bundled skill). |
| Baseline | Commit `4b964d0`; extends the [kickoff plan](2026-12-06-image-generator-kickoff-to-release.md) rather than restarting at Cargo initialization |
| Governing references | [PRD](../prd.md), [specification set](../specs/README.md), [architecture](../../ARCHITECTURE.md), [CLI standard](../../.ai/standards/rust-cli.md), [local generation rules](../../.ai/rules/local-generation.md) |
| Release outcome | A user installs the crate with Cargo, runs `image-generator -p ...` without MCP, or installs a project-local skill with `--add-skill`. `--config` and `--mcp` continue to work. |

## Current implementation and gaps

| Area | Evidence at the baseline | Delta for this release |
| --- | --- | --- |
| CLI and startup | [CLI parser](../../src/cli.rs) handles help, `--config`, and `--mcp`. [Startup](../../src/startup.rs) loads settings, resolves credentials, and constructs providers in the MCP route. | Add a one-shot mode, an optional project root, and an explicit output folder. Share startup dependencies without coupling the one-shot mode to RMCP. |
| Configuration | [Settings](../../src/config/settings.rs), [wizard](../../src/config/wizard.rs), and [keyring adapter](../../src/config/keyring.rs) are implemented. | Reuse `~/.image-generator/config.json`, the OS credential store, and the environment override. No new project config or secret storage. Verify the native backend on each published target. |
| MCP and Rig | [MCP handler](../../src/mcp/mod.rs) requires `output_path`. The [agent](../../src/agent/mod.rs) calls one private render tool; the destination is always supplied by the host and the model can only supply a filename stem. [Existing subprocess coverage](../../tests/mcp_discovery.rs) checks discovery, not an end-to-end render. | Keep MCP input and tools unchanged. Add CLI-only directory discovery and a validated placement decision, then share rendering and publication. Prove both front doors with offline calls. |
| Renderer and filesystem | [OpenRouter adapter](../../src/openrouter/mod.rs) decodes inline base64 and identifies format. [Workspace code](../../src/workspace/mod.rs) preflights links, then publishes using ordinary paths. | Verify actual decodability, not just a recognizable signature. The preflight and later writes are separate; a directory change between them is not covered by the current check. Make race-safe confinement and Windows junction/reparse handling release blockers for both modes. |
| Packaging | [Cargo.toml](../../Cargo.toml) defines `image-generator` `0.1.0` and declares MIT; [README](../../README.md) documents a local build. No root license file is present. | Confirm licensing and add the approved license text and release metadata. The [crates.io registry record](https://crates.io/crates/image-generator) shows `image-generator` is already owned by another project. Use a distinct package name while keeping the executable name. |

**Baseline verified on Windows:** `cargo test --locked` passed 34 tests (33 unit, one subprocess); `cargo fmt --check` and `cargo clippy --locked --all-targets -- -D warnings` passed. This is evidence of work through parts of the configuration, MCP, render, and agent sprints, not proof that all original release gates passed. No live OpenRouter or registry upload was attempted.

## CLI and placement summary

Examples show the intended interface, not current commands:

```powershell
image-generator -p 'Create a landing-page hero and save it in the most appropriate existing web asset folder.' --project-dir 'C:\work\site'
image-generator -p 'Create a landing-page hero and save it under `web/assets/marketing`.'
image-generator -p 'Create a landing-page hero.' --output-dir 'web\assets\marketing'
```

- `-p` / `--prompt` selects one-shot generation. `--project-dir <DIR>` selects an existing project root; default to the starting working directory. Resolve it once without changing the process working directory. `--project-dir` and `--output-dir` apply only to `-p`. One-shot generation conflicts with `--mcp` and `--config` and does not prompt interactively.
- **Precedence:** an explicit project-relative `--output-dir` wins; otherwise follow the placement instruction in the prompt. An instruction can name an exact project-relative directory or ask the agent to choose a suitable existing directory (for example, an existing `web/assets` for a landing page). A prompt with no placement instruction and no override fails with guidance to supply one. Do not silently choose the project root or a global output location.
- A missing directory may be created only if the user named that exact safe path in the prompt or via `--output-dir`. Check the exact requested path against the original user input in Rust; the agent cannot authorize a new directory just by proposing one. Document an unambiguous literal-path syntax and fail closed if the reference is unclear. The shared publisher creates the directory as needed after successful rendering and verification; the model gets no directory-creation tool.
- When the instruction asks for an existing directory, the CLI-only agent uses scoped listing to choose among existing candidates. If no suitable safe candidate exists, the choice is ambiguous, or the result cannot be validated, exit nonzero and explain that no suitable output directory was found. Suggest specifying the exact folder or using `--output-dir`. Do not call the Images API or create output in that case. A thinking-model call may already have occurred.
- One-shot output is one derived `.webp`, never overwriting an existing file. Print the verified saved path to stdout; send actionable errors to stderr. Existing MCP explicit filenames, fields, and overwrite rules do not change. Do not add an MCP filesystem tool, HTTP transport, arbitrary filesystem access, or shell execution.

## Delivery sprints

### Sprint 1 — Contract update and shared CLI entry point

- [x] Record the CLI and distribution scope in [PRD revision 0.2](../prd.md) and update the [spec registry](../specs/README.md). [FR-CLI-001](../specs/1-cli/FR-CLI-001-Command-Modes.md) governs dispatch, [FR-CLI-002](../specs/1-cli/FR-CLI-002-Interactive-Configuration.md) governs shared configuration, and [FR-CLI-003](../specs/1-cli/FR-CLI-003-Standalone-Generation.md) defines the one-shot CLI contract.
- [x] Add typed flags and mode dispatch. Extract shared config, credential, and provider construction from `run_mcp`; use the existing `ThinkingProvider` and `Renderer` seams. Complete the explicit `--output-dir` path using the existing generation coordinator without introducing a second renderer or publisher. Reject invalid roots or conflicting arguments before provider work.

**Gate:** Parse and subprocess tests cover help without credentials, conflicts, selection from another working directory, and the one-shot mode without an MCP handshake. Existing MCP discovery still exposes only `generate-image`.

### Sprint 2 — Directory-aware placement with private Rig tools

**Traceability:** [FR-CLI-004](../specs/1-cli/FR-CLI-004-Directory-Aware-Placement.md) and [FR-IMG-001](../specs/3-image-generation/FR-IMG-001-Brief-Enrichment-and-Delegation.md).

- [x] Add a bounded, read-only Rig directory-listing tool for the CLI agent. Rust enumerates directories only within the selected root. It excludes links/reparse points, hidden/private directories, metadata, dependency and build trees; caps depth, entries, calls and elapsed time; and returns explicit truncation rather than pretending the listing is complete. No file contents, file names, absolute paths, or sensitive directory names are read into model context. Keep actual directory paths local: expose opaque candidate IDs and safe structure labels, e.g. a nested web asset folder, and use safe conventional path segments only where the documented privacy rules allow them.
- [x] Define a typed placement decision: select a listed existing candidate, use an exact user-authorized path, or return no suitable destination. Separate user-authorized placement from visual prompt enrichment; only the visual brief and render parameters reach the Images API. Treat listing results and tool arguments as data. Keep write permissions and final path validation in Rust; allow at most one authorized render after placement succeeds.
- [x] Add fixture projects for nested web assets, multiple plausible folders, no suitable folder, an exact missing path, and an explicit override. Verify unknown candidate IDs and output suggestions that are not grounded in the prompt or listing cannot cause directory creation or a render.

**Gate:** With the real Rig tool loop and fake thinking model, a project-structure hint resolves to the corresponding existing directory, an exact missing path is authorized for creation, and no-match produces a useful nonzero exit with zero render calls. Verify outbound model context excludes sensitive or raw workspace data.

### Sprint 3 — Shared writer and end-to-end acceptance

**Traceability:** [FR-IMG-002](../specs/3-image-generation/FR-IMG-002-OpenRouter-Image-Rendering.md), [FR-IMG-003](../specs/3-image-generation/FR-IMG-003-Workspace-Output-and-Reporting.md), and [FR-MCP-001](../specs/2-mcp/FR-MCP-001-Tool-Discovery-and-Invocation.md).

- [x] Address the existing publication gap before shipping either mode: keep authorization anchored to a trusted root throughout directory traversal, creation, staging, and commit. Revalidate an existing inferred destination as existing at publication, not as authorization to recreate it. Exercise links, junctions/reparse points, concurrent changes, and no-clobber behavior on each supported target. Fail closed where the confinement or atomic publication guarantee cannot be demonstrated.
- [x] Verify the rendered image is decodable and matches the requested encoding. Keep typed publication receipts and safe user-facing error types; do not send filesystem error details or raw provider/model errors back to the model. Confirm a committed receipt remains authoritative even if later model text fails or disagrees.
- [x] Run both CLI and MCP end-to-end with isolated settings, fake credentials and models, a mock Images API, and disposable workspaces. Verify `--output-dir` precedence, prompt-directed directory creation, discovered-folder selection, no placement/no match, collision preservation, invalid image refusal, and existing MCP `output_path` behavior. Retain the original release gate for default model delegation; a live check needs separate approval and no private project data.

**Gate:** Both entry points return success only for a verified publication. Failures produce no outside writes or unintended replacement. Windows release checks pass before claiming Windows support; evaluate macOS/Linux separately rather than inferring support from a build.

### Sprint 4 — Project skill, packaging, and release

**Traceability:** [FR-DIST-001](../specs/4-distribution/FR-DIST-001-Cargo-Installation.md) and [FR-DIST-002](../specs/4-distribution/FR-DIST-002-Project-Skill-Installation.md).

- [x] Add the mutually exclusive `--add-skill` mode and bundle a trusted Agent Skills template. Install it offline at `.agents/skills/image-generator/SKILL.md` under the startup working directory before loading any provider settings. Verify clean install, idempotence, preservation of custom files, and refusal of unsafe paths in temporary projects.
- [x] Test the skill in a compatible host or a controlled host fixture with fake MCP tools and subprocesses. Exercise MCP preference, CLI fallback, approved Cargo bootstrap, missing Cargo warning, and no backend switch after a submitted render. Verify the packaged template uses the final published crate name; test the installed binary's `--add-skill` from outside the source checkout.

- [x] Confirm a distinctive available package name and ownership before changing `[package].name`. `image-generator-mcp` is a candidate: the [registry endpoint](https://crates.io/api/v1/crates/image-generator-mcp) returned 404 on 2026-12-07; recheck before release, including registry naming rules. Keep `[[bin]] name = "image-generator"` (and the existing library name), and update the lockfile and subprocess target checks as needed. Do not instruct users to install the unrelated `image-generator` crate.
- [x] Confirm license and public source rights with the owner. Set release version, actual repository URL, description, readme and license metadata. Audit `cargo package --list` for internal planning files, secrets, build outputs, and test data; include the lockfile and all files needed to build. Document the supported Rust version (currently declared `1.95`), verified platforms, config, project/placement flags, no-match behavior, and both usage modes.
- [x] From a clean checkout run `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings`, `cargo test --locked`, `cargo build --release --locked`, `cargo package --list --locked`, and `cargo publish --dry-run --locked`. Test `cargo install --path . --locked --root <temp-root>` and invoke the installed binary from outside the repository. Confirm the Cargo `bin` directory must be on `PATH`; don't require a system-wide install or administrator rights.
- [x] After owner approval of the public package name, version, and contents, have the authorized owner or approved release workflow publish to crates.io. Use Cargo's credential mechanism, never a token in chat or source. Then verify registry installation with `cargo install <approved-crate-name> --locked --root <temp-root>`, run installed `image-generator --version` and CLI/MCP smoke tests, and record the public release URL and verified install command. Do not treat a successful dry-run as publication.
- [x] Published `image-generator-mcp` v0.1.0 to crates.io on 2026-12-07 (https://crates.io/crates/image-generator-mcp). Verified a clean registry install with `cargo install image-generator-mcp --locked --root <temp-root>`; the installed `image-generator --version` reported `image-generator 0.1.0` and `--help` worked outside the checkout.

**Gate:** A clean registry install provides `image-generator`, and smoke tests pass outside the checkout, including offline installation of the bundled skill. Verify all fallback branches without paid rendering. If approval, platform verification, or default model verification is missing, report the blocker and stop short of publication.

References: [Cargo publishing guide](https://doc.rust-lang.org/cargo/reference/publishing.html) · [cargo install](https://doc.rust-lang.org/cargo/commands/cargo-install.html).
