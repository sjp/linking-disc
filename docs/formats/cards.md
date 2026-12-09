# Cards: `VIEW`

Each card (one screen the player can stand at) is a `VIEW` resource whose ID is the
card ID. The card names its image(s) and sound, and the IDs of its other per-card
resources. 1,331 cards on the disc; per-age counts are in
[inventory.md](../inventory.md#per-age).

Written from our own inspection of the archives on the known disc. *Observed* means it
holds for every card on that disc; *guess* means it is not yet confirmed. Fields whose
meaning is not known are kept as they are by the parser (`ld_mohawk::Card`).

## Encoding

A sequence of little-endian 16-bit words; *observed* lengths are even, 18 to 354 bytes.
Several fields are variable-length, so later fields have no fixed offset: the card
must be read from the start, field by field. Values `0xFFFF`, `0xFFFE`, `0xFFFD` and
`0xFFFC` are used as markers rather than IDs in the sound field.

## Layout

In order:

| Field | Words | What is known |
|---|---|---|
| unknown | 1 | 0 or 1. Meaning unknown. |
| image mode | 1 | The number of conditional image blocks: 0, one image ID follows; *n*, *n* blocks follow (*likely*). *Observed:* only 0 or 1 (153 cards use 1). |
| image | 1, or 2 + *n* | Mode 0: the image ID. Mode 1: a game variable, a count *n*, then *n* image IDs; the variable's value *v* picks image *v*, from 0 (*likely*, see below). |
| sound | 1 or more | One sound action, or a conditional sound block (below). |
| resource list | 1 + … | A count, then that many entries (below). |
| hotspot list | 1 | The ID of the card's `RLST`, or 0. |
| cursor list | 1 | The ID of the card's `HINT`, or 0. |
| open script | 1 | The ID of the card's `INIT`, or 0. |
| close script | 1 | The ID of the card's `EXIT`, or 0. |
| padding | 0 or more | Zero words. *Observed:* one card (`mechan.dat` 6025) has one; no other card has any. |

### Sound

A sound action is one of:

| First word | Words | Cards (top level) | What is known |
|---|---|---|---|
| `0xFFFF` | 1 | 682 | No sound named (*guess*: whatever is playing carries on). |
| `0xFFFE` | 2 | 340 | Marker and one more word (*guess*: a new volume for the sound that is playing). |
| `0xFFFD` | 1 | 16 | Marker alone (*guess*: stop the sound). |
| any other | 2 | 175 | The ID of an `MSND` (107) or `MJMP` (68) in the same archive, then one more word (*guess*: volume; values such as `0x9000` and `0xA000`). |

`0xFFFC` (118 cards) starts a conditional sound block instead: a game variable, a count
*n*, then *n* sound actions as above; the variable's value *v* picks action *v*, from 0 (*likely*,
see below). A block never holds another `0xFFFC`.

### Resource list

Each entry starts with a kind word; the kind gives its length:

| Kind | Words | Entries | What is known |
|---|---|---|---|
| 1 | 2 | 1,082 | Kind, ID of a `PICT` or `WDIB` in the same archive. |
| 2 | 2 | 579 | Kind, ID of an `MSND` or `MJMP` in the same archive (3 IDs name neither). |
| 3 | 4 + *n* | 44 | Kind, a game variable, a count *n*, an element kind, then *n* IDs. The element kind is 1 (images, 43 entries) or 2 (sounds, 1); The variable's value *v* picks ID *v*, from 0 (*likely*); `0xFFFF` appears among the IDs (*likely*: nothing for that value). |
| 4 | 2 | 151 | Kind, ID of a `PICT`. |
| 5 | 2 | 49 | Kind, ID of an `MSND`. |

*Guess:* the entries list the images and sounds the card's scripts may use, so they can
be loaded ahead. What tells kind 4 from kind 1, and kind 5 from kind 2, is not known.
No other kinds occur.

Facts behind the tables:

- *Observed:* every non-zero `RLST`, `HINT`, `INIT` and `EXIT` ID names an existing
  resource of that type, and is always the card's own ID. The `RLST` word is never 0,
  and no card has a resource of those four types with its ID that its card does not
  name. (Reading only the last four words of the card, rather than reading forward,
  gets the padded card wrong.)
- In mode 0 the image ID names a `PICT` in the same archive for 1,172 cards and a
  `WDIB` for 6; it equals the card ID for most cards (1,166 of 1,331).
- Card IDs are grouped by age, one block of thousands per age.

## How a value picks an entry

In every conditional block (image, sound, resource-list kind 3) the variable's value is
the position of the entry, from 0: no offset and no default (*likely*: the engine's
behaviour as ScummVM re-implements it, and the data agrees). A value past the last
entry picks nothing: no image from that block, the sound left as it is (*likely*).
*Observed:* every conditional block on the disc has at least as many entries as its
variable has values in the [variable catalogue](../variables.md#catalogue), so the case
never arises. With several image blocks (none on the disc) the last one whose value is
in range would win (*guess*). The same rule holds for switches and cursors
([variables.md](../variables.md#how-a-value-picks)).

## Not yet known

- The meaning of the first word and of the extra sound words.
- What tells resource-list kinds 4 and 5 from kinds 1 and 2.
