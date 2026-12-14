# Phase 3A · Approved native feasibility baseline

Phase 2 is committed locally as `718cb985fb9c8dd17772f79cfa3ba011b02344b6`. The 42 baseline tests passed. Only documentation changed after the commit. See [feasibility evidence](FEASIBILITY.md) for KRM-015 and E-01. Cranelift 0.138.1 produced a repeatable object and the linked PIE ran successfully without compiler access. Verify the locked graph, temporary C helper and relocation evidence. The advisory review was targeted. No production dependency changes or Phase 3B work.

Niri (@notniri) reported independent Phase 3A approval and authorized Phase 3B including immutable UTF-8 literals and length-aware output. The isolated experiment is preserved under experiments/e01. Phase 4 remains unauthorized.

## Phase 3B implementation plan

1. Consume only successfully checked ASTs and semantic tables. Lower each function once into typed MIR blocks with explicit evaluation order, temporaries, calls, branch arguments, success and failure exits. Preserve spans. Lower short-circuit operators as branches with a merge. Skip HIR unless concrete desugaring requires it.
2. Validate target IDs, block termination, argument and result types, initialization on every incoming path, dominating definitions and failure edges before emitting code. KRM-006 requires explicit collecting-call classification and root liveness. KRM-007 requires initialized result storage, valid success publication, unreadable cleared failure slots and cleanup. These gates remain open through E-02 to E-04.
3. Map int to signed i64, bool to canonical 0/1 i8, unit to no payload. Propose read-only UTF-8 literals as pointer and byte length in immutable data. Pass both fields explicitly to a private length-aware print helper, compare contents by bytes and check write/flush status. The owner approved this limited extension. No heap or escaping borrowed buffers.
4. Predeclare System V signatures, lower MIR joins to Cranelift block parameters and use explicit status returns with caller result storage. KRM-016 requires identical checked add, subtract, multiply, compound assignment and negation in both profiles. Lower the approved minimum literal directly. Guard negation of MIN, zero divisors and MIN with −1 for both division and remainder before any trapping operation. Never evaluate a skipped operand.
5. KRM-008 requires guard pages and explicit probes for frames larger than one host page (4,096 bytes here). Verify generated prologues and process-fatal overflow in subprocesses without unwinding. Emit verified PIC objects and link via trusted cc with PIE, private paths and atomic publication. Preserve tool errors and reject stale outputs.
6. Add build, build --release and run only when executable production works. Run only after successful build. Compare both profiles with independent expected output, exit codes and failure locations for calls, branches, arithmetic boundaries, skipped failures, UTF-8 and I/O errors. Inspect ELF headers, relocations, stack permissions and dependencies on a clean host. Keep E-02 through E-06 separately gated.

## Phase 2 · Approved semantic baseline

Niri (@notniri) reported Neon's final Phase 2 verdict as APPROVED and Phase 3 as READY FOR OWNER AUTHORIZATION. Only Phase 3A is authorized. KRM-025 is corrected in README.md. Exit 0 requires both syntax and semantic success. Phase 1 baseline commit is `902c65c`.

- Review `crates/compiler/src/semantic.rs` and `crates/compiler/tests/semantics.rs` for signature pass ordering, block exit, stable declaration references, literal bounds and definite returns. In lib.rs, parse remains syntax-only and check gates semantics on clean syntax. Diagnostic messages support expected and actual types. The CLI, process tests and golden stderr now reflect both passes.
- The owner confirmed that the outer minus in `--9223372036854775808` is a checked arithmetic operation. It type-checks here and remains a Phase 3 execution obligation. No new Phase 2 semantic decision is pending. Parametric constructors remain a later extension.
- The commands listed under Phase 1 verification below were rerun offline. Both debug and release passed 24 frontend tests, 15 semantic tests and 3 CLI tests each with no failures or ignored tests. Dependency inspection showed only the two workspace members.
- A separate process comparison matched exit status, stdout and stderr byte for byte in 16 cases across both profiles, covering valid input, grouped MIN, double negation, K1001–K1011, syntax failure and diagnostic exhaustion. See [test scope](TESTING.md) and [resource bounds](SECURITY.md).
- Priorities for Neon include recovery isolation, type error cascades, visible-name lifetimes, deterministic diagnostics under exhaustion and the absence of call graph recursion. No runtime behavior has been validated.

## Approved frontend baseline

Niri (@notniri) reported Neon 4's final Phase 0 verdicts as APPROVED and READY FOR OWNER AUTHORIZATION. Niri (@notniri) then approved the architecture and frontend decisions and authorized local Phase 1 implementation. The Phase 1 authorization covered local frontend implementation.

The original review identified 19 findings (0 critical, 9 high, 8 medium, 2 low). The four frontend resolutions have implementation evidence below. Niri (@notniri) reported Neon 4's Phase 1 verdict as APPROVED WITH REQUIRED CHANGES and Phase 2 as NOT READY. Niri (@notniri) subsequently reported that Neon completed targeted verification of KRM-020 through KRM-024. Phase 1 is APPROVED and Phase 2 was READY FOR OWNER AUTHORIZATION. Niri (@notniri) authorized the initial local frontend commit and Phase 2 development. No later commit or experiment was authorized.

## Complete Neon finding ledger (KRM-001 through KRM-019)

| ID | Severity | Status | Phase gate | Affected docs | Required resolution & acceptance gate |
|---|---|---|---|---|---|
| KRM-001 | HIGH | Implemented and tested | Phase 1 | `SPEC.md`, `GRAMMAR.ebnf`, `ARCHITECTURE.md`, `TESTING.md` | Scanner emits every physical `NL` token unconditionally; parser and EBNF define unambiguous multiline operator, call, `return` and block rules. Gate: Phase 1 multiline matrix passes. |
| KRM-002 | HIGH | Implemented and tested | Phase 1 | `SPEC.md`, `ARCHITECTURE.md`, `TESTING.md` | Parser-coordinated delimiter recovery (`Paren`, `CallArgs`, `Params`, `Block`) with hard sync boundaries (`}`, `fn`, new-line statement starters, `EOF`), preserving physical `NL` and subsequent valid declarations. Gate: Phase 1 recovery matrix passes. |
| KRM-003 | HIGH | Phase 2 approved | Phase 1 / Phase 2 | `SPEC.md`, `TYPE-SYSTEM.md`, `ARCHITECTURE.md`, `TESTING.md` | Phase 1 preserves integer literals losslessly as raw digit slices/spans and preserves grouping parens; numeric range validation implemented in Phase 2. Approved consistent `i64::MIN` semantics regardless of redundant parens. Gate: Phase 1 lossless tests; Phase 2 range/MIN tests. |
| KRM-004 | MEDIUM | Phase 2 approved | Phase 2 | `SPEC.md`, `TYPE-SYSTEM.md`, `TESTING.md` | Restrict compound assignment `+=` in Alpha to mutable (`var`) integer (`int`/`i64`) variables with integer operands. Gate: Phase 2 type checker rejects immutable or non-integer `+=`. |
| KRM-005 | MEDIUM | Alias equality tested, Phase 5.5 open | Phase 2+ / Phase 5.5 | `GRAMMAR.ebnf`, `TYPE-SYSTEM.md`, `ROADMAP.md` | Define canonical type equality after alias expansion (`int` == `i64`) and internal parametric type-constructor representation without premature user-defined generic inference. Schedule `Option`/`T?`, `Result`, `?`, basic structs and modules in Phase 5.5 before Phase 6 async networking. Gate: Phase 2 canonical equality; Phase 5.5 end-to-end tests. |
| KRM-006 | HIGH | Recorded as future gate | Phase 3–4 | `MEMORY-MODEL.md`, `ARCHITECTURE.md`, `adr/002-roots.md`, `TESTING.md` | Define MIR collecting-call classification, MIR root-liveness verification and independent root coverage checks on optimized native code. Gate: `E-02` before Phase 4 and `E-03` in Phase 4. |
| KRM-007 | HIGH | Recorded as future gate | Phase 3–4 | `ABI.md`, `MEMORY-MODEL.md`, `RUNTIME.md`, `TESTING.md` | Define four-state result-slot lifecycle (pre-call `null`, valid on `status == 0`, `null`/unreadable on nonzero failure, cleared/popped on cleanup); GC must observe only valid pointers or `null`. Gate: Phase 3 MIR check, Phase 4 `E-03`/`E-04`. |
| KRM-008 | MEDIUM | Recorded as future gate | Phase 3 | `SECURITY.md`, `RUNTIME.md`, `TYPE-SYSTEM.md`, `ARCHITECTURE.md`, `TESTING.md` | Define native stack exhaustion using OS guard pages plus explicit stack probing for frames exceeding one OS page; overflow is unrecoverable process termination without unwinding. Gate: Phase 3 native stack-probe and overflow tests. |
| KRM-009 | HIGH | Recorded as future gate | Phase 4 / Deferred ADR 003 | `MEMORY-MODEL.md`, `RUNTIME.md`, `adr/002-roots.md`, `adr/003-multicore-heaps.md` | Single-heap-owner runtime for Alpha only; pass explicit `RuntimeContext*` and keep managed references context-bound/non-`Send` to preserve an independent-heap migration path. Evaluate independent vs shared heaps in deferred ADR 003. Gate: Phase 4 context-API audit; `E-06` before multicore decision. |
| KRM-010 | HIGH | Recorded as future gate | Phase 6 | `RUNTIME.md`, `TESTING.md` | Distinguish GC safepoints from cooperative scheduler yields; define bounded cooperative execution budgets, scheduler yield checkpoints and cancellation checkpoints. Gate: Phase 6 fairness and cancellation tests. |
| KRM-011 | MEDIUM | Recorded as future gate | Phase 6 | `RUNTIME.md`, `TESTING.md` | Specify task-group primary error selection policy (whether scheduling-dependent first-completion nondeterminism is permitted vs deterministic spawn order) and consistent secondary error preservation. Gate: Phase 6 deterministic scheduler permutation tests. |
| KRM-012 | HIGH | Recorded as future gate | Phase 4–7 | `ABI.md`, `TESTING.md` | Handle `(null, 0)` before constructing Rust slices (`slice::from_raw_parts`); validate non-null, alignment, `isize::MAX`, checked byte sizes, bounds and lifetimes for `len > 0`. Gate: `E-04` C/Rust FFI fixtures and Miri where applicable. |
| KRM-013 | MEDIUM | Recorded as future gate | Phase 6–7 | `ABI.md`, `RUNTIME.md`, `TESTING.md` | Define deadlock-free callback unregister (atomic state transition; release runtime/heap locks before waiting for in-flight callbacks), bounded queue draining, shutdown ordering and idempotent late/duplicate completion handling. Gate: `E-05` and Phase 6–7 stress tests. |
| KRM-014 | MEDIUM | Recorded as future gate | Phase 4–7 | `ABI.md`, `RUNTIME.md`, `TESTING.md` | Contain Rust panics (`catch_unwind` + poison + fatal status, or explicit abort policy) and forbid foreign exceptions at every `extern "C"` export and callback trampoline. Gate: `E-04` subprocess panic/exception isolation tests. |
| KRM-015 | MEDIUM | Approved for Phase 3B | Phase 3 | `FEASIBILITY.md`, `ROADMAP.md` | Verify exact matching Cranelift crate versions, `Cargo.lock`, transitive feature graph, upstream advisories and minimal native build compatibility. Gate: Before Phase 3 codegen (paired with `E-01`). |
| KRM-016 | MEDIUM | Recorded as future gate | Phase 3 | `TYPE-SYSTEM.md`, `ARCHITECTURE.md`, `TESTING.md` | Define backend-independent checked arithmetic and explicit zero-divisor plus `MIN / -1` and `MIN % -1` MIR guards prior to target instructions. Gate: Phase 3 executable parity tests across debug and release. |
| KRM-017 | HIGH | Implemented and tested | Phase 1 | `SECURITY.md`, `ARCHITECTURE.md`, `TESTING.md`, `ROADMAP.md` | Measurable Phase 1 frontend limits table (`4 MiB`, `250k` tokens incl. `NL`, `250k` AST nodes, `128` syntax depth incl. flat binary spine + `O(1)` drop, recovery budgets `64`/`2,048`/`100`, `100` diagnostics with `99` + terminal `K0199` last, `120`-scalar excerpts) and deterministic `limit - 1`/`limit`/`limit + 1` behavior. Gate: Phase 1 budget matrix passes. |
| KRM-018 | LOW | Recorded policy | Non-blocking | `ARCHITECTURE.md`, `AGENTS.md`, `adr/001-foundation.md` | Introduce typed HIR and additional workspace crates only when justified by concrete engineering requirements. Gate: Ongoing code review. |
| KRM-019 | LOW | Implemented in Phase 0 (ongoing) | Academic submission | `docs/PROVENANCE.md`, `AGENTS.md`, `HANDOFF.md` | Maintain accurate, evidenced human and AI contribution records without fabricating human authorship or concealing AI involvement. Gate: Updated at each milestone/submission. |

## Architecture and semantic decisions approved by Niri (@notniri)

1. **Architecture slate ([ADR 001](adr/001-foundation.md), [ADR 002](adr/002-roots.md), [ADR 003](adr/003-multicore-heaps.md)):** Rust + Cranelift; native AOT; `int` as alias of `i64`; UTF-8 strings; `T?` as `Option<T>`; checked integer overflow in debug and release; precise non-moving mark-and-sweep GC with explicit shadow stack (conditional on `E-02`/`E-03`); single-heap-owner runtime for Alpha only (with explicit `RuntimeContext*` and deferred ADR 003 for independent vs shared heaps); compiler library + CLI separation; existing minimal Alpha scope (with Phase 5.5 `Option`/`Result`/`?`/structs/modules scheduled before Phase 6 async networking).
2. **Approved semantic and frontend defaults:**
   - Consistent `i64::MIN` literal semantics regardless of redundant parentheses (`-9223372036854775808`, `-(9223372036854775808)`, `-((9223372036854775808))` valid in Phase 2; `KRM-003`).
   - Strict trailing-operator multiline continuation + multiline delimited `(...)` lists with no leading-operator continuation and no newline between callee and `(` (`KRM-001`).
   - Parser-coordinated delimiter recovery stop sets (`KRM-002`).
   - Compound assignment `+=` restricted to mutable integer variables in Alpha (`KRM-004`).
   - Phase 1 frontend resource budget defaults (`4 MiB`, `250k` tokens/nodes, `128` depth, `64`/`2,048`/`100` recovery budgets, `100` diagnostics, `120`-scalar excerpts; `KRM-017`).

## Feasibility experiments

All six experiments (`E-01` Native ELF, `E-02` Shadow stack, `E-03` GC stress, `E-04` Native ABI, `E-05` Async GC, `E-06` Multicore) are consolidated in [FEASIBILITY.md](FEASIBILITY.md). E-01 passed locally. E-02 through E-06 are unrun.

## Phase 1 verification after targeted corrections

- Local Git repository on main, no remotes. Workspace files are Cargo.toml, Cargo.lock, .gitignore, LICENSE-MIT and LICENSE-APACHE. Both packages use Rust 2024 and version 0.1.0-dev.
- Review crates/compiler/src/{lib,lexer,parser,diagnostic}.rs for source lifetimes, span indexing, synchronization lookahead, arena depth and error limits. The syntax tree stores source-relative spans. The CLI in crates/cli/src/main.rs bounds file reads and never executes input.
- Tests are in crates/compiler/src/tests.rs, parser.rs and crates/cli/tests/ with source and diagnostic fixtures. The malformed-input test mutates a two-function seed 4,096 times per profile using seed 0x5eed, comparing two analyses per case. The suite checks the arena and recovery event counters directly because other limits can mask them.
- On Linux x86-64 with rustc and Cargo 1.100.1, the following commands passed offline. Each test profile passed 24 compiler tests and 3 CLI process tests, with no failed or ignored cases.

```sh
cargo fmt --all -- --check
cargo check --workspace --locked
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --locked
cargo build --workspace --release
cargo test --workspace --release --locked
cargo build --workspace --locked
cargo tree --workspace --locked
```

Both target/debug/kurumi and target/release/kurumi reported the development version. Both returned 0 for valid.krm and 1 for invalid.krm with K0102 at 2:10 and a related label at 2:17. The dependency tree contains only the two workspace members. Integration tests compare repeated output and the checked-in diagnostic fixture.

## Targeted verification evidence

All five new regression tests failed before the patch and passed afterward. Run `cargo test --locked -p kurumi-compiler regression_` for the focused cases. The full suite above passed in both profiles.

| Finding | Correction and evidence |
|---|---|
| KRM-020 · MEDIUM | diagnostic.rs locates the next LF when the scanner stopped indexing. Tests check line isolation after 101 errors and 250,000 newlines, CRLF handling and 120-scalar clipping. |
| KRM-021 · LOW | lib.rs rejects a leading BOM with K0001 before tokenization. Ordinary UTF-8 passes. |
| KRM-022 · LOW | parser.rs returns K0199 directly on the 65th skip. Tests verify no extra node and correct precedence with a full arena. |
| KRM-023 · LOW | The return arrow uses continuation lookahead. The missing type in `fn broken() ->` is diagnosed at bytes 14..15, preserving the following function. |
| KRM-024 · LOW | The provenance ledger distinguishes project roles, tools and model evidence. |

An independent local process comparison matched exit status and byte-for-byte stdout and stderr between debug and release for eight cases. Valid UTF-8 and a multiline return type exited 0. Diagnostic exhaustion with LF and CRLF, token exhaustion, BOM, skip exhaustion and the broken arrow exited 1.

## Review priorities and limits

Review the synchronization boundaries after an unclosed parenthesis, exact K0199 precedence, hostile input rendering and partial-tree invariants. Excerpt clipping never changes acceptance. Columns count Unicode scalars rather than terminal cells. The deterministic corpus is bounded. Coverage-guided fuzzing, memory profiling and later phase gates remain open. See [provenance](PROVENANCE.md) for contributions.
