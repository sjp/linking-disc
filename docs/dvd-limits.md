# DVD limits and the menu program

`ld_compile::compile` turns an IR disc into a `CompiledDisc`: the disc's navigation,
independent of the authoring backend. This page lists the DVD-Video limits that program
must stay within, the tighter ones of dvdauthor (the backend kept for comparison) and
those of the native writer (the build's), and how the program is laid out to fit them and checked for
reachability.

## Limits

| Limit | DVD-Video | dvdauthor 0.7.2 | `Limits::DVDAUTHOR` | `Limits::NATIVE` |
|---|---|---|---|---|
| Buttons per menu | 36 | 36 | 36 | 36 |
| Navigation commands per program chain (pre + post + cell) | 128 | 128 | 128 | 128 |
| Menus addressable in one menu domain | 32,767 (`LinkPGCN`) | 99 (`jump menu 1`–`99`) | 98 menus | 1,024 menus |
| Titlesets | 99 | 99 (`jump titleset 1`–`99`) | 99 | 99 |
| Titles | 99 | at least one per titleset | (one per titleset) | (one per titleset) |
| General parameter registers (GPRMs) | 16 (`g0`–`g15`), 16 bits each | 13 (`g0`–`g12`), or 16 with `allgprm` | `g15` reserved | none reserved |
| A titleset's menu VOBs | one file of 1 GiB | 1 GiB | 1 GiB (`menu_vob_bytes`) | 1 GiB (`menu_vob_bytes`) |

`Limits::DVDAUTHOR` is the type's default; `build` compiles under `Limits::NATIVE`,
or `Limits::DVDAUTHOR` with `--backend dvdauthor`. `Limits::NATIVE` is for the native
writer (`ld_dvd::native_layout`, [authoring.md](authoring.md#the-native-ifo-writer)), which has
none of dvdauthor's restrictions; `Limits::authoring` says which of the two lays the
commands out, and so [how they are counted](#counting-commands), and
`Limits::reserved_gprms` names the registers the backend keeps for itself. Every limit
has an error of its own (`CompileError::TooManyButtons`, `TooManyCommands`,
`TooManyMenus`, `TooManyStateBits`, `ClipsTooLarge`).

The menu VOBs' bytes are known only once the media are encoded, after the program is
compiled, so the compiler counts what each menu can take at most: a still menu 256 KiB
(its I-frame fits the 224 KiB video buffer, with its NAV pack, subpicture and sound),
and with a sound held under its still (`held_sound_bytes`) that sound's VOBUs of sound
only besides: its AC-3 at 128 kbit/s and a second more, in packs of at least 2,000
bytes of sound, and for each VOBU (one at least every 0.4 s, and one more at either
end) its NAV pack and the pack it leaves part full, 284 KiB for 10 s (the muxer writes
about 210 KiB); a clip its length and one second more at the program stream's
10.08 Mbit/s, which no VOB exceeds (once for each clip whose VOB the scene's chains
share, `scene_bytes`); and a chain of commands nothing. Titlesets are filled as
before, a scene moving on to the next titleset also when its bytes would not fit; a
scene whose menus alone could take more than 1 GiB is `CompileError::ClipsTooLarge`,
as a scene's menus stay in one titleset. 1,024 still menus come to 256 MiB, or
540 MiB each with 10 s of sound, so the bound changes nothing on a disc of stills, and
on a disc with sound only moves scenes with clips on to the next titleset sooner. The whole disc's bytes are measured
once it is authored, and checked against its medium, a DVD-5 ([authoring.md › The
size check and report](authoring.md#the-size-check-and-report)).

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
  titleset that jumps to another is kept for its way out to the video manager's
  dispatcher, which follows the menus and is reached by `jump menu N` (below); that
  leaves 98 for the program's menus, those of commands only included. The root menu
  and the titleset's dispatcher come after the way out: they are reached through their
  entries, not by number.
- **Titlesets:** 99 in the spec and in dvdauthor's `jump titleset N` (`dvdvmy.y`).
  dvdauthor runs without its jumppad, whose dispatcher in the video manager's title
  menu took `3 × titlesets + 5` commands (`genjumppad`, `dvdpgc.c`) and so allowed
  only 39 titlesets; the backend's own dispatcher is split over as many chains as it
  needs. 99 titlesets of 98 hold 9,702 menus.
- **Titles:** dvdauthor refuses a titleset with no title ("no titles defined",
  `dvdauthor.c`), so the backend gives each titleset a short dummy title.
- **GPRMs:** the spec has 16 general registers ([VM instructions][vmi]). dvdauthor
  keeps `g13`–`g15` for itself unless run with `allgprm` (its language refuses `g13`:
  "Can only access g0-g12"): its jumppad passes the jump target in `g15` and `g14` and
  compares with `g13`, and button commands that do not fit in one instruction pass
  the button number in `g15` to a jump table in the chain's post commands, which
  copies it to `g14` (seen with `dvdunauthor` on a disc it wrote). The whole game's
  state takes 154 bits, more than `g4`–`g12` hold (144), so the backend runs
  dvdauthor with `allgprm="yes"`. dvdauthor then refuses a button of more than one
  instruction ("Button command is too complex to fit in one instruction, and
  allgprm==true"), so the backend moves such a button's commands itself, as dvdauthor
  did, with one register of its own, `g15` (`ld_compile::SPILL`): the button sets it
  to its number and links to its own menu, whose pre commands start with a test of
  `g15` for each such button, under which it is set back to 0 and the button's
  commands run (they end with a jump). Both backends' dispatchers use the program's
  own scratch register `g1`.
- **Native menus per titleset:** the spec allows 32,767 program chains per domain, and
  libdvdnav played 12,000 menus in one, but libdvdread warns of a table of 10,000
  chains or more, and a player may hold a whole IFO in memory. `Limits::NATIVE` keeps
  each titleset to 1,024 menus, a tenth of that. A scene's menus stay in one titleset,
  and a scene of Myst Island has up to 309 menus before the menus no play reaches are
  pruned, more than the 256 (an IFO of about the size of a commercial disc's) the
  limit was first; of the two ways round that, larger titlesets and a scene's looks
  spread over several titlesets, larger titlesets were chosen, as they change nothing
  in how the program jumps. 99 titlesets of 1,024 hold 101,376 menus, six times the
  game's 17,000.

[pci]: https://dvd.sourceforge.net/dvdinfo/pci_pkt.html
[pgc]: https://dvd.sourceforge.net/dvdinfo/pgc.html
[vmi]: https://dvd.sourceforge.net/dvdinfo/vmi.html
[jmp]: https://dvd.sourceforge.net/dvdinfo/vmi-jmp.html

The dvdauthor references are to its 0.7.2 source, the version pinned in
`tool-versions.tsv`.

### Motion menus

Menus that play clips (`MuxedVob::mux_motion`,
[authoring.md](authoring.md#the-native-motion-vob-muxer)) stay within these:

| Limit | DVD-Video | The native muxer |
|---|---|---|
| VOBU length | 0.4 to 1.0 s, the last of a cell shorter | one GOP of 0.6 s, or a short GOP and the next |
| Multiplex rate | 10.08 Mbit/s | packs a pack time apart or more at that rate |
| Video rate | 9.8 Mbit/s | the clips' 9 Mbit/s cap ([decision 0004](decisions/0004-media-on-disc.md)) |
| Decoder buffers | video 224 KB (VBV), audio 4 KB, subpicture 58 KB | scheduled within them |
| Buttons in a motion menu | 36, in every VOBU's NAV pack | the same buttons in every VOBU |
| Cells per program chain | 255 | one per clip |
| Still time at a cell's end | 0 to 254 s, or until a button is activated (255) | any |

A cell has to start on a closed GOP. Each clip is a VOB and a cell of its own, and its
first GOP is closed; the later GOPs are open, which needs nothing more as long as no
cell starts inside a clip. A loop therefore always plays a whole clip, from its start.

The compiler makes three kinds of menus that play clips
([the menu program](#clips-in-the-menu-program)): a chain of clips (a scene's, a
button's or the disc's opening), a cell each with no still time, whose post commands go
on to where play goes next; a look in
motion, one cell with no still time over the look's buttons, whose post commands jump
back to the menu itself; and a look's cue, as a look in motion but played once, its
post commands jumping to the look's menu. Each counts as a menu of its titleset, and its clips' bytes
against the titleset's menu VOBs ([limits](#limits)). A clip's sound plays only while
its pictures do: the muxer leaves out the audio frames that would start after the last
picture, so a sound longer than its clip is cut there.

## The menu program

- **Menus per scene.** Each scene becomes one still menu for each *look* it can have:
  the still of the first variant whose condition holds (or the scene's own), and the
  buttons whose condition holds (or that have none). The looks are found by trying
  every combination of values of the variables the scene's conditions read, taking
  for each variable only the values that tell its comparisons apart (all its values
  if a condition tests its bits); a scene whose conditions read more than 65,536
  combinations is an error (`TooManyStates`). A scene without conditions has one look,
  with every button. Each look's menu is its still, shown until a button is
  activated, and its buttons. A scene may have more than 36 buttons as long as no
  look shows more than 36 (`TooManyButtons`). Button numbers count from 1 in IR button order among the
  buttons shown. Rectangles are mapped into the output frame
  with `FrameGeometry` and grown where they have too little inside the action-safe area
  ([Button rectangles](#button-rectangles); [adjacency.md](adjacency.md) for the arrow
  keys, laid out again over the buttons shown when some are not); a key with no
  link selects the button it is pressed on. A button wholly outside the still is an
  error.
- **Entering a scene.** A scene with more than one look or with `on_enter` effects
  also has an *entry chain*: a program chain of commands only (`Menu::still` is `None`)
  whose pre commands apply the `on_enter` effects and then pick the look the state
  gives, as a tree of compare-and-skip blocks: each condition that tells the remaining
  looks apart is tested once, its block leading to the looks where it holds and the
  commands after it to those where it does not, until one look is left, whose menu
  the commands jump to. A condition is tested comparison by comparison: `and` nests
  the blocks, `or` gives each alternative a block of its own that jumps to the same
  place (the commands for where it holds go in a chain of their own if they are more
  than one jump), and `not` is pushed down to the comparisons. An `or` inside an `and`
  repeats the tests of the `and`'s later terms in each alternative's block instead,
  since a chain they were moved to could not come back when one of them fails. A scene with `on_enter`
  effects, more than one look and a button with no target has a second chain that
  only picks the look, which that button shows again; so does every such scene of a
  disc with state, for the pause menu's *Resume* to go back to (its *resume* menu: the
  chain that only picks the look, or the one look's menu). On a disc with state each
  look's menu first stores the scene's number in `g0`
  ([The remote's menus](#the-remotes-menus)). A scene's menus are its looks' menus and
  then its chains, kept together in one titleset.
- **Commands.** A button's commands apply its effects, then, if it has a target, reset
  the `local` variables whose scenes the move enters from outside, and jump to the
  target's entry (its entry chain, or its one menu); with no target they jump to the
  scene's own look-picking chain (or its one menu). `MenuButton::before` holds all but
  the final jump, `MenuButton::command`. A comparison reads the variable's field in its
  register: the register itself if nothing else is in it, or the field's bits
  isolated into `g1`, compared with the constant moved to the field's place. A `set`,
  `toggle` or `flip_bits` is the field's helper; `add` and `subtract` read the field into `g1`,
  step it there (adding the amount or the number of values less the amount, then
  taking off the number of values if it is reached; or stopping at the end with a
  comparison first), and write it back. A variable stepped so must have at most 32,768
  values, so that nothing passes `0xffff` (`SteppedTooWide`).
- **Chains.** When a list of commands does not fit in one program chain, it goes on in
  another chain of commands only, linked from the last command of the one before; a
  block too big for a chain of its own has its commands moved to one more chain, which
  it jumps to. If those commands can go on after their end (the later tests of an
  `and`, when one fails), the moved chain ends in a jump to a new chain that holds
  what follows the block, which the block's own chain also jumps to. When a menu does not fit in its program chain (dvdauthor moves button
  commands of more than one instruction there), the commands of its longest button
  move to a chain of their own, which the button jumps to, until it fits; the menus
  are then placed again.
- **Titlesets.** Scenes are placed in ID order, with their menus. They fill as few
  titlesets as the limits allow, each taking scenes up to an even share of the menus,
  larger shares first, the last taking the rest: 239 scenes of one menu with 98 per
  titleset would make three titlesets of 80, 80 and 79 menus. On a disc with state the
  title and pause menus come after the scenes, and each titleset ends with its part of
  the scene dispatcher; the titlesets then keep room for it, as many menus in each as
  the fullest one's dispatcher needs. The video manager's menu domain holds no
  scenes.
- **First play** sets the registers whose variables start at a value other than 0
  (`Allocation::initialise`), resets the `local` variables of the entry scene, and
  jumps to the entry scene's entry.
- **Remote keys.** On a disc with state, Title jumps to the title menu and Menu to the
  pause menu ([below](#the-remotes-menus)); on a stateless disc both jump to the entry
  scene's entry. Return does nothing: it resumes a title, and the menus have none to
  resume. The backend realises Title with the video manager's title menu and Menu with
  a root menu in each titleset's menu domain, both program chains that only jump. How
  the dvdauthor backend lays these out is in [authoring.md](authoring.md).
- **Registers.** A disc with state uses `g0`–`g2` and the registers holding its
  variables (`gprms_used`), as [laid out below](#registers); a stateless disc uses
  none and compiles exactly as it did before there was state.

### Clips in the menu program

A scene's clips (`Scene::clips`) play each time play goes to the scene, before its
`on_enter` effects and its look: entering the scene enters a menu of the scene's own
that plays them one after another, its cells, and whose post commands jump to the
entry the scene would have without clips. It stores the scene's number first, as a look
does, so that the pause menu goes back to the scene; going back from the pause menu,
or a button that only changes state, shows the look again without the clips. If one of
the clips lasts more than 10 s (`SKIP_AFTER_MILLIS`), the chain has one button,
covering the whole picture (`SKIP`, outlined like the screens' buttons), whose command is the same jump:
Enter skips the rest of the chain. The native writer makes that button link to the
chain's own post commands (`LinkTailPGC`), whatever they are, so that it is the same
instruction in every chain. A look with motion (`Scene::motion`, or a variant's)
is the look's menu playing its clip in place of the still, the look's buttons live, its
post commands jumping back to it, so that it loops. A still look with a sound
(`Scene::sound`, or a variant's: its background sound, `ld_ir::HeldSound`) is the
look's menu with the sound held under its still (`Menu::sound`): the menu's one cell
plays the sound once with the look's buttons live and then holds the still until a
button is activated, so it needs no command of its own and counts as the look's menu.

A look with a cue (`Scene::cue`, or a variant's: music it starts, held in a game
variable, `ld_ir::Cue`) is shown on entering its scene through the entry chain, which
for that look tests the variable: if it holds the cue's music already, the chain jumps
to the look's menu; if not, it sets the variable to the music and jumps to the look's
*cue menu*, which plays the cue's clip in place of the still with the look's buttons
live (its own copy of them), and whose post commands jump to the look's menu (which
holds the look's sound, if it has one, after the cue). A cue of
no music (0) only sets the variable. Showing the look again without entering the
scene (a button that only changes state, the pause menu's *Resume*) goes to the look's
menu, so the cue plays only as play arrives with other music playing, as the game
starts a card's music only when it is not the one playing. A scene with a cue has an
entry chain even with one look and no `on_enter` effects, and a chain that only picks
the look besides.

A button's clips (`Action::clips`, a transition such as a link to another age) play
before its effects and its move: the button's command jumps to a chain of the
button's scene that plays them, made as a scene's chain is, whose post commands (and
skip button) apply the effects and make the move: the resets of the variables it
enters from outside, then the jump. The effects and the resets wait until the clips
have played, so that while they play the state is the scene's own, as the check takes
it (the reset variables' bits are dead there), and a pause during them resumes the
scene as it was before the button (the pause menu's *Resume* goes back to the scene,
not to the chain). Buttons of the scene with the same clips, effects and move share
one chain. The disc's opening (`Disc::opening`) is such a chain of the
entry scene, which goes on to the entry scene's entry; first play jumps to it, after
setting the registers, in place of the entry, so that the opening plays once, and
coming back to the entry scene, or a new game from the title menu, does not play it.

`ld-vm` plays a clip's end as a step of its own, `Key::Wait`: on a menu that plays clips
it runs the post commands; anywhere else it does nothing. The check tries it on every
menu that plays clips, so a chain is reached, left and counted as any menu is, and a
chain without buttons has a way out when its end leads on. The parity test's replay in
libdvdnav knows only the remote's keys (`Key::REMOTE`): it plays through chains and
cues by itself, and takes a look in motion as shown once its cell loops
([authoring.md › Backend parity](authoring.md#backend-parity)). The backend comparison
builds with `--stills-only`.

### The remote's menus

A disc with state has two menus of its own, text screens drawn by `ld_media::TextScreen`
(a heading and a column of items in the bundled Terminus font, on a 640 × 480 picture
mapped into the frame like any still) and compiled as scenes with IDs kept for screens
(`SceneId::TITLE_MENU`, `SceneId::PAUSE_MENU`; `ld_compile::remote`). Their items are
buttons laid out from the top down, the first selected, with an outline and no glyph.

- **Title menu** (Title key): *New game* sets every register of the game state to its
  value at the start of play (`Allocation::initial`, one `mov` per register), resets
  the entry scene's `local` variables and enters the entry scene, as first play does.
  On a disc with save codes, *Enter code* shows the keypad a code is typed on
  ([below](#entering-a-save-code)); without them, the title menu again.
- **Pause menu** (Menu key): *Resume* jumps to the scene dispatcher. On a disc with
  save codes, *Get save code* shows the code of the state play is in, one symbol per
  screen ([below](#the-save-codes-screens)); without them it shows the pause menu
  again. On a disc with pages, *Journal and pages* shows the page carried and the
  pages in each book ([below](#the-pages-screens)); without them, the pause menu
  again.

**The scene register.** Each scene has a number, its place among the disc's scenes
counted from 1, and each of its looks' menus stores it in `g0` before showing its
still. `g0` therefore holds the scene play was last shown in, whatever came between:
the title and pause menus and the dispatcher do not write it, and the native writer's
jumps between titlesets use `g1` instead. Nothing reads `g0` before a scene's menu has
written it, since first play always shows a scene first.

**The dispatcher.** The DVD has no jump to a menu named by a register, so *Resume* goes
through a compare tree on `g0`. Each titleset ends with its own part of it: one case per
scene of the titleset, in number order, `if (g0 == n)` and a link to the scene's resume
menu, which shows it in whatever look the state gives without running its `on_enter`
effects again. Scenes are placed in number order, so each titleset holds a run of
numbers; the pause menu's titleset, whose part *Resume* jumps to, goes on after its own
scenes with one case per other titleset, `if (g0 <= last)`, that jumps to that
titleset's part. The last case of each part has no test. A part longer than a program
chain goes on in the next, as other chains do.

One part per titleset rather than one central dispatcher, because a case within a
titleset is one instruction (a conditional `LinkPGCN`) while a jump to another titleset
under a test is two (native) or four (dvdauthor): per titleset, the other titlesets'
scenes cost one instruction each and one jump per titleset, where a central dispatcher
would pay the jump for every scene outside its titleset. With one titleset the two are
the same.

*Resume* comes back to the menu play was on, in the same state, with the menu's default
button selected; only the scratch register `g1` may differ. `ld-vm/tests/state.rs`
checks this from every state the synthetic disc with state reaches, under both
backends' limits, with titlesets small enough to spread the scenes over several and
program chains small enough to split every list, and for every scene of a ring of 300
scenes spread over titlesets and chains.

**Myst Island.** The lowering with state has 276 scenes; with the disc's own screens it
is compiled into 2,656 menus. Four scenes have 309 menus each, more than a titleset
holds under either backend's limits until the menus no play reaches are pruned, and
the tower map has 183. With titlesets of 512 menus (the native writer takes up to
32,767 program chains per domain) they fill seven; the dispatcher takes 287 commands
in seven chains (23, 15, 12, 4, 60 and 83 in titlesets 1 to 6, and 90 in the pause
menu's titleset 7), where one central dispatcher would take about 476. With titlesets
of 320 menus they fill 16, the last holding only screens, and the dispatcher takes 303
commands in 15 chains against about 495. The 2,211 looks' menus each take one more
command to store the scene number; the title menu's chain takes 7 and the pause
menu's 1. This is printed by the ignored test `ld-compile/tests/real_remote.rs`.

### The save code's screens

The code is shown one symbol per screen (`ld_compile::show_code`): each symbol of the
code is a scene of the disc's own (`SceneId::save_code`), with a text screen for each
value the symbol's bits can take ("Code symbol 2 of 5" over the symbol in large type,
with *Next*, *Pause menu* and *Resume*; the last symbol has no *Next*) and a chain of
commands that entering the scene runs. *Get save code* enters the first symbol's scene
and *Next* the next one's.

The chain works the symbol out from the state registers alone, the codec's layout
(`SaveCodes`) giving where each kept field lies: for each field with bits in the
symbol, `g1` takes the field's register, an `and` keeps those bits (left out when
nothing else is in the register) and a `div` or `mul` by a power of two moves them to
their place in the symbol; `g2` adds the pieces up. The check symbol adds the pieces of
every payload symbol, each multiplied by its symbol's weight, and takes the sum `mod
32`. The checkpoint number, on a disc with several, is the checkpoint of the region of
the scene in `g0` (`Checkpoints::named_in`): `g1` takes the first scene's, and one
`if (g0 >= n)` set per scene where it changes, scenes being numbered in order. A compare
tree on `g2` then links to the screen of the value, one conditional link per value but
the last. Each screen sets `g1` and `g2` to 0 in its pre commands, so the registers
leave the screens as they leave any other. A symbol's screens and chain stay together
in one titleset, so a titleset holds at least 33 menus.

`ld-vm/tests/save_code.rs` plays every state the synthetic disc with state reaches,
given checkpoints, two of them, and a field kept in part: *Get save code* and *Next*
spell the codec's code for the state (`SaveCodes::spell`), under both backends' limits,
over several titlesets and in program chains of three commands.

**Myst Island.** Its code has 6 symbols, for 21 bits; the payload symbols' fields
leave bits unused, so 162 screens and 6 chains, of 39, 36, 35, 6, 44 and 68 commands:
168 menus in all (`ld-compile/tests/real_remote.rs`).

### Entering a save code

The title menu's *Enter code* shows a keypad (`ld_compile::enter_code`), one scene of
the disc's own for each number of symbols typed, from none to the whole code
(`SceneId::keypad`): "Enter code" over a row of dots, as many as the code has symbols
and as many filled as are typed, a grid of the 32 symbols, eight to a row, and *Delete*
and *OK* under it, 34 buttons (`ld_media::KeypadScreen`). The symbol `2` is selected on
entry; the arrow keys move through the grid, down from its last row to *Delete* (left
half) or *OK* (right half), and across between the two.

The code is accumulated a word at a time, three symbols to a word
([design.md › Alphabet and format](design.md#alphabet-and-format)): the first word in
`g2`, the second in `g3`, so a code of up to six symbols can be entered (a longer one is
a `SaveCodeTooLong` error). A symbol button sets its word to its value (the word's
first symbol) or multiplies it by 32 and adds its value, and goes to the next keypad;
*Delete* divides the last symbol's word by 32 and goes back one, and does nothing on
the empty keypad; on the full keypad the symbols do nothing. *OK* on the full keypad
runs the loader (`SceneId::LOAD_CODE`), and before it shows "Code not recognised"
(`SceneId::CODE_NOT_RECOGNISED`), with *Try again* (the empty keypad) and *Title
menu*.

The loader refuses exactly the codes `SaveCodes::decode` refuses, before it writes any
register of the game, so that play left for the title menu can still be resumed:

1. **Check symbol.** `g1` takes the check symbol `c` from the last word, the word is
   divided by 32, and `c × 1024` is added to it: `c` above the rest of the word (at
   most two symbols, ten bits). For each payload symbol, `g1` takes it out of its word
   (`div` by a power of two, `mod 32`), multiplies it by 32 minus its weight, keeps it
   `mod 32` and multiplies it by 1024, and it is added to the last word, less 32 × 1024
   once it reaches that. The top of the last word ends as `(c − Σ wᵢ·pᵢ) mod 32`, so
   the code is refused if the word is 1024 or more; it is then the rest of the word.
   No step passes `0xffff`.
2. **Unused bits.** Each word with bits no field uses is compared with its lowest
   unused bit when the unused bits are its top ones (one conditional link), or masked
   into `g1` and compared with 0.
3. **Ranges.** Each field that can hold a value past its variable's range (`kept`
   fields from their lowest kept bit) or past the last checkpoint is compared with the
   first value too high, masked into `g1` first if another field lies above it. Restore
   rules only give values within range, so nothing needs checking after them.

It then loads the code: every register of the game state takes its value at the start
of play (one `mov` each, as *New game*); each kept field is unpacked into `g1` (a `div`
to its lowest bit, an `and` if another field lies above it, a `mul` when bits are kept
from above bit 0) and written with the field's `write` helper; each restore rule runs
in a chain of its own (its condition and effect compiled as a button's, jumping on to
the next chain either way); `g2` and `g3` go back to 0; and a compare on the
checkpoint number resets the checkpoint scene's `local` variables and jumps to the
scene's entry, which runs its `on_enter` effects and stores its number in `g0`.

`ld-vm/tests/enter_code.rs` types every code of the synthetic disc with state given
checkpoints (32,768 codes of 3 symbols, under both backends' limits and with program
chains of three and six commands): each loads what `SaveCodes::decode` gives, then the
checkpoint's entry, or shows "Code not recognised" with the scene and game registers
unchanged. It also checks *Delete* at every position, the error screen's buttons, and
the keypad's grid. The loader of that disc takes 60 commands in 3 chains (native
limits).

**Myst Island.** Its code has 6 symbols: 7 keypads and the error screen, and a loader
of 161 commands in 8 chains, of 4, 6, 6, 12, 12, 10, 10 and 101 commands: the checks
and the unpacking, six restore rules (two of them putting the generator on buttons
that power the rocket) and the way into the library. The ignored test
`ld-vm/tests/real_enter_code.rs` sets 1,024 states of progress spread over every value
of each progress variable, reads the code the pause menu shows, types it on the keypad
and checks that the loaded progress is what the codec decodes, and the state itself
whenever a code stands for it (185 of them).

### The pages screens

A disc whose IR names its pages (`ld_ir::Pages`: the variable of the page carried, the
pages that can be carried by its values, and the books, each a variable with one bit
per page) has a scene of the disc's own for the page carried and one per book
(`SceneId::pages`; `ld_compile::pages`). Each is drawn by `ld_media::ListScreen`, a
heading, lines of text and a row of actions at the bottom: "Page carried" over the
page's name or "No page", and the book's name over "Pages returned:" and the pages in
it, or "No pages returned yet". The actions are *Next* (the next book; not on the
last screen), *Pause menu* and *Resume*. *Journal and pages* enters the first.

Each screen has a look for each thing it can show, and a chain of commands, entered
first, that picks the look from the state registers as the save code's chains do: `g1`
takes the variable's bits (`and` with the field's bits, or a book's pages' bits, so a
book's other bits, such as "complete", change nothing), and one `if (g1 == v)` link
per look but the last, which any other value shows. So the screens need 1 + pages +
Σ 2^(a book's pages) stills, whatever the number of states, where one still per
combination of page carried and pages returned would need their product. The chains
are one instruction per look, plus one or two.

The screens change nothing. In the original a page is only ever put down where it was
found (or exchanged for the page there), or into its book on the book's own card, so
there is nothing to drop or put back from a menu; the lowering keeps both as the
buttons of the page's place and of the book.

`ld-vm/tests/pages.rs` plays every state the synthetic disc with state reaches, given
the dial as the page carried and the flags as a book: *Journal and pages* and *Next*
show the dial's page and the flags set, and the screens lead back to the pause menu
and to play as it was, under both backends' limits, over several titlesets and in
program chains of three commands; and on a synthetic stack shaped like Myst Island's
library, lowered with state, the page taken, exchanged and put back is the one the
screen shows.

**Myst Island.** The lowering lists the pages some button can put in the hand
(`ld_myst`'s `pages.rs`), and in each book the age pages of its colour among them: on
Myst Island alone, the red and blue library pages and the white page, in two books of
one page each. Its pages screens take 11 menus: 4 looks of the page carried and 2 of
each book, and chains of 6, 4 and 4 commands (`ld-compile/tests/real_remote.rs`). With
every age, the ten age pages, the two fireplace pages and the white page would give
14 + 32 + 32 = 78 looks.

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
video manager and an entry menu of the target titleset, which dispatch on registers.
Both backends do it alike, with the program's scratch register `g1`, set to the number
of the target menu, a dispatcher in the video manager, and the titleset's chapter menu
([authoring.md](authoring.md#the-native-ifo-writer)); dvdauthor runs without its own
jumppad, which did it with `g13`–`g15` and the root menu.

### Navigation commands

The program's commands (`ld_compile::Command`) are backend-neutral: a jump to a menu
(`JumpMenu`), a register set (`Set`: `mov`, `add`, `sub`, `mul`, `div`, `mod`,
`and`, `or` or `xor` of a register with a register or a constant; `swp` exists in the
VM but dvdauthor cannot write it), and a compare-and-skip block (`If`: the next
`then` commands run only if a register compares so with a constant, by `==`, `!=`,
`<`, `<=`, `>` or `>=`; blocks nest). `ld_compile::lower` turns a list of them into
VM instructions, given how the backend makes a jump, as dvdauthor compiles the same
commands written in its language (`if (g3 eq 1) { g4 = 2; jump menu 2; }`):

- a set is one instruction; a set followed, in the same block, by a jump that is one
  unconditional link becomes one set-and-link;
- a block of one instruction with room for a condition (a set or a link) takes the
  test as its condition; any other block is skipped by a `goto` on the opposite test,
  and a no-op is added at the end of the list for a `goto` past its last instruction.

`ld-dvd/tests/state.rs` checks that dvdauthor accepts every kind of command and writes
exactly these instructions.

`ld_compile::nav` is the one definition of the VM's instruction set used by the native
backend and by anything that reads its commands back: a `NavCommand` is an
`Instruction` (no-op, `goto`, `break`, exit, links within the domain, `JumpTT`,
`JumpVTS_TT`, `JumpVTS_PTT`, `JumpSS` and `CallSS` to another domain, selecting a
button, the register arithmetic of `Set`, and `SetLink`, a `Set` and a link in one
instruction) with an optional condition comparing a register with a register or a
constant. `encode` gives its 8 bytes as the VM reads them
([VM instructions][vmi]) and `decode` reads them back. Where a condition goes depends
on the instruction: jumps, calls and button selection can only compare two registers,
a register set compares into a different byte from links, and a set-and-link has no
room for a condition. Random numbers, the system registers other than the selected
button, and the set-and-link forms that compare are not modelled.

### Counting commands

How many commands a program chain holds depends on the backend (`Limits::authoring`);
`CompiledDisc::command_counts` gives them, and `ld-dvd/tests/state.rs` checks them
against the IFOs both backends write. A list of commands counts as `lower` makes it,
with each jump as the backend makes it:

- a jump to a menu of the same titleset is one `LinkPGCN`; a jump to another titleset's
  menu is one set-and-link (`g1` set to the target and a link to the titleset's way
  out) from a titleset, and two instructions (set `g1`, `JumpSS` to the target
  titleset's dispatcher) from first play or the video manager. This is the same with
  both backends: dvdauthor merges `g1 = n; jump menu w;` into one set-and-link.

As the dvdauthor backend writes them (`ld_compile::dvdauthor_pre`), a menu's program
chain holds one instruction to select the default button (if it has buttons), its pre
commands, and its post commands or one exit. A button whose commands take more than
one instruction has them moved into the pre commands, ahead of the menu's own: a
`goto` past them unless `g15` holds the button's number, the clearing of `g15`, and
the button's instructions. The smallest menu needs 2 commands; a menu of 36 buttons
that each take three instructions would need 182. A chain of commands only holds its
pre commands and the exit.

The native writer's menu chain holds one instruction to select the default button,
its pre commands and its post commands. A button whose commands are one instruction
has it in the NAV pack; any other button's command in the NAV pack sets `g1` to its
number and links to the end of the chain, where a jump table on `g1` (one `goto` per
such button but the last) comes before the buttons' instructions, each followed by a
`break` unless it ends in a jump, and the menu's post commands. A menu whose buttons
each take one instruction needs one command. The dispatchers are the writer's own
chains, split so that none holds more than 128.

## Registers

`ld_compile::allocate` lays out the 16 general registers for a disc and a backend:

| Registers | Use |
|---|---|
| `g0` | The program's: the scene play is in, for the dispatcher that goes back to it (`ProgramRegister::Scene`). |
| `g1` | The program's: scratch for reading fields, compare chains and arithmetic, and the target of the native writer's jumps between titlesets (`Scratch`). |
| `g2` | The program's: the first word of the save code being entered, or the symbol being shown (`SaveCode`). |
| `g3` | The program's: the rest of the save code being entered, its second word (`SaveCodeRest`). |
| `g4`–`g14` | Game state: 11 registers, 176 bits. |
| `g15` | The dvdauthor backend's, for button commands of more than one instruction (`Limits::DVDAUTHOR`); game state with `Limits::NATIVE`, which reserves none (12 registers, 192 bits). |

The program's registers come first and stay where they are whatever the backend
reserves.

**Fields.** Each IR variable gets a field: a run of bits in one register, as many as
its range needs (`values - 1` in binary, at least one bit), holding the value as a plain
number. A field never straddles two registers. Two `local` variables share bits when
they can never both hold a value: each is read only in its own scenes, neither is read
or written in the other's scenes, and their scenes are disjoint. Entering a variable's
scenes from outside resets it, which overwrites whatever the other left there. Every
other variable has bits of its own.

**Order.** Placement is first fit, register by register and bit by bit, in an order
that depends only on the disc: `progress` variables (the save-code fields) first, then
`game`, then `local`. Within each, the variables that one button or one scene's entry
changes together form a group and are placed together; larger groups and wider
variables go first, and the variable ID breaks every tie. When a variable finds no
room, `allocate` fails with `TooManyStateBits`, naming it.

**Helpers.** Each field gives the instructions (`Set`: `mov`, `add`, `sub`, `mul`,
`div`, `mod`, `and`, `or` or `xor` with a register or a constant, one VM command each)
for:

| Helper | Instructions | Fewer when |
|---|---|---|
| `read`: the value, from bit 0, into another register | `mov`, `and`, `div` (3) | no `and` if no other field lies outside this one in the register, or the field is at its top; no `div` at bit 0 |
| `isolate`: the field's bits in place, others 0, for comparing with `value << offset` | `mov`, `and` (2) | no `and` if no other field lies outside this one |
| `set` to a constant | `and`, `or` (2) | one when the constant is 0 or all ones, or a `mov` when no other variable that can hold a value at the same time is in the register |
| `toggle` between 0 and 1 | `xor` (1) | |
| `flip` some of its bits, for a variable that holds a set of flags (`flip_bits`) | `xor` (1) | |
| `write` the value in another register (which is lost) | `and`, `mul`, `or` (3) | no `mul` at bit 0; `mov` (and `mul`) when no other variable holds a value at the same time |

Shifts are multiplications and divisions by powers of two. Players stop `add`, `sub`
and `mul` at 0 and `0xffff`, and give `0xffff` for a division by 0; the helpers never
reach either. Players start every register at 0, so `Allocation::initialise` gives one
`mov` for each register whose variables start elsewhere (those that can be read before
they are reset).

**Report.** `build` writes `….registers.json` beside the image
([authoring.md](authoring.md)): each register's use, the bits used in each game
register and the fields in it, and the bits used, before sharing and available in all.

**Myst Island.** The lowering with state has 39 variables (6 `progress`, 19 `game`, 14
`local`) needing 80 bits; with the local ones sharing they take 67 bits in 5 of the 9
registers. This is printed by the ignored test `ld-compile/tests/real_registers.rs`.
For the whole game, with the planned redesigns and the decided resets, the estimate is
136 to 145 bits ([variables.md › Bits](variables.md#bits)): 9 or 10 registers, which
dvdauthor's 11 and the native backend's 12 hold. Built, the whole game takes 154 bits
in 10 registers.

## Reachability checks

`ld-vm` runs the menu program as a player would, one remote key at a time, before any
backend sees it. It runs the backend-neutral program, so its checks are the same under
`Limits::DVDAUTHOR` and `Limits::NATIVE`: how a backend realises a jump (through the
dispatchers both write) is checked by the backend's own tests.

The machine's state is the menu shown, the selected button and the 16 general
parameter registers. Every register is 0 when the disc is inserted, as the DVD-Video
specification starts general parameters, and first play gives the rest their initial
values. A list of commands runs in order until a jump leaves the program chain:

- register arithmetic is that of `Set::apply` (`ld_compile::nav`, shared with the IFO
  writer): 16-bit unsigned values that stop at the ends of the range (an add or a
  multiply past `0xffff` gives `0xffff`, a subtract below 0 gives 0), division
  rounding down, and division or remainder by 0 giving `0xffff`;
- a compare-and-skip block compares a register with a constant and, if the comparison
  fails, skips the commands it guards (as many as are left, if fewer);
- a list that ends without a jump leaves the menu shown with the registers it changed;
  a chain of commands only (a menu with no still) that does so has nothing to show.

Entering a menu runs its pre commands, and a jump among them is taken before the menu
is shown; otherwise the still is shown with the default button selected. A chain may
jump back to itself with other values in the registers; only the same menu with the
same registers is a loop. Stills never end, so post commands never run. On a menu
without buttons only Title, Menu and Return do anything.

`check` explores every (menu, selected button, registers) state breadth first from
first play, trying Up, Down, Left, Right, Enter, Title, Menu and Return in that order.
It only visits register values the program produces, up to a bound (ten million
states by default). Registers can be left untracked (`Options::untracked`): a state that
differs from one already visited only in them is not visited again. By default these
are the two registers a save code is typed into, `g2` and `g3`, since the keypad takes
32 to the power of the code's length codes: the exploration types one code (the first
symbol at each step, which is the valid code of the first checkpoint with no progress),
and the codes of `Options::codes` besides: on a keypad, values of `g2` and `g3` that a
prefix of one of those leaves tell states apart. The loader's other branches are left
to `ld-vm/tests/enter_code.rs`, which types every code. The keypads and the "code not
recognised" screen are explored once, whatever the game state they are entered in
(`Options::keypad_once`, on by default): typing reads no register of the game, and
backing out goes back to a state already visited, so only `g2` and `g3` tell states
apart there. Otherwise the keypads (34 buttons each, one more keypad than the code has
symbols) are visited again for every state the Title key is pressed in; on the
synthetic disc with save codes, that is over four times the states. It reports:

| Finding | Meaning |
|---|---|
| `no_start` | First play shows no menu. |
| `dangling_command` | A command (first play, a remote key, pre, post or a button) jumps to a menu that does not exist. |
| `missing_button` | A default button or an arrow key selects a button the menu does not have. |
| `jump_loop` | The pre commands of menus jump round in a circle, registers and all, so none is shown. |
| `unreachable_menu` | No key sequence from first play shows (or, for a chain of commands only, enters) the menu, nor any other menu of its scene. |
| `unused_menu` | As `unreachable_menu`, but other menus of the scene are shown or entered: a look or a chain of commands the compiler made for a state no play gives, or the values the exploration tried never call for. |
| `unreachable_button` | The arrow keys cannot select the button starting from the default one. |
| `no_way_out` | No button the arrow keys can select leads to another menu; only the remote's Title and Menu keys leave. |
| `runs_past_end` | A chain of commands only runs past its end without a jump. |
| `unwritten_read` | A command reads a register the program has not written (a program register such as scratch, or one the program does not use); the registers holding game state start at 0 by design. |
| `overflow` | Register arithmetic stops at an end of the range or divides by 0; the compiled program never means to. |
| `state_bound` | The exploration stopped at its bound, so states may be missing. |
| `dead_read` | A key press read register bits the exploration was told no play from the scene reads (below). |
| `unconfirmed_menu` | The exploration by components (below) reached the menu, but no play was found on the machine that shows it: it may be for values no play gives together. |

Menus of scenes listed as end screens may have no way out: the build lists Myst Island's
two trapped endings (`ld_myst::end_screens`), whose one button shows the card again and
which the remote's Title and Menu keys leave.

#### Taking the state apart

The game's state is a product: every switch of Myst Island times every lever of the
age play is in. Explored as it is, the whole game does not finish. Four options let the
exploration visit fewer states for the same menus, and `ld_vm::exploration_options`
sets them from where the disc keeps its variables:

- **dead bits** (`Options::dead`): in each scene, the bits of the variables local to
  other scenes (which play resets on entering those), the scratch register, and the
  save code's registers. States that differ only in them are one state. Each key press
  is followed bit by bit through the commands it runs; one whose outcome depends on a
  dead bit is a `dead_read` finding, so a wrong list fails the check rather than
  missing menus;
- **regions** (`Options::regions`): each checkpoint region (an age) whose scenes use no
  game-long variable but those a save code keeps. The rest of the game-long state, the
  island's switches say, is its *frame*: play in the region neither reads nor changes
  it. The region's states are explored once, without the frame; its moves are the key
  presses that, followed bit by bit, keep the frame and depend on nothing in it. Every
  other key press is a way out, and each time play enters the region with a frame not
  met before, the ways out its states lead to are replayed with that frame. So what
  play does past the region is explored for every frame, while the region itself is
  explored once. A way out whose result does not depend on the frame is followed once.
  The scenes outside the ages that keep state of their own (variables local to them,
  such as the combination book's page) are regions too, each group of them that share
  such variables, with every game-long variable they do not use as their frame: the
  book is explored once for its pages, not once for every state of the island it is
  opened in. Their frame holds too the variables that keep the game's progress, and
  those kept over more scenes than theirs; a variable kept for a whole visit of an age
  (the island's match) makes no group;
- **the screens' frame** (`Options::screen_frame`): the disc's own screens (title,
  pause, pages, code screens, keypads) read only the variables a save code keeps and
  the pages', and the scene register. The other bits are their frame, as for a region.
  Shown from outside every region, the areas' bits are in their frame too: a puzzle's
  position does not tell their states apart, and each way back to the puzzle is
  replayed with the position it was left in.
  Shown from a region (an age), they are explored apart from it too, once for each
  value of what they read rather than once for every state of the age: Title or Menu
  pressed in a state of the age is followed through the screens' ways out, replayed
  with that state's frame, and each that comes back into the age keeping the age's
  frame, followed bit by bit, makes the way there and back a move of the age (if one
  does not, or comes back with a bit of the age's frame changed that the screens'
  frame does not hold, the key press is a way out of the age, replayed as the others
  are);
- **areas** (`Options::areas`): the game-long variables that only some scenes outside
  every region use, and that neither save codes nor the pages screen keep: a puzzle of
  Myst Island, say, whose dial only its own scenes read and turn. The variables are put
  in groups, two variables a scene uses in one group, leaving out the *shared* ones:
  those a save code keeps or the pages screen reads, and the game-long ones a scene
  uses with one of those (the marker switches, read at the dock's vault with the
  pages). A shared variable that only the scenes of one group change (the ship afloat,
  which the courtyard's boxes raise and sink) shares nothing: it is a key of that
  group's area (below), and a key press from outside the area pressed again with other
  values of its bits must leave the keys as its own press does. Each group is an area
  of the scenes that use its variables; a group some
  scene uses with shared variables (a puzzle whose card also shows a marker switch,
  say) only if play can go between its scenes without leaving them. Outside an area, its bits do not tell states
  apart, so the island's walks are explored once rather than once for every position
  of every puzzle, and each puzzle adds its own states to the others' rather than
  multiplying them. The exploration keeps the values the bits hold outside the area,
  and notes each key press that enters the area from outside it, or that depends on
  its bits there as the press is followed bit by bit. Once the exploration is done,
  each is pressed again with every value kept, and must lead to a state already
  explored; otherwise it is a `dead_read` finding. This holds when play within the
  area can give its bits each value they leave it with and come back to where it
  entered, as a puzzle that can be set to any position from its own scenes.
  Each such area is also a region of its own, whose frame is every game-long
  variable its scenes do not use (the island's shared state), and whose own bits
  are *loose*: an entry into it is taken as the state of the area it is, which stands
  for every state the area's moves lead to from it and back (the generator's buttons
  in any position, say, with the same breaker tripped), so the puzzle is explored once
  for each such part of it and its ways out replayed for each value of the shared
  state, rather than every position explored once for every value of the shared
  state. An entry the area's moves cannot lead back from is explored as a new one.
  At the end, an entry pressed again with another value of the area's bits leads to
  a state already explored if the area's moves lead to it from an entry followed with
  the same frame. A path into the area is found again by the area's moves from the
  state play entered it in, so the paths stay playable;
- **walks**: the scenes of a checkpoint region left outside every region above that
  use no variable at all (most of the island's walks between its puzzles, switches
  and books) are a region of their own, whose frame is the state kept over them (the
  island's shared state and its puzzles'). Its entries are taken as those of a
  puzzle's region are: an entry is the walk state it is, which stands for every state
  the walks lead to from it and back, so the walks are explored once, and their ways
  out (into the scenes that read the shared state, the puzzles, the ages and the
  screens) replayed once for each such part of them and each value of the frame met,
  rather than every walk explored once for every value of the shared state. A value of
  a puzzle's bits that play takes through the walks is kept as the puzzles' are
  outside them, and the entries into the puzzle pressed again with it at the end;
- **areas within a region**: the variables kept only in some scenes (reset on entering
  them: an age's own, or a panel's controls) that only some of those scenes use, all
  within one region, are put in groups in the same way, and each group is an area of
  the scenes that use it, within the region: the region's other scenes do not tell
  states apart by them, so each of an age's puzzles adds its states to the others'
  rather than multiplying them, and so does each control of a panel shown and set on
  a close-up of its own (the sound receiver's angles, the sound lock's and the rocket's
  sliders). The moves of the region that enter such an
  area, or depend on its bits, are pressed again at the end with each value the bits
  hold in the age outside the area, and each must be a move to a state the region's
  moves lead to from every entry into the age that leads to the state pressed in from
  (so that the age's ways out are replayed from it with every frame); otherwise it is a
  `dead_read` finding. A panel whose check reads every
  control keeps, beside each control, a small flag that it is at the answer, which the
  check reads instead (the rocket's and the sound lock's sliders, the fireplace grid's rows, the
  observatory's dials): the flags are the area's *keys*, its bits' summary that tells
  states apart everywhere. Each value of the area's bits is noted with the keys it is
  met with, and the area's entries are pressed again only with the values met with
  the keys of the state pressed in, so a flag that says "at the answer" is never
  pressed again with a control elsewhere. Of the bits the area's scenes write besides
  its own, those count as keys that the region's moves change only from the area's
  scenes, and a move from outside the area pressed again with another value must
  leave them as it does with its own. A variable that the scenes of one group alone
  change and others only read (whether the observatory's year has centuries, by which
  the years' close-up draws their tens) ties no scene to that group: it is one of
  its keys. A move that, followed bit by bit, keeps the area's bits and the region's
  frame is pressed again once for all the values rather than once for each. A
  variable kept only in some scenes shares its place in the registers with one kept
  only in others (the sound lock's sliders and the sound receiver's angles, say):
  in the scenes of the other, those bits are that variable's, not the area's
  (`Area::elsewhere`), so they tell states apart there, and a scene reading its own
  variable there neither enters the area nor makes a way through the screens and
  back a way out of the age;
- **menu by menu** (`Options::by_menu`): a state stands for every button of its menu
  that the arrow keys select from its own and back, and Enter is pressed on each
  button the arrow keys select.

Each part of a state that is left out is either checked to be unread (dead bits, the
frames' moves), put back where it matters (the frames' ways out), or checked to lead
only to states explored (the areas' entries), so the menus reached are those the
exploration of every state reaches. `ld-vm/tests/explore.rs` checks this on a small
game of an island and an age, whose two puzzles explore 191 states taken apart (104
with neither, 152 and 150 with one each; against 112,692 for every state), as do a
book of 12 pages that only its own scene keeps and a puzzle whose door shows a switch
read with the age's page, 182 (against 120,248), and finds a puzzle that play cannot
set back from within its own scenes. A walk of six scenes that read nothing, with a
counter of 8 values in the island's shared state, explores 284 states taken apart
(704 with the walk outside every region; against 28,542 for every state). A panel of
two controls of 8 positions each, checked by their flags, explores 168 states taken
apart (against 83,888), and the controls' areas fail once
something else changes the flags. A lever of the age that shares its bits with a
panel's control adds its 36 states once, rather than once for each of the 8 values
of a counter of the island (310 states taken apart, against 102,152 for every
state). The paths are then the arrow keys
and presses of the way the exploration found, played out and checked on the machine:
the same on every run, but not always the shortest.

If an area's entries lead elsewhere (a puzzle play cannot set back from within), the
check reports `dead_read`; while the build took the state apart this way, it then
explored the disc again with that area's state kept whole.

On the real disc, three areas were found (the island's puzzles lowered then: the
courtyard boxes, 8 scenes, the dock imager, 7, and the breakers, 2, which with the
generator lowered take in its card, its close-ups and the rocket's door, 14 scenes
that play cannot set from one another, so the area is likely kept whole; the cabin's boiler and the tree are
not one, as save codes keep the pilot light and so share the valve and the tree with
the island's state; nor, once lowered, are the courtyard boxes, whose cards raise and
sink the ship, which save codes keep, so that the boxes join the island's shared
state), and six groups of scenes with state of their own are regions, among
them the combination book. The areas do not change the states visited yet, as play
does not leave those puzzles in another position than it found them; the regions take
the check from 4,865,709 states to 3,260,680, with the same menus, in about 23 s per
round in a release build instead of 69 s, and 1.2 GB instead of 2.9 GB. What still
grows as a product is the island's state that save codes or the pages screen keep, with
the marker switches read with it at the dock's vault: 17 variables, with which every
island scene is explored (20,480 states each), and more once the pilot light is kept
in save codes, as the match, the gas valve and the tree are read with it. Play that can raise the clock tower's
bridge takes the check past its bound: with the clock's wheels and button lowered, it
stops at 10 million states (about 65 s to compile and check, and 3.5 GB, in a release
build), so the build warns, prunes nothing and keeps all its menus: 4,368, and 4,714 in 6
titlesets once the cabin's boiler and the tree are lowered too (the check then takes
about the same time and memory), 4,792 with the cabin safe, 5,041 with the dock imager,
whose 100 selections and erased recordings, though an area of their own, take the
check to its bound in about 90 s rather than 55 s (3.6 GB, about the same), and 5,295
with the generator, whose buttons, voltage and breakers reach the rocket's cards
(compiling and checking to the bound in about 55 s, 4.7 GB at the peak of the whole
build), 6,113 in 8 titlesets with the rocket, whose panel and the close-ups of its
sliders take 816 of them (about 51 s, 3.6 GB at the peak; 2,552 menus not reached), and
7,012 in 9 titlesets with the observatory, whose panel and the close-ups of the parts of
its date take 899 more (about 137 s, 3.7 GB at the peak; 4,251 menus not reached, the
exploration spending its ten million states on more variables), 7,022 with the
courtyard boxes, whose cards take 32 and reach the ship's cards and Stoneship (about
130 s, 3.9 GB at the peak of the whole build; 4,213 menus not reached), and 7,073 with
the library journals, whose pages take 51 more (about 133 s, 3.9 GB at the peak;
4,217 menus not reached; their page is the combination book's variable, local to the
book cards, and the game's state takes 143 of the 192 bits), and 7,284 with Channelwood's
water, whose valves, levers and the cards behind them reached take 211 more (about 40 s
to compile and check, 4.8 GB at the peak of the whole build; 6,086 menus not reached:
the exploration spends its ten million states differently with the age's water in
them; the valves are the age's own state, reset on entering it and sharing bits with
the other ages, so the game's state still takes 143 of the 192 bits), and 7,302 in 10
titlesets with Mechanical's elevator rotation, whose room's ten steps and the
elevator's car, shaft and the fortress's top beyond its door take 18 more, Mechanical
going from 123 scenes to 132 (about 37 s to compile and check, 4.8 GB at the peak of
the whole build; 6,081 menus not reached; the step is the age's own state, so the
game's state still takes 143 of the 192 bits), and 7,378 with Mechanical's fortress
rotation, whose speed lever lets the lowering reach the islands at the stairs' foot in
the other three directions, Mechanical going from 132 scenes to 195, in 273 menus (about 37 s to compile and check, 4.8 GB at the peak of the whole build; 6,154
menus not reached; play reaches 129 of Mechanical's scenes, not the rotation room nor
those islands, which it reaches only through the escape from the elevator; the
direction is the age's own state, so the game's state still takes 143 of the 192
bits), and 7,382 with the escape from the elevator, whose middle button at the top
waits with the countdown started and rides down, and whose stepping out opens the way
to the rotation room (about 38 s to compile and check, 4.8 GB at the peak of the whole
build; 6,073 menus not reached; the elevator's floor and the countdown are the age's
own state, so the game's state still takes 143 of the 192 bits), and 7,480 with
Mechanical's code lock, whose card and the close-ups of its four wheels take 92 menus,
and whose button opens the staircase down to the book back to Myst Island, Mechanical
going from 195 scenes to 207 (about 38 s to compile and check, 4.7 GB at the peak of
the whole build; 6,984 menus not reached: the wheels are kept only on the lock's cards
and start again each time the lock is entered, so elsewhere their bits do not tell
states apart, but the exploration still spends its ten million states differently;
the game's state still takes 143 of the 192 bits), and 7,705 with Selenitic's sound
receiver, whose card and the cards of its other four sources take 223 menus,
Selenitic going from 147 scenes to 151 (about 34 to 50 s to compile and check in a
release build, 4.7 GB at the peak of the whole build; 7,207 menus not reached, the
check reaching none of Selenitic's scenes before its bound; the five angles' 39 stops
each are kept only on the receiver's cards, so elsewhere their bits do not tell states
apart; the game's state still takes 143 of the 192 bits), and 7,873 with Selenitic's
sound lock, whose card and the close-ups of its five sliders take 108 menus, and whose
button opens the door to the age's linking book back to Myst Island, Selenitic going
from 151 scenes to 204 (about 40 to 46 s to compile and check in a release build, 4.7 GB
at the peak of the whole build; 7,375 menus not reached, the check again stopping at
its bound; the sliders and the bitmask of those at the engine's notes are kept only on
the lock's cards, so the game's state still takes 143 of the 192 bits), and 8,219 in 11
titlesets with Selenitic's maze runner, whose cockpit takes 290 menus, one for each of
the car's positions, and whose door opens onto the stations at the maze's ends,
Selenitic going from 204 scenes to 223 (about 33 s to compile and check, 4.7 GB at the
peak of the whole build; 7,722 menus not reached, the check again stopping at its
bound; the car's position is the age's own state, 9 bits shared with the other ages'
own, and the compass is computed from it, so the game's state still takes 143 of the
192 bits), and 8,619 with Stoneship's pump, lighthouse, generator and compass rose,
whose lowering opens the way through the lit ship's cabin to the book back to Myst
Island, Stoneship going from 64 scenes to 181 (about 38 to 41 s to compile and check in
a release build, 4.7 GB at the peak of the whole build; 7,731 menus not reached, the
check again stopping at its bound; the power, the chamber's light and the
lighthouse's state are the age's own, shared with the other ages' own, so the game's
state still takes 143 of the 192 bits), and 8,644 with D'ni's ending, whose room shows
Atrus asking, away and back, and whose Myst book on his desk now opens, D'ni going from
25 scenes to 27 (about 36 to 43 s to compile and check in a release build, 4.8 GB at
the peak of the whole build; 7,756 menus not reached, the check again stopping at its
bound: play from the island could not yet reach D'ni, only a save code naming its
arrival could; the ending, the page held and the books are the game's progress, so the
game's state still takes 143 of the 192 bits), and 8,860 with Myst Island's fireplace,
whose grid opens at the engine's pattern onto its two pages and the green book to D'ni,
Myst Island going from 340 scenes to 393 with the grid, its two halves, a close-up per
button and the hidden room (about 37 s to compile and check in a release build, up to 59 s while the other
standard's stills encode, 4.6 GB at the peak of the whole build; 7,972 menus not
reached, the check again stopping at its bound; the six rows are the grid's own and
reset as play enters it, so the game's state takes 146 of the 192 bits), and 9,019 with
every age's pages and the hotspots no puzzle lowered (Stoneship's chests of drawers and
its cabin door, Channelwood's bed drawer and holoprojector, Mechanical's thrones), less
the hotspots wholly under an earlier one, Stoneship going from 181 scenes to 182 (about
34 s to compile and check in a release build, against 48 s for the build before it
measured the same way, 4.6 GB at the peak; 4.7 GB at the peak of the whole build; 8,114
menus not reached, the check again stopping at its bound; the drawer open and the bed
drawer are card state and the recording and the thrones' panels the ages' own, so the
game's state still takes 146 of the 192 bits), and 9,021 with the two losing cards a
fireplace page put in its brother's book ends the game on, each a button that shows the
card again (about 33 to 38 s to compile and check in a release build, 4.7 GB at the
peak of the whole build; 8,116 menus not reached, the check again stopping at its
bound; the game's state still takes 146 of the 192 bits). With the fireplace's rows
and the observatory's parts each keeping a flag that it is at the answer, and the
island's puzzles and the screens shown from them taken apart from its shared state, the
build has 9,807 menus in 13 titlesets and the check still stops at its bound (about
170 s to compile and check in a release build, 7.3 GB at the peak; 5,077 menus not
reached, and play now reaches the trapped endings; the game's state takes 152 of the
192 bits): the generator's close-ups take the most states, over 500,000 each, as the
1,024 positions of its buttons are explored once for every value of the island's
shared state met. With each island puzzle a region whose bits are loose, and shifts
and additions above a frame's bits followed bit by bit (so that a puzzle's dial at
the top of a register is no way out of its region), the generator's close-ups take
about 28,000 states in all, and the check still stops at its bound (about 320 s to
compile and check in a release build, 6.9 GB at the peak; 4,330 menus not reached):
the island's walks take 4.7 million states, for over 63,000 values of the island's
shared state met (the marker switches, the pages, the pilot light, the rocket's
power, the ending and the match), and Mechanical's code lock 2.5 million, as the
exploration now reaches more of the age. With the island's walks a region (171
scenes), the check does not finish within its bound of ten million states on this
machine: it passes 9 GB in about half an hour. Bounded at five million states it
takes about 810 s and 6.2 GB: the walks take 0.25 million states for about 23,000
values of the island's shared state met and still growing, the island's scenes that
read the shared state 0.64 million (about 22,800 each for the clock's views and
switches), the island's puzzles 0.32 million, and the disc's screens 1.9 million,
most of them shown from Selenitic, as ways out of the age replayed for each value of
the island's state rather than ways there and back; the observatory's close-ups 0.8 million and
Mechanical's code lock 0.5 million. Selenitic's sound lock and sound receiver keep
their controls in the same bits (each panel's own, reset as play enters it), and each
panel's areas held those bits in the other panel's scenes too, so that coming back
from the screens there read an area: with the bits each panel's own in its scenes,
the screens shown from Selenitic are ways there and back, and bounded at five million
states the check takes about 280 s and 3.8 GB (3,948 menus not reached). Bounded at
ten million it takes about 570 s and 8.8 GB at the peak, and still stops at the
bound (3,929 menus not reached): Mechanical takes 2.9 million states (0.64 million
for each close-up of the code lock: its wheels for each value of the game's progress
met), the island's scenes that read the shared state 2.4 million (about 62,000 each
for the clock's views), the island's puzzles 0.9 million and its walks 0.85 million
(over 62,000 values of the shared state for each part of the walks), the
observatory's close-ups 0.8 million, the screens shown from Selenitic 0.58 million
(once for each of its scenes and each value of the progress met) and the fireplace
0.44 million. With the clock's
time held fixed and the bridge raised from the start, island scenes pass 120,000 states
each and the check stops at a bound of 18 million states (7 GB) without finishing: the
eighth marker switch, behind the bridge, doubles the group, and the gears, the stairs
to Mechanical and its pages follow. The time itself cannot be an area: it is shown on
five cards across the island and on the bridge with that switch, none of which can set
it, so it joins the group too ([puzzles.md](puzzles.md#myst-island-the-clock-tower)).
So the build no longer takes the state apart this way: it takes it apart by
components, which finishes and prunes (below), and these options are left to the
tests that compare them with the exploration of every state.

#### Taking the state apart by components

`ld_vm::component_options` takes the state apart further, at the price of exactness
(`Options::components`): each variable is a *component*, kept in the scenes it is
local to or in every scene, except that the variables of the same life that a button
changes together (other than each to a constant) are one component while their
values together number at most 4,096 (a dial and the flag that it is at its answer).
So are, within the same bound, a variable a button steps (changes other than to a
constant) and the variables kept in the same scenes that the button is shown for: the
tree rises only with the boiler's pilot lit and the valve past the balance, so the
tree, the valve and the pilot are one component, whose values are only those play
gives together.
A variable whose values are a power of two may hold fields side by side (a flag for
each of a panel's controls): its *pieces* are the bits its buttons change together,
a bit that is flipped somewhere being one piece even where it is stepped, and pieces
rather than whole variables are merged, from the fewest values together up, so that
each control is one component with its own flag.
The exploration tells states apart by menu and dead bits only (a state so told apart
is a *node*), and keeps for each node and each component its menu keeps the set of
values that reach the node. A key press is made with values that reach its node;
followed bit by bit, it reads some bits of some components, and it is made again with
each value of the first such component that reaches the node and differs in the bits
read, and so on, so that a press that reads one bit of a component is made twice, not
once for each of its values. The values flow along the moves found: a run passes on to
the node it leads to every value of a component at its own node that holds the bits
of it the run read as the run's own value did (all of them, if it read none), changed
as the run changed its own in place (a flipped bit, say); a value it leaves in a
component otherwise (a constant, or one made from the bits read) reaches that node
alone. A value new at a node is passed on by the runs already made there, and pressed
again only on the node's key presses whose runs read that component, and not on those
whose runs read only bits it shares with a value already pressed there. So a menu is
explored with the values that reach it, not with every value its components take
anywhere: a close-up's button shown only with its control one short of the answer is
pressed with that position alone. The exploration stands for every state play
reaches, and for some it does not: values of different components that reach a node
apart are explored together. A menu reached only that way is kept, not pruned.

The disc's own screens are told apart by the scene play was last in (the scene
register), as their components are that scene's, and within them the values first met
stand for the others: every value is passed on, so that their ways out are made with
every value. So the save code's screens would show only the code of the values first
met. They are explored a second time *by save point*: a press into them (*Get save
code*) is made again with each value of the components it reads, as a press of the
game is, and leads to nodes of those screens told apart not by the scene but by the
save point the scene register names. The code's chains read the register only to
compare it with constants (the first scene of each save point), so the exploration
takes the bounds from their commands and tells values apart by their place among them;
these nodes keep the components in the registers the chains read. They are explored
as the game's nodes are, but a way out of them is not followed: every screen of a
symbol has the same buttons, so it leads where the same press leads from the screen of
that symbol reached with the values first met, which passes every value on. (If the
chains read the register otherwise, or a symbol's screens differ, they are explored
only as before.) So each symbol's screens are explored with every code play shows,
once for each save point rather than once for each of the game's 1,416 scenes they
are shown from. The witness search reaches such a screen from where play entered the
screens: they change no state, so the values a press there needs are made to hold
before entering them, and the presses from there made again. It takes these nodes
only once it has done with every other, with budgets of their own: their ways out
lead into the game's nodes, and taken with the others they used up the few moves into
each node the search tries, and its budgets, on presses play makes only through the
screens.

Following bit by bit, a test against a bound whose low bits are 0 depends only on the
bits above them (`x < 0x400` on bits 10 and up), and a field read into the scratch
register, stepped and written back keeps the bits the step leaves in place, so the
observatory's flag of each part, stepped by its digit of a 12-bit variable, is read
by its digit alone. A bit known to be clear is set by flipping it (the lowering's
`AddBit`, the generator's buttons), which carries into no other bit. A test that a
register equals a constant, where it does not, depends on one bit that differs alone,
as every run that holds that bit the same differs too: one that tells nodes apart or
whose value is already given, where there is one. So a press that compares a
register holding two variables with a constant is made a few times for each variable,
not once for every pair of their values. A test that a field is at least some value
bounds none of its bits, so a field stepped down where it is at least the step (a
clamped subtraction) still holds its own bits after it. Each register also keeps a
number its value is at most in every run that decides the same way (a field read
through its mask, stepped, or bounded by a test), and the bits above that number hold
0: so a dial stepped round past its last value (`x + 1`, then `x - n` where `x >= n`)
never reaches the bit above its field, which another variable may hold, dead there.
The presses to make again are
queued once for each press and component, each going through the new values that
reach its node in the order met, rather than once for each new value.

The paths are then looked for on the machine (a *witness search*): from first play it
follows the moves found whose values the play holds, and for the others goes first to
where play gives the values they need (along the presses that first made each value,
finding the way again after each press, or by a short search on the machine near
where play is), presses there and comes back. A menu with no play found is reported
(`unconfirmed_menu`) with the way the exploration found, which need not show it.

`ld-vm/tests/explore.rs` checks it against the exploration of every state on each
synthetic game above: it reaches every game menu that one reaches, finds play for
each of them, and reaches no other but where its values were met apart: the dial's
scene at positions that play gives only in the door's scene, which the walks between
them pass on. A panel's close-ups are explored only at the looks play gives: a
button shown only with its control one short of the answer is pressed with that
position alone, whether the flags are added and subtracted or flipped. Its two
puzzles explore 103 states by components, against 112,692 for every state. A
control that goes round past its last position, below the bit of another kept only in
another close-up, reads nothing dead in its own. Every screen of the save code that the
exploration of every state reaches is reached, and play found for it; with a counter
of progress of 16 values kept in codes, each scene of a walk sharing a save point adds
8 states, fewer than the counter's values
(`the_save_codes_screens_are_explored_once_for_each_save_point`).

On the whole game (9,807 menus), with the generator's buttons flipped and the
observatory's flags read by their digits, the exploration by components finishes:
24,767 states in about 1,320 s, 3.1 GB at the peak (release build, 116 components):
about 400 s exploring and the rest in the witness search. It reaches 7,751 menus: 1,019 of the scenes' looks are unused
and no scene is unreachable. Play is found for 3,203 of the menus; the other 4,548
are reported as unconfirmed, as the witness search stops at its bounds (four million
states searched, 200 million steps) rather than because they are out of play's
reach. It reads nothing dead, and every menu has a way out. Exploring the save code's
screens by save point (11 bounds, so 12 classes of the scene register) adds 3,014
states, 27,781 in all, and the peak grows to 3.4 GB. It reaches the same 7,696 menus
of the game's scenes and 125 more of the code's screens, 180 of the disc's own in all.
Taking those screens' nodes with the others, the witness search found play for 606
fewer of the game's menus; taking them last, with an eighth of the budgets, it finds
play for as many as before (4,527 of the game's menus unconfirmed, 4,671 menus in
all) and for none of the new screens, in about 30 s more: 1,550 s in all, about 630 s
exploring and 880 s in the search of the game's nodes. No menu kept changes.
Before the tree was taken with the valve and the pilot, it reported `no_way_out` on
three looks of the alcove inside the tree (4630): the tree below the island with the
boiler's pressure in balance, where only the release is shown, and it shows the
alcove again. Play never gives that state (the valves are outside the tree, and the tree leaves the island or
the bottom only out of balance; the exploration of every state of the stack of
`ld-vm/tests/tree.rs` never shows those looks): the disc's screens keep for the scene
the values of all its looks, met apart, so that coming back from them brought a
tree's position from one look together with a valve's from another, and the pilot
out, met with the tree at the bottom, with the tree at the island. Telling the
screens' states apart by the menu they were entered from does not remove it alone:
values met apart are paired within the game's own menus too. Taken together, the
three take only the values play gives them together, and `ld-vm/tests/tree.rs` checks that the stack explored by components has
a way out of every menu.

Most of the whole game's 1,550 s was spent finding again what was known. The
exploration passed each run's values on along flows it already had (526 million flows
added, 499 million of them known) and passed the values at a node along a new flow one at a time, most
of them already where it led; its tables are only looked up, so they now take a
simple fast hash rather than the standard library's, a new flow passes on only the
values its node has that the node it leads to lacks (a bitset test, all at once where
it changes none), and the last few flows of a node are compared before the table is
looked in. The witness search spent about 630 s looking for the same ways between a
component's values again (up to 4,096 values each time, 172,589 times); it now looks
for each once and spends the same steps of its budget again each time it is asked, so
that it finds what it found before, and finds its routes through the nodes with marks
rather than ordered sets. On the whole game it takes 675 s instead of 1,550 s: about
485 s exploring and 190 s searching, with the same 27,781 states and the same paths
(3.5 GB at the peak).

The build (`compile_pruned`) checks the whole game this way. It compiles it twice: the
first check leaves out 854 menus of looks no play shows (no scene is unreachable), and
the second, on the 8,953 menus left in 10 titlesets, finds nothing more to leave out.
Of the 7,751 menus it reaches, play is found for 3,462 and 4,289 are kept unconfirmed;
the other menus kept are the disc's screens, kept whole, and chains of commands. It
is the same for PAL and NTSC. Compiling and checking takes about 1,570 s for each
standard (1,573 s for PAL; each `build` checks its own program), as only the second
check looks for play (about 370 s exploring in each round and 800 s searching in the
second); when both looked for play it took about 2,700 s (2,692 s for PAL, 2,707 s for
NTSC). The whole build peaks at 3.2 GB (release build). With the save code's screens
explored by save point (27,781 states in each round), it leaves out the same 854
menus and compiling and checking took 2,265 s for PAL and 2,436 s for NTSC, at a peak
of 3.8 GB; with the exploration and the witness search finding again less of what was
known (above), the same check takes 1,078 s for PAL and 1,084 s for NTSC (whole builds
1,200 s and 1,219 s), at a peak of 3.8 GB, and the disc is the same:

| Age | Menus before | Menus after |
|---|---:|---:|
| Myst Island | 6,839 | 6,063 |
| Stoneship | 521 | 508 |
| Mechanical | 394 | 391 |
| Selenitic | 931 | 886 |
| Channelwood | 763 | 759 |
| D'ni | 58 | 46 |

What it reaches beyond the exploration of every state (bounded at five million
states, 4,873 menus of the game's scenes) is mostly likely play's, though no play was
found for it: the clock's views at each of its 144 times (1,428 menus), which play
sets freely, and scenes the bounded exploration never got to (the tree's scenes,
about 290 menus, among them). With the values kept for each node, the fireplace's
close-ups (480 menus), the rocket's sliders (175) and the sound lock's close-ups are
explored only at the looks play gives; before, a node's presses were made with every
value its components met anywhere, so a button shown only with its control one short
of the answer was pressed with the control elsewhere. A test that a field is at least
a bound was also taken as no run's way, which left the field's bits as constants
after a clamped subtraction: the fireplace's flags then took values no press gives.

### Pruning the menus no play reaches

The compiler makes a menu for every look a scene's conditions can give, whether or
not play gives it. `ld_vm::compile_pruned` compiles the disc, checks it with the codes
of every checkpoint (with each progress variable at its initial value) added to those
the exploration types and the state taken apart by components (above), and compiles it
again (`ld_compile::compile_keeping`) without what the check found no play reaches,
until nothing more is left out:

- a scene's looks no play shows while it shows others (`unused_menu`): the scene makes
  menus only for the looks shown, and its chains pick among those;
- the scenes no play reaches at all (`unreachable_menu`), other than the entry and the
  checkpoints, with the buttons that lead to them (shown only in looks no play shows).

This leaves the program the same in every state play gives: the exploration by
components stands for every state play reaches, and a menu it reaches is kept whether
or not play is found that shows it (its `unconfirmed_menu` finding is reported as
allowed). Only the last round, which finds nothing more to leave out, looks for play
on the machine (the witness search, `ld_vm::check_confirming`): the others need only
which menus the exploration reached, and their report would be dropped. The disc's
own screens (the code and pages screens, the keypads and the loader) are kept whole,
as their menus follow from codes and pages the exploration samples, and so are a scene's chains of
commands that no play enters (the far ends of tests that never pass, which go with the
looks): their `unused_menu` findings are reported as allowed. If the exploration stops
at its bound, nothing is pruned, and the `unused_menu` and `unreachable_menu` findings
are reported as allowed, since states may be missing. `build` compiles a disc with
state this way.

A disc whose menus fit the limits only once pruned (under `Limits::DVDAUTHOR`, the
whole game: before pruning some scenes have more than 98 menus; under either, a scene
with a clip for each of many states that play mostly does not reach, such as the clock
tower's gears, may have more looks than a titleset holds and clips that could take more
bytes than its menus hold) is compiled for the exploration with titlesets as large as a
menu domain can be (32,767 program chains) and no bound on their bytes, which change
only where the menus are placed, not what they are or how many commands they hold. Once
a round prunes nothing more, the disc is compiled under the real limits and checked
again, and that round's report is the one returned; if it still does not fit, the error
is the limits' (`TooManyMenus`; `SceneTooLarge`, which names a scene with more menus than
a titleset has room for; or `ClipsTooLarge`, one whose clips could take more bytes than
it holds). Placement fills each titleset up to an even share of
the menus, or less where the next scene would not fit, which it leaves to the next
titleset. Each kind can be allowed,
which reports its findings apart without failing the checks. The report also gives the
shortest key sequence to each menu, ending with the registers it leaves (for a program
that uses any), as JSON or as one line per menu
(`titleset 2 menu 2 (scene 40): Right Enter Enter`), for trying the disc on a player.
Where a scene has several looks, the line names the variant by the start of its
still's hash and the IR buttons shown
(`titleset 1 menu 2 (scene 10, still 0b0b0b0b0b0b, buttons 0 1 2): Left Enter`).

`Vm::run` replays a script of key names (separated by white space, `#` starting a
comment) from first play and returns the trace of states, for scripted walkthroughs.
`ld-vm/tests/state.rs` plays the synthetic disc with state against the IR's own
semantics from every state play reaches, *New game* and *Resume* included, checks that
Menu then *Resume* comes back to where play was from every state, and scripts the
lever that opens its dial room; `ld-vm/tests/registers.rs` checks every command against values worked out by
hand. `ld-vm/tests/vault.rs` and `real_vault.rs` play Myst Island's marker switches and
dock vault ([puzzles.md](puzzles.md#myst-island-the-marker-switches-and-the-dock-vault)),
and `tower.rs` and `real_tower.rs` its tower rotation
([puzzles.md](puzzles.md#myst-island-the-tower-rotation)), finding the keys from goals (walk to a scene, use a hotspot) in `tests/common` and
replaying them as scripts.

`ld-vm/tests/real_walkthrough.rs` plays the whole game, every age lowered into one
disc and compiled as `build` compiles it, to each of its endings: the good ending
through every age, with the code the pause menu shows typed back in on the title
menu's keypad at each age's arrival, in D'ni and in the library; D'ni without the
white page; and each fireplace page given to its brother's book. It finds the keys by
goals, writes each ending's script to `work/walkthrough/<ending>.keys`, and replays
the files with `Vm::run_file` on the disc compiled for PAL and for NTSC. The scripts
name nothing but remote keys, yet they are a path through the game's cards and puzzle
answers derived from its data, so, as decided, they stay in the ignored `work/`
directory and are never committed; CI plays the synthetic disc's own walkthrough
instead (`ld-vm/tests/walkthrough.rs`).

`ld-vm/tests/check.rs` checks a synthetic disc of 10,000 menus, more than dvdauthor's
9,702, compiled under `Limits::NATIVE` into 10 titlesets.

Before the island's puzzles and the ages' were lowered, the whole game
([lowering.md › The whole game](lowering.md#the-whole-game)) compiled
into 3,850 menus in 5 titlesets under `Limits::NATIVE`, past dvdauthor's ceiling then
(3,822) and its 98 menus per titleset: four Myst Island scenes have 309 menus each.
Explored state by state it did not finish (Myst Island alone passed 30 million
states). Taken apart, its check explored 3,260,680 states and reached every scene that
play could reach, and pruning left 1,524 menus in 2 titlesets, the same for PAL and
NTSC:

| Age | Menus before | Menus after |
|---|---:|---:|
| Myst Island | 2,633 | 774 |
| Stoneship | 82 | 60 |
| Mechanical | 181 | 131 |
| Selenitic | 183 | 183 |
| Channelwood | 532 | 147 |
| D'ni | 32 | 25 |
| The disc's own screens | 207 | 204 |

125 scenes no play reached were left out, most of them behind puzzles not yet lowered.
Most of the states were Myst Island's and its screens', and about 281,000 the other
ages', each explored once for every state of the island. With every puzzle lowered,
the game has 9,807 menus, and the build checks it by components
([above](#taking-the-state-apart-by-components)), which left 8,953 menus in 10
titlesets, and leaves 8,991 since six scenes are split into copies
([below](#scenes-split-into-copies)).

### Scenes split into copies

A scene's menus stay in one titleset, and dvdauthor's titlesets hold 98, so no scene
may have more than 98 menus, its chains of commands included. Six scenes of the real
disc had more without any change to what they show, their looks multiplied by one
variable (the clock tower's views and the observatory's close-ups are redesigned
instead). Each is split, unseen by the player, into copies by ranges of that variable
(`Disc::split_scene`, in `ld-ir/src/split.rs`; the scenes and ranges are in
`ld-myst/src/copies.rs`, applied at the end of the lowering):

- each copy is a scene of its own, with only the stills and buttons the scene shows
  while the variable is in the copy's range. Its conditions read the variable as if it
  were held to the range (a value below it as the first, one above it as the last), so
  every look the compiler can make for a copy is one the scene shows in that range;
- every button that went to the scene is cut into one part per copy the variable can
  arrive in after the button's effects (and the reset of a variable local to the
  scene, which the move may make), each shown only for the values that arrive there;
- a button of the scene that went nowhere and changes the variable is cut into a part
  that stays and parts that go to the copy of the new value. The scene's `on_enter`
  effects move onto the buttons that went to it, so going from one copy to another
  does not run them; an effect on a variable that the way in resets is left out,
  which is the same only when it gives the variable its initial value back, and a
  scene for which it does not, or that play starts in or a save code loads, is not
  split. Variables local to the scene are local to every copy, and save code regions
  list every copy;
- the first copy keeps the scene's ID; the others have the card's ID in the lower 16
  bits and the copy's number, with the top bit set, above it (`ld_myst::original_scene`
  gives the scene a copy is of).

| Scene | Split by | Copies (first value of each) | Menus before | Menus after |
|---|---|---|---:|---:|
| Selenitic 1191, the maze runner's cockpit | the car's position (9 places each) | 0, 72, 144, 216 | 334 | 88, 89, 87, 87 |
| 4297, the generator room | the voltage | 0, 40 | 166 | 83, 83 |
| 4059, the combination book | the spread | 0, 75 | 154 | 77, 77 |
| 4709, the dock imager's panel | the selection | 0, 34, 67 | 230 | 73, 68, 71 |
| 4378, the tower map | the tower's position | 0, 2, 4 | 183 | 73, 73, 36 |
| 45300–45304, the rocket's slider close-ups | the book on the panel (put away; shown or open) | 0, 1 | 109 to 115 each | 38, 74 each |

The ways in that read the variable to choose a copy gain a look for each copy they can
lead to: the cockpit's two ways in (1187, 1189), the generator room's (4299, 4319 and
the close-ups of its ten buttons, from 8 looks each to 10), the imager panel's (4705, 4710)
and the tower map's (4367). The book and the rocket's close-ups need no choice: the
book's spread is the card's own and every way in opens it at the first spread, and
every way into a slider's close-up puts the book away.

Measured on a native PAL build of the whole real disc, with a scene's menus being its
looks' menus and the chains of commands that follow them, as the build's paths file
lists them: the six scenes' 1,642 menus became 1,625 in 20 scenes, and the ways in
gained 51 (21 on the five cards that lead in, 30 on the generator's close-ups, 8 or 9
menus each before and 12 after). The disc has 8,991 menus in 10 titlesets, 38 more
than before (4 from pruning that differs elsewhere), with 832 left out by pruning (854
before) and 29,238 states checked. The tree chamber, 4642, is the largest scene not
redesigned, at 94 menus as before; the largest copy has 89. Every scene over 98 was
one of the clock tower's eight views or the observatory's close-ups 45002, 45003 and
45005, which are redesigned instead (below).

### Scenes redesigned under 98 menus

Two puzzles drew a control's state on cards whose other state multiplied it, and are
redesigned as the combination panels are, each control's state drawn only on a
close-up of its own ([puzzles.md](puzzles.md#myst-island-the-clock-tower),
[the observatory](puzzles.md#myst-island-the-observatory)):

- the clock tower's eight views drew the face at each of the 144 times, with the
  bridge or the clock tower's marker switch (151 to 309 menus each). They draw it at
  twelve o'clock; each hand's time is drawn on a close-up of its own (40030, 40031),
  a copy of the shore's card that a press of its wheel shows;
- the observatory's close-ups drew their part by the lights, and the year's two
  close-ups a hundred values each (45002 at 210 menus, 45003 at 232, and the
  minute's, 45005, at 126). The close-ups are drawn lit whatever the lights, and the
  year is set a digit at a time on four close-ups of ten values (45002 to 45005; the
  hour and the minute are now 45006 and 45007).

| Scene | Menus before | Menus after |
|---|---:|---:|
| 4003, the shore facing the clock tower | 309 | 27 (the wheels' picture and the bridge) |
| 4010, 4193, 4197, 4206, clock tower views | 309 each | 3 each |
| 4014 | 177 | 3 |
| 4172, 4176 | 151 each | 1 each |
| 40030, 40031, the hands' close-ups | — | 13 each |
| 45000, 45001, the month's and the day's close-ups | 26, 67 | 12, 32 |
| 45002–45005, the year's (centuries and years before; its four digits after) | 210, 232 | 11 each |
| 45006, 45007, the hour's and the minute's (45004, 45005 before) | 51, 126 | 25, 62 |

A digit read on its own from a part of ten values, through a formula of eleven images
(the blank the panel draws at rest), gets a look for each value of the part rather
than each image: a read whose stored state has fewer values than the read is tried
over that state.

Measured on a native PAL build of the whole real disc: 6,500 menus in 7 titlesets
(8,991 in 10 before), 835 left out by pruning (832 before) and 26,959 states checked,
the build taking 1,084 s at a peak of 3.5 GB. No scene has more than 98 menus: the
largest are the tree chamber, 4642, at 94, the maze runner's cockpit's copies at 89,
88, 87 and 87, the generator room's at 83 and 83, the book's at 77 and 75 and the
rocket's slider close-ups' at 74. The observatory's panel has 34 menus from each card
it is zoomed into from.

Under `Limits::DVDAUTHOR` the same disc compiles to 6,596 menus in 89 titlesets, in
both standards: 764 left out by pruning, the same 26,959 states, and its state in 10
of the 11 registers dvdauthor leaves it (154 of 176 bits).

## Myst Island

The 240 scenes and 813 buttons of Myst Island compile into three titlesets of 80 menus
for both standards; 106 buttons jump to another titleset. The button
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
