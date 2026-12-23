//! All problems of all libraries, for the command line and the web UI.

use anyhow::Result;
use groovelint_core::album::{group, Kind};
use groovelint_core::check::{check, Covers, Finding};
use groovelint_core::config::Config;
use groovelint_core::db::{Db, Library};
use serde::Serialize;
use std::collections::BTreeMap;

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

pub fn report(db: &Db, libraries: &[Library], config: &Config) -> Result<Report> {
    let mut summary = Totals::default();
    let mut albums = Vec::new();
    let mut genres = BTreeMap::new();
    for lib in libraries {
        let files = db.files(lib.id)?;
        let covers = Covers::new(&db.covers(lib.id)?);
        summary.files += files.len();
        groovelint_core::genre::count(&files, &mut genres);
        for album in group(&files) {
            summary.albums += 1;
            let findings = check(&album, &covers, config);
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
