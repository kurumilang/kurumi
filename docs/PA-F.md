# PA-F · Public Alpha candidate qualification plan

**Plan accepted. Local F1 preparation authorized. Final freeze pending.** [PA-E technical acceptance](PA-E.md#technical-closure) leaves [all release gates](RELEASE.md#mandatory-release-gates) open. The owner must approve F2 and later execution separately. Obtain separate authorization for new dependencies, system packages, external services, spending, signing, transparency submission, commits, pushes and publication. PA-G requires its own decision.

## Before final freeze

Repository and workflow selected. Resolve enforcement of the immutable ref policy with Niri (@notniri). Record the exact certificate identity and OIDC issuer, approved Cosign version and executable SHA-256, independently provisioned trusted root digest, expiry, clock rules, certificate and transparency evidence, rotation and compromise response. Niri (@notniri) approved GitHub Actions keyless, release.yml and `https://token.actions.githubusercontent.com`. See [F1 preparation](PA-F1-preparation.md) for the outstanding decisions. The [exact verifier and trust baseline](PA-F1-decision.md#independent-initial-trust--accepted) is approved. The Kurumi certificate identity remains unapproved. Never infer these from artifacts or accept patterns. Keep production disabled until reviewed inputs are available. If signing needs a hosted workflow, agree on the authorization and immutable source transport before scheduling it.

## Stage order and authorization

### Approved split · scope and invalidation

This order supersedes the earlier linear schedule. F1 freezes source and recipes. F2/F3 first qualify only the compiler and independent inputs. F4a authenticates a fixed challenge. The deferred F2/F3 gates then cover both independent complete tool builds and the exact packages. Only F4b may sign the qualified production bytes. Neither probe nor qualification grants publication rights. See the [local recipe](../tools/release/README.md).

Before visibility changes, clear the privacy review of the complete outgoing history, hosted data and logs, the source redistribution review including PA-004, and security review. Obtain separate consent to go public, enable and test effective protections, create the immutable tag after freeze, and disclose the probe publicly. Never send private data to Sigstore. The sole owner reviews the exact source and run. Independent technical audits remain mandatory.

A change to C, tree, workflow, tools, dependencies, selection, recipes, maps or artifact bytes invalidates downstream evidence. Stop, re-freeze and repeat affected gates. Never retarget an existing tag. PA-001–006, KRM-005/006/007 and MEDIUM-1/2/3 remain open. PA-004 requires separate legal acceptance.

### F1 · Candidate inputs and readiness

1. Record the owner-selected commit, tree, submodules if any, exact tracked inputs and intentional overlays. Reconcile the source archive independently with that commit. A dirty tree or unresolved difference blocks the freeze. Do not invent a commit for untracked files.
2. Record compiler and manager versions separately. Confirm the Alpha candidate version, target and helper version with the owner. Freeze both Cargo.lock files, dependency graphs and features, crate checksums, Rust/C tools, linker, sysroot, build images, environment, epoch, flags, remaps, wrappers, packaging scripts and test inputs. Hash the scripts themselves.
3. Before expensive builds, resolve any missing implementation for pinned trust, bootstrap and immutable helper launch through reviewed changes. Reconcile documentation, source distribution and version records. Preflight PA-001 and PA-004 blockers. Freeze the final inputs only after required changes. A trust policy or code change invalidates dependent builds.

### F1 freeze checklist

- [ ] Approve the local delta and any artifact producer separately. Record C, tree, main history, workflow hashes, repository ID and commit epoch after authorized commit and remote reconciliation. Require a clean isolated export with matching file modes, inventory, lockfiles and no accidental private material. Review history and hosted data before any disclosure.
- [ ] Verify the producer and consumer using inert transfer evidence and reject mismatched workflow, actor, run, archive and payload. Check effective permissions and sole-owner authorization. Keep release, visibility and public transparency approvals separate. If a protection cannot be demonstrated prior to public transition, keep its activation gate closed. No F1 dependency on an issued Kurumi certificate.
- [ ] Pin both version selections, archive and bootstrap lists, compiler and manager locks, feature graphs, exact cache/index, build and verification scripts, system utilities, image manifest, config, layers and runtime filesystem. Reconcile both absolute roots and tool paths against the reviewed recipe. Record independent offline dry runs without building release artifacts.
- [ ] Bind the owner-reviewed literal SAN and issuer candidates, verifier and roots to a current metadata and validity policy. Refresh expiring signed metadata through approved channels. Do not authorize rotations implicitly. Bind the later challenge evidence externally, never by editing C.
- [ ] Review PA-001 freshness and PA-004 inventory gaps, redistribution constraints and provenance. Identify holds in the candidate record. Neither these prechecks nor a source freeze clear final artifact gates.
- [ ] Obtain independent technical review and explicit owner approval of the final source and input digests. F2 needs separate authorization. No F1 evidence substitutes for reproducibility, signatures, clean-host checks, legal approval or publication authorization.

### F2 · Reproducible builds and byte freeze

Use the existing verified Jammy recipe and cached, hash-checked dependency inputs where applicable. Build offline and locked twice from the same freeze in independently initialized environments with different absolute paths, no shared target directories, generated objects or incremental caches. Cover compiler, embedded runtime, Kurumiup and kurumi-manual. Capture complete static and dynamic link maps for every delivered executable in **both** builds. Stop on missing maps. Record elapsed time, peak resource use and sizes.

Compare SHA-256 and bytes for each unsigned deliverable and corresponding archive. Check runtime members, archive order, ownership, modes, timestamps, traversal, links, unexpected entries, the previous /work/ leakage and other local paths. Record pattern scan limits. Investigate any mismatch before proceeding. Preserve both outputs. Do not compare independently issued signatures for byte equality.

Freeze the five compiler manifest entries (release.v1, bootstrap, manager ELF, source archive, compiler archive) and the separate helper ELF and descriptor. Bind names, sizes, exact commits and versions. Give each subsequent result the digest of its actual subject. Retain signed bundles separately after F4. No repacking after qualification.

### F3 · Unsigned acceptance checks

Run the [required workspace and native gates](RELEASE.md#stage-sequence-and-authority) once per required candidate configuration. Include locked debug and release tests, formatting, Clippy, dependency integrity, E-02, E-03, internal E-04, exact roots and both Miri models. Reuse F2 production builds when identities and conditions match. Exercise both native front ends, output failures, interrupted transactions, rollback and removal. Preserve the separate KRM-005/006/007 review of canonical identity, collecting-call roots, inactive slots, handoff, rollback and terminal failure. Require explicit Alpha-only residual risk acceptance. Keep those records open.

For **PA-001**, scan both final locks with approved cargo-audit and OSV-Scanner against current RustSec and OSV data. Record tool and database versions, freshness, acquisition evidence, coverage, findings, reachability and disposition. Stale or incomplete data cannot pass. Require authorization for external access.

For **PA-004**, reconcile final maps and actual archive contents with PA-D and Kurumiup inventories. Separate tools from distributed code, static and dynamic components and generated-program obligations. Include Rust std, Cranelift, embedded runtime, GCC startup objects and libgcc, glibc, sysroot contributions and helper dependencies. Obtain review of six manifest-only cases, GCC Runtime Library Exception and glibc LGPL 6(b). Verify both project licenses, notices, attribution, applicable source or relinking obligations and independent reviewer access to license evidence. Unresolved legal issues block publication.

### F4a · Public challenge and deferred qualification

After the source-only checks, authenticate the probe independently offline against the predeclared SAN, issuer and roots. Reconcile authenticated provenance against C and the exact workflow, repository ID, ref and run. Reject missing evidence, wrong issuer, wrong identity, tampering and network fallback. Obtain owner acceptance of the observed match before any production rendering. Repeat F2/F3 for the deferred tools in both roots, including full link maps, ABI, security, licenses and final package checks. No production signing before acceptance of those results.

### F4b · Actual artifact authentication

Before F4b, require [encrypted transport](../tools/release/README.md#qualification-only-after-all-prerequisites). The draft route failed and is retired. F4a needs no transport. A private smoke test cannot establish public access controls. No plaintext package may be staged on GitHub. Require owner approval of the sealed selection, real readback, protected environment, runner tool pins and all four [offline bundle verifications](../tools/release/README.md#offline-bundle-gate) before any publication.

**MEDIUM-1 / PA-006.** After separate signing authorization, sign the frozen checksum manifest and preserve its bundle. An independent verifier must authenticate the manifest before trusting hashes and authenticate the script and manager before first execution. Require the exact approved pins, bundle, certificate, timestamp and transparency evidence offline. Reject wrong identity and issuer separately, wrong roots or verifier, expired policy, invalid clock, altered records, payloads or bundles, duplicate names, missing tools and online fallback. Record actual arguments, clock, digests, network controls, streams and statuses without credentials.

**MEDIUM-3.** Apply the [four-file helper contract](../tools/kurumiup/MANUAL-DISTRIBUTION.md) outside the compiler manifest. Independently verify the launcher digest, size and fourth detached signature before its first execution. Verify both real helper signatures before any helper execution. Match version, platform, commit, freshness, expiry, length and digest. Prove the trusted launcher hashes, verifies and executes the same immutable object. A sealed memfd with descriptor-based execution is a candidate pending compatibility review. Reject stale metadata, altered ELF, wrong signer or platform, either missing or exchanged bundle and replacement or mutation attempts. Demonstrate zero execution on failed checks. Stop if immutable handoff cannot be established.

### F5 · Host, ABI and clean installation matrix

Follow [PA-D final compatibility requirements](PA-D.md#required-final-compatibility-work) and the [clean-host matrix](RELEASE.md#clean-host-matrix). Use immutable inputs and separate prebuilt-only, source-build and runtime-only rows. Record images, kernel, CPU flags, libc, loader, toolchain, prerequisites and installed hashes.

| Host | Required evidence |
|---|---|
| Ubuntu 22.04 | Provisional glibc 2.35 floor, both routes, source builds and transferred outputs |
| Ubuntu 24.04 | Same coverage and backward transfer to 22.04 |
| Debian 12 | Same coverage with independent distribution and linker |
| Existing Arch host | C3 regression reference only |

For **PA-002/003**, exercise locked source builds and both test profiles per clean row. Separate rebuilt identity from shipped identity. Replay C3 and C4 fixtures against the final compiler. Produce 42 fresh C5 ELFs and execute all 126 producer/runtime pairs. Use LC_ALL=C for C5 review. Check exact output bytes, diagnostics and exits, invalid libc, noexec, absent toolchain, headers or linker, restricted procfs and missing imports. Inspect shipped executables and generated debug/release outputs with file, readelf and objdump. Record ELF class, machine, ABI, interpreter, NEEDED, symbol versions, highest required GLIBC symbol version per file, baseline ISA and guarded dispatch, PIE, NX, RELRO, immediate binding and absence of unsafe search paths. Investigate any hardening regression.

**MEDIUM-2.** Verify the preserved Ubuntu 22.04.5 base before reuse. Protect it read-only and use disposable COW overlays. Restore restricted qemu64 under TCG, two vCPUs and 4 GiB RAM. Confirm disk budget first. Disable NICs, passthrough, shared folders and USB forwarding. Record launch flags and guest loopback-only interfaces and routes. Use read-only media and fresh unprivileged HOME/XDG per route. Verify libc and loader, openat2, renameat2 exchange, flock and sync semantics. Test real signed managed and manual installs, PATH and foreign files, missing prerequisites, repeat installation, switching, rollback and removal. Use separately authorized signed version pairs for transitions when two actual releases exist. For the first Alpha, use the two controlled test-only selections for lifecycle transitions. Keep their synthetic verifier results separate from the signed clean-host test. On the shipping build require rejection of unapproved older versions and tampered or unsigned receipts. No claim of production cross-version rollback follows from the fixture. TUF version floors never follow the selected toolchain version. Replay 42 ELFs and 13 CLI cases once against the final bytes, recording pre/post dependencies and shutdown. Distinguish injected failures from physical exhaustion and power loss. Keep any untested limits explicit. Require independent reproduction on the oldest supported host.

### F6 · Decision packet

For **PA-005**, reconcile CLI version, commit, target, filenames, official docs, examples, changelog, known limitations, upgrades and uninstall instructions. Check non-TTY behavior and the published exit contract. Reject version reuse for different bytes.

Create a fresh indexed packet with frozen inputs, both build logs and maps, actual artifact identities, signer and root evidence, negative controls, host and VM results, notices, advisory dispositions, failures and limitations. Verify each nested manifest. Have an independent technical audit evaluate the exact candidate, including GC and ABI, and record scope, severity, open findings and verdict. Require independent resolution of blockers and owner disposition of residual findings.

Public Alpha eligibility requires documented passes for PA-001–006 and MEDIUM-1–3, qualified redistribution clearance, independent technical audit and explicit sole-owner acceptance of the exact candidate and remaining Alpha risks. Missing evidence keeps the affected gate open. Qualification grants no permission to publish.

## Cost and evidence reuse

Reuse PA-C images, VM baseline, fixtures and expected outcomes, PA-D recipe, inventory and comparison scripts, and PA-E regression cases. Preserve LOW-4 and the original evidence. Never transfer a compatibility pass from e2a20ac, D4 or a synthetic manager to changed bytes. Index results by artifact, environment, recipe and check identity. Reuse an exact match within qualification where the contract permits. Stop downstream work on failed prerequisites, preserve failures and rerun only affected checks. Keep full logs local and report short gate summaries.
