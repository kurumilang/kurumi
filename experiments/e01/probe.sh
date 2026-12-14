#!/bin/sh
set -eu
export TMPDIR="$PWD"
cargo tree --locked --offline -e features > features.txt
cargo metadata --format-version 1 --locked --offline > metadata.json
python3 - <<'PY'
import json
data=json.load(open('metadata.json'))
for p in sorted(data['packages'],key=lambda p:p['name']):
    print(p['name'],p['version'],p['rust_version'],p['license'],p['license_file'])
PY
cargo run --locked --offline > probe.clif
sh verify.sh probe
