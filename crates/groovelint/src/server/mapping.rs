//! The genre mapping: which genre becomes which.

use super::*;
use groovelint_core::t;
use ui::mapping::Draft;

/// Between old and new in the text form. The first one is also used for writing.
pub(super) const ARROWS: [&str; 5] = [" → ", "→", "=>", "\t", "="];

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct MappingQuery {
    /// Fill in similar spellings.
    suggest: Option<String>,
}

pub(super) async fn page(State(app): State<Arc<App>>, Query(q): Query<MappingQuery>) -> Reply {
    let page = blocking(move || {
        let view = app.fresh_view()?;
        let mut draft = Draft::default();
        if q.suggest.is_some() {
            draft.added = ui::mapping::suggestions(&view).into_iter().collect();
        }
        Ok(ui::mapping::page(&app, &view, &draft, None))
    });
    Ok(html(page.await?))
}

/// Genres can begin or end with a space; those that exist are taken as they are.
fn old_name(text: &str, view: &View) -> String {
    let known = view.report.genres.contains_key(text) || view.config.genre_map.contains_key(text);
    match known {
        true => text.to_owned(),
        false => text.trim().to_owned(),
    }
}

/// Adds a pair; the same genre cannot become two different ones.
fn add(map: &mut BTreeMap<String, String>, old: String, new: &str) -> Result<(), String> {
    let new = new.trim();
    if old.is_empty() || new.is_empty() {
        let there = if old.is_empty() { new } else { &old };
        return Err(t!("One of the two genres is missing next to “{}”.", there));
    }
    match map.insert(old.clone(), new.to_owned()) {
        Some(other) if other != new => Err(t!(
            "“{}” cannot become both “{}” and “{}”.",
            old,
            other,
            new
        )),
        _ => Ok(()),
    }
}

/// As in the text field.
pub(super) fn to_text(map: &BTreeMap<String, String>) -> String {
    let lines = map.iter().map(|(old, new)| format!("{old} → {new}\n"));
    lines.collect()
}

pub(super) fn from_text(text: &str, view: &View) -> Result<BTreeMap<String, String>, String> {
    let mut map = BTreeMap::new();
    let lines = text.lines().filter(|l| !l.trim().is_empty());
    for line in lines.filter(|l| !l.starts_with('#')) {
        let pair = ARROWS.iter().find_map(|a| line.split_once(a));
        let (old, new) = pair.ok_or_else(|| t!("There is no arrow in “{}”.", line))?;
        add(&mut map, old_name(old, view), new)?;
    }
    Ok(map)
}

/// The mapping after this form.
fn changed(
    form: &[(String, String)],
    draft: &Draft,
    view: &View,
) -> Result<BTreeMap<String, String>, String> {
    if let Some(text) = &draft.text {
        return genre::tidy(&from_text(text, view)?);
    }
    // what is not in the form has been added meanwhile
    let mut map = view.config.genre_map.clone();
    for (old, new) in &draft.edited {
        match new.trim() {
            "" => drop(map.remove(old)),
            new => drop(map.insert(old.clone(), new.to_owned())),
        }
    }
    if let Some(old) = field(form, "remove") {
        map.remove(old);
    }
    let mut added = BTreeMap::new();
    let filled = |(old, new): &&(String, String)| !(old.trim().is_empty() && new.trim().is_empty());
    for (old, new) in draft.added.iter().filter(filled) {
        add(&mut added, old_name(old, view), new)?;
    }
    map.extend(added);
    genre::tidy(&map)
}

pub(super) async fn save(State(app): State<Arc<App>>, body: Bytes) -> Reply {
    let form = fields(&body);
    let preview = field(&form, "action") == Some("preview");
    if let Some(r) = still_changing(&app).filter(|_| preview) {
        return Ok(r);
    }
    blocking(move || {
        let all = |name: &str| -> Vec<String> {
            let mine = form.iter().filter(|(n, _)| n == name);
            mine.map(|(_, v)| v.clone()).collect()
        };
        let pairs = |old: &str, new: &str| all(old).into_iter().zip(all(new));
        let draft = Draft {
            edited: pairs("old", "new").collect(),
            added: pairs("add_old", "add_new").collect(),
            text: field(&form, "text").map(str::to_owned),
        };
        let view = app.fresh_view()?;
        let map = match changed(&form, &draft, &view) {
            Ok(m) => m,
            Err(e) => {
                let page = ui::mapping::page(&app, &view, &draft, Some(&e));
                return Ok((StatusCode::BAD_REQUEST, html(page)).into_response());
            }
        };
        app.change_config(|c| c.genre_map.clone_from(&map))?;
        if preview {
            return Ok(to_run(plan(
                &app,
                &map,
                true,
                "",
                t!("Genre mapping"),
                &[],
            )?));
        }
        Ok(Redirect::to("/genres/mapping").into_response())
    })
    .await
}
