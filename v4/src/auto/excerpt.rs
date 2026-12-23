//! Pick whole, related blocks of one source file within a byte budget. No model or parser.
use regex_lite::Regex;
use std::collections::HashSet;
use std::ops::Range;
use std::sync::LazyLock;

pub const BUDGET: usize = 16000;
const KEYWORDS: &str = "async|class|const|def|default|enum|export|fn|func|function|impl|interface|let|pub|struct|type|var";
const NAME: &str = r"[A-Za-z_][\w-]*";

fn regex(pattern: &str) -> Regex {
    Regex::new(pattern).expect("fixed pattern")
}

static NAMES: LazyLock<Regex> = LazyLock::new(|| regex(NAME));
static STARTS: LazyLock<Regex> =
    LazyLock::new(|| regex(&format!(r"^(?:(?:{KEYWORDS})\s|@|{NAME}\s*\(\)\s*\{{)")));
static DEFINES: LazyLock<Regex> = LazyLock::new(|| {
    regex(&format!(
        r"^(?:(?:{KEYWORDS})(?:\([^)]*\))?\s+)*({NAME})\s*(?:\(|=|:|<|\{{|$)"
    ))
});
static CLOSES: LazyLock<Regex> =
    LazyLock::new(|| regex(r"^(?:[\])}]|(?:fi|done|esac|end|else|then|do|EOF)\b)"));

fn is_comment(line: &str) -> bool {
    ["#", "//", "/*", " *", "*/"]
        .iter()
        .any(|p| line.starts_with(p))
}

/// Keep every terminator. Edits are matched against the exact original bytes.
pub fn split(source: &str) -> Vec<&str> {
    source.split_inclusive('\n').collect()
}

pub fn names(text: &str) -> HashSet<&str> {
    NAMES.find_iter(text).map(|m| m.as_str()).collect()
}

/// The name an unindented line defines, if any.
pub fn defined(line: &str) -> Option<&str> {
    if line.is_empty() || line.starts_with([' ', '\t', '#']) {
        return None;
    }
    DEFINES
        .captures(line)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str())
}

/// Start a block at an unindented definition, with the comments directly above it.
pub fn blocks(lines: &[&str]) -> Vec<Range<usize>> {
    let mut starts = vec![0];
    for i in 1..lines.len() {
        let (line, above) = (lines[i], lines[i - 1]);
        if line.trim().is_empty() || line.starts_with([' ', '\t']) || CLOSES.is_match(line) {
            continue;
        }
        if (is_comment(line) && above.trim().is_empty())
            || (STARTS.is_match(line) && !is_comment(above) && !above.starts_with('@'))
        {
            starts.push(i);
        }
    }
    let ends = starts[1..].iter().copied().chain([lines.len()]);
    starts
        .iter()
        .copied()
        .zip(ends)
        .map(|(a, b)| a..b)
        .collect()
}

struct Picker<'a> {
    lines: &'a [&'a str],
    picked: Vec<Range<usize>>,
    used: usize,
}

impl Picker<'_> {
    fn size(&self, r: Range<usize>) -> usize {
        self.lines[r].iter().map(|s| s.len()).sum()
    }

    fn add(&mut self, r: Range<usize>, limit: usize) -> bool {
        let size = self.size(r.clone());
        let fits = self.used + size <= limit;
        if fits {
            self.used += size;
            self.picked.push(r);
        }
        fits
    }

    fn merged(mut self) -> Vec<Range<usize>> {
        self.picked.sort_by_key(|r| (r.start, r.end));
        let mut out: Vec<Range<usize>> = Vec::new();
        for r in self.picked {
            match out.last_mut() {
                Some(last) if r.start <= last.end => last.end = last.end.max(r.end),
                _ => out.push(r),
            }
        }
        out
    }
}

/// Grow around the cited line inside its own block until `limit` bytes.
fn core(lines: &[&str], home: &Range<usize>, at: usize, limit: usize) -> Range<usize> {
    let (mut first, mut last, mut used) = (at, at + 1, lines[at].len());
    loop {
        let mut grew = false;
        for i in [first.checked_sub(1), Some(last)].into_iter().flatten() {
            if home.contains(&i) && used + lines[i].len() <= limit {
                used += lines[i].len();
                first = first.min(i);
                last = last.max(i + 1);
                grew = true;
            }
        }
        if !grew {
            return first..last;
        }
    }
}

fn choose(lines: &[&str], line: usize, hints: &str) -> Option<Vec<Range<usize>>> {
    let at = line.checked_sub(1).filter(|&at| at < lines.len())?;
    if lines[at].len() > BUDGET / 2 {
        return None;
    }
    let mut pick = Picker {
        lines,
        picked: Vec::new(),
        used: 0,
    };
    if pick.size(0..lines.len()) <= BUDGET {
        let whole = 0..lines.len();
        return Some(vec![whole]);
    }
    let every = blocks(lines);
    let home = every.iter().find(|r| r.contains(&at))?.clone();
    let limit = BUDGET * 7 / 10;
    let center = if pick.size(home.clone()) > limit {
        core(lines, &home, at, limit)
    } else {
        home.clone()
    };
    pick.add(center.clone(), usize::MAX);
    // Name the function even when only the middle of it fits.
    for i in home.start..(home.start + 3).min(center.start) {
        if !pick.add(i..i + 1, BUDGET) {
            break;
        }
    }
    let from = center.start.max(at.saturating_sub(12));
    let near = lines[from..(at + 13).min(lines.len())].concat();
    let wide = lines[center.clone()].concat();
    let (near, wide, tests) = (names(&near), names(&wide), names(hints));
    let defines = |r: &Range<usize>| -> HashSet<&str> {
        lines[r.clone()].iter().filter_map(|s| defined(s)).collect()
    };
    let own = defines(&home);
    let mut ranked = Vec::new();
    for r in every.iter().filter(|r| **r != home) {
        let text = lines[r.clone()].concat();
        let (has, words) = (defines(r), names(&text));
        let score = 4 * has.intersection(&near).count()
            + 2 * has.intersection(&wide).count()
            + 2 * has.intersection(&tests).count()
            + own.intersection(&words).count();
        if score > 0 {
            ranked.push((std::cmp::Reverse(score), text.len(), r.start, r.end));
        }
    }
    ranked.sort();
    for (_, _, a, b) in ranked {
        pick.add(a..b, BUDGET);
    }
    // Spend the rest beside the cited block. A caller often sits next to it.
    let taken = |pick: &Picker, i: usize| pick.picked.iter().any(|r| r.contains(&i));
    for up in [true, false] {
        let mut next = if up {
            center.start.checked_sub(1)
        } else {
            Some(center.end)
        };
        for _ in 0..25 {
            let Some(i) = next.filter(|&i| i < lines.len() && !taken(&pick, i)) else {
                break;
            };
            if !pick.add(i..i + 1, BUDGET) {
                break;
            }
            next = if up { i.checked_sub(1) } else { Some(i + 1) };
        }
    }
    Some(pick.merged())
}

/// The first line number and text of each excerpt, in file order.
pub fn excerpts(source: &str, line: usize, hints: &str) -> Option<Vec<(usize, String)>> {
    let lines = split(source);
    let ranges = choose(&lines, line, hints)?;
    Some(
        ranges
            .into_iter()
            .map(|r| (r.start + 1, lines[r].concat()))
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_large_file_keeps_the_function_and_the_helpers_it_uses() {
        let noise: String = (0..400)
            .map(|i| format!("unused_{i}() {{\n  echo {}\n}}\n\n", "x".repeat(60)))
            .collect();
        let helper = "# Reject an empty value.\nneed_value() {\n  [[ -n \"$1\" ]]\n}\n\n";
        let target = "parse() {\n  need_value \"$1\" || return 2\n  value=\"$1\"\n}\n\n";
        let source = format!("{helper}{noise}{target}{noise}");
        let line = source[..source.find("  value=").unwrap()]
            .matches('\n')
            .count()
            + 1;
        let parts = excerpts(&source, line, "").unwrap();
        let text: String = parts.iter().map(|(_, t)| t.as_str()).collect();
        assert!(text.contains(helper) && text.contains(target));
        assert!(text.len() <= BUDGET);
        let lines = split(&source);
        for (start, part) in parts {
            assert_eq!(
                part,
                lines[start - 1..][..part.matches('\n').count()].concat()
            );
        }
    }

    #[test]
    fn small_files_are_complete_and_bad_lines_are_refused() {
        let source = "a = 1\nb = 2";
        assert_eq!(excerpts(source, 2, "").unwrap(), [(1, source.to_owned())]);
        assert!(excerpts(source, 0, "").is_none() && excerpts(source, 3, "").is_none());
        assert!(excerpts(&"x".repeat(20000), 1, "").is_none());
    }
}
