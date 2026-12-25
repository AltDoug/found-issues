//! Text for GitHub that sends nobody a message and closes no issue. `@name` and
//! "fixes #12" do that, also when a stranger wrote them into an entry.
//!
//! Code stays as it is, because GitHub looks for neither there. But a report can
//! hold something that ends the code elsewhere than it seems. So code counts only
//! up to the first thing that could: after that, everything is treated as text.

/// GitHub shows nothing of this, and it separates what is around it.
const BREAK: &str = "<!-- -->";
const CLOSING: [&str; 9] = [
    "close", "closes", "closed", "fix", "fixes", "fixed", "resolve", "resolves", "resolved",
];

/// For a page in Markdown.
pub fn page(text: &str) -> String {
    let mut out = String::new();
    let mut sure = true;
    // How many signs the open code block began with.
    let mut block = 0;
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        let start = at;
        at += line.len();
        let begins = ticks(line);
        if block > 0 {
            out += line;
            if ends(line, block) {
                block = 0;
            }
        } else if sure && begins > 2 && !line[begins..].contains('`') {
            out += line;
            block = begins;
        } else {
            sure = shown(text, start..at, sure, &mut out);
        }
    }
    out
}

/// For a title or a commit, where something in between would be seen.
pub fn plain(text: &str) -> String {
    let signs = text.char_indices().filter_map(|(at, sign)| {
        let after = &text[at + sign.len_utf8()..];
        match calls(&text[..at], sign, after) {
            true if "@#".contains(sign) => None,
            true => Some(' '),
            false => Some(sign),
        }
    });
    signs.collect()
}

/// One line outside of a code block. Says whether code can still be told apart.
fn shown(text: &str, line: std::ops::Range<usize>, mut sure: bool, out: &mut String) -> bool {
    let mut at = line.start;
    while let Some(sign) = text[at..line.end].chars().next() {
        let rest = &text[at..line.end];
        if sign == '`' {
            sure = sure && !address(&text[..at]);
            let code = sure.then(|| code(rest)).flatten();
            sure = code.is_some();
            let end = code.unwrap_or(ticks(rest));
            out.push_str(&rest[..end]);
            at += end;
            continue;
        }
        sure = sure && !confuses(rest);
        let after = &rest[sign.len_utf8()..];
        out.push(sign);
        if sign == '&' && is_name(after) {
            // `&#64;` is another way to write `@`.
            out.push_str("amp;");
        } else if calls(&text[..at], sign, after) {
            out.push_str(BREAK);
        }
        at += sign.len_utf8();
    }
    sure
}

fn ticks(text: &str) -> usize {
    text.len() - text.trim_start_matches('`').len()
}

/// Whether this line ends a code block.
fn ends(line: &str, block: usize) -> bool {
    let rest = line.trim_start_matches(' ');
    let after = rest.trim_start_matches('`');
    let blank = after.trim_matches([' ', '\t', '\n']).is_empty();
    line.len() - rest.len() < 4 && rest.len() - after.len() >= block && blank
}

/// How long the code is that begins here. It ends with as many signs as it began
/// with. It could go on in the next line, but only in the same paragraph, and a
/// `|` would end it in a table.
fn code(text: &str) -> Option<usize> {
    let size = ticks(text);
    let mut at = size;
    loop {
        at += text[at..].find('`')?;
        let end = ticks(&text[at..]);
        at += end;
        if end == size {
            return Some(at).filter(|at| !text[..*at].contains('|'));
        }
    }
}

/// Whether this ends in an address. GitHub makes a link of it, and a sign right
/// behind it becomes a part of that link.
fn address(text: &str) -> bool {
    let start = text.trim_end_matches(|c: char| !c.is_whitespace()).len();
    let word = text[start..].to_ascii_lowercase();
    word.contains("://") || word.contains("www.")
}

/// What begins here can take in the signs that begin or end code: HTML, a link,
/// a formula, a block of the other kind, or a sign that counts as a letter.
fn confuses(text: &str) -> bool {
    let mut signs = text.chars();
    let (first, next) = (signs.next(), signs.next().unwrap_or(' '));
    match first {
        Some('<') => next.is_ascii_alphabetic() || "/!?".contains(next),
        Some(']') => "(:".contains(next),
        Some('\\') => next == '`',
        Some('$') => true,
        _ => text.starts_with("~~~"),
    }
}

/// The rest of `&amp;`, `&#64;` or `&#x40;`.
fn is_name(text: &str) -> bool {
    let end = text.find(|c: char| c != '#' && !c.is_ascii_alphanumeric());
    end.is_some_and(|end| end > 0 && text[end..].starts_with(';'))
}

/// Whether GitHub would send a message or close an issue because of this sign.
fn calls(before: &str, sign: char, after: &str) -> bool {
    let next = after.chars().next().unwrap_or(' ');
    let number = next.is_ascii_digit();
    // Markdown takes this sign away.
    let bare = || before.trim_end_matches('\\');
    match sign {
        '@' => next.is_alphanumeric() && !before.ends_with(|c: char| c.is_ascii_alphanumeric()),
        '#' => number,
        '-' => number && last(bare()).eq_ignore_ascii_case("gh"),
        '/' => number && closes(bare()),
        _ => false,
    }
}

fn last(text: &str) -> &str {
    let mut words = text.rsplit(|c: char| !c.is_ascii_alphanumeric());
    words.next().unwrap_or_default()
}

/// An address up to its number, as in `closes https://github.com/a/b/issues/12`.
fn closes(text: &str) -> bool {
    if !["issues", "pull"]
        .iter()
        .any(|kind| last(text).eq_ignore_ascii_case(kind))
    {
        return false;
    }
    let start = text.trim_end_matches(|c: char| !c.is_whitespace()).len();
    let start = text[start..].rfind("http").map_or(start, |at| start + at);
    let before = text[..start].trim_end_matches(|c: char| !c.is_ascii_alphanumeric());
    CLOSING.contains(&&*last(before).to_ascii_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    const CALLS: &str = "@ann fixes #12";

    fn safe(text: &str) -> bool {
        !page(text).contains("@ann") && !page(text).contains("#12")
    }

    #[test]
    fn a_report_calls_nobody_and_closes_nothing() {
        assert_eq!(
            page("fixes #12 for @ann, see `@x #3`, a@b.org and C# 5"),
            "fixes #<!-- -->12 for @<!-- -->ann, see `@x #3`, a@b.org and C# 5"
        );
        // A commit message shows such signs as they are.
        assert_eq!(plain("fixes #12, `@x`"), "fixes 12, `x`");
        assert_eq!(
            page("GH-12, closes: https://github.com/a/b/issues/3, utf-8"),
            "GH-<!-- -->12, closes: https://github.com/a/b/issues/<!-- -->3, utf-8"
        );
        assert_eq!(
            plain("gh-12, Resolves <https://github.com/a/b/pull/3>"),
            "gh 12, Resolves <https://github.com/a/b/pull 3>"
        );
        // The number is a link elsewhere, and only the link is wanted.
        let link = "see https://github.com/a/b/issues/3 and prefixes https://github.com/a/b/pull/4";
        assert_eq!(page(link), link);
        assert_eq!(
            page("&#64;ann & co, a&b;"),
            "&amp;#<!-- -->64;ann & co, a&amp;b;"
        );
        assert_eq!(
            page(r"closes https://x.org/a/b/issues\/3"),
            r"closes https://x.org/a/b/issues\/<!-- -->3"
        );
        assert_eq!(
            page("closes\nhttps://x.org/a/b/issues/3"),
            "closes\nhttps://x.org/a/b/issues/<!-- -->3"
        );
        assert_eq!(page("é@ann"), "é@<!-- -->ann");
    }

    #[test]
    fn code_stays_as_it_is() {
        for text in [
            format!("`{CALLS}`"),
            format!("a `b` and ``x ` {CALLS}`` c"),
            format!("- one `a`\n\n```py\n{CALLS}\n`\n```\n\n`{CALLS}`"),
            format!("````\n```\n{CALLS}\n```\n````\n"),
            format!("```\n{CALLS}"),
            format!("`a < b`, 1 < 2, `{CALLS}`"),
        ] {
            assert_eq!(page(&text), text);
        }
    }

    #[test]
    fn what_only_looks_like_code_is_text() {
        for start in [
            "a ` b ",
            "`` a ` ",
            "a `\n\n` b ",
            "a ` b\n`c` ` ",
            "a `\n- `",
            r"a \` b ` c ",
            r"\``",
            "| a ` | ` ",
            "| `a | ",
            "<b title=\"`\"> `",
            "<!-- ` --> `",
            "[a](`) `b` ",
            "[a]: ` \"b\"\n`",
            "$a`$ `b` ",
            "~~~\n```\n~~~\n",
            "> ```\n",
            "- ```\n  a\n\n",
            "```\na\n```\n",
            "```\na\n    ```\n```\n",
            "```a`\n",
            "https://a.b/` `",
            "(www.a.b/` `",
            "```\na\n```\u{a0}\n```\n",
        ] {
            let text = format!("{start}{CALLS}");
            assert!(safe(&text), "{text}\n{}", page(&text));
        }
    }
}
