# 007 · Native Kurumiup and release boundaries

**Architecture approved by Niri (@notniri) on 2026-12-20. Implementation authorized through PA-E1 only.**

Use an independent Rust workspace in tools/kurumiup with its own version, lockfile, tests and release provenance. This retains shared contract fixtures without coupling the compiler graph to installer dependencies. Separate repositories would add coordination costs. A shared workspace would change frozen compiler inputs.

The manager consumes versioned local releases on Linux x86-64 GNU. A trusted external Cosign verifier and exact owner-approved certificate identity and issuer are mandatory. Authenticate the manager and inspectable bootstrap before first execution. Preserve a manual route. No Rust, Cargo or Python runtime prerequisite. Use XDG paths, private transactions and explicit verified rollback. Keep a pink pixel banner for interactive setup only.

Future transport and verifier adapters must preserve the same trust boundary. See the [stage plan](../PA-E.md) and [manager contract](../../tools/kurumiup/README.md). No remote distribution, embedded verifier, new dependency or signing authorization follows from this decision.

## Local E5 decision pending owner review

Share one Rust library between Kurumiup and a separately invoked manual front end. This keeps one extraction profile and one recovery protocol while allowing manual installation without an installed manager. Separate data and launcher prefixes prevent cross-management. The additional native executable needs an independently authenticated distribution path before use. It does not change the signed compiler inventory. Keep the manager transaction under its own subdirectory to isolate its current pointer, history and recovery from the compiler.
