//! Tdarr: what it checks and what it converts.

use super::*;
use crate::server::notify::server;
use crate::server::tdarr::{Now, Offer, Shelf, Use};
use groovelint_core::conversion::{Conversion, State};
use groovelint_core::t;
use groovelint_core::tdarr::{Tdarr, FORMATS};

/// So many files are named, the rest is counted.
const NAMED: usize = 100;

fn button(action: &str, id: Option<i64>, text: &str) -> Html {
    html! {
        form method="post" action="/tdarr" {
            @if let Some(i) = id { input type="hidden" name="id" value=(i); }
            button name="action" value=(action) { (text) }
        }
    }
}

fn connection(t: &Tdarr) -> Html {
    html! {
        form method="post" action="/tdarr" autocomplete="off" {
            label { (t!("Address")) input type="text" name="url" value=(t.url) placeholder="http://tdarr:8265" spellcheck="false"; }
            label { (t!("Key, if Tdarr has a login (Tools → API Keys)"))
                input type="password" name="key" autocomplete="new-password" placeholder=[(!t.key.is_empty()).then(|| t!("saved; enter a new one to change it"))];
            }
            @if !t.key.is_empty() { label .check { input type="checkbox" name="forget"; span { (t!("Remove the saved password")) } } }
            label { (t!("Folders: how groovelint calls them → how {} does", "Tdarr"))
                textarea name="folders" rows="2" spellcheck="false" placeholder="/music → /media/music" { @for f in &t.folders { (f.here) " → " (f.there) "\n" } }
            }
            p .muted { (t!("Only needed if the music has another path in Tdarr.")) }
            div .actions { button .primary name="action" value="server" { (t!("Save and connect")) } }
        }
    }
}

/// A library of Tdarr to choose, and what is wrong with the chosen one.
fn choose(app: &App, t: &Tdarr, all: &[Shelf], name: &str, chosen: &str, what: Use) -> Html {
    let one = all.iter().find(|s| s.id == chosen);
    html! {
        label { (t!("Library in Tdarr")) " "
            select name=(name) {
                option value="" { (t!("none, off")) }
                @for s in all { option value=(s.id) selected[s.id == chosen] { (s.name) } }
                @if one.is_none() && !chosen.is_empty() { option value=(chosen) selected { (chosen) } }
            }
        }
        @if let Some(s) = one {
            @let wrong = s.trouble(what, app, t);
            @if wrong.is_empty() { p { "✓ " (t!("This library is ready.")) } }
            @else {
                p .bad { (t!("To be changed in Tdarr first:")) }
                ul .rules-of { @for w in &wrong { li { (w) } } }
            }
        }
    }
}

fn conversions(app: &App, all: &[Conversion]) -> Html {
    let of = |s: State| all.iter().filter(move |c| c.state == s);
    let waiting = of(State::Waiting).count() + of(State::Restoring).count();
    let place = |c: &Conversion| {
        let lib = app.libraries.iter().find(|l| l.id == c.library);
        html! {
            @match lib {
                Some(l) => a href=(folder_url(l.id, &c.path.parent().unwrap_or(&c.path).to_string_lossy())) { (visible(&c.path.to_string_lossy())) },
                None => (visible(&c.path.to_string_lossy())),
            }
        }
    };
    html! {
        @if waiting > 0 { p .progress role="status" { (t!("Tdarr has {} file.|Tdarr has {} files.", waiting)) " " (t!("The originals are kept until the new files have been checked.")) } }
        @if of(State::Doubtful).next().is_some() {
            h3 { (t!("Your decision is needed")) }
            ul .findings {
                @for c in of(State::Doubtful).take(NAMED) {
                    li { span { (place(c)) br; span .bad { (visible(&c.note)) } }
                        span .actions { (button("back", Some(c.id), t!("Take the original back"))) (button("keep", Some(c.id), t!("Keep the new file"))) } }
                }
            }
        }
        @if of(State::Failed).next().is_some() {
            h3 { (t!("Not converted")) }
            ul .findings { @for c in of(State::Failed).take(NAMED) { li { span { (place(c)) br; span .muted { (visible(&c.note)) } } } } }
            (button("clear", None, t!("Clear the list")))
        }
    }
}

fn offered(o: &Offer) -> Html {
    let bytes: i64 = o.files.iter().map(|f| f.2).sum();
    html! {
        section .group {
            h2 { (t!("{} file to convert|{} files to convert", o.files.len())) }
            @if o.files.is_empty() { p { (t!("There is nothing to convert in this folder.")) } }
            @else {
                p { (super::bytes(u64::try_from(bytes).unwrap_or(0))) }
                p { (t!("Tdarr replaces these files. groovelint keeps every original until the sound, tags and cover of the new file have been checked, and brings lost tags and covers back. Once that is done, the original is deleted: this cannot be undone.")) }
                form method="post" action="/tdarr" {
                    input type="hidden" name="folder" value=(o.folder);
                    div .actions { button .primary name="action" value="convert" { (t!("Convert {} file|Convert {} files", o.files.len())) } a .button href="/tdarr" { (t!("Cancel")) } }
                }
                ul { @for (_, p, _) in o.files.iter().take(NAMED) { li { (visible(&p.to_string_lossy())) } }
                    @if o.files.len() > NAMED { li { (t!("… and {} more", o.files.len() - NAMED)) } } }
            }
            (refused(&o.refused))
        }
    }
}

fn refused(all: &[(std::path::PathBuf, String)]) -> Html {
    html! {
        @if !all.is_empty() {
            details { summary { (t!("{} file is left out|{} files are left out", all.len())) }
                ul .rules-of { @for (p, why) in all.iter().take(NAMED) { li { (visible(&p.to_string_lossy())) ": " (visible(why)) } } }
            }
        }
    }
}

pub fn page(
    app: &App,
    view: &View,
    now: &Now,
    all: &[Conversion],
    offer: Option<&Offer>,
    error: Option<&str>,
) -> Html {
    let t = &view.config.tdarr;
    super::page(
        "Tdarr",
        html! {
            (header(app, view, "/tdarr"))
            main {
                (settings_links(&view.config, "/tdarr"))
                h1 { "Tdarr" }
                p .muted { (t!("Tdarr can look for damaged music and convert files such as WAV to FLAC. groovelint tells it which ones and checks what comes back. Both are optional.")) }
                @if let Some(e) = error { p .notice role="alert" { (visible(e)) } }
                @if let Some(o) = offer { (offered(o)) }
                div .cards {
                    div {
                        section .group {
                            h2 { (t!("Connection")) }
                            @if t.on() {
                                p { (visible(server(&t.url))) ": "
                                    @match &now.reached {
                                        None => (t!("not asked yet")),
                                        Some((_, Ok(()))) => (t!("connected")),
                                        Some((_, Err(e))) => span .bad { (visible(e)) },
                                    }
                                }
                                details .add { summary { (t!("Edit")) } (connection(t)) }
                            } @else { (connection(t)) }
                        }
                        @if t.on() {
                            form method="post" action="/tdarr" {
                                fieldset {
                                    legend { (t!("Look for damage")) }
                                    (choose(app, t, &now.shelves, "check", &t.check, Use::Check))
                                    label .check { input type="checkbox" name="check_new" checked[t.check_new]; span { (t!("Look at new files without asking")) } }
                                }
                                fieldset {
                                    legend { (t!("Convert")) }
                                    (choose(app, t, &now.shelves, "convert", &t.convert, Use::Convert))
                                    p { (t!("These files")) }
                                    @for f in FORMATS { label .check { input type="checkbox" name="format" value=(f) checked[t.formats.iter().any(|x| x == f)]; span { (f.to_uppercase()) } } }
                                }
                                p .muted { (t!("Two libraries, because a file can only be in one: the first without, the second only with the files to convert.")) " "
                                    a href={ (GUIDE) (if look::now().language.is_some_and(|l| l.code == "de") { "de/" } else { "" }) "tdarr.html" } rel="noreferrer" target="_blank" { (t!("How to set them up")) } }
                                div .actions { button .primary name="action" value="use" { (t!("Save")) } }
                            }
                        }
                    }
                    @if t.on() {
                        div {
                            @if !t.check.is_empty() {
                                section .group {
                                    h2 { (t!("Look for damage")) }
                                    @if let Some([waiting, good, bad]) = now.checked {
                                        p { (t!("Waiting: {}", waiting)) ", " (t!("healthy: {}", good)) ", " @if bad > 0 { a href="/?rule=damaged" { (t!("damaged: {}", bad)) } } @else { (t!("damaged: {}", bad)) } }
                                    }
                                    div .actions { (button("check", None, t!("Look at files that Tdarr does not know yet")))
                                        @if now.checked.is_some_and(|c| c[2] > 0) { (button("again", None, t!("Look at the damaged ones again"))) } }
                                }
                            }
                            @if !t.convert.is_empty() {
                                section .group {
                                    h2 { (t!("Convert")) }
                                    @if let Some((n, of)) = now.preparing { p .progress role="status" { (t!("Getting the files ready: {} of {}", n, of)) } }
                                    (conversions(app, all))
                                    @if now.done > 0 { p { (t!("Converted since the start: {}", now.done)) } }
                                    (refused(&now.refused))
                                    form method="get" action="/tdarr" {
                                        label { (t!("Folder, empty for everything")) input .wide type="text" name="folder" spellcheck="false" value=(offer.map_or("", |o| &o.folder)); }
                                        div .actions { button .primary { (t!("Show files to convert")) } }
                                    }
                                }
                            }
                            (button("look", None, t!("Ask Tdarr now")))
                        }
                    }
                }
            }
        },
    )
}
