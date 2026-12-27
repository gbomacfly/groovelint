//! The guide is part of the program, so that every page can show its chapter, also
//! without the internet.

use super::*;
use groovelint_core::t;
use pulldown_cmark::{
    html as markdown, CowStr, Event as Part, HeadingLevel, Options, Parser, Tag, TagEnd,
};
use std::sync::LazyLock;

const REPOSITORY: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/blob/main/");

pub struct Chapter {
    /// The anchor of the English title, the same in all languages.
    pub id: String,
    pub title: String,
    /// Ready for the page.
    pub text: String,
    /// For the search.
    plain: String,
}

impl Chapter {
    pub fn plain(&self) -> &str {
        &self.plain
    }
}

static ENGLISH: LazyLock<Vec<Chapter>> = LazyLock::new(|| {
    let text = include_str!("../../../../docs/GUIDE.md");
    book(text, text)
});
static GERMAN: LazyLock<Vec<Chapter>> = LazyLock::new(|| {
    let text = include_str!("../../../../docs/GUIDE.de.md");
    book(text, include_str!("../../../../docs/GUIDE.md"))
});

pub fn chapters() -> &'static [Chapter] {
    match i18n::current().is_some_and(|l| l.code == "de") {
        true => &GERMAN,
        false => &ENGLISH,
    }
}

/// The chapter for a page, by its address.
pub fn for_page(address: &str) -> &'static str {
    let path = address.split('?').next().unwrap_or_default();
    let mut parts = path.trim_start_matches('/').split('/');
    match (parts.next().unwrap_or_default(), parts.next()) {
        ("library", _) => "library",
        ("statistics", _) => "statistics",
        ("search", _) => "search",
        ("files", _) => "file-browser",
        ("genres", _) => "genres",
        ("filenames", _) => "tags-from-file-names",
        ("match", Some("sound")) | ("sound", _) => "recognize-by-sound",
        ("match", _) => "matching",
        ("covers" | "cover", _) => "covers",
        ("nfo", _) => "nfo-files",
        ("analysis", _) => "bpm-and-key",
        ("duplicates", _) => "duplicates",
        ("quality", _) => "quality",
        ("sort", _) => "sorting-files",
        ("playlists", _) => "playlists",
        ("export", _) => "export",
        ("groups", _) => "action-groups",
        ("inbox", _) => "inbox",
        ("changes", _) => "preview-and-undo",
        ("activity", _) => "activity",
        ("settings", _) => "settings",
        ("setup", _) => "first-steps",
        ("backup", _) => "backup-and-moving-to-another-server",
        ("notify", _) => "notifications",
        ("programs", _) => "other-programs",
        ("prowlarr", _) => "prowlarr",
        ("tdarr", _) => "tdarr",
        ("database", _) => "database",
        ("access" | "login", _) => "login",
        ("api", _) => "api",
        ("ai", _) => "mcp",
        ("look", _) => "language-and-colours",
        _ => "finding-and-fixing-problems",
    }
}

/// The anchor of a heading, as on GitHub.
fn anchor(title: &str) -> String {
    let kept = title.to_lowercase();
    let kept = kept
        .chars()
        .filter(|c| c.is_alphanumeric() || " -_".contains(*c));
    kept.map(|c| if c == ' ' { '-' } else { c }).collect()
}

/// Titles and texts below "## ".
fn split(text: &str) -> Vec<(&str, String)> {
    let mut out: Vec<(&str, String)> = Vec::new();
    let mut code = false;
    for line in text.lines() {
        code ^= line.starts_with("```");
        match line.strip_prefix("## ").filter(|_| !code) {
            Some(title) => out.push((title.trim(), String::new())),
            None => {
                if let Some((_, t)) = out.last_mut() {
                    t.push_str(line);
                    t.push('\n');
                }
            }
        }
    }
    out
}

fn book(text: &str, english: &str) -> Vec<Chapter> {
    let ids: Vec<String> = split(english).iter().map(|c| anchor(c.0)).collect();
    let all: Vec<(&str, String)> = split(text);
    // the table of contents comes before the first chapter, so it is left out
    let own: Vec<String> = all.iter().map(|c| anchor(c.0)).collect();
    // "#lidarr" can be a part of a chapter
    let mut parts: BTreeMap<String, usize> = BTreeMap::new();
    for (i, (_, text)) in all.iter().enumerate() {
        for line in text.lines().filter_map(|l| l.strip_prefix("### ")) {
            parts.entry(anchor(line.trim())).or_insert(i);
        }
    }
    let link = |to: &str| -> String {
        let Some(name) = to.strip_prefix('#') else {
            return match to.split_once("://") {
                Some(_) => to.to_owned(),
                None => match to.strip_prefix("../") {
                    Some(rest) => format!("{REPOSITORY}{rest}"),
                    None => format!("{REPOSITORY}docs/{to}"),
                },
            };
        };
        if let Some(i) = own.iter().position(|o| o == name) {
            return format!("/help/{}", ids[i]);
        }
        match parts.get(name) {
            Some(i) => format!("/help/{}#{name}", ids[*i]),
            None => "/help".to_owned(),
        }
    };
    let render = |text: &str| {
        let options = Options::ENABLE_TABLES | Options::ENABLE_GFM;
        let mut out = String::new();
        let mut heading = false;
        let all: Vec<Part<'_>> = Parser::new_ext(text, options).collect();
        let named = all.iter().enumerate().map(|(i, p)| match p {
            Part::Start(Tag::Heading { level, .. }) => {
                heading = true;
                let title: String = all[i + 1..]
                    .iter()
                    .take_while(|p| !matches!(p, Part::End(TagEnd::Heading(_))))
                    .filter_map(|p| match p {
                        Part::Text(t) | Part::Code(t) => Some(&**t),
                        _ => None,
                    })
                    .collect();
                Part::Start(Tag::Heading {
                    level: (*level).max(HeadingLevel::H3),
                    id: Some(anchor(&title).into()),
                    classes: Vec::new(),
                    attrs: Vec::new(),
                })
            }
            Part::Start(Tag::Link {
                link_type,
                dest_url,
                title,
                id,
            }) => Part::Start(Tag::Link {
                link_type: *link_type,
                dest_url: CowStr::from(link(dest_url)),
                title: title.clone(),
                id: id.clone(),
            }),
            p => p.clone(),
        });
        markdown::push_html(&mut out, named);
        // on a phone, a table may be wider than the page
        out.replace("<table>", "<div class=\"scroll\"><table>")
            .replace("</table>", "</table></div>")
            // so that the keyboard can move what is wider than the page
            .replace("<pre>", "<pre tabindex=\"0\">")
            .replace(
                "<a href=\"http",
                "<a rel=\"noreferrer\" target=\"_blank\" href=\"http",
            )
    };
    let all = all.iter().zip(&ids);
    all.map(|((title, text), id)| {
        let text = render(text);
        Chapter {
            id: id.clone(),
            title: (*title).to_owned(),
            plain: search::plain(&text),
            text,
        }
    })
    .collect()
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct HelpQuery {
    /// Only the chapter, for showing it beside a page.
    part: Option<String>,
}

pub(super) async fn index(State(app): State<Arc<App>>) -> Reply {
    blocking(move || {
        let view = app.fresh_view()?;
        Ok(html(ui::help::index(&app, &view, chapters())))
    })
    .await
}

pub(super) async fn chapter(
    State(app): State<Arc<App>>,
    UrlPath(id): UrlPath<String>,
    Query(q): Query<HelpQuery>,
) -> Reply {
    blocking(move || {
        let all = chapters();
        let Some(at) = all.iter().position(|c| c.id == id) else {
            return Ok(not_found(t!("There is no such chapter.")));
        };
        if q.part.is_some() {
            return Ok(html(ui::help::part(&all[at])));
        }
        let view = app.fresh_view()?;
        Ok(html(ui::help::page(&app, &view, all, at)))
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_page_has_its_chapter_in_every_language() {
        assert_eq!(ENGLISH.len(), GERMAN.len());
        for (e, d) in ENGLISH.iter().zip(GERMAN.iter()) {
            assert_eq!(e.id, d.id);
            assert_eq!(
                e.text.matches("<h3").count(),
                d.text.matches("<h3").count(),
                "{}",
                e.id
            );
        }
        for page in [
            "/",
            "/folder?lib=1",
            "/library/artist?x=y",
            "/files",
            "/search?q=x",
            "/genres/mapping",
            "/filenames",
            "/match",
            "/match/sound",
            "/covers",
            "/cover/edit",
            "/sort",
            "/statistics",
            "/nfo",
            "/playlists/smart",
            "/export/copy",
            "/groups",
            "/inbox/edit",
            "/changes/7?page=2",
            "/activity",
            "/ai",
            "/settings",
            "/setup/music",
            "/backup",
            "/notify",
            "/programs",
            "/prowlarr",
            "/tdarr",
            "/database",
            "/access",
        ] {
            let id = for_page(page);
            assert!(ENGLISH.iter().any(|c| c.id == id), "{page}: {id}");
        }
        assert_eq!(for_page("/tdarr?folder=x"), "tdarr");
        assert_ne!(for_page("/settings"), for_page("/"));
    }

    #[test]
    fn links_stay_inside() {
        for c in ENGLISH.iter().chain(GERMAN.iter()) {
            for to in c.text.split("href=\"").skip(1) {
                let to = to.split('"').next().unwrap();
                assert!(to != "/help", "a link in {} leads nowhere", c.title);
                if let Some(rest) = to.strip_prefix("/help/") {
                    let id = rest.split('#').next().unwrap();
                    assert!(ENGLISH.iter().any(|c| c.id == id), "{to}");
                } else {
                    assert!(to.starts_with("http"), "{to}");
                }
            }
        }
        assert_eq!(
            anchor("What goes to the internet"),
            "what-goes-to-the-internet"
        );
        assert_eq!(anchor("ID3v1 & \"ID3v2\""), "id3v1--id3v2");
    }
}
