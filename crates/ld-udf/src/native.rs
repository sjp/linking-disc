//! The native image writer: UDF 1.02 with an ISO 9660 bridge, written in Rust.

use std::path::Path;

use ld_cache::{Cache, StageRun};

use crate::error::{Error, Result};
use crate::writer::{DiscImage, ImageWriter, file_digest, video_ts_files};
use crate::{DISC_ISO, MAX_EPOCH, image, layout};

/// The cache stage that writes images natively.
pub const NATIVE_STAGE: &str = "udf-image";

/// Bumped whenever the image changes for the same inputs and epoch.
const NATIVE_STAGE_VERSION: u32 = 1;

/// Writes images itself, as UDF 1.02 with an ISO 9660 bridge (no Joliet, no Rock
/// Ridge), through the work cache.
///
/// The root holds `VIDEO_TS` and an empty `AUDIO_TS`. The `VIDEO_TS` files are
/// contiguous, in DVD-Video order, each starting at the sector its IFOs record relative
/// to `VIDEO_TS.IFO`, any space the IFOs reserve but no file fills written as zeros.
/// Every date is the epoch and every identifier [`VOLUME_ID`](crate::VOLUME_ID), so the
/// image depends only on the files and the epoch, not on the host, the time, the
/// environment or the order the file system lists the directory in.
///
/// Each file is recorded as a single extent, which holds up to
/// [`MAX_FILE_SIZE`](crate::MAX_FILE_SIZE) bytes; DVD-Video splits title VOBs before
/// 1 GiB, so every `VIDEO_TS` file fits, and a larger one is an error. A `VIDEO_TS`
/// whose files do not fit where its IFOs place them, or that holds anything but
/// DVD-Video files, is an error too.
///
/// The run is keyed on the content of every `VIDEO_TS` file and the epoch. The entry
/// keeps [`DISC_ISO`].
#[derive(Clone, Debug)]
pub struct NativeWriter {
    cache: Cache,
    source_date_epoch: u64,
}

impl NativeWriter {
    /// A writer that builds in `cache`, dating everything at `source_date_epoch`, which
    /// must be between 1 and [`MAX_EPOCH`].
    pub fn new(cache: Cache, source_date_epoch: u64) -> Result<Self> {
        if !(1..=MAX_EPOCH).contains(&source_date_epoch) {
            return Err(Error::EpochOutOfRange(source_date_epoch));
        }
        Ok(NativeWriter {
            cache,
            source_date_epoch,
        })
    }
}

impl ImageWriter for NativeWriter {
    fn write_image(&self, video_ts: &Path) -> Result<DiscImage> {
        let files = video_ts_files(video_ts)?;
        // Before reading any of them.
        layout::check_sizes(&files)?;
        let mut run = StageRun::new(NATIVE_STAGE, NATIVE_STAGE_VERSION)
            .setting("source_date_epoch", self.source_date_epoch.to_string());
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

        let layout = layout::plan(video_ts, &files)?;
        let pending = self.cache.begin(&run)?;
        image::write(
            &pending.files_dir().join(DISC_ISO),
            &layout,
            self.source_date_epoch,
        )?;
        let entry = pending.commit()?;
        Ok(DiscImage {
            path: entry.files_dir().join(DISC_ISO),
            key,
        })
    }
}
