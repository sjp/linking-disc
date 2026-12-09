//! The disc's own screens, such as the title and pause menus: plain text on a plain
//! background, drawn here rather than taken from the game.
//!
//! A [`TextScreen`] is a heading, perhaps a short line in large type under it (such as
//! a symbol of a save code), and a column of items, each item a button. It is drawn
//! at [`SCREEN_SIZE`], a 4:3 picture of square pixels, which [`FrameGeometry`] maps into
//! the frame like any still; [`TextScreen::item_rects`] gives the buttons' rectangles
//! in the same pixels. The text is set in the bundled bitmap font, each of its pixels
//! drawn as a square block ([`HEADING_SCALE`], [`ITEM_SCALE`]), so the picture depends
//! on the text alone and is the same on every machine. [`TextScreen::still`] names the
//! picture by the SHA-256 of its pixels.
//!
//! [`FrameGeometry`]: crate::FrameGeometry

use image::{Rgb, RgbImage};
use ld_cache::Digest;
use ld_ir::{ContentHash, MediaKind, MediaRef, SourceRect, SourceSize};
use serde::Serialize;

use crate::font::{Font, terminus};

/// The size of every text screen, in source pixels.
pub const SCREEN_SIZE: SourceSize = SourceSize {
    width: 640,
    height: 480,
};

/// How many screen pixels each font pixel of the heading takes, across and down.
pub const HEADING_SCALE: u32 = 3;
/// How many screen pixels each font pixel of an item takes, across and down.
pub const ITEM_SCALE: u32 = 2;
/// How many screen pixels each font pixel of the large line takes, across and down.
pub const LARGE_SCALE: u32 = 5;
/// The most items a screen has room for.
pub const MAX_ITEMS: usize = 4;
/// The most items a screen with a large line has room for.
pub const MAX_LARGE_ITEMS: usize = 3;

/// The background.
const BACKGROUND: Rgb<u8> = Rgb([0x14, 0x18, 0x1c]);
/// The heading's colour.
const HEADING: Rgb<u8> = Rgb([0xe0, 0xb0, 0x40]);
/// The items' colour, and the large line's.
const ITEM: Rgb<u8> = Rgb([0xf0, 0xf0, 0xf0]);

/// Where the top of the heading's line is.
const HEADING_TOP: u32 = 72;
/// Where the top of the large line is.
const LARGE_TOP: u32 = 136;
/// The space the items share, between these lines, or from the second below a large
/// line.
const ITEMS_TOP: u32 = 176;
const ITEMS_BELOW_LARGE: u32 = 232;
const ITEMS_BOTTOM: u32 = 432;
/// From the top of one item's rectangle to the top of the next.
const ITEM_PITCH: u32 = 64;
/// The room between an item's text and the edge of its rectangle, across and down.
const ITEM_PAD_X: u32 = 24;
const ITEM_PAD_Y: u32 = 12;

/// A screen of text: a heading, perhaps a line in large type, and a column of items,
/// each a button.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize)]
pub struct TextScreen {
    /// The heading, at the top.
    pub heading: String,
    /// A short line in large type under the heading, if any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub large: Option<String>,
    /// The items, from the top down.
    pub items: Vec<String>,
}

impl TextScreen {
    /// A screen headed `heading` with `items`, of which there are at most
    /// [`MAX_ITEMS`].
    ///
    /// # Panics
    ///
    /// If there are more items than that, or a line is too wide for the screen.
    pub fn new(heading: &str, items: &[&str]) -> Self {
        Self::build(heading, None, items)
    }

    /// A screen headed `heading` with the line `large` in large type under it, and at
    /// most [`MAX_LARGE_ITEMS`] items.
    ///
    /// # Panics
    ///
    /// If there are more items than that, or a line is too wide for the screen.
    pub fn with_large(heading: &str, large: &str, items: &[&str]) -> Self {
        assert!(items.len() <= MAX_LARGE_ITEMS, "too many items");
        Self::build(heading, Some(large), items)
    }

    fn build(heading: &str, large: Option<&str>, items: &[&str]) -> Self {
        let screen = TextScreen {
            heading: heading.to_owned(),
            large: large.map(str::to_owned),
            items: items.iter().map(|&s| s.to_owned()).collect(),
        };
        assert!(screen.items.len() <= MAX_ITEMS, "too many items");
        let font = terminus();
        assert!(
            font.width(heading) * HEADING_SCALE <= SCREEN_SIZE.width * 4 / 5,
            "the heading is too wide"
        );
        assert!(
            large.is_none_or(|l| font.width(l) * LARGE_SCALE <= SCREEN_SIZE.width * 4 / 5),
            "the large line is too wide"
        );
        assert!(
            screen.item_width(font) <= SCREEN_SIZE.width * 4 / 5,
            "an item is too wide"
        );
        screen
    }

    /// The width of every item's rectangle: the widest item's text and the room around
    /// it.
    fn item_width(&self, font: &Font) -> u32 {
        let widest = self.items.iter().map(|s| font.width(s)).max().unwrap_or(0);
        widest * ITEM_SCALE + 2 * ITEM_PAD_X
    }

    /// The rectangle of each item, in source pixels, from the top down: all the same
    /// size and centred across the screen, and centred as a column in the space below
    /// the heading and the large line.
    pub fn item_rects(&self) -> Vec<SourceRect> {
        let font = terminus();
        let width = self.item_width(font);
        let height = font.line_height() * ITEM_SCALE + 2 * ITEM_PAD_Y;
        let count = u32::try_from(self.items.len()).expect("few items");
        let column = (count.max(1) - 1) * ITEM_PITCH + height;
        let space = if self.large.is_some() {
            ITEMS_BELOW_LARGE
        } else {
            ITEMS_TOP
        };
        let top = space + (ITEMS_BOTTOM - space).saturating_sub(column) / 2;
        let left = (SCREEN_SIZE.width - width) / 2;
        let edge = |n: u32| i32::try_from(n).expect("inside the screen");
        (0..count)
            .map(|i| SourceRect {
                left: edge(left),
                top: edge(top + i * ITEM_PITCH),
                right: edge(left + width),
                bottom: edge(top + i * ITEM_PITCH + height),
            })
            .collect()
    }

    /// The screen's picture.
    pub fn render(&self) -> RgbImage {
        let font = terminus();
        let mut image = RgbImage::from_pixel(SCREEN_SIZE.width, SCREEN_SIZE.height, BACKGROUND);
        let centre = |text: &str, scale: u32| (SCREEN_SIZE.width - font.width(text) * scale) / 2;
        let heading = &self.heading;
        draw(
            &mut image,
            font,
            heading,
            (centre(heading, HEADING_SCALE), HEADING_TOP),
            HEADING_SCALE,
            HEADING,
        );
        if let Some(large) = &self.large {
            draw(
                &mut image,
                font,
                large,
                (centre(large, LARGE_SCALE), LARGE_TOP),
                LARGE_SCALE,
                ITEM,
            );
        }
        for (item, rect) in self.items.iter().zip(self.item_rects()) {
            let top = u32::try_from(rect.top).expect("inside the screen") + ITEM_PAD_Y;
            draw(
                &mut image,
                font,
                item,
                (centre(item, ITEM_SCALE), top),
                ITEM_SCALE,
                ITEM,
            );
        }
        image
    }

    /// The media reference of the screen's picture: the SHA-256 of its size, as
    /// `text-screen <width>x<height>` and a line feed, and its pixels, three bytes
    /// each, row by row.
    pub fn still(&self) -> MediaRef {
        let image = self.render();
        let mut bytes = format!("text-screen {}x{}\n", image.width(), image.height()).into_bytes();
        bytes.extend_from_slice(image.as_raw());
        MediaRef {
            hash: ContentHash(Digest::of_bytes(&bytes).0),
            kind: MediaKind::Still,
        }
    }
}

/// Draws `text` on `image` in `colour`, each font pixel a square of `scale`, with the
/// top left of its line at `at`.
fn draw(
    image: &mut RgbImage,
    font: &Font,
    text: &str,
    at: (u32, u32),
    scale: u32,
    colour: Rgb<u8>,
) {
    let baseline = i64::from(at.1) + i64::from(font.ascent * scale);
    let mut pen = i64::from(at.0);
    for c in text.chars() {
        let g = font.glyph(c);
        let left = pen + i64::from(g.x) * i64::from(scale);
        let top = baseline - (i64::from(g.y) + i64::from(g.height)) * i64::from(scale);
        for y in 0..g.height {
            for x in 0..g.width {
                if !g.on(x, y) {
                    continue;
                }
                for dy in 0..scale {
                    for dx in 0..scale {
                        let px = left + i64::from(x * scale + dx);
                        let py = top + i64::from(y * scale + dy);
                        if let (Ok(px), Ok(py)) = (u32::try_from(px), u32::try_from(py))
                            && px < image.width()
                            && py < image.height()
                        {
                            image.put_pixel(px, py, colour);
                        }
                    }
                }
            }
        }
        pen += i64::from(g.advance * scale);
    }
}
