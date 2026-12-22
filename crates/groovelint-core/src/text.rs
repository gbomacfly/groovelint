//! Making invisible characters visible.

/// Characters nobody can see in a name: control and private-use characters,
/// zero-width and direction marks, no-break spaces.
fn is_hidden(c: char) -> bool {
    c.is_control()
        || matches!(c,
            '\u{a0}' | '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202f}'
            | '\u{2060}'..='\u{206f}' | '\u{e000}'..='\u{f8ff}' | '\u{feff}' | '\u{fffd}')
}

pub fn hidden_char(text: &str) -> Option<char> {
    // emoji such as families are joined with U+200D, which is fine
    text.chars().find(|c| is_hidden(*c) && *c != '\u{200d}')
}

/// Safe for terminals: tags and file names are foreign data and could contain
/// escape sequences. Hidden characters become `<U+F022>`.
pub fn visible(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if is_hidden(c) && c != '\u{200d}' {
            out.push_str(&format!("<U+{:04X}>", u32::from(c)));
        } else {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_characters_become_visible() {
        assert_eq!(visible("a\x1b[31mb\u{f022}"), "a<U+001B>[31mb<U+F022>");
        for fine in ["Müde – Größe’s", "日本", "👨‍👩‍👧", "a b"] {
            assert_eq!(hidden_char(fine), None);
            assert_eq!(visible(fine), fine);
        }
    }
}
