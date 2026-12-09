# Hotspots: `RLST`, `HINT`, cursors and `CLRC`

A card's clickable areas are its **hotspots**. They are stored per card, keyed by the
card ID: the `RLST` resource lists the hotspots and what clicking them does, and the
`HINT` resource gives the cursor shown over each one. Despite its name (*resource
list*), `RLST` is the hotspot list. `ld_mohawk::HotspotList`, `CursorList` and
`HotPoint` parse the three resources.

Written from our own inspection of the archives on the known disc. *Observed* means it
holds for every resource on that disc; *guess* means it is not yet confirmed. All values
are little-endian 16-bit words; rectangle coordinates are signed.

## `RLST`: hotspot list

Every card has one (1,331 on the disc, with the same IDs as `VIEW`).

| Field | Words |
|---|---|
| count *n* | 1 |
| *n* hotspot records | variable |

*Observed:* one list (`myst` 4684) has a further complete 7-word record after the *n*
counted ones; every other list ends with its last counted record. The parser keeps such
words as `trailing`.

### Record header

Every record starts with the same seven words:

| Word | Field |
|---|---|
| 0 | kind: what the hotspot does, and so the layout of the rest |
| 1 | flags |
| 2–5 | rectangle: left, top, right, bottom, in source pixels |
| 6 | destination: a card ID, or 0 for none (but see kind 13) |

The words that follow (the *payload*) depend on the kind. The parser keeps the payload
as raw words and only works out its length; `Hotspot::action` decodes it, as described
in [scripts.md](scripts.md).

| Kind | Records | Payload |
|---|---:|---|
| 0, 1, 2, 3, 4, 14 | 4,315 | none: plain go-to-card hotspots |
| 5 | 338 | a script |
| 6 | 62 | a script, a movie path, 7 words |
| 7 | 179 | a switch: a variable, a count *m*, *m* sub-records |
| 8 | 461 | a switch, then an image list |
| 10 | 14 | as kind 11, then 1 word |
| 11 | 60 | a switch, an image list, 10 words, three counted lists |
| 12 | 45 | as kind 11, then 6 words |
| 13 | 15 | 2 words |

The parts:

- **Script:** a count, then per entry an opcode, a variable, an argument count and the
  arguments. *Observed:* this layout fits every script inside a hotspot record.
- **Movie path:** ASCII text such as `/qtw/…/….mov`, ended by a NUL byte and padded
  with a second NUL if needed to fill the last word.
- **Switch:** a variable (`0xFFFF` in many records, *guess*: none), a count *m*, then
  *m* sub-records. A sub-record is a kind word followed by that kind's payload, with no
  flags, rectangle or destination of its own. *Observed:* sub-records are of kind 5
  (511) or 6 (42); none is itself a switch.
- **Image list:** a variable and a count *k*, then *k* sub-images. A sub-image is an
  image ID and a rectangle (four words), or an image ID and `0xFFFF` alone when it
  has no rectangle. The variable's value *v* draws sub-image *v*, from 0, and a value
  past the end draws nothing; a list of one sub-image draws it when the value is not 0
  (*likely*, as switches: [scripts.md](scripts.md#scripts-inside-hotspot-records)).
- **Counted list:** a count and that many words.

The ten fixed words of kinds 10–12 are a direction word, the range the control moves
over (four words), step counts (two words) and three handler numbers, called when the
button is pressed on the control, while it is dragged and when it is released
(*likely*, from ScummVM and the handlers they name, [handlers.md](../handlers.md)); 0
calls nothing. Together with the image list they describe draggable controls (sliders,
levers, dials). The two words of kind 13 are a pair of handler numbers, called when the
pointer enters and leaves the area (*likely*), and its destination word holds small
numbers (26–33), not card IDs.

### Kinds and destinations

*Observed:*

- For the plain kinds (0–4 and 14), a non-zero destination is always a card in the same
  archive. Kind 0 with flags 4 (271 records) is the only plain record whose
  destination is 0.
- The cursor given in `HINT` follows the kind (see below), with a handful of
  exceptions: kind 1 shows the turn-left hand (1,023 of 1,053 records), kind 2 the
  turn-right hand (1,021 of 1,025), kind 3 the back hand, kind 4 the forward hand, and
  kind 0 the default cursor or no entry, except that every kind-0 record with flags 10
  has the zip-mode bolt. So kind 1 is *turn left*, 2 *turn right*, 3 *back* and 4
  *forward* (*guess* from the cursors); kind 0 is a plain go-to-card, and kind 14 (94
  records, default cursor or no entry) is not yet told apart from it.
- Kinds 5, 7 and 8 sometimes name a card too (90, 65 and 16 records); kinds 6 and
  10–12 never do.

Flags *observed* per kind: 0, 2, 4, 8 and 10 for kind 0; mostly 2 for the other plain
kinds; 0–5 and 10 among the rest. Bit 3 (8) marks the zip-mode hotspots: all 506 kind-0
records with flags 10 have the zip cursor. *Guess:* bit 1 (2) means enabled and bit 0
(1) is used by image switches; the flags and the switch variables are where any enable
condition lives, so both are kept raw.

### Rectangles

Rectangles use the card's coordinate space (544×333), but *observed* 466 records extend
past it. Most overshoot by a little (right up to 592, bottom up to 381); two records use
±32,000 and one ±10,000 on every edge (*guess*: "unbounded"), two have an edge at −1 and
one a bottom of 3,332. The parser keeps them as stored; mapping code must clamp them.

### Counts

Hotspots per card, *observed*: 1 to 5 for most cards (1,136 of 1,331), up to 49. Three
cards have more than 36, the DVD-Video button limit per menu: `myst` 4162 (49), `myst`
4532 (39) and `stone` 2111 (38). Not every hotspot is necessarily active at once
(*guess*: some depend on game state through the flags or switch variables).

## `HINT`: cursor per hotspot

Present for 1,181 cards, with the card's ID.

| Field | Words |
|---|---|
| count *n* | 1 |
| *n* entries | variable |

An entry is a hotspot index (the record's position in the `RLST`, from 0) and a cursor
ID; or a hotspot index, `0xFFFF`, a variable, a count *m* and *m* cursor IDs, where the
variable's value *v* picks cursor *v*, from 0 (*likely*; past the end, no cursor is
picked).

*Observed:* every `HINT` parses this way. Seven have words after the counted entries:
four have one or two further whole entries, and three a single zero word; the parser
keeps them as `trailing`. Every index names a hotspot of the card's `RLST`. Not every
hotspot has an entry: many lists are shorter than the card's `RLST`, and the indexes
are usually, but not always, 0, 1, 2, … in order. 19 entries are conditional, mostly on
switch (kind 7) hotspots.

## Cursors: `WDIB` and `CLRC`

A cursor ID is 0, *guess*: the default cursor, or the ID of a cursor `WDIB` (16×16 or
smaller; see [images.md](images.md)). The IDs and pictures are the same in every
archive that has them, though their palettes differ:

| ID | Picture | `ld_mohawk::Cursor` |
|---:|---|---|
| 0 | — | `Default` |
| 100 | hand pointing up | `Pointer` |
| 200 | the same picture as 100 | `Forward` |
| 300 | hand pointing down | `Back` |
| 400 | hand pointing left | `TurnLeft` |
| 500 | hand pointing right | `TurnRight` |
| 600 | open hand | `OpenHand` |
| 700 | closed hand | `ClosedHand` |
| 800, 801, 802 | hand holding a white, red, blue page | `WhitePage`, `RedPage`, `BluePage` |
| 900, 901, 902 | hand holding an unlit, lit, burnt match | `MatchUnlit`, `MatchLit`, `MatchBurnt` |
| 903 | hand holding a key | `Key` |
| 904, 905 | two green, two red arrows in a circle | `GreenArrows`, `RedArrows` |
| 999 | lightning bolt | `Zip` |

*Observed* uses in `HINT`: 0 (1,009 including conditional entries), 400 (1,062), 500
(1,058), 999 (530), 600 (63), 300 (45), 200 (29), 904 and 905 (2 each). Ten entries
name 400 or 500 in an archive that has no such `WDIB`. The `WDIB`s 803–805 are larger
images without a `CLRC`, so not cursors.

`CLRC` is two words, the cursor's **hot point**: x, then y, in pixels from the image's
top-left corner. *Observed:* every `CLRC` ID is also the ID of a cursor `WDIB` in the
same archive, and the points fit the pictures (the fingertip of each pointing hand,
for example (6, 1) for 100 and (8, 14) for 300). `help.dat` has cursor-sized `WDIB`s but
no `CLRC`.

## Not yet known

- What tells kind 14 from kind 0, and the meaning of every flag bit.
- The meaning of the fixed words of kinds 6 and 10–13, and of the counted lists of
  kinds 10–12.
- Much of what the scripts inside records do ([scripts.md](scripts.md#opcodes)).
