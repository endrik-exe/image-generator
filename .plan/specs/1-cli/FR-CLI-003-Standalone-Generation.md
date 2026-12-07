# FR-CLI-003 — Standalone Generation

| Field | Value |
| --- | --- |
| Requirement ID | `FR-CLI-003` |
| Status | Current |
| Source | [PRD: Standalone Generation](../../prd.md#fr-cli-003--standalone-generation) |
| Change policy | Immutable ID; append-only line history |

## Current Specification

### Requirement: Generate once from the selected project

+ `-p <PROMPT>` and `--prompt <PROMPT>` SHALL select the same noninteractive generation mode. The prompt SHALL be nonblank and at most 32,000 characters. `--project-dir <DIR>` and `--output-dir <RELATIVE_DIR>` SHALL be accepted only in this mode. Mode conflicts are governed by [FR-CLI-001](FR-CLI-001-Command-Modes.md).
+ The CLI SHALL resolve `--project-dir` to an existing local directory before using the thinking model or renderer. Relative values are resolved against the startup working directory; when omitted, use that directory. Freeze the canonical root for the invocation without changing the process working directory. Invalid or inaccessible roots SHALL fail without falling back to another directory.
+ The CLI SHALL apply [FR-CLI-004](FR-CLI-004-Directory-Aware-Placement.md) to authorize placement and use the shared configuration, credentials, agent, renderer, and publisher. It SHALL NOT start MCP or prompt for setup or placement.
+ A verified publication SHALL produce exit status zero and print the saved path to stdout. Failures SHALL produce a nonzero exit status and an actionable stderr diagnostic, without a success path on stdout.

#### Scenario: Run without MCP from another directory

+ GIVEN a configured user launches the CLI from outside an existing project
+ WHEN the user runs `image-generator -p 'Create a hero' --project-dir <project> --output-dir web/assets`
+ THEN the CLI generates one verified image inside the selected project, prints its saved path, and exits zero without starting MCP

#### Scenario: Use the working directory by default

+ GIVEN a configured user starts inside a project
+ WHEN the user supplies `-p` without `--project-dir`
+ THEN the CLI confines the operation to the startup working directory and lets the agent propose the output path

#### Scenario: Reject an invalid root

+ GIVEN `--project-dir` points to a missing directory or a regular file
+ WHEN the user runs standalone generation
+ THEN the CLI exits nonzero and identifies the invalid project directory without starting MCP, calling a provider, or writing an image

#### Scenario: Reject a blank prompt or a misplaced option

+ GIVEN the user supplies a blank prompt or a directory flag without `-p` or `--prompt`
+ WHEN the invocation is validated
+ THEN the CLI exits nonzero before starting generation or MCP

## Traceability

- Parent product requirement: [FR-CLI-003](../../prd.md#fr-cli-003--standalone-generation).
- Dependencies: [FR-CLI-001](FR-CLI-001-Command-Modes.md), [FR-CLI-002](FR-CLI-002-Interactive-Configuration.md), [FR-CLI-004](FR-CLI-004-Directory-Aware-Placement.md), [FR-IMG-001](../3-image-generation/FR-IMG-001-Brief-Enrichment-and-Delegation.md), [FR-IMG-002](../3-image-generation/FR-IMG-002-OpenRouter-Image-Rendering.md), and [FR-IMG-003](../3-image-generation/FR-IMG-003-Workspace-Output-and-Reporting.md).
