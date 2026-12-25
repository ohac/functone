#!/bin/sh
set -eu

repo_root=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
bundle_dir="$repo_root/plugins/ride-cymbal/bundle"
target_dir=${CARGO_TARGET_DIR:-/tmp/functone-mp14b-plugin-target}
mkdir -p "$bundle_dir"
RUSTFLAGS="${RUSTFLAGS:-} -C link-arg=--export-memory" CARGO_TARGET_DIR="$target_dir" \
  cargo build --manifest-path "$repo_root/plugins/ride-cymbal/Cargo.toml" \
    --target wasm32-unknown-unknown --release --offline --locked
cp "$target_dir/wasm32-unknown-unknown/release/functone_ride_cymbal_plugin.wasm" \
  "$bundle_dir/ride-cymbal.wasm"
hash=$(sha256sum "$bundle_dir/ride-cymbal.wasm" | cut -d ' ' -f 1)
cat > "$bundle_dir/plugin.json" <<MANIFEST
{
  "manifest_version": 1,
  "plugin_id": "org.functone.ride-cymbal",
  "plugin_version": "1.0.0",
  "abi_version": 1,
  "module": "ride-cymbal.wasm",
  "sha256": "$hash",
  "kind": "source",
  "reproducibility": "pure",
  "audio": { "inputs": [], "outputs": [{ "id": "audio", "channels": [1] }] },
  "parameters": [
    { "id": "brightness", "value_type": "f64", "required": false, "minimum": 0.0, "maximum": 1.0, "default": 0.65 },
    { "id": "decay_seconds", "value_type": "f64", "required": false, "minimum": 0.25, "maximum": 12.0, "default": 5.0 },
    { "id": "strike_position", "value_type": "f64", "required": false, "minimum": 0.05, "maximum": 0.95, "default": 0.28 },
    { "id": "bell_mix", "value_type": "f64", "required": false, "minimum": 0.0, "maximum": 1.0, "default": 0.25 },
    { "id": "mode_count", "value_type": "i64", "required": false, "minimum": 24, "maximum": 48, "default": 36 }
  ],
  "capabilities": ["source", "inharmonic_modes", "seeded_noise_bands"]
}
MANIFEST
python3 "$repo_root/benchmarks/mp14b/generate_project.py"
