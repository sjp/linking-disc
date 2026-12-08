//! Rewrites the bytes genisoimage leaves dependent on when and how it ran.
//!
//! With `-creation-date` and the input files' times set to the epoch, everything
//! genisoimage writes is fixed by its input except:
//!
//! - **UDF recording times.** The primary volume descriptor (in the main and the
//!   reserve volume descriptor sequence), the logical volume integrity descriptor and
//!   the file set descriptor carry the time genisoimage started, which
//!   `-creation-date` does not change.
//! - **UDF volume set identifier.** Its first 16 characters are the start time and the
//!   processor time used so far, in hexadecimal.
//! - **DVD-Video padding.** With `-dvd-video`, the sectors the IFOs reserve but no file
//!   fills (after `VIDEO_TS.IFO` when there is no `VIDEO_TS.VOB`, for example) are
//!   written from an uninitialised buffer, so they hold whatever was on genisoimage's
//!   stack.
//!
//! [`normalise`] sets the recording times to the epoch, the volume set identifier to
//! the epoch followed by zero processor time (what genisoimage writes when started at
//! the epoch), recomputes those descriptors' tags, and zeroes the padding.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;

use ld_source::{EntryKind, SourceIso};

use crate::error::{Error, IoContext, Result};

/// Sector size in bytes.
const SECTOR: usize = 2048;

/// The sector of the first UDF anchor volume descriptor pointer.
const ANCHOR_LBA: u32 = 256;

// UDF descriptor tag identifiers (ECMA-167 3/7.2.1 and 4/7.2.1).
const TAG_PRIMARY_VOLUME: u16 = 1;
const TAG_ANCHOR: u16 = 2;
const TAG_PARTITION: u16 = 5;
const TAG_LOGICAL_VOLUME: u16 = 6;
const TAG_TERMINATING: u16 = 8;
const TAG_INTEGRITY: u16 = 9;
const TAG_FILE_SET: u16 = 256;

/// Where the volume set identifier's 16 unique characters start in a primary volume
/// descriptor, after the dstring's compression ID.
const VOLUME_SET_UNIQUE: usize = 73;
/// Recording date and time in a primary volume descriptor.
const PVD_RECORDING_TIME: usize = 376;
/// Recording date and time in an integrity or file set descriptor.
const RECORDING_TIME: usize = 16;

/// What [`normalise`] changed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Fixups {
    /// The UDF descriptors whose time or volume set identifier was rewritten.
    pub udf_descriptors: u32,
    /// The DVD-Video padding sectors, all of which now hold zeros.
    pub pad_sectors: u64,
    /// How many of those held something other than zeros.
    pub dirty_pad_sectors: u64,
}

/// Normalises the image genisoimage wrote at `path` for `epoch` (see the module
/// documentation).
pub fn normalise(path: &Path, epoch: u64) -> Result<Fixups> {
    let mut image = Image {
        file: File::options().read(true).write(true).open(path).at(path)?,
        path,
    };
    let mut fixups = Fixups::default();
    let partition = image.fix_udf(epoch, &mut fixups)?;
    image.zero_padding(partition, &mut fixups)?;
    image.file.sync_all().at(path)?;
    Ok(fixups)
}

/// The UDF partition: its first sector and the sector after it.
#[derive(Clone, Copy, Debug)]
struct Partition {
    start: u32,
    end: u32,
}

struct Image<'a> {
    file: File,
    path: &'a Path,
}

impl Image<'_> {
    fn layout(&self, reason: impl Into<String>) -> Error {
        Error::Layout {
            path: self.path.to_owned(),
            reason: reason.into(),
        }
    }

    fn read(&mut self, lba: u32) -> Result<[u8; SECTOR]> {
        let mut sector = [0; SECTOR];
        self.file
            .seek(SeekFrom::Start(u64::from(lba) * SECTOR as u64))
            .and_then(|_| self.file.read_exact(&mut sector))
            .at(self.path)?;
        Ok(sector)
    }

    fn write(&mut self, lba: u32, sector: &[u8; SECTOR]) -> Result<()> {
        self.file
            .seek(SeekFrom::Start(u64::from(lba) * SECTOR as u64))
            .and_then(|_| self.file.write_all(sector))
            .at(self.path)
    }

    /// Reads the descriptor at `lba`, checking its tag identifier.
    fn descriptor(&mut self, lba: u32, tag: u16, what: &str) -> Result<[u8; SECTOR]> {
        let sector = self.read(lba)?;
        if le16(&sector, 0) != tag {
            return Err(self.layout(format!("no {what} at sector {lba}")));
        }
        Ok(sector)
    }

    /// Fixes the UDF descriptors and returns the partition.
    fn fix_udf(&mut self, epoch: u64, fixups: &mut Fixups) -> Result<Partition> {
        let anchor = self.descriptor(ANCHOR_LBA, TAG_ANCHOR, "anchor volume descriptor")?;
        let sequences = [
            (le32(&anchor, 20), le32(&anchor, 16)),
            (le32(&anchor, 28), le32(&anchor, 24)),
        ];
        let time = udf_timestamp(epoch);
        let mut partition = None;
        let mut volume = None;
        for (start, length) in sequences {
            let mut found_primary = false;
            for lba in start..start + length / SECTOR as u32 {
                let mut sector = self.read(lba)?;
                match le16(&sector, 0) {
                    TAG_PRIMARY_VOLUME => {
                        self.fix_volume_set(&mut sector, lba, epoch)?;
                        sector[PVD_RECORDING_TIME..PVD_RECORDING_TIME + 12].copy_from_slice(&time);
                        retag(&mut sector);
                        self.write(lba, &sector)?;
                        fixups.udf_descriptors += 1;
                        found_primary = true;
                    }
                    TAG_PARTITION => {
                        let start = le32(&sector, 188);
                        partition = Some(Partition {
                            start,
                            end: start + le32(&sector, 192),
                        });
                    }
                    TAG_LOGICAL_VOLUME => {
                        // The integrity sequence extent, and the file set descriptor's
                        // block in the partition.
                        volume = Some((le32(&sector, 436), le32(&sector, 252)));
                    }
                    TAG_TERMINATING => break,
                    _ => {}
                }
            }
            if !found_primary {
                return Err(self.layout(format!(
                    "no primary volume descriptor in the sequence at sector {start}"
                )));
            }
        }
        let partition = partition.ok_or_else(|| self.layout("no partition descriptor"))?;
        let (integrity, file_set) =
            volume.ok_or_else(|| self.layout("no logical volume descriptor"))?;

        let file_set = partition.start + file_set;
        for (lba, tag, what) in [
            (
                integrity,
                TAG_INTEGRITY,
                "logical volume integrity descriptor",
            ),
            (file_set, TAG_FILE_SET, "file set descriptor"),
        ] {
            let mut sector = self.descriptor(lba, tag, what)?;
            sector[RECORDING_TIME..RECORDING_TIME + 12].copy_from_slice(&time);
            retag(&mut sector);
            self.write(lba, &sector)?;
            fixups.udf_descriptors += 1;
        }
        Ok(partition)
    }

    /// Replaces the unique part of the volume set identifier of the primary volume
    /// descriptor `sector`, at `lba`, with the epoch and zero processor time.
    fn fix_volume_set(&self, sector: &mut [u8; SECTOR], lba: u32, epoch: u64) -> Result<()> {
        let unique = VOLUME_SET_UNIQUE..VOLUME_SET_UNIQUE + 16;
        if sector[VOLUME_SET_UNIQUE - 1] != 8
            || !sector[unique.clone()].iter().all(u8::is_ascii_hexdigit)
        {
            return Err(self.layout(format!(
                "the volume set identifier at sector {lba} is not 16 hexadecimal digits"
            )));
        }
        // genisoimage writes the low 32 bits of the start time.
        let start = epoch & u64::from(u32::MAX);
        sector[unique].copy_from_slice(format!("{start:08X}{:08X}", 0).as_bytes());
        Ok(())
    }

    /// Zeroes every sector from `VIDEO_TS.IFO` to the end of the last title set that
    /// no `VIDEO_TS` file fills.
    fn zero_padding(&mut self, partition: Partition, fixups: &mut Fixups) -> Result<()> {
        let mut files = {
            let iso = SourceIso::new(&mut self.file).map_err(|source| Error::Iso {
                path: self.path.to_owned(),
                source,
            })?;
            iso.entries()
                .iter()
                .filter(|e| e.kind == EntryKind::File)
                .filter_map(|e| {
                    let name = e.path.strip_prefix("VIDEO_TS/")?;
                    let sectors = e.extent.length.div_ceil(SECTOR as u32);
                    Some((e.extent.lba, e.extent.lba + sectors, name.to_owned()))
                })
                .collect::<Vec<_>>()
        };
        files.sort();
        let Some((first, _, name)) = files.first() else {
            return Err(self.layout("no files in VIDEO_TS"));
        };
        if name != "VIDEO_TS.IFO" {
            return Err(self.layout(format!("{name} comes before VIDEO_TS.IFO")));
        }
        let first = *first;

        // The last sector of the video manager or title set, relative to its IFO, is at
        // byte 12 of the IFO.
        let mut end = 0;
        for (start, stop, name) in &files {
            end = end.max(*stop);
            if name.ends_with(".IFO") {
                let ifo = self.read(*start)?;
                end = end.max(start + be32(&ifo, 12) + 1);
            }
        }
        if first < partition.start || end > partition.end {
            return Err(self.layout(format!(
                "VIDEO_TS (sectors {first} to {end}) is not inside the UDF partition \
                 (sectors {} to {})",
                partition.start, partition.end
            )));
        }

        let zero = [0; SECTOR];
        let mut files = files.iter().peekable();
        let mut lba = first;
        while lba < end {
            // Skip files that end before `lba`; step over the one that covers it.
            while files.next_if(|(_, stop, _)| *stop <= lba).is_some() {}
            if let Some((start, stop, _)) = files.peek()
                && *start <= lba
            {
                lba = *stop;
                continue;
            }
            fixups.pad_sectors += 1;
            if self.read(lba)? != zero {
                fixups.dirty_pad_sectors += 1;
                self.write(lba, &zero)?;
            }
            lba += 1;
        }
        Ok(())
    }
}

fn le16(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([bytes[at], bytes[at + 1]])
}

fn le32(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().expect("4 bytes"))
}

fn be32(bytes: &[u8], at: usize) -> u32 {
    u32::from_be_bytes(bytes[at..at + 4].try_into().expect("4 bytes"))
}

/// Recomputes the CRC and checksum of the descriptor tag at the start of `sector`,
/// over the CRC length the tag already gives (ECMA-167 3/7.2).
fn retag(sector: &mut [u8; SECTOR]) {
    let length = usize::from(le16(sector, 10));
    let crc = crc_ccitt(&sector[16..16 + length]);
    sector[8..10].copy_from_slice(&crc.to_le_bytes());
    sector[4] = 0;
    sector[4] = sector[..16].iter().fold(0, |sum, b| sum.wrapping_add(*b));
}

/// CRC-CCITT (polynomial 0x1021, initial value 0), as used by UDF descriptor tags.
fn crc_ccitt(bytes: &[u8]) -> u16 {
    bytes.iter().fold(0, |crc, &b| {
        let mut crc = crc ^ (u16::from(b) << 8);
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 {
                (crc << 1) ^ 0x1021
            } else {
                crc << 1
            };
        }
        crc
    })
}

/// The UDF timestamp of `epoch`, in UTC, as genisoimage writes it with `TZ=UTC`: local
/// time with a zero offset, no fractions of a second.
fn udf_timestamp(epoch: u64) -> [u8; 12] {
    let (year, month, day) = civil_date(epoch / 86_400);
    let seconds = epoch % 86_400;
    let mut ts = [0; 12];
    ts[0..2].copy_from_slice(&0x1000_u16.to_le_bytes());
    ts[2..4].copy_from_slice(&year.to_le_bytes());
    ts[4] = month;
    ts[5] = day;
    ts[6] = u8::try_from(seconds / 3600).expect("below 24");
    ts[7] = u8::try_from(seconds / 60 % 60).expect("below 60");
    ts[8] = u8::try_from(seconds % 60).expect("below 60");
    ts
}

/// The year, month and day of `days` after 1970-01-01, in the proleptic Gregorian
/// calendar, for dates up to [`MAX_EPOCH`](crate::MAX_EPOCH).
fn civil_date(days: u64) -> (u16, u8, u8) {
    // Days since 0000-03-01, split into 400-year eras.
    let z = days + 719_468;
    let era = z / 146_097;
    let doe = z % 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + u64::from(month <= 2);
    (
        u16::try_from(year).expect("a supported year"),
        u8::try_from(month).expect("a month"),
        u8::try_from(day).expect("a day"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn civil_dates() {
        assert_eq!(civil_date(0), (1970, 1, 1));
        assert_eq!(civil_date(11_016), (2000, 2, 29));
        assert_eq!(civil_date(11_017), (2000, 3, 1));
        assert_eq!(civil_date(crate::MAX_EPOCH / 86_400), (2155, 12, 31));
    }

    #[test]
    fn timestamps_are_utc_without_fractions() {
        assert_eq!(
            udf_timestamp(1_000_000_000),
            [0x00, 0x10, 0xd1, 0x07, 9, 9, 1, 46, 40, 0, 0, 0]
        );
    }

    #[test]
    fn crc_matches_the_check_value() {
        // CRC-16/XMODEM, which is the same CRC.
        assert_eq!(crc_ccitt(b"123456789"), 0x31c3);
    }

    #[test]
    fn retag_sets_crc_and_checksum() {
        let mut sector = [0; SECTOR];
        sector[0] = 1;
        sector[10] = 9;
        sector[16..25].copy_from_slice(b"123456789");
        retag(&mut sector);
        assert_eq!(&sector[8..10], &[0xc3, 0x31]);
        let sum = sector[..16]
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != 4)
            .fold(0_u8, |s, (_, b)| s.wrapping_add(*b));
        assert_eq!(sector[4], sum);
    }
}
