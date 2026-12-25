//! Text for GitHub that sends nobody a message and closes no issue. `@name` and
//! "fixes #12" do that, also when a stranger wrote them into an entry.
//!
//! Code stays as it is, because GitHub looks for neither there. But a report can
//! hold something that ends the code elsewhere than it seems. So code counts only
//! up to the first thing that could. What comes after it is treated as text, to
//! the end of the paragraph or, if it can go on behind that, to the end of all.

use std::ops::Range;

/// GitHub shows nothing of this, and it separates what is around it.
const BREAK: &str = "<!-- -->";
const CLOSING: [&str; 9] = [
    "close", "closes", "closed", "fix", "fixes", "fixed", "resolve", "resolves", "resolved",
];

/// How far something reaches that can end code elsewhere.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Doubt {
    None,
    Paragraph,
    All,
}

/// Longer ones are no code for GitHub, or count as this long.
const LONGEST_CODE: usize = 80;
const LONGEST_BLOCK: usize = 255;

/// For a page in Markdown.
pub fn page(text: &str) -> String {
    let mut out = String::new();
    let mut doubt = Doubt::None;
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
        } else if doubt == Doubt::None && begins > 2 && is_code(&line[begins..]) {
            out += line;
            block = begins.min(LONGEST_BLOCK);
        } else {
            if doubt == Doubt::Paragraph && blank(line) {
                doubt = Doubt::None;
            }
            doubt = shown(text, start..at, doubt, &mut out);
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
    let out: String = signs.collect();
    // `##12` was `#12` after that.
    if out == text {
        return out;
    }
    plain(&out)
}

fn blank(text: &str) -> bool {
    text.trim_matches([' ', '\t', '\n']).is_empty()
}

/// One line outside of a code block.
fn shown(text: &str, line: Range<usize>, mut doubt: Doubt, out: &mut String) -> Doubt {
    let mut at = line.start;
    while let Some(sign) = text[at..line.end].chars().next() {
        let rest = &text[at..line.end];
        if sign == '`' {
            if address(&text[..at]) {
                doubt = doubt.max(Doubt::Paragraph);
            }
            let size = ticks(rest);
            let code = (doubt == Doubt::None).then(|| code(rest)).flatten();
            if code.is_none() {
                // Three can also begin a block inside of a list or a quote.
                let reach = if size > 2 {
                    Doubt::All
                } else {
                    Doubt::Paragraph
                };
                doubt = doubt.max(reach);
            }
            let end = code.unwrap_or(size);
            out.push_str(&rest[..end]);
            at += end;
            continue;
        }
        doubt = doubt.max(confuses(rest));
        let after = &rest[sign.len_utf8()..];
        let next = after.chars().next().unwrap_or(' ');
        if sign == '<' && (next.is_ascii_alphabetic() || "/!?".contains(next)) {
            // GitHub leaves some of HTML out, and what was apart comes together.
            out.push_str("&lt;");
            at += 1;
            continue;
        }
        out.push(sign);
        if sign == '&' && after.starts_with(|c: char| c == '#' || c.is_ascii_alphabetic()) {
            // `&#64;` is another way to write `@`, and HTML knows it without its end.
            out.push_str("amp;");
        } else if calls(&text[..at], sign, after) {
            out.push_str(BREAK);
        }
        at += sign.len_utf8();
    }
    doubt
}

fn ticks(text: &str) -> usize {
    text.len() - text.trim_start_matches('`').len()
}

/// What stands behind the signs that begin a block. GitHub shows a formula as text.
fn is_code(language: &str) -> bool {
    let plain = |c: char| c.is_ascii_alphanumeric() || " +-_.#\n".contains(c);
    let formula = language
        .trim_start()
        .to_ascii_lowercase()
        .starts_with("math");
    language.chars().all(plain) && !formula
}

/// Whether this line ends a code block.
fn ends(line: &str, block: usize) -> bool {
    let rest = line.trim_start_matches(' ');
    let after = rest.trim_start_matches('`');
    line.len() - rest.len() < 4 && rest.len() - after.len() >= block && blank(after)
}

/// How long the code is that begins here. It ends with as many signs as it began
/// with. It could go on in the next line, but only in the same paragraph, and a
/// `|` would end it in a table.
fn code(text: &str) -> Option<usize> {
    let size = ticks(text);
    let mut at = size;
    if size > LONGEST_CODE {
        return None;
    }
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
    let word = word(text).to_ascii_lowercase();
    word.contains("://") || word.contains("www.")
}

/// What stands at the end since the last space. Only the usual ones end a link.
fn word(text: &str) -> &str {
    let start = text.trim_end_matches(|c: char| !c.is_ascii_whitespace());
    &text[start.len()..]
}

/// What begins here can take in the signs that begin or end code: a link, a formula, a block of the other kind, or a sign that counts as a letter.
fn confuses(text: &str) -> Doubt {
    let mut signs = text.chars();
    let (first, next) = (signs.next(), signs.next().unwrap_or(' '));
    match first {
        Some('$') if next == '$' => Doubt::All,
        Some('$') => Doubt::Paragraph,
        Some(']') if "(:".contains(next) => Doubt::Paragraph,
        Some('\\') if next == '`' => Doubt::Paragraph,
        _ if text.starts_with("~~~") => Doubt::All,
        _ => Doubt::None,
    }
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
    let word = word(text).to_ascii_lowercase();
    let first = text.len() - word.len();
    let behind = |at: usize| {
        let before = text[..first + at].trim_end_matches(|c: char| !c.is_ascii_alphanumeric());
        CLOSING.contains(&&*last(before).to_ascii_lowercase())
    };
    let mut kinds = ["http://", "https://"].into_iter();
    behind(0) || kinds.any(|start| word.match_indices(start).any(|(at, _)| behind(at)))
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
        // What is left after one sign is gone can be a call of its own.
        assert_eq!(plain("fixes ###12, #@13, @@@ann"), "fixes 12, 13, ann");
        let name = "closes https://github.com/a/httpx/issues/3";
        assert_eq!(page(name), name.replace("s/3", "s/<!-- -->3"));
        assert_eq!(
            page("closes #</b>1, @<tr>x, 1 < 2"),
            "closes #&lt;/b>1, @&lt;tr>x, 1 < 2"
        );
        for text in ["<div>&#x40ann</div>", "<div>&amp@ann #&#x31;2</div>"] {
            assert!(!page(text).contains("&#") && !page(text).contains("&amp@"));
        }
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
            // What is unclear ends with its paragraph.
            format!("[a](b), `c | d`, https://a.b/`, $1, \\` ` \n \n`{CALLS}`"),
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
            "```math\n",
            "``` Math x\n",
            "```&#109;ath\n",
            "https://a.b/` `",
            "https://a.b/\u{a0}` ` `",
            "a ``` b\n\n` `",
            "$$\n\n$$ ` `",
            "(www.a.b/` `",
            "```\na\n```\u{a0}\n```\n",
        ] {
            let text = format!("{start}{CALLS}");
            assert!(safe(&text), "{text}\n{}", page(&text));
        }
        // GitHub has a limit for both kinds.
        let (long, longer) = ("`".repeat(81), "`".repeat(300));
        assert!(safe(&format!("{long}{CALLS}{long}")));
        assert!(safe(&format!("{longer}\n{}\n{CALLS}", &longer[..255])));
    }
}
