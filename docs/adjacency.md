# Button adjacency

A DVD remote moves the selection between a menu's buttons with up, down, left and right.
Every button stores the button each arrow key moves to. `ld_compile::layout` chooses
these links, and the button selected when the scene is entered, from the button
rectangles and hints of an IR scene. The result is the same for every video standard:
it is laid out in source pixels, before mapping to the output frame, and so before
buttons are grown to keep enough of them inside the action-safe area
([dvd-limits.md](dvd-limits.md#button-rectangles)).

All arithmetic is on integers and every choice ends in a tie-break on IDs, so the same
scene always gives the same layout.

## Centres

Each button is reduced to the centre of its rectangle after clamping the rectangle to
the still, so a button that reaches outside the still (or covers "everywhere") counts
from the part that is visible. Empty and inside-out rectangles have a centre like any
other. Centres are kept doubled (`left + right`, `top + bottom`) so they stay integers.

## Links

For a button and a direction, the other buttons are measured by how far their centre
lies in that direction (`along`) and how far off to the side (`side`). A button is a
candidate if `along > 0` and `side <= along`: its centre lies within the 90° cone
centred on the direction. The link goes to the candidate with the lowest cost
`along + 2 × side`, then the lowest `along`, then the lowest button ID. With no
candidate the key does nothing (the selection stays). Keys never wrap around the edge
of the screen except through the fix-up below.

## Turns

Left and Right stand for turning, so from a button that is not a turn, Left goes to a
`left` button and Right to a `right` button whenever one lies in that direction, before
any other button is considered:

- Left from a button whose hint is neither `left` nor `right` goes to the `left`
  button with the lowest cost among those whose centre lies to its left (`along > 0`),
  inside the cone or not; ties go to the lower `along`, then the lower ID. Right does
  the same with `right` buttons.
- With no such turn, and for every key pressed on a turn button, the link is laid out
  as above. So from the turn-right strip, Left goes back to the nearest button rather
  than across the card to the turn-left strip.
- Up and Down never look at hints.

Buttons between the default button and a turn strip, such as a `use` button next to a
door, are then reached with Up, Down, or the arrow back from the turn.

## Default button

The default button is the `forward` button whose centre is nearest the centre of the
still (squared distance, then lowest ID). A scene with no `forward` button uses the
nearest button of any kind.

## Fix-up: every button reachable from every other

The heuristic can leave islands, for example buttons that share a centre and so lie in
no direction from each other. The layout then adds links until every button can be
reached from every other (the link graph is strongly connected), which implies that
every button can be reached from the default button:

1. While some button cannot be reached from the default button, link a reached button
   to an unreached one.
2. Then, while some button cannot get back to the default button, link such a button to
   one that can.

Each new link joins at least one more button. It uses a free direction (one with no
link) if there is one, picking the cheapest candidate: first those in the direction's
cone, then those with `along > 0`, then any; within each, by cost, then the button it
starts from, the direction (up, down, left, right) and the button it goes to.

If every direction of the buttons a link could start from is taken, it replaces a link
instead, one that is not overridden and not on the breadth-first search tree from the
default button (buttons in the order reached, links in direction order), so nothing
already reached is lost. A closed set of `n` buttons with every direction taken has
`4n` links, of which the search tree uses fewer than `n`, so such a link always exists
unless overrides take them all. Only then is the layout an error.

## Overrides

Where the heuristic gives a poor result, a scene can be adjusted by hand. Overrides for
one stack live in a committed JSON file, `overrides/adjacency/<stack>.json`, read by
`AdjacencyOverrides::from_json` and applied by `ld_compile::layout_disc`. The file is
optional; with none, every scene is laid out by the heuristic.

```json
{
  "scenes": {
    "4134": {
      "default": 2,
      "links": {
        "0": { "right": 2 },
        "2": { "left": 0, "up": 5 }
      }
    },
    "4135": {
      "default": 1
    }
  }
}
```

- `scenes` (required): overrides by scene ID, written as a string. For a Myst stack
  the scene ID is the card ID ([lowering.md](lowering.md#scenes)).
- `default` (optional): the ID of the button selected on entry.
- `links` (optional): by the ID of the button the link starts from, an object with any
  of `up`, `down`, `left` and `right`, each the ID of the button that key moves to. A
  direction left out is laid out by the heuristic; there is no way to force a key to
  do nothing.

The file holds only IDs, no game content. Unknown fields are an error when the file is
read, and a scene ID that is not on the disc, or a button ID that is not in its scene,
is an error when it is applied. Overridden links are never changed by the fix-up; the
other links of the scene, and the fix-up, are worked out around them.

## Myst Island

The 240 scenes and 813 buttons of Myst Island lay out with no overrides into 1358
links, by the ignored test `ld-compile/tests/real_layout.rs`. The default button is a
`forward` button in 211 scenes.

Of the 182 scenes with a `left` button, Left from the default button selects one in 174
(142 before turns were preferred); in the other 8 the default button is the turn
itself, in scenes of only two turn buttons. Of the 184 with a `right` button, Right
selects one in 174 (132 before), and the default is the turn in the other 10. In the
lowering with state, buttons that change state and stay on their scene no longer take
a turn's arrow from the default button in any scene (9 before).
