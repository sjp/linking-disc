//! External tools: the pinned versions, finding the binaries, checking their versions and
//! running them in a fixed environment.
//!
//! The expected versions live in `tool-versions.tsv` at the root of the repository, one
//! line per tool, and are compiled in as [`PINNED_TOOLS`]. Each line names the tool, the
//! Debian package and version that provide it, how to make the binary print its version,
//! and the first line it prints. Only that version line is checked here; the package
//! version is for the devcontainer setup, which prints both in the same format.

use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::{Error, Result};

/// The committed list of expected tool versions, in the format [`ToolPin::parse_list`]
/// reads.
pub const PINNED_TOOLS: &str = include_str!("../../../tool-versions.tsv");

/// The only environment variables a tool sees, apart from `SOURCE_DATE_EPOCH` when the
/// caller sets it and, on Windows, `SystemRoot`: everything else is cleared, so the
/// caller's locale, time zone, home directory and so on cannot change the output.
///
/// `SystemRoot` is where Windows is installed. Parts of Windows (sockets, random numbers,
/// .NET) find their own files through it, and a program that uses them can fail without
/// it.
pub const TOOL_ENV: [(&str, &str); 2] = [("LC_ALL", "C.UTF-8"), ("TZ", "UTC")];

/// Which output stream a tool prints its version on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stream {
    /// Standard output.
    Stdout,
    /// Standard error.
    Stderr,
}

/// The expected version of one external tool.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolPin {
    /// The tool, which is also the name of its binary, e.g. `ffprobe`.
    pub name: String,
    /// The Debian package that provides it, e.g. `ffmpeg`.
    pub package: String,
    /// The exact version of that package.
    pub package_version: String,
    /// Where the binary prints its version when run with [`version_args`](Self::version_args).
    pub version_stream: Stream,
    /// Arguments that make the binary print its version.
    pub version_args: Vec<String>,
    /// The first line the binary prints on [`version_stream`](Self::version_stream).
    pub version: String,
}

impl ToolPin {
    /// Parses a list of pins: one tool per line, with five tab-separated fields (tool,
    /// package, package version, version query, version line). The version query is the
    /// stream (`stdout` or `stderr`) followed by the arguments, separated by spaces. Empty
    /// lines and lines starting with `#` are ignored.
    pub fn parse_list(text: &str) -> Result<Vec<ToolPin>> {
        let mut pins: Vec<ToolPin> = Vec::new();
        for (index, line) in text.lines().enumerate() {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let invalid = |reason: &str| Error::InvalidToolList {
                line: index + 1,
                reason: reason.to_owned(),
            };
            let fields: Vec<&str> = line.split('\t').collect();
            let [name, package, package_version, query, version] = fields[..] else {
                return Err(invalid("expected 5 tab-separated fields"));
            };
            if [name, package, package_version, query, version]
                .iter()
                .any(|field| field.trim().is_empty() || field.trim() != *field)
            {
                return Err(invalid("fields must be non-empty, without outer spaces"));
            }
            let mut query = query.split(' ');
            let version_stream = match query.next() {
                Some("stdout") => Stream::Stdout,
                Some("stderr") => Stream::Stderr,
                _ => {
                    return Err(invalid(
                        "the version query must start with stdout or stderr",
                    ));
                }
            };
            if pins.iter().any(|pin| pin.name == name) {
                return Err(invalid("the tool is listed twice"));
            }
            pins.push(ToolPin {
                name: name.to_owned(),
                package: package.to_owned(),
                package_version: package_version.to_owned(),
                version_stream,
                version_args: query.map(str::to_owned).collect(),
                version: version.to_owned(),
            });
        }
        Ok(pins)
    }

    /// The pin of `name` in [`PINNED_TOOLS`].
    pub fn pinned(name: &str) -> Result<ToolPin> {
        ToolPin::parse_list(PINNED_TOOLS)?
            .into_iter()
            .find(|pin| pin.name == name)
            .ok_or_else(|| Error::ToolNotPinned(name.to_owned()))
    }
}

/// An external tool whose binary has been found and whose version has been queried.
///
/// The actual version (not the expected one) goes into cache keys and manifests, through
/// [`StageRun::external_tool`](crate::StageRun::external_tool).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExternalTool {
    pin: ToolPin,
    path: PathBuf,
    version: String,
    source_date_epoch: Option<u64>,
}

impl ExternalTool {
    /// Queries the version of the binary at `path`, expected to be `pin`. It is run the
    /// same way as by [`command`](Self::command). A mismatch is not an error here; see
    /// [`check`](Self::check).
    pub fn open(pin: ToolPin, path: impl Into<PathBuf>) -> Result<ExternalTool> {
        let path = path.into();
        let output = clean_command(&path, None)
            .args(&pin.version_args)
            .stdin(Stdio::null())
            .output()
            .map_err(|source| match source.kind() {
                io::ErrorKind::NotFound => Error::ToolNotFound {
                    tool: pin.name.clone(),
                    location: path.display().to_string(),
                },
                _ => Error::ToolVersionQuery {
                    tool: pin.name.clone(),
                    path: path.clone(),
                    reason: source.to_string(),
                },
            })?;
        let printed = match pin.version_stream {
            Stream::Stdout => output.stdout,
            Stream::Stderr => output.stderr,
        };
        let version = String::from_utf8_lossy(&printed)
            .lines()
            .next()
            .map(|line| line.trim_end().to_owned())
            .filter(|line| !line.is_empty())
            .ok_or_else(|| Error::ToolVersionQuery {
                tool: pin.name.clone(),
                path: path.clone(),
                reason: format!("nothing printed ({})", output.status),
            })?;
        Ok(ExternalTool {
            pin,
            path,
            version,
            source_date_epoch: None,
        })
    }

    /// Finds the binary named `pin.name` in `search_path` (a `PATH`-style list of
    /// directories, passed in by the caller), as [`find_in_path`] does, and queries its
    /// version.
    pub fn find(pin: ToolPin, search_path: &OsStr) -> Result<ExternalTool> {
        let path = find_in_path(&pin.name, search_path).ok_or_else(|| Error::ToolNotFound {
            tool: pin.name.clone(),
            location: "PATH".to_owned(),
        })?;
        ExternalTool::open(pin, path)
    }

    /// Fails with [`Error::ToolVersionMismatch`] if the version differs from the pinned
    /// one, unless `allow_mismatch` is set.
    pub fn check(self, allow_mismatch: bool) -> Result<ExternalTool> {
        if self.matches() || allow_mismatch {
            Ok(self)
        } else {
            Err(Error::ToolVersionMismatch {
                tool: self.pin.name.clone(),
                path: self.path.clone(),
                expected: self.pin.version.clone(),
                found: self.version.clone(),
            })
        }
    }

    /// Sets `SOURCE_DATE_EPOCH` for every run of the tool.
    #[must_use]
    pub fn with_source_date_epoch(mut self, epoch: u64) -> Self {
        self.source_date_epoch = Some(epoch);
        self
    }

    /// The tool's name.
    pub fn name(&self) -> &str {
        &self.pin.name
    }

    /// The binary.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The version line the binary printed.
    pub fn version(&self) -> &str {
        &self.version
    }

    /// The pin it was checked against.
    pub fn pin(&self) -> &ToolPin {
        &self.pin
    }

    /// Whether the version is the pinned one.
    pub fn matches(&self) -> bool {
        self.version == self.pin.version
    }

    /// A command that runs the tool with a cleared environment holding only
    /// [`TOOL_ENV`], `SOURCE_DATE_EPOCH` if set and, on Windows, `SystemRoot`.
    pub fn command(&self) -> Command {
        clean_command(&self.path, self.source_date_epoch)
    }
}

fn clean_command(path: &Path, source_date_epoch: Option<u64>) -> Command {
    let mut command = Command::new(path);
    command.env_clear().envs(TOOL_ENV);
    #[cfg(windows)]
    command.envs(system_root().map(|root| ("SystemRoot", root)));
    if let Some(epoch) = source_date_epoch {
        command.env("SOURCE_DATE_EPOCH", epoch.to_string());
    }
    command
}

/// `SystemRoot`, as this process sees it.
#[cfg(windows)]
fn system_root() -> Option<std::ffi::OsString> {
    #[allow(
        clippy::disallowed_methods,
        reason = "a tool may not run without it; it only says where Windows is installed"
    )]
    std::env::var_os("SystemRoot")
}

/// The first executable file called `name` (on Windows, `name.exe`) in the directories of
/// `search_path`. Empty entries, which would mean the current directory, are skipped.
pub fn find_in_path(name: &str, search_path: &OsStr) -> Option<PathBuf> {
    let file_name = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    std::env::split_paths(search_path)
        .filter(|dir| !dir.as_os_str().is_empty())
        .map(|dir| dir.join(&file_name))
        .find(|path| is_executable(path))
}

#[cfg(unix)]
fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path.metadata()
        .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn is_executable(path: &Path) -> bool {
    path.is_file()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pinned_list_has_the_pipeline_tools() {
        let pins = ToolPin::parse_list(PINNED_TOOLS).unwrap();
        let names: Vec<&str> = pins.iter().map(|pin| pin.name.as_str()).collect();
        assert_eq!(
            names,
            ["ffmpeg", "ffprobe", "dvdauthor", "spumux", "genisoimage"]
        );
        let spumux = ToolPin::pinned("spumux").unwrap();
        assert_eq!(spumux.package, "dvdauthor");
        assert_eq!(spumux.version_stream, Stream::Stderr);
        assert_eq!(spumux.version_args, ["-h"]);
    }

    #[test]
    fn unknown_tool_is_not_pinned() {
        assert!(matches!(
            ToolPin::pinned("mkisofs"),
            Err(Error::ToolNotPinned(name)) if name == "mkisofs"
        ));
    }

    #[test]
    fn parses_a_line() {
        let pins =
            ToolPin::parse_list("# comment\n\nt\tpkg\t1:2-3\tstdout -v -x\tt 2.0 (x)\n").unwrap();
        assert_eq!(
            pins,
            [ToolPin {
                name: "t".into(),
                package: "pkg".into(),
                package_version: "1:2-3".into(),
                version_stream: Stream::Stdout,
                version_args: vec!["-v".into(), "-x".into()],
                version: "t 2.0 (x)".into(),
            }]
        );
    }

    #[test]
    fn rejects_malformed_lines() {
        for (text, line) in [
            ("t\tpkg\t1\tstdout -v\n", 1),
            ("# c\nt\tpkg\t1\tstdout -v\tv\tmore\n", 2),
            ("t\tpkg\t1\tstdin -v\tv\n", 1),
            ("t\tpkg\t\tstdout -v\tv\n", 1),
            ("t\tpkg\t1\tstdout -v\tv \n", 1),
            ("t\tpkg\t1\tstdout\tv\nt\tpkg\t1\tstdout\tv\n", 2),
        ] {
            match ToolPin::parse_list(text) {
                Err(Error::InvalidToolList { line: l, .. }) => assert_eq!(l, line, "{text:?}"),
                other => panic!("{text:?}: {other:?}"),
            }
        }
    }
}
