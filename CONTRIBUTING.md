# Contributing to Kurumi

Thank you for your interest in contributing to **Kurumi**. Kurumi is developed with strict phase gates, locked dependencies, and reproducible verification so that specification, static semantics, native code generation, and runtime behavior stay in lockstep.

## Before You Start

1. Read [docs/SPEC.md](docs/SPEC.md), [docs/GRAMMAR.ebnf](docs/GRAMMAR.ebnf), [docs/TYPE-SYSTEM.md](docs/TYPE-SYSTEM.md), and [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).
2. Check [docs/SECURITY.md](docs/SECURITY.md) — every frontend, semantic, and native pass enforces explicit resource ceilings (`K0199`) and deterministic diagnostic ordering.
3. For non-trivial language features or syntax changes, open a Feature Request issue first so semantics, grammar, formatter rules, and safety boundaries can be agreed on before implementation.

## Host Prerequisites

- GNU/Linux `x86-64` with `glibc` and `/proc/self/fd`
- Rust and Cargo supporting Edition 2024 (verified with `1.100.1`)
- `/usr/bin/cc`, libc development headers, and a system linker

## Development Workflow

```sh
# Build the workspace with locked dependencies
cargo build --workspace --locked

# Format check
cargo fmt --all -- --check

# Static lint check (zero warnings)
cargo clippy --workspace --all-targets --locked -- -D warnings

# Run full debug and release test suites
cargo test --workspace --locked
cargo test --workspace --release --locked
```

Repeat the format, lint and test commands in `tools/kurumiup`, which has its own
workspace and lockfile. With a populated Cargo cache, set `CARGO_NET_OFFLINE=true`
to work offline.

The `kurumi-pr-verify` check tests GitHub's proposed merge into `main`, including
documentation-only changes. It uses Rust 1.100.1 with rustfmt and Clippy, checks
both workspaces, then runs `examples/factorial.krm` with a release build of the
compiler and compares stdout. Resolve merge conflicts before expecting a result.
The job has no release credentials or deployment environment.

## Quality & Verification Expectations

- **Debug/release parity:** Checked arithmetic, division-by-zero traps, and runtime exit codes (`70` / `71`) must behave identically in debug and `--release` profiles.
- **Formatter agreement:** Any grammar change must update `kurumi fmt` and include idempotency and comment/newline preservation tests.
- **No unverified claims in docs:** Every `.krm` example added to documentation or `README.md` must pass `kurumi check`, `kurumi fmt --check`, and `kurumi run`.
- **Dependency discipline:** Do not add crates or modify `Cargo.lock` without justifying license compatibility (`MIT` / `Apache-2.0`) and security audit impact.

## Reporting Security Issues

Do **not** open a public issue for security vulnerabilities. Follow the threat model and reporting process in [docs/SECURITY.md](docs/SECURITY.md).

## Licensing

By submitting a pull request, you agree that your contributions will be dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), matching the repository license.
