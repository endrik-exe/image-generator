# FR-MCP-001 — Tool Discovery and Invocation

| Field | Value |
| --- | --- |
| Requirement ID | `FR-MCP-001` |
| Status | Current |
| Source | [PRD: Tool Discovery and Invocation](../../prd.md#fr-mcp-001--tool-discovery-and-invocation) |
| Change policy | Immutable ID; append-only line history |

## Current Specification

### Requirement: Expose one public tool

+ MCP `tools/list` SHALL expose exactly one tool named `generate-image` with title `Generate and Store an Image`. Its description SHALL say it uses an external service and writes to a project-relative destination. Annotations SHALL NOT describe it as read-only or closed-world.
+ The private Rig renderer SHALL NOT be listed or callable as an MCP tool.

#### Scenario: Discover public capabilities

+ GIVEN MCP initialization has completed over stdio
+ WHEN the client requests `tools/list`
+ THEN the only tool entry is `generate-image` and its schema describes the destination and overwrite default

### Requirement: Validate the public request

+ `prompt` SHALL be a required nonblank string of at most 32,000 characters.
+ `output_path` SHALL be a required nonblank string of at most 1,024 characters and meet [FR-IMG-003](../3-image-generation/FR-IMG-003-Workspace-Output-and-Reporting.md).
+ `model` SHALL be an optional nonblank string of at most 255 characters containing an OpenRouter image model ID. `size` SHALL be an optional nonblank string of at most 50 characters.
+ `quality` SHALL be optional with one of `auto`, `low`, `medium`, `high`, `xhigh`, or `max`. That vocabulary does not guarantee provider support.
+ `overwrite` SHALL be an optional boolean that defaults to `false`. For compatibility with the GO4Marketing handler, explicit `null` in any optional field SHALL be treated as omission.
+ The server SHALL reject invalid fields and destinations before the agent or provider runs. It SHALL report tool execution failures with MCP `isError: true`, an actionable explanation, and the destination only when validated. It SHALL NOT expose provider bodies, prompts, base64 data, or credentials in error messages.

#### Scenario: Reject invalid schema values

+ GIVEN a request has a blank prompt, an overlong path, an unknown quality, or a string instead of a boolean for overwrite
+ WHEN the client calls `generate-image`
+ THEN the call fails with an error identifying the invalid field and no agent or provider work occurs

#### Scenario: Accept the existing full-path call shape

+ GIVEN a client passes `prompt`, `output_path` of `public/images/hero.webp`, and `quality` of `high`
+ WHEN the request is validated
+ THEN it proceeds with the specified path and quality and overwrite set to false

## Traceability

- Parent product requirement: [FR-MCP-001](../../prd.md#fr-mcp-001--tool-discovery-and-invocation).
- Dependencies: [FR-CLI-001](../1-cli/FR-CLI-001-Command-Modes.md) governs transport; [FR-IMG-001](../3-image-generation/FR-IMG-001-Brief-Enrichment-and-Delegation.md) governs delegation; [FR-IMG-003](../3-image-generation/FR-IMG-003-Workspace-Output-and-Reporting.md) governs destinations and success results.
