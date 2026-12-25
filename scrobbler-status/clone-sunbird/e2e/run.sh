#!/bin/sh
# End-to-end test on Linux: the real .wasm in Sunbird's harness, with a fake native library and
# fake web answers. Run from the root of the Sunbird clone, set up as in the README, with gcc,
# wasm-opt and a nightly Rust. It patches the harness (undo with: git checkout crates/plugin-harness/src).
set -eu
here=plugins/scrobbler-status/clone-sunbird/e2e
mkdir -p /tmp/e2e/seed/native /tmp/e2e/wasm /tmp/e2e/events
gcc -shared -fPIC -o /tmp/e2e/stub.so $here/stub.c
sha=$(sha256sum /tmp/e2e/stub.so | cut -d' ' -f1)
cp /tmp/e2e/stub.so /tmp/e2e/seed/native/$sha.so
printf '{"e2e":{"libraries":["%s"],"running":[]}}' "$sha" > /tmp/e2e/seed/native.json
printf 'READY\nMESSAGE_CREATE\nMESSAGE_UPDATE\nMESSAGE_DELETE\nPRESENCE_UPDATE\n' > /tmp/e2e/events/windows.events

# Pack a copy of the plugin that expects the fake library, then restore the real hash.
real=plugins/scrobbler-status/native.sha256
cp $real /tmp/e2e/real.sha256
trap 'cp /tmp/e2e/real.sha256 '"$real" EXIT
trap 'exit 1' INT TERM HUP
printf '%s' "$sha" > $real
cargo build --release -p stand-in -p plugin-pack
./target/release/plugin-pack plugins/scrobbler-status --out /tmp/e2e/wasm
cp /tmp/e2e/wasm/scrobbler-status.wasm /tmp/e2e/wasm/e2e.wasm

git apply $here/harness-seed.patch
cp $here/e2e.rs crates/plugin-harness/tests/plugins/
grep -q '^mod e2e;' crates/plugin-harness/tests/plugins/main.rs || echo 'mod e2e;' >> crates/plugin-harness/tests/plugins/main.rs
E2E_SEED=/tmp/e2e/seed SUNBIRD_STAND_IN=$PWD/target/release/libstand_in.so \
   SUNBIRD_EVENTS=/tmp/e2e/events SUNBIRD_PLUGINS=/tmp/e2e/wasm \
   cargo test -p plugin-harness --test plugins -- e2e::
