"""A bounded supervised round. Only an approved foreground run can reserve calls."""
import argparse
import base64
import os
from pathlib import Path
import re
import subprocess
import tempfile
import time

from . import cases, job, models, receipts, sandbox
from .process import check_stop, digest, encode


def parse(argv):
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    commands = parser.add_subparsers(dest="command", required=True)
    for name in ("status", "stop", "resume"):
        commands.add_parser(name)
    for name in ("scan", "probe", "plan", "run"):
        cmd = commands.add_parser(name, allow_abbrev=False)
        cmd.add_argument("--file", type=Path, required=True, help="absolute path to private check manifest")
        cmd.add_argument("--native", default="fi4")
        cmd.add_argument("--max-fixes", type=int, choices=range(1, receipts.LIMIT+1), default=1,
                         help="issues to attempt in this round, one per project")
        cmd.add_argument("--stop-after-tokens", type=int,
                         help="skip further calls once reported tokens in 24 hours reach this value")
        if name != "scan":
            cmd.add_argument("--image", required=True)
            cmd.add_argument("--linux", required=True, type=Path)
        if name in ("plan", "run"):
            cmd.add_argument("--provider", required=True, choices=["claude", "codex"])
            cmd.add_argument("--model", required=True)
            cmd.add_argument("--follow-ups", type=int, choices=range(receipts.MAX_FIXES),
                             default=receipts.MAX_FIXES - 1, help="corrections allowed for each issue")
            cmd.add_argument("--reviewer", help="model that tries to break each verified edit, or none "
                             "(default: a stronger model on the same subscription)")
        if name == "run":
            cmd.add_argument("--approve", required=True, help="approval from the exact plan")
    decision = commands.add_parser("outcome", allow_abbrev=False)
    decision.add_argument("id")
    decision.add_argument("decision", choices=["declined", "landed", "held", "regressed"])
    decision.add_argument("--seconds", type=int)
    decision.add_argument("--root", type=Path)
    decision.add_argument("--commit")
    decision.add_argument("--confirm-retested", action="store_true")
    opts = parser.parse_args(argv)
    if getattr(opts, "stop_after_tokens", None) is not None and opts.stop_after_tokens < 1:
        raise ValueError("the token stop threshold must be positive")
    if opts.command in ("plan", "run"):
        opts.reviewer = {None: models.REVIEWERS[opts.provider], "none": None}.get(opts.reviewer, opts.reviewer)
    return opts


def calls_per_issue(opts):
    """The most requests one issue can use, reviews and the answer to an objection included."""
    fixes = 1 + opts.follow_ups
    return fixes if not opts.reviewer else fixes + (3 if opts.follow_ups else 1)


def candidates(opts, projects, state, now):
    rows = list(receipts.records(state))
    remaining, pending, cooldown = receipts.capacity(rows, now, opts.stop_after_tokens)
    # An explicitly requested local reproduction never asks for an edit.
    # Rechecking it must not reset paid reservations or depend on capacity.
    local_only = opts.command == "probe"
    limit = opts.max_fixes if local_only else min(remaining, opts.max_fixes)
    selected, report, seen = [], [], set()
    for project in projects:
        path = Path(project["root"])
        summary = dict(root=str(path), checks=[], open=None)
        report.append(summary)
        try:
            with cases.checkout(path):
                entries = cases.listing(opts)
                summary["open"] = len(entries)
                for rule in project["checks"]:
                    check = dict(source=rule["source"])
                    summary["checks"].append(check)
                    try:
                        row = cases.match(entries, rule)
                        check["line_no"] = row["line_no"]
                        choice = cases.select(opts, rule, row)
                    except (OSError, ValueError, subprocess.SubprocessError) as error:
                        check["reason"] = str(error) if type(error) is ValueError else "cannot verify input"
                        continue
                    keys = receipts.scopes(choice.pins)
                    if not local_only and os.path.lexists(state / choice.key):
                        check["reason"] = "already attempted"
                    elif not local_only and keys & pending:
                        check["reason"] = "review an outstanding patch first"
                    elif keys & seen or (not local_only and keys & cooldown):
                        check["reason"] = "one fix per project in 24 hours"
                    elif len(selected) >= limit:
                        check["reason"] = "round or daily limit, token threshold or unknown usage"
                    else:
                        check["ready"] = True
                        selected.append(choice)
                        seen.update(keys)
        except (OSError, ValueError, subprocess.SubprocessError) as error:
            summary["reason"] = str(error) if type(error) is ValueError else "cannot inspect this checkout"
    return selected, dict(status="scan", ready=len(selected), projects=report,
                          tokens_last_24h=receipts.tokens_today(rows, now),
                          remaining_fixes=remaining, calls=0, publish=False, merge=False)


def approval_time(opts, now):
    if opts.command == "plan":
        return now + job.APPROVAL_LIFETIME
    match = re.fullmatch(r"([0-9]{10})-[a-f0-9]{64}", opts.approve)
    if not match or not now < int(match[1]) <= now + job.APPROVAL_LIFETIME:
        raise ValueError("invalid or expired round approval")
    return int(match[1])


def runtime(opts, state, selected):
    linux = opts.linux.resolve(strict=True)
    if (not opts.linux.is_absolute() or not linux.is_file() or not 0 < linux.stat().st_size <= 20 * 2**20
            or any(linux.is_relative_to(Path(c.pins["root"])) for c in selected)):
        raise ValueError("use the absolute path of a trusted external Linux CLI")
    stop = state / "STOP"
    return dict(linux=digest(linux.read_bytes()), image=opts.image, stop_file=str(stop),
                runtime=sandbox.identify(opts.image, state, stop))


def probe(opts, state, selected):
    common = runtime(opts, state, selected)
    runner = base64.b64encode(opts.linux.read_bytes()).decode()
    results = []
    for choice in selected:
        check_stop(state / "STOP")
        choice.recheck()
        with tempfile.TemporaryDirectory(dir=state) as scratch:
            spec = dict(choice.pins, **common, scratch=scratch)
            report = sandbox.check(spec, dict(files=choice.files, runner=runner), None)
        check_stop(state / "STOP")
        choice.recheck()
        ok = report.get("status") == "reproduced" and job.valid_baseline(report.get("before"))
        results.append(dict(case=spec["case"], reproduced=ok, before=report.get("before"),
                            reason=report.get("reason")))
    count = sum(r["reproduced"] for r in results)
    return dict(status="probe", calls=0, reproduced=count, results=results, publish=False, merge=False)


def plan(opts, state, selected, expires):
    if not all(re.fullmatch(r"[a-zA-Z0-9][a-zA-Z0-9./_-]{0,95}", m) for m in (opts.model, opts.reviewer or "none")):
        raise ValueError("check the model name")
    code = {p.name: digest(p.read_bytes()) for p in Path(__file__).parent.glob("*.py")}
    common = dict(runtime(opts, state, selected), host=models.identify(opts, state),
                  provider=opts.provider, model=opts.model, reviewer=opts.reviewer, effort="medium",
                  timeout_seconds=180, follow_ups=opts.follow_ups, publish=False, merge=False,
                  expires=expires)
    attempts = []
    for choice in selected:
        scratch = state / choice.key
        attempts.append(dict(choice.pins, prompt=choice.prompt, scratch=str(scratch),
                             receipt=str(scratch / "result.json")))
    consent = dict(common, cases=attempts, mode="supervised", max_fixes=len(attempts),
                   max_calls=len(attempts) * calls_per_issue(opts),
                   instructions=models.INSTRUCTIONS, adds=models.ADDS,
                   review_instructions=models.REVIEW if opts.reviewer else None,
                   stop_after_tokens=opts.stop_after_tokens,
                   cap=opts.max_fixes, pilot=digest(encode(code)), manifest=opts.manifest_hash,
                   budget="Up to max_calls model requests. Subscription overages may apply. No dollar cap.")
    token = f"{expires}-{digest(encode(consent))}"
    return dict(consent, status="plan", approval=token), common


def execute(opts, state, choice_list, plan_data, common):
    if plan_data["approval"] != opts.approve or time.time() >= common["expires"]:
        raise ValueError("round changed or expired, inspect a fresh plan")
    # Consume the whole approval before the first proof. A crash cannot replay a partial round.
    with (state / ("round-" + opts.approve)).open("xb") as receipt:
        receipt.write(encode([c.key for c in choice_list]))
    results = []
    for choice, item in zip(choice_list, plan_data["cases"]):
        check_stop(state / "STOP")
        if time.time() >= common["expires"]:
            break
        rows, now = list(receipts.records(state)), int(time.time())
        remaining, pending, recent = receipts.capacity(rows, now, opts.stop_after_tokens)
        if not remaining or receipts.scopes(item) & (pending | recent):
            break
        spec = dict(item, **common, approval=opts.approve)
        if opts.stop_after_tokens is not None:
            spec["token_room"] = opts.stop_after_tokens - receipts.tokens_today(rows, now)
        result = job.run(opts, spec, choice.source, selection=choice)
        results.append(dict(result, id=choice.key))
        if result["calls"] and not receipts.metered(result):
            break
    return dict(status="finished" if len(results) == len(choice_list) else "stopped",
                calls=sum(r["calls"] for r in results), results=results, publish=False, merge=False)


def exit_code(result):
    if result["status"] == "probe":
        return int(result["reproduced"] != len(result["results"]))
    if result["status"] == "finished":
        return int(any(r["status"] != "review" for r in result["results"]))
    return int(result["status"] == "stopped")


def process(argv):
    opts = parse(argv)
    projects = []
    if opts.command in ("scan", "probe", "plan", "run"):
        projects, opts.manifest_hash = cases.manifest(opts.file)
    state = job.folder(projects=[Path(p["root"]).resolve() for p in projects])
    stop = state / "STOP"
    if opts.command == "stop":
        if not os.path.lexists(stop):
            with stop.open("xb") as flag:
                flag.write(receipts.STOP)
        return dict(status="paused", paused=True)
    if opts.command == "status":
        return receipts.status(state)
    with receipts.exclusive(state):
        if opts.command == "resume":
            if cases.read_owned(stop) != receipts.STOP:
                raise ValueError("inspect the existing stop file manually")
            stop.unlink()
            return dict(status="resumed", paused=False)
        if opts.command == "outcome":
            return receipts.outcome(state, opts)
        check_stop(stop)
        now = int(time.time())
        selected, report = candidates(opts, projects, state, now)
        if opts.command == "scan":
            return report
        if not selected:
            if opts.command == "run":
                raise ValueError("nothing eligible remains for this approval")
            return dict(report, status="idle")
        if opts.command == "probe":
            return probe(opts, state, selected)
        proposal, common = plan(opts, state, selected, approval_time(opts, now))
        check_stop(stop)
        if opts.command == "plan":
            return proposal
        return execute(opts, state, selected, proposal, common)
