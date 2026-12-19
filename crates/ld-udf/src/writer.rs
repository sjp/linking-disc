//! The image writer: a `VIDEO_TS` directory in, a disc image out.

use std::fs::{self, File, FileTimes};
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Output, Stdio};
use std::time::{Duration, SystemTime};

use ld_cache::fs::sorted_dir_entries;
use ld_cache::{Cache, Digest, ExternalTool, StageRun};

use crate::error::{Error, IoContext, Result};
use crate::fixup::normalise;

/// A written disc image.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiscImage {
    /// The image file.
    pub path: PathBuf,
    /// The cache key of the run that wrote it.
    pub key: Digest,
}

/// A disc image writer.
pub trait ImageWriter {
    /// Writes the `VIDEO_TS` directory at `video_ts` as a DVD-Video disc image.
    fn write_image(&self, video_ts: &Path) -> Result<DiscImage>;
}

/// The cache stage that runs genisoimage.
pub const STAGE: &str = "genisoimage";

/// Bumped whenever the image changes for the same inputs and settings for a reason the
/// cache key does not otherwise see, such as a change of arguments or of the fix-ups.
const STAGE_VERSION: u32 = 2;

/// The image in the genisoimage stage's entry.
pub const DISC_ISO: &str = "disc.iso";

/// The volume identifier, volume set identifier and application identifier of every
/// image.
pub const VOLUME_ID: &str = "LINKING_DISC";

/// The latest epoch an image can be written for: 2155-12-31 23:59:59 UTC, the last
/// second an ISO 9660 directory record can hold.
pub const MAX_EPOCH: u64 = 5_869_583_999;

/// The directory genisoimage reads as the root, in the entry being built. It holds only
/// `VIDEO_TS`.
const ROOT: &str = "disc";

/// The empty directory genisoimage adds to the root as `AUDIO_TS`, in the entry being
/// built.
const AUDIO_TS: &str = "AUDIO_TS";

/// How much of a failed tool's standard error goes into the error.
const STDERR_TAIL: usize = 2000;

/// The arguments genisoimage runs with, in the entry being built, for `epoch`.
///
/// Every identifier the primary volume descriptor holds is given, so that neither the
/// defaults (the system identifier comes from the build host) nor a `.genisoimagerc`
/// can change it. `-creation-date` sets the volume descriptor dates.
///
/// genisoimage places directories in the order it reads them from the file system,
/// which differs between file systems. So the root it reads holds only `VIDEO_TS`, and
/// `AUDIO_TS` is grafted on after it, which fixes the order whatever the file system.
/// The order of the files within `VIDEO_TS` does not matter: genisoimage sorts them.
pub fn genisoimage_args(epoch: u64) -> Vec<String> {
    let mut args: Vec<String> = ["-dvd-video", "-udf", "-quiet"]
        .into_iter()
        .map(String::from)
        .collect();
    for (option, value) in [
        ("-V", VOLUME_ID),
        ("-volset", VOLUME_ID),
        ("-A", VOLUME_ID),
        ("-publisher", ""),
        ("-p", ""),
        ("-sysid", ""),
        ("-copyright", ""),
        ("-abstract", ""),
        ("-biblio", ""),
    ] {
        args.push(option.to_owned());
        args.push(value.to_owned());
    }
    args.extend([
        "-creation-date".to_owned(),
        epoch.to_string(),
        "-o".to_owned(),
        DISC_ISO.to_owned(),
        "-graft-points".to_owned(),
        ROOT.to_owned(),
        format!("{AUDIO_TS}/={AUDIO_TS}"),
    ]);
    args
}

/// Writes images with the pinned `genisoimage`, as UDF 1.02 with an ISO 9660 bridge
/// and `VIDEO_TS` laid out for DVD-Video, through the work cache.
///
/// 1. `VIDEO_TS` is copied into the entry being built, and an empty `AUDIO_TS` made
///    beside the directory holding it, and every file and directory is given the epoch
///    as its access and modification time.
/// 2. genisoimage runs there with [`genisoimage_args`] and `SOURCE_DATE_EPOCH` set.
/// 3. The copy is removed, and the bytes genisoimage leaves dependent on when and how
///    it ran are rewritten: the UDF recording times and volume set identifier, and the
///    DVD-Video padding, which it fills from uninitialised memory.
///
/// The run is keyed on the content of every `VIDEO_TS` file, the epoch and the
/// genisoimage version. The entry keeps [`DISC_ISO`].
#[derive(Clone, Debug)]
pub struct GenisoimageWriter {
    cache: Cache,
    genisoimage: ExternalTool,
    source_date_epoch: u64,
}

impl GenisoimageWriter {
    /// A writer that builds in `cache` with `genisoimage`, dating everything at
    /// `source_date_epoch`, which must be between 1 and [`MAX_EPOCH`] (genisoimage takes
    /// 0 to mean the current time).
    pub fn new(cache: Cache, genisoimage: ExternalTool, source_date_epoch: u64) -> Result<Self> {
        if !(1..=MAX_EPOCH).contains(&source_date_epoch) {
            return Err(Error::EpochOutOfRange(source_date_epoch));
        }
        Ok(GenisoimageWriter {
            cache,
            genisoimage,
            source_date_epoch,
        })
    }
}

impl ImageWriter for GenisoimageWriter {
    fn write_image(&self, video_ts: &Path) -> Result<DiscImage> {
        let files = video_ts_files(video_ts)?;
        let mut run = StageRun::new(STAGE, STAGE_VERSION)
            .setting("source_date_epoch", self.source_date_epoch.to_string())
            .external_tool(&self.genisoimage);
        for (name, path) in &files {
            run = run.input(format!("VIDEO_TS/{name}"), file_digest(path)?);
        }
        let key = run.key();
        if let Some(entry) = self.cache.lookup(&run)? {
            return Ok(DiscImage {
                path: entry.files_dir().join(DISC_ISO),
                key,
            });
        }

        let pending = self.cache.begin(&run)?;
        let dir = pending.files_dir();
        let root = dir.join(ROOT);
        let copy = root.join("VIDEO_TS");
        let audio = dir.join(AUDIO_TS);
        fs::create_dir_all(&copy).at(&copy)?;
        fs::create_dir(&audio).at(&audio)?;
        let time = SystemTime::UNIX_EPOCH + Duration::from_secs(self.source_date_epoch);
        for (name, path) in &files {
            let to = copy.join(name);
            fs::copy(path, &to).at(&to)?;
            set_time(&to, time)?;
        }
        for path in [&copy, &audio, &root] {
            set_time(path, time)?;
        }

        let output = self
            .genisoimage
            .clone()
            .with_source_date_epoch(self.source_date_epoch)
            .command()
            .current_dir(&dir)
            .args(genisoimage_args(self.source_date_epoch))
            .stdin(Stdio::null())
            .output();
        check(&self.genisoimage, &dir, output)?;
        fs::remove_dir_all(&root).at(&root)?;
        fs::remove_dir(&audio).at(&audio)?;
        normalise(&dir.join(DISC_ISO), self.source_date_epoch)?;
        let entry = pending.commit()?;
        Ok(DiscImage {
            path: entry.files_dir().join(DISC_ISO),
            key,
        })
    }
}

/// The files of the `VIDEO_TS` directory at `dir`, by name.
pub(crate) fn video_ts_files(dir: &Path) -> Result<Vec<(String, PathBuf)>> {
    let mut files = Vec::new();
    for entry in sorted_dir_entries(dir).at(dir)? {
        let path = entry.path();
        let kind = entry.file_type().at(&path)?;
        let name = entry.file_name().into_string();
        match name {
            Ok(name) if kind.is_file() => files.push((name, path)),
            _ => return Err(Error::NotAFile(path)),
        }
    }
    if !files.iter().any(|(name, _)| name == "VIDEO_TS.IFO") {
        return Err(Error::NoVideoManager(dir.to_owned()));
    }
    Ok(files)
}

pub(crate) fn file_digest(path: &Path) -> Result<Digest> {
    let file = File::open(path).at(path)?;
    Ok(Digest::of_reader(file).at(path)?.0)
}

/// Sets the access and modification time of the file or directory at `path`.
fn set_time(path: &Path, time: SystemTime) -> Result<()> {
    let times = FileTimes::new().set_accessed(time).set_modified(time);
    let file = if path.is_dir() {
        File::open(path)
    } else {
        File::options().write(true).open(path)
    };
    file.and_then(|f| f.set_times(times)).at(path)
}

/// Turns the output of `tool`, run in `dir`, into an error unless it succeeded.
fn check(tool: &ExternalTool, dir: &Path, output: io::Result<Output>) -> Result<()> {
    let output = output.map_err(|source| Error::Spawn {
        tool: tool.name().to_owned(),
        dir: dir.to_owned(),
        source,
    })?;
    if output.status.success() {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    let stderr = stderr.trim();
    let start = stderr
        .char_indices()
        .map(|(i, _)| i)
        .find(|&i| stderr.len() - i <= STDERR_TAIL)
        .unwrap_or(stderr.len());
    Err(Error::Failed {
        tool: tool.name().to_owned(),
        dir: dir.to_owned(),
        status: output.status.to_string(),
        stderr: stderr[start..].to_owned(),
    })
}
