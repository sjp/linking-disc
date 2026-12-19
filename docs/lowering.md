# Lowering to the IR

`ld_myst::lower_stack` turns a stack's navigation graph ([navigation.md](navigation.md))
into an `ld_ir::Disc` for the stills-only walkthrough: no game state, no puzzles, no
sound, every card shown as its default image. `ld_myst::lower_stack_with_state` lowers
the same stack with the read side of the game's state: a still for each look a card's
state can give it, and buttons shown only in the states where their hotspot leads
somewhere ([Lowering with state](#lowering-with-state)). `build` uses the stateless
lowering until the compiler supports state.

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
| Buttons | 813 |
| Most buttons on one scene | 8 |
| Distinct stills | 237 |
| Hotspots of the scenes with no button: `action` | 172 |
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

Stills are 544×333 (219 scenes), 544×332 (20) and 545×334 (1). Button hints: 345
`forward`, 186 `right`, 184 `left`, 98 `other`.

## Lowering with state

`ld_myst::lower_stack_with_state` lowers what a card looks like and where its hotspots
lead in each state of the game, and gives the hotspots that change state buttons with
effects. Hotspots of puzzles that need a redesign get no button yet.

### Variables

Each stored value of the catalogue ([variables.md](variables.md#catalogue)) that a
lowered condition reads becomes an IR variable with the catalogue's range and initial
value, and its number as ID: for state shared by every age and for Myst Island's own;
another age's own variable has the number plus the age's place in the order of the
save code's checkpoints (Stoneship 1, Mechanical 2, Selenitic 3, Channelwood 4, D'ni
5) times 65,536, so that the ages' variables stay apart on a disc that holds them all.
The card scratch value (var 105), which each card uses for its own purpose, is one
variable per card: ID card × 65,536 + 105, with as many values as the card's longest
switch or image list on it has entries (at least 2). Card IDs start at 1,000, so the
two never meet.

| Catalogue life | IR life |
|---|---|
| progress | `progress` |
| age, on Myst Island | `game` |
| age in any other age, and visit | `local` to every scene of the age (reset on entering it, as decided) |
| card | `local` to the scenes of the cards whose data names the variable, or on which the lowering reads or sets it (the engine's own state, such as the combination book's page) |
| var 105 | `local` to its card's scenes |

A read of a catalogue number lowers by its kind: a constant, a parameter or a "stored,
reads as *c*" gives its value; a stored value its variable; a computed value a
condition on the stored state it is computed from, for those below. Other computed
values, and the values that only time an animation (the tower map drawn, the blink
phases on cards 4378 and 4500), read as their initial value; the report lists the
computed ones.

| Myst Island var | Computed from |
|---|---|
| 1 | the bookcase (var 0) and whether the books are gone (ending 4) |
| 13–16 | the tower's position (1100), and for 15 also the gears open (var 40) and the ship afloat (var 10): [puzzles.md](puzzles.md#myst-island-the-tower-rotation) |
| 24, 25, 102, 103 | the page not in its book, not held, and the books not gone |
| 46, 47 | the red and the blue book (1001, 1002): the five age pages in it, or 6 once it is complete; they pick the message the book plays ([Story clips](#story-clips)) |
| 26–33 | the box's bit of 1107 (var 26 bit 0), the box always shown: [puzzles.md](puzzles.md#myst-island-the-courtyard-boxes-and-the-ship) |
| 37 | the clock's hour and minute step, each modulo 3 |
| 43 | the clock's hour × 12 + minute step |
| 1196, 1197 | the clock's face on the hands' close-ups: hour × 12; the minute step |
| 48 | the dock switch (var 4) against the ship (var 10) |
| 93, 94 | the tripped breaker (1120) |
| 44, 49, 52–65, 96, 97 | the generator's buttons down (1119, a bit each for 52–61), its voltage (1131) and the tripped breaker (1120): [puzzles.md](puzzles.md#myst-island-the-generator-and-the-circuit-breakers) |
| 95 | the tree's position (var 72) |
| 99, 305, 307 | the pilot light (var 98) and the gas valve (1118) |
| 34–36, 45, 51 | the imager's selection (1108), whether it is on (1109) and the recordings erased (1110): [puzzles.md](puzzles.md#myst-island-the-dock-imager) |
| 73–83, 88 | the observatory's month (1126), day (1127), the year's thousands, hundreds, tens and units (1134, 1135, 1193, 1194), hour (1136) and minute (1137): [puzzles.md](puzzles.md#myst-island-the-observatory) |
| 23, 1143–1190 | the fireplace grid's rows (1101–1106) and which are at the pattern (1191): 23 while all six are, 1143–1190 a button's bit of its row: [puzzles.md](puzzles.md#myst-island-the-fireplace) |

| Channelwood var | Computed from |
|---|---|
| 3, 7, 15, 19–29, 31 | the tank valve and the pipe valves (vars 8–14), by where they send the water |
| 4, 32 | the same and the pipe bridge (var 6): [puzzles.md](puzzles.md#channelwood-the-water) |
| 33 | the spiral stair's upper door (var 16), 1 while it is open |
| 102, 103 | the page held and the books (1000–1002), and for 102 Sirrus's bed drawer (18): [puzzles.md](puzzles.md#the-ages-pages) |

| Stoneship var | Computed from |
|---|---|
| 0–4, 11, 12 | the part drained (1100), the chest's valve and water (vars 6, 10), the chest open (7), the key (8) and the trapdoor (5): the pump's buttons, the chest floating, the lighthouse's and the key's pictures, and the trapdoor unlockable: [puzzles.md](puzzles.md#stoneship-the-pump-and-the-lighthouse) |
| 13, 19, 30, 31, 33, 36 | the power (var 14), the ship's chamber light (16), the part drained, a room's door (18), a side door (15) and the cabin door's card's scratch value (105): [puzzles.md](puzzles.md#stoneship-the-generator-and-the-compass-rose) |
| 35, 102, 103 | the page held and the books (1000–1002), and for 35 the drawer open (21): [puzzles.md](puzzles.md#the-ages-pages) |

| Mechanical var | Computed from |
|---|---|
| 7 | the elevator's step (var 11), 1 at the step the door opens at: [puzzles.md](puzzles.md#mechanical-the-elevator-rotation) |
| 6 | the fortress's direction (var 5), 1 at the direction at which the doorways show the big cog: [puzzles.md](puzzles.md#mechanical-the-fortress-rotation) |
| 2, 102, 103 | the page held and the books (1000–1002), and for 2 Achenar's crate (3): [puzzles.md](puzzles.md#the-ages-pages) |
| 20–22 | fixed at 0: the crystals are shown unlit |

| Selenitic var | Computed from |
|---|---|
| 7, 25, 31–33 | the maze runner's position (1100): the window, the compass, and whether forward, a turn and back lead elsewhere in the engine's table: [puzzles.md](puzzles.md#selenitic-the-maze-runner) |
| 1107–1126 | a receiver source's angle (1102–1106), its digits: [puzzles.md](puzzles.md#selenitic-the-sound-receiver) |
| 102, 103 | the page held and the books (1000–1002): [puzzles.md](puzzles.md#the-ages-pages) |
| 1127–1136 | a receiver source's angle and its emitter (vars 0–4), its arrows' lights near the engine's angle |

Selenitic's receiver's source lights and digits (9–17) are not read: each of the receiver's cards
shows one source, lit, and reads that source's own digits and lights
([puzzles.md](puzzles.md#selenitic-the-sound-receiver)). Mechanical's
lock result (15) is not read, as the code lock's button is the redesign's
([puzzles.md](puzzles.md#mechanical-the-code-lock)). The safe's digits (67–69) are kept as stored state of the safe's card
([puzzles.md](puzzles.md#myst-island-the-cabin-safe)).

### Looks

A card's look is its image, picked by the image block, with the image lists of its
image switches (hotspot kinds 8 and 10–12 whose flag bit 0 is set) drawn over it in
hotspot order. The value picks an entry as in [variables.md](variables.md#how-a-value-picks).
An entry draws a part of an image at the top-left corner of the hotspot's rectangle,
over the smaller of the two sizes: the part its rectangle gives, whose rows count from
the bottom of its image (rows *h* − bottom to *h* − top, top-down, for an image *h*
high), or with no rectangle the part under the hotspot's rectangle. Image `0xFFFF` is
the card's own image, and image 0 draws nothing (*guess*: no image has that ID, and the
tree's list has it where the tree is out of sight). The images and their rectangles
were checked by eye against the composited stills (the clock's face and wheels, the
marker switches, the boiler).

An `INIT` handler may draw what the card does not: image lists whose hotspot does not
draw itself, or a line. `lower_state.rs` lists those the disc draws, as parts of the
card's looks: on Myst Island's tower map, handler 202 draws the buildings of the four
marker switches the tower's positions are lined up with (image switches on vars 2, 4,
6 and 9), and the tower's line, by its position (1100); on Selenitic's receiver and the cards of
its sources, handler 203 draws the arrows' lights (on vars 18 and 19 in the data, and
on each card its own source's, 1127–1136). A line is drawn over the parts
(`Still::lines`), and a still with one is named with it. On the combination book
(card 4059), handler 200 draws the spread shown, by the book's page (1130): its first
two arguments are the number of spreads and the first spread's image, the others
following it, each drawn whole with its top-left corner at (157, 113), where it lines
up with the first spread on the card's picture
([puzzles.md](puzzles.md#myst-island-the-combination-book)). On the library's journals
(4047, 4060, 4068, 4080) the same handler draws the page shown, by the same variable, at
(0, 0): each page is a whole picture, the first the card's own
([puzzles.md](puzzles.md#myst-island-the-library-journals)).

The clock tower's gears and weight (card 4113) are drawn by the engine with movies held
at a picture; the disc draws each gear's movie and the weight's at the picture of its
position or step (1113–1116), at the movie's place, after the lines
(`Still::movies`, from `gears.rs`), and only over the card's own picture (the gears
shut), as its picture of the gears open shows them open. A still with one is named
with the movie, the picture's time and the place; the build decodes the picture with
the pinned ffmpeg (`ld_media::movie_picture`).

A combination panel's card and the close-ups of its controls each draw only their own
control, the others at their initial values, where drawing them all would give a look
for each combination (`at_rest` in `lower_state.rs`, as decided for the panels): Myst
Island's cabin safe, generator, rocket and observatory, Mechanical's code lock
(card 6267, whose four wheels would give 10,000 looks) and Selenitic's sound lock (card
1147, whose five sliders would give 100,000). The rocket's and the sound lock's sliders
are drawn by their knob at each note's height on the track (`rocket::SliderPanel`).

Every combination of the values of the reads is tried, at most 65,536 per card. Reads
that share stored state (the clock's wheels and time, the gas valve's picture and the
boiler) are tried together over that state when it has at most 4,096 combinations, so
that looks the state cannot give are not made. The scene's still is the look at the
start of a new game, and each other look is a variant whose condition holds exactly in
the combinations that give it: values that give the same rest are merged, and a read
that does not change the look in that branch is left out. A set of a variable's values
is tested as one comparison or a range where it can be, and otherwise one equality per
value in it, or, when fewer values are outside it, per value outside it.

A still with nothing drawn over its image is named by the SHA-256 of the image's bytes,
as in the stateless lowering. A composited still is named by the SHA-256 of a text that
lists the hash of its image and, for each part drawn over it, the hash of the part's
image and the two rectangles; `Lowering::stills` gives each still's image and parts, and
the media stage draws them with `ld_media::composite`. A part that redraws the card's
own image in place is dropped.

### Buttons

| Hotspot | Buttons |
|---|---|
| zip mode (flag bit 3) | none: zip mode is never shown ([decision 0003](decisions/0003-reachable-variants.md)) |
| a control (kinds 10–12) or a hover area (13) | one per thing its puzzle's cases do, on the part of the hotspot its redesign gives it ([Actions](#actions)), or none: left for its puzzle |
| the target of an `INIT` handler that gives it buttons | as a control's: Myst Island's 216, the tree's picture ([Actions](#actions)) |
| plain, or a script that goes to a card | one, to the card |
| a script that changes state | one for each thing it does: [Actions](#actions) |
| a script of one handler call that a redesign gives buttons | as a control's: Myst Island's journals, 101 and 102 ([Actions](#actions)) |
| a switch on a variable | one per thing its branches do (the same card, or the same effects and card), shown for the values whose branch does it |
| "destination or card" (opcodes 2, 12, 13) | one to the destination, for 0, and one to the card |
| zoom in (17) and zoom out (18) | below |

A hotspot is shown only while it is enabled. It is enabled if its flag bit 1 is set,
or the card's `INIT` runs a handler that enables it under a condition (Myst Island 204:
the ship, while var 10 is not 0; 217: the tree's alcove, while var 72 is within the
handler's two arguments). A hover area, and the target of an `INIT` handler that
gives it buttons, is always enabled, as is Myst Island's match (card 4103, hotspot 4),
which only the matchbox's lid enables, by a script that changes nothing but the
picture (`OPENED` in `lower_state.rs`), and Channelwood's step into the book room's
elevator from below (card 3230, hotspot 2), which only its door's script enables. Scripts of the card's hotspots that turn it on or off
(opcodes 19, 20, 23) tie it to the variable the same script sets: a hotspot disabled in
the data is enabled for the values that the scripts turning it on set, and one enabled
in the data for every value but those that the scripts turning it off set. A hotspot
switched by scripts that set no variable, or by a flip, is taken as the data has it,
except where a script turns it on as it changes a variable through a handler or a
toggle, which `ENABLED_WITH` in `lower_state.rs` ties to a value of the variable:
Stoneship's way into a brother's room once handler 101 opens its door (cards 2255 and
2294, var 18) and the Myst book on the ship's cabin's table once it is raised (card
2080, var 20), both at 1; Channelwood's Sirrus's bed drawer (card 3318, var 18: the
drawer at 0, its red page and the button that shuts it at 1). Mechanical's thrones' ways
through (cards 6220, 6226 and 6238) are enabled by their card's `INIT` handler 200
while the panel's variable it names in its variable word is not 0, whatever the data
says.

A hotspot that the data enables and that lies wholly under an earlier hotspot of the
card that is always enabled (enabled in the data, not zip mode, and switched by nothing
on the card: no script turns it on or off, no `INIT` handler takes it as its target,
and no table ties it to a variable) gives no button: the engine finds the earlier one
first wherever the player clicks, so no player can use it. Hotspots that an `INIT`
handler or a redesign gives buttons of their own are kept, and so are those a redesign
changes on its copies of a card (the sound lock's close-ups lead back by hotspot 7). On
the real disc these are 15: Myst Island 4359 hotspot 2 and 4690 hotspot 3; Channelwood
3050 hotspot 7, 3155, 3170, 3270 and 3347 hotspot 2, 3237 hotspot 4 and 3535 hotspot 1;
Mechanical 6002 and 6052 hotspot 4 and 6094 hotspot 3; Selenitic 1147 hotspot 7 (the
turn left under the sound lock's button), 1179 hotspot 2 and 1191 hotspot 3. Each
duplicates the earlier hotspot's way or lies under a button; the report counts them
with the hotspots dropped.

A button's ID is the hotspot's position in the card's `RLST`, plus 100 for each
further card the same hotspot goes to; its hint comes from the cursor as in the
stateless lowering. A card may have more than 36 buttons as long as at most 36
hotspots give buttons, and the compiler takes the scene as long as none of its looks
shows more than 36.

### Actions

A script's entries are followed in order, from the state the hotspot is used in. Each
entry may split the states into cases, and each case ends as a list of effects and
either a card to go to or none. A case with effects and no card gives a button that
shows the scene again with its new state (hint `use`); one that goes to a card gives a
button to the card with the effects run first. A case with neither gives no button,
unless it plays sounds ([Click sounds](#click-sounds)).

| Entry | Lowers to |
|---|---|
| set a variable (opcode 1) | `Set` |
| set a variable (1) to 0 on Stoneship's side doors (15) | `Set`, and with the power failed (14 = 2) the power `Set` off ([puzzles.md](puzzles.md#stoneship-the-generator-and-the-compass-rose)) |
| toggle a variable (0) | `Toggle`, on a variable of 2 values; on a courtyard box (Myst Island 26–33), `Add` of its bit to 1107 while it is shut and `Subtract` while it is open; on a wheel of Mechanical's code lock (16–19), `Add` of 1, going round; on Stoneship's pump buttons (0–2), `Set` of the part drained (1100) to the button's while another or none is drained and to none while it is; on the chest's water (10), `Set` to 0; on the key (8), `Set` held (1) while put down (2) and the other way; on the key in the open chest (11), `Set` held while in the chest (0) and the other way ([puzzles.md](puzzles.md#stoneship-the-pump-and-the-lighthouse)) |
| take a page (3) | below |
| link to another age (40) | a move to the scene the link arrives in, when the age is on the disc ([The whole game](#the-whole-game)); otherwise nothing: the hotspot is left as a link to another age |
| go to another stack (41) | nothing: the hotspot is left as a link to another age |
| an age handler the lowering carries | its cases, below |
| an age handler that changes no state ([navigation.md](navigation.md)) | nothing |
| an age handler of a puzzle | nothing: the hotspot is left for the puzzle |
| any other handler | nothing: the hotspot is left as unknown |
| a sound (24, 27, 31, 41, 42) | no effect: the button plays it ([Click sounds](#click-sounds)) |
| anything else (movies, drawing, enabling hotspots) | nothing |

A switch's condition, and each case's, is read in the state the hotspot is used in:
a condition on a variable that an earlier entry has set is turned back into one on the
state before it (*preimage*). A change to a value that reads as fixed, or to a
variable that no condition reads, is left out (but not one to the game's progress,
which save codes and the pages screen read wherever play is: the good ending fills the
books on D'ni, where nothing reads them), and a button left with no effects and
no card is dropped. A change to a computed value is left as unknown, unless a handler
of a puzzle runs in the same script.

Taking a page swaps it with the page held (1000): a page in its place, read through a
formula (`state.rs`: 24, 25, 102, 103), gives two buttons, take it (`Set` held to the
page) while it is there and put it back (`Set` held to 0) while it is held. The dock
vault (41) holds the white page while it is open with it (2): taking it shuts the
vault (1) and sets held to 13.

The pages screens ([dvd-limits.md › The pages screens](dvd-limits.md#the-pages-screens))
list the pages some button of the lowering sets held to, by colour and place ("Red
library page", "White page"), and in the red (1001) and blue (1002) books the age pages
of that colour among them, by place (bit 0 the library); a fireplace page is never
listed in a book, as putting it in ends the game.

| Myst Island handler | Cases |
|---|---|
| 113 (dock switch turned off) | with the other seven marker switches on, the vault opens: with the white page (2), or empty (1) while the page is held or the books are gone |
| 114 (dock switch turned on) | with all eight on, the vault shuts (0) |
| 198 (way out of the dock) | the vault open: the dock switch is set on (1), the vault shuts |
| 115 (red and blue books) | a page of the book held: its bit is added to the book's pages (1001, 1002) and held set to 0, then the cover; the fireplace page held: the losing card; otherwise the cover |
| 300 (leaving a book's cover, `EXIT` of cards 4363 and 4371) | the book's five age pages in (with or without the fireplace page): its "complete" bit (64) is added |
| 169 (match) | the match goes out (70 = 2) |
| 203, 220 | the card's scratch value set to 0 |
| 209 | 303 set to 0 |
| 202 (the tower map's loop) | none: what it draws is in the map's [looks](#looks) |
| 109, 117, 118 (the dock imager's digits, play and erase buttons) | as [puzzles.md](puzzles.md#myst-island-the-dock-imager) gives them; 199, 208 and 312, which only stop and start its sequence and movies, none |
| 120 (the generator's buttons) | as [puzzles.md](puzzles.md#myst-island-the-generator-and-the-circuit-breakers) gives them, the button named by the variable word of the card's copies; 210 and 307, which only move the needles, none |
| 158–160, 163–166, 157/161/162 (the rocket's sliders, lever, book and piano keys) | as [puzzles.md](puzzles.md#myst-island-the-rocket) gives them, a slider named by the image switch word of the card's copies; 219, 220 (the scratch value set to 0, above), 308 and 205, which only place the sliders and stop sounds, none |
| 129–132, 134–137, 170–177, 192–197 (the observatory's sliders and buttons), 133 (its go button) | as [puzzles.md](puzzles.md#myst-island-the-observatory) gives them; 214, which only places the sliders and blinks the go button, none |
| 103 (a button of the fireplace grid, named by its row's variable word and its column's bit) | its bit of its row (1101–1106) flipped (`FlipBits`), with no condition; 211 (the grid's `INIT`), which lets the buttons out, none: the rows are kept only on the grid's cards ([puzzles.md](puzzles.md#myst-island-the-fireplace)) |
| 105 (after a courtyard box is opened or shut) | the boxes open (1107) at the engine's answer: the ship afloat (var 10 = 1); at any other: sunk (0) ([puzzles.md](puzzles.md#myst-island-the-courtyard-boxes-and-the-ship)); 201, which only remembers the box's sound, none |
| Channelwood 104, 122 (the tank valve) | opens it (var 8 = 1) and shuts it (0) |
| Channelwood 102 (stepping into an elevator) | goes to the card of its second argument |
| Channelwood 201, 202 (`INIT`: the hotspot a lever runs, the valve a handle sets) | none: they name what the card's controls work, below |
| Channelwood 117 (the holoprojector's buttons) | the recording (var 17) set to its argument ([puzzles.md](puzzles.md#the-ages-pages)) |
| Channelwood 118 (Sirrus's bed drawer), 203 (`INIT` of his room's cards) | the drawer open (var 18 = 1), and shut (0) |
| Mechanical 100 (after a throne's panel is toggled) | none: the way through is enabled by the panel's variable, as its card's `INIT` handler 200 does |
| Mechanical 204 (`INIT` of the elevator room) | none: the cog is drawn at rest |
| Mechanical 205 (`INIT` of the fortress's rotation room), 206 and 209 (`INIT` of the simulator) | none: the speed lever's button turns the fortress, and the simulator keeps nothing |
| Selenitic 105–109 and 111 (the receiver's source buttons and the sound after them), 102 (its sigma button), 203 (its `INIT`) | none: the card shown is the source, and the sounds are for later ([puzzles.md](puzzles.md#selenitic-the-sound-receiver)) |
| Selenitic 113, 112, 114 (the sound lock's sliders) | as [puzzles.md](puzzles.md#selenitic-the-sound-lock) gives them, a slider named by its image switch word; 204 (its `INIT`), which only places the sliders, and 115 (its button), whose hotspot has the redesign's buttons, none |
| Selenitic 100 (the maze runner's moves, named by the variable word) | the engine's table's move from each position where it leads elsewhere: a turn as a step of the position (`Add` or `Subtract`) and a move forward or back as setting it, each for the positions it is made from ([puzzles.md](puzzles.md#selenitic-the-maze-runner)) |
| Selenitic 110 (the maze runner's door button) | goes to its second card at the entry (1100 = 288) and to its first at the exit (289); elsewhere none |
| Selenitic 101 (the maze runner's hint sound), 200–202, 205, 206 (the cockpit's `INIT`) | none: the hint button plays the place's hint sound as a clip held over the look shown ([puzzles.md](puzzles.md#selenitic-the-maze-runner)), and the entry only notes the cockpit's parts |
| Stoneship 118 (the lighthouse's stairs) | the key held (var 8 = 1): it falls to their foot (2) ([puzzles.md](puzzles.md#stoneship-the-pump-and-the-lighthouse)) |
| Stoneship 207 (`INIT` of the chest's card) | the chest shut (var 7 = 0) |
| Stoneship 101 (a brother's room's door) | the door open (var 18 = 1) |
| Stoneship 116 (the compass rose's buttons) | its argument 1: the ship's chamber lit (var 16 = 1); otherwise the power failed (14 = 2) and the chamber dark (16 = 0) ([puzzles.md](puzzles.md#stoneship-the-generator-and-the-compass-rose)) |
| Stoneship 202, 204 (`INIT` of the battery), 203, 205, 206 (`INIT` of the tunnels) | none: the gauge is not drawn, and the alarm is for later |
| Stoneship 104 (a drawer slid shut), 125 (the drawer open shut first) | no drawer open (var 21 = 0); 103 and 111 (a drawer slid open), which draw it, and 209 (`INIT` of Achenar's chest), none: the card draws the drawer var 21 names ([puzzles.md](puzzles.md#stoneship-the-chests-of-drawers)) |
| D'ni 200 (`INIT` of Atrus's room, 5014) | the ending not decided (106 = 0): Atrus asks for the page (1) with the white page held (1000 = 13), the bad ending (3) with anything else; run by the moves into the room ([puzzles.md](puzzles.md#dni-the-ending-with-atrus)) |
| D'ni 101 (Atrus's hand) | Atrus asking (106 = 1): he is away (2) and nothing is held (1000 = 0); away: he is back, the good ending (4), with every bit of both books set (1001 = 1002 = 127) |
| D'ni 100, 300 (`EXIT` of Atrus's room) | none |
| Mechanical 126 (stepping out of the elevator at the top waits for the countdown), 124 (the rotation room's call button stops the gears' movie) | none: the disc does not time the countdown, and the rest of each script moves the elevator ([puzzles.md](puzzles.md#mechanical-the-elevator-escape)) |

A bit known to be clear is set with `FlipBits`: a page held is never in its book, so
flipping its bit sets it, and leaves the other bits as they are rather than carrying
into them, which the check follows bit by bit
([dvd-limits.md › Taking the state apart by components](dvd-limits.md#taking-the-state-apart-by-components)).

A control, which the game drives with the mouse held, gets buttons only where a puzzle's
redesign gives them for its three handlers (mouse down, drag, mouse up) together, in
`actions.rs`: each button takes the hotspot's rectangle, or one of the bands of equal
height it is cut across into, and has cases, lowered as a script's; each case gives a
button that shows the scene again. On Myst Island these are the tower on the map (106,
107, 108): one button that steps the tower to its next position
([puzzles.md](puzzles.md#myst-island-the-tower-rotation)); and the combination book's
left page (191, 100, 180) and right page (190, 100, 180): three buttons each, cut
across the page, that turn back or forward by one page and by five (`Subtract` and
`Add`, clamped at the ends) and to the first or the last (`Set`)
([puzzles.md](puzzles.md#myst-island-the-combination-book)); and the clock tower's
gear levers (126, 144, 127 and 126, 145, 127): two buttons each, cut across the lever,
that pull it or pull and hold it, turning the gears (`Add`, going round) and letting
the weight down (`Add`, clamped), or opening the gears at the engine's positions; and
its reset lever (138, 139, 140): one button that sets them back
([puzzles.md](puzzles.md#myst-island-the-clock-tower)); the boiler's valve wheels (146,
148, 149 and 150, 148, 151) and those under the tree (153, 152, 154 and 155, 152,
156): one button each that turns the gas valve a step (`Add` and `Subtract`, clamped);
and the tree's pressure release (128, 167, 168): one button that lets the tree sink a
position down to the island
([puzzles.md](puzzles.md#myst-island-the-cabin-boiler-and-the-tree)). On Channelwood a
control may be named by the card's `INIT` handler with a variable word: a pipe valve's
handle (111, 110, 112 and its other views' 114, 113, 112 and 116, 115, 112), which
`INIT` 202 names with its valve, is one button that flips the valve. A lever whose drag
handler is 108 runs the hotspot that the card's `INIT` 201 names, which the player
cannot click: the lever gets that hotspot's buttons, lowered as a click on it would be,
on the lever's rectangle (the pump bridge, the elevators and the stair door, each
working only with the water at it); levers whose drag is 107 or 125 only make a sound
and get none ([puzzles.md](puzzles.md#channelwood-the-water)). On Mechanical the
elevator room's lever (106, 107, 108) is one button that turns the elevator a step
(`Add`, going round) ([puzzles.md](puzzles.md#mechanical-the-elevator-rotation)), and
the rotation room's speed lever (109, 110, 111) one button that turns the fortress to
the next direction (`Add`, going round); its brake (112, 113, 114) and the simulator's
levers (115 to 120) get none
([puzzles.md](puzzles.md#mechanical-the-fortress-rotation)). On Selenitic the
receiver's arrows (103, 116, 117 and 104, 116, 117) are one button each that steps the
angle of the source the card shows a stop up or down (`Add`, going round)
([puzzles.md](puzzles.md#selenitic-the-sound-receiver)), and the sound lock's sliders
(113, 112, 114) are, as the rocket's, a button showing the slider's close-up, and on
the close-up two bands that step it a note up or down (`Subtract` and `Add`, clamped),
keeping the bitmask of the sliders at their notes
([puzzles.md](puzzles.md#selenitic-the-sound-lock)). On Stoneship the generator's
handle (108, 109, 110) is one button, while the power is off or failed, that turns it on
(`Set` 14 to 1) ([puzzles.md](puzzles.md#stoneship-the-generator-and-the-compass-rose));
the telescope (105, 106, 107) and Achenar's hologram's slider (113, 114, 115), which only
move a view, get none, as does Mechanical's bird's crank (101, 102, 103), which only
plays its song ([puzzles.md](puzzles.md#the-ages-pages)). Buttons of one
hotspot that do the same are one button only within one band.

A hover area (kind 13), which the game drives by the pointer entering and leaving it,
gets buttons in the same way for its two handlers together: on Myst Island the side of
the matchbox (181, 182), which strikes a held match, and the boiler's pilot (185, 147),
which a lit match lights; the courtyard boxes' (183, 184), which show the box, give none,
as the disc always shows it, and so do Stoneship's cloud orbs (121, 122), which play a
movie, and Mechanical's crystals (127 to 132), which light, shown unlit. An `INIT` handler may give buttons to the hotspot it names
as its target, which the game does not let the player use: Myst Island's 216, on each
card that shows the tree, gives the tree's picture one that moves the tree a position
with the boiler's pressure, as time does in the game. A hotspot whose click script is a
single handler call may get buttons in the same way: on Myst Island the journals' left
and right pages (101 and 102), with the combination book's three buttons each, by the
journal's pages (the first argument of the card's `INIT` handler 200); as the page's
clamp stops at the combination book's last page, five pages forward go to a journal's
last (`Set`) from the pages within five of it
([puzzles.md](puzzles.md#myst-island-the-library-journals)). A puzzle's redesign may
also give a hotspot buttons in place of its script, by card and hotspot
(`hotspot_buttons` in `actions.rs`): on Mechanical the elevator's middle button at the
top (card 6120, hotspot 2), one button that starts the escape's countdown and, while it
counts, rides down to the middle of the shaft
([puzzles.md](puzzles.md#mechanical-the-elevator-escape)), and the code lock's button
(card 6267 and its close-ups, hotspot 4), one button that opens the staircase at the
answer and shuts it once open ([puzzles.md](puzzles.md#mechanical-the-code-lock)); on
Selenitic the sound lock's button (card 1147 and its close-ups, hotspot 5), one button
that shows the door open with every slider at its note
([puzzles.md](puzzles.md#selenitic-the-sound-lock)).

The card's `INIT` effects that hold in every state (entries with no condition) become
the scene's `on_enter`. An `INIT` entry that changes state under a condition on state
shared beyond the card (not its scratch value) is run by every button that goes to the
card, after the button's own effects and the `EXIT` entries of the card it leaves, as
an `EXIT` entry is: each case splits the button. On D'ni, entering Atrus's room so
decides the ending (handler 200); on every other card such entries change nothing. The `EXIT` script's entries are followed after those of every
button that leaves the scene, as if they came after the button's own: each case of an
entry splits the button, and the states no case covers keep a button without its
effects. An `EXIT` entry the lowering does not carry changes nothing. The handlers left for puzzles are listed by puzzle in
`actions.rs` (none since the fireplace grid was lowered); the report counts the hotspots
and branches left for each.

### Zoom

A card zoomed into from several cards becomes one scene per card it is zoomed into
from, with ID that card × 65,536 + the zoomed card. The zoom in goes to its own copy,
and the zoom out goes back. The other way, a variable remembering the card zoomed in
from, costs register bits and, as a DVD menu cannot hide a button, still needs a menu
for each card the zoom out can go back to; the copies need the same menus and no bits,
and their stills are the card's own. On Myst Island the copies add 10 scenes: card 4396
(eight cards zoom into it), 4484 (three) and 4500 (two).

### Reachability and dead ends

Reachability and dead ends work on pairs of a scene and a state of the variables its
reads use. A button arrives in the states of its target that its effects give: a
variable that the button sets, that the move resets (by its life) or that the target's
`on_enter` sets has that value; one the scene left reads keeps the value it had; any
other can have any value it can hold. A variable can hold its initial value and the
values that effects set it to, or any value if an effect toggles or adds to it. A
button with no card arrives in its own scene, with its effects run.

State that only a hotspot left for a puzzle changes keeps its initial value, so the
cards behind that puzzle are not reached until the puzzle is lowered.

States with no button that leads to a live state are taken out over and over until
none are left; a button is not shown in the states where its target would have no
live state. Scenes not reached from the start, in its state at the start of a new
game, are left out and listed in the report as dead ends. A scene may still show no
button in some state of its variables: the report lists such scenes as waiting, and
`Disc::validate` reports them as `NoWayOut`.

### The whole game

`ld_myst::lower_game` lowers every age into one disc. Each age is lowered with its
state from the card play starts on in it (`start_card`: Myst Island's dock, and for the
other ages the card a link to them arrives on), and the ages' scenes and variables are
put together; play starts on Myst Island's dock.

A link (opcode 40) names an age by its index in the engine's table of ages
(`ld_myst::LINKS`, [handlers.md](handlers.md#myst-island-myst)): 0 Selenitic (card
1282), 1 Stoneship (2029), 2 Myst Island's library (4396, the copy zoomed into from
4329), 3 Mechanical (6122), 4 Channelwood (3137), 6 D'ni (5038) and 7 Myst Island's
dock (4134). A link to an age on the disc is a move to the scene it arrives in, a cut
until the linking movies come in, with the effects of the entries before it and of the
card's `EXIT` script; its button counts as a way on for the age's dead ends. A link to
anything else (the intro, the credits, the trapped endings) is left. Lowering one age
alone leaves every link.

Card IDs are in blocks of a thousand per age, so scene IDs, zoom copies included, stay
apart; variables have an age part ([Variables](#variables)). A variable that several
ages use (the held page, the books, the ending) is one variable. Each age's
`local` variables are local to the age's scenes, so entering the age from another
resets them (as decided: every age but Myst Island resets its state when entered). The
save code's checkpoints are the arrival scene of each age (`ARRIVAL_CARDS`, in that
order), each with the age's scenes as its region, so that a code shown in an age names
its arrival; the pages screens list the pages of every age's buttons.

Each age's reachability is worked out on its own, from its arrival in the state a new
game starts in. The ages other than Myst Island are reached from the island only
through links behind its puzzles, so until those are lowered, play reaches them only by
a save code that names their arrival.

From the real disc, with `build` (the check typing the code of each checkpoint; the
menus are those compiled before pruning, and the menus kept those left after it):

| Age | Scenes | Buttons | Stills | Scenes reached | Menus | Menus kept |
|---|---:|---:|---:|---:|---:|---:|
| Myst Island | 276 | 869 | 2,143 | 276 | 2,474 | 621 |
| Stoneship | 64 | 202 | 73 | 60 | 82 | 60 |
| Mechanical | 123 | 368 | 152 | 123 | 181 | 131 |
| Selenitic | 147 | 419 | 162 | 147 | 183 | 183 |
| Channelwood | 261 | 768 | 396 | 144 | 532 | 147 |
| D'ni | 25 | 63 | 29 | 25 | 32 | 25 |
| The game | 896 | 2,689 | 2,955 | 775 | 3,484 | 1,167 |

with 69 variables in 77 bits, and 207 menus more for the disc's own screens (204
kept). The whole game's check finishes, taking its state apart
([dvd-limits.md › Taking the state apart](dvd-limits.md#taking-the-state-apart)).
Explored alone and state by state, each age but Myst Island finishes (Stoneship 2,008 states, Mechanical 22,062,
Selenitic 1,050,081, Channelwood 11,945, D'ni 933), and pruning leaves out of Channelwood
117 of its 261 scenes; Myst Island alone passes 30 million states. Most scenes not
reached are behind puzzles not yet lowered (such as Selenitic's sound receiver and
lock, Mechanical's rotations and Channelwood's water), and the ages themselves are
reached from Myst Island only through its puzzles.

### Report

The report gains a `state` section: the number of IR variables, guarded buttons,
scenes with variants and variants, composited stills, zoom copies, zip-mode hotspots,
the actions lowered, left for each puzzle (and as links to other ages) and left as
unknown, hotspots never enabled, the states with no
button and the scenes waiting in them, and the computed variables read at their
initial value with the number of places that read each.

With every age lowered, the whole game leaves no action for a puzzle or as unknown.
What the report still lists, and why:

- Hotspots never enabled: on Myst Island 7 (above); on Channelwood 8, the hotspots
  that the levers run (card 3161 hotspot 6; 3246, 3247, 3252, 3256, 3259 and 3262
  hotspot 1; 3385 hotspot 2), which the player cannot click: their buttons are on the
  levers ([Actions](#actions)).
- Hotspots wholly under an earlier one, which give no button
  ([Buttons](#buttons)).
- Things that only play a movie or a sound, which give no button until movies come
  ([puzzles.md](puzzles.md#the-ages-pages)).

### Myst Island, with state

From card 4134, by the ignored test `ld-myst/tests/real_lower_state.rs`:

| | Count |
|---|---:|
| Cards lowered | 385 |
| Scenes (with 10 zoom copies) | 395 |
| Dead ends left out | 0 |
| Buttons | 3,031 |
| … shown under a condition | 577 |
| Most hotspots with buttons on one scene | 31 |
| Variables | 77 |
| Scenes with variants | 209 |
| Variants | 3,914 |
| Distinct stills | 4,204 |
| … composited | 3,874 |
| Zip-mode hotspots | 105 |
| Actions lowered | 1,485 |
| … left for puzzles | 0 |
| … left as links to other ages | 10 (the Selenitic book on the rocket's panel and its five close-ups, the Stoneship book in the ship's cabin, the green book to D'ni, and two others) |
| … left as unknown | 0 |
| Hotspots never enabled | 7 (4134's hotspot 3: its `INIT` handler 204 names hotspot 2; the observatory's go button on the close-ups of its parts) |
| States with no button | 40 (all on the tree's alcove, 4630, where the way out, var 95, is read apart from the tree's position it is computed from: combinations of the two that the tree cannot give) |

The variables: the library bookcase (0), the marker switches (2–9), the ship (10), the
cabin door (11), the clock bridge (12), the gears (40), the dock vault (41), the match
(70), the observatory lights (71), the tree (72), the pilot light (98), the ending (106),
the safe's handle (308), the imager's erase button lit (310), the held page and the books (1000–1002), the tower (1100), the
fireplace grid's rows (1101–1106), the courtyard boxes (1107), the imager (1108–1110), the clock (1111, 1112), the gears and their weight
(1113–1116), the gas valve (1118), the generator (1119, 1131), the breakers (1120), the
rocket's sliders (1121–1125), whether the rocket is powered (1132) and which sliders are
at their notes (1133), the observatory's date and time (1126, 1127, 1134–1137, 1193,
1194), the sky shown (1138) and the clues' dates its parts are at (1139, 1195), the page of the combination book and the journals
(1130) and the scratch value of the cards that keep one.

The dock's marker switch (4143, var 4) is the switch seen in playback: a button
toggles it and shows the scene again, and the scene has a variant for each value.
With the seven other switches on, toggling it off also opens the vault (113), and the
white page can be taken from it.

No card is a dead end. The two trapped endings (4739, 4741), where a fireplace page
put in its brother's book leaves the player, have no way on in the game; each keeps
its one hotspot as a button that shows the card again (`TRAPPED_ENDINGS` in
`actions.rs`), so that play reaches them, and the remote's Title and Menu keys lead on
from there. Each puzzle's lowering reaches its cards. The ship (4022–4034) is reached since the
courtyard boxes are lowered, and the matchbox (4103), behind the cabin's safe, is reached since the safe is lowered, with a
close-up of each dial (41001 to 41003), and the rocket (4528–4539) since the generator
is, with a close-up of each button (42970 to 42979); the rocket's panel has a close-up
of each slider (45300 to 45304) and its piano two halves (45320, 45321), and the
observatory's panel a close-up of each part of its date and time (45000 to 45007). The
clock's two hands each have a close-up (40030, 40031), copies of the shore's card, as
the tower's views draw the face at twelve.

The cards differ from the stateless lowering's 240:

- 64 more are reached, behind a branch other than the one for 0, a hotspot enabled
  under a condition or an action: the clock tower's bridge and gears (4009–4018, 4111,
  4113) and the stairs inside the gears (4286–4290), the library's books and shelf
  (4035–4091, 4377), the covers of the red and blue books (4362, 4363, 4370, 4371),
  the tower's keys (4447–4450), the observatory's zoomed views (4490–4498), the dock
  forechamber (4670–4710) and the matchbox (4103).
- 26 are the close-ups the lowering adds, of the safe's dials, the generator's
  buttons, the rocket's sliders, the halves of its piano and the parts of the
  observatory's date.

Against the [count](#state-variants), the 286 cards have at most 11,396 stills, the
combination panel among them (4162) left out; the lowering gives them 3,540 distinct
stills (a zoom copy's stills are its card's). Every other card matches the count
exactly. The difference, 7,856 stills:

| Cards | Lowered | Counted | Why |
|---|---:|---:|---|
| 4297 (generator) | 159 | 3,072 | the redesign draws the buttons at rest on the generator's card, with the dials (a voltage, and the rocket's dial at 0 or not), and each button on a close-up of its own (42970–42979, 2 stills each) |
| 4530 (rocket panel) | 181 | 60,466,176 | a combination panel: the redesign draws the sliders at rest on the panel's card, and each slider on a close-up of its own (45300–45304, 36 stills each) |
| 4378 (tower map) | 160 | 2,560 | the redesign draws only the four buildings the tower's positions are lined up with, and neither the blinking tower nor the label |
| 4100 (safe) | 2 | 2,000 | the redesign draws the dials at rest on the safe's card, and each on a close-up of its own (41001–41003, 20 stills each with the handle) |
| 4113 (gears) | 2 | 540 | the gears and the weight are drawn by movies held at a frame, so the card's own images show only whether the gears are open |
| 4709, 4698 (imager) | 203 | 430 | the panel's 200 (a selection, lit or not) and the imager's 3; the count also draws the imager's movies (51, 45) |
| 4500 (observatory) | 684 | 32 | the count takes the date as 16 dates; the redesign draws the digits at rest on the panel's card with the view of each of four dates by the lights (8 stills), and each part's digits on a close-up of its own, drawn lit (45000–45007, 10 to 60 stills each) |
| 4097, 4098 (boiler) | 38 | 96 | combinations the pilot light and gas valve cannot give together |
| 4601, 4632 (tree) | 17 | 22 | positions whose entries draw the same |

The first six rows are puzzle state; each puzzle's lowering adds its stills, or, for
a redesign, the stills it keeps. The last two are combinations the state cannot give,
or entries that draw the same.

### Clips

A movie record whose movie is listed in `ld_myst::CLIP_MOVIES` becomes a clip of its
card's scenes. One that loops (third word 1) is the motion of the looks it is shown on
([Looping movies](#looping-movies)). A movie hotspot (kind 6) that does not loop, and
that its sixth word says starts when the card is shown, is played once over the card's
own still each time play arrives on the card (`Scene::clips`), unless a button plays it
(the engine holds those paused at their first picture until a handler plays them: the
bird's crank, the generator's handle, the orbs). It goes where the record's first two
words put it (a signed left edge and the top edge less one, less 10,000 where it is
more; [formats/scripts.md](formats/scripts.md#a-movies-seven-words)), and lasts as long
as the table says. The lowering lists how each clip is made, the movie, the still and
the place, by the hash of a text of the three (`Lowering::clips`). The table lists the
synthetic test disc's two movies, under `qtw/synth/`, which no edition has, and every
movie of the game that the disc plays. The movies played once as a hotspot is used are
given to its buttons ([One-shot clips](#one-shot-clips)).

The whole game (`lower_game_with_movies`) adds the movies and sounds of linking, and the
opening, which no hotspot plays:

- **Linking.** A button that goes to a scene of another age is a link. It plays
  (`Action::clips`) the linking sound of the age it goes to, over a black picture the
  size of a card, then that age's fly-by (`ld_myst::FLY_BYS`), in the middle of a black
  card, then arrives. An age's linking sound is the sound that the links into it
  (opcode 40, third argument) name, an `MSND` of its own archive or the `MSND` an `MJMP`
  of that ID names; the clip lasts as long as the sound, from its `WAVE` header. The
  game's trigger for the fly-bys is not in the archives: the disc plays them on every
  link into their age ([decision 0004](decisions/0004-media-on-disc.md)); D'ni has
  none. Enter skips the fly-by, and with it what is left of the sound.
- **The opening** (`Disc::opening`, `ld_myst::OPENING`), on first play: the
  publisher's and the developer's logos and the intro, each in the middle of a black
  card, then the opening book's panel over the intro's card of the open book (image 3
  of `intro.dat`), where its movie hotspot puts it; then play lands on the first card,
  Myst Island's dock. Enter skips the rest of it.

The opening and the fly-bys play only where the source has their movies (the build
checks the extracted files), so the synthetic test disc, which has none, and has no
linking sound, has no linking clips or opening. Their lengths are in `CLIP_MOVIES`.
How each is made is a `ClipSource`: a movie or none (a picture held for as long as the
sound plays), over a still of the lowering, an image of an archive or black, at a place
or in the middle, with the movie's own sound or a sound resource. A clip made as the
first clips were (a movie over a still at a place) keeps its name.

### Looping movies

The movies that loop while a card is shown are the motion of its looks (a motion menu,
with the look's buttons live), composited over each look's still (`loops.rs`). Every
movie record that loops (third word 1) loops on the looks it is shown on: a movie
hotspot on all of its card's looks, a branch of a switch on the looks in which the
switch's variable picks it, as a switch picks a branch. These are Channelwood's
windmills and the water in its pipes (37 movies, one a card), Selenitic's fountain and
its two fires, the linking books' panels (Myst Island's three library books and each
age's book back to Myst Island, D'ni's only after the good ending), the water the
imager shows, seen on the way to it (var 45), Atrus at his desk seen from elsewhere in
D'ni (var 0: not while he is away; and by the ending on card 5010), and the brothers'
messages and endings: a brother's book loops the message of its page count (var 46 or
47), and each trapped ending its brother's last message, as the game does while the
card is shown. A look is a still and the movies that loop on it, so a card whose
movie changes with a value the still does not show has a look for each (a brother's
book has seven, all of one still).

The engine loops some movies itself, named by no record; `loops.rs` lists them with
the `INIT` handler that plays them and the value that picks them:

- **The gulls** over three cards of Myst Island while the ship is sunk (var 10 at 0;
  handlers 213, 215, 222), at the top of the picture: on the dock at the engine's fixed
  place on the right, on the other two in the middle of the range it picks from at
  random. The engine waits 13 to 30 seconds between gulls, at random; the disc flies
  them one after another.
- **The cabin boiler's fire** (handler 218), close up (4098) and from the door (4097),
  while it burns (var 305: the pilot lit and the valve open), its part from 201 to
  1,900 of the game's 600ths of a second. With the valve shut the engine loops only a
  sixth of a second of the pilot's flame, which the disc leaves out. **The gauge** is
  held at its last picture while the pressure is over the tree's balance (var 307), as
  the engine draws it; it is drawn into the still. The engine moves it over time as
  the tree moves, which the disc's tree, moved a press at a time, has no time for.
- **The imager's water** (`vltwater`, handler 208) while the imager shows it (var 45).
- **The end of Atrus's message in the green book** (handler 221): after the message
  that plays as the book is opened ([Story clips](#story-clips)), its last part
  loops, of the first message (var 302 at 0, 113,200 to 116,400 of the game's 600ths
  of a second) or of the later one (8,800 to 9,700); after the good ending, only the
  loop.

A movie held at a picture the state chooses is drawn into the look's still, as the
clock's gears are ([Looks](#looks)): Mechanical's fortress gears at the direction the
fortress faces (var 5; their movie holds two directions 3 s apart, and loops round),
Achenar's hologram where it has risen while it is on (Stoneship, var 29), and the
boiler's gauge.

Where several movies loop on one look, they play together as one clip of several
(`ClipSource::layers`), each again until the longest has played. A motion plays its
movie whole each time the look's menu is entered, also after the pause menu.

### One-shot clips

The movies the game plays once as a hotspot is used, ending on the look it leaves (the
rides, doors, stairs and bridges, the fireplace and the bookcase, the clock's gears, the
imager's pictures, the chest and its key, the snake box), are played by the buttons of
those hotspots (`Action::clips`): the lowering with state gives them their clips once
every scene and button is made (`ld_myst`'s `ONE_SHOTS` table, in `one_shots.rs`). For
each hotspot, the table gives the clips its buttons play, chosen by catalogue numbers the
card reads before the press (the imager's recording, the side a bridge or a door is on)
and, for a hotspot whose buttons go to different cards, by the card a button goes to;
and what each movie plays over:

- **the look of the button's card** in the state the press leaves (a door opening shows
  the card around it as it is once open), or of the card the button goes to (the library's
  stairs moving after the bookcase has turned);
- **a picture the game's script draws first**, whole (the library elevator's ride, the
  fireplace turning back, Mechanical's elevator), an image of the archive.

Where a button is shown in states in which its clips, or the looks they end on, differ,
the button becomes one copy per set of clips, each shown in its own states (the copies'
conditions are factored as the buttons' own are, over every combination of the values
that choose the clips and the looks; states the button is never shown in go with the
largest copy). A hotspot that changes nothing (the snake box, Sirrus's desk, the temple's
pinwheel, the chest's key while the chest is not afloat) has no button of its own; it
gets one on its rectangle where none of its buttons is shown, which plays the clips and
shows the card again (`ButtonHint::Use`). No state changes: the copies do what the button
did.

Some movies hold two moves, and the game plays one part of them: the bridge by the pump
and the pipe bridge in Channelwood (raised or drawn in, then back), the Myst book in
Stoneship's cabin (risen from the table, then sunk), Mechanical's fortress staircase, its
elevator's window (the shaft passing by from the top to the bottom and back, in four
parts) and the elevator seen from outside (down, then up). Where the script gives the
times (Stoneship's book, Mechanical's window and elevator, in the game's 600ths of a
second) the table has them in milliseconds; elsewhere the engine holds them and the table
has the picture where the movie turns back, found by comparing each picture with the
first. Channelwood's stair door and Stoneship's chest valve play their movie forwards to
open and backwards to shut. A part is a clip of its own (`ClipSpan`), with the part of the
movie's sound it covers, if the movie has one and plays forwards; the one-shot movies
played in parts have none.

The clock tower's gears (card 4113) play several movies at once: a lever turns two
gears and lets the weight down, and the reset lever turns all three and winds the weight
up. Their buttons play one clip of all the machine's movies together over the card's own
picture (the gears shut), each at its place (`ClipSource::layers`, made with
`ld_media::LayeredClip`): every gear and the weight is drawn where it stands, moving or
held, so the clip starts on the look before the press and ends on the look after it,
whose still draws them the same way ([Looks](#looks)). The clip is worked out from the
gears, the weight and var 40 before and after the press, in place of the table's cases
(`one_shots::Composed`, from `gears.rs`): a pull turns its gear and the middle one a
position each (half a second of each gear's movie) and the weight a step, together;
held, the middle gear and the weight go on once more after that; if the gears are then
at the engine's positions, the weight drops to the floor and the gate opens, together.
The reset lever turns each gear on to where it starts, winds the weight up (its movie
backwards) and, if they were open, shuts the gate (its movie backwards). Each state the
lever's buttons are shown in has its own clip, so its buttons become a copy for each
([puzzles.md](puzzles.md#myst-island-the-clock-tower)); most of those states no play
reaches, and the build leaves their looks and clips out
([dvd-limits.md](dvd-limits.md#pruning-the-menus-no-play-reaches)).

Selenitic's maze runner (`maze.rs`, `MAZE`) works its clips out the same way, from the
car's position before and after the press, but as clips one after another
(`Compose::Pieces`): a move's movies, each in the cockpit's window over the card's own
picture, then, after a move forward or back, the hint sound of the place arrived at,
held over the cockpit's look there (`Piece::Sound`, a clip with no movie that holds the
look's still for as long as the sound plays; the lowering gives the sounds, read from
the archive). The hint button is a hotspot that changes nothing, so it gets a button of
its own, which plays the place's hint sound over the look shown. The moves' and the hint's
buttons are copied for each position they are shown at rather than for each set of clips
(`Composed::apart`): a copy then names only its position, where one for the scattered
positions that play the same movies would have a long condition. Outside the range of
the cockpit's copy it is in, a position shows as the copy reads it
([dvd-limits.md](dvd-limits.md#scenes-split-into-copies)).

The movies the engine scrubs or simulates are played as a clip per step of their
redesigns ([puzzles.md](puzzles.md)): Mechanical's fortress gears turning on to the
next direction (`hcgears`, the part from the direction the fortress faced), the
elevator rotation's cog turning and running down (`lwrgear2`), the bird's crank turned
once and its song (`birdcrnk`, `s_bird`), and the simulator's start-up movie as its card
is shown (`holoon`; its simulation changes nothing, and its levers have no button);
Stoneship's generator handle cranked once (`generatr`), Achenar's hologram rising as it
is turned on and sinking as it is turned off (`achholo`, 0 to 400 and 1,800 to 2,000 of
the game's 600ths of a second, as its button's script gives them; the slider that scrubs
it has no button), and the cloud orbs spinning once (`sirsphee`, `sirsphww`; the game
spins them while the pointer is over them). The elevator's cog movie `lwrgears`, a turn
of the cog that the engine repeats while the lever is held, is not played: the disc's
press plays the cog running down. The garden's butterflies (`gar4wbf2`, card 4256),
which handler 206 plays from the card's record the first time the card is shown in a
session, play on every arrival at the card (the disc keeps no session); `gar4wbf1`, of
the same place and size, is named by no record and no handler, and is not played.

Not played: the library elevator's `libelev`. No script or handler of the archives names
it (the movies the engine plays are named only in the engine); the library elevator's
rides, the only place it could belong, play `libup` and `libdown`, and its first
picture is the window at the bottom, where the ride down ends. It is taken to be unused.

The lowering report lists, for every movie the scenes play, the number of places that
play it (`StateReport::movies`: a scene that plays it on arrival or as a look's motion,
or a button).

### Story clips

The 31 story movies (the brothers' messages and endings, Atrus's green book, the
imager's recording of him, Channelwood's monitor and hologram recordings, and Atrus's
scene in D'ni) are lowered by the one-shots' machinery (`story.rs`), each where the game
plays it and chosen by the state the game chooses it by:

- **By a hotspot's buttons** (`STORY`, and the imager's play button in `ONE_SHOTS`):
  the imager's Atrus recording (var 51 = 3); the monitor's four buttons (card 3012,
  handler 117, its argument 0 to 3: `monalgh`, `monamth`, `monasirs`, `monsmsg`, in the
  order of their names, as the holograms' are; *likely*); the
  hologram (card 3531 hotspot 3, handler 119), by the recording the monitor last chose
  (var 17), over the picture of the projector its script draws first (image 3334).
- **As the looks' motion** ([Looping movies](#looping-movies)), for the movies whose
  records loop and that the game starts as the card is shown: a brother's book (4363,
  4371) loops its movie by the pages in it (var 46 or 47): static for none, one message
  for each of one to five, the last once the book is complete; the book's movie
  hotspots are a switch on the count. The two trapped endings (4739, 4741) loop the
  freed brother's last message; their one button shows the card again, and with it
  the message from its start.
- **On arriving at a card** (`ARRIVALS`), for the movies the game starts as the card is
  shown: every button of another card that goes to it plays the case that holds before
  it is pressed, over the card's look or an image, as copies where the cases differ
  (as for one-shots). The green book (4168, handler 221) plays Atrus's message the
  first time (var 302 at 0) and the shorter one after, then its last part loops as the
  look's motion; after the good ending, only the loop. Var 302, set as the green book's
  card is left (its `EXIT`), is kept because it chooses the clip: the lowering keeps
  the effects on every variable that chooses clips (`one_shots::chosen_by`).
- **Atrus in D'ni** (card 5014; [puzzles.md](puzzles.md#dni-the-ending-with-atrus)).
  Entering the room before the ending is decided plays, with the white page held, his
  first movie (`atr1page`) up to where he holds out his hand and has stopped talking
  (22.958 s), over the room as it is while he asks (image 5018); without it,
  `atr1nopg`, over the room with him writing (5019). The ending is then decided, by the
  move's effects after the clips. While he asks, the hand gives him the page and plays
  the rest of that movie, from the same point (taking the page, writing, linking away,
  the empty desk); while he is away it stands for the wait and plays his return
  (`atrus2`), and the good ending follows. The looks loop (`LOOK_MOTIONS`, by the
  image the look is drawn from): while he asks, a second of him waiting with his hand
  held out (22.958 to 23.958 s, two pictures that match, without speech), and once he
  is writing, `atrwrite`. The points in `atr1page` are found from its pictures and its
  sound: the engine holds its own.

Every story movie is longer than 10 s, so each chain that plays one has the button
that skips it ([dvd-limits.md › Clips in the menu program](dvd-limits.md#clips-in-the-menu-program)); skipping goes on to what the chain's end does.

### Click sounds

The sounds a click plays (`click_sounds.rs`) are the sound opcodes of the hotspot's
script, in the branch its button lowers: 24 (play), 27 (play and wait), 31 (the
argument the variable's value picks, none for a 0 argument), 41 (go to a card with a
sound) and 42 (a sound with an animation, no card); and the sounds some age handlers
take as an argument: on Myst Island a courtyard box raising or sinking the ship (105),
the dock switch opening and shutting the vault (113, 114), a page put into a brother's
book (115), the clock tower's button raising the gears (116) and the observatory's go
button (133), each only where it changes something; Channelwood's pipe bridge (101)
and a lever with no water to work it (129), and Selenitic's receiver source buttons
(105 to 109), always. A sound is the `MSND` the ID names, or the one its `MJMP` names;
one the archive does not have is left out. The sounds of a card's `INIT` and `EXIT`
scripts, and those the engine plays for controls held with the mouse, are not played.

The game plays these sounds on one channel: a sound that starts cuts off the one
playing. A sound is heard if time passes before the next starts: the script waits for
it (27, or 46 after it), pauses (39), runs a transition (41, 42) or a handler. A sound
cut off at once is not heard (the clock tower's button starts one sound and, as its
handler runs, another). The last sound plays on to its end; resuming the background
sound (32) or linking stops it. A sound heard is played whole on the disc, even where
the game cuts it off after a pause or a transition.

The sounds are placed by the movie the script plays, its first handler call or the
movie record's own: those heard before it starts, those playing on as it starts, and
those started after it. On the disc a button plays its sounds as clips with its other
clips ([One-shot clips](#one-shot-clips), [Story clips](#story-clips), linking):

- **With no movie** (most clicks), each sound, in order, is held over the look the
  button arrives on, in the state the press leaves (for a move, as the scene arrived
  in shows it once entered: its variables reset and its `on_enter` run), then play is
  there: a switch sounds over its new position, footsteps over the card walked to. A
  click that only plays sounds, which the lowering otherwise drops, is a button that
  plays them and shows the scene again; it is shown where the hotspot is enabled, and
  leads nowhere new, so it keeps no state alive that nothing else leads on from.
- **With a movie**, the sounds heard before it are held over the look pressed on, the
  sounds playing on as it starts are mixed into its first clip from the clip's start
  (`ClipSource::mixed`, `ld_media::encode_mixed`), with the movie's own sound if it has
  one, and the sounds after it are held over the look arrived on. Where the look
  pressed on depends on more state than the button's copies can be told apart by (card
  4166's look reads the pages lying about), the sounds heard before the movie are
  mixed into it from its start too.

Where the look a sound is held over differs between the states the button is shown
in, the button becomes copies, one for each set of clips, as for the movies
([One-shot clips](#one-shot-clips)). The copies are told apart only by state the
scene reads already, so that a scene's conditions read no more than before, and only
as finely as the look pressed on, so that a scene's menus multiply no more than its
looks do: where the look arrived on depends on other state (a card whose look the
scene does not show, or another age), or differs between states that show one look
pressed on, the sounds after the press are held over the look pressed on instead,
before the move, or, after a movie, left out. A clip of a sound held over a look
lasts as long as the sound (its `WAVE` header), and clips of the same sound over the
same still are one. The lowering report counts the buttons that play a click's sounds
(`StateReport::click_sounds`) and those whose sounds were all left out
(`click_sounds_left`).

### Music cues

A card's sound field ([formats/cards.md › Sound](formats/cards.md#sound)) starts the
game's background sound, which plays on across the cards that leave it; the engine
starts a card's sound only when it is not the one playing. The start of the music
(`music.rs`; sounds named `mu…`, [decision 0004](decisions/0004-media-on-disc.md)) is
played as a *cue*: held over the look of the card that starts it, played once as play
arrives with the look's buttons live (`ld_ir::Cue`, [dvd-limits.md › Clips in the menu
program](dvd-limits.md#clips-in-the-menu-program)); every look then holds the
background sound playing, music or not ([below](#background-sound)).

- **What a card does to the music**, from its sound field: a sound that is music starts
  it; stopping the sound, or starting one that is not music, stops it (a cue of no
  music); leaving the sound or changing its volume leaves it (no cue). A sound named
  through an `MJMP` is the one it names. A field chosen by a variable is followed per
  value where the music differs between values, or where the card's look reads that
  state already, so the card's looks are told apart by that value as by a variable its
  picture reads; otherwise the card does what the variable's initial value says, so
  that its look reads no more state.
- **The music playing** is a game variable (number `0xFFFF`, which no age's variable
  has): 0 for none, then each piece of music the cues start, numbered from 1 per age
  in `MSND` order and across the ages in the order they are lowered. It is not in save
  codes: after loading one, the next card with music plays its cue.
- **A cue's clip** is the music's first 10 s (`CUE_MILLIS`), faded out over its last
  2 s if the music is longer, or the whole music if shorter, over the look's still; on
  a look in motion, the motion's movies are played again and again with it until a whole
  number of the motion's plays has covered the music, so that the motion goes on from
  its start when the cue ends.

All 60 cards that start music by their sound field (33 pieces of music, mostly in
Mechanical, Stoneship and Myst Island) have their cues: 92 looks. Not played: the music
that hotspots start with opcode 30 (on cards 4028 and 4730 of Myst Island, 2013, 2111,
2226, 2255 and 2294 of Stoneship, 3492 and 3503 of Channelwood), which leaves the
variable as it was.

### Background sound

Every still look holds the background sound playing while it is shown (`background.rs`,
`ld_ir::HeldSound`): each time the look's menu is shown, 10 s of the sound
(`HELD_MILLIS`) play once under its still with its buttons live, faded out over their
last 2 s, and the still then stays, silent, until a button is pressed (in VOBUs of sound
only, [authoring.md](authoring.md#the-native-motion-vob-muxer)). The game loops a
background sound and plays it on across the cards that leave it; a menu cannot carry a
sound on into the next, so each look starts its own again. Held once rather than
looped: looping would show the menu again each time, and select its first button again.

- **The sound a look holds** is the one its card starts, as the sound field says
  ([Music cues](#music-cues), with sounds that are not music now told apart too). A card
  that leaves the sound holds the one play arrives with, which depends on the way it
  came: the lowering follows the age's buttons from its entry (arrived at with none)
  and takes the sound started fewest moves before, a sound before none where two are as
  near, then the lower `MSND`. A card that stops the sound, or leaves none playing,
  holds none.
- **A field chosen by a variable** tells the card's looks apart by its value where the
  look reads that state already, or where music differs (as for cues); otherwise the
  look holds the sound of the variable's initial value, so that the look reads no more
  state (the cabin's boiler on Myst Island, Channelwood's pipes).
- **A short sound** is played over and over to fill the 10 s, as the game loops it.
- **Music** starts with its cue, its first 10 s; a look under music holds the 10 s after
  them (`CUE_MILLIS` on, looped), faded in over 0.5 s (`FADE_IN_MILLIS`), so arriving
  with other music playing plays the cue and then the part after it, and each later
  look of the same music the part after the cue.
- **Not held**: under a look in motion, whose motion plays its movies' own sound; on a
  disc built with stills only or with dvdauthor (`Disc::without_clips`). The maze
  runner's cockpit stops the sound, so holds none; the sound the engine plays in it
  after the first move forward is not known, so it is not played either.

On the whole game 2,970 of the 4,172 still looks hold one of 119 sounds (Myst Island
1,275 of 2,387, many of its close-ups and machines being under cards that stop the
sound; Stoneship 359 of 382; Mechanical 286 of 288; Selenitic 494 of 559; Channelwood
all 528; D'ni all 28).

## State variants

Every look a card can have is its own still, and since a DVD menu cannot hide a
button, every set of live buttons it can have on a still is its own menu.
`ld_myst::Variants::count` counts, for every card, the distinct stills and the distinct
menus (a still with its set of live buttons) that the game's state can give it. It
tells whether the authoring backend can hold the game
([decision 0003](decisions/0003-reachable-variants.md)), and bounds the stills of the
[lowering with state](#myst-island-with-state).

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

The save code ([design.md › Save codes](design.md#save-codes)) keeps the fields, not
the mixed-radix number: unpacking a field is then one division and one remainder. Of
the model's assumptions it uses two, as rules that give bits back on loading a code
(`ld_ir::Checkpoints`, made by `ld-myst`'s `checkpoints.rs`): a book's "complete" bit
is set when its five age pages are in, and its fireplace-page bit with the good ending.
It keeps the ending whole (3 bits, not 1), at no cost in length: a code shown in
D'ni names its arrival with the ending as it is there (Atrus asking or away, or the bad
ending), so those states can be at an arrival point after all. It does not use "standing in an age needs its way there";
the fields cannot. The arrival point on Myst Island is the library's close view (card
4396) zoomed into from card 4329, where the engine's zoom out goes after a link.

The lowering sets a book's "complete" bit on leaving its cover with the five age pages
in (handler 300, [Actions](#actions)), so the bit is clear with five pages in only on
the cover itself, before play leaves it: there `SaveCodes::encode` refuses the state,
as loading its code would set the bit.
