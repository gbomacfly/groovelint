//! Library model, scanner and checks. Never writes to the music folders.

pub mod album;
pub mod check;
pub mod db;
pub mod scan;
mod track;
mod walk;

pub use track::{read_track, Track};
pub use walk::{is_audio, is_cover, walk, Entry, Walk, WalkError, AUDIO_EXTENSIONS};
