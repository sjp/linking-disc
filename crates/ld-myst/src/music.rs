//! Music cues: the start of the music a card begins, played over its look as play
//! arrives, as the game starts a card's music when it is not the music playing.
//!
//! A card's sound field (`docs/formats/cards.md`, Sound) starts a sound, changes the
//! volume, stops the sound, or leaves it, by a variable's value or always. The sound it
//! starts is the game's background sound, which plays on across the cards that leave
//! it. On the disc only music is played this way (decision 0004): a sound whose name
//! starts with `mu`. Each look of a card is told what the card does to the background
//! sound ([`Background`]); a look that starts music gets a cue of it (`ld_ir::Cue`): its first
//! [`CUE_MILLIS`] held over the look, or played with the movies that loop on it, faded
//! out at the end if the music is longer. A game variable, [`MUSIC`], holds the music
//! playing, so that the cue plays only when play arrives with other music playing, or
//! none (`docs/lowering.md`, Music cues).

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Seek};

use ld_ir::{Clip, ContentHash, Cue, Disc, Life, Variable, VariableId};
use ld_mohawk::{Archive, CardSound, SoundAction, Tag};

use crate::clips::{
    ClipBackdrop, ClipLayer, ClipPart, ClipPlace, ClipSound, ClipSource, ClipSpan, sound_resource,
    wave_millis,
};

/// The variable that holds the music playing: 0 for none, then each piece of music the
/// disc's cues start. Number `0xFFFF`, which no age's variable has.
pub(crate) const MUSIC: VariableId = VariableId(0xFFFF);

/// How long a cue plays its music at most, in milliseconds.
pub const CUE_MILLIS: u32 = 10_000;

const MSND: Tag = Tag(*b"MSND");

/// What showing a card does to the background sound playing, and so to the music.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Background {
    /// It plays on: the card leaves the sound, or only changes its volume.
    Keep,
    /// It stops: the card stops the sound.
    Quiet,
    /// The sound of this `MSND`, which is not music, starts, unless it is playing; the
    /// music stops.
    Sound(u16),
    /// The music of this `MSND` starts, unless it is the music playing.
    Music(u16),
}

impl Background {
    /// The cue of a look that does this to the music, its music by `MSND` until
    /// [`lower_cues`] numbers it and gives it its clip; none if it leaves the music.
    pub(crate) fn cue(self) -> Option<Cue> {
        let music = match self {
            Background::Keep => return None,
            Background::Quiet | Background::Sound(_) => 0,
            Background::Music(id) => id,
        };
        Some(Cue {
            variable: MUSIC,
            music,
            clip: None,
        })
    }
}

/// Whether the sound named `name` is music.
fn is_music(name: &str) -> bool {
    name.starts_with("mu")
}

/// Whether the `MSND` `msnd` of `archive` is music, by its name.
pub(crate) fn is_music_sound<R: Read + Seek>(archive: &Archive<R>, msnd: u16) -> bool {
    archive
        .resource(MSND, msnd)
        .and_then(|r| r.name())
        .is_some_and(is_music)
}

/// What `action` does to the background sound, with the sounds of `archive`. A sound
/// `archive` cannot give stops the sound.
fn background<R: Read + Seek>(archive: &mut Archive<R>, action: SoundAction) -> Background {
    match action {
        SoundAction::NoChange | SoundAction::SetVolume(_) => Background::Keep,
        SoundAction::Stop => Background::Quiet,
        SoundAction::Play { id, .. } => match sound_resource(archive, id) {
            Some((msnd, _)) if is_music_sound(archive, msnd) => Background::Music(msnd),
            Some((msnd, _)) => Background::Sound(msnd),
            None => Background::Quiet,
        },
    }
}

/// What a card whose sound field is `sound` does to the background sound: the
/// catalogue number whose value picks it, if it differs between its values, and what
/// each value does (one entry for every value, if none). None if the card leaves the
/// sound whatever the value.
pub(crate) fn card_background<R: Read + Seek>(
    archive: &mut Archive<R>,
    sound: &CardSound,
) -> Option<(Option<u16>, Vec<Background>)> {
    match sound {
        CardSound::Action(action) => match background(archive, *action) {
            Background::Keep => None,
            other => Some((None, vec![other])),
        },
        CardSound::Conditional { variable, actions } => {
            let by_value: Vec<Background> =
                actions.iter().map(|&a| background(archive, a)).collect();
            let kinds: BTreeSet<Background> = by_value.iter().copied().collect();
            match kinds.len() {
                _ if kinds.iter().all(|&b| b == Background::Keep) => None,
                1 => Some((None, vec![by_value[0]])),
                _ => Some((Some(*variable), by_value)),
            }
        }
    }
}

/// What a card does to the music when `number` (if any) has `value`, from
/// [`card_background`]'s list: by position, [`Background::Keep`] past its end.
pub(crate) fn pick(number: Option<u16>, by_value: &[Background], value: u16) -> Background {
    match number {
        None => by_value.first().copied().unwrap_or(Background::Keep),
        Some(_) => by_value
            .get(usize::from(value))
            .copied()
            .unwrap_or(Background::Keep),
    }
}

/// Numbers the music of the cues of `disc`, lowered from `stack` (whose `archive` holds
/// the sounds), from 1 in `MSND` order, declares [`MUSIC`] with as many values, and
/// gives each look that starts music the clip of its cue, adding how to make it to
/// `sources` (which holds how each look's motion is made). Returns the number of looks
/// with a cue of music. A cue whose music `archive` cannot give leaves the music.
pub(crate) fn lower_cues<R: Read + Seek>(
    stack: &str,
    archive: &mut Archive<R>,
    disc: &mut Disc,
    sources: &mut BTreeMap<ContentHash, ClipSource>,
) -> usize {
    let mut lengths: BTreeMap<u16, Option<u32>> = BTreeMap::new();
    for scene in &disc.scenes {
        for cue in scene.cues().filter(|c| c.music != 0) {
            lengths.entry(cue.music).or_insert_with(|| {
                sound_resource(archive, cue.music)
                    .and_then(|(_, bytes)| wave_millis(&bytes))
                    .filter(|&m| m > 0)
            });
        }
    }
    let numbers: BTreeMap<u16, u16> = lengths
        .iter()
        .filter(|(_, length)| length.is_some())
        .map(|(&id, _)| id)
        .zip(1..)
        .collect();
    let mut cued = 0;
    let mut any = false;
    for scene in &mut disc.scenes {
        let mut looks: Vec<(ContentHash, Option<Clip>, &mut Option<Cue>)> = Vec::new();
        looks.push((scene.still.hash, scene.motion, &mut scene.cue));
        for v in &mut scene.variants {
            looks.push((v.still.hash, v.motion, &mut v.cue));
        }
        for (still, motion, cue) in looks {
            let Some(c) = cue.as_mut() else {
                continue;
            };
            if c.music == 0 {
                any = true;
                continue;
            }
            let (Some(&number), Some(&Some(length))) =
                (numbers.get(&c.music), lengths.get(&c.music))
            else {
                *cue = None;
                continue;
            };
            let source = cue_source(stack, c.music, length, still, motion, sources);
            let (source, millis) = source;
            let clip = source.clip(millis);
            sources.insert(clip.media.hash, source);
            c.music = number;
            c.clip = Some(clip);
            any = true;
            cued += 1;
        }
    }
    if any {
        let values = u16::try_from(numbers.len() + 1).expect("few pieces of music");
        disc.variables.retain(|v| v.id != MUSIC);
        let at = disc.variables.partition_point(|v| v.id < MUSIC);
        disc.variables.insert(
            at,
            Variable {
                id: MUSIC,
                values,
                initial: 0,
                life: Life::Game,
            },
        );
    }
    cued
}

/// How to make the cue of music `id` of `stack`, `length` milliseconds long, over the
/// look of still `still` whose motion (if any) `sources` says how to make, and how long
/// it plays: the music's first [`CUE_MILLIS`] at most, over the still, or with the
/// movies of the motion played again and again until a whole number of the motion's
/// plays has covered it, so that the motion goes on from its start when the cue ends.
fn cue_source(
    stack: &str,
    id: u16,
    length: u32,
    still: ContentHash,
    motion: Option<Clip>,
    sources: &BTreeMap<ContentHash, ClipSource>,
) -> (ClipSource, u32) {
    let heard = length.min(CUE_MILLIS);
    let mut source = ClipSource {
        movie: None,
        backdrop: ClipBackdrop::Still(still),
        place: ClipPlace::Centred,
        sound: Some(ClipSound {
            stack: stack.to_owned(),
            id,
        }),
        span: ClipSpan::WHOLE,
        layers: Vec::new(),
        mixed: Vec::new(),
        cut: (length > CUE_MILLIS).then_some(CUE_MILLIS),
    };
    let Some((motion, moving)) = motion.and_then(|m| Some((m, sources.get(&m.media.hash)?))) else {
        return (source, heard);
    };
    let once = motion.millis.max(1);
    let plays = heard.div_ceil(once);
    // The motion's movies as layers, each with its parts in one play of the motion.
    let layers: Vec<ClipLayer> = match (&moving.movie, moving.place) {
        (Some(movie), ClipPlace::At { left, top }) => vec![ClipLayer {
            movie: movie.clone(),
            left,
            top,
            parts: vec![ClipPart {
                start_millis: 0,
                span: moving.span,
            }],
        }],
        _ => moving.layers.clone(),
    };
    source.backdrop = moving.backdrop.clone();
    source.layers = layers
        .into_iter()
        .map(|layer| ClipLayer {
            parts: (0..plays)
                .flat_map(|n| {
                    layer.parts.iter().map(move |p| ClipPart {
                        start_millis: p.start_millis + n * once,
                        span: p.span,
                    })
                })
                .collect(),
            ..layer
        })
        .collect();
    (source, plays * once)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_card_starts_music_or_stops_it_by_its_sound_field() {
        let keep = Background::Keep;
        let quiet = Background::Quiet;
        let sound = Background::Sound(5);
        let music = Background::Music(7);
        assert_eq!(sound.cue().map(|c| (c.music, c.clip)), Some((0, None)));
        assert_eq!(pick(None, &[music], 3), music);
        assert_eq!(pick(Some(40), &[quiet, music], 1), music);
        assert_eq!(pick(Some(40), &[quiet, music], 2), keep);
        assert_eq!(keep.cue(), None);
        assert_eq!(quiet.cue().map(|c| (c.music, c.clip)), Some((0, None)));
        assert_eq!(music.cue().map(|c| (c.variable, c.music)), Some((MUSIC, 7)));
    }

    #[test]
    fn a_cue_over_a_motion_plays_it_until_the_music_is_covered() {
        let still = ContentHash([1; 32]);
        let motion = ClipSource::over_still("synth/spin", still, 5, 6);
        let clip = motion.clip(3000);
        let sources = BTreeMap::from([(clip.media.hash, motion)]);
        let (source, millis) = cue_source("synth", 9, 20_000, still, Some(clip), &sources);
        // Ten seconds of music, cut and faded, over four plays of the 3 s motion.
        assert_eq!(millis, 12_000);
        assert_eq!(source.cut, Some(CUE_MILLIS));
        assert_eq!(source.sound.as_ref().map(|s| s.id), Some(9));
        let [layer] = source.layers.as_slice() else {
            panic!("one layer");
        };
        assert_eq!((layer.left, layer.top), (5, 6));
        let starts: Vec<u32> = layer.parts.iter().map(|p| p.start_millis).collect();
        assert_eq!(starts, [0, 3000, 6000, 9000]);
        // Over a still, as long as the music, if shorter than a cue.
        let (held, millis) = cue_source("synth", 9, 4000, still, None, &sources);
        assert_eq!(millis, 4000);
        assert_eq!(held.cut, None);
        assert!(held.layers.is_empty() && held.movie.is_none());
    }
}
