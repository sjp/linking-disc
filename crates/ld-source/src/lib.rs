//! Read-only access to the source disc image.
//!
//! The source disc is an ISO 9660 image with a Joliet tree. [`SourceIso`] reads its
//! volume descriptors and directory tree once, then lists the tree in a sorted,
//! deterministic order. Only the blocks that are needed are read; the image is never
//! loaded into memory.
//!
//! Names come from the Joliet tree when there is one, since the primary tree only has
//! upper-case 8.3 names; the primary name of each entry is kept alongside for reference.
//! Paths use `/` separators and have no leading `/` (`QTW/Myst FlyBy.mov`).
//!
//! Before an image is used it is identified by its SHA-256 with [`identify`], against
//! the table of [`KNOWN_INPUTS`]. The files later stages need are chosen with
//! [`SourceIso::extraction`] and copied out with [`SourceIso::extract_to`].

mod error;
mod extract;
mod identify;
mod iso9660;

use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{Read, Seek, Take};
use std::path::Path;

pub use error::{Error, Result};
pub use extract::{ARCHIVES, Extraction, MOVIE_DIR, MOVIE_EXTENSION, Selection};
pub use identify::{
    InputIdentity, KNOWN_INPUTS, KnownInput, SYNTHETIC_INPUT, Sha256Digest, identify, identify_in,
};
pub use iso9660::BLOCK_SIZE;

use error::malformed;
use iso9660::{Blocks, Tree, join};

/// Deepest directory nesting accepted, to stop runaway recursion on a broken image.
const MAX_DEPTH: usize = 64;

/// Where an entry's data lies in the image.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Extent {
    /// First logical block.
    pub lba: u32,
    /// Length in bytes.
    pub length: u32,
}

impl Extent {
    /// Byte offset of the extent in the image.
    pub fn offset(&self) -> u64 {
        u64::from(self.lba) * BLOCK_SIZE as u64
    }
}

/// Whether an entry is a file or a directory.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EntryKind {
    File,
    Dir,
}

/// Which directory tree the listed names come from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NameSource {
    /// The Joliet tree (long, mixed-case names).
    Joliet,
    /// The primary tree, because the image has no Joliet tree.
    Primary,
}

/// One file or directory in the image.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// Full path, `/`-separated, without a leading `/`.
    pub path: String,
    /// Full path in the primary tree, if the entry could be matched to one there.
    /// Equal to `path` when the image has no Joliet tree.
    pub primary_path: Option<String>,
    pub kind: EntryKind,
    /// The file's data, or the directory's records.
    pub extent: Extent,
}

impl Entry {
    /// The file size in bytes (for a directory, the size of its records).
    pub fn size(&self) -> u64 {
        u64::from(self.extent.length)
    }
}

/// An open source image.
pub struct SourceIso<R> {
    blocks: Blocks<R>,
    names: NameSource,
    entries: Vec<Entry>,
    /// Indices into `entries`, keyed by [`fold_case`] of the path.
    by_folded_path: BTreeMap<String, Vec<usize>>,
}

impl SourceIso<File> {
    /// Opens the image at `path`, read-only.
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        Self::new(File::open(path)?)
    }
}

impl<R: Read + Seek> SourceIso<R> {
    /// Reads the directory tree of the image in `reader`.
    pub fn new(reader: R) -> Result<Self> {
        let mut blocks = Blocks::new(reader)?;
        let roots = blocks.read_roots()?;
        let primary = read_tree(&mut blocks, roots.primary, Tree::Primary)?;
        let mut entries = Vec::new();
        let names = match roots.joliet {
            Some(root) => {
                let joliet = read_tree(&mut blocks, root, Tree::Joliet)?;
                flatten(&joliet, Some(&primary), "", Some(""), &mut entries);
                NameSource::Joliet
            }
            None => {
                flatten(&primary, None, "", None, &mut entries);
                for entry in &mut entries {
                    entry.primary_path = Some(entry.path.clone());
                }
                NameSource::Primary
            }
        };
        let mut by_folded_path: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for (i, entry) in entries.iter().enumerate() {
            by_folded_path
                .entry(fold_case(&entry.path))
                .or_default()
                .push(i);
        }
        Ok(Self {
            blocks,
            names,
            entries,
            by_folded_path,
        })
    }

    /// Every file and directory, sorted by path component by component, each directory
    /// before its contents. The root itself is not listed.
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// Every file, in the order of [`entries`](Self::entries).
    pub fn files(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter().filter(|e| e.kind == EntryKind::File)
    }

    /// Looks up a file or directory by path, ignoring case.
    ///
    /// Leading and trailing `/` are ignored. If the path matches several entries that
    /// differ only in case, the result is [`Error::Ambiguous`], even if one of them
    /// matches exactly.
    pub fn find(&self, path: &str) -> Result<&Entry> {
        let path = path.trim_matches('/');
        let matches = self
            .by_folded_path
            .get(&fold_case(path))
            .map(Vec::as_slice)
            .unwrap_or_default();
        match matches {
            [] => Err(Error::NotFound(path.to_owned())),
            [i] => Ok(&self.entries[*i]),
            many => Err(Error::Ambiguous {
                path: path.to_owned(),
                matches: many.iter().map(|&i| self.entries[i].path.clone()).collect(),
            }),
        }
    }

    /// Looks up a file by path, like [`find`](Self::find), and fails if the path names
    /// a directory.
    pub fn find_file(&self, path: &str) -> Result<&Entry> {
        let entry = self.find(path)?;
        if entry.kind != EntryKind::File {
            return Err(Error::NotAFile(entry.path.clone()));
        }
        Ok(entry)
    }

    /// Streams the contents of the file at `path` (looked up as by
    /// [`find_file`](Self::find_file)).
    ///
    /// The returned reader reads straight from the image and ends with the file; nothing
    /// is buffered beyond what the caller reads.
    pub fn open_file(&mut self, path: &str) -> Result<Take<&mut R>> {
        let extent = self.find_file(path)?.extent;
        self.open_extent(extent)
    }

    /// Streams the bytes of `extent`, for example the [`Entry::extent`] of a file
    /// already looked up. Fails if the extent does not lie inside the image.
    pub fn open_extent(&mut self, extent: Extent) -> Result<Take<&mut R>> {
        self.blocks.open_extent(extent)
    }

    /// Which tree the listed names come from.
    pub fn name_source(&self) -> NameSource {
        self.names
    }

    /// Gives the reader back.
    pub fn into_inner(self) -> R {
        self.blocks.into_inner()
    }
}

/// The key under which paths are compared when case is ignored.
fn fold_case(path: &str) -> String {
    path.to_lowercase()
}

/// A directory's contents, keyed by name.
type Dir = BTreeMap<String, Node>;

struct Node {
    kind: EntryKind,
    extent: Extent,
    children: Dir,
}

/// Reads a whole directory tree.
fn read_tree<R: Read + Seek>(blocks: &mut Blocks<R>, root: Extent, tree: Tree) -> Result<Dir> {
    let mut visited = BTreeSet::from([root.lba]);
    read_dir(blocks, root, tree, "", 0, &mut visited)
}

fn read_dir<R: Read + Seek>(
    blocks: &mut Blocks<R>,
    extent: Extent,
    tree: Tree,
    path: &str,
    depth: usize,
    visited: &mut BTreeSet<u32>,
) -> Result<Dir> {
    if depth > MAX_DEPTH {
        return Err(malformed(
            extent.lba,
            format!("directories nested more than {MAX_DEPTH} deep"),
        ));
    }
    let mut dir = Dir::new();
    for record in blocks.read_dir(extent, tree, path)? {
        let child_path = join(path, &record.name);
        let children = match record.kind {
            EntryKind::File => Dir::new(),
            EntryKind::Dir => {
                if !visited.insert(record.extent.lba) {
                    return Err(malformed(
                        extent.lba,
                        format!("directory {child_path:?} reuses another directory's extent"),
                    ));
                }
                read_dir(blocks, record.extent, tree, &child_path, depth + 1, visited)?
            }
        };
        let node = Node {
            kind: record.kind,
            extent: record.extent,
            children,
        };
        if dir.insert(record.name, node).is_some() {
            return Err(malformed(
                extent.lba,
                format!("{child_path:?} appears twice in its directory"),
            ));
        }
    }
    Ok(dir)
}

/// Appends the entries of `dir` and its subdirectories to `out`.
///
/// `primary` is the matching directory of the primary tree, if known, and
/// `primary_path` its path.
fn flatten(
    dir: &Dir,
    primary: Option<&Dir>,
    path: &str,
    primary_path: Option<&str>,
    out: &mut Vec<Entry>,
) {
    let pairs = primary.map(|p| pair(dir, p)).unwrap_or_default();
    for (name, node) in dir {
        let path = join(path, name);
        let primary_name = pairs.get(name.as_str()).copied();
        let entry_primary_path = primary_path
            .zip(primary_name)
            .map(|(dir, name)| join(dir, name));
        out.push(Entry {
            path: path.clone(),
            primary_path: entry_primary_path.clone(),
            kind: node.kind,
            extent: node.extent,
        });
        if node.kind == EntryKind::Dir {
            let primary_children = primary
                .zip(primary_name)
                .and_then(|(p, n)| p.get(n))
                .map(|n| &n.children);
            flatten(
                &node.children,
                primary_children,
                &path,
                entry_primary_path.as_deref(),
                out,
            );
        }
    }
}

/// What identifies an entry across the two trees, which share file extents.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Fingerprint {
    File(Extent),
    /// The extents of every non-empty file in the subtree, sorted.
    Dir(Vec<Extent>),
}

fn fingerprint(node: &Node) -> Fingerprint {
    fn collect(dir: &Dir, out: &mut Vec<Extent>) {
        for node in dir.values() {
            match node.kind {
                EntryKind::File if node.extent.length > 0 => out.push(node.extent),
                EntryKind::File => {}
                EntryKind::Dir => collect(&node.children, out),
            }
        }
    }
    match node.kind {
        EntryKind::File => Fingerprint::File(node.extent),
        EntryKind::Dir => {
            let mut extents = Vec::new();
            collect(&node.children, &mut extents);
            extents.sort();
            Fingerprint::Dir(extents)
        }
    }
}

/// A key under which entries of the two trees are matched.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum MatchKey {
    Fingerprint(Fingerprint),
    Name(EntryKind, String),
    Kind(EntryKind),
}

/// Matches the entries of directory `a` with those of the corresponding directory `b`
/// in the other tree. Returns a map from names in `a` to names in `b`.
///
/// Entries are matched, in turn, by a fingerprint that is unique on both sides (file
/// extent, or the file extents in a subdirectory), then by a name that is unique on both
/// sides when upper-cased, then, per kind, when exactly one entry is left on each side.
/// Anything still unmatched has no counterpart.
fn pair<'a>(a: &'a Dir, b: &'a Dir) -> BTreeMap<&'a str, &'a str> {
    let keys: [fn(&str, &Node) -> Option<MatchKey>; 3] = [
        |_, node| match fingerprint(node) {
            Fingerprint::Dir(extents) if extents.is_empty() => None,
            f => Some(MatchKey::Fingerprint(f)),
        },
        |name, node| Some(MatchKey::Name(node.kind, name.to_uppercase())),
        |_, node| Some(MatchKey::Kind(node.kind)),
    ];
    let mut pairs = BTreeMap::new();
    let mut a_left: BTreeSet<&str> = a.keys().map(String::as_str).collect();
    let mut b_left: BTreeSet<&str> = b.keys().map(String::as_str).collect();
    for key in keys {
        let a_groups = group(a, &a_left, key);
        let b_groups = group(b, &b_left, key);
        for (k, a_names) in a_groups {
            if let ([a_name], Some([b_name])) =
                (a_names.as_slice(), b_groups.get(&k).map(Vec::as_slice))
            {
                pairs.insert(*a_name, *b_name);
                a_left.remove(a_name);
                b_left.remove(b_name);
            }
        }
    }
    pairs
}

/// Groups the named entries of `dir` by `key`, leaving out those without one.
fn group<'a>(
    dir: &'a Dir,
    names: &BTreeSet<&'a str>,
    key: fn(&str, &Node) -> Option<MatchKey>,
) -> BTreeMap<MatchKey, Vec<&'a str>> {
    let mut groups: BTreeMap<MatchKey, Vec<&str>> = BTreeMap::new();
    for &name in names {
        if let Some(k) = key(name, &dir[name]) {
            groups.entry(k).or_default().push(name);
        }
    }
    groups
}
