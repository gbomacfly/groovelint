//! Tags of FLAC, Ogg Vorbis and Opus files. Programs use different names for the same
//! thing, often several at once ("TRACKTOTAL" and "TOTALTRACKS"), so a change has to
//! cover them all, and undoing needs to know what was there.

use super::{Field, Fields};

/// Name and value as in the file.
pub type Items = Vec<(String, String)>;

/// The names a change of this field touches. Number and total can share one entry.
fn names(field: Field) -> Vec<&'static str> {
    let other = match field {
        Field::TrackNumber => Some(Field::TrackTotal),
        Field::TrackTotal => Some(Field::TrackNumber),
        Field::DiscNumber => Some(Field::DiscTotal),
        Field::DiscTotal => Some(Field::DiscNumber),
        _ => None,
    };
    let other = other.map_or(&[][..], Field::vorbis);
    field.vorbis().iter().chain(other).copied().collect()
}

fn is_one_of(names: &[&str], key: &str) -> bool {
    names.iter().any(|n| n.eq_ignore_ascii_case(key))
}

pub(super) fn touches(field: Field, key: &str) -> bool {
    is_one_of(&names(field), key)
}

/// "3/12" becomes two entries, so that each can change alone.
fn split_total(items: &mut Items, number: Field, total: Field) {
    let mut found = None;
    for (key, value) in items.iter_mut() {
        if is_one_of(number.vorbis(), key) {
            if let Some((n, t)) = value.clone().split_once('/') {
                n.trim().clone_into(value);
                found = Some(t.trim().to_owned()).filter(|t| !t.is_empty());
            }
        }
    }
    if let Some(t) = found {
        if !items.iter().any(|(k, _)| is_one_of(total.vorbis(), k)) {
            items.push((total.vorbis()[0].to_owned(), t));
        }
    }
}

/// How the entries have to look for these values.
pub(super) fn change(mut items: Items, fields: &Fields) -> Items {
    for (field, values) in fields {
        match field {
            Field::TrackNumber | Field::TrackTotal => {
                split_total(&mut items, Field::TrackNumber, Field::TrackTotal);
            }
            Field::DiscNumber | Field::DiscTotal => {
                split_total(&mut items, Field::DiscNumber, Field::DiscTotal);
            }
            _ => {}
        }
        let own = |key: &str| is_one_of(field.vorbis(), key);
        let mut keys: Vec<(String, bool)> = Vec::new();
        for (key, value) in items.iter().filter(|(k, _)| own(k)) {
            if !keys.iter().any(|(k, _)| k.eq_ignore_ascii_case(key)) {
                let year = key.eq_ignore_ascii_case("YEAR") && value.len() == 4;
                keys.push((key.clone(), year));
            }
        }
        let main = field.vorbis()[0];
        if !keys.iter().any(|(k, _)| k.eq_ignore_ascii_case(main)) {
            keys.insert(0, (main.to_owned(), false));
        }
        items.retain(|(k, _)| !own(k));
        for (key, year) in keys {
            for v in values {
                let short = v.get(..4).filter(|_| year);
                items.push((key.clone(), short.unwrap_or(v).to_owned()));
            }
        }
    }
    items
}

#[cfg(test)]
mod tests {
    use super::*;

    fn items(list: &[(&str, &str)]) -> Items {
        let own = |(k, v): &(&str, &str)| ((*k).to_owned(), (*v).to_owned());
        list.iter().map(own).collect()
    }

    #[test]
    fn all_names_follow() {
        let set = |old: &[(&str, &str)], field: Field, new: &str| {
            let values = vec![new.to_owned()];
            let mut out = change(items(old), &[(field, values)].into());
            out.sort();
            out
        };
        assert_eq!(
            set(
                &[("date", "2021-05-17"), ("YEAR", "2021")],
                Field::Date,
                "1999-01-02"
            ),
            items(&[("YEAR", "1999"), ("date", "1999-01-02")])
        );
        assert_eq!(
            set(
                &[("TRACKTOTAL", "12"), ("TOTALTRACKS", "12")],
                Field::TrackTotal,
                "9"
            ),
            items(&[("TOTALTRACKS", "9"), ("TRACKTOTAL", "9")])
        );
        assert_eq!(
            set(&[("TRACKNUMBER", "03/12")], Field::TrackNumber, "5"),
            items(&[("TRACKNUMBER", "5"), ("TRACKTOTAL", "12")])
        );
        assert_eq!(
            set(&[("ORGANIZATION", "X")], Field::Label, "Y"),
            items(&[("LABEL", "Y"), ("ORGANIZATION", "Y")])
        );
    }
}
