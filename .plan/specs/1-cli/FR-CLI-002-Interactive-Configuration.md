# FR-CLI-002 — Interactive Configuration

| Field | Value |
| --- | --- |
| Requirement ID | `FR-CLI-002` |
| Status | Current |
| Source | [PRD: Interactive Configuration](../../prd.md#fr-cli-002--interactive-configuration) |
| Change policy | Immutable ID; append-only line history |

## Current Specification

### Requirement: Configure OpenRouter on an interactive terminal

+ `--config` SHALL use `inquire` to collect or replace the OpenRouter API key, independently edit the default thinking and image model IDs, and confirm the changes before saving. It SHALL NOT display the entered or stored key.
+ The wizard SHALL show effective model defaults and let users keep stored values. It SHALL validate changed fields locally: a replacement key must be nonblank and each model ID must be a nonblank OpenRouter model slug; it SHALL NOT require a provider call. Changes SHALL NOT be persisted on cancellation or terminal failure before confirmation.
- The key SHALL be saved in per-user secure credential storage; model settings SHALL be stored in per-user application config outside the client project. If secure persistence is unavailable, the wizard SHALL report the failure without falling back to plaintext. Without an interactive terminal, it SHALL fail with guidance instead of hanging.
+ The key SHALL be saved in per-user secure credential storage, separate from the configuration files. If secure persistence is unavailable, the wizard SHALL report the failure without falling back to plaintext. Without an interactive terminal, it SHALL fail with guidance instead of hanging.
+ The wizard SHALL save non-secret settings in the `.image-generator` directory under the current user's resolved home directory (`~/.image-generator/`), creating it as needed on confirmed save. The path SHALL NOT depend on the client project's working directory. If the home directory cannot be resolved, the wizard SHALL report an error rather than using the project directory.

#### Scenario: Share model defaults across projects

+ GIVEN the user has an available OpenRouter key but no configuration directory yet
+ WHEN the user saves model defaults with `--config` from one project and then starts `--mcp` from another project as the same user
+ THEN setup creates `~/.image-generator/` and `--mcp` loads the saved model defaults from there
+ AND no API key is written to a configuration file

#### Scenario: Update one setting

+ GIVEN a key and both model defaults are already saved
+ WHEN the user changes only the image model and confirms
+ THEN the new image model is persisted and the stored key and thinking model are unchanged
+ AND no OpenRouter request is made

#### Scenario: Cancel the wizard

+ GIVEN the user has entered a replacement key and a new thinking model
+ WHEN the user cancels before confirmation
+ THEN the previous key and model settings remain intact

### Requirement: Resolve settings for generation and serving

+ A nonblank `OPENROUTER_API_KEY` SHALL override the key from secure storage without being persisted. The wizard SHALL NOT show or copy the environment value into storage automatically.
- Serving SHALL use saved model defaults when present. The built-in image default SHALL be `openai/gpt-image-2`; the built-in thinking default SHALL support the private tool call. The per-call image override is governed by [FR-IMG-002](../3-image-generation/FR-IMG-002-OpenRouter-Image-Rendering.md).
+ Standalone CLI generation and MCP SHALL read the same per-user model defaults and resolve the key in the same order. The built-in image default SHALL be `openai/gpt-image-2`; the built-in thinking default SHALL support the private tool calls required in each mode. The MCP per-call image override is governed by [FR-IMG-002](../3-image-generation/FR-IMG-002-OpenRouter-Image-Rendering.md).
+ If no key is available in standalone mode, the CLI SHALL fail without prompting and point to `--config` or `OPENROUTER_API_KEY`.

#### Scenario: Use the environment key for standalone generation

+ GIVEN a user has a saved key and supplies a different `OPENROUTER_API_KEY`
+ WHEN standalone generation reaches OpenRouter
+ THEN it authenticates with the environment key and leaves the saved key unchanged

#### Scenario: Start with an environment key

+ GIVEN the user has a saved key and supplies a different `OPENROUTER_API_KEY` to the launcher
+ WHEN a valid MCP request runs
+ THEN OpenRouter calls authenticate with the environment key and the saved key is unchanged

## Traceability

- Parent product requirement: [FR-CLI-002](../../prd.md#fr-cli-002--interactive-configuration).
- Dependency: [FR-CLI-001](FR-CLI-001-Command-Modes.md) governs how the wizard and server are selected.
