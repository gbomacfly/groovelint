mod backup;
mod keys;
mod login;
mod look;
mod mcp;
mod oidc;
mod online;
mod report;
mod server;
mod ui;

use anyhow::{bail, Context, Result};
use clap::{Args, Parser, Subcommand};
use groovelint_core::album::Kind;
use groovelint_core::config::Config;
use groovelint_core::db::{Db, Library};
use groovelint_core::export::{self, Profile, PRESETS};
use groovelint_core::scan::{scan, Summary};
use groovelint_core::text::visible;
use report::{report, Report};
use serde::Serialize;
use std::io::{self, BufWriter, IsTerminal, Write};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};

// The allocator of musl makes parallel scans several times slower.
#[cfg(target_env = "musl")]
#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

/// Checks, tags, sorts and looks after your music library. Changes files only in the web
/// UI, and only if you have allowed it there.
///
/// Exit codes: 0 = fine, 1 = `check` found problems, 2 = error.
#[derive(Parser)]
#[command(version, arg_required_else_help = true)]
struct Cli {
    /// Database file [default: ~/.local/share/groovelint/groovelint.db]
    #[arg(long, global = true, env = "GROOVELINT_DB", value_name = "FILE")]
    db: Option<PathBuf>,
    /// Configuration file [default: groovelint.toml next to the database]
    #[arg(long, global = true, env = "GROOVELINT_CONFIG", value_name = "FILE")]
    config: Option<PathBuf>,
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
    /// Web UI; scans at the start and then regularly
    Serve {
        /// Music folders; they are remembered. Without any: all known ones
        dirs: Vec<PathBuf>,
        #[arg(long, env = "GROOVELINT_LISTEN", default_value = "127.0.0.1:3230")]
        listen: SocketAddr,
        /// Hours between two scans, 0 = only on request
        #[arg(
            long,
            env = "GROOVELINT_SCAN_HOURS",
            default_value_t = 6,
            value_name = "HOURS"
        )]
        scan_hours: u32,
        /// How long a new file must be unchanged before it is sorted
        #[arg(
            long,
            env = "GROOVELINT_SETTLE_SECONDS",
            default_value_t = 60,
            value_name = "SECONDS"
        )]
        settle_seconds: u32,
        /// Look at the inboxes this often, for network drives that do not report changes; 0: never
        #[arg(
            long,
            env = "GROOVELINT_INBOX_SECONDS",
            default_value_t = 300,
            value_name = "SECONDS"
        )]
        inbox_seconds: u32,
        /// Names such as music.example.org under which it may be opened without a password;
        /// addresses, names without a dot and names such as nas.local always work
        #[arg(
            long = "host",
            env = "GROOVELINT_HOSTS",
            value_delimiter = ',',
            value_name = "NAME"
        )]
        hosts: Vec<String>,
        /// Path under which a reverse proxy offers it, such as /groovelint
        #[arg(
            long,
            env = "GROOVELINT_BASE_PATH",
            default_value = "",
            value_name = "PATH"
        )]
        base_path: String,
        /// Options of the app in Home Assistant; then its login is enough
        #[arg(
            long,
            env = "GROOVELINT_HOME_ASSISTANT",
            value_name = "FILE",
            hide = true
        )]
        home_assistant: Option<PathBuf>,
    },
    /// Check whether the web UI answers (for the container health check)
    #[command(hide = true)]
    Health {
        #[arg(long, env = "GROOVELINT_LISTEN", default_value = "127.0.0.1:3230")]
        listen: SocketAddr,
    },
    /// Make a backup now, for example from a cron job
    Backup {
        /// Only into this folder, instead of all configured targets
        folder: Option<PathBuf>,
    },
    /// Put a backup in place of the database; the server must not run
    Restore {
        /// File, or "target:folder/file" for rclone
        file: String,
    },
    /// Copy music to another drive, as set up in the web UI under "Export"
    Export {
        /// Name of the export. Without it: list them
        name: Option<String>,
        /// Another target folder than the saved one
        #[arg(long, value_name = "DIR")]
        to: Option<PathBuf>,
        /// Everything for DJ software, a stick or a car radio, without a saved export
        #[arg(long, value_parser = ["dj", "usb", "car"], requires = "to", conflicts_with = "name")]
        preset: Option<String>,
        /// Only show what there is to do
        #[arg(long)]
        dry_run: bool,
    },
    /// Connect an assistant on this computer, such as Claude Desktop, with a groovelint elsewhere
    Mcp {
        /// Address of the web UI
        #[arg(long, env = "GROOVELINT_URL", default_value = "http://127.0.0.1:3230")]
        url: String,
        /// File with a key from Settings → MCP, instead of GROOVELINT_KEY
        #[arg(long, value_name = "FILE")]
        key_file: Option<PathBuf>,
    },
    /// Check the configuration file for mistakes
    Config,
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
            eprintln!("groovelint: {}", visible(&format!("{e:#}")));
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
    if let Command::Health { listen } = cli.command {
        return server::health(listen);
    }
    if let Command::Mcp { url, key_file } = &cli.command {
        // not as an option: others on the computer can see those
        let key = std::env::var("GROOVELINT_KEY").ok();
        mcp::run(url, key, key_file.as_deref())?;
        return Ok(ExitCode::SUCCESS);
    }
    let db_file = db_file(cli.db)?;
    let config_file = cli
        .config
        .unwrap_or_else(|| db_file.with_file_name("groovelint.toml"));
    let paths = backup::Paths {
        db: db_file.clone(),
        config: config_file.clone(),
    };
    if let Command::Config = cli.command {
        // before the database: this must also work beside a running server
        Config::load(&config_file).map_err(anyhow::Error::msg)?;
        let file = visible(&config_file.to_string_lossy());
        match config_file.exists() {
            true => println!("{file} is fine"),
            false => println!("{file} does not exist, the defaults are used"),
        }
        return Ok(ExitCode::SUCCESS);
    }
    if let Command::Restore { file } = &cli.command {
        for line in backup::restore(&paths, file)? {
            println!("{}", visible(&line));
        }
        return Ok(ExitCode::SUCCESS);
    }
    let mut db = open(&db_file)?;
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
                        eprintln!("groovelint: {}", visible(e));
                    }
                }
            }
            let config = Config::load(&config_file).map_err(anyhow::Error::msg)?;
            let report = report(&db, &libraries, &config)?;
            if json {
                serde_json::to_writer_pretty(&mut out, &report)?;
                writeln!(out)?;
            } else {
                print_report(&mut out, &report)?;
            }
            ExitCode::from(u8::from(report.summary.findings > 0))
        }
        Command::Serve {
            dirs,
            listen,
            scan_hours,
            settle_seconds,
            inbox_seconds,
            hosts,
            base_path,
            home_assistant,
        } => {
            let base = server::place::base(&base_path).with_context(|| {
                format!("GROOVELINT_BASE_PATH is {base_path:?}, but has to be like /groovelint")
            })?;
            let dirs = match &home_assistant {
                Some(options) => server::home_assistant::folders(options)?,
                None => dirs,
            };
            if home_assistant.is_some() {
                make_room(&db, &dirs)?;
            }
            let libraries = select(&db, &dirs)?;
            drop(out);
            // for making the database smaller; the container has no /tmp
            if std::env::var_os("SQLITE_TMPDIR").is_none() {
                let folder = std::path::absolute(&db_file).ok();
                if let Some(f) = folder.as_deref().and_then(Path::parent) {
                    std::env::set_var("SQLITE_TMPDIR", f);
                }
            }
            server::serve(server::Options {
                db,
                db_file,
                config_file,
                libraries,
                listen,
                scan_hours,
                settle: Duration::from_secs(settle_seconds.into()),
                inbox_poll: Duration::from_secs(inbox_seconds.into()),
                hosts: hosts.iter().map(|h| h.trim().to_owned()).collect(),
                base,
                home_assistant: home_assistant.is_some(),
            })?;
            return Ok(ExitCode::SUCCESS);
        }
        Command::Backup { folder } => {
            let config = Config::load(&config_file).map_err(anyhow::Error::msg)?;
            let state = backup::run(&db, &paths, &config.backup, folder.as_deref());
            server::backups::report(&state);
            ExitCode::from(if state.failed() { 2 } else { 0 })
        }
        Command::Export {
            name,
            to,
            preset,
            dry_run,
        } => {
            let mut config = Config::load(&config_file).map_err(anyhow::Error::msg)?;
            let mut profile = match (&name, &preset) {
                (Some(name), _) => {
                    let found = config.export.iter().position(|p| p.name == *name);
                    let found = found.with_context(|| format!("there is no export {name:?}"))?;
                    config.export.swap_remove(found)
                }
                (None, Some(id)) => {
                    let title = PRESETS.iter().find(|(i, ..)| i == id);
                    let title = title.map_or(id.as_str(), |t| t.1);
                    Profile {
                        name: title.to_owned(),
                        ..Profile::preset(id).unwrap_or_default()
                    }
                }
                (None, None) => {
                    for p in &config.export {
                        writeln!(out, "{} -> {}", visible(&p.name), visible(&p.folder))?;
                    }
                    out.flush()?;
                    return Ok(ExitCode::SUCCESS);
                }
            };
            if let Some(to) = to {
                let to = std::path::absolute(&to)?;
                profile.folder = to.to_string_lossy().into_owned();
            }
            drop(out);
            return export(&mut db, &db_file, &config, &profile, dry_run);
        }
        Command::Health { .. }
        | Command::Restore { .. }
        | Command::Mcp { .. }
        | Command::Config => {
            unreachable!("handled above")
        }
        Command::Libraries => {
            for lib in db.libraries()? {
                let n = db.file_count(lib.id)?;
                writeln!(out, "{}  ({n} files)", visible(&lib.path.to_string_lossy()))?;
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

/// Reads what is new, then copies it.
fn export(
    db: &mut Db,
    db_file: &Path,
    config: &Config,
    profile: &Profile,
    dry_run: bool,
) -> Result<ExitCode> {
    let libraries = select(db, &[])?;
    let mut lists = Vec::new();
    for lib in &libraries {
        let s = scan_library(db, lib, false)?;
        lists.extend(s.summary.playlists.into_iter().map(|p| (lib.id, p)));
    }
    let smart = server::export::smart_of(config);
    let plan = |db: &Db| export::plan(db, &libraries, profile, &lists, &smart);
    if dry_run {
        let plan = plan(db).map_err(anyhow::Error::msg)?;
        let tags = plan.copies.iter().filter(|c| c.is_update()).count();
        for c in &plan.copies {
            let what = if c.is_update() { "tags" } else { "copy" };
            println!("{what}  {}", visible(&c.to.to_string_lossy()));
        }
        for p in &plan.remove {
            println!("remove  {}", visible(&p.to_string_lossy()));
        }
        for (p, why) in &plan.notes {
            println!("note  {}: {}", visible(&p.to_string_lossy()), visible(why));
        }
        println!(
            "{} to copy ({}), {tags} with new tags, {} up to date, {} to remove, {} left there",
            plan.copies.len() - tags,
            ui::bytes(plan.bytes()),
            plan.same,
            plan.remove.len(),
            plan.left.len()
        );
        if plan.is_too_much() {
            println!("There is not enough space on the target.");
        }
        return Ok(ExitCode::SUCCESS);
    }
    let tty = io::stderr().is_terminal();
    let progress = |done: usize, total: usize| {
        if tty {
            eprint!("\r{}/{total} files", done + 1);
        }
        true
    };
    let result = server::export::perform(db_file, profile, &libraries, plan, progress);
    if tty {
        eprint!("\r\x1b[K");
    }
    let done = result.map_err(anyhow::Error::msg)?;
    for n in &done.notes {
        println!("{}", visible(n));
    }
    println!("{}", server::export::summary(&done));
    Ok(ExitCode::from(if done.failed > 0 { 2 } else { 0 }))
}

fn db_file(file: Option<PathBuf>) -> Result<PathBuf> {
    if let Some(f) = file {
        return Ok(f);
    }
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".local/share")))
        .context("HOME is not set, please pass --db")?;
    Ok(base.join("groovelint/groovelint.db"))
}

fn open(file: &Path) -> Result<Db> {
    if let Some(dir) = file.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    }
    Db::open(file).with_context(|| {
        format!(
            "opening {} (is the folder writable for this user?)",
            file.display()
        )
    })
}

/// Nobody can run `groovelint forget` in an app of Home Assistant, so its options decide:
/// a folder that is not in them any more gives way to one above or below it. The files
/// stay, and so does what can be undone.
fn make_room(db: &Db, dirs: &[PathBuf]) -> Result<()> {
    // a folder that is missing is reported by `select`, and nothing is forgotten for it
    let Ok(wanted) = dirs
        .iter()
        .map(|d| d.canonicalize())
        .collect::<std::io::Result<Vec<_>>>()
    else {
        return Ok(());
    };
    for old in db.libraries()? {
        let overlaps = |w: &PathBuf| w.starts_with(&old.path) || old.path.starts_with(w);
        if !wanted.contains(&old.path) && wanted.iter().any(overlaps) {
            db.remove_library(&old.path)?;
            let old = old.path.display();
            eprintln!("groovelint: {old} is not in the options any more and is forgotten");
        }
    }
    Ok(())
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
    writeln!(out, "{}", visible(&s.library))?;
    writeln!(
        out,
        "  {} files: {} read, {} unchanged, {} removed, {} unreadable ({:.1} s)",
        r.files, r.read, r.unchanged, r.removed, r.unreadable, s.seconds
    )?;
    for e in &r.errors {
        writeln!(out, "  not listed: {}", visible(e))?;
    }
    Ok(())
}

fn print_report(out: &mut impl Write, r: &Report) -> Result<()> {
    for a in &r.albums {
        let path = Path::new(&a.library).join(&a.folder);
        let note = if a.kind == Kind::Loose {
            "  (loose tracks)"
        } else {
            ""
        };
        writeln!(out, "{}{note}", visible(&path.to_string_lossy()))?;
        for f in &a.findings {
            writeln!(out, "  {:<17} {}", f.rule, visible(&f.message.to_string()))?;
            // names only where they help to find something in the folder
            if f.files.len() < a.files && f.files.len() <= 5 {
                for file in &f.files {
                    let short = Path::new(file).strip_prefix(&a.folder);
                    let short = short.unwrap_or(Path::new(file)).to_string_lossy();
                    writeln!(out, "  {:<17}   {}", "", visible(&short))?;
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
