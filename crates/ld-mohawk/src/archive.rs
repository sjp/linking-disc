use std::collections::BTreeMap;
use std::collections::btree_map::Entry;
use std::io::{self, Read, Seek, SeekFrom};

use crate::error::{Error, Result, out_of_range};
use crate::tag::Tag;

/// Size of the `MHWK` and `RSRC` headers together; resource data starts after it.
pub const HEADER_LEN: u64 = 28;

/// The only `RSRC` version this reader knows.
const VERSION: u16 = 0x0100;

/// Size of one file table entry.
const FILE_ENTRY_LEN: usize = 10;

/// Upper bound on the bytes read for the resource directory. Every table offset is a
/// 16-bit value relative to the directory start, and names are relative to a 16-bit
/// name list offset, so a valid directory never needs more than this.
const MAX_DIRECTORY_LEN: u64 = 3 * 0x1_0000;

/// One resource: its ID, optional name and where its bytes are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resource {
    id: u16,
    name: Option<String>,
    file_index: u16,
    offset: u64,
    size: u32,
    flags: u8,
}

impl Resource {
    /// The resource ID, unique within its type.
    pub fn id(&self) -> u16 {
        self.id
    }

    /// The resource name, if the type's name table gives one.
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// The size of the resource's bytes.
    pub fn size(&self) -> u32 {
        self.size
    }

    /// Byte offset of the resource's bytes in the archive.
    pub fn offset(&self) -> u64 {
        self.offset
    }

    /// The flags byte of the resource's file table entry, uninterpreted.
    pub fn flags(&self) -> u8 {
        self.flags
    }

    /// The 1-based index of the resource's file table entry.
    pub fn file_index(&self) -> u16 {
        self.file_index
    }
}

/// An open Mohawk archive.
///
/// [`Archive::open`] reads and validates the headers and the resource directory only;
/// resource bytes are read on demand through the `Read + Seek` source.
#[derive(Debug)]
pub struct Archive<R> {
    reader: R,
    types: BTreeMap<Tag, Vec<Resource>>,
}

/// A file table entry.
#[derive(Clone, Copy, Debug)]
struct FileEntry {
    offset: u64,
    size: u32,
    flags: u8,
}

/// The resource directory, held in memory, with bounds-checked big-endian reads.
struct Directory {
    offset: u64,
    bytes: Vec<u8>,
    archive_len: u64,
}

impl Directory {
    fn slice(&self, at: usize, len: usize, what: &'static str) -> Result<&[u8]> {
        self.bytes
            .get(at..at.saturating_add(len))
            .ok_or_else(|| Error::Truncated {
                what,
                offset: self.offset + at as u64,
                needed: len as u64,
                len: self.archive_len,
            })
    }

    fn u16(&self, at: usize, what: &'static str) -> Result<u16> {
        let b = self.slice(at, 2, what)?;
        Ok(u16::from_be_bytes([b[0], b[1]]))
    }

    fn u32(&self, at: usize, what: &'static str) -> Result<u32> {
        let b = self.slice(at, 4, what)?;
        Ok(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }

    /// The NUL-terminated string starting at `at`, without the terminator.
    fn c_str(&self, at: usize, what: &'static str) -> Result<&[u8]> {
        let rest = self.bytes.get(at..).unwrap_or_default();
        match rest.iter().position(|&b| b == 0) {
            Some(end) => Ok(&rest[..end]),
            None => Err(Error::Truncated {
                what,
                offset: self.offset + at as u64,
                needed: rest.len() as u64 + 1,
                len: self.archive_len,
            }),
        }
    }
}

impl<R: Read + Seek> Archive<R> {
    /// Reads and validates the headers and the resource directory.
    pub fn open(mut reader: R) -> Result<Self> {
        let len = reader.seek(SeekFrom::End(0))?;
        if len < HEADER_LEN {
            return Err(Error::Truncated {
                what: "header",
                offset: 0,
                needed: HEADER_LEN,
                len,
            });
        }
        let mut header = [0u8; HEADER_LEN as usize];
        reader.seek(SeekFrom::Start(0))?;
        reader.read_exact(&mut header)?;

        check_magic(&header, 0, b"MHWK")?;
        check_magic(&header, 8, b"RSRC")?;
        let be16 = |at: usize| u16::from_be_bytes([header[at], header[at + 1]]);
        let be32 = |at: usize| {
            u32::from_be_bytes([header[at], header[at + 1], header[at + 2], header[at + 3]])
        };
        let mhwk_len = u64::from(be32(4));
        let version = be16(12);
        let total = u64::from(be32(16));
        let dir_offset = u64::from(be32(20));
        let file_table = usize::from(be16(24));
        let file_table_len = usize::from(be16(26));

        if version != VERSION {
            return Err(Error::UnsupportedVersion(version));
        }
        if total > len {
            return Err(Error::Truncated {
                what: "archive",
                offset: 0,
                needed: total,
                len,
            });
        }
        if mhwk_len + 8 != total {
            return Err(out_of_range(
                "MHWK length",
                format!("{mhwk_len} + 8 does not match the RSRC total size {total}"),
            ));
        }
        if dir_offset < HEADER_LEN || dir_offset > total {
            return Err(out_of_range(
                "resource directory offset",
                format!(
                    "{dir_offset} is not between the header end {HEADER_LEN} and the archive end {total}"
                ),
            ));
        }

        let dir_len = (total - dir_offset).min(MAX_DIRECTORY_LEN);
        let mut bytes = vec![0; dir_len as usize];
        reader.seek(SeekFrom::Start(dir_offset))?;
        reader.read_exact(&mut bytes)?;
        let dir = Directory {
            offset: dir_offset,
            bytes,
            archive_len: total,
        };

        let files = read_file_table(&dir, file_table, file_table_len)?;
        let types = read_types(&dir, &files)?;
        Ok(Archive { reader, types })
    }

    /// Streams the bytes of resource `(tag, id)`.
    pub fn open_resource(&mut self, tag: Tag, id: u16) -> Result<io::Take<&mut R>> {
        let resource = self.resource(tag, id).ok_or(Error::NoSuchId { tag, id })?;
        let (offset, size) = (resource.offset, resource.size);
        self.take(offset, size)
    }

    /// Streams the bytes of the resource of type `tag` named `name`.
    pub fn open_resource_by_name(&mut self, tag: Tag, name: &str) -> Result<io::Take<&mut R>> {
        let resource = self
            .resource_by_name(tag, name)
            .ok_or_else(|| Error::NoSuchName {
                tag,
                name: name.to_owned(),
            })?;
        let (offset, size) = (resource.offset, resource.size);
        self.take(offset, size)
    }

    /// Reads the bytes of resource `(tag, id)`.
    pub fn read(&mut self, tag: Tag, id: u16) -> Result<Vec<u8>> {
        read_all(self.open_resource(tag, id)?)
    }

    /// Reads the bytes of the resource of type `tag` named `name`.
    pub fn read_by_name(&mut self, tag: Tag, name: &str) -> Result<Vec<u8>> {
        read_all(self.open_resource_by_name(tag, name)?)
    }

    fn take(&mut self, offset: u64, size: u32) -> Result<io::Take<&mut R>> {
        self.reader.seek(SeekFrom::Start(offset))?;
        Ok(self.reader.by_ref().take(u64::from(size)))
    }
}

impl<R> Archive<R> {
    /// The resource types, in tag order.
    pub fn types(&self) -> impl Iterator<Item = Tag> + '_ {
        self.types.keys().copied()
    }

    /// The resources of type `tag`, in ID order; empty if the archive has no such type.
    pub fn resources(&self, tag: Tag) -> &[Resource] {
        self.types.get(&tag).map_or(&[], Vec::as_slice)
    }

    /// The resource `(tag, id)`.
    pub fn resource(&self, tag: Tag, id: u16) -> Option<&Resource> {
        let resources = self.resources(tag);
        resources
            .binary_search_by_key(&id, Resource::id)
            .ok()
            .map(|i| &resources[i])
    }

    /// The resource of type `tag` named `name`. Names are compared exactly.
    pub fn resource_by_name(&self, tag: Tag, name: &str) -> Option<&Resource> {
        self.resources(tag)
            .iter()
            .find(|r| r.name.as_deref() == Some(name))
    }

    /// Gives back the underlying reader.
    pub fn into_inner(self) -> R {
        self.reader
    }
}

fn read_all(mut reader: impl Read) -> Result<Vec<u8>> {
    let mut data = Vec::new();
    reader.read_to_end(&mut data)?;
    Ok(data)
}

fn check_magic(header: &[u8], at: usize, expected: &[u8; 4]) -> Result<()> {
    let found = [header[at], header[at + 1], header[at + 2], header[at + 3]];
    if &found != expected {
        return Err(Error::BadMagic {
            offset: at as u64,
            expected: Tag(*expected),
            found: Tag(found),
        });
    }
    Ok(())
}

/// Reads the file table and checks that every entry lies between the header and the
/// resource directory, and that no two entries share bytes.
fn read_file_table(dir: &Directory, at: usize, len: usize) -> Result<Vec<FileEntry>> {
    let count = dir.u32(at, "file table")? as usize;
    let expected_len = 4 + FILE_ENTRY_LEN * count;
    if len != expected_len {
        return Err(out_of_range(
            "file table size",
            format!("header gives {len} bytes, but {count} entries need {expected_len}"),
        ));
    }
    if count > usize::from(u16::MAX) {
        return Err(out_of_range(
            "file table",
            format!("{count} entries cannot all be indexed by 16-bit indices"),
        ));
    }
    let table = dir.slice(at + 4, FILE_ENTRY_LEN * count, "file table")?;

    let mut files = Vec::with_capacity(count);
    for (i, e) in table.as_chunks::<FILE_ENTRY_LEN>().0.iter().enumerate() {
        let offset = u64::from(u32::from_be_bytes([e[0], e[1], e[2], e[3]]));
        let size = u32::from_be_bytes([0, e[6], e[4], e[5]]);
        let entry = FileEntry {
            offset,
            size,
            flags: e[7],
        };
        let end = offset + u64::from(size);
        if offset < HEADER_LEN || end > dir.offset {
            return Err(out_of_range(
                format!("file table entry {}", i + 1),
                format!(
                    "bytes {offset}..{end} are not between the header end {HEADER_LEN} and the resource directory at {}",
                    dir.offset
                ),
            ));
        }
        files.push(entry);
    }

    let mut by_offset: Vec<usize> = (0..files.len()).filter(|&i| files[i].size > 0).collect();
    by_offset.sort_by_key(|&i| (files[i].offset, i));
    let mut furthest: Option<(usize, u64)> = None;
    for i in by_offset {
        let f = files[i];
        if let Some((prev, end)) = furthest
            && f.offset < end
        {
            return Err(Error::Overlap {
                first: index_u16(prev),
                second: index_u16(i),
            });
        }
        let end = f.offset + u64::from(f.size);
        if furthest.is_none_or(|(_, e)| end > e) {
            furthest = Some((i, end));
        }
    }
    Ok(files)
}

/// The 1-based file table index of the entry at 0-based position `i`.
fn index_u16(i: usize) -> u16 {
    u16::try_from(i + 1).expect("file table size checked when it was read")
}

/// Reads the type table and each type's resource and name tables.
fn read_types(dir: &Directory, files: &[FileEntry]) -> Result<BTreeMap<Tag, Vec<Resource>>> {
    let name_list = usize::from(dir.u16(0, "type table")?);
    let type_count = usize::from(dir.u16(2, "type table")?);
    let type_table = dir.slice(4, 8 * type_count, "type table")?;

    let mut types = BTreeMap::new();
    for t in type_table.as_chunks::<8>().0 {
        let tag = Tag([t[0], t[1], t[2], t[3]]);
        let resource_table = usize::from(u16::from_be_bytes([t[4], t[5]]));
        let name_table = usize::from(u16::from_be_bytes([t[6], t[7]]));

        let mut resources = read_resource_table(dir, tag, resource_table, files)?;
        read_name_table(dir, tag, name_table, name_list, &mut resources)?;
        match types.entry(tag) {
            Entry::Occupied(_) => return Err(Error::DuplicateType(tag)),
            Entry::Vacant(v) => {
                v.insert(resources);
            }
        }
    }
    Ok(types)
}

fn read_resource_table(
    dir: &Directory,
    tag: Tag,
    at: usize,
    files: &[FileEntry],
) -> Result<Vec<Resource>> {
    let count = usize::from(dir.u16(at, "resource table")?);
    let table = dir.slice(at + 2, 4 * count, "resource table")?;
    let mut resources: Vec<Resource> = Vec::with_capacity(count);
    for e in table.as_chunks::<4>().0 {
        let id = u16::from_be_bytes([e[0], e[1]]);
        let file_index = u16::from_be_bytes([e[2], e[3]]);
        let file = file_entry(files, file_index, || format!("resource {tag} {id}"))?;
        resources.push(Resource {
            id,
            name: None,
            file_index,
            offset: file.offset,
            size: file.size,
            flags: file.flags,
        });
    }
    resources.sort_by_key(Resource::id);
    if let Some(w) = resources.windows(2).find(|w| w[0].id == w[1].id) {
        return Err(Error::DuplicateId { tag, id: w[0].id });
    }
    Ok(resources)
}

fn read_name_table(
    dir: &Directory,
    tag: Tag,
    at: usize,
    name_list: usize,
    resources: &mut [Resource],
) -> Result<()> {
    let count = usize::from(dir.u16(at, "name table")?);
    let table = dir.slice(at + 2, 4 * count, "name table")?;
    for e in table.as_chunks::<4>().0 {
        let name_offset = u16::from_be_bytes([e[0], e[1]]);
        let file_index = u16::from_be_bytes([e[2], e[3]]);
        let name = dir.c_str(name_list + usize::from(name_offset), "resource name")?;
        if !name.is_ascii() {
            return Err(Error::BadName {
                tag,
                offset: name_offset,
            });
        }
        let name = String::from_utf8(name.to_vec()).expect("ASCII is UTF-8");
        let resource = resources
            .iter_mut()
            .find(|r| r.file_index == file_index)
            .ok_or_else(|| {
                out_of_range(
                    format!("name {name:?} of type {tag}"),
                    format!("file table entry {file_index} is not a resource of this type"),
                )
            })?;
        resource.name = Some(name);
    }
    Ok(())
}

fn file_entry(files: &[FileEntry], index: u16, what: impl FnOnce() -> String) -> Result<FileEntry> {
    usize::from(index)
        .checked_sub(1)
        .and_then(|i| files.get(i))
        .copied()
        .ok_or_else(|| {
            out_of_range(
                what(),
                format!(
                    "file table index {index} is not between 1 and {}",
                    files.len()
                ),
            )
        })
}
