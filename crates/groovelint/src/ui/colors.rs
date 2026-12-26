//! Light, dark and the colours.

use super::*;
use groovelint_core::colors::{Look, Palette, OWN, THEMES};

fn name(theme: &str) -> &'static str {
    match theme {
        "green" => t!("Green"),
        "blue" => t!("Blue"),
        "violet" => t!("Violet"),
        "orange" => t!("Orange"),
        "red" => t!("Red"),
        "gray" => t!("Gray"),
        "contrast" => t!("Strong contrast"),
        _ => t!("Own colours"),
    }
}

/// A small page: background, box, text and a button.
fn swatch([background, card, text, accent]: [&str; 4]) -> Html {
    html! {
        svg viewBox="0 0 64 40" width="64" height="40" aria-hidden="true" {
            rect width="64" height="40" rx="5" fill=(background) {}
            rect x="6" y="6" width="52" height="28" rx="3" fill=(card) {}
            rect x="11" y="12" width="30" height="4" rx="2" fill=(text) {}
            rect x="11" y="22" width="18" height="7" rx="2" fill=(accent) {}
        }
    }
}

fn four(p: &Palette) -> [&str; 4] {
    [&p.background, &p.card, &p.text, &p.accent]
}

/// `problem`: why these colours were not saved.
pub fn page(app: &App, view: &View, look: &Look, problem: Option<&str>) -> Html {
    let own = (OWN, four(&look.light), four(&look.dark));
    super::page(
        t!("Appearance"),
        html! {
            (header(app, view, "/look"))
            main {
                (settings_links(&view.config, "/look"))
                h1 { (t!("Appearance")) }
                @if let Some(p) = problem { p .notice role="alert" { strong { (t!("Not saved.")) " " } (p) } }
                section .group .look {
                    h2 { (t!("In this browser")) }
                    (look_form("/look"))
                }
                form #look-colors method="post" action="/look/colors" {
                    fieldset {
                        legend { (t!("Theme")) }
                        p .muted { (t!("For all browsers, and for light as well as dark. You see a choice at once, but it only counts once you have saved it.")) }
                        div .themes {
                            @for (id, light, dark) in THEMES.into_iter().chain([own]) {
                                label .check {
                                    input type="radio" name="colors" value=(id) checked[look.colors == id]
                                        data-light=[(id != OWN).then(|| light.join(" "))] data-dark=[(id != OWN).then(|| dark.join(" "))];
                                    span { (name(id)) @if id != OWN { br; (swatch(light)) " " (swatch(dark)) } }
                                }
                            }
                        }
                    }
                    fieldset {
                        legend { (t!("Own colours")) }
                        p .muted { (t!("Everything else follows from these four, such as lines, notes and warnings. groovelint only saves colours that can be read.")) }
                        button #take type="button" hidden { (t!("Start with the chosen theme")) }
                        div .own {
                            @for (mode, title, palette) in [("light", t!("Light"), &look.light), ("dark", t!("Dark"), &look.dark)] {
                                div role="group" aria-label=(title) {
                                    h3 { (title) }
                                    @for (part, about, value) in [
                                        ("background", t!("Background"), &palette.background),
                                        ("card", t!("Boxes and tables"), &palette.card),
                                        ("text", t!("Text"), &palette.text),
                                        ("accent", t!("Links and buttons"), &palette.accent),
                                    ] {
                                        label { input type="color" name={ (mode) "_" (part) } value=(value.to_ascii_lowercase()); " " (about) }
                                    }
                                }
                            }
                        }
                    }
                    div .actions { button .primary { (t!("Save")) } }
                }
            }
        },
    )
}
