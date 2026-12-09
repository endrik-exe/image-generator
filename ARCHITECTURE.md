# Image Generator MCP Architecture

| Field | Value |
| --- | --- |
| State | Target design for PRD revision 0.3; Rust MCP baseline exists, standalone CLI, skill installation, and distribution are pending |
| Product contract | [.plan/prd.md](.plan/prd.md) |
| Execution contracts | [.plan/specs/README.md](.plan/specs/README.md) |

## System boundary

An MCP client launches the Rust binary with `--mcp` and sets the working directory to its project. RMCP serves stdio only. Standalone `-p` / `--prompt` invokes the same generation coordinator directly, resolving the project root from `--project-dir` or the startup working directory. Neither mode listens for network connections. OpenRouter is an outbound HTTPS dependency.

Standalone CLI resolves placement through the agent. An explicit `--output-dir` binds the output folder; otherwise the agent proposes the full project-relative output path through the private `generate_image` tool's `output` argument. Rust parses, validates, and confines that path before any render or write. A rejected or missing choice ends the run before image rendering and workspace writes. MCP does not accept a caller-supplied root.

```mermaid
flowchart LR
    Client[MCP client] <-->|stdio| Server[RMCP: generate-image]
    Server -->|validated request| Host[Generation coordinator]
    CLI[One-shot CLI] -->|optional --output-dir| Host
    Host -->|brief and optional authorized destination| Agent[Rig frontend asset agent]
    Agent <-->|tool-capable text model| Chat[OpenRouter Chat Completions]
    Agent -->|enriched prompt and proposed output path| Tool[Private generate_image tool]
    Host -->|immutable request settings| Tool
    Tool -->|validate, confine, and publish| Workspace[Startup project filesystem]
    Tool <-->|single image, inline base64| Images[OpenRouter Images API]
    Tool -->|verified result| Host
    Host --> Server
```

## Proposed module layout

| Component | Responsibility |
| --- | --- |
| `src/main.rs`, `src/cli.rs`, `src/startup.rs` | Clap parsing, early help and skill installation, setup or generation dispatch, root resolution, and stderr diagnostics. |
| Project skill installer | Bundle the reviewed `SKILL.md` in the binary; install it at the fixed project-relative path with confined, atomic no-clobber writes. No dependency on provider configuration or MCP. |
| `src/config/` | Wizard, per-user model settings, credential storage adapter, and effective configuration. No dependency on MCP. |
| `src/mcp/` | RMCP server metadata, one tool schema, typed parameters, and MCP result/error mapping. |
| `src/agent/` | Generation coordination, reviewable frontend preamble, per-call Rig agent and private `generate_image` tool registration. |
| `src/openrouter/` | Direct Images API adapter; request mapping, timeouts, provider error sanitization, and response decoding. Rig owns the text-model calls. |
| `src/workspace/` | Path parsing, root confinement, final name validation, format validation, and atomic publication. No provider or agent dependency. |

## Dependency decisions

| Dependency | Decision |
| --- | --- |
| [clap](https://docs.rs/clap/latest/clap/) | Use clap 4 with derive, following the existing [Rust CLI standard](.ai/standards/rust-cli.md). It parses flags and generates help; it does not run the setup wizard. |
| [inquire](https://docs.rs/inquire/latest/inquire/) | Chosen over `dialoguer`: `Password`, `Text`, and `Confirm` cover the wizard, including no-echo secret entry, field validation, and review before saving. Its default Crossterm backend supports Windows terminals. |
| [RMCP](https://github.com/modelcontextprotocol/rust-sdk) | Use the official Rust SDK server and [stdio transport](https://docs.rs/rmcp/latest/rmcp/transport/io/fn.stdio.html) with `transport-io`. No Streamable HTTP server dependencies. |
| [Rig](https://www.rig.rs/docs) | Use the [OpenRouter provider](https://docs.rs/rig/latest/rig/providers/openrouter/index.html) for the tool-enabled thinking model. Keep the private `generate_image` tool shared across both modes. Proposed default: [`deepseek/deepseek-v4.1-flash-1017`](https://openrouter.ai/deepseek/deepseek-v4.1-flash-1017), subject to tool-delegation verification. |
| Tokio and an HTTPS client | Use Tokio for the stdio runtime. Use a dedicated client (proposed `reqwest`) for the [OpenRouter Images API](https://openrouter.ai/docs/guides/overview/multimodal/image-generation), not image-producing chat completions. Select compatible crate versions during implementation. |
| [cargo-npm](https://github.com/abemedia/cargo-npm) | Use for npm distribution: it generates a main package plus per-platform packages (no postinstall scripts) from the compiled binaries. Configured via `[package.metadata.npm]` in `Cargo.toml`; built and published by the `publish-npm` workflow. |

## Configuration and startup

Parse before loading settings. No arguments or `--help` exits with help; `--config` runs the wizard and exits. `--mcp` and `-p` share settings and credential resolution but dispatch separately. If no key is available, fail with a redacted message pointing to the wizard or `OPENROUTER_API_KEY`. Neither generation mode prompts for setup.

Resolve the current user's home directory with a platform-aware API, then append `.image-generator`. Store both model defaults under that directory. On Windows this is typically `%USERPROFILE%\.image-generator`. Setup and both generation modes share this location independently of the workspace root. `--config` creates the directory as needed after confirmation; no mode falls back to the working directory when home resolution fails.

Use the platform credential-store adapter for the key; never write it to configuration files or fall back to plaintext. The environment key overrides the saved key in both generation modes without persistence. Image-model precedence is explicit MCP tool argument, saved default, then `openai/gpt-image-2`. Thinking-model precedence is saved default, then the built-in tool-capable text model. Setup validates locally and does not make a provider call.

## Project skill installation

`--add-skill` writes the bundled template into the startup project's `.agents/skills/image-generator/SKILL.md` without loading credentials or running Cargo. The installed document is instructions for the client agent, not a plugin that changes tool permissions or configures MCP. At generation time the host checks its available tools, then a trusted CLI executable, and only then Cargo. Keep the bootstrap package name tied to the approved release identity and verify it in the packaged template. Test the workflow with fake host tools and subprocesses.

## Generation lifecycle

1. **Validate and authorize.** Validate the public inputs, parse the destination, and preflight its confinement. For an explicit filename, reject an existing file before contacting OpenRouter when overwrite is false. A folder-only request needs the agent's stem before checking for a filename collision.
2. **Enrich and delegate.** Use the [frontend asset guideline](.ai/guidelines/frontend-asset-agent.md) as the runtime preamble's source. Give the agent the visual brief and, when the caller authorized a destination, that destination as a constraint. The private tool takes `prompt` and a project-relative `output` path. Bind render settings and overwrite policy to the tool outside model-controlled arguments; Rust validates and confines the proposed path. Use a bounded run and reject repeat render invocations; only Rust can approve a safe retry. Keep the typed render result in request-local state and return at most a minimal acknowledgement to the agent; do not send disk paths, keys, or image bytes back through the thinking model.
3. **Render and verify.** Authorize the final filename before posting to `https://openrouter.ai/api/v1/images`. Request one image, `b64_json`, and the extension's `output_format`; map `size` and `quality` only where supported. OpenRouter's [GPT Image 2 capabilities](https://openrouter.ai/api/v1/images/models/openai/gpt-image-2/endpoints) currently do not advertise `size`, and list only `auto`, `low`, `medium`, and `high` for `quality`. Keep the public input vocabulary for compatibility, but surface unsupported choices rather than silently dropping them. Decode inline bytes, verify the actual format, and refuse invalid payloads before publication.
4. **Publish and report.** Use root-confined filesystem operations, not a text prefix check on an absolute path. Reject links/reparse points along the destination and at the final entry; do not rely on an earlier `canonicalize` check to authorize a later write. Evaluate platform-safe directory handles and publication primitives before implementing this boundary. Stage verified bytes beside the destination, then use an atomic no-replace operation or an authorized atomic replacement. Never open an existing image for in-place truncation. If a platform cannot guarantee the operation, fail closed. Build the MCP result from the verified publication receipt, never from the agent's prose.

## Verification and release checks

- Exercise CLI mode dispatch and config resolution with no network; test the wizard with fake settings and credential stores.
- Use an MCP client against a subprocess to check initialization, discovery, calls, and stdout purity. Use a fake Rig model to exercise a real private tool invocation, a skipped invocation, and a repeated invocation.
- Mock the Images API for valid and invalid encoded images, provider capabilities/errors, and retry limits. Use temporary roots for filename derivation, containment, concurrent no-clobber, and failed replacement cases, including Windows reparse-point behavior on a capable test host.
- Before release, confirm the built-in thinking model can delegate through the chosen Rig version. A live or paid check is opt-in; it is not part of normal verification.
