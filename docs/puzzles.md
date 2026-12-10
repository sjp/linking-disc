# Puzzles

What each puzzle does in the original game, and how the disc carries it to a DVD
remote. Each puzzle gets a section in the shape of the [template](#template) below:
the original behaviour in our own words, the state it keeps, how the disc plays it
(directly, or redesigned for the remote) and the tests that show it.

The original behaviour comes from [handlers.md](handlers.md), which says where it was
learned; confidence marks are as there: *observed* holds for every call on the disc,
*likely* means ScummVM's behaviour agrees with the data, *guess* is not confirmed.
Puzzles keep their logic and their answer; a redesign may take shortcuts, such as
jumping straight between the positions that matter. An answer that the engine holds
rather than the archives is written down here, as a plain fact, where the disc needs it.

## Template

```markdown
## <Age>: <puzzle>

**Original.** What the player sees and does, which cards, hotspots and handlers are
involved, and what the puzzle gates, with confidence marks. Answers the engine holds
rather than the archives, as plain facts.

**State.** The variables it reads and writes ([variables.md](variables.md)): number,
values, life, and which are kept by the engine rather than the saved game. For a
redesign, the values the disc keeps, if fewer.

**On the disc.** *Direct* (the same buttons and rules) or *redesign*: the buttons, what
each does in which states, and the stills; what the remote version leaves out of the
original's look, and why; and why nothing the original lets the player reach is lost
and nothing new becomes reachable. Where the lowering puts it
([lowering.md](lowering.md)).

**Tests.** The `ld-vm` tests: the synthetic stack shaped like it (CI) and the test on
the real data (ignored).
```

## Myst Island: the marker switches and the dock vault

**Original.** There are eight marker switches, one at each of the island's sites: the
cabin, the clock tower, the dock, the pool, the gears, the generator, the observatory
and the rocket. Each is a plain toggle of its own variable, on the cards that show it
(*observed*). The dock's switch (card 4143, hotspot 4) toggles its variable and then
calls handler 114 if the switch is now on or 113 if it is now off (*observed*). 113
opens the small vault under the switch only if the dock switch is off and the seven
others are on; 114 shuts it only if all eight are on (*likely*). The vault holds the
white page unless the player holds it already or the books have been destroyed, so it
opens either with the page or empty (*likely*). The page's hotspot (hotspot 2) takes
the page from the open vault, or puts it back (*observed*: opcode 3 on var 41). Leaving
the dock by any of its ways out runs handler 198 first: if the vault is open, it turns
the dock switch back on and shuts the vault, so the vault is never found open on coming
back (*likely*). The puzzle gates the white page, which the D'ni ending needs. The
switches also matter to the [tower rotation](#myst-island-the-tower-rotation), which
recognises only the positions whose
switch is on.

The clock tower's switch (card 4018) is across the clock tower's bridge, so the vault
cannot be opened before the clock tower's puzzle is solved (*observed*: the lowering
reaches card 4018 only through the bridge).

**State.**

| Variable | Values | Life | Kept by |
|---|---|---|---|
| 2–9, the switches (cabin, clock tower, dock, pool, gears, generator, observatory, rocket) | 0 off, 1 on | game | saved game |
| 41, the vault | 0 shut, 1 open and empty, 2 open with the page | the dock's own: shut on entering the dock | engine |
| 1000, the held page | 0 none, 13 the white page, others the red and blue pages | progress | engine |
| 106, the ending | the books destroyed is one of its values | progress | engine |

**On the disc.** *Direct.* Each switch is a button that toggles its variable and shows
the card again, with a still for each position. On the dock, the switch gives one
button per case of 113 and 114: it toggles var 4, and also opens the vault (var 41 to
2, or to 1 while the page is held or the books are gone) when it is turned off with the
seven others on, or shuts it (var 41 to 0) when it is turned on with all eight on. The
page's button is shown while the vault is open: taking the page sets var 41 to 1 and
the held page to 13, putting it back the reverse. The dock's ways out set var 4 to 1
and var 41 to 0 when the vault is open. See [lowering.md › Actions](lowering.md#actions).

Handler 198 stays among the handlers that change no state for the stateless lowering
([navigation.md](navigation.md#handlers-that-change-no-state)), which keeps every variable at 0: there
the vault is always shut and 198 does nothing.

**Tests.** `ld-vm/tests/vault.rs` builds a stack shaped like Myst Island's (the seven
other switches on cards of their own, the dock with its switch, the page and two ways
out through 198), lowers it with state, compiles it and plays it by key presses: the
vault opens when the dock switch is turned off with the seven others on, its page can
be taken and put back, the dock switch turned on again shuts it; with any one of the
seven off it stays shut, and in every state play reaches it is open only with the dock
switch off and the seven others on; and each way out shuts it and turns the dock switch
back on, with the page still held if it was taken. `ld-vm/tests/real_vault.rs`
(ignored) plays the same on Myst Island, finding the keys by walking to each switch
rather than writing them down; until the clock tower's puzzle is lowered, it copies the
clock tower's switch onto card 4003, the shore in front of the clock tower, before
lowering.

## Myst Island: the tower rotation

**Original.** Card 4378 is the map of the island in the library. Its `INIT` handler
(202) runs a loop while the card is shown: it draws a building for each marker switch
that is on and the library, blinks the tower, and draws a line from the tower along its
angle (*likely*). The tower is a control (hotspot 0): holding the mouse on it (handler
106) turns the tower clockwise, a step every tenth of a second, the steps growing while
it is held; dragging (107) does nothing; letting go (108) stops it (*likely*). Four
angles are positions, each lined up with a site that has a marker switch, and each is a
position only while that switch is on: when the line comes within a few degrees of one,
it snaps onto it, turns red and slows down, and letting go there keeps the angle
(*likely*). Every other angle is no position. The angle is 0 at the start of a new game
and stays wherever the tower was left, whatever happens to the switches afterwards.

Inside the tower (cards 4431 to 4479, reached by the library's elevator behind the
bookcase), the position shows (*observed*: the image lists and switches on vars 13–16):
a light and the sound on the tower's cards (var 13), the key plaque on cards 4461 and
4479, whose hotspot on 4461 zooms into that position's key card (4447 to 4450; var 14),
the view from the window (card 4458; var 15) and the view from the top of the ladder
(card 4476; var 16). The plaques are the clues to the generator, the clock tower, the
ship and the cabin's safe, so the rotation gates those four clues. The engine computes vars
13 to 16 from the angle (*likely*); which value shows which site was checked by eye
against the images:

| Position | Its switch | Angle | Var 14 (plaque) | Var 15 (window) | Var 16 (ladder top) |
|---|---|---:|---:|---|---:|
| the rocket | 9 | 271° | 1 | 1 | 1 (sky) |
| the gears | 6 | 83° | 2 | 2, or 6 with the gears open (var 40) | 1 (sky) |
| the dock | 4 | 129° | 3 | 3, or 5 with the ship afloat (var 10) | 1 (sky) |
| the cabin | 2 | 152° | 4 | 4 | 2 (the tree) |
| no position | — | any other | 0 | 0 (the wall) | 0 (the wall) |

Var 13 is 1 at a position and 0 at none. The angles are held by the engine: 0° points
right on the map and they grow clockwise, so that each points from the tower at its
site.

**State.**

| Variable | Values | Life | Kept by |
|---|---|---|---|
| 1100, the tower | 0–359 degrees; on the disc 0 no position, 1–4 the positions in the order of var 14 | game | saved game |
| 13–16, at a position and the three views | as above, computed from 1100 (15 also from vars 40 and 10) | — | computed |
| 2, 4, 6, 9, the switches the positions need | 0 off, 1 on | game | saved game |

Whether the tower is turning and how fast are the engine's while the mouse is held,
and are not kept.

**On the disc.** *Redesign.* The tower on the map is one button, shown in the states
where it changes something. Each press turns the tower, as the game would, to the next
position after its own whose switch is on, by angle: the gears, the dock, the cabin,
the rocket; past the last, it comes to no position, and the next press starts again
from the first. With all four switches off it has nowhere to go from no position, and
the button is not shown. A position stays when its switch is turned off afterwards, as
the angle does in the game. Every position the game lets the tower stop at is reached,
with its switch on, and nothing else: the views inside the tower follow the disc's
value as they follow the angle, so each key card is reached only with the tower at its
position.

The map shows a still for each value: a red line, three pixels wide, from the tower to
the position's site, and none at no position. It draws the buildings of the four
switches the positions need, so that the map shows where the tower can stop; the game
draws the other four buildings as well, but each building drawn doubles the map's
looks, and all eight would give it 1,280, more menus than a titleset holds, for nothing
the tower depends on. The tower's blinking and the label's are animation, left for
later. The game might in principle let the tower stop on a position's exact angle with
its switch off, by letting go at the right moment while it turns slowly (*guess*); the
disc leaves that out, as it is not part of the puzzle's design.

The value and the views are in `ld-myst/src/tower.rs`; the button comes from the
control's handlers ([lowering.md › Actions](lowering.md#actions)), and the map's
buildings and line from handler 202 ([lowering.md › Looks](lowering.md#looks)).

**Tests.** `ld-vm/tests/tower.rs` builds a stack shaped like Myst Island's (the four
switches on cards of their own, the map with the tower and the four buildings, the key
plaque leading to a key card per position, the window and the ladder top, and a card
that opens the gears and floats the ship), lowers it with state, compiles it and plays
it by key presses: with every switch off the tower has no button; with all four on it
steps through the gears, the dock, the cabin, the rocket and no position, with a
different still for each, passing over positions whose switch is off; at each position
the plaque leads to that position's key card and the window and ladder-top views are
the position's, the gears and the ship changing the two views that depend on them; and
in every state play reaches, a key card is shown only with the tower at its position,
and the map's line follows the tower. `ld-vm/tests/real_tower.rs` (ignored) plays the
same on Myst Island: it turns the four switches on, turns the bookcase to reach the
tower, and steps the tower through the four positions, checking the plaque's key card,
the window and the ladder top at each, finding the keys by walking rather than writing
them down.

## Myst Island: the combination book

**Original.** Card 4059 is a book on the library's shelf, open on a spread of two
numbered pages, each a grid of squares; together the pages are the clue to the
fireplace grid ([handlers.md](handlers.md#handler-103-on-card-4162)), which the book
alone does not name. The card's `INIT` handler (200) opens the book at its first spread
and tells the engine how many spreads it has (150) and the image of the first, the
others following it (*likely*); its `EXIT` handler (301) does nothing. The left and
right pages are controls (hotspots 0 and 1). Pressing the mouse on the right page
(handler 190) turns one spread forward and keeps turning, a spread every half second
while the button is held, five at a time once five have turned; on the left page (191)
the same backwards; letting go (180) stops it, and dragging (100) does nothing
(*likely*; 100 has no body in ScummVM's table). The page turns stop at the first and
the last spread (*likely*). Each spread is drawn over the card's
picture, at the place where the card's own picture shows the first (*observed*: the
first spread's image lines up with the picture at (157, 113)). Clicking anywhere else
(hotspot 2) closes the book, back to the shelf (card 4377).

**State.**

| Variable | Values | Life | Kept by |
|---|---|---|---|
| 1130, the book's page | 0–149, the spread shown | the card's own: the first spread on entering the card | engine |

Whether a page is turning, and how fast, are the engine's while the mouse is held, and
are not kept.

**On the disc.** *Redesign.* Each page of the book is cut across into three buttons:
on the right page, from the top, forward one spread, forward five, and to the last;
on the left page, back one, back five, and to the first. Five spreads stop at the
ends, as the held page does. A page's buttons are shown only while the book is not at
its end on that side: at the first spread the left page has none, at the last the
right page has none. Turning while held is a way to move faster, which the buttons by
five and to the ends give instead; the spreads are the game's, in the game's order, so
every spread is reached from the first and nothing else is. The spread shown is the
card's own value, so the book opens at its first spread each time the card is entered,
as the `INIT` handler opens it.

The card shows a still for each spread: the spread's image drawn over the card's
picture where the game draws it. The page-turn sounds are left for later.

The buttons are in `ld-myst/src/book.rs`, given as the two controls' buttons
([lowering.md › Actions](lowering.md#actions)), and the spreads drawn from handler
200's arguments ([lowering.md › Looks](lowering.md#looks)).

**Tests.** `ld-vm/tests/book.rs` builds a stack shaped like Myst Island's (a shelf, and
the book with its two page controls, its way back to the shelf and its `INIT` and
`EXIT` handlers, opening 150 spreads), lowers it with state, compiles it and plays it
by key presses: the buttons turn by one, by five (stopping at the ends) and to the first
or the last, and are not shown at the end they would turn past; every spread is
reached from the first, one at a time and in every state play reaches, and each shows
its own spread's image; and the book opens at the first spread again after leaving
it. `ld-vm/tests/real_book.rs` (ignored) plays the same on Myst Island: it walks to the
book, reaches every spread from the first by keys alone, each with its own image, and
finds the book at the first spread again after closing it and coming back.

## Myst Island: the clock tower

**Original.** The clock tower stands in the water off the shore (card 4003), which
shows its clock face; seven other cards show the face from further away or from the
bridge (4010, 4014, 4172, 4176, 4193, 4197, 4206; var 43). Card 4006 is the control
panel on the shore: two wheels and a button. The wheels are controls (hotspots 1 and
2): holding the mouse on the minute wheel (handler 186) moves the minute hand five
minutes and then five more every second while it is held, the hour wheel (189) the
hour hand an hour at a time; dragging (187) does nothing and letting go (188) stops it
(*likely*). The hands go round: the engine keeps the hour (0 for twelve o'clock, to 11)
and the minute in five-minute steps (0 to 11), kept for the game (*likely*); the panel
shows the wheels' picture (var 37, each modulo 3) and the face the time (var 43, hour
× 12 + step) (*observed*: the face's image list has 144 entries). The
button (hotspot 0, handler 116) raises the bridge to the tower (var 12) when the clock
shows forty minutes past two and the bridge is down, and lowers it when the clock shows
any other time and it is up (*likely*; the time is the engine's, and the face at
value 32 was checked by eye to show 2:40). The bridge gates the tower: its cards
(4009–4018), the clock tower's marker switch (card 4018) and the gears (4111, 4113).

Inside, card 4113 has three gears one above the other, each showing one of three
positions, a weight on a chain that drives them, two gear levers and a reset lever,
all controls. Pulling the left lever (handlers 126, 144, 127 for mouse down, drag and
up) turns the top and the middle gears one position each and lets the weight down one
step; the right lever (126, 145, 127) does the same for the middle and the bottom
gears. While a lever stays pulled, once the first turn is done, the middle gear turns
one more position on its own and the weight goes down one more step, once per pull
(*likely*: 126 clears the flag that allows it once). Each turn needs the weight: it
goes down nine steps in all, and with it on the floor the levers turn nothing
(*likely*). When a lever is let go (127), the gears are checked: at positions held in
the engine (top to bottom: two steps, two steps and one step on from where they start
wound up) the weight drops to the floor and the gears open (var 40), opening the way
to the stairs inside them (card 4292 to 4286, and on to the link to Mechanical). The
reset lever (138, 139, 140), pulled fully with the weight off the top, winds the weight
up, turns the gears back to where they start and shuts the gears if they are open
(*likely*). The card's `INIT` handler (212) puts the gears and the weight where they
start, or, with the gears open, at the open positions with the weight on the floor;
its `EXIT` handler (302) does nothing (*likely*). The gears and the weight are drawn by
movies held at a frame (*likely*), so the card's own images show only whether the
gears are open.

**State.**

| Variable | Values | Life | Kept by |
|---|---|---|---|
| 1111, 1112, the clock's hour and minute | 12 each | game | engine |
| 37, 43, the wheels' picture and the time | computed from 1111 and 1112 | — | computed |
| 12, the bridge raised | 0 down, 1 up | game | saved game |
| 1113–1115, the gears, top to bottom | 3 each; on the disc 0 where they start, then one per step | the card's own: set by `INIT` 212 | engine |
| 1116, the weight | 0 at the top to 9 on the floor | the card's own | engine |
| 40, the gears open | 0 shut, 1 open | progress | saved game |

**On the disc.** The wheels, the button and the gears are a *redesign*. Each wheel is
one button that steps the hour or the minute once, going round from the last value to
the first, as holding the mouse on it does once a second. The button keeps the engine's
check: with the bridge down and the clock at forty minutes past two it raises the
bridge, with the bridge up and the clock at any other time it lowers it, and otherwise
it is not shown. The time is kept for the game, 144 values, and shown on the face's
cards as before.

The gears Each gear lever is cut across into two
buttons: the upper half pulls the lever and lets it go, turning its outer gear and the
middle gear one position each and the weight down one step; the lower half pulls it and
holds it, turning the middle gear once more and the weight one more step. The answer
cannot be reached without holding: over any pulls, the outer gears' steps fix the
middle gear's unless it turns on its own. The gears are checked after each button, as
the game checks them when the lever is let go, so passing through the answer while
held does not open them. A lever's buttons are shown while the gears are shut and the
weight has as many steps left as they take. The reset lever is one button, shown while
the weight is off the top or the gears are open. The gears and the weight are the
card's own, starting where the `INIT` handler puts them: while the gears are shut they
hold the positions and steps from the start; once the gears open, the disc keeps them
at 0, which with var 40 set stands for the open positions and the weight on the floor,
so the card always starts at 0 and no entry effect depends on var 40. The card shows
the same still for every position, as the gears are drawn by movies; the movies and
sounds are left for later.

The clock's time is part of the island's state that the reachability check explores
as a product (cards 4010 and 4014 show the time with the clock tower's marker switch),
and raising the bridge reaches the eighth marker switch and the gears. On the real disc
the whole-game check then stops at its bound of 10 million states, even with the bridge
raised from the start and the time fixed: the build warns, prunes nothing and keeps
every menu ([dvd-limits.md › Pruning](dvd-limits.md#pruning-the-menus-no-play-reaches)).

The wheels', the button's and the gears' buttons are in `ld-myst/src/clock.rs`, given
as the controls' buttons ([lowering.md › Actions](lowering.md#actions)).

**Tests.** `ld-vm/tests/clock.rs` builds a stack shaped like Myst Island's (the shore
showing the clock's face and the way onto the bridge while it is raised, the wheels'
card with its button and two wheels, the bridge, the gears' card with its two gear
levers, reset lever, gears' picture and `INIT` and `EXIT` handlers, and the door to the
stairs, open while var 40 is), lowers it with state, compiles it and plays it by key
presses: the wheels step the hour and the minute, going round, and the face shows the
time; in every state play reaches, the bridge rises only from the engine's time and the
tower's cards are reached only with it up, a lever opens the gears exactly when it
turns them to the engine's positions, and the stairs are reached only with the gears
open; the button lowers the bridge at any other time; holding a lever through the
answer does not open the gears; the weight stops the levers once it is down; the reset
lever winds the weight up, turns the gears back and shuts them; and the card starts
again at 0 each time it is entered. `ld-vm/tests/real_clock.rs` (ignored) plays the
same on Myst Island: it sets the clock and raises the bridge, lowers and raises it
again, walks across the bridge to the clock tower's marker switch and the gears, opens
the gears by two held pulls of the left lever and a pull of the right, walks to the
stairs, and shuts them again with the reset lever; and it checks every press of a lever
in every state reachable on the gears' card (66 positions of the gears and the weight
while shut).
