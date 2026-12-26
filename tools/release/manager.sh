#!/bin/sh
# Invoke with env -i in a networkless Jammy root. No Python in the image.
set -eu
umask 022
test "$#" = 5
case "$1" in /work/a|/work/second-root) ;; *) exit 2 ;; esac
case "$5" in tools|launcher) ;; *) exit 2 ;; esac
test "$(id -u):$(id -g)" = 10001:10001
export PATH=/opt/rust/bin:/usr/bin:/bin HOME="$1" LC_ALL=C LANG=C TZ=UTC
export SOURCE_DATE_EPOCH="$2" CARGO_INCREMENTAL=0 CARGO_NET_OFFLINE=true
export CARGO_HOME="$1/cargo" CARGO_BUILD_JOBS=2 BUILD_ROOT="$1"
export PINNED_RUSTC=/opt/rust/bin/rustc RUSTC=/inputs/release/rustc
export CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER="$1/map-cc"
cd "$1"
test "$(pwd -P)" = "$1"
test "$(cat /inputs/commit)" = "$3"
test "$(cat /inputs/epoch)" = "$2"
printf '%s\n' "$4" | grep -Exq '[a-f0-9]{64}'
printf '%s  prepared/selection.json\n' "$4" | sha256sum --quiet -c -
cmp map-cc /inputs/release/map-cc
test -d links; test ! -L links
test -s bin/kurumi
test ! -e cargo/config; test ! -e cargo/config.toml
sed 's|  manager-cache/|  cargo/|' /inputs/manager-cache.sha256 > manager-cache.sha256
sha256sum --quiet -c manager-cache.sha256
if test "$5" = tools; then
    test ! -e cargo/registry/src
    test ! -e bin/kurumiup; test ! -e bin/kurumi-manual
    stage=prepared/manager
    set -- --bin kurumiup --bin kurumi-manual
else
    test -s bin/kurumiup; test -s bin/kurumi-manual
    test ! -e bin/kurumi-launch
    sha256sum --quiet -c helper.sha256
    stage=launcher
    set -- --bin kurumi-launch
fi
test ! -e "$stage/target"; test ! -L "$stage/target"
sha256sum --quiet -c "$stage.sha256"
(
    cd "$stage"
    cmp Cargo.lock /inputs/manager.lock
    cargo build --offline --locked --release "$@"
    cmp Cargo.lock /inputs/manager.lock
)
sha256sum --quiet -c "$stage.sha256"
while test "$#" -gt 0; do
    install -m 0755 "$stage/target/release/$2" "bin/$2"
    shift 2
done
