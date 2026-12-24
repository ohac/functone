#!/bin/sh
set -eu

repo_root=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
bundle_dir="$repo_root/plugins/parameter-sine/bundle"
target_dir=${CARGO_TARGET_DIR:-/tmp/functone-mp13c-plugin-target}
mkdir -p "$bundle_dir"
RUSTFLAGS="${RUSTFLAGS:-} -C link-arg=--export-memory" CARGO_TARGET_DIR="$target_dir" \
  cargo build --manifest-path "$repo_root/plugins/parameter-sine/Cargo.toml" \
    --target wasm32-unknown-unknown --release
cp "$target_dir/wasm32-unknown-unknown/release/functone_parameter_sine_plugin.wasm" \
  "$bundle_dir/parameter-sine.wasm"
hash=$(sha256sum "$bundle_dir/parameter-sine.wasm" | cut -d ' ' -f 1)
cat > "$bundle_dir/plugin.json" <<EOF
{
  "manifest_version": 1,
  "plugin_id": "org.functone.parameter-sine",
  "plugin_version": "1.0.0",
  "abi_version": 1,
  "module": "parameter-sine.wasm",
  "sha256": "$hash",
  "kind": "source",
  "reproducibility": "pure",
  "audio": { "inputs": [], "outputs": [{ "id": "audio", "channels": [1] }] },
  "parameters": [
    { "id": "partial_count", "value_type": "i64", "required": true, "minimum": 1, "maximum": 2 },
    { "id": "brightness", "value_type": "f64", "required": false, "minimum": 0.0, "maximum": 1.0, "default": 0.5 },
    { "id": "include_second", "value_type": "bool", "required": false, "default": true },
    { "id": "style", "value_type": "string", "required": false, "max_length": 16, "default": "bright" }
  ],
  "capabilities": ["source", "harmonic_synthesis"]
}
EOF
