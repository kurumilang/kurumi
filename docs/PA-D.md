# PA-D · Reproducible archives and redistribution review

**PA-D1–D5 technically accepted by Niri (@notniri) on 2026-12-20.** See [independent review](#technical-acceptance). [PA-B](PA-B.md) and [PA-C](PA-C.md#final-acceptance) are accepted. Stop before PA-E. Redistribution clearance remains open. The [release contract](RELEASE.md#reproduction-and-trust) governs this plan. The local D4 packages are unsigned and not approved for distribution.

## D1 and D2 evidence

On 2026-12-20 the owner authorized the separate PA-C closure commit and D1–D2. Local evidence is in `~/.local/share/kurumi-evidence/pa-d.tW98hgxp/`. Verify SHA256SUMS (7 entries, digest `0032eff0fde70d3b4a0b3e9eb4d2eccb8eb5a04f7150b6db3b12284e85d41c46`) then inputs.sha256 (25 entries, digest `b5990f64983de5922e10be05969f696faab5d4fda981d0789c36789fa9259c43`). These are local checksums only.

### D1 inputs

- Revision `c736c1113d176274bb27d09cc74c2c2393ccfb3c`, tree `e1168ca43280938cf6f5d14a94385c141474dca7`. Only five documentation files differ from PA-C. Internal git archive SHA-256 `c3be199b0305dbac2c731f30d98dbbb372c1a64149971bd4127ff276b1967633`. Cargo.lock remains `1d9a322f8d1386c0ac289ae9aed97a0efa10e26edd13c79f53ff6525538e2265`.
- Use only explicit lists. Never ship input.tar. The 50 build files include E03/E04 test inputs. Draft source and binary lists have 68 and 19 entries including shared documentation, licenses and examples. Internal provenance contains a workstation path. It and internal handoffs are excluded. Resolve links to excluded records in distribution documentation before packaging. Reconcile contents and legal requirements at D3, record any revised inputs separately and retain the original freeze.
- Proposed unsigned names are `kurumi-0.1.0-alpha.1-source.tar.gz` and `kurumi-0.1.0-alpha.1-x86_64-unknown-linux-gnu.tar.gz`. No release tag.

### D2 recipe and scope of verification

Reuse the PA-C2 Jammy image by local ID in freeze/new.id. Require manifest SHA-256 `ac4befbebb15782ed67eb5161525b7d4932ae76b678ccc74e55daba37a77e8ce`. The image includes old C2 inputs. Ignore /work/source.tar. Stage only the approved freeze, recipe and inputs.sha256 under /inputs, read-only for 10001:10001 with an executable recipe/rustc. Use fresh rootless containers sequentially, no pull, network, proxy inheritance, capabilities, privilege escalation or host cache. Use a clean environment and run `/bin/sh /inputs/recipe/build.sh` with a single argument, `a` then `second-root`, at D4 only.

Pinned Rust and Cargo 1.100.1, GCC 11.4, binutils 2.38, glibc 2.35-0ubuntu3.19, tar 1.34, gzip 1.10. Exact packages, 1,772 selected toolchain and sysroot file hashes, 45 index and 45 crate hashes recorded. Build locked and offline with two jobs, x86-64 GNU, incremental off, C locale, UTC, epoch 1797759911. RUSTC remaps the build root, Cargo home and Rust prefix for Cargo and the nested staticlib. The archive recipe normalizes ordering, ownership, modes and times and uses gzip -n. Use reviewed mode bits and clean staging directories.

Local checks used the pinned Rust tools from the image filesystem on the host, an isolated copy of the registry and a synthetic crate using the unchanged native build script. No Jammy container build was run. The locked graph matched C2 after normalizing only workspace paths. The first synthetic lookup assumed a hyphenated output directory. The recorded failure led to checking Cargo's actual nested layout. The final probe verified remapping in the nested archive, path rejection after a NUL, byte-identical sample archives and symlink rejection. The old compiler triggered the /work path control as expected. See checks/final.log and checks/baseline.log. Prefix checks cannot establish absence of all private information. Full path, debug metadata, link and byte checks on real outputs remain required.

## D3 redistribution review

Niri (@notniri) accepted D1 and D2 and authorized D3 on 2026-12-20. See the [license inventory](LICENSE-INVENTORY.md), [notice index](../THIRD-PARTY-NOTICES.md) and [license choice](../LICENSE). No new compiler or release archive was built. Read-only analysis of PA-C inputs and samples is preliminary evidence for D1, which changed only documentation.

Evidence in `~/.local/share/kurumi-evidence/pa-d3.I8WpRwTZ/` includes reproduction notes, two offline graphs, 45 package rows, 112 package metadata and license hashes, object comparisons and draft contents. SHA256SUMS (17 entries) has digest `7b2c7365290ed0b91cf5bc774cfc6c16eea0a0b378becc593e9fb47b67caebd9`. Check distribution.sha256 (16 files) from the repository. Keep the D1 freeze intact. The D3 overlay replaces docs/DEPENDENCIES.md and adds eleven paths for 79 proposed source and 30 proposed binary entries. Both lists passed license link checks and four missing-file controls each. Resolve remaining non-license documentation links before staging.

The Jammy compiler contains a 23,626,700-byte archive at offset 384170, SHA-256 `a9886526e0ed9b7a65b227b5d45a8bbd3afd300db4d643178123e009c3f59e7f`. Of 337 objects, 335 match 19 Rust rlibs and two are named libkurumi. All 14 Jammy program samples define unwind symbols without a dynamic GCC requirement. All eight recorded Jammy startup and library input hashes matched. This does not provide an exact link map.

Before release, obtain qualified review of [outstanding conditions](LICENSE-INVENTORY.md#distribution-holds), resolve six manifest-only license checks and reconcile all actual shipped bytes. For any approved D4 work capture final native inputs and link maps without modifying production binaries for inspection. Evaluate path-remapped builds separately. PA-004 remains open.

## D4 unsigned builds

Niri (@notniri) accepted the technical D3 inventory without legal acceptance and authorized D4. Local evidence under `~/.local/share/kurumi-evidence/pa-d4.4EcdN7P9/`. SHA256SUMS digest `c63208668cc2b376e350f2f5bdd522ffe3351ee3a75b82911a7ff1e62a7a08bf` (64 entries). Follow README.md for the nested manifests. Preserve the failed isolation probe, preflight corrections and superseded partial index. Neither release build required a retry.

Two sequential Jammy rootless namespace builds used the pinned image filesystem read-only, network namespaces without routes, separate writable roots and private copies of the 45 locked packages. Used unshare and bubblewrap because the sandbox denied bubblewrap loopback setup. Both processes ran as 10001:10001 without capabilities and with no-new-privileges. No developer cache or shared generated files. The shared host kernel and pinned toolchain do not constitute independent physical hosts.

| Build root | Elapsed including checks | Cargo | Peak sampled process RSS sum | Build snapshot disk bytes |
|---|---:|---:|---:|---:|
| /work/a | 90.512 s | 84 s | 1,701,108 KiB | 513,929,216 |
| /work/second-root | 92.476 s | 85 s | 1,642,408 KiB | 523,231,232 |

RSS samples can count shared pages twice and miss short peaks. Evidence footprint at indexing was 1,364,828,160 bytes. The D1 commit plus the D3 file overlay and stage.py define the inputs. For missing documentation targets, staging converted links to explicit repository references. Source files, lock and 16 notice files matched the frozen inputs. No production sources were edited.

| Local output | Bytes | SHA-256 |
|---|---:|---|
| dist/kurumi-0.1.0-alpha.1-source.tar.gz | 257274 | `8e2ad26120b5448530c85789508bce5c05d6ea96419724d6003722ab1f5342fa` |
| dist/kurumi-0.1.0-alpha.1-x86_64-unknown-linux-gnu.tar.gz | 8631851 | `e0d647c532b877b4ea772ad32106f9e3b0244501d92c93b85768f923354c564d` |
| bin/kurumi | 31229488 | `a27ea2a92e243d2d1992920b834c5d5edff35fa59ad91c250e48b2e4cd4a7365` |

Both archives, compiler, runtime and four example ELFs passed cmp and SHA-256 (matches.log). Verified 79 source and 30 binary members, metadata, paths and types. Compiler /work/ occurrences fell from 127 to zero. Scans covered the unpacked contents, all 337 archive members and sample binaries. Virtual /kurumi, /cargo and Rust source remappings remain. These targeted checks are not general secret detection.

The compiler and four samples passed the PA-C5 ELF checker including PIE, NX, Full RELRO and GOT/relocation coverage, no W+X loads, TEXTREL or embedded search paths. Highest detected GLIBC reference 2.34. Selected instruction counts matched the PA-C compiler, including crc32fast specialized paths. All four answer and factorial debug/release outputs and ELFs matched Ubuntu PA-C5. Missing cc, headers, linker, noexec and masked procfs returned 2, invalid provider 127 and missing import K1107/1. The new compiler still requires final compatibility verification. No new VM run.

The first compiler map filter missed the unsuffixed output name. The second invocation added -Map and produced byte-identical output. The LLD map identifies 117 archive members from 35 archives. Compiler dependencies include libgcc_s, libc and the loader. Each sample map lists 16 runtime members and two libgcc_eh members (unwind-dw2.o, unwind-dw2-fde-dip.o). Only libc and loader appear in sample dynamic dependencies. A linker LOAD line alone does not establish member inclusion. Review work/maps and report.log for PA-004. No legal question or release gate was closed.

## D5 archive review

Niri (@notniri) accepted D4 technically and authorized D5. Review locally in ~/.local/share/kurumi-evidence/pa-d5.M70JcXet/ using REVIEW.md. SHA256SUMS digest is `35ba54b7c94bc9974367c1b54a3dee2c19154b570fc8e8e5d592f8ae16db1738`. manifests.log records 228 successful entries across nine manifests including overlaps. These unsigned checks do not authenticate a release.

inventory.log covers 79 files and 20 directories in source, 30 files and five directories in binary. Both match the D4 table and both build rows. Checked gzip header and stream boundaries, sorted ustar under one versioned root, zero padding, numeric 0/0, epoch 1797759911, 0755 directories and bin/kurumi, 0644 other files. Exact allowlists and content comparisons covered frozen inputs, 70 documentation conversions and 16 D3 license and notice files in each package. No traversal, duplicate entries, links, special files, extra files or matches for the tested path and credential patterns. Twenty synthetic rejection controls passed. Scanning cannot rule out every secret.

links.tsv reconciles all 45 inventory rows. Compiler map evidence exists only for second-root as explained above. Among 117 selected members from 35 archives, 13 archives are Rust sysroot libraries, two are local and 20 are normal registry dependencies. Twelve other normal dependencies have no separate selected archive. Inlining and generic instantiation limit that inference. Keep all 32 normal, five build and eight inactive entries. Three directly selected packages with manifest-only evidence are cranelift-assembler-x64, cranelift-bitset and wasmtime-internal-core. All six manifest-only cases remain under review.

The 337 embedded runtime members match D3. Each of four sample maps in both rows selects 16 runtime objects and two GCC unwind objects. Both compiler and sample maps show Scrt1.o, crti.o, crtn.o, crtbeginS.o and crtendS.o in the mapped runs. Do not infer libc_nonshared.a member inclusion from LOAD. Technical notice parity does not settle attribution, GCC exception eligibility, glibc startup permissions, replacement, relinking or source obligations. PA-004 stays open.

### Required final compatibility work

The historical PA-C e2a20ac compiler SHA-256 is `1e3124a9a5460e6a66322c9167e887c9e4aa9db9de96bdaf565462f923806225`. The D4 packaged compiler SHA-256 is `a27ea2a92e243d2d1992920b834c5d5edff35fa59ad91c250e48b2e4cd4a7365`. Path remapping changed the bytes. No PA-C pass transfers. D4 sample matches provide limited regression evidence.

At PA-F bind checks to the exact final source, binary and signed checksum identities. Verify clean extraction and installation routes. Exercise locked source builds and both test profiles on Ubuntu 22.04, Ubuntu 24.04 and Debian 12. Compare rebuilt and shipped identities separately. Check final compiler ELF hardening, ISA requirements and dispatch, symbol versions, loader and glibc. Repeat C3 base and native cases including absent toolchain diagnostics and Arch reference, C4 behavior and module boundaries, C5 with 42 freshly generated ELFs, full hardening and 126 cross-runs. Include invalid libc, noexec, missing headers/linker, restricted procfs entry and import, and genuine missing import K1107 exit 1. Repeat offline restricted qemu64 TCG Ubuntu 22.04.5 validation with those 42 and 13 CLI checks. Record guest CPU flags, kernel, pre/post libc, dependencies, exact streams and exits. No universal minimum claim. These checks have not run for D5.

PA-001–006 and KRM-005/006/007 remain open. D-4 concurrent tree mutation and D-5 Linux linker scope remain accepted limitations. The technical acceptance below does not waive these restrictions.

## Technical acceptance

On 2026-12-20 Niri (@notniri) reported DeepSeek’s **READY FOR OWNER ACCEPTANCE** verdict (0 CRITICAL, 0 HIGH, 2 MEDIUM, 2 LOW) and accepted PA-D1–D5 technically. This closes the technical stage only. The review package above and all historical attempts remain unchanged.

| Finding | Disposition |
|---|---|
| MEDIUM-1 | Mandatory at PA-F. Execute [final compatibility](#required-final-compatibility-work) for the exact distributed compiler and packages. PA-C acceptance covers only its historical candidate. |
| MEDIUM-2 | Mandatory at PA-F. For **each** clean build capture complete compiler and representative debug/release program link arguments, raw maps, selected members, startup objects and dynamic dependencies. Bind them to that row’s binaries and tool digests. Check coverage and reconcile both rows against the inventory. Missing maps block acceptance even for byte-identical outputs. |
| LOW-1 | The narrative did not identify all script revisions together. Use the digest index below. No retrospective claim of version tags or independent timestamps. |
| LOW-2 | The path and sensitive-data scan tested the patterns in D5 archive.py. It cannot exclude arbitrary secrets. Review actual final contents and repeat the scan at PA-F. |

### D4 script identity

The D4 README records the sequence. The full SHA-256 entries in D4 SHA256SUMS cover build, package, stage.py and the three supplemental measurement wrappers. inputs/inputs.sha256 covers recipe/rustc, recipe/build.sh, recipe/paths.sh and recipe/archive.sh. These ten files matched their historical entries during closure. Digest prefixes below locate the revisions. The supplemental wrappers were outside the frozen recipe.

| Purpose | File and SHA-256 prefix |
|---|---|
| Compiler in a, missed bare kurumi | cc.initial `b37a9ef1014e` |
| Compiler in second-root, captures bare and suffixed names | cc.compiler `c6497069acbd` |
| Sample links after CLI environment clearing | inputs/cc `b3b429033087` |
| Build driver, Rust wrapper and build recipe | build `1480b67dce16`, inputs/recipe/rustc `5fe7a255e7e7`, inputs/recipe/build.sh `e9dfe9c13d8a` |
| Package driver, staging and archive recipe | package `83cc426993c5`, stage.py `26267af3b603`, inputs/recipe/archive.sh `1352b8333d38` |

At PA-F pin the same reviewed instrumentation for both roots before building. Record full hashes, invocation, version where available and row association before and after use. Preserve failures and obtain complete replacement evidence for any incomplete row.

PA-004 remains open. Niri (@notniri) gave no legal acceptance. Resolve the six manifest-only cases, GCC/runtime exception and glibc obligations through qualified review. [PA-E](PA-E.md) is a proposal awaiting approval.

## Stage sequence

1. **Pin release inputs.** Use PA-C commit `e2a20acf43f6f3cc9d4981071581b250663342c4` as the comparison baseline. Identify the exact packaging revision before building. Reconcile any differences, record commit, tree, source and lock digests, and exclude working-tree files. Agree archive names, format and content lists for Kurumi v0.1.0 Alpha, `0.1.0-alpha.1`, `x86_64-unknown-linux-gnu`. Check CLI, metadata and changelog consistency. No tag creation.
2. **Pin the recipe.** Prefer the verified Ubuntu 22.04 build environment after checking its identity and suitability. Record the image digest, Rust, Cargo, native tools, sysroot, dependency graph and features, target flags and archive tool versions. Use isolated unprivileged offline builds with verified locked dependencies, no credentials or developer caches. Define stable timestamps from the selected revision, locale, file order, permissions, ownership and compression metadata. Plan path remapping through the embedded runtime and C support. Record any required source or dependency change for separate approval.
3. **Inventory before packaging.** Inspect compiler and runtime archive members, link maps, startup objects and dynamic dependencies. Reconcile [PA-B notices](DEPENDENCIES.md) with actual shipped components, including Rust stdlib, compiler-rt, GCC, glibc, Cranelift and Unicode as applicable. Separate generated-program redistribution guidance. Obtain qualified review of GCC exception eligibility, startup exceptions, LGPL 2.1 section 6(b), replacement rights and source duties. Track unresolved questions explicitly. Do not infer clearance from PA-B acceptance.
4. **Reproduce unsigned deliverables.** From the same frozen inputs build twice in distinct clean paths without sharing build outputs. Package a source archive including Cargo.lock and a target-qualified prebuilt archive. Include docs, examples, both project licenses, notices and required companion texts. Compare archive inventories against the approved lists. Reject unsafe paths, escaping links, duplicate names, unexpected files, private data and unnecessary local paths. Check strings, debug metadata, runtime members and relative diagnostics.
5. **Verify and hand off.** Require both SHA-256 equality and byte comparison for each archive, the compiler and representative debug and release programs under identical pinned inputs. Record filenames, sizes, digests, inputs, commands, logs, failures and differences in a fresh evidence directory. Preserve failed pairs. Investigate any mismatch, correct only with authority and repeat affected comparisons. Submit the draft unsigned checksum inventory, content lists, rights review and compatibility impact assessment for independent review and owner acceptance.

## Boundaries

Compare the proposed binaries with PA-C. If bytes, native inputs or flags change, identify affected ELF, execution, diagnostic, clean-host and VM checks and repeat them against the replacement under appropriate approval. Even identical bytes require final package verification. PA-C evidence alone cannot qualify the final release.

PA-001–006 and KRM-005/006/007 remain open. PA-E owns installer and manual lifecycle tests. PA-F requires fresh dual scans, the exact final payload inventory including the installer, independent oldest-host reproduction, pinned signer and issuer, authorized signing and positive and negative verification. PA-G requires separate publication approval. No additional tools, spending or external services are assumed.
