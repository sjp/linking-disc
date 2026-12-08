//! Mac PICT version 2 pictures as stored in `PICT` resources (`docs/formats/images.md ›
//! Mac PICT version 2`).
//!
//! The picture's opcodes are walked from the start, skipping the ones that do not draw,
//! and every image it draws (a QuickTime-compressed JPEG or a direct-colour pixel map)
//! is copied into a canvas the size of the picture frame. Opcode sizes follow Apple's
//! published PICT version 2 opcode table; anything that would need real QuickDraw
//! rendering (shapes, regions, scaling) is reported as unsupported.
//!
//! Text after a QuickTime image is skipped: pictures saved by QuickTime follow the
//! image with a message for readers without QuickTime ("QuickTime and a … decompressor
//! are needed to see this picture"), which a QuickTime-aware reader does not show.

use image::RgbImage;
use zune_jpeg::JpegDecoder;
use zune_jpeg::zune_core::bytestream::ZCursor;
use zune_jpeg::zune_core::colorspace::ColorSpace;
use zune_jpeg::zune_core::options::DecoderOptions;

use crate::picture::{ImageError, malformed, unsupported};

const FORMAT: &str = "PICT";

/// Bytes before the picture in a PICT file.
pub(crate) const FILE_HEADER_LEN: usize = 512;

/// The version opcode and version 2 marker that follow the size and frame.
pub(crate) const VERSION_2: [u8; 4] = [0x00, 0x11, 0x02, 0xFF];

/// A big-endian reader over the picture bytes.
struct Reader<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, len: usize, what: &str) -> Result<&'a [u8], ImageError> {
        let bytes = self
            .at
            .checked_add(len)
            .and_then(|end| self.data.get(self.at..end))
            .ok_or_else(|| {
                malformed(
                    FORMAT,
                    format!(
                        "{what} needs {len} bytes at offset {}, but the picture is {} bytes",
                        self.at,
                        self.data.len()
                    ),
                )
            })?;
        self.at += len;
        Ok(bytes)
    }

    fn u8(&mut self, what: &str) -> Result<u8, ImageError> {
        Ok(self.take(1, what)?[0])
    }

    fn u16(&mut self, what: &str) -> Result<u16, ImageError> {
        let b = self.take(2, what)?;
        Ok(u16::from_be_bytes([b[0], b[1]]))
    }

    fn u32(&mut self, what: &str) -> Result<u32, ImageError> {
        let b = self.take(4, what)?;
        Ok(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn rect(&mut self, what: &str) -> Result<Rect, ImageError> {
        let b = self.take(8, what)?;
        let v = |i: usize| i16::from_be_bytes([b[i], b[i + 1]]);
        Ok(Rect {
            top: v(0),
            left: v(2),
            bottom: v(4),
            right: v(6),
        })
    }

    fn skip(&mut self, len: usize, what: &str) -> Result<(), ImageError> {
        self.take(len, what).map(|_| ())
    }

    /// Opcodes start on even offsets.
    fn align(&mut self) {
        self.at += self.at % 2;
    }
}

/// A QuickDraw rectangle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Rect {
    top: i16,
    left: i16,
    bottom: i16,
    right: i16,
}

impl Rect {
    fn width(&self) -> i32 {
        i32::from(self.right) - i32::from(self.left)
    }

    fn height(&self) -> i32 {
        i32::from(self.bottom) - i32::from(self.top)
    }
}

/// The picture frame and a canvas of its size that images are drawn into.
struct Canvas {
    frame: Rect,
    image: RgbImage,
    drawn: usize,
    /// Whether a QuickTime image has been drawn.
    quicktime: bool,
}

impl Canvas {
    /// A white canvas, QuickDraw's default background, of the frame's size.
    fn new(frame: Rect) -> Self {
        Canvas {
            frame,
            image: RgbImage::from_pixel(
                frame.width() as u32,
                frame.height() as u32,
                image::Rgb([0xFF; 3]),
            ),
            drawn: 0,
            quicktime: false,
        }
    }

    /// Copies `image` to the canvas with its top-left corner at `left`, `top` in
    /// picture coordinates, clipped to the frame.
    fn draw(&mut self, image: &RgbImage, left: i32, top: i32) {
        for (x, y, pixel) in image.enumerate_pixels() {
            let cx = left + x as i32 - i32::from(self.frame.left);
            let cy = top + y as i32 - i32::from(self.frame.top);
            if (0..self.frame.width()).contains(&cx) && (0..self.frame.height()).contains(&cy) {
                self.image.put_pixel(cx as u32, cy as u32, *pixel);
            }
        }
        self.drawn += 1;
    }
}

/// Decodes a PICT file: the 512-byte header, then a version 2 picture.
pub(crate) fn decode(data: &[u8]) -> Result<RgbImage, ImageError> {
    let picture = data
        .get(FILE_HEADER_LEN..)
        .ok_or_else(|| malformed(FORMAT, "shorter than the file header"))?;
    let mut r = Reader {
        data: picture,
        at: 0,
    };
    r.skip(2, "picture size")?;
    let frame = r.rect("picture frame")?;
    if frame.width() <= 0 || frame.height() <= 0 {
        return Err(malformed(FORMAT, format!("empty frame {frame:?}")));
    }
    if r.take(4, "version")? != VERSION_2 {
        return Err(unsupported(FORMAT, "not a version 2 picture"));
    }
    let mut canvas = Canvas::new(frame);

    loop {
        r.align();
        if r.at >= picture.len() {
            return Err(malformed(
                FORMAT,
                "the picture ends without an end-of-picture opcode",
            ));
        }
        let opcode = r.u16("opcode")?;
        match opcode {
            0x00FF => break,
            0x0C00 => {
                // An extended (version −2) header gives the picture's native
                // resolution and its frame at that resolution; drawing coordinates are
                // in that frame, while the frame before it is scaled to 72 dpi.
                let version = r.u16("header version")?;
                r.skip(2 + 4 + 4, "header reserved word and resolution")?;
                let native = r.rect("native frame")?;
                r.skip(4, "header reserved")?;
                if version == 0xFFFE && canvas.drawn == 0 {
                    if native.width() <= 0 || native.height() <= 0 {
                        return Err(malformed(FORMAT, format!("empty frame {native:?}")));
                    }
                    canvas = Canvas::new(native);
                }
            }
            // State changes, comments and reserved opcodes, which draw nothing.
            0x0000 | 0x0017..=0x0019 | 0x001C | 0x001E | 0x00B0..=0x00CF | 0x8000..=0x80FF => {}
            0x0004 => r.skip(1, "text face")?,
            0x0003 | 0x0005 | 0x0008 | 0x000D | 0x0015 | 0x0016 | 0x00A0 => {
                r.skip(2, "state")?;
            }
            0x0006 | 0x0007 | 0x000B | 0x000C | 0x000E | 0x000F => r.skip(4, "state")?,
            0x001A | 0x001B | 0x001D | 0x001F => r.skip(6, "colour")?,
            0x0002 | 0x0009 | 0x000A | 0x0010 => r.skip(8, "state")?,
            0x0024..=0x0027
            | 0x002C..=0x002F
            | 0x0092..=0x0097
            | 0x009C..=0x009F
            | 0x00A2..=0x00AF => {
                let len = r.u16("reserved opcode size")?;
                r.skip(usize::from(len), "reserved opcode")?;
            }
            0x0001 => {
                // The clip region; its first word is its size, including that word.
                let size = r.u16("clip region size")?;
                r.skip(usize::from(size).saturating_sub(2), "clip region")?;
            }
            0x00A1 => {
                r.skip(2, "comment kind")?;
                let size = r.u16("comment size")?;
                r.skip(usize::from(size), "comment")?;
            }
            0x009A => direct_bits_rect(&mut r, &mut canvas)?,
            0x0028..=0x002B if canvas.quicktime => {
                let position = [4, 1, 1, 2][usize::from(opcode - 0x0028)];
                r.skip(position, "text position")?;
                let len = r.u8("text length")?;
                r.skip(usize::from(len), "text")?;
            }
            0x8200 => {
                let len = r.u32("QuickTime data size")? as usize;
                let body = r.take(len, "QuickTime data")?;
                quicktime(body, &mut canvas)?;
            }
            0x00D0..=0x00FE | 0x8100..=0xFFFF => {
                let len = r.u32("reserved opcode size")? as usize;
                r.skip(len, "reserved opcode")?;
            }
            0x0100..=0x7FFF => r.skip(usize::from(opcode >> 8) * 2, "reserved opcode")?,
            _ => {
                return Err(unsupported(
                    FORMAT,
                    format!("opcode {opcode:#06x} at offset {}", r.at - 2),
                ));
            }
        }
    }

    if canvas.drawn == 0 {
        return Err(unsupported(FORMAT, "the picture draws no image"));
    }
    Ok(canvas.image)
}

/// `DirectBitsRect`: a direct-colour pixel map, copied from its source rectangle to its
/// destination rectangle.
fn direct_bits_rect(r: &mut Reader<'_>, canvas: &mut Canvas) -> Result<(), ImageError> {
    r.skip(4, "base address")?;
    let row_bytes = usize::from(r.u16("row bytes")? & 0x3FFF);
    let bounds = r.rect("pixel map bounds")?;
    r.skip(2, "pixel map version")?;
    let pack_type = r.u16("pack type")?;
    r.skip(4 + 4 + 4 + 2, "pack size, resolution, pixel type")?;
    let pixel_size = r.u16("pixel size")?;
    let components = r.u16("component count")?;
    let component_size = r.u16("component size")?;
    r.skip(4 + 4 + 4, "plane bytes, colour table, reserved")?;
    let src = r.rect("source rectangle")?;
    let dst = r.rect("destination rectangle")?;
    r.skip(2, "transfer mode")?;

    let width = bounds.width();
    let height = bounds.height();
    if width <= 0 || height <= 0 {
        return Err(malformed(FORMAT, format!("empty pixel map {bounds:?}")));
    }
    if src.width() != dst.width() || src.height() != dst.height() {
        return Err(unsupported(FORMAT, "a scaled pixel map"));
    }
    let (width, height) = (width as usize, height as usize);

    // Bytes of one unpacked row, and how to read a pixel from it.
    let unpacked_len = match (pack_type, pixel_size, components, component_size) {
        // Component planes: alpha (if four components), red, green, blue.
        (4, 32, 3 | 4, 8) => usize::from(components) * width,
        // Red, green, blue per pixel.
        (2, 32, 3, 8) => 3 * width,
        // Unused or alpha byte, red, green, blue per pixel.
        (0 | 1, 32, 3 | 4, 8) => 4 * width,
        _ => {
            return Err(unsupported(
                FORMAT,
                format!(
                    "pixel map with pack type {pack_type}, {pixel_size}-bit pixels, \
                     {components}×{component_size}-bit components"
                ),
            ));
        }
    };
    let packed = pack_type == 4 && row_bytes >= 8;
    if !packed && row_bytes < unpacked_len {
        return Err(malformed(FORMAT, "pixel map rows shorter than the pixels"));
    }

    let mut pixels = RgbImage::new(width as u32, height as u32);
    let mut row = Vec::with_capacity(row_bytes.max(unpacked_len));
    for y in 0..height {
        row.clear();
        if packed {
            let count = if row_bytes > 250 {
                usize::from(r.u16("packed row size")?)
            } else {
                usize::from(r.u8("packed row size")?)
            };
            unpack_bits(r.take(count, "packed row")?, &mut row)?;
            if row.len() < unpacked_len {
                return Err(malformed(FORMAT, format!("packed row {y} is too short")));
            }
        } else {
            row.extend_from_slice(r.take(row_bytes, "pixel row")?);
        }
        for x in 0..width {
            let rgb = match pack_type {
                4 => {
                    let plane = |c: usize| row[(c + usize::from(components) - 3) * width + x];
                    [plane(0), plane(1), plane(2)]
                }
                2 => [row[3 * x], row[3 * x + 1], row[3 * x + 2]],
                _ => [row[4 * x + 1], row[4 * x + 2], row[4 * x + 3]],
            };
            pixels.put_pixel(x as u32, y as u32, image::Rgb(rgb));
        }
    }

    // Only the source rectangle of the pixel map is drawn.
    let crop_left = i32::from(src.left) - i32::from(bounds.left);
    let crop_top = i32::from(src.top) - i32::from(bounds.top);
    if crop_left < 0
        || crop_top < 0
        || crop_left + src.width() > width as i32
        || crop_top + src.height() > height as i32
    {
        return Err(unsupported(
            FORMAT,
            "a source rectangle outside the pixel map",
        ));
    }
    let cropped = image::imageops::crop_imm(
        &pixels,
        crop_left as u32,
        crop_top as u32,
        src.width() as u32,
        src.height() as u32,
    )
    .to_image();
    canvas.draw(&cropped, i32::from(dst.left), i32::from(dst.top));
    Ok(())
}

/// Apple's PackBits run-length encoding.
fn unpack_bits(mut packed: &[u8], out: &mut Vec<u8>) -> Result<(), ImageError> {
    while let Some((&flag, rest)) = packed.split_first() {
        packed = rest;
        match flag {
            0..=127 => {
                let len = usize::from(flag) + 1;
                let literal = packed
                    .get(..len)
                    .ok_or_else(|| malformed(FORMAT, "PackBits literal runs past the row"))?;
                out.extend_from_slice(literal);
                packed = &packed[len..];
            }
            128 => {}
            _ => {
                let (&byte, rest) = packed
                    .split_first()
                    .ok_or_else(|| malformed(FORMAT, "PackBits run without its byte"))?;
                packed = rest;
                out.extend(std::iter::repeat_n(byte, 257 - usize::from(flag)));
            }
        }
    }
    Ok(())
}

/// Size of the fixed part of the `CompressedQuickTime` opcode data, before the matte,
/// mask and image description.
const QUICKTIME_HEADER_LEN: usize = 68;

/// The data of a `CompressedQuickTime` opcode: a transformation, an optional matte and
/// mask, an image description, then the compressed image.
fn quicktime(body: &[u8], canvas: &mut Canvas) -> Result<(), ImageError> {
    let mut r = Reader { data: body, at: 0 };
    r.skip(2, "QuickTime version")?;
    let mut matrix = [0i32; 9];
    for m in &mut matrix {
        *m = r.u32("matrix")? as i32;
    }
    let matte_size = r.u32("matte size")? as usize;
    r.skip(
        8 + 2 + 8 + 4,
        "matte rectangle, mode, source rectangle, accuracy",
    )?;
    let mask_size = r.u32("mask size")? as usize;
    debug_assert_eq!(r.at, QUICKTIME_HEADER_LEN);
    r.skip(matte_size, "matte")?;
    r.skip(mask_size, "mask")?;

    // The matrix holds 16.16 fixed-point scale and translation, 2.30 for the last
    // column. Only a pure translation is a plain copy.
    const ONE: i32 = 0x1_0000;
    if matrix[0] != ONE
        || matrix[1] != 0
        || matrix[3] != 0
        || matrix[4] != ONE
        || matrix[2] != 0
        || matrix[5] != 0
    {
        return Err(unsupported(
            FORMAT,
            format!("a QuickTime image with the transformation {matrix:?}"),
        ));
    }
    let left = matrix[6] >> 16;
    let top = matrix[7] >> 16;

    let description_start = r.at;
    let description_len = r.u32("image description size")? as usize;
    let codec = r.take(4, "codec")?;
    if codec != b"jpeg" {
        return Err(unsupported(
            FORMAT,
            format!(
                "a QuickTime image with the codec {:?}",
                String::from_utf8_lossy(codec)
            ),
        ));
    }
    r.skip(24, "image description")?;
    let width = r.u16("image width")?;
    let height = r.u16("image height")?;
    r.skip(8, "image resolution")?;
    let data_size = r.u32("image data size")? as usize;
    r.at = description_start;
    r.skip(description_len, "image description")?;
    let data = if data_size == 0 {
        &body[r.at..]
    } else {
        r.take(data_size, "image data")?
    };

    let image = decode_jpeg(data)?;
    if image.dimensions() != (u32::from(width), u32::from(height)) {
        return Err(malformed(
            FORMAT,
            format!(
                "JPEG of {}×{} in an image description of {width}×{height}",
                image.width(),
                image.height()
            ),
        ));
    }
    canvas.draw(&image, left, top);
    canvas.quicktime = true;
    Ok(())
}

/// Decodes a baseline JPEG to RGB. SIMD code paths are turned off, so the pixels do not
/// depend on the CPU the decoder runs on.
fn decode_jpeg(data: &[u8]) -> Result<RgbImage, ImageError> {
    let options = DecoderOptions::default()
        .set_use_unsafe(false)
        .jpeg_set_out_colorspace(ColorSpace::RGB);
    let mut decoder = JpegDecoder::new_with_options(ZCursor::new(data), options);
    let pixels = decoder
        .decode()
        .map_err(|e| ImageError::Jpeg(e.to_string()))?;
    let info = decoder
        .info()
        .ok_or_else(|| ImageError::Jpeg("no image information after decoding".into()))?;
    RgbImage::from_raw(u32::from(info.width), u32::from(info.height), pixels)
        .ok_or_else(|| ImageError::Jpeg("decoded pixels do not match the image size".into()))
}
