//! Writer for synthetic card (`VIEW`) resources, in the layout described in
//! `docs/formats/cards.md`: little-endian words, in order the unknown first word, the
//! image, the sound, the resource list, the `RLST`, `HINT`, `INIT` and `EXIT` IDs and
//! any padding words.
//!
//! [`CardBuilder::raw_image`], [`CardBuilder::raw_sound`] and
//! [`CardBuilder::raw_resource`] write words as given, for malformed fixtures.

/// Marker words of the sound field.
const NO_CHANGE: u16 = 0xFFFF;
const SET_VOLUME: u16 = 0xFFFE;
const STOP: u16 = 0xFFFD;
const CONDITIONAL: u16 = 0xFFFC;

/// One sound action, as written in the sound field or in a conditional sound block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sound {
    /// The `0xFFFF` marker.
    NoChange,
    /// The `0xFFFE` marker and one word.
    SetVolume(u16),
    /// The `0xFFFD` marker.
    Stop,
    /// A sound ID and one word.
    Play {
        /// The sound ID.
        id: u16,
        /// The word after it.
        volume: u16,
    },
}

impl Sound {
    fn words(self) -> Vec<u16> {
        match self {
            Self::NoChange => vec![NO_CHANGE],
            Self::SetVolume(volume) => vec![SET_VOLUME, volume],
            Self::Stop => vec![STOP],
            Self::Play { id, volume } => vec![id, volume],
        }
    }
}

/// Builds the bytes of a card resource. Starts as a card with unknown word 0, image 0,
/// [`Sound::NoChange`], no resources, hotspot list 0 and no other references.
#[derive(Clone, Debug)]
pub struct CardBuilder {
    unknown_0x00: u16,
    image: Vec<u16>,
    sound: Vec<u16>,
    resources: Vec<Vec<u16>>,
    references: [u16; 4],
    padding: usize,
}

impl Default for CardBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl CardBuilder {
    /// The default card.
    pub fn new() -> Self {
        Self {
            unknown_0x00: 0,
            image: vec![0, 0],
            sound: vec![NO_CHANGE],
            resources: Vec::new(),
            references: [0; 4],
            padding: 0,
        }
    }

    /// Sets the first word, whose meaning is not known.
    pub fn unknown_0x00(mut self, word: u16) -> Self {
        self.unknown_0x00 = word;
        self
    }

    /// Image mode 0: one image ID.
    pub fn image(mut self, id: u16) -> Self {
        self.image = vec![0, id];
        self
    }

    /// Image mode 1: a variable, a count and that many image IDs.
    pub fn conditional_image(mut self, variable: u16, ids: &[u16]) -> Self {
        self.image = [1, variable, len_word(ids.len())].to_vec();
        self.image.extend_from_slice(ids);
        self
    }

    /// The image field (mode word included) as given.
    pub fn raw_image(mut self, words: &[u16]) -> Self {
        self.image = words.to_vec();
        self
    }

    /// A sound field with one action.
    pub fn sound(mut self, sound: Sound) -> Self {
        self.sound = sound.words();
        self
    }

    /// A conditional sound field: the `0xFFFC` marker, a variable, a count and that
    /// many actions.
    pub fn conditional_sound(mut self, variable: u16, sounds: &[Sound]) -> Self {
        self.sound = vec![CONDITIONAL, variable, len_word(sounds.len())];
        self.sound.extend(sounds.iter().flat_map(|s| s.words()));
        self
    }

    /// The sound field as given.
    pub fn raw_sound(mut self, words: &[u16]) -> Self {
        self.sound = words.to_vec();
        self
    }

    /// Adds a two-word resource list entry: a kind and an ID.
    pub fn resource(mut self, kind: u16, id: u16) -> Self {
        self.resources.push(vec![kind, id]);
        self
    }

    /// Adds a kind 3 resource list entry: a variable, a count, the kind of the IDs and
    /// that many IDs.
    pub fn conditional_resource(mut self, variable: u16, kind: u16, ids: &[u16]) -> Self {
        let mut words = vec![3, variable, len_word(ids.len()), kind];
        words.extend_from_slice(ids);
        self.resources.push(words);
        self
    }

    /// Adds a resource list entry made of the words given. Each entry counts as one in
    /// the list's count.
    pub fn raw_resource(mut self, words: &[u16]) -> Self {
        self.resources.push(words.to_vec());
        self
    }

    /// Sets the IDs of the card's `RLST`, `HINT`, `INIT` and `EXIT` (0 = none).
    pub fn references(mut self, rlst: u16, hint: u16, init: u16, exit: u16) -> Self {
        self.references = [rlst, hint, init, exit];
        self
    }

    /// Adds `count` zero words after the references.
    pub fn padding(mut self, count: usize) -> Self {
        self.padding = count;
        self
    }

    /// The resource bytes.
    pub fn build(&self) -> Vec<u8> {
        let mut words = vec![self.unknown_0x00];
        words.extend_from_slice(&self.image);
        words.extend_from_slice(&self.sound);
        words.push(len_word(self.resources.len()));
        words.extend(self.resources.iter().flatten());
        words.extend_from_slice(&self.references);
        words.extend(std::iter::repeat_n(0, self.padding));
        words.iter().flat_map(|w| w.to_le_bytes()).collect()
    }
}

fn len_word(len: usize) -> u16 {
    u16::try_from(len).expect("a count fits in a word")
}
