# AI6c.1 Public Install Path Verification

## Reproduce the pinned source installs

Baseline source revision: `23fc53c2675af0931258616d1b1c5fa1ca492a35`.
Run from a temporary directory outside the checkout. NixOS uses the GitHub
Flake package; Cargo uses the pinned Nix development shell for Rust/Cargo but
fetches the package source from GitHub into a fresh Cargo home.

```sh
REV=23fc53c2675af0931258616d1b1c5fa1ca492a35
WORK="$(mktemp -d /tmp/functone-ai6c1.XXXXXX)"

# Public GitHub Flake build and command entry point:
nix run "github:ohac/functone/$REV" -- --version
nix build "github:ohac/functone/$REV#functone" --out-link "$WORK/nix-functone"
NIX_BIN="$WORK/nix-functone/bin/functone"

# Public Cargo Git source, with isolated Cargo cache and install root:
mkdir -p "$WORK/cargo-home"
nix develop /path/to/functone-checkout -c env CARGO_HOME="$WORK/cargo-home" \
  cargo install --git https://github.com/ohac/functone --rev "$REV" \
    functone-cli --locked --root "$WORK/cargo-install"
CARGO_BIN="$WORK/cargo-install/bin/functone"
```

For each binary, use a distinct empty Song Directory and run the same
commands:

```sh
"$BIN" capabilities --json > capabilities.json
"$BIN" examples list --json > examples.json
"$BIN" examples show arrangement > project.json
"$BIN" limits --profile standard --json > limits-standard.json
"$BIN" limits --profile large --json > limits-large.json
"$BIN" limits --profile native_authoring --json > limits-native-authoring.json
"$BIN" validate project.json --json > validate.json
"$BIN" render project.json --stats --json -o output.wav > render.json
"$BIN" info output.wav --stats --json > info.json
"$BIN" analyze output.wav --json > analyze.json
sha256sum project.json output.wav
```

Replace `$BIN` with one of the installed paths above. Compare render output
hash and WAV Info fields separately from the executable hash; JSON reports
include paths and elapsed time. The supplied `install_results.json` records
the measured baseline run. This host is NixOS, so it is not evidence for a
non-Nix Linux host.
