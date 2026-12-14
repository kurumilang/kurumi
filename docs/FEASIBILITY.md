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

## Technical evidence and six feasibility experiments

Only E-01 was authorized. E-02 through E-06 remain unrun and require separate authorization.

| ID | Experiment | Phase gate | Status | Acceptance criterion |
|---|---|---|---|---|
| E-01 | Native ELF (reconciles Probe A) | Before Phase 3B | Passed locally | Emit a two-function PIC object via Cranelift, link via `cc -pie`, inspect relocations/headers and execute the standalone ELF without requiring the compiler at runtime. |
| E-02 | Shadow stack (reconciles Probe B) | Before Phase 4 | Unrun | Compare optimized shadow-frame spills against an independent live set across nested allocating calls; missing stores or unrooted return values block GC adoption (KRM-006). |
| E-03 | GC stress | Phase 4 | Unrun | Force collection before every allocation and at every legal transition, comparing collector survivors against an independent reachability oracle including cycles, dead roots and result slots (KRM-006, KRM-007). |
| E-04 | Native ABI (reconciles Probe D) | Phase 4–7 | Unrun | Compile C and Rust fixtures to verify layout/alignment, `(null, 0)` empty buffers before slice construction (KRM-012), result slot states (KRM-007), panic/exception containment (KRM-014) and deallocation/cleanup. |
| E-05 | Async GC (reconciles Probe C) | Before Phase 6 | Unrun | Race task completion, cancellation, late/duplicate callbacks (KRM-013) and GC across suspension points, verifying root lifetime and exact root release counts. |
| E-06 | Multicore | Before finalizing runtime architecture | Unrun | Evaluate and measure migration, transfer and synchronization costs associated with independent per-core heaps to inform [ADR 003](adr/003-multicore-heaps.md) (KRM-009). |

Supporting documentation (only E-01 has execution evidence)

1. [Rust target support](https://doc.rust-lang.org/rustc/platform-support.html) includes the GNU Linux host. Cranelift's [Module](https://docs.rs/cranelift-module/latest/cranelift_module/trait.Module.html) defines functions. ObjectModule finishes into an [ObjectProduct](https://docs.rs/cranelift-object/latest/cranelift_object/struct.ObjectProduct.html) that emits bytes. [GCC linking](https://gcc.gnu.org/onlinedocs/gcc/Link-Options.html) supports PIE with compatible inputs. Build distributions on a chosen minimum glibc sysroot and verify symbol versions there. Local glibc and Rust's target floor cannot establish the generated binary's minimum. Bundle the matching runtime archive for builds. Dynamic libc and loader remain host dependencies.
2. [FunctionBuilder](https://docs.rs/cranelift-frontend/latest/cranelift_frontend/struct.FunctionBuilder.html) exposes live reference stack-map requests. [UserStackMap](https://docs.rs/cranelift-codegen/latest/cranelift_codegen/ir/struct.UserStackMap.html) described safepoint offsets in a 0.137.1 snapshot. This establishes an API concept only. (Gated by **E-02** and **E-03**.)
3. [LocalSet](https://docs.rs/tokio/latest/tokio/task/struct.LocalSet.html) supports same-thread tasks. Ordinary [spawn](https://docs.rs/tokio/latest/tokio/task/fn.spawn.html) requires Send and static lifetimes. [JoinSet](https://docs.rs/tokio/latest/tokio/task/struct.JoinSet.html) supports abort and drain. Started [blocking tasks](https://docs.rs/tokio/latest/tokio/task/fn.spawn_blocking.html) resist abort. (Gated by **E-05**.)
4. [Rust external blocks](https://doc.rust-lang.org/reference/items/external-blocks.html), [layout](https://doc.rust-lang.org/reference/type-layout.html), [FFI unwinding](https://doc.rust-lang.org/nomicon/ffi.html) and the [AMD64 psABI project](https://gitlab.com/x86-psABIs/x86-64-ABI) frame the contract. Compatibility remains untested. (Gated by **E-04**.)
5. [LSP 3.17 position definitions](https://github.com/microsoft/language-server-protocol/blob/gh-pages/_specifications/lsp/3.17/types/position.md) define UTF-16 units. Use that baseline and test negotiated encodings with supplementary characters. Incremental reuse remains contingent on clean-build equivalence.
6. Multicore heap isolation versus shared-heap GC migration trade-offs are deferred to [ADR 003](adr/003-multicore-heaps.md). (Gated by **E-06**.)

No production dependency or build change was authorized by this experiment.

## Upstream review

Consider [Reqwest](https://docs.rs/reqwest/latest/reqwest/) for clients, [Axum](https://docs.rs/axum/latest/axum/) for services, [Serde](https://serde.rs/) for binding serialization, [SQLx](https://docs.rs/sqlx/latest/sqlx/), [MongoDB](https://docs.rs/mongodb/latest/mongodb/) and [Redis](https://docs.rs/redis/latest/redis/) for storage, [Rustls](https://docs.rs/rustls/latest/rustls/) for TLS, [Tungstenite](https://docs.rs/tungstenite/latest/tungstenite/) for WebSocket protocol handling and individual [RustCrypto](https://github.com/RustCrypto) crates for reviewed primitives. This is a shortlist only. Compare runtime coupling, certificate providers, protocol limits, unsafe code, license graph, recent fixes, platform CI and security response before selecting any. Defer TOML, YAML, regex and image library choice to concrete requirements.

For Discord, periodically snapshot the [official API reference](https://docs.discord.com/developers/reference) and Twilight release metadata in a future approved workflow. Compare normalized routes, permissions, intents, payload fields, optionality and enum variants against a reviewed baseline. Flag removals, new requirements and changed behavior. Generate candidate models only from sufficiently precise schemas. Test recorded synthetic payloads, unknown variants, rate limits and reconnect behavior. Report source revisions, impact and diffs for human review. Keep a raw request path under the same authorization, redaction and rate limits. Require approval before external issue creation or publication.
