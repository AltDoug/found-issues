"""Independent, synthetic inputs and expected output for the reader comparison."""
import json
import os

FIELDS = """line_no status critical date path line line_end symptom suggested prs prs_auto
prs_closed commits commits_auto commits_stale verified fixed_date renamed_from mute_until
fix_tag decide decided manual until autofix_failed hold raw""".split()


def environment(home):
    # No user's profile, hook state, Git config, project directory or API keys.
    return {"HOME": str(home), "PATH": os.environ["PATH"], "LC_ALL": "C",
            "GIT_CONFIG_NOSYSTEM": "1", "GIT_CONFIG_GLOBAL": os.devnull,
            "FOUND_ISSUES_AUTOFIX": "off", "FOUND_ISSUES_AUTO_MIGRATE": "off",
            "FOUND_ISSUES_SEGMENT_AUTOSYNC": "off"}


def expected(line_no, raw, path, symptom, **fields):
    if fields.keys() - set(FIELDS):
        raise ValueError(f"unknown fields: {fields.keys() - set(FIELDS)}")
    return {**dict.fromkeys(FIELDS), "line_no": line_no, "status": "open",
            "critical": False, "date": "2026-12-21", "path": path,
            "symptom": symptom, "raw": raw, **fields}


def simple(count):
    lines = ["# found-issues", ""]
    rows = []
    for i in range(1, count + 1):
        path = f"src/p{i}.py"
        symptom = f"demo {i}"
        raw = f"- [open] 2026-12-21 {path}:{i} — {symptom}"
        lines.append(raw)
        rows.append(expected(i + 2, raw, path, symptom, line=i))
    return ("\n".join(lines) + "\n").encode() if count else b"", rows


def mixed(repetitions=1):
    first = ('- [open] [!] 2026-12-21 src/a.py:007-012 — démo "quoted" '
             '(PR-auto: a/b#1) (hold: investigate)')
    later = ("- [deferred] 2026-12-21 src/b.py:4 — wait (reason: blocked) "
             "(mute-until: 2027-02-01) (manual: reproduce) (until: pr:a/b#6)")
    done = ("- [fixed] 2026-12-21 old.py — resolved (suggested: guard) "
            "(PR: a/b#2) (PR-closed: a/b#3) (commit: 012abcd) (commit-auto: 7654321) "
            "(commit-stale: abcdef0) (verified: review) (fixed: 2026-12-22) "
            "(renamed-from: original.py:33)")
    bug = "- [open] 2026-12-21 src/x:1 — parse() returns \tC:\\tmp (fix: medium)"
    other = ("- [open] 2026-12-21 src/x:1 — parse() raises (decide: keep?) "
             "(decided: yes) (autofix-failed: proof missing)")
    hidden = "- [open] 2026-12-21 src/hidden:1 — conflict"
    lines = ["# found-issues", "", first, "- [future] 2026-12-21 not-known — ignore",
             later, "<<<<<<< HEAD", hidden, "=======", hidden, ">>>>>>> remote",
             done, "  a note", bug, other]
    rows = [
        expected(3, first, "src/a.py", 'démo "quoted"', critical=True, line=7,
                 line_end=12, prs_auto="a/b#1", hold="investigate"),
        expected(5, later, "src/b.py", "wait", status="deferred", line=4,
                 mute_until="2027-02-01", manual="reproduce", until="pr:a/b#6"),
        expected(11, done, "old.py", "resolved", status="fixed", suggested="guard",
                 prs="a/b#2", prs_closed="a/b#3", commits="012abcd", commits_auto="7654321",
                 commits_stale="abcdef0", verified="review", fixed_date="2026-12-22",
                 renamed_from="original.py:33"),
        expected(13, bug, "src/x", "parse() returns \tC:\\tmp", line=1, fix_tag="medium"),
        expected(14, other, "src/x", "parse() raises", line=1, decide="keep?",
                 decided="yes", autofix_failed="proof missing"),
    ]
    return "\n".join(lines * repetitions).encode(), [
        dict(row, line_no=row["line_no"] + i * len(lines))
        for i in range(repetitions) for row in rows
    ]


def _unique(pairs):
    result = dict(pairs)
    if len(result) != len(pairs):
        raise ValueError("duplicate JSON field")
    return result


def validate(output, rows):
    """Compare exact JSON types (in Python, False == 0 == 0.0)."""
    actual = json.loads(output.decode("utf-8"), object_pairs_hook=_unique)
    if not isinstance(actual, list) or len(actual) != len(rows):
        raise ValueError(f"expected an array of {len(rows)} records")
    for n, (a, b) in enumerate(zip(actual, rows), 1):
        if json.dumps(a, sort_keys=True) != json.dumps(b, sort_keys=True):
            raise ValueError(f"record {n} mismatch: {a!r} != {b!r}")
