//! Prowlarr: two icons beside everything that is missing, and the way to set it up.

use super::tdarr::{settings, step, Step};
use super::*;
use crate::server::notify::server;
use crate::server::prowlarr::{state_of, Known, Now, Order, State};
use groovelint_core::prowlarr::{Prefer, Wish};
use groovelint_core::t;

/// What a search has come to, in a few words.
pub fn said(s: &State) -> String {
    match s {
        State::Searching => t!("Searching …").to_owned(),
        State::Sent(name, indexer) => t!("Handed to the download client: {} ({})", visible(name), visible(indexer)),
        State::Nothing(0) => t!("Nothing found").to_owned(),
        State::Nothing(n) => t!("{} result, but not surely the right one. Have a look in Prowlarr.|{} results, but none is surely the right one. Have a look in Prowlarr.", n),
        State::Failed(e) => visible(e),
    }
}

fn status(o: Option<&Order>) -> Html {
    html! {
        @match o {
            Some(o) => span .wish-state .good[matches!(o.state, State::Sent(..))] data-order=[(o.state == State::Searching).then_some(o.id)] role="status" { (said(&o.state)) },
            None => span .wish-state role="status" {},
        }
    }
}

/// Search and download, and the search in Prowlarr. Nothing if Prowlarr is not set up.
pub fn icons(app: &App, artist: &str, title: &str, album: &str) -> Html {
    let c = &app.view().config.prowlarr;
    let wish = Wish {
        artist: artist.trim().to_owned(),
        title: title.trim().to_owned(),
        album: album.trim().to_owned(),
    };
    if !c.on() || wish.check().is_err() {
        return html! {};
    }
    let what = if title.is_empty() { album } else { title };
    let load = t!("Search for “{}” and download it", visible(what));
    let look = t!("Search for “{}” in Prowlarr", visible(what));
    let words = wish.searches().swap_remove(0).0;
    html! {
        span .wish {
            form method="post" action="/prowlarr/get" data-wish {
                input type="hidden" name="artist" value=(wish.artist);
                input type="hidden" name="title" value=(wish.title);
                input type="hidden" name="album" value=(wish.album);
                button .icon title=(load) aria-label=(load) {
                    svg viewBox="0 0 24 24" aria-hidden="true" { path d="M12 3v12m-5-5 5 5 5-5M4 20h16" {} }
                }
            }
            a .icon href=(c.search_page(&words)) target="_blank" rel="noreferrer" title=(look) aria-label=(look) {
                svg viewBox="0 0 24 24" aria-hidden="true" { path d="M10.5 4a6.5 6.5 0 1 0 0 13 6.5 6.5 0 0 0 0-13M15.5 15.5 21 21" {} }
            }
            (status(state_of(app, &wish).as_ref()))
        }
    }
}

/// Below a list of missing tracks, as long as Prowlarr is not set up.
pub fn hint(app: &App) -> Html {
    html! {
        @if !app.view().config.prowlarr.on() {
            p .muted { a href="/prowlarr" { (t!("Search for missing tracks with Prowlarr")) } }
        }
    }
}

fn connection(c: &Config) -> Html {
    let p = &c.prowlarr;
    html! {
        form method="post" action="/prowlarr" autocomplete="off" {
            label { (t!("Address")) input type="text" name="url" value=(p.url) placeholder="http://prowlarr:9696" spellcheck="false"; }
            label { (t!("API key"))
                input type="password" name="key" autocomplete="new-password" placeholder=[(!p.key.is_empty()).then(|| t!("saved; enter a new one to change it"))];
            }
            @if !p.key.is_empty() { label .check { input type="checkbox" name="forget"; span { (t!("Remove the saved password")) } } }
            (key_link("Prowlarr", "/settings/general"))
            label { (t!("Address for your browser, if it is another one")) input type="text" name="page" value=(p.page) placeholder="https://prowlarr.example.org" spellcheck="false"; }
            p .muted { (t!("The magnifying glass opens it. Only needed if the address above only works between containers.")) }
            div .actions { button .primary name="action" value="server" { (t!("Save and connect")) } }
        }
    }
}

fn choice(c: &Config, known: &Known) -> Html {
    let p = &c.prowlarr;
    html! {
        form method="post" action="/prowlarr" {
            label { (t!("Download client")) " "
                select name="client" {
                    option value="0" selected[p.client == 0] { (t!("Prowlarr decides")) }
                    @for one in &known.clients {
                        option value=(one.id) selected[one.id == p.client] { (visible(&one.name)) @if !one.category.is_empty() { " (" (t!("category {}", visible(&one.category))) ")" } }
                    }
                    @if p.client > 0 && !known.clients.iter().any(|o| o.id == p.client) { option value=(p.client) selected { (t!("no longer there")) } }
                }
            }
            label { (t!("Preferred")) " "
                select name="prefer" {
                    @for (value, name, one) in [("any", t!("no matter"), Prefer::Any), ("flac", "FLAC", Prefer::Flac), ("mp3", "MP3", Prefer::Mp3)] {
                        option value=(value) selected[p.prefer == one] { (name) }
                    }
                }
            }
            label { (t!("Largest download in MB, 0 for no limit")) input type="number" name="max_mb" min="0" max="1000000" value=(p.max_mb); }
            div .actions { button .primary name="action" value="choice" { (t!("Save")) } }
        }
    }
}

const COMPOSE: &str = "services:
  nzbget:                                # or sabnzbd, qbittorrent
    volumes:
      - /srv/downloads/groovelint:/consume

  groovelint:
    volumes:
      - /srv/music:/music
      - /srv/downloads/groovelint:/music/Consume";

const SCRIPT: &str = "#!/bin/sh
# $1: category, $2: path of the finished torrent
[ \"$1\" = groovelint ] || exit 0
cp -r -- \"$2\" /consume/";

fn setup(app: &App, view: &View, now: &Now) -> Html {
    let c = &view.config;
    let known = match &now.reached {
        Some(Ok(k)) if c.prowlarr.on() => Some(k),
        _ => None,
    };
    let clients = known.is_some_and(|k| !k.clients.is_empty());
    let chosen = known.is_some_and(|k| k.clients.iter().any(|o| o.id == c.prowlarr.client));
    let inbox = c.inbox.iter().any(|i| !i.paused);
    let writable = app.libraries.iter().any(|l| c.may_write(&l.path));
    let sent = now
        .orders
        .iter()
        .any(|o| matches!(o.state, State::Sent(..)));
    let steps = [
        (
            t!("Connect to Prowlarr"),
            known.is_some_and(|k| k.indexers > 0),
        ),
        (
            t!("Download client with a category of its own"),
            clients && chosen,
        ),
        (
            t!("One folder for the download client and groovelint"),
            false,
        ),
        (t!("An inbox that sorts what arrives"), inbox && writable),
        (t!("Try it"), sent),
    ];
    // nobody can see from here whether both have the same folder
    let open = steps.iter().enumerate().position(|(i, s)| i != 2 && !s.1);
    let one = |n: usize, inside: Html| {
        let (title, done) = steps[n];
        step(
            n + 1,
            &Step {
                title,
                done,
                optional: false,
            },
            open == Some(n),
            inside,
        )
    };
    html! {
        details .setup open[open.is_some()] {
            summary { h2 { (t!("Setup, step by step")) } @if open.is_none() { " " span .muted { "✓ " (t!("done")) } } }
            (one(0, html! {
                ol {
                    li { (t!("Open Prowlarr in the browser and copy the address. It usually ends with port 9696, for example")) " " code { "http://192.168.1.10:9696" } "." }
                    li { (t!("The key is there under Settings → General → Security → API Key.")) }
                }
                (connection(c))
                @if let (true, Some(Err(e))) = (c.prowlarr.on(), &now.reached) { p .bad { (visible(e)) } }
                @if known.is_some_and(|k| k.indexers == 0) { p .bad { (t!("Prowlarr has no indexer that is switched on. Add one there under Indexers.")) } }
            }))
            (one(1, html! {
                p { (t!("groovelint does not download anything itself. Prowlarr hands the result to a download client. So that music for groovelint does not get mixed up with other downloads, it needs a category of its own.")) }
                ol {
                    li { (t!("In Prowlarr: Settings → Download Clients → +. Choose your client, also if it is there already for something else: it can be entered twice.")) }
                    li { (t!("Set the following, and the address and password of the client. Then press Test and Save.")) }
                }
                (settings(&[("Name", "groovelint"), ("Default Category", "groovelint")], "Prowlarr"))
                @if let Some(k) = known {
                    @if clients { p { (t!("Then choose it here:")) } (choice(c, k)) }
                    @else { p .bad { (t!("Prowlarr has no download client yet.")) } }
                    form method="post" action="/prowlarr" { button name="action" value="look" { (t!("Changed, check again")) } }
                } @else { p .muted { (t!("As soon as groovelint is connected, you choose the client here.")) } }
            }))
            (one(2, html! {
                p { (t!("The client puts finished downloads into a folder that groovelint sees as its consume folder. Both containers need the same folder of the server:")) }
                pre .copy { (COMPOSE) }
                p { (t!("Replace /srv/… by your paths, create the folder first, and give it to the user of both containers. Then create both containers again with docker compose up -d --force-recreate, restarting them is not enough.")) }
                p { (t!("Then tell the client that the category belongs there:")) }
                details open { summary { strong { "NZBGet" } }
                    p { (t!("Settings → Categories, add one:")) }
                    (settings(&[("Name", "groovelint"), ("DestDir", "/consume"), ("Unpack", "yes")], "NZBGet"))
                    p { (t!("Also look at Settings → Paths → InterDir: it must not be empty, so that unfinished files are somewhere else. Then save and reload NZBGet.")) }
                }
                details { summary { strong { "SABnzbd" } }
                    p { (t!("Config → Categories, a new line:")) }
                    (settings(&[("Category", "groovelint"), ("Processing", "+Delete"), ("Folder/Path", "/consume")], "SABnzbd"))
                }
                details { summary { strong { "qBittorrent" } }
                    p { (t!("groovelint moves the files out of the folder. A torrent that still shares them would then lack them, so here they are copied. Create the category groovelint with its usual folder, not /consume. Save this script as groovelint.sh in the config folder of qBittorrent and make it executable with chmod +x:")) }
                    pre .copy { (SCRIPT) }
                    p { (t!("Then under Options → Downloads → Run external program, switch on “Run on torrent finished” and enter:")) }
                    pre .copy { "/config/groovelint.sh \"%L\" \"%F\"" }
                }
            }))
            (one(3, html! {
                @if !writable { p .notice { (t!("groovelint may not change files here yet. Allow it in the")) " " a href="/settings" { (t!("settings")) } "." } }
                ol {
                    li { (t!("Create an inbox with the folder Consume.")) " " a href="/inbox" { (t!("To the inboxes")) } }
                    li { (t!("Switch on “MusicBrainz” and “sound” there: downloads often have poor tags. Whatever stays unclear waits for you.")) }
                }
                p { (t!("Tracks you have already are not overwritten. If a whole album comes for one missing track, the others stay in the inbox as unclear, and you can delete them.")) }
            }))
            (one(4, html! {
                ol {
                    li { (t!("Open an album in which something is missing. Its missing tracks are named beside the cover.")) }
                    li { (t!("The arrow searches and hands the best result to the download client. The magnifying glass opens the same search in Prowlarr, where you choose yourself.")) }
                    li { (t!("Look whether the download appears in your client, with the category groovelint.")) }
                    li { (t!("When it is done, it is in the inbox after a few minutes, and then in its place. Under Changes you can undo it.")) }
                }
            }))
            (step(6, &Step { title: t!("If something does not work"), done: false, optional: false }, false, html! {
                dl {
                    dt { (t!("cannot be reached")) } dd { (t!("From one container to another, localhost does not work: take the address of the server or the name of the container. If Prowlarr runs under a path such as /prowlarr, it belongs to the address.")) }
                    dt { (t!("none is surely the right one")) } dd { (t!("groovelint only takes a result whose name has the artist and the title or album, and that is not larger than your limit. Everything else you choose yourself with the magnifying glass.")) }
                    dt { (t!("The download is there, but nothing arrives in groovelint")) } dd { (t!("The client has put it into another folder: check the category in the client, and the volumes of both containers.")) }
                    dt { (t!("Files stay in the inbox")) } dd { (t!("The page of the inbox says why. Often tags are missing, or the track is there already.")) }
                    dt { (t!("The client cannot write, or groovelint cannot move")) } dd { (t!("Both containers may run as different users. But groovelint has to be able to write in the folders of the client: let both use the same group, with PGID or user in their docker-compose.yaml, and let the client create folders that the group may write to. If the folder has the right user already, the container does not know the new volume yet: create it again with docker compose up -d --force-recreate.")) }
                }
            }))
        }
    }
}

pub fn page(app: &App, view: &View, now: &Now, error: Option<&str>) -> Html {
    let c = &view.config;
    super::page(
        "Prowlarr",
        html! {
            (header(app, view, "/prowlarr"))
            main {
                (settings_links(c, "/prowlarr"))
                h1 { "Prowlarr" }
                p .muted { (t!("Prowlarr searches your indexers. groovelint asks it for tracks and albums that are missing, hands the result to your download client, and sorts it when it has arrived. Use it only for sources from which you may download.")) }
                @if let Some(e) = error { p .notice role="alert" { (visible(e)) } }
                @if c.prowlarr.on() {
                    p { (visible(server(&c.prowlarr.url))) ": "
                        @match &now.reached {
                            None => (t!("not asked yet")),
                            Some(Ok(k)) => { (t!("connected")) ", " (t!("{} indexer|{} indexers", k.indexers)) ", " (t!("{} download client|{} download clients", k.clients.len())) }
                            Some(Err(e)) => span .bad { (visible(e)) },
                        }
                    }
                }
                (setup(app, view, now))
                @if !now.orders.is_empty() {
                    h2 #orders { (t!("Searches since the start")) }
                    ul .findings {
                        @for o in &now.orders {
                            li { span { strong { (visible(&o.wish.artist)) " – " (visible(if o.wish.title.is_empty() { &o.wish.album } else { &o.wish.title })) } br; (status(Some(o))) } }
                        }
                    }
                }
            }
        },
    )
}
