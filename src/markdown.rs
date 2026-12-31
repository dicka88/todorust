//! Task names may hold Markdown; the lists show them as plain text.

/// `text` without its Markdown marks: links become their text.
pub fn plain(text: &str) -> String {
    let text = text.strip_prefix("* ").unwrap_or(text);
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(['[', '*', '_', '`']) {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let (shown, used) = link(rest)
            .or_else(|| ["**", "__", "`"].iter().find_map(|mark| marked(rest, mark)))
            .unwrap_or_else(|| (rest[..1].to_owned(), 1));
        out.push_str(&shown);
        rest = &rest[used..];
    }
    out + rest
}

/// `[text](address)`: the text, and how long all of it is.
fn link(s: &str) -> Option<(String, usize)> {
    let inner = s.strip_prefix('[')?;
    let end = inner.find("](")?;
    let close = end + 2 + inner[end + 2..].find(')')?;
    (end > 0 && !inner[..end].contains('[')).then(|| (plain(&inner[..end]), close + 2))
}

fn marked(s: &str, mark: &str) -> Option<(String, usize)> {
    let inner = s.strip_prefix(mark)?;
    let end = inner.find(mark).filter(|end| *end > 0)?;
    let text = &inner[..end];
    let shown = if mark == "`" { text.to_owned() } else { plain(text) };
    Some((shown, end + 2 * mark.len()))
}

/// The first web address in `text`.
pub fn first_link(text: &str) -> Option<&str> {
    let at = text.find("https://").or_else(|| text.find("http://"))?;
    let end = text[at..]
        .find(|c: char| c.is_whitespace() || matches!(c, ')' | '>' | '"'))
        .map_or(text.len(), |n| at + n);
    Some(&text[at..end])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaves_only_the_text() {
        for (text, expected) in [
            ("Read [the *new* guide](https://nsh.dev/a) today", "Read the *new* guide today"),
            ("**Pay** the `rent` and __tax__", "Pay the rent and tax"),
            ("* Groceries", "Groceries"),
            ("2 * 3 = snake_case [x] é", "2 * 3 = snake_case [x] é"),
            ("[] ** ` [a](", "[] ** ` [a]("),
        ] {
            assert_eq!(plain(text), expected);
        }
        assert_eq!(first_link("see [it](https://a.b/c) now"), Some("https://a.b/c"));
        assert_eq!(first_link("nothing"), None);
    }
}
