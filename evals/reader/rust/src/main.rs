mod ledger;
mod parse;

use parse::Status;
use std::env;
use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;

struct Options {
    start: PathBuf,
    filter: Option<Status>,
}

fn options(mut args: impl Iterator<Item = String>) -> Result<Options, String> {
    if args.next().as_deref() != Some("list") {
        return Err("expected list --json".into());
    }
    let mut status = String::from("open");
    let mut cwd = String::new();
    let mut json = false;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--json" => json = true,
            "--cwd" => cwd = args.next().ok_or("--cwd requires a path")?,
            "--status" => {
                status = args
                    .next()
                    .ok_or("--status requires a value (open|deferred|fixed|all)")?
            }
            // --path filters the text list only, just as in the public CLI.
            "--path" => {
                args.next()
                    .filter(|s| !s.is_empty())
                    .ok_or("--path requires a path")?;
            }
            _ if arg.starts_with("--path=") => (),
            _ if arg.starts_with("--cwd=") => cwd = arg[6..].to_owned(),
            _ if arg.starts_with("--status=") => status = arg[9..].to_owned(),
            _ => return Err(format!("unknown option: {arg}")),
        }
    }
    if !json {
        return Err("expected list --json".into());
    }
    let filter =
        match status.as_str() {
            "all" => None,
            other => Some(Status::from_name(other).ok_or_else(|| {
                format!("invalid --status: {other} (use open|deferred|fixed|all)")
            })?),
        };
    let start = if cwd.is_empty() {
        env::var_os("CLAUDE_PROJECT_DIR")
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."))
    } else {
        PathBuf::from(cwd)
    };
    Ok(Options { start, filter })
}

fn run(opts: Options) -> io::Result<()> {
    let data = ledger::read(&opts.start)?;
    let rows = ledger::entries(&data, opts.filter);
    let mut output = io::BufWriter::new(io::stdout().lock());
    serde_json::to_writer(&mut output, &rows)?;
    output.write_all(b"\n")?;
    output.flush()
}

fn main() -> ExitCode {
    let args = env::args_os()
        .skip(1)
        .map(|s| s.into_string())
        .collect::<Result<Vec<_>, _>>();
    let result = args
        .map_err(|_| "expected UTF-8 arguments".to_string())
        .and_then(|args| options(args.into_iter()));
    match result {
        Err(error) => {
            eprintln!("found-issues list: {error}");
            ExitCode::from(2)
        }
        Ok(opts) => match run(opts) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("found-issues list: {error}");
                ExitCode::FAILURE
            }
        },
    }
}
