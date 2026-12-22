use anyhow::{ensure, Result};
use clap::{Parser, Subcommand};
use groovelint_testlib::{generate, probe};
use std::path::PathBuf;

/// Test libraries and raw read speed for groovelint development.
#[derive(Parser)]
#[command(version)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Create a synthetic library in an empty or new folder
    Generate {
        dir: PathBuf,
        /// Minimum number of tracks
        #[arg(long, default_value_t = 1000)]
        tracks: usize,
        #[arg(long, default_value_t = 1)]
        seed: u64,
        /// Share of albums with a defect, in percent
        #[arg(long, default_value_t = 40, value_parser = clap::value_parser!(u8).range(0..=100))]
        defects: u8,
    },
    /// Read all tags once and print the speed as JSON (read-only)
    Probe { dir: PathBuf },
}

fn main() -> Result<()> {
    match Cli::parse().command {
        Command::Generate {
            dir,
            tracks,
            seed,
            defects,
        } => {
            let opts = generate::Options {
                tracks,
                seed,
                defect_percent: defects,
            };
            let m = generate::generate(&dir, &opts)?;
            println!(
                "{} tracks in {} albums, {} with a defect",
                m.tracks,
                m.albums.len(),
                m.albums.iter().filter(|a| a.defect.is_some()).count()
            );
        }
        Command::Probe { dir } => {
            ensure!(dir.is_dir(), "{} is not a folder", dir.display());
            println!("{}", serde_json::to_string_pretty(&probe::probe(&dir))?);
        }
    }
    Ok(())
}
