//! Who is told about what happens in the background.

use crate::i18n;
use crate::t;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Event {
    /// New files have been sorted without asking.
    Sorted,
    /// Files in an inbox need a decision.
    Unclear,
    /// Something did not work, such as a scan, a change without asking or an export.
    Problem,
    BackupFailed,
}

impl Event {
    pub const ALL: [Self; 4] = [
        Self::Sorted,
        Self::Unclear,
        Self::Problem,
        Self::BackupFailed,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::Sorted => "sorted",
            Self::Unclear => "unclear",
            Self::Problem => "problem",
            Self::BackupFailed => "backup_failed",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Sorted => t!("New files have been sorted"),
            Self::Unclear => t!("Files in an inbox are unclear"),
            Self::Problem => {
                t!("A problem with a scan, an automatic change, an inbox or an export")
            }
            Self::BackupFailed => t!("A backup has failed"),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// The API of Apprise, which knows more than a hundred services.
    #[default]
    Apprise,
    /// Any address that takes JSON, such as a webhook of Home Assistant.
    Webhook,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Target {
    pub name: String,
    pub kind: Kind,
    /// Often holds a secret, so it is never shown as a whole.
    pub url: String,
    /// Addresses for Apprise, if it does not know them by a key. Secrets as well.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub services: Vec<String>,
    pub events: Vec<Event>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Notify {
    /// Of the web UI, for links in messages; empty: no links.
    pub address: String,
    /// Empty: the one of whoever changed something last.
    pub language: String,
    /// What happens in this time becomes one message.
    pub bundle_minutes: u32,
    pub target: Vec<Target>,
}

impl Default for Notify {
    fn default() -> Self {
        Self {
            address: String::new(),
            language: String::new(),
            bundle_minutes: 5,
            target: Vec::new(),
        }
    }
}

pub(crate) fn is_web(url: &str) -> bool {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"));
    let good = |c: char| !c.is_whitespace() && !c.is_control();
    rest.is_some_and(|r| !r.is_empty() && !r.starts_with('/') && r.chars().all(good))
}

impl Target {
    pub fn check(&self) -> Result<(), String> {
        if self.name.trim().is_empty() {
            return Err(t!("a target for notifications needs a name").to_owned());
        }
        if !is_web(&self.url) {
            return Err(t!("the address has to begin with https:// or http://").to_owned());
        }
        Ok(())
    }
}

impl Notify {
    pub fn check(&self) -> Result<(), String> {
        if !self.address.is_empty() && !is_web(&self.address) {
            return Err(t!("the address has to begin with https:// or http://").to_owned());
        }
        for (i, target) in self.target.iter().enumerate() {
            target
                .check()
                .map_err(|e| t!("notifications to {}: {}", format!("{:?}", target.name), e))?;
            if self.target[..i].iter().any(|o| o.name == target.name) {
                return Err(t!(
                    "there are two targets for notifications {}",
                    format!("{:?}", target.name)
                ));
            }
        }
        Ok(())
    }

    pub fn language(&self) -> Option<&'static i18n::Language> {
        i18n::find(&self.language)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses() {
        for good in [
            "http://a",
            "https://a.example/x?y=z",
            "http://10.0.0.1:8000/notify/k",
        ] {
            assert!(is_web(good), "{good}");
        }
        for bad in [
            "",
            "a",
            "ftp://a",
            "http://",
            "http:///x",
            "http://a b",
            "http://a\n",
        ] {
            assert!(!is_web(bad), "{bad:?}");
        }
    }
}
