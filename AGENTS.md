# Working on Kurumi

Astra leads implementation. Neon independently reviews it. The owner decides architecture. Report to the owner briefly in Turkish, with results, verification and blockers. Use professional English in code, APIs, diagnostics, docs and commit messages.

## Scope and authority

- Check the phase handoff and relevant ADRs first. Search narrowly with rg, inspect affected code and tests before editing, preserve working behavior and local conventions. Avoid repeated scans, unrelated changes and speculative refactors.
- Stop at every phase boundary for independent review and explicit owner approval. Phase 0 permits documentation only. Get explicit permission for implementation, environment-changing experiments and installation. Record material changes and trade-offs in ADRs and obtain approval before changing approved semantics or architecture.
- No unrequested subagents or simultaneous edits to the same components. Never change Git identity, add agent attribution, overwrite unrelated work or use destructive Git operations. Obtain explicit permission for commits, pushes, publication, accounts, infrastructure, deployments and live access. Keep production Karia isolated.
- Keep credentials, live configuration and private data out of inputs, fixtures, logs and external services. Never change unrelated projects or system configuration.

## Engineering

Use idiomatic Rust and established conventions. Keep functions focused, modules cohesive, names precise and dependencies intentional. Check upstream maintenance, compatibility, licenses and advisories before adoption. Prefer deterministic builds. Introduce crates, HIR layers, abstractions and optimizations only when justified by concrete engineering requirements (KRM-018). Avoid incidental copies, allocation, indirection and locking. Remove obsolete implementations after verification. No empty scaffolds, dead code, warning suppression, simulated commands, hidden interpreter or transpiler.

Preserve error context. Return structured diagnostics for bad input. Distinguish source errors, tool failures, program failures and compiler bugs. Avoid panic-based control flow and silent fallbacks. Justify any production unwrap or expect with an invariant. Minimize unsafe Rust, document its safety contract at the use site and require independent review. Never expose Rust ABI as a public interface.

Explain non-obvious constraints and safety invariants. Keep one authoritative document per topic. Update it with behavior. Avoid redundant comments, decorative headers, signatures, emojis and promotional language.

## Evidence

Follow [the test strategy](docs/TESTING.md). Start with the narrowest relevant checks. Include meaningful valid, invalid, boundary, regression and executable integration cases. Use rustfmt and Clippy. Never weaken assertions, blindly update snapshots, hide failures or claim readiness from unit tests. Distinguish planned, verified, failed and unrun checks. Report performance only with reproducible workloads, environments and measurements.

Keep a concise phase handoff covering scope, files, decisions, references, commands, results, limitations, security-sensitive paths and review priorities. Classify findings CRITICAL, HIGH, MEDIUM or LOW. Resolve confirmed critical issues before proceeding. Give technical reasons for disagreements and escalate unresolved decisions to the owner.

## Academic integrity and provenance

Maintain accurate, evidenced human and AI contribution records in [PROVENANCE.md](docs/PROVENANCE.md) at every phase boundary, audit, experiment and owner approval (KRM-019). Never fabricate human authorship, attribute AI-generated work to the project owner as manually authored or conceal AI involvement. Distinguish unverified assumptions and unexecuted experiments from verified evidence.
