#!/bin/sh
set -eu

repo_root=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
bundle_dir="$repo_root/plugins/test-sine/bundle"
target_dir=${CARGO_TARGET_DIR:-/tmp/functone-mp13a-plugin-target}
mkdir -p "$bundle_dir"
RUSTFLAGS="${RUSTFLAGS:-} -C link-arg=--export-memory" CARGO_TARGET_DIR="$target_dir" \
  cargo build --manifest-path "$repo_root/plugins/test-sine/Cargo.toml" \
    --target wasm32-unknown-unknown --release
cp "$target_dir/wasm32-unknown-unknown/release/functone_test_sine_plugin.wasm" \
  "$bundle_dir/test-sine.wasm"
hash=$(sha256sum "$bundle_dir/test-sine.wasm" | cut -d ' ' -f 1)
cat > "$bundle_dir/plugin.json" <<EOF
{
  "manifest_version": 1,
  "plugin_id": "org.functone.test-sine",
  "plugin_version": "1.0.0",
  "abi_version": 1,
  "module": "test-sine.wasm",
  "sha256": "$hash",
  "kind": "source",
  "reproducibility": "pure",
  "audio": { "inputs": [], "outputs": [{ "id": "audio", "channels": [1] }] },
  "parameters": [],
  "capabilities": ["source"]
}
EOF
