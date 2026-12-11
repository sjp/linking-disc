# Phase 3: state, puzzles and the scripted walkthrough

Phase 3 gives the disc the game's state: variables held in the DVD's general
registers, cards that show the state they are in, every puzzle redesigned for the
remote, save codes to carry progress between sessions, and the pages screen. This
report records what the whole game takes on the disc (menus, registers, commands and
size), how the game was played through to every ending by key scripts, and what was
found doing so.

Only numbers and descriptions are recorded here: no screenshots, frames, dumps or key
scripts, which would be derived from the game.

## What was tested

| | PAL | NTSC |
|---|---|---|
| Command | `linking-disc verify` (builds the whole game natively, then checks every stage's hash) | same |
| Input | `myst-me-win-1999` | same |
| Backend | native (`Limits::NATIVE`) | same |
| Machine | aarch64 | same |
| Disc | 1,416 scenes, 143 variables, 6 checkpoints; 9,021 menus in 10 titlesets | same |
| Stills | 6,155, 338,697,175 bytes | 6,155, 305,237,562 bytes |
| Image | 543,991,808 bytes | 493,481,984 bytes |
| Image SHA-256 | `1d62ba76…3c6ede` | `29f296b5…a29088` |

Both builds were on aarch64, with the hashes recorded for that architecture in
`expected-hashes.tsv`. Both images fit a single-layer DVD several times over: the
stills are almost all of it, and Phase 4's movies and sound will be the budget's real
test.

## The walkthrough

`ld-vm/tests/real_walkthrough.rs` lowers every age into one disc, compiles it as
`build` does (`Limits::NATIVE`, no adjacency overrides; the check stops at its bound,
so nothing is pruned and the program is the one the image holds), and plays it to each
ending by goals: walking to cards, using hotspots, setting each puzzle to its answer.
Each ending's keys are written to `work/walkthrough/<ending>.keys`, then replayed from
the file with `Vm::run_file` on the program compiled for PAL and for NTSC, which must
end on the same scene with the same ending, page held and books. The scripts are
derived from the game (a path through its cards and puzzle answers), so, as decided,
they are kept in the ignored `work/` and never committed.

| Ending | Keys | Ends on | PAL | NTSC |
|---|---:|---|---|---|
| Good: through every age, the white page to Atrus, his book home | 2,195 | the library (4329 → 4396), ending 4, both books whole | reached | reached |
| D'ni without the white page | 150 | Atrus's room (5014), ending 3, no hand to give a page to | reached | reached |
| The red fireplace page in the red book | 152 | the losing card 4739 | reached | reached |
| The blue fireplace page in the blue book | 155 | the losing card 4741 | reached | reached |

The way to the good ending: the library's blue page into the blue book; the courtyard
boxes at the answer, the ship, Stoneship (lighthouse, chest and key, generator, the
brothers' tunnels for the blue page, side door, compass rose, cabin tunnel, the cabin's
book); the generator at 59 V, the rocket's sliders, Selenitic (the blue page, the sound
lock, the maze runner by the fewest moves to the exit, the book beyond); the clock, the
bridge and the gears, Mechanical (the blue page, the code lock, the staircase); the
cabin's safe, the pilot, the tree, Channelwood (the pump bridge, the water to each
elevator in turn, the blue page upstairs, the third elevator to the book); with the
fifth page in, the blue book is complete once opened; every marker switch on, the dock
vault's white page, the fireplace at its pattern, the green book, D'ni, Atrus.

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

**The synthetic disc.** CI cannot use the game, so the synthetic disc now has state, a
small puzzle and save codes: a lever floats the ship (the game's progress variable),
the link to Stoneship works only while it is afloat, and Stoneship's arrival is a
checkpoint. `ld-vm/tests/walkthrough.rs` plays it through by a key script with a save
code round trip on the way, on both standards, and CI's double build, `verify` and
backend parity now cover a game variable in a register, the code screens, the keypad
and the loader.

## The whole game in numbers

| | PAL | NTSC |
|---|---:|---:|
| Menus | 9,021 | 9,021 |
| Titlesets | 10 | 10 |
| Registers | 143 variables in 10 of 12 game registers: 146 of 192 bits (420 before sharing) | same |
| Program's registers | `g0`–`g3` (scene, scratch, the save code's two words) | same |
| Compile and check | 33.3 s | 38.2 s |
| Whole build | 150.4 s | 175.8 s |

Peak memory of `verify` (both standards, one after the other): 4.7 GB.

**The check.** The whole-game exploration stops at its bound of 10,000,000 states with a
warning, as accepted for this phase: 8,116 menus are not reached by it, so none are
pruned and they are kept unchecked; the farthest menu it reaches is 182 key presses
from first play. The walkthrough reaches every ending by keys the check never gets to;
the rework of the check (exact, its state products taken apart in order) comes next.
Before this issue's changes the figures were 9,019 menus, 8,114 not reached, the same
146 bits, about 34 s and 4.7 GB at the peak of the whole build: the two new menus are the trapped endings' losing
cards.

**Bits.** The estimate made before the puzzles were lowered was 136 to 145 bits; the
game takes 146, so dvdauthor's 9 game registers (144 bits) are short by two bits and
the whole game needs the native writer's 12, which leave 46 bits free.

## Found while playing

1. **The trapped endings could not be reached.** A fireplace page put in its
   brother's book sends the player to a losing card (4739, 4741) that has no way on;
   the lowering left out such dead ends with the buttons leading to them, so the two
   endings were not on the disc, and holding a fireplace page the book showed no
   button at all. The lowering now gives each losing card one button, its hotspot,
   that shows the card again, so that play reaches it; from there the remote's Title
   and Menu keys lead on. How a trapped ending should end on the disc is a question
   for the user (below).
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

## Questions for the user

- **How should a trapped ending end?** Now: the losing card with one button that shows
  it again (Phase 4 can play the brother's movie there), Title and Menu to go on.
  Alternatives: a button to the title menu (needs game scenes to be able to target
  the disc's own screens), or a card with no button at all (needs the IR, the lowering
  and the check to accept a scene that ends play).
