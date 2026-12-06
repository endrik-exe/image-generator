# Rust CLI standard

## Parser and dependencies

Use **clap 4** with derive-based parsing. Enable `derive` for `#[derive(Parser)]` and `env` for options with environment-variable fallbacks.

```toml
[dependencies]
clap = { version = "4", features = ["derive", "env"] }
```

Declare the binary name, version, and description once with `#[command(...)]`. Use `#[arg(...)]` for the argument contract: long and short names, help text, value names, environment variables, delimiters, and relationships. Let clap generate `--help` and `--version` and report invalid arguments. Do not walk `std::env::args()` or implement a second parser. `tokio` is for an async entry point when the application needs one; `anyhow` is for application errors and context. Neither is needed to parse arguments.

## File layout

| File or module | Responsibility |
| --- | --- |
| `src/cli.rs` | Define a single top-level `Cli` struct and its flags and positionals. Keep pure `resolve_*` helpers here to combine parsed values with loaded configuration. For structured values, delegate domain parsing to the module that owns the format. |
| `src/main.rs` | Own process startup: parse once with `Cli::parse()`, initialize logging, load config, apply and validate CLI overrides, handle early exits, and hand off to startup. Add error context at the entry point rather than printing the same error in multiple layers. |
| `src/config/` | Own persisted config types and loading. Do not make the config loader parse command-line arguments. |
| `src/startup.rs` | Own runtime initialization, feature setup, input resolution, and final mode dispatch. Keep command execution and I/O out of the parser. |

Use flat flags for modifiers or modes of one main workflow. Gate feature-specific arguments and their handlers with the same Cargo feature so unsupported options do not appear in help.

## Argument types and validation

- Use `bool` for presence-only switches, `Option<T>` for optional overrides, and `PathBuf` for paths. Use typed numbers instead of accepting numeric strings and converting them at dispatch.
- Use `Vec<T>` for repeatable options or a variadic positional. Declare append behavior with `ArgAction::Append` when needed. Set `value_delimiter` only when comma-separated values are part of the interface.
- If a setting must distinguish absent, enabled, and disabled, use `Option<bool>`. With `num_args = 0..=1`, `default_missing_value = "true"`, and `require_equals = true`, omission leaves the setting unset, `--color` enables it, and `--color=false` disables it without consuming a positional value.
- Express argument-only conflicts and requirements in clap. Validate structured values and rules that depend on loaded config after parsing but before starting the selected workflow. Report the offending option and expected format; do not silently discard invalid overrides.

## Resolution and startup order

1. **Parse first.** Help, version, and invalid argument syntax must not depend on readable config, credentials, or service availability.
2. **Load config and resolve overrides.** For an optional scalar setting, prefer an explicit argument, then its declared environment variable, then the loaded config value, then the application default. Apply the application default in the resolver, not in clap, when config must still be able to supply a value. A one-way `bool` switch can enable a setting from the command line without treating omission as an explicit `false`.
3. **Make collection and mode precedence explicit.** A supplied list normally replaces the configured list; an omitted list leaves config intact. For deliberate exceptions, document append order or merge keys and which entry wins. Document any mode or preset that overrides more specific values, and reject or explicitly order competing modes.
4. **Exit early for one-off actions.** A config display, setup wizard, or listing should not initialize clients or interactive UI it does not need. Setup may explicitly request that startup continue. Keep command results on stdout and diagnostics on stderr.
5. **Initialize and dispatch.** For normal runs, initialize shared state, initialize enabled features, resolve remaining input, then dispatch to the selected mode. A special mode that does not need the remaining initialization may dispatch earlier.

## Verification

Use `Cli::try_parse_from(...)` with an explicit argument list, including the binary name, to test parsing without reading real process arguments or exiting the test runner. Cover changed behavior such as repeated values, positionals, conflicting flags, and an absent override versus explicit `false`. Test config resolution separately, including any merge or precedence exceptions. For feature-gated arguments or early-exit actions, verify the relevant build or process behavior as well.
