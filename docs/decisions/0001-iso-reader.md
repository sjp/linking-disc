# 0001: ISO 9660 + Joliet reader

- **Status:** accepted
- **Date:** 2026-12-08
- **Affects:** `ld-source` (reader), `ld-testkit` (synthetic ISO builder), `ld-udf` (ISO 9660
  bridge writer)

## Context

`ld-source` must read the user's Myst Masterpiece Edition ISO: list every file under its
real name and hand out file extents so later stages can hash or stream file contents
without copying them. The known source disc is plain ISO 9660 with a Joliet
(UCS-2 level 3) supplementary volume descriptor and no Rock Ridge. Its long and
mixed-case names, such as `QTW/Myst FlyBy.mov`, exist only in the Joliet tree; the
primary tree has 8.3 upper-case names.

tooling.md suggested the `cdfs` or `iso9660` crate, or a small hand-rolled reader. All
three were tried against the real disc and against small synthetic images built with
`genisoimage -J -joliet-long` (non-ASCII names, spaces, names longer than 31 characters,
zero-length files). Each reader listed the full tree (path, extent LBA, length), and the
listings were compared with each other and with `isoinfo -l` / `isoinfo -J -f`.

### What the evaluation found about the disc

These are format facts that any reader of this disc must handle:

- **CD-ROM XA directory records.** Every directory record ends with a 14-byte CD-ROM XA
  system-use field (signature `XA`), including the root directory record embedded in
  the volume descriptors, whose length byte therefore says 48 although the field in the
  descriptor is only 34 bytes long. A parser that trusts that length byte reads past
  the field and misaligns everything after it.
- **Joliet escape padded with spaces.** The supplementary descriptor's escape sequence
  field is `%/E` followed by spaces instead of zeros (`isoinfo` warns about this). Only
  the first three bytes identify the UCS-2 level.
- **Joliet names carry versions.** Joliet file identifiers end in `;1`, like primary
  ones, and the zero-length Mac `Icon` files are stored as `Icon.;1`. After removing the
  version and the trailing `.` of an empty extension, the names match what Windows
  shows.
- **Both trees share extents.** Every file in the Joliet tree points at the same
  (LBA, length) as its counterpart in the primary tree, so either tree reaches the same
  data.
- No multi-extent or interleaved files, no associated files, no extended attribute
  records, and all Joliet names are ASCII.

## Options

### 1. `cdfs` 0.2.3

Fork of `iso9660` with Joliet and Rock Ridge support. MIT OR Apache-2.0. Last release
October 2023.

- It does **not build** without the libfuse3 development package: the crate ships a
  FUSE mount binary inside the library crate, and `fuser`, `clap`, `simple_logger` and
  `libc` are non-optional dependencies.
- With the binary removed from a local copy, it **fails to open the disc**: it parses
  the volume descriptor's root directory record using the record's own length (48,
  because of the XA field), misreads the rest of the descriptor and returns a parse
  error. After patching that locally, its Joliet and primary listings matched the other
  readers exactly.
- Joliet: decodes UTF-16BE, strips the version and the trailing `.`. Picks one tree for
  the whole volume (Rock Ridge, else Joliet, else primary); the primary tree stays
  reachable. Undecodable names trip an `assert!` with the default features rather than
  returning an error, and trailing spaces in names are silently trimmed.
- Extents: `header().extent_loc` / `extent_length` are public fields, but the header
  type is not exported by name.
- `Read + Seek` without loading the image; the reader sits in an `Rc<RefCell<_>>`, so
  nothing built on it is `Send`.

### 2. `iso9660` 0.1.1

The original crate `cdfs` was forked from. MIT OR Apache-2.0. Last release April 2023,
described by its author as incomplete.

- **No Joliet support**: parsing supplementary volume descriptors is commented out, so
  only the 8.3 primary names are available. That rules it out on its own.
- The primary listing of the disc was correct.

### 3. Hand-rolled reader

A prototype of about 90 lines: walk the volume descriptors from LBA 16 to the
terminator, take the root directory record from the primary or Joliet descriptor, then
walk directory extents sector by sector.

- Both its Joliet and primary listings matched `isoinfo` and the patched `cdfs` on every
  entry, paths, LBAs and lengths, and the synthetic images too.
- Handles the XA field by never trusting the root record's length byte inside the
  descriptor and by ignoring system-use bytes in directory records.
- No dependencies beyond `std`, no `unsafe`, errors under our control.

### Criteria

| Criterion | `cdfs` 0.2.3 | `iso9660` 0.1.1 | Hand-rolled |
|---|---|---|---|
| Opens the source disc | ❌ parse error (XA root record); ✅ after a local patch | ✅ | ✅ |
| Joliet names (UCS-2 BE), fallback to primary | ✅ whole-volume choice, primary reachable; panics on bad UCS-2, trims trailing spaces | ❌ no Joliet | ✅ written to our rules |
| Exposes extents (LBA + length) | ✅ via `header()` fields | ✅ via `header()` fields | ✅ |
| `Read + Seek`, image not loaded into memory | ✅ (not `Send`: `Rc<RefCell>`) | ✅ (not `Send`) | ✅ |
| Deterministic, sorted listing | ❌ on-disc order; caller sorts | ❌ on-disc order; caller sorts | ✅ sorted with `BTreeMap` |
| Licence | MIT OR Apache-2.0 ✅ | MIT OR Apache-2.0 ✅ | MIT (ours) ✅ |
| Maintenance | last release 2023-10 | last release 2023-04, "incomplete" | ours |
| Dependency weight | 46 crates + system libfuse3 (FUSE binary in the library crate) | 9 crates (`nom`, `time`, `bitflags`) | none |
| `unsafe` | none in the library; in its FUSE binary and in `fuser`, `libc` | one `unsafe fn` behind a nightly-only feature | none (`unsafe_code` is forbidden) |
| Carries over to the ISO 9660 bridge writer | ❌ read-only `nom` parsers | ❌ read-only `nom` parsers | ✅ same record layouts, both-endian fields and name rules |

Other ISO crates exist on crates.io; they were outside the scope of this comparison and
were not evaluated.

## Decision

**Write our own ISO 9660 + Joliet reader in `ld-source`.** No crate is added.

Neither crate is usable as published: `cdfs` does not build without a FUSE system
library and cannot open the source disc, and `iso9660` has no Joliet. The format subset
we need is small, the prototype already matched `isoinfo` on the real disc, and owning
the code makes the disc's quirks (XA fields, space-padded escape) explicit and tested
rather than patched around in a fork.

## Consequences

The reader must:

- Read volume descriptors from LBA 16 until the terminator (type 255) and require the
  `CD001` identifier and a 2048-byte logical block size.
- Use the Joliet tree when a supplementary descriptor has escape sequence `%/@`, `%/C`
  or `%/E` in its first three bytes (ignore the rest of the field); otherwise use the
  primary tree. The choice is made once per volume, not per entry.
- Read the root directory record from the 34-byte field of the descriptor, ignoring its
  length byte beyond that.
- Walk directory extents one sector at a time: records never cross a sector boundary,
  and a zero length byte means the rest of the sector is padding. Skip the `.` and `..`
  records (identifiers `0x00` and `0x01`). Ignore system-use bytes.
- Decode Joliet names as UTF-16BE and return an error on invalid UTF-16 instead of
  replacing characters. Decode primary names as ASCII. For both, remove the `;version`
  suffix and then one trailing `.`. Keep all other characters, including spaces.
- Return an error, not a panic, for anything out of bounds, multi-extent files
  (flag `0x80`), interleaved files (non-zero file unit size or gap), associated files
  and extended attribute records.
- Return entries in a sorted, deterministic order (`BTreeMap` keyed by name), and expose
  each file's extent LBA and length so callers can hash or copy by seeking.
- Take any `Read + Seek` and read only the sectors it needs.

Tests use synthetic images from `ld-testkit`; tests against the real disc are
`#[ignore]`d. The synthetic builder should stay independent of the reader (written
from the specification, not from the reader's code) so that a misunderstanding in one
is caught by the other. It should be able to add the XA system-use field and a
space-padded Joliet escape so those paths are covered in CI.

The structures the reader parses (volume descriptors, directory records, both-endian
fields, name rules) are the same ones the ISO 9660 bridge writer in `ld-udf` has to
produce, so that work starts from code and tests we already own.
