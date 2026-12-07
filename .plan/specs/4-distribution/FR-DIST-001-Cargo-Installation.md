# FR-DIST-001 — Cargo Installation

| Field | Value |
| --- | --- |
| Requirement ID | `FR-DIST-001` |
| Status | Current |
| Source | [PRD: Cargo Installation](../../prd.md#fr-dist-001--cargo-installation) |
| Change policy | Immutable ID; append-only line history |

## Current Specification

### Requirement: Install the released executable from crates.io

+ The registry package SHALL use an available, owner-approved name and provide a binary named `image-generator` independently of the package name. Document the real `cargo install <published-package> --locked` command, minimum supported Rust version, verified platforms, and how to put Cargo's bin directory on `PATH`.
+ The approved package name SHALL be `image-generator-mcp`, published at https://crates.io/crates/image-generator-mcp. The install command SHALL be `cargo install image-generator-mcp --locked`, and it SHALL provide the `image-generator` executable.
+ The published package SHALL contain the files necessary to build and install the binary, including the lockfile, README, and approved license material, without secrets or private project data. Verify the package and release build before publication. A dry run SHALL NOT count as publication.
- Only an authorized release after owner approval SHALL upload the reviewed package. The candidate package name, version, license, and platform list SHALL NOT be treated as final until approved and verified.
+ Only an authorized release after owner approval SHALL upload the reviewed package. The package name `image-generator-mcp`, MIT license, and platform list are finalized. Version `0.1.0` is published at https://crates.io/crates/image-generator-mcp; version `0.1.1` is the next release version.
+ Verify installation from the released registry version in a clean install root. The installed binary SHALL run from outside the source checkout and support `--config`, standalone generation, and `--mcp` on the advertised targets. Installation SHALL NOT require OpenRouter credentials; use mocked generation for offline verification.
+ The released executable SHALL also install the bundled project skill without a source checkout as specified in [FR-DIST-002](FR-DIST-002-Project-Skill-Installation.md).

#### Scenario: Use the registry-installed command outside the checkout

+ GIVEN an approved release is available on crates.io and Cargo's bin directory is on `PATH`
+ WHEN a user installs that release and runs `image-generator --version` from another directory
+ THEN the command runs and reports the published version without needing a source checkout
+ AND release smoke tests confirm standalone generation and stdio MCP discovery with the installed executable

#### Scenario: Packaging passes before approval

+ GIVEN packaging and the dry-run checks pass but publication is not approved
+ WHEN release readiness is reviewed
+ THEN the package is reported as ready for approval rather than published, and no registry upload occurs

## Traceability

- Parent product requirement: [FR-DIST-001](../../prd.md#fr-dist-001--cargo-installation).
- Dependencies: [FR-CLI-001](../1-cli/FR-CLI-001-Command-Modes.md), [FR-CLI-002](../1-cli/FR-CLI-002-Interactive-Configuration.md), [FR-CLI-003](../1-cli/FR-CLI-003-Standalone-Generation.md), and [FR-MCP-001](../2-mcp/FR-MCP-001-Tool-Discovery-and-Invocation.md).
- External reference: [Cargo publishing guide](https://doc.rust-lang.org/cargo/reference/publishing.html).
