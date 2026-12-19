# Phase 4: movies and sound

Phase 4 puts the game's movies and sounds on the disc, as [decision
0004](../decisions/0004-media-on-disc.md) chose: every movie as clips in the menu
program, composited over the card it plays on; the sounds of clicks as short chains;
the music as cues; and, after a player trial, the background sound held under every
still look in VOBUs of sound only. This report records what plays where and what does
not, what it costs on a single-layer DVD in each standard, how long the build takes,
the walkthrough and parity runs with the clips in, the recorded hashes, and what was
found on the way.

Only numbers and descriptions are recorded here: no frames, sounds, dumps or key
scripts, which would be derived from the game.

## What was tested

| | PAL | NTSC |
|---|---|---|
| Commands | `linking-disc build --standard pal` from the work cache, and `linking-disc verify` from an empty one | the same with `ntsc` |
| Pipeline version | `0.1.0+gae0e91a88fd5` | same |
| Input | `myst-me-win-1999`, verified | same |
| Tools | the pinned ffmpeg 7.1.5 and genisoimage 1.1.11 | same |
| Backend | native (`Limits::NATIVE`) | same |
| Machine | aarch64, 8 CPUs, 11 GB of memory | same |
| Disc | 1,434 scenes, 147 variables, 6 checkpoints; 15,182 menus in 23 titlesets | same |
| Stills | 3,851, 210,326,427 bytes | 3,851, 188,910,446 bytes |
| Clips and held sounds | 2,097 clips and 119 sounds, 965,024,624 bytes | 2,097 clips and 119 sounds, 921,439,192 bytes |
| Image | 2,556,567,552 bytes, 54.4 % of a DVD-5 | 2,530,766,848 bytes, 53.8 % |
| Image SHA-256 | `381cb64d…58bd5ac` | `bb994994…a5c7ec` |
| Hashes | every stage as recorded in `expected-hashes.tsv` | same |

Both builds were on aarch64, with the hashes recorded for that architecture. The
walkthrough and the backend parity tests were run at the same commit (below).

## What plays where

Everything is in the menu domain, beside the scene it belongs to
([dvd-limits.md › Clips in the menu program](../dvd-limits.md#clips-in-the-menu-program)):
a clip is a cell of a menu program chain, composited over the look of the card it plays
on at quantiser 4, with its sound as AC-3 mono at 128 kbit/s; the title domain is as it
was. A chain of clips holds the look's buttons where it is a look's, and a chain with a
clip longer than 10 s has one button that skips it. The native backend only: the
dvdauthor backend still builds the stills-only disc, and refuses clips and held sounds
([decision 0004](../decisions/0004-media-on-disc.md), point 4).

### Movies

Of the game's 202 movies, 193 play on the disc:

| Kind | Played / movies | How the disc plays them |
|---|---:|---|
| Sequence | 3 / 3 | The opening, on first play: the publisher's and developer's logos and the intro, each in the middle of a black card, then the opening book's panel; Enter skips the rest |
| Fly-by | 5 / 5 | On every link into its age, after the age's linking sound over black; Enter skips it. D'ni has none |
| Story | 31 / 31 | Each where and by the state the game plays it: the brothers' books loop the message of their page count as the look's motion, the trapped endings loop the freed brother's last one; the green book plays Atrus's message on arrival (the long one first, the short one after) and loops its end; the imager's recording, Channelwood's monitor and hologram by a button; Atrus in D'ni on entering his room, the page given or not, then his return |
| Book panel | 9 / 10 | A linking book's panel loops as its look's motion while the book is open; the opening book's in the opening |
| One-shot | 46 / 47 | Played by the hotspot's buttons and ending on the look the press leaves: rides, doors, stairs, bridges, the fireplace, the bookcase, the imager's pictures, the chest and key, the snake box; movies of two moves played by halves, and two backwards; the clock tower's gears composited (below). Selenitic's two fires loop, as their words say |
| Loop | 57 / 58 | As the motion of the looks they are shown on, by the state that shows them: Channelwood's windmills and pipes, the fountain, the water, the gulls one after another, the cabin boiler's fire, Atrus seen from afar in D'ni; several on one look as one clip of all of them. The garden's butterflies play on every arrival at their card |
| Maze | 33 / 36 | The maze runner's moves in the cockpit's window, by the engine's table read from its code; after a move forward or back the hint sound of the place arrived at. The engine's table never plays the other three |
| Continuous | 9 / 12 | A clip per step of each redesign: the fortress gears to the next direction, the elevator's cog running down, the bird's crank and song, the simulator's start-up, Achenar's hologram rising and sinking, the generator's handle, the orbs |

**Clips, chains and looks.** At HEAD the whole game compiles to 15,182 menus in 23
titlesets (6,500 in 7 at the Phase 3 report): 5,428 chains of clips, 239 menus in
motion and 4,247 still menus that hold a sound. The clips stage encodes 2,097 clips:
each movie, or part of one, over each look it plays on, the sounds held over a look,
and the layered and mixed clips. The check explores 33,071 states and leaves out 2,103 menus no play reaches.

**The clock tower's gears.** A lever on card 4113 turns two gears and lets the weight
down at once, each gear's movie in a part by its position, and the reset lever turns all
three and winds the weight up: one movie per clip could not show that. `ld_media`'s
layered clips composite the three gear movies, the weight's and the gate's over the
card's picture, each part at its start time and held where it stops, and the stills of
4113 draw the gears and the weight at the pictures they rest on, so each clip starts on
the look before the press and ends on the look after it. The clip is worked out from
the gears, the weight and the gate before and after each press; before pruning the card
had 1,467 looks (every combination, mostly unreachable) and clips bounded at about 3 GB,
more than a titleset holds; the exploration rounds now compile with large titlesets and
no byte bound, and the last round under the real limits, leaving 67 looks of 4113 and
345 menus with its clips.

### Sounds

| Sound | How the disc plays it |
|---|---|
| Movies' own sound | With the clip, cut at the clip's last picture; a part of a movie carries the part of its sound it covers |
| Linking | The destination age's linking sound over a black card, before the fly-by |
| Clicks (script opcodes 24, 27, 31, 41, 42, and the sounds some handlers take) | As clips of the button that plays them, followed per branch on one channel as the game plays them (a sound cut off at once is not heard): held over the look arrived on, or over the look pressed on before a movie, or mixed into the movie's first clip where it plays on as the movie starts. A click that only sounds is a button that plays it and shows the scene again. At HEAD 2,835 buttons play clicks' sounds (Myst Island 1,521, Selenitic 1,017, Stoneship 177, Channelwood 78, Mechanical 42, D'ni none); none is left out |
| Music (60 cards' sound fields, 33 pieces) | A cue: the music's first 10 s, faded out over 2 s, held over the look of the card that starts it (or with its motion), with the look's buttons live, played as play arrives with other music playing or none; a game variable holds the music playing. 92 looks have cues |
| Background sound | Held under every still look: 10 s of the sound playing as the look is shown, once, faded out over 2 s, a short sound looped to fill them, in VOBUs of sound only after the still's one I-frame, with the buttons live; then the still stays, silent. A card that leaves the sound holds the one play arrives with (the sound started fewest moves before). Under music, the 10 s after the cue. 2,970 of the 4,172 still looks hold one of 119 sounds; looks in motion play their movies' own sound |
| The maze's hint sounds | After a forward or back move, over the cockpit's look at the place arrived at; the hint button plays the place's over the look shown |

## What does not play, and why

- **`libelev`.** No script or handler of the archives names it; the library elevator's
  rides play `libup` and `libdown`, and its first picture is where the ride down ends.
  Taken to be unused, so 46 of the 47 one-shot movies play.
- **Other movies.** `gar4wbf1` (named by nothing), the elevator cog's repeated turn
  `lwrgears` (the disc's press plays the cog running down), the simulator's own
  simulation `holo` (its levers have no button), the hologram's slider `acholocn` (no
  button scrubs it), the rocket's Selenitic book panel `selenbok` (not yet a motion),
  and the maze's `backf1`, `backl1` and `backr1`, which the engine's table never plays.
- **The maze cockpit's sound after the first move forward.** The cockpit stops the
  background sound, and the engine changes it once `forwa1` has played; which sound it
  plays then is held in the engine's code, which is not at hand, so the cockpit stays
  silent (the refused move's buzz, the only candidate in the archive, is a click).
- **Music from 9 hotspots.** Opcode 30 on cards 4028 and 4730 of Myst Island, 2013,
  2111, 2226, 2255 and 2294 of Stoneship, 3492 and 3503 of Channelwood starts music from
  a hotspot; it is not played, and leaves the music variable as it was.
- **Sounds of cards' arrival and leaving scripts (`INIT`, `EXIT`), and of held
  controls.** Only a click's own script and the listed handlers' sounds are followed;
  the sounds the engine plays while a control is held with the mouse have no press on
  the remote to go with.
- **Sounds always play in full.** The game cuts a sound off when the next starts, or
  after a pause or a transition; a sound the disc plays at all it plays to its end,
  and one cut off at once is left out.
- **Looping and timing.** The game loops background sound across cards; a menu cannot
  carry a sound into the next, so each look starts its own 10 s, then is silent. The
  brothers' messages, the endings' and the green book's end loop as the game loops
  them, but a motion starts again from its start each time its menu is entered,
  also after the pause menu. The gulls fly back to back (the engine waits 13 to 30 s
  at random), the boiler's pilot-only flicker and the gauge's movement are not played,
  and the butterflies play on every arrival (the engine: once a session).
- **The stills-only disc** (`--stills-only`, and every dvdauthor build) has none of
  this: no clips, no cues, no held sound. A button that only plays clips shows its
  scene again there.

## Sizes

The build's size report (`size:` lines and the manifest's `sizes`;
[authoring.md › The size check and report](../authoring.md#the-size-check-and-report))
counts every byte of the image once, by the age whose scene a menu shows and by part:
sound is every audio pack (the clips', the cues', the held sounds' and each still
menu's frame of silence), clips the other packs of menus that play clips, stills the
other packs of still menus (with the NAV packs of the held sounds' VOBUs) and the
titles, other the IFOs, BUPs and file system. In MB (10⁶ bytes), from the builds at
HEAD:

| Age | PAL stills | PAL clips | PAL sound | PAL total | NTSC stills | NTSC clips | NTSC sound | NTSC total |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| Myst Island | 335.4 | 611.9 | 471.8 | 1,419.0 | 306.6 | 585.7 | 516.6 | 1,408.9 |
| Stoneship | 44.3 | 53.2 | 72.0 | 169.4 | 40.4 | 50.4 | 78.9 | 169.7 |
| Mechanical | 38.1 | 74.8 | 66.4 | 179.3 | 34.8 | 71.0 | 72.8 | 178.6 |
| Selenitic | 71.2 | 188.4 | 112.3 | 371.8 | 64.8 | 179.3 | 121.7 | 365.8 |
| Channelwood | 73.1 | 90.1 | 102.1 | 265.3 | 66.6 | 84.2 | 112.3 | 263.1 |
| D'ni | 3.2 | 109.9 | 12.9 | 126.0 | 2.9 | 103.6 | 13.4 | 119.9 |
| The disc's own (other: 15.2) | 9.9 | 0 | 0.6 | 25.7 | 9.0 | 0 | 0.6 | 24.8 |
| **Image** | 575.1 | 1,128.3 | 838.0 | **2,556.6** | 525.2 | 1,074.2 | 916.3 | **2,530.8** |

Encoded, before muxing: 3,851 stills (210.3 MB PAL, 188.9 MB NTSC) and 2,097 clips with
the 119 held sounds (965.0 MB PAL, 921.4 MB NTSC).

**Against the medium.** DVD-5 is taken as 2,295,104 sectors (4,700,372,992 bytes),
the smaller of DVD-R's and DVD+R's; the build fails if `VIDEO_TS` or the image is
larger. The image takes **54.4 %** of a DVD-5 in PAL (2,556,567,552 bytes) and
**53.8 %** in NTSC (2,530,766,848 bytes), leaving 2.14 and 2.17 GB.

**From Phase 3.** The stills-only disc of the Phase 3 report was 392,910,848 bytes
(PAL) and 354,703,360 (NTSC), stills 207 and 186 MB of it. Step by step, from the builds
recorded as each part landed (bytes):

| Step | PAL | NTSC |
|---|---:|---:|
| Phase 3 report, stills only | 392,910,848 | 354,703,360 |
| Opening, fly-bys and linking sounds, one-shot clips, story clips | 1,104,539,648 | 1,039,886,336 |
| The clock tower's gears | 1,140,236,288 | 1,073,068,032 |
| The maze's moves and hints | 1,269,925,888 | 1,196,949,504 |
| Loops and continuous movies | 1,307,023,360 | 1,231,306,752 |
| Click sounds | 1,401,352,192 | 1,320,910,848 |
| Music cues | 1,643,710,464 | 1,549,338,624 |
| Background sound held under stills (HEAD) | 2,556,567,552 | 2,530,766,848 |

The image is 6.5 times the Phase 3 disc in PAL and 7.1 times in NTSC. The decision's
estimate for option D was 1.80–2.77 GB (PAL) and 1.74–2.65 GB (NTSC): the built disc
is within it. The held sound costs more than estimated (0.91 and 0.98 GB, against
0.78 GB): each of the 4,247 menus that hold a sound has 10 s of it in VOBUs of 0.5 s,
each with its NAV pack, and the menus are more than the 6,202 the estimate counted.
Sound is larger in NTSC than in PAL (916.3 against 838.0 MB) though the AC-3 is the
same, and NTSC's smaller pictures make its stills and clips smaller. The stills (3,851,
against 3,783 in Phase 3) are 210 MB as encoded in PAL; in the image the still menus
come to 575.1 MB with the NAV packs of the held sounds' VOBUs. The largest titleset
menu VOB is titleset 10's, 190.4 MB (PAL) and 189.6 MB (NTSC), of the 1 GiB allowed.

## Build times

Release builds at HEAD on the machine above (8 threads), natively. *Cold* is
`linking-disc verify`, which builds each standard in an empty work cache (the extract
included) and checks every stage's hash; *cached* is `linking-disc build` from the work
cache that already held every stage's output. Peak memory polled from `/proc` over the
whole process tree.

| Stage | PAL cold | PAL cached | NTSC cold | NTSC cached |
|---|---:|---:|---:|---:|
| Extract | 0.7 s | 0.0 s | 1.0 s | 0.0 s |
| Lower | 12 s | 12 s | 15 s | 12 s |
| Compile and check (two rounds) | 1,211 s | 1,210 s | 1,214 s | 1,219 s |
| Stills (3,851) | 65 s | 8 s | 70 s | 8 s |
| Clips and held sounds (2,097 and 119) | 332 s | 5.5 s | 309 s | 4.9 s |
| Author | 17 s | 7 s | 16 s | 6 s |
| Image | 9 s | 1.5 s | 9 s | 1.4 s |
| **Whole build** | **1,651 s** | **1,251 s** | **1,637 s** | **1,257 s** |
| Peak memory | 3.7 GB | 3.5 GB | 3.7 GB | 3.5 GB |

`verify` took 3,298 s for both standards, at a peak of 3.7 GB over the whole run.
Compiling and checking, which is never cached, is three quarters of a cold build and
nearly all of a cached one: about 20 minutes a standard, about as long as at the Phase 3
report (1,129 s and 1,241 s for 6,500 menus and 26,959 states), now for 15,182 menus and
33,071 states. Encoding every clip and held
sound from nothing takes about 5 minutes a standard.

## The walkthrough

`ld-vm/tests/real_walkthrough.rs` lowers the whole game with its movies
(`lower_game_with_movies`, as `build` does), compiles it unpruned (17,271 menus) and
plays it to each ending by goals, as in Phase 3, now waiting through every clip: a
clip's end is a step of its own (`Key::Wait`), written in the scripts with the remote's
keys. Wherever it waits through a chain that can be skipped it checks that Enter goes
to the same place as waiting (the brothers' books, the green book, Atrus in D'ni). The
scripts are replayed from `work/walkthrough/` on the program compiled for PAL and for
NTSC. At HEAD it passes in 104 s (1.8 GB at the peak), on both standards:

| Ending | Keys | Phase 3 | Ends on | PAL | NTSC |
|---|---:|---:|---|---|---|
| Good: through every age, six save codes on the way, the white page to Atrus, his book home | 2,449 | 2,225 | the library (4329 → 4396) | reached | reached |
| D'ni without the white page | 209 | 176 | Atrus's room (5014) | reached | reached |
| The red fireplace page in the red book | 211 | 178 | the losing card 4739 | reached | reached |
| The blue fireplace page in the blue book | 214 | 181 | the losing card 4741 | reached | reached |

The keys grew mostly by the waits through clips (the opening, each link's sound and
fly-by, the rides and doors). The scripts play `ld-vm`'s program, not the image:
`ld-vm` plays a clip as one step and knows nothing of its picture or its sound. The
movies' places on their cards were checked by eye (`linking-disc debug
movie-positions`), but the built clips, loops and held sounds were not watched or
heard one by one.

## Backend parity

`linking-disc/tests/parity.rs` builds the same game with both backends and plays each
image in libdvdnav 6.1.1, as `ld-vm` plays its program, comparing the looks between the
backends ([authoring.md › Backend parity](../authoring.md#backend-parity)). The
dvdauthor backend plays no clips, so both builds are `--stills-only`: the program
without clips, cues or held sounds (a button that only plays clips shows its scene
again). Parity therefore checks the menu program the clips are taken out of, not the
clips. In libdvdnav, `ld-dvd`'s own tests play a small motion menu with sound and
buttons and a still held over its sound, both standards, and the sound trial's disc
was played ([Players](#players)); no test replays the real disc, or the synthetic one,
with its clips in libdvdnav.

`cargo test --release -p linking-disc --test parity -- --ignored` at HEAD: both tests
pass, in 4,065 s together (they run side by side), at a peak of 5.0 GB.

| Test | Standards | Native | dvdauthor | Key sequences on each image | Looks shown alike |
|---|---|---|---|---:|---:|
| The whole game | PAL | 7,107 menus | 7,211 menus | 45,312 | 2,580 |
| Channelwood alone (`--stack channel`) | PAL and NTSC | 909 menus | 916 menus | 5,040 each | 201 |

The whole game is tested in PAL only, as in Phase 3 (the test's choice: NTSC's program
is the same but for its rectangles, and Channelwood is played in both); NTSC was not run
for the whole game.

## Determinism

Every stage's output was compared with `expected-hashes.tsv` twice in each standard,
on aarch64: by `verify` from an empty work cache (every stage as expected, PAL and
NTSC) and by the cached builds' manifests (all 11 rows of each standard the same).
The two give the same images:

| | PAL | NTSC |
|---|---|---|
| Image SHA-256 | `381cb64df96d5ba01494413bb38d6ad59a02e6b20a311f57619cd91e558bd5ac` | `bb99499443d69e11ea82a2ec94771563838bb47e782ec101488a9c4e9ea5c7ec` |

The clips stage, which holds every movie clip, mixed and layered clip and held sound,
is one stage with its own cache key and output hash; the size report is derived from
the hashed `author` and `genisoimage` outputs and changes no stage. Myst's rows were
recorded again each time a part of this phase changed a stage (nine times), always on
aarch64. The real game's x86-64 rows are still not recorded, and the synthetic disc's
x86-64 rows, which CI checks, were not checked here.

## Players

The sound held under every still is VOBUs of sound only after one I-frame, which
decision 0004 made depend on a trial ([media.md › A still with sound](../media.md#a-still-with-sound)):
`linking-disc debug sound-trial` writes a small disc of such menus. libdvdnav 6.1
(tests, and the trial disc driven by hand), ffmpeg and mpv 0.40 play it; in VLC, played
by hand, the sound plays through with no gap, the still stays, and the buttons can be
moved and pressed during the sound and after it. **No hardware player was tried**:
none is at hand, and the risk that one stops or skips at VOBUs without video was
accepted. The clips are ordinary motion menus, but no hardware player has played the
built disc either, and the built disc itself was not played by hand for this report.

## Found along the way

1. **`MJMP` was read big-endian.** An `MJMP` names another sound of the archive in a
   little-endian word; read the other way, none of the 451 named an `MSND`, so every
   click sound named through one was left out. Read right, every one names a sound,
   and Myst Island's buttons that play clicks' sounds went from 1,255 to 1,520 (1,521
   at HEAD).
2. **Pausing in the middle of a button's chain.** A button's effects ran before its
   clips; a pause during the chain then resumed the scene with the effects applied
   and no move, which the synthetic escape test's every-state check found. The effects
   and resets now run in the chain's post commands, after the clips, so a pause
   resumes the scene as it was before the press.
3. **Stills-only parity with buttons that only play clips.** With `--stills-only`, a
   button that only plays clips (the maze's hint, a Channelwood click) did nothing,
   and the IR was refused, so both real parity tests failed. Such a button now shows
   its scene again on a disc without clips.
4. **The maze's forward light.** At heading 6 of eight places the move map has a
   forward entry that the engine never makes (its light is off and the movie code 0);
   the lowering let the move until the engine's code was read, and now does not.
5. **Card 4113's looks.** Before pruning the clock tower's gears made 1,467 looks and
   about 3 GB of clips, more than a titleset may hold, so the exploration rounds
   compile without the byte bound and only the last round under the real limits.
6. **Copies of buttons by the look arrived on.** The first build with click sounds
   copied a fireplace close-up's buttons by the look each arrives on, 218,866 menus;
   copies are now told apart no finer than the look pressed on.
7. **Cue menus play never reached.** The first build with music cues failed the check:
   a cue menu was kept for a look that play only reaches with its music already playing
   (or the reverse). Pruning tells a cue's menu from its look's by the clip, and keeps
   only those play reaches.
8. **Shared clip VOBs.** The maze's moves would have muxed each movie once per chain;
   a chain's skip button now links to the chain's own post commands, so chains with
   the same clip and buttons share one VOB per titleset, and the byte bound counts each
   clip once per scene.
9. **`real_vault` broke with the clock's close-ups.** The test set the clock on the
   shore's card, which the close-ups had replaced before this phase; it now sets the
   hands on their close-ups.
10. **`real_tree`'s alcove test runs out of memory** on this machine (11 GB, about
    9 GB resident when it is killed). It failed the same way at the commit before this
    phase's clock work, so it is not caused by the media. It was not run for this
    report; every other real `ld-vm` test passed when the background sound was lowered,
    and they were not run again here but for the walkthrough.

## Done when

The epic's goal: *all movies and sounds used in-game play at the right moments, the
disc fits the chosen medium, and builds stay deterministic.*

- **Movies and sounds used in-game play at the right moments: met, with the
  exceptions listed.** 193 of the 202 movies play where and by the state the game
  plays them; of the other nine, `libelev`, `gar4wbf1` and the maze's three unplayed
  moves are used by nothing, and `lwrgears`, `holo` and `acholocn` are the engine's
  scrubbing or simulation, which the redesigns replace with a clip per step. The
  rocket's `selenbok` panel is the one movie the game shows that the disc does not.
  Every click's sound, the music and the background sound play, as near the game's
  moments as a menu allows (sounds whole, 10 s of background sound per look, cues as
  play arrives); left out are the maze cockpit's sound after the first move, the music
  that 9 hotspots start, and the sounds of cards' arrival and leaving scripts and of
  held controls ([What does not play](#what-does-not-play-and-why)). Play through the
  clips is checked by the walkthrough (all four endings, both standards), by the
  lowering's real tests (`ld-myst`'s `real_one_shots`, which pass at HEAD: every story,
  one-shot, loop, continuous and maze movie played, every click's sound, every cue and
  held sound), and by the build's check;
  no one watched or heard the whole disc, and no hardware player played it.
- **The disc fits the chosen medium: met.** DVD-5, in both standards: 54.4 % (PAL) and
  53.8 % (NTSC), checked by the build itself.
- **Builds stay deterministic: met.** `verify` from an empty work cache gives every
  stage's recorded hash in both standards on aarch64, and the cached builds the same;
  the x86-64 rows for the real game are still not recorded (as in Phase 3).

Verdict: the epic's "done when" is met, with the gaps above recorded as open rather
than hidden: one movie (`selenbok`) and the sounds listed, and the untried hardware
players.

## Left open

- The rocket's Selenitic book panel (`selenbok`) does not move.
- The maze cockpit's sound after the first move forward, the music 9 hotspots start,
  the sounds of `INIT`/`EXIT` scripts and held controls (above); the maze's hint light
  is not lit while a hint plays.
- The game's looping across cards: each look plays 10 s of its sound and is then
  silent; motions restart when their menu is entered.
- The gulls' random waits, the boiler's pilot-only flicker and the gauge's movement;
  the butterflies once a session.
- Points the engine holds that were found from the pictures (`atr1page`'s 22.958 and
  23.958 s) and an order inferred from names (the monitor's recordings, *likely*).
- The green book's var 302 is not in save codes: a loaded code plays the long message
  again.
- No hardware player has played the trial disc or the built disc; the built disc was
  not watched or listened to through.
- No libdvdnav replay of a disc with its clips; parity stays stills-only, and the
  whole game's parity test plays PAL only.
- `real_tree`'s alcove test runs out of memory on an 11 GB machine.
- Myst's x86-64 hashes are not recorded.
