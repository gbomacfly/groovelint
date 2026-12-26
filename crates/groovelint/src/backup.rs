//! Backups: a copy of the database and the configuration in one archive, in a folder
//! and, with the help of rclone, anywhere else.

use anyhow::{bail, ensure, Context, Result};
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use flate2::Compression;
use groovelint_core::config::{Backup, Config, Every};
use groovelint_core::db::Db;
use groovelint_core::t;
use jiff::civil::Weekday;
use jiff::tz::TimeZone;
use jiff::{Timestamp, ToSpan, ZonedDateTime};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const PREFIX: &str = "groovelint-";
const SUFFIX: &str = ".tar.gz";
const FORMAT: &str = "%Y%m%dT%H%M%SZ";
const DATABASE: &str = "groovelint.db";
const CONFIG: &str = "groovelint.toml";
/// The folder the container offers.
const FOLDER: &str = "GROOVELINT_BACKUP";
/// After a failure, try again after this time.
const RETRY: i64 = 3600;

/// Beginning of the names of working folders.
const WORKSPACE: &str = ".backup-";

/// Working folders of backups that were cut off, for example by stopping the container.
/// Each holds a copy of the whole database.
pub fn clean_workspaces(paths: &Paths) {
    let dir = paths.db.parent().filter(|d| !d.as_os_str().is_empty());
    let entries = fs::read_dir(dir.unwrap_or(Path::new(".")));
    for e in entries.into_iter().flatten().flatten() {
        let ours = e.file_name().to_string_lossy().starts_with(WORKSPACE);
        // another process may be making one right now
        let old = e.metadata().and_then(|m| m.modified()).ok();
        let old = old.and_then(|t| t.elapsed().ok());
        if ours && old.is_some_and(|t| t.as_secs() > 3600) {
            if let Err(e) = fs::remove_dir_all(e.path()) {
                eprintln!("groovelint: removing an unfinished backup: {e}");
            }
        }
    }
}

/// Where the files of this installation are.
#[derive(Clone)]
pub struct Paths {
    pub db: PathBuf,
    pub config: PathBuf,
}

impl Paths {
    fn beside(&self, name: &str) -> PathBuf {
        self.db.with_file_name(name)
    }

    fn state(&self) -> PathBuf {
        self.beside("backup.json")
    }

    pub fn rclone_config(&self) -> PathBuf {
        match std::env::var_os("RCLONE_CONFIG") {
            Some(f) => PathBuf::from(f),
            None => self.beside("rclone.conf"),
        }
    }

    /// Where the database is, there is room for a second one, and it is on the disk.
    fn workspace(&self) -> Result<tempfile::TempDir> {
        let dir = self.db.parent().filter(|d| !d.as_os_str().is_empty());
        let mut builder = tempfile::Builder::new();
        builder
            .prefix(WORKSPACE)
            .permissions(fs::Permissions::from_mode(0o700));
        builder
            .tempdir_in(dir.unwrap_or(Path::new(".")))
            .context(t!("creating a working folder beside the database"))
    }
}

/// The last result, kept for the web UI and the schedule.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    /// Seconds since 1970.
    pub tried: Option<i64>,
    pub size: u64,
    pub targets: Vec<Target>,
    /// If not even the archive could be made.
    pub error: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Target {
    pub name: String,
    /// Time of the last good backup.
    pub good: Option<i64>,
    pub error: Option<String>,
}

impl State {
    pub fn load(paths: &Paths) -> Self {
        let text = fs::read_to_string(paths.state()).ok();
        text.and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    pub fn failed(&self) -> bool {
        self.error.is_some() || self.targets.iter().any(|t| t.error.is_some())
    }

    /// Whether something is wrong with the present targets. What was removed after a
    /// failure must not be reported for ever.
    pub fn failed_for(&self, backup: &Backup) -> bool {
        let folder = folder(backup).map(|f| f.to_string_lossy().into_owned());
        let names: Vec<&String> = folder.iter().chain(&backup.remotes).collect();
        let bad = |t: &Target| t.error.is_some() && names.contains(&&t.name);
        !names.is_empty() && (self.error.is_some() || self.targets.iter().any(bad))
    }
}

/// The folder for backups; from the environment only if it is really there.
pub fn folder(backup: &Backup) -> Option<PathBuf> {
    match &backup.folder {
        Some(f) => Some(PathBuf::from(f)),
        None => std::env::var_os(FOLDER)
            .map(PathBuf::from)
            .filter(|f| f.is_dir()),
    }
}

pub fn wanted(backup: &Backup) -> bool {
    backup.every != Every::Never && (folder(backup).is_some() || !backup.remotes.is_empty())
}

/// The last moment a backup was due.
fn last_due(backup: &Backup, now: &ZonedDateTime) -> Option<ZonedDateTime> {
    let (hour, minute) = backup.at()?;
    let mut day = now.date();
    for _ in 0..15 {
        let at = day
            .at(hour, minute, 0, 0)
            .to_zoned_datetime(now.time_zone().clone())
            .ok()?;
        let right = backup.every == Every::Day || day.weekday() == Weekday::Sunday;
        if right && at <= *now {
            return Some(at);
        }
        day = day.yesterday().ok()?;
    }
    None
}

pub fn is_due(backup: &Backup, state: &State, now: &ZonedDateTime) -> bool {
    if !wanted(backup) {
        return false;
    }
    let Some(tried) = state.tried else {
        return true; // the first one at once
    };
    let now_seconds = now.timestamp().as_second();
    if state.failed_for(backup) && now_seconds - tried >= RETRY {
        return true;
    }
    last_due(backup, now).is_some_and(|d| d.timestamp().as_second() > tried)
}

/// Makes the archive and brings it to all targets.
pub fn run(db: &Db, paths: &Paths, backup: &Backup, only: Option<&Path>) -> State {
    let now = Timestamp::now();
    let old = State::load(paths);
    let folder = only.map(Path::to_path_buf).or_else(|| folder(backup));
    let remotes: &[String] = if only.is_some() { &[] } else { &backup.remotes };
    let mut state = State {
        tried: Some(now.as_second()),
        ..State::default()
    };
    let made = || -> Result<_> {
        ensure!(
            folder.is_some() || !remotes.is_empty(),
            "{}",
            t!("there is no target for backups yet")
        );
        let work = paths.workspace()?;
        let file = archive(db, paths, work.path(), now)?;
        Ok((work, file))
    };
    match made() {
        Err(e) => {
            state.error = Some(format!("{e:#}"));
            state.targets = old.targets;
        }
        Ok((_work, file)) => {
            state.size = file.metadata().map_or(0, |m| m.len());
            let mut done = |name: String, result: Result<()>| {
                let before = old.targets.iter().find(|t| t.name == name);
                let error = result.err().map(|e| format!("{e:#}"));
                state.targets.push(Target {
                    good: match error {
                        None => Some(now.as_second()),
                        Some(_) => before.and_then(|t| t.good),
                    },
                    name,
                    error,
                });
            };
            if let Some(f) = &folder {
                let result = to_folder(&file, f).and_then(|()| clean_folder(f, backup));
                done(f.to_string_lossy().into_owned(), result);
            }
            for r in remotes {
                done(r.clone(), to_remote(paths, &file, r, backup));
            }
        }
    }
    if only.is_none() {
        if let Err(e) = write_private(
            &paths.state(),
            &serde_json::to_vec(&state).unwrap_or_default(),
        ) {
            eprintln!("groovelint: remembering the backup: {e}");
        }
    }
    state
}

/// A new file only this user may read, replaced in one step.
pub fn write_private(file: &Path, data: &[u8]) -> io::Result<()> {
    let mut temp = file.as_os_str().to_owned();
    temp.push(".new");
    let temp = PathBuf::from(temp);
    // the mode only counts for new files
    match fs::remove_file(&temp) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    let mut f = File::options()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&temp)?;
    f.write_all(data)?;
    f.sync_all()?;
    fs::rename(&temp, file)
}

fn archive(db: &Db, paths: &Paths, work: &Path, now: Timestamp) -> Result<PathBuf> {
    let copy = work.join(DATABASE);
    db.snapshot(&copy).context(t!("copying the database"))?;
    let mut parts = vec![(DATABASE, copy)];
    if paths.config.exists() {
        // the web UI may replace the original at any moment
        let copy = work.join(CONFIG);
        fs::copy(&paths.config, &copy).context(t!("copying the configuration"))?;
        parts.push((CONFIG, copy));
    }
    let name = format!("{PREFIX}{}{SUFFIX}", now.strftime(FORMAT));
    let file = work.join(name);
    let out = File::options()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&file)?;
    // pictures do not get smaller anyway, so a high level only takes time
    let mut tar = tar::Builder::new(GzEncoder::new(out, Compression::new(3)));
    let mut sums = Vec::new();
    for (name, path) in &parts {
        let mut head = tar::Header::new_gnu();
        head.set_size(path.metadata()?.len());
        head.set_mode(0o600);
        head.set_mtime(now.as_second().max(0) as u64);
        tar.append_data(&mut head, name, File::open(path)?)
            .context(t!("writing the archive"))?;
        sums.push(((*name).to_owned(), checksum(File::open(path)?)?));
    }
    let out = tar.into_inner()?.finish()?;
    out.sync_all().context(t!("writing the archive"))?;
    // an archive that was never read is only a hope
    let mut found = Vec::new();
    for entry in tar::Archive::new(GzDecoder::new(File::open(&file)?)).entries()? {
        let entry = entry.context(t!("checking the archive"))?;
        found.push((
            entry.path()?.to_string_lossy().into_owned(),
            checksum(entry)?,
        ));
    }
    ensure!(
        found == sums,
        "{}",
        t!("the archive does not contain what was written")
    );
    for (_, path) in parts {
        fs::remove_file(path)?;
    }
    Ok(file)
}

fn checksum(mut from: impl Read) -> Result<Vec<u8>> {
    let mut hash = Sha256::new();
    let mut buffer = vec![0; 1 << 16];
    loop {
        match from.read(&mut buffer)? {
            0 => return Ok(hash.finalize().to_vec()),
            n => hash.update(&buffer[..n]),
        }
    }
}

fn to_folder(file: &Path, folder: &Path) -> Result<()> {
    ensure!(
        folder.is_dir(),
        "{}",
        t!("the folder does not exist, is it mounted?")
    );
    let name = file.file_name().context(t!("no name"))?.to_string_lossy();
    let part = folder.join(format!(".{name}.part"));
    let copy = || -> Result<()> {
        let mut out = File::create(&part).context(t!("the folder is not writable"))?;
        io::copy(&mut File::open(file)?, &mut out).context("copying")?;
        out.sync_all().context("copying")?;
        ensure!(
            checksum(File::open(&part)?)? == checksum(File::open(file)?)?,
            "{}",
            t!("the copy in the folder is different")
        );
        Ok(fs::rename(&part, folder.join(&*name))?)
    };
    copy().inspect_err(|_| drop(fs::remove_file(&part)))
}

/// All backups in the folder, newest first: name, seconds since 1970, size.
pub fn list(folder: &Path) -> Vec<(String, i64, u64)> {
    let mut out: Vec<_> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            let time = time_of(&name)?;
            Some((name, time.as_second(), e.metadata().ok()?.len()))
        })
        .collect();
    out.sort_by_key(|b| std::cmp::Reverse(b.1));
    out
}

fn clean_folder(folder: &Path, backup: &Backup) -> Result<()> {
    let names: Vec<String> = list(folder).into_iter().map(|b| b.0).collect();
    for name in expired(&names, backup, &TimeZone::system()) {
        fs::remove_file(folder.join(&name)).with_context(|| t!("removing the old {}", name))?;
    }
    Ok(())
}

/// Only names this program has given; everything else is none of its business.
pub fn time_of(name: &str) -> Option<Timestamp> {
    let time = name.strip_prefix(PREFIX)?.strip_suffix(SUFFIX)?;
    let parsed = jiff::civil::DateTime::strptime(FORMAT, time).ok()?;
    let stamp = parsed.to_zoned_datetime(TimeZone::UTC).ok()?.timestamp();
    (stamp.strftime(FORMAT).to_string() == time).then_some(stamp)
}

/// Which backups can go: all but the newest one and the last ones of the wanted
/// days, weeks and months.
fn expired(names: &[String], backup: &Backup, zone: &TimeZone) -> Vec<String> {
    let mut all: Vec<(Timestamp, &String)> = names
        .iter()
        .filter_map(|n| Some((time_of(n)?, n)))
        .collect();
    all.sort_by_key(|(t, _)| std::cmp::Reverse(*t));
    let mut keep: BTreeSet<&String> = all.first().map(|(_, n)| *n).into_iter().collect();
    type Period = fn(&ZonedDateTime) -> (i16, i8, i8);
    let periods: [(u32, Period); 3] = [
        (backup.keep_days, |z| (z.year(), z.month(), z.day())),
        (backup.keep_weeks, |z| {
            let w = z.date().iso_week_date();
            (w.year(), w.week(), 0)
        }),
        (backup.keep_months, |z| (z.year(), z.month(), 0)),
    ];
    for (count, period) in periods {
        let mut seen = BTreeSet::new();
        for (time, name) in &all {
            if seen.len() >= count as usize {
                break;
            }
            if seen.insert(period(&time.to_zoned_datetime(zone.clone()))) {
                keep.insert(name);
            }
        }
    }
    let gone = all.iter().filter(|(_, n)| !keep.contains(n));
    gone.map(|(_, n)| (*n).clone()).collect()
}

/// Whether rclone is there; the small image has none.
pub fn has_rclone() -> bool {
    let mut c = Command::new("rclone");
    c.arg("version")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    c.status().is_ok_and(|s| s.success())
}

fn rclone(paths: &Paths, args: &[&str], input: &[u8]) -> Result<String> {
    let mut child = Command::new("rclone")
        .arg("--config")
        .arg(paths.rclone_config())
        .args(["--contimeout", "20s", "--timeout", "2m", "--retries", "2"])
        .args([
            "--low-level-retries",
            "3",
            "--log-level",
            "ERROR",
            "--ask-password=false",
        ])
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| match e.kind() {
            io::ErrorKind::NotFound => {
                anyhow::anyhow!(
                    "{}",
                    t!("rclone is missing, use the image with \"-rclone\" at the end")
                )
            }
            _ => e.into(),
        })?;
    if let Some(mut stdin) = child.stdin.take() {
        // rclone may end before it has read everything
        let _ = stdin.write_all(input);
    }
    let out = child.wait_with_output()?;
    if !out.status.success() {
        let text = String::from_utf8_lossy(&out.stderr);
        let last = text.lines().rev().find(|l| !l.trim().is_empty());
        // without date and level
        let last = last.unwrap_or(t!("no reason given"));
        let last = last.split_once(": ").map_or(last, |(_, rest)| rest);
        bail!("{}", t!("rclone: {}", last));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn join(remote: &str, name: &str) -> String {
    match remote.ends_with([':', '/']) {
        true => format!("{remote}{name}"),
        false => format!("{remote}/{name}"),
    }
}

fn to_remote(paths: &Paths, file: &Path, remote: &str, backup: &Backup) -> Result<()> {
    let name = file.file_name().context(t!("no name"))?.to_string_lossy();
    let to = join(remote, &name);
    // checks size and, if the target knows it, the checksum
    rclone(paths, &["copyto", "--", &file.to_string_lossy(), &to], b"")?;
    let list = rclone(paths, &["lsf", "--files-only", "--", remote], b"")?;
    let names: Vec<String> = list.lines().map(str::to_owned).collect();
    ensure!(
        names.iter().any(|n| **n == *name),
        "{}",
        t!("the backup did not arrive")
    );
    for old in expired(&names, backup, &TimeZone::system()) {
        rclone(paths, &["deletefile", "--", &join(remote, &old)], b"")
            .with_context(|| t!("removing the old {}", old))?;
    }
    Ok(())
}

/// Writes a small file and removes it again.
pub fn try_remote(paths: &Paths, remote: &str) -> Result<()> {
    let file = join(remote, "groovelint-test.txt");
    rclone(paths, &["rcat", "--", &file], b"groovelint\n")?;
    let back = rclone(paths, &["cat", "--", &file], b"")?;
    let gone = rclone(paths, &["deletefile", "--", &file], b"");
    ensure!(
        back == "groovelint\n",
        "{}",
        t!("the test file came back different")
    );
    gone.map(drop)
}

/// Names of all targets rclone knows.
pub fn remotes(paths: &Paths) -> Result<Vec<String>> {
    let out = rclone(paths, &["listremotes"], b"")?;
    Ok(out
        .lines()
        .map(|l| l.trim_end_matches(':').to_owned())
        .collect())
}

/// How rclone wants passwords in its file.
pub fn obscure(paths: &Paths, password: &str) -> Result<String> {
    Ok(rclone(paths, &["obscure", "-"], password.as_bytes())?
        .trim()
        .to_owned())
}

/// Marks entries that groovelint has made.
const OURS: &str = "description = made by groovelint";

/// The text without the section `name`, and whether that one was ours.
fn without_section(text: &str, name: &str) -> (String, bool) {
    let head = format!("[{name}]");
    let (mut kept, mut ours, mut inside) = (String::new(), false, false);
    for line in text.lines() {
        if line.trim_start().starts_with('[') {
            inside = line.trim() == head;
        }
        if inside {
            ours |= line.trim() == OURS;
        } else {
            kept += line;
            kept.push('\n');
        }
    }
    (kept, ours)
}

/// Adds a target to the file of rclone. One that groovelint has made and that is not
/// `used` any more is replaced, for example after a typing error.
pub fn add_remote(paths: &Paths, name: &str, values: &[(&str, String)], used: bool) -> Result<()> {
    let file = paths.rclone_config();
    let mut text = match fs::read_to_string(&file) {
        Ok(t) => t,
        Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e).context(t!("reading the configuration of rclone")),
    };
    ensure!(
        !text.contains("RCLONE_ENCRYPT_V0"),
        "{}",
        t!("the configuration of rclone is encrypted, add the target with rclone")
    );
    if remotes(paths)?.iter().any(|r| r == name) {
        let (rest, ours) = without_section(&text, name);
        ensure!(
            ours && !used,
            "{}",
            t!("there is already a target with the name {}", name)
        );
        text = rest;
    }
    text = format!("{}\n[{name}]\n{OURS}\n", text.trim_end())
        .trim_start()
        .to_owned();
    for (key, value) in values.iter().filter(|(_, v)| !v.is_empty()) {
        ensure!(
            !value.contains(['\n', '\r']),
            "{}",
            t!("{} has to be one line", key)
        );
        text += &format!("{key} = {value}\n");
    }
    write_private(&file, text.as_bytes()).context(t!("writing the configuration of rclone"))
}

/// Held while the server runs, so that restoring cannot pull the database away.
pub fn lock(paths: &Paths) -> Result<Option<File>> {
    let file = File::create(paths.beside("groovelint.lock")).context(t!("creating the lock"))?;
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(fs::TryLockError::WouldBlock) => Ok(None),
        // some network drives cannot lock
        Err(fs::TryLockError::Error(_)) => Ok(Some(file)),
    }
}

/// Puts a backup in the place of the present files, which are kept.
pub fn restore(paths: &Paths, from: &str) -> Result<Vec<String>> {
    let Some(_lock) = lock(paths)? else {
        bail!("{}", t!("groovelint is still running, stop it first"));
    };
    let work = paths.workspace()?;
    let mut file = PathBuf::from(from);
    if !file.exists() && groovelint_core::config::remote_name(from).is_ok() {
        file = work.path().join("fetched");
        rclone(paths, &["copyto", "--", from, &file.to_string_lossy()], b"")?;
    }
    let source = File::open(&file).with_context(|| t!("opening {}", from))?;
    let mut found = Vec::new();
    for entry in tar::Archive::new(GzDecoder::new(source)).entries()? {
        let mut entry = entry.context(t!("this is no backup of groovelint"))?;
        let name = entry.path()?.to_string_lossy().into_owned();
        // only these two, whatever else is in there
        let Some(name) = [DATABASE, CONFIG].into_iter().find(|n| *n == name) else {
            continue;
        };
        let mut out = File::create(work.path().join(name))?;
        io::copy(&mut entry, &mut out).context(t!("unpacking the backup"))?;
        out.sync_all()?;
        found.push(name);
    }
    ensure!(
        found.contains(&DATABASE),
        "{}",
        t!("this is no backup of groovelint")
    );
    let db = work.path().join(DATABASE);
    // also refuses a database of a newer version, and brings an old one up to date
    Db::open(&db).context(t!("the database in the backup"))?;
    if found.contains(&CONFIG) {
        Config::load(&work.path().join(CONFIG)).map_err(anyhow::Error::msg)?;
    }
    let mark = format!("before-{}", Timestamp::now().strftime(FORMAT));
    let mut log = Vec::new();
    let mut aside = |path: &Path| -> Result<()> {
        if path.exists() {
            let mut to = path.as_os_str().to_owned();
            to.push(format!(".{mark}"));
            fs::rename(path, &to).with_context(|| t!("moving {} away", path.display()))?;
            log.push(t!("kept the old file as {}", PathBuf::from(to).display()));
        }
        Ok(())
    };
    for end in ["", "-wal", "-shm"] {
        let mut path = paths.db.as_os_str().to_owned();
        path.push(end);
        aside(Path::new(&path))?;
    }
    fs::rename(&db, &paths.db).context(t!("putting the database in place"))?;
    if found.contains(&CONFIG) {
        aside(&paths.config)?;
        fs::copy(work.path().join(CONFIG), &paths.config)
            .context(t!("writing the configuration"))?;
    }
    log.push(t!("restored {}", from));
    Ok(log)
}

/// Time until the next look at the schedule.
pub const PAUSE: std::time::Duration = std::time::Duration::from_secs(30);

pub fn now() -> ZonedDateTime {
    ZonedDateTime::now()
}

/// When the next one is planned.
pub fn next(backup: &Backup, now: &ZonedDateTime) -> Option<ZonedDateTime> {
    if !wanted(backup) {
        return None;
    }
    (1..=8).find_map(|days| {
        let later = now.checked_add(days.days()).ok()?;
        last_due(backup, &later).filter(|d| d > now)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zone() -> TimeZone {
        TimeZone::get("Europe/Berlin").unwrap()
    }

    fn at(text: &str) -> ZonedDateTime {
        text.parse::<jiff::civil::DateTime>()
            .unwrap()
            .to_zoned_datetime(zone())
            .unwrap()
    }

    fn name(z: &ZonedDateTime) -> String {
        format!("{PREFIX}{}{SUFFIX}", z.timestamp().strftime(FORMAT))
    }

    #[test]
    fn only_own_names_count() {
        let n = name(&at("2026-12-23T03:30:00"));
        assert_eq!(n, "groovelint-20261223T023000Z.tar.gz");
        assert_eq!(time_of(&n), Some(at("2026-12-23T03:30:00").timestamp()));
        for other in [
            "groovelint-x.tar.gz",
            "groovelint-20261340T000000Z.tar.gz",
            "photo.jpg",
            "groovelint-20261223T023000Z.tar.gz.part",
            "../groovelint-20261223T023000Z.tar.gz",
        ] {
            assert_eq!(time_of(other), None, "{other}");
        }
    }

    #[test]
    fn rotation_keeps_days_weeks_and_months() {
        let backup = Backup::default();
        let start = at("2025-06-01T03:30:00");
        let mut names: Vec<String> = Vec::new();
        for day in 0..400 {
            let now = start.checked_add(day.days()).unwrap();
            names.push(name(&now));
            names.push("somebody elses file.zip".to_owned());
            let gone = expired(&names, &backup, &zone());
            assert!(!gone.contains(&name(&now)));
            names.retain(|n| !gone.contains(n));
            names.retain(|n| time_of(n).is_some());
        }
        // 7 days, up to 4 weeks and 6 months, partly the same ones
        assert!((12..=16).contains(&names.len()), "{names:?}");
        let oldest = time_of(&names[0]).unwrap().to_zoned_datetime(zone());
        assert!(oldest >= at("2026-01-25T00:00:00"), "{oldest}");
        let none = Backup {
            keep_days: 0,
            keep_weeks: 0,
            keep_months: 0,
            ..backup
        };
        assert_eq!(expired(&names, &none, &zone()).len(), names.len() - 1);
    }

    #[test]
    fn sections_of_rclone() {
        let text = "[a]\ntype = x\n\n[b]\ndescription = made by groovelint\ntype = y\n[c]\nz = 1\n";
        let (rest, ours) = without_section(text, "b");
        assert!(ours && rest == "[a]\ntype = x\n\n[c]\nz = 1\n", "{rest}");
        assert!(!without_section(text, "a").1);
    }

    #[test]
    fn schedule() {
        let dir = tempfile::tempdir().unwrap();
        let folder = Some(dir.path().to_str().unwrap().to_owned());
        let daily = Backup {
            folder: folder.clone(),
            ..Backup::default()
        };
        let tried = |t: &str| State {
            tried: Some(at(t).timestamp().as_second()),
            ..State::default()
        };
        assert!(is_due(
            &daily,
            &State::default(),
            &at("2026-12-23T12:00:00")
        ));
        let state = tried("2026-12-23T03:30:05");
        assert!(!is_due(&daily, &state, &at("2026-12-24T03:29:00")));
        assert!(is_due(&daily, &state, &at("2026-12-24T03:30:00")));
        // missed while the container was off
        assert!(is_due(&daily, &state, &at("2026-12-29T14:00:00")));
        let failed = State {
            error: Some("x".to_owned()),
            ..state.clone()
        };
        assert!(!is_due(&daily, &failed, &at("2026-12-23T04:00:00")));
        assert!(is_due(&daily, &failed, &at("2026-12-23T04:31:00")));
        // 02:30 does not exist on this day
        let gap = Backup {
            time: "02:30".to_owned(),
            ..daily.clone()
        };
        assert!(is_due(
            &gap,
            &tried("2026-03-28T02:30:05"),
            &at("2026-03-29T04:00:00")
        ));
        let weekly = Backup {
            every: Every::Week,
            ..daily.clone()
        };
        assert!(!is_due(
            &weekly,
            &tried("2026-12-20T03:31:00"),
            &at("2026-12-26T23:00:00")
        ));
        assert!(is_due(
            &weekly,
            &tried("2026-12-20T03:31:00"),
            &at("2026-12-27T03:31:00")
        ));
        let next = next(&weekly, &at("2026-12-23T12:00:00")).unwrap();
        assert_eq!(next, at("2026-12-27T03:30:00"));
        assert!(!wanted(&Backup {
            every: Every::Never,
            ..daily
        }));
        assert!(!wanted(&Backup::default()));
    }

    #[test]
    fn removed_targets_are_no_failure() {
        let bad = Target {
            name: "nas:x".into(),
            error: Some("no".into()),
            ..Target::default()
        };
        let state = State {
            targets: vec![bad],
            ..State::default()
        };
        let with = |remotes: &[&str]| Backup {
            folder: Some("/backup".into()),
            remotes: remotes.iter().map(|r| (*r).to_owned()).collect(),
            ..Backup::default()
        };
        assert!(state.failed_for(&with(&["nas:x"])));
        assert!(!state.failed_for(&with(&["nas:y"])));
        assert!(!state.failed_for(&with(&[])));
    }

    #[test]
    fn leftovers_are_removed() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths {
            db: dir.path().join("g.db"),
            config: dir.path().join("g.toml"),
        };
        for (name, age) in [(".backup-old", 7200), (".backup-new", 0), ("other", 7200)] {
            fs::create_dir(dir.path().join(name)).unwrap();
            let time = std::time::SystemTime::now() - std::time::Duration::from_secs(age);
            let folder = File::open(dir.path().join(name)).unwrap();
            folder.set_modified(time).unwrap();
        }
        clean_workspaces(&paths);
        let there = |n: &str| dir.path().join(n).exists();
        assert!(!there(".backup-old") && there(".backup-new") && there("other"));
    }
}
