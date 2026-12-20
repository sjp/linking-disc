//! A movie's pictures, decoded with the pinned `ffmpeg`.

use std::ffi::OsString;
use std::io::Read;
use std::path::Path;
use std::process::Stdio;

use image::RgbImage;
use ld_cache::ExternalTool;

use crate::{Error, Result};

/// Decodes the movie at `path`, whose pictures are `width` by `height`, with the pinned
/// `ffmpeg` and hands each picture, as RGB, to `each` in order, each as it was coded:
/// none is repeated or dropped to make a constant rate. Returns the number of pictures.
///
/// The decoders and the conversion to RGB run ffmpeg's plain C code (`-cpuflags 0`),
/// not the code written for the CPU, so the pictures are the same on every CPU
/// architecture. Myst's movies are small, so it costs little.
///
/// A decoder may give pictures larger than the movie declares (the Sorenson fly-bys
/// decode 304 lines for a declared 302); each is cropped to its top left `width` by
/// `height` pixels.
pub fn decode_frames(
    ffmpeg: &ExternalTool,
    path: &Path,
    width: u32,
    height: u32,
    mut each: impl FnMut(RgbImage),
) -> Result<usize> {
    // The `file:` protocol stops a path that looks like a URL or an option from being
    // read as one.
    let mut input = OsString::from("file:");
    input.push(path.as_os_str());
    let spawn_error = |source| Error::Spawn {
        tool: ffmpeg.name().to_owned(),
        path: path.to_owned(),
        source,
    };
    let mut child = ffmpeg
        .command()
        .args([
            "-v",
            "error",
            "-hide_banner",
            "-nostdin",
            "-cpuflags",
            "0",
            "-threads",
            "1",
            "-i",
        ])
        .arg(input)
        .args(["-map", "0:v:0", "-fps_mode", "passthrough", "-vf"])
        // Cropped after the conversion to RGB, which crops to the exact line.
        .arg(format!("format=rgb24,crop={width}:{height}:0:0"))
        .args(["-f", "rawvideo", "-pix_fmt", "rgb24", "-"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(spawn_error)?;
    let size = width as usize * height as usize * 3;
    let mut stdout = child.stdout.take().expect("stdout is piped");
    let mut count = 0;
    loop {
        let mut buffer = vec![0; size];
        match read_full(&mut stdout, &mut buffer) {
            Ok(true) => {
                count += 1;
                each(RgbImage::from_raw(width, height, buffer).expect("the buffer fits"));
            }
            Ok(false) => break,
            Err(source) => {
                return Err(Error::Io {
                    path: path.to_owned(),
                    source,
                });
            }
        }
    }
    let output = child.wait_with_output().map_err(spawn_error)?;
    if !output.status.success() {
        return Err(Error::Failed {
            tool: ffmpeg.name().to_owned(),
            path: path.to_owned(),
            status: output.status.to_string(),
            stderr: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        });
    }
    Ok(count)
}

/// Fills `buffer` from `reader`: `true` if it was filled, `false` at the end of the data.
/// A part-filled buffer at the end is dropped.
fn read_full(reader: &mut impl Read, buffer: &mut [u8]) -> std::io::Result<bool> {
    let mut filled = 0;
    while filled < buffer.len() {
        match reader.read(&mut buffer[filled..]) {
            Ok(0) => return Ok(false),
            Ok(n) => filled += n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_buffer_is_filled_across_short_reads_and_a_partial_end_is_dropped() {
        let data: Vec<u8> = (0..10).collect();
        let mut reader = std::io::Cursor::new(data);
        let mut buffer = [0; 4];
        assert!(read_full(&mut reader, &mut buffer).unwrap());
        assert_eq!(buffer, [0, 1, 2, 3]);
        assert!(read_full(&mut reader, &mut buffer).unwrap());
        assert_eq!(buffer, [4, 5, 6, 7]);
        assert!(!read_full(&mut reader, &mut buffer).unwrap());
    }
}
