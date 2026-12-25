//! Everything that changes the list, and what each step answers.
use crate::git::{git, git_exact};
use crate::list::{insert, is_date, is_id, mark, replace, tag_value, List, Row, HEAD};
use crate::merge::{combine, inside, leftover, settle, single, typed, without, Settled};
use crate::name::me;
use crate::observe::{hidden, observation};
use crate::project::Project;
use crate::settings::{self, Home};
use crate::work::{self, Stage};
use crate::{answers, fix, invalid, kept, store};
use reader::parse::Status;
use std::cell::RefCell;
use std::env;
use std::io;

const CLOSING: [&str; 3] = ["verified", "fixed", "closure"];
const WAITING: [&str; 4] = ["until", "reason", "mute-until", "touched"];

pub fn today() -> String {
    let now = time::OffsetDateTime::now_local();
    let now = now.unwrap_or_else(|_| time::OffsetDateTime::now_utc());
    now.date().to_string()
}

fn wrong(why: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, why)
}

/// An entry in one line, short enough for a conversation.
pub fn title(row: &Row) -> String {
    let text = match row.text().char_indices().nth(140) {
        Some((end, _)) => format!("{}…", &row.text()[..end]),
        None => row.text().to_owned(),
    };
    clean(&match row.place() {
        "" => text,
        place => format!("{place} — {text}"),
    })
}

fn many(count: usize, one: &str, more: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { more })
}

pub fn waiting(count: usize) -> String {
    many(
        count,
        "waits for the user's answer",
        "wait for the user's answer",
    )
}

/// Text from the list may come from anybody. Show no hidden signs.
pub fn clean(text: &str) -> String {
    let mut before = ' ';
    let signs = text.chars().map(|sign| {
        let shown = !hidden(before, sign);
        before = sign;
        if shown {
            sign
        } else {
            '�'
        }
    });
    signs.collect()
}

fn open_here() -> io::Result<Project> {
    let project = work::here()?;
    project.writable()?;
    Ok(project)
}

fn settle_first() -> io::Error {
    io::Error::other(format!(
        "the list has a merge conflict. Settle it first: {} merge",
        me()
    ))
}

/// Read and change the list in one step. A conflict stops everything but `merge`.
fn change<T>(
    project: &Project,
    edit: impl FnOnce(&str, &List) -> io::Result<(String, T)>,
) -> io::Result<T> {
    store::update(&project.list, HEAD, |data| {
        let list = List::read(data);
        if list.conflicts > 0 {
            return Err(settle_first());
        }
        edit(data, &list)
    })
}

fn shown(project: &Project) -> String {
    let path = project.list.strip_prefix(&project.root);
    path.map_or_else(|_| "the private list".into(), crate::project::slashes)
}

/// With `wait` it is not fixed before the user asks for it.
pub fn log(critical: bool, wait: bool, text: &str) -> io::Result<String> {
    let project = open_here()?;
    let cwd = crate::project::real(&env::current_dir()?)?;
    let seen = observation(&project, &cwd, text)?;
    fix::close_arrived(&project, true);
    let new = !project.exists();
    let today = today();
    let flag = if critical { " [!]" } else { "" };
    let line = |text: &str| {
        let mut raw = format!("- [open]{flag} {today} {} — {text}", seen.place);
        if let Some(value) = &seen.suggested {
            raw += &format!(" (suggested: {value})");
        }
        raw
    };
    let same = |a: &str, b: &str| a.to_lowercase() == b.to_lowercase();
    let (answer, raw) = change(&project, |data, list| {
        let mut raw = line(&seen.text);
        let file = Row::parse(&raw).ok_or_else(invalid)?.file();
        let known = list.rows.iter().find(|row| {
            row.entry.status != Status::Fixed && row.file() == file && same(row.text(), &seen.text)
        });
        if let Some(row) = known {
            let answer = format!("Already recorded as {}: {}", list.short(row), title(row));
            return Ok((data.to_owned(), (answer, None)));
        }
        // Closed earlier today and back again. It needs a name of its own.
        let mut times = 1;
        while list
            .rows
            .iter()
            .any(|row| Some(&row.id) == Row::parse(&raw).map(|r| r.id).as_ref())
        {
            times += 1;
            raw = line(&format!("{} (again {times})", seen.text));
        }
        let text = insert(data, &raw);
        let after = List::read(&text);
        let row = Row::parse(&raw).ok_or_else(invalid)?;
        let mut answer = format!("Recorded {}: {}", after.short(&row), title(&row));
        let near: Vec<_> = after
            .rows
            .iter()
            .filter(|r| r.entry.status != Status::Fixed && r.file() == file && r.id != row.id)
            .collect();
        if !near.is_empty() {
            answer += &format!(
                "\nAlso open for {}:",
                clean(row.entry.summary_path.unwrap_or(row.place()))
            );
            for other in near.iter().take(3) {
                answer += &format!("\n  {}  {}", after.short(other), title(other));
            }
            if near.len() > 3 {
                answer += &format!("\n  and {} more", near.len() - 3);
            }
            answer += &format!(
                "\nIf one of them is the same problem: {} close {} 'duplicate'",
                me(),
                after.short(&row)
            );
        }
        Ok((text, (answer, Some(raw))))
    })?;
    let Some(raw) = raw else { return Ok(answer) };
    kept::add(&project, &raw);
    let mut answer = answer;
    let id = answer
        .split([' ', ':'])
        .nth(1)
        .unwrap_or_default()
        .to_owned();
    if seen.unknown_file {
        answer += &format!(
            "\nNote: there is no file {} in this project.",
            clean(&seen.place)
        );
    }
    let list = shown(&project);
    match project.home {
        Home::Project if new && project.shared.is_some() => {
            answer += &format!(
                "\nCreated {list} for this project. Add it to your next commit.\nIf it should not be part of the project: {} settings list private", me()
            );
        }
        Home::Project if project.shared.is_some() => {
            answer += &format!("\nAdd {list} to your next commit.");
        }
        _ => (),
    }
    let offer = (!wait).then(|| crate::turn::offer(&project, &id, &raw));
    if let Some(offer) = offer.flatten() {
        answer += &format!("\n{offer}");
    }
    Ok(answer)
}

/// The entry that a word means, among those that `wanted` accepts.
pub fn pick<'l, 'a>(
    list: &'l List<'a>,
    word: &str,
    wanted: impl Fn(&Row) -> bool,
) -> io::Result<Option<&'l Row<'a>>> {
    let word = word.trim_start_matches('#');
    let fits = |row: &&Row| {
        if is_id(word) {
            row.id.starts_with(word)
        } else {
            row.place().to_lowercase() == word.to_lowercase()
        }
    };
    let found: Vec<_> = list
        .rows
        .iter()
        .filter(|row| wanted(row))
        .filter(fits)
        .collect();
    match found.as_slice() {
        [] => Ok(None),
        [one] => Ok(Some(one)),
        many => {
            let lines = many
                .iter()
                .map(|row| format!("\n  {}  {}", row.id, title(row)));
            Err(wrong(format!(
                "{word} fits several entries:{}",
                lines.collect::<String>()
            )))
        }
    }
}

pub fn no_entry(project: &Project, word: &str) -> io::Error {
    let kept = if is_id(word) {
        kept::find(project, word)
    } else {
        Vec::new()
    };
    if let [one] = kept.as_slice() {
        return wrong(format!(
            "{word} is not in the list of this branch. It was recorded on {}. Close it there, or bring it here: {} restore {word}",
            one.branch,
            me()
        ));
    }
    wrong(format!("no open issue {word}. All IDs: {} list", me()))
}

/// IDs or `file:line`, and at the end maybe a sentence.
fn words(args: &[String]) -> io::Result<(Vec<&str>, Option<&str>)> {
    let args: Vec<_> = args.iter().map(|arg| arg.trim()).collect();
    let is_place = |word: &str| !word.contains(' ') && word.contains([':', '/', '.']);
    let (last, rest) = args.split_last().ok_or_else(invalid)?;
    if rest.is_empty() || is_id(last) || (is_place(last) && !last.is_empty()) {
        return Ok((args, None));
    }
    Ok((rest.to_vec(), Some(*last).filter(|s| !s.is_empty())))
}

pub fn close(args: &[String]) -> io::Result<String> {
    let mut args = args.to_vec();
    let before = args.len();
    args.retain(|arg| arg != "--by-user");
    let by_user = args.len() < before;
    let (ids, reason) = words(&args)?;
    let project = open_here()?;
    if !project.exists() {
        return Err(no_entry(&project, ids[0]));
    }
    fix::close_arrived(&project, true);
    close_in(&project, &ids, reason, by_user)
}

pub fn close_in(
    project: &Project,
    ids: &[&str],
    reason: Option<&str>,
    by_user: bool,
) -> io::Result<String> {
    let (mut answers, closed) = change(project, |data, list| {
        let mut text = data.to_owned();
        let (mut answers, mut closed) = (Vec::new(), Vec::new());
        for word in ids {
            let Some(row) = pick(list, word, |row| row.entry.status != Status::Fixed)? else {
                let Some(row) = pick(list, word, |row| row.entry.status == Status::Fixed)? else {
                    return Err(no_entry(project, word));
                };
                answers.push(format!(
                    "Already closed {}: {}",
                    list.short(row),
                    title(row)
                ));
                continue;
            };
            let id = list.short(row);
            if (row.entry.critical || row.entry.hold.is_some()) && !by_user {
                return Err(io::Error::other(format!(
                    "{id} needs the user's word ({}). Ask whether it is solved, then: {} close {id} --by-user",
                    if row.entry.critical { "marked critical" } else { "on hold" },
                    me()
                )));
            }
            let raw = closed_line(row.entry.raw, reason, by_user);
            text = replace(&text, row.entry.line_no, &raw);
            answers.push(format!("Closed {id}: {}", title(row)));
            closed.push(row.id.clone());
        }
        // The same entry can stand in the file twice after a merge.
        for id in &closed {
            text = single(&text, id);
        }
        Ok((text, (answers, closed)))
    })?;
    if !closed.is_empty() && project.list_in_git().is_some() {
        answers.push(format!("Commit {} together with the fix.", shown(project)));
    }
    Ok(answers.join("\n"))
}

fn closed_line(raw: &str, reason: Option<&str>, by_user: bool) -> String {
    let (why, today) = (reason.map(tag_value), today());
    let mut tags = Vec::new();
    if let Some(why) = &why {
        tags.push(("closure", why.as_str()));
    }
    tags.push(("verified", if by_user { "review" } else { "ai" }));
    tags.push(("fixed", &today));
    let drop = [&CLOSING[..], &["until", "mute-until", "hold"]].concat();
    mark(raw, Status::Fixed, &drop, &tags)
}

/// This list with the entry closed. It may not know the entry yet.
pub fn closed_in(data: &str, raw: &str, reason: Option<&str>) -> io::Result<String> {
    let list = List::read(data);
    if list.conflicts > 0 {
        return Err(settle_first());
    }
    let id = Row::parse(raw).ok_or_else(invalid)?.id;
    let text = match list.rows.iter().find(|row| row.id == id) {
        Some(row) => {
            let line = closed_line(row.entry.raw, reason, false);
            replace(data, row.entry.line_no, &line)
        }
        None => insert(data, &closed_line(raw, reason, false)),
    };
    Ok(single(&text, &id))
}

/// This entry now travels with the branch of its fix. Two branches with their
/// own versions of a new line would only give a conflict.
pub fn hand_over(here: &Project, id: &str, branch: &str) -> io::Result<()> {
    let mut raw = None;
    let left = change(here, |data, list| {
        let row = list.rows.iter().find(|row| row.id == id);
        raw = row.map(|row| row.entry.raw.to_owned());
        let text = without(data, id);
        let left = List::read(&text).rows.len();
        Ok((text, left))
    })?;
    if let Some(raw) = raw {
        kept::add_for(here, &raw, branch);
    }
    let path = here.list.to_string_lossy();
    let known = git(&here.root, &["ls-files", "--error-unmatch", "--", &path]).is_ok();
    if left == 0 && !known && store::read(&here.list)? == HEAD {
        std::fs::remove_file(&here.list)?;
    }
    Ok(())
}

/// Change one entry that is still open and say what it is now.
fn edit_one(
    word: &str,
    said: &str,
    wanted: impl Fn(&Row) -> bool,
    new: impl Fn(&Row) -> String,
) -> io::Result<String> {
    let project = open_here()?;
    if !project.exists() {
        return Err(no_entry(&project, word));
    }
    edit_in(&project, word, said, wanted, new)
}

fn edit_in(
    project: &Project,
    word: &str,
    said: &str,
    wanted: impl Fn(&Row) -> bool,
    new: impl Fn(&Row) -> String,
) -> io::Result<String> {
    change(project, |data, list| {
        let row = pick(list, word, wanted)?.ok_or_else(|| no_entry(project, word))?;
        let text = replace(data, row.entry.line_no, &new(row));
        Ok((
            single(&text, &row.id),
            format!("{said} {}: {}", list.short(row), title(row)),
        ))
    })
}

fn not_closed(row: &Row) -> bool {
    row.entry.status != Status::Fixed
}

/// Put aside, until a day or for a reason.
pub fn later(word: &str, why: Option<&str>) -> io::Result<String> {
    let why = why.map(tag_value);
    let date = why
        .as_deref()
        .filter(|why| is_date(why))
        .map(|day| format!("date:{day}"));
    let tag = match (&date, &why) {
        (Some(date), _) => Some(("until", date.as_str())),
        (None, Some(why)) => Some(("reason", why.as_str())),
        _ => None,
    };
    edit_one(word, "Put aside", not_closed, |row| {
        mark(row.entry.raw, Status::Deferred, &WAITING, tag.as_slice())
    })
}

pub fn reopen(word: &str) -> io::Result<String> {
    let project = open_here()?;
    let data = store::read(&project.list)?;
    let list = List::read(&data);
    if let Ok(Some(row)) = pick(&list, word, |_| true) {
        if row.entry.status == Status::Open {
            return Ok(format!("Already open {}: {}", list.short(row), title(row)));
        }
    }
    // What version 3 had linked didn't solve it either.
    let drop = [&CLOSING[..], &WAITING[..], &["PR", "commit"]].concat();
    edit_one(
        word,
        "Open again",
        |row| row.entry.status != Status::Open,
        |row| mark(row.entry.raw, Status::Open, &drop, &[]),
    )
}

fn said(text: &str) -> io::Result<String> {
    let text = tag_value(text);
    match text.contains(char::is_alphanumeric) {
        true => Ok(text),
        false => Err(wrong("there is no text after the ID".into())),
    }
}

pub fn ask(word: &str, question: &str) -> io::Result<String> {
    let project = open_here()?;
    if !project.exists() {
        return Err(no_entry(&project, word));
    }
    ask_in(&project, word, question)
}

pub fn ask_in(project: &Project, word: &str, question: &str) -> io::Result<String> {
    let question = said(question)?;
    let what = "Waits for the user's answer";
    edit_in(project, word, what, not_closed, |row| {
        mark(
            row.entry.raw,
            row.entry.status,
            &["decide", "decided"],
            &[("decide", &question)],
        )
    })
}

pub fn answer(word: &str, answer: &str) -> io::Result<String> {
    let answer = said(answer)?;
    let named = RefCell::default();
    let done = edit_one(word, "Answered", not_closed, |row| {
        named.replace(row.id.clone());
        mark(
            row.entry.raw,
            row.entry.status,
            &["decide", "decided", "hold"],
            &[("decided", &answer)],
        )
    })?;
    let project = work::here()?;
    answers::add(&project, &named.take(), &answer);
    let begun = work::find(&project, word);
    Ok(match begun {
        Ok(work) if work.stage == Stage::Asked => {
            format!("{done}\nIts fix has begun and can go on: {}", work.again())
        }
        _ => done,
    })
}

/// The three versions that Git has of a list it could not merge: the common
/// one, ours and theirs.
fn unmerged(project: &Project) -> io::Result<Option<(Option<String>, String, String)>> {
    let Some(path) = project.list_in_git() else {
        return Ok(None);
    };
    let out = git(&project.root, &["ls-files", "--unmerged", "--", &path])?;
    let version = |number: &str| {
        let mut lines = out.lines().filter_map(|line| line.split_once('\t'));
        let (line, _) = lines.find(|(line, _)| line.ends_with(number))?;
        let object = line.split(' ').nth(1)?;
        Some(git_exact(&project.root, &["cat-file", "blob", object]))
    };
    if out.is_empty() {
        return Ok(None);
    }
    let old = version(" 1").transpose()?;
    // A side without the file removed the list. Its entries stay.
    let side = |number| version(number).unwrap_or_else(|| Ok(old.clone().unwrap_or_default()));
    let (ours, theirs) = (side(" 2")?, side(" 3")?);
    Ok(Some((old, ours, theirs)))
}

pub fn merge() -> io::Result<String> {
    let project = open_here()?;
    let sides = unmerged(&project)?;
    if !project.exists() && sides.is_none() {
        return Ok("There is no list yet.".into());
    }
    let (done, left) = store::update(&project.list, HEAD, |data| {
        let done = match &sides {
            None => settle(data),
            Some((old, ours, theirs)) => {
                let mut text = combine(old.as_deref(), ours, theirs);
                let known = [old.as_deref().unwrap_or(HEAD), ours, theirs];
                let typed = typed(data, &known, &text);
                if !typed.is_empty() {
                    text = combine(None, &text, &typed);
                }
                let conflicts = inside(data).0;
                if data.contains("\r\n") && !text.contains("\r\n") {
                    text = text.replace('\n', "\r\n");
                }
                Settled {
                    text,
                    conflicts: conflicts.max(1),
                    doubles: 0,
                }
            }
        };
        let left = leftover(&done.text);
        Ok((done.text.clone(), (done, left)))
    })?;
    let mut answer = match (done.conflicts, done.doubles) {
        (0, 0) => "The list has no conflict and no double entry.".to_owned(),
        (0, n) => format!("Removed {}.", many(n, "double line", "double lines")),
        (n, _) => format!(
            "Settled {}. What both sides changed is in the list, and closed entries stay closed.",
            many(n, "conflict", "conflicts")
        ),
    };
    if let Some(line) = left {
        answer += &format!(
            "\nLine {line} of {} looks like a part of an old conflict. Remove it by hand.",
            shown(&project)
        );
    } else if let (Some(path), true) = (project.list_in_git(), sides.is_some()) {
        git(&project.root, &["add", "--", &path])?;
        answer += &format!("\n{path} is staged for the merge.");
    }
    Ok(answer)
}

/// Bring back an entry whose branch is gone, or stop asking about it.
pub fn restore(word: &str, forget: bool) -> io::Result<String> {
    let project = open_here()?;
    let found = kept::find(&project, word);
    let [one] = found.as_slice() else {
        return Err(wrong(format!("nothing to bring back with the ID {word}")));
    };
    let row = Row::parse(&one.line).ok_or_else(invalid)?;
    if forget {
        kept::forget(&project, &row.id);
        return Ok(format!("Forgotten {word}: {}", title(&row)));
    }
    let project = project.with_list(&one.list)?;
    let answer = change(&project, |data, list| {
        if list.rows.iter().any(|other| other.id == row.id) {
            return Ok((
                data.to_owned(),
                format!("Already in this list: {}", title(&row)),
            ));
        }
        let answer = format!("Back in {} as {word}: {}", shown(&project), title(&row));
        Ok((insert(data, &one.line), answer))
    })?;
    kept::add(&project, &one.line);
    Ok(answer)
}

/// `settings`, or `settings NAME VALUE [--everywhere]`.
pub fn settings(args: &[String]) -> io::Result<String> {
    let mut args: Vec<_> = args.iter().map(String::as_str).collect();
    let here = work::here()?;
    let before = args.len();
    args.retain(|arg| *arg != "--everywhere");
    let everywhere = args.len() < before || here.shared.is_none();
    let Some((name, value)) = args.split_first() else {
        return Ok(format!("{}\n\n{}", describe(&here)?, settings::help()));
    };
    let value = value.join(" ");
    let moves = *name == "list";
    if moves && List::read(&store::read(&here.list)?).conflicts > 0 {
        return Err(settle_first());
    }
    let place = here.shared.as_deref().filter(|_| !everywhere);
    settings::save(place, name, &value)?;
    let now = work::here()?;
    let mut answer = describe(&now)?;
    if everywhere {
        answer = format!("Saved for all projects without a choice of their own.\n{answer}");
    }
    let count = if moves { take_over(&here, &now)? } else { 0 };
    if count > 0 {
        answer += &format!(
            "\n{} came along.",
            many(count, "open entry", "open entries")
        );
        if now.home == Home::Private {
            answer += &format!(
                "\n{} stays as it is. Remove it from the project if you want.",
                shown(&here)
            );
        }
    }
    Ok(answer)
}

fn describe(project: &Project) -> io::Result<String> {
    let place = match (project.home, &project.shared) {
        (Home::Off, _) => project.home.meaning().to_owned(),
        // Without Git there is only one place.
        (_, None) => format!("in this folder ({})", shown(project)),
        (Home::Project, _) => format!("{} ({})", project.home.meaning(), shown(project)),
        (Home::Private, _) => project.home.meaning().to_owned(),
    };
    let settings = settings::Settings::load(project.shared.as_deref())?;
    Ok(settings.describe(&place))
}

/// After a move, the new list knows every open entry of the old one, and an
/// entry that was closed in one of them is closed in both.
fn take_over(from: &Project, to: &Project) -> io::Result<usize> {
    if from.list == to.list || to.home == Home::Off || !from.exists() {
        return Ok(0);
    }
    let data = store::read(&from.list)?;
    let old = List::read(&data);
    if old.rows.is_empty() {
        return Ok(0);
    }
    change(to, |data, list| {
        let mut text = data.to_owned();
        let mut count = 0;
        for row in &old.rows {
            let known = list.rows.iter().any(|other| other.id == row.id);
            if known || row.entry.status != Status::Fixed {
                text = insert(&text, row.entry.raw);
                count += usize::from(!known);
            }
        }
        Ok((settle(&text).text, count))
    })
}
