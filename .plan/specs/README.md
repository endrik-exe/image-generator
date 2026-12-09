# Image Generator MCP Specification Set

These execution contracts derive from the [PRD](../prd.md). The registry has eleven current IDs and no retired IDs. Existing IDs remain unchanged.

| Area | ID | Execution specification |
| --- | --- | --- |
| `1-cli/` | `FR-CLI-001` | [Command Modes](1-cli/FR-CLI-001-Command-Modes.md) |
| `1-cli/` | `FR-CLI-002` | [Interactive Configuration](1-cli/FR-CLI-002-Interactive-Configuration.md) |
| `1-cli/` | `FR-CLI-003` | [Standalone Generation](1-cli/FR-CLI-003-Standalone-Generation.md) |
| `1-cli/` | `FR-CLI-004` | [Directory-Aware Placement](1-cli/FR-CLI-004-Directory-Aware-Placement.md) |
| `2-mcp/` | `FR-MCP-001` | [Tool Discovery and Invocation](2-mcp/FR-MCP-001-Tool-Discovery-and-Invocation.md) |
| `3-image-generation/` | `FR-IMG-001` | [Brief Enrichment and Delegation](3-image-generation/FR-IMG-001-Brief-Enrichment-and-Delegation.md) |
| `3-image-generation/` | `FR-IMG-002` | [OpenRouter Image Rendering](3-image-generation/FR-IMG-002-OpenRouter-Image-Rendering.md) |
| `3-image-generation/` | `FR-IMG-003` | [Workspace Output and Reporting](3-image-generation/FR-IMG-003-Workspace-Output-and-Reporting.md) |
| `4-distribution/` | `FR-DIST-001` | [Cargo Installation](4-distribution/FR-DIST-001-Cargo-Installation.md) |
| `4-distribution/` | `FR-DIST-002` | [Project Skill Installation](4-distribution/FR-DIST-002-Project-Skill-Installation.md) |
| `4-distribution/` | `FR-DIST-003` | [npm Installation](4-distribution/FR-DIST-003-npm-Installation.md) |

## Specification lifecycle

1. Approve changes to the PRD before introducing a new requirement. Add one file per approved ID in its stable numbered area; never rename, renumber, reuse, or delete historical IDs.
2. Use an unprefixed requirement heading and unprefixed `#### Scenario:` headings. Prefix active normative statements and every BDD clause (`GIVEN`, `WHEN`, `THEN`, `AND`) with `+ `, without a nested list marker.
3. Keep superseded content in place with a `- ` marker and add the replacement immediately after it with `+ `. Supersede all old clauses when replacing a scenario. Keep the original source and immutable ID; append lifecycle metadata for retirements rather than erasing history.
4. Keep source and dependency links current. Update this registry and the [planning index](../index.md) when adding or retiring requirements. Verify IDs, filenames, markers, and links before handoff.
