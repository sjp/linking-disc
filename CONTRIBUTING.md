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

## Game data

No copyrighted game data, or anything derived from it, is ever committed: not the
source ISO, extracted files, decoded images, audio, video, intermediate files or output
ISOs. They live in the git-ignored `source/`, `work/` and `out/` directories.

Tests that need the real ISO are marked `#[ignore]` with a reason and are run
explicitly. CI and all other tests use synthetic fixtures only.

## Checks

These must pass before a change is merged:

```sh
cargo fmt --all --check
cargo clippy --all-targets -- -D warnings
cargo test
```
