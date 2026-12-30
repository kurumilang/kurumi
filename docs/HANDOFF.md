# Kurumi · PA-F4a release candidate

Local branch based on frozen commit `0d1ca85097fcf118c886015242aa3da5bbb64fd4`. Keep the accepted compiler proofs and the previous wrong-ref denial in their original scope. The [disposable marker](../tools/release/README.md#disposable-signing-marker) needs live authorization and evidence. The producer stays secret-free. No merge, replacement freeze, tag or release authorization follows from local tests.

The owner authorized a fourth detached signature for kurumi-launch in the same job and a controlled rollback pair for Alpha.1 qualification. No live signing permission follows. [Offline verification](../tools/release/README.md#offline-bundle-gate) requires all four bundles. The script pins the launcher after both tool builds. Keep the independently authenticated bootstrap, external verifier, approved root and launcher delivery requirements. No test fixture can authorize a production rollback.

Before the next freeze, include all four workflows, installer sources, updated notices, packaging and verifier recipes in provenance. Bind the final merged identity and check time-sensitive trust and budget again. Use the [release sequence](PA-F.md) for the probe, independent builds, fresh maps, actual license review, signing, clean-host evidence and owner decision. Preserve the old evidence on failure and check live state before resuming. No automatic retries.

## Historical PA-F1 handoff

**Accepted · F1-01 private transfer accepted by owner, 2026-12-26.** Private main at `f119060903dbac6bc9fa4d4bd20a656bc6e06156`. Workflow 469363346, run 51990732890, owner-reported job 160748124746 (ID absent from saved log), artifact 17928827299. The runner receipt, downloaded 408-byte ZIP and two exact inert files agree. SHA-256 `3793ba474e927dca398f99edb4ff1fe3547e73d89550c6a73a830513c1165b44`. Saved logs confirm the pinned upload action and read-only Actions, Contents and Metadata. Cleanup recorded for both temporary variables. Private evidence manifest `PRIVATE-TRANSFER.sha256` digest `a3e70839b87d25523bb9f34843c22de3a6fb0e0406de189e8c433cd6f281349b`. No live re-query.

Account checks now pin user ID 283932871 and reject reruns. The local billing helper checks singular `budget_product_sku` for exact `actions` and enforces the zero paid cap. Run 51983832067 failed on HTTP 415 after upload. Actions ZIP requests now use `application/vnd.github+json` while release assets keep `application/octet-stream`.

**Current · 2026-12-27.** The owner approved activation of timestamp 872 for offline F1 inputs. The private pa-f1-tuf-active selection records root 16, timestamp 872, snapshot 166 and targets 14. Direct evidence remains in pa-f1-tuf.0FLENmpb/direct-vxjsaewg/. Rechecked signatures, expiry, earlier floors and hashes. Timestamp digest `a9086a032986cb4b50d727270750d28970bdcb3d16b01924e54647da406377cb` expires 2027-01-02 13:19:45 UTC. Reject expired metadata and rollback to 867. No production pin or policy changes.

**Draft route retired.** Private main 816efec97ba6099434e90610017ce3ef0ef19344, run 52110057841, job 161130736509. Owner read succeeded. The read-only runner returned 403 without a unique route in the log. Cleanup confirmed. Preserve pa-f1-draft.1cE7ROcT. Never retry as production intake.

**Accepted · private sealed-test only · 2026-12-27.** Owner accepted commit `4ec3ad421d661d7e982b239b7ce6ba3b8d30130f`, producer 469363346, run 52112329899, job 161138025754, artifact 17977576690. The 217-byte unreferenced ciphertext was readable by the owner and read-only runner. The 351-byte ZIP contained only sealed.gpg. SHA-256 `11c951a61aaa78d48a7cc7c6ee6040c6d281c923b89359276dbf89b35d30dd81`. The receipt, saved independent download, local decryption result and Actions/Contents/Metadata read permissions agree. Private sealed-run manifest `3be04dcdfd01761a5c082b87f161202401d190718d891106896642c899c348ce` verified 26/26. No retry. Treat the test key as permanently spent and the blob as potentially recoverable indefinitely.

**Cleanup.** The original helper blocked its own repository identity lookup. The separate sealed-test-fixed.py (`20191d92cf6bb5b61828877fed14eee3eba4641224eabc98462dbe37c12f6bc6`) additionally permits GET on the exact repository path only. Both temporary variable deletions returned 204. The owner independently reported an empty variable list. Original helper and failed draft evidence retained.

**F1 review follow-up · 2026-12-27.** The independent review reported four LOW findings and no higher findings on the five-file candidate. LOW-1 rejects inherited GnuPG settings in preflight and binds the exact package, numeric version and executable digest to the owner-approved release record. LOW-2 rejects unsafe file modes and rechecks debug state before key use. LOW-3 adds negative controls. The sixth path, test_workflow.py, supplies the updated fixture. LOW-4 passed 38 offline release tests using real local GnuPG on inert inputs and simulated hosted APIs, Ubuntu checks and signing failure. No new hosted run. The original review evidence remains separate. Reconcile the final commit, tree, epoch, workflows and manifests before owner freeze approval.

**Still open.** Review the [Ubuntu pins and size limits](../tools/release/README.md#signing-runner-evidence) and the candidate input manifests before selecting a final commit. No hosted GnuPG execution, production capacity, public environment isolation, guaranteed key disposal, production leakage check or signature follows from the private transfer. Require fresh TUF, independent technical review and owner freeze approval. Keep the [F1 checklist](PA-F.md#f1-freeze-checklist), PA-001–006 including PA-004, MEDIUM-1/2/3 and KRM-005/006/007 open. No freeze or F2.

**Earlier decisions** · [F1 decision brief](PA-F1-decision.md). Network results technically accepted. Niri (@notniri) approved [kurumilang/kurumi](PA-F1-decision.md#release-repository-decision--2026-12-21). Four exact initial trust inputs accepted. Enforceable ref controls and actual Kurumi certificate match pending. No F2.

Stay private on GitHub Free. [Owner decisions and trust steps](PA-F1-decision.md#owner-decision-packet--free-organization-plan) and [PA-004 report](LICENSE-INVENTORY.md#pa-004-review-report) are proposals. Separate owner decisions required for public visibility and protection activation. Local history review recorded below. No Kurumi release authority enabled.

Niri (@notniri) is sole release authority. Keep independent technical audits without a second human vote. Rust and bootstrap changes bind time, selection and signer constraints while remaining disabled. [First trust procedure](PA-F1-decision.md#independent-trust-ceremony--completed) uses the independently signed Arch package. Niri (@notniri) reported native ownership and signed Arch v16 comparison passed. Four digests match the correction manifest. The owner approved these exact hashes only. See the [candidate and privacy decision](PA-F1-decision.md#candidate-inventory-and-privacy-disposition). The local privacy review under ~/.local/share/kurumi-evidence/pa-f1-privacy.VSmOhnse/ found personal paths and attribution metadata. Resolve disclosures before publication. Recheck the final delta. No Git history changes or F2.

**Historical** · [F1 preparation lab](PA-F1-lab.md) · launcher and link fixtures only. Network acquisition, real verification and fresh scans blocked. No F2 approval.

F1 network follow-up · 2026-12-21. Owner-terminal helper ~/.local/share/kurumi-evidence/pa-f1-network.ogbo78Ww/f1.py (SHA-256 9ad06669d0e6ff56497ea204101eee65435f2c121e0546c705c101a74f0cc34a). Sandbox IPv4 and IPv6 socket creation returned EPERM before DNS. The locally removed libcrypto-awslc.so.1 was recovered for cargo-audit only from a pinned signed Arch cache without installation. Both adapters passed on the old RustSec snapshot. Await a user-terminal run and review its fresh manifest, network results and trust prerequisites. The [upstream KMS procedure](https://docs.sigstore.dev/cosign/system_config/installation/) checks the Cosign publisher, not Kurumi keyless identity. The v16 pin plus CDN and GitHub agreement cannot confer independent owner trust. MEDIUM-1, PA-001 and PA-004 remain open. No F2.

2026-12-21 follow-up result · pa-f1-net-20261221T140300Z-q3_4hgba verified 62/62. Both RustSec and OSV scans passed for each workspace. The helper's artifact.pub pin transcription error blocked Cosign. See ~/.local/share/kurumi-evidence/pa-f1-network.ogbo78Ww/fix/RESULT.md and SHA256SUMS. Corrected the pin from earlier signed targets in a separate copy. Reused downloaded evidence offline. OpenSSL KMS, Cosign v3.1.7 KMS and upstream keyless verification passed. Wrong bytes, identity and issuer rejected. No need to rerun the original script. Both deprecated flags retained. Independent initial owner trust, final frozen scans, Kurumi signatures and clean host acceptance remain open. No F2.

Niri (@notniri) closed [PA-C](PA-C.md#final-acceptance) on 2026-12-20 for `e2a20acf43f6f3cc9d4981071581b250663342c4`. DeepSeek returned **READY FOR OWNER ACCEPTANCE** with two LOW documentation findings and no CRITICAL, HIGH or MEDIUM findings. LOW-1 records the later VM authorization and completion. LOW-2 documents the [C5 locale requirement](PA-C.md#replacement-c5-portability). Preserve all evidence, including failed probes, stopped containers and the unchanged review scripts.

[Replacement C2](PA-C.md#replacement-c2-verification-and-c3-reference) verified for e2a20ac, 810/810. C3 verified (57/57 isolated, 11/11 Arch). [C4 verified](PA-C.md#replacement-c4-behavior), 309/309. [C5 verified](PA-C.md#replacement-c5-portability), 42/42 hardened ELFs, 126/126 executions and negative controls. Niri (@notniri) accepted C5 and authorized the verified Ubuntu 22.04.5 ISO and offline VM. Owner-acquired media verified (16/16 and local gpgv replay). Owner-run provisioning and offline precheck complete (guest screenshot, QEMU exit 0). Temporary NAT is over. Guest screen reported 42/42 ELF checks passed, QEMU exited 0. Guest screen reported 13/13 CLI checks passed. Both shutdown records verified (exit 0, empty stderr). All 247 guest log hashes matched. See the [VM review package](PA-C.md#replacement-vm-review). Temporary guest network permission expired.

Niri (@notniri) accepted D-1 through D-3 following DeepSeek’s conditional pass and local [follow-up](PA-C.md#independent-review-disposition). D-4 and D-5 are accepted Alpha scope limitations. Revisit concurrent mutation before expanding the security model and Linux-specific flags before OS or linker expansion.

**PA-D decision.** On 2026-12-20 Niri (@notniri) accepted [PA-D1–D5 technically](PA-D.md#technical-acceptance) after DeepSeek returned READY FOR OWNER ACCEPTANCE (0 CRITICAL, 0 HIGH, 2 MEDIUM, 2 LOW). Baseline c736c11 plus the recorded D3 overlay and D4 staging. Preserve both builds and ~/.local/share/kurumi-evidence/pa-d5.M70JcXet/REVIEW.md. PA-F must qualify the changed compiler and capture complete maps for both builds. Script identities and scan limitations are documented. No legal acceptance. PA-001–006 and KRM-005/006/007 stay open, including PA-004’s six manifest-only checks and GCC/glibc obligations.

**Current decision.** Niri (@notniri) accepted [PA-E technically](PA-E.md#technical-closure) on 2026-12-21 following DeepSeek’s READY FOR OWNER ACCEPTANCE. Follow-up 63/63, corrections 49/49, prior debug and release 37/37 each. LOW-6 table placement corrected. LOW-4 remains documented. Production trust stays disabled.

**Next decision.** Niri (@notniri) accepted F1 inventory, the Jammy baseline, independent manager Alpha version, GitHub Actions keyless, release.yml and the exact GitHub issuer. See [F1 preparation](PA-F1-preparation.md). Four targeted fixture cases passed. Cosign 3.1.7 is a candidate only. Resolve PA-001/004, repository and signer, verifier and roots, immutable launcher, map instrumentation and commit before freeze. All prior gates and MEDIUM-1–3 remain open. F2 is unauthorized.

## PA-B accepted · historical

On 2026-12-19 Niri (@notniri) accepted the independent CONDITIONAL PASS after targeted re-review. [M1 and M3](PA-B.md#deepseek-review-disposition) are satisfied for the frozen PA-B snapshot only. No security waiver or distribution approval. Preserve the target evidence and the backup at ~/.local/share/kurumi-evidence/pa-b.AszCbqns/.

**Still open.** PA-001 requires fresh RustSec and OSV checks at PA-F using remediated tools where feasible. PA-004 requires qualified review of GCC and glibc obligations, actual archive and downstream notice reconciliation at PA-D and final verification at PA-F. KRM-005 and HIGH KRM-006/007 remain open under the [release contract](RELEASE.md). Independent candidate verification and separate Alpha-only owner acceptance remain mandatory.

No push, signing, publication or deployment authorized.

## PA-A accepted · historical

Niri (@notniri) accepted the release-readiness assessment against 9b6aa2d1bab058fff3f5d8dba4475a3ff2c21c96 and approved the PA-A contract and its local commit. The [Public Alpha contract](RELEASE.md) records the approved product, technical version, GNU target, source and binary distribution, licensing, signing method and feature freeze. The official installer belongs to PA-E.

All six release gates remain open. glibc 2.35 is a candidate. The owner must select exact signer and issuer pins before signing. KRM-005, KRM-006 and KRM-007 stay open and require independent final-candidate verification and explicit owner risk acceptance. No release checks ran in PA-A. PA-B alone is authorized next. No PA-C, signing, publication or Phase 6 authorization. Preserve unrelated AGENTS.md and local skill changes.

## Phases 5.5A–5.5D accepted · historical

**State.** Niri (@notniri) accepted D on 2026-12-19 against 0461fb2 and authorized its local commit. All four [stages](PHASE-5.5.md) are accepted. Modules use pinned Linux source handles, a frozen graph, declaration identity across aliases and file-relative fault locations. Both fmt modes parse only the selected file. [ADR 006](adr/006-module-imports.md) distinguishes missing imports and duplicate bindings (K1107, exit 1) from permission and read failures (exit 2).

**Independent review reported by Niri (@notniri).** READY FOR OWNER ACCEPTANCE with zero CRITICAL, HIGH, MEDIUM or LOW findings. Passed 7/7 module compiler tests, 4/4 parser tests, 1/1 source loader test, nine distinct CLI integration and formatting tests and 49 native aggregate scenarios per optimization setting (98 total). The reviewer reproduced byte-identical ELF output across project directories, deterministic diagnostics and isolated standalone execution. Filesystem security and module semantics matched the approved contracts.

**Previously recorded local evidence.** [Workspace checks](TESTING.md#d--local-verification-2026-12-19) passed with 132 tests per profile, E-02, E-03 and internal E-04. Each Miri model passed 14 Rust runtime tests, excluding native code and C.

**Open.** KRM-005 remains open pending explicit closure. KRM-006 and KRM-007 remain HIGH for async and foreign roots and result handoff. [Snapshots](SECURITY.md#module-snapshots) require trusted Linux procfs and stable per-file reads, without graph-wide atomicity. Public distribution still requires clean-host and minimum glibc validation, RustSec review, binary redistribution licensing and owner approval. Full E-04 and E-05/E-06 remain outstanding. Stop after D closure. Phase 6 and Public Alpha require separate authorization. Preserve unrelated AGENTS.md and local skill changes.

## Phase 5.5C accepted · historical

**State.** Niri (@notniri) accepted Phase 5.5C on 2026-12-19 and authorized its local commit against 7478365, including [standalone unit propagation](adr/005-result-propagation.md). No runtime, dependency or public ABI changes.

**Scope.** Under crates/, compiler/src covers Result layouts, contextual construction, exhaustive matches, propagation and guarded MIR. cli/src/format.rs handles postfix spacing. native/src/lib.rs stages Err into the private registered result range before reverse cleanup. See [error-edge ownership](MEMORY-MODEL.md#phase-55-aggregate-roots), [ABI rollback](ABI.md#phase-55-private-aggregates) and the [slot observer](../crates/native/tests/results.c). In particular, Err carries language-level roots with status 0. Status 70 and terminal 71 cannot be caught by matching or propagation.

**Independent review reported by Niri (@notniri).** READY FOR OWNER ACCEPTANCE with zero CRITICAL, HIGH, MEDIUM or LOW findings. The reviewer passed 9/9 Result compiler tests, 3/3 CLI Result tests and 37 native aggregate scenarios per profile (74 total). Static review covered semantics, MIR, GC, ABI and propagation invariants. Code and tests supported the observer correction. The reviewer did not reproduce the original SIGSEGV.

**Previously recorded local evidence.** [Checks](TESTING.md#phase-55-required-regressions) passed with 120 tests in each profile, 37 aggregate scenarios per optimization setting, E-02, E-03 and internal E-04. Stacked Borrows and Tree Borrows each passed 14 Rust runtime tests under Miri. This excludes C and generated code. The initial Result observer missed one slot for a projection on an unselected arm. Corrected the map and added an explicit frame-size assertion.

**Open.** KRM-005 awaits module identity and end-to-end review. KRM-006 and KRM-007 remain HIGH and open for async and foreign roots and result handoff across those boundaries. KRM-009–014 retain their later gates. Full E-04 and E-05/E-06 remain outstanding. Public distribution requires clean-host and minimum glibc validation, RustSec review, binary redistribution licensing and owner approval.

**Next.** Stop after local C closure. Phase 5.5D, publication and deployment require separate owner authorization. Preserve unrelated AGENTS.md and local skill changes.

## Phase 5.5B accepted · historical

**State.** Niri (@notniri) accepted Phase 5.5B on 2026-12-19 and authorized its local commit against 760e67a. No tag or publication. [Stage contract](PHASE-5.5.md) and [ADR 004](adr/004-diverging-matches.md) record the scope and owner decision. All-returning matches satisfy an expected type. Independent inference without one fails with K1104. No bottom type.

**Changes and audit targets.** Under crates/, compiler/src implements canonical Option layouts, suffixes, exhaustive matches, guarded payloads and continuation-aware MIR. Review return edges, alias-safe reads across arm assignments and EndBorrow ordering. native/src/lib.rs emits full-width tag checks and zeroed inactive ranges. cli/src/format.rs uses parser roles for angles and suffixes. No runtime or dependency changes. See compiler/tests/options.rs, cli/tests/native.rs and native/tests/aggregate*.

**Independent evidence reported by Niri (@notniri).** The initial review blocked acceptance on one MEDIUM finding in check_match and projection handling. The focused re-review confirmed its resolution, passed all 11 Option tests and found no new blocking regression. Verdict READY FOR OWNER ACCEPTANCE. The broader results below are local.

**Local correction.** compiler/src/semantic.rs now propagates mandatory-child divergence independently of missing types. Arm coverage, scopes and bodies are checked even when the payload type is unavailable. Projection and overloaded addition avoid dependent diagnostics. The three new compiler/tests/options.rs regressions failed before correction and passed afterward (11 focused tests). No MIR, runtime or ABI change. Locked offline gates passed with 108 tests per profile, including the [24-mode oracle](TESTING.md#phase-55-required-regressions), E-03 and internal E-04. E-02 reproduced. Stacked Borrows and Tree Borrows each passed 14 Rust runtime tests. Miri excludes C and generated code.

**Limit observation.** Local debug CLI builds at (explicit ABI words, cleanup words) reported K1110 at (258, 65536) and the lowering cleanup limit at (258, 66048) and (256, 66048). All exited 1 without an executable. [Budgets](SECURITY.md#phase-55-budgets) specify no priority between simultaneous native violations. Keep bounded lowering before signature validation.

## Phase 5.5A accepted · historical

**State.** Neon approved phases 0–5 through local `23f22af` (0.1.0-alpha.1). Niri (@notniri) accepted Phase 5.5A after independent re-review and authorized its local commit. No tag or public compiler release.

**Scope.** Single-file nominal structs, immutable fields, whole-value replacement, projections, `()`, reserved names and formatting. See [contracts](PHASE-5.5.md) and [verification](TESTING.md#phase-55-required-regressions). KRM-005 remains open for constructors and cross-module identity. KRM-006/007 remain HIGH for future variants, propagation, async and foreign roots. KRM-009–014 retain their later gates. Full E-04, E-05 and E-06 remain outstanding.

**Independent re-review.** The owner reported READY FOR OWNER ACCEPTANCE. All three findings from the initial blocking review were resolved. No new blocking regressions were identified. The notes below describe the corrections and local evidence. Paths are relative to crates/.

- **HIGH.** native/tests/aggregates.rs and aggregate.c now cover true and false paths with different root identities at a real join, post-join allocations, C wrapper rejection on entry and both exit paths, and exactly one fatal detach. [No failure-only managed use exists in A](MEMORY-MODEL.md#phase-55-aggregate-roots).
- **MEDIUM.** cli/tests/native.rs covers mixed signatures and both result conventions at 255–257 explicit words. native/src/placement.rs and native/src/lib.rs test distinct MIR, root plan and concrete call placement failures. The slot oracle checks bools, pointer-shaped scalars, empty values and reordered fields.
- **LOW.** Mode 5 reproduced a stale scalar 42 before detachment. native/src/lib.rs now clears both published ranges on rejected leave. Mode 14 checks all four words before terminal detachment. Optimized x86-64 PIE inspection showed two rollback calls before kr_fatal_v1. Running without compiler access printed BA.

**Previously recorded local results.** No independent rerun counts were supplied. Locked offline gates passed, 95 tests per profile with no failures or ignored cases. E-02 reproduced, E-03 and internal E-04 passed. The [aggregate oracle](TESTING.md#phase-55-required-regressions) passed 15 scenarios per optimization setting. Stacked Borrows and Tree Borrows each passed all 14 Rust runtime tests. Neither model covers generated code or C. No dependency changes.

## Focused review · 2026-12-18 · historical architecture findings

Owner-supplied DeepSeek V4.1 Flash report reconciled against `23f22af` and the proposed specs. Static evidence only. Paths below are relative to crates/. H1/H2 and M1–M3 overlap the earlier review.

| Finding | Assessment and evidence | Proposed disposition |
|---|---|---|
| HIGH H1 | Confirmed. runtime/src/abi.rs:57–75,112–129 leaves top intact on rejection. native/src/lib.rs:309–316 and native/src/support.c:50–57 can pop again up the stack. | A [terminal detachment](ABI.md#phase-55-private-aggregates) before storage expires. |
| HIGH H2 | Partial. Reject the existing assignment alias claim. compiler/src/mir.rs:171–180,306–309 already produces a fresh call result before assignment. Lines 500–512 compare local IDs only. | A [interval verification and caller roots](MEMORY-MODEL.md#phase-55-aggregate-roots). |
| MEDIUM M1 | Confirmed. compiler/src/mir.rs:329 permits 256 parameters. native/src/lib.rs:86–95 adds two hidden words, so 255 and 256 scalar inputs would fail. | A [separate budgets](SECURITY.md#phase-55-budgets). |
| MEDIUM M2 | Confirmed. compiler/src/semantic.rs:216–288 tracks statement returns. compiler/src/mir.rs:223 expects a value. | B/C [continuation and cleanup](TYPE-SYSTEM.md#phase-55-judgments). |
| MEDIUM M3 | Confirmed. compiler/src/lib.rs:35–39 and native/src/support.c:18–25 use file-local offsets. Recursive export checks were unspecified. | D file-qualified faults and transitive public surface checks. |
| MEDIUM M4 | Partial. ABI already required two aggregate addresses. native/src/lib.rs:210–216 erases unit and uses i8 bool. | A specify null pairs, tag-only payloads and conversion. |
| MEDIUM M5 | Partial. Entry main and symlink rejection were specified. cli/src/main.rs:65–73 reads one path. No graph snapshot or inode policy. | D [pinned directory and frozen snapshots](PHASE-5.5.md#55d--modules-and-imports). |
| MEDIUM M6 | Partial. compiler/src/diagnostic.rs:42–66 already preserves 100 ordinary reports. ARCHITECTURE defines sorting, not graph consumption order. | D deterministic charging and global termination. Reject truncation at exactly 100. |
| LOW L1 | Partial. SPEC already schedules A. compiler/src/lexer.rs:163–172 currently allows the names. | Reserve codes in the plan. Owner must approve source break. |
| LOW L2 | Deferred. compiler/src/semantic.rs:5 has primitive types only. ARCHITECTURE forbids persistent local IDs. | Keep constructor keys extensible, borrows synchronous and FFI separately marshaled. |
| LOW L3 | Rejected as a conflict. compiler/src/semantic.rs:81–91 requires unit main. RUNTIME reserves application exit 1 for future use. | Defer Result entry points. |
| LOW L4 | Confirmed. C specified private storage without a reuse policy. No propagation in compiler/src/mir.rs:223–311. | C charge one disjoint return scratch per activation. |

H1, H2, M1, M4 and A-specific L1 changes now await implementation review. Remaining proposals belong to later stages. No safety finding is closed by this design review.

## Owner-reported project updates

- The official Kurumi logo has been selected.
- [Official documentation](https://kurumilang.gitbook.io/kurumi-docs) and [public editor extension repository](https://github.com/notniri/kurumi-vscode).
- Open VSX approved namespace request #17289. The editor extension `kurumilang.kurumi` v0.1.0 is published.
- The next milestone is a publicly distributable compiler alpha after Phase 5.5, subject to the release checks above and explicit owner approval.
- Phase 6 expansion has been discussed. No expanded specification has been approved.

## Phase 5 · 0.1.0-alpha.1 local candidate approved by Neon

Phase 4D closed locally in `a2282d2` with KRM-032 correcting the KRM-016 review status. Neon independently verified the local candidate without new functional findings. No tag or publication.

- Inspect the CLI formatter, shared private staging directory and file tests in crates/cli. Check line comments before EOF, prefix minus, operator continuation, byte limits, lock failures and replacement races. Formatting requires a semantically valid single-file program. See [file safety limits](SECURITY.md#formatting).
- Cargo.toml and the four workspace lock entries carry 0.1.0-alpha.1. No registry changes. Review README, CHANGELOG and examples/factorial.krm. [Verification](TESTING.md#alpha-candidate) passed 82 tests in each profile and a fresh local install.
- Clean-host installation, a supported glibc baseline, automated RustSec auditing and final binary notice review remain open. KRM-006 and KRM-007 remain HIGH for the scopes below. No Phase 5.5 implementation, E-05, E-06 or release authorization.

## Phase 4D · Approved by Neon (historical)

Phase 4C closed in `a320401` after Neon verified E-03. Neon approved Phase 4D including Miri, E-02, E-03 and the internal E-04 subset. No dependency changes.

- **KRM-031 (LOW)** corrected in crates/native/src/lib.rs. Review the unsigned carry branch, status 70, byte offset and balanced failure cleanup in crates/native/tests/elf.rs. KRM-008 now reflects Phase 3 approval.
- **KRM-006 (HIGH, open)**. Current MIR treats user calls, literal construction and string concatenation as collecting. Backward liveness, forward replay, E-02 controls and E-03 stress cover current slots, temporaries, recursion and branch deaths. Native counts do not prove identity on every path. Future aggregates, globals, suspended state and foreign roots require new coverage.
- **KRM-007 (HIGH, open)**. Current allocation results start null, publish on success, remain null on controlled failure and clear on pop. String return handoff relies on non-collecting removal and publication. The private E-04 subset checks allocation slots. No aggregate construction, async handoff or public binding evidence yet.
- Review runtime abi.rs and heap.rs boundary checks, experiments/e03/graph.rs, crates/native/tests/e04.rs and experiments/e04. [Reproduction](TESTING.md#isolated-miri) and [evidence](FEASIBILITY.md#phase-4d--verification-and-internal-e-04) distinguish Rust-only tests from native execution.
- Miri passed 13 distinct runtime tests in each alias model across two batches. No reported violations. This does not validate the native ABI or prove memory safety.
- System Cargo passed the locked offline verification block below on 2026-12-15, including fmt, check, Clippy with warnings denied, 79 tests per profile (zero failed or ignored), release build, tree, metadata and 45 archive checksums. E-02 and E-03 reproduced. Private E-04 passed locally. Full E-04, automated RustSec and cross-host verification remain open. No E-05, E-06 or Phase 5 work.

## Phase 4C · Approved by Neon (historical)

Phase 4B closed locally in `028f920`. Niri (@notniri) authorized Phase 4C and approved `str + str → str` without conversions or string compound assignment. No grammar change. Neon independently verified E-03 and approved Phase 4C.

- Review runtime heap.rs, trace.rs and abi.rs for layout validation, slot provenance, iterative marking, no sweep on error and atomic publication. Review compiler semantic.rs and mir.rs, native lib.rs and support.c for call classification, branch kills, frame cleanup and string handoff. CLI version and tests reflect the new ABI.
- [E-03](FEASIBILITY.md#phase-4c--e-03) passed locally. Include new experiments/e03 sources and crates/native/tests/e03.rs. Check both negative controls and the caller plus callee live counts. The 4B OOM fixtures initially allowed reclamation. They now retain live inputs or request more than the remaining budget after sweep. The probe fixture doubled its local count to preserve the loop-probe assertion with eight-byte slots.
- Repeated the Phase 3B locked offline verification block on 2026-12-15. Formatting, check, Clippy with warnings denied, release build, tree, metadata and all 45 archive checksums passed. Both suites passed 75 tests each with zero failed or ignored. No dependency or lockfile change.
- **HIGH, open:** KRM-006 retains future root coverage obligations. KRM-007 still needs aggregate and E-04 evidence. At that point there were no Miri runs, automated RustSec or cross-host verification. E-04 through E-06 unrun. Phase 4D authorized by Niri (@notniri).

## Phase 4B · Approved by Neon (historical)

Phase 4A closed in `80d8f53`. KRM-029 (LOW) corrected the E-01/E-02 evidence heading and the duplicated offline flag. Neon approved Phase 4B following manual aliasing review. The owner authorized Phase 4C and E-03 only.

- Inspect crates/runtime/src/heap.rs for checked layouts, allocation ownership and failure atomicity. Inspect abi.rs for thread identity, raw frame storage, initialized slots, stack restoration and panic boundaries. See [memory](MEMORY-MODEL.md), [ABI](ABI.md) and [runtime](RUNTIME.md).
- The build script produces a target archive for the CLI. Review native support.c, native/src/lib.rs, cli/src/build.rs and native/tests/elf.rs for entry cleanup and linkage. Only an empty frame is currently needed in native programs. Allocation is exercised through internal Rust tests.
- KRM-006 and KRM-007 remain HIGH and open. No managed MIR liveness checks, production compound results, tracing, collection or graph verification. Reassess root budgets and registration cost before managed lowering. RustSec automation and cross-host portability remain pending. E-03 through E-06 are unrun. Phase 4D is unauthorized.

### KRM-030 · HIGH · verified by Neon manually

Neon approved Phase 4B with required changes. Review the raw slot snapshots and previous-link read in `crates/runtime/src/abi.rs` against the [caller contract](ABI.md#phase-4b-private-runtime-additions). Tests retain every assertion and access storage directly only after successful leave. The remaining runtime tests do not inspect registered storage. The native caller in `support.c` passes the same zero-slot frame address to enter and leave without reading fields.

The focused release ABI suite passed 5 tests. The new regression observes both slots across successive writes and verifies clearing after leave. All locked offline gates below passed again, including 67 tests per profile (zero failed or ignored) and 45 archive checksums. Miri was unavailable (`cargo miri --version` reported no such command). Neither Stacked Borrows nor Tree Borrows was run. Ordinary test success cannot exclude undefined behavior.

### Verification · 2026-12-15

Repeated the locked offline commands in the Phase 3B verification block below, including feature tree, metadata and checksums of 45 registry archives. Only the local runtime package was added to the lockfile. Debug and release each passed 66 tests (59 existing plus 7 runtime), zero failed or ignored. The initial release run failed the simulated OOM assertion. Its test closure held a shared capture across raw slot writes. Moving storage inside the closure removed the shared capture but left direct field accesses during registration (KRM-030). Targeted release and full suites then passed.

Built examples/answer.krm under separate names with the release CLI in both native profiles. Both ran with `env -i PATH=/nonexistent`, exit 0 and empty stderr. Output matched the Phase 3B SHA-256 below. nm showed kr_runtime_v1, kr_enter_v1, kr_leave_v1 and kr_alloc_v1. readelf -d listed libc.so.6 and ld-linux-x86-64.so.2 on this host.

## Phase 4A · Approved

Phase 3B closed locally in `e8d138a`. Neon independently verified E-02 and approved Phase 4A. The owner authorized local closure and Phase 4B only. See [reproduction, machine code and Phase 4B proposal](FEASIBILITY.md#phase-4a--e-02-shadow-frames).

- Run `experiments/e02/verify.sh`. Both profiles passed 55 snapshot checks each and rejected all five mutations. Review oracle.c independently against src/main.rs, especially the caller slots at polls 13–14, ancestor coverage and failure cleanup. Compare target/e02/speed-valid.asm with speed-temporary.asm.
- Repeated the six workspace quality gates (fmt through build) below after E-02. Debug and release each passed 59 tests, zero failed or ignored. E-02 introduced no production or dependency changes.
- KRM-006 and KRM-007 remain HIGH and open. No production tracing or MIR liveness proof. E-03 through E-06, automated RustSec and cross-host verification remain pending. Phase 4C remains unauthorized.

## Phase 3B · Approved

Phase 3A is approved. Commit `8d5e88a` preserves its [isolated reproduction files](../experiments/e01/Cargo.toml) and approval record. Neon independently approved Phase 3B and verified KRM-026 through KRM-028. The initial authorization covered local closure and isolated E-02.

## Neon audit corrections · 2026-12-14

Neon reported APPROVED WITH REQUIRED CHANGES, with no critical or high findings. Targeted verification passed.

- KRM-026 (MEDIUM). MIR lowering and native emission previously reached the CLI as I/O failures. Review CompileError in crates/compiler/src/lib.rs, mir.rs, crates/native/src/lib.rs and crates/cli/src/build.rs. MIR ceilings and Cranelift size or implementation limits return 1. Invariant and verifier failures return 3. Tests exercise typed errors directly and run the CLI on a 257-parameter function. Usage, I/O, linking and program statuses retain their existing behavior.
- KRM-027 (LOW). Moved the owner's hello and factorial sources and executables to ~/kurumi-first-programs/ without replacement. Verified both source files and both x86-64 PIE executables outside the repository. None are in the Git index.
- KRM-028 (LOW). Bare output names now use an explicit current directory for staging. Tests cover parent selection, relative publication, collision status 2, unchanged output bytes and temporary directory cleanup.

All six commands in the verification section passed again with the offline flags shown. Debug and release each passed 59 tests with zero failures or ignored tests. Automated RustSec auditing and cross-host portability remain pending.

## Scope and review priorities

- Review crates/compiler/src/mir.rs for checked-input gating, copy semantics, forward-only CFG validation, definite initialization and short-circuit edges. Check lexer.rs for the new backslash-zero string escape. Raw NUL remains invalid.
- Review crates/native/src/lib.rs and support.c for frame offsets, status propagation, literal lifetime, checked arithmetic, probe settings and private ABI. Review crates/cli/src/build.rs and main.rs for staging, linker arguments, no-clobber publication and fresh execution. The frontend library remains independent of Cranelift.
- See [the architecture](ARCHITECTURE.md), [native ABI](ABI.md), [limits](SECURITY.md), [notices](DEPENDENCIES.md), [tests](TESTING.md) and [contribution record](PROVENANCE.md). The exact production feature tree and all 45 registry package versions/checksums match the isolated pins. No automatic RustSec scan was available.
- KRM-008 and KRM-016 have Phase 3 execution evidence below. KRM-006 and KRM-007 remain open. Zeroing scalar output slots does not verify GC root coverage. E-02 passed locally. E-03 through E-06 are unrun. No heap strings, tracing, managed roots or public native bindings are implemented.

## Verification · 2026-12-14

All commands below passed offline on x86_64-unknown-linux-gnu with Rust/Cargo 1.100.1, GCC 16.2.1, GNU binutils 2.47 and glibc 2.44. Before the audit corrections, both test profiles passed 54 tests (42 existing, 4 MIR, 7 native CLI and 1 object/ABI), none failed or ignored.

```sh
cargo fmt --all -- --check
cargo check --workspace --locked --offline
cargo clippy --workspace --all-targets --locked --offline -- -D warnings
cargo test --workspace --locked --offline
cargo test --workspace --release --locked --offline
cargo build --workspace --release --locked --offline
cargo tree --workspace --locked --offline -e features
cargo metadata --locked --offline --format-version 1
python3 experiments/e01/check_lock.py
```

The native test suite compiled both optimization profiles and observed status 70 and the expected byte offset for overflow in add, subtract, multiply, negation, compound assignment, MIN divided by −1, MIN remainder −1 and both zero-divisor operations. Skipped operands caused no failure. Prologues for 130 and 750 bindings showed 4 KiB steps and touches, including a probe loop on the larger frame. Both profiles terminated by signal 11 on intentionally unbounded recursion under prlimit. The test-only print wrapper verified stack alignment after a seven-argument call. The object test saw ET_REL, PLT32 and GOTPCREL relocations.

For [answer.krm](../examples/answer.krm), separate debug and release builds produced identical stdout. The release executable alone ran in a new directory with `env -i PATH=/nonexistent ./answer` on this host, exit 0 and empty stderr. stdout SHA-256 was `92bac1194f4787a98157626eff13dc111688eaf4dffa132d8b18d3037c572cef` including byte 00 before İstanbul. objdump showed a real function call, imul and jo. file and readelf showed x86-64 ET_DYN PIE, non-executable GNU_STACK, interpreter /lib64/ld-linux-x86-64.so.2 and only libc.so.6 in DT_NEEDED (GLIBC_2.2.5, GLIBC_2.4, GLIBC_2.34). Separate deployment baseline and clean-host validation remain open.

## Approved Phase 3A baseline

Niri (@notniri) reported independent Phase 3A approval and authorized Phase 3B including immutable UTF-8 literals and length-aware output. See [E-01 evidence](FEASIBILITY.md).

## Phase 2 · Approved semantic baseline

Niri (@notniri) reported Neon's final Phase 2 verdict as APPROVED and Phase 3 as READY FOR OWNER AUTHORIZATION. The initial Phase 3 authorization covered 3A only. KRM-025 is corrected in README.md. Exit 0 requires both syntax and semantic success. Phase 1 baseline commit is `902c65c`.

- Review `crates/compiler/src/semantic.rs` and `crates/compiler/tests/semantics.rs` for signature pass ordering, block exit, stable declaration references, literal bounds and definite returns. In lib.rs, parse remains syntax-only and check gates semantics on clean syntax. Diagnostic messages support expected and actual types. The CLI, process tests and golden stderr now reflect both passes.
- The owner confirmed that the outer minus in `--9223372036854775808` is a checked arithmetic operation. It type-checks here and remains a Phase 3 execution obligation. No new Phase 2 semantic decision is pending. Parametric constructors remain a later extension.
- The commands listed under Phase 1 verification below were rerun offline. Both debug and release passed 24 frontend tests, 15 semantic tests and 3 CLI tests each with no failures or ignored tests. Dependency inspection showed only the two workspace members.
- A separate process comparison matched exit status, stdout and stderr byte for byte in 16 cases across both profiles, covering valid input, grouped MIN, double negation, K1001–K1011, syntax failure and diagnostic exhaustion. See [test scope](TESTING.md) and [resource bounds](SECURITY.md).
- Priorities for Neon include recovery isolation, type error cascades, visible-name lifetimes, deterministic diagnostics under exhaustion and the absence of call graph recursion. No runtime behavior has been validated.

## Approved frontend baseline

Niri (@notniri) reported Neon 4's final Phase 0 verdicts as APPROVED and READY FOR OWNER AUTHORIZATION. Niri (@notniri) then approved the architecture and frontend decisions and authorized local Phase 1 implementation. The Phase 1 authorization covered local frontend implementation.

The original review identified 19 findings (0 critical, 9 high, 8 medium, 2 low). The four frontend resolutions have implementation evidence below. Niri (@notniri) reported Neon 4's Phase 1 verdict as APPROVED WITH REQUIRED CHANGES and Phase 2 as NOT READY. Niri (@notniri) subsequently reported that Neon completed targeted verification of KRM-020 through KRM-024. Phase 1 is APPROVED and Phase 2 was READY FOR OWNER AUTHORIZATION. Niri (@notniri) authorized the initial local frontend commit and Phase 2 development. No later commit or experiment was authorized.

## Complete Neon finding ledger (KRM-001 through KRM-019)

| ID | Severity | Status | Phase gate | Affected docs | Required resolution & acceptance gate |
|---|---|---|---|---|---|
| KRM-001 | HIGH | Implemented and tested | Phase 1 | `SPEC.md`, `GRAMMAR.ebnf`, `ARCHITECTURE.md`, `TESTING.md` | Scanner emits every physical `NL` token unconditionally; parser and EBNF define unambiguous multiline operator, call, `return` and block rules. Gate: Phase 1 multiline matrix passes. |
| KRM-002 | HIGH | Implemented and tested | Phase 1 | `SPEC.md`, `ARCHITECTURE.md`, `TESTING.md` | Parser-coordinated delimiter recovery (`Paren`, `CallArgs`, `Params`, `Block`) with hard sync boundaries (`}`, `fn`, new-line statement starters, `EOF`), preserving physical `NL` and subsequent valid declarations. Gate: Phase 1 recovery matrix passes. |
| KRM-003 | HIGH | Phase 2 approved | Phase 1 / Phase 2 | `SPEC.md`, `TYPE-SYSTEM.md`, `ARCHITECTURE.md`, `TESTING.md` | Phase 1 preserves integer literals losslessly as raw digit slices/spans and preserves grouping parens; numeric range validation implemented in Phase 2. Approved consistent `i64::MIN` semantics regardless of redundant parens. Gate: Phase 1 lossless tests; Phase 2 range/MIN tests. |
| KRM-004 | MEDIUM | Phase 2 approved | Phase 2 | `SPEC.md`, `TYPE-SYSTEM.md`, `TESTING.md` | Restrict compound assignment `+=` in Alpha to mutable (`var`) integer (`int`/`i64`) variables with integer operands. Gate: Phase 2 type checker rejects immutable or non-integer `+=`. |
| KRM-005 | MEDIUM | Alias equality tested, Phase 5.5 open | Phase 2+ / Phase 5.5 | `GRAMMAR.ebnf`, `TYPE-SYSTEM.md`, `ROADMAP.md` | Define canonical type equality after alias expansion (`int` == `i64`) and internal parametric type-constructor representation without premature user-defined generic inference. Schedule `Option`/`T?`, `Result`, `?`, basic structs and modules in Phase 5.5 before Phase 6 async networking. Gate: Phase 2 canonical equality; Phase 5.5 end-to-end tests. |
| KRM-006 | HIGH | Open, E-03 verified by Neon | Phase 3–4 | `MEMORY-MODEL.md`, `ARCHITECTURE.md`, `adr/002-roots.md`, `TESTING.md` | Define MIR collecting-call classification, MIR root-liveness verification and independent root coverage checks on optimized native code. Gate: `E-02` before Phase 4 and `E-03` in Phase 4. |
| KRM-007 | HIGH | Open, private E-04 tested | Phase 3–4 | `ABI.md`, `MEMORY-MODEL.md`, `RUNTIME.md`, `TESTING.md` | Define four-state result-slot lifecycle (pre-call `null`, valid on `status == 0`, `null`/unreadable on nonzero failure, cleared/popped on cleanup); GC must observe only valid pointers or `null`. Gate: Phase 3 MIR check, Phase 4 `E-03`/`E-04`. |
| KRM-008 | MEDIUM | Phase 3 verified and approved by Neon | Phase 3 | `SECURITY.md`, `RUNTIME.md`, `TYPE-SYSTEM.md`, `ARCHITECTURE.md`, `TESTING.md` | Define native stack exhaustion using OS guard pages plus explicit stack probing for frames exceeding one OS page; overflow is unrecoverable process termination without unwinding. Gate: Phase 3 native stack-probe and overflow tests. |
| KRM-009 | HIGH | Recorded as future gate | Phase 4 / Deferred ADR 003 | `MEMORY-MODEL.md`, `RUNTIME.md`, `adr/002-roots.md`, `adr/003-multicore-heaps.md` | Single-heap-owner runtime for Alpha only; pass explicit `RuntimeContext*` and keep managed references context-bound/non-`Send` to preserve an independent-heap migration path. Evaluate independent vs shared heaps in deferred ADR 003. Gate: Phase 4 context-API audit; `E-06` before multicore decision. |
| KRM-010 | HIGH | Recorded as future gate | Phase 6 | `RUNTIME.md`, `TESTING.md` | Distinguish GC safepoints from cooperative scheduler yields; define bounded cooperative execution budgets, scheduler yield checkpoints and cancellation checkpoints. Gate: Phase 6 fairness and cancellation tests. |
| KRM-011 | MEDIUM | Recorded as future gate | Phase 6 | `RUNTIME.md`, `TESTING.md` | Specify task-group primary error selection policy (whether scheduling-dependent first-completion nondeterminism is permitted vs deterministic spawn order) and consistent secondary error preservation. Gate: Phase 6 deterministic scheduler permutation tests. |
| KRM-012 | HIGH | Recorded as future gate | Phase 4–7 | `ABI.md`, `TESTING.md` | Handle `(null, 0)` before constructing Rust slices (`slice::from_raw_parts`); validate non-null, alignment, `isize::MAX`, checked byte sizes, bounds and lifetimes for `len > 0`. Gate: `E-04` C/Rust FFI fixtures and Miri where applicable. |
| KRM-013 | MEDIUM | Recorded as future gate | Phase 6–7 | `ABI.md`, `RUNTIME.md`, `TESTING.md` | Define deadlock-free callback unregister (atomic state transition; release runtime/heap locks before waiting for in-flight callbacks), bounded queue draining, shutdown ordering and idempotent late/duplicate completion handling. Gate: `E-05` and Phase 6–7 stress tests. |
| KRM-014 | MEDIUM | Recorded as future gate | Phase 4–7 | `ABI.md`, `RUNTIME.md`, `TESTING.md` | Contain Rust panics (`catch_unwind` + poison + fatal status, or explicit abort policy) and forbid foreign exceptions at every `extern "C"` export and callback trampoline. Gate: `E-04` subprocess panic/exception isolation tests. |
| KRM-015 | MEDIUM | Approved for Phase 3B | Phase 3 | `FEASIBILITY.md`, `ROADMAP.md` | Verify exact matching Cranelift crate versions, `Cargo.lock`, transitive feature graph, upstream advisories and minimal native build compatibility. Gate: Before Phase 3 codegen (paired with `E-01`). |
| KRM-016 | MEDIUM | Phase 3 verified and approved by Neon | Phase 3 | `TYPE-SYSTEM.md`, `ARCHITECTURE.md`, `TESTING.md` | Define backend-independent checked arithmetic and explicit zero-divisor plus `MIN / -1` and `MIN % -1` MIR guards prior to target instructions. Gate: Phase 3 executable parity tests across debug and release. |
| KRM-017 | HIGH | Implemented and tested | Phase 1 | `SECURITY.md`, `ARCHITECTURE.md`, `TESTING.md`, `ROADMAP.md` | Measurable Phase 1 frontend limits table (`4 MiB`, `250k` tokens incl. `NL`, `250k` AST nodes, `128` syntax depth incl. flat binary spine + `O(1)` drop, recovery budgets `64`/`2,048`/`100`, `100` diagnostics with `99` + terminal `K0199` last, `120`-scalar excerpts) and deterministic `limit - 1`/`limit`/`limit + 1` behavior. Gate: Phase 1 budget matrix passes. |
| KRM-018 | LOW | Recorded policy | Non-blocking | `ARCHITECTURE.md`, `AGENTS.md`, `adr/001-foundation.md` | Introduce typed HIR and additional workspace crates only when justified by concrete engineering requirements. Gate: Ongoing code review. |
| KRM-019 | LOW | Implemented in Phase 0 (ongoing) | Academic submission | `docs/PROVENANCE.md`, `AGENTS.md`, `HANDOFF.md` | Maintain accurate, evidenced human and AI contribution records without fabricating human authorship or concealing AI involvement. Gate: Updated at each milestone/submission. |

## Architecture and semantic decisions approved by Niri (@notniri)

1. **Architecture slate ([ADR 001](adr/001-foundation.md), [ADR 002](adr/002-roots.md), [ADR 003](adr/003-multicore-heaps.md)):** Rust + Cranelift; native AOT; `int` as alias of `i64`; UTF-8 strings; `T?` as `Option<T>`; checked integer overflow in debug and release; precise non-moving mark-and-sweep GC with explicit shadow stack (conditional on `E-02`/`E-03`); single-heap-owner runtime for Alpha only (with explicit `RuntimeContext*` and deferred ADR 003 for independent vs shared heaps); compiler library + CLI separation; existing minimal Alpha scope (with Phase 5.5 `Option`/`Result`/`?`/structs/modules scheduled before Phase 6 async networking).
2. **Approved semantic and frontend defaults:**
   - Consistent `i64::MIN` literal semantics regardless of redundant parentheses (`-9223372036854775808`, `-(9223372036854775808)`, `-((9223372036854775808))` valid in Phase 2; `KRM-003`).
   - Strict trailing-operator multiline continuation + multiline delimited `(...)` lists with no leading-operator continuation and no newline between callee and `(` (`KRM-001`).
   - Parser-coordinated delimiter recovery stop sets (`KRM-002`).
   - Compound assignment `+=` restricted to mutable integer variables in Alpha (`KRM-004`).
   - Phase 1 frontend resource budget defaults (`4 MiB`, `250k` tokens/nodes, `128` depth, `64`/`2,048`/`100` recovery budgets, `100` diagnostics, `120`-scalar excerpts; `KRM-017`).

## Feasibility experiments

All six experiments (`E-01` Native ELF, `E-02` Shadow stack, `E-03` GC stress, `E-04` Native ABI, `E-05` Async GC, `E-06` Multicore) are consolidated in [FEASIBILITY.md](FEASIBILITY.md). E-01 through E-03 passed locally. Private E-04 passed locally. E-05 and E-06 are unrun.

## Phase 1 verification after targeted corrections

- Local Git repository on main, no remotes. Workspace files are Cargo.toml, Cargo.lock, .gitignore, LICENSE-MIT and LICENSE-APACHE. Both packages use Rust 2024 and version 0.1.0-dev.
- Review crates/compiler/src/{lib,lexer,parser,diagnostic}.rs for source lifetimes, span indexing, synchronization lookahead, arena depth and error limits. The syntax tree stores source-relative spans. The CLI in crates/cli/src/main.rs bounds file reads and never executes input.
- Tests are in crates/compiler/src/tests.rs, parser.rs and crates/cli/tests/ with source and diagnostic fixtures. The malformed-input test mutates a two-function seed 4,096 times per profile using seed 0x5eed, comparing two analyses per case. The suite checks the arena and recovery event counters directly because other limits can mask them.
- On Linux x86-64 with rustc and Cargo 1.100.1, the following commands passed offline. Each test profile passed 24 compiler tests and 3 CLI process tests, with no failed or ignored cases.

```sh
cargo fmt --all -- --check
cargo check --workspace --locked
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --locked
cargo build --workspace --release
cargo test --workspace --release --locked
cargo build --workspace --locked
cargo tree --workspace --locked
```

Both target/debug/kurumi and target/release/kurumi reported the development version. Both returned 0 for valid.krm and 1 for invalid.krm with K0102 at 2:10 and a related label at 2:17. The dependency tree contains only the two workspace members. Integration tests compare repeated output and the checked-in diagnostic fixture.

## Targeted verification evidence

All five new regression tests failed before the patch and passed afterward. Run `cargo test --locked -p kurumi-compiler regression_` for the focused cases. The full suite above passed in both profiles.

| Finding | Correction and evidence |
|---|---|
| KRM-020 · MEDIUM | diagnostic.rs locates the next LF when the scanner stopped indexing. Tests check line isolation after 101 errors and 250,000 newlines, CRLF handling and 120-scalar clipping. |
| KRM-021 · LOW | lib.rs rejects a leading BOM with K0001 before tokenization. Ordinary UTF-8 passes. |
| KRM-022 · LOW | parser.rs returns K0199 directly on the 65th skip. Tests verify no extra node and correct precedence with a full arena. |
| KRM-023 · LOW | The return arrow uses continuation lookahead. The missing type in `fn broken() ->` is diagnosed at bytes 14..15, preserving the following function. |
| KRM-024 · LOW | The provenance ledger distinguishes project roles, tools and model evidence. |

An independent local process comparison matched exit status and byte-for-byte stdout and stderr between debug and release for eight cases. Valid UTF-8 and a multiline return type exited 0. Diagnostic exhaustion with LF and CRLF, token exhaustion, BOM, skip exhaustion and the broken arrow exited 1.

## Review priorities and limits

Review the synchronization boundaries after an unclosed parenthesis, exact K0199 precedence, hostile input rendering and partial-tree invariants. Excerpt clipping never changes acceptance. Columns count Unicode scalars rather than terminal cells. The deterministic corpus is bounded. Coverage-guided fuzzing, memory profiling and later phase gates remain open. See [provenance](PROVENANCE.md) for contributions.
