//! What the user has answered in this clone. The list can come from anybody, so an
//! answer that stands only there is not known to be the user's.
use crate::list::Row;
use crate::project::Project;
use crate::store;
use reader::parse::{split_tags, Status};
use std::io;
use std::path::PathBuf;

const LIMIT: usize = 200;

/// The issue and its answer, the oldest first.
type Answers = Vec<(String, String)>;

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
pub fn add(project: &Project, id: &str, answer: &str) {
    let Some(path) = file(project) else { return };
    let _ = store::update(&path, "[]", |old| -> io::Result<_> {
        let mut all: Answers = serde_json::from_str(old).unwrap_or_default();
        all.retain(|(known, _)| known != id);
        all.push((id.to_owned(), answer.to_owned()));
        let extra = all.len().saturating_sub(LIMIT);
        all.drain(..extra);
        Ok((serde_json::to_string_pretty(&all)?, ()))
    });
}

/// What the user has answered here for this issue.
pub fn given(project: &Project, id: &str) -> Option<String> {
    let mut all = load(project).into_iter();
    all.find(|(known, _)| known == id).map(|(_, answer)| answer)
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
    answers.any(|(_, answer)| known.as_deref() != Some(*answer))
}
