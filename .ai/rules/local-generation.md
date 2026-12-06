# Local Generation Boundaries

- Keep RMCP handlers thin. Request validation, agent tool calls, provider I/O, and workspace publication belong to their respective modules. Use one implementation for both explicit-file and folder-only destinations.
- Treat paths and model output as untrusted. Give the agent no general filesystem, shell, HTTP, or MCP tools; enforce authorized locations and overwrite policy in Rust, not in the preamble.
- Redact at provider and MCP boundaries. Never forward secrets, raw provider bodies, local paths, or image bytes to logs. Reserve MCP stdout for protocol traffic.
- Test with temporary roots and fake provider responses. Verify that malformed input and unsafe destinations fail without a paid generation call.
