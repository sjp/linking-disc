# Navigation graph

`ld_myst::NavGraph` says, for one stack, which card clicking each hotspot leads to. It
is what the walkthrough prototype is built from, so it ignores game state: every
variable is taken as 0. `linking-disc debug nav-graph --stack <archive>` writes it to
`work/debug/nav-graph/` as JSON and as a Graphviz `dot` file.

It is built on `ld_myst::Stack`, which reads every card of an archive with its hotspots
(`RLST`), cursors (`HINT`), decoded hotspot actions and `INIT`/`EXIT` scripts
([formats/cards.md](formats/cards.md), [formats/hotspots.md](formats/hotspots.md),
[formats/scripts.md](formats/scripts.md)).

## Nodes and edges

Every card of the stack is a node. An edge is "clicking hotspot *i* of card *A*, under
cursor *c*, goes to card *B*". The cursor is the one the card's `HINT` gives the hotspot
(the first of a conditional entry's cursors), or none if it has no entry. A hotspot
has at most one edge; there is one for every *navigation* hotspot and for every
*conditional* hotspot whose default branch goes to a card.

What runs when a hotspot is clicked, with every variable at 0:

- plain kinds (0–4 and 14): go to the record's destination;
- a script or movie record (kinds 5 and 6): its script;
- a switch (kinds 7 and 8): its first branch, the one for value 0.

The card is the first card change of those entries (`ScriptEntry::card_change`):

| Target | Card |
|---|---|
| the record's destination | the destination |
| a card | that card |
| the destination or a card, by a variable | the destination (the variable is 0) |
| the remembered card (zoom out) | the card that zooms in to this one |

For a zoom out, the cards that can be remembered are those with a zoom-in entry (17) to
the card, in any hotspot of the stack. If there are several, the lowest is used and the
edge is conditional.

## Hotspot classes

Each hotspot gets one class, decided in this order:

| Class | When |
|---|---|
| `Unknown` | the payload does not decode |
| `Action` | kinds 10–13 (draggable controls and handler pairs, whose behaviour is in the engine's handlers), or the default entries change state: set or toggle a variable, take a page, turn hotspots on or off, call an age handler (opcodes 100 and up, except those listed below) or link to another age |
| `Conditional` | the target depends on a variable: a switch on a variable (not `0xFFFF`) whose branches lead to different cards or to none, a "destination or card" entry, or a zoom out with several possible cards. Its edge, if any, is the one for value 0 |
| `Navigation` | it goes to a card of the stack |
| `Unknown` | anything else: a plain record with no destination, a switch with no branches (image switches that only draw), or a script that changes no card and no state |

Action hotspots get no edge, even when their script also changes card: following them
needs the state they set. Card changes to a card the stack does not have would also
give no edge; none occur on the known disc.

### Handlers that change no state

A few age handlers are known to change nothing the walkthrough needs, and calling one
does not make a hotspot an `Action`. The list is a table in `ld_myst` keyed by stack and
handler number; each entry is checked against the game data, and handlers are not
assumed harmless in general.

| Stack | Handler | Where | What it does |
|---|---:|---|---|
| `myst` | 198 | the four hotspots that leave card 4143, the end of the dock by the marker switch, before they go to their card | Shuts the small vault under the dock's marker switch, if it is open |

Handler 198 on Myst Island, from the game data (*likely*): card 4143 is the only card
that calls it, always with the same arguments, a sound and a rectangle among them. The
card's marker switch hotspot toggles variable 4 and calls handler 114 or 113, with the
same sound and rectangle, and the rectangle is that of the card's image switch over the
two pictures of the open vault, around a hotspot that takes a page (variable 41).
Flipping the switch thus opens or shuts the vault, and leaving the card shuts it behind
the player, so that it is never found open on coming back. *Guess*, from how the game
plays: the vault only opens when every marker switch on the island is on, so with every
variable at 0 it stays shut and the handler does nothing. No script entry names a
variable for the vault, so (*guess*) whether it is open is kept by the engine; modelling
it, and the marker switches that open it, is Phase 3 work.

## Start card

The archives do not say where play starts in an age: the intro hands over to Myst
Island through an age-specific handler (*guess*: handler 201, in the `INIT` script of
`intro.dat` card 3), and links between ages go through handlers too. Start cards are
therefore a table in `ld_myst::start_card`.

| Stack | Start | How it was found |
|---|---:|---|
| `myst` | 4134 | Of the decoded card images, its image is the view along the dock towards the island that the game opens on |

Other stacks have no known start yet; the debug command takes one with `--start`.

## Reachability

The reachable cards are those reached from the start card along the edges, the start
included. As conditional edges take the default branch and action hotspots have none,
this is what can be walked to with no game state, not what the game can reach.

## Myst Island

From card 4134, by the ignored test `ld-myst/tests/real_nav.rs`:

| | Count |
|---|---:|
| Cards | 309 |
| Hotspots | 1,423 |
| Edges | 1,000, of which 8 conditional |
| Reachable cards | 240 |
| Unreachable cards | 69 |
| `Navigation` hotspots | 992 |
| `Conditional` hotspots | 25, of which 17 have no edge |
| `Action` hotspots | 207 |
| `Unknown` hotspots | 199, of which 133 of kind 8 |

The most edges from one reachable card is 8, well under the 36 buttons of a DVD menu.
11 action hotspots have a card change in one of their scripts.
