//! The IR types: a disc of scenes, each a still with buttons that lead to other scenes,
//! and the game state that picks a scene's still and buttons.
//!
//! Coordinates stay in source space (the game's own pixels); they are mapped into the
//! output frame only by the media and DVD stages, so the IR is the same for every
//! [`VideoStandard`](crate::VideoStandard).

use std::collections::BTreeSet;
use std::fmt;

use serde::de::{self, Deserializer};
use serde::{Deserialize, Serialize, Serializer};

use crate::{Checkpoints, Condition, Effect, Pages, Variable, VariableId, Variant};

/// The ID of a scene. IDs are chosen by the lowering stage, are stable from one run to
/// the next, and order scenes deterministically.
///
/// The highest IDs, from [`SceneId::FIRST_SCREEN`] up, are kept for the screens the
/// disc adds around the game, such as the menus the remote's keys show; no scene of a
/// disc may have one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SceneId(pub u32);

impl SceneId {
    /// The first of the IDs kept for the disc's own screens.
    pub const FIRST_SCREEN: SceneId = SceneId(0xffff_ff00);
    /// The title menu, which the remote's Title key shows.
    pub const TITLE_MENU: SceneId = SceneId(0xffff_ff00);
    /// The pause menu, which the remote's Menu key shows.
    pub const PAUSE_MENU: SceneId = SceneId(0xffff_ff01);
    /// The scene dispatcher, which goes back to the scene play was in.
    pub const DISPATCHER: SceneId = SceneId(0xffff_ff02);
    /// The screen that says an entered save code is not one.
    pub const CODE_NOT_RECOGNISED: SceneId = SceneId(0xffff_ff03);
    /// The commands that check an entered save code and load it.
    pub const LOAD_CODE: SceneId = SceneId(0xffff_ff04);
    /// The ID of the screen of the page carried, [`SceneId::pages`].
    const PAGES: u32 = 0xffff_ff10;
    /// The most pages screens the IDs leave room for: the page carried's and one per
    /// book.
    pub const PAGE_SCREENS: usize = 16;
    /// The ID of the save code's first symbol, [`SceneId::save_code`].
    const SAVE_CODE: u32 = 0xffff_ff40;
    /// The most symbols a save code's IDs leave room for.
    pub const SAVE_CODE_SYMBOLS: usize = 64;
    /// The ID of the keypad with no symbol typed yet, [`SceneId::keypad`].
    const KEYPAD: u32 = 0xffff_ff80;

    /// Whether the ID is kept for one of the disc's own screens.
    pub fn is_screen(self) -> bool {
        self >= SceneId::FIRST_SCREEN
    }

    /// The pages screen `screen`: 0 the page carried, then one per book
    /// ([`Pages`](crate::Pages)), each with one look for each thing it can show.
    ///
    /// # Panics
    ///
    /// If `screen` is not below [`SceneId::PAGE_SCREENS`].
    pub fn pages(screen: usize) -> SceneId {
        assert!(screen < SceneId::PAGE_SCREENS, "pages screen {screen}");
        SceneId(SceneId::PAGES + screen as u32)
    }

    /// The pages screen the ID is kept for.
    fn pages_screen(self) -> Option<u32> {
        let screen = self.0.checked_sub(SceneId::PAGES)?;
        ((screen as usize) < SceneId::PAGE_SCREENS).then_some(screen)
    }

    /// The screens that show symbol `position` (counted from 0) of the save code of
    /// the state play is in, one for each value, and the commands that work the symbol
    /// out and show its screen.
    ///
    /// # Panics
    ///
    /// If `position` is not below [`SceneId::SAVE_CODE_SYMBOLS`].
    pub fn save_code(position: usize) -> SceneId {
        assert!(position < SceneId::SAVE_CODE_SYMBOLS, "symbol {position}");
        SceneId(SceneId::SAVE_CODE + position as u32)
    }

    /// The symbol of a save code the ID is kept for, counted from 0.
    fn save_code_position(self) -> Option<u32> {
        let position = self.0.checked_sub(SceneId::SAVE_CODE)?;
        ((position as usize) < SceneId::SAVE_CODE_SYMBOLS).then_some(position)
    }

    /// The keypad a save code is typed on once `typed` of its symbols are in, from 0
    /// to the whole code.
    ///
    /// # Panics
    ///
    /// If `typed` is above [`SceneId::SAVE_CODE_SYMBOLS`].
    pub fn keypad(typed: usize) -> SceneId {
        assert!(typed <= SceneId::SAVE_CODE_SYMBOLS, "{typed} symbols typed");
        SceneId(SceneId::KEYPAD + typed as u32)
    }

    /// The number of symbols typed on the keypad the ID is kept for.
    fn keypad_typed(self) -> Option<u32> {
        let typed = self.0.checked_sub(SceneId::KEYPAD)?;
        ((typed as usize) <= SceneId::SAVE_CODE_SYMBOLS).then_some(typed)
    }
}

impl fmt::Display for SceneId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            SceneId::TITLE_MENU => f.write_str("the title menu"),
            SceneId::PAUSE_MENU => f.write_str("the pause menu"),
            SceneId::DISPATCHER => f.write_str("the scene dispatcher"),
            SceneId::CODE_NOT_RECOGNISED => f.write_str("the code not recognised screen"),
            SceneId::LOAD_CODE => f.write_str("the save code loader"),
            _ if let Some(screen) = self.pages_screen() => {
                write!(f, "the pages screen {screen}")
            }
            _ if let Some(position) = self.save_code_position() => {
                write!(f, "the save code's symbol {}", position + 1)
            }
            _ if let Some(typed) = self.keypad_typed() => {
                write!(f, "the keypad with {typed} symbols typed")
            }
            SceneId(id) if self.is_screen() => {
                write!(f, "screen {}", id - SceneId::FIRST_SCREEN.0)
            }
            SceneId(id) => write!(f, "scene {id}"),
        }
    }
}

/// The ID of a button, unique within its scene.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ButtonId(pub u32);

impl fmt::Display for ButtonId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "button {}", self.0)
    }
}

/// A whole disc: its scenes, the scene play starts at, and its state.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Disc {
    /// The scenes, in ID order once validated.
    pub scenes: Vec<Scene>,
    /// The scene play starts at.
    pub entry: SceneId,
    /// The game state, in ID order once validated; empty for a stateless disc.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub variables: Vec<Variable>,
    /// What a save code keeps and where loading one puts play; `None` for a disc
    /// without save codes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checkpoints: Option<Checkpoints>,
    /// What the pages screens show; `None` for a disc without them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pages: Option<Pages>,
    /// Clips played one after another on first play, before play goes to the entry
    /// scene (the disc's opening); no buttons are live while they play, except a button
    /// that skips them all if one is long.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub opening: Vec<Clip>,
}

impl Disc {
    /// The scene with ID `id`, if there is one.
    pub fn scene(&self, id: SceneId) -> Option<&Scene> {
        self.scenes.iter().find(|s| s.id == id)
    }

    /// The variable with ID `id`, if there is one.
    pub fn variable(&self, id: VariableId) -> Option<&Variable> {
        self.variables.iter().find(|v| v.id == id)
    }

    /// Whether the disc has no state. A valid stateless disc has no conditions or
    /// effects either, since they could name no variable.
    pub fn is_stateless(&self) -> bool {
        self.variables.is_empty()
    }

    /// The disc with no clips, as a backend that authors stills only shows it.
    pub fn without_clips(&self) -> Disc {
        // The variables only cues read hold the music playing, which a disc without
        // clips does not play.
        let cued: BTreeSet<VariableId> = self
            .scenes
            .iter()
            .flat_map(Scene::cues)
            .map(|c| c.variable)
            .collect();
        let scenes: Vec<Scene> = self.scenes.iter().map(Scene::without_clips).collect();
        let used = self.named_variables();
        let variables = self
            .variables
            .iter()
            .filter(|v| !cued.contains(&v.id) || used.contains(&v.id))
            .cloned()
            .collect();
        Disc {
            scenes,
            variables,
            opening: Vec::new(),
            ..self.clone()
        }
    }

    /// The variables that conditions, effects, checkpoints and pages name: every one
    /// but those only cues name.
    fn named_variables(&self) -> BTreeSet<VariableId> {
        let mut used = BTreeSet::new();
        for scene in &self.scenes {
            for v in &scene.variants {
                v.when.variables(&mut used);
            }
            used.extend(scene.on_enter.iter().map(Effect::variable));
            for b in &scene.buttons {
                if let Some(c) = &b.when {
                    c.variables(&mut used);
                }
                used.extend(b.action.effects.iter().map(Effect::variable));
            }
        }
        if let Some(checkpoints) = &self.checkpoints {
            used.extend(checkpoints.kept.iter().map(|k| k.variable));
            for r in &checkpoints.restore {
                r.when.variables(&mut used);
                used.insert(r.effect.variable());
            }
        }
        if let Some(pages) = &self.pages {
            used.insert(pages.carried);
            used.extend(pages.books.iter().map(|b| b.variable));
        }
        used
    }

    /// Whether the disc plays any clip: in its opening or in a scene.
    pub fn has_clips(&self) -> bool {
        !self.opening.is_empty() || self.scenes.iter().any(|s| s.every_clip().next().is_some())
    }
}

/// One scene: a still image with buttons over it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scene {
    /// The scene's ID.
    pub id: SceneId,
    /// The still image shown when no variant's condition holds.
    pub still: MediaRef,
    /// Other stills, each shown when its condition holds; the first that holds wins.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub variants: Vec<Variant>,
    /// Effects applied, in order, each time play goes to the scene.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub on_enter: Vec<Effect>,
    /// The buttons, in ID order once validated.
    pub buttons: Vec<Button>,
    /// The size of every still of the scene in source pixels; button rectangles are in
    /// this space.
    pub source_size: SourceSize,
    /// Clips played one after another each time play goes to the scene, before its
    /// `on_enter` effects apply and its look is shown; no buttons are live while they
    /// play, except a button that skips them all if one is long.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub clips: Vec<Clip>,
    /// A clip played over and over in place of the scene's own still, with the buttons
    /// live (a motion menu); none for a still look. A variant has its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motion: Option<Clip>,
    /// What showing the scene's own still on entering it does to the music playing;
    /// nothing if none. A variant has its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cue: Option<crate::Cue>,
    /// The sound held under the scene's own still, its background sound; none for a
    /// silent look, and always none for a look in motion. A variant has its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sound: Option<HeldSound>,
}

impl Scene {
    /// The still shown when each variable has the value `value` gives it.
    pub fn still_in(&self, value: &impl Fn(VariableId) -> u16) -> MediaRef {
        self.variants
            .iter()
            .find(|v| v.when.holds(value))
            .map_or(self.still, |v| v.still)
    }

    /// The scene with no clips: its stills alone. A button that only played clips
    /// shows the scene again.
    pub fn without_clips(&self) -> Scene {
        let mut scene = self.clone();
        scene.clips.clear();
        scene.motion = None;
        scene.cue = None;
        scene.sound = None;
        for v in &mut scene.variants {
            v.motion = None;
            v.cue = None;
            v.sound = None;
        }
        for b in &mut scene.buttons {
            let only_clips = !b.action.clips.is_empty()
                && b.action.effects.is_empty()
                && b.action.go_to.is_none();
            b.action.clips.clear();
            if only_clips {
                b.action.go_to = Some(scene.id);
            }
        }
        scene
    }

    /// Every clip of the scene: those played on entry, then the motion of its own look
    /// and of each variant's, then those its buttons play, then its looks' cues'.
    pub fn every_clip(&self) -> impl Iterator<Item = &Clip> {
        self.clips
            .iter()
            .chain(&self.motion)
            .chain(self.variants.iter().filter_map(|v| v.motion.as_ref()))
            .chain(self.buttons.iter().flat_map(|b| &b.action.clips))
            .chain(self.cues().filter_map(|c| c.clip.as_ref()))
    }

    /// The sounds held under its looks: its own still's, then each variant's.
    pub fn sounds(&self) -> impl Iterator<Item = &HeldSound> {
        self.sound
            .iter()
            .chain(self.variants.iter().filter_map(|v| v.sound.as_ref()))
    }

    /// The cues of its looks: its own still's, then each variant's.
    pub fn cues(&self) -> impl Iterator<Item = &crate::Cue> {
        self.cue
            .iter()
            .chain(self.variants.iter().filter_map(|v| v.cue.as_ref()))
    }
}

/// A clip: a movie made into video for the disc (composited over a look, or full
/// screen), named by the hash of what it is made from and resolved by the media stage.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Clip {
    /// The video, of kind [`MediaKind::Clip`].
    pub media: MediaRef,
    /// How long it plays, in milliseconds: the movie's length.
    pub millis: u32,
}

/// A sound held under a look's still, the look's background sound: each time the
/// look's menu is shown, the sound plays once from its start with the buttons live,
/// and then the still stays, silent, until a button is activated. Named by the hash of
/// what it is made from and resolved by the media stage.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HeldSound {
    /// The sound, of kind [`MediaKind::Sound`].
    pub media: MediaRef,
    /// How long it plays, in milliseconds.
    pub millis: u32,
}

/// A size in source pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceSize {
    /// The width.
    pub width: u32,
    /// The height.
    pub height: u32,
}

/// A rectangle in source pixels. `left` and `top` are inside it; `right` and `bottom`
/// are just outside.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceRect {
    /// The left edge.
    pub left: i32,
    /// The top edge.
    pub top: i32,
    /// The right edge.
    pub right: i32,
    /// The bottom edge.
    pub bottom: i32,
}

/// A button: an area of the scene that does something when activated.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Button {
    /// The button's ID, unique within its scene.
    pub id: ButtonId,
    /// Where the button is, in source pixels.
    pub rect: SourceRect,
    /// What activating it does.
    pub action: Action,
    /// What kind of move the button is, for laying out arrow-key navigation.
    pub hint: ButtonHint,
    /// When the button is shown; always, if there is no condition.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<Condition>,
}

impl Button {
    /// Whether the button is shown when each variable has the value `value` gives it.
    pub fn shown_in(&self, value: &impl Fn(VariableId) -> u16) -> bool {
        self.when.as_ref().is_none_or(|c| c.holds(value))
    }
}

/// What a button does when activated: its clips, then its effects, in order, then a move
/// to its target if it has one. A valid action has effects, clips or a move: one with
/// clips alone plays them and shows its scene again.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Action {
    /// The changes to the state.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub effects: Vec<Effect>,
    /// The scene to go to; with none, the button's own scene is shown again in the new
    /// state.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub go_to: Option<SceneId>,
    /// Clips played one after another before the effects apply and the move (a
    /// transition, such as a link to another age); no buttons are live while they
    /// play, except a button that skips them all if one is long.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub clips: Vec<Clip>,
}

impl Action {
    /// Go to `scene`, changing nothing.
    pub const fn go_to(scene: SceneId) -> Self {
        Action {
            effects: Vec::new(),
            go_to: Some(scene),
            clips: Vec::new(),
        }
    }

    /// The scene the action leads to, if any.
    pub fn target(&self) -> Option<SceneId> {
        self.go_to
    }
}

/// The kind of move a button stands for, independent of the game's cursors. Used only
/// by layout heuristics, never to decide what a button does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ButtonHint {
    /// Move forward.
    Forward,
    /// Turn or move left.
    Left,
    /// Turn or move right.
    Right,
    /// Use or look at something.
    Use,
    /// Anything else.
    Other,
}

/// A piece of media, named by the hash of its content and resolved by the media stage.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MediaRef {
    /// The SHA-256 of the content.
    pub hash: ContentHash,
    /// What kind of media it is.
    pub kind: MediaKind,
}

/// The kinds of media the IR refers to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MediaKind {
    /// A still image.
    Still,
    /// A clip: moving pictures, with their sound if they have any.
    Clip,
    /// A sound alone, held under a still ([`HeldSound`]).
    Sound,
}

/// A SHA-256 content hash. Displays, and serialises, as lower-case hex.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ContentHash(pub [u8; 32]);

impl fmt::Display for ContentHash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for byte in self.0 {
            write!(f, "{byte:02x}")?;
        }
        Ok(())
    }
}

impl ContentHash {
    /// Parses 64 lower-case hex digits.
    pub fn from_hex(hex: &str) -> Option<Self> {
        let bytes = hex.as_bytes();
        if bytes.len() != 64 {
            return None;
        }
        let digit = |c: u8| match c {
            b'0'..=b'9' => Some(c - b'0'),
            b'a'..=b'f' => Some(c - b'a' + 10),
            _ => None,
        };
        let mut out = [0; 32];
        for (byte, &[hi, lo]) in out.iter_mut().zip(bytes.as_chunks::<2>().0) {
            *byte = digit(hi)? << 4 | digit(lo)?;
        }
        Some(ContentHash(out))
    }
}

impl Serialize for ContentHash {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for ContentHash {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let hex = String::deserialize(deserializer)?;
        ContentHash::from_hex(&hex).ok_or_else(|| {
            de::Error::invalid_value(de::Unexpected::Str(&hex), &"64 lower-case hex digits")
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn content_hash_hex_round_trips() {
        let mut bytes = [0; 32];
        for (i, b) in bytes.iter_mut().enumerate() {
            *b = (i as u8).wrapping_mul(37);
        }
        let hash = ContentHash(bytes);
        let hex = hash.to_string();
        assert_eq!(hex.len(), 64);
        assert_eq!(ContentHash::from_hex(&hex), Some(hash));
    }

    #[test]
    fn a_button_that_only_plays_clips_shows_its_scene_again_without_them() {
        let media = |n| MediaRef {
            hash: ContentHash([n; 32]),
            kind: MediaKind::Clip,
        };
        let clip = Clip {
            media: media(1),
            millis: 1000,
        };
        let button = |id, action| Button {
            id: ButtonId(id),
            rect: SourceRect {
                left: 0,
                top: 0,
                right: 10,
                bottom: 10,
            },
            action,
            hint: ButtonHint::Use,
            when: None,
        };
        let scene = Scene {
            id: SceneId(7),
            still: MediaRef {
                kind: MediaKind::Still,
                ..media(2)
            },
            variants: Vec::new(),
            on_enter: Vec::new(),
            buttons: vec![
                button(
                    0,
                    Action {
                        effects: Vec::new(),
                        go_to: None,
                        clips: vec![clip],
                    },
                ),
                button(
                    1,
                    Action {
                        clips: vec![clip],
                        ..Action::go_to(SceneId(8))
                    },
                ),
            ],
            source_size: SourceSize {
                width: 10,
                height: 10,
            },
            clips: vec![clip],
            motion: Some(clip),
            cue: None,
            sound: None,
        };
        let stills = scene.without_clips();
        assert_eq!(stills.every_clip().count(), 0);
        assert_eq!(stills.buttons[0].action.go_to, Some(SceneId(7)));
        assert_eq!(stills.buttons[1].action.go_to, Some(SceneId(8)));
    }

    #[test]
    fn content_hash_rejects_bad_hex() {
        assert_eq!(ContentHash::from_hex("00"), None);
        assert_eq!(ContentHash::from_hex(&"0A".repeat(32)), None);
        assert_eq!(ContentHash::from_hex(&"zz".repeat(32)), None);
    }
}
