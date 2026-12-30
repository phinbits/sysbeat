//! Texts of a plugin as they are shown. They are untrusted, so nothing in them may hide or turn
//! around what stands beside it.

use rune_json::Value;

/// `None` without the key. An empty one is an error.
pub fn text(json: &Value, key: &str) -> Result<Option<String>, String> {
    let Some(value) = json.get(key) else {
        return Ok(None);
    };
    let text = value.as_str().map(str::trim).filter(|t| !t.is_empty());
    let text = text.ok_or_else(|| format!("{key} isn't a text"))?;
    Ok(Some(text.to_owned()))
}

/// The same as it is shown. One with nothing to see counts as missing.
pub fn shown_text(json: &Value, key: &str, length: usize) -> Result<Option<String>, String> {
    let text = text(json, key)?.map(|text| shown(&text, length));
    Ok(text.filter(|text| !text.chars().all(is_empty)))
}

/// Shows nothing alone, but means something beside others: a space, the empty Braille cell of a drawn
/// line, and what chooses how an emoji looks.
fn is_empty(c: char) -> bool {
    c.is_whitespace() || matches!(c, '\u{2800}' | '\u{fe0e}' | '\u{fe0f}')
}

/// Leaves out what can't be seen, and cuts the rest to `length` characters.
pub fn shown(text: &str, length: usize) -> String {
    let visible: String = text.chars().filter(|c| !is_hidden(*c)).collect();
    visible.trim().chars().take(length).collect()
}

/// Control characters, and those that are invisible, break the line or change the direction of the
/// text. Some of them are letters or signs: the empty ones of Korean, Khmer and Mongolian.
fn is_hidden(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{ad}' | '\u{61c}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}')
        || matches!(c, '\u{2060}'..='\u{206f}' | '\u{feff}' | '\u{e0000}'..='\u{e007f}')
        || matches!(c, '\u{115f}' | '\u{1160}' | '\u{3164}' | '\u{ffa0}')
        || matches!(
            c,
            '\u{34f}' | '\u{17b4}' | '\u{17b5}' | '\u{180b}'..='\u{180f}'
        )
        || matches!(c, '\u{fe00}'..='\u{fe0d}' | '\u{fff9}'..='\u{fffb}' | '\u{e0100}'..='\u{e01ef}')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_can_be_seen_is_shown() {
        let hidden = "\u{7}\t\u{ad}\u{200b}\u{200f}\u{202a}\u{202e}\u{2060}\u{206f}\u{feff}";
        assert_eq!(shown(&format!("{hidden} a{hidden}b "), 9), "ab");
        assert_eq!(shown(&format!("{hidden}abc"), 2), "ab", "cut afterwards");
        for c in "\u{61c}\u{2028}\u{2029}\u{115f}\u{1160}\u{3164}\u{ffa0}\u{e0000}\u{e007f}".chars()
        {
            assert_eq!(shown(&format!("{c}a{c}"), 9), "a", "{c:?}");
        }
        for c in "\u{34f}\u{17b4}\u{180b}\u{180e}\u{fe00}\u{fffb}\u{e01ef}".chars() {
            assert_eq!(shown(&c.to_string(), 9), "", "{c:?}");
        }
        assert_eq!(shown("21° ▲ Hà Nội", 20), "21° ▲ Hà Nội");
        assert_eq!(shown("☀\u{fe0f} ⣀\u{2800}⣀", 20), "☀\u{fe0f} ⣀\u{2800}⣀");
    }

    #[test]
    fn a_name_that_shows_nothing_is_missing() {
        for name in ["\u{2800}", "\u{fe0f}", "\u{2800} \u{2800}", "\u{200b}"] {
            let json = Value::Object(vec![("name".to_owned(), name.into())]);
            assert_eq!(shown_text(&json, "name", 9), Ok(None), "{name:?}");
        }
    }
}
