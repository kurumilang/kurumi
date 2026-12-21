# Kurumiup test strategy

Run from tools/kurumiup with a locked, offline toolchain. Start with the affected unit or integration case.

~~~sh
cargo test --locked --offline --lib
cargo test --locked --offline --test cli
cargo fmt --all -- --check
cargo clippy --locked --offline --all-targets -- -D warnings
cargo test --locked --offline --release
~~~

E1 covers SemVer order and boundaries, XDG fallback, disabled production policy and wildcard rejection. Integration tests run the actual executable with a cleared environment. They check exact manager identity, malformed requests, unsupported operations, ignored trust overrides, output channels, status codes and an empty disposable home after doctor. Compare compiler lockfile and normal/build graph hashes before and after manager changes. Root workspace tests do not exercise this package.

E2 focused command: `cargo test --locked --offline --lib verify::tests`. Also run `sh -n bootstrap.sh`. The unit-test-only subprocess checks exact arguments and returns synthetic status. Bootstrap tests rewrite only a disposable copy with isolated fixtures. No cryptography is simulated as proof. Test output distinguishes rejection before parsing from signed-record syntax checks. Actual Cosign, root expiry/revocation, certificate and transparency verification, real signed positive and negative cases and no-network behavior remain untested.

Extend [E6](../../docs/PA-E.md#e6--test-and-evidence-plan) in order. E2 needs isolated test-only verifier fixtures including valid signature with wrong issuer or workflow, missing roots and malformed bundles. No production trust exceptions. E3 needs bounded malformed archives and escape sentinels. E4 needs synchronized concurrency and crash injection at each durable transition. E5 needs terminal, quiet, manual bootstrap and independent uninstall checks. E6 needs offline clean-host lifecycle evidence. PA-F requires independently verified actual signed payloads and both build maps. Record failures separately and never substitute fixture results for production verification.

## E3 coverage

Run `cargo test --locked --offline --lib store` before the workspace gates. Tests generate a small inert GNU tar fixture locally. GNU tar 1.35 writes NULs for unused device fields. Only the test fixture converts those fields and checksum to the pinned D4 representation. Mutations cover escape names, type flags, duplicates, permissions, CRC/trailer, payload corruption, expansion and count limits, missing or extra inventory, contention, descriptor swaps, foreign links, no replacement and cleanup. Host test helpers use existing GNU tar and sha256sum. No extraction is delegated to tar.

The separate D4 replay under ~/.local/share/kurumi-evidence/pa-e3.p4v5xtur uses d4.rs as an additional disposable test in verify/tests/store.rs. It uses the actual D4 binary archive and D5 inventory with a synthetic manifest, source placeholder and verifier. It neither runs the compiler nor authenticates a real signature. Scratch stores start at a private directory descriptor. Absolute store resolution on a normal host, real signed installation, process interruption and rollback still require later gates.

## E4 coverage

Run `cargo test --locked --offline --lib lifecycle` and the workspace debug and release gates. Inert fixtures use a synthetic verifier restricted to tests. Subprocesses pause at named checkpoints. A competing writer must fail before the parent kills the child and reopens the same store. Cover six first-install, six selection and three last-removal interruptions. Check precommit restoration and postcommit completion. Exercise simulated space and permission errors, a real unwritable bin directory, public probe rejection, shared launcher locking, changed files and receipts, PATH conflicts and foreign links. No physical disk exhaustion or power cut.

The isolated D4 replay used the real archive with D5 inventory, synthetic authentication and the actual compiler probe. Tests pin private directory descriptors because the sandbox remaps ancestor ownership. Clean-host XDG traversal, actual Cosign and release eligibility remain separate checks.

## E5 terminal and setup

After moving the shared code into lib.rs use the library runner for unit cases. The CLI suite runs both entry points with cleared environments. Check syntax, fail-closed status, separated XDG locations, quiet errors, redirected output and disabled bootstrap overrides. The shell fixture asserts the exact native handoff and flag order. The manager fixture covers foreign launchers, wrong bytes, repeat installation and removal with a compiler sentinel. PTY checks in the E5 evidence directory exercise real terminal rendering. The native replay uses a private descriptor harness and synthetic verifier. Python is used only for development checks. No successful production authentication is claimed.

## E6 correction checks

Run cargo test --locked --offline e6_ for both CLI stream failures, PATH decoy, early staging faults and denied mkdir. The bootstrap_gate case checks missing and linked verifier and root inputs in both shell and Rust fixtures. reject_links_and_missing_files distinguishes release symlinks. kill_first_and_last now covers termination after creating the marker and before opening a fresh stage. Preserve the receipt interruption before stage-open because later attempts reuse the receipt. See docs/PA-E.md at repository root for evidence scope.
