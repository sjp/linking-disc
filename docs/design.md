# Design

## Goals

| # | Goal |
|---|------|
| G1 | Produce a spec-compliant DVD-Video ISO from a Myst Masterpiece Edition (ME) Windows ISO. |
| G2 | The game is completable with a DVD remote (arrows, Enter, Menu/Title, Return). |
| G3 | Fully deterministic: identical input + identical pipeline version ⇒ byte-identical ISO. |
| G4 | No game assets in the repository, ever. |
| G5 | Fits on a single-layer DVD-5 (4.7 GB) if possible; DVD-9 is the fallback. |
| G6 | Rust-first implementation; external tools only where Rust is genuinely inferior. |

### Non-goals (for now)

- Pixel-perfect reproduction of every free-form mouse interaction (drag levers, sliders).
  These get remote-friendly redesigns that preserve puzzle logic.
- Save-anywhere. DVD-Video has no writable storage; progress is saved with
  **checkpoint password codes** instead (see *Save codes*).
- Other Myst editions (original 1993, realMyst, Mac ME). The architecture should not
  preclude them, but only Windows ME is targeted.

## Source material

Myst ME runs on Cyan's **Mohawk** engine. The layout below was checked against the
known Windows ME disc with `linking-disc inventory`; the full counts and sizes are in
[inventory.md](inventory.md), and the formats in [formats/](formats/). Items marked
*unconfirmed* are still interpretations.

- One Mohawk archive (`.dat`) per age: Myst Island, Channelwood, Mechanical, Selenitic,
  Stoneship and D'ni, plus intro, credits, help and a tiny `system.dat`. Ten archives,
  329 MB. Each age archive holds:
  - one card definition (`VIEW`) per card, 1,331 cards in all
    ([formats/cards.md](formats/cards.md)),
  - per card, keyed by the card ID: the hotspot list (`RLST`), the cursor per hotspot
    (`HINT`), and on some cards actions run on entering and leaving (`INIT`, `EXIT`;
    *unconfirmed*) ([formats/hotspots.md](formats/hotspots.md),
    [formats/scripts.md](formats/scripts.md)),
  - card images as `PICT` resources, each a Mac PICT wrapping a 24-bit baseline JPEG,
    544×333 pixels; smaller `PICT`s are overlays, and a few images are LZ-compressed
    Windows BMPs (`WDIB`) instead ([formats/images.md](formats/images.md)),
  - cursors (`WDIB` + `CLRC`), sounds (`MSND`: 16-bit mono 22,050 Hz WAVE) and
    one-word card references (`MJMP`, meaning *unconfirmed*).
- Card variants chosen by game variables are lists of image IDs inside the card
  definition, selected by a variable (*unconfirmed*: how the value maps to an entry).
  The engine logic behind most puzzles is not in the archives.
- 202 QuickTime movies (`.mov`, 270 MB, 68 minutes) under `QTW/`: mostly small Cinepak
  clips that play inside part of a card, plus five Sorenson fly-bys and the intro.
- Everything else on the disc (installers, `.exe`/`.dll`, DirectX, QuickTime) is not
  needed: the pipeline uses 212 of the 747 files.

The canonical open-source reference for both the file formats **and the hard-coded
puzzle logic** (much of Myst's behaviour lives in engine code, not data) is ScummVM's
`engines/mohawk/` (C++, GPL-3.0). See *Licensing* below.

The `inventory` command walks the ISO, the Mohawk archives and the movies and writes a
manifest of every resource type, count and movie format; [inventory.md](inventory.md)
summarises it.

## Target: DVD-Video constraints that shape the design

| Constraint | Consequence |
|---|---|
| Video is MPEG-2, 720×480 (NTSC) or 720×576 (PAL), 4:3 or 16:9 | Myst's 544×333 frame is scaled and pillar/letterboxed into 4:3. **PAL is the default; NTSC is a build option** (see *Video standard*). |
| Interactivity = menus with up to **36 buttons**; buttons are rectangles highlighted by a 2-bit **subpicture** overlay | Each Myst card becomes a still menu; hotspots become buttons; highlights are generated subpictures. |
| Navigation is by arrow keys between buttons | Need a deterministic auto-layout of up/down/left/right adjacency per card. |
| VM state: **16 × 16-bit GPRMs** (some may be reserved by the authoring tool) + SPRMs | Game variables must be bit-packed into ≤ ~200 bits; requires a state-allocation pass. |
| ≤ 128 navigation commands per PGC (pre + post + cell) | Complex conditions must be split across chained PGCs. |
| No runtime compositing (subpictures are 4 colours only) | Every state-dependent card variant must be pre-rendered as its own still. Only *reachable* combinations should be rendered. |
| Audio: AC-3, LPCM (MP2 only for PAL) | Sound attaches to a menu and starts again with it; size budget matters. |
| Filesystem: UDF 1.02 + ISO 9660 bridge, VIDEO_TS files contiguous | ISO builder must handle UDF, not just ISO 9660. |

## Video standard

**PAL is the default. NTSC must be a single switch away** (`--standard pal|ntsc`).

Everything that differs between the two is derived from one `VideoStandard` type in
`ld-ir` and passed down. No other code hard-codes a resolution, frame rate or aspect
ratio.

| Parameter | PAL (default) | NTSC |
|---|---|---|
| Frame size | 720×576 | 720×480 |
| Frame rate | 25 fps | 30000/1001 fps |
| 4:3 pixel aspect (ITU-R BT.601) | 59:54 | 10:11 |
| Max video bitrate | 9.8 Mbit/s | 9.8 Mbit/s |
| Audio | AC-3 48 kHz (same for both) | AC-3 48 kHz |

Rules:

- **Game coordinates stay in source space.** Hotspot rectangles, button geometry and
  the IR all use Myst's native pixel coordinates. They are only mapped into the output
  frame (scale, pixel-aspect correction, pillarbox offset) in `ld-media`/`ld-dvd`, so
  scene graphs and navigation are identical for both standards.
- **Audio is the same for both.** AC-3 is used for both standards, even though PAL also
  allows MP2, so audio encoding is shared and cached once.
- **Movies are frame-rate converted per standard.** Source QuickTime rates (often low
  or variable) are converted to 25 or 29.97 fps with a deterministic method (frame
  duplication or decimation, no motion interpolation).
- **Cache keys include the standard**, so building both from one `work/` directory
  doesn't mix their outputs.
- **Determinism is per standard.** `verify` records an expected hash for each
  standard, the same on every CPU architecture (ffmpeg runs its C code where its code
  for the CPU would differ; see tooling.md), and CI builds both, on x86-64 and arm64.

## Save codes

Long sessions on a set-top player are supported with **checkpoint password codes**.

### What a code stores

A code stores a checkpoint: only the long-term progress, not the full game state.
Loading a code restores that progress and puts the player at a fixed safe location, the
arrival point of an age (Myst Island's is the library). Puzzle state inside an age is
not stored.

The IR's `Checkpoints` (`ld-ir`, on the `Disc`) define it: the checkpoint scenes, and
the `progress` variables, kept whole or only in some bits, with rules that give back
the other bits on load, and the game-long state a kept bit stands for (a machine put
in a state that gives that progress). Loading a code gives every other variable its
initial value, sets the progress variables from the code, applies the rules, and
enters the checkpoint scene. A code shown in the middle of play names the arrival point of the age play is
in: the `Checkpoints`' regions list each age's scenes with its checkpoint. For Myst ([lowering.md › Checkpoint states](lowering.md#checkpoint-states)):

| Field | Bits |
|---|---:|
| Red and blue books: the five age pages each (the "complete" bit is given back when all five are in, the fireplace page with the good ending) | 10 |
| The page held (none, twelve pages, the white page) | 4 |
| The ending, whole (a code shown in D'ni names its arrival with the ending as it is there) | 3 |
| The ways to the ages: ship afloat, gears open, Selenitic reachable, Channelwood reachable | 4 |
| The arrival point: Myst Island's library, the four ages or D'ni | 3 |
| All | 24 |

That is **6 symbols** with the check symbol (`K7Q-XMB`): two words, one for each of the
two registers that accumulate a code as it is entered. The Myst Island disc built
today has no ages to arrive at, and of the "reachable" bits Channelwood's (the pilot
light) and Selenitic's (the rocket powered): 21 bits, 6 symbols.

The codec (state ↔ code) is one Rust module, `ld_compile::savecode`. It is used both
to generate the code screens and to generate the VM commands that decode an entered
code, so the two can never disagree.

### Alphabet and format

- 32 symbols, 5 bits each: `2–9` and `A–Z` without `I` and `O`. Leaving out `0`, `1`,
  `I` and `O` avoids lookalikes when codes are written down by hand.
- One trailing **check symbol**: with payload symbols `p₀ … pₘ₋₁`, `Σ wᵢ·pᵢ mod 32`
  with the odd weights `wᵢ = 2(m − 1 − i) + 1` (…, 5, 3, 1), which the DVD VM can
  calculate with add, mul and mod. Changing any one symbol is always caught; swapping
  two neighbouring symbols is caught unless they are 16 apart in the alphabet (`2` and
  `J`, …), which no weighted sum mod 32 can avoid while catching every single change.
  Codes that fail the check show a "code not recognised" screen.
- Symbols are grouped in threes, a *word* each, the first symbol highest: the number
  a register accumulates as `word × 32 + symbol`, in at most 15 bits. The check symbol
  is the last word's lowest 5 bits. Each field lies within one word, so unpacking it
  is one division and one remainder; fields are placed widest first. Unused bits are 0.
- Length = ⌈payload bits / 5⌉ + 1, one more payload symbol whenever the fields do not
  fit the words. For example, 16 bits gives 5 symbols.
- A code is accepted when its check symbol is right, its unused bits are 0, its scene
  number names a checkpoint and every progress variable is within its range.
- Shown in the same groups of three (e.g. `K7Q-XMB`).

### Showing a code

- One pre-rendered still per reachable checkpoint state, picked by a compare tree on
  the state registers, is out of reach: the `ld-myst` analysis counts 589,888 states
  with the arrival point ([lowering.md › Checkpoint states](lowering.md#checkpoint-states)).
- So the code is shown **one symbol per screen** ("Code symbol 3 of 6" over the
  symbol), stepping with *Next*: at most 32 × length stills, whatever the number of
  states ([decision 0003](decisions/0003-reachable-variants.md)). The VM works each
  symbol out from the state registers and a compare tree on it picks the screen
  ([dvd-limits.md › The save code's screens](dvd-limits.md#the-save-codes-screens)).
  A code shown in the middle of an age names the age's arrival point.

### Asking for a code

- **Remote Menu key → pause menu** with *Resume*, *Get save code* and *Journal and
  pages*. Every scene's menus store its number in a GPRM (`g0`) in their pre commands.
  *Resume* goes back through a dispatcher, which is a compare tree, because DVD has no
  register-indirect jump
  ([dvd-limits.md › The remote's menus](dvd-limits.md#the-remotes-menus)).
- Codes are shown from the pause menu only: there are no automatic screens at
  milestones.

### Entering a code

- From the title menu: *New game* / *Enter code*.
- A keypad menu has 32 symbol buttons plus *Delete* and *OK*, which is 34 buttons
  (the limit is 36).
- Each press folds the symbol into accumulator GPRMs (`acc = acc × 32 + symbol`,
  split across registers so 16-bit values don't overflow).
- Progress is shown as filled dots, using one keypad still per entry position. The
  symbols already typed are not shown.
- *OK* verifies the check symbol, unpacks the state into the game's GPRMs and links
  to the checkpoint's card. A code that is not one shows a "code not recognised"
  screen, before any of the game's registers change
  ([dvd-limits.md › Entering a save code](dvd-limits.md#entering-a-save-code)).
- The accumulators are `g2` and `g3`, a word of three symbols each, so codes of up to
  six symbols can be entered.

## Architecture

A Cargo workspace with small, testable crates and a single CLI. Each stage writes its
output to a content-addressed cache under `work/` so stages are incremental and their
outputs can be hashed and compared.

```
crates/
  ld-source     read the source ISO (ISO 9660), verify hash, extract to work/
  ld-cache      content-addressed work cache, stage manifests, deterministic JSON output,
                pinned external tools
  ld-mohawk     Mohawk archive reader + resource decoders (images, sounds, scripts)
  ld-myst       Myst game model: stacks, cards, hotspots, variables, scripted puzzles
  ld-ir         DVD-agnostic interactive IR: scenes, buttons, state, transitions, media
  ld-compile    IR → DVD navigation: GPRM allocation, PGC graph, command generation
  ld-media      movie probing, still/motion encoding, subpicture generation, audio
                (orchestrates ffmpeg)
  ld-dvd        IFO/BUP/VOB writer (native, with a dvdauthor backend kept for
                comparison; see authoring.md)
  ld-udf        UDF 1.02 + ISO 9660 bridge image writer (native, with genisoimage
                kept for comparison)
  ld-vm         DVD VM interpreter used to test the compiled disc (reachability, puzzles)
  ld-testkit    test-only fixture builders (synthetic ISO images, Mohawk archives)
  linking-disc  CLI: `inventory`, `extract`, `build`, `verify`, `tools`
```

The key idea is the **IR boundary**: everything Myst-specific stays above `ld-ir`,
everything DVD-specific stays below it. That allows the authoring backend to be
swapped (external tool → native Rust) without touching game logic, and lets `ld-vm`
verify game completability without a physical player.

A scene with more looks than one titleset holds is split, unseen by the player, into
copies that each hold a range of one variable's values: a transformation of the IR
(`Disc::split_scene`) that knows nothing of the game, applied by the lowering to the
scenes it names, so that the compiler sees ordinary scenes
([dvd-limits.md › Scenes split into copies](dvd-limits.md#scenes-split-into-copies)).

## Determinism

Determinism is a design requirement, not a hope. Rules:

- **Pinned toolchain:** Rust toolchain via `rust-toolchain.toml`, `Cargo.lock`
  committed, external tools pinned to exact versions in the devcontainer (or Nix).
  The pipeline records tool versions in the output manifest and warns about
  mismatches, or refuses to run with them if given `--require-pinned-tools`.
- **Known inputs:** the source ISO is identified by SHA-256.
- **No ambient inputs:** no wall-clock timestamps (use a fixed epoch /
  `SOURCE_DATE_EPOCH`), no locale, hostname, user, or environment-dependent paths.
- **Fixed epoch:** every build uses one project constant as its `SOURCE_DATE_EPOCH`:
  946684800, 2000-01-01 00:00:00 UTC (`SOURCE_DATE_EPOCH` in
  `crates/linking-disc/src/pipeline.rs`). It dates every file and volume descriptor of
  the image, and is passed to dvdauthor and genisoimage when building with them. It is
  not taken from the environment or from the commit time, so a build at another time, or
  from a commit that changes nothing in the output, gives the same image. It cannot be
  0, which genisoimage takes to mean "now".
- **Pipeline version:** the crate version and the commit the binary was built from
  (`0.1.0+g0123456789ab`), captured by `crates/linking-disc/build.rs` with
  `git rev-parse HEAD` (`unknown` outside a git checkout). Only committed state is
  read: uncommitted changes are not marked, so they cannot change the version. The
  version is recorded in the output manifest and shown by `--version`, but is never
  written into the image or into a cache key; stage versions and content hashes key
  the cache, so two binaries that build the same bytes give the same image.
- **Stable ordering:** never iterate `HashMap`/directory listings without sorting;
  use `BTreeMap` or explicit sorts.
- **Deterministic encoders:** ffmpeg run with `-threads 1` (or verified-deterministic
  threading) and `-flags +bitexact -fflags +bitexact`; encoder settings fixed in code.
  The MPEG-2 encoder's DCTs are named (`-dct int -idct simple`) and movie decoding and
  sound run ffmpeg's plain C code (`-cpuflags 0`), so no SIMD code that differs between
  CPUs is used and the output is the same on x86-64 and arm64.
- **Verification:** `linking-disc verify` rebuilds and compares hashes; CI (using
  synthetic data) builds cold, warm and varied (another checkout path, directory, time
  zone, locale, umask, `--jobs` and clock) and diffs
  ([authoring.md › What the double build varies](authoring.md#what-the-double-build-varies)).

## Gameplay translation (open problems)

These need design work per puzzle and will drive most iteration:

1. **State-dependent card images** — enumerate reachable state combinations per card;
   render one still per distinct visual. Measured: about 17,000 menus, and four
   combination panels that cannot have a still per combination
   ([lowering.md › State variants](lowering.md#state-variants),
   [decision 0003](decisions/0003-reachable-variants.md)).
2. **Drag/continuous interactions** (e.g. levers, rotating mechanisms, sliders, the
   Selenitic sound puzzle, tower rotation) — discretise into button steps.
3. **Inline animations** played over a card — pre-composite into full-frame motion
   sequences (title/PGC with cells) that end on the resulting still. Measured: every
   movie composited fits a DVD-5 several times over ([media.md](media.md)).
4. **Ambient audio** — loop per card or per area; trade size vs. fidelity. Measured: a
   sound needs its menu's picture coded as video for as long as it plays, which decides
   the medium ([media.md](media.md#size-budget), [decision 0004](decisions/0004-media-on-disc.md)).
   Decided: music cues only. A menu cannot carry a sound on into the next, so a sound
   held under every view starts again from its beginning at every step; the views are
   silent rather than that ([lowering.md › Background sound](lowering.md#background-sound)).
5. **Inventory/pages/notes** — the pause menu's *Journal and pages* shows the page
   carried and the pages returned to each book, as in the original; notes and
   journals stay ordinary scenes
   ([dvd-limits.md › The pages screens](dvd-limits.md#the-pages-screens)).
6. **Button adjacency** — Myst hotspots are irregular; generate sensible arrow-key
   navigation automatically, with per-card overrides.
7. **Register budget** — catalogue every game variable, its range, and pack them.

## Licensing

- Game data is © Cyan; users must supply their own copy. Nothing derived from it is
  distributed by this project.
- **This project is MIT-licensed** (see `LICENSE`).
- One font is committed, for the text of the disc's own screens (title and pause
  menus): Terminus Bold 8 × 16, the unmodified BDF file in `crates/ld-media/fonts/`,
  under the SIL Open Font License 1.1 (its text in `OFL.TXT` beside it). A bitmap font
  needs no rasteriser, so the screens are drawn with integer arithmetic alone. Its
  Reserved Font Name means a modified copy (a subset, say) could not be called
  Terminus, so the file is kept whole.
- ScummVM is GPL-3.0, so its code must **not** be copied, translated or closely
  paraphrased into this repository. Formats and puzzle behaviour are re-implemented
  from public format documentation, our own analysis of the game data, and observed
  in-game behaviour. Where ScummVM is consulted as a reference, record *what* was
  learned (e.g. "resource X is a list of 16-bit hotspot IDs") in our own words in
  `docs/`, not its code structure.
