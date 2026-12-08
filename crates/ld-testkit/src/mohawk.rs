//! A small in-memory Mohawk archive writer.
//!
//! The layout matches the archives on the known disc (see `docs/formats/mohawk.md`):
//!
//! - the 28-byte `MHWK`/`RSRC` header, then 8 bytes whose meaning is unknown (written
//!   with the values seen on the disc),
//! - the resource data, one file table entry per resource, in the order the types and
//!   resources are listed in the directory,
//! - the resource directory at the end: the type table, then each type's resource
//!   table and name table, then the name list, then the file table.
//!
//! Types are sorted by tag, resources by ID and name table entries by name, so the same
//! entries always give the same bytes, whatever order they were added in.

use std::collections::BTreeMap;

/// Size of the `MHWK` and `RSRC` headers together.
pub const HEADER_LEN: usize = 28;

/// The 8 bytes between the header and the first resource on the known disc.
const HEADER_PADDING: [u8; 8] = [0, 4, 0, 0, 0, 0, 0, 0];

/// Size of one file table entry.
const FILE_ENTRY_LEN: usize = 10;

#[derive(Clone, Debug)]
struct Entry {
    name: Option<String>,
    data: Vec<u8>,
    flags: u8,
}

/// Builds a synthetic Mohawk archive from `(type, id, name, bytes)` entries.
#[derive(Clone, Debug, Default)]
pub struct MohawkBuilder {
    types: BTreeMap<[u8; 4], BTreeMap<u16, Entry>>,
}

impl MohawkBuilder {
    /// An empty archive.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a resource. A later resource with the same type and ID replaces an earlier
    /// one.
    pub fn resource(self, tag: [u8; 4], id: u16, name: Option<&str>, data: &[u8]) -> Self {
        self.resource_with_flags(tag, id, name, data, 0)
    }

    /// Adds a resource with the given file table flags byte.
    pub fn resource_with_flags(
        mut self,
        tag: [u8; 4],
        id: u16,
        name: Option<&str>,
        data: &[u8],
        flags: u8,
    ) -> Self {
        let entry = Entry {
            name: name.map(str::to_owned),
            data: data.to_vec(),
            flags,
        };
        self.types.entry(tag).or_default().insert(id, entry);
        self
    }

    /// Writes the archive.
    ///
    /// # Panics
    ///
    /// If a field does not fit its on-disk width: more than 65535 types or resources
    /// of one type, a resource of 16 MiB or more, or a directory larger than 64 KiB.
    pub fn build(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(b"MHWK");
        out.extend_from_slice(&[0; 4]); // patched below
        out.extend_from_slice(b"RSRC");
        out.extend_from_slice(&0x0100u16.to_be_bytes());
        out.extend_from_slice(&1u16.to_be_bytes());
        out.extend_from_slice(&[0; 12]); // total size, directory offset, file table
        out.extend_from_slice(&HEADER_PADDING);

        // Resource data, numbering file table entries from 1.
        let mut files: Vec<(u32, u32, u8)> = Vec::new();
        let mut index: BTreeMap<([u8; 4], u16), u16> = BTreeMap::new();
        for (tag, resources) in &self.types {
            for (id, entry) in resources {
                let offset = u32::try_from(out.len()).expect("archive too large");
                let size = u32::try_from(entry.data.len()).expect("resource too large");
                assert!(size < 1 << 24, "resource too large");
                out.extend_from_slice(&entry.data);
                files.push((offset, size, entry.flags));
                let n = u16::try_from(files.len()).expect("too many resources");
                index.insert((*tag, *id), n);
            }
        }

        let dir_offset = u32::try_from(out.len()).expect("archive too large");
        let type_count = u16::try_from(self.types.len()).expect("too many types");

        // Lay out the tables relative to the start of the directory.
        let mut tables = Vec::new();
        let mut names = Vec::new();
        let mut type_table = Vec::new();
        let tables_start = 4 + 8 * self.types.len();
        for (tag, resources) in &self.types {
            let count = u16::try_from(resources.len()).expect("too many resources");
            let resource_table = to_u16(tables_start + tables.len());
            tables.extend_from_slice(&count.to_be_bytes());
            for id in resources.keys() {
                tables.extend_from_slice(&id.to_be_bytes());
                tables.extend_from_slice(&index[&(*tag, *id)].to_be_bytes());
            }

            let mut named: Vec<(&str, u16)> = resources
                .iter()
                .filter_map(|(id, e)| e.name.as_deref().map(|n| (n, index[&(*tag, *id)])))
                .collect();
            named.sort();
            let name_table = to_u16(tables_start + tables.len());
            tables.extend_from_slice(&to_u16(named.len()).to_be_bytes());
            for (name, file) in named {
                tables.extend_from_slice(&to_u16(names.len()).to_be_bytes());
                tables.extend_from_slice(&file.to_be_bytes());
                names.extend_from_slice(name.as_bytes());
                names.push(0);
            }

            type_table.extend_from_slice(tag);
            type_table.extend_from_slice(&resource_table.to_be_bytes());
            type_table.extend_from_slice(&name_table.to_be_bytes());
        }
        let name_list = to_u16(tables_start + tables.len());
        let file_table = to_u16(tables_start + tables.len() + names.len());
        let file_table_len = to_u16(4 + FILE_ENTRY_LEN * files.len());

        out.extend_from_slice(&name_list.to_be_bytes());
        out.extend_from_slice(&type_count.to_be_bytes());
        out.extend_from_slice(&type_table);
        out.extend_from_slice(&tables);
        out.extend_from_slice(&names);
        out.extend_from_slice(&u32::try_from(files.len()).unwrap().to_be_bytes());
        for (offset, size, flags) in files {
            out.extend_from_slice(&offset.to_be_bytes());
            out.extend_from_slice(&(size as u16).to_be_bytes());
            out.push((size >> 16) as u8);
            out.push(flags);
            out.extend_from_slice(&[0, 0]);
        }

        let total = u32::try_from(out.len()).expect("archive too large");
        out[4..8].copy_from_slice(&(total - 8).to_be_bytes());
        out[16..20].copy_from_slice(&total.to_be_bytes());
        out[20..24].copy_from_slice(&dir_offset.to_be_bytes());
        out[24..26].copy_from_slice(&file_table.to_be_bytes());
        out[26..28].copy_from_slice(&file_table_len.to_be_bytes());
        out
    }
}

fn to_u16(n: usize) -> u16 {
    u16::try_from(n).expect("resource directory too large")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_archive_has_only_headers_and_an_empty_directory() {
        let bytes = MohawkBuilder::new().build();
        // Header, padding, name list offset + type count, file count.
        assert_eq!(bytes.len(), HEADER_LEN + 8 + 4 + 4);
        assert_eq!(&bytes[0..4], b"MHWK");
        assert_eq!(&bytes[8..12], b"RSRC");
    }

    #[test]
    fn output_does_not_depend_on_insertion_order() {
        let a = MohawkBuilder::new()
            .resource(*b"PICT", 2, Some("b"), b"two")
            .resource(*b"MSND", 1, Some("a"), b"one")
            .build();
        let b = MohawkBuilder::new()
            .resource(*b"MSND", 1, Some("a"), b"one")
            .resource(*b"PICT", 2, Some("b"), b"two")
            .build();
        assert_eq!(a, b);
    }

    #[test]
    fn single_resource_matches_the_known_small_layout() {
        // One type, one unnamed two-byte resource: the same shape and size as the
        // smallest archive on the known disc.
        let bytes = MohawkBuilder::new()
            .resource(*b"RSFL", 1, None, &[0, 0])
            .build();
        assert_eq!(bytes.len(), 72);
        assert_eq!(&bytes[4..8], &64u32.to_be_bytes());
        assert_eq!(&bytes[20..24], &38u32.to_be_bytes());
    }
}
