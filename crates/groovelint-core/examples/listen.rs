//! Tempo and key of files, to compare them with what is known about them.
use groovelint_core::listen::{listen, Notation};
use rayon::prelude::*;
fn main() {
    let files: Vec<String> = std::env::args().skip(1).collect();
    let all: Vec<String> = files
        .par_iter()
        .map(|f| match listen(f.as_ref()) {
            Ok(h) => format!(
                "{f}\t{:.3}\t{:.2}\t{}\t{}\t{:.2}",
                h.bpm.unwrap_or(0.0),
                h.bpm_sure,
                h.steady,
                h.key
                    .map(|k| k.write(Notation::Musical))
                    .unwrap_or_default(),
                h.key_sure
            ),
            Err(e) => format!("{f}\terror {e}"),
        })
        .collect();
    println!("{}", all.join("\n"));
}
