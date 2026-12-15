# Kurumi

Kurumi is a statically typed, general-purpose language targeting native Linux x86-64 executables. The implementation plan uses Rust, Cranelift and a tracing runtime. The first release target is v0.1.0 Alpha under MIT OR Apache-2.0.

**Phase 4B · Native development build.** The CLI accepts one UTF-8 file with a parameterless, unit-returning main function. It compiles integers, booleans, immutable string literals, functions and control flow to dynamically linked Linux x86-64 PIE executables. The CLI embeds the private Rust runtime archive. Programs use scalar values and immutable literal strings. No tracing collector or dynamic strings are available. No release has been published.

Build on x86_64-unknown-linux-gnu with Rust 2024 (tested with Rust 1.100.1), the locked [dependencies](docs/DEPENDENCIES.md), /usr/bin/cc, libc development files and a system linker.

```sh
cargo build --workspace --locked
./target/debug/kurumi version
./target/debug/kurumi check examples/answer.krm
./target/debug/kurumi run examples/answer.krm
./target/debug/kurumi build --release examples/answer.krm
./examples/answer
cargo test --workspace --locked
```

Use `kurumi build program.krm` for an unoptimized build or add `--release` before the file for speed optimization. Both profiles check integer arithmetic. Build creates a new sibling executable without the .krm suffix. Existing files and symlinks are never replaced. Move an earlier output before rebuilding to the same path. Run executes only a fresh temporary build and removes it afterward. The [example](examples/answer.krm) writes an embedded NUL in its second line.

`check` returns 0 on syntax and semantic success. Compiler diagnostics go to stderr. Source errors and [native resource limits](docs/SECURITY.md) return 1, usage, I/O and linker errors return 2, and internal errors including MIR and Cranelift verification failures return 3. Native limits apply only to `build` and `run`. Once the program starts, `run` forwards its exit status.

- Read the [language specification](docs/SPEC.md), [grammar](docs/GRAMMAR.ebnf) and [type rules](docs/TYPE-SYSTEM.md) together.
- Follow a program through the [compiler](docs/ARCHITECTURE.md), [memory model](docs/MEMORY-MODEL.md), [runtime](docs/RUNTIME.md) and [native boundary](docs/ABI.md).
- Review [feasibility and sources](docs/FEASIBILITY.md), [security](docs/SECURITY.md), [verification](docs/TESTING.md) and [release gates](docs/ROADMAP.md).
- Start independent review with the [handoff](docs/HANDOFF.md). [Contribution rules](AGENTS.md) and the [provenance ledger](docs/PROVENANCE.md) apply throughout.

The owner-approved foundation and conditional runtime decisions are recorded in [ADR 001](docs/adr/001-foundation.md), [ADR 002](docs/adr/002-roots.md) and deferred [ADR 003](docs/adr/003-multicore-heaps.md). Phase 3B passed independent review. The isolated E-02 root tracking experiment passed independent review. GC and runtime choices remain conditional on future experiments.
