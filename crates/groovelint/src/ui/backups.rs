//! The page for backups.

use super::*;
use crate::server::backups::Shown;
use groovelint_core::config::Every;

fn size(bytes: u64) -> String {
    match bytes {
        0..=1_048_575 => format!("{} KB", bytes.div_ceil(1024)),
        _ => format!("{:.1} MB", bytes as f64 / 1_048_576.0),
    }
}

pub fn tested() -> Html {
    super::page(
        "It works",
        html! {
            main .narrow {
                h1 { "It works" }
                p { "A small file was written, read and removed again." }
                p { a href="/backup" { "Back" } }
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
                None => span .muted { "no backup yet" },
                Some(t) => {
                    @if let Some(e) = &t.error { span .bad { "failed: " (visible(e)) } br; }
                    @match t.good {
                        Some(g) => span .muted { "last good one " (ago(g)) },
                        None => span .muted { "no good one yet" },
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
        "Backup",
        html! {
            (header(app, view, "/backup"))
            main .narrow {
                (settings_links("/backup"))
                h1 { "Backup" }
                p .muted {
                    "The database with the whole undo history and old covers, the exceptions and the settings. "
                    "Not included: your music, passwords and the access data of external targets."
                }
                @if let Some(e) = &state.error { p .notice { strong { "The last backup failed. " } (visible(e)) } }
                @if !targets {
                    p .notice {
                        strong { "There is no target yet. " }
                        "Mount a folder in the container as " code { "/backup" } " or add an external target below."
                    }
                }
                @if s.backups.running {
                    p .progress role="status" { strong #backup-running { "A backup is being made." } }
                } @else if targets {
                    form method="post" action="/backup/now" { button .primary { "Back up now" } }
                    @if let Some(n) = &s.next { p .muted { "Next: " (n) " (" (s.zone) ")" } }
                }

                h2 { "Targets" }
                ul .findings {
                    @if let Some(f) = &s.folder {
                        @let name = f.to_string_lossy();
                        li { span { strong { "Folder " (visible(&name)) } br; (result(&name)) } }
                    }
                    @for r in &c.remotes {
                        li {
                            span { strong { (visible(r)) } br; (result(r)) }
                            span .actions { (button("/backup/test", r, "Test")) (button("/backup/remove", r, "Remove")) }
                        }
                    }
                }

                form method="post" action="/backup" {
                    fieldset {
                        legend { "Schedule" }
                        label { "Make a backup "
                            select name="every" {
                                option value="day" selected[c.every == Every::Day] { "every day" }
                                option value="week" selected[c.every == Every::Week] { "every Sunday" }
                                option value="never" selected[c.every == Every::Never] { "only by hand" }
                            }
                            " at " input type="time" name="time" value=(c.time) required;
                        }
                        p .muted { "Time zone: " (s.zone) ". Set it with the environment variable " code { "TZ" } ", for example Europe/Berlin." }
                        div .keep {
                            label { "Days" input type="number" name="keep_days" min="0" max="999" value=(c.keep_days) required; }
                            label { "Weeks" input type="number" name="keep_weeks" min="0" max="999" value=(c.keep_weeks) required; }
                            label { "Months" input type="number" name="keep_months" min="0" max="999" value=(c.keep_months) required; }
                        }
                        p .muted { "The last backup of each of so many days, weeks and months is kept, older ones are removed." }
                        div .actions { button .primary { "Save" } }
                    }
                }
                (add(s))
                @if !s.files.is_empty() {
                    h2 { "Backups in the folder" }
                    ul .findings {
                        @for (name, time, bytes) in &s.files {
                            li { a href={ "/backup/file/" (name) } { (name) } span .muted { (ago(*time)) ", " (size(*bytes)) } }
                        }
                    }
                    p .muted {
                        "To restore one, stop groovelint and run: "
                        code { "docker compose run --rm groovelint restore /backup/NAME" }
                    }
                }
            }
        },
    )
}

fn add(s: &Shown) -> Html {
    let Some(known) = &s.known else {
        return html! {
            h2 { "External targets" }
            p { "SFTP, S3, WebDAV, SMB, Google Drive and many others work through rclone. Use the image "
                code { "ghcr.io/gbomacfly/groovelint:latest-rclone" } ", or install rclone if you run groovelint without Docker." }
        };
    };
    let common = html! {
        label { "Name, letters and digits" input type="text" name="name" pattern="[A-Za-z0-9][A-Za-z0-9_.\\-]*" required; }
    };
    let open = |kind: &str, title: &str, inside: Html| {
        html! {
            details .add {
                summary { (title) }
                form method="post" action="/backup/add" autocomplete="off" {
                    input type="hidden" name="kind" value=(kind);
                    (inside)
                    div .actions { button .primary { "Add" } }
                }
            }
        }
    };
    html! {
        h2 { "Add an external target" }
        (open("sftp", "SFTP (server with SSH, NAS)", html! {
            (common)
            label { "Server" input type="text" name="host" required; }
            label { "Port" input type="number" name="port" min="1" max="65535" placeholder="22"; }
            label { "User" input type="text" name="user" required; }
            label { "Password" input type="password" name="password" autocomplete="new-password"; }
            label { "or private key, without a passphrase" textarea name="key" rows="4" placeholder="-----BEGIN OPENSSH PRIVATE KEY-----" {} }
            label { "Folder on the server" input type="text" name="path" placeholder="backup/groovelint"; }
            label { "Host key, recommended" textarea name="host_key" rows="2" placeholder="Output of: ssh-keyscan SERVER" {} }
            p .muted { "Without the host key, groovelint cannot notice if another computer pretends to be your server." }
        }))
        (open("s3", "S3 (AWS, MinIO, Backblaze, Hetzner and others)", html! {
            (common)
            label { "Endpoint, empty for AWS" input type="text" name="endpoint" placeholder="https://s3.example.org"; }
            label { "Region" input type="text" name="region" placeholder="eu-central-1"; }
            label { "Access key" input type="text" name="access_key" required; }
            label { "Secret key" input type="password" name="secret_key" autocomplete="new-password" required; }
            label { "Bucket and folder" input type="text" name="path" placeholder="bucket/groovelint" required; }
        }))
        (open("known", "Everything else rclone can do", html! {
            p { "WebDAV, Nextcloud, SMB, Google Drive, Dropbox, encryption and more. Set it up once with "
                code { "docker exec -it groovelint rclone config" } ", then choose it here." }
            @if known.is_empty() { p .muted { "rclone knows no targets yet." } } @else {
                label { "Target " select name="name" { @for k in known { option value=(k) { (k) } } } }
                label { "Folder" input type="text" name="path" placeholder="backup/groovelint"; }
            }
        }))
    }
}
