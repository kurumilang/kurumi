# Phase boundaries

Every transition requires independent Neon review and explicit owner approval. Phase numbers describe delivery order. Draft semantics can be narrowed only by agreement.

## 0 · Specification

Neon 4 approved the revised architecture and Niri (@notniri) authorized Phase 1. The [handoff](HANDOFF.md) tracks deferred findings, conditional GC and runtime decisions, and the six experiments (E-01 through E-03 passed locally, internal E-04 subset tested, E-05 and E-06 unrun).

## 1 · Foundation (approved baseline)

Create a Cargo workspace with compiler library and CLI, lockfile, dual license texts and focused tests. Implement UTF-8 snapshots, spans, lossless physical `NL` tokenization and multiline rules (`KRM-001`), parser-coordinated delimiter recovery (`KRM-002`), lossless integer literal preservation without frontend range rejection (`KRM-003`), the entire core grammar, AST, measurable frontend resource/recovery/depth/diagnostic/excerpt limits (`KRM-017`) and deterministic diagnostics. Provide only `kurumi version` and `kurumi check FILE.krm`. Describe `check` explicitly as syntax-only in help and successful output until semantic validation ships. `version` identifies a development build. Exit 0 for success, 1 for source errors, 2 for usage or I/O errors and 3 for detected compiler bugs. No manifest resolution, type analysis, runtime or backend.

Measurable acceptance criteria: the [Phase 1 frontend matrix](TESTING.md) passes completely under `cargo fmt --all -- --check`, `cargo check --workspace --locked`, `cargo test --workspace --locked` and `cargo clippy --workspace --all-targets --locked -- -D warnings`. Required observations include byte-identical repeated runs, lossless `NL` and integer-literal AST preservation, recovery preserving subsequent valid declarations, exact `limit - 1` / `limit` / `limit + 1` verification for every budget in [security](SECURITY.md) (with terminal `K0199` last and exit `1`), CLI process integration and bounded malformed-input fuzz/mutation runs. Record exact toolchain and corpus. No known crashes, hangs, invalid spans, swallowed errors or warnings. Verify a syntactically valid type mismatch still parses and that `check` accurately reports its syntax-only scope.

## 2–5 · First release (Minimal Alpha)

Phase 2 and Phase 3A passed independent review. Phase 3B native compilation passed independent review. The Phase 1 syntax-only contract remains available through the library's `parse` function.

| Phase | Deliverable | Gate & Tracked Findings |
|---|---|---|
| 2 | Single-file module, scopes, signatures, inference, canonical type equality, core types, numeric literal range validation and control flow | Invalid programs rejected before lowering. Review `KRM-003` (Phase 2 numeric validation and approved `i64::MIN` rule), `KRM-004` (`+=` restricted to `var` integers) and `KRM-005` (canonical alias equality, with parametric constructors deferred until needed). |
| 3 | Checked MIR, Cranelift codegen, object emission, PIE linking, stack probing and primitive calls | Pre-gate: `E-01` (Native ELF) and `KRM-015` (Cranelift lockfile, feature graph and advisory verification). Standalone Linux ELF exercises branches, calls, checked arithmetic including `MIN / -1` and `MIN % -1` (`KRM-016`, identical debug/release) and stack-probe/overflow behavior (`KRM-008`). Immutable literal strings are included. Collecting-call classification (`KRM-006`), managed result slots (`KRM-007`) and dynamic strings remain gated. |
| 4 | Single-heap-owner runtime ABI (`RuntimeContext*`), allocation, precise shadow-stack roots, strings, internal collection fixtures and cleanup | Pre-gate: `E-02` (Shadow stack on optimized native code). Gate: `E-03` (GC stress vs independent oracle) and initial `E-04` (Native ABI). Provides initial evidence for `KRM-006`, `KRM-007`, `KRM-009` (Alpha single-heap-owner + explicit context), `KRM-012` (`(null, 0)` slice safety) and `KRM-014` (panic/exception containment). Public collections need separate semantics. |
| 5 | v0.1.0 Alpha | Install on a clean supported host and build, run, check and format the documented examples with consistent debug and release behavior. |

Minimum approved Alpha covers the [core](SPEC.md), basic stdout, syntax and semantic diagnostics, `version`, `check`, `build`, `build --release`, `run` and `fmt`, small examples and installation instructions. Formatting must preserve comments, physical newlines and parse meaning and be idempotent. Use a single `.krm` input. No registry, async, SDK or external dependencies in user programs.

## 5.5 · Post-Alpha Language Core (Prerequisite to Phase 6)

Deliver foundational language abstractions **before** introducing async networking in Phase 6 (`KRM-005`):

- [5.5B](PHASE-5.5.md) canonical `Option<T>`, `T?` and exhaustive matching, accepted after focused re-review.
- [5.5C](PHASE-5.5.md) canonical `Result<T, E>` and postfix `?` with scoped cleanup, accepted after independent review.
- [5.5A](PHASE-5.5.md) value structs with immutable fields, accepted after independent re-review.
- [5.5D](PHASE-5.5.md) multi-file modules with explicit imports and private declarations by default, accepted after independent review.

Acceptance requires approved syntax/semantics updates in [SPEC](SPEC.md) and [TYPE-SYSTEM](TYPE-SYSTEM.md), end-to-end native compilation, GC root coverage for aggregates/enums and clean debug/release parity before Phase 6 begins.

## Public Alpha · Release validation

The [PA-A contract](RELEASE.md) defines PA-001 through PA-006 and the PA-A through PA-G sequence. Phase 5.5 is accepted. Freeze language features through publication. Niri (@notniri) accepted PA-A. The official installer belongs to PA-E.

## 6–9 · Expansion

6. **Async runtime & networking** (requires Phase 5.5 complete and pre-gate `E-05` Async GC passing): implement Tokio-backed task groups and TCP, HTTP and WebSocket applications. Resolve `KRM-010` (cooperative execution budgets, scheduler yields vs GC safepoints), `KRM-011` (task-group error selection determinism policy) and `KRM-013` (deadlock-free callback unregister/drain and late/duplicate completion handling). Verify lifecycle behavior under backpressure.
7. **Bindings, packages & editor tooling**: deliver safe C bindings (completing `E-04`, `KRM-012`, `KRM-013`, `KRM-014`), local then Git and registry resolution, reproducible installs, shared LSP and VS Code integration suitable for Open VSX. Specify `kurumi.toml` fields and editions, profile mapping, SemVer conflicts and `kurumi.lock` before exposing package commands. Add tooling only as it functions. Defer DAP until debug metadata is usable.
8. **Ecosystem packages**: verify separately versioned Discord, HTTP, web and database packages in approved isolated tests. See [upstream review](FEASIBILITY.md).
9. **Stabilization & multicore evaluation**: execute `E-06` (Multicore) and resolve deferred [ADR 003](adr/003-multicore-heaps.md) before finalizing the long-term runtime architecture. Require defined compatibility and stability criteria, generics, real workloads, security review, reliability testing and Windows and macOS validation. Any Karia migration experiment requires separate authorization and isolation.

Keep a small platform-independent standard library. Start with I/O, then evaluate paths, files, collections, time, math, encoding and testing. Add networking, tasks and synchronization with the runtime. Review environment, process, randomness, crypto, JSON, logs and regex against capability and maintenance costs. Keep large integrations separate. Defer macros and optional Python or JavaScript bridges.
