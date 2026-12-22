"""Manual, local installation checks. Never send a prompt or change a real profile.

Run a single host or use 'all' for a fresh install and an upgrade on
each host. --legacy takes a trusted local copy of the 3.16.1 runtime.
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

from examples import ISSUE, REGRESSION, SOURCE
from test_recall import event as file_event
from test_tracking import BIN

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from distribute import bundle, target
from package import HOSTS, MARKET, VERSION, catalog, stage

NAME = "found-issues@" + MARKET
OLD_ISSUE = "old reader.py:4 — observed two rows where three were expected"
ROLLBACK_ISSUE = "reader.py:1 — recorded after restoring the earlier version"


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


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


def unpack(root, host, artifact):
    """Only unpack bytes reproduced from this checkout's trusted CLI."""
    approved = sha(BIN)
    with tempfile.TemporaryDirectory(dir=root) as tmp:
        expected = bundle(host, BIN, approved, target(BIN, approved), Path(tmp), Path(tmp))
        data = artifact.read_bytes()
        if expected.read_bytes() != data:
            raise ValueError("Archive differs from the trusted local build")
        name = expected.name[:-len(".tar.gz")]
    subprocess.run(["tar", "-xzf", "-", "-C", root], input=data, check=True, timeout=10,
                   env={"PATH": os.environ["PATH"], "HOME": str(root)})
    return root / name


class Profile:
    def __init__(self, root, host, artifact=None, *, upgrading=False):
        self.host = host
        self.upgrading = upgrading
        self.home = root / "test home"
        self.market = root / "local market"
        self.home.mkdir(mode=0o700)
        self.bundled = None
        if artifact is None:
            self.market.mkdir()
            self.source = catalog(host, self.market)
        else:
            unpack(root, host, artifact).rename(self.market)
            self.source = self.market / ("found-issues" if host == "agy" else "plugins/found-issues")
            self.bundled = root / "extracted plugin"
            self.source.rename(self.bundled)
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
        (self.base / "test_rows.py").write_text(REGRESSION)
        (self.base / "test_guard.py").write_text(r'''import unittest
from reader import rows

class Guard(unittest.TestCase):
    def test_only_lf_separates_rows(self):
        self.assertEqual(rows("A\u2028B"), ["A\u2028B"])
''')
        files = ["reader.py", "test_rows.py", "test_guard.py"]
        if self.upgrading:
            (self.base / "old reader.py").write_text(SOURCE)
            files.append("old reader.py")
            git("config", "found-issues.autofix", "true")
        git("add", *files)
        git("-c", "user.name=Fixture", "-c", "user.email=test@example.org", "commit", "-qm", "seed")
        git("worktree", "add", "--detach", "-q", self.repo, "HEAD")
        assert (self.repo / ".git").is_file() and not git("remote")
        self.ledger = self.repo / "docs/found-issues.md"
        keep = [self.base / ".git/config", *(self.repo / name for name in files)]
        if self.upgrading:
            queue = self.home / ".claude/found-issues/autofix/queue/test-marker"
            queue.parent.mkdir(parents=True)
            queue.write_text("pending work")
            keep.append(queue)
        self.keep = {p: sha(p) for p in keep}
        self.checkout = self.checkout_state()

    def checkout_state(self):
        return tuple(self.run("git", *args, cwd=self.repo) for args in (
            ("rev-parse", "HEAD"), ("ls-files", "--stage", "-z"),
            ("status", "--porcelain", "-uall", "-z", "--", ".", ":(exclude)docs/found-issues.md")))

    def plugin(self, *args):
        return self.run(self.host, "plugin", *args)

    def records(self):
        if self.host == "codex":
            data = json.loads(self.plugin("list", "--marketplace", MARKET, "--json"))["installed"]
        else:
            data = json.loads(self.plugin("list", "--json"))
        return [r for r in data if r.get("id", r.get("name")) in (NAME, "found-issues")]

    def local_catalogs(self):
        data = json.loads(self.plugin("marketplace", "list", "--json"))
        if self.host == "codex":
            data = data["marketplaces"]
        return [Path(r["root" if self.host == "codex" else "path"]).resolve()
                for r in data if r["name"] == MARKET]

    def install(self, version, first):
        if first and self.host != "agy":
            assert self.local_catalogs() == []
            self.plugin("marketplace", "add", self.market)
            assert self.local_catalogs() == [self.market]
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
        if self.upgrading:
            assert b"paused" in cli()
            old = json.loads(cli("list", "--summary", "--path", "old reader.py"))
            assert old["open"] == 1 and old["items"][0]["blocked"]
            assert b"Already recorded" in cli("log", OLD_ISSUE)
            self.unchanged()
        else:
            assert b"No open issues" in cli() and not self.ledger.exists()
        assert b"Tracking only. No automatic fixes or merges." in cli()
        assert b"No PR or merge permission." in cli("upgrade")
        self.unchanged()
        ticket = self.record(cli)
        self.recover(exe)
        self.recall(cli)
        self.prove_fix(cli, ticket)

    def record(self, cli):
        before = self.ledger.read_bytes() if self.ledger.exists() else b""
        assert b"Recorded. No fix scheduled." in cli("log", ISSUE)
        assert self.ledger.read_bytes().startswith(before)
        self.keep[self.ledger] = sha(self.ledger)
        assert b"Already recorded" in cli("log", ISSUE)
        summary = json.loads(cli("list", "--summary", "--path", "reader.py",
                                 env=dict(self.env, PATH="/nonexistent")))
        assert summary["open"] == 1 and summary["items"][0]["line"] == 4
        preflight = json.loads(cli("review", str(summary["items"][0]["line_no"])))
        assert preflight["status"] == "candidate" and preflight["permissions"] == []
        assert preflight["background_calls"] == 0 and preflight["verified"] is None
        assert json.loads(cli("review", "next")) == preflight
        return preflight["ticket"]

    def recover(self, exe, *, rolled_back=False):
        rows = json.loads(self.run(exe, "list", "--json", "--status", "all", cwd=self.repo,
                                   env=dict(self.env, PATH="/nonexistent")))
        expected = [OLD_ISSUE, ISSUE] if self.upgrading else [ISSUE]
        if rolled_back:
            expected.append(ROLLBACK_ISSUE)
        assert [f"{r['path']}:{r['line']} — {r['symptom']}" for r in rows] == expected
        assert all(r["status"] == "open" for r in rows)

    def recall(self, cli):
        msg = (dict(hookEventName="SessionStart", conversationId="probe") if self.host == "agy"
               else dict(hook_event_name="SessionStart", session_id="probe"))
        event = json.dumps(dict(msg, cwd=str(self.repo))).encode()
        first = json.loads(cli("hook", data=event))
        assert "Found Issues" in str(first) and "reader.py" not in str(first)
        assert not cli("hook", data=event)
        # Replay host events in new processes. Never grant hook trust to run a test.
        for session in ("probe", "another"):
            info = file_event(self.host, self.repo, "reader.py")
            info["conversationId" if self.host == "agy" else "session_id"] = session
            for repeated in (False, True):
                notice = cli("hook", data=json.dumps(info).encode())
                if self.host == "agy":
                    assert not notice
                    pre = dict(hookEventName="PreInvocation", conversationId=session, cwd=str(self.repo))
                    notice = cli("hook", data=json.dumps(pre).encode())
                if repeated:
                    assert not notice
                else:
                    message = str(json.loads(notice))
                    assert "· 1 open " in message and "receives two" not in message

    def prove_fix(self, cli, ticket):
        start = ["fix", ticket, "--case", "test_rows.Rows.test_keep_unterminated_row",
                 "--expect", "Lists differ", "--guard", "test_guard.py"]
        suite = ["--", "python3", "-B", "-m", "unittest", "-v", "test_rows"]
        probe = json.loads(cli(*start, *suite))
        assert probe["status"] == "reproduced" and probe["attempts"] == 0, probe
        edit = self.home / "proposed edit.json"
        change = {"old": "return parts[:-1]", "new": "return parts[:-1] if not parts[-1] else parts"}
        edit.write_text(json.dumps(dict(change, new="return text.splitlines()")))
        rejected = json.loads(cli(*start, "--edit", edit, *suite))
        assert rejected["status"] == "blocked" and "patch" not in rejected
        assert rejected["after"]["failed"] == 0 and "guard" in rejected["reason"]
        edit.write_text(json.dumps(change))
        result = json.loads(cli(*start, "--edit", edit, *suite))
        assert result["status"] == "checks_passed" and result["attempts"] == 1, result
        assert (result["before"]["failed"], result["after"]["failed"]) == (1, 0)
        assert result["before"]["total"] == result["after"]["total"] == 4
        assert result["guard"] == {"total": 1, "failed": 0}
        print(self.host, "guard rejected splitlines and accepted the exact change", flush=True)
        assert result["permissions"] == [] and result["background_calls"] == 0
        patch = result["patch"].encode()
        self.run("git", "apply", "--check", "-", cwd=self.repo, data=patch)
        copy = self.home / "independent proof"
        copy.mkdir()
        (copy / "reader.py").write_text(SOURCE)
        (copy / "test_rows.py").write_text(REGRESSION)
        self.run("git", "apply", "-", cwd=copy, data=patch)
        assert sorted(p.name for p in copy.iterdir()) == ["reader.py", "test_rows.py"]
        assert (copy / "reader.py").read_text() == SOURCE.replace(change["old"], change["new"])
        assert (copy / "test_rows.py").read_text() == REGRESSION
        self.run(*suite[1:], cwd=copy)
        oracle = Path(__file__).resolve().with_name("holdout.py")
        assert self.run("python3", "-IB", oracle, cwd=copy) == b"additional inputs passed 21845\n"
        print(self.host, "proof 1/4 failed -> 4/4 passed, patch applies", flush=True)
        print(self.host, "independent replay passed 21845 inputs", flush=True)
        self.prove_new_test(cli, ticket, change, copy, patch)

    def prove_new_test(self, cli, ticket, change, copy, patch):
        extra = self.home / "additional case.py"
        extra.write_text(r'''import unittest
from reader import rows

class Missing(unittest.TestCase):
    def test_return(self):
        if rows("A\rB") != ["A\rB"]:
            self.fail("carriage return was lost")
''')
        work = Path(self.env["TMPDIR"]) / "private review"
        work.mkdir(mode=0o700)
        output = work / "exact.patch"
        start = ["fix", ticket, "--regression", extra, "--scratch", work,
                 "--case", "test_fi_regression.Missing.test_return",
                 "--expect", "carriage return was lost"]
        suite = ["--", "python3", "-B", "-m", "unittest", "-v",
                 "test_rows.Rows.test_terminated_rows", "test_rows.Rows.test_empty_record"]
        probe = json.loads(cli(*start, *suite))
        assert probe["status"] == "reproduced" and probe["attempts"] == 0, probe
        assert (probe["before"]["failed"], probe["before"]["total"]) == (1, 3)
        edit = self.home / "approved edit.json"
        edit.write_text(json.dumps(dict(change, proof=probe["proof"])))
        result = json.loads(cli(*start, "--edit", edit, "--patch", output, *suite))
        assert result["status"] == "checks_passed" and result["attempts"] == 1, result
        assert (result["after"]["failed"], result["after"]["total"]) == (0, 3)
        assert result["proof"] == probe["proof"] and output.read_bytes() == patch
        assert result["patch_file"] == str(output) and "patch" not in result
        assert list(work.iterdir()) == [output]
        assert not (self.repo / "test_fi_regression.py").exists()
        shutil.copyfile(extra, copy / "test_fi_regression.py")
        self.run(*suite[1:], "test_fi_regression", cwd=copy)
        print(self.host, "missing regression verified, independent copy passed", flush=True)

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
                if self.bundled is None:
                    stage(self.host, BIN, sha(BIN), self.source)
                else:
                    self.bundled.rename(self.source)
                version = self.run(BIN, "--version").decode().strip().split()[-1]
            dest = self.install(version, i == 0)
            self.unchanged()
            if old:
                assert len(list(dest.rglob("SKILL.md"))) > 1 or (dest / "commands").is_dir()
                exe = dest / "bin/found-issues"
                if i == 0:
                    if self.host == "codex":
                        self.codex_transition(dest)
                    self.run(exe, "log", "--manual", "check the original rows", OLD_ISSUE, cwd=self.repo)
                    assert OLD_ISSUE in self.ledger.read_text()
                    self.keep[self.ledger] = sha(self.ledger)
                else:
                    # 3.x truncates paths with spaces in JSON. Its raw Markdown must survive.
                    old_row, new_row = json.loads(self.run(exe, "list", "--json", cwd=self.repo))
                    assert OLD_ISSUE in old_row["raw"] and ISSUE in new_row["raw"]
                    assert new_row["path"] == "reader.py" and new_row["line"] == 4
                    self.unchanged()
                    before = self.ledger.read_bytes()
                    self.run(exe, "log", ROLLBACK_ISSUE, cwd=self.repo)
                    assert self.ledger.read_bytes().startswith(before)
                    self.keep[self.ledger] = sha(self.ledger)
                    self.recover(BIN, rolled_back=True)
            else:
                self.check(dest)
            self.unchanged()
            print(self.host, version, "verified in a linked worktree", flush=True)
        self.plugin("remove" if self.host == "codex" else "uninstall",
                    "found-issues" if self.host == "agy" else NAME)
        assert self.records() == []
        if self.host != "agy":
            assert self.local_catalogs() == [self.market]
            self.plugin("marketplace", "remove", MARKET)
            assert self.local_catalogs() == [] and self.source.is_dir()
            print(self.host, "test catalog removed", flush=True)
        self.unchanged()
        self.recover(BIN, rolled_back=self.upgrading)
        self.unchanged()
        print(self.host, "unregistered, retained cache", dest.exists(), flush=True)

    def unchanged(self):
        assert not self.ledger.is_symlink() and self.ledger.exists() == (self.ledger in self.keep)
        assert self.keep == {p: sha(p) for p in self.keep}
        assert self.checkout_state() == self.checkout


def main():
    args = argparse.ArgumentParser(description=__doc__)
    args.add_argument("host", choices=[*HOSTS, "all"])
    args.add_argument("--archive", type=Path, help="local archive file, or directory for 'all'")
    args.add_argument("--legacy", type=Path, help="trusted 3.16.1 runtime only")
    opts = args.parse_args()
    if not __debug__:
        args.error("Assertions must be enabled.")
    all_hosts = opts.host == "all"
    if all_hosts and not (opts.archive and opts.archive.is_dir() and opts.legacy):
        args.error("'all' requires --archive DIRECTORY and --legacy DIRECTORY.")
    hosts = list(HOSTS) if all_hosts else [opts.host]
    for host in hosts:
        if not shutil.which(host):
            args.error(f"Install {host} first.")
    if opts.legacy:
        manifest = opts.legacy / ".claude-plugin/plugin.json"
        if json.loads(manifest.read_text())["version"] != "3.16.1" or (opts.legacy / ".git").exists():
            args.error("Use a clean extracted 3.16.1 runtime without .git.")
    if all_hosts:
        platform = target(BIN, sha(BIN))
    for host in hosts:
        archive = opts.archive
        if all_hosts:
            archive = archive / f"found-issues-{VERSION}-{host}-{platform}.tar.gz"
        for legacy in ([None, opts.legacy] if all_hosts else [opts.legacy]):
            print(host, "upgrade and rollback" if legacy else "fresh install", flush=True)
            with tempfile.TemporaryDirectory(prefix="found issues test ") as tmp:
                Profile(Path(tmp).resolve(), host, archive, upgrading=bool(legacy)).cycle(legacy)
    if all_hosts:
        print(f"{2 * len(hosts)} local installation checks passed on {platform}.")


if __name__ == "__main__":
    main()
