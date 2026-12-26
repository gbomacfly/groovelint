//! Smart playlists: the page with rules and what fits, saving, and writing them as files.

use super::playlists::{folder_of, remember, saved, Changes};
use super::*;
use axum::extract::RawQuery;
use groovelint_core::db::{Column, File};
use groovelint_core::export::{smart_files, Kind, Picked};
use groovelint_core::playlist::auto::{Automatic, How, Rule, What};
use groovelint_core::playlist::{self, file_name, Playlist};
use groovelint_core::t;

/// Tracks on the page.
pub const SHOWN: usize = 200;

pub enum Found {
    Wrong(String),
    Files {
        /// The first ones.
        files: Picked,
        total: usize,
        ms: i64,
        bytes: u64,
    },
}

fn length(f: &File) -> i64 {
    f.track.as_ref().map_or(0, |t| t.duration_ms)
}

/// How many tracks the playlists have now, and how long they are.
pub(super) fn counts(app: &App, lists: &[Automatic]) -> Result<Vec<(usize, i64)>> {
    let mut all: Vec<File> = Vec::new();
    if !lists.is_empty() {
        for l in &app.libraries {
            all.extend(lock(&app.db).files(l.id)?);
        }
    }
    let count = |a: &Automatic| {
        let files = a.choose(all.iter().collect(), |f| f, now());
        (files.len(), files.iter().map(|f| length(f)).sum())
    };
    Ok(lists.iter().map(count).collect())
}

fn parse<T: serde::de::DeserializeOwned>(text: Option<&str>) -> Option<T> {
    serde_json::from_value(text?.into()).ok()
}

fn from_form(form: &[(String, String)]) -> Automatic {
    let all = |name: &str| -> Vec<&str> {
        let found = form.iter().filter(|(n, _)| n == name);
        found.map(|(_, v)| v.as_str()).collect()
    };
    let (what, how, value) = (all("field"), all("is"), all("value"));
    let rules = what.iter().zip(&how).zip(&value).filter_map(|((f, i), v)| {
        let is: How = parse(Some(i))?;
        let rule = Rule {
            field: parse::<What>(Some(f))?,
            is,
            value: match is {
                How::Missing => String::new(),
                _ => v.trim().to_owned(),
            },
        };
        // empty lines of the form
        (is == How::Missing || !rule.value.is_empty()).then_some(rule)
    });
    let number = |name: &str| -> u32 {
        let text = field(form, name).unwrap_or_default();
        text.trim().parse().unwrap_or(0)
    };
    Automatic {
        name: field(form, "name").unwrap_or_default().trim().to_owned(),
        any: field(form, "any") == Some("any"),
        sort: parse::<Column>(field(form, "sort")).unwrap_or(Column::Artist),
        descending: field(form, "descending").is_some(),
        random: field(form, "sort") == Some("random"),
        limit: number("limit") as usize,
        minutes: number("minutes"),
        megabytes: number("megabytes"),
        per_artist: number("per_artist") as usize,
        // a link to a new one says nothing about it
        file: field(form, "file").is_some() || field(form, "form").is_none(),
        rules: rules.collect(),
    }
}

/// The page for a new or saved one. With `part`, only what fits.
pub(super) async fn page(State(app): State<Arc<App>>, RawQuery(q): RawQuery) -> Reply {
    let form = fields(&Bytes::from(q.unwrap_or_default()));
    blocking(move || {
        let view = app.fresh_view()?;
        let (list, old) = match field(&form, "edit") {
            Some(name) => {
                let mut all = view.config.playlists.automatic.iter();
                match all.find(|a| a.name == name) {
                    Some(a) => (a.clone(), name),
                    None => return Ok(not_found(t!("There is no such smart playlist."))),
                }
            }
            None => (from_form(&form), field(&form, "old").unwrap_or_default()),
        };
        let found = match list.check_rules() {
            _ if list.rules.is_empty() => None,
            Err(e) => Some(Found::Wrong(e)),
            Ok(()) => {
                let files = smart_files(&list, &lock(&app.db), &app.libraries, now());
                let mut files = files.map_err(anyhow::Error::msg)?;
                let ms = files.iter().map(|(_, f)| length(f)).sum();
                let bytes = files.iter().map(|(_, f)| f.size.max(0) as u64).sum();
                let total = files.len();
                files.truncate(SHOWN);
                Some(Found::Files {
                    files,
                    total,
                    ms,
                    bytes,
                })
            }
        };
        Ok(html(match field(&form, "part") {
            Some(_) => ui::smart::result(&app, &view, found.as_ref()),
            None => ui::smart::page(&app, &view, &list, old, found.as_ref()),
        }))
    })
    .await
}

/// Saves a smart playlist, deletes it, or makes an ordinary one of it.
pub(super) async fn save(State(app): State<Arc<App>>, body: Bytes) -> Reply {
    let form = fields(&body);
    let answer = blocking(move || {
        let old = field(&form, "old").unwrap_or_default().to_owned();
        let new = from_form(&form);
        let action = field(&form, "action").unwrap_or("save");
        let gone = matches!(action, "remove" | "delete");
        app.change_config(|c| {
            let all = &mut c.playlists.automatic;
            let at = all.iter().position(|a| a.name == old);
            match (at, gone) {
                (Some(i), true) => {
                    all.remove(i);
                }
                (Some(i), false) => {
                    all[i] = new.clone();
                    // exports go on with the new name
                    let exports = c.export.iter_mut().filter(|p| p.what.kind == Kind::Smart);
                    for v in exports.flat_map(|p| &mut p.what.values) {
                        if *v == old {
                            v.clone_from(&new.name);
                        }
                    }
                }
                (None, false) => all.push(new.clone()),
                (None, true) => {}
            }
        })?;
        if !old.is_empty() && action == "delete" {
            delete_file(&app, &old)?;
        } else if !old.is_empty() && (gone || !new.file || file_name(&old) != file_name(&new.name))
        {
            release(&app, &old)?;
        }
        app.request(Task::Lists);
        Ok(match gone {
            true => "/playlists".to_owned(),
            false => ui::smart::url(&new.name),
        })
    });
    saved(answer.await)
}

/// The files of a smart playlist, one in each music folder.
fn files_of(app: &App, name: &str) -> Vec<(Library, PathBuf, Playlist)> {
    let config = &app.view().config;
    let Some(path) = config.playlists.place(name) else {
        return Vec::new();
    };
    let libraries = app.libraries.iter();
    let writable = libraries.filter(|l| config.may_write(&l.path));
    let found = writable.filter_map(|l| {
        let list = playlist::read(&l.path, &path).ok()?;
        // never one that somebody else has made
        list.automatic
            .is_some()
            .then(|| (l.clone(), path.clone(), list))
    });
    found.collect()
}

fn delete_file(app: &App, name: &str) -> Result<()> {
    let mut changes = Changes::new();
    for (library, path, _) in files_of(app, name) {
        let old = edit::read_file(&library.path.join(&path)).map_err(anyhow::Error::msg)?;
        changes.add(&library, &path, old.as_deref(), None);
    }
    changes.store(app, &t!("Delete playlist {}", name), true)?;
    Ok(())
}

/// The file of a smart playlist that is no more becomes an ordinary one.
fn release(app: &App, name: &str) -> Result<()> {
    let format = app.view().config.playlists.format;
    for (library, path, mut list) in files_of(app, name) {
        list.automatic = None;
        let written = edit::write_file(&library.path.join(&path), 0, Some(&list.build(format)));
        written.map_err(anyhow::Error::msg)?;
    }
    Ok(())
}

/// Writes the smart playlists whose contents have changed.
pub(super) fn write_all(app: &App, db: &Db) -> Vec<String> {
    let config = match Config::load(&app.config_file) {
        Ok(c) => c,
        Err(_) => return Vec::new(), // already reported
    };
    let lists = &config.playlists;
    if !config.has(Feature::Playlists) || !lists.automatic.iter().any(|a| a.file) {
        return Vec::new();
    }
    let mut errors = Vec::new();
    for l in app.libraries.iter().filter(|l| config.may_write(&l.path)) {
        let files = match db.files(l.id) {
            Ok(f) => f,
            Err(e) => return vec![e.to_string()],
        };
        for a in lists.automatic.iter().filter(|a| a.file) {
            let Some(path) = lists.place(&a.name) else {
                continue;
            };
            let full = l.path.join(&path);
            let (data, n) = a.build(&files, folder_of(&path), lists.format, now());
            let result = edit::read_file(&full).and_then(|old| match old {
                Some(o) if o == data => Ok(()),
                Some(o) if Playlist::parse(&o, lists.format).automatic.is_none() => {
                    Err(t!("there is another playlist with this name, which stays").to_owned())
                }
                None if n == 0 => Ok(()),
                _ => edit::write_file(&full, 0, Some(&data)),
            });
            match result {
                Ok(()) => remember(app, l.id, path),
                Err(e) => errors.push(t!("smart playlist {}: {}", format!("{:?}", a.name), e)),
            }
        }
    }
    errors
}
