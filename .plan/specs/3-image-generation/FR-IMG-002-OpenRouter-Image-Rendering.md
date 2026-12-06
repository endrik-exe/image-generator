# FR-IMG-002 — OpenRouter Image Rendering

| Field | Value |
| --- | --- |
| Requirement ID | `FR-IMG-002` |
| Status | Current |
| Source | [PRD: OpenRouter Image Rendering](../../prd.md#fr-img-002--openrouter-image-rendering) |
| Change policy | Immutable ID; append-only line history |

## Current Specification

### Requirement: Request one image using the effective image settings

+ The renderer SHALL use an authenticated HTTPS `POST` to OpenRouter `/api/v1/images` with the enriched prompt, effective image model, `n: 1`, `response_format: b64_json`, and `output_format` derived from the destination. `.jpg` and `.jpeg` SHALL both request `jpeg`.
+ An explicit image model SHALL take precedence over the saved image default, then the built-in image default. It SHALL NOT change the thinking model. The payload SHALL NOT include local paths, overwrite permissions, or project files.
+ Unspecified `size` and `quality` SHALL be omitted. For supplied values, the adapter SHALL use the documented provider mapping or report that the value is unsupported. It SHALL NOT silently drop an option, substitute an approximation, or fall back to another model or encoding.

#### Scenario: Render using an explicit image model

+ GIVEN the caller selects a supported image model, `quality: high`, and a `.jpg` destination
+ WHEN the private renderer calls OpenRouter
+ THEN the request uses that image model, the enriched prompt, JPEG encoding, and the requested quality
+ AND the separate thinking model and omitted size are unaffected

#### Scenario: Report an unsupported option

+ GIVEN a caller requests `xhigh` on a model that only supports `auto`, `low`, `medium`, and `high`
+ WHEN the renderer evaluates the request or receives the provider rejection
+ THEN the tool reports the unsupported option without publishing a file or trying another model

### Requirement: Handle provider output and bounded failures

+ The renderer SHALL extract inline base64 bytes from `data[0].b64_json`, accepting raw base64 or a base64 data URL. It SHALL reject absent, empty, malformed, or mismatched image data; it SHALL NOT download a URL-only result.
+ The renderer SHALL enforce finite connection and request timeouts. It MAY retry at most once for a transient failure only when the first submission is known not to have been accepted as a paid job or duplicate charging is otherwise prevented. It SHALL NOT retry permanent errors, invalid output, or ambiguous timeouts.
+ Failures SHALL be actionable and redacted. Logs and error results SHALL NOT include raw provider payloads, auth data, prompts, or image bytes.

#### Scenario: OpenRouter returns invalid inline data

+ GIVEN the provider returns malformed base64 or an image of the wrong format
+ WHEN the response is processed
+ THEN the tool reports a render failure and the workspace does not receive a new or replacement image

#### Scenario: Submission outcome is unknown

+ GIVEN the request times out after it may have reached the provider
+ WHEN retry policy evaluates the failure
+ THEN the renderer reports the uncertainty without issuing another paid request

## Traceability

- Parent product requirement: [FR-IMG-002](../../prd.md#fr-img-002--openrouter-image-rendering).
- Dependencies: [FR-CLI-002](../1-cli/FR-CLI-002-Interactive-Configuration.md) supplies credentials and the default; [FR-IMG-001](FR-IMG-001-Brief-Enrichment-and-Delegation.md) supplies the prompt and authorized request; [FR-IMG-003](FR-IMG-003-Workspace-Output-and-Reporting.md) owns destination format and verified publication.
- External contract: [OpenRouter Image Generation](https://openrouter.ai/docs/guides/overview/multimodal/image-generation).
