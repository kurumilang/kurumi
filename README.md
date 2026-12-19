# Kurumi

Kurumi is a statically typed language that compiles to native Linux x86-64 executables using Cranelift. **0.1.0-alpha.1** is an unpublished development version. The source is licensed under [MIT](LICENSE-MIT) OR [Apache-2.0](LICENSE-APACHE).

## Install from source

Use a GNU/Linux x86-64 host with /proc/self/fd, glibc, Rust and Cargo (tested with 1.100.1), a working `/usr/bin/cc`, libc development files and a system linker. Run these commands from the repository root. The initial build needs access to the locked crates or a populated Cargo cache.

```sh
cargo install --path crates/cli --locked --root "$PWD/target/local"
export PATH="$PWD/target/local/bin:$PATH"
kurumi version
```

For development, use `cargo build --workspace --locked` and `cargo test --workspace --locked`. Add `--offline` with a populated cache. The installed CLI embeds the runtime archive. Building and running source still require the system C toolchain.

## Quick start

```sh
kurumi check examples/factorial.krm
kurumi fmt --check examples/factorial.krm
kurumi run examples/factorial.krm
kurumi build --release examples/factorial.krm
./examples/factorial
```

Both executions print `Merhaba, dünya!`. The [factorial example](examples/factorial.krm) uses recursion, mutation, checked arithmetic and UTF-8 concatenation. [answer.krm](examples/answer.krm) also writes an embedded NUL. Native programs run without Kurumi or Rust installed. They require a compatible dynamic loader and libc. The minimum glibc version and clean-host installation remain unverified.

## Commands

| Command | Behavior |
|---|---|
| `kurumi version` | Print the compiler version and target. |
| `kurumi check FILE.krm` | Check syntax and types without generating code. |
| `kurumi fmt FILE.krm` | Format one syntactically valid file in place, without resolving imports. |
| `kurumi fmt --check FILE.krm` | Report formatting differences without writing. |
| `kurumi build [--release] FILE.krm` | Create a sibling executable without the suffix. Existing outputs are never replaced. |
| `kurumi run FILE.krm` | Build and execute a temporary debug program. Requires an executable temporary filesystem. |

Formatting uses four spaces per nesting level, spaces around binary operators and tight unary operators. It preserves comments, literal contents and every LF or CRLF, including missing final newlines. Use regular files in trusted directories. See [file replacement limits](docs/SECURITY.md#formatting).

Exit codes are 0 for success, 1 for invalid programs, resource limits or formatting differences, 2 for usage, I/O or linker errors, and 3 for internal compiler errors. `run` forwards the program status. Runtime failures use 70 and detected invariant violations use 71. Fatal signals can terminate execution without cleanup.

## Language at a glance

```text
fn main() {
    let name: str = "Kurumi"
    var n = 1
    n += 1
    if n == 2 {
        print("Hello, " + name)
    }
}
```

- One UTF-8 file, one parameterless `fn main()` returning `unit`. Separate statements with newlines. Use `//` for comments. Continue expressions after operators.
- `let` is immutable, `var` permits assignment. Types are inferred for locals. Functions declare parameter types and use `-> T` for non-unit results. Return explicitly with `return`.
- `int` is signed `i64`. Both profiles check overflow and division errors. Only mutable integers support `+=`. Conditions require `bool`. Operators `&&` and `||` short-circuit.
- `str` holds immutable UTF-8 bytes. Use `+` to concatenate strings and `print` to write a string followed by LF. No implicit conversions.

- Phase 5.5A adds nominal value structs, labeled construction, field reads and `()`. For example, `struct Item { name: str }` defines the type of `Item(name: "tea")`. Fields are immutable. Replace a whole value through `var`. See the [reserved names](docs/SPEC.md#phase-55-syntax) before migrating older sources.

- Phase 5.5B adds `Option<T>` (also `T?`). For `let name: str? = None`, use `match name { Some(s) => print(s), None => print("unknown") }`. Both variants are required.

- Phase 5.5C adds `Result<T, E>`, `Ok(value)` and `Err(error)`. Use `let value = read()?` inside a Result-returning function with the same error type. Only a unit success allows a standalone `save()?`. Handle both variants explicitly in `main`.

- Phase 5.5D resolves `import util.math.add as sum` to `pub fn add` in `util/math.krm` under the entry file’s directory. Call it as `sum(a, b)`. Only the entry declares `main`. Items and fields default to private. Imports precede declarations. Cycles, duplicate targets within a module and symlink paths are rejected.

See the [specification](docs/SPEC.md), [grammar](docs/GRAMMAR.ebnf) and [type rules](docs/TYPE-SYSTEM.md). There are no packages, async tasks, public native bindings or general-purpose standard library yet.

## Limits and review

The single-owner tracing heap has a 64 MiB object budget. Stack exhaustion is fatal. Programs run with the caller's permissions. Do not run untrusted programs. Root and result-slot verification remains open for future value layouts and runtime integrations. Automated RustSec auditing and cross-host verification are pending.

See [release notes](CHANGELOG.md), [dependency notices](docs/DEPENDENCIES.md), [security](docs/SECURITY.md), [tests](docs/TESTING.md), [architecture](docs/ARCHITECTURE.md), [audit handoff](docs/HANDOFF.md) and [provenance](docs/PROVENANCE.md).
