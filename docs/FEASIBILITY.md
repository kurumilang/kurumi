# Feasibility and compatibility · 2026-12-14

Phase 3A verified the isolated Cranelift build and ELF execution after the owner populated the local Cargo cache. Later-phase dependencies remain candidates.

## Host and dependencies

Arch Linux x86-64, glibc 2.44, Rust and Cargo 1.100.1, rustfmt 1.11.0, Clippy 0.1.100, GCC 16.2.1, GNU ld/readelf/objdump 2.47, LLD 23.1.5, Git 2.56.1 and pkg-config 3.0.11 were visible. rustc reports x86_64-unknown-linux-gnu. cc resolves Scrt1.o. rustup, cargo-audit, cargo-deny, cargo-fuzz and cargo-miri were absent from PATH. They are unnecessary for the initial documentation or standard-library-only frontend. The native experiment used the system cc driver and file 5.48.

| Stage | Recommendation and evidence | Remaining validation |
|---|---|---|
| 1 | Use the installed Rust and Cargo pair, edition 2024 and no third-party dependencies. [Cargo workspaces](https://doc.rust-lang.org/cargo/reference/workspaces.html) share a lockfile and target directory. | Set the project's minimum Rust version only after CI tests. |
| 3A | cranelift-codegen, cranelift-frontend, cranelift-module and cranelift-object pinned to 0.138.1. All four local manifests declare Rust 1.97.0 and Apache-2.0 WITH LLVM-exception. | Local KRM-015 and E-01 verification passed. Review before production adoption. |
| 6 | [Tokio manifest](https://docs.rs/crate/tokio/latest/source/Cargo.toml) showed 1.54.2, MIT, Rust 1.85. [Releases](https://github.com/tokio-rs/tokio/releases) include that version. Select only needed runtime, time, I/O, synchronization and network features. | Verify shutdown, target support and feature closure with the runtime. |
| 8 | [Twilight HTTP](https://docs.rs/crate/twilight-http/latest/source/Cargo.toml) showed 0.18.0, ISC and Rust 1.89. [Gateway](https://docs.rs/twilight-gateway/latest/twilight_gateway/) and [model](https://docs.rs/twilight-model/latest/twilight_model/) showed 0.18.0. | Recheck release activity, licenses of all components, Discord coverage and TLS dependencies at selection. No voice engine assumed. |

The installed compiler exceeds the observed version floors. That comparison cannot establish build compatibility. [Wasmtime releases](https://github.com/bytecodealliance/wasmtime/releases) and Tokio release history provide maintenance signals. They do not establish continuing support for an exact version. Keep dependency notices distinct from Kurumi's own dual license.

## Phase 3A · KRM-015 and E-01

**Passed on Linux x86-64.** The first network attempt failed. Niri (@notniri) fetched dependencies and built them in a normal terminal. The follow-up used the populated Cargo cache and existing experiment lockfile without network access. The original run used a separate workspace. Its [reproduction files](../experiments/e01/Cargo.toml) are preserved under experiments/e01. Run the commands below from that directory with a populated Cargo cache. The nested workspace has its own lockfile. Generated binaries and build outputs are excluded.

### Dependency evidence

- Rust and Cargo 1.100.1 compiled the four exact pins above. The maximum declared Rust floor in the graph is 1.97.0. That minimum was not tested. Effective features were codegen (gimli, std, unwind, x86), frontend and module (default, std), object (default, unwind). Minimal features were not evaluated.
- Cargo.lock SHA-256 remained `0d3a845eb72461d47dc05d9db62e0f0a20f11319abc1feb60949ded04022af49`. All 45 cached package archives matched their locked checksums. Cargo metadata reported 17 Apache-2.0 WITH LLVM-exception, 24 dual Apache/MIT expressions including fnv's legacy slash notation, foldhash Zlib, libm MIT, memchr Unlicense OR MIT and unicode-ident (MIT OR Apache-2.0) AND Unicode-3.0. See run.log for versions and declarations.
- [Wasmtime 51.0.1](https://github.com/bytecodealliance/wasmtime/releases/tag/v51.0.1) includes fixes for [jump offsets](https://github.com/bytecodealliance/wasmtime/security/advisories/GHSA-wpp4-fx5c-2pjv) and [spill slot offsets](https://github.com/bytecodealliance/wasmtime/security/advisories/GHSA-grwg-pjfq-cww7). [RustSec](https://rustsec.org/packages/cranelift-codegen.html) lists historical RUSTSEC-2021-0067. This was a targeted advisory review. cargo-audit was unavailable, so a complete database scan and distribution notice review remain outstanding.

### Reproduction and execution

Local 0.138.1 sources (frontend.rs:704 and module.rs:856) require `finalize(m.target_config())`. The generated InstBuilder uses `imul_imm_s` for signed immediates. The System V probe selects x86_64-unknown-linux-gnu with is_pic enabled. Cranelift generates both main and e01_calc. The latter multiplies its i64 input by seven. Main passes six and returns the status of the temporary C helper `int32_t e01_report(int64_t)`. It rejects any result other than 42, writes and flushes stdout. No C control object participates.

```sh
export CARGO_NET_OFFLINE=true TMPDIR="$PWD"
cargo fmt --all -- --check
cargo clippy --locked --offline -- -D warnings
python3 check_lock.py
sh probe.sh > run.log
cp probe.o first.o
cargo run --offline --locked > repeat.clif
cmp first.o probe.o
cmp probe.clif repeat.clif
d=$(mktemp -d "$PWD/clean.XXXXXX")
cp probe "$d/"
(cd "$d" && env -i PATH=/nonexistent ./probe > ../clean.out 2> ../clean.err)
cmp clean.out expected
test ! -s clean.err
```

probe.sh records the feature tree and metadata, runs the locked generator offline and calls verify.sh probe. The latter compiles report.c with cc -fPIC, links using `cc -pie -Wl,-z,text,-z,noexecstack probe.o report.o -o probe` and runs file, readelf -h -rW, readelf -h -l -d -VW and objdump -dr. Repeated CLIF and object bytes matched.

- ET_REL x86-64 object SHA-256 `d9c9bc83d1cf77e874dc4f306980917431ad70d44f939deb697cf0edf3401a12`. Disassembly shows imul by 7, R_X86_64_PLT32 to e01_calc and R_X86_64_GOTPCREL to e01_report.
- ELF SHA-256 `bcfb3d56a84afe3c17b4fe337f96aa95dc4586051b251961f1384dc190d82b14`. ET_DYN, FLAGS_1 PIE, RW GNU_STACK, no TEXTREL, interpreter `/lib64/ld-linux-x86-64.so.2`, sole DT_NEEDED `libc.so.6`, GLIBC_2.2.5 and GLIBC_2.34 version requirements. Dynamic linking and same-host execution only.
- Both normal and isolated runs returned 0 with empty stderr and exact stdout `Hello, World!\n42\n`. The isolated directory contained just the ELF. Neither the Kurumi compiler nor Cargo was invoked at execution time.

## Phase 4A · E-02 shadow frames

Run from the project root on the host above with the cached dependencies. The [isolated workspace](../experiments/e02/Cargo.toml) uses the E-01 lockfile with only the local package renamed. No production code is linked.

```sh
experiments/e02/verify.sh
sha256sum target/e02/{none,speed}-valid.o
objdump -dr --no-show-raw-insn target/e02/{none-valid,speed-valid,speed-temporary}.o
```

The [script](../experiments/e02/verify.sh) builds the [generator](../experiments/e02/src/main.rs) offline in debug and release, requests Cranelift 0.138.1 PIC with verification and respectively none and speed optimization, then links each object with the same C11 oracle at -O2 as a PIE. Full disassemblies and process output stay under target/e02.

### Independent checks

The generated walk function recurses twice. A C caller and three generated frames form the longest chain. Each starts with a previous pointer and u64 slot count, then seven aligned pointers (two incoming arguments, a retained local, two argument temporaries reused for private pair construction, two child results). The [oracle](../experiments/e02/oracle.c) specifies each frame by allocation ordinals, independently of the emitter. At allocation entry and explicit polls it scans only the published chain, rejects unknown and invalid references, permanently invalidates unseen objects, then compares all slots including nulls and duplicates with the handwritten trace. No expected value contributes to marking. The nine objects are leaves in a fixed pool. No transitive graph or real deallocation is modeled.

Both valid executables exited 0 with identical output. Per profile, left and right branches returned status 0 after 19 polls each. The caller observed pairs (8,1) and (4,1). Failure after staging only the first component at the leaf propagated status 70 through both parents with null outputs, taking 17 polls. Each path restored the original caller frame and invalidated all nine objects by the final poll. These 55 checks cover a fixed schedule. The oracle enforces the chosen slot lifetime policy, including retained argument copies, without proving minimal liveness.

| Deliberate mutation | First observed difference in both profiles | Process exit |
|---|---|---|
| Omit first argument temporary | Poll 3 invalidates object 2 during second argument evaluation | 42 |
| Drop ancestor local before recursion | Poll 5 invalidates object 1 | 42 |
| Omit first result store | Poll 14 invalidates object 8 immediately after leaf return | 42 |
| Retain dead second temporary | Poll 13 sees object 9 instead of null | 43 |
| Publish one field before success | Poll 13 sees object 8 in the caller's first result slot | 43 |

### Machine-code inspection

SHA-256 of none-valid.o was `1ed151f280adc6434bd9862d400e88366a71fce0c35ee1a042fa5154d9240800`, speed-valid.o was `2397fd87ee590cc813411c329344b6c74849ebd23179fd0552f93b284d430a2b`. In both objects the following offsets are hexadecimal from walk. They are observations for this build, not a required register allocation.

- The prologue reserves 0x90 bytes including spills and outgoing arguments. The 72-byte shadow frame begins at rsp+0x10. Stores at 0x4a and 0x4f save incoming arguments. Stores at 0x6f and 0x78 zero the result words at rsp+0x48 and rsp+0x50 before 0x81 publishes the frame through rdi.
- Calls at 0x8e, 0x9f and 0xb0 use GOT relocations for allocate. Stores at 0x90, 0xa1 and 0xb2 preserve their results. In speed-valid, `mov %rax,0x38(%rsp)` at 0xa1 protects the first argument across the third allocation. In speed-temporary that store is absent and the third call moves to 0xab.
- 0xef takes the rooted output address. 0x101 calls walk via PLT32. A poll at 0x113 precedes the status branch at 0x11a and successful loads at 0x120 and 0x125. The join overwrites the temporary at 0x136 and clears three dead slots before the poll at 0x160.
- 0x16b and 0x170 reload the pair. Only success writes through r12 at 0x175 and 0x179. Failure sets 70 at 0x185. Both paths restore the previous head at 0x18a–0x18f before returning.

### Phase 4B proposal · foundation authorized

Keep one explicit, thread-confined context and the [conditional memory model](MEMORY-MODEL.md). Use stable, bounded native frames with a fixed pointer-only area per function. Validate offsets, frame size, stack probing and slot counts before emission. Publish initialized arguments and zeroed scratch space together before any safepoint. Charge 16 + 8N bytes per shadow frame before alignment and other stack costs. Linking, spilling, reloading and clearing add memory traffic. Scanning costs grow with total linked slots, including nulls. No timing or pause bounds were measured.

- **KRM-006 remains open.** The tested optimized stores survived. Production MIR must classify all calls, defaulting unknown, allocating, polling and transitive calls to collecting. Require a transitive proof for exemptions including recursive components. Compute backward managed-field liveness over normal and failure edges, including partially evaluated arguments. Check initialized root coverage on every predecessor and reload after collection. Start with distinct slots and clear dead values at verified last uses. Conservative lifetime extension at joins may retain entire graphs. Measure retention before slot reuse.
- **KRM-007 remains open.** The fixture verifies null caller slots, private partial construction, publication without an intervening safepoint and cleanup on success and one controlled failure. Require a versioned private context/status/output ABI, rooted allocation results, no reads on failure, reverse cleanup with failure-only roots preserved, and one pop per exit. The mock allocator returns a pointer directly with no poll before its store. It does not exercise allocator failure, panic containment or unwinding.
- Before adoption decide production frame and root budgets, descriptor validation and allocation failure reporting. Require production MIR verification, E-03 reachability stress and E-04 ABI evidence. Async and multicore roots remain deferred. E-02 establishes feasibility only.

## Phase 4C · E-03

Run from the repository root with the production lockfile. The [fixture sources](../experiments/e03/) are compiled only by tests.

```sh
cargo test --locked --offline -p kurumi-runtime abi::graph
cargo test --locked --offline -p kurumi-runtime --release abi::graph
cargo test --locked --offline -p kurumi-native --test e03
cargo test --locked --offline -p kurumi-native --release --test e03
```

- The independent fixed-point oracle uses integer node IDs and a separate edge list. Each allocation in the five-node graph is preceded by collection. Compare exact surviving addresses and charged sizes. With root 0 the 1↔2 cycle and node 3 survive, while a self-cycle dies. Reassigning to 2 keeps three objects. Popping the nested frame releases all. Omitting the root leaves zero instead of four. Giving node 1 a byte descriptor while retaining its physical edge leaves two instead of four. Both controls triggered the expected discrepancy. Additional checks inject mark reservation failure and a nonmember edge before a successful retry.
- The [native test](../crates/native/tests/e03.rs) links production objects in both Cranelift modes with test-only interposition. Force collection at every allocation, after entry and before removal, never inside the non-collecting handoff. Check null output before allocation and publication status afterwards. The hand-derived counts of non-null slots before allocation were `0 0 1 3 4 4 5 4 1 2`. The initial estimate of two at join omitted the two arguments retained in its caller. The 128-byte run printed `ABbb!` and exited 0. With 72 bytes the first recursive concatenation exhausted the budget, printed no stdout and propagated 70 through nested frames.
- Unwrapped CLI builds of native.krm also printed `ABbb!` in both profiles with an empty environment. In the local optimized `objdump -d --disassemble=kr_main_v1` output, 0xabaf zeroed rsp+0x30 before repeat at 0xabbb. 0xabe3 zeroed rsp+0x38 before join at 0xabef. 0xabff and 0xac08 cleared its arguments. Addresses depend on the linker and build.

The graph test compares identities. Native counts alone cannot rule out substitution of a different object. No proof covers all programs, future aggregate layouts or foreign calls. KRM-006 and KRM-007 remain open.

## Phase 4D · Verification and internal E-04

E-02 reproduced both object hashes and the expected exit sequence 0, 42, 42, 42, 43, 43 in both modes. E-03 passed again including both negative controls and [32 seeded rounds](TESTING.md#phase-4d--memory-checks), 512 forced pre-allocation collections and 96 exact survivor and accounting checks. The 16,384-slot boundary test protects the last slot across collection and OOM. The prior 16,384-node chain test separately covers nonrecursive marking.

KRM-031 uses Cranelift uadd_overflow for byte lengths. In local builds of experiments/e03/native.krm, objdump showed add followed by jb in kr_fn_1 at 0xb194/0xb197 (none) and 0xb0f7/0xb0fa (speed). Both x86-64 PIEs ran alone with `env -i PATH=/nonexistent ./program`, exited 0 and produced identical stdout (`ABbb!\n`, SHA-256 b4591317ace0ded10313655b1dc25c2d8f21278f3a7bcb3fe92ea4f491e2ba00), empty stderr and DT_NEEDED entries libc.so.6 and ld-linux-x86-64.so.2.

**E-04 internal subset.** E-03 passed independent review. The versioned Linux ABI, explicit owner context, rooted allocator and panic-abort archive are available. The [test](../crates/native/tests/e04.rs) links the embedded production archive and C helpers with [isolated fixtures](../experiments/e04/). Rust and C independently check 16-byte, eight-aligned headers and frames and field offsets 0/8. Each C build (-O0 and -O2) passed 64 lifecycle iterations, including nested registration, rejected out-of-order pop, null output on OOM, clearing and complete reuse of the 24-byte budget after collection. Zero-length null buffers passed copy, equality and print. A deliberate Rust entry callback panic with panic=abort produced SIGABRT in each separate process with core dumps disabled.

No exception was thrown across a C boundary. Such a crossing violates the current contract. Future public bindings must separately test containment inside the foreign adapter, borrowed Rust slice conversion, malformed inputs, ownership transfer and callback draining. The private byte helpers do not construct Rust slices. Full E-04 remains open.

## Technical evidence and six feasibility experiments

E-01 through E-03 passed locally. The internal E-04 subset passed locally. Public binding verification is deferred. E-05 and E-06 remain unrun.

| ID | Experiment | Phase gate | Status | Acceptance criterion |
|---|---|---|---|---|
| E-01 | Native ELF (reconciles Probe A) | Before Phase 3B | Passed locally | Emit a two-function PIC object via Cranelift, link via `cc -pie`, inspect relocations/headers and execute the standalone ELF without requiring the compiler at runtime. |
| E-02 | Shadow stack (reconciles Probe B) | Before Phase 4B | Passed independent review | Compare optimized shadow-frame spills against an independent live set across nested allocating calls; missing stores or unrooted return values block GC adoption (KRM-006). |
| E-03 | GC stress | Phase 4 | Passed independent review | Force collection before every allocation and at every legal transition, comparing collector survivors against an independent reachability oracle including cycles, dead roots and result slots (KRM-006, KRM-007). |
| E-04 | Native ABI (reconciles Probe D) | Phase 4–7 | Private subset passed, full gate open | Compile C and Rust fixtures to verify layout/alignment, `(null, 0)` empty buffers before slice construction (KRM-012), result slot states (KRM-007), panic/exception containment (KRM-014) and deallocation/cleanup. |
| E-05 | Async GC (reconciles Probe C) | Before Phase 6 | Unrun | Race task completion, cancellation, late/duplicate callbacks (KRM-013) and GC across suspension points, verifying root lifetime and exact root release counts. |
| E-06 | Multicore | Before finalizing runtime architecture | Unrun | Evaluate and measure migration, transfer and synchronization costs associated with independent per-core heaps to inform [ADR 003](adr/003-multicore-heaps.md) (KRM-009). |

Supporting documentation (local execution evidence for E-01 through E-03)

1. [Rust target support](https://doc.rust-lang.org/rustc/platform-support.html) includes the GNU Linux host. Cranelift's [Module](https://docs.rs/cranelift-module/latest/cranelift_module/trait.Module.html) defines functions. ObjectModule finishes into an [ObjectProduct](https://docs.rs/cranelift-object/latest/cranelift_object/struct.ObjectProduct.html) that emits bytes. [GCC linking](https://gcc.gnu.org/onlinedocs/gcc/Link-Options.html) supports PIE with compatible inputs. Build distributions on a chosen minimum glibc sysroot and verify symbol versions there. Local glibc and Rust's target floor cannot establish the generated binary's minimum. Bundle the matching runtime archive for builds. Dynamic libc and loader remain host dependencies.
2. [FunctionBuilder](https://docs.rs/cranelift-frontend/latest/cranelift_frontend/struct.FunctionBuilder.html) exposes live reference stack-map requests. [UserStackMap](https://docs.rs/cranelift-codegen/latest/cranelift_codegen/ir/struct.UserStackMap.html) described safepoint offsets in a 0.137.1 snapshot. This establishes an API concept only. (Gated by **E-02** and **E-03**.)
3. [LocalSet](https://docs.rs/tokio/latest/tokio/task/struct.LocalSet.html) supports same-thread tasks. Ordinary [spawn](https://docs.rs/tokio/latest/tokio/task/fn.spawn.html) requires Send and static lifetimes. [JoinSet](https://docs.rs/tokio/latest/tokio/task/struct.JoinSet.html) supports abort and drain. Started [blocking tasks](https://docs.rs/tokio/latest/tokio/task/fn.spawn_blocking.html) resist abort. (Gated by **E-05**.)
4. [Rust external blocks](https://doc.rust-lang.org/reference/items/external-blocks.html), [layout](https://doc.rust-lang.org/reference/type-layout.html), [FFI unwinding](https://doc.rust-lang.org/nomicon/ffi.html) and the [AMD64 psABI project](https://gitlab.com/x86-psABIs/x86-64-ABI) frame the contract. See the internal E-04 evidence above. Cross-host compatibility remains untested.
5. [LSP 3.17 position definitions](https://github.com/microsoft/language-server-protocol/blob/gh-pages/_specifications/lsp/3.17/types/position.md) define UTF-16 units. Use that baseline and test negotiated encodings with supplementary characters. Incremental reuse remains contingent on clean-build equivalence.
6. Multicore heap isolation versus shared-heap GC migration trade-offs are deferred to [ADR 003](adr/003-multicore-heaps.md). (Gated by **E-06**.)

No production dependency or build change was authorized by this experiment.

## Upstream review

Consider [Reqwest](https://docs.rs/reqwest/latest/reqwest/) for clients, [Axum](https://docs.rs/axum/latest/axum/) for services, [Serde](https://serde.rs/) for binding serialization, [SQLx](https://docs.rs/sqlx/latest/sqlx/), [MongoDB](https://docs.rs/mongodb/latest/mongodb/) and [Redis](https://docs.rs/redis/latest/redis/) for storage, [Rustls](https://docs.rs/rustls/latest/rustls/) for TLS, [Tungstenite](https://docs.rs/tungstenite/latest/tungstenite/) for WebSocket protocol handling and individual [RustCrypto](https://github.com/RustCrypto) crates for reviewed primitives. This is a shortlist only. Compare runtime coupling, certificate providers, protocol limits, unsafe code, license graph, recent fixes, platform CI and security response before selecting any. Defer TOML, YAML, regex and image library choice to concrete requirements.

For Discord, periodically snapshot the [official API reference](https://docs.discord.com/developers/reference) and Twilight release metadata in a future approved workflow. Compare normalized routes, permissions, intents, payload fields, optionality and enum variants against a reviewed baseline. Flag removals, new requirements and changed behavior. Generate candidate models only from sufficiently precise schemas. Test recorded synthetic payloads, unknown variants, rate limits and reconnect behavior. Report source revisions, impact and diffs for human review. Keep a raw request path under the same authorization, redaction and rate limits. Require approval before external issue creation or publication.
