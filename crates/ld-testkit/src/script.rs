//! A writer for synthetic card scripts (`INIT` and `EXIT`), in the layout described in
//! `docs/formats/scripts.md`: a count word, then the entries, in little-endian words.
//!
//! Scripts inside hotspot records have a shorter entry layout; [`crate::hotspot::script`]
//! writes those.

/// Builds the bytes of an `INIT` or `EXIT` resource.
#[derive(Clone, Debug, Default)]
pub struct CardScriptBuilder {
    entries: Vec<Vec<u16>>,
    trailing: Vec<u16>,
}

impl CardScriptBuilder {
    /// An empty script.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds an entry: the target word, opcode, variable, argument count and arguments,
    /// then the tail word if one is given (`EXIT` entries have one, `INIT` entries not).
    pub fn entry(
        mut self,
        target: u16,
        opcode: u16,
        variable: u16,
        args: &[u16],
        tail: Option<u16>,
    ) -> Self {
        let count = u16::try_from(args.len()).expect("an argument count fits in a word");
        let mut words = vec![target, opcode, variable, count];
        words.extend_from_slice(args);
        words.extend(tail);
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
        let count = u16::try_from(self.entries.len()).expect("an entry count fits in a word");
        std::iter::once(count)
            .chain(self.entries.iter().flatten().copied())
            .chain(self.trailing.iter().copied())
            .flat_map(u16::to_le_bytes)
            .collect()
    }
}
