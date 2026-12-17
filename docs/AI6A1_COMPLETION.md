# AI6a.1 — Independent Authoring Trial Preparation

Status: **Complete**. At the time AI6a.1 closed, AI6a and AI6 were in progress,
and AI6a.2/AI6a.3 had not started. That is a historical milestone snapshot;
the current AI6a status is recorded in [`AI6A_COMPLETION.md`](AI6A_COMPLETION.md).
No independent authoring trial, acceptance trial, production change, or
musical-quality assessment was performed in AI6a.1.

## Start state and baseline

- Repository: `https://github.com/ohac/functone`
- Requested baseline: `6ef46105d3daad9a639501dba9edf40aba30c644`
- Start branch: `main`; HEAD and local `origin/main` matched the baseline.
- Start staged, unstaged, and untracked files: none.
- Fetch and push remotes: `git@github.com:ohac/functone.git` (SSH).
- Baseline status was clean. No newer commit or implementation difference
  needed reconciliation.

The repository has milestone tags through `m4.6` plus `m0-complete`, but no
SemVer release tag was present in the local tag list. Cargo package version is
0.1.0. The flake defines a `functone` package for x86_64/aarch64 Linux and
x86_64/aarch64 Darwin, and the checked-in CI builds/tests source on Ubuntu; no
GitHub Release workflow or downloadable release artifact was found in the
checked-in workflow files. This was a local repository inspection, not an
external release-page or platform support verification. A source build and
Nix package are available, but the public authoring guides start from an
installed `functone` command and do not present one concise installation path
at the start.

## Existing surface reviewed

Reviewed README, ROADMAP, AI Quickstart/Workflow/song-repository example,
EARLY_CLI, PROJECT_FORMAT, REPRODUCIBILITY, AI5f, relevant AI0–AI5 completion
records, AI4c Stem and Analysis Manifest records, the AI5f canonical hashes,
Cargo/lock and Nix files, CLI source/help, and CI workflow.

The existing path is offline CLI Discovery (`capabilities`, `examples`,
`operations`, `presets`, `schema`, `limits`), strict validation and Preflight,
Project inspection/references/timeline/edit, Full/Exact/Preview rendering,
single Node Taps, multi-output Stems and WAV/internal-domain analysis. Project
Format v1 design text is broader than the implemented Early CLI subset;
`validate` and the CLI's Discovery are authoritative for supported input.
Projects and generated WAV/Stem artifacts are separate files; explicit new
output paths and Manifest hashes are available. Stem Taps are not Solo or Mix
Contribution outputs. Reproduction claims remain scoped to Exact/Pure/Impure
and documented build/runtime conditions.

## Documentation and implementation discrepancies to carry into trials

These were recorded, not fixed, to keep the AI6a baseline unchanged:

1. Several status passages in `docs/EARLY_CLI.md` still say AI5 or AI5–AI6
   remain planned/future, although AI5f completed AI5 for the bounded Early
   CLI scope. The ROADMAP and AI5f record are current; trial operators should
   treat stale progress wording as a documentation inconsistency, not as a
   missing CLI feature.
2. README contains the workspace build/development instructions and later
   `nix run` examples, but its opening AI authoring links assume an already
   installed CLI. The concise Quickstart likewise starts with `functone ...`
   commands. Trial outcomes should distinguish user inability to find the
   install path from a renderer defect.
3. A Nix package output and Cargo source build exist; inspected CI only runs
   the source checks and no checked-in release workflow publishes binaries.
   Do not describe a hosted installer or downloadable binary as available
   without independently verifying it at trial time.
4. `docs/PROJECT_FORMAT.md` includes broader M5.1 design decisions and future
   items; it is not a promise that every described field is accepted by the
   Early CLI. Discovery and `validate` must be used to classify such cases.

The Engine Repository (`functone`) and a song Project Repository have distinct
roles. The song-repository AGENTS example instructs users to treat the CLI as
an authoring interface and keep project assets/artifacts in the song repo; it
is not automatically injected into a fresh Profile A session.

## AI6a protocol prepared

The operator kit is stored outside the public Engine Repository at
`../functone-ai6-trial-kit/`. It contains private operator guidance, sealed
first-task prompts, revision prompt, plan, and clearly marked blank/example
forms. It contains no actual trial results. Initial prompts contain only the
user-specified creative request and repository URL, without technical
instructions or scoring targets. Operators must not provide the kit or its
evaluation materials to a first-task authoring AI.

The protocol distinguishes I0/I1 non-independent work from formal I2/I3
sessions and Unverified independence. Profile A (repository URL and task,
uninstalled CLI) is prioritized; Profile B uses an installed CLI in a fresh
session; Profile C is reserved for later comparison. The initial minimum is
two independent Profile A trials plus one revision of a successful work.
Additional trials are optional. A Profile A setup failure may continue only
as a separately labeled assisted trial. Small samples are descriptive and
will not support statistical generalization.

Task Completion, Usability, Technical Quality, and Musical Quality are
separate review axes. Usability timing separates CLI/build/download, active
work, and human wait where observable. Musical review is human/qualified
audio-AI listening or explicitly unlistened; numerical Analysis is not a
musical pass/fail score. Trial instructions prohibit collecting private
chain-of-thought and require redacting credentials and unnecessary personal
data.

## Verification

AI6a.1 is a documentation and operator-kit preparation milestone; no Rust,
CLI, Project Format, dependency, lockfile, CI, DSP or Runtime code changed. The
AI5f canonical render harness was rerun using the baseline Release binary
(`0b8e5cb8d67ef96aa5582b0fd1d8ade1874fcbb4be91dae8dbf742dabb0d35dd`). This
was a temporary regression check only; it did not create trial-song artifacts
or start an authoring trial. All four canonical WAV hashes and all five
Frequency of Blue Stem hashes matched `benchmarks/ai5f/canonical_hashes.json`.
The WAVs and result JSON were written under `/tmp` and are not repository
artifacts.

Checks completed:

- Trial Kit JSON files and every JSONL row parsed successfully; required kit
  files were present, and the two supplied author prompts were checked against
  the user-provided wording. No trial-result template contains measured data.
- Documentation links in this record and the updated roadmap resolve within
  the repository. Current command names and authoring commands were checked
  against the existing CLI implementation and Quickstart.
- `nix develop -c cargo fmt --all -- --check` — passed.
- `nix develop -c cargo test --workspace --locked` — passed.
- `nix develop -c cargo clippy --workspace --all-targets --locked -- -D warnings`
  — passed.
- `nix develop -c cargo build --release -p functone-cli --locked` — passed.
- CI-equivalent `wasm32-unknown-unknown` check and Release build — passed.
- WASI Release and debug `wasm-smoke` builds and Wasmtime executions — passed.
- `nix build .#functone --no-link` — passed.
- `nix flake check` — passed; Nix reported one runnable flake check, while
  checks for three non-native systems were omitted.
- `git diff --check` — passed before staging.

Canonical WAV and Stem verification (temporary outputs):

| Artifact | SHA-256 | Result |
|---|---|---|
| Jazz 32 bars | `4f84198c26700403da0e654e787327372d0ff4968e82f800ed06a25fe0b47fb3` | Match |
| Afterglow | `dfc3a6a3c0a58f2548eca11e4f2f06e4fcb2c1f3e47249a07fe5c061d01ca600` | Match |
| Frequency of Blue | `e03cbc1d07f950cc5c2b0051e5c99770db058135f0d3cae2dda4b817c92ff7d6` | Match |
| Frequency of Blue Preview 8s:12s | `9e1de783217769b12605f5aa9a3d613cba058924912ea28452e23d9753c65d59` | Match |
| piano Stem | `69c89833c3efb01e6f7dda311233b21fbbab8098c5249634d19b073441c4ffc3` | Match |
| bass Stem | `5772550fb2aab41566981e6c3d0ef3f64c9e9283df892a600bb56e2e3ec51938` | Match |
| drums Stem | `ff5b8cdc223f9ee95b4f162a8b2898775962205b8c6c92b14398d4397a88c8b3` | Match |
| balance Stem | `a0e5ab2cc37622250e486e2838bc3f2f4b4246f8ff62f544219ee50ff6dd1ddb` | Match |
| room Stem | `e03cbc1d07f950cc5c2b0051e5c99770db058135f0d3cae2dda4b817c92ff7d6` | Match |

These checks confirm the unchanged baseline renderer. They are not evidence
that an independent AI can install, use, or author with Functone. The detailed
trial kit is deliberately not tracked or published by this Engine Repository.

AI5d Persistent Render Cache remains Deferred. H.3g.8b.2 Step 3 remains Not
started, F-H3G8A-01 remains Open, and H.3g, H.3, and M5.1 remain incomplete or
deferred.

## Entry criteria for AI6a.2

Start each authoring attempt from an empty directory and a fresh session. Give
the AI one selected initial prompt only; do not pass the operator guide,
questionnaire, scorecard, technical checklist, expected solution, or prior
outputs. Record model/tool/session isolation evidence and interventions.
Keep the author's submitted files immutable; do technical reproduction in a
separate copy/directory. Ask the questionnaire only after completion or
stopping. Record a failed first-install attempt as Blocked unless assistance
is intentionally provided, in which case label the continuation assisted.

See [ROADMAP.md](ROADMAP.md) for AI6a.2–AI6f scopes and dependencies.
