# Phase 6: hardening

Phase 6 is about confidence: that the disc builds to the same bytes anywhere, and that
it plays on real players. This report records what was checked for determinism, what
CI is set up to do, which players have played the disc, the release process, the
removal of the background sound, and the phase's "done when", point by point. It ends
with what still needs CI or another machine, and what a hardware player would add.

Only numbers and descriptions are recorded here. No dumps or images derived from the
game are included.

## What was tested

| | PAL | NTSC |
|---|---|---|
| Commit | the checks below were run at `b8025ca` (later commits change only docs); the images in `out/` are from `0.1.0+g2a75b4de11a9` | same |
| Input | `myst-me-win-1999`, verified | same |
| Tools | the pinned ffmpeg and ffprobe 7.1.5, nothing else in the build | same |
| Backend and writer | native authoring, native image writer (stage `udf-image` v1) | same |
| Machine | aarch64, 8 CPUs, 11 GB of memory | same |
| Disc | 15,182 menus in 22 titlesets | same |
| Image | 1,642,588,160 bytes, 34.9 % of a DVD-5 | 1,549,357,056 bytes, 33.0 % |
| Image SHA-256 | `495570987c6e8d178ad7ae29ff63bdf02eadf423e814da2c25e3a69cc1cfcb34` | `7a73d8ecb39b2309005662f60c38268a71382706bd5286bbb62449d0b2ae77ba` |
| Hashes | every stage as recorded in `expected-hashes.tsv` (`any` rows) | same |

**Why the images from `2a75b4d` stand for HEAD.** `2a75b4d` is the last commit that
changes code. The commits after it (`0a13a02`, `0f84f7a`, `b8025ca`) change only
`expected-hashes.tsv` (the rows the fresh `verify` of those images printed), the docs
and the changelog: `git diff --stat 2a75b4d..HEAD` touches no source file. So the real
game was not built again for this report. These checks were run at HEAD:

| Check | Result | Time |
|---|---|---:|
| `cargo fmt --all --check` | pass | 1 s |
| `cargo clippy --all-targets --locked -- -D warnings`, as CI runs it | pass | 5 s (incremental) |
| `cargo test --workspace --locked` | pass: 923 passed, 0 failed, 95 ignored (tests that need the game, or are run by hand) | 1,153 s |
| `scripts/check-no-game-data.sh` | pass, no game data in tracked files | 1 s |
| `scripts/double-build.sh` | pass: images, manifests, key-sequence files and register maps identical in all three builds in both standards, the clock moved with `faketime`; `verify` every stage as expected in both | 166 s |
| `sha256sum` of `out/linking-disc-pal.iso` and `out/linking-disc-ntsc.iso` | the recorded image hashes (above) | 3 s |
| The manifests in `out/` | `pipeline_version` `0.1.0+g2a75b4de11a9`; every stage's cache key and output hash equal to its row in `expected-hashes.tsv` (11 per standard) | |

The test run also compiled and ran one untracked scratch test file in the working
tree (its tests are ignored); it changes nothing the run checks. The whole-game runs (fresh `verify`, the real
walkthrough, real parity) are the ones made at `2a75b4d`, quoted below.

## Determinism

### What is covered

| Check | How | Where | Result |
|---|---|---|---|
| Two builds, one machine | `scripts/double-build.sh` builds the synthetic disc three times per standard: cold, warm (every stage a cache hit) and varied, and compares the images, manifests, key-sequence files and register maps byte for byte, then runs `verify` | [authoring.md › What the double build varies](../authoring.md#what-the-double-build-varies) | pass at HEAD (above) |
| What the varied build changes | the checkout (a second `git worktree` at another path, its own binary), the work cache's directory (under `/tmp`, another file system, named with a space and a non-ASCII letter), `TZ`, `LC_ALL`, umask 077, a fresh `HOME`, no `USER`, `--jobs 1`, NTSC before PAL, and the clock three years ahead with `faketime` | same | pass |
| The real game, varied | a release binary from a second checkout, `verify --standard pal --jobs 3` in an empty cache in another directory named with a space and a non-ASCII letter, with the varied build's `TZ`, `LC_ALL`, umask, `HOME`, `USER` and clock | same | every stage as recorded, the image's SHA-256 the recorded one, 27 min; PAL only, and before the cross-architecture change below, so against the rows of the time |
| The real game, fresh | `verify`, both standards, from an empty cache, after the background sound was removed | the background-sound change below | every stage as recorded, 56 min for both |
| Across architectures | the MPEG-2 encoder runs with `-dct int -idct simple`, and every command that decodes a movie or resamples and encodes sound with `-cpuflags 0`, so that none of ffmpeg's SIMD code that differs between x86-64 and arm64 runs | [tooling.md › External tool versions](../tooling.md#external-tool-versions) | one set of rows, `any`, for every architecture |
| x86-64, emulated | the pinned x86-64 ffmpeg (Debian 7.1.5-0+deb13u1, amd64) under qemu-user on this aarch64 machine | [authoring.md › Rows still to record](../authoring.md#rows-still-to-record) | the synthetic disc gives the same images as on aarch64, both standards; on the real game, the smallest movie of each video codec decodes to the same pictures and the smallest soundtrack of each audio codec encodes to the same AC-3 |

**The emulation is faithful.** Before the change, the emulated x86-64 ffmpeg, with its
default flags, reproduced the synthetic disc's x86-64 `stills`, `clips` and `author`
hashes that CI had recorded on a real x86-64 runner before the native image writer.
So the emulated runs above stand in for x86-64 fairly, though not for CI.

**Why the hashes differed, and the fix.** Left to itself ffmpeg picks code for the CPU:
the MPEG-2 encoder's forward DCT (SSE2 on x86-64, NEON on arm64, neither bit-exact with
the C code), the inverse DCT on arm64 (NEON; x86-64's simple IDCT is bit-exact with the
C one), and the resampler and the float AC-3 encoder's SIMD for sound. With
`-dct int -idct simple` every stage of the synthetic disc was the same on aarch64 and
emulated x86-64, in both standards. On test sources, PSNR and size moved by at most
±0.03 dB and ±0.7 %, and encoding took about 6 % longer (`-cpuflags 0` for video would
have cost about 46 %). Sound matched across architectures only with `-cpuflags 0`,
about 14 % slower. As it changes the encoder's output, the change was put to the user
before it was made; all of Myst's and the synthetic disc's rows were recorded
again (`06634dc`), and the per-architecture rows became `any` rows (`1cb3690`).

### The `any` rows

`expected-hashes.tsv` holds 44 rows, all `any`: 11 hashes (the cache keys and outputs of the 7 stages) for each of the two
inputs (`synthetic-test`, `myst-me-win-1999`) in each standard. `verify` takes an
architecture's own rows in place of the `any` rows if it has any; none has. What the
`any` rows rest on today:

| Input | aarch64 | x86-64 |
|---|---|---|
| `synthetic-test` | built and checked here, at HEAD | the same images under emulation; CI's x86-64 job is the real check, not yet run |
| `myst-me-win-1999` | built and checked here (`verify`, both standards) | samples of every codec the same under emulation; never built on x86-64 |

### Not covered

- Another machine. Every run above was on one aarch64 machine in one devcontainer.
  CI's two jobs are the first runs elsewhere, and they have not run yet (below).
- Another user ID, host name or work-cache file system type beyond the two above; a
  build interrupted and resumed; other tool or toolchain versions (pinned and
  refused); Nix (out of scope) ([authoring.md › What the double
  build varies](../authoring.md#what-the-double-build-varies)).
- The varied whole-game build in NTSC, and the varied whole-game build again since
  the cross-architecture change and the background sound's removal. The fresh
  `verify` of both standards since then varies only the cache.

## CI

`.github/workflows/ci.yml` has three jobs, on every push and pull request:

| Job | Runner | What it runs |
|---|---|---|
| `fmt, clippy, test` | `ubuntu-latest` (x86-64) | `cargo fmt --all --check`, `cargo clippy --all-targets --locked -- -D warnings`, `cargo test --locked` |
| `no game data` | `ubuntu-latest` | `scripts/check-no-game-data.sh` |
| `double build, verify and backend parity`, a matrix | `ubuntu-latest` (x86_64) and `ubuntu-24.04-arm` (aarch64), `fail-fast: false` | in the devcontainer: the synthetic backend parity test (`cargo test -p linking-disc --test parity`), then `scripts/double-build.sh`; then shows what `verify` printed in the log and the job summary, and keeps it as the artifact `verify-<arch>` |

The workflow was checked with actionlint 1.7.12 and shellcheck 0.12.0. The arm64 job's
command, run here by hand on aarch64 from an empty `target/`, took 9 minutes and
passed (three builds identical, every row matched). The devcontainer's base image is
pinned by the digest of a multi-arch index (amd64 and arm64).

**No CI run has happened yet.** `main` has not been pushed, so neither job of the
matrix has ever run in this form. The first run is the first build on a real x86-64
machine since the hashes became the same on every architecture: if the x86-64 job
fails at `verify`, the rows it prints name the first stage that differs, which is a
determinism bug to understand, not rows to add.

## Players

| Player | Disc | Result |
|---|---|---|
| VLC 3.0.x on macOS, by the user, 2026-12-21 | the PAL image `0.1.0+g2a75b4de11a9` (the disc without background sound), opened as a DVD with disc menus | all ten steps of [players.md](../players.md)'s test plan pass; the pause menu (the remote's Menu key) is *Playback › Root menu* |
| libdvdnav 6.1.1, libdvdread 6.1.3, by hand with the parity test's replay program | the PAL and NTSC images of `0.1.0+g423cbe007cc1`, `0.1.0+gd04adea72448` and `0.1.0+g2a75b4de11a9` | pass: first play to the dock, and the key sequences of steps 5 to 9 land where the plan says |
| libdvdnav, backend parity | the whole game built stills-only, natively and with dvdauthor | pass, 45,312 key sequences per image, in PAL (on the disc without background sound, 4,077 s) and in NTSC (before the cross-architecture change and the sound's removal) |
| libdvdnav, the synthetic disc with its movies | built natively in PAL | pass: every key lands where `ld-vm` waits to, looping motion menus taken as shown |
| A hardware DVD player (optional) | | not yet run |

**VLC is the reference player.** The user decided that the passing VLC run stands as
the project's player check: a release is checked by the test plan in VLC, and hardware
DVD players are optional extra coverage, required neither for this phase nor for 1.0.0.
[players.md](../players.md), [release.md](../release.md), the user guide, the README
and the changelog say so.

The test plan, the results table and the risks a hardware player may meet (15,182
menus in 22 titlesets, up to 1,023 in one; menu VOBs up to 158 MB; moves between
titlesets; 34 buttons on the keypad; 12 of 16 registers holding the game; the Menu and
Title keys; command chains at the 128-command limit; looping motion menus; one-frame
titles; an image no operating system has mounted) are in [players.md](../players.md).
The VLC run was on PAL only; nobody has played the NTSC image, burnt a disc or
mounted the image.

## The release process

[release.md](../release.md) sets the rules: a release is an annotated tag `vX.Y.Z` on
`main`, source only; the version is the `linking-disc` binary's, semver, with any
change to a recorded hash a minor bump before 1.0 and a major one after; `--version`
and every manifest's `pipeline_version` show the version and the commit; 1.0.0 waits
for the test plan passing in VLC and every input's rows confirmed on every
architecture in CI's matrix. It has
an eleven-step checklist and says how a user checks a build against a release.
[CHANGELOG.md](../../CHANGELOG.md) holds the first release's notes, **0.1.0 (not yet
released)**, with both images' SHA-256.

The checklist, walked at HEAD for this report:

| Step | At HEAD |
|---|---|
| 1. Choose the version | 0.1.0, the first release: nothing to compare with |
| 2. The checks | pass (above) |
| 3. CI passes *(CI)* | not run: nothing pushed |
| 4. The double build | pass (above) |
| 5. `--version` | the manifests record `0.1.0+g2a75b4de11a9`, the version and the commit, as `--version` prints them |
| 6. The real game on each architecture *(another machine)* | aarch64: fresh `verify` of both standards and the real-game tests at `2a75b4d`; x86-64: not run |
| 7. Hash rows for every input | `any` rows for both inputs and standards; [authoring.md › Rows still to record](../authoring.md#rows-still-to-record) still lists the x86-64 checks |
| 8. Players *(a person)* | VLC 3 on macOS, every step |
| 9. The user guide | sizes and hashes match the images in `out/` |
| 10. The changelog | 0.1.0's notes written, with both images' SHA-256; date and the architectures checked to fill in at the tag |
| 11. Commit and tag | not done: the user's |

**0.1.0 is not tagged**, and nothing is pushed: that is the user's to do, after CI.

## The background sound, removed

Phase 4 held each still look's background sound under its menu: 10 s of the sound,
played as the menu was shown. Playing the PAL image in VLC, the user found that on
Myst Island every step from one view to the next started the island's sound again from
its beginning. That is in the disc's structure, not the player: a DVD menu cannot carry
a sound on into the next menu, so each look started its own copy. On the whole game,
2,970 of the 4,172 still looks held one of 119 sounds, so it happened almost
everywhere. The user's call was that the disc is better with no background sound than
with one that restarts at every step.

The held sound was removed, not left unused: its lowering, its IR, validation and
muxer paths, the motion muxer's VOBUs of sound only, the looped sound parts of the
sound stage, and the `debug sound-trial` disc that only existed to try sound-only
VOBUs on players (`9d71be2`, `2d06107`, `2a75b4d`). Music cues (played once, on
arriving at one of the 60 cards that start music), clip, movie, linking, fly-by and
click sounds are kept. No stage version was bumped: no stage gives other bytes for
the same cache key. The synthetic disc, which held no sound, kept every hash; Myst's
rows were recorded again (`0a13a02`).

| | PAL | NTSC |
|---|---:|---:|
| Image before | 2,555,301,888 bytes (2.56 GB, 54.4 % of a DVD-5) | 2,530,781,184 bytes (2.53 GB, 53.8 %) |
| Image after | 1,642,588,160 bytes (1.64 GB, 34.9 %) | 1,549,357,056 bytes (1.55 GB, 33.0 %) |
| Titlesets | 23 → 22 | 23 → 22 |
| Largest menu VOB | 190.4 MB → 158.0 MB | 152.1 MB after |
| Build from an empty cache | 29 min 30 s | 27 min 11 s |

The menus are unchanged (15,182). After the change: `cargo test --workspace` passed at
each code commit (16–18 min each), `verify` from an empty cache matched every stage in
both standards (56 min), the double build passed, the libdvdnav replay of steps 5 to 9
landed on the same buttons on both new images, and the whole-game backend parity test
passed in PAL. The VLC run above was on the disc without background sound, and its
step 3 (walking: silent views, a music cue not started again by walking on under the
same music) passed. The NTSC whole-game parity test was not run again.

## Done when

The epic's goal: *a tagged release builds byte-identically in CI and locally, and is
verified on at least one hardware player.* With VLC made the reference player (above),
the player part is read as *verified in the reference player*.

- **A tagged release: not met.** The release process, the checklist and the 0.1.0
  notes are written, and the checklist was walked here, but 0.1.0 is not tagged. By
  the checklist it should not be until CI has passed on both architectures.
- **Builds byte-identically locally: met, on aarch64.** The varied double build of the
  synthetic disc passes at HEAD, a fresh `verify` of the whole game matched every
  recorded stage in both standards, and a varied build of the whole game matched in
  PAL (with the rows of the time).
- **Builds byte-identically in CI: not met.** CI is set up to check the shared rows on
  x86-64 and arm64, but has never run, as nothing is pushed. The x86-64 side is
  supported only by emulation so far. CI has no game data, so even a passing run
  checks the synthetic disc only; the real game on x86-64 needs a machine with the
  source disc.
- **Verified on a player: met, in VLC, the reference player.** VLC 3 on macOS passed
  every step of the test plan on the PAL image of the current disc, and libdvdnav
  plays the disc's program in the tests. No hardware DVD player has played the disc
  and no disc has been burnt; by the user's decision that is optional coverage, not
  part of this check.

Verdict: the epic is **not done**. The player part is met; what remains is the CI
part, a tagged release building byte-identically in CI and locally: a push, the first
CI run on both architectures, and the 0.1.0 tag. Everything that can be done on this
machine is done, but for the optional runs listed below.

## Left open

**Needs CI** (a push of `main`):

- The first CI run, both jobs of the matrix: the synthetic disc's `any` rows checked on
  a real x86-64 runner (`ubuntu-latest`) and on an arm64 runner other than this
  machine, and the other jobs (`fmt, clippy, test`; `no game data`) on x86-64.

**Needs another machine** (x86-64, with the source disc):

- `linking-disc verify`, both standards, from an empty cache, on a real x86-64 machine,
  against the `any` rows. Until then the real game's hashes rest on aarch64 builds
  and emulated samples. The release checklist (steps 6 and 7) asks for this before a
  tag, and 1.0.0 needs it; the 0.1.0 notes already say the real game is checked on
  aarch64 only, so tagging 0.1.0 before it means skipping those steps on purpose.
- The ignored real-game tests there too (release checklist step 6).

**Needs time on this machine** (not run for this report; not part of the epic's check):

- The whole-game backend parity test in NTSC on the disc as it is now (after the
  cross-architecture flags and the background sound's removal); it passed in NTSC
  before both, and in PAL after both. About 66 minutes per standard, peak about 5 GB.
- The varied whole-game build again, in both standards, at the current code.

**Optional, for a person with a hardware player** (not required for the epic or for
1.0.0):

- A hardware DVD player run of the test plan, on a burnt DVD±R, recorded in
  [players.md](../players.md)'s results table. Also untried: the NTSC image in any
  player (VLC included), mounting the image with an operating system's UDF or ISO 9660
  driver, and burning it.

**Needs the user:**

- Pushing `main`, then copying any rows CI prints (there should be none) and fixing
  what fails.
- Tagging 0.1.0 once CI passes, by [release.md › The
  checklist](../release.md#the-checklist): the release commit, the changelog's date and
  the architectures checked, an annotated tag, and the push.
