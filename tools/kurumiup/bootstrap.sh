#!/bin/sh
# Run only an independently authenticated copy in a private release directory.
# Release engineering must bind these literals in a reviewed, per-release build.
set -eu
umask 077
user_path=${PATH-}
export PATH=/usr/bin:/bin LC_ALL=C
unset CDPATH ENV BASH_ENV
issuer=''
identity=''
not_before=0
expires=0
# Fixed verifier and service root only. No approved Kurumi signer or release.
cosign_sha='51c91de4d1a42872db0067b48518175e8cb08f6c1d53c21bdc8cb1c552f53afe'
root_sha='6494e21ea73fa7ee769f85f57d5a3e6a08725eae1e38c755fc3517c9e6bc0b66'
commit=''
launcher_size=0
launcher_sha=''
version=''
manager='0.1.0-alpha.1'
target='x86_64-unknown-linux-gnu'
verifier=/usr/bin/cosign
root=/etc/kurumiup/trusted_root.json

fail() { printf 'kurumiup: error [4]: %s\nCheck the approved offline release and trust policy.\n' "$1" >&2; exit 4; }
quiet=0
plain=0
launch_dir=
if [ "${1-}" = --launch ]; then
    test "$#" -ge 3 || fail 'expected launcher and helper directories'
    case "$2" in /*) launch_dir=$2 ;; *) fail 'use an absolute launcher directory' ;; esac
    case "$3" in /*) ;; *) fail 'use an absolute helper directory' ;; esac
    shift 2
else
    for opt do
        case "$opt:$quiet:$plain" in
            --quiet:0:*) quiet=1 ;;
            --no-color:*:0) plain=1 ;;
            *) printf 'Usage: bootstrap.sh [--quiet] [--no-color]\n' >&2; exit 2 ;;
        esac
    done
fi
status() { if [ "$quiet" = 0 ]; then printf '%s\n' "$1" >&2; fi; }
for pin in "$issuer" "$identity"; do
    case "$pin" in *[!a-zA-Z0-9:/._@-]*) fail 'invalid trust pin';; esac
    case "$pin" in https://?*) ;; *) fail 'production trust disabled';; esac
done
case "$version" in ''|*[!0-9a-zA-Z.-]*) fail 'invalid release version';; esac
case "$commit" in *[!0-9a-f]*) fail 'invalid commit';; esac
check_window() {
    now=$(date +%s) || fail 'clock unavailable'
    test "$not_before" -gt 0 && test "$now" -ge "$not_before" && test "$now" -lt "$expires" || fail 'policy rejected: invalid time window'
}
test "${#commit}" = 40 && test "$commit" != 0000000000000000000000000000000000000000 || fail 'policy rejected: invalid commit'
test "$issuer" = 'https://token.actions.githubusercontent.com' &&
    test "$identity" = "https://github.com/kurumilang/kurumi/.github/workflows/release.yml@refs/tags/v$version" || fail 'policy rejected: unexpected workflow or issuer'
for hash in "$cosign_sha" "$root_sha"; do
    case "$hash" in *[!0-9a-f]*) fail 'policy rejected: hash format';; esac
    test "${#hash}" = 64 || fail 'policy rejected: hash length'
done
check_window
test "$(uname -s):$(uname -m)" = Linux:x86_64 || fail 'requires Linux x86-64'
case "$(getconf GNU_LIBC_VERSION)" in "glibc "*) ;; *) fail 'GNU libc required';; esac
test "$(stat -c '%u:%a' .)" = "$(id -u):700" || fail 'use a private user-owned release directory'
test "$(id -u)" != 0 || fail 'run unprivileged'

digest() {
    result=$(sha256sum < "$1") || return 1
    printf '%s\n' "${result%% *}"
}
scratch=$(mktemp -d /tmp/kurumiup.XXXXXXXXXXXX)
trap 'rm -rf -- "$scratch"' EXIT
trap 'exit 4' HUP INT TERM
copy() {
    test ! -L "$1" || fail 'input symlink rejected. Use a private regular file.'
    test -f "$1" || fail 'missing or unsafe input'
    head -c "$(($3+1))" -- "$1" > "$scratch/$2"
    test -s "$scratch/$2" && test "$(stat -c %s "$scratch/$2")" -le "$3" || fail 'invalid input size'
}
status 'Checking Cosign and trust roots.'
test ! -L "$verifier" || fail 'Cosign symlink rejected. Use the approved regular executable.'
test -f "$verifier" && test -r "$verifier" && test -x "$verifier" || fail 'Cosign missing or unusable. Provision the approved verifier at /usr/bin/cosign.'
test -n "$cosign_sha" && test "$(digest "$verifier")" = "$cosign_sha" || fail 'untrusted Cosign'
test ! -L "$root" || fail 'Trust root symlink rejected. Use the approved regular root file.'
test -f "$root" && test -r "$root" || fail 'Trust root missing or unusable. Provision the approved root at /etc/kurumiup/trusted_root.json.'
copy "$root" trusted_root.json 4194304
test -n "$root_sha" && test "$(digest "$scratch/trusted_root.json")" = "$root_sha" || fail 'untrusted roots'
copy SHA256SUMS SHA256SUMS 4096
copy SHA256SUMS.sigstore.json SHA256SUMS.sigstore.json 1048576
(
    cd "$scratch" || exit 4
    env -i HOME="$scratch" TMPDIR="$scratch" "$verifier" verify-blob --offline --new-bundle-format \
        --timeout 20s --trusted-root trusted_root.json --bundle SHA256SUMS.sigstore.json \
        --certificate-identity "$identity" --certificate-oidc-issuer "$issuer" SHA256SUMS
) </dev/null >/dev/null 2>&1 || fail 'manifest authentication failed'

status 'Manifest authenticated. Checking local payloads.'
script=kurumiup-$manager.sh
elf=kurumiup-$manager-$target
source=kurumi-$version-source.tar.gz
binary=kurumi-$version-$target.tar.gz
copy release.v1 release.v1 524288
copy "$script" "$script" 65536
running_hash=$(digest "$0")
copy_hash=$(digest "$scratch/$script")
test "$running_hash" = "$copy_hash" || fail 'different bootstrap bytes'
copy "$elf" "$elf" 67108864
copy "$source" "$source" 67108864
copy "$binary" "$binary" 134217728
cd "$scratch"
sha256sum -- release.v1 "$script" "$elf" "$source" "$binary" > expected
expected_hash=$(digest expected)
actual_hash=$(digest SHA256SUMS)
test "$expected_hash" = "$actual_hash" || fail 'manifest or payload mismatch'
{
    printf '%s\n' kurumi-release-v1 "$version" "$manager" "$target" "$commit"
    for item in "$script" "$elf" "$source" "$binary"; do
        size=$(stat -c %s "$item")
        printf '%s %s\n' "$size" "$item"
    done
} > header
head -n 9 release.v1 > received
expected_hash=$(digest header)
actual_hash=$(digest received)
test "$expected_hash" = "$actual_hash" || fail 'release metadata mismatch'
check_window
if [ -n "$launch_dir" ]; then
    # These pins are in the already authenticated, manifest-listed script.
    test "$launcher_size" -gt 0 && test "$launcher_size" -le 67108864 ||
        fail 'invalid launcher selection'
    copy "$launch_dir/kurumi-launch" launcher "$launcher_size"
    copy "$launch_dir/kurumi-launch.sigstore.json" launcher.sigstore.json 1048576
    test "$(stat -c %s launcher)" = "$launcher_size" || fail 'launcher length mismatch'
    chmod 500 launcher
    exec 3<launcher
    rm -- launcher
    test "$(digest /proc/self/fd/3)" = "$launcher_sha" || fail 'launcher digest mismatch'
    env -i HOME="$scratch" TMPDIR="$scratch" "$verifier" verify-blob --offline --new-bundle-format \
        --timeout 20s --trusted-root trusted_root.json --bundle launcher.sigstore.json \
        --certificate-identity "$identity" --certificate-oidc-issuer "$issuer" /proc/self/fd/0 \
        <&3 >/dev/null 2>&1 || fail 'launcher authentication failed'
    check_window
    # No pathname lookup in the download directory after verification.
    env -i HOME="$HOME" XDG_DATA_HOME="${XDG_DATA_HOME-}" PATH="$user_path" \
        TERM="${TERM-}" COLUMNS="${COLUMNS-}" LC_ALL=C /proc/self/fd/3 "$@"
    exit "$?"
fi
chmod 700 "$elf"
# Preserve the user's launcher resolution for conflict checks only.
status 'Payload checks complete. Starting native verification.'
set -- "$@" --bootstrap "$version" --from .
if [ "${NO_COLOR+x}" = x ] && [ "$plain" = 0 ]; then set -- --no-color "$@"; fi
env -i HOME="$HOME" XDG_DATA_HOME="${XDG_DATA_HOME-}" PATH="$user_path" \
    TERM="${TERM-}" COLUMNS="${COLUMNS-}" LC_ALL=C "./$elf" "$@"
