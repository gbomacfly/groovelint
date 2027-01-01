//! A minimal ID3v2 editor that changes one text frame and keeps every other byte.
//!
//! Tag libraries read the whole tag and write a new one: other version, other
//! encoding, other order. DJ software stores beat grids and cue points in there
//! (`PRIV` TRAKTOR4, `GEOB` Serato), so nothing but the wanted frame may change.
//! Whatever this parser does not fully understand is refused, never guessed.

use super::field::Entry;
use crate::t;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub id: [u8; 4],
    pub flags: [u8; 2],
    pub data: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Id3v2 {
    /// Version, revision and flags as found.
    pub(super) header: [u8; 3],
    /// Old iTunes versions wrote plain instead of syncsafe sizes into v2.4 tags.
    pub(super) syncsafe: bool,
    pub frames: Vec<Frame>,
    /// Size of the whole tag in the file, including header and padding.
    pub area: usize,
}

pub const HEADER: usize = 10;
/// Free space for the next change, so that it need not move the audio data.
const PADDING: usize = 2048;
/// More free space than this is not worth keeping.
const LARGE: usize = 64 * 1024;

fn from_syncsafe(b: &[u8]) -> Option<usize> {
    b.iter()
        .all(|x| x & 0x80 == 0)
        .then(|| b.iter().fold(0, |n, x| n << 7 | usize::from(*x)))
}

fn to_syncsafe(n: usize) -> Option<[u8; 4]> {
    (n < 1 << 28).then(|| [21, 14, 7, 0].map(|shift| (n >> shift & 0x7f) as u8))
}

/// Size of the tag at the start of a file, from its first ten bytes.
pub fn area(start: &[u8]) -> Result<Option<usize>, String> {
    if start.len() < HEADER || !start.starts_with(b"ID3") {
        return Ok(None);
    }
    let size = from_syncsafe(&start[6..10]).ok_or(t!("damaged ID3v2 header"))?;
    Ok(Some(HEADER + size))
}

/// Undoes the zeros that keep old players from taking tag data for audio.
pub fn synchronise(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len());
    let mut after = false;
    for b in data {
        if !(after && *b == 0) {
            out.push(*b);
        }
        after = *b == 0xff;
    }
    out
}

fn unsynchronise(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() + 16);
    for (i, b) in data.iter().enumerate() {
        out.push(*b);
        if *b == 0xff && data.get(i + 1).is_none_or(|n| *n >= 0xe0 || *n == 0) {
            out.push(0);
        }
    }
    out
}

impl Id3v2 {
    pub fn version(&self) -> u8 {
        self.header[0]
    }

    /// In v2.4, every frame says it for itself.
    fn unsynchronised(&self) -> bool {
        self.version() < 4 && self.header[2] & 0x80 != 0
    }

    pub(super) fn has(&self, id: [u8; 4]) -> bool {
        self.frames.iter().any(|f| f.id == id)
    }

    pub(super) fn rename(&mut self, old: [u8; 4], new: [u8; 4]) {
        for f in self.frames.iter_mut().filter(|f| f.id == old) {
            f.id = new;
        }
    }

    /// One frame instead of several, at the place of the first.
    pub(super) fn replace_all(&mut self, old: &[[u8; 4]], new: [u8; 4], text: String) {
        let place = self.frames.iter().position(|f| old.contains(&f.id));
        self.frames.retain(|f| !old.contains(&f.id));
        let frame = Frame {
            id: new,
            flags: [0, 0],
            data: encode(&text, self.header[0], None),
        };
        let place = place.unwrap_or(self.frames.len()).min(self.frames.len());
        self.frames.insert(place, frame);
    }

    /// An empty v2.3 tag, the version every program can read.
    pub fn new() -> Self {
        Self {
            header: [3, 0, 0],
            syncsafe: false,
            frames: Vec::new(),
            area: 0,
        }
    }

    /// Text of the first frame `id`.
    pub fn text(&self, id: [u8; 4]) -> Option<String> {
        self.frames.iter().find(|f| f.id == id)?.text()
    }

    /// Every named text (TXXX) with its values.
    pub fn named(&self) -> impl Iterator<Item = (String, Vec<String>)> + '_ {
        let all = self.frames.iter().filter(|f| f.id == NAMED);
        all.filter_map(|f| f.named())
    }

    /// The lyrics without a description.
    pub fn lyrics(&self) -> Vec<String> {
        let all = self
            .frames
            .iter()
            .filter(|f| f.id == *b"USLT" && is_plain(f));
        let text = |f: &Frame| {
            // behind the encoding: the language
            let data = [&f.data[..1], &f.data[4..]].concat();
            let text = Frame { data, ..f.clone() }.named()?.1.join("\n");
            (!text.is_empty()).then_some(text)
        };
        all.filter_map(text).collect()
    }

    /// IDs of the recording at MusicBrainz.
    pub fn recording(&self) -> Vec<String> {
        self.frames.iter().filter_map(Frame::recording).collect()
    }

    /// Replaces them, at the place of the first. IDs of others stay.
    pub fn set_recording(&mut self, values: &[String]) {
        let place = self.frames.iter().position(Frame::is_recording);
        self.frames.retain(|f| !f.is_recording());
        let place = place.unwrap_or(self.frames.len());
        let new = values.iter().map(|v| Frame {
            id: *b"UFID",
            flags: [0, 0],
            data: [MUSICBRAINZ, v.as_bytes()].concat(),
        });
        self.frames.splice(place..place, new);
    }

    pub fn has_named(&self, name: &str) -> bool {
        self.frames.iter().any(|f| f.is_named(name))
    }

    /// Addresses in the frames `id`, such as WOAR. They have no encoding.
    pub fn addresses(&self, id: [u8; 4]) -> Vec<String> {
        let all = self.frames.iter().filter(|f| f.id == id);
        let all = all.map(|f| f.data.iter().map(|b| char::from(*b)).collect::<String>());
        all.map(|t| t.trim_end_matches('\0').to_owned())
            .filter(|t| !t.is_empty())
            .collect()
    }

    pub fn set_addresses(&mut self, id: [u8; 4], values: &[String]) -> Result<(), String> {
        let new = values.iter().map(|v| Ok(([0, 0], address(v)?)));
        let new: Vec<_> = new.collect::<Result<_, String>>()?;
        self.set_frames(id, new);
        Ok(())
    }

    /// Names and values of the entries that are more than a text.
    pub fn entries(&self) -> impl Iterator<Item = (String, String)> + '_ {
        let all = self.frames.iter().filter_map(Frame::field);
        all.filter(|(_, v)| !v.is_empty())
    }

    pub fn has_entry(&self, field: &str) -> bool {
        self.frames.iter().any(|f| f.is_entry(field))
    }

    /// Replaces the entries of this field, at the place of the first. What else is in them
    /// stays: language, name and play counter.
    pub(super) fn set_entry(
        &mut self,
        field: &str,
        (kind, name): (Entry, &str),
        values: &[String],
    ) -> Result<(), String> {
        let version = self.version();
        let old = self.frames.iter().filter(|f| f.is_entry(field));
        let old: Vec<Frame> = old.cloned().collect();
        let mut new = Vec::new();
        for (i, v) in values.iter().enumerate() {
            let data = changed(kind, name, v, old.get(i), version)?;
            new.push(Frame {
                id: *kind.frame(),
                flags: [0, 0],
                data,
            });
        }
        // without stars, the play counter still counts
        if let (Entry::Rating, true, Some(f)) = (kind, values.is_empty(), old.first()) {
            let at = f.data.iter().position(|b| *b == 0).unwrap_or(0) + 1;
            if f.data
                .get(at + 1..)
                .is_some_and(|c| c.iter().any(|b| *b != 0))
            {
                let mut f = f.clone();
                f.data[at] = 0;
                new.push(f);
            }
        }
        let place = self.frames.iter().position(|f| f.is_entry(field));
        let place = place.unwrap_or(self.frames.len());
        self.frames.retain(|f| !f.is_entry(field));
        self.frames.splice(place..place, new);
        Ok(())
    }

    /// Who has this role in the list of people.
    pub fn people(&self, role: &str) -> Vec<String> {
        let all = self.frames.iter().filter_map(Frame::people).flatten();
        let all = all.filter(|(r, who)| r.eq_ignore_ascii_case(role) && !who.is_empty());
        all.map(|p| p.1).collect()
    }

    /// Replaces them, at the place of the first. Everybody else stays.
    pub fn set_people(&mut self, role: &str, values: &[String]) {
        let is = |p: &(String, String)| p.0.eq_ignore_ascii_case(role);
        let mut left = Some(values);
        for f in &mut self.frames {
            let Some(mut all) = f.people() else { continue };
            let place = all.iter().position(is);
            if place.is_none() && left.is_none_or(<[String]>::is_empty) {
                continue;
            }
            let called = place.map_or(role.to_owned(), |i| all[i].0.clone());
            let place = place.unwrap_or(all.len());
            all.retain(|p| !is(p));
            let new = left.take().unwrap_or_default().iter();
            let new = new.map(|v| (called.clone(), v.clone()));
            all.splice(place..place, new);
            let text: Vec<String> = all.iter().map(|(a, b)| format!("{a}\0{b}")).collect();
            let encoding = f.data.first().copied();
            f.data = match text.is_empty() {
                true => Vec::new(),
                false => encode(&text.join("\0"), self.header[0], encoding),
            };
            f.flags = [0, 0];
        }
        self.frames
            .retain(|f| !PEOPLE.contains(&f.id) || !f.data.is_empty());
        if let Some(values) = left.filter(|v| !v.is_empty()) {
            let text: Vec<String> = values.iter().map(|v| format!("{role}\0{v}")).collect();
            let id = PEOPLE[usize::from(self.version() < 4)];
            self.set_text(id, &text);
        }
    }

    /// Replaces the texts with this name, at the place of the first.
    pub fn set_named(&mut self, name: &str, values: &[String]) {
        let place = self.frames.iter().position(|f| f.is_named(name));
        let old = place.map(|i| self.frames[i].clone());
        self.frames.retain(|f| !f.is_named(name));
        if values.is_empty() {
            return;
        }
        // its name and encoding stay as they are
        let known = old.as_ref().and_then(Frame::named);
        let name = known.map_or(name.to_owned(), |n| n.0);
        let encoding = old.as_ref().and_then(|f| f.data.first().copied());
        let both = format!("{name}\0{}", values.join("\0"));
        // both parts need the same encoding
        let encoding = encode(&both, self.header[0], encoding)[0];
        let mut data = encode(&name, self.header[0], Some(encoding));
        data.extend(if encoding == 1 { &[0, 0][..] } else { &[0] });
        data.extend(&encode(&values.join("\0"), self.header[0], Some(encoding))[1..]);
        let frame = Frame {
            id: NAMED,
            flags: [0, 0],
            data,
        };
        self.frames
            .insert(place.unwrap_or(self.frames.len()), frame);
    }
}

impl Frame {
    /// The text behind the encoding.
    fn text(&self) -> Option<String> {
        let (encoding, text) = self.data.split_first()?;
        let utf16 = |bytes: &[u8], read: fn([u8; 2]) -> u16| {
            let units = bytes.as_chunks().0.iter().map(|b| read(*b));
            String::from_utf16_lossy(&units.collect::<Vec<_>>())
        };
        Some(match encoding {
            0 => text.iter().map(|b| char::from(*b)).collect(),
            1 => match text {
                [0xfe, 0xff, rest @ ..] => utf16(rest, u16::from_be_bytes),
                [0xff, 0xfe, rest @ ..] => utf16(rest, u16::from_le_bytes),
                _ => return None,
            },
            2 => utf16(text, u16::from_be_bytes),
            _ => String::from_utf8_lossy(text).into_owned(),
        })
    }

    pub fn is_recording(&self) -> bool {
        self.id == *b"UFID" && self.data.starts_with(MUSICBRAINZ)
    }

    fn recording(&self) -> Option<String> {
        let id = self.data.strip_prefix(MUSICBRAINZ)?;
        let id = String::from_utf8_lossy(id);
        let id = id.trim_end_matches('\0');
        (self.id == *b"UFID" && !id.is_empty()).then(|| id.to_owned())
    }

    /// Name and values of a TXXX frame.
    fn named(&self) -> Option<(String, Vec<String>)> {
        let text = self.text()?;
        let (name, values) = text.split_once('\0')?;
        // in UTF-16 the values have a mark of their own
        let values = match self.data[0] {
            1 => self.second(name.encode_utf16().count())?,
            _ => values.to_owned(),
        };
        let values = values.split('\0').filter(|v| !v.is_empty());
        Some((name.to_owned(), values.map(str::to_owned).collect()))
    }

    /// Where the address (WXXX) begins, behind its description, and the description. The
    /// address has no encoding of its own.
    fn address(&self) -> Option<(usize, String)> {
        let about = self.text()?;
        let (about, _) = about.split_once('\0')?;
        let behind = match self.data[0] {
            0 => about.chars().count() + 1,
            3 => about.len() + 1,
            n => (about.encode_utf16().count() + 1 + usize::from(n == 1)) * 2,
        };
        Some((1 + behind, about.to_owned()))
    }

    /// Without the language behind the encoding.
    fn without_language(&self) -> Option<Self> {
        let data = [self.data.get(..1)?, self.data.get(4..)?].concat();
        Some(Self {
            data,
            ..self.clone()
        })
    }

    /// Kind, name and value of an entry that is more than a text. An empty value: there is
    /// something, but nothing to show.
    fn entry(&self) -> Option<(Entry, String, String)> {
        if self.flags[1] != 0 {
            return None; // compressed, or with something in front
        }
        let plain = |b: &[u8]| -> String {
            let text: String = b.iter().map(|b| char::from(*b)).collect();
            text.trim_end_matches('\0').to_owned()
        };
        let mut parts = self.data.splitn(2, |b| *b == 0);
        Some(match &self.id {
            b"COMM" | b"USLT" if !is_plain(self) => {
                let (name, values) = self.without_language()?.named()?;
                let kind = match &self.id {
                    b"COMM" => Entry::Comment,
                    _ => Entry::Lyrics,
                };
                (kind, name, values.join("\n"))
            }
            b"WXXX" => {
                let (at, name) = self.address()?;
                (Entry::Link, name, plain(self.data.get(at..)?))
            }
            b"UFID" if !self.is_recording() => {
                let (whose, id) = (plain(parts.next()?), parts.next()?);
                if id.is_empty() || !id.iter().all(u8::is_ascii_graphic) {
                    return None;
                }
                (Entry::Id, whose, plain(id))
            }
            b"POPM" => {
                let (whose, rest) = (plain(parts.next()?), parts.next()?);
                let rating = match rest.first()? {
                    0 => String::new(),
                    n => n.to_string(),
                };
                (Entry::Rating, whose, rating)
            }
            b"PCNT" if self.data.len() <= 8 => {
                let count = self.data.iter().fold(0u64, |n, b| n << 8 | u64::from(*b));
                (Entry::Counter, String::new(), count.to_string())
            }
            b"USER" => {
                let text = self.without_language()?.text()?;
                let text = text.trim_end_matches('\0').to_owned();
                (Entry::Terms, String::new(), text)
            }
            _ => return None,
        })
    }

    /// Name of the field for it, and its value.
    fn field(&self) -> Option<(String, String)> {
        let (kind, name, value) = self.entry()?;
        // without a name, these are no fields
        let nameless = matches!(kind, Entry::Comment | Entry::Lyrics | Entry::Id);
        (!name.is_empty() || !nameless).then(|| (kind.field(&name), value))
    }

    /// Whether the entry belongs to the field with this name.
    pub fn is_entry(&self, field: &str) -> bool {
        self.field()
            .is_some_and(|f| f.0.trim().eq_ignore_ascii_case(field))
    }

    /// Who has done what, in the list of people.
    fn people(&self) -> Option<Vec<(String, String)>> {
        if !PEOPLE.contains(&self.id) || self.flags[1] != 0 {
            return None;
        }
        let text = self.text()?;
        let text = text.trim_end_matches('\0');
        // in UTF-16 each text has a mark of its own
        let parts: Vec<&str> = text
            .split('\0')
            .map(|t| t.trim_start_matches('\u{feff}'))
            .collect();
        let (pairs, rest) = parts.as_chunks::<2>();
        let pairs = pairs
            .iter()
            .map(|[a, b]| ((*a).to_owned(), (*b).to_owned()));
        rest.is_empty().then(|| pairs.collect())
    }

    /// The same list without these roles, for comparing. `None`: nobody is left.
    pub fn without_roles(&self, roles: &[&str]) -> Option<Self> {
        let Some(mut people) = self.people().filter(|_| !roles.is_empty()) else {
            return Some(self.clone());
        };
        people.retain(|p| !roles.iter().any(|r| r.eq_ignore_ascii_case(&p.0)));
        let text: Vec<String> = people.iter().map(|(a, b)| format!("{a}\0{b}")).collect();
        (!text.is_empty()).then(|| Self {
            id: self.id,
            flags: [0, 0],
            data: text.join("\0").into_bytes(),
        })
    }

    /// The part behind a name of so many units.
    fn second(&self, units: usize) -> Option<String> {
        let mut data = vec![1];
        let rest = self.data.get(1 + 2 + units * 2 + 2..)?;
        if !rest.starts_with(&[0xff, 0xfe]) && !rest.starts_with(&[0xfe, 0xff]) {
            data.extend(&self.data[1..3]);
        }
        data.extend(rest);
        let frame = Self {
            data,
            ..self.clone()
        };
        frame.text()
    }

    pub fn is_named(&self, name: &str) -> bool {
        self.id == NAMED && self.named().is_some_and(|n| n.0.eq_ignore_ascii_case(name))
    }
}

impl Id3v2 {
    /// Replaces the comments (`COMM`) or lyrics (`USLT`) without a description. Those with
    /// one belong to other programs, such as the volume data of iTunes.
    pub fn set_plain(&mut self, id: [u8; 4], values: &[String]) {
        let plain = |f: &Frame| f.id == id && is_plain(f);
        let place = self.frames.iter().position(plain);
        let old: Vec<Vec<u8>> = {
            let old = self.frames.iter().filter(|f| plain(f));
            old.map(|f| f.data[..4].to_vec()).collect()
        };
        self.frames.retain(|f| !plain(f));
        let place = place.unwrap_or(self.frames.len());
        let new = values.iter().enumerate().map(|(i, text)| {
            let head = old.get(i);
            let encoded = encode(text, self.header[0], head.map(|h| h[0]));
            let mut data = vec![encoded[0]];
            data.extend(head.map_or(&b"eng"[..], |h| &h[1..]));
            // empty description, in the same encoding
            data.extend(match encoded[0] {
                1 => &[0xff, 0xfe, 0, 0][..],
                _ => &[0][..],
            });
            data.extend(&encoded[1..]);
            Frame {
                id,
                flags: [0, 0],
                data,
            }
        });
        let new: Vec<_> = new.collect();
        self.frames.splice(place..place, new);
    }

    /// v2.3 has three frames for a point in time, v2.4 one.
    pub fn set_date(&mut self, date: Option<&str>) {
        let new: Vec<([u8; 4], String)> = match date {
            None => Vec::new(),
            Some(d) if self.header[0] >= 4 => vec![(*b"TDRC", d.to_owned())],
            Some(d) => {
                // 2021-05-17T20:15 becomes 2021, 1705 and 2015
                let digits = |at: std::ops::Range<usize>| {
                    d.get(at)
                        .filter(|t| t.len() == 2 && t.bytes().all(|b| b.is_ascii_digit()))
                };
                let mut out = vec![(*b"TYER", d.get(..4).unwrap_or(d).to_owned())];
                if let (Some(month), Some(day)) = (digits(5..7), digits(8..10)) {
                    out.push((*b"TDAT", format!("{day}{month}")));
                    if let (Some(hour), Some(minute)) = (digits(11..13), digits(14..16)) {
                        out.push((*b"TIME", format!("{hour}{minute}")));
                    }
                }
                out
            }
        };
        for id in DATES {
            let value = new.iter().find(|(i, _)| *i == id);
            self.set_text(id, value.map(|(_, v)| v.clone()).as_slice());
        }
    }

    /// `tag` is the whole area.
    pub fn parse(tag: &[u8]) -> Result<Self, String> {
        let header = [tag[3], tag[4], tag[5]];
        let [version, _, flags] = header;
        // unsynchronisation of single frames (v2.4) does not matter, they are copied
        let refused = match version {
            2 => flags & 0x40,
            3 => flags & 0x40,
            4 => flags & 0x50,
            v => return Err(t!("ID3v2.{} tags cannot be changed yet", v)),
        };
        if refused != 0 {
            return Err(t!(
                "this kind of ID3v2 tag (extended or compressed) cannot be changed yet"
            )
            .to_owned());
        }
        let plain = version == 4 || flags & 0x80 == 0;
        let body = match plain {
            true => tag[HEADER..].to_vec(),
            false => synchronise(&tag[HEADER..]),
        };
        let sizes = if version == 4 {
            &[true, false][..]
        } else {
            &[false][..]
        };
        for &syncsafe in sizes {
            let frames = match version {
                2 => old_frames(&body),
                _ => frames(&body, syncsafe),
            };
            let Some(frames) = frames else { continue };
            let new = Self {
                header,
                syncsafe,
                frames,
                area: tag.len(),
            };
            // nothing may get lost when it is written again
            if plain || new.to_bytes()? == tag {
                return Ok(new);
            }
        }
        Err(t!("damaged ID3v2 tag").to_owned())
    }

    /// Replaces all frames `id` with one, at the place of the first. No values
    /// remove the frame.
    pub fn set_text(&mut self, id: [u8; 4], values: &[String]) {
        let place = self.frames.iter().position(|f| f.id == id);
        // the encoding stays, so that undoing restores the same bytes
        let encoding = place.and_then(|i| self.frames[i].data.first().copied());
        self.frames.retain(|f| f.id != id);
        if values.is_empty() {
            return;
        }
        let frame = Frame {
            id,
            flags: [0, 0],
            data: encode(&values.join("\0"), self.header[0], encoding),
        };
        self.frames
            .insert(place.unwrap_or(self.frames.len()), frame);
    }

    /// Replaces all frames `id`, at the place of the first.
    pub fn set_frames(&mut self, id: [u8; 4], frames: Vec<([u8; 2], Vec<u8>)>) {
        let place = self.frames.iter().position(|f| f.id == id);
        self.frames.retain(|f| f.id != id);
        let place = place.unwrap_or(self.frames.len());
        let frames = frames.into_iter();
        let frames = frames.map(|(flags, data)| Frame { id, flags, data });
        self.frames.splice(place..place, frames);
    }

    /// Sets the size of the tag, or drops a lot of unused space.
    pub fn fit(&mut self, area: Option<usize>) {
        let used = self.frames.iter().map(|f| HEADER + f.data.len());
        let used = HEADER + used.sum::<usize>();
        self.area = match area {
            Some(a) => a,
            None if self.area > used + LARGE => 0,
            None => self.area,
        };
    }

    /// Keeps the old size if the frames fit. A tag without frames vanishes.
    pub fn to_bytes(&self) -> Result<Vec<u8>, String> {
        if self.frames.is_empty() {
            return Ok(Vec::new());
        }
        let too_large = || t!("the ID3v2 tag would become too large").to_owned();
        let mut body = Vec::with_capacity(self.area);
        for f in &self.frames {
            write_frame(&mut body, f, self.version(), self.syncsafe)?;
        }
        if self.unsynchronised() {
            body = unsynchronise(&body);
        }
        let size = if HEADER + body.len() <= self.area {
            self.area - HEADER
        } else {
            body.len() + PADDING
        };
        body.resize(size, 0);
        let mut out = b"ID3".to_vec();
        out.extend(self.header);
        out.extend(to_syncsafe(size).ok_or_else(too_large)?);
        out.extend(body);
        Ok(out)
    }

    /// What no text frame holds: name, and the value or the size of the data.
    pub fn programs(&self) -> Vec<(String, String)> {
        let text = |b: &[u8]| String::from_utf8_lossy(b).trim_end_matches('\0').to_owned();
        let named = self.frames.iter().filter_map(|f| {
            let mut parts = f.data.split(|b| *b == 0);
            let size = || t!("{} bytes", f.data.len());
            let id = || text(&f.id);
            Some(match &f.id {
                b"PRIV" => (text(parts.next()?), size()),
                // encoding, MIME type, file name, description
                b"GEOB" => (text(parts.nth(3)?), size()),
                b"MCDI" => (id(), size()),
                b"UFID" if !f.is_recording() && f.entry().is_none() => {
                    (text(parts.next()?), size())
                }
                // whose, channel, and 512ths of a decibel
                b"RVA2" => {
                    let whose = parts.next()?;
                    let data = f.data.get(whose.len() + 1..)?;
                    let by = i16::from_be_bytes([*data.get(1)?, *data.get(2)?]);
                    (
                        format!("RVA2 ({})", text(whose)),
                        format!("{:+.2} dB", f32::from(by) / 512.0),
                    )
                }
                // the common tag view has these as well
                b"COMM" | b"USLT" | b"POPM" => return None,
                _ => f.field()?,
            })
        });
        named.collect()
    }

    pub fn without(&self, ids: &[[u8; 4]]) -> Vec<&Frame> {
        self.frames
            .iter()
            .filter(|f| !ids.contains(&f.id) || (DESCRIBED.contains(&f.id) && !is_plain(f)))
            .collect()
    }
}

/// Text with a name.
pub const NAMED: [u8; 4] = *b"TXXX";

/// Lists of people, in v2.4 and before.
const PEOPLE: [[u8; 4]; 2] = [*b"TIPL", *b"IPLS"];

/// An address on the internet has no encoding in ID3v2.
fn address(text: &str) -> Result<Vec<u8>, String> {
    let bytes = text
        .chars()
        .map(|c| u8::try_from(c).ok().filter(|b| *b >= b' '));
    bytes
        .collect::<Option<_>>()
        .ok_or_else(|| t!("“{}” is no address that an MP3 file can hold", text))
}

/// The data of an entry with a new value.
fn changed(
    kind: Entry,
    name: &str,
    value: &str,
    old: Option<&Frame>,
    version: u8,
) -> Result<Vec<u8>, String> {
    let old = old.map(|f| f.data.as_slice());
    // several texts in the same encoding
    let texts = |parts: &[&str], wanted: Option<u8>| -> (u8, Vec<u8>) {
        let encoding = encode(&parts.concat(), version, wanted)[0];
        let mut out = Vec::new();
        for (i, part) in parts.iter().enumerate() {
            if i > 0 {
                out.extend(if encoding == 1 { &[0, 0][..] } else { &[0] });
            }
            out.extend(&encode(part, version, Some(encoding))[1..]);
        }
        (encoding, out)
    };
    let encoding = old.and_then(|d| d.first().copied());
    let language = old.and_then(|d| d.get(1..4)).unwrap_or(b"eng");
    let number = |most: u64| {
        let n = value.parse::<u64>().ok().filter(|n| *n <= most);
        let n = n.filter(|n| n.to_string() == value);
        n.ok_or_else(|| t!("“{}” should be a whole number up to {}", value, most))
    };
    Ok(match kind {
        Entry::Comment | Entry::Lyrics => {
            let (encoding, text) = texts(&[name, value], encoding);
            [&[encoding], language, &text].concat()
        }
        Entry::Terms => {
            let (encoding, text) = texts(&[value], encoding);
            [&[encoding], language, &text].concat()
        }
        Entry::Link => {
            let old = old.and_then(|d| {
                let data = d.to_vec();
                let id = *kind.frame();
                let flags = [0, 0];
                let at = Frame { id, flags, data }.address()?.0;
                d.get(..at)
            });
            let head = old.map_or_else(
                || {
                    let (encoding, text) = texts(&[name, ""], None);
                    [&[encoding][..], &text].concat()
                },
                <[u8]>::to_vec,
            );
            [head, address(value)?].concat()
        }
        Entry::Id => {
            if !value.bytes().all(|b| b.is_ascii_graphic()) || value.len() > 64 {
                return Err(t!("“{}” is no ID that an MP3 file can hold", value));
            }
            [&address(name)?, &[0][..], value.as_bytes()].concat()
        }
        Entry::Rating => {
            let n = u8::try_from(number(255)?).unwrap_or(u8::MAX);
            if n == 0 {
                return Err(t!("without stars, the rating has to be empty").to_owned());
            }
            let at = |d: &[u8]| d.iter().position(|b| *b == 0);
            match old.and_then(|d| Some((d, at(d)?))) {
                Some((d, at)) => {
                    let mut d = d.to_vec();
                    d[at + 1] = n;
                    d
                }
                // never played
                None => [&address(name)?, &[0, n, 0, 0, 0, 0][..]].concat(),
            }
        }
        Entry::Counter => {
            let n = number(u64::MAX)?.to_be_bytes();
            let used = 8 - n.iter().take_while(|b| **b == 0).count();
            let size = used.max(old.map_or(4, <[u8]>::len)).clamp(4, 8);
            n[8 - size..].to_vec()
        }
    })
}

/// Whose ID it is, in a UFID frame.
const MUSICBRAINZ: &[u8] = b"http://musicbrainz.org\0";

/// Frames for a point in time.
pub const DATES: [[u8; 4]; 4] = [*b"TYER", *b"TDAT", *b"TIME", *b"TDRC"];

/// Frames with a language and a description.
const DESCRIBED: [[u8; 4]; 2] = [*b"COMM", *b"USLT"];

/// Whether one of them has no description.
fn is_plain(f: &Frame) -> bool {
    DESCRIBED.contains(&f.id)
        && match f.data.first() {
            Some(1) => matches!(
                f.data.get(4..8),
                Some([0xff, 0xfe, 0, 0] | [0xfe, 0xff, 0, 0])
            ),
            Some(2) => f.data.get(4..6) == Some(&[0, 0]),
            Some(_) => f.data.get(4) == Some(&0),
            None => false,
        }
}

pub(super) fn write_frame(
    out: &mut Vec<u8>,
    f: &Frame,
    version: u8,
    syncsafe: bool,
) -> Result<(), String> {
    let too_large = || t!("the ID3v2 tag would become too large").to_owned();
    let size = f.data.len();
    let plain = u32::try_from(size).map_err(|_| too_large())?.to_be_bytes();
    if version == 2 {
        out.extend(&f.id[..3]);
        out.extend(&plain[1..]);
        out.extend(&f.data);
        return (size < 1 << 24).then_some(()).ok_or_else(too_large);
    }
    out.extend(f.id);
    out.extend(match syncsafe {
        true => to_syncsafe(size).ok_or_else(too_large)?,
        false => plain,
    });
    out.extend(f.flags);
    out.extend(&f.data);
    Ok(())
}

/// Frames of v2.2, whose names have three letters; here with a zero behind them.
fn old_frames(mut body: &[u8]) -> Option<Vec<Frame>> {
    let mut out = Vec::new();
    while body.first().is_some_and(|b| *b != 0) {
        let [a, b, c, x, y, z] = *body.first_chunk::<6>()?;
        let good = |c: &u8| c.is_ascii_uppercase() || c.is_ascii_digit();
        if ![a, b, c].iter().all(good) {
            return None;
        }
        let size = u32::from_be_bytes([0, x, y, z]) as usize;
        out.push(Frame {
            id: [a, b, c, 0],
            flags: [0, 0],
            data: body.get(6..6 + size)?.to_vec(),
        });
        body = &body[6 + size..];
    }
    body.iter().all(|b| *b == 0).then_some(out)
}

/// `None` if the bytes do not consist of frames followed by zeros only.
pub(super) fn frames(mut body: &[u8], syncsafe: bool) -> Option<Vec<Frame>> {
    let mut out = Vec::new();
    while body.first().is_some_and(|b| *b != 0) {
        let head = body.get(..HEADER)?;
        let id: [u8; 4] = head[..4].try_into().ok()?;
        if !id
            .iter()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
        {
            return None;
        }
        let size = if syncsafe {
            from_syncsafe(&head[4..8])?
        } else {
            u32::from_be_bytes(head[4..8].try_into().ok()?) as usize
        };
        let data = body.get(HEADER..HEADER.checked_add(size)?)?;
        out.push(Frame {
            id,
            flags: [head[8], head[9]],
            data: data.to_vec(),
        });
        body = &body[HEADER + size..];
    }
    body.iter().all(|b| *b == 0).then_some(out)
}

fn encode(text: &str, version: u8, wanted: Option<u8>) -> Vec<u8> {
    match wanted {
        None if text.is_ascii() => [&[0], text.as_bytes()].concat(),
        Some(0) if text.chars().all(|c| u8::try_from(c).is_ok()) => {
            let bytes = text.chars().filter_map(|c| u8::try_from(c).ok());
            std::iter::once(0).chain(bytes).collect()
        }
        Some(1) => utf16(text),
        _ if version >= 4 => [&[3], text.as_bytes()].concat(),
        // v2.3 knows no UTF-8
        _ => utf16(text),
    }
}

fn utf16(text: &str) -> Vec<u8> {
    let mut out = vec![1, 0xff, 0xfe];
    out.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
    out
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Laid out like a file that Serato and Traktor have worked on: binary data,
    /// several frames with the same name, even a doubled one.
    pub(crate) fn dj_tag(version: u8, padding: usize) -> Vec<u8> {
        let binary: Vec<u8> = (0..70_000u32).map(|i| (i * 31 % 251) as u8).collect();
        let frames: [(&[u8; 4], Vec<u8>); 9] = [
            (b"TIT2", b"\x01\xff\xfeT\0".to_vec()),
            (
                b"GEOB",
                b"\0application/octet-stream\0\0Serato Autotags\0\x01\x01".to_vec(),
            ),
            (b"TCON", b"\x01\xff\xfeA\0c\0i\0d\0".to_vec()),
            (
                b"GEOB",
                b"\0application/octet-stream\0\0Serato Markers_\0\x02\x05".to_vec(),
            ),
            (b"TXXX", b"\0TraktorPeakDB\x000.0".to_vec()),
            (b"PRIV", [&b"TRAKTOR4\0DMRT"[..], &binary].concat()),
            (b"TYER", b"\x002001".to_vec()),
            (b"TYER", b"\x002001".to_vec()),
            (b"APIC", b"\0image/jpeg\0\0\0\xff\xd8\xff".to_vec()),
        ];
        let tag = Id3v2 {
            header: [version, 0, 0],
            syncsafe: version == 4,
            frames: frames
                .into_iter()
                .map(|(id, data)| Frame {
                    id: *id,
                    flags: [0, 0],
                    data,
                })
                .collect(),
            area: 0,
        };
        let mut bytes = tag.to_bytes().unwrap();
        bytes.truncate(bytes.len() - PADDING);
        bytes.resize(bytes.len() + padding, 0);
        let size = to_syncsafe(bytes.len() - HEADER).unwrap();
        bytes[6..10].copy_from_slice(&size);
        bytes
    }

    #[test]
    fn untouched_tags_survive_byte_for_byte() {
        for version in [3, 4] {
            let bytes = dj_tag(version, 500);
            let tag = Id3v2::parse(&bytes).unwrap();
            assert_eq!(tag.frames.len(), 9);
            assert!(tag.to_bytes().unwrap() == bytes);
        }
    }

    #[test]
    fn only_the_wanted_frame_changes() {
        for (version, padding) in [(3, 0), (3, 900), (4, 0), (4, 900)] {
            let bytes = dj_tag(version, padding);
            let old = Id3v2::parse(&bytes).unwrap();
            let mut tag = old.clone();
            tag.set_text(*b"TCON", &["Drum & Bass – Größe".into()]);
            let written = tag.to_bytes().unwrap();
            let new = Id3v2::parse(&written).unwrap();
            assert_eq!(new.without(&[*b"TCON"]), old.without(&[*b"TCON"]));
            assert_eq!(new.frames[2].id, *b"TCON");
            assert_ne!(new.frames[2], old.frames[2]);
            // with enough padding the audio data stays where it is
            assert_eq!(written.len() == bytes.len(), padding > 0);
            if padding > 0 {
                tag.set_text(*b"TCON", &["Acid".into()]);
                assert!(tag.to_bytes().unwrap() == bytes);
            }
        }
    }

    #[test]
    fn plain_sizes_in_v24_are_recognised_and_kept() {
        let mut tag = Id3v2::parse(&dj_tag(4, 100)).unwrap();
        tag.syncsafe = false;
        let bytes = tag.to_bytes().unwrap();
        let again = Id3v2::parse(&bytes).unwrap();
        assert!(!again.syncsafe);
        assert!(again.to_bytes().unwrap() == bytes);
    }

    #[test]
    fn every_encoding_survives_a_round_trip() {
        let latin1 = b"\0M\xfcde".to_vec();
        let frames: [&[u8]; 4] = [
            &latin1,
            b"\x01\xff\xfeM\0\xfc\0d\0e\0",
            b"\x03M\xc3\xbcde",
            b"\0Mude",
        ];
        for data in frames {
            let mut tag = Id3v2::new();
            tag.header[0] = 4;
            tag.frames.push(Frame {
                id: *b"TPE1",
                flags: [0, 0],
                data: data.to_vec(),
            });
            let old = tag.text(*b"TPE1").unwrap();
            tag.set_text(*b"TPE1", &["Other".into()]);
            tag.set_text(*b"TPE1", &[old]);
            assert_eq!(tag.frames[0].data, data);
        }
    }

    #[test]
    fn unsynchronised_tags() {
        let mut tag = Id3v2::parse(&dj_tag(3, 0)).unwrap();
        tag.header[2] = 0x80;
        tag.frames[0].data = b"\0\xff".to_vec();
        let bytes = tag.to_bytes().unwrap();
        let again = Id3v2::parse(&bytes).unwrap();
        assert_eq!(again.frames, tag.frames);
        assert!(again.to_bytes().unwrap() == bytes);
        // the audio must not begin within the tag
        let sync = |b: &[u8]| b.windows(2).any(|w| w[0] == 0xff && w[1] >= 0xe0);
        assert!(sync(&tag.frames[8].data) || sync(&tag.frames[5].data) || !sync(&bytes));
        assert!(!sync(&bytes[HEADER..]));
        // zeros missing where they should be
        let mut bad = bytes.clone();
        bad[5] = 0;
        assert!(Id3v2::parse(&bad).is_err());
    }

    #[test]
    fn doubtful_tags_are_refused() {
        let good = dj_tag(3, 100);
        for (at, value) in [(3, 5), (3, 2), (5, 0x40), (10, b'x'), (15, 0xff)] {
            let mut bad = good.clone();
            bad[at] = value;
            assert!(Id3v2::parse(&bad).is_err(), "{at}");
        }
        let mut garbage = good.clone();
        *garbage.last_mut().unwrap() = 1; // something after the padding
        assert!(Id3v2::parse(&garbage).is_err());
        assert!(area(b"ID3\x03\0\0\0\0\x80\0").is_err());
        assert_eq!(area(b"\xff\xfb"), Ok(None));
    }
}
