<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme-hero.svg" />
    <source media="(prefers-color-scheme: light)" srcset="assets/readme-hero-light.svg" />
    <img src="assets/readme-hero.svg" alt="Kurumi — Readable static types. Checked arithmetic. Native x86-64 binaries." width="100%" />
  </picture>
</p>

<p align="center">
  <a href="https://kurumi.run"><strong>Website</strong></a> &middot;
  <a href="https://kurumi.run/learn"><strong>Docs</strong></a> &middot;
  <a href="docs/SPEC.md"><strong>Spec</strong></a> &middot;
  <a href="#kurumi-essentials-roadmap"><strong>Roadmap</strong></a> &middot;
  <a href="docs/SECURITY.md"><strong>Security</strong></a> &middot;
  <a href="#community--contributing"><strong>Community</strong></a>
</p>

---

**Kurumi** is a statically typed, ahead-of-time compiled programming language that produces standalone Linux `x86-64` executables. It combines a small, semicolon-free syntax with checked integer arithmetic, explicit `Option` / `Result` error handling, and a tracing runtime.

Project owner and maintainer: [@0xniri](https://github.com/0xniri).

> **Status (`0.1.0-alpha.1`):** Pre-release Alpha. Official binary installers are not published yet; building from source on GNU/Linux `x86-64` is currently required. The development branch includes changes beyond the original Alpha candidate.

---

## Hello World

Create a file named `hello.krm`:

```rust
fn main() {
    print("Hello, Kurumi!")
}
```

Run your program:

```console
$ kurumi run hello.krm
Hello, Kurumi!
```

---

## Language Tour

### Structs, `Option<T>` (`T?`), `Result<T, E>`, `match`, and `?`

Create `config_banner.krm`:

```rust
struct Service {
    name: str,
    release: str?,
}

fn resolve_release(svc: Service) -> Result<str, str> {
    match svc.release {
        Some(tag) => {
            return Ok(tag)
        },
        None => {
            return Err("missing release tag")
        },
    }
}

fn format_status(svc: Service) -> Result<str, str> {
    let tag = resolve_release(svc)?
    return Ok(svc.name + " (" + tag + ")")
}

fn main() {
    let svc = Service(name: "kurumi-api", release: Some("0.1.0-alpha.1"))
    match format_status(svc) {
        Ok(line) => print(line),
        Err(msg) => print("error: " + msg),
    }
}
```

```console
$ kurumi run config_banner.krm
kurumi-api (0.1.0-alpha.1)
```

### Functions and Checked Arithmetic

Create `factorial.krm`:

```rust
fn factorial(n: int) -> int {
    if n <= 1 {
        return 1
    }
    return n * factorial(n - 1)
}

fn main() {
    var n = 4
    n += 1
    let result = factorial(n)
    if result == 120 {
        print("5! = 120 — verified natively")
    } else {
        print("Unexpected result")
    }
}
```

```console
$ kurumi run factorial.krm
5! = 120 — verified natively
```

### Multi-File Modules

Define a module in `util/greet.krm`:

```rust
pub struct Message {
    pub text: str,
}

pub fn build(target: str) -> Message {
    return Message(text: "Hello, " + target + "!")
}
```

Import and call it from `main.krm`:

```rust
import util.greet.build as make_greeting

fn main() {
    let msg = make_greeting("Kurumi")
    print(msg.text)
}
```

```console
$ kurumi run main.krm
Hello, Kurumi!
```

---

## Implemented Features (`0.1.0-alpha.1`)

| | Area | Available in `0.1.0-alpha.1` |
|---|---|---|
| <img src="assets/icons/native.svg" width="20" height="20" alt="" /> | **Native Binaries** | Compiles `.krm` files directly to standalone Linux `x86-64` PIE executables (depends only on `libc.so.6`). |
| <img src="assets/icons/safety.svg" width="20" height="20" alt="" /> | **Checked Arithmetic** | Signed `i64` overflow, division by zero, and `i64::MIN / -1` stay checked in `--release` builds, exiting with status `70`. |
| <img src="assets/icons/types.svg" width="20" height="20" alt="" /> | **Types & Error Flow** | `int` (`i64`), `bool`, UTF-8 `str`, `unit`, immutable value `struct`, `Option<T>` (`T?`), `Result<T, E>`, `?`, and exhaustive `match`. |
| <img src="assets/icons/modules.svg" width="20" height="20" alt="" /> | **Modules** | File-per-module layout, `import path.item [as alias]`, private by default with `pub`, cycle and symlink rejection. |
| <img src="assets/icons/gc.svg" width="20" height="20" alt="" /> | **Tracing Heap** | Single-owner 64 MiB tracing heap with statically verified shadow-stack root tracking. |
| <img src="assets/icons/tooling.svg" width="20" height="20" alt="" /> | **CLI & Formatter** | `kurumi check`, `fmt [--check]`, `build [--release]`, `run`, `version` with deterministic error codes (`K0001`–`K1110`). |

---

## Installation & Quick Start

**Prerequisites:** GNU/Linux `x86-64` (`glibc`, `/proc/self/fd`), Rust and Cargo (Edition 2024, tested with `1.100.1`), `/usr/bin/cc`, and a system linker.

Build and install from source:

```console
$ git clone https://github.com/kurumilang/kurumi.git
$ cd kurumi
$ cargo fetch --locked
$ cargo install --path crates/cli --locked --root "$PWD/target/local"
$ export PATH="$PWD/target/local/bin:$PATH"
$ kurumi version
kurumi 0.1.0-alpha.1 (native Linux x86-64)
```

Check, format, compile, and run `hello.krm`:

```console
$ kurumi check hello.krm
hello.krm: OK (syntax and semantics)
$ kurumi fmt --check hello.krm
$ kurumi build --release hello.krm
Built hello
$ ./hello
Hello, Kurumi!
```

### CLI Commands

| Command | Behavior |
|---|---|
| `kurumi version` | Print compiler version and native target. |
| `kurumi repl` | Evaluate expressions and keep validated declarations between inputs. |
| `kurumi mcp` | Start the [read-only source tools](docs/AI.md) over stdio. |
| `kurumi lsp` | Start the language server over standard input and output. |
| `kurumi check FILE.krm` | Validate syntax, modules, and types without generating code. |
| `kurumi fmt [--check] FILE.krm` | Format a single `.krm` file in place (or exit `1` if changes are needed). |
| `kurumi build [--release] FILE.krm` | Compile to a sibling native executable (never overwrites an existing file). |
| `kurumi run FILE.krm` | Build and execute a temporary debug binary, forwarding its exit status. |

**Exit codes:** `0` success · `1` source, type, limit, or format error · `2` usage, I/O, or linker error · `3` internal compiler error · `70` runtime failure · `71` fatal runtime invariant violation.

---

## Compiler Architecture & Runtime

The compiler is implemented across four crates (`cli`, `compiler`, `native`, `runtime`) and uses **Cranelift** as its native `x86-64` code generation backend. User code lowers directly from checked MIR to relocatable ELF objects without C transpilation, then links with the embedded `libkurumi.a` runtime archive.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/compilation-pipeline.svg" />
    <source media="(prefers-color-scheme: light)" srcset="assets/compilation-pipeline-light.svg" />
    <img src="assets/compilation-pipeline.svg" alt="Kurumi ahead-of-time compilation pipeline" width="100%" />
  </picture>
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/architecture.svg" />
    <source media="(prefers-color-scheme: light)" srcset="assets/architecture-light.svg" />
    <img src="assets/architecture.svg" alt="Kurumi four-crate compiler and runtime architecture" width="100%" />
  </picture>
</p>

- **Shadow-stack GC:** Managed heap values live in a 64 MiB single-owner tracing heap; root slot initialization and clearing are statically planned and re-verified before codegen.
- **Hardened binaries:** Output executables are `ET_DYN` PIE binaries with full `RELRO`, `BIND_NOW`, non-executable `GNU_STACK`, and inline 4 KiB stack probes.
- **Technical reference:** See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) and [docs/RUNTIME.md](docs/RUNTIME.md).

---

## Current development version

The source tree includes loops, floating-point arithmetic, generic functions and types, closures, collections and native async tasks. Explore the [runnable examples](examples/essentials), [async runtime](docs/essentials/ASYNC-DESIGN.md) and [known limitations](docs/essentials/KNOWN-LIMITATIONS.md).

The [package manager](docs/PACKAGES.md) resolves path dependencies, pinned Git commits and local registry versions. Builds verify the lockfile offline. The [Discord SDK](packages/discord/README.md) includes an offline [moderation and ticket bot](packages/discord/examples/guild_bot). The HTTP, Discord and SQLite packages use native bridges. Building the SQLite bridge requires the system SQLite development library.

---

See [Standard modules](docs/STANDARD-MODULES.md) for collections, Unicode text, CSV, regular expressions, digests, file operations and process deadlines.

### Interactive development

Start `kurumi repl` and enter each line below. The last expression prints `42`.

```text
:def fn twice(x: int) -> int {
    return x * 2
}
twice(21)
```

Use `:run` for statements, `:cancel` to discard an unfinished block, `:reset` to clear declarations and `:quit` to exit. Each evaluation compiles and runs a fresh native program. Statements run once. Local variables and open connections expire when that program exits. Input and the generated program must each fit within 4 MiB.

Configure your editor to run `kurumi lsp` over stdio with full document synchronization. It reports syntax and type errors, formats documents and lists declarations and methods. Positions use UTF-16. File URLs resolve imports relative to the source file using the CLI project resolver. Open sibling buffers take precedence over disk when checking an entry. Edit the entry to refresh its diagnostics after changing an import. Documents over 4 MiB resume analysis on the next full update within the limit.

Hover and definition requests use compiler bindings. References cover the current document. Workspace symbol search covers open documents. Rename is limited to local variables and parameters in checked code. Edits are versioned and rechecked for changes to name resolution. Completion includes visible locals, declarations and import suggestions from the bundled SDK index. Signature help covers direct calls to functions in the same file. Semantic tokens identify functions, parameters, variables and types.


### Local databases and WebSockets

See the [data package](packages/data/README.md) for PostgreSQL, Redis and MongoDB. For WebSockets, build `cargo build -p kurumi-http-bridge`, add the local `packages/http` package and import `http.websocket.WebSocketClient`. Pass the shared library path to `WebSocketClient.open`, then call `connect(url, timeout_ms)`. The client accepts `ws://` and `wss://` URLs. TLS uses the bundled WebPKI roots.

Use `send_text` and `receive_text` for UTF-8 messages up to 1 MiB. Each operation has a deadline of 1 to 120000 ms. You can retry a timed-out receive. A failed write, peer closure or invalid incoming message retires the socket. Close each remaining socket before closing the client. The bridge permits 64 concurrent connections, including pending handshakes.

## Kurumi Essentials Roadmap

The original roadmap groups the work into seven areas. Some milestones are partially implemented. See the [API changes](docs/essentials/API-CHANGES.md) for details.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/roadmap.svg" />
    <source media="(prefers-color-scheme: light)" srcset="assets/roadmap-light.svg" />
    <img src="assets/roadmap.svg" alt="Kurumi Essentials 48-item roadmap across 7 categories" width="100%" />
  </picture>
</p>

| Category | Items | Scope |
|---|---:|---|
| **1. CLI, Diagnostics & Grammar** *(Essentials)* | 6 | `--version`/`-V`, `-o`/`--replace`, consistent paths, `file:line:col` runtime errors, `else if`, trailing commas |
| **2. Output & Checked Conversions** *(Essentials)* | 5 | `str(n)`, `print(n)`, `write`/`flush`, checked `int(s) -> Result`, compile-time `format()` |
| **3. Iteration, Stack Safety & Stdin** *(Essentials)* | 7 | Controlled stack exhaustion, `while`, `break`/`continue`, `range`, `for`, `input()`, CLI `args()` |
| **4. Decimal Numbers & Math** *(Essentials)* | 4 | IEEE 754 `f64`, checked float conversions & display, `abs`/`round`, `std.math` |
| **5. Data Structures & Algorithms** *(Essentials)* | 12 | `Tuple`, `Array`, `List<T>`, `Map<K, V>`, `Set<T>`, `len`, `sum`, `min`/`max`, `sort`, `trim`/`contains`, `split`/`join`, `replace` |
| **6. Paths, Files & Standard Library** *(Essentials)* | 5 | Reserved `std.*` namespace, UTF-8 paths, `std.fs` read/write, `std.text`, `std.json`, `std.time` |
| **7. Beyond Essentials (L1–L9 / Phases 6–9)** *(In progress)* | 9 | Tagged `enum`s, generics, iterators, closures, methods/interfaces, `async`/`await` & networking, safe C FFI, `kurumi.toml`/LSP/DAP, ecosystem packages & macOS/Windows |

---

## Community & Contributing

Kurumi is developed in the open. Whether you want to try writing your first `.krm` program, report a confusing error message, improve documentation, or work on the compiler and runtime, you are welcome to join in.

- **Report issues or ideas:** Open a [Bug Report](https://github.com/kurumilang/kurumi/issues/new?template=bug_report.yml) or [Feature Request](https://github.com/kurumilang/kurumi/issues/new?template=feature_request.yml).
- **Contribute:** Read [CONTRIBUTING.md](CONTRIBUTING.md) for workspace setup and required checks (`cargo fmt`, `cargo clippy`, debug and release tests).
- **Documentation:** [kurumi.run/learn](https://kurumi.run/learn) · [SPEC.md](docs/SPEC.md) · [GRAMMAR.ebnf](docs/GRAMMAR.ebnf) · [TYPE-SYSTEM.md](docs/TYPE-SYSTEM.md) · [CHANGELOG.md](CHANGELOG.md)

---

## Security & License

- **Security:** Compiled executables run with the caller's OS permissions and must not be executed on untrusted inputs without external OS isolation. See [docs/SECURITY.md](docs/SECURITY.md) for compiler budgets and security reporting.
- **License:** Dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE). Third-party notices are listed in [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md) and [docs/DEPENDENCIES.md](docs/DEPENDENCIES.md).

<p align="center">
  <a href="https://kurumi.run">kurumi.run</a> &middot;
  <a href="https://github.com/kurumilang/kurumi">GitHub</a> &middot;
  <a href="https://github.com/kurumilang/kurumi/issues">Issues</a>
</p>
