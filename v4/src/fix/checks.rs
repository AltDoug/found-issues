//! Accept only complete, named test runs. No fuzzy matches or bare exit codes.
use std::collections::HashSet;

#[derive(Clone, Copy)]
pub enum Format {
    Tap,
    Unittest,
}

pub struct Report {
    pub cases: Vec<String>,
    pub failed: bool,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Run {
    Combined,
    Controls,
    Regression,
}

pub fn parse(
    format: Format,
    run: Run,
    text: &str,
    code: i32,
    case: &str,
    expect: &str,
) -> Result<Report, &'static str> {
    let report = match format {
        Format::Tap => tap(text, case, expect, run == Run::Regression),
        Format::Unittest => unittest(text, case, expect),
    }
    .ok_or(match run {
        Run::Controls => {
            "A committed control failed, was skipped or returned an incomplete result."
        }
        Run::Regression => {
            "Check the new test's name, assertion and diagnostic. It must run alone."
        }
        Run::Combined => {
            "Unexpected failure, skipped test or incomplete result. Inspect the approved suite."
        }
    })?;
    let names: HashSet<_> = report.cases.iter().map(String::as_str).collect();
    let complete = match run {
        Run::Combined => names.len() >= 2 && names.contains(case),
        Run::Controls => !names.is_empty() && !names.contains(case) && !report.failed,
        Run::Regression => names.len() == 1 && names.contains(case),
    };
    if !complete || names.len() != report.cases.len() {
        return Err("Run the exact named regression and at least one distinct control test.");
    }
    if code != i32::from(report.failed) {
        return Err("Test results and exit status disagree.");
    }
    Ok(report)
}

// Bats ends the trace with the test body or with a named fixture such
// as setup. Accept helpers only if the caller was the test body.
fn test_frame(lines: &mut std::str::Lines<'_>, diagnostic: Option<&str>) -> Option<()> {
    let mut frame = lines.next()?.strip_prefix("# (")?;
    while frame.ends_with(',') && frame.starts_with("from function ") {
        frame = lines.next()?.strip_prefix("#  ")?;
    }
    let (_, number) = frame
        .strip_prefix("in test file ")?
        .rsplit_once(", line ")?;
    number.strip_suffix(')')?.parse::<usize>().ok()?;
    if let Some(message) = diagnostic {
        // Bats mixes passing fixture output with body output. For a new
        // assertion require both the failing command and a separate,
        // exact diagnostic below. Neither on its own is sufficient.
        let command = lines
            .next()?
            .strip_prefix("#   `")?
            .rsplit_once("' failed")?
            .0;
        if !command.contains(message) {
            return None;
        }
    }
    Some(())
}

fn tap(text: &str, case: &str, expect: &str, standalone: bool) -> Option<Report> {
    let mut lines = text.lines();
    let count: usize = lines.next()?.strip_prefix("1..")?.parse().ok()?;
    let mut cases = Vec::new();
    let (mut failed, mut target, mut matched) = (false, false, false);
    while let Some(line) = lines.next() {
        if let Some(comment) = line.strip_prefix('#') {
            // A command echoed by Bats can contain the expected text even
            // when the assertion itself failed for a different reason.
            // Buffered fixture logs can mention an assertion too. Require
            // the entire, unindented diagnostic supplied by the caller.
            if target && comment.strip_prefix(' ') == Some(expect) {
                if standalone && matched {
                    return None;
                }
                matched = true;
            }
            continue;
        }
        target = line.starts_with("not ok ");
        let label = line.strip_prefix(if target { "not ok " } else { "ok " })?;
        let (n, name) = label.split_once(' ')?;
        let directive = name.split('#').skip(1).any(|s| {
            s.split_ascii_whitespace()
                .next()
                .is_some_and(|w| w.eq_ignore_ascii_case("skip") || w.eq_ignore_ascii_case("todo"))
        });
        if n != (cases.len() + 1).to_string() || name.is_empty() || directive {
            return None;
        }
        if target {
            if failed || name != case {
                return None;
            }
            test_frame(&mut lines, standalone.then_some(expect))?;
        }
        failed |= target;
        cases.push(name.to_owned());
    }
    (cases.len() == count && (!failed || matched)).then_some(Report { cases, failed })
}

fn unittest_name(label: &str) -> Option<String> {
    // A launcher warning cannot stand in for a test with the real result
    // treated as its docstring. Validate the class, not the generated method
    // name, which may itself contain spaces and parentheses.
    let label = label.strip_suffix(')')?;
    for (at, _) in label.match_indices(" (") {
        let method = &label[..at];
        let owner = &label[at + 2..];
        // Python 3.9 prints the class, newer releases include the method.
        let class = owner
            .strip_suffix(method)
            .and_then(|s| s.strip_suffix('.'))
            .unwrap_or(owner);
        if !method.is_empty()
            && class.contains('.')
            && class.split('.').all(|s| {
                !s.is_empty() && !s.contains(['(', ')', '=']) && !s.chars().any(char::is_whitespace)
            })
        {
            return Some(format!("{class}.{method}"));
        }
    }
    None
}

fn unittest(text: &str, case: &str, expect: &str) -> Option<Report> {
    let mut lines = text.lines();
    let mut cases = Vec::new();
    let mut failure = None;
    loop {
        let line = lines.next()?;
        if line.is_empty() {
            break;
        }
        let (label, doc, result) = if let Some((label, result)) = line.rsplit_once(" ... ") {
            (label, None, result)
        } else {
            let (doc, result) = lines.next()?.rsplit_once(" ... ")?;
            (line, Some(doc), result)
        };
        let name = unittest_name(label)?;
        match result {
            "ok" => (),
            "FAIL" if failure.is_none() && name == case => failure = Some((label, doc)),
            _ => return None,
        }
        cases.push(name);
    }
    let rule = "-".repeat(70);
    if let Some((label, doc)) = failure {
        if lines.next()? != "=".repeat(70)
            || lines.next()? != format!("FAIL: {label}")
            || (doc.is_some() && lines.next() != doc)
            || lines.next()? != rule
            || lines.next()? != "Traceback (most recent call last):"
        {
            return None;
        }
        let method = case.rsplit('.').next()?;
        let mut first_frame = None;
        let (mut assertion, mut matched) = (false, false);
        loop {
            let line = lines.next()?;
            if line == rule {
                break;
            }
            if line == "Traceback (most recent call last):" {
                // A caught error is not evidence of the final failure.
                first_frame = None;
                assertion = false;
                matched = false;
            } else if first_frame.is_none() && line.starts_with("  File \"") {
                first_frame = Some(line.rsplit_once(", in ")?.1);
            } else if let Some(message) = line.strip_prefix("AssertionError: ") {
                assertion = true;
                matched |= message.contains(expect);
            } else if assertion {
                matched |= line.contains(expect);
            }
        }
        // setUp/tearDown assertions also appear under the selected name.
        if !matched || first_frame != Some(method) {
            return None;
        }
    } else if lines.next()? != rule {
        return None;
    }
    let timing = lines.next()?.strip_prefix("Ran ")?;
    let separator = if cases.len() == 1 {
        " test in "
    } else {
        " tests in "
    };
    let (total, time) = timing.split_once(separator)?;
    if total != cases.len().to_string()
        || !time.strip_suffix('s')?.parse::<f64>().ok()?.is_finite()
        || !lines.next()?.is_empty()
    {
        return None;
    }
    let failed = failure.is_some();
    let summary = if failed { "FAILED (failures=1)" } else { "OK" };
    (lines.next()? == summary && lines.next().is_none()).then_some(Report { cases, failed })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unittest_rejects_a_diagnostic_as_a_test_label() {
        let suite = format!(
            "test_a (test_rows.Rows) ... ok\n\n{}\nRan 1 test in 0.001s\n\nOK\n",
            "-".repeat(70)
        );
        assert!(unittest(&suite, "", "").is_some());
        for label in [
            "test_render (plain mode) (test_rows.Rows.test_render (plain mode))",
            "test_render (plain mode) (test_rows.Rows)",
        ] {
            assert_eq!(
                unittest_name(label).unwrap(),
                "test_rows.Rows.test_render (plain mode)"
            );
        }
        for warning in [
            "python3: error (errno=Operation not permitted)",
            "bad (no_module)",
            "test (bad..name)",
        ] {
            assert!(unittest(&format!("{warning}\n{suite}"), "", "").is_none());
        }
    }

    #[test]
    fn tap_requires_one_specific_failure_with_a_complete_unchanged_plan() {
        let original = "1..2\nnot ok 1 final row\n# (in test file rows.bats, line 4)\n# expected three\nok 2 control\n";
        let run = |s: &str| {
            parse(
                Format::Tap,
                Run::Combined,
                s,
                1,
                "final row",
                "expected three",
            )
        };
        assert!(run(original).unwrap().failed);
        for invalid in [
            original.replace("1..2", "1..3"),
            original.replace("2 control", "3 control"),
            original.replace("control", "control # skip disabled"),
            original.replace("control", "control # TODO"),
            original.replace("control", "final row"),
            original.replace("ok 2", "not ok 2"),
            original.replace("in test file", "from function `setup' in test file"),
            original.replace("expected three", "setup error") + "# expected three\n",
            original.replace("# expected three", "#   `expected three' failed"),
            original.replace("# expected three", "# checking expected three"),
            original.to_owned() + "Bail out!\n",
        ] {
            assert!(run(&invalid).is_err(), "{invalid}");
        }
        assert!(parse(
            Format::Tap,
            Run::Combined,
            original,
            0,
            "final row",
            "expected three"
        )
        .is_err());
    }
}
