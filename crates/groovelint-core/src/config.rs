//! The configuration file `groovelint.toml`. The web UI edits the same file.

use crate::album::{key, Album};
use crate::analysis::Analysis;
use crate::check::{REQUIRED, RULES};
use crate::connect::Connect;
use crate::duplicates::Duplicates;
use crate::edit::id3v1::Sync;
use crate::export::Profile;
use crate::inbox::Inbox;
use crate::matching::Take;
use crate::notify::Notify;
use crate::playlist::auto::Automatic;
use crate::playlist::{file_name, Format};
use crate::prowlarr::Prowlarr;
use crate::quality::Quality;
use crate::sort::Sort;
use crate::steps::Group;
use crate::t;
use crate::tdarr::Tdarr;
use crate::tidy::Tidy;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

/// The format of the file. It only goes up when a key gets another name or meaning;
/// [`Config::parse`] then brings old files up to date. New keys need no new number.
pub const VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    /// See [`VERSION`]. Files from before there was a number are the first format.
    pub version: u32,
    /// Rules that are switched off.
    pub disabled: Vec<String>,
    pub required_tags: Vec<String>,
    /// Require an album artist even if all tracks have the same artist.
    pub always_album_artist: bool,
    /// `track-missing` only if at least this share of the album exists.
    pub min_album_percent: u8,
    /// `cover-small` below this size (shorter side).
    pub min_cover_pixels: u32,
    /// Report titles in capitals or without any (rule `tag-case`).
    pub check_case: bool,
    /// Allowed genres; empty allows all.
    pub genres: Vec<String>,
    /// Merged genres: old name = new name.
    pub genre_map: BTreeMap<String, String>,
    /// Music folders in which files may be changed.
    pub writable: Vec<String>,
    /// Parts of the web UI that are switched off.
    pub features_off: Vec<Feature>,
    /// What happens to ID3v1 with every change of an MP3 file.
    pub id3v1: Sync,
    pub backup: Backup,
    pub sort: Sort,
    pub online: Online,
    pub matching: Take,
    pub playlists: Playlists,
    pub nfo: crate::nfo::Nfo,
    pub export: Vec<Profile>,
    pub action_group: Vec<Group>,
    pub inbox: Vec<Inbox>,
    pub notify: Notify,
    pub connect: Connect,
    pub tdarr: Tdarr,
    pub prowlarr: Prowlarr,
    pub tidy: Tidy,
    pub analysis: Analysis,
    pub duplicates: Duplicates,
    pub quality: Quality,
    /// Colours of the web UI.
    pub look: crate::colors::Look,
    pub ignore: Vec<Ignore>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            version: VERSION,
            disabled: Vec::new(),
            required_tags: REQUIRED.iter().map(|(n, _)| (*n).to_owned()).collect(),
            always_album_artist: false,
            min_album_percent: 50,
            min_cover_pixels: 300,
            check_case: false,
            genres: Vec::new(),
            genre_map: BTreeMap::new(),
            writable: Vec::new(),
            features_off: Vec::new(),
            id3v1: Sync::Off,
            sort: Sort::default(),
            online: Online::default(),
            matching: Take::default(),
            playlists: Playlists::default(),
            nfo: crate::nfo::Nfo::default(),
            export: Vec::new(),
            action_group: Vec::new(),
            inbox: Vec::new(),
            notify: Notify::default(),
            connect: Connect::default(),
            tdarr: Tdarr::default(),
            prowlarr: Prowlarr::default(),
            tidy: Tidy::default(),
            analysis: Analysis::default(),
            duplicates: Duplicates::default(),
            quality: Quality::default(),
            look: crate::colors::Look::default(),
            backup: Backup::default(),
            ignore: Vec::new(),
        }
    }
}

/// What can be switched off. Checking files and undoing changes always work.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Feature {
    Library,
    Statistics,
    Files,
    Listen,
    Genres,
    FileNames,
    Matching,
    Covers,
    Nfo,
    Analysis,
    Duplicates,
    Quality,
    Sort,
    Playlists,
    Export,
    Fixes,
    Actions,
    Inbox,
    Backup,
    Api,
    Mcp,
}

impl Feature {
    pub const ALL: [Self; 21] = [
        Self::Library,
        Self::Statistics,
        Self::Files,
        Self::Listen,
        Self::Genres,
        Self::FileNames,
        Self::Matching,
        Self::Covers,
        Self::Nfo,
        Self::Analysis,
        Self::Duplicates,
        Self::Quality,
        Self::Sort,
        Self::Playlists,
        Self::Export,
        Self::Fixes,
        Self::Actions,
        Self::Inbox,
        Self::Backup,
        Self::Api,
        Self::Mcp,
    ];

    /// As in the configuration.
    pub fn name(self) -> &'static str {
        match self {
            Self::Library => "library",
            Self::Statistics => "statistics",
            Self::Files => "files",
            Self::Listen => "listen",
            Self::Genres => "genres",
            Self::FileNames => "file_names",
            Self::Matching => "matching",
            Self::Covers => "covers",
            Self::Nfo => "nfo",
            Self::Analysis => "analysis",
            Self::Duplicates => "duplicates",
            Self::Quality => "quality",
            Self::Sort => "sort",
            Self::Playlists => "playlists",
            Self::Export => "export",
            Self::Fixes => "fixes",
            Self::Actions => "actions",
            Self::Inbox => "inbox",
            Self::Backup => "backup",
            Self::Api => "api",
            Self::Mcp => "mcp",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Library => t!("Library"),
            Self::Statistics => t!("Statistics"),
            Self::Files => t!("File browser"),
            Self::Listen => t!("Listen"),
            Self::Genres => t!("Genres"),
            Self::FileNames => t!("File names"),
            Self::Matching => t!("Matching"),
            Self::Covers => t!("Covers"),
            Self::Nfo => t!("NFO files"),
            Self::Analysis => t!("BPM and key"),
            Self::Duplicates => t!("Duplicates"),
            Self::Quality => t!("Quality"),
            Self::Sort => t!("Sort"),
            Self::Playlists => t!("Playlists"),
            Self::Export => t!("Export"),
            Self::Fixes => t!("One-click fixes"),
            Self::Actions => t!("Actions"),
            Self::Inbox => t!("Inbox"),
            Self::Backup => t!("Backup"),
            Self::Api => t!("API"),
            Self::Mcp => "MCP",
        }
    }

    pub fn describe(self) -> &'static str {
        match self {
            Self::Library => t!("Pages for artists, albums and genres"),
            Self::Statistics => t!("Numbers and charts about the collection"),
            Self::Files => t!("Browse files and edit their tags"),
            Self::Listen => t!("Play files in the browser"),
            Self::Genres => t!("Merge genres and keep them that way"),
            Self::FileNames => t!("Fill in tags from the names of files and folders"),
            Self::Matching => t!("Compare albums with MusicBrainz and take over its tags"),
            Self::Covers => t!("Choose, embed and save covers"),
            Self::Nfo => t!("Information beside the music for Jellyfin, Emby and Kodi"),
            Self::Quality => {
                t!("Find damaged files, low bitrates, and lossless files made from MP3")
            }
            Self::Duplicates => {
                t!("Find the same recording twice, by its sound, and move it to a trash")
            }
            Self::Analysis => t!("Find tempo and key in the sound and write them for DJ software"),
            Self::Sort => t!("Move files to folders built from their tags"),
            Self::Playlists => t!("Create and repair playlists, also by rules"),
            Self::Export => {
                t!("Lists of your music, and copies for DJ software, cars and USB sticks")
            }
            Self::Fixes => t!("Buttons next to problems that need no decision"),
            Self::Actions => t!("Several steps under one name, for many files"),
            Self::Api => t!("Let scripts and other programs ask for results and start tasks"),
            Self::Mcp => {
                t!("Let assistants such as Claude look at the library and prepare changes")
            }
            Self::Inbox => {
                t!("Notice new files at once; tag and sort what lands in chosen folders")
            }
            Self::Backup => t!("Copies of the database by schedule"),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Every {
    Never,
    #[default]
    Day,
    /// On Sundays.
    Week,
}

/// Backups of the database. Without a folder and remotes, there are none.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Backup {
    pub every: Every,
    /// "03:30", in the time zone of the environment variable TZ.
    pub time: String,
    /// How many backups to keep: the last of each of so many days, weeks, months.
    pub keep_days: u32,
    pub keep_weeks: u32,
    pub keep_months: u32,
    /// Instead of the folder from the environment.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    /// Targets for rclone, such as "nas:backup/groovelint".
    pub remotes: Vec<String>,
}

impl Default for Backup {
    fn default() -> Self {
        Self {
            every: Every::Day,
            time: "03:30".to_owned(),
            keep_days: 7,
            keep_weeks: 4,
            keep_months: 6,
            folder: None,
            remotes: Vec::new(),
        }
    }
}

impl Backup {
    /// Hour and minute.
    pub fn at(&self) -> Option<(i8, i8)> {
        let (h, m) = self.time.split_once(':')?;
        let (h, m) = (h.parse().ok()?, m.parse().ok()?);
        ((0..24).contains(&h) && (0..60).contains(&m)).then_some((h, m))
    }

    fn validate(&self) -> Result<(), String> {
        if self.at().is_none() {
            return Err(t!(
                "backup time {} is not like \"03:30\"",
                format!("{:?}", self.time)
            ));
        }
        if self.folder.as_deref().is_some_and(|f| !f.starts_with('/')) {
            return Err(t!("the backup folder needs a full path").to_owned());
        }
        self.remotes
            .iter()
            .try_for_each(|r| remote_name(r).map(drop))
    }
}

/// Playlists that groovelint writes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Playlists {
    /// For new ones, relative to the music folder.
    pub folder: String,
    pub format: Format,
    pub automatic: Vec<Automatic>,
}

impl Default for Playlists {
    fn default() -> Self {
        Self {
            folder: "Playlists".to_owned(),
            format: Format::M3u8,
            automatic: Vec::new(),
        }
    }
}

impl Playlists {
    /// Where a playlist with this name goes.
    pub fn place(&self, name: &str) -> Option<PathBuf> {
        let name = format!("{}.{}", file_name(name)?, self.format.ending());
        Some(Path::new(&self.folder).join(name))
    }

    fn validate(&self) -> Result<(), String> {
        let inside = |c: std::path::Component<'_>| matches!(c, std::path::Component::Normal(_));
        if !Path::new(&self.folder).components().all(inside) {
            return Err(t!("the folder for playlists is relative to the music folder").to_owned());
        }
        let mut names: Vec<String> = Vec::new();
        for a in &self.automatic {
            a.check()?;
            // there is no place in PLS and XSPF to mark them as automatic
            if a.file && !matches!(self.format, Format::M3u8 | Format::M3u) {
                return Err(t!("smart playlists need the format M3U8 or M3U").to_owned());
            }
            let name = file_name(&a.name).unwrap_or_default().to_lowercase();
            if names.contains(&name) {
                return Err(t!(
                    "there are two smart playlists {}",
                    format!("{:?}", a.name)
                ));
            }
            names.push(name);
        }
        Ok(())
    }
}

/// Where covers can come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CoverSource {
    /// Its Cover Art Archive.
    MusicBrainz,
    Deezer,
    Itunes,
}

impl CoverSource {
    pub const ALL: [Self; 3] = [Self::MusicBrainz, Self::Deezer, Self::Itunes];

    pub fn id(self) -> &'static str {
        match self {
            Self::MusicBrainz => "musicbrainz",
            Self::Deezer => "deezer",
            Self::Itunes => "itunes",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::MusicBrainz => "Cover Art Archive (MusicBrainz)",
            Self::Deezer => "Deezer",
            Self::Itunes => "iTunes (Apple)",
        }
    }
}

/// Information from the internet. Names from the library are sent there, so it is off
/// until somebody switches it on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Online {
    /// Who is asked for covers; nobody at first.
    pub covers: Vec<CoverSource>,
    pub enabled: bool,
    /// Of texts from Wikipedia, such as "de"; English if there is none.
    pub language: String,
    /// Or a mirror of your own.
    pub musicbrainz: String,
    /// After how many days information is asked for again; 0: only by hand.
    pub refresh_days: u32,
    /// Not only when a page is opened, but also in the background.
    pub refresh: bool,
    /// Of AcoustID, which recognizes music by its sound. This one is for the program,
    pub acoustid_key: String,
    /// and this one for the user. Without both, nobody is asked.
    pub acoustid_user: String,
    /// Chosen by hand: name = MusicBrainz ID, empty for "none of them".
    pub artists: BTreeMap<String, String>,
    /// The same for "artist / title".
    pub albums: BTreeMap<String, String>,
}

impl Online {
    pub fn can_listen(&self) -> bool {
        !self.acoustid_key.is_empty() && !self.acoustid_user.is_empty()
    }
}

impl Default for Online {
    fn default() -> Self {
        Self {
            covers: Vec::new(),
            acoustid_key: String::new(),
            acoustid_user: String::new(),
            refresh_days: 30,
            refresh: false,
            enabled: false,
            language: "en".to_owned(),
            musicbrainz: "https://musicbrainz.org".to_owned(),
            artists: BTreeMap::new(),
            albums: BTreeMap::new(),
        }
    }
}

impl Online {
    fn validate(&self) -> Result<(), String> {
        let letters = |c: char| c.is_ascii_lowercase() || c == '-';
        if !(2..=12).contains(&self.language.len()) || !self.language.chars().all(letters) {
            return Err(t!(
                "online language {} is not like \"de\"",
                format!("{:?}", self.language)
            ));
        }
        let server = &self.musicbrainz;
        if !server.starts_with("https://") && !server.starts_with("http://") {
            return Err(t!("the MusicBrainz server needs https:// or http://").to_owned());
        }
        Ok(())
    }
}

/// The name before the colon. Everything else could be an option or a local path.
pub fn remote_name(remote: &str) -> Result<&str, String> {
    let name = remote.split_once(':').map(|(name, _)| name);
    let good = |n: &&str| {
        n.starts_with(|c: char| c.is_ascii_alphanumeric())
            && n.chars()
                .all(|c| c.is_ascii_alphanumeric() || "_-.".contains(c))
    };
    name.filter(good)
        .filter(|_| !remote.chars().any(char::is_control))
        .ok_or_else(|| {
            t!(
                "backup target {} is not like \"name:folder\"",
                format!("{remote:?}")
            )
        })
}

/// An exception. All given conditions must match; at least a folder or an artist
/// is needed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Ignore {
    /// Without a rule, all rules are ignored.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rule: Option<String>,
    /// Relative to the music folder; includes everything below.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    /// Album artist, compared without case and punctuation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub artist: Option<String>,
}

impl Ignore {
    pub fn matches(&self, rule: &str, album: &Album<'_>) -> bool {
        self.rule.as_deref().is_none_or(|r| r == rule)
            && self
                .folder
                .as_deref()
                .is_none_or(|f| album.folder.starts_with(f))
            && self.artist.as_deref().is_none_or(|a| {
                album
                    .artist
                    .as_deref()
                    .is_some_and(|artist| key(artist) == key(a))
            })
    }
}

const HEADER: &str = "\
# groovelint configuration. The web UI rewrites this file, comments get lost.
# Reference: https://github.com/gbomacfly/groovelint#configuration

";

impl Config {
    /// A missing file means defaults.
    pub fn load(file: &Path) -> Result<Self, String> {
        match std::fs::read_to_string(file) {
            Ok(text) => Self::parse(&text).map_err(|e| format!("{}: {e}", file.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(format!("{}: {e}", file.display())),
        }
    }

    pub fn parse(text: &str) -> Result<Self, String> {
        // before anything else: a newer file would only seem to be full of typos
        let table: toml::Table = toml::from_str(text).map_err(|e| e.to_string())?;
        match table.get("version").map(toml::Value::as_integer) {
            None => {}
            Some(Some(v)) if v == i64::from(VERSION) => {}
            Some(Some(v)) if v > i64::from(VERSION) => {
                return Err(t!(
                    "this file has format {}, this groovelint only knows {}: update groovelint",
                    v.to_string(),
                    VERSION
                ))
            }
            Some(_) => return Err(t!("version must be {}", VERSION)),
        }
        let config: Self = toml::from_str(text).map_err(|e| e.to_string())?;
        config.validate()?;
        Ok(config)
    }

    /// Typos must not silently switch a rule off or leave it on.
    pub fn validate(&self) -> Result<(), String> {
        let rule = |name: &String| match RULES.iter().any(|(r, _)| r == name) {
            true => Ok(()),
            false => Err(t!("unknown rule {}", format!("{name:?}"))),
        };
        self.disabled.iter().try_for_each(rule)?;
        self.ignore
            .iter()
            .filter_map(|i| i.rule.as_ref())
            .try_for_each(rule)?;
        if let Some(t) = self
            .required_tags
            .iter()
            .find(|t| !REQUIRED.iter().any(|(r, _)| r == t))
        {
            return Err(t!("unknown tag {} in required_tags", format!("{t:?}")));
        }
        if self.min_album_percent > 100 {
            return Err(t!("min_album_percent must be between 0 and 100").to_owned());
        }
        if let Some(g) = self
            .genre_map
            .values()
            .find(|g| g.is_empty() || self.genre_map.contains_key(*g))
        {
            return Err(t!("genre_map: {} cannot be a target", format!("{g:?}")));
        }
        if self.writable.iter().any(|w| !w.starts_with('/')) {
            return Err(t!("writable needs the full paths of music folders").to_owned());
        }
        self.online.validate()?;
        self.look.validate()?;
        self.playlists.validate()?;
        for (i, p) in self.export.iter().enumerate() {
            p.check()?;
            if self.export[..i].iter().any(|o| o.name == p.name) {
                return Err(t!("every export needs its own name").to_owned());
            }
        }
        self.backup.validate()?;
        self.notify.check()?;
        self.connect.check()?;
        self.tdarr.check_all()?;
        self.prowlarr.check()?;
        self.tidy.check()?;
        self.analysis.check()?;
        self.duplicates.check()?;
        self.quality.check()?;
        for (i, g) in self.action_group.iter().enumerate() {
            if g.name.trim().is_empty() || self.action_group[..i].iter().any(|o| o.name == g.name) {
                return Err(t!("every action group needs its own name").to_owned());
            }
            for step in &g.steps {
                step.check()
                    .map_err(|e| t!("action group {}: {}", format!("{:?}", g.name), e))?;
            }
        }
        for (n, i) in self.inbox.iter().enumerate() {
            i.check()
                .map_err(|e| t!("inbox {}: {}", format!("{:?}", i.folder), e))?;
            let same = |o: &Inbox| Path::new(&o.folder) == Path::new(&i.folder);
            if self.inbox[..n].iter().any(same) {
                return Err(t!("there are two inboxes {}", format!("{:?}", i.folder)));
            }
            if !i.group.is_empty() && !self.action_group.iter().any(|g| g.name == i.group) {
                return Err(t!(
                    "inbox {}: there is no action group {}",
                    format!("{:?}", i.folder),
                    format!("{:?}", i.group)
                ));
            }
        }
        for i in &self.ignore {
            if i.folder.is_none() && i.artist.is_none() {
                return Err(t!("an [[ignore]] entry needs a folder or an artist").to_owned());
            }
            if i.folder.as_deref().is_some_and(|f| f.starts_with('/')) {
                return Err(t!("folder in [[ignore]] is relative to the music folder").to_owned());
            }
        }
        Ok(())
    }

    /// Written to a temporary file first, so a crash never leaves half a file.
    pub fn save(&self, file: &Path) -> Result<(), String> {
        self.validate()?;
        let text = toml::to_string_pretty(self).map_err(|e| e.to_string())?;
        let mut temp = file.as_os_str().to_owned();
        temp.push(".new");
        let temp = PathBuf::from(temp);
        let write = || -> std::io::Result<()> {
            let mut f = std::fs::File::create(&temp)?;
            // as it was; but keys are nobody else's business
            let mut mode = file
                .metadata()
                .map_or(0o644, |m| m.permissions().mode() & 0o777);
            let keys = [&self.online.acoustid_key, &self.online.acoustid_user];
            if keys.iter().any(|k| !k.is_empty())
                || !self.notify.target.is_empty()
                || !self.connect.key.is_empty()
                || !self.tdarr.key.is_empty()
                || !self.prowlarr.key.is_empty()
                || !self.connect.program.is_empty()
            {
                mode &= 0o700;
            }
            f.set_permissions(std::fs::Permissions::from_mode(mode | 0o600))?;
            f.write_all(HEADER.as_bytes())?;
            f.write_all(text.as_bytes())?;
            f.sync_all()?;
            std::fs::rename(&temp, file)
        };
        write().map_err(|e| format!("{}: {e}", file.display()))
    }

    pub fn may_write(&self, library: &Path) -> bool {
        self.writable.iter().any(|w| Path::new(w) == library)
    }

    /// Another program knows where this file is, so it must stay there. New music in
    /// an inbox is not known to anybody yet.
    pub fn is_fixed(&self, library: &Path, path: &Path) -> bool {
        let fixed = &self.connect.fixed;
        let new = |i: &Inbox| {
            path.starts_with(&i.folder) || (!i.unclear.is_empty() && path.starts_with(&i.unclear))
        };
        !fixed.is_empty()
            && fixed.iter().any(|f| library.join(path).starts_with(f))
            && !self.inbox.iter().any(new)
    }

    pub fn has(&self, feature: Feature) -> bool {
        !self.features_off.contains(&feature)
    }

    pub fn wants(&self, rule: &str, album: &Album<'_>) -> bool {
        // nobody could do anything about it
        (rule != "genre-merged" || self.has(Feature::Genres))
            && !self.disabled.iter().any(|r| r == rule)
            && !self.ignore.iter().any(|i| i.matches(rule, album))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::album::Kind;

    fn album(folder: &str, artist: &str) -> Album<'static> {
        Album {
            folder: folder.into(),
            title: None,
            artist: Some(artist.into()),
            kind: Kind::Album,
            files: Vec::new(),
        }
    }

    #[test]
    fn exceptions() {
        let c = Config::parse(
            "disabled = ['whitespace']\n\
             [[ignore]]\nfolder = 'Techno/Mac Fly'\n\
             [[ignore]]\nartist = 'the hacker'\nrule = 'cover-missing'\n",
        )
        .unwrap();
        assert!(!c.wants("cover-missing", &album("Techno/Mac Fly/Mixes", "X")));
        assert!(c.wants("cover-missing", &album("Techno/Mac Flyer", "X")));
        assert!(!c.wants("cover-missing", &album("A", "The Hacker")));
        assert!(c.wants("tag-missing", &album("A", "The Hacker")));
        assert!(!c.wants("whitespace", &album("A", "B")));
    }

    #[test]
    fn mistakes_are_reported() {
        for text in [
            "disabled = ['cover-mising']",
            "features_off = ['cover']",
            "required_tags = ['composer']",
            "min_cover_pixel = 3",
            "min_album_percent = 101",
            "[[ignore]]\nrule = 'whitespace'",
            "[genre_map]\nA = 'B'\nB = 'C'",
            "writable = ['music']",
            "[[ignore]]\nfolder = '/music/x'",
        ] {
            assert!(Config::parse(text).is_err(), "{text}");
        }
    }

    #[test]
    fn features_have_the_names_of_the_file() {
        for f in Feature::ALL {
            let c = Config::parse(&format!("features_off = ['{}']", f.name())).unwrap();
            assert!(!c.has(f));
            assert_eq!(c.features_off, [f]);
        }
        assert!(Feature::ALL.iter().all(|f| Config::default().has(*f)));
    }

    #[test]
    fn save_and_load() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("groovelint.toml");
        assert_eq!(Config::load(&file).unwrap(), Config::default());
        let c = Config {
            genres: vec!["Drum & \"Bass\"".into()],
            ignore: vec![Ignore {
                folder: Some("Größe/02\u{f022}15".into()),
                ..Ignore::default()
            }],
            ..Config::default()
        };
        c.save(&file).unwrap();
        assert_eq!(Config::load(&file).unwrap(), c);
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    /// Examples from the documentation of older versions: they must work for ever.
    #[test]
    fn files_of_older_versions() {
        for (version, text) in [
            ("0.2.0", include_str!("../testdata/config-0.2.0.toml")),
            ("0.3.11", include_str!("../testdata/config-0.3.11.toml")),
            ("0.4.10", include_str!("../testdata/config-0.4.10.toml")),
            ("0.5.6", include_str!("../testdata/config-0.5.6.toml")),
            ("0.6.4", include_str!("../testdata/config-0.6.4.toml")),
            ("0.7.2", include_str!("../testdata/config-0.7.2.toml")),
        ] {
            let c = Config::parse(text).unwrap_or_else(|e| panic!("{version}: {e}"));
            assert_eq!(c.version, VERSION);
            // and everything in them still has the same meaning
            let old: toml::Table = toml::from_str(text).unwrap();
            let new = toml::Table::try_from(&c).unwrap();
            for (key, value) in &old {
                same(value, &new[key], &format!("{version}: {key}"));
            }
        }
    }

    fn same(old: &toml::Value, new: &toml::Value, place: &str) {
        use toml::Value;
        match (old, new) {
            (Value::Table(o), Value::Table(n)) => {
                for (key, value) in o {
                    let place = format!("{place}.{key}");
                    match n.get(key) {
                        Some(n) => same(value, n, &place),
                        // what is empty may be left out
                        None => {
                            let empty = value.as_str() == Some("")
                                || value.as_array().is_some_and(Vec::is_empty);
                            assert!(empty, "{place}");
                        }
                    }
                }
            }
            (Value::Array(o), Value::Array(n)) => {
                assert_eq!(o.len(), n.len(), "{place}");
                o.iter().zip(n).for_each(|(o, n)| same(o, n, place));
            }
            _ => assert_eq!(old, new, "{place}"),
        }
    }

    #[test]
    fn files_of_newer_versions() {
        assert_eq!(Config::parse("version = 1").unwrap(), Config::default());
        // the reason is the version, not the key that nobody knows
        let e = Config::parse("version = 2\nwhat_is_this = 1").unwrap_err();
        assert!(e.contains("format 2") && !e.contains("what_is_this"), "{e}");
        for text in ["version = 0", "version = '1'", "version = -1"] {
            assert!(Config::parse(text).is_err(), "{text}");
        }
    }

    /// Other people's files and scripts contain these names. New ones may be added
    /// here, but none may go or change without a new [`VERSION`].
    #[test]
    fn names_stay() {
        let rules: Vec<_> = RULES.iter().map(|(r, _)| *r).collect();
        for name in [
            "unreadable",
            "damaged",
            "filename-hidden",
            "tag-missing",
            "tag-inconsistent",
            "tag-case",
            "whitespace",
            "html-entity",
            "genre-merged",
            "genre-unknown",
            "disc-missing",
            "track-missing",
            "track-duplicate",
            "cue-wrong",
            "cover-missing",
            "cover-small",
            "path-wrong",
        ] {
            assert!(rules.contains(&name), "{name}");
        }
        let tags: Vec<_> = REQUIRED.iter().map(|(t, _)| *t).collect();
        for name in [
            "title",
            "artist",
            "album",
            "album artist",
            "date",
            "genre",
            "track number",
        ] {
            assert!(tags.contains(&name), "{name}");
        }
        let features = Feature::ALL.map(Feature::name);
        for name in [
            "library",
            "statistics",
            "files",
            "listen",
            "genres",
            "file_names",
            "matching",
            "covers",
            "nfo",
            "analysis",
            "duplicates",
            "quality",
            "sort",
            "playlists",
            "export",
            "fixes",
            "actions",
            "inbox",
            "backup",
            "api",
            "mcp",
        ] {
            assert!(features.contains(&name), "{name}");
        }
    }
}
