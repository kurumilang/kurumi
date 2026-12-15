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

### Miri proposal · owner approval required

Neither rustup nor cargo-miri is installed. No setup commands below have been executed. Allow roughly 3–5 GiB for a minimal nightly, components, downloads, sysroot and test artifacts as a planning allowance, not a measured minimum (664 GiB free locally). Use a separate shell from the repository root and a verified Linux x86-64 [rustup-init](https://rust-lang.github.io/rustup/installation/other.html) binary. Use an empty directory for [isolated toolchain state](https://rust-lang.github.io/rustup/environment-variables.html).

```sh
base=$(mktemp -d "$PWD/target/miri.XXXXXX")
export RUSTUP_HOME="$base/rustup" CARGO_HOME="$base/cargo"
export CARGO_TARGET_DIR="$base/build" XDG_CACHE_HOME="$base/cache"
./rustup-init -y --no-modify-path --default-toolchain none
export PATH="$CARGO_HOME/bin:$PATH"
rustup toolchain install nightly --profile minimal --component miri,rust-src
rustc +nightly -Vv
cargo +nightly miri setup
MIRIFLAGS='' cargo +nightly miri test --locked -p kurumi-runtime --lib
MIRIFLAGS='-Zmiri-tree-borrows' cargo +nightly miri test --locked -p kurumi-runtime --lib
du -sh "$base"
```

Initial setup and Cargo resolution in a fresh home may require network access. Record the working nightly date and pin it for repeat runs. If the nightly lacks Miri, select a dated nightly providing both components. Confirm the default alias model and flags against that build's [Miri documentation](https://github.com/rust-lang/miri). Stacked Borrows and Tree Borrows are experimental. Runtime tests exercise Rust paths only. Generated code, native C and arbitrary caller behavior remain outside this check.
