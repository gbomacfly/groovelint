//! The old tags at the end of an MP3 file: APEv2, followed by ID3v1. Some programs
//! still read them, so the genre in there has to change as well.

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
        let ape = parse_ape(rest).ok_or("damaged APE tag")?;
        let ape_size = ape.as_ref().map_or(0, |a| {
            number(&a.footer, 12) + if a.header { FOOTER } else { 0 }
        });
        Ok(Self {
            ape,
            id3v1: id3v1.map(<[u8]>::to_vec),
            size: ape_size + id3v1.map_or(0, <[u8]>::len),
        })
    }

    /// Changes the genre where there is one; adds nothing.
    pub fn set_genre(&mut self, values: &[String], number: Option<u8>) {
        if let Some(ape) = &mut self.ape {
            let is_genre = |i: &Item| i.key.eq_ignore_ascii_case(b"genre");
            if values.is_empty() {
                ape.items.retain(|i| !is_genre(i));
            }
            for item in ape.items.iter_mut().filter(|i| is_genre(i)) {
                item.value = values.join("\0").into_bytes();
            }
        }
        if let Some(byte) = self.id3v1.as_mut().and_then(|t| t.last_mut()) {
            *byte = number.unwrap_or(0xff); // 255: none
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

    /// Everything but the genre, to compare before and after.
    pub fn without_genre(&self) -> Self {
        let mut t = self.clone();
        t.set_genre(&[], None);
        t.size = 0;
        if let Some(a) = &mut t.ape {
            a.footer[12..20].fill(0);
        }
        t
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

    #[test]
    fn genre_changes_and_the_rest_stays() {
        let tags = old_tags();
        assert_eq!(Tail::needed(&tags), tags.len());
        let old = Tail::parse(&[&b"audio"[..], &tags].concat()).unwrap();
        assert_eq!(old.size, tags.len());
        assert!(old.to_bytes() == tags);

        let mut new = old.clone();
        new.set_genre(&["Hip Hop".into()], Some(7));
        let bytes = new.to_bytes();
        let again = Tail::parse(&bytes).unwrap();
        assert_eq!(again.without_genre(), old.without_genre());
        assert_eq!(bytes.last(), Some(&7));
        assert!(bytes.windows(7).any(|w| w == b"Hip Hop"));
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
