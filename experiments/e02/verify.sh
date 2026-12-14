#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
oracle="$PWD/oracle.c"
export CARGO_TARGET_DIR="$PWD/../../target"
cargo fmt -- --check
cargo clippy --locked --offline -- -D warnings
out="$CARGO_TARGET_DIR/e02"
mkdir -p "$out"
for opt in none speed; do
    profile=debug
    args=()
    if [[ $opt == speed ]]; then
        profile=release
        args=(--release)
    fi
    cargo build --locked --offline "${args[@]}"
    (
        cd "$out"
        for variant in valid temporary ancestor result stale premature; do
            base="$opt-$variant"
            "$CARGO_TARGET_DIR/$profile/kurumi-e02" "$opt" "$variant"
            cc -std=c11 -O2 -Wall -Wextra -Werror -fPIE -pie -Wl,-z,text,-z,noexecstack \
                "$base.o" "$oracle" -o "$base"
            objdump -dr "$base.o" > "$base.asm"
            status=0
            "./$base" > "$base.out" || status=$?
            echo "$base exit=$status"
            cat "$base.out"
            case "$variant" in
                valid) test "$status" = 0; continue ;;
                temporary) code=42; expected='poll=3 invalidated=2' ;;
                ancestor) code=42; expected='poll=5 invalidated=1' ;;
                result) code=42; expected='poll=14 invalidated=8' ;;
                stale) code=43; expected='poll=13 expected=0000000001230023456005678000 observed=0000000001230023456005678900' ;;
                premature) code=43; expected='poll=13 expected=0000000001230023456005678000 observed=0000000001230023456805678000' ;;
            esac
            test "$status" = "$code"
            grep -Fxq "$expected" "$base.out"
        done
    )
done
cmp "$out/none-valid.out" "$out/speed-valid.out"
