# Alpha core

This specification defines the entire Phase 1 parse target. The [grammar](GRAMMAR.ebnf) accepts incomplete programs such as an empty file for analysis. Executable validity requires [static checks](TYPE-SYSTEM.md). Extensions described there are outside this grammar.

## Source and tokens

A source file uses UTF-8 without BOM. Reject malformed bytes at the first invalid sequence. Spans count original bytes. LF and CRLF each form one logical newline. Reject isolated CR, raw NUL and unexpected characters. Ignore ASCII space, tab and line comments from // through the character before a newline or EOF. Recognize comments only outside strings.

Use longest matching punctuation. Identifiers match `[A-Za-z_][A-Za-z_0-9]*`, case-sensitive. Alphabetic terminals in the grammar are reserved as whole words. No other reserved words. Integer tokens consist of one or more ASCII decimal digits, including leading zeros, and are preserved losslessly in the frontend as their original digit slice and byte span without converting to a machine integer width; numeric range validation is deferred to Phase 2 ([static semantics](TYPE-SYSTEM.md)). A sign is a separate token. Adjacent digits and letters split at the first letter and require valid syntax thereafter.

A string begins and ends with ASCII double quotes. Inside, allow Unicode scalar values except U+0000 through U+001F, backslash and double quote. Escapes are `\"` for quote, `\\` for backslash, `\n` for LF, `\r` for CR, `\t` for tab and `\0` for an embedded NUL byte. Report unknown escapes at the backslash and unterminated strings at the opening quote. Braces are literal. No interpolation, implicit normalization or multiline strings. Binary `+` on two strings concatenates their UTF-8 bytes in operand order, preserving embedded NUL. It uses the existing additive precedence.

## Statement boundaries and multiline rules

Outside strings, the scanner emits an `NL` token for every physical logical newline (`LF` or `CRLF`) with its exact byte span, regardless of surrounding tokens or delimiter nesting. Physical newline information is never suppressed or discarded by the scanner. Line comments terminate before `NL` or `EOF`, so a trailing `NL` is still emitted. Intervening spaces, tabs and line comments do not affect syntactic newline rules.

Newline significance is defined unambiguously by the parser and [grammar](GRAMMAR.ebnf):

- **Continuation tokens:** Zero or more `NL` tokens are permitted immediately after `,`, `:`, `->`, `=`, `+=`, all binary operators (`||`, `&&`, `==`, `!=`, `<`, `<=`, `>`, `>=`, `+`, `-`, `*`, `/`, `%`) and unary prefix operators (`!`, `-`).
- **Parenthesized constructs:** Inside `( ... )` for grouping expressions, parameter lists and call argument lists, zero or more `NL` tokens are additionally permitted immediately after `(` and immediately before `)`. No trailing commas are allowed.
- **No leading-operator continuation:** An `NL` before a binary operator, `,`, `=`, `+=`, `:` or `->` is never skipped (both outside and inside parentheses). A trailing operator continues an expression; a leading operator on the next line cannot extend a complete expression.
- **Calls and return:** No `NL` is permitted between a callee identifier and its opening `(` (including inside outer parentheses), so `f` followed by `NL` and `(x)` is never parsed as a call. No `NL` is permitted between `return` and an optional return expression, so a newline immediately after `return` always ends a bare `return`.
- **Blocks and declarations:** Keep the opening `{` on the line of its header (`fn` signature, `if` condition end, or `else`), and keep `else` on the line of the preceding `}`. Inside blocks, at least one `NL` separates consecutive statements; a closing `}` ends a final statement without `NL`. Top-level functions are self-delimiting. Semicolons are invalid.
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
