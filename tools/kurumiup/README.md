# Kurumiup · PA-E6 review

Independent Linux x86-64 GNU workspace. Run Cargo from this directory. The local development binary has no production trust or installation authority. See [authentication](AUTHENTICATION.md). See [ADR 007](../../docs/adr/007-kurumiup.md), [release requirements](../../docs/RELEASE.md) and the [lifecycle plan](../../docs/PA-E.md).

See [offline setup, PATH and removal](MANUAL.md). The managed and standalone executables share one Rust library. Both are local development builds. Neither route has production trust.

## Version and command contract

Manager and standalone helper share the approved candidate version 0.1.0-alpha.1. The manager version is selected separately. It advances independently of compiler 0.1.0-alpha.1, with its own lockfile. No tag is reserved. Use a separately versioned release record format. Reject unknown schema versions. Bind each component to kind, version, target, source revision and exact digest. Reject changed bytes for previously recorded identities. Keep separate manager and compiler histories across rollback. No implicit latest.

The selector accepts canonical major.minor.patch with optional ASCII SemVer prerelease, at most 128 bytes. No v prefix, build metadata, numeric leading zeros, implicit ranges or channel aliases. Compare numeric parts by magnitude and identifiers by SemVer precedence. Explicit default cannot downgrade. Only rollback may activate a lower verified release.

See [command semantics](../../docs/PA-E.md#e1--contract-and-prerequisites). E5 preserves all nine forms. --help and --version work without HOME. doctor reports paths and host observations, PATH conflicts and local store integrity. PATH is diagnostic input, never verifier authority. File mode bits do not prove executable access. Use --quiet to suppress progress and optional warnings. Explicit query results and actionable errors remain. Use --no-color or set NO_COLOR to suppress ANSI. A local directory operand is a path, never a URL fetch instruction.

| Exit | Native CLI meaning |
|---|---|
| 0 | Operation completed |
| 2 | Invalid arguments |
| 3 | Store query failed or no current selection |
| 4 | Missing prerequisites or policy, input authenticity, metadata or payload verification failed |
| 5 | Archive, integrity, storage, mutation lock, activation, removal or recovery failure |
| 6 | Native stdout write or flush failed, including a closed pipe |

Both native commands stop on detected stdout failure. A failed doctor report returns 6 even if prerequisites are missing. Stderr is best effort. A closed diagnostic stream does not change the primary status or undo an operation. Shell utility errors retain the shell contract below.

Doctor checks /usr/bin/cosign and /etc/kurumiup/trusted_root.json without executing Cosign. It reports file presence, readability, executable mode bits where applicable and final symlink rejection. It checks SHA-256 against the exact F1 baseline. Matching bytes alone do not authorize any release. PATH only informs launcher diagnostics. System glibc is reported by /usr/bin/getconf with an empty environment if available. Capacity refers to the nearest accessible existing data ancestor. No write probe, filesystem durability or program ABI guarantee follows.

Query contention or pending recovery returns 3 from list/current. Doctor reports both host and store errors, giving prerequisite failures priority (4), otherwise 5 for store errors. The shell bootstrap uses 2 for syntax and 4 for explicit trust or prerequisite failures. It passes through native exit codes and may propagate a failing system utility status. Treat every nonzero result as failure.

Progress goes to stderr at actual verification, extraction and activation boundaries. No estimated progress. Query data goes to stdout. Only interactive install and bootstrap show a static wordmark with both streams on terminals and a usable TERM. The site palette is #f5a6d8 and #8dbbff. UTF-8 locales use blocks and other locales use ASCII. COLUMNS below 30 selects the short mark, below 6 hides it. Unset width assumes 30 columns. No shell profile changes.

## Local toolchains

Use an exact version and a local release directory with `install VERSION --from DIR` or `update VERSION --from DIR`. The first install activates. A later install keeps the current selection. Update selects a newer release and retains the old one. Use `default VERSION` for a verified installed selection and `rollback VERSION` for an explicit downgrade. A recorded version cannot acquire a different manifest. Retained receipts prevent implicit downgrade on fresh activation or update.

`list` and `current` show the target and binary archive SHA-256. A star marks the active version. `doctor` reports local integrity separately from signer trust. Queries never repair. Retry a trusted mutation for recovery. If that fails, preserve the store and journal for inspection. `uninstall VERSION` requires switching away first when alternatives exist. Last removal detaches only the owned launcher. No shell edits, sudo or automatic PATH changes. Keep HOME and XDG_DATA_HOME stable.

## Module boundaries

The shared CLI routes syntactically valid requests. version owns ordering. host resolves XDG defaults without creating them. policy refuses unconfigured production trust. Production trust remains disabled.

verify snapshots local inputs and invokes pinned external Cosign. release enforces a canonical manifest and record. Only verification code constructs the private verified release handle. The store consumes sealed binary snapshots under the [E3 profile](SECURITY.md#e3-extraction-boundary). See the [E4 transaction protocol](SECURITY.md#e4-transactions). Future HTTPS acquisition must enforce transport limits and freshness without conferring trust. Any embedded verifier must pass the same negative corpus before substitution.

## Dependency policy

Only the [approved E3 dependencies](DEPENDENCIES.md) are permitted. No compiler path dependencies. Keep unsafe code forbidden. Before adding any direct or transitive dependency, report purpose, standard library alternative, exact version, maintenance, license expression and texts, notices or source obligations, enabled features, build-time execution, unsafe code, advisories, target compatibility and graph delta. Require owner approval first. Record locked checksums, offline reproducibility and independent review. Audit Rust libraries, native linkage and distributed utilities separately at PA-F. Cosign is an external prerequisite. Never auto-install it or trust PATH discovery.

See [threat model](SECURITY.md) and [test strategy](TESTING.md).
