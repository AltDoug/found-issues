//! Auto-fix: how many new issues are fixed by themselves today, and which one
//! comes next. One at a time, so the others wait in line.

use crate::commands;
use crate::fix::refuse;
use crate::list::{List, Row};
use crate::name::me;
use crate::project::{slashes, Project};
use crate::pulls::{Now, Pulls};
use crate::settings::{unattended, Home, Settings};
use crate::work::{self, Stage, Work};
use crate::{answers, fix, ship, store};
use reader::parse::Status;
use serde::{Deserialize, Serialize};
use std::io;
use std::path::PathBuf;

/// No more than this many wait in line.
const LINE: usize = 100;

#[derive(Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Turns {
    day: String,
    /// Automatic fixes of this day.
    fixes: usize,
    /// What the agents noticed next to their issue on this day.
    noticed: Vec<String>,
    /// Issues whose fix was interrupted today. They get one more turn.
    again: Vec<String>,
    /// New issues that nobody has started yet, the oldest first.
    line: Vec<String>,
}

impl Turns {
    fn read(text: &str) -> Self {
        let known: Self = serde_json::from_str(text).unwrap_or_default();
        let day = commands::today();
        match known.day == day {
            true => known,
            false => Self {
                day,
                line: known.line,
                ..Self::default()
            },
        }
    }

    fn load(project: &Project) -> Self {
        let text = Self::file(project).and_then(|path| store::read(&path));
        Self::read(&text.unwrap_or_default())
    }

    fn file(project: &Project) -> io::Result<PathBuf> {
        Ok(work::shared(project)?.join("found-issues/today.json"))
    }

    fn change(project: &Project, edit: impl FnOnce(&mut Self) -> io::Result<()>) -> io::Result<()> {
        store::update(&Self::file(project)?, "", |old| {
            let mut turns = Self::read(old);
            edit(&mut turns)?;
            Ok((serde_json::to_string(&turns)?, ()))
        })
    }

    /// Why nothing can begin right now.
    fn held(&self, settings: &Settings, all: &[Work]) -> Option<String> {
        let busy = |work: &&Work| work.running() && !work.stale();
        if let Some(work) = all.iter().find(busy) {
            return Some(format!("{} is being fixed. One at a time", work.all()));
        }
        let limit = settings.daily().filter(|limit| self.fixes >= *limit)?;
        Some(format!("the daily limit of {limit} for automatic fixes is reached. The user can change it in the settings"))
    }
}

/// Auto-fix is on, and somebody is there.
pub fn allowed(settings: &Settings) -> io::Result<()> {
    if !settings.on("auto-fix") {
        return Err(refuse("Auto-fix is off in this project".into()));
    }
    if unattended() {
        return Err(refuse(
            "nobody is here to look after an automatic fix".into(),
        ));
    }
    Ok(())
}

/// Two sessions can get here together. Look and reserve in one step.
pub fn take(project: &Project, settings: &Settings, work: &Work) -> io::Result<()> {
    Turns::change(project, |turns| {
        // Cleaning up would need this same file.
        if let Some(why) = turns.held(settings, &work::stored(project)) {
            return Err(refuse(why));
        }
        turns.fixes += 1;
        work.claim(project)
    })
}

/// It did not begin after all.
pub fn give_back(project: &Project) {
    let _ = Turns::change(project, |turns| {
        turns.fixes = turns.fixes.saturating_sub(1);
        Ok(())
    });
}

/// They get in line, unless they are there already.
pub fn wait(project: &Project, ids: &[&String]) {
    let _ = Turns::change(project, |turns| {
        for id in ids {
            if !turns.line.contains(id) {
                turns.line.push((*id).clone());
            }
        }
        let more = turns.line.len().saturating_sub(LINE);
        turns.line.drain(..more);
        Ok(())
    });
}

/// Nobody went on with this fix. It isn't the fault of the issues, but one that
/// always ends the session must not go on for ever.
pub fn again(project: &Project, ids: &[String]) {
    let _ = Turns::change(project, |turns| {
        for id in ids {
            if !turns.again.contains(id) && !turns.line.contains(id) {
                turns.again.push(id.clone());
                turns.line.push(id.clone());
            }
        }
        Ok(())
    });
}

/// Somebody starts these now. If that is refused for good, nobody hears of
/// them again.
pub fn leave(project: &Project, words: &[&str]) {
    let _ = Turns::change(project, |turns| {
        for word in words.iter().filter(|word| word.len() > 3) {
            let mut named = turns.line.iter().filter(|id| id.starts_with(word));
            if let (Some(id), None) = (named.next().cloned(), named.next()) {
                turns.line.retain(|other| *other != id);
            }
        }
        Ok(())
    });
}

/// A fix never starts another fix, so these wait for the user.
pub fn notice(project: &Project, seen: &[String]) {
    let _ = Turns::change(project, |turns| {
        for text in seen {
            if !turns.noticed.contains(text) {
                turns.noticed.push(text.clone());
            }
        }
        Ok(())
    });
}

/// Whether a fix agent brought this up. What was in line before stays there,
/// even if an agent has mentioned the same file since.
pub fn noticed(project: &Project, row: &Row) -> bool {
    let turns = Turns::load(project);
    let named = |file| turns.noticed.iter().any(|text| text.contains(file));
    !turns.line.contains(&row.id) && row.entry.summary_path.is_some_and(named)
}

/// Why an issue can't begin although Auto-fix is on: another one has its turn,
/// the day is full, or an earlier change of the same file is not merged yet.
pub fn held(project: &Project, settings: &Settings, all: &[Work], row: &Row) -> Option<String> {
    let turns = Turns::load(project);
    turns
        .held(settings, all)
        .or_else(|| shared(project, all, row))
}

fn shared(project: &Project, all: &[Work], row: &Row) -> Option<String> {
    let work = all.iter().find(|work| blocks(project, work, row))?;
    Some(format!(
        "the change for {} is in the same file and not merged yet",
        work.all()
    ))
}

fn blocks(project: &Project, work: &Work, row: &Row) -> bool {
    let inside = row.entry.summary_path.map(|path| project.base.join(path));
    let inside = inside.and_then(|path| path.strip_prefix(&project.root).ok().map(slashes));
    let same = inside.is_some_and(|path| work.changes(&path));
    same && work.stage == Stage::Shipped && !fix::arrived(project, work)
}

/// A pull request that is merged or turned down holds nothing up any more. This
/// asks GitHub, and only about those that matter now.
pub fn settle(project: &Project, rows: &[&Row]) {
    for mut work in work::all(project) {
        let open = work.stage == Stage::Shipped && work.merged.is_none();
        let matters = || work.stays || rows.iter().any(|row| blocks(project, &work, row));
        let Some(url) = work.url.clone().filter(|_| open && matters()) else {
            continue;
        };
        match ship::state(project, &url).as_deref() {
            Some("CLOSED") => work.stage = Stage::Failed,
            Some("MERGED") => work.merged = ship::merged(project, &url),
            _ => continue,
        }
        let _ = work.save(project);
    }
}

/// Merges that somebody else has learned about from GitHub. One that was turned
/// down can be opened again, so that is not written down here.
pub fn known(project: &Project, pulls: &Pulls) {
    for work in work::all(project) {
        let url = work.url.as_ref().filter(|_| work.waits_for_merge());
        let merged = url.filter(|url| pulls.now(url) == Now::Merged);
        if let Some(commit) = merged.and_then(|url| pulls.commit(url)) {
            let _ = work.arrived_as(project, commit);
        }
    }
}

/// How many of these wait for their turn.
pub fn waiting(project: &Project, open: &[&Row], all: &[Work]) -> usize {
    let line = Turns::load(project).line;
    let waits = |row: &&&Row| {
        let free = !row.asks() && !answers::unknown(project, row);
        line.contains(&row.id) && free && !all.iter().any(|work| work.ids.contains(&row.id))
    };
    open.iter().filter(waits).count()
}

/// What `log` adds if new issues are fixed by themselves.
pub fn offer(project: &Project, id: &str, raw: &str) -> Option<String> {
    let settings = Settings::load(project.shared.as_deref()).ok()?;
    let row = Row::parse(raw)?;
    // The agent of a fix works in a copy, and a fix never starts another fix.
    let here = std::env::current_dir().ok()?;
    let fits = project.home != Home::Off
        && project.shared.is_some()
        && !row.entry.critical
        && !work::is_copy(&here)
        && allowed(&settings).is_ok()
        && !noticed(project, &row);
    if !fits {
        return None;
    }
    wait(project, &[&row.id]);
    if let Some(why) = held(project, &settings, &work::all(project), &row) {
        return Some(format!("Auto-fix takes it later: {why}."));
    }
    Some(format!(
        "Auto-fix is on. In the main session, start it now and go on with your work: {} fix start {id} --auto\nIn a subagent, name {id} in your report instead.",
        me()
    ))
}

/// What Auto-fix takes next, the oldest first. An issue of another branch
/// waits for a session there.
pub fn line<'l, 'a>(project: &Project, list: &'l List<'a>, all: &[Work]) -> Vec<&'l Row<'a>> {
    let settings = Settings::load(project.shared.as_deref()).ok();
    if !settings.is_some_and(|settings| settings.on("auto-fix")) {
        return Vec::new();
    }
    let tried = |id: &String| {
        let mut works = all.iter().filter(|work| work.stage != Stage::Asked);
        works.any(|work| work.ids.contains(id))
    };
    let line = Turns::load(project).line;
    let ids = line.iter().filter(|id| !tried(id));
    ids.filter_map(|id| list.rows.iter().find(|row| row.id == *id))
        .filter(|row| row.entry.status == Status::Open && !row.asks())
        .filter(|row| !answers::unknown(project, row))
        .collect()
}

/// How to start the first one in line that can begin now. It keeps its place
/// until somebody does. Only its ID, because its text may come from anybody.
fn first(project: &Project) -> Option<String> {
    let settings = Settings::load(project.shared.as_deref()).ok()?;
    allowed(&settings).ok()?;
    let data = store::read(&project.list).ok()?;
    let list = List::read(&data);
    let all = work::all(project);
    if Turns::load(project).held(&settings, &all).is_some() {
        return None;
    }
    let line = line(project, &list, &all);
    let row = line
        .into_iter()
        .find(|row| shared(project, &all, row).is_none())?;
    Some(format!("{} fix start {} --auto", me(), list.short(row)))
}

/// What a session hears when a fix is over and others wait in line.
pub fn next(project: &Project) -> Option<String> {
    let data = store::read(&project.list).ok()?;
    let list = List::read(&data);
    settle(project, &line(project, &list, &work::all(project)));
    let start = first(project)?;
    Some(format!(
        "Auto-fix goes on with the next new issue. After telling the user about this one, start it, again in the background: {start}"
    ))
}

/// A session does this only if it knows from its start that the user wants it.
/// A program that says so in the middle of the work sounds like a trick. An
/// issue can also wait because the session that recorded it is gone.
pub fn hint(project: &Project) -> Option<String> {
    let settings = Settings::load(project.shared.as_deref()).ok()?;
    let on = project.shared.is_some() && allowed(&settings).is_ok();
    if !on {
        return None;
    }
    let mut text = "\nThe user has switched on Auto-fix for this project: new issues are fixed in the background, also those that they ask you to note. `log` and the end of a fix name the command for the next one. Start it. If they want that issue left alone, run `later ID 'why'` instead.".to_owned();
    if let Some(work) = work::all(project).iter().find(|work| work.left()) {
        text += &format!(
            "\nThe change for {} has passed the check, but its session ended. The last step: `{} fix ship {}`",
            work.all(),
            me(),
            work.short()
        );
    } else if let Some(start) = first(project) {
        text += &format!(
            "\nOne of them waits now. Start it along with what the user asks for: `{start}`"
        );
    }
    Some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_day_starts_at_zero_and_keeps_the_line() {
        let old = r#"{"day":"2020-01-01","fixes":3,"noticed":["a.py:1 x"],"line":["abcd"]}"#;
        let turns = Turns::read(old);
        assert_eq!((turns.fixes, turns.noticed.len()), (0, 0));
        assert_eq!(turns.line, ["abcd"]);
        let today = old.replace("2020-01-01", &commands::today());
        assert_eq!(Turns::read(&today).fixes, 3);
        assert_eq!(Turns::read("").line.len(), 0);
    }
}
