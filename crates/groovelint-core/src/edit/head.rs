//! A whole ID3v2 tag for the journal. Large data that is in both the old and the new tag
//! is only named, so that converting thousands of files does not store all their covers.

use super::id3v2::{Frame, Id3v2};
use crate::journal::hash;
use serde::{Deserialize, Serialize};

/// Shorter data is stored as it is.
const SHORT: usize = 256;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Head {
    header: [u8; 3],
    syncsafe: bool,
    area: usize,
    frames: Vec<Piece>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Piece {
    id: String,
    #[serde(default, skip_serializing_if = "is_plain")]
    flags: [u8; 2],
    /// As hexadecimal digits.
    data: String,
    /// Length and hash of what follows; the file itself has it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    rest: Option<(usize, String)>,
}

fn is_plain(flags: &[u8; 2]) -> bool {
    *flags == [0, 0]
}

fn hex(data: &[u8]) -> String {
    data.iter().map(|b| format!("{b:02x}")).collect()
}

fn from_hex(text: &str) -> Option<Vec<u8>> {
    let pairs = text.as_bytes().as_chunks::<2>().0;
    let one = |p: &[u8; 2]| u8::from_str_radix(std::str::from_utf8(p).ok()?, 16).ok();
    pairs.iter().map(one).collect()
}

fn common_end(a: &[u8], b: &[u8]) -> usize {
    let pairs = a.iter().rev().zip(b.iter().rev());
    pairs.take_while(|(x, y)| x == y).count()
}

/// Text frames count as the same if they say the same: undoing another change may have
/// stored it in another encoding.
fn says_the_same(a: &Frame, b: &Frame) -> bool {
    let text = |f: &Frame| {
        let mut t = Id3v2::new();
        t.frames.push(f.clone());
        t.text(f.id).map(|t| t.trim_end_matches('\0').to_owned())
    };
    let plain = a.id[0] == b'T' && a.id != *b"TXXX";
    a.id == b.id && (a.data == b.data || (plain && text(a) == text(b)))
}

impl Head {
    /// `other`: the tag this one becomes, or was.
    pub fn new(tag: &Id3v2, other: &Id3v2) -> Self {
        let piece = |f: &Frame| {
            let lengths = other.frames.iter().map(|o| common_end(&f.data, &o.data));
            let shared = lengths.max().filter(|n| *n >= SHORT);
            let (own, rest) = f.data.split_at(f.data.len() - shared.unwrap_or(0));
            Piece {
                id: f.id.iter().map(|b| char::from(*b)).collect(),
                flags: f.flags,
                data: hex(own),
                rest: shared.map(|n| (n, hash(rest))),
            }
        };
        Self {
            header: tag.header,
            syncsafe: tag.syncsafe,
            area: tag.area,
            frames: tag.frames.iter().map(piece).collect(),
        }
    }

    /// The tag, with the large data from the one the file has now.
    pub fn restore(&self, present: &Id3v2) -> Option<Id3v2> {
        let frame = |p: &Piece| {
            let id: Vec<u8> =
                p.id.chars()
                    .map(|c| u8::try_from(c).ok())
                    .collect::<Option<_>>()?;
            let mut data = from_hex(&p.data)?;
            if let Some((length, name)) = &p.rest {
                let ends = present.frames.iter().filter_map(|f| {
                    let start = f.data.len().checked_sub(*length)?;
                    Some(&f.data[start..])
                });
                data.extend(ends.into_iter().find(|e| hash(e) == *name)?);
            }
            Some(Frame {
                id: id.try_into().ok()?,
                flags: p.flags,
                data,
            })
        };
        Some(Id3v2 {
            header: self.header,
            syncsafe: self.syncsafe,
            frames: self.frames.iter().map(frame).collect::<Option<_>>()?,
            area: self.area,
        })
    }

    /// Whether the file has this tag now, in whatever order and space.
    pub fn is(&self, present: &Id3v2) -> bool {
        let Some(own) = self.restore(present) else {
            return false;
        };
        let mut left: Vec<&Frame> = present.frames.iter().collect();
        own.version() == present.version()
            && own.frames.len() == left.len()
            && own.frames.iter().all(|f| {
                let found = left.iter().position(|o| says_the_same(f, o));
                found.map(|i| left.swap_remove(i)).is_some()
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::id3v2::tests::dj_tag;
    use crate::edit::version::convert;

    #[test]
    fn large_data_is_only_named() {
        let bytes = dj_tag(3, 700);
        let old = Id3v2::parse(&bytes).unwrap();
        let new = convert(&old, 4, &[]).unwrap();
        let new = Id3v2::parse(&new.to_bytes().unwrap()).unwrap();
        let (a, b) = (Head::new(&old, &new), Head::new(&new, &old));
        let text = serde_json::to_string(&a).unwrap();
        assert!(text.len() < 3000, "{}", text.len());
        let a: Head = serde_json::from_str(&text).unwrap();
        assert!(a.is(&old) && b.is(&new) && !a.is(&new) && !b.is(&old));
        assert!(a.restore(&new).unwrap().to_bytes().unwrap() == bytes);

        // another encoding or order is the same, another text is not
        let mut other = new.clone();
        other.set_text(*b"TCON", &["Ж".into()]);
        assert!(!b.is(&other));
        other.set_text(*b"TCON", &["Acid".into()]);
        other.frames.reverse();
        assert!(b.is(&other));
    }
}
