"""Local capacity and review outcomes. A reserved but unmetered call consumes capacity."""
from contextlib import contextmanager
import fcntl
import os
from pathlib import Path
import re
import stat
import time

from . import cases, job
from .process import decode, digest, encode

DAY = 86400
LIMIT = 4
MAX_FIXES = 3
# Three proposals, one answer to an objection and two reviews.
MAX_CALLS = 6
ID = re.compile("[a-f0-9]{64}")
STOP = b"Paused by Found Issues supervised mode\n"
IN_PROGRESS = {"checking", "request_reserved", "verifying"}


class Busy(ValueError):
    pass


@contextmanager
def exclusive(root):
    # The OS releases the lock on exit, including SIGKILL. No waiter or stale PID.
    fd = os.open(root, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
    try:
        try:
            fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            raise Busy("another repair is in progress") from None
        yield
    finally:
        os.close(fd)


def records(root):
    for directory in sorted(root.iterdir()):
        if not ID.fullmatch(directory.name):
            continue
        if directory.is_symlink() or not directory.is_dir():
            raise ValueError("check the private receipt directory")
        receipt = directory / "result.json"
        if not os.path.lexists(receipt):
            # The runner writes its first receipt before reserving a provider call.
            continue
        row = decode(cases.read_owned(receipt, 2**20))
        if row.get("mode") != "supervised":
            continue
        if (type(row["calls"]) is not int or not 0 <= row["calls"] <= MAX_CALLS
                or not ID.fullmatch(row["project"]) or type(row["started"]) is not int
                or (row["calls"] and type(row["reserved"]) is not int)):
            raise ValueError("ambiguous supervised receipt")
        # The process can die between the atomic patch link and the final
        # receipt. Never treat an orphan as a verified or settled review.
        if row["status"] != "review" and os.path.lexists(directory / "review.patch"):
            row["incomplete_export"] = True
        yield dict(row, id=directory.name)


def metered(row):
    usage = row.get("usage")
    return isinstance(usage, list) and len(usage) == 3 and all(type(x) is int and x >= 0 for x in usage)


def recent_calls(rows, now):
    return [r for r in rows if r["calls"] and now - r["reserved"] < DAY]


def tokens_today(rows, now):
    recent = recent_calls(rows, now)
    return sum(sum(r["usage"]) for r in recent) if all(map(metered, recent)) else None


def scopes(row):
    # Linked worktrees share a Git directory. Separate clones with the
    # same remote configuration also share the rolling limit.
    result = {row["project"]}
    remote = row.get("target", row.get("remotes"))
    if remote and remote != digest(b""):
        result.add("remote:" + remote)
    return result


def pending(row):
    return (row["status"] == "review" or row.get("incomplete_export", False)) and not row.get("outcome")


def capacity(rows, now, stop_after=None):
    outstanding = {key for r in rows if pending(r) for key in scopes(r)}
    recent = recent_calls(rows, now)
    total = tokens_today(rows, now)
    available = max(0, LIMIT - len(recent))
    if total is None or (stop_after is not None and total >= stop_after):
        available = 0
    return available, outstanding, {key for r in recent for key in scopes(r)}


def status(root):
    now = int(time.time())
    try:
        with exclusive(root):
            rows = list(records(root))
            busy = False
            for row in rows:
                if row["status"] in IN_PROGRESS:
                    row.update(interrupted_at=row["status"], status="interrupted")
    except Busy:
        busy = True
        rows = list(records(root))
    calls = [r for r in rows if r["calls"]]
    unfinished = any(r["status"] in IN_PROGRESS for r in rows)
    complete = all(map(metered, calls))
    usage = [sum(r["usage"][i] for r in calls) for i in range(3)] if complete else None
    available, outstanding, _ = capacity(rows, now)
    durable = sum(r.get("outcome") == "held" for r in rows)
    paused = os.path.lexists(root / "STOP")
    return dict(status="status", paused=paused, busy=busy, remaining_fixes=0 if paused or busy else available,
                attempts=len(rows), calls=sum(r["calls"] for r in calls), usage=usage,
                interrupted=sum(r["status"] == "interrupted" for r in rows),
                blocked_before_call=sum(not r["calls"] and r["status"] not in IN_PROGRESS for r in rows),
                calls_without_review=sum(r["status"] not in IN_PROGRESS | {"review"} for r in calls),
                tokens_last_24h=tokens_today(rows, now),
                unknown_usage=sum(not metered(r) for r in calls),
                reviews=sum(r["status"] == "review" for r in rows), awaiting_review=sum(map(pending, rows)),
                signed_off=sum(pending(r) and r.get("signed_off") is True for r in rows),
                regressions=sum(r.get("outcome") == "regressed" for r in rows),
                seven_day_fixes=durable, tokens_per_durable_fix=(
                    (usage[0]+usage[2])/durable if complete and durable and not outstanding and not unfinished
                    and not any(r.get("outcome") == "landed" for r in rows) else None),
                review_seconds=sum(r.get("review_seconds", 0) for r in rows),
                due=[r["id"] for r in rows if r.get("outcome") == "landed" and now >= r["due"]],
                results=rows)


def matches_source(row, revision, *, original=False):
    # Early pilot projections could only prove non-executable files.
    executable = row.get("source_executable", False)
    path = row["path"]
    mode = "100755" if executable else "100644"
    entry = job.git("ls-tree", "-z", revision, "--", path)
    if type(executable) is not bool or not entry.startswith(f"{mode} blob ".encode()):
        return False
    data = job.git("show", f"{revision}:{path}")
    if digest(data) != row["source_sha256" if original else "candidate_sha256"]:
        return False
    if revision == "HEAD":
        oid = entry.split(b"\t", 1)[0].split()[2].decode()
        staged = job.git("ls-files", "--stage", "-z", "--", path)
        return (staged == f"{mode} {oid} 0\t{path}\0".encode()
                and bool(Path(path).stat().st_mode & stat.S_IXUSR) == executable
                and job.tracked(path, revision).encode() == data)
    return True


def verify_landing(opts, row, commit):
    if not opts.root or not re.fullmatch("[a-f0-9]{40}", commit):
        raise ValueError("give the destination checkout and full landing commit")
    with cases.checkout(opts.root):
        common = Path(job.git("rev-parse", "--git-common-dir").decode().rstrip("\n")).resolve(strict=True)
        branch = job.git("symbolic-ref", "--quiet", "HEAD").decode().strip()
        remotes = job.git("remote", "-v")
        if (digest(encode(str(common))) != row["project"]
                or digest(remotes) != row["target"] or not branch.startswith("refs/heads/")
                or branch != row.get("landed_branch", branch)):
            raise ValueError("wrong checkout, destination or branch")
        if remotes:
            default = job.git("for-each-ref", "--format=%(symref)", "refs/remotes/origin/HEAD").decode().strip()
            remote_branch = "refs/remotes/origin/" + branch.removeprefix("refs/heads/")
            if remote_branch != default:
                raise ValueError("need the local origin/HEAD reference and its default branch checked out")
            # A local feature commit cannot be evidence of remote landing.
            remote_head = job.git("rev-parse", "--verify", remote_branch + "^{commit}").decode().strip()
            job.git("merge-base", "--is-ancestor", commit, remote_head)
            if not matches_source(row, remote_head):
                raise ValueError("the remote tracking branch no longer has the verified change")
        elif branch != row["branch"]:
            raise ValueError("verify on the original branch for a project without a remote")
        job.git("merge-base", "--is-ancestor", commit, "HEAD")
        job.git("merge-base", "--is-ancestor", row["revision"], commit)
        if (not matches_source(row, row["revision"], original=True)
                or not matches_source(row, commit + "^", original=True)
                or not matches_source(row, commit) or not matches_source(row, "HEAD")):
            raise ValueError("the landing and current source must show the verified change")
        return branch


def outcome(root, opts):
    if not ID.fullmatch(opts.id):
        raise ValueError("expected a full receipt ID")
    row = next((r for r in records(root) if r["id"] == opts.id), None)
    if not row or (row["status"] != "review" and
                   not (row.get("incomplete_export") and opts.decision == "declined")):
        raise ValueError("no verified review for that receipt")
    now = int(time.time())
    prior = row.get("outcome")
    if opts.decision in ("declined", "landed"):
        if prior or opts.seconds is None or not 0 <= opts.seconds <= DAY:
            raise ValueError("record review time in seconds for a pending patch")
        row["review_seconds"] = opts.seconds
        if opts.decision == "landed":
            row["landed_branch"] = verify_landing(opts, row, opts.commit or "")
            row.update(commit=opts.commit, observed=now, due=now+7*DAY)
    elif opts.decision == "held":
        if prior != "landed" or now < row["due"] or not opts.confirm_retested:
            raise ValueError("wait seven days and recheck the proof and any reopenings")
        verify_landing(opts, row, row["commit"])
        row["checked"] = now
    elif prior not in ("landed", "held"):
        raise ValueError("only observed changes can regress")
    row.update(outcome=opts.decision, updated=now)
    job.save(root / row.pop("id"), row)
    return row
