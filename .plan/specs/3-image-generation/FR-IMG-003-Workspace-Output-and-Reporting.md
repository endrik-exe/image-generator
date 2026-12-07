# FR-IMG-003 — Workspace Output and Reporting

| Field | Value |
| --- | --- |
| Requirement ID | `FR-IMG-003` |
| Status | Current |
| Source | [PRD: Workspace Output and Reporting](../../prd.md#fr-img-003--workspace-output-and-reporting) |
| Change policy | Immutable ID; append-only line history |

## Current Specification

### Requirement: Resolve a caller-selected destination

+ `output_path` SHALL be relative to the startup project root. Both `/` and `\` SHALL be accepted as separators; returned `path` SHALL use `/`.
+ Standalone CLI folders SHALL be authorized against the invocation's selected root as specified in [FR-CLI-004](../1-cli/FR-CLI-004-Directory-Aware-Placement.md). The publisher SHALL use the agent-proposed filename and SHALL NOT overwrite existing files in standalone mode.
+ A trailing separator or an extensionless last segment SHALL mark a folder. A trailing separator explicitly identifies a folder even when its name contains a dot. Otherwise the last segment is a filename and SHALL end in `.png`, `.jpg`, `.jpeg`, or `.webp`, matched case-insensitively. The original explicit filename, including case, SHALL be preserved.
+ For folder-only input, the agent SHALL propose a concrete filename under the authorized folder; Rust SHALL validate it as a single safe filename component and show the derived path in the result. An invalid or missing filename SHALL fail before image rendering; the host SHALL NOT accept a path that escapes the authorized folder. Folder-only requests with `overwrite: true` SHALL fail validation and ask for an explicit filename.
+ The server SHALL reject rooted or absolute paths, drive prefixes, UNC/device paths, traversal, empty internal segments, unsafe platform aliases or reserved names, and alternate data streams. The root and destination parent SHALL NOT be escaped via symlinks, junctions, other reparse points, or concurrent changes, including during directory creation.

#### Scenario: Derive a filename in the requested folder

- GIVEN `output_path` is `public/images/marketing/` or `public/images/marketing`
- WHEN the agent supplies the valid stem `hero-marketplace`
- THEN the destination is `public/images/marketing/hero-marketplace.webp` without changing the requested folder
+ GIVEN `output_path` is `public/images/marketing/` or `public/images/marketing`
+ WHEN the agent proposes the valid filename `public/images/marketing/hero-marketplace.webp`
+ THEN the destination is `public/images/marketing/hero-marketplace.webp` without changing the requested folder

#### Scenario: Reject a redirected destination

+ GIVEN a destination parent is a symbolic link or junction outside the startup root
+ WHEN the caller requests an image there
+ THEN the tool rejects it without writing outside the root or calling the image provider

### Requirement: Publish one verified image and report the receipt

- The server SHALL validate the destination and reject known collisions before the Images API request. It SHALL verify returned bytes against the file format, create missing authorized directories as needed, and atomically publish the verified file. Without overwrite permission, an existing file SHALL NOT change, even if created after validation. A failed replacement SHALL leave the old image intact.
+ The shared publisher SHALL validate the destination and reject known collisions before the Images API request. Before publishing, it SHALL verify the returned image decodes in the destination format. It SHALL create only authorized directories and publish atomically without leaving the authorized root during traversal, creation, staging, or commit. Without overwrite permission, an existing file SHALL NOT change even if created after validation. A failed replacement SHALL leave the old image intact.
- Success SHALL return a JSON object with `path` (project-relative string), `absolute_path` (local absolute path string), `model` (effective image model), `media_type` (verified MIME type), `bytes` (positive integer), `created` (provider timestamp integer or `null`), `usage` (provider usage object or `null`, limited to usage metadata), and `prompt` (the actual enriched prompt sent for rendering). Include `requested_size` when supplied; it does not represent measured dimensions. A folder-generated filename is identified by the returned `path`.
+ MCP success SHALL return a JSON object with `path` (project-relative string), `absolute_path` (local absolute path string), `model` (effective image model), `media_type` (verified MIME type), `bytes` (positive integer), `created` (provider timestamp integer or `null`), `usage` (provider usage object or `null`, limited to usage metadata), and `prompt` (the actual enriched prompt sent for rendering). Include `requested_size` when supplied; it does not represent measured dimensions. A folder-generated filename is identified by the returned `path`.
+ Standalone CLI success SHALL print the verified saved path as defined in [FR-CLI-003](../1-cli/FR-CLI-003-Standalone-Generation.md). Both modes SHALL report success only after verified publication.
+ The result SHALL NOT include image bytes or credentials. The server SHALL NOT report success for an image that was not verified and published.

#### Scenario: Preserve a path and report verified metadata

+ GIVEN the caller requests `public/images/Hero.PNG` and the renderer returns a valid PNG without usage metadata
+ WHEN publication succeeds
+ THEN the file retains its exact name and the result contains the verified path, `image/png`, positive byte count, and `usage: null`

#### Scenario: Protect an existing image

+ GIVEN `public/images/hero.webp` already exists or another writer publishes it first
+ WHEN the caller requests that destination without overwrite permission
+ THEN the existing image remains unchanged and the tool reports a collision
+ AND a collision already known before rendering does not incur an image request

#### Scenario: Replace only after verification

+ GIVEN the caller supplies an explicit existing filename and `overwrite: true`
+ WHEN generation returns invalid bytes or publication fails
+ THEN the old image remains intact and the tool reports failure instead of truncating the old file

## Traceability

- Parent product requirement: [FR-IMG-003](../../prd.md#fr-img-003--workspace-output-and-reporting).
- Dependencies: [FR-CLI-001](../1-cli/FR-CLI-001-Command-Modes.md) fixes the startup root; [FR-MCP-001](../2-mcp/FR-MCP-001-Tool-Discovery-and-Invocation.md) defines the public input; [FR-IMG-001](FR-IMG-001-Brief-Enrichment-and-Delegation.md) provides the stem; [FR-IMG-002](FR-IMG-002-OpenRouter-Image-Rendering.md) supplies image bytes and provider metadata.
- Standalone dependencies: [FR-CLI-003](../1-cli/FR-CLI-003-Standalone-Generation.md) supplies the invocation root; [FR-CLI-004](../1-cli/FR-CLI-004-Directory-Aware-Placement.md) supplies the authorized directory.
