//! Files with information for media centres.

use super::*;
use crate::server::nfo::Todo;
use groovelint_core::t;

/// `done`: there was nothing to write.
pub fn page(app: &App, view: &View, done: Option<&Todo>) -> Html {
    let c = &view.config.nfo;
    let may = app.libraries.iter().any(|l| view.config.may_write(&l.path));
    super::page(
        t!("NFO files"),
        html! {
            (header(app, view, "/nfo"))
            main {
                h1 { (t!("NFO files")) }
                p .muted { (t!("Small files beside the music with title, artist, genres, year, tracks, a text and the IDs of MusicBrainz. Jellyfin, Emby and Kodi read them, all three in the same format.")) }
                @if !may { p .notice { (t!("groovelint may not change files yet.")) " " a href="/settings#writable" { (t!("Allow it in the settings")) } } }
                @if let Some(d) = done {
                    p .success role="status" {
                        (t!("There is nothing to write. Files as they should be: {}.", d.fine))
                        @if d.foreign > 0 { " " (t!("Files of others that stay: {}.", d.foreign)) }
                    }
                }
                form method="post" action="/nfo" {
                    div .cards {
                        fieldset {
                            legend { (t!("What is written")) }
                            label .check { input type="checkbox" name="albums" checked[c.albums]; span { code { "album.nfo" } br; span .muted { (t!("In the folder of every album, if nothing else is in there")) } } }
                            label .check { input type="checkbox" name="artists" checked[c.artists]; span { code { "artist.nfo" } br; span .muted { (t!("In folders that bear the name of the artist and only hold albums by them")) } } }
                            label .check { input type="checkbox" name="replace" checked[c.replace]; span { (t!("Also replace files that others have written")) br; span .muted { (t!("Such as Jellyfin or Kodi themselves. Off, they stay as they are.")) } } }
                            (folder_input(""))
                            div .actions {
                                button .primary name="action" value="preview" disabled[!may] { (t!("Preview")) }
                                button name="action" value="save" { (t!("Only save")) }
                            }
                        }
                        div {
                            fieldset {
                                legend { (t!("Without asking")) }
                                label .check { input type="checkbox" name="automatic" checked[c.automatic]; span { (t!("Write and renew them after every scan")) br; span .muted { (t!("What it does appears under “Changes” and can be undone.")) } } }
                            }
                            section .group {
                                h2 { (t!("Texts and IDs")) }
                                p { (t!("They come from what groovelint has already looked up: for artists and albums whose page in the library you have opened. Nothing is sent for the files themselves.")) }
                                @if !view.config.online.enabled { p { a href="/settings#online" { (t!("Switch on information from the internet")) } } }
                            }
                            section .group {
                                h2 { (t!("In the other program")) }
                                ul {
                                    li { strong { "Jellyfin, Emby" } ": " (t!("Dashboard → Libraries → your music library → tick “Nfo” among the metadata readers. If the program saves NFO files itself, choose who does it: groovelint leaves its files alone.")) }
                                    li { strong { "Kodi" } ": " (t!("Reads them when it looks for information on artists and albums.")) }
                                }
                                p .muted { (t!("Titles and names in the tags of the music count more than NFO files, so tags remain the most important thing.")) }
                            }
                        }
                    }
                }
            }
        },
    )
}
