# Local release authentication · PA-E2

**Kurumi release verification disabled.** The [approved F1 baseline](../../docs/PA-F1-decision.md#independent-initial-trust--accepted) binds Cosign v3.1.7 Linux amd64 and the exact service root in Rust and bootstrap. The TUF metadata root and artifact public key authenticate provisioning only. The GitHub issuer is approved. The signer, commit, time window and final release selection are unavailable. Never inherit trust for updates.

## First use and trust

1. Use a trusted system and clock. Obtain independent instructions, exact release version and commit, manager version, policy expiration, exact signer certificate identity and exact OIDC issuer, and a reviewed Cosign executable and trusted root from outside the download. Verify the program and root against separately approved SHA-256 values. Resolve any unexpected system ownership or writable parent directories first. Provisioning is outside the installer. Do not run a downloaded script to establish its own trust.
2. As an unprivileged user place only inert regular files in a fresh private 0700 directory. Do not follow links. Exclude concurrent writers. Use a clean environment and trusted system utilities. Authenticate SHA256SUMS before reading any digest. The planned fixed command shape is shown below. The variables represent independently approved values. No shipped script accepts environment overrides.
3. Check the canonical ordered file list below against the expected names and recompute the SHA-256 list independently with explicit filenames. Compare it byte for byte to the authenticated manifest. Never execute manifest lines or follow arbitrary filenames from it. Check the release header against the approved versions, target, commit and sizes. Refuse any mismatch before running either downloaded executable. If using a manual bootstrap, launch only the verified manager with --bootstrap VERSION --from DIR from this private snapshot.
4. The optional authenticated script must have the expected versioned filename. Invoke it via /bin/sh with a clean environment in that same directory. It independently verifies the bundle and private copies, checks its own bytes, header and all hashes, and launches the verified manager. It requires executable temporary storage. The manager repeats authentication and checks the full member inventory syntax before any future extraction. E5 authenticates the running manager and installs only that manager in the bootstrap transaction. Compiler installation is a separate request. See the [offline guide](MANUAL.md).

~~~sh
/usr/bin/cosign verify-blob --offline --new-bundle-format --timeout 20s \
  --trusted-root /etc/kurumiup/trusted_root.json --bundle SHA256SUMS.sigstore.json \
  --certificate-identity "$APPROVED_IDENTITY" --certificate-oidc-issuer "$APPROVED_ISSUER" SHA256SUMS
~~~

The template above is unqualified. The [v3.1.7 option reference](https://github.com/sigstore/cosign/blob/v3.1.7/doc/cosign_verify-blob.md) omits --offline and --new-bundle-format. Confirm exact behavior against independently authenticated bytes before approving any binary. See [F1 qualification](../../docs/PA-F1-preparation.md). Reject incompatible versions without weakening flags. Require real offline tests in a network-denied environment before enabling trust. No online fallback, regex, ambient key, transparency bypass or trust-on-first-use. System /usr/bin/sha256sum, the verifier path and parent directories are in the trusted OS boundary. Bootstrap additionally uses POSIX sh and GNU core utilities. Native verification requires procfs and private scratch space. Refuse releases on clock, root freshness or compromise concerns. Revoke old policy through independently authenticated instructions and a reviewed replacement build. Recheck existing receipts before reuse. Offline clients cannot detect all revocations or replays.

## Local set v1

Use ASCII and LF including a final LF. V is the requested canonical compiler version, M the running manager version, T is x86_64-unknown-linux-gnu. SHA256SUMS is at most 4096 bytes. Each of its five ordered lines contains 64 lowercase SHA-256 hex characters, two spaces and the exact filename. No other records. The adjacent detached bundle SHA256SUMS.sigstore.json is at most 1 MiB. Other directory entries are never used.

| Filename after substitution | Maximum |
|---|---|
| release.v1 | 512 KiB |
| kurumiup-M.sh | 64 KiB |
| kurumiup-M-T | 64 MiB |
| kurumi-V-source.tar.gz | 64 MiB |
| kurumi-V-T.tar.gz | 128 MiB |

The first five lines of release.v1 are literal kurumi-release-v1, V, M, T and the 40 lowercase hexadecimal Git commit ID, one per line. Lines 6–9 give exact positive decimal byte size and filename for each payload in manifest order, separated by one space. Remaining rows use four single-space separated fields. Archive kind source or binary, lowercase SHA-256, positive decimal size, relative regular-file path below its archive root. No leading zeroes. At most 2048 entries and 256 MiB expanded total, 128 MiB per file. Unique paths per kind, no file ancestor conflicts, no dot-prefixed or empty components. Require source Cargo.lock and binary bin/kurumi. E2 checks declarations. E3 verifies and extracts the binary only, under the [storage profile](SECURITY.md#e3-extraction-boundary).

The script is release-specific and checks the pinned commit. Native selection checks the signed commit format and trusts the approved signer for that association. Independent commit reconciliation remains mandatory at PA-F. Use separate versioned release data for each compatible manager build. Do not repurpose the unsigned two-entry PA-D checksums.

## Failure boundary

Production rejects requests before opening source files while pins are unset. For configured verification, copy bounded inputs into a private temporary directory, verify the manifest before parsing, authenticate metadata before interpretation, then verify payload lengths and hashes. Never reuse the source path for extraction. VerifiedRelease owns the staged bytes and the sealed binary descriptor. Normal return removes them on drop. Abrupt termination can leave private verification scratch. E4 journals destination staging and activation separately. Selection rechecks the stored signed manifest, record and installed tree. Local diagnostics and removal check consistency without claiming signer authentication. Verifier stdout and stderr are suppressed. A zero exit from the independently pinned tool is required.
