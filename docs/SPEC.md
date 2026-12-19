# Alpha core

The implementation covers Phase 5.5D. The [grammar](GRAMMAR.ebnf) accepts incomplete programs such as an empty file for analysis. Executable validity requires [static checks](TYPE-SYSTEM.md). Extensions described there are outside this grammar.

## Source and tokens

A source file uses UTF-8 without BOM. Reject malformed bytes at the first invalid sequence. Spans count original bytes. LF and CRLF each form one logical newline. Reject isolated CR, raw NUL and unexpected characters. Ignore ASCII space, tab and line comments from // through the character before a newline or EOF. Recognize comments only outside strings.

Use longest matching punctuation. Identifiers match `[A-Za-z_][A-Za-z_0-9]*`, case-sensitive. Alphabetic keywords in the grammar are reserved as whole words. Prelude names remain identifiers, including in field labels. Additional reservations are listed under [Phase 5.5](#phase-55-syntax). Integer tokens consist of one or more ASCII decimal digits, including leading zeros, and are preserved losslessly in the frontend as their original digit slice and byte span without converting to a machine integer width; numeric range validation is deferred to Phase 2 ([static semantics](TYPE-SYSTEM.md)). A sign is a separate token. Adjacent digits and letters split at the first letter and require valid syntax thereafter.

A string begins and ends with ASCII double quotes. Inside, allow Unicode scalar values except U+0000 through U+001F, backslash and double quote. Escapes are `\"` for quote, `\\` for backslash, `\n` for LF, `\r` for CR, `\t` for tab and `\0` for an embedded NUL byte. Report unknown escapes at the backslash and unterminated strings at the opening quote. Braces are literal. No interpolation, implicit normalization or multiline strings. Binary `+` on two strings concatenates their UTF-8 bytes in operand order, preserving embedded NUL. It uses the existing additive precedence.

## Statement boundaries and multiline rules

Outside strings, the scanner emits an `NL` token for every physical logical newline (`LF` or `CRLF`) with its exact byte span, regardless of surrounding tokens or delimiter nesting. Physical newline information is never suppressed or discarded by the scanner. Line comments terminate before `NL` or `EOF`, so a trailing `NL` is still emitted. Intervening spaces, tabs and line comments do not affect syntactic newline rules.

Newline significance is defined unambiguously by the parser and [grammar](GRAMMAR.ebnf):

- **Continuation tokens:** Zero or more `NL` tokens are permitted immediately after `,`, `:`, `->`, `=`, `+=`, all binary operators (`||`, `&&`, `==`, `!=`, `<`, `<=`, `>`, `>=`, `+`, `-`, `*`, `/`, `%`) and unary prefix operators (`!`, `-`).
- **Parenthesized constructs:** Inside `( ... )` for grouping expressions, parameter lists and call argument lists, zero or more `NL` tokens are additionally permitted immediately after `(` and immediately before `)`. No trailing commas are allowed.
- **No leading-operator continuation:** An `NL` before a binary operator, `,`, `=`, `+=`, `:` or `->` is never skipped (both outside and inside parentheses). A trailing operator continues an expression; a leading operator on the next line cannot extend a complete expression.
- **Calls and return:** No `NL` is permitted between a callee identifier and its opening `(` (including inside outer parentheses), so `f` followed by `NL` and `(x)` is never parsed as a call. No `NL` is permitted between `return` and an optional return expression, so a newline immediately after `return` always ends a bare `return`.
- **Blocks and declarations:** Keep the opening `{` on the line of its header (`fn` signature, `if` condition end, or `else`), and keep `else` on the line of the preceding `}`. Inside blocks, at least one `NL` separates consecutive statements; a closing `}` ends a final statement without `NL`. Top-level functions and structs are self-delimiting. Semicolons are invalid.
- **Delimiter recovery:** Delimiter matching and recovery are coordinated by the parser without dropping physical `NL` tokens from the token stream, as specified in [compiler boundaries](ARCHITECTURE.md).

## Execution

An executable starts at exactly one parameterless fn main() with unit result. A function without a result annotation returns unit. Execute statements in source order. Evaluate operands and arguments once, left to right. Evaluate the right operand of && only for true and of || only for false. Evaluate exactly the selected if branch. Return exits the current function immediately. A bare return produces unit. Falling through a unit body returns unit.

The grammar orders operations from weakest to strongest. Repetition folds left. Prefix operators nest right. Comparisons cannot chain. Assignment is a statement. In Alpha, compound assignment `+=` is restricted to mutable (`var`) integer (`int`/`i64`) variables with an integer right-hand operand; read `x` once before evaluating `e` and store only after checked addition succeeds.

The reserved prelude binding print takes one str, writes its UTF-8 bytes followed by LF to standard output and returns unit. Flush before successful program exit. Failed output or flush is a runtime failure. No implicit formatting. Example

~~~text
fn main() {
    var n = 40
    n += 2
    if n == 42 {
        print("Kurumi")
    }
}
~~~

Expected stdout is seven bytes (Kurumi plus LF). Success exits with zero. See [runtime outcomes](RUNTIME.md).

## Phase 5.5 syntax

From 5.5A reserve `struct`, `match`, `import` and `pub`. Reserve Option, Result, Some, None, Ok and Err as non-shadowable prelude bindings even before their respective stages. These reservations are an approved source compatibility break. Diagnose previous keyword identifiers at their token and prelude rebinding at the declaration. Require explicit renaming, with no silent rewrite. Recognize `as` contextually in imports only.

- **A.** `()` is the unit expression. Declare `struct Pair { left: str, right: int, }`, construct `Pair(left: s, right: n,)` and project `p.left`. Declaration and initializer fields require commas between entries, with one optional final comma. Empty lists are allowed. Labels are exclusive to construction. Keep positional call rules unchanged. Resolve an empty argument list by the declaration. Projection binds more tightly than prefix operators.
- **B.** Type-position `T?` means `Option<T>`. Allow nested suffixes. Construct with `Some(value)` or contextually typed `None`. An exhaustive match whose arms all return can occupy an expected type position. Report K1104 where its type must be inferred independently. See [static semantics](TYPE-SYSTEM.md#phase-55-judgments). Parse type arguments only in type context, splitting `>=` into a closing angle and assignment there. A match has the form `match expr { pattern => arm, pattern => arm, }`. Require commas between arms including blocks, allow a final comma. An arm is an expression or an ordinary statement block. Patterns are None, Some(name), and from C, Ok(name) and Err(name). Use `_` instead of a payload name to discard it. No guards, wildcard arms or nested patterns.
- **C.** `Result<T, E>` supports postfix expression `?` only for Result. Apply projection and propagation left to right after a primary or call, before unary operators and all binary operators. Thus `-f()?.x` negates the projected success field. Construct a Result with `Ok(value)` or `Err(error)` in a known Result context. An expression with outermost postfix `?` may stand alone only when its success type is unit. A successful statement continues normally. Err exits the enclosing function. Other expression statements remain restricted to calls and matches. A type suffix never propagates. See [typing and control flow](TYPE-SYSTEM.md#phase-55-judgments).
- **D.** Each file defines its module by path. Leading imports use `import module.path.item [as alias]` with at least one module component. End each import with NL or EOF. The final component names a declaration. [ADR 006](adr/006-module-imports.md) defines missing-module and duplicate-import diagnostics. Optional `pub` precedes a function, struct or field. See [resolution](PHASE-5.5.md#55d--modules-and-imports). Through D the entry remains parameterless with unit result. Handle Result explicitly in main. A Result entry point and application exit 1 remain deferred.

Keep existing newline rules. Allow NL inside new lists after opening, after commas and before closing, and after `=>`. Keep match opening braces on the scrutinee line. No NL before projection or suffixes, around dots or within an import. Format using parser roles for angles, dots and suffixes, preserving comments, strings and physical newlines. In D, both fmt modes parse only the selected file without an entry, main check, type checking or import resolution. Reject lexical or syntax errors without writing. Check, build and run still require the complete valid graph.
