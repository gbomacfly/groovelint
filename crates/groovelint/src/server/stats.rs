//! The page with numbers about the collection.

use super::*;
use groovelint_core::album::key;
use groovelint_core::stats::{stats, By, Count, Day, Stats, Sum, Work};

/// What is counted, and by what.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Scope {
    pub library: Option<i64>,
    /// Relative to the music folder, with everything in it.
    pub folder: String,
    pub genre: String,
    pub by: By,
}

impl Scope {
    /// The history and the problems are only known for everything.
    pub fn is_all(&self) -> bool {
        self.library.is_none() && self.folder.is_empty() && self.genre.is_empty()
    }
}

pub struct All {
    pub stats: Stats,
    /// By their codes; empty if nobody has looked them up.
    pub countries: Vec<Count>,
    pub history: Vec<Day>,
    pub work: Work,
}

pub(super) fn collect(app: &App, scope: &Scope) -> Result<All> {
    let folder = Path::new(scope.folder.trim().trim_matches('/'));
    let mut files = Vec::new();
    let (history, work) = {
        let db = lock(&app.db);
        for l in &app.libraries {
            if scope.library.is_none_or(|id| id == l.id) {
                let found = db.files_below(l.id, folder)?;
                files.extend(found.into_iter().map(|f| (l.id, f)));
            }
        }
        (db.history()?, db.work_done()?)
    };
    let stats = stats(&files, scope.genre.trim(), scope.by);
    // the page works without them
    let known = app.online.countries().unwrap_or_default();
    let mut countries: BTreeMap<String, Sum> = BTreeMap::new();
    let mut seen = std::collections::HashSet::new();
    for (artist, code) in known.into_iter().filter(|(_, code)| !code.is_empty()) {
        let id = key(&artist);
        let Some(s) = stats
            .artist_keys
            .get(&id)
            .filter(|_| seen.insert(id.clone()))
        else {
            continue;
        };
        let sum = countries.entry(code).or_default();
        sum.tracks += s.tracks;
        sum.ms += s.ms;
        sum.bytes += s.bytes;
    }
    let mut countries: Vec<Count> = countries
        .into_iter()
        .map(|(name, sum)| Count {
            name,
            from: None,
            to: None,
            sum,
        })
        .collect();
    countries.sort_by_key(|c| std::cmp::Reverse(scope.by.of(&c.sum)));
    Ok(All {
        stats,
        countries,
        history,
        work,
    })
}

pub(super) async fn page(State(app): State<Arc<App>>, Query(q): Query<Form>) -> Reply {
    let scope = q.scope();
    let page = blocking(move || {
        let view = app.fresh_view()?;
        let all = collect(&app, &scope)?;
        Ok(ui::stats::page(&app, &view, &scope, &all))
    });
    Ok(html(page.await?))
}

/// The same from the form, in which nothing chosen is an empty text.
#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Form {
    library: String,
    folder: String,
    genre: String,
    by: By,
}

impl Form {
    fn scope(self) -> Scope {
        Scope {
            library: self.library.parse().ok(),
            folder: self.folder.trim().trim_matches('/').to_owned(),
            genre: self.genre.trim().to_owned(),
            by: self.by,
        }
    }
}
