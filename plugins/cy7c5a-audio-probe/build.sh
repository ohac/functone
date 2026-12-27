#!/bin/sh
set -eu

plugin_dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
repo_root=$(CDPATH= cd -- "$plugin_dir/../.." && pwd)
target_dir=${CY7C5A_TARGET_DIR:-$repo_root/target/cy7c5a-audio-probe}
bundle_dir="$plugin_dir/bundle"

cargo build --locked --manifest-path "$plugin_dir/Cargo.toml" \
  --target wasm32-unknown-unknown --release --target-dir "$target_dir"
module="$target_dir/wasm32-unknown-unknown/release/functone_cy7c5a_audio_probe.wasm"
mkdir -p "$bundle_dir"
cp "$module" "$bundle_dir/module.wasm"
chmod 644 "$bundle_dir/module.wasm"
module_hash=$(sha256sum "$bundle_dir/module.wasm" | cut -d' ' -f1)
python3 - "$plugin_dir/plugin.json.in" "$bundle_dir/plugin.json" "$module_hash" <<'PY'
import json
import pathlib
import sys

source, destination, module_hash = sys.argv[1:]
manifest = json.loads(pathlib.Path(source).read_text())
manifest["sha256"] = module_hash
pathlib.Path(destination).write_text(json.dumps(manifest, indent=2) + "\n")
PY
printf '%s\n' "$bundle_dir"
