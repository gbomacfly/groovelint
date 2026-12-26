//! The pages of the setup wizard.

use super::*;
use crate::server::setup::{Shown, Step};
use groovelint_core::t;

pub fn switched_off(feature: Feature) -> Html {
    super::page(
        t!("Switched off"),
        html! {
            main .narrow {
                h1 { (t!("“{}” is switched off", feature.title())) }
                p { (t!("Switch it on in the")) " " a href="/settings" { (t!("settings")) } "." }
                p { a href="/" { (t!("Back to the overview")) } }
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
        t!("Setup"),
        html! {
            (header(app, view, &step.url()))
            main .forms[step != Step::Rules] {
                nav .chips aria-label=(t!("Steps")) {
                    @for (i, x) in steps.iter().enumerate() {
                        a .on[*x == step] href=(x.url()) aria-current=[(*x == step).then_some("step")] { (i + 1) ". " (x.title()) }
                    }
                }
                h1 { @if step == Step::Music { (t!("Welcome to groovelint")) } @else { (step.title()) } }
                @if let Some(e) = &s.error { p .notice role="alert" { strong { (t!("Not saved.")) " " } (visible(e)) } }
                form method="post" action=(step.url()) {
                    (content)
                    div .actions {
                        @if let Some(b) = step.neighbour(c, -1) { a .button href=(b.url()) { (t!("Back")) } }
                        button .primary { @if step == Step::Done { (t!("Show the problems")) } @else { (t!("Next")) } }
                    }
                }
                @if s.first {
                    form method="post" action="/setup-skip" { button { (t!("Skip the setup")) } }
                }
            }
        },
    )
}

fn music(app: &App, s: &Shown) -> Html {
    let any = s.files.iter().any(|n| *n > 0);
    html! {
        p { (t!("A few questions, then you can start. Everything can be changed later, and you can open this setup again from the settings.")) }
        fieldset {
            legend { (t!("Your music")) }
            ul .findings {
                @for (lib, n) in app.libraries.iter().zip(&s.files) {
                    li { span { (visible(&lib.path.to_string_lossy())) } span .muted { (t!("{} files", n)) } }
                }
            }
            @if app.scan_state().running {
                p .muted { (t!("Your music is being read. You need not wait for it.")) }
            } @else if !any {
                p { strong { (t!("No music found.")) " " } (t!("Enter the path to your music in")) " " code { "docker-compose.yaml" }
                    " " (t!("and run")) " " code { "docker compose up -d" } "." }
            }
            p .muted { (t!("groovelint only reads your music until you allow more.")) }
        }
    }
}

fn backup(c: &Config, s: &Shown) -> Html {
    html! {
        p { (t!("Saves the database with everything needed to undo changes, and the settings. Not your music.")) }
        @match &s.backup_folder {
            Some(f) => p { (t!("Backups go to")) " " code { (visible(&f.to_string_lossy())) } "." },
            None => {
                @if c.backup.remotes.is_empty() {
                    p .notice { strong { (t!("There is no target yet.")) " " } (t!("Mount a folder in the container as")) " " code { "/backup" } "." }
                }
            }
        }
        fieldset { legend { (t!("Schedule")) } (backups::schedule(&c.backup, &s.zone)) }
        p .muted { (t!("External targets such as SFTP or S3 are set up later under")) " " strong { (t!("Settings → Backup")) } "." }
    }
}

fn login(app: &App) -> Html {
    html! {
        @if app.login.fixed() {
            p { (t!("The password comes from the environment of the container. There is nothing to do here.")) }
        } @else if app.login.needed() {
            p { (t!("The login is set up. You can change it under")) " " strong { (t!("Settings → Login")) } "." }
        } @else {
            p { (t!("Without a password, everybody who can reach this page can use groovelint. Leave it empty if you do not want one.")) }
            fieldset {
                legend { (t!("Password")) }
                input type="text" name="username" value="groovelint" autocomplete="username" hidden;
                label { (t!("At least 8 characters")) input type="password" name="new" autocomplete="new-password" minlength="8"; }
                label { (t!("Once more")) input type="password" name="again" autocomplete="new-password" minlength="8"; }
            }
        }
    }
}

fn done(app: &App, c: &Config, s: &Shown) -> Html {
    let off: Vec<&str> = c.features_off.iter().map(|f| f.title()).collect();
    html! {
        p { (t!("This is set up:")) }
        ul .findings {
            @for lib in &app.libraries {
                li { span { (visible(&lib.path.to_string_lossy())) }
                    span { @if c.may_write(&lib.path) { (t!("may be changed")) } @else { (t!("is only checked")) } } }
            }
            li { span { (t!("Rules")) } span { (t!("{} of {} on", RULES.len() - c.disabled.len(), RULES.len())) } }
            li { span { (t!("Switched off")) } span { @if off.is_empty() { (t!("nothing")) } @else { (off.join(", ")) } } }
            @if c.has(Feature::Backup) {
                li { span { (t!("Next backup")) } span {
                    @match &s.next_backup { Some(n) => (n), None => (t!("none")) }
                } }
            }
            li { span { (t!("Login")) } span { @if app.login.has_password() { (t!("with password")) } @else if let Some(o) = app.login.oidc() { (visible(o.title())) } @else { (t!("without password")) } } }
        }
        p { (t!("Whatever groovelint changes can be undone under")) " " strong { (t!("Changes")) } "." }
    }
}
