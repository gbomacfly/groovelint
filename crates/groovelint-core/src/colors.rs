//! Colours of the web UI. Four of them are chosen, for light and for dark; all others
//! follow from them, so that every text stays legible.

use crate::t;
use serde::{Deserialize, Serialize};
use std::fmt;

/// Legible for most people, as WCAG AA wants it.
const LEGIBLE: f64 = 4.5;
/// For the theme with strong contrast.
const STRONG: f64 = 7.0;
/// The name of the theme with the colours from the configuration.
pub const OWN: &str = "own";
/// The one of the style sheet itself.
pub const DEFAULT: &str = "green";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb(pub [u8; 3]);

impl Rgb {
    /// Only `#rrggbb`: what colour fields of browsers send, and nothing that could
    /// break out of a style sheet.
    pub fn parse(s: &str) -> Option<Self> {
        let s = s.strip_prefix('#')?;
        if s.len() != 6 || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let part = |i: usize| u8::from_str_radix(&s[i..i + 2], 16).ok();
        Some(Self([part(0)?, part(2)?, part(4)?]))
    }

    fn luminance(self) -> f64 {
        let [r, g, b] = self.0.map(|c| {
            let c = f64::from(c) / 255.0;
            match c <= 0.04045 {
                true => c / 12.92,
                false => ((c + 0.055) / 1.055).powf(2.4),
            }
        });
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }

    /// From 1 (the same) to 21 (black and white).
    pub fn contrast(self, other: Self) -> f64 {
        let (a, b) = (self.luminance(), other.luminance());
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    /// `percent` of the other one.
    fn mix(self, other: Self, percent: u32) -> Self {
        let mut out = self.0;
        for (a, b) in out.iter_mut().zip(other.0) {
            let sum = u32::from(*a) * (100 - percent) + u32::from(b) * percent;
            *a = u8::try_from((sum + 50) / 100).unwrap_or(u8::MAX);
        }
        Self(out)
    }
}

impl fmt::Display for Rgb {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [r, g, b] = self.0;
        write!(f, "#{r:02x}{g:02x}{b:02x}")
    }
}

/// The four that are chosen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Palette {
    pub background: String,
    /// Of boxes and tables.
    pub card: String,
    pub text: String,
    /// Links and buttons.
    pub accent: String,
}

impl Palette {
    fn new([background, card, text, accent]: [&str; 4]) -> Self {
        Self {
            background: background.to_owned(),
            card: card.to_owned(),
            text: text.to_owned(),
            accent: accent.to_owned(),
        }
    }

    fn read(&self) -> Result<[Rgb; 4], String> {
        let one = |s: &String| {
            Rgb::parse(s).ok_or_else(|| t!("colour {} is not like \"#0b6b5d\"", format!("{s:?}")))
        };
        Ok([
            one(&self.background)?,
            one(&self.card)?,
            one(&self.text)?,
            one(&self.accent)?,
        ])
    }

    /// Whether these are colours at all.
    pub fn validate(&self) -> Result<(), String> {
        self.read().map(drop)
    }

    /// Whether everything can be read with them.
    pub fn check(&self, dark: bool) -> Result<(), String> {
        let [background, card, text, accent] = self.read()?;
        // scroll bars and fields of the browser go by this
        if (text.luminance() > background.luminance()) != dark {
            return Err(match dark {
                true => t!("Dark: the text has to be brighter than the background."),
                false => t!("Light: the text has to be darker than the background."),
            }
            .to_owned());
        }
        let place = if dark { t!("Dark") } else { t!("Light") };
        for under in [background, card] {
            if text.contrast(under) < LEGIBLE {
                return Err(t!(
                    "{}: the text is hard to read on {}, choose colours that differ more.",
                    place,
                    under
                ));
            }
            if accent.contrast(under) < LEGIBLE {
                return Err(t!("{}: links and buttons are hard to read on {}, choose colours that differ more.", place, under));
            }
        }
        Ok(())
    }

    /// The variables of the style sheet.
    fn css(&self, dark: bool, strong: bool) -> Option<String> {
        self.check(dark).ok()?;
        let [bg, card, text, accent] = self.read().ok()?;
        let wanted = if strong { STRONG } else { LEGIBLE };
        let on = |c: Rgb, all: &[Rgb], least: f64| all.iter().all(|u| c.contrast(*u) >= least);
        // as pale as it can be read
        let muted = (0..=35)
            .rev()
            .map(|p| text.mix(bg, p))
            .find(|c| on(*c, &[bg, card], wanted))
            .unwrap_or(text);
        let line = text.mix(bg, if strong { 30 } else { 84 });
        let amber = Rgb(if dark {
            [0xf5, 0xbd, 0x6b]
        } else {
            [0xf0, 0xa0, 0x30]
        });
        let warn_bg = (0..=16)
            .rev()
            .map(|p| card.mix(amber, p))
            .find(|c| text.contrast(*c) >= LEGIBLE)
            .unwrap_or(card);
        let warn = Rgb(if dark {
            [0xf5, 0xbd, 0x6b]
        } else {
            [0x8a, 0x4b, 0x00]
        });
        let warn = (0..=100)
            .map(|p| warn.mix(text, p))
            .find(|c| on(*c, &[warn_bg, card], LEGIBLE))
            .unwrap_or(text);
        let (black, white) = (Rgb([0x10; 3]), Rgb([0xff; 3]));
        let on_accent = match accent.contrast(white) >= accent.contrast(black) {
            true => white,
            false => black,
        };
        Some(format!(
            "--bg:{bg};--card:{card};--text:{text};--muted:{muted};--line:{line};\
             --accent:{accent};--on-accent:{on_accent};--warn:{warn};--warn-bg:{warn_bg}"
        ))
    }
}

/// Which colours the web UI has. Light or dark is up to every browser.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Look {
    /// One of [`THEMES`] or [`OWN`].
    pub colors: String,
    /// Only for [`OWN`], just as `dark`.
    pub light: Palette,
    pub dark: Palette,
}

/// Name, light and dark: background, boxes, text, links and buttons.
pub const THEMES: [(&str, [&str; 4], [&str; 4]); 7] = [
    (
        DEFAULT,
        ["#f5f7f6", "#ffffff", "#1a2423", "#0b6b5d"],
        ["#111817", "#1a2322", "#e4ebe9", "#5cc9b5"],
    ),
    (
        "blue",
        ["#f4f7fb", "#ffffff", "#18222f", "#1a5fb4"],
        ["#10151d", "#19212c", "#e3e9f2", "#7ab4f5"],
    ),
    (
        "violet",
        ["#f8f6fb", "#ffffff", "#221c2c", "#7038b5"],
        ["#15121b", "#201b29", "#ebe6f3", "#c2a1f2"],
    ),
    (
        "orange",
        ["#faf7f3", "#ffffff", "#29211a", "#a34a00"],
        ["#181411", "#241e19", "#f0e9e2", "#f3a660"],
    ),
    (
        "red",
        ["#fbf6f7", "#ffffff", "#2a1c20", "#b3234d"],
        ["#1a1214", "#261b1e", "#f2e6e9", "#f58ca6"],
    ),
    (
        "gray",
        ["#f6f6f6", "#ffffff", "#1f1f1f", "#444444"],
        ["#141414", "#1f1f1f", "#e8e8e8", "#c4c4c4"],
    ),
    (
        "contrast",
        ["#ffffff", "#ffffff", "#000000", "#0000c8"],
        ["#000000", "#000000", "#ffffff", "#ffe600"],
    ),
];

impl Default for Look {
    fn default() -> Self {
        let (name, light, dark) = THEMES[0];
        Self {
            colors: name.to_owned(),
            light: Palette::new(light),
            dark: Palette::new(dark),
        }
    }
}

impl Look {
    pub fn validate(&self) -> Result<(), String> {
        if self.colors != OWN && !THEMES.iter().any(|t| t.0 == self.colors) {
            return Err(t!("unknown colours {}", format!("{:?}", self.colors)));
        }
        self.light.validate()?;
        self.dark.validate()
    }

    /// Whether everything can be read; the themes that come along always can.
    pub fn check(&self) -> Result<(), String> {
        self.validate()?;
        if self.colors != OWN {
            return Ok(());
        }
        self.light.check(false)?;
        self.dark.check(true)
    }

    /// What goes over the style sheet. Nothing if somebody could not read the page
    /// on which this can be changed.
    pub fn css(&self) -> String {
        if self.colors == DEFAULT {
            return String::new();
        }
        let theme = THEMES.iter().find(|t| t.0 == self.colors);
        let (light, dark) = match theme {
            Some((_, l, d)) => (Palette::new(*l), Palette::new(*d)),
            None => (self.light.clone(), self.dark.clone()),
        };
        let strong = self.colors == "contrast";
        let both = light.css(false, strong).zip(dark.css(true, strong));
        both.map_or_else(String::new, |(light, dark)| {
            format!(
                ":root{{{light}}}\n:root[data-theme=dark]{{{dark}}}\n\
                 @media (prefers-color-scheme:dark){{:root:not([data-theme=light]){{{dark}}}}}\n"
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn variables(css: &str) -> Vec<(String, Rgb)> {
        let one = |v: &str| {
            let (name, color) = v.split_once(':').unwrap();
            (name.to_owned(), Rgb::parse(color).unwrap())
        };
        css.split(';').map(one).collect()
    }

    fn legible(palette: &Palette, dark: bool, strong: bool, name: &str) {
        let all = variables(
            &palette
                .css(dark, strong)
                .unwrap_or_else(|| panic!("{name}")),
        );
        let get = |n: &str| all.iter().find(|(a, _)| a == n).unwrap().1;
        for (above, below) in [
            ("--text", "--bg"),
            ("--text", "--card"),
            ("--text", "--warn-bg"),
            ("--muted", "--bg"),
            ("--muted", "--card"),
            ("--accent", "--bg"),
            ("--accent", "--card"),
            ("--on-accent", "--accent"),
            ("--warn", "--card"),
            ("--warn", "--warn-bg"),
        ] {
            let c = get(above).contrast(get(below));
            assert!(c >= LEGIBLE, "{name}, dark {dark}: {above} on {below}: {c}");
        }
    }

    #[test]
    fn themes_are_legible() {
        for (name, light, dark) in THEMES {
            let strong = name == "contrast";
            legible(&Palette::new(light), false, strong, name);
            legible(&Palette::new(dark), true, strong, name);
        }
    }

    /// Whatever passes the check must be legible in all places.
    #[test]
    fn own_colours_are_legible() {
        let steps = ["00", "33", "66", "99", "cc", "ff"];
        let mut colors = Vec::new();
        for r in steps {
            for g in steps {
                for b in steps {
                    colors.push(format!("#{r}{g}{b}"));
                }
            }
        }
        let mut good = [0; 2];
        for (i, background) in colors.iter().enumerate() {
            for (j, text) in colors.iter().enumerate() {
                let card = &colors[(i * 7 + j) % colors.len()];
                let accent = &colors[(i + j * 5) % colors.len()];
                for dark in [false, true] {
                    let p = Palette::new([background, card, text, accent]);
                    if p.check(dark).is_ok() {
                        legible(&p, dark, false, &format!("{p:?}"));
                        good[usize::from(dark)] += 1;
                    }
                }
            }
        }
        assert!(good[0] > 100 && good[1] > 100, "{good:?}");
    }

    #[test]
    fn only_colours() {
        for bad in [
            "", "red", "#fff", "#12345g", "#1234567", "#+12345", "#ä1234", "123456",
        ] {
            assert!(Rgb::parse(bad).is_none(), "{bad}");
        }
        assert_eq!(Rgb::parse("#0B6b5d").unwrap().to_string(), "#0b6b5d");
        let black = Rgb([0; 3]);
        assert!((black.contrast(Rgb([255; 3])) - 21.0).abs() < 0.01);

        let mut look = Look::default();
        assert!(look.css().is_empty(), "that is the style sheet itself");
        look.colors = "blue".to_owned();
        assert!(look.css().contains("#1a5fb4"));
        look.colors = OWN.to_owned();
        look.light.text = "#eeeeee".to_owned();
        assert!(look.validate().is_ok() && look.check().is_err());
        assert!(look.css().is_empty(), "never a page that nobody can read");
        look.light.text = "red;}".to_owned();
        assert!(look.validate().is_err());
        look = Look::default();
        look.colors = "pink".to_owned();
        assert!(look.validate().is_err());
    }

    /// The first theme is written down twice.
    #[test]
    fn default_is_the_style_sheet() {
        let css = include_str!("../../groovelint/src/style.css");
        for four in [THEMES[0].1, THEMES[0].2] {
            for color in four {
                let short = color == "#ffffff" && css.contains("--card: #fff;");
                assert!(short || css.contains(&format!(": {color};")), "{color}");
            }
        }
    }
}
