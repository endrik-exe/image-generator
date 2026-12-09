# Image Generator

A local Rust CLI that generates one verified project-local image via the
OpenRouter Images API. It runs in two modes:

- **stdio MCP server** exposing a single `generate-image` tool, and
- **one-shot CLI** (`-p` / `--prompt`) that generates without MCP.

Both modes enrich a frontend image brief through a request-scoped Rig agent,
render exactly one image, verify the returned bytes actually decode, and
atomically publish the result inside the authorized project folder.

The binary never opens a listening socket, never writes outside the authorized
project root, and never exposes credentials, prompts, provider payloads, or
image bytes over the protocol or in logs.

## Install

### npm (recommended)

```sh
npm install -g image-generator-mcp
```

This installs the `image-generator` executable on your `PATH` without needing
Rust or Cargo. The package ships prebuilt binaries for Windows, Linux, and
macOS (x64 and arm64); npm selects the one matching your platform.

### Cargo

```sh
cargo install image-generator-mcp --locked
```

This installs the `image-generator` executable. Make sure Cargo's bin directory
is on your `PATH` (typically `~/.cargo/bin` on Unix or
`%USERPROFILE%\.cargo\bin` on Windows).

## Build from source

```sh
cargo build --release --locked
```

The binary is `target/release/image-generator` (`.exe` on Windows).

## Command modes

| Command | Behavior |
| --- | --- |
| `image-generator` | Print help and exit 0. |
| `image-generator --help` | Print help and exit 0. |
| `image-generator --config` | Run the interactive setup wizard, then exit. |
| `image-generator --mcp` | Serve MCP over stdio using the startup working directory as the project root. |
| `image-generator -p <PROMPT>` | Generate one image without MCP or interactive prompts. |
| `image-generator --add-skill` | Install the bundled project skill offline, then exit. |

The modes are mutually exclusive. Unknown flags (including the obsolete
`--http`) are rejected before startup.

## One-shot CLI generation

```sh
image-generator -p 'Create a landing-page hero.' --project-dir 'C:\work\site' --output-dir 'web\assets'
```

- `-p` / `--prompt <PROMPT>` — the image brief (nonblank, ≤ 32,000 characters).
- `--project-dir <DIR>` — the project root (defaults to the startup working
  directory). Must be an existing directory.
- `--output-dir <RELATIVE_DIR>` — the project-relative output folder. This
  binds the folder and wins over any path the agent proposes.

Without `--output-dir`, the embedded agent proposes the full project-relative
output path itself (for example, `assets/bird.webp`). Rust validates and
confines that path before rendering or writing anything. When no valid
destination can be authorized, the CLI exits nonzero with guidance before
rendering or writing anything.

On success the verified saved path is printed to stdout and the exit status is
zero. Failures print an actionable diagnostic to stderr and exit nonzero.

## Configuration

Non-secret defaults live in `~/.image-generator/config.json`:

```json
{
  "thinking_model": "deepseek/deepseek-v4.1-flash-1017",
  "image_model": "openai/gpt-image-2"
}
```

The OpenRouter API key is stored in the OS credential store (Windows
Credential Manager, macOS Keychain, or the Linux Secret Service) — never in
plaintext and never in the settings file.

Run `image-generator --config` to set the key and edit the model defaults. The
wizard validates locally and confirms before writing anything.

### Environment override

Set `OPENROUTER_API_KEY` to override the stored key for a single run. The
environment value is used at serving time only and is never persisted.

```sh
OPENROUTER_API_KEY=sk-... image-generator --mcp
```

If no key is available (neither the environment variable nor the credential
store), `--mcp` fails with a redacted diagnostic and no interactive prompt.

## Project skill installation

```sh
image-generator --add-skill
```

This installs the bundled Agent Skill at
`.agents/skills/image-generator/SKILL.md` under the current working directory.
It works offline, without Cargo or OpenRouter credentials, and never
overwrites a customized skill file. The installed skill prefers a compatible
`generate-image` MCP tool, falls back to the `image-generator` CLI, and only
bootstraps the CLI with `cargo install` when it is missing and Cargo is
available.

## MCP client configuration

Register the binary as a stdio server. For example, in a Claude-style client:

```json
{
  "mcpServers": {
    "image-generator": {
      "command": "/absolute/path/to/image-generator",
      "args": ["--mcp"]
    }
  }
}
```

Launch the process with its working directory set to the project you want
images written into. The server fixes the project root to that directory for
the lifetime of the process.

## The `generate-image` tool

Inputs:

| Field | Required | Description |
| --- | --- | --- |
| `prompt` | yes | Visual brief (≤ 32,000 characters). |
| `output_path` | yes | Project-relative destination (≤ 1,024 characters). |
| `model` | no | OpenRouter image model override (≤ 255 characters). |
| `size` | no | Requested size (≤ 50 characters); provider support varies. |
| `quality` | no | `auto`, `low`, `medium`, `high`, `xhigh`, or `max`. |
| `overwrite` | no | Whether an existing explicit filename may be replaced (default `false`). |

### Destination forms

**Explicit filename** — the final segment ends in `.png`, `.jpg`, `.jpeg`, or
`.webp` (case-insensitive) and is preserved exactly:

```json
{ "prompt": "a hero banner", "output_path": "public/images/Hero.PNG" }
```

**Folder** — a trailing separator or an extensionless final segment marks a
folder; the host derives a `.webp` name from the agent's validated kebab-case
stem:

```json
{ "prompt": "a hero banner", "output_path": "public/images/marketing/" }
```

Folder-only requests cannot be combined with `overwrite: true`; supply an
explicit filename to replace an existing image.

### Result

On success the tool returns a JSON object:

```json
{
  "path": "public/images/Hero.PNG",
  "absolute_path": "/abs/project/public/images/Hero.PNG",
  "model": "openai/gpt-image-2",
  "media_type": "image/png",
  "bytes": 12345,
  "created": null,
  "usage": null,
  "prompt": "the enriched prompt actually sent",
  "requested_size": null
}
```

`path` always uses `/` separators. `bytes` is the verified on-disk size.
`created` and `usage` are provider metadata (or `null`). `requested_size` is
present only when supplied and does not represent measured dimensions.

## Safety guarantees

- **Root confinement** — destinations are resolved against the canonical
  startup working directory; absolute, drive, UNC, device, traversal, reserved,
  and alternate-data-stream paths are rejected. Symlinks, junctions, and other
  reparse points that escape the root are refused.
- **Atomic publication** — verified bytes are staged in the destination
  directory and published with a single atomic step. Without `overwrite`, an
  existing file is never changed (even if created concurrently). A failed
  replacement leaves the previous image intact.
- **No ambiguous retries** — a paid render is submitted at most once per
  request; a failed submission is never retried.
- **Verified success** — the tool reports success only from the committed
  publication receipt, never from model prose.

## Troubleshooting

- **"no OpenRouter API key found"** — run `image-generator --config` or set
  `OPENROUTER_API_KEY`.
- **"secure credential storage is unavailable"** — the OS keychain/credential
  store could not be reached; there is no plaintext fallback.
- **"destination already exists"** — pass `overwrite: true` with an explicit
  filename, or choose a different destination.
