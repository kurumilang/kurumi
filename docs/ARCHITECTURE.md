# Compiler boundaries

Phase 1 implements the frontend of the [approved pipeline](adr/001-foundation.md). The project uses a virtual Cargo workspace, explicit resolver 3, Rust 2024, a compiler library and a thin kurumi binary. Share Cargo.lock and build profiles. Add a backend crate when its dependencies become necessary and a separately linkable runtime when generated programs call it.

## Frontend

1. Own immutable source snapshots with file identity, original bytes and line-start offsets. Validate UTF-8 before slicing. Represent spans as file ID and half-open byte range, with EOF at length. Compute one-based CLI line and scalar column lazily. For invalid UTF-8 label a byte offset. Escape control sequences in excerpts and map carets to rendered text. Keep tab expansion consistent. Terminal cell widths remain a presentation issue.
2. Tokenize with spans. Emit every physical logical newline (`NL`) unconditionally (KRM-001) and preserve comments and horizontal whitespace through source gaps for later formatting. Preserve integer literals losslessly as original digit slices and spans (KRM-003) and retain grouping parenthesis nodes in the AST. Parse declarations and blocks by predictive descent, expressions by precedence. Resolve identifier statement prefixes by the following token on the same line (no intervening `NL` before `(`, `=` or `+=`). Iterate top-level functions and statement lists. Enforce all frontend resource, depth and recovery budgets defined in [security](SECURITY.md) (KRM-017), including binary-chain AST spine depth and `O(1)`-stack non-recursive AST destruction (iterative drop or arena storage). Use explicit error nodes to suppress cascades.
3. Return a partial AST and structured diagnostics via parser-coordinated delimiter recovery (KRM-002). The scanner never tracks delimiter depth or drops `NL` tokens; the parser owns an explicit delimiter context (`Paren`, `CallArgs`, `Params`, `Block`) without mutating physical newlines in the token stream:
   - Inside `Paren`, `CallArgs` or `Params`: stop recovery without consuming at `}`, `fn`, `EOF`, or a new-line statement boundary (`NL` followed by `let`, `var`, `if`, `return`, `fn`, `}`, or an `identifier` followed by `=`/`+=`). Consume `)` only if reached before those boundaries. Emit `K0102` anchored at the opening `(` with a related label at the stop point.
   - Inside a statement: stop at `NL` (consuming trailing `NL`s), `}` (unconsumed), `fn` (unconsumed) or `EOF`.
   - Inside `Block`: on an unclosed `{`, stop without consuming at top-level `fn` or `EOF` and emit `K0102` anchored at the opening `{`.
   - At file level: consume unexpected tokens (including stray `)` or `}`) with one `K0101` per invalid run until the next `fn` or `EOF`.
   Every recovery step must either consume input or return control to an enclosing caller responsible for that boundary, within the recovery skip and event budgets in [security](SECURITY.md). At `EOF` terminate. Never lower erroneous trees.
4. Diagnostics carry a stable code, severity, primary span, related labels and optional reliable help. Reserve K0001 for invalid encoding, K0002 for invalid token, K0003 for malformed string, K0101 for unexpected token, K0102 for missing delimiter, K0199 for exhausted frontend budget and K1001 for type mismatch. Never recycle codes. Sort retained non-limit diagnostics by normalized source path, byte offset, code and emission ordinal, and emit any terminal `K0199` budget or diagnostic-cap report last ([security](SECURITY.md)). Keep I/O errors outside source diagnostics.

## Semantic and native stages

Collect symbols, resolve lexical scopes and check types against the [type rules](TYPE-SYSTEM.md). A single file is the initial module. Start with AST IDs and semantic tables. The library exposes `parse` for syntax alone. `check` adds semantic analysis only when parsing has no diagnostics. Declaration IDs are AST node IDs within the snapshot. The first pass records function results and parameter types. The second checks bodies with a single ordered map of visible names and removes successful local insertions on block exit. A separate symbol denotes the prelude function. Consult semantic tables for lowering only after a successful check.

| Code | Meaning |
|---|---|
| K1001 | Type mismatch at the incompatible operand or value |
| K1002 | Duplicate, shadowing or reserved binding |
| K1003 | Undefined name |
| K1004 | Function used as a variable or variable called as a function |
| K1005 | Assignment to an immutable binding |
| K1006 | Incorrect argument count |
| K1007 | Out-of-range integer literal |
| K1008 | Missing or invalid entry point |
| K1009 | Non-unit function may fall through |
| K1010 | Unreachable statement |
| K1011 | Unit comparison |

Introduce typed HIR and additional workspace crates only when justified by concrete engineering requirements such as desugaring, backend dependency isolation or runtime linkage separation (KRM-018). Preserve origin spans. Avoid a parallel tree with identical structure.

Lower checked functions to backend-independent MIR basic blocks with typed temporaries, explicit evaluation order, branches, calls, checked arithmetic (`+`, `-`, `*`, unary `-`, `+=`), explicit zero-divisor and `MIN / -1` / `MIN % -1` guards (KRM-016), failure edges and returns. Compute reachability, cleanup edges and live references here. Explicitly classify collecting calls (any call that allocates, polls, enters runtime/FFI or transitively reaches a collecting call; non-collecting leaf exemptions require a transitive proof) and run MIR root-liveness verification before emission (KRM-006, Phase 3–4 gate). Verify block targets, operand types, definite initialization and root coverage before emission. Keep target layout, alignments and calling conventions in a target description shared by lowering and runtime.

Translate blocks to Cranelift IR using block parameters at joins. Declare symbols before defining bodies. Verify IR and report backend rejection of valid MIR as an internal failure. Start with fixed baseline x86-64 Linux GNU settings, PIC, System V calls, stack probing for large frames (KRM-008) and a C main entry wrapper. Materialize all checked-arithmetic and division/remainder failure checks before potentially trapping instructions so debug and release builds observe identical behavior (KRM-016). Use deterministic symbol IDs and order. Keep a span-to-instruction map for runtime locations. Full DWARF and debugger support need separate validation.

Finish the object module and emit relocatable ELF bytes. Invoke a trusted cc driver with separate arguments, PIE linking and private temporary paths. Include the matching runtime archive when needed, followed by its declared system libraries. Let the driver select startup objects and libc. Preserve linker status and sanitized diagnostics. Publish the executable only after success, without overwriting inputs. Validate on a clean host as described in [testing](TESTING.md).

## Later reuse

The formatter consumes tokens and source gaps. The linter consumes checked facts. LSP requests operate on versioned snapshots, cancel stale work and convert byte spans to negotiated position units, default UTF-16. Package resolution supplies a frozen graph to the compiler. Keep registry I/O out of parsing and compilation.

Start with clean builds. Before caching, compare identical builds under different paths with deterministic ordering, remapped paths and pinned tools, flags, runtime and linker inputs. Key a future parse cache by source content, edition and parser version. Type results additionally depend on imported interface hashes. Object keys also include transitive instantiated bodies, target, profile, compiler, backend and ABI. Invalidate conservatively and compare clean versus incremental diagnostics and artifacts. Never persist process-local IDs as stable identities.
