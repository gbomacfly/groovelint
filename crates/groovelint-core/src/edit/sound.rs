//! Whether two files have the same recording, whatever their tags say.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

const BLOCK: usize = 512;
/// Tags at both ends can move the sound by more than the difference in size.
const MARGIN: u64 = 1 << 20;

fn part(file: &mut File, from: u64, length: u64) -> io::Result<Vec<u8>> {
    file.seek(SeekFrom::Start(from))?;
    let mut out = Vec::new();
    file.take(length).read_to_end(&mut out)?;
    Ok(out)
}

/// Looks for pieces of one file in the other. One is enough: Ogg files number their
/// pages anew when the tags grow, so a piece can have such a number in it.
pub fn same_sound(a: &Path, b: &Path) -> io::Result<bool> {
    let (mut a, mut b) = (File::open(a)?, File::open(b)?);
    let (la, lb) = (a.metadata()?.len(), b.metadata()?.len());
    let reach = la.abs_diff(lb) + MARGIN;
    for eighth in [4, 5, 6, 3, 7] {
        let at = la / 8 * eighth;
        let piece = part(&mut a, at, BLOCK as u64)?;
        // too little, or silence
        if piece.len() < BLOCK / 2 || piece.iter().all(|x| *x == piece[0]) {
            continue;
        }
        let from = at.saturating_sub(reach);
        let around = part(&mut b, from, at + reach + BLOCK as u64 - from)?;
        let first = piece[0];
        let found = around
            .windows(piece.len())
            .any(|w| w[0] == first && w == piece);
        if found {
            return Ok(true);
        }
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recordings() {
        let dir = tempfile::tempdir().unwrap();
        let noise = |seed: u32, n: usize| -> Vec<u8> {
            let mut x = seed;
            let mut next = || {
                x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (x >> 24) as u8
            };
            (0..n).map(|_| next()).collect()
        };
        let file = |name: &str, parts: &[&[u8]]| {
            let path = dir.path().join(name);
            std::fs::write(&path, parts.concat()).unwrap();
            path
        };
        let (one, two) = (noise(1, 300_000), noise(2, 300_000));
        let plain = file("a", &[&one]);
        let tagged = file("b", &[&noise(3, 2_000_000), &one, b"TAG"]);
        let other = file("c", &[&two]);
        assert!(same_sound(&plain, &tagged).unwrap());
        assert!(same_sound(&tagged, &plain).unwrap());
        assert!(!same_sound(&plain, &other).unwrap());
    }
}
