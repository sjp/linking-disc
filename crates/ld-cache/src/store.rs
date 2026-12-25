//! The on-disk store: entries, atomic commits and manifests.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::error::IoContext;
use crate::fs::{rename, sorted_dir_entries};
use crate::{Digest, Error, Json, Result, StageRun};

/// Directory, inside an entry, that holds the stage's output files.
const FILES_DIR: &str = "files";
/// The entry's manifest.
const MANIFEST_FILE: &str = "manifest.json";
/// Marker written last; an entry without it is incomplete.
const COMPLETE_FILE: &str = "complete";
/// Keys of a file's manifest record that the cache fills in itself.
const RESERVED_FILE_KEYS: [&str; 2] = ["sha256", "size"];

/// Numbers the temporary directories this process creates, so that threads building
/// the same entry at once never share one.
static NEXT_TMP: AtomicU64 = AtomicU64::new(0);

/// Extra details of output files, by path and then by name.
type FileDetails = BTreeMap<String, BTreeMap<String, Json>>;

/// The work cache rooted at a directory given by the caller.
#[derive(Clone, Debug)]
pub struct Cache {
    root: PathBuf,
}

impl Cache {
    /// The cache under `root` (typically `work/`). Nothing is created until a run is
    /// committed.
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Cache { root: root.into() }
    }

    /// The work root.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The completed entry for `run`, if there is one.
    pub fn lookup(&self, run: &StageRun) -> Result<Option<Entry>> {
        let entry = Entry {
            dir: self.entry_dir(run)?,
        };
        Ok(entry.is_complete(&run.key())?.then_some(entry))
    }

    /// Starts building the entry for `run` in a temporary directory. The stage writes
    /// its output under [`Pending::files_dir`], then calls [`Pending::commit`].
    pub fn begin(&self, run: &StageRun) -> Result<Pending> {
        let dest = self.entry_dir(run)?;
        let key = run.key();
        let stage_dir = dest.parent().expect("entry has a stage directory");
        // The process ID and a number counted within the process keep concurrent runs
        // of the same stage apart, in other processes or other threads; they only name
        // the temporary directory and never reach the output.
        let n = NEXT_TMP.fetch_add(1, Ordering::Relaxed);
        let tmp = stage_dir.join(format!(".tmp-{key}-{}-{n}", std::process::id()));
        if tmp.exists() {
            fs::remove_dir_all(&tmp).at(&tmp)?;
        }
        let files = tmp.join(FILES_DIR);
        fs::create_dir_all(&files).at(&files)?;
        Ok(Pending {
            run: run.clone(),
            key,
            tmp,
            dest,
            details: FileDetails::new(),
            committed: false,
        })
    }

    fn entry_dir(&self, run: &StageRun) -> Result<PathBuf> {
        let valid = !run.stage.is_empty()
            && run
                .stage
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_');
        if !valid {
            return Err(Error::InvalidStage(run.stage.clone()));
        }
        Ok(self.root.join(&run.stage).join(run.key().to_string()))
    }
}

/// A completed cache entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    dir: PathBuf,
}

impl Entry {
    /// The entry directory, `<root>/<stage>/<key>`.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The stage's output files.
    pub fn files_dir(&self) -> PathBuf {
        self.dir.join(FILES_DIR)
    }

    /// The manifest.
    pub fn manifest_path(&self) -> PathBuf {
        self.dir.join(MANIFEST_FILE)
    }

    fn is_complete(&self, key: &Digest) -> Result<bool> {
        let marker = self.dir.join(COMPLETE_FILE);
        match fs::read(&marker) {
            Ok(contents) => Ok(contents == marker_contents(key).as_bytes()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(e) if e.kind() == io::ErrorKind::NotADirectory => Ok(false),
            Err(e) => Err(e).at(marker),
        }
    }
}

/// An entry being built. Dropping it without committing removes the temporary
/// directory; if the process dies instead, the directory is left behind but is never
/// taken for an entry.
#[derive(Debug)]
pub struct Pending {
    run: StageRun,
    key: Digest,
    tmp: PathBuf,
    dest: PathBuf,
    details: FileDetails,
    committed: bool,
}

impl Pending {
    /// Where the stage writes its output.
    pub fn files_dir(&self) -> PathBuf {
        self.tmp.join(FILES_DIR)
    }

    /// The cache key of the run.
    pub fn key(&self) -> Digest {
        self.key
    }

    /// Records a detail of the output file at `path` (`/`-separated, relative to
    /// [`files_dir`](Self::files_dir)), such as where it came from. It is written to the
    /// file's record in the manifest, next to its SHA-256 and size.
    ///
    /// [`commit`](Self::commit) fails if no such file was written, or if `name` is
    /// `sha256` or `size`.
    pub fn describe_file(
        &mut self,
        path: impl Into<String>,
        name: impl Into<String>,
        value: impl Into<Json>,
    ) {
        self.details
            .entry(path.into())
            .or_default()
            .insert(name.into(), value.into());
    }

    /// Hashes the output files, writes the manifest and the completion marker, and moves
    /// the entry into place.
    ///
    /// If another process or thread completed the same entry first, its entry is kept (it has the
    /// same content) and this one is discarded. An incomplete entry left at the
    /// destination by an older run is replaced.
    pub fn commit(mut self) -> Result<Entry> {
        let files = hash_tree(&self.files_dir())?;
        check_details(&self.details, &files)?;
        let manifest = manifest(&self.run, &self.key, &files, &self.details);
        write_synced(&self.tmp.join(MANIFEST_FILE), manifest.as_bytes())?;
        write_synced(
            &self.tmp.join(COMPLETE_FILE),
            marker_contents(&self.key).as_bytes(),
        )?;

        let entry = Entry {
            dir: self.dest.clone(),
        };
        // Renaming onto a complete entry fails, as its directory is not empty: the
        // entry another process or thread committed first is kept. Only an incomplete
        // entry is removed, then the rename tried again.
        if let Err(e) = rename(&self.tmp, &self.dest) {
            if entry.is_complete(&self.key)? {
                return Ok(entry);
            }
            if fs::symlink_metadata(&self.dest).is_err() {
                return Err(e).at(&self.dest);
            }
            match fs::remove_dir_all(&self.dest) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e).at(&self.dest),
                _ => {}
            }
            if let Err(e) = rename(&self.tmp, &self.dest) {
                if entry.is_complete(&self.key)? {
                    return Ok(entry);
                }
                return Err(e).at(&self.dest);
            }
        }
        self.committed = true;
        Ok(entry)
    }
}

impl Drop for Pending {
    fn drop(&mut self) {
        if !self.committed {
            let _ = fs::remove_dir_all(&self.tmp);
        }
    }
}

fn marker_contents(key: &Digest) -> String {
    format!("{key}\n")
}

/// SHA-256 and size of every regular file under `dir`, keyed by `/`-separated path
/// relative to `dir`. Each file is synced to disk as it is hashed, so a committed entry
/// never refers to data that is still only in memory.
fn hash_tree(dir: &Path) -> Result<BTreeMap<String, (Digest, u64)>> {
    let mut files = BTreeMap::new();
    let mut stack = vec![(dir.to_owned(), String::new())];
    while let Some((dir, prefix)) = stack.pop() {
        for entry in sorted_dir_entries(&dir).at(&dir)? {
            let path = entry.path();
            let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
                return Err(Error::UnsupportedOutput {
                    path,
                    reason: "the file name is not UTF-8",
                });
            };
            let rel = format!("{prefix}{name}");
            let file_type = entry.file_type().at(&path)?;
            if file_type.is_dir() {
                stack.push((path, format!("{rel}/")));
            } else if file_type.is_file() {
                let file = open_to_sync(&path).at(&path)?;
                let hashed = Digest::of_reader(&file).at(&path)?;
                file.sync_all().at(&path)?;
                files.insert(rel, hashed);
            } else {
                return Err(Error::UnsupportedOutput {
                    path,
                    reason: "only regular files and directories are allowed",
                });
            }
        }
    }
    Ok(files)
}

/// Opens the file at `path` to be read and synced. Windows only syncs a file open for
/// writing.
fn open_to_sync(path: &Path) -> io::Result<File> {
    File::options().read(true).write(cfg!(windows)).open(path)
}

fn check_details(details: &FileDetails, files: &BTreeMap<String, (Digest, u64)>) -> Result<()> {
    for (path, names) in details {
        let reason = if !files.contains_key(path) {
            "no such output file".to_owned()
        } else if let Some(name) = RESERVED_FILE_KEYS.iter().find(|k| names.contains_key(**k)) {
            format!("{name:?} is filled in by the cache")
        } else {
            continue;
        };
        return Err(Error::InvalidFileDetail {
            path: path.clone(),
            reason,
        });
    }
    Ok(())
}

fn manifest(
    run: &StageRun,
    key: &Digest,
    files: &BTreeMap<String, (Digest, u64)>,
    details: &FileDetails,
) -> String {
    let inputs: BTreeMap<_, _> = run
        .inputs
        .iter()
        .map(|(name, digest)| (name.clone(), Json::from(digest.to_string())))
        .collect();
    let files: BTreeMap<_, _> = files
        .iter()
        .map(|(path, (digest, size))| {
            let extra = details.get(path).cloned().unwrap_or_default();
            let file = Json::from(extra)
                .with("sha256", digest.to_string())
                .with("size", *size);
            (path.clone(), file)
        })
        .collect();
    Json::object()
        .with("files", files)
        .with("inputs", inputs)
        .with("key", key.to_string())
        .with("settings", run.settings.clone())
        .with("stage", run.stage.clone())
        .with("stage_version", run.stage_version)
        .with("tool_mismatches", run.tool_mismatches.clone())
        .with("tools", run.tools.clone())
        .to_pretty_string()
}

fn write_synced(path: &Path, contents: &[u8]) -> Result<()> {
    let mut file = File::create(path).at(path)?;
    file.write_all(contents).at(path)?;
    file.sync_all().at(path)
}
