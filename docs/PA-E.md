# PA-E · Kurumiup technical record

**[PA-E technically closed by Niri (@notniri)](#technical-closure) on 2026-12-21.** Production trust remains disabled. Release approval is outstanding. The [release contract](RELEASE.md#pa-e--official-installer-and-manual-installation) governs both routes. [PA-D technical acceptance](PA-D.md#technical-acceptance) leaves all publication gates open. D4 archives are unsigned test material. Neither release signing nor live distribution is part of this plan.

## Architecture decision

Niri (@notniri) approved [ADR 007](adr/007-kurumiup.md) architecture for a permanent native Rust toolchain manager. Ship a separately versioned Linux x86-64 GNU executable, tested on the oldest supported host. End users need no Rust, Cargo or Python. Prove dynamic requirements separately from the compiler. Keep the [inspectable script requirement](RELEASE.md#pa-e--official-installer-and-manual-installation) through a small optional POSIX shell bootstrap with a documented manual equivalent. It only verifies and launches the authenticated manager. All persistent installation logic belongs to Kurumiup. Removing the script requires a separate release contract decision.

| Placement | Benefit | Cost |
|---|---|---|
| Existing Cargo workspace | Shared conventions, atomic CLI integration changes and one CI entry point | Changes the compiler lockfile, audit scope, release version assumptions and frozen dependency graph. Requires new evidence. |
| Separate repository | Independent release cadence, lockfile, privileges and security review | Extra CI and provenance infrastructure, cross-repository compatibility tests and coordinated metadata changes |
| Same repository, independent tools/kurumiup workspace (approved for Alpha) | Shared review and fixtures with a dedicated lockfile and version, easy later extraction | Requires explicit separate build, audit, source allowlist and CI gates. Root workspace tests will not cover it. |

No compiler crate dependency. Keep a versioned release record and contract fixtures as the boundary. Independently pin manager dependencies, build twice offline, compare bytes and maps and review licenses, advisories, ELF hardening and clean-host behavior. Include its sources and notices in the final signed inventory. Do not modify D4 evidence or inherit PA-C qualification.

Start with one binary and internal Rust modules. CLI and presentation call lifecycle operations. A local release reader supplies bounded untrusted bytes. Trust policy and verification produce a verified release bound to immutable inputs. Only that type reaches archive staging. The store owns receipts, lock, transaction recovery and activation. Host probes power doctor. Keep external commands behind narrow adapters. Never run package hooks or route normal compiler execution through a resident service.

## Public Alpha scope

Require local packages, signed metadata, a manual route, explicit versions, multiple installed toolchains, one user default and recovery. Defer channels, remote discovery, automatic updates, manager self-update, project overrides, proxies, global installation and other platforms. A future HTTPS reader must enforce download limits, redirect policy, authenticated freshness, expiry and replay defenses before selection. It must use the same verified release boundary. Alpha never contacts a registry or infers latest.

## E1 · Contract and prerequisites

| Proposed interface | Observable behavior |
|---|---|
| install VERSION --from DIR | Verify an exact local release. Activate the first installation. Subsequent installs preserve the default. Identical verified repeats succeed without changes. |
| update VERSION --from DIR | Require a newer explicit release, stage and switch atomically, retain previous version. Permit reactivation of the known highest digest after rollback. |
| default VERSION | Explicitly select an installed, reverified version. For a downgrade require rollback instead. |
| list / current | Show installed versions, target and active marker / report actual active version and pending recovery. No hidden selection. |
| rollback VERSION | Require an explicit older verified installed version. Preserve the high-water mark. |
| uninstall VERSION | Remove one owned toolchain under E4. Keep manager and other toolchains. Document independent manager removal. |
| doctor | Read-only diagnostics for host, PATH, verifier, policy, receipts, permissions, storage, failed transactions and native prerequisites. No automatic repair. |
| --version | Show manager version and target independently of the compiler, even on an empty installation. |

Validate canonical SemVer with numeric prerelease ordering. Reject ambiguous versions, path components, wrong targets and changed bytes for a recorded version. Allow explicit side-by-side installation of an older version without activation. Reject implicit downgrades, including after the last uninstall. Local history alone cannot prove global freshness.

Check Linux, machine, GNU libc, loader, required libraries, verification tools, filesystem capabilities, available space and ownership before mutation. The glibc floor remains provisional. Distinguish installation blockers from trusted procfs, cc, headers, linker, hard links and executable temporary storage needed by specific compiler operations. No sudo, shell startup edits or automatic dependencies. Report PATH conflicts and exact manual setup.

### E1 evidence and limits

The [independent workspace](../tools/kurumiup/README.md) uses Rust 1.100.1 and Cargo 1.100.1 locally. Manager lock SHA-256 `0422c73ddc16fbb355457b3dc8d38b29fae271b880e532d84eff8a23cc6e8d03` contains only kurumiup 0.1.0-dev.1. No third-party crates. Both cargo locate-project --workspace results pointed to the expected distinct manifests. Compiler Cargo.lock SHA-256 `1d9a322f8d1386c0ac289ae9aed97a0efa10e26edd13c79f53ff6525538e2265` and cargo tree --workspace --locked --offline -e normal,build output SHA-256 `c8786c21ae09205971a815aa2243bb70467fbeca1c7d5c8b2bf33945cd6254b4` matched before and after in the same checkout. No diff in compiler manifests or crates.

[Focused checks](../tools/kurumiup/TESTING.md) passed locally, three unit and five integration cases per profile, formatting and Clippy with warnings denied. E1 covers command syntax, version ordering, manager identity, preliminary read-only doctor and trust refusal. Store operations are unavailable. No extraction, registration, color banner or package verification yet. Confirm actual libc and loader compatibility, access, ownership, free space and filesystem semantics before enabling mutation in E3–E4. Cosign was absent on PATH. No signature, bootstrap or clean-host verification was attempted.

[Production policy](../tools/kurumiup/SECURITY.md) is disabled. GitHub Actions keyless signing is intended. The proposed issuer alone grants no trust. Confirm both exact pins with Niri (@notniri) before PA-F. Keep fixtures separate.

## E2 · Bootstrap and release authentication

1. Establish the verifier, trust roots, exact signer identity and exact OIDC issuer through an independently trusted channel. Both pins remain unset. Reject missing policy, patterns, substituted roots and failed certificate or transparency checks. Document rotation, compromise response and minimum supported manager version. A policy supplied only by a downloaded artifact cannot bootstrap trust.
2. Obtain the versioned manager ELF, bootstrap script, release record, SHA256SUMS and bundle as inert local files. Before executing **either** download, follow trusted manual instructions using [Cosign blob verification](https://docs.sigstore.dev/cosign/verifying/verify/) with both exact pins, then independently check the expected version, target, record and unique digests for script and ELF in private storage. Never pipe downloads into a shell. The authenticated script rechecks the ELF before launch. The verified manager installs itself through a bootstrap-only transaction with the E4 safeguards and independently verifies each compiler release. Separate manager and compiler identities, receipts and rollback histories. Require manual repeat of the trusted bootstrap for manager upgrades. No automatic self-update.

### Verifier trade-off

Recommend a separately trusted Cosign CLI for Alpha. Users must provision a compatible verifier, trusted root material, a valid clock and an offline-verifiable bundle, plus documented shell and checksum utilities for bootstrap. Pin and test verifier versions and offline behavior with network denied. Never fetch missing trust material silently. Fail closed on missing tools, stale or invalid policy, invalid bundles or any need for network access. Use trusted executable paths, fixed argv, a controlled environment and bounded diagnostics. Normal compiler execution and local version queries do not invoke Cosign. Allow safe local removal without it.

An embedded Rust verifier could remove the ongoing external executable dependency but increases dependency, trust-root update and verification parity work. It cannot authenticate the initial downloaded manager itself. Defer adoption until independently tested against the same positive and negative corpus. Never ship an unverified verifier beside the manager as its trust anchor.

### Release record and evidence

Propose a versioned release record covered by the same signed checksum list. Bind version, target, commit, script, source and binary filenames, expected sizes and member inventory with hashes. Avoid circular self-digests. Reject duplicate keys, aliases, malformed or extra records, missing files, wrong version/target and conflicting metadata. Store manifest, bundle and record for revalidation under current policy. Bound sizes before parsing. Hash the exact private bytes used for extraction. Never reopen an untrusted download by name after checking it.
PA-E uses isolated controlled fixtures and a test-only verifier boundary outside the shipped tool. Never add a production skip switch. Without approved signed fixtures, report authentic positive verification as untested. PA-F must independently verify real signed bytes and rejection cases after separate authorization. Include the installer, record and any new payloads in PA-004/005/006 review. Never edit the D4 manifests in place.

### E2 evidence and limits

On 2026-12-20 Niri (@notniri) accepted E1 and authorized E2. See [local authentication](../tools/kurumiup/AUTHENTICATION.md) for the exact release.v1 schema, bootstrap order, Cosign invocation and prerequisites. The release-specific bootstrap.sh template and native src/{policy,release,verify}.rs reject unset production trust. The shell independently rechecks its downloaded copy and each payload after external authentication. Native verification checks private bytes and returns no installation success. Do not run the template as a trusted installer.

Six focused fixture tests passed. Both manager profiles passed 9 unit and 5 integration tests each, plus formatting, Clippy with warnings denied and shell syntax. Identity, issuer, tool, root, manifest, record, snapshot, length, link, digest and bootstrap handoff controls exercised. The trusted subprocess in tests is a private argument/status stub. No actual Cosign binary, production policy, network-denied signature test, installation or signing. Confirm exact verifier compatibility, binary and root digests, validity, identity and issuer before enabling trust. No dependency or lockfile change. The compiler graph hash still matches E1.

## E3 · Store and safe extraction

Follow the [XDG Base Directory Specification](https://specifications.freedesktop.org/basedir/latest/). Resolve absolute paths once, use defaults for empty or unset values and ignore relative overrides with a diagnostic. Treat paths as untrusted until checked.

| Location | Contents |
|---|---|
| XDG_DATA_HOME (default ~/.local/share)/kurumiup | manager releases, toolchains/VERSION/TARGET, authenticated receipts, current and manager-current pointers, durable journal and store lock |
| XDG_CONFIG_HOME (default ~/.config)/kurumiup | Optional user preferences. No trust bypass or second active-version record. |
| XDG_STATE_HOME (default ~/.local/state)/kurumiup | Redacted operation history and diagnostic logs. Never required for recovery. |
| XDG_CACHE_HOME (default ~/.cache)/kurumiup | Optional disposable copies. Reverify before use. |
| ~/.local/bin | Stable owned links kurumiup and kurumi to the respective data-root pointers. Detect conflicting or stale links after XDG changes. |

Keep authoritative receipts, version history, journal and activation on the data filesystem. Do not rely on volatile runtime directories for correctness. Refuse root, unsafe ownership, writable-by-others ancestors, linked storage components and unrelated destinations. Trust the user account and home. Do not promise protection against hostile same-account writers.

Use restrictive umask, private directories (0700), exclusive creation, pinned directory descriptors and no-follow traversal. Serialize all mutations with a kernel lock held through cleanup. Refuse unsafe lock files and unsupported filesystems. Perform staging on the same filesystem as the version store. Never use shared temporary paths for executable publication.

Accept only the expected single gzip stream and versioned ustar root. Enforce count, name length, member, compressed and expanded byte limits against signed sizes and independent fixed ceilings. Reject absolute paths, backslashes, empty or dot components, traversal, duplicates, file/directory collisions, links, devices, FIFOs, sparse files, extension headers, bad checksums, truncation, nonzero padding and hidden extra payloads. Validate the complete allowlist including notices and modes. Stream regular files into exclusively created destinations without generic extraction. Ignore archived ownership, deny special bits, normalize permissions and verify every staged digest. No executable probing until authentication and tree checks succeed.

### E3 evidence and limits

Niri (@notniri) approved only the two direct crates and eleven listed transitive names for Kurumiup. [Dependency review](../tools/kurumiup/DEPENDENCIES.md) covers all 13 cache checksums and licenses, nine active on GNU Linux. Compiler lock, graph and source remain unchanged. No fresh advisory claim.

See the [binary profile](../tools/kurumiup/SECURITY.md#e3-extraction-boundary). Five focused tests, 19/19 debug and 19/19 release, rustfmt and Clippy passed. A separate synthetic verifier replay checked 30/30 real D4 binary files and the original compiler hash in a private test store. Preserve the distinction from real signature validation. The local sandbox maps system ancestors to UID 65534. Tests anchored storage at private descriptors. Full production XDG traversal on clean hosts remains unverified. No active installation, launcher, receipt, crash recovery or rollback.

Evidence in ~/.local/share/kurumi-evidence/pa-e3.p4v5xtur/ includes notes.md, failure summaries, locked dependency checks, manager.sha256, test logs and the independent archive fixture. SHA256SUMS digest `62545b00bdb9382cf8c949a11d3a33d52d99769c267b3a77388a2a213f7a1b0c`.

## E4 · Atomic activation and recovery

Apply activation steps only to first install, update, default and rollback. A side-by-side install commits the verified directory and receipt without touching either pointer. Manager bootstrap targets its own pointer.

1. Under lock, reconcile unfinished transactions and validate existing receipts, current target and public link. Abort on foreign or modified state. Record intended and previous identities durably. Keep the existing executable available while staging.
2. Check staged version, architecture, loader and a bounded CLI smoke test against the signed record. Flush files and directories. Publish the immutable version directory without replacing another entry. Prepare a temporary relative pointer in the same directory and atomically rename it over current. Create the stable public link exclusively on first install. The two directories do not form one atomic operation. Journal first-install link creation separately.
3. Verify through the public path before committing the transaction. On failure restore the verified previous pointer or remove only a newly created owned link. Sync parent directories and preserve failure diagnostics. If recovery itself fails, keep the journal and both trees and block further mutations pending recovery. On restart use journal phase, observed links and verified receipts to finish or restore. Never infer success solely from directory existence.
4. Keep at least the last verified version until explicit removal. Rollback reauthenticates the chosen receipt and rehashes installed bytes under lock before the same atomic switch. Reject revoked, unknown, modified or unverifiable targets. Preserve the highest known version across rollback.
5. Require an explicit switch before removing an active version with alternatives. For the last version, verify ownership and journal detachment of the public link before cleanup. Remove only known unchanged entries by descriptor, then empty owned directories. Refuse changed links, hard-linked files and unexpected content. Preserve user projects, shell files, unrelated versions and foreign paths. Report partial cleanup and make retry safe. Never recursively delete an arbitrary prefix.

### E4 evidence and limits

On 2026-12-20 Niri (@notniri) accepted E3 technically and authorized E4. The [transaction protocol](../tools/kurumiup/SECURITY.md#e4-transactions) covers the eight compiler lifecycle operations. Manager self-installation and manual routes remain separate. No production verifier pins have been approved. The policy still blocks production installation and selection.

[Tests](../tools/kurumiup/TESTING.md#e4-coverage) passed 29/29 debug and 29/29 release with formatting and warning-free Clippy. Fifteen SIGKILL checkpoints, simulated ENOSPC, real permission denial, failed public probing, tampered rollback, contention and foreign paths were exercised. Earlier lock failures and the Clippy diagnostic are preserved. The real D4 archive passed isolated installation, public version and removal with synthetic trust. Compiler SHA-256 `a27ea2a92e243d2d1992920b834c5d5edff35fa59ad91c250e48b2e4cd4a7365`. No clean-host XDG, physical disk exhaustion, power-loss or real signature claim. No compiler changes or new dependencies.

Evidence in `~/.local/share/kurumi-evidence/pa-e4.KEfzypOe/` includes notes.md, focused2.log, d4.rs, d4.log, baseline.log, manager.sha256 and final gate logs. SHA256SUMS digest `c46a777a6b2d8c08d4eaba4deec69020a4fa8f5c6ccfc6509020937bfb9d8747`.

## E5 · Manual route and UX

Provide a manual manager bootstrap without the script and a fully independent manual compiler route without Kurumiup. Document external Cosign verification, strict record and digest checks, bounded archive validation using reviewed system tools, private staging, version check, PATH, activation, rollback and removal. Require proof of equivalent extraction safeguards on supported hosts before accepting that route. Never fall back to blind tar extraction. Use a separate manual prefix. For manager removal preserve toolchains by default, refuse orphaning a broken launcher and remove only verified owned files. Preserve user configuration.

Use a compact pink pixel Kurumi banner on interactive setup, restrained subcommand output and clear next actions. No decoration for list, current, --version or redirected output. Respect --no-color and --quiet, keeping actionable errors on stderr. Document nonzero statuses for usage, prerequisites, trust, integrity, contention and recovery. Align release notes, compiler metadata and known limitations with PA-005.

### E5 evidence and limits

Niri (@notniri) accepted E4 technically and authorized E5 on 2026-12-20. See [manual setup](../tools/kurumiup/MANUAL.md), [output and exit codes](../tools/kurumiup/README.md) and the [trust boundary](../tools/kurumiup/SECURITY.md#e5-setup-boundary). The manager substore uses manager/current for the logical manager-current pointer. The standalone manual executable reuses E3 and E4 code in an independent prefix. It needs separate distribution approval and authentication evidence. No signed format changes or additional Cargo dependencies.

Evidence in `~/.local/share/kurumi-evidence/pa-e5.bq8vP2ay/` includes notes.md, manager.sha256, debug-final.log, release-final.log, pty-final.log, bootstrap-final.log, native.log and baseline.log. SHA256SUMS digest `972ea2bb67a2a18b0d720934c94fca6d1f32fb478899cd1bc768ba8aa7fe4a8f`. Both profiles passed 25 library and eight CLI cases each. A separate real debug manager probe in private storage used fixture trust. Bash and Fish PATH checks passed. Zsh was unavailable. Production Cosign and signer pins, actual full disk, power loss, end-to-end clean-host XDG and supported-host manual equivalence remain unverified. PA-005 and all existing gates remain open.

## E6 · Test and evidence plan

Use offline fixtures, disposable user homes and controlled clocks. Start with focused Rust unit tests for policy, SemVer and transaction states, then subprocess integration and isolated clean-host tests. Run the actual native binary and bootstrap separately with fixed argv and capture both streams and exits, following the CLI test conventions. Require a negative control that detects each failed invariant. No live accounts, secrets, downloads or real user installation.

| Layer | Cases and pass criteria |
|---|---|
| Policy and metadata | Unset or wrong signer/issuer, missing tool, invalid bundle, duplicate records, tampering, wrong target, downgrade and prerelease ordering. Reject before extraction or execution. |
| Archive | Valid D4 layout as data plus malformed fixtures for every E3 rejection class, boundary sizes and decompression limits. No writes outside staging. |
| Lifecycle | Empty current, manager --version, doctor without changes, fresh A, repeat A, side-by-side B, explicit default, update B in a separate case, explicit rollback A, tampered rollback, active/inactive and final removal. Compare executable hashes, receipt, version, modes, link targets and sentinel files after each step. |
| Faults | Inject interruption before and after each durable transition, ENOSPC, denied writes, failed smoke test, unsafe ancestors and simultaneous writers with barriers. Readers see complete old or new bytes. Reopen and prove recovery, lock release and safe cleanup. |
| Usability | TTY, redirected, quiet and no-color combinations, spaces in trusted paths, missing build tools, unsupported host and PATH collision. Assert exact status and streams. |
| End to end | All routes on isolated Linux GNU fixtures without Rust, Cargo or Python. Test missing Cosign, offline roots, changed XDG paths, distinct filesystems, corrupt bootstrap and independent manager removal. Separate CLI-only and native prerequisites. Exercise install through removal. Repeat final clean-host matrix and real signature checks at PA-F. |

For each run preserve fresh evidence outside the repository with revision, manager, script and fixture hashes, tool versions, environment, commands, stdout, stderr, status, before/after inventories, failures and SHA256SUMS. Verify from the index. Keep PA-C and PA-D evidence immutable. Review new dependencies or support changes before use. Follow [workspace gates](TESTING.md) for affected components and required phase checks. Submit PA-E results and unresolved risks for independent review and explicit owner acceptance before PA-F.

### E6 local evidence and limits

Niri (@notniri) accepted E5 technically and authorized E6 on 2026-12-21. Review directory `~/.local/share/kurumi-evidence/pa-e6.97DDS7lL/`, entry point REVIEW.md and independent prompt PROMPT.md. Verify SHA256SUMS first. Candidate is the E5 manager.sha256 snapshot, 27 files outside the tracked baseline. No manager or compiler changes. E3 through E5 historical indices and 59 entries verified, plus both E5 debug binaries. E1 and E2 standalone raw logs unavailable. E5 results reused (33 cases per profile). Cached crate and license inventory matched all 13 locked external crates, nine active.

New disposable Linux namespace integration covered 21 commands and four negative cases. Both routes exercised D4 compiler version and hash checks with separate homes for data and launchers on different filesystems. Missing verifier and changed payload rejected. Only a test copy used synthetic policy and a checksum stub. No Cosign proof. Production remained disabled. Network namespace creation failed, so no claim of network isolation. No downloads or live services. See REVIEW.md for the exact boundary.

At initial E6 review LOW E6-01 remained open. Both CLI front ends panic with exit 101 on a closed stdout pipe for --version. Handle output failures explicitly and test both streams before claiming complete automation behavior. No source remediation in this review.

### E6 correction review

Niri (@notniri) accepted DeepSeek's **CONDITIONALLY READY FOR OWNER ACCEPTANCE** decision and authorized corrections on 2026-12-21. This is not final PA-E acceptance. Preserve the initial review archive at `~/.local/share/kurumi-evidence/pa-e6.97DDS7lL.tar.gz` with SHA-256 `66f7d076ea79e9993590126919439618807f6971e374071f228162f9f251c35a`. Separate evidence is under `~/.local/share/kurumi-evidence/pa-e6-fix.63xMsuQg/`.

| Finding | Local disposition |
|---|---|
| LOW-1 | Both native CLIs return owner-approved 6 for failed stdout writes or flushes. Stderr failures preserve status. Tested closed pipes on both routes. |
| LOW-2 | Corrected pre-mkdir and stage-open cleanup. Tested six injected failure points, two actual denied mkdir calls, retries, previous selection and interrupted recovery. Retain state on unsafe cleanup. |
| LOW-3 | Shell and Rust distinguish missing verifier, missing root and rejected symlinks. Tested both roles, signed-input path rejection and disabled trust. |
| LOW-4 | Historical raw E1/E2 logs remain unavailable. See coverage mapping below. |
| LOW-5 | Doctor ignores PATH Cosign candidates, inspects the two fixed paths, reports system glibc and data volume capacity where available. No verification, write probe or runtime support claim. |

E5 continuity map for LOW-4. In pa-e5.bq8vP2ay/debug-final.log and release-final.log, E1 maps to host::paths, version::release_order, policy::no_production_authority, manager_identity_without_home, reject_invalid_requests, no_policy_override and doctor_is_read_only. E2 maps to exact_bytes_are_private, reject_before_parsing, reject_manifest_variants, metadata_and_limits, reject_links_and_missing_files and bootstrap_gate. These later tests support behavior continuity only. They cannot recreate historical raw results, binaries, environments or real trust. No historical files were regenerated.

Current workspace checks passed 27 library cases including the crash worker plus 10 CLI cases per debug and release profile, format, shell syntax and warnings-denied Clippy. No rerun of compiler, PA-C or PA-D suites. See [INFO boundaries](../tools/kurumiup/SECURITY.md#independent-review-boundaries) and [mandatory PA-F gates](RELEASE.md#mandatory-pa-f-acceptance-gates-from-the-pa-e-review). The E6 integration stub checked checksum agreement only. It did not validate signer or issuer arguments. E2 fixture argument checks do not prove cryptography either.

### E6 follow-up decision

On 2026-12-21 Niri (@notniri) technically accepted the corrections and approved the [four-file helper architecture](../tools/kurumiup/MANUAL-DISTRIBUTION.md). LOW-4 remains a documented evidence gap. The E5 continuity map does not recover the missing records. The existing 37/37 results per profile apply to the correction snapshot only. This follow-up changes documentation alone. No real signed artifact, production trust decision or verified launcher is supplied.

**At submission.** Short independent follow-up and final owner acceptance were pending. [MEDIUM-1, MEDIUM-2 and MEDIUM-3](RELEASE.md#mandatory-pa-f-acceptance-gates-from-the-pa-e-review) remain mandatory and open. PA-001–006 and KRM-005/006/007 remain open. PA-F is not authorized.

## Technical closure

On 2026-12-21 Niri (@notniri) reported DeepSeek’s follow-up verdict **READY FOR OWNER ACCEPTANCE** with no new CRITICAL, HIGH or MEDIUM blockers and granted final technical acceptance of PA-E. The owner reported 63/63 follow-up and 49/49 correction manifest entries verified. Accepted debug and release evidence is 37/37 per profile (27 library cases including the worker and 10 CLI cases). No rerun for this documentation change.

| Preserved under ~/.local/share/kurumi-evidence/ | SHA-256 of the named file |
|---|---|
| pa-e6-followup.Vz8mseW7.tar.gz | `81eb865a858f807aa60ceb05dc0df9c34528effb797223480f3385aaf6c3632f` |
| pa-e6-fix.63xMsuQg/SHA256SUMS | `52367a77c926566ac2533f6327a6498b46c194d6eb3c57bef1cc122f38d1c000` |

LOW-1/2/3/5 corrections stand. LOW-6 moved the existing three-cell approval row intact to the owner log. LOW-4 remains an accepted limitation. E1/E2 raw evidence is missing and later tests cannot replace it. Preserve the [INFO boundaries](../tools/kurumiup/SECURITY.md#independent-review-boundaries).

Technical acceptance grants no release or legal approval. The disabled policy and fixture checks do not establish real cryptographic trust, clean-host support or immutable helper execution. [MEDIUM-1 through MEDIUM-3](RELEASE.md#mandatory-pa-f-acceptance-gates-from-the-pa-e-review) remain mandatory and open. See the [proposed PA-F plan](PA-F.md). Execution requires separate approval.
