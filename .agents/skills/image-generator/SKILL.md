---
name: image-generator
version: __VERSION__
description: Generate frontend image assets (illustrations, hero images, icons, empty-state graphics, backgrounds) and save them into the current project. Prefer the compatible `generate-image` MCP tool when available; otherwise use the `image-generator` CLI, installing it with npm (or Cargo) only when needed.
---

# Image Generator

Generate one frontend image asset and save it inside the current project.

## Analyze the project's visual style first

The embedded agent inside the MCP server cannot read the project, so it cannot
discover the app's theme, colors, fonts, or component styles on its own. Before
generating, inspect the project yourself and fold the relevant styling into the
brief:

- Theme colors and design tokens (primary/accent palette, dark mode, gradients).
- Typography (font families, weights, sizes) and spacing/radius conventions.
- Existing component styles (buttons, cards, nav, empty states) and icon style.
- The intended placement and surrounding layout so the asset fits in.

Pass these as concrete details in the `prompt` (MCP) or the `-p` brief (CLI).
Do not send raw file paths, secrets, or full file contents to a provider.

## Choose a backend (do this once, before submitting)

1. **MCP tool (preferred).** If a compatible `generate-image` MCP tool is
   available in the active project context, use it. Supply the required
   project-relative `output_path` (a filename ending in `.png`, `.jpg`,
   `.jpeg`, or `.webp`, or a folder). Do not probe for or install the CLI.

2. **CLI (fallback).** If no compatible MCP tool is available, use the trusted
   `image-generator` executable:

   ```sh
   image-generator -p "<brief>" --project-dir "<project-root>" --output-dir "<relative-dir>"
   ```

   Omit `--project-dir` to use the current working directory. Omit
   `--output-dir` to let the CLI's embedded agent propose the project-relative
   output path itself (for example, `assets/bird.webp`).

3. **Bootstrap the CLI (only if missing).** If the CLI is not on `PATH`,
   prefer npm and, subject to host permissions and required user approval, run:

   ```sh
   npm install -g image-generator-mcp
   ```

   If npm is unavailable, check for Cargo and run:

   ```sh
   cargo install image-generator-mcp --locked
   ```

   Then verify the executable is usable (check the npm global bin directory or
   Cargo's bin directory if it is not on `PATH`) before invoking it. Do not
   modify the user's shell configuration.

4. **Stop if no backend can be bootstrapped.** If the MCP tool, the CLI, npm,
   and Cargo are all unavailable (or installation fails or is denied), stop and
   warn the user to install npm or Cargo, or configure the MCP tool. Do not
   attempt to install npm or Cargo yourself.

## Rules

- Submit generation through exactly one backend. After a generation has been
  submitted, report its result (success, failure, or unknown outcome) without
  automatically retrying through another backend.
- Never switch backends after a submission fails or has an unknown outcome.
- Do not request or reveal secrets. Do not send raw local paths or project
  contents to a provider.
