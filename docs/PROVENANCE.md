# Project Provenance and Attribution Record

This document records project ownership, development attribution, and milestone approvals for transparency and academic integrity (`KRM-019`).

## Ownership and Attribution

- **Project Owner & Maintainer:** Niri (`@0xniri`) — initiated the Kurumi project, selected its name and direction, defined language and architectural requirements, and holds approval authority over releases and phase transitions.
- **AI-Assisted Engineering & Review:** AI-assisted specification, implementation, and independent technical review tools were used throughout development. AI-generated specifications, analysis, documentation, and code are not attributed to the project owner as manually authored human work.

Detailed internal session logs and operational records are maintained outside the public repository.

## Approved Milestones

| Stage | Scope | Status |
|---|---|---|
| Phase 0 | Initial specification, grammar, architecture, runtime, ABI, memory-model, security, testing, feasibility, and ADR foundation | Approved |
| Phase 1–2 | Lexer, parser, AST, semantic analysis, type/control-flow checks, diagnostics, and CLI | Approved |
| Phase 3–4 | Typed MIR, Cranelift native codegen, shadow-stack GC runtime, Miri checks, and feasibility experiments (`E-01`–`E-04`) | Approved |
| Phase 5 | `0.1.0-alpha.1` workspace candidate, formatter, file safety checks, and examples | Approved |
| Phase 5.5 (A–D) | Structs, `unit`, `Option`, `Result`, exhaustive `match`, `?` propagation, and module system | Approved |
| PA-A | Public Alpha release contract and gates (`PA-001`–`PA-006`) | Accepted |
| PA-B | Dependency vulnerability scans, native toolchain provenance, and preliminary notice review | Accepted |
| PA-C | Multi-environment compatibility matrix and offline VM validation (including initial preparation limits and offline completion) | Accepted |
| PA-D (D1–D5) | Reproducible source/binary archive recipes and third-party license inventory | Technically accepted |
| PA-E | `kurumiup` toolchain manager and manual installation route | Technically closed (production trust disabled) |
| PA-F1 | Release trust baseline and workflow isolation preparation | In progress (production signing/publication disabled) |

## Licensing and Third-Party Notices

- Kurumi's original code is dual-licensed under `MIT OR Apache-2.0` (see [LICENSE](../LICENSE), [LICENSE-MIT](../LICENSE-MIT), and [LICENSE-APACHE](../LICENSE-APACHE)).
- Third-party components retain their original licenses and copyright notices; see [THIRD-PARTY-NOTICES.md](../THIRD-PARTY-NOTICES.md), [DEPENDENCIES.md](DEPENDENCIES.md), and [LICENSE-INVENTORY.md](LICENSE-INVENTORY.md).
