# FR-CLI-004 — Directory-Aware Placement

| Field | Value |
| --- | --- |
| Requirement ID | `FR-CLI-004` |
| Status | Current |
| Source | [PRD: Directory-Aware Placement](../../prd.md#fr-cli-004--directory-aware-placement) |
| Change policy | Immutable ID; append-only line history |

## Current Specification

### Requirement: Honor explicit user placement

- A supplied `--output-dir <RELATIVE_DIR>` SHALL take precedence over any placement instruction in the prompt. If invalid, it SHALL fail instead of falling back to the prompt. Without the flag, the prompt SHALL explicitly name a project-relative directory or ask the agent to choose a suitable existing directory. Do not silently use the project root or a global folder.
- The CLI SHALL support an unambiguous literal folder in the prompt, for example `Save under` followed by a backtick-delimited `web/assets/marketing`. Before authorizing a missing directory from the prompt, Rust SHALL verify the exact literal in the original placement instruction. A model recommendation alone SHALL NOT authorize creation. For ambiguous requests, the CLI SHALL exit nonzero and advise naming the directory explicitly or using `--output-dir`.
- The host MAY create a missing, authorized directory beneath the project root during publication after verifying the rendered image. The agent SHALL NOT receive a directory-creation tool. An inferred folder SHALL NOT be recreated if it disappears before publication.
- The host SHALL separate placement directives from the visual brief before sending provider requests. Do not send raw paths, file or directory names from the project, project contents, or placement instructions containing them. The renderer SHALL receive only the enriched visual brief and its authorized rendering settings, never discovery output.
+ A supplied `--output-dir <RELATIVE_DIR>` SHALL bind the output folder and take precedence over any path the agent proposes. If invalid, it SHALL fail instead of falling back to the agent's choice. Without the flag, the embedded agent SHALL propose the full project-relative output path through the private tool's `output` argument. Do not silently use the project root or a global folder.
+ The agent SHALL NOT receive a directory-listing or filesystem tool. Rust SHALL validate and confine the proposed path before any render or write. A proposed path that escapes the root, is unsafe, or is not a concrete filename SHALL fail before image rendering or workspace writes.
+ The host MAY create a missing, authorized directory beneath the project root during publication after verifying the rendered image. The agent SHALL NOT receive a directory-creation tool.
+ The host SHALL separate placement directives from the visual brief before sending provider requests. The renderer SHALL receive only the enriched visual brief and its authorized rendering settings, never the proposed path or project contents.

#### Scenario: Explicit flag wins

- GIVEN a prompt names a different output folder than a valid `--output-dir`
- WHEN the CLI authorizes placement
- THEN it uses the flag's directory without asking the agent to discover an alternative
+ GIVEN a valid `--output-dir` is supplied and the agent proposes a different output path
+ WHEN the CLI authorizes placement
+ THEN it uses the flag's folder and rejects any proposed path outside it

#### Scenario: Create a user-authorized missing folder

- GIVEN the prompt explicitly asks to save under the exact relative directory `web/assets/marketing`, expressed using the supported literal syntax, and it does not exist
- WHEN the image is rendered and verified
- THEN Rust creates the authorized directory as needed and saves the image there without giving the agent write access
+ GIVEN the agent proposes a filename under an authorized folder that does not exist
+ WHEN the image is rendered and verified
+ THEN Rust creates the authorized directory as needed and saves the image there without giving the agent write access

### Requirement: Authorize the agent-proposed output path

- For a discovery request, the CLI SHALL expose a private, read-only Rig directory-listing tool. Rust SHALL enumerate only within the selected project root without following links, junctions, or other reparse points. It SHALL skip hidden or private directories, dependency and build trees, and repository metadata. The tool SHALL NOT read file contents or return filenames.
- The host SHALL bound the listing by depth, number of entries, calls, and elapsed time and indicate truncation. The tool SHALL return request-scoped opaque IDs and sanitized structural labels useful for placement, such as a web asset folder nested under a frontend directory. The ID-to-path map SHALL remain in Rust. No raw local path, sensitive directory name, or project content SHALL enter model context.
- The agent SHALL select a listed candidate ID or report that no suitable candidate exists. Rust SHALL resolve and revalidate the candidate before rendering and keep authority over the root, destination, and overwrite policy. Unknown IDs, arbitrary model-supplied paths, and ambiguous choices SHALL NOT authorize output. The tool SHALL NOT be registered in MCP mode.
- If no placement instruction or valid candidate is available, the CLI SHALL exit nonzero, explain that it could not determine a suitable output directory, and suggest a literal directory or `--output-dir`. It SHALL NOT call the Images API or create output. A discovery-only thinking call may already have occurred.
+ The agent SHALL propose a project-relative output path through the private `generate_image` tool's `output` argument. Rust SHALL parse and validate that path against the selected project root without following links, junctions, or other reparse points.
+ The agent SHALL NOT receive a directory-listing tool, file contents, or raw project paths. Rust SHALL keep authority over the root, destination, and overwrite policy. Arbitrary model-supplied paths that are unsafe, escape the root, or are not a concrete filename SHALL NOT authorize output.
+ If no valid destination can be authorized, the CLI SHALL exit nonzero, explain that it could not determine a suitable output path, and suggest a filename or `--output-dir`. It SHALL NOT call the Images API or create output. A thinking call may already have occurred.

#### Scenario: Select a relevant existing folder

- GIVEN a project has `web/assets` and unrelated build and dependency directories
- WHEN the user asks to save a web hero in the most appropriate existing asset folder and the agent selects its listed candidate ID
- THEN the CLI saves the verified image under `web/assets` without exposing the raw project paths to the model
+ GIVEN a project has `web/assets` and unrelated build and dependency directories
+ WHEN the user asks to save a web hero in the most appropriate existing asset folder and the agent proposes `web/assets/hero.webp`
+ THEN the CLI saves the verified image under `web/assets/hero.webp` without exposing the raw project paths to the model

#### Scenario: Keep private workspace details local

- GIVEN the selected project contains hidden directories, dependency trees, a link outside the root, and a file with a private filename
- WHEN the CLI agent requests a directory listing
- THEN the model receives only bounded, sanitized candidate data without any of those entries, raw paths, or file contents
- AND the image renderer does not receive listing data or placement instructions
+ GIVEN the selected project contains hidden directories, dependency trees, a link outside the root, and a file with a private filename
+ WHEN the CLI agent proposes an output path
+ THEN the model receives only the visual brief and its own proposed path, never raw project paths, file contents, or a directory listing
+ AND the image renderer does not receive the proposed path or placement instructions

#### Scenario: No safe and suitable folder is found

- GIVEN the user provides no placement instruction, the listing contains no suitable folder, or the agent returns an unknown candidate ID
- WHEN no valid output directory can be authorized
- THEN the CLI reports the placement failure and how to provide a folder, exits nonzero, and makes no image render request or workspace write
+ GIVEN the agent proposes an unsafe path, a path outside the root, or no concrete filename
+ WHEN no valid output path can be authorized
+ THEN the CLI reports the placement failure and how to provide a filename or `--output-dir`, exits nonzero, and makes no image render request or workspace write

## Traceability

- Parent product requirement: [FR-CLI-004](../../prd.md#fr-cli-004--directory-aware-placement).
- Dependencies: [FR-CLI-003](FR-CLI-003-Standalone-Generation.md) supplies the root and prompt; [FR-IMG-001](../3-image-generation/FR-IMG-001-Brief-Enrichment-and-Delegation.md) controls agent delegation; [FR-IMG-003](../3-image-generation/FR-IMG-003-Workspace-Output-and-Reporting.md) governs safe publication.
