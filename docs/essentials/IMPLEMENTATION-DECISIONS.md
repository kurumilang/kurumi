# Implementation Decisions

## 1. Two-Level Ergonomic + Explicit API Model
- **Decision:** Keep explicit fallible APIs (`read_line() -> Result<Option<str>, IoError>`, `int(str) -> Result<int, ParseError>`, `write(...) -> Result<unit, IoError>`, `flush() -> Result<unit, IoError>`) alongside ergonomic daily APIs (`input([prompt]) -> str`, `to_int(str) -> int`, `expect(v, msg) -> T`, `unwrap_or(v, default) -> T`).
- **Rationale:** Simple scripts avoid nested `match` boilerplate without introducing silent coercion (never returns `0` or `""` on failure) or a new exception mechanism. Ergonomic failures route through the existing controlled runtime error path (exit `70`).

## 2. Built-in Prelude Structs (`IoError`, `ParseError`)
- **Decision:** Represent `IoError` and `ParseError` as lazily instantiated `LayoutKind::Struct` entries tagged with `builtin_name: Option<&'static str>`.
- **Rationale:** Zero special-casing in `layout.rs`, `placement.rs`, `Result` ABI, `?` propagation, field projection (`e.code`, `e.message`, `e.position`), or GC root tracing. Existing tests asserting `MAX_LAYOUTS` or user struct indices remain unaffected when prelude errors are unused.

## 3. Compile-Time `format()` and `f"..."` Interpolation
- **Decision:** Parse `format("...", ...)` templates at compile time and sub-lex/sub-parse `{expr}` inside `f"..."` using exact source byte offsets. Lower both in MIR to left-to-right expression evaluation, `Op::ToStr`, and overflow-checked `Op::Binary(Kind::Plus, ...)`.
- **Rationale:** Eliminates native `printf` format-string vulnerabilities, guarantees exact line/column diagnostics inside `{expr}`, enforces once-only left-to-right evaluation, and reuses verified GC root tracking.

## 4. Native Loops & Fixed-Point CFG Analysis
- **Decision:** Upgrade `Function::validate` (definite initialization + unique tag guards) and `Function::root_plan` (backward root liveness + successor entry clears + forward verification) from single-pass DAG algorithms to iterative fixed-point algorithms. Keep block `0` (entry) non-reentrant.
- **Rationale:** Real native control flow without recursion emulation. Dead managed roots are cleared on every back-edge and loop exit, and independently re-verified forward before Cranelift codegen.

## 5. Overflow-Safe Inclusive Ranges (`start..=end`)
- **Decision:** In `for i in start..=end`, check `cur == limit` in the latch block before incrementing `cur += 1`.
- **Rationale:** Prevents signed overflow when `end == i64::MAX` while preserving checked arithmetic everywhere else.

## 6. Diagnostic Paths & Terminal Color
- **Decision:** Add `Analysis::render_with` so CLI renders consistent display paths (`sub/main.krm:line:col`, `sub/lib.krm:line:col`) regardless of whether imports exist, while preserving normalized module graph keys internally. Apply ANSI colors in the CLI only when `stderr.is_terminal()`, `NO_COLOR` is unset/empty, and `TERM != "dumb"`.
