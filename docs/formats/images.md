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

Opcodes are 2 bytes and start on even offsets, so an opcode whose data has an odd
length is followed by a pad byte. The extended header (version −2, 24 bytes) gives the
picture's native resolution and its frame at that resolution. Drawing coordinates are
in that native frame, while the frame at offset 2 is scaled to 72 dpi. *Observed:* the
two frames are the same except in one picture, a full-frame pixel map saved at 73.125
dpi, whose 72 dpi frame is 536×328 and whose native frame and pixels are 544×333.

*Observed:* every picture draws exactly one image, at the top-left corner of its
frame and covering it. Besides that, pictures contain only state changes (clip
region, colours, text font and size), comments and the end-of-picture opcode `00 FF`.

Three kinds of picture occur:

- **JPEG (2,993 resources, including every card image).** The image is drawn by a
  QuickTime-compressed image opcode (`82 00`), whose data is a 4-byte length, then a
  68-byte header (a 3×3 transformation matrix, *observed* the identity, and the sizes
  of an optional matte and mask, *observed* none), then a QuickTime image description
  (its own length first) naming the `jpeg` codec at 24-bit depth, with the image's
  width, height and data size. The image data that follows is an ordinary baseline
  JFIF JPEG (SOF0, 4:2:2 chroma) at the size of the frame.

  After it, every JPEG picture draws text with the long and relative text opcodes
  (`00 28` to `00 2B`): the message "QuickTime and a Photo - JPEG decompressor are
  needed to see this picture", for readers that cannot show the image. A reader that
  shows the image ignores the text.
- **Direct-colour pixel map (19 resources, 6 of them full frame).** The image is drawn
  by `DirectBitsRect` (`00 9A`), some after a Photoshop comment (`00 A1`). *Observed:*
  32-bit pixels with three 8-bit components (one picture has four, the first being
  alpha), pack type 4: each row is a byte count (2 bytes when the row is longer than
  250 bytes, otherwise 1) followed by PackBits-compressed data that expands to one
  plane per component (alpha, red, green, blue), each a row wide. Source and
  destination rectangles equal the pixel map's bounds.
- **Indexed pixel map (1 resource).** One Selenitic image, 1936×171 and not a card
  image, is drawn by `PackBitsRect` (`00 98`) with a colour table. Not yet decoded.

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

- Card images are **544×333**; 21 JPEG images are 544×332, and one Myst Island card
  image is 545×334. Odd heights matter for 4:2:0 conversion and for frame geometry.
- Cursors are `WDIB`s of 16×16 or smaller; see [hotspots.md](hotspots.md).
- Overlays (smaller `PICT`s) are drawn over a card image at a position that comes from
  the card or a script, not from the image (*guess*).

Card images are not all JPEG `PICT`s. Of the 1,541 images that cards name directly
(the image of image mode 0 and the images of a mode 1 block, see
[cards.md](cards.md)), 1,524 are `PICT` pictures (JPEGs and full-frame pixel maps), 3
are the compressed BMP `PICT`s, 13 are compressed BMP `WDIB`s and 1 is the JPEG
`WDIB`. All are 544×333 or 544×332 except the 545×334 one above.

## Not yet known

- How overlays are positioned, and which overlays a card uses.
- The indexed pixel map's packing and colour table.
