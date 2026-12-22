//! Library model, scanner and checks. Never writes to the music folders.

pub mod album;
pub mod check;
pub mod config;
pub mod db;
pub mod scan;
pub mod text;
mod track;
mod walk;

pub use track::{cover_size, embedded_cover, read_track, Track};
pub use walk::{is_audio, is_cover, walk, Entry, Walk, WalkError, AUDIO_EXTENSIONS};
