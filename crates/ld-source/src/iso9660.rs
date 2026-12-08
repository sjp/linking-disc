//! The on-disc structures: volume descriptors and directory records (ECMA-119), plus
//! Joliet names.
//!
//! Only what a reader of the source disc needs: 2048-byte logical blocks, a primary
//! tree and an optional Joliet tree, single-extent files. Everything is read one
//! logical block at a time through a [`Read`] + [`Seek`], so the image is never held in
//! memory.

use std::io::{Read, Seek, SeekFrom, Take};

use crate::error::{Error, Result, malformed};
use crate::{EntryKind, Extent};

/// Logical block (sector) size in bytes. The only one this reader accepts.
pub const BLOCK_SIZE: usize = 2048;

/// Block of the first volume descriptor.
const FIRST_DESCRIPTOR: u32 = 16;

/// Volume descriptor types.
const PRIMARY: u8 = 1;
const SUPPLEMENTARY: u8 = 2;
const TERMINATOR: u8 = 255;

/// Offset and size of the root directory record field in a volume descriptor.
const ROOT_RECORD: usize = 156;
const ROOT_RECORD_LEN: usize = 34;

/// Directory record layout.
const RECORD_FIXED_LEN: usize = 33;

/// File flags in a directory record.
const FLAG_DIRECTORY: u8 = 0x02;
const FLAG_ASSOCIATED: u8 = 0x04;
const FLAG_MULTI_EXTENT: u8 = 0x80;

/// Which tree a directory belongs to; it decides how names are decoded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tree {
    Primary,
    Joliet,
}

/// The root directories found in the volume descriptors.
pub struct Roots {
    pub primary: Extent,
    pub joliet: Option<Extent>,
}

/// One directory record, other than `.` and `..`, with its name decoded.
pub struct Record {
    pub name: String,
    pub kind: EntryKind,
    pub extent: Extent,
}

/// Block-level access to an image.
pub struct Blocks<R> {
    reader: R,
    len: u64,
}

impl<R: Read + Seek> Blocks<R> {
    pub fn new(mut reader: R) -> Result<Self> {
        let len = reader.seek(SeekFrom::End(0))?;
        Ok(Self { reader, len })
    }

    pub fn into_inner(self) -> R {
        self.reader
    }

    /// Positions the reader at the start of `extent` and limits it to its length.
    pub fn open_extent(&mut self, extent: Extent) -> Result<Take<&mut R>> {
        self.check_extent(extent, extent.lba)?;
        self.reader.seek(SeekFrom::Start(extent.offset()))?;
        Ok((&mut self.reader).take(u64::from(extent.length)))
    }

    /// Reads one logical block.
    fn read_block(&mut self, lba: u32) -> Result<[u8; BLOCK_SIZE]> {
        let offset = u64::from(lba) * BLOCK_SIZE as u64;
        if offset + BLOCK_SIZE as u64 > self.len {
            return Err(malformed(lba, "block lies beyond the end of the image"));
        }
        let mut block = [0u8; BLOCK_SIZE];
        self.reader.seek(SeekFrom::Start(offset))?;
        self.reader.read_exact(&mut block)?;
        Ok(block)
    }

    /// Fails unless `extent` lies inside the image. `at` is the block that refers to it.
    fn check_extent(&self, extent: Extent, at: u32) -> Result<()> {
        if extent.offset() + u64::from(extent.length) > self.len {
            return Err(malformed(
                at,
                format!(
                    "extent at block {} ({} bytes) lies beyond the end of the image",
                    extent.lba, extent.length
                ),
            ));
        }
        Ok(())
    }

    /// Reads the volume descriptors from block 16 to the terminator.
    ///
    /// The first primary descriptor gives the primary root. The first supplementary
    /// descriptor whose escape sequence names a Joliet UCS-2 level gives the Joliet root;
    /// only the first three bytes of the escape sequence field are compared, since some
    /// discs pad it with spaces rather than zeros.
    pub fn read_roots(&mut self) -> Result<Roots> {
        let mut primary = None;
        let mut joliet = None;
        let mut lba = FIRST_DESCRIPTOR;
        loop {
            let block = self.read_block(lba)?;
            if &block[1..6] != b"CD001" {
                return Err(malformed(
                    lba,
                    "volume descriptor without the CD001 identifier",
                ));
            }
            match block[0] {
                TERMINATOR => break,
                PRIMARY if primary.is_none() => {
                    check_block_size(&block, lba)?;
                    primary = Some(self.root_record(&block, lba)?);
                }
                SUPPLEMENTARY
                    if joliet.is_none() && matches!(&block[88..91], b"%/@" | b"%/C" | b"%/E") =>
                {
                    check_block_size(&block, lba)?;
                    joliet = Some(self.root_record(&block, lba)?);
                }
                _ => {}
            }
            lba = lba
                .checked_add(1)
                .ok_or_else(|| malformed(lba, "no volume descriptor set terminator"))?;
        }
        let primary = primary.ok_or_else(|| malformed(lba, "no primary volume descriptor"))?;
        Ok(Roots { primary, joliet })
    }

    /// Reads the root directory record of a volume descriptor.
    ///
    /// Only the 34 bytes of the field are used. The record's own length byte is not
    /// trusted: on CD-ROM XA discs it counts a system-use field that does not fit in the
    /// descriptor.
    fn root_record(&self, block: &[u8; BLOCK_SIZE], lba: u32) -> Result<Extent> {
        let field = &block[ROOT_RECORD..ROOT_RECORD + ROOT_RECORD_LEN];
        if field[25] & FLAG_DIRECTORY == 0 || field[32] != 1 || field[33] != 0 {
            return Err(malformed(lba, "invalid root directory record"));
        }
        let extent = Extent {
            lba: le32(&field[2..6]),
            length: le32(&field[10..14]),
        };
        self.check_extent(extent, lba)?;
        Ok(extent)
    }

    /// Reads the records of a directory, skipping `.` and `..`, in on-disc order.
    ///
    /// `path` names the directory in errors.
    pub fn read_dir(&mut self, dir: Extent, tree: Tree, path: &str) -> Result<Vec<Record>> {
        let mut records = Vec::new();
        let blocks = u64::from(dir.length).div_ceil(BLOCK_SIZE as u64);
        for i in 0..blocks {
            let lba = u32::try_from(i)
                .ok()
                .and_then(|i| dir.lba.checked_add(i))
                .ok_or_else(|| malformed(dir.lba, "directory extent too long"))?;
            let block = self.read_block(lba)?;
            let mut offset = 0;
            // Records never cross a block boundary; a zero length byte means the rest
            // of the block is padding.
            while offset < BLOCK_SIZE && block[offset] != 0 {
                let len = usize::from(block[offset]);
                let raw = block
                    .get(offset..offset + len)
                    .ok_or_else(|| malformed(lba, "directory record crosses a block boundary"))?;
                if let Some(record) = self.parse_record(raw, tree, path, lba)? {
                    records.push(record);
                }
                offset += len;
            }
        }
        Ok(records)
    }

    /// Parses one directory record. Returns `None` for `.` and `..`.
    fn parse_record(
        &self,
        raw: &[u8],
        tree: Tree,
        dir_path: &str,
        lba: u32,
    ) -> Result<Option<Record>> {
        if raw.len() < RECORD_FIXED_LEN + 1 {
            return Err(malformed(lba, "directory record too short"));
        }
        let id_len = usize::from(raw[32]);
        let id = raw
            .get(RECORD_FIXED_LEN..RECORD_FIXED_LEN + id_len)
            .filter(|id| !id.is_empty())
            .ok_or_else(|| malformed(lba, "invalid file identifier length"))?;
        if id == [0] || id == [1] {
            return Ok(None);
        }

        let flags = raw[25];
        let kind = if flags & FLAG_DIRECTORY != 0 {
            EntryKind::Dir
        } else {
            EntryKind::File
        };
        let name = decode_name(id, tree, kind)
            .map_err(|reason| malformed(lba, format!("in directory {dir_path:?}: {reason}")))?;
        let path = join(dir_path, &name);

        let unsupported = |feature| Error::Unsupported {
            path: path.clone(),
            feature,
        };
        if raw[1] != 0 {
            return Err(unsupported("extended attribute records"));
        }
        if flags & FLAG_MULTI_EXTENT != 0 {
            return Err(unsupported("multi-extent files"));
        }
        if flags & FLAG_ASSOCIATED != 0 {
            return Err(unsupported("associated files"));
        }
        if raw[26] != 0 || raw[27] != 0 {
            return Err(unsupported("interleaved files"));
        }

        let extent = Extent {
            lba: le32(&raw[2..6]),
            length: le32(&raw[10..14]),
        };
        self.check_extent(extent, lba)?;
        Ok(Some(Record { name, kind, extent }))
    }
}

/// Fails unless the descriptor's logical block size is 2048.
fn check_block_size(block: &[u8; BLOCK_SIZE], lba: u32) -> Result<()> {
    let size = u16::from_le_bytes([block[128], block[129]]);
    if usize::from(size) != BLOCK_SIZE {
        return Err(malformed(
            lba,
            format!("logical block size is {size}, not {BLOCK_SIZE}"),
        ));
    }
    Ok(())
}

/// Decodes a file identifier.
///
/// Joliet identifiers are UTF-16BE (invalid UTF-16 is an error), primary ones ASCII.
/// For files, the `;version` suffix and then one trailing `.` are removed, so
/// `ICON.;1` becomes `ICON`. All other characters are kept, including spaces.
fn decode_name(id: &[u8], tree: Tree, kind: EntryKind) -> Result<String, String> {
    let mut name = match tree {
        Tree::Primary => {
            if !id.is_ascii() {
                return Err(format!("non-ASCII primary file identifier {id:?}"));
            }
            String::from_utf8_lossy(id).into_owned()
        }
        Tree::Joliet => {
            let (pairs, rest) = id.as_chunks::<2>();
            if !rest.is_empty() {
                return Err(format!("odd-length Joliet file identifier {id:?}"));
            }
            let units = pairs.iter().map(|&pair| u16::from_be_bytes(pair));
            char::decode_utf16(units)
                .collect::<Result<String, _>>()
                .map_err(|_| format!("invalid UTF-16 in Joliet file identifier {id:?}"))?
        }
    };
    if kind == EntryKind::File {
        if let Some((base, version)) = name.rsplit_once(';')
            && !version.is_empty()
            && version.bytes().all(|b| b.is_ascii_digit())
        {
            name.truncate(base.len());
        }
        if name.ends_with('.') {
            name.pop();
        }
    }
    if name.is_empty() || name == "." || name == ".." || name.contains(['/', '\0']) {
        return Err(format!("unusable name {name:?}"));
    }
    Ok(name)
}

/// Joins a directory path and a name with `/`; the root is the empty path.
pub fn join(dir: &str, name: &str) -> String {
    if dir.is_empty() {
        name.to_owned()
    } else {
        format!("{dir}/{name}")
    }
}

/// Reads the little-endian half of a both-endian 32-bit field.
fn le32(bytes: &[u8]) -> u32 {
    u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ucs2(s: &str) -> Vec<u8> {
        s.encode_utf16().flat_map(u16::to_be_bytes).collect()
    }

    #[test]
    fn file_names_lose_version_and_one_trailing_dot() {
        let file = |id: &[u8]| decode_name(id, Tree::Primary, EntryKind::File);
        assert_eq!(file(b"MYST.DAT;1").unwrap(), "MYST.DAT");
        assert_eq!(file(b"ICON.;1").unwrap(), "ICON");
        assert_eq!(file(b"README").unwrap(), "README");
        assert_eq!(file(b"A..;1").unwrap(), "A.");
        assert_eq!(file(b"A;B").unwrap(), "A;B");
        let joliet = decode_name(&ucs2("Icon.;1"), Tree::Joliet, EntryKind::File);
        assert_eq!(joliet.unwrap(), "Icon");
    }

    #[test]
    fn directory_names_are_kept_whole() {
        let dir = decode_name(&ucs2("Data. ;1"), Tree::Joliet, EntryKind::Dir);
        assert_eq!(dir.unwrap(), "Data. ;1");
    }

    #[test]
    fn joliet_names_keep_spaces_and_non_ascii() {
        let name = decode_name(&ucs2(" Café Myst .mov;1"), Tree::Joliet, EntryKind::File);
        assert_eq!(name.unwrap(), " Café Myst .mov");
    }

    #[test]
    fn bad_names_are_errors() {
        // Unpaired surrogate.
        assert!(decode_name(&[0xd8, 0x00], Tree::Joliet, EntryKind::File).is_err());
        assert!(decode_name(&[0x00], Tree::Joliet, EntryKind::File).is_err());
        assert!(decode_name(b"CAF\xc9", Tree::Primary, EntryKind::File).is_err());
        assert!(decode_name(b".;1", Tree::Primary, EntryKind::File).is_err());
        assert!(decode_name(&ucs2("a/b"), Tree::Joliet, EntryKind::File).is_err());
        assert!(decode_name(b"..", Tree::Primary, EntryKind::Dir).is_err());
    }
}
