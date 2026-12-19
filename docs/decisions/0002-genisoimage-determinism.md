# 0002: Reproducible disc images with genisoimage

- **Status:** accepted; since 2026-12-19 genisoimage is the comparison writer only
- **Date:** 2026-12-08
- **Affects:** `ld-udf`

`build` writes its images with `ld-udf`'s native writer (`NativeWriter`), which fixes
every byte itself. genisoimage is kept to compare the two
(`build --image-writer genisoimage`), and this decision is what makes its images
reproducible enough to compare.

## Context

A DVD-Video disc image is UDF 1.02 with an ISO 9660 bridge, with the `VIDEO_TS` files
contiguous and in a fixed order. Before the native writer existed, `ld-udf` wrote it
with the pinned `genisoimage` (cdrkit 1.1.11, Debian `9:1.1.11-4`) and
`-dvd-video -udf`, as `GenisoimageWriter` still does for comparison. Builds must be reproducible ([design.md ›
Determinism](../design.md#determinism)), so the question was which bytes of its output
depend on anything but the input files, and whether they can be fixed.

## Findings

Two images of the same input, written a few seconds apart with the input files' times
already normalised, were compared byte by byte, and the cdrkit source (with Debian's
patches) was read to explain every difference.

- **`SOURCE_DATE_EPOCH` is ignored.** The binary never reads it. Debian adds a
  `-creation-date EPOCH` option (an epoch of 0 means "now"), which sets the creation,
  modification and effective dates of the ISO 9660 primary volume descriptor and the
  date of entries genisoimage makes up itself.
- **File and directory times come from the input.** ISO 9660 directory records and UDF
  file entries take the modification time of each file and directory, so the input
  tree must carry fixed times. Dates are converted in local time, so `TZ=UTC` (which
  every tool runs with) keeps them in UTC.
- **UDF recording times stay at the time genisoimage started.** `-creation-date` does
  not reach the UDF side: the primary volume descriptor (in both the main and the
  reserve volume descriptor sequence), the logical volume integrity descriptor and the
  file set descriptor carry the start time, to the second.
- **The UDF volume set identifier is the start time and the processor time.** Its
  first 16 characters are `%08X%08X` of `time()` and `clock()`.
- **DVD-Video padding is uninitialised memory.** With `-dvd-video`, genisoimage pads
  each file to the size its IFO reserves for it, writing the padding from a stack
  buffer that is never cleared. dvdauthor reserves such space after `VIDEO_TS.IFO`
  when the video manager has no menu VOB (18 sectors for Myst Island, 20 for the
  synthetic test disc), so those sectors hold pointers and other stack contents that
  change with every run (address-space randomisation alone is enough).
- **Directories are placed in the order the file system lists them.** genisoimage
  sorts the files of a directory, but gives directories their extents (and UDF file
  entries) in the order `readdir` returns them, which differs between file systems:
  the same `VIDEO_TS` written in a work cache on a virtiofs mount and on an overlay
  file system put `AUDIO_TS` and `VIDEO_TS` in opposite order. Two writes on the same
  file system agree, so this only shows when comparing builds from different machines
  or directories.
- Nothing else differs. The version descriptor that genisoimage writes after the
  volume descriptors would hold the start time and the command line, but it is all
  zeros unless `ISODEBUG` is set, and tools run with an empty environment. The system
  identifier defaults to the build host's operating system name, and any identifier
  can be set by a `.genisoimagerc` in the working directory, the home directory or
  `/etc`; command-line options override both.

## Decision

`GenisoimageWriter`:

- copies `VIDEO_TS` into a directory of its own, makes an empty `AUDIO_TS` beside
  that directory, and sets the access and modification time of every file and
  directory to the epoch;
- gives genisoimage the directory holding only `VIDEO_TS` as the root and grafts
  `AUDIO_TS` on after it (`-graft-points disc AUDIO_TS/=AUDIO_TS`), so the root
  listing has a single entry and `VIDEO_TS` always comes before `AUDIO_TS`;
- runs genisoimage with `-creation-date EPOCH` (and `SOURCE_DATE_EPOCH`, as for every
  tool), and with every identifier of the primary volume descriptor given: volume,
  volume set and application `LINKING_DISC`; system, publisher, preparer, copyright,
  abstract and bibliographic empty;
- then rewrites the known fields, locating them through the image's own structures
  (anchor volume descriptor pointer, volume descriptor sequences, logical volume
  descriptor, ISO 9660 directory):
  - the four UDF recording times are set to the epoch, as genisoimage writes a time
    (UTC, no fractions of a second);
  - the 16 unique characters of the UDF volume set identifier are set to the epoch's
    low 32 bits and a zero processor time, in genisoimage's format, which is what it
    would write if started at the epoch;
  - the tags (checksum and CRC) of those descriptors are recomputed;
  - every sector from `VIDEO_TS.IFO` to the end of the last title set (as the IFOs
    give it) that no `VIDEO_TS` file fills is zeroed. If that range does not lie
    inside the UDF partition, or `VIDEO_TS.IFO` is not the first file, the image is
    rejected rather than patched.

The epoch must be between 1 (0 would mean "now") and 2155-12-31 23:59:59 UTC (the last
date an ISO 9660 directory record holds).

## Consequences

- The same `VIDEO_TS` and epoch give byte-identical images: the synthetic disc in
  `ld-udf/tests/genisoimage.rs` (two separate work caches; it fails without the
  rewrite), and Myst Island authored by dvdauthor for both standards (images of
  18,890,752 bytes for PAL and 17,094,656 bytes for NTSC, each written from two
  separate builds, one of them in a work cache on another file system). `isoinfo -d` and `udfinfo` read the images, and `VIDEO_TS.IFO`
  is the first file.
- The rewrite depends on genisoimage's layout and on the fields above being the only
  varying ones. A new genisoimage version must be checked again: the stage version
  covers changes to the rewrite, the tool version is part of the cache key, and the
  double-write test catches new differences.
- The native writer matches what the rewritten image already is: the same files at
  the same sectors relative to `VIDEO_TS.IFO`, and on the whole game the same bytes
  from `VIDEO_TS.IFO` to the end of the last title set. It starts `VIDEO_TS` two
  sectors earlier (one sector per path table rather than two) and leaves out
  genisoimage's 150-sector pad before the closing anchor. `ld-udf/tests/native.rs` and
  `linking-disc/tests/build.rs` write the synthetic discs with both writers and check
  that every file reads back the same and the layout agrees. The rewrite accepts the
  native image and changes nothing in it.
