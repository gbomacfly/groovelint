//! Login and password.

use super::*;
use groovelint_core::t;

pub fn login(next: &str, wrong: bool) -> Html {
    page(
        t!("Login"),
        html! {
            main .narrow .login {
                h1 { img src="/static/icon.svg" alt="" width="28" height="28"; " " "groovelint" }
                @if wrong { p .notice role="alert" { (t!("This password is wrong.")) } }
                form method="post" action="/login" {
                    input type="hidden" name="next" value=(next);
                    // password managers want a name, too
                    input type="text" name="username" value="groovelint" autocomplete="username" hidden;
                    label { (t!("Password"))
                        input type="password" name="password" autocomplete="current-password" autofocus required;
                    }
                    button .primary { (t!("Log in")) }
                }
            }
        },
    )
}

pub fn settings(app: &App, view: &View) -> Html {
    let on = app.login.needed();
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
                @if on {
                    p { (t!("A password is needed. A login lasts 30 days.")) }
                    form method="post" action="/logout" { button { (t!("Log out")) } }
                } @else {
                    p { (t!("Everybody who can reach this page can use groovelint and change what you have allowed.")) }
                }
                @if app.login.fixed() {
                    p .muted { (t!("The password comes from")) " " code { "GROOVELINT_PASSWORD" } " " (t!("or")) " " code { "GROOVELINT_PASSWORD_FILE" } " " (t!("and is changed there.")) }
                } @else {
                    form method="post" action="/access" {
                        fieldset {
                            legend { @if on { (t!("Change the password")) } @else { (t!("Set a password")) } }
                            input type="text" name="username" value="groovelint" autocomplete="username" hidden;
                            @if on { (old) }
                            label { (t!("New password, at least 8 characters")) input type="password" name="new" autocomplete="new-password" minlength="8" required; }
                            label { (t!("Once more")) input type="password" name="again" autocomplete="new-password" minlength="8" required; }
                            p .muted { (t!("All devices have to log in again. If you forget it: delete")) " " code { "login.json" } " " (t!("beside the database and restart.")) }
                        }
                        button .primary { (t!("Save")) }
                    }
                    @if on {
                        form method="post" action="/access" {
                            fieldset {
                                legend { (t!("Switch the login off")) }
                                input type="hidden" name="remove" value="1";
                                (old)
                                div .actions { button { (t!("Switch off")) } }
                            }
                        }
                    }
                }
                p .muted { (t!("For scripts:")) " " code { "curl -u x:PASSWORD …/api/report" } }
            }
        },
    )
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
