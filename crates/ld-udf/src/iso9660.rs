//! ISO 9660 structures (ECMA-119) the native writer records: the primary volume
//! descriptor, the set terminator, directory records and path tables. Interchange
//! level 1 names (`VIDEO_TS.IFO;1`), no extensions.

use crate::VOLUME_ID;
use crate::udf::civil_date;

/// The size of a sector, and of a logical block.
const BLOCK: u32 = 2048;

/// The file flag of a directory (ECMA-119 9.1.6).
const DIRECTORY: u8 = 0x02;

/// Writes `value` both little- and big-endian (ECMA-119 7.2.3).
fn both16(field: &mut [u8], value: u16) {
    field[0..2].copy_from_slice(&value.to_le_bytes());
    field[2..4].copy_from_slice(&value.to_be_bytes());
}

/// Writes `value` both little- and big-endian (ECMA-119 7.3.3).
fn both32(field: &mut [u8], value: u32) {
    field[0..4].copy_from_slice(&value.to_le_bytes());
    field[4..8].copy_from_slice(&value.to_be_bytes());
}

/// Writes `text` into `field`, padded with spaces (ECMA-119 7.4).
fn padded(field: &mut [u8], text: &str) {
    field.fill(b' ');
    field[..text.len()].copy_from_slice(text.as_bytes());
}

/// The year, month, day, hour, minute and second of `epoch`, in UTC.
fn date_time(epoch: u64) -> (u16, u8, u8, u8, u8, u8) {
    let (year, month, day) = civil_date(epoch / 86_400);
    let seconds = epoch % 86_400;
    let part = |n: u64| u8::try_from(n).expect("below 60");
    (
        year,
        month,
        day,
        part(seconds / 3600),
        part(seconds / 60 % 60),
        part(seconds % 60),
    )
}

/// The recording date and time of a directory record for `epoch` (ECMA-119 9.1.5):
/// years since 1900, month, day, hour, minute, second, offset from UTC.
pub(crate) fn record_date(epoch: u64) -> [u8; 7] {
    let (year, month, day, hour, minute, second) = date_time(epoch);
    let year = u8::try_from(year - 1900).expect("up to 2155");
    [year, month, day, hour, minute, second, 0]
}

/// A volume descriptor date and time for `epoch` (ECMA-119 8.4.26.1): digits for the
/// year to the hundredths of a second, then the offset from UTC.
pub(crate) fn volume_date(epoch: u64) -> [u8; 17] {
    let (year, month, day, hour, minute, second) = date_time(epoch);
    let text = format!("{year:04}{month:02}{day:02}{hour:02}{minute:02}{second:02}00");
    let mut date = [0; 17];
    date[..16].copy_from_slice(text.as_bytes());
    date
}

/// The bytes the directory record of an identifier of `len` bytes takes: 33, the
/// identifier, and a padding byte if its length is even.
pub(crate) fn record_length(len: usize) -> usize {
    33 + len + usize::from(len.is_multiple_of(2))
}

/// A directory record (ECMA-119 9.1) for `identifier` (`[0]` for the directory
/// itself, `[1]` for its parent), `length` bytes from sector `extent`.
pub(crate) fn directory_record(
    identifier: &[u8],
    extent: u32,
    length: u32,
    directory: bool,
    epoch: u64,
) -> Vec<u8> {
    let mut r = vec![0; record_length(identifier.len())];
    r[0] = u8::try_from(r.len()).expect("under 256");
    both32(&mut r[2..], extent);
    both32(&mut r[10..], length);
    r[18..25].copy_from_slice(&record_date(epoch));
    r[25] = if directory { DIRECTORY } else { 0 };
    both16(&mut r[28..], 1);
    r[32] = u8::try_from(identifier.len()).expect("under 256");
    r[33..33 + identifier.len()].copy_from_slice(identifier);
    r
}

/// The bytes the path table record of a directory called `name` takes (ECMA-119 9.4):
/// 8, the name, and a padding byte if its length is odd.
pub(crate) fn path_record_length(name: &[u8]) -> usize {
    8 + name.len() + name.len() % 2
}

/// A path table record (ECMA-119 9.4) for the directory `name` (`[0]` for the root) at
/// sector `extent`, whose parent is directory number `parent`, in the byte order of
/// the L table (little-endian) or the M table (big-endian).
pub(crate) fn path_record(name: &[u8], extent: u32, parent: u16, big_endian: bool) -> Vec<u8> {
    let mut r = vec![0; path_record_length(name)];
    r[0] = u8::try_from(name.len()).expect("under 256");
    if big_endian {
        r[2..6].copy_from_slice(&extent.to_be_bytes());
        r[6..8].copy_from_slice(&parent.to_be_bytes());
    } else {
        r[2..6].copy_from_slice(&extent.to_le_bytes());
        r[6..8].copy_from_slice(&parent.to_le_bytes());
    }
    r[8..8 + name.len()].copy_from_slice(name);
    r
}

/// Where the primary volume descriptor points.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Volume {
    /// The epoch everything is dated at.
    pub epoch: u64,
    /// The sectors of the volume.
    pub sectors: u32,
    /// The bytes of each path table.
    pub path_table_size: u32,
    /// The sector of the L path table.
    pub l_path_table: u32,
    /// The sector of the M path table.
    pub m_path_table: u32,
    /// The sector of the root directory.
    pub root: u32,
    /// The bytes of the root directory.
    pub root_length: u32,
}

/// The primary volume descriptor (ECMA-119 8.4): volume, volume set and application
/// identifier [`VOLUME_ID`], the other identifiers empty, created, modified and
/// effective at the epoch, never expiring.
pub(crate) fn primary_volume(volume: &Volume) -> Vec<u8> {
    let mut d = vec![0; BLOCK as usize];
    d[0] = 1;
    d[1..6].copy_from_slice(b"CD001");
    d[6] = 1;
    padded(&mut d[8..40], "");
    padded(&mut d[40..72], VOLUME_ID);
    both32(&mut d[80..], volume.sectors);
    both16(&mut d[120..], 1);
    both16(&mut d[124..], 1);
    both16(
        &mut d[128..],
        u16::try_from(BLOCK).expect("a 2048-byte block"),
    );
    both32(&mut d[132..], volume.path_table_size);
    d[140..144].copy_from_slice(&volume.l_path_table.to_le_bytes());
    d[148..152].copy_from_slice(&volume.m_path_table.to_be_bytes());
    let root = directory_record(&[0], volume.root, volume.root_length, true, volume.epoch);
    d[156..190].copy_from_slice(&root);
    padded(&mut d[190..318], VOLUME_ID);
    padded(&mut d[318..446], "");
    padded(&mut d[446..574], "");
    padded(&mut d[574..702], VOLUME_ID);
    padded(&mut d[702..739], "");
    padded(&mut d[739..776], "");
    padded(&mut d[776..813], "");
    let date = volume_date(volume.epoch);
    d[813..830].copy_from_slice(&date);
    d[830..847].copy_from_slice(&date);
    d[847..863].fill(b'0');
    d[864..881].copy_from_slice(&date);
    d[881] = 1;
    // The application use area, spaces as genisoimage writes it.
    d[883..1395].fill(b' ');
    d
}

/// The volume descriptor set terminator (ECMA-119 8.3).
pub(crate) fn terminator() -> Vec<u8> {
    let mut d = vec![0; BLOCK as usize];
    d[0] = 255;
    d[1..6].copy_from_slice(b"CD001");
    d[6] = 1;
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(text: &str) -> Vec<u8> {
        text.split_whitespace()
            .map(|b| u8::from_str_radix(b, 16).unwrap())
            .collect()
    }

    #[test]
    fn dates_are_utc() {
        assert_eq!(record_date(1_000_000_000), [101, 9, 9, 1, 46, 40, 0]);
        assert_eq!(&volume_date(1_000_000_000), b"2001090901464000\0");
        assert_eq!(&volume_date(crate::MAX_EPOCH), b"2155123123595900\0");
    }

    #[test]
    fn a_file_record_is_padded_to_an_even_length() {
        let record = directory_record(b"VIDEO_TS.IFO;1", 0x119, 4096, false, 1_000_000_000);
        assert_eq!(
            record,
            hex(
                "30 00 19 01 00 00 00 00 01 19 00 10 00 00 00 00 10 00 65 09 09 01 2e 28 \
                 00 00 00 00 01 00 00 01 0e 56 49 44 45 4f 5f 54 53 2e 49 46 4f 3b 31 00"
            )
        );
        assert_eq!(record_length(1), 34);
        assert_eq!(record_length(8), 42);
    }

    #[test]
    fn path_records_come_in_both_byte_orders() {
        assert_eq!(
            path_record(b"AUDIO_TS", 0x118, 1, false),
            hex("08 00 18 01 00 00 01 00 41 55 44 49 4f 5f 54 53")
        );
        assert_eq!(
            path_record(b"AUDIO_TS", 0x118, 1, true),
            hex("08 00 00 00 01 18 00 01 41 55 44 49 4f 5f 54 53")
        );
        assert_eq!(
            path_record(&[0], 0x116, 1, false),
            hex("01 00 16 01 00 00 01 00 00 00")
        );
    }

    #[test]
    fn the_primary_volume_descriptor_names_the_disc() {
        let d = primary_volume(&Volume {
            epoch: 1_000_000_000,
            sectors: 333,
            path_table_size: 42,
            l_path_table: 274,
            m_path_table: 275,
            root: 276,
            root_length: 2048,
        });
        assert_eq!(&d[..8], b"\x01CD001\x01\0");
        assert!(d[8..40].iter().all(|b| *b == b' '));
        assert_eq!(&d[40..72], b"LINKING_DISC                    ");
        assert_eq!(&d[80..88], &hex("4d 01 00 00 00 00 01 4d")[..]);
        assert_eq!(
            &d[120..132],
            &hex("01 00 00 01 01 00 00 01 00 08 08 00")[..]
        );
        assert_eq!(
            &d[132..156],
            &hex("2a 00 00 00 00 00 00 2a 12 01 00 00 00 00 00 00 00 00 01 13 00 00 00 00")[..]
        );
        assert_eq!(
            &d[156..190],
            &directory_record(&[0], 276, 2048, true, 1_000_000_000)[..]
        );
        assert_eq!(&d[190..202], b"LINKING_DISC");
        assert_eq!(&d[574..586], b"LINKING_DISC");
        assert_eq!(&d[847..864], b"0000000000000000\0", "no expiration");
        assert_eq!(&d[864..881], b"2001090901464000\0", "effective");
        assert_eq!(d[881], 1);
        assert!(d[1395..].iter().all(|b| *b == 0));
        assert_eq!(&terminator()[..7], b"\xffCD001\x01");
    }
}
