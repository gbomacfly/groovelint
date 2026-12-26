//! All problems of all libraries, for the command line and the web UI.

use anyhow::Result;
use groovelint_core::album::Album;
use groovelint_core::album::{group, Kind};
use groovelint_core::check::{check, Covers, Finding};
use groovelint_core::config::{Config, Feature};
use groovelint_core::db::{Db, File, Library};
use groovelint_core::sort;
use groovelint_core::text;
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

#[derive(Serialize)]
pub struct Report {
    pub summary: Totals,
    /// Tracks per genre; the empty name counts tracks without one.
    pub genres: BTreeMap<String, usize>,
    pub albums: Vec<AlbumReport>,
}

#[derive(Default, Serialize)]
pub struct Totals {
    pub files: usize,
    pub albums: usize,
    pub albums_with_findings: usize,
    pub findings: usize,
    pub by_rule: BTreeMap<&'static str, usize>,
}

/// Only albums with findings are listed.
#[derive(Serialize)]
pub struct AlbumReport {
    #[serde(skip)]
    pub library_id: i64,
    pub library: String,
    pub folder: String,
    pub artist: Option<String>,
    pub title: Option<String>,
    pub kind: Kind,
    pub files: usize,
    pub findings: Vec<Finding>,
}

/// Files that belong elsewhere, if somebody wants to know.
pub struct Misplaced(HashMap<PathBuf, PathBuf>);

impl Misplaced {
    pub fn new(library: &Path, files: &[File], config: &Config) -> Self {
        let wanted = config.sort.check
            && config.has(Feature::Sort)
            && !config.disabled.iter().any(|r| r == "path-wrong");
        Self(match wanted {
            true => {
                let mut all = sort::misplaced(files, &config.sort);
                all.retain(|p, _| !config.is_fixed(library, p));
                all
            }
            false => HashMap::new(),
        })
    }

    pub fn finding(&self, album: &Album<'_>, config: &Config) -> Option<Finding> {
        if self.0.is_empty() || !config.wants("path-wrong", album) {
            return None;
        }
        let new = |p: &PathBuf| Some((p.to_string_lossy().into_owned(), self.0.get(p)?));
        let wrong: Vec<_> = album.files.iter().filter_map(|f| new(&f.path)).collect();
        let (_, example) = wrong.first()?;
        Some(Finding {
            rule: "path-wrong",
            message: match wrong.len() {
                1 => text!("Belongs in {}", example.display().to_string()),
                n => text!(
                    "{} files belong elsewhere, such as {}",
                    n,
                    example.display().to_string()
                ),
            },
            files: wrong.into_iter().map(|(f, _)| f).collect(),
        })
    }
}

/// What Tdarr or the check of quality has found.
fn damage(damaged: &HashSet<PathBuf>, album: &Album<'_>, config: &Config) -> Option<Finding> {
    if damaged.is_empty() || !config.wants("damaged", album) {
        return None;
    }
    let files = album.files.iter().filter(|f| damaged.contains(&f.path));
    let files: Vec<String> = files
        .map(|f| f.path.to_string_lossy().into_owned())
        .collect();
    (!files.is_empty()).then(|| Finding {
        rule: "damaged",
        message: text!(
            "{} file is damaged or cut off|{} files are damaged or cut off",
            files.len()
        ),
        files,
    })
}

pub fn report(db: &Db, libraries: &[Library], config: &Config) -> Result<Report> {
    let mut summary = Totals::default();
    let mut albums = Vec::new();
    let mut genres = BTreeMap::new();
    for lib in libraries {
        let files = db.files(lib.id)?;
        let covers = Covers::new(&db.covers(lib.id)?);
        summary.files += files.len();
        groovelint_core::genre::count(&files, &mut genres);
        let misplaced = Misplaced::new(&lib.path, &files, config);
        let mut damaged = match config.tdarr.on() && !config.tdarr.check.is_empty() {
            true => db.damaged(lib.id)?,
            false => HashSet::new(),
        };
        if config.has(Feature::Quality) {
            damaged.extend(db.broken(lib.id)?);
        }
        for album in group(&files) {
            summary.albums += 1;
            let mut findings = check(&album, &covers, config);
            findings.extend(misplaced.finding(&album, config));
            findings.extend(damage(&damaged, &album, config));
            if findings.is_empty() {
                continue;
            }
            summary.albums_with_findings += 1;
            summary.findings += findings.len();
            for f in &findings {
                *summary.by_rule.entry(f.rule).or_default() += 1;
            }
            albums.push(AlbumReport {
                library_id: lib.id,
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
    Ok(Report {
        summary,
        genres,
        albums,
    })
}
