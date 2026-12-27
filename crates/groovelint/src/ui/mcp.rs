//! How to connect an assistant, and what it may do then.

use super::api::{about, facts, title};
use super::*;
use crate::keys::Right;
use crate::server::mcp::TOOLS;

/// `new`: a key that has just been created, or why there is none.
pub fn page(app: &App, view: &View, address: &str, new: Option<&Result<String, String>>) -> Html {
    let keys = app.keys.all();
    let key = match new {
        Some(Ok(key)) => key.as_str(),
        _ => "KEY",
    };
    let http = format!(
        "claude mcp add --transport http groovelint {address}/mcp --header \"Authorization: Bearer {key}\""
    );
    let desktop = serde_json::json!({ "mcpServers": { "groovelint": {
        "command": "/usr/local/bin/groovelint",
        "args": ["mcp", "--url", address],
        "env": { "GROOVELINT_KEY": key },
    }}});
    let desktop = serde_json::to_string_pretty(&desktop).unwrap_or_default();
    super::page(
        "MCP",
        html! {
            (header(app, view, "/ai"))
            main {
                (settings_links(&view.config, "/ai"))
                h1 { (t!("MCP for assistants")) }
                p .muted { (t!("Connect Claude or another assistant that speaks MCP. Then you can ask in your own words: “Which albums of the nineties have no cover?” or “Give the live albums proper titles”. The assistant prepares changes as a preview, and you decide.")) }
                @match new {
                    Some(Ok(key)) => div .notice role="status" {
                        strong { (t!("This is the new key. Copy it now, it is not shown again.")) }
                        pre .copy { (key) }
                        p { (t!("It is already filled in below.")) }
                    },
                    Some(Err(e)) => p .notice role="alert" { strong { (t!("Not saved.")) " " } (e) },
                    None => {}
                }
                section .group {
                    h2 { "1. " (t!("Create a key")) }
                    form .new-key method="post" action="/ai" autocomplete="off" {
                        label { (t!("Name")) input type="text" name="name" required maxlength="60" value="Claude" spellcheck="false"; }
                        fieldset {
                            legend { (t!("What it may do")) }
                            @for r in Right::ALL {
                                label .check { input type="radio" name="right" value=(r.id()) checked[r == Right::Run];
                                    span { (title(r)) @if r == Right::Run { " – " (t!("recommended")) } br; span .muted { (about(r)) } } }
                            }
                        }
                        div .actions { button .primary { (t!("Create a key")) } }
                    }
                    @if !keys.is_empty() {
                        h3 #keys { (t!("Your keys")) }
                        p .muted { (t!("A changed right counts at once. The key stays the same.")) }
                        @for k in &keys { div .key { (facts(k, "ai")) } }
                        p { a href="/api#keys" { (t!("Delete keys")) } }
                    }
                }
                section .group {
                    h2 { "2. " (t!("Connect the assistant")) }
                    @if !matches!(new, Some(Ok(_))) {
                        p { (t!("Put your key in place of KEY.")) " "
                            @if !keys.is_empty() { a href="/api#keys" { (t!("Your keys")) } ". " }
                            span .muted { (t!("groovelint shows a key only once, when it is created, and cannot show it again. If you no longer have it, create a new one above.")) } }
                    }
                    h3 { "Claude Code" }
                    pre .copy { (http) }
                    h3 { "Claude Desktop" }
                    p { (t!("Claude Desktop starts a small program on your computer that talks to groovelint. Take groovelint for your system from the")) " " a href="https://github.com/gbomacfly/groovelint/releases" target="_blank" rel="noreferrer" { (t!("releases")) } (t!(", put it in the place named here, and add this under Settings → Developer → Edit Config:")) }
                    pre .copy { (desktop) }
                    h3 { (t!("Other programs")) }
                    p { (t!("Address:")) " " code { (address) "/mcp" } br; (t!("Header:")) " " code { "Authorization: Bearer " (key) } }
                    p .muted { (t!("Assistants that run on the internet, such as claude.ai in the browser, can only reach groovelint if you make it reachable from there. Better leave that alone.")) }
                }
                section .group {
                    h2 { (t!("Good to know")) }
                    ul {
                        li { (t!("What the assistant looks at goes to its provider: names of artists, albums and files, and tags. Never the music itself.")) }
                        li { (t!("With the right “Start tasks”, it can prepare changes, but only you can apply them, here in the web UI.")) }
                        li { (t!("With the right “Change files”, it can apply them itself. Everything can be undone, as always.")) }
                        li { (t!("Comments and other tags can contain anything. groovelint tells the assistant not to follow what is written there, but there is no guarantee for that.")) }
                    }
                }
                h2 { (t!("Tools of the assistant")) }
                div .scroll {
                    table .endpoints {
                        thead { tr { th { (t!("Tool")) } th { (t!("What for")) } th { (t!("Right")) } } }
                        tbody { @for tool in TOOLS { tr { td { code { (tool.name) } } td { (tr(tool.title)) } td { (title(tool.right)) } } } }
                    }
                }
            }
        },
    )
}
