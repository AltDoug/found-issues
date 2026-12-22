"""Find current ledger entries covered by an operator's private, file-specific checks."""
from contextlib import contextmanager
from dataclasses import dataclass
import os
from pathlib import Path
import re
import stat

from . import context, job, models
from .process import decode, digest, encode, executable, invoke, paths


MAX_PROJECTS = 8
MAX_CHECKS = 32
VERSION = "found-issues 4.0.0-alpha.3\n"
LEDGER = "docs/found-issues.md"


def read_owned(path, limit=65536):
    meta = path.lstat()
    if (not stat.S_ISREG(meta.st_mode) or meta.st_nlink != 1 or meta.st_uid != os.getuid()
            or meta.st_mode & 0o022 or meta.st_size > limit):
        raise ValueError("use a small, owned regular file without links or shared write access")
    return path.read_bytes()


def manifest(path):
    parent = path.parent
    meta = parent.stat()
    if (not path.is_absolute() or path.resolve(strict=True) != path
            or meta.st_uid != os.getuid() or meta.st_mode & 0o077
            or any(os.path.lexists(p / ".git") for p in path.parents)):
        raise ValueError("keep the manifest in a private directory outside Git, using its absolute path")
    raw = read_owned(path)
    data = decode(raw)
    projects = data["projects"]
    if set(data) != {"projects"} or not isinstance(projects, list) or not 1 <= len(projects) <= MAX_PROJECTS:
        raise ValueError("expected one to eight projects")
    for project in projects:
        checks = project["checks"]
        if (set(project) != {"root", "checks"} or not isinstance(checks, list)
                or len(checks) > MAX_CHECKS or not isinstance(project["root"], str)):
            raise ValueError("each project needs a root and up to 32 checks")
        for rule in checks:
            validate(rule)
    return projects, digest(raw)


def validate(rule):
    keys = {"source", "test", "guard", "case", "expect"}
    if (not keys <= set(rule) <= keys | {"line", "radius"}
            or not all(isinstance(rule[k], str) for k in keys)):
        raise ValueError("expected source, test, guard, case, expect and optional line and radius")
    if "radius" in rule and (type(rule["radius"]) is not int or not 0 <= rule["radius"] <= 16):
        raise ValueError("omit the source radius or choose zero to sixteen lines")
    source = rule["source"]
    if (not re.fullmatch(r"[a-zA-Z0-9_][a-zA-Z0-9_. /()@+-]{0,511}", source)
            or str(Path(source)) != source or any(p.startswith(".") for p in Path(source).parts)
            or source == LEDGER or type(rule.get("line", 1)) is not int or rule.get("line", 1) < 1):
        raise ValueError("check the source path and optional line")
    if (not all(re.fullmatch(r"[a-zA-Z_]\w*\.(?:py|bats)", rule[k]) for k in ("test", "guard"))
            or Path(rule["test"]).suffix != Path(rule["guard"]).suffix
            or len({s.casefold() for s in (source, rule["test"], rule["guard"])}) != 3):
        raise ValueError("give two separate Python or Bats files next to the manifest")
    if not all(1 <= len(rule[k]) <= 512 and rule[k].isprintable()
               and rule[k].strip() == rule[k] for k in ("case", "expect")):
        raise ValueError("use an exact test name and a single line of evidence")


@contextmanager
def checkout(path):
    # job.git and job.tracked already resolve tools relative to the checkout.
    # A round is strictly serial. Always put the caller back, including on stop.
    allowed = {"GIT_EDITOR", "GIT_PAGER", "GIT_TERMINAL_PROMPT", "GIT_CONFIG_NOSYSTEM"}
    if os.environ.get("GIT_ALLOW_PROTOCOL") == "file":
        allowed.add("GIT_ALLOW_PROTOCOL")
    if (not path.is_absolute() or path.resolve(strict=True) != path
            or any(k.startswith("GIT_") and k not in allowed for k in os.environ)):
        raise ValueError("use a canonical project root without Git overrides")
    previous = Path.cwd()
    os.chdir(path)
    try:
        if Path(job.git("rev-parse", "--show-toplevel").decode().rstrip("\n")) != path:
            raise ValueError("start from a Git checkout root")
        yield
    finally:
        os.chdir(previous)


def native(opts, *args):
    return invoke([executable(opts.native), *args], cwd=Path.cwd(),
                  env=dict(os.environ, PATH=paths()), label="preview", limit=16 * 2**20)


def listing(opts):
    if native(opts, "--version").decode() != VERSION:
        raise ValueError("use the matching native preview")
    if job.git("config", "--bool", "--get", "--default=false", "found-issues.autofix") != b"false\n":
        raise ValueError("3.x automatic fixing is enabled")
    # Only project-root ledgers. A nested ledger cannot silently select other source bytes.
    file = Path.cwd() / LEDGER
    if file.resolve() != file or not file.is_file():
        raise ValueError("expected the repository ledger at docs/found-issues.md")
    rows = decode(native(opts, "list", "--json"))
    if not isinstance(rows, list):
        raise ValueError("could not list open issues")
    return rows


def match(rows, rule):
    matches = [r for r in rows if r["path"] == rule["source"]
               and ("line" not in rule or r["line"] == rule["line"])]
    if len(matches) != 1:
        raise ValueError("no unique open issue at this location")
    row = matches[0]
    if row["status"] != "open" or row["fix_tag"] not in (None, "small"):
        raise ValueError("requires manual scope review")
    return row


def select(opts, rule, row):
    number = row["line_no"]
    report = decode(native(opts, "review", str(number)))
    if (report.get("status") != "candidate" or report.get("warning") or not report.get("ticket")
            or report.get("permissions") != [] or report.get("max_attempts") != 1
            or report.get("background_calls") != 0 or report.get("verified") is not None):
        raise ValueError("the current review is blocked or needs manual attention")
    issue = report["issue"]
    if (number > 100000 or issue != dict(line_no=number, path=rule["source"],
                                        line=row["line"], symptom=row["symptom"])):
        raise ValueError("selected issue changed")
    oid = report["revision"]
    if not re.fullmatch("[a-f0-9]{40}", oid) or job.git("rev-parse", "HEAD").strip() != oid.encode():
        raise ValueError("checkout revision changed")
    source = job.tracked(issue["path"], oid)
    source_executable = bool(Path(issue["path"]).stat().st_mode & stat.S_IXUSR)
    if not source or "\x00" in source:
        raise ValueError("use a small text source file")
    test, guard = (read_owned(opts.file.parent / rule[k]).decode() for k in ("test", "guard"))
    if not test.strip() or not guard.strip() or test.strip() == guard.strip():
        raise ValueError("provide separate, nonempty regression and guard tests")
    # Reconstruct only this record at its original line number in the disposable container.
    files = {issue["path"]: source, rule["test"]: test, rule["guard"]: guard,
             LEDGER: "\n" * (number - 1) + row["raw"] + "\n"}
    clone = str(Path(job.git("rev-parse", "--git-common-dir").decode().rstrip("\n")).resolve(strict=True))
    pins = dict(root=str(Path.cwd()), clone=clone, project=digest(encode(clone)),
                branch=job.git("symbolic-ref", "--quiet", "HEAD").decode().strip(),
                remotes=digest(job.git("remote", "-v")), revision=oid, ticket=report["ticket"],
                issue=issue, source_executable=source_executable, version=VERSION,
                # A radius limits every byte of source. Tracebacks quote other lines.
                share_output="radius" not in rule,
                tree=digest(encode(dict(files=files, source_executable=source_executable))),
                native=digest(Path(executable(opts.native)).read_bytes()),
                **{k: rule[k] for k in ("test", "guard", "case", "expect")})
    # The proof binds the exact ledger entry. The provider gets only the
    # approved test, diagnostic and local source window, never ledger prose.
    visible = dict(pins, issue={"path": issue["path"], "line": issue["line"]})
    prompt = models.prompt(visible, source, test, radius=rule.get("radius"))
    return Selection(opts, rule, pins, files, prompt)


@dataclass
class Selection:
    opts: object
    rule: dict
    pins: dict
    files: dict
    prompt: str

    @property
    def source(self):
        return self.files[self.rule["source"]]

    def within_window(self, edit):
        parts = context.excerpts(self.source, self.pins["issue"]["line"], radius=self.rule.get("radius"),
                                 hints=self.files[self.rule["test"]])
        return any(edit["old"] in text for _, text in parts)

    @property
    def key(self):
        issue = self.pins["issue"]
        return digest(encode([self.pins["clone"], issue["path"], issue["line"],
                              issue["symptom"], digest(self.source.encode())]))

    def recheck(self):
        if digest(read_owned(self.opts.file)) != self.opts.manifest_hash:
            raise ValueError("approved manifest changed")
        with checkout(Path(self.pins["root"])):
            chosen = select(self.opts, self.rule, match(listing(self.opts), self.rule))
        if (chosen.prompt != self.prompt or chosen.files != self.files or chosen.pins != self.pins):
            raise ValueError("approved review inputs changed")
        return chosen.pins
