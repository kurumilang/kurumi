# Distribution inventory · 0.1.0-alpha.1

## Current development checkout

Run `python3 -B tools/release/dependency_inventory.py` from a checkout with both locked Cargo dependency sets cached. The JSON report lists registry packages selected by Cargo metadata for Linux x86-64 GNU, checks each cached crate against the corresponding lockfile and identifies license, copyright and notice files by name. It covers the main workspace, including bridges, and the separate manager. It does not decide which objects survive linking or which terms apply to a distribution.

Review packages without a standalone license file and reconcile actual artifacts with their upstream notices before distribution. The historical tables below describe an earlier graph and cannot establish clearance for the current checkout.

## Historical compiler snapshot

Linux x86-64 GNU. Draft for the [notice index](../THIRD-PARTY-NOTICES.md). The compiler registry set has 45 distinct name/version pairs. The separate manager lock has 13 entries, including two shared pairs. All 45 archive digests and normalized Cargo.toml identities matched the lock. The four local packages kurumi, kurumi-compiler, kurumi-native and kurumi-runtime inherit MIT OR Apache-2.0.

## Registry

Roles come from the Linux workspace normal graph and its union with build edges, locked and offline. **normal** (32) means reachable on a normal edge path, including packages that also serve generators. **build** (5) means build-only reachability. Review their generated output separately. **inactive** (8) means locked but absent from both graphs for this configuration. Reachability cannot identify surviving machine code after linking. The package file column reports archive license filenames. Six declarations have no standalone license file. Retain the common terms and confirm any extra upstream attributions for these exact versions. No separate NOTICE file was found in the 45 archives.

| Key | Proposed treatment |
|---|---|
| A | Choose Apache-2.0 under the dual grant. The fnv slash spelling is legacy. Keep license and applicable attribution and change notices. |
| L | Apache-2.0 WITH LLVM-exception. Keep both texts. Do not assume an exception for all generated code. |
| M | MIT. Keep copyright and permission text. Choose MIT for memchr. Preserve libm's additional notices. |
| Z | Zlib. Retain source notice and mark altered sources. |
| U | Choose Apache-2.0 plus Unicode-3.0. Keep Unicode attribution even though this crate is inactive. Rust core has separate Unicode notices. |

| Package | Version | Role | Declared license | Key | Archive license files |
|---|---|---|---|---|---|
| allocator-api2 | 0.2.22 | normal | MIT OR Apache-2.0 | A | LICENSE-APACHE, LICENSE-MIT |
| anyhow | 1.0.105 | normal | MIT OR Apache-2.0 | A | LICENSE-APACHE, LICENSE-MIT |
| arbitrary | 1.5.0 | normal | MIT OR Apache-2.0 | A | LICENSE-APACHE, LICENSE-MIT |
| bumpalo | 3.20.4 | normal | MIT OR Apache-2.0 | A | LICENSE-APACHE, LICENSE-MIT |
| cfg-if | 1.0.5 | normal | MIT OR Apache-2.0 | A | LICENSE-APACHE, LICENSE-MIT |
| cranelift-assembler-x64 | 0.138.1 | normal | Apache-2.0 WITH LLVM-exception | L | manifest only |
| cranelift-assembler-x64-meta | 0.138.1 | build | Apache-2.0 WITH LLVM-exception | L | manifest only |
| cranelift-bforest | 0.138.1 | normal | Apache-2.0 WITH LLVM-exception | L | LICENSE |
| cranelift-bitset | 0.138.1 | normal | Apache-2.0 WITH LLVM-exception | L | manifest only |
| cranelift-codegen | 0.138.1 | normal | Apache-2.0 WITH LLVM-exception | L | LICENSE |
| cranelift-codegen-meta | 0.138.1 | build | Apache-2.0 WITH LLVM-exception | L | LICENSE |
| cranelift-codegen-shared | 0.138.1 | normal | Apache-2.0 WITH LLVM-exception | L | LICENSE |
| cranelift-control | 0.138.1 | normal | Apache-2.0 WITH LLVM-exception | L | LICENSE |
| cranelift-entity | 0.138.1 | normal | Apache-2.0 WITH LLVM-exception | L | LICENSE |
| cranelift-frontend | 0.138.1 | normal | Apache-2.0 WITH LLVM-exception | L | LICENSE |
| cranelift-isle | 0.138.1 | build | Apache-2.0 WITH LLVM-exception | L | manifest only |
| cranelift-module | 0.138.1 | normal | Apache-2.0 WITH LLVM-exception | L | LICENSE |
| cranelift-object | 0.138.1 | normal | Apache-2.0 WITH LLVM-exception | L | LICENSE |
| cranelift-srcgen | 0.138.1 | build | Apache-2.0 WITH LLVM-exception | L | manifest only |
| crc32fast | 1.5.6 | normal | MIT OR Apache-2.0 | A | LICENSE-APACHE, LICENSE-MIT |
| equivalent | 1.0.3 | normal | Apache-2.0 OR MIT | A | LICENSE-APACHE, LICENSE-MIT |
| fnv | 1.0.7 | normal | Apache-2.0 / MIT | A | LICENSE-APACHE, LICENSE-MIT |
| foldhash | 0.2.0 | normal | Zlib | Z | LICENSE |
| gimli | 0.33.0 | normal | MIT OR Apache-2.0 | A | LICENSE-APACHE, LICENSE-MIT |
| hashbrown | 0.16.1 | normal | MIT OR Apache-2.0 | A | LICENSE-APACHE, LICENSE-MIT |
| hashbrown | 0.17.2 | normal | MIT OR Apache-2.0 | A | LICENSE-APACHE, LICENSE-MIT |
| heck | 0.5.0 | build | MIT OR Apache-2.0 | A | LICENSE-APACHE, LICENSE-MIT |
| indexmap | 2.15.0 | normal | Apache-2.0 OR MIT | A | LICENSE-APACHE, LICENSE-MIT |
| libm | 0.2.16 | normal | MIT | M | LICENSE.txt |
| log | 0.4.35 | normal | MIT OR Apache-2.0 | A | LICENSE-APACHE, LICENSE-MIT |
| memchr | 2.8.4 | normal | Unlicense OR MIT | M | COPYING, LICENSE-MIT, UNLICENSE |
| object | 0.40.0 | normal | Apache-2.0 OR MIT | A | LICENSE-APACHE, LICENSE-MIT |
| proc-macro2 | 1.0.107 | inactive | MIT OR Apache-2.0 | A | LICENSE-APACHE, LICENSE-MIT |
| quote | 1.0.47 | inactive | MIT OR Apache-2.0 | A | LICENSE-APACHE, LICENSE-MIT |
| regalloc2 | 0.15.4 | normal | Apache-2.0 WITH LLVM-exception | L | LICENSE |
| rustc-hash | 2.1.4 | normal | Apache-2.0 OR MIT | A | LICENSE-APACHE, LICENSE-MIT |
| serde | 1.0.230 | inactive | MIT OR Apache-2.0 | A | LICENSE-APACHE, LICENSE-MIT |
| serde_core | 1.0.230 | inactive | MIT OR Apache-2.0 | A | LICENSE-APACHE, LICENSE-MIT |
| serde_derive | 1.0.230 | inactive | MIT OR Apache-2.0 | A | LICENSE-APACHE, LICENSE-MIT |
| smallvec | 1.16.6 | normal | MIT OR Apache-2.0 | A | LICENSE-APACHE, LICENSE-MIT |
| stable_deref_trait | 1.2.1 | inactive | MIT OR Apache-2.0 | A | LICENSE-APACHE, LICENSE-MIT |
| syn | 3.0.10 | inactive | MIT OR Apache-2.0 | A | LICENSE-APACHE, LICENSE-MIT |
| target-lexicon | 0.13.6 | normal | Apache-2.0 WITH LLVM-exception | L | LICENSE |
| unicode-ident | 1.0.27 | inactive | (MIT OR Apache-2.0) AND Unicode-3.0 | U | LICENSE-APACHE, LICENSE-MIT, LICENSE-UNICODE |
| wasmtime-internal-core | 51.0.1 | normal | Apache-2.0 WITH LLVM-exception | L | manifest only |

## Native boundaries

The historical PA-C table below covers the Ubuntu 22.04 compiler and 14 Ubuntu-produced programs. For the accepted Alpha compiler, the two PA-F maps each selected the same 130 members. All 337 runtime archive entries matched the reviewed inventory. Of these, 335 matched Rust rlibs, including 317 compiler_builtins objects. Generated programs also selected unwind-dw2.o and unwind-dw2-fde-dip.o from libgcc_eh.a. Check the actual release hashes and per-output maps before carrying these observations forward.

Kurumiup, kurumi-manual and kurumi-launch use the independent manager graph. The [installation notices](../THIRD-PARTY-NOTICES.md#installation-tools) carry the selected MIT texts and upstream COPYRIGHT records. Before distribution, map the actual linked members from both builds of each executable, including Rust libraries and native startup code. Keep legal decisions on runtime exceptions, glibc linking and downstream use separate from technical inventory checks.

| Component | Use and redistribution boundary |
|---|---|
| Rust 1.100.1, Cargo and LLVM tools | Build tools remain outside both archives. The [Rust library report](../licenses/Rust-1.100.1-library.html) covers code that can be incorporated into binaries. Select Apache where offered and retain additional mandatory terms. |
| Cranelift 0.138.1 | Compiler backend and build generators. Generated machine instructions alone do not demonstrate inclusion of the backend. Review copied templates, support material and generated tables separately. |
| Kurumi runtime and C support | Compiler embeds libkurumi.a and support.c. Programs link selected Rust members and compile the C support on the user's host. Original Kurumi portions carry the project dual grant. |
| Rust stdlib and builtins | Of 337 embedded archive objects, 335 matched objects in the pinned Rust rlibs by SHA-256, including 317 in compiler_builtins. Two libkurumi objects had no rlib match. Preserve the library notices, compiler-rt terms and LLVM exception. An rlib match identifies an input, not which members survive a later application link. |
| GCC 11.4 and binutils 2.38 | External tools. No standalone distribution of GCC, ld, ar or their sources. Review copied headers, inline material and startup contributions independently of tool use. |
| GCC startup and static libraries | GCC 11 crtbeginS.o and crtendS.o, libgcc.a and libgcc_eh.a are recorded inputs. All 14 applications contain defined unwind and frame registration symbols and no dynamic libgcc dependency. Confirm selected members and exception coverage by exact link map and source. |
| Dynamic libgcc | Compiler needs libgcc_s.so.1. Ubuntu libgcc-s1 is 12.3.0-1ubuntu1~22.04.5, distinct from libgcc-11-dev 11.4.0-1ubuntu1~22.04.5. No standalone shared object in either draft list. |
| glibc and sysroot | Compiler and 14 applications need libc.so.6 and ld-linux-x86-64.so.2. Ubuntu libc6 and libc6-dev are 2.35-0ubuntu3.19. Scrt1.o, crti.o, crtn.o and the libc.so linker script are recorded inputs. Check any libc_nonshared.a members and startup exceptions separately. Do not ship development archives, system headers or the sysroot. |

## Distribution holds

1. For the selected permissive grants, retain the [notice set](../THIRD-PARTY-NOTICES.md) and comply with source attribution and change requirements. These grants alone impose no general corresponding-source offer. Reconcile upstream files, generated material, static objects and actual package contents before shipping.
2. Obtain qualified review of [GCC exception 3.1](../licenses/GCC-exception-3.1.txt) for each covered runtime file and the entire compilation path, including Rust, Cranelift, C and the final link. If unavailable, stop and assess GPL compatibility, downstream rights, GPLv3 sections 5–6 and the required Corresponding Source including scripts, or replace affected components before shipment. A notice alone cannot satisfy that route.
3. Confirm [LGPL 2.1 sections 5–6](LICENSE-LGPL-2.1.txt), including the replaceable shared-library mechanism under 6(b), modification and reverse-engineering rights, and precise startup permissions. If 6(b) does not apply, evaluate another valid route such as 6(a), including library source and the materials needed to relink with a modified library. Separately distributing covered libraries or modifications can require corresponding source under sections 2 and 4. No shared-library bundle is proposed.
4. Require exact final link evidence and independent package reconciliation. The PA-B Arch startup and compiler-rt observations cannot establish Ubuntu object permissions. Repeat this analysis for any changed program producer. No legal clearance, source offer or publication authorization is implied.

## PA-004 review report

**Open · 2026-12-21.** Technical evidence only. Obtain qualified written disposition for each distribution route. Public source visibility is itself a disclosure decision. Address source rights before visibility, even if binaries are withheld. No conclusion here grants legal acceptance.

| Scope and sources | Open question | Required disposition before distribution |
|---|---|---|
| [Project license](../LICENSE), [notice draft](../THIRD-PARTY-NOTICES.md), [Apache 2.0 §4](https://www.apache.org/licenses/LICENSE-2.0) | Are all contributions, examples, vendored texts, branding and generated files authorized for the proposed grants? | Document provenance and chosen grant per included component. Preserve required copyrights, permissions, license copies, modification notices, attribution and applicable NOTICE material. Reconcile source archive and public history separately. |
| [Wasmtime release](https://github.com/bytecodealliance/wasmtime/releases/tag/v51.0.1), [LLVM exception](https://spdx.org/licenses/LLVM-exception.html), [upstream tree](https://github.com/bytecodealliance/wasmtime/tree/af889753ac9218cb98eb0ed3ffd5e26ee8650c3e) | Does the exact revision cover the six manifest-only cases and copied generator output? | Use the recorded comparison at af889753ac9218cb98eb0ed3ffd5e26ee8650c3e. Check applicable attribution and change notices against the actual delivered bytes. Record applicable text and scope for each row. Do not infer coverage from main or apply the exception to every linked library. |
| [Rust library report](../licenses/Rust-1.100.1-library.html), [manager notices](../THIRD-PARTY-NOTICES.md#installation-tools) | Which compiler, manager, manual helper, launcher and generated application bytes contain Rust std, compiler_builtins, compiler-rt, Cranelift tables or support code? | Reconcile both workspaces by target and enabled feature, including 45 compiler and 13 manager registry rows. Distinguish build-only tools from copied material. Map archive members and static contributions to notices for each product, embedded runtime and downstream executables. Provide downstream redistribution guidance. |
| [GCC explanation](https://gcc.gnu.org/onlinedocs/libstdc++/manual/license.html), [exception 3.1](https://spdx.org/licenses/GCC-exception-3.1.html), [Ubuntu notices](../licenses/Ubuntu-gcc-11-base.txt) | Do individual crtbegin/crtend, libgcc and unwind objects carry the exception? Are modules independent and all relevant compilation steps eligible, including the mixed Rust, Cranelift, C and linker path? | Obtain exact versioned source headers and selected members from both maps. Record the legal basis per object. If exception coverage fails, block and evaluate GPL compatibility, license texts, downstream rights, Corresponding Source and build scripts, or replace the affected material. |
| [GNU LGPL 2.1 §§5–6](https://spdx.org/licenses/LGPL-2.1-only.html), [Ubuntu libc notices](../licenses/Ubuntu-libc6.txt) | Can a compatible modified system libc replace the linked library? What terms apply to Scrt1, crti, crtn, headers and libc_nonshared members? | Check actual loader paths and replacement behavior, library-use notices, license copy, user modification and reverse engineering for debugging. Assess §6(b) per binary. If unsuitable, review §6(a) with library source and sufficient relinkable objects or another permitted route. Assess bundled or modified libraries and copied startup material independently. |
| [Bootstrap boundaries](../tools/kurumiup/MANUAL-DISTRIBUTION.md) | Are Cosign, trust material, sysroot files or build utilities actually redistributed? | Keep external prerequisites out of payloads unless explicitly inventoried. Review redistribution rights for any shipped verifier, roots and keys. Include required notices through each standalone route without silently changing the five-file and four-file contracts. |

**Six manifest-only archive rows.** cranelift-assembler-x64, cranelift-assembler-x64-meta, cranelift-bitset, cranelift-isle and cranelift-srcgen 0.138.1 plus wasmtime-internal-core 51.0.1. The PA-F comparison with [Wasmtime at the locked revision](https://github.com/bytecodealliance/wasmtime/tree/af889753ac9218cb98eb0ed3ffd5e26ee8650c3e) confirmed Apache-2.0 WITH LLVM-exception coverage for the six packages. The comparison accounted for 172 identical upstream files, 12 packaging metadata files and six Cargo-generated locks. Preserve the grant and exception. The treatment of generated and copied code still requires review.

**Decision record.** For each delivered file record SHA-256, source revision, object or member evidence from both builds, applicable grant, exceptions relied on, required notice location, source or relinking delivery method where applicable, reviewer, date and unresolved objections. Keep PA-004 blocking until final payload reconciliation and explicit legal disposition. Changed packaging, toolchain or binary identity reopens the affected analysis.

### PA-004 disposition by responsibility

**Engineering work required now.** Keep the selected [project licenses](../LICENSE), exact third-party grants, applicable copyright, attribution, change and NOTICE records with the material they cover. For Apache-covered content apply [section 4](https://www.apache.org/licenses/LICENSE-2.0) including notices on modified files and applicable upstream NOTICE content. Retain MIT notices with substantial copies and follow each selected permissive license. The six manifest-only rows require revision evidence before claiming completeness. Keep build-only tools out of the shipment inventory unless files or generated portions are actually incorporated. Audit public repository content as well as each archive and standalone download. Do not remove required attribution as part of privacy review.

**Engineering evidence required at freeze.** Record exact included bytes, archive members, maps and downstream copies per delivered program. Reconcile the two workspaces and runtime against license files, document system library replacement, test a compatible replacement where required and verify the notice delivery route. Include required library-use notices and license copies where LGPL applies, preserve permitted modification and debugging rights, and ensure delivery does not depend on an inaccessible private URL. No final binaries or package contents were approved by this review.

**Qualified legal disposition required.** Resolve scope of [LLVM exceptions](https://spdx.org/licenses/LLVM-exception.html) and generator output, [GCC eligibility](https://spdx.org/licenses/GCC-exception-3.1.html) for each mixed compilation path, startup object grants, [LGPL 2.1 §§5–6](https://spdx.org/licenses/LGPL-2.1-only.html) applicability and replacement or relinking route, inherited obligations on user programs, and sufficiency of standalone notice delivery. If the selected route requires source, an offer or relinkable objects, prepare and validate those deliverables before shipment. Do not assume an automatic source offer for every build tool or exemption for every dynamic link. Record counsel's basis or replace disputed content. No legal acceptance or waiver follows from sole-owner release authority.
