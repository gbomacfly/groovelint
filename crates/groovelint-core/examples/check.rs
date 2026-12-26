//! What the check of quality measures, to compare it with what is known about files.
use groovelint_core::quality::check;
use rayon::prelude::*;
fn main() {
    let files: Vec<String> = std::env::args().skip(1).collect();
    let all: Vec<String> = files
        .par_iter()
        .map(|f| format!("{f}\t{:?}", check(f.as_ref(), (0, 0), false).0))
        .collect();
    println!("{}", all.join("\n"));
}
