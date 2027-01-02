#!/usr/bin/env bash
set -euo pipefail

repo_root=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d "${TMPDIR:-/tmp}/functone-aa2c.XXXXXX")
trap 'rm -rf "$work"' EXIT

binary=${FUNCTONE_BIN:-$repo_root/target/debug/functone}
registry=$(nix build "$repo_root#plugin-registry" --no-link --print-out-paths)
test -x "$binary"
test -f "$registry"

sine_bundle="$repo_root/plugins/sine-instrument-v2/bundle"
parameter_bundle="$repo_root/plugins/parameter-sine-v2/bundle"
sine_hash=$(sha256sum "$sine_bundle/sine-instrument-v2.wasm" | cut -d ' ' -f 1)
parameter_hash=$(sha256sum "$parameter_bundle/parameter-sine-v2.wasm" | cut -d ' ' -f 1)
sed "s/@MODULE_SHA256@/$sine_hash/g" \
  "$repo_root/examples/aa2a/sine-instrument-project-v3.json" > "$work/sine-project.json"
sed "s/@MODULE_SHA256@/$parameter_hash/g" \
  "$repo_root/examples/aa2b/parameter-sine-project-v3.json" > "$work/parameter-project.json"

export FUNCTONE_PLUGIN_REGISTRY="$registry"
export FUNCTONE_PLUGIN_DIR="$work/empty-store"
mkdir -p "$FUNCTONE_PLUGIN_DIR"

# Declarative discovery is read-only and exposes the v3 Parameter schema.
"$binary" plugin list --json > "$work/list.json"
"$binary" plugin verify org.functone.sine-instrument-v2 --json > "$work/sine-verify.json"
"$binary" plugin verify org.functone.parameter-sine-v2 --json > "$work/parameter-verify.json"
"$binary" plugin info org.functone.parameter-sine-v2 --version 0.1.0 --json \
  > "$work/parameter-info.json"
"$binary" plugin inspect "$parameter_bundle" --json > "$work/parameter-inspect.json"
python3 - "$work/list.json" "$work/parameter-info.json" "$work/parameter-inspect.json" <<'PY'
import json, sys
listed=json.load(open(sys.argv[1], encoding="utf-8"))
info=json.load(open(sys.argv[2], encoding="utf-8"))
inspect=json.load(open(sys.argv[3], encoding="utf-8"))
assert any(item.get("id") == "org.functone.sine-instrument-v2" for item in listed)
assert any(item.get("id") == "org.functone.parameter-sine-v2" for item in listed)
parameters={item["id"]: item for item in info["parameters"]}
assert parameters["style"]["allowed_values"] == ["bright", "warm"]
assert parameters["partial_count"]["required"] is True
assert inspect["manifest_version"] == 3 and inspect["abi_version"] == 2
PY

# Uninstalled Registry resolution and explicit Bundle selection both use the
# production Project v3 resolver. Their output must match exactly.
"$binary" project render "$work/sine-project.json" -o "$work/registered.wav" --format pcm24
"$binary" project render "$work/sine-project.json" \
  --plugin-bundle "org.functone.sine-instrument-v2=$sine_bundle" \
  -o "$work/explicit.wav" --format pcm24
cmp "$work/registered.wav" "$work/explicit.wav"
"$binary" project render "$work/parameter-project.json" \
  -o "$work/parameter-registered.wav" --format pcm24

# Installing a byte-identical Bundle is allowed and remains consistent with
# the declarative entry. Resolution still checks both identities.
"$binary" plugin install "$sine_bundle" > /dev/null
"$binary" plugin install "$parameter_bundle" > /dev/null
"$binary" project render "$work/sine-project.json" -o "$work/installed.wav" --format pcm24
cmp "$work/registered.wav" "$work/installed.wav"

# Same plugin ID/version with changed Manifest bytes must be rejected against
# the read-only declarative Registry rather than shadowing it.
mkdir "$work/conflicting-bundle"
cp "$parameter_bundle/parameter-sine-v2.wasm" "$work/conflicting-bundle/parameter-sine-v2.wasm"
python3 - "$parameter_bundle/plugin.json" "$work/conflicting-bundle/plugin.json" <<'PY'
import json, sys
manifest=json.load(open(sys.argv[1], encoding="utf-8"))
manifest["parameters"][1]["default"] = 0.625
json.dump(manifest, open(sys.argv[2], "w", encoding="utf-8"), separators=(",", ":"))
PY
if "$binary" plugin install "$work/conflicting-bundle" > "$work/conflict.out" 2> "$work/conflict.err"; then
  echo "conflicting local Bundle unexpectedly installed alongside Registry" >&2
  exit 1
fi
grep -q "Store conflict" "$work/conflict.err"

echo "AA2c packaging/registry integration passed"
