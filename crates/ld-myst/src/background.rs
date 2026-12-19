//! Background sound held under the looks: the sound a card leaves playing, played as
//! each still look's menu is shown.
//!
//! A card's sound field starts the game's background sound, stops it, or leaves the
//! one playing, by a variable's value or always (`docs/formats/cards.md`, Sound); the
//! sound plays on, over and over, across the cards that leave it. A DVD menu cannot
//! carry a sound on into the next menu, so each still look holds its own
//! (`ld_ir::HeldSound`): [`HELD_MILLIS`] of the sound playing while the look is shown,
//! from its start, faded out at the end, played once each time the look's menu is
//! shown, with the buttons live (`docs/lowering.md`, Background sound).
//!
//! - **The sound a look holds** is the one its card starts. A card that leaves the
//!   sound holds the one play arrives with, which depends on the way it came; the
//!   lowering takes the sound started fewest moves before along the ways in
//!   ([`arrivals`]), a sound before none where two are as near, then the lower `MSND`.
//!   Play arrives in an age with none playing.
//! - **Music** starts with its cue (`music.rs`), the music's first [`CUE_MILLIS`]; a
//!   look under music holds the music from there on, faded in over [`FADE_IN_MILLIS`],
//!   so that arriving plays the start once and each look the part after it.
//! - A look in motion holds nothing: its motion plays its movies' own sound.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::io::{Read, Seek};

use ld_cache::Digest;
use ld_ir::{ContentHash, Disc, HeldSound, MediaKind, MediaRef, Scene, SceneId};
use ld_mohawk::Archive;

use crate::clips::{CUE_FADE_MILLIS, sound_resource, wave_millis};
use crate::music::{Background, CUE_MILLIS, is_music_sound};

/// How long a look holds its sound, in milliseconds.
pub const HELD_MILLIS: u32 = 10_000;

/// How long the music a look holds fades in, in milliseconds, as it starts past the
/// music's start.
pub const FADE_IN_MILLIS: u32 = 500;

/// How the media stage makes a sound held under a look: a part of a sound resource
/// played over and over, as the game loops a background sound, faded in and out
/// (`ld_media::Sound::WaveLooped`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SoundSource {
    /// The age whose archive holds the sound.
    pub stack: String,
    /// The `MSND` resource.
    pub id: u16,
    /// Where the part starts, in milliseconds along the loop.
    pub from_millis: u32,
    /// How long it plays.
    pub millis: u32,
    /// How long it fades in at its start.
    pub fade_in_millis: u32,
    /// How long it fades out at its end.
    pub fade_millis: u32,
}

impl SoundSource {
    /// The SHA-256 of a text that names the sound and its part, which names it.
    pub fn hash(&self) -> ContentHash {
        let text = format!(
            "held sound\nsound {} {}\npart {} {}\nfade {} {}\n",
            self.stack,
            self.id,
            self.from_millis,
            self.millis,
            self.fade_in_millis,
            self.fade_millis
        );
        ContentHash(Digest::of_bytes(text.as_bytes()).0)
    }

    /// The held sound of the IR that plays it.
    pub fn held(&self) -> HeldSound {
        HeldSound {
            media: MediaRef {
                hash: self.hash(),
                kind: MediaKind::Sound,
            },
            millis: self.millis,
        }
    }
}

/// The sound playing, by its `MSND`; none for silence.
type Heard = Option<u16>;

/// The sounds play can arrive at each of `scenes` with, each with the fewest moves
/// since it was started, given what each look does to the sound (`backgrounds`, for
/// each scene its own still's, then each variant's) and that play arrives at `entry`
/// with none. A move is a button's `go_to` within `scenes`; every look of a scene
/// leaves by every button, whatever its conditions.
pub(crate) fn arrivals(
    scenes: &[Scene],
    backgrounds: &[Vec<Background>],
    entry: SceneId,
) -> Vec<BTreeMap<Heard, u32>> {
    let index: BTreeMap<SceneId, usize> =
        scenes.iter().enumerate().map(|(i, s)| (s.id, i)).collect();
    let mut arrive: Vec<BTreeMap<Heard, u32>> = vec![BTreeMap::new(); scenes.len()];
    let mut queue: VecDeque<usize> = (0..scenes.len()).collect();
    let mut queued = vec![true; scenes.len()];
    if let Some(&e) = index.get(&entry) {
        arrive[e].insert(None, 0);
    }
    while let Some(i) = queue.pop_front() {
        queued[i] = false;
        let left = leaves(&backgrounds[i], &arrive[i]);
        if left.is_empty() {
            continue;
        }
        for b in &scenes[i].buttons {
            let Some(&t) = b.action.go_to.and_then(|to| index.get(&to)) else {
                continue;
            };
            let mut changed = false;
            for (&heard, &moves) in &left {
                let at = arrive[t].entry(heard).or_insert(u32::MAX);
                if moves + 1 < *at {
                    *at = moves + 1;
                    changed = true;
                }
            }
            if changed && !queued[t] {
                queued[t] = true;
                queue.push_back(t);
            }
        }
    }
    arrive
}

/// The sounds a scene's looks leave playing, each with the fewest moves since it was
/// started, if play arrived with `arrived`.
fn leaves(looks: &[Background], arrived: &BTreeMap<Heard, u32>) -> BTreeMap<Heard, u32> {
    let mut left = BTreeMap::new();
    let mut add = |heard: Heard, moves: u32| {
        let at = left.entry(heard).or_insert(moves);
        *at = (*at).min(moves);
    };
    for look in looks {
        match *look {
            Background::Keep => {
                for (&heard, &moves) in arrived {
                    add(heard, moves);
                }
            }
            Background::Quiet => add(None, 0),
            Background::Sound(msnd) | Background::Music(msnd) => add(Some(msnd), 0),
        }
    }
    left
}

/// The sound a look that leaves the sound holds, of those play arrives with: the one
/// started fewest moves before, a sound before none, then the lower `MSND`.
fn nearest(arrived: &BTreeMap<Heard, u32>) -> Heard {
    arrived
        .iter()
        .min_by_key(|&(&heard, &moves)| (moves, heard.is_none(), heard))
        .and_then(|(&heard, _)| heard)
}

/// Gives each still look of `scenes` (lowered from `stack`, whose `archive` holds the
/// sounds) the sound it holds, from what each look does to the sound (`backgrounds`,
/// as for [`arrivals`]) and with play arriving at `entry`, and returns how to make
/// each. A sound `archive` cannot give, or that lasts no time, is not held.
pub(crate) fn lower_held_sounds<R: Read + Seek>(
    stack: &str,
    archive: &mut Archive<R>,
    scenes: &mut [Scene],
    backgrounds: &[Vec<Background>],
    entry: SceneId,
) -> BTreeMap<ContentHash, SoundSource> {
    let arrive = arrivals(scenes, backgrounds, entry);
    let mut sources = BTreeMap::new();
    // Each sound's source by `MSND`, if it can be held.
    let mut made: BTreeMap<u16, Option<SoundSource>> = BTreeMap::new();
    for ((scene, looks), arrived) in scenes.iter_mut().zip(backgrounds).zip(&arrive) {
        let mut held = Vec::with_capacity(looks.len());
        for look in looks {
            let heard = match *look {
                Background::Keep => nearest(arrived),
                Background::Quiet => None,
                Background::Sound(msnd) | Background::Music(msnd) => Some(msnd),
            };
            let source = heard.and_then(|msnd| {
                made.entry(msnd)
                    .or_insert_with(|| source(stack, archive, msnd))
                    .clone()
            });
            held.push(source.map(|s| {
                let held = s.held();
                sources.insert(held.media.hash, s);
                held
            }));
        }
        let mut held = held.into_iter();
        scene.sound = held.next().flatten().filter(|_| scene.motion.is_none());
        for (v, sound) in scene.variants.iter_mut().zip(held) {
            v.sound = sound.filter(|_| v.motion.is_none());
        }
    }
    sources
}

/// How to hold the `MSND` `msnd` of `stack`: from its start, or from the end of its
/// cue if it is music; none if `archive` cannot give it or it lasts no time.
fn source<R: Read + Seek>(stack: &str, archive: &mut Archive<R>, msnd: u16) -> Option<SoundSource> {
    let (id, bytes) = sound_resource(archive, msnd)?;
    wave_millis(&bytes).filter(|&m| m > 0)?;
    let (from_millis, fade_in_millis) = if is_music_sound(archive, id) {
        (CUE_MILLIS, FADE_IN_MILLIS)
    } else {
        (0, 0)
    };
    Some(SoundSource {
        stack: stack.to_owned(),
        id,
        from_millis,
        millis: HELD_MILLIS,
        fade_in_millis,
        fade_millis: CUE_FADE_MILLIS,
    })
}

/// Takes the sound off every look of `disc` that has come to be in motion since it was
/// given one, and keeps in `sources` only the sounds a look holds.
pub(crate) fn settle(disc: &mut Disc, sources: &mut BTreeMap<ContentHash, SoundSource>) {
    for scene in &mut disc.scenes {
        if scene.motion.is_some() {
            scene.sound = None;
        }
        for v in &mut scene.variants {
            if v.motion.is_some() {
                v.sound = None;
            }
        }
    }
    let held: BTreeSet<ContentHash> = disc
        .scenes
        .iter()
        .flat_map(Scene::sounds)
        .map(|s| s.media.hash)
        .collect();
    sources.retain(|hash, _| held.contains(hash));
}

#[cfg(test)]
mod tests {
    use ld_ir::{Action, Button, ButtonHint, ButtonId, SourceRect, SourceSize};

    use super::*;

    fn scene(id: u32, to: &[u32]) -> Scene {
        Scene {
            id: SceneId(id),
            still: MediaRef {
                hash: ContentHash([1; 32]),
                kind: MediaKind::Still,
            },
            variants: Vec::new(),
            on_enter: Vec::new(),
            buttons: to
                .iter()
                .zip(0..)
                .map(|(&to, n)| Button {
                    id: ButtonId(n),
                    rect: SourceRect {
                        left: 0,
                        top: 0,
                        right: 10,
                        bottom: 10,
                    },
                    action: Action::go_to(SceneId(to)),
                    hint: ButtonHint::Forward,
                    when: None,
                })
                .collect(),
            source_size: SourceSize {
                width: 544,
                height: 333,
            },
            clips: Vec::new(),
            motion: None,
            cue: None,
            sound: None,
        }
    }

    #[test]
    fn a_look_that_leaves_the_sound_holds_the_one_started_fewest_moves_before() {
        use Background::{Keep, Music, Quiet, Sound};
        // 1 (the entry) starts sound 5 and leads to 2 and 4; 2 leaves it and leads to
        // 3; 4 starts music 9 and leads to 3; 3 leaves the sound; 6 stops it and leads
        // to 7, which leaves it; nothing leads to 8.
        let scenes = vec![
            scene(1, &[2, 4]),
            scene(2, &[3]),
            scene(3, &[1]),
            scene(4, &[3]),
            scene(5, &[6]),
            scene(6, &[7]),
            scene(7, &[]),
            scene(8, &[]),
        ];
        let backgrounds = vec![
            vec![Sound(5)],
            vec![Keep],
            vec![Keep],
            vec![Music(9)],
            vec![Keep],
            vec![Quiet],
            vec![Keep],
            vec![Keep],
        ];
        let arrive = arrivals(&scenes, &backgrounds, SceneId(1));
        assert_eq!(arrive[1], BTreeMap::from([(Some(5), 1)]));
        // Sound 5 two moves before, music 9 one: the music is nearer.
        assert_eq!(arrive[2], BTreeMap::from([(Some(5), 2), (Some(9), 1)]));
        assert_eq!(nearest(&arrive[2]), Some(9));
        // The entry is arrived at with none, and again with what 3 leaves.
        assert_eq!(
            arrive[0],
            BTreeMap::from([(None, 0), (Some(5), 3), (Some(9), 2)])
        );
        assert_eq!(nearest(&arrive[0]), None);
        // Stopped, then left: none. Never arrived at: none.
        assert_eq!(nearest(&arrive[6]), None);
        assert!(arrive[7].is_empty());
        // As near: a sound before none, then the lower.
        assert_eq!(
            nearest(&BTreeMap::from([(None, 1), (Some(7), 1), (Some(3), 1)])),
            Some(3)
        );
    }

    #[test]
    fn a_look_in_motion_holds_no_sound_and_only_sounds_held_are_kept() {
        let source = |id| SoundSource {
            stack: "synth".to_owned(),
            id,
            from_millis: 0,
            millis: HELD_MILLIS,
            fade_in_millis: 0,
            fade_millis: CUE_FADE_MILLIS,
        };
        let (a, b) = (source(1), source(2));
        assert_ne!(a.hash(), b.hash());
        assert_eq!(a.held().media.kind, MediaKind::Sound);
        let mut held = scene(1, &[]);
        held.sound = Some(a.held());
        let mut moving = scene(2, &[]);
        moving.sound = Some(b.held());
        moving.motion = Some(ld_ir::Clip {
            media: MediaRef {
                hash: ContentHash([2; 32]),
                kind: MediaKind::Clip,
            },
            millis: 1000,
        });
        let mut disc = Disc {
            scenes: vec![held, moving],
            entry: SceneId(1),
            variables: Vec::new(),
            checkpoints: None,
            pages: None,
            opening: Vec::new(),
        };
        let mut sources = BTreeMap::from([(a.hash(), a.clone()), (b.hash(), b)]);
        settle(&mut disc, &mut sources);
        assert_eq!(disc.scenes[0].sound, Some(a.held()));
        assert_eq!(disc.scenes[1].sound, None);
        assert_eq!(sources, BTreeMap::from([(a.hash(), a)]));
    }
}
