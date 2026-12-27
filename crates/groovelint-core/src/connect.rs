//! Other programs that use the same music: media servers, players and Lidarr.

use crate::t;
use serde::{Deserialize, Serialize};
use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    #[default]
    Plex,
    Jellyfin,
    Emby,
    /// Navidrome, Gonic, Airsonic and others with the API of Subsonic.
    Subsonic,
    Lidarr,
    MusicAssistant,
    Lyrion,
    Kodi,
    Mpd,
    /// Any address that takes JSON.
    Webhook,
}

impl Kind {
    pub const ALL: [Self; 10] = [
        Self::Plex,
        Self::Jellyfin,
        Self::Emby,
        Self::Subsonic,
        Self::Lidarr,
        Self::MusicAssistant,
        Self::Lyrion,
        Self::Kodi,
        Self::Mpd,
        Self::Webhook,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::Plex => "plex",
            Self::Jellyfin => "jellyfin",
            Self::Emby => "emby",
            Self::Subsonic => "subsonic",
            Self::Lidarr => "lidarr",
            Self::MusicAssistant => "music_assistant",
            Self::Lyrion => "lyrion",
            Self::Kodi => "kodi",
            Self::Mpd => "mpd",
            Self::Webhook => "webhook",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.id() == id)
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Plex => "Plex",
            Self::Jellyfin => "Jellyfin",
            Self::Emby => "Emby",
            Self::Subsonic => "Navidrome",
            Self::Lidarr => "Lidarr",
            Self::MusicAssistant => "Music Assistant",
            Self::Lyrion => "Lyrion Music Server",
            Self::Kodi => "Kodi",
            Self::Mpd => "MPD",
            Self::Webhook => "Webhook",
        }
    }

    /// Its usual address.
    pub fn example(self) -> &'static str {
        match self {
            Self::Plex => "http://plex:32400",
            Self::Jellyfin => "http://jellyfin:8096",
            Self::Emby => "http://emby:8096",
            Self::Subsonic => "http://navidrome:4533",
            Self::Lidarr => "http://lidarr:8686",
            Self::MusicAssistant => "http://music-assistant:8095",
            Self::Lyrion => "http://lyrion:9000",
            Self::Kodi => "http://kodi:8080",
            Self::Mpd => "mpd:6600",
            Self::Webhook => "http://example:1234/hook",
        }
    }

    /// The page that shows or makes its keys, or its users.
    pub fn key_page(self) -> Option<&'static str> {
        match self {
            Self::Jellyfin => Some("/web/#/dashboard/keys"),
            Self::Emby => Some("/web/index.html#!/apikeys"),
            Self::Lidarr => Some("/settings/general"),
            Self::MusicAssistant => Some("/#/settings/profile"),
            _ => None,
        }
    }

    /// Can look at single folders instead of everything.
    pub fn takes_folders(self) -> bool {
        !matches!(
            self,
            Self::Subsonic | Self::MusicAssistant | Self::Lyrion | Self::Mpd
        )
    }

    pub fn needs_user(self) -> bool {
        self == Self::Subsonic
    }

    pub fn needs_secret(self) -> bool {
        !matches!(self, Self::Lyrion | Self::Kodi | Self::Mpd | Self::Webhook)
    }
}

/// The same folder has another name in another container.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Folder {
    pub here: String,
    pub there: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Program {
    pub name: String,
    pub kind: Kind,
    pub url: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub user: String,
    /// Token, API key or password.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub secret: String,
    /// Empty: it looks at everything.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub folders: Vec<Folder>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Connect {
    /// Who knows it may ask for a scan at `/hook/KEY`; empty: nobody.
    pub key: String,
    /// So long nothing may have changed before others are told.
    pub wait_seconds: u32,
    /// Another program knows where the files in these folders are, so they stay there.
    pub fixed: Vec<String>,
    pub program: Vec<Program>,
}

impl Default for Connect {
    fn default() -> Self {
        Self {
            key: String::new(),
            wait_seconds: 60,
            fixed: Vec::new(),
            program: Vec::new(),
        }
    }
}

/// Neither relative nor with `..`; the other program may run on Windows.
fn is_absolute(path: &str) -> bool {
    let mut parts = Path::new(path).components();
    path.starts_with('/') && !parts.any(|c| c == Component::ParentDir)
}

impl Program {
    /// Its names for folders. `None`: it should look at everything.
    /// Folders that it does not have are left out.
    pub fn translate<'a>(
        &self,
        folders: impl IntoIterator<Item = &'a Path>,
    ) -> Option<Vec<String>> {
        if self.folders.is_empty() || !self.kind.takes_folders() {
            return None;
        }
        let one = |folder: &Path| there(&self.folders, folder);
        let mut out: Vec<String> = folders.into_iter().filter_map(one).collect();
        out.sort();
        out.dedup();
        Some(out)
    }

    /// The other way round: a folder of the other program as it is called here.
    pub fn from_there(&self, path: &str) -> Option<PathBuf> {
        here(&self.folders, path)
    }

    pub fn check(&self) -> Result<(), String> {
        if self.name.trim().is_empty() {
            return Err(t!("a program needs a name").to_owned());
        }
        let good = match self.kind {
            Kind::Mpd => !self.url.is_empty() && !self.url.contains(['/', ' ', '\n']),
            _ => crate::notify::is_web(&self.url),
        };
        if !good {
            return Err(match self.kind {
                Kind::Mpd => t!("the address has to look like mpd:6600").to_owned(),
                _ => t!("the address has to begin with https:// or http://").to_owned(),
            });
        }
        if self.kind.needs_user() && self.user.is_empty() {
            return Err(t!("the user is missing").to_owned());
        }
        if self.kind.needs_secret() && self.secret.is_empty() {
            return Err(t!("the key or password is missing").to_owned());
        }
        if [&self.user, &self.secret]
            .iter()
            .any(|s| s.chars().any(char::is_control))
        {
            return Err(t!("the key or password has characters that cannot be right").to_owned());
        }
        check_folders(&self.folders)
    }
}

/// The name of a folder or file for the other program.
pub fn there(folders: &[Folder], path: &Path) -> Option<String> {
    let fits = folders
        .iter()
        .filter_map(|f| Some((f, path.strip_prefix(&f.here).ok()?)));
    let (f, rest) = fits.max_by_key(|(f, _)| f.here.len())?;
    Some(join(&f.there, rest))
}

/// The other way round.
pub fn here(folders: &[Folder], path: &str) -> Option<PathBuf> {
    let clean = |p: &str| p.trim_end_matches(['/', '\\']).to_owned();
    let path = clean(path);
    folders.iter().find_map(|f| {
        let rest = path.strip_prefix(&clean(&f.there))?;
        let inside = rest.is_empty() || rest.starts_with(['/', '\\']);
        let windows = f.there.contains('\\') || f.there.get(1..2) == Some(":");
        let rest = match windows {
            true => rest.replace('\\', "/"),
            // here it can be part of a name
            false => rest.to_owned(),
        };
        inside.then(|| Path::new(&f.here).join(rest.trim_start_matches('/')))
    })
}

pub fn check_folders(folders: &[Folder]) -> Result<(), String> {
    for f in folders {
        if !is_absolute(&f.here) || f.there.trim().is_empty() {
            let wrong = if f.there.trim().is_empty() {
                &f.there
            } else {
                &f.here
            };
            return Err(t!("“{}” is not a whole path, such as /music", wrong));
        }
    }
    Ok(())
}

/// With the separator of the other system.
fn join(there: &str, rest: &Path) -> String {
    let windows = there.contains('\\') || there.get(1..2) == Some(":");
    let sign = if windows { '\\' } else { '/' };
    let mut out = there.trim_end_matches(['/', '\\']).to_owned();
    for part in rest.components() {
        out.push(sign);
        out.push_str(&part.as_os_str().to_string_lossy());
    }
    match out.is_empty() {
        true => sign.to_string(),
        false => out,
    }
}

impl Connect {
    pub fn check(&self) -> Result<(), String> {
        let good = |c: char| c.is_ascii_alphanumeric();
        if !self.key.is_empty() && (self.key.len() < 20 || !self.key.chars().all(good)) {
            return Err(t!(
                "the key for /hook needs at least 20 characters, only letters and digits"
            )
            .to_owned());
        }
        for f in &self.fixed {
            if !is_absolute(f) {
                return Err(t!("“{}” is not a whole path, such as /music", f));
            }
        }
        for (i, p) in self.program.iter().enumerate() {
            p.check().map_err(|e| format!("{:?}: {e}", p.name))?;
            if self.program[..i].iter().any(|o| o.name == p.name) {
                return Err(t!("there are two programs {}", format!("{:?}", p.name)));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn program(folders: &[(&str, &str)]) -> Program {
        let folders = folders.iter().map(|(a, b)| Folder {
            here: (*a).into(),
            there: (*b).into(),
        });
        Program {
            folders: folders.collect(),
            ..Program::default()
        }
    }

    #[test]
    fn names_of_folders() {
        let there = |p: &Program, f: &str| p.translate([Path::new(f)]).unwrap();
        let p = program(&[("/music", "/data/media/"), ("/music/Sets", "M:\\Sets")]);
        assert_eq!(there(&p, "/music/A/B ü"), ["/data/media/A/B ü"]);
        assert_eq!(there(&p, "/music"), ["/data/media"]);
        assert_eq!(there(&p, "/music/Sets/x/y"), ["M:\\Sets\\x\\y"]);
        assert!(there(&p, "/musical/A").is_empty());
        assert_eq!(there(&program(&[("/music", "/")]), "/music/A"), ["/A"]);
        assert_eq!(there(&program(&[("/music", "/")]), "/music"), ["/"]);
        assert_eq!(program(&[]).translate([Path::new("/a")]), None);
        let back = |s: &str| p.from_there(s).map(|p| p.to_string_lossy().into_owned());
        assert_eq!(back("/data/media/A/").as_deref(), Some("/music/A"));
        assert_eq!(back("M:\\Sets\\x").as_deref(), Some("/music/Sets/x"));
        assert_eq!(back("/data/mediathek"), None);
    }

    #[test]
    fn mistakes() {
        let mut c = Connect::default();
        assert!(c.check().is_ok());
        c.key = "short".into();
        assert!(c.check().is_err());
        c.key = "a".repeat(32);
        c.fixed = vec!["Lidarr".into()];
        assert!(c.check().is_err());
        c.fixed = vec!["/music/../etc".into()];
        assert!(c.check().is_err());
        c.fixed = vec!["/music/Lidarr".into()];
        assert!(c.check().is_ok());
        let mut p = program(&[("/music", "/m")]);
        (p.name, p.url) = ("x".into(), "http://plex:32400".into());
        assert!(p.check().is_err(), "no token");
        p.secret = "t".into();
        assert!(p.check().is_ok());
        c.program = vec![p.clone(), p.clone()];
        assert!(c.check().is_err(), "twice");
        p.kind = Kind::Mpd;
        assert!(p.check().is_err());
        p.url = "mpd:6600".into();
        assert!(p.check().is_ok());
    }
}
