//! One search for everything: music, playlists, pages, settings and the guide.

use super::*;
use groovelint_core::search::{simple, Hits, Wanted};

/// Of each kind.
pub const MOST: usize = 12;
/// Longer texts are no search.
const LONGEST: usize = 200;

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct SearchQuery {
    q: String,
}

pub struct Results {
    pub q: String,
    /// `None`: nothing was typed.
    pub music: Option<Hits>,
    /// Name and address.
    pub playlists: Vec<(String, String)>,
    pub pages: Vec<(String, String)>,
    pub chapters: Vec<(&'static str, String)>,
}

pub(super) async fn page(State(app): State<Arc<App>>, Query(s): Query<SearchQuery>) -> Reply {
    blocking(move || {
        let view = app.fresh_view()?;
        let q: String = s.q.trim().chars().take(LONGEST).collect();
        let Some(wanted) = Wanted::new(&q) else {
            let nothing = Results {
                q,
                music: None,
                playlists: Vec::new(),
                pages: Vec::new(),
                chapters: Vec::new(),
            };
            return Ok(html(ui::search::page(&app, &view, &nothing)));
        };
        let music = lock(&app.db).search(&wanted, MOST)?;
        let c = &view.config;
        let mut lists: Vec<(u8, String, String)> = Vec::new();
        if c.has(Feature::Playlists) {
            for (library, path) in playlists::known(&app) {
                let name = playlists::short(&path);
                if let Some(rank) = wanted.rank(&name, &path.to_string_lossy()) {
                    lists.push((rank, name, ui::playlists::url(library, &path, None)));
                }
            }
            lists.sort();
        }
        // people also know a page by what it is good for
        let fits = |(name, beside, _): &(String, String, String)| {
            let known = || wanted.all_in(&simple(beside)).then_some(8);
            wanted.rank(name, "").or_else(known)
        };
        let pages = ui::search::places(c).into_iter();
        let mut pages: Vec<_> = pages.filter_map(|p| Some((fits(&p)?, p))).collect();
        pages.sort_by_key(|(rank, _)| *rank);
        // a chapter whose title fits says more than one that only mentions it
        let mut chapters: Vec<_> = help::chapters()
            .iter()
            .filter_map(|chapter| {
                let rank = match wanted.rank(&chapter.title, "") {
                    Some(r) => r,
                    None if wanted.all_in(chapter.plain()) => 9,
                    None => return None,
                };
                Some((
                    rank,
                    chapter.title.as_str(),
                    format!("/help/{}", chapter.id),
                ))
            })
            .collect();
        chapters.sort_by_key(|(rank, ..)| *rank);
        let results = Results {
            q,
            music: Some(music),
            playlists: lists
                .into_iter()
                .take(MOST)
                .map(|(_, n, u)| (n, u))
                .collect(),
            pages: pages
                .into_iter()
                .take(MOST)
                .map(|(_, (n, _, u))| (n, u))
                .collect(),
            chapters: chapters
                .into_iter()
                .take(MOST)
                .map(|(_, n, u)| (n, u))
                .collect(),
        };
        Ok(html(ui::search::page(&app, &view, &results)))
    })
    .await
}

/// Without tags and in simple letters, for the guide.
pub(super) fn plain(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut tag = false;
    for c in html.chars() {
        match c {
            '<' => tag = true,
            '>' if tag => {
                tag = false;
                out.push(' ');
            }
            c if !tag => out.push(c),
            _ => {}
        }
    }
    simple(&out)
}
