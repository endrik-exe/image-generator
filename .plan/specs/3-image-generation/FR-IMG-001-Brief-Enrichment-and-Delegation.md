# FR-IMG-001 — Brief Enrichment and Delegation

| Field | Value |
| --- | --- |
| Requirement ID | `FR-IMG-001` |
| Status | Current |
| Source | [PRD: Brief Enrichment and Delegation](../../prd.md#fr-img-001--brief-enrichment-and-delegation) |
| Change policy | Immutable ID; append-only line history |

## Current Specification

### Requirement: Enrich the brief without changing its intent

- The server SHALL run a request-scoped Rig agent using the configured thinking model. The agent SHALL follow the [frontend asset guideline](../../../.ai/guidelines/frontend-asset-agent.md) and preserve the requested subject, visual constraints, and intended use while improving descriptive detail.
+ Both modes SHALL run a request-scoped Rig agent using the configured thinking model. The agent SHALL follow the [frontend asset guideline](../../../.ai/guidelines/frontend-asset-agent.md) and preserve the requested subject, visual constraints, and intended use while improving descriptive detail.
- The agent SHALL receive the brief and whether it must suggest a filename stem. The host SHALL NOT supply the local destination, project contents, credentials, or filesystem tools to the model. The agent SHALL NOT invoke tools other than the private renderer.
- The agent SHALL receive the visual brief and whether a filename stem is needed. The host SHALL NOT supply raw local paths, project contents, credentials, or general filesystem tools. MCP exposes only the private renderer to its agent. Standalone CLI MAY additionally expose the scoped private directory-listing tool governed by [FR-CLI-004](../1-cli/FR-CLI-004-Directory-Aware-Placement.md).
+ The agent SHALL receive the visual brief and, when the caller authorized a destination, that destination as a constraint. The host SHALL NOT supply raw local paths, project contents, credentials, or general filesystem tools. Both modes expose only the private `generate_image` tool to the agent.

#### Scenario: Enrich a hero illustration brief

+ GIVEN a client requests a minimal product hero with room for a heading on the left
+ WHEN the Rig agent prepares the prompt
+ THEN the private renderer receives a refined brief that preserves the subject, minimalist style, and left-side negative space

### Requirement: Delegate through a constrained private tool

- The private `render_image` tool SHALL take a nonblank enriched `prompt` of at most 32,000 characters and a `filename_stem` only for a folder-only request. An explicit filename SHALL NOT be changed. The host SHALL reject invalid tool arguments before rendering.
+ The private `generate_image` tool SHALL take a nonblank enriched `prompt` of at most 32,000 characters and a project-relative `output` path. Rust SHALL parse and validate the `output` path before rendering. An explicit caller-authorized filename SHALL NOT be changed. The host SHALL reject invalid tool arguments before rendering.
+ The host SHALL bind the effective image model, requested size and quality, and overwrite policy outside model-controlled arguments. The agent SHALL NOT be able to override them through its brief or tool payload.
+ The host SHALL cap agent turns and elapsed time and accept at most one authorized render invocation per request. Any separately allowed provider retry is governed by [FR-IMG-002](FR-IMG-002-OpenRouter-Image-Rendering.md).
- The MCP response SHALL use the verified render receipt if one was committed, regardless of the agent's closing text. Without a verified receipt, a skipped or failed call SHALL return an error.
+ Both entry points SHALL report from the verified publication receipt if one was committed, regardless of the agent's closing text or subsequent failure. Without a verified receipt, a skipped or failed render SHALL return an error.

#### Scenario: Model attempts to change the target or call twice

- GIVEN the caller supplied `public/images/hero.webp` without overwrite permission
- WHEN a fake model supplies a different destination or requests a second render after an authorized invocation
- THEN Rust rejects the unauthorized arguments or repeated invocation before an additional image request or write
+ GIVEN the caller supplied `public/images/hero.webp` without overwrite permission
+ WHEN a fake model supplies a different destination or requests a second render after an authorized invocation
+ THEN Rust rejects the unauthorized arguments or repeated invocation before an additional image request or write

#### Scenario: Model claims success without rendering

+ GIVEN the model returns text saying that it saved the image but never invokes the private tool
+ WHEN the run ends
+ THEN the MCP call returns an error rather than a purported saved path

## Traceability

- Parent product requirement: [FR-IMG-001](../../prd.md#fr-img-001--brief-enrichment-and-delegation).
- Dependencies: [FR-CLI-002](../1-cli/FR-CLI-002-Interactive-Configuration.md) supplies the thinking model; [FR-MCP-001](../2-mcp/FR-MCP-001-Tool-Discovery-and-Invocation.md) validates public inputs; [FR-IMG-002](FR-IMG-002-OpenRouter-Image-Rendering.md) and [FR-IMG-003](FR-IMG-003-Workspace-Output-and-Reporting.md) define rendering and publication.
- Standalone dependencies: [FR-CLI-003](../1-cli/FR-CLI-003-Standalone-Generation.md) defines the CLI entry point; [FR-CLI-004](../1-cli/FR-CLI-004-Directory-Aware-Placement.md) governs discovery and placement authorization.
