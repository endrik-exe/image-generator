# Product Requirements Document: Image Generator MCP

| Field | Value |
| --- | --- |
| Document | Initial product contract |
| Version | 0.1 |
| Date | 2026-12-06 |
| Status | MCP baseline approved by the project owner on 2026-12-06 |
| Sources | Project owner's brief and follow-up decisions |
| Revision 0.2 | 2026-12-07 — standalone CLI generation, directory-aware placement, and crates.io distribution requested by the project owner |
| Current revision | 0.8 — 2026-12-09; npm distribution |
| Revision 0.3 approval | Approved by the project owner on 2026-12-07 for implementation across all four follow-on sprints. Publication and live provider calls still require separate approval. |
| Revision 0.4 | 2026-12-07 — agent-driven output placement: the embedded agent proposes the project-relative output path through the private tool's `output` argument; Rust validates and confines it. The private tool is renamed `generate_image`. |
| Revision 0.5 | 2026-12-07 — crates.io release: the package is renamed to `image-generator-mcp` (the executable stays `image-generator`) and published as v0.1.0 at https://crates.io/crates/image-generator-mcp. |
| Revision 0.6 | 2026-12-07 — the bundled skill instructs the caller to analyze the project's own styling (theme, colors, typography, component styles) and pass it in the brief, because the embedded agent cannot read the project. Version bumped to 0.1.1 for the next release. |
| Revision 0.7 | 2026-12-08 — the bundled skill carries a `version` field matching the executable, and `--add-skill` overwrites an installed skill only when the installed version is lower than the executable's version. |
| Revision 0.8 | 2026-12-09 — npm distribution: the executable is also published as `image-generator-mcp` on npm with prebuilt binaries for Windows, Linux, and macOS (x64 and arm64), installed with `npm install -g image-generator-mcp`. |

## 1. Purpose and scope

A developer or IDE agent can describe a frontend asset and receive one usable file in a local project. The same Rust binary supports direct CLI generation and a stdio MCP server. Both use the embedded Rig agent and a shared renderer and publisher; neither requires a separate prompt-enhancement subagent or download step.

**In scope:** Interactive OpenRouter configuration, `-p` one-shot generation with a selected project root and directory-aware placement, the existing stdio MCP tool with a required project-relative destination, distribution through crates.io and npm, and a project-local Agent Skill installer.

**Out of scope:** HTTP MCP transport and `--http`, remote filesystem writes, client-selected project roots per MCP call, workspace discovery through MCP, arbitrary filesystem tools, image editing from source files, batch output, and application code changes. CLI selection of a local project root does not change MCP's fixed startup root. Outbound HTTPS to OpenRouter is a provider connection, not an MCP transport.

## 2. Functional requirements

### FR-CLI-001 — Command Modes

+ `image-generator` with no arguments or `--help` SHALL display help without starting MCP, loading credentials, or contacting OpenRouter.
- `--mcp` SHALL serve MCP over stdio using the process's startup working directory as its fixed project root. `--config` SHALL be a standalone interactive mode. The CLI SHALL reject conflicting modes and `--http`.
- `--mcp` SHALL serve MCP over stdio using the process's startup working directory as its fixed project root. `--config` SHALL run standalone interactive setup. `-p` / `--prompt` SHALL generate once without starting MCP or asking for interactive input. These modes SHALL be mutually exclusive; `--http` SHALL remain unsupported.
+ `--mcp` SHALL serve stdio MCP with the startup working directory as its fixed root. `--config` SHALL run standalone setup. `-p` / `--prompt` SHALL generate once without starting MCP or asking for interactive input. `--add-skill` SHALL install only the project-local skill into the startup working directory. These modes SHALL be mutually exclusive; `--http` SHALL remain unsupported.

### FR-CLI-002 — Interactive Configuration

+ `--config` SHALL let users set or replace the OpenRouter key, and independently change the default thinking model and image model. Existing values SHALL be retained unless changed. Cancellation before confirmation SHALL leave existing settings untouched.
+ Non-secret settings, including both model defaults, SHALL be saved in `~/.image-generator/` under the current user's home directory and shared across that user's projects.
+ The API key SHALL be entered without echoing the secret and saved separately in per-user secure credential storage, not in the configuration files or project files. The optional `OPENROUTER_API_KEY` environment variable SHALL take precedence at runtime and SHALL NOT be copied into persistent settings automatically.
+ The default thinking model SHALL be a tool-capable OpenRouter text model. The built-in image model SHALL be `openai/gpt-image-2`. Setup SHALL NOT require a live or paid provider call.

### FR-CLI-003 — Standalone Generation

+ `-p` / `--prompt` SHALL accept a nonblank image brief. `--project-dir <DIR>` SHALL select an existing local directory for that invocation; omission SHALL use the startup working directory. `--project-dir` and `--output-dir` SHALL be valid only with a prompt.
+ Standalone generation SHALL use the same OpenRouter settings, credentials, renderer, and publisher as MCP. On success, print the verified saved path to stdout and exit zero. On failure, exit nonzero with an actionable stderr diagnostic.

### FR-CLI-004 — Directory-Aware Placement

- `--output-dir <RELATIVE_DIR>` SHALL override the prompt's placement instruction. Without the flag, the user SHALL direct placement in the prompt, either by naming an exact project-relative directory or by asking the agent to choose a suitable existing directory.
- For existing-directory discovery, a private CLI-only tool SHALL let the agent inspect a bounded view of the selected project structure. Rust SHALL keep raw paths and project contents local and validate the agent's selected candidate. Only a directory explicitly and unambiguously requested by the user MAY be created; an inferred directory SHALL already exist.
- If no valid destination can be determined, the CLI SHALL explain the failure and how to specify a directory, exit nonzero, and neither request image rendering nor create output.
+ `--output-dir <RELATIVE_DIR>` SHALL bind the output folder and take precedence over any path the agent proposes. Without the flag, the embedded agent SHALL propose the full project-relative output path through the private tool's `output` argument; Rust SHALL validate and confine that path before any render or write.
+ The agent SHALL NOT receive a directory-listing or filesystem tool. Rust SHALL keep raw paths and project contents local and authorize the final destination. A proposed path that escapes the root, is unsafe, or is not a concrete filename SHALL fail before image rendering or workspace writes.
+ If no valid destination can be authorized, the CLI SHALL explain the failure and how to specify a directory, exit nonzero, and neither request image rendering nor create output.

### FR-MCP-001 — Tool Discovery and Invocation

+ MCP discovery SHALL expose only `generate-image`. Both `prompt` and `output_path` SHALL be required. The tool SHALL accept optional `model`, `size`, `quality`, and `overwrite` inputs as defined in [FR-MCP-001](specs/2-mcp/FR-MCP-001-Tool-Discovery-and-Invocation.md); `overwrite` SHALL default to `false`.
+ Invalid requests SHALL fail before agent or provider work. Failures SHALL be reported as MCP errors rather than success text.

### FR-IMG-001 — Brief Enrichment and Delegation

- The embedded Rig agent SHALL enrich the visual brief without changing the caller's intent and SHALL invoke a private render tool. For folder-only requests, it SHALL suggest a short kebab-case filename stem. It SHALL preserve explicit filenames and SHALL NOT control destination folders, permissions, or render options.
- In both modes, the embedded Rig agent SHALL enrich the visual brief without changing the caller's intent and invoke a private render tool once placement is authorized. For folder output it SHALL suggest a short kebab-case filename stem. Only standalone CLI may use the agent to select a listed directory under `FR-CLI-004`; Rust SHALL authorize that choice. The agent SHALL NOT change an explicit filename, the project root, permissions, or render options.
+ In both modes, the embedded Rig agent SHALL enrich the visual brief without changing the caller's intent and invoke the private `generate_image` tool exactly once. The tool SHALL accept the enriched `prompt` and a project-relative `output` path; Rust SHALL validate and confine that path. The agent SHALL NOT change an explicit caller-authorized filename, the project root, permissions, or render options.
- The server SHALL report an error if no verified render results from a bounded agent run. A model's statement that it saved a file SHALL NOT count as evidence of success.
+ In either mode, a bounded agent run without a verified publication SHALL report an error. A model's statement that it saved a file SHALL NOT count as evidence of success.

### FR-IMG-002 — OpenRouter Image Rendering

+ The private renderer SHALL call OpenRouter's Images API for one image, using the enriched prompt and the encoding implied by the final extension. An explicit per-call `model` SHALL override the configured image default without changing the thinking model.
+ Only caller-supplied `size` and `quality` options SHALL be requested. Unsupported options or invalid provider output SHALL fail visibly; the renderer SHALL NOT silently drop options, change models, or switch formats. A render MAY be retried once only if a transient failure is known not to have submitted a paid job, or if duplicate charging is otherwise prevented.

### FR-IMG-003 — Workspace Output and Reporting

- The caller SHALL supply a project-relative folder or filename. A trailing separator marks a folder; an extensionless final segment also denotes a folder. For a folder-only request, save a derived `.webp` filename; an explicit `.png`, `.jpg`, `.jpeg`, or `.webp` filename SHALL be preserved.
- An MCP caller SHALL supply a project-relative folder or filename. A trailing separator or extensionless final segment denotes a folder; an explicit `.png`, `.jpg`, `.jpeg`, or `.webp` filename SHALL be preserved. Standalone CLI SHALL use the folder authorized under `FR-CLI-004`. Both modes SHALL derive a `.webp` filename for folder output.
+ An MCP caller SHALL supply a project-relative folder or filename. A trailing separator or extensionless final segment denotes a folder; an explicit `.png`, `.jpg`, `.jpeg`, or `.webp` filename SHALL be preserved. Standalone CLI SHALL use the destination authorized under `FR-CLI-004`. The agent SHALL propose a concrete filename for folder output; Rust SHALL validate and confine it.
- Output SHALL remain inside the startup project root. The server SHALL refuse unsafe destinations and publish atomically without overwriting by default. Replacement SHALL require an explicit filename and `overwrite: true`.
+ Both modes SHALL confine writes to their authorized project root and publish atomically without overwriting by default. Only MCP MAY replace an existing file, and only with an explicit filename and `overwrite: true`.
- Success SHALL require a verified non-empty local image. Return the project-relative and local absolute paths, effective model, media type, byte count, enriched prompt, nullable provider timestamp and usage, and requested size if supplied.
+ Success SHALL require a verified non-empty local image that decodes in the requested format. Preserve the existing MCP result fields; standalone CLI SHALL report the saved path under `FR-CLI-003`.

### FR-DIST-001 — Cargo Installation

+ The release SHALL be distributed on crates.io under an available, owner-approved package name. Cargo installation SHALL provide the `image-generator` executable, runnable outside the source checkout when Cargo's bin directory is on `PATH`.
+ The approved package name SHALL be `image-generator-mcp`; the executable SHALL remain `image-generator`. The release SHALL be published at https://crates.io/crates/image-generator-mcp.
+ The release SHALL document the actual crate name, install command, minimum supported Rust version and verified platforms. Verify installation from the published registry version before declaring distribution complete.

### FR-DIST-002 — Project Skill Installation

+ `image-generator --add-skill` SHALL install the bundled Agent Skill at `.agents/skills/image-generator/SKILL.md` under the current working directory. The skill SHALL carry a `version` field matching the executable's version. Installation SHALL work offline without Cargo or OpenRouter credentials and SHALL NOT configure or start MCP, install dependencies, or replace a different existing skill file.
+ `--add-skill` SHALL overwrite an installed skill when the installed `version` is lower than the executable's version, and SHALL preserve it (reporting a conflict) when the installed version is equal or higher or unparseable.
+ The installed skill SHALL prefer a compatible `generate-image` MCP tool available to its host. If unavailable before generation is submitted, it SHALL use the `image-generator` CLI. If that CLI is missing, the skill SHALL instruct its host to install the approved published crate with `cargo install` and then verify the executable before invoking it, subject to the host's tool and approval rules.
+ The installed skill SHALL instruct the caller to analyze the project's own visual styling — theme colors and design tokens, typography, component styles, icon style, and intended placement — and pass those details in the brief, because the embedded agent cannot read the project. The skill SHALL NOT send raw file paths, secrets, or full file contents to a provider.
+ If the CLI is missing and Cargo is unavailable, the skill SHALL stop and warn the user how to install Cargo or configure MCP. It SHALL NOT retry through another backend after a generation submission fails or has an unknown outcome.

### FR-DIST-003 — npm Installation

+ The release SHALL also be distributed on npm under the package name `image-generator-mcp`, installed with `npm install -g image-generator-mcp`, providing the `image-generator` executable without requiring Rust or Cargo.
+ The npm package SHALL ship prebuilt binaries for Windows, Linux, and macOS, covering x64 and arm64. npm SHALL select the platform package matching the user's OS and CPU; the main package SHALL expose a Node.js shim that runs the selected binary and forwards arguments, stdio, and the exit code.
+ The npm package SHALL be built and published from the same reviewed source and version as the crates.io release, without postinstall scripts, and SHALL NOT embed secrets or private project data.
+ The bundled skill SHALL prefer `npm install -g image-generator-mcp` over `cargo install` when bootstrapping a missing CLI, falling back to Cargo only when npm is unavailable.

## 3. Nonfunctional requirements

| Concern | Requirement |
| --- | --- |
| Protocol isolation | In `--mcp` mode stdout contains only MCP frames; diagnostics use stderr. |
| Privacy | OpenRouter receives the visual brief and required model/render settings; the key is used only for authentication. The thinking model receives the visual brief and may propose a project-relative output path, but never raw local paths, project contents, or a directory listing. Keep placement instructions out of the Images API payload; never send placement metadata to the Images API. Do not log credentials, prompts, raw provider payloads, or image bytes. |
| Persistence | Do not report success for a missing, empty, invalid, or partially written image. A failed replacement leaves the previous image intact. |
| Testability | Normal verification uses temporary workspaces, fake model responses, and mocked provider interactions. A live check is opt-in and requires separate approval. |

## 4. Acceptance

1. Help and invalid options never start MCP; setup works on an interactive terminal without a network request; `--mcp` initializes and discovers exactly one tool over stdio.
2. An explicit-file request and a folder-only request each produce one verified image in the requested project location and return its metadata.
3. Offline fixtures cover input limits, model precedence, bounded delegation and retries, unsupported provider options, invalid image data, missing credentials, no-clobber behavior, and paths that try to escape the root.
4. Standalone CLI generates without MCP from the default or selected project. Verify flag precedence, exact missing directory creation, selection of an existing folder, and no-match failure without an Images API call or a workspace write.
5. Installation from the released crates.io package provides `image-generator`. Verify the installed binary outside the checkout, including one-shot generation and stdio MCP discovery.
6. A clean project can install the bundled skill offline. Verify the skill's MCP-first, CLI fallback, npm/Cargo bootstrap, and missing-toolchain warning paths without real generation or a real installation during tests.
7. Installation from the released npm package provides `image-generator` on Windows, Linux, and macOS (x64 and arm64) without Rust or Cargo. Verify the installed binary outside the checkout, including one-shot generation and stdio MCP discovery.

## 5. Implementation decisions and assumptions

- Use clap for flags and `inquire` for interactive prompts; use RMCP for stdio and Rig for agent orchestration. See the [architecture](../ARCHITECTURE.md) for module boundaries and the [specification registry](specs/README.md) for execution contracts.
- Proposed built-in thinking model: `deepseek/deepseek-v4.1-flash-1017`. OpenRouter advertises tool calling for this model; verify actual Rig delegation before release.
- The MCP client/launcher must start the binary in the intended project directory. The server does not infer a root from the executable location or from MCP client root announcements.
- Model and provider capabilities change. The public tool schema does not guarantee that every OpenRouter model accepts every `size` or `quality` value.
- The crate is published on crates.io as `image-generator-mcp` v0.1.0 at https://crates.io/crates/image-generator-mcp, providing the `image-generator` executable. `image-generator` was already taken on crates.io by an unrelated project, so the package name differs from the executable name.
- The executable is also published on npm as `image-generator-mcp` using [cargo-npm](https://github.com/abemedia/cargo-npm), which generates a main package plus per-platform packages (no postinstall scripts). Prebuilt binaries cover Windows, Linux, and macOS on x64 and arm64.
