# Phase 3: state, puzzles and the scripted walkthrough

Phase 3 gives the disc the game's state: variables held in the DVD's general
registers, cards that show the state they are in, every puzzle redesigned for the
remote, save codes to carry progress between sessions, and the pages screen. This
report records what the whole game takes on the disc (menus, registers, commands and
size) with each authoring backend, how the build checks it, what was redesigned to fit
the remote and the DVD's limits, how the game was played through to every ending by
key scripts, and what was found doing so.

Only numbers and descriptions are recorded here: no screenshots, frames, dumps or key
scripts, which would be derived from the game.

## What was tested

| | PAL | NTSC |
|---|---|---|
| Command | `linking-disc verify` (builds the whole game natively, then checks every stage's hash) | same |
| Input | `myst-me-win-1999` | same |
| Backend | native (`Limits::NATIVE`) | same |
| Machine | aarch64, 8 CPUs, 11 GB of memory | same |
| Disc | 1,434 scenes, 145 variables, 6 checkpoints; 6,500 menus in 7 titlesets | same |
| Stills | 3,783, 207,468,603 bytes | 3,783, 186,362,135 bytes |
| Image | 392,910,848 bytes | 354,703,360 bytes |
| Image SHA-256 | `917b1bcd…118960b` | `b1631164…b633e765` |
| Hashes | every stage as recorded in `expected-hashes.tsv` | same |

Both builds were on aarch64, with the hashes recorded for that architecture in
`expected-hashes.tsv`. The same disc was built with `--backend dvdauthor` in both
standards (below). Both images fit a single-layer DVD several times over: the stills
are almost all of it, and Phase 4's movies and sound will be the budget's real test.

## The walkthrough

`ld-vm/tests/real_walkthrough.rs` lowers every age into one disc, compiles it as
`build` does (`Limits::NATIVE`, no adjacency overrides) but without pruning, 7,335
menus, and plays it to each ending by goals: walking to cards, using hotspots, setting
each puzzle to its answer. Pruning leaves the program the same in every state play
gives (below), so the keys play the same on the image. Each ending's keys are written
to `work/walkthrough/<ending>.keys`, then replayed from the file with `Vm::run_file` on
the program compiled for PAL and for NTSC, which must end on the same scene with the
same ending, page held and books. The scripts are derived from the game (a path
through its cards and puzzle answers), so, as decided, they are kept in the ignored
`work/` and never committed. At HEAD the test passes in 17 s (1.8 GB at the peak):

| Ending | Keys | Ends on | PAL | NTSC |
|---|---:|---|---|---|
| Good: through every age, the white page to Atrus, his book home | 2,225 | the library (4329 → 4396), ending 4, both books whole | reached | reached |
| D'ni without the white page | 176 | Atrus's room (5014), ending 3, no hand to give a page to | reached | reached |
| The red fireplace page in the red book | 178 | the losing card 4739 | reached | reached |
| The blue fireplace page in the blue book | 181 | the losing card 4741 | reached | reached |

The way to the good ending: the library's blue page into the blue book; the courtyard
boxes at the answer, the ship, Stoneship (lighthouse, chest and key, generator, the
brothers' tunnels for the blue page, side door, compass rose, cabin tunnel, the cabin's
book); the generator at 59 V, the rocket's sliders, Selenitic (the blue page, the sound
lock, the maze runner by the fewest moves to the exit, the book beyond); the clock's
hands each set on its own close-up, the bridge and the gears, Mechanical (the blue
page, the code lock, the staircase); the cabin's safe, the pilot, the tree, Channelwood
(the pump bridge, the water to each elevator in turn, the blue page upstairs, the third
elevator to the book); with the fifth page in, the blue book is complete once opened;
every marker switch on, the dock vault's white page, the fireplace at its pattern, the
green book, D'ni, Atrus. The scripts took 2,195, 150, 152 and 155
keys before the redesigns below.

**Save codes inside the walkthrough.** At each age's arrival (Stoneship, Selenitic,
Mechanical, Channelwood), in the library once the blue book is complete, and at
D'ni's arrival with the white page held, the code the pause menu shows is read from
its screens, play starts again with the Title key, the code is typed on the keypad
and *OK* pressed: each time play arrives at the checkpoint the code names, with every
progress variable as it was (pages, page held, ending, the ways to the ages, the
rocket's power and the pilot), and carries on from there. Six round trips in all; the
island's own state (marker switches, bridge, generator's buttons, courtyard boxes)
starts again after each, as designed, and the route does those things after the last
code that would undo them.

**The synthetic disc.** CI cannot use the game, so the synthetic disc has state, a
small puzzle and save codes: a lever floats the ship (the game's progress variable),
the link to Stoneship works only while it is afloat, and Stoneship's arrival is a
checkpoint. `ld-vm/tests/walkthrough.rs` plays it through by a key script with a save
code round trip on the way, on both standards, and CI's double build, `verify` and
backend parity cover a game variable in a register, the code screens, the keypad and
the loader.

## The whole game in numbers

| | Native, PAL | Native, NTSC | dvdauthor, PAL | dvdauthor, NTSC |
|---|---:|---:|---:|---:|
| Menus pruned | 835 | 835 | 764 | 764 |
| Menus | 6,500 | 6,500 | 6,596 | 6,596 |
| Titlesets | 7 | 7 | 89 | 89 |
| States checked | 26,959 | 26,959 | 26,959 | 26,959 |
| Game registers | 10 of 12 (`g4`–`g15`) | same | 10 of 11 (`g4`–`g14`) | same |
| Bits | 154 of 192 (435 before sharing) | same | 154 of 176 | same |
| Compile and check | 1,129 s | 1,241 s | 1,364 s | 1,089 s |
| Whole build | 1,204 s | 1,389 s | 2,148 s | 1,436 s |
| Peak memory | 3.3 GB | 3.3 GB | 3.2 GB | 3.2 GB |
| Image | 392,910,848 bytes | 354,703,360 bytes | 403,761,152 bytes | 366,000,128 bytes |

The program's own registers are `g0`–`g3` with both backends (the scene, scratch,
which also carries the target of a jump between titlesets, and the save code's two
words); dvdauthor keeps `g15` for button commands of more than one instruction (below).

The native columns are from `linking-disc verify` at HEAD, building PAL then NTSC
from an empty work cache, stills included (8 threads). Peak memory of `verify`, both
standards one after the other, polled from `/proc` over the whole process tree:
3.3 GB (3,319,364 kB), in the check; `verify` took 2,600 s in all.

The dvdauthor PAL column is from `build --backend dvdauthor --standard pal` at HEAD,
from the work cache that held the stills, making every menu VOB afresh: 759 s of
authoring (ffmpeg and spumux for 6,596 menus, then dvdauthor), at a peak of 3.2 GB
(3,227,860 kB); its image is the same size as the one recorded before. The NTSC
column is from the run recorded in [authoring.md](../authoring.md#the-build-command)
on the same disc (the commits since change neither backend's output at the real
limits), also from a work cache that held the stills, with 316 s of authoring. Under
dvdauthor's limits the exploration is made under the native writer's titleset sizes,
as before pruning some scenes have more than 98 menus, and the last round is compiled
again under the real ones. The 96 menus more than natively are the scene dispatcher's
chains in each titleset; by age, only Stoneship differs, with 533 menus of 546 kept
(508 of 521 natively).

Pruning, natively, by age (the same for PAL and NTSC; the disc's own screens, kept
whole, take the other 298 menus; natively the disc has 7,335 menus before pruning):

| Age | Menus before | Menus after |
|---|---:|---:|
| Myst Island | 4,344 | 3,587 |
| Stoneship | 521 | 508 |
| Mechanical | 394 | 391 |
| Selenitic | 956 | 911 |
| Channelwood | 763 | 759 |
| D'ni | 58 | 46 |

No scene play can reach is left out; the farthest menu is 370 key presses from first
play by the check's paths.

**The check.** The whole game is checked by components: each variable (or a group
that one button changes together, up to 4,096 values together) is a component, and
the exploration keeps, for each menu, the values of each component that reach it,
pressing each key with the values that reach it and making a press again only with
values that differ in the bits it reads. This is an over-approximation: every state
play gives is represented, and some that play never gives (values of two components
met apart and explored together). Pruning by it is safe, so the build prunes again:
looks no play shows are left out, compiled again, and checked until a round leaves out
nothing more (two rounds). Only the last round looks for play on the machine for each
menu reached (the witness search); the menus it finds none for are kept and reported
as unconfirmed (`unconfirmed_menu`), as allowed, and any other finding fails the build.
The witness search stops at its budgets (four million states, 200 million steps), so
most unconfirmed menus are likely play's rather than out of its reach; on the 8,953
menus kept before the redesigns below it found play for 3,462 of the 7,751 menus
reached. The save code's screens are explored a second time by save point, so that
each symbol's screens are explored with every code play shows (12 classes of the
scene register rather than 1,434 scenes). The disc's own screens, kept whole, and a
scene's chains of commands that no play enters are kept too. The check reads nothing
dead and every menu has a way out (the trapped endings, listed as end screens, aside).

The check went from stopping at its bound of 10,000,000 states with nothing pruned
(9,021 menus) to finishing: 27,781 states on the 9,807 menus before the redesigns
below, 26,959 now. It first took about 2,700 s for each
standard, both rounds looking for play; looking only in the last round brought it to
about 1,570 s; exploring the save code's screens by save point raised it to about
2,300 s; and passing on only the values missing at a node, with a fast hasher, and
looking for each way between a component's values once in the witness search,
brought it to about 1,080 s, with the same states and paths.

**Bits.** The estimate made before the puzzles were lowered was 136 to 145 bits; the
game takes 154, in 10 registers. That is more than `g4`–`g12` (144), the registers
dvdauthor leaves by default, so the dvdauthor backend runs it with all sixteen
registers (`allgprm`) and keeps only `g15` for itself; the native writer reserves
none and leaves 38 bits free, dvdauthor 22.

## Redesigned for the remote and the DVD's limits

Every puzzle was redesigned for the remote, keeping its logic and answer
([puzzles.md](../puzzles.md)). Fitting the disc to dvdauthor's 98 menus per
titleset, which a scene's menus may not cross, needed more:

- **The clock tower.** Its eight views drew the face at each of the 144 times, with
  the bridge or the clock tower's marker switch (151 to 309 menus each). They now draw
  it at twelve o'clock, and each hand's time is drawn on a close-up of its own, a copy
  of the shore's card that a press of its wheel shows (13 menus each); the shore has
  27 menus, the other views 1 or 3.
- **The observatory.** Its close-ups drew their part by the lights, and the year's two
  close-ups a hundred values each (126 to 232 menus). The close-ups are drawn lit
  whatever the lights, and the year is set a digit at a time on four close-ups of ten
  values (11 menus each); the hour's and the minute's have 25 and 62.
- **Scenes split into unseen copies.** Six scenes whose looks are multiplied by one
  variable are split, unseen by the player, into copies by ranges of it, each a scene
  of its own with only the stills and buttons the scene shows in its range: the maze
  runner's cockpit by the car's position (four copies, 87 to 89 menus, from 334), the
  generator room by the voltage (two of 83, from 166), the combination book by the
  spread (77 and 75, from 154), the dock imager's panel by the selection (three, 68 to
  73, from 230), the tower map by the tower's position (three, 36 to 73, from 183) and
  the rocket's five slider close-ups by whether the book is on the panel (38 and 74
  each, from 109 to 115). The ways in that choose a copy gain a look for each copy.

The largest scene is now the tree chamber, at 94 menus. Natively the disc went from
8,991 menus in 10 titlesets to 6,500 in 7.

**The dvdauthor backend.** dvdauthor's jumppad passed jumps between titlesets through a
dispatcher in the video manager of `3 × titlesets + 5` commands, which allowed only 39
titlesets (3,822 menus). It now runs without it, through dispatchers of the backend's
own as the native writer's: a titleset jumps out to its way out with the target in
`g1`, the video manager's dispatcher (split over chains of at most 127 commands) jumps
to the titleset's chapter menu, which links to the menu. That allows 99 titlesets of
98 menus (9,702). With `allgprm` dvdauthor refuses a button command of more than one
instruction, so the backend moves such a button's commands to its own menu's pre
commands under a test of `g15`, which the button sets. Placement leaves a scene that
does not fit to the next titleset, and a scene too large for any titleset is an error
of its own. The real disc now builds with both backends.

**Backend parity.** An ignored test builds the whole game with both backends in PAL,
plays in libdvdnav the check's path to each menu and then every key from where each
leads (44,528 key sequences on each image), and compares every step with `ld-vm` and
the 2,646 looks shown between the backends, subpictures read back from the menu VOBs.
It passed with no difference, in 5,524 s at a peak of 4.2 GB; NTSC is left out, as
both standards would take about three hours. A second ignored test does the same for
Channelwood alone in both standards (911 menus under dvdauthor's limits, 904
natively), in about 17 minutes, and passes. They were not run again for this report.

## Found while playing

1. **The trapped endings could not be reached.** A fireplace page put in its
   brother's book sends the player to a losing card (4739, 4741) that has no way on;
   the lowering left out such dead ends with the buttons leading to them, so the two
   endings were not on the disc, and holding a fireplace page the book showed no
   button at all. The lowering now gives each losing card one button, its hotspot,
   that shows the card again, so that play reaches it; from there the remote's Title
   and Menu keys lead on.
2. **The book's "complete" bit and save codes.** The game marks a brother's book
   complete when it is left open with five pages in, and a code given back with five
   pages restores the bit. A code made after putting in the fifth page but before
   opening the book gives the bit back where play did not have it yet: the only
   effect is that the brother's page count reads 6 a little early. The walkthrough
   opens the book after each page, as the game invites, and keeps the codes exact.
3. **The check took never-written register bits as dead.** With a single variable
   alone in a register, a comparison reads the whole register, including bits no
   variable has, and `ld-vm`'s exploration took those as dead bits and reported a
   `dead_read`, failing the synthetic build. Bits no variable has are always 0, and
   are no longer counted as dead (no change for the real disc, whose registers are
   shared).
4. **Backend parity explored every code typed.** The parity test pressed every key
   in every state, which with save codes means every code typed on the keypad: on the
   synthetic disc it passed 7 GB before it was stopped. It now types only prefixes of
   the checkpoints' codes, as `ld-vm`'s check does.
5. **Two panels' shared bits taken as each other's.** Selenitic's sound lock and
   sound receiver keep their variables on their own cards, so they share bits. The
   check counted the receiver's bits as free in the lock's cards, where they hold the
   lock's own variables: coming back to the lock from the disc's screens looked like a
   read of another part of the age, and states with different lock settings were
   taken as one. The bits an area shares with another variable in a scene are now that
   scene's own.
6. **A dial going round read the bit above it.** Following bits, a test that a field
   is at least some value was taken to fix its bits, so after a clamped subtraction
   the fireplace's flags took values no press gives; without that, a dial stepped past
   its last value and back seemed to reach the bit above its field, another
   variable's, and the check reported a `dead_read`. Each register now keeps a number
   its value is at most, and the bits above it hold 0.
7. **A made-up state in the tree.** The check by components reported three looks of
   the alcove inside the tree with no way out: the tree below the island with the
   boiler in balance, which play never gives. It came from values met apart (the
   tree's position from one look, a valve's from another) paired coming back from the
   disc's screens. The tree, its valve and the pilot are now one component, whose
   values are only those play gives together.
8. **The witness search's budgets spent on the code's screens.** Once the save code's
   screens were explored by save point, the search found play for 606 fewer of the
   game's menus: their nodes, taken with the others, used up the few ways into each
   node it tries on presses play makes only through the screens. It now takes them
   last, with budgets of their own, and finds as much as before.
9. **The build panicked without components.** After the check was changed to look for
   play only in its last round, pruning a disc checked without components (a stateless
   synthetic image) panicked, as the report it waited for was given only by the
   components' exploration. It is now given once the exploration is done.
10. **Placement failed under dvdauthor's titlesets.** Placing the whole game under 98
    menus per titleset failed for every titleset count once large scenes left some
    titlesets short of their share; a titleset now leaves a scene that does not fit to
    the next.
11. **The observatory's flags reset between close-ups.** Redesigned, the flags that
    say each part is at its answer were local to the close-up they were set on, so
    going from a month's close-up to a year's reset them; they are kept on every card
    of the panel. A digit read through the year's formula of eleven images (the blank
    at rest) also gave a look no play shows, now left out.
12. **A test of two conditions lost what followed it.** In a very short chain (3 or 4
    commands, far below the real 128), a block too large for its chain was moved to a
    chain of its own; a test of two conditions together falls through to what follows
    the block when its inner test fails, and moved, it fell off the end of the new
    chain, so play ran past it. What follows such a block now gets a chain of its own,
    which the moved block jumps to. The real disc never took that path, and is
    unchanged.
13. **Backend parity compared no bitmap.** spumux numbers a subpicture's pixel indices
    its own way (on Channelwood's scene 3026 it swaps the bright and dark bands' indices
    with their colours, so the menu shows the same), and the test assumed both backends
    numbered them alike. It now reads each menu's subpicture back from the VOB,
    relabels the indices in the order they appear, and compares bitmaps and colours.

## Decisions taken

- **How a trapped ending ends.** As built: the losing card (4739, 4741) shows with one
  button that shows it again, and Title or Menu goes on; Phase 4 can play the
  brother's movie there.
- **Menus no play is found for.** Kept and reported as unconfirmed, since the check by
  components stands for every state play gives.
- **dvdauthor.** Run without its jumppad and with all registers, through the backend's
  own dispatchers, keeping `g15` for long buttons.

## Left open

- The whole-game parity test plays PAL only.
- Myst's hashes are recorded for aarch64 only; the x86-64 rows are not.
- Values met apart through the disc's screens can still be paired by the check; such
  menus are kept, not pruned, so the disc is safe but holds a few looks play may not
  show.
