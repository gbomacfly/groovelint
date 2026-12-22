use anyhow::{bail, Context, Result};
use clap::{Args, Parser, Subcommand};
use groovelint_core::album::{group, Kind};
use groovelint_core::check::{check, Covers, Finding};
use groovelint_core::db::{Db, Library};
use groovelint_core::scan::{scan, Summary};
use serde::Serialize;
use std::collections::BTreeMap;
use std::io::{self, BufWriter, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

// The allocator of musl makes parallel scans several times slower.
#[cfg(target_env = "musl")]
#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

/// A linter for your music library. Never writes to your music folders.
///
/// Exit codes: 0 = fine, 1 = `check` found problems, 2 = error.
#[derive(Parser)]
#[command(version, arg_required_else_help = true)]
struct Cli {
    /// Database file [default: ~/.local/share/groovelint/groovelint.db]
    #[arg(long, global = true, env = "GROOVELINT_DB", value_name = "FILE")]
    db: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Read new and changed files into the database
    Scan {
        #[command(flatten)]
        target: Target,
        /// Print the result as JSON
        #[arg(long)]
        json: bool,
    },
    /// Scan, then list all problems
    Check {
        #[command(flatten)]
        target: Target,
        /// Print the result as JSON
        #[arg(long)]
        json: bool,
        /// Use the result of the last scan
        #[arg(long, conflicts_with = "allow_empty")]
        no_scan: bool,
    },
    /// List known music folders
    Libraries,
    /// Forget a music folder (removes it from the database, not from the disk)
    Forget { dir: PathBuf },
}

#[derive(Args)]
struct Target {
    /// Music folders; they are remembered. Without any: all known ones
    dirs: Vec<PathBuf>,
    /// Accept that a folder that used to hold music is empty now
    #[arg(long)]
    allow_empty: bool,
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(code) => code,
        // `groovelint check | head` is not an error
        Err(e) if is_broken_pipe(&e) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("groovelint: {}", clean(&format!("{e:#}")));
            ExitCode::from(2)
        }
    }
}

fn is_broken_pipe(e: &anyhow::Error) -> bool {
    let kind = e.chain().find_map(|c| {
        c.downcast_ref::<io::Error>()
            .map(io::Error::kind)
            .or_else(|| c.downcast_ref::<serde_json::Error>()?.io_error_kind())
    });
    kind == Some(io::ErrorKind::BrokenPipe)
}

fn run(cli: Cli) -> Result<ExitCode> {
    let mut db = open(cli.db)?;
    let mut out = BufWriter::new(io::stdout().lock());
    let code = match cli.command {
        Command::Scan { target, json } => {
            let mut scans = Vec::new();
            for lib in select(&db, &target.dirs)? {
                scans.push(scan_library(&mut db, &lib, target.allow_empty)?);
            }
            if json {
                serde_json::to_writer_pretty(&mut out, &scans)?;
                writeln!(out)?;
            } else {
                for s in &scans {
                    print_scan(&mut out, s)?;
                }
            }
            ExitCode::SUCCESS
        }
        Command::Check {
            target,
            json,
            no_scan,
        } => {
            let libraries = select(&db, &target.dirs)?;
            if !no_scan {
                for lib in &libraries {
                    let s = scan_library(&mut db, lib, target.allow_empty)?;
                    for e in &s.summary.errors {
                        eprintln!("groovelint: {}", clean(e));
                    }
                }
            }
            let report = report(&db, &libraries)?;
            if json {
                serde_json::to_writer_pretty(&mut out, &report)?;
                writeln!(out)?;
            } else {
                print_report(&mut out, &report)?;
            }
            ExitCode::from(u8::from(report.summary.findings > 0))
        }
        Command::Libraries => {
            for lib in db.libraries()? {
                let n = db.file_count(lib.id)?;
                writeln!(out, "{}  ({n} files)", clean(&lib.path.to_string_lossy()))?;
            }
            ExitCode::SUCCESS
        }
        Command::Forget { dir } => {
            // the folder may be gone already
            let path = dir.canonicalize().or_else(|_| std::path::absolute(&dir))?;
            if !db.remove_library(&path)? {
                bail!("{} is not a known music folder", path.display());
            }
            ExitCode::SUCCESS
        }
    };
    out.flush()?;
    Ok(code)
}

fn open(file: Option<PathBuf>) -> Result<Db> {
    let file = match file {
        Some(f) => f,
        None => {
            let base = std::env::var_os("XDG_DATA_HOME")
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".local/share")))
                .context("HOME is not set, please pass --db")?;
            base.join("groovelint/groovelint.db")
        }
    };
    if let Some(dir) = file.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    }
    Db::open(&file).with_context(|| format!("opening {}", file.display()))
}

fn select(db: &Db, dirs: &[PathBuf]) -> Result<Vec<Library>> {
    if dirs.is_empty() {
        let all = db.libraries()?;
        if all.is_empty() {
            bail!("no music folder known yet, try: groovelint check /path/to/music");
        }
        return Ok(all);
    }
    let mut out: Vec<Library> = Vec::new();
    for dir in dirs {
        let path = dir
            .canonicalize()
            .with_context(|| format!("music folder {}", dir.display()))?;
        if !path.is_dir() {
            bail!("{} is not a folder", path.display());
        }
        let lib = db.add_library(&path)?;
        if !out.contains(&lib) {
            out.push(lib);
        }
    }
    Ok(out)
}

#[derive(Serialize)]
struct Scan {
    library: String,
    seconds: f64,
    #[serde(flatten)]
    summary: Summary,
}

fn scan_library(db: &mut Db, lib: &Library, allow_empty: bool) -> Result<Scan> {
    let start = Instant::now();
    let tty = io::stderr().is_terminal();
    let summary = scan(db, lib, allow_empty, |done, total| {
        if tty {
            eprint!("\r{done}/{total} files");
        }
    })?;
    if tty {
        eprint!("\r\x1b[K");
    }
    Ok(Scan {
        library: lib.path.to_string_lossy().into_owned(),
        seconds: start.elapsed().as_secs_f64(),
        summary,
    })
}

fn print_scan(out: &mut impl Write, s: &Scan) -> Result<()> {
    let r = &s.summary;
    writeln!(out, "{}", clean(&s.library))?;
    writeln!(
        out,
        "  {} files: {} read, {} unchanged, {} removed, {} unreadable ({:.1} s)",
        r.files, r.read, r.unchanged, r.removed, r.unreadable, s.seconds
    )?;
    for e in &r.errors {
        writeln!(out, "  not listed: {}", clean(e))?;
    }
    Ok(())
}

#[derive(Serialize)]
struct Report {
    summary: Totals,
    albums: Vec<AlbumReport>,
}

#[derive(Default, Serialize)]
struct Totals {
    files: usize,
    albums: usize,
    albums_with_findings: usize,
    findings: usize,
    by_rule: BTreeMap<&'static str, usize>,
}

/// Only albums with findings are listed.
#[derive(Serialize)]
struct AlbumReport {
    library: String,
    folder: String,
    artist: Option<String>,
    title: Option<String>,
    kind: Kind,
    files: usize,
    findings: Vec<Finding>,
}

fn report(db: &Db, libraries: &[Library]) -> Result<Report> {
    let mut summary = Totals::default();
    let mut albums = Vec::new();
    for lib in libraries {
        let files = db.files(lib.id)?;
        let covers = Covers::new(&db.covers(lib.id)?);
        summary.files += files.len();
        for album in group(&files) {
            summary.albums += 1;
            let findings = check(&album, &covers);
            if findings.is_empty() {
                continue;
            }
            summary.albums_with_findings += 1;
            summary.findings += findings.len();
            for f in &findings {
                *summary.by_rule.entry(f.rule).or_default() += 1;
            }
            albums.push(AlbumReport {
                library: lib.path.to_string_lossy().into_owned(),
                folder: album.folder.to_string_lossy().into_owned(),
                artist: album.artist,
                title: album.title,
                kind: album.kind,
                files: album.files.len(),
                findings,
            });
        }
    }
    Ok(Report { summary, albums })
}

fn print_report(out: &mut impl Write, r: &Report) -> Result<()> {
    for a in &r.albums {
        let path = Path::new(&a.library).join(&a.folder);
        let note = if a.kind == Kind::Loose {
            "  (loose tracks)"
        } else {
            ""
        };
        writeln!(out, "{}{note}", clean(&path.to_string_lossy()))?;
        for f in &a.findings {
            writeln!(out, "  {:<17} {}", f.rule, clean(&f.message))?;
            // names only where they help to find something in the folder
            if f.files.len() < a.files && f.files.len() <= 5 {
                for file in &f.files {
                    let short = Path::new(file).strip_prefix(&a.folder);
                    let short = short.unwrap_or(Path::new(file)).to_string_lossy();
                    writeln!(out, "  {:<17}   {}", "", clean(&short))?;
                }
            }
        }
        writeln!(out)?;
    }
    let s = &r.summary;
    writeln!(
        out,
        "{} files, {} albums: {} problems in {} albums",
        s.files, s.albums, s.findings, s.albums_with_findings
    )?;
    for (rule, n) in &s.by_rule {
        writeln!(out, "  {rule:<17} {n}")?;
    }
    Ok(())
}

/// Tags and file names are foreign data: without this they could send escape
/// sequences to the terminal.
fn clean(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { '\u{fffd}' } else { c })
        .collect()
}
