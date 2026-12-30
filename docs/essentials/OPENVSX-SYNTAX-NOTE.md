# Open VSX Extension — Syntax & Grammar Integration Note (Post-Alpha)

> For future editor extension updates after the corresponding language features ship. Do **not** publish against `0.1.0-alpha.1`.

## New Keywords
- Control flow: `while`, `loop`, `for`, `in`, `break`, `continue`

## New Built-in Type Names
- Primitive float: `f64`, `float`
- Generic collection: `List<T>`
- Built-in error records: `IoError`, `ParseError`

## New Literals & Operators
- Interpolated strings: `f"..."` with `{expr}` interpolation spans and `{{` / `}}` escaped braces.
- Floating-point literals: decimal (`3.14`) and scientific notation (`1.5e-3`, `2E+6`).
- Range operators: `..` (half-open), `..=` (inclusive).
- Compound assignment operators: `-=`, `*=`, `/=` (alongside `+=`).
- Indexing & tuple syntax: `[a, b, c]`, `xs[i]`, `(T0, T1)`, `(x,)`, `t.0`, `let (a, b) = ...`, `var (x, y) = ...`.

## New Prelude Functions
- `write`, `flush`, `read_line`, `input`, `str`, `int`, `float`, `to_int`, `to_float`, `format`, `expect`, `unwrap_or`

## New Virtual `std.*` Modules
- `std.math`, `std.env`, `std.path`, `std.fs`, `std.time`, `std.rand`, `std.process`
