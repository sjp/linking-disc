# Changelog

Each release of `linking-disc`, newest first. Versions follow the rules in
[docs/release.md › Versioning](docs/release.md#versioning): a release that changes any
recorded hash is a minor release before 1.0 and a major one after. A release's hashes
are the rows of `expected-hashes.tsv` at its tag; the images' SHA-256 are repeated here
to compare a build with (`sha256sum out/linking-disc-<standard>.iso`).

## Unreleased

- Releases carry the program ready-built for Linux (x86-64 and arm64), macOS (Apple
  silicon) and Windows (x86-64), with a `SHA256SUMS` to check them with. They are not
  signed, and need ffmpeg installed
  ([user-guide.md › Download the program](docs/user-guide.md#download-the-program)). The
  recorded hashes are still promised only for a build in the devcontainer.
- Fixes for Windows and macOS, where CI now runs the tests and builds the synthetic disc
  too: on Windows, `ffmpeg.exe` is found on `PATH`, tools see `SystemRoot`, and the work
  cache can be written.
- A tool missing from `PATH` gives an error that says how to give its path with `--tool`.
- A build no longer fails with ffmpeg 9.1, which ends the silence of the menus with a
  second AC-3 frame.

## 0.1.1 (2026-12-23)

Corrects the hashes of 0.1.0. The hashes 0.1.0 recorded for the real game are of a build
made before its JPEG decoder, `zune-jpeg`, was updated from 0.5.15 to 0.5.17, so
`linking-disc verify` fails on 0.1.0 and its image does not match its notes. What is
built has not changed since 0.1.0: a disc built with it is the same as this release's,
and need not be built again.

The new decoder rounds colours slightly differently. In a sample of the game's pictures,
95 % of the colour values are the same and nearly all the others differ by 1 or 2 in 255.
The menus, buttons and puzzles are the same as in the build whose hashes 0.1.0 recorded.

### Hashes

| Standard | Image SHA-256 |
|---|---|
| PAL | `3e92a4092f6c25fb76c6167e2cfaef4a28152d22830a5e0c7b9bf0007748be5d` |
| NTSC | `1139544d91cc9002babde0ee3204dbe452af61a476e5219b7a53a5375cc9a92c` |

Built and checked on aarch64. The real game is still to be checked on x86-64
([authoring.md › Rows still to record](docs/authoring.md#rows-still-to-record)); CI
checks the synthetic test disc there.

### Known limitations

Those of [0.1.0](CHANGELOG.md#010-2026-12-22). The VLC run of the player test plan was made on the
build with the earlier decoder, not on this image.

## 0.1.0 (2026-12-22)

The first release: the whole of Myst Masterpiece Edition (Windows), built from the
user's own disc image into a DVD-Video image that can be played through to every
ending with a DVD remote. It is a 0.x release because the real game's hashes are not
yet checked on x86-64.

### What it does

- **Reads the game**: an ISO 9660 reader and a Mohawk archive parser, with
  `linking-disc inventory` listing every file and resource of the disc image and
  `linking-disc extract` copying it into the work cache. The input is identified by
  its SHA-256; an unknown image is refused unless `--allow-unknown-input` is given.
- **Builds the whole game** with `linking-disc build`, in PAL (the default) or NTSC
  (`--standard`): every age, as a DVD made of menus, each view of the game a menu and
  each hotspot a button reached with the arrow keys.
- **State and puzzles**: the game's variables held in the DVD's registers,
  each card drawn in the state it is in, every puzzle redesigned for the remote with
  its logic and answer kept, save codes from the pause menu, the pages screen, and
  every ending, the bad ones included. The build checks the program by playing every
  reachable state in its own DVD player, `ld-vm`.
- **Movies and sound**: the game's movies as clips composited over the card
  they play on, linking and fly-bys, sounds on clicks and music cues. The
  game's background sound is left out: a menu cannot carry a sound on into the next,
  so it would start again from its beginning at every step
  ([lowering.md › Background sound](docs/lowering.md#background-sound)). The disc is
  about 1.6 GB, a third of a single-layer DVD.
- **Native backends**: the IFOs, menu VOBs, subpictures and the UDF 1.02 +
  ISO 9660 image are written in Rust, so a build runs no external program but ffmpeg
  and ffprobe. dvdauthor, spumux and genisoimage are kept, behind `--backend dvdauthor`
  and `--image-writer genisoimage`, only to compare against.
- **Reproducible builds**: the same input and the same version give
  the same image, byte for byte. `linking-disc verify` builds again from an empty cache
  and names the first stage whose hash differs from `expected-hashes.tsv`.
  `scripts/double-build.sh` builds the synthetic test disc three ways, varying the
  checkout, directory, environment, clock and cache, and CI runs it on x86-64 and
  arm64 ([authoring.md › Verification](docs/authoring.md#verification)). The hashes
  are the same on every CPU architecture: the MPEG-2 encoder runs with
  `-dct int -idct simple` and movie decoding and sound with `-cpuflags 0`, so none of
  ffmpeg's SIMD code that differs between x86-64 and arm64 is used. The real
  backend parity tests play the whole game's stills-only disc, from both backends, in
  libdvdnav in both standards
  ([authoring.md › Backend parity](docs/authoring.md#backend-parity)).
- **A [user guide](docs/user-guide.md)**: making an image of the CD, building, checking
  the build, playing and burning the disc.

### Hashes

| Standard | Image SHA-256 |
|---|---|
| PAL | `495570987c6e8d178ad7ae29ff63bdf02eadf423e814da2c25e3a69cc1cfcb34` |
| NTSC | `7a73d8ecb39b2309005662f60c38268a71382706bd5286bbb62449d0b2ae77ba` |

The same on every architecture. Built and checked on aarch64; the synthetic test disc
also builds to its rows on x86-64 under emulation, and CI checks it on x86-64. The
real game is still to be checked on x86-64
([authoring.md › Rows still to record](docs/authoring.md#rows-still-to-record)).

### Known limitations

- Played in VLC 3 on macOS, the reference player, following
  [players.md](docs/players.md)'s test plan: every step passes. Hardware DVD players
  are untested.
- Views are silent but for music cues, movies and clicks: the game's background
  sound is not on the disc; a few movies, sounds and pieces of music are not either
  ([lowering.md › One-shot clips](docs/lowering.md#one-shot-clips),
  [› Click sounds](docs/lowering.md#click-sounds) and
  [› Music cues](docs/lowering.md#music-cues)).
- What differs from the PC game:
  [user-guide.md › What differs from the PC game](docs/user-guide.md#what-differs-from-the-pc-game).
- The image has not been mounted by an operating system or burnt to a disc
  ([players.md › Results](docs/players.md#results)).
