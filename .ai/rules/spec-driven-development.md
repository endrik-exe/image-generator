# Spec-Driven Development Rules

- Read the [planning index](../../.plan/index.md), [PRD](../../.plan/prd.md), and [spec registry](../../.plan/specs/README.md) before altering scope or implementation contracts. Read each affected spec in full.
- Keep approved product behavior in the PRD, detailed scenarios in the corresponding spec, and implementation decisions in [ARCHITECTURE.md](../../ARCHITECTURE.md). Do not turn open questions or proposals into approved requirements.
- Keep IDs immutable and use append-only `+`/`-` history as defined in the registry. Link every spec to its PRD source and material dependencies.
