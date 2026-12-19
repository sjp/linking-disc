# Phase 5: native backends

Phase 5 replaces the last external tool in authoring and imaging. Authoring has been
native since Phase 3: `ld-dvd` writes the IFOs, the menu VOBs and their subpictures
itself, and dvdauthor and spumux are kept only to compare against. What was left was
the disc image, which `ld-udf` wrote with genisoimage and then rewrote to make
reproducible. This phase adds a UDF 1.02 + ISO 9660 writer in Rust and makes it the
build's. This report records what is native now, what the build still runs and why,
how the new writer is checked, what the change does to the image's size, the build
time and determinism, what turned up along the way, and what is left open.

Only numbers and descriptions are recorded here. No dumps or images derived from the
game are included.

## What was tested

| | PAL | NTSC |
|---|---|---|
| Commands | `linking-disc build --standard pal` from the work cache, and `linking-disc verify` from an empty one, both with no genisoimage on `PATH` | the same with `ntsc` |
| Commits | the runs below were made at `3843fc4`–`35a8346`; the images in `out/` are from `0.1.0+gd04adea72448` | same |
| Input | `myst-me-win-1999`, verified | same |
| Tools | the pinned ffmpeg and ffprobe 7.1.5, nothing else | same |
| Backend and writer | native authoring (`Limits::NATIVE`), native image writer (stage `udf-image` v1) | same |
| Machine | aarch64, 8 CPUs, 11 GB of memory | same |
| Disc | 1,434 scenes, 147 variables, 15,182 menus in 23 titlesets, as in Phase 4 | same |
| Image | 2,556,256,256 bytes (1,248,172 sectors), 54.4 % of a DVD-5 | 2,530,455,552 bytes (1,235,574 sectors), 53.8 % |
| Image SHA-256 | `fff9766c…5be43` | `5cd56aa0…207d1f` |
| Hashes | every stage as recorded in `expected-hashes.tsv` | same |

**Why runs at `3843fc4` stand for HEAD.** `3843fc4` is the commit that switched `build`
to the native writer. The commits after it (`88c8f94`, `d04adea`, `35a8346`) change only
docs (`docs/authoring.md`, `docs/design.md`, `docs/tooling.md`, decision 0002), a comment
in `.devcontainer/post-create.sh`, and rows of `expected-hashes.tsv`.
`git diff 3843fc4..HEAD --stat` touches no source file, so the build produces the same
output at HEAD. The rows recorded in `35a8346` are the ones the fresh `verify` printed.
The long runs (the fresh `verify`, the real walkthrough, real parity) were therefore not
repeated at HEAD. These checks were repeated at HEAD:

- both images in `out/` hash to the recorded values (`sha256sum`);
- `cargo test --workspace` passes;
- `scripts/double-build.sh` (the synthetic disc built twice per standard in separate
  work caches, then `verify` against the aarch64 rows) passes.

## What is native now

| Step | Phase 4 | Phase 5 |
|---|---|---|
| Reading the source ISO and the Mohawk archives, decoding pictures | Rust | Rust |
| Movie decode, MPEG-2 and AC-3 encode | ffmpeg (and ffprobe, which times the movies) | the same |
| Subpictures (button highlights) | Rust, since Phase 3 | Rust |
| Menu VOBs (MPEG-PS mux, NAV packs) | Rust, since Phase 3 | Rust |
| IFOs, BUPs, navigation commands | Rust, since Phase 3 | Rust |
| UDF 1.02 + ISO 9660 image | genisoimage, its output rewritten in Rust | **Rust** (`ld_udf::NativeWriter`) |

The default `build` and `verify` now run no external tool but ffmpeg and ffprobe.
`linking-disc tools`, the tool checks and the manifest name genisoimage only when it is
chosen. The cached builds' manifests list `tools: ffmpeg` alone. `build` was run with
a `PATH` holding only ffmpeg and ffprobe (whole game, both standards), and
`linking-disc/tests/build.rs` builds the synthetic disc with only ffmpeg on `PATH`.

**Why ffmpeg stays.** The game's movies use codecs of the 1990s that in practice only
libavcodec decodes, and Rust has no usable MPEG-2 video or AC-3 encoder
([tooling.md](../tooling.md)). These encoders are the only part of the pipeline not
written in Rust. They are pinned, run with an empty environment, and keyed in the cache
by their version line.

**What the other tools remain for.**

- **dvdauthor and spumux** build the comparison disc for the backend parity tests
  (`linking-disc/tests/parity.rs`, synthetic and real), with
  `build --backend dvdauthor`. That backend still builds only the stills-only disc.
- **genisoimage** writes the comparison image (`build --image-writer genisoimage`) and
  is looked up and version-checked only then. Decision 0002 now covers only this
  writer: its rewrite still makes genisoimage's output reproducible, and it accepts the
  native image without changing anything.
- **lsdvd, isoinfo, udfinfo, 7z, xorriso and libdvdnav/libdvdread** are used in tests
  to read the images back. None of them runs in a build.

**The registers.** Phase 5's goal also asked for the registers dvdauthor reserved for
itself to be available to the game. They already were by Phase 3: the native backend
keeps none. The PAL build's register map has 4 registers for the program (scene,
scratch, save code and the rest of the save code) and 12 for game state, which hold 160
of their 192 bits. `g13` is full of game state, and `g14` and `g15` are free. dvdauthor,
when it is the comparison backend, runs with all 16 registers (`allgprm`) and uses only
`g15`, for buttons of more than one instruction.

## The image writer

`ld-udf`'s `NativeWriter` implements the same `ImageWriter` trait as
`GenisoimageWriter` and is its own cache stage, `udf-image`, version 1. The stage is
keyed on every `VIDEO_TS` file's digest and the epoch. The image has:

- an ISO 9660 primary volume descriptor, the UDF recognition sequence, main and reserve
  volume descriptor sequences, a closed logical volume integrity descriptor, and an
  anchor at sector 256 and at the last sector;
- one UDF partition from sector 257 to the end of the last title set, holding the file
  set, the file entries and identifiers of the root, `VIDEO_TS` and `AUDIO_TS` (empty),
  the ISO 9660 path tables and directories, and the files;
- each file recorded once, as one extent that both file systems point to (one short
  allocation descriptor, one ISO 9660 extent). There is no Joliet, no Rock Ridge and no
  free space;
- every date at the build's epoch (946684800, 2000-01-01 UTC) and every identifier
  fixed (`LINKING_DISC`, implementation `*LINKING_DISC`).

The `VIDEO_TS` layout is read from the IFOs. The video manager's IFO, menu VOB and BUP
come first, then each title set's IFO, menu VOB, title VOBs and BUP, each at the sector
its IFOs record relative to `VIDEO_TS.IFO`. Space an IFO reserves but no file fills is
written as zeros. The writer refuses any of these:

- a file that is not a DVD-Video file;
- a file that does not fit where the IFOs place it;
- a file larger than one extent holds (`MAX_FILE_SIZE`, 1 GiB − 1 byte; DVD-Video splits
  VOBs before 1 GiB, and the largest file on the real disc is titleset 10's menu VOB at
  190.4 MB);
- an epoch an ISO 9660 date cannot hold.

### How it is checked

| Check | Where | Result |
|---|---|---|
| Descriptor tags, CRCs and checksums, dates, identifiers, padding, allocation descriptors, path tables in both byte orders, the integrity descriptor's counts, against values from the standards and worked out by hand (18 unit tests) | `ld-udf/src/udf.rs`, `iso9660.rs` | pass |
| `isoinfo -d/-l`, `udfinfo`, `7z l/x` (`-tiso` and `-tudf`) and `xorriso -find` read the synthetic image | `ld-udf/tests/native.rs` | pass |
| Every file reads back equal to its input through ISO 9660 (`ld-source`'s reader, 7z) and through UDF (a small reader in the test that checks every tag, and 7z) | same | pass |
| Every file starts where the IFOs say, read from the IFO fields | same, and `layout.rs` | pass |
| Two writes from separate directories (files created in opposite orders, separate caches) are byte-identical | same | pass |
| A manager menu VOB, title VOBs in several parts, and enough title sets that a directory takes several sectors | same | pass |
| genisoimage's rewrite, which checks the `VIDEO_TS` layout, accepts the native image and changes nothing | `ld-udf/src/image.rs` | pass |
| Both writers give the same files at the same sectors relative to `VIDEO_TS.IFO` (synthetic, and the synthetic disc built by `build` both ways) | `ld-udf/tests/native.rs`, `linking-disc/tests/build.rs` | pass |
| lsdvd reads a natively authored disc's native image exactly as it reads its `VIDEO_TS` directory, with no complaints from libdvdread | `ld-dvd/tests/author.rs` | pass |
| libdvdnav replays every key of the parity tests on native images of both backends' discs: the synthetic disc, the whole game in PAL, and Channelwood in both standards | `linking-disc/tests/parity.rs` | pass (4,060 s real, 176 s synthetic in debug) |
| The full-game walkthrough, both standards | `ld-vm/tests/real_walkthrough.rs` | pass (106.5 s) |
| `debug sound-trial` writes the trial images natively, and lsdvd reads them | by hand | pass |

**On the real disc.** The native image was compared with the genisoimage image of the
same `VIDEO_TS` (from the cache, both standards). All 94 files are at the same offsets
from `VIDEO_TS.IFO`, with the same bytes. On the whole game, every sector from
`VIDEO_TS.IFO` to the end of the last title set is identical. `lsdvd -x` prints the same
for both, apart from one field that lsdvd fills from uninitialised memory (below). The
images differ only in the file system around the files:

- the native image starts `VIDEO_TS.IFO` at sector 368, genisoimage at 370 (one sector
  per path table, not two);
- the native image has no 150-sector pad before the closing anchor;
- the identifiers differ (implementation `*LINKING_DISC`; the UDF volume set identifier
  ends in `LINKING_DISC` and has no timestamp prefix).

## Sizes

The image is 311,296 bytes (152 sectors) smaller than in Phase 4 in each standard. That
is the 2 path-table sectors and the 150-sector pad. Everything else in it is unchanged:

| | PAL | NTSC |
|---|---:|---:|
| Phase 4 (genisoimage) | 2,556,567,552 | 2,530,766,848 |
| Phase 5 (native) | 2,556,256,256 | 2,530,455,552 |
| Of a DVD-5 (4,700,372,992 bytes) | 54.4 % | 53.8 % |
| Left on a DVD-5 | 2.14 GB | 2.17 GB |

In the size report, only *other* (IFOs, BUPs and file system) changes, from 15.2 MB to
14.9 MB. Stills (575.1 MB PAL), clips (1,128.3 MB) and sound (838.0 MB) are as in
Phase 4, and so is the per-age table there.

## Build times

Release builds on the machine above, natively. *Cold* is a fresh `verify`, which builds
each standard in an empty work cache. *Cached* is `build` from a work cache that held
every stage up to authoring, so the image was written anew.

| | PAL cold | PAL cached | NTSC cold | NTSC cached |
|---|---:|---:|---:|---:|
| Phase 4 (genisoimage) | 1,651 s | 1,251 s | 1,637 s | 1,257 s |
| Phase 5 (native) | 1,602 s | 1,260 s | 1,553 s | 1,260 s |

`verify` took 3,163 s for both standards (52 min 43 s), against 3,298 s in Phase 4.
Per-stage times were not recorded this time. The cache entries' file times show the
native write taking about 4 s per standard, including hashing the image (Phase 4's
genisoimage stage: 9 s cold, about 1.5 s cached). Compiling and checking, about 20
minutes per standard, is still nearly all of a build. The few tens of seconds between
the two phases are within what that stage varies by from run to run, so this report
does not claim the native writer makes builds faster by any measurable amount, only that
it does not make them slower.

## Determinism

- **Native images depend on nothing but the files and the epoch.** Every date is the
  epoch, and every identifier is fixed. The layout comes from the IFOs, not from the
  order the file system lists the directory in. Nothing is taken from the host, the
  time or the environment. None of genisoimage's sources of variation (decision 0002)
  can arise: no start time, no processor time, no uninitialised padding, no `readdir`
  order. The writer needs no rewrite after it.
- **Tested.** Two writes of the synthetic disc from separate directories are
  byte-identical. `scripts/double-build.sh` builds the synthetic disc twice per standard
  in separate work caches, with identical images, manifests and key-sequence files, and
  `verify` matches the rows. A fresh `verify` of the whole game gives every stage's
  recorded hash in both standards on aarch64. The images in `out/`, from a cached build,
  hash the same:

| | PAL | NTSC |
|---|---|---|
| Image SHA-256 | `fff9766c6a18209d8da2977c866b403c4ca6448d621f203cff6d40e3fcf5be43` | `5cd56aa06a73d43f75303b4a76033bd5cedeb112abd6c0e57fc6afb127207d1f` |

- **Recorded hashes.** The image stage's rows are now `udf-image`, not `genisoimage`.
  Myst's aarch64 rows and the synthetic disc's aarch64 rows were recorded again. The
  synthetic disc's x86-64 rows, which CI checks, were dropped so that CI's `verify`
  prints them to be recorded. Until they are, CI's double-build job fails at `verify`
  (it fails on a missing row by design). Myst's x86-64 rows have never been recorded.

## Found along the way

1. **dvdauthor records a manager menu VOB it does not write.** In a video manager
   without menus, dvdauthor's `VIDEO_TS.IFO` still records the start of a
   `VIDEO_TS.VOB` (the 18 sectors after the IFO for Myst Island, 20 for the synthetic
   disc) and writes no file. The native writer first refused such a `VIDEO_TS`, which
   the dvdauthor backend and the state test hit. Now it writes that space as zeros, as
   genisoimage pads it. This is the same space that genisoimage filled from
   uninitialised memory, which decision 0002 had to zero.
2. **The synthetic IFOs had no title set numbers.** The synthetic `VIDEO_TS` that
   `ld-testkit` writes left the title set field of its title search table at zero,
   which real IFOs always fill. A writer that reads the layout from the IFOs needs it,
   so the builder now records each title's title set.
3. **libdvdread rejects the synthetic IFOs.** They carry only the fields an image writer
   reads, so libdvdread (lsdvd) cannot parse them, and genisoimage's image of them fails
   in the same way. lsdvd is therefore checked on a natively authored disc instead
   (`ld-dvd/tests/author.rs`), where it reads the native image exactly as it reads the
   directory.
4. **lsdvd prints uninitialised memory as the audio language.** Comparing `lsdvd -x` on
   the two real images showed one difference, the audio language field. It changes from
   run to run on the same image: lsdvd prints it from memory it never sets. The
   comparison of the real images, made by hand, sets it aside.
5. **genisoimage spends 152 sectors that DVD-Video does not need**: a second sector for
   each path table and 150 sectors of padding before the closing anchor. Without them,
   every `VIDEO_TS` file still starts where its IFOs say, relative to `VIDEO_TS.IFO`.
   That relative position is all a player reads.

## Done when

The goal for this phase: *`build` uses only Rust for authoring and imaging, the GPRMs
dvdauthor reserved are available to the game, and the output is deterministic.*

- **`build` uses only Rust for authoring and imaging: met.** Authoring has been native
  since Phase 3, and the image is native now. The default build runs ffmpeg and ffprobe
  for media and nothing else, as shown by builds of the whole game and of the synthetic
  disc with no other tool on `PATH`, and by manifests that list only ffmpeg. dvdauthor,
  spumux and genisoimage remain, behind `--backend dvdauthor` and
  `--image-writer genisoimage`, for comparison only.
- **The GPRMs dvdauthor reserved are available to the game: met** (since Phase 3). The
  native backend reserves none. 12 of the 16 registers hold game state, including
  `g13`, and two are free.
- **The output is deterministic: met, on aarch64.** The native image has no source of
  variation by construction, and is tested for it. A fresh `verify` matches every
  recorded stage hash in both standards, and the synthetic double build is
  byte-identical. Not covered: x86-64, where the synthetic rows await a CI run and the
  real game's rows have never been recorded (as in Phases 3 and 4).

Verdict: the phase's "done when" is met. The x86-64 hashes, the untried hardware
players and the other gaps below are recorded as open.

## Left open

- **x86-64 hashes.** The synthetic disc's x86-64 rows must be recorded from CI's
  `verify` output. CI's double-build job fails until they are. Myst has aarch64 rows
  only.
- **No hardware player** has played a native image (or any built disc). No VLC playback
  by hand was made of the native image for this report either. Players were exercised
  through libdvdnav (parity), libdvdread (lsdvd) and the file-system tools.
- **No mount test.** The image was read by isoinfo, udfinfo, 7z, xorriso and libdvdread,
  but was not mounted through a kernel's UDF or ISO 9660 driver, and was not burnt to a
  disc.
- **One extent per file.** A `VIDEO_TS` file of 1 GiB or more is refused, not split into
  several extents. DVD-Video never needs that, but a general-purpose writer would.
- **ffmpeg remains**, for decoding the movies and encoding MPEG-2 and AC-3. There are no
  plans to replace it. A Rust I-frame encoder for stills is possible later.
- From Phase 4, unchanged: parity stays stills-only, and the whole game's parity test
  runs PAL only. `real_tree`'s alcove test runs out of memory on an 11 GB machine. The
  media gaps listed in the Phase 4 report remain.
