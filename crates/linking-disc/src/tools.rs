//! Finding the external tools and checking them against the pinned versions.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::PathBuf;

use anyhow::{Context, Result, anyhow, bail};
use ld_cache::tools::PINNED_TOOLS;
use ld_cache::{Error, ExternalTool, ToolPin};

/// How the external tools are found and checked for this run.
#[derive(Debug)]
pub struct Tools {
    pins: Vec<ToolPin>,
    /// `PATH`, read once at startup.
    search_path: OsString,
    /// Binaries given with `--tool NAME=PATH`, used instead of a `PATH` lookup.
    explicit: BTreeMap<String, PathBuf>,
    /// Whether a version other than the pinned one is an error, not a warning.
    require_pinned: bool,
}

impl Tools {
    pub fn new(explicit: &[(String, PathBuf)], require_pinned: bool) -> Result<Tools> {
        let pins = ToolPin::parse_list(PINNED_TOOLS)?;
        for (name, _) in explicit {
            if !pins.iter().any(|pin| &pin.name == name) {
                bail!(
                    "--tool {name}=…: not one of the pinned tools ({})",
                    names(&pins)
                );
            }
        }
        #[allow(
            clippy::disallowed_methods,
            reason = "the CLI looks up the tools once; their versions, not their paths, reach the output"
        )]
        let search_path = std::env::var_os("PATH").unwrap_or_default();
        Ok(Tools {
            pins,
            search_path,
            explicit: explicit.iter().cloned().collect(),
            require_pinned,
        })
    }

    /// Finds `name` and checks its version. A mismatch prints a warning, or is an
    /// error if `--require-pinned-tools` was given; record the tool with `StageRun::external_tool` so that the mismatch reaches the manifest.
    pub fn get(&self, name: &str) -> Result<ExternalTool> {
        let pin = self
            .pins
            .iter()
            .find(|pin| pin.name == name)
            .with_context(|| format!("{name} is not one of the pinned tools"))?
            .clone();
        let tool = match self.explicit.get(name) {
            Some(path) => ExternalTool::open(pin, path)?,
            None => ExternalTool::find(pin, &self.search_path).map_err(|e| match e {
                Error::ToolNotFound { .. } => {
                    anyhow!("{e}\nInstall it, or give its binary with --tool {name}=PATH.")
                }
                e => e.into(),
            })?,
        };
        if !tool.matches() && !self.require_pinned {
            eprintln!(
                "warning: {name} ({}) is not the pinned version, so the output may \
                 differ from other builds; the mismatch is recorded in the manifest\n  \
                 expected: {}\n  found:    {}",
                tool.path().display(),
                tool.pin().version,
                tool.version()
            );
        }
        tool.check(!self.require_pinned)
            .map_err(|e| anyhow!("{e}\nRerun without --require-pinned-tools to use it anyway."))
    }

    /// The `tools` command: checks `names` (all pinned tools if empty) and prints each one.
    pub fn check(&self, names: &[String]) -> Result<()> {
        let names: Vec<&str> = if names.is_empty() {
            self.pins.iter().map(|pin| pin.name.as_str()).collect()
        } else {
            names.iter().map(String::as_str).collect()
        };
        let mut failed = 0;
        for name in names {
            match self.get(name) {
                Ok(tool) => println!("{name}: {} ({})", tool.version(), tool.path().display()),
                Err(e) => {
                    eprintln!("error: {e:#}");
                    failed += 1;
                }
            }
        }
        if failed > 0 {
            bail!("{failed} external tool(s) failed the check");
        }
        Ok(())
    }
}

fn names(pins: &[ToolPin]) -> String {
    pins.iter()
        .map(|pin| pin.name.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

/// Parses a `--tool NAME=PATH` value.
pub fn parse_tool_arg(value: &str) -> Result<(String, PathBuf), String> {
    match value.split_once('=') {
        Some((name, path)) if !name.is_empty() && !path.is_empty() => {
            Ok((name.to_owned(), PathBuf::from(path)))
        }
        _ => Err("expected NAME=PATH, e.g. ffmpeg=/usr/bin/ffmpeg".to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tool_arg_is_name_equals_path() {
        assert_eq!(
            parse_tool_arg("ffmpeg=/opt/ff=mpeg").unwrap(),
            ("ffmpeg".to_owned(), PathBuf::from("/opt/ff=mpeg"))
        );
        // A Windows path, with a drive letter, backslashes and spaces, is kept as it is.
        let windows = r"C:\Program Files\ffmpeg 7\bin\ffmpeg.exe";
        assert_eq!(
            parse_tool_arg(&format!("ffmpeg={windows}")).unwrap(),
            ("ffmpeg".to_owned(), PathBuf::from(windows))
        );
        for bad in ["ffmpeg", "=/usr/bin/ffmpeg", "ffmpeg="] {
            assert!(parse_tool_arg(bad).is_err(), "{bad}");
        }
    }
}
