//! The IR as JSON, for snapshot tests and for looking at by eye.

use crate::Disc;

impl Disc {
    /// The disc as pretty-printed JSON with object keys in sorted order and a trailing
    /// newline, so the same disc always gives the same text.
    pub fn to_json(&self) -> String {
        // Going through `Value` sorts the keys: its maps are ordered by key.
        let value = serde_json::to_value(self).expect("the IR always serialises");
        let mut text = serde_json::to_string_pretty(&value).expect("a Value always serialises");
        text.push('\n');
        text
    }

    /// Reads a disc written by [`Disc::to_json`]. The result is not validated.
    pub fn from_json(text: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(text)
    }
}
