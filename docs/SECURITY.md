# Threat model and release controls

Treat source files, manifests, paths, dependency archives, editor requests and remote input as untrusted. Protect host files, credentials, build integrity and process availability. Checking a source file must never execute its code, fetch packages or invoke a linker.

## Phase 1 frontend budgets

These limits were approved for Phase 1 (KRM-017). All byte offsets, counts and depth counters must use checked or saturating arithmetic.

| Resource | Limit | Accounting rule | Boundary behavior at `limit + 1` |
|---|---|---|---|
| Source file size | `4 MiB` (`4,194,304` bytes) | Bounded read of at most `4,194,305` bytes before UTF-8 decoding | Abort reading immediately; emit a single `K0199` at byte span `0..0`; exit `1`. |
| Token count | `250,000` tokens | Counts all emitted tokens including every `NL`, excluding terminal `EOF` | Stop lexing immediately on the `250,001`st token; emit `K0199` at its start offset; skip parsing. |
| AST node count | `250,000` nodes | Counts functions, parameters, types, blocks, statements, expressions and error nodes | Stop parsing immediately on the `250,001`st node; emit `K0199` at the current token span; return partial AST. |
| Syntax nesting depth | `128` levels | Counts active nesting of blocks, `if`/`else`, parenthesized expressions, calls, unary chains, matches, type applications, nullable and propagation suffixes and binary-operator AST spine depth (each flat binary operator adds 1). Iterative sibling statements and top-level functions do not increment depth. | Depth `128` succeeds; attempting `129` stops parsing immediately and emits `K0199` at the offending token span. AST destruction must use `O(1)` stack (iterative drop or arena). |
| Per-site recovery skips | `64` tokens | Tokens skipped in one parser recovery invocation | Stop parsing at the 65th token with terminal `K0199`. Allocate no error node, even if arena capacity remains. |
| Per-file recovery skips | `2,048` tokens | Cumulative tokens skipped across all recovery invocations in one file | Stop parsing immediately; emit `K0199` at the current token span. |
| Per-file recovery events | `100` events | Total parser recovery invocations in one file | Stop parsing immediately; emit `K0199` at the current token span. |
| Diagnostics | `100` reports | Total diagnostics emitted per file, including any terminal `K0199` | Up to `100` normal diagnostics are emitted if no `101`st arises. On a `101`st diagnostic (or budget exhaustion with `99+` diagnostics recorded), stop immediately, retain the first `99` diagnostics and emit `K0199` as the `100`th (terminal) report. |
| Diagnostic excerpt width | `120` Unicode scalars | Per rendered source line; expand tabs to `4` spaces consistently | Truncate rendered line to `120` scalars with `...` and align carets to the rendered window; preserve exact byte spans and 1-based scalar columns in headers. |

Sort retained non-limit diagnostics deterministically by `(normalized source path, primary start byte, code, emission ordinal)` and place any terminal `K0199` report last. Escape ASCII control characters (`U+0000..U+001F`, `U+007F`), ANSI escape sequences, Unicode bidirectional controls (`U+202A..U+202E`, `U+2066..U+2069`, `U+200E`, `U+200F`, `U+061C`) and hostile paths in rendered diagnostics. Cancel obsolete editor requests in later LSP phases. Every limit above must remain deterministic across repeated runs with no panics or hangs.

## Phase 2 semantic bounds

Reuse the frontend ceilings. Field order and projections use sparse node-indexed maps with at most one entry per corresponding expression. Dense semantic tables have one slot per AST node within the per-file and graph limits. Each module map holds at most one entry per declaration or import plus print. It borrows identifiers from the 4 MiB snapshot and performs logarithmic lookup in the number of visible symbols. A scope records only successful local insertions. Signature collection visits parameters once. Calls index their declared parameters by argument position without scanning unused parameters or following the call graph.

Semantic recursion follows syntax bounded by the 128-level parser check. Literal validation uses checked u64 accumulation and can stop at overflow. Semantic errors share the 100-report cap with terminal K0199. No semantic work runs after frontend errors.

## Phase 4C runtime limits

See [object accounting](MEMORY-MODEL.md) and [frame obligations](ABI.md). The heap budget is not a process memory bound. Registration checks for duplicate frame addresses by walking the active chain, so its cost is linear in depth. The root plan uses bounded block-by-local live sets. Limit branch-specific root clears (including managed words charged for abandoned operands on early returns) to 65,536 per function to bound code expansion. Frame capacity and pointer provenance remain trusted caller obligations. Frequent collections near the heap limit may cause long pauses.

## Phase 3B native limits

Native generation accepts at most 256 source parameters, 16,384 MIR locals including temporaries and 4,096 blocks per function. These ceilings bound stack offsets and the size of definite-initialization sets. They apply after source checking. The verifier rejects excess sizes before Cranelift emission. Large frames use inline probes at 4,096-byte intervals. Stack exhaustion terminates the process. Build requires hard link support and run requires an executable temporary filesystem. Neither command isolates hostile native programs.

## Build and distribution

- Never interpolate filenames into a shell. Use trusted absolute tools and paths, filter environment overrides, reject path escapes and avoid symlink races with private directories and exclusive creation. Require explicit execution for future run and test commands. Never run a stale output following a failed build.
- Pin the compiler workspace with Cargo.lock. Review feature graphs, build scripts, procedural macros, native build steps, licenses and [RustSec advisories](https://rustsec.org/advisories/) on each update. Run builds of untrusted dependencies in isolated infrastructure without credentials.
- For [Public Alpha](RELEASE.md), use both cargo-audit and OSV-Scanner as isolated release tools. Retain versions, database revisions or snapshot digests and dates, lock digest, package coverage, full reports, stderr, exit codes and disposition of every warning. Check scanner provenance and relevant advisories separately. Audit the entire lock even when the target graph is smaller. Review the embedded Rust static library and native toolchain independently of Cargo.lock. See [PA-B evidence and reproduction](PA-B.md). A missing or stale database, failed scan or incomplete registry check leaves the gate open.
- Later, kurumi.lock records canonical sources, precise versions or Git revisions, content digests and graph edges. Authenticate registry metadata and publisher identity separately from checksum verification. Reject mismatches, conflicting sources, unsafe archive paths and decompression bombs. Separate cache entries by verified identity. Offline mode must fail on missing entries. Signing, key rotation and revocation need an ADR before registry publication.

## Runtime

Verify checked arithmetic, allocation sizes, native stack exhaustion, root coverage, handle generations, callback races and synchronization. For Phase 3 native codegen (KRM-008), rely on OS stack guard pages combined with explicit stack probing for frames exceeding one OS page (4 KiB on Linux x86-64) so large stack frames cannot skip past the guard page; treat native stack overflow as an unrecoverable process-fatal fault without unwinding through generated code. Bound heap growth, queued work and open resources. Keep private values out of diagnostics and telemetry. Audit every unsafe boundary independently. A native library can corrupt the process regardless of API restrictions.

Evaluate opt-in capabilities for directory-relative file access, network destinations, selected environment keys, child processes and native libraries. Deny absent permissions in restricted mode and prevent implicit delegation. Address symlink traversal, DNS changes and inherited descriptors before enabling it. This policy cannot isolate arbitrary native code. Running hostile binaries requires separate OS isolation and resource limits.

## Formatting

The formatter accepts syntactically valid files up to the source size limit, including after formatting. It rejects symlinks and nonregular inputs. To change a file it requires a single link, writable ordinary mode, matching owner and group on the replacement, and an exclusive advisory lock. It stages a synchronized sibling replacement in a private directory, checks content and path identity again and uses same-filesystem rename. Unchanged files are left intact.

Use a trusted parent directory and avoid concurrent edits. Advisory locks cannot prevent an uncooperative writer racing the final rename. Replacement preserves ordinary mode bits, not extended attributes, ACLs or inode identity. Directory durability after power loss is not guaranteed.

## Module snapshots

The Linux CLI requires trusted procfs at /proc/self/fd. If component lookup fails, check the live parent descriptor link before treating ENOENT as a missing import. Unavailable descriptor links are prerequisite errors (exit 2). Never retry via an unpinned pathname. Pin one component at a time with O_PATH and O_NOFOLLOW, reject links, check exact spelling and open only pinned regular files for reading. Import components are identifiers, never arbitrary paths. Keep the entry directory and read handles live through discovery. Check device, inode, length, mtime and ctime including nanoseconds before and after each bounded read. Reject graph aliases by device and inode. See [snapshot limits](PHASE-5.5.md#55d--modules-and-imports) and [I/O classification](adr/006-module-imports.md). Concurrent source-tree mutation is outside the Alpha security model. Reassess this limitation before expanding that model. Existing output and formatting operations still require trusted writable directories.

## Phase 5.5 budgets

Preserve every existing per-file and native limit. Count at most 64 fields per struct, 32 aggregate levels on any path (struct, Option and Result each add one), 256 combined words per value including tags and 65,536 canonical types per compilation. Memoize layouts by TypeId, bound traversal independently of byte width and reject cycles before expansion. Limit each function to 16,384 combined value words including roots, locals and scratch, excluding the fixed frame header. Keep the 256 source parameter ceiling independently of the 256 explicit ABI word ceiling. Charge unit 0, int/bool/str 1 each and every aggregate 2 (even null addresses). Add context and one or two result addresses separately with checked arithmetic, at most 259 total. This preserves 256 scalar parameters. Reject excess during native validation as a resource limit, never an invariant failure.

From D, across the reachable graph allow 128 distinct files including entry, 1,024 import edges counting each declaration, 16 MiB of source, 1,000,000 tokens excluding EOF and 1,000,000 AST nodes. Count each file once. Cap diagnostics at 100 globally as well as per file, including the terminal limit report. Charge before expansion using checked arithmetic. Visit entry first, then repeatedly take the bytewise smallest pending normalized path. Charge imports in source order and each snapshot before advancing to the next. After bounded recovery skip imports from malformed files and continue previously queued files unless a terminal limit fired. Skip semantic analysis on any syntax error. Check the frozen graph in normalized path order within each semantic pass, then source order. Any per-file or global frontend exhaustion stops the compilation. Use the triggering span (import for graph expansion, byte zero for file size). Retain up to 100 ordinary reports. On report 101 retain the first 99 in emission order plus K0199 at the triggering span. An earlier limit keeps at most the first 99 plus its own single K0199. Sort retained ordinary reports by normalized path, byte start, code and emission ordinal, terminal report last. Keep I/O failures separate. Test every boundary at limit minus one, limit and limit plus one.
