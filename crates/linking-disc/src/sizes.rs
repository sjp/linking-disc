//! The disc's size: the check that it fits its medium, and the report of its bytes by
//! age and by part.
//!
//! Every byte of the image is counted once. The bytes of each menu's cells
//! ([`ld_dvd::video_ts_bytes`]) count for the age whose scene the menu shows, or for
//! the disc itself (its title, pause and save-code screens); a sector that several
//! menus play counts for the first. By part:
//!
//! - **sound**: every pack of sound, wherever it is: a clip's sound, a cue's music, the
//!   frame of silence of each still menu, and any VOBU of sound alone;
//! - **clips**: the other packs (picture, highlights, NAV packs) of the menus that play
//!   clips, motion looks and cues included;
//! - **stills**: the other packs of the still menus, and of the titles' VOBs (stills
//!   too), which count for the disc;
//! - **other**: the rest of the image, the disc's alone: the IFOs, their BUPs and the
//!   file system.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use ld_cache::Json;
use ld_compile::CompiledDisc;
use ld_dvd::{PackBytes, PackKind, VideoTsBytes};
use ld_ir::SceneId;

/// A medium the image is written to, by what it holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Medium {
    /// Its name, as the report and errors give it.
    pub name: &'static str,
    /// The bytes it holds.
    pub bytes: u64,
}

impl Medium {
    /// A single-layer DVD: 2,295,104 sectors of 2,048 bytes, the smaller of DVD+R's and
    /// DVD-R's (2,298,496), 4.70 GB.
    pub const DVD5: Medium = Medium {
        name: "DVD-5",
        bytes: 2_295_104 * 2048,
    };
}

/// The disc does not fit its medium.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TooLarge {
    /// What was measured: `VIDEO_TS` before the image is written, or the image.
    pub what: &'static str,
    /// Its bytes.
    pub bytes: u64,
    /// The medium.
    pub medium: Medium,
}

impl fmt::Display for TooLarge {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "the disc does not fit a {}: its {} is {} bytes, {} more than the {} it holds",
            self.medium.name,
            self.what,
            self.bytes,
            self.bytes - self.medium.bytes,
            self.medium.bytes
        )
    }
}

impl std::error::Error for TooLarge {}

/// Fails with [`TooLarge`] if `bytes` of `what` do not fit `medium`.
pub fn check(what: &'static str, bytes: u64, medium: Medium) -> Result<(), TooLarge> {
    if bytes > medium.bytes {
        Err(TooLarge {
            what,
            bytes,
            medium,
        })
    } else {
        Ok(())
    }
}

/// Bytes by part.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Parts {
    pub stills: u64,
    pub clips: u64,
    pub sound: u64,
    /// The IFOs, BUPs and file system: the disc's alone.
    pub other: u64,
}

impl Parts {
    pub fn total(&self) -> u64 {
        self.stills + self.clips + self.sound + self.other
    }

    fn add(&mut self, packs: &PackBytes, clips: bool) {
        let sound = packs.of(PackKind::Audio);
        self.sound += sound;
        let rest = packs.total() - sound;
        if clips {
            self.clips += rest;
        } else {
            self.stills += rest;
        }
    }

    fn plus(self, other: Parts) -> Parts {
        Parts {
            stills: self.stills + other.stills,
            clips: self.clips + other.clips,
            sound: self.sound + other.sound,
            other: self.other + other.other,
        }
    }

    fn to_json(self) -> Json {
        Json::object()
            .with("stills", self.stills)
            .with("clips", self.clips)
            .with("sound", self.sound)
            .with("other", self.other)
            .with("total", self.total())
    }

    /// `stills 100.0, clips 200.0, sound 112.3` (MB), with `other` if any.
    fn summary(self) -> String {
        let mut text = format!(
            "stills {:.1}, clips {:.1}, sound {:.1}",
            mb(self.stills),
            mb(self.clips),
            mb(self.sound)
        );
        if self.other > 0 {
            text.push_str(&format!(", other {:.1}", mb(self.other)));
        }
        text
    }
}

fn mb(bytes: u64) -> f64 {
    bytes as f64 / 1e6
}

fn megabytes(bytes: u64) -> String {
    format!("{:.1} MB", mb(bytes))
}

/// The disc's bytes by age and by part.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SizeReport {
    /// Each age's bytes, by its stack's name, in age order.
    pub ages: Vec<(String, Parts)>,
    /// The disc's own bytes: its screens, the titles, the IFOs and the file system.
    pub disc: Parts,
    /// The medium, and the largest menu VOB by its titleset (counted from 1).
    pub medium: Medium,
    pub largest_menu_vob: Option<(u32, u64)>,
}

impl SizeReport {
    /// The report of an image of `image` bytes whose `VIDEO_TS` holds `bytes`, of
    /// `program`, whose ages are `ages`: each stack's name and the scenes it lowered.
    pub fn new(
        bytes: &VideoTsBytes,
        program: &CompiledDisc,
        ages: &[(&str, BTreeSet<SceneId>)],
        image: u64,
        medium: Medium,
    ) -> Self {
        let age_of: BTreeMap<SceneId, usize> = ages
            .iter()
            .enumerate()
            .flat_map(|(i, (_, scenes))| scenes.iter().map(move |&s| (s, i)))
            .collect();
        let mut parts = vec![Parts::default(); ages.len()];
        let mut disc = Parts::default();
        for (&at, packs) in &bytes.menus {
            let menu = program.menu(at);
            let clips = menu.is_some_and(|m| !m.clips.is_empty());
            match menu.and_then(|m| age_of.get(&m.scene)) {
                Some(&age) => parts[age].add(packs, clips),
                None => disc.add(packs, clips),
            }
        }
        disc.add(&bytes.rest, false);
        let counted: u64 = parts.iter().map(Parts::total).sum::<u64>() + disc.total();
        disc.other = image.saturating_sub(counted);
        let largest_menu_vob = (1u32..)
            .zip(&bytes.menu_vobs)
            .max_by_key(|&(t, &size)| (size, std::cmp::Reverse(t)))
            .map(|(t, &size)| (t, size));
        SizeReport {
            ages: ages
                .iter()
                .map(|(name, _)| (*name).to_owned())
                .zip(parts)
                .collect(),
            disc,
            medium,
            largest_menu_vob,
        }
    }

    /// Every part of the disc, every age's and the disc's own together.
    pub fn parts(&self) -> Parts {
        self.ages
            .iter()
            .fold(self.disc, |all, (_, parts)| all.plus(*parts))
    }

    /// The report for the manifest.
    pub fn to_json(&self) -> Json {
        Json::object()
            .with(
                "ages",
                Json::Array(
                    self.ages
                        .iter()
                        .map(|(stack, parts)| parts.to_json().with("stack", stack.as_str()))
                        .collect(),
                ),
            )
            .with("disc", self.disc.to_json())
            .with("parts", self.parts().to_json())
            .with(
                "medium",
                Json::object()
                    .with("name", self.medium.name)
                    .with("bytes", self.medium.bytes),
            )
            .with(
                "largest_menu_vob",
                self.largest_menu_vob.map_or(Json::Null, |(t, size)| {
                    Json::object().with("titleset", t).with("bytes", size)
                }),
            )
    }

    /// The report as lines for the build's progress: one per age, the disc's own, the
    /// whole and how much of the medium it takes, and the largest menu VOB.
    pub fn lines(&self) -> Vec<String> {
        let mut lines: Vec<String> = self
            .ages
            .iter()
            .map(|(stack, parts)| {
                format!(
                    "{stack} {} ({} MB)",
                    megabytes(parts.total()),
                    parts.summary()
                )
            })
            .collect();
        lines.push(format!(
            "the disc's own {} ({} MB)",
            megabytes(self.disc.total()),
            self.disc.summary()
        ));
        let all = self.parts();
        lines.push(format!(
            "the image {} bytes ({} MB), {:.1} % of a {} ({} bytes)",
            all.total(),
            all.summary(),
            all.total() as f64 * 100.0 / self.medium.bytes as f64,
            self.medium.name,
            self.medium.bytes
        ));
        if let Some((t, size)) = self.largest_menu_vob {
            lines.push(format!(
                "largest menu VOB: titleset {t}, {}",
                megabytes(size)
            ));
        }
        lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_disc_fits_its_medium_up_to_its_last_byte() {
        assert_eq!(Medium::DVD5.bytes, 4_700_372_992);
        assert_eq!(check("image", Medium::DVD5.bytes, Medium::DVD5), Ok(()));
        let err = check("image", Medium::DVD5.bytes + 2048, Medium::DVD5).unwrap_err();
        assert_eq!(
            err.to_string(),
            "the disc does not fit a DVD-5: its image is 4700375040 bytes, 2048 more than \
             the 4700372992 it holds"
        );
    }

    #[test]
    fn parts_put_sound_apart_from_pictures() {
        let packs = PackBytes(
            [
                (PackKind::Nav, 2048),
                (PackKind::Video, 4096),
                (PackKind::Audio, 6144),
                (PackKind::Subpicture, 2048),
            ]
            .into(),
        );
        let mut parts = Parts::default();
        parts.add(&packs, true);
        parts.add(&packs, false);
        assert_eq!(
            parts,
            Parts {
                stills: 8192,
                clips: 8192,
                sound: 12288,
                other: 0
            }
        );
        assert_eq!(parts.total(), 28672);
    }
}
