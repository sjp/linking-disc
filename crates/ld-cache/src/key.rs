//! Cache keys.

use std::collections::BTreeMap;

use sha2::{Digest as _, Sha256};

use crate::{Digest, ExternalTool};

/// Everything that determines the output of one run of a stage. Two runs with equal
/// `StageRun`s must give byte-identical outputs, so they share a cache entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StageRun {
    /// Stage name, e.g. `extract`. Also the directory under the work root, so it is
    /// limited to lower-case ASCII letters, digits, `-` and `_`.
    pub stage: String,
    /// Bumped by hand whenever the stage's output changes for the same inputs.
    pub stage_version: u32,
    /// Content hashes of the inputs, by name.
    pub inputs: BTreeMap<String, Digest>,
    /// Settings that affect the output (such as the video standard), by name.
    pub settings: BTreeMap<String, String>,
    /// Versions of the external tools the stage runs, by tool name.
    pub tools: BTreeMap<String, String>,
    /// The pinned versions of the tools in [`tools`](Self::tools) that were used despite
    /// a version mismatch, by tool name. Empty unless mismatches were allowed.
    pub tool_mismatches: BTreeMap<String, String>,
}

impl StageRun {
    /// A run of `stage` at `stage_version` with no inputs, settings or tools yet.
    pub fn new(stage: impl Into<String>, stage_version: u32) -> Self {
        StageRun {
            stage: stage.into(),
            stage_version,
            inputs: BTreeMap::new(),
            settings: BTreeMap::new(),
            tools: BTreeMap::new(),
            tool_mismatches: BTreeMap::new(),
        }
    }

    /// Adds an input by its content hash.
    #[must_use]
    pub fn input(mut self, name: impl Into<String>, digest: Digest) -> Self {
        self.inputs.insert(name.into(), digest);
        self
    }

    /// Adds a setting that affects the output.
    #[must_use]
    pub fn setting(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.settings.insert(name.into(), value.into());
        self
    }

    /// Adds an external tool and its version.
    #[must_use]
    pub fn tool(mut self, name: impl Into<String>, version: impl Into<String>) -> Self {
        self.tools.insert(name.into(), version.into());
        self
    }

    /// Adds a checked external tool: its actual version and, if that is not the pinned
    /// one, the pinned version as a mismatch.
    #[must_use]
    pub fn external_tool(mut self, tool: &ExternalTool) -> Self {
        if tool.matches() {
            self.tool_mismatches.remove(tool.name());
        } else {
            self.tool_mismatches
                .insert(tool.name().to_owned(), tool.pin().version.clone());
        }
        self.tool(tool.name(), tool.version())
    }

    /// The cache key: SHA-256 over a canonical encoding of every field.
    ///
    /// The encoding starts with a format tag; strings are written as their byte length
    /// (u64, big-endian) followed by their UTF-8 bytes, and each map as its entry count
    /// followed by its entries in key order. Every field is length-delimited, so no two
    /// different runs encode to the same bytes.
    pub fn key(&self) -> Digest {
        let mut hasher = Sha256::new();
        hasher.update(b"ld-cache key v2\0");
        put_str(&mut hasher, &self.stage);
        hasher.update(self.stage_version.to_be_bytes());
        put_len(&mut hasher, self.inputs.len());
        for (name, digest) in &self.inputs {
            put_str(&mut hasher, name);
            hasher.update(digest.0);
        }
        for map in [&self.settings, &self.tools, &self.tool_mismatches] {
            put_len(&mut hasher, map.len());
            for (name, value) in map {
                put_str(&mut hasher, name);
                put_str(&mut hasher, value);
            }
        }
        Digest(hasher.finalize().into())
    }
}

fn put_len(hasher: &mut Sha256, len: usize) {
    hasher.update((len as u64).to_be_bytes());
}

fn put_str(hasher: &mut Sha256, s: &str) {
    put_len(hasher, s.len());
    hasher.update(s.as_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> StageRun {
        StageRun::new("extract", 1)
            .input("source", Digest::of_bytes(b"image"))
            .input("other", Digest::of_bytes(b"other"))
            .setting("video_standard", "ntsc")
            .tool("ffmpeg", "7.1")
    }

    #[test]
    fn same_run_gives_the_same_key() {
        assert_eq!(base().key(), base().key());
        let reordered = StageRun::new("extract", 1)
            .tool("ffmpeg", "7.1")
            .setting("video_standard", "ntsc")
            .input("other", Digest::of_bytes(b"other"))
            .input("source", Digest::of_bytes(b"image"));
        assert_eq!(reordered.key(), base().key());
    }

    #[test]
    fn key_is_stable() {
        // The key is part of every path under the work root; changing the encoding
        // invalidates every cache, so it must be done on purpose.
        assert_eq!(
            StageRun::new("extract", 1).key().to_string(),
            stable_empty_key()
        );
    }

    fn stable_empty_key() -> String {
        let mut bytes = b"ld-cache key v2\0".to_vec();
        bytes.extend(7u64.to_be_bytes());
        bytes.extend(b"extract");
        bytes.extend(1u32.to_be_bytes());
        bytes.extend([0u8; 32]);
        Digest::of_bytes(&bytes).to_string()
    }

    #[test]
    fn every_component_changes_the_key() {
        let base_key = base().key();
        let mut changed = vec![
            StageRun {
                stage: "inventory".into(),
                ..base()
            },
            StageRun {
                stage_version: 2,
                ..base()
            },
            base().input("source", Digest::of_bytes(b"image2")),
            base().input("source2", Digest::of_bytes(b"image")),
            base().setting("video_standard", "pal"),
            base().setting("extra", ""),
            base().tool("ffmpeg", "7.2"),
            base().tool("spumux", "0.7"),
        ];
        let mut no_tools = base();
        no_tools.tools.clear();
        changed.push(no_tools);
        let mut mismatched = base();
        mismatched
            .tool_mismatches
            .insert("ffmpeg".into(), "7.0".into());
        changed.push(mismatched);
        let mut no_settings = base();
        no_settings.settings.clear();
        changed.push(no_settings);
        let mut renamed = base();
        let digest = renamed.inputs.remove("source").unwrap();
        renamed.inputs.insert("sourcf".into(), digest);
        changed.push(renamed);
        for run in &changed {
            assert_ne!(run.key(), base_key, "{run:?}");
        }
    }

    #[test]
    fn a_setting_and_a_tool_with_the_same_name_differ() {
        let as_setting = StageRun::new("s", 1).setting("x", "1");
        let as_tool = StageRun::new("s", 1).tool("x", "1");
        assert_ne!(as_setting.key(), as_tool.key());
    }

    #[test]
    fn string_boundaries_are_unambiguous() {
        let a = StageRun::new("s", 1).setting("ab", "c");
        let b = StageRun::new("s", 1).setting("a", "bc");
        assert_ne!(a.key(), b.key());
    }
}
