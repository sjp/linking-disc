# Hotspots: `RLST`, `HINT`, cursors and `CLRC`

A card's clickable areas are its **hotspots**. They are stored per card, keyed by the
card ID: the `RLST` resource lists the hotspots and what clicking them does, and the
`HINT` resource gives the cursor shown over each one. Despite its name (*resource
list*), `RLST` is the hotspot list.

Written from our own inspection of the archives on the known disc. *Observed* means it
holds for every resource on that disc; *guess* means it is not yet confirmed. All values
are little-endian 16-bit words; rectangle coordinates are signed.

## `RLST`: hotspot list

Every card has one (1,331 on the disc, with the same IDs as `VIEW`).

| Field | Words |
|---|---|
| count *n* | 1 |
| hotspot records | variable |

Records are variable-length. The common case is a 7-word (14-byte) record:

| Word | Field |
|---|---|
| 0 | a small number, *guess*: an index or direction; not always unique |
| 1 | kind |
| 2–5 | rectangle: left, top, right, bottom, in source pixels |
| 6 | argument |

*Observed:* 827 of the 1,331 lists consist only of 7-word records (2,851 records).
Their kinds are 2 (2,350 records), 10 (351) and 4 (150). For kinds 2 and 10 the
argument is always the ID of a card in the same archive, so these are
**go-to-card** hotspots; kind 10 is a variant not yet distinguished. Kind 4's argument
is not a card ID. The other 504 lists contain longer records (kinds 0, 1, 3, 5, 8, 11
and others seen) that embed lists of further values, probably images and script-like
actions; they are not yet decoded.

Rectangles use the card's coordinate space (544×333), but *observed* about one 7-word
record in ten extends past it (right up to 592, bottom up to 354), and two use
±32,000 as "unbounded". Mapping code must clamp them.

Hotspot counts: the count word is 1–5 for most cards, but up to 49; three cards have
more than 36, the DVD-Video button limit per menu. Not every hotspot is necessarily
active at once (*guess*: some depend on game state).

## `HINT`: cursor per hotspot

Present for 1,181 cards.

| Field | Words |
|---|---|
| count *n* | 1 |
| entries | 2 × *n*: hotspot index, cursor ID |

*Observed:* this layout fits all but 25 `HINT` resources; their remaining shape is not
yet known. In the ones that fit, the indexes are almost always 0, 1, 2, … in order. A
cursor ID is 0 (961 entries, *guess*: the default cursor) or the ID of a cursor image
(2,707 entries); 10 entries name neither.

## Cursors: `WDIB` and `CLRC`

Cursor images are small `WDIB`s (16×16 or smaller; see [images.md](images.md)) with IDs
in the hundreds. *Observed:* every `CLRC` ID is also the ID of a cursor `WDIB` in the
same archive, and its two words are small (1 to 14; *guess*: the cursor's hot point,
x then y). `help.dat` has cursor-sized `WDIB`s but no `CLRC`. Which cursor ID means
*forward*, *turn left*, *hand* and so on is not yet mapped; it can be read off the
images.

## Not yet known

- Word 0 of a record, and the difference between kinds 2 and 10.
- The longer record kinds, including whether they hold enable conditions.
- The 25 `HINT` resources that do not fit the simple layout.
