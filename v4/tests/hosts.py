"""Manual, local installation checks. Never send a prompt or change a real profile.

Run one host at a time, with its signed-out CLI on PATH. Optional --legacy
takes a trusted local copy of the 3.16.1 runtime for a round trip.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import select
import shutil
import subprocess
import sys
import tempfile

from examples import ISSUE, SOURCE
from test_tracking import BIN

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from package import HOSTS, stage

MARKET = "found-issues-local"
NAME = "found-issues@" + MARKET


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def catalog(host, root):
    if host == "agy":
        return root / "found-issues"
    plugin = {"name": "found-issues", "source": "./plugins/found-issues"}
    data = {"name": MARKET, "plugins": [plugin]}
    if host == "claude":
        path = root / ".claude-plugin/marketplace.json"
        data["owner"] = {"name": "Found Issues"}
        plugin["description"] = "Track a bug locally."
    else:
        path = root / ".agents/plugins/marketplace.json"
        data["interface"] = {"displayName": "Found Issues Local"}
        plugin.update(source={"source": "local", "path": "./plugins/found-issues"},
                      policy={"installation": "AVAILABLE", "authentication": "ON_INSTALL"},
                      category="Productivity")
    path.parent.mkdir(parents=True)
    path.write_text(json.dumps(data), encoding="utf-8")
    (root / "plugins").mkdir()
    return root / "plugins/found-issues"


def codex_inventory(env, cwd):
    """Use only the read-only registries. Never start a thread or modify trust."""
    child = subprocess.Popen(["codex", "app-server", "--stdio"], cwd=cwd, env=env,
                             stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                             stderr=subprocess.DEVNULL, bufsize=0)

    def rpc(method, params, number=None):
        msg = {"method": method, "params": params}
        if number is not None:
            msg["id"] = number
        child.stdin.write((json.dumps(msg) + "\n").encode())
        if number is None:
            return
        for _ in range(32):
            if not select.select([child.stdout], [], [], 8)[0]:
                raise TimeoutError(method)
            data = json.loads(child.stdout.readline())
            if data.get("id") == number:
                return data["result"]
        raise RuntimeError("Too many unrelated events")
    try:
        info = rpc("initialize", {"clientInfo": {"name": "fi_preview", "version": "0.1"}}, 1)
        assert Path(info["codexHome"]).resolve() == Path(env["CODEX_HOME"]).resolve()
        rpc("initialized", {})
        options = {"cwds": [str(cwd)]}
        skills, = rpc("skills/list", dict(options, forceReload=True), 2)["data"]
        hooks, = rpc("hooks/list", options, 3)["data"]
        assert not skills["errors"] and not hooks["errors"]
        active = [s["name"] for s in skills["skills"]
                  if "found-issues" in s["path"] and s["enabled"]]
        assert active == ["found-issues:fi"], active
        found = [h for h in hooks["hooks"] if "found-issues" in str(h.get("pluginId"))]
        events = sorted((h["eventName"], h["trustStatus"]) for h in found)
        print("Codex inventory", active, events, flush=True)
        assert [e[0] for e in events] == ["postToolUse", "sessionStart"], events
    finally:
        child.stdin.close()
        try:
            child.wait(timeout=5)
        except subprocess.TimeoutExpired:
            child.kill()
            child.wait(timeout=5)
        child.stdout.close()


class Profile:
    def __init__(self, root, host):
        self.host = host
        self.home = root / "test home"
        self.market = root / "local market"
        self.home.mkdir()
        self.market.mkdir()
        self.source = catalog(host, self.market)
        (root / "tmp").mkdir()
        self.env = dict(HOME=str(self.home), PATH=os.environ["PATH"], TMPDIR=str(root / "tmp"),
                        CODEX_HOME=str(self.home / "alternate Codex"),
                        CLAUDE_CONFIG_DIR=str(self.home / ".claude"),
                        GIT_CONFIG_NOSYSTEM="1", NO_COLOR="1", FOUND_ISSUES_AUTOFIX="off",
                        DISABLE_AUTOUPDATER="1", CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC="1")
        Path(self.env["CODEX_HOME"]).mkdir()
        self.base = root / "repository"
        self.repo = self.base / ".claude/worktrees/review copy"
        self.base.mkdir()
        self.setup()

    def run(self, *args, cwd=None, data=b"", env=None):
        result = subprocess.run(args, cwd=cwd or self.home, env=env or self.env,
                                capture_output=True, input=data, timeout=45)
        if result.returncode:
            raise RuntimeError(f"{args[0]} exited {result.returncode}, "
                               f"{result.stderr.decode(errors='replace')[-320:]}")
        return result.stdout

    def setup(self):
        def git(*args):
            return self.run("git", *args, cwd=self.base)
        git("init", "-q")
        (self.base / "reader.py").write_text(SOURCE)
        git("add", "reader.py")
        git("-c", "user.name=Fixture", "-c", "user.email=test@example.org", "commit", "-qm", "seed")
        git("config", "found-issues.autofix", "true")
        git("worktree", "add", "--detach", "-q", self.repo, "HEAD")
        assert (self.repo / ".git").is_file() and not git("remote")
        queue = self.home / ".claude/found-issues/autofix/queue/test-marker"
        queue.parent.mkdir(parents=True)
        queue.write_text("pending work")
        self.ledger = self.repo / "docs/found-issues.md"
        self.ledger.parent.mkdir()
        self.ledger.write_text("# Existing history\n\n")
        self.keep = {p: sha(p) for p in (self.base / ".git/config", self.ledger, queue,
                                         self.repo / "reader.py")}

    def plugin(self, *args):
        return self.run(self.host, "plugin", *args)

    def records(self):
        if self.host == "codex":
            data = json.loads(self.plugin("list", "--marketplace", MARKET, "--json"))["installed"]
        else:
            data = json.loads(self.plugin("list", "--json"))
        return [r for r in data if r.get("id", r.get("name")) in (NAME, "found-issues")]

    def install(self, version, first):
        if first and self.host != "agy":
            self.plugin("marketplace", "add", self.market)
        if self.host == "claude":
            self.plugin("install" if first else "update", NAME)
        elif self.host == "codex":
            self.plugin("add", NAME)
        else:
            self.plugin("install", self.source)
        record, = self.records()
        assert record["enabled"] and record["version"] == version, record.get("version")
        if self.host == "codex":
            dest = Path(self.env["CODEX_HOME"]) / "plugins/cache" / MARKET / "found-issues" / version
        else:
            dest = Path(record["installPath" if self.host == "claude" else "path"])
        assert dest.resolve().is_relative_to(self.home)
        return dest

    def check(self, dest):
        expected = {p.relative_to(self.source): sha(p)
                    for p in self.source.rglob("*") if p.is_file()}
        assert len(expected) == 7
        for path, digest in expected.items():
            assert sha(dest / path) == digest, path
        assert len(list(dest.rglob("SKILL.md"))) == 1
        if self.host == "codex":
            codex_inventory(self.env, self.repo)
        elif self.host == "agy":
            check = json.loads(self.plugin("validate", dest, "--strict", "--json"))
            assert not check["findings"] and check["components"]["skills"] == 1
            assert check["components"]["hooks"] == 1
        else:
            self.plugin("validate", dest, "--strict", "--profile", "directory")
        exe = dest / "bin/found-issues"

        def cli(*args, **options):
            return self.run(exe, *args, cwd=self.repo, **options)
        assert b"paused" in cli()
        assert b"Recorded" in cli("log", ISSUE)
        self.keep[self.ledger] = sha(self.ledger)
        assert b"Already recorded" in cli("log", ISSUE)
        summary = json.loads(cli("list", "--summary", "--path", "reader.py",
                                 env=dict(self.env, PATH="/nonexistent")))
        assert summary["open"] == 1 and summary["items"][0]["line"] == 4
        preflight = json.loads(cli("review", "3"))
        assert preflight["status"] == "candidate" and preflight["permissions"] == []
        assert preflight["background_calls"] == 0 and preflight["verified"] is None
        msg = (dict(hookEventName="SessionStart", conversationId="probe") if self.host == "agy"
               else dict(hook_event_name="SessionStart", session_id="probe"))
        event = json.dumps(dict(msg, cwd=str(self.repo))).encode()
        first = json.loads(cli("hook", data=event))
        assert "Found Issues" in str(first) and "reader.py" not in str(first)
        assert not cli("hook", data=event)

    def codex_transition(self, legacy):
        # Use the actual old installer only inside this disposable profile.
        # Detect stale entries before replacing the cache it points at.
        codex = Path(self.env["CODEX_HOME"])
        assert codex.is_relative_to(self.home)
        hooks = codex / "hooks.json"
        unrelated = {"type": "command", "command": "echo other-plugin"}
        hooks.write_text(json.dumps({"hooks": {"Stop": [{"hooks": [unrelated]}]}}))
        env = dict(self.env, FOUND_ISSUES_AUTO_MIGRATE="off", FOUND_ISSUES_SEGMENT_AUTOSYNC="off")

        def old(command):
            self.run(legacy / "bin/found-issues", command, "--codex-home", codex,
                     cwd=self.repo, env=env)
        old("install-codex-hooks")
        before = sha(hooks)
        assert b"3.x user hooks" in self.run(BIN, "doctor", "--codex", cwd=self.repo)
        assert sha(hooks) == before
        old("uninstall-codex-hooks")
        assert json.loads(hooks.read_text())["hooks"]["Stop"] == [{"hooks": [unrelated]}]
        assert b"3.x user hooks" not in self.run(BIN, "doctor", "--codex", cwd=self.repo)
        self.keep[hooks] = sha(hooks)
        print("Detected old Codex hooks, isolated legacy cleanup preserved the other hook", flush=True)

    def cycle(self, legacy):
        versions = [None] if not legacy else [legacy, None, legacy]
        for i, old in enumerate(versions):
            if i:
                self.source.rename(self.market / f"prior-{i}")
            if old:
                shutil.copytree(old, self.source)
                version = "3.16.1"
            else:
                stage(self.host, BIN, sha(BIN), self.source)
                version = self.run(BIN, "--version").decode().strip().split()[-1]
            dest = self.install(version, i == 0)
            self.unchanged()
            if old:
                assert len(list(dest.rglob("SKILL.md"))) > 1 or (dest / "commands").is_dir()
                if i == 0 and self.host == "codex":
                    self.codex_transition(dest)
            else:
                self.check(dest)
            self.unchanged()
            print(self.host, version, "verified in a linked worktree", flush=True)
        self.plugin("remove" if self.host == "codex" else "uninstall",
                    "found-issues" if self.host == "agy" else NAME)
        assert self.records() == []
        self.unchanged()
        print(self.host, "unregistered, retained cache", dest.exists(), flush=True)

    def unchanged(self):
        assert self.keep == {p: sha(p) for p in self.keep}


def main():
    args = argparse.ArgumentParser(description=__doc__)
    args.add_argument("host", choices=HOSTS)
    args.add_argument("--legacy", type=Path, help="trusted 3.16.1 runtime only")
    opts = args.parse_args()
    if not __debug__:
        args.error("Assertions must be enabled.")
    if not shutil.which(opts.host):
        args.error("Install the requested host first.")
    if opts.legacy:
        manifest = opts.legacy / ".claude-plugin/plugin.json"
        if json.loads(manifest.read_text())["version"] != "3.16.1" or (opts.legacy / ".git").exists():
            args.error("Use a clean extracted 3.16.1 runtime without .git.")
    with tempfile.TemporaryDirectory(prefix="found issues test ") as tmp:
        Profile(Path(tmp).resolve(), opts.host).cycle(opts.legacy)


if __name__ == "__main__":
    main()
