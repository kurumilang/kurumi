#!/bin/sh
# One clean, networkless Jammy container per root. Pass only the reviewed inputs.
set -eu
umask 022
case "$1" in /work/a|/work/second-root) ;; *) exit 2 ;; esac
test "$#" = 4
test "$(id -u):$(id -g)" = 10001:10001
test ! -e "$1/cargo/registry/src"
test ! -e "$1/prepared/manager/target"
export PATH=/opt/rust/bin:/usr/bin:/bin HOME="$1" LC_ALL=C LANG=C TZ=UTC
export SOURCE_DATE_EPOCH="$2" CARGO_INCREMENTAL=0 CARGO_NET_OFFLINE=true
export CARGO_HOME="$1/cargo" CARGO_BUILD_JOBS=2 BUILD_ROOT="$1"
export PINNED_RUSTC=/opt/rust/bin/rustc RUSTC=/inputs/recipe/rustc
export CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER="$1/map-cc"
cd "$1"
cmp map-cc /inputs/release/map-cc
test -d links && test ! -L links
test -s bin/kurumi
sed "s|  manager-cache/|  cargo/|" /inputs/manager-cache.sha256 > manager-cache.sha256
sha256sum --quiet -c manager-cache.sha256
cmp prepared/manager/Cargo.lock /inputs/manager.lock
cd prepared/manager
cargo build --offline --locked --release --bin kurumiup --bin kurumi-manual
cmp Cargo.lock /inputs/manager.lock
cd ../..
for name in kurumiup kurumi-manual; do
    test ! -e "bin/$name"
    install -m 0755 "prepared/manager/target/release/$name" "bin/$name"
done
python3 -B /inputs/release/prepare.py launcher "$3" "$4"
cd launcher
cargo build --offline --locked --release --bin kurumi-launch
cmp Cargo.lock /inputs/manager.lock
test ! -e ../bin/kurumi-launch
install -m 0755 target/release/kurumi-launch ../bin/kurumi-launch
