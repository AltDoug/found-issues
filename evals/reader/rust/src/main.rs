use found_issues_reader::{ledger, parse, summary};

use parse::Status;
use std::env;
use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;

struct Options {
    start: PathBuf,
    filter: Option<Status>,
    summary: bool,
    path: Option<String>,
}

fn options(mut args: impl Iterator<Item = String>) -> Result<Options, String> {
    if args.next().as_deref() != Some("list") {
        return Err("expected list --json".into());
    }
    let mut status = String::from("open");
    let mut cwd = String::new();
    let mut json = false;
    let mut summary = false;
    let mut path = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--json" => json = true,
            "--summary" => summary = true,
            "--cwd" => cwd = args.next().ok_or("--cwd requires a path")?,
            "--status" => {
                status = args
                    .next()
                    .ok_or("--status requires a value (open|deferred|fixed|all)")?
            }
            // The public full JSON contract ignores --path. A summary must
            // filter locally before any record leaves the reader.
            "--path" => {
                path = Some(
                    args.next()
                        .filter(|s| !s.is_empty())
                        .ok_or("--path requires a path")?,
                );
            }
            _ if arg.starts_with("--path=") => path = Some(arg[7..].to_owned()),
            _ if arg.starts_with("--cwd=") => cwd = arg[6..].to_owned(),
            _ if arg.starts_with("--status=") => status = arg[9..].to_owned(),
            _ => return Err(format!("unknown option: {arg}")),
        }
    }
    if json == summary {
        return Err("choose one of --json or --summary".into());
    }
    if summary && (status != "open" || path.as_deref() == Some("")) {
        return Err("--summary lists open issues with an optional nonempty --path".into());
    }
    let filter =
        match status.as_str() {
            "all" => None,
            other => Some(Status::from_name(other).ok_or_else(|| {
                format!("invalid --status: {other} (use open|deferred|fixed|all)")
            })?),
        };
    // Keep the 3.x environment override for full JSON. A host asking for
    // a summary in a linked checkout must use that checkout unless it
    // explicitly passes --cwd.
    let start = if !cwd.is_empty() {
        PathBuf::from(cwd)
    } else if summary {
        PathBuf::from(".")
    } else {
        env::var_os("CLAUDE_PROJECT_DIR")
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."))
    };
    Ok(Options {
        start,
        filter,
        summary,
        path,
    })
}

fn run(opts: Options) -> io::Result<()> {
    let data = ledger::read(&opts.start, opts.summary)?;
    let (rows, warnings) = ledger::entries(&data, opts.filter);
    let mut output = io::BufWriter::new(io::stdout().lock());
    if opts.summary {
        serde_json::to_writer(
            &mut output,
            &summary::select(&rows, opts.path.as_deref(), warnings),
        )?;
    } else {
        serde_json::to_writer(&mut output, &rows)?;
    }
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
