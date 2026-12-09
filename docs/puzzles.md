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
involved, and what the puzzle gates, with confidence marks.

**State.** The variables it reads and writes ([variables.md](variables.md)): number,
values, life, and which are kept by the engine rather than the saved game.

**On the disc.** *Direct* (the same buttons and rules) or *redesign* (what changes for
the remote, and why nothing the original lets the player reach is lost and nothing
new becomes reachable). Where the lowering puts it ([lowering.md](lowering.md)).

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
switches also matter to the tower rotation, which recognises only the positions whose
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
