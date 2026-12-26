//! Login and password.

use super::*;

pub fn login(next: &str, wrong: bool) -> Html {
    page(
        "Login",
        html! {
            main .narrow .login {
                h1 { img src="/static/icon.svg" alt="" width="28" height="28"; " groovelint" }
                @if wrong { p .notice role="alert" { "This password is wrong." } }
                form method="post" action="/login" {
                    input type="hidden" name="next" value=(next);
                    // password managers want a name, too
                    input type="text" name="username" value="groovelint" autocomplete="username" hidden;
                    label { "Password"
                        input type="password" name="password" autocomplete="current-password" autofocus required;
                    }
                    button .primary { "Log in" }
                }
            }
        },
    )
}

pub fn settings(app: &App, view: &View) -> Html {
    let on = app.login.needed();
    let old = html! {
        label { "Present password" input type="password" name="old" autocomplete="current-password" required; }
    };
    page(
        "Login",
        html! {
            (header(app, view, "/access"))
            main .forms {
                (settings_links(&view.config, "/access"))
                h1 { "Login" }
                @if on {
                    p { "A password is needed. A login lasts 30 days." }
                    form method="post" action="/logout" { button { "Log out" } }
                } @else {
                    p { "Everybody who can reach this page can use groovelint and change what you have allowed." }
                }
                @if app.login.fixed() {
                    p .muted { "The password comes from " code { "GROOVELINT_PASSWORD" } " or " code { "GROOVELINT_PASSWORD_FILE" } " and is changed there." }
                } @else {
                    form method="post" action="/access" {
                        fieldset {
                            legend { @if on { "Change the password" } @else { "Set a password" } }
                            input type="text" name="username" value="groovelint" autocomplete="username" hidden;
                            @if on { (old) }
                            label { "New password, at least 8 characters" input type="password" name="new" autocomplete="new-password" minlength="8" required; }
                            label { "Once more" input type="password" name="again" autocomplete="new-password" minlength="8" required; }
                            p .muted { "All devices have to log in again. If you forget it: delete " code { "login.json" } " beside the database and restart." }
                        }
                        button .primary { "Save" }
                    }
                    @if on {
                        form method="post" action="/access" {
                            fieldset {
                                legend { "Switch the login off" }
                                input type="hidden" name="remove" value="1";
                                (old)
                                div .actions { button { "Switch off" } }
                            }
                        }
                    }
                }
                p .muted { "For scripts: " code { "curl -u x:PASSWORD …/api/report" } }
            }
        },
    )
}

/// Opened under a name that others could have given to this server.
pub fn unknown_host(host: &str) -> Html {
    page(
        "Set a password",
        html! {
            main {
                h1 { "Set a password first" }
                p { "groovelint has no password and does not know the name “" (visible(host)) "”. Without a password, any website could pretend to be this server and change your files." }
                p { "One of these helps:" }
                ul {
                    li { strong { "Set a password. " } "Open groovelint by its address, such as http://192.168.1.10:3230, and set one under Settings → Login. Or set GROOVELINT_PASSWORD in docker-compose.yaml." }
                    li { strong { "Allow this name. " } "Add this to docker-compose.yaml under “environment”, and run “docker compose up -d”:" pre { "GROOVELINT_HOSTS: " (visible(host)) } }
                }
            }
        },
    )
}
