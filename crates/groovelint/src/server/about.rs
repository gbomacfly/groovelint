//! Everything that is known about an album: from the tags of its files, and what is missing
//! there from MusicBrainz.

use super::*;
use crate::online::{Album as Entry, Found, Known};
use groovelint_core::album::{disc_folder, key, order_of, Album, Kind};
use groovelint_core::db::File;
use groovelint_core::edit::{self, Field, Fields};
use groovelint_core::quality;

/// Files whose other tags are read. Labels and the like are the same in all of them.
const LOOK_INTO: usize = 25;

/// Names of the same value, as programs write them.
const TYPE: [&str; 2] = ["RELEASETYPE", "MusicBrainz Album Type"];
const COUNTRY: [&str; 2] = ["RELEASECOUNTRY", "MusicBrainz Album Release Country"];
const ORIGINAL: [&str; 2] = ["ORIGINALDATE", "ORIGINALYEAR"];

#[derive(Debug, Default)]
pub struct Disc {
    pub number: u32,
    pub tracks: usize,
    pub length: i64,
}

/// Lists have no value twice and are empty if nothing is known.
#[derive(Debug, Default)]
pub struct About {
    pub dates: Vec<String>,
    pub original: Vec<String>,
    pub kinds: Vec<String>,
    pub labels: Vec<String>,
    pub catalog: Vec<String>,
    pub barcode: Vec<String>,
    pub media: Vec<String>,
    /// Codes such as "GB".
    pub countries: Vec<String>,
    pub genres: Vec<String>,
    pub composers: Vec<String>,
    pub copyright: Vec<String>,
    /// In their order. The number is 0 if no file says it.
    pub discs: Vec<Disc>,
    /// How many there should be.
    pub all_discs: Option<u32>,
    pub all_tracks: Option<u32>,
    pub tracks: usize,
    pub length: i64,
    pub bpm: Option<(u32, u32)>,
    /// Types of the files and their number.
    pub types: Vec<(String, usize)>,
    pub bitrate: Option<u32>,
    pub sound: Option<edit::Sound>,
    pub bytes: u64,
    /// The first and the last time, in seconds since 1970.
    pub added: Option<(i64, i64)>,
    pub release: Option<String>,
}

fn add(to: &mut Vec<String>, value: &str) {
    let value = value.trim();
    if !value.is_empty() && !to.iter().any(|v| v.eq_ignore_ascii_case(value)) {
        to.push(value.to_owned());
    }
}

/// "3/12" has both numbers.
fn total(number: Option<&str>, total: Option<&str>) -> Option<u32> {
    let parse = |t: &str| t.trim().parse().ok().filter(|n| *n > 0);
    let own = total.and_then(parse);
    own.or_else(|| parse(number?.split_once('/')?.1))
}

fn wanted() -> Vec<Field> {
    let more = ["CATALOGNUMBER", "BARCODE", "MEDIA", "COPYRIGHT"];
    let names = more.iter().chain(&TYPE).chain(&COUNTRY).chain(&ORIGINAL);
    let mut out = vec![Field::Label, Field::Composer, Field::DiscTotal];
    out.extend(names.filter_map(|n| Field::other(n)));
    out
}

impl About {
    pub fn new(files: &[(&Path, &File)]) -> Self {
        let mut out = Self::default();
        let (mut discs, mut totals) = (BTreeMap::<u32, Disc>::new(), BTreeMap::new());
        let (mut size, mut time) = (0, 0);
        for (_, f) in files {
            let ending = f.path.extension().unwrap_or_default().to_string_lossy();
            let ending = ending.to_uppercase();
            match out.types.iter_mut().find(|t| t.0 == ending) {
                Some(t) => t.1 += 1,
                None => out.types.push((ending, 1)),
            }
            out.bytes += f.size.max(0) as u64;
            if f.added > 0 {
                let (a, b) = out.added.unwrap_or((f.added, f.added));
                out.added = Some((a.min(f.added), b.max(f.added)));
            }
            let Ok(t) = &f.track else { continue };
            let songs = f.sheet.as_ref().map_or(1, |s| s.tracks.max(1));
            out.tracks += songs;
            out.length += t.duration_ms;
            if quality::bitrate(f).is_some() {
                size += f.size;
                time += t.duration_ms;
            }
            // without a word about it, it counts as the first
            let folder = f.path.parent().and_then(Path::file_name);
            let folder = folder.and_then(|n| disc_folder(&n.to_string_lossy()));
            let number = match (&t.disc_number, folder) {
                (None, None) => 0,
                _ => order_of(f).0,
            };
            let disc = discs.entry(number).or_default();
            disc.number = number;
            disc.tracks += songs;
            disc.length += t.duration_ms;
            if let Some(n) = total(t.track_number.as_deref(), t.track_total.as_deref()) {
                totals.entry(number).or_insert_with(BTreeSet::new).insert(n);
            }
            let all = total(t.disc_number.as_deref(), None);
            out.all_discs = out.all_discs.max(all);
            add(&mut out.dates, t.date.as_deref().unwrap_or_default());
            let genres = t.genre.as_deref().unwrap_or_default();
            for g in genres.split(groovelint_core::genre::SEPARATOR) {
                add(&mut out.genres, g);
            }
            let bpm = t
                .bpm
                .as_deref()
                .and_then(|b| b.replace(',', ".").parse().ok());
            if let Some(b) = bpm.filter(|b: &f64| (1.0..1000.0).contains(b)) {
                let b = b.round() as u32;
                let (low, high) = out.bpm.unwrap_or((b, b));
                out.bpm = Some((low.min(b), high.max(b)));
            }
            out.release = out.release.take().or_else(|| t.mb_release_id.clone());
        }
        out.bitrate = (time > 0).then(|| (size * 8 / time) as u32);
        out.discs = discs.into_values().collect();
        // only if every disc says it, and all its tracks agree
        let sum = out.discs.iter().map(|d| match totals.get(&d.number)? {
            t if t.len() == 1 => t.first().copied(),
            _ => None,
        });
        out.all_tracks = sum.sum();
        out.dates.sort();
        out.look_into(files);
        out
    }

    fn look_into(&mut self, files: &[(&Path, &File)]) {
        let fields = wanted();
        let step = files.len().div_ceil(LOOK_INTO).max(1);
        for (root, f) in files.iter().step_by(step) {
            let path = root.join(&f.path);
            if self.sound.is_none() {
                self.sound = edit::sound(&path);
            }
            let read = edit::read(&path, fields.iter().copied());
            self.tags(&read.unwrap_or_default());
        }
    }

    fn tags(&mut self, tags: &Fields) {
        let of = |f: Option<Field>| f.and_then(|f| tags.get(&f)).into_iter().flatten();
        let named = |name: &str| of(Field::other(name));
        for v in of(Some(Field::Label)) {
            add(&mut self.labels, v);
        }
        for v in of(Some(Field::Composer)) {
            add(&mut self.composers, v);
        }
        for v in of(Some(Field::DiscTotal)) {
            self.all_discs = self.all_discs.max(v.trim().parse().ok().filter(|n| *n > 0));
        }
        let lists: [(&mut Vec<String>, &[&str]); 7] = [
            (&mut self.catalog, &["CATALOGNUMBER"]),
            (&mut self.barcode, &["BARCODE"]),
            (&mut self.media, &["MEDIA"]),
            (&mut self.copyright, &["COPYRIGHT"]),
            (&mut self.kinds, &TYPE),
            (&mut self.countries, &COUNTRY),
            (&mut self.original, &ORIGINAL),
        ];
        for (list, names) in lists {
            // the second name says the same in another way
            let found = names.iter().find(|n| named(n).next().is_some());
            for v in found.into_iter().flat_map(|n| named(n)) {
                add(list, v);
            }
        }
    }
}

/// "Heatseeker (Live)" and "Heatseeker" are the same song on one album.
fn short(title: &str) -> String {
    let end = title.find(['(', '[']).filter(|i| *i > 0);
    key(&title[..end.unwrap_or(title.len())])
}

/// For every track of the list, whether it is there. Titles are often spelled in another way,
/// so the same place with the same length counts as well.
pub fn present(entry: &Entry, files: &[&File]) -> Vec<bool> {
    // the songs in a cue sheet are not known here
    if files.iter().any(|f| f.sheet.is_some()) {
        return vec![true; entry.tracks.len()];
    }
    let own: Vec<_> = files
        .iter()
        .filter_map(|f| Some((order_of(f), f.track.as_ref().ok()?)))
        .collect();
    let titles: BTreeSet<String> = own
        .iter()
        .filter_map(|(_, t)| t.title.as_deref())
        .flat_map(|t| [key(t), short(t)])
        .collect();
    let there = |t: &crate::online::Track| {
        let (disc, number) = t.number.split_once('-').unwrap_or(("1", &t.number));
        let place = (disc.parse().unwrap_or(0), number.parse().unwrap_or(0));
        let near = |ms: i64| t.length_ms > 0 && (ms - t.length_ms as i64).abs() < 4000;
        titles.contains(&key(&t.title))
            || titles.contains(&short(&t.title))
            || own.iter().any(|(p, o)| *p == place && near(o.duration_ms))
    };
    entry.tracks.iter().map(there).collect()
}

/// How the internet knows an album.
pub struct Asked {
    pub entry: Option<Entry>,
    /// Several could be meant.
    pub choose: bool,
    pub error: Option<String>,
}

impl Asked {
    fn new(found: std::result::Result<Found<Entry>, String>) -> Self {
        let mut out = Self {
            entry: None,
            choose: false,
            error: None,
        };
        match found {
            Ok(Found::Hit(a)) => out.entry = Some(a),
            Ok(Found::Choose(_)) => out.choose = true,
            Ok(Found::Nothing) => {}
            Err(e) => out.error = Some(e),
        }
        out
    }
}

/// An album in a folder as MusicBrainz is asked for it; single tracks are none.
pub fn known(album: &Album<'_>) -> Option<Known> {
    if album.kind == Kind::Loose {
        return None;
    }
    let mut tracks = album.files.iter().filter_map(|f| f.track.as_ref().ok());
    Some(Known {
        title: album.title.clone()?,
        artist: album.artist.clone().unwrap_or_default(),
        release: tracks.find_map(|t| t.mb_release_id.clone()),
    })
}

/// What is known without asking anybody. `None`: it can be asked for.
pub fn at_hand(app: &App, config: &Config, known: &Known) -> Option<Asked> {
    if !config.online.enabled || !config.has(Feature::Library) {
        return Some(Asked::new(Ok(Found::Nothing)));
    }
    let found = app.online.fresh_album(&config.online, known);
    found.map(|f| Asked::new(Ok(f)))
}

/// Code of the country of an artist, if it was looked up already.
pub fn origin(app: &App, artist: &str) -> Option<String> {
    let known = app.online.countries().ok()?;
    known.get(artist).filter(|c| !c.is_empty()).cloned()
}

#[derive(Deserialize)]
pub struct Place {
    lib: i64,
    folder: String,
}

/// The same list again, now with what the internet knows.
pub(super) async fn online(State(app): State<Arc<App>>, Query(q): Query<Place>) -> Reply {
    let part = blocking(move || {
        let view = app.fresh_view()?;
        let c = &view.config;
        let lib = app.libraries.iter().find(|l| l.id == q.lib);
        let (Some(lib), true) = (lib, c.online.enabled) else {
            return Ok(maud::html! {});
        };
        let folder = Path::new(&q.folder);
        let files = lock(&app.db).files_below(lib.id, folder)?;
        let albums = group(&files);
        // only for what is in the library: this is no open door to other servers
        let album = albums.iter().find(|a| a.folder == folder);
        let Some((album, known)) = album.and_then(|a| Some((a, known(a)?))) else {
            return Ok(maud::html! {});
        };
        let asked = Asked::new(app.online.album(&c.online, &known));
        // where the artist comes from takes one more question
        if asked.error.is_none() && !known.artist.is_empty() {
            let countries = app.online.countries().unwrap_or_default();
            if !countries.contains_key(&known.artist) {
                let owned = album.files.iter().filter_map(|f| f.track.as_ref().ok());
                let owned: BTreeSet<_> = owned.filter_map(|t| t.title.clone()).collect();
                let owned: Vec<String> =
                    std::iter::once(known.title.clone()).chain(owned).collect();
                // the album is worth showing without it
                let _ = app.online.look_up_country(&c.online, &known.artist, &owned);
            }
        }
        Ok(ui::about::album(&app, c, lib, album, Some(&asked)))
    });
    Ok(html(part.await?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_missing() {
        let list = |all: &[(&str, &str, u64)]| Entry {
            tracks: all
                .iter()
                .map(|(number, title, length_ms)| crate::online::Track {
                    number: (*number).into(),
                    title: (*title).into(),
                    length_ms: *length_ms,
                })
                .collect(),
            ..Entry::default()
        };
        assert_eq!(short("Heatseeker (Live) [2003]"), "heatseeker");
        assert_eq!(short("(Intro)"), "intro");
        let entry = list(&[("1", "One", 0), ("2-1", "Two", 1000)]);
        assert_eq!(present(&entry, &[]), [false, false]);
    }

    #[test]
    fn totals() {
        assert_eq!(total(Some("3/12"), None), Some(12));
        assert_eq!(total(Some("3"), Some("10")), Some(10));
        assert_eq!(total(Some("3/x"), Some("0")), None);
        let mut all = Vec::new();
        for v in ["EMI", " emi ", "", "ATCO"] {
            add(&mut all, v);
        }
        assert_eq!(all, ["EMI", "ATCO"]);
    }
}
