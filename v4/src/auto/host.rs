//! One private, tool-free conversation with a signed-in host, metered per request.
use super::Stop;
use rustix::process::{kill_process_group, Pid, Signal};
use serde_json::{json, Value};
use std::env;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

const LINE: u64 = 1024 * 1024;
const REPLY: Duration = Duration::from_secs(240);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Provider {
    Codex,
    Claude,
}

/// Fresh input, cached input and output tokens.
#[derive(Clone, Copy, Default, Debug, PartialEq, serde::Serialize)]
pub struct Usage {
    pub input: u64,
    pub cached: u64,
    pub output: u64,
}

impl std::ops::AddAssign for Usage {
    fn add_assign(&mut self, other: Self) {
        self.input += other.input;
        self.cached += other.cached;
        self.output += other.output;
    }
}

impl Provider {
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "codex" => Some(Self::Codex),
            "claude" => Some(Self::Claude),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Codex => "codex",
            Self::Claude => "claude",
        }
    }

    pub fn company(self) -> &'static str {
        match self {
            Self::Codex => "OpenAI",
            Self::Claude => "Anthropic",
        }
    }

    /// The model that edits, then the stronger one that writes the tests and reviews.
    pub fn models(self) -> (&'static str, &'static str) {
        match self {
            Self::Codex => ("gpt-6.2-sol", "gpt-6.3-astra"),
            Self::Claude => ("sonnet", "opus"),
        }
    }
}

pub struct Account {
    pub provider: Provider,
    program: PathBuf,
    store: String,
}

fn outside(path: &Path, checkout: &Path) -> bool {
    path.is_absolute() && path.canonicalize().is_ok_and(|p| !p.starts_with(checkout))
}

/// Folders on PATH, without relative ones or any inside the project.
pub fn search_path(checkout: &Path) -> std::ffi::OsString {
    let all = env::var_os("PATH").unwrap_or_default();
    let safe = env::split_paths(&all).filter(|p| outside(p, checkout));
    env::join_paths(safe).unwrap_or_default()
}

pub fn program(name: &str, checkout: &Path) -> Option<PathBuf> {
    env::split_paths(&search_path(checkout))
        .map(|dir| dir.join(name))
        .find(|p| {
            p.metadata()
                .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
                && outside(p, checkout)
        })
}

/// No API keys, billing switches, project profiles or proxies reach the host.
fn clean(cmd: &mut Command, private: &Path, checkout: &Path) {
    cmd.current_dir(private)
        .env_clear()
        .env("HOME", env::var_os("HOME").unwrap_or_default())
        .env("USER", env::var_os("USER").unwrap_or_default())
        .env("PATH", search_path(checkout))
        .env("TMPDIR", private)
        .env("LANG", "en_US.UTF-8")
        .env("NO_COLOR", "1")
        .env("FOUND_ISSUES_AUTOFIX", "off")
        .env("FOUND_ISSUES_AUTOFIX_CHILD", "1")
        .env("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC", "1")
        .env("DISABLE_AUTOUPDATER", "1");
}

/// Newline-delimited JSON on standard streams. The group ends with this value.
struct Lines {
    child: Child,
    input: Option<Sender<Vec<u8>>>,
    output: Receiver<io::Result<Value>>,
}

impl Lines {
    fn start(mut cmd: Command) -> Result<Self, String> {
        let mut child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn()
            .map_err(|_| "The model host did not start.")?;
        let (mut stdin, stdout) = (child.stdin.take().unwrap(), child.stdout.take().unwrap());
        // Separate threads, because both pipes can fill up at once.
        let (input, pending) = channel::<Vec<u8>>();
        std::thread::spawn(move || {
            for data in pending {
                if stdin.write_all(&data).and_then(|()| stdin.flush()).is_err() {
                    break;
                }
            }
        });
        let (events, output) = channel();
        std::thread::spawn(move || {
            let mut stdout = BufReader::new(stdout);
            loop {
                let mut line = Vec::new();
                let read = (&mut stdout).take(LINE).read_until(b'\n', &mut line);
                let event = match read {
                    Ok(_) if line.ends_with(b"\n") => {
                        serde_json::from_slice(&line).map_err(io::Error::from)
                    }
                    Ok(_) => Err(io::ErrorKind::UnexpectedEof.into()),
                    Err(e) => Err(e),
                };
                let ended = event.is_err();
                if events.send(event).is_err() || ended {
                    break;
                }
            }
        });
        Ok(Self {
            child,
            input: Some(input),
            output,
        })
    }

    fn send(&self, message: &Value) {
        let mut data = message.to_string().into_bytes();
        data.push(b'\n');
        if let Some(input) = &self.input {
            // A closed pipe shows up as an ended reply.
            let _ = input.send(data);
        }
    }

    fn receive(&self, until: Instant, stop: &Stop) -> Result<Value, String> {
        loop {
            stop.check()?;
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err("The model took too long to answer.".into());
            }
            match self
                .output
                .recv_timeout(left.min(Duration::from_millis(500)))
            {
                Ok(Ok(event)) => return Ok(event),
                Err(RecvTimeoutError::Timeout) => (),
                _ => return Err("The model host ended early or sent an unreadable reply.".into()),
            }
        }
    }
}

impl Drop for Lines {
    fn drop(&mut self) {
        self.input = None;
        let _ = kill_process_group(Pid::from_child(&self.child), Signal::KILL);
        let _ = self.child.wait();
    }
}

struct Rpc {
    lines: Lines,
    count: u64,
}

impl Rpc {
    fn start(
        account: &Account,
        private: &Path,
        checkout: &Path,
        stop: &Stop,
    ) -> Result<Self, String> {
        let mut cmd = Command::new(&account.program);
        cmd.args(["app-server", "--stdio"]);
        if !account.store.is_empty() {
            let store = format!("cli_auth_credentials_store=\"{}\"", account.store);
            for option in [
                store.as_str(),
                "approval_policy=\"never\"",
                "project_doc_max_bytes=0",
                "notify=[]",
                "web_search=\"disabled\"",
            ] {
                cmd.args(["-c", option]);
            }
            for flag in [
                "apps",
                "memories",
                "multi_agent",
                "plugins",
                "shell_snapshot",
                "hooks",
                "shell_tool",
                "unified_exec",
                "image_generation",
                "view_image",
            ] {
                cmd.args(["--disable", flag]);
            }
        }
        clean(&mut cmd, private, checkout);
        let mut rpc = Self {
            lines: Lines::start(cmd)?,
            count: 0,
        };
        let quiet = [
            "item/agentMessage/delta",
            "item/reasoning/textDelta",
            "item/reasoning/summaryTextDelta",
        ];
        rpc.call(
            "initialize",
            json!({"clientInfo":{"name":"found_issues", "version":env!("CARGO_PKG_VERSION")},
                   "capabilities":{"experimentalApi":true, "optOutNotificationMethods":quiet}}),
            stop,
        )?;
        rpc.lines
            .send(&json!({"method":"initialized", "params":{}}));
        Ok(rpc)
    }

    fn request(&mut self, method: &str, params: Value) -> u64 {
        self.count += 1;
        self.lines
            .send(&json!({"id":self.count, "method":method, "params":params}));
        self.count
    }

    fn call(&mut self, method: &str, params: Value, stop: &Stop) -> Result<Value, String> {
        let id = self.request(method, params);
        let until = Instant::now() + Duration::from_secs(30);
        loop {
            let mut event = self.lines.receive(until, stop)?;
            if event["id"] == id && event.get("method").is_none() {
                return match event.get_mut("result") {
                    Some(result) => Ok(result.take()),
                    None => Err(format!("Codex refused {method}. Update it and try again.")),
                };
            }
        }
    }

    /// Refuse a profile that sends the built-in provider's requests somewhere else.
    fn config(&mut self, stop: &Stop) -> Result<Value, String> {
        let config =
            self.call("config/read", json!({"includeLayers":false}), stop)?["config"].take();
        let set = |v: &Value| !v.is_null() && *v != json!("") && *v != json!({});
        let base = &config["chatgpt_base_url"];
        if set(&config["openai_base_url"])
            || (set(&config["model_provider"]) && config["model_provider"] != "openai")
            || config["model_providers"].get("openai").is_some()
            || (set(base) && *base != "https://chatgpt.com/backend-api/")
        {
            return Err("The Codex profile sends requests to another service.".into());
        }
        Ok(config)
    }
}

impl Account {
    /// Use an existing subscription sign-in. Never read a credential or accept an API key.
    pub fn find(
        provider: Provider,
        private: &Path,
        checkout: &Path,
        stop: &Stop,
    ) -> Result<Self, String> {
        let name = provider.name();
        let moved = match provider {
            Provider::Codex => "CODEX_HOME",
            Provider::Claude => "CLAUDE_CONFIG_DIR",
        };
        if env::var_os(moved).is_some() {
            return Err(format!("Use the default {name} profile, without {moved}."));
        }
        let program = program(name, checkout)
            .ok_or_else(|| format!("Install {name} and sign in with your subscription."))?;
        let mut account = Self {
            provider,
            program,
            store: String::new(),
        };
        let signed_in = match provider {
            Provider::Codex => account.codex(private, checkout, stop)?,
            Provider::Claude => account.claude(private, checkout),
        };
        if signed_in {
            Ok(account)
        } else {
            Err(format!(
                "Sign in to {name} with a subscription that has usage left."
            ))
        }
    }

    fn codex(&mut self, private: &Path, checkout: &Path, stop: &Stop) -> Result<bool, String> {
        let mut rpc = Rpc::start(self, private, checkout, stop)?;
        let config = rpc.config(stop)?;
        self.store = config["cli_auth_credentials_store"]
            .as_str()
            .unwrap_or("file")
            .to_owned();
        if !matches!(self.store.as_str(), "file" | "keyring" | "auto") {
            return Err("Unsupported Codex sign-in store.".into());
        }
        let account = rpc.call("account/read", json!({"refreshToken":false}), stop)?;
        let limits = rpc.call("account/rateLimits/read", json!({}), stop)?;
        let used = |k: &str| limits["rateLimits"][k]["usedPercent"].as_f64();
        let windows: Vec<f64> = [used("primary"), used("secondary")]
            .into_iter()
            .flatten()
            .collect();
        Ok(account["account"]["type"] == "chatgpt"
            && !windows.is_empty()
            && windows.iter().all(|w| (0.0..100.0).contains(w)))
    }

    fn claude(&self, private: &Path, checkout: &Path) -> bool {
        let mut cmd = Command::new(&self.program);
        cmd.args(["auth", "status", "--json"]);
        clean(&mut cmd, private, checkout);
        cmd.stdin(Stdio::null()).stderr(Stdio::null());
        let Ok(out) = cmd.output() else { return false };
        let auth: Value = serde_json::from_slice(&out.stdout).unwrap_or_default();
        out.status.success()
            && auth["loggedIn"] == true
            && auth["apiProvider"] == "firstParty"
            && auth["authMethod"] == "claude.ai"
            && auth["apiKeySource"].as_str().unwrap_or_default().is_empty()
            && matches!(auth["subscriptionType"].as_str(), Some("max" | "pro"))
    }
}

enum Link {
    Codex {
        rpc: Rpc,
        thread: Value,
        before: Usage,
    },
    Claude {
        lines: Lines,
    },
}

/// One thread. It has no tools, project instructions or memory of other threads.
pub struct Conversation<'a> {
    link: Link,
    schema: Value,
    stop: &'a Stop,
    pub used: Usage,
    pub requests: usize,
}

const UNUSABLE: &str = "The model used a tool or did not finish its answer.";

fn count(value: &Value) -> Result<u64, String> {
    value
        .as_u64()
        .ok_or_else(|| "The host did not report the usage.".to_owned())
}

impl<'a> Conversation<'a> {
    pub fn open(
        account: &Account,
        model: &str,
        rules: &str,
        schema: Value,
        (private, checkout): (&Path, &Path),
        stop: &'a Stop,
    ) -> Result<Self, String> {
        let link = match account.provider {
            Provider::Codex => {
                let mut rpc = Rpc::start(account, private, checkout, stop)?;
                rpc.config(stop)?;
                let reply = rpc.call(
                    "thread/start",
                    json!({"isolatedDynamicTools":true, "ephemeral":true, "environments":[], "dynamicTools":[],
                           "baseInstructions":rules, "developerInstructions":"Reply with the JSON object only.",
                           "model":model, "approvalPolicy":"never", "sandbox":"read-only", "cwd":private}),
                    stop,
                )?;
                // An older server can ignore the request and load a full profile.
                if reply["isolatedDynamicTools"] != true
                    || reply["instructionSources"] != json!([])
                    || reply["model"] != model
                    || reply["modelProvider"] != "openai"
                {
                    return Err("This Codex version cannot isolate the request. Update it.".into());
                }
                Link::Codex {
                    rpc,
                    thread: reply["thread"]["id"].clone(),
                    before: Usage::default(),
                }
            }
            Provider::Claude => {
                let mut cmd = Command::new(&account.program);
                cmd.args([
                    "-p",
                    "--input-format",
                    "stream-json",
                    "--output-format",
                    "stream-json",
                ])
                .args([
                    "--verbose",
                    "--no-session-persistence",
                    "--safe-mode",
                    "--restricted",
                ])
                .args([
                    "--strict-mcp-config",
                    "--permission-mode",
                    "dontAsk",
                    "--tools",
                    "",
                ])
                .args(["--max-turns", "1", "--model", model, "--effort", "medium"])
                .args(["--system-prompt", rules]);
                clean(&mut cmd, private, checkout);
                Link::Claude {
                    lines: Lines::start(cmd)?,
                }
            }
        };
        Ok(Self {
            link,
            schema,
            stop,
            used: Usage::default(),
            requests: 0,
        })
    }

    pub fn ask(&mut self, message: &str) -> Result<String, String> {
        self.stop.now()?;
        self.requests += 1;
        let until = Instant::now() + REPLY;
        let (text, used) = match &mut self.link {
            Link::Codex {
                rpc,
                thread,
                before,
            } => {
                let (text, total) =
                    codex_turn(rpc, thread, message, &self.schema, until, self.stop)?;
                let less = |a: u64, b: u64| a.saturating_sub(b);
                let used = Usage {
                    input: less(total.input, before.input),
                    cached: less(total.cached, before.cached),
                    output: less(total.output, before.output),
                };
                *before = total;
                (text, used)
            }
            Link::Claude { lines } => claude_turn(lines, message, until, self.stop)?,
        };
        self.used += used;
        text.ok_or_else(|| UNUSABLE.to_owned())
    }
}

type Turn = Result<(Option<String>, Usage), String>;

fn codex_turn(
    rpc: &mut Rpc,
    thread: &Value,
    message: &str,
    schema: &Value,
    until: Instant,
    stop: &Stop,
) -> Turn {
    let id = rpc.request(
        "turn/start",
        json!({"threadId":thread, "input":[{"type":"text", "text":message}],
               "effort":"medium", "outputSchema":schema}),
    );
    let (mut texts, mut meter, mut clean) = (Vec::new(), None, true);
    loop {
        let event = rpc.lines.receive(until, stop)?;
        let params = &event["params"];
        match event["method"].as_str() {
            None if event["id"] == id && event.get("result").is_none() => {
                return Err("The model request was refused.".into())
            }
            None => (),
            // The server retries a dropped connection on its own.
            Some("error") if params["willRetry"] == true => (),
            // A request from the server means a tool or an approval, never an answer.
            Some(_) if event.get("id").is_some() => {
                clean = false;
                break;
            }
            Some("error") => clean = false,
            Some("thread/tokenUsage/updated") => {
                meter = Some(params["tokenUsage"]["total"].clone());
            }
            Some("item/completed") => match params["item"]["type"].as_str() {
                Some("agentMessage") => texts.push(params["item"]["text"].clone()),
                Some("reasoning" | "userMessage") => (),
                _ => clean = false,
            },
            Some("turn/completed") => {
                clean &= params["turn"]["status"] == "completed";
                break;
            }
            Some(_) => (),
        }
    }
    let meter = meter.ok_or("The host did not report the usage.")?;
    let cached = count(&meter["cachedInputTokens"])?;
    let total = Usage {
        input: count(&meter["inputTokens"])?.saturating_sub(cached),
        cached,
        output: count(&meter["outputTokens"])?,
    };
    let text = match texts.as_slice() {
        [Value::String(text)] if clean => Some(text.clone()),
        _ => None,
    };
    Ok((text, total))
}

fn claude_turn(lines: &mut Lines, message: &str, until: Instant, stop: &Stop) -> Turn {
    lines.send(&json!({"type":"user", "message":{"role":"user",
                       "content":[{"type":"text", "text":message}]}}));
    let mut started = false;
    let event = loop {
        let event = lines.receive(until, stop)?;
        if event["type"] == "system" && event["subtype"] == "init" {
            started = true;
            if event["tools"] != json!([]) || event["mcp_servers"] != json!([]) {
                // End it before a tool can start another model request.
                return Err(UNUSABLE.into());
            }
        } else if event["type"] == "result" {
            break event;
        }
    };
    let meter = &event["usage"];
    let created = meter["cache_creation_input_tokens"].as_u64().unwrap_or(0);
    let used = Usage {
        input: count(&meter["input_tokens"])? + created,
        cached: count(&meter["cache_read_input_tokens"])?,
        output: count(&meter["output_tokens"])?,
    };
    let clean = started
        && event["num_turns"] == 1
        && event["is_error"] != true
        && event["permission_denials"]
            .as_array()
            .is_none_or(Vec::is_empty);
    let text = event["result"].as_str().filter(|_| clean);
    Ok((text.map(str::to_owned), used))
}
