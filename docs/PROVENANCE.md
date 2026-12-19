# Project Provenance and Contribution Record

This file records actual evidenced human and AI contributions, technical decisions, independent reviews, experimental evidence and owner approvals for academic integrity and traceability (`KRM-019`). Never fabricate human authorship or conceal AI involvement. Update this record at each phase boundary and approval milestone.

## Roles

| Role | Contributor | Scope of evidenced involvement |
|---|---|---|
| Project Owner | Niri (@notniri) | Initiated the Kurumi project, selected its name, defined its intended direction, selected architectural preferences through AI-assisted discussions and holds sole approval authority over architecture, semantics, experiments and phase transitions. |
| Principal Implementation Engineer | Astra (AI implementation role) | Authored the initial Phase 0 specification, grammar, architecture, runtime, ABI, memory-model, security, testing, feasibility, roadmap, ADR and handoff documentation, and executed the Phase 0 revision addressing Neon 4's audit findings. |
| Independent Technical Reviewer | Neon 4 (AI) | Conducted the independent Phase 0 audit across all 16 documents, producing 19 findings (`KRM-001`–`KRM-019`), the `APPROVED WITH REQUIRED CHANGES` architecture verdict and the `NOT READY` Phase 1 readiness verdict. |
| Technical Planning and Advisory Support | ChatGPT (AI) | Assisted the project owner with technical planning, architectural trade-off discussions and advisory framing. |

Astra and Neon are project roles. The historical labels “Astra 6.3” and “Neon 4” do not verify model versions. OpenAI Codex is the implementation tool recorded for Phase 1. The current correction session identifies Codex as GPT-6-based. Exact model build identifiers and the models behind earlier implementation and review sessions are unverified. The ChatGPT entry records an advisory tool, not a model identifier.

AI-generated specifications, analysis, documentation and future code must not be attributed to the project owner as manually authored work.

## Milestones and evidence

| Date | Milestone | Contributor(s) | Evidence / Status |
|---|---|---|---|
| 2026-12-14 | Project initiation and initial direction | Niri (@notniri) (with ChatGPT advisory discussions) | Direction captured in [ADR 001](adr/001-foundation.md) and [README](../README.md). |
| 2026-12-14 | Phase 0 initial specification suite | Astra (AI implementation role) | 16 Markdown/EBNF documents drafted in `~/kurumi` (documentation only; no compiler code or Git repo). |
| 2026-12-14 | Independent Phase 0 technical audit | Neon 4 (AI) | 16 documents reviewed; 19 findings (`0` Critical, `9` High, `8` Medium, `2` Low); 4 Phase 1 blockers (`KRM-001`, `KRM-002`, `KRM-003`, `KRM-017`); verdict: Architecture `APPROVED WITH REQUIRED CHANGES`, Phase 1 `NOT READY`. |
| 2026-12-14 | Phase 0 documentation revision | Astra (AI implementation role) | Resolved Phase 1 blockers in docs, recorded `KRM-004`–`KRM-019` with phase gates, reconciled experiments `E-01`–`E-06`, added deferred [ADR 003](adr/003-multicore-heaps.md) and this provenance ledger. Submitted for targeted re-audit. |
| 2026-12-14 | Phase 0 final re-audit | Neon 4 (AI), reported by Niri (@notniri) | Architecture APPROVED and Phase 1 READY FOR OWNER AUTHORIZATION. |
| 2026-12-14 | Phase 1 authorization | Niri (@notniri) | Approved the revised architecture, pending Phase 1 decisions and local Git initialization. Runtime and collector choices remain conditional. |
| 2026-12-14 | Phase 1 implementation | Astra role via OpenAI Codex | Created the local workspace, frontend, CLI, fixtures and tests. Updated the review documents and executed the [verification commands](HANDOFF.md). Both profiles passed 19 compiler tests and 3 CLI tests each. Submitted for independent review. |
| 2026-12-14 | Phase 1 independent audit | Neon 4 (review role), reported by Niri (@notniri) | APPROVED WITH REQUIRED CHANGES. Phase 2 NOT READY. One MEDIUM and four LOW findings. |
| 2026-12-14 | Targeted corrections authorized by Niri (@notniri) | Astra role via OpenAI Codex | Corrected excerpt boundaries, BOM validation, fatal recovery handling, arrow lookahead and attribution (KRM-020–024). Five regressions reproduced before correction. Both profiles passed 24 compiler and 3 CLI tests each. Eight independent CLI comparisons matched. See [verification evidence](HANDOFF.md). Submitted for targeted verification. |
| 2026-12-14 | Final Phase 1 verification | Neon (review role), reported by Niri (@notniri) | Phase 1 APPROVED after targeted verification. Phase 2 READY FOR OWNER AUTHORIZATION. |
| 2026-12-14 | Baseline and Phase 2 approval | Niri (@notniri) | Authorized the first local frontend commit and semantic implementation. Phase 2 changes must remain uncommitted pending review. |
| 2026-12-14 | Local Phase 1 baseline | Niri (@notniri) authorized, Codex executed | Commit `902c65c` records the approved 35-file frontend tree. The owner authorized correction of the local commit identity. The tree and message were preserved. Git metadata does not establish manual authorship. |
| 2026-12-14 | Integer semantics | Niri (@notniri) | Confirmed that double negation of the minimum magnitude is well-typed and the outer overflow check belongs to Phase 3. |
| 2026-12-14 | Phase 2 implementation | Astra role via OpenAI Codex | Implemented semantic tables, type and control-flow checks, diagnostics, CLI integration and tests. [Verification](HANDOFF.md) passed 42 tests per profile and 16 cross-profile CLI comparisons. Uncommitted pending independent review. |
| 2026-12-14 | Phase 2 final review | Neon, reported by Niri (@notniri) | APPROVED. Phase 3 READY FOR OWNER AUTHORIZATION. Niri (@notniri) authorized the Phase 2 commit and Phase 3A only. |
| 2026-12-14 | KRM-025 | Astra role via Codex | Corrected README.md to require both syntax and semantic success for exit 0. |
| 2026-12-14 | Phase 2 baseline | Niri (@notniri) authorized, Codex executed | Local commit `718cb98` preserved the previous identity. All 42 tests passed. |
| 2026-12-14 | Phase 3A | Astra role via Codex | Checked upstream releases and advisories, prepared the isolated probe, recorded failed Cargo resolution and verified a C-only linker control. Prepared the Phase 3B plan. Neon review pending. |
| 2026-12-14 | Phase 3A follow-up | Niri (@notniri) and Codex (Astra role) | Niri (@notniri) fetched and built dependencies and identified two API mismatches. Codex verified local sources, corrected the isolated generator and rerun script, checked 45 archive hashes and ran the ELF twice. Independent review pending. |
| 2026-12-14 | Phase 3A independent approval | Neon, reported by Niri (@notniri) | Phase 3A APPROVED. Niri (@notniri) authorized the documentation commit and Phase 3B, including literal strings and length-aware output. Codex preserved the isolated reproduction files under experiments/e01. |
| 2026-12-14 | Durable feasibility baseline | Codex, authorized by Niri (@notniri) | Local commit `8d5e88a` preserves E-01 sources, reproduction scripts and lockfile without generated binaries. |
| 2026-12-14 | Phase 3B native implementation | Astra role via OpenAI Codex | Implemented typed MIR, validation, Cranelift object generation, fixed C support, CLI, tests and documentation. Both profiles passed 54 tests each. [Native evidence](HANDOFF.md) includes stack probes, failure cases, ELF dependencies and compiler-free execution. Uncommitted pending Neon review. |
| 2026-12-14 | Phase 3B audit | Neon, reported by Niri (@notniri) | APPROVED WITH REQUIRED CHANGES. KRM-026 through KRM-028 await targeted verification. |
| 2026-12-14 | First successful Kurumi programs | Niri (@notniri) | Personally authored hello.krm and factorial.krm. Both sources and generated binaries are preserved outside the repository. |
| 2026-12-14 | Phase 3B corrections | OpenAI Codex | Separated native limits from compiler failures, normalized relative output parents, moved the four owner files and added regression tests. [Verification](HANDOFF.md) passed with 59 tests per profile. |
| 2026-12-14 | Phase 3B approval | Neon, reported by Niri (@notniri) | APPROVED after verification of KRM-026 through KRM-028. Niri (@notniri) authorized local closure and isolated E-02 only. |
| 2026-12-14 | Phase 4A feasibility | OpenAI Codex | Closed Phase 3B locally in e8d138a. Built the isolated E-02 generator, independent C oracle and controls, inspected disassembly and reran the 59 workspace tests in each profile. Neon review pending. |
| 2026-12-15 | Phase 4A approval | Neon, reported by Niri (@notniri) | Independently verified E-02 and approved Phase 4A. Niri (@notniri) authorized local closure and the Phase 4B runtime foundation. |
| 2026-12-15 | Phase 4A closure | OpenAI Codex, authorized by Niri (@notniri) | Commit 80d8f53 preserves E-02, independent approval and both KRM-029 documentation corrections. |
| 2026-12-15 | Phase 4B implementation | OpenAI Codex | Implemented the private runtime, heap, frame operations, native linkage and tests. The simulated OOM test failed only under optimization. Moved frame storage inside the test closures to prevent shared captures across raw ABI writes. Preserved assertions and reran the targeted release test and both full suites. See [frame access requirements](ABI.md#phase-4b-private-runtime-additions). Initial verification passed 66 tests per profile. Neon identified residual aliasing risk in KRM-030. |
| 2026-12-15 | KRM-030 correction | OpenAI Codex | Replaced direct reads of registered test storage with raw snapshots derived from the registered pointer. Reviewed runtime tests and native callers, tightened the ABI contract and added a two-slot regression. [Verification](HANDOFF.md) passed 67 tests per profile. Miri unavailable. Neon verified KRM-030 by manual aliasing analysis and approved Phase 4B. Both profiles passed 67 tests. |
| 2026-12-15 | Phase 4C | OpenAI Codex | Closed approved Phase 4B in 028f920. Implemented marking, sweep, MIR root plans, native string handling and E-03. Adapted pressure and probe fixtures, corrected the caller-root count and ran both [75-test suites](HANDOFF.md). Neon verified E-03 and approved Phase 4C, with 75 tests passing in each profile. |
| 2026-12-15 | Isolated nightly | Niri (@notniri) | Installed nightly-2026-12-10, Miri and rust-src outside the sandbox after the distribution DNS failure. |
| 2026-12-15 | Phase 4D | OpenAI Codex | Closed approved Phase 4C, corrected KRM-031, built a local Miri sysroot from bundled sources, added seeded GC, boundary and internal E-04 tests. Reproduced E-02 and E-03. System Cargo passed 79 tests per profile. [Miri](TESTING.md#isolated-miri) passed 13 distinct tests each under Stacked Borrows and Tree Borrows. Neon approved Phase 4D, including Miri, E-02, E-03 and the internal subset of E-04. |
| 2026-12-15 | Phase 5 candidate | OpenAI Codex | Recorded Neon approval, corrected KRM-032 and closed Phase 4D in a2282d2. Implemented formatting and file safety checks, prepared version metadata, documentation and examples. [Local verification](TESTING.md#alpha-candidate) passed 82 tests per profile. Neon independently approved the local candidate without new functional findings. Public release gates remain open. |
| 2026-12-18 | Phase 5.5 proposal | OpenAI Codex | Focused specification review against 23f22af. Recorded owner-reported project updates and [reconciled](HANDOFF.md#focused-review--2026-12-18--historical-architecture-findings) the owner-supplied DeepSeek V4.1 Flash report with source and proposed contracts. Updated stage requirements and planned regressions. No implementation or independent sign-off. |
| 2026-12-18 | Phase 5.5A | OpenAI Codex | Implemented structs and unit, layout and placement checks, native aggregate transfers, terminal detachment and regressions. The initial test oracle omitted a live projected argument during later allocation. Corrected its expected slot identity and retained all negative controls. [Verification](TESTING.md#phase-55-required-regressions) passed 92 tests per profile and 14 runtime tests per Miri model. The initial independent review required corrections. |
| 2026-12-18 | Phase 5.5A corrections | OpenAI Codex | Reproduced incomplete rollback on failed leave and corrected both output ranges. Extended native root, C wrapper, placement and mixed signature tests following the independent blocking review. [Verification](TESTING.md#phase-55-required-regressions) passed 95 tests per profile, 15 oracle scenarios per native optimization setting and 14 runtime tests per Miri model. These are local results. |
| 2026-12-18 | Phase 5.5A acceptance | Niri (@notniri), reporting the independent verdict | READY FOR OWNER ACCEPTANCE. All three findings (HIGH, MEDIUM and LOW) resolved. No new blocking regressions identified. Niri (@notniri) accepted A. No independent test counts were supplied. Closure reused the recorded local evidence. KRM-005, KRM-006 and KRM-007 remain open. |
| 2026-12-18 | Phase 5.5B | OpenAI Codex | Implemented Option, match, contextual typing, MIR and private ABI integration, formatting and regressions. An initial test harness failure traced to the one-word managed clear overwriting the recorded two-word scalar address. Corrected the observer and retained both checks. [Local verification](TESTING.md#phase-55-required-regressions) passed 105 tests per profile and 24 native observer modes per optimization setting. Miri passed 14 Rust runtime tests each under Stacked Borrows and Tree Borrows. Pre-review results. |
| 2026-12-18 | Phase 5.5B independent review | Niri (@notniri), reporting the independent verdict | BLOCKED — CORRECTIONS REQUIRED. One MEDIUM finding on skipped checks and lost divergence. No CRITICAL or HIGH findings reported. No independent rerun counts supplied. |
| 2026-12-18 | Phase 5.5B correction | OpenAI Codex | Reproduced three failing regressions, corrected semantic recovery and verified 11 focused tests and 108 workspace tests per profile locally. E-02, E-03 and internal E-04 passed. Miri passed 14 runtime tests per model. Reproduced [competing native budgets](HANDOFF.md) without changing their ordering. Submitted for focused re-review. |
| 2026-12-19 | Phase 5.5B acceptance | Niri (@notniri), reporting the independent verdict | READY FOR OWNER ACCEPTANCE. All 11 independent Option tests passed. The MEDIUM finding was resolved and no new blocking regression was identified. Niri (@notniri) accepted B and authorized local closure. Workspace and Miri results above are local evidence reused at closure. KRM-005, KRM-006 and KRM-007 remain open. |

## Experimental evidence

[E-01](FEASIBILITY.md) passed locally with the existing experiment lockfile and Cranelift 0.138.1. [E-02](FEASIBILITY.md#phase-4a--e-02-shadow-frames) passed locally. [E-03](FEASIBILITY.md#phase-4c--e-03) verified by Neon. [Internal E-04](FEASIBILITY.md#phase-4d--verification-and-internal-e-04) passed locally. E-05 and E-06 remain unrun.

## Owner approval log

| Item | Status | Notes |
|---|---|---|
| Initial project direction ([ADR 001](adr/001-foundation.md)) | Approved by Niri (@notniri) | The 10-point slate retains its experiment gates. |
| Frontend and semantic decisions (`KRM-001`–`KRM-004`, `KRM-017`) | **Approved by Niri (@notniri)** | Includes consistent `i64::MIN` semantics regardless of redundant parentheses, `+=` integer-only Alpha restriction, multiline/recovery rules and Phase 1 frontend budget defaults. |
| Phase 3A and E-01 | **Authorized by Niri (@notniri)** | Isolated dependency downloads and feasibility only. Later probes require separate approval. |
| Phase 1 implementation start | **Authorized by Niri (@notniri)** | Completed and approved after targeted review. |
| Phase 2 implementation | **Authorized by Niri (@notniri)** | Approved after independent review. |
| Phase 3B | **Authorized by Niri (@notniri)** | Approved after targeted review. Phase 4A subsequently approved. |
| Phase 4A | **Authorized by Niri (@notniri)** | Isolated E-02 approved after review. |
| Phase 4B | **Approved by Neon** | Runtime and heap foundation only. No tracing or E-03 through E-06. |
| Phase 4C | **Authorized by Niri (@notniri)** | Single-owner tracing collector, E-03 and managed UTF-8 strings. Explicitly approved `str + str`, no conversions, integer-only `+=`. |
| Phase 4D | **Authorized by Niri (@notniri)** | Runtime hardening, isolated Miri, E-02 and E-03 reproduction, internal E-04 subset only. |
| Phase 5 | **Authorized by Niri (@notniri)** | Prepare 0.1.0-alpha.1 only. No publication, tag or Phase 5.5 work. |
| Phase 5.5A | **Accepted by Niri (@notniri)** | Implementation and corrections accepted after independent re-review. Local Phase 5.5A commit authorized. No publication approval. |
| Phase 5.5B | **Accepted by Niri (@notniri)** | Baseline 760e67a. Approved [contextual typing of returning matches](adr/004-diverging-matches.md). Local B commit authorized after focused re-review. Phase 5.5C remains unauthorized. |
