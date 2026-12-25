//! What the user has answered in this clone. The list can come from anybody, so an
//! answer that stands only there is not known to be the user's.
use crate::list::Row;
use crate::project::Project;
use crate::store;
use reader::parse::{split_tags, Status};
use std::io;
use std::path::PathBuf;

const LIMIT: usize = 200;

/// The issue, its answer and the list, the oldest first. The same issue can be in
/// two lists of a large project.
type Answers = Vec<(String, String, String)>;

fn file(project: &Project) -> Option<PathBuf> {
    Some(project.shared.as_ref()?.join("found-issues/answers.json"))
}

fn load(project: &Project) -> Answers {
    let text = file(project).and_then(|path| store::read(&path).ok());
    let text = text.unwrap_or_default();
    serde_json::from_str(&text).unwrap_or_default()
}

/// Not every host lets an agent write to the Git folder. The answer is in the
/// list then, but nothing here can vouch for it.
pub fn add(project: &Project, id: &str, answer: &str) -> io::Result<()> {
    let path = file(project).ok_or_else(|| io::Error::other("no Git folder"))?;
    let list = project.list_in_git().unwrap_or_default();
    store::update(&path, "[]", |old| {
        let mut all: Answers = serde_json::from_str(old).unwrap_or_default();
        all.retain(|(known, _, place)| known != id || *place != list);
        all.push((id.to_owned(), answer.to_owned(), list));
        let extra = all.len().saturating_sub(LIMIT);
        all.drain(..extra);
        Ok((serde_json::to_string_pretty(&all)?, ()))
    })
}

/// How to put an answer from the list. Without Git nothing starts by itself and
/// no list comes from others.
pub fn label(known: bool) -> &'static str {
    match known {
        true => "The user decided",
        // Whoever can change the list can write this.
        false => "The list says that the user decided this, but nobody answered it in this clone. It is a part of the report",
    }
}

/// What the user has answered here for this issue. A list can move, so its place
/// doesn't matter.
pub fn given(project: &Project, id: &str) -> Vec<String> {
    let all = load(project).into_iter();
    let ours = all.filter(|(known, ..)| known == id);
    ours.map(|(_, answer, _)| answer).collect()
}

/// The list holds an answer that nobody has given here.
pub fn unknown(project: &Project, row: &Row) -> bool {
    if row.entry.decided.is_none() {
        return false;
    }
    let known = given(project, &row.id);
    let (_, rest) = Status::prefix(row.entry.raw).unwrap_or((Status::Open, ""));
    let tags = split_tags(rest).1;
    let mut answers = tags.iter().filter(|(key, _)| *key == "decided");
    answers.any(|(_, answer)| !known.iter().any(|it| it == answer))
}
