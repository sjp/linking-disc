# Variable index

`ld_myst::VariableIndex` lists, for one stack, every place the data names a game
variable, whether that place reads or writes it, and with which values. It is the raw
material of the variable catalogue ([design.md](design.md), open problem 7): it says
where each variable is used, not what it means. `linking-disc debug variables --stack
<archive>` writes it to `work/debug/variables/<archive>.json`.

It is built on `ld_myst::Stack` ([navigation.md](navigation.md)) and the decoders of
[formats/cards.md](formats/cards.md), [formats/hotspots.md](formats/hotspots.md) and
[formats/scripts.md](formats/scripts.md).

## Places

| Place | Where | Access |
|---|---|---|
| `image` | card image mode 1 | read: the variable picks one of *n* images |
| `sound` | card sound block `0xFFFC` | read: one of *n* sound actions |
| `resource` | card resource list, kind 3 entry | read: one of *n* IDs |
| `cursor` | conditional `HINT` entry | read: one of *n* cursors |
| `switch` | hotspot kinds 7, 8, 10–12 | read: one of *n* branches |
| `switch-images` | image list of kinds 8, 10–12 | read: one of *n* images |
| `hotspot-script`, `init`, `exit` | a script entry | by opcode, below |

Script entries, in hotspot scripts (and each branch of a switch), `INIT` and `EXIT`:

| Opcode | Access |
|---|---|
| 0 `ToggleVariable` | toggle: writes 0 or 1 |
| 1 `SetVariable` | set: writes the argument |
| 2, 12, 13 (`ChooseCard…`) | read: one of two cards |
| 31 `PlaySoundForVariable` | read: one of *n* sounds, one per argument |
| 3 `TakePage`, 15 | other |
| any other, including age handlers | other, and only when the variable word is not 0 |

A switch or image list on `0xFFFF` names no variable (*guess*) and is left out.
Variable 0 is a real variable: card images and switches use it. So the variable word of
the opcodes above that name a variable is always taken as a variable, even when it is
0; for every other opcode most entries have 0 there, and 0 is taken as none.

*Other* means the entry names the variable but what it does with it is not plain
from the data. For opcodes 3, 14 and 15 it is now known (*likely*, [formats/scripts.md](formats/scripts.md#opcodes)):
`TakePage` toggles its variable, the page being in its place, and changes the page the
player holds, state the engine keeps; 14 and 15 only redraw and write nothing. What age
handlers do with their variable word is in [handlers.md](handlers.md); some use it as a
plain parameter (a button or a direction), not as a variable.

## Summaries and lists

For each variable the index counts its reads, writes and other uses, the most branches
any read picks from (*guess*: the values the game uses are 0 to that number − 1) and the
values written (`SetVariable` arguments, and 0 and 1 for a toggle).

Variables read but never written by any place, and written but never read, are listed
apart (`read_only`, `write_only`), as are those named only by *other* uses
(`other_only`). *Guess:* they point at state the engine holds and changes through age
handlers.

## On the known disc

| Archive | Variables | Uses | Reads | Writes | Other | Read only | Write only | Other only |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| `myst` | 108 | 560 | 418 | 65 | 77 | 73 | 4 | 8 |
| `channel` | 37 | 382 | 326 | 36 | 20 | 29 | 0 | 0 |
| `mechan` | 24 | 104 | 71 | 26 | 7 | 12 | 1 | 0 |
| `selen` | 36 | 103 | 61 | 24 | 18 | 28 | 0 | 0 |
| `stone` | 38 | 314 | 224 | 70 | 20 | 20 | 2 | 1 |
| `dunny` | 4 | 14 | 14 | 0 | 0 | 4 | 0 | 0 |

Most variables are read only: the data reads far more state than it writes, so most
writes happen inside age handlers.
