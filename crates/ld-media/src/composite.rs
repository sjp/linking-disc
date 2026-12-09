//! Compositing a still from a card image and parts of other images drawn over it, as
//! the game draws the parts of a card that depend on its state, and straight lines drawn
//! over it, for what the game draws with lines rather than images.

use image::RgbImage;
use ld_ir::SourceRect;

/// A part of an image drawn over a still.
#[derive(Clone, Copy, Debug)]
pub struct Layer<'a> {
    /// The image the part is taken from.
    pub image: &'a RgbImage,
    /// The part, in the image's pixels, top-down.
    pub source: SourceRect,
    /// Where it goes, in the still's pixels.
    pub at: SourceRect,
}

/// The still `base` with each layer drawn over it in order.
///
/// A layer copies the pixels of its source rectangle to its destination rectangle, from
/// their top-left corners, over the smaller of the two widths and of the two heights,
/// with no scaling. Pixels outside the source image or outside the still are skipped.
pub fn composite(base: &RgbImage, layers: &[Layer<'_>]) -> RgbImage {
    let mut out = base.clone();
    for layer in layers {
        let width = (layer.source.right - layer.source.left).min(layer.at.right - layer.at.left);
        let height = (layer.source.bottom - layer.source.top).min(layer.at.bottom - layer.at.top);
        for dy in 0..height.max(0) {
            for dx in 0..width.max(0) {
                let from = (layer.source.left + dx, layer.source.top + dy);
                let to = (layer.at.left + dx, layer.at.top + dy);
                if let (Some(from), Some(to)) = (inside(layer.image, from), inside(&out, to)) {
                    let pixel = *layer.image.get_pixel(from.0, from.1);
                    out.put_pixel(to.0, to.1, pixel);
                }
            }
        }
    }
    out
}

/// A straight line drawn over a still: every pixel whose centre is less than half the
/// width from the segment between the centres of two pixels. An odd width draws that
/// many pixels across a line along a row or a column.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Line {
    /// One end, in the still's pixels.
    pub from: (i32, i32),
    /// The other end.
    pub to: (i32, i32),
    /// The width, in pixels.
    pub width: u32,
    /// The colour.
    pub colour: [u8; 3],
}

/// Draws each line over `image`, in order. Pixels outside the image are skipped.
///
/// The test is in integers: a pixel is drawn when its squared distance from the segment
/// is less than a quarter of the squared width, so the same lines always draw the same
/// pixels.
pub fn draw_lines(image: &mut RgbImage, lines: &[Line]) {
    for line in lines {
        let (ax, ay) = (i64::from(line.from.0), i64::from(line.from.1));
        let (bx, by) = (i64::from(line.to.0), i64::from(line.to.1));
        let reach = i64::from(line.width / 2 + 1);
        let (dx, dy) = (bx - ax, by - ay);
        let length2 = dx * dx + dy * dy;
        // Compared as 4 × distance² < width², scaled by length² to stay in integers.
        let width2 = i64::from(line.width) * i64::from(line.width);
        for y in ay.min(by) - reach..=ay.max(by) + reach {
            for x in ax.min(bx) - reach..=ax.max(bx) + reach {
                let (px, py) = (x - ax, y - ay);
                let along = px * dx + py * dy;
                let near = if length2 == 0 || along <= 0 {
                    4 * (px * px + py * py) < width2
                } else if along >= length2 {
                    let (qx, qy) = (x - bx, y - by);
                    4 * (qx * qx + qy * qy) < width2
                } else {
                    let cross = px * dy - py * dx;
                    4 * cross * cross < width2 * length2
                };
                if !near {
                    continue;
                }
                let (Ok(x), Ok(y)) = (u32::try_from(x), u32::try_from(y)) else {
                    continue;
                };
                if x < image.width() && y < image.height() {
                    image.put_pixel(x, y, image::Rgb(line.colour));
                }
            }
        }
    }
}

/// The point as unsigned coordinates, if it is inside the image.
fn inside(image: &RgbImage, (x, y): (i32, i32)) -> Option<(u32, u32)> {
    let (x, y) = (u32::try_from(x).ok()?, u32::try_from(y).ok()?);
    (x < image.width() && y < image.height()).then_some((x, y))
}

#[cfg(test)]
mod tests {
    use image::Rgb;

    use super::*;

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> SourceRect {
        SourceRect {
            left,
            top,
            right,
            bottom,
        }
    }

    /// A `width` × `height` image whose pixel (x, y) is (x, y, seed).
    fn ramp(width: u32, height: u32, seed: u8) -> RgbImage {
        RgbImage::from_fn(width, height, |x, y| Rgb([x as u8, y as u8, seed]))
    }

    #[test]
    fn no_layers_leaves_the_base() {
        let base = ramp(4, 3, 9);
        assert_eq!(composite(&base, &[]), base);
    }

    #[test]
    fn a_layer_copies_its_source_to_its_destination() {
        let base = ramp(6, 5, 0);
        let part = ramp(4, 4, 1);
        let out = composite(
            &base,
            &[Layer {
                image: &part,
                source: rect(1, 2, 3, 4),
                at: rect(3, 0, 5, 2),
            }],
        );
        for (x, y, pixel) in out.enumerate_pixels() {
            let expected = if (3..5).contains(&x) && y < 2 {
                Rgb([x as u8 - 2, y as u8 + 2, 1])
            } else {
                Rgb([x as u8, y as u8, 0])
            };
            assert_eq!(*pixel, expected, "({x}, {y})");
        }
    }

    #[test]
    fn the_smaller_size_wins_and_edges_clip() {
        let base = ramp(4, 4, 0);
        let part = ramp(3, 3, 1);
        let out = composite(
            &base,
            &[
                // Source 3 × 3, destination 1 × 2: one column of two pixels.
                Layer {
                    image: &part,
                    source: rect(0, 0, 3, 3),
                    at: rect(0, 0, 1, 2),
                },
                // Hangs off the bottom right of the still and of the source.
                Layer {
                    image: &part,
                    source: rect(2, 2, 5, 5),
                    at: rect(3, 3, 6, 6),
                },
            ],
        );
        assert_eq!(*out.get_pixel(0, 0), Rgb([0, 0, 1]));
        assert_eq!(*out.get_pixel(0, 1), Rgb([0, 1, 1]));
        assert_eq!(*out.get_pixel(1, 0), Rgb([1, 0, 0]));
        assert_eq!(*out.get_pixel(0, 2), Rgb([0, 2, 0]));
        assert_eq!(*out.get_pixel(3, 3), Rgb([2, 2, 1]));
        assert_eq!(*out.get_pixel(2, 3), Rgb([2, 3, 0]));
    }

    /// The pixels of a `width` × `height` image that lines drawn over black turn red.
    fn drawn(width: u32, height: u32, lines: &[Line]) -> Vec<(u32, u32)> {
        let mut image = RgbImage::new(width, height);
        draw_lines(&mut image, lines);
        image
            .enumerate_pixels()
            .filter(|(_, _, p)| p.0 != [0, 0, 0])
            .map(|(x, y, _)| (x, y))
            .collect()
    }

    fn line(from: (i32, i32), to: (i32, i32), width: u32) -> Line {
        Line {
            from,
            to,
            width,
            colour: [255, 0, 0],
        }
    }

    #[test]
    fn a_one_pixel_line_draws_its_pixels_only() {
        // Across, down and diagonally.
        assert_eq!(
            drawn(5, 3, &[line((1, 1), (3, 1), 1)]),
            [(1, 1), (2, 1), (3, 1)]
        );
        assert_eq!(
            drawn(3, 4, &[line((1, 0), (1, 2), 1)]),
            [(1, 0), (1, 1), (1, 2)]
        );
        assert_eq!(
            drawn(4, 4, &[line((0, 0), (3, 3), 1)]),
            [(0, 0), (1, 1), (2, 2), (3, 3)]
        );
    }

    #[test]
    fn a_wider_line_is_thicker_and_clips_at_the_edges() {
        // Three wide along the top edge: the row below is drawn, the row above is off
        // the image.
        let pixels = drawn(4, 4, &[line((0, 0), (3, 0), 3)]);
        assert_eq!(
            pixels,
            [
                (0, 0),
                (1, 0),
                (2, 0),
                (3, 0),
                (0, 1),
                (1, 1),
                (2, 1),
                (3, 1)
            ]
        );
        // A point is a disc: three wide, its eight neighbours too; five wide, not the
        // corners of the 5 × 5 square around it.
        assert_eq!(drawn(3, 3, &[line((1, 1), (1, 1), 3)]).len(), 9);
        let disc = drawn(5, 5, &[line((2, 2), (2, 2), 5)]);
        assert_eq!(disc.len(), 21);
        assert!(!disc.contains(&(0, 0)) && disc.contains(&(1, 0)));
    }
}
