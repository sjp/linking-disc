# Mohawk archive container

Every age (stack) of the game, plus a few support files, is a Mohawk archive: a `.dat`
file that holds many resources, each identified by a four-byte **type** and a 16-bit
**ID**, and optionally a **name**. This page describes the container only, as read by
`ld-mohawk`. The contents of individual resource types are described separately:
[images](images.md), [cards](cards.md), [hotspots](hotspots.md) and
[scripts](scripts.md); [inventory.md](../inventory.md) lists every type found.

It is written from public descriptions of the format and our own inspection of the
archives on the known disc. Statements marked *observed* hold for every archive on that
disc but are not known to be required by the format.

All integers in the container are big-endian and unsigned; the data inside the
resources is mostly little-endian. Offsets are in bytes.

## Overall layout

```
0         MHWK header (8 bytes)
8         RSRC header (20 bytes)
28        8 bytes, meaning unknown
36        resource data, back to back
dir       resource directory: type table, resource tables, name tables,
          name list, file table
total     end of archive
```

*Observed:* the 8 bytes after the header are always `00 04 00 00 00 00 00 00`; the
resource data fills the space between them and the directory exactly, with no gaps;
the directory is the last thing in the file; and the file length equals the total size
in the `RSRC` header.

## Headers

| Offset | Size | Field |
|---|---|---|
| 0 | 4 | `MHWK` |
| 4 | 4 | length of the rest of the file (total size − 8) |
| 8 | 4 | `RSRC` |
| 12 | 2 | version, `0x0100` |
| 14 | 2 | compaction marker (*observed:* always 1; not interpreted) |
| 16 | 4 | total size of the archive |
| 20 | 4 | absolute offset of the resource directory |
| 24 | 2 | offset of the file table, relative to the directory |
| 26 | 2 | size of the file table in bytes |

## Resource directory

Every offset inside the directory is a 16-bit value relative to the start of the
directory, except name offsets, which are relative to the name list.

The directory starts with:

| Offset | Size | Field |
|---|---|---|
| 0 | 2 | offset of the name list |
| 2 | 2 | number of types *n* |
| 4 | 8 × *n* | type table |

Each type table entry is:

| Size | Field |
|---|---|
| 4 | type tag, e.g. `PICT` |
| 2 | offset of this type's resource table |
| 2 | offset of this type's name table |

*Observed:* tags are printable ASCII; the type table lists them in alphabetical order,
though their tables are not laid out in that order.

### Resource table

A 2-byte count, then one 4-byte entry per resource:

| Size | Field |
|---|---|
| 2 | resource ID |
| 2 | file table index (1-based) |

*Observed:* entries are sorted by ID, and no file table entry is used by more than one
resource.

### Name table

A 2-byte count (often 0), then one 4-byte entry per named resource:

| Size | Field |
|---|---|
| 2 | offset of the name in the name list |
| 2 | file table index (1-based) of the named resource |

A name is tied to a resource through the file table index, not the resource ID or its
position in the resource table. Names are NUL-terminated ASCII strings in the name
list. *Observed:* only sound (`MSND`) resources have names, and name table entries are
usually, but not always, sorted by name.

### File table

A 4-byte count, then one 10-byte entry per resource, so its size is 4 + 10 × count:

| Size | Field |
|---|---|
| 4 | absolute offset of the resource's bytes |
| 2 | size, low 16 bits |
| 1 | size, high 8 bits |
| 1 | flags |
| 2 | unknown (*observed:* always 0) |

The size is therefore 24 bits. The flags are kept but not interpreted; values seen on
the disc are `0x00`, `0x20` and `0x80`.

## Validation in `ld-mohawk`

`Archive::open` reads the headers and the directory only, and rejects an archive when:

- a signature is not `MHWK` or `RSRC`, or the version is not `0x0100`;
- the file is shorter than the total size, or the `MHWK` length is not total size − 8;
- the directory offset lies inside the header or past the end;
- a table or name runs past the end of the archive;
- the file table size does not match its count;
- a resource's bytes do not lie between the end of the header and the directory, or
  two file table entries share bytes;
- a resource or name points at a file table index that does not exist, or a name
  points at a file that is not a resource of its own type;
- a type appears twice, or an ID appears twice within a type;
- a name is not ASCII.

Resource bytes are read on demand, by `(type, ID)` or `(type, name)`.
