# Movies and sound

How the game uses its 202 movies and 472 sounds, what they cost when encoded for
DVD-Video, the ways inline animations and ambient sound could be carried to the disc,
and the size of the whole disc for each. The choice between the options is
[decision 0004](decisions/0004-media-on-disc.md).

Only counts, durations, sizes and descriptions are recorded here: no frames, audio,
script dumps or lists derived from the game beyond file and resource names. "MB" and
"GB" are 10⁶ and 10⁹ bytes; DVD-5 holds 4.70 GB, DVD-9 8.54 GB.

## How the game starts movies and sounds

Written from our own reading of the archives with `ld-mohawk`
([formats/scripts.md](formats/scripts.md), [formats/cards.md](formats/cards.md)) and
the handler descriptions in [handlers.md](handlers.md).

**Movies** are started in two ways:

- **Movie hotspots** (kind 6, also as branches of switches): the record names the
  movie's path and seven words. 104 records name 102 of the 202 movies. The first two
  words are the movie's place on the card, which matching settles
  ([formats/scripts.md › A movie's seven words](formats/scripts.md#a-movies-seven-words));
  *guess* from the data: the third is 1 for a movie that loops, the fifth 1 for one that
  the script waits for, and the sixth 1 for one that starts when the card is shown.
  Every loop that starts by itself has 1, 1, 0, 1 there (the windmills, the water, the
  linking-book panels); the rides and doors that the script waits for have 0, 1, 1, 0.
  Paths use `/` or `\`, in any case.
- **Age handlers**: the other 100 are named by no script; the engine's handler for
  a hotspot or a card plays them (the library elevator, the fireplace, the
  Channelwood elevators and holograms, the maze runner's moves, Atrus's scene, the
  brothers' recordings in the imager and so on, as [handlers.md](handlers.md)
  describes each). The five fly-bys at the top of `QTW/` are named by no script and no
  handler description: the Masterpiece Edition's engine plays them itself (*guess*: on
  linking into an age). Their trigger is not known and is counted on its own below;
  [decision 0004](decisions/0004-media-on-disc.md) plays each on linking into its age.

**Sounds** are started in five ways:

- **A card's sound field** ([cards.md › Sound](formats/cards.md#sound)): a sound to
  start, a new volume, stop, or nothing (the sound playing carries on), or one of
  these chosen by a variable. 287 cards start a sound; 677 name nothing. This is
  the game's background sound, which plays on across the cards that do not change it
  (*likely*: it loops); 16 cards stop it and 340 change its volume. Opcode 30 changes
  it from a hotspot.
- **Sound opcodes in scripts**: 24, 27, 31, 41 and 42 play a sound once, mostly on a
  click (575 entries in 427 places: hotspots and switch branches).
- **Linking** (opcode 40): the third argument is a sound of the *destination* age's
  archive, the linking sound (one per age).
- **Handler arguments** that name a sound (the tunnel alarm, the orbs, the levers).
- **Card resource lists** (kinds 2, 3 and 5): sounds a card may use, which the
  handlers play (the rocket's organ notes, the maze's hint sounds and others). A sound
  named only there is counted as *unclear*.

`MJMP` resources name another sound of the same archive, and are followed to it.

## Movies

### By kind

Every movie has one kind, chosen from its references and the handler that plays it.
Seconds and bytes are the source's.

| Kind | What it is | Movies | Seconds | MB | With audio |
|---|---|---:|---:|---:|---:|
| Sequence | Full-screen opening: publisher's and developer's logos, the intro | 3 | 92 | 5.3 | 3 |
| Fly-by | The five age fly-bys at 432×302, played by the engine (trigger *unclear*) | 5 | 100 | 26.7 | 0 |
| Story | Spoken messages inside a region of a card: the brothers' books by pages held, their endings, Atrus's green book, the imager's message, the Channelwood monitor and hologram recordings, Atrus in D'ni | 31 | 2,349 | 160.3 | 30 |
| Book panel | A linking book's panel, looping while the book is open; the Selenitic book's preview; the opening book's panel | 10 | 230 | 10.2 | 1 |
| One-shot | Plays once over a region and ends on the new look: rides (library elevator, Channelwood elevators, Mechanical elevator), doors, stairs, bridges, the fireplace, the bookcase, the clock's gears and weight, the imager's pictures, the chest and key, the snake box | 47 | 272 | 14.1 | 15 |
| Loop | Plays by itself on a card, looping or at times: windmills and pipes, water, fountain, gulls, butterflies, the boiler's fire and gauge, Atrus seen from afar in D'ni | 58 | 338 | 8.5 | 1 |
| Maze | The Selenitic maze runner's moves, in the cockpit's window | 36 | 615 | 42.5 | 36 |
| Continuous | Scrubbed or simulated by the engine: the fortress gears and simulator, the elevator rotation's cog, Achenar's hologram, the generator's handle, the bird crank, the cloud orbs | 12 | 60 | 2.4 | 0 |
| **All** | | **202** | **4,058** | **270.0** | **86** |

By age (seconds / movies):

| Kind | Myst Island | Channelwood | Selenitic | Stoneship | Mechanical | D'ni | Other |
|---|---:|---:|---:|---:|---:|---:|---:|
| Sequence | | | | | | | 92 / 3 |
| Fly-by | | | | | | | 100 / 5 |
| Story | 1,807 / 19 | 175 / 8 | | | | 368 / 4 | |
| Book panel | 181 / 4 | 4 / 1 | 4 / 1 | 4 / 1 | 4 / 1 | 4 / 1 | 29 / 1 |
| One-shot | 134 / 19 | 70 / 10 | 7 / 2 | 35 / 11 | 27 / 5 | | |
| Loop | 110 / 14 | 42 / 37 | 4 / 1 | | | 181 / 6 | |
| Maze | | | 615 / 36 | | | | |
| Continuous | | | | 21 / 5 | 40 / 7 | | |
| **All** | **2,232 / 56** | **291 / 56** | **630 / 40** | **59 / 17** | **71 / 13** | **553 / 11** | **221 / 9** |

Observations:

- **Story is 58 % of the seconds and 59 % of the bytes**, and 77 % of it is on Myst
  Island: the brothers' messages (16 movies, 1,532 s, up to 260 s each), Atrus's green
  book (2, 210 s) and the imager (65 s). These are the game's plot. The disc plays each
  where the game does ([lowering.md › Story clips](lowering.md#story-clips)).
- Only the 3 sequences and 5 fly-bys are full screen. Everything else plays inside a
  region of a card (at most 276 pixels wide, most under 150×150) and must be composited over
  the card's still to make a DVD frame.
- **Loops are many and short**: 37 of Channelwood's 56 movies are windmill and pipe
  loops of 1 to 2.5 s. D'ni's six loops are long (23 to 39 s, Atrus at his desk seen
  from other places).
- The maze's 36 movies cover all 290 positions: a move plays the movie of its kind of
  passage, so each movie is used by many moves. The engine's table plays 33 of them
  (never `backf1`, `backl1` or `backr1`); on the disc each is one clip in the cockpit's
  window ([puzzles.md](puzzles.md#selenitic-the-maze-runner)).
- *Unclear:* the fly-bys' trigger (above; the disc plays them on linking); whether `calnorth`/`calsouth` (Selenitic)
  and `templalt` (Channelwood) loop or play once (counted as one-shot); `sirsdsk`
  (Stoneship) is a one-shot of unknown purpose. Together under 2 % of the seconds.
  Since then: `calnorth` and `calsouth` show a fire, and loop on the disc, as their
  words say; `templalt` (a pinwheel that opens and closes) and `sirsdsk` play once
  when their hotspot is used ([lowering.md › One-shot clips](lowering.md#one-shot-clips)).
  The clock tower's gears and weight (`cl1wg1` to `cl1wg3`, `cl1wlfch`, `cl1wggat`)
  play together as one clip of several movies. The library elevator's `libelev` is
  unused: no script or handler of the archives names it, and the rides play `libup`
  and `libdown`; so 46 of the 47 one-shot movies are played.
- **Loops and continuous movies on the disc.** Every loop plays as the motion of the
  looks it is shown on, by the state that shows it, with the brothers' messages and
  the end of Atrus's message in the green book, which the game loops too
  ([lowering.md › Looping movies](lowering.md#looping-movies)); the garden's butterflies
  play as their card is shown (`gar4wbf1`, named by nothing, is not played). Of the
  continuous movies, the fortress gears, the elevator's cog (`lwrgear2`), the bird's
  crank and song, the simulator's start-up (`holoon`), Achenar's hologram, the
  generator's handle and the orbs play as a clip per step of their redesign; the
  simulator's own hologram (`holo`), the cog's turn (`lwrgears`) and the hologram's
  slider (`acholocn`) are not played ([lowering.md › One-shot
  clips](lowering.md#one-shot-clips)).

### Movie positions

Every movie's place, as `ld-myst` holds it (`MOVIE_POSITIONS`, with the movie
hotspots' own words): the card it plays on and the movie's top left corner in that
card's picture, or full screen.

**Method.** `linking-disc debug movie-positions` decodes each movie with the pinned
ffmpeg, keeps its first and last pictures that are not plain (a black fade fits
anywhere dark), and tries every place each fits on each picture the card names (its
own, its variants and the parts its image lists draw), keeping the place of least mean
absolute difference per channel; with `--correlation` it keeps the place of highest
correlation instead, for movies whose light differs from the still's (the library
elevator, the rocket's porthole). It writes a report with each match's score and the
score of the best place more than 8 pixels away, and pictures of each match, with a
close-up, to `work/debug/movie-positions/` for checking by eye. With no movie named it
checks every movie hotspot against its words and every place of the table. Cards were
found from the handlers ([handlers.md](handlers.md)) and the scripts around their
calls, or by searching every card of the archive; where a movie matches only a part
that an image list draws (the maze's window, the boiler's fire, the cog, the spigot),
the list's rectangle gives the place on the card.

**Result.** Of the 100 movies no hotspot names:

| | Movies | Places |
|---|---:|---:|
| On a card, at a matched place | 89 | 93 (`libup`, `libdown` on two cards each, `ewindow` on three) |
| Full screen on the intro's first card (the opening) | 3 | 3 |
| Full screen on linking into the age (the fly-bys) | 5 | 5 |
| Not settled: the gulls | 3 | 3 |

Matches are clear: on most the best place scores 1.5 to 7 and the next best place 10 to
60. Those that needed more:

- The **library elevator**'s window movies are darker than the stills; by correlation
  they fit the window at 216, 78, where the scripts around handler 119 draw the
  window's parts. `libelev` is played by nothing in the archives, and taken to be
  unused; its first picture is the window at the bottom, so it is given that card.
- **Atrus at his desk without the page** (`atr1nopg`) scores 12 by correlation at
  219, 78 against 1 to 5 for his other three movies at 215, 77 or 78; it looks right
  by eye.
- The **holograms** (Channelwood), the **ride down from the fortress** (`hcelev`) and
  the **staircase opening** (`sstairs`) play over a picture that the script draws
  first (3334, 6339 and 6264), not the card's own; the place is in that picture.
- The **elevator rotation's cog** (`lwrgears`, `lwrgear2`) is 48 lines high where the
  image list draws 46: its top is two lines above the card's picture.
- The **rocket's porthole** (`selenbok`, the Selenitic fly-by) matches nothing well,
  as the still shows the porthole's glass; by correlation and by eye it fills the
  porthole at 222, 49.
- The **gulls** (`birds1` to `birds3`) are not settled: the engine flies them at random
  places (handlers 213 and 222) or at a place on the right that only it holds (215),
  and their pictures are flat sky with a few birds, which fits any sky. The table
  names their cards and no place.

The movie hotspots' words put their movies within two pixels of the matched place for
97 of the 102, as [formats/scripts.md](formats/scripts.md#a-movies-seven-words)
describes; the other 5 cannot be matched.

## Sounds

All 472 are 16-bit mono PCM at 22,050 Hz (3,787 s, 167.0 MB). Each sound has the first
kind that applies, in this order:

| Kind | Started by | Sounds | Seconds | MB |
|---|---|---:|---:|---:|
| Background | A card's sound field or opcode 30 | 140 | 3,219 | 142.0 |
| … of which music (names starting `mu`) | | 45 | 1,550 | 68.4 |
| … of which surroundings (wind, water, drips, machines) | | 95 | 1,670 | 73.6 |
| Effect | A sound opcode in a script, mostly on a click | 117 | 134 | 5.9 |
| Linking | Opcode 40, in the destination's archive | 6 | 24 | 1.1 |
| Handler | Named as a handler's argument | 84 | 133 | 5.9 |
| Unclear | Only in a card's resource list (organ notes, maze hints, others) | 117 | 230 | 10.2 |
| Unreferenced | Named nowhere (a 4 s sound of the same name in six archives, two music variants) | 8 | 46 | 2.0 |
| **All** | | **472** | **3,787** | **167.0** |

By archive (seconds / sounds):

| Kind | `myst` | `channel` | `selen` | `stone` | `mechan` | `dunny` | `intro`, `credits` |
|---|---:|---:|---:|---:|---:|---:|---:|
| Background | 341 / 14 | 352 / 12 | 1,063 / 59 | 901 / 41 | 297 / 8 | 108 / 2 | 158 / 4 |
| Effect | 31 / 28 | 17 / 19 | 13 / 25 | 40 / 24 | 33 / 21 | | |
| Linking | 4 / 1 | 4 / 1 | 4 / 1 | 4 / 1 | 4 / 1 | 4 / 1 | |
| Handler | 59 / 16 | 6 / 2 | 4 / 4 | 59 / 53 | 4 / 9 | | |
| Unclear | 84 / 58 | 35 / 6 | 89 / 41 | 13 / 8 | 1 / 2 | 4 / 1 | 4 / 1 |
| Unreferenced | | 4 / 1 | 4 / 1 | 28 / 3 | 4 / 1 | 4 / 1 | 4 / 1 |
| **All** | **519 / 117** | **419 / 41** | **1,176 / 131** | **1,045 / 130** | **343 / 42** | **120 / 5** | **166 / 6** |

- **Background sound is 85 % of the audio.** Background sounds last 1 to 56 s (median
  19 s) and play on across cards: the 287 cards that start one cover the 1,331.
  61 cards start music, mostly in Mechanical (25), Stoneship (15) and Myst Island (14).
- Effects are short (1.1 s on average); 86 of the 202 movies carry their own sound.
- D'ni's two background sounds have the same names and sizes as the credits' two.

## Trial encodes

### Method

14 movies chosen to cover every kind, codec (Cinepak, Apple Video, Animation,
Graphics, Sorenson), size (16 to 544 pixels wide) and rate (fixed 10 to 30 fps and
variable), with the pinned ffmpeg (7.1.5, `tool-versions.tsv`), on aarch64:

- **Compositing.** The card's still (the decoded `PICT` of the card a movie plays on)
  scaled into the frame as the stills are ([`ld-media` geometry](../crates/ld-media/src/geometry.rs):
  720×480 at 0, 48 for PAL, 720×400 at 0, 40 for NTSC), and the movie scaled by the
  same factors and placed at its position mapped the same way (handler movies and
  full-screen ones centred in the card frame). ffmpeg's Lanczos scaler for both, for
  the trial; the build would scale as the stills are scaled.
- **Frame rate.** ffmpeg's `fps` filter to 25 or 30000/1001 fps with `round=near`:
  each output frame is the source frame showing at its time, so frames are only
  duplicated or dropped (a 12 fps movie shows frames 2 or 3 times, 15 fps 2, 1, 2 …;
  variable-rate movies by their timestamps).
- **Encoding.** `mpeg2video`, one thread, `+bitexact+ildct`, top field first, GOP of
  15 (PAL) or 18 (NTSC) frames, two B-frames, 4:3, VBV 224 KiB, at most 9 Mbit/s; at
  a constant quantiser of 3 and 6, and at average targets of 2, 4 and 6 Mbit/s.
- **Quality.** PSNR of each encode against the uncompressed composite, so it measures
  only what MPEG-2 loses; and a few frames looked at by eye (not kept).
- **Determinism.** Every sample was encoded twice at quantiser 3 in both standards:
  the 28 pairs are byte-identical. Every audio encode was run twice: all identical.

The 168 video encodes took 12 minutes on 4 workers (68 CPU-minutes, half of it the
PSNR pass): encoding all 4,058 s of movies once for one standard would take about
20 CPU-minutes.

### Video

Mbit/s of the video stream (bytes × 8 / source seconds) and average PSNR (dB), PAL;
NTSC is 4–8 % lower in rate at the same quality. Targets of 4 and 6 Mbit/s are left
out where they gave the same bytes as 2 Mbit/s or the quantiser's floor.

| Movie | Kind | Codec, size, rate | Seconds | q3 | q6 | 2 Mbit/s | 4 Mbit/s | 6 Mbit/s |
|---|---|---|---:|---|---|---|---|---|
| `myst flyby` | fly-by | Sorenson 432×302, 15 | 19.1 | 4.68 / 46.3 | 2.40 / 41.7 | 2.01 / 40.1 | 3.99 / 44.8 | 5.44 / 47.8 |
| `intro/intro` | sequence | Sorenson 544×332, 24 | 51.2 | 0.48 / 53.3 | 0.33 / 48.7 | 0.53 / 55.7 | = | = |
| `intro/broder` | sequence | Sorenson 320×240, 30 | 14.1 | 1.64 / 50.9 | 0.90 / 46.9 | 1.66 / 51.0 | 1.88 / 52.0 | = |
| `myst/spage3` | story | Cinepak 128×96, var. | 115.4 | 1.91 / 45.6 | 1.19 / 42.6 | 1.99 / 46.7 | 2.18 / 47.2 | = |
| `dunny/atrus2` | story | Cinepak 148×120, var. | 165.1 | 1.45 / 43.5 | 0.81 / 39.8 | 1.86 / 45.9 | = | = |
| `channel/holosmsg` | story | Cinepak 136×160, var. | 34.7 | 1.44 / 44.0 | 0.80 / 40.5 | 1.84 / 46.2 | = | = |
| `myst/flystone` | book panel | Cinepak 124×84, var. | 104.4 | 0.93 / 46.3 | 0.65 / 43.4 | 1.10 / 48.0 | = | = |
| `myst/libelev` | one-shot | Cinepak 120×136, 12 | 12.2 | 0.79 / 47.4 | 0.53 / 44.6 | 0.96 / 49.0 | = | = |
| `channel/welev1up` | one-shot | Cinepak 120×84, var. | 8.0 | 1.02 / 45.0 | 0.68 / 41.8 | 1.28 / 47.0 | = | = |
| `stone/keychest` | one-shot | Animation 101×61, 12 | 2.5 | 1.64 / 42.7 | 0.91 / 38.9 | 2.16 / 45.0 | = | = |
| `mech/ewindow` | one-shot | Apple Video 39×145, 10 | 11.8 | 0.74 / 46.3 | 0.45 / 43.4 | 0.92 / 48.1 | = | = |
| `channel/v8nwmil` | loop | Cinepak 76×76, 12 | 1.0 | 1.88 / 43.0 | 1.19 / 38.9 | 2.21 / 44.5 | = | = |
| `myst/vlt3watr` | loop | Graphics 56×16, 12 | 5.0 | 1.01 / 44.4 | 0.63 / 41.0 | 1.31 / 46.6 | = | = |
| `selen/forwa1` | maze | Cinepak 140×140, var. | 24.3 | 1.31 / 44.6 | 0.80 / 41.0 | 1.61 / 46.7 | = | = |

What this shows:

- **A movie over a still costs about the still, again and again.** DVD-Video needs a
  GOP to start at most every 15 (PAL) or 18 (NTSC) frames, so the whole background is
  coded afresh as an I-frame 1.7 times a second; the movie's own region adds little.
  Composited movies come to 0.5–2 Mbit/s at quantiser 3 and 0.45–1.2 at 6, whatever
  their size, and the shortest cost the most per second (the first GOP).
- **A target bitrate is the wrong control for composites.** Every composite reaches
  the encoder's best quantiser (2) below 2.2 Mbit/s, so 2, 4 and 6 Mbit/s give the
  same bytes or nearly. A constant quantiser, with the 9 Mbit/s cap, sizes each movie
  by its content.
- **The fly-by is the only real full-frame motion.** At 2 Mbit/s it keeps 40 dB; a
  frame looked at shows no blocking, the trees a little soft. Quantiser 6 is
  2.4 Mbit/s.
- **The sources limit quality, not MPEG-2.** In the composites looked at, the
  movie's region shows Cinepak's own blocks and the 2–3× upscale's softness at
  quantiser 6 as at 3; the still around it stays clean. At 39–44 dB (q6) no MPEG-2
  artefacts were seen; at q3 the composites are 42.7–47.4 dB.
- Every movie of the 202 decodes in full (one variable-rate movie has a repeated
  timestamp, which the frame-rate filter absorbs), the QDesign, IMA ADPCM and 8-bit
  audio too. No movie has an alpha channel: each region is an opaque rectangle.
- **Where a handler's movie goes is not in the archives.** The 102 movies of movie
  hotspots carry their position; the 100 that handlers play do not, as the engine
  holds it. The trial centred them, and Atrus's scene then shows its rectangle's edge
  against the card. [Movie positions](#movie-positions) finds each.

Per kind, the rates used for the budget (Mbit/s, video only, PAL q3 / q6; NTSC about
6 % less), from the samples of the kind weighted by their seconds: sequence 0.73 /
0.45, fly-by 4.68 / 2.40, story 1.62 / 0.94, book panel 0.93 / 0.65, one-shot and
continuous 0.89 / 0.57, loop 1.16 / 0.73, maze 1.31 / 0.80.

### Encoding clips

The build's clip stage (`ld_media::encode_clip`, [authoring.md › Movie
clips](authoring.md#movie-clips)) differs from the trial in three ways: it scales with
the stills' Catmull-Rom filter in Rust instead of ffmpeg's Lanczos, it puts each movie
at its found place ([Movie positions](#movie-positions)) instead of the centre, and it
scales full-screen movies (the opening and the fly-bys) into the whole frame as a still
is scaled, where the trial scaled them by the card's factors in the middle of the card
frame. Frame rates are converted by the same rule as the trial's `fps` filter, but in
Rust from ffprobe's timestamps, so the plan can be tested on its own.

A decoder may give pictures larger than the movie declares: the Sorenson fly-by decodes
432×304 pictures for its declared 432×302. Decoded pictures are cropped to the declared
size (after conversion to RGB, as a 4:1:0 picture can only be cropped by 4 lines).

`linking-disc debug encode-movies --quantiser 3` encodes the 14 samples in both
standards in 34 s on 7 workers; deleting the clips and encoding again gave the same 28
files. Mbit/s of the video stream at quantiser 3 (the trial's in brackets), and at the
decided quantiser 4:

| Movie | PAL q3 | NTSC q3 | PAL q4 | NTSC q4 |
|---|---|---|---:|---:|
| `myst flyby` | 5.47 (4.68) | 5.40 | 4.20 | 4.13 |
| `intro/intro` | 0.48 (0.48) | 0.47 | 0.41 | 0.40 |
| `intro/broder` | 2.43 (1.64) | 2.12 | 1.92 | 1.68 |
| `myst/spage3` | 1.82 (1.91) | 1.78 | 1.51 | 1.46 |
| `dunny/atrus2` | 1.36 (1.45) | 1.26 | 1.09 | 1.01 |
| `channel/holosmsg` | 1.24 (1.44) | 1.13 | 1.01 | 0.92 |
| `myst/flystone` | 0.90 (0.93) | 0.83 | 0.77 | 0.72 |
| `myst/libelev` | 0.76 (0.79) | 0.71 | 0.65 | 0.60 |
| `channel/welev1up` | 0.96 (1.02) | 0.89 | 0.82 | 0.75 |
| `stone/keychest` | 1.52 (1.64) | 1.45 | 1.22 | 1.16 |
| `mech/ewindow` | 0.69 (0.74) | 0.67 | 0.59 | 0.55 |
| `channel/v8nwmil` | 1.80 (1.88) | 1.67 | 1.52 | 1.42 |
| `myst/vlt3watr` | 0.96 (1.01) | 0.90 | 0.80 | 0.77 |
| `selen/forwa1` | 1.24 (1.31) | 1.17 | 1.00 | 0.96 |

- **Composited movies come 3–7 % under the trial**, all of them. *Likely* the softer
  Catmull-Rom filter: the background, coded again at every GOP, is most of each clip's
  bytes. `channel/holosmsg` is 14 % under: its look here is its card's own picture,
  though the hologram plays over a picture the script draws first, and the trial's look
  for it is not recorded. NTSC is 1–9 % under PAL (the brother's message 13 %), as in
  the trial.
- **Full-screen movies cost more**: the fly-by 17 % and the brother's message 48 % over
  the trial, as they now fill the frame (the brother's 320×240 covers 704×576, 2.8
  times the area the trial gave it). `intro/intro`, whose 544×332 is the card's size,
  matches the trial. The budget's fly-by rate (4.68 at q3) becomes about 4.2 at q4.
- At quantiser 4 the samples are 14–23 % under quantiser 3, between the trial's q3 and
  q6 as decision 0004 expected.

### Audio

Four sounds (a 14 s sea background, a 15 s wind background, a 36 s music background,
a 0.3 s valve effect) and three movie soundtracks (a brother's message, the intro, the publisher's logo), resampled to
48 kHz with ffmpeg's default resampler, one thread, bitexact. Signal-to-noise of the
decoded result against the resampled source (dB; it understates how good lossy audio
sounds, but ranks the rates):

| Encode | kbit/s | 10 s costs | Background sounds | Brother's message (already QDesign-coded) |
|---|---:|---:|---|---|
| AC-3 mono | 64 | 80 KB | 25–34 | 19 |
| AC-3 mono | 96 | 120 KB | 33–42 | 23 |
| AC-3 mono | 128 | 160 KB | 42–51 | 29 |
| AC-3 mono | 192 | 240 KB | 58–67 | 39 |
| MPEG-1 Layer II mono | 128 | 160 KB | 32–43 | 28 |
| MPEG-1 Layer II mono | 192 | 240 KB | 41–55 | 34 |
| LPCM 16-bit mono 48 kHz | 768 | 960 KB | lossless | lossless |

The sources are 22,050 Hz (sounds) or QDesign at 44.1 kHz (movies): nothing above
11 kHz in the sounds. Two movies have stereo sound (the publisher's logo, AC-3 2.0 at
192 kbit/s tried, and the opening book's panel); every sound and every other movie is
mono.

Which audio each standard allows on DVD-Video: **AC-3** and **LPCM** in both; **MPEG
audio** (MP2) as the only audio in PAL, but in NTSC only beside an AC-3 or LPCM
stream. All at 48 kHz. AC-3 is therefore the one format that is shared by both
standards and cheap, as [design.md › Video standard](design.md#video-standard) already
says: one encode, cached once, used by both. LPCM is 6–12 times larger.

### Encoding sounds

The build's sound stage (`ld_media::encode_sound`, [authoring.md ›
Sounds](authoring.md#sounds)) encodes as the trial did, AC-3 mono at 128 kbit/s, 48 kHz
with ffmpeg's default resampler, and mixes the two stereo soundtracks down to mono, half
of each channel. Movie soundtracks come in three codecs: QDesign (`qdm2`, 44.1 kHz) in
84 movies, one of them stereo (`intro/intro2`, the opening book's panel); IMA ADPCM
stereo at 44.1 kHz in the publisher's logo (`intro/broder`); 8-bit PCM at 11,127 Hz in
the opening (`intro/intro`). The menus' frame of silence is in the same format, one
512-byte frame of mono AC-3 at 128 kbit/s.

`linking-disc debug encode-sounds` encodes 15 samples in 2 s on 8 workers: the longest
music, the longest other sound and the shortest sound of `myst`, `selen` and `mechan`,
and six soundtracks. Deleting the streams and encoding again gave the same 15 files.
Signal-to-noise as in the trial (decoded, against the source resampled to 48 kHz mono,
the encoder's 256 samples of delay taken off):

| Sound | Seconds | Source bytes | AC-3 bytes | SNR dB |
|---|---:|---:|---:|---:|
| `myst` music `mugenstr1` | 49.4 | 2,177,250 | 790,016 | 49.8 |
| `selen` music `muslbkmv2` | 47.6 | 2,097,460 | 761,344 | 53.2 |
| `mechan` music `musirrus1` | 44.5 | 1,961,540 | 711,680 | 61.7 |
| `myst` `brshipup1` | 15.4 | 679,434 | 246,784 | 43.9 |
| `selen` `grbrkcmv6` | 25.1 | 1,105,240 | 401,408 | 38.0 |
| `mechan` `arwatwin1` | 25.0 | 1,102,550 | 400,384 | 53.6 |
| `myst`, `mechan` `bpshrtel1`; `selen` `swpbutou1` (shortest) | 0.04–0.05 | 1,712–2,466 | 1,024 | 35–43 |
| `intro/intro` (8-bit PCM) | 51.2 | movie | 818,688 | 56.7 |
| `intro/broder` (ADPCM, stereo) | 14.1 | movie | 225,792 | 29.5 |
| `intro/intro2` (QDesign, stereo) | 28.6 | movie | 457,728 | 44.3 |
| `channel/holosmsg` (QDesign) | 34.3 | movie | 548,864 | 37.4 |
| `channel/templalt` (QDesign) | 1.8 | movie | 28,672 | 34.7 |
| `dunny/atrus2` (QDesign) | 164.7 | movie | 2,635,264 | 27.9 |

- **Every stream is 16 KB a second**, 128 kbit/s, whole frames of 32 ms (512 bytes): a
  sound takes 0.36 of its 16-bit 22,050 Hz source's bytes. The shortest sounds (40 ms)
  take two frames, 1 KB, as the encoder's delay and padding add up to a frame.
- **SNR is as in the trial**: 38–62 dB for the longer sounds (42–51 there), 28–44 dB for QDesign
  soundtracks (Atrus's speech in D'ni lowest, as the brother's message was at 29), so
  128 kbit/s stands. The publisher's logo is 29.5 dB, *likely* the ADPCM's own noise
  above 11 kHz, which the sounds do not have.

### A still with sound

A menu that plays sound must carry it in its own VOB, with its picture, and DVD-Video
starts a GOP at most every 15 or 18 frames, so a still that lasts 10 s is ten seconds
of video, not one frame. A card still (the sea background's card) looped for the 14 s
of its sound, as a menu VOB with AC-3 at 96 kbit/s, P-frames only between I-frames:

| Quantiser of the repeated still | PAL | NTSC |
|---|---:|---:|
| 2 (the stills' own) | 169 KB/s (1.35 Mbit/s) | 155 KB/s |
| 4 | 103 KB/s | 99 KB/s |
| 8 | 72 KB/s | 68 KB/s |
| One still (today's menu) | 62 KB, once | |

Of these, the audio is 12 KB/s. The cheaper way, one I-frame and then VOBUs with
sound and no video, would cost the still plus the sound (about 13 KB/s), but players'
handling of VOBUs without video is not known to us and would have to be tried.

The trial: `MuxedVob::mux_held` muxes one I-frame and then VOBUs of sound only, about
0.5 s each, and `linking-disc debug sound-trial` writes a small disc of them
([authoring.md › The native motion VOB muxer](authoring.md#the-native-motion-vob-muxer)).
Results so far:

| Player | Result |
|---|---|
| libdvdnav 6.1 (tests, and the trial disc by hand) | Passes: every NAV pack read with its buttons, VOBU times following each other for the sound's length (20.0 s on the trial disc), a button pressed during the sound taken, the cell's still and post command after it |
| ffmpeg / ffprobe | Passes: one picture and every audio frame decoded, the sound's whole length |
| mpv 0.40 | Passes as far as it goes: the VOB alone plays the first picture and then all 20.0 s of the sound; `dvdnav://` plays the menu cell's NAV packs with no gap in the sound (mpv has no menus, so buttons are not tried) |
| VLC (the trial disc, played by hand) | Passes: the sound plays through with no gaps, the still stays, and the buttons can be moved and pressed during the sound and after it |
| A hardware player | Not tried: none is at hand; the risk that one stops or skips at VOBUs without video is accepted |

On these results the build holds every still look's background sound this way (below).

## Carrying them to the disc

### What the DVD allows

| Limit | Value | Bearing |
|---|---|---|
| Titles on a disc | 99 | Too few for clips (over 200 with variants); enough for the sequences, fly-bys and endings |
| Program chains in a menu domain | 32,767 by `LinkPGCN`; 1,024 natively, 98 with dvdauthor ([dvd-limits.md](dvd-limits.md#limits)) | A clip played from a menu can be a menu program chain of its own, in the same titleset |
| Cells in a program chain | 255 | Ample for a clip or a chain of clips |
| A titleset's menu VOBs | One file, at most 1 GiB | Motion in menus counts against it; each titleset holds 1,024 menus natively |
| Audio streams | One in a menu domain, eight in a title | Menus' sound is one format per titleset (today AC-3 stereo silence) |
| GOP | 15 frames PAL, 18 NTSC; VOBU 0.4–1 s | The cost of any picture that lasts (above) |
| Rates | 9.8 Mbit/s video, 10.08 Mbit/s in all | No sample comes near |

Menus can be motion menus: a menu program chain plays cells of video and sound, with
its buttons live in every VOBU, and its post commands can jump on, or its last cell
can hold its last picture (still time). So every in-game clip can stay in the menu
domain, beside the scene it belongs to, and the title domain is kept for the few
full-screen sequences.

### Inline animations

| Option | How | Bytes (PAL) | Program chains |
|---|---|---:|---:|
| I0. Leave out | The cards show their stills (today) | 0 | 0 |
| I1. Clips as menu chains | A button jumps to a menu chain that plays the composited clip and ends on the new look, then jumps to that look's menu (or holds it with the look's buttons, one chain per look variant). Book panels and loops become motion menus: the menu's own cell is the loop. The maze's 36 moves are shared, dispatched by register to the next position | 0.58–1.42 GB for all movies | about 140–280 more, by variants |
| I2. Clips as titles | As I1 with titles | the same | over 99: not possible for all |

I1 is the only option that carries the movies. Its range is the quantiser (6 or 3)
and how many look variants a clip must be composited over: once for one-shots and
story, 2–3 times for book panels, 2–5 times for loops (low/high). Full-screen
sequences (the opening and the fly-bys) can be titles or menu chains alike.

### Effects

| Option | How | Bytes | Program chains |
|---|---|---:|---:|
| E0. None | | 0 | 0 |
| E1. Effect chains | A click that plays a sound jumps to a short chain: the card's still with the sound (1.2 s on average), then on as before. 427 places | 0.05–0.17 GB | 430–850 |

With dvdauthor's limits (98 menus per titleset, 89 titlesets in use) E1's chains
would need 5 to 9 more titlesets and could pass the 99; natively they fit.

The native build does E1 ([lowering.md › Click sounds](lowering.md#click-sounds)): a
click's sounds are clips of the look they are heard over, or are mixed into the movie
the click plays. On the PAL build of the whole game 2,485 buttons play them, and the
disc grew by 94 MB, from 1.31 to 1.40 GB; it has 10,952 menus in 18 titlesets.

### Background sound

| Option | How | Bytes (PAL) |
|---|---|---:|
| A0. None | Menus stay silent (stills-only builds) | 0 |
| A1. A loop in every menu | Each of the 6,202 game menus plays its background sound, cut to 5 or 10 s and looped, over its still repeated | 1.85 GB (5 s, q8), 4.07 GB (10 s, q8), 10.1 GB (10 s, q2) |
| A2. Sound without video | As A1, with one I-frame and then VOBUs of sound only (built) | 0.78 GB (10 s), 1.56 GB (20 s); built: 0.91 GB (10 s) |
| A3. Music cues | Only the menus of the 61 cards that start music (about 284 menus) play 10 s of it, as A1 | 0.19 GB |

A1 changes no counts of menus or chains, but its VOBs grow: at 10 s and q8 a
titleset of 1,024 menus is 0.73 GB, under the 1 GiB of a titleset's menu VOBs; at q2
it is 1.7 GB, and titlesets would have to be smaller. Each menu's loop restarts when
the menu is entered again (also from the pause menu), and a loop cannot continue
across cards as the game's does. NTSC is about 4 % less in each.

The native build does A3 ([lowering.md › Music cues](lowering.md#music-cues)), and
more faithfully than the estimate: a card's music plays as play arrives with other
music playing, or none, as the game starts it, not each time a menu is entered; a game
variable holds the music playing. Each cue is the music's first 10 s, faded out over
its last 2 s, held over the look at the movies' quantiser (4), or with the movies
that loop on the look, with the look's buttons live; the look's menu follows when it
ends. All 60 cards that start music by their sound field have their cues (92 looks,
33 pieces of music). The music that 9 hotspots start (opcode 30) is not played.

It also does A2, after the trial (above): every still look holds the background sound
playing while it is shown, 10 s of it in VOBUs of sound only under the look's still,
played once each time the look's menu is shown, with its buttons live, and then the still
stays, silent ([lowering.md › Background sound](lowering.md#background-sound)). The
choices:

- **10 s, once, then silence.** 10 s is the length the estimate took, and the disc's
  room allows it. Played once rather than looped, as a loop would show the menu again
  and select its first button again each time; a short sound is played over and over
  to fill the 10 s, as the game loops it; the last 2 s fade out.
- **The sound playing**, not only the card's own: a card that leaves the sound holds
  the one started fewest moves before on the ways in, and a card that stops it holds
  none (on Myst Island most of the close-ups of the machines whose cards stop it).
- **Music** starts with its cue as before; a look under music holds the 10 s after the
  cue, so arriving plays the music's first 20 s and each later look of the same music
  its second 10 s. Starting it again from its start on every card would be heard as the
  music beginning again and again.
- **Not held**: under a look in motion (its motion plays its movies' own sound), and on
  a disc of stills (`--stills-only`, and the dvdauthor backend), which stays silent. The
  maze runner's cockpit stops the sound; the sound the engine plays in it after the
  first move forward is not known (the engine's code is not at hand), so it is not
  played.

## Size budget

The whole disc: the current image (Phase 3: 0.39 GB PAL, 0.36 GB NTSC) plus each
option. Ranges run from quantiser 6 and few variants to quantiser 3 and many; movie
sound AC-3 mono at 128 kbit/s; 5 % for the program stream. Percentages are of DVD-5
(of DVD-9 for the upper end).

| Option | PAL GB | NTSC GB | DVD-5 | DVD-9 |
|---|---:|---:|---|---|
| Stills only (today) | 0.39 | 0.36 | 8 % | 5 % |
| I1: every movie | 0.97–1.81 | 0.90–1.70 | 21–39 % | 21 % |
| I1 + E1 | 1.02–1.99 | 0.96–1.87 | 22–42 % | 23 % |
| I1 + E1 + A3 music cues | 1.21–2.17 | 1.13–2.05 | 26–46 % | 25 % |
| I1 + E1 + A2, 10 s | 1.80–2.77 | 1.74–2.65 | 38–59 % | 32 % |
| I1 + E1 + A2, 20 s | 2.58–3.55 | 2.52–3.44 | 55–76 % | 42 % |
| I1 + E1 + A1, 5 s at q8 | 2.87–3.84 | 2.74–3.65 | 61–82 % | 45 % |
| I1 + E1 + A1, 10 s at q8 | 5.09–6.05 | 4.84–5.76 | over | 71 % |
| I1 + E1 + A1, 10 s at q2 | 11.13–12.10 | 10.25–11.16 | over | over |

Every movie fits a DVD-5 with room to spare in both standards, at either quantiser.
Only background sound in every menu decides the medium: it fits a DVD-5 if it has no
video of its own (A2, if players accept it) or is short and coarse (A1 at 5 s and q8);
looping 10 s of picture behind every menu needs a DVD-9.

The estimate leaves out the variants that a clip's region may differ by beyond those
counted, the save-code screens' growth (none expected), and a second set of stills if
motion menus are coded at another quantiser than the stills; none of them is near the
headroom.

### The built disc

`build` measures the disc and fails if it does not fit a DVD-5
([authoring.md › The size check and report](authoring.md#the-size-check-and-report)).
The native build of the whole game, with every movie, the clicks' sounds, the music
cues and the background sound held under every still look (I1 + E1 + A3 + A2), in MB
(sound is every pack of sound, each still menu's frame of silence included; the disc's
own is its title, pause and save-code screens, the titles' VOBs, and the IFOs, BUPs and
file system as "other"):

| Age | PAL stills | PAL clips | PAL sound | PAL total | NTSC stills | NTSC clips | NTSC sound | NTSC total |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| Myst Island | 335.4 | 611.9 | 471.8 | 1,419.0 | 306.6 | 585.7 | 516.6 | 1,408.9 |
| Stoneship | 44.3 | 53.2 | 72.0 | 169.4 | 40.4 | 50.4 | 78.9 | 169.7 |
| Mechanical | 38.1 | 74.8 | 66.4 | 179.3 | 34.8 | 71.0 | 72.8 | 178.6 |
| Selenitic | 71.2 | 188.4 | 112.3 | 371.8 | 64.8 | 179.3 | 121.7 | 365.8 |
| Channelwood | 73.1 | 90.1 | 102.1 | 265.3 | 66.6 | 84.2 | 112.3 | 263.1 |
| D'ni | 3.2 | 109.9 | 12.9 | 126.0 | 2.9 | 103.6 | 13.4 | 119.9 |
| The disc's own (other 15.2) | 9.9 | 0 | 0.6 | 25.7 | 9.0 | 0 | 0.6 | 24.8 |
| **Image** | 575.1 | 1,128.3 | 838.0 | **2,556.6** | 525.2 | 1,074.2 | 916.3 | **2,530.8** |

The image takes 54.4 % of a DVD-5 in PAL and 53.8 % in NTSC. Before the background
sound it was 1,643.7 and 1,549.3 MB (35.0 and 33.0 %); the sound adds 0.91 and 0.98 GB,
more than the 0.78 GB estimated: of the 15,182 menus, 4,247 hold a sound (the others
are cues, chains of clips, looks in motion and silent looks), and each holds 10 s in
VOBUs of 0.5 s, each with its NAV pack, which the report counts with the still
(stills grow by 174 and 165 MB), and its packs of sound (sound grows by 724 and
802 MB). Clips
grow by 15 MB as the menus fill 23 titlesets in place of 22, so that more clips are in
two titlesets. The largest titleset menu VOB is 190.4 MB (PAL; 189.6 NTSC) of the
1 GiB allowed: the compiler counts each held sound's bytes when it fills titlesets
([dvd-limits.md › Limits](dvd-limits.md#limits)).
