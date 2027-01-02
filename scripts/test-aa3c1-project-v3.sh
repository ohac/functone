#!/usr/bin/env bash
set -euo pipefail

repo_root=$(cd "$(dirname "$0")/.." && pwd)
cd "$repo_root"
bundle_backup=$(mktemp -d "${TMPDIR:-/tmp}/functone-aa3c1-bundles.XXXXXX")
cp -a "$repo_root/plugins/sine-instrument-v2/bundle" "$bundle_backup/sine-instrument-v2"
cp -a "$repo_root/plugins/parameter-sine-v2/bundle" "$bundle_backup/parameter-sine-v2"
restore_bundles() {
  cp -a "$bundle_backup/sine-instrument-v2/." "$repo_root/plugins/sine-instrument-v2/bundle/"
  cp -a "$bundle_backup/parameter-sine-v2/." "$repo_root/plugins/parameter-sine-v2/bundle/"
  rm -rf "$bundle_backup"
}
trap restore_bundles EXIT

run_and_check_hash() {
  local script=$1 expected=$2 output
  output=$(bash "$repo_root/scripts/$script")
  printf '%s\n' "$output"
  grep -Fq "$expected" <<<"$output" || {
    echo "$script did not report the pinned Project v3 WAV hash $expected" >&2
    exit 1
  }
}

# These integrations each create their own bounded temporary Bundle/Store.
run_and_check_hash test-aa2a-sine.sh \
  'AA2a render SHA-256: 83921e186692e554edbc7fb3338fd0672cec38057b586005a48e20caf5f94430'
run_and_check_hash test-aa2b-parameter-sine.sh \
  'AA2b render SHA-256: 194203cc8ac86fd2ac3291e08cdb976b7202a098069f36fadc2ee525198ac544'
bash "$repo_root/scripts/test-aa2c-packaging.sh"
bash "$repo_root/scripts/test-cy7c2b-smoke.sh"
python3 "$repo_root/scripts/test-cy7c4a.py"
bash "$repo_root/scripts/test-cy7c6b2-standalone.sh"

# C06/C07 also include Host-side data resolution, validation-without-DSP, and
# failure-atomic tests that are kept in the Project v3/Plugin Host suites.
cargo test --locked -p functone-cli --features plugin-wasmtime project_v3::tests::
cargo test --locked -p functone-plugin-host --features wasmtime
echo 'AA3c.1 Project v3 canonical suite passed (C01-C07).'
