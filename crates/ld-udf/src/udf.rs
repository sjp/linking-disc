//! UDF building blocks shared by the writers: descriptor tags and timestamps
//! (ECMA-167, as profiled by OSTA UDF 1.02).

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
