# Scripts: `INIT`, `EXIT` and actions inside hotspots

Behaviour beyond "go to card N" is expressed as short lists of entries, each an opcode
with a variable and arguments. `ld_mohawk::Script` decodes them: `Script::parse_init` and
`Script::parse_exit` the card scripts, and `Hotspot::action` the scripts and switches
inside hotspot records. Every word is kept, so opcodes not yet understood lose nothing.

Written from our own inspection of the archives on the known disc. *Observed* means it
holds for every resource on that disc; *likely* means the evidence is strong but the
behaviour has not been seen; *guess* means it is not yet confirmed. All values are
little-endian 16-bit words.

## Where scripts live

| Place | Count | Entries | Run when (*guess*) |
|---|---:|---:|---|
| `INIT` | 166 cards | 194 | the card is entered |
| `EXIT` | 36 cards | 48 | the card is left |
| hotspot records | 953 scripts | 2,200 | the hotspot is clicked |

*Observed:* `INIT` and `EXIT` resources have the card's own ID and are named by the
last two words of the card's `VIEW` ([cards.md](cards.md)). Most cards have neither.
Plain go-to-card hotspots (kinds 0–4 and 14) need no script at all
([hotspots.md](hotspots.md)).

## Layout

A script is a count *n*, then *n* entries. The entries of the three places differ only
in a word before and after the common part:

| Words | Hotspot | `INIT` | `EXIT` |
|---|:-:|:-:|:-:|
| target | — | 1 | 1 |
| opcode | 1 | 1 | 1 |
| variable | 1 | 1 | 1 |
| argument count *c* | 1 | 1 | 1 |
| arguments | *c* | *c* | *c* |
| tail | — | — | 1 |

*Observed:* this layout consumes every `INIT`, `EXIT` and hotspot script exactly, except
that two `INIT` and one `EXIT` resource end with one further zero word, which the
decoder keeps as `trailing`. The *n* of card scripts is 1 to 5.

- **Target:** 0 on 188 of 242 card script entries. The others are small numbers that
  name a hotspot of the card, mostly a switch (*guess*: the hotspot the entry sets up
  or acts on).
- **Variable:** 0 for most opcodes; the game variable for those that read or write one.
- **Tail:** 1 on 46 of 48 `EXIT` entries, 2 on the other two. Meaning unknown.

### Scripts inside hotspot records

A record's script follows its header ([hotspots.md](hotspots.md#record-header)).
`Hotspot::action` decodes the payload by kind:

| Kind | `ld_mohawk::Action` |
|---|---|
| 0–4, 14 | `None` |
| 5 | `Script`: one script |
| 6 | `Movie`: one script, the movie path, seven words kept raw |
| 7, 8, 10–12 | `Switch`: the variable, one branch per sub-record, the rest kept raw |
| 13 | `Words`: the two words, raw |

A **switch** is how a script depends on a variable: the variable's value *v* runs
branch *v*, from 0, and a value past the last branch runs nothing (*likely*). A switch
with a single branch runs it when the value is not 0, and nothing when it is 0
(*likely*); *observed*, no switch on a variable has a single branch on the disc. Image
lists follow the same two rules ([hotspots.md](hotspots.md),
[variables.md](../variables.md#how-a-value-picks)). Each branch is a kind 5 or 6 sub-record, so a
script or a script with a movie; branches are never switches themselves. Switches on
`0xFFFF` (*guess*: no variable) have no branch (490) or one (80). No opcode holds a nested script:
the arguments of every entry are plain words.

### A movie's seven words

104 movie records (62 hotspots of kind 6 and 42 branches) name 102 movies. Their seven
words, from matching each movie's first and last pictures against its card's pictures
(`linking-disc debug movie-positions`, [media.md](../media.md#movie-positions)):

| Word | Values | Meaning | Confidence |
|---|---|---|---|
| 0 | 0 to 444; 10,216 to 10,312 | The movie's left edge in the card picture's pixels, signed. Values of 10,000 and more are the left edge plus 10,000 | observed |
| 1 | 0 to 309; 65,535; 10,036 to 10,070 | The movie's top edge, signed (65,535 is −1), less one: the movie's first line covers the picture's line *word* + 1. Plus 10,000 as for word 0 | observed |
| 2 | 0 or 1 | 1 on 77 records: the loops that play by themselves, the brothers' messages and Atrus; 0 on the rides and doors | guess: the movie loops |
| 3 | always 1 | | unknown |
| 4 | 0 or 1 | 1 on the 13 rides, doors and the key that the script waits for | guess: the script waits for the movie |
| 5 | 0 or 1 | 1 on 66, among them every windmill, pipe and book panel loop | guess: the movie starts when the card is shown |
| 6 | 0; 1 (Atrus at his desk, three records); 125 (`templalt`) | | unknown |

Of the 102 movies, the pictures put 83 exactly where words 0 and 1 say, with the top
one line lower than word 1, and 9 more at word 1 itself, not a line lower (four of the
windmills, `v44ewmil`, `holoon` and the three of the key in Stoneship's chest); 5 lie
within two pixels of it (`wmill20n`, `ph1nup`, `ph1nupax`, `hcgears` one to the left,
Stoneship's `mystlib` a line lower still). The other 5 do not settle it: the two
endings' movies (`alose`, `slose`) are black where they play, the Stoneship book panel
(`flystone`) and the opening book's panel (`intro2`) show what the card's pictures do
not, and the Mechanical simulator's `holo` plays over a picture the engine draws. The two
movies with values of 10,000 and more that match (the cloud orbs) are at the place
plus 10,000, read as above; what the 10,000 marks is not known (*guess*: movies that a
handler plays, as the orbs', the simulator's and the opening book's are). The hotspot's rectangle, where it has
one, is most often the movie's place in the picture, one line below word 1.

## Opcodes

Opcodes from 100 up call code that the engine has for each age (`Opcode::Handler`):
*observed*, those in the 200s appear only in `INIT` scripts, those in the 300s only in
`EXIT` scripts, and those in the 100s in hotspot scripts and three `EXIT` entries. Numbers
are reused between ages with different arguments, so a handler is identified by the age
and the number. They make up 470 of the 2,442 entries, including 157 of the 194 `INIT` and
36 of the 48 `EXIT` entries. What each does is in [handlers.md](../handlers.md); those
known to change no state the walkthrough needs are listed in
[navigation.md](../navigation.md#handlers-that-change-no-state).

*Guess:* below 100 the opcodes mean the same in every age. The meanings come from the arguments
(which resource type the IDs name), the cursor `HINT` gives the hotspot and the records
around them. Counts are entries on the disc: hotspot / `INIT` / `EXIT`.

| Code | `Opcode` | Variable, arguments | Count | Meaning | Confidence |
|---:|---|---|---|---|---|
| 0 | `ToggleVariable` | variable; none | 67 / 0 / 0 | Step the variable, as the engine defines a step for it: for most a flip between 0 and 1; Mechanical 16–19 count 0 to 9 and wrap, Stoneship 0–2 select one pump or none, Stoneship 10 and Mechanical 23 only clear ([variables.md](../variables.md#how-a-value-picks)) | likely |
| 1 | `SetVariable` | variable; a value | 118 / 32 / 4 | Set the variable to the value, through the engine: a variable that is a view of other state sets that state, a few have side effects, and one the engine does not store ignores it | likely |
| 2 | `ChooseCard` | variable; a card | 2 / 0 / 0 | Go to the record's destination if the variable is 0, else to card argument *v* (from 1) for value *v* | likely |
| 3 | `TakePage` | the page's variable; its cursor | 14 / 0 / 0 | Take or put back a page: toggles the variable that says the page is in its place and changes the held page and cursor. *Observed:* variables 102 (red) and 103 (blue) with cursors 801 and 802, and on Myst Island also 24 and 25 (the fireplace's blue and red pages) and 41 (the white page in the dock vault). The engine holds one page at a time | likely |
| 4 | `Redraw` | none | 8 / 0 / 1 | Redraw the card | guess |
| 6 | `GoToDestination` | none | 76 / 0 / 0 | Go to the record's destination | likely |
| 7 | `GoToDestinationRight` | none | 23 / 0 / 0 | As 6, turning right: 21 of the 22 entries on hotspots with a cursor show turn-right | likely |
| 8 | `GoToDestinationLeft` | none | 22 / 0 / 0 | As 6, turning left: every entry on a hotspot with a cursor shows turn-left | likely |
| 9 | — | none, or `0xFFFF` | 9 / 0 / 0 | In movie records and switches | unknown |
| 12, 13 | `ChooseCardRight`, `ChooseCardLeft` | variable; a card | 2, 2 | As 2, on turn-right and turn-left hotspots | likely |
| 14 | — | variable or 0; a value | 46 / 0 / 0 | Inside a branch of an image switch: draw the switch's image for the value given, whatever the variable holds. Writes nothing | likely |
| 15 | — | variable; none or one | 3 / 0 / 0 | Redraw every part of the card that shows the variable. Writes nothing | likely |
| 16 | `ChangeCardDirect` | a card, 0 | 6 / 0 / 0 | Go to the card | guess |
| 17 | `ZoomIn` | a card, a transition | 29 / 0 / 0 | Go to the card, remembering this one: *observed*, every card it leads to has a hotspot with 18 | guess |
| 18 | `ZoomOut` | a transition | 13 / 0 / 0 | Go back to the remembered card | guess |
| 19, 20 | `EnableHotspots`, `DisableHotspots` | a count, hotspot indexes | 68, 69 | Turn hotspots on or off; `0xFFFF` (*guess*) is the record itself | likely |
| 21 | — | a rectangle, two small numbers | 6 / 0 / 0 | | unknown |
| 22 | `GoToDestinationAhead` | none | 1 / 0 / 0 | As 6 (*guess*): its one entry, in the lit branch of a hotspot on Stoneship's cabin (card 2081, var 16), is the branch's only entry, on a hotspot whose destination is the book on the table ahead, which nothing else reaches; the dark branch is empty | guess |
| 23 | `ToggleHotspots` | a count, hotspot indexes | 3 / 0 / 0 | Flip hotspots on or off | guess |
| 24 | `PlaySound` | a sound | 396 / 0 / 1 | Play the sound: 395 of the 396 in hotspots name an `MSND` or `MJMP` | likely |
| 26 | `StopSound` | none | 9 / 2 / 0 | Stop the sound | guess |
| 27 | `PlaySoundAndWait` | a sound | 72 / 0 / 1 | Play the sound and wait: used for sequences of sounds | guess |
| 28 | `CopyToScreen` | a rectangle, or `0xFFFF` | 108 / 0 / 0 | Show what was drawn: follows 29 and 33 | guess |
| 29 | `DrawImage` | an image, a rectangle, a position | 139 / 0 / 1 | Draw part of a `PICT` | likely |
| 30 | `ChangeBackgroundSound` | a sound and a volume, or a marker | 27 / 0 / 0 | As a card's sound action ([cards.md](cards.md#sound)), with the same markers | guess |
| 31 | `PlaySoundForVariable` | variable; a sound per value | 8 / 0 / 0 | Play argument *v* for value *v*; nothing past the end or for a 0 argument | likely |
| 32 | — | none | 9 / 2 / 1 | | unknown |
| 33 | — | an image, six words | 38 / 0 / 0 | Draws a `PICT` | unknown |
| 34 | `ChangeCard` | a card, a transition | 153 / 0 / 0 | Go to the card | likely |
| 35 | `DrawImageAndChangeCard` | an image, a card, a transition | 10 / 0 / 0 | Draw the image, then go to the card | guess |
| 36 | `SetCursor` | a cursor | 3 / 0 / 0 | Change the cursor: the arguments are cursor IDs 900 and 903 | likely |
| 37, 38 | `HideCursor`, `ShowCursor` | none | 93, 93 | Hide and show the cursor: they bracket animations | guess |
| 39 | `Pause` | a number | 19 / 0 / 0 | Wait, *guess*: milliseconds (200, 500) | guess |
| 40 | `ChangeStack` | an age, a card, a sound | 10 / 0 / 0 | Link to another age, from linking-book hotspots | guess |
| 41 | `ChangeCardWithSound` | a card, a sound, eight or fourteen words | 36 / 0 / 0 | Go to the card with a sound and an animation over a rectangle | guess |
| 42 | — | a sound, eight or fourteen words | 63 / 0 / 1 | As 41 without the card | unknown |
| 43, 44 | `SaveCursor`, `RestoreCursor` | none | 3, 3 | Remember and restore the cursor, around 36 | guess |
| 46 | `WaitForSound` | none | 37 / 0 / 0 | Wait for the sound | guess |
| 51 | — | none | 10 / 0 / 0 | Only in `help` | unknown |

Opcodes 5, 10, 11, 25, 45, 47–50 and 52–99 do not appear.

### Card changes

`ScriptEntry::card_change` gives the card an entry goes to, for navigation: the
record's destination (6–8), a card (16, 17, 34, 35, 41), the destination or a card by a
variable (2, 12, 13), or the remembered card (18). *Observed:* every card these entries
name exists in the same archive. The transition word of 16–18, 34 and 35 is kept as a
number: 0, 4, 5 and 6 are the most common, and 34 has 4 on most zip-mode hotspots,
including all seven with the fixed zip cursor (*guess*: no animation). Links to other ages (40) are not card changes.

## Myst Island

`myst.dat` has 691 hotspot, 66 `INIT` and 35 `EXIT` entries. The most common opcodes:

| Opcodes | Entries |
|---|---:|
| `PlaySound` (24) | 169 |
| Card changes: 34 (70), 6–8 (25), 17 and 18 (24), 41 (15), 35 (6) | 140 |
| Drawing: 29 (39), 33 (19), 28 (32) | 90 |
| Handlers: 100s (108), 200s (45), 300s (28) | 181 |
| `SetVariable` (44) and `ToggleVariable` (21) | 65 |
| Hotspots on and off (19, 20) | 24 |
| Cursor (36–38, 43) | 34 |
| Other named opcodes (3, 27, 30, 39, 40, 46) | 44 |
| Not yet understood: 9, 14, 15, 32, 42 | 45 |

## Not yet known

- What the opcodes marked unknown do, and the guesses above.
- The meaning of the target and tail words of card scripts.
- The transition codes, and the words after the sound of 41 and 42 (the first eight
  look like two numbers, a rectangle, a direction and a speed).
- Some age handlers, listed under *Not understood* per age in
  [handlers.md](../handlers.md).
