# Changelog

Each release of `linking-disc`, newest first. Versions follow the rules in
[docs/release.md › Versioning](docs/release.md#versioning): a release that changes any
recorded hash is a minor release before 1.0 and a major one after. A release's hashes
are the rows of `expected-hashes.tsv` at its tag; the images' SHA-256 are repeated here
to compare a build with (`sha256sum out/linking-disc-<standard>.iso`).

## Unreleased

## 0.1.0 (not yet released)

The first release: the whole of Myst Masterpiece Edition (Windows), built from the
user's own disc image into a DVD-Video image that can be played through to every
ending with a DVD remote. It is a 0.x release because the disc has not yet been played
on a hardware DVD player, and the real game's hashes are not yet checked on x86-64.

### What it does

- **Reads the game** (Phase 1): an ISO 9660 reader and a Mohawk archive parser, with
  `linking-disc inventory` listing every file and resource of the disc image and
  `linking-disc extract` copying it into the work cache. The input is identified by
  its SHA-256; an unknown image is refused unless `--allow-unknown-input` is given.
- **Builds the whole game** with `linking-disc build`, in PAL (the default) or NTSC
  (`--standard`): every age, as a DVD made of menus, each view of the game a menu and
  each hotspot a button reached with the arrow keys. Phase 2 proved the layout and the
  size budget on Myst Island
  ([report](docs/reports/phase-2-prototype.md)).
- **State and puzzles** (Phase 3): the game's variables held in the DVD's registers,
  each card drawn in the state it is in, every puzzle redesigned for the remote with
  its logic and answer kept, save codes from the pause menu, the pages screen, and
  every ending, the bad ones included. The build checks the program by playing every
  reachable state in its own DVD player, `ld-vm`
  ([report](docs/reports/phase-3-state-and-puzzles.md)).
- **Movies and sound** (Phase 4): the game's movies as clips composited over the card
  they play on, linking and fly-bys, sounds on clicks, music cues, and background sound
  under every view. The disc is about 2.5 GB, a little over half a single-layer DVD
  ([report](docs/reports/phase-4-media.md)).
- **Native backends** (Phase 5): the IFOs, menu VOBs, subpictures and the UDF 1.02 +
  ISO 9660 image are written in Rust, so a build runs no external program but ffmpeg
  and ffprobe. dvdauthor, spumux and genisoimage are kept, behind `--backend dvdauthor`
  and `--image-writer genisoimage`, only to compare against
  ([report](docs/reports/phase-5-native-backends.md)).
- **Reproducible builds** (Phase 6, in part): the same input and the same version give
  the same image, byte for byte. `linking-disc verify` builds again from an empty cache
  and names the first stage whose hash differs from `expected-hashes.tsv`.
  `scripts/double-build.sh` builds the synthetic test disc three ways, varying the
  checkout, directory, environment, clock and cache, and CI runs it on x86-64 and
  arm64 ([authoring.md › Verification](docs/authoring.md#verification)). The hashes
  are the same on every CPU architecture: the MPEG-2 encoder runs with
  `-dct int -idct simple` and movie decoding and sound with `-cpuflags 0`, so none of
  ffmpeg's SIMD code that differs between x86-64 and arm64 is used. The real
  backend parity tests play the whole game's stills-only disc, from both backends, in
  libdvdnav in both standards.
- **A [user guide](docs/user-guide.md)**: making an image of the CD, building, checking
  the build, playing and burning the disc.

### Hashes

| Standard | Image SHA-256 |
|---|---|
| PAL | `4e2addcdcf1b513b54ce27899f02e9108be3508f26196adb8205f4ae622b2ee2` |
| NTSC | `7ccf33f2f90cc9f094fdbd895aa38313171d14a1b6f24909b58c2f0bb20c9b5d` |

The same on every architecture. Built and checked on aarch64; the synthetic test disc
also builds to its rows on x86-64 under emulation, and CI checks it on x86-64. The
real game is still to be checked on x86-64
([authoring.md › Rows still to record](docs/authoring.md#rows-still-to-record)).

### Known limitations

- Not yet played on a hardware DVD player, nor played through by hand in VLC.
- Each view plays 10 seconds of its background sound, then is silent; a few movies,
  sounds and pieces of music are not on the disc
  ([Phase 4 report › What does not play, and why](docs/reports/phase-4-media.md#what-does-not-play-and-why)).
- What differs from the PC game:
  [user-guide.md › What differs from the PC game](docs/user-guide.md#what-differs-from-the-pc-game).
- Everything else left open:
  [Phase 4 report › Left open](docs/reports/phase-4-media.md#left-open) and
  [Phase 5 report › Left open](docs/reports/phase-5-native-backends.md#left-open).
  Since those reports, the whole game's parity test has been run in NTSC too.
