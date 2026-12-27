//! Library model, scanner, checks and changes. Only `edit` writes to music files.

pub mod about;
pub mod album;
pub mod analysis;
pub mod apply;
pub mod check;
pub mod colors;
pub mod config;
pub mod connect;
pub mod conversion;
pub mod cover;
pub mod cue;
pub mod db;
pub mod duplicates;
pub mod edit;
pub mod export;
pub mod filename;
pub mod fixes;
pub mod genre;
pub mod i18n;
pub mod inbox;
pub mod journal;
mod lenient;
pub mod listen;
pub mod matching;
pub mod nfo;
pub mod notify;
pub mod overview;
pub mod playlist;
pub mod prowlarr;
pub mod quality;
pub mod scan;
pub mod search;
pub mod sort;
pub mod sound;
pub mod stats;
pub mod steps;
pub mod tdarr;
pub mod text;
pub mod tidy;
mod track;
pub mod traktor;
pub mod trash;
mod walk;

pub use track::{cover_size, embedded_cover, read_track, Track};
pub use walk::{
    is_audio, is_cover, is_related, walk, Entry, Stamp, Walk, WalkError, AUDIO_EXTENSIONS,
};
