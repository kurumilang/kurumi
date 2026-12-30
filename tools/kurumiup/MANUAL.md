# Offline installation and removal

**Review instructions only. Production trust is disabled.** The GitHub Actions issuer alone grants no trust. Verifier inputs are pinned. No release, installer URL or Kurumi signer is approved. A valid invocation currently stops with status 4 before installing. Do not edit pins, use a test verifier or run the unsigned PA-D archives. All examples below describe a future approved release. Uppercase operands denote exact values from trusted instructions. Run one route only.

## Prerequisites

Use an unprivileged Linux x86-64 GNU account with a private home, usable procfs, the GNU loader, trusted system utilities and executable private staging space. Use local filesystems supporting the [transaction protocol](SECURITY.md#e4-transactions). Check the supported glibc baseline and platform against the release notes. Use `uname -sm` and `getconf GNU_LIBC_VERSION`. Building Kurumi programs also requires the native C toolchain, linker and development headers. Neither installation route requires Rust, Cargo, Python or sudo.

Use an already provisioned, independently authenticated Cosign executable and root file. Missing prerequisites stop setup. No automatic package installation, network downloads or shell edits occur. Run `type -a kurumi kurumiup` and inspect existing files and symlinks before choosing a prefix. Keep HOME and XDG_DATA_HOME stable. Relative XDG values fall back to the home defaults.

## Authenticate before execution

1. Follow [first-use authentication](AUTHENTICATION.md#first-use-and-trust) from a trusted copy. Use a fresh user-owned 0700 directory with no other writers. Require independently approved, unexpired policy and exact release, manager, target and commit. Check verifier and root hashes against trusted values before invoking Cosign. Authenticate the manifest offline with exact identity and issuer and the approved bundle. Stop on any error.
2. Use only the five expected regular files, in the documented order, with the bound sizes. Reject links and unexpected release payloads. Recompute the entire manifest with explicit literal file names. For example, after substituting V, M and T, run the following inside the private snapshot. Use a fresh output name outside the snapshot. Never derive shell commands from the manifest.

~~~sh
sha256sum -- release.v1 kurumiup-M.sh kurumiup-M-T kurumi-V-source.tar.gz kurumi-V-T.tar.gz > ../NEW-PRIVATE-DIRECTORY/expected
cmp -- ../NEW-PRIVATE-DIRECTORY/expected SHA256SUMS
~~~

3. Stop unless both commands succeed and the [record](AUTHENTICATION.md) matches the independently expected identifiers and payload sizes. Any change to the snapshot requires restarting authentication. Only after verification grant owner execute permission to the selected native file. Never extract with a generic archive command.

## Managed route

From the private snapshot run **one** of these two commands. The first avoids the bootstrap script. The second requires the independently authenticated versioned script and executable temporary storage.

~~~sh
./kurumiup-M-T --bootstrap V --from .
/bin/sh ./kurumiup-M.sh
~~~

The native handoff checks the running executable against the authenticated manager hash. It installs the manager under XDG_DATA_HOME/kurumiup/manager with its own current pointer, receipts and journal. The public link is ~/.local/bin/kurumiup. Repeat the trusted procedure for manager upgrades. A recorded manager version is bound to its original manifest. Resolve conflicting records through release engineering.

Install the compiler separately from the same verified snapshot.

~~~sh
"$HOME/.local/bin/kurumiup" install V --from .
"$HOME/.local/bin/kurumiup" current
"$HOME/.local/bin/kurumi" version
~~~

## Independent compiler route

Use the standalone `kurumi-manual` executable without installing or running Kurumiup. It shares the reviewed native validation and transaction code. It still requires the complete authenticated five-file snapshot as inert input. **The helper itself is outside that manifest.** Follow the [approved four-file architecture](MANUAL-DISTRIBUTION.md). A trusted external launcher must verify both detached signatures, all metadata and the exact immutable executable bytes before every launch. No qualified launcher or approved signed helper is available. Stop here until the PA-F gate passes.

First authenticate the bootstrap, manifest and snapshot as above. Check the launcher size and SHA-256 against the independently approved record. Keep the launcher and its own bundle in LAUNCH_DIR and only the four helper files in HELPER_DIR. Both directories and RELEASE_DIR must be trusted absolute paths. From the private release directory, substitute the actual values below. Stop on any verification error. This route does not install Kurumiup.

~~~sh
/bin/sh kurumiup-M.sh --launch LAUNCH_DIR HELPER_DIR install V --from RELEASE_DIR
/bin/sh kurumiup-M.sh --launch LAUNCH_DIR HELPER_DIR current
"$HOME/.local/kurumi-manual/bin/kurumi" version
~~~

The manual store is XDG_DATA_HOME/kurumi-manual with a default of ~/.local/share/kurumi-manual. It has independent selection and history. The helper never installs itself. Both routes require the exact [archive profile](SECURITY.md#e3-extraction-boundary), staged hash checks, an executable probe and a successful public probe. Clean-host equivalence remains open.

## PATH for the current session

Check for collisions first. Keep one selected prefix on PATH. These examples use the managed route. For the manual route substitute `$HOME/.local/kurumi-manual/bin` for `$HOME/.local/bin`. Verify with `command -v kurumi` and `kurumi version`. Stop on an unexpected path. No configuration file is edited by the tools.

Bash and Zsh

~~~sh
export PATH="$HOME/.local/bin:$PATH"
~~~

Fish

~~~fish
set -gx PATH "$HOME/.local/bin" $PATH
~~~

For persistence, review and add the appropriate line yourself to ~/.bashrc, ~/.zshrc or ~/.config/fish/config.fish only if the prefix is absent. A new terminal without that line resets session-only changes.

## Selection, recovery and removal

Use the verified `kurumiup` or pass the same arguments to the external launcher for the standalone route.

| Operation | Effect |
|---|---|
| `list`, `current`, `doctor` | Inspect selection, local hashes and prerequisites. No repair. |
| `install V --from DIR` | Select first install. Later installs stay side by side. |
| `update NEW --from DIR` | Authenticate a newer release and switch. Retain the prior version. |
| `default NEW`, `rollback OLD` | Reverify an installed selection. Explicit rollback is required for a downgrade. |
| `uninstall V` | Switch first if alternatives exist. Final removal detaches only the owned compiler link. Receipts remain. |

Alpha.1 binds a single approved version and source commit. Rollback accepts only an explicitly selected, already installed, older toolchain that still passes the current signature, version, commit, file and executable checks. An earlier signed build outside policy is ineligible. There is no second production version for Alpha.1. Never install an old trust root or lower a TUF metadata floor to change toolchains.

After interruption preserve the store and run doctor. Resolve permission or space failures before retrying a trusted mutation. Do not delete a journal or force a symlink. Inspect retained partial staging separately. A failed post-commit cleanup can leave a committed selection.

Remove a managed manager version with `kurumiup --remove-manager M`. Remove inactive manager versions explicitly before the last active version. A failed ownership or integrity check stops removal. Compiler versions and their launcher remain usable independently. Retain a trusted bootstrap for future management. The manual helper can be removed separately after checking that its path and digest still identify your own verified copy. Preserve user projects, configuration, unrelated executables and history. Never recursively delete a shared bin or XDG tree. Undo only PATH entries you added.
