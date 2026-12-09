# FR-DIST-002 — Project Skill Installation

| Field | Value |
| --- | --- |
| Requirement ID | `FR-DIST-002` |
| Status | Current |
| Source | [PRD: Project Skill Installation](../../prd.md#fr-dist-002--project-skill-installation) |
| Change policy | Immutable ID; append-only line history |

## Current Specification

### Requirement: Install only the bundled project skill

+ `image-generator --add-skill` SHALL install the bundled `SKILL.md` at `.agents/skills/image-generator/SKILL.md`, relative to the startup working directory. The file SHALL have valid Agent Skills frontmatter with `name: image-generator`, a `version` field matching the executable's version, and a nonempty description. Create missing parent directories without following symlinks, junctions, or other reparse points. Do not search for a repository root, write to user-global locations, modify other skills, or register MCP.
+ The installer SHALL use atomic publication. If identical bundled content is already installed, report that the skill is already installed and exit zero. If the target contains different content, is unsafe, or cannot be written, preserve existing content, exit nonzero, and report the failure. Do not report success for a partial file.
+ The installer SHALL be version-aware. If an existing `SKILL.md` carries a valid `version` lower than the executable's version, the installer SHALL atomically replace it and report the upgrade. If the existing version is equal or higher, or the file has no parseable version, the installer SHALL preserve it and report a conflict. A newer installed version SHALL NOT be downgraded.
+ Installation SHALL complete offline without running Cargo, loading OpenRouter settings or credentials, starting MCP, or sending any request to a provider. Report the installed path on success. Installation does not grant the skill tool permissions or activate it in the host.

#### Scenario: Add the skill from an unconfigured project

+ GIVEN the CLI is available in a project with no `.agents` directory, no Cargo executable, and no OpenRouter credentials
+ WHEN the user runs `image-generator --add-skill`
+ THEN the CLI creates only the required directories and bundled skill file under that project and reports its path
+ AND it does not run Cargo, register MCP, or contact a provider

#### Scenario: Reinstall identical bundled content

+ GIVEN the installed `SKILL.md` is byte-for-byte identical to the bundled file
+ WHEN the user runs `image-generator --add-skill` again
+ THEN the CLI reports that the skill is already installed and exits zero without rewriting the file

#### Scenario: Preserve a customized skill

+ GIVEN the target `SKILL.md` exists with different content
+ WHEN the user runs `image-generator --add-skill`
+ THEN the CLI reports the conflict with a nonzero exit and leaves the file unchanged

#### Scenario: Upgrade an older installed skill

+ GIVEN the installed `SKILL.md` has a valid `version` lower than the executable's version
+ WHEN the user runs `image-generator --add-skill`
+ THEN the CLI atomically replaces it with the bundled content and reports the upgrade

#### Scenario: Preserve a newer installed skill

+ GIVEN the installed `SKILL.md` has a valid `version` higher than the executable's version
+ WHEN the user runs `image-generator --add-skill`
+ THEN the CLI reports the conflict with a nonzero exit and leaves the newer file unchanged

#### Scenario: Reject an unsafe target

+ GIVEN a component of the install path is a link or junction outside the project
+ WHEN the user runs `image-generator --add-skill`
+ THEN the CLI reports an unsafe install location and does not write outside the project

### Requirement: Prefer MCP and bootstrap the CLI only when needed

+ When the host activates the skill for image generation, the instructions SHALL tell it to use a compatible Image Generator `generate-image` tool if available in the active project context. It SHALL supply the required project-relative `output_path` under [FR-MCP-001](../2-mcp/FR-MCP-001-Tool-Discovery-and-Invocation.md). An installed binary or a client configuration file alone does not make an MCP tool available.
+ The instructions SHALL tell the caller to analyze the project's own visual styling before generating — theme colors and design tokens, typography, component styles, icon style, and intended placement — and pass those details in the brief, because the embedded agent cannot read the project. The instructions SHALL NOT direct the caller to send raw file paths, secrets, or full file contents to a provider.
- If the tool is unavailable before submission, the instructions SHALL tell the host to use the trusted `image-generator` executable with `-p`, the current project root, and authorized placement per [FR-CLI-003](../1-cli/FR-CLI-003-Standalone-Generation.md) and [FR-CLI-004](../1-cli/FR-CLI-004-Directory-Aware-Placement.md). If the executable is missing, check for Cargo and run `cargo install <approved-published-package> --locked` subject to host permissions and required user approval. The released skill SHALL use the actual package name from [FR-DIST-001](FR-DIST-001-Cargo-Installation.md), not a placeholder, unrelated package, or prompt-derived command. Verify the installed executable is usable, using Cargo's configured bin location if it is not on `PATH`, before generation. Do not modify the user's shell configuration.
- If the tool is unavailable before submission, the instructions SHALL tell the host to use the trusted `image-generator` executable with `-p`, the current project root, and authorized placement per [FR-CLI-003](../1-cli/FR-CLI-003-Standalone-Generation.md) and [FR-CLI-004](../1-cli/FR-CLI-004-Directory-Aware-Placement.md). If the executable is missing, check for Cargo and run `cargo install image-generator-mcp --locked` subject to host permissions and required user approval. The released skill SHALL use the actual package name `image-generator-mcp` from [FR-DIST-001](FR-DIST-001-Cargo-Installation.md), not a placeholder, unrelated package, or prompt-derived command. Verify the installed executable is usable, using Cargo's configured bin location if it is not on `PATH`, before generation. Do not modify the user's shell configuration.
+ If the tool is unavailable before submission, the instructions SHALL tell the host to use the trusted `image-generator` executable with `-p`, the current project root, and authorized placement per [FR-CLI-003](../1-cli/FR-CLI-003-Standalone-Generation.md) and [FR-CLI-004](../1-cli/FR-CLI-004-Directory-Aware-Placement.md). If the executable is missing, prefer `npm install -g image-generator-mcp` and fall back to `cargo install image-generator-mcp --locked` only when npm is unavailable, subject to host permissions and required user approval. The released skill SHALL use the actual package name `image-generator-mcp` from [FR-DIST-001](FR-DIST-001-Cargo-Installation.md) and [FR-DIST-003](FR-DIST-003-npm-Installation.md), not a placeholder, unrelated package, or prompt-derived command. Verify the installed executable is usable, using the npm global bin directory or Cargo's configured bin location if it is not on `PATH`, before generation. Do not modify the user's shell configuration.
- If both the CLI and Cargo are unavailable, or Cargo installation fails or is denied, the skill SHALL stop and surface a warning with the relevant next step. Missing Cargo guidance SHALL recommend installing Cargo or configuring the MCP tool; it SHALL NOT attempt to install Cargo itself. Missing host permissions SHALL NOT be bypassed. After any generation has been submitted, an error or unknown outcome SHALL be reported without automatically trying another backend.
+ If both the CLI, npm, and Cargo are unavailable, or installation fails or is denied, the skill SHALL stop and surface a warning with the relevant next step. Missing toolchain guidance SHALL recommend installing npm or Cargo, or configuring the MCP tool; it SHALL NOT attempt to install npm or Cargo itself. Missing host permissions SHALL NOT be bypassed. After any generation has been submitted, an error or unknown outcome SHALL be reported without automatically trying another backend.

#### Scenario: Use the available MCP tool

+ GIVEN the host exposes the compatible `generate-image` tool for the current project
+ WHEN the skill handles a request with an authorized destination
+ THEN it invokes that tool without probing for or installing the CLI

#### Scenario: Fold project styling into the brief

+ GIVEN the embedded agent cannot read the project and the caller has access to the project's theme, colors, typography, and component styles
+ WHEN the skill prepares a generation request
+ THEN it instructs the caller to analyze those styling details and include them in the brief
+ AND it does not instruct the caller to send raw file paths, secrets, or full file contents to a provider

#### Scenario: Use an existing CLI without Cargo

+ GIVEN the host has no compatible MCP tool but has a trusted working `image-generator` executable
+ WHEN the skill handles a valid generation request
+ THEN it uses one-shot CLI generation without running Cargo

#### Scenario: Install the missing CLI before generation

- GIVEN the MCP tool and CLI are unavailable but Cargo is available, the package has been published, and the host permits installation
- WHEN the skill handles a valid generation request
- THEN it installs only the approved crate, verifies the executable, and invokes one-shot CLI generation
+ GIVEN the MCP tool and CLI are unavailable but npm is available, the package has been published, and the host permits installation
+ WHEN the skill handles a valid generation request
+ THEN it installs only the approved npm package, verifies the executable, and invokes one-shot CLI generation

#### Scenario: Warn when no backend can be bootstrapped

- GIVEN the MCP tool, CLI, and Cargo are unavailable
- WHEN the skill handles a generation request
- THEN it stops and warns the user to install Cargo or configure MCP without attempting generation
+ GIVEN the MCP tool, CLI, npm, and Cargo are unavailable
+ WHEN the skill handles a generation request
+ THEN it stops and warns the user to install npm or Cargo, or configure MCP, without attempting generation

#### Scenario: Do not retry a submitted render through another backend

+ GIVEN a generation has been submitted through MCP or CLI
+ WHEN that submission fails or its outcome cannot be confirmed
+ THEN the skill reports the result without attempting another render or switching backends

## Traceability

- Parent product requirement: [FR-DIST-002](../../prd.md#fr-dist-002--project-skill-installation).
- Dependencies: [FR-CLI-001](../1-cli/FR-CLI-001-Command-Modes.md), [FR-CLI-003](../1-cli/FR-CLI-003-Standalone-Generation.md), [FR-CLI-004](../1-cli/FR-CLI-004-Directory-Aware-Placement.md), [FR-MCP-001](../2-mcp/FR-MCP-001-Tool-Discovery-and-Invocation.md), and [FR-DIST-001](FR-DIST-001-Cargo-Installation.md).
- External reference: [Agent Skills specification](https://agentskills.io/specification).
