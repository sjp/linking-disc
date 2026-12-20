# Authoring

`ld-dvd` turns a `CompiledDisc` ([dvd-limits.md](dvd-limits.md)) and its encoded stills
into a `VIDEO_TS` directory. The build goes through the `Backend` trait, which has two
implementations:

- `NativeBackend`, which the build uses: `ld-dvd`'s own
  [IFO writer](#the-native-ifo-writer), [subpicture encoder](#the-native-subpicture-encoder)
  and [menu VOB muxer](#the-native-menu-vob-muxer), through
  [one cached stage](#the-native-backend). The program is compiled under
  `Limits::NATIVE`.
- `DvdauthorBackend`, with the pinned `ffmpeg`, `spumux` and `dvdauthor`, under
  `Limits::DVDAUTHOR`. It is kept to compare the two
  ([backend parity](#backend-parity)); `build --backend dvdauthor` uses it.

Everything specific to either stays in `ld-dvd`, so the stages above do not depend on
the backend.

## The dvdauthor backend

Every step is a run of the work cache, so every intermediate is kept and nothing is
rebuilt unless its inputs change.

1. **Menu VOB** (stage `dvd-menu`, one run per menu). ffmpeg muxes the encoded still
   into a DVD program stream (`-f dvd`, bitexact, one thread, `-cpuflags 0`), copying
   the video and adding one AC-3 frame (32 ms) of mono silence at 128 kbit/s, the
   format of every sound ([Sounds](#sounds)): a menu needs no sound, but some players
   handle a VOB without audio badly. spumux then adds the highlight overlay as
   subpicture stream 0. `spumux.xml` gives each button's rectangle with inclusive end
   coordinates (`x1`, `y1` are its last column and line), which spumux copies into the
   NAV pack's button table unchanged, so each highlight area is exactly its button.
   spumux warns that the odd `y1` "may not display properly"; the warning assumes
   exclusive ends and does not apply. The entry keeps `still.mpg`, the three PNGs,
   `spumux.xml` and `menu.mpg`. Button commands are not part of the run, so a change
   of target rebuilds nothing here.
2. **Control file.** `dvdauthor_xml` writes the whole disc, with dvdauthor's jumppad
   off; jumps between titlesets go through dispatchers of the backend's own, laid out
   as the [native writer's](#the-native-ifo-writer):
   - the video manager: the first-play commands; the title menu (`entry="title"`)
     with the Title key's command; then the chains of the video manager's dispatcher,
     which compare `g1` with the last menu of each titleset that a jump leads to and
     jump to that titleset's chapter menu (`jump titleset t menu entry ptt`);
   - each titleset's menu domain: one program chain per menu in menu order, so
     menu `m` of the program is dvdauthor's `menu m`; then, if the titleset jumps to
     another, its way out (`jump vmgm menu 2`); then the root menu (`entry="root"`)
     with the Menu key's command; then, if a jump from elsewhere leads to one of its
     menus, its dispatcher, the chapter menu (`entry="ptt"`), which links to the menu
     whose number `g1` holds. The way out comes first so that its number, menus + 1,
     is at most 99, the last `jump menu N` dvdauthor accepts;
   - each titleset's one title, which dvdauthor requires: the still of the titleset's
     first menu, without overlay, followed by a call of the root menu. Nothing jumps to
     it.

   A still menu selects its default button (`button = n × 1024`), runs its pre
   commands, shows its VOB with `pause="inf"`, and gives each button its commands; a
   menu of commands only is a program chain of its pre commands without a VOB. A jump
   within the titleset is `jump menu m`. A jump to another titleset's menu is `g1 = n;
   jump menu w;` from a titleset, with `w` its way out, which dvdauthor merges into one
   set-and-link as the native writer writes it; and `g1 = n; jump titleset t menu
   entry ptt;` from first play or the title menu. dvdauthor was confirmed, on a small
   disc read back with `dvdunauthor`, to accept each of these forms without jumppad,
   a way out at `jump menu 99` after 98 menus, and the video manager's dispatcher
   linking on to its next chain (`jump vmgm menu N`).

   dvdauthor runs with all 16 registers (`allgprm="yes"`), as the whole game's state
   needs `g13` and `g14`, which dvdauthor otherwise keeps for itself. It then takes
   only buttons of one instruction, so a button whose commands take more sets `g15`
   to its number and links to its own menu (`g15 = n; jump menu m;`), whose pre
   commands begin with each such button's commands under a test of `g15`
   (`ld_compile::dvdauthor_pre`, [dvd-limits.md](dvd-limits.md#counting-commands)).
3. **dvdauthor** (stage `dvdauthor`, one run per disc). dvdauthor runs in the entry
   being built, on the control file and the VOBs hard-linked (or copied) into it, with
   `SOURCE_DATE_EPOCH` set. The run is keyed on the bytes of the control file and of
   every VOB, the epoch and the dvdauthor version. The entry keeps `dvdauthor.xml` and
   `VIDEO_TS`; the linked VOBs are removed before it is committed.

### Determinism

`VIDEO_TS` is byte-identical between two builds in separate work caches, for the
synthetic test disc and for Myst Island in both standards (`ld-dvd/tests/author.rs`,
and the ignored `ld-dvd/tests/real_author.rs`). Nothing had to be fixed:

- dvdauthor 0.7.2 imports no clock, random or process-ID functions, and its output is
  the same with any `SOURCE_DATE_EPOCH`, without one, and in any time zone. The epoch
  is set anyway, as for every tool, and is part of the cache key. The IFOs carry the
  provider ID `DVDAuthor 0.7.2`, which changes only with the tool version (also part
  of the key).
- dvdauthor can take a default video format from the environment or a configuration
  file; it never needs one here, because every `<video>` element names the format, and
  tools run with an empty environment.
- ffmpeg's `dvd` muxer and AC-3 encoder are bitexact with one thread; spumux, like
  dvdauthor, imports no clock or random functions.

### Myst Island

The 240 menus of Myst Island in three titlesets give a `VIDEO_TS` of 18,087,936 bytes
for PAL and 16,357,376 bytes for NTSC, almost all of it the menu VOBs
(`VTS_0n_0.VOB`). Authored natively, in one titleset, they are 17,860,608 and
16,066,560 bytes: the native muxer's subpicture units are smaller than spumux's, and
one titleset carries one set of IFOs.

## The native IFO writer

dvdauthor addresses at most 99 menus per titleset (dvd-limits.md), and the game needs
far more ([decision 0003](decisions/0003-reachable-variants.md)). `ld_dvd::ifo` writes
the IFOs and BUPs itself, from a `VideoTsLayout`: the first-play commands, the video
manager's menus, and for each titleset a menu domain and a title domain, each a list
of program chains with their pre, post and cell commands and cells, and where each cell
and VOBU of the domain's VOB starts and ends. It writes no VOB; the muxer reports the
addresses.

- **Tables.** The video manager: its management table with the first-play chain at
  byte `0x400`, the title search pointers, the menu chains in one language unit
  (English), the titleset attributes, and an empty cell address table and VOBU map, as
  it has no VOB. Each titleset: its management table, one chapter per title, the title
  chains, the menu chains in one language unit, time maps (one per title, without
  entries: titles are placeholders shorter than a second), and the cell address tables
  and VOBU maps of both VOBs. Every table starts on a sector, in dvdauthor's order.
  A BUP is its IFO's bytes.
- **Limits.** Up to 32,767 program chains per domain (`LinkPGCN` numbers them with 15
  bits), 128 commands and 255 cells per chain, 99 titlesets and 99 titles. Each cell is
  a program. Video is MPEG-2 4:3 in the disc's standard, with at most one AC-3 mono
  stream and one subpicture stream per domain. Anything outside these, or a cell that
  does not fit its VOB and VOBUs, is a `LayoutError`.
- **Commands** are encoded by `ld_compile::nav` ([dvd-limits.md](dvd-limits.md#navigation-commands)),
  the instruction set's one definition; `ld_dvd::ifo::read` decodes them with it when
  it reads IFOs back.
- **Determinism.** The bytes depend on the layout alone; the provider identifier is
  `linking-disc`.

`ld_dvd::native_layout` lays a `CompiledDisc` out for the writer, given each menu's
and each title's VOB addresses and highlight palette, and gives the one-instruction
command of every button for the NAV packs. Menu `m` of a titleset is its menu chain
`m`, which selects the default button, runs the pre commands, shows its one cell (the
menu's whole VOB) until a button is activated, and runs its post commands; a menu of
commands only has no cell. A button whose commands lower to more than one instruction
sets `g1` to its number and links to the end of its menu's chain, where a jump table
leads to them ([dvd-limits.md](dvd-limits.md#counting-commands)); the root
menu (the Menu key) and the video manager's title menu (the Title key) follow, as with
dvdauthor, and each titleset has one placeholder title that plays its VOB and calls the
root menu. A jump within a titleset is one `LinkPGCN`.

A jump to another titleset goes through dispatchers on `g1` (the program's scratch
register, [dvd-limits.md](dvd-limits.md#registers)), which holds the number of the
target menu: every menu of the disc counted from 1 in order (`ld_dvd::menu_number`).
A jump is the last thing its commands do, so nothing else needs the scratch register
then, and the scene register `g0` keeps the scene play was in across the jump, for the
pause menu's *Resume*.

- From a titleset, one set-and-link sets `g1` and links to the titleset's *way out*, a
  chain after the root menu that jumps to the video manager's dispatcher (`JumpSS` to a
  video manager chain by number). A button's command is that one instruction.
- The video manager's dispatcher, after the title menu, compares `g1` with the last
  menu of each titleset in turn (`if g1 > last goto` past a `JumpSS`, since a jump
  compares only two registers) and jumps to the target titleset's chapter menu.
- From first play or the title menu, `g1` is set and the jump goes straight to the
  target titleset's chapter menu: two instructions.
- A titleset's chapter menu (`DISPATCH_ENTRY`, which no remote key calls) is its
  dispatcher, after the way out: one conditional `LinkPGCN` per menu that a jump from
  elsewhere leads to.

Each dispatcher has only the cases that some jump needs, the last without a
comparison, so nothing falls through; one that needs more than 128 commands goes on in
the next chain, linked from the last command of the one before.

**Checks.** `ld-dvd/tests/ifo.rs` checks the tables byte by byte on a synthetic layout
of 150 menus in one titleset, and that reading the IFOs back gives the layout.
`ld-dvd/tests/author.rs` reads dvdauthor's IFOs of the synthetic test disc and writes
them again: the titleset IFOs come out byte for byte the same. In the video manager's,
dvdauthor declares a menu VOB it never writes (sectors that genisoimage fills with
padding) with video attributes of its own, which moves the start of every titleset;
everything else is the same. A test program driving libdvdnav 6.1.1 and libdvdread
6.1.3 on the 150 menus of the ring in `ld-dvd/tests/native.rs`, each VOB two sectors (a
NAV pack holding the button commands and a padding pack), opened every IFO without a
warning, started on menu 1, went forward through all 150 menus and back, and followed
the Menu and Title keys to the entry menu. With 12,000 menus in one titleset it played
alike, but libdvdread warns of a program chain table of 10,000 chains or more
(`nr_of_pgci_srp < 10000`), a limit of its own and not the specification's.
`ld-dvd/tests/native.rs` also lays out 4,000 menus in 16 titlesets under
`Limits::NATIVE`, each menu with a button far round the disc, and runs every button,
first play and the remote keys through the dispatchers to check that each lands on
its target. Driven by libdvdnav 6.1.1 through 3,000 key presses, discs of that shape
authored with `author_native` landed every time on the menu the compiled command names: 40 menus in 5
titlesets, 600 in 3 (dispatchers of two chains), and 99 titlesets of one menu (the
video manager's dispatcher in two chains), with the Menu and Title keys among the
presses.

## The native subpicture encoder

`Overlay::subpicture` (in `ld-media`) encodes a menu's highlight overlay as one
subpicture unit without spumux: the 2-bit run-length lines of both fields and one
control sequence that shows it forced from the start with its normal colours (all
transparent), display area and field offsets. The display area is the smallest
rectangle holding every button. It also gives the program chain's 16-colour palette
(the overlay's colours in order of first appearance, BT.601 limited range) and the
highlight and select colours as the NAV pack's button colour table holds them; the
build does not use it yet.

**Checks.** `ld-media/tests/overlay.rs` runs spumux 0.7.2 on synthetic menus in both
standards and decodes both units. Palette, colours and display area are the same.
spumux clears the last column and the last line of every button (it keeps only the
pixels inside some button's `[x0, x1) × [y0, y1)`, reading the control file's
inclusive ends as exclusive), where the native unit keeps the whole outline that the
NAV pack's inclusive highlight rectangle shows. With those pixels cleared, the two
units are the same byte for byte: spumux codes runs the same way (runs over 255 split,
a last run of 64 or more coded to the end of the line, units padded to an even size).

## The native menu VOB muxer

`ld_dvd::MuxedVob` muxes a still into a VOB without ffmpeg's `dvd` muxer, spumux or
dvdauthor: the encoded still (an MPEG-2 I-frame), one AC-3 frame of mono silence
(`ld_media::encode_silence`, encoded once per disc by the pinned ffmpeg, 512 bytes),
and for a menu the subpicture unit of its overlay. A VOB is one VOBU of whole 2048-byte
packs: the NAV pack, the video packs, the audio pack, then the subpicture packs
(private stream 1, sub-stream `0x20`). Each pack's SCR is when its first byte arrives at
10.08 Mbit/s, counting from 0 at the NAV pack; every stream's PTS is half a second, well
after the last pack of the largest still the VBV buffer holds has arrived. The first
packet of each stream gives its P-STD buffer; a pack its packet does not fill ends with
header stuffing (under 6 bytes) or a padding packet.

The NAV pack's PCI holds the VOBU's start and end (one frame) and, for a menu, one button
group: the overlay's highlight and select colours as colour entry 1, and each button in
number order with its rectangle (inclusive ends), neighbours and one-instruction command.
The DSI holds the VOBU's and the I-frame's last packs, the VOB and cell IDs, the audio
and subpicture sync addresses, and search information that says the cell has no other
VOBU. Where the specification leaves a value to the author, it is what dvdauthor 0.7.2
writes for the same menu (for example `0x7fffffff` as the subpicture sync address). The
NAV pack's sector, VOB ID and commands are filled in last (`NavPack::place`), so a VOB's
size, which the IFO writer needs, is known before the program is laid out.

`ld_dvd::author_native` writes a whole `VIDEO_TS` this way. Each titleset's menu VOBs
go one after another in menu order into `VTS_nn_0.VOB` (menu `m` is VOB `m`, cell 1),
and its title, the still of its first menu without an overlay, into `VTS_nn_1.VOB`. The
VOBs are written with empty NAV packs, one in memory at a time; then the program is laid
out with their addresses (`native_layout`), the IFOs are written, and each NAV pack is
written in place. A chain of clips has a VOB for each clip, but chains of a titleset that
play the same clip with the same buttons, each of which only skips to the chain's end
(`ld_compile::clip_vob`), share one: it is written once, for the first, and the others'
cells play it.

**Checks.** `ld-dvd/tests/vob.rs` demuxes the VOBs with a reader of its own: whole
packs, rising SCRs that all come before the PTS, the streams' bytes unchanged, and every
field of the NAV pack. It authors a ring of five menus natively twice with the same bytes,
reads the IFOs back, finds each NAV pack where its cell starts, and has ffprobe find one
video frame, one AC-3 frame and one subpicture in a menu. A test program driving
libdvdnav 6.1.1 on the same ring authored by both backends saw the same thing in each:
the same chain at every still, two buttons with the same rectangles, neighbours and
default, the same highlight and select colours once the palette indices are resolved
(the two palettes order white and gold differently), the same moves with the arrow keys
and buttons round the ring and back, and the Menu and Title keys leading to the entry.
On 150 menus in one titleset it went round all of them; libdvdread printed no warning.

## The native motion VOB muxer

`MuxedVob::mux_motion` muxes a clip (the clip stage's MPEG-2 stream), a sound (the sound
stage's AC-3 frames) and a menu's highlight subpicture into a VOB of many VOBUs, for
motion menus and the clips' chains. The muxer reads the pictures' types, temporal
references and GOP headers and the AC-3 frames' sizes itself.

- **VOBUs.** A VOBU starts at a GOP and holds whole GOPs: the next GOP starts a new one
  once the VOBU lasts 0.4 s. The clips' GOPs are at most 15 (PAL) or 18 (NTSC) frames,
  0.6 s, so a VOBU is one GOP, or a GOP cut short by the encoder's scene-change
  detection and the one after it (under 1 s together); only the last may be shorter
  than 0.4 s. A VOBU's video packs hold its own GOPs only.
- **Closed GOPs.** The clip stage closes only a clip's first GOP: ffmpeg refuses
  `+cgop` with its scene-change detection. That is all the muxer needs, and it refuses a
  clip whose first GOP is open: each clip is a VOB of its own, played from its start as
  one cell, so the B-pictures at the head of a later GOP always follow the GOP they
  refer to. Scene-change detection stays on, and keyframes are not forced. A cell
  starting inside a clip, or a jump into the middle of one, would need closed GOPs there.
- **Timing.** The first picture shown and the sound start together at `S`; pictures are
  decoded a frame ahead of being shown when the clip has B-pictures. Audio frames that
  would start after the last picture has ended are left out: a cell lasts as long as its
  video. The subpicture unit is sent once, at the start, and shows from `S`.
- **Interleaving.** Packs are scheduled one at a time: of the streams whose decoder
  buffer has room for a pack (video 224 KB, the VBV buffer; audio 4 KB; subpicture
  58 KB, as the system header declares), the one whose next byte is needed soonest. A
  pack takes one pack time at 10.08 Mbit/s; the SCR jumps ahead when no buffer has
  room. `S` is moved later, a frame at a time, until every byte arrives before its
  picture is decoded or its frame played (two frames for the test clips).
- **NAV packs.** Each VOBU's PCI has its start and end time, its elapsed time in the
  cell, the end of the sequence in the last VOBU, and every button, as a still menu's,
  with highlight status 1 in the first VOBU and 2 (as before) in the others, so the
  buttons are live all through the clip. The DSI has the VOBU's last pack, the last packs
  of its first three reference pictures, the VOB's video start and end, the audio sync
  address (the pack where the frame playing at the VOBU's start begins, backwards with
  bit 15 when it was sent in an earlier VOBU) and the search information: the next and
  previous VOBU and the VOBUs 0.5 s to 120 s on and back, or none in the cell.

The VOB is one cell. A program chain plays several such VOBs as its cells, each cell's
playback time the clip's frames, the last with a still time (0 to 254 s, or until a
button is activated), after which the chain's post commands run; the IFO writer already
writes cell times, still times, the cell address table and the VOBU address map from
`NativeVob` (its sectors, the first sector of each VOBU, its frames). `write_native`
places every NAV pack of every VOB with its sector, VOB ID and commands.

**Checks.** `ld-dvd/tests/motion.rs` encodes synthetic movies (3 s with a cut to a
flat colour, 1 s and 0.4 s, at 15 pictures a second) and a 3.5 s sine with the clip
and sound stages and the pinned ffmpeg. Its own demuxer checks whole packs, SCRs a pack
time apart or more, the three streams' bytes unchanged (the sound cut at the clip's
end), every packet arriving before its timestamps, each VOBU starting with a sequence
header and lasting 0.4 s or more but the last, and every field of every NAV pack above;
ffmpeg decodes every picture and audio frame without a complaint. A disc of one titleset
is then authored with the IFO writer: a motion menu of two cells (the two longer clips,
the sound and two buttons; the second cell with a still of 2 s), then its post command
to a still chain. Built twice, its files are the same; the IFOs read back as written;
dvdunauthor 0.7.2 reads back the cells, the still of 2 s and both cells' buttons and
commands. A small C program on libdvdnav 6.1.1 (`tests/dvdnav/motion.c`) plays it from
first play: both cells play, every NAV pack with its two buttons, video, audio and
subpicture packs in each cell, the still of 2 s and then the post command's chain;
moving to the second button during the first clip keeps it selected over the following
VOBUs, and pressing it leads to its target before the clip ends; pressing the first
button in the second cell leads to its. libdvdread prints no `CHECK_VALUE` warning.

**A still with sound.** `MuxedVob::mux_held` muxes the same streams but keeps the whole
sound: after the clip's VOBUs the player holds its last picture (the stream ends with a
sequence end code) while the rest of the sound plays in VOBUs of sound only, 12 frames
(PAL) or 15 (NTSC) each, about 0.5 s, the last until the sound ends; the clip's last
VOBU lasts at least as long. A still with sound is a clip of one I-frame
(`encode_held` with one frame) and then such VOBUs, the cell's playback time the
sound's. Each holds its NAV pack and the audio frames that start in its time, its
first audio pack starting with a frame (the audio sync address); no reference
pictures, no next VOBU with video, the clip's last VOBU as the previous one with video,
the video's start and end as the clip's, and the buttons as in every VOBU. The same
test file encodes a one-picture still and 10 s of sine and checks the VOB likewise
(ffmpeg decodes one picture and every audio frame; ffprobe gives the sound's length),
then plays a menu of it in libdvdnav: every NAV pack with both buttons and VOBU times
that follow each other for the sound's length, then the cell's still of 2 s and its
post command; a button pressed half way through or near the end leads to its target.
`linking-disc debug sound-trial [--standard pal|ntsc]` writes a trial disc of
synthetic media for hardware players to `work/debug/sound-trial/<standard>/`
(`VIDEO_TS` and `trial.iso`): its first menu holds a test picture over 20 s of a tone
with two buttons, one to a second menu (a plain still with a button back) and one that
starts the first again; after the tone the first menu stays on its picture with the
buttons live.

The build holds each still look's background sound under its still this way
([lowering.md › Background sound](lowering.md#background-sound)): `author_native`
muxes a menu with a sound (`Menu::sound`) with `mux_held`, its encoded still as the
clip of one picture and the encoded sound (`DiscMedia::sounds`) in place of the frame
of silence. Its one cell still holds the picture until a button is activated, as a
still menu's does, so the program chain is a still menu's. The dvdauthor backend
refuses a menu with a sound (`Error::Sound`), as it does one with clips.

## The native backend

`NativeBackend` writes `VIDEO_TS` with `author_native` in one run of the `author` stage.
The AC-3 frame of silence every VOB holds comes from its own stage
(`ld_media::encode_silence`, the only use of `ffmpeg` here). The run is keyed on the
program (its JSON), the content of every still, the subpicture of every menu's overlay
(its unit, palette, colours and display area, one line per menu), the frame of
silence, and on a disc that has them the content of every clip and of every sound held
under a still; a change to the muxer or the IFO writer that changes the bytes for the same
inputs bumps the stage version. The entry keeps `VIDEO_TS`. The VOBs are not cached
menu by menu: a NAV pack holds its sector and its buttons' commands, which change
whenever a menu before it or a target does, and muxing is fast (a few seconds for
Myst Island's 240 menus).

`ld-dvd/tests/author.rs` authors the three-scene disc natively in two work caches:
the same key and the same bytes, and a second run is a cache hit. With 3 s of tone held
under one menu's still, that menu's packs hold the whole sound and every NAV pack of
its VOBUs of sound only its buttons; without the sound's media the build fails.

## Backend parity

`linking-disc/tests/parity.rs` builds the synthetic test disc with both backends in
both standards, each compiled under its own limits and with stills only
(`build --stills-only`, which leaves the clips out as the dvdauthor backend always
does), and plays the images in libdvdnav
6.1.1 through a small C program (`tests/dvdnav/replay.c`). `ld-vm` explores each
program from first play; from every state it reaches (a menu, its selected button and
the registers) every key of the remote is pressed, replaying the key sequence from
first play each time. At every step both images show the menu and the button `ld-vm`
shows, the NAV pack's highlight information gives every button the program's rectangle
and neighbours, and libdvdread prints no `CHECK_VALUE` warning. Between the backends,
each look of a scene (its still and the buttons shown, one menu each) shows the same
subpicture with the same highlight and select colours, resolved through each program
chain's palette (the two order their palettes differently). The subpicture of each menu
is read back from its cell in the titleset's menu VOB, because spumux numbers an
overlay's pixel indices its own way: on some menus not as the overlay's pictures do
(on Channelwood's scene 3026, whose buttons overlap, it gives the bright band index 2
and the dark bands index 1, with the colours to match). So each image's indices are
relabelled in the order they first appear, and the bitmaps of labels and each label's
colours are compared. Only the pixels spumux keeps are compared, not the last column
and line of each button that it clears ([the native subpicture
encoder](#the-native-subpicture-encoder)); an index no kept pixel has never shows, and
its colours (which spumux makes black and transparent, where the native muxer writes
the same four colours on every menu) are left out.

After a key the replay plays on until the player shows a still, passing chains of clips
and cues. A look in motion never shows one: its chain links back to itself when its
cell ends, with the buttons live all along. So a cell of a titleset's menu that plays
again with no other program chain in between is taken as the menu shown, and its line
ends with `looping`; the stills-only builds have no such menu. A second test builds the
synthetic disc natively with its clips, in PAL, and replays the check's path to each
menu and then every key: after each key, the menu and button shown are those `ld-vm`
reaches once it has waited (`Key::Wait`) through any chain or cue, and a menu marked
`looping` is exactly one whose wait comes back to it (the synthetic disc's 1 s loop).

The synthetic disc is checked in CI, in the devcontainer (which has libdvdnav's
development files). The same test on the real game is ignored by default, since it
needs the source disc (`cargo test -p linking-disc --release --test parity -- --ignored`).
Its states are far too many to visit each (more than two million for one age), so
instead of every state it plays, from first play, the check's path to each menu (the
shortest key sequence, as in `….paths.txt`), then every key from where each leads;
every look the check reaches is shown, and compared between the backends. The
replay's output is read one sequence at a time, as for the whole game it takes about
5 GB. There are three real tests:

- the whole game, once in each standard: 7,107 menus natively and 7,211 under
  dvdauthor's limits; 45,312 key sequences on each image, every one played as `ld-vm`
  plays it, and the 2,580 looks shown the same on both. One standard takes about
  66 minutes (two cold builds, the test's own compilation of each for the check's
  paths, and two replays) at a peak of about 5 GB, so the two take turns rather than
  run side by side, which would not fit in 11 GB;
- one age alone (`build --stack channel`), in both standards: Channelwood (916 menus
  under dvdauthor's limits, 909 natively; no scene has more than 33 looks), with its
  state, puzzles and save code, in about 17 minutes, alongside the whole game.

All three take 8,298 s together (2 h 18 min), at a peak of 5.8 GB.

## The build command

`linking-disc build [--standard pal|ntsc] [--stack <age>] [--out out] [--jobs N]`
runs every stage from the source image to the disc image, printing one line per stage
with the time it took:

1. **extract** (cached): the archives, from the source image;
2. **lower**: read each age's stack (Myst Island, Stoneship, Mechanical, Selenitic,
   Channelwood and D'ni, leaving out an archive the image does not have or that has no
   cards), build its navigation graph from its start card, and lower the whole game,
   with its state, to one IR disc ([lowering.md › The whole game](lowering.md#the-whole-game));
3. **compile**: lay out the arrow keys, with each age's overrides from
   `overrides/adjacency/<stack>.json` where that file exists, and compile the menu
   program for the standard, checked against the backend's limits
   (`Limits::NATIVE`, or `Limits::DVDAUTHOR` with `--backend dvdauthor`);
4. **check**: run the program in `ld-vm`, typing a code for each checkpoint, with the
   state taken apart by components, and compile it again without the menus no play
   reaches, until it shows them all
   ([dvd-limits.md › Pruning](dvd-limits.md#pruning-the-menus-no-play-reaches)); the
   menus it reaches with no play found are kept (`unconfirmed_menu`), and any other
   finding fails the build. If the exploration stops at its bound (ten million
   states), nothing is pruned, the menus it did not reach are kept unchecked, and the
   build says so; otherwise it gives the menus kept of each age;
5. **stills** (cached): encode every still the program shows: the game's, then, on a
   disc with state, the title and pause menus' text screens, drawn by
   `ld_media::TextScreen` ([dvd-limits.md › The remote's menus](dvd-limits.md#the-remotes-menus)).
   The stills are chosen in order, then made in a pool of `--jobs` threads (default:
   one per CPU), each reading its images from its own handle on the age's archive and
   running its own ffmpeg, and gathered in still order, so the thread count changes no
   output, cache key or manifest; `--jobs 1` makes them one at a time. If stills fail,
   the error names the first in still order;
6. **author** (cached): `VIDEO_TS`, natively (stage `author`), or with
   `--backend dvdauthor` by dvdauthor (stage `dvdauthor`), as above;
7. **image** (cached): the disc image, written by `ld-udf`'s own UDF 1.02 + ISO 9660
   writer (stage `udf-image`), or with `--image-writer genisoimage` by genisoimage,
   its output made reproducible (stage `genisoimage`,
   [decision 0002](decisions/0002-genisoimage-determinism.md)), to compare the two.
   Either way the `VIDEO_TS` files are laid out alike and read back the same;
8. **size**: the check that the disc fits its medium, a DVD-5, and the report of its
   bytes by age and by part ([below](#the-size-check-and-report)).

The PAL standard is the default. `--stack` builds one age alone, lowered with its state
from its start card, for debugging: `myst`, `stone`, `mechan`, `selen`, `channel` or
`dunny`; its links to other ages are left out.
The work cache is always `work/`; its path is made absolute, since the tools run
inside cache entries. Every date in the image is the fixed `SOURCE_DATE_EPOCH`, which
dvdauthor and genisoimage also get when they are used
([design.md › Determinism](design.md#determinism)). A default build runs no tool but
ffmpeg and ffprobe; dvdauthor, spumux and genisoimage are looked up, and checked
against their pinned versions, only when chosen.

The image is copied to `<out>/linking-disc-<standard>.iso` (for one age,
`<out>/linking-disc-<stack>-<standard>.iso`, and so on for the files below), and
`linking-disc-<standard>.manifest.json` is written beside it, holding:

- `input`: the source image's identity, and `verified`, false for an unknown image
  (allowed with `--allow-unknown-input`);
- `pipeline_version`, `source_date_epoch`, `stack` (the age built alone, or null) and
  `standard`;
- `tools`: the version line of each tool the build ran, and whether it is the pinned
  one;
- `adjacency_overrides_sha256`: the SHA-256 of the override files, each after its age's
  name and a newline, in age order, or null if there are none;
- `stages`, in pipeline order, so two builds can be compared stage by stage: the
  `cache_key` of each cached stage (for `stills`, the SHA-256 of the stills' cache keys,
  one per line, in still order), and the `output_sha256` of what every stage but
  `extract` produced: the IR as JSON (`lower`), the program as JSON (`compile`), the
  SHA-256 of the stills' file hashes, one per line, in still order (`stills`), the
  SHA-256 of one `<path> <sha256>` line per file of `VIDEO_TS`, in path order
  (`author` or `dvdauthor`), and the image (`udf-image` or `genisoimage`);
- `disc`: the number of scenes, menus and titlesets, the menus pruned, the states the
  check explored and whether it stopped at its bound, and for each age (`ages`) its
  scenes on the disc, those the check reached (from first play or a checkpoint's code),
  its menus and the menus pruned from it;
- `sizes`: the image's bytes by age and by part, and the medium
  ([below](#the-size-check-and-report));
- `output`: the image's file name, size and SHA-256.

`linking-disc-<standard>.paths.txt`, also beside the image, is the script for
playing the disc by hand: the shortest key sequence from first play to every menu, as
the **check** stage found them, one menu per line in menu order, such as
`titleset 1 menu 5 (scene 4022): Enter Enter`, or `(first play)` for the menu the disc
opens on. It holds only menu numbers, scene IDs and key names.

`linking-disc-<standard>.registers.json`, beside them, is the register report
([dvd-limits.md › Registers](dvd-limits.md#registers)): for each general register what
it is for (`program` with its role, `backend`, or `game` with its bits used and the
field of each variable kept in it), and the bits used and available in all. It holds
only register numbers, variable IDs and bit positions. `build` prints the paths of the
image, the manifest and these two files.

A second build of the same input is all cache hits but for compiling and checking, which
are not cached. For the whole game from the real disc in the devcontainer (8 CPUs, so 8
threads by default), natively, in release, starting from a work cache that already holds
the extract:

| Standard | Cold build, `--jobs 1` | Cold build, 8 threads | Second build, `--jobs 1` | Second build, 8 threads | Menus | Image |
|---|---|---|---|---|---|---|
| PAL | 368 s | 133 s | 56 s | 45 s | 7,873 in 10 titlesets | 479,571,968 bytes |
| NTSC | 323 s | 131 s | 54 s | 46 s | 7,873 in 10 titlesets | 435,369,984 bytes |

Making the 5,736 stills the program shows takes 312 s for PAL and 274 s for NTSC one at
a time, and 80 s and 82 s in 8 threads; their bytes and hashes are the same either way.
Most of the rest of a build is compiling and checking (about 35 s, the check stopping at
its bound), which a second build repeats; authoring takes about 10 s. In a second build
drawing every still from the archives to find its cache entry takes 11 s one at a time
and 2 s in 8 threads. The peak memory is the check's, about 4.6 GB, whatever the thread
count. The times one at a time are of the build before it made stills in parallel, which
`--jobs 1` repeats. With `--backend dvdauthor` the whole game builds too, in 6,596 menus in 89
titlesets (the remote's scene dispatcher has chains in each titleset, which take the
96 more than natively) and 10 registers of state: in PAL 1,537 s (image 403,761,152 bytes)
and in NTSC 1,436 s (366,000,128 bytes), at a peak of 3.2 GB, from a work cache that
held the stills. Compiling (twice: the disc fits dvdauthor's titlesets only once
pruned) takes about 1,100 s of it, and making the
6,596 menu VOBs with ffmpeg and spumux and running dvdauthor about 320 s
([dvd-limits.md](dvd-limits.md#pruning-the-menus-no-play-reaches)).

### The size check and report

The disc must fit a single-layer DVD (DVD-5), taken as 2,295,104 sectors of 2,048
bytes (4,700,372,992 bytes), the smaller of DVD+R's and DVD-R's. Once `VIDEO_TS` is
authored the build adds up its files, and fails if they alone do not fit, before the
image is written; once the image is written, it fails if the image does not fit. Either
way the error is its own (`TooLarge`), naming the bytes and the medium, and nothing is
copied to `<out>`.

The report counts every byte of the image once. `ld_dvd::video_ts_bytes` reads the IFOs
back, finds each titleset menu's cells in its menu VOB (menu `m` is menu chain `m`,
with either backend) and counts each sector by the stream of its pack's first packet:
NAV, video, sound (AC-3, LPCM, DTS or MPEG audio), subpicture or padding. A sector that
several menus play (a clip's VOB shared by a titleset's chains) counts for the first
in menu order. A menu's bytes go to the age whose scene it shows, or to the disc's own
(its title, pause and save-code screens); then by part:

- **sound**: every pack of sound, wherever it is: clips' sounds, music cues, each still
  menu's frame of silence, and VOBUs of sound alone, those of a still held over its
  background sound;
- **clips**: the other packs of the menus that play clips (chains, motion looks, cues);
- **stills**: the other packs of the still menus, and the titles' VOBs (the disc's own);
- **other**: the rest of the image (IFOs, BUPs, file system), the disc's own.

The parts add up to the image's size. `build` prints a line per age, one for the disc's
own, one for the whole image with the share of the medium it takes, and the largest
titleset menu VOB (each must stay under 1 GiB, which the compiler bounds:
[dvd-limits.md](dvd-limits.md#limits)); the manifest's `sizes` holds the same, in bytes:
`ages` (each with its `stack`), `disc` and `parts` (each with `stills`, `clips`,
`sound`, `other` and `total`), `medium` (`name`, `bytes`) and `largest_menu_vob`
(`titleset`, `bytes`).

## Movie clips

`ld_media::encode_clip` is the stage (`clip`, cached) that makes a movie an MPEG-2
elementary stream for one standard: the movie composited over the look of the card it
plays on, at its place (`ld_myst::MOVIE_POSITIONS`, or the movie hotspot's words), or
full screen. ffprobe times the movie's pictures and ffmpeg decodes them, each as coded;
Rust plans the frame rate (each picture shown a whole number of times at 25 or
30000/1001 fps, by its timestamp rounded to the nearest frame), pastes each picture
onto the look in the look's own pixels and scales the result into the frame exactly as
a still is ([media.md › Encoding clips](media.md#encoding-clips)); ffmpeg encodes the
frames, streamed through a pipe, at the decided constant quantiser
([decision 0004](decisions/0004-media-on-disc.md)), one thread, `bitexact`, with the
C integer forward and simple inverse DCT (`-dct int -idct simple`, as for stills) so
the bytes are the same on every CPU; the movie is decoded with `-cpuflags 0`, ffmpeg's
plain C code, for the same reason. Its cache key holds the movie file's hash, the look's
pixels and the place, the standard, the quantiser, the scaling, conversion and
frame-rate rules, the encoder arguments and the ffmpeg and ffprobe versions.

A clip may play a part of its movie, forwards or backwards (`ld_media::Span`), as the
game plays half of a movie that holds two moves (a bridge raised, then lowered) or a
door's movie backwards to shut it: the pictures from the one showing at the part's start
to the part's end, the frame rate planned for the part alone as if it were the whole
movie, and, backwards, the same frames in the reverse order (the part's pictures are
then held in memory until it has been decoded). A part adds its start, end and way to
the cache key; the whole movie forwards adds nothing, so its key is unchanged.

A clip may also be made of several movies played together over a look, each at its own
place (`ld_media::LayeredClip`), for a machine whose parts the game draws with a movie
each, such as the clock tower's gears and weight. Each layer plays parts of its movie
(`LayerPart`: a span and its start time in the clip, each timed alone as a span is) and
holds the picture where a part stopped until its next part starts: the picture showing
at the part's end, or at its start for a part played backwards; before its first part
it shows that part's first picture, and a part of no length only holds the picture at
its start. Every frame draws each layer's picture of the moment over the look, in the
layers' order, and is then made a frame as a still is. The clip lasts until its last
part has played. The layers' pictures are decoded first and held in memory, so only
small movies are layered. Its key holds the look's pixels, each layer's movie hash,
place and parts, and the settings of a clip of one movie. `ld_media::movie_picture`
gives the picture a movie shows at a time, as a part of no length holds it, for a still
that draws such a machine at rest.

The build runs the stage, after the stills, for every clip the compiled program plays
(the IR's clips, [lowering.md › Clips](lowering.md#clips)): the movie
`qtw/<movie>.mov` of the extracted files over the backdrop the lowering names (a look,
rendered as a still is; an archive's image; or a black card of 544×333), at its place or
in the middle, at the quantiser of decision 0004, in a pool of `--jobs` threads gathered
in order, with the sound resource the clip names or else the movie's own sound, if it
has an audio stream, from the sound stage: the part of it the clip plays, cut from the
decoded samples (`Sound::MoviePart`), for a part of a movie, and none backwards. The
sound resources a clip mixes over it (`ClipSource::mixed`, a click's sounds playing as
a movie starts) are mixed into that sound from its start, or into silence, for as long
as the longest lasts (`ld_media::encode_mixed`, in the sound stage). A clip with no
movie (a linking sound, a click's sound or a music cue over a look) is the backdrop held still for as many frames as its sound lasts, rounded up
(`ld_media::encode_held`, in the same stage, keyed on the picture's pixels, the frame
count, the standard and the encoder's settings). The
manifest's `clips` stage has one key and one output hash for them all, as `stills` has,
in clip order, each clip's sound after it; a disc that plays no clips has no `clips`
stage. The
native backend muxes each clip as a motion VOB ([motion VOBs](#the-native-motion-vob-muxer)),
the menus' cells; the dvdauthor backend authors stills only and refuses a program with
clips, so `build --backend dvdauthor` (and `--stills-only` with either backend) compiles
the IR without them (`Disc::without_clips`); a button that only played clips then shows
its scene again. `linking-disc debug encode-movies [--movie <movie>]…
[--standard pal|ntsc] [--quantiser N] [--jobs N]` runs it, the clips in a pool of
`--jobs` threads (gathered in order, so the count changes no output), for the trial
samples of media.md by default, and writes each clip's size and rate to
`work/debug/encode-movies/report.tsv`; the clips stay in the work cache (`work/clip/`).

## Sounds

`ld_media::encode_sound` is the stage (`sound`, cached) that makes a sound an AC-3
elementary stream: an `MSND` resource's bytes (RIFF WAVE, 16-bit mono at 22,050 Hz) or
a movie's first audio stream (QDesign, IMA ADPCM or 8-bit PCM). ffmpeg decodes it,
mixes it down to mono, resamples it to 48 kHz with its default resampler and encodes
AC-3 at 128 kbit/s ([decision 0004](decisions/0004-media-on-disc.md)), one thread,
`bitexact`, and with `-cpuflags 0` so that the decoder, resampler and encoder run
ffmpeg's plain C code and give the same bytes on every CPU: whole frames of 1536 samples
(32 ms) and 512 bytes, the sound delayed by 256 samples and the last frame padded with
silence. The stage knows no standard: one encode serves PAL and NTSC. Its cache key
holds the hash of the source's bytes, the encoder arguments and the ffmpeg version.

The two stereo soundtracks (the publisher's logo and the opening book's panel) are
mixed down, half of each channel, rather than kept: a domain declares one format for
each audio stream, so stereo would take a stream of its own for two movies. The menus'
frame of silence is mono at 128 kbit/s too, so that every menu's audio stream has one
format; both backends declare it as one channel (dvdauthor reads it from the frame).

The build runs the stage for the soundtrack of every clip whose movie has one, and for
the linking sounds that links play, the sounds of clicks and the music cues (the
`clips` stage, above). A cue plays the first 10 s of a longer piece of music
(`ClipSource::cut`), cut from the decoded samples and faded out over its last 2 s
(`Sound::WaveCut`, ffmpeg's `afade`) before it is resampled; the cut and the fade are
in the encoder arguments, so in the cache key. The same stage encodes the sounds held
under the looks' stills ([lowering.md › Background
sound](lowering.md#background-sound)), after the clips and in the same `clips` stage
record, so that a disc without them keeps its hashes: each 10 s of a sound resource
played over and over from a point along it (`SoundSource`, `Sound::WaveLooped`, ffmpeg's
`aloop` before the cut), faded in and out. A clip's sound plays only while its pictures
do: the muxer leaves out the frames that would start after the last picture; a held
sound plays whole, in VOBUs of sound only. `linking-disc debug encode-sounds
[--sound <archive>:<name>]… [--movie <movie>]… [--jobs N]` runs it, in a pool of
`--jobs` threads, by default for the longest music, the longest other sound and the
shortest sound of three archives and six movie soundtracks of every codec, and writes
each stream's size, rate and signal-to-noise ratio (decoded, against the source
resampled to 48 kHz mono) to `work/debug/encode-sounds/report.tsv`; the streams stay
in the work cache (`work/sound/`).

## Verification

`linking-disc verify [--standard pal|ntsc] [--jobs N]` builds Myst Island for the
standard (both if none is given), with `--jobs` as for `build`, in a fresh work cache,
`work/verify/<standard>/`, and compares every hash of the build manifest's `stages` with
the rows of `expected-hashes.tsv`, at the top of the repository, for the input's ID and
the standard: the rows for every architecture (`any` in the architecture column), or
the CPU architecture's own rows where it has any. It names the first stage that differs,
in pipeline order, and within a stage the cache key before the output: a changed encoder
flag changes the `stills` cache key, and an encoder that gives different bytes for the
same key changes the `stills` output. It prints `<standard>\t<stage>` on stdout for each
standard that differs, keeps that build for comparison, and fails; a build that matches
is removed. It builds as `build` does by default: authored natively, the image written
by the native writer, so it needs no tool but ffmpeg and ffprobe, and the table holds
the hashes of those stages (`author`, `udf-image`).

Only known inputs can be verified. Where the table has no rows for the input and
standard, `verify` prints the rows of its build in the table's format, with `any` for
the architecture, and fails; once the build is known to be right, they are added to the
table ([Recording an architecture's rows](#recording-an-architectures-rows)). They are
hashes of outputs, never outputs, so they hold no game data. The build is meant to give
the same bytes on every architecture: left to itself ffmpeg would encode the stills,
clips and sound differently on x86-64 and aarch64, so the pipeline names the MPEG-2
encoder's DCTs and runs movie decoding and sound with `-cpuflags 0`
([tooling.md › External tool versions](tooling.md#external-tool-versions)). One set of
rows, `any`, serves both. The synthetic test disc's rows were recorded on aarch64 and
match a build with the pinned x86-64 ffmpeg under emulation (qemu-user); CI checks them
on both. The real game's rows were recorded on aarch64; that an x86-64 build matches
them is [still to check](#rows-still-to-record). Should an architecture ever need rows
of its own, they are recorded with its name in place of `any` and take the place of the
shared rows for it alone. A change that alters a stage's output on purpose (a stage
version, new tools) needs that stage's rows, and every later stage's, recorded again.

### The synthetic test disc

`ld-testkit` generates a disc image with the layout of the real one, made entirely in
code: every archive the pipeline extracts and an empty `QTW` folder, with six Myst
Island cards in `MYST.DAT` (generated geometric pictures, one of them a compressed
Windows bitmap, go-to-card hotspots, one navigation script, cursor lists and hot
points, and two movie hotspots: a 2 s movie played on arriving at the second card and
a 1 s loop on the fifth, uncompressed QuickTime files under `QTW/SYNTH/`) and two
Stoneship cards in `STONE.DAT`, with a link from the island to
Stoneship's arrival and one back to the dock. It has game state and a small puzzle:
a lever on one island card floats the ship (the game's "ship afloat", a progress
variable), which that card's picture shows, and the link to Stoneship works only while
the ship is afloat; Stoneship's arrival is a checkpoint, so the disc has save codes,
the pause menu's code screens and the title menu's keypad. `ld-vm/tests/walkthrough.rs`
plays it through by a key script with a save code on the way, as the real game's
walkthrough does, waiting for the clip at the second card and passing the loop. The image is the same on every machine, so it is a known input,
`synthetic-test`, and builds without `--allow-unknown-input`. Write it with

```sh
cargo run -p ld-testkit --bin synthetic-disc -- source/synthetic.iso
```

`scripts/double-build.sh` builds it three times for each standard, compares the
images, manifests, key-sequence files and register maps byte for byte, and then runs
`verify`. CI runs the script in the devcontainer, so the tools are the pinned ones, in
one job on x86-64 and one on arm64 (GitHub's `ubuntu-24.04-arm` runners); both check
the same rows.

### What the double build varies

The three builds differ in everything one machine can vary without root:

| | Build 1 (cold) | Build 2 (warm) | Build 3 (varied) |
|---|---|---|---|
| Binary | built from the checkout | build 1's | built from a second checkout of the same tree at another path (a `git worktree`, with uncommitted changes copied over) |
| Work cache | empty | build 1's, so every stage is a cache hit | empty |
| Directory | under the scratch directory | the same | under `$TMPDIR` (`/tmp`), named with a space and a non-ASCII letter; in the devcontainer another file system than the checkout's, so directories are listed in another order |
| `TZ`, `LC_ALL` | `UTC`, `C.UTF-8` | the same | `Pacific/Kiritimati` (UTC+14), another installed locale (`en_US.utf8` where there is one, else `POSIX`) |
| umask | 022 | 022 | 077 |
| `HOME`, `USER` | the caller's | the caller's | a fresh directory, unset |
| `--jobs` | every CPU | every CPU | 1 |
| Standards | PAL, then NTSC | PAL, then NTSC | NTSC, then PAL |
| Clock | now | now | three years ahead, with `faketime` (installed in the devcontainer; skipped, and said so, where it is missing) |

The external tools never see the caller's environment: they run with only `LC_ALL`,
`TZ` and `SOURCE_DATE_EPOCH` set, so the varied environment and the moved clock reach
`linking-disc` itself, not ffmpeg.

The whole game was built once the same way, in one standard: a release binary built from
a second checkout, `verify --standard pal --jobs 3` in an empty work cache in another
directory (named with a space and a non-ASCII letter) with `TZ=Pacific/Kiritimati`,
`LC_ALL=en_US.utf8`, umask 077, a fresh `HOME`, no `USER` and the clock three years
ahead. It took 27 minutes; every stage matched its recorded rows, and the image's
SHA-256 was the recorded one. NTSC was not built this way. That was before the build
was made the same on every architecture, with the rows of the time; it has not been
repeated since.

Not covered:

- Another machine, CPU architecture, kernel or container. Across machines is CI's job:
  its arm64 job checks, on another machine and CPU, the rows recorded on a development
  machine, and its x86-64 job checks the same rows on the other architecture. The real
  game is checked across machines only by hand.
- Another user ID, host name or file system type for the work cache beyond the two
  above; these need root or another machine.
- A whole build interrupted part-way and then resumed. The cache only ever holds
  complete entries (built under a temporary name and renamed), and `ld-cache`'s tests
  check that an interrupted entry is not a hit, but no test interrupts a build.
- Other versions of the external tools or the Rust toolchain: both are pinned, and the
  pipeline refuses other tool versions unless told to allow them.
- Nix. The devcontainer is the reference environment; a Nix build is out of scope.

### Recording an architecture's rows

Where `expected-hashes.tsv` has no rows for an input and standard, `verify` prints that
build's rows on stdout (its messages go to stderr), with `any` for the architecture,
and fails; once the build is known to be right, the rows are copied into the table as
printed, next to that input's other rows, and committed. They must come from the
pinned tools, that is from the devcontainer. Rows are recorded on one architecture and
checked on the others: a build on another architecture that differs from them is a
determinism bug, to be understood before any rows of its own are recorded for it.

- **Synthetic test disc, from CI or by hand.** `scripts/double-build.sh` runs `verify`
  last, so with no rows it fails there, after the three builds were found identical,
  and prints both standards' rows (11 lines each), kept in
  `target/double-build/verify.tsv`. In CI, each architecture's `double build, verify
  and backend parity` job's *Show what verify printed* step repeats them in its log
  and on the run's summary page, under *verify on x86_64* or *verify on aarch64*, and
  the next step keeps the file as the run's artifact `verify-x86_64` or
  `verify-aarch64` (the surest way to keep the tabs). Copy them into the table; the
  next run passes. A job that fails before `verify` (the parity test fails, or the
  three builds differ) prints no rows: fix that first.
- **Myst Island, by hand.** In the devcontainer, with the source disc in `source/`, run
  `cargo run --release -p linking-disc -- --source source/<image>.iso verify > rows.tsv`:
  it builds both standards (about half an hour each) and writes each standard's rows
  (11 lines each) to `rows.tsv`. CI cannot do this, as it has no game data. On a
  machine of another architecture the same command checks the recorded rows.

A new architecture needs an entry for its runner in the double-build job's matrix in
`.github/workflows/ci.yml`, and a check of the real game on it.

### Rows still to record

`expected-hashes.tsv` has `any` rows for both inputs in both standards. What is still
to check before a release:

| Input | Standards | Architecture | What is left |
|---|---|---|---|
| `synthetic-test` | PAL, NTSC | `x86_64` | CI's x86-64 double-build job passing on the shared rows. A build with the pinned x86-64 ffmpeg under qemu-user on aarch64 gave the same images. |
| `myst-me-win-1999` | PAL, NTSC | `x86_64` | `verify` on an x86-64 machine with the source disc. Under qemu-user, the pinned x86-64 ffmpeg decoded the smallest movie of each of the game's video codecs (Cinepak, QuickTime RLE, RPZA, SMC, Sorenson Video 1) to the same pictures as on aarch64, and encoded the smallest soundtrack of each audio codec (QDesign 2, IMA ADPCM, 8-bit PCM) and a 22,050 Hz test tone to the same AC-3 (without `-cpuflags 0`, every sound differed); the whole game has not been built for x86-64. |

Remove a row from this table once it is checked.
