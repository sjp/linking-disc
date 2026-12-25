# Releases

A release is a tag, `vX.Y.Z`, on a commit of `main`, with its notes in
[CHANGELOG.md](../CHANGELOG.md). It carries the source and the
[ready-built program](#the-programs) for Linux, macOS and Windows and, by the project's
first rule, never anything made from the game. Users make the disc themselves, from
their own copy of the game, as the [user guide](user-guide.md) describes, and can check
that their image is the one the release recorded
([below](#checking-a-build-against-a-release)).

What a release promises is its hashes: for each known input and video standard, the
rows of `expected-hashes.tsv` at the tag, the same on every CPU architecture (`any`),
unless an architecture has rows of its own
([authoring.md › Verification](authoring.md#verification)). Built in the
devcontainer, the release gives exactly those bytes, stage by stage, up to the image.
Nothing is promised of what the ready-built programs give with another ffmpeg.

## Contents

- [The programs](#the-programs)
- [Versioning](#versioning)
- [The checklist](#the-checklist)
- [Checking a build against a release](#checking-a-build-against-a-release)

## The programs

Each release has these files, where `X.Y.Z` is its version:

| File | For |
|---|---|
| `linking-disc-X.Y.Z-x86_64-unknown-linux-gnu.tar.gz` | Linux on x86-64 |
| `linking-disc-X.Y.Z-aarch64-unknown-linux-gnu.tar.gz` | Linux on arm64 |
| `linking-disc-X.Y.Z-aarch64-apple-darwin.tar.gz` | macOS on Apple silicon |
| `linking-disc-X.Y.Z-x86_64-pc-windows-msvc.zip` | Windows on x86-64 |
| `SHA256SUMS` | The archives' SHA-256, for `sha256sum -c` |

`scripts/build-release.sh` builds and packs one of them, on a machine of its own kind.
Each archive holds one directory with:

- the program, `linking-disc`. It is not signed, and ffmpeg is not included: users
  install it themselves;
- `LICENSE`, the program's own licence, and `OFL.TXT`, the font's;
- `THIRD-PARTY-LICENCES.txt`, the licences of the crates linked into that program,
  written by `scripts/third-party-licences.sh`. It fails if a crate has no licence text,
  or only licences the script does not know: read the terms of a new licence before
  adding it there;
- `RUST-LIBRARY-LICENCES.html`, the notices of Rust's standard library, as they come with
  the toolchain.

The Linux programs are built on the oldest Ubuntu GitHub has runners for, 22.04, as a
program does not run with an older glibc than it was linked for. They need glibc 2.34,
and the build fails if they come to need a newer one than `MAX_GLIBC` in `release.yml`.
GitHub retires those runners in April 2027: when the workflow moves to a newer Ubuntu,
change `MAX_GLIBC`, this paragraph and the minimum in the
[user guide](user-guide.md#download-the-program) to what the build then prints. The
Windows program has the C runtime linked in, so it needs no Visual C++ runtime.

**To try the builds** without a release, start the *Release* workflow by hand on a branch
(*Actions › Release › Run workflow*). It builds all the files, named after the version in
`crates/linking-disc/Cargo.toml`, and keeps them as the run's artifact `release-files`.
Such a run never publishes, even on a version's tag.

## Versioning

The version is the `linking-disc` binary's, `version` in
`crates/linking-disc/Cargo.toml`, and follows [Semantic Versioning](https://semver.org/).
The library crates are not published (`publish = false`) and are not versioned on
their own; they stay at `0.1.0`.

The binary shows its **pipeline version**, the version and the commit it was built
from, with `--version`:

```console
$ target/release/linking-disc --version
linking-disc 0.1.0+g7ab88b7c00a8
```

The same string is recorded in every build manifest (`pipeline_version`). It is never
written into the image or into a cache key ([design.md ›
Determinism](design.md#determinism)), so changing the version does not change any
hash: a commit that bumps only the version gives the same image as the commit before.
The version is changed in the release commit itself, so between releases `--version`
shows the last release's number with a later commit.

What a change does to the hashes decides the bump. Users compare their image's hash
with the release's, so a change to any recorded hash is treated as breaking:

| Change | Before 1.0 | From 1.0 |
|---|---|---|
| Any row of `expected-hashes.tsv` changes, for any input, standard or architecture: a stage's output or cache key (a stage version, the pinned tools or Rust toolchain, a change to what is built) | minor (`0.1` → `0.2`) | major |
| A command or option is removed or renamed, or a default changes (standard, backend, image writer, paths) | minor | major |
| An input or an architecture that had rows is dropped | minor | major |
| A new command or option, with no recorded hash changed | patch | minor |
| Rows added for an input or architecture that had none, with none changed | patch | minor |
| Fixes, docs, tests or CI that change no recorded hash | patch | patch |
| Rows corrected to what the last release already builds, with no change to what is built | patch | patch |

Before 1.0 the minor number does the major's job, as Cargo reads `0.x` versions.
**1.0.0** is for when the disc passes the test plan in VLC, the reference player
([players.md](players.md)), and every known input's rows are confirmed on every
architecture in CI's matrix. Hardware DVD players are not required.

## The checklist

Walk it on the commit to be tagged. A run made at an earlier commit stands for it if
the commits between touch nothing it covers: check with
`git diff --stat <run>..<release>` that they change only docs, CI or tests the run did
not use. Some steps need CI or another machine; they are marked.

1. **Choose the version** by the [table above](#versioning), comparing
   `expected-hashes.tsv` and the commands with the last release
   (`git diff v<last>.. -- expected-hashes.tsv`). Set `version` in
   `crates/linking-disc/Cargo.toml`, and run `cargo build` to update `Cargo.lock`.
2. **The checks** of [CONTRIBUTING.md › Checks](../CONTRIBUTING.md#checks): `cargo fmt`,
   `cargo clippy`, `cargo test` and `scripts/check-no-game-data.sh`.
3. **CI passes** on the commit, every job, including the `double build, verify and
   backend parity` job of each architecture in the matrix. That job is the only check
   that the synthetic disc builds to the shared rows on x86-64 *(CI)*.
4. **The double build**, `scripts/double-build.sh`, in the devcontainer
   ([authoring.md › The synthetic test disc](authoring.md#the-synthetic-test-disc) and
   [› What the double build varies](authoring.md#what-the-double-build-varies)). CI runs
   it on each architecture; run it locally too if the change is about determinism.
5. **`--version`** of a release build shows the new version and the commit:
   `cargo build --release --locked`, then `target/release/linking-disc --version`.
6. **The real game, on each architecture** *(a machine of each architecture with the
   source disc; CI has no game data)*:
   - `linking-disc verify`, both standards, from an empty work cache, with every stage
     as recorded (the shared rows: a build on another architecture that differs from
     them is a determinism bug to understand before the release); best from a second
     checkout in another directory, as in
     [What the double build varies](authoring.md#what-the-double-build-varies) (about
     half an hour per standard);
   - after `linking-disc extract`, the ignored tests that need game data:
     `cargo test --release --workspace -- --ignored`. The real backend parity tests
     among them ([authoring.md › Backend parity](authoring.md#backend-parity)) take
     about 2 h 20 min at a peak of 5.8 GB; the rest, the scripted walkthrough to every
     ending (`ld-vm/tests/real_walkthrough.rs`) and the tests of each puzzle and
     stage, take about 25 minutes. On a machine with less than 16 GB of memory, run
     them with `--test-threads=2`, and leave out `real_tree`'s alcove test
     (`--skip the_alcove_needs_the_pilot`), which runs out of memory in 11 GB.
7. **Hash rows for every input.** `expected-hashes.tsv` has rows for every known
   input, in both standards, that hold on every architecture in CI's matrix (step 6
   checked them), and
   [authoring.md › Rows still to record](authoring.md#rows-still-to-record) is empty.
   How each is recorded:
   [› Recording an architecture's rows](authoring.md#recording-an-architectures-rows).
8. **Players.** Play the disc in VLC, the reference player, following the test plan
   in [players.md](players.md), and record in its results table and in the release's
   notes how it played *(a person)*. Hardware DVD players are optional: record any
   that were tried, and say in the notes that the others are untested.
9. **The user guide** is up to date with the release: the build times, the image sizes,
   the architectures the hashes were checked on and the image hashes it quotes
   ([user-guide.md › Check the build](user-guide.md#check-the-build-optional)).
10. **The changelog.** In `CHANGELOG.md`, move the notes under *Unreleased* into a
    section for the version, headed `## X.Y.Z (YYYY-MM-DD)` with the release date, with
    the images' SHA-256 and the architectures they were checked on, and leave
    *Unreleased* empty above it. `scripts/release-notes.sh X.Y.Z` prints the section as
    the GitHub release will show it.
11. **Try the programs' build** by starting the *Release* workflow by hand on `main`
    *(CI)*, if the workflow, its scripts, the dependencies or the toolchain changed since
    the last release ([above](#the-programs)).
12. **Commit** the version, `Cargo.lock` and changelog as `Release X.Y.Z`, **tag** it
    with an annotated tag, `git tag -a vX.Y.Z -m "X.Y.Z"`, and push the commit and the
    tag.
13. **The GitHub release** is published by `.github/workflows/release.yml` when the tag
    is pushed *(CI)*. It checks that the tag is on `main` and that the changelog has the
    version's dated section, builds [the programs](#the-programs), checks that each
    one's `--version` shows the tag's version and commit, waits for every CI job to pass
    on the tag, and then creates the release with that section as its notes and the
    archives and `SHA256SUMS` attached. If anything fails, there is no release; one left
    as a draft by a run that was cut off can be deleted. The workflow cannot check the
    steps that need the game or a person (6 to 9): pushing the tag says they are done.

## Checking a build against a release

1. **Check out the release's tag** in a clone of the repository, and build in the
   devcontainer, which pins the tools and the toolchain the hashes depend on
   ([user-guide.md › Set up the build environment](user-guide.md#set-up-the-build-environment)):

   ```sh
   git fetch --tags
   git switch --detach v0.1.0
   ```
2. **Check the binary's version.** After `cargo build --release --locked`:

   ```sh
   target/release/linking-disc --version
   git rev-parse --short=12 'v0.1.0^{commit}'
   ```

   The first prints `linking-disc 0.1.0+g` and the twelve hex digits the second prints.
   A binary built outside a git checkout (from a source archive) prints `+unknown` in
   place of the commit: it builds the same image, but its version cannot be checked.
   The build manifest (`out/linking-disc-<standard>.manifest.json`) records the same
   string as `pipeline_version`.
3. **Check the image**, either with `verify`, which builds the game again from an empty
   cache and compares every stage with the release's rows, or by comparing
   `sha256sum out/linking-disc-<standard>.iso` with the hash in the release's
   `CHANGELOG.md` section
   ([user-guide.md › Check the build](user-guide.md#check-the-build-optional)). The
   hashes are meant to be the same on every architecture; the section says which ones
   they were checked on. If your build differs, `verify` names the first stage that
   differs.
