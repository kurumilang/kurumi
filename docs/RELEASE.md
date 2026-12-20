# Kurumi v0.1.0 Alpha · Public release contract

**PA-A accepted by Niri (@notniri).** The owner approved the release decisions below. All six release gates remain open. Phase 5.5 acceptance and previous local test passes do not authorize distribution.

**PA-B accepted by Niri (@notniri).** [The snapshot](PA-B.md) records both scanner results, native provenance and the preliminary redistribution review. The [notice draft](DEPENDENCIES.md) lists the required companion license files. PA-001 and PA-004 remain open. Repeat both audits at PA-F with fresh data and remediated tools where feasible. The accepted gates below are unchanged.

**PA-C accepted by Niri (@notniri).** [Compatibility evidence](PA-C.md#final-acceptance) covers the tested snapshot. PA-002 and PA-003 remain open for the final artifacts. [PA-D](PA-D.md) is at planning only.

## Release identity and scope

| Property | Contract |
|---|---|
| Product | Kurumi v0.1.0 Alpha |
| Technical version | `0.1.0-alpha.1` in workspace metadata, lockfile, CLI, archives, changelog and installation records |
| Proposed tag | `v0.1.0-alpha.1`, reserved for publication approval |
| Accepted language baseline | `9b6aa2d1bab058fff3f5d8dba4475a3ff2c21c96` (5.5A–D). Freeze features through publication. Record the exact candidate commit separately. |
| Target | Linux x86-64 GNU (`x86_64-unknown-linux-gnu`), baseline x86-64 CPU, dynamic linking |
| Candidate glibc floor | 2.35, contingent on PA-002 and PA-003. No minimum version claim before verification. |
| Distribution | Source archive and prebuilt compiler archive, official installer and manual installation |
| Project license | MIT OR Apache-2.0. Preserve both texts and all applicable third-party terms. |

Publish only the tested platform scope. Document the experimental language and private ABI, [frontend and runtime limits](SECURITY.md), single-owner heap, fatal stack exhaustion and lack of sandboxing. State the limits of GC and Miri evidence. Do not promise production safety, stable ABI, static linking or compatibility with untested systems. Async, public FFI, packages and Phase 6 are out of scope.

### Prerequisites by operation

- Source builds require the recorded Rust and Cargo versions, the locked dependencies, a working C toolchain and linker. Document online fetch and offline cache requirements separately.
- Prebuilt installation requires a compatible GNU/Linux host, a writable user-owned location, trusted verification tools and the documented archive utilities. No Rust or Cargo. List tested verifier versions and how to obtain them securely.
- The CLI requires the compatible ELF loader, glibc and other libraries identified in the final binary, including libgcc_s if linked. Source access requires trusted Linux procfs at `/proc/self/fd`. Preserve [snapshot and formatting restrictions](SECURITY.md#module-snapshots), including trusted writable directories and no graph-wide atomicity guarantee.
- Building or running source requires `/usr/bin/cc`, compatible libc development files, startup objects and linker support for PIE and static libgcc. Build requires hard-link support. Run requires executable temporary storage.
- Generated programs require their own compatible loader and dynamic dependencies. Verify execution without Kurumi, Rust, Cargo or a C toolchain. State that the host linker and libraries can affect portability.

## Mandatory release gates

For each gate record the candidate commit, environment, exact inputs, commands, results, failures, corrective actions and reviewer. Missing evidence blocks publication. Recheck affected gates after any input change.

| Gate | Acceptance evidence |
|---|---|
| PA-001 · Dependency security | Audit the final Cargo.lock with cargo-audit and OSV-Scanner using current RustSec and OSV data. Require evidence of database access, freshness, exact coverage and a repeatable OSV snapshot. Record the lock digest, scanner version, advisory database revision, timestamp and full report. Verify registry checksums and review the resolved target and build features, build scripts, procedural macros, native tooling and upstream advisories. Resolve applicable critical and high findings. Document disposition and owner acceptance of any lesser residual risk. Repeat against current data before publication. |
| PA-002 · Compatibility | Inspect the compiler and representative debug and optimized outputs separately with file, readelf and objdump. Record architecture, CPU requirements, PIE, interpreter, needed libraries, strong and weak version references, stack permissions, relocations and search paths. Reject host-specific CPU assumptions, unsafe search paths or missing dependencies. Require actual execution on the proposed floor. If it fails, rebuild and retest or obtain owner approval for a revised target. |
| PA-003 · Clean hosts | Complete the matrix below from clean images using published prerequisites alone. Require independent reproduction on at least the oldest supported host with the exact final artifacts. |
| PA-004 · Redistribution | Reconcile [the inventory](DEPENDENCIES.md) against final source and binary contents, including the embedded runtime, Rust standard library, C support, startup objects, static GCC components and any bundled tools or assets. Record license choices, exceptions, copyright, attribution, modification and source obligations for each applicable component. Include both project licenses and required notices. Explain obligations for users redistributing generated programs separately. Resolve uncertainties before shipping. |
| PA-005 · Metadata and usability | Match version, commit, target, artifact names, CLI output, release notes, installation instructions and official documentation. Cover 5.5A–D, compatibility changes, known limitations, upgrade and removal. Pass the example and PA-E tests. Never replace published bytes under an existing version. |
| PA-006 · Integrity and signing | Reproduce the unsigned deliverables, inspect contents and paths, and verify the signed manifest and all payloads as specified below. Require independent positive and negative verification before publication. |

### Clean-host matrix

| Environment | Required role |
|---|---|
| Ubuntu 22.04 x86-64 GNU | Candidate glibc 2.35 floor. Record actual libc and kernel. Test the prebuilt compiler and outputs transferred from other supported build hosts. |
| Ubuntu 24.04 x86-64 GNU | Newer GNU environment and backward transfer of generated executables to the floor. |
| Debian 12 x86-64 GNU | Independent distribution and linker environment. |
| Development Arch Linux x86-64 | Regression comparison only. Cannot substitute for clean-host evidence. |

For each clean row record image identity, CPU, kernel, libc, tools and installed prerequisites. Start with an unprivileged account and no inherited Kurumi installation, development caches or hidden environment overrides. Separate prebuilt-only, source-build and runtime-only environments. Run version, help, check, both fmt modes, run and both build profiles on the documented examples and a multi-file case with structs, Option, Result and propagation. Compare expected stdout bytes, stderr, exit status, fault paths and deterministic diagnostics across directories. Include embedded NUL, UTF-8, arithmetic failures and invalid imports. Run the generated files in a separate runtime-only environment. Verify both installation routes and PA-E failure cases. Record any host-dependent output requirements. An isolated PATH alone does not establish a clean host.

### Reproduction and trust

1. Build twice from the frozen source in independent clean directories using pinned tools, sysroot, target flags and build inputs. Record source and lock digests, dependency graph, build recipe and image digest. Isolate builds from credentials. Normalize archive order, modes, ownership and timestamps. Include the embedded runtime build in path remapping.
2. Compare unsigned source archives, compiler bytes, binary archives and representative program bytes by SHA-256 and byte comparison. Investigate differences and require matching results for identical pinned inputs. Inspect archive entries, embedded strings, debug metadata and runtime archive members for unnecessary local paths, private data and secrets. Remove leaks without losing intended relative diagnostics. Rebuild and repeat after corrections.
3. Produce versioned source and target-qualified binary archives. Include documentation, licenses, notices and examples. Include Cargo.lock in the source archive. Exclude caches, local settings and unrelated files. Record exact filenames and SHA-256 digests of both archives, the inspectable installer and any separately distributed payload in `SHA256SUMS`. Bind the release record to its version, target and commit.
4. Use Sigstore/Cosign to sign the checksum manifest and supply its verification bundle. Before signing, the owner must approve the **exact signer certificate identity and exact OIDC issuer**. Both values remain unset. Pin both in a trusted policy independent of downloaded files. Reject unset pins, wildcard matching, untrusted roots and bypasses of certificate or transparency verification. Document identity rotation and compromise response. Obtain approval before external signing or transparency-log submission.
5. Authenticate the manifest with [Cosign blob verification](https://docs.sigstore.dev/cosign/verifying/verify/) before trusting any digest. Require exactly one expected filename for the selected version and target, then verify its bytes before extraction or execution. Authenticate the installer independently before its first execution using the same trusted policy. Reject altered payloads, wrong version or target, duplicate records, substituted issuer or signer, invalid bundles and missing verification tools. Record independent verification of the actual signed bytes.

## PA-E · Official installer and manual installation

Deliver an inspectable script and a documented manual route with equivalent signature and checksum checks. Never require executing an unverified download. Default to a user-owned location without sudo, global shell edits or automatic tool installation. Detect OS, architecture, GNU libc and prerequisites explicitly. Distinguish missing verification tools from missing build or run prerequisites. Explain corrective actions.

Support explicit version selection, update, rollback and uninstall. Stage verified files privately on the destination filesystem. Reject path escapes, unsafe links, special files and unrelated destinations. Serialize replacements, verify the staged version, preserve the previous verified version and atomically switch the executable. On failure preserve or restore the working installation, clean staging and return a nonzero status. Prevent silent downgrades. Roll back only to a verified version selected by the user. Remove only installer-owned files on uninstall.

Show Kurumi’s pink pixel-style terminal banner interactively. Support `--no-color` and `--quiet`. Keep redirected output free of decorative escape sequences and preserve actionable errors in quiet mode.

Test first install, repeat install, pinned version selection, update, rollback, uninstall and manual installation without Rust or Cargo. Exercise unsupported hosts, missing tools, verification failures, malformed archives, interrupted and concurrent installs, unwritable destinations, insufficient space and pre-existing unrelated files. Assert the previous executable and user files survive failures. Verify banner, color and quiet behavior.

## Stage sequence and authority

| Stage | Depends on | Deliverable |
|---|---|---|
| PA-A | Accepted Phase 5.5 | Accepted release contract |
| PA-B | Approved PA-A | PA-001 audit and preliminary PA-004 inventory |
| PA-C | Approved PA-A | PA-002 and PA-003 platform evidence using candidate builds |
| PA-D | PA-B and PA-C | Reproducible archives, final contents and notice review |
| PA-E | PA-D | Official installer, manual route, metadata and lifecycle tests using controlled fixtures |
| PA-F | PA-B through PA-E | Freeze the release candidate, repeat affected checks against the exact packages, verify signatures and obtain independent review |
| PA-G | Accepted PA-F and explicit publication approval | Publish only the approved bytes and verify the public downloads |

Dependencies do not authorize work. Require separate owner approval at each boundary, for tool installation, external infrastructure, spending, signing and publication. PA-F needs clean machines and an independent reviewer. Signing needs an owner-controlled identity and access to the approved Sigstore services. No paid service is assumed.

At PA-F repeat the [workspace and native gates](TESTING.md), including locked debug and release tests, release build, formatting, Clippy, dependency integrity, E-02, E-03, internal E-04, exact-root scenarios and both Miri models. Independently verify the final candidate’s source, binary, installer, signatures, clean-host results, GC and ABI evidence. Record reviewer identity, scope, severity, unresolved issues and verdict separately from local evidence.

Keep **KRM-005, KRM-006 and KRM-007 open**. Require independent verification of canonical type identity across modules, collecting-call root coverage, inactive slots, handoff, rollback and terminal failure on the final candidate. The owner must explicitly accept the residual risks for this Alpha only. Future async and foreign boundaries remain unverified. This does not close the records or authorize E-05, E-06 or Phase 6.

Block publication on any failed gate, unresolved release blocker, missing independent acceptance or absent owner authorization. Bind final approval to the exact commit, version, artifact digests, signer policy and distribution destination. Do not tag, upload, publish or deploy in advance.
