//! The page for backups.

use super::*;
use crate::server::backups::Shown;
use groovelint_core::config::{Backup, Every};
use groovelint_core::t;

pub fn tested() -> Html {
    super::page(
        t!("It works"),
        html! {
            main .narrow {
                h1 { (t!("It works")) }
                p { (t!("A small file was written, read and removed again.")) }
                p { a href="/backup" { (t!("Back")) } }
            }
        },
    )
}

pub fn page(app: &App, view: &View, s: &Shown) -> Html {
    let c = &view.config.backup;
    let state = &s.backups.state;
    let targets = s.folder.is_some() || !c.remotes.is_empty();
    let last = |name: &str| state.targets.iter().find(|t| t.name == name);
    let result = |name: &str| {
        html! {
            @match last(name) {
                None => span .muted { (t!("no backup yet")) },
                Some(t) => {
                    @if let Some(e) = &t.error { span .bad { (t!("failed: {}", visible(e))) } br; }
                    @match t.good {
                        Some(g) => span .muted { (t!("last good one {}", ago(g))) },
                        None => span .muted { (t!("no good one yet")) },
                    }
                }
            }
        }
    };
    let button = |action: &str, target: &str, text: &str| {
        html! {
            form method="post" action=(action) {
                input type="hidden" name="target" value=(target);
                button { (text) }
            }
        }
    };
    super::page(
        t!("Backup"),
        html! {
            (header(app, view, "/backup"))
            main {
                (settings_links(&view.config, "/backup"))
                h1 { (t!("Backup")) }
                p .muted {
                    (t!("The database with the whole undo history and old covers, the exceptions and the settings. Not included: your music, the password of groovelint and the access data of external targets. Keys of services and addresses for notifications are part of the settings, so keep backups in a safe place."))
                }
                @if let Some(e) = &state.error { p .notice { strong { (t!("The last backup failed.")) " " } (visible(e)) } }
                @if !targets {
                    p .notice {
                        strong { (t!("There is no target yet.")) " " }
                        (t!("Mount a folder in the container as")) " " code { "/backup" } " " (t!("or add an external target below."))
                    }
                }
                @if s.backups.running {
                    p .progress role="status" { strong #backup-running { (t!("A backup is being made.")) } }
                } @else if targets {
                    form method="post" action="/backup/now" { button .primary { (t!("Back up now")) } }
                    @if let Some(n) = &s.next { p .muted { (t!("Next: {} ({})", n, s.zone)) } }
                }

                div .cards {
                div {
                h2 { (t!("Targets")) }
                ul .findings {
                    @if let Some(f) = &s.folder {
                        @let name = f.to_string_lossy();
                        li { span { strong { (t!("Folder {}", visible(&name))) } br; (result(&name)) } }
                    }
                    @for r in &c.remotes {
                        li {
                            span { strong { (visible(r)) } br; (result(r)) }
                            span .actions { (button("/backup/test", r, t!("Test"))) (button("/backup/remove", r, t!("Remove"))) }
                        }
                    }
                }

                @if !s.files.is_empty() {
                    h2 { (t!("Backups in the folder")) }
                    ul .findings {
                        @for (name, time, bytes) in &s.files {
                            li { a href={ "/backup/file/" (name) } { (name) } span .muted { (ago(*time)) ", " (super::bytes(*bytes)) } }
                        }
                    }
                    p .muted {
                        (t!("To restore one, stop groovelint and run:")) " "
                        code { "docker compose run --rm groovelint restore /backup/NAME" }
                    }
                }
                }
                div {
                form method="post" action="/backup" {
                    fieldset {
                        legend { (t!("Schedule")) }
                        (schedule(c, &s.zone))
                        div .actions { button .primary { (t!("Save")) } }
                    }
                }
                (add(s))
                }
                }
            }
        },
    )
}

pub fn schedule(c: &Backup, zone: &str) -> Html {
    html! {
        label { (t!("Make a backup")) " "
            select name="every" {
                option value="day" selected[c.every == Every::Day] { (t!("every day")) }
                option value="week" selected[c.every == Every::Week] { (t!("every Sunday")) }
                option value="never" selected[c.every == Every::Never] { (t!("only by hand")) }
            }
            " " (t!("at")) " " input type="time" name="time" value=(c.time) required;
        }
        p .muted { (t!("Time zone: {}. Set it with the environment variable", zone)) " " code { "TZ" } (t!(", for example Europe/Berlin.")) }
        div .keep {
            label { (t!("Days")) input type="number" name="keep_days" min="0" max="999" value=(c.keep_days) required; }
            label { (t!("Weeks")) input type="number" name="keep_weeks" min="0" max="999" value=(c.keep_weeks) required; }
            label { (t!("Months")) input type="number" name="keep_months" min="0" max="999" value=(c.keep_months) required; }
        }
        p .muted { (t!("The last backup of each of so many days, weeks and months is kept, older ones are removed.")) }
    }
}

fn add(s: &Shown) -> Html {
    let Some(known) = &s.known else {
        return html! {
            h2 { (t!("External targets")) }
            p { (t!("SFTP, S3, WebDAV, SMB, Google Drive and many others work through rclone. Use the image")) " "
                code { "ghcr.io/gbomacfly/groovelint:latest-rclone" } (t!(", or install rclone if you run groovelint without Docker.")) }
        };
    };
    let common = html! {
        label { (t!("Name, letters and digits")) input type="text" name="name" pattern="[A-Za-z0-9][A-Za-z0-9_.\\-]*" required; }
    };
    let open = |kind: &str, title: &str, inside: Html| {
        html! {
            details .add {
                summary { (title) }
                form method="post" action="/backup/add" autocomplete="off" {
                    input type="hidden" name="kind" value=(kind);
                    (inside)
                    div .actions { button .primary { (t!("Add")) } }
                }
            }
        }
    };
    html! {
        h2 { (t!("Add an external target")) }
        (open("sftp", t!("SFTP (server with SSH, NAS)"), html! {
            (common)
            label { (t!("Server")) input type="text" name="host" required; }
            label { (t!("Port")) input type="number" name="port" min="1" max="65535" placeholder="22"; }
            label { (t!("User")) input type="text" name="user" required; }
            label { (t!("Password")) input type="password" name="password" autocomplete="new-password"; }
            label { (t!("or private key, without a passphrase")) textarea name="key" rows="4" placeholder="-----BEGIN OPENSSH PRIVATE KEY-----" {} }
            label { (t!("Folder on the server")) input type="text" name="path" placeholder="backup/groovelint"; }
            label { (t!("Host key, recommended")) textarea name="host_key" rows="2" placeholder=(t!("Output of: ssh-keyscan SERVER")) {} }
            p .muted { (t!("Without the host key, groovelint cannot notice if another computer pretends to be your server.")) }
        }))
        (open("s3", t!("S3 (AWS, MinIO, Backblaze, Hetzner and others)"), html! {
            (common)
            label { (t!("Endpoint, empty for AWS")) input type="text" name="endpoint" placeholder="https://s3.example.org"; }
            label { (t!("Region")) input type="text" name="region" placeholder="eu-central-1"; }
            label { (t!("Access key")) input type="text" name="access_key" required; }
            label { (t!("Secret key")) input type="password" name="secret_key" autocomplete="new-password" required; }
            label { (t!("Bucket and folder")) input type="text" name="path" placeholder="bucket/groovelint" required; }
        }))
        (open("known", t!("Everything else rclone can do"), html! {
            p { (t!("WebDAV, Nextcloud, SMB, Google Drive, Dropbox, encryption and more. Set it up once with")) " "
                code { "docker exec -it groovelint rclone config" } (t!(", then choose it here.")) }
            @if known.is_empty() { p .muted { (t!("rclone knows no targets yet.")) } } @else {
                label { (t!("Target")) " " select name="name" { @for k in known { option value=(k) { (k) } } } }
                label { (t!("Folder")) input type="text" name="path" placeholder="backup/groovelint"; }
            }
        }))
    }
}
