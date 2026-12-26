//! Login and password.

use super::*;
use crate::oidc::Oidc;
use groovelint_core::t;

/// `problem`: why the last try has failed. `left`: somebody has just logged out.
pub fn login(app: &App, next: &str, problem: Option<&str>, left: bool) -> Html {
    let oidc = app.login.oidc();
    let query = form_urlencoded::Serializer::new(String::new())
        .append_pair("next", next)
        .finish();
    page(
        t!("Login"),
        html! {
            main .narrow .login {
                h1 { img src="/static/icon.svg" alt="" width="28" height="28"; " " "groovelint" }
                @if let Some(p) = problem { p .notice role="alert" { (visible(p)) } }
                @if let Some(o) = &oidc {
                    p { a .button .primary href={ "/login/oidc?" (query) } { (t!("Log in with {}", visible(o.title()))) } }
                }
                @if app.login.has_password() {
                    @if oidc.is_some() { p .muted { (t!("or with the password")) } }
                    form method="post" action="/login" {
                        input type="hidden" name="next" value=(next);
                        // password managers want a name, too
                        input type="text" name="username" value="groovelint" autocomplete="username" hidden;
                        label { (t!("Password"))
                            input type="password" name="password" autocomplete="current-password" autofocus[oidc.is_none()] required;
                        }
                        button .primary[oidc.is_none()] { (t!("Log in")) }
                    }
                }
                @if let Some((o, url)) = oidc.as_ref().filter(|_| left).and_then(|o| Some((o, app.oidc.end_session(o)?))) {
                    p { small { a href=(url) { (t!("Log out of {}, too", visible(o.title()))) } } }
                }
            }
        },
    )
}

/// The try has failed, everything is as before.
pub fn not_switched_on(problem: &str) -> Html {
    page(
        t!("Not switched on"),
        html! {
            main .narrow {
                h1 { (t!("Not switched on")) }
                p .notice role="alert" { (visible(problem)) }
                p { (t!("Nothing has changed: everybody can log in as before.")) }
                p { a href="/access#oidc" { (t!("Back to the settings")) } " · " a href="/help/login-with-openid-connect" { (t!("Help")) } }
            }
        },
    )
}

/// `here`: the address under which the page was opened. `guest`: who has come through
/// the other service.
pub fn settings(
    app: &App,
    view: &View,
    here: &str,
    guest: Option<&str>,
    problem: Option<&str>,
) -> Html {
    let password = app.login.has_password();
    let oidc = app.login.oidc();
    let old = html! {
        label { (t!("Present password")) input type="password" name="old" autocomplete="current-password" required; }
    };
    page(
        t!("Login"),
        html! {
            (header(app, view, "/access"))
            main .forms {
                (settings_links(&view.config, "/access"))
                h1 { (t!("Login")) }
                @if let Some(p) = problem { p .notice role="alert" { (visible(p)) } }
                @if let (Some(name), Some(o)) = (guest, &oidc) { p { (t!("You are logged in as {} with {}.", name, visible(o.title()))) } }
                @if password {
                    p { (t!("A password is needed. A login lasts 30 days.")) }
                } @else if oidc.is_none() {
                    p { (t!("Everybody who can reach this page can use groovelint and change what you have allowed.")) }
                }
                @if app.login.needed() { form method="post" action="/logout" { button { (t!("Log out")) } } }
                @if app.login.fixed() {
                    p .muted { (t!("The password comes from")) " " code { "GROOVELINT_PASSWORD" } " " (t!("or")) " " code { "GROOVELINT_PASSWORD_FILE" } " " (t!("and is changed there.")) }
                } @else {
                    form method="post" action="/access" {
                        fieldset {
                            legend { @if password { (t!("Change the password")) } @else { (t!("Set a password")) } }
                            input type="text" name="username" value="groovelint" autocomplete="username" hidden;
                            @if password { (old) }
                            label { (t!("New password, at least 8 characters")) input type="password" name="new" autocomplete="new-password" minlength="8" required; }
                            label { (t!("Once more")) input type="password" name="again" autocomplete="new-password" minlength="8" required; }
                            p .muted { (t!("All devices have to log in again. If you forget it: delete")) " " code { "login.json" } " " (t!("beside the database and restart.")) }
                        }
                        button .primary { (t!("Save")) }
                    }
                    @if password {
                        form method="post" action="/access" {
                            fieldset {
                                legend { (t!("Remove the password")) }
                                @match &oidc {
                                    Some(o) => p .muted { (t!("Then only the login with {} is left.", visible(o.title()))) },
                                    None => p .muted { (t!("Then everybody who can reach this page can use groovelint.")) },
                                }
                                input type="hidden" name="remove" value="1";
                                (old)
                                div .actions { button { (t!("Remove")) } }
                            }
                        }
                    }
                }
                (other_service(app, here, &old))
                p .muted { (t!("Scripts and other programs get a key of their own:")) " " a href="/api" { (t!("API")) } }
            }
        },
    )
}

/// Login through Authentik and the like.
fn other_service(app: &App, here: &str, old: &Html) -> Html {
    let (used, draft) = (app.login.oidc(), app.login.draft());
    let password = app.login.has_password();
    let shown = draft.clone().or_else(|| used.clone());
    let secret = shown.as_ref().is_some_and(|o| !o.client_secret.is_empty());
    let public = shown.is_some() && !secret;
    let o = shown.unwrap_or_else(|| Oidc {
        address: here.to_owned(),
        ..Oidc::default()
    });
    let text = |name: &str, title: &str, value: &str, example: &str| {
        html! { label { (title) input .wide type="text" name=(name) value=(value) placeholder=(example) spellcheck="false" autocomplete="off"; } }
    };
    html! {
        h2 #oidc { (t!("Login with another service")) }
        p { (t!("Authentik, Authelia, Keycloak and other services with OpenID Connect can take over the login.")) " "
            a href="/help/login-with-openid-connect" { (t!("Step by step for each of them")) } "." }
        @if let Some(u) = &used {
            p { strong { (t!("In use: {}", visible(u.title()))) } " " span .muted { (visible(&u.issuer)) } }
        }
        @if draft.is_some() {
            div .notice {
                p { strong { (t!("Saved, but not in use yet.")) } " " (t!("Log in once with it. If that works, it is switched on. If not, everything stays as it is.")) }
                p { a .button .primary href="/access/oidc/try" { (t!("Try it and switch it on")) } }
            }
        }
        form method="post" action="/access/oidc" {
            fieldset {
                legend { (t!("Settings of the service")) }
                (text("address", t!("Address of groovelint, as you open it in the browser"), &o.address, "https://music.example.org"))
                div { (t!("Enter this there as redirect URI:")) pre .copy { (visible(&o.redirect_uri())) } }
                (text("issuer", t!("Address of the service (issuer)"), &o.issuer, "https://auth.example.org/application/o/groovelint/"))
                (text("client_id", t!("Client ID"), &o.client_id, ""))
                label { (t!("Client secret")) input .wide type="password" name="client_secret" autocomplete="off" placeholder=[secret.then(|| t!("saved, leave empty to keep it"))]; }
                label .check { input type="checkbox" name="public" value="1" checked[public]; span { (t!("There is no secret (public client)")) } }
                (text("name", t!("Name for the button"), &o.name, "Authentik"))
            }
            fieldset {
                legend { (t!("Who may log in")) }
                p .muted { (t!("One of them is enough. If both are empty, everybody whom the service lets in may log in. Whoever is in may do everything.")) }
                label { (t!("Groups, one per line")) textarea name="groups" rows="2" spellcheck="false" { "\n" (o.groups.join("\n")) } }
                label { (t!("User names, one per line")) textarea name="users" rows="2" spellcheck="false" { "\n" (o.users.join("\n")) } }
                label .check { input type="checkbox" name="auto" value="1" checked[o.auto]; span { (t!("Go to the service at once, without the login page of groovelint")) } }
            }
            details { summary { (t!("Rarely needed")) }
                fieldset {
                    (text("groups_claim", t!("Name of the field with the groups"), &o.groups_claim, "groups"))
                    (text("scopes", t!("Scopes; empty: groovelint chooses"), &o.scopes, "openid profile groups"))
                }
            }
            @if password { (old) }
            div .actions {
                button .primary name="action" value="save" { (t!("Save")) }
                @if draft.is_some() { button name="action" value="drop" formnovalidate { (t!("Discard")) } }
            }
        }
        @if used.is_some() {
            form method="post" action="/access/oidc" {
                fieldset {
                    legend { (t!("Switch the service off")) }
                    @if !password { p .muted { (t!("Then everybody who can reach this page can use groovelint.")) } }
                    @if password { (old) }
                    div .actions { button name="action" value="stop" { (t!("Switch off")) } }
                }
            }
        }
    }
}

/// Opened under a name that others could have given to this server.
pub fn unknown_host(host: &str) -> Html {
    page(
        t!("Set a password"),
        html! {
            main {
                h1 { (t!("Set a password first")) }
                p { (t!("groovelint has no password and does not know the name “{}”. Without a password, any website could pretend to be this server and change your files.", visible(host))) }
                p { (t!("One of these helps:")) }
                ul {
                    li { strong { (t!("Set a password.")) " " } (t!("Open groovelint by its address, such as http://192.168.1.10:3230, and set one under Settings → Login. Or set GROOVELINT_PASSWORD in docker-compose.yaml.")) }
                    li { strong { (t!("Allow this name.")) " " } (t!("Add this to docker-compose.yaml under “environment”, and run “docker compose up -d”:")) pre { "GROOVELINT_HOSTS: " (visible(host)) } }
                }
            }
        },
    )
}
