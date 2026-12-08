//! `linking-disc` command-line interface.

use anyhow::{Result, bail};
use clap::{Parser, Subcommand};

mod util;

/// Convert a Myst Masterpiece Edition disc image into a DVD-Video ISO.
#[derive(Debug, Parser)]
#[command(name = "linking-disc", version, about)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// List every file and resource in the source disc image.
    Inventory,
    /// Extract the source disc image into the work cache.
    Extract,
    /// Build the DVD-Video ISO.
    Build,
    /// Rebuild and check that the output is byte-identical.
    Verify,
}

impl Command {
    fn name(&self) -> &'static str {
        match self {
            Command::Inventory => "inventory",
            Command::Extract => "extract",
            Command::Build => "build",
            Command::Verify => "verify",
        }
    }
}

fn run(cli: Cli) -> Result<()> {
    bail!("`{}` is not implemented yet", cli.command.name())
}

fn main() -> Result<()> {
    run(Cli::parse())
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn cli_definition_is_valid() {
        Cli::command().debug_assert();
    }
}
