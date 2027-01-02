# API Changes (Development)

> These APIs are **not** part of `0.1.0-alpha.1`.

## CLI
- Added `kurumi --version` and `kurumi -V` (identical output and exit codes to `kurumi version`).
- Added `kurumi help` and `kurumi help <version|check|fmt|build|run>`.
- Added TTY-only ANSI diagnostic coloring respecting `NO_COLOR` and `TERM=dumb`.

## Language Syntax

Methods and associated functions on concrete types can declare type parameters and protocol bounds. For example, `fn pair<T>(self, value: T) -> (str, T)` can return `(self.name, value)`. The compiler infers method type arguments at each call. Recursive calls reuse the declared parameter types for inference.
- Interpolated strings: `f"Hello, {name}! {a + b}"` (supports `{{`, `}}`, standard escapes, and nested string literals inside `{...}`).
- `else if` conditional chains.
- Compound integer assignments: `-=`, `*=`, `/=`.
- Loops: `while cond { ... }`, `loop { ... }`, `for i in start..end { ... }`, `for i in start..=end { ... }`.
- Loop control: `break`, `continue` (`K1011` diagnostic when used outside a loop).
- Type-keyword call syntax for conversions: `str(...)`, `int(...)`.
- Native `f64` (`float` alias) type, decimal and scientific notation literals (`1.25`, `2.5e-3`), IEEE 754 arithmetic (`+`, `-`, `*`, `/`, unary `-`, `+=`, `-=`, `*=`, `/=`) and comparisons (`==`, `!=`, `<`, `<=`, `>`, `>=`).
- Virtual standard library module `import std.math.<item>` (`abs`, `min`, `max`, `sqrt`, `pow`, `floor`, `ceil`, `round`, `sin`, `cos`, `tan`, `log`, `log10`, `exp`, `PI`, `E`).
- Structural tuples: `(T0, T1, ...)`, single-element `(x,)`, positional projection `t.0` / nested `t.0.1`, `let (a, b) = ...` / `var (x, y) = ...` destructuring (with `_` wildcards), full compatibility with structs, `Option<T>`, `Result<T, E>`, and `List<T>`.
- Growable `List<T>`: list literals `[a, b, c]`, typed empty `var xs: List<T> = []`, indexing `xs[i]` / `xs[i] = v` (checked bounds, exit `70` on negative/out-of-bounds), and `for x in xs` iteration.
- `List<T>` methods: `push(v)`, `pop() -> Option<T>`, `insert(i, v)`, `remove(i) -> T`, `clear()`, `len() -> int`, `is_empty() -> bool`, `get(i) -> Option<T>`, `contains(v) -> bool` (on `int`, `f64`, `bool`, `str`), and `List<str>.join(sep) -> str`.
- `str` UTF-8 methods: `len() -> int` (Unicode scalar count), `byte_len() -> int` (UTF-8 byte length), `is_empty() -> bool`, `contains(s) -> bool`, `starts_with(s) -> bool`, `ends_with(s) -> bool`, `trim() -> str`, `trim_start() -> str`, `trim_end() -> str` (Unicode whitespace), `to_upper() -> str`, `to_lower() -> str` (locale-independent Unicode case mapping), `split(sep) -> List<str>`, `replace(from, to) -> str`, `repeat(n: int) -> str`, `find(needle: str) -> Option<int>` (Unicode scalar index), `substring(start: int, end: int) -> str` (checked Unicode scalar range).
- Static function types & first-class function values: `fn(T1, T2) -> R` (and `fn(T1, T2)` shorthand for `-> unit`), storable in variables, parameters, return values, structs, `List<fn(...)>`, `Map<K, fn(...)>`, and generic higher-order functions, lowered to native Cranelift `func_addr` + `call_indirect`.
- Closures share captured `var` bindings with their enclosing scope and sibling closures. Captured `let` bindings remain immutable. Calling an `async fn` closure returns a task.
- A `trait` or `protocol` declares required methods. For `fn describe<T: Named + Rated>(item: T) -> str`, the compiler checks every required receiver, parameter and return type against the concrete type’s methods at specialization time. Dispatch is static.
- Generic calls infer type arguments from the expected result and arguments, including nested structs and enums. Specialized functions can destructure tuples and interpolate concrete values.
- A literal such as `[1, 2]` has type `Array<int, 2>` in a fixed-array context. The compiler checks length and element types. Arrays share storage on assignment and support indexing, checked `get`, iteration and indexed mutation through `var`. Their length cannot change.
- Virtual standard library modules (opt-in via `import std.<module>.<item>`, keeping global prelude minimal):
  - `std.env`: `args() -> List<str>`, `get(name: str) -> Option<str>`, `set(name, val) -> Result<unit, IoError>`, `remove(name) -> Result<unit, IoError>`, `current_dir() -> Result<str, IoError>`, `home_dir() -> Option<str>`, `exit(code: int) -> unit`.
  - `std.path`: `join(a, b) -> str`, `file_name(p) -> Option<str>`, `file_stem(p) -> Option<str>` (removes the last suffix and preserves leading dots), `parent(p) -> Option<str>`, `extension(p) -> Option<str>`, `is_absolute(p) -> bool`, `normalize(p) -> str` (lexical), `canonicalize(p) -> Result<str, IoError>` (filesystem `realpath`).
  - `std.fs`: `read_text(p) -> Result<str, IoError>`, `write_text(p, s) -> Result<unit, IoError>`, `append_text(p, s) -> Result<unit, IoError>`, `exists(p) -> bool`, `is_file(p) -> bool`, `is_dir(p) -> bool`, `list_dir(p) -> Result<List<str>, IoError>`, `create_dir(p) -> Result<unit, IoError>`, `create_dir_all(p) -> Result<unit, IoError>` (creates missing parents and accepts existing directories), `remove_dir(p) -> Result<unit, IoError>` (empty directories only), `remove_file(p) -> Result<unit, IoError>`, `rename(from, to) -> Result<unit, IoError>`, `copy(from, to) -> Result<unit, IoError>`.
  - `std.time`: `sleep_ms(ms: int) -> unit`, `now_unix() -> int`, `now_ms() -> int`, `monotonic_ms() -> int`, `monotonic_ns() -> int`, `format_utc(secs: int) -> str`.
  - `std.rand`: `next_int() -> int`, `int_range(min, max) -> int`, `float01() -> f64`, `seed(s: int) -> unit`, `seeded_int_range(min, max) -> int`.
  - `std.process`: `run(program, args) -> Result<int, IoError>`, `output(program, args) -> Result<(int, str), IoError>`, `output_full(program, args) -> Result<(int, str, str), IoError>` (`poll()`-based simultaneous stdout+stderr capture, argv-based `fork`+`execvp`, zero shell invocation).
  - `std.crypto.random`: `bytes_hex(n: int) -> Result<str, IoError>`, `int_range(min: int, max: int) -> Result<int, IoError>` (Linux `getrandom(2)`, zero weak fallback).
  - `std.bridge`: `open(path: str) -> Result<int, IoError>`, `close(lib: int) -> Result<unit, IoError>`, `call_int`, `call_float`, `call_bool`, `call_str`, `call_bytes_hex` (versioned `kr_bridge_v1` C-ABI dynamic bridge with `pthread_mutex_t` table lock and active-handle unload guard).
  - `std.json`: `is_valid(text: str) -> bool`, `escape(text: str) -> str`, `minify(text: str) -> Result<str, IoError>`, `get_str(doc: str, key: str) -> Result<str, IoError>`, `get_int(doc: str, key: str) -> Result<int, IoError>`, `get_bool(doc: str, key: str) -> Result<bool, IoError>` (RFC 8259 parser with 4 MiB input cap, max nesting depth 64, UTF-16 surrogate pair decoding).

## Prelude Functions & Types
| Symbol | Signature | Behavior |
|---|---|---|
| `print` | `(str \| int \| f64 \| bool) -> unit` | Prints value + `\n` and flushes `stdout`; exit `70` on failure |
| `write` | `(str \| int \| f64 \| bool) -> Result<unit, IoError>` | Writes value without `\n` |
| `flush` | `() -> Result<unit, IoError>` | Flushes `stdout` |
| `read_line` | `() -> Result<Option<str>, IoError>` | Reads one UTF-8 line (max 1 MiB, strips `\n`/`\r\n`); `Ok(None)` on EOF |
| `input` | `([prompt: str]) -> str` | Writes/flushes optional prompt, reads line; exit `70` on EOF or I/O error |
| `str` | `(str \| int \| f64 \| bool) -> str` | Allocates GC-managed UTF-8 text representation (locale-independent for `f64`) |
| `int` | `(str \| f64) -> Result<int, ParseError>` | Checked decimal parse or checked `f64 -> i64` truncation toward zero (rejects NaN, inf, `< -2^63`, `>= 2^63`) |
| `to_int` | `(str \| f64) -> int` | Ergonomic checked conversion; exit `70` on error |
| `float` | `(int \| f64) -> f64` / `(str) -> Result<f64, ParseError>` | Explicit integer-to-float rounding or strict ASCII locale-independent float parse |
| `to_float` | `(str) -> f64` | Ergonomic checked float parse; exit `70` on error |
| `format` | `(literal: str, ...) -> str` | Compile-time checked `{}` formatting (`str`, `int`, `f64`, `bool`) |
| `expect` | `(Option<T> \| Result<T, E>, str) -> T` | Returns inner value or exits `70` with message (eager: both arguments evaluated left-to-right) |
| `unwrap_or` | `(Option<T> \| Result<T, E>, T) -> T` | Returns inner value or fallback default (eager: both arguments evaluated left-to-right before branching) |
| `IoError` | `struct { code: int, message: str }` | Built-in I/O error record (`code`: 1=write, 2=flush, 3=read, 4=UTF-8, 5=too long) |
| `ParseError` | `struct { code: int, position: int, message: str }` | Built-in parse/conversion error record (`code`: 1=empty, 2=char/NaN, 3=overflow/inf/range) |

## Linker & Dependency Impact
- `crates/cli/src/build.rs` passes `-lm -ldl` to `/usr/bin/cc` for POSIX/glibc `libm` and `dlopen`/`dlsym`/`dlclose`.
- `crates/discord-bridge` (optional external `cdylib` crate, not linked into `kurumi` compiler or core runtime): `tokio 1.55` (MIT), `twilight-gateway 0.18` / `twilight-http 0.18` / `twilight-model 0.18` (ISC), `rustls 0.23` + `ring` + `webpki-roots` (Apache-2.0 / MIT / ISC), `serde_json 1` (MIT OR Apache-2.0). All locked in `Cargo.lock`.

## Alpha Compatibility & Migration Impact
- **Prelude name reservations:** User declarations or parameters named `write`, `flush`, `read_line`, `input`, `format`, `to_int`, `expect`, `unwrap_or`, `IoError`, or `ParseError` now fail with `K1002` / `K1100`.
- **New keywords:** `while`, `loop`, `for`, `in`, `break`, `continue` are now reserved keywords.
- **`print(int)` / `print(bool)`:** Previously rejected with `K1001`; now accepted.
- Existing Alpha programs not using those names continue to compile and run identically.

## Match guards

An arm can test a boolean expression after binding its payload. Kurumi evaluates the input once and checks arms in source order. If the guard is false, evaluation continues with the next candidate. Only unguarded arms count toward exhaustiveness.

```kurumi
fn label(value: Option<int>) -> str {
    return match value {
        Some(n) if n < 0 => "negative",
        Some(n) => "nonnegative",
        None => "missing",
    }
}
```

Guards also work with `Result`, enum payloads and enum wildcards. Bindings are local to the arm and its guard.

## Type aliases

Declare `type Name = ExistingType` at module scope. A concrete generic application such as `type Labels = List<str>` is valid. A public alias can be imported with the usual visibility rules. Aliases preserve the original type identity and layout. `std.duration.Milliseconds` is an alias of `int`, so `Duration.from_millis` still validates that the argument is nonnegative.
