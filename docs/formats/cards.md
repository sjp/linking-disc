# Cards: `VIEW`

Each card (one screen the player can stand at) is a `VIEW` resource whose ID is the
card ID. The card names its image(s) and sound, and the IDs of its other per-card
resources. 1,331 cards on the disc; per-age counts are in
[inventory.md](../inventory.md#per-age).

Written from our own inspection of the archives on the known disc. *Observed* means it
holds for every card on that disc; *guess* means it is not yet confirmed. The layout
below is partial: a parser should keep every field it does not understand.

## Encoding

A sequence of little-endian 16-bit words; *observed* lengths are even, 18 to 354 bytes.
Several fields are variable-length, so later fields have no fixed offset. Values
`0xFFFF`, `0xFFFE`, `0xFFFD` and `0xFFFC` are used as markers rather than IDs.

## Layout

In order:

| Field | Words | What is known |
|---|---|---|
| flags A | 1 | 0 or 1. Meaning unknown. |
| image mode | 1 | 0: one image ID follows. 1: a conditional image block follows. *Observed:* only 0 or 1 (153 cards use 1). |
| image | 1, or 2 + *n* | Mode 0: the image ID. Mode 1: a game variable, a count *n*, then *n* image IDs; the variable's value picks the image (*guess*). |
| sound | 1 or more | `0xFFFF`: no sound (635 cards). An `MSND` ID followed by one more word (*guess*: volume or flags). `0xFFFE`, `0xFFFD`, `0xFFFC`: other forms with extra words; `0xFFFC` is followed by a variable and a count, like the conditional image block (*guess*: conditional sound). |
| resource list | 1 + … | A count, then that many entries, each starting with a kind word. Kinds 1 and 2 are two words: kind, ID. Kind 1 IDs name images (*guess*: images a script can draw on this card); kind 2 IDs are not resources in the same archive. Other kinds are longer and not yet decoded. |
| hotspot list | 1 | The ID of the card's `RLST`. |
| cursor list | 1 | The ID of the card's `HINT`, or 0. |
| open script | 1 | The ID of the card's `INIT`, or 0. |
| close script | 1 | The ID of the card's `EXIT`, or 0. |

Facts behind the table:

- *Observed:* the last four words are always the IDs of the card's `RLST`, `HINT`,
  `INIT` and `EXIT` (0 when there is none), and a non-zero one is always the card's own
  ID. The `RLST` word is never 0. One card has a `HINT` resource but 0 in that word.
- In mode 0 the image ID equals the card ID for most cards (1,166 of 1,331). It names a
  `PICT` in the same archive for 1,172 cards and a `WDIB` for 6; the rest are cards
  using mode 1, or images in another form not yet traced.
- Card IDs are grouped by age, one block of thousands per age.

## Not yet known

- The meaning of flags A and of the extra sound words.
- The longer resource-list entry kinds, and what kind 2 IDs refer to.
- How a variable's value maps to an index in a conditional block (directly, or with
  an offset or a default).
