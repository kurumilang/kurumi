# Kurumi

Kurumi is a statically typed, general-purpose language targeting native Linux x86-64 executables. The implementation plan uses Rust, Cranelift and a tracing runtime. The first release target is v0.1.0 Alpha under MIT OR Apache-2.0.

**Phase 2 · Syntax and semantic checking.** The development CLI validates one UTF-8 file as a program with a parameterless, unit-returning main function. It checks names, types and return paths. It cannot emit or run executables. No release has been published.

Build from the workspace root with Rust 2024 support. The CLI depends only on the local compiler library.

```sh
cargo build --workspace --locked
./target/debug/kurumi version
./target/debug/kurumi check crates/cli/tests/fixtures/valid.krm
cargo test --workspace --locked
```

The check command returns 0 on syntax and semantic success, 1 on source errors, 2 on usage or I/O errors and 3 on detected internal errors. Source errors go to stderr.

- Read the [language specification](docs/SPEC.md), [grammar](docs/GRAMMAR.ebnf) and [type rules](docs/TYPE-SYSTEM.md) together.
- Follow a program through the [compiler](docs/ARCHITECTURE.md), [memory model](docs/MEMORY-MODEL.md), [runtime](docs/RUNTIME.md) and [native boundary](docs/ABI.md).
- Review [feasibility and sources](docs/FEASIBILITY.md), [security](docs/SECURITY.md), [verification](docs/TESTING.md) and [release gates](docs/ROADMAP.md).
- Start independent review with the [handoff](docs/HANDOFF.md). [Contribution rules](AGENTS.md) and the [provenance ledger](docs/PROVENANCE.md) apply throughout.

The owner-approved foundation and conditional runtime decisions are recorded in [ADR 001](docs/adr/001-foundation.md), [ADR 002](docs/adr/002-roots.md) and deferred [ADR 003](docs/adr/003-multicore-heaps.md). Phase 2 passed independent review. GC and runtime choices remain conditional on future experiments.
