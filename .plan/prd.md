# Product Requirements Document: Image Generator MCP

| Field | Value |
| --- | --- |
| Document | Initial product contract |
| Version | 0.1 |
| Date | 2026-12-06 |
| Status | Approved by the project owner on 2026-12-06; implementation not started |
| Sources | Project owner's brief and follow-up decisions |

## 1. Purpose and scope

A developer or IDE agent should be able to describe a hero image, illustration, icon, background, empty state, or design mockup and receive a usable file at a destination in the open project. A single Rust binary hosts the MCP server and the asset agent. The client does not need its own prompt-enhancement subagent or file download step.

**In scope:** Local stdio MCP, interactive OpenRouter configuration, one public generation tool that accepts a project-relative file or folder and returns the saved image's metadata, and one local image per successful call. An embedded Rig agent enriches the prompt inside the server.

**Out of scope:** HTTP MCP transport and `--http`, remote filesystem writes, client-selected project roots per call, image editing from source files, batch output, and application code changes. Outbound HTTPS to OpenRouter is a provider connection, not an MCP transport.

## 2. Functional requirements

### FR-CLI-001 — Command Modes

+ `image-generator` with no arguments or `--help` SHALL display help without starting MCP, loading credentials, or contacting OpenRouter.
+ `--mcp` SHALL serve MCP over stdio using the process's startup working directory as its fixed project root. `--config` SHALL be a standalone interactive mode. The CLI SHALL reject conflicting modes and `--http`.

### FR-CLI-002 — Interactive Configuration

+ `--config` SHALL let users set or replace the OpenRouter key, and independently change the default thinking model and image model. Existing values SHALL be retained unless changed. Cancellation before confirmation SHALL leave existing settings untouched.
+ Non-secret settings, including both model defaults, SHALL be saved in `~/.image-generator/` under the current user's home directory and shared across that user's projects.
+ The API key SHALL be entered without echoing the secret and saved separately in per-user secure credential storage, not in the configuration files or project files. The optional `OPENROUTER_API_KEY` environment variable SHALL take precedence at runtime and SHALL NOT be copied into persistent settings automatically.
+ The default thinking model SHALL be a tool-capable OpenRouter text model. The built-in image model SHALL be `openai/gpt-image-2`. Setup SHALL NOT require a live or paid provider call.

### FR-MCP-001 — Tool Discovery and Invocation

+ MCP discovery SHALL expose only `generate-image`. Both `prompt` and `output_path` SHALL be required. The tool SHALL accept optional `model`, `size`, `quality`, and `overwrite` inputs as defined in [FR-MCP-001](specs/2-mcp/FR-MCP-001-Tool-Discovery-and-Invocation.md); `overwrite` SHALL default to `false`.
+ Invalid requests SHALL fail before agent or provider work. Failures SHALL be reported as MCP errors rather than success text.

### FR-IMG-001 — Brief Enrichment and Delegation

+ The embedded Rig agent SHALL enrich the visual brief without changing the caller's intent and SHALL invoke a private render tool. For folder-only requests, it SHALL suggest a short kebab-case filename stem. It SHALL preserve explicit filenames and SHALL NOT control destination folders, permissions, or render options.
+ The server SHALL report an error if no verified render results from a bounded agent run. A model's statement that it saved a file SHALL NOT count as evidence of success.

### FR-IMG-002 — OpenRouter Image Rendering

+ The private renderer SHALL call OpenRouter's Images API for one image, using the enriched prompt and the encoding implied by the final extension. An explicit per-call `model` SHALL override the configured image default without changing the thinking model.
+ Only caller-supplied `size` and `quality` options SHALL be requested. Unsupported options or invalid provider output SHALL fail visibly; the renderer SHALL NOT silently drop options, change models, or switch formats. A render MAY be retried once only if a transient failure is known not to have submitted a paid job, or if duplicate charging is otherwise prevented.

### FR-IMG-003 — Workspace Output and Reporting

+ The caller SHALL supply a project-relative folder or filename. A trailing separator marks a folder; an extensionless final segment also denotes a folder. For a folder-only request, save a derived `.webp` filename; an explicit `.png`, `.jpg`, `.jpeg`, or `.webp` filename SHALL be preserved.
+ Output SHALL remain inside the startup project root. The server SHALL refuse unsafe destinations and publish atomically without overwriting by default. Replacement SHALL require an explicit filename and `overwrite: true`.
+ Success SHALL require a verified non-empty local image. Return the project-relative and local absolute paths, effective model, media type, byte count, enriched prompt, nullable provider timestamp and usage, and requested size if supplied.

## 3. Nonfunctional requirements

| Concern | Requirement |
| --- | --- |
| Protocol isolation | In `--mcp` mode stdout contains only MCP frames; diagnostics use stderr. |
| Privacy | Only the visual brief and necessary model/render settings are sent to OpenRouter, with the key used for authentication. Do not send local paths or project contents to the provider. Do not log credentials, prompts, raw provider payloads, or image bytes. |
| Persistence | Do not report success for a missing, empty, invalid, or partially written image. A failed replacement leaves the previous image intact. |
| Testability | Normal verification uses temporary workspaces, fake model responses, and mocked provider interactions. A live check is opt-in and requires separate approval. |

## 4. Acceptance

1. Help and invalid options never start MCP; setup works on an interactive terminal without a network request; `--mcp` initializes and discovers exactly one tool over stdio.
2. An explicit-file request and a folder-only request each produce one verified image in the requested project location and return its metadata.
3. Offline fixtures cover input limits, model precedence, bounded delegation and retries, unsupported provider options, invalid image data, missing credentials, no-clobber behavior, and paths that try to escape the root.

## 5. Implementation decisions and assumptions

- Use clap for flags and `inquire` for interactive prompts; use RMCP for stdio and Rig for agent orchestration. See the [architecture](../ARCHITECTURE.md) for module boundaries and the [specification registry](specs/README.md) for execution contracts.
- Proposed built-in thinking model: `openai/gpt-4.1-mini`. OpenRouter advertises tool calling for this model; verify actual Rig delegation before release.
- The MCP client/launcher must start the binary in the intended project directory. The server does not infer a root from the executable location or from MCP client root announcements.
- Model and provider capabilities change. The public tool schema does not guarantee that every OpenRouter model accepts every `size` or `quality` value.
