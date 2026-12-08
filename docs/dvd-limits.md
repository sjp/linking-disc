# DVD limits and the menu program

`ld_compile::compile` turns an IR disc into a `CompiledDisc`: the disc's navigation,
independent of the authoring backend. This page lists the DVD-Video limits that program
must stay within, the tighter ones of dvdauthor (the current backend), and how the
program is laid out to fit them and checked for reachability.

## Limits

| Limit | DVD-Video | dvdauthor 0.7.2 | `Limits::DVDAUTHOR` |
|---|---|---|---|
| Buttons per menu | 36 | 36 | 36 |
| Navigation commands per program chain (pre + post + cell) | 128 | 128 | 128 |
| Menus addressable in one menu domain | 32,767 (`LinkPGCN`) | 99 (`jump menu 1`–`99`) | 98 scene menus |
| Titlesets | 99 | 99 (`jump titleset 1`–`99`) | 39 |
| Titles | 99 | at least one per titleset | (one per titleset) |
| General parameter registers (GPRMs) | 16 (`g0`–`g15`), 16 bits each | 13 (`g0`–`g12`) | none used |

`Limits::DVDAUTHOR` is the default; a backend without dvdauthor's restrictions can pass
looser limits. Every limit has an error of its own (`CompileError::TooManyButtons`,
`TooManyCommands`, `TooManyMenus`).

### Where the numbers come from

- **36 buttons:** the highlight information of a menu's NAV pack has room for 36 button
  entries (`BTN_IT`, [PCI packet][pci]). dvdauthor stops at the 37th
  (`pgc_add_button`, `dvdauthor.c`: "Limit of up to 36 buttons").
- **128 commands:** "the total number of pre+post+cell commands must be 128 or less"
  ([PGC command table][pgc]). dvdauthor checks the same total (`genpgc`, `dvdpgc.c`:
  "Can only have 128 commands for pre, post, and cell commands").
- **Menus per domain:** the spec numbers a domain's program chains with 15 bits, but
  dvdauthor's command language only accepts `jump menu 1` to `99` (`dvdvmy.y`, "menu
  number out of range") and encodes the number in 7 bits. One program chain per
  titleset is kept for the root menu (below), which leaves 98 for scenes.
- **Titlesets:** 99 in the spec and in dvdauthor's `jump titleset N` (`dvdvmy.y`).
  With jumppad, dvdauthor puts a dispatcher in the video manager's title menu with
  `3 × titlesets + 5` commands for one title per titleset (`genjumppad`, `dvdpgc.c`).
  With the title menu's own jump to the entry scene (3) and its exit (1), the 128-command
  limit allows 39 titlesets.
- **Titles:** dvdauthor refuses a titleset with no title ("no titles defined",
  `dvdauthor.c`), so the backend gives each titleset a short dummy title.
- **GPRMs:** the spec has 16 general registers ([VM instructions][vmi]). dvdauthor
  reserves `g13`–`g15` for itself unless run with `--allgprm` (dvdauthor(1), *DVD
  virtual machine*): its jumppad passes the jump target in `g15` and `g14` and compares
  with `g13`, and button commands that do not fit in one instruction pass the button
  number in `g15`. `--allgprm` turns jumppad off, and the program needs jumppad
  (below), so `g0`–`g12` are what is left for game state.

[pci]: https://dvd.sourceforge.net/dvdinfo/pci_pkt.html
[pgc]: https://dvd.sourceforge.net/dvdinfo/pgc.html
[vmi]: https://dvd.sourceforge.net/dvdinfo/vmi.html
[jmp]: https://dvd.sourceforge.net/dvdinfo/vmi-jmp.html

The dvdauthor references are to its 0.7.2 source, the version pinned in
`tool-versions.tsv`.

## The menu program

- **One menu per scene.** Each scene becomes a still menu in the menu domain of a
  titleset: its still, shown until a button is activated, and its buttons. Button
  numbers count from 1 in IR button order. Rectangles are mapped into the output frame
  with `FrameGeometry` and grown where they have too little inside the action-safe area
  ([Button rectangles](#button-rectangles); [adjacency.md](adjacency.md) for the arrow
  keys); a key with no
  link selects the button it is pressed on. A button wholly outside the still is an
  error.
- **Titlesets.** Scenes are placed in ID order. They fill as few titlesets as the
  limits allow, split as evenly as possible, larger titlesets first: 239 scenes with 98
  per titleset make three titlesets of 80, 80 and 79 menus. The video manager's menu
  domain holds no scenes.
- **Commands.** A button's command is a jump to the menu of its target scene. There
  are no pre or post commands yet.
- **First play** jumps to the entry scene's menu.
- **Remote keys.** Title and Menu jump to the entry scene's menu. Return does nothing:
  it resumes a title, and the menus have none to resume. The backend realises Title
  with the video manager's title menu and Menu with a root menu in each titleset's menu
  domain, both program chains that only jump. How the dvdauthor backend lays these out is in
  [authoring.md](authoring.md).
- **Registers.** The program uses no GPRMs (`gprms_used` is empty).

### Button rectangles

A TV may overscan and hide the edges of the frame; only the **action-safe area**, the
middle 90 % of each axis, is sure to be seen. With 5 % off each side, rounded inward to
even, it is columns 36–684 of 720, and lines 30–546 (PAL) or 24–456 (NTSC). Many
hotspots hug the edge of the image, so their mapped rectangle can lie mostly or wholly
outside it, where an overscanning TV may cut off the highlight.

The rectangle a button gets on the disc, its highlight area, is therefore the mapped
rectangle grown where needed (`FrameGeometry::button_rect`). On each axis:

- The **button area** is the action-safe area within the picture. At least 32 pixels
  (`MIN_BUTTON_SIDE`) of the button must lie inside it: the highlight's outline on
  both sides (2 × 6) and a direction glyph with its halo (20).
- A button with less is grown to exactly 32 inside: the part inside (for a button
  wholly outside, the nearest edge of the button area) grows by half the shortfall,
  rounded down to even, towards the top or left and the rest towards the bottom or
  right, and is shifted back inside the button area if it sticks out. The button keeps
  everything it covered, so a strip against the frame edge grows inwards and still
  reaches the edge.

Edges stay even and the button stays inside the picture. Only the disc's rectangle
changes: the IR keeps the game's rectangle, and the arrow keys are laid out from it.
A grown button can overlap its neighbours, as original hotspots already do; the
highlight overlay draws larger buttons first and lets each button clear its own
rectangle, so each shows its own outline and glyph (`ld_media::overlay`).

### Jumps between titlesets

The VM cannot jump from one titleset's menus straight to another's, and from outside a
titleset it can only reach the titleset's entry menus, not a menu by number
([jumps and calls][jmp]). A jump to another titleset's menu therefore goes through the
video manager and the target titleset's root menu, which dispatch on registers.
dvdauthor's jumppad does this with `g13`–`g15`.

### Counting commands

How many commands a program chain holds depends on the backend. The compiler counts
them as dvdauthor writes them, with jumppad:

- a jump to a menu of the same titleset is one instruction (`LinkPGCN`); any other jump
  is three (set `g15`, set `g14`, `JumpSS` to the video manager's title menu);
- a menu's program chain holds one instruction to select the default button, its pre
  commands, a jump table into the button commands of two instructions plus one per
  button, its post commands (or one exit), and every button command longer than one
  instruction, which dvdauthor moves out of the NAV pack into the program chain.

A menu needs at least 5 commands. A menu of 36 buttons that all jump to another
titleset needs 148, so it does not fit; within one titleset it needs 40. The root menu
of a titleset of 98 scene menus holds dvdauthor's dispatcher (`m + 7` commands for `m`
program chains and one title of one chapter) and its own jump, about 110 in all.

## Reachability checks

`ld-vm` runs the menu program as a player would, one remote key at a time, before any
backend sees it. Entering a menu runs its pre commands, and a jump among them is taken
before the menu is shown; otherwise the still is shown with the default button
selected. Stills never end, so post commands never run. On a menu without buttons only
Title, Menu and Return do anything.

`check` explores every (menu, selected button) state breadth first from first play,
trying Up, Down, Left, Right, Enter, Title, Menu and Return in that order, and reports:

| Finding | Meaning |
|---|---|
| `no_start` | First play shows no menu. |
| `dangling_command` | A command (first play, a remote key, pre, post or a button) jumps to a menu that does not exist. |
| `missing_button` | A default button or an arrow key selects a button the menu does not have. |
| `jump_loop` | The pre commands of menus jump round in a circle, so none is shown. |
| `unreachable_menu` | No key sequence from first play shows the menu. |
| `unreachable_button` | The arrow keys cannot select the button starting from the default one. |
| `no_way_out` | No button the arrow keys can select leads to another menu; only the remote's Title and Menu keys leave. |

Menus of scenes listed as end screens may have no way out. Each kind can be allowed,
which reports its findings apart without failing the checks. The report also gives the
shortest key sequence to each menu, as JSON or as one line per menu
(`titleset 2 menu 2 (scene 40): Right Enter Enter`), for trying the disc on a player.

## Myst Island

The 239 scenes and 799 buttons of Myst Island compile into three titlesets of 80, 80
and 79 menus for both standards; 107 buttons jump to another titleset. The button
rectangles change 34 buttons for PAL and 38 for NTSC. In both, 30 are buttons that
reach past column 36 or 684 and grow inwards, by up to 40 columns; among them are the
9 that had less than 16 columns inside the action-safe area. The others are small
buttons in the middle of the picture, 4 for PAL and 8 for NTSC (whose picture is
shorter), that grow by 2 to 6 pixels on a side. Afterwards every button has at least 32
pixels of width and height inside the action-safe area, for both standards. This is
printed and checked by the ignored test `ld-compile/tests/real_program.rs`.

Every menu and button is reachable and every menu has a way out, for both standards.
The shortest key sequence to a menu is 13.4 keys on average and 28 at most. This is
checked by the ignored test `ld-vm/tests/real_check.rs`.
