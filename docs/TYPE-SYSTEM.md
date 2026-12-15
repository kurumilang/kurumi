# Static semantics and future proposals

## Core judgments

Let Γ map each name to its type and mutability. Resolve all top-level function signatures before bodies, permitting forward references and recursion. Reject duplicate functions, binding the prelude name print, repeated parameters and shadowing of any visible name. The function body inherits immutable parameters. Each block extends its parent environment only until its closing brace. Sibling branches have independent scopes.

- If Γ proves e has T, a binding initialized by e adds its name with T after the initializer. Type equality compares canonical types after alias expansion (`int` and `i64` denote the same canonical signed 64-bit integer type). An explicit annotation must equal T after alias expansion. Only `var` permits reassignment. Require identical canonical types on `=`. Restrict compound assignment `+=` in Alpha to mutable (`var`) integer (`int`/`i64`) variables with an integer operand (KRM-004, Phase 2 gate). All locals are initialized.
- `int` aliases signed `i64` on every target. The Phase 1 frontend preserves integer literals losslessly without range checking; Phase 2 validates numeric ranges using bounded decimal accumulation on the preserved literal text (KRM-003). Allow magnitude `2^63` (`9223372036854775808`) as the operand of a single unary minus regardless of redundant grouping parentheses (so `-9223372036854775808`, `-(9223372036854775808)` and `-((9223372036854775808))` all denote `i64::MIN`). Bare or parenthesized `2^63` without an enclosing unary minus and magnitudes above `2^63` fail Phase 2 static checking. Negating `i64::MIN` (for example `-(-9223372036854775808)` or `--9223372036854775808`) is checked arithmetic overflow. Phase 2 accepts the typed expression. Both native profiles check the outer negation at runtime. This also applies when grouping separates the two minus signs. No implicit conversions or truthiness.
- The owner approved `str + str → str` in Phase 4C. Evaluate left to right and concatenate the UTF-8 bytes exactly, including NUL. No implicit conversions. The integer-only rule for `+=` is unchanged.
- Unary minus and numeric binary arithmetic require `int` and produce `int`. Checked arithmetic semantics are backend-independent (KRM-016, Phase 3 gate): check overflow in both debug and release profiles, including negating `MIN` and `+=`. Division truncates toward zero; remainder has the dividend's sign when nonzero. Both division and remainder must check for zero divisor and `MIN` with divisor `−1` before executing trapping target instructions, producing identical observable failure in debug and release builds. Constant folding must preserve failure timing, including skipped branches.
- Ordering requires two integers. Equality and inequality accept matching `int`, `bool` or `str` operands. All comparisons yield `bool`. Strings are immutable UTF-8 values with byte equality and no indexing. Logical operators and conditions require `bool`. Unit has no comparison.
- For a signature (T₁,…,Tₙ) → R, require exactly n positional arguments of those canonical types. The call has type R. Call statements require `unit`. Arguments and results pass by value. Copies of `str` may share immutable backing storage without observable identity. Recursion is statically permitted; native stack exhaustion is an unrecoverable runtime fault governed by Phase 3 stack-guard and probing controls (KRM-008; see [runtime design](RUNTIME.md) and [security](SECURITY.md)).
- Every return must match the declared result. A sequence definitely returns if it reaches a definitely returning statement. Return always qualifies. An if qualifies only with two definitely returning branches. Reject subsequent unreachable statements and non-unit bodies that may fall through. No constant-condition reasoning.

## Beyond the core

The following are design constraints for later specifications. Reject unsupported syntax until its extension is approved.

| Area | Candidate rule and remaining question |
|---|---|
| Numbers | Explicit checked narrowing. Decide failure type, mixed widths and literals. Evaluate IEEE binary32/64 with ordered comparisons, NaN unequal to itself and signed zeros equal. Decide NaN payloads, rounding and contraction before folding. |
| Text | char represents a Unicode scalar. Decide scalar versus grapheme APIs and identifier normalization. |
| Data | Prefer value structs with immutable fields by default. Decide field writes through aliases, collection sharing, cycles and identity before mutable aggregates. |
| Optional and fallible values | T? expands to Option<T>. No implicit null. For Result<T,E>, postfix ? unwraps Ok or returns Err with exactly E from the enclosing function after cleanup. Decide Option propagation, nested optionals and await precedence. |
| Patterns | First matching arm wins. Require exhaustive coverage of closed variants. Guards alone cannot prove coverage. Decide open enums and binding modes. |
| Modules | Start with a single file scope. Later resolve explicit imports under a package root, private by default. Decide public syntax, cycles and re-exports. |
| Generics and traits | Represent future built-in parametric types (`Option<T>`, `Result<T, E>`) internally as canonical type constructors applied to type arguments, comparing them structurally by constructor identity and canonicalized argument types without implementing general user-defined generic inference in Alpha (KRM-005, Phase 2+ gate). Later user-defined generics require explicit bounds and a unique applicable implementation. Decide coherence across packages, specialization and code sharing before stable. |
| Closures | Prefer captured immutable values by copy. Decide capture of mutable cells, escape restrictions and cross-thread transfer. |
| Resources | Require scoped ownership and explicit close. Decide syntax, moves and how simultaneous cleanup errors are represented. |

Async lifetime rules are in [runtime design](RUNTIME.md). Loops, ranges, interpolation and named arguments still need separate grammar and evaluation rules.
