use crate::rng::Rng;
use anyhow::{bail, Context, Result};
use lofty::config::WriteOptions;
use lofty::file::{AudioFile, TaggedFileExt};
use lofty::picture::{MimeType, Picture, PictureType};
use lofty::tag::{ItemKey, Tag};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

/// Three seconds of silence per format.
const FORMATS: &[(&str, &[u8])] = &[
    ("mp3", include_bytes!("../fixtures/silence.mp3")),
    ("flac", include_bytes!("../fixtures/silence.flac")),
    ("m4a", include_bytes!("../fixtures/silence.m4a")),
    ("opus", include_bytes!("../fixtures/silence.opus")),
];

const ADJECTIVES: &[&str] = &[
    "Blaue", "Letzte", "Silent", "Golden", "Kalte", "Electric", "Wilde", "Broken", "Müde", "Neon",
    "Große", "Distant",
];
const NOUNS: &[&str] = &[
    "Nächte", "Harbour", "Straßen", "Signals", "Wälder", "Machines", "Brücken", "Mirrors", "Züge",
    "Gardens", "Häfen", "Rivers",
];
const GENRES: &[&str] = &["Rock", "Electronic", "Hip Hop", "Jazz", "Pop", "Metal"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Defect {
    /// Neither a cover file nor embedded art.
    CoverMissing,
    /// Cover of 120x120 pixels, file and embedded.
    CoverTooSmall,
    AlbumArtistMissing,
    DateMissing,
    GenreMissing,
    /// "hip-hop " style spelling of a listed genre.
    GenreVariant,
    /// Title of the first track has leading and trailing spaces.
    TitleWhitespace,
    /// Title of the first track contains `&amp;`.
    TitleHtmlEntity,
    /// Track 2 does not exist, neither as file nor in the numbering.
    TrackGap,
    /// Track 2 carries the album title in upper case.
    AlbumTitleInconsistent,
    /// First file is cut off and filled with garbage.
    CorruptFile,
}

pub const ALL_DEFECTS: &[Defect] = &[
    Defect::CoverMissing,
    Defect::CoverTooSmall,
    Defect::AlbumArtistMissing,
    Defect::DateMissing,
    Defect::GenreMissing,
    Defect::GenreVariant,
    Defect::TitleWhitespace,
    Defect::TitleHtmlEntity,
    Defect::TrackGap,
    Defect::AlbumTitleInconsistent,
    Defect::CorruptFile,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Single,
    MultiDisc,
    Compilation,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Album {
    /// Album folder, relative to the library root.
    pub path: String,
    pub kind: Kind,
    pub format: String,
    pub tracks: usize,
    pub defect: Option<Defect>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    pub seed: u64,
    pub tracks: usize,
    pub albums: Vec<Album>,
}

#[derive(Debug, Clone)]
pub struct Options {
    /// Lower bound; the last album is always completed.
    pub tracks: usize,
    pub seed: u64,
    /// Share of albums with a defect, in percent.
    pub defect_percent: u8,
}

struct Plan {
    album: Album,
    artist: String,
    title: String,
    year: usize,
    genre: String,
    audio: &'static [u8],
    discs: usize,
    per_disc: usize,
    track_titles: Vec<String>,
}

pub fn generate(root: &Path, opts: &Options) -> Result<Manifest> {
    // never write into something that might be a real library
    if root.exists() && fs::read_dir(root)?.next().is_some() {
        bail!("{} is not empty, refusing to write there", root.display());
    }
    fs::create_dir_all(root)?;

    let plans = plan(opts);
    let large = cover(600)?;
    let small = cover(120)?;
    plans
        .par_iter()
        .try_for_each(|p| write_album(root, p, &large, &small))?;

    let albums: Vec<Album> = plans.into_iter().map(|p| p.album).collect();
    let manifest = Manifest {
        seed: opts.seed,
        tracks: albums.iter().map(|a| a.tracks).sum(),
        albums,
    };
    fs::write(
        root.join("manifest.json"),
        serde_json::to_vec_pretty(&manifest)?,
    )?;
    Ok(manifest)
}

fn plan(opts: &Options) -> Vec<Plan> {
    let mut rng = Rng::new(opts.seed);
    let mut plans = Vec::new();
    let mut total = 0;
    while total < opts.tracks {
        let n = plans.len();
        let kind = match rng.below(10) {
            0 => Kind::MultiDisc,
            1 => Kind::Compilation,
            _ => Kind::Single,
        };
        let artist = match kind {
            Kind::Compilation => "Various Artists".to_owned(),
            // about four albums per artist
            _ => format!("{} {}", rng.pick(ADJECTIVES), n / 4 + 1),
        };
        // the running number keeps folders unique
        let title = format!("{} {} {}", rng.pick(ADJECTIVES), rng.pick(NOUNS), n + 1);
        let year = 1965 + rng.below(60);
        let genre = (*rng.pick(GENRES)).to_owned();
        let &(format, audio) = rng.pick(FORMATS);
        let discs = if kind == Kind::MultiDisc { 2 } else { 1 };
        let per_disc = 8 + rng.below(7);
        let defect = rng
            .percent(opts.defect_percent)
            .then(|| *rng.pick(ALL_DEFECTS));
        let track_titles = (0..discs * per_disc)
            .map(|_| format!("{} {}", rng.pick(ADJECTIVES), rng.pick(NOUNS)))
            .collect();
        let tracks = discs * per_disc - usize::from(defect == Some(Defect::TrackGap));
        total += tracks;
        plans.push(Plan {
            album: Album {
                path: format!("{artist}/{title} ({year})"),
                kind,
                format: format.to_owned(),
                tracks,
                defect,
            },
            artist,
            title,
            year,
            genre,
            audio,
            discs,
            per_disc,
            track_titles,
        });
    }
    plans
}

fn write_album(root: &Path, p: &Plan, large: &[u8], small: &[u8]) -> Result<()> {
    let dir = root.join(&p.album.path);
    fs::create_dir_all(&dir)?;
    let art = match p.album.defect {
        Some(Defect::CoverMissing) => None,
        Some(Defect::CoverTooSmall) => Some(small),
        _ => Some(large),
    };
    if let Some(art) = art {
        fs::write(dir.join("cover.jpg"), art)?;
    }

    for (index, title) in p.track_titles.iter().enumerate() {
        let disc = index / p.per_disc + 1;
        let number = index % p.per_disc + 1;
        if p.album.defect == Some(Defect::TrackGap) && index == 1 {
            continue;
        }
        let folder = if p.discs > 1 {
            let d = dir.join(format!("CD {disc:02}"));
            fs::create_dir_all(&d)?;
            d
        } else {
            dir.clone()
        };
        let artist = match p.album.kind {
            Kind::Compilation => format!("Guest {}", index + 1),
            _ => p.artist.clone(),
        };
        // same layout as a common Lidarr naming scheme
        let file = folder.join(format!(
            "{artist} - {} - {number:02} - {title}.{}",
            p.title, p.album.format
        ));
        fs::write(&file, p.audio)?;
        write_tags(&file, p, index, disc, number, &artist, title, art)
            .with_context(|| format!("tagging {}", file.display()))?;
        if p.album.defect == Some(Defect::CorruptFile) && index == 0 {
            corrupt(&file)?;
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn write_tags(
    file: &PathBuf,
    p: &Plan,
    index: usize,
    disc: usize,
    number: usize,
    artist: &str,
    title: &str,
    art: Option<&[u8]>,
) -> Result<()> {
    let defect = p.album.defect;
    let first = index == 0;
    let mut tagged = lofty::read_from_path(file)?;
    let mut tag = Tag::new(tagged.primary_tag_type());

    let title = match defect {
        Some(Defect::TitleWhitespace) if first => format!("  {title} "),
        Some(Defect::TitleHtmlEntity) if first => format!("{title} &amp; More"),
        _ => title.to_owned(),
    };
    let album = match defect {
        Some(Defect::AlbumTitleInconsistent) if index == 1 => p.title.to_uppercase(),
        _ => p.title.clone(),
    };
    tag.insert_text(ItemKey::TrackTitle, title);
    tag.insert_text(ItemKey::TrackArtist, artist.to_owned());
    tag.insert_text(ItemKey::AlbumTitle, album);
    tag.insert_text(ItemKey::TrackNumber, number.to_string());
    tag.insert_text(ItemKey::TrackTotal, p.per_disc.to_string());
    tag.insert_text(ItemKey::DiscNumber, disc.to_string());
    tag.insert_text(ItemKey::DiscTotal, p.discs.to_string());
    if defect != Some(Defect::AlbumArtistMissing) {
        tag.insert_text(ItemKey::AlbumArtist, p.artist.clone());
    }
    if defect != Some(Defect::DateMissing) {
        tag.insert_text(ItemKey::RecordingDate, p.year.to_string());
    }
    match defect {
        Some(Defect::GenreMissing) => {}
        Some(Defect::GenreVariant) => {
            let odd = p.genre.to_lowercase().replace(' ', "-") + " ";
            tag.insert_text(ItemKey::Genre, odd);
        }
        _ => {
            tag.insert_text(ItemKey::Genre, p.genre.clone());
        }
    }
    if let Some(art) = art {
        tag.push_picture(
            Picture::unchecked(art.to_vec())
                .pic_type(PictureType::CoverFront)
                .mime_type(MimeType::Jpeg)
                .build(),
        );
    }
    tagged.insert_tag(tag);
    tagged.save_to_path(file, WriteOptions::default())?;
    Ok(())
}

/// Overwrites the whole head of the file, so no parser can find a valid start.
fn corrupt(file: &Path) -> Result<()> {
    fs::write(file, [0x5a; 512])?;
    Ok(())
}

/// A JPEG with some structure, so it does not compress to almost nothing.
fn cover(size: u32) -> Result<Vec<u8>> {
    let img = image::RgbImage::from_fn(size, size, |x, y| {
        let c = |v: u32| (v % 256) as u8;
        image::Rgb([c(x * 255 / size), c(y * 255 / size), c((x / 8) ^ (y / 8))])
    });
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Jpeg)?;
    Ok(out.into_inner())
}
