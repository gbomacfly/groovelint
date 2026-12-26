//! WAV, AIFF and DFF files consist of chunks, one of which can be an ID3v2 tag. Old
//! programs only read their own few texts, so these follow where they say the same.

use super::{context, io, read_at, Field, Fields, Format, Result};
use crate::t;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};

/// More text than anybody writes.
const MAX_TEXT: u64 = 1 << 20;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chunk {
    pub id: [u8; 4],
    /// Where its data starts.
    at: u64,
    pub size: u64,
    padded: bool,
}

#[derive(Debug)]
pub struct Chunks {
    format: Format,
    /// "RIFF" and "WAVE", for example.
    outer: [u8; 4],
    kind: [u8; 4],
    pub list: Vec<Chunk>,
    /// The end of what the file says it consists of; more may follow.
    end: u64,
    file: u64,
}

pub enum Part {
    Same(Chunk),
    New([u8; 4], Vec<u8>),
}

/// A number as this format stores it.
fn number(format: Format, b: &[u8]) -> u64 {
    match format {
        Format::Wav => b.iter().rev().fold(0, |n, b| n << 8 | u64::from(*b)),
        _ => b.iter().fold(0, |n, b| n << 8 | u64::from(*b)),
    }
}

fn width(format: Format) -> usize {
    match format {
        Format::Dff => 8,
        _ => 4,
    }
}

fn to_number(format: Format, n: u64) -> Result<Vec<u8>> {
    let small = || u32::try_from(n).map_err(|_| t!("the file would become too large").to_owned());
    Ok(match format {
        Format::Dff => n.to_be_bytes().to_vec(),
        Format::Wav => small()?.to_le_bytes().to_vec(),
        _ => small()?.to_be_bytes().to_vec(),
    })
}

impl Chunks {
    pub fn read(file: &mut File, format: Format) -> Result<Self> {
        let damaged = || t!("the parts of the file do not fit together").to_owned();
        let size = context(t!("reading the file"), file.metadata())?.len();
        let (wide, head) = (width(format), 4 + width(format));
        let start = read_at(file, 0, head + 4).map_err(|_| damaged())?;
        let (outer, rest) = start.split_first_chunk::<4>().ok_or_else(damaged)?;
        let (length, kind) = rest.split_at(wide);
        let good = match format {
            Format::Wav => outer == b"RIFF" && kind == b"WAVE",
            Format::Dff => outer == b"FRM8" && kind == b"DSD ",
            _ => outer == b"FORM" && matches!(kind, b"AIFF" | b"AIFC"),
        };
        if !good {
            return Err(t!("an unusual kind of file, which cannot be changed yet").to_owned());
        }
        let end = number(format, length).checked_add(head as u64);
        let end = end.filter(|e| *e <= size).ok_or_else(damaged)?;
        let mut list = Vec::new();
        let mut at = head as u64 + 4;
        while at < end {
            if end - at < head as u64 {
                return Err(damaged());
            }
            let b = read_at(file, at, head)?;
            let length = number(format, &b[4..]);
            at += head as u64;
            let last = at.checked_add(length).filter(|e| *e <= end);
            let last = last.ok_or_else(damaged)?;
            let padded = length % 2 == 1 && last < end;
            list.push(Chunk {
                id: [b[0], b[1], b[2], b[3]],
                at,
                size: length,
                padded,
            });
            at = last + u64::from(padded);
        }
        Ok(Self {
            format,
            outer: *outer,
            kind: kind.try_into().map_err(|_| damaged())?,
            list,
            end,
            file: size,
        })
    }

    pub fn data(&self, file: &mut File, chunk: &Chunk) -> Result<Vec<u8>> {
        let size = usize::try_from(chunk.size).map_err(|e| e.to_string())?;
        read_at(file, chunk.at, size)
    }

    /// The chunk with the ID3v2 tag.
    pub fn id3(&self) -> Result<Option<usize>> {
        let mut all = self.list.iter().enumerate().filter(|(_, c)| is_id3(c.id));
        let first = all.next().map(|(i, _)| i);
        match all.next() {
            Some(_) => Err(t!("the file has several ID3v2 tags").to_owned()),
            None => Ok(first),
        }
    }

    pub fn new_id(&self) -> [u8; 4] {
        match self.format {
            Format::Wav => *b"id3 ",
            _ => *b"ID3 ",
        }
    }

    /// Everything that is not a tag, to compare before and after.
    pub fn sound(&self) -> (Vec<([u8; 4], u64)>, u64) {
        let all = self.list.iter();
        let all = all.filter(|c| !is_id3(c.id) && !is_text(self.format, c));
        (all.map(|c| (c.id, c.size)).collect(), self.file - self.end)
    }

    /// The texts of old programs after a change, if there are any.
    pub fn texts(
        &self,
        file: &mut File,
        chunk: &Chunk,
        old: &Fields,
        new: &Fields,
    ) -> Result<Option<Vec<u8>>> {
        if !is_text(self.format, chunk) || chunk.size > MAX_TEXT {
            return Ok(None);
        }
        let data = self.data(file, chunk)?;
        Ok(match self.format {
            Format::Wav => info(&data, old, new),
            _ => changed(chunk.id, &data, old, new),
        })
    }

    pub fn write(&self, old: &mut File, new: &mut File, parts: &[Part]) -> Result<()> {
        let head = 4 + width(self.format) as u64;
        // a chunk of odd size may only lack its zero at the very end
        let pad = |i: usize, p: &Part| match p {
            Part::Same(c) => c.size % 2 == 1 && (c.padded || i + 1 < parts.len()),
            Part::New(_, data) => data.len() % 2 == 1,
        };
        let size = |p: &Part| match p {
            Part::Same(c) => c.size,
            Part::New(_, data) => data.len() as u64,
        };
        let all = parts.iter().enumerate();
        let sizes = all.map(|(i, p)| head + size(p) + u64::from(pad(i, p)));
        let total = 4 + sizes.sum::<u64>();
        let mut write = |b: &[u8]| context("writing", new.write_all(b));
        write(&self.outer)?;
        write(&to_number(self.format, total)?)?;
        write(&self.kind)?;
        for (i, p) in parts.iter().enumerate() {
            let id = match p {
                Part::Same(c) => c.id,
                Part::New(id, _) => *id,
            };
            context("writing", new.write_all(&id))?;
            let length = to_number(self.format, size(p))?;
            context("writing", new.write_all(&length))?;
            match p {
                Part::Same(c) => copy(old, new, c.at, c.size)?,
                Part::New(_, data) => context("writing", new.write_all(data))?,
            }
            if pad(i, p) {
                context("writing", new.write_all(&[0]))?;
            }
        }
        copy(old, new, self.end, self.file - self.end)
    }
}

pub fn copy(old: &mut File, new: &mut File, at: u64, size: u64) -> Result<()> {
    context(t!("reading the file"), old.seek(SeekFrom::Start(at)))?;
    let copied = context(
        t!("copying the audio data"),
        io::copy(&mut Read::by_ref(old).take(size), new),
    )?;
    match copied == size {
        true => Ok(()),
        false => Err(t!("the file ends too early").to_owned()),
    }
}

fn is_id3(id: [u8; 4]) -> bool {
    id.eq_ignore_ascii_case(b"ID3 ")
}

fn is_text(format: Format, chunk: &Chunk) -> bool {
    match format {
        // the only kind of list for texts; others have "adtl" or the like in front
        Format::Wav => chunk.id == *b"LIST",
        Format::Aiff => field(chunk.id).is_some(),
        _ => false,
    }
}

fn field(id: [u8; 4]) -> Option<Field> {
    Some(match &id {
        b"IART" | b"AUTH" => Field::Artist,
        b"INAM" | b"NAME" => Field::Title,
        b"IPRD" => Field::Album,
        b"ICMT" | b"ANNO" => Field::Comment,
        b"ICRD" => Field::Date,
        b"IGNR" => Field::Genre,
        b"IPRT" | b"ITRK" => Field::TrackNumber,
        _ => return None,
    })
}

/// The new text, if this one says what the field has said so far.
fn changed(id: [u8; 4], data: &[u8], old: &Fields, new: &Fields) -> Option<Vec<u8>> {
    let field = field(id)?;
    let new = new.get(&field)?.join("; ");
    let old = old.get(&field).map(|v| v.join("; ")).unwrap_or_default();
    let end = data.iter().rposition(|b| *b != 0).map_or(0, |i| i + 1);
    let latin = |b: &[u8]| b.iter().map(|b| char::from(*b)).collect::<String>();
    let utf8 = std::str::from_utf8(&data[..end]).ok();
    let text = utf8.map_or_else(|| latin(&data[..end]), str::to_owned);
    if text != old || old == new {
        return None;
    }
    let mut out = match utf8 {
        None if new.chars().all(|c| u8::try_from(c).is_ok()) => {
            new.chars().filter_map(|c| u8::try_from(c).ok()).collect()
        }
        _ => new.into_bytes(),
    };
    out.extend(&data[end..]);
    Some(out)
}

/// The texts of a WAV file. `None`: nothing to change, or nothing to understand.
fn info(data: &[u8], old: &Fields, new: &Fields) -> Option<Vec<u8>> {
    let mut rest = data.strip_prefix(b"INFO")?;
    let mut out = b"INFO".to_vec();
    let mut any = false;
    while !rest.is_empty() {
        let (head, more) = rest.split_first_chunk::<8>()?;
        let size = number(Format::Wav, &head[4..]) as usize;
        let text = more.get(..size)?;
        let id = [head[0], head[1], head[2], head[3]];
        let new = changed(id, text, old, new);
        any |= new.is_some();
        let padded = size % 2 == 1 && more.len() > size;
        let last = new.as_deref().unwrap_or(text);
        out.extend(id);
        out.extend((last.len() as u32).to_le_bytes());
        out.extend(last);
        if last.len() % 2 == 1 && (padded || new.is_some()) {
            out.push(0);
        }
        rest = &more[size + usize::from(padded)..];
    }
    any.then_some(out)
}

#[cfg(test)]
mod tests {
    use super::super::{others, read, read_pictures, write, write_pictures, Pictures};
    use super::*;
    use crate::edit::front;
    use crate::read_track;
    use std::path::Path;

    fn chunk(format: Format, id: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let mut out = [
            &id[..],
            &to_number(format, data.len() as u64).unwrap(),
            data,
        ]
        .concat();
        if data.len() % 2 == 1 {
            out.push(0);
        }
        out
    }

    /// One second of silence, with an odd number of bytes.
    fn sound(format: Format, more: &[Vec<u8>]) -> Vec<u8> {
        let (outer, kind, first): (_, _, Vec<Vec<u8>>) = match format {
            Format::Wav => {
                let fmt = b"\x01\0\x01\0\x40\x1f\0\0\x40\x1f\0\0\x01\0\x08\0";
                let data = chunk(format, b"data", &[0x80; 8001]);
                (b"RIFF", b"WAVE", vec![chunk(format, b"fmt ", fmt), data])
            }
            _ => {
                let comm = b"\0\x01\0\0\x1f\x41\0\x08\x40\x0b\xfa\0\0\0\0\0\0\0";
                let data = chunk(format, b"SSND", &[0; 8 + 8001]);
                (b"FORM", b"AIFF", vec![chunk(format, b"COMM", comm), data])
            }
        };
        let body = [&kind[..], &first.concat(), &more.concat()].concat();
        chunk(format, outer, &body)
    }

    fn dsf() -> Vec<u8> {
        let mut out = b"DSD ".to_vec();
        let audio = 4096u64;
        out.extend(28u64.to_le_bytes());
        out.extend((28 + 52 + 12 + audio).to_le_bytes());
        out.extend([0; 8]);
        out.extend(b"fmt ");
        out.extend(52u64.to_le_bytes());
        for n in [1u32, 0, 1, 1, 2_822_400, 1] {
            out.extend(n.to_le_bytes());
        }
        out.extend((audio * 8).to_le_bytes());
        out.extend(4096u32.to_le_bytes());
        out.extend([0; 4]);
        out.extend(b"data");
        out.extend((12 + audio).to_le_bytes());
        out.extend(vec![0x69; audio as usize]);
        out
    }

    fn all(path: &Path) -> Fields {
        read(path, Field::ALL.into_iter()).unwrap()
    }

    #[test]
    fn every_format_and_back() {
        let dir = tempfile::tempdir().unwrap();
        let files: [(&str, Vec<u8>); 5] = [
            ("a.wav", sound(Format::Wav, &[])),
            ("a.aiff", sound(Format::Aiff, &[])),
            ("a.dsf", dsf()),
            (
                "a.wv",
                include_bytes!("../../../testlib/fixtures/silence.wv").to_vec(),
            ),
            (
                "a.aac",
                include_bytes!("../../../testlib/fixtures/silence.aac").to_vec(),
            ),
        ];
        let energy = Field::typed("ENERGY").unwrap();
        for (name, original) in files {
            let path = dir.path().join(name);
            std::fs::write(&path, &original).unwrap();
            let mut new: Fields = Field::ALL
                .iter()
                .map(|f| (*f, vec!["7".to_owned()]))
                .collect();
            new.insert(Field::Artist, vec!["Ж".to_owned(), "Größe".to_owned()]);
            new.insert(Field::Genre, vec!["Techno".to_owned()]);
            new.insert(Field::Date, vec!["2021-05-17".to_owned()]);
            new.insert(energy, vec!["8".to_owned()]);
            let old = read(&path, new.keys().copied()).unwrap();
            write(&path, 1, &new).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(read(&path, new.keys().copied()).unwrap(), new, "{name}");
            assert!(others(&path).unwrap().contains_key(&energy), "{name}");

            let image = [&b"\xff\xd8\xff\xe0"[..], &[7; 999]].concat();
            let raw = vec![front(&path, &image).unwrap()];
            let before = read_pictures(&path).unwrap();
            write_pictures(&path, 1, &Pictures { raw, area: None }).unwrap();
            assert_eq!(read_track(&path).unwrap().embedded_pictures, 1, "{name}");
            assert_eq!(crate::embedded_cover(&path).unwrap(), image, "{name}");
            write_pictures(&path, 1, &before).unwrap();
            write(&path, 1, &old).unwrap();
            assert!(std::fs::read(&path).unwrap() == original, "{name}");
        }
    }

    #[test]
    fn texts_of_old_programs_follow() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.wav");
        let wav = |id, data: &[u8]| chunk(Format::Wav, id, data);
        let info = |title: &[u8]| {
            let texts = [
                wav(b"INAM", title),
                wav(b"IART", b"Wer\0"),
                wav(b"ISFT", b"X"),
            ];
            wav(b"LIST", &[&b"INFO"[..], &texts.concat()].concat())
        };
        let cues = wav(b"cue ", &[1, 2, 3]);
        let parts = |title: &[u8]| [info(title), cues.clone()];
        std::fs::write(&path, sound(Format::Wav, &parts(b"Gr\xf6\xdfe\0"))).unwrap();
        assert_eq!(read_track(&path).unwrap().artist.as_deref(), Some("Wer"));
        // without a tag of its own, the texts count
        let old = all(&path);
        let new = [(Field::Artist, vec!["Neu".to_owned()])].into();
        write(&path, 1, &new).unwrap();
        let now = all(&path);
        assert_eq!(now[&Field::Artist], ["Neu"]);
        assert_eq!(now[&Field::Title], old[&Field::Title]);
        let data = std::fs::read(&path).unwrap();
        let has = |what: &[u8]| data.windows(what.len()).any(|w| w == what);
        assert!(has(b"IART\x04\0\0\0Neu\0ISFT") && has(b"cue \x03\0\0\0\x01\x02\x03\0id3 "));
        write(
            &path,
            1,
            &[(Field::Artist, old[&Field::Artist].clone())].into(),
        )
        .unwrap();
        assert_eq!(all(&path), old);

        let aiff = |id, data: &[u8]| chunk(Format::Aiff, id, data);
        let path = dir.path().join("a.aif");
        std::fs::write(&path, sound(Format::Aiff, &[aiff(b"NAME", b"Old")])).unwrap();
        write(&path, 1, &[(Field::Title, vec!["Newer".to_owned()])].into()).unwrap();
        let data = std::fs::read(&path).unwrap();
        assert!(data.windows(13).any(|w| w == b"NAME\0\0\0\x05Newer"));
    }

    #[test]
    fn doubtful_files_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.wav");
        let good = sound(Format::Wav, &[]);
        let check = |data: &[u8]| {
            std::fs::write(&path, data).unwrap();
            let result = write(&path, 1, &[(Field::Title, vec!["x".to_owned()])].into());
            assert_eq!(std::fs::read(&path).unwrap() == data, result.is_err());
            result
        };
        assert!(check(&good).is_ok());
        // cut off, or with a size from a program that did not know it yet
        assert!(check(&good[..good.len() - 100]).is_err());
        let mut endless = good.clone();
        endless[4..8].fill(0xff);
        assert!(check(&endless).is_err());
        // something behind the end stays
        let more = [&good[..], b"something"].concat();
        assert!(check(&more).is_ok());
        assert!(std::fs::read(&path).unwrap().ends_with(b"something"));
        let two = [
            chunk(Format::Wav, b"id3 ", b""),
            chunk(Format::Wav, b"ID3 ", b""),
        ];
        assert!(check(&sound(Format::Wav, &two)).is_err());
    }
}
