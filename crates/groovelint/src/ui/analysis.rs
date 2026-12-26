//! BPM and key: what was found, what the tags say, and the settings.

use super::*;
use crate::server::analysis::{Agreement, Shown, Which, PROGRAMS, ROWS};
use groovelint_core::analysis::{Analysis, Tempo, View as Heard};
use groovelint_core::db::File;
use groovelint_core::i18n::tr;
use groovelint_core::listen::Notation;
use groovelint_core::t;

pub fn url(which: Which, place: Option<&(i64, String)>, page: usize) -> String {
    let mut q = form_urlencoded::Serializer::new("/analysis?".to_owned());
    q.append_pair("show", which.id());
    if let Some((lib, folder)) = place {
        q.append_pair("lib", &lib.to_string());
        q.append_pair("folder", folder);
    }
    if page > 0 {
        q.append_pair("page", &page.to_string());
    }
    q.finish()
}

fn name(w: Which) -> &'static str {
    match w {
        Which::New => t!("New"),
        Which::Doubtful => t!("Unsure"),
        Which::Differ => t!("Tag says something else"),
        Which::Double => t!("Half or double tempo"),
        Which::Unsteady => t!("Changing tempo"),
        Which::Notation => t!("Other notation"),
        Which::Problem => t!("Problems"),
        Which::Open => t!("Not listened to yet"),
        Which::All => t!("All"),
    }
}

fn about(w: Which) -> &'static str {
    match w {
        Which::New => t!("Found, and still missing in the tags. A preview for them only fills in what is empty."),
        Which::Doubtful => t!("Something was found, but the sound is not clear. Better listen before you take it."),
        Which::Differ => t!("The tag has another tempo or another key. Neither has to be right: listen, and only replace what is wrong."),
        Which::Double => t!("The same beat, counted in another way. If many are wrong, change the range in the settings below."),
        Which::Unsteady => t!("Played by hand, or with a change in the middle. The tempo is an average, without digits after the point."),
        Which::Notation => t!("There is a key in the tag, but written in another way than in the settings below. A preview only changes how it is written."),
        Which::Problem => t!("Too short, damaged, or a kind of file that cannot be read."),
        Which::Open => t!("groovelint has not listened to these files yet."),
        Which::All => t!("All files, with everything that was found."),
    }
}

/// What the preview of a list would do, on its button; `None`: there is nothing to do.
fn button(w: Which, n: usize) -> Option<String> {
    match w {
        Which::New | Which::Doubtful => Some(t!("Preview for {} file|Preview for all {} files", n)),
        Which::Differ | Which::Double => Some(t!(
            "Preview: replace in {} file|Preview: replace in all {} files",
            n
        )),
        Which::Notation => Some(t!(
            "Preview: rewrite in {} file|Preview: rewrite in all {} files",
            n
        )),
        _ => None,
    }
}

fn percent(part: usize, all: usize) -> String {
    format!("{:.0} %", part as f64 * 100.0 / all.max(1) as f64)
}

fn agreement(a: &Agreement) -> Html {
    html! {
        @if a.bpm + a.key > 0 {
            section .group {
                h2 { (t!("Compared with your tags")) }
                ul .rules-of {
                    @if a.bpm > 0 { li { (t!("BPM: {} of {} the same ({}), {} half or double", a.bpm_same, a.bpm, percent(a.bpm_same, a.bpm), a.bpm_double)) } }
                    @if a.key > 0 { li { (t!("Key: {} of {} the same ({}), {} related", a.key_same, a.key, percent(a.key_same, a.key), a.key_related)) } }
                }
                p .muted { (t!("Only files that already had values, and only results that are sure. Related keys have almost the same notes and fit together in a mix.")) }
            }
        }
    }
}

/// The value with a mark that says how it compares with the tag.
fn found(open: bool, text: Option<String>, sure: bool, mark: Option<(&str, &str)>) -> Html {
    html! {
        @match text {
            None => span .muted { @if open { (t!("not yet")) } @else { "–" } },
            Some(v) => {
                @if sure { strong { (v) } } @else { span title=(t!("unsure")) { (v) " ?" } }
                @if let Some((class, m)) = mark { " " span class=(class) { (m) } }
            }
        }
    }
}

fn row(view: &View, s: &Shown, lib: i64, f: &File, v: &Heard) -> Html {
    let config = &view.config.analysis;
    let path = f.path.to_string_lossy();
    let file = f.path.file_name().unwrap_or_default().to_string_lossy();
    let track = f.track.as_ref().ok();
    let own = |v: Option<&String>| v.cloned().unwrap_or_default();
    let (title, artist) = (
        own(track.and_then(|t| t.title.as_ref())),
        own(track.and_then(|t| t.artist.as_ref())),
    );
    let tempo = v.tempo.map(|t| match t {
        Tempo::Same => ("good", "✓"),
        Tempo::Double => ("muted", t!("half or double")),
        Tempo::Other => ("bad", "≠"),
    });
    let key = v.same_key.map(|k| match k {
        (true, _) => ("good", "✓"),
        (_, true) => ("muted", t!("related")),
        _ => ("bad", "≠"),
    });
    html! {
        tr {
            @if button(s.which, 1).is_some() { td { input type="checkbox" name="f" value=(f.uid) aria-label=(t!("Choose {}", visible(&file))); } }
            td .file {
                a href=(files::file_url(lib, &path)) { (visible(&file)) }
                @if !(title.is_empty() && artist.is_empty()) { br; span .muted { (visible(&artist)) " – " (visible(&title)) } }
                @if let Some(p) = &v.problem { br; span .bad { (visible(tr(p))) } }
            }
            @if config.bpm {
                td data-label=(t!("BPM in the tag")) { (visible(&own(track.and_then(|t| t.bpm.as_ref())))) }
                td data-label=(t!("BPM found")) { (found(v.open, v.bpm.map(|b| config.write_tempo(b, &f.path)), v.bpm_sure, tempo)) @if v.bpm.is_some() && !v.steady { " " span .muted title=(t!("Changing tempo")) { "~" } } }
            }
            @if config.key {
                td data-label=(t!("Key in the tag")) { (visible(&own(track.and_then(|t| t.initial_key.as_ref())))) }
                td data-label=(t!("Key found")) { (found(v.open, v.key.map(|k| k.write(config.notation)), v.key_sure, key)) }
            }
            td .plays { (play_button(&view.config, lib, f)) }
        }
    }
}

/// Like Traktor offers them.
const RANGES: [u16; 6] = [58, 68, 78, 88, 98, 108];

fn settings(c: &Analysis, hidden: &Html, open: bool) -> Html {
    let notation = |n: Notation, id: &str, text: &str| {
        html! { label .check { input type="radio" name="notation" value=(id) checked[c.notation == n]; span { (text) } } }
    };
    html! {
        details .group #options open[open] {
            summary { h2 { (t!("Settings")) } }
            form method="post" action="/analysis" {
                (hidden)
                fieldset {
                    legend { (t!("What to find")) }
                    label .check { input type="checkbox" name="bpm" checked[c.bpm]; span { "BPM" } }
                    label .check { input type="checkbox" name="key" checked[c.key]; span { (t!("Musical key")) } }
                    label .check { input type="checkbox" name="automatic" checked[c.automatic]; span { (t!("Listen to new files by itself after every scan")) } }
                    p .muted { (t!("That only looks for the values. Nothing gets into your files without a preview.")) }
                }
                fieldset {
                    legend { (t!("Tempo")) }
                    label { (t!("Range"))
                        select name="lowest_bpm" {
                            @if !RANGES.contains(&c.lowest_bpm) { option value=(c.lowest_bpm) selected { (c.lowest_bpm) "–" (c.lowest_bpm * 2 - 1) } }
                            @for r in RANGES { option value=(r) selected[r == c.lowest_bpm] { (r) "–" (r * 2 - 1) } }
                        }
                    }
                    p .muted { (t!("Whether a track has 70 or 140 BPM is a matter of taste. groovelint doubles or halves until it is in the range.")) }
                    label .check { input type="checkbox" name="by_genre" checked[c.by_genre]; span { (t!("Look at the genre: drum and bass and hardcore fast, hip hop and reggae slow")) } }
                    label .check { input type="radio" name="digits" value="two" checked[c.decimals]; span { (t!("With digits after the point, such as 127.97")) } }
                    label .check { input type="radio" name="digits" value="whole" checked[!c.decimals]; span { (t!("Whole numbers")) } }
                    p .muted { (t!("M4A files only have room for whole numbers.")) }
                }
                fieldset {
                    legend { (t!("How to write the key")) }
                    (notation(Notation::Musical, "musical", t!("Musical: Am, F#m, C")))
                    (notation(Notation::Camelot, "camelot", t!("Camelot: 8A, 11A, 8B")))
                    (notation(Notation::OpenKey, "open_key", t!("Open Key: 1m, 4m, 1d")))
                }
                div .actions { button .primary name="action" value="settings" { (t!("Save")) } }
            }
            h3 { (t!("Or set digits and notation for a program")) }
            form method="post" action="/analysis" {
                (hidden)
                input type="hidden" name="action" value="settings";
                @if c.bpm { input type="hidden" name="bpm" value="on"; }
                @if c.key { input type="hidden" name="key" value="on"; }
                @if c.automatic { input type="hidden" name="automatic" value="on"; }
                @if c.by_genre { input type="hidden" name="by_genre" value="on"; }
                div .actions { @for (id, name, ..) in PROGRAMS { button name="program" value=(id) { (name) } } }
            }
        }
    }
}

pub fn page(app: &App, view: &View, s: &Shown) -> Html {
    let c = &view.config.analysis;
    let place = s.place.as_ref();
    let hidden = html! {
        input type="hidden" name="show" value=(s.which.id());
        @if let Some((lib, folder)) = place {
            input type="hidden" name="lib" value=(lib);
            input type="hidden" name="folder" value=(folder);
        }
    };
    let job = &s.job.progress;
    let new = s.total - s.heard;
    let count = |w: Which| {
        Which::ALL
            .iter()
            .zip(&s.counts)
            .find(|((x, _), _)| *x == w)
            .map_or(0, |c| *c.1)
    };
    let here = count(s.which);
    super::page(
        t!("BPM and key"),
        html! {
            (header(app, view, "/analysis"))
            main {
                h1 { (t!("BPM and key")) }
                p .muted { (t!("groovelint listens to your files and finds tempo and key. That happens here, nothing is sent anywhere.")) }
                @if let Some((lib, folder)) = place {
                    p { (t!("Only this folder:")) " " a href=(folder_url(*lib, folder)) { (visible(&folder_name(folder))) } " · " a href=(url(s.which, None, 0)) { (t!("Show everything")) } }
                }
                @if job.running {
                    div #lookup .notice .row {
                        span {
                            (t!("Listening: {} of {} files", job.done, job.total))
                            @if let Some(left) = s.job.left() { ", " (t!("about {} left", library::long((left as i64).max(60) * 1000))) }
                            (t!(". You can leave this page."))
                        }
                        form method="post" action="/analysis" { (hidden) button name="action" value="stop" { (t!("Stop")) } }
                    }
                }
                @if let Some(e) = &job.error { p .notice { (t!("Last problem: {}", visible(e))) } }
                div .cards {
                    section .group {
                        h2 { (t!("{} of {} files listened to", s.heard, s.total)) }
                        @if !c.wants_anything() { p { (t!("Neither BPM nor key is switched on. Choose in the settings below what to find.")) } }
                        @else if !job.running {
                            form method="post" action="/analysis" .actions {
                                (hidden)
                                @if new > 0 { button .primary name="action" value="listen" { (t!("Listen to {} file|Listen to {} files", new)) } }
                                @if s.heard > 0 {
                                    @if new > 0 { label .check { input type="checkbox" name="again" value="1"; span { (t!("Also those that are known")) } } }
                                    @else { input type="hidden" name="again" value="1"; button name="action" value="listen" { (t!("Listen again")) } }
                                }
                            }
                        }
                        p .muted { (t!("It uses half of the processors and lets everything else go first.")) }
                    }
                    (agreement(&s.agreement))
                }
                nav .chips aria-label=(t!("Results")) {
                    @for ((w, _), n) in Which::ALL.iter().zip(&s.counts) {
                        @if *n > 0 || *w == s.which { a .on[*w == s.which] href=(url(*w, place, 0)) { (name(*w)) " " span { (n) } } }
                    }
                }
                p .muted { (about(s.which)) }
                @if s.rows.is_empty() { p { (t!("No files here.")) } }
                @else {
                    form method="post" action="/analysis" {
                        (hidden)
                        div .scroll {
                            table .analysis {
                                thead { tr {
                                    @if button(s.which, 1).is_some() { th { span .sr { (t!("Choose")) } } }
                                    th { (t!("File")) }
                                    @if c.bpm { th { (t!("BPM in the tag")) } th { (t!("BPM found")) } }
                                    @if c.key { th { (t!("Key in the tag")) } th { (t!("Key found")) } }
                                    th { span .sr { (t!("Remarks")) } }
                                } }
                                tbody { @for (lib, f, v) in &s.rows { (row(view, s, *lib, f, v)) } }
                            }
                        }
                        @if here > ROWS {
                            p .actions {
                                @if s.page > 0 { a .button href=(url(s.which, place, s.page - 1)) { (t!("Back")) } }
                                span { (t!("{} to {} of {}", s.page * ROWS + 1, s.page * ROWS + s.rows.len(), here)) }
                                @if (s.page + 1) * ROWS < here { a .button href=(url(s.which, place, s.page + 1)) { (t!("Next")) } }
                            }
                        }
                        @if s.locked && button(s.which, 1).is_some() {
                            div .notice { strong { (t!("groovelint may not change files here yet.")) " " } (t!("Allow it in the")) " " a href="/settings" { (t!("settings")) } "." }
                        } @else if let Some(text) = button(s.which, here) {
                            input type="hidden" name="action" value="plan";
                            @if s.which == Which::New { label .check { input type="checkbox" name="doubtful" value="1"; span { (t!("Also fill in what is unsure (with “?”)")) } } }
                            div .actions {
                                button .primary { (text) }
                                button name="only" value="chosen" { (t!("Preview only for chosen files")) }
                            }
                        }
                    }
                }
                (settings(c, &hidden, s.heard == 0))
                (player(&view.config))
            }
        },
    )
}
