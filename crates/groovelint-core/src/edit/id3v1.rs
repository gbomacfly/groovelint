//! ID3v1: 128 bytes at the end of an MP3 file, at most 30 characters per field. Old
//! players and some programs still read it.

use super::{read, read_id3v1, Field, Fields};
use crate::journal::Values;
use crate::t;
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const LENGTH: usize = 128;

/// The fields it knows.
pub const FIELDS: [Field; 7] = [
    Field::Artist,
    Field::Title,
    Field::Album,
    Field::TrackNumber,
    Field::Genre,
    Field::Date,
    Field::Comment,
];

/// How ID3v1 and ID3v2 are brought together.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sync {
    /// ID3v1 only follows where it has said the same as ID3v2.
    #[default]
    Off,
    /// ID3v1 becomes a copy of ID3v2.
    ToV1,
    /// ID3v2 gets what only ID3v1 knows.
    ToV2,
    /// First `ToV2`, then `ToV1`. Where both differ, ID3v2 is right.
    Both,
    /// ID3v2 gets what only ID3v1 knows, then ID3v1 goes.
    Remove,
}

impl Sync {
    pub const ALL: [Self; 5] = [Self::Off, Self::ToV1, Self::ToV2, Self::Both, Self::Remove];

    pub fn describe(self) -> &'static str {
        match self {
            Self::Off => t!("Leave ID3v1 alone"),
            Self::ToV1 => t!("ID3v2 → ID3v1: make ID3v1 a copy"),
            Self::ToV2 => t!("ID3v1 → ID3v2: fill in what is missing"),
            Self::Both => t!("Both directions: fill gaps in ID3v2, then copy it to ID3v1"),
            Self::Remove => t!("Fill gaps in ID3v2, then remove ID3v1"),
        }
    }
}

/// Characters that Latin-1 does not have, but that have an obvious stand-in.
pub(super) fn latin(text: &str) -> Vec<u8> {
    let mut out = Vec::new();
    for c in text.chars() {
        match c {
            '‐' | '‑' | '–' | '—' => out.push(b'-'),
            '‘' | '’' | '‚' => out.push(b'\''),
            '“' | '”' | '„' => out.push(b'"'),
            '…' => out.extend(b"..."),
            c => out.push(u8::try_from(c).unwrap_or(b'?')),
        }
    }
    out
}

/// What the bytes say.
pub fn parse(tag: &[u8]) -> Fields {
    let text = |range: std::ops::Range<usize>| -> Vec<String> {
        let bytes = tag.get(range).unwrap_or_default();
        let end = bytes.iter().position(|b| *b == 0).unwrap_or(bytes.len());
        let text: String = bytes[..end].iter().map(|b| char::from(*b)).collect();
        let text = text.trim();
        if text.is_empty() {
            Vec::new()
        } else {
            vec![text.to_owned()]
        }
    };
    let (zero, track, genre) = match tag {
        [.., zero, track, genre] => (*zero, *track, *genre),
        _ => return Fields::new(),
    };
    // v1.1 keeps the track number in the last two bytes of the comment
    let numbered = zero == 0 && track != 0;
    let genre = lofty::id3::v1::GENRES.get(usize::from(genre));
    [
        (Field::Title, text(3..33)),
        (Field::Artist, text(33..63)),
        (Field::Album, text(63..93)),
        (Field::Date, {
            // "0000" and the like stand for "unknown"
            let mut year = text(93..97);
            year.retain(|y| {
                y.bytes().all(|b| b.is_ascii_digit()) && !y.trim_matches('0').is_empty()
            });
            year
        }),
        (Field::Comment, text(97..if numbered { 125 } else { 127 })),
        (
            Field::TrackNumber,
            numbered.then(|| track.to_string()).into_iter().collect(),
        ),
        (
            Field::Genre,
            genre.map(|g| (*g).to_owned()).into_iter().collect(),
        ),
    ]
    .into()
}

/// `None` if there is nothing to say.
pub fn build(values: &Fields) -> Option<Vec<u8>> {
    if FIELDS
        .iter()
        .all(|f| values.get(f).is_none_or(Vec::is_empty))
    {
        return None;
    }
    let mut tag = b"TAG".to_vec();
    tag.resize(LENGTH, 0);
    for field in FIELDS {
        let value = values.get(&field).map_or(&[][..], Vec::as_slice);
        if let Some(range) = super::tail::id3v1_range(field) {
            tag[range].copy_from_slice(&super::tail::id3v1_value(field, value));
        }
    }
    Some(tag)
}

fn hex(tag: &[u8]) -> String {
    tag.iter().map(|b| format!("{b:02x}")).collect()
}

/// The bytes as they are kept in the journal.
pub fn from_hex(text: &str) -> Option<Vec<u8>> {
    let byte = |i: usize| u8::from_str_radix(text.get(i..i + 2)?, 16).ok();
    let tag: Vec<u8> = (0..text.len())
        .step_by(2)
        .map(byte)
        .collect::<Option<_>>()?;
    (tag.len() == LENGTH && tag.starts_with(b"TAG")).then_some(tag)
}

/// Both tags in one value, so that one change covers them and undoing is exact.
pub fn values(tags: Fields, id3v1: Option<&[u8]>) -> Values {
    Values::Id3 {
        tags,
        id3v1: id3v1.map(hex),
    }
}

/// Before and after for one file; `None` if nothing changes. `before` has the present
/// values of ID3v2, `after` the wanted ones, both at least for all `FIELDS`.
pub fn plan(
    path: &Path,
    before: &Fields,
    mut after: Fields,
    sync: Sync,
) -> Result<Option<(Values, Values)>, String> {
    let old = read_id3v1(path)?;
    if matches!(sync, Sync::ToV2 | Sync::Both | Sync::Remove) {
        for (field, value) in old.as_deref().map(parse).unwrap_or_default() {
            // what is emptied on purpose must not come back
            let empty = |f: &Fields| f.get(&field).is_none_or(Vec::is_empty);
            if empty(before) && empty(&after) {
                after.insert(field, value);
            }
        }
    }
    let new = match sync {
        Sync::Off | Sync::ToV2 => old.clone(),
        Sync::ToV1 | Sync::Both => build(&after),
        Sync::Remove => None,
    };
    after.retain(|f, v| before.get(f).map_or(!v.is_empty(), |b| b != v));
    if after.is_empty() && old == new {
        return Ok(None);
    }
    let was = |f: &Field| before.get(f).cloned().unwrap_or_default();
    let before: Fields = after.keys().map(|f| (*f, was(f))).collect();
    Ok(Some((
        values(before, old.as_deref()),
        values(after, new.as_deref()),
    )))
}

/// Extends a change of tags as wished in the settings.
pub fn extend(path: &Path, tags: &Fields, sync: Sync) -> Result<Option<(Values, Values)>, String> {
    let all = FIELDS.into_iter().chain(tags.keys().copied());
    let before = read(path, all)?;
    let mut after = before.clone();
    after.extend(tags.clone());
    plan(path, &before, after, sync)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn there_and_back() {
        let one = |t: &str| vec![t.to_owned()];
        let values: Fields = [
            (Field::Artist, one("Künstler – „Ä“")),
            (Field::Title, one(&"x".repeat(40))),
            (Field::TrackNumber, one("7")),
            (Field::Genre, one("Techno")),
            (Field::Date, one("2021-05-17")),
        ]
        .into();
        let tag = build(&values).unwrap();
        assert_eq!(tag.len(), LENGTH);
        let back = parse(&tag);
        assert_eq!(back[&Field::Artist], ["Künstler - \"Ä\""]);
        assert_eq!(back[&Field::Title][0].len(), 30);
        assert_eq!(back[&Field::TrackNumber], ["7"]);
        assert_eq!(back[&Field::Genre], ["Techno"]);
        assert_eq!(back[&Field::Date], ["2021"]);
        assert!(back[&Field::Album].is_empty() && back[&Field::Comment].is_empty());
        assert_eq!(from_hex(&hex(&tag)), Some(tag));
        assert_eq!(from_hex("5441"), None);
        assert_eq!(build(&Fields::new()), None);
    }

    #[test]
    fn no_year() {
        for year in ["0000", "0\0\0\0", "abcd"] {
            let mut tag = build(&[(Field::Title, vec!["x".to_owned()])].into()).unwrap();
            tag[93..97].copy_from_slice(year.as_bytes());
            assert!(parse(&tag)[&Field::Date].is_empty(), "{year:?}");
        }
    }
}
