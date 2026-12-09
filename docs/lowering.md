# Lowering to the IR

`ld_myst::lower_stack` turns a stack's navigation graph ([navigation.md](navigation.md))
into an `ld_ir::Disc` for the stills-only walkthrough: no game state, no puzzles, no
sound, every card shown as its default image.

## Scenes

Every card reachable from the start card becomes a scene, except the dead ends (below).
The scene's ID is the card ID and play starts on the start card's scene.

The scene's still is the card's default image: its single image, or the first of the
images a variable picks from. It is the `PICT` with the image's ID or, if the archive has
none, the `WDIB`. The still is named by the SHA-256 of the resource's bytes, as stored
in the archive; `Lowering::stills` maps each hash back to the resource, for the media
stage. The scene's source size is that of the decoded image.

## Buttons

Every edge of a scene's card becomes a button: the `Navigation` hotspots and the
`Conditional` hotspots that go to a card with every variable at 0. The button's ID is
the hotspot's position in the card's `RLST`, its rectangle the hotspot's rectangle,
copied unchanged in the card image's pixels (it may reach outside the image), and its
action `GoTo` the edge's card.

The button's hint comes from the hotspot's cursor with every variable at 0:

| Cursor | Hint |
|---|---|
| turn left (400) | `left` |
| turn right (500) | `right` |
| forward (200), pointer (100), default (0) or none | `forward` |
| open or closed hand (600, 700) | `use` |
| anything else: back (300), zip (999), pages, matches, … | `other` |

*Guess:* the default cursor is the hand pointing up, the same image as the pointer and
forward cursors, so a hotspot that shows it, or has no cursor entry, moves forward.

`Action` and `Unknown` hotspots, and `Conditional` hotspots with no edge, become no
button.

A card with more than 36 buttons, the most a DVD menu can hold, is an error.

## Dead ends

A dead end is a reachable card with no buttons, so that play would stop there, or whose
buttons all lead to dead ends. Dead ends are found over and over until none are left,
and are left out with the buttons that lead to them. This leaves every other card
reachable: a way from the start card never passes through a card with no way on. A
start card that is a dead end is an error.

## Report

The lowering report lists the number of scenes and buttons, the most buttons of one
scene, the hotspots of the lowered cards that became no button by class (a
`navigation` hotspot is counted when it leads to a dead end), and the dead ends.

## Myst Island

From card 4134, by the ignored test `ld-myst/tests/real_lower.rs`:

| | Count |
|---|---:|
| Reachable cards | 240 |
| Scenes | 240 |
| Dead ends left out | 0 |
| Buttons | 809 |
| Most buttons on one scene | 8 |
| Distinct stills | 237 |
| Hotspots of the scenes with no button: `action` | 176 |
| … `unknown` | 164 |
| … `conditional` (no edge) | 17 |
| … `navigation` (leading to a dead end) | 0 |

The disc is valid, and every reachable card is a scene. Card 4143, the end of the dock
by the marker switch, is where the start card's hotspot 5 leads, and six buttons lead to
it: from cards 4022, 4134, 4149 (two), 4520 and 4717. Every hotspot that leaves it runs
age handler 198 before going to its card. That handler changes nothing the walkthrough
needs ([navigation.md](navigation.md#hotspot-classes)), so those four hotspots are
navigation and 4143 has buttons. Treated as state changing, they left 4143 with no
buttons, a dead end, and the disc without the start card's way forward.

Stills are 544×333 (219 scenes), 544×332 (20) and 545×334 (1). Button hints: 341
`forward`, 186 `right`, 184 `left`, 98 `other`.

## State variants

Every look a card can have is its own still, and since a DVD menu cannot hide a
button, every set of live buttons it can have on a still is its own menu.
`ld_myst::Variants::count` counts, for every card, the distinct stills and the distinct
menus (a still with its set of live buttons) that the game's state can give it. The
lowering does not use the count yet: it tells whether the authoring backend can hold
the game ([decision 0003](decisions/0003-reachable-variants.md)).

### Method

For each card, the count collects the places that depend on state:

- **Looks:** the card's image block (image mode 1), the image list of every image
  switch (hotspot kinds 8 and 10–12), and state that age handlers draw without an
  image list on the card ([handlers.md](handlers.md)): the fireplace grid, the clock
  gears and weight, the tower's line on the map, the observatory's view, the rocket's
  and the sound lock's sliders, the imager, the fortress's gears, the maze runner's
  window, the receiver's dish, Stoneship's drawers, battery gauge and telescope, and
  the pages of the library's books (one still per page; the page count is the first
  argument of the book's `INIT` handler).
- **Buttons:** the branches of switches (a value whose branch is empty leaves no
  button), hotspots that `INIT` handlers enable by a variable (the ship, the tree's
  alcove, Mechanical's passages and staircase, Stoneship's drawers), and hotspots that
  scripts on the card turn on and off (opcodes 19, 20 and 23).

Each variable is traced back to the stored state it is computed from (the catalogue's
"computed from", [variables.md](variables.md#catalogue)), with the planned redesigns'
ranges: the tower as one of five positions, the observatory as 16 dates, the imager
erase as one flag, the receiver's angle in 64 steps, the telescope as 8 views, the
Mechanical elevator's cog at rest. Places whose variables share stored state form a
group. A group's count is the number of distinct looks (and of looks with their
buttons) over every combination of its variables' values, one by one if there are at
most 2²⁰ combinations, else each variable on its own with the counts multiplied; and
never more than the number of combinations of the stored state behind the group.
Groups multiply. Entries of an image list that draw the same part of the same image
count once. Hotspots switched on and off on the card add the sets of enabled hotspots
that clicks can reach from the data's flags and the `INIT` script, counting every
branch of a switch whatever its variable holds; a script that leaves the card does not
count, as the flags are read afresh on entry.

The count is an **upper bound**:

- Variables are taken as free within their ranges, so combinations the game cannot
  reach are counted (for example every tower position whatever the marker switches,
  or every voltage with every breaker), and two places of one group that depend on the
  same state only through a common source still count their combinations.
- Hotspots switched on and off by scripts count as independent of the variables they
  follow (Stoneship's drawers: 32 stills give 416 menus).
- Every card of the archives counts, reachable or not, and a still shared by two cards
  counts twice.
- Sounds, cursors and movies are not looks; movies that end on a card (Phase 4) are.

Not counted: the zip-mode hotspots (530 on the disc), which are never shown on the disc
([decision 0003](decisions/0003-reachable-variants.md)).

The rules for state that does not fit the registers (every age but Myst Island reset on
entry, single-card dials reset on entering their card) change no count: every value of
those variables is still reachable while the player is in the age or on the card.

### Numbers

From the archives of the known disc, by the ignored test
`ld-myst/tests/real_variants.rs`. The four **combination panels** are counted apart:
the fireplace grid (card 4162, 48 buttons: 2⁴⁸ looks), the rocket's five sliders (4530:
36⁵ looks, twice as many menus), the sound lock's five sliders (1147: 10⁵) and
Mechanical's code lock (6267: 10⁴). Each shows the combination of several controls at
once, and no backend can give each combination a still; on the disc each control gets a
close-up of its own instead, about 1,800 stills for the four
([decision 0003](decisions/0003-reachable-variants.md)).

| Archive | Cards | Cards that vary | Stills | Menus |
|---|---:|---:|---:|---:|
| `myst` | 309 | 141 | 11,425 | 11,494 |
| `channel` | 382 | 130 | 590 | 630 |
| `mechan` | 205 | 35 | 255 | 261 |
| `selen` | 222 | 27 | 3,495 | 3,495 |
| `stone` | 177 | 103 | 438 | 1,043 |
| `dunny` | 26 | 7 | 35 | 37 |
| `intro` | 4 | 1 | 11 | 11 |
| `credits` | 1 | 1 | 7 | 7 |
| All, without the panels | 1,326 | 445 | 16,256 | 16,978 |

Most of it is on a few cards:

| Card | Stills | What |
|---|---:|---|
| `myst` 4297 | 3,072 | generator: ten buttons, the voltage dials and the breakers |
| `selen` 1191 | 2,610 | maze runner: the window's view at each position and direction |
| `myst` 4378 | 2,560 | tower map: eight marker switches, the tower's line, the library |
| `myst` 4100 | 2,000 | cabin safe: three digits and the handle |
| `myst` 4003, 4010, 4014, 4172, 4176, 4193, 4197, 4206 | 1,888 | the clock tower's time, seen from eight places |
| `selen` 1245 | 640 | sound receiver: source, angle and sigma button |
| `myst` 4113 | 540 | clock tower gears and weight |
| `myst` 4709 | 400 | imager: two digits and the erase button |
| `myst` 4059 | 150 | combination book: 150 pages |
| The other 1,307 cards | 2,396 | |

Without these and the panels, the game needs 2,396 stills and 3,118 menus; the cards
above add 13,860 of each.

## Checkpoint states

`ld_myst::Checkpoints::count` counts the states a save code has to tell apart: the
progress lives of the catalogue (the held page, the pages in each book, the ending) and
Myst Island's ways to the other ages (the ship afloat, the gears open, and the save
code's own "Selenitic reachable" and "Channelwood reachable"), at an arrival point.

- Each of the ten age pages is in its place or in its brother's book; a book's
  "complete" bit follows from five pages, and the fireplace bit from the ending.
- The hand holds nothing, the white page, a fireplace page, or an age page not in a
  book.
- The ending is undecided, or the good ending (every page in both books, nothing
  held). The other endings end the game, and the states between them are inside
  D'ni's scene, not at an arrival point.
- The arrival point is the Myst Island library, one of the four ages (which needs its
  way there) or D'ni.

| | States |
|---|---:|
| Pages and hand, undecided: Σ over the 2¹⁰ sets of pages in books of (4 + pages not in a book) | 9,216 |
| … and the good ending | 9,217 |
| × the four ways (16) | 147,472 |
| × the arrival points (16 + 4 × 8 + 16 = 64 combinations of ways and point) | 589,888 |

589,888 states need 20 bits as one number, or 22 as separate fields (pages 10, hand 4,
ways 4, ending 1, arrival point 3): with the check symbol, 5 or 6 symbols. One still per
state is out of reach for any backend; save codes are shown one symbol per screen, 32 ×
the code's length screens (160 to 192).
