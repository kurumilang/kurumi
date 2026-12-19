# PA-B · Dependency security and redistribution

**2026-12-19 · PA-B accepted and completed by Niri (@notniri) after independent CONDITIONAL PASS.** Local evidence for 9c7b34914d0a7c30e3b3e49ceed449ddec02568f, with compiler sources unchanged from 9b6aa2d. No dependency changes. [PA-001 and PA-004](RELEASE.md#mandatory-release-gates) remain open. No release archive exists. This review covers the locked inputs and previously built development artifacts.

## PA-001 · Two lockfile checks

**Input.** Cargo.lock SHA-256 `1d9a322f8d1386c0ac289ae9aed97a0efa10e26edd13c79f53ff6525538e2265` matches HEAD, the working file and the owner's RustSec record. The OSV log names this file but does not bind its digest at scan time. All 45 registry archives matched both lock and isolated index checksums, with no yanks in that index. Four other packages are local. Keep the original evidence directories below intact outside build cleanup. The [evidence manifest](evidence/pa-b/SHA256SUMS) uses paths relative to target. It records observations, not signed attestations.

### RustSec · target/pa-b.uEXEb12f

Niri (@notniri) installed cargo-audit 0.23.0 in isolation after sandbox DNS failure. The install log, executable version and registry package agree. The [database checkout](https://github.com/RustSec/advisory-db/tree/5b2b7853b76ff541d8c5af72de0f8b919abed179) was clean at `5b2b7853b76ff541d8c5af72de0f8b919abed179` (2026-12-19T08:11:45+01:00). Initial scan recorded at 08:51:08 UTC that day. JSON revision and date fields are null. Retain the checkout and separate revision records.

| Run | Scope | Result |
|---|---|---|
| Owner initial | 1,662 advisories, 49 packages | Exit 0 but 21 yanked lookup errors. Incomplete. |
| Owner after reported isolated cargo fetch --locked | Same snapshot | Exit 0, empty stderr. No separate signed scan timestamp. |
| Local replay on database and index copies in target/pa-b-verify.3LHcDk | Same inputs, offline | Exit 0, empty stderr, byte-identical JSON. |

All three returned the [same report](evidence/pa-b/audit.json), zero vulnerabilities, warnings and ignores, no platform or severity filters. Retain [initial stderr](evidence/pa-b/audit.stderr). Reproduce with the recorded binary using `cargo-audit audit --db "$db" --no-fetch --file "$lock" --deny warnings --json` with the populated isolated CARGO_HOME. Exit status alone missed the initial errors.

### OSV · target/pa-b-osv.MIjh5X9m

Niri (@notniri) reports two successful SLSA verifications. One retained log shows a pass with the generic GitHub builder v2.1.0. The empty github-attestation.json supplies no evidence. Local inspection matched SHA-256 `8ef2f8645e489d8801cfa658c6e7baca2a51e8972170a09e80bedd4ccb768494` to binary.sha256 and the Linux amd64 subject in multiple.intoto.jsonl. The decoded bundle names google/osv-scanner, refs/tags/v2.8.0, goreleaser.yml and [5c1b03db](https://github.com/google/osv-scanner/commit/5c1b03db0f3b2748c69987dccbe5b360ed0135f7). Local Go build metadata matches both saved module inventories. The subsequent local cryptographic replay is recorded below.

**M2 · Independent offline replay.** The installed verifier CLI stopped on a TUF refresh DNS failure (verifier.log, exit 1). A local Go test used the same cached slsa-verifier v2.7.0 and sigstore-go v0.6.2 sources without changing their verification logic. Both module archives matched the verifier build record’s Go h1 digests and the non-test Go files matched the archives. The test pinned the existing host TUF root v16 (SHA-256 `27aea7e372aa7864065174f0661784fcf8b0e28b1dbfebeada31a0f1fb19167f`) and used valid cached metadata with WithForceCache. No fresh trust-root rotation or independent bootstrap from the older embedded root is claimed.

VerifyProvenanceBundle checked the signed envelope, certificate and bundled transparency evidence. The verifier’s verifyEnvAndCert checked the issuer, workflow, repository, v2.8.0 tag and binary digest. The exact builder and commit above matched. An all-zero subject digest failed. See review/replay.log and review/verifier-src/verifiers/internal/gha/replay_test.go. This is a separate cryptographic replay with a local trust anchor. It does not reconstruct a missing historical log or verify Kurumi release signatures.

The owner run exited 0 with [empty results](evidence/pa-b/osv-audit.json). Stderr reports one Cargo.lock extraction and 45 packages, consistent with registry scope. It contains no package list, query response, database identity, configuration or freshness evidence. The file timestamp (2026-12-19 09:00 UTC) dates the output only. Sandbox DNS could not resolve api.osv.dev. That first scan alone was inconclusive.

**Offline evidence gap closed for the December 19 PA-B snapshot.** Niri (@notniri) ran the isolated check under offline-verification.7HjhY9Nr. Local review verified all 39 checksums, the binary and lock digests, identical production lock bytes, raw reports and logs without rerunning scans. The manifest is anchored above. The original OSV scan did not record a lock digest. This follow-up did.

- [Database metadata](evidence/pa-b/osv-database-info.json) matches the [official archive](https://osv-vulnerabilities.storage.googleapis.com/crates.io/all.zip) response recorded with HTTP 200, generation 1797635915441637, 4,141,102 bytes and SHA-256 `dada9a256290c9c11833442e6f15e99914e29e48002baff273d7ea088fd32807`. Google Storage MD5 and ZIP CRC checks passed. Parsed 3,328 JSON entries. These are integrity checks, not signatures.
- Freshness accepted for this check. Last-Modified was 2026-12-18 23:18:35 UTC, 13.49 hours before completion at 2026-12-19 12:47:58 UTC. The newest record was modified at 23:11:22 UTC on December 18. A fresh download and recent contents support this assessment without establishing a permanent age threshold or complete upstream ingestion.
- [Owner results](evidence/pa-b/osv-verification.json) retain the original manual review flag. All three logs confirm local database loading. Independently comparing name/version multisets found 45/45 registry entries, excluding four workspace packages. Production and replay were byte-identical, exit 0 with no findings. The isolated hashbrown 0.15.0 fixture exited 1 with RUSTSEC-2024-0402 and GHSA-wwq9-3cpr-mm53 for the same issue. This corroborates RustSec without assuming independent advisory sources.

### Release policy and repeat procedure

Niri (@notniri) requires both scanners for each release. Neither enters Cargo.lock or ships. Use a credential-free, isolated environment, no exclusions, clean configuration and fresh official data. Record source, UTC times, binary provenance, exact commands, lock digest before and after, raw output, stderr, exit and all dispositions. Repeat at PA-F. Require a fresh RustSec revision and full registry checks. For [OSV offline mode](https://google.github.io/osv-scanner/usage/offline-mode/), use an empty cache and capture official database response metadata, modification date and SHA-256. Fail closed on stale, missing or partial data.

In a trusted terminal, set binary and lock to absolute paths and out to a fresh evidence directory. Use a clean working directory and a byte-identical Cargo.lock copy without project overrides. Record each exit separately, including failures.

```sh
export OSV_SCANNER_LOCAL_DB_CACHE_DIRECTORY="$out/cache"
"$binary" scan source --offline --download-offline-databases --all-packages \
  --format json -L "$lock" >"$out/download.json" 2>"$out/download.stderr"
"$binary" scan source --offline --all-packages --format json -L "$lock" \
  >"$out/replay.json" 2>"$out/replay.stderr"
```

Inspect the actual crates.io archive and its upstream timestamp (cache creation time is insufficient). Compare all 45 registry name/version pairs including build and inactive dependencies against both reports. Run a separate synthetic Cargo.lock with hashbrown 0.15.0 against the same cache and require RUSTSEC-2024-0402 or its alias. Never edit the production lock. A positive control tests matching, not freshness. Preserve omissions, warnings and tool errors for review.

### Scanner risk disposition

The same RustSec snapshot against the registry cargo-audit 0.23.0 **tool lock** returned exit 1, empty stderr, 363 packages, seven vulnerabilities, ten unsound warnings and four yanks. No flagged name/version pair occurs in Kurumi's lock. The archive and its extracted lock match. IDs below use RUSTSEC-2026 prefixes. These results concern the audit process.

| Tool input | Exposure and required handling |
|---|---|
| quinn-proto 0.11.18 (0523, 0524), quinn-udp 0.5.15 (0538) | QUIC stream, retry and receive issues. Absent from compilation log. Recheck if enabled. |
| serde_json 1.0.151 (0649, 0650, 0659) | RawValue validation and recursion paths require raw_value, absent from the default/std fingerprint. Malformed boolean map keys can violate UTF-8 invariants. No affected boolean-key decoder established. Only use reviewed inputs. |
| url 2.5.8 (0592) | Nested blob origin recursion. No such origin input identified for this fixed lock and database. |
| heapless 0.8.0 (0574–0582) | Map, queue, list, stack, deque and destruction invariants. Sole lock parent faster-hex built with alloc and std, excluding its non-alloc heapless fallback. |
| rustix 1.1.5 (0486) | Zero-length extended attribute queries can expose uninitialized data. No such calls established on this path. |
| pin-project-lite 0.2.17 and serde, serde_core, serde_derive 1.0.229 | All four yanks also flagged at installation. A yank alone provides no vulnerability diagnosis. Review replacements before reuse. |

Do not silently override the scanner lock. Require a reviewed patched tool build or independent disposition of residual exposure and owner acceptance before relying on it for publication. No applicable high or critical issue may be waived.

OSV-Scanner 2.8.0 (Go 1.27.3) processes lockfiles and database responses. Limit it to the frozen lock, bound time and storage, inspect [upstream advisories](https://github.com/google/osv-scanner/security) and Go fixes at candidate time. Provenance does not validate parser behavior or database availability. SLSA Verifier v2.7.0 (Go 1.27.5) consumes untrusted bundles and trust data. Its sigstore-go 0.6.2 falls within [GHSA-wqqc-jjcq-vfxm](https://github.com/advisories/GHSA-wqqc-jjcq-vfxm), but this certificate bundle uses no long-lived ExpiringKey. The earlier [unbounded loop](https://github.com/sigstore/sigstore-go/security/advisories/GHSA-cq38-jh5f-37mq) was patched in 0.6.1. Its x/net 0.34.0 predates [proxy](https://pkg.go.dev/vuln/GO-2025-3503) and [HTML](https://pkg.go.dev/vuln/GO-2025-3595) fixes. Avoid proxy credentials, untrusted endpoints and HTML inputs. Module presence does not prove affected calls.

Trust the reviewed host, official distribution roots and pinned verifier for this limited task. Require independent verification of the artifact digest, signer workflow, source and tag, and review material tool advisories. No recursive scanner chain. Neither Go inventory received exhaustive vulnerability or reachability analysis. No scanner receives publishing credentials.

### Trust decision for the recorded runs

The reports corroborate each other for the pinned inputs. The owner accepted the limited residual exposure for this frozen snapshot only. The exposure review found no demonstrated applicable critical or high issue in these runs. The scanner lock findings do not justify trusting arbitrary lockfiles, archives or network inputs. Local symbol inspection of cargo-audit showed ordinary boolean deserialization but no named boolean map-key, RawValue, URL origin or extended-attribute path. The verifier contains certificate identity checks and Go standard-library proxy code. No standalone x/net HTML or proxy implementation was identified by symbol name. Inlining and indirect calls limit these checks.

For release use, isolate downloads from offline analysis, provide only verified inputs and no credentials, compare exact coverage and preserve the control. Require independent review of the retained OSV provenance and RustSec replay. Either use an approved remediated scanner build or document why each residual tool risk is inapplicable or sufficiently bounded for these inputs. Niri (@notniri) must explicitly accept any lesser residual risk. An applicable critical or high issue, evidence of tampering, unreviewed tool replacement or failed coverage blocks reliance. Repeat with fresh data on the final candidate.

**M1 · Actual exposure.** The recorded RustSec replay used a local lock and copies of the database and registry index with offline mode and no fetch. The owner's initial installation, index population and database download did have network exposure. cargo-audit writes JSON reports. Its RustSec 0.34.0 cached_index path also reads yanked metadata through tame-index 0.26.3. That parser decodes IndexVersion from JSON with string-keyed feature maps and a boolean value for yanked. No boolean map key was found there. RawValue was disabled. No nested blob origin operation or zero-length xattr query was identified on the recorded path. This is targeted source and build evidence, not whole-program reachability proof. OSV processed downloaded ZIP and JSON data even in offline mode. Control success cannot rule out malicious data or correlated omissions. Isolated caches do not prove OS-level isolation, absence of credentials during owner runs or safety of installed tooling.

### Targeted checks only

- [RUSTSEC-2021-0067](https://rustsec.org/advisories/RUSTSEC-2021-0067.html) concerns Cranelift x64 miscompilation. The patched range starts at 0.73.1 and includes locked cranelift-codegen 0.138.1.
- [RUSTSEC-2024-0402](https://rustsec.org/advisories/RUSTSEC-2024-0402.html) affects hashbrown 0.15.0 Borsh serialization. Neither locked version (0.16.1, 0.17.2) nor the observed standard library version (0.17.1) matches.
- The upstream [branch](https://github.com/bytecodealliance/wasmtime/security/advisories/GHSA-wpp4-fx5c-2pjv) and [spill offset](https://github.com/bytecodealliance/wasmtime/security/advisories/GHSA-grwg-pjfq-cww7) fixes list Wasmtime 51.0.1 as patched. Kurumi uses Cranelift directly. Preserve the exact crate and source revision in any applicability decision. A Wasmtime version comparison alone cannot clear its backend.

## Locked graph

Local Cargo 1.100.1 metadata and tree used `--locked --offline` on x86_64-unknown-linux-gnu. The workspace has four local packages. The native crate directly pins cranelift-codegen, cranelift-frontend, cranelift-module and cranelift-object to 0.138.1. The resolved codegen features were gimli, std, unwind and x86. The object dependency also enables non-ELF writers. They confer no platform support.

- All 45 registry archive SHA-256 digests matched Cargo.lock. The experiment locks have the same registry tuples. Neither experiment was run. Compared cached manifests, build.rs files, license texts and libm Rust sources against those archives. Checksums establish agreement with this lock only.
- The workspace normal and build tree contains 37 distinct registry packages. Eight additional locked packages remain in audit scope: proc-macro2, quote, serde, serde_core, serde_derive, stable_deref_trait, syn and unicode-ident. The only locked external proc macro, serde_derive, was absent from this active tree.
- Eight active registry packages contain build.rs: anyhow, cranelift-assembler-x64, cranelift-codegen, cranelift-isle, crc32fast, libm, target-lexicon and wasmtime-internal-core. Spot checks found compiler probes, code generation and a Git revision query. Kurumi's native build script invokes rustc directly. Treat build inputs as executable and isolate builds. This inventory is not a full source audit.
- The [notice inventory](DEPENDENCIES.md) covers 17 Apache-2.0 WITH LLVM-exception, 24 Apache/MIT alternatives including fnv, plus one each of MIT, Zlib, Unlicense OR MIT, and Apache/MIT with Unicode-3.0. No NOTICE file was found in the 45 archives. Eleven LLVM-exception packages ship identical LICENSE files. Six declare the same SPDX expression without a bundled LICENSE: cranelift-assembler-x64, cranelift-assembler-x64-meta, cranelift-bitset, cranelift-isle, cranelift-srcgen and wasmtime-internal-core. All 14 Cranelift packages and wasmtime-internal-core report source revision af889753ac9218cb98eb0ed3ffd5e26ee8650c3e. The untruncated Git tree at this revision contains no NOTICE path. Its LICENSE blob ID matches the downloaded file, identical to the bundled cranelift-codegen license. Recheck if the source changes.

### Embedded and native exposure

The runtime build invokes rustc outside Cargo dependency resolution. Comparing the ten observed library crate names below with the pinned RustSec crates directory found only the hashbrown record above. The separate rust/std records have patch thresholds through 1.58.1. This is a name and version screen, not coverage of current Rust, LLVM, builtins or distribution patches. Review [Rust security announcements](https://blog.rust-lang.org/tags/security/) and the exact builder sources before freezing inputs.

### Upstream reconciliation · 2026-12-19

Niri (@notniri) collected target/pa-b-links.IgtEJJj6/upstream.t29mxkxz (exit 1). Checked all 41 manifest entries, all 31 successful response digests, six archived PKGBUILDs against their separate downloads and signed package .BUILDINFO hashes, and the local patch digests below. No recipe was executed. Source provenance is anchored to those packages, without an independent rebuild.

All seven owner host reports show exit 0 and zero altered files. The sole reported backup differences concern /etc/locale.gen. This resolves the sandbox ownership discrepancy for those host checks. It does not authenticate the host. All seven installed versions match stable Arch tracker entries. Across package issue rows, 71 were Fixed and three Not affected. Empty lists do not establish security coverage. The tracker is a distribution snapshot, not a full upstream vulnerability assessment.

| Component | Evidence and exposure |
|---|---|
| [Rust](https://security.archlinux.org/package/rust) 1:1.100.1-2 | 11 fixed, one not affected. The older -1 probe is historical. Both recipes have eight checked patches each, affecting bootstrap and compiler targets, including LLD selection. None patches library sources. Both x86-64 bootstrap configurations select system compiler-rt. |
| [GCC](https://security.archlinux.org/package/gcc) and [libgcc](https://security.archlinux.org/package/libgcc) 16.2.1+r23+gd564253eb6c8-1 | No listed issues. Two patches cover Ada reproducibility and x86 tuning. No direct patch to the inspected runtime sources. |
| [binutils](https://security.archlinux.org/package/binutils) 2.47-4 | 40 fixed. The recipe changes development mode and applies the gold configuration patch. The second verified patch for fat IR stripping is listed but no application was found in prepare. The signed package header lacks the patch’s is_strip_input field. In review/fat-ir, GCC -c -g -O2 -flto -ffat-lto-objects produced a single test object, also placed in a deterministic archive. Installed strip --strip-debug --enable-deterministic-archives removed .debug_info and retained 15 .gnu.lto_ sections in each. No explicit fat-LTO strip step occurs in the reviewed Kurumi link commands. This reconciles the observed behavior without claiming patch application, general LTO correctness or upstream coverage. |
| [glibc](https://security.archlinux.org/package/glibc) 2.44+r95+ga19add984c22-1 | 20 fixed, two not affected. Verified 15 packaging inputs. No startup source patch found. The recipe adjusts test flags and skips tests. No independent libc test claim. |
| [lld](https://security.archlinux.org/package/lld) and [llvm-libs](https://security.archlinux.org/package/llvm-libs) 23.1.7-3 | No listed issues. The -4 entries were testing packages. Verified five patches to Clang, libc++ and LLVM integration. The recipe also edits LLD build configuration. Build tools are separate from embedded runtime objects. |

**glibc evidence complete for the local probe.** The initial mirror returned HTTP 422. Niri (@notniri) retrieved [the full Sourceware commit](https://forge.sourceware.org/glibc/glibc-mirror/commit/a19add984c222ca8da3a788990126a05e358b97f) in glibc-verification.DVnHPC1q. Verified 10/10 manifest entries, FETCH_HEAD against the signed recipe pin, full Git object checks on that shallow commit, and all four exported blob IDs. No upstream signature verification is implied. COPYING.LIB is a symlink. Its target COPYING.LESSERv2, blob f6683e74e0f0130f246dbf7054f4cacc88ca84b0, supplies the [license text](LICENSE-LGPL-2.1.txt).

The x86-64 start.S, crti.S, crtn.S and csu/abi-note.c contain explicit additional linking permission. csu/Makefile also puts init.o into Scrt1.o. csu/init.c lacks that exception. Its four-byte _IO_stdin_used symbol is present in the startup object but absent from the mapped compiler and both application probes. Application maps discard its .rodata.cst4 input. The ABI note survives. Do not extend the exception to all of Scrt1.o. The reviewed sysdep and libc-symbols headers have LGPL terms. Check retained contributions and section 5 header use again on the final build. Section 6(b) depends on user replacement of a compatible shared library and the applicable distribution terms. The maps alone do not establish legal compliance.

### Signed package and link evidence · target/pa-b-links.IgtEJJj6

Local gpgv checked eight cached Arch packages against the installed archlinux-keyring 20261204-1. Both Rust releases above, GCC, libgcc, glibc, binutils, lld and llvm-libs (both 23.1.7-3) had valid signatures. No signing or primary fingerprint appeared in the local revocation list. This trusts the installed keyring. After decoding its armored format, the successful checks are in *.valid. The initial direct keyring read failed. Signed .MTREE digests for current regular files matched apart from /etc/locale.gen, a host configuration file. Excluded archive-only .BUILDINFO and .PKGINFO. This does not establish ownership, current revocation status or source reproducibility.

The [link manifest](evidence/pa-b/link-evidence.sha256) is relative to that evidence directory. The compiler map came from `cargo rustc --release --locked --offline --target-dir "$out/build" -p kurumi --bin kurumi -- -C link-arg=-Wl,-Map="$out/compiler.map"`. The isolated Rust -2 CLI embeds the entire new archive. Both the prior -1 and new -2 archives have 479 objects each. In each case 477 match corresponding signed-package rlib members byte for byte. The two remaining members are Kurumi runtime and Rust-generated allocator glue. The signed Rust library copyright files match across revisions. Vendor paths still identify the same ten versions. Do not interchange the two binaries or library digests.

Copied program.o and support.c during the original release build of examples/factorial.krm. Relinked using the CLI flags plus a linker map with each matching archive. Each result matched its own normal CLI output byte for byte and printed `Merhaba, dünya!`. The two toolchain builds differ. Rebuild and retest downstream copies after static runtime fixes. Host updates only replace shared components. The probe verifies local component selection only.

| Map | Observed contributions |
|---|---|
| compiler.map (Rust -2) | Rust libraries, Cranelift and Kurumi, five startup objects, dynamic libgcc_s, libc and loader per ELF. No libgcc.a, libgcc_eh.a or libc_nonshared.a members identified. |
| application.map (-1), current/application.map (-2) | Both include 13 runtime archive members with nonzero contributions, C support, program object, five startup objects and libgcc_eh.a members unwind-dw2.o and unwind-dw2-fde-dip.o. No contributing libgcc.a or libc_nonshared.a member identified. Only libc and loader in DT_NEEDED. LOAD directives alone do not establish inclusion. |

## PA-004 · Redistribution boundaries

**Source.** Include Kurumi's MIT and Apache texts, Cargo.lock and the notice set. Distinguish referenced crates from copied sources. If vendoring, preserve source headers, modification notices and applicable NOTICE material under [Apache section 4](https://www.apache.org/licenses/LICENSE-2.0). Do not treat the [LLVM exception](https://llvm.org/LICENSE.txt) as a general exemption for redistribution of a compiler. The notices now include libm's two FreeBSD exp2 sources, four Sun notice variants, the CORE-MATH cbrt attribution and the distinct Unicode grants for unicode-ident and Rust core. Preserve [Unicode notices](https://www.unicode.org/license.txt) with the data or associated documentation.

**Compiler binary.** The earlier -1 CLI SHA-256 is `db0ae090bff849a23c7d13f9e5a9a62e06a63f54840c85a9b5284a4295cf1fce`. Its dynamic dependencies include libc, the loader and libgcc_s. The full 23,260,182-byte libkurumi.a (SHA-256 `444cb17b0ad98f2b4293e8baf59509bfd745a5ecf8bd1a50c6e47497fb674323`) matched the CLI bytes at offset 382545. All 479 archive members travel with this compiler, including otherwise unused members. See [native build](../crates/native/build.rs) and [Rust staticlib](https://doc.rust-lang.org/reference/linkage.html).

**M5 · Distribution source.** Both signed Arch recipe records pin the same rustc-1.100.1-src.tar.xz. The owner supplied the archive. Its SHA-256 is `0478d9d8c0e462dfc51bc277c77dab80de8f93d83a39ad8f258bf92e6678a5ad`. Verified BLAKE2b against both recipes and git-commit-hash against 20ddd01716a87c0fcf06ae4752d85a4abc15bcdf. The distribution library lock, compiler_builtins manifest and Rust MIT text match the collected upstream copies. All ten external library versions and package checksums matched the distribution lock. Every listed vendor file matched its recorded digest (756 files total), with no additional payload files. The checks are preserved in `review/verify-source.py` and `review/rust-source.log`.

For libc 0.2.189 the distribution lock and vendor manifest both match the registry archive SHA-256 `3eaf3ede3fee6db1a4c2ee091bf8a8b4dccdc6d17f656fb07896ee72867612f2`. The initial strict set comparison found a single registry-only .gitignore. After checking that exact difference, all 403 distributed files, including the build script and both license texts, matched the registry bytes. No recipe patch targeted these vendor files. This closes distribution-source identification without claiming an independent Rust rebuild.

**Generated executables.** Distributing a program does not normally redistribute the Cranelift compiler. Review the Kurumi runtime, linked Rust objects, C support, startup objects, user dependencies and notices independently. The prior sample with SHA-256 `fad091f4c5eec873b659ec1a8242249af0175affadce9ec7c5cb838c62e56cc4` needs libc and the loader dynamically. [Linking](../crates/cli/src/build.rs) requests static libgcc. The sample defines _Unwind_RaiseException, _Unwind_Resume and __register_frame_info, also present in GCC 16.2.1 libgcc_eh.a members unwind-dw2.o and unwind-dw2-fde-dip.o. That sample had only symbol evidence. The separate factorial probes above confirm both members in their own maps.

### License and provenance conclusions

- The [compiler_builtins manifest](https://github.com/rust-lang/rust/blob/20ddd01716a87c0fcf06ae4752d85a4abc15bcdf/library/compiler-builtins/compiler-builtins/Cargo.toml) requires MIT **and** Apache-2.0 with LLVM exception plus a dual-license choice. Retain both texts.
- **Local compiler-rt provenance closed.** Arch Rust 1:1.100.1-1 and -2 record compiler-rt 23.1.5-1 and 23.1.7-2 respectively. The earlier 23.1.7-3 member comparison was corroboration only. Niri (@notniri) supplied the exact -2 archive and signature. All 11 manifest digests passed. Local gpgv replay using archlinux-keyring 20261204-1 returned VALIDSIG for `2191B89431BAC0A8B96DE93D244740D17C7FD0EC`, absent from that local revocation list. No live revocation check is implied.
- The signed x86_64 package SHA-256 is `cae5d31e4379fa8b78c9f23e9c546577dd093d1863564257744772693ac03f16`. Re-extracted .PKGINFO and .BUILDINFO fields match the saved records. The LLVM recipe digest in recipe.txt identifies the build, distinct from the later -3 recipe. All 173 unique members of the signed builtins archive occur once and match byte for byte in current/libkurumi.a, itself embedded intact in build/release/kurumi. The signed LICENSE matches [the retained text](LICENSE-compiler-rt.txt). This verifies the distributed inputs observed locally, not an independent source rebuild.
- GCC commit d564253eb6c859e266d3cae18e82fb4db9a88316 matches the signed recipe. All four inspected files carry the GCC Runtime Library Exception 3.1. COPYING.RUNTIME matches the installed exception. The observed flow consumes native Cranelift objects alongside GCC-compiled C and Rust objects. No GCC IR transformation by Kurumi was identified. Evidence supports further review of the independent-module and eligible-compilation conditions. It does not extend the exception to glibc or unrelated code.

### DeepSeek review disposition

DeepSeek reported CONDITIONAL PASS with six MEDIUM and four LOW findings and no newly confirmed CRITICAL or HIGH findings. Niri (@notniri) accepted the targeted independent re-review and satisfied the two PA-B owner conditions on 2026-12-19. The verdict remains conditional in the review record.

| ID | Disposition | Evidence or next decision |
|---|---|---|
| M1 | Accepted with limits | Niri (@notniri) accepted the frozen snapshot only, including the scanner lock’s 7 vulnerabilities, 10 unsound warnings, 4 yanks and network exposure limitations. This establishes neither scanner safety nor complete reachability. No applicable HIGH or CRITICAL finding is waived. |
| M2 | Resolved | Independent offline SLSA verification and wrong-digest control above. |
| M3 | Scope accepted | Niri (@notniri) accepted signed package provenance, source reconciliation, link maps and the focused Fat-LTO check for PA-B. The listed binutils patch is not credited as applied. No independent upstream rebuild, general LTO correctness, comprehensive glibc testing or complete upstream security coverage is claimed. |
| M4 | Deferred to PA-D, confirm PA-F | Obtain qualified interpretation of GCC eligibility, startup exceptions, shared-library replacement and source duties before distribution. Owner approval cannot waive terms. |
| M5 | Resolved | Exact distribution archive, ten vendor manifests and direct libc comparison. |
| M6 | Deferred to PA-D and PA-F | Reconcile packaged contents at PA-D. Refresh both scans and independently verify the frozen candidate at PA-F. |
| L1 | Resolved | Null RustSec JSON fields retained. Use revision.txt, database-date.txt, pinned checkout and replay. |
| L2 | Resolved | Subsequent offline OSV evidence binds the lock digest. Earlier report remains unbound. |
| L3 | Deferred to PA-F | Preserve unsigned observation records. Verify signed candidate artifacts and manifest under PA-006. |
| L4 | Resolved locally | Complete external copy checked before build cleanup. Keep both sets until durable archival. |

**PA-B complete.** Acceptance covers the audit and preliminary notice inventory only. PA-001 and PA-004 remain open. This phase cannot authorize a release. Under the [release contract](RELEASE.md), KRM-005 and the existing HIGH KRM-006 and KRM-007 stay open. Final-candidate independent tests and Alpha-only owner acceptance remain mandatory. Neither future async nor foreign boundaries are cleared.

### Independent review handoff

Review the PA-B evidence and preliminary redistribution inventory against the [release contract](RELEASE.md). No publication approval has been granted. The [manifest](evidence/pa-b/SHA256SUMS) is relative to target/. The owner-private evidence root is ~/.local/share/kurumi-evidence/pa-b.AszCbqns/. All five pa-b* directories, including pa-b-audit, were copied under its target/ and compared recursively without dereferencing symlinks. The copied manifest and link manifest passed there. New evidence lives under its review/ directory. Verify review/SHA256SUMS there against [the recorded digest](evidence/pa-b/review.sha256) from the evidence root. These local records are unsigned. The copy protects against cargo clean, not loss of this host. Preserve these local directories before cleaning builds. They are not release payloads. Check the manifest from target/ and the nested SHA256SUMS or link-evidence.sha256 files from their own directories.

| Location under target/ | Review priority |
|---|---|
| pa-b.uEXEb12f/ and pa-b-verify.3LHcDk/ | Initial stderr, successful recheck, db revision, workspace.json versus scanner.json and tool-only advisory dispositions |
| pa-b-osv.MIjh5X9m/ and its offline-verification.7HjhY9Nr/ | Binary and SLSA evidence, database headers and ZIP, exact coverage, replay and control |
| pa-b-links.IgtEJJj6/ | Package signatures and digests, compiler.map, application.map and current/application.map, both runtime archives |
| pa-b-links.IgtEJJj6/upstream.t29mxkxz/ and pa-b-links.IgtEJJj6/glibc-verification.DVnHPC1q/ | Signed recipe digests, patches, tracker data, original 422 and pinned Sourceware replacement including COPYING.LESSERv2 |
| pa-b-links.IgtEJJj6/rt-check/ and pa-b-links.IgtEJJj6/rt2.4PwvtAIJ/ | Historical comparison and exact signed -2 package, builtins.a, members.txt and LICENSE. Verify the signature with a trusted keyring rather than trusting a saved status alone. |

### Remaining release requirements

- **PA-001 open.** At PA-F repeat cargo-audit with fresh RustSec data and OSV-Scanner with fresh OSV data against the frozen candidate. Use remediated tools where feasible. Verify tool provenance, exposure, controls, coverage and results independently. M1 does not carry forward. Resolve applicable HIGH or CRITICAL findings and request explicit acceptance of any lesser residual risks.
- **PA-004 open.** Review signed inputs, patches, archive membership, startup contributions, GCC eligibility and the glibc section 6(b) route against the notice draft. Resolve uncertain legal interpretations with qualified review. Confirm replacement rights, no incompatible license restrictions, applicable source obligations and separate downstream guidance. Reconcile actual archives, link maps and license files at PA-D and PA-F. No system libraries are proposed for bundling.

The owner approves residual risk and release progression separately. Neither a clean scan nor owner acceptance replaces license compliance.
