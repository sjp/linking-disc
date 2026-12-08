# Images: `PICT` and `WDIB`

Two resource types hold pictures. `PICT` holds the card images and most overlays;
`WDIB` holds cursors, small images and a few full frames. The type tag is not a
reliable guide to the encoding: a handful of resources of each type use the other
type's encoding, so a decoder has to look at the bytes. Counts are in
[inventory.md › Images](../inventory.md#images).

Written from our own inspection of the archives on the known disc. *Observed* means it
holds for every resource on that disc; *guess* means it is not yet confirmed.

## Telling the encodings apart

| First bytes | Encoding | Found in |
|---|---|---|
| 512 zero bytes, then `00 xx` … `00 11 02 FF` | Mac PICT version 2 | 3,013 `PICT`, 1 `WDIB` |
| 4-byte length, then compressed data starting with `BM` | LZ-compressed Windows BMP | 162 `WDIB`, 3 `PICT` |

*Observed:* every image resource on the disc is one of these two.

## Mac PICT version 2

The resource is a PICT file as stored on disk: a 512-byte header (all zeros here),
then the picture. Inside the picture all values are big-endian, unlike the rest of the
resource data.

| Offset (after the 512-byte header) | Size | Field |
|---|---|---|
| 0 | 2 | picture size, low 16 bits (not reliable for large pictures) |
| 2 | 8 | bounding rectangle: top, left, bottom, right |
| 10 | 4 | `00 11 02 FF`, the version 2 marker |
| 14 | … | extended header (`0C 00` opcode), then drawing opcodes |

The width is right − left and the height bottom − top; *observed* top and left are
always 0.

Two kinds of picture occur:

- **JPEG (2,993 resources, including every card image).** The picture contains a
  QuickTime-compressed image (opcode `82 00`) whose image description names the `jpeg`
  codec at 24-bit depth. The compressed data is an ordinary baseline JFIF JPEG (SOF0,
  4:2:2 chroma): copying the bytes from the `FF D8` start-of-image marker to the
  `FF D9` end-of-image marker gives a file any JPEG decoder reads, at the size of the
  bounding rectangle. *Observed:* in all but about twenty resources only end-of-picture
  opcodes (around 130 bytes) follow the JPEG; what follows in the others is not yet
  examined.
- **Uncompressed pixel map (20 resources).** The picture draws a direct-colour pixel
  map (opcode `00 9A`), some after a Photoshop comment. Its row packing is not yet
  examined.

## LZ-compressed Windows BMP

| Offset | Size | Field |
|---|---|---|
| 0 | 4 | length of the decompressed data, little-endian |
| 4 | … | LZ-compressed data |

The decompressed data is a complete Windows `.bmp` file: `BM` file header,
`BITMAPINFOHEADER`, palette for 8-bit images, then bottom-up rows padded to 4 bytes,
uncompressed (`BI_RGB`). *Observed:* 8-bit (95) and 24-bit (67) images only; 24-bit
pixels are stored blue, green, red.

### Decompression

The compressed data is a sequence of groups. Each group starts with a flag byte whose
eight bits, least significant first, describe the next eight items:

- bit set: the item is one literal byte, copied to the output;
- bit clear: the item is a 2-byte big-endian reference. Its top 6 bits plus 3 are the
  length (3 to 66 bytes); its low 10 bits are a position in a 1,024-byte history ring.
  The bytes are copied from the ring one at a time, starting at that position and
  wrapping, so a copy may overlap what it is writing.

Every output byte is also written to the ring at its current write position, which
then advances by one, wrapping at 1,024. The ring starts filled with zeros and the
first write position is `0x3BE` (1,024 − 66). Decompression stops once the output
reaches the stated length.

*Observed:* this decodes all 165 compressed images on the disc to exactly the stated
length, consuming the input exactly, and the pictures look right. A different first
write position gives visibly wrong pictures, so the `0x3BE` start is not optional.

## Sizes

- Card images are **544×333**; 21 JPEG images are 544×332. Odd heights matter for
  4:2:0 conversion and for frame geometry.
- Cursors are `WDIB`s of 16×16 or smaller; see [hotspots.md](hotspots.md).
- Overlays (smaller `PICT`s) are drawn over a card image at a position that comes from
  the card or a script, not from the image (*guess*).

## Not yet known

- How overlays are positioned, and which overlays a card uses.
- Whether any card image is anything other than a JPEG `PICT` (the three compressed
  BMP `PICT`s are 8-bit 544×333; whether they are card images is not checked).
