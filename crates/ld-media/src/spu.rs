//! Subpicture units: a menu's highlight overlay encoded as the DVD's 2-bit run-length
//! bitmap with its control sequence, without `spumux`.
//!
//! [`Overlay::subpicture`] turns the bitmap of [`Overlay::pixels`] into one subpicture
//! unit (SPU) and the colours that go with it:
//!
//! - the **display area**, the smallest rectangle holding every button
//!   ([`Subpicture::area`]); nothing outside a button is ever drawn, so the rest of
//!   the frame is left out of the bitmap;
//! - the **palette** of the program chain, 16 colours as `0x00YYCrCb`
//!   ([`Subpicture::palette`]), and for each state the palette entry and contrast of
//!   each of the four indices ([`SpuColours`]): the normal state goes into the SPU,
//!   the highlight and select states into the NAV pack's button colour table
//!   ([`SpuColours::pci`]).
//!
//! # Layout of a unit
//!
//! | Bytes | Content |
//! |---|---|
//! | 2 | size of the unit |
//! | 2 | offset of the control sequence |
//! | … | the lines of the top field (even lines of the area), then those of the bottom field |
//! | 4 | the control sequence's delay (0) and the offset of the next one (itself: the last) |
//! | 1 | `0x00` forced start: shown even when subpictures are off |
//! | 3 | `0x03` the normal colours, a nibble per index from 3 down to 0 |
//! | 3 | `0x04` the normal contrasts, likewise |
//! | 7 | `0x05` the display area: first and last column, first and last line, 12 bits each |
//! | 5 | `0x06` the offsets of the top and bottom field |
//! | 1 | `0xff` end of the commands |
//! | 0–1 | `0xff`, so that the unit has an even size |
//!
//! The unit has no stop command, so the highlights stay for as long as the menu is
//! shown. Offsets are from the start of the unit, and a unit holds at most
//! [`MAX_SPU_SIZE`] bytes.
//!
//! # Run lengths
//!
//! Each line is a sequence of runs of one index, each coded in 4 to 16 bits by its
//! length, and padded to a whole byte:
//!
//! | Length | Code |
//! |---|---|
//! | 1–3 | `LLcc` |
//! | 4–15 | `00LL LLcc` |
//! | 16–63 | `0000 LLLL LLcc` |
//! | 64–255 | `0000 00LL LLLL LLcc` |
//! | to the end of the line | `0000 0000 0000 00cc` |
//!
//! A run longer than 255 is split into runs of 255 and the rest. A run of 64 or more
//! that ends the line is coded "to the end of the line" whatever its length; a shorter
//! one gets its length. These are `spumux`'s choices, so that its units and these can
//! be compared byte for byte.
//!
//! # Colours
//!
//! The palette holds the distinct colours of the three overlay palettes
//! ([`IMAGE_PALETTE`], [`HIGHLIGHT_PALETTE`], [`SELECT_PALETTE`], in that order and
//! each by index, transparent ones too) in order of first appearance, converted to
//! BT.601 limited-range Y'CrCb like the stills; unused entries are black. A colour's
//! contrast is its alpha divided by 16 (0 transparent, 15 opaque). `spumux` builds the
//! same palette from the same three images.
//!
//! # Compared with spumux
//!
//! Decoded, the unit of a synthetic menu is the unit `spumux` 0.7.2 makes from the
//! overlay's PNGs and control file, pixel for pixel, with the same palette and colours,
//! except that `spumux` clears the last column and the last line of every button: it
//! keeps only the pixels inside `[x0, x1) × [y0, y1)`, reading the inclusive end
//! coordinates of the control file as exclusive. The NAV pack's highlight rectangle is
//! inclusive, so this unit keeps them and each button's outline is whole. Both choose
//! the same display area, the smallest rectangle holding every button.
//! `ld-media/tests/overlay.rs` checks this on synthetic menus in both standards: with
//! the same pixels cleared, the two units are the same byte for byte.

use thiserror::Error;

use crate::OutputRect;
use crate::overlay::{HIGHLIGHT_PALETTE, IMAGE_PALETTE, Overlay, Rgba, SELECT_PALETTE};
use crate::yuv::ycbcr;

/// The largest subpicture unit a DVD player must accept, in bytes.
pub const MAX_SPU_SIZE: usize = 53_220;

/// The palette entry of colours the overlay leaves unused: black.
pub const PALETTE_BLACK: u32 = 0x0010_8080;

/// The longest run with a length of its own.
const MAX_RUN: usize = 255;

/// The shortest run that ends a line and is coded "to the end of the line".
const MIN_FILL: usize = 64;

/// The display commands of a control sequence.
mod command {
    pub const FORCED_START: u8 = 0x00;
    pub const START: u8 = 0x01;
    pub const STOP: u8 = 0x02;
    pub const COLOURS: u8 = 0x03;
    pub const CONTRASTS: u8 = 0x04;
    pub const AREA: u8 = 0x05;
    pub const FIELDS: u8 = 0x06;
    pub const END: u8 = 0xff;
}

/// The palette entry and contrast of each of the four indices, for one state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct SpuColours {
    /// The palette entry (0–15) of each index, by index.
    pub colour: [u8; 4],
    /// The contrast of each index (0 transparent to 15 opaque), by index.
    pub contrast: [u8; 4],
}

impl SpuColours {
    /// The colours as a SPU's colour command and the NAV pack hold them: a nibble per
    /// index, from index 3 in the top nibble down to index 0.
    pub const fn colour_word(&self) -> u16 {
        nibbles(self.colour)
    }

    /// The contrasts, laid out like [`SpuColours::colour_word`].
    pub const fn contrast_word(&self) -> u16 {
        nibbles(self.contrast)
    }

    /// The entry of the NAV pack's button colour table for this state: the colour
    /// word, then the contrast word.
    pub const fn pci(&self) -> u32 {
        ((self.colour_word() as u32) << 16) | self.contrast_word() as u32
    }

    /// The colours of a colour word and a contrast word.
    pub const fn from_words(colour: u16, contrast: u16) -> Self {
        SpuColours {
            colour: from_nibbles(colour),
            contrast: from_nibbles(contrast),
        }
    }
}

const fn nibbles(v: [u8; 4]) -> u16 {
    ((v[3] as u16 & 15) << 12)
        | ((v[2] as u16 & 15) << 8)
        | ((v[1] as u16 & 15) << 4)
        | (v[0] as u16 & 15)
}

const fn from_nibbles(w: u16) -> [u8; 4] {
    [
        (w & 15) as u8,
        (w >> 4 & 15) as u8,
        (w >> 8 & 15) as u8,
        (w >> 12) as u8,
    ]
}

/// A menu's subpicture: its unit and the colours the program chain and NAV pack give
/// it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Subpicture {
    /// The display area, in the output frame.
    pub area: OutputRect,
    /// The program chain's palette: 16 colours as `0x00YYCrCb`.
    pub palette: [u32; 16],
    /// The colours outside the selected button, which the unit holds.
    pub normal: SpuColours,
    /// The colours of the button under the cursor.
    pub highlight: SpuColours,
    /// The colours of the button just activated.
    pub select: SpuColours,
    /// The subpicture unit.
    pub spu: Vec<u8>,
}

/// Why a subpicture unit cannot be made or read.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum SpuError {
    /// The unit would be larger than a player must accept.
    #[error("the subpicture unit is {0} bytes, more than {MAX_SPU_SIZE}")]
    TooLarge(usize),
    /// The bitmap does not fill the display area, or an index is over 3.
    #[error("the bitmap is not {width}×{height} indices 0 to 3")]
    BadBitmap {
        /// The area's width.
        width: u32,
        /// The area's height.
        height: u32,
    },
    /// The bytes are not a subpicture unit this module can read.
    #[error("malformed subpicture unit: {0}")]
    Malformed(&'static str),
}

/// A subpicture unit, read back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DecodedSpu {
    /// Whether it is shown even when subpictures are off.
    pub forced: bool,
    /// The delay of the stop command, in units of 1024 ticks of 90 kHz, if any.
    pub stop: Option<u16>,
    /// The display area.
    pub area: OutputRect,
    /// The normal colours.
    pub colours: SpuColours,
    /// One index per pixel of the area, row by row from the top left.
    pub pixels: Vec<u8>,
}

impl Overlay {
    /// The overlay as a subpicture unit with its palette and colours. A menu without
    /// buttons gets a transparent 2×2 area in the top left corner.
    pub fn subpicture(&self) -> Result<Subpicture, SpuError> {
        let area = self
            .buttons()
            .iter()
            .map(|b| b.rect)
            .reduce(|a, r| OutputRect {
                left: a.left.min(r.left),
                top: a.top.min(r.top),
                right: a.right.max(r.right),
                bottom: a.bottom.max(r.bottom),
            })
            .unwrap_or(OutputRect {
                left: 0,
                top: 0,
                right: 2,
                bottom: 2,
            });
        let frame_width = to_usize(self.frame().width);
        let pixels = self.pixels();
        let bitmap: Vec<u8> = (area.top..area.bottom)
            .flat_map(|y| {
                let start = to_usize(y) * frame_width;
                pixels[start + to_usize(area.left)..start + to_usize(area.right)]
                    .iter()
                    .map(|ink| ink.index())
            })
            .collect();

        let palette = Palette::of([&IMAGE_PALETTE, &HIGHLIGHT_PALETTE, &SELECT_PALETTE]);
        let normal = palette.colours(&IMAGE_PALETTE);
        let spu = encode_spu(&bitmap, area, normal)?;
        Ok(Subpicture {
            area,
            palette: palette.entries,
            normal,
            highlight: palette.colours(&HIGHLIGHT_PALETTE),
            select: palette.colours(&SELECT_PALETTE),
            spu,
        })
    }
}

/// The program chain's palette as it is filled from the overlay's colours.
struct Palette {
    entries: [u32; 16],
    rgb: Vec<[u8; 3]>,
}

impl Palette {
    /// The distinct colours of `palettes`, in order of first appearance.
    fn of(palettes: [&[Rgba; 4]; 3]) -> Self {
        let mut rgb: Vec<[u8; 3]> = Vec::new();
        for c in palettes.iter().flat_map(|p| p.iter()) {
            let c = [c[0], c[1], c[2]];
            if !rgb.contains(&c) {
                rgb.push(c);
            }
        }
        assert!(
            rgb.len() <= 16,
            "three palettes of four hold at most 12 colours"
        );
        let mut entries = [PALETTE_BLACK; 16];
        for (entry, &c) in entries.iter_mut().zip(&rgb) {
            let [y, cb, cr] = ycbcr(c);
            *entry = u32::from_be_bytes([0, y, cr, cb]);
        }
        Palette { entries, rgb }
    }

    /// The entries and contrasts of `palette`, whose colours are all in this one.
    fn colours(&self, palette: &[Rgba; 4]) -> SpuColours {
        let mut colours = SpuColours::default();
        for (i, c) in palette.iter().enumerate() {
            let entry = self
                .rgb
                .iter()
                .position(|&p| p == [c[0], c[1], c[2]])
                .expect("every colour is in the palette");
            colours.colour[i] = u8::try_from(entry).expect("16 entries");
            colours.contrast[i] = c[3] >> 4;
        }
        colours
    }
}

/// The subpicture unit of `pixels`, one index (0–3) per pixel of `area` row by row,
/// shown forced from the start with the `normal` colours.
pub fn encode_spu(
    pixels: &[u8],
    area: OutputRect,
    normal: SpuColours,
) -> Result<Vec<u8>, SpuError> {
    let (width, height) = (to_usize(area.width()), to_usize(area.height()));
    if area.width() == 0
        || area.height() == 0
        || area.right > 0x1000
        || area.bottom > 0x1000
        || pixels.len() != width * height
        || pixels.iter().any(|&p| p > 3)
    {
        return Err(SpuError::BadBitmap {
            width: area.width(),
            height: area.height(),
        });
    }

    let mut spu = vec![0; 4];
    let mut field_offsets = [0; 2];
    for (field, offset) in field_offsets.iter_mut().enumerate() {
        *offset = spu.len();
        let mut nibbles = Nibbles::new(&mut spu);
        for line in pixels.chunks(width).skip(field).step_by(2) {
            encode_line(&mut nibbles, line);
        }
    }
    let control = spu.len();
    spu.extend_from_slice(&[0, 0]); // delay
    spu.extend_from_slice(&offset_u16(control)?.to_be_bytes()); // the last sequence
    spu.push(command::FORCED_START);
    spu.push(command::COLOURS);
    spu.extend_from_slice(&normal.colour_word().to_be_bytes());
    spu.push(command::CONTRASTS);
    spu.extend_from_slice(&normal.contrast_word().to_be_bytes());
    spu.push(command::AREA);
    spu.extend_from_slice(&twelve_bits(area.left, area.right - 1));
    spu.extend_from_slice(&twelve_bits(area.top, area.bottom - 1));
    spu.push(command::FIELDS);
    for offset in field_offsets {
        spu.extend_from_slice(&offset_u16(offset)?.to_be_bytes());
    }
    spu.push(command::END);
    if spu.len() % 2 == 1 {
        spu.push(0xff);
    }
    if spu.len() > MAX_SPU_SIZE {
        return Err(SpuError::TooLarge(spu.len()));
    }
    let size = offset_u16(spu.len())?;
    spu[..2].copy_from_slice(&size.to_be_bytes());
    spu[2..4].copy_from_slice(&offset_u16(control)?.to_be_bytes());
    Ok(spu)
}

/// Writes the runs of one line, padded to a whole byte.
fn encode_line(out: &mut Nibbles<'_>, line: &[u8]) {
    let mut x = 0;
    while x < line.len() {
        let index = line[x];
        let run = line[x..].iter().take_while(|&&p| p == index).count();
        let c = u16::from(index);
        if x + run == line.len() && run >= MIN_FILL {
            out.code(c, 4);
        } else {
            let mut left = run;
            while left > 0 {
                let n = left.min(MAX_RUN);
                let code = (u16::try_from(n).expect("at most 255") << 2) | c;
                let digits = match n {
                    1..=3 => 1,
                    4..=15 => 2,
                    16..=63 => 3,
                    _ => 4,
                };
                out.code(code, digits);
                left -= n;
            }
        }
        x += run;
    }
    out.align();
}

/// Appends nibbles to a byte buffer.
struct Nibbles<'a> {
    bytes: &'a mut Vec<u8>,
    half: bool,
}

impl<'a> Nibbles<'a> {
    fn new(bytes: &'a mut Vec<u8>) -> Self {
        Nibbles { bytes, half: false }
    }

    /// Appends the low `digits` nibbles of `code`, the most significant first.
    fn code(&mut self, code: u16, digits: u32) {
        for d in (0..digits).rev() {
            let nibble = u8::try_from(code >> (4 * d) & 15).expect("a nibble");
            if self.half {
                *self.bytes.last_mut().expect("a half-written byte") |= nibble;
            } else {
                self.bytes.push(nibble << 4);
            }
            self.half = !self.half;
        }
    }

    /// Ends the line on a whole byte.
    fn align(&mut self) {
        self.half = false;
    }
}

/// Two 12-bit values in three bytes.
fn twelve_bits(a: u32, b: u32) -> [u8; 3] {
    let v = (a << 12) | b;
    let [_, hi, mid, lo] = v.to_be_bytes();
    [hi, mid, lo]
}

/// The two 12-bit values of three bytes.
fn from_twelve_bits(b: [u8; 3]) -> (u32, u32) {
    let v = u32::from_be_bytes([0, b[0], b[1], b[2]]);
    (v >> 12, v & 0xfff)
}

fn offset_u16(v: usize) -> Result<u16, SpuError> {
    u16::try_from(v).map_err(|_| SpuError::TooLarge(v))
}

fn to_usize(v: u32) -> usize {
    usize::try_from(v).expect("frame coordinates fit usize")
}

/// Reads a subpicture unit: its control sequences and its bitmap.
pub fn decode_spu(spu: &[u8]) -> Result<DecodedSpu, SpuError> {
    use SpuError::Malformed;
    let u16_at = |at: usize| -> Result<u16, SpuError> {
        spu.get(at..at + 2)
            .map(|b| u16::from_be_bytes([b[0], b[1]]))
            .ok_or(Malformed("an offset past the end"))
    };
    let size = usize::from(u16_at(0)?);
    if size != spu.len() {
        return Err(Malformed("the size is not the unit's length"));
    }
    let mut forced = false;
    let mut started = false;
    let mut stop = None;
    let mut area = None;
    let mut colours = SpuColours::default();
    let mut fields = None;

    let mut sequence = usize::from(u16_at(2)?);
    for _ in 0..spu.len() {
        let delay = u16_at(sequence)?;
        let next = usize::from(u16_at(sequence + 2)?);
        let mut at = sequence + 4;
        loop {
            let cmd = *spu.get(at).ok_or(Malformed("commands past the end"))?;
            at += 1;
            let args = |n: usize| {
                spu.get(at..at + n)
                    .ok_or(Malformed("arguments past the end"))
            };
            match cmd {
                command::FORCED_START => {
                    forced = true;
                    started = true;
                }
                command::START => started = true,
                command::STOP => stop = Some(delay),
                command::COLOURS => colours.colour = from_nibbles(u16_at(at)?),
                command::CONTRASTS => colours.contrast = from_nibbles(u16_at(at)?),
                command::AREA => {
                    let a = args(6)?;
                    let (x0, x1) = from_twelve_bits([a[0], a[1], a[2]]);
                    let (y0, y1) = from_twelve_bits([a[3], a[4], a[5]]);
                    if x1 < x0 || y1 < y0 {
                        return Err(Malformed("an empty display area"));
                    }
                    area = Some(OutputRect {
                        left: x0,
                        top: y0,
                        right: x1 + 1,
                        bottom: y1 + 1,
                    });
                }
                command::FIELDS => {
                    fields = Some([usize::from(u16_at(at)?), usize::from(u16_at(at + 2)?)]);
                }
                command::END => break,
                _ => return Err(Malformed("an unknown command")),
            }
            at += match cmd {
                command::COLOURS | command::CONTRASTS => 2,
                command::AREA => 6,
                command::FIELDS => 4,
                _ => 0,
            };
        }
        if next == sequence {
            break;
        }
        if next < sequence {
            return Err(Malformed("control sequences out of order"));
        }
        sequence = next;
    }
    if !started {
        return Err(Malformed("no start command"));
    }
    let area = area.ok_or(Malformed("no display area"))?;
    let fields = fields.ok_or(Malformed("no field offsets"))?;

    let (width, height) = (to_usize(area.width()), to_usize(area.height()));
    let mut pixels = vec![0; width * height];
    for (field, start) in fields.into_iter().enumerate() {
        let mut reader = NibbleReader { spu, at: 2 * start };
        for y in (field..height).step_by(2) {
            let line = &mut pixels[y * width..(y + 1) * width];
            decode_line(&mut reader, line)?;
        }
    }
    Ok(DecodedSpu {
        forced,
        stop,
        area,
        colours,
        pixels,
    })
}

/// Reads one line of runs into `line`, and the padding to a whole byte.
fn decode_line(reader: &mut NibbleReader<'_>, line: &mut [u8]) -> Result<(), SpuError> {
    let mut x = 0;
    while x < line.len() {
        let mut code = u16::from(reader.next()?);
        for threshold in [0x4, 0x10, 0x40] {
            if code >= threshold {
                break;
            }
            code = code << 4 | u16::from(reader.next()?);
        }
        let index = u8::try_from(code & 3).expect("two bits");
        let run = match usize::from(code >> 2) {
            0 => line.len() - x,
            n => n,
        };
        let end = x + run;
        line.get_mut(x..end)
            .ok_or(SpuError::Malformed("a run past the end of the line"))?
            .fill(index);
        x = end;
    }
    reader.align();
    Ok(())
}

/// Reads nibbles from a unit.
struct NibbleReader<'a> {
    spu: &'a [u8],
    /// The position, in nibbles.
    at: usize,
}

impl NibbleReader<'_> {
    fn next(&mut self) -> Result<u8, SpuError> {
        let byte = *self
            .spu
            .get(self.at / 2)
            .ok_or(SpuError::Malformed("a line past the end"))?;
        let nibble = if self.at.is_multiple_of(2) {
            byte >> 4
        } else {
            byte & 15
        };
        self.at += 1;
        Ok(nibble)
    }

    fn align(&mut self) {
        self.at += self.at % 2;
    }
}

#[cfg(test)]
mod tests {
    use ld_ir::{ButtonHint, VideoStandard};

    use super::*;
    use crate::OverlayButton;

    const fn rect(left: u32, top: u32, right: u32, bottom: u32) -> OutputRect {
        OutputRect {
            left,
            top,
            right,
            bottom,
        }
    }

    fn overlay(standard: VideoStandard, rects: &[(OutputRect, ButtonHint)]) -> Overlay {
        let buttons = (1..)
            .zip(rects)
            .map(|(number, &(rect, hint))| OverlayButton {
                number,
                rect,
                hint,
                up: number,
                down: number,
                left: number,
                right: number,
            })
            .collect();
        Overlay::new(standard, buttons).unwrap()
    }

    /// The field bytes of a one-line unit of `line`: the bytes between the header and
    /// the control sequence.
    fn line_bytes(line: &[u8]) -> Vec<u8> {
        let width = u32::try_from(line.len()).unwrap();
        let spu = encode_spu(line, rect(0, 0, width, 1), SpuColours::default()).unwrap();
        let control = usize::from(u16::from_be_bytes([spu[2], spu[3]]));
        spu[4..control].to_vec()
    }

    #[test]
    fn runs_take_the_shortest_code_for_their_length() {
        // 1–3: one nibble; 4–15: two; 16–63: three; 64–255: four.
        assert_eq!(line_bytes(&[1]), [0x50]);
        assert_eq!(line_bytes(&[2, 2, 2]), [0xe0]);
        assert_eq!(line_bytes(&[3, 3, 3, 3, 1]), [0x13, 0x50]);
        assert_eq!(line_bytes(&[1; 15]), [0x3d]);
        let mut line = vec![2; 16];
        line.push(0);
        assert_eq!(line_bytes(&line), [0x04, 0x24]);
        let mut line = vec![1; 63];
        line.push(0);
        assert_eq!(line_bytes(&line), [0x0f, 0xd4]);
        let mut line = vec![3; 255];
        line.push(0);
        assert_eq!(line_bytes(&line), [0x03, 0xff, 0x40]);
    }

    #[test]
    fn long_runs_split_at_255_and_a_long_last_run_fills_the_line() {
        // 300 then one other pixel: 255 + 45.
        let mut line = vec![1; 300];
        line.push(0);
        assert_eq!(line_bytes(&line), [0x03, 0xfd, 0x0b, 0x54]);
        // A last run of 64 or more, of any length, is "to the end of the line".
        assert_eq!(line_bytes(&[2; 64]), [0x00, 0x02]);
        assert_eq!(line_bytes(&[0; 720]), [0x00, 0x00]);
        let mut line = vec![1];
        line.extend([0; 400]);
        assert_eq!(line_bytes(&line), [0x50, 0x00, 0x00]);
        // A shorter last run has its length.
        let mut line = vec![1; 2];
        line.extend([3; 63]);
        assert_eq!(line_bytes(&line), [0x90, 0xff]);
    }

    #[test]
    fn the_control_sequence_starts_forced_with_the_area_and_both_fields() {
        // Two lines: the top field is the first, the bottom field the second. The unit
        // has an even size without padding.
        let normal = SpuColours {
            colour: [1, 2, 3, 4],
            contrast: [0, 5, 10, 15],
        };
        let spu = encode_spu(&[1, 1, 2, 2], rect(100, 50, 102, 52), normal).unwrap();
        assert_eq!(
            spu,
            [
                0x00, 0x1e, // size
                0x00, 0x06, // control sequence
                0x90, // top field: two of index 1
                0xa0, // bottom field: two of index 2
                0x00, 0x00, 0x00, 0x06, // delay 0, the last sequence
                0x00, // forced start
                0x03, 0x43, 0x21, // colours, index 3 first
                0x04, 0xfa, 0x50, // contrasts
                0x05, 0x06, 0x40, 0x65, 0x03, 0x20, 0x33, // x 100–101, y 50–51
                0x06, 0x00, 0x04, 0x00, 0x05, // the fields
                0xff, // end
            ]
        );
        let decoded = decode_spu(&spu).unwrap();
        assert!(decoded.forced);
        assert_eq!(decoded.stop, None);
        assert_eq!(decoded.area, rect(100, 50, 102, 52));
        assert_eq!(decoded.colours, normal);
        assert_eq!(decoded.pixels, [1, 1, 2, 2]);
        assert_eq!(normal.pci(), 0x4321_fa50);
        assert_eq!(SpuColours::from_words(0x4321, 0xfa50), normal);
    }

    #[test]
    fn bad_bitmaps_are_rejected() {
        let normal = SpuColours::default();
        assert!(matches!(
            encode_spu(&[0; 3], rect(0, 0, 2, 2), normal),
            Err(SpuError::BadBitmap { .. })
        ));
        assert!(matches!(
            encode_spu(&[0, 4], rect(0, 0, 2, 1), normal),
            Err(SpuError::BadBitmap { .. })
        ));
        assert!(matches!(
            encode_spu(&[], rect(0, 0, 0, 0), normal),
            Err(SpuError::BadBitmap { .. })
        ));
        // Alternating pixels cost a nibble each: 720 × 576 of them is far too large.
        let noise: Vec<u8> = (0..720 * 576)
            .map(|i| u8::try_from(i % 2).unwrap())
            .collect();
        assert!(matches!(
            encode_spu(&noise, rect(0, 0, 720, 576), normal),
            Err(SpuError::TooLarge(_))
        ));
    }

    #[test]
    fn malformed_units_are_errors_not_panics() {
        let spu = encode_spu(&[1, 1, 2, 2], rect(0, 0, 2, 2), SpuColours::default()).unwrap();
        for len in 0..spu.len() {
            let mut cut = spu[..len].to_vec();
            if len >= 2 {
                cut[..2].copy_from_slice(&u16::try_from(len).unwrap().to_be_bytes());
            }
            assert!(decode_spu(&cut).is_err(), "{len}");
        }
        for at in 0..spu.len() {
            for v in [0x00, 0x07, 0xff] {
                let mut bad = spu.clone();
                bad[at] = v;
                let _ = decode_spu(&bad);
            }
        }
    }

    #[test]
    fn a_menu_round_trips_through_its_unit_for_each_standard() {
        for standard in VideoStandard::ALL {
            let o = overlay(
                standard,
                &[
                    (rect(100, 60, 300, 200), ButtonHint::Forward),
                    (rect(150, 100, 250, 160), ButtonHint::Use),
                    (rect(400, 300, 600, 420), ButtonHint::Right),
                ],
            );
            let sub = o.subpicture().unwrap();
            assert_eq!(sub.area, rect(100, 60, 600, 420), "{standard}");
            assert!(sub.spu.len() <= MAX_SPU_SIZE);
            let decoded = decode_spu(&sub.spu).unwrap();
            assert!(decoded.forced);
            assert_eq!(decoded.area, sub.area);
            assert_eq!(decoded.colours, sub.normal);
            let width = 720;
            let pixels = o.pixels();
            for (i, &p) in decoded.pixels.iter().enumerate() {
                let x = 100 + i % 500;
                let y = 60 + i / 500;
                assert_eq!(p, pixels[y * width + x].index(), "{standard} {x},{y}");
            }
            // Nothing is drawn outside the area.
            for (i, ink) in pixels.iter().enumerate() {
                let (x, y) = (i % width, i / width);
                if !(100..600).contains(&x) || !(60..420).contains(&y) {
                    assert_eq!(*ink, crate::Ink::Clear, "{standard} {x},{y}");
                }
            }
        }
    }

    #[test]
    fn the_palette_and_colours_follow_the_overlay_palettes() {
        let sub = overlay(VideoStandard::Pal, &[(rect(0, 0, 64, 64), ButtonHint::Use)])
            .subpicture()
            .unwrap();
        // Black (the transparent colour), gold and white, as 0x00YYCrCb.
        assert_eq!(sub.palette[..3], [0x0010_8080, 0x00b8_a51f, 0x00eb_8080]);
        assert!(sub.palette[3..].iter().all(|&c| c == PALETTE_BLACK));
        // Clear, line, shadow, glyph.
        assert_eq!(
            sub.normal,
            SpuColours {
                colour: [0; 4],
                contrast: [0; 4]
            }
        );
        assert_eq!(
            sub.highlight,
            SpuColours {
                colour: [0, 1, 0, 2],
                contrast: [0, 15, 15, 15]
            }
        );
        assert_eq!(
            sub.select,
            SpuColours {
                colour: [0, 2, 0, 1],
                contrast: [0, 15, 15, 15]
            }
        );
        assert_eq!(sub.highlight.pci(), 0x2010_fff0);
        assert_eq!(sub.select.pci(), 0x1020_fff0);
    }

    #[test]
    fn a_menu_without_buttons_has_a_small_transparent_unit() {
        let sub = overlay(VideoStandard::Ntsc, &[]).subpicture().unwrap();
        assert_eq!(sub.area, rect(0, 0, 2, 2));
        assert_eq!(decode_spu(&sub.spu).unwrap().pixels, [0; 4]);
    }

    #[test]
    fn a_full_frame_of_buttons_fits_a_unit() {
        // The largest area there is, every pixel inside some button.
        for standard in VideoStandard::ALL {
            let frame = standard.frame_size();
            let mut rects = Vec::new();
            for row in 0..6 {
                for col in 0..6 {
                    let (w, h) = (frame.width / 6, frame.height / 6);
                    rects.push((
                        rect(col * w, row * h, (col + 1) * w, (row + 1) * h),
                        ButtonHint::Use,
                    ));
                }
            }
            let sub = overlay(standard, &rects).subpicture().unwrap();
            assert_eq!(sub.area, rect(0, 0, frame.width, frame.height));
            eprintln!("{standard}: {} bytes", sub.spu.len());
        }
    }
}
