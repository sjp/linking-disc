# Players

How to try the disc on a player, what has been tried so far, and what to watch for on
a hardware player. The disc is a DVD made only of menus, with the game's state in the
player's registers: few commercial discs ask as much of a player, so each player has
to be tried.

Only key presses, counts and descriptions are recorded here: nothing taken from the
game's pictures or sound.

## Contents

- [The test plan](#the-test-plan)
- [Results](#results)
- [Known risks for hardware players](#known-risks-for-hardware-players)

## The test plan

About twenty minutes on any player. It needs a built image
([user-guide.md › Build the disc](user-guide.md#build-the-disc)) and a way to play it:
the `.iso` file in a software player, a burnt DVD±R
([› Burn a DVD](user-guide.md#burn-a-dvd)), or the image's `VIDEO_TS` folder.

Record first: the player (make and model, or program and version), its firmware or
version, the TV and its standard, the image (`pal` or `ntsc`, and its SHA-256 or the
`pipeline_version` in its manifest), and how it was played. Then work through the
steps, marking each **pass** or **fail** and noting anything odd: a pause before a
picture, a picture that flickers or breaks up, a sound that stutters, a highlight that
is cut off by the edge of the TV.

**Keys.** The steps name the remote's keys: the arrows, Enter (OK, Select), Menu and
Title (Top Menu); [user-guide.md › On a computer: VLC](user-guide.md#on-a-computer-vlc)
says where VLC has them. "Down, Enter" means press Down, then Enter. A key that does
nothing is a fail only where the step says it should do something.

**Save codes.** Steps 6 to 9 load the game near an ending with a save code, so that no
puzzle has to be solved, and step 5 tries a wrong one. A code is typed on the title
menu's keypad: the 32 symbols in four rows of eight (`2`–`9`, `A`–`H`, `J`–`R`
without `O`, and `S`–`Z`), then *Delete* (left) and *OK* (right) under them. After
each symbol the highlight goes back to `2`, so each symbol is reached from the top
left: `3` is Right, Enter; `A` is Down, Enter; `F` is Down, five Rights, Enter. *OK*
is then four Downs, Right, Enter. The codes below are for the current version of the
program (the version the [user guide's image
hashes](user-guide.md#check-the-build-optional) are for); another version may lay
codes out differently and refuse them. They are the same in PAL and NTSC.

| Code | Loads | Leads to |
|---|---|---|
| `F22-3A2` | D'ni's arrival, carrying the white page | the good ending |
| `222-3AD` | D'ni's arrival, carrying nothing | the bad ending |
| `E22-22E` | Myst Island's library, carrying the red fireplace page | a trapped ending |
| `822-22Q` | Myst Island's library, carrying the blue fireplace page | the other trapped ending |
| `222-223` | nothing: the check symbol is wrong | "Code not recognised" |

The dash is only for reading: type the six symbols.

The key sequences in steps 5 to 9 were replayed in libdvdnav on both images
([Results](#results)), so on a player that plays the disc correctly they land where
the steps say.

### 1. Start

Put the disc in, or open the image.

**Expected:** the disc starts by itself with no menu of the player's own: the
publisher's and the developer's logos and the game's opening play, with sound, and
end on Myst Island's dock, with the dock's view and its buttons. Start again (eject,
or stop and play) and press Enter during the opening: it skips the rest of it, to the
dock.

### 2. Button highlights

On the dock, press each arrow key a few times.

**Expected:** one button is highlighted at a time: an outline around something in the
picture, with a mark in its middle (an arrow up to walk forward, left or right to
turn, a ring to use something). Each arrow moves the highlight to the button that way
on the screen, or leaves it if there is none. No outline is cut off by the edge of the
TV, and the outline sits on the thing it stands for.

### 3. Walking and background sound

Press Enter on a forward arrow, then walk a few views on and back.

**Expected:** each Enter shows the next view at once, or after a short movie where the
game plays one. Each view plays about 10 seconds of background sound when you arrive,
fading out over its last 2 seconds, and is then silent. During the sound the picture
stays, the highlight can be moved, and Enter moves on at once. Note any pause before a
view, especially a long one: some moves go to another part of the disc (another
titleset), which a hardware player may take longer to load.

### 4. The pause menu

Press Menu, then choose *Resume*.

**Expected:** a text screen, "Paused", with *Resume*, *Get save code* and *Journal and
pages*, *Resume* highlighted. *Resume* goes back to the view you were in, with the
same buttons. Press Menu again and choose *Journal and pages*: "Page carried" over
"No page", then each book's pages ("No pages returned yet"), with *Next* between the
screens and *Pause menu* and *Resume* on each; *Resume* goes back to the view.

### 5. The title menu and a refused code

Press Title. Choose *Enter code* (Down, Enter) and type `222-223` (Enter five times,
then Right, Enter), then *OK*. On "Code not recognised", press Menu and choose *Resume*.

**Expected:** the title menu shows *New game* and *Enter code*. The keypad shows
"Enter code" over six dots, one filling for each symbol typed. *Delete* (four Downs,
Enter) before the last symbol empties the last dot. *OK* on a full row shows "Code
not recognised", with *Try again* and *Title menu*. *Resume* goes back to the view you
were in before Title was pressed, the game as it was.

### 6. Getting a save code

Press Title, choose *Enter code*, type `F22-3A2` and *OK*. Then press Menu and choose
*Get save code*.

**Expected:** after *OK* the game goes on in D'ni, at its arrival. The code screens
show "Code symbol 1 of 6" to "6 of 6", one symbol each, with *Next*: they spell
`F22-3A2` again, the code just typed. *Journal and pages* now shows the white page as
the page you carry.

### 7. A movie, the good ending and a link

From D'ni's arrival (load `F22-3A2` again if you have moved): press Left, Enter; then
Enter; then Down, Enter. You walk into Atrus's room.

**Expected:** a movie plays as you come in: Atrus looks up and asks for the page, then
waits with his hand out, the movie looping behind the room's buttons. His hand is
highlighted: Enter gives him the page, and a movie shows him take it and leave. The
next highlighted button stands for waiting: Enter brings him back (another movie), and
he sits writing. That is the good ending.

Then press Enter on the book on his desk (highlighted), then Right, Enter to open it,
then Right, Enter on its page: the book links you home to Myst Island's library (a
close view; Enter steps back into the room).

### 8. The bad ending

Load `222-3AD`, then press Left, Enter; Enter; Down, Enter, as in step 7.

**Expected:** Atrus finds you came without the page and goes back to writing. His hand
has no button. The book on his desk opens but its page has no button: there is no way
out of D'ni. Title and Menu still work.

### 9. A trapped ending

Load `E22-22E`. Press Enter to step back from the library's close view into the room,
then Left, Enter; Enter. You are at the red book. Press Down, Enter.

**Expected:** the brother takes the page and the game ends on the book's losing view:
one button, which shows the view again. Title and Menu lead on. For the other book, load
`822-22Q`, then Enter; Right, Enter; Enter; Left, Enter.

### 10. Anything else

Play on as long as you like: every ending, puzzle and age is on the disc. Note any
view that shows no highlight when it should, a move that goes somewhere unexpected, or
a player that stops, freezes or returns to its own menu.

## Results

Fill in one row per player and image. "Pass" means every step above passed; list the
steps that failed in the notes.

| Player | Firmware or version | Disc | Result | Notes |
|---|---|---|---|---|
| VLC | | ISO file | not yet run | |
| A hardware DVD player | | DVD-R | not yet run | |
| libdvdnav 6.1.1, libdvdread 6.1.3 (by hand) | Debian 13 | ISO file, PAL and NTSC images of `0.1.0+g423cbe007cc1` and `0.1.0+gd04adea72448` | pass: first play to the dock, and the keys of steps 5 to 9 | Key sequences only, nothing watched or heard: see below |
| libdvdnav 6.1.1 (backend parity test) | Debian 13 | ISO file, stills-only builds | pass | No movies or sound: see below |
| libdvdnav 6.1.1 (motion and sound tests) | Debian 13 | `VIDEO_TS` folder, synthetic | pass | Synthetic menus only: see below |
| lsdvd 0.20 | Debian 13 | ISO file, PAL image | reads it | 23 titles of one frame each, as built |
| VLC, mpv 0.40, ffmpeg | | the sound trial disc | pass | Sound held under a still only ([media.md › A still with sound](media.md#a-still-with-sound)) |

**What libdvdnav's results cover.** libdvdnav is the library VLC uses for DVD menus,
so its results are a good sign for VLC but not a substitute for it, and say nothing of
hardware players.

- **By hand, on the built images.** The parity test's replay program
  (`linking-disc/tests/dvdnav/replay.c`), with a local change to treat a menu whose
  movie loops as shown (the committed program waits for a still, which a looping menu
  never reaches), replayed the keys of steps 5 to 9 on the PAL and NTSC images of the
  versions in the table, each hashing to its value in `expected-hashes.tsv`. From
  first play it went through the opening to the dock; Title, *Enter code* and the
  keypad loaded each code to D'ni's arrival or the library, or showed "Code not
  recognised", after which Menu and *Resume* went back to the dock; and each walk
  ended where the step says: Atrus asking, away and back, the book on his desk linking
  to the library, Atrus writing with no hand after the bad ending, and each book's
  losing view with its one button. It checks the menu and the button shown after each
  key, not the pictures, the sound or the timing.
- **Backend parity** (`linking-disc/tests/parity.rs`; the real game's tests are
  ignored, [authoring.md › Backend parity](authoring.md#backend-parity)). The whole
  game built with stills only, natively and with dvdauthor, in each standard: 45,312
  key sequences on each image, the shortest path to every menu and then every key
  from there, each landing on the menu and button `ld-vm` shows, with every button's
  rectangle and neighbours as the program has them, and no complaint from
  libdvdread. It covers the menu program, the dispatchers between titlesets and the
  highlights. It does not cover the image `build` makes by default: no movies, no
  sound held under stills, and no music.
- **Motion and sound** (`ld-dvd/tests/motion.rs`). Synthetic menus authored
  natively: a motion menu with sound and buttons, and a still held over 10 s of sound
  in VOBUs of sound only, both played as menus in libdvdnav with their buttons live.
  They cover the forms the built disc's movies and background sound take, on a few
  synthetic menus.
- **The image** (`ld-dvd/tests/author.rs`, `ld-udf/tests/native.rs`). lsdvd reads a
  native image like its `VIDEO_TS` folder, and isoinfo, udfinfo, 7-Zip and xorriso
  read the image writer's output, all on the synthetic disc. No image has been
  mounted by an operating system or burnt.

The program's own DVD player, `ld-vm`, plays the disc's program to every ending in
both standards (`ld-vm/tests/real_walkthrough.rs`), but it is not a real player's
code.

## Known risks for hardware players

What the disc does that a hardware player may not expect, so that a tester knows where
to look. The numbers are for the PAL image unless said; NTSC's are within a few
percent.

- **Sound under a still, with no video.** Every still view holds its 10 seconds of
  background sound in VOBUs of sound only: one picture, then about 0.5 s units of
  sound with no video ([media.md › A still with sound](media.md#a-still-with-sound)).
  This is allowed but unusual. libdvdnav, ffmpeg, mpv and VLC play it; no hardware
  player has. A player may stop, show black, skip the sound, or ignore the buttons
  until it ends. Watch step 3 most closely.
- **Many menus per titleset.** 15,182 menus in 23 titlesets, up to 1,024 per titleset
  (the highest menu number in use is 997, in titleset 18); a commercial disc has a
  handful. Each titleset's IFO is up to 480 KiB (`VTS_16_0.IFO`), where a commercial
  disc's are tens of KiB. A player that reads the whole table into memory may run
  short, refuse the disc or slow down. libdvdread plays tables of 12,000 menus but
  warns from 10,000 ([dvd-limits.md › Where the numbers come
  from](dvd-limits.md#where-the-numbers-come-from)).
- **Large menu VOBs.** Every menu's picture, sound and movies sit in its titleset's
  menu VOB, 38 MB to 190 MB each (the largest `VTS_10_0.VOB`, 190,412,800 bytes),
  within the 1 GiB the format allows; a commercial disc's menu VOBs are a few MB. A
  player may be slow to find a menu far into one: note pauses between views.
- **Moves between titlesets.** A move to a view in another titleset goes through the
  video manager's dispatcher and loads the other titleset's IFO
  ([authoring.md › The native IFO writer](authoring.md#the-native-ifo-writer)). Expect
  a pause on such moves (as between ages, and in steps 6 to 9 after *OK*); a long one
  makes play tiresome.
- **Buttons.** Up to 34 buttons on one menu (the keypad), of the 36 the format allows.
  Buttons near the edge of the picture are grown into the action-safe area
  ([dvd-limits.md › Button rectangles](dvd-limits.md#button-rectangles)), but a TV that
  overscans more than 5 % can still cut an outline off. Buttons overlap where the
  game's hotspots do.
- **The registers.** The game's state lives in 12 of the player's 16 general
  registers and the view in another
  ([dvd-limits.md › Registers](dvd-limits.md#registers)). A player that clears them
  (on Title or Menu, on a pause, or when the screen saver starts) loses the game's
  progress or resumes in the wrong view: watch steps 4 to 6.
- **The Menu and Title keys.** The pause menu is the titleset's root menu and the
  title menu the disc's title menu. A player that offers only one of these keys, or
  maps them differently, cannot reach the other (VLC's disc-menu command calls the
  title menu, with the root menu as a fallback).
- **Long command chains.** Program chains of up to 128 commands, the format's limit,
  such as the save code's loader (161 commands in 8 chains, the longest 101,
  [dvd-limits.md › Entering a save code](dvd-limits.md#entering-a-save-code)). Watch
  for a pause or a wrong result after *OK*.
- **Motion menus that loop.** A view whose movie loops is a menu that plays its cell
  and jumps back to itself, its buttons live in every VOBU. A player may flash, pause
  or reset the highlight at each loop.
- **Titles of one frame.** Each titleset has one title, a single frame, which the
  format requires and nothing plays. A player that starts the first title instead of
  first play, or a "play" key, shows it and goes to the pause menu.
- **The image.** The UDF 1.02 and ISO 9660 image is written by the project's own
  writer, and has not been burnt or read by an operating system's drivers
  ([Results](#results)). If a burnt disc does not load, try it as a `VIDEO_TS` folder
  on a USB drive, if the player can.
