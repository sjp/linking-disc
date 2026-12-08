//! Streaming file contents out of synthetic images.

use std::cell::Cell;
use std::io::{self, Cursor, Read, Seek, SeekFrom};
use std::rc::Rc;

use ld_source::{BLOCK_SIZE, Error, Extent, SourceIso};
use ld_testkit::IsoBuilder;

/// Deterministic, non-repeating-per-block test data.
fn pattern(len: usize) -> Vec<u8> {
    (0..len).map(|i| (i * 7 + i / 251) as u8).collect()
}

fn sample() -> IsoBuilder {
    let mut iso = IsoBuilder::new();
    iso.add_file("MYST.DAT", pattern(3 * BLOCK_SIZE + 123))
        .add_file("QTW/Myst FlyBy.mov", pattern(BLOCK_SIZE))
        .add_file("QTW/Icon", Vec::new())
        .add_file("Data/Stacks/tiny", b"t".to_vec())
        .xa_system_use(true);
    iso
}

fn read_all(source: &mut SourceIso<impl Read + Seek>, path: &str) -> Vec<u8> {
    let mut out = Vec::new();
    source
        .open_file(path)
        .unwrap()
        .read_to_end(&mut out)
        .unwrap();
    out
}

#[test]
fn files_stream_their_exact_contents() {
    let mut source = SourceIso::new(Cursor::new(sample().build())).unwrap();
    assert_eq!(
        read_all(&mut source, "myst.dat"),
        pattern(3 * BLOCK_SIZE + 123)
    );
    assert_eq!(
        read_all(&mut source, "QTW/Myst FlyBy.mov"),
        pattern(BLOCK_SIZE)
    );
    assert_eq!(read_all(&mut source, "QTW/Icon"), b"");
    assert_eq!(read_all(&mut source, "data/stacks/TINY"), b"t");
    // Reading again, in another order, gives the same bytes.
    assert_eq!(read_all(&mut source, "QTW/Icon"), b"");
    assert_eq!(
        read_all(&mut source, "MYST.DAT"),
        pattern(3 * BLOCK_SIZE + 123)
    );
}

#[test]
fn directories_cannot_be_opened() {
    let mut source = SourceIso::new(Cursor::new(sample().build())).unwrap();
    assert!(matches!(source.open_file("QTW"), Err(Error::NotAFile(_))));
    assert!(matches!(source.open_file("nope"), Err(Error::NotFound(_))));
}

#[test]
fn extents_outside_the_image_are_rejected() {
    let image = sample().build();
    let blocks = (image.len() / BLOCK_SIZE) as u32;
    let mut source = SourceIso::new(Cursor::new(image)).unwrap();
    let past_end = Extent {
        lba: blocks - 1,
        length: BLOCK_SIZE as u32 + 1,
    };
    assert!(matches!(
        source.open_extent(past_end),
        Err(Error::Malformed { .. })
    ));
}

/// A reader that counts the bytes read through it and never reads more than one block
/// per call, to show the image is never read whole.
struct Counting<R> {
    inner: R,
    read: Rc<Cell<u64>>,
}

impl<R: Read> Read for Counting<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let len = buf.len().min(BLOCK_SIZE);
        let n = self.inner.read(&mut buf[..len])?;
        self.read.set(self.read.get() + n as u64);
        Ok(n)
    }
}

impl<R: Seek> Seek for Counting<R> {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        self.inner.seek(pos)
    }
}

#[test]
fn only_the_needed_blocks_are_read() {
    let mut iso = sample();
    iso.add_file("big.bin", pattern(64 * BLOCK_SIZE));
    let image = iso.build();
    let image_len = image.len() as u64;
    let read = Rc::new(Cell::new(0));
    let mut source = SourceIso::new(Counting {
        inner: Cursor::new(image),
        read: Rc::clone(&read),
    })
    .unwrap();

    let opening = read.get();
    assert!(
        opening < image_len / 4,
        "opening read {opening} of {image_len} bytes"
    );
    assert_eq!(
        read_all(&mut source, "QTW/Myst FlyBy.mov").len(),
        BLOCK_SIZE
    );
    assert_eq!(read.get() - opening, BLOCK_SIZE as u64);
}
