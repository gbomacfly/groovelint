//! Short texts and pictures from Wikipedia.

use super::client::{Answer, Client};
use super::musicbrainz::text;
use super::Text;
use serde_json::Value;

/// Only for tests: one server that plays all of Wikimedia.
const TEST_SERVER: &str = "GROOVELINT_TEST_WIKI";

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

    /// The titles of an entry in the wanted language and in English.
    fn titles(&self, item: &str) -> Result<Vec<(String, String)>, String> {
        let server = server("www.wikidata.org");
        let mut languages = vec![self.language.to_owned()];
        if self.language != "en" {
            languages.push("en".to_owned());
        }
        let sites: Vec<String> = languages
            .iter()
            .map(|l| format!("{}wiki", l.replace('-', "_")))
            .collect();
        let url = format!(
            "{server}/w/api.php?action=wbgetentities&format=json&props=sitelinks&ids={item}&sitefilter={}",
            sites.join("%7C")
        );
        let v = self.client.json(&url)?.unwrap_or_default();
        let links = &v["entities"][item]["sitelinks"];
        let all = languages.into_iter().zip(&sites);
        let all = all.map(|(l, s)| (l, text(&links[s.as_str()], "title")));
        Ok(all.filter(|(_, t)| !t.is_empty()).collect())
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
        if !test && !url.starts_with("https://upload.wikimedia.org/") {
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
