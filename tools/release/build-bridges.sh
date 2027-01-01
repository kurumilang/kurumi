#!/usr/bin/env bash
# Build Linux x86-64 bridge candidates against an extracted Ubuntu 22.04 sysroot.
set -euo pipefail
export LC_ALL=C
command -v jq >/dev/null
root=$(realpath -e "${1:?pass a Jammy sysroot}")
out=$(realpath -m "${2:?pass an empty output directory}")
lib="$root/usr/lib/x86_64-linux-gnu"
test -f "$lib/libssl.so.3" && test -f "$lib/libcrypto.so.3" || exit 1
test -f "$root/usr/include/openssl/ssl.h"
test -d "$root/usr/lib/gcc/x86_64-linux-gnu/11"
mkdir "$out"
cd "$(dirname "$0")/../.."
export CARGO_BUILD_JOBS=2 CARGO_INCREMENTAL=0 CARGO_TARGET_DIR="$out/build"
# Generated Rust (notably rustc_version_runtime) embeds the build root.
# Append path mappings without replacing the caller's compiler or hardening flags.
export PREVIOUS_RUSTC_WRAPPER="${RUSTC_WRAPPER:-}" RUSTC_WRAPPER="$out/path-map"
export BRIDGE_SOURCE="$PWD" BRIDGE_CARGO="${CARGO_HOME:-$HOME/.cargo}"
cat >"$RUSTC_WRAPPER" <<'WRAPPER'
#!/bin/sh
set -eu
if [ -n "$PREVIOUS_RUSTC_WRAPPER" ]; then set -- "$PREVIOUS_RUSTC_WRAPPER" "$@"; fi
exec "$@" "--remap-path-prefix=$BRIDGE_SOURCE=/kurumi" \
  "--remap-path-prefix=$BRIDGE_CARGO=/cargo" "--remap-path-prefix=$CARGO_TARGET_DIR=/build"
WRAPPER
chmod 755 "$RUSTC_WRAPPER"
export MAP_DIR="$out" JAMMY_ROOT="$root" OPENSSL_LIB_DIR="$lib" OPENSSL_INCLUDE_DIR="$root/usr/include" OPENSSL_STATIC=0
export CFLAGS_x86_64_unknown_linux_gnu="--sysroot=$root -I$root/usr/include/x86_64-linux-gnu"
cat >"$out/jammy-gcc" <<'LINK'
#!/bin/sh
set -eu
lib="$JAMMY_ROOT/usr/lib/x86_64-linux-gnu"
previous=
for arg in "$@"; do
    if [ "$previous" = -o ]; then
        case "${arg##*/}" in
            libkurumi_data_bridge*.so) set -- "$@" "-Wl,-Map,$MAP_DIR/data.map" ;;
            libkurumi_http_bridge*.so) set -- "$@" "-Wl,-Map,$MAP_DIR/http.map" ;;
        esac
    fi
    previous=$arg
done
exec gcc --sysroot="$JAMMY_ROOT" -B"$lib/" -B"$JAMMY_ROOT/usr/lib/gcc/x86_64-linux-gnu/11/" -L"$lib" "$@"
LINK
chmod 755 "$out/jammy-gcc"
export CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER="$out/jammy-gcc"
target=x86_64-unknown-linux-gnu
opts=(--locked --offline --release --target "$target" -p kurumi-data-bridge -p kurumi-http-bridge)
cargo build "${opts[@]}"
cargo test "${opts[@]}" --lib --no-run --message-format=json >"$out/tests.json"
for item in data http; do
    file="libkurumi_${item}_bridge.so"
    src="$CARGO_TARGET_DIR/$target/release/$file"
    test -s "$out/$item.map"
    readelf -dW "$src" >"$out/$item.dynamic"
    readelf -VW "$src" >"$out/$item.versions"
    if grep -Eq 'RPATH|RUNPATH|lib(ssl|crypto)\.so\.4' "$out/$item.dynamic"; then exit 1; fi
    python3 - "$out/$item.versions" <<'PY'
import re, sys
versions = re.findall(r'Name: GLIBC_([\d.]+)', open(sys.argv[1]).read())
if not versions or max(tuple(map(int, s.split('.'))) for s in versions) > (2, 35):
    sys.exit("ELF exceeds Jammy glibc baseline")
PY
    if [[ "$item" == data ]]; then
        for dep in ssl crypto; do grep -Fq "Shared library: [lib$dep.so.3]" "$out/$item.dynamic"; done
    fi
    cp "$src" "$out/$file"
    cp "$(jq -rs --arg name "kurumi_${item}_bridge" '.[] | select(.target.name == $name and .profile.test and .executable) | .executable' "$out/tests.json")" "$out/$item-test"
done
(cd "$out" && sha256sum *.so *-test > SHA256SUMS)
