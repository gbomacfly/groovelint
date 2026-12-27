//! What Traktor writes into the files themselves: cue points and the beat grid, in a
//! private frame of the ID3v2 tag.
//!
//! The data is a tree of parts, each with a name (written backwards), a length and the
//! number of parts in it. The list of cue points is one of them. Only this list is ever
//! replaced, with the lengths around it and the sum; everything else keeps its bytes. If
//! the sum in a file is not what it should be, the file is left alone: then Traktor does
//! something there that is not known here.

use crate::edit;
use crate::journal::{Plan, Values};
use crate::sound;
use crate::t;
use std::path::Path;

type Result<T> = std::result::Result<T, String>;

pub(crate) const OWNER: &[u8] = b"TRAKTOR4\0";
const HEAD: usize = 12;
/// A list has never been longer.
const MOST_CUES: usize = 1000;
/// Hotcues that a deck can hold.
const HOTCUES: i32 = 8;
/// Everything below that is noise before the music: 1 % of full scale.
const SILENCE: f32 = 0.01;
/// The music has to begin at some time.
const LONGEST_SILENCE: f64 = 120.0;

const LOAD: i32 = 3;
const GRID: i32 = 4;

#[derive(Debug, Clone, PartialEq)]
pub struct Cue {
    pub name: String,
    order: i32,
    pub kind: i32,
    /// In milliseconds.
    pub start: f64,
    length: f64,
    repeats: i32,
    /// From 0; -1: none.
    pub hotcue: i32,
}

fn word(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(
        data.get(at..at.checked_add(4)?)?.try_into().ok()?,
    ))
}

fn long(data: &[u8], at: usize) -> Option<f64> {
    Some(f64::from_le_bytes(
        data.get(at..at.checked_add(8)?)?.try_into().ok()?,
    ))
}

/// Where the parts are that matter, all as places in the data.
struct Tree {
    /// Heads of the parts around the list, the outermost first.
    around: Vec<usize>,
    cues: usize,
    sum: usize,
    bpm: Option<f32>,
    /// Behind the last part; the rest is unused.
    end: usize,
}

/// The end of a part and the parts in it.
fn part(data: &[u8], head: usize, limit: usize) -> Option<(usize, usize)> {
    let length = word(data, head + 4)? as usize;
    let end = head.checked_add(HEAD)?.checked_add(length)?;
    (end <= limit.min(data.len())).then_some((end, word(data, head + 8)? as usize))
}

/// The parts directly inside of one, as name and place.
fn children(data: &[u8], head: usize, limit: usize) -> Option<Vec<([u8; 4], usize)>> {
    let (end, count) = part(data, head, limit)?;
    let mut out = Vec::new();
    let mut at = head + HEAD;
    for _ in 0..count {
        out.push((data.get(at..at + 4)?.try_into().ok()?, at));
        (at, _) = part(data, at, end)?;
    }
    (at == end).then_some(out)
}

impl Tree {
    fn read(data: &[u8]) -> Option<Self> {
        if data.get(..4)? != b"DMRT" {
            return None;
        }
        let (end, _) = part(data, 0, data.len())?;
        let find = |all: &[([u8; 4], usize)], name: &[u8; 4]| {
            all.iter().find(|(n, _)| n == name).map(|(_, at)| *at)
        };
        let top = children(data, 0, end)?;
        let (head, body) = (find(&top, b"RDH ")?, find(&top, b"ATAD")?);
        let sum = find(&children(data, head, end)?, b"SKHC")? + HEAD;
        let parts = children(data, body, end)?;
        let bpm = find(&parts, b"MPBH").and_then(|at| word(data, at + HEAD));
        Some(Self {
            around: vec![0, body],
            cues: find(&parts, b"PEUC")?,
            sum,
            bpm: bpm.map(f32::from_bits),
            end,
        })
    }

    /// All bytes behind the name and length of the whole, without the sum itself.
    fn count(&self, data: &[u8]) -> u32 {
        let add = |s: &[u8]| s.iter().fold(0_u32, |n, b| n.wrapping_add(u32::from(*b)));
        add(&data[8..self.end]).wrapping_sub(add(&data[self.sum..self.sum + 4]))
    }

    fn list<'a>(&self, data: &'a [u8]) -> &'a [u8] {
        let length = word(data, self.cues + 4).unwrap_or(0) as usize;
        &data[self.cues + HEAD..self.cues + HEAD + length]
    }
}

fn checked(data: &[u8]) -> Result<Tree> {
    let tree = Tree::read(data).ok_or_else(|| {
        t!("the data of Traktor in this file is of a kind that is not known").to_owned()
    })?;
    if word(data, tree.sum) != Some(tree.count(data)) {
        return Err(
            t!("the data of Traktor in this file is of a kind that is not known").to_owned(),
        );
    }
    Ok(tree)
}

fn read_cues(list: &[u8]) -> Option<Vec<Cue>> {
    let count = word(list, 0)? as usize;
    let mut out = Vec::new();
    let mut at = 4;
    for _ in 0..count.min(MOST_CUES) {
        // the version of the entry
        if word(list, at)? != 1 {
            return None;
        }
        let letters = word(list, at + 4)? as usize;
        let end = (at + 8).checked_add(letters.checked_mul(2)?)?;
        let name: Vec<u16> = list
            .get(at + 8..end)?
            .as_chunks()
            .0
            .iter()
            .map(|b| u16::from_le_bytes(*b))
            .collect();
        let signed = |at| word(list, at).map(u32::cast_signed);
        out.push(Cue {
            name: String::from_utf16(&name).ok()?,
            order: signed(end)?,
            kind: signed(end + 4)?,
            start: long(list, end + 8)?,
            length: long(list, end + 16)?,
            repeats: signed(end + 24)?,
            hotcue: signed(end + 28)?,
        });
        at = end + 32;
    }
    (at == list.len() && out.len() == count).then_some(out)
}

fn write_cues(cues: &[Cue]) -> Vec<u8> {
    let mut out = (cues.len() as u32).to_le_bytes().to_vec();
    for c in cues {
        let name: Vec<u16> = c.name.encode_utf16().collect();
        out.extend(1_u32.to_le_bytes());
        out.extend((name.len() as u32).to_le_bytes());
        out.extend(name.iter().flat_map(|u| u.to_le_bytes()));
        out.extend(c.order.to_le_bytes());
        out.extend(c.kind.to_le_bytes());
        out.extend(c.start.to_le_bytes());
        out.extend(c.length.to_le_bytes());
        out.extend(c.repeats.to_le_bytes());
        out.extend(c.hotcue.to_le_bytes());
    }
    out
}

/// The list of cue points as it is stored, and the size of all the data.
pub(crate) fn list_of(data: &[u8]) -> Result<(Vec<u8>, usize)> {
    let tree = checked(data)?;
    Ok((tree.list(data).to_vec(), data.len()))
}

/// The same data with another list. The unused rest shrinks or grows, so that it gets the
/// wanted size if that is possible.
pub(crate) fn with_list(data: &[u8], list: &[u8], size: usize) -> Result<Vec<u8>> {
    let tree = checked(data)?;
    let old = tree.list(data).len();
    let from = tree.cues + HEAD;
    let mut out = [&data[..from], list, &data[from + old..tree.end]].concat();
    let grown = |at: usize| word(data, at + 4).unwrap_or(0) as usize - old + list.len();
    for at in tree.around.iter().chain([&tree.cues]) {
        out[at + 4..at + 8].copy_from_slice(&(grown(*at) as u32).to_le_bytes());
    }
    let new = Tree::read(&out).ok_or("the new data of Traktor is damaged")?;
    let sum = new.count(&out).to_le_bytes();
    out[new.sum..new.sum + 4].copy_from_slice(&sum);
    out.resize(size.max(out.len()), 0);
    Ok(out)
}

/// The list with a load marker at this place, in milliseconds.
fn with_load(cues: &[Cue], at: f64) -> Vec<Cue> {
    let mut out: Vec<Cue> = cues.iter().filter(|c| c.kind != LOAD).cloned().collect();
    // Traktor gives a new one the first hotcue that is free
    let free = (0..HOTCUES).find(|n| !out.iter().any(|c| c.hotcue == *n));
    let old = cues.iter().find(|c| c.kind == LOAD);
    out.push(Cue {
        name: old.map_or_else(|| "n.n.".to_owned(), |c| c.name.clone()),
        order: 0,
        kind: LOAD,
        start: at,
        length: 0.0,
        repeats: -1,
        hotcue: old.map_or(free.unwrap_or(-1), |c| c.hotcue),
    });
    out
}

/// The line of the grid that is nearest to `sound`, but not before the file begins.
fn nearest(grid: f64, bpm: f64, sound: f64) -> f64 {
    let beat = 60_000.0 / bpm;
    let first = (-grid / beat).ceil();
    grid + ((sound - grid) / beat).round().max(first) * beat
}

/// When the first tone begins, in milliseconds.
fn first_sound(path: &Path) -> Result<f64> {
    let (mut before, mut found) = (0_u64, None);
    let mut rate = 1.0;
    sound::mono(path, false, |r, samples| {
        rate = f64::from(r);
        found = samples
            .iter()
            .position(|s| s.abs() >= SILENCE)
            .map(|i| before + i as u64);
        before += samples.len() as u64;
        found.is_none() && (before as f64) < rate * LONGEST_SILENCE
    })?;
    let at = found.ok_or_else(|| t!("there is only silence at the beginning").to_owned())?;
    Ok(at as f64 / rate * 1000.0)
}

fn hex(data: &[u8]) -> String {
    data.iter().map(|b| format!("{b:02x}")).collect()
}

pub(crate) fn from_hex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) {
        return None;
    }
    let pairs = text.as_bytes().as_chunks::<2>().0;
    let one = |p: &[u8; 2]| u8::from_str_radix(std::str::from_utf8(p).ok()?, 16).ok();
    pairs.iter().map(one).collect()
}

pub(crate) fn values(list: &[u8], size: usize) -> Values {
    Values::Cues {
        cues: hex(list),
        size,
    }
}

/// Where the load marker is, for showing it.
pub fn load_of(cues: &str) -> Option<f64> {
    let cues = read_cues(&from_hex(cues)?)?;
    cues.iter().find(|c| c.kind == LOAD).map(|c| c.start)
}

/// Sets the load marker on the line of the beat grid that is nearest to the first tone.
/// `None`: there is one already. `replace`: move that one. `no_grid`: without a beat grid, take
/// the first tone itself.
pub fn plan(library: &Path, path: &Path, replace: bool, no_grid: bool) -> Result<Option<Plan>> {
    let file = library.join(path);
    let data = edit::traktor(&file)?
        .ok_or_else(|| t!("Traktor has not written anything into this file").to_owned())?;
    let tree = checked(&data)?;
    let list = tree.list(&data);
    let cues = read_cues(list).ok_or_else(|| {
        t!("the data of Traktor in this file is of a kind that is not known").to_owned()
    })?;
    if !replace && cues.iter().any(|c| c.kind == LOAD) {
        return Ok(None);
    }
    let grid = cues.iter().find(|c| c.kind == GRID).map(|c| c.start);
    let bpm = tree
        .bpm
        .map(f64::from)
        .filter(|b| (20.0..1000.0).contains(b));
    let at = match (grid.filter(|g| g.is_finite()), bpm) {
        (Some(grid), Some(bpm)) => nearest(grid, bpm, first_sound(&file)?),
        _ if no_grid => first_sound(&file)?,
        _ => {
            return Err(t!("there is no beat grid; analyze the track in Traktor first").to_owned())
        }
    };
    let new = write_cues(&with_load(&cues, at));
    if new == list {
        return Ok(None);
    }
    Ok(Some(Plan {
        library: library.to_path_buf(),
        path: path.to_path_buf(),
        before: values(list, data.len()),
        after: values(&new, data.len()),
    }))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn part(name: &[u8; 4], count: u32, data: &[u8]) -> Vec<u8> {
        let length = (data.len() as u32).to_le_bytes();
        [&name[..], &length, &count.to_le_bytes(), data].concat()
    }

    fn cue(kind: i32, start: f64, hotcue: i32) -> Cue {
        Cue {
            name: "AutoGrid".to_owned(),
            order: 0,
            kind,
            start,
            length: 0.0,
            repeats: -1,
            hotcue,
        }
    }

    /// Laid out as Traktor does it, with parts that mean nothing here.
    pub(crate) fn data(cues: &[Cue], bpm: f32, unused: usize) -> Vec<u8> {
        let head = [
            part(b"SKHC", 0, &[0; 4]),
            part(b"DOMF", 0, &[26, 12, 0xea, 7]),
        ];
        let body = [
            part(b"MPBH", 0, &bpm.to_le_bytes()),
            part(b"PEUC", 0, &write_cues(cues)),
            part(b"3NRT", 0, &[0xfe; 5000]),
        ];
        let inner = [
            part(b"RDH ", 2, &head.concat()),
            part(b"ATAD", 3, &body.concat()),
        ];
        let mut out = part(b"DMRT", 2, &inner.concat());
        let tree = Tree::read(&out).unwrap();
        let sum = tree.count(&out).to_le_bytes();
        out[tree.sum..tree.sum + 4].copy_from_slice(&sum);
        out.resize(out.len() + unused, 0);
        out
    }

    pub(crate) fn with_grid(start: f64, bpm: f32) -> Vec<u8> {
        data(&[cue(GRID, start, 0)], bpm, 560)
    }

    #[test]
    fn only_the_list_changes() {
        let old = with_grid(770.0, 133.0);
        let (list, size) = list_of(&old).unwrap();
        let cues = read_cues(&list).unwrap();
        assert_eq!(cues.len(), 1);
        let new = write_cues(&with_load(&cues, 770.0));
        assert_eq!(new.len(), list.len() + 48);
        let changed = with_list(&old, &new, size).unwrap();
        assert_eq!(changed.len(), size, "the unused rest makes room");
        let after = read_cues(&list_of(&changed).unwrap().0).unwrap();
        assert_eq!(after[0], cues[0]);
        assert_eq!(
            (after[1].kind, after[1].start, after[1].hotcue),
            (LOAD, 770.0, 1)
        );
        // and back, byte by byte
        assert_eq!(with_list(&changed, &list, size).unwrap(), old);

        // without any room
        let tight = data(&cues, 133.0, 0);
        let changed = with_list(&tight, &new, tight.len()).unwrap();
        assert_eq!(changed.len(), tight.len() + 48);
        assert_eq!(with_list(&changed, &list, tight.len()).unwrap(), tight);

        // one load marker, wherever it was, with its hotcue
        let again = with_load(&after, 5.0);
        assert_eq!(again.iter().filter(|c| c.kind == LOAD).count(), 1);
        assert_eq!(again[1].hotcue, 1);
        let full: Vec<Cue> = (0..8).map(|n| cue(0, 1.0, n)).collect();
        assert_eq!(with_load(&full, 1.0)[8].hotcue, -1);
    }

    #[test]
    fn damaged_data_is_left_alone() {
        let good = with_grid(770.0, 133.0);
        for at in [0, 5, 9, 16, 30, 60, 100, 700] {
            let mut bad = good.clone();
            bad[at] ^= 1;
            assert!(list_of(&bad).is_err(), "{at}");
        }
        for n in 0..good.len() - 560 {
            assert!(list_of(&good[..n]).is_err(), "{n}");
        }
        assert!(list_of(&[]).is_err() && list_of(&[0xff; 4000]).is_err());
        assert!(read_cues(&[0xff; 40]).is_none() && read_cues(&[]).is_none());
        assert!(from_hex("0é").is_none() && from_hex("123").is_none());
    }

    #[test]
    fn grid() {
        let close = |a: f64, b: f64| (a - b).abs() < 0.001;
        // 120 BPM: a line every 500 ms
        assert!(close(nearest(770.0, 120.0, 777.0), 770.0));
        assert!(close(nearest(770.0, 120.0, 1300.0), 1270.0));
        assert!(close(nearest(5270.0, 120.0, 260.0), 270.0));
        assert!(
            close(nearest(5270.0, 120.0, 0.0), 270.0),
            "not before the file"
        );
    }
}
