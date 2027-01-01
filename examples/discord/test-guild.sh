#!/usr/bin/env bash
# Run from a trusted checkout. No inherited Discord credential is used.
set -euo pipefail
set +x
unset DISCORD_TOKEN
if [[ $# != 3 || ! $1 =~ ^[1-9][0-9]{16,19}$ || ! $2 =~ ^[1-9][0-9]{16,19}$ || ! $3 =~ ^[1-9][0-9]{16,19}$ ]]; then
    echo 'Usage: bash examples/discord/test-guild.sh TEST_GUILD_ID OPERATOR_USER_ID APPLICATION_ID' >&2
    exit 2
fi
cd "$(dirname "$0")/../.."
export CARGO_BUILD_JOBS=2
cargo build --offline --locked -p kurumi -p kurumi-discord-bridge
bin="$PWD/target/debug"
cd examples/discord/minimal
"$bin/kurumi" check --offline
work=$(mktemp -d)
trap 'rm -f -- "$work/ping"; rmdir -- "$work"' EXIT
"$bin/kurumi" build --offline
mv src/main "$work/ping"
printf 'This replaces the command list in test guild %s with /ping for two minutes of testing. The command remains registered after exit.\n' "$1"
read -rs -p 'Dedicated test bot token (hidden): ' DISCORD_TOKEN </dev/tty
printf '\n'
test -n "$DISCORD_TOKEN"
export DISCORD_TOKEN
python3 -I ../preflight.py "$1" "$2" "$3"
"$work/ping" "$bin/libkurumi_discord_bridge.so" --test-guild "$1" "$2"
