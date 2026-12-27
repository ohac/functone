#!/bin/sh
set -eu

repo_root=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
target_dir=${CARGO_TARGET_DIR:-$repo_root/target/cy7c1-resonator}
cargo build --locked --manifest-path "$repo_root/plugins/cy7c1-resonator/Cargo.toml" \
  --target wasm32-unknown-unknown --release --target-dir "$target_dir"
printf '%s\n' "$target_dir/wasm32-unknown-unknown/release/functone_cy7c1_resonator.wasm"
