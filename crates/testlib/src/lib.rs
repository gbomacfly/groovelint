//! Synthetic music libraries with known defects.
//!
//! Everything derives from the seed, so the same options always give the same
//! files, tags and defects (not the same bytes: lofty varies the frame order). `manifest.json` next to the music lists every injected defect: it is
//! the ground truth the rules are tested against.

pub mod generate;
pub mod probe;
pub mod rng;
