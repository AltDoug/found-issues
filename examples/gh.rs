//! Plays GitHub in the tests: writes down each call and answers from a file.
use serde_json::{json, Value};
use std::io::{self, IsTerminal, Read, Write};
use std::{env, fs, process};

fn main() -> io::Result<()> {
    let own = env::current_exe()?;
    let here = own.parent().expect("a folder");
    let args: Vec<String> = env::args().skip(1).collect();
    let mut text = String::new();
    if !io::stdin().is_terminal() {
        io::stdin().read_to_string(&mut text)?;
    }
    let mut calls = fs::File::options();
    let mut calls = calls.create(true).append(true).open(here.join("calls"))?;
    calls.write_all(format!("{}\n", json!([args, text])).as_bytes())?;
    let answers: Value = serde_json::from_slice(&fs::read(here.join("answers"))?)?;
    // An answer can be meant for one pull request only.
    let one = answers.get(args[..args.len().min(3)].join(" "));
    let key = match args.first().map(String::as_str) {
        Some("api") => args.last().cloned().unwrap_or_default(),
        _ => args[..args.len().min(2)].join(" "),
    };
    // A merged pull request has a commit. Not every test needs it.
    let commit = args.iter().any(|arg| arg == "mergeCommit");
    let commit = commit.then(|| &answers["pr view mergeCommit"]);
    let commit = commit.filter(|it| !it.is_null());
    match commit.or(one).unwrap_or(&answers[&key]) {
        Value::Null => {
            eprintln!("HTTP 404: Not Found ({key})");
            process::exit(1)
        }
        Value::Object(answer) if answer.contains_key("fails") => {
            eprintln!("{}", answer["fails"].as_str().unwrap_or_default());
            process::exit(4)
        }
        Value::String(answer) => println!("{answer}"),
        answer => println!("{answer}"),
    }
    Ok(())
}
