//! The pages of the setup wizard.

use super::*;
use crate::server::setup::{Shown, Step};

pub fn switched_off(feature: Feature) -> Html {
    super::page(
        "Switched off",
        html! {
            main .narrow {
                h1 { "“" (feature.title()) "” is switched off" }
                p { "Switch it on in the " a href="/settings" { "settings" } "." }
                p { a href="/" { "Back to the overview" } }
            }
        },
    )
}

pub fn page(app: &App, view: &View, s: &Shown) -> Html {
    let c = &view.config;
    let step = s.step;
    let steps = Step::all(c);
    let content = match step {
        Step::Music => music(app, s),
        Step::Changes => writable_fields(app, c),
        Step::Features => feature_fields(c),
        Step::Rules => html! { div .cards { (rule_fields(c)) (tag_fields(c)) } },
        Step::Backup => backup(c, s),
        Step::Login => login(app),
        Step::Done => done(app, c, s),
    };
    super::page(
        "Setup",
        html! {
            (header(app, view, &step.url()))
            main .forms[step != Step::Rules] {
                nav .chips aria-label="Steps" {
                    @for (i, x) in steps.iter().enumerate() {
                        a .on[*x == step] href=(x.url()) aria-current=[(*x == step).then_some("step")] { (i + 1) ". " (x.title()) }
                    }
                }
                h1 { @if step == Step::Music { "Welcome to groovelint" } @else { (step.title()) } }
                @if let Some(e) = &s.error { p .notice role="alert" { strong { "Not saved. " } (visible(e)) } }
                form method="post" action=(step.url()) {
                    (content)
                    div .actions {
                        @if let Some(b) = step.neighbour(c, -1) { a .button href=(b.url()) { "Back" } }
                        button .primary { @if step == Step::Done { "Show the problems" } @else { "Next" } }
                    }
                }
                @if s.first {
                    form method="post" action="/setup-skip" { button { "Skip the setup" } }
                }
            }
        },
    )
}

fn music(app: &App, s: &Shown) -> Html {
    let any = s.files.iter().any(|n| *n > 0);
    html! {
        p { "A few questions, then you can start. Everything can be changed later, and you can open this setup again from the settings." }
        fieldset {
            legend { "Your music" }
            ul .findings {
                @for (lib, n) in app.libraries.iter().zip(&s.files) {
                    li { span { (visible(&lib.path.to_string_lossy())) } span .muted { (n) " files" } }
                }
            }
            @if app.scan_state().running {
                p .muted { "Your music is being read. You need not wait for it." }
            } @else if !any {
                p { strong { "No music found. " } "Enter the path to your music in " code { "docker-compose.yaml" }
                    " and run " code { "docker compose up -d" } "." }
            }
            p .muted { "groovelint only reads your music until you allow more." }
        }
    }
}

fn backup(c: &Config, s: &Shown) -> Html {
    html! {
        p { "Saves the database with everything needed to undo changes, and the settings. Not your music." }
        @match &s.backup_folder {
            Some(f) => p { "Backups go to " code { (visible(&f.to_string_lossy())) } "." },
            None => {
                @if c.backup.remotes.is_empty() {
                    p .notice { strong { "There is no target yet. " } "Mount a folder in the container as " code { "/backup" } "." }
                }
            }
        }
        fieldset { legend { "Schedule" } (backups::schedule(&c.backup, &s.zone)) }
        p .muted { "External targets such as SFTP or S3 are set up later under " strong { "Settings → Backup" } "." }
    }
}

fn login(app: &App) -> Html {
    html! {
        @if app.login.fixed() {
            p { "The password comes from the environment of the container. There is nothing to do here." }
        } @else if app.login.needed() {
            p { "A password is set. You can change it under " strong { "Settings → Login" } "." }
        } @else {
            p { "Without a password, everybody who can reach this page can use groovelint. Leave it empty if you do not want one." }
            fieldset {
                legend { "Password" }
                input type="text" name="username" value="groovelint" autocomplete="username" hidden;
                label { "At least 8 characters" input type="password" name="new" autocomplete="new-password" minlength="8"; }
                label { "Once more" input type="password" name="again" autocomplete="new-password" minlength="8"; }
            }
        }
    }
}

fn done(app: &App, c: &Config, s: &Shown) -> Html {
    let off: Vec<&str> = c.features_off.iter().map(|f| f.title()).collect();
    html! {
        p { "This is set up:" }
        ul .findings {
            @for lib in &app.libraries {
                li { span { (visible(&lib.path.to_string_lossy())) }
                    span { @if c.may_write(&lib.path) { "may be changed" } @else { "is only checked" } } }
            }
            li { span { "Rules" } span { (RULES.len() - c.disabled.len()) " of " (RULES.len()) " on" } }
            li { span { "Switched off" } span { @if off.is_empty() { "nothing" } @else { (off.join(", ")) } } }
            @if c.has(Feature::Backup) {
                li { span { "Next backup" } span {
                    @match &s.next_backup { Some(n) => (n), None => "none" }
                } }
            }
            li { span { "Login" } span { @if app.login.needed() { "with password" } @else { "without password" } } }
        }
        p { "Whatever groovelint changes can be undone under " strong { "Changes" } "." }
    }
}
