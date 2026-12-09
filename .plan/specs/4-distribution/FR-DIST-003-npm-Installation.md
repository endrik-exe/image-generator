# FR-DIST-003 — npm Installation

| Field | Value |
| --- | --- |
| Requirement ID | `FR-DIST-003` |
| Status | Current |
| Source | [PRD: npm Installation](../../prd.md#fr-dist-003--npm-installation) |
| Change policy | Immutable ID; append-only line history |

## Current Specification

### Requirement: Install the released executable from npm

+ The release SHALL be distributed on npm under the package name `image-generator-mcp`. `npm install -g image-generator-mcp` SHALL provide the `image-generator` executable on `PATH` without requiring Rust or Cargo.
+ The npm distribution SHALL use [cargo-npm](https://github.com/abemedia/cargo-npm) to generate a main package plus one platform package per target. The main package SHALL list the platform packages as `optionalDependencies` and expose a Node.js shim that locates the installed platform binary and forwards arguments, stdin/stdout/stderr, and the exit code. No postinstall scripts SHALL be used.
+ Platform packages SHALL cover Windows, Linux, and macOS on x64 and arm64: `x86_64-pc-windows-msvc`, `aarch64-pc-windows-msvc`, `x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu`, `x86_64-apple-darwin`, and `aarch64-apple-darwin`. Each platform package SHALL declare `os`/`cpu` constraints so npm installs only the matching one.
+ The npm package SHALL be built and published from the same reviewed source and version as the crates.io release. It SHALL NOT embed secrets or private project data, and SHALL include the approved license material.
+ The bundled skill SHALL prefer `npm install -g image-generator-mcp` over `cargo install` when bootstrapping a missing CLI, falling back to Cargo only when npm is unavailable.

#### Scenario: Install the executable globally without Rust

+ GIVEN a user has npm but not Rust or Cargo
+ WHEN the user runs `npm install -g image-generator-mcp`
+ THEN npm installs the platform package matching the user's OS and CPU
+ AND the `image-generator` executable is available on `PATH` and runs without a source checkout

#### Scenario: The shim forwards the process contract

+ GIVEN the main npm package is installed
+ WHEN the user runs `image-generator --version` or `image-generator --mcp`
+ THEN the Node.js shim runs the selected platform binary and forwards arguments, stdio, and the exit code transparently

#### Scenario: Publish from the reviewed source

+ GIVEN an approved release version and a configured npm token
+ WHEN the release workflow builds each target and runs `cargo npm generate` then `cargo npm publish`
+ THEN the main package and all platform packages are published at the same version, without postinstall scripts or embedded secrets

## Traceability

- Parent product requirement: [FR-DIST-003](../../prd.md#fr-dist-003--npm-installation).
- Dependencies: [FR-DIST-001](FR-DIST-001-Cargo-Installation.md), [FR-DIST-002](FR-DIST-002-Project-Skill-Installation.md).
- External reference: [cargo-npm](https://github.com/abemedia/cargo-npm).
