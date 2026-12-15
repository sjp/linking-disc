//! Finding where a movie's picture sits on a card's still.
//!
//! [`locate`] tries every place the picture fits inside the still and keeps the one
//! where the two are most alike by a [`Metric`]. To be quick it first compares both
//! scaled down by a whole factor, keeps the best few places, and compares the pictures
//! in full only around those. Scores are 0 where the picture is exactly the still's
//! pixels and grow as they differ.

use std::collections::BTreeSet;

use image::RgbImage;

/// How alike a picture and a part of a still are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Metric {
    /// The mean absolute difference per channel, 0 to 255: a few units where a lossy
    /// codec has changed the pixels.
    Difference,
    /// 100 times one less the correlation of the channels' values, 0 to 200: 0 where
    /// one is the other made lighter or darker, or of more or less contrast; 100 where
    /// they are unrelated. For movies whose light differs from the still's.
    Correlation,
}

/// Where a picture fits a still best, and how well.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    /// The picture's left edge on the still, in the still's pixels.
    pub left: u32,
    /// The picture's top edge on the still.
    pub top: u32,
    /// The score by the metric used.
    pub score: f64,
}

/// The best place for a picture on a still, and the best place that is not near it,
/// which tells how clearly the best one stands out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Located {
    /// The best place.
    pub best: Placement,
    /// The best place more than [`NEAR`] pixels from it, among those compared in full.
    pub runner_up: Option<Placement>,
}

/// How far apart, in pixels on either axis, two places must be to count as different.
pub const NEAR: u32 = 8;

/// How many of the best places of the scaled-down comparison are compared in full.
const CANDIDATES: usize = 24;

/// Finds where `picture` fits on `still` best by `metric`, or `None` if it is larger
/// than the still on either axis or has no pixels.
pub fn locate(still: &RgbImage, picture: &RgbImage, metric: Metric) -> Option<Located> {
    let (pw, ph) = picture.dimensions();
    let (sw, sh) = still.dimensions();
    if pw == 0 || ph == 0 || pw > sw || ph > sh {
        return None;
    }
    let factor = match pw.min(ph) {
        48.. => 4,
        16.. => 2,
        _ => 1,
    };
    let small_still = Plane::shrink(still, factor);
    let small_picture = Plane::shrink(picture, factor);
    let coarse = small_still.best_places(&small_picture, metric, CANDIDATES);

    let full_still = Plane::shrink(still, 1);
    let full_picture = Plane::shrink(picture, 1);
    let mut scored: Vec<Placement> = Vec::new();
    let mut seen = BTreeSet::new();
    for (x, y) in coarse {
        let (cx, cy) = (x * factor, y * factor);
        for top in cy.saturating_sub(factor)..=(cy + factor).min(sh - ph) {
            for left in cx.saturating_sub(factor)..=(cx + factor).min(sw - pw) {
                if seen.insert((left, top)) {
                    let score = full_still.score(&full_picture, left, top, metric, f64::MAX);
                    scored.push(Placement { left, top, score });
                }
            }
        }
    }
    scored.sort_by(|a, b| {
        a.score
            .total_cmp(&b.score)
            .then((a.top, a.left).cmp(&(b.top, b.left)))
    });
    let best = *scored.first()?;
    let runner_up = scored
        .iter()
        .find(|p| p.left.abs_diff(best.left) > NEAR || p.top.abs_diff(best.top) > NEAR)
        .copied();
    Some(Located { best, runner_up })
}

/// The score by `metric` of `picture` on the part of `still` at `left`, `top`, or
/// `None` if the picture does not fit there.
pub fn score_at(
    still: &RgbImage,
    picture: &RgbImage,
    left: i64,
    top: i64,
    metric: Metric,
) -> Option<f64> {
    let (pw, ph) = picture.dimensions();
    let left = u32::try_from(left).ok()?;
    let top = u32::try_from(top).ok()?;
    if pw == 0 || ph == 0 || left + pw > still.width() || top + ph > still.height() {
        return None;
    }
    let plane = Plane::shrink(still, 1);
    Some(plane.score(&Plane::shrink(picture, 1), left, top, metric, f64::MAX))
}

/// A picture's three channels as numbers, perhaps scaled down by averaging blocks.
struct Plane {
    width: u32,
    height: u32,
    /// Three numbers per pixel, row by row.
    values: Vec<u16>,
}

impl Plane {
    /// `image` scaled down by `factor` on both axes, each pixel the mean of its block;
    /// a part block at the right or bottom edge is dropped.
    fn shrink(image: &RgbImage, factor: u32) -> Plane {
        let width = image.width() / factor;
        let height = image.height() / factor;
        let mut values = Vec::with_capacity(width as usize * height as usize * 3);
        let area = u32::pow(factor, 2);
        for y in 0..height {
            for x in 0..width {
                let mut sum = [0u32; 3];
                for dy in 0..factor {
                    for dx in 0..factor {
                        let p = image.get_pixel(x * factor + dx, y * factor + dy);
                        for (s, c) in sum.iter_mut().zip(p.0) {
                            *s += u32::from(c);
                        }
                    }
                }
                values.extend(sum.map(|s| u16::try_from(s / area).expect("a mean of bytes")));
            }
        }
        Plane {
            width,
            height,
            values,
        }
    }

    /// The rows of this plane's part at `left`, `top` beside those of `picture`.
    fn rows<'a>(
        &'a self,
        picture: &'a Plane,
        left: u32,
        top: u32,
    ) -> impl Iterator<Item = (&'a [u16], &'a [u16])> {
        let row = picture.width as usize * 3;
        (0..picture.height as usize).map(move |y| {
            let start = ((top as usize + y) * self.width as usize + left as usize) * 3;
            (
                &self.values[start..start + row],
                &picture.values[y * row..(y + 1) * row],
            )
        })
    }

    /// The score by `metric` of `picture` on this plane's part at `left`, `top`. For
    /// [`Metric::Difference`] it stops counting once the score is past `limit`.
    fn score(&self, picture: &Plane, left: u32, top: u32, metric: Metric, limit: f64) -> f64 {
        let n = picture.values.len() as f64;
        match metric {
            Metric::Difference => {
                let limit = limit * n;
                let mut sum = 0u64;
                for (ours, theirs) in self.rows(picture, left, top) {
                    sum += ours
                        .iter()
                        .zip(theirs)
                        .map(|(&a, &b)| u64::from(a.abs_diff(b)))
                        .sum::<u64>();
                    if sum as f64 > limit {
                        break;
                    }
                }
                sum as f64 / n
            }
            Metric::Correlation => {
                let (mut sa, mut sb, mut saa, mut sbb, mut sab) = (0u64, 0u64, 0u64, 0u64, 0u64);
                for (ours, theirs) in self.rows(picture, left, top) {
                    for (&a, &b) in ours.iter().zip(theirs) {
                        let (a, b) = (u64::from(a), u64::from(b));
                        sa += a;
                        sb += b;
                        saa += a * a;
                        sbb += b * b;
                        sab += a * b;
                    }
                }
                let (sa, sb) = (sa as f64, sb as f64);
                let cov = sab as f64 - sa * sb / n;
                let va = saa as f64 - sa * sa / n;
                let vb = sbb as f64 - sb * sb / n;
                if va <= 0.0 || vb <= 0.0 {
                    return 100.0;
                }
                100.0 * (1.0 - cov / (va * vb).sqrt())
            }
        }
    }

    /// The `count` places where `picture` is most like this plane by `metric`, best
    /// first.
    fn best_places(&self, picture: &Plane, metric: Metric, count: usize) -> Vec<(u32, u32)> {
        if picture.width > self.width || picture.height > self.height {
            return Vec::new();
        }
        let mut best: Vec<(f64, u32, u32)> = Vec::with_capacity(count + 1);
        for top in 0..=self.height - picture.height {
            for left in 0..=self.width - picture.width {
                let limit = if best.len() < count {
                    f64::MAX
                } else {
                    best[count - 1].0
                };
                let score = self.score(picture, left, top, metric, limit);
                if score < limit {
                    let at = best.partition_point(|&(s, ..)| s <= score);
                    best.insert(at, (score, left, top));
                    best.truncate(count);
                }
            }
        }
        best.into_iter().map(|(_, left, top)| (left, top)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgb;

    /// A still whose every pixel differs from its neighbours.
    fn noise(width: u32, height: u32) -> RgbImage {
        let mut state = 12345u32;
        RgbImage::from_fn(width, height, |_, _| {
            let mut next = || {
                state = state.wrapping_mul(1_103_515_245).wrapping_add(12345);
                (state >> 16) as u8
            };
            Rgb([next(), next(), next()])
        })
    }

    fn crop(image: &RgbImage, left: u32, top: u32, width: u32, height: u32) -> RgbImage {
        image::imageops::crop_imm(image, left, top, width, height).to_image()
    }

    #[test]
    fn a_part_of_the_still_is_found_where_it_was_taken() {
        let still = noise(200, 120);
        for (left, top, width, height) in [(37, 21, 60, 50), (0, 0, 20, 18), (190, 110, 10, 10)] {
            let found = locate(
                &still,
                &crop(&still, left, top, width, height),
                Metric::Difference,
            )
            .unwrap();
            assert_eq!((found.best.left, found.best.top), (left, top));
            assert_eq!(found.best.score, 0.0);
            assert!(found.runner_up.unwrap().score > 50.0);
            let picture = crop(&still, left, top, width, height);
            assert_eq!(
                score_at(
                    &still,
                    &picture,
                    left.into(),
                    top.into(),
                    Metric::Difference
                ),
                Some(0.0)
            );
            assert_eq!(score_at(&still, &picture, -1, 0, Metric::Difference), None);
        }
    }

    #[test]
    fn a_changed_part_is_still_found() {
        let still = noise(160, 100);
        let mut picture = crop(&still, 51, 33, 64, 48);
        for p in picture.pixels_mut() {
            p.0 = p.0.map(|c| c.saturating_add(6));
        }
        let found = locate(&still, &picture, Metric::Difference).unwrap();
        assert_eq!((found.best.left, found.best.top), (51, 33));
        assert!(found.best.score <= 6.0);
    }

    #[test]
    fn a_darker_part_is_found_by_correlation() {
        let still = noise(160, 100);
        let mut picture = crop(&still, 23, 41, 50, 40);
        for p in picture.pixels_mut() {
            p.0 = p.0.map(|c| c / 3 + 10);
        }
        let found = locate(&still, &picture, Metric::Correlation).unwrap();
        assert_eq!((found.best.left, found.best.top), (23, 41));
        assert!(found.best.score < 1.0);
        assert!(found.runner_up.unwrap().score > 50.0);
    }

    #[test]
    fn a_picture_larger_than_the_still_has_no_place() {
        let still = noise(40, 30);
        assert_eq!(locate(&still, &noise(41, 10), Metric::Difference), None);
        assert_eq!(locate(&still, &noise(10, 31), Metric::Difference), None);
        assert_eq!(
            locate(&still, &RgbImage::new(0, 0), Metric::Correlation),
            None
        );
    }
}
