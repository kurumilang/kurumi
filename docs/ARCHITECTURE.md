# Compiler boundaries

Phase 1 implements the frontend of the [approved pipeline](adr/001-foundation.md). The project uses a virtual Cargo workspace, explicit resolver 3, Rust 2024, a compiler library and a thin kurumi binary. Share Cargo.lock and build profiles. The native backend owns Cranelift dependencies. The [runtime](RUNTIME.md) builds separately without registry dependencies.

## Frontend

1. Own immutable source snapshots with file identity, original bytes and line-start offsets. Validate UTF-8 before slicing. Encode file identity in disjoint half-open source intervals with a distinct EOF offset for every file. Analysis::source_span recovers the relative path and original byte range. Compute one-based CLI line and scalar column lazily. For invalid UTF-8 label a byte offset. Escape control sequences in excerpts and map carets to rendered text. Keep tab expansion consistent. Terminal cell widths remain a presentation issue.
2. Tokenize with spans. Emit every physical logical newline (`NL`) unconditionally (KRM-001) and preserve comments and horizontal whitespace through source gaps for later formatting. Preserve integer literals losslessly as original digit slices and spans (KRM-003) and retain grouping parenthesis nodes in the AST. Parse declarations and blocks by predictive descent, expressions by precedence. Resolve identifier statement prefixes by the following token on the same line (no intervening `NL` before `(`, `=` or `+=`). Iterate top-level functions and statement lists. Enforce all frontend resource, depth and recovery budgets defined in [security](SECURITY.md) (KRM-017), including binary-chain AST spine depth and `O(1)`-stack non-recursive AST destruction (iterative drop or arena storage). Use explicit error nodes to suppress cascades.
3. Return a partial AST and structured diagnostics via parser-coordinated delimiter recovery (KRM-002). The scanner never tracks delimiter depth or drops `NL` tokens; the parser owns an explicit delimiter context (`Paren`, `CallArgs`, `Params`, `Block`) without mutating physical newlines in the token stream:
   - Inside `Paren`, `CallArgs` or `Params`: stop recovery without consuming at `}`, `fn`, `EOF`, or a new-line statement boundary (`NL` followed by `let`, `var`, `if`, `return`, `fn`, `}`, or an `identifier` followed by `=`/`+=`). Consume `)` only if reached before those boundaries. Emit `K0102` anchored at the opening `(` with a related label at the stop point.
   - Inside a statement: stop at `NL` (consuming trailing `NL`s), `}` (unconsumed), `fn` (unconsumed) or `EOF`.
   - Inside `Block`: on an unclosed `{`, stop without consuming at top-level `fn` or `EOF` and emit `K0102` anchored at the opening `{`.
   - At file level: consume unexpected tokens (including stray `)` or `}`) with one `K0101` per invalid run until the next `pub`, `fn`, `struct` or `EOF`.
   Every recovery step must either consume input or return control to an enclosing caller responsible for that boundary, within the recovery skip and event budgets in [security](SECURITY.md). At `EOF` terminate. Never lower erroneous trees.
4. Diagnostics carry a stable code, severity, primary span, related labels and optional reliable help. Reserve K0001 for invalid encoding, K0002 for invalid token, K0003 for malformed string, K0101 for unexpected token, K0102 for missing delimiter, K0199 for exhausted frontend budget and K1001 for type mismatch. Never recycle codes. Sort retained non-limit diagnostics by normalized source path, byte offset, code and emission ordinal, and emit any terminal `K0199` budget or diagnostic-cap report last ([security](SECURITY.md)). Keep I/O errors outside source diagnostics.

## Semantic and native stages

Collect symbols, resolve lexical scopes and check types against the [type rules](TYPE-SYSTEM.md). The CLI supplies bounded byte snapshots to `check_project`. Scan and parse each file separately into one AST arena, releasing its tokens after discovery. Freeze the graph, rank modules by normalized path, reject cycles, collect declarations and bind imports to original IDs before checking signatures. The library exposes `parse` for syntax alone. `check` adds semantic analysis only when parsing has no diagnostics. Declaration IDs are AST node IDs within this compilation. The first pass records function results and parameter types. The second checks bodies with an ordered map of visible names per module and removes successful local insertions on block exit. A separate symbol denotes the prelude function. Consult semantic tables for lowering only after a successful check.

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
| K1011 | Unit or aggregate comparison |
| K1100 | Reserved identifier |
| K1101 | Recursive aggregate |
| K1102 | Invalid field or initializer |
| K1103 | Invalid constructor application or arity |
| K1104 | Missing expected type for construction or a fully returning match |
| K1105 | Invalid, missing or repeated variant pattern |
| K1106 | Invalid Result propagation or incompatible error type |
| K1110 | Explicit ABI argument word limit |

Structs also synchronize recovery at the next top-level declaration. The semantic pass assigns nominal IDs before resolving field types. The [layout pass](../crates/compiler/src/layout.rs) caches direct offsets and depth per ID. MIR evaluates fields in source order and assembles in declaration order. Replacement consumes both the old and incoming values. [Placement](../crates/native/src/placement.rs) checks every occupied word against the traced prefix and adjacent allocations before creating any native function. The emitter uses that immutable plan.

Introduce typed HIR and additional workspace crates only when justified by concrete engineering requirements such as desugaring, backend dependency isolation or runtime linkage separation (KRM-018). Preserve origin spans. Avoid a parallel tree with identical structure.

## Phase 5.5A · Native pipeline

`kurumi-compiler` lowers only clean semantic results into typed MIR locals and basic blocks. Initial parameters occupy the first locals. A binding copies its initializer so later assignments cannot modify the original. Short-circuit expressions assign a shared destination and branch around the right operand. Arguments are evaluated left to right. Calls and checked arithmetic have an implicit failure exit that propagates status before the destination can be read.

B adds Option construction, tag testing and guarded payload extraction. Require extraction to be the first instruction reached solely by the true edge of the same local’s final tag test. Only continuing arms write a join local.

C uses both tag edges. Result payload extraction requires a unique matching predecessor with tag 0 for Ok or 1 for Err, including when both payloads have the same type. A propagation branches once. Its Err block starts with a guarded transfer directly into return storage. MIR validation checks canonical error identity, destination, definite initialization and immediate return after cleanup. A staged result allows only EndBorrow operations before its return. No join receives a value from this edge. See [returning expressions](adr/004-diverging-matches.md). A variable assigned inside an arm is read by value into a snapshot so later arguments cannot change a previous operand.

The core has no loops within a function. All edges go to later blocks. The validator rejects missing terminators, bad targets, unreachable blocks, signature or operand mismatches, and reads missing a definition on any incoming edge. A forward pass intersects initialized-local sets at joins. Recursion uses function IDs without expanding the call graph.

`Program::validate` checks typed control flow, definite initialization, layout consistency, budgets and aggregate operand/destination identity. Only call `root_plan` on validated MIR. For example, an in-place string concatenation can pass typing and initialization but must fail root planning because a collecting result would overwrite an input. Native `object` revalidates MIR, verifies all concrete placements, then checks each function's root plan before emitting its instructions. Logical IDs alone cannot prove physical separation. Any failed check prevents object publication.

`kurumi-native` declares all functions before bodies, uses a 16-byte frame prefix followed by validated disjoint eight-byte word ranges (managed words first, unit erased), and emits verified Cranelift IR with PIC, inline stack probes and optimization level none or speed. Signed overflow flags and explicit division guards branch to status exits. Runtime locations are original byte offsets. See [the private ABI](ABI.md). After validation a reverse pass unions successor live sets, kills definitions and adds operands. It schedules clears for last uses, unused parameters and results, and branch-specific deaths at successor entry. A forward replay checks reads, edge sets and returns. Since all live strings including nested fields already occupy exposed slots, no separate spill map is required. Literal allocation, concatenation and all user calls can collect. Equality, output, copy and frame maintenance are synchronous leaves. Failure paths propagate status without managed reads. See the [test strategy](TESTING.md).

The CLI writes the relocatable ELF and fixed C support source to an exclusively created mode-0700 directory. Only that fixed helper is compiled by the host C compiler. The CLI invokes /usr/bin/cc without a shell, clears tool overrides, requests PIE, rejects text relocations and requests a non-executable stack. Build publishes by hard link on the same filesystem only after linking succeeds. Run uses a fresh private executable and forwards its exit status. Full debug metadata and distribution testing remain future work.

## Later reuse

The formatter consumes tokens and source gaps. The linter consumes checked facts. LSP requests operate on versioned snapshots, cancel stale work and convert byte spans to negotiated position units, default UTF-16. Package resolution supplies a frozen graph to the compiler. Keep registry I/O out of parsing and compilation.

Start with clean builds. Before caching, compare identical builds under different paths with deterministic ordering, remapped paths and pinned tools, flags, runtime and linker inputs. Key a future parse cache by source content, edition and parser version. Type results additionally depend on imported interface hashes. Object keys also include transitive instantiated bodies, target, profile, compiler, backend and ABI. Invalidate conservatively and compare clean versus incremental diagnostics and artifacts. Never persist process-local IDs as stable identities.
