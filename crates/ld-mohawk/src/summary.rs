//! Per-type statistics of an archive, for taking an inventory of the resources without
//! decoding them.

use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::io::{Read, Seek};

use crate::{Archive, Result, Tag};

/// Bytes of the lowest-ID resource kept as [`TypeSummary::sample`].
pub const SAMPLE_LEN: usize = 8;

/// Bytes at the start of each resource counted in [`TypeSummary::prefixes`].
pub const PREFIX_LEN: usize = 4;

/// Most prefixes listed in [`TypeSummary::prefixes`].
pub const MAX_PREFIXES: usize = 8;

/// Statistics of one resource type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TypeSummary {
    pub tag: Tag,
    /// Number of resources.
    pub count: usize,
    /// Number of resources that have a name.
    pub named: usize,
    /// Sum of the resource sizes in bytes.
    pub total_size: u64,
    /// Smallest resource size, or `None` if the type has no resources.
    pub min_size: Option<u32>,
    /// Largest resource size, or `None` if the type has no resources.
    pub max_size: Option<u32>,
    /// The first [`SAMPLE_LEN`] bytes (fewer if it is shorter) of the resource with the
    /// lowest ID; empty if the type has no resources.
    pub sample: Vec<u8>,
    /// The most common first [`PREFIX_LEN`] bytes of the resources (fewer for shorter
    /// resources), most common first and then in byte order, at most [`MAX_PREFIXES`].
    pub prefixes: Vec<PrefixCount>,
    /// Number of different prefixes, including those not listed in `prefixes`.
    pub distinct_prefixes: usize,
}

/// How many resources start with `bytes`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrefixCount {
    pub bytes: Vec<u8>,
    pub count: usize,
}

impl<R: Read + Seek> Archive<R> {
    /// Statistics of every type, in tag order. Reads the first few bytes of every
    /// resource.
    pub fn summarize(&mut self) -> Result<Vec<TypeSummary>> {
        let tags: Vec<Tag> = self.types().collect();
        tags.into_iter()
            .map(|tag| self.summarize_type(tag))
            .collect()
    }

    fn summarize_type(&mut self, tag: Tag) -> Result<TypeSummary> {
        let resources = self.resources(tag).to_vec();
        let mut prefix_counts: BTreeMap<Vec<u8>, usize> = BTreeMap::new();
        let mut sample = Vec::new();
        for (i, resource) in resources.iter().enumerate() {
            let mut head = Vec::with_capacity(SAMPLE_LEN);
            self.open_resource(tag, resource.id())?
                .take(SAMPLE_LEN as u64)
                .read_to_end(&mut head)?;
            let prefix = head[..head.len().min(PREFIX_LEN)].to_vec();
            *prefix_counts.entry(prefix).or_default() += 1;
            if i == 0 {
                sample = head;
            }
        }
        let distinct_prefixes = prefix_counts.len();
        let mut prefixes: Vec<PrefixCount> = prefix_counts
            .into_iter()
            .map(|(bytes, count)| PrefixCount { bytes, count })
            .collect();
        // Stable sort: equal counts stay in byte order.
        prefixes.sort_by_key(|p| Reverse(p.count));
        prefixes.truncate(MAX_PREFIXES);
        let sizes = resources.iter().map(|r| r.size());
        Ok(TypeSummary {
            tag,
            count: resources.len(),
            named: resources.iter().filter(|r| r.name().is_some()).count(),
            total_size: sizes.clone().map(u64::from).sum(),
            min_size: sizes.clone().min(),
            max_size: sizes.max(),
            sample,
            prefixes,
            distinct_prefixes,
        })
    }
}
