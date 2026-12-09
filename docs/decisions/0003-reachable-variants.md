# 0003: Reachable variants, the authoring backend and the save-code screens

- **Status:** accepted
- **Date:** 2026-12-09
- **Affects:** `ld-dvd`, `ld-compile`, `ld-media` (authoring), `ld-myst` (lowering of
  variants), save codes

## Context

Every look a card can have in some game state is a still of its own, and every set of
live buttons on a still is a menu of its own, as a DVD menu cannot hide a button. The
dvdauthor backend holds at most 3,822 menus (39 titlesets of 98,
[dvd-limits.md](../dvd-limits.md#limits)), less the save-code, keypad and pause menus.
The Phase 2 report put the disc's size limit at about ten times its menu count
([phase-2-prototype.md › Sizes](../reports/phase-2-prototype.md#sizes)). Save codes are
shown either as one still per reachable checkpoint state or one symbol per screen
([design.md › Save codes](../design.md#save-codes)).

Standing decisions: every age but Myst Island resets its puzzle state on entry,
single-card dials reset on entering their card, save codes keep "Selenitic reachable"
and "Channelwood reachable", and if the reachable variants exceed dvdauthor's limit, the
native Rust authoring backend is brought forward from Phase 5.

## Findings

The counts and their method are in [lowering.md › State variants](../lowering.md#state-variants)
and [› Checkpoint states](../lowering.md#checkpoint-states). They are upper bounds.

- **Menus.** Without the four combination panels, the game needs at most 16,256 stills
  and 16,978 menus, over 1,326 cards of which 445 vary. That is 4.4 times dvdauthor's
  limit. Fifteen cards make up 13,860 of them (the generator, the maze runner's window,
  the tower map, the cabin safe, the clock tower's time seen from eight places, the
  receiver, the clock gears, the imager, the combination book); the other 1,307 cards
  need 2,396 stills and 3,118 menus, which alone would come close to the limit once
  the save-code screens are added.
- **Combination panels.** The fireplace grid (2⁴⁸ looks), the rocket's sliders (36⁵),
  the sound lock (10⁵) and Mechanical's code lock (10⁴) show several controls at once.
  One still per combination is out of reach for any backend and any disc.
- **The rules for registers change no count.** Resetting an age or a dial on entry
  keeps every value reachable while the player is there.
- **Size.** At the Phase 2 measured 73,317 bytes per PAL menu (65,862 NTSC), 17,000
  menus are 1.25 GB (1.12 GB NTSC). With the Phase 2 estimates for movies and sound,
  the disc comes to 3.5 GB (75 % of a DVD-5) with movies at 4 Mbit/s, 4.0 GB (86 %) at
  5 Mbit/s and 4.5 GB (97 %) at 6 Mbit/s, PAL. An ambient loop in every menu no longer
  fits: a 10-second AC-3 loop per menu would add 4.1 GB.
- **Checkpoint states.** 147,472 states of progress, 589,888 with the arrival point:
  20 bits as one number, 22 as separate fields, so 5 or 6 symbols with the check
  symbol.

## Decision

1. **dvdauthor cannot hold the game.** As decided beforehand for this case, the native
   Rust authoring backend (the IFO writer, the menu muxer and the subpicture encoder of
   Phase 5) is brought forward into Phase 3, ahead of command generation (whose
   command counts depend on the backend) and the build of every age. genisoimage stays
   until Phase 5. With its own layout the backend can address 32,767 menus per domain
   (`LinkPGCN`) in up to 99 titlesets, and without dvdauthor's jumppad it leaves
   `g13`–`g15` to the game: 16 registers instead of 13.
2. **Save codes are shown one symbol per screen**: 32 × the code's length screens (160
   to 192), whatever the number of states. One still per state would need 589,888.
3. **Combination panels show one control at a time.** The panel's card shows its controls at rest; each control (a row of the
   fireplace grid, a slider, a shape of the code lock) has a close-up whose stills show
   only that control's state, and the check uses the stored state as before. On these
   numbers that is 6 × 256 = 1,536 stills for the grid by rows (96 by buttons), 5 × 36 =
   180 for the rocket, 5 × 10 = 50 for the sound lock and 4 × 10 = 40 for the code
   lock, about 1,800 in all. The cabin safe (2,000) and the generator (3,072) fit
   without it but may use it too (30 and 20 or so).
4. **Zip mode is never shown on the disc**, as in the original's default: the zip-mode
   hotspots become no button, so they add no menus.
5. **Not taken now:** merging visually near-identical variants (the clock's time seen
   from far away, 144 stills on each of several cards). It stays a lever for the size
   budget once movies are measured in Phase 4.

## Consequences

- Phase 3 gains the work below; command generation, the dispatcher and remote menus,
  the save-code screens and the build of every age wait for it. Phase 5 keeps the UDF
  writer and whatever the native authoring does not yet cover.
  1. **Native IFO/BUP writer for menus**: video manager and titleset tables, menu
     program chains of any number (`VTSM_PGCI_UT`), cell and VOBU address maps,
     command tables; a placeholder title per titleset as now.
  2. **Native subpicture encoder** (2-bit RLE), validated against spumux output on
     synthetic menus.
  3. **Native menu VOB muxer**: the still's I-frame, the subpicture, a silent AC-3
     frame and NAV packs with the buttons (PCI) and search data (DSI).
  4. **`ld-compile` limits and layout for the native backend**: `Limits::NATIVE`,
     menus spread over titlesets without jumppad, jumps between titlesets through the
     video manager with the program's own registers, and command counts as the native
     writer packs them; `g13`–`g15` handed to the register allocation.
  5. **Backend parity test**: the dvdauthor and native backends play the synthetic disc
     alike in `ld-vm` and in libdvdnav, before `build` switches to the native backend.
- The lowering of variants works per card from these counts, with the panels' close-ups
  in place of their combinations and no zip-mode buttons.
- The size budget holds at 4 and 5 Mbit/s movies but not with an ambient loop in every
  menu; Phase 4 chooses movie bitrates and where loops go with these menu counts.
- A titleset of thousands of menus has not been tried on a player; the backend should
  spread menus over titlesets (about 172 each over 99) unless a player test shows large
  menu domains work.
