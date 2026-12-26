//! The old tags at the end of an MP3 file: APEv2, followed by ID3v1. Some programs
//! still read them, so the same fields in there have to change as well.

use super::field::{Field, Fields};
use crate::t;

const FOOTER: usize = 32;
const ID3V1: usize = 128;

#[derive(Debug, Clone, PartialEq, Eq)]
struct Item {
    flags: [u8; 4],
    key: Vec<u8>,
    value: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Ape {
    header: bool,
    /// The footer as found; size and count are filled in when writing.
    footer: [u8; FOOTER],
    items: Vec<Item>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tail {
    ape: Option<Ape>,
    id3v1: Option<Vec<u8>>,
    /// Bytes both take at the end of the file.
    pub size: usize,
}

fn number(b: &[u8], at: usize) -> usize {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]) as usize
}

impl Tail {
    /// How many bytes of the end of a file `parse` needs, from its last bytes.
    pub fn needed(end: &[u8]) -> usize {
        let (id3v1, rest) = split_id3v1(end);
        let ape = rest
            .len()
            .checked_sub(FOOTER)
            .map(|i| &rest[i..])
            .filter(|f| f.starts_with(b"APETAGEX"))
            .map_or(0, |f| number(f, 12).saturating_add(FOOTER));
        id3v1.map_or(0, <[u8]>::len).saturating_add(ape)
    }

    pub fn parse(end: &[u8]) -> Result<Self, String> {
        let (id3v1, rest) = split_id3v1(end);
        let ape = parse_ape(rest).ok_or(t!("damaged APE tag"))?;
        let ape_size = ape.as_ref().map_or(0, |a| {
            number(&a.footer, 12) + if a.header { FOOTER } else { 0 }
        });
        Ok(Self {
            ape,
            id3v1: id3v1.map(<[u8]>::to_vec),
            size: ape_size + id3v1.map_or(0, <[u8]>::len),
        })
    }

    pub fn has_ape(&self) -> bool {
        self.ape.is_some()
    }

    /// Everything but the APE tag.
    pub fn without_ape(&self) -> Self {
        Self {
            ape: None,
            ..self.clone()
        }
    }

    pub fn has_id3v1(&self) -> bool {
        self.id3v1.is_some()
    }

    pub fn id3v1(&self) -> Option<&[u8]> {
        self.id3v1.as_deref()
    }

    pub fn set_id3v1(&mut self, tag: Option<&[u8]>) {
        self.id3v1 = tag.map(<[u8]>::to_vec);
    }

    /// The comment of the ID3v1 tag.
    pub fn comment(&self) -> Option<String> {
        let t = self.id3v1.as_ref()?;
        // v1.1 keeps the track number in the last two bytes
        let end = if t[125] == 0 { 125 } else { 127 };
        let text: String = t[97..end].iter().map(|b| char::from(*b)).collect();
        let text = text.trim_end_matches(['\0', ' ']);
        (!text.is_empty()).then(|| text.to_owned())
    }

    /// Names and values in the APE tag.
    pub fn ape_texts(&self) -> impl Iterator<Item = (String, Vec<String>)> + '_ {
        let all = self
            .ape
            .iter()
            .flat_map(|a| &a.items)
            .filter(|i| i.is_text());
        all.map(|i| {
            let text = String::from_utf8_lossy(&i.value);
            let values = text.split('\0').filter(|v| !v.is_empty());
            let name = i.key.iter().map(|b| char::from(*b)).collect();
            (name, values.map(str::to_owned).collect())
        })
    }

    /// Sets a field of the APE tag, which is created if there is none.
    pub fn set_ape(&mut self, field: Field, values: &[String]) {
        let ape = self.ape.get_or_insert_with(Ape::new);
        let keys = ape_keys(field);
        let mut text = values.join("\0");
        if let Some(second) = field.half() {
            let has = |i: &&Item| {
                keys.iter()
                    .any(|k| i.key.eq_ignore_ascii_case(k.as_bytes()))
            };
            let old = ape.items.iter().find(has);
            let old = old.map(|i| String::from_utf8_lossy(&i.value).into_owned());
            let old = old.unwrap_or_default();
            let (n, total) = old.split_once('/').unwrap_or((&old, ""));
            let (n, total) = if second {
                (n, text.as_str())
            } else {
                (text.as_str(), total)
            };
            text = match (n, total) {
                (n, "") => n.to_owned(),
                (n, t) => format!("{n}/{t}"),
            };
        }
        let hit = |i: &Item| {
            keys.iter()
                .any(|k| i.key.eq_ignore_ascii_case(k.as_bytes()))
        };
        if text.is_empty() {
            ape.items.retain(|i| !hit(i));
        } else if ape.items.iter().any(hit) {
            for i in ape.items.iter_mut().filter(|i| hit(i)) {
                i.value.clone_from(&text.clone().into_bytes());
            }
        } else if let Some(key) = keys.first() {
            ape.items.push(Item {
                flags: [0; 4],
                key: key.as_bytes().to_vec(),
                value: text.into_bytes(),
            });
        }
    }

    /// Flags, name, a zero and the data of every picture.
    pub fn pictures(&self) -> Vec<Vec<u8>> {
        let all = self
            .ape
            .iter()
            .flat_map(|a| &a.items)
            .filter(|i| i.is_picture());
        all.map(|i| [&i.flags[..], &i.key, &[0], &i.value].concat())
            .collect()
    }

    /// `None`: that is no picture of an APE tag.
    pub fn set_pictures(&mut self, pictures: &[Vec<u8>]) -> Option<()> {
        let ape = self.ape.get_or_insert_with(Ape::new);
        let place = ape.items.iter().position(Item::is_picture);
        ape.items.retain(|i| !i.is_picture());
        let mut new = Vec::new();
        for p in pictures {
            let (flags, rest) = p.split_first_chunk::<4>()?;
            let end = rest.iter().position(|b| *b == 0)?;
            new.push(Item {
                flags: *flags,
                key: rest[..end].to_vec(),
                value: rest[end + 1..].to_vec(),
            });
        }
        let place = place.unwrap_or(ape.items.len());
        ape.items.splice(place..place, new);
        Some(())
    }

    /// A tag without entries is none.
    pub fn drop_empty(&mut self) {
        self.ape = self.ape.take().filter(|a| !a.items.is_empty());
    }

    /// Changes a field where it has the old value; adds nothing. What differs from
    /// the main tag stays as it is, otherwise undoing could not restore it.
    pub fn set(&mut self, field: Field, old: &[String], new: &[String]) {
        if let Some(ape) = &mut self.ape {
            let (old, new) = (old.join("\0"), new.join("\0"));
            let hit = |i: &Item| is_key(i, field) && i.value == old.as_bytes();
            if new.is_empty() {
                ape.items.retain(|i| !hit(i));
            }
            for item in ape.items.iter_mut().filter(|i| hit(i)) {
                item.value = new.clone().into_bytes();
            }
        }
        if let (Some(tag), Some(range)) = (&mut self.id3v1, id3v1_range(field)) {
            if matches!(field, Field::TrackNumber | Field::Comment) && tag[125] != 0 {
                return; // v1.0, where the comment is longer
            }
            let slot = &mut tag[range];
            if slot == id3v1_value(field, old) {
                slot.copy_from_slice(&id3v1_value(field, new));
            }
        }
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        if let Some(ape) = &self.ape {
            let mut items = Vec::new();
            for i in &ape.items {
                items.extend((i.value.len() as u32).to_le_bytes());
                items.extend(i.flags);
                items.extend(&i.key);
                items.push(0);
                items.extend(&i.value);
            }
            let mut footer = ape.footer;
            footer[12..16].copy_from_slice(&((items.len() + FOOTER) as u32).to_le_bytes());
            footer[16..20].copy_from_slice(&(ape.items.len() as u32).to_le_bytes());
            if ape.header {
                let mut header = footer;
                header[23] |= 0x20; // marks the header
                out.extend(header);
            }
            out.extend(items);
            out.extend(footer);
        }
        out.extend(self.id3v1.iter().flatten());
        out
    }

    /// Everything but these fields, to compare before and after.
    pub fn without(&self, fields: &Fields) -> Self {
        let mut t = self.clone();
        t.size = 0;
        if let Some(a) = &mut t.ape {
            a.footer[12..20].fill(0);
            let own = |i: &Item, f: &Field| {
                let mut keys = ape_keys(*f).iter();
                keys.any(|k| i.key.eq_ignore_ascii_case(k.as_bytes()))
            };
            a.items.retain(|i| !fields.keys().any(|f| own(i, f)));
        }
        if let Some(tag) = &mut t.id3v1 {
            for range in fields.keys().filter_map(|f| id3v1_range(*f)) {
                tag[range].fill(0);
            }
        }
        t
    }
}

impl Item {
    fn is_text(&self) -> bool {
        self.flags[0] & 0x06 == 0
    }

    fn is_picture(&self) -> bool {
        let start = self.key.get(..COVER.len());
        start.is_some_and(|s| s.eq_ignore_ascii_case(COVER))
    }
}

/// Names of pictures start like this.
const COVER: &[u8] = b"Cover Art (";

impl Ape {
    fn new() -> Self {
        let mut footer = [0; FOOTER];
        footer[..8].copy_from_slice(b"APETAGEX");
        footer[8..12].copy_from_slice(&2000u32.to_le_bytes());
        footer[23] = 0x80; // there is a header
        Self {
            header: true,
            footer,
            items: Vec::new(),
        }
    }
}

/// Number and total share one entry.
fn ape_keys(field: Field) -> &'static [&'static str] {
    match field {
        Field::TrackTotal => Field::TrackNumber.ape(),
        Field::DiscTotal => Field::DiscNumber.ape(),
        f => f.ape(),
    }
}

fn is_key(item: &Item, field: Field) -> bool {
    let mut keys = field.ape().iter();
    keys.any(|k| item.key.eq_ignore_ascii_case(k.as_bytes()))
}

pub(super) fn id3v1_range(field: Field) -> Option<std::ops::Range<usize>> {
    Some(match field {
        Field::Title => 3..33,
        Field::Artist => 33..63,
        Field::Album => 63..93,
        Field::TrackNumber => 126..127,
        Field::Genre => 127..128,
        Field::Date => 93..97,
        Field::Comment => 97..125,
        _ => return None,
    })
}

pub(super) fn id3v1_value(field: Field, values: &[String]) -> Vec<u8> {
    let first = values.first().map_or("", String::as_str);
    match field {
        Field::TrackNumber => vec![first.parse().unwrap_or(0)],
        Field::Genre => {
            let mut list = lofty::id3::v1::GENRES.iter();
            let number = list.position(|k| k.eq_ignore_ascii_case(first));
            vec![number.map_or(0xff, |n| n as u8)] // 255: none
        }
        _ => {
            let length = id3v1_range(field).map_or(30, |r| r.len());
            let mut out = super::id3v1::latin(first);
            out.resize(length, 0);
            out
        }
    }
}

fn split_id3v1(end: &[u8]) -> (Option<&[u8]>, &[u8]) {
    match end.len().checked_sub(ID3V1) {
        Some(i) if end[i..].starts_with(b"TAG") => (Some(&end[i..]), &end[..i]),
        _ => (None, end),
    }
}

/// Outer `None`: damaged. Inner `None`: no APE tag.
fn parse_ape(rest: &[u8]) -> Option<Option<Ape>> {
    let Some(start) = rest.len().checked_sub(FOOTER) else {
        return Some(None);
    };
    let footer: [u8; FOOTER] = rest[start..].try_into().ok()?;
    if !footer.starts_with(b"APETAGEX") {
        return Some(None);
    }
    let size = number(&footer, 12).checked_sub(FOOTER)?;
    let first = start.checked_sub(size)?;
    let header = footer[23] & 0x80 != 0;
    if header && !rest[first.checked_sub(FOOTER)?..].starts_with(b"APETAGEX") {
        return None;
    }
    let mut data = &rest[first..start];
    let mut items = Vec::new();
    while !data.is_empty() {
        let head = data.get(..8)?;
        let (length, flags) = (number(head, 0), head[4..8].try_into().ok()?);
        let key_end = 8 + data[8..].iter().position(|b| *b == 0)?;
        let value = data.get(key_end + 1..(key_end + 1).checked_add(length)?)?;
        items.push(Item {
            flags,
            key: data[8..key_end].to_vec(),
            value: value.to_vec(),
        });
        data = &data[key_end + 1 + length..];
    }
    (items.len() == number(&footer, 16)).then_some(Some(Ape {
        header,
        footer,
        items,
    }))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn old_tags() -> Vec<u8> {
        let mut footer = *b"APETAGEX\xd0\x07\0\0\0\0\0\0\0\0\0\0\0\0\0\x80\0\0\0\0\0\0\0\0";
        footer[23] = 0x80;
        let item = |key: &[u8], value: &[u8]| Item {
            flags: [0; 4],
            key: key.to_vec(),
            value: value.to_vec(),
        };
        let mut id3v1 = b"TAGTitle".to_vec();
        id3v1.resize(127, 0);
        id3v1.push(34);
        Tail {
            ape: Some(Ape {
                header: true,
                footer,
                items: vec![
                    item(b"Artist", b"A"),
                    item(b"GENRE", b"Acid"),
                    item(b"Cover Art (Front)", b"cover.jpg\0\xff\xd8\0\0"),
                ],
            }),
            id3v1: Some(id3v1),
            size: 0,
        }
        .to_bytes()
    }

    fn list(value: &str) -> Vec<String> {
        vec![value.to_owned()]
    }

    #[test]
    fn fields_change_and_the_rest_stays() {
        let tags = old_tags();
        assert_eq!(Tail::needed(&tags), tags.len());
        let old = Tail::parse(&[&b"audio"[..], &tags].concat()).unwrap();
        assert_eq!(old.size, tags.len());
        assert!(old.to_bytes() == tags);

        let mut new = old.clone();
        new.set(Field::Genre, &list("Acid"), &list("Hip Hop"));
        new.set(Field::Title, &list("Title"), &list("Größe"));
        new.set(Field::Artist, &list("something else"), &list("B"));
        let bytes = new.to_bytes();
        let again = Tail::parse(&bytes).unwrap();
        let fields = [(Field::Genre, vec![]), (Field::Title, vec![])].into();
        assert_eq!(again.without(&fields), old.without(&fields));
        assert_ne!(again.without(&Fields::new()), old.without(&Fields::new()));
        assert!(bytes.windows(7).any(|w| w == b"Hip Hop"));
        assert!(bytes.windows(9).any(|w| w == b"TAGGr\xf6\xdfe\0"));

        new.set(Field::Genre, &list("Hip Hop"), &list("Acid"));
        new.set(Field::Title, &list("Größe"), &list("Title"));
        assert!(new.to_bytes() == tags);
    }

    #[test]
    fn files_without_old_tags() {
        let t = Tail::parse(b"just audio").unwrap();
        assert_eq!((t.size, t.to_bytes().len()), (0, 0));
        assert_eq!(Tail::needed(b"x"), 0);
    }

    #[test]
    fn damaged_tags_are_refused() {
        let mut tags = old_tags();
        let footer = tags.len() - 128 - 32;
        tags[footer + 16] = 9; // wrong number of items
        assert!(Tail::parse(&tags).is_err());
        tags[footer + 12] = 0xff; // larger than the file
        tags[footer + 14] = 0xff;
        assert!(Tail::parse(&tags).is_err());
    }
}
