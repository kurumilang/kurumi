# Standalone helper distribution v1 · architecture approved

Niri (@notniri) approved the four-file architecture on 2026-12-21. MEDIUM-3 remains a mandatory open PA-F gate for real signed artifacts. Local implementation and synthetic evidence do not qualify a hosted release. The approved issuer is https://token.actions.githubusercontent.com. The exact [initial trust inputs](../../docs/PA-F1-decision.md#independent-initial-trust--accepted) are approved. No Kurumi signer, helper, bundle or release is approved for use. Fail closed until every prerequisite is met. The helper cannot establish its own initial trust.

## Separate release unit

Keep release.v1 and its five-file compiler manifest unchanged. For an independently selected canonical helper version M and target T = x86_64-unknown-linux-gnu, derive H = kurumi-manual-M-T. Require exactly four regular, single-link files in a separate private directory. Reject links, duplicate or unrecognized names and unsupported versions. M follows the manager's version syntax and can change independently of compiler version V.

| Name | Binding |
|---|---|
| H | Native ELF, 1 through 67108864 bytes |
| H.sigstore.json | Detached offline Sigstore bundle over the exact ELF |
| H.release.v1 | Canonical descriptor, at most 4096 bytes |
| H.release.v1.sigstore.json | Detached offline bundle over the exact descriptor |

Each bundle is bounded to 1048576 bytes. The descriptor is ASCII with LF after every row, no blank lines, no extra whitespace, exactly these rows in order. Angle brackets mark fields only.

```text
kurumi-manual-release-v1
<M>
<T>
<40 lowercase hex source commit>
<positive decimal expiry in UTC Unix seconds>
<positive decimal byte count> <64 lowercase hex SHA-256> <H>
```

Use single spaces, no leading decimal zeroes. Never derive file operands or trust settings from downloaded text. The descriptor binds identity, expiry and digest. The second signature over H ensures the detached ELF requirement in MANUAL.md. Do not reuse a version and target for different bytes.

## Verification before first execution

1. Independently authenticate the instructions, verification tools and launcher before handling untrusted inputs. Select the exact current M, T, source commit, allowed validity window and expected ELF digest through that trusted channel. Require the owner-approved Cosign version and executable SHA-256, literal workflow certificate identity including ref, exact OIDC issuer, root digest and offline verification policy. Apply the same policy to both signatures. No PATH fallback, wildcard, environment override, package-selected root or implicit latest.
2. Use a trusted external launcher to acquire inert snapshots under a private user-owned 0700 directory with trusted ancestors. Reject unsafe paths, links, unexpected types, lengths and names. Keep bytes non-executable during acquisition. Do not run H, even for --version, to perform these checks.
3. Verify H.release.v1 against H.release.v1.sigstore.json with the [offline blob policy](AUTHENTICATION.md). Enforce canonical syntax, exact selected version, platform and commit, the current approved release, and a trusted clock within policy and strictly before descriptor expiry. Reject superseded or replayed metadata even when unexpired. Stop if freshness, clock, revocation status or required evidence cannot be established.
4. Verify H against H.sigstore.json independently with the identical pins. Require valid certificate at signing time, trusted timestamp and transparency evidence for each signature. Recompute the exact byte count and SHA-256 over the immutable executable snapshot. Require equality to both descriptor fields and the independently expected digest. Any missing check, mismatch or verifier failure forbids execution. Neither signature can substitute for the other.
5. Launch only those verified bytes. The verification-to-execution handoff must resist replacement and in-place mutation. Never reopen a mutable download path for execution. A proposed Linux implementation is to copy into a private memfd, apply and confirm write, grow, shrink and seal locks before verification, verify and hash that same sealed object, then execute through its retained descriptor. Require demonstrated verifier and kernel compatibility. If immutable handoff is unavailable, stop. An open descriptor alone does not prevent in-place writes. This mechanism is a design option pending PA-F evidence.
6. After verification, compare the reported version and target. Keep the four private files and repeat verification before later launches. Authenticate replacements independently. The helper must still verify the full five-file compiler snapshot through E2. Never install the manager implicitly.

## Mandatory PA-F evidence · open

Use real signed artifacts for both positive verifications. Capture both statuses and outputs, release and policy identifiers, signer and issuer, tool and root digests, trusted time, commit, platform, lengths, hashes and proof of immutable handoff. Demonstrate the manual route independently on the clean offline host.

Require negative tests for stale and expired metadata, modified or truncated executable, wrong length or hash, wrong version, platform or commit, wrong signer, issuer or root for either signature, each bundle absent individually, swapped or modified bundles, invalid clock, symlink, extra file and network denial. Attempt replacement after verification and mutation through another handle. Prove the substituted executable never runs and failed checks permit zero helper executions. No tests in this section have been performed here.

## F1 launcher prototype · disabled

The separate native kurumi-launch entry point is a prerequisite for the four-file unit. Never add it to that unit or to the five-file compiler manifest. Obtain its exact build, target, expiry, length, digest, detached bundle and authenticated instructions independently through an administrator-controlled channel. Require an already trusted verifier, separately provisioned root and a literal owner-approved workflow identity, issuer and immutable ref. Check signature, time, revocation policy and independently approved digest before first execution or replacement. Use a protected read-only location under trusted ancestors with no intervening writable copies. Neither a self-check nor an unverified bootstrap download can establish this trust. No distribution channel is approved yet.

The same authorized release job signs the launcher as a fourth subject. Deliver it with kurumi-launch.sigstore.json separately from the four helper files. Its exact size and SHA-256 are also embedded in the independently authenticated bootstrap. Check those against the external approval before use. The [manual route](MANUAL.md#independent-compiler-route) checks the manifest, launcher digest and its detached signature against the pinned offline verifier on each invocation. It uses an unlinked private copy and executes through the same read descriptor. This relies on a trusted account, private executable temporary storage and procfs. It does not defend against a hostile same-UID process. The subsequent sealed helper handoff remains mandatory.

The internal command shape is kurumi-launch PRIVATE-DIR [manual arguments]. Missing directory returns 2. Verification or handoff failure returns 4. Successful exec inherits the helper's exit contract. Production and helper selection are both unset. An eventual trusted selection binds this launcher build's manager version, target, source commit, validity window, byte count and digest. Supersession and revocation must be handled by trusted external provisioning before enabling it.

The launcher anchors the input directory with openat2, snapshots bounded owner files into sealed memfds and authenticates the descriptor and ELF separately. Cosign sees a descriptor duplicate as /proc/self/fd/0. The hash check and Linux exec via /proc/self/fd/N refer to the retained sealed ELF. Scratch files are discarded before exec. No fallback to the original path. This requires trusted procfs, loader, system binaries, clock, kernel and user account. A hostile same-UID process controlling the launcher or verifier is outside the model. Synthetic verifier transport and a local ELF fixture do not qualify Cosign or the release artifact. See [F1 lab](../../docs/PA-F1-lab.md).
