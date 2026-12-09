//! The disc's own screens, such as the title and pause menus: plain text on a plain
//! background, drawn here rather than taken from the game.
//!
//! A [`TextScreen`] is a heading, perhaps a short line in large type under it (such as
//! a symbol of a save code), and a column of items, each item a button. A
//! [`KeypadScreen`] is a heading, a row of dots that counts what has been typed, and a
//! grid of keys with a row of actions under it, each key and action a button. A
//! [`ListScreen`] is a heading, lines of text, such as the pages the player has, and a
//! row of actions at the bottom. A [`Screen`] is any of them. Each is drawn at
//! [`SCREEN_SIZE`], a 4:3 picture of square pixels, which [`FrameGeometry`] maps into
//! the frame like any still; [`TextScreen::item_rects`], [`KeypadScreen::key_rects`]
//! and [`ListScreen::action_rects`] give the buttons' rectangles in the same pixels. The text is set in the bundled bitmap font, each of its pixels
//! drawn as a square block ([`HEADING_SCALE`], [`ITEM_SCALE`]), so the picture depends
//! on the text alone and is the same on every machine. [`Screen::still`] names the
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

    /// The media reference of the screen's picture ([`Screen::still`]).
    pub fn still(&self) -> MediaRef {
        still_of(&self.render())
    }
}

/// The most lines a list screen has room for.
pub const LIST_LINES: usize = 6;
/// The most actions a list screen has room for.
pub const LIST_ACTIONS: usize = 3;

/// Where the top of a list screen's first line is, and from the top of one line to the
/// top of the next.
const LINES_TOP: u32 = 152;
const LINE_PITCH: u32 = 36;
/// Where the top of a list screen's row of actions is, and the room between two.
const ACTIONS_TOP: u32 = 376;
const ACTION_GAP: u32 = 16;

/// A screen that reads like a page: a heading, lines of text under it, and a row of
/// actions at the bottom, each a button as wide as its text and the room around it.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize)]
pub struct ListScreen {
    /// The heading, at the top.
    pub heading: String,
    /// The lines, from the top down.
    pub lines: Vec<String>,
    /// The actions, from the left.
    pub actions: Vec<String>,
}

impl ListScreen {
    /// A screen headed `heading` with `lines` (at most [`LIST_LINES`]) and `actions`
    /// (at most [`LIST_ACTIONS`]).
    ///
    /// # Panics
    ///
    /// If there are too many lines or actions, or some text is too wide for the
    /// screen.
    pub fn new(heading: &str, lines: &[&str], actions: &[&str]) -> Self {
        assert!(lines.len() <= LIST_LINES, "too many lines");
        assert!(actions.len() <= LIST_ACTIONS, "too many actions");
        let screen = ListScreen {
            heading: heading.to_owned(),
            lines: lines.iter().map(|&s| s.to_owned()).collect(),
            actions: actions.iter().map(|&s| s.to_owned()).collect(),
        };
        let font = terminus();
        let room = SCREEN_SIZE.width * 4 / 5;
        assert!(
            font.width(heading) * HEADING_SCALE <= room,
            "the heading is too wide"
        );
        assert!(
            lines.iter().all(|l| font.width(l) * ITEM_SCALE <= room),
            "a line is too wide"
        );
        assert!(screen.row_width(font) <= room, "the actions are too wide");
        screen
    }

    /// The width of each action's rectangle.
    fn action_widths(&self, font: &Font) -> Vec<u32> {
        let widths = self.actions.iter();
        widths
            .map(|a| font.width(a) * ITEM_SCALE + 2 * ITEM_PAD_X)
            .collect()
    }

    /// The width of the row of actions.
    fn row_width(&self, font: &Font) -> u32 {
        let widths = self.action_widths(font);
        let gaps = u32::try_from(widths.len().saturating_sub(1)).expect("few actions");
        widths.iter().sum::<u32>() + gaps * ACTION_GAP
    }

    /// The rectangle of each action, in source pixels, from the left: in a row centred
    /// across the screen, under the room for the lines.
    pub fn action_rects(&self) -> Vec<SourceRect> {
        let font = terminus();
        let height = font.line_height() * ITEM_SCALE + 2 * ITEM_PAD_Y;
        let mut left = (SCREEN_SIZE.width - self.row_width(font)) / 2;
        let edge = |n: u32| i32::try_from(n).expect("inside the screen");
        let mut out = Vec::new();
        for width in self.action_widths(font) {
            out.push(SourceRect {
                left: edge(left),
                top: edge(ACTIONS_TOP),
                right: edge(left + width),
                bottom: edge(ACTIONS_TOP + height),
            });
            left += width + ACTION_GAP;
        }
        out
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
        for (line, top) in self
            .lines
            .iter()
            .zip((LINES_TOP..).step_by(LINE_PITCH as usize))
        {
            draw(
                &mut image,
                font,
                line,
                (centre(line, ITEM_SCALE), top),
                ITEM_SCALE,
                ITEM,
            );
        }
        for (action, rect) in self.actions.iter().zip(self.action_rects()) {
            let top = u32::try_from(rect.top).expect("inside the screen") + ITEM_PAD_Y;
            let left = u32::try_from(rect.left).expect("inside the screen") + ITEM_PAD_X;
            draw(&mut image, font, action, (left, top), ITEM_SCALE, ITEM);
        }
        image
    }

    /// The media reference of the screen's picture ([`Screen::still`]).
    pub fn still(&self) -> MediaRef {
        still_of(&self.render())
    }
}

/// The most keys in a row of a keypad.
pub const KEYPAD_COLUMNS: usize = 8;
/// The most rows of keys of a keypad.
pub const KEYPAD_ROWS: usize = 4;
/// The most actions under a keypad's keys.
pub const KEYPAD_ACTIONS: usize = 2;
/// The most dots a keypad shows.
pub const KEYPAD_DOTS: usize = 12;

/// Where the top of a keypad's heading is.
const KEYPAD_HEADING_TOP: u32 = 32;
/// Where the top of a keypad's dots is, their side and the distance from the left of
/// one to the left of the next.
const DOTS_TOP: u32 = 104;
const DOT: u32 = 16;
const DOT_PITCH: u32 = 32;
/// The width of the line round a dot not filled.
const DOT_LINE: u32 = 2;
/// Where the top of the first row of keys is, and the size of a key and the room
/// between two.
const KEYS_TOP: u32 = 152;
const KEY_WIDTH: u32 = 56;
const KEY_HEIGHT: u32 = 48;
const KEY_GAP: u32 = 8;

/// A keypad: a heading, a row of dots of which the first few are filled, a grid of
/// keys, row by row from the top left, and a row of actions under it, each key and
/// action a button showing its text. The keys are as wide as a grid's column, the
/// actions share the width of the grid.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize)]
pub struct KeypadScreen {
    /// The heading, at the top.
    pub heading: String,
    /// The number of dots.
    pub dots: usize,
    /// The number of dots filled, from the left.
    pub filled: usize,
    /// The keys, row by row, [`KEYPAD_COLUMNS`] to a row.
    pub keys: Vec<String>,
    /// The actions, from the left.
    pub actions: Vec<String>,
}

impl KeypadScreen {
    /// A keypad headed `heading`, with `filled` of `dots` dots filled, `keys` (at most
    /// [`KEYPAD_COLUMNS`] × [`KEYPAD_ROWS`]) and `actions` (at most
    /// [`KEYPAD_ACTIONS`]).
    ///
    /// # Panics
    ///
    /// If there are too many dots, keys or actions, more dots filled than there are,
    /// or some text is too wide for its place.
    pub fn new(heading: &str, dots: usize, filled: usize, keys: &[&str], actions: &[&str]) -> Self {
        assert!(
            dots <= KEYPAD_DOTS && filled <= dots,
            "{filled} of {dots} dots"
        );
        assert!(keys.len() <= KEYPAD_COLUMNS * KEYPAD_ROWS, "too many keys");
        assert!(actions.len() <= KEYPAD_ACTIONS, "too many actions");
        let screen = KeypadScreen {
            heading: heading.to_owned(),
            dots,
            filled,
            keys: keys.iter().map(|&s| s.to_owned()).collect(),
            actions: actions.iter().map(|&s| s.to_owned()).collect(),
        };
        let font = terminus();
        assert!(
            font.width(heading) * HEADING_SCALE <= SCREEN_SIZE.width * 4 / 5,
            "the heading is too wide"
        );
        for (text, rect) in screen.texts().zip(screen.key_rects()) {
            let width = u32::try_from(rect.right - rect.left).expect("a positive width");
            assert!(
                font.width(text) * ITEM_SCALE < width,
                "{text:?} is too wide"
            );
        }
        screen
    }

    fn texts(&self) -> impl Iterator<Item = &str> {
        self.keys.iter().chain(&self.actions).map(String::as_str)
    }

    /// The width of the grid of keys.
    fn grid_width() -> u32 {
        let columns = KEYPAD_COLUMNS as u32;
        columns * KEY_WIDTH + (columns - 1) * KEY_GAP
    }

    /// The rectangle of each key, row by row, then of each action, in source pixels:
    /// the grid centred across the screen, and the actions in a row under the last
    /// row of keys, sharing the grid's width.
    pub fn key_rects(&self) -> Vec<SourceRect> {
        let left = (SCREEN_SIZE.width - Self::grid_width()) / 2;
        let edge = |n: u32| i32::try_from(n).expect("inside the screen");
        let rect = |x: u32, y: u32, width: u32| SourceRect {
            left: edge(x),
            top: edge(y),
            right: edge(x + width),
            bottom: edge(y + KEY_HEIGHT),
        };
        let mut out: Vec<SourceRect> = (0..self.keys.len())
            .map(|i| {
                let (row, column) = (i / KEYPAD_COLUMNS, i % KEYPAD_COLUMNS);
                let (row, column) = (row as u32, column as u32);
                rect(
                    left + column * (KEY_WIDTH + KEY_GAP),
                    KEYS_TOP + row * (KEY_HEIGHT + KEY_GAP),
                    KEY_WIDTH,
                )
            })
            .collect();
        let rows = self.keys.len().div_ceil(KEYPAD_COLUMNS) as u32;
        let top = KEYS_TOP + rows * (KEY_HEIGHT + KEY_GAP);
        let count = self.actions.len() as u32;
        let room = Self::grid_width() - count.saturating_sub(1) * KEY_GAP;
        if let Some(width) = room.checked_div(count) {
            out.extend((0..count).map(|i| rect(left + i * (width + KEY_GAP), top, width)));
        }
        out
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
            (centre(heading, HEADING_SCALE), KEYPAD_HEADING_TOP),
            HEADING_SCALE,
            HEADING,
        );
        let dots = self.dots as u32;
        let row = (dots.max(1) - 1) * DOT_PITCH + DOT;
        let first = (SCREEN_SIZE.width - row) / 2;
        for i in 0..dots {
            let x = first + i * DOT_PITCH;
            let filled = (i as usize) < self.filled;
            for dy in 0..DOT {
                for dx in 0..DOT {
                    let edge = dx < DOT_LINE
                        || dy < DOT_LINE
                        || dx >= DOT - DOT_LINE
                        || dy >= DOT - DOT_LINE;
                    if filled || edge {
                        image.put_pixel(x + dx, DOTS_TOP + dy, ITEM);
                    }
                }
            }
        }
        let height = font.line_height() * ITEM_SCALE;
        for (text, rect) in self.texts().zip(self.key_rects()) {
            let width = font.width(text) * ITEM_SCALE;
            let (left, top) = (
                u32::try_from(rect.left).expect("inside the screen"),
                u32::try_from(rect.top).expect("inside the screen"),
            );
            let inside = u32::try_from(rect.right - rect.left).expect("a positive width");
            let at = (left + (inside - width) / 2, top + (KEY_HEIGHT - height) / 2);
            draw(&mut image, font, text, at, ITEM_SCALE, ITEM);
        }
        image
    }

    /// The media reference of the screen's picture ([`Screen::still`]).
    pub fn still(&self) -> MediaRef {
        still_of(&self.render())
    }
}

/// One of the disc's own screens.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(untagged)]
pub enum Screen {
    /// A heading and a column of items.
    Text(TextScreen),
    /// A keypad.
    Keypad(KeypadScreen),
    /// A heading, lines of text and a row of actions.
    List(ListScreen),
}

impl Screen {
    /// The heading.
    pub fn heading(&self) -> &str {
        match self {
            Screen::Text(s) => &s.heading,
            Screen::Keypad(s) => &s.heading,
            Screen::List(s) => &s.heading,
        }
    }

    /// The rectangle of each button, in source pixels, in button order.
    pub fn button_rects(&self) -> Vec<SourceRect> {
        match self {
            Screen::Text(s) => s.item_rects(),
            Screen::Keypad(s) => s.key_rects(),
            Screen::List(s) => s.action_rects(),
        }
    }

    /// The screen's picture.
    pub fn render(&self) -> RgbImage {
        match self {
            Screen::Text(s) => s.render(),
            Screen::Keypad(s) => s.render(),
            Screen::List(s) => s.render(),
        }
    }

    /// The media reference of the screen's picture: the SHA-256 of its size, as
    /// `text-screen <width>x<height>` and a line feed, and its pixels, three bytes
    /// each, row by row.
    pub fn still(&self) -> MediaRef {
        still_of(&self.render())
    }
}

impl From<TextScreen> for Screen {
    fn from(screen: TextScreen) -> Self {
        Screen::Text(screen)
    }
}

impl From<KeypadScreen> for Screen {
    fn from(screen: KeypadScreen) -> Self {
        Screen::Keypad(screen)
    }
}

impl From<ListScreen> for Screen {
    fn from(screen: ListScreen) -> Self {
        Screen::List(screen)
    }
}

/// The media reference of a screen's picture: see [`Screen::still`].
fn still_of(image: &RgbImage) -> MediaRef {
    let mut bytes = format!("text-screen {}x{}\n", image.width(), image.height()).into_bytes();
    bytes.extend_from_slice(image.as_raw());
    MediaRef {
        hash: ContentHash(Digest::of_bytes(&bytes).0),
        kind: MediaKind::Still,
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
