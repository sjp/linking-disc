# linking-disc

A deterministic pipeline that converts a **Myst Masterpiece Edition** (Windows) disc
image into a **DVD-Video ISO** that can be played, navigated and *completed* on an
ordinary set-top DVD player using only the remote control.

```
myst-me.iso ──► extract ──► decode game data ──► game model ──► DVD IR ──► author ──► linking-disc.iso
               (ISO9660)   (Mohawk archives,     (cards,       (menus,     (IFO/VOB,   (UDF 1.02 +
                            QuickTime movies)     hotspots,     buttons,    nav cmds)   ISO9660 bridge)
                                                  variables)    GPRM state)
```

## Intent

- **Input:** a user-supplied, legally owned Myst Masterpiece Edition ISO (Windows release).
- **Output:** a single `.iso` conforming to the DVD-Video specification, burnable to
  DVD±R and playable on a standard DVD player (and in software players such as VLC/mpv).
- **Experience:** the player moves card-to-card with the remote; hotspots become DVD
  menu buttons; puzzle state is tracked in the DVD virtual machine's general-purpose
  registers (GPRMs) so the game is genuinely playable start to finish, not a slideshow.
- **Determinism:** the same input ISO + the same pipeline version must produce a
  byte-identical output ISO. See [docs/design.md](docs/design.md#determinism).

## Non-negotiable rules

1. **No copyrighted game data is ever committed.** Source ISOs, extracted files and every
   derived asset (images, audio, video, intermediate files, output ISOs) live in
   git-ignored directories (`source/`, `work/`, `out/`). Tests that need game data are
   skipped when it is absent; CI fixtures must be synthetic.
2. The pipeline only *reads* the source ISO; it never modifies it.
3. The input is identified by hash. Unknown inputs are rejected (or explicitly allowed
   with a flag), because determinism is only guaranteed for known-good inputs.

## Status

The whole game builds, in PAL and NTSC, into a disc of about 1.6 GB that fits a
single-layer DVD. The pipeline's own DVD player plays it through to every ending, and
it passes the player test plan in VLC, the reference player. Hardware DVD players are
untested.

To build a disc from your own copy of the game, play it and burn it, see the
**[user guide](docs/user-guide.md)**.

For how it works:

- [docs/design.md](docs/design.md) — goals, constraints, architecture, open problems
- [docs/tooling.md](docs/tooling.md) — tool and library recommendations (Rust-first)
- [CONTRIBUTING.md](CONTRIBUTING.md) — crate layout, error policy and the game-data rule
- [docs/release.md](docs/release.md) — versioning, the release checklist, and checking
  a build against a release; [CHANGELOG.md](CHANGELOG.md) — what each release holds

## Licence

MIT — see [LICENSE](LICENSE). This covers the pipeline code only; Myst and all of its
assets remain © Cyan and are never distributed by this project.

The text of the disc's own screens is set in Terminus Bold
(`crates/ld-media/fonts/ter-u16b.bdf`, unmodified), © Dimitar Toshkov Zhekov, under the
SIL Open Font License 1.1 ([`crates/ld-media/fonts/OFL.TXT`](crates/ld-media/fonts/OFL.TXT)).
