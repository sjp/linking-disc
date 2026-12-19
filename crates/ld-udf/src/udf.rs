//! UDF descriptors (ECMA-167, as profiled by OSTA UDF 1.02): the tags and timestamps
//! both writers need, and the descriptors the native writer records.
//!
//! Every descriptor is built at its full recorded length, tagged last: the tag's CRC
//! covers everything after the tag, and its checksum the tag itself.

use crate::VOLUME_ID;

/// Descriptor tag identifiers (ECMA-167 3/7.2.1 and 4/7.2.1).
pub(crate) mod tag {
    pub const PRIMARY_VOLUME: u16 = 1;
    pub const ANCHOR: u16 = 2;
    pub const IMPLEMENTATION_USE: u16 = 4;
    pub const PARTITION: u16 = 5;
    pub const LOGICAL_VOLUME: u16 = 6;
    pub const UNALLOCATED_SPACE: u16 = 7;
    pub const TERMINATING: u16 = 8;
    pub const INTEGRITY: u16 = 9;
    pub const FILE_SET: u16 = 256;
    pub const FILE_IDENTIFIER: u16 = 257;
    pub const FILE_ENTRY: u16 = 261;
}

/// The descriptor version of NSR02 volumes, which UDF 1.02 records.
const DESCRIPTOR_VERSION: u16 = 2;

/// The UDF revision, 1.02, as UDF records it.
const UDF_REVISION: u16 = 0x0102;

/// The size of a sector, and of a logical block.
const BLOCK: u32 = 2048;

/// The bytes a file entry takes before its allocation descriptor.
const FILE_ENTRY_HEADER: usize = 176;

/// File identifier characteristics (ECMA-167 4/14.4.3).
const FID_DIRECTORY: u8 = 0x02;
const FID_PARENT: u8 = 0x08;

/// ICB file types (ECMA-167 4/14.6.6).
const FILE_TYPE_DIRECTORY: u8 = 4;
const FILE_TYPE_FILE: u8 = 5;

/// ICB flags (ECMA-167 4/14.6.8): short allocation descriptors, non-relocatable,
/// archive, contiguous.
const ICB_FLAGS: u16 = 0x0230;

/// Permissions (ECMA-167 4/14.9.5): everyone may read files, and read and search
/// directories.
const FILE_PERMISSIONS: u32 = 0x1084;
const DIRECTORY_PERMISSIONS: u32 = 0x14a5;

/// Domain flags of the domain identifier (UDF 2.1.5.3): hard and soft write-protected.
const DOMAIN_WRITE_PROTECTED: u8 = 0x03;

fn put16(bytes: &mut [u8], at: usize, value: u16) {
    bytes[at..at + 2].copy_from_slice(&value.to_le_bytes());
}

fn put32(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

fn put64(bytes: &mut [u8], at: usize, value: u64) {
    bytes[at..at + 8].copy_from_slice(&value.to_le_bytes());
}

/// Fills in the tag of `descriptor`, which must be at its full recorded length:
/// identifier `id`, at `location` (a sector, or a logical block of the partition for
/// the file set and the descriptors of files), CRC over the rest of the descriptor
/// (ECMA-167 3/7.2).
pub(crate) fn finish(descriptor: &mut [u8], id: u16, location: u32) {
    put16(descriptor, 0, id);
    put16(descriptor, 2, DESCRIPTOR_VERSION);
    // The tag serial number stays 0.
    put16(
        descriptor,
        10,
        u16::try_from(descriptor.len() - 16).expect("a descriptor is under 64 KiB"),
    );
    put32(descriptor, 12, location);
    retag(descriptor);
}

/// Writes `text` into `field` as a dstring of 8-bit OSTA compressed Unicode (ECMA-167
/// 1/7.2.12, UDF 2.1.3): the compression ID, the characters, zeros, and in the last
/// byte the length used. An empty string is all zeros.
pub(crate) fn dstring(field: &mut [u8], text: &str) {
    field.fill(0);
    if text.is_empty() {
        return;
    }
    let last = field.len() - 1;
    assert!(text.is_ascii() && text.len() < last, "{text} does not fit");
    field[0] = 8;
    field[1..=text.len()].copy_from_slice(text.as_bytes());
    field[last] = u8::try_from(text.len() + 1).expect("under 256");
}

/// Writes the OSTA CS0 character set specification (UDF 2.1.2) into `field`.
fn charspec(field: &mut [u8]) {
    field[..64].fill(0);
    field[1..24].copy_from_slice(b"OSTA Compressed Unicode");
}

/// Writes an entity identifier (ECMA-167 1/7.4) into `field`.
fn regid(field: &mut [u8], flags: u8, identifier: &str, suffix: &[u8]) {
    field[..32].fill(0);
    field[0] = flags;
    field[1..=identifier.len()].copy_from_slice(identifier.as_bytes());
    field[24..24 + suffix.len()].copy_from_slice(suffix);
}

/// The domain identifier (UDF 2.1.5.2): UDF 1.02, write-protected.
fn domain_id(field: &mut [u8]) {
    let [low, high] = UDF_REVISION.to_le_bytes();
    regid(
        field,
        0,
        "*OSTA UDF Compliant",
        &[low, high, DOMAIN_WRITE_PROTECTED],
    );
}

/// A UDF identifier with the UDF revision as its suffix, the operating system left
/// undefined (UDF 2.1.5.3).
fn udf_id(field: &mut [u8], identifier: &str) {
    regid(field, 0, identifier, &UDF_REVISION.to_le_bytes());
}

/// The implementation identifier of everything this writer records.
fn implementation_id(field: &mut [u8]) {
    regid(field, 0, &format!("*{VOLUME_ID}"), &[]);
}

/// An extent descriptor (ECMA-167 3/7.1): `length` bytes from sector `location`.
fn extent_ad(field: &mut [u8], length: u32, location: u32) {
    put32(field, 0, length);
    put32(field, 4, location);
}

/// A long allocation descriptor (ECMA-167 4/14.14.2) of `length` bytes at `block` of
/// the partition, with the low 32 bits of the file's unique ID in its implementation
/// use (UDF 2.3.4.3).
fn long_ad(field: &mut [u8], length: u32, block: u32, unique: u32) {
    field[..16].fill(0);
    put32(field, 0, length);
    put32(field, 4, block);
    // Partition reference number 0 at 8, flags 0 at 10.
    put32(field, 12, unique);
}

/// A volume descriptor sequence: the sectors of its six descriptors.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Sequence {
    /// The first sector.
    pub start: u32,
}

impl Sequence {
    /// The sectors a sequence is given, as genisoimage does: room to spare.
    pub const SECTORS: u32 = 16;
}

/// What the descriptors of a volume need to know about it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Volume {
    /// The epoch everything is dated at.
    pub epoch: u64,
    /// The first sector of the partition.
    pub partition_start: u32,
    /// The sectors of the partition.
    pub partition_length: u32,
    /// The first sector of the logical volume integrity sequence.
    pub integrity: u32,
}

/// The anchor volume descriptor pointer at `location` (ECMA-167 3/10.2).
pub(crate) fn anchor(location: u32, main: Sequence, reserve: Sequence) -> Vec<u8> {
    let mut d = vec![0; 512];
    extent_ad(&mut d[16..], Sequence::SECTORS * BLOCK, main.start);
    extent_ad(&mut d[24..], Sequence::SECTORS * BLOCK, reserve.start);
    finish(&mut d, tag::ANCHOR, location);
    d
}

/// The volume descriptor sequence starting at `sequence`: primary volume,
/// implementation use volume, partition, logical volume, unallocated space and
/// terminating descriptor, one per sector.
pub(crate) fn volume_descriptors(volume: &Volume, sequence: Sequence) -> Vec<Vec<u8>> {
    let at = |n: u32| sequence.start + n;
    let time = udf_timestamp(volume.epoch);

    // Primary volume descriptor (ECMA-167 3/10.1).
    let mut primary = vec![0; 512];
    put32(&mut primary, 16, 0);
    dstring(&mut primary[24..56], VOLUME_ID);
    put16(&mut primary, 56, 1);
    put16(&mut primary, 58, 1);
    put16(&mut primary, 60, 2);
    put16(&mut primary, 62, 2);
    put32(&mut primary, 64, 1);
    put32(&mut primary, 68, 1);
    // The volume set identifier starts with 16 hexadecimal digits that should be unique
    // (UDF 2.2.2.5): here the low 32 bits of the epoch and zeros, as the image
    // genisoimage writes is normalised to.
    let start = volume.epoch & u64::from(u32::MAX);
    dstring(
        &mut primary[72..200],
        &format!("{start:08X}{:08X}{VOLUME_ID}", 0),
    );
    charspec(&mut primary[200..]);
    charspec(&mut primary[264..]);
    primary[376..388].copy_from_slice(&time);
    implementation_id(&mut primary[388..]);
    finish(&mut primary, tag::PRIMARY_VOLUME, at(0));

    // Implementation use volume descriptor with the logical volume information
    // (ECMA-167 3/10.4, UDF 2.2.7).
    let mut implementation = vec![0; 512];
    put32(&mut implementation, 16, 1);
    udf_id(&mut implementation[20..], "*UDF LV Info");
    charspec(&mut implementation[52..]);
    dstring(&mut implementation[116..244], VOLUME_ID);
    implementation_id(&mut implementation[352..]);
    finish(&mut implementation, tag::IMPLEMENTATION_USE, at(1));

    // Partition descriptor (ECMA-167 3/10.5): partition 0, allocated, read-only.
    let mut partition = vec![0; 512];
    put32(&mut partition, 16, 2);
    put16(&mut partition, 20, 1);
    put16(&mut partition, 22, 0);
    // The partition contents identifier, marked protected as genisoimage does.
    regid(&mut partition[24..], 0x02, "+NSR02", &[]);
    put32(&mut partition, 184, 1);
    put32(&mut partition, 188, volume.partition_start);
    put32(&mut partition, 192, volume.partition_length);
    implementation_id(&mut partition[196..]);
    finish(&mut partition, tag::PARTITION, at(2));

    // Logical volume descriptor (ECMA-167 3/10.6) with one type 1 partition map.
    let mut logical = vec![0; 446];
    put32(&mut logical, 16, 3);
    charspec(&mut logical[20..]);
    dstring(&mut logical[84..212], VOLUME_ID);
    put32(&mut logical, 212, BLOCK);
    domain_id(&mut logical[216..]);
    // The file set descriptor and its terminating descriptor, from block 0.
    long_ad(&mut logical[248..], 2 * BLOCK, 0, 0);
    put32(&mut logical, 264, 6);
    put32(&mut logical, 268, 1);
    implementation_id(&mut logical[272..]);
    extent_ad(&mut logical[432..], 2 * BLOCK, volume.integrity);
    logical[440..446].copy_from_slice(&[1, 6, 1, 0, 0, 0]);
    finish(&mut logical, tag::LOGICAL_VOLUME, at(3));

    // Unallocated space descriptor (ECMA-167 3/10.8): none.
    let mut unallocated = vec![0; 24];
    put32(&mut unallocated, 16, 4);
    finish(&mut unallocated, tag::UNALLOCATED_SPACE, at(4));

    vec![
        primary,
        implementation,
        partition,
        logical,
        unallocated,
        terminating(at(5)),
    ]
}

/// A terminating descriptor at `location` (ECMA-167 3/10.9, 4/14.2).
pub(crate) fn terminating(location: u32) -> Vec<u8> {
    let mut d = vec![0; 512];
    finish(&mut d, tag::TERMINATING, location);
    d
}

/// The closed logical volume integrity descriptor at the volume's integrity sector
/// (ECMA-167 3/10.10, UDF 2.2.6), for a volume of `files` files and `directories`
/// directories whose next unique ID would be `next_unique`.
pub(crate) fn integrity(
    volume: &Volume,
    next_unique: u64,
    files: u32,
    directories: u32,
) -> Vec<u8> {
    let mut d = vec![0; 134];
    d[16..28].copy_from_slice(&udf_timestamp(volume.epoch));
    put32(&mut d, 28, 1);
    put64(&mut d, 40, next_unique);
    put32(&mut d, 72, 1);
    put32(&mut d, 76, 46);
    // No free space in the partition.
    put32(&mut d, 80, 0);
    put32(&mut d, 84, volume.partition_length);
    implementation_id(&mut d[88..]);
    put32(&mut d, 120, files);
    put32(&mut d, 124, directories);
    put16(&mut d, 128, UDF_REVISION);
    put16(&mut d, 130, UDF_REVISION);
    put16(&mut d, 132, UDF_REVISION);
    finish(&mut d, tag::INTEGRITY, volume.integrity);
    d
}

/// The file set descriptor at block 0 of the partition (ECMA-167 4/14.1), the root
/// directory's file entry at block `root`.
pub(crate) fn file_set(volume: &Volume, root: u32) -> Vec<u8> {
    let mut d = vec![0; 512];
    d[16..28].copy_from_slice(&udf_timestamp(volume.epoch));
    put16(&mut d, 28, 3);
    put16(&mut d, 30, 3);
    put32(&mut d, 32, 1);
    put32(&mut d, 36, 1);
    charspec(&mut d[48..]);
    dstring(&mut d[112..240], VOLUME_ID);
    charspec(&mut d[240..]);
    dstring(&mut d[304..336], VOLUME_ID);
    long_ad(&mut d[400..], BLOCK, root, 0);
    domain_id(&mut d[416..]);
    finish(&mut d, tag::FILE_SET, 0);
    d
}

/// A file or directory, as its file entry records it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Entry {
    /// Whether it is a directory.
    pub directory: bool,
    /// Its length in bytes: for a directory, of its file identifier descriptors.
    pub length: u64,
    /// The block of the partition its data starts at.
    pub data: u32,
    /// The number of file identifier descriptors that point to it.
    pub links: u16,
    /// Its unique ID (0 for the root directory, 16 and up for the rest).
    pub unique: u64,
}

/// The file entry at `block` of the partition for `entry` (ECMA-167 4/14.9), with one
/// short allocation descriptor for its data, none if it is empty.
pub(crate) fn file_entry(volume: &Volume, block: u32, entry: &Entry) -> Vec<u8> {
    let descriptors = if entry.length == 0 { 0 } else { 8 };
    let mut d = vec![0; FILE_ENTRY_HEADER + descriptors];
    // ICB tag (ECMA-167 4/14.6): strategy 4, one entry.
    put16(&mut d, 20, 4);
    put16(&mut d, 24, 1);
    d[27] = if entry.directory {
        FILE_TYPE_DIRECTORY
    } else {
        FILE_TYPE_FILE
    };
    put16(&mut d, 34, ICB_FLAGS);
    // No owner or group (UDF 3.3.3.1, 3.3.3.2).
    put32(&mut d, 36, u32::MAX);
    put32(&mut d, 40, u32::MAX);
    put32(
        &mut d,
        44,
        if entry.directory {
            DIRECTORY_PERMISSIONS
        } else {
            FILE_PERMISSIONS
        },
    );
    put16(&mut d, 48, entry.links);
    put64(&mut d, 56, entry.length);
    put64(&mut d, 64, entry.length.div_ceil(u64::from(BLOCK)));
    let time = udf_timestamp(volume.epoch);
    for at in [72, 84, 96] {
        d[at..at + 12].copy_from_slice(&time);
    }
    put32(&mut d, 108, 1);
    implementation_id(&mut d[128..]);
    put64(&mut d, 160, entry.unique);
    put32(
        &mut d,
        172,
        u32::try_from(descriptors).expect("one descriptor"),
    );
    if descriptors > 0 {
        // A short allocation descriptor (ECMA-167 4/14.14.1): recorded and allocated,
        // the length in the low 30 bits.
        let length = u32::try_from(entry.length).expect("at most MAX_FILE_SIZE");
        assert!(length < 1 << 30, "one extent holds under 1 GiB");
        put32(&mut d, FILE_ENTRY_HEADER, length);
        put32(&mut d, FILE_ENTRY_HEADER + 4, entry.data);
    }
    finish(&mut d, tag::FILE_ENTRY, block);
    d
}

/// What a file identifier descriptor points to.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Identifier<'a> {
    /// The name, or `None` for the parent directory.
    pub name: Option<&'a str>,
    /// Whether it names a directory.
    pub directory: bool,
    /// The block of the partition its file entry is at.
    pub entry: u32,
    /// Its unique ID.
    pub unique: u64,
}

/// The bytes the file identifier descriptor of `name` takes (ECMA-167 4/14.4): 38,
/// the name with its compression ID, padded to a multiple of 4.
pub(crate) fn identifier_length(name: Option<&str>) -> usize {
    (38 + name.map_or(0, |n| n.len() + 1)).next_multiple_of(4)
}

/// The file identifier descriptor of `id` (ECMA-167 4/14.4), starting in `block` of
/// the partition.
pub(crate) fn file_identifier(block: u32, id: &Identifier<'_>) -> Vec<u8> {
    let mut d = vec![0; identifier_length(id.name)];
    put16(&mut d, 16, 1);
    d[18] = match (id.name, id.directory) {
        (None, _) => FID_PARENT | FID_DIRECTORY,
        (Some(_), true) => FID_DIRECTORY,
        (Some(_), false) => 0,
    };
    let unique = u32::try_from(id.unique & u64::from(u32::MAX)).expect("32 bits");
    long_ad(
        &mut d[20..],
        BLOCK,
        id.entry,
        if id.name.is_some() { unique } else { 0 },
    );
    if let Some(name) = id.name {
        assert!(name.is_ascii() && name.len() < 255, "{name}");
        d[19] = u8::try_from(name.len() + 1).expect("under 256");
        d[38] = 8;
        d[39..39 + name.len()].copy_from_slice(name.as_bytes());
    }
    finish(&mut d, tag::FILE_IDENTIFIER, block);
    d
}

/// Volume recognition sequence (ECMA-167 2/9.1): the beginning, NSR02 and terminating
/// extended area descriptors, one per sector.
pub(crate) fn recognition_sequence() -> [[u8; 7]; 3] {
    [*b"\0BEA01\x01", *b"\0NSR02\x01", *b"\0TEA01\x01"]
}

/// Recomputes the CRC and checksum of the descriptor tag at the start of `descriptor`,
/// over the CRC length the tag already gives (ECMA-167 3/7.2).
pub(crate) fn retag(descriptor: &mut [u8]) {
    let length = usize::from(u16::from_le_bytes([descriptor[10], descriptor[11]]));
    let crc = crc_ccitt(&descriptor[16..16 + length]);
    descriptor[8..10].copy_from_slice(&crc.to_le_bytes());
    descriptor[4] = 0;
    descriptor[4] = descriptor[..16]
        .iter()
        .fold(0, |sum: u8, b| sum.wrapping_add(*b));
}

/// CRC-CCITT (polynomial 0x1021, initial value 0), as used by UDF descriptor tags.
pub(crate) fn crc_ccitt(bytes: &[u8]) -> u16 {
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

/// The UDF timestamp of `epoch` (ECMA-167 1/7.3): UTC, as a local time with a zero
/// offset, no fractions of a second.
pub(crate) fn udf_timestamp(epoch: u64) -> [u8; 12] {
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
pub(crate) fn civil_date(days: u64) -> (u16, u8, u8) {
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

    fn hex(text: &str) -> Vec<u8> {
        text.split_whitespace()
            .map(|b| u8::from_str_radix(b, 16).unwrap())
            .collect()
    }

    /// Whether the tag at the start of `descriptor` is consistent, checked without
    /// [`retag`]: the checksum is the sum of the other 15 tag bytes, and the CRC covers
    /// the CRC length after the tag.
    fn tag_is_valid(descriptor: &[u8]) -> bool {
        let sum = descriptor[..16]
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != 4)
            .fold(0_u8, |s, (_, b)| s.wrapping_add(*b));
        let length = usize::from(u16::from_le_bytes([descriptor[10], descriptor[11]]));
        descriptor[4] == sum
            && length == descriptor.len() - 16
            && u16::from_le_bytes([descriptor[8], descriptor[9]]) == crc_ccitt(&descriptor[16..])
    }

    fn volume() -> Volume {
        Volume {
            epoch: 1_000_000_000,
            partition_start: 257,
            partition_length: 75,
            integrity: 64,
        }
    }

    #[test]
    fn a_terminating_descriptor_has_a_zero_crc_and_the_tag_sum() {
        // The CRC of zeros is 0; the checksum is 8 + 2 + 0xf0 + 0x01 (CRC length 496)
        // + 0x25 (location 37) = 0x120, which wraps to 0x20.
        let d = terminating(37);
        assert_eq!(d.len(), 512);
        assert_eq!(
            d[..16],
            hex("08 00 02 00 20 00 00 00 00 00 f0 01 25 00 00 00")[..]
        );
        assert!(d[16..].iter().all(|b| *b == 0));
    }

    #[test]
    fn the_anchor_points_at_both_sequences() {
        let d = anchor(256, Sequence { start: 32 }, Sequence { start: 48 });
        assert_eq!(
            d[..32],
            hex("02 00 02 00 ce 00 00 00 01 d7 f0 01 00 01 00 00 \
                 00 80 00 00 20 00 00 00 00 80 00 00 30 00 00 00")[..]
        );
        assert!(tag_is_valid(&d));
    }

    #[test]
    fn the_unallocated_space_descriptor_lists_nothing() {
        let d = &volume_descriptors(&volume(), Sequence { start: 32 })[4];
        // CRC-CCITT of 04 00 00 00 00 00 00 00 is 0x0f6d.
        assert_eq!(
            d[..],
            hex("07 00 02 00 b1 00 00 00 6d 0f 08 00 24 00 00 00 04 00 00 00 00 00 00 00")[..]
        );
    }

    #[test]
    fn every_volume_descriptor_is_tagged_at_its_sector() {
        let descriptors = volume_descriptors(&volume(), Sequence { start: 48 });
        let ids: Vec<u16> = descriptors
            .iter()
            .map(|d| u16::from_le_bytes([d[0], d[1]]))
            .collect();
        assert_eq!(ids, [1, 4, 5, 6, 7, 8]);
        for (i, d) in (0..).zip(&descriptors) {
            assert!(tag_is_valid(d), "descriptor {i}");
            assert_eq!(u32::from_le_bytes(d[12..16].try_into().unwrap()), 48 + i);
            if i < 5 {
                // The terminating descriptor has no sequence number.
                assert_eq!(
                    u32::from_le_bytes(d[16..20].try_into().unwrap()),
                    i,
                    "number"
                );
            }
        }
        let primary = &descriptors[0];
        assert_eq!(&primary[72..101], b"\x083B9ACA0000000000LINKING_DISC");
        assert_eq!(primary[199], 29, "the volume set identifier's length");
        assert_eq!(&primary[376..388], &udf_timestamp(1_000_000_000));
        let partition = &descriptors[2];
        assert_eq!(&partition[24..31], b"\x02+NSR02");
        assert_eq!(
            &partition[184..196],
            &hex("01 00 00 00 01 01 00 00 4b 00 00 00")[..]
        );
        let logical = &descriptors[3];
        assert_eq!(logical.len(), 446);
        assert_eq!(&logical[217..236], b"*OSTA UDF Compliant");
        assert_eq!(&logical[240..243], &[0x02, 0x01, 0x03]);
        assert_eq!(
            &logical[432..446],
            &hex("00 10 00 00 40 00 00 00 01 06 01 00 00 00")[..]
        );
    }

    #[test]
    fn dstrings_end_with_their_length() {
        let mut field = [0xff; 32];
        dstring(&mut field, "LINKING_DISC");
        let mut expected = [0; 32];
        expected[0] = 8;
        expected[1..13].copy_from_slice(b"LINKING_DISC");
        expected[31] = 13;
        assert_eq!(field, expected);
        dstring(&mut field, "");
        assert_eq!(field, [0; 32]);
    }

    #[test]
    fn file_identifiers_are_padded_to_four_bytes() {
        assert_eq!(identifier_length(None), 40);
        assert_eq!(identifier_length(Some("AUDIO_TS")), 48);
        assert_eq!(identifier_length(Some("VIDEO_TS.IFO")), 52);
        let parent = file_identifier(
            3,
            &Identifier {
                name: None,
                directory: true,
                entry: 2,
                unique: 0,
            },
        );
        assert_eq!(
            parent,
            hex("01 01 02 00 c8 00 00 00 47 62 18 00 03 00 00 00 \
                 01 00 0a 00 00 08 00 00 02 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00")
        );
        let audio = file_identifier(
            3,
            &Identifier {
                name: Some("AUDIO_TS"),
                directory: true,
                entry: 6,
                unique: 0x107,
            },
        );
        assert_eq!(
            audio,
            hex("01 01 02 00 08 00 00 00 05 dc 20 00 03 00 00 00 \
                 01 00 02 09 00 08 00 00 06 00 00 00 00 00 00 00 07 01 00 00 00 00 \
                 08 41 55 44 49 4f 5f 54 53 00")
        );
    }

    #[test]
    fn a_file_entry_holds_one_short_allocation_descriptor() {
        let entry = Entry {
            directory: false,
            length: 4096,
            data: 24,
            links: 1,
            unique: 18,
        };
        let d = file_entry(&volume(), 8, &entry);
        assert_eq!(d.len(), 184);
        assert!(tag_is_valid(&d));
        assert_eq!(&d[0..2], &[0x05, 0x01]);
        assert_eq!(&d[12..16], &[8, 0, 0, 0]);
        assert_eq!(
            &d[16..36],
            &hex("00 00 00 00 04 00 00 00 01 00 00 05 00 00 00 00 00 00 30 02")[..]
        );
        assert_eq!(&d[44..50], &hex("84 10 00 00 01 00")[..]);
        assert_eq!(
            &d[56..72],
            &hex("00 10 00 00 00 00 00 00 02 00 00 00 00 00 00 00")[..]
        );
        assert_eq!(
            &d[160..176],
            &hex("12 00 00 00 00 00 00 00 00 00 00 00 08 00 00 00")[..]
        );
        assert_eq!(&d[176..184], &hex("00 10 00 00 18 00 00 00")[..]);

        let empty = Entry {
            directory: false,
            length: 0,
            ..entry
        };
        let d = file_entry(&volume(), 9, &empty);
        assert_eq!(d.len(), 176);
        assert!(tag_is_valid(&d));
    }

    #[test]
    fn the_integrity_descriptor_is_closed_and_counts_the_volume() {
        let d = integrity(&volume(), 27, 9, 3);
        assert_eq!(d.len(), 134);
        assert!(tag_is_valid(&d));
        assert_eq!(&d[28..32], &[1, 0, 0, 0], "closed");
        assert_eq!(&d[40..48], &hex("1b 00 00 00 00 00 00 00")[..]);
        assert_eq!(
            &d[72..88],
            &hex("01 00 00 00 2e 00 00 00 00 00 00 00 4b 00 00 00")[..]
        );
        assert_eq!(
            &d[120..134],
            &hex("09 00 00 00 03 00 00 00 02 01 02 01 02 01")[..]
        );
    }

    #[test]
    fn the_file_set_points_at_the_root() {
        let d = file_set(&volume(), 2);
        assert!(tag_is_valid(&d));
        assert_eq!(&d[12..16], &[0, 0, 0, 0], "block 0 of the partition");
        assert_eq!(
            &d[400..416],
            &hex("00 08 00 00 02 00 00 00 00 00 00 00 00 00 00 00")[..]
        );
    }

    #[test]
    fn retag_sets_crc_and_checksum() {
        let mut sector = [0; 2048];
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
