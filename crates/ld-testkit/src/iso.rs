//! A small in-memory ISO 9660 image writer with an optional Joliet tree.
//!
//! The writer follows ECMA-119 (ISO 9660) and the Joliet specification directly. It is
//! meant for building reader fixtures, not production images, so it stays simple:
//!
//! - 2048-byte logical blocks, one volume, no extended attribute records, no
//!   multi-extent or interleaved files, no Rock Ridge.
//! - Layout: system area (blocks 0–15), the primary volume descriptor (16), the Joliet
//!   supplementary volume descriptor (17, when enabled), the terminator, the path tables
//!   (primary L and M, then Joliet L and M), the primary directory extents, the Joliet
//!   directory extents, then the file data. Both trees point at the same file extents.
//! - Every timestamp is fixed, so the same input always gives the same bytes.
//!
//! Names are given in their long form (the Joliet name). Primary names are derived
//! from them: upper-cased, characters outside `A–Z 0–9 _` replaced by `_`, cut to 8.3
//! (8 characters for directories) and, where two names in one directory map to the same
//! primary name, made unique with a decimal suffix on the base name. Use
//! [`IsoBuilder::primary_paths`] to see the result. File identifiers in both trees
//! carry the `;1` version, and a file name without an extension gets a trailing `.`
//! (`Icon` is written as `Icon.;1`).
//!
//! Optional quirks seen on real discs:
//!
//! - [`IsoBuilder::xa_system_use`] appends a 14-byte CD-ROM XA system-use field to every
//!   directory record, including the root record copied into the volume descriptors,
//!   whose length byte then exceeds the 34-byte field it sits in.
//! - [`IsoBuilder::pad_joliet_escape_with_spaces`] fills the rest of the Joliet escape
//!   sequence field with spaces instead of zeros.

use std::collections::{BTreeMap, BTreeSet};

/// Logical block (sector) size in bytes.
pub const BLOCK_SIZE: usize = 2048;

/// Block of the first volume descriptor.
const FIRST_DESCRIPTOR_LBA: u32 = 16;

/// Size of the root directory record field in a volume descriptor.
const ROOT_RECORD_FIELD: usize = 34;

/// Fixed recording date for directory records: 2000-01-01 00:00:00 UTC.
const RECORD_DATE: [u8; 7] = [100, 1, 1, 0, 0, 0, 0];

/// Fixed creation and modification date for volume descriptors.
const VOLUME_DATE: &[u8; 16] = b"2000010100000000";

/// "Not specified" date for volume descriptors.
const UNSET_DATE: &[u8; 16] = b"0000000000000000";

/// Length of the CD-ROM XA system-use field.
const XA_LEN: usize = 14;

/// The UCS-2 level of the Joliet tree, as named by its escape sequence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JolietLevel {
    /// Escape sequence `%/@`.
    Level1,
    /// Escape sequence `%/C`.
    Level2,
    /// Escape sequence `%/E`.
    Level3,
}

impl JolietLevel {
    fn escape(self) -> [u8; 3] {
        match self {
            JolietLevel::Level1 => *b"%/@",
            JolietLevel::Level2 => *b"%/C",
            JolietLevel::Level3 => *b"%/E",
        }
    }
}

#[derive(Debug)]
enum Node {
    Dir(BTreeMap<String, Node>),
    File(Vec<u8>),
}

/// Builds a synthetic ISO 9660 image, with a Joliet tree by default.
///
/// ```
/// use ld_testkit::IsoBuilder;
///
/// let mut iso = IsoBuilder::new();
/// iso.add_file("QTW/Myst FlyBy.mov", b"movie".to_vec())
///     .add_dir("Empty Folder");
/// let image = iso.build();
/// assert_eq!(image.len() % 2048, 0);
/// ```
///
/// The builder panics on misuse (empty path components, a path used twice, a file
/// used as a directory, names too long for a directory record), since it only ever runs
/// in tests.
#[derive(Debug)]
pub struct IsoBuilder {
    root: BTreeMap<String, Node>,
    volume_id: String,
    joliet: Option<JolietLevel>,
    space_padded_escape: bool,
    xa: bool,
}

impl Default for IsoBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl IsoBuilder {
    /// An empty volume called `TESTDISC`, with a level 3 Joliet tree, zero-padded
    /// escape sequence and no XA fields.
    pub fn new() -> Self {
        Self {
            root: BTreeMap::new(),
            volume_id: "TESTDISC".to_owned(),
            joliet: Some(JolietLevel::Level3),
            space_padded_escape: false,
            xa: false,
        }
    }

    /// Sets the volume identifier. The primary descriptor gets it upper-cased and cut
    /// to 32 characters, the Joliet descriptor as given, cut to 16 characters.
    pub fn volume_id(&mut self, id: &str) -> &mut Self {
        self.volume_id = id.to_owned();
        self
    }

    /// Sets the Joliet level, or `None` to write only the primary tree.
    pub fn joliet(&mut self, level: Option<JolietLevel>) -> &mut Self {
        self.joliet = level;
        self
    }

    /// Fills the Joliet escape sequence field after its three bytes with spaces
    /// instead of zeros.
    pub fn pad_joliet_escape_with_spaces(&mut self, padded: bool) -> &mut Self {
        self.space_padded_escape = padded;
        self
    }

    /// Appends a CD-ROM XA system-use field to every directory record and marks the
    /// primary descriptor with `CD-XA001`.
    pub fn xa_system_use(&mut self, xa: bool) -> &mut Self {
        self.xa = xa;
        self
    }

    /// Adds a directory (and any missing parents). `path` uses `/` separators and
    /// long names. Adding a directory that already exists is allowed.
    pub fn add_dir(&mut self, path: &str) -> &mut Self {
        let mut dir = &mut self.root;
        for part in split_path(path) {
            let node = dir
                .entry(part.to_owned())
                .or_insert_with(|| Node::Dir(BTreeMap::new()));
            dir = match node {
                Node::Dir(children) => children,
                Node::File(_) => panic!("{path:?}: {part:?} is a file"),
            };
        }
        self
    }

    /// Adds a file with the given contents (and any missing parent directories).
    pub fn add_file(&mut self, path: &str, data: impl Into<Vec<u8>>) -> &mut Self {
        let parts = split_path(path);
        let (name, parents) = parts.split_last().expect("split_path is never empty");
        let mut dir = &mut self.root;
        for part in parents {
            let node = dir
                .entry((*part).to_owned())
                .or_insert_with(|| Node::Dir(BTreeMap::new()));
            dir = match node {
                Node::Dir(children) => children,
                Node::File(_) => panic!("{path:?}: {part:?} is a file"),
            };
        }
        let previous = dir.insert((*name).to_owned(), Node::File(data.into()));
        assert!(previous.is_none(), "{path:?} added twice");
        self
    }

    /// Maps every long path to its primary path (without the `;1` version or the
    /// trailing `.` of a name without extension), in sorted order.
    pub fn primary_paths(&self) -> BTreeMap<String, String> {
        let tree = Tree::new(&self.root);
        let mut out = BTreeMap::new();
        for dir in &tree.dirs {
            for entry in &dir.entries {
                let long = join(&dir.long_path, &entry.long);
                let primary_name = entry.primary.strip_suffix('.').unwrap_or(&entry.primary);
                let short = join(&dir.primary_path, primary_name);
                out.insert(long, short);
            }
        }
        out
    }

    /// Writes the image.
    pub fn build(&self) -> Vec<u8> {
        let tree = Tree::new(&self.root);

        let primary = TreeLayout::new(&tree, Naming::Primary, self.xa);
        let joliet = self
            .joliet
            .map(|_| TreeLayout::new(&tree, Naming::Joliet, self.xa));

        // Volume descriptors.
        let mut next_lba = FIRST_DESCRIPTOR_LBA + 1;
        if joliet.is_some() {
            next_lba += 1;
        }
        let terminator_lba = next_lba;
        next_lba += 1;

        // Path tables.
        let mut path_table_lbas = |layout: &TreeLayout| {
            let blocks = blocks_for(layout.path_table_size);
            let l = next_lba;
            let m = l + blocks;
            next_lba = m + blocks;
            (l, m)
        };
        let primary_tables = path_table_lbas(&primary);
        let joliet_tables = joliet.as_ref().map(&mut path_table_lbas);

        // Directory extents.
        let mut dir_lbas = |layout: &TreeLayout| {
            let mut lbas = vec![0; tree.dirs.len()];
            for &dir in &layout.order {
                lbas[dir] = next_lba;
                next_lba += blocks_for(layout.dir_sizes[dir]);
            }
            lbas
        };
        let primary_dir_lbas = dir_lbas(&primary);
        let joliet_dir_lbas = joliet.as_ref().map(&mut dir_lbas);

        // File data. A zero-length file points at the next free block without
        // reserving it; make sure that block exists.
        let mut file_lbas = Vec::with_capacity(tree.files.len());
        let mut needs_spare_block = false;
        for data in &tree.files {
            file_lbas.push(next_lba);
            needs_spare_block = data.is_empty();
            next_lba += blocks_for(data.len());
        }
        let total_blocks = next_lba + u32::from(needs_spare_block);

        let mut image = vec![0u8; total_blocks as usize * BLOCK_SIZE];
        let lbas = Lbas {
            dirs: &primary_dir_lbas,
            files: &file_lbas,
        };

        // Primary tree.
        primary.write_dirs(&tree, &lbas, &mut image);
        primary.write_path_tables(&tree, &primary_dir_lbas, primary_tables, &mut image);
        let mut pvd = self.descriptor(
            1,
            &primary,
            primary_dir_lbas[0],
            primary_tables,
            total_blocks,
        );
        if self.xa {
            pvd[1024..1032].copy_from_slice(b"CD-XA001");
        }
        put_block(&mut image, FIRST_DESCRIPTOR_LBA, &pvd);

        // Joliet tree.
        if let (Some(layout), Some(dir_lbas), Some(tables), Some(level)) =
            (&joliet, &joliet_dir_lbas, joliet_tables, self.joliet)
        {
            let lbas = Lbas {
                dirs: dir_lbas,
                files: &file_lbas,
            };
            layout.write_dirs(&tree, &lbas, &mut image);
            layout.write_path_tables(&tree, dir_lbas, tables, &mut image);
            let mut svd = self.descriptor(2, layout, dir_lbas[0], tables, total_blocks);
            svd[88..91].copy_from_slice(&level.escape());
            if self.space_padded_escape {
                svd[91..120].fill(b' ');
            }
            put_block(&mut image, FIRST_DESCRIPTOR_LBA + 1, &svd);
        }

        // Terminator.
        let mut terminator = [0u8; BLOCK_SIZE];
        terminator[0] = 255;
        terminator[1..6].copy_from_slice(b"CD001");
        terminator[6] = 1;
        put_block(&mut image, terminator_lba, &terminator);

        // File data.
        for (data, &lba) in tree.files.iter().zip(&file_lbas) {
            let start = lba as usize * BLOCK_SIZE;
            image[start..start + data.len()].copy_from_slice(data);
        }

        image
    }

    /// A primary (type 1) or supplementary (type 2) volume descriptor, without the
    /// escape sequence.
    fn descriptor(
        &self,
        kind: u8,
        layout: &TreeLayout,
        root_lba: u32,
        (l_table, m_table): (u32, u32),
        total_blocks: u32,
    ) -> [u8; BLOCK_SIZE] {
        let mut d = [0u8; BLOCK_SIZE];
        d[0] = kind;
        d[1..6].copy_from_slice(b"CD001");
        d[6] = 1;

        let text = |d: &mut [u8; BLOCK_SIZE], range: std::ops::Range<usize>, value: &str| {
            let field = &mut d[range];
            match layout.naming {
                Naming::Primary => {
                    field.fill(b' ');
                    let value = value.to_ascii_uppercase();
                    let len = value.len().min(field.len());
                    field[..len].copy_from_slice(&value.as_bytes()[..len]);
                }
                Naming::Joliet => {
                    for pair in field.as_chunks_mut::<2>().0 {
                        *pair = [0, b' '];
                    }
                    if field.len() % 2 == 1 {
                        field[field.len() - 1] = 0;
                    }
                    let encoded = ucs2(value);
                    let len = encoded.len().min(field.len() & !1);
                    field[..len].copy_from_slice(&encoded[..len]);
                }
            }
        };
        text(&mut d, 8..40, "");
        text(&mut d, 40..72, &self.volume_id);
        both32(&mut d[80..88], total_blocks);
        both16(&mut d[120..124], 1);
        both16(&mut d[124..128], 1);
        both16(&mut d[128..132], BLOCK_SIZE as u16);
        both32(&mut d[132..140], layout.path_table_size as u32);
        d[140..144].copy_from_slice(&l_table.to_le_bytes());
        d[148..152].copy_from_slice(&m_table.to_be_bytes());

        // The root record is cut to the 34-byte field; with an XA field its length
        // byte still gives the full record length.
        let root = dir_record(&[0], root_lba, layout.dir_sizes[0] as u32, true, self.xa);
        d[156..156 + ROOT_RECORD_FIELD].copy_from_slice(&root[..ROOT_RECORD_FIELD]);

        for range in [
            190..318,
            318..446,
            446..574,
            574..702,
            702..739,
            739..776,
            776..813,
        ] {
            text(&mut d, range, "");
        }
        for start in [813, 830] {
            d[start..start + 16].copy_from_slice(VOLUME_DATE);
        }
        for start in [847, 864] {
            d[start..start + 16].copy_from_slice(UNSET_DATE);
        }
        d[881] = 1;
        d
    }
}

/// Splits a `/`-separated path, rejecting empty components.
fn split_path(path: &str) -> Vec<&str> {
    let parts: Vec<&str> = path.split('/').collect();
    assert!(
        parts.iter().all(|p| !p.is_empty()),
        "{path:?}: empty path component"
    );
    parts
}

fn join(dir: &str, name: &str) -> String {
    if dir.is_empty() {
        name.to_owned()
    } else {
        format!("{dir}/{name}")
    }
}

fn blocks_for(len: usize) -> u32 {
    len.div_ceil(BLOCK_SIZE) as u32
}

fn put_block(image: &mut [u8], lba: u32, block: &[u8; BLOCK_SIZE]) {
    let start = lba as usize * BLOCK_SIZE;
    image[start..start + BLOCK_SIZE].copy_from_slice(block);
}

/// Little-endian then big-endian copy of a 16-bit value.
fn both16(field: &mut [u8], value: u16) {
    field[..2].copy_from_slice(&value.to_le_bytes());
    field[2..4].copy_from_slice(&value.to_be_bytes());
}

/// Little-endian then big-endian copy of a 32-bit value.
fn both32(field: &mut [u8], value: u32) {
    field[..4].copy_from_slice(&value.to_le_bytes());
    field[4..8].copy_from_slice(&value.to_be_bytes());
}

/// UCS-2 big-endian encoding. Characters outside the Basic Multilingual Plane are
/// rejected, since UCS-2 cannot represent them.
fn ucs2(s: &str) -> Vec<u8> {
    s.chars()
        .flat_map(|c| {
            let unit = u16::try_from(u32::from(c))
                .unwrap_or_else(|_| panic!("{s:?}: {c:?} is outside UCS-2"));
            unit.to_be_bytes()
        })
        .collect()
}

/// A directory record. `id` is the encoded file identifier.
fn dir_record(id: &[u8], lba: u32, len: u32, is_dir: bool, xa: bool) -> Vec<u8> {
    let pad = usize::from(id.len().is_multiple_of(2));
    let total = 33 + id.len() + pad + if xa { XA_LEN } else { 0 };
    let total_u8 = u8::try_from(total).unwrap_or_else(|_| panic!("identifier too long"));
    let mut r = vec![0u8; total];
    r[0] = total_u8;
    both32(&mut r[2..10], lba);
    both32(&mut r[10..18], len);
    r[18..25].copy_from_slice(&RECORD_DATE);
    r[25] = if is_dir { 0x02 } else { 0x00 };
    both16(&mut r[28..32], 1);
    r[32] = id.len() as u8;
    r[33..33 + id.len()].copy_from_slice(id);
    if xa {
        let su = &mut r[33 + id.len() + pad..];
        // Owner and group IDs are zero. Attributes: read and execute for owner,
        // group and world, Mode 2 Form 1, directory bit for directories.
        let attributes: u16 = if is_dir { 0x8D55 } else { 0x0D55 };
        su[4..6].copy_from_slice(&attributes.to_be_bytes());
        su[6..8].copy_from_slice(b"XA");
    }
    r
}

/// Directory and file arena shared by both trees.
struct Tree<'a> {
    /// Index 0 is the root.
    dirs: Vec<Dir>,
    files: Vec<&'a [u8]>,
}

struct Dir {
    parent: usize,
    long: String,
    primary: String,
    long_path: String,
    primary_path: String,
    entries: Vec<Entry>,
}

struct Entry {
    long: String,
    primary: String,
    kind: Kind,
}

#[derive(Clone, Copy)]
enum Kind {
    Dir(usize),
    File(usize),
}

impl<'a> Tree<'a> {
    fn new(root: &'a BTreeMap<String, Node>) -> Self {
        let mut tree = Tree {
            dirs: vec![Dir {
                parent: 0,
                long: String::new(),
                primary: String::new(),
                long_path: String::new(),
                primary_path: String::new(),
                entries: Vec::new(),
            }],
            files: Vec::new(),
        };
        tree.add_children(0, root);
        tree
    }

    fn add_children(&mut self, dir: usize, children: &'a BTreeMap<String, Node>) {
        let mut taken = BTreeSet::new();
        for (name, node) in children {
            let is_dir = matches!(node, Node::Dir(_));
            let primary = unique_primary_name(name, is_dir, &mut taken);
            let kind = match node {
                Node::Dir(_) => {
                    let index = self.dirs.len();
                    let parent = &self.dirs[dir];
                    let long_path = join(&parent.long_path, name);
                    let primary_path = join(&parent.primary_path, &primary);
                    self.dirs.push(Dir {
                        parent: dir,
                        long: name.clone(),
                        primary: primary.clone(),
                        long_path,
                        primary_path,
                        entries: Vec::new(),
                    });
                    Kind::Dir(index)
                }
                Node::File(data) => {
                    self.files.push(data);
                    Kind::File(self.files.len() - 1)
                }
            };
            self.dirs[dir].entries.push(Entry {
                long: name.clone(),
                primary,
                kind,
            });
        }
        for (name, node) in children {
            if let Node::Dir(grandchildren) = node {
                let index = self.dirs[dir]
                    .entries
                    .iter()
                    .find_map(|e| match e.kind {
                        Kind::Dir(i) if &e.long == name => Some(i),
                        _ => None,
                    })
                    .expect("directory was just added");
                self.add_children(index, grandchildren);
            }
        }
    }
}

/// Maps a long name to a primary name, unique among `taken`. Files get `BASE.EXT` (or
/// `BASE.` without an extension), directories `BASE`.
fn unique_primary_name(name: &str, is_dir: bool, taken: &mut BTreeSet<String>) -> String {
    fn d_chars(s: &str, max: usize) -> String {
        s.chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() {
                    c.to_ascii_uppercase()
                } else {
                    '_'
                }
            })
            .take(max)
            .collect()
    }

    let (base, ext) = if is_dir {
        (d_chars(name, 8), None)
    } else {
        match name.rsplit_once('.') {
            Some((base, ext)) => (d_chars(base, 8), Some(d_chars(ext, 3))),
            None => (d_chars(name, 8), Some(String::new())),
        }
    };
    let base = if base.is_empty() {
        "_".to_owned()
    } else {
        base
    };
    let compose = |base: &str| match &ext {
        Some(ext) => format!("{base}.{ext}"),
        None => base.to_owned(),
    };

    let mut candidate = compose(&base);
    let mut n = 1u32;
    while taken.contains(&candidate) {
        let suffix = n.to_string();
        let keep = base.len().min(8 - suffix.len());
        candidate = compose(&format!("{}{suffix}", &base[..keep]));
        n += 1;
    }
    taken.insert(candidate.clone());
    candidate
}

#[derive(Clone, Copy)]
enum Naming {
    Primary,
    Joliet,
}

/// Extent locations used when writing one tree.
struct Lbas<'a> {
    dirs: &'a [u32],
    files: &'a [u32],
}

/// Name encoding, ordering and sizes of one tree.
struct TreeLayout {
    naming: Naming,
    xa: bool,
    /// Directory indices in path table order (root first).
    order: Vec<usize>,
    /// Directory extent size in bytes, by directory index.
    dir_sizes: Vec<usize>,
    path_table_size: usize,
}

impl TreeLayout {
    fn new(tree: &Tree, naming: Naming, xa: bool) -> Self {
        let mut layout = TreeLayout {
            naming,
            xa,
            order: Vec::new(),
            dir_sizes: Vec::new(),
            path_table_size: 0,
        };

        // Path table order: breadth first, children sorted by identifier, which is
        // the same as sorting by level, then parent number, then identifier.
        layout.order.push(0);
        let mut i = 0;
        while i < layout.order.len() {
            let mut children: Vec<usize> = tree.dirs[layout.order[i]]
                .entries
                .iter()
                .filter_map(|e| match e.kind {
                    Kind::Dir(d) => Some(d),
                    Kind::File(_) => None,
                })
                .collect();
            children.sort_by_key(|&d| layout.dir_name(&tree.dirs[d]));
            layout.order.extend(children);
            i += 1;
        }

        layout.path_table_size = layout
            .order
            .iter()
            .map(|&d| {
                let id_len = if d == 0 {
                    1
                } else {
                    layout.dir_name(&tree.dirs[d]).len()
                };
                8 + id_len + id_len % 2
            })
            .sum();

        layout.dir_sizes = (0..tree.dirs.len())
            .map(|d| {
                let records = layout.records(
                    tree,
                    d,
                    &Lbas {
                        dirs: &[],
                        files: &[],
                    },
                );
                pack(&records).len()
            })
            .collect();
        layout
    }

    fn dir_name(&self, dir: &Dir) -> Vec<u8> {
        match self.naming {
            Naming::Primary => dir.primary.as_bytes().to_vec(),
            Naming::Joliet => ucs2(&dir.long),
        }
    }

    fn file_id(&self, entry: &Entry) -> Vec<u8> {
        match self.naming {
            Naming::Primary => format!("{};1", entry.primary).into_bytes(),
            Naming::Joliet => {
                let dot = if entry.long.contains('.') { "" } else { "." };
                ucs2(&format!("{}{dot};1", entry.long))
            }
        }
    }

    /// The records of directory `d`, in order. With empty `lbas` the extent fields
    /// are zero, which is enough to measure sizes.
    fn records(&self, tree: &Tree, d: usize, lbas: &Lbas) -> Vec<Vec<u8>> {
        let lba = |i: usize, list: &[u32]| list.get(i).copied().unwrap_or(0);
        let size = |i: usize| self.dir_sizes.get(i).copied().unwrap_or(0) as u32;
        let dir = &tree.dirs[d];

        let mut out = vec![
            dir_record(&[0], lba(d, lbas.dirs), size(d), true, self.xa),
            dir_record(
                &[1],
                lba(dir.parent, lbas.dirs),
                size(dir.parent),
                true,
                self.xa,
            ),
        ];
        let mut entries: Vec<(Vec<u8>, Vec<u8>)> = dir
            .entries
            .iter()
            .map(|e| {
                let (id, record) = match e.kind {
                    Kind::Dir(c) => {
                        let id = self.dir_name(&tree.dirs[c]);
                        let r = dir_record(&id, lba(c, lbas.dirs), size(c), true, self.xa);
                        (id, r)
                    }
                    Kind::File(f) => {
                        let id = self.file_id(e);
                        let len = tree.files[f].len() as u32;
                        let r = dir_record(&id, lba(f, lbas.files), len, false, self.xa);
                        (id, r)
                    }
                };
                (id, record)
            })
            .collect();
        entries.sort_by(|a, b| a.0.cmp(&b.0));
        out.extend(entries.into_iter().map(|(_, r)| r));
        out
    }

    fn write_dirs(&self, tree: &Tree, lbas: &Lbas, image: &mut [u8]) {
        for d in 0..tree.dirs.len() {
            let extent = pack(&self.records(tree, d, lbas));
            let start = lbas.dirs[d] as usize * BLOCK_SIZE;
            image[start..start + extent.len()].copy_from_slice(&extent);
        }
    }

    fn write_path_tables(
        &self,
        tree: &Tree,
        dir_lbas: &[u32],
        (l_table, m_table): (u32, u32),
        image: &mut [u8],
    ) {
        let mut number = vec![0u16; tree.dirs.len()];
        for (n, &d) in self.order.iter().enumerate() {
            number[d] = u16::try_from(n + 1).expect("too many directories");
        }
        let mut l = Vec::with_capacity(self.path_table_size);
        let mut m = Vec::with_capacity(self.path_table_size);
        for &d in &self.order {
            let id = if d == 0 {
                vec![0]
            } else {
                self.dir_name(&tree.dirs[d])
            };
            let parent = number[tree.dirs[d].parent];
            for (table, big_endian) in [(&mut l, false), (&mut m, true)] {
                table.push(id.len() as u8);
                table.push(0);
                if big_endian {
                    table.extend_from_slice(&dir_lbas[d].to_be_bytes());
                    table.extend_from_slice(&parent.to_be_bytes());
                } else {
                    table.extend_from_slice(&dir_lbas[d].to_le_bytes());
                    table.extend_from_slice(&parent.to_le_bytes());
                }
                table.extend_from_slice(&id);
                if id.len() % 2 == 1 {
                    table.push(0);
                }
            }
        }
        for (table, lba) in [(l, l_table), (m, m_table)] {
            let start = lba as usize * BLOCK_SIZE;
            image[start..start + table.len()].copy_from_slice(&table);
        }
    }
}

/// Packs directory records into whole blocks. A record never crosses a block
/// boundary; the rest of a block is zero padding.
fn pack(records: &[Vec<u8>]) -> Vec<u8> {
    let mut out = Vec::new();
    for record in records {
        let used = out.len() % BLOCK_SIZE;
        if used + record.len() > BLOCK_SIZE {
            out.resize(out.len() + BLOCK_SIZE - used, 0);
        }
        out.extend_from_slice(record);
    }
    out.resize(out.len().div_ceil(BLOCK_SIZE).max(1) * BLOCK_SIZE, 0);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A volume with the edge cases a reader has to handle.
    fn fixture() -> IsoBuilder {
        let mut iso = IsoBuilder::new();
        iso.volume_id("Synthetic Disc")
            .add_file("QTW/Myst FlyBy.mov", spanning_data())
            .add_file("QTW/Icon", Vec::new())
            .add_file("readme.txt", b"lower".to_vec())
            .add_file("README.TXT", b"upper".to_vec())
            .add_file(
                "A Long Folder/Deeper Still/Mixed Case File.data",
                b"deep".to_vec(),
            )
            .add_dir("Empty Folder");
        for i in 0..60 {
            iso.add_file(
                &format!("Many/File number {i:03} with a long name.txt"),
                vec![i],
            );
        }
        iso
    }

    /// Three and a bit blocks of non-repeating bytes.
    fn spanning_data() -> Vec<u8> {
        (0..3 * BLOCK_SIZE + 100).map(|i| (i % 251) as u8).collect()
    }

    fn block(image: &[u8], lba: u32) -> &[u8] {
        let start = lba as usize * BLOCK_SIZE;
        &image[start..start + BLOCK_SIZE]
    }

    fn le32(bytes: &[u8]) -> u32 {
        u32::from_le_bytes(bytes[..4].try_into().unwrap())
    }

    /// Extent (LBA, length) of the record named `id` in a directory extent.
    fn find(image: &[u8], (lba, len): (u32, u32), id: &[u8]) -> (u32, u32) {
        for sector in 0..blocks_for(len as usize) {
            let data = block(image, lba + sector);
            let mut pos = 0;
            while pos < BLOCK_SIZE && data[pos] != 0 {
                let record = &data[pos..pos + data[pos] as usize];
                let name_len = record[32] as usize;
                if &record[33..33 + name_len] == id {
                    return (le32(&record[2..]), le32(&record[10..]));
                }
                pos += record.len();
            }
        }
        panic!("{id:?} not found");
    }

    fn root(image: &[u8], descriptor_lba: u32) -> (u32, u32) {
        let d = block(image, descriptor_lba);
        (le32(&d[158..]), le32(&d[166..]))
    }

    fn contents(image: &[u8], (lba, len): (u32, u32)) -> &[u8] {
        let start = lba as usize * BLOCK_SIZE;
        &image[start..start + len as usize]
    }

    #[test]
    fn output_is_identical_across_builds() {
        assert_eq!(fixture().build(), fixture().build());
    }

    #[test]
    fn output_does_not_depend_on_insertion_order() {
        let mut a = IsoBuilder::new();
        a.add_file("b/x", b"1".to_vec())
            .add_file("a", b"2".to_vec());
        let mut b = IsoBuilder::new();
        b.add_file("a", b"2".to_vec())
            .add_file("b/x", b"1".to_vec());
        assert_eq!(a.build(), b.build());
    }

    #[test]
    fn descriptors_are_in_place() {
        let image = fixture().build();
        assert_eq!(image.len() % BLOCK_SIZE, 0);
        let pvd = block(&image, 16);
        assert_eq!(&pvd[..7], b"\x01CD001\x01");
        assert_eq!(&pvd[40..54], b"SYNTHETIC DISC");
        assert_eq!(le32(&pvd[80..]) as usize * BLOCK_SIZE, image.len());
        assert_eq!(&pvd[128..132], &[0, 8, 8, 0]);
        let svd = block(&image, 17);
        assert_eq!(&svd[..7], b"\x02CD001\x01");
        assert_eq!(&svd[88..91], b"%/E");
        assert!(svd[91..120].iter().all(|&b| b == 0));
        assert_eq!(&svd[40..68], &ucs2("Synthetic Disc")[..]);
        assert_eq!(&block(&image, 18)[..7], b"\xffCD001\x01");
    }

    #[test]
    fn joliet_tree_has_long_names_and_shares_extents() {
        let image = fixture().build();
        let joliet_root = root(&image, 17);
        let primary_root = root(&image, 16);

        let qtw = find(&image, joliet_root, &ucs2("QTW"));
        let movie = find(&image, qtw, &ucs2("Myst FlyBy.mov;1"));
        assert_eq!(contents(&image, movie), spanning_data());
        let primary_qtw = find(&image, primary_root, b"QTW");
        assert_eq!(find(&image, primary_qtw, b"MYST_FLY.MOV;1"), movie);

        let icon = find(&image, qtw, &ucs2("Icon.;1"));
        assert_eq!(icon.1, 0);
        assert!((icon.0 as usize) < image.len() / BLOCK_SIZE);

        let lower = find(&image, joliet_root, &ucs2("readme.txt;1"));
        let upper = find(&image, joliet_root, &ucs2("README.TXT;1"));
        assert_eq!(contents(&image, lower), b"lower");
        assert_eq!(contents(&image, upper), b"upper");
    }

    #[test]
    fn nested_and_empty_directories() {
        let image = fixture().build();
        let joliet_root = root(&image, 17);
        let folder = find(&image, joliet_root, &ucs2("A Long Folder"));
        let deeper = find(&image, folder, &ucs2("Deeper Still"));
        let file = find(&image, deeper, &ucs2("Mixed Case File.data;1"));
        assert_eq!(contents(&image, file), b"deep");
        let empty = find(&image, joliet_root, &ucs2("Empty Folder"));
        assert_eq!(empty.1 as usize, BLOCK_SIZE);
        // `..` of a nested directory points at its parent.
        assert_eq!(find(&image, deeper, &[1]), folder);
    }

    #[test]
    fn large_directories_span_several_blocks() {
        let image = fixture().build();
        let many = find(&image, root(&image, 17), &ucs2("Many"));
        assert!(many.1 as usize > 2 * BLOCK_SIZE);
        let last = find(
            &image,
            many,
            &ucs2("File number 059 with a long name.txt;1"),
        );
        assert_eq!(contents(&image, last), &[59]);
    }

    #[test]
    fn names_differing_only_in_case_get_distinct_primary_names() {
        let iso = fixture();
        let paths = iso.primary_paths();
        assert_eq!(paths["README.TXT"], "README.TXT");
        assert_eq!(paths["readme.txt"], "README1.TXT");
        assert_eq!(paths["QTW/Icon"], "QTW/ICON");
        assert_eq!(paths["A Long Folder/Deeper Still"], "A_LONG_F/DEEPER_S");
        assert_eq!(
            paths["Many/File number 010 with a long name.txt"],
            "MANY/FILE_N10.TXT"
        );

        let image = iso.build();
        let primary_root = root(&image, 16);
        let lower = find(&image, primary_root, b"README1.TXT;1");
        assert_eq!(contents(&image, lower), b"lower");
    }

    #[test]
    fn xa_fields_and_space_padded_escape() {
        let mut iso = fixture();
        iso.xa_system_use(true).pad_joliet_escape_with_spaces(true);
        let image = iso.build();

        let pvd = block(&image, 16);
        assert_eq!(&pvd[1024..1032], b"CD-XA001");
        // The root record's length byte counts the XA field that does not fit.
        assert_eq!(pvd[156], 48);
        assert_eq!(block(&image, 17)[156], 48);
        // The byte after the 34-byte root record field starts the volume set ID.
        assert_eq!(pvd[190], b' ');

        let svd = block(&image, 17);
        assert_eq!(&svd[88..91], b"%/E");
        assert!(svd[91..120].iter().all(|&b| b == b' '));

        let root_extent = root(&image, 17);
        let first = block(&image, root_extent.0);
        let len = first[0] as usize;
        assert_eq!(len, 48);
        assert_eq!(&first[len - 8..len - 6], b"XA");

        let qtw = find(&image, root_extent, &ucs2("QTW"));
        let movie = find(&image, qtw, &ucs2("Myst FlyBy.mov;1"));
        assert_eq!(contents(&image, movie), spanning_data());
    }

    #[test]
    fn joliet_levels_and_primary_only() {
        let mut iso = fixture();
        iso.joliet(Some(JolietLevel::Level1));
        assert_eq!(&block(&iso.build(), 17)[88..91], b"%/@");
        iso.joliet(None);
        let image = iso.build();
        assert_eq!(&block(&image, 17)[..6], b"\xffCD001");
        let readme = find(&image, root(&image, 16), b"README.TXT;1");
        assert_eq!(contents(&image, readme), b"upper");
    }
}
