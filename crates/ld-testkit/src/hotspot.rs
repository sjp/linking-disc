//! Writers for synthetic hotspot lists (`RLST`), cursor lists (`HINT`) and cursor hot
//! points (`CLRC`), in the layouts described in `docs/formats/hotspots.md`: a count word,
//! then the records or entries, in little-endian words.
//!
//! [`script`], [`path`] and [`SwitchPayload`] write the parts that the longer
//! records are made of, for building payloads.

/// The marker word of a conditional cursor and of a sub-image without a rectangle.
const MARKER: u16 = 0xFFFF;

/// Builds the bytes of a hotspot list.
#[derive(Clone, Debug, Default)]
pub struct HotspotListBuilder {
    records: Vec<Vec<u16>>,
    trailing: Vec<u16>,
}

impl HotspotListBuilder {
    /// An empty list.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a record: the kind, flags, rectangle (left, top, right, bottom) and
    /// destination, then the payload words.
    pub fn hotspot(
        mut self,
        kind: u16,
        flags: u16,
        rect: [i16; 4],
        destination: u16,
        payload: &[u16],
    ) -> Self {
        let mut words = vec![kind, flags];
        words.extend(rect.iter().map(|e| e.cast_unsigned()));
        words.push(destination);
        words.extend_from_slice(payload);
        self.records.push(words);
        self
    }

    /// Adds a plain go-to-card record of the kind, with flags 2.
    pub fn go_to(self, kind: u16, rect: [i16; 4], card: u16) -> Self {
        self.hotspot(kind, 2, rect, card, &[])
    }

    /// Adds a record made of the words given. Each record counts as one in the list's
    /// count.
    pub fn raw_record(mut self, words: &[u16]) -> Self {
        self.records.push(words.to_vec());
        self
    }

    /// Words written after the counted records.
    pub fn trailing(mut self, words: &[u16]) -> Self {
        self.trailing = words.to_vec();
        self
    }

    /// The resource bytes.
    pub fn build(&self) -> Vec<u8> {
        let mut words = vec![len_word(self.records.len())];
        words.extend(self.records.iter().flatten());
        words.extend_from_slice(&self.trailing);
        to_bytes(&words)
    }
}

/// A script: a count, then per entry an opcode, a variable, an argument count and the
/// arguments.
pub fn script(entries: &[(u16, u16, &[u16])]) -> Vec<u16> {
    let mut words = vec![len_word(entries.len())];
    for (opcode, variable, args) in entries {
        words.extend_from_slice(&[*opcode, *variable, len_word(args.len())]);
        words.extend_from_slice(args);
    }
    words
}

/// An ASCII string, NUL-terminated and padded with a NUL to a whole word.
pub fn path(text: &str) -> Vec<u16> {
    let mut bytes = text.as_bytes().to_vec();
    bytes.push(0);
    if bytes.len() % 2 == 1 {
        bytes.push(0);
    }
    bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&w| u16::from_le_bytes(w))
        .collect()
}

/// The payload of a switch or image switch: a variable, a count of sub-records, the
/// sub-records, and for image switches a variable and a list of sub-images.
#[derive(Clone, Debug, Default)]
pub struct SwitchPayload {
    variable: u16,
    subs: Vec<Vec<u16>>,
    images: Option<(u16, Vec<Vec<u16>>)>,
}

impl SwitchPayload {
    /// A switch on the variable with no sub-records and no image list.
    pub fn new(variable: u16) -> Self {
        Self {
            variable,
            ..Self::default()
        }
    }

    /// Adds a sub-record: its kind and its payload.
    pub fn sub(mut self, kind: u16, payload: &[u16]) -> Self {
        let mut words = vec![kind];
        words.extend_from_slice(payload);
        self.subs.push(words);
        self
    }

    /// Starts the image list, on the variable.
    pub fn images(mut self, variable: u16) -> Self {
        self.images = Some((variable, Vec::new()));
        self
    }

    /// Adds a sub-image: an image ID and an optional rectangle (left, top, right,
    /// bottom). Starts an image list on variable 0 if there is none.
    pub fn image(mut self, id: u16, rect: Option<[i16; 4]>) -> Self {
        let words = match rect {
            Some(r) => [id]
                .into_iter()
                .chain(r.iter().map(|e| e.cast_unsigned()))
                .collect(),
            None => vec![id, MARKER],
        };
        self.images.get_or_insert_default().1.push(words);
        self
    }

    /// The payload words.
    pub fn words(&self) -> Vec<u16> {
        let mut words = vec![self.variable, len_word(self.subs.len())];
        words.extend(self.subs.iter().flatten());
        if let Some((variable, images)) = &self.images {
            words.extend_from_slice(&[*variable, len_word(images.len())]);
            words.extend(images.iter().flatten());
        }
        words
    }
}

/// Builds the bytes of a cursor list.
#[derive(Clone, Debug, Default)]
pub struct CursorListBuilder {
    entries: Vec<Vec<u16>>,
    trailing: Vec<u16>,
}

impl CursorListBuilder {
    /// An empty list.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds an entry: a hotspot index and a cursor ID.
    pub fn cursor(mut self, hotspot: u16, id: u16) -> Self {
        self.entries.push(vec![hotspot, id]);
        self
    }

    /// Adds a conditional entry: a hotspot index, the `0xFFFF` marker, a variable, a
    /// count and that many cursor IDs.
    pub fn conditional(mut self, hotspot: u16, variable: u16, ids: &[u16]) -> Self {
        let mut words = vec![hotspot, MARKER, variable, len_word(ids.len())];
        words.extend_from_slice(ids);
        self.entries.push(words);
        self
    }

    /// Words written after the counted entries.
    pub fn trailing(mut self, words: &[u16]) -> Self {
        self.trailing = words.to_vec();
        self
    }

    /// The resource bytes.
    pub fn build(&self) -> Vec<u8> {
        let mut words = vec![len_word(self.entries.len())];
        words.extend(self.entries.iter().flatten());
        words.extend_from_slice(&self.trailing);
        to_bytes(&words)
    }
}

/// The bytes of a cursor hot point: x, then y.
pub fn hot_point(x: u16, y: u16) -> Vec<u8> {
    to_bytes(&[x, y])
}

fn to_bytes(words: &[u16]) -> Vec<u8> {
    words.iter().flat_map(|w| w.to_le_bytes()).collect()
}

fn len_word(len: usize) -> u16 {
    u16::try_from(len).expect("a count fits in a word")
}
