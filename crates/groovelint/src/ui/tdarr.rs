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

/// One step of the setup. Open is the first that is not done.
struct Step<'a> {
    title: &'a str,
    done: bool,
    /// Can be left out.
    optional: bool,
}

fn step(n: usize, s: &Step<'_>, open: bool, inside: Html) -> Html {
    html! {
        details .step open[open] {
            summary { span .mark.done[s.done] { @if s.done { "✓" } @else { (n) } } " " (s.title) @if s.optional { " " span .muted { (t!("optional")) } } }
            div { (inside) }
        }
    }
}

/// What to set in Tdarr, in its own words.
fn settings(all: &[(&str, &str)]) -> Html {
    html! {
        div .scroll { table .set {
            tr { th { (t!("In Tdarr")) } th { (t!("Value")) } }
            @for (name, value) in all { tr { td { (name) } td { strong { (value) } } } }
        } }
    }
}

/// A library of Tdarr to choose, and what is wrong with the chosen one.
fn choose(app: &App, t: &Tdarr, all: &[Shelf], what: Use) -> Html {
    let (action, chosen) = match what {
        Use::Check => ("check-with", &t.check),
        Use::Convert => ("convert-with", &t.convert),
    };
    let one = all.iter().find(|s| s.id == *chosen);
    html! {
        form method="post" action="/tdarr" {
            label { (t!("Your library in Tdarr")) " "
                select name="library" {
                    option value="" { (t!("none, off")) }
                    @for s in all { option value=(s.id) selected[s.id == *chosen] { (s.name) } }
                    @if one.is_none() && !chosen.is_empty() { option value=(chosen) selected { (chosen) } }
                }
            }
            @if what == Use::Check {
                label .check { input type="checkbox" name="check_new" checked[t.check_new]; span { (t!("Look at new files without asking")) } }
            } @else {
                p { (t!("Convert these files:")) }
                @for f in FORMATS { label .check { input type="checkbox" name="format" value=(f) checked[t.formats.iter().any(|x| x == f)]; span { (f.to_uppercase()) } } }
            }
            div .actions { button .primary name="action" value=(action) { (t!("Save and check the settings")) } }
        }
        @if let Some(s) = one {
            @let wrong = s.trouble(what, app, t);
            @if wrong.is_empty() { p { strong { "✓ " (t!("“{}” is ready.", s.name)) } } }
            @else {
                p .bad { (t!("Still to be changed in Tdarr, library “{}”:", s.name)) }
                ul .rules-of { @for w in &wrong { li { (w) } } }
                (button("look", None, t!("Changed, check again")))
            }
        }
    }
}

/// Everything from the first address to the first converted file.
fn setup(app: &App, t: &Tdarr, now: &Now, address: &str) -> Html {
    let reached = t.on() && matches!(now.reached, Some((_, Ok(()))));
    let ready = |id: &str, what: Use| {
        let one = now.shelves.iter().find(|s| s.id == id);
        reached && one.is_some_and(|s| s.trouble(what, app, t).is_empty())
    };
    let (check, convert) = (ready(&t.check, Use::Check), ready(&t.convert, Use::Convert));
    let music: Vec<String> = app
        .libraries
        .iter()
        .filter_map(|l| t.there(&l.path))
        .collect();
    let folder = if music.is_empty() {
        "/media/music".to_owned()
    } else {
        music.join(", ")
    };
    let formats = t.formats.join(",");
    let steps = [
        Step {
            title: t!("Connect to Tdarr"),
            done: reached,
            optional: false,
        },
        Step {
            title: t!("Get the workers ready"),
            done: check || convert,
            optional: false,
        },
        Step {
            title: t!("Library for finding damaged files"),
            done: check,
            optional: true,
        },
        Step {
            title: t!("Plugin and library for converting to FLAC"),
            done: convert,
            optional: true,
        },
        Step {
            title: t!("Try it with a copy"),
            done: now.done > 0,
            optional: false,
        },
    ];
    // the first that is not done, but nothing is pushed on somebody who only wants one
    let open = match (reached, check || convert) {
        (false, _) => Some(0),
        (true, false) => Some(if t.convert.is_empty() { 2 } else { 3 }),
        _ => None,
    };
    let plugin = crate::server::tdarr::PLUGIN;
    let name = "Tdarr_Plugin_groovelint_flac";
    html! {
        details .setup open[open.is_some()] {
            summary { h2 { (t!("Setup, step by step")) } @if open.is_none() { " " span .muted { "✓ " (t!("done")) } } }
            (step(1, &steps[0], open == Some(0), html! {
                ol {
                    li { (t!("Open Tdarr in the browser and copy the address. It ends with port 8265, not 8266, for example")) " " code { "http://192.168.1.10:8265" } "." }
                    li { (t!("If Tdarr asks for a login, create a key there under Tools → API Keys and enter it here. Without a login, leave the key empty.")) }
                    li { (t!("Compare the volumes of both containers in their docker-compose.yaml. The same music folder on the server can have another name on the right side:")) }
                }
                pre { "groovelint:  /srv/music:/music\nTdarr:       /srv/music:/media/music\n→            /music → /media/music" }
                p { (t!("If Tdarr has no volume with your music yet, add one there, writable, and start the container again. Every node of Tdarr on another computer has to reach the same files.")) }
                (connection(t))
                @if t.on() { @if let Some((_, Err(e))) = &now.reached { p .bad { (visible(e)) } } }
            }))
            (step(2, &steps[1], false, html! {
                p { (t!("In Tdarr, on the page Tdarr, every node has numbers for its workers. At least one node needs:")) }
                ul .rules-of {
                    li { strong { "Health check CPU: 1" } " – " (t!("for finding damaged files")) }
                    li { strong { "Transcode CPU: 1" } " – " (t!("for converting")) }
                }
                p { (t!("Music needs no graphics card. More workers are quicker, but on a network drive one or two are enough.")) }
            }))
            (step(3, &steps[2], open == Some(2), html! {
                p { (t!("In Tdarr: Libraries → Library+. Give it a name such as “Music check” and set the following. Your other libraries stay as they are.")) }
                (settings(&[
                    ("Source → Source folder", &folder),
                    ("Source → Process Library", t!("on")),
                    ("Source → Process transcodes", t!("off")),
                    ("Source → Process health checks", t!("on")),
                    ("Filters → Containers", "mp3,flac,m4a,aac,ogg,opus"),
                    ("Health check", "Thorough (FFmpeg)"),
                    ("Transcode cache", "/temp"),
                ]))
                p .notice { strong { (t!("Important:")) " " } (t!("“Process transcodes” has to be off. Otherwise Tdarr would treat your music like films, with the plugins that a new library has.")) }
                p { (t!("Then choose the library here. groovelint looks whether everything is right before it uses it.")) }
                (choose(app, t, &now.shelves, Use::Check))
            }))
            (step(4, &steps[3], open == Some(3), html! {
                p { strong { (t!("First the plugin.")) } " " (t!("It tells Tdarr how music becomes FLAC without loss. On the server on which Tdarr runs, with the name of its container instead of tdarr:")) }
                pre .copy { "curl -fO " (address) "/tdarr/" (name) ".js\ndocker cp " (name) ".js tdarr:/app/server/Tdarr/Plugins/Local/\ndocker restart tdarr" }
                p { (t!("With a password in groovelint, add -u x:PASSWORD after curl. Without Docker, put the file into the folder server/Tdarr/Plugins/Local and restart Tdarr.")) " "
                    a href={ "/tdarr/" (name) ".js" } download { (t!("Download the plugin")) } }
                details { summary { (t!("Show the plugin")) } pre .copy.code { (plugin) } }
                p { strong { (t!("Then the library.")) } " " (t!("Once more Libraries → Library+, with a name such as “Music to FLAC”. A second one is needed because a file can only be in one library of Tdarr.")) }
                (settings(&[
                    ("Source → Source folder", &folder),
                    ("Source → Process Library", t!("on")),
                    ("Source → Process transcodes", t!("on")),
                    ("Source → Process health checks", t!("off")),
                    ("Source → Folder watch", t!("off")),
                    ("Source → Scan on start", t!("off")),
                    ("Source → Hold files after scanning", t!("off")),
                    ("Filters → Containers", &formats),
                    ("Output folder", t!("off")),
                    ("Transcode cache", "/temp"),
                    ("Transcode options", "Classic plugin stack"),
                ]))
                p { (t!("In the plugin stack, remove or switch off all plugins that are there. Then choose Local, enter this name and press Enter:")) }
                pre .copy { (name) }
                p .notice { strong { (t!("Important:")) " " } (t!("Do not press “Scan” for this library in Tdarr. It would convert everything at once, without groovelint keeping the originals. Folder watch and scan on start would do the same.")) }
                (choose(app, t, &now.shelves, Use::Convert))
            }))
            (step(5, &steps[4], false, html! {
                ol {
                    li { (t!("Copy an album with WAV or AIFF files into a new folder in your music, for example")) " " code { "Test" } "." }
                    li { (t!("Wait until groovelint has seen it, or press “Scan now”.")) }
                    li { (t!("Below, under “Convert”, enter the folder and press “Show files to convert”. Look at the list and confirm.")) }
                    li { (t!("This page shows how many files Tdarr has. In Tdarr, they appear on the page Tdarr.")) }
                    li { (t!("Afterwards there are FLAC files with the same tags and covers in the folder, and the WAV files are gone. Listen to one.")) }
                    li { (t!("If all is well, delete the test folder and take the first real one.")) }
                }
            }))
            (step(6, &Step { title: t!("If something does not work"), done: false, optional: false }, false, html! {
                dl {
                    dt { (t!("cannot be reached")) } dd { (t!("Is the port 8265? From one container to another, localhost does not work: take the address of the server or the name of the container.")) }
                    dt { (t!("its folder is not in the music folders")) } dd { (t!("The folders in step 1 are wrong. On the left is the path in groovelint, on the right the one in Tdarr.")) }
                    dt { (t!("Files wait for ever")) } dd { (t!("There is no worker of the right kind, the node is paused, or the schedule of the library has a gap now.")) }
                    dt { (t!("Tdarr says that there is nothing to do")) } dd { (t!("The plugin is missing in the stack, or the file has samples with floating point, which do not fit into FLAC.")) }
                    dt { (t!("Tdarr could not convert it")) } dd { (t!("In Tdarr, click on the file and open the job report: it has the message of FFmpeg. The original is untouched.")) }
                    dt { (t!("the original cannot be kept")) } dd { (t!("groovelint may not write in this folder, or the disk is full.")) }
                }
            }))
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
    address: &str,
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
                (setup(app, t, now, address))
                div .cards {
                    @if t.on() {
                        div {
                            p { (visible(server(&t.url))) ": "
                                @match &now.reached {
                                    None => (t!("not asked yet")),
                                    Some((_, Ok(()))) => (t!("connected")),
                                    Some((_, Err(e))) => span .bad { (visible(e)) },
                                }
                            }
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
