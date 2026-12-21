# Kurumiup threat model

Protect the executable selected by the user, manager, release identity, trust roots, history and unrelated user data. Assume a trusted Linux kernel, account, home and independently provisioned bootstrap tools. Other users, download media, manifests before authentication, archive contents, environment overrides and interrupted operations are untrusted. Root or same-account compromise and malicious authorized releases require incident response. A signature alone cannot establish software safety.

## Production policy

Production verification remains disabled. The F1 verifier and service root hashes are pinned in src/policy.rs and bootstrap.sh. Require separate approval and synchronized review for any change. The signer and validity window remain unavailable. Niri (@notniri) approved GitHub Actions keyless signing, release.yml and the exact issuer https://token.actions.githubusercontent.com. The repository is kurumilang/kurumi. The proposed tag-qualified certificate identity remains unapproved. The expected workflow shape constrains future pins and cannot activate verification. Require separate approval before enabling pins. No patterns, trust on first use, CLI or environment overrides, fixture keys, release-provided roots or fallback. Keep test identities solely in test processes. Reassess pins on rotation or compromise and block affected releases pending independent review.

## Single-owner release authority

Niri (@notniri) alone authorizes signing and final publication through separate manual decisions. No second developer, human PR approval or independent human release vote is required. Independent technical audits, legal disposition and all artifact checks remain required. The [release protocol](../../docs/PA-F1-decision.md#ordered-authorization-gates) rejects manual dispatch alone. Require exact approved commit, tag, workflow digest, signed manifest, verified artifact bytes and a local comparison outside Actions. Stay disabled while private Free cannot enforce the planned gates.

Self-approval separates actions in time but gives no separation of duties. A compromised owner account can change protections and approve its own jobs. A compromised workstation can falsify the comparison. Keyless identity authenticates a workflow, not human intent. Require strong account protection, check settings and audit records externally and stop on unexplained changes. Suspected compromise requires pausing releases, reviewing prior approvals and re-establishing trust. A separate owner key is deferred. No production pins or bypasses are authorized here.

## Required defenses by stage

| Threat | Required control and rejection evidence |
|---|---|
| Substituted manager, verifier or shell bootstrap | E2 independent trusted tools and policy before first execution, exact blob checks and offline bundle verification. Reject even valid signatures by other workflows or issuers. |
| Manifest ambiguity, replay or changed bytes | E2 strict unique names, immutable private bytes, version/target/digest binding. E4 durable high-water mark and verified explicit rollback. Local history cannot detect withheld releases. |
| Traversal, links, decompression bombs or storage races | E3 bounded parsing, exact allowlists, directory-relative no-follow operations and exclusive private staging. No archive hooks. |
| Crash, racing writers, full disk or hostile uninstall destination | E4 lock, journal, sync, atomic pointer replacement, retained verified tree and receipt-scoped removal. Prove recovery and sentinel preservation. |
| PATH injection, unsafe XDG roots or terminal output | E1 never execute discovered tools. E2–E5 require trusted executable paths, ownership checks, escaped diagnostics and no secret logging. No sudo. |

The table spans multiple stages. [E2 authentication](AUTHENTICATION.md) was exercised only with isolated fixtures. Missing or incomplete trust configuration blocks acquisition before package access. Informational commands do not authorize changes.

## E3 extraction boundary

Only a VerifiedRelease from verification enters storage. The binary archive is copied once to a size-bounded anonymous Linux file, sealed against writes, shrink and growth, then hashed. The signed inventory lives in memory. Extraction consumes that descriptor even if the original files change. Source archives remain checksum-verified only and are never extracted by the manager.

The v1 binary profile uses the reviewed [30-file list](src/store/binary-v1.list) and exact signed member sizes and digests. It requires a single canonical gzip stream (GNU gzip -n -9), sorted numeric-owner GNU ustar with D4 device fields, a common octal epoch, one expected root, 0755 directories and bin/kurumi, 0644 other files and exact zero padding through a 10240-byte block. Compare complete expected headers instead of parsing tar-controlled destinations or lengths. Reject all deviations including longer names requiring prefixes, links and extensions. A packaging profile or notice change needs review. Timestamp equality is enforced within the archive. Its actual epoch is authenticated by the archive digest and checked against the release build evidence separately.

Limits include 128 MiB compressed, 128 MiB per file, 256 MiB total signed member data, 2048 inventory records, 100-byte USTAR names, 16 components and exactly 35 binary entries including directories. Check free space with 16 MiB headroom. Stream known lengths only and stop at the first excess byte. The 120-second check between entries is cooperative, not a hard process timeout or disk reservation. Each installed file is hashed through its open descriptor. No downloaded code runs during extraction.

Use a private XDG data root, trusted procfs and user-owned 0700 storage. Require an unprivileged account, safe ancestors and no links. Hold a nonblocking directory lock and stage in a random sibling under toolchains. Use descriptor-relative exclusive creation and openat2 beneath the stage without symlinks or mount crossings. Compare inode identity, reject extra links, set directories to 0700, files to 0400 and the compiler to 0500. Publish VERSION/TARGET with RENAME_NOREPLACE only after all checks. Refuse even an identical existing version until E4 handles verified idempotence. Normal failures clean the owned stage. Hostile same-account processes, abrupt termination and power-loss recovery are outside E3 guarantees. E4 adds the following lifecycle layer.

## E4 transactions

Trust the account, safe ancestors, procfs and local Linux filesystem semantics including flock, renameat2, symlink hard links and directory fsync. Same-UID adversaries and manual history deletion are outside this boundary. Lock the private data root and user-owned launcher directory in order, shared for reads and exclusive for changes. Contention fails immediately. Refuse PATH shadowing on activation and never replace unrelated launchers.

Keep immutable manifest, bundle and record under receipts/VERSION. A verified receipt reserves the identity even if a later step fails. Interruptions can leave a complete inactive version. The building marker records private staging. Recovery quarantines partial trees as interrupted.stage-* for review. Never automatically execute or merge them. Authenticate the selection, check the exact 30-member profile, modes, links, lengths and hashes, then check ELF class, machine, PIE, interpreter and bounded version output. Public activation repeats the probe.

Flush a pending intent with operation and old/new version names. Exchange current with .next on selection, using a relative toolchain target. Initially create the public kurumi link exclusively from a symlink anchor in ~/.local/bin. Both names must identify the same owned inode. Last removal detaches it and moves the version to .trash. Sync affected directories before renaming pending to committed. The public link and data root have separate durability boundaries. A crash can expose a verified provisional selection until recovery.

Pending recovery reverses the switch or restores the detached tree and launcher. Committed recovery completes cleanup. Check observed pointers and refuse conflicts. Delete only known unchanged toolchain members and empty directories. A commit-sync error has uncertain durability. Preserve evidence and retry recovery before another mutation. Read-only queries report a pending transaction. No claim of power-loss testing, production trust, external revocation checking or global freshness.

## E5 setup boundary

The shell and script-free routes both require independent authentication before first execution. The manager checks the running Linux executable against the authenticated manager digest before creating the manager store. It copies from /proc/self/exe with a bounded length and rehashes the result. The manager substore uses E4 locks, staging, a separate current pointer, immutable release receipts and a distinct launcher anchor. A version probe is required both before and after switching. Bootstrap accepts only the running manager version. No automatic downgrade or network update.

The standalone manual front end shares the archive and transaction implementation, uses its own prefix and rejects manager bootstrap and removal. The five-file compiler manifest does not authenticate this helper. Its separate distribution, trust evidence and supported-host extraction equivalence are approval gates. See [manual setup](MANUAL.md). Never weaken the five-file format to accept an extra manifest entry.

## Independent review boundaries

* INFO-1. The approved system verifier is launched by path after hashing. The version probe likewise uses a logical path after descriptor checks. This assumes trusted system tools, kernel, user account and HOME. No universal TOCTOU guarantee. Reassess descriptor-based execution or a sealed verifier if that boundary changes.
* INFO-2. The source archive is checked for size and digest and is never extracted by the manager. The signed manifest authenticates the release record's commit when real trust is available. Independent reconciliation remains mandatory at PA-F.
* INFO-3. The E6 audit archive omits crate cache contents. Checksums and inventory do not independently reproduce license file or build.rs observations. PA-004, six manifest-only entries, GCC Runtime Library Exception and glibc LGPL 6(b) review remain open. No legal acceptance.
* INFO-4. E5 test-binaries.sha256 identifies local binaries omitted from the review archive. Separately compiled E6 fixture binaries used modified test policy. Neither those binaries nor corrected builds inherit any prior production approval.

During staging, hold the writer lock and bind marker removal to the exact expected nonce and kind. Before mkdir succeeds, remove only the owned marker on ordinary failure. On early stage-open failure, remove only an empty directory using the pinned parent, sync it, then clear and sync the marker. If cleanup cannot be proven safe, preserve recovery state and surface the error. Interrupted staging uses the existing validated quarantine protocol on a subsequent writer.
