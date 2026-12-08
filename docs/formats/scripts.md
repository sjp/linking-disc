# Scripts: `INIT`, `EXIT` and actions inside hotspots

Behaviour beyond "go to card N" is expressed as short lists of actions. Where they are
stored is known; their encoding is mostly not. This page records what has been seen so
far, so that the decoder starts from facts.

Written from our own inspection of the archives on the known disc. *Observed* means it
holds for every resource on that disc; *guess* means it is not yet confirmed. All values
are little-endian 16-bit words.

## Where scripts live

| Place | Count | Run when (*guess*) |
|---|---:|---|
| `INIT` | 166 cards | the card is entered |
| `EXIT` | 36 cards | the card is left |
| `RLST` records with a payload | in 504 cards' hotspot lists | the hotspot is clicked |

*Observed:* `INIT` and `EXIT` resources have the card's own ID and are named by the
last two words of the card's `VIEW` ([cards.md](cards.md)). Most cards have neither.
Plain go-to-card hotspots (kinds 0–4 and 14) need no script at all
([hotspots.md](hotspots.md)).

## Scripts inside hotspot records

Hotspot records of kinds 5 and 6, and the sub-records of switches, hold a script
([hotspots.md](hotspots.md#record-header)): a count, then per entry an opcode, a
variable, an argument count and the arguments. *Observed:* this layout fits every
script inside a hotspot record, so it gives the length of each record exactly. What the
opcodes do is not yet known.

## `INIT` and `EXIT`

| Field | Words |
|---|---|
| count *n* | 1 |
| entries | variable |

*Observed:* *n* is 1 for most (142 of 166 `INIT`, 26 of 36 `EXIT`) and at most 5.
Resources are 10 to 66 bytes. Entries are variable-length: a fixed-size
"opcode, variable, argument count, arguments" layout does **not** fit them. Values in
the low hundreds recur in the position where a variable or handler number would be
expected, and the same short entry appears on many cards of an age (*guess*: calls to
an age-specific handler with a variable number).

## Not yet known

- The entry layout, and so the opcode set.
- Which opcode means "go to card", "play movie", "set variable" or "call age-specific
  handler", and how conditionals are expressed.
- How the scripts inside `RLST` records relate to the `INIT`/`EXIT` entry format.

Much of the game's puzzle behaviour is expected to live in the engine rather than in
these lists, behind handler numbers; that is a Phase 3 concern.
