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
| Scenes | 239 |
| Dead ends left out | 1 (card 4143) |
| Buttons | 799 |
| Most buttons on one scene | 8 |
| Distinct stills | 236 |
| Hotspots of the scenes with no button: `action` | 175 |
| … `unknown` | 161 |
| … `conditional` (no edge) | 17 |
| … `navigation` (leading to the dead end) | 6 |

The disc is valid. Card 4143 is where the start card's hotspot 5 leads. Every hotspot
that leaves it runs age handler 198 before going to its card, so all are `Action`
hotspots and it has no buttons. Leaving it out removes the six buttons that lead to it,
from cards 4022, 4134, 4149 (two), 4520 and 4717; every other reachable card stays
reachable. What handler 198 does is not known; if it turns out to change no state that
the walkthrough needs, these hotspots can become navigation and 4143 a scene.

Stills are 544×333 (218 scenes), 544×332 (20) and 545×334 (1). Button hints: 338
`forward`, 184 `right`, 182 `left`, 95 `other`.
