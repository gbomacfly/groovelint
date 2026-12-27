//! Merging genres.

use crate::album::key;
use crate::db::File;
use crate::edit::Field;
use crate::journal::{Plan, Values};
use crate::t;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// Between several genres of one track in [`crate::Track::genre`].
pub const SEPARATOR: char = '\0';

pub fn split(genre: Option<&str>) -> impl Iterator<Item = &str> {
    genre
        .into_iter()
        .flat_map(|g| g.split(SEPARATOR))
        .filter(|g| !g.is_empty())
}

/// Number of tracks per genre; the empty name counts tracks without one.
pub fn count(files: &[File], counts: &mut BTreeMap<String, usize>) {
    for f in files {
        let genre = f.track.as_ref().ok().and_then(|t| t.genre.as_deref());
        let mut names: BTreeSet<&str> = split(genre).collect();
        if names.is_empty() && f.track.is_ok() {
            names.insert("");
        }
        for g in names {
            match counts.get_mut(g) {
                Some(n) => *n += 1,
                None => {
                    counts.insert(g.to_owned(), 1);
                }
            }
        }
    }
}

/// The new genres according to `map` (old name to new name). Without `keep_others`,
/// only the new ones remain. `None` if nothing changes.
pub fn merge(
    genres: &[String],
    map: &BTreeMap<String, String>,
    keep_others: bool,
) -> Option<Vec<String>> {
    // the empty name stands for tracks without a genre
    if genres.is_empty() {
        return map.get("").map(|target| vec![target.clone()]);
    }
    if !genres.iter().any(|g| map.contains_key(g)) {
        return None;
    }
    let mut out: Vec<String> = Vec::new();
    for g in genres {
        let new = match map.get(g) {
            Some(target) => target,
            None if keep_others || map.values().any(|t| t == g) => g,
            None => continue,
        };
        if !out.contains(new) {
            out.push(new.clone());
        }
    }
    (out != genres).then_some(out)
}

pub fn plan(
    library: &Path,
    files: &[File],
    folder: &Path,
    map: &BTreeMap<String, String>,
    keep_others: bool,
) -> Vec<Plan> {
    let mut out = Vec::new();
    for f in files.iter().filter(|f| f.path.starts_with(folder)) {
        let Ok(track) = &f.track else { continue };
        let before: Vec<String> = split(track.genre.as_deref()).map(str::to_owned).collect();
        if let Some(after) = merge(&before, map, keep_others) {
            out.push(Plan {
                library: library.to_path_buf(),
                path: f.path.clone(),
                before: Values::Tags([(Field::Genre, before)].into()),
                after: Values::Tags([(Field::Genre, after)].into()),
            });
        }
    }
    out
}

/// Brings a mapping edited by hand into order: chains lead straight to their end, and
/// names that stay the same vanish.
pub fn tidy(map: &BTreeMap<String, String>) -> Result<BTreeMap<String, String>, String> {
    let mut out = BTreeMap::new();
    for (old, first) in map.iter().filter(|(old, new)| old != new) {
        if first.is_empty() || first.chars().any(char::is_control) {
            return Err(t!("“{}” needs a new genre.", old));
        }
        let mut new = first;
        let mut steps = 0;
        while let Some(next) = map.get(new).filter(|next| *next != new) {
            steps += 1;
            if steps > map.len() {
                return Err(t!("“{}” and “{}” lead in a circle.", old, first));
            }
            new = next;
        }
        out.insert(old.clone(), new.clone());
    }
    Ok(out)
}

/// Less frequent spellings of the same genre, with the most frequent one.
pub fn similar(counts: &BTreeMap<String, usize>) -> BTreeMap<String, String> {
    let mut groups: BTreeMap<String, Vec<(&String, usize)>> = BTreeMap::new();
    for (genre, n) in counts.iter().filter(|(g, _)| !g.is_empty()) {
        groups.entry(key(genre)).or_default().push((genre, *n));
    }
    let mut out = BTreeMap::new();
    for group in groups.into_values() {
        // never one with a space around it, that is a mistake however frequent it is
        let rank = |(g, n): &(&String, usize)| (g.trim() == g.as_str(), *n);
        let most = group.iter().map(rank).max();
        let best = group.iter().find(|x| Some(rank(x)) == most);
        if let Some((best, _)) = best {
            let others = group.iter().filter(|(g, _)| g != best);
            out.extend(others.map(|(g, _)| ((*g).clone(), (*best).clone())));
        }
    }
    out
}

/// Adds a merge to the remembered ones. Chains are resolved: if A became B and B
/// now becomes C, then A becomes C as well.
pub fn remember(known: &mut BTreeMap<String, String>, sources: &[String], target: &str) {
    // "no genre" is a gap that was filled, not a rule
    let sources: Vec<String> = sources.iter().filter(|s| !s.is_empty()).cloned().collect();
    known.remove(target);
    for old in known.values_mut() {
        if sources.contains(old) {
            target.clone_into(old);
        }
    }
    for s in sources.iter().filter(|s| *s != target) {
        known.insert(s.clone(), target.to_owned());
    }
}

/// The reverse of [`remember`], for undoing. Later decisions stay.
pub fn forget(known: &mut BTreeMap<String, String>, sources: &[String], target: &str) {
    known.retain(|old, new| !(sources.contains(old) && new == target));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mapping_by_hand() {
        let map = |list: &[(&str, &str)]| -> BTreeMap<String, String> {
            let own = |(a, b): &(&str, &str)| ((*a).to_owned(), (*b).to_owned());
            list.iter().map(own).collect()
        };
        assert_eq!(
            tidy(&map(&[("a", "b"), ("b", "c"), ("c", "c"), ("d", "a")])),
            Ok(map(&[("a", "c"), ("b", "c"), ("d", "c")]))
        );
        assert!(tidy(&map(&[("a", "b"), ("b", "a")])).is_err());
        assert!(tidy(&map(&[("x", "a"), ("a", "b"), ("b", "a")])).is_err());
        assert!(tidy(&map(&[("a", "")])).is_err());

        let counts = [("Hip Hop", 9), ("Hip-Hop", 3), ("hiphop", 1), ("Pop", 2)];
        let counts = counts.map(|(g, n)| (g.to_owned(), n)).into();
        let expected = map(&[("Hip-Hop", "Hip Hop"), ("hiphop", "Hip Hop")]);
        assert_eq!(similar(&counts), expected);
    }

    fn list(genres: &[&str]) -> Vec<String> {
        genres.iter().map(|g| (*g).to_owned()).collect()
    }

    fn map(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        let pairs = pairs.iter();
        pairs.map(|(a, b)| ((*a).into(), (*b).into())).collect()
    }

    #[test]
    fn merging() {
        let m = map(&[("Hip-Hop", "Hip Hop"), ("Rap", "Hip Hop")]);
        let merge = |g: &[&str], keep| merge(&list(g), &m, keep);
        assert_eq!(merge(&["Rap"], true), Some(list(&["Hip Hop"])));
        assert_eq!(merge(&["Rap", "Hip-Hop"], true), Some(list(&["Hip Hop"])));
        assert_eq!(
            merge(&["Pop", "Rap"], true),
            Some(list(&["Pop", "Hip Hop"]))
        );
        assert_eq!(merge(&["Pop", "Rap"], false), Some(list(&["Hip Hop"])));
        assert_eq!(merge(&["Hip Hop"], false), None);
        assert_eq!(merge(&["Pop"], false), None);
        assert_eq!(merge(&[], true), None);
        let fill = map(&[("", "Techno")]);
        assert_eq!(super::merge(&[], &fill, true), Some(list(&["Techno"])));
        assert_eq!(super::merge(&list(&["Pop"]), &fill, true), None);
    }

    #[test]
    fn remembered_chains_and_reversals() {
        let mut known = BTreeMap::new();
        remember(&mut known, &list(&["Rap", "Hip-Hop"]), "Hip Hop");
        remember(&mut known, &list(&["Hip Hop", "Hip-Hop"]), "Urban");
        assert_eq!(
            known,
            map(&[("Rap", "Urban"), ("Hip-Hop", "Urban"), ("Hip Hop", "Urban")])
        );
        // back again: the target must not point anywhere itself
        remember(&mut known, &list(&["Urban"]), "Hip Hop");
        assert_eq!(known["Urban"], "Hip Hop");
        assert_eq!(known["Rap"], "Hip Hop");
        forget(&mut known, &list(&["Rap"]), "Urban"); // points elsewhere by now
        assert_eq!(known["Rap"], "Hip Hop");
        assert!(!known.contains_key("Hip Hop"));
        assert!(known.values().all(|v| !known.contains_key(v)));
    }
}
