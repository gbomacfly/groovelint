//! Media servers and others that use the same music.

use super::*;
use crate::server::notify::server;
use crate::server::programs::Results;
use groovelint_core::connect::{Kind, Program};
use groovelint_core::t;

/// Where to find what is needed.
fn hint(kind: Kind) -> &'static str {
    match kind {
        Kind::Plex => t!("The key is the X-Plex-Token. In the web app: … next to a track → Get info → View XML; it is at the end of the address."),
        Kind::Jellyfin => t!("The key comes from the Dashboard → API keys."),
        Kind::Emby => t!("The key comes from the settings → Advanced → API keys."),
        Kind::Subsonic => t!("Also for Gonic, Airsonic and others with the API of Subsonic. The user has to be an administrator."),
        Kind::Lidarr => t!("The key is in Lidarr under Settings → General."),
        Kind::MusicAssistant => t!("The key is a long-lived token from the profile of a user in Music Assistant."),
        Kind::Lyrion => t!("User and password only if you have set them."),
        Kind::Kodi => t!("Allow control via HTTP in the settings of Kodi under Services."),
        Kind::Mpd => t!("Without http://, for example mpd:6600."),
        Kind::Webhook => t!("Gets JSON with the changed folders. With a user, the key is a password, otherwise it is sent as a bearer token."),
    }
}

fn form(p: &Program, old: &str) -> Html {
    let new = old.is_empty();
    html! {
        form method="post" action="/programs" autocomplete="off" {
            input type="hidden" name="old" value=(old);
            input type="hidden" name="kind" value=(p.kind.id());
            p .muted { (hint(p.kind)) }
            label { (t!("Name")) input type="text" name="name" value=(p.name) placeholder=(p.kind.title()) spellcheck="false"; }
            label { (t!("Address")) input type="text" name="url" required value=(p.url) placeholder=(p.kind.example()) spellcheck="false"; }
            @if matches!(p.kind, Kind::Subsonic | Kind::Lyrion | Kind::Kodi | Kind::Webhook) {
                label { (t!("User")) input type="text" name="user" required[p.kind.needs_user()] value=(p.user) spellcheck="false" autocomplete="off"; }
            }
            label { (if p.kind.needs_user() || matches!(p.kind, Kind::Lyrion | Kind::Kodi | Kind::Mpd) { t!("Password") } else { t!("Key") })
                input type="password" name="secret" required[new && p.kind.needs_secret()] autocomplete="new-password"
                    placeholder=[(!p.secret.is_empty()).then(|| t!("saved; enter a new one to change it"))];
            }
            @if !p.secret.is_empty() && !p.kind.needs_secret() {
                label .check { input type="checkbox" name="forget"; span { (t!("Remove the saved password")) } }
            }
            @if p.kind.takes_folders() {
                label { (t!("Folders: how groovelint calls them → how {} does", p.kind.title()))
                    textarea name="folders" rows="2" spellcheck="false" placeholder="/music → /data/music" { @for f in &p.folders { (f.here) " → " (f.there) "\n" } }
                }
                p .muted { (t!("Then only changed folders are looked at. Empty: the whole library.")) }
            }
            div .actions { button .primary name="action" value="program" { (t!("Save")) } }
        }
    }
}

pub fn page(app: &App, view: &View, results: &Results, address: &str, error: Option<&str>) -> Html {
    let c = &view.config.connect;
    let button = |name: &str, action: &str, text: &str| {
        html! {
            form method="post" action="/programs" {
                input type="hidden" name="old" value=(name);
                button name="action" value=(action) { (text) }
            }
        }
    };
    super::page(
        t!("Other programs"),
        html! {
            (header(app, view, "/programs"))
            main {
                (settings_links(&view.config, "/programs"))
                h1 { (t!("Other programs")) }
                p .muted { (t!("After groovelint has changed, moved or restored files, it asks these programs to look for changes.")) }
                @if let Some(e) = error { p .notice role="alert" { strong { (t!("Not saved.")) " " } (visible(e)) } }
                div .cards {
                    div {
                        @if c.program.is_empty() { p { (t!("There is no program yet.")) } }
                        @for p in &c.program {
                            section .group {
                                h2 { (visible(&p.name)) }
                                p { @if p.name != p.kind.title() { (p.kind.title()) ", " } (visible(server(&p.url))) }
                                @for f in &p.folders { p .muted { (visible(&f.here)) " → " (visible(&f.there)) } }
                                @match results.get(&p.name) {
                                    None => {},
                                    Some((at, r)) => p {
                                        @let minutes = at.elapsed().as_secs() / 60;
                                        (t!("Last scan")) " " @if minutes == 0 { (t!("just now")) } @else { (t!("{} min ago", minutes)) } ": "
                                        @match r { Ok(()) => (t!("accepted")), Err(e) => span .bad { (visible(e)) } }
                                    }
                                }
                                div .actions { (button(&p.name, "scan", t!("Scan now"))) (button(&p.name, "remove", t!("Remove"))) }
                                details .add { summary { (t!("Edit")) } (form(p, &p.name)) }
                            }
                        }
                        h2 { (t!("Add a program")) }
                        @for kind in Kind::ALL {
                            details .add { summary { (kind.title()) @if kind == Kind::Subsonic { " (Subsonic)" } } (form(&Program { kind, ..Program::default() }, "")) }
                        }
                    }
                    div {
                        form method="post" action="/programs" {
                            fieldset #fixed {
                                legend { (t!("Rules")) }
                                label { (t!("Folders in which nothing is moved, one per line"))
                                    textarea name="fixed" data-folders="whole" rows="3" spellcheck="false" placeholder="/music/Lidarr" { @for f in &c.fixed { (f) "\n" } } }
                                p .muted { (t!("For music that Lidarr manages: it would not find moved files any more and might download them again. Also for recordings of your own to which other programs refer. Folders in it are included. Tags can still be changed. New music from an inbox may still go there.")) }
                                label { (t!("Wait until nothing has changed for so many seconds")) input type="number" name="wait" min="0" max="3600" required value=(c.wait_seconds); }
                                div .actions { button .primary name="action" value="general" { (t!("Save")) } }
                            }
                        }
                        section .group {
                            h2 { (t!("Ask groovelint for a scan")) }
                            p { (t!("Lidarr and others can say that there is new music. That helps where groovelint does not notice it by itself, such as on network drives.")) }
                            @if c.key.is_empty() {
                                div .actions { (button("", "key", t!("Create an address"))) }
                            } @else {
                                p { code .long { (address) "/hook/" (c.key) } }
                                p .muted { (t!("In Lidarr: Settings → Connect → + → Webhook, method POST, with import, upgrade, rename and retag. Whoever knows the address can start a scan, but nothing else.")) }
                                div .actions { (button("", "key", t!("New address"))) (button("", "no-key", t!("Switch off"))) }
                            }
                        }
                    }
                }
            }
        },
    )
}

/// `roots`: folders of Lidarr, their names here, and whether files stay there already.
pub fn scanned(p: &Program, error: Option<&str>, roots: &[(String, Option<String>, bool)]) -> Html {
    let title = match error {
        None => t!("The scan has been started"),
        Some(_) => t!("That did not work"),
    };
    let open: Vec<&String> = roots
        .iter()
        .filter(|r| !r.2)
        .filter_map(|r| r.1.as_ref())
        .collect();
    super::page(
        title,
        html! {
            main .narrow {
                h1 { (title) }
                p {
                    @match error {
                        None => (t!("{} has accepted the request.", visible(&p.name))),
                        Some(e) => (visible(e)),
                    }
                }
                @if !roots.is_empty() {
                    h2 { (t!("Folders of Lidarr")) }
                    ul { @for (there, here, fixed) in roots {
                        li { (visible(there))
                            @match here {
                                Some(h) => { @if h != there { " → " (visible(h)) } @if *fixed { ": " (t!("nothing is moved there")) } }
                                None => { ": " (t!("not in the music folders of groovelint; check the folders")) }
                            }
                        }
                    } }
                    @if !open.is_empty() {
                        form method="post" action="/programs" {
                            @for f in &open { input type="hidden" name="folder" value=(f); }
                            p { (t!("Lidarr would not find moved files any more and might download them again.")) }
                            button .primary name="action" value="fix" { (t!("Move nothing in these folders")) }
                        }
                    }
                }
                p { a href="/programs" { (t!("Back")) } }
            }
        },
    )
}
