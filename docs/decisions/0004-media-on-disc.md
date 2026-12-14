# 0004: Movies and sound on the disc

- **Status:** proposed, awaiting the user's choice (questions at the end)
- **Date:** 2026-12-14
- **Affects:** `ld-media` (movie and sound encoding), `ld-ir` and `ld-compile` (scenes
  that play clips), `ld-dvd` (motion VOBs, menu audio), `ld-myst` (lowering of movie
  hotspots and media handlers), `ld-vm` (playing through clips)

## Context

The disc holds stills only: 0.39 GB (PAL) and 0.36 GB (NTSC) in 6,500 menus over 7
titlesets. The game has 202 movies (4,058 s) and 472 sounds (3,787 s). Goal G5 asks for
a single-layer DVD-5 (4.70 GB) if possible. The Phase 2 estimate, with movies
re-encoded full frame at 4 to 6 Mbit/s, put movies at 2.2 to 3.2 GB, and decision 0003
found that an ambient loop in every menu would not fit. [media.md](../media.md)
measures what each movie and sound is for and what it costs.

## Findings

- **Uses.** Of the 4,058 movie seconds, 2,349 are story (the brothers' messages,
  Atrus, the recordings), all inside a region of a card; 615 the Selenitic maze's
  moves; 338 loops; 272 one-shot rides, doors and the like; 230 linking-book panels;
  60 scrubbed or simulated by the engine; only 192 full screen (the opening and five
  fly-bys). 85 % of the sound is background sound (140 sounds, 45 of them music);
  effects on clicks are 427 places, 1.1 s on average.
- **Composites are cheap.** A movie composited over its card's still costs 0.5–2
  Mbit/s at quantiser 3 and 0.45–1.2 at quantiser 6, mostly the still coded again at
  each GOP; even at the encoder's best quantiser none passes 2.2 Mbit/s, so a target
  bitrate does not control them. The fly-bys, the only full-frame motion, are
  2.4 Mbit/s at quantiser 6 and 4.7 at 3. Every movie, once, with its sound: 0.58 to
  1.42 GB per standard.
- **Sound needs a picture.** A menu carries its sound in its own VOB, and a still that
  lasts must be coded as video, a GOP at most every 15 or 18 frames: 72 KB/s at
  quantiser 8, 169 KB/s at the stills' quantiser 2, against 12 KB/s for the AC-3
  itself. A loop of background sound in each of the 6,202 game menus costs 1.85 GB
  (5 s, q8) to 10.1 GB (10 s, q2). Sound-only VOBUs after a single I-frame would cost
  0.78 GB for 10 s, if players accept them (untried).
- **AC-3 is the one shared format.** LPCM is allowed in both standards but 6 to 12
  times larger; MP2 is allowed alone only in PAL. AC-3 mono at 128 kbit/s keeps the
  22 kHz sounds at 42–51 dB SNR.
- **Determinism holds.** Every trial encode, video and audio, gave the same bytes
  twice, single-threaded and bitexact.
- **Limits.** 99 titles cannot hold the clips; menu program chains can (1,024 per
  titleset natively), and motion menus keep their buttons live. dvdauthor's 98 menus
  per titleset with 89 titlesets in use leaves room for the clips' chains but perhaps
  not for an effect chain per click.
- **Positions.** The 100 movies that handlers play have no position in the archives;
  they have to be found and kept as facts.

## Options

| | Inline animations | Effects | Background sound | PAL GB | NTSC GB | Medium |
|---|---|---|---|---:|---:|---|
| A | Every movie as menu chains | none | none | 0.97–1.81 | 0.90–1.70 | DVD-5 |
| B | as A | a short chain per click | none | 1.02–1.99 | 0.96–1.87 | DVD-5 |
| C | as A | as B | 10 s of music on the cards that start it | 1.21–2.17 | 1.13–2.05 | DVD-5 |
| D | as A | as B | 10 s of sound-only VOBUs in every menu (after a player trial) | 1.80–2.77 | 1.74–2.65 | DVD-5 |
| E | as A | as B | 5 s loop over the still in every menu, q8 | 2.87–3.84 | 2.74–3.65 | DVD-5 |
| F | as A | as B | 10 s loop over the still in every menu, q8 | 5.09–6.05 | 4.84–5.76 | DVD-9 |

Ranges run from quantiser 6 with few look variants to quantiser 3 with many.
Leaving movies out is not an option worth having: they are the story, and they fit.

## Proposal

1. **DVD-5 in both standards.** Every option but F fits with half the disc or more to
   spare.
2. **Every movie is carried** (option A), composited over the look of the card it
   plays on, at a constant quantiser (4 proposed, between the two measured; the
   9 Mbit/s cap stays), frame rates converted by duplicating and dropping frames by
   timestamp. Clips are menu program chains beside their scene: one-shot clips end on
   the new look and go on to its menu; book panels and loops are motion menus; the
   maze's 36 moves are shared chains dispatched by register; long story clips have a
   button so that Enter skips them. The opening and the fly-bys are menu chains too,
   so the title domain stays as it is.
3. **Effects and linking sounds as short chains** (option B), natively; with dvdauthor
   they are dropped if its titlesets run out.
4. **Background sound: music cues now** (option C), and a player trial of sound-only
   VOBUs; if the trial passes on the test players, every menu gets 10 s of its
   background sound that way (option D), still on a DVD-5. Looping picture behind
   every menu (E, F) is not proposed: it costs a third to two thirds of the disc for a
   sound that restarts on every card.
5. **Audio:** AC-3 at 48 kHz, mono at 128 kbit/s for sounds and the mono movies,
   encoded once and shared by both standards; the menu domain's single stream format
   becomes mono, the silent frame with it.
6. **Positions of handler movies** are found by matching each movie's frames against
   its card's still and committed as a small table of facts, as the maze's table is.

## Questions for the user

1. Background sound: none, music cues only (C), sound in every menu if the player
   trial passes (D), or a DVD-9 with looping picture (F)?
2. Quantiser for movies: 3 (best, up to 1.4 GB of movies), 6 (0.6 GB, Cinepak's own
   blocks dominate either way) or 4?
3. Effects on clicks (B): wanted? They add 430 to 850 menu chains and can push the
   dvdauthor backend past 99 titlesets.
4. Should the dvdauthor backend keep parity for movies and sound, or stop at the
   stills (the native writer being the build's)?
5. Loops (windmills, water, gulls, Atrus at his desk): motion menus, or stills as now?
6. The fly-bys: the original's trigger is not in the archives. Play each on linking
   into its age, or leave them out?
7. The scrubbed and simulated movies (fortress simulator, Achenar's hologram, the
   elevator's cog, the orbs, the generator's handle, the bird crank): a short clip per
   step of the remote's redesign, or stills?

## Consequences

- Phase 4's issues follow from the answers: encoding movies and sounds, motion VOBs in
  the native muxer, clip scenes in the IR, compiler and `ld-vm`, the lowering of each
  kind of movie, sound, a size check in the build, and the report.
- The native muxer gains VOBs of many VOBUs (video, audio, NAV packs with buttons in
  each), and the address maps and cell times that go with them.
- `verify` gains the encoded movies and sounds as stages; their hashes stay per
  architecture, as the stills' do.
