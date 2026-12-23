"""Plan or approve one single-use, local repair. Running the plan requires an explicit digest."""
import argparse
import base64
import json
import os
from pathlib import Path
import re
import stat
import subprocess
import tempfile
import time

from . import models, sandbox
from .process import HARMLESS_GIT, NotLaunched, check_stop, decode, digest, encode, executable, invoke, paths

APPROVAL_LIFETIME = 15 * 60


def parse(argv):
    p = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    p.add_argument("issue", help="ledger line or next")
    p.add_argument("--native", default="fi4", help="trusted native preview CLI")
    p.add_argument("--linux", required=True, type=Path, help="trusted Linux x86-64 build")
    p.add_argument("--image", required=True, help="locally present, digest-pinned test image")
    p.add_argument("--provider", required=True, choices=("claude", "codex"),
                   help="For Gemini use the interactive /found-issues command in Antigravity")
    p.add_argument("--model", required=True)
    p.add_argument("--test", required=True, help="one tracked unittest .py or Bats .bats file")
    p.add_argument("--guard", help="separate test file withheld from the model, same runner")
    p.add_argument("--case", required=True)
    p.add_argument("--expect", required=True)
    p.add_argument("--approve-one-call", help="approval from a fresh plan, valid once")
    args = p.parse_args(argv)
    if (not re.fullmatch(r"next|[1-9][0-9]*", args.issue)
            or not re.fullmatch(r"[a-zA-Z0-9][a-zA-Z0-9./_-]{0,95}", args.model)
            or (args.guard and (args.guard == args.test or Path(args.guard).suffix != Path(args.test).suffix))):
        raise ValueError("check the issue, model and distinct test filenames")
    for name in [args.test] + ([args.guard] if args.guard is not None else []):
        if (not re.fullmatch(r"[\w][\w ./-]*[.](py|bats)", name)
                or ".." in Path(name).parts or str(Path(name)) != name):
            raise ValueError("use a relative tracked test filename")
    if not all(v.isprintable() and 1 <= len(v) <= 512 for v in (args.case, args.expect)):
        raise ValueError("use short single-line test names and evidence")
    return args


def git(*args, data=b""):
    result = subprocess.run([executable("git"), "--no-optional-locks", "--no-replace-objects",
                             "-c", "core.fsmonitor=false", *args],
                            env=dict(os.environ, PATH=paths(), GIT_NO_LAZY_FETCH="1", GIT_TERMINAL_PROMPT="0"),
                            capture_output=True, timeout=15, input=data)
    if result.returncode:
        raise ValueError("cannot verify the Git checkout")
    return result.stdout


def tracked(path, revision):
    """Keep the proposal and tests bound to the same bytes in Git and on disk."""
    p = Path(path)
    if (p.is_absolute() or p.resolve() != Path.cwd() / path or not p.is_file()
            or p.stat().st_size > 2**20):
        raise ValueError("use a small tracked file without links")
    data = p.read_bytes()
    if git("show", f"{revision}:{path}") != data:
        raise ValueError("commit the source, test and ledger before preparing a batch")
    return data.decode("utf-8")


def identity(opts):
    if (any(k.startswith("GIT_") and k not in HARMLESS_GIT
            for k in os.environ)
            or Path(git("rev-parse", "--show-toplevel").decode().rstrip("\n")) != Path.cwd()):
        raise ValueError("start in the actual checkout root without Git path overrides")
    if git("status", "--porcelain=v1", "--untracked-files=normal", "--ignore-submodules=none"):
        raise ValueError("start with a clean project, including the ledger and tests")
    if git("config", "--bool", "--get", "--default=false", "found-issues.autofix") != b"false\n":
        raise ValueError("3.x automatic fixes are still enabled or unclear here")
    native = executable(opts.native)
    env = dict(os.environ, PATH=paths())
    version = invoke([native, "--version"], cwd=Path.cwd(), env=env, label="version").decode()
    if version != "found-issues 4.0.0-alpha.3\n":
        raise ValueError("use the matching native preview")
    row = decode(invoke([native, "review", opts.issue], cwd=Path.cwd(), env=env, label="review"))
    if row.get("status") != "candidate" or row.get("warning") or not row.get("ticket"):
        raise ValueError("no eligible ticket, check review and upgrade")
    oid = row["revision"]
    if not re.fullmatch("[a-f0-9]{40}", oid) or git("rev-parse", "HEAD").strip() != oid.encode():
        raise ValueError("need an unchanged SHA-1 checkout for the pilot")
    branch = git("symbolic-ref", "--quiet", "HEAD").decode().strip()
    common = Path(git("rev-parse", "--git-common-dir").decode().strip()).resolve(strict=True)
    remotes = git("remote", "-v")
    issue = row["issue"]
    source = tracked(issue["path"], oid)
    test = tracked(opts.test, oid)
    if opts.guard:
        tracked(opts.guard, oid)
        if Path(opts.guard).samefile(opts.test) or Path(opts.guard).samefile(issue["path"]):
            raise ValueError("the guard must be separate from the visible test and source")
    tracked("docs/found-issues.md", oid)
    linux = opts.linux.resolve(strict=True)
    if linux.is_relative_to(Path.cwd()) or not linux.is_file() or linux.stat().st_size > 20 * 2**20:
        raise ValueError("use a trusted Linux CLI outside the checkout")
    pins = dict(native=digest(Path(native).read_bytes()), version=version, linux=digest(linux.read_bytes()),
                ticket=row["ticket"], revision=oid, branch=branch, root=str(Path.cwd()),
                clone=str(common), remotes=digest(remotes), issue=issue, test=opts.test,
                case=opts.case, expect=opts.expect, image=opts.image, model=opts.model, guard=opts.guard,
                provider=opts.provider, tree=git("rev-parse", f"{oid}^{{tree}}").decode().strip())
    return pins, source, test


def folder(*, projects=None):
    root = Path.home().resolve(strict=True)
    if projects is None:
        projects = [Path.cwd()]
    for name in (".local", "state", "found-issues", "pilot"):
        root = root / name
        if any(root.is_relative_to(p) for p in projects):
            raise ValueError("the private state must be outside the repository")
        root.mkdir(mode=0o700, exist_ok=True)
        meta = root.lstat()
        mask = 0o077 if name == "pilot" else 0o022
        if not stat.S_ISDIR(meta.st_mode) or meta.st_uid != os.getuid() or meta.st_mode & mask:
            raise ValueError("the pilot needs a private, owned state directory")
    return root


def plan(opts):
    now = int(time.time())
    expires = now + APPROVAL_LIFETIME
    if opts.approve_one_call is not None:
        token = re.fullmatch(r"([0-9]{10})-[a-f0-9]{64}", opts.approve_one_call)
        if not token or not now < int(token[1]) <= expires:
            raise ValueError("invalid or expired approval, check the plan again")
        expires = int(token[1])
    pins, source, test = identity(opts)
    root = folder()
    check_stop(root / "STOP")
    issue = pins["issue"]
    # Share a reservation between linked worktrees, even after unrelated commits.
    key = digest(encode([pins["clone"], issue["path"], issue["line"],
                         issue["symptom"], digest(source.encode())]))
    path = root / key
    if os.path.lexists(path):
        raise ValueError(f"already reserved or attempted, inspect {path}")
    prompt = models.prompt(pins, source, test)
    code = {p.name: digest(p.read_bytes()) for p in Path(__file__).parent.glob("*.py")}
    consent = dict(pins, pilot=digest(encode(code)), prompt=prompt, host=models.identify(opts, root),
                   runtime=sandbox.identify(opts.image, root), max_calls=1, follow_ups=0,
                   instructions=models.INSTRUCTIONS,
                   effort="medium", expires=expires,
                   budget="One host invocation. The active subscription may charge for overages. No dollar cap.",
                   publish=False, merge=False, timeout_seconds=180, scratch=str(path),
                   stop_file=str(root / "STOP"), receipt=str(path / "result.json"))
    return dict(consent, approval=f"{expires}-{digest(encode(consent))}", status="plan"), source


def save(folder, result, name="result.json"):
    with tempfile.NamedTemporaryFile(dir=folder, delete=False) as f:
        f.write(encode(result) + b"\n")
        f.flush()
        os.fsync(f.fileno())
    os.replace(f.name, folder / name)


def exact_edit(data, edit):
    old, new = edit["old"], edit["new"]
    first = data.find(old)
    return bool(old.strip()) and old != new and first >= 0 and data.find(old, first + 1) < 0


def patch(data, edit, name, scratch, *, source_executable=False):
    old, new = edit["old"], edit["new"]
    if not exact_edit(data, edit):
        raise ValueError("need one exact, unique edit")
    # Build the review file independently. Never export bytes supplied as a
    # patch by the proposer, the container, a test or the ledger.
    env = dict(PATH=paths(), GIT_CONFIG_GLOBAL="/dev/null", GIT_CONFIG_NOSYSTEM="1")
    with tempfile.TemporaryDirectory(dir=scratch) as tmp:
        for side, text in (("a", data), ("b", data.replace(old, new, 1))):
            f = Path(tmp) / side / name
            f.parent.mkdir(parents=True, exist_ok=True)
            f.write_bytes(text.encode())
            if source_executable:
                f.chmod(0o700)
        result = subprocess.run([executable("git"), "diff", "--no-index", "--no-prefix",
                                 "--no-ext-diff", "--no-textconv", "--no-color", "--",
                                 "a/" + name, "b/" + name], env=env, cwd=tmp,
                                capture_output=True, timeout=10)
        if result.returncode != 1 or result.stderr or not 0 < len(result.stdout) <= 65536:
            raise ValueError("cannot reproduce the proposed patch")
        return result.stdout


def snapshot(tree):
    rows = git("ls-tree", "-rlz", tree).split(b"\0")
    if not rows or rows.pop() or len(rows) > 10000:
        raise ValueError("use a smaller checkout with regular files")
    size = 0
    for row in rows:
        mode, kind, _, length = row.partition(b"\t")[0].split()
        if kind != b"blob" or mode not in (b"100644", b"100755") or not length.isdigit():
            raise ValueError("the local pilot requires regular files")
        size += int(length)
    if size > 64 * 2**20:
        raise ValueError("use a smaller checkout")
    # Export the tree and its blobs only. git archive can silently omit
    # export-ignore files or substitute text instead of the reviewed bytes.
    pack = git("pack-objects", "--stdout", "--revs", "--quiet", "--no-reuse-delta",
               data=tree.encode() + b"\n")
    if not pack.startswith(b"PACK") or len(pack) > 66 * 2**20:
        raise ValueError("cannot export the approved tree")
    return base64.b64encode(pack).decode()


def counts(report, failed, minimum):
    return (isinstance(report, dict) and type(report.get("failed")) is int and report["failed"] == failed
            and type(report.get("total")) is int and report["total"] >= minimum)


def valid_baseline(report):
    return (counts(report, 1, 2) and isinstance(report.get("cases_id"), str)
            and re.fullmatch("[a-f0-9]{40}", report["cases_id"]) is not None)


def verified_cases(proof, before, guard):
    again, after = proof.get("before"), proof.get("after")
    return (proof.get("status") == "checks_passed" and proof.get("verified") is True
            and type(proof.get("attempts")) is int and proof["attempts"] == 1
            and valid_baseline(before) and counts(again, 1, 2) and counts(after, 0, 2)
            and again["total"] == after["total"] == before["total"]
            and again.get("cases_id") == after.get("cases_id") == before["cases_id"]
            and (not guard or counts(proof.get("guard"), 0, 1)))


def judge(spec, source, text, before, *, data, selection, fresh, final):
    """Check one answer. Return (status, reason, correction or None, edit or None, evidence)."""
    untested = dict(after=None, guard=None)

    def correct(kind, output=None):
        return None if final else models.correction(kind, output)

    try:
        edit = models.proposal(text)
    except (ValueError, RecursionError):
        return "unverified", "not a single source edit", correct("format"), None, untested
    if not edit:
        return "abstained", None, None, None, untested
    exact = exact_edit(source, edit)
    if not exact or (selection is not None and not selection.within_window(edit)):
        reason = "edit exceeds the approved source window" if exact else "need one exact, unique edit"
        kind = "same" if edit["old"] == edit["new"] else "match"
        return "unverified", reason, correct(kind), edit, untested
    fresh()
    verified = sandbox.check(spec, data, edit)
    fresh()
    proof = {k: verified.get(k) for k in untested}
    if verified_cases(verified, before, spec["guard"]):
        return "verified", None, None, edit, proof
    message = None
    if verified.get("visible_failed") is True and not final:
        message = correct("tests", shown(spec, data, edit))
    elif verified.get("out_of_scope") is True:
        message = correct("scope")
    # Never describe a guard failure to the model. The guard stays independent.
    return "unverified", verified.get("reason", "incomplete proof or changed cases"), message, edit, proof


def shown(spec, data, edit):
    """Visible test output for the model, or None. Losing it never discards an answer."""
    if not spec.get("share_output"):
        return None
    try:
        return sandbox.observe(spec, data["files"], edit)
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError):
        check_stop(Path(spec["stop_file"]))
        return None


def add(usage, more):
    return None if usage is None or more is None else [a + b for a, b in zip(usage, more)]


def export(scratch, stop, diff):
    dest = scratch / "review.patch"
    with tempfile.NamedTemporaryFile(dir=scratch) as f:
        f.write(diff)
        f.flush()
        os.fsync(f.fileno())
        check_stop(stop)
        os.link(f.name, dest)
    return dest


# A failed request or check. A stop or a changed checkout shows up again in fresh().
LOST = (OSError, ValueError, KeyError, TypeError, RecursionError, subprocess.SubprocessError)


class Expired(NotLaunched):
    """The approval ran out before this request."""


class Requests:
    """Reserve each model request on disk before it starts and add up what the host reports."""
    def __init__(self, spec, result, fresh):
        self.spec, self.result, self.fresh = spec, result, fresh
        self.scratch, self.stop = Path(spec["scratch"]), Path(spec["stop_file"])
        self.spent = [0, 0, 0]

    def room(self):
        limit = self.spec.get("token_room")
        return self.spent is not None and (limit is None or sum(self.spent) < limit)

    def send(self, ask, message, **changes):
        # A hard crash at the launch boundary leaves a conservative on-disk
        # reservation. A confirmed failure before launch records no call.
        self.fresh()
        if time.time() >= self.spec["expires"]:
            raise Expired("approval expired before the call")
        result, known = self.result, dict(self.result)
        result.update(status="request_reserved", calls=result["calls"] + 1, reserved=int(time.time()),
                      usage=None, **changes)
        save(self.scratch, result)
        try:
            check_stop(self.stop, before_launch=True)
            text, used = ask(message)
        except NotLaunched:
            result.clear()
            result.update(known)
            raise
        except models.Rejected as exc:
            self.spent = add(self.spent, exc.usage)
            result.update(status="verifying", usage=self.spent)
            raise
        except Exception:
            self.spent = None
            raise
        self.spent = add(self.spent, used)
        result.update(status="verifying", usage=self.spent)
        save(self.scratch, result)
        return text, used


def second_opinion(spec, requests, edit):
    """Ask another model to break a verified edit. A lost review never discards the edit."""
    if not requests.room():
        return dict(verdict=None, why="no approved capacity was left for a review")
    try:
        with models.reviewing(spec) as ask:
            text, used = requests.send(ask, models.review(spec["prompt"], edit))
        return dict(models.verdict(text), usage=used)
    except LOST as exc:
        requests.fresh()
        known = isinstance(exc, (NotLaunched, models.Rejected))
        return dict(verdict=None, why=str(exc) if known else "the review was lost or unreadable")


def converse(spec, source, result, *, data, selection, fresh):
    """Ask until an edit is verified and reviewed, or no request is left. Return the edit."""
    requests, before = Requests(spec, result, fresh), result["before"]
    scratch, answers, kept, reviews = requests.scratch, [], None, 0
    left = spec["follow_ups"]
    message = spec["prompt"] + models.evidence(shown(spec, data, None))
    with models.conversation(spec) as ask:
        while True:
            try:
                text, used = requests.send(ask, message, after=None, guard=None)
                answers.append(dict(text=text, usage=used))
                save(scratch, answers, "answers.json")
                final = not left or not requests.room()
                status, reason, message, edit, proof = judge(
                    spec, source, text, before, data=data, selection=selection, fresh=fresh, final=final)
            except models.Rejected as exc:
                result.update(status="unverified", reason=str(exc))
                break
            except LOST as exc:
                if kept is None and not (answers and isinstance(exc, Expired)):
                    raise (ValueError(str(exc)) if isinstance(exc, NotLaunched) else exc) from None
                fresh()
                break
            result.update(proof, status=status, reason=reason)
            answers[-1].update(status=status, reason=reason)
            if status == "verified":
                if kept and edit == kept[0]:
                    # The first model stands by its edit. The objection stays open.
                    break
                found = second_opinion(spec, requests, edit) if spec.get("reviewer") else None
                kept = edit, proof, found
                reviews += 1
                answers[-1]["review"] = found
                if (not found or found["verdict"] != "reject" or reviews == 2
                        or not spec["follow_ups"] or not requests.room()):
                    save(scratch, answers, "answers.json")
                    break
                # An objection always gets one answer, even after the last correction.
                left, message = max(left, 1), models.objection(found)
            save(scratch, answers, "answers.json")
            if message is None:
                break
            left -= 1
    if kept is None:
        return None
    # A later correction can fail. Keep the last edit that passed, with its open objection.
    edit, proof, found = kept
    result.update(proof, status="verifying")
    result.pop("reason", None)
    if spec.get("reviewer"):
        result.update(review=found, signed_off=found["verdict"] == "accept")
    return edit


def run(opts, spec, source, *, selection=None):
    scratch, stop = Path(spec["scratch"]), Path(spec["stop_file"])
    def fresh():
        check_stop(stop)
        current = identity(opts)[0] if selection is None else selection.recheck()
        if any(current[k] != spec[k] for k in current):
            raise ValueError("checkout or ticket changed")
        check_stop(stop)

    fresh()
    scratch.mkdir(mode=0o700)
    result = dict(status="checking", calls=0, usage=None, revision=spec["revision"],
                  case=spec["case"], test=spec["test"], line=spec["issue"]["line"],
                  provider=spec["provider"], model=spec["model"], approval=spec["approval"],
                  started=int(time.time()), guard_file=spec["guard"], path=spec["issue"]["path"],
                  source_sha256=digest(source.encode()), effort=spec["effort"],
                  publish=False, merge=False)
    if selection is not None:
        result.update(mode="supervised", project=spec["project"], branch=spec["branch"],
                      target=spec["remotes"], check=spec["tree"], source_executable=spec["source_executable"])
    save(scratch, result)
    try:
        data = (dict(pack=snapshot(spec["tree"])) if selection is None
                else dict(files=selection.files))
        data["runner"] = base64.b64encode(opts.linux.read_bytes()).decode()
        probe = sandbox.check(spec, data, None)
        before = probe.get("before") or {}
        result["before"] = before
        if probe.get("status") != "reproduced" or not valid_baseline(before):
            result.update(status="blocked", reason=probe.get("reason", "need a failing case and identified controls"))
            return result
        fresh()
        if models.identify(opts, scratch.parent) != spec["host"]:
            raise ValueError("model account or executable changed")
        if selection is not None and sandbox.identify(spec["image"], scratch, stop) != spec["runtime"]:
            raise ValueError("isolated runtime changed before the call")
        edit = converse(spec, source, result, data=data, selection=selection, fresh=fresh)
        if edit is None:
            return result
        diff = patch(source, edit, spec["issue"]["path"], scratch,
                     source_executable=spec.get("source_executable", False))
        fresh()
        dest = export(scratch, stop, diff)
        candidate = source.replace(edit["old"], edit["new"], 1)
        result.update(status="review", patch=str(dest), sha256=digest(diff),
                      candidate_sha256=digest(candidate.encode()))
        return result
    except BaseException:
        result["status"] = "interrupted"
        raise
    finally:
        result["finished"] = int(time.time())
        save(scratch, result)


def process(argv):
    opts = parse(argv)
    spec, source = plan(opts)
    if opts.approve_one_call is None:
        return spec
    if opts.approve_one_call != spec["approval"]:
        raise ValueError("approval mismatch, check the plan again")
    return run(opts, spec, source)


def main(argv):
    os.umask(0o077)
    try:
        if argv[:1] == ["supervised"]:
            from . import supervised
            result = supervised.process(argv[1:])
            print(json.dumps(result, indent=2))
            return supervised.exit_code(result)
        result = process(argv)
        print(json.dumps(result, indent=2))
        return 0 if result["status"] in ("plan", "review") else 1
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError, KeyboardInterrupt) as exc:
        print("Pilot stopped.", str(exc) if type(exc) is ValueError else type(exc).__name__)
        return 2
