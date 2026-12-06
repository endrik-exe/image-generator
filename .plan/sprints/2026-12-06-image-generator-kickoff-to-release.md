# Image Generator: Kickoff to First Release

| Field | Value |
| --- | --- |
| Plan date | 2026-12-06 |
| Starting point | Documentation-only repository; no Cargo manifest, Rust sources, or tests |
| Governing scope | [PRD](../prd.md) and all six [execution specs](../specs/README.md), approved by the project owner on 2026-12-06 |
| Design references | [Architecture](../../ARCHITECTURE.md), [Rust CLI standard](../../.ai/standards/rust-cli.md), [local generation rules](../../.ai/rules/local-generation.md), and [frontend asset agent guideline](../../.ai/guidelines/frontend-asset-agent.md) |
| Delivery model | Five ordered review gates, not calendar commitments. Review each gate's evidence before marking it complete. |

## Outcome and boundaries

Deliver a release-buildable Rust binary that configures OpenRouter locally, starts a stdio MCP server in the launched project, and generates one verified image through `generate-image`. This plan does not change the product contract. HTTP transport, remote or per-call project roots, image editing, batch generation, and application code changes remain out of scope.

| Sprint | Goal | Depends on | Exit evidence |
| --- | --- | --- | --- |
| [1](#sprint-1--rust-foundation-and-cli) | Build the crate and verify CLI modes | Approved scope | Local build; process tests for help and invalid flags |
| [2](#sprint-2--configuration-and-stdio) | Persist settings and serve the public tool over stdio | 1 | Offline setup and subprocess MCP tests |
| [3](#sprint-3--workspace-and-image-rendering) | Verify and publish a provider image safely | 2 | Mock provider and filesystem tests, including target-platform evidence |
| [4](#sprint-4--rig-delegation-and-end-to-end-flow) | Run the real agent tool loop through MCP | 2, 3 | Offline end-to-end calls through RMCP and Rig |
| [5](#sprint-5--release-verification-and-handoff) | Validate the release binary and document setup | 1–4 | Release build, client smoke test, and sign-off |

## Sprint 1 — Rust Foundation and CLI

**Traceability:** [FR-CLI-001](../specs/1-cli/FR-CLI-001-Command-Modes.md), CLI parsing and early exits. Real stdio startup follows in Sprint 2.

- [ ] Verify the Rust toolchain and formatter/linter components. Initialize the existing repository as a Cargo binary with `cargo init --bin --name image-generator --vcs none`; add a build-output ignore if needed. Track `Cargo.lock`. Choose and record the toolchain and dependency versions as they are introduced.
- [ ] Implement clap 4 mode parsing in `src/cli.rs` and keep startup/dispatch separate. No arguments and `--help` exit 0 without reading config. Reject `--mcp --config`, `--http`, and unknown flags before runtime initialization. Temporary mode handlers must fail explicitly rather than pretend to work.
- [ ] Identify the release target platforms and the checks available on each. Check which native credential adapters and root-confined filesystem operations are viable, with a Windows-first check in the current environment. Carry findings into Sprints 2 and 3; do not advertise targets whose critical checks have not passed.

**Gate:** `cargo check --locked`, `cargo fmt --check`, and focused CLI tests pass; subprocess evidence confirms parsing and help work without settings or credentials.

## Sprint 2 — Configuration and Stdio

**Traceability:** [FR-CLI-001](../specs/1-cli/FR-CLI-001-Command-Modes.md), [FR-CLI-002](../specs/1-cli/FR-CLI-002-Interactive-Configuration.md), and [FR-MCP-001](../specs/2-mcp/FR-MCP-001-Tool-Discovery-and-Invocation.md). Real generation and filesystem validation remain for Sprints 3–4.

- [ ] Implement the `inquire` wizard and a config loader. Persist non-secret defaults in `~/.image-generator/` after confirmation, independently of the startup project. Use native credential storage for the key, with no plaintext fallback. Preserve unchanged values and honor `OPENROUTER_API_KEY` at runtime without persisting it. Test with an isolated home and fake credential store; verify the real adapter on each release target before sign-off.
- [ ] Wire Tokio and RMCP stdio. Resolve the canonical startup working directory once, fail on missing credentials without prompting, and keep diagnostics on stderr. Verify graceful termination when the client closes stdin.
- [ ] Publish the one `generate-image` tool schema. Implement field constraints, optional `null` semantics, `overwrite: false`, and MCP error mapping against a fake generation service. Keep the private render tool out of discovery and do not treat fake success as a production feature.

**Gate:** Setup tests cover save, cancel, cross-project defaults, unavailable credential storage, noninteractive termination, and key precedence without writing a real secret. An MCP subprocess test verifies initialization, discovery, invalid calls, protocol-only stdout, and startup failure without a key. No live provider call.

## Sprint 3 — Workspace and Image Rendering

**Traceability:** [FR-IMG-002](../specs/3-image-generation/FR-IMG-002-OpenRouter-Image-Rendering.md), [FR-IMG-003](../specs/3-image-generation/FR-IMG-003-Workspace-Output-and-Reporting.md), and the destination-validation portion of [FR-MCP-001](../specs/2-mcp/FR-MCP-001-Tool-Discovery-and-Invocation.md).

- [ ] Implement destination parsing and authorization. Preserve explicit filenames and accept folder-only destinations with a validated kebab-case stem and `.webp`. Reject folder overwrite, traversal, platform aliases, unsafe link/reparse-point destinations, and known collisions at the appropriate preflight stage. A folder-only collision can only be checked after the stem is known.
- [ ] Implement the OpenRouter Images API adapter. Request one inline image with the effective model and destination encoding. Map only supported supplied options; reject unsupported options and malformed responses. Bound timeouts, redact errors, and do not retry an ambiguous paid submission. If a safe retry is implemented, verify the one-retry limit.
- [ ] Verify the image bytes, then publish through root-confined operations with atomic no-clobber or explicitly authorized replacement. Build the response from a typed publication receipt. Verify that invalid images and failed replacements do not change existing files. Do not substitute a resolve-then-write path check for race-safe operations; fail closed if the platform cannot provide the required guarantees.

**Gate:** Mock provider and temporary-workspace tests prove both destination forms, correct parameter mapping, invalid output rejection, zero image requests for known unsafe destinations/collisions, no duplicate requests after ambiguous failures, and correct output metadata. Verify concurrent writes and link/reparse-point behavior on each intended release target before enabling publication there.

## Sprint 4 — Rig Delegation and End-to-End Flow

**Traceability:** [FR-IMG-001](../specs/3-image-generation/FR-IMG-001-Brief-Enrichment-and-Delegation.md), with final integration of [FR-MCP-001](../specs/2-mcp/FR-MCP-001-Tool-Discovery-and-Invocation.md), [FR-IMG-002](../specs/3-image-generation/FR-IMG-002-OpenRouter-Image-Rendering.md), and [FR-IMG-003](../specs/3-image-generation/FR-IMG-003-Workspace-Output-and-Reporting.md).

- [ ] Implement the request-scoped Rig agent and reviewable preamble. Give it the brief and whether a stem is needed; expose only the private `render_image` tool. Bind trusted settings in Rust. Never send the local destination, project contents, or credential material to the thinking model.
- [ ] Enforce turn/time bounds and at most one authorized render invocation. A missing or failed render yields an MCP error; a committed receipt is the source of truth even if the model's final text says otherwise. Keep state isolated between calls.
- [ ] Wire the production coordinator into the MCP tool. Use a fake thinking model with the real Rig tool loop, a mocked Images API, and temporary roots to verify the complete flow. Exercise preflight ordering, invalid or repeated tool calls, a model claiming it saved a file without rendering, and a committed image followed by misleading model text.

**Gate:** An offline MCP subprocess test exercises both a caller-named file and a folder-derived file through Rig and the renderer. Both return verified metadata; failures return redacted MCP errors without extra paid requests or unsafe writes. No stub handler remains in the release path.

## Sprint 5 — Release Verification and Handoff

**Traceability:** All six specs and the [PRD acceptance criteria](../prd.md#4-acceptance).

- [ ] From a clean checkout, run `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings`, `cargo test --locked`, and `cargo build --release --locked`. Run target-specific credential and publication checks on each advertised platform and record the outcomes. CI, if used, must not require provider credentials.
- [ ] Document building the binary, `--help`, `--config`, `~/.image-generator/`, secure key storage and the environment override, and configuring a stdio client to launch `--mcp` from the intended project. Include one explicit-file and one folder example, overwrite behavior, and troubleshooting for missing keys or unsupported settings. Update the changelog if one exists.
- [ ] Smoke-test the release binary with a local MCP client and a clean fixture project. Before release, confirm that the selected default thinking model can call the private tool through the pinned Rig version. Start with the offline test evidence; if a live provider check is needed, obtain separate approval for the brief and cost before sending anything. Never send private project data. If default-model delegation is unverified, leave the release gate open.
- [ ] Record the tested artifact, toolchain, supported targets, command results, and any unresolved limitations. Request release sign-off; this plan does not authorize publication, tagging, or a paid request.

**Done:** The release binary can be configured without plaintext secrets and used from an MCP client to generate one verified project-local image. Every approved requirement has passing evidence, including stdio cleanliness, destination containment, and protection of existing images. A failed or unverified gate must be called out, not waived silently.
