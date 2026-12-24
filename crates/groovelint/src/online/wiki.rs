//! Short texts and pictures from Wikipedia.

use super::client::{host, Answer, Client};
use super::musicbrainz::text;
use super::Text;
use serde_json::Value;

/// Only for tests: one server that plays all of Wikimedia.
const TEST_SERVER: &str = "GROOVELINT_TEST_WIKI";

/// Tried in this order if there is no article in the wanted language.
const OTHERS: [&str; 12] = [
    "en", "de", "fr", "es", "it", "nl", "pt", "pl", "sv", "ru", "ja", "simple",
];

pub struct Wiki<'a> {
    pub client: &'a Client,
    pub language: &'a str,
}

fn encode(text: &str) -> String {
    let mut out = String::new();
    for b in text.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => out.push(b.into()),
            _ => out += &format!("%{b:02X}"),
        }
    }
    out
}

fn test_server() -> Option<String> {
    std::env::var(TEST_SERVER).ok().filter(|t| !t.is_empty())
}

/// Such as upload.wikimedia.org or thumb.wikimedia.org.
fn of_wikimedia(url: &str) -> bool {
    url.starts_with("https://") && host(url).ends_with(".wikimedia.org")
}

fn server(name: &str) -> String {
    match test_server() {
        Some(test) => format!("{test}/{name}"),
        None => format!("https://{name}"),
    }
}

impl Wiki<'_> {
    fn summary(&self, language: &str, title: &str) -> Result<Option<Value>, String> {
        let title = encode(&title.replace(' ', "_"));
        let server = server(&format!("{language}.wikipedia.org"));
        let url = format!("{server}/api/rest_v1/page/summary/{title}");
        let page = self.client.json(&url)?;
        // lists of pages with the same name say nothing
        Ok(page.filter(|p| p["type"] == "standard" && !text(p, "extract").is_empty()))
    }

    /// The titles of an entry: in the wanted language, in English, then in others. Many
    /// artists only have an article where they come from or are popular.
    fn titles(&self, item: &str) -> Result<Vec<(String, String)>, String> {
        let server = server("www.wikidata.org");
        let url = format!(
            "{server}/w/api.php?action=wbgetentities&format=json&props=sitelinks&ids={item}"
        );
        let v = self.client.json(&url)?.unwrap_or_default();
        Ok(self.order(&v["entities"][item]["sitelinks"]))
    }

    fn order(&self, links: &Value) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = Vec::new();
        for language in [self.language].iter().chain(&OTHERS) {
            let site = format!("{}wiki", language.replace('-', "_"));
            let title = text(&links[site.as_str()], "title");
            if !title.is_empty() && !out.iter().any(|(l, _)| l == language) {
                out.push(((*language).to_owned(), title));
            }
        }
        out
    }

    pub fn about(&self, item: &str) -> Result<Option<Text>, String> {
        for (language, title) in self.titles(item)? {
            if let Some(page) = self.summary(&language, &title)? {
                return Ok(Some(read(&page, language)));
            }
        }
        Ok(None)
    }

    /// Wikipedia calls it "House music" or "Techno"; "House" alone is a building.
    pub fn genre(&self, name: &str) -> Result<Option<Text>, String> {
        for title in [
            format!("{name} music"),
            format!("{name} (music)"),
            name.to_owned(),
        ] {
            // titles begin with a capital letter, the rest is usually small
            let small = title.to_lowercase();
            let mut letters = small.chars();
            let first = letters.next().map(|c| c.to_uppercase().collect::<String>());
            let title = first.unwrap_or_default() + letters.as_str();
            let Some(page) = self.summary("en", &title)? else {
                continue;
            };
            let about = format!("{} {}", text(&page, "description"), text(&page, "extract"));
            if !about.to_lowercase().contains("music") {
                continue;
            }
            let item = text(&page, "wikibase_item");
            if self.language != "en" && item.starts_with('Q') {
                if let Some(t) = self.about(&item)? {
                    return Ok(Some(t));
                }
            }
            return Ok(Some(read(&page, "en".to_owned())));
        }
        Ok(None)
    }

    /// Only from Wikimedia's own servers.
    pub fn picture(&self, url: &str) -> Option<Vec<u8>> {
        let test = test_server().is_some_and(|t| url.starts_with(&t));
        if !test && !of_wikimedia(url) {
            return None;
        }
        match self.client.get(url) {
            Ok(Answer::Data(d)) => groovelint_core::cover::for_tags(&d, Some(640)).ok(),
            _ => None,
        }
    }
}

fn read(page: &Value, language: String) -> Text {
    Text {
        text: text(page, "extract"),
        page: text(&page["content_urls"]["desktop"], "page"),
        title: text(page, "title"),
        language,
        picture: text(&page["thumbnail"], "source"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn languages_in_order() {
        let client = Client::new();
        let order = |language: &str, links: Value| -> Vec<String> {
            let client = &client;
            let all = Wiki { client, language }.order(&links);
            all.into_iter().map(|(l, _)| l).collect()
        };
        let links = json!({"frwiki": {"title": "A"}, "dewiki": {"title": "A"}, "commonswiki": {"title": "Category:A"}});
        assert_eq!(order("en", links.clone()), ["de", "fr"]);
        assert_eq!(order("fr", links), ["fr", "de"]);
        assert!(order("en", json!(null)).is_empty());
    }

    #[test]
    fn pictures_only_from_wikimedia() {
        assert!(of_wikimedia(
            "https://thumb.wikimedia.org/wikipedia/commons/a.jpg?x=1"
        ));
        assert!(of_wikimedia("https://upload.wikimedia.org/a.jpg"));
        for bad in [
            "http://upload.wikimedia.org/a.jpg",
            "https://evil.org/.wikimedia.org/",
            "https://evilwikimedia.org/a.jpg",
            "https://x@evil.org?.wikimedia.org",
            "",
        ] {
            assert!(!of_wikimedia(bad), "{bad}");
        }
    }
}
