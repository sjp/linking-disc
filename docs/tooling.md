# Tooling recommendations

Preference: Rust. External tools are used only where the Rust ecosystem is missing a
capability or is clearly inferior, and each external tool sits behind a crate boundary
so it can later be replaced.

## Summary

| Stage | Recommendation | Rust-native? | Rationale |
|---|---|---|---|
| Language / build | Rust (stable, pinned), Cargo workspace | ✅ | Preferred; strong for binary parsing and deterministic pipelines. |
| Read source ISO | **Write our own** ISO 9660 + Joliet reader (`ld-source`) | ✅ | `cdfs` needs libfuse3 to build and cannot open the source disc; `iso9660` has no Joliet. See [decision 0001](decisions/0001-iso-reader.md). |
| Mohawk archives | **Write our own** (`ld-mohawk`) | ✅ | No Rust crate exists; format is simple and well documented by ScummVM. Container layout: [formats/mohawk.md](formats/mohawk.md). |
| Image decode/scale | Own PICT, LZ and BMP decoders (`ld-mohawk`); `zune-jpeg` for the JPEGs, with its SIMD paths off; `image` for pixel buffers and PNG; `fast_image_resize` for scaling | ✅ | Fully deterministic, no need for ffmpeg here. The scalar JPEG code gives the same pixels on every CPU. |
| Colour conversion (RGB→YCbCr, BT.601) | Own code / `yuv` crate | ✅ | Must be exact and reproducible. |
| QuickTime movie decode | **ffmpeg** (CLI, pinned version) | ❌ | Legacy codecs (Cinepak/Sorenson etc.) only realistically supported by libavcodec. |
| MPEG-2 video encode | **ffmpeg** `mpeg2video` | ❌ | No usable Rust MPEG-2 encoder. A still-only I-frame encoder in Rust is possible later. |
| Audio encode | ffmpeg `ac3` (or LPCM written in Rust) | partial | LPCM is trivial in Rust but large; AC-3 needs ffmpeg. |
| Subpicture (button highlight) encode | **Write our own** | ✅ | 2-bit RLE format is small and well documented; avoids `spumux`. |
| DVD authoring (IFO/VOB/nav commands) | Phase 2: **dvdauthor**; Phase 3: native Rust writer, with dvdauthor kept for comparison | ❌ → ✅ | See below. |
| UDF/ISO image | **Write our own** UDF 1.02 + ISO 9660 writer (`ld-udf`), with `genisoimage -dvd-video -udf` (cdrkit) kept for comparison | ✅ | See below. |
| Parallelism | `rayon`, across stills: a pool of `--jobs` threads, each still encoded by its own ffmpeg process with one thread | ✅ | Each still is made on its own and ffmpeg's single thread fixes its bytes; the results are gathered in still order, so the thread count changes no output. |
| Testing | Own DVD VM (`ld-vm`); libdvdnav replaying `ld-vm`'s key sequences (backend parity test), and via VLC/mpv for spot checks | ✅ | Proves completability without hardware. |
| Reference implementation | ScummVM `engines/mohawk` (behavioural reference only) | — | GPL-3.0 and this project is MIT: consult for understanding, never copy or port code (see design.md › Licensing). |
| Environment | Devcontainer (Debian trixie) with pinned packages; optionally Nix later | — | Reproducible toolchain is a prerequisite for determinism. See *Development environment*. |

Calling ffmpeg as a **pinned CLI subprocess** is recommended over `ffmpeg-next`/FFI
bindings: simpler builds, the exact binary is easy to pin and record, and the
interface boundary (files in, files out) is trivially cacheable.

## DVD authoring: dvdauthor vs. native Rust

**dvdauthor** (GPL-2.0) takes an XML description (menus, buttons, pre/post commands in a
small C-like language using `g0`–`g15`) and emits a `VIDEO_TS` tree.

- ✅ Mature, fast route to a playable prototype.
- ⚠️ Reserves some GPRMs for its own menu bookkeeping, which hurts our register budget.
- ⚠️ Limited control over PGC layout and command generation; large menu counts
  (thousands of cards) are untested territory.
- ⚠️ Effectively unmaintained.

A **native Rust IFO/VOB writer** is a substantial but well-bounded project (VMG/VTS IFO
tables, PGC/cell tables, NAV packs, VOB multiplexing of pre-encoded elementary
streams). It gives full control over register usage and command packing, and
end-to-end determinism. Because of the IR boundary, we can start with dvdauthor and
replace it once the game translation is proven.

## Filesystem image: why not xorriso

DVD players expect UDF 1.02 with an ISO 9660 bridge and `VIDEO_TS` files laid out
contiguously in a specific order. **xorriso does not write UDF**, so it is not suitable.
`genisoimage` (cdrkit, packaged in Debian) supports `-dvd-video -udf`; it ignores
`SOURCE_DATE_EPOCH` and leaves a few bytes dependent on when it ran, which `ld-udf`
rewrites afterwards (see [decision 0002](decisions/0002-genisoimage-determinism.md)).
(cdrtools' `mkisofs` is not packaged in Debian.)

`build` writes the image with `ld-udf`'s own UDF 1.02 + ISO 9660 writer: two
directories, a few files, every date the epoch, every byte fixed by the files. It lays
`VIDEO_TS` out as genisoimage does, each file where the IFOs say, so the two images
hold the same files at the same sectors relative to `VIDEO_TS.IFO`; the native one
starts `VIDEO_TS` two sectors earlier (one sector per path table, not two) and has no
150-sector pad before the closing anchor. `build --image-writer genisoimage` writes it
with genisoimage instead, to compare the two; genisoimage is needed only then.

## Phasing

1. **Inventory:** ISO reader + Mohawk parser; dump a manifest of all resources.
2. **Walkthrough prototype:** one age (e.g. Myst Island) as a navigable stills-only DVD,
   via dvdauthor + genisoimage. Validates resolution, button layout and size budget.
3. **State & puzzles:** variable catalogue, GPRM allocation, `ld-vm` completability tests.
   The native DVD authoring (IFO writer, menu muxer, subpicture encoder) moves here, as
   the state variants need more menus than dvdauthor can address
   ([decision 0003](decisions/0003-reachable-variants.md)).
4. **Media:** movies, linking sequences, ambient audio.
5. **Native backends:** replace genisoimage, and whatever authoring is still done by
   dvdauthor, with Rust implementations. Done: `build` runs no tool but ffmpeg (and
   ffprobe for movies); dvdauthor, spumux and genisoimage are kept for comparison.
6. **Hardening:** double-build determinism checks, testing in VLC as the reference
   player (hardware players optional).

## Development environment

The devcontainer in `.devcontainer/` is the reference build environment.

| What | How it is pinned |
|---|---|
| Base image | `mcr.microsoft.com/devcontainers/base:trixie`, by digest |
| Devcontainer features (node, rust, claude-code) | `devcontainer-lock.json` |
| Rust | `rust-toolchain.toml` (the rust feature installs the same version) |
| ffmpeg, dvdauthor, genisoimage, faketime and inspection tools | `post-create.sh` installs them from a fixed `snapshot.debian.org` date; the versions the pipeline expects are in `tool-versions.tsv` |
| Locale / timezone | `LC_ALL=C.UTF-8`, `TZ=UTC` |

Upgrading any of these is a deliberate change: bump the pin, rebuild, and update the
expected output hashes.

### External tool versions

`tool-versions.tsv` lists the external tools the pipeline can run (`ffmpeg`, `ffprobe`,
and, for the comparison backends only, `dvdauthor`, `spumux` and `genisoimage`): for each, the Debian package and its exact
version, how to make the binary print its version, and the first line it prints. Before
a stage uses a tool, the pipeline runs that version query and compares the line with the
list. A mismatch is an error unless `--allow-tool-mismatch` is given; the stage then goes
ahead with a warning, and its manifest records the pinned version under
`tool_mismatches`. The version line the binary actually printed goes into the cache key
and the manifest's `tools`, so output from a different tool is never mistaken for a cache
hit.

`linking-disc tools` checks every pinned tool (or those named) and prints its version
and path. A binary other than the one on `PATH` can be chosen with `--tool NAME=PATH`.
Tools always run with an empty environment apart from `LC_ALL=C.UTF-8`, `TZ=UTC` and,
when the stage sets it, `SOURCE_DATE_EPOCH`.

To upgrade the tools, bump the snapshot date and the expected versions together:

1. Change `debian_snapshot` in `.devcontainer/post-create.sh` and rebuild the container.
2. At the end of its output, `post-create.sh` prints the installed versions in the
   format of `tool-versions.tsv` and diffs them with the file. Copy the printed lines
   into `tool-versions.tsv`.
3. Run `linking-disc tools` (or `cargo test -p ld-cache --test tools -- --ignored`) to
   check that all five tools validate.
4. Bump the stage version of any stage whose output changes, and record the expected
   hashes in `expected-hashes.tsv` again from the rows `linking-disc verify` prints
   ([authoring.md › Verification](authoring.md#verification)).

Put the source ISO in `source/` (git-ignored) inside the workspace.

**CPU architecture is not part of the environment.** ffmpeg picks code written for
the CPU at run time, and `bitexact` does not make all of it give the same bytes as its
C code: left to choose, the MPEG-2 encoder's forward DCT on both architectures and its
inverse DCT on arm64, and the resampler and AC-3 encoder, give different results on
x86-64 and arm64. So the pipeline names its choices: the MPEG-2 encoder runs with
`-dct int -idct simple` (ffmpeg's C integer forward DCT and simple inverse DCT, about
6 % slower, the same picture quality), and every command that decodes a movie or
resamples and encodes sound runs with `-cpuflags 0` (ffmpeg's plain C code throughout,
about 14 % slower for sound). The synthetic test disc then builds to the same bytes on
aarch64 and, under emulation (the pinned amd64 ffmpeg run with qemu-user), on x86-64,
in both standards, and expected hashes are recorded once for every architecture
(`any` in `expected-hashes.tsv`). CI's double build runs on both and checks those rows;
the real game has been built only on aarch64, so its rows are still to be confirmed on
x86-64
([authoring.md › Recording an architecture's rows](authoring.md#recording-an-architectures-rows)).
