# Inventory of the source disc

What `linking-disc inventory` found on the one known input, *Myst Masterpiece Edition,
Windows* (`myst-me-win-1999`, volume `MYST_M_E`, 653,811,712 bytes). Only counts, sizes
and format facts are recorded here; nothing taken from the game itself. Regenerate the
raw data with `linking-disc inventory --source <iso>` (see CONTRIBUTING.md).

Byte counts are exact. "MB" is 10⁶ bytes.

## Files on the disc

| | Files | Bytes |
|---|---:|---:|
| Everything on the disc | 747 | 652,870,657 |
| Used by the pipeline (extracted) | 212 | 598,564,987 |
| of which Mohawk archives | 10 | 328,599,685 |
| of which QuickTime movies | 202 | 269,965,302 |

The 535 unused files are installers and runtime support: the Windows executables and
DLLs, a QuickTime installer cache, a DirectX redistributable, a registration program,
small `.dat` files that are not Mohawk archives (`lang.dat`, `os.dat`), per-language
font/data files under `DATA/`, a readme, and empty `Icon` files in each movie folder.
None of them is needed to reproduce the game.

## Per age

The age of a file is assigned by the inventory from its name: each age has one archive
and one or two movie folders under `QTW/`. D'ni is the `DUNNY` archive and folder. The
intro, credits, help and `system.dat` archives, the intro movie folder and the five
age fly-by movies at the top of `QTW/` are counted as *other*.

| Age | Archives | Archive bytes | Cards (`VIEW`) | Movies | Movie bytes | Movie seconds | Total bytes |
|---|---:|---:|---:|---:|---:|---:|---:|
| Myst Island | 1 | 74,070,233 | 309 | 56 | 147,371,350 | 2,232 | 221,441,583 |
| Selenitic | 1 | 69,538,999 | 222 | 40 | 44,631,250 | 630 | 114,170,249 |
| Channelwood | 1 | 63,780,140 | 382 | 56 | 13,333,904 | 291 | 77,114,044 |
| Stoneship | 1 | 69,459,412 | 177 | 17 | 3,638,331 | 59 | 73,097,743 |
| Mechanical | 1 | 33,073,173 | 205 | 13 | 2,943,000 | 71 | 36,016,173 |
| D'ni | 1 | 8,796,556 | 26 | 11 | 24,621,638 | 553 | 33,418,194 |
| Other | 4 | 9,881,172 | 10 | 9 | 33,425,829 | 221 | 43,307,001 |
| **Total** | 10 | 328,599,685 | 1,331 | 202 | 269,965,302 | 4,057 | 598,564,987 |

Card IDs are grouped by age: each age's cards use their own block of thousands.

## Resource types in the archives

All ten `.dat` files are Mohawk archives ([formats/mohawk.md](formats/mohawk.md)).
Twelve resource types occur. The game's own structures (`VIEW`, `RLST`, `HINT` and the
like) are little-endian, unlike the big-endian container; `PICT`s keep the big-endian
Mac layout.

| Type | Count | Bytes | Where | What it is | Page |
|---|---:|---:|---|---|---|
| `PICT` | 3,016 | 157,727,301 | ages, intro | Images, almost all 24-bit JPEG inside a Mac PICT; full-frame card images and smaller overlays | [images](formats/images.md) |
| `WDIB` | 163 | 3,432,765 | all but `system` | LZ-compressed Windows BMPs: cursors, small images, a few full frames | [images](formats/images.md) |
| `VIEW` | 1,331 | 38,052 | all but `system` | One per card: images, sound and the card's other resources | [cards](formats/cards.md) |
| `RLST` | 1,331 | 142,060 | all but `system` | One per card: the card's hotspots | [hotspots](formats/hotspots.md) |
| `HINT` | 1,181 | 17,644 | most cards | Cursor per hotspot | [hotspots](formats/hotspots.md) |
| `INIT` | 166 | 2,414 | some cards | Actions run when a card is entered (*guess*) | [scripts](formats/scripts.md) |
| `EXIT` | 36 | 602 | some cards | Actions run when a card is left (*guess*) | [scripts](formats/scripts.md) |
| `CLRC` | 73 | 292 | all but `help`, `system` | Two 16-bit values per cursor image: its hot point (*guess*) | [hotspots](formats/hotspots.md) |
| `MJMP` | 451 | 902 | Myst, Channelwood, Mechanical | One little-endian 16-bit word each: the ID of an `MSND` of the same archive, which every one names | — |
| `MSND` | 472 | 167,031,398 | all but `help`, `system` | RIFF WAVE sounds, all named | — |
| `HELP` | 825 | 71,638 | `help` only | Help pages, mostly ASCII text (*guess*) | — |
| `RSFL` | 1 | 2 | `system` only | Two zero bytes | — |

Per archive:

| Archive | Age | Resources | Bytes | `PICT` | `WDIB` | `VIEW` = `RLST` | `HINT` | `INIT` | `EXIT` | `MSND` | `MJMP` |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `myst.dat` | Myst Island | 2,364 | 74,070,233 | 1,094 | 34 | 309 | 242 | 50 | 26 | 117 | 167 |
| `channel.dat` | Channelwood | 2,393 | 63,780,140 | 914 | 23 | 382 | 371 | 38 | 1 | 41 | 230 |
| `selen.dat` | Selenitic | 1,087 | 69,538,999 | 267 | 16 | 222 | 215 | 3 | — | 131 | — |
| `stone.dat` | Stoneship | 1,093 | 69,459,412 | 358 | 20 | 177 | 155 | 61 | 3 | 130 | — |
| `mechan.dat` | Mechanical | 1,051 | 33,073,173 | 336 | 14 | 205 | 172 | 9 | 3 | 42 | 54 |
| `dunny.dat` | D'ni | 130 | 8,796,556 | 35 | 9 | 26 | 20 | 2 | 1 | 5 | — |
| `intro.dat` | other | 42 | 3,161,356 | 12 | 8 | 4 | 1 | 2 | 2 | 4 | — |
| `credits.dat` | other | 14 | 4,870,667 | — | 8 | 1 | — | 1 | — | 2 | — |
| `help.dat` | other | 871 | 1,849,077 | — | 31 | 5 | 5 | — | — | — | — |
| `system.dat` | other | 1 | 72 | — | — | — | — | — | — | — | — |

`CLRC` count per archive: 16 in Myst Island, 11 or 12 in the other ages, 6 in D'ni, 5 in
intro, 1 in credits. `HELP` is only in `help.dat` and `RSFL` only in `system.dat`.

Observations that hold on every archive:

- `RLST` and `VIEW` have exactly the same set of IDs, and every `HINT`, `INIT` and
  `EXIT` ID is also a `VIEW` ID. These are per-card resources keyed by card ID.
- Only `MSND` resources are named, and all of them are.

### Images

| Kind | Count | Notes |
|---|---:|---|
| `PICT` holding a JPEG, 544×333 or 544×332 | 1,635 | Full-frame card images (1,614 at 544×333, 21 at 544×332) |
| `PICT` holding a JPEG, other sizes | 1,358 | Overlays for state changes and animations; sizes vary. Includes one 545×334 card image |
| `PICT` with uncompressed pixels | 20 | Mac pixel maps, no JPEG: 19 direct-colour (6 of them full frame at their native resolution) and 1 indexed |
| `PICT` that is really a compressed BMP | 3 | Stoneship; 8-bit 544×333 |
| `WDIB`, 8-bit | 95 | Cursors (mostly 16×16), small images, 7 full-frame credit screens |
| `WDIB`, 24-bit | 67 | Cursors, small images, 6 full frames (5 in help) |
| `WDIB` that is really a JPEG `PICT` | 1 | Myst Island |

The card size is **544×333** (a few 544×332). The six ages hold 1,631 full-frame
`PICT` images for 1,321 cards: some cards have several images chosen by game state.

### Sounds

All 472 `MSND` resources are RIFF WAVE files, 16-bit PCM, mono, 22,050 Hz: 167 MB, or
about 63 minutes of audio in total.

## Movies

202 QuickTime movies, 4,057 seconds (68 minutes) in total. 116 have only a video
stream; 86 also have audio. Every movie has exactly one video stream.

Video codec × frame rate ("variable" means ffprobe reports no constant rate); sizes are
the smallest and largest frame by area:

| Codec | 10 fps | 12 fps | 15 fps | 24 fps | 30 fps | variable | Total | Sizes |
|---|---:|---:|---:|---:|---:|---:|---:|---|
| Cinepak (`cinepak`) | 7 | 43 | 10 | — | — | 97 | 157 | 16×20 to 276×168 |
| Apple Video (`rpza`) | 3 | 13 | 1 | — | — | 1 | 18 | 44×8 to 116×239 |
| QuickTime Animation (`qtrle`) | 1 | 8 | 4 | — | — | 1 | 14 | 34×18 to 126×86 |
| Sorenson Video 1 (`svq1`) | — | — | 4 | 2 | 1 | 2 | 9 | 92×116 to 544×332 |
| Apple Graphics (`smc`) | — | 4 | — | — | — | — | 4 | 56×16 to 88×28 |
| **Total** | 11 | 68 | 19 | 2 | 1 | 101 | 202 | |

Only seven movies are 300 pixels wide or more: the five age fly-bys at 432×302
(Sorenson, 15 fps, one variable), one intro movie at 544×332 and one at 320×240. All
others are small, and all but one play inside a region of a card, so they will have to
be composited over the card image to make a full DVD frame; the exception is the
developer's logo (92×116), which the opening plays on its own. How each movie is used
is in [media.md](media.md).

Audio streams: 84 QDesign Music 2 (`qdm2`) at 44.1 kHz (83 mono, 1 stereo), 1 IMA ADPCM
stereo 44.1 kHz, 1 unsigned 8-bit PCM mono at 11,127 Hz.

The longest movies are around four minutes; most are a few seconds.

## Size against the DVD-5 budget

The source the pipeline uses is 599 MB, about 13% of a DVD-5 (4.7 GB). The output will
be larger, because everything is re-encoded as full-frame MPEG-2 and AC-3. A first
estimate, with every assumption to be replaced by measurements:

| Part | Basis | Estimate |
|---|---|---:|
| Card stills | about 1,650 full-frame images at an assumed 50–150 KB per MPEG-2 I-frame, before state variants are multiplied out | 0.1–0.25 GB |
| Movies | 4,057 s re-encoded full frame at an assumed 4–6 Mbit/s | 2.0–3.0 GB |
| Sounds | 63 min as AC-3 at 192 kbit/s, once; loops attached to many menus multiply this | ≥ 0.1 GB |

Measured since: the 237 distinct stills of the Myst Island walkthrough encode, at the
fixed quantiser of 2, to 58,898 bytes each on average for PAL (15,594–126,375; 14.0 MB in
all) and 52,963 bytes for NTSC (14,078–112,872; 12.6 MB). At about 59 KB, 1,650 stills
come to about 0.1 GB, the low end of the estimate. The measured cost of a whole menu
and an estimate for the whole game built on it are in
[reports/phase-2-prototype.md](reports/phase-2-prototype.md#sizes).

Movies dominate. On these assumptions the game fits on a DVD-5 if movies are encoded
at about 5 Mbit/s or less and ambient audio is not duplicated per menu. The number of
pre-rendered state variants of each card is still unknown and could change this.
