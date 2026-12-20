# Verification plan

Phase 1 and Phase 2 results are recorded in the [handoff](HANDOFF.md). Later gates remain unverified.

## Phase 1 frontend

Use Rust's built-in test runner. Start with the changed module, then run cargo fmt --all -- --check, cargo check --workspace --locked, cargo test --workspace --locked and cargo clippy --workspace --all-targets --locked -- -D warnings after creating the workspace lockfile. Test the actual CLI process with temporary files and captured stdout, stderr and exit status.

| Input or perturbation | Required observation |
|---|---|
| SPEC example, empty file and forward calls | Parse completely. Empty file fails only at executable validation in Phase 2. |
| Mixed operators, unary nesting, calls, grouping parens and reassignment | Assert AST shape, associativity, preserved grouping nodes and exact start/end bytes. Reject chained comparisons. |
| Integer literals of arbitrary decimal length (`00042`, `9223372036854775808`, `99999999999999999999999999`) | Preserve original digit text and exact byte spans losslessly in Phase 1 without numeric range errors (KRM-003). |
| LF vs CRLF, a supplementary scalar in a string, tab and invalid bytes | Preserve byte offsets and physical `NL` spans. Verify scalar locations separately. K0001 identifies the first invalid byte. |
| Multiline expressions, calls and `return`: trailing operator (`a +\nb`), leading operator (`a\n+ b`, `(a\n+ b)`), multiline call/params (`f(\na,\nb\n)`), split call (`f\n(a)`, `(f\n(a))`), bare `return\n-1`, comment followed by blank lines | Trailing operators and multiline delimited lists parse cleanly; leading operators and split calls are rejected unambiguously; `return` stays bare (KRM-001). |
| Bad escape, unclosed `(` before `let`/`fn`/`}`, unclosed `{` before `fn`, stray `)`/`}`, followed by a valid function | Match diagnostic code (`K0003`/`K0102`/`K0101`), span and ordered rendering. Parser-coordinated recovery preserves physical `NL` tokens and parses subsequent valid declarations cleanly (KRM-002). |
| Each Phase 1 budget at `limit - 1`, `limit` and `limit + 1`: file size, tokens (incl. `NL`), AST nodes, syntax depth (blocks, parens, unary chains, flat binary chains), recovery budgets (64/site, 2,048/file, 100 events), diagnostics (99, 100, 101) and 120-scalar excerpt truncation/escaping | No panic, hang or stack overflow. Exceeding a hard budget terminates with K0199 last and exit 1. At skip 65 the site limit must win over a full AST arena without allocating an error node. Excerpt width only clips presentation. Isolate arena and recovery counters when another cap would mask them (KRM-017). |
| Missing input, wrong extension, unknown command and syntax errors | Assert distinct messages, documented exit status, no generated files and no execution. |

Regression checks cover incomplete line indexes after diagnostic or token exhaustion (LF and CRLF), leading BOM rejection before scanning (K0001 at bytes 0..3), ordinary UTF-8 and a missing return type before a new function. The latter must diagnose the newline and retain the next declaration.

Use small golden files for diagnostic rendering and normalized ASTs. Review diffs manually. Run every fixture twice and compare bytes. Generate arbitrary bytes and UTF-8, then mutate valid grammar seeds. Check progress, bounded spans, valid slicing, termination and deterministic output. Preserve minimized failures as regressions. Add coverage-guided fuzzing once tooling is approved. Record corpus, duration, seed and resource limits.

## Phase 2

Run `cargo test --locked -p kurumi-compiler --test semantics`. Test scope exit, forbidden shadowing, signatures, calls, inferred and annotated types, operator operands, entry points, definite returns and exact spans. Assert identical tables and diagnostic order on repeated checks. The Phase 1 corpus uses the syntax-only library entry point. CLI tests require both passes and verify that an invalid annotation fails without altering input.

Exercise the 4 MiB decimal boundary, 249,999–250,001 tokens, syntax depth 127–129, 99–101 diagnostics, 40,000 local bindings and 10,000 mutually reachable functions. Validate the approved distinction between out-of-range magnitudes and well-typed expressions such as double negation of the minimum magnitude. Runtime overflow and short-circuit execution remain Phase 3 checks.

## Phase 4B

Run `cargo test -p kurumi-runtime --locked --offline` in debug and release. Check zeroed and stable storage, invalid layouts, padding and budget boundaries, simulated failure after record reservation, nested restoration, wrong-thread rejection and repeated teardown. Keep frame storage local to the test callback to avoid overlapping shared captures with ABI writes. The native ELF test also checks the linked runtime symbols. These checks do not replace E-03 or E-04.

## Phase 3B

Run the full suite with and without Cargo --release. Native process tests independently request both Cranelift profiles. Use Linux x86-64 with GNU binutils, cc, timeout, prlimit and /dev/full. The tests compare stdout bytes, failure offsets and exit codes, check recursion, string contents including NUL, argument order, branch effects and arithmetic extremes, and force output failure. The ELF test links a test-only assembly wrapper around print to check entry stack alignment before a C prologue. It compares repeated object bytes, headers, relocations and executable behavior.

Large-frame tests inspect a 750-binding prologue for probe steps, stores and a loop. Infinite recursion runs only in a subprocess with a 256 KiB stack, core dumps disabled and a five-second timeout. Require SIGSEGV on this Linux target. A fresh-directory test on the development host is distinct from distribution testing on a clean host.

## Later gates

- **Native distribution follow-up** — compare debug and release stdout, stderr and exit status against independent expected values across checked arithmetic boundaries including `i64::MIN / -1`, `i64::MIN % -1`, `-i64::MIN`, `i64::MAX + 1` and division by zero (KRM-016). Verify stack probing and unrecoverable stack-overflow behavior on deep recursion and large frames (KRM-008). Inspect objects and binaries with readelf -h -l -r -d -s -V and objdump -dr. Check machine, relocations, PIE interpreter, symbol versions, no executable stack and no compiler dependency. Execute on a clean supported Linux host with only declared runtime dependencies. Compare hashes from two clean build paths and investigate differences.
- **Collector (Phase 4 / E-02, E-03)** — force collection before each allocation and at every legal transition (E-03). Compare heap survivors against an independent object graph including cycles, dead roots and globals. Stress register pressure, nested optimized calls (E-02, KRM-006), branches, result slot pre-call/success/failure/cleanup states (KRM-007), native handles, partial initialization and OOM. A deliberately omitted root in a test-only model must fail the oracle. Check optimized code as well as debug.
- **Resources and async (Phase 6 / E-05)** — use deterministic clocks and controlled wakeups. Force collection across suspension, cancellation, timeouts, late callbacks and shutdown (E-05). Verify cooperative execution budgets and scheduler yield vs GC safepoint separation (KRM-010), task-group error selection determinism/policy (KRM-011), deadlock-free unregister/drain and late/duplicate completion handling (KRM-013), exactly-once close, no stale generation reuse, no orphan tasks and bounded queues. Inject blocked workers, failed cleanup and simultaneous child errors.
- **FFI (Phase 4–7 / E-04)** — compile C fixtures to compare sizes, alignment, offsets and actual calls. Test `(null, 0)` empty buffers before slice construction (KRM-012), invalid lengths, alignment violations, malformed text, allocator mismatch prevention, result slot zero/failure states (KRM-007), callback draining (KRM-013) and panic/foreign-exception containment in subprocesses (KRM-014). Apply Miri to supported Rust-only pieces and sanitizers where instrumented. Neither proves correctness of arbitrary emitted machine code.
- **Release** — audit locked dependencies, runtime linkage and licenses. Measure clean and warm compile times, startup, binary size, peak memory, allocation rate, GC pauses, CPU, task throughput and network latency under equivalent workloads. Record hardware, tools, flags, sample counts, medians and tails. No performance claims without reproducible data.

## Phase 4C

Run [E-03](FEASIBILITY.md#phase-4c--e-03) and both full suites. The CLI pressure case doubles a string to 32 MiB, forcing reclamation under the 64 MiB default. The next doubling must return 70 with its byte offset. The runtime also traces a 16,384-node chain on a 128 KiB thread stack. Inspect frame slots only as specified by [the private ABI](ABI.md).

## Phase 4D · Memory checks

Run the locked offline workspace gates with system Cargo. Run `experiments/e02/verify.sh`, the [E-03 commands](FEASIBILITY.md#phase-4c--e-03) and `cargo test --locked --offline -p kurumi-native --test e04` in both profiles. The E-04 test invokes system rustc and cc and requires Linux prlimit. The length regression in native/tests/elf.rs substitutes two synthetic headers outside the runtime. It expects status 70 at the plus sign, two literal allocations, no result allocation and balanced frames for `u64::MAX + 1`.

The seeded E-03 test uses xorshift64 (13, 7, 17) with seeds 1, 0xc0ffee, 0xdeadbeef and 0x123456789abcdef. Each seed runs eight rounds on the same heap. Each round forces collection before each of 16 two-field allocations, generates nullable edges and transfers two roots to nested frames. Compare exact survivor identities and charged bytes with the independent fixed-point model after transfer, inner pop and final clear. Run `cargo test --locked --offline -p kurumi-runtime seeded_graph_churn -- --nocapture` to reproduce a seed and round.

### Isolated Miri

Niri (@notniri) installed nightly-2026-12-10 with rust-src and Miri 0.1.0 (4d56d8a174). Run the following in a subshell at the repository root. The standard setup could not resolve index.crates.io and the empty isolated Cargo index lacked cfg-if. Use the pinned rust-src vendor directory in a temporary build cache, without changing the system or toolchain configuration.

```sh
(
set -eu
export RUSTUP_HOME="$HOME/.local/share/kurumi-tools/rustup"
export CARGO_HOME="$HOME/.local/share/kurumi-tools/cargo"
export PATH="$CARGO_HOME/bin:$PATH"
nightly=nightly-2026-12-10
base="$PWD/target/miri-4d"
export MIRI_SYSROOT="$base/local-sysroot"
vendor="$(rustc +"$nightly" --print sysroot)/lib/rustlib/src/rust/library/vendor"
mkdir -p "$base/build-cache"
printf '[source.crates-io]\nreplace-with="bundled"\n[source.bundled]\ndirectory="%s"\n' "$vendor" > "$base/build-cache/config.toml"
CARGO_HOME="$base/build-cache" CARGO_NET_OFFLINE=true cargo +"$nightly" miri setup --print-sysroot
for model in '' '-Zmiri-tree-borrows'; do
    rustup run "$nightly" miri --sysroot "$MIRI_SYSROOT" --test --edition=2024 \
        --crate-name kurumi_runtime $model crates/runtime/src/lib.rs -- --test-threads=1
done
)
```

Direct Miri invocation builds the standard Rust test harness for the dependency-free runtime. The pinned build defaults to Stacked Borrows. The second invocation selects Tree Borrows. Both models are experimental. This does not execute Cranelift code, C helpers or the panic-abort subprocess. Keep those checks separate.

On 2026-12-15 each model passed all 13 distinct runtime tests without reported violations. The original 11 ran while the additional checks were being written. A second run selected `seeded_graph last_slot header_and_payload`, covering the two new tests and the updated header assertions. The commands above reproduce the combined coverage in one run per model. The sysroot occupied 93 MiB locally.

## Alpha candidate

The Phase 5 run on the development host passed formatting, locked offline check, all-target Clippy with warnings denied, debug and release tests (82 each, none failed or ignored), release build, metadata, feature tree and checksum verification of 45 cached registry archives. Formatter tests compare checked token kinds and original lexemes, comments, mixed LF/CRLF, byte output and idempotence. They check failure without replacement for invalid encoding, syntax, types, output over 4 MiB, locks and links.

Use a new directory under target for a fresh build and installation on the current host.

```sh
d=$(mktemp -d "$PWD/target/alpha.XXXXXX")
cargo install --path crates/cli --locked --offline --root "$d/install" --target-dir "$d/build"
k="$d/install/bin/kurumi"
"$k" version
```

The installed binary reported 0.1.0-alpha.1. Copies of both examples passed check, fmt --check, run, build and build --release. An unformatted fixture passed fmt followed by fmt --check. All four ELF files ran individually in an otherwise empty directory with `env -i PATH=/nonexistent ./program`. Each exited 0 with empty stderr and stdout identical to run and the expected bytes, including the NUL in answer.krm. The release factorial ELF was PIE and required libc.so.6 and ld-linux-x86-64.so.2.

This used the existing compiler toolchain, libc and registry cache. Before release, repeat README installation and example checks on a fresh Linux x86-64 GNU host with documented prerequisites only. Record toolchain versions and test generated executables on the oldest intended glibc host without the compiler. Run a current RustSec audit against the lockfile in an approved environment and review findings. Neither cargo-audit nor a local advisory database was available here.

## Phase 5.5 required regressions

**A · local evidence, 2026-12-18.** On Linux x86-64, `cargo fmt --all -- --check` passed. With `--workspace --locked --offline`, check, clippy (all targets, warnings denied), test (95 passed in each of debug and release after corrections), build --release and tree passed. All 45 cached crate archives matched Cargo.lock. This checks integrity only. E-02 reproduced both profiles and all negative controls. Both suites include E-03 and the internal E-04 subset. Using the [isolated Miri commands](#isolated-miri) with the existing sysroot, all 14 Rust runtime tests passed under both Stacked Borrows and Tree Borrows. Native code and C helpers are outside that coverage.

Run `cargo test --locked --offline -p kurumi-native --test aggregates` to reproduce the [independent slot oracle](../crates/native/tests/aggregate.c). Modes 0–14 cover A in both optimization settings. Force collection at successful frame entry and before allocations. Never insert a poll in the handoff. Check exact identities and reject swapped, missing and stale slots.

| Modes | Evidence |
|---|---|
| 0–9 | Normal replacement, allocation failures 1–4, rejected leave after publication, rejected entry, failed leave during OOM, allocator rejection, recursion with duplicate projections. |
| 10–12 | Reject entry into the C wrapper frame or its leave after success or status 70. Verify one detach, exit 71 and no subsequent pop. |
| 13–14 | Exercise both sides of a shared join with distinct live strings and forced post-join collection. Check reordered construction, erased empty ranges, canonical booleans and scalar 0x7fffffffe000. Reject leave after publication of a two-scalar, two-reference result. Inspect both ranges before detach. |

The CLI test `mixed_argument_word_limits` builds mixed signatures returning either int or a struct. At 255 and 256 explicit words, execute both native profiles. At 257 words (256 source parameters), require check success, build exit 1 with K1110 and no executable. Native unit tests distinguish malformed MIR, collecting aliases and concrete partial, complete and cross-range overlaps. See [validation order](ARCHITECTURE.md#phase-55a--native-pipeline) and [failure-edge scope](MEMORY-MODEL.md#phase-55-aggregate-roots).

A separate optimized build of an aggregate containing a bool and the concatenation of "A\0" and "β" emitted bytes `41 00 ce b2 0a` without compiler access. readelf reported x86-64 PIE, libc.so.6 and ld-linux-x86-64.so.2. objdump on kr_fn_v2_0 showed root clears before allocation, both result range copies before leave and rollback before fatal detach. A 32-level zero-word DAG with 64 repeated fields per parent printed its unit initializer effect once. Test the canonical type ceiling directly in MIR because single-file token limits intervene first.

**B · local verification, 2026-12-18.** The locked offline workspace gates above passed with 105 tests per profile before the semantic correction and 108 afterward, with no failures or ignored tests. All 45 cached dependency archives matched Cargo.lock. E-02 reproduced and the suites include E-03 and internal E-04. Miri passed 14 Rust runtime tests each under Stacked Borrows and Tree Borrows. [Compiler regressions](../crates/compiler/tests/options.rs) cover contextual typing, diagnostics, non-continuing paths, layout limits, invalid MIR and reverse release. CLI tests compare both native profiles and check formatter idempotence.

Through B the aggregate oracle ran 24 modes per optimization setting. Modes 15–23 extend the A matrix. Force collection with two arguments pending during an early return. Inspect exact slots and both tags through Some(Some(s)), Some(None) and None replacement. Inject six individual allocation failures, rejected leave after publication and a corrupt 64-bit tag whose low byte is 1. Confirm terminal detachment once and cleared output. The native observer checks frame identities. The separate seeded runtime graph test checks survivor identities and accounting.

A release build of the fixture's `choose(x:str??)` with a printing caller produced an x86-64 PIE. Running with `env -i PATH=/nonexistent` emitted `ce bb 00 0a`, then `inner` and `outer` on separate lines. In `objdump -d --disassemble=kr_fn_v2_0`, a 64-bit compare against 1 and unsigned branch preceded projection. Both ranges were copied before leave, with two rollback clears before fatal detachment. A separate compound assignment with an arm mutating its left operand printed `ordered` in both profiles.

**C · local verification, 2026-12-19.** The locked offline workspace gates above passed with 120 tests in each profile, no failures or ignored cases. All 45 dependency archives matched Cargo.lock. E-02 reproduced. E-03 and the internal E-04 tests ran in both suites. Stacked Borrows and Tree Borrows each passed 14 Rust runtime tests under Miri. This excludes C and generated code. [Compiler cases](../crates/compiler/tests/results.rs) cover contextual typing, diagnostics, ADR 004, guard and scratch validation, depth, split width, explicit argument words and the 16,384-word frame limit. CLI tests cover CRLF, round trips, recursion, chained propagation, suppressed effects and status 70.

The aggregate test runs 37 modes per optimization setting. [Modes 24–36](../crates/native/tests/results.c) check exact identities under forced collection. Mode 24 stages Err(Some(s)) while the two earlier fields remain rooted. Modes 25–30 fail individual allocations. Modes 31–35 exercise rejected leave after Err or Ok publication, invalid tag and cleanup failure overriding 70. Mode 36 alternates Result<str,int> and Result<int,str> with a collection between replacements. The observer checks slots. The separate seeded runtime graph test checks survivor identities.

For machine inspection, save the results fixture from [aggregates.rs](../crates/native/tests/aggregates.rs) as results.krm, build with `kurumi build --release results.krm` and run `objdump -d --disassemble=kr_fn_v2_1 results`. On this host the Err path checked a 64-bit tag, copied the error into scratch, cleared source and siblings at stack offsets 0x30, 0x28 and 0x20, then published both ranges before leave. Rejected leave cleared both before fatal detach. The x86-64 PIE ran with `env -i PATH=/nonexistent ./results`, exit 0, stdout bytes 45 0a. Dynamic dependencies were libc.so.6 and ld-linux-x86-64.so.2.

**Coverage requirements.** D is unrun. Apply the [independent acceptance gates](PHASE-5.5.md#cross-stage-acceptance) in both profiles.

- **A.** Inject entry, allocation and nested leave rejection under generated callers and the C wrapper. Override success and 70 (also Err in C). Observe rollback before detach, live storage at detachment, one failed leave at most, zero later frame accesses, pops, polls or output reads, and heap disposal once. Also test ordinary 70 cleanup and a fresh invocation. Snapshot top, links and slots across failed leave. After detach directly attempt every mutator helper, checking rejection without chain access or mutation. Corrupt concrete placement offsets in negative tests.
- **A.** Force GC in later arguments and before the last callee read for `p = f(p)`, `p = g(p.field)`, repeated inputs and projected ranges. Reject synthetic overlapping MIR even at distinct local IDs. Check old roots until commit, source-order effects with reordered fields, empty and unit-only structs, null range non-access, bool round trips and ignored pointer-shaped scalars. Test 254–256 scalar parameters, 257 rejection, 255/256/257 explicit words with mixed signatures and both result conventions. Check reserved names and prelude collisions.
- **B/C.** Verify tag-only Option and Result. Alternate variants within each of Result<str,int> and Result<int,str>, checking nested inactive slots. Exercise all-returning matches and propagation in arguments, fields, conditions, arms and short-circuit operands. Check bypass, skipped effects, reverse cleanup, contextual None/Err, shared return scratch at the frame limit and earlier siblings live across GC. Reject Result main.
- **D.** Test symlink entry and components, escapes, hard-link aliases, replacement after opening, detected concurrent edits, cycles, diamonds and different working directories. Cover private projections, empty public construction, hidden types nested in public signatures, non-entry main and identical fault offsets in distinct modules. Spread budget triples over multiple files, including 99/100/101 reports, a late local limit and newly discovered earlier paths. Assert retained spans and order.
- **Formatter.** Round-trip comments, nested suffixes, type-context `>=` and ordinary comparisons. In D format an isolated module with unresolved imports without loading its graph.

### D · Local verification, 2026-12-19

From 0461fb2, run `cargo test --locked --offline -p kurumi-compiler --test modules`, `cargo test --locked --offline -p kurumi --test native module_` and the [aggregate oracle](../crates/native/tests/aggregates.rs). The compiler suite covers canonical identity in a diamond, ordering, visibility, cycles and graph budgets. The parser tests the combined node cap directly because the token limit can fire first. The CLI exercises real permission denial, missing files, aliases, link rejection, isolated formatting and faults at equal offsets. The source reader unit test replaces the directory and file names after opening and changes file size between metadata checks.

Local workspace gates passed with 132 tests per profile, zero failed or ignored. The native oracle retained all 37 scenarios and replayed modes 24–35 across modules in both optimization settings (49 runs per setting). E-02 including negative controls passed. E-03 and internal E-04 ran in the workspace. All 45 cached dependency archives matched Cargo.lock. The isolated nightly-2026-12-10 Miri runs passed 14 Rust runtime tests each under Stacked Borrows and Tree Borrows. This excludes C and generated code.

Two release builds in different directories of `import ops.value as read` with `fn main(){print(read())}` and `pub fn value()->str{return "D"+"✓"}` in ops.krm produced identical dynamically linked x86-64 PIE bytes. The private source table was in .rodata. Replacing the imported body with `return missing()` gave byte-identical K1003 output at ops.krm:1:28 from different working directories. The existing binary still printed D✓ and returned 0 with PATH=/nonexistent. This is same-host evidence.

## PA-C · CLI hardening regressions

Run the CLI source tests and native integration regressions with locked offline Cargo. Inspect generated debug and optimized ELFs with `readelf -W -l -d -S -r`. Require GNU_RELRO and BIND_NOW or FLAGS_1 NOW. Check all bytes of .got, any .got.plt and each eight-byte JUMP_SLOT/GLOB_DAT destination through the last fully protected page. Missing GNU readelf must fail explicitly. Retain PIE, non-executable stack and no writable executable segments or unsafe search paths.

For each CLI profile, invoke check, fmt, build and run with an existing source but an empty /proc in an isolated mount namespace. Require empty stdout, status 2 and stderr naming the /proc/self/fd prerequisite. With normal procfs, missing entry and denied file remain I/O failures without that hint. Missing imports remain K1107/1. Preserve symlink rejection, alias detection and pinned snapshots. See [replacement validation](PA-C.md#replacement-candidate-gates).

Run the [paired C5 controls](PA-C.md#replacement-candidate-gates) for entry and import access. A masked entry alone cannot exercise the import path. Record the exact test count and procfs state.
