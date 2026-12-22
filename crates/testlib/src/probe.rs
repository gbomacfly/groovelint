use groovelint_core::{read_track, walk};
use rayon::prelude::*;
use serde::Serialize;
use std::path::Path;
use std::time::Instant;

/// Raw speed of listing files and reading tags, without database or rules.
/// This is the upper limit for the scanner.
#[derive(Debug, Serialize)]
pub struct Report {
    pub files: usize,
    pub unreadable: usize,
    pub walk_errors: usize,
    pub threads: usize,
    pub walk_ms: u128,
    pub read_ms: u128,
    pub files_per_second: u64,
}

pub fn probe(root: &Path) -> Report {
    let start = Instant::now();
    let found = walk(root);
    let walk_ms = start.elapsed().as_millis();
    let read = Instant::now();
    let unreadable = found
        .audio
        .par_iter()
        .filter(|f| read_track(&root.join(&f.path)).is_err())
        .count();
    Report {
        files: found.audio.len(),
        unreadable,
        walk_errors: found.errors.len(),
        threads: rayon::current_num_threads(),
        walk_ms,
        read_ms: read.elapsed().as_millis(),
        files_per_second: (found.audio.len() as f64 / start.elapsed().as_secs_f64()) as u64,
    }
}
