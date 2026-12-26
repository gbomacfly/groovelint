//! Quality: what is damaged, of low quality, or not what it seems to be.

use super::*;
use crate::server::quality::{Row, Shown, Which, ROWS};
use groovelint_core::i18n::tr;
use groovelint_core::quality::{Finding, Quality};
use groovelint_core::t;

pub fn url(which: Which, page: usize) -> String {
    match page {
        0 => format!("/quality?show={}", which.id()),
        n => format!("/quality?show={}&page={n}", which.id()),
    }
}

fn title(w: Which) -> &'static str {
    match w {
        Which::Damaged => t!("Damaged"),
        Which::Fake => t!("Lossless, made from MP3"),
        Which::Perhaps => t!("Perhaps made from MP3"),
        Which::Inflated => t!("High bitrate, little in it"),
        Which::Low => t!("Low bitrate"),
        Which::HighRate => t!("High rate without use"),
    }
}

fn about(w: Which) -> &'static str {
    match w {
        Which::Damaged => t!("Cut off, for example by an interrupted download, or with pieces that cannot be decoded. Better get them again. They are also listed under “Problems”."),
        Which::Fake => t!("The file type is lossless, but the highest tones are cut off sharply, as MP3 and similar encoders do. The quality is that of the lossy file. Very old recordings and radio recordings can look the same."),
        Which::Perhaps => t!("Cut off at about 20 kHz. MP3 with 320 kbit/s does that, but so do some CDs, mostly older ones. You can hardly hear a difference."),
        Which::Inflated => t!("MP3 files with a high bitrate whose highest tones are missing, as in small files. They were probably encoded twice."),
        Which::Low => t!("Below the limit in the settings. The bitrate is calculated from size and length, so an embedded picture raises it a little."),
        Which::HighRate => t!("88 kHz and more, but nothing above what a CD can hold. That is no fault, the file is only larger than necessary."),
    }
}

/// A finding in a few words.
pub fn name(f: Finding) -> String {
    match f {
        Finding::Short(is, should) => {
            let time = |s: i64| duration(s * 1000);
            t!("cut off: {} of {}", time(is), time(should))
        }
        Finding::Damaged(n) => t!("{} damaged piece|{} damaged pieces", n),
        Finding::WrongSum => t!("the checksum in the file does not fit").to_owned(),
        Finding::Unreadable => t!("cannot be read").to_owned(),
        Finding::Fake(rate) => t!("sounds like MP3 with about {} kbit/s", rate),
        Finding::PerhapsFake(_) => t!("perhaps from MP3 with 320 kbit/s").to_owned(),
        Finding::Inflated(rate) => t!("sounds like only about {} kbit/s", rate),
        Finding::NoHighRate => t!("nothing above CD quality").to_owned(),
        Finding::LowBitrate(rate) => t!("about {} kbit/s", rate),
    }
}

/// With what the decoder says, which nobody has translated.
fn problem(p: &str) -> String {
    match p.split_once(": ") {
        Some((what, why)) => format!("{}: {why}", tr(what)),
        None => tr(p).to_owned(),
    }
}

fn row(view: &View, r: &Row) -> Html {
    let path = r.file.path.to_string_lossy();
    let track = r.file.track.as_ref().ok();
    let own = |v: Option<&String>| v.cloned().unwrap_or_default();
    let title = own(track.and_then(|t| t.title.as_ref()));
    let artist = own(track.and_then(|t| t.artist.as_ref()));
    let known = r.checked.as_ref();
    html! {
        tr {
            td .tick { input type="checkbox" name="f" value=(r.file.uid) aria-label=(t!("Choose {}", visible(&path))); }
            td .plays { (play_button(&view.config, r.library, &r.file)) }
            td .file {
                a href=(files::file_url(r.library, &path)) { (visible(&path)) }
                @if !(title.is_empty() && artist.is_empty()) { br; span .muted { (visible(&artist)) " – " (visible(&title)) } }
                @if let Some(p) = known.and_then(|c| c.problem.as_ref()) { br; span .muted { (visible(&problem(p))) } }
            }
            td .found {
                @for (n, f) in r.findings.iter().enumerate() { @if n > 0 { br; } span .bad[f.is_damage()] { (name(*f)) } }
                @if let Some(c) = known.filter(|c| c.cut > 0 && r.findings.iter().any(|f| matches!(f, Finding::Fake(_) | Finding::PerhapsFake(_) | Finding::Inflated(_)))) {
                    br; span .muted { (t!("cut off at {} kHz", format!("{:.1}", f64::from(c.cut) / 1000.0))) }
                }
            }
            td { @if let Some(t) = track { (duration(t.duration_ms)) } }
            td { (bytes(u64::try_from(r.file.size).unwrap_or(0))) }
        }
    }
}

fn settings(c: &Quality, fine: usize) -> Html {
    html! {
        details .group #options {
            summary { h2 { (t!("Settings")) } }
            form method="post" action="/quality" {
                label { (t!("List MP3 files below so many kbit/s, 0: none")) input type="number" name="min_bitrate" min="0" max="320" required value=(c.min_bitrate); }
                p .muted { (t!("AAC, Ogg and Opus sound as good with two thirds of it, and are listed below that.")) }
                label .check { input type="checkbox" name="automatic" checked[c.automatic]; span { (t!("Check new files by itself after every scan")) } }
                div .actions { button .primary name="action" value="settings" { (t!("Save")) } }
            }
            @if fine > 0 {
                form method="post" action="/quality" { button name="action" value="forget" { (t!("Show {} file again that is fine|Show {} files again that are fine", fine)) } }
            }
        }
    }
}

pub fn page(app: &App, view: &View, s: &Shown) -> Html {
    let job = &s.job.progress;
    let new = s.total - s.heard;
    let count = |w: Which| {
        let all = Which::ALL.iter().zip(&s.counts);
        all.clone().find(|((x, _), _)| *x == w).map_or(0, |c| *c.1)
    };
    let here = count(s.which);
    super::page(
        t!("Quality"),
        html! {
            (header(app, view, "/quality"))
            main {
                h1 { (t!("Quality")) }
                p .muted { (t!("groovelint reads every file from the beginning to the end and looks for damage, and for signs that a lossless file was made from a lossy one. That happens here, nothing is sent anywhere, and no file is changed.")) }
                @if job.running {
                    div #lookup .notice .row {
                        span {
                            @if job.total == 0 { (t!("Waiting for the search for BPM and key, which checks the quality on the way")) }
                            @else { (t!("Checking: {} of {} files", job.done, job.total)) }
                            @if let Some(left) = s.job.left() { ", " (t!("about {} left", library::long((left as i64).max(60) * 1000))) }
                            (t!(". You can leave this page."))
                        }
                        form method="post" action="/quality" { button name="action" value="stop" { (t!("Stop")) } }
                    }
                }
                @if let Some(e) = &job.error { p .notice { (t!("Last problem: {}", visible(e))) } }
                section .group {
                    h2 { (t!("{} of {} files checked", s.heard, s.total)) }
                    @if !job.running && new > 0 {
                        form method="post" action="/quality" .actions { button .primary name="action" value="check" { (t!("Check {} file|Check {} files", new)) } }
                    }
                    p .muted { (t!("BPM and key are found on the way, if that is switched on, so that no file is read twice.")) }
                }
                nav .chips aria-label=(t!("Results")) {
                    @for ((w, _), n) in Which::ALL.iter().zip(&s.counts) {
                        @if *n > 0 || *w == s.which { a .on[*w == s.which] href=(url(*w, 0)) { (title(*w)) " " span { (n) } } }
                    }
                }
                p .muted { (about(s.which)) }
                @if s.rows.is_empty() { p { @if s.heard == 0 && s.which != Which::Low { (t!("Nothing is known yet. Let groovelint check the files first.")) } @else { (t!("Nothing here.")) } } }
                @else {
                    form method="post" action="/quality" {
                        input type="hidden" name="show" value=(s.which.id());
                        div .scroll { table .twins {
                            thead { tr { th { span .sr { (t!("Choose")) } } th { span .sr { (t!("Listen")) } } th { (t!("File")) } th { (t!("Found")) } th { (t!("Length")) } th { (t!("Size")) } } }
                            tbody { @for r in &s.rows { (row(view, r)) } }
                        } }
                        @if here > ROWS {
                            p .actions {
                                @if s.page > 0 { a .button href=(url(s.which, s.page - 1)) { (t!("Back")) } }
                                span { (t!("{} to {} of {}", s.page * ROWS + 1, s.page * ROWS + s.rows.len(), here)) }
                                @if (s.page + 1) * ROWS < here { a .button href=(url(s.which, s.page + 1)) { (t!("Next")) } }
                            }
                        }
                        div .actions { button name="action" value="fine" { (t!("What is ticked is fine, do not show it again")) } }
                    }
                }
                (settings(&view.config.quality, s.fine))
                (player(&view.config))
            }
        },
    )
}
