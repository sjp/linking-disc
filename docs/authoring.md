# Authoring with dvdauthor

`ld-dvd` turns a `CompiledDisc` ([dvd-limits.md](dvd-limits.md)) and its encoded stills
into a `VIDEO_TS` directory. The build goes through the `Backend` trait;
`DvdauthorBackend`, the only implementation for now, uses the pinned `ffmpeg`, `spumux`
and `dvdauthor`. Everything dvdauthor-specific stays in that crate, so a native writer
can replace it without touching the stages above.

## Steps

Every step is a run of the work cache, so every intermediate is kept and nothing is
rebuilt unless its inputs change.

1. **Menu VOB** (stage `dvd-menu`, one run per menu). ffmpeg muxes the encoded still
   into a DVD program stream (`-f dvd`, bitexact, one thread), copying the video and
   adding one AC-3 frame (32 ms) of stereo silence: a menu needs no sound, but some
   players handle a VOB without audio badly. spumux then adds the highlight overlay
   as subpicture stream 0. The entry keeps `still.mpg`, the three PNGs,
   `spumux.xml` and `menu.mpg`. Button commands are not part of the run, so a change
   of target rebuilds nothing here.
2. **Control file.** `dvdauthor_xml` writes the whole disc, with jumppad on:
   - the video manager: the first-play commands, and the title menu (`entry="title"`)
     with the Title key's command;
   - each titleset's menu domain: one program chain per scene menu in menu order, so
     menu `m` of the program is dvdauthor's `menu m`, then the root menu
     (`entry="root"`) with the Menu key's command;
   - each titleset's one title, which dvdauthor requires: the still of the titleset's
     first menu, without overlay, followed by a call of the root menu. Nothing jumps to
     it.

   A scene menu selects its default button (`button = n × 1024`), shows its VOB with
   `pause="inf"`, and gives each button its command. A jump within the titleset is
   `jump menu m`; any other is `jump titleset t menu m`, which dvdauthor routes through
   its jumppad. dvdauthor also makes the first menu of each titleset the entry of the
   chapter menu, which only a key pressed during a title could show.
3. **dvdauthor** (stage `dvdauthor`, one run per disc). dvdauthor runs in the entry
   being built, on the control file and the VOBs hard-linked (or copied) into it, with
   `SOURCE_DATE_EPOCH` set. The run is keyed on the bytes of the control file and of
   every VOB, the epoch and the dvdauthor version. The entry keeps `dvdauthor.xml` and
   `VIDEO_TS`; the linked VOBs are removed before it is committed.

## Determinism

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

## Myst Island

The 239 menus of Myst Island in three titlesets give a `VIDEO_TS` of 17,958,912 bytes
for PAL and 16,162,816 bytes for NTSC, almost all of it the menu VOBs
(`VTS_0n_0.VOB`).
