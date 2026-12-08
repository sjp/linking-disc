//! The IR types: a disc of scenes, each a still with buttons that lead to other scenes.
//!
//! Coordinates stay in source space (the game's own pixels); they are mapped into the
//! output frame only by the media and DVD stages, so the IR is the same for every
//! [`VideoStandard`](crate::VideoStandard).

use std::fmt;

use serde::de::{self, Deserializer};
use serde::{Deserialize, Serialize, Serializer};

/// The ID of a scene. IDs are chosen by the lowering stage, are stable from one run to
/// the next, and order scenes deterministically.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SceneId(pub u32);

impl fmt::Display for SceneId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "scene {}", self.0)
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

/// A whole disc: its scenes and the scene play starts at.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Disc {
    /// The scenes, in ID order once validated.
    pub scenes: Vec<Scene>,
    /// The scene play starts at.
    pub entry: SceneId,
}

impl Disc {
    /// The scene with ID `id`, if there is one.
    pub fn scene(&self, id: SceneId) -> Option<&Scene> {
        self.scenes.iter().find(|s| s.id == id)
    }
}

/// One scene: a still image with buttons over it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scene {
    /// The scene's ID.
    pub id: SceneId,
    /// The still image shown.
    pub still: MediaRef,
    /// The buttons, in ID order once validated.
    pub buttons: Vec<Button>,
    /// The size of the still in source pixels; button rectangles are in this space.
    pub source_size: SourceSize,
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
}

/// What a button does when activated.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    /// Go to another scene.
    GoTo(SceneId),
}

impl Action {
    /// The scene the action leads to, if any.
    pub fn target(self) -> Option<SceneId> {
        match self {
            Action::GoTo(id) => Some(id),
        }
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
    fn content_hash_rejects_bad_hex() {
        assert_eq!(ContentHash::from_hex("00"), None);
        assert_eq!(ContentHash::from_hex(&"0A".repeat(32)), None);
        assert_eq!(ContentHash::from_hex(&"zz".repeat(32)), None);
    }
}
