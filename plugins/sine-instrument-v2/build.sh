#!/bin/sh
set -eu

repo_root=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
plugin_dir="$repo_root/plugins/sine-instrument-v2"
bundle_dir="$plugin_dir/bundle"
target_dir=${CARGO_TARGET_DIR:-/tmp/functone-aa2a-sine-target}

mkdir -p "$bundle_dir"
RUSTFLAGS="${RUSTFLAGS:-} -C link-arg=--export-memory" \
  CARGO_TARGET_DIR="$target_dir" \
  cargo build --locked --manifest-path "$plugin_dir/Cargo.toml" \
    --target wasm32-unknown-unknown --release
cp "$target_dir/wasm32-unknown-unknown/release/functone_sine_instrument_v2.wasm" \
  "$bundle_dir/sine-instrument-v2.wasm"
hash=$(sha256sum "$bundle_dir/sine-instrument-v2.wasm" | cut -d ' ' -f 1)
cat > "$bundle_dir/plugin.json" <<EOF
{
  "manifest_version": 3,
  "plugin_id": "org.functone.sine-instrument-v2",
  "plugin_version": "0.1.0",
  "abi_version": 2,
  "module": "sine-instrument-v2.wasm",
  "sha256": "$hash",
  "kind": "instrument",
  "events": ["note_on", "note_off", "reset"],
  "audio": {
    "inputs": [],
    "outputs": [{
      "id": "audio",
      "channel_count": 1,
      "channel_layout": "mono",
      "sample_format": "q4_28_planar_i32_le"
    }]
  },
  "parameters": [],
  "queries": [],
  "resources": {
    "guest_memory_bytes": 4194304,
    "max_block_frames": 4096,
    "max_events_per_block": 64,
    "max_assets_bytes": 0
  },
  "data_assets": []
}
EOF
printf 'Built %s\nSHA-256 %s\n' "$bundle_dir/sine-instrument-v2.wasm" "$hash"
