//! Numbers and charts about the collection. The charts are lists, so that they can be read
//! without seeing them, and every bar leads to its files.

use super::*;
use crate::online::countries;
use crate::server::stats::{All, Scope};
use groovelint_core::check::RULES;
use groovelint_core::i18n::tr;
use groovelint_core::overview::Kind as Of;
use groovelint_core::stats::{By, Count, Extreme, Part, Record, Stats, Sum};
use groovelint_core::t;

/// In groups of three, with a space that every language understands.
fn number(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, d) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push('\u{202f}');
        }
        out.push(d);
    }
    out
}

fn time(ms: i64) -> String {
    let minutes = ms / 60_000;
    match minutes {
        0 => t!("{} s", ms / 1000),
        1..=59 => t!("{} min", minutes),
        60..=2879 => t!("{} h {} min", minutes / 60, minutes % 60),
        _ => t!(
            "{} days {} h",
            number((minutes / 1440) as usize),
            minutes / 60 % 24
        ),
    }
}

fn shown(by: By, s: &Sum) -> String {
    match by {
        By::Tracks => number(s.tracks),
        By::Time => time(s.ms),
        By::Size => bytes(s.bytes),
    }
}

fn percent(part: u64, of: u64) -> String {
    let p = part as f64 * 100.0 / of.max(1) as f64;
    match p {
        _ if part == 0 => "0 %".to_owned(),
        p if p < 1.0 => "< 1 %".to_owned(),
        // not everything as long as something is missing
        p if part < of && p > 99.0 => "99 %".to_owned(),
        p => format!("{p:.0} %"),
    }
}

fn all_three(name: &str, s: &Sum) -> String {
    format!(
        "{name}: {}, {}, {}",
        t!("{} track|{} tracks", number(s.tracks)),
        time(s.ms),
        bytes(s.bytes)
    )
}

/// What a page needs to make links.
struct Links<'a> {
    config: &'a Config,
    scope: &'a Scope,
}

impl Links<'_> {
    /// The files that fit all of these rules, as in a smart playlist.
    fn rules(&self, rules: &[(&str, &str, &str)]) -> Option<String> {
        if !self.config.has(Feature::Playlists) {
            return None;
        }
        let mut q = form_urlencoded::Serializer::new("/playlists/smart?".to_owned());
        let (folder, genre) = (self.scope.folder.as_str(), self.scope.genre.as_str());
        let own = [("folder", "equal", folder), ("genre", "equal", genre)];
        let own = own.iter().filter(|(_, _, v)| !v.is_empty());
        for (field, is, value) in own.chain(rules) {
            // there it separates several values
            if value.contains(';') {
                return None;
            }
            q.append_pair("field", field);
            q.append_pair("is", is);
            q.append_pair("value", value);
        }
        Some(q.finish())
    }

    fn range(&self, field: &str, c: &Count) -> Option<String> {
        let from = c.from.map(|v| v.to_string()).unwrap_or_default();
        // "at most" includes the limit itself
        let to =
            c.to.map(|v| format!("{:.3}", v - 0.001))
                .unwrap_or_default();
        let mut rules = vec![(field, "at_least", from.as_str())];
        if c.to.is_some() {
            rules.push((field, "at_most", to.as_str()));
        }
        self.rules(&rules)
    }

    fn library(&self, kind: Of, name: &str, artist: &str) -> Option<String> {
        let on = self.config.has(Feature::Library) && self.scope.is_all();
        on.then(|| library::url(kind, name, artist))
    }

    /// The same page with something else.
    fn page(&self, change: impl FnOnce(&mut Scope)) -> String {
        let mut s = self.scope.clone();
        change(&mut s);
        let library = s.library.map(|l| l.to_string()).unwrap_or_default();
        let by = match s.by {
            By::Tracks => "",
            By::Time => "time",
            By::Size => "size",
        };
        let q = [
            ("library", library.as_str()),
            ("folder", s.folder.as_str()),
            ("genre", s.genre.as_str()),
            ("by", by),
        ];
        format!("/statistics?{}", query(&q))
    }
}

fn linked(url: Option<String>, inner: Html) -> Html {
    html! {
        @if let Some(url) = url { a href=(url) { (inner) } } @else { div { (inner) } }
    }
}

fn bar(value: u64, most: u64) -> Html {
    let width = value as f64 * 100.0 / most.max(1) as f64;
    html! { svg aria-hidden="true" { rect width={ (format!("{width:.2}")) "%" } height="100%" rx="3" {} } }
}

/// A line with a bar for each: for names.
fn bars(
    title: &str,
    by: By,
    all: &[Count],
    name: impl Fn(&Count) -> String,
    url: impl Fn(&Count) -> Option<String>,
) -> Html {
    const FIRST: usize = 10;
    let most = all.iter().map(|c| by.of(&c.sum)).max().unwrap_or(0);
    let line = |c: &Count| {
        let name = name(c);
        html! {
            li title=(all_three(&name, &c.sum)) {
                (linked(url(c), html! {
                    span .name { (name) } (bar(by.of(&c.sum), most)) span .value { (shown(by, &c.sum)) }
                }))
            }
        }
    };
    html! {
        @if !all.is_empty() {
            section .group .chart {
                h2 { (title) }
                ol .bars { @for c in all.iter().take(FIRST) { (line(c)) } }
                @if all.len() > FIRST {
                    details { summary { (t!("{} more", all.len() - FIRST)) }
                        ol .bars { @for c in all.iter().skip(FIRST) { (line(c)) } }
                    }
                }
            }
        }
    }
}

/// A column for each: for what has an order.
struct Columns<'a> {
    title: &'a str,
    note: &'a str,
    by: By,
    wide: bool,
}

impl Columns<'_> {
    /// `name`: the whole one; `label`: what is below the column, for as many as fit.
    fn show(
        &self,
        all: &[Count],
        name: impl Fn(&Count) -> String,
        label: impl Fn(usize, &Count) -> Option<String>,
        url: impl Fn(&Count) -> Option<String>,
    ) -> Html {
        let by = self.by;
        let most = all.iter().map(|c| by.of(&c.sum)).max().unwrap_or(0);
        let top = all.iter().map(|c| c.sum).max_by_key(|s| by.of(s));
        html! {
            @if !all.is_empty() {
                section .group .chart .wide-chart[self.wide] {
                    h2 { (self.title) }
                    @if !self.note.is_empty() { p .muted { (self.note) } }
                    p .most .muted aria-hidden="true" { @if let Some(s) = top { (t!("at most {}", shown(by, &s))) } }
                    ol .cols {
                        @for (i, c) in all.iter().enumerate() {
                            @let high = by.of(&c.sum) as f64 * 100.0 / most.max(1) as f64;
                            li {
                                (linked(url(c).filter(|_| c.sum.tracks > 0), html! {
                                    svg aria-hidden="true" { rect width="100%" y={ (format!("{:.2}", 100.0 - high)) "%" } height={ (format!("{high:.2}")) "%" } rx="2" {} }
                                    span .value { (all_three(&name(c), &c.sum)) }
                                }))
                                @if let Some(l) = label(i, c) { small aria-hidden="true" { (l) } }
                            }
                        }
                    }
                    details .numbers {
                        summary { (t!("As a table")) }
                        div .scroll { table {
                            thead { tr { th { (self.title) } th { (t!("Tracks")) } th { (t!("Playing time")) } th { (t!("Size")) } } }
                            tbody { @for c in all.iter().filter(|c| c.sum.tracks > 0) {
                                tr { td { (name(c)) } td { (number(c.sum.tracks)) } td { (time(c.sum.ms)) } td { (bytes(c.sum.bytes)) } }
                            } }
                        } }
                    }
                }
            }
        }
    }
}

/// So that at most about twelve labels stand side by side.
fn every(n: usize, of: usize) -> bool {
    n.is_multiple_of(of.div_ceil(12).max(1))
}

fn tile(value: &str, name: &str, url: Option<String>) -> Html {
    html! { li { (linked(url, html! { strong { (value) } span .muted { (name) } })) } }
}

fn filled(l: &Links, s: &Stats) -> Html {
    let all = s.total.tracks - s.unreadable;
    let parts: [(Part, &str, &str); 11] = [
        (Part::Title, t!("Title"), "title"),
        (Part::Artist, t!("Artist"), "artist"),
        (Part::Album, t!("Album"), "album"),
        (Part::AlbumArtist, t!("Album artist"), "album_artist"),
        (Part::Genre, t!("Genre"), "genre"),
        (Part::Year, t!("Year"), "year"),
        (Part::TrackNumber, t!("Track number"), ""),
        (Part::Cover, t!("Cover in the file"), ""),
        (Part::Bpm, t!("BPM"), "bpm"),
        (Part::Key, t!("Musical key"), "key"),
        (Part::MusicBrainz, t!("ID of MusicBrainz"), ""),
    ];
    html! {
        section .group .chart {
            h2 { (t!("How complete the tags are")) }
            p .muted { (t!("A click shows the tracks without it.")) }
            ol .bars { @for (part, name, field) in parts {
                @let n = s.filled.get(&part).copied().unwrap_or(0);
                @let url = (n < all && !field.is_empty()).then(|| l.rules(&[(field, "missing", "")])).flatten();
                li title=(t!("{}: there on {}, missing on {}", name, number(n), number(all - n))) {
                    (linked(url, html! { span .name { (name) } (bar(n as u64, all as u64)) span .value { (percent(n as u64, all as u64)) } }))
                }
            } }
        }
    }
}

fn records(c: &Config, s: &Stats) -> Html {
    let day = |v: f64| {
        let at = jiff::Timestamp::from_second(v as i64).unwrap_or_default();
        let at = at.to_zoned_datetime(jiff::tz::TimeZone::system());
        at.strftime("%Y-%m-%d").to_string()
    };
    let value = |e: Extreme, v: f64| match e {
        Extreme::Longest | Extreme::Shortest => duration(v as i64),
        Extreme::Largest | Extreme::Smallest => bytes(v as u64),
        Extreme::Fastest | Extreme::Slowest => t!("{} BPM", format!("{v:.0}")),
        Extreme::Oldest | Extreme::Newest => format!("{v:.0}"),
        Extreme::FirstAdded | Extreme::LastAdded => day(v),
    };
    let title = |e: Extreme| match e {
        Extreme::Longest => t!("Longest track"),
        Extreme::Shortest => t!("Shortest track"),
        Extreme::Largest => t!("Largest file"),
        Extreme::Smallest => t!("Smallest file"),
        Extreme::Fastest => t!("Fastest"),
        Extreme::Slowest => t!("Slowest"),
        Extreme::Oldest => t!("Oldest music"),
        Extreme::Newest => t!("Newest music"),
        Extreme::FirstAdded => t!("Longest in the collection"),
        Extreme::LastAdded => t!("Added last"),
    };
    let name = |r: &Record| match (r.artist.is_empty(), r.title.is_empty()) {
        (false, false) => format!("{} – {}", r.artist, r.title),
        _ => r
            .path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
    };
    html! {
        @if !s.extremes.is_empty() {
            section .group .chart {
                h2 { (t!("Records")) }
                dl .records { @for (e, r) in &s.extremes {
                    div {
                        dt { (title(*e)) }
                        dd { strong { (value(*e, r.value)) } " " (file_link(c, r.library, &r.path.to_string_lossy(), &name(r))) }
                    }
                } }
            }
        }
    }
}

fn scope_form(app: &App, view: &View, l: &Links) -> Html {
    let s = l.scope;
    html! {
        div .row .stats-head {
            nav .chips aria-label=(t!("What the charts show")) {
                @for (by, name) in [(By::Tracks, t!("Tracks")), (By::Time, t!("Playing time")), (By::Size, t!("Size"))] {
                    a .on[s.by == by] aria-current=[(s.by == by).then_some("true")] href=(l.page(|s| s.by = by)) { (name) }
                }
            }
            details .since {
                summary { (t!("Only a part")) }
                form method="get" action="/statistics" {
                    @match s.by { By::Tracks => {} By::Time => { input type="hidden" name="by" value="time"; } By::Size => { input type="hidden" name="by" value="size"; } }
                    @if app.libraries.len() > 1 {
                        label { (t!("Music folder"))
                            select name="library" {
                                option value="" { (t!("all")) }
                                @for lib in &app.libraries { option value=(lib.id) selected[s.library == Some(lib.id)] { (visible(&lib.path.to_string_lossy())) } }
                            }
                        }
                    }
                    (folder_input(&s.folder))
                    label { (t!("Genre")) input type="text" name="genre" value=(s.genre) list="known" placeholder=(t!("all")) autocomplete="off"; }
                    datalist #known { @for g in view.report.genres.keys().filter(|g| !g.is_empty()) { option value=(g) {} } }
                    div .actions {
                        button .primary { (t!("Show")) }
                        @if !s.is_all() { a .button href=(l.page(|s| *s = Scope { by: s.by, ..Scope::default() })) { (t!("Everything")) } }
                    }
                }
            }
        }
    }
}

pub fn page(app: &App, view: &View, scope: &Scope, all: &All) -> Html {
    let s = &all.stats;
    let (by, c) = (scope.by, &view.config);
    let l = Links { config: c, scope };
    let plain = |c: &Count| visible(&c.name);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    let now = now.map_or(0.0, |d| d.as_secs_f64());
    // rules count in days from now
    let added = |c: &Count| {
        let days = |v: f64| format!("{:.4}", (now - v).max(0.0) / 86_400.0);
        let (from, to) = (days(c.from?), days(c.to?));
        l.rules(&[("added", "at_most", &from), ("added", "at_least", &to)])
    };
    let cols = |title, note, wide| Columns {
        title,
        note,
        by,
        wide,
    };
    let many = |n: usize| move |i: usize, c: &Count| every(i, n).then(|| visible(&c.name));
    let days = |pick: fn(&groovelint_core::stats::Day) -> usize| -> Vec<Count> {
        // a column for a day, or for several if there are too many
        let step = all.history.len().div_ceil(120).max(1);
        let some = all.history.iter().rev().step_by(step).collect::<Vec<_>>();
        let one = |d: &groovelint_core::stats::Day| Count {
            name: jiff::Timestamp::from_second(d.time)
                .unwrap_or_default()
                .strftime("%Y-%m-%d")
                .to_string(),
            from: None,
            to: None,
            sum: Sum {
                tracks: pick(d),
                ..d.sum
            },
        };
        some.into_iter().rev().map(one).collect()
    };
    // the last range has no end
    let start = |_: usize, c: &Count| {
        let from = c.from.unwrap_or(0.0);
        Some(if c.to.is_some() {
            from.to_string()
        } else {
            format!("{from}+")
        })
    };
    let short = |t: usize| move |i: usize, c: &Count| every(i, t).then(|| c.name[5..].to_owned());
    super::page(
        t!("Statistics"),
        html! {
            (header(app, view, "/statistics"))
            main {
                h1 { (t!("Statistics")) }
                (scope_form(app, view, &l))
                @if s.total.tracks == 0 { p { (t!("There are no tracks here.")) } }
                @else {
                    @if !scope.is_all() {
                        p { (t!("Only")) " " strong { (visible(&[scope.genre.as_str(), scope.folder.as_str()].into_iter().filter(|v| !v.is_empty()).collect::<Vec<_>>().join(", "))) } " · " a href=(l.page(|s| *s = Scope { by: s.by, ..Scope::default() })) { (t!("Everything")) } }
                    }
                    ul .numbers-list {
                        (tile(&number(s.total.tracks), t!("Tracks"), None))
                        (tile(&time(s.total.ms), t!("Playing time"), None))
                        (tile(&bytes(s.total.bytes), t!("Size"), None))
                        (tile(&number(s.artists), t!("Artists"), l.library(Of::Artist, "", "").map(|_| "/library?view=artist".to_owned())))
                        (tile(&number(s.albums), t!("Albums"), l.library(Of::Album, "", "").map(|_| "/library?view=album".to_owned())))
                        (tile(&number(s.genres), t!("Genres"), l.library(Of::Genre, "", "").map(|_| "/library?view=genre".to_owned())))
                        (tile(&duration(s.total.ms / s.total.tracks as i64), t!("Length on average"), None))
                        (tile(&t!("{} kbit/s", s.bitrate), t!("Bitrate on average"), None))
                        (tile(&percent(s.lossless as u64, s.total.tracks as u64), t!("Lossless files"), None))
                        (tile(&number(s.loose), t!("Tracks without an album"), l.rules(&[("album", "missing", "")])))
                    }
                    div .charts {
                        @if s.by_month.len() > 60 {
                            @let years = by_years(&s.by_month);
                            (cols(t!("Added by year"), t!("For files that were there at the first scan, the date of the file counts."), true).show(&years, plain, many(years.len()), added))
                        } @else {
                            (cols(t!("Added by month"), t!("For files that were there at the first scan, the date of the file counts."), true).show(&s.by_month, plain, many(s.by_month.len()), added))
                        }
                        (bars(t!("Genres"), by, &s.by_genre, plain, |c| l.library(Of::Genre, &c.name, "").or_else(|| l.rules(&[("genre", "equal", &c.name)]))))
                        (bars(t!("Artists"), by, &s.by_artist, plain, |c| l.library(Of::Artist, &c.name, "").or_else(|| l.rules(&[("artist", "equal", &c.name)]))))
                        (cols(t!("Years"), "", true).show(&s.by_year, plain, |i, c| every(i, s.by_year.len()).then(|| c.name.clone()), |c| l.rules(&[("year", "equal", &c.name)])))
                        (bars(t!("Decades"), by, &s.by_decade, |c| t!("{}s", c.name), |c| l.range("year", c)))
                        (bars(t!("Albums"), by, &s.by_album, |c| {
                            let (artist, album) = c.name.split_once('\0').unwrap_or_default();
                            match artist { "" => visible(album), a => format!("{} – {}", visible(a), visible(album)) }
                        }, |c| {
                            let (artist, album) = c.name.split_once('\0')?;
                            l.library(Of::Album, album, artist).or_else(|| l.rules(&[("album", "equal", album)]))
                        }))
                        (cols(t!("Length in minutes"), "", false).show(&s.by_length, |c| t!("{} min", c.name), start, |c| l.range("minutes", c)))
                        (cols(t!("BPM"), t!("As in the tags."), false).show(&s.by_bpm, plain, |i, c| every(i, s.by_bpm.len() * 2).then(|| c.from.unwrap_or(0.0).to_string()), |c| l.range("bpm", c)))
                        (cols(t!("Musical keys"), t!("As on the Camelot wheel, neighbours fit together."), true).show(&s.by_key, plain, |_, c| Some(c.name.clone()), |c| l.rules(&[("key", "equal", &c.name)])))
                        (bars(t!("File types"), by, &s.by_type, |c| c.name.to_uppercase(), |c| l.rules(&[("file_type", "equal", &c.name)])))
                        (cols(t!("Bitrate in kbit/s"), t!("Without lossless files. Calculated from size and length, so an embedded picture raises it a little."), false).show(&s.by_bitrate, plain, start, |_| None))
                        (bars(t!("Folders"), by, &s.by_folder, plain, |f| scope.folder.is_empty().then(|| l.page(|s| s.folder.clone_from(&f.name)))))
                        (bars(t!("Countries of the artists"), by, &all.countries, |c| format!("{} {}", countries::flag(&c.name), tr(countries::name(&c.name))),
                            |f| (c.has(Feature::Library) && scope.is_all()).then(|| format!("/library?{}", query(&[("country", &f.name)])))))
                        (filled(&l, s))
                        (records(c, s))
                        @if scope.is_all() {
                            (problems(view))
                            @if all.history.len() > 1 {
                                @let (tracks, open) = (days(|d| d.sum.tracks), days(|d| d.problems));
                                (Columns { title: t!("Tracks by day"), note: t!("Since groovelint has kept count."), by: By::Tracks, wide: false }.show(&tracks, plain, short(tracks.len()), |_| None))
                                (history_of_problems(&open))
                            }
                            (work(all))
                        }
                    }
                }
            }
        },
    )
}

/// Months put together, for a collection that has grown for long.
fn by_years(months: &[Count]) -> Vec<Count> {
    let mut out: Vec<Count> = Vec::new();
    for m in months {
        let year = m.name.get(..4).unwrap_or_default();
        match out.last_mut().filter(|y| y.name == year) {
            Some(y) => {
                y.to = m.to;
                y.sum.tracks += m.sum.tracks;
                y.sum.ms += m.sum.ms;
                y.sum.bytes += m.sum.bytes;
            }
            None => out.push(Count {
                name: year.to_owned(),
                ..m.clone()
            }),
        }
    }
    out
}

fn problems(view: &View) -> Html {
    let found = &view.report.summary.by_rule;
    let most = found.values().max().copied().unwrap_or(0);
    let mut all: Vec<_> = found.iter().filter(|(_, n)| **n > 0).collect();
    all.sort_by_key(|(_, n)| std::cmp::Reverse(**n));
    let about = |rule: &str| {
        RULES
            .iter()
            .find(|(r, _)| *r == rule)
            .map_or("", |(_, a)| tr(a))
    };
    html! {
        @if !all.is_empty() {
            section .group .chart {
                h2 { (t!("Problems now")) }
                ol .bars { @for (rule, n) in all {
                    li title=(about(rule)) { a href={ "/?" (query(&[("rule", rule)])) } {
                        span .name { (rule) } (bar(*n as u64, most as u64)) span .value { (number(*n)) }
                    } }
                } }
            }
        }
    }
}

/// Plain numbers by day or month, without playing time and size.
fn simple(title: &str, all: &[Count], label: impl Fn(&Count) -> String) -> Html {
    let most = all.iter().map(|c| c.sum.tracks).max().unwrap_or(0);
    html! {
        section .group .chart {
            h2 { (title) }
            p .most .muted aria-hidden="true" { (t!("at most {}", number(most))) }
            ol .cols { @for (i, c) in all.iter().enumerate() {
                @let high = c.sum.tracks as f64 * 100.0 / most.max(1) as f64;
                li {
                    div {
                        svg aria-hidden="true" { rect width="100%" y={ (format!("{:.2}", 100.0 - high)) "%" } height={ (format!("{high:.2}")) "%" } rx="2" {} }
                        span .value { (c.name) ": " (number(c.sum.tracks)) }
                    }
                    @if every(i, all.len()) { small aria-hidden="true" { (label(c)) } }
                }
            } }
        }
    }
}

fn history_of_problems(all: &[Count]) -> Html {
    simple(t!("Problems by day"), all, |c| c.name[5..].to_owned())
}

fn work(all: &All) -> Html {
    let w = &all.work;
    html! {
        @if w.changes > 0 {
            section .group .chart {
                h2 { (t!("What groovelint has done")) }
                ul .numbers-list {
                    (tile(&number(w.changes), t!("Changes"), Some("/changes".to_owned())))
                    (tile(&number(w.files), t!("Changed files"), None))
                    (tile(&number(w.undone), t!("Taken back"), None))
                }
            }
            @if w.by_month.len() > 1 { (simple(t!("Changed files by month"), &w.by_month, |c| c.name.clone())) }
        }
    }
}
