# Variables

This page has two parts: the [index](#index) of every place the data names a variable,
and the [catalogue](#catalogue) of what every variable is, its range and how long its
value lives, with the [bits](#bits) they need in the DVD's registers.

## Index

`ld_myst::VariableIndex` lists, for one stack, every place the data names a game
variable, whether that place reads or writes it, and with which values. It is the raw
material of the variable catalogue ([design.md](design.md), open problem 7): it says
where each variable is used, not what it means. `linking-disc debug variables --stack
<archive>` writes it to `work/debug/variables/<archive>.json`.

It is built on `ld_myst::Stack` ([navigation.md](navigation.md)) and the decoders of
[formats/cards.md](formats/cards.md), [formats/hotspots.md](formats/hotspots.md) and
[formats/scripts.md](formats/scripts.md).

### Places

| Place | Where | Access |
|---|---|---|
| `image` | card image mode 1 | read: the variable picks one of *n* images |
| `sound` | card sound block `0xFFFC` | read: one of *n* sound actions |
| `resource` | card resource list, kind 3 entry | read: one of *n* IDs |
| `cursor` | conditional `HINT` entry | read: one of *n* cursors |
| `switch` | hotspot kinds 7, 8, 10–12 | read: one of *n* branches |
| `switch-images` | image list of kinds 8, 10–12 | read: one of *n* images |
| `hotspot-script`, `init`, `exit` | a script entry | by opcode, below |

Script entries, in hotspot scripts (and each branch of a switch), `INIT` and `EXIT`:

| Opcode | Access |
|---|---|
| 0 `ToggleVariable` | toggle: for most variables writes 0 or 1 ([below](#how-a-value-picks)) |
| 1 `SetVariable` | set: writes the argument |
| 2, 12, 13 (`ChooseCard…`) | read: one of two cards |
| 31 `PlaySoundForVariable` | read: one of *n* sounds, one per argument |
| 3 `TakePage`, 15 | other |
| any other, including age handlers | other, and only when the variable word is not 0 |

A switch or image list on `0xFFFF` names no variable (*guess*) and is left out.
Variable 0 is a real variable: card images and switches use it. So the variable word of
the opcodes above that name a variable is always taken as a variable, even when it is
0; for every other opcode most entries have 0 there, and 0 is taken as none.

*Other* means the entry names the variable but what it does with it is not plain
from the data. For opcodes 3, 14 and 15 it is now known (*likely*, [formats/scripts.md](formats/scripts.md#opcodes)):
`TakePage` toggles its variable, the page being in its place, and changes the page the
player holds, state the engine keeps; 14 and 15 only redraw and write nothing. What age
handlers do with their variable word is in [handlers.md](handlers.md); some use it as a
plain parameter (a button or a direction), not as a variable.

### Summaries and lists

For each variable the index counts its reads, writes and other uses, the most branches
any read picks from (the values the game uses are 0 to that number − 1, *likely*: see
[How a value picks](#how-a-value-picks)) and the
values written (`SetVariable` arguments, and 0 and 1 for a toggle, although a toggle is
not always a flip: see [How a value picks](#how-a-value-picks)).

Variables read but never written by any place, and written but never read, are listed
apart (`read_only`, `write_only`), as are those named only by *other* uses
(`other_only`). They point at state the engine holds and changes through age handlers,
or computes when the variable is read ([the catalogue](#catalogue) says which).

### On the known disc

| Archive | Variables | Uses | Reads | Writes | Other | Read only | Write only | Other only |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| `myst` | 108 | 560 | 418 | 65 | 77 | 73 | 4 | 8 |
| `channel` | 37 | 382 | 326 | 36 | 20 | 29 | 0 | 0 |
| `mechan` | 24 | 104 | 71 | 26 | 7 | 12 | 1 | 0 |
| `selen` | 36 | 103 | 61 | 24 | 18 | 28 | 0 | 0 |
| `stone` | 38 | 314 | 224 | 70 | 20 | 20 | 2 | 1 |
| `dunny` | 4 | 14 | 14 | 0 | 0 | 4 | 0 | 0 |

Most variables are read only: the data reads far more state than it writes, so most
writes happen inside age handlers.

## How a value picks

How a variable's value selects among the things a place lists, and what each opcode
does with a variable. Sources: the data, and the engine's behaviour as ScummVM
re-implements it (read for understanding only, [design.md › Licensing](design.md#licensing)).
Confidence marks as in the format docs.

- **Lists picked by a value** (a card's conditional image and sound blocks, resource-list
  kind 3 entries, conditional `HINT` cursors, switch branches, image lists): the value
  is the position in the list, from 0, with no offset and no default (*likely*). A
  value past the last entry picks nothing: no branch runs, no image is drawn, the cursor
  and sound are left as they are (*likely*).
- **One-entry switches and image lists** are the exception: the single branch or image
  is taken when the value is not 0, and nothing when it is 0 (*likely*). *Observed:* no
  hotspot switch on a variable has a single branch. Of the 15 one-image lists on the
  disc, 9 are on variables that read as a constant (Myst Island 66, Selenitic 8,
  Stoneship 22–24, 26–28 and 32) and 6 on Stoneship var 0 on card 2004, the drawers
  that handler 111 draws.
- *Observed:* with the catalogue's ranges below, no read on the disc picks from fewer
  entries than its variable has values (the real-data test `real_catalogue` checks
  it), except var 105, which each card uses with its own range. So the past-the-end
  case never arises, and the branch counts of the index are the variables' ranges.
- **Opcodes 2, 12, 13** (go to the record's destination or to a card): 0 takes the
  destination, a value *v* from 1 takes the *v*-th card argument (*likely*). Every entry
  on the disc has one card argument.
- **Opcode 31** (a sound per value): value *v* plays argument *v*; past the end, or an
  argument of 0, plays nothing (*likely*).
- **Opcode 0** is not a plain flip: it asks the engine to step the variable, and what a
  step is belongs to each variable (*likely*). For most it flips 0 and 1. Mechanical
  16–19 step 0 to 9 and wrap; Stoneship 0–2 select their pump or, if already selected,
  none; Stoneship 8 swaps 1 and 2 and leaves 0; Stoneship 10 and Mechanical 23 only
  clear; Myst Island 26–33 flip a bit of the courtyard boxes. A variable the engine
  does not store ignores it.
- **Opcode 1** sets the value through the engine too: a variable that is a view of other
  state sets that state (Channelwood 9–14 set one valve bit), some have side effects
  (Stoneship 15 set to 0 while the power has failed also turns the power off; Myst
  Island 0 also clears var 105), and one the engine does not store ignores it.

## Catalogue

`ld_myst::catalogue(stack)` gives a table per archive (`myst`, `channel`, `mechan`,
`selen`, `stone`, `dunny`, `intro`, `credits`), and `ld_myst::GLOBAL` the state shared by
every age; `ld_myst::lookup` looks a number up in an age's table, then in the global
one. Each entry has a number, a short name, a kind, the number of values (0 to *n* − 1)
and the value at the start of a new game. *Observed:* every variable the index finds has
an entry (`real_catalogue`).

Sources: the data, [handlers.md](handlers.md), and the engine's behaviour as ScummVM
re-implements it, which the data agrees with everywhere it can be checked (the branch
counts above). Meanings are *likely* unless marked. Where a puzzle's answer decides a
value (a computed "pattern right" or "code right"), the page says so and does not give
the answer.

### Kinds and lives

| Kind | Meaning | Bits |
|---|---|---|
| stored | holds a value of its own | enough for its values |
| stored, reads as *c* | holds a value but reads as the constant *c* (Selenitic 20–24) | enough for its values |
| computed | holds nothing: the engine computes it from other state when it is read; the tables give the expression | 0 |
| constant *c* | always reads *c*; nothing writes it (image lists that handlers draw, or numbers the engine leaves undefined, which read 0) | 0 |
| parameter | not a variable: a word the handler naming it uses as a parameter | 0 |

A stored value has one of four lives:

| Life | Meaning |
|---|---|
| progress | long-term progress: a candidate for the save code |
| age | kept for the whole game (the original saves it), but puzzle state: reset when a code is loaded |
| visit | reset each time the age is entered (the original keeps it only while the player stays in the age) |
| card | used only on the card or cards that set it, and reset on entering them |

*Global* state is shared by every age and has its own table; everything else is per
age. The engine-held state that no variable names has a synthetic number: from 1000 in
the global table, from 1100 within an age. Ranges are the original's; where a planned
redesign ([handlers.md](handlers.md)) changes one, the table says so and [Bits](#bits)
counts both.

### Shared by every age

| No. | Name | Kind, values | Initial | Written by | Life |
|---:|---|---|---:|---|---|
| 105 | card scratch | stored, 3 for the scripts (handlers use more, see below) | 0 | scripts and handlers of every age, each card for its own purpose: a door, a blink, a book, a box shown | card |
| 106 | ending | stored, 5: not decided, Atrus asks for the page, Atrus is away, came without the page, good ending (*likely*, from card 5014's pictures) | 0 | D'ni 101, 200; Myst Island 115 (trapped endings) | progress |
| 1000 | held page | stored, 14: none, six blue, six red (library, Selenitic, Mechanical, Stoneship, Channelwood, fireplace), white | 0 | opcode 3, Myst Island 113–115 and var 41, D'ni 101, credits 200 | progress |
| 1001 | red pages in the book | stored, 128: one bit per age's page (library, Selenitic, Mechanical, Stoneship, Channelwood), the fireplace page, and "complete" | 0 | Myst Island 115, 300; D'ni 200 (all) | progress |
| 1002 | blue pages in the book | as 1001 | 0 | as 1001 | progress |
| 1003 | current age | computed, 11: from the scene being played (the intro reads it as its var 0) | 7 (Myst Island, dock) | — | — |

Var 105 in handlers holds wider values (a breaker lever's frame, the boiler pressure
while the tree's release is held); the redesigns of those controls drop them. The
fireplace page bit of 1001 and 1002 is set only by the good ending, together with every
other bit, so it can be derived from var 106; the "complete" bit is set on leaving a
book that holds the five age pages. Each age's var 102 and 103 are computed from 1000
to 1002 (below).

### Myst Island (`myst`)

| No. | Name | Kind, values | Initial | Written by, or computed from | Life |
|---:|---|---|---:|---|---|
| 0 | library bookcase shut | stored, 2 | 1 | scripts (set) | age |
| 1 | library stair picture | computed, 4 | 0 | var 0 and the ending: open or shut, and whether the books burned | — |
| 2–9 | marker switches: cabin, clock tower, dock, pool, gears, generator, observatory, rocket | stored, 2 each | 0 | scripts (toggle); var 4 also handler 198 | age |
| 10 | ship afloat | stored, 2 | 0 | handler 105 (courtyard boxes right) | progress: opens the way to Stoneship |
| 11 | cabin door open | stored, 2 | 0 | scripts | card |
| 12 | clock tower bridge raised | stored, 2 | 0 | handler 116 | age |
| 13 | tower at a recognised position | computed, 2 | 0 | 1100 at one of four angles | — |
| 14 | tower key plaque | computed, 5 | 0 | 1100: which of the four, or none | — |
| 15 | tower window view | computed, 7 | 0 | 1100, var 40, var 10 | — |
| 16 | tower ladder-top view | computed, 3 | 0 | 1100 | — |
| 17–22 | fireplace rows | parameter | — | handler 103's row word; the rows are 1101–1106 | — |
| 23 | fireplace pattern right | computed, 2 | 0 | every row at the engine's answer, as 1191 keeps it | — |
| 24, 25 | blue, red fireplace page present | computed, 2 | 1 | the page not in its book and not held | — |
| 26–33 | courtyard boxes | computed, 3 | 0 | 0 while var 105 is 0 (box not shown), else 1 shut or 2 open from a bit of 1107; opcode 0 flips the bit. The disc always shows the box: 1 or 2 ([puzzles.md](puzzles.md#myst-island-the-courtyard-boxes-and-the-ship)) | — |
| 34 | imager recording sound | computed, 3 | 2 | 1108–1110: the mountain or water recording, if not erased and on | — |
| 35, 36 | imager digits | computed, 10 | 5, 6 | 1108: the image of each digit, the digit less one and 9 for 0 | — |
| 37 | clock wheels picture | computed, 9 | 0 | 1111, 1112 | — |
| 40 | clock tower gears open | stored, 2 | 0 | handlers 127, 139 | progress: opens the way to Mechanical |
| 41 | dock vault | stored, 3: shut, open and empty, open with the page | 0 | handlers 113, 114, 198; opcode 3 | card |
| 43 | clock tower time | computed, 144 (the disc draws the tower's face at rest, 0, on every card but the hands' close-ups) | 0 | 1111 × 12 + 1112 | — |
| 44 | rocket power | computed, 3: none, wrong, right | 0 | 1131 (the voltage against the engine's answer), 1120 | — |
| 45 | imager showing the water | computed, 2 | 1 | 1108–1110 | — |
| 46, 47 | red, blue book page count | computed, 7 | 0 | 1001, 1002: the five age pages counted, or 6 once complete | — |
| 48 | dock switch against the ship | computed, 3 | 0 | var 4, var 10 | — |
| 49 | generator running | computed, 2 | 0 | 1131 | — |
| 51 | imager picture | computed, 5 | 2 | 1108, 1110: none or one of four recordings | — |
| 52–61 | generator buttons | computed, 2 each | 0 | bits of 1119 | — |
| 62–65 | generator and rocket dial digits | computed, 10 each | 0 | the voltage shown (the engine moves it towards 1131 a step at a time), 1131 and 1120 | — |
| 66 | generator lights | constant 0 | 0 | — | — |
| 67–69 | safe dial digits, left to right | stored, 10 each (the engine keeps the three as one number, the left dial its hundreds; kept here as the digits the dials show) | 0 | handler 121 | card: the safe's card and the close-ups of its dials |
| 70 | match | stored, 3: held, lit, none | 2 | scripts, handlers 147, 169, 182 | visit |
| 71 | observatory lights | stored, 2 | 1 | scripts | age |
| 72 | tree position | stored, 13 | 0 | the boiler and valve handlers over time (146–156, 128, 168) | age |
| 73–83, 88 | observatory date and time digits, afternoon | computed, 10 to 12 each (blank 10 where the engine shows no leading digit; the year's digits, 76–79, as their close-ups draw them, with no blank) | see code | 1126, 1127, 1134–1137, 1193, 1194, the setting's parts | — |
| 89, 91, 92, 300 | slider images | constant 1 | 1 | — | — |
| 93, 94 | breakers tripped | computed, 2 | 0 | 1120 | — |
| 95 | way out of the tree | computed, 3 | 0 | var 72 | — |
| 96, 97 | generator and rocket needles | computed, 25 | 0 | 1131, 1120 | — |
| 98 | pilot light lit | stored, 2 | 0 | handler 147 | progress: keeps the way to Channelwood open (the valve and the tree are free play once it is lit) |
| 99 | gas valve picture | computed, 6 | 0 | 1118 | — |
| 100, 101 | red, blue book | parameter | — | the book word of handlers 115 and 300 | — |
| 102, 103 | red, blue library page present | computed, 2 | 1 | the page not in its book and not held | — |
| 301 | piano key image | constant 0 | 0 | — (the engine leaves it undefined) | — |
| 302 | green book opened before | stored, 2 | 0 | `EXIT` of card 4168 | age |
| 303 | bookcase just moved | stored, 2 | 0 | scripts set it, handler 209 clears it | card |
| 304 | tower map drawn | stored, 2 | 0 | `INIT` of card 4378, handler 202 | card |
| 305–307 | boiler lit, boiler sound, fully pressurised | computed, 2, 28, 2 | 0 | var 98, 1118 | — |
| 308 | safe handle down | stored, 2 | 0 | scripts | card |
| 309 | tree stopped | stored, 2 | 0 | `INIT` and `EXIT` of the book cards; the redesign has no timer, so it can go | card |
| 310 | imager erase step | stored, 12; 2 on the disc, the erase button lit ([puzzles.md](puzzles.md#myst-island-the-dock-imager)) | 0 | `INIT` of card 4709, handlers 118, 199 | card |
| 1100 | tower position | stored, 360 (degrees); the disc keeps 5, none or one of the four ([puzzles.md](puzzles.md#myst-island-the-tower-rotation)) | 0 | handlers 106, 108, 202 | age |
| 1101–1106 | fireplace rows | stored, 256 each (eight buttons, the leftmost bit 7) | 0 | handler 103; `INIT` 211 clears them | card: the grid's card, its halves and the close-ups of its buttons ([puzzles.md](puzzles.md#myst-island-the-fireplace)) |
| 1107 | courtyard boxes open | stored, 256 (eight boxes, var 26 bit 0) | 0 | opcode 0 on var 26–33 | age |
| 1108 | imager selection | stored, 100 | 67 | handler 109 | age |
| 1109 | imager on | stored, 2 | 1 | handlers 109, 117 | age |
| 1110 | imager recordings erased | stored, 16 (four recordings, a bit each in the order of var 51's pictures from bit 0) | 0 | handler 118 | age |
| 1111, 1112 | clock hour, minute (five-minute steps) | stored, 12 each | 0 | handlers 186, 189 | age |
| 1113–1116 | clock gears (three, 3 each) and weight (10) | stored | 0 | `INIT` 212 from var 40, lever handlers | card |
| 1118 | gas valve | stored, 26 | 0 | handlers 146, 150, 153, 155 | age |
| 1119 | generator buttons | stored, 1024 (ten buttons, a bit each in the order of vars 52–61 from bit 0) | 0 | handler 120 | age |
| 1120 | tripped breaker | stored, 3: none, either | 0 | handlers 120, 142 | age |
| 1121–1125 | rocket sliders, left to right | stored, 36 notes each, 0 at the top (the engine keeps the height, 62 positions, from which it works out the note) | 35, the bottom (where the engine puts a slider never moved) | handlers 158–160, 219 | card: the rocket's panel and the close-ups of its sliders |
| 1126–1129 | observatory month (12), day (32), year (10,000), time in minutes (1,440) | stored; the disc keeps the month and the day, and the year and the time as 1134–1137, 1193 and 1194 ([puzzles.md](puzzles.md#myst-island-the-observatory)) | 0, 1, 0, 0 | handlers 129–137, 170–177, 192–197 | card: the observatory's panel and the close-ups of its parts |
| 1130 | book page | stored, 150 (the largest book) | 0 | handlers 101, 102, 190, 191, 200 | card: the combination book and the four journals |
| 1131 | generator voltage | stored, 100 (the sum of the weights of the buttons down) | 0 | handler 120 | age |
| 1132 | rocket powered | stored, 2: the voltage right and no breaker tripped (not the engine's: kept beside the generator for save codes) | 0 | handlers 120, 142 | progress: keeps the way to Selenitic open |
| 1133 | rocket sliders at their notes | stored, 32: a bit per slider, in the order of 1121–1125 from bit 0 (not the engine's: kept beside the sliders so that the lever reads one number) | 0 | handlers 158–160 | card: as the sliders |
| 1134, 1135, 1193, 1194 | observatory year's thousands, hundreds, tens and units (10 each) | stored (not the engine's: the year in the digits it is set by) | 0 | the observatory's step buttons | card: as 1126 |
| 1136, 1137 | observatory hour (24), minute within the hour (60) | stored (not the engine's: the time in the parts its digits show) | 0 | the observatory's step buttons | card: as 1126 |
| 1138 | observatory sky shown | stored, 4: the start date's, or one for each date the clues name (not the engine's) | 0 | handler 133 | card: as 1126 |
| 1139 | observatory month, day, hour and minute at the clues' dates | stored, 256: a digit from 0 to 3 for each, the month's the lowest, 0 for none and `k` for the `k`th of the part's values at the clues' dates (not the engine's: kept beside the parts so that the go button reads a flag for each) | 2 | the observatory's step buttons | card: as 1126 |
| 1142 | observatory viewer picture | computed, 8: the lights (71) times 4 plus the sky shown (1138) (not the engine's) | 4 | 71, 1138 | — |
| 1191 | fireplace rows at the pattern | stored, 64: a bit for each row, the top row bit 0 (not the engine's: kept beside the rows so that the fireplace's button reads one number) | 0 | handler 103 | card: as 1101 |
| 1195 | observatory year's digits at the clues' dates | stored, 256: as 1139, for the thousands (the lowest), hundreds, tens and units; the thousands are 1 at two of the dates, so they have two such values (not the engine's) | 32 | the year's step buttons | card: as 1126 |
| 1196, 1197 | clock face as the hands' close-ups draw it: the hour on the hour, twelve o'clock and the minute | computed, 144 (not the engine's) | 0 | 1111 × 12; 1112 | — |
| 1143–1190 | fireplace button pressed, row by row from the top left (not the engine's: each is a bit of its row, which the close-ups of the buttons draw) | computed, 2 each | 0 | the row (1101–1106) | — |

Not catalogued, as they change nothing the DVD keeps: the shown voltage (it follows the
real one), the observatory's slider positions (they follow the settings) and wanted date
(equal to the setting on entry), the rocket's lever and note playing, the butterflies
seen, the gulls, the match's one-minute timer and the tree's move timer (the redesigns
replace time with steps), and the zip-mode destinations visited.

The two ways to the other ages that are not a single variable, the rocket (1119, 1120,
1131, 1121–1125 right) and the tree (var 72 at the bottom), are puzzle state here. A save
code keeps the state that keeps such a way open: for Channelwood the pilot light (var
98), as with it lit the valve and the tree are free play, so a loaded code finds the
pilot lit and the way open; for Selenitic whether the generator powers the rocket
(1132), as the sliders are set again on each visit to their panel, and loading a code
with it set puts the generator's buttons on one combination that gives the right
voltage (1119, 1131), with no breaker tripped.

### Channelwood (`channel`)

| No. | Name | Kind, values | Initial | Written by, or computed from | Life |
|---:|---|---|---:|---|---|
| 0 | lever and handle images | constant 0 | 0 | — (image lists with no images) | — |
| 1 | pump bridge raised | stored, 2 | 0 | scripts (toggle) | age |
| 2 | first elevator up | stored, 2 | 0 | scripts (set) | age |
| 3, 7, 15 | water to the second elevator, to the pump, to the first elevator | computed, 2 | 0 | vars 8–14 match the valve setting that routes water there | — |
| 4 | water to the book room elevator | computed, 2 | 0 | vars 8–14 and var 6 | — |
| 5 | spiral stair lower door open | stored, 2 | 0 | scripts (set) | age |
| 6 | pipe bridge extended | stored, 2 | 0 | scripts (toggle) | age |
| 8 | tank valve open | stored, 2 | 0 | handlers 104, 122 | age |
| 9–14 | pipe valves | stored, 2 each | 0 | handler 112 (by `INIT` 202's valve) | age |
| 16 | spiral stair upper door open | stored, 2 | 0 | scripts (toggle) | age |
| 17 | holoprojector selection | stored, 4 | 0 | handler 117 | age |
| 18 | Sirrus's bed drawer open | stored, 2 | 0 | handler 118; `INIT` 203 clears it | card |
| 19–29 | water sounds along the pipes | computed, 2 each | 0 | vars 8–14 | — |
| 30 | door on this card open | stored, 2 | 0 | scripts | card |
| 31, 32 | pipe fork, book room pipe sound | computed, 3 | 0 | vars 8–14 (and var 6) | — |
| 33 | spiral stair upper door picture | computed, 3 | 0 | var 16, var 105 | — |
| 102 | red page and drawer | computed, 3 | 0 | var 18 and the page | — |
| 103 | blue page present | computed, 2 | 1 | the page | — |

Not catalogued: the levers' "fully pulled" flag, the valve handles' positions and the
per-card settings that `INIT` 201 and 202 record (constant per card).

### Mechanical (`mechan`)

| No. | Name | Kind, values | Initial | Written by, or computed from | Life |
|---:|---|---|---:|---|---|
| 0, 1 | Achenar's, Sirrus's throne panel open | stored, 2 | 0 | scripts (toggle) | age |
| 2 | Achenar's crate and blue page | computed, 4 | 0 | var 3 and the page | — |
| 3 | Achenar's crate open | stored, 2 | 0 | scripts (toggle) | age |
| 4 | staircase to the Myst book open | stored, 2 | 0 | scripts (toggle) | visit |
| 5 | fortress direction | stored, 4 | 0 (*guess*: south) | handler 205 | visit |
| 6 | fortress shows the big cog | computed, 2 | 1 | var 5 is south | — |
| 7 | elevator door open | computed, 2 | 0 | var 11 at the one open position | — |
| 10 | fortress staircase | stored, 2 | 0 | scripts (toggle) | age |
| 11 | elevator rotation | stored, 10 | 0 | handler 108 | age |
| 12 | elevator cog picture | computed, 6 | 5 | the cog's angle, which the redesign does not keep: it can show at rest | — |
| 13 | elevator floor | stored, 3 | 0 | scripts, handler 122 | visit |
| 14 | elevator going down | stored, 3: no, counting, too late | 0 | scripts, handlers 122, 126 | visit |
| 15 | code lock result | computed, 3: already open, right, wrong | 2 | var 4, vars 16–19 against the engine's answer | — |
| 16–19 | code lock shapes | stored, 10 each | 0 | opcode 0 (steps and wraps) | card: the lock's card and the close-ups of its wheels (the game keeps them for the age) |
| 20–22 | yellow, green, red crystal lit | computed, 2 | 0 | 1100 | — |
| 23 | player in the elevator cabin | stored, 2 | 0 | handler 122 sets it, opcode 0 clears it | card |
| 102, 103 | red, blue page present | computed, 2 | 1 | the page | — |
| 1100 | crystal lit | stored, 4: none or one of three | 0 | handlers 127–132 | card |

Not catalogued: the levers of the fortress and its simulator, the cog's angle, the
countdown's ticks and the bird's song timer.

### Selenitic (`selen`)

| No. | Name | Kind, values | Initial | Written by, or computed from | Life |
|---:|---|---|---:|---|---|
| 0–4 | sound emitters on: wind, volcano, clock, water, crystal | stored, 2 each | 0 | scripts (toggle) | age |
| 5 | receiver hatch open | stored, 2 | 0 | scripts | age |
| 6 | tunnel lights on | stored, 2 | 0 | scripts | age |
| 7 | maze runner display | computed, 4: entry, exit, no way forward, way forward | 0 | 1100 | — |
| 8, 18, 19, 27–29 | receiver viewer, arrow and button lights, maze door picture | constant 0 | 0 | — (drawn by handlers; on the disc, each receiver card's arrows read 1127–1136) | — |
| 9–13 | receiver source selected | computed, 2 each | 1, 0, 0, 0, 0 | 1101; on the disc, the card shown | — |
| 14–17 | receiver angle digits | computed, 10 each | 0 | the selected source's angle (1102–1106); on the disc, each source's card reads its own (1107–1126) | — |
| 20–24 | sound lock sliders | stored, reads as 1 (the disc reads the note); 10 notes each | 0 | the slider control, handler 114 | card: the lock's card and the close-ups of its sliders |
| 25 | maze runner direction | computed, 9: eight directions, or none at the entry and exit (the engine keeps it; on the disc it is part of the position) | 8 | 1100 | — |
| 26 | receiver sigma pressed | stored, 2 | 0 | handlers 102–109, 203 | card |
| 30 | maze runner door open | stored, 2 | 0 | scripts | visit |
| 31–33 | maze runner forward, turning and back allowed: the move leads elsewhere | computed, 2 | 1, 0, 0 | 1100 and the engine's maze table | — |
| 102, 103 | red, blue page present | computed, 2 | 1 | the page | — |
| 1100 | maze runner position: a place times 8 plus the heading, or the entry or exit | stored, 290 (the entry and exit among them) | 288 (the entry) | handler 100 | visit |
| 1101 | receiver source | stored, 5; not kept on the disc, where the card shown is the source | 0 | handlers 105–109 | card |
| 1102–1106 | receiver angle per source | stored, 3,600 (tenths of a degree) each; 39 stops on the disc | 0 | handlers 103, 104, 117 | card: the receiver's card and the cards of its other sources |
| 1107–1126 | receiver angle digits by source, thousands first (not the engine's) | computed, 10 each | 0 | the source's angle | — |
| 1127–1136 | receiver right and left arrow lights by source (not the engine's) | computed, 3 each: off, lit, lit near | 0 | the source's angle and its emitter | — |
| 1137 | sound lock sliders at the engine's notes (not the engine's) | stored, 32: a bit per slider | 4 (the middle slider's note is the top) | the sliders' steps | card: as the sliders |

Not catalogued: the receiver's turning direction, speed and blink counter, and the
sound lock's last note.

### Stoneship (`stone`)

| No. | Name | Kind, values | Initial | Written by, or computed from | Life |
|---:|---|---|---:|---|---|
| 0–2 | lighthouse, brothers' tunnels, ship cabin tunnel drained | computed, 2 each | 0 | 1100; opcode 0 selects that pump, or none | — |
| 3 | chest floating | computed, 2 | 0 | 1100, var 6, var 10 | — |
| 4 | lighthouse picture | computed, 3 | 0 | 1100, var 6, var 10 | — |
| 5 | trapdoor | stored, 3: open, shut, locked (*guess* for the order) | 2 | scripts | age |
| 6 | chest valve open | stored, 2 | 0 | scripts (toggle) | age |
| 7 | chest open | stored, 2 | 0 | scripts; `INIT` 207 clears it | card |
| 8 | key position | stored, 3 | 0 | scripts, handler 118; a held key is dropped on entering the age | age |
| 10 | chest full of water | stored, 2 | 1 | opcode 0 clears it | age |
| 11 | key picture | computed, 4 | 0 | var 7, var 8 | — |
| 12 | trapdoor can be unlocked | computed, 2 | 0 | var 5, var 8 | — |
| 13 | brothers' tunnels picture | computed, 4 | 0 | var 14, 1100 | — |
| 14 | power | stored, 3: off, on, failed | 0 | handlers 110, 116; set on entering the age (failed if var 15, else off); on the disc, the generator's handle's button turns it on and nothing times it | visit |
| 15 | tunnel side door open | stored, 2 | 0 | scripts | age |
| 16 | ship chamber light on | stored, 2 | 0 | handler 116; cleared on entering the age | visit |
| 17 | Sirrus's bottle drawer open | stored, 2 | 0 | scripts | card |
| 18 | brother's room door open | stored, 2 | 0 | handler 101; `INIT` clears it | card |
| 19 | brother's room door picture | computed, 3 | 0 | var 18, var 16 | — |
| 20 | Myst book on the cabin table | stored, 2 | 0 | scripts (toggle) | visit |
| 21 | drawer open | stored, 8 | 0 | scripts, handlers 104, 125 | card |
| 22–24, 26–28, 32 | drawer, telescope and battery meter images | constant 0 | 0 | — (drawn by handlers) | — |
| 29 | hologram on | stored, 2 | 0 | scripts | card |
| 30 | compass tunnel light | computed, 3 | 2 | var 14, var 16 | — |
| 31 | battery light | computed, 2: red, green | 0 | the battery; on the disc, green while var 14 is 1 | — |
| 33 | compass tunnel side door picture | computed, 3 | 0 | var 15, var 14 | — |
| 34 | torn-note drawer shut | stored, 2 | 1 | scripts | visit |
| 35 | bottom drawer and red page | computed, 3 | 2 | var 21, var 102 | — |
| 36 | ship chamber door picture | computed, 3 | 0 | var 105, var 16 | — |
| 102, 103 | red, blue page present | computed, 2 | 1 | the page | — |
| 1100 | pump | stored, 4: none, ship cabin tunnel, brothers' tunnels, lighthouse | 0 | opcode 0 on vars 0–2 | age |

Not catalogued: the battery's charge and timer (the redesign keeps the power on until a
game event), the telescope's angle, the hologram frame and the alarm loop.

### D'ni, intro and credits

| Archive | No. | Name | Kind, values | Initial | Written by, or computed from | Life |
|---|---:|---|---|---:|---|---|
| `dunny` | 0 | Atrus gone from the desk | computed, 2 | 0 | var 106 is "Atrus is away" | — |
| `dunny` | 1 | Myst book on the desk | computed, 3: unusable, bad ending, linkable | 0 | var 106 | — |
| `dunny` | 2 | arrival music | computed, 3 | 0 | 1100, var 106, the held page | — |
| `dunny` | 1100 | Atrus not seen yet | stored, 2 | 1 | cleared by the first read of var 2 | visit |
| `intro` | 0 | age to link to | computed, 8 | 7 | 1003 (the trapped endings read as Myst Island) | — |
| `credits` | 0 | credit slide | stored, 7 | 0 | handler 200, by time | card |
| `credits` | 1 | ending music | computed, 2 | 1 | var 106 is not the good ending | — |

Not catalogued: Atrus's away time (the redesign plays it as movies; until then, the hand's button stands for the wait).

## Bits

The DVD has 16 registers of 16 bits for the program, `g0`–`g15`: 256 bits
([dvd-limits.md](dvd-limits.md#limits)). The program needs some for itself: the current
scene for the dispatcher (one register), scratch for compare chains and arithmetic
(one), and, if an entered save code is not unpacked straight into the game's registers,
accumulators for it (one or two). The dvdauthor backend also keeps `g15` for buttons of
more than one instruction. That leaves 11 or 12 registers, 176 or 192 bits.

Stored bits per table, as the original keeps them (`Bits::of`; card bits are summed
over every card):

| Table | Progress | Age | Visit | Card (sum) | Card (largest card) |
|---|---:|---:|---:|---:|---:|
| global | 21 | — | — | 2 | 2 (var 105) |
| `myst` | 2 | 145 | 2 | 77 | 48 (fireplace, card 4162) |
| `channel` | — | 14 | — | 2 | 1 |
| `mechan` | — | 24 | 7 | 3 | 2 |
| `selen` | — | 90 | 14 | 1 | 1 |
| `stone` | — | 9 | 5 | 7 | 3 |
| `dunny` | — | — | 1 | — | — |
| `credits` | — | — | — | 3 | 3 |

**Verdict: as the original keeps its state, it does not fit.** Progress and age state
alone come to 305 bits (21 + 2 + 145 + 14 + 24 + 90 + 9); with the largest visit and
card state on top, about 370.

It fits in nine registers (144 bits) with all three of these, and one small saving:

1. **The planned redesigns' smaller ranges**: the tower as one of five positions (3 bits
   instead of 9), the observatory as a small set of dates (about 4 bits instead of 34;
   as lowered, the setting is kept in six parts on its card, 34 bits, with 2 for the
   sky shown and 9 for the parts at the clues' dates, card state like the dials below),
   the Selenitic receiver's angles in coarse steps (about 6 bits each instead of 12),
   the imager's erase as one armed flag.
2. **Dials kept only on their card**: the cabin safe's three digits (12 bits, card
   4100 and the close-ups of its dials), the rocket's sliders (30, card 4530 and the close-ups of its sliders), the observatory's date (45, card 4500 and the close-ups of its parts), the
   sound lock's sliders (20, card 1147), the receiver's angles (as lowered, 30 bits:
   39 stops for each of five sources, on card 1245 and the cards of its other sources,
   the source being the card shown) and Mechanical's code lock wheels (16, card 6267 and the close-ups of its
   wheels) reset to their start when the card is entered, so they share bits with the
   fireplace grid. The player sets a dial again on each visit to it.
3. **Other ages reset on entry**: the age and visit state of Channelwood, Mechanical,
   Selenitic, Stoneship and D'ni is reset whenever the age is entered, so the five ages
   share one pool with each other and with Myst Island's card state. The player redoes
   an age's puzzles on the second visit (for the other brother's page); Myst Island's
   state is kept throughout.

With them:

| Part | Bits |
|---|---:|
| Global progress: held page 4, two books 7 each, ending 3 | 21 |
| Myst Island progress and age: marker switches 8; bookcase, bridge, lights, pilot light, green book, ship afloat, gears open 1 each; tree 4; tower 3; courtyard boxes 8; imager 12; clock 8; gas valve 5; generator 12 | 67 |
| One shared pool, the largest of: Myst Island (match 2, fireplace grid 48, var 105 2) 52; Selenitic (age 7, visit 14, receiver card 34, var 105 2) 57; Mechanical (15, 3, 18) 36; Channelwood 18; Stoneship 19 | 57 |
| All | 145 |

That is one bit over; deriving the books' fireplace-page bits from the ending (2 bits)
brings it to 143, and keeping the imager's selection on its card (7 bits; it is shown
only on card 4709) to 136. Packing never splits a field across registers, so some bits
are lost to fragmentation: nine registers is the floor, ten the likely need, leaving
three or four for the program.

Ways to gain more, if needed:

- Card-local state that only changes the picture (the cabin door, the bookcase just
  moved, a drawer open) can be carried by which scene variant is showing instead of a
  register. The variant count allows it: such cards have a handful of variants each
  ([lowering.md › State variants](lowering.md#state-variants)).
- Neither backend uses dvdauthor's jumppad: the native authoring backend, brought
  forward because of the variant count
  ([decision 0003](decisions/0003-reachable-variants.md)), and the dvdauthor backend,
  which makes its own jumps between titlesets, so `g13`–`g15` go to the game as well
  (`g13`–`g14` with dvdauthor).
- The fireplace grid's 48 bits can be cut only by changing the puzzle (each button shows
  its state, so the grid needs one bit per button), and it is not the largest part of
  the pool: Selenitic is.
- Selenitic's receiver card holds 34 of its 57 bits; fewer angle steps shrink the pool.
  As lowered, its cards hold 30.

Items 2 and 3 are decided: the game keeps them. Item 1 follows the planned redesigns. The register allocation
([dvd-limits.md › Registers](dvd-limits.md#registers)) keeps `g0`–`g3` for the program
(the scene, scratch, and two accumulators for an entered save code), which leaves eleven
registers (176 bits, `g4`–`g14`) with dvdauthor and twelve (192) with the native backend; it packs the IR's variables, whose ranges and lives come from
`ld_myst::catalogue`.
