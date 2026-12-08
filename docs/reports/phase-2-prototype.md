# Phase 2 prototype: playback and size budget

Phase 2 builds Myst Island as a stills-only walkthrough DVD, to check the resolution,
the button layout and the size budget before state, puzzles and media are added. This
report records what was measured on the PAL and NTSC images, what could be played
automatically, the defects found, and what it means for the later phases.

The PAL image has been played by hand in VLC; overall playback looked good. The other
checks that need a person in front of a screen (NTSC in VLC and a hardware player) have
not been done yet. Their sections are marked **TO DO (manual)**.

Only numbers and descriptions are recorded here: no screenshots, frames or dumps of the
disc, which would be derived from the game.

## What was tested

| | PAL | NTSC |
|---|---|---|
| Command | `linking-disc build --standard pal` | `linking-disc build --standard ntsc` |
| Input | `myst-me-win-1999`, verified | same |
| Pipeline version | `0.1.0+g2105883cdfd6` | same |
| Tools | the pinned ffmpeg 7.1.5, dvdauthor/spumux 0.7.2, genisoimage 1.1.11 | same |
| Disc | 239 menus in 3 titlesets, 799 buttons | same |
| Image | 18,890,752 bytes | 17,094,656 bytes |
| Image SHA-256 | `e57f0f5b…5e06` | `ae468c8d…91e5` |

Both builds were on aarch64. The image hashes are the ones recorded for that
architecture in `expected-hashes.tsv`.

## Players

### Structure (lsdvd, libdvdread 6.1.3)

Both images open without errors. `lsdvd` sees the volume `LINKING_DISC` and three
titles, one per titleset: each the short placeholder title dvdauthor requires (one
frame, 0.040 s PAL or 0.033 s NTSC), 720×576 at 25 fps or 720×480 at 29.97 fps, 4:3,
with one AC-3 stereo 48 kHz stream. lsdvd shows no language for the audio stream,
because none is set.

### mpv 0.40.0 (libdvdnav 6.1.1): menus not supported

mpv no longer supports DVD menus (its manual: "DVD menus are not supported"); `dvd://`
plays titles only. Run headless (`--vo=image --ao=null`) on either image, it opens the
disc through libdvdnav, lists the three placeholder titles and decodes title 1 (the
still of the first menu of titleset 1, without highlights), then ends. Nothing more can
be learnt from mpv about a disc that is all menus. mpv is therefore no longer a useful
spot-check player for this project.

### libdvdnav 6.1.1, driven directly: every menu and button works

To play the menus without a person, a small test program was written against libdvdnav
(the navigation library VLC and mpv both use). It opens the image, runs first play, and
at every still menu it reports the domain, titleset and program chain, the selected
button and every button's rectangle and arrow links from the NAV pack, then presses the
next remote key from a script (Up, Down, Left, Right, Enter, Title, Menu, Return, or
"activate button *n*"). It can also save the menu's video and subpicture packets, so
that a frame can be decoded with the highlight drawn as a player draws it: the
subpicture's run-length bitmap with the NAV pack's highlight colours and contrast
applied inside the selected button's rectangle.

Results, identical for PAL and NTSC:

| Check | Result |
|---|---|
| First play | Shows titleset 1, menu 19 (scene 4134), the entry scene, with its default button selected |
| The 239 shortest key sequences from `ld-vm` (below), replayed key by key | All 239 end on the expected titleset and menu; 3,442 stills shown in all, with no stop, error or wait |
| On arrival, the menu's buttons in the NAV pack | Same count, rectangles and Up/Down/Left/Right links as the compiled program, for all 239 menus |
| Default button after a jump | The compiled default button on every menu |
| Every button activated (799) | Each jumps to the compiled target menu, including the 107 buttons that jump to another titleset through dvdauthor's jumppad, and selects that menu's default button |
| Title and Menu keys, tested on the first and last menu of each titleset | Both go to the entry scene |
| Return (libdvdnav's "go up") | Does nothing, as `ld-vm` models it |
| libdvdnav's menu "escape" (the resume/menu toggle some front ends bind to a key) | Goes to the entry scene, as there is no title to resume |
| Subpicture | One forced subpicture covering the picture area (0–719 × 48–527 PAL, 0–719 × 40–439 NTSC); normal state fully transparent; highlight colours gold outline, black bands and white glyph, select colours white outline and gold glyph, all opaque, as designed |

Frames of five menus (PAL and NTSC) were decoded and inspected with the highlight
applied and every button rectangle outlined:

- The picture fills the full width with black bars above and below, as designed; the
  aspect looked right once the frame was scaled by the standard's pixel aspect.
- Every highlight outline sits exactly on its button rectangle, and no offset or scale
  error between the picture and the rectangles was visible in either standard.
- Where a small button lies inside a larger one, the small one shows its own outline
  and the larger one loses its glyph, as designed.
- Thin "turn" buttons along the left or right edge of the frame have no room for a
  glyph, and their outline falls at the very edge of the picture (see Defects).

### VLC: PAL played, NTSC TO DO (manual)

Play both images in VLC (which uses libdvdnav with menus). Use the shortest key
sequences as the script.

| | PAL | NTSC |
|---|---|---|
| VLC version, OS | Not recorded | |
| Disc opens on the entry scene | Yes | |
| Arrow keys and Enter behave as the key sequences expect | Yes | |
| Highlight visible and on the right button | Yes | |
| Time from Enter to the next still (same titleset / other titleset) | Not measured; no delay noted | |
| Title, Menu and Return keys | Not checked | |
| Anything else | A switch near the start cannot be flipped: selecting it turns left instead (see below) | |

### Hardware player: TO DO (manual)

Burn or load the image on a set-top player if one is available, and fill in one column
per player.

| | Player 1 | Player 2 |
|---|---|---|
| Make, model, standard of the TV | | |
| Disc loads and shows the entry scene | | |
| Highlights visible, including thin buttons at the screen edges | | |
| Overscan: is any button cut off by the TV | | |
| Time from Enter to the next still (same titleset / other titleset) | | |
| Remote keys: Title, Menu, Return | | |
| Still quality on a TV (blocking, flicker on fine detail) | | |
| Anything else | | |

## The test script: `ld-vm` shortest paths

`ld-vm` gives, for every menu, the shortest key sequence from first play that shows it.
For Myst Island they are the same for both standards: 239 sequences, 13.4 keys on
average and 28 at most. No command prints them yet: they come from
`Report::paths_text()` (one line per menu, such as
`titleset 1 menu 5 (scene 4022): Enter Enter`), and the ignored test
`ld-vm/tests/real_check.rs`, which computes them, prints only the statistics.

A few to start a manual session with (PAL and NTSC):

| Menu | Keys |
|---|---|
| titleset 1 menu 19 (scene 4134), the entry | (first play) |
| titleset 1 menu 5 (scene 4022) | Enter Enter |
| titleset 1 menu 20 (scene 4138) | Left Left Enter |
| titleset 1 menu 1 (scene 4001) | Left Left Enter Enter Up Enter Left Enter Up Enter Left Enter Up Enter |

## Defects

1. **Button rectangles in the NAV packs end one pixel too far.** The spumux control file
   gives each button's right and bottom edge as exclusive coordinates (`x1`, `y1`), and
   spumux copies them unchanged into the NAV pack, whose end coordinates are inclusive
   (libdvdnav, for one, treats them so). Every highlight area is therefore one pixel
   wider and taller than its button, and the 247 buttons (of 799) that reach the right
   edge of the frame end at column 720, outside the 0–719 frame. Software players
   tolerate it; a strict hardware player might not. Same in both standards.
2. **Thin buttons at the frame edges.** 9 buttons have less than 16 pixels of their
   width inside the 5 % action-safe area (columns 36–684); 8 of them are strips at most
   40 pixels wide against the left or right edge of the frame. 5 are full-height turn
   buttons, 4 small `forward` buttons. Their rectangles are the original hotspots,
   which hug the image edge. On a TV that overscans, their highlight may be cut off or
   invisible, and they are too narrow for the direction glyph. Same in both standards
   (the rectangles are mapped from the same source rectangles).
3. **The entry scene lacks its obvious forward move.** The entry scene's hotspot that
   leads along the path ahead goes to card 4143, which the lowering leaves out as a
   dead end (every hotspot leaving it runs an age handler whose effect is not known).
   The first menu the player sees therefore has no button for the most natural move,
   and its default button is another `forward` button. The cause was already known
   ([lowering.md › Myst Island](../lowering.md#myst-island)); playback shows it is
   visible on the very first screen.
4. **The test script cannot be printed.** No command writes the `ld-vm` shortest key
   sequences, which a manual test needs; they had to be taken from the library.

No defect was found in navigation: libdvdnav and `ld-vm` agree on every menu, button,
link and jump.

Seen in playback, and expected in a prototype without state: **switches cannot be
flipped.** On a scene near the start, a switch that the player would expect to select
and flip has no button, because hotspots that run an action (rather than go to a card)
are left out of the lowering. The nearest button there is the turn-left strip at the
left of the picture, so pressing towards the switch turns left instead. Switches need
buttons, and the state they change, before the island plays as the game does.

## Sizes

### Measured: Myst Island

236 distinct stills, MPEG-2 I-frames at the fixed quantiser 2:

| | PAL | NTSC |
|---|---:|---:|
| Average still | 58,943 bytes | 53,000 bytes |
| Smallest still | 15,594 bytes | 14,078 bytes |
| Largest still | 126,375 bytes | 112,872 bytes |
| All stills | 13,910,671 bytes | 12,508,005 bytes |
| Menu VOBs (`VTS_0n_0.VOB`, 239 menus) | 17,522,688 bytes | 15,740,928 bytes |
| Average menu VOB | 73,317 bytes | 65,862 bytes |
| Menu VOBs less the stills, per menu (subpicture, AC-3 silence, NAV packs, padding) | 15,113 bytes | 13,527 bytes |
| Placeholder titles (`VTS_0n_1.VOB`) | 149,504 bytes | 135,168 bytes |
| IFOs and BUPs | 286,720 bytes | 286,720 bytes |
| `VIDEO_TS` | 17,958,912 bytes | 16,162,816 bytes |
| Disc image | 18,890,752 bytes | 17,094,656 bytes |

The whole Myst Island walkthrough is 0.4 % of a DVD-5 (4.7 GB = 4.7 × 10⁹ bytes).
Every menu costs about 15 KB more than its still. In the entry scene's menu, of
73,728 bytes, the subpicture is about 8 KB (it covers the whole picture area), padding
about 4 KB, the NAV pack 2 KB and the AC-3 silence under 1 KB.

### Extrapolated: the whole game with movies

Method: menus are costed at the measured average menu VOB above; movies, sounds and
counts come from the inventory ([inventory.md](../inventory.md)). GB is 10⁹ bytes.

| Part | Basis | Low | Middle | High |
|---|---|---:|---:|---:|
| Menus | 1,331 menus (one per card) / 1,631 (one per full-frame card image) / 3,262 (twice that, for state variants) | 1,331 | 1,631 | 3,262 |
| … PAL | × 73,317 bytes | 0.10 GB | 0.12 GB | 0.24 GB |
| … NTSC | × 65,862 bytes | 0.09 GB | 0.11 GB | 0.21 GB |
| Movies | 4,057 s re-encoded full frame at 4 / 5 / 6 Mbit/s video, plus AC-3 at 192 kbit/s, plus 2 % for program-stream packing | 2.17 GB | 2.69 GB | 3.20 GB |
| Sounds | 63 min of sound as AC-3 at 192 kbit/s, stored once | 0.09 GB | 0.09 GB | 0.09 GB |
| Ambient loops | none / none / a 10 s AC-3 loop on each of 1,631 menus | 0 | 0 | 0.39 GB |
| **Total, PAL** | | **2.36 GB (50 %)** | **2.90 GB (62 %)** | **3.92 GB (83 %)** |
| **Total, NTSC** | | **2.35 GB (50 %)** | **2.88 GB (61 %)** | **3.90 GB (83 %)** |

Assumptions to be replaced by measurements in later phases:

- Movie bitrates are not measured. The movies are small, low-frame-rate clips scaled up,
  so they may need less than 4 Mbit/s; inline animations composited over a card still
  are full-frame, but last as long as the clip.
- Movies are counted once. An animation that must be rendered over several card
  variants is counted once per variant in reality.
- State variants are a guess (×2 in the high case); the reachable-variant count is not
  known yet.
- IFOs, save-code screens, keypad menus and the image's file system add a few MB.

Movies are 80–93 % of the total. Even in the high case there is room left: with
6 Mbit/s movies and a loop on every menu, nearly 14,000 menus of the measured size
would still fit on a DVD-5. The game fits on a DVD-5 in both standards on these numbers;
DVD-9 should not be needed.

## Adjacency quality

### Measured automatically

From the compiled program (the same in both standards) and the libdvdnav run:

| | |
|---|---:|
| Menus / buttons / arrow links (4 per button) | 239 / 799 / 3,196 |
| Arrow presses that stay on the same button | 1,918 (60 %) |
| Menus with a single button | 30 |
| Button pairs whose rectangles overlap | 313, in 139 menus |
| Default button is a `forward` button | 210 of the 210 menus that have one |
| Menus with a turn-left button | 180; Left from the default button selects one in 149, more Left presses in 23 more, other keys needed in 8 |
| Menus with a turn-right button | 182; Right from the default button selects one in 139, more Right presses in 33 more, other keys needed in 10 |

The layout uses the button centres only, not what a button does, so in about a fifth
of the menus a turn is not one press of the matching arrow away. Most arrow presses
change nothing, since menus have few buttons (8 at most).

### Cards where arrow navigation feels wrong

Filled in while playing; each row becomes an entry in
`overrides/adjacency/myst.json` ([adjacency.md](../adjacency.md#overrides)).

None were noted in the PAL image in VLC. The one surprise, a switch that turns left
when selected, is not an arrow-layout problem: the switch has no button at all (see
Defects).

| Scene | Button | Key | Went to | Expected | Note |
|---|---|---|---|---|---|
| | | | | | |

### Highlight visibility and still quality: PAL played, NTSC TO DO (manual)

The PAL image in VLC looked good overall; no problem with highlights or stills was
noted.

| | PAL | NTSC |
|---|---|---|
| Highlight outline visible on light stills | No problem noted | |
| Highlight outline visible on dark stills | No problem noted | |
| Direction glyphs understandable | No problem noted | |
| Still quality at quantiser 2 (any visible artefacts) | No problem noted | |
| Overlapping buttons confusing | No problem noted | |

## Recommendations for Phases 3–5

- **Phase 3 (state and puzzles):** give action hotspots such as switches their own
  buttons; in playback their absence is the most noticeable gap, as the nearest
  navigation button takes the press instead. The size budget leaves room for many more stills:
  menus could grow tenfold before the disc is at risk. The tighter limit is dvdauthor's
  menu count, 39 titlesets of 98 menus (3,822 menus, less the save-code and keypad
  menus), which the reachable-variant count should be compared against as soon as it
  is known. Make the arrow-key layout aware of button hints (Left and Right prefer turn
  buttons) before writing overrides by hand: in about a fifth of the menus a turn is
  not one press of the matching arrow away.
- **Phase 4 (media):** movies decide the budget. Measure the bitrate the clips need
  rather than assuming 4–6 Mbit/s; on these numbers DVD-5 holds the game with ambient
  loops on every menu, so the DVD-5 or DVD-9 decision can wait for the measured movie
  sizes but is unlikely to go to DVD-9.
- **Phase 5 (native backends):** write inclusive end coordinates in the native NAV
  packs (the defect above), and keep the subpicture only as large as the buttons need
  if per-menu size matters. A native writer also lifts the 3,822-menu limit. Spot
  checks against a real navigation engine should use libdvdnav driven by a program,
  as here, since mpv cannot play menus: such a harness can replay every `ld-vm`
  sequence and compare the NAV packs with the compiled program, for the dvdauthor and
  native backends alike.
- **Phase 6 (hardening):** the manual checks above remain the only test of overscan,
  highlight visibility and still quality on a TV.
