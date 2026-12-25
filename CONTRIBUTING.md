# Contributing

## Crate layout

The code is a Cargo workspace with one crate per pipeline stage under `crates/`, plus
the `linking-disc` binary that ties them together. The planned crates and their
responsibilities are listed in [docs/design.md › Architecture](docs/design.md#architecture).

- A crate is created by the first change that puts code in it; there are no empty stubs.
- Stages talk to each other through library APIs, never through the CLI.
- Everything Myst-specific stays above `ld-ir`; everything DVD-specific stays below it.
- Shared settings (edition, licence, `rust-version`, lints, dependency versions) live in
  the root `Cargo.toml`. Member crates inherit them with `*.workspace = true` and
  `[lints] workspace = true`.
- `Cargo.lock` is tracked, because the workspace builds a binary and builds must be
  reproducible.

## Error policy

- Library crates define their own error types with `thiserror`.
- `anyhow` is used only in the `linking-disc` binary, to add context and report errors.
- `unsafe` code is forbidden workspace-wide.

## Determinism lints

The same inputs must always give a byte-identical output
([docs/design.md › Determinism](docs/design.md#determinism)). `clippy.toml` turns the
standard library APIs that most often break this into lint errors:

| Disallowed | Why | Use instead |
|---|---|---|
| `HashMap`, `HashSet` | Iteration order is unspecified and changes between runs. | `BTreeMap`, `BTreeSet`, or sort before iterating. |
| `SystemTime::now` | The wall clock is an ambient input. | A fixed epoch, or `SOURCE_DATE_EPOCH` read by the CLI and passed down. |
| `Instant::now` | Only meaningful for measuring durations. | Allowed for timing and logging, never for anything that reaches the output. |
| `fs::read_dir`, `Path::read_dir` | Directory order depends on the file system. | `ld_cache::fs::sorted_dir_entries`, which sorts by file name. |
| `env::var`, `var_os`, `vars`, `vars_os` | The environment is an ambient input. | Read the environment only in the `linking-disc` binary and pass values down explicitly. This includes `SOURCE_DATE_EPOCH`. |

### Escape hatch

When a disallowed item is genuinely needed, allow the lint on the smallest item or
statement that uses it, and give the reason why the use is deterministic:

```rust
#[allow(
    clippy::disallowed_types,
    reason = "used only for lookups; never iterated"
)]
let index: HashMap<u32, usize> = ...;
```

Typical valid reasons: a hash map that is only used for lookups and never iterated, an
`Instant` used only to log how long a step took, a directory listing that is sorted
straight away, and environment reads in the CLI. Never allow these lints for a whole
crate or module.

## Machine-readable output and the work cache

All machine-readable output (manifests, reports, inventories) is JSON written with
`ld_cache::Json`: object keys in sorted order, no floating-point numbers, and a
trailing newline. Don't hand-format JSON or add another serialiser for output.

A stage that writes to `work/` goes through `ld_cache::Cache`, which takes the work root
from the caller; library code never looks for it. A run is described by a `StageRun`:
stage name, stage version, input hashes, settings that affect the output and external
tool versions. Bump the stage version by hand whenever the stage's output changes for the
same inputs, or stale cache entries will be reused. Per-file details beyond the SHA-256
and size (such as where a file came from) are added with `Pending::describe_file`.

A stage that runs an external tool gets it from the CLI as an `ld_cache::ExternalTool`,
already found and checked against `tool-versions.tsv`, adds it to its run with
`StageRun::external_tool` (which records the actual version and any mismatch),
and runs it only through `ExternalTool::command`, which clears the environment. See
[docs/tooling.md › External tool versions](docs/tooling.md#external-tool-versions).

The CLI uses `work/` in the current directory and writes nothing outside it. Later
stages read the files of the `extract` stage, not the source image: the Mohawk archives
and QuickTime movies, at their image paths in lower case, with each original path
recorded as `original_path` in the manifest.

`linking-disc inventory` runs `extract`, then writes `inventory.json` to the `files/`
directory of its own `inventory` stage entry: every file on the disc and whether
`extract` uses it, each archive's resource types (count, names, sizes and the first bytes
of the resources as hex), `ffprobe`'s description of each movie, and byte totals per age.
It prints a summary, or the JSON with `--json`. It holds no resource contents, but it is
derived from the disc, so it stays in `work/` and is never committed.

## Game data

No copyrighted game data, or anything derived from it, is ever committed: not the
source ISO, extracted files, decoded images, audio, video, intermediate files or output
ISOs. They live in the git-ignored `source/`, `work/` and `out/` directories.

To look at decoded images, `linking-disc debug dump-images --stack <archive>` (a hidden
command; the archive's file name without `.dat`, such as `myst`) writes every `PICT` and
`WDIB` of that archive as a PNG to `work/debug/images/<archive>/`. Likewise
`linking-disc debug nav-graph --stack <archive> [--start <card>]` writes the archive's
navigation graph ([docs/navigation.md](docs/navigation.md)) to
`work/debug/nav-graph/<archive>.json` and `<archive>.dot`; render the latter with
Graphviz (`dot -Tsvg`). `linking-disc debug lower --stack <archive> [--start <card>]`
lowers the archive to the IR ([docs/lowering.md](docs/lowering.md)) and writes the disc
to `work/debug/lower/<archive>.ir.json` and the lowering report to
`<archive>.report.json`. `linking-disc debug variables --stack <archive>` writes every
read and write of a game variable ([docs/variables.md](docs/variables.md)) to
`work/debug/variables/<archive>.json`, and `linking-disc debug handlers --stack
<archive>` every call of an age handler ([docs/handlers.md](docs/handlers.md)) to
`work/debug/handlers/<archive>.json`.

Tests that need the real ISO are marked `#[ignore]` with a reason and are run
explicitly. CI and all other tests use synthetic fixtures only.

Synthetic fixtures are built in code by `ld-testkit` (for example `IsoBuilder`, which
writes an ISO 9660 image with a Joliet tree and optional CD-ROM XA fields, and
`MohawkBuilder`, which writes a Mohawk archive laid out like those on the disc, and the
image resource writers in `ld_testkit::picture`, such as `jpeg_pict` and `lz_bmp`). It is
test-only: add it under `[dev-dependencies]`, never `[dependencies]`.

`scripts/check-no-game-data.sh` checks every tracked file and fails if one has a
game-data extension (those in the game-data block of `.gitignore`), starts with a known
container signature (Mohawk, ISO 9660, QuickTime, MPEG program stream), or is larger than
1 MiB without being on the allowlist in the script. CI runs it on every push and pull
request; run it locally before committing new files.

## Checks

These must pass before a change is merged:

```sh
cargo fmt --all --check
cargo clippy --all-targets -- -D warnings
cargo test
scripts/check-no-game-data.sh
```

CI (`.github/workflows/ci.yml`) runs the same checks with the toolchain from
`rust-toolchain.toml`: clippy and the tests on x86-64 Linux, x86-64 Windows and macOS on
Apple silicon. On Windows and macOS it also installs ffmpeg with the system's package
manager and runs `scripts/build-synthetic.sh`, which builds the synthetic test disc with
the tools found on `PATH` and given with `--tool`. That ffmpeg is not the pinned version,
so hashes are only checked on Linux, by the double build.
