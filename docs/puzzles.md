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
rather than writing them down, and raising the clock tower's bridge with the clock's
wheels and button to reach the clock tower's switch.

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
fireplace grid ([the fireplace](#myst-island-the-fireplace)), which the book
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

With a still for each spread the card has 150 looks, more than one titleset of a disc
built with dvdauthor holds, so it is split, unseen, into two copies of the card, the
first 75 spreads and the last 75 ([dvd-limits.md › Scenes split into
copies](dvd-limits.md#scenes-split-into-copies)). A turn across the middle, or to the
first or the last spread, goes to the other copy. Because the book always opens at its
first spread, the way in from the shelf always goes to the first copy.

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

## Myst Island: the library journals

**Original.** Four journals lie on the library's shelves, each a card of its own (4047,
4060, 4068, 4080) showing a whole picture of the open journal, its pages written from
edge to edge; they hold clues to the island's puzzles and to the ages. Each card's
`INIT` handler is the combination book's (200): it opens the journal at its first
page and tells the engine how many pages it has (12, 8, 13 and 14) and the image of the
first, the others following it, with two page-turn sounds; the first page is the
card's own picture (*observed*: the images are the same). Its `EXIT` handler (301) does
nothing. Clicking the left page (hotspot 0, handler 101) turns one page back unless the
journal is at its first, and the right page (hotspot 1, handler 102) one page forward
unless it is at its last, each drawing the new page over the whole card and playing one
of the two sounds. Clicking anywhere else (hotspot 2) closes the journal, back to the
shelf.

**State.**

| Variable | Values | Life | Kept by |
|---|---|---|---|
| 1130, the book's page | 0 to the journal's pages − 1, the page shown | the card's own: the first page on entering the card | engine |

The combination book and the journals share the engine's page, as one book is open at
a time; its 150 values are the combination book's.

**On the disc.** *Direct*, with the combination book's buttons: each page is cut
across into three buttons, on the right page, from the top, forward one page, forward
five, and to the last; on the left page, back one, back five, and to the first. Five
pages stop at the journal's own last page and at the first. A page's buttons are shown
only while the journal is not at its end on that side, as the clicks do nothing there.
The buttons by one are the game's clicks; those by five and to the ends are shortcuts
over the same pages, in the same order, so every page is reached from the first and
nothing else is. The page is the card's own value, so a journal opens at its first page
each time its card is entered, as the `INIT` handler opens it.

The card shows a still for each page: the page's image drawn over the card's picture,
the first being the picture itself. The page-turn sounds are left for later.

The buttons are in `ld-myst/src/book.rs`, given to a hotspot whose click script is one
handler call ([lowering.md › Actions](lowering.md#actions)), and the pages drawn from
handler 200's arguments as the combination book's spreads are
([lowering.md › Looks](lowering.md#looks)).

**Tests.** `ld-vm/tests/journals.rs` builds a stack shaped like Myst Island's (a shelf,
and two journals of 12 and 4 pages, each with its two page hotspots, its way back to
the shelf and its `INIT` and `EXIT` handlers), lowers it with state, compiles it and
plays it by key presses: the buttons turn by one, by five (stopping at the journal's
last page and the first) and to the first or the last, and are not shown at the end
they would turn past; every page of each journal is reached from the first, one at a
time and in every state play reaches, and each shows its own image; and a journal opens
at its first page after leaving it, also after reading the other.
`ld-vm/tests/real_journals.rs` (ignored) plays the same on Myst Island: it walks to
each journal, reaches every page from the first by keys alone, each with its own image,
and finds the journal at the first page again after closing it and coming back.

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
movies held at a picture (*likely*), so the card's own images show only whether the
gears are open. Each gear's movie (`cl1wg1` to `cl1wg3`, top to bottom) turns its gear
through its three positions, a turn every half second (six of its pictures at twelve a
second), and ends on its first position again; its first picture is the position the
gears start at wound up (*observed*: its pictures 0, 6 and 12 match the gears on the
card's pictures of the gears shut and open). The weight's movie (`cl1wlfch`) lowers it
from the top to the floor in the 36 pictures after its first; it shows no stops, and
the disc takes each of the nine steps as four pictures (*likely*; the engine holds the
steps). The gate's movie (`cl1wggat`) opens the gears: its first picture matches the
picture of the gears shut there, its last that of the gears open (*observed*).

**State.**

| Variable | Values | Life | Kept by |
|---|---|---|---|
| 1111, 1112, the clock's hour and minute | 12 each | game | engine |
| 37, 43, the wheels' picture and the time | computed from 1111 and 1112 | — | computed |
| 1196, 1197, the face as the hands' close-ups draw it | computed from 1111 and from 1112 (not the engine's) | — | computed |
| 12, the bridge raised | 0 down, 1 up | game | saved game |
| 1113–1115, the gears, top to bottom | 3 each; on the disc 0 where they start, then one per step | the card's own: set by `INIT` 212 | engine |
| 1116, the weight | 0 at the top to 9 on the floor | the card's own | engine |
| 40, the gears open | 0 shut, 1 open | progress | saved game |

**On the disc.** The wheels, the button and the gears are a *redesign*. Each wheel is
one button that steps the hour or the minute once, going round from the last value to
the first, as holding the mouse on it does once a second. The button keeps the engine's
check: with the bridge down and the clock at forty minutes past two it raises the
bridge, with the bridge up and the clock at any other time it lowers it, and otherwise
it is not shown. The time is kept for the game, 144 values.

The time is not drawn on the tower's face, as it is in the original. Drawn on the
eight cards that show the face, it gave each a look for each of the 144 times (with the
bridge or the marker switch, up to 309 menus a card), more than a titleset of a disc
built with dvdauthor holds ([dvd-limits.md](dvd-limits.md#scenes-redesigned-under-98-menus)).
So those cards draw the face at twelve o'clock, whatever the time, and the time is
read on a close-up of each hand, as each control of a combination panel has its own.
Each close-up is a copy of the shore's card (4003, numbered 40030 for the hour and
40031 for the minute) with the bridge and the wheels' picture drawn at rest. A press
of a wheel on the panel steps its hand and shows the hand's close-up; there a button
over the face steps the hand again, and every way out (forward, the turns and the
wheels' picture) leads back to the panel; the way onto the bridge is left out. The
hour's close-up draws the face at the hour on the hour (1196, hour × 12), the
minute's at twelve o'clock and the minute (1197). The face's images draw both hands
together, so the hour's close-up shows the minute hand at twelve and the minute's the
hour hand at twelve, not one hand alone. Each close-up has twelve looks; the shore has
one for each bridge and wheels' picture. The answer, 2:40, and the button's check are
unchanged.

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
so the card always starts at 0 and no entry effect depends on var 40. While the gears
are shut, the card's still draws each gear and the weight as the game does, its movie
held at the picture of its position or step over the card's picture of the gears shut
(`gears.rs`), a still for each combination play reaches; once they are open it is the
card's picture of the gears open. Each of the levers' buttons plays the movies as the
game does, together in one clip over the card's picture of the gears shut, every gear
and the weight drawn where it stands: a pull turns the lever's gear and the middle one
and lets the weight down a step; held, the middle gear turns once more and the weight
goes down another step once those movies have played; when the gears open, the weight
then drops to the floor and the gate opens. The reset lever's button turns each gear on
to where it starts, winds the weight up and shuts the gate if it was open, together
(*likely*: which way the engine turns the gears back is not in the data). The movies
have no sound. As the clip differs in each state the buttons are shown in,
they become a copy for each, which do what the button did
([lowering.md › One-shot clips](lowering.md#one-shot-clips)).

The clock's time is part of the island's state that the reachability check explores
as a product (the shore draws the wheels' picture by it, and the hands' close-ups the
time), and raising the bridge reaches the eighth marker switch and the gears. On the real disc
the whole-game check, explored as a product, then stops at its bound of 10 million
states, even with the bridge raised from the start and the time fixed; the build takes
the state apart by components instead, which finishes and prunes
([dvd-limits.md › Pruning](dvd-limits.md#pruning-the-menus-no-play-reaches)).

The wheels', the button's and the gears' buttons are in `ld-myst/src/clock.rs`, given
as the controls' buttons ([lowering.md › Actions](lowering.md#actions)).

**Tests.** `ld-vm/tests/clock.rs` builds a stack shaped like Myst Island's (the shore
showing the clock's face and the way onto the bridge while it is raised, the wheels'
card with its button and two wheels, the bridge, the gears' card with its two gear
levers, reset lever, gears' picture and `INIT` and `EXIT` handlers, and the door to the
stairs, open while var 40 is), lowers it with state, compiles it and plays it by key
presses: the wheels step the hour and the minute, going round, each showing its hand's
close-up, where the face shows that hand alone (twelve looks each) and the button over
it steps the hand again, while the shore shows the face at twelve; in every state play reaches, the bridge rises only from the engine's time and the
tower's cards are reached only with it up, a lever opens the gears exactly when it
turns them to the engine's positions, and the stairs are reached only with the gears
open; the button lowers the bridge at any other time; holding a lever through the
answer does not open the gears; the weight stops the levers once it is down; the reset
lever winds the weight up, turns the gears back and shuts them; and the card starts
again at 0 each time it is entered. `ld-vm/tests/real_clock.rs` (ignored) plays the
same on Myst Island: it checks that the tower's eight views show the face at twelve
at every time and each hand's close-up only its own hand, at twelve places; it sets
the clock and raises the bridge, lowers and raises it
again, walks across the bridge to the clock tower's marker switch and the gears, opens
the gears by two held pulls of the left lever and a pull of the right, walks to the
stairs, and shuts them again with the reset lever; and it checks every press of a lever
in every state reachable on the gears' card (66 positions of the gears and the weight
while shut).

## Myst Island: the cabin safe

**Original.** The safe stands in the cabin (card 4100, reached from the cabin's door,
4099). Its three dials (hotspots 3, 2 and 1, left to right) each call handler 121 with
the dial's variable word (67, 68, 69), which turns that dial one digit on, going round
from 9 to 0, with a click (*observed*); the card draws each dial's digit with an image
switch on its variable (hotspots 8, 7, 6) (*observed*). The engine keeps the three
digits as one number from 0 to 999, the left dial its hundreds, and computes vars 67 to
69 from it (*likely*). The handle (hotspot 0) is a control dragged down with the mouse
(handlers 122, 123, 124): pulled all the way with the dials at the combination the
engine holds, 7, 2, 4 left to right, the safe opens onto the matchbox (card 4103);
pulled at any other, the handle springs back and nothing opens (*likely*). An image
switch on var 308 draws the handle down while the matchbox card goes back to the safe.
Leaving by the back of the card (hotspot 5) goes to the cabin's door. The clue to the
combination is the key plaque the tower rotation shows for the cabin
([the tower rotation](#myst-island-the-tower-rotation)). The safe gates the matches,
and with them the boiler's pilot, the tree and the way to Channelwood
([the cabin boiler and the tree](#myst-island-the-cabin-boiler-and-the-tree)).

**State.**

| Variable | Values | Life | Kept by |
|---|---|---|---|
| 67, 68, 69, the dials, left to right | 0 to 9 each | the safe's card and its close-ups: 0 each time play comes to them from another card | engine |
| 308, the handle drawn down | 0, 1 | the card's own | engine |

The game keeps the combination as one number for the whole game; the disc keeps the
three digits, as the dials show them, and only on the safe's cards, as decided for
dials that sit on one card: they start at 0 each time the safe is entered, and the
player sets them again on each visit.

**On the disc.** *Redesign.* Each dial is a button that turns it one digit on, going
round, as a click does; the handle is a button that, with the dials at the
combination, opens the safe onto the matches, and at any other shows the safe's card
again, as the handle springs back. The check is the engine's.

Drawn together, the three dials would give the safe's card a still for each of the
1,000 combinations. Instead, as decided for combination panels, the safe's card shows
the dials at rest (at 0), and each dial has a close-up: a copy of the safe's card, with
the same buttons, that draws only that dial, the others at rest, with a still for each
of its ten digits. Pressing a dial, on the safe's card or on any close-up, turns it and
shows its close-up; the handle and the way back work from every one of them. The four
cards keep the dials between them, so moving from one close-up to another keeps what
has been set, and leaving for any other card sets them back to 0. The safe's card and
its close-ups come to 77 menus on the real disc rather than about 2,000. The click and
the handle's frames and sounds are left for later.

The digits are the original's, set one press at a time, and the handle opens the safe
at the same combination and at no other, so the matches are reached exactly as in the
game. The close-ups are new cards for the disc, numbered 41001 to 41003 after the
safe's card and the dial's place; play reaches them only from the safe.

The close-ups are made in `ld-myst/src/safe.rs` as copies of the safe's card before the
lowering, whose dial hotspots also show their close-up; the dials are lowered as the
handler's cases (handler 121) and the handle as the control's buttons
([lowering.md › Actions](lowering.md#actions)).

**Tests.** `ld-vm/tests/safe.rs` builds a stack shaped like Myst Island's (the cabin's
door, the safe with its handle, dials and digits, and the matches) and plays it by key
presses: each dial turns a digit per press, going round, and shows its close-up, which
has a still per digit of its dial; the handle goes back to the safe at a wrong
combination and opens onto the matches at the engine's, where a match is taken; the
dials are back at 0 once the safe is left; and in every state play reaches, every
combination is set on the safe's cards and the matches are reached from them only at
the engine's. `ld-vm/tests/real_safe.rs` (ignored) plays the same on Myst Island,
exploring every state play reaches on the safe's cards; `real_tree.rs` opens the safe
on its way to the pilot, the tree and Channelwood's book.

## Myst Island: the cabin boiler and the tree

**Original.** The matches are in the cabin's safe (card 4100), whose handle, pulled with
the dials at the combination held in the engine, opens onto the matchbox (card 4103)
([the cabin safe](#myst-island-the-cabin-safe)).
Opening the box's lid (hotspot 5) enables the match's hotspot (4), which takes a match
while none is held (var 70 to 0) (*observed*); moving the pointer off the side of the
box (hover area 2, handler 182 on leaving) strikes a held match, which burns for a
minute and then dies (var 70 to 1, then 2) (*likely*). On the boiler (card 4098),
moving the pointer off the pilot (hover area 2, handler 147 on leaving) with a lit
match lights the pilot (var 98) for the rest of the game, and the match goes out
(*likely*). Leaving the cabin by its door (card 4099, handler 169) drops a held match
and puts a lit one out (*likely*). Two valve wheels on the boiler (controls 3 and 4:
handlers 150, 148, 151 to shut and 146, 148, 149 to open) and two in the chamber under
the tree (card 4642, controls 1 and 2: 155, 152, 156 and 153, 152, 154) turn the same
gas valve, one step each time the step's sound ends while the wheel is held, from shut
to fully open in 25 steps (*likely*).

The tree is an elevator (var 72): at 0 its alcove is in the chamber under the island,
at 4 and 5 level with the island, and it rises to 12. While the pilot is lit the
valve's position is the boiler's pressure, and while it is out the pressure is nothing.
As time passes, the tree rises a position at a time while the pressure is above 12,
sinks while it is below, down to 0, and stays where it is at 12, moving faster the
further the pressure is from 12; it does not move while a valve wheel is held
(*likely*). The cards that show the tree (4571, 4586, 4601, 4615, 4630, 4632, 4642,
4650) draw it by its position, their `INIT` handler 216 naming its picture
(*observed*). The alcove is entered from the island (card 4601, hotspot 0) only at
position 4 and from the chamber (4642, hotspot 3) only at 0: `INIT` handler 217
enables those hotspots within its two arguments (*observed*). Inside (card 4630), the
way out (hotspot 2, by var 95) leads to the chamber at 0, onto the island at 4 and 5,
and nowhere at the others; from 6 up, the view out over the island (4632, by 217 again).
The pressure release inside (control 0: 128, 167, 168), held with the tree at the
island or above, takes the pressure off, so that the tree sinks to the island and no
lower; let go, the pressure is back (*likely*). The puzzle gates the chamber and its book
room (4647 to 4650), with the book to Channelwood: the tree is raised, the valve turned
down, and the alcove caught at the island as the tree sinks past it. The `INIT` and
`EXIT` handlers 216, 217, 218 and 304 to 306 keep the tree's pictures, the alcove's
hotspots and the boiler's fire and gauge movies up to date.

**State.**

| Variable | Values | Life | Kept by |
|---|---|---|---|
| 70, the match | 0 held, 1 lit, 2 none | the visit: none on coming to the island | engine |
| 98, the pilot light | 0 out, 1 lit | progress: kept by save codes, as it keeps the way to Channelwood open | saved game |
| 1118, the gas valve | 0 shut to 25 fully open | game | saved game |
| 72, the tree | 0 at the bottom to 12 | game | saved game |
| 95, 99, 305, 307, the way out of the tree, the valve's picture, the boiler lit and fully pressurised | computed from 72, and from 98 and 1118 | — | computed |

The match's minute, the time of the tree's last move and the release's floor are the
engine's while time passes, and are not kept.

**On the disc.** *Redesign.* The side of the box and the pilot are buttons: the box's
strikes a held match; the pilot's, while a match is lit, lights the pilot and puts the
match out. A lit match burns until it lights the pilot or the player leaves the cabin:
the minute is dropped. The box and the boiler are a few moves apart in the cabin, so a
player who goes straight there always has time; a count of moves instead would make
the match part of the state of every card in between, for nothing the puzzle depends
on. The match's hotspot is taken as enabled: the lid that enables it changes nothing
but the picture.

Each valve wheel is a button that turns the valve one step, as holding it does once a
step, shown while the valve can still turn that way. The tree's picture, on each card
that shows it, is a button that lets time pass for the tree: one position up while the
pilot is lit and the valve above 12, one down while the pilot is out or the valve below
12, and no button where the tree would not move (at its end, or in balance). Away from
the tree, time does not pass for it. The race of the original, turning the valve down
and reaching the tree before it sinks past the island, becomes: raise the tree to the
island, turn the valve down in the cabin and come back to the tree, which has waited.
The release is a button that, with the tree above the island, lets it sink one
position, stopping at the island; below the island, holding it only lets time pass,
which the tree's own button does. Between the island and the bottom with the pressure
in balance, no other button would lead anywhere, and the IR wants one in every state of
a scene: there the release shows the alcove again. Play cannot reach that state, in
the game or on the disc: the valves are outside the tree, and the tree leaves the
island or the bottom, where the alcove is entered, only out of balance.

The tree goes through every position one at a time in the game, and the disc stops at
each for a press, so play reaches each position, inside the alcove as well, and enters
the alcove at the same positions as the game, only through a lit pilot and the right
pressure. The cards show their stills as before, by the tree's position and the boiler's
state; the fire and gauge movies and the sounds are left for later. A save code keeps
the pilot light, the way to Channelwood: with it lit, the valve and the tree are free
play, so after loading a code the way down is open as it was, the valve shut and the
tree at the bottom.

The buttons are in `ld-myst/src/tree.rs`: the valve wheels and the release as the
controls' buttons, the box and the pilot as the hover areas' buttons, and the tree's
as the buttons handler 216 gives the picture it names
([lowering.md › Actions](lowering.md#actions)).

**Tests.** `ld-vm/tests/tree.rs` builds a stack shaped like Myst Island's (the cabin,
the boiler with its pilot, wheels and pictures, the door out, the opened safe, the
matchbox with its lid, the tree from the island, the alcove with its release, lookout
and way out, the chamber under the tree with its wheels, and the book room), lowers it
with state, compiles it and plays it by key presses: a match is taken, struck and
lights the pilot, and goes out when the player leaves the cabin; the valve turns a
step at a time; the tree rises and sinks with the pressure, and the alcove is entered at
the island and ridden down to the chamber and the book room, and back up with the
valve there; the release takes the tree down from the top to the island and no lower;
and in every state play reaches, the alcove is entered only at the island or the
bottom and with the pilot lit, the tree moves one position as the game moves it, and
every position is reached, inside the alcove too, the lookout from 6 up.
`ld-vm/tests/real_tree.rs` (ignored) plays the same on Myst Island, opening the safe
for the match and walking on from the book room to the book to Channelwood, and checks
every state play reaches around the cabin and the tree from the opened safe.

## Myst Island: the dock imager

**Original.** The imager stands in the dock's forechamber (card 4698); its control
panel is by the door (card 4709, reached from card 4705 by hotspot 1). The panel shows
a selection of two digits: hotspots 4 and 3 step the left digit up and down, 6 and 5
the right, each calling handler 109 with the digit's variable word (35 or 36) and 1 or
−1. A digit stops at 9 and at 0, and each press turns the imager off (*likely*). The
card draws the digits with image switches on vars 35 and 36 (hotspots 1 and 2), which
the engine computes from the selection as the digit less one, 9 for 0 (*likely*).
The imager holds four recordings, picked by the selection the engine holds: 40 the
mountain, 67 the water, 8 Atrus and 47 the marker switches; any other selection holds
nothing (*likely*). Var 51 is the recording selected, unless it has been erased (0
none, 1 to 4 in that order); the imager card's movie switch on it (hotspot 3) is what
its `INIT` handler 208 starts looping, for the water while it is on (*likely*). The
play button (hotspot 0 of 4698, handler 117) turns the mountain or the water on or off,
with its movie; for any other picture it plays that recording's movie, or static for
none, and changes nothing (*likely*). While on, the mountain or the water shows over
the imager, on its card and on the cards of the forechamber that face it (4670, 4676,
4682, 4688, 4694), by their image blocks on var 34; var 45 says the water is shown
(*likely*). The game starts with the water selected and on.

The panel's erase button (hotspot 0 of 4709) calls handler 199, which stops a running
sequence, and then 118. A first press starts a sequence of eleven ticks, the button
lit at each; a second press in the sequence's late part (from the seventh tick to the
tenth) erases the selected recording, if it holds one, and turns the imager off; a
press before that stops the sequence and erases nothing; and if the sequence runs to
its end, the game goes to card 4705, the forechamber facing the panel, with nothing
erased (*likely*). A digit pressed during the sequence stops it too, except at its
last tick (*likely*). An erased recording neither shows nor plays again for the rest of
the game. The imager gates nothing: its recordings are clues and a message
(*likely*).

**State.**

| Variable | Values | Life | Kept by |
|---|---|---|---|
| 1108, the selection | 0 to 99, 67 at the start | game | saved game |
| 1109, the imager on | 0, 1; 1 at the start | game | saved game |
| 1110, the recordings erased | a bit per recording, in the order of var 51 from bit 0 | game | saved game |
| 310, the erase sequence's step | 0 to 11; on the disc 0 or 1, the button lit | the panel's card: its `INIT` sets it to 0 | engine |
| 34, 35, 36, 45, 51 | computed from 1108 to 1110, as above | — | computed |

**On the disc.** *Redesign* of the erase only. The digit buttons and the play button do
what they do in the game: each digit button steps its digit, stopping at 9 and at 0,
and turns the imager off; the play button turns the mountain or the water on or off,
and for any other picture plays the recording's movie, Atrus's message among them,
and shows the imager again ([lowering.md › One-shot clips](lowering.md#one-shot-clips),
[Story clips](lowering.md#story-clips)). The panel draws its digits, a look per selection; the
imager and the forechamber's cards that face it show the mountain, the water or
neither.

The erase's timed second press becomes a fixed confirmation: a first press lights the
button, drawn with the lit image the button's own image list holds (the image the
game's sequence shows at each tick), and a second press erases the selected recording,
if it holds one not yet erased, turns the imager off and puts the light out. Any other
button of the panel puts the light out (a digit also steps, as in the game), and so
does leaving the panel, as the panel's `INIT` sets the step to 0 on the way back. The
sequence running out, which in the game leaves for card 4705, is dropped: the light
stays until another button is pressed. Erasing still takes two presses of the button
at the same selection with nothing between them, and erases what the game erases, the
same bits of 1110, so nothing the game does is lost and nothing new becomes possible;
only the moment of the second press no longer matters. The panel has 200 looks, a
selection lit or not, and 230 menus with its buttons; the imager has three. The ticks,
the sounds and the movies are left for later.

The buttons are in `ld-myst/src/imager.rs`: the digits, the play button and the erase
button as the cases of handlers 109, 117 and 118 (199 and the imager's `INIT` and
`EXIT` handlers change nothing), the computed variables as formulas over 1108 to 1110,
and the lit button as the erase button's image list drawn by var 310 in the panel's
card, which the lowering takes in place of the archive's
([lowering.md › Actions](lowering.md#actions)).

**Tests.** `ld-vm/tests/imager.rs` builds a stack shaped like Myst Island's (the stairs
that show the imager, the forechamber, the panel with its digits, digit buttons and
erase button, and the imager with its play button and movie switch), lowers it with
state, compiles it and plays it by key presses: the digits step and stop at their ends,
with a look per selection; the play button turns the water and the mountain on and off
and shows the imager again for Atrus, the marker switches and an empty selection; a
first press of the erase button lights it, a digit or leaving the panel puts the light
out, a second press erases the selected recording and turns the imager off, and an
erased recording no longer turns on; and in every state play reaches, every selection
is set, every picture played, and a recording erased only by the second press of the
erase button at its selection. `ld-vm/tests/real_imager.rs` (ignored) plays the same on
Myst Island and explores every state play reaches in the forechamber.

## Myst Island: the generator and the circuit breakers

**Original.** The generator room (card 4297, reached from card 4319) has ten buttons in
two columns of five (hotspots 0 to 4 the left column, top to bottom, 5 to 9 the right),
each an image switch drawn by its own variable (52 to 61) whose one branch plays a
click and calls handler 120. The engine finds the button by that variable and toggles
it: down, it adds the button's weight to the generator's voltage; up, it takes it off,
starting or stopping the generator's hum at the first and the last (*likely*). Each
button has its own weight, held in the engine. If after a press the voltage is past a
limit, also held in the engine, one of the two circuit breakers trips, chosen at
random, at every such press, up or down (*likely*). The card shows two dials: the
voltage, as two digits (vars 62, 63) and a needle (96), and the voltage that reaches
the rocket, the same but nothing past the limit or with a breaker tripped (64, 65, 97)
(*likely*). The card's `INIT` handler 210 moves the shown voltage towards the real one a
step at a time, redrawing the needles, and its `EXIT` handler 307 puts it there, so the
dials are right on the way back (*likely*). Var 49 (the generator running, for the
hum on cards 4297 and 4319) is the voltage not 0.

The breakers stand on the way from the generator room to the rocket, one near each
(cards 4417 and 4424). Each has a lever (hotspot 0, a control dragged down with the
mouse: handlers 141, 142, 143) and is drawn tripped or not by var 93 or 94 (hotspot 2).
Thrown all the way, a lever resets its breaker if it is the tripped one and the voltage
is back within the limit; otherwise it plays a failure sound and changes nothing
(*likely*). The rocket's power, var 44, is none while a breaker is tripped or there is
no voltage, the right power at one voltage held in the engine, and the wrong power at
any other (*likely*). The rocket's door (card 4537, hotspot 1, a switch on var 44) opens
only with the right power, enabling the way in (hotspot 0, to card 4528) (*observed*);
inside, the rocket's sliders, lever and piano need the right power too
([handlers.md](handlers.md), handlers 157 to 166). The puzzle gates the rocket and the
way to Selenitic. The clue is the key plaque the tower rotation shows for the generator
([the tower rotation](#myst-island-the-tower-rotation)).

**State.**

| Variable | Values | Life | Kept by |
|---|---|---|---|
| 1119, the buttons down | a bit per button, in the order of vars 52 to 61 from bit 0 | game | saved game |
| 1131, the voltage | 0 to 99, the sum of the weights of the buttons down | game | saved game |
| 1120, the tripped breaker | 0 none, 1 the one nearest the generator room (var 93), 2 the one nearest the rocket (94) | game | saved game |
| 1132, the rocket powered | 0, 1: the voltage right and no breaker tripped (not the engine's) | game, kept in save codes | — |
| 44, 49, 52 to 65, 93, 94, 96, 97 | computed from 1119, 1131 and 1120, as above | — | computed |

The shown voltage, which the engine moves towards the real one, is not kept: the disc
shows the voltage itself.

**On the disc.** *Redesign.* The buttons and their weights, the limit and the right
voltage are the engine's, held in `ld-myst/src/generator.rs` as plain facts. Each
button toggles as in the game, and the voltage is kept beside the buttons, as the
engine keeps it, so that the dials and the power read one number rather than the ten
buttons. The random breaker becomes a fixed choice: the breaker that trips is that of
the column of the button pressed, the left column's the breaker nearest the generator
room, the right column's the one nearest the rocket, at every press that leaves the
voltage past the limit, as in the game. Each lever is a button, shown only while it
can reset its breaker: with that breaker tripped and the voltage within the limit. The
failure sound of a lever thrown in vain is left for later.

Drawn together, the ten buttons and the dials would give the generator's card a still
for each combination of the buttons and the breaker (1,732), and a card that
pressed every button would read all ten with the voltage, more combinations than a
scene is tried in. Instead, as decided for combination panels, the generator's card
draws the buttons at rest (up) and the dials as they are, a look for each voltage, and
for each voltage within the limit with a breaker tripped (the rocket's dial at 0): 159
looks. Each button has a close-up, a copy of the card that draws only that button, the
others and the dials at rest, numbered 42970 to 42979 after the card and the button's
place from 0. A button's hotspot shows its close-up, on the card or on another
close-up; on its own close-up it presses the button, which goes down or up and stays
in view. The ways out of a close-up lead back to the generator's card, to read the
dials. The generator's card and its close-ups come to 236 menus on the real disc.

The voltage is what the game's buttons give, and the rocket has the right power at
exactly the combinations the game gives it, 19 of the 1,024, with no breaker tripped;
going past the limit trips a breaker as in the game, and only that breaker's lever,
within the limit, resets it. Each breaker can trip, from either column, so both levers
are needed in some play, as in the game where either may trip. The rocket's door opens
at the right power, and the rocket's cards (4528 to 4539) are reached; its sliders and
piano are their own puzzle ([the rocket](#myst-island-the-rocket)). Each button and
lever also keeps whether the rocket is powered (1132), which the rocket's lever reads
and save codes keep. The hum, the clicks and the needles moving are left for
later.

The buttons are in `ld-myst/src/generator.rs`: the buttons as the cases of handler 120
in the card's copies, which name the button in the handler's variable word (the
engine finds it by the hotspot's image switch), the levers as the control's buttons
named by their variable, the card's `INIT` and `EXIT` handlers as changing nothing, the
computed variables as formulas over 1119 (each button a bit), 1131 and 1120, and the
close-ups as copies of the card made before the lowering
([lowering.md › Actions](lowering.md#actions)).

**Tests.** `ld-vm/tests/generator.rs` builds a stack shaped like Myst Island's (the way
outside, the generator with its buttons, dials, needles and handlers, the two breakers
with their levers, the rocket's door on var 44 and the rocket), lowers it with state,
compiles it and plays it by key presses: a button's hotspot shows its close-up, where
it goes down and up and the voltage follows, and the way out goes back to the
generator's card, which has a look per voltage and breaker; past the limit the breaker
of the pressed button's column trips, at each press, and neither lever does anything
until the voltage is within the limit, when only the tripped breaker's resets it, at
each breaker; the rocket opens only at the right voltage; and in every state play
reaches, every combination of the buttons is set, with its voltage, and the rocket is
entered exactly at the combinations of the right voltage with no breaker tripped.
`ld-vm/tests/real_generator.rs` (ignored) plays the same on Myst Island, trips and
resets each breaker and opens the rocket; it explores every state play reaches in the
generator room, and checks the rocket's door with every combination and breaker.

## Myst Island: the rocket

**Original.** The rocket's door opens with the right power from the generator
([the generator](#myst-island-the-generator-and-the-circuit-breakers)). Inside, the
panel (card 4530) has five sliders (hotspots 0 to 4, controls dragged up and down: handlers
158, 159 and 160), a lever (hotspot 6, a control pulled down: handlers 163, 165 and
166) and, above them, the place where the linking book to Selenitic appears (hotspot 5,
a switch on var 105). Each slider moves along a track of 62 heights, of which the
engine makes 36 notes, and plays its note while it is dragged, if the rocket has the
right power; the engine keeps each slider's height for the whole game, and puts a
slider never moved at the bottom (`INIT` 219) (*likely*). Pulled all the way with the
right power, the lever plays the five notes in turn and compares each with a note held
in the engine; if all five match and the book is not out, the book appears and var 105
becomes 1. A click on the book then plays its fly-by (handler 164, var 105 to 2), and a
second click links to Selenitic (opcode 40). Entering the panel puts the book away
(`INIT` 220, var 105 to 0) and leaving it forgets the book (`EXIT` 308) (*likely*). The
piano (card 4532, reached from card 4529) has 36 keys (hotspots 0 to 35, controls:
handlers 161, 157 and 162), each playing its note with the right power and changing
nothing; it is where the player finds the notes the sliders' sounds are matched
against (*likely*). The puzzle gates the way to Selenitic.

**State.**

| Variable | Values | Life | Kept by |
|---|---|---|---|
| 1121 to 1125, the sliders, left to right | the note, 0 (top) to 35 (bottom); 35 at first | the panel's card and the close-ups of its sliders | saved game (the height) |
| 105, the book | 0 put away, 1 shown, 2 open | the panel's card | engine |
| 1133, the sliders at their notes | a bit per slider (not the engine's) | as the sliders | — |
| 1132, the rocket powered | 0, 1: the generator's voltage right with no breaker tripped (not the engine's) | game, kept in save codes | — |

The engine keeps the sliders for the whole game; as decided for dials kept on one
card, the disc keeps them only while play is on the panel, and sets them back to the
bottom each time play comes to it. Var 300 (the sliders' image switch) and 301 (the
keys') read as constants.

**On the disc.** *Redesign.* The engine's notes are held in `ld-myst/src/rocket.rs` as
plain facts. As decided for combination panels, the panel's card draws the sliders at
rest, at the bottom, and each slider has a close-up, a copy of the card that draws only
that slider, at its note: 36 looks each, the knob drawn at the first height, from the top,
that plays the note. A slider's hotspot, which covers its whole track on the disc, shows its
close-up on the card or on another close-up; on its own close-up the upper half of
the track steps the slider a note up and the lower half a note down, stopping at the
ends. The ways out of a close-up lead back to the panel's card. Close-ups are numbered
45300 to 45304 after the card and the slider's place from 0. Played together, the five
notes would make the panel's card read 36⁵ combinations with the lever, far more than
a card is tried in; so each step also keeps, in var 1133, which sliders are at the
engine's notes, and the lever reads that one number. On the card and on each close-up
the lever is a button while the book is put away: with the rocket powered and every
slider at its note it shows the book; otherwise it shows the card again, as the lever
springs back. The book's hotspot then opens the book and, open, links to Selenitic, as
in the game. While the book is out the lever is not shown (pulling it then changes
nothing); stepping to a close-up puts the book away, as entering the panel does. The
notes' sounds, the lever's frames and the book's movies are left for later; until
then the panel looks the same with the book out, and only its button shows it.

The power the lever reads is var 1132, which the generator's buttons and the breakers'
levers keep beside the voltage: 1 exactly when the voltage is right and no breaker is
tripped. It is a progress variable, so save codes keep it, as decided ("Saving the
rocket's power"), as the way to Selenitic: loading a code with it set puts the
generator's buttons on the first combination, counting the buttons as bits, that gives
the right voltage (1119, 1131), with no breaker tripped, by the checkpoints' restore
rules, which give back the game-long state a code stands for. The buttons may then
differ from how the player left them; the sliders are set again on the next visit to
the panel, as on any visit. The power adds one bit to Myst Island's code, which now
has 21 bits and 6 symbols.

The piano's keys are buttons that show the piano again, each to play its note once
sound comes; they change nothing. Its 36 keys and the card's two ways out are more than
the 36 buttons a menu holds, so the keyboard is in two halves (the keys left and right
of its middle, 18 each), each a copy of the piano's card numbered 45320 and 45321 with
only its own keys; the piano's card shows a button over each half, which shows its
close-up, and the ways out of a half lead back to the piano.

The panel and its close-ups are in `ld-myst/src/rocket.rs`: the sliders as the
control's buttons named by the slider's variable, which the disc's copies of the card
put in the sliders' image switch word, the lever and the keys as the controls'
buttons, handler 164 as opening the book, the `INIT` and `EXIT` handlers as changing
nothing, the knob drawn at each note from the slider's track, and the close-ups and
halves as copies of the cards made before the lowering ([lowering.md ›
Actions](lowering.md#actions)).

**Tests.** `ld-vm/tests/rocket.rs` builds a stack shaped like Myst Island's (the
generator's buttons, the rocket's door, the rocket, the panel with its five sliders,
book, lever and handlers, the piano with six keys, and the library, where codes
arrive; and a way into the rocket without power, which the island does not have), lowers
it with state, compiles it and plays it by key presses: a slider's hotspot shows its
close-up, where it steps up and down and stops at both ends, with a look per note; the
panel's card draws the sliders at rest, and leaving the panel sets them back; without
power the engine's notes show no book, with power a note off on any slider shows
none, and the engine's notes show the book, which a click opens; the piano's halves
each show their keys, which change nothing; and the power follows the generator, and
a code that keeps it loads the generator on powering buttons. Unit tests in `rocket.rs`
check the lever over every value of the power, the sliders at their notes and the book,
that each slider keeps its bit exactly at its note, and the heights the notes are drawn
at against the engine's notes. `ld-vm/tests/real_rocket.rs` (ignored) plays the same
on Myst Island: it powers the rocket with the generator, sets the sliders, shows and
opens the book, and checks a note off either way on each slider, the same notes with
the power taken away, the piano's halves, and a code that keeps the power.

## Myst Island: the observatory

**Original.** The observatory's panel (card 4500, zoomed into from 4497 and 4498) sets
a date and a time of day, each in a column: the month, the day, the year (0 to 9999)
and the minute of the day. Each column has a slider dragged up and down along its track
(hotspots 0 to 3: handlers 170 to 177 grab and let go, 134 to 137 follow the drag) and,
above and below it, a button held down to step its value back or on, by one and then
again every half second while held (hotspots 5 to 12: handlers 129 to 132, 192 and 195
to 197, with 193 and 194 for the drag and the release); the steps stop at the ends of
the range (*likely*). The setting is shown in lit digits below the viewer (hotspots 13
to 24, vars 73 to 83 and 88): the month by name, the day and the year without leading
zeros, and the time on a twelve-hour clock with a morning or afternoon mark. The go
button (hotspot 4, handler 133) does nothing if the setting is the one already shown;
otherwise it runs the viewer for a while and then shows, in the viewer (hotspot 27, a
square of 105 by 106 pixels), a part of a large picture of the sky (images 4503 and
4504, by the lights, var 71) placed by the setting: the minute of the day moves it
across the picture and the year, month and day down it, each going round at the edge.
Entering the panel (`INIT` 214) places the sliders and the viewer by the setting and
then blinks the go button while the setting differs from the one shown. The engine
keeps the setting for the whole game; a new game starts at the first day of the first
month of year 0, at midnight (*likely*). The dates worth setting are those the game's
clues name; set to one of them, the viewer shows a constellation that the Stoneship
journal in the library draws (*observed*: the views match the journal's drawings).
Nothing else reads the setting (*observed*: no handler but 133 and 214 reads it); the
constellations are a clue to another puzzle.

**State.**

| Variable | Values | Life | Kept by |
|---|---|---|---|
| 1126, the month | 0 to 11; 0 at first | the panel's card and the close-ups of its parts | engine |
| 1127, the day | 1 to 31; 1 at first | as the month | engine |
| 1134, 1135, 1193, 1194, the year's thousands, hundreds, tens and units | 0 to 9 each; 0 at first (not the engine's, which keeps the year, 1128) | as the month | — |
| 1136, the hour | 0 to 23; 0 at first (not the engine's, which keeps the minute of the day, 1129) | as the month | — |
| 1137, the minute within the hour | 0 to 59; 0 at first (not the engine's) | as the month | — |
| 1138, the sky shown | 0 the start date's, then one for each date the clues name (not the engine's) | as the month | — |
| 1139, the month, the day, the hour and the minute at the clues' dates | 0 to 255: a digit from 0 to 3 for each, the month's the lowest, 0 for none and `k` for the `k`th of the part's values at the clues' dates; 2 at first, the month being at the second clue's (not the engine's) | as the month | — |
| 1195, the year's digits at the clues' dates | 0 to 255, as 1139 for the thousands (the lowest), hundreds, tens and units; the thousands are 1 at two of the dates, so they have two such values; 32 at first, the tens being at the second clue's (not the engine's) | as the month | — |
| 73 to 83, 88, the digits | worked out from the parts | — | — |
| 1142, the viewer's picture | worked out from the lights and the sky shown (not the engine's) | — | — |

The engine keeps the setting for the whole game; as decided for dials kept on one card,
the disc keeps it only while play is on the panel, and sets it back to the start date
each time play comes to the panel. The sliders' image switches (vars 89, 91, 92) read
as constants.

**On the disc.** *Redesign.* The year and the minute of the day have far too many
values to be stepped one at a time, or drawn on one card, so the disc keeps the
setting in eight parts, as its digits show them: the month, the day, the year's
thousands, hundreds, tens and units, the hour and the minute. Each part has a
close-up, a copy of the panel's card that draws only that part's digits, one look for
each value; the close-ups are drawn lit whatever the lights, so that the lights do not
double their looks, and the year's digits are drawn on their close-ups as they are, 0
as 0, with no hiding of leading zeros. The panel's card draws the digits at rest, at
the start date (the year as the engine draws 0: blank but for the units). A button
over each part's digits (on the day, the hour and the minute, over its first two
digits; on the year, over each digit) shows the part's close-up from the panel's card
and from every other close-up. On a part's close-up the buttons above and below its
column step it back and on by one, stopping at its first or last value (the year's
digits at 0 and 9, with no carry into the next digit), and at an end there is no
button for the step past it. The upper and lower halves of its column's slider, which
covers its whole track on the disc, step the month, the day, the hour and the minute
by ten, stopping at the ends, and take a digit of the year to 0 and to 9, a shortcut.
On the panel's card each column's slider and buttons show the close-up of its first
part (the thousands for the year, the hour for the time). The ways out of a close-up
lead back to the panel's card (the copy zoomed into from 4497, which shows the same).

The viewer is drawn on the panel's card only. The disc does not compute the sky for
every date: it holds the view of each date the clues name and of the start date, each
placed in the sky's picture as the engine places it, by the lights, as views of an
image list on the viewer's hotspot (var 1142). The panel opens on the start date's view.
The go button, on the panel's card only, shows the view of the clue's date the setting
is at, or the start date's view at any other date; pressing it again at the same date
shows the same. The engine's running of the viewer, the blinking of the go button
while the setting differs and the sounds are left out. Played together, the eight parts
would make the go button read billions of combinations; so, as the rocket's sliders
keep which are at their notes, each step also keeps which of the clues' dates its
part is at, if any: a digit for each part, 0 for none and otherwise the place of the
part's value among its values at the clues' dates (the year's thousands are 1 at two
of them, so they have two). The month's, the day's, the hour's and the minute's
digits are var 1139, the year's var 1195, and the go button reads the two: each part
at the same clue's date. A part's flag is changed only by its own steps, so the
whole-game check takes each part apart as an area of its close-up, with its flag as
the area's key ([dvd-limits.md](dvd-limits.md#taking-the-state-apart)). Only the
panel's card reads the flags, so every card of the panel keeps both. A step changes
the part by the same amount from almost every value, so each control is a button for
each change to its flag: at most eight, and a close-up, with only its own column's
controls working, has few enough buttons for a menu (36). The dates and the engine's
way of placing the view are held in `ld-myst/src/observatory.rs` as plain facts.

Nothing the original lets the player reach is lost: the setting gates nothing, and
each date the clues name shows its constellation. Other dates show the start date's
sky rather than their own; as nothing reads the setting, nothing new becomes reachable.

The panel and its close-ups are in `ld-myst/src/observatory.rs`: the sliders and
buttons as the controls' buttons, handler 133 as the go button's cases, `INIT` 214 as
changing nothing, the digits worked out from the parts (`state.rs`), and the close-ups,
numbered 45000 to 45007 after the card and the part's place from 0, as copies of the
card made before the lowering ([lowering.md › Actions](lowering.md#actions)).

**Tests.** `ld-vm/tests/observatory.rs` builds a stack shaped like Myst Island's (the
two cards the panel is zoomed into from, one of them with a lights switch, and the
panel with its sliders, buttons, digits, go button, viewer and handlers), lowers it
with state, compiles it and plays it by key presses: a part's button shows its
close-up, where the buttons step it by one and the slider's halves by ten and stop at
the ends, with a look for each value, and each of the year's digits is set on its own
close-up, its slider's halves taking it to 0 and 9; a close-up looks the same whatever
the lights; other columns' controls and the go button do
nothing on a close-up; the panel's card draws the digits at rest, and leaving the
panel sets the setting back; and the go button shows the start's sky a minute off
each clue's date and the clue's own sky at it, each different, by the lights. Unit
tests in `observatory.rs` check that every step keeps its part's flag,
the go button over every value of the flags, the digits against the engine's, and
the viewer's place in the sky. `ld-vm/tests/real_observatory.rs` (ignored) plays the
same on Myst Island: each part to both ends, the close-ups the same by either lights,
the setting forgotten off the panel, and
each clue's date set and shown, with a minute off it showing the start's sky.

## Myst Island: the courtyard boxes and the ship

**Original.** Eight boxes stand around the courtyard, each seen close up on a card of
its own (4257, 4260, 4263, 4266, 4269, 4272, 4275, 4278), reached from the courtyard's
cards and left by the way back. Each box carries a symbol (*observed*, from the images):
var 26 a cross (card 4275), 27 a leaf (4272), 28 an arrow (4269), 29 an eye (4266), 30 a
snake (4263), 31 a beetle (4260), 32 an anchor (4257) and 33 a bird (4278). A box shows
only while the pointer is over it: a hover area (hotspot 0, or 2 on 4266 and 4278)
whose enter handler 183 sets the card's scratch value (var 105) to 1, plays the box's
sound and redraws the box, and whose leave handler 184 sets it back to 0 and redraws
it (*observed*: the hover's handlers; *likely*: what they do). The box (hotspot 1, or 3)
draws an image list on its variable: nothing while the box is not shown (0), the box
shut (1), or open with its symbol lit (2); the engine computes the variable from the
scratch value and the box's bit of the boxes open, which it keeps for the whole game
(*likely*). A click plays a sound, toggles the box's variable, which flips its bit
(*observed*: opcode 0 on var 26 to 33), and calls handler 105 with the card. 105
compares the boxes open with an answer the engine holds: if they match and the ship is
sunk, it raises the ship (var 10 to 1); if they do not and the ship is afloat, it sinks
it (var 10 to 0) (*likely*). The answer is the leaf, the snake and the beetle open, the
other five shut (*likely*: the three are the constellations that the observatory shows
at the dates the clues name). The box cards' `INIT` sets the scratch value to 0 and
calls handler 201, which only remembers the box's sound.

The ship afloat changes the pictures of the dock and of cards that look out to sea
(4134, 4149, 4209 and others), and lets the dock lead onto it: on card 4149 the `INIT`
handler 204 enables hotspot 2, the way onto the ship (card 4024), only while var 10 is
set. From the deck, the ship's cards (4022 to 4034) lead to its cabin, where the
Stoneship book links to Stoneship (card 4034). The puzzle gates Stoneship. On card 4134
the same handler names a hotspot that is already enabled, so the ship is reached only
from 4149 ([handlers.md](handlers.md#not-understood)).

**State.**

| Variable | Values | Life | Kept by |
|---|---|---|---|
| 1107, the boxes open | 0 to 255, a bit per box, var 26 bit 0 to var 33 bit 7 | game | engine |
| 26 to 33, the boxes | 0 not shown, 1 shut, 2 open: computed from 105 and 1107 | — | — |
| 105 on each box card, the box shown | 0, 1 | the card's own: 0 on entering it | engine |
| 10, the ship afloat | 0 sunk, 1 afloat | progress: save codes keep it | saved game |

The disc keeps 1107 and var 10 as the game does; the scratch value of the box cards is
not kept, as the disc always shows the box.

**On the disc.** *Direct*, with the hover dropped. A remote has no pointer to hover
with, so each box is always shown: its variable reads 1 or 2 from its bit of 1107, and
its card has a still for the box shut and one for it open. The box is a button that
flips its bit and then sets var 10 to 1 if the boxes open are the answer and to 0 if
they are not, which leaves the ship where the engine's raising only when sunk and
sinking only when afloat leaves it. A button cannot branch, so the box gives one button
for each way it can go: shut or open, and whether the flip makes the answer, each shown
in the states it holds for. A box the answer needs open makes it only by opening, and
any other only by shutting, so each card has three looks: two stills, one of them with
two sets of buttons. The dock's way onto the ship
is shown while var 10 is set, as handler 204 enables it. The sounds are left for later.

The boxes open and shut one press at a time, as clicks do, and the ship is afloat after
every press exactly when the engine's check would leave it afloat, so the ship, its
cards and Stoneship are reached as in the game, and nothing else is.

Save codes keep var 10 but not the boxes; loading a code with the ship afloat opens
the answer's boxes, so that the game is where it was, as with the generator for the
rocket's power: shutting one sinks the ship, as in the game.

Writing var 10, which save codes keep, the box cards read 1107 with the island's
shared state: the boxes are no longer an area of their own in the whole game's check
([dvd-limits.md](dvd-limits.md#taking-the-state-apart)).

The boxes are in `ld-myst/src/courtyard.rs`, with the answer as a plain fact: a toggle
of a box's number as the flip of its bit, handler 105 as the check, the hover as giving
no button and 201 as changing nothing; `state.rs` reads the boxes from 1107 alone
([lowering.md › Actions](lowering.md#actions)).

**Tests.** `ld-vm/tests/courtyard.rs` builds a stack shaped like Myst Island's (a
courtyard card leading to the eight box cards, each with its hover, its box and its
handlers, and the dock with the way onto the ship that 204 enables, and the ship's deck)
and plays it by key presses: each box card draws its box shut or open with no look for
it hidden, and each box opens and shuts; the ship stays sunk with two of the answer's
boxes open and rises with the third, the dock then leading onto it; another box open
sinks it, shut again it rises, and one of the answer's shut sinks it; and in every state
play reaches, the ship is afloat exactly while the boxes open are the answer, every set
of boxes open is reached, and the dock leads onto the ship only then.
`ld-vm/tests/real_courtyard.rs` (ignored) plays the same on Myst Island: each box opens
and shuts alone without raising the ship, the answer raises it, another box sinks it,
and afloat, the dock leads onto it and on to the Stoneship book in its cabin.
`ld-compile/tests/real_savecode.rs` checks that a code with the ship afloat comes back
with the answer's boxes open.

## Myst Island: the fireplace

**Original.** The library's fireplace is a small room the player steps into (card 4159,
facing the library). Its button (hotspot 0) turns the fireplace round to face a panel
of 48 buttons in six rows of eight (card 4162). Each button (hotspots 0 to 47) calls
handler 103 with its row in the variable word (17 for the top row to 22) and its column
as a bitmask (128 for the leftmost to 1), which presses the button in, or lets it out if
it is in, and plays its frames over it (images 4779 to 4795, the last a button pressed
in) (*observed*: the scripts; *likely*: the handler). The engine keeps each row as eight
bits. Entering the card lets every button out (`INIT` 211) (*likely*). The fireplace's
button beside the panel (hotspot 48) is a switch on var 23, which the engine computes:
1 while the six rows are a pattern it holds. At 1 the fireplace turns round (handler
104, its movie) into a hidden room (4166); at 0 it turns back out to face the library
(4159). The clue to the pattern is a page of the combination book
([the combination book](#myst-island-the-combination-book)). In the hidden room, the
blue and the red fireplace pages lie side by side (hotspots 1 and 2, opcode 3 on vars
24 and 25, each computed: 1 while the page is not held and not in its book), taken and
put back as the library's pages are; the room's own button (hotspot 3) turns the
fireplace back to the panel. Beyond the pages (4167), Atrus's green book (4168) plays
his message (handler 221, a movie) and links to D'ni (hotspot 0, opcode 40, age 6). The
puzzle gates D'ni and both ways the game can end there, and the fireplace pages, which
given to a brother end the game in his prison
([the ending with Atrus](#dni-the-ending-with-atrus)). The engine's pattern is held by
the engine; the disc has it as a plain fact in `ld-myst/src/fireplace.rs`, and this page
does not spell it out.

**State.**

| Variable | Values | Life | Kept by |
|---|---|---|---|
| 1101 to 1106, the rows, top to bottom | eight bits each, the leftmost button bit 7; 0 at first | the grid's card, its halves and the close-ups of its buttons: 0 each time play comes to them from another card | engine |
| 23, the pattern right | 0, 1: computed, 1 while every row is at the engine's pattern, as 1191 keeps it | — | engine |
| 1191, the rows at the pattern (not the engine's) | a bit for each row, the top row bit 0; 0 at first | as the rows | — |
| 1143 to 1190, a button pressed (not the engine's) | 0, 1: computed, the button's bit of its row | — | — |
| 24, 25, the blue and red fireplace pages present | 0, 1: computed from the page held and the books | — | as the library's pages |

The rows are card state, as in the game: they are let out each time play comes to the
grid. The pages are the game's progress, which save codes and the pages screen already
carry.

**On the disc.** *Redesign.* As decided for combination panels, the grid's card shows
the buttons at rest, all out, and each button has a close-up of its own, a copy of the
card that draws only that button, in or out: two looks each, where drawing them all
would give the card 2⁴⁸. A menu holds at most 36 buttons, and the grid has 48 and the
fireplace's button, so the grid is in two halves, as the rocket's piano is: the top three
rows and the bottom three. The grid's card shows a button over each half and the
fireplace's button; each half is a copy of the card with only its own 24 buttons, a
button over the other half and the fireplace's button, and so is each close-up of a
button of the half. On a half, a button shows its close-up; there, and on the
close-ups of the other buttons of its row, it presses in or lets out, as a click does,
and shows its close-up, where it is drawn as it now is (elsewhere, on the close-ups of
other rows, a button shows its close-up). So a close-up reads only its own row. As the
rocket's sliders do, a press also keeps which rows are at the engine's pattern, a bit
for each (var 1191), so the fireplace's button reads that one number rather than the
six rows together (2⁴⁸ combinations), and the whole-game check takes each row apart as
an area of its eight close-ups, with its bit as the area's key
([dvd-limits.md](dvd-limits.md#taking-the-state-apart)). The fireplace's button,
on every card of the grid, reads whether every row is at the engine's pattern: at it, the
fireplace turns round into the hidden room; at any other, back out to the library, as
in the game. The rows are kept between the grid's cards and let out on coming to them
from any other card, as the card's entry does in the game, so turning back from the
hidden room finds the buttons out. Halves are numbered 41680 and 41681, close-ups 41620
to 41667 after the button's place; play reaches them only from the grid. The halves'
hotspots, which the data does not have, take indices 49 and 50. The grid and its
copies have 99 looks: one for the grid's card and for each half, two for each
close-up. The buttons' frames and sounds are left for later; the fireplace's movies and
Atrus's message in the green book are clips ([lowering.md › One-shot
clips](lowering.md#one-shot-clips), [Story clips](lowering.md#story-clips)).

The pages and the green book need nothing new: the pages are taken and put back as the
library's are, by the page held, and the book's link is a link to D'ni's arrival, which
the whole disc makes a button. Each button can be set, two presses each from a half or
one from a close-up of its row, and the fireplace
turns round at the engine's pattern and at no other, so the hidden room, its pages and
D'ni are reached exactly as in the game.

The halves and close-ups are made in `ld-myst/src/fireplace.rs` as copies of the grid's
card before the lowering; handler 103 is lowered as flipping the button's bit
(`FlipBits`, one `xor`) and keeping the row's bit of var 1191, handler 211 as changing
nothing, var 23 as a test of var 1191, and each button's pressed state as a bit of its
row
([lowering.md › Actions](lowering.md#actions)).

**Tests.** `ld-vm/tests/fireplace.rs` builds a stack shaped like Myst Island's (the
library, the fireplace facing it, the grid with its 48 buttons, its fireplace button
and its entry, the hidden room with both pages and its button, and the green book with
its link), lowered with a small D'ni, and plays it by key presses: the grid's card shows
its halves and the fireplace's button, each half its 24 buttons, the other half and the
fireplace's button; a button shows its close-up, presses in there, drawn pressed, and
lets out, and presses in from the close-ups of its row, showing its own; the fireplace turns back out with no button pressed and with each one
button off the engine's pattern either way, and round into the hidden room at the
pattern, the buttons let out each time the grid is entered; in the hidden room each
page is taken, the other put back, and the green book links to D'ni's arrival with the
page still held. `ld-vm/tests/real_fireplace.rs` (ignored) plays Myst Island and D'ni
from the real disc, walking from the dock into the library's fireplace: the same checks
of the pattern, one button off at a time, and the pages; and, with the white page held,
on through the green book to D'ni's arrival and Atrus's good ending, and home through
his Myst book.

## Channelwood: the water

**Original.** A windmill fills a tank above the age's walkways. A valve wheel under the
tank (card 3280, hotspot 0, a switch on var 8) opens it (handler 104) or shuts it
(122), and six pipe valves in a tree of pipes each send the water one way or the other
at a fork. Each pipe valve is seen from three cards (3326–3328, 3690–3692, 3729–3731,
3768–3770, 3807–3809, 3846–3848), each with a handle (hotspot 0, a control of kind 12)
dragged from side to side (handlers 110, 111, 113–116) and let go (112), which leaves
the valve on the side of its travel the handle was let go in; the card's `INIT` handler
202 names the valve by its variable word, vars 9 to 14 in that order (*observed*:
handlers and words; *likely*: what they do). The engine keeps the seven valves as bits
of one value and computes about twenty variables from it whenever they are read: where
the water runs, for the pictures and sounds of the pipes (vars 19 to 29, 31 and 32), and
whether it reaches what it works (vars 3, 4, 7 and 15) (*likely*).

The pipes form a tree, as the engine leads the water (*likely*). From the open tank
each pipe valve sends it on, by its side, to another valve or to an end of the pipes.
There are seven ends: the second elevator (var 3), the first (var 15), the pipe bridge,
over which the water goes on to the book room's elevator (var 4) while the bridge is
out (var 6, cranked on card 3225 by handler 101 and a toggle), two pipes into the fork
that feeds the pump (var 7), one down a tree and one into the water, which work
nothing. Each valve setting sends the water to exactly one end. Each sound variable
says whether water runs in one pipe of the tree (var 19 the tank's outlet, 20 to 29 the
pipes that leave the valves); var 31 says by which of its two pipes the water reaches
the pump's fork (2 or 1) or that it does not (0), and var 32 whether there is no water
at the pipe bridge (0), water stopped there (1) or running over it (2). Which way each
valve sends the water is held by the engine; the disc has it as a plain table in
`ld-myst/src/water.rs`, and this page does not spell it out.

Levers do the work. Pulled all the way down (drag handler 108), a lever runs the
mouse-up script of a hotspot the player cannot click, which its card's `INIT` handler
201 names (*observed*: the target is always that hotspot). That script is a switch on
the water at the lever: without it, a dry sound (129); with it, the pump raises or
lowers the pump bridge (card 3161, var 1 toggled, after the movie of handler 100),
which then leads on from that card; an elevator rides to its other end (handler 127,
then a change of card): the first between cards 3246 and 3247, also setting var 2 (up
or down), the second between 3252 and 3256, and the book room's between 3259 and 3262.
The spiral stair's upper door (3385) works the same way, without water: its lever
toggles var 16, and the way into the stairs from the upper walkway (card 3459) is
open while var 33, computed from it, is not 0. Levers on other cards (handler 107 on 3248, 3251, 3254, 3257, 3260 and
3265; 125 on 3271) only make a sound. An elevator's car is stepped into from the
walkway once its door is opened (handler 102, to the card of its second argument),
the hotspot enabled by the script that opens the door; on card 3230 the door's script
sets no variable. The puzzle gates the upper walkways, Sirrus's and Achenar's rooms
and the book room with the book back to Myst Island.

**State.**

| Variable | Values | Life | Kept by |
|---|---|---|---|
| 8, the tank valve | 0 shut, 1 open | the age: reset on entering it (as decided) | engine (a bit of the valves) |
| 9 to 14, the pipe valves | 0, 1: the side the water goes | the age | engine (a bit each) |
| 6, the pipe bridge | 0 in, 1 out | the age | saved game |
| 1, the pump bridge | 0 down, 1 raised | the age | saved game |
| 2, the first elevator | 0 down, 1 up | the age | saved game |
| 3, 4, 7, 15, 19 to 29, 31, 32 | computed from 8 to 14, and for 4 and 32 from 6 | — | computed |

The disc keeps the seven valves as seven variables of two values, 7 bits; the
computed variables take none.

**On the disc.** *Direct*, with the drags as presses. The tank valve's wheel opens and
shuts the tank, and each pipe valve's handle, from any of its three views, is one
button that flips its valve: a handle has only two places to be left in. The computed
variables are read through their formulas wherever a card reads them, as conditions on
the valves and the pipe bridge, so a card's pictures follow the water without any
recomputing after a change. A working lever is a button on the lever's rectangle that
does what the hotspot its card names does: with the water at it, raise or lower the
pump bridge or ride the elevator; without it, the lever has no button, as pulling it
then only makes a sound. A lever that does nothing but sound has none. Stepping into
an elevator goes to its car while its door is open; the door of the book room's
elevator from below (card 3230) is taken as enabling the step in, as opening it changes
nothing but the picture. Var 33, which the game reads as 2 for a moment after the
upper door opens, is read as 1 for every open door, the same picture and way into the
stairs. The movies and sounds are left for later.

Each valve is set one press at a time, as letting go of a handle sets it, and the
levers work in exactly the settings in which the engine's water reaches them, so the
upper walkways and the rooms behind the elevators are reached as in the game, through
the same settings, and nothing more is reached.

The pipes are in `ld-myst/src/water.rs`, as a plain table of where each valve sends
the water and which pipe each computed variable stands for; `state.rs` reads the
computed variables through it; `actions.rs` gives the tank's handlers, the valve
handles' buttons by the valve `INIT` 202 names, the dead levers' no buttons, and the
working levers as running the hotspot `INIT` 201 names, which `lower_state.rs` lowers
on the lever ([lowering.md › Actions](lowering.md#actions)).

**Tests.** `ld-vm/tests/water.rs` builds a stack shaped like Channelwood's (a junction
leading to the tank valve, a view of each pipe valve with its handle named by `INIT`
202, the pipe bridge's crank, the pump's lever and the bridge raised beyond it, a dead
lever and both ends of the three elevators, each lever running a hotspot named by
`INIT` 201) and plays it by key presses: the tank opens and shuts and each valve's
handle flips it; with the tank shut no lever works; the valves set for each elevator
ride it, the first recording that it is up; the book room's works only with the pipe
bridge out; the pump bridge rises with the water from either side of the fork, and
leads on; the dead lever has no button; and in every state play reaches, every
setting of the valves is reached and no lever works without the water at it.
`ld-vm/tests/real_water.rs` (ignored) plays Channelwood from the real disc: the tank and
each valve from every view of its handle open and shut, and with the water sent to
each end of the pipes in turn, walking only where the water as set lets play go, the
pump's lever and those at one end of each elevator work exactly when the water is at
them, and each elevator then rides.

## Mechanical: the elevator rotation

**Original.** Inside the fortress an elevator stands in a shaft that turns round, and
its door opens onto the walkway only when the shaft has turned it to face it. In the
elevator room (card 6180, reached from 6179) a lever (hotspot 1, a control of kind 12)
is pulled down and held (handlers 106, 107 and 108): the further it is pulled, the
faster a cog above it turns, and each full turn of the cog turns the elevator one step
of ten round the shaft (var 11, 0 to 9, wrapping); on letting go the cog runs down and
the elevator turns one step more (*likely*). The room draws the step on a dial
(hotspot 0, an image switch on var 11, ten pictures) and the cog (hotspot 4, on var 12,
six pictures); its `INIT` handler 204 keeps the step's sound and puts the cog at rest.
The door is read as var 7, which the engine computes from var 11: open at one step of
the ten, shut at the others (*likely*). The walkway's view of the elevator (6167) and
its door (6172) show it open or shut, and on 6172 a switch on var 7 (hotspot 0) steps
into the car (6119) while it is open; the car rides to the top of the fortress (6120)
and to the middle of the shaft (6327). The step the door opens at is held by the
engine; the disc has it as a plain fact in `ld-myst/src/elevator.rs`, and this page
does not spell it out. The puzzle gates the elevator and, through it, the fortress's
top and the escape from the elevator there.

**State.**

| Variable | Values | Life | Kept by |
|---|---|---|---|
| 11, the elevator's step | 0 to 9 | the age: reset on entering it (as decided) | saved game |
| 12, the cog | 0 to 5, by the cog's angle | — | engine (the cog's angle) |
| 7, the door open | 0, 1 | — | computed from var 11 |

The disc keeps var 11 as a variable of ten values, 4 bits of the age's own state;
vars 7 and 12 take none.

**On the disc.** *Redesign.* The lever is one button that turns the elevator one step,
going round from the last to the first: a pull that turns the cog once. The room has a
look for each step, with the cog always drawn at rest (var 12 reads as 5, `FIXED` in
`variants.rs`), as the cog only turns while the lever is held. Var 7 is read through
its formula, a condition on var 11, wherever a card reads it, so the door's pictures
and the step into the car follow the step without any recomputing. The movies and
sounds of the cog and the turning elevator are left for later.
The lever's button plays the cog turning and running down (`lwrgear2`), over the room
as the step leaves it ([lowering.md › One-shot clips](lowering.md#one-shot-clips)); the
elevator's turning and the step's sound are not played.

A pull that turns the cog several times turns the elevator as many steps, and every
step is reached one press at a time, so the door opens at exactly the step it opens at
in the game, and nothing more is reached. Opening the door makes the top of the
fortress reachable, and with it the escape from the elevator there
([Mechanical: the elevator escape](#mechanical-the-elevator-escape)).

`ld-myst/src/elevator.rs` holds the door's step, the formula of var 7 and the lever's
button; `state.rs` reads var 7 through it; `actions.rs` gives the lever's button and
the room's `INIT` no cases ([lowering.md › Actions](lowering.md#actions)).

**Tests.** `ld-vm/tests/elevator.rs` builds a stack shaped like Mechanical's (the
walkway, the elevator room with its dial, lever and cog and its `INIT` 204, the door
with its picture and step in by var 7, the car, and the top read with the countdown)
and plays it by key presses: the lever turns the elevator one step per press and round
again, with a look per step; the door lets the player into the car only at its step,
and the top leads out; and in every state play reaches, every step is reached and the
car is entered only at the door's step. `ld-vm/tests/real_elevator.rs` (ignored) plays
Mechanical from the real disc: the lever turns the elevator through all ten steps,
each with its own look of the room, and from the walkway the car is entered at exactly
one step, the engine's.

## Mechanical: the fortress rotation

**Original.** The fortress stands on a turntable in the middle of the age, with its
stairs leading down on one side; turning it lines the stairs up with one of the four
islands around it. In the rotation room at the top (card 6156, reached from 6155) two
levers stand side by side (hotspots 1 and 2, controls of kind 12). The right one is
the speed lever (handlers 109, 110 and 111): held down, it speeds up the gears that turn
the fortress, the further the faster, and springs back on letting go. The left one is
the brake (112, 113 and 114), which stays where it is left and slows the gears. The
room's `INIT` handler 205 shows the gears' movie at the fortress's direction and runs
the simulation for as long as the player stays: the gears run on with the speed they
were given, the brake slows them, and when they stop the fortress settles on the
nearest of four directions, which is kept (var 5, 0 to 3) with the direction's sound.
The gears turn one way only, so each direction follows the one before it and the last
is followed by the first (*likely*). Inside the fortress, four views of the stairs
(6137, 6140, 6148 and 6149) each have a switch on var 5 down the stairs to the foot
of them on the island the fortress faces (6146, 6144, 6145 and 6147, one per
direction), and the islands' paths lead back up to it. Var 6, which the engine
computes from var 5, is 1 at the one direction at which the fortress's doorways show
the big cog (*likely*), and six cards inside the fortress draw the doorway by it; a
viewer (6237) shows another picture at one direction. Elsewhere in the age a
simulator (6044) has the same two levers
(115 to 120) over a hologram of the fortress; its `INIT` handlers 209 and 206 keep its
start-up movie, play it and run the same simulation on the hologram, keeping nothing.
The button between the levers (hotspot 3, handler 124) calls the elevator up to the
top; it belongs to the escape from the elevator. The puzzle opens the three islands
the stairs do not lead to at the direction the age starts with.

**State.**

| Variable | Values | Life | Kept by |
|---|---|---|---|
| 5, the fortress's direction | 0 to 3 | the visit: reset on entering the age | — |
| 6, the big cog shown | 0, 1 | — | computed from var 5 |
| the levers' positions, the gears' speed | lever frames, a speed | — | engine |
| the simulator's levers and hologram | lever frames, 0 to 3 | — | engine, kept nowhere |

The disc keeps var 5 as a variable of four values, 2 bits of the age's own state; var
6 and the engine's state take none.

**On the disc.** *Redesign.* The speed lever is one button that turns the fortress to
the next direction, going round from the last to the first: a pull that brings the
gears to the next stop. The brake has no button, as it only slows what the speed lever
starts. Every direction is reached one press at a time, in the game's order, so the
stairs lead to exactly the islands they lead to in the game. Var 6 is read through
its formula, a condition on var 5, wherever a card reads it, so the doorways' pictures
follow the direction without any recomputing. The room has a look for each picture of the gears' movie the
directions are held at: the movie holds two directions 3 s apart and loops round, so the
gears are drawn at its start for the first and third and 3 s in for the second and
fourth. The speed lever's button plays the gears turning on to the next direction, those
3 s of the movie; the direction's sound is not played. The simulator keeps nothing, so
its levers have no button either; it shows its start-up movie as its card is shown,
then its still.

On the disc as on the original, play reaches the rotation room only through the
escape from the elevator: at the top of the shaft the way to the room is open only
while the elevator is down in the middle, which only the escape leaves it, and from the
room the way back down is the call button, which belongs to the escape too
([Mechanical: the elevator escape](#mechanical-the-elevator-escape)).

`ld-myst/src/fortress.rs` holds the direction at which the doorways show the big cog,
the formula of var 6 and the speed lever's button; `state.rs` reads var 6 through it;
`actions.rs` gives the speed lever its button, the brake and the simulator's levers
none, and the room's and the simulator's `INIT` handlers no cases
([lowering.md › Actions](lowering.md#actions)).

**Tests.** `ld-vm/tests/fortress.rs` builds a stack shaped like Mechanical's (a view of
the stairs with its switch on var 5, the way up to the rotation room with its speed
lever, brake and `INIT` 205, a doorway drawn by var 6, the four islands at the stairs'
foot, and the simulator with its levers and `INIT` 209 and 206) and plays it by key
presses: the speed lever turns the fortress one direction per press and round again,
and the brake has no button; from each direction, play goes down the stairs to its
island, back up, and turns the fortress to each other direction, whose island the
stairs then lead to; the doorway has one look with the cog, at its direction, and one
without; the simulator's levers have no button and change nothing; and in every state
play reaches, every direction is reached and the stairs lead only to the island of
the direction. `ld-vm/tests/real_fortress.rs` (ignored) plays Mechanical from the real
disc, riding the elevator and escaping from it at the top to reach the rotation room:
the speed lever turns the fortress through its four directions and round again, with
no button for the brake; from each direction play goes down the stairs to its island,
back up, and round to each other direction, whose island the stairs then lead to; a
doorway (6126) shows the big cog at one direction only; and the simulator's levers have
no button and the direction stays as it was.

## Mechanical: the elevator escape

**Original.** The elevator rides between three floors of its shaft: the bottom, where
its door opens onto the walkway (the car, card 6119), the middle (6327) and the top of
the fortress (6120); its three buttons ride it up and down (handler 121 plays the shaft
passing by, and the script sets the floor, var 13: 0 the bottom, 1 the middle, 2 the
top). At the top the doorway (hotspot 0) leads out onto the fortress (6150), where the
way on to the rotation room (6151, 6155, 6156) is open only while the elevator is not
there: with it at the top or the bottom, both turns at 6150 face its door (6154), which
leads back into it. To get out with the elevator gone, the player presses the middle
button at the top (hotspot 2, handler 122): a countdown of about five seconds starts,
one blip a second, with the player in the car (var 23). The top's buttons are switches
on the countdown (var 14: 0 not started, 1 counting, 2 run out), and while it counts
only the doorway does anything: it steps out (var 23 toggled), waits for the countdown
to run out (126), watches the elevator leave and goes to 6151 with the elevator in the
middle (var 13 = 1) and the countdown back at 0. A player who is still in the car when
the countdown runs out rides down with it to the middle of the shaft (6327), and the
countdown is left run out (*likely*). The top's `INIT` sets the countdown back to 0
each time the car arrives there. From the rotation room, the button between the levers
(hotspot 3) calls the elevator back up: handler 124 stops the gears' movie, the
elevator is seen arriving (123), and play goes to its door (6154) with the elevator at
the top (var 13 = 2). The escape is a test of timing, not of an answer: it gates the
rotation room and, through it, the fortress's turning and the islands.

**State.**

| Variable | Values | Life | Kept by |
|---|---|---|---|
| 13, the elevator's floor | 0 to 2 | the visit: reset on entering the age | — |
| 14, the countdown at the top | 0 to 2 | the visit; set to 0 on reaching the top | engine (the countdown's timer) |
| 23, the player in the car | 0, 1 | the card | engine |

The disc keeps var 13 and var 14 as variables of three values each, 2 bits each of
the age's own state. Var 23 is read by no card, so the disc keeps nothing for it.

**On the disc.** *Redesign.* There is no timer: the countdown is a state the top waits
in until the player chooses. The middle button at the top is carried as one button
with two cases, in place of its script: with the countdown not started it starts it
(var 14 = 1, the player in the car), as in the game, and the scene shows again with
the doorway and the middle button as the choice; while it counts, pressing the middle
button again is staying in the car: the countdown runs out and the elevator rides down
to the middle of the shaft with the player (var 13 = 1, var 14 = 2, to 6327). The
doorway, while the countdown counts, is stepping out, its own script: the wait for the
countdown (126) is nothing, so the elevator leaves at once (var 13 = 1, var 14 = 0, to
6151). The top and bottom buttons do nothing while it counts, as in the game. The call
button in the rotation room is its own script too, 124 being nothing (it only stops a
movie), so it brings the elevator up (var 13 = 2, to 6154). The top's entry sets the
countdown to 0, so the top never waits with it run out; the middle button rides down
there too, so that every state the scene's conditions give has a way on. The blips,
the elevator's movies and the sounds are left for later.

Both outcomes of the game are kept, with the floor and the countdown it leaves, and no
other: the way to the rotation room opens only with the elevator gone to the middle,
which at the top only stepping out gives, as in the game.

`ld-myst/src/escape.rs` holds the middle button's cases, which `actions.rs` gives the
hotspot in place of its script (`hotspot_buttons`), and the handlers that are nothing
on the disc, which `actions.rs` gives no cases
([lowering.md › Actions](lowering.md#actions)).

**Tests.** `ld-vm/tests/escape.rs` builds a stack shaped like Mechanical's (the car at
the bottom, the top with its `INIT`, doorway and three buttons as switches on the
countdown, the car in the middle, the way out onto the fortress by the floor, the
elevator's door, the landing and the rotation room with its call button) and plays it
by key presses: the middle button starts the countdown and leaves the doorway and
itself as the choice; pressing it again rides down to the middle with the countdown
run out; the doorway steps out with the elevator gone to the middle and the countdown
at 0, from where play reaches the rotation room and its call button brings the
elevator back, which shuts the way on again; and in every state play reaches, the top
never shows the countdown run out, the way on is reached only with the elevator in the
middle, and both outcomes are reached. `ld-vm/tests/real_escape.rs` (ignored) plays
Mechanical from the real disc: up to the top, the middle button, and each of the two
choices, with the floor and the countdown the game leaves; having stepped out, play
reaches the rotation room and calls the elevator back up.

## Mechanical: the code lock

**Original.** Down from the fortress, a lock (card 6267, reached from 6245 and 6250)
keeps the staircase to the book back to Myst Island (6262) shut. It has four wheels
(hotspots 0 to 3, left to right), each of whose scripts plays a click and an animation
of the wheel and toggles its variable (16 to 19), which the engine takes as turning the
wheel one symbol of ten on, going round from the last to the first (*likely*); the card
draws each wheel's symbol with an image switch on its variable (hotspots 8 to 11)
(*observed*). The button below them (hotspot 4) is a switch on var 15, which the engine
computes: 0 with the staircase already open (var 4), 1 with it shut and the wheels at
the symbols the engine holds, 2 at any others (*likely*). With the staircase open the
button shuts it (var 4 toggled) and the card stays; at the answer it plays the
staircase's opening (handler 125, a movie), opens it (var 4 toggled) and goes to the
view of the staircase (6264); at any other symbols it only clicks. The view of the
staircase draws it open or shut by var 4, and the way down from 6245 (hotspot 2) is a
switch on it. The answer is held by the engine; the disc has it as a plain fact in
`ld-myst/src/code_lock.rs`, and this page does not spell it out. The lock gates the
book back to Myst Island, the age's way home.

**State.**

| Variable | Values | Life | Kept by |
|---|---|---|---|
| 16 to 19, the wheels, left to right | 0 to 9 each | the lock's card and its close-ups: 0 each time play comes to them from another card (as decided) | saved game |
| 4, the staircase open | 0, 1 | the visit | saved game |
| 15, the lock's result | 0 to 2 | — | computed from vars 4 and 16 to 19 |

The game keeps the wheels for the whole game; the disc keeps each as a variable of ten
values, 4 bits each, only on the lock's cards, as decided for the code lock as for the
safe's dials: they start at their first symbol each time the lock is entered, and the
player sets them again on each visit. Var 4 is a switch; var 15 is not read, as the
lock's button is the redesign's.

**On the disc.** *Redesign.* Each wheel is a button that turns it one symbol on, going
round, as a click does (the toggle of a wheel's variable is carried as a turn). The
lock's button is carried as one button in place of its script: with the staircase
shut and the wheels at the answer it opens the staircase and shows it (var 4 = 1, to
6264); at any other symbols it shows the lock's card again, as the button springs
back; with the staircase open it shuts it (var 4 = 0) and stays. The check is the
engine's.

Drawn together, the four wheels would give the lock's card a still for each of their
10,000 combinations. Instead, as decided for combination panels, the lock's card shows
the wheels at rest (at their first symbol), and each wheel has a close-up: a copy of
the lock's card, with the same buttons, that draws only that wheel, the others at
rest, with a still for each of its ten symbols. Pressing a wheel, on the lock's card or
on any close-up, turns it and shows its close-up; the button and the ways out work from
every one of them. The five cards keep the wheels between them, so moving from one
close-up to another keeps what has been set, and leaving for any other card sets them
back to their first symbol. The lock's card and its close-ups come
to 92 menus on the real disc. The clicks, the wheels' animations and the staircase's
movie are left for later.

The symbols are the original's, set one press at a time, and the button opens the
staircase at the same answer and at no other, and shuts it as in the game, so the
staircase and the book are reached exactly as in the game. The close-ups are new cards
for the disc, numbered 62671 to 62674 after the lock's card and the wheel's place; play
reaches them only from the lock.

The close-ups are made in `ld-myst/src/code_lock.rs` as copies of the lock's card
before the lowering, as the safe's are (`safe::with_copies`), whose wheel hotspots also
show their close-up; the wheels are lowered as the toggles' cases (`toggle_cases` in
`actions.rs`) and the button as the buttons the redesign gives the hotspot in place of
its script (`hotspot_buttons`) ([lowering.md › Actions](lowering.md#actions)).

**Tests.** `ld-vm/tests/code_lock.rs` builds a stack shaped like Mechanical's (the
landing, the lock with its wheels, their symbols and its button as a switch on the
lock's result, the view of the staircase with its way down by var 4, and the room at
its foot) and plays it by key presses: each wheel turns a symbol per press, going
round, and shows its close-up, which has a still per symbol of its wheel; the wheels are
back at their first symbol once the lock is left and entered again; the button goes back to the lock's card at
wrong symbols, opens the staircase and shows it at the engine's answer, and shuts it
when pressed again; and in every state play reaches on the lock's cards with the
staircase shut, every symbol of every wheel is shown on its close-up, every
combination is set, and the staircase opens only at the answer.
`ld-vm/tests/real_code_lock.rs` (ignored) plays the same on Mechanical from the real
disc: the book back to Myst Island is out of reach until the lock opens the staircase
at the answer, and reached once it does.

## Selenitic: the sound receiver

**Original.** Below the hatch at the top of the tower (card 1244, var 5), the sound
receiver's panel (card 1245) points a dish at the age's five sound sources. Five buttons
(hotspots 7 to 3, left to right; handlers 105 to 109, each named by its light's
variable 9 to 13, then 111) pick a source: the engine switches the dish to that
source's angle, lights the button and plays the sound the dish hears. Two arrows
(hotspots 0 and 1, controls with handlers 103 and 104 for the mouse held down, 116 for
the drag and 117 for its release) turn the dish right (the angle up) or left while
held, starting slowly and speeding up the longer they are held, round a full circle of
3,600 angles, tenths of a degree; the digits above the source buttons (hotspots 10 to
13, vars 14 to 17) show the picked source's angle, and the card's entry (`INIT` 203)
starts the turning loop and puts the dish at the picked source's angle (*likely*). The
engine keeps the picked source and an angle for each source for the whole game, all at
0 in a new game. What the dish hears depends on the picked source's angle against an
angle the engine holds for that source, and only while the source's emitter, switched
on elsewhere in the age (vars 0 to 4, in another order than the sources), is on:
static far from it; a "near" sound within 49 tenths of it, with the arrow that points
towards it blinking (the arrows' image lists on vars 18 and 19, which the engine draws:
lit yellow); and the source's own sound at the angle itself (*likely*). The sigma button
(hotspot 2, handler 102) plays each source's sound at its angle in a fixed order and
lights itself (var 26) until an arrow or a source button is next used. The receiver
gates nothing: the five sounds, played in order with the dish on each source, are the
clue to the sound lock. The engine's angles are held by the engine; the disc has them
as plain facts in `ld-myst/src/receiver.rs`, and this page does not spell them out.

**State.**

| Variable | Values | Life | Kept by |
|---|---|---|---|
| 1102 to 1106, the sources' angles | a stop of 39, 0 at first (the engine keeps 3,600 tenths of a degree) | the receiver's card and the cards of its other sources: 0 each time play comes to them from another card (as decided) | saved game |
| 1101, the source picked | not kept: the card shown is the source | — | saved game |
| 0 to 4, the emitters | 0, 1 | the visit (the age's state) | saved game |
| 26, the sigma button lit | not kept: the disc does not light it | — | engine |
| 9 to 13, 14 to 17, 18 and 19 | the sources' lights, the digits and the arrows' lights | — | computed by the engine; on the disc the copies read their own source's numbers, below |

The game keeps the source and the angles for the whole game; as decided for the
single-screen dials, the disc keeps the angles only while play is on the receiver's
cards, and sets them back to 0 each time play comes to the receiver.

**On the disc.** *Redesign.* Turning through 3,600 angles a step at a time would take
far too many presses, so each source's angle stops at 39 places: every ten degrees
round the circle, the engine's angle for that source, and the two ends of the band
around it where the near sound plays, 49 tenths either side. Each arrow is a button that
steps the angle a stop up (right) or down (left), going round past 0; the digits show
the stop's angle in tenths, as the game's do. The arrows' hint is drawn: with the
source's emitter on, the arrow pointing towards the engine's angle is lit yellow within
the band, as the game blinks it, and both arrows are lit at the angle itself, where the
game plays the source's own sound; with the emitter off, neither ever is. The sounds,
the dish's view and the sigma button's playing are left for later (the sigma button
changes nothing, so it has no button until then); until sound comes, the digits and the
arrows carry the hint.

Drawn together, the five angles would give the receiver's card a look for each of their
combinations. Instead the card shows one source at a time: the receiver's card is the
first source's, and each other source has a card of its own, a copy of the receiver's
numbered 12451 to 12454 after the card and the source's place, on which that source's
button is lit and the others not, its angle's digits and its arrows' lights are drawn
and its angle is stepped. A source's button shows that source's card (on its own card
it does nothing). The five cards keep the five angles between them, so going from one
source to another keeps each angle, and leaving for any other card sets them back to
0. Each card has a look for each stop and one for each stop the hint lights, 42 or 43
in all, and seven buttons.

Every source's engine angle is still reached, by the arrows, and recognised exactly
when the game would play the source's sound there: at that angle, with its emitter on.
The stops only skip the angles at which the game plays the same sound as at a stop
beside them, so nothing the original lets the player hear is lost, and the receiver
changes no other state, so nothing new becomes reachable.

The cards are made in `ld-myst/src/receiver.rs` as copies of the receiver's card before
the lowering (`safe::with_copies`, whose source buttons show their card), each reading
its own source's digits (1107 to 1126) and arrows' lights (1127 to 1136), computed from
the source's angle and its emitter (`state.rs`); the arrows are lowered as the
controls' buttons, handlers 102, 105 to 109, 111 and 203 as changing nothing, and the
arrows' lights as drawn by the card's entry ([lowering.md ›
Actions](lowering.md#actions)).

**Tests.** `ld-vm/tests/receiver.rs` builds a stack shaped like Selenitic's (a room
with the five emitters' switches, the way to the receiver, and the receiver with its
arrows, sigma button, source buttons, digits and entry handler) and plays it by key
presses: the receiver's card shows the first source lit, each source's button shows
its own card, the arrows step its angle and go round, the digits follow, the angles are
kept between the sources' cards and set back once the receiver is left; and for each
source, through every stop, the arrows light only within the band around the engine's
angle and both only at the angle itself, with its emitter on, and never with it off or
with only the other emitters on. Unit tests in `receiver.rs` check the stops, the
lights and the digits against the engine's angles. `ld-vm/tests/real_receiver.rs`
(ignored) plays the same on Selenitic from the real disc: it steps every source through
every stop with the emitters off, switches them on with the buttons that set them, and
steps every source round again, each engine angle recognised exactly there.

## Selenitic: the sound lock

**Original.** In front of the door to the age's linking book (card 1139, the door
shut), the sound lock's card (1147) has five sliders (hotspots 0 to 4, controls dragged
up and down: handlers 113 for the mouse held down, 112 for the drag and 114 for its
release, each named by its image switch's variable, 20 to 24) and a button (hotspot 5,
handler 115). Each slider moves along a track of 120 heights cut into ten steps, the
notes, and plays the note under it while it is dragged; let go, it is put in the middle
of its step (the first and last at the track's ends), and the engine keeps that
height in the slider's variable for the whole game, at the top in a new game. The
card's entry (`INIT` 204) puts each slider at its kept height (*likely*). The button
plays each slider's note in turn, lighting it, and compares it with a note held in the
engine; if all five match, it goes to the door shut (1139), at once to the door open
(1140) with a sound and the door's animation, and from there the player goes on to the
book; otherwise its light goes out. Nothing records that the door opened: once the
door open is left, the door is found shut again (*guess*). The clue to the notes is
the five sounds the sound receiver hears ([the sound
receiver](#selenitic-the-sound-receiver)). The puzzle gates the way to the linking
book back to Myst Island. The engine's notes are held by the engine; the disc has them
as plain facts in `ld-myst/src/sound_lock.rs`, and this page does not spell them out.

**State.**

| Variable | Values | Life | Kept by |
|---|---|---|---|
| 20 to 24, the sliders, left to right | the note, 0 (top) to 9 (bottom); 0 at first (the engine keeps the height) | the lock's card and the close-ups of its sliders | saved game |
| 1137, the sliders at their notes | a bit per slider (not the engine's) | as the sliders | — |
| 28, the button's light | constant 0: the disc does not light it | — | engine |

In the data, vars 20 to 24 read as 1, so that each slider's image list draws its knob,
while the engine keeps the height under the same numbers; the disc reads the note it
keeps there and draws the knob at it itself. The game keeps the sliders for the whole
game; as decided for the single-screen dials, the disc keeps them only while play is
on the lock's cards, and sets them back to the top each time play comes to the lock.

**On the disc.** *Redesign.* The lock is a panel of sliders as the rocket's is ([the
rocket](#myst-island-the-rocket)). As decided for combination panels, the lock's card
draws the sliders at rest, at the top, and each slider has a close-up, a copy of the
card that draws only that slider, at its note: ten looks each, the knob drawn where the
engine leaves a slider let go on that note. A slider's hotspot, which covers its whole
track on the disc, shows its close-up on the card or on another close-up; on its own
close-up the upper half of the track steps the slider a note up and the lower half a
note down, stopping at the ends. The ways out of a close-up lead back to the lock's
card. Close-ups are numbered 11471 to 11475 after the card and the slider's place from
1. Read together, the five notes would make the lock's button read 10⁵ combinations,
more than a card is tried in; so each step also keeps, in var 1137, which sliders are
at the engine's notes (in a new game, the one whose note is the top already is), and
the button reads that one number. On the card and on each close-up the button shows
the door open with every slider at its note; otherwise it shows the card it is on
again, as its light goes out. The door open then leads on to the book as in the game,
and nothing new is kept, so coming back finds the door shut, as in the game. The
notes' sounds, the button's light and the door's animation are left for later; until
sound comes, the receiver's clue cannot be heard on the disc, but every combination of
notes can be set and only the engine's opens the door.

The lock and its close-ups are in `ld-myst/src/sound_lock.rs`, which shares the
rocket's slider panel (`rocket::SliderPanel`): the sliders as the control's buttons
named by the slider's variable, the button as buttons in place of its script
(`hotspot_buttons`), handlers 204 and 115 as changing nothing, the knob drawn at each
note from the slider's track, and the close-ups as copies of the card made before the
lowering ([lowering.md › Actions](lowering.md#actions)).

**Tests.** `ld-vm/tests/sound_lock.rs` builds a stack shaped like Selenitic's (the door
shut, the lock with its five sliders, button and entry handler, the door open and the
room beyond) and plays it by key presses: a slider's hotspot shows its close-up, where
it steps up and down and stops at both ends, with a look per note; the lock's card
draws the sliders at rest, its ways out lead back from a close-up, and leaving the
lock sets them back; the button stays on its card at the notes play starts at and with
any slider a note off either way, on the card and on a close-up, and shows the door
open at the engine's notes, after which the lock is found shut again; and with the
other sliders at their notes, every note of every slider opens the door only at its
own. Unit tests in `sound_lock.rs` check the button over every value of var 1137, that
each slider keeps its bit exactly at its note from the note it starts at, and the
heights the notes are drawn at against the engine's steps.
`ld-vm/tests/real_sound_lock.rs` (ignored) plays the same on Selenitic from the real
disc: the close-ups' looks, stepping and the sliders set back once the lock is left,
and every note of every slider tried with the others at theirs, the door opening only
at the engine's notes.

## Selenitic: the maze runner

**Original.** A car on a track carries the player from a station below the sound
lock's door, through a maze underground, to a station on the way to the age's linking
book. From the entry station (card 1010, reached once the [sound
lock](#selenitic-the-sound-lock) is open) the player steps into the car (1182); inside, the
door (1177) is on the right and the cockpit (1191) ahead, by way of 1187.
The engine keeps where the car is as one of 290 positions: one for each of eight
headings at each of 36 places in the maze, and two for the stations at the entry and
the exit, the car starting at the entry. The cockpit has four buttons: forward
(hotspot 4), back (5), left (6) and right (7), each a switch on a light (vars 31, 33
and 32, the two turns sharing one) that runs handler 100 with the move as its variable
word (0 forward, 1 left, 2 right, 3 back) when lit, and only buzzes when not. A move
looks the new position up in a table the engine holds, plays a movie of the move in
the window, turns the compass and, after a move forward or back, plays a sound that
hints at the way (*likely*). Turning left or right stays at the place and steps the
heading round its eight; forward goes along the track to the place it leads to, and
some headings have no way forward (the engine's table also lists a way forward at
heading 6 of eight places, to heading 0 of the same place, but the forward light is off
there and no movie goes with it, so the game never takes it); back goes to the place the car came from, whatever
the heading. At the entry the car only goes forward into the maze, and at the exit only
back. The window (hotspot 1, var 7) shows the entry's door, the exit's, the track
ahead with a red light where there is no way forward (*guess*), or the track going on;
the compass (hotspot 9, var 25) shows the heading, none at the stations; vars 31 to 33
light the buttons where the move leads somewhere. A fifth button (hotspot 8, handler 101) plays the hint sound
again. The cockpit's entry (`INIT` 200 to 202, 205 and 206) only notes its parts. The
door's button (hotspot 0 of 1177, handler 110) opens the door onto the entry station
(1179) at the entry and onto the exit station (1180) at the exit, and does nothing
elsewhere; its script then sets var 30, which changes the door's picture inside the
car (*observed*). From 1180 the player steps out to the exit station (1061), and
coming back in there (1060) finds the car where it was left. The maze gates the way to
the age's linking book back to Myst Island (1076). The table is held by the engine; the disc
has it as plain facts in `ld-myst/src/maze.rs`, as each place's ways forward and its
way back, and this page does not spell out the route.

**State.**

| Variable | Values | Life | Kept by |
|---|---|---|---|
| 1100, the car's position | 290: a place times 8 plus the heading, 288 the entry and 289 the exit; 288 at first | the visit (the age's state) | engine (not saved) |
| 7, the window | 4, computed from the position | — | computed by the engine |
| 25, the compass | 9: the heading, 8 at the stations; computed from the position | — | computed by the engine |
| 31 to 33, the forward, turning and back lights | 0, 1, computed from the position: whether the move leads elsewhere | — | computed by the engine |
| 30, the door's picture inside the car | 0, 1 | the visit | engine |
| 27, the hint button's light | constant 0: the disc does not light it | — | engine |

The engine keeps the heading in its own variable (read as var 25); on the disc it is
part of the position, as the table numbers them, so the compass is computed from it.

**On the disc.** *Redesign*, though it keeps every position and move. The cockpit is
one scene with a look for each position: the window, the compass and the buttons' lights
drawn as the engine computes them, and a button for each move that leads somewhere from
there, which shows the cockpit again at the position the engine's table gives. A turn
is a step of the position (the same step from every heading but the one that goes
round), so each turn is two buttons in all; each move forward or back is a button for
each position it is made to, so the scene has more buttons than a menu holds (36), but
each look shows at most four of them, and the compiler takes a scene so as long as no
look shows more than a menu holds. The cockpit takes 290 menus, one per position,
within one titleset. A move the game refuses (a dark button) gives no button, as the
game's buzz changes nothing. The door's button goes to the door open at the entry or
the exit and sets var 30 as the script does; elsewhere it only sets var 30, as in the
game. The position is the age's state, reset when the age is entered, which the
original also does not save.

Each move plays its movies in the window as the engine does (`ld-myst/src/maze.rs`,
from the engine's own code): a turn its own (`left` or `right`, then whether the
forward light is on before and after); a move forward its passage's way forward
(`forw`, the passage's letter, then the light at the arrival); from the exit `backe1`;
and any other move back first turns the car a step at a time, the shorter way round
(right when both are as short), to face the heading it had on coming in along the
passage back leads along, then plays that passage's way back (`back`, its letter, the
light). The engine's table plays 33 of the 36 movies (never `backf1`, `backl1` or
`backr1`). The movies play over the cockpit's own picture, the window dark and the
compass blank as the engine leaves them while the car moves; each is one clip on the
disc, however many moves play it, since every chain of a titleset that plays a clip
the same way shares its video ([authoring.md](authoring.md)). After a move forward or
back the engine plays the hint sound of the place arrived at (21 of the 36 places have
one, the `MSND` resources 1191 to 8191 of eight sounds), and the disc plays it held over
the cockpit's look there; the hint button (hotspot 8) plays it again over the look
shown, where the place has one. The buttons of the moves and the hint are copied for
each position, so a copy's condition names only its position.

Every position the game lets the car reach is reached by the same moves, and no other
move is added, so the exit is reached from the entry only by the maze's route; and the
door opens only at the two stations, as in the game.

The table and its formulas are in `ld-myst/src/maze.rs`: handler 100 as the move's
cases over the position, 110 as the door's two cases, 101 and the entry's handlers as
changing nothing, and vars 7, 25 and 31 to 33 as formulas over the position (`state.rs`)
([lowering.md › Actions](lowering.md#actions)).

**Tests.** `ld-vm/tests/maze.rs` builds a stack shaped like Selenitic's (the entry
station, the inside of the car, the cockpit with its window, four moves, hint button,
compass and entry handlers, the door with its button, the door open at both stations,
and the exit station) and plays it by key presses: the cockpit's buttons reach all 290
positions from the entry, turning stays at a place and goes round its headings, back
always leads somewhere and forward only where the track goes; the fewest moves from the
entry to the exit, played from the start, end at the exit, whose door opens onto the
exit station, which walking alone never reaches; the door opens at the entry and the
exit only; the cockpit has a menu for each position, each with a few buttons; and
every move plays its movies, 33 clips in all. Unit tests in `maze.rs` check the table:
every position reached from the entry, the exit only from the last place, turns going
round, and each move's cases making the table's move once; and the movies: every move
that leads somewhere plays some, the engine's 33 among them, and a move forward or back
ends on the arrival's hint sound. `ld-myst/tests/real_one_shots.rs` (ignored) checks
that the real cockpit plays those 33. `ld-vm/tests/real_maze.rs` (ignored) plays the same on Selenitic from the
real disc: from the arrival, through the sound lock opened at the engine's notes, to
the cockpit, whose 290 menus and buttons reach every position, turning, forward and
back behaving as above; only the door's button leads to the door open at the exit, the
door does nothing away from the stations, and the fewest moves from the entry to the
exit, played out, lead to the station beyond.

## Stoneship: the pump and the lighthouse

**Original.** A pump on the rocks (card 2185) drains one part of the island at a time:
its three buttons (hotspots 0 to 2, switches on vars 0 to 2) drain the lighthouse, the
tunnels to the brothers' rooms and the tunnel to the ship's cabin. The engine keeps
which part is drained, or none, as one value, which vars 0 to 2 read (1 while their
part is drained); a button's step (opcode 0) drains its part, flooding the one drained
before, or floods it again if it is the part drained (*likely*). Each button also shuts
the tunnels' side doors (var 15 set to 0), which, with the power failed, turns the
power off ([the generator](#stoneship-the-generator-and-the-compass-rose)); handler 100
only draws the button that was in as released. A flooded part's way is shut: the
lighthouse's lower floor (from 2176 and 2127), the tunnels to the brothers' rooms (from
2039, 2048, 2231 and 2269) and the tunnel to the ship's cabin (from 2033) (*observed*).

In the drained lighthouse, a valve at the foot of the chest (card 2132, hotspot 0)
opens and shuts (var 6), handler 117 playing its movie; opening it lets the water out of
the chest (var 10, which the engine's step only clears). With the lighthouse flooded,
the valve shut and no water in it, the chest floats (var 3; the lighthouse's picture,
var 4, is 2), and from the stairs (card 2138, reached from 2127 while the lighthouse is
flooded) its lid opens (hotspot 0, var 7 set to 1, which the card's entry, handler
207, clears) and the key in it (hotspot 5, var 11) is taken or put back. The key's place
(var 8) is the chest, held, or put down: a held key falls down the lighthouse's stairs
(card 2126, handler 118) and is picked up again or put down at their foot (2154,
hotspot 2). The trapdoor at the stairs' top (2143) is locked (var 5 = 2); with the key
held its lock (hotspot 0, a switch on var 12) unlocks it, the key left in the lock
(var 8 = 2) and the trapdoor shut (0, handler 119 playing the lock's movie); the
trapdoor (hotspot 2) then opens (1), and open leads up to the lighthouse's top and the
generator (2163, 2161), where it is shut and opened again (2163, hotspots 0 and 1)
(*observed*: the scripts; *likely*: the engine's steps and the computed values).

**State.**

| Variable | Values | Life | Kept by |
|---|---|---|---|
| 1100, the part drained | 4: none, the ship's cabin's tunnel, the brothers' tunnels, the lighthouse; none at first | the age: reset on entering it (as decided) | engine |
| 0 to 2, the pump's buttons | 0, 1: their part drained | — | computed from 1100 |
| 3, the chest floating; 4, the lighthouse's picture | 2; 3: flooded, drained, the chest floating | — | computed from 1100, 6 and 10 |
| 5, the trapdoor | 3: shut, open, locked; locked at first | the age | saved game |
| 6, the valve open | 0, 1 | the age | saved game |
| 7, the chest open | 0, 1 | the card | saved game |
| 8, the key | 3: in the chest, held, put down | the age | saved game |
| 10, the chest's water | 0, 1; full at first | the age | saved game |
| 11, the key's picture; 12, the trapdoor can be unlocked | 4: the chest shut, the key held, put down, or in the open chest; 2 | — | computed from 7 and 8; 5 and 8 |

**On the disc.** *Direct*: the same buttons and rules. A pump button's step is two
buttons on its rectangle, one draining its part while another or none is drained and
one flooding it while it is drained; the chest's water only clears; the key's steps
take it from the chest and put it back (with the chest open), and pick it up where it
was put down and put it down where it is held; the key falls down the stairs while it
is held. The computed variables are read through their formulas wherever a card reads
them. The movies (the valve, the trapdoor's lock) and the pump's drawing are left for
later. The steps and formulas are in `ld-myst/src/pump.rs` (`toggle_cases` and
`handler_cases` in `actions.rs`, the formulas in `state.rs`).

**Tests.** The pump and the lighthouse are played from the real disc on the way to the
generator, in `ld-vm/tests/real_power.rs`
([below](#stoneship-the-generator-and-the-compass-rose)); unit tests in `pump.rs` check
the formulas.

## Stoneship: the generator and the compass rose

**Original.** At the lighthouse's top the generator's handle (card 2161, hotspot 0, a
control with handlers 108, 109 and 110) charges a battery while it is held, more the
longer it is held, up to about ten minutes of power (*likely*). Let go with any charge,
the power comes on (var 14 = 1) and the battery runs down in real time; once it is
empty the power goes off (0), or fails (2) if a side door in the tunnels was left open
(*likely*). The battery (card 2160) shows a light, green with enough charge left and red
otherwise (var 31), and a gauge that its entry handlers 202 and 204 size from the charge
left. With the power on the tunnels to the brothers' rooms are lit (var 13), and their
side doors (cards 2247, 2251, 2285 and 2289, hotspot 1, switches on var 33) open (var
15, handler 120 playing the door's movie): the one on 2289 leads on towards the compass
rose. With the power off they stay dark and shut. The compass rose (card 2111, zoomed
into from 2113 and 2314) has 32 buttons (hotspots 0 to 31), switches on the power that,
while it is on, call handler 116 with an argument that marks the right one: the right
one lights the ship's chamber (var 16), any other makes the power fail, empties the
battery and darkens the chamber. With the power off or failed a button only makes a
sound. While the power has failed the tunnels flash dark with an alarm (handlers 203,
205 and 206). The chamber's light opens the way home: in the ship's cabin (card 2081)
the way on to the Myst book on the table (hotspot 0, a switch on var 16, opcode 22 to
card 2080) is there only while it is lit; it also lights the stairs down to the cabin
(cards 2059 to 2086), the brothers' rooms' doors (var 19), the cabin's door (var 36)
and the tunnel to the compass rose (var 30). Entering the age sets the power off (or
failed, with a side door open) and the light off (*observed*: the scripts and the
handlers' arguments; *likely*: the battery's timing). The right button is in the data,
as each button's argument.

**State.**

| Variable | Values | Life | Kept by |
|---|---|---|---|
| 14, the power | 3: off, on, failed; off at first | the visit, reset on entering the age | engine |
| the battery's charge and its run-down time | about ten minutes, in time | the visit | engine; not kept on the disc |
| 15, a side door open | 0, 1 | the age | saved game |
| 16, the ship's chamber lit | 0, 1 | the visit | saved game |
| 13, the tunnels' picture; 19, a room's door; 30, the compass rose's tunnel; 31, the battery's light; 33, a side door's picture; 36, the ship's cabin's door | 4; 3; 3; 2; 3; 3 | — | computed from 14, 1100, 18, 16 and 15, and 36 from the cabin door's card's scratch value (105), which its script sets as it opens the door, and 16 |

The disc keeps the power in 2 bits and the light in one, the age's own state, which is
reset whenever the age is entered, as decided for every age but Myst Island; the
battery takes none.

**On the disc.** *Redesign.* The handle is one button, shown while the power is off or
failed, that charges the battery fully: the power comes on, as the handle turns once
(its movie, `generatr`, as a clip). Nothing times it, so the
battery never runs down, and the power ends only by a game event: a wrong button of the
compass rose makes it fail, as in the game, and shutting the side doors at the pump then
turns it off, as there. It does not end after a fixed number of moves: that would need a
counter in the registers, and running down in the game only means charging again. The
battery's light is green exactly while the power is on (var 31); its gauge, which showed
the charge left, is not drawn. The compass rose's buttons are the game's: while the power
is on each sets what handler 116 sets for its argument, the light for the right one and
the power failed with the light off for the others; while the power is off or failed a
button has no button on the disc, as in the game it only makes a sound. Opcode 22, the
cabin's way on to the book, goes to the hotspot's destination
([formats/scripts.md](formats/scripts.md#opcodes)). The movies and the tunnels' alarm
are left for later (Phase 4); until then a failed power shows the tunnels dark.

Every state of the power the game reaches is reached by the same buttons (on at the
handle, failed at a wrong button, off at the pump with it failed), and the power and the
light gate the same things: the side doors, the compass rose and the way to the book. No
new way opens: the power comes on only at the handle, and the chamber lights only at the
right button with the power on.

The handle's button, handler 116's cases, the side doors shutting (`set_cases` in
`actions.rs`) and the formulas of vars 13, 19, 30, 31, 33 and 36 are in
`ld-myst/src/power.rs` (var 36 read on its card, as the scratch value it reads is the
card's own); the battery's and the alarm's handlers change nothing the disc
keeps ([lowering.md › Actions](lowering.md#actions)).

**Tests.** `ld-vm/tests/power.rs` builds a stack shaped like Stoneship's (the arrival,
the generator with its handle, the battery with its light, the pump with one button, a
tunnel's side door, the compass rose's tunnel and the compass rose with its 32 buttons
and its light, the ship's cabin and the book on its table) and plays it by key presses:
without power the side door stays shut and the compass rose out of reach; the handle
turns the power on, the battery's light changes, and the power stays on as play goes
on; with it on the side door opens and the compass rose's 32 buttons work: the right one
lights the chamber, which opens the way to the book, and a wrong one makes the power
fail, after which no button works and the way to the book is shut, until the handle is
used again; and the pump's button turns a failed power off. `ld-vm/tests/real_power.rs`
(ignored) plays Stoneship from the real disc: from the arrival the pump drains the
lighthouse, the chest is emptied and floats, its key unlocks the trapdoor, and the
handle at the top turns the power on; the tunnels drained, the side door opens and the
compass rose's 32 buttons work, a wrong one making the power fail and leaving none,
and, charged again, the right one lights the chamber; the cabin's way on to the book is
there only then, and leads to the linking book back to Myst Island; and the compass rose
has a few looks.

## Stoneship: the chests of drawers

**Original.** Sirrus's room (card 2197) and Achenar's (card 2004) each have a chest of
drawers: six for Sirrus, seven for Achenar. A click on a drawer sets which drawer is
open (var 21, 0 none) and calls handler 103 (Sirrus) or 111 (Achenar), which slides the
drawer open, drawing the image list of a hotspot that is not drawn otherwise, the
handler's first argument; handler 125 first shuts the drawer open, if any. A click on
the open drawer slides it shut (handler 104), and var 21 goes back to 0. Sirrus's
bottom drawer holds the red page ([the ages' pages](#the-ages-pages)); Achenar's holds a
torn note (var 34, the note's drawer shut), whose close-up leads back to the chest, its entry (`INIT` 209)
showing the bottom drawer open again (*observed*: the scripts; *likely*: the handlers).
The drawers gate the red page.

**State.**

| Variable | Values | Life | Kept by |
|---|---|---|---|
| 21, the drawer open | 0 none, 1 to 7 the drawer, top first | the card | engine |
| 35, Sirrus's bottom drawer | 0 open without the page, 1 open with it, 2 shut: computed from 21 and the page | — | — |

**On the disc.** *Direct.* Each drawer's button sets var 21 as the drawer's script
does, the handlers shut the drawer open as in the game, and the card draws the open
drawer's image list while var 21 names it: one look for the chest shut and one for each
drawer open. Sirrus's bottom drawer is drawn by var 35, with the page or without it.
The sliding movies are left for later. Every drawer opens and shuts as in the game, so
the red page and the torn note are reached as they are there.

The drawers' handlers are lowered in `ld-myst/src/drawers.rs`, which also finds, from
each drawer's script, the image list that draws it open; `lower_state.rs` adds it to
the card's looks ([lowering.md › Actions](lowering.md#actions)).

**Tests.** The lowering's unit tests in `drawers.rs` read the scripts; the real disc's
red page is taken from the open bottom drawer in `ld-vm/tests/real_pages.rs` (ignored).

## D'ni: the ending with Atrus

**Original.** D'ni is one room, where Atrus sits writing at his desk (card 5014). Its
`INIT` (handler 200) starts his scene, which decides the ending the first time the room
is entered: with the white page held he looks up and asks for it (the ending, var 106,
becomes 1), and his movie loops on him holding out his hand; with anything else held,
or nothing, he finds the player came without the page (3, the bad ending) and goes back
to writing. Once decided, the ending does not change on entering again. While he asks,
his hand (hotspot 1, handler 101) takes the page, but only once his movie has reached
the point where he holds it out: the page is then no longer held, Atrus leaves (2), and
a little over a minute of play later, while the player is in the room, he comes back
(4, the good ending), having put every page in both brothers' books. In the other
states the room shows him writing. The room's picture follows the ending (Atrus reading
before he looks up, asking, the desk empty, writing); four cards across the room show
him at his desk or not (var 0, computed: 1 while he is away), with a movie of him while
he is there. The Myst book on the desk (hotspot 0, a switch on var 1, computed from the
ending: 0 until an ending is decided, 1 after the bad one, 2 after the good one) can be
zoomed into (5013) and opened (5017) after either; the open book's page (hotspot 0, a
switch on var 1) links home to Myst Island's library (opcode 40, age 2) only after the
good ending. Before an ending is decided, or after the bad one, there is no way out of
D'ni. The trapped endings, a fireplace page given to a brother, are Myst Island's (handler
115): the page sends the player to the book's losing card (4739 for the red book, 4741
for the blue), which has no way on; on the disc its one hotspot is a button that shows
it again, and the remote's Title and Menu keys lead on. The `EXIT` handlers 100 and 300 do nothing (*likely*). Card 5038's sound, by var
2, is for later (*observed*: the scripts and the images; *likely*: the handlers, the
order of the ending's values and the wait).

**State.**

| Variable | Values | Life | Kept by |
|---|---|---|---|
| 106, the ending | 5: not decided, Atrus asks, Atrus away, without the page, the good ending | the game | saved game; save codes keep it whole |
| 1000, the page held | 14 | the game | saved game; save codes |
| 1001, 1002, the red and blue books | 128 each | the game | saved game; save codes keep the five age pages |
| Atrus's movie time and the time he left | — | the room | engine; not kept on the disc |
| 0, Atrus gone; 1, the Myst book | 2; 3 | — | computed from 106 |

The disc keeps nothing of its own for the scene: the ending, the page and the books are
the game's progress, which save codes and the pages screen already carry.

**On the disc.** *Redesign.* The scene is a chain of states of the ending, each with
its own picture of the room. Entering the
room decides the ending as the game does: every button into it (from the five cards
that lead there, and back from the book) carries the decision, asking with the white
page held and the bad ending without it, only while the ending is not decided. While
Atrus asks, his hand is a button that gives him the page: the wait for his movie to
reach the hand is dropped. While he is away, the same button stands for the wait:
pressing it brings him back, the good ending, with both books set whole; the remote has
no clock, and a button on the room, rather than a count of moves away from it, lets
the player wait where the game has them wait. With movies, each state change comes at
the end of the clip that shows it: entering the room plays Atrus asking for the page
(to where he holds out his hand) or finding the player came without it, the hand plays
him taking the page and leaving, and the wait his return; while he asks the room loops
him waiting with his hand out, and once he writes, his writing
([lowering.md › Story clips](lowering.md#story-clips)). The game sets the books' six pages; the
disc also sets each book's "complete" bit, which its five age pages imply, so that a
save code gives the same state back. After either ending the hand gives no button. The
Myst book on the desk, its close-up and its link follow var 1 as in the game, so the
link home is offered only after the good ending. The bad ending leaves the player in
D'ni, where the pause menu still offers save codes and a new game.

Each ending the game reaches is reached by the same choice (the page held when entering
the room) and no other: the good ending only through the white page given and the
wait, the bad one only by entering without it, and the link home only after the good
one.

`ld-myst/src/atrus.rs` holds handler 200's and 101's cases and the formulas of vars 0
and 1. The lowering runs an `INIT` entry that changes state under a condition on every
move into its card ([lowering.md › Actions](lowering.md#actions)), and keeps changes to
the game's progress even where no card of the age reads them.

**Tests.** `ld-vm/tests/ending.rs` builds a stack shaped like D'ni (the arrival, the
way to the room, a view across the room by var 0, the room with its picture by the
ending, its `INIT` and `EXIT`, the book on the desk and the hand, the book's close-up
and the open book with its link), lowered with a small Myst Island library to link to,
and plays it by key presses, starting with the white page held, nothing or a red page:
with the white page Atrus asks on entering, still asks after leaving and coming back,
takes the page from the hand's button and is away (gone from the view across the room
too), and the same button brings him back, the good ending, both books whole, after
which the book on the desk links home; without it, entering gives the bad ending, the
book opens but links nowhere and the ending stays; and in every state play reaches, the
endings are those of the page held and the library is reached only after the good
ending. `ld-vm/tests/real_ending.rs` (ignored) plays D'ni and Myst Island from the real
disc, starting at D'ni's arrival: the good ending with the white page, ending at the
library through the Myst book, and the bad ending without it, where the open book has
no link. `ld-vm/tests/real_fireplace.rs` (ignored) reaches D'ni from the island,
through the fireplace and the green book, and plays on to the good ending
([the fireplace](#myst-island-the-fireplace)).

## The ages' pages

**Original.** Every age but D'ni holds a red page and a blue page, which the player
takes back to Myst Island for Sirrus's and Achenar's books. A click on a page (opcode
3, on var 102 for the red page and 103 for the blue in every age) takes it while it is
in its place and puts it back while it is held; one page is held at a time, and taking
one puts back the one held (*observed*: the scripts; *likely*: the engine). The engine
reads whether a page is in its place from the page held (var 1000) and the books
(vars 1001 and 1002), as for the library's pages: it is there unless it is held, in its
book, or the books are gone. Where the pages lie:

| Age | Red page | Blue page |
|---|---|---|
| Selenitic | card 1228, hotspot 0 | card 1155, hotspot 0 |
| Mechanical | card 6201, hotspot 0 | in Achenar's crate (card 6020, hotspot 0) |
| Stoneship | Sirrus's chest of drawers, the bottom drawer (card 2197, hotspot 1) | card 2002, hotspot 0 |
| Channelwood | Sirrus's bed drawer (card 3318, hotspot 1) | Achenar's room, card 3012, hotspot 0 |

Three of the places hide the page under something that opens, and the engine reads the
two together in one value that picks the picture: Sirrus's bed drawer in Channelwood
(var 102: shut, open without the page, open with it), opened by handler 118 (var 18)
and shut by the room's cards' entry (`INIT` 203), with the page and a button that
shuts it there only while it is open; Achenar's crate in Mechanical (var 2: shut with
the page, shut without, open without, open with it, by the crate open, var 3); and
Sirrus's bottom drawer in Stoneship (var 35: open without the page, open with it, or
shut, by the drawer open, var 21) ([the chests of drawers](#stoneship-the-chests-of-drawers)).
Taking a page gates nothing in the age; it gates the brothers' endings on Myst Island.

Beside the pages, a few of the ages' things lead nowhere and keep nothing the game
reads again (*observed*: the scripts): Channelwood's holoprojector in Achenar's room
(card 3012, hotspots 1 to 4, handler 117) picks one of four recordings (var 17) that
its monitor shows; Stoneship's telescope (card 2218, a control, handlers 105 to 107)
looks round the sea, Achenar's hologram (card 2013) is moved by a slider (handlers 113
to 115) and the cloud orbs play a movie while the pointer is over them (handlers 121,
122); Mechanical's bird (card 6027, hotspot 7) sings as its crank is turned (handlers
101 to 103), its three crystals light while the pointer is over them (handlers 127 to
132, vars 20 to 22 from 1100), and each throne's panel opens or shuts the way through it (cards
6220, 6226, 6238; vars 0 and 1, toggled by the panel's script, then handler 100 turns
the way on or off, and the card's entry, `INIT` handler 200, enables it by the panel's
variable).

**State.**

| Variable | Values | Life | Kept by |
|---|---|---|---|
| 1000, the held page | 0 none, 1 to 6 the blue pages and 7 to 12 the red, library first, then Selenitic, Mechanical, Stoneship, Channelwood, the fireplace; 13 the white page | progress | engine |
| 1001, 1002, the red and blue books | bit 0 the library's page, then Selenitic, Mechanical, Stoneship, Channelwood | the game | saved game |
| 102, 103, the red and blue page present | 0, 1: computed from 1000, 1001, 1002 and the books gone | — | — |
| Channelwood 102 | 0 shut, 1 open without the page, 2 open with it: computed, also from 18 | — | — |
| Channelwood 18, the bed drawer open | 0, 1 | Sirrus's room: shut each time play comes to it | engine |
| Mechanical 2 | 0 to 3: computed, also from 3, the crate open | — | — |
| Stoneship 35 | 0 open without the page, 1 open with it, 2 shut: computed, also from 21 | — | — |
| Channelwood 17, the recording | 4 | the age | engine |
| Mechanical 20 to 22, a crystal lit | 0, 1: computed from 1100, the crystal lit while the pointer is over it | — | — |
| Mechanical 0, 1, Achenar's and Sirrus's throne panels open | 0, 1 | the age | saved game |

The pages are the game's progress, which save codes and the pages screen already carry
([the fireplace](#myst-island-the-fireplace)); an age's page needs no state of its own.

**On the disc.** *Direct.* Each page's place is a button while the page is there, which
takes it, and while it is held, which puts it back, as the library's and the fireplace's
pages are; the page held shows on the pages screen and is kept by the save code. The
places hidden under a drawer or the crate are read together with it, so the picture
shows the drawer or crate open with the page, or without it once it is taken, and the
page's button is there only while it can be seen. Sirrus's bed drawer opens by its
button and shuts by the button the data gives it, and is shut again on coming back to
his room, as the room's entry does in the game. The holoprojector's buttons set the
recording, which the monitor's picture shows, and play it; the projector plays the one
chosen as its hologram ([lowering.md › Story clips](lowering.md#story-clips)). The cloud
orbs, the bird's crank (card 6220) and Achenar's hologram's own button play their movies
as clips: each orb spins once, the crank turns once and the bird sings, the hologram
rises or sinks ([lowering.md › One-shot clips](lowering.md#one-shot-clips)). The
telescope's views and the hologram's slider are left for later; the disc gives them no
button (nothing they keep is read again). The crystals are shown unlit (vars 20 to 22 fixed at 0). Each throne's way
through is a button while its panel's variable is set, whether or not the data
enables it, as the throne's entry handler does. Nothing the game lets the player take
is lost: every page is taken and put back where the game allows, and nothing new is
reachable.

The page formulas are in `ld-myst/src/age_pages.rs` (vars 102 and 103, with the three
covers), read as the library's pages are (`state.rs`, `PagePresent`); handlers 117, 118
and 203 are lowered in `actions.rs`, the drawer's hotspots tied to var 18 in
`lower_state.rs` (`ENABLED_WITH`), and the thrones' entry handler 200 as enabling its
target by its variable word ([lowering.md › Actions](lowering.md#actions)).

**Tests.** `ld-vm/tests/pages.rs` builds a small stack for each age with its two pages,
Channelwood's with Sirrus's bed drawer laid out as in the game, and checks that each
page is taken, shown as held on the pages screen and kept by the save code at the age's
arrival, and put back; that the bed drawer's page and its shut button are there only
while the drawer is open. `ld-vm/tests/real_pages.rs` (ignored) does the same on the
real disc for each age, opening Stoneship's bottom drawer and Channelwood's bed drawer
first.
