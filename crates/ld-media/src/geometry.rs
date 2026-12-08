//! Where a source picture, and each rectangle on it, lands in the output frame.
//!
//! Game coordinates stay in source space everywhere above this module. [`FrameGeometry`]
//! is the one mapping from source pixels to output pixels, used both for scaling the
//! stills and for placing the button rectangles, so highlights cannot drift from what
//! they highlight.
//!
//! # The mapping
//!
//! Source pixels are square. Output pixels have the BT.601 pixel aspect of the standard
//! ([`VideoStandard::pixel_aspect`]: 59:54 for PAL, 10:11 for NTSC), so one source pixel
//! is `1/par` output pixels wide for every output line it is tall.
//!
//! 1. The picture is scaled, keeping its displayed aspect, to the largest size that fits
//!    the whole frame (720×576 or 720×480). The axis that limits the scale is filled
//!    exactly; the other is the exact rational size rounded to the **nearest multiple of
//!    4, ties down**, and centred with equal bars on both sides (letterbox or
//!    pillarbox). A multiple of 4 inside a frame whose sides are multiples of 4 makes the
//!    picture size and both offsets even, which keeps the 4:2:0 chroma and the two
//!    interlaced fields aligned with the picture's edges.
//! 2. Within the picture the scale is `picture_width / source_width` horizontally and
//!    `picture_height / source_height` vertically, exactly, so the scaled picture covers
//!    the picture rectangle to the pixel. Rounding the non-limiting side changes the
//!    displayed aspect by less than one output pixel's worth (under 0.5 %).
//!
//! All arithmetic is on integers (exact rationals); nothing that affects the output
//! uses floating point.
//!
//! ## Fill the width, not an integer-friendly scale
//!
//! The picture is scaled to fill the frame width rather than kept at an integer-friendly
//! scale (such as 4/3 or 6/5 vertically). An integer vertical scale would not make
//! resampling exact anyway: the pixel aspect makes the horizontal scale non-integer for
//! both standards, so every still is resampled on at least one axis. Integer scales would
//! only cost screen area (PAL at 4/3 leaves 444 of 576 lines) while gaining nothing, and
//! exact rational mapping keeps buttons and stills in step at any scale. The picture uses
//! the full 720 pixels, a little more than the 702/704 of the nominal BT.601 4:3 active
//! width; the few columns past it fall in the overscan on some displays, which only trims
//! the picture's outermost edge.
//!
//! ## Output geometry
//!
//! | Source | Standard | Frame | Picture (w×h) | Offset (x, y) | Bars |
//! |---|---|---|---|---|---|
//! | 544×333 | PAL | 720×576 | 720×480 | 0, 48 | letterbox |
//! | 544×332 | PAL | 720×576 | 720×480 | 0, 48 | letterbox |
//! | 545×334 | PAL | 720×576 | 720×484 | 0, 46 | letterbox |
//! | 544×333 | NTSC | 720×480 | 720×400 | 0, 40 | letterbox |
//! | 544×332 | NTSC | 720×480 | 720×400 | 0, 40 | letterbox |
//! | 545×334 | NTSC | 720×480 | 720×400 | 0, 40 | letterbox |
//! | 320×240 | PAL | 720×576 | 704×576 | 8, 0 | pillarbox |
//! | 320×240 | NTSC | 720×480 | 704×480 | 8, 0 | pillarbox |
//!
//! The exact heights before rounding are 481.54, 480.10 and 482.10 lines for PAL and
//! 400.67, 399.47 and 401.13 for NTSC.
//!
//! # Rectangles
//!
//! [`FrameGeometry::map_rect`] maps a source rectangle (half-open, as in
//! [`SourceRect`]) to an [`OutputRect`]:
//!
//! 1. It is clamped to the source frame first. Source rectangles are signed and some lie
//!    partly or wholly outside the card (overshooting edges, ±32,000 for "everywhere").
//!    A rectangle with nothing left inside the source frame maps to `None`.
//! 2. Each edge is scaled exactly and then rounded **outward**: left and top down, right
//!    and bottom up, so a button never covers less than its source area.
//! 3. Every edge is then rounded outward to an **even** coordinate. DVD subpictures are
//!    interlaced: even lines go to the top field and odd lines to the bottom field, so a
//!    button that starts on an even line and ends just before an even line (inclusive end
//!    on an odd line, as the button table stores it) covers the same lines in both
//!    fields. Columns are kept even too, for the same alignment with the 4:2:0 picture.
//! 4. The result is clamped to the frame. Because the picture's edges are even and the
//!    source rectangle was clamped to the source, it already lies within the picture.
//!
//! # Button rectangles
//!
//! A TV may overscan: it can hide the edges of the frame. Only the **action-safe area**,
//! the middle 90 % of the frame on each axis, is sure to be seen ([`action_safe`]: 5 %
//! of the width or height off each side, rounded inward to even, so columns 36–684 of
//! 720 and lines 30–546 of 576 or 24–456 of 480). Many hotspots hug the edge of the
//! image, and their mapped rectangle can lie wholly or mostly outside it.
//!
//! [`FrameGeometry::button_rect`] is the rectangle a button gets on the disc (its
//! highlight area). It is [`FrameGeometry::map_rect`], then on each axis on its own:
//!
//! 1. The **button area** is the action-safe area within the picture
//!    ([`FrameGeometry::button_area`]). The part of the rectangle inside it must be at
//!    least [`MIN_BUTTON_SIDE`] pixels long (or the whole button area, if that is
//!    shorter), enough for the outline and a glyph of the highlight overlay.
//! 2. If it is shorter, that part (or, for a rectangle wholly outside the button area,
//!    the button area's nearest edge) is grown to the minimum: by half the shortfall,
//!    rounded down to even, towards the start of the axis and the rest towards the end,
//!    then shifted, if it sticks out, to lie inside the button area.
//! 3. The rectangle is extended to cover the grown part. It keeps everything it covered,
//!    so a strip against the frame edge grows inwards and still reaches the edge.
//!
//! Every edge stays even, and the result lies inside the picture. Only the rectangle
//! shown on the disc changes: the game's rectangle in the IR, and the arrow-key layout
//! worked out from it, stay as they are. A grown button may come to overlap another;
//! the highlight overlay handles overlapping buttons.

use ld_ir::{FrameSize, SourceRect, SourceSize, VideoStandard};
use serde::Serialize;
use thiserror::Error;

/// A rectangle in output pixels. `left` and `top` are inside it; `right` and `bottom`
/// are just outside. Every edge is even.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
pub struct OutputRect {
    /// The left edge.
    pub left: u32,
    /// The top edge.
    pub top: u32,
    /// The right edge.
    pub right: u32,
    /// The bottom edge.
    pub bottom: u32,
}

impl OutputRect {
    /// The width in pixels.
    pub const fn width(&self) -> u32 {
        self.right - self.left
    }

    /// The height in pixels.
    pub const fn height(&self) -> u32 {
        self.bottom - self.top
    }

    /// Whether `other` lies entirely inside this rectangle.
    pub const fn contains(&self, other: &OutputRect) -> bool {
        self.left <= other.left
            && self.top <= other.top
            && other.right <= self.right
            && other.bottom <= self.bottom
    }
}

/// A source size that cannot be mapped.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
#[error("cannot map a {width}×{height} source picture: it has no pixels")]
pub struct EmptySource {
    /// The width.
    pub width: u32,
    /// The height.
    pub height: u32,
}

/// How a source picture of one size is placed in the output frame of one standard.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FrameGeometry {
    standard: VideoStandard,
    source: SourceSize,
    frame: FrameSize,
    picture: OutputRect,
}

impl FrameGeometry {
    /// The geometry for a source picture of `source` pixels in the frame of `standard`.
    pub fn new(source: SourceSize, standard: VideoStandard) -> Result<Self, EmptySource> {
        if source.width == 0 || source.height == 0 {
            return Err(EmptySource {
                width: source.width,
                height: source.height,
            });
        }
        let frame = standard.frame_size();
        let par = standard.pixel_aspect();
        let (sw, sh) = (u64::from(source.width), u64::from(source.height));
        let (fw, fh) = (u64::from(frame.width), u64::from(frame.height));
        let (pn, pd) = (u64::from(par.num), u64::from(par.den));

        // The largest scale s (display units per source pixel, an output line being one
        // unit) that fits: s <= fw * par / sw and s <= fh / sh.
        let width_limited = fw * pn * sh <= fh * pd * sw;
        let (pw, ph) = if width_limited {
            // s = fw * par / sw; height = sh * s.
            (fw, nearest_multiple_of_4(sh * fw * pn, pd * sw, fh))
        } else {
            // s = fh / sh; width = sw * s / par.
            (nearest_multiple_of_4(sw * fh * pd, pn * sh, fw), fh)
        };
        let left = (fw - pw) / 2;
        let top = (fh - ph) / 2;
        let picture = OutputRect {
            left: to_u32(left),
            top: to_u32(top),
            right: to_u32(left + pw),
            bottom: to_u32(top + ph),
        };
        Ok(FrameGeometry {
            standard,
            source,
            frame,
            picture,
        })
    }

    /// The video standard.
    pub const fn standard(&self) -> VideoStandard {
        self.standard
    }

    /// The source picture size.
    pub const fn source(&self) -> SourceSize {
        self.source
    }

    /// The output frame size.
    pub const fn frame(&self) -> FrameSize {
        self.frame
    }

    /// Where the scaled picture lies in the frame; everything outside it is bars.
    pub const fn picture(&self) -> OutputRect {
        self.picture
    }

    /// `rect` clamped to the source frame, or `None` if nothing of it is inside.
    pub fn clamp_to_source(&self, rect: SourceRect) -> Option<SourceRect> {
        let w = i64::from(self.source.width);
        let h = i64::from(self.source.height);
        let left = i64::from(rect.left).clamp(0, w);
        let top = i64::from(rect.top).clamp(0, h);
        let right = i64::from(rect.right).clamp(0, w);
        let bottom = i64::from(rect.bottom).clamp(0, h);
        (left < right && top < bottom).then(|| SourceRect {
            left: to_i32(left),
            top: to_i32(top),
            right: to_i32(right),
            bottom: to_i32(bottom),
        })
    }

    /// The output rectangle covering `rect`, or `None` if nothing of it is inside the
    /// source frame. See the module docs for the rounding rules.
    pub fn map_rect(&self, rect: SourceRect) -> Option<OutputRect> {
        let r = self.clamp_to_source(rect)?;
        let (sw, sh) = (u64::from(self.source.width), u64::from(self.source.height));
        let (pw, ph) = (
            u64::from(self.picture.width()),
            u64::from(self.picture.height()),
        );
        let (ox, oy) = (u64::from(self.picture.left), u64::from(self.picture.top));
        // The picture's offsets are even, so rounding the offset-free coordinate to an
        // even number keeps the sum even.
        let x = |v: i32| u64::from(v.unsigned_abs()) * pw;
        let y = |v: i32| u64::from(v.unsigned_abs()) * ph;
        let left = ox + 2 * (x(r.left) / (2 * sw));
        let top = oy + 2 * (y(r.top) / (2 * sh));
        let right = ox + 2 * x(r.right).div_ceil(2 * sw);
        let bottom = oy + 2 * y(r.bottom).div_ceil(2 * sh);
        let (fw, fh) = (u64::from(self.frame.width), u64::from(self.frame.height));
        Some(OutputRect {
            left: to_u32(left.min(fw)),
            top: to_u32(top.min(fh)),
            right: to_u32(right.min(fw)),
            bottom: to_u32(bottom.min(fh)),
        })
    }

    /// Where buttons should be seen: the [`action_safe`] area of the frame within the
    /// picture.
    pub fn button_area(&self) -> OutputRect {
        let safe = action_safe(self.frame);
        let p = self.picture;
        // Both are centred in the frame, so they always overlap.
        OutputRect {
            left: safe.left.max(p.left),
            top: safe.top.max(p.top),
            right: safe.right.min(p.right),
            bottom: safe.bottom.min(p.bottom),
        }
    }

    /// The rectangle a button covering `rect` gets on the disc: [`Self::map_rect`],
    /// grown where needed so that at least [`MIN_BUTTON_SIDE`] pixels of its width and
    /// height lie inside the [`Self::button_area`]. `None` if nothing of `rect` is inside
    /// the source frame. See the module docs.
    pub fn button_rect(&self, rect: SourceRect) -> Option<OutputRect> {
        let m = self.map_rect(rect)?;
        let area = self.button_area();
        let (left, right) = fit_axis(m.left, m.right, area.left, area.right);
        let (top, bottom) = fit_axis(m.top, m.bottom, area.top, area.bottom);
        Some(OutputRect {
            left,
            top,
            right,
            bottom,
        })
    }
}

/// The least width and height, in output pixels, of the part of a button inside the
/// button area: the outline of the highlight overlay on both sides and a glyph with its
/// halo (2 × 6 + 20).
pub const MIN_BUTTON_SIDE: u32 = 32;

/// The action-safe area of `frame`: 5 % of the width and height off each side, rounded
/// inward to even.
pub const fn action_safe(frame: FrameSize) -> OutputRect {
    // 5 % rounded up to even is 2 × ⌈extent / 40⌉.
    let x = 2 * frame.width.div_ceil(40);
    let y = 2 * frame.height.div_ceil(40);
    OutputRect {
        left: x,
        top: y,
        right: frame.width - x,
        bottom: frame.height - y,
    }
}

/// The interval `start..end` grown, on one axis, so that at least [`MIN_BUTTON_SIDE`]
/// of it (or all of `lo..hi`, if that is shorter) lies inside `lo..hi`. All values are
/// even and `start..end` and `lo..hi` are not empty.
fn fit_axis(start: u32, end: u32, lo: u32, hi: u32) -> (u32, u32) {
    let need = MIN_BUTTON_SIDE.min(hi - lo);
    let (inside_start, inside_end) = (start.clamp(lo, hi), end.clamp(lo, hi));
    let shortfall = need.saturating_sub(inside_end - inside_start);
    if shortfall == 0 {
        return (start, end);
    }
    let grown_start = inside_start
        .saturating_sub(shortfall / 4 * 2)
        .clamp(lo, hi - need);
    (start.min(grown_start), end.max(grown_start + need))
}

/// `num / den` rounded to the nearest multiple of 4, ties down, and kept within
/// `4..=max`. `max` is a multiple of 4.
fn nearest_multiple_of_4(num: u64, den: u64, max: u64) -> u64 {
    let step = 4 * den;
    let quotient = num / step;
    let remainder = num % step;
    let rounded = if 2 * remainder > step {
        quotient + 1
    } else {
        quotient
    };
    (4 * rounded).clamp(4, max)
}

fn to_u32(v: u64) -> u32 {
    u32::try_from(v).expect("output coordinates fit the frame")
}

fn to_i32(v: i64) -> i32 {
    i32::try_from(v).expect("clamped coordinates fit the source")
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn size(width: u32, height: u32) -> SourceSize {
        SourceSize { width, height }
    }

    const fn src(left: i32, top: i32, right: i32, bottom: i32) -> SourceRect {
        SourceRect {
            left,
            top,
            right,
            bottom,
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

    const SOURCES: [SourceSize; 4] = [
        size(544, 333),
        size(544, 332),
        size(545, 334),
        size(320, 240),
    ];

    fn geometries() -> Vec<FrameGeometry> {
        VideoStandard::ALL
            .into_iter()
            .flat_map(|standard| {
                SOURCES
                    .into_iter()
                    .map(move |s| FrameGeometry::new(s, standard).unwrap())
            })
            .collect()
    }

    #[test]
    fn output_geometry_table() {
        use VideoStandard::{Ntsc, Pal};
        // Source, standard, frame (w, h), picture rect.
        let table = [
            (size(544, 333), Pal, (720, 576), out(0, 48, 720, 528)),
            (size(544, 332), Pal, (720, 576), out(0, 48, 720, 528)),
            (size(545, 334), Pal, (720, 576), out(0, 46, 720, 530)),
            (size(544, 333), Ntsc, (720, 480), out(0, 40, 720, 440)),
            (size(544, 332), Ntsc, (720, 480), out(0, 40, 720, 440)),
            (size(545, 334), Ntsc, (720, 480), out(0, 40, 720, 440)),
            (size(320, 240), Pal, (720, 576), out(8, 0, 712, 576)),
            (size(320, 240), Ntsc, (720, 480), out(8, 0, 712, 480)),
        ];
        for (source, standard, (fw, fh), picture) in table {
            let g = FrameGeometry::new(source, standard).unwrap();
            assert_eq!(
                (g.frame().width, g.frame().height),
                (fw, fh),
                "{source:?} {standard}"
            );
            assert_eq!(g.picture(), picture, "{source:?} {standard}");
            assert_eq!(g.standard(), standard);
            assert_eq!(g.source(), source);
        }
    }

    #[test]
    fn empty_source_is_an_error() {
        assert_eq!(
            FrameGeometry::new(size(0, 333), VideoStandard::Pal),
            Err(EmptySource {
                width: 0,
                height: 333
            })
        );
        assert!(FrameGeometry::new(size(544, 0), VideoStandard::Ntsc).is_err());
    }

    #[test]
    fn picture_edges_are_even() {
        for g in geometries() {
            let p = g.picture();
            for edge in [p.left, p.top, p.right, p.bottom] {
                assert_eq!(edge % 2, 0, "{g:?}");
            }
        }
    }

    #[test]
    fn whole_source_maps_to_the_picture() {
        for g in geometries() {
            let s = g.source();
            let whole = src(0, 0, to_i32(s.width.into()), to_i32(s.height.into()));
            assert_eq!(g.map_rect(whole), Some(g.picture()), "{g:?}");
            assert_eq!(
                g.map_rect(src(-32000, -32000, 32000, 32000)),
                Some(g.picture())
            );
        }
    }

    #[test]
    fn known_rects() {
        let pal = FrameGeometry::new(size(544, 333), VideoStandard::Pal).unwrap();
        // x * 720/544, y * 480/333 + 48, rounded outward to even.
        // 100 -> 132.35 -> 132; 50 -> 120.07 -> 120; 200 -> 264.7 -> 266; 80 -> 163.3 -> 164.
        assert_eq!(
            pal.map_rect(src(100, 50, 200, 80)),
            Some(out(132, 120, 266, 164))
        );
        // Overshooting the right and bottom edges is clipped to the picture.
        assert_eq!(
            pal.map_rect(src(500, 300, 592, 381)),
            Some(out(660, 480, 720, 528))
        );
        // An edge at -1 is clipped to the picture's top-left corner.
        assert_eq!(pal.map_rect(src(-1, -1, 10, 10)), Some(out(0, 48, 14, 64)));
    }

    #[test]
    fn rects_outside_the_source_or_empty_map_to_none() {
        let g = FrameGeometry::new(size(544, 333), VideoStandard::Ntsc).unwrap();
        assert_eq!(g.map_rect(src(544, 0, 600, 100)), None);
        assert_eq!(g.map_rect(src(0, 333, 100, 3332)), None);
        assert_eq!(g.map_rect(src(-100, -100, 0, 50)), None);
        assert_eq!(g.map_rect(src(10, 10, 10, 20)), None);
        assert_eq!(g.map_rect(src(20, 10, 10, 20)), None);
        assert_eq!(g.map_rect(src(-32000, -32000, -31000, -31000)), None);
    }

    /// Edge values to sweep: around and outside the source edges, the extremes seen in
    /// the game data, and a spread across the inside.
    fn edges(extent: u32) -> Vec<i32> {
        let e = to_i32(extent.into());
        let mut v = vec![
            -32000,
            -10000,
            -1,
            0,
            1,
            2,
            3,
            e - 2,
            e - 1,
            e,
            e + 1,
            e + 48,
            3332,
            32000,
        ];
        v.extend((5..e).step_by(23));
        v.sort_unstable();
        v.dedup();
        v
    }

    /// Every rectangle whose edges come from [`edges`].
    fn rects(g: &FrameGeometry) -> Vec<SourceRect> {
        let xs = edges(g.source().width);
        let ys = edges(g.source().height);
        let mut all = Vec::new();
        for &left in &xs {
            for &right in &xs {
                for &top in &ys {
                    for &bottom in &ys {
                        all.push(src(left, top, right, bottom));
                    }
                }
            }
        }
        all
    }

    /// The exact scaled rectangle, as numerators over the common denominators
    /// (source width, source height): `(left, top, right, bottom)`.
    fn exact(g: &FrameGeometry, r: SourceRect) -> (u64, u64, u64, u64) {
        let (sw, sh) = (u64::from(g.source().width), u64::from(g.source().height));
        let p = g.picture();
        let (pw, ph) = (u64::from(p.width()), u64::from(p.height()));
        let x = |v: i32| u64::from(p.left) * sw + u64::try_from(v).unwrap() * pw;
        let y = |v: i32| u64::from(p.top) * sh + u64::try_from(v).unwrap() * ph;
        (x(r.left), y(r.top), x(r.right), y(r.bottom))
    }

    #[test]
    fn property_mapped_rects_lie_inside_the_frame_and_picture() {
        for g in geometries() {
            let frame = out(0, 0, g.frame().width, g.frame().height);
            for r in rects(&g) {
                if let Some(m) = g.map_rect(r) {
                    assert!(frame.contains(&m), "{g:?} {r:?} -> {m:?}");
                    assert!(g.picture().contains(&m), "{g:?} {r:?} -> {m:?}");
                    assert!(m.left < m.right && m.top < m.bottom, "{r:?} -> {m:?}");
                    for edge in [m.left, m.top, m.right, m.bottom] {
                        assert_eq!(edge % 2, 0, "{r:?} -> {m:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn property_mapped_rects_contain_the_scaled_source_rect() {
        for g in geometries() {
            let (sw, sh) = (u64::from(g.source().width), u64::from(g.source().height));
            for r in rects(&g) {
                let clamped = g.clamp_to_source(r);
                assert_eq!(clamped.is_some(), g.map_rect(r).is_some(), "{r:?}");
                let (Some(c), Some(m)) = (clamped, g.map_rect(r)) else {
                    continue;
                };
                let (l, t, rt, b) = exact(&g, c);
                assert!(u64::from(m.left) * sw <= l, "{g:?} {r:?} -> {m:?}");
                assert!(u64::from(m.top) * sh <= t, "{g:?} {r:?} -> {m:?}");
                assert!(rt <= u64::from(m.right) * sw, "{g:?} {r:?} -> {m:?}");
                assert!(b <= u64::from(m.bottom) * sh, "{g:?} {r:?} -> {m:?}");
                // Outward rounding to even grows each edge by less than 2 pixels.
                assert!(l < (u64::from(m.left) + 2) * sw, "{r:?} -> {m:?}");
                assert!(t < (u64::from(m.top) + 2) * sh, "{r:?} -> {m:?}");
                assert!((u64::from(m.right) - 2) * sw < rt, "{r:?} -> {m:?}");
                assert!((u64::from(m.bottom) - 2) * sh < b, "{r:?} -> {m:?}");
            }
        }
    }

    #[test]
    fn action_safe_areas() {
        let pal = VideoStandard::Pal.frame_size();
        let ntsc = VideoStandard::Ntsc.frame_size();
        assert_eq!(action_safe(pal), out(36, 30, 684, 546));
        assert_eq!(action_safe(ntsc), out(36, 24, 684, 456));
        // The button area is also kept inside the picture.
        let g = FrameGeometry::new(size(544, 333), VideoStandard::Pal).unwrap();
        assert_eq!(g.button_area(), out(36, 48, 684, 528));
        let g = FrameGeometry::new(size(320, 240), VideoStandard::Ntsc).unwrap();
        assert_eq!(g.button_area(), out(36, 24, 684, 456));
    }

    #[test]
    fn known_button_rects() {
        let pal = FrameGeometry::new(size(544, 333), VideoStandard::Pal).unwrap();
        // A full-height strip against the left edge: 0..40 has 4 columns inside 36..684,
        // so it grows to 36 + 32 = 68 and keeps reaching the edge.
        assert_eq!(pal.map_rect(src(0, 0, 30, 333)), Some(out(0, 48, 40, 528)));
        assert_eq!(
            pal.button_rect(src(0, 0, 30, 333)),
            Some(out(0, 48, 68, 528))
        );
        // The same against the right edge grows to 684 - 32 = 652.
        assert_eq!(
            pal.map_rect(src(514, 0, 544, 333)),
            Some(out(680, 48, 720, 528))
        );
        assert_eq!(
            pal.button_rect(src(514, 0, 544, 333)),
            Some(out(652, 48, 720, 528))
        );
        // Wholly outside the action-safe area: the nearest 32 columns inside are added.
        assert_eq!(pal.map_rect(src(0, 0, 10, 333)), Some(out(0, 48, 14, 528)));
        assert_eq!(
            pal.button_rect(src(0, 0, 10, 333)),
            Some(out(0, 48, 68, 528))
        );
        // A small button in the middle grows about its middle on both axes: 132..160
        // by 4 (2 before, 2 after), 120..140 by 12 (6 before, 6 after).
        assert_eq!(
            pal.map_rect(src(100, 50, 120, 63)),
            Some(out(132, 120, 160, 140))
        );
        assert_eq!(
            pal.button_rect(src(100, 50, 120, 63)),
            Some(out(130, 114, 162, 146))
        );
        // A small button at the bottom of the picture grows upwards only.
        assert_eq!(
            pal.button_rect(src(100, 330, 200, 333)),
            Some(out(132, 496, 266, 528))
        );
        // Large enough already: unchanged.
        assert_eq!(
            pal.button_rect(src(100, 50, 200, 80)),
            pal.map_rect(src(100, 50, 200, 80))
        );
        assert_eq!(pal.button_rect(src(544, 0, 600, 100)), None);
    }

    #[test]
    fn property_button_rects_cover_the_mapped_rect_and_enough_of_the_button_area() {
        let need = |lo: u32, hi: u32| MIN_BUTTON_SIDE.min(hi - lo);
        let inside =
            |start: u32, end: u32, lo: u32, hi: u32| end.clamp(lo, hi) - start.clamp(lo, hi);
        for g in geometries() {
            let area = g.button_area();
            assert!(g.picture().contains(&area), "{g:?}");
            for r in rects(&g) {
                let (m, b) = match (g.map_rect(r), g.button_rect(r)) {
                    (None, None) => continue,
                    (Some(m), Some(b)) => (m, b),
                    other => panic!("{g:?} {r:?}: {other:?}"),
                };
                assert!(b.contains(&m), "{g:?} {r:?}: {m:?} -> {b:?}");
                assert!(g.picture().contains(&b), "{g:?} {r:?} -> {b:?}");
                for edge in [b.left, b.top, b.right, b.bottom] {
                    assert_eq!(edge % 2, 0, "{r:?} -> {b:?}");
                }
                let (w, h) = (
                    inside(b.left, b.right, area.left, area.right),
                    inside(b.top, b.bottom, area.top, area.bottom),
                );
                assert!(w >= need(area.left, area.right), "{g:?} {r:?} -> {b:?}");
                assert!(h >= need(area.top, area.bottom), "{g:?} {r:?} -> {b:?}");
                // A rectangle with enough inside already is left alone, and a grown
                // one has exactly the minimum inside on the axis it grew on.
                let (mw, mh) = (
                    inside(m.left, m.right, area.left, area.right),
                    inside(m.top, m.bottom, area.top, area.bottom),
                );
                if mw >= need(area.left, area.right) {
                    assert_eq!((b.left, b.right), (m.left, m.right), "{r:?}");
                } else {
                    assert_eq!(w, need(area.left, area.right), "{r:?}");
                }
                if mh >= need(area.top, area.bottom) {
                    assert_eq!((b.top, b.bottom), (m.top, m.bottom), "{r:?}");
                } else {
                    assert_eq!(h, need(area.top, area.bottom), "{r:?}");
                }
            }
        }
    }

    #[test]
    fn property_mapping_is_monotonic() {
        for g in geometries() {
            let all = rects(&g);
            // A rectangle inside another maps inside the other's image.
            for pair in all.windows(2) {
                let (a, b) = (pair[0], pair[1]);
                let grown = src(
                    a.left.min(b.left),
                    a.top.min(b.top),
                    a.right.max(b.right),
                    a.bottom.max(b.bottom),
                );
                for inner in [a, b] {
                    if let Some(mi) = g.map_rect(inner) {
                        let mo = g.map_rect(grown).expect("a larger rect is not empty");
                        assert!(mo.contains(&mi), "{g:?} {inner:?} in {grown:?}");
                    }
                }
            }
            // Each output edge is non-decreasing in its source edge.
            let xs = edges(g.source().width);
            let ys = edges(g.source().height);
            for &x in &xs {
                for &y in &ys {
                    let point = g.map_rect(src(x, y, x.saturating_add(1), y.saturating_add(1)));
                    let next = g.map_rect(src(
                        x.saturating_add(1),
                        y.saturating_add(1),
                        x.saturating_add(2),
                        y.saturating_add(2),
                    ));
                    if let (Some(p), Some(n)) = (point, next) {
                        assert!(p.left <= n.left && p.top <= n.top, "{x},{y}");
                        assert!(p.right <= n.right && p.bottom <= n.bottom, "{x},{y}");
                    }
                }
            }
        }
    }
}
