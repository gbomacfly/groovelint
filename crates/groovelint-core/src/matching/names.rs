//! Names in the script and language of the user: "Kino" instead of "Кино".

use super::{Release, Song};
use crate::t;
use serde::{Deserialize, Serialize};

/// Which names are written.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Names {
    #[default]
    AsReleased,
    /// Others only for those in another script.
    MyScript,
    /// In the own language wherever MusicBrainz knows one.
    MyLanguage,
}

impl Names {
    pub const ALL: [Self; 3] = [Self::AsReleased, Self::MyScript, Self::MyLanguage];

    pub fn id(self) -> &'static str {
        match self {
            Self::AsReleased => "as_released",
            Self::MyScript => "my_script",
            Self::MyLanguage => "my_language",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::AsReleased => t!("as on the release"),
            Self::MyScript => t!("in my script, if they are in another one"),
            Self::MyLanguage => t!("in my language, if there is such a name"),
        }
    }
}

/// An artist with other names.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Aliases {
    pub id: String,
    /// "Tchaikovsky, Pyotr Ilyich": always in Latin letters.
    pub sort: String,
    pub person: bool,
    pub names: Vec<Alias>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Alias {
    pub name: String,
    /// "en" or "en_US"; may be empty.
    pub locale: String,
    pub primary: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Script {
    Latin,
    Cyrillic,
    Greek,
    Japanese,
    Chinese,
    Korean,
    Hebrew,
    Arabic,
}

impl Script {
    pub fn of_language(language: &str) -> Self {
        match short(language) {
            "ru" | "uk" | "bg" | "be" | "mk" | "sr" | "kk" | "mn" => Self::Cyrillic,
            "el" => Self::Greek,
            "ja" => Self::Japanese,
            "zh" => Self::Chinese,
            "ko" => Self::Korean,
            "he" => Self::Hebrew,
            "ar" | "fa" | "ur" => Self::Arabic,
            _ => Self::Latin,
        }
    }

    fn has(self, c: char) -> bool {
        let c = c as u32;
        let han = (0x3400..=0x9FFF).contains(&c) || (0x20000..=0x3FFFF).contains(&c);
        match self {
            // with all accents, and the wide letters of Japanese fonts
            Self::Latin => {
                c < 0x0250 || (0x1E00..=0x1EFF).contains(&c) || (0xFF21..=0xFF5A).contains(&c)
            }
            Self::Cyrillic => (0x0400..=0x052F).contains(&c),
            Self::Greek => (0x0370..=0x03FF).contains(&c) || (0x1F00..=0x1FFF).contains(&c),
            Self::Japanese => han || (0x3005..=0x30FF).contains(&c),
            Self::Chinese => han,
            Self::Korean => (0xAC00..=0xD7AF).contains(&c) || (0x1100..=0x11FF).contains(&c) || han,
            Self::Hebrew => (0x0590..=0x05FF).contains(&c),
            Self::Arabic => (0x0600..=0x077F).contains(&c),
        }
    }

    /// Whether most letters belong to another script. "2001" belongs to none.
    pub fn is_foreign(self, text: &str) -> bool {
        let letters = text.chars().filter(|c| c.is_alphabetic());
        let (all, own) = letters.fold((0, 0), |(a, o), c| (a + 1, o + usize::from(self.has(c))));
        own * 2 < all
    }
}

/// "de-AT" and "de_AT" are "de".
fn short(language: &str) -> &str {
    language.split(['-', '_']).next().unwrap_or_default()
}

/// "Tchaikovsky, Pyotr Ilyich" the way one says it.
fn spoken(a: &Aliases) -> String {
    match a.sort.split_once(", ") {
        Some((last, first)) if a.person && !first.contains(',') => format!("{first} {last}"),
        // "Beatles, The"
        Some((name, "The")) => format!("The {name}"),
        _ => a.sort.clone(),
    }
}

fn choose(a: &Aliases, now: &str, wanted: Names, language: &str) -> Option<String> {
    let script = Script::of_language(language);
    let foreign = script.is_foreign(now);
    let in_language = |l: &str| {
        let mut all: Vec<&Alias> = a.names.iter().filter(|n| short(&n.locale) == l).collect();
        all.sort_by_key(|n| !n.primary);
        // several without a main one: nobody knows which
        let one = all.first().filter(|n| n.primary || all.len() == 1);
        one.map(|n| n.name.clone())
    };
    match wanted {
        Names::AsReleased => return None,
        Names::MyScript if !foreign => return None,
        _ => {}
    }
    let own = in_language(short(language));
    if own.is_some() || !foreign {
        return own;
    }
    let readable = |n: &String| !script.is_foreign(n);
    let main = || {
        let all = a.names.iter().filter(|n| n.primary).map(|n| n.name.clone());
        all.into_iter().find(readable)
    };
    in_language("en")
        .filter(readable)
        .or_else(main)
        .or_else(|| Some(spoken(a)).filter(readable).filter(|s| !s.is_empty()))
}

/// Exchanges the names in "A feat. B" and keeps what is between them.
fn rename(
    credit: &mut String,
    artists: &mut [(String, String)],
    other: &impl Fn(&str, &str) -> Option<String>,
) {
    let mut from = 0;
    for (name, id) in artists {
        let Some(at) = credit[from..].find(name.as_str()).map(|i| i + from) else {
            continue;
        };
        let new = other(id, name).unwrap_or_else(|| name.clone());
        credit.replace_range(at..at + name.len(), &new);
        from = at + new.len();
        *name = new;
    }
}

impl Release {
    /// Whether most of its titles are in another script.
    pub fn is_foreign(&self, script: Script) -> bool {
        let songs: Vec<bool> = self
            .songs()
            .map(|(_, _, s)| script.is_foreign(&s.title))
            .collect();
        let many = songs.iter().filter(|f| **f).count();
        script.is_foreign(&self.title) || many * 2 > songs.len()
    }

    /// Takes the titles of a transliterated or translated edition as second ones.
    pub fn add_titles(&mut self, other: &Release) -> bool {
        let sizes = |r: &Release| r.media.iter().map(|m| m.tracks.len()).collect::<Vec<_>>();
        if sizes(self) != sizes(other) {
            return false;
        }
        self.other_title.clone_from(&other.title);
        let theirs = other.media.iter().flat_map(|m| &m.tracks);
        let own = self.media.iter_mut().flat_map(|m| &mut m.tracks);
        for (own, theirs) in own.zip(theirs) {
            own.other_title.clone_from(&theirs.title);
        }
        true
    }

    /// With the names that the user wants.
    pub fn named(&self, wanted: Names, language: &str) -> Self {
        let mut out = self.clone();
        if wanted == Names::AsReleased {
            return out;
        }
        let script = Script::of_language(language);
        let artist = |id: &str, now: &str| {
            let a = self.aliases.iter().find(|a| a.id == id)?;
            choose(a, now, wanted, language)
        };
        let title = |now: &mut String, other: &str| {
            // a translation is no title in the own language, so only for other scripts
            if !other.is_empty() && script.is_foreign(now) && !script.is_foreign(other) {
                other.clone_into(now);
            }
        };
        rename(&mut out.artist, &mut out.artists, &artist);
        title(&mut out.title, &self.other_title);
        for s in out.media.iter_mut().flat_map(|m| &mut m.tracks) {
            let Song {
                title: t,
                other_title,
                artist: a,
                artists,
                ..
            } = s;
            title(t, other_title);
            rename(a, artists, &artist);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::super::Medium;
    use super::*;

    fn alias(name: &str, locale: &str, primary: bool) -> Alias {
        Alias {
            name: name.into(),
            locale: locale.into(),
            primary,
        }
    }

    fn release() -> Release {
        let by = |all: &[(&str, &str)]| -> Vec<(String, String)> {
            all.iter()
                .map(|(n, i)| ((*n).to_owned(), (*i).to_owned()))
                .collect()
        };
        Release {
            title: "Группа крови".into(),
            artist: "Кино".into(),
            artists: by(&[("Кино", "k")]),
            aliases: vec![
                Aliases {
                    id: "k".into(),
                    sort: "Kino".into(),
                    names: vec![alias("Kino", "en", true), alias("KINO!", "en", false)],
                    ..Aliases::default()
                },
                Aliases {
                    id: "t".into(),
                    sort: "Tchaikovsky, Pyotr Ilyich".into(),
                    person: true,
                    names: vec![alias("Pjotr Iljitsch Tschaikowski", "de", true)],
                },
                Aliases {
                    id: "w".into(),
                    sort: "Vienna Philharmonic".into(),
                    names: vec![alias("Wiener Philharmoniker", "de_AT", true)],
                    ..Aliases::default()
                },
            ],
            media: vec![Medium {
                format: String::new(),
                tracks: vec![
                    Song {
                        title: "Спокойная ночь".into(),
                        artist: "Кино & Чайковский".into(),
                        artists: by(&[("Кино", "k"), ("Чайковский", "t")]),
                        ..Song::default()
                    },
                    Song {
                        title: "Mother (Live)".into(),
                        artist: "Vienna Philharmonic".into(),
                        artists: by(&[("Vienna Philharmonic", "w")]),
                        ..Song::default()
                    },
                ],
            }],
            ..Release::default()
        }
    }

    #[test]
    fn in_my_script() {
        let mut r = release();
        assert!(r.is_foreign(Script::Latin) && !r.is_foreign(Script::Cyrillic));
        assert_eq!(r.named(Names::AsReleased, "de"), r);
        // without a transliterated edition, titles stay as they are
        let n = r.named(Names::MyScript, "de");
        assert_eq!((&*n.artist, &*n.title), ("Kino", "Группа крови"));
        let mut other = r.clone();
        other.title = "Gruppa krovi".into();
        other.media[0].tracks[0].title = "Spokoynaya noch'".into();
        other.media[0].tracks[1].title = "Something else".into();
        assert!(r.add_titles(&other));
        let n = r.named(Names::MyScript, "de");
        assert_eq!(n.title, "Gruppa krovi");
        let songs: Vec<_> = n.songs().map(|(_, _, s)| (&*s.title, &*s.artist)).collect();
        assert_eq!(
            songs,
            [
                ("Spokoynaya noch'", "Kino & Pjotr Iljitsch Tschaikowski"),
                ("Mother (Live)", "Vienna Philharmonic")
            ]
        );
        assert_eq!(
            n.media[0].tracks[0].artists[1].0,
            "Pjotr Iljitsch Tschaikowski"
        );
        // no name in the own language: English, then the one for sorting
        let n = r.named(Names::MyScript, "fr");
        assert_eq!(
            n.media[0].tracks[0].artist,
            "Kino & Pjotr Iljitsch Tschaikowski"
        );
        r.aliases[1].names.clear();
        let n = r.named(Names::MyScript, "fr");
        assert_eq!(
            n.media[0].tracks[0].artist,
            "Kino & Pyotr Ilyich Tchaikovsky"
        );
        // for a Russian, nothing is foreign but the rest
        assert_eq!(r.named(Names::MyScript, "ru").artist, "Кино");
        // another number of tracks is another edition
        other.media[0].tracks.pop();
        assert!(!r.add_titles(&other));
    }

    #[test]
    fn in_my_language() {
        let r = release();
        let n = r.named(Names::MyLanguage, "de");
        assert_eq!(n.media[0].tracks[1].artist, "Wiener Philharmoniker");
        let n = r.named(Names::MyLanguage, "en");
        assert_eq!(n.media[0].tracks[1].artist, "Vienna Philharmonic");
        assert_eq!(n.artist, "Kino");
    }

    #[test]
    fn scripts() {
        for own in [
            "Ärzte",
            "Łódź",
            "Sigur Rós",
            "2001",
            "",
            "!!!",
            "Ａｂｃ",
            "Tiếng Việt",
        ] {
            assert!(!Script::Latin.is_foreign(own), "{own}");
        }
        for foreign in ["Кино", "坂本龍一", "Μίκης", "방탄소년단", "きゃりー Pa"]
        {
            assert!(Script::Latin.is_foreign(foreign), "{foreign}");
        }
        assert!(!Script::Japanese.is_foreign("きゃりーぱみゅぱみゅ"));
        assert!(!Script::Korean.is_foreign("방탄소년단"));
    }
}
