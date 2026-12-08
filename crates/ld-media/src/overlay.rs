//! Button highlight overlays: the subpicture images of a menu and the `spumux` control
//! file that describes its buttons.
//!
//! A DVD menu highlights its buttons with a 2-bit subpicture: one bitmap of palette
//! indices 0 to 3 covering the frame, and per state (normal, highlighted, selected) a
//! colour and contrast for each index. The highlight and select colours apply only
//! inside the rectangle of the current button; everywhere else the normal colours do.
//!
//! [`Overlay`] draws that bitmap for one menu and writes it as three indexed PNGs at
//! output frame size, the form `spumux` takes:
//!
//! - `image`, the normal state: every pixel transparent, so the still shows unchanged;
//! - `highlight`, the button under the cursor;
//! - `select`, the button just activated.
//!
//! All three have the same pixels (indices) and differ only in their palettes, so the
//! indices `spumux` assigns are the same in every state. Nothing is anti-aliased: every
//! pixel is exactly one of the four [`Ink`]s.
//!
//! # Style
//!
//! Each button gets the same outline, drawn inside its rectangle (anything outside it
//! would never be shown), and a glyph at its centre that tells what kind of move it is
//! ([`ButtonHint`]):
//!
//! - **Outline:** three bands, each [`BAND`] pixels wide, from the edge inwards:
//!   [`Ink::Shadow`], [`Ink::Line`], [`Ink::Shadow`]. The dark bands keep the bright one
//!   visible on light and dark stills alike.
//! - **Glyph:** an 8×8 pattern ([`glyph`]) drawn at [`GLYPH_SCALE`] times its size in
//!   [`Ink::Glyph`], with a [`GLYPH_HALO`]-pixel halo in [`Ink::Shadow`]. Forward is an
//!   arrow pointing up, left and right are arrows pointing left and right, use is a
//!   ring, and other buttons have no glyph. A glyph is left out where it does not fit
//!   inside the outline.
//!
//! | Ink | Index | Highlight colour | Select colour |
//! |---|---|---|---|
//! | [`Ink::Clear`] | 0 | transparent | transparent |
//! | [`Ink::Line`] | 1 | gold `#ffcc00` | white `#ffffff` |
//! | [`Ink::Shadow`] | 2 | black `#000000` | black `#000000` |
//! | [`Ink::Glyph`] | 3 | white `#ffffff` | gold `#ffcc00` |
//!
//! Every visible ink is fully opaque. Every band, the glyph scale and the halo are an
//! even number of pixels and button edges are even ([`FrameGeometry::map_rect`]), so
//! both interlaced fields show the same shapes.
//!
//! [`FrameGeometry::map_rect`]: crate::FrameGeometry::map_rect
//!
//! ## Overlapping buttons
//!
//! The bitmap is shared by all buttons, so where buttons overlap, the marks of one
//! button could lie inside the rectangle of another and show when that one is
//! highlighted. To avoid this, buttons are drawn largest first, and each button first
//! clears its whole rectangle. A smaller button lying inside a larger one thus shows
//! exactly its own outline and glyph, while the larger one loses whatever of its marks
//! (typically its glyph) falls inside the smaller one. Where buttons overlap only in
//! part, the button drawn later still wins the shared area. This also covers buttons
//! grown to keep enough of them inside the action-safe area
//! ([`FrameGeometry::button_rect`]), which can come to overlap their neighbours.
//!
//! [`FrameGeometry::button_rect`]: crate::FrameGeometry::button_rect
//!
//! # PNG encoding
//!
//! The images are 2-bit indexed PNGs with a `PLTE` and a `tRNS` chunk and nothing else:
//! no timestamp, text, gamma or physical-size chunks. Compression ([`COMPRESSION`]) and
//! row filter ([`FILTER`]) are fixed, so the bytes depend only on the pixels, the
//! palette and the version of the `png` crate.
//!
//! # spumux control file
//!
//! [`Overlay::spumux_xml`] writes the control file for one menu: the video standard
//! (`format`) and one `spu` element shown from the start and forced on, naming the three
//! images and listing every button with its name (its number), its rectangle and its
//! four neighbours, given explicitly so that `spumux` does not infer its own.
//!
//! All four coordinates of the rectangle are **inclusive**: `x0`, `y0` are its first
//! column and line and `x1`, `y1` its last (an [`OutputRect`]'s `right - 1` and
//! `bottom - 1`). `spumux` copies them unchanged into the button table of the NAV pack,
//! whose end coordinates are inclusive, so the highlight area is exactly the button and
//! a button at the right or bottom edge ends on the frame's last column or line.
//! Because button edges are even, every `y1` is odd, and `spumux` warns that odd `y`
//! coordinates "may not display properly". The warning assumes exclusive ends and does
//! not apply: a button from an even line to an odd inclusive line covers the same lines
//! in both fields.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use ld_ir::{ButtonHint, FrameSize, VideoStandard};
use thiserror::Error;

use crate::OutputRect;

/// One of the four subpicture palette indices.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum Ink {
    /// Transparent: the still shows through.
    Clear = 0,
    /// The bright band of the outline.
    Line = 1,
    /// The dark bands of the outline and the halo around a glyph.
    Shadow = 2,
    /// A glyph.
    Glyph = 3,
}

impl Ink {
    /// Every ink, in index order.
    pub const ALL: [Ink; 4] = [Ink::Clear, Ink::Line, Ink::Shadow, Ink::Glyph];

    /// The palette index.
    pub const fn index(self) -> u8 {
        self as u8
    }
}

/// An RGBA colour.
pub type Rgba = [u8; 4];

const CLEAR: Rgba = [0, 0, 0, 0];
const GOLD: Rgba = [0xff, 0xcc, 0x00, 0xff];
const WHITE: Rgba = [0xff, 0xff, 0xff, 0xff];
const BLACK: Rgba = [0x00, 0x00, 0x00, 0xff];

/// The normal-state palette, by index: everything transparent.
pub const IMAGE_PALETTE: [Rgba; 4] = [CLEAR; 4];

/// The palette of a highlighted button, by index.
pub const HIGHLIGHT_PALETTE: [Rgba; 4] = [CLEAR, GOLD, BLACK, WHITE];

/// The palette of a selected (activated) button, by index.
pub const SELECT_PALETTE: [Rgba; 4] = [CLEAR, WHITE, BLACK, GOLD];

/// The width in pixels of each band of the outline.
pub const BAND: u32 = 2;

/// The outline's bands, from the button's edge inwards.
pub const OUTLINE: [Ink; 3] = [Ink::Shadow, Ink::Line, Ink::Shadow];

/// How many output pixels each glyph pattern pixel covers on each axis.
pub const GLYPH_SCALE: u32 = 2;

/// The width in pixels of the halo around a glyph.
pub const GLYPH_HALO: u32 = 2;

/// The side of a glyph pattern, in pattern pixels.
pub const GLYPH_SIZE: usize = 8;

/// The PNG compression level.
pub const COMPRESSION: png::Compression = png::Compression::Balanced;

/// The PNG row filter. Indexed images compress best unfiltered.
pub const FILTER: png::Filter = png::Filter::NoFilter;

/// A glyph pattern: `GLYPH_SIZE` rows of `GLYPH_SIZE` pixels, `#` for ink.
type Pattern = [&'static str; GLYPH_SIZE];

const FORWARD: Pattern = [
    "...##...", //
    "..####..", //
    ".######.", //
    "##.##.##", //
    "...##...", //
    "...##...", //
    "...##...", //
    "...##...", //
];

const LEFT: Pattern = [
    "...#....", //
    "..##....", //
    ".##.....", //
    "########", //
    "########", //
    ".##.....", //
    "..##....", //
    "...#....", //
];

const RIGHT: Pattern = [
    "....#...", //
    "....##..", //
    ".....##.", //
    "########", //
    "########", //
    ".....##.", //
    "....##..", //
    "....#...", //
];

const USE: Pattern = [
    "..####..", //
    ".##..##.", //
    "##....##", //
    "##.##.##", //
    "##.##.##", //
    "##....##", //
    ".##..##.", //
    "..####..", //
];

/// The glyph pattern drawn on a button with `hint`, if any.
pub const fn glyph(hint: ButtonHint) -> Option<&'static Pattern> {
    match hint {
        ButtonHint::Forward => Some(&FORWARD),
        ButtonHint::Left => Some(&LEFT),
        ButtonHint::Right => Some(&RIGHT),
        ButtonHint::Use => Some(&USE),
        ButtonHint::Other => None,
    }
}

/// A button as the overlay sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct OverlayButton {
    /// The button's number, also its name in the control file.
    pub number: u32,
    /// Where it is in the output frame.
    pub rect: OutputRect,
    /// What kind of move it is, which picks the glyph.
    pub hint: ButtonHint,
    /// The button the up key selects; the button's own number if the key does nothing.
    pub up: u32,
    /// The button the down key selects, or the button's own number.
    pub down: u32,
    /// The button the left key selects, or the button's own number.
    pub left: u32,
    /// The button the right key selects, or the button's own number.
    pub right: u32,
}

/// Why a set of buttons cannot be drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum OverlayError {
    /// A button's rectangle is empty or not inside the frame.
    #[error("button {number}: {rect:?} is empty or outside the {width}×{height} frame")]
    BadRect {
        /// The button.
        number: u32,
        /// Its rectangle.
        rect: OutputRect,
        /// The frame width.
        width: u32,
        /// The frame height.
        height: u32,
    },
    /// Two buttons have the same number.
    #[error("two buttons are numbered {0}")]
    DuplicateNumber(u32),
    /// A button's neighbour is not a button of the menu.
    #[error("button {number}: neighbour {neighbour} is not a button")]
    UnknownNeighbour {
        /// The button.
        number: u32,
        /// The neighbour it names.
        neighbour: u32,
    },
}

/// The three images of a menu's subpicture, as PNG files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OverlayPngs {
    /// The normal state: fully transparent.
    pub image: Vec<u8>,
    /// A highlighted button.
    pub highlight: Vec<u8>,
    /// A selected button.
    pub select: Vec<u8>,
}

/// The file names the control file gives for the three images.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OverlayFiles<'a> {
    /// The normal-state image.
    pub image: &'a str,
    /// The highlight image.
    pub highlight: &'a str,
    /// The select image.
    pub select: &'a str,
}

/// The highlight overlay of one menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Overlay {
    standard: VideoStandard,
    frame: FrameSize,
    buttons: Vec<OverlayButton>,
}

impl Overlay {
    /// The overlay of a menu with `buttons` in the frame of `standard`. Every rectangle
    /// must be non-empty and inside the frame, numbers must be distinct, and every
    /// neighbour must be one of the buttons.
    pub fn new(standard: VideoStandard, buttons: Vec<OverlayButton>) -> Result<Self, OverlayError> {
        let frame = standard.frame_size();
        let mut numbers = BTreeSet::new();
        for b in &buttons {
            let r = b.rect;
            let inside = r.left < r.right
                && r.top < r.bottom
                && r.right <= frame.width
                && r.bottom <= frame.height;
            if !inside {
                return Err(OverlayError::BadRect {
                    number: b.number,
                    rect: r,
                    width: frame.width,
                    height: frame.height,
                });
            }
            if !numbers.insert(b.number) {
                return Err(OverlayError::DuplicateNumber(b.number));
            }
        }
        for b in &buttons {
            for neighbour in [b.up, b.down, b.left, b.right] {
                if !numbers.contains(&neighbour) {
                    return Err(OverlayError::UnknownNeighbour {
                        number: b.number,
                        neighbour,
                    });
                }
            }
        }
        Ok(Overlay {
            standard,
            frame,
            buttons,
        })
    }

    /// The video standard.
    pub const fn standard(&self) -> VideoStandard {
        self.standard
    }

    /// The frame size.
    pub const fn frame(&self) -> FrameSize {
        self.frame
    }

    /// The buttons, in the order given.
    pub fn buttons(&self) -> &[OverlayButton] {
        &self.buttons
    }

    /// The subpicture bitmap: one ink per pixel, row by row from the top left.
    pub fn pixels(&self) -> Vec<Ink> {
        let width = to_usize(self.frame.width);
        let mut pixels = vec![Ink::Clear; width * to_usize(self.frame.height)];
        let mut order: Vec<&OverlayButton> = self.buttons.iter().collect();
        // Largest first, so smaller buttons inside larger ones are drawn over them.
        order.sort_by_key(|b| {
            (
                std::cmp::Reverse(u64::from(b.rect.width()) * u64::from(b.rect.height())),
                b.number,
            )
        });
        for b in order {
            draw_button(&mut pixels, width, b);
        }
        pixels
    }

    /// The three images as PNG files.
    pub fn render(&self) -> OverlayPngs {
        let pixels = self.pixels();
        let encode = |palette: &[Rgba; 4]| encode_png(self.frame, &pixels, palette);
        OverlayPngs {
            image: encode_png(self.frame, &vec![Ink::Clear; pixels.len()], &IMAGE_PALETTE),
            highlight: encode(&HIGHLIGHT_PALETTE),
            select: encode(&SELECT_PALETTE),
        }
    }

    /// The `spumux` control file for this menu, naming the images `files`.
    pub fn spumux_xml(&self, files: OverlayFiles<'_>) -> String {
        let mut xml = String::new();
        let format = match self.standard {
            VideoStandard::Pal => "PAL",
            VideoStandard::Ntsc => "NTSC",
        };
        let _ = writeln!(xml, "<subpictures format=\"{format}\">\n  <stream>");
        let _ = writeln!(
            xml,
            "    <spu start=\"00:00:00.00\" force=\"yes\" image=\"{}\" highlight=\"{}\" select=\"{}\">",
            escape(files.image),
            escape(files.highlight),
            escape(files.select),
        );
        for b in &self.buttons {
            let r = b.rect;
            let _ = writeln!(
                xml,
                "      <button name=\"{}\" x0=\"{}\" y0=\"{}\" x1=\"{}\" y1=\"{}\" up=\"{}\" down=\"{}\" left=\"{}\" right=\"{}\" />",
                b.number,
                r.left,
                r.top,
                r.right - 1,
                r.bottom - 1,
                b.up,
                b.down,
                b.left,
                b.right,
            );
        }
        xml.push_str("    </spu>\n  </stream>\n</subpictures>\n");
        xml
    }
}

/// Clears the rectangle of `b` in `pixels`, a bitmap `width` pixels wide, and draws its
/// outline and glyph.
fn draw_button(pixels: &mut [Ink], width: usize, b: &OverlayButton) {
    let r = b.rect;
    for y in r.top..r.bottom {
        for x in r.left..r.right {
            let edge = (x - r.left)
                .min(r.right - 1 - x)
                .min(y - r.top)
                .min(r.bottom - 1 - y);
            pixels[to_usize(y) * width + to_usize(x)] = OUTLINE
                .get(to_usize(edge / BAND))
                .copied()
                .unwrap_or(Ink::Clear);
        }
    }

    let Some(pattern) = glyph(b.hint) else {
        return;
    };
    // The glyph with its halo, centred in the space inside the outline, on even
    // coordinates.
    let inset = BAND * to_u32(OUTLINE.len());
    let side = to_u32(GLYPH_SIZE) * GLYPH_SCALE + 2 * GLYPH_HALO;
    if r.width() < 2 * inset + side || r.height() < 2 * inset + side {
        return;
    }
    let left = r.left + (r.width() - side) / 4 * 2;
    let top = r.top + (r.height() - side) / 4 * 2;
    let ink_at = |gx: i64, gy: i64| -> bool {
        let scale = i64::from(GLYPH_SCALE);
        let size = i64::try_from(GLYPH_SIZE).expect("small");
        let (px, py) = (gx.div_euclid(scale), gy.div_euclid(scale));
        (0..size).contains(&px)
            && (0..size).contains(&py)
            && pattern[to_usize_i(py)].as_bytes()[to_usize_i(px)] == b'#'
    };
    let halo = i64::from(GLYPH_HALO);
    for y in 0..side {
        for x in 0..side {
            // Coordinates relative to the pattern's top-left corner.
            let gx = i64::from(x) - halo;
            let gy = i64::from(y) - halo;
            let ink = if ink_at(gx, gy) {
                Some(Ink::Glyph)
            } else {
                let near =
                    (-halo..=halo).any(|dy| (-halo..=halo).any(|dx| ink_at(gx + dx, gy + dy)));
                near.then_some(Ink::Shadow)
            };
            if let Some(ink) = ink {
                pixels[to_usize(top + y) * width + to_usize(left + x)] = ink;
            }
        }
    }
}

/// `pixels` as a 2-bit indexed PNG with `palette`.
fn encode_png(frame: FrameSize, pixels: &[Ink], palette: &[Rgba; 4]) -> Vec<u8> {
    let width = to_usize(frame.width);
    let stride = width.div_ceil(4);
    let mut packed = vec![0u8; stride * to_usize(frame.height)];
    for (row, line) in pixels.chunks(width).enumerate() {
        for (x, ink) in line.iter().enumerate() {
            packed[row * stride + x / 4] |= ink.index() << (6 - 2 * (x % 4));
        }
    }
    let plte: Vec<u8> = palette.iter().flat_map(|c| [c[0], c[1], c[2]]).collect();
    let trns: Vec<u8> = palette.iter().map(|c| c[3]).collect();

    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, frame.width, frame.height);
    encoder.set_color(png::ColorType::Indexed);
    encoder.set_depth(png::BitDepth::Two);
    encoder.set_palette(plte);
    encoder.set_trns(trns);
    encoder.set_compression(COMPRESSION);
    encoder.set_filter(FILTER);
    let mut writer = encoder
        .write_header()
        .expect("a frame-sized indexed header is valid");
    writer
        .write_image_data(&packed)
        .expect("the packed rows fill the image exactly");
    writer.finish().expect("writing to memory cannot fail");
    out
}

/// `text` with the characters XML gives a meaning in attribute values escaped.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c => out.push(c),
        }
    }
    out
}

fn to_usize(v: u32) -> usize {
    usize::try_from(v).expect("frame coordinates fit usize")
}

fn to_usize_i(v: i64) -> usize {
    usize::try_from(v).expect("checked to be inside the pattern")
}

fn to_u32(v: usize) -> u32 {
    u32::try_from(v).expect("small constant")
}

#[cfg(test)]
mod tests {
    use ld_cache::Digest;
    use ld_ir::{SourceRect, SourceSize};

    use super::*;
    use crate::FrameGeometry;

    fn button(
        number: u32,
        rect: OutputRect,
        hint: ButtonHint,
        [up, down, left, right]: [u32; 4],
    ) -> OverlayButton {
        OverlayButton {
            number,
            rect,
            hint,
            up,
            down,
            left,
            right,
        }
    }

    const fn out(left: u32, top: u32, right: u32, bottom: u32) -> OutputRect {
        OutputRect {
            left,
            top,
            right,
            bottom,
        }
    }

    /// A card-sized scene with a button of every hint, mapped into the frame of
    /// `standard`: forward in the middle with use inside it, left and right at the sides
    /// and a small other button at the bottom.
    fn synthetic(standard: VideoStandard) -> Overlay {
        let size = SourceSize {
            width: 544,
            height: 333,
        };
        let g = FrameGeometry::new(size, standard).unwrap();
        let rect = |left, top, right, bottom| {
            g.map_rect(SourceRect {
                left,
                top,
                right,
                bottom,
            })
            .unwrap()
        };
        let buttons = vec![
            button(1, rect(100, 0, 444, 280), ButtonHint::Forward, [1, 4, 2, 3]),
            button(2, rect(-10, 0, 100, 333), ButtonHint::Left, [2, 2, 2, 1]),
            button(3, rect(444, 0, 600, 333), ButtonHint::Right, [3, 3, 1, 3]),
            button(4, rect(220, 120, 320, 200), ButtonHint::Use, [1, 5, 2, 3]),
            button(5, rect(250, 290, 290, 320), ButtonHint::Other, [4, 5, 2, 3]),
        ];
        Overlay::new(standard, buttons).unwrap()
    }

    /// The SHA-256 of the image, highlight and select PNGs of [`synthetic`]. A change here
    /// means the overlay bytes changed: a new drawing, palette, encoder setting or `png`
    /// crate version.
    fn expected_digests(standard: VideoStandard) -> [&'static str; 3] {
        match standard {
            VideoStandard::Pal => [
                "249304a86abb98d76c50e5ff5d746502a6820d91bc2f520d24aa094903a376df",
                "ef44e47ab7dc390f323e4b93c2792989a59c45b94910feddaa542e1b3c18a022",
                "16e56cc8741e91496b987e5d19c172796235cb1abd42adc4596d3d5db2e4cd18",
            ],
            VideoStandard::Ntsc => [
                "64f06fed17315461fff86b73ad9e8dcf48ec97c7f99cba7a782d41a06b73f581",
                "a4abab2a86e25a8bb90f952193ea4e99ab2d36836ea624c5e3a698a8479bf8c9",
                "2ddc3987d5391306be9e2ef2b69704680c4b4c40726cbf5e85dffbcfcf51f180",
            ],
        }
    }

    /// The chunk types of a PNG file, in order.
    fn chunks(png: &[u8]) -> Vec<String> {
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        let mut types = Vec::new();
        let mut at = 8;
        while at < png.len() {
            let len = u32::from_be_bytes(png[at..at + 4].try_into().unwrap());
            types.push(String::from_utf8(png[at + 4..at + 8].to_vec()).unwrap());
            at += 12 + to_usize(len);
        }
        assert_eq!(at, png.len());
        types
    }

    /// The palette indices, palette and transparency of an indexed PNG, read without
    /// any expansion.
    fn decode(png: &[u8]) -> (Vec<u8>, Vec<u8>, Vec<u8>) {
        let mut decoder = png::Decoder::new(std::io::Cursor::new(png));
        decoder.set_transformations(png::Transformations::IDENTITY);
        let mut reader = decoder.read_info().unwrap();
        let info = reader.info();
        assert_eq!(info.color_type, png::ColorType::Indexed);
        assert_eq!(info.bit_depth, png::BitDepth::Two);
        assert!(!info.interlaced);
        let (width, height) = (to_usize(info.width), to_usize(info.height));
        let palette = info.palette.as_deref().unwrap().to_vec();
        let trns = info.trns.as_deref().unwrap().to_vec();
        let mut packed = vec![0; reader.output_buffer_size().unwrap()];
        let frame = reader.next_frame(&mut packed).unwrap();
        let mut indices = Vec::with_capacity(width * height);
        for row in packed.chunks(frame.line_size).take(height) {
            for x in 0..width {
                indices.push((row[x / 4] >> (6 - 2 * (x % 4))) & 3);
            }
        }
        (indices, palette, trns)
    }

    fn rgb_and_alpha(palette: &[Rgba; 4]) -> (Vec<u8>, Vec<u8>) {
        (
            palette.iter().flat_map(|c| [c[0], c[1], c[2]]).collect(),
            palette.iter().map(|c| c[3]).collect(),
        )
    }

    #[test]
    fn png_output_is_byte_stable_for_each_standard() {
        for standard in VideoStandard::ALL {
            let first = synthetic(standard).render();
            let second = synthetic(standard).render();
            assert_eq!(first, second, "{standard}");
            let digests = [&first.image, &first.highlight, &first.select]
                .map(|png| Digest::of_bytes(png).to_string());
            eprintln!("{standard}: {digests:?}");
            assert_eq!(digests, expected_digests(standard), "{standard}");
        }
    }

    #[test]
    fn pngs_hold_only_the_header_palette_transparency_and_pixels() {
        for standard in VideoStandard::ALL {
            let pngs = synthetic(standard).render();
            for png in [&pngs.image, &pngs.highlight, &pngs.select] {
                let types = chunks(png);
                let (first, rest) = types.split_first().unwrap();
                let (last, middle) = rest.split_last().unwrap();
                assert_eq!((first.as_str(), last.as_str()), ("IHDR", "IEND"));
                assert_eq!(&middle[..2], ["PLTE", "tRNS"]);
                assert!(middle[2..].iter().all(|t| t == "IDAT"), "{types:?}");
            }
        }
    }

    #[test]
    fn every_pixel_uses_one_of_the_four_indices_and_the_states_share_them() {
        for standard in VideoStandard::ALL {
            let overlay = synthetic(standard);
            let frame = overlay.frame();
            let expected: Vec<u8> = overlay.pixels().iter().map(|ink| ink.index()).collect();
            assert_eq!(expected.len(), to_usize(frame.width * frame.height));
            let pngs = overlay.render();
            for (png, palette) in [
                (&pngs.image, &IMAGE_PALETTE),
                (&pngs.highlight, &HIGHLIGHT_PALETTE),
                (&pngs.select, &SELECT_PALETTE),
            ] {
                let (indices, plte, trns) = decode(png);
                assert!(indices.iter().all(|&i| i < 4), "{standard}");
                assert_eq!((plte, trns), rgb_and_alpha(palette), "{standard}");
                if png == &pngs.image {
                    assert!(indices.iter().all(|&i| i == 0), "{standard}");
                } else {
                    assert_eq!(indices, expected, "{standard}");
                }
            }
            // Every ink is used, and only clear is transparent.
            for ink in Ink::ALL {
                assert!(expected.contains(&ink.index()), "{standard} {ink:?}");
                let i = usize::from(ink.index());
                let opaque = ink != Ink::Clear;
                assert_eq!(HIGHLIGHT_PALETTE[i][3] == 0xff, opaque);
                assert_eq!(SELECT_PALETTE[i][3] == 0xff, opaque);
                assert_eq!(HIGHLIGHT_PALETTE[i][3] == 0, !opaque);
            }
        }
    }

    #[test]
    fn both_fields_and_both_columns_of_each_pair_are_the_same() {
        for standard in VideoStandard::ALL {
            let overlay = synthetic(standard);
            let width = to_usize(overlay.frame().width);
            let pixels = overlay.pixels();
            for pair in pixels.chunks(2 * width) {
                let (top, bottom) = pair.split_at(width);
                assert_eq!(top, bottom, "{standard}");
                for columns in top.chunks(2) {
                    assert_eq!(columns[0], columns[1], "{standard}");
                }
            }
        }
    }

    /// The inks of row `y` from `x0` to `x1` of `overlay`.
    fn row(overlay: &Overlay, pixels: &[Ink], y: u32, x0: u32, x1: u32) -> Vec<Ink> {
        let width = to_usize(overlay.frame().width);
        let start = to_usize(y) * width;
        pixels[start + to_usize(x0)..start + to_usize(x1)].to_vec()
    }

    #[test]
    fn a_button_has_the_outline_inside_its_edge_and_its_glyph_in_the_middle() {
        use Ink::{Clear, Glyph, Line, Shadow};
        let rect = out(100, 100, 200, 160);
        for hint in [
            ButtonHint::Forward,
            ButtonHint::Left,
            ButtonHint::Right,
            ButtonHint::Use,
            ButtonHint::Other,
        ] {
            let overlay =
                Overlay::new(VideoStandard::Pal, vec![button(1, rect, hint, [1; 4])]).unwrap();
            let pixels = overlay.pixels();
            // Across the middle row: the outline bands, then the inside.
            let middle = row(&overlay, &pixels, 130, 98, 108);
            assert_eq!(
                middle,
                [
                    Clear, Clear, Shadow, Shadow, Line, Line, Shadow, Shadow, Clear, Clear
                ]
            );
            let middle = row(&overlay, &pixels, 130, 192, 202);
            assert_eq!(
                middle,
                [
                    Clear, Clear, Shadow, Shadow, Line, Line, Shadow, Shadow, Clear, Clear
                ]
            );
            // Nothing outside the rectangle.
            let width = 720;
            for (i, &ink) in pixels.iter().enumerate() {
                let (x, y) = (to_u32(i % width), to_u32(i / width));
                let inside = (100..200).contains(&x) && (100..160).contains(&y);
                assert!(inside || ink == Clear, "{hint:?} at {x},{y}");
            }
            // The glyph: 20×20 with its halo, centred at (140, 120).
            let glyph_pixels = pixels.iter().filter(|&&ink| ink == Glyph).count();
            let pattern_pixels = glyph(hint).map_or(0, |p| {
                p.iter().map(|r| r.matches('#').count()).sum::<usize>()
            });
            assert_eq!(glyph_pixels, 4 * pattern_pixels, "{hint:?}");
            for (i, &ink) in pixels.iter().enumerate() {
                if ink == Glyph {
                    let (x, y) = (to_u32(i % width), to_u32(i / width));
                    assert!(
                        (142..158).contains(&x) && (122..138).contains(&y),
                        "{hint:?} at {x},{y}"
                    );
                }
            }
        }
    }

    #[test]
    fn glyph_patterns_are_square_and_the_arrows_match() {
        for hint in [
            ButtonHint::Forward,
            ButtonHint::Left,
            ButtonHint::Right,
            ButtonHint::Use,
        ] {
            let p = glyph(hint).unwrap();
            assert!(
                p.iter()
                    .all(|r| r.len() == GLYPH_SIZE && r.bytes().all(|c| c == b'#' || c == b'.'))
            );
        }
        let at = |p: &Pattern, x: usize, y: usize| p[y].as_bytes()[x];
        for y in 0..GLYPH_SIZE {
            for x in 0..GLYPH_SIZE {
                // Right mirrors left; forward is left turned a quarter clockwise.
                assert_eq!(at(&RIGHT, x, y), at(&LEFT, GLYPH_SIZE - 1 - x, y));
                assert_eq!(at(&FORWARD, x, y), at(&LEFT, y, x));
            }
        }
    }

    #[test]
    fn a_small_button_has_no_glyph() {
        // 2 × 6 outline pixels plus the 20-pixel glyph need 32 pixels, the least a
        // button is given inside the action-safe area; 30 is too few.
        assert_eq!(crate::MIN_BUTTON_SIDE, 32);
        let overlay = Overlay::new(
            VideoStandard::Ntsc,
            vec![button(1, out(0, 0, 30, 40), ButtonHint::Use, [1; 4])],
        )
        .unwrap();
        assert!(!overlay.pixels().contains(&Ink::Glyph));
        let overlay = Overlay::new(
            VideoStandard::Ntsc,
            vec![button(
                1,
                out(0, 0, crate::MIN_BUTTON_SIDE, crate::MIN_BUTTON_SIDE),
                ButtonHint::Use,
                [1; 4],
            )],
        )
        .unwrap();
        assert!(overlay.pixels().contains(&Ink::Glyph));
    }

    #[test]
    fn a_smaller_button_inside_a_larger_one_shows_only_its_own_marks() {
        // The forward glyph of the large button would fall inside the small one.
        let small = out(120, 100, 200, 160);
        let buttons = vec![
            button(1, small, ButtonHint::Other, [2; 4]),
            button(2, out(0, 0, 320, 260), ButtonHint::Forward, [1; 4]),
        ];
        let overlay = Overlay::new(VideoStandard::Pal, buttons).unwrap();
        let alone = Overlay::new(
            VideoStandard::Pal,
            vec![button(1, small, ButtonHint::Other, [1; 4])],
        )
        .unwrap();
        let width = 720;
        let (pixels, alone) = (overlay.pixels(), alone.pixels());
        for y in small.top..small.bottom {
            for x in small.left..small.right {
                let i = to_usize(y) * width + to_usize(x);
                assert_eq!(pixels[i], alone[i], "{x},{y}");
            }
        }
    }

    #[test]
    fn the_spumux_xml_names_the_files_and_every_button() {
        let buttons = vec![
            button(1, out(0, 48, 360, 528), ButtonHint::Left, [1, 1, 1, 2]),
            button(2, out(360, 48, 720, 528), ButtonHint::Right, [2, 2, 1, 2]),
        ];
        let overlay = Overlay::new(VideoStandard::Pal, buttons).unwrap();
        let xml = overlay.spumux_xml(OverlayFiles {
            image: "a&b.png",
            highlight: "\"h\".png",
            select: "<s>'.png",
        });
        assert_eq!(
            xml,
            "<subpictures format=\"PAL\">\n  <stream>\n    <spu start=\"00:00:00.00\" force=\"yes\" \
             image=\"a&amp;b.png\" highlight=\"&quot;h&quot;.png\" select=\"&lt;s&gt;&apos;.png\">\n      \
             <button name=\"1\" x0=\"0\" y0=\"48\" x1=\"359\" y1=\"527\" up=\"1\" down=\"1\" left=\"1\" right=\"2\" />\n      \
             <button name=\"2\" x0=\"360\" y0=\"48\" x1=\"719\" y1=\"527\" up=\"2\" down=\"2\" left=\"1\" right=\"2\" />\n    \
             </spu>\n  </stream>\n</subpictures>\n"
        );
        let ntsc = Overlay::new(VideoStandard::Ntsc, Vec::new()).unwrap();
        assert!(
            ntsc.spumux_xml(OverlayFiles {
                image: "i",
                highlight: "h",
                select: "s"
            })
            .starts_with("<subpictures format=\"NTSC\">\n")
        );
    }

    #[test]
    fn bad_buttons_are_rejected() {
        let ok = out(0, 0, 100, 100);
        let new = |buttons| Overlay::new(VideoStandard::Ntsc, buttons);
        for rect in [
            out(0, 0, 0, 100),
            out(10, 10, 10, 20),
            out(0, 400, 100, 482),
            out(700, 0, 722, 10),
        ] {
            assert!(
                matches!(
                    new(vec![button(1, rect, ButtonHint::Other, [1; 4])]),
                    Err(OverlayError::BadRect { number: 1, .. })
                ),
                "{rect:?}"
            );
        }
        assert_eq!(
            new(vec![
                button(1, ok, ButtonHint::Other, [1; 4]),
                button(1, ok, ButtonHint::Other, [1; 4])
            ]),
            Err(OverlayError::DuplicateNumber(1))
        );
        assert_eq!(
            new(vec![button(1, ok, ButtonHint::Other, [1, 1, 3, 1])]),
            Err(OverlayError::UnknownNeighbour {
                number: 1,
                neighbour: 3
            })
        );
        assert!(
            new(vec![button(
                1,
                out(0, 0, 720, 480),
                ButtonHint::Other,
                [1; 4]
            )])
            .is_ok()
        );
    }
}
