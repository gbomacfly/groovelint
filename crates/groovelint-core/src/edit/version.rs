//! Converts ID3v2 tags between their versions. Frames keep their bytes wherever the
//! new version allows it; what cannot be carried over for sure refuses the file.

use super::id3v2::{self, Frame, Id3v2, DATES};
use crate::t;

type Result<T> = std::result::Result<T, String>;

/// Names in ID3v2.2 and what they are called since.
const OLD_NAMES: &[(&[u8; 3], &[u8; 4])] = &[
    (b"BUF", b"RBUF"),
    (b"CNT", b"PCNT"),
    (b"COM", b"COMM"),
    (b"CRA", b"AENC"),
    (b"EQU", b"EQUA"),
    (b"ETC", b"ETCO"),
    (b"GEO", b"GEOB"),
    (b"GP1", b"GRP1"),
    (b"IPL", b"IPLS"),
    (b"MCI", b"MCDI"),
    (b"MLL", b"MLLT"),
    (b"MVI", b"MVIN"),
    (b"MVN", b"MVNM"),
    (b"PCS", b"PCST"),
    (b"POP", b"POPM"),
    (b"REV", b"RVRB"),
    (b"RVA", b"RVAD"),
    (b"SLT", b"SYLT"),
    (b"STC", b"SYTC"),
    (b"TAL", b"TALB"),
    (b"TBP", b"TBPM"),
    (b"TCM", b"TCOM"),
    (b"TCO", b"TCON"),
    (b"TCP", b"TCMP"),
    (b"TCR", b"TCOP"),
    (b"TCT", b"TCAT"),
    (b"TDA", b"TDAT"),
    (b"TDR", b"TDRL"),
    (b"TDS", b"TDES"),
    (b"TDY", b"TDLY"),
    (b"TEN", b"TENC"),
    (b"TFT", b"TFLT"),
    (b"TID", b"TGID"),
    (b"TIM", b"TIME"),
    (b"TKE", b"TKEY"),
    (b"TKW", b"TKWD"),
    (b"TLA", b"TLAN"),
    (b"TLE", b"TLEN"),
    (b"TMT", b"TMED"),
    (b"TOA", b"TOPE"),
    (b"TOF", b"TOFN"),
    (b"TOL", b"TOLY"),
    (b"TOR", b"TORY"),
    (b"TOT", b"TOAL"),
    (b"TP1", b"TPE1"),
    (b"TP2", b"TPE2"),
    (b"TP3", b"TPE3"),
    (b"TP4", b"TPE4"),
    (b"TPA", b"TPOS"),
    (b"TPB", b"TPUB"),
    (b"TRC", b"TSRC"),
    (b"TRD", b"TRDA"),
    (b"TRK", b"TRCK"),
    (b"TS2", b"TSO2"),
    (b"TSA", b"TSOA"),
    (b"TSC", b"TSOC"),
    (b"TSI", b"TSIZ"),
    (b"TSP", b"TSOP"),
    (b"TSS", b"TSSE"),
    (b"TST", b"TSOT"),
    (b"TT1", b"TIT1"),
    (b"TT2", b"TIT2"),
    (b"TT3", b"TIT3"),
    (b"TXT", b"TEXT"),
    (b"TXX", b"TXXX"),
    (b"TYE", b"TYER"),
    (b"UFI", b"UFID"),
    (b"ULT", b"USLT"),
    (b"WAF", b"WOAF"),
    (b"WAR", b"WOAR"),
    (b"WAS", b"WOAS"),
    (b"WCM", b"WCOM"),
    (b"WCP", b"WCOP"),
    (b"WFD", b"WFED"),
    (b"WPB", b"WPUB"),
    (b"WXX", b"WXXX"),
];

/// Parts of a frame behind its encoding.
#[derive(Clone, Copy)]
enum Part {
    /// So many bytes.
    Bytes(usize),
    /// Text up to its zero, always in Latin-1.
    Plain,
    /// Text up to its zero, in the encoding.
    Text,
    /// All the rest is text, perhaps several.
    Texts,
    /// Everything else.
    Rest,
}

/// `None`: the frame has no encoding.
fn layout(id: [u8; 4]) -> Option<&'static [Part]> {
    use Part::{Bytes, Plain, Rest, Text, Texts};
    Some(match &id {
        b"TXXX" => &[Text, Texts],
        b"WXXX" => &[Text, Rest],
        b"COMM" | b"USLT" => &[Bytes(3), Text, Texts],
        b"USER" => &[Bytes(3), Texts],
        b"APIC" => &[Plain, Bytes(1), Text, Rest],
        b"GEOB" => &[Plain, Text, Text, Rest],
        b"OWNE" => &[Plain, Bytes(8), Texts],
        b"IPLS" => &[Texts],
        b"GRP1" | b"MVIN" | b"MVNM" => &[Texts],
        [b'T', ..] => &[Texts],
        _ => return None,
    })
}

/// v2.3 knows neither UTF-8 nor UTF-16 without a mark.
fn older_encoding(id: [u8; 4], data: &[u8]) -> Result<Vec<u8>> {
    let refuse = || {
        let id = String::from_utf8_lossy(&id).into_owned();
        t!("the entry {} cannot be converted to ID3v2.3", id)
    };
    let (Some(encoding), rest) = (data.first(), data.get(1..).unwrap_or_default()) else {
        return Ok(Vec::new());
    };
    let Some(parts) = layout(id) else {
        return match (&id, encoding) {
            (b"SYLT" | b"COMR", 2 | 3) => Err(refuse()),
            _ => Ok(data.to_vec()),
        };
    };
    if !matches!(encoding, 2 | 3) {
        return Ok(data.to_vec());
    }
    let wide = *encoding == 2;
    let read = |b: &[u8]| -> Result<String> {
        if wide {
            let units: Vec<u16> = b
                .as_chunks()
                .0
                .iter()
                .map(|b| u16::from_be_bytes(*b))
                .collect();
            return String::from_utf16(&units).map_err(|_| refuse());
        }
        String::from_utf8(b.to_vec()).map_err(|_| refuse())
    };
    let end = |b: &[u8]| -> Option<(usize, usize)> {
        match wide {
            true => b
                .as_chunks::<2>()
                .0
                .iter()
                .position(|c| *c == [0, 0])
                .map(|i| (i * 2, i * 2 + 2)),
            false => b.iter().position(|c| *c == 0).map(|i| (i, i + 1)),
        }
    };
    enum Piece {
        Raw(Vec<u8>),
        Text(String, bool),
    }
    let mut pieces = Vec::new();
    let mut rest = rest;
    for part in parts {
        match part {
            Part::Bytes(n) => {
                let (a, b) = rest.split_at_checked(*n).ok_or_else(refuse)?;
                pieces.push(Piece::Raw(a.to_vec()));
                rest = b;
            }
            Part::Plain => {
                let n = rest.iter().position(|b| *b == 0).ok_or_else(refuse)? + 1;
                pieces.push(Piece::Raw(rest[..n].to_vec()));
                rest = &rest[n..];
            }
            Part::Text => {
                let (a, b) = end(rest).ok_or_else(refuse)?;
                pieces.push(Piece::Text(read(&rest[..a])?, true));
                rest = &rest[b..];
            }
            Part::Texts => {
                pieces.push(Piece::Text(read(rest)?, false));
                rest = &[];
            }
            Part::Rest => {
                pieces.push(Piece::Raw(rest.to_vec()));
                rest = &[];
            }
        }
    }
    let plain = pieces.iter().all(|p| match p {
        Piece::Raw(_) => true,
        Piece::Text(t, _) => t.chars().all(|c| u8::try_from(c).is_ok()),
    });
    let mut out = vec![u8::from(!plain)];
    for piece in pieces {
        match piece {
            Piece::Raw(b) => out.extend(b),
            Piece::Text(t, closed) if plain => {
                out.extend(t.chars().filter_map(|c| u8::try_from(c).ok()));
                out.extend(closed.then_some(0));
            }
            Piece::Text(t, closed) => {
                out.extend([0xff, 0xfe]);
                out.extend(t.encode_utf16().flat_map(u16::to_le_bytes));
                if closed {
                    out.extend([0, 0]);
                }
            }
        }
    }
    Ok(out)
}

/// Flags of v2.3 in v2.4 and back. Compressed and encrypted frames are not touched.
fn plain_frame(frame: &Frame, from: u8) -> Result<Frame> {
    let id = String::from_utf8_lossy(&frame.id).into_owned();
    let refuse = || t!("the entry {} is compressed or encrypted", id);
    let [status, format] = frame.flags;
    let mut data = frame.data.clone();
    let status = match from {
        4 => {
            // grouping, compression, encryption
            if format & 0x4c != 0 {
                return Err(refuse());
            }
            if format & 0x01 != 0 {
                data = data.get(4..).ok_or_else(refuse)?.to_vec();
            }
            if format & 0x02 != 0 {
                data = id3v2::synchronise(&data);
            }
            status & 0x70
        }
        3 => {
            if format & 0xe0 != 0 {
                return Err(refuse());
            }
            status >> 1 & 0x70
        }
        _ => 0,
    };
    Ok(Frame {
        id: frame.id,
        // still in the order of v2.4
        flags: [status, 0],
        data,
    })
}

/// Zeros at the end of a text would be further, empty values in v2.4.
fn without_end(f: &mut Frame) {
    if f.id[0] != b'T' || f.id == *b"TXXX" {
        return;
    }
    if matches!(f.data.first(), Some(1 | 2)) {
        while f.data.len() % 2 == 1 && f.data.len() > 3 && f.data.ends_with(&[0, 0]) {
            f.data.truncate(f.data.len() - 2);
        }
    } else {
        while f.data.len() > 1 && f.data.ends_with(&[0]) {
            f.data.pop();
        }
    }
}

/// A picture in v2.2 names its format with three letters.
fn picture(data: &[u8]) -> Result<Vec<u8>> {
    let (encoding, kind) = (data.first(), data.get(1..4));
    let (Some(encoding), Some(kind)) = (encoding, kind) else {
        return Err(t!("a damaged picture").to_owned());
    };
    let mime = match kind.to_ascii_uppercase().as_slice() {
        b"JPG" => &b"image/jpeg"[..],
        b"PNG" => b"image/png",
        b"-->" => b"-->",
        b"GIF" => b"image/gif",
        b"BMP" => b"image/bmp",
        _ => return Err(t!("a picture of an unknown kind").to_owned()),
    };
    Ok([&[*encoding], mime, &[0], &data[4..]].concat())
}

/// Chapters contain frames of their own.
fn chapter(id: [u8; 4], data: &[u8], from: &Id3v2, to: u8) -> Result<Vec<u8>> {
    let damaged = || t!("damaged chapters").to_owned();
    let mut at = data.iter().position(|b| *b == 0).ok_or_else(damaged)? + 1;
    if id == *b"CHAP" {
        at += 16;
    } else {
        let count = *data.get(at + 1).ok_or_else(damaged)?;
        at += 2;
        for _ in 0..count {
            let rest = data.get(at..).ok_or_else(damaged)?;
            at += rest.iter().position(|b| *b == 0).ok_or_else(damaged)? + 1;
        }
    }
    let inner = data.get(at..).ok_or_else(damaged)?;
    let frames = id3v2::frames(inner, from.syncsafe).ok_or_else(damaged)?;
    let inner = Id3v2 {
        frames,
        area: 0,
        ..from.clone()
    };
    let mut out = data[..at].to_vec();
    for f in &convert(&inner, to, &[])?.frames {
        id3v2::write_frame(&mut out, f, to, to == 4)?;
    }
    Ok(out)
}

/// The first text of a frame without the zeros many programs add.
fn text(tag: &Id3v2, id: [u8; 4]) -> Option<String> {
    let text = tag.text(id)?;
    let text = text.split('\0').next()?.trim().to_owned();
    (!text.is_empty()).then_some(text)
}

/// 2021-05-17 or 2021-05
fn is_date(text: &str) -> bool {
    let pattern = b"0000-00-00";
    let fits = |(b, p): (u8, &u8)| match p {
        b'0' => b.is_ascii_digit(),
        p => b == *p,
    };
    matches!(text.len(), 7 | 10) && text.bytes().zip(pattern).all(fits)
}

/// 2021, 1705 and 2015 become 2021-05-17T20:15. `None` if the parts make no sense.
fn date(tag: &Id3v2) -> Option<String> {
    let digits = |t: &String| t.len() == 4 && t.bytes().all(|b| b.is_ascii_digit());
    let mut out = text(tag, *b"TYER")?;
    let whole = tag
        .frames
        .iter()
        .any(|f| matches!(&f.id, b"TDAT" | b"TIME"));
    if !whole && is_date(&out) {
        return Some(out); // some programs write all of it there
    }
    if !digits(&out) {
        return None;
    }
    let Some(day) = text(tag, *b"TDAT") else {
        return text(tag, *b"TIME").is_none().then_some(out);
    };
    if !digits(&day) {
        return None;
    }
    out += &format!("-{}-{}", &day[2..], &day[..2]);
    if let Some(time) = text(tag, *b"TIME") {
        if !digits(&time) {
            return None;
        }
        out += &format!("T{}:{}", &time[..2], &time[2..]);
    }
    Some(out)
}

/// `genres`: as they are read now, because the versions abbreviate them differently.
pub fn convert(old: &Id3v2, to: u8, genres: &[String]) -> Result<Id3v2> {
    let from = old.version();
    if from == to || !matches!(to, 3 | 4) {
        return Err(t!("nothing to convert").to_owned());
    }
    let mut frames = Vec::with_capacity(old.frames.len());
    for f in &old.frames {
        let mut f = plain_frame(f, from)?;
        if from == 2 {
            let name = [f.id[0], f.id[1], f.id[2]];
            if &name == b"PIC" {
                f.data = picture(&f.data)?;
                f.id = *b"APIC";
            } else {
                let new = OLD_NAMES.iter().find(|(o, _)| **o == name);
                let (_, new) = new.ok_or_else(|| {
                    let name = String::from_utf8_lossy(&name).into_owned();
                    t!("the entry {} is unknown", name)
                })?;
                f.id = **new;
            }
        }
        frames.push(f);
    }
    let mut new = Id3v2 {
        // the rest of the flags is about how the frames are stored
        header: [to, 0, old.header[2] & 0x20],
        syncsafe: to == 4,
        frames,
        area: old.area,
    };
    // from here on, both v2.2 and v2.3 have the same frames
    if to == 4 {
        for f in &mut new.frames {
            without_end(f);
        }
        if new.has(*b"TDRC") {
            // written by programs that mix the versions
            new.frames
                .retain(|f| !matches!(&f.id, b"TYER" | b"TDAT" | b"TIME"));
        } else if let Some(date) = date(&new) {
            new.replace_all(&DATES, *b"TDRC", date);
        } else {
            let parts = [*b"TYER", *b"TDAT", *b"TIME"];
            let found: Vec<String> = parts.iter().filter_map(|i| text(&new, *i)).collect();
            if !found.is_empty() {
                let found = found.join(", ");
                return Err(t!("the date cannot be converted: {}", format!("{found:?}")));
            }
            // empty ones say nothing
            new.frames.retain(|f| !parts.contains(&f.id));
        }
        if let Some(year) = text(&new, *b"TORY").filter(|_| !new.has(*b"TDOR")) {
            new.replace_all(&[*b"TORY"], *b"TDOR", year);
        }
        if !new.has(*b"TIPL") {
            new.rename(*b"IPLS", *b"TIPL");
        }
    } else if from == 4 {
        for f in &mut new.frames {
            f.data = older_encoding(f.id, &f.data)?;
        }
        if let Some(date) = text(&new, *b"TDRC") {
            // with a place among the others, not at the end
            let place = new
                .frames
                .iter()
                .position(|f| f.id == *b"TDRC")
                .unwrap_or(0);
            new.frames.retain(|f| !DATES.contains(&f.id));
            let mut dates = Id3v2::new();
            dates.set_date(Some(&date));
            // v2.3 has no seconds, everything else must be the same afterwards
            let kept = self::date(&dates).is_some_and(|d| {
                date == d || (d.len() == 16 && date.len() == 19 && date.starts_with(&d))
            });
            if !kept {
                return Err(t!("the date {} cannot be converted", date));
            }
            let place = place.min(new.frames.len());
            new.frames.splice(place..place, dates.frames);
        }
        // a longer date stays in a frame that v2.3 ignores
        if let Some(d) = text(&new, *b"TDOR").filter(|_| !new.has(*b"TORY")) {
            let year = d.get(..4).unwrap_or(&d).to_owned();
            match d.len() {
                4 => new.replace_all(&[*b"TDOR"], *b"TORY", year),
                _ => new.set_text(*b"TORY", &[year]),
            }
        }
        if !new.has(*b"IPLS") && !new.has(*b"TMCL") {
            new.rename(*b"TIPL", *b"IPLS");
        }
    }
    let short = |t: &String| t.starts_with('(') || t.bytes().all(|b| b.is_ascii_digit());
    let abbreviated =
        text(&new, *b"TCON").is_some_and(|t| t.split('\0').any(|t| short(&t.to_owned())));
    if abbreviated && !genres.is_empty() {
        new.set_text(*b"TCON", genres);
    }
    for f in &mut new.frames {
        if matches!(&f.id, b"CHAP" | b"CTOC") {
            f.data = chapter(f.id, &f.data, old, to)?;
        }
        if to == 3 {
            f.flags[0] <<= 1;
        }
    }
    Ok(new)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::id3v2::tests::dj_tag;

    fn tag(version: u8, frames: &[(&[u8; 4], &[u8])]) -> Id3v2 {
        let frame = |(id, data): &(&[u8; 4], &[u8])| Frame {
            id: **id,
            flags: [0, 0],
            data: data.to_vec(),
        };
        Id3v2 {
            header: [version, 0, 0],
            syncsafe: version == 4,
            frames: frames.iter().map(frame).collect(),
            area: 0,
        }
    }

    fn data(t: &Id3v2, id: &[u8; 4]) -> Vec<u8> {
        let f = t.frames.iter().find(|f| f.id == *id);
        f.unwrap_or_else(|| panic!("{t:?}")).data.clone()
    }

    #[test]
    fn data_of_dj_software_stays() {
        for (from, to) in [(3, 4), (4, 3)] {
            let old = Id3v2::parse(&dj_tag(from, 400)).unwrap();
            // a year in a frame that v2.4 does not have
            let new = match from {
                3 => convert(&old, to, &[]).unwrap(),
                _ => {
                    let mut t = old.clone();
                    t.set_date(Some("2001"));
                    convert(&t, to, &[]).unwrap()
                }
            };
            let binary = |t: &Id3v2| -> Vec<Vec<u8>> {
                let all = t.frames.iter();
                let all = all.filter(|f| matches!(&f.id, b"GEOB" | b"PRIV" | b"APIC" | b"TXXX"));
                all.map(|f| f.data.clone()).collect()
            };
            assert!(binary(&old) == binary(&new));
            let again = Id3v2::parse(&new.to_bytes().unwrap()).unwrap();
            assert_eq!(again.version(), to);
            assert_eq!(again.frames, new.frames);
        }
    }

    #[test]
    fn dates() {
        let old = tag(
            3,
            &[
                (b"TYER", b"\x002021"),
                (b"TIT2", b"\0T"),
                (b"TDAT", b"\x001705"),
                (b"TIME", b"\x002015\0"),
            ],
        );
        let new = convert(&old, 4, &[]).unwrap();
        assert_eq!(new.text(*b"TDRC").unwrap(), "2021-05-17T20:15");
        assert_eq!(new.frames.len(), 2);
        assert_eq!(new.frames[0].id, *b"TDRC");
        let back = convert(&new, 3, &[]).unwrap();
        let texts = [*b"TYER", *b"TDAT", *b"TIME"].map(|i| back.text(i).unwrap());
        assert_eq!(texts, ["2021", "1705", "2015"]);
        // nothing is guessed or lost
        for bad in [
            &[(b"TYER", &b"\x0021"[..])][..],
            &[(b"TYER", b"\x002021"), (b"TIME", b"\x002015")],
        ] {
            assert!(convert(&tag(3, bad), 4, &[]).is_err());
        }
        assert!(convert(&tag(4, &[(b"TDRC", b"\x002021-05")]), 3, &[]).is_err());
        // v2.3 has no seconds, no other program shows them either
        let t = tag(4, &[(b"TDRC", b"\x002021-05-17T20:15:30")]);
        assert_eq!(convert(&t, 3, &[]).unwrap().text(*b"TIME").unwrap(), "2015");
    }

    #[test]
    fn encodings_for_v23() {
        let old = tag(
            4,
            &[
                (b"TIT2", "\u{3}Größe".as_bytes()),
                (b"TPE1", "\u{3}Ж\0B".as_bytes()),
                (b"COMM", "\u{3}deuЖ\0ä".as_bytes()),
                (b"GEOB", b"\x03a/b\0f\0Serato\0\x00\x01\xff"),
                (b"APIC", "\u{3}image/png\0\u{3}Ж\0PNG".as_bytes()),
                (b"UFID", b"\x03not a text"),
            ],
        );
        let new = convert(&old, 3, &[]).unwrap();
        assert_eq!(data(&new, b"TIT2"), b"\0Gr\xf6\xdfe");
        assert_eq!(data(&new, b"TPE1"), b"\x01\xff\xfe\x16\x04\0\0B\0");
        assert_eq!(
            data(&new, b"COMM"),
            b"\x01deu\xff\xfe\x16\x04\0\0\xff\xfe\xe4\0"
        );
        assert_eq!(data(&new, b"GEOB"), b"\0a/b\0f\0Serato\0\x00\x01\xff");
        assert_eq!(
            data(&new, b"APIC"),
            b"\x01image/png\0\x03\xff\xfe\x16\x04\0\0PNG"
        );
        assert_eq!(data(&new, b"UFID"), b"\x03not a text");
    }

    #[test]
    fn from_v22() {
        let old = tag(
            2,
            &[
                (b"TT2\0", b"\0Title"),
                (b"TYE\0", b"\x001999"),
                (b"PIC\0", b"\0JPG\x03\0\xff\xd8\xff"),
                (b"TCO\0", b"\0(18)"),
            ],
        );
        let bytes = old.to_bytes().unwrap();
        let old = Id3v2::parse(&bytes).unwrap();
        assert!(old.to_bytes().unwrap() == bytes);
        let genre = ["Techno".to_owned()];
        let new = convert(&old, 3, &genre).unwrap();
        assert_eq!(data(&new, b"APIC"), b"\0image/jpeg\0\x03\0\xff\xd8\xff");
        assert_eq!(new.text(*b"TCON").unwrap(), "Techno");
        assert_eq!(
            convert(&old, 4, &genre).unwrap().text(*b"TDRC").unwrap(),
            "1999"
        );
        assert!(convert(&tag(2, &[(b"XYZ\0", b"?")]), 3, &[]).is_err());
    }

    #[test]
    fn flags_and_chapters() {
        let mut t = tag(4, &[(b"TIT2", b"\0\0\0\x03\0\xff\0\xe0"), (b"PRIV", b"x")]);
        t.frames[0].flags = [0x20, 0x03];
        t.frames[1].flags = [0, 0x08];
        assert!(convert(&t, 3, &[]).is_err());
        t.frames.pop();
        let new = convert(&t, 3, &[]).unwrap();
        assert_eq!(new.frames[0].data, b"\0\xff\xe0");
        assert_eq!(new.frames[0].flags, [0x40, 0]);

        let mut inner = b"c1\0".to_vec();
        inner.extend([0; 16]);
        inner.extend(b"TIT2\0\0\x01\x48\0\0\0"); // 200 bytes, syncsafe
        inner.extend([b'x'; 199]);
        let new = convert(&tag(4, &[(b"CHAP", &inner)]), 3, &[]).unwrap();
        assert_eq!(new.frames[0].data[19..27], *b"TIT2\0\0\0\xc8");
        let back = convert(&new, 4, &[]).unwrap();
        assert!(back.frames[0].data == inner);
    }
}
