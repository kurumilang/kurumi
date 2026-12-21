# PA-F1 · Input inventory and owner decisions

**Initial inventory.** The [preparation addendum](PA-F1-preparation.md) supersedes the version, toolchain and issuer proposals below. Preserve the hashes as the pre-change baseline.

2026-12-21. Niri (@notniri) accepted PA-E technical closure and the [PA-F plan](PA-F.md). Only F1 is authorized. **Inventory complete. Final freeze blocked.** No repository, workflow, trust policy, tag, final commit or artifact has been approved here. The evidence directory is `~/.local/share/kurumi-evidence/pa-f1.rVQOQ0Hv/`. All hashes below identify inputs, never a signed release.

## Source boundary

At entry main had HEAD `c736c1113d176274bb27d09cc74c2c2393ccfb3c`, tree `e1168ca43280938cf6f5d14a94385c141474dca7`, no staged changes, local tags, configured remote or tracked release workflow. This PA-C documentation commit predates the manager. It cannot represent the release. No compiler workspace changes were found. See git-before.txt for the exact initial paths.

| Group | Tracked edits and new files to review |
|---|---|
| PA-D | docs/PA-D.md and docs/DEPENDENCIES.md modified. LICENSE, THIRD-PARTY-NOTICES.md, docs/LICENSE-INVENTORY.md and eight licenses/ files new. Legal disposition pending. |
| PA-E | docs/PA-E.md, docs/adr/007-kurumiup.md and tools/kurumiup/ new. 28 reviewed workspace inputs plus .gitignore. Exclude target/. |
| Cross-phase | docs/HANDOFF.md, docs/PROVENANCE.md and docs/RELEASE.md modified. Review by hunk. Keep internal records outside distribution. |
| Planning | docs/PA-F.md new at entry. This F1 record and related status edits are planning records. |
| User tooling | Exclude AGENTS.md and .agents/skills/kurumi-efficient-development/SKILL.md from release staging. Leave edits intact. |

For a later authorized commit, select reviewed paths explicitly from the index, compare the staged tree against the owner-approved list and reject unrelated or secret material. Never stage the whole worktree. Require a clean isolated export of the selected commit without overlays, local tools or hidden inputs. Record the exact commit, tree, timestamp, modes and per-file hashes. Check worktree, index and exported bytes independently. Retain unrelated user edits in the original checkout. Require owner acceptance of the actual resulting commit before any candidate build.

## Input pins available for reuse

| Input | Local evidence and constraint |
|---|---|
| Compiler | Cargo.lock `1d9a322f8d1386c0ac289ae9aed97a0efa10e26edd13c79f53ff6525538e2265`. All 50 build inputs byte-match D4. All 79 historical source members reconcile after the nine recorded Markdown link transformations. Freeze the transformation and packaging lists as well as raw inputs. |
| Manager and helper | Cargo.lock `a85a01d355e70684df542caf5f7934658cd60b1a44200d65e58d54559dd3c1f2`. Separate workspace, Rust 2024. Correction snapshot plus approved MANUAL.md and MANUAL-DISTRIBUTION.md. Recompute after any version, policy or implementation changes. |
| Dependencies | 45 compiler and 13 manager registry entries, 56 distinct name/version pairs. All local .crate digests and corresponding cached index checksums match locks. Nine manager crates active on Linux. Only cfg-if and crc32fast overlap the D4 crate list. Prepare an isolated manager cache from existing verified entries after approval, with no downloads. Verify the pinned image can consume the staged index before F2. |
| Features | compiler.graph and manager.graph record locked offline normal/build trees for x86_64-unknown-linux-gnu. Compiler nodes and layout match D4. Manager active features match E3. Keep flate2 1.1.11 rust_backend and rustix 1.1.6 std/fs/process, both defaults off. Preserve the separate compiler feature choices. |
| Toolchain | Reuse proposed D4 Jammy amd64 image manifest `sha256:ac4befbebb15782ed67eb5161525b7d4932ae76b678ccc74e55daba37a77e8ce`. Rust/Cargo 1.100.1, GCC 11.4, binutils 2.38, glibc 2.35-0ubuntu3.19, tar 1.34, gzip 1.10. recipe.sha256 references the exact historical packages, sysroot, index, compiler wrapper and archive recipes. Image execution and installed file re-attestation remain pending. |

Use two jobs, locked offline dependencies, no incremental compilation, generic x86-64, C locale, UTC, umask 022, fixed owner and archive modes, sorted paths and gzip -n. Derive SOURCE_DATE_EPOCH from the selected commit and record it. Do not silently reuse the D4 epoch. Remap all build, Cargo and Rust paths including the embedded runtime. Freeze a manager-specific recipe for both binaries and complete linker instrumentation on both builds. Use cc.compiler as a review input, never the incomplete cc.initial filter. The D4 wrapper expects 45 crates and one compiler workspace. It cannot serve unchanged for the manager.

## Distribution identities

Proposed V = 0.1.0-alpha.1, T = x86_64-unknown-linux-gnu. Keep manager release M independent of V. Current M = 0.1.0-dev.1 is development-only. Propose 0.1.0-alpha.1 for the first manager Alpha by a separate owner decision. Both tools currently share the kurumiup package version. No third version counter is implemented. A manager version change requires its own Cargo.toml, lock entry, CLI, bootstrap literal, records and tests to agree. Never edit the compiler lock for M.

| Unit | Exact naming rule and verification |
|---|---|
| Compiler and manager | Five ordered SHA256SUMS entries. release.v1, kurumiup-M.sh, kurumiup-M-T, kurumi-V-source.tar.gz, kurumi-V-T.tar.gz. Authenticate SHA256SUMS with SHA256SUMS.sigstore.json before trusting member digests. Authenticate bootstrap before executing it. |
| Standalone helper | H = kurumi-manual-M-T. H, H.sigstore.json, H.release.v1, H.release.v1.sigstore.json. Require both signatures, exact byte length and digest, version, commit, target, freshness and immutable external handoff under the [helper contract](../tools/kurumiup/MANUAL-DISTRIBUTION.md). No sixth compiler entry. |

The five-file snapshot binds V and M together. Preserve archived pairings and never replace published bytes. A manager-only update must have a separately approved publication namespace and compatibility plan for existing receipts. The historical compiler archive excludes the manager workspace. Resolve manager/helper source availability, notices and any source delivery obligations separately under PA-004 before fixing release contents.

Generate the release-specific bootstrap from the committed template only after the source commit exists. Record template, substitution recipe, explicit approved values and rendered digest. Never embed a commit's own hash into the source tree being committed. Keep release.v1 and helper descriptor external to the frozen tree. Independently match the declared commit to the approved export. For every output record role, filename, version, target, source commit/tree, recipe and environment references, size and SHA-256. Link signature bundles separately after signing. Repeat for each build root. No final output hashes exist yet.

## Trust proposal for explicit owner decision

| Decision | Proposed rule and missing inputs |
|---|---|
| Repository | Use the canonical owner-controlled Kurumi source repository. No local remote identifies it. Niri (@notniri) must provide the exact GitHub owner and repository. |
| Workflow | Propose .github/workflows/release.yml under review protection. Allow only an owner-approved protected release tag bound to the reviewed commit. Require a protected release environment with human approval. Deny PR, fork and arbitrary ref signing. Pin actions by full reviewed commit. Separate unprivileged builds from a signing job with contents read and id-token write only. Bind expected digests before signing. Grant no publication permission. |
| Identity | Propose the exact workflow certificate URI constructed from the approved GitHub repository, workflow path and full release tag ref. Proposed compiler tag v0.1.0-alpha.1 remains unreserved. Require independent inspection of the actual certificate claims and owner approval of the full literal before trust. No wildcard, regex, branch fallback or executable placeholder. |
| Issuer | Proposed literal `https://token.actions.githubusercontent.com` only. Unapproved. Both helper signatures and the compiler manifest must satisfy the same exact pins. |
| Verifier | Independently authenticate an official Linux amd64 Cosign release and record exact version and SHA-256 of /usr/bin/cosign. No installed candidate identified. The v3.0.2 reference in AUTHENTICATION.md describes arguments only. No version or hash selected. |
| Roots | Propose an independently authenticated Sigstore public-good TUF trust chain with owner-approved bootstrap root, metadata versions, target, hashes and retrieval record. Pin the exact offline /etc/kurumiup/trusted_root.json bytes separately from the TUF bootstrap root. No root file, hash or validity dates approved. |
| Offline operation | Pre-provision verifier and roots separately from release media. Require offline bundle, certificate, timestamp, transparency and signer checks with a trusted clock. Stop on missing, expired, revoked, mismatched or unverifiable evidence. No network fallback. Set a reviewed policy expiry bounded by accepted trust metadata validity. Distinguish certificate validity at signing from local policy validity at verification. |
| Rotation | Review updates outside the offline host through a separately authorized channel. Authenticate root transitions, check monotonic metadata and expiry, record old/new digests, test rejection and obtain approval before changing compiled and shell pins together. Block affected versions on compromise. Never silently revert to stale trust. |
| Release commit | Unset. Require approved scope, reviewed policy implementation and source export, explicit commit authority and acceptance of its exact resulting identity. |

These are design proposals. No GitHub, Cosign or root service was contacted. A workflow's effective permissions, identity claims, exact tool compatibility and root provenance require evidence before acceptance.

## Stop before F2

Request owner decisions above and approval for any necessary readiness edits. Keep trust disabled while resolving the external helper launcher, pin lifecycle, receipt compatibility and archive policy. Preflight PA-001 and PA-004 with authorized current evidence, including six manifest-only cases, GCC exception and glibc obligations. Preserve LOW-4, INFO boundaries, D-4/D-5 and the MEDIUM-1–3 gates. Real signed verification and clean-host qualification belong to later stages. Neither those stages nor the release are authorized.

Only after reviewed recipes, inputs, image identity, source commit and policy are frozen and a separate F2 authorization is given may builds start. Reuse previous fixtures, never previous binary acceptance. PA-001–006 and KRM-005/006/007 remain open.
