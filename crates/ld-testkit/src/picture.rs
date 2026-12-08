//! Writers for synthetic image resources, in the encodings described in
//! `docs/formats/images.md`:
//!
//! - [`jpeg_pict`]: a Mac PICT version 2 file holding a QuickTime JPEG, laid out like
//!   the card images on the known disc;
//! - [`direct_pict`]: a PICT holding a PackBits-compressed direct-colour pixel map;
//! - [`lz_bmp`]: a length-prefixed, LZ-compressed Windows BMP file, built with
//!   [`bmp24`] or [`bmp8`] and compressed with [`lz_compress`];
//! - [`LzWriter`]: hand-written LZ streams, for edge cases a compressor would not make.
//!
//! Pixels are given as `width × height` RGB triples, row by row from the top.

use image::ImageEncoder;
use image::codecs::jpeg::JpegEncoder;

/// Size of the LZ history ring.
const RING_LEN: usize = 1024;

/// Shortest and longest LZ copies.
const MIN_MATCH: usize = 3;
const MAX_MATCH: usize = 66;

/// Where the first output byte goes in the LZ ring.
const RING_START: usize = RING_LEN - MAX_MATCH;

/// Builds an LZ stream item by item. Flag bytes are filled in as items are added.
#[derive(Clone, Debug, Default)]
pub struct LzWriter {
    out: Vec<u8>,
    flag_at: usize,
    items: u8,
}

impl LzWriter {
    /// An empty stream.
    pub fn new() -> Self {
        Self::default()
    }

    fn item(&mut self, literal: bool) {
        if self.items.is_multiple_of(8) {
            self.flag_at = self.out.len();
            self.out.push(0);
        }
        if literal {
            self.out[self.flag_at] |= 1 << (self.items % 8);
        }
        self.items = (self.items + 1) % 8;
    }

    /// Adds a literal byte.
    pub fn literal(&mut self, byte: u8) -> &mut Self {
        self.item(true);
        self.out.push(byte);
        self
    }

    /// Adds a copy of `len` (3 to 66) bytes from ring position `position` (below
    /// 1,024).
    pub fn reference(&mut self, position: usize, len: usize) -> &mut Self {
        assert!((MIN_MATCH..=MAX_MATCH).contains(&len), "length {len}");
        assert!(position < RING_LEN, "position {position}");
        self.item(false);
        let word = (((len - MIN_MATCH) << 10) | position) as u16;
        self.out.extend_from_slice(&word.to_be_bytes());
        self
    }

    /// The stream so far.
    pub fn finish(&self) -> Vec<u8> {
        self.out.clone()
    }
}

/// Compresses `data` greedily: at each position, the longest copy from the history
/// ring (including copies that overlap the bytes they write, and copies of the ring's
/// initial zeros), or a literal when no copy of at least 3 bytes exists. Ties go to the
/// lowest ring position, so the output is always the same.
pub fn lz_compress(data: &[u8]) -> Vec<u8> {
    let mut writer = LzWriter::new();
    let mut ring = [0u8; RING_LEN];
    let mut write = RING_START;
    let mut at = 0;
    while at < data.len() {
        let wanted = &data[at..data.len().min(at + MAX_MATCH)];
        let mut best = (0, 0);
        for start in 0..RING_LEN {
            // A copy reads ring[start + k] after writing k bytes at `write`, so once it
            // reaches what it wrote it reads the bytes it is copying.
            let behind = (write + RING_LEN - start) % RING_LEN;
            let len = wanted
                .iter()
                .enumerate()
                .take_while(|&(k, &byte)| {
                    let source = if behind > 0 && k >= behind {
                        data[at + k - behind]
                    } else {
                        ring[(start + k) % RING_LEN]
                    };
                    source == byte
                })
                .count();
            if len > best.1 {
                best = (start, len);
            }
        }
        let (start, len) = best;
        let len = if len >= MIN_MATCH {
            writer.reference(start, len);
            len
        } else {
            writer.literal(data[at]);
            1
        };
        for &byte in &data[at..at + len] {
            ring[write] = byte;
            write = (write + 1) % RING_LEN;
        }
        at += len;
    }
    writer.finish()
}

/// A resource holding `bmp` LZ-compressed: its length as 4 little-endian bytes, then
/// the compressed data.
pub fn lz_bmp(bmp: &[u8]) -> Vec<u8> {
    let mut out = (bmp.len() as u32).to_le_bytes().to_vec();
    out.extend(lz_compress(bmp));
    out
}

/// A bottom-up, uncompressed Windows BMP file with the given bits per pixel, palette
/// (BGR0 quads) and pixel bytes per row (unpadded).
fn bmp(width: u32, height: u32, bits: u16, palette: &[[u8; 4]], rows: &[Vec<u8>]) -> Vec<u8> {
    let row_len = (usize::from(bits) * width as usize).div_ceil(32) * 4;
    let pixel_offset = 14 + 40 + 4 * palette.len();
    let file_len = pixel_offset + row_len * rows.len();
    let mut out = Vec::with_capacity(file_len);
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&(file_len as u32).to_le_bytes());
    out.extend_from_slice(&[0; 4]);
    out.extend_from_slice(&(pixel_offset as u32).to_le_bytes());
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&width.to_le_bytes());
    out.extend_from_slice(&height.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&bits.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes()); // BI_RGB
    out.extend_from_slice(&((row_len * rows.len()) as u32).to_le_bytes());
    out.extend_from_slice(&2835u32.to_le_bytes());
    out.extend_from_slice(&2835u32.to_le_bytes());
    out.extend_from_slice(&(palette.len() as u32).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    for quad in palette {
        out.extend_from_slice(quad);
    }
    for row in rows.iter().rev() {
        out.extend_from_slice(row);
        out.resize(out.len() + row_len - row.len(), 0);
    }
    out
}

/// A 24-bit BMP file of the RGB pixels.
pub fn bmp24(width: u32, height: u32, rgb: &[u8]) -> Vec<u8> {
    assert_eq!(rgb.len(), 3 * width as usize * height as usize);
    let rows: Vec<Vec<u8>> = rgb
        .chunks_exact(3 * width as usize)
        .map(|row| {
            row.as_chunks::<3>()
                .0
                .iter()
                .flat_map(|p| [p[2], p[1], p[0]])
                .collect()
        })
        .collect();
    bmp(width, height, 24, &[], &rows)
}

/// An 8-bit BMP file of palette indices into `palette` (RGB).
pub fn bmp8(width: u32, height: u32, palette: &[[u8; 3]], indices: &[u8]) -> Vec<u8> {
    assert_eq!(indices.len(), width as usize * height as usize);
    assert!(palette.len() <= 256);
    let quads: Vec<[u8; 4]> = palette.iter().map(|&[r, g, b]| [b, g, r, 0]).collect();
    let rows: Vec<Vec<u8>> = indices
        .chunks_exact(width as usize)
        .map(<[u8]>::to_vec)
        .collect();
    bmp(width, height, 8, &quads, &rows)
}

fn be16(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_be_bytes());
}

fn be32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_be_bytes());
}

fn rect(out: &mut Vec<u8>, width: u32, height: u32) {
    for v in [0, 0, height as u16, width as u16] {
        be16(out, v);
    }
}

/// A PICT file: 512 zero bytes, the picture size and frame, the version 2 header and
/// clip region, `body` (opcodes), then the end-of-picture opcode.
fn pict(width: u32, height: u32, body: &[u8]) -> Vec<u8> {
    let mut picture = Vec::new();
    be16(&mut picture, 0); // size, fixed below
    rect(&mut picture, width, height);
    picture.extend_from_slice(&[0x00, 0x11, 0x02, 0xFF]);
    // Extended header: version −2, reserved, 72 dpi, source rectangle, reserved.
    be16(&mut picture, 0x0C00);
    be16(&mut picture, 0xFFFE);
    be16(&mut picture, 0);
    be32(&mut picture, 72 << 16);
    be32(&mut picture, 72 << 16);
    rect(&mut picture, width, height);
    be32(&mut picture, 0);
    be16(&mut picture, 0x001E); // default highlight
    be16(&mut picture, 0x0001); // clip region: the frame
    be16(&mut picture, 10);
    rect(&mut picture, width, height);
    picture.extend_from_slice(body);
    if picture.len() % 2 == 1 {
        picture.push(0);
    }
    be16(&mut picture, 0x00FF);
    let size = picture.len() as u16;
    picture[..2].copy_from_slice(&size.to_be_bytes());

    let mut out = vec![0; 512];
    out.extend(picture);
    out
}

/// A baseline JPEG of the RGB pixels at the given quality (1 to 100).
pub fn jpeg(width: u32, height: u32, rgb: &[u8], quality: u8) -> Vec<u8> {
    let mut out = Vec::new();
    JpegEncoder::new_with_quality(&mut out, quality)
        .write_image(rgb, width, height, image::ExtendedColorType::Rgb8)
        .expect("JPEG encoding failed");
    out
}

/// A PICT holding the RGB pixels as a QuickTime JPEG at the given quality, followed by
/// the text QuickTime writes for readers that cannot show the image.
pub fn jpeg_pict(width: u32, height: u32, rgb: &[u8], quality: u8) -> Vec<u8> {
    let jpeg = jpeg(width, height, rgb, quality);

    // Image description.
    let mut description = Vec::new();
    be32(&mut description, 86);
    description.extend_from_slice(b"jpeg");
    description.extend_from_slice(&[0; 6]);
    be16(&mut description, 0); // data reference index
    be16(&mut description, 1); // version
    be16(&mut description, 1); // revision
    description.extend_from_slice(b"appl");
    be32(&mut description, 0);
    be32(&mut description, 0x200);
    be16(&mut description, width as u16);
    be16(&mut description, height as u16);
    be32(&mut description, 72 << 16);
    be32(&mut description, 72 << 16);
    be32(&mut description, jpeg.len() as u32);
    be16(&mut description, 1); // frame count
    let mut name = [0u8; 32];
    name[0] = 12;
    name[1..13].copy_from_slice(b"Photo - JPEG");
    description.extend_from_slice(&name);
    be16(&mut description, 24); // depth
    be16(&mut description, 0xFFFF); // no colour table
    assert_eq!(description.len(), 86);

    let mut data = Vec::new();
    be16(&mut data, 0); // version
    for m in [1 << 16, 0, 0, 0, 1 << 16, 0, 0, 0, 1 << 30] {
        be32(&mut data, m);
    }
    be32(&mut data, 0); // matte size
    data.extend_from_slice(&[0; 8]); // matte rectangle
    be16(&mut data, 0x40); // transfer mode
    rect(&mut data, width, height);
    be32(&mut data, 0); // accuracy
    be32(&mut data, 0); // mask size
    data.extend(description);
    data.extend(jpeg);

    let mut body = Vec::new();
    be16(&mut body, 0x8200);
    be32(&mut body, data.len() as u32);
    body.extend(data);
    if body.len() % 2 == 1 {
        body.push(0);
    }
    // Text for readers without QuickTime: font, size, then two lines.
    body.extend_from_slice(&[0x00, 0x03, 0x00, 0x03, 0x00, 0x0D, 0x00, 0x0C]);
    let line = b"QuickTime is needed";
    be16(&mut body, 0x0028);
    be16(&mut body, 20);
    be16(&mut body, 10);
    body.push(line.len() as u8);
    body.extend_from_slice(line);
    if body.len() % 2 == 1 {
        body.push(0);
    }
    let line = b"to see this picture.";
    be16(&mut body, 0x002A);
    body.push(12);
    body.push(line.len() as u8);
    body.extend_from_slice(line);
    pict(width, height, &body)
}

/// Apple's PackBits: runs of 3 to 128 equal bytes as repeats, the rest as literals of
/// up to 128 bytes.
fn pack_bits(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut literal: Vec<u8> = Vec::new();
    let flush = |out: &mut Vec<u8>, literal: &mut Vec<u8>| {
        for chunk in literal.chunks(128) {
            out.push((chunk.len() - 1) as u8);
            out.extend_from_slice(chunk);
        }
        literal.clear();
    };
    let mut at = 0;
    while at < data.len() {
        let run = data[at..]
            .iter()
            .take(128)
            .take_while(|&&b| b == data[at])
            .count();
        if run >= 3 {
            flush(&mut out, &mut literal);
            out.push((257 - run) as u8);
            out.push(data[at]);
            at += run;
        } else {
            literal.push(data[at]);
            at += 1;
        }
    }
    flush(&mut out, &mut literal);
    out
}

/// A PICT holding the RGB pixels as a direct-colour pixel map: 32-bit pixels, three
/// 8-bit components, packed by component plane with PackBits (pack type 4).
///
/// `width` must be at least 2: narrower pixel maps are stored unpacked.
pub fn direct_pict(width: u32, height: u32, rgb: &[u8]) -> Vec<u8> {
    assert!(width >= 2, "width {width}");
    assert_eq!(rgb.len(), 3 * width as usize * height as usize);
    let row_bytes = 4 * width as usize;
    let mut body = Vec::new();
    be16(&mut body, 0x009A);
    be32(&mut body, 0xFF); // base address
    be16(&mut body, 0x8000 | row_bytes as u16);
    rect(&mut body, width, height);
    be16(&mut body, 0); // pixel map version
    be16(&mut body, 4); // pack type
    be32(&mut body, 0); // pack size
    be32(&mut body, 72 << 16);
    be32(&mut body, 72 << 16);
    be16(&mut body, 16); // pixel type: direct
    be16(&mut body, 32); // pixel size
    be16(&mut body, 3); // component count
    be16(&mut body, 8); // component size
    body.extend_from_slice(&[0; 12]); // plane bytes, colour table, reserved
    rect(&mut body, width, height);
    rect(&mut body, width, height);
    be16(&mut body, 0x40); // transfer mode
    for row in rgb.chunks_exact(3 * width as usize) {
        let planes: Vec<u8> = (0..3)
            .flat_map(|c| row.as_chunks::<3>().0.iter().map(move |p| p[c]))
            .collect();
        let packed = pack_bits(&planes);
        if row_bytes > 250 {
            be16(&mut body, packed.len() as u16);
        } else {
            body.push(packed.len() as u8);
        }
        body.extend(packed);
    }
    pict(width, height, &body)
}
