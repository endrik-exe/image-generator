# FR-CLI-001 — Command Modes

| Field | Value |
| --- | --- |
| Requirement ID | `FR-CLI-001` |
| Status | Current |
| Source | [PRD: Command Modes](../../prd.md#fr-cli-001--command-modes) |
| Change policy | Immutable ID; append-only line history |

## Current Specification

### Requirement: Select one mode before initialization

+ The CLI SHALL show help and exit successfully with no arguments or with `--help`. Help SHALL NOT load settings, prompt, start MCP, or contact OpenRouter.
- `--config` SHALL run setup and exit without starting MCP. `--mcp` and `--config` SHALL be mutually exclusive. The CLI SHALL reject unknown options, including `--http`, before startup.
- `--config` SHALL run setup and exit without starting MCP. `--mcp`, `--config`, and `-p` / `--prompt` SHALL be mutually exclusive. The CLI SHALL reject unknown options, including `--http`, before startup.
+ `--config` SHALL run setup and exit without starting MCP. `--mcp`, `--config`, `-p` / `--prompt`, and `--add-skill` SHALL be mutually exclusive. `--add-skill` SHALL dispatch the offline installer defined by [FR-DIST-002](../4-distribution/FR-DIST-002-Project-Skill-Installation.md) before loading generation settings. The CLI SHALL reject unknown options, including `--http`, before startup.

#### Scenario: Read help on an unconfigured installation

+ GIVEN no OpenRouter key or settings are available
+ WHEN the user runs `image-generator` or `image-generator --help`
+ THEN the CLI prints help and exits successfully without prompting

#### Scenario: Reject an obsolete or conflicting flag

- GIVEN the caller passes `--mcp --http` or `--mcp --config`
- WHEN the CLI parses the flags
- THEN it exits with a nonzero status and explains the invalid arguments without starting a mode
- GIVEN the caller supplies `--http` or combines any two of `--mcp`, `--config`, and `-p <PROMPT>`
- WHEN the CLI parses the flags
- THEN it exits nonzero with an invalid-argument diagnostic before loading settings or starting a mode
+ GIVEN the caller supplies `--http`, combines any two of `--mcp`, `--config`, `-p <PROMPT>`, and `--add-skill`, or combines `--add-skill` with a generation-only directory flag
+ WHEN the CLI parses the flags
+ THEN it exits nonzero with an invalid-argument diagnostic before loading settings, starting a mode, or writing skill files

### Requirement: Serve local MCP

+ `--mcp` SHALL use RMCP over stdio and SHALL fix the project root to the canonical startup working directory for the lifetime of the process. It SHALL NOT open a listening socket, infer a different root from the executable location, or accept a root from a tool call or MCP root announcement.
+ MCP stdout SHALL contain only MCP messages. Startup failures and operational diagnostics SHALL use stderr and SHALL NOT disclose secrets.
+ If no OpenRouter key is available, MCP startup SHALL fail without prompting and SHALL direct the user to `--config` or `OPENROUTER_API_KEY`.

#### Scenario: Start the subprocess from a project

+ GIVEN the client launches a configured binary with working directory set to its project
+ WHEN it runs `image-generator --mcp` and sends MCP initialization over stdin
+ THEN it receives only MCP frames on stdout and the server uses that startup directory as the project root

#### Scenario: Start without credentials

+ GIVEN neither the environment key nor a usable saved key is available
+ WHEN the client runs `image-generator --mcp`
+ THEN startup fails with a redacted stderr diagnostic and no interactive prompt

## Traceability

- Parent product requirement: [FR-CLI-001](../../prd.md#fr-cli-001--command-modes).
- Dependencies: [FR-CLI-002](FR-CLI-002-Interactive-Configuration.md) resolves credentials; [FR-MCP-001](../2-mcp/FR-MCP-001-Tool-Discovery-and-Invocation.md) defines the tool served after initialization.
