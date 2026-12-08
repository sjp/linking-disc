//! The output video standard and the values derived from it.

use std::fmt;
use std::str::FromStr;

use thiserror::Error;

/// A positive rational number, kept unreduced as given.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Rational {
    /// The numerator.
    pub num: u32,
    /// The denominator.
    pub den: u32,
}

impl Rational {
    /// `num / den`.
    pub const fn new(num: u32, den: u32) -> Self {
        Rational { num, den }
    }
}

impl fmt::Display for Rational {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.num, self.den)
    }
}

/// A frame size in pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FrameSize {
    /// The width.
    pub width: u32,
    /// The height.
    pub height: u32,
}

/// The output video standard. PAL is the default; NTSC is a single switch away.
///
/// Every resolution, frame rate and aspect of the output is derived from this type and
/// passed down; no other code hard-codes them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum VideoStandard {
    /// 625-line PAL.
    #[default]
    Pal,
    /// 525-line NTSC.
    Ntsc,
}

impl VideoStandard {
    /// Every standard, in a fixed order.
    pub const ALL: [VideoStandard; 2] = [VideoStandard::Pal, VideoStandard::Ntsc];

    /// The lower-case name, as used on the command line and in cache keys.
    pub const fn name(self) -> &'static str {
        match self {
            VideoStandard::Pal => "pal",
            VideoStandard::Ntsc => "ntsc",
        }
    }

    /// The frame size of the DVD video.
    pub const fn frame_size(self) -> FrameSize {
        match self {
            VideoStandard::Pal => FrameSize {
                width: 720,
                height: 576,
            },
            VideoStandard::Ntsc => FrameSize {
                width: 720,
                height: 480,
            },
        }
    }

    /// The frame rate in frames per second.
    pub const fn frame_rate(self) -> Rational {
        match self {
            VideoStandard::Pal => Rational::new(25, 1),
            VideoStandard::Ntsc => Rational::new(30000, 1001),
        }
    }

    /// The pixel aspect ratio (width : height of one pixel) of a 4:3 frame, per
    /// ITU-R BT.601.
    pub const fn pixel_aspect(self) -> Rational {
        match self {
            VideoStandard::Pal => Rational::new(59, 54),
            VideoStandard::Ntsc => Rational::new(10, 11),
        }
    }

    /// The highest video bitrate allowed, in bits per second.
    pub const fn max_video_bitrate(self) -> u32 {
        9_800_000
    }
}

impl fmt::Display for VideoStandard {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// A video standard name that is neither `pal` nor `ntsc`.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
#[error("unknown video standard {0:?} (expected pal or ntsc)")]
pub struct ParseStandardError(pub String);

impl FromStr for VideoStandard {
    type Err = ParseStandardError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        VideoStandard::ALL
            .into_iter()
            .find(|v| v.name() == s)
            .ok_or_else(|| ParseStandardError(s.to_owned()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pal_is_the_default() {
        assert_eq!(VideoStandard::default(), VideoStandard::Pal);
    }

    #[test]
    fn pal_values() {
        let pal = VideoStandard::Pal;
        assert_eq!(
            pal.frame_size(),
            FrameSize {
                width: 720,
                height: 576
            }
        );
        assert_eq!(pal.frame_rate(), Rational::new(25, 1));
        assert_eq!(pal.pixel_aspect(), Rational::new(59, 54));
        assert_eq!(pal.max_video_bitrate(), 9_800_000);
    }

    #[test]
    fn ntsc_values() {
        let ntsc = VideoStandard::Ntsc;
        assert_eq!(
            ntsc.frame_size(),
            FrameSize {
                width: 720,
                height: 480
            }
        );
        assert_eq!(ntsc.frame_rate(), Rational::new(30000, 1001));
        assert_eq!(ntsc.pixel_aspect(), Rational::new(10, 11));
        assert_eq!(ntsc.max_video_bitrate(), 9_800_000);
    }

    #[test]
    fn names_round_trip() {
        for standard in VideoStandard::ALL {
            assert_eq!(standard.to_string().parse(), Ok(standard));
        }
        assert_eq!("pal".parse(), Ok(VideoStandard::Pal));
        assert_eq!("ntsc".parse(), Ok(VideoStandard::Ntsc));
        assert_eq!(
            "secam".parse::<VideoStandard>(),
            Err(ParseStandardError("secam".into()))
        );
    }

    #[test]
    fn rational_displays_as_a_fraction() {
        assert_eq!(VideoStandard::Ntsc.frame_rate().to_string(), "30000/1001");
    }
}
