//! Who is told about what happens in the background.

use super::*;
use crate::server::notify::{server, Results};
use groovelint_core::notify::{Event, Kind, Target};
use groovelint_core::t;

fn events(t: &Target) -> Html {
    html! {
        @for e in Event::ALL {
            label .check { input type="checkbox" name="event" value=(e.id()) checked[t.events.contains(&e)]; span { (e.title()) } }
        }
    }
}

/// `old`: its name so far, empty for a new one. Addresses that are saved are not shown.
fn form(t: &Target, old: &str) -> Html {
    let saved = t!("saved; enter a new one to change it");
    html! {
        form method="post" action="/notify" autocomplete="off" {
            input type="hidden" name="old" value=(old);
            label { (t!("Name")) input type="text" name="name" required value=(t.name) placeholder=(t!("for example: phone")) spellcheck="false"; }
            label .check { input type="radio" name="kind" value="apprise" checked[t.kind == Kind::Apprise];
                span { "Apprise" br; span .muted { (t!("Telegram, Signal, ntfy, Pushover, mail, Discord and more than a hundred others, through your own Apprise server")) } } }
            label .check { input type="radio" name="kind" value="webhook" checked[t.kind == Kind::Webhook];
                span { "Webhook" br; span .muted { (t!("JSON to any address, for example a webhook of Home Assistant")) } } }
            label { (t!("Address"))
                input .wide type="password" name="url" required[old.is_empty()] autocomplete="new-password" spellcheck="false"
                    placeholder=(if old.is_empty() { "http://apprise:8000/notify/groovelint" } else { saved });
            }
            details open[!t.services.is_empty()] {
                summary { (t!("Services, if Apprise itself has none stored")) }
                p .muted { (t!("The address then ends in /notify/.")) }
                label { (t!("One per line"))
                    textarea name="services" rows="3" spellcheck="false" autocomplete="off" placeholder=(if t.services.is_empty() { "ntfy://ntfy.sh/topic" } else { saved }) {}
                }
                @if !t.services.is_empty() { label .check { input type="checkbox" name="forget"; span { (t!("Remove the saved services")) } } }
            }
            p { strong { (t!("Tell about")) } }
            (events(t))
            div .actions { button .primary name="action" value="target" { (t!("Save")) } }
        }
    }
}

pub fn page(app: &App, view: &View, results: &Results, error: Option<&str>) -> Html {
    let c = &view.config.notify;
    let new = Target {
        events: Event::ALL.to_vec(),
        ..Target::default()
    };
    let button = |name: &str, action: &str, text: &str| {
        html! {
            form method="post" action="/notify" {
                input type="hidden" name="old" value=(name);
                button name="action" value=(action) { (text) }
            }
        }
    };
    super::page(
        t!("Notifications"),
        html! {
            (header(app, view, "/notify"))
            main {
                (settings_links(&view.config, "/notify"))
                h1 { (t!("Notifications")) }
                p .muted { (t!("groovelint sends a message when something has happened in the background: new files sorted, unclear files in an inbox, problems, a failed backup. Messages name files and folders.")) }
                @if let Some(e) = error { p .notice role="alert" { strong { (t!("Not saved.")) " " } (visible(e)) } }
                div .cards {
                    div {
                        @if c.target.is_empty() { p { (t!("There is no target yet.")) } }
                        @for t in &c.target {
                            section .group {
                                h2 { (visible(&t.name)) }
                                p { @if t.kind == Kind::Apprise { "Apprise" } @else { "Webhook" } ", " (visible(server(&t.url))) }
                                @match results.get(&t.name) {
                                    None => {},
                                    Some((at, r)) => p {
                                        @let minutes = at.elapsed().as_secs() / 60;
                                        (t!("Last message")) " " @if minutes == 0 { (t!("just now")) } @else { (t!("{} min ago", minutes)) } ": "
                                        @match r { Ok(()) => (t!("arrived")), Err(e) => span .bad { (visible(e)) } }
                                    }
                                }
                                @if t.events.is_empty() { p .muted { (t!("Nothing is chosen, so nothing is sent.")) } }
                                ul .rules-of { @for e in &t.events { li { (e.title()) } } }
                                div .actions { (button(&t.name, "test", t!("Send a test"))) (button(&t.name, "remove", t!("Remove"))) }
                                details .add { summary { (t!("Edit")) } (form(t, &t.name)) }
                            }
                        }
                        details .add open[c.target.is_empty()] { summary { (t!("New target")) } (form(&new, "")) }
                    }
                    form method="post" action="/notify" {
                        fieldset {
                            legend { (t!("For all messages")) }
                            label { (t!("Collect for so many minutes, so that ten new albums are one message")) input type="number" name="bundle" min="0" max="1440" required value=(c.bundle_minutes); }
                            label { (t!("Language")) " "
                                select name="language" {
                                    @for l in i18n::languages() { option value=(l.code) lang=(l.code) selected[c.language().or(i18n::current()).map_or("en", |x| &x.code) == l.code] { (l.name) } }
                                }
                            }
                            label { (t!("Address of groovelint, for links")) input .wide type="text" name="address" value=(c.address) placeholder="http://192.168.1.10:3230" spellcheck="false"; }
                            p .muted { (t!("As your phone reaches it. Empty: messages have no link.")) }
                            div .actions { button .primary name="action" value="general" { (t!("Save")) } }
                        }
                    }
                }
            }
        },
    )
}

pub fn tested(name: &str, error: Option<&str>) -> Html {
    let title = match error {
        None => t!("Sent"),
        Some(_) => t!("It did not arrive"),
    };
    super::page(
        title,
        html! {
            main .narrow {
                h1 { (title) }
                p {
                    @match error {
                        None => (t!("The test to {} has been accepted. Look whether it has arrived.", visible(name))),
                        Some(e) => (visible(e)),
                    }
                }
                p { a href="/notify" { (t!("Back")) } }
            }
        },
    )
}
