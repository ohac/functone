#!/bin/sh
set -eu

repo_root=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
plugin_dir="$repo_root/plugins/parameter-sine-v2"
bundle_dir="$plugin_dir/bundle"
target_dir=${CARGO_TARGET_DIR:-/tmp/functone-aa2b-parameter-sine-target}

mkdir -p "$bundle_dir"
RUSTFLAGS="${RUSTFLAGS:-} -C link-arg=--export-memory" \
  CARGO_TARGET_DIR="$target_dir" \
  cargo build --locked --manifest-path "$plugin_dir/Cargo.toml" \
    --target wasm32-unknown-unknown --release
cp "$target_dir/wasm32-unknown-unknown/release/functone_parameter_sine_v2.wasm" \
  "$bundle_dir/parameter-sine-v2.wasm"
hash=$(sha256sum "$bundle_dir/parameter-sine-v2.wasm" | cut -d ' ' -f 1)
cat > "$bundle_dir/plugin.json" <<EOF
{
  "manifest_version": 3,
  "plugin_id": "org.functone.parameter-sine-v2",
  "plugin_version": "0.1.0",
  "abi_version": 2,
  "module": "parameter-sine-v2.wasm",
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
  "parameters": [
    {"id":"partial_count","value_type":"i64","required":true,"minimum":1,"maximum":2},
    {"id":"brightness","value_type":"f64","required":false,"minimum":0.0,"maximum":1.0,"default":0.5},
    {"id":"include_second","value_type":"bool","required":false,"default":true},
    {"id":"style","value_type":"string","required":false,"max_length":16,"default":"bright","allowed_values":["bright","warm"]}
  ],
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
printf 'Built %s\nSHA-256 %s\n' "$bundle_dir/parameter-sine-v2.wasm" "$hash"
