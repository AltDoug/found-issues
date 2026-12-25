"""One private Git project and home for each test. Runs the built program."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]
BIN = Path(os.environ.get("FI_PREVIEW", ROOT / "target/release/found-issues")).resolve()
SOURCE = "\n".join(f"line {n}" for n in range(1, 41)) + "\n"


def links():
    """Windows lets only some users make them."""
    with tempfile.TemporaryDirectory() as folder:
        try:
            os.symlink(folder, os.path.join(folder, "link"))
            return True
        except OSError:
            return False


LINKS = links()


class Sandbox(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory(prefix="found issues ")
        self.addCleanup(folder.cleanup)
        self.base = Path(folder.name).resolve()
        self.root = self.base / "project"
        self.env = {
            "PATH": os.pathsep.join(folder for folder in os.environ["PATH"].split(os.pathsep)
                                    if not os.path.exists(os.path.join(folder, BIN.name))),
            "HOME": str(self.base / "home"), "USERPROFILE": str(self.base / "home"),
            "APPDATA": str(self.base / "home"), "SYSTEMROOT": os.environ.get("SYSTEMROOT", ""),
            "GIT_CONFIG_NOSYSTEM": "1", "LC_ALL": "C.UTF-8",
            "GIT_AUTHOR_NAME": "Test", "GIT_AUTHOR_EMAIL": "test@example.org",
            "GIT_COMMITTER_NAME": "Test", "GIT_COMMITTER_EMAIL": "test@example.org",
        }
        (self.base / "home").mkdir()
        (self.root / "src").mkdir(parents=True)
        for name in ("a.py", "b.py", "c.py"):
            (self.root / "src" / name).write_text(SOURCE)
        self.list = self.root / "docs/found-issues.md"
        self.git("init", "-q", "-b", "main")
        self.commit("start")

    def run_in(self, cwd, *args, input=None):
        """Python would change the line ends on Windows, so read and write bytes."""
        done = subprocess.run([str(a) for a in args], cwd=cwd or self.root, env=self.env, timeout=20,
                              capture_output=True, input=None if input is None else input.encode())
        done.stdout, done.stderr = done.stdout.decode(), done.stderr.decode()
        return done

    def git(self, *args, cwd=None, ok=True):
        done = self.run_in(cwd, "git", *args)
        if ok:
            self.assertEqual(0, done.returncode, done.stderr + done.stdout)
        return done.stdout

    def commit(self, message, cwd=None):
        self.git("add", "-A", cwd=cwd)
        return self.git("commit", "--allow-empty", "-m", message, cwd=cwd)

    def fi(self, *args, cwd=None):
        done = self.run_in(cwd, BIN, *args)
        self.assertEqual(0, done.returncode, done.stderr)
        self.assertEqual("", done.stderr)
        # The answers name the program in full. The tests only look at the end of that name.
        return done.stdout.rstrip("\n").replace("found-issues.exe", "found-issues")

    def refused(self, *args, cwd=None):
        done = self.run_in(cwd, BIN, *args)
        self.assertNotEqual(0, done.returncode, done.stdout)
        self.assertEqual("", done.stdout)
        return done.stderr

    def log(self, text, *more, cwd=None):
        """Record and return the ID."""
        said = self.fi("log", *more, text, cwd=cwd).split("\n")[0]
        self.assertTrue(said.startswith("Recorded "), said)
        return said.split()[1].rstrip(":")

    def rows(self, status="all", cwd=None):
        return json.loads(self.fi("list", "--json", "--status", status, cwd=cwd))

    def hook(self, event, host=None, cwd=None, **more):
        """The text a session would get, or nothing."""
        where = str(cwd or self.root)
        data = json.dumps({"hook_event_name": event, "session_id": "s", "cwd": where, **more})
        args = [BIN, "hook"] + ([host] if host else [])
        done = self.run_in(where, *args, input=data)
        self.assertEqual((0, ""), (done.returncode, done.stderr))
        if not done.stdout:
            return None
        return json.loads(done.stdout)["hookSpecificOutput"]["additionalContext"]

    def antigravity(self, event, me="main", cwd=None, **more):
        """Its events have other names. A subagent is a conversation below the main one."""
        data = {"hookEventName": event, "conversationId": me, "rootConversationId": "main",
                "cwd": str(cwd or self.root), "lastUserInput": "", **more}
        done = self.run_in(self.base, BIN, "hook", "agy", input=json.dumps(data))
        self.assertEqual((0, ""), (done.returncode, done.stderr))
        return json.loads(done.stdout) if done.stdout else None

    def committed(self, command="git commit -m x", said="", cwd=None):
        return self.hook("PostToolUse", cwd=cwd, tool_name="Bash", tool_input={"command": command},
                         tool_response={"stdout": said})


def program(folder, name):
    """A PATH with only this program on it."""
    if os.name == "nt":
        return str(Path(shutil.which(name)).parent)
    folder.mkdir(exist_ok=True)
    (folder / name).symlink_to(shutil.which(name))
    return str(folder)
