# User guide

This guide is for someone who owns Myst Masterpiece Edition for Windows and wants to
play it on a DVD player. It covers making a disc image of your CD, building the DVD
image from it, checking the build, playing the result, and burning it to a DVD.
You do not need to know Rust. You will need to type a few commands in a terminal.

There are two ways to get the program: compile it in the project's
[build environment](#set-up-the-build-environment), which also has the exact ffmpeg the
project's recorded results were made with, or [download it](#download-the-program)
ready-built and install ffmpeg yourself.

The project never ships any part of the game. Everything is made on your own machine
from your own copy, and stays there: the DVD image you build contains the game's
pictures, sound and movies, so it is for your own use and must not be shared.

## Contents

- [What you need](#what-you-need)
- [Make an image of your CD](#make-an-image-of-your-cd)
- [Set up the build environment](#set-up-the-build-environment)
- [Download the program](#download-the-program)
- [Build the disc](#build-the-disc)
- [Check the build (optional)](#check-the-build-optional)
- [Play the disc](#play-the-disc)
- [Burn a DVD](#burn-a-dvd)
- [Troubleshooting](#troubleshooting)

## What you need

- **The game**: the CD of *Myst Masterpiece Edition* for **Windows**, or a disc image
  (`.iso`) made from it. Other editions (the original 1993 Myst, the Mac Masterpiece
  Edition, realMyst) are not supported.
- **A computer with Docker** (Docker Desktop on Windows or macOS, Docker Engine on
  Linux) and either Visual Studio Code with the Dev Containers extension or the
  `devcontainer` command-line tool. The build runs inside a container, so nothing else
  needs installing on the computer itself. Or, with the
  [downloaded program](#download-the-program), a computer with ffmpeg and no Docker.
- **Disk space**: about 10 GB per video standard (the work cache and the finished
  image), plus a few GB for the container. Allow 15 GB free for one standard and 25 GB
  for both. Checking a build (`verify`) needs about 10 GB more while it runs.
- **Memory**: the build peaks at about 4 GB. Give the container at least 6 GB (Docker
  Desktop's default may be lower; change it under Settings › Resources).
- **Time**: about half an hour per standard on an 8-core machine the first time, and
  about 20 minutes for each build after that.
- **To play it**: VLC on a computer, or a DVD player and blank DVD±R discs (a
  single-layer 4.7 GB disc is enough).

## Make an image of your CD

If you already have an `.iso` of the Windows Masterpiece Edition CD, skip to
[checking it](#check-the-image).

The build reads a plain, sector-by-sector image of the data CD (an ISO 9660 image,
2,048 bytes per sector). Any tool that makes one will do. The methods below are
common ones; they are given as general advice and were not tested for this guide.

- **Linux**: put the CD in the drive and copy it with `dd` (the drive may be
  `/dev/sr0`, `/dev/cdrom` or similar):

  ```sh
  dd if=/dev/sr0 of=myst.iso bs=2048 status=progress
  ```

  or with `readom` (from the `wodim` package): `readom dev=/dev/sr0 f=myst.iso`.
- **Windows**: use a disc-imaging tool's "create image from disc" feature (ImgBurn's
  *Create image file from disc*, for example), saving as `.iso`.
- **macOS**: in Disk Utility, select the CD and choose *File › New Image › Image from
  …*, format *DVD/CD master*. This writes a `.cdr` file, which is an ISO image: rename
  it to `.iso`.

### Check the image

The build only accepts images it knows, so that the output is the same for everyone
with the same disc. The known image is:

| | |
|---|---|
| Edition | Myst Masterpiece Edition, Windows |
| Size | 653,811,712 bytes |
| SHA-256 | `487061a281449b603cecfad6799d52f0a52977479e18faa91789e42feafbf289` |
| Volume name | `MYST_M_E` |

You can compare the hash yourself (`sha256sum myst.iso` on Linux, `shasum -a 256
myst.iso` on macOS, `certutil -hashfile myst.iso SHA256` on Windows), or let the build
tell you: it checks the hash before doing anything else.

If your image does not match:

- check the size first. A different size usually means the imaging tool added or
  dropped sectors; try another tool or method;
- make sure it is the Windows edition, not the Mac one;
- if it is the right edition and still differs, it may be a different pressing. You can
  try it with `--allow-unknown-input` ([below](#unknown-source-image)), but the build
  may fail if its files differ, and its output is marked unverified.

## Set up the build environment

The repository comes with a development container (`.devcontainer/`), which is the
supported way to build. It sets up the exact tool versions the build expects, so that
the result is reproducible:

- Debian 13 (trixie) with Rust 1.100.1;
- ffmpeg 7.1.5, which decodes the game's movies and encodes the DVD's video and sound
  (the only external program a normal build runs), from a fixed Debian snapshot;
- dvdauthor, genisoimage and a few tools for inspecting discs (lsdvd, xorriso, 7-Zip,
  mediainfo, udftools), which the project's tests use;
- Node.js and Claude Code, which the project's development uses and the build does not
  need.

Building elsewhere may work, with the [downloaded program](#download-the-program) or one
you compile yourself, but the build warns about an ffmpeg whose version differs from the
pinned one (see [Troubleshooting](#a-tool-has-the-wrong-version)), and the output may
not match.

To set it up:

1. Clone the repository (or download and unpack it) on the computer with Docker.
2. Open the folder in Visual Studio Code and choose *Reopen in Container* when asked
   (or run *Dev Containers: Reopen in Container* from the command palette). With the
   command-line tool instead: `devcontainer up --workspace-folder .`, then
   `devcontainer exec --workspace-folder . bash` for a shell inside it.
3. Wait for the first setup to finish. It downloads the base image and installs the
   tools, which takes several minutes. At the end it prints the installed tool
   versions; a warning there means they differ from the pinned ones.

All the commands below are typed in a terminal **inside the container** (in VS Code:
*Terminal › New Terminal*), in the repository's folder. The repository folder is shared
with your computer, so the finished image appears in its `out/` folder on your computer
too.

## Download the program

This is instead of the build environment above. Each release after 0.1.1 has the program
ready-built, on the project's
[releases page](https://github.com/sjp/linking-disc/releases):

| Computer | File (`X.Y.Z` is the version) |
|---|---|
| Windows 10 or later, x86-64 (Intel or AMD) | `linking-disc-X.Y.Z-x86_64-pc-windows-msvc.zip` |
| macOS 11 or later, Apple silicon | `linking-disc-X.Y.Z-aarch64-apple-darwin.tar.gz` |
| Linux, x86-64 (Intel or AMD) | `linking-disc-X.Y.Z-x86_64-unknown-linux-gnu.tar.gz` |
| Linux, arm64 | `linking-disc-X.Y.Z-aarch64-unknown-linux-gnu.tar.gz` |

The Linux programs need glibc 2.34 or later, which `ldd --version` shows: Debian 12,
Ubuntu 22.04, Fedora 35 and RHEL 9 have it, and so do later versions of them. They do
not run on systems without glibc, such as Alpine. There is no program for Macs with an
Intel processor; use the build environment there.

**1. Check the download** (optional). Download `SHA256SUMS` from the same release into
the same folder, and in that folder run:

- Linux: `sha256sum -c --ignore-missing SHA256SUMS`
- macOS: `shasum -a 256 -c --ignore-missing SHA256SUMS`

which prints the file's name and `OK`. On Windows, run
`certutil -hashfile linking-disc-X.Y.Z-x86_64-pc-windows-msvc.zip SHA256` and compare
the result with the file's line in `SHA256SUMS`.

**2. Unpack it.** On Windows, right-click the file and choose *Extract All…*. Elsewhere:

```sh
tar -xzf linking-disc-X.Y.Z-<target>.tar.gz
```

The folder it makes holds the program and the licences of what it is made from. In a
terminal in that folder, check that it runs:

```sh
./linking-disc --version
```

It prints the version and the commit it was built from. On Windows, type
`.\linking-disc` instead of `./linking-disc`, here and below.

The programs are not signed, so the system may warn about them the first time:

- **Windows** may show *Windows protected your PC*: choose *More info*, then *Run
  anyway*.
- **macOS** may say that it cannot check the program. Open *System Settings › Privacy &
  Security* and choose *Open Anyway*, or run
  `xattr -d com.apple.quarantine linking-disc` in the folder.

Do this only for a file whose SHA-256 you have checked.

**3. Install ffmpeg.** The build cannot run without the programs `ffmpeg` and `ffprobe`,
which come together and are not in the download. Any package of ffmpeg will do to
try: `winget install Gyan.FFmpeg` on Windows, `brew install ffmpeg` on macOS with
Homebrew, `sudo apt install ffmpeg` on Debian or Ubuntu. Open a new terminal, and check
that the program finds both:

```sh
./linking-disc tools ffmpeg ffprobe
```

It prints each one's version and path, with a warning if the version is not the one the
project uses. If they are installed but not on `PATH`, say where they are, in this
command and in each `build` or `verify`:

```sh
./linking-disc --tool ffmpeg=/path/to/ffmpeg --tool ffprobe=/path/to/ffprobe tools ffmpeg ffprobe
```

**4. Build the disc** as [below](#build-the-disc), from its second step, with
`./linking-disc` in place of `target/release/linking-disc`. Skip its third step, which
also looks for tools that only the project's tests need. The folders `source/`,
`work/` and `out/` are then in the folder you run it in.

The disc should play the same, but its bytes may differ from the project's: the recorded
hashes, which `verify` compares with, are promised only for the
[build environment](#set-up-the-build-environment), with its exact version of ffmpeg.

## Build the disc

**1. Compile the program**, unless you downloaded it. This takes a minute or two the first time:

```sh
cargo build --release --locked
```

The program is then `target/release/linking-disc`. Its `--help` lists every command
and option (`target/release/linking-disc build --help`, for example).

**2. Put your image in `source/`.** Copy the `.iso` into a folder named `source` at the
top of the repository, from your computer or from inside the container. The build finds
it by itself if it is the only `.iso` there; any file name will do. To keep it
somewhere else, add `--source path/to/myst.iso` to each command instead.

```sh
mkdir -p source
cp path/to/myst.iso source/
```

**3. Check the tools** (optional). This lists each external tool with its version, and
fails if one is missing. It warns if a version differs from the pinned one:

```sh
target/release/linking-disc tools
```

**4. Build.** Choose the video standard of your TV and player: **PAL** (Europe,
Australia and most of Asia and Africa) or **NTSC** (North and Central America, Japan,
South Korea). Many PAL-region players also play NTSC discs; few NTSC players play PAL.
PAL is the default.

```sh
target/release/linking-disc build --standard pal
```

or

```sh
target/release/linking-disc build --standard ntsc
```

The build prints a line as it finishes each step. Most of the time is one step,
compiling the game into the DVD's menu program and checking it by playing every
reachable state in the program's own DVD player. It prints nothing for about 20
minutes then; that is normal. Measured on an 8-core machine with 11 GB of memory:

| | PAL | NTSC |
|---|---:|---:|
| First build (empty work cache) | 27 min | 26 min |
| Later builds | 21 min | 21 min |

Later builds are faster because the movie and picture encoding is kept in the work
cache (`work/`). If a build stops partway, run the same command again: finished steps
are not repeated. Building both standards shares some of the cache.

**5. Find the output.** The image is written to `out/`:

| File | What it is |
|---|---|
| `out/linking-disc-pal.iso` (or `-ntsc`) | The DVD image, about 1.64 GB (PAL) or 1.55 GB (NTSC). This is the one to play or burn. |
| `….manifest.json` | What was built: the input, the program's version, the tool versions, and the image's size and SHA-256. |
| `….paths.txt` | For each of the disc's menus, the shortest sequence of remote keys that reaches it. It is a complete map of the game, so it gives away the puzzles. |
| `….registers.json` | Which of the DVD player's registers hold which part of the game's state. |

A new build overwrites the files from the last one. The work cache in `work/` can be
deleted at any time to free space; the next build then takes as long as the first.

## Check the build (optional)

Builds are reproducible: the same image and the same version of this program give the
same DVD image, byte for byte. `verify` checks that your build matches the one the
project recorded. It builds the whole game again in a fresh cache (in `work/verify/`)
and compares every step's result with the expected hashes in `expected-hashes.tsv`,
naming the first step that differs:

```sh
target/release/linking-disc verify --standard pal
```

Without `--standard`, it checks both standards, one after the other. It takes as long as
a first build: about 27 minutes per standard on the machine above. If every step matches
it prints `every stage as expected` with the image's SHA-256, and removes its build; if
not, it keeps the build in `work/verify/` for comparison and fails.

The expected hashes are the same on every processor architecture: the build avoids
the parts of ffmpeg that give different bytes on different processors. The real game's
hashes have been checked on **ARM64** (such as Apple Silicon Macs). On x86-64 (Intel or
AMD) the build is meant to give the same bytes, and the project's synthetic test disc
does, but the real game has not yet been checked there; if `verify` reports a difference
on an x86-64 computer, please report it, with the stage it names.

A quicker check of an image you have already built is its SHA-256, which is also in its
manifest:

```sh
sha256sum out/linking-disc-pal.iso
```

At the current version, the PAL image's SHA-256 is
`3e92a4092f6c25fb76c6167e2cfaef4a28152d22830a5e0c7b9bf0007748be5d` and the NTSC
image's `1139544d91cc9002babde0ee3204dbe452af61a476e5219b7a53a5375cc9a92c`. Other
versions of the program give other images. Each release's hashes are in
[CHANGELOG.md](../CHANGELOG.md), and [release.md › Checking a build against a
release](release.md#checking-a-build-against-a-release) shows how to check that your
program is the release's.

## Play the disc

The disc is a DVD made entirely of menus: each view of the game is a menu, and the
places you can click in the game are its buttons. You play with the remote's arrow keys
and Enter (OK, Select). The DVD keeps the game's state in the player's memory, so
puzzles, pages and endings work as in the game.

**Testing status.** The program's own DVD player plays the disc's program through to
every ending, and the disc has been read and replayed by libdvdnav, the DVD library
used by VLC. It has been played by hand in VLC 3 on macOS, passing every step of the
test plan in [players.md](players.md). VLC is the reference player: a release is
checked in it. Hardware DVD players are untested. That page has the plan, which works
on any player, the results so far and what to watch for on a hardware player; reports
of how it plays on yours are welcome.

### On a computer: VLC

VLC plays DVD menus from an image file. Open the `.iso` with *Media › Open Disc…*,
choose *DVD*, leave *No disc menus* unticked, and browse to the file (or drag the `.iso`
onto VLC's window). Use the arrow keys and Enter to move between and press buttons.
The remote's Menu key, which opens the pause menu, is *Playback › Root menu*; the Title
key is VLC's other disc-menu command, the disc's title menu.

mpv does not support DVD menus and cannot play the disc.

### On a DVD player

Burn the image to a DVD ([below](#burn-a-dvd)) and play it like any DVD. Some players
can also play an image from a USB drive or a network share; whether yours handles a
disc of menus that way varies.

### The remote

| Key | What it does |
|---|---|
| Arrows | Move between the buttons of the current view. The selected button is outlined, with a mark in its middle: an arrow up to walk forward, left or right to turn, a ring to use something. |
| Enter (OK) | Press the highlighted button: walk, turn, use something, or skip a long movie. |
| Menu | The pause menu: *Resume*, *Get save code*, *Journal and pages*. |
| Title (Top Menu) | The title menu: *New game*, *Enter code*. |
| Return | Nothing. |

Turning and walking are buttons too, where the game shows its arrow cursors.

### Starting

The disc starts the game by itself: the opening plays, and you arrive on the island.
To start again, or to continue from a save code, press Title.

### Save codes

A DVD player cannot save, so the disc gives you a code to write down instead.

- **Getting a code**: press Menu and choose *Get save code*. The code is six symbols,
  shown one per screen ("Code symbol 1 of 6"); choose *Next* for the next one. Write
  them all down. Codes use the digits 2–9 and the letters A–Z except I and O, so they
  cannot be misread.
- **Entering a code**: press Title and choose *Enter code*. Choose each symbol on the
  keypad in turn (*Delete* removes the last one; dots show how many you have entered),
  then *OK*. A mistyped code shows *Code not recognised*, with *Try again*.
- **What a code keeps**: your long-term progress (the pages in each book and the page
  you carry, the ways you have opened to the other ages, and the ending). It does not
  keep where you were or the puzzles inside an age: loading a code puts you at the
  arrival point of the age you were in (on the island, the library).

### Journal and pages

Menu › *Journal and pages* shows the page you are carrying, then the pages returned to
each book, with *Next* between them. It lists pages only.

### Endings

Every ending of the game can be reached on the disc. If an ending leaves you with
nowhere to go, press Title to start a new game or enter a code, or Menu for a save
code.

### What differs from the PC game

- **No mouse.** Every hotspot is a button you reach with the arrows. Controls you drag
  or hold in the game (levers, sliders, dials and wheels) become buttons that step them
  one position at a time, and controls with very many positions step between the
  positions that matter. Some panels show each control on a close-up of its own. Every
  puzzle keeps its logic and its solution.
- **No timers.** Where the game counts down, the disc waits for you to choose.
- **Puzzles reset.** Each age except the island resets its puzzles each time you enter
  it, and a few single-view dials reset when you come back to them. Progress (pages,
  ways opened, endings) is always kept.
- **Saving** is by code only, from the pause menu, as above.
- **Movies** play where the game plays them. A movie that a button starts plays to
  its end before you can go on; one longer than 10 seconds can be skipped with Enter.
  Movies that loop in the game loop behind the view's buttons.
- **Sound.** Views are silent: the game's background sound, which plays on from view
  to view, is not on the disc, as a DVD menu cannot carry a sound on into the next and
  would start it again at every step. Music plays its first 10 seconds as you arrive
  where it starts, and movies, linking and clicks have their sounds. A few other
  sounds and pieces of music the game plays are not on the disc.

## Burn a DVD

The image is about 1.6 GB, so a single-layer DVD-R or DVD+R (4.7 GB) is enough. DVD-R
is accepted by more older players. This is general advice for burning any DVD-Video
image; burning was not tested for this guide.

- **Burn the image as a disc image**, not as a file. Use your burning program's
  "burn image" or "write image file to disc" option. A disc with the `.iso` file on it
  will not play.
- **Write slowly** (4× or 8×) and **disc-at-once**, and let the program **verify** the
  disc after writing, if it offers to. Slow, verified burns read more reliably on older
  players.
- Tools: on Windows, the built-in *Burn disc image* (right-click the `.iso`) or ImgBurn;
  on macOS, `hdiutil burn out/linking-disc-pal.iso` in Terminal; on Linux,
  `growisofs -dvd-compat -speed=4 -Z /dev/sr0=out/linking-disc-pal.iso` (package
  `growisofs`), or a graphical burner such as Brasero or K3b. Burn from your computer,
  not from inside the container.
- Rewritable discs (DVD±RW) also work in many players, and are handy for trying a
  build.

## Troubleshooting

### No image found, or several

`no .iso file in source` or `several .iso files in source`: put exactly one `.iso` in
`source/`, or name the image with `--source path/to/myst.iso`.

### Unknown source image

`unknown source image … size … SHA-256 …`: the image is not the known one. See
[Check the image](#check-the-image). To build from it anyway:

```sh
target/release/linking-disc --allow-unknown-input build --standard pal
```

The output is then marked unverified in its manifest, and `verify` refuses unknown
images.

### A tool has the wrong version

The build checks the versions of ffmpeg and ffprobe before it starts, and prints a
warning if one differs from `tool-versions.tsv`. It carries on, but the result may not
match anyone else's. Add `--require-pinned-tools` to make it stop instead.

Inside the container, the warning means the container's setup did not finish; rebuild it
(*Dev Containers: Rebuild Container*).

### The build seems stuck

Compiling and checking the game takes about 20 minutes without printing anything. Watch
the CPU use: if it is busy, the build is working.

### The build is killed, or the computer slows to a crawl

The container is short of memory. Give it more (at least 6 GB) in Docker's settings,
close other programs, and run the build again.

### Out of disk space

The work cache grows with each new version of the program, as old results are kept.
Delete `work/` to free its space (the next build starts from scratch), and delete
images in `out/` you no longer need.

### The disc does not play, or plays badly

- Check that the image was burnt as an image (the disc should show a `VIDEO_TS` folder,
  not an `.iso` file).
- Try burning at a lower speed, or on another brand of disc, or DVD-R instead of DVD+R.
- Check that the player supports the standard you built (PAL or NTSC); build the other
  if not.
- Try the image in VLC. If it plays there and not on your player, the player may not
  handle a disc made of menus with sound and no video; please report the player's make
  and model.
