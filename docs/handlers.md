# Age handlers

Script entries with an opcode of 100 or more, the three handler words of a draggable
control and the two of a hover area call code that the engine has for each age
([formats/scripts.md](formats/scripts.md#opcodes),
[formats/hotspots.md](formats/hotspots.md#rlst-hotspot-list)). Much of each puzzle lives
there, not in the archives. This page says, for every handler the disc uses, where it is
called, what it does, which state it reads and writes, and how it can be carried to the
DVD; it ends, per age, with the list of puzzles and continuous interactions.

`ld_myst::HandlerIndex` lists every call; `linking-disc debug handlers --stack
<archive>` writes it to `work/debug/handlers/<archive>.json`.

## Sources and confidence

What the handlers do comes from three sources: the game data (where each handler is
called, with which arguments, and what the scripts around it do), the game's behaviour,
and ScummVM's re-implementation of the engine, read for understanding only
([design.md › Licensing](design.md#licensing)). Nothing here is ScummVM's code or
wording. Confidence marks are as in the format docs: *observed* holds for every call on
the disc; *likely* means ScummVM's behaviour agrees with the data; *guess* is not
confirmed. Rows with no mark are *likely*.

Puzzle answers are not given: where a puzzle has one, the page says where it is held.

## Calls on the disc

| Archive | Handlers | Calls | Hotspot scripts | `INIT` | `EXIT` | Controls | Hover areas |
|---|---:|---:|---:|---:|---:|---:|---:|
| `myst` | 127 | 411 | 108 | 45 | 28 | 210 | 20 |
| `channel` | 33 | 169 | 39 | 30 | 1 | 99 | 0 |
| `mechan` | 42 | 54 | 20 | 9 | 1 | 18 | 6 |
| `selen` | 25 | 46 | 18 | 7 | 0 | 21 | 0 |
| `stone` | 36 | 167 | 89 | 62 | 3 | 9 | 4 |
| `dunny` | 4 | 4 | 1 | 1 | 2 | 0 | 0 |
| `intro` | 4 | 4 | 1 | 2 | 1 | 0 | 0 |
| `credits` | 2 | 2 | 1 | 1 | 0 | 0 | 0 |

273 handlers by archive and number, 857 calls; the 470 script entries among them are
the handler entries of [formats/scripts.md](formats/scripts.md). `help` and `system`
call none. Numbers are reused between archives with unrelated meanings.

*Observed* about the variable word: handlers called from controls get the control's
image-switch variable, and some button handlers use the word as a plain parameter (a
move, a button, a valve), not as a variable they write. The variable index
([variables.md](variables.md)) records all of these as *other*.

*Observed* about the target word of `INIT` entries: where a handler acts on a hotspot of
the card (a movie to play, a switch to redraw, a hotspot to enable), the target names
it, with one exception noted under Myst Island 204.

## Classes

Each handler has one class, the most demanding that applies:

| Class | Meaning | Carried to the DVD by |
|---|---|---|
| `none` | changes no game state; may draw, play a sound or change card | nothing, or the card change |
| `media` | animation or sound only; changes no state the walkthrough needs | movies and audio |
| `set` | its state change can be written as setting or toggling variables, perhaps under a condition on variables | effects and conditions on variables |
| `puzzle` | continuous or engine-computed puzzle logic | a redesign for the remote |

*Reads* and *Writes* name game variables by number (`var 12`) and state the engine keeps
itself, which no variable names, as `engine: …`. Engine-held state gets a synthetic
variable number in the variable catalogue. A handler that writes only its own card's
transient state (a lever being held, a remembered hotspot) is still `none` or `media`.

A handler that compares discrete state with an answer the engine holds and then sets
state is `set` when every input is a plain click: the answer then has to be written in
code, as it is not in the archives. It is `puzzle` when the input is a drag, a held
button, a timer, a random choice or a quantity the engine computes.

| Archive | `none` | `media` | `set` | `puzzle` |
|---|---:|---:|---:|---:|
| `myst` | 25 | 15 | 26 | 61 |
| `channel` | 7 | 19 | 7 | 0 |
| `mechan` | 9 | 14 | 6 | 13 |
| `selen` | 7 | 2 | 5 | 11 |
| `stone` | 13 | 15 | 6 | 2 |
| `dunny` | 2 | 0 | 2 | 0 |
| `intro` | 2 | 2 | 0 | 0 |
| `credits` | 1 | 0 | 1 | 0 |
| All | 66 | 67 | 53 | 87 |

In the puzzle tables, *direct* means buttons that set or toggle variables (with
conditions) are enough; *redesign* means the interaction has to change for the remote,
keeping its logic and its answer (a shortcut, such as jumping straight between the
positions that matter, is allowed); *media* means it changes no game state and is left
to movies and sound.

## State shared by every age

Some engine state is not tied to an age, and several ages' handlers use it (*likely*):

- **The held page**: none, the white page, or one of the red and blue pages. Taken and
  put back by opcode 3 ([formats/scripts.md](formats/scripts.md#opcodes)) and by Myst
  Island 113–115, emptied by D'ni 101 and the credits. One page at a time.
- **The pages in each brother's book**: a set of bits per book (Myst Island 115 and 300,
  D'ni 200), read as Myst Island vars 46 and 47.
- **The ending**: read as var 106 in every age; written by Myst Island 115 (the trapped
  endings) and D'ni 101 and 200.
- **Var 105**: a scratch variable each card uses for its own purpose (a door, a blink, a
  book's state); set by scripts and handlers alike.
- **The current age**, read by the intro as var 0; opcode 40's first argument is an
  index into the engine's table of ages and their start cards.

## Myst Island (`myst`)

127 handlers: 94 in hotspots, controls and hover areas (100–199) and 33 in `INIT` and
`EXIT` scripts (200–312). Most drive the island's machines: the library books, the
fireplace grid, the tower rotation map, the dock vault and imager, the clock tower, the
cabin safe, boiler and tree, the generator, the rocket ship and the observatory. Much of
their state is kept by the engine and reaches scripts only through variables the engine
computes when they are read (vars 13–16 from the tower's angle, vars 52–65 from the
generator). Nine handlers do nothing at all: a control needs a handler for each of its
three roles. The Windows Masterpiece Edition's handlers 129–132 are the observatory's
month and day buttons.

| Handler | Called from | Arguments | What it does | Reads | Writes | Class |
|---:|---|---|---|---|---|---|
| 100 | drag control on card 4059 (hotspots 0 and 1, drag) | none | Nothing (*observed* in ScummVM's table: no body) | – | – | none |
| 101 | hotspot 0 of cards 4047, 4060, 4068, 4080 | none | Turns a library journal back one page, if not on the first: draws the page image and plays one of two page sounds at random | engine: journal page, page count | engine: journal page | set (page counter, reset by `INIT` 200) |
| 102 | hotspot 1 of cards 4047, 4060, 4068, 4080 | none | Turns a library journal forward one page, if not on the last | engine: journal page, page count | engine: journal page | set |
| 103 | 48 hotspots (0 to 47) of card 4162 | variable word 17 to 22 (row), a one-bit mask 128 to 1 (column) | Toggles one button of the fireplace grid and plays its press or release animation over the hotspot (see below) | engine: grid rows | engine: grid rows (var 23 is computed from them) | set |
| 104 | hotspot 48 of card 4162 (branch 1 of var 23), hotspot 3 of card 4166 | 0 or 1 | Plays the fireplace turning movie: 0 turns into the hidden room (card 4162 to 4166), 1 turns back out | – | – | media |
| 105 | hotspot 1 or 3 of the eight courtyard box cards 4257, 4260, 4263, 4266, 4269, 4272, 4275, 4278 | a sound | After a box is toggled (var 26 to 33), compares the set of open boxes with an answer held in the engine; if it matches and the ship is sunk, raises the ship, and if it does not match and the ship is up, sinks it; plays the sound in either case | engine: open boxes; var 10 | var 10 (engine: ship floating) | set (conditional, answer is an engine constant) |
| 106 | drag control on card 4378 (hotspot 0, mouse down) | none | Starts rotating the tower: loops the rotation sound, makes the map's loop turn the tower step by step while the button is held (see below) | engine: angle; var 2, 4, 6, 9 | engine: angle, rotating flag, speed | puzzle (rotation while held) |
| 107 | drag control on card 4378 (drag) | none | Nothing | – | – | none |
| 108 | drag control on card 4378 (mouse up) | none | Stops the rotation; snaps the angle to a recognised position if near one whose marker switch is on; plays the stop sound and blinks the label | engine: angle; var 2, 4, 6, 9 | engine: angle (var 13 to 16 follow) | puzzle |
| 109 | hotspots 3 to 6 of card 4709 | variable word 35 (left digit) or 36 (right digit); +1 or −1 | Changes one digit of the imager's two-digit selection, clamped to 0 to 9, and switches the imager off; ignored at the last step of an erase sequence | engine: selection, erase step | engine: selection, imager on (var 34, 35, 36, 45, 51 follow); var 310 | set |
| 113 | hotspot 4 of card 4143 (branch 1 of var 4, after the toggle) | a sound, a delay and a rectangle with a reveal direction | Opens the dock vault if the dock switch is now off and the seven other marker switches are on (see below) | var 2 to 9; engine: held page | engine: vault state (var 41) | set |
| 114 | hotspot 4 of card 4143 (branch 0 of var 4, after the toggle) | same as 113 | Shuts the dock vault if all eight marker switches are now on | var 2 to 9; engine: vault state | engine: vault state (var 41) | set |
| 115 | hotspot 1 of cards 4361 (var word 100) and 4368 (var word 101), branches 0 to 3 of var 106 | a losing card, a book cover card, a sound | Puts the held page into the red (100) or blue (101) book if it is that colour: sets the page's bit, empties the hand, plays the sound and goes to the cover card; the sixth (fireplace) page instead ends the game, going to the losing card 4739 or 4741; a wrong or no page just goes to the cover card | engine: held page | engine: red or blue pages (var 46, 47 follow), held page, current age (ending) | set |
| 116 | hotspot 0 of card 4006 | a sound | Clock tower button: if the wheels show the time held in the engine and the gears bridge is down, plays the sound and the gears rising movie and raises it; if they do not and it is up, lowers it | engine: hour, minute, bridge | engine: bridge (var 12) | set (conditional, answer is an engine constant) |
| 117 | hotspot 0 of card 4698 | two sounds | Imager play button: for the mountain or water recordings toggles the image on or off with its movie; for the others plays the recording | var 51; engine: imager on | engine: imager on (var 34, 45 follow) | set |
| 118 | hotspot 0 of card 4709 (branch 0, last entry) | four sounds and a card | Imager erase button: a first press starts a ticking sequence with the button lit; a second press during the late part of it erases the selected recording, too early cancels; if the sequence runs out, goes to card 4705 | engine: erase step, selection | engine: erase step, erased flags, imager on | puzzle (timed second press) |
| 119 | hotspot 1 of cards 4379, 4451 (scripts), hotspot 3 of card 4383, hotspot 1 of card 4452 | 1 (up) or 0 (down) | Plays the library elevator movie up or down, with the background sound paused; the tree's timer is stopped meanwhile | – | – | media |
| 120 | hotspots 0 to 9 of card 4297 | none | Generator button: toggles that button, adds or removes its weight from the voltage, plays a sound, starts or stops the hum; if the voltage passes a limit, trips one of the two breakers at random | engine: buttons, voltage | engine: buttons, voltage, tripped breaker (var 44, 49, 52 to 65, 93, 94, 96, 97 follow) | puzzle (sum of weights, random breaker) |
| 121 | hotspots 1 to 3 of card 4100 | variable word 69, 68, 67 (digit) | Advances one digit of the cabin safe's dial by one, wrapping after 9 | engine: combination | engine: combination (var 67 to 69) | set |
| 122 | drag control on card 4100 (hotspot 0, mouse down) | (control's sounds and frames) | Grabs the safe handle: first frame, grab cursor, clears var 105 | – | var 105 | puzzle (drag) |
| 123 | drag control on card 4100 (drag) | (control's sounds and frames) | Moves the handle with the mouse; when fully pulled plays a sound and, if the dial shows the combination held in the engine, plays the opening sound and goes to card 4103 | engine: combination; var 105 | var 105 | puzzle (drag) |
| 124 | drag control on card 4100 (mouse up) | (control) | Lets the handle go back to its first frame | – | – | none |
| 126 | drag controls on card 4113 (hotspots 3 and 4, mouse down) | (control) | Grabs a gear lever: clears the "lever pulled" and "middle gear turned alone" flags | – | engine: lever flags | puzzle |
| 127 | drag controls on card 4113 (mouse up) | (control) | Waits for the gear movies, releases the lever and checks the three gears against positions held in the engine; if right, drops the weight and opens the gears | engine: gear positions, weight, gears open | engine: weight, gears open (var 40) | puzzle |
| 128 | drag control on card 4630 (hotspot 0, mouse down) | none | Tree pressure release pressed: draws the pressed button, keeps the pressure in var 105 and, if the tree is above a fixed floor, drops the pressure to zero so the tree sinks no lower than that floor | engine: tree position, valve | var 105; engine: valve, tree floor, last move time | puzzle (held) |
| 129 | drag control on card 4500 (hotspot 8, mouse down) | none | Observatory month, button above the slider: steps the month back by one, then keeps stepping every half second while held | engine: month | engine: month, month slider (var 73) | puzzle (held) |
| 130 | drag control on card 4500 (hotspot 12, mouse down) | none | Month, button below the slider: steps forward, repeating while held | engine: month | engine: month, slider | puzzle |
| 131 | drag control on card 4500 (hotspot 7, mouse down) | none | Day, button above: steps back, repeating while held | engine: day | engine: day, slider (var 74, 75) | puzzle |
| 132 | drag control on card 4500 (hotspot 11, mouse down) | none | Day, button below: steps forward, repeating | engine: day | engine: day, slider | puzzle |
| 133 | hotspot 4 of card 4500 (branch 0) | a sound | Observatory go button: if the setting differs from the one shown, plays the sound, runs the viewer at random positions for a time that grows with the change of year, then shows the view computed from the date and time, and clears var 105 | engine: settings, shown setting | engine: shown setting, viewer position; var 105 | puzzle (computed view) |
| 134 | slider on card 4500 (hotspot 0, drag) | none | Month slider moved: the month follows the slider's height; redraws the digits | engine: slider | engine: month (var 73) | puzzle (slider) |
| 135 | slider on card 4500 (hotspot 1, drag) | none | Day slider moved | engine: slider | engine: day (var 74, 75) | puzzle |
| 136 | slider on card 4500 (hotspot 2, drag) | none | Year slider moved | engine: slider | engine: year (var 76 to 79) | puzzle |
| 137 | slider on card 4500 (hotspot 3, drag) | none | Time slider moved | engine: slider | engine: time (var 80 to 83, 88) | puzzle |
| 138 | drag control on card 4113 (hotspot 2, mouse down) | (control) | Grabs the clock reset lever | – | – | none |
| 139 | drag control on card 4113 (drag) | (control) | Reset lever moved; when fully pulled and the weight is not at the top, winds the weight up, turns the three gears back to their start and closes the gears if open | engine: weight, gears open | engine: weight, gear positions, gears open (var 40) | puzzle (drag) |
| 140 | drag control on card 4113 (mouse up) | (control) | Lets the reset lever go back | – | – | none |
| 141 | drag controls on cards 4417 and 4424 (mouse down) | (control) | Grabs a circuit breaker lever; clears var 105 | – | var 105 | puzzle (drag) |
| 142 | drag controls on cards 4417 and 4424 (drag) | (control) | Breaker moved; when fully thrown, resets the breaker if it is the tripped one and the voltage is back under the limit (one sound), otherwise plays a failure sound | engine: voltage, tripped breaker; var 105 | engine: tripped breaker (var 93, 94); var 105 | puzzle (drag) |
| 143 | drag controls on cards 4417 and 4424 (mouse up) | (control) | Redraws the breaker in its state | var 93 or 94 | – | none |
| 144 | drag control on card 4113 (hotspot 4, drag) | (control) | Left gear lever moved; when fully pulled, if the weight is not at the bottom, turns the middle and top gear one step and lowers the weight one step; while it stays pulled the middle gear keeps turning alone, one step each time the movies end | engine: gear positions, weight | engine: gear positions, weight | puzzle (held, timed) |
| 145 | drag control on card 4113 (hotspot 3, drag) | (control) | Right gear lever: as 144 with the middle and bottom gear | engine: gear positions, weight | engine: gear positions, weight | puzzle |
| 146 | drag control on card 4098 (hotspot 4, mouse down) | none | Boiler valve, raise pressure: while held, the valve opens one step each time the step sound ends; the tree's timer is stopped | engine: valve | engine: valve (var 99, 305 to 307) | puzzle (held) |
| 147 | hover area on card 4098 (hotspot 2, leave) | none | Pilot light: if the match is lit, lights the pilot, lets the match go out and starts the gauge | var 70; engine: valve | engine: pilot lit (var 98), match timer | set (conditional on var 70) |
| 148 | drag controls on card 4098 (hotspots 3 and 4, drag) | none | Nothing | – | – | none |
| 149 | drag control on card 4098 (hotspot 4, mouse up) | none | Stops raising the pressure, restarts the tree's timer and the boiler sounds and gauge | engine: pilot, valve | engine: tree last move time | puzzle |
| 150 | drag control on card 4098 (hotspot 3, mouse down) | none | Boiler valve, lower pressure while held | engine: valve | engine: valve | puzzle (held) |
| 151 | drag control on card 4098 (hotspot 3, mouse up) | none | Stops lowering the pressure; as 149 | engine: pilot, valve | engine: tree last move time | puzzle |
| 152 | drag controls on card 4642 (hotspots 1 and 2, drag) | none | Nothing | – | – | none |
| 153 | drag control on card 4642 (hotspot 2, mouse down) | none | Basement valve, raise pressure while held (no fire or gauge) | engine: valve | engine: valve | puzzle (held) |
| 154 | drag control on card 4642 (hotspot 2, mouse up) | none | Stops raising; restarts the tree's timer | – | engine: tree last move time | puzzle |
| 155 | drag control on card 4642 (hotspot 1, mouse down) | none | Basement valve, lower pressure while held | engine: valve | engine: valve | puzzle (held) |
| 156 | drag control on card 4642 (hotspot 1, mouse up) | none | Stops lowering; restarts the tree's timer | – | engine: tree last move time | puzzle |
| 157 | 36 piano keys on card 4532 (hotspots 0 to 35, drag) | (each key's note sound) | Sliding over the keys: releases the key left, presses the key under the mouse and plays its note if the rocket has the right power | engine: voltage, breaker | – | media |
| 158 | 5 sliders on card 4530 (hotspots 0 to 4, mouse down) | none | Grabs a rocket slider, pauses the background and plays the note for its height if the rocket has the right power | engine: voltage, breaker | engine: note playing | puzzle (slider) |
| 159 | sliders on card 4530 (drag) | none | Plays the note for the slider's height when it changes | engine: voltage, breaker | engine: note playing | puzzle |
| 160 | sliders on card 4530 (mouse up) | none | Stores the slider's height, stops the note | – | engine: slider positions | puzzle |
| 161 | 36 piano keys on card 4532 (mouse down) | (key's note) | Presses a key and plays its note if the rocket has the right power | engine: voltage, breaker | – | media |
| 162 | 36 piano keys on card 4532 (mouse up) | (key) | Releases the key, stops the note | – | – | media |
| 163 | drag control on card 4530 (hotspot 6, mouse down) | (control) | Grabs the rocket lever | – | engine: lever position | puzzle (drag) |
| 164 | hotspot 5 of card 4530 (branch 1 of var 105) | none | Clicking the closed Selenitic book: plays its fly-by and sets var 105 to 2, so the next click links | – | var 105 | set |
| 165 | drag control on card 4530 (drag) | (control's sound) | Lever moved; when fully pulled plays its sound and, with the right power, plays the five sliders' notes in turn and compares them with notes held in the engine; if all match and the book is not out, shows the book and sets var 105 to 1 | engine: slider positions, voltage, breaker | var 105 | puzzle (drag, computed) |
| 166 | drag control on card 4530 (mouse up) | (control) | Lets the lever go back | – | engine: lever position | none |
| 167 | drag control on card 4630 (drag) | none | Nothing | – | – | none |
| 168 | drag control on card 4630 (mouse up) | none | Tree pressure release let go: restores the pressure from var 105 and removes the floor | var 105 | engine: valve, tree floor | puzzle |
| 169 | hotspot 0 of card 4099 | none | Leaving the cabin by the door: a lit match goes out at once, an unlit one is dropped | var 70 | var 70 (to 2, now or after the match dies) | set |
| 170 | slider on card 4500 (hotspot 0, mouse down) | none | Grabs the month slider, pauses the background, updates the month | engine: slider | engine: month | puzzle |
| 171 | slider on card 4500 (hotspot 0, mouse up) | none | Lets go, resumes the background, updates the month | engine: slider | engine: month | puzzle |
| 172 | slider on card 4500 (hotspot 1, mouse down) | none | As 170, day | engine: slider | engine: day | puzzle |
| 173 | slider on card 4500 (hotspot 1, mouse up) | none | As 171, day | engine: slider | engine: day | puzzle |
| 174 | slider on card 4500 (hotspot 2, mouse down) | none | As 170, year | engine: slider | engine: year | puzzle |
| 175 | slider on card 4500 (hotspot 2, mouse up) | none | As 171, year | engine: slider | engine: year | puzzle |
| 176 | slider on card 4500 (hotspot 3, mouse down) | none | As 170, time | engine: slider | engine: time | puzzle |
| 177 | slider on card 4500 (hotspot 3, mouse up) | none | As 171, time | engine: slider | engine: time | puzzle |
| 180 | drag controls on card 4059 (hotspots 0 and 1, mouse up) | none | Stops the page turning started by 190 or 191 | – | engine: turning flags | puzzle |
| 181 | hover area on card 4103 (hotspot 2, enter) | none | Nothing | – | – | none |
| 182 | hover area on card 4103 (hotspot 2, leave) | none | Striking the match: if an unlit match is held, lights it for a minute (cursor changes) | var 70 | var 70 (to 1, to 2 when it dies); engine: match timer | puzzle (hover, timer) |
| 183 | hover areas on the eight courtyard box cards (enter) | variable word in the area: the box's variable (26 to 33) | Shows the box: sets var 105 to 1, plays the box sound from `INIT` 201, redraws the box | – | var 105 | set |
| 184 | hover areas on the eight courtyard box cards (leave) | as 183 | Hides the box: sets var 105 to 0, redraws it | – | var 105 | set |
| 185 | hover area on card 4098 (hotspot 2, enter) | none | Nothing | – | – | none |
| 186 | drag control on card 4006 (hotspot 1, mouse down) | (a sound) | Clock minute wheel: plays the sound, moves the minute hand one step, then one more step each second while held | engine: minute | engine: minute (var 37, 43) | puzzle (held) |
| 187 | drag controls on card 4006 (hotspots 1 and 2, drag) | none | Nothing | – | – | none |
| 188 | drag controls on card 4006 (mouse up) | none | Stops turning the wheel | – | engine: wheel turning | puzzle |
| 189 | drag control on card 4006 (hotspot 2, mouse down) | (a sound) | Clock hour wheel: as 186, one hour per step | engine: hour | engine: hour (var 37, 43) | puzzle (held) |
| 190 | drag control on card 4059 (hotspot 1, mouse down) | none | Combination book, right page: turns one page forward, then keeps turning every half second while held, five pages at a time after five turns; clears var 105 | engine: page, page count | engine: page; var 105 | puzzle (held) |
| 191 | drag control on card 4059 (hotspot 0, mouse down) | none | Combination book, left page: as 190, backwards | engine: page | engine: page; var 105 | puzzle (held) |
| 192 | drag control on card 4500 (hotspot 5, mouse down) | none | Time, button above: steps the time back one minute, repeating while held | engine: time | engine: time, slider | puzzle (held) |
| 193 | drag controls on card 4500 (hotspots 5 to 12, drag) | none | Nothing | – | – | none |
| 194 | drag controls on card 4500 (hotspots 5 to 12, mouse up) | none | Stops any of the eight date buttons, redraws the button and the slider, resumes the background | – | engine: changing flags | puzzle |
| 195 | drag control on card 4500 (hotspot 9, mouse down) | none | Time, button below: steps forward, repeating | engine: time | engine: time, slider | puzzle |
| 196 | drag control on card 4500 (hotspot 6, mouse down) | none | Year, button above: steps back, repeating | engine: year | engine: year, slider | puzzle |
| 197 | drag control on card 4500 (hotspot 10, mouse down) | none | Year, button below: steps forward, repeating | engine: year | engine: year, slider | puzzle |
| 198 | hotspots 0, 1, 5, 6 of card 4143 (the four ways off the card), before the card change | same as 114 | If the dock vault is open, turns the dock marker switch back on (with its sound) and shuts the vault (*likely*; see also `docs/navigation.md`) | engine: vault state | var 4; engine: vault state | set |
| 199 | hotspot 0 of card 4709 (branch 0, first entry) | none | Stops the imager erase sequence's ticking, so that 118 can judge the press | – | engine: erase running | puzzle (part of 118) |
| 200 | `INIT` of 5 cards: 4047, 4059, 4060, 4068, 4080 (the library's books) | the number of pages, the image of the first page, two page-turn sounds | Opens a library book at its first page and remembers the page count, images and sounds for the page-turn handlers of the card's two hotspots (*likely*) | — | engine: current page of the book (set to 0) | set (resets the page; the page turns themselves are clicks) |
| 201 | `INIT` of 8 cards: 4257, 4260, 4263, 4266, 4269, 4272, 4275, 4278 (the courtyard image boxes) | a sound | Remembers the sound the card's box handler plays; the entry before it sets var 105 to 0 (*likely*) | — | — | none |
| 202 | `INIT` of card 4378 (the tower rotation map), target hotspot 12 | a hotspot (13, the label under the map) | Starts the map's running loop: on the first pass plays a sound and draws the island's buildings, then blinks the tower symbol (target hotspot) and, while the map is held by the click handlers, turns the tower step by step and blinks the label while a sound plays. The next entry sets var 304 to 0 so the buildings are drawn (*likely*) | var 304; engine: tower angle, map clicked | var 105 (blink phase, 0); var 304 (via its drawing); engine: map clicked (false), next tick time, tower angle (while turning) | puzzle (hosts the continuous tower rotation) |
| 203 | `INIT` of card 4138 (dock forechamber door) | none | Marks the forechamber door as shut: var 105 is 0, and the card's hotspots switch on var 105 to open the door (setting it to 1) or play the shutting animation on the way out (*observed* in the card's scripts; *likely* for the handler) | — | var 105 (0) | set |
| 204 | `INIT` of cards 4134 and 4149, target hotspot 2 | none | Enables the target hotspot (the way onto the ship) if the ship is afloat; the hotspot is disabled in the data otherwise (*likely*) | var 10 | engine: target hotspot enabled | set (hotspot enabled under a condition on var 10) |
| 205 | `INIT` of card 4532 | none | Nothing (*likely*: ScummVM does nothing for it) | — | — | none |
| 206 | `INIT` of card 4256, target hotspot 5 (a movie hotspot) | none | Plays the butterflies movie of the target hotspot the first time the card is shown in a session, never again (*likely*) | engine: butterflies seen | engine: butterflies seen (1) | media |
| 208 | `INIT` of card 4698 (dock vault imager), target hotspot 3, variable 51 | none | Picks the branch of the target switch by var 51 (the imager's picture) and, if the imager is on and showing the water, starts that movie looping (*likely*) | var 51; engine: imager on, imager picture | — | media |
| 209 | `INIT` of cards 4334 and 4348 (library, facing the bookcase), target hotspots 7 and 6 | a sound | If the bookcase has just moved (var 303), clears the flag, plays the sound and the target switch's movie of the stairs (chosen by var 0), draws the moved part of the room and plays the room's sounds; otherwise nothing (*likely*) | var 303, var 0 | var 303 (0) | set (clears var 303; the rest is a movie) |
| 210 | `INIT` of card 4297 (generator room) | two hotspots (16 and 17, the image switches of the two dial needles, vars 96 and 97) | Starts a loop that moves the shown voltage one step at a time towards the generators' real voltage, redrawing the needles and digits (vars 62, 63, 96), and redraws the rocket's dial when they agree (*likely*) | engine: generator voltage | engine: shown voltage | media |
| 211 | `INIT` of card 4162 (fireplace grid) | none | Clears the fireplace grid: all six rows (vars 17 to 22, a bitmask each, toggled by handler 103) become 0 (*likely*) | — | vars 17–22 (0) | set |
| 212 | `INIT` of card 4113 (clock tower gears), target hotspot 1 | none | Sets the three gears and the weight to their positions for the gears shut or open, from var 40, for the lever and wheel handlers to start from (*likely*) | var 40 | engine: three gear positions, weight position | set (one of two fixed settings, by var 40) |
| 213 | `INIT` of card 4524, target hotspot 1 | none | If the ship is not afloat, starts gulls flying across the view at random times and places (*likely*) | var 10 | engine: next gull time | media |
| 214 | `INIT` of card 4500 (observatory), target hotspot 27 (the date display) | five hotspots: the go button (4) and the four sliders (0–3, month, day, year and time on this edition) | Puts the four sliders at their remembered positions, makes the wanted date equal to the set date and draws it, then runs a loop that first flicks each slider with a sound and afterwards blinks the go button while the wanted date differs from the set one (*likely*) | engine: slider positions, set date and time | var 105 (blink phase); engine: wanted date and time (= set) | puzzle (the observatory's slider date) |
| 215 | `INIT` of card 4134 (second entry) | none | As 213, with gulls in a fixed place on the right (*likely*) | var 10 | engine: next gull time | media |
| 216 | `INIT` of 8 cards: 4571, 4586, 4601, 4615, 4630, 4632, 4642, 4650 (the cabin tree, by height); target hotspots 1, 3, 4 or 7, always the image switch on var 72 | none | Remembers the tree's image switch on this card, so that it is redrawn as the tree rises and sinks (*likely*) | — | — | none |
| 217 | `INIT` of cards 4601, 4630, 4642 (second entry); target hotspots 0, 1 and 3, each a hotspot disabled in the data | the lowest and highest tree position at which the target can be used | Enables the target hotspot (the way into or out of the tree's alcove) only while the tree position is in the given range, and keeps doing so as the tree moves (*likely*) | var 72 | engine: target hotspot enabled | set (hotspot enabled under a condition on var 72) |
| 218 | `INIT` of cards 4097 and 4098 (cabin boiler), target hotspots 5 and 1 | none | Starts the boiler's fire and pressure gauge movies at frames matching the pilot light and valve: on 4098 the fire close-up, paused, on 4097 the far view (*likely*) | var 98, var 99 (through the engine's pilot light and valve position) | engine: gauge animated (on) | media |
| 219 | `INIT` of card 4530 (rocket sliders), target hotspot 1 | five hotspots (0–4, the sliders) | Puts the five sliders at their remembered positions, giving a slider that was never moved its default position, and forgets any open linking book (*likely*) | engine: slider positions | engine: slider positions (default if unset), linking book shown (none) | puzzle (the rocket's sliders) |
| 220 | `INIT` of card 4530 (second entry), target hotspot 1 | none | Sets var 105 to 0, which the card's book hotspot (5) switches on: 0 nothing, 1 calls handler 164, 2 links to Selenitic (*observed* for the switch; *likely* for the handler) | — | var 105 (0) | set |
| 221 | `INIT` of card 4168 (Atrus's green book) | none | Sets var 105 to 1 and starts a loop that plays Atrus's message in the book, the first-time version or the later one by var 302, then loops its last part; after the game's good ending only the loop plays (*likely*). The card's `EXIT` sets var 302 to 1 (*observed*) | var 302, var 106 (ending) | var 105 (1, then 2, then 0) | media |
| 222 | `INIT` of card 4141 | none | As 213, with gulls in a random place in the middle (*likely*) | var 10 | engine: next gull time | media |
| 300 | `EXIT` of card 4363 (variable 100) and card 4371 (variable 101): the red and blue books | none; the variable word names the book | On leaving a brother's book: if the book holds five pages, marks it as complete, so that its page count (var 46 for red, var 47 for blue) reads 6 from then on (*likely*). Both entries have the only `EXIT` tail word 2 on the disc (*observed*) | engine: red or blue pages in the book | engine: red or blue book complete | set (if var 46 is 5, it becomes 6, and the same for 47) |
| 301 | `EXIT` of 5 cards: 4047, 4059, 4060, 4068, 4080 (the library's books) | none | Nothing (*likely*) | — | — | none |
| 302 | `EXIT` of card 4113 (clock tower gears) | none | Nothing (*likely*) | — | — | none |
| 303 | `EXIT` of cards 4134, 4141, 4524 (the gull cards) | none | Nothing (*likely*); the gulls stop with the card | — | — | none |
| 304 | `EXIT` of the 8 tree cards of 216 (4571, 4586, 4601, 4615, 4630, 4632, 4642, 4650) | none | Forgets the tree image remembered by 216 (*likely*) | — | — | none |
| 305 | `EXIT` of cards 4601, 4630, 4642 (second entry) | none | Forgets the alcove hotspot remembered by 217 (*likely*) | — | — | none |
| 306 | `EXIT` of cards 4097 and 4098 | none | Drops the boiler's fire and gauge movies and stops updating the gauge (*likely*) | — | engine: gauge animated (off) | media |
| 307 | `EXIT` of card 4297 | none | Makes the shown voltage equal to the real one, so the dials are right on return (*likely*) | engine: generator voltage | engine: shown voltage | media |
| 308 | `EXIT` of card 4530 | none | Forgets the sliders and any open linking book (*likely*) | — | engine: linking book shown (none) | none |
| 309 | `EXIT` of card 4168 (second entry) | none | Nothing (*likely*) | — | — | none |
| 312 | `EXIT` of card 4698 | none | Nothing (*likely*) | — | — | none |

### The marker switches and the dock vault

There are eight marker switches, variables 2 to 9, each a plain toggle on its own card
(cabin 4184 and 4188, clock tower 4018, dock 4143, pool 4218, 4220, 4247 and 4249, gears
4292, generator 4178, observatory 4730, rocket 4550). All eight count for the vault. The
dock switch's hotspot (card 4143, hotspot 4) first toggles var 4 and then calls a handler:
113 when it has just been turned off, 114 when it has just been turned on. Handler 113
opens the vault only when the dock switch is off and the seven others are on; handler 114
shuts it only when all eight are on. Each plays the vault sound and reveals the image
switch over the vault (hotspot 7, var 41) with an animated wipe. When the vault opens, it
shows the white page unless the player already holds that page (or the books have been
destroyed); so the page is "in the vault" whenever it is not in the hand. The page hotspot
(hotspot 2) switches on var 41 and toggles it to take or put back the page. Leaving the
card by any of its four exits calls 198 first: if the vault is open, it turns the dock
switch back on and shuts the vault, so the vault is never found open again. The open
state (shut, open and empty, open with the page) lives only in the engine, not in the
saved game; scripts see it as var 41. In the DVD it can be a synthetic variable set by
113, 114 and 198 under conditions on var 2 to 9 and the held page.

### The tower rotation

Card 4378 is the map in the library. Its `INIT` handler (202) starts a loop that runs
while the card is shown: the first time it draws the buildings (image switches for the
marker switches, var 2 to 9, and the library, var 304, which the `INIT` script then sets
to 0 so the map is drawn afresh), then it blinks the tower and draws a line from the tower
along its angle. Handler 106 (mouse down on the tower) starts the rotation: while the
button is held the loop turns the tower every tenth of a second by a step that grows to a
maximum, and redraws the line. Handler 107 (drag) does nothing. The game recognises four
positions, each lined up with a place on the island that has a marker switch (the
switches in var 2, 4, 6 and 9), and each recognised only while its marker switch is on:
when the line passes within a few degrees of one, it snaps onto it, turns red and the
speed drops back to slow. Handler 108 (mouse up) stops, snaps the stored angle onto a
recognised position if near one with its switch on, plays the stop sound and blinks the
label. The angle (0 to 359) is engine state, kept in the saved game. Every other angle is
"no position". The rotation gates the tower: var 13 (at a recognised position) lights an
indicator and changes the sound on the tower's cards (4431 to 4466); var 14 says which
position, and selects the key plaque on cards 4461 and 4479 (where a hotspot switches on
it); var 15 selects the view from the tower window (card 4458), and also depends on the
gears being open (var 40) and the ship floating (var 10); var 16 selects the view from
the top of the ladder (card 4476). The four angles, and how the disc steps the tower
between them, are in [puzzles.md](puzzles.md#myst-island-the-tower-rotation).

### Handler 103 on card 4162

The fireplace grid has 48 buttons in six rows of eight, each a hotspot calling 103. The
variable word is not a game variable but the row: 17 to 22 for the six rows (the handler
subtracts 17); vars 17 to 22 are never read or written otherwise (*observed*: the
variable index has them only as "other"). The argument is a bitmask with one bit set,
128 for the leftmost column down to 1 for the rightmost. The handler toggles that bit in
the engine's value for the row and plays the button's press or release animation over the
hotspot's rectangle. `INIT` 211 clears all six rows when the card is entered. Var 23 is
computed by the engine: 1 when the six rows equal a pattern held in the engine (the clue
for it is in the combination book, card 4059); the fireplace button (hotspot 48) switches
on var 23 and only turns the fireplace (104) when it is 1.

### Puzzles and continuous interactions

| Puzzle | Cards | Handlers | State | Translation |
|---|---|---|---|---|
| Marker switches | 4184, 4188, 4018, 4143, 4218, 4220, 4247, 4249, 4292, 4178, 4730, 4550 | (common toggle) | var 2 to 9 | direct: plain toggles |
| Dock vault and white page | 4143 | 113, 114, 198 | var 2 to 9, 41; engine: vault state, held page | direct: conditional sets on a synthetic vault variable |
| Tower rotation | 4378; tower 4431 to 4479 | 106, 107, 108, 202 | engine: angle (var 13 to 16 computed) | redesign: angle turned by holding the mouse, snapping only near positions whose switch is on |
| Library journals | 4047, 4060, 4068, 4080 | 101, 102, 200, 301 | engine: page | direct: page forward and back buttons on a page counter, by one, by five and to the ends as the combination book's ([puzzles.md](puzzles.md#myst-island-the-library-journals)) |
| Combination book | 4059 | 100, 180, 190, 191, 200, 301 | engine: page | redesign: 150 pages turned by holding, with acceleration |
| Fireplace grid | 4162, 4166 | 103, 104, 211 | engine: six rows of eight bits (var 23 computed) | redesign: the 48 toggles in two halves, each button with a close-up of its own, and one check against the engine's pattern ([puzzles.md](puzzles.md#myst-island-the-fireplace)) |
| Fireplace and library pages, red and blue books, the trapped endings | 4166, 4361, 4363, 4368, 4371, 4739, 4741 | 115, 300 | var 24, 25, 102, 103, 46, 47, 106; engine: held page, page bits, ending | direct: conditional sets on held page and page bits |
| Courtyard boxes and ship | 4257 to 4278 (8 cards), 4149 | 105, 183, 184, 201, 204 | var 26 to 33, 10, 105; engine: open boxes | direct: toggles and one check; the hover that shows a box becomes always shown ([puzzles.md](puzzles.md#myst-island-the-courtyard-boxes-and-the-ship)) |
| Library elevator and bookcase | 4379, 4383, 4451, 4452, 4366, 4373 | 119, 209 | var 0, 303 | direct: movies |
| Clock tower wheels and bridge | 4006 | 116, 186, 187, 188, 189 | engine: hour, minute, bridge (var 12, 37, 43) | direct: one step per press instead of holding, then the button |
| Clock tower gears and weight | 4113 | 126, 127, 138, 139, 140, 144, 145, 212, 302 | engine: three gear positions, weight, gears open (var 40) | redesign: the middle gear keeps turning while a lever is held; limited weight |
| Cabin safe | 4100, 4103 | 121, 122, 123, 124 | engine: combination (var 67 to 69); var 105, 308 | direct: digit buttons and a "pull handle" button with one check |
| Match and pilot light | 4103, 4099, 4098 | 147, 169, 181, 182, 185 | var 70, 98; engine: match timer | redesign: hover to strike and to light, a match that burns a minute |
| Boiler, basement valve and tree | 4098, 4642, 4630 and the tree cards | 128, 146, 148 to 156, 167, 168, 216, 217, 218, 304, 305, 306 | var 72, 95, 99, 305 to 307; engine: valve, tree position, tree timer, floor | redesign: valve held step by step; tree moves over time with the pressure |
| Imager | 4709, 4698, 4670 to 4694 | 109, 117, 118, 199, 208, 312 | var 34 to 36, 45, 51, 310; engine: selection, on, erased flags, erase step | direct for selecting and playing; redesign for erasing (timed second press) |
| Generator | 4297, 4319 | 120, 210, 307 | var 44, 49, 52 to 65, 96, 97; engine: buttons, voltage | redesign: voltage is a sum of button weights; a random breaker trips |
| Circuit breakers | 4417, 4424 | 141, 142, 143 | var 93, 94; engine: tripped breaker, voltage | direct: the lever becomes a button with one condition |
| Rocket piano | 4532 | 157, 161, 162, 205 | engine: power | redesign: keys as buttons playing their note when powered, in two halves of the keyboard, as a menu holds 36 buttons ([puzzles.md](puzzles.md#myst-island-the-rocket)) |
| Rocket sliders, lever and Selenitic book | 4530 | 158, 159, 160, 163, 164, 165, 166, 219, 220, 308 | engine: five slider positions; var 105 | redesign: five sliders stepped a note at a time on close-ups of their own, checked against the engine's notes ([puzzles.md](puzzles.md#myst-island-the-rocket)) |
| Observatory | 4500, 4489, 4490 | 129 to 137, 170 to 177, 192 to 197, 214 | var 71, 73 to 83, 88; engine: date and time, sliders, shown setting | redesign: the date and time in six parts, each stepped by one and by ten on a close-up of its own; the go button shows the sky of the dates the clues name, from views made before the disc is built ([puzzles.md](puzzles.md#myst-island-the-observatory)) |
| Green book (Atrus, ending) | 4168 | 221 | var 302 | direct: movies |

### Redesigns

- **Myst Island tower rotation**: let the player step the tower between the recognised positions whose marker switches are on (and "no position"), drawing the line for each, instead of turning it continuously.
- **Myst Island combination book**: replace hold-to-flip with page buttons that move by one and by five pages and to the first and last, keeping the same pages ([puzzles.md](puzzles.md#myst-island-the-combination-book)).
- **Myst Island clock tower gears**: model the three gears and the weight as discrete state with one press per lever pull, and the effect of holding (the middle gear's extra step, without which the answer cannot be reached) as a second button on each lever ([puzzles.md](puzzles.md#myst-island-the-clock-tower)).
- **Myst Island cabin boiler and tree**: replace the hover that strikes the match and the one that lights the pilot with buttons (the match's one-minute burn dropped), turn the held valves into step buttons and the tree's timed rise and fall into one position per press of the tree, keeping the range in which the alcove can be entered ([puzzles.md](puzzles.md#myst-island-the-cabin-boiler-and-the-tree)).
- **Myst Island imager erase**: replace the timed second press with a fixed confirmation: a first press lights the button, a second erases ([puzzles.md](puzzles.md#myst-island-the-dock-imager)).
- **Myst Island generator and circuit breakers**: keep the ten buttons as toggles, each pressed on a close-up of its own, and keep the voltage beside them by register arithmetic; replace the random breaker with a fixed choice, the breaker of the pressed button's column; the breaker levers become buttons ([puzzles.md](puzzles.md#myst-island-the-generator-and-the-circuit-breakers)).
- **Myst Island rocket sliders**: give each slider its 36 notes, stepped up and down with buttons on a close-up of its own, playing its note; keep the engine's check ([puzzles.md](puzzles.md#myst-island-the-rocket)).
- **Myst Island fireplace grid**: the grid's card shows its two halves, three rows each, as a menu holds 36 buttons; each button shows its close-up, which draws only that button, and on the close-ups of its row presses in or lets out, flipping its bit of its row and keeping which rows are at the pattern (1191); the fireplace's button turns round into the hidden room with the six rows at the engine's pattern; the buttons' and the fireplace's movies are for later ([puzzles.md](puzzles.md#myst-island-the-fireplace)).
- **Myst Island observatory**: replace the sliders and held buttons with step buttons, by one and by ten, on a close-up of each part of the date and time, and precompute the views for the dates the game's clues name and the date play starts at; any other date shows the start's view ([puzzles.md](puzzles.md#myst-island-the-observatory)).

### Not understood

- 118: what card 4705, the card it goes to when the erase sequence runs out, is for (*guess*: the imager's view, as when the player walks away).
- 157, 161 and 162 read image-switch variable 301, which ScummVM does not define (it returns 0); the piano drawing is done by the handlers themselves.
- 105's comparison and 116, 123, 127, 165's answers are engine constants: the archive does not hold them, so the DVD will need them in code.
- **204 on card 4134.** On card 4149 the target, hotspot 2, is a disabled hotspot that
  leads to card 4024, as expected. On card 4134 the target is also 2, but hotspot 2 is
  the turn left to card 4138, already enabled, and the disabled hotspot that leads
  towards the ship (to card 4025) is hotspot 3. Either the game data is off by one here,
  so the ship is never reachable from card 4134, or the target word does not simply
  index the card's hotspots. Every other target checked (202, 206, 208, 209, 214, 216,
  217, 218) names the hotspot the handler needs.
- **Variable word 3 in 217 on card 4642.** The two other calls have variable 0. ScummVM
  does not use it.
- **Unused arguments.** ScummVM ignores the two hotspot arguments of 210 and redraws the
  needles by their variables instead; the original may use them. The target word of 212,
  213, 219 and 220 names a hotspot that ScummVM does not use.
- **205 on card 4532** and the other handlers that do nothing (301–303, 309, 312) may do
  something small in the original engine that ScummVM leaves out (*guess*: sound or
  cursor housekeeping).

### State for the variable catalogue

Engine-held state found (short name: handlers; range):

- fireplace rows: 103, 211; six values of 8 bits (var 23 computed).
- courtyard open boxes: 105 (and the box toggles var 26 to 33); 8 bits.
- ship floating: 105; 0 or 1 (var 10).
- tower angle: 106, 108, 202; 0 to 359, saved. Tower rotating flag and speed: 106, 108; transient.
- imager selection (two digits), imager on, four erased flags, erase step (var 310): 109, 117, 118, 199, 208.
- dock vault state: 113, 114, 198; 0 shut, 1 open and empty, 2 open with the page (var 41); not saved.
- held page: 113, 115, var 24, 25, 41, 102, 103; none, white, or one of six red and six blue pages.
- red and blue pages in book: 115, 300; bits for five ages, the fireplace page and the "all five" mark (var 46, 47).
- ending / current age: 115; var 106 reads the ending.
- clock hour (0 to 11) and minute (steps of 5): 116, 186, 189 (var 37, 43). Bridge raised: 116 (var 12).
- clock gears: three positions 1 to 3, weight position, gears open (var 40): 126, 127, 139, 144, 145, 212.
- cabin safe combination: 121, 123; three digits (var 67 to 69).
- match state: 147, 169, 182; 0 holding, 1 lit, 2 none (var 70), plus a one-minute timer.
- pilot lit (var 98), valve position 0 to 25 (var 99, 305 to 307): 146 to 156, 128, 168.
- tree position 0 to 12 (var 72, 95), tree floor, tree last move time, tree stopped (var 309): 119, 128, 146 to 156, 168, 216, 217.
- generator buttons (10 bits), voltage, tripped breaker 0 to 2 (var 44, 49, 52 to 65, 93, 94, 96, 97): 120, 142, 210, 307.
- rocket slider positions (five heights), lever position, note playing: 158 to 166, 219.
- observatory month, day, year, time, the four slider heights, the shown setting: 129 to 137, 170 to 177, 192 to 197, 133, 214.
- journal and combination book page, page count, turning flags: 101, 102, 180, 190, 191, 200.

Variable meanings learned:

- 2 to 9: marker switches (cabin, clock tower, dock, pool, gears, generator, observatory, rocket).
- 10: ship floating. 12: clock bridge raised. 13: tower at a recognised position. 14: which position (key plaque). 15: tower window view. 16: view from the ladder top.
- 17 to 22: not variables; row selectors for handler 103.
- 23: fireplace pattern right. 24, 25: blue and red fireplace pages present. 26 to 33: courtyard boxes (0 hidden, 1 shut, 2 open).
- 34, 51: imager recording to show. 35, 36: imager digits. 37: clock wheels picture. 40: clock gears open. 41: dock vault state.
- 43: clock time. 44: rocket power (0 none, 1 wrong, 2 right). 45: imager showing water. 46, 47: red and blue book page counts. 48: dock switch against ship. 49: generator running.
- 52 to 61: generator buttons. 62 to 65, 96, 97: generator and rocket gauges. 67 to 69: safe digits. 70: match. 71: observatory lights. 72: tree position.
- 73 to 83, 88: observatory date and time digits. 89 to 92, 300: slider image variables (always 1). 93, 94: breakers tripped. 95: way out of the tree. 98: pilot lit. 99: valve.
- 102, 103: red and blue library pages present. 105: the engine's scratch variable, shared by many handlers. 106: ending.
- 302: green book opened before. 303: bookcase changed. 304: tower map drawn. 305 to 307: boiler lit, steam sound, fully pressurised. 308: safe handle down. 309: tree stopped. 310: imager erase step.

Engine-held state met in the `INIT` and `EXIT` handlers:

| State | Handlers | Range |
|---|---|---|
| library book page | 200 (and the page-turn handlers) | 0 to the book's page count |
| tower angle | 202 (and the map's click handlers) | degrees; vars 13–16 are read from it |
| map clicked | 202 | 0, 1 |
| hotspot enabled (ship on 4134/4149; alcove on 4601/4630/4642) | 204, 217 | 0, 1 |
| butterflies seen | 206 | 0, 1, per session |
| imager on, imager picture | 208 | on/off; a two-digit picture number (vars 34–36, 45, 51 are read from them) |
| generator voltage, shown voltage | 210, 307 | voltage units; vars 44, 49, 62–65, 96, 97 are read from them |
| three gear positions, weight position | 212 | small numbers; fixed by var 40 at card entry |
| next gull time | 213, 215, 222 | a time, media only |
| observatory slider positions, set date and time, wanted date and time | 214 | slider pixel positions; vars 73–83 and 88 are read from the setting |
| pilot light, valve position | 218 (via vars 98, 99) | on/off; valve 0 and up |
| gauge animated | 218, 306 | 0, 1, media only |
| rocket slider positions | 219 | slider pixel positions, 0 meaning never moved |
| linking book shown (rocket) | 219, 308 | none or a movie |
| red and blue pages in book | 300 | a bitmask, one bit per page, plus one bit for "complete" |

Variable meanings learned:

- 0: library bookcase shut; 303: the bookcase has just moved (set by hotspots, cleared by 209).
- 10: ship afloat (gulls fly only when it is not).
- 17–22: the six rows of the fireplace grid, a bitmask each; 23: the grid matches the
  answer (computed by the engine).
- 40: clock tower gears open.
- 46, 47: pages in the red and blue book, 0–5, or 6 once 300 has marked it complete.
- 51: which picture the dock vault imager shows (0 none, 1–4 the four pictures).
- 72: tree position.
- 98: pilot light lit; 99: gas valve position.
- 105: a scratch variable each card uses for its own purpose (door shut/open on 4138,
  blink phase on 4378 and 4500, book state on 4530 and 4168, set to 0 on entering the
  courtyard boxes); held by the engine and shared by every age.
- 106: the ending state (see D'ni); shared by every age.
- 302: the green book has been opened before (set by the `EXIT` of card 4168).
- 304: the tower map's buildings have been drawn.
- 309: the tree is stopped (set to 1 on entering the red and blue book cards, back to 0 on leaving them and card 4168).
- Opcode 40's first argument is an index into the engine's table of ages and start
  cards: 0 Selenitic, 1 Stoneship, 2 Myst Island (library), 3 Mechanical, 4 Channelwood,
  5 intro, 6 D'ni (start card 5038), 7 Myst Island (dock, card 4134), 8 credits, 9 and 10
  Myst Island cards for the two trapped endings (ScummVM).

## Channelwood (`channel`)

33 handlers. Most of the age's engine code works its many controls: vertical levers that
run another hotspot's script when pulled all the way down (the three water-powered
elevators, the pump bridge, the spiral stair door), the six pipe valves whose handles are
dragged from side to side, and the water tank valve. The valves are bits of one value
the engine keeps; about twenty game variables are computed from it and say where water
flows (source: ScummVM, which agrees with every use in the game data). The rest plays
movies (bridge, pipe bridge, elevator rides, holograms) or keeps Sirrus's drawer open for
the length of a visit.

Draggable controls run their down, drag and up handlers with the control's image-switch
variable as the variable word (0 for every lever and valve handle here). A lever is
"fully pulled" when the mouse reaches the bottom of the control's rectangle (its last
frame); on release the handle runs back to the top.

| Handler | Called from | Arguments | What it does | Reads | Writes | Class |
|---:|---|---|---|---|---|---|
| 100 | hotspot 6 of card 3161 (the lever's action, branch for var 7 = 1) | none | Plays the pump bridge movie, raising or lowering the bridge depending on var 1; the script then toggles var 1 (*likely*) | var 1 | — | media |
| 101 | hotspot 0 of card 3225 | a sound | Plays the sound and the pipe bridge movie, extending or retracting depending on var 6, then resumes the background sound; the script then toggles var 6 (*likely*) | var 6 | — | media |
| 102 | 7 cards: 3095, 3230, 3345, 3353, 3459, 3477, 3559 | an image, a card, sometimes a volume | Draws the image over the whole view, waits a moment, goes to the card with a sideways transition and sets the background volume if given. Used to step into an elevator car once its door is open (*likely*; six of the seven targets are elevator cards, and most of these hotspots start disabled, *guess*: until the door is opened). On card 3345 it leads to card 3346 | — | — | none |
| 104 | hotspot 0 of card 3280 (branch for var 8 = 0) | none | Animates the tank valve wheel (seven of the card's images, twice) and opens the water tank valve (*likely*) | — | var 8 (engine: tank valve bit of the valve value) | set (var 8 = 1) |
| 105 | lever mouse-down on 14 cards: 3161, 3246, 3247, 3248, 3251, 3252, … | none | Draws the lever at rest, sets the grabbing cursor and clears the engine's "fully pulled" flag (*likely*) | — | engine: lever fully pulled | none |
| 106 | lever mouse-up on card 3385 | none | Releases the lever (runs it back up) and plays the control's release sound if it has one (*likely*) | — | — | media |
| 107 | lever drag on 6 cards: 3248, 3251, 3254, 3257, 3260, 3265 | none | Moves the lever with the mouse; when it reaches the bottom, plays the control's pull sound once. Nothing else happens: these are levers that do not work from that side (*likely*) | engine: lever fully pulled | engine: lever fully pulled | media |
| 108 | lever drag on 8 cards: 3161, 3246, 3247, 3252, 3256, 3259, 3262, 3385 | none | Moves the lever with the mouse; when it reaches the bottom, runs the mouse-up of the card's action hotspot recorded by handler 201 once (*likely*). That hotspot's script does the work: raise the pump bridge, ride an elevator, open the stair door | engine: lever fully pulled, action hotspot | engine: lever fully pulled | set (it runs a script that sets variables) |
| 109 | hotspot 2 of card 3385 (the lever's action) | none | Plays the hotspot's stair door movie forwards to open or backwards to close, depending on var 16; the script then toggles var 16 (*likely*) | var 16 | — | media |
| 110 | valve handle drag on 6 cards: 3326, 3690, 3729, 3768, 3807, 3846 | none | Moves the valve handle to the frame under the mouse (horizontal), keeping the position for handler 112 (*likely*) | — | engine: valve handle position | media (the position only decides 112) |
| 111 | valve handle mouse-down on the same 6 cards as 110 | none | Plays the control's grab sound, sets the grabbing cursor and does as 110 (*likely*) | — | engine: valve handle position | media |
| 112 | valve handle mouse-up on 18 cards: 3326–3328, 3690–3692, 3729–3731, 3768–3770, 3807–3809, 3846–3848 | none | Sets the card's valve variable (named by handler 202) to 1 or 0 by which half of its travel the handle was left in, plays the release sound and redraws the valve (*likely*) | engine: valve handle position, valve variable | one of vars 9–14 (engine: one bit of the valve value) | set |
| 113 | valve handle drag on 6 cards: 3327, 3691, 3730, 3769, 3808, 3847 | none | As 110 for the second view of each valve (the handle's frames run the other way, from another origin) (*likely*) | — | engine: valve handle position | media |
| 114 | valve handle mouse-down on the same 6 cards as 113 | none | As 111, for the second view (*likely*) | — | engine: valve handle position | media |
| 115 | valve handle drag on 6 cards: 3328, 3692, 3731, 3770, 3809, 3848 | none | As 110 for the third view of each valve (frames reversed) (*likely*) | — | engine: valve handle position | media |
| 116 | valve handle mouse-down on the same 6 cards as 115 | none | As 111, for the third view (*likely*) | — | engine: valve handle position | media |
| 117 | hotspots 1–4 of card 3012 | a button number, 0 to 3 | Selects one of four recordings on the holoprojector monitor: sets var 17 to the button, redraws the button lights and plays that monitor movie (unless it is already playing) (*likely*) | var 17 | var 17 | set (var 17 = argument) |
| 118 | hotspot 0 of card 3318 | none | Opens Sirrus's bed drawer: sets var 18 to 1 and redraws the drawer and the red page (var 102) (*likely*) | — | var 18 | set (var 18 = 1) |
| 119 | hotspot 3 of card 3531 (on the way to card 3333) | none | Pauses the background sound, plays the full-size hologram movie chosen by var 17, then resumes the sound (*likely*) | var 17 | — | media |
| 120 | lever mouse-down on card 3265 | none | Draws image 3970 over the whole view, then as 105 (*likely*) | — | engine: lever fully pulled | none |
| 121 | lever mouse-up on card 3265 | none | As 106, then draws the card's own image back and plays sound 5265 (*likely*) | — | — | media |
| 122 | hotspot 0 of card 3280 (branch for var 8 = 1) | none | Animates the tank valve wheel the other way and closes the water tank valve (*likely*) | — | var 8 (engine: tank valve bit) | set (var 8 = 0) |
| 123 | 8 action hotspots: 3161 h6, 3246 h1, 3247 h1, 3252 h1, 3256 h1, 3259 h1, 3262 h1, 3385 h2 | a hotspot index | Runs the mouse-up of the hotspot with that index, which is always the card's lever, so the lever is released before the action's movie plays (*observed*: the index is the lever on every card) | — | — | media |
| 124 | lever mouse-up on card 3161 | none | As 106, with the release sound played again (*likely*) | — | — | media |
| 125 | lever drag on card 3271 | none | Moves the lever with the mouse and plays one of two of the control's sounds as the background sound, depending on whether it is fully pulled (*likely*) | — | — | media |
| 126 | lever mouse-up on card 3271 | none | As 106, then plays the release sound as the background sound (*likely*) | — | — | media |
| 127 | 6 action hotspots: 3246 h1, 3247 h1, 3252 h1, 3256 h1, 3259 h1, 3262 h1 | an elevator (1 to 3) and a direction (1 up, 0 down) | Pauses the background sound, plays the ride movie of that elevator, then resumes the sound. The script then changes card and, for elevator 1, sets var 2 (*likely*) | — | — | media |
| 128 | lever mouse-up on 11 cards: 3246, 3247, 3248, 3251, 3252, 3254, … | none | Resumes the background sound, then as 106 (*likely*) | — | — | media |
| 129 | 7 action hotspots (branch for "no water"): 3161 h6, 3246 h1, 3247 h1, 3252 h1, 3256 h1, 3259 h1, 3262 h1 | a sound | Plays the sound unless a sound effect is already playing: what a lever does when there is no water to work it (*likely*) | — | — | none |
| 201 | `INIT` of 8 cards: 3161, 3246, 3247, 3252, 3256, 3259, 3262, 3385 | target: a hotspot index | Records the hotspot that the card's lever (handler 108) triggers (*likely*; the target is the action hotspot on every card, *observed*) | — | engine: action hotspot | none |
| 202 | `INIT` of 18 valve cards (3 per valve), variable word 9–14 | variable word: a valve variable | Records which valve variable the card's handle sets (*likely*; each group of three cards has one of vars 9–14, *observed*) | — | engine: valve variable | none |
| 203 | `INIT` of 4 cards: 3307, 3310, 3318, 3324 | none | Closes Sirrus's bed drawer: var 18 = 0 each time one of his room's close-up cards is entered (*likely*) | — | var 18 | set (var 18 = 0) |
| 300 | `EXIT` of card 3012 | none | Does nothing in ScummVM (*likely*). *Guess*: the original stopped the monitor movie | — | — | none |

### Puzzles and continuous interactions

| Puzzle | Cards | Handlers | State | Translation |
|---|---|---|---|---|
| Water routing (tank valve and six pipe valves) | 3280; 3326–3328, 3690–3692, 3729–3731, 3768–3770, 3807–3809, 3846–3848 | 104, 122; 110–116, 202 | vars 8–14 (bits of one engine value); computed from them: vars 3, 4, 7, 15, 19–29, 31, 32 (var 4 and 32 also use var 6) | redesign: each valve is a two-way switch (direct), but some twenty variables are computed from the valve bits and must be recomputed after every change |
| Valve handles | as above | 110–116 | engine: handle position | direct: dragging only picks one of two sides; a button per side, or a toggle, sets the valve variable |
| Pump bridge lever | 3161 | 105, 108, 124, 201, 123, 100, 129 | var 1 (toggled), needs var 7 | direct: a button that runs the action script (toggle var 1 if var 7, else the "no water" sound) |
| Pipe bridge | 3225 | 101 | var 6 (toggled) | direct |
| Elevator 1 (lower to upper walkway) | 3246, 3247 (also 3248, 3251 and entry 3095, 3353) | 102, 105, 107, 108, 128, 201, 123, 127, 129 | var 2 (set 0 or 1), needs var 15 | direct: a lever button runs the action script; the dead levers (107) only make a sound |
| Elevator 2 | 3252, 3256 (also 3254, 3257 and entry 3459, 3477) | 102, 105, 107, 108, 128, 201, 123, 127, 129 | needs var 3; changes card only | direct |
| Elevator 3 (to the book room) | 3259, 3262 (also 3260, 3265 and entry 3230, 3559) | 102, 105, 107, 108, 120, 121, 128, 201, 123, 127, 129 | needs var 4; changes card only | direct |
| Spiral stair upper door lever | 3385 | 105, 108, 106, 201, 123, 109 | var 16 (toggled) | direct |
| Lever on card 3271 | 3271 | 105, 125, 126 | none | direct: sound only, no state |
| Holoprojector | 3012, 3531, 3333 | 117, 119, 300 | var 17 (0–3) | direct: four buttons setting var 17; the hologram is a movie chosen by var 17 |
| Sirrus's bed drawer and the red page | 3307, 3310, 3318, 3324 | 118, 203 | var 18 (reset on entering), var 102 | direct |
| Blue page | 3012 (also 3003, 3005) | none | var 103 | direct |
| Linking book back to Myst | 3555 | none (common opcode 40) | none | direct |

### Redesigns

- **Channelwood water routing**: the tank valve and six pipe valves are seven variables (8–14), and the water-flow variables 3, 4, 7, 15, 19–29, 31 and 32 are read through formulas over them (and var 6) wherever a card reads them, so that elevators, the pump bridge, sounds and pictures follow ([puzzles.md](puzzles.md#channelwood-the-water)).

### Not understood

- 120 and 121 (card 3265): the image drawn on grabbing the lever (3970) is also drawn by the card's exit script on the way to card 3262; *guess*: it is the car with its door shut, so the door seems to close while the lever is held. The lever itself does nothing there (107).
- 125 and 126 (card 3271): what the lever is in the game; it changes no state.
- 300: what the original engine did on leaving card 3012.

### State for the variable catalogue

- engine: valve value, one byte; bit per valve: var 8 (tank), vars 9–14 (pipe valves). Written by 104, 122, 112; read by everything else through computed vars 3, 4, 7, 15, 19–29, 31 (0–2), 32 (0–2).
- engine: lever fully pulled, flag; 105, 107, 108, 120. Per card, never needed by a walkthrough.
- engine: lever action hotspot (201) and valve variable (202): per-card settings from `INIT`, constant per card.
- engine: valve handle position, 0 to the handle's frame count; 110, 111, 113–116, read by 112.
- var 17: holoprojector selection, 0–3 (117 writes, 119 reads). Kept in the saved game per ScummVM.
- var 18: Sirrus's bed drawer open; not saved, reset by 203. Var 102 is computed from it and the red page.
- vars 1, 2, 5, 6, 16: pump bridge up, elevator 1 up, lower stair door, pipe bridge extended, upper stair door (ScummVM). Var 33 is computed from var 16 and a temporary value.
- var 30: a door on the current card is open (set by scripts, not saved).

## Mechanical (`mechan`)

42 handlers: 100–132, 200–206, 209 and 300.
Most of the age's engine code runs the fortress: the elevator's rotation lever, the
two levers that turn the fortress itself and the simulator of them, and the elevator
that has to be left before it goes down. The rest are short animations, hover lights
and handlers that enable a hotspot when a variable is set.

| Handler | Called from | Arguments | What it does | Reads | Writes | Class |
|---:|---|---|---|---|---|---|
| 100 | hotspot 7 of card 6027 (both branches); hotspots 6 and 7 of card 6238 (both branches) | a hotspot index | Turns the hotspot (the secret passage behind the throne) on or off by the variable word: on when it is set. Called right after the script toggles the panel variable (*likely*) | var 0 (6027), var 1 (6238) | engine: the hotspot's enabled flag | none (card-local, follows the variable) |
| 101 | crank (kind 11) on card 6220, mouse down | none (uses the control's two sounds and its movie) | Starts the crank movie and its looping sound and notes the time | – | engine: bird timer | media |
| 102 | crank on card 6220, drag | none | Does nothing | – | – | none |
| 103 | crank on card 6220, mouse up | none | Stops the crank, plays the release sound and lets the bird sing for as long as the crank was held | engine: bird timer | engine: bird timer | media (a fixed song is enough) |
| 104 | hotspot 2 of card 6043 | none | Plays the snake box movie (hotspot 3) | – | – | media |
| 105 | hotspot 1 of card 6159 (both branches) | none | Plays the fortress staircase movie, the half that matches the staircase's state before the script toggles var 10 | var 10 | – | media |
| 106 | lever (kind 12) on card 6180, mouse down | none | Starts the elevator-rotation lever: draws it at rest, stops the background sound, speed 0 | – | engine: lever speed | puzzle |
| 107 | lever on card 6180, drag | none | The lever follows the pointer; how far it is pulled sets the speed of the cog; while held the cog turns and each full turn advances the rotation one step | engine: gear position | engine: lever speed | puzzle |
| 108 | lever on card 6180, mouse up | none | Lets the lever spring back; if it was pulled at all, the cog runs down and the rotation advances one more step (of ten, wrapping), with a sound | var 11, engine: lever speed, gear position | var 11, var 12 (engine: gear position) | puzzle (speed and duration of a drag decide the result) |
| 109 | lever on card 6156, mouse down | none | Starts the fortress speed lever | – | – | puzzle |
| 110 | lever on card 6156, drag | none | The lever follows the pointer; its position is the fortress acceleration | – | engine: rotation speed lever (0 to the lever's last frame) | puzzle |
| 111 | lever on card 6156, mouse up | none | Lets the speed lever spring back to 0 | – | engine: rotation speed lever | puzzle |
| 112 | lever on card 6156, mouse down | none | Starts the fortress brake lever, drawn where it was left | engine: brake lever | – | puzzle |
| 113 | lever on card 6156, drag | none | The lever follows the pointer; the brake stays where it is left | – | engine: brake lever | puzzle |
| 114 | lever on card 6156, mouse up | none | Redraws the brake lever where it was left | engine: brake lever | – | puzzle |
| 115 | lever on card 6044, mouse down | none | As 109, for the simulator | – | – | media (the simulator changes no game state) |
| 116 | lever on card 6044, drag | none | As 110, for the simulator | – | engine: simulator speed lever | media |
| 117 | lever on card 6044, mouse up | none | As 111, for the simulator | – | engine: simulator speed lever | media |
| 118 | lever on card 6044, mouse down | none | As 112, for the simulator | engine: simulator brake | – | media |
| 119 | lever on card 6044, drag | none | As 113, for the simulator | – | engine: simulator brake | media |
| 120 | lever on card 6044, mouse up | none | As 114, for the simulator | engine: simulator brake | – | media |
| 121 | hotspots 2 and 3 of card 6119, hotspot 3 of card 6120, hotspots 0 and 2 of card 6327 | a start and an end time | Plays part of the elevator window movie (the shaft passing by) between the two times and waits for it | – | – | media |
| 122 | hotspot 2 of card 6120 (the middle button at the top, branch for var 14 = 0) | none | Starts a countdown of about five seconds, one blip a second. If the player is still in the cabin when it ends, plays the ride down and goes to card 6327 with the elevator in the middle; either way the elevator is then marked "too late" (var 14 reads 2) | engine: player in cabin | var 13, var 14 (engine: countdown, too-late flag), engine: player in cabin | puzzle (real-time escape) |
| 123 | hotspot 0 of card 6120 (branch for var 14 = 1); hotspot 3 of card 6156 | a start and an end time | Plays part of the outside view of the elevator moving, between the two times | – | – | media |
| 124 | hotspot 3 of card 6156 (the elevator's down button at the top) | none | Stops the gears movie before the ride down; the fortress direction was already kept by 205 | – | engine: gears movie stopped | none |
| 125 | hotspot 4 of card 6267 (branch for var 15 = 1) | none | Plays the movie of the staircase opening, before the script toggles var 4 | – | – | media |
| 126 | hotspot 0 of card 6120 (branch for var 14 = 1, after var 23 is toggled) | none | Waits until the countdown of 122 has run out; with the player out of the cabin, the elevator then leaves without them | engine: countdown | (through 122's countdown) var 14 | puzzle (part of the elevator escape) |
| 127 | hover area 3 of card 6226, enter | none | Lights the first crystal | – | var 20 | set (lit while hovered) |
| 128 | hover area 3 of card 6226, leave | none | Unlights it | – | var 20 | set |
| 129 | hover area 4 of card 6226, enter | none | Lights the second crystal | – | var 21 | set |
| 130 | hover area 4 of card 6226, leave | none | Unlights it | – | var 21 | set |
| 131 | hover area 5 of card 6226, enter | none | Lights the third crystal | – | var 22 | set |
| 132 | hover area 5 of card 6226, leave | none | Unlights it | – | var 22 | set |
| 200 | `INIT` of cards 6027 (target hotspot 6) and 6238 (target hotspot 4) | none | As 100 on entry: the passage hotspot is on when the panel variable is set | var 0 (6027), var 1 (6238) | engine: hotspot enabled | none |
| 201 | `INIT` of card 6159 | three hotspot indexes | Turns the first two hotspots on when the staircase is up (var 10 = 0) and the third when it is down | var 10 | engine: hotspots enabled | none |
| 202 | `INIT` of card 6220 | none | Remembers the bird movie and stops any song | – | engine: bird timer | none |
| 203 | `INIT` of card 6043 | none | Remembers the snake box movie | – | – | none |
| 204 | `INIT` of card 6180 | a sound | Keeps the sound for each rotation step and puts the cog at rest | – | var 12 (engine: gear position), engine: lever speed | puzzle (part of the elevator rotation) |
| 205 | `INIT` of card 6156 | four sounds, one per direction | Shows the gears movie at the current fortress direction and starts a continuous simulation: the speed lever accelerates the gears, the brake slows them, they settle on the nearest of four directions, and the new direction is kept with its sound | var 5, engine: both levers | var 5, var 6 (engine: fortress direction) | puzzle (continuous physics) |
| 206 | `INIT` of card 6044 | two start-up sounds, four direction sounds | Runs the simulator's start-up animation, then the same simulation as 205 on the hologram movie; the result is shown and nothing is kept | engine: simulator levers | engine: simulator position | media (changes no game state) |
| 209 | `INIT` of card 6044 (before 206) | none | Remembers the start-up movie for 206 | – | – | none |
| 300 | `EXIT` of card 6120 | none | Does nothing | – | – | none |

### Puzzles and continuous interactions

| Puzzle | Cards | Handlers | State | Translation |
|---|---|---|---|---|
| Throne secret passages | 6027, 6238 | 100, 200 | var 0, var 1 | direct: toggle the variable, show the passage when it is set |
| Fortress staircase | 6159 | 105, 201 | var 10 | direct: a toggle and one of two movies |
| Sirrus's mechanical bird | 6220 | 101, 102, 103, 202 | engine: bird timer | direct: one button plays one fixed-length song (the hold length only sets the song's length) |
| Snake box | 6043 | 104, 203 | none | direct: a button plays the movie |
| Crystals | 6226 | 127–132 | vars 20–22 | direct: lit only while pointed at; a button per crystal, or the lit images alone |
| Elevator rotation | 6180, and the cards that read vars 7, 11 (6159, 6167, 6172) | 106, 107, 108, 204 | var 11 (position, 0–9), var 12 (cog), var 7 (door open, computed from var 11) | redesign: a held lever turns a cog at a speed set by how far it is pulled and the position advances per turn; replace with a button that advances one step |
| Fortress rotation | 6156 (and cards that read vars 5, 6) | 109–114, 124, 205 | var 5 (direction 0–3), var 6; engine: speed and brake levers | redesign: two levers drive a physics simulation that settles on one of four directions; replace with buttons that turn the fortress to the next direction |
| Fortress simulator | 6044 | 115–120, 206, 209 | engine only | media (no state): same physics as the fortress, shown only; its start-up movie plays, and its levers have no button |
| Elevator ride and escape at the top | 6119, 6120, 6327, 6150, 6151, 6156 | 121, 122, 123, 126 | var 13 (floor 0–2), var 14 (0 idle, 1 counting, 2 too late), var 23 (in cabin) | redesign: the player must press the button and step out within about five seconds; replace with a "press and step out" choice that leaves the elevator in the middle |
| Staircase code lock | 6267 | 125 | vars 16–19 (shapes), var 15 (computed: already open, right or wrong), var 4 | redesign: a button per wheel and the lock's button with var 15's cases over vars 16–19 and var 4; the card draws the wheels at rest and each wheel has a close-up; the answer is held in engine code, not in the data |
| Linking book to Myst | 6262 | none (opcode 40) | – | direct |

### Redesigns

- **Mechanical elevator rotation**: the speed-and-time lever is a button that advances the rotation one step of ten, the cog drawn at rest, and its movie played as the cog runs down on each press, and var 7 is read through a formula over var 11 ([puzzles.md](puzzles.md#mechanical-the-elevator-rotation)).
- **Mechanical fortress rotation**: the speed lever is a button that turns the fortress to the next of its four directions, going round, and the brake does nothing of its own; the gears' movie is held at the direction and plays the turn to the next on each press; the direction's sound is for later. The simulator (115–120, 206, 209) keeps nothing: its levers get no button, and it shows only its start-up movie, as its card is shown. Var 6 is read through a formula over var 5 ([puzzles.md](puzzles.md#mechanical-the-fortress-rotation)).
- **Mechanical elevator escape**: at the top, after the middle button is pressed, offer "stay" (the middle button again: ride to the middle, card 6327, var 13 = 1, var 14 = 2) and "step out" (the doorway: the elevator leaves, var 13 = 1, var 14 = 0 as the doorway's script sets it, card 6151) without a timer ([puzzles.md](puzzles.md#mechanical-the-elevator-escape)).
- **Mechanical code lock**: each wheel is a button that turns it a symbol, and the lock's button opens the staircase at the answer (var 4 = 1, card 6264), shows the lock again at any other symbols, and shuts the staircase once open, in place of the switch on var 15; the lock's card shows the wheels at rest and each wheel has a close-up of its own (62671–62674); handler 125's movie is for later ([puzzles.md](puzzles.md#mechanical-the-code-lock)).

### Not understood

- 300 on the `EXIT` of card 6120 and 102 on the bird crank do nothing in ScummVM; it is not known whether the original did anything there (*guess*: no).
- 209 is called with target hotspot 1 and 206 with target 0, and both use the hotspot that calls them, not an argument; *observed* in the data, the reason for the split is not known.
- ScummVM reports that the gears movie shipped with the ME is shorter than the one the rotation code expects, so the original ME engine could only settle on two of the four fortress directions; ScummVM works around it by counting loops. Our redesign should not depend on the movie's length. Not checked against the disc's movie.

### State for the variable catalogue

Engine-held state:

- fortress direction: 205 (writes), 124; 0–3; read as var 5 and var 6.
- elevator rotation position: 106–108; 0–9; read as var 11.
- elevator cog position: 204, 106–108; fractional, read as var 12 (0–5).
- elevator countdown and too-late flag: 122, 126; about five one-second ticks; read through var 14.
- player in cabin: 122 sets, toggling var 23 clears.
- crystal lit: 127–132; one of none or three crystals; read as vars 20–22.
- fortress speed and brake levers, simulator speed and brake and position: 109–120, 205, 206; lever frames (0 to about 10), position 0–3.
- bird song timer: 101, 103, 202.

Variable meanings (ScummVM, *likely*): 0 Achenar's throne panel open; 1 Sirrus's throne panel open; 2 Achenar's crate lid and blue page (computed, 0–3); 3 crate open; 4 staircase to the Myst book open (book room); 5 fortress direction (0–3); 6 fortress faces the direction that shows the big cog (computed from 5); 7 elevator door open (computed from 11); 10 fortress staircase state; 11 elevator rotation (0–9); 12 cog (computed, 0–5); 13 elevator floor (0 bottom, 1 middle, 2 top); 14 elevator countdown (0, 1, 2 = too late); 15 code lock result (computed: 0 already open, 1 right, 2 wrong); 16–19 code lock shapes, 0–9 each — a toggle (opcode 0) on them steps the shape by one and wraps, it does not write 0 or 1, so the index's values for them are wrong; 20–22 crystals lit; 23 toggling it marks the player out of the cabin; 102, 103 red and blue page of this age still present.

## Selenitic (`selen`)

25 handlers, for three machines: the maze runner (a car driven through a maze of about
290 positions, held only by the engine, with a movie for each move and a hint sound
for some positions), the sound receiver (a dish turned round a full circle for each of
five sound sources, with a sound that changes as it comes near a target angle) and the
sound lock (five sliders, each one of ten notes, checked against an answer the engine
holds). Draggable controls run their handlers with the control's image-switch variable
as the variable word; some button hotspots pass a number the same way (a move for 100,
a source for 105–109), so those variable words are parameters, not variables written.

| Handler | Called from | Arguments | What it does | Reads | Writes | Class |
|---:|---|---|---|---|---|---|
| 100 | hotspots 4–7 of card 1191 (branch when the move is allowed) | variable word: the move (0 forward, 1 left, 2 right, 3 back) | Moves the maze runner: looks up the next position and the movie in the engine's maze table, plays the movie in the window, turns back round first for a move back, updates the compass, and after a move forward or back plays the hint sound for the new position (*likely*) | engine: maze position and direction | engine: maze position and direction (vars 7, 25, 31–33 are computed from them) | puzzle |
| 101 | hotspot 8 of card 1191 | none | Plays the hint sound for the maze runner's position again, lighting the button meanwhile (*likely*) | engine: maze position | — | media |
| 102 | hotspot 2 of card 1245 | none | The receiver's sigma button: for each of the five sources in a fixed order, shows its view and plays the sound it would give at its stored angle, then restores the selected source and lights the button (*likely*) | engine: angles, selected source; vars 0–4 | engine: sigma pressed (var 26) | puzzle (engine-computed sounds) |
| 103 | right arrow (hotspot 0, image var 18) mouse-down on card 1245 | none | Starts turning the dish clockwise: lights the button, stops the effect, clears the sigma button and sets the turning speed to slow; the turning itself runs in the engine's per-frame loop, speeding up the longer the button is held (*likely*) | engine: angle | engine: direction, speed, start time, angle, sigma pressed | puzzle |
| 104 | left arrow (hotspot 1, image var 19) mouse-down on card 1245 | none | As 103, anticlockwise (*likely*) | engine: angle | as 103 | puzzle |
| 105 | hotspot 7 of card 1245, variable word 9 | a sound | Selects source 0 (variable word minus 9): if not already selected, switches the angle and dish view to that source's, plays the sound and lights the source button; clears the sigma button (*likely*) | engine: selected source, angles | engine: selected source (vars 9–13 computed), sigma pressed | set (selected source = 0) |
| 106 | hotspot 6 of card 1245, variable word 10 | a sound | As 105, source 1 | as 105 | as 105 | set |
| 107 | hotspot 5 of card 1245, variable word 11 | a sound | As 105, source 2 | as 105 | as 105 | set |
| 108 | hotspot 4 of card 1245, variable word 12 | a sound | As 105, source 3 | as 105 | as 105 | set |
| 109 | hotspot 3 of card 1245, variable word 13 | a sound | As 105, source 4 | as 105 | as 105 | set |
| 110 | hotspot 0 of card 1177 | an exit card and an entry card, then an animation (a count and two rectangles with steps) | The maze runner's door button: if the runner is at the maze entry goes to the entry card, if at the maze exit goes to the exit card, with that card's sound and the animation; elsewhere nothing happens. The script then sets var 30 (*likely*) | engine: maze position | — | puzzle (card change decided by the maze position) |
| 111 | hotspots 3–7 of card 1245, after 105–109 | none | Plays, as the background sound, the sound for the selected source at its angle: silence-like static, a "near" sound within a band of the target angle (blinking the arrow that points towards it), or the source's own sound at the target. Only a source whose emitter (one of vars 0–4) is on gives anything but static (*likely*) | engine: selected source, angle; vars 0–4 | engine: near-blink counter | puzzle |
| 112 | slider drag on card 1147, image vars 20–24 | none | Plays the note for the slider's current height, when it changes (*likely*) | engine: slider position, last note | engine: last note | puzzle (slider) |
| 113 | slider mouse-down on card 1147, image vars 20–24 | none | Sets the grabbing cursor, pauses the background sound and plays the note for the slider's height (*likely*) | engine: slider position | engine: last note | media |
| 114 | slider mouse-up on card 1147, image vars 20–24 | none | Snaps the slider to the middle of the nearest of ten steps, stores it in its variable (the control has just written its raw position there), redraws it, plays the release sound and resumes the background sound (*likely*) | vars 20–24 | vars 20–24 | puzzle (slider) |
| 115 | hotspot 5 of card 1147 | a closed card, an open card, a sound, an animation (delay, count, rectangles) | The lock's button: plays each slider's note in turn, lighting it, and compares each step with a fixed answer the engine holds. If all five match, goes to the closed card, then to the open card with the sound and the animation (the door opening); else the button goes dark (*likely*) | vars 20–24 | — (no variable records that the lock opened) | puzzle |
| 116 | receiver arrow drag (hotspots 0 and 1) on card 1245 | none | Does nothing in ScummVM (*likely*): the turning is done by the engine's per-frame loop | — | — | none |
| 117 | receiver arrow mouse-up (hotspots 0 and 1) on card 1245 | none | Stops turning, plays the sound for the new angle (as 111) and turns the arrow's light off (*likely*) | engine: direction, angle | engine: direction | puzzle |
| 200 | `INIT` of card 1191, target hotspot 9 | none | Records the compass image switch (var 25) (*likely*) | — | engine: control reference | none |
| 201 | `INIT` of card 1191, target hotspot 1 | none | Records the window the maze movies play in (*likely*) | — | engine: control reference | none |
| 202 | `INIT` of card 1191, target hotspot 8 | none | Records the hint sound button's light (var 27) (*likely*) | — | engine: control reference | none |
| 203 | `INIT` of card 1245 | none | Starts the receiver: turns on the engine's per-frame loop that turns the dish and updates the sound, records the card's arrows, sigma button, source buttons, view and angle digits, sets the view to the selected source's angle and clears the sigma button (*likely*) | engine: selected source, angles | engine: receiver running, sigma pressed, blink counter | puzzle (starts a continuous loop) |
| 204 | `INIT` of card 1147 | none | Places each slider (vars 20–24) at its stored position, records the lock button (var 28) and forgets the last note (*likely*) | vars 20–24 | engine: last note | none |
| 205 | `INIT` of card 1191, target hotspot 7 | none | Records the right arrow's light (*likely*) | — | engine: control reference | none |
| 206 | `INIT` of card 1191, target hotspot 6 | none | Records the left arrow's light (*likely*) | — | engine: control reference | none |

### Puzzles and continuous interactions

| Puzzle | Cards | Handlers | State | Translation |
|---|---|---|---|---|
| Sound emitters (five switches) | 1086, 1090, 1158, 1228, 1251 | none | vars 0–4, toggled by scripts | direct |
| Receiver hatch and tunnel lights | 1243, 1244 (var 5); 1257, 1259, 1272, 1275 (var 6) | none | vars 5, 6 | direct |
| Sound receiver | 1245 | 102–109, 111, 116, 117, 203 | engine: selected source (0–4), one angle per source (0–3599), turning speed; vars 0–4 | redesign: the dish turns continuously while an arrow is held, speeding up; the sound depends on the angle against a target the engine holds; on the disc the arrows step through a few stops per source, a card per source ([puzzles.md](puzzles.md#selenitic-the-sound-receiver)) |
| Sound lock | 1147, 1139, 1140 | 112–115, 204 | vars 20–24 (slider positions, ten steps each) | redesign: five vertical sliders dragged by mouse, each playing notes as it moves; checked against an answer the engine holds; on the disc each slider steps a note at a time on a close-up of its own ([puzzles.md](puzzles.md#selenitic-the-sound-lock)) |
| Maze runner | 1191, 1177, 1179, 1180 | 100, 101, 110, 200–202, 205, 206 | engine: position (0–289, of which two are the entry and exit) and direction (0–8); var 30 | redesign: the position and the move table are only in the engine, each move plays a movie, the hint sound depends on the position; on the disc the cockpit has a look for each position and a button for each move that leads somewhere, the table held as plain facts ([puzzles.md](puzzles.md#selenitic-the-maze-runner)) |
| Red and blue pages | 1228 (red), 1155 (blue) | none | vars 102, 103 | direct |
| Linking book back to Myst | 1076 | none (common opcode 40) | none | direct |

### Redesigns

- **Selenitic sound receiver**: each arrow is a button that steps the angle of the source shown to the next of 39 stops (every ten degrees, the engine's angle and the ends of the band around it), going round; the receiver's card shows the first source and each other source has a card of its own (12451–12454), which its button shows; with the source's emitter on, the arrow pointing towards the engine's angle is lit within the band and both at the angle; the sounds, and the sigma button's playing of them, are for later ([puzzles.md](puzzles.md#selenitic-the-sound-receiver)).
- **Selenitic sound lock**: each slider has a close-up (11471–11475), a copy of the lock's card, where the upper and lower halves of its track step it a note up or down, stopping at the ends; the lock's card draws the sliders at rest; the button shows the door open (1140) with every slider at the engine's note, kept as a bitmask beside the sliders (1137); the notes' sounds are for later ([puzzles.md](puzzles.md#selenitic-the-sound-lock)).
- **Selenitic maze runner**: the cockpit is one scene with a look for each of the 290 positions (36 places of eight headings, the entry and the exit), whose forward, left, right and back buttons each make the engine's table's move where it leads somewhere; the door button opens onto the station at the entry or the exit; each move plays the engine's movies in the window and, forward or back, the arrival's hint sound, which the hint button plays again ([puzzles.md](puzzles.md#selenitic-the-maze-runner)).

### Not understood

- 116: registered as doing nothing in ScummVM; the original may have done the turning here instead of in a per-frame loop.
- 115 goes to the closed card and then at once to the open card; *guess*: the first change only gives the dissolve transition. Nothing records that the lock is open; *guess*: the door is found shut again once card 1140 is left.
- Vars 20–24 read as 1 in ScummVM whatever the slider position (so that the image switch shows the slider), while the position is stored under the same numbers. The archive only reads them for drawing; the catalogue needs two meanings.

### State for the variable catalogue

- engine: maze position, 0–289 (two values are the entry and the exit); 100, 101, 110. Var 7 (display, 0–3), 31 (forward allowed), 32 (turning allowed: not at the entry or the exit), 33 (back allowed: not at the entry) are computed from it. Not saved per ScummVM (starts at the entry).
- engine: maze direction, 0–7, or 8 at the entry and exit; 100; read as var 25.
- engine: receiver selected source, 0–4; 102, 105–109, 111, 203; read as vars 9–13 (one each). Saved.
- engine: receiver angle per source, five values 0–3599 (tenths of a degree); 102–104, 111, 117, 203; the current one read as its four digits, vars 14–17. Saved.
- engine: receiver turning direction (0–2), speed (five levels), start time, running flag, near-blink counter; 103, 104, 111, 117, 203. Transient.
- engine: receiver sigma pressed; 102–109, 203; read as var 26.
- engine: sound lock last note; 112, 113, 204. Transient.
- vars 0–4: the five sound emitters on (the order of sources at the receiver is not the order of these variables). Var 5: receiver hatch open. Var 6: tunnel lights on. Vars 20–24: slider positions, saved. Var 30: maze runner door open (not saved). Vars 18, 19, 27, 28: image switches of the receiver arrows, hint button and lock button (fixed reads). Var 8 always reads 0.

## Stoneship (`stone`)

36 handlers: 100–122, 125, 200–210 and 300.
The age's engine code is mostly about water and power: the pump that drains one part
of the island at a time, the lighthouse chest and its key, the generator that charges
a battery which runs down in real time, the compass rose, and the tunnel lights and
alarm that follow the power. The rest open and close drawers and doors, play short
movies, and run the telescope and hologram.

| Handler | Called from | Arguments | What it does | Reads | Writes | Class |
|---:|---|---|---|---|---|---|
| 100 | hotspots 0, 1, 2 of card 2185 (branch 0, the button being pressed in) | none | Draws the pump button that is currently in as released, before the script toggles the new one | vars 0–2 (engine: pump state) | – | none (draws only; the toggle itself clears the others) |
| 101 | hotspot 0 of card 2255, hotspot 2 of card 2294 | a rectangle, a transition and a step count | Opens the door to a brother's room: marks it open, redraws the door image and plays the transition over the rectangle | var 16 | var 18 = 1 | set |
| 102 | hotspots 1 and 2 of card 2080 | a start and an end time | Plays part of the movie of the Myst book rising from or sinking into the table | – | – | media |
| 103 | hotspots 0, 1, 2, 4, 6, 8, 10 of card 2197 | a hotspot (image switch) index, and on hotspot 1 a flag for a plain copy | Draws the drawer open with a slide transition; the bottom drawer is drawn with or without the red page | var 102 (bottom drawer) | – | media |
| 104 | hotspots 7–13 of card 2004; hotspots 3, 5, 7, 9, 11, 12 of card 2197 | a hotspot index | Closes the drawer: marks no drawer open, redraws the card and slides the drawer shut | – | var 21 = 0 | set |
| 105 | drag area (kind 11) on card 2218, mouse down | none | Starts turning the telescope: notes the pointer | – | – | media |
| 106 | drag area on card 2218, drag | none | Pans the telescope view across a panorama by the pointer's horizontal movement, wrapping round; draws the lighthouse when it is in view | var 14 (engine: power) | engine: telescope angle | media (reads only) |
| 107 | drag area on card 2218, mouse up | none | Restores the cursor | – | – | none |
| 108 | generator handle (kind 11) on card 2161, mouse down | none (uses the control's sounds and movie) | Starts the handle movie and sound and starts charging: every second held adds charge | engine: battery charge | engine: battery charge, charging | puzzle (timed hold) |
| 109 | generator handle on card 2161, drag | none | Does nothing | – | – | none |
| 110 | generator handle on card 2161, mouse up | none | Stops charging; if there is charge (capped at about ten minutes), power comes on and the battery starts running down in real time; when it is empty the power goes off, or fails if a side door is open | engine: battery charge, var 15 | var 14 (engine: power state), engine: battery timer | puzzle (real-time battery) |
| 111 | hotspots 0–6 of card 2004 | a hotspot (image switch) index | Draws one of Achenar's drawers open with a slide transition | – | – | media |
| 112 | hotspot 1 of card 2013 (both branches), variable word 29 | a start and an end time, a direction (unused) | Plays the hologram between the two times; when turning it on, it stops at the frame picked with the slider instead | var 29, engine: hologram position | – | media |
| 113 | slider (kind 11) on card 2013, mouse down | none | Does nothing that matters | – | – | none |
| 114 | slider on card 2013, drag | none | Moves the slider with the pointer, keeps the matching hologram frame and shows it if the hologram is on | var 29 | engine: hologram position | media (picks a frame, no game state) |
| 115 | slider on card 2013, mouse up | none | Restores the cursor | – | – | none |
| 116 | the 32 buttons (hotspots 0–31) of card 2111, branch for var 14 = 1 | a flag: whether this button is the right one (so the answer is in the data, as one argument per button) | Right button: the ship chamber light comes on. Wrong button: the power fails, the light goes off and the battery is emptied. Then redraws the card | – | var 16, var 14 (engine: power state), engine: battery timer | set (a condition-free set per button (plus emptying the battery)) |
| 117 | hotspot 0 of card 2132 | none | Plays the valve movie: closing, opening, or opening with water pouring out of the chest, by the valve and chest-water state, before the script toggles vars 6 and 10 | var 6, var 10 | – | media |
| 118 | hotspot 1 of card 2126 (after it goes to card 2171) | none | If the player holds the trapdoor key, it falls; the cursor goes back to normal | var 8 | var 8 (1 becomes 2) | set (conditional) |
| 119 | hotspot 0 of card 2143 (branch for var 12 = 1) | none | Plays the trapdoor lock opening; adds a water sound when the lighthouse is not drained | var 0 (engine: pump state) | – | media |
| 120 | hotspot 1 of cards 2247, 2251, 2285, 2289 (branch for var 33 = 1) | which of four door movies | Plays the movie of the side door in the tunnel moving, with the cursor hidden and background sound paused | – | – | media |
| 121 | hover area 1 of cards 2205 and 2207, enter | none | Plays the cloud orb movie with its looping sound | – | – | media |
| 122 | hover area 1 of cards 2205 and 2207, leave | none | Stops the orb, plays the stop sound and wipes the area back | – | – | media |
| 125 | hotspots 0–6 and `EXIT` of card 2004; hotspots 0, 2, 4, 6, 8, 10 and `EXIT` of card 2197; variable word 21 | the first drawer's hotspot index | If a drawer is open, closes it (as 104, for the drawer whose index is the argument plus var 21 less one) | var 21 | var 21 = 0 | set |
| 200 | `INIT` of card 2013 (target hotspot 4) | none | Remembers the hologram movie and clears the picked frame | – | engine: hologram position | none |
| 201 | `INIT` of card 2013 (target hotspot 5) | none | Remembers the slider movie | – | – | none |
| 202 | `INIT` of card 2160 (target hotspot 1) | none | Sets the battery gauge's height from the remaining charge | engine: battery timer | – | none |
| 203 | `INIT` of 6 cards: 2241, 2254, 2255, 2274, 2292, 2294 | a count of images (0 or 2), the images, an alarm sound | As 205, and starts a loop: every 1.5 seconds, while the power has failed, the tunnel flashes dark and the alarm sounds | var 14 | engine: alarm loop running | media |
| 204 | `INIT` of card 2160 (target hotspot 1) | none | Keeps the battery gauge updating while the card is shown | engine: battery timer | – | media |
| 205 | `INIT` of 43 cards: 2088, 2093, 2094, 2099, … | a count of images (0 or 2), the images, an alarm sound | Keeps the tunnel's dark images and alarm sound for the alarm loop (which 203 starts) | – | – | none |
| 206 | `INIT` of 4 cards: 2020, 2210, 2234, 2272 | none | Stops the alarm loop (leaving the tunnels) | – | engine: alarm loop running | none |
| 207 | `INIT` of card 2138 | none | Marks the lighthouse chest closed each time the card is entered | – | var 7 = 0 | set |
| 208 | `INIT` of card 2218 | the panorama image and two lighthouse images (dark and lit) | Starts the telescope facing its start, with the lighthouse light blinking once a second when the power is on | var 14 | engine: telescope angle, blink | media |
| 209 | `INIT` of card 2004 | two counted lists of hotspot indexes | If the bottom drawer with the torn note is not closed, turns the first list's hotspots off and the second's on | var 34 | engine: hotspots enabled | none |
| 210 | `INIT` of cards 2205, 2207 | two sounds | Remembers the orb movie and its two sounds for 121 and 122 | – | – | none |
| 300 | `EXIT` of card 2218 | none | Does nothing | – | – | none |

### Puzzles and continuous interactions

| Puzzle | Cards | Handlers | State | Translation |
|---|---|---|---|---|
| Pump (draining the island) | 2185 | 100 | vars 0, 1, 2 (one engine value: at most one button in), var 15 | direct: each button toggles its variable and clears the others ([puzzles.md](puzzles.md#stoneship-the-pump-and-the-lighthouse)) |
| Lighthouse chest: valve and water | 2132 | 117 | var 6, var 10, vars 3, 4 (computed) | direct: toggles and one of three movies ([puzzles.md](puzzles.md#stoneship-the-pump-and-the-lighthouse)) |
| Lighthouse chest: key | 2138 | 207 | var 7, var 11 (computed), var 8 | direct ([puzzles.md](puzzles.md#stoneship-the-pump-and-the-lighthouse)) |
| Dropping the key down the stairs | 2126 | 118 | var 8 | direct: a conditional set on leaving ([puzzles.md](puzzles.md#stoneship-the-pump-and-the-lighthouse)) |
| Trapdoor lock | 2143 | 119 | var 5, var 8, var 12 (computed) | direct ([puzzles.md](puzzles.md#stoneship-the-pump-and-the-lighthouse)) |
| Generator and battery | 2161, 2160 | 108, 109, 110, 202, 204 | var 14 (power 0–2), var 31, var 32; engine: battery charge and timer | redesign: charge depends on how long the handle is held and runs out in real time; on the disc the handle is a button that charges fully, and the power stays on until a wrong compass button ([puzzles.md](puzzles.md#stoneship-the-generator-and-the-compass-rose)) |
| Telescope | 2218 | 105, 106, 107, 208 | var 14 (read), engine: angle | media (no state): a pan by dragging; not on the disc, the card shows its still |
| Compass rose | 2111 | 116, 205 | var 16, var 14 | direct: 32 buttons, each sets state by its argument; needs the power ([puzzles.md](puzzles.md#stoneship-the-generator-and-the-compass-rose)) |
| Tunnel lights and alarm | 2241, 2254, 2255, 2274, 2292, 2294 (start), 2020, 2210, 2234, 2272 (stop), 43 more | 203, 205, 206 | var 14, var 30, var 33 | media (no state): a timed flash and alarm while the power has failed; not on the disc, the tunnels are shown dark |
| Side doors in the tunnels | 2247, 2251, 2285, 2289 | 120 | var 15, var 33 (computed) | direct: a movie and a set ([puzzles.md](puzzles.md#stoneship-the-generator-and-the-compass-rose)) |
| Brothers' room doors | 2255, 2294 | 101 | var 18, var 19 (computed) | direct |
| Brothers' chests of drawers | 2004, 2197 | 103, 104, 111, 125, 209 | var 21, var 34, var 35 (computed), var 102 | direct: drawer buttons that set var 21 |
| Achenar's hologram | 2013 | 112, 113, 114, 115, 200, 201 | var 29; engine: frame | media (no state): a slider scrubs a movie; the button that turns it on and off plays the movie, and the slider has no button |
| Cloud orbs | 2205, 2207 | 121, 122, 210 | none | direct: a button plays the movie |
| Myst book on the cabin table | 2080 | 102 | var 20 | direct: a toggle and a movie |
| Linking book to Myst | 2056 | none (opcode 40) | – | direct |

### Redesigns

- **Stoneship generator and battery**: the handle is one button, shown while the power is off or failed, that charges the battery fully and turns the power on; nothing times it, so it ends only by a game event: a wrong compass rose button makes it fail, and shutting the side doors at the pump then turns it off; the battery's light follows the power and its gauge is not drawn ([puzzles.md](puzzles.md#stoneship-the-generator-and-the-compass-rose)).

Three continuous interactions change no game state and are not on the disc, whose cards
show their stills instead: the telescope (a drag pan, the lighthouse lit when var 14 is
1), the tunnel alarm (a timed flash and alarm while the power has failed, var 14 = 2)
and the slider of Achenar's hologram (it scrubs a movie; the hologram's button plays it
rising and sinking, [lowering.md › One-shot clips](lowering.md#one-shot-clips)).

### Not understood

- 113 and 109 do nothing in ScummVM, and 300 on card 2218 is a no-op there too (*guess*: no effect in the original).
- 203 and 205 take the same arguments; on 19 of the 43 cards of 205 the image count is 0, so only the sound is kept. Why some tunnel cards carry two images and others none is not known.
- Var 32 (battery meter) reads as 0 in ScummVM; the gauge is resized by 202 and 204 instead, so its image switch is only a frame for them (*guess*).
- Var 28 (telescope) reads as 0; the telescope's image switch is drawn by 106, not by the variable (*guess*).
- The exact battery timing (charge per second held, the cap, the drain step) is ScummVM's; not checked against the original.

### State for the variable catalogue

Engine-held state:

- pump state: one value, read as vars 0–2 (at most one set), and by vars 3, 4, 13, and 119.
- power state: 108, 110, 116, battery timer; 0 off, 1 on, 2 failed; read as var 14, and by vars 13, 30, 31, 33. On the disc, stored as var 14, set on by the handle's button and failed by a wrong compass button.
- battery charge and run-down timer: 108, 110, 116, 202, 204; up to about ten minutes; read as var 31. Not kept on the disc, where the battery is always full and var 31 follows the power.
- chest water: toggling var 10 clears it; read by 117 and vars 3, 4.
- trapdoor key position: var 8 (0–2), also read as vars 11 and 12.
- hologram frame: 112, 114, 200.
- telescope angle and blink: 106, 208; the angle wraps round the panorama.
- tunnel alarm loop running: 203, 206.
- drawer open: var 21 (0 none, 1–6 a drawer), written by 104, 125 and scripts.

Variable meanings (ScummVM, *likely*): 0, 1, 2 pump buttons (lighthouse, tunnels to the brothers' rooms, ship cabin tunnel drained); 3 chest floating (computed); 4 lighthouse state (computed: flooded, drained, chest floating); 5 trapdoor state; 6 chest valve; 7 chest open; 8 key position; 10 chest water (toggle clears); 11 key in the chest (computed); 12 trapdoor can be unlocked (computed); 13 tunnels to the brothers' rooms, close-up (computed from power and pump); 14 power state (0–2); 15 tunnel side door open — setting it to 0 while the power has failed also resets the power to off, a hidden effect of opcode 1; 16 ship chamber light; 17 Sirrus's drawer with the bottles open; 18 brother's room door open; 19 that door's picture (computed from 18 and 16); 20 Myst book on the cabin table; 21 which drawer is open; 28 telescope (always 0); 29 hologram on; 30 light in the tunnel to the compass rose (computed); 31 battery indicator lit (computed); 32 battery meter (always 0); 33 side door state in the tunnel to the compass rose (computed); 34 Achenar's drawer with the torn note closed; 35 Sirrus's bottom drawer and the red page (computed); 36 ship chamber door (computed from var 105 and var 16); 102, 103 red and blue page of this age still present; 105 a temporary variable that the engine keeps for every age (*likely*, used here on card 2226 only).

## D'ni (`dunny`)

D'ni is the last age: one room where Atrus sits writing. Its four handlers run the
ending. Everything that decides the ending is engine state shared between ages: the
page the player holds and the ending state, which var 106 exposes. The archive only
reads variables (0, 1, 2 and 106, all read-only in the variable index), and they are all
computed from that state. One handler starts Atrus's scene on card 5014, one is the
player handing him the white page, and two do nothing.

| Handler | Called from | Arguments | What it does | Reads | Writes | Class |
|---:|---|---|---|---|---|---|
| 100 | `EXIT` of card 5014 (second entry) | none | Nothing (*likely*) | — | — | none |
| 101 | hotspot 1 of card 5014 (Atrus's hand) | none | Hands Atrus the white page: only if he is asking for it and his movie has reached the point where he holds out his hand. Then the ending becomes "Atrus is away", the player holds no page, the cursor is plain, and the rest of the movie, Atrus leaving, plays; a timer starts (*likely*) | var 106 (ending); engine: held page, Atrus movie time | var 106 (ending: Atrus is away); engine: held page (none), Atrus away time | set (under a condition on the movie's time, see the puzzle table) |
| 200 | `INIT` of card 5014 (second entry) | none | Starts Atrus's scene, which runs while the card is shown. If the ending is not yet decided: if the player holds the white page, Atrus asks for it and the ending becomes "Atrus asks for the page"; otherwise he finds the player came without it, the ending becomes "came without the page" (the bad ending) and he goes back to writing. While Atrus is away, about a minute after 101 he comes back and the ending becomes "good ending" (the good ending), with every page put in both brothers' books. In the other states his writing movie loops (*likely*) | var 106 (ending); engine: held page, Atrus away time | var 106 (ending); engine: red and blue pages in book (all) | set (state changes at the end of movies and after a timed wait) |
| 300 | `EXIT` of card 5014 (first entry) | none | Nothing (*likely*) | — | — | none |

The cards follow the ending through switches (*observed*): cards 5002, 5024, 5033 and
5036 show Atrus elsewhere in the room (var 0, Atrus gone); cards 5010 and 5014 pick their
image by var 106; hotspot 0 of card 5014 and hotspot 0 of card 5017 switch on var 1, the
Myst book on the desk, which links back to Myst Island (opcode 40, age 2) only in the
good ending. Card 5038, where linking in arrives, plays one of two sounds by var 2.

### Puzzles and continuous interactions

| Puzzle | Cards | Handlers | State | Translation |
|---|---|---|---|---|
| The ending: Atrus and the white page | 5014, 5010, 5013, 5017, and 5002, 5024, 5033, 5036 for where Atrus is | 200, 101 | var 106 (ending); engine: held page, red and blue pages in book, Atrus away time | redesign: the state changes are tied to points in Atrus's movies and to a wait of about a minute, not to clicks; on DVD they become movie cells that end in `Set` commands, and the give-page button may only be offered once he asks. Until then, entering the room decides the ending and the hand is a button that gives the page, then stands for the wait ([puzzles.md](puzzles.md#dni-the-ending-with-atrus)) |
| The Myst book on the desk (link home) | 5014, 5013, 5017 | — (opcode 40) | var 1 (from the ending) | direct: a link offered only when var 1 says the book is linkable ([puzzles.md](puzzles.md#dni-the-ending-with-atrus)) |

### Redesigns

- **D'ni ending**: play Atrus's scene as a chain of movies chosen by the held
  page and the ending state: asking for the page (with a give-page button during its
  loop), leaving, coming back after the wait, or the bad ending's writing loop; set the
  ending and the books' pages at the end of each movie
  ([puzzles.md](puzzles.md#dni-the-ending-with-atrus): stills for now, the hand a
  button that gives the page and then stands for the wait).

### Not understood

- The values of the ending state (var 106) are *likely* 0 not decided, 1 Atrus asks for
  the page, 2 Atrus is away, 3 came without the page, 4 good ending: card 5014's five
  images show, in that order, Atrus reading, looking up, the empty desk and writing
  (twice), and var 1 (the Myst book) and var 0 (Atrus gone) agree.
- Reading var 2 has a side effect in ScummVM: the first read after entering the age
  clears an engine flag "not seen Atrus yet", and later reads give another value. Only
  the sound of card 5038 reads it.
- Opcode 26, the first `INIT` entry of cards 5010 and 5014, is not one of this age's
  handlers: it stops the sound (`StopSound`, [formats/scripts.md](formats/scripts.md#opcodes)).

### State for the variable catalogue

- engine: **ending** (var 106 in every age): undecided, Atrus asks for the page, Atrus
  is away, came without the page, good ending (five values, in that order). Written by D'ni 101 and 200; read
  in Myst Island (221, the library and fireplace pages) and the credits (var 1).
- engine: **held page** (shared by every age): none, the white page, or one of the red
  and blue pages. Cleared by D'ni 101 and credits 200.
- engine: **red and blue pages in book**: a bitmask each; all bits set by D'ni 200 in the
  good ending.
- engine: **Atrus away time**, **not seen Atrus yet**: timing and once-only flags of the
  D'ni scene.
- 0: Atrus is gone from the desk (ending is "Atrus is away").
- 1: the Myst book on the desk: 0 not usable, 1 bad ending, 2 linkable (good ending).
- 2: which music plays on card 5038 (computed once on arrival).

## Intro (`intro`)

The intro has four handlers: one plays the opening movies, one plays the linking panel
of the Myst book on the title card, one links the player to the age, and one does
nothing. The archive's only variable, 0, is the engine's current age.

| Handler | Called from | Arguments | What it does | Reads | Writes | Class |
|---:|---|---|---|---|---|---|
| 100 | hotspot 0 of card 5 (the linking panel) | none | Links to the current age: its archive and start card, with the intro's link sound and the age's arrival sound. In a new game the age is Myst Island at the dock, card 4134 (*likely*) | engine: current age (var 0) | — | none (changes archive and card) |
| 200 | `INIT` of card 1 (second entry) | none | Plays the publisher's logo, the developer's logo and the intro movie full screen, one after another, then goes to card 2 (*likely*) | — | — | media |
| 201 | `INIT` of card 3, target hotspot 1 (the movie hotspot of the book's panel) | none | Waits five seconds (a click cuts it short), then plays the panel movie of the target hotspot and draws the panel's last image; when the movie ends it goes to card 5 (*likely*) | — | — | media |
| 300 | `EXIT` of card 1 (first entry) | none | Nothing (*likely*) | — | — | none |

Cards 1 and 3 also have a hotspot covering the whole screen that goes to card 5, so a
click skips the movies (*observed*). Card 5 picks one of eight images by var 0, one for
each age it can link to.

### Puzzles and continuous interactions

| Puzzle | Cards | Handlers | State | Translation |
|---|---|---|---|---|
| The opening linking book | 2, 3, 5 | 201, 100 | engine: current age (var 0) | direct: card 2's book goes to card 3, the panel movie plays, and the panel on card 5 links to the age; for a new game the age is fixed |

No redesign is needed.

### Not understood

- Nothing about the handlers. Where the intro is used other than at the start of a game
  (var 0 can name any age, and the two trapped endings show as Myst Island) is not
  settled.

### State for the variable catalogue

- engine: **current age** (var 0 in the intro): the index into the engine's table of
  ages and start cards (see the Myst Island notes), with the two trapped endings read as
  Myst Island.

## Credits (`credits`)

The credits are one card, 10000, with two handlers: one runs the slides and one quits.

| Handler | Called from | Arguments | What it does | Reads | Writes | Class |
|---:|---|---|---|---|---|---|
| 100 | hotspot 0 of card 10000 (the whole screen) | none | Quits the game (*likely*) | — | — | none |
| 200 | `INIT` of card 10000 | none | Clears the held page and sets the plain cursor, then shows the card's seven images one after another, seven seconds each, by var 0, and quits after the last (*likely*) | — | var 0 (image, 0 to 6, timed); engine: held page (none) | set (clears the held page; the slides themselves are media) |

The card's sound is chosen by var 1, the good or the bad ending's music (*observed* that
it switches on var 1; *likely* for the meaning).

### Puzzles and continuous interactions

| Puzzle | Cards | Handlers | State | Translation |
|---|---|---|---|---|
| Credits slides | 10000 | 200, 100 | var 0 (slide); var 1 (from the ending) | direct: a timed slide show, ended by any click or after the last slide; on DVD a movie or stills with timeouts |

No redesign is needed.

### Not understood

- Nothing.

### State for the variable catalogue

- 0: the credit slide shown, 0 to 6, advanced by time.
- 1: the ending's music: 1 except in the good ending.

## Summary: the puzzles that need a redesign

Seventeen puzzles and continuous interactions change game state in a way buttons that
set variables cannot carry as they are. Each keeps its logic and its answer on the disc;
the redesigns above say what changes.

| Age | Redesign |
|---|---|
| Myst Island | tower rotation; combination book; clock tower gears; cabin boiler and tree; imager erase; generator and circuit breakers; rocket sliders; observatory |
| Channelwood | water routing |
| Mechanical | elevator rotation; fortress rotation; elevator escape |
| Selenitic | sound receiver; sound lock; maze runner |
| Stoneship | generator and battery |
| D'ni | the ending |

Everything else in the puzzle tables translates directly, given the engine-held state
as variables and, where a handler checks an answer the archives do not hold, that answer
in code. The fortress simulator, the Stoneship telescope, tunnel alarm and hologram, and
the many movies and sounds of `media` handlers change no state; [lowering.md ›
Clips](lowering.md#clips) says which are played.
