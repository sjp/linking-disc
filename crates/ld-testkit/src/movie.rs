//! QuickTime movies of uncompressed pictures (`raw `, 24-bit RGB), as small as a
//! QuickTime file can be: one video track, every picture its own sample in one chunk.

/// An atom: its size, its type and its contents.
fn atom(kind: &[u8; 4], parts: &[&[u8]]) -> Vec<u8> {
    let size = 8 + parts.iter().map(|p| p.len()).sum::<usize>();
    let mut out = u32::try_from(size)
        .expect("a small movie")
        .to_be_bytes()
        .to_vec();
    out.extend_from_slice(kind);
    for p in parts {
        out.extend_from_slice(p);
    }
    out
}

/// Big-endian words, run together.
fn words(values: &[u32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_be_bytes()).collect()
}

/// The identity matrix of the movie and track headers.
const MATRIX: [u32; 9] = [0x0001_0000, 0, 0, 0, 0x0001_0000, 0, 0, 0, 0x4000_0000];

/// A movie of `pictures` (each `width` × `height` RGB pixels, rows top first) shown
/// `fps` a second.
///
/// # Panics
///
/// If there are no pictures or one has the wrong size.
pub fn raw_movie(width: u16, height: u16, fps: u32, pictures: &[Vec<u8>]) -> Vec<u8> {
    let size = usize::from(width) * usize::from(height) * 3;
    assert!(!pictures.is_empty());
    assert!(pictures.iter().all(|p| p.len() == size));
    let count = u32::try_from(pictures.len()).expect("few pictures");
    let ftyp = atom(b"ftyp", &[b"qt  ", &words(&[0x200]), b"qt  "]);

    let mut mvhd = words(&[0, 0, 0, fps, count, 0x0001_0000]);
    mvhd.extend_from_slice(&[0x01, 0x00]);
    mvhd.extend_from_slice(&[0; 10]);
    mvhd.extend(words(&MATRIX));
    mvhd.extend(words(&[0, 0, 0, 0, 0, 0, 2]));
    let mvhd = atom(b"mvhd", &[&mvhd]);

    let mut tkhd = words(&[0x0000_000f, 0, 0, 1, 0, count, 0, 0]);
    tkhd.extend_from_slice(&[0; 8]);
    tkhd.extend(words(&MATRIX));
    tkhd.extend(words(&[u32::from(width) << 16, u32::from(height) << 16]));
    let tkhd = atom(b"tkhd", &[&tkhd]);

    let mut mdhd = words(&[0, 0, 0, fps, count]);
    mdhd.extend_from_slice(&[0; 4]);
    let mdhd = atom(b"mdhd", &[&mdhd]);
    let handler = |component: &[u8; 4], subtype: &[u8; 4]| {
        atom(
            b"hdlr",
            &[&words(&[0]), component, subtype, &words(&[0, 0, 0]), &[0]],
        )
    };
    let vmhd = atom(b"vmhd", &[&words(&[1]), &[0; 8]]);
    let dref = atom(b"dref", &[&words(&[0, 1]), &atom(b"alis", &[&words(&[1])])]);
    let dinf = atom(b"dinf", &[&dref]);

    let mut entry = vec![0; 6];
    entry.extend_from_slice(&[0, 1, 0, 0, 0, 0]);
    entry.extend_from_slice(&[0; 12]);
    entry.extend_from_slice(&width.to_be_bytes());
    entry.extend_from_slice(&height.to_be_bytes());
    entry.extend(words(&[72 << 16, 72 << 16, 0]));
    entry.extend_from_slice(&[0, 1]);
    entry.extend_from_slice(&[0; 32]);
    entry.extend_from_slice(&[0, 24, 0xff, 0xff]);
    let stsd = atom(b"stsd", &[&words(&[0, 1]), &atom(b"raw ", &[&entry])]);
    let stts = atom(b"stts", &[&words(&[0, 1, count, 1])]);
    let stsc = atom(b"stsc", &[&words(&[0, 1, 1, count, 1])]);
    let sample = u32::try_from(size).expect("a small picture");
    let stsz = atom(b"stsz", &[&words(&[0, sample, count])]);
    let moov = |offset: u32| {
        let stco = atom(b"stco", &[&words(&[0, 1, offset])]);
        let stbl = atom(b"stbl", &[&stsd, &stts, &stsc, &stsz, &stco]);
        let minf = atom(b"minf", &[&vmhd, &handler(b"dhlr", b"alis"), &dinf, &stbl]);
        let mdia = atom(b"mdia", &[&mdhd, &handler(b"mhlr", b"vide"), &minf]);
        let trak = atom(b"trak", &[&tkhd, &mdia]);
        atom(b"moov", &[&mvhd, &trak])
    };
    let moov_len = moov(0).len();
    let offset = u32::try_from(ftyp.len() + moov_len + 8).expect("a small movie");
    let data: Vec<u8> = pictures.concat();
    let mut out = ftyp;
    out.extend(moov(offset));
    out.extend(atom(b"mdat", &[&data]));
    out
}
