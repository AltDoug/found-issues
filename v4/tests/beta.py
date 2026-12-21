"""Score an anonymous matched trial from stdin. No agents, Git or network."""
import json
import re
import sys
import time

HOSTS = ("claude", "codex", "agy")
WEEK = 7 * 86400


def require(valid):
    if not valid:
        raise ValueError("invalid observation")


def fields(value, names):
    require(isinstance(value, dict) and set(value) == set(names.split()))


def count(n):
    require(type(n) is int and 0 <= n <= 2**53-1)
    return n


def flag(value):
    require(isinstance(value, bool))
    return value


def onboarding(rows):
    totals = {h: dict(tested=0, unaided=0) for h in HOSTS}
    for row in rows:
        fields(row, "kind host id incidents seconds recovered helped")
        recovered, helped = flag(row["recovered"]), flag(row["helped"])
        host = totals[row["host"]]
        host["tested"] += 1
        host["unaided"] += count(row["seconds"]) <= 300 and recovered and not helped
    passed = sum(h["unaided"] for h in totals.values())
    covered = len(rows) >= 10 and all(h["tested"] for h in totals.values())
    target = passed * 10 >= len(rows) * 9 if covered else None
    return dict(tested=len(rows), unaided=passed, by_host=totals, meets_target=target)


def captures(rows, arm, seeded):
    correct = wrong = duplicates = complete = 0
    for row in rows:
        record = row[arm]
        fields(record, "complete correct wrong duplicates")
        require(not flag(record["correct"]) or row["seeded"])
        correct += record["correct"]
        complete += flag(record["complete"])
        wrong += count(record["wrong"])
        duplicates += count(record["duplicates"])
    reported = correct + wrong + duplicates
    return dict(correct=correct, missed=seeded-correct, wrong=wrong, duplicates=duplicates,
                complete=complete, precision=correct/reported if reported else None,
                recall=correct/seeded if seeded else None)


def tracking(rows):
    for row in rows:
        fields(row, "kind host id incidents matched seeded control stable preview")
    seeded = sum(flag(r["seeded"]) for r in rows)
    clean = len(rows) - seeded
    control = sum(flag(r["control"]) for r in rows)
    prior, new = (captures(rows, arm, seeded) for arm in ("stable", "preview"))
    lost = sum((r["control"] or r["stable"]["complete"]) and not r["preview"]["complete"]
               for r in rows)
    target = None
    if min(seeded, clean) >= 100:
        target = ((new["precision"] or 0) >= max(.95, prior["precision"] or 0)
                  and new["recall"] >= max(.90, prior["recall"])
                  and new["complete"] >= max(control, prior["complete"]))
    return dict(seeded=seeded, clean=clean, control_complete=control, lost_completions=lost, stable=prior,
                preview=new, meets_target=target)


def outcome(record, now):
    common = "result turns review_seconds regressions"
    if record["result"] != "landed":
        fields(record, common)
        require(record["result"] in ("skipped", "failed", "cancelled", "pending", "unknown", "reverted"))
        return record["result"]
    fields(record, common + " merged checked holds")
    merged = count(record["merged"])
    require(0 < merged <= now)
    checked = record["checked"]
    if checked is None:
        require(record["holds"] is None)
    else:
        require(merged <= count(checked) <= now)
        if not flag(record["holds"]):
            return "reverted"
        if checked - merged >= WEEK:
            return "durable"
    return "pending" if now - merged < WEEK else "unknown"


def repairs(rows, arm, now):
    stats = dict.fromkeys(("failed", "cancelled", "skipped", "pending", "unknown",
                           "reverted", "durable", "turns", "metered", "new_input",
                           "cache_reads", "output", "review_seconds", "regressions"), 0)
    for row in rows:
        run = row[arm]
        result = outcome(run, now)
        stats[result] += 1
        stats["review_seconds"] += count(run["review_seconds"])
        stats["regressions"] += count(run["regressions"])
        turns = run["turns"]
        require(isinstance(turns, list) and (turns or result in ("skipped", "cancelled", "failed")))
        for usage in turns:
            stats["turns"] += 1
            if usage is None:
                continue
            require(isinstance(usage, list) and len(usage) == 3)
            stats["metered"] += 1
            for key, n in zip(("new_input", "cache_reads", "output"), usage):
                stats[key] += count(n)
    complete = (stats["turns"] == stats["metered"] and not stats["pending"]
                and not stats["unknown"] and stats["durable"])
    stats["durable_per_100"] = stats["durable"]*100/len(rows) if rows else None
    total = stats["new_input"] + stats["output"]
    stats["uncached_per_durable"] = total/stats["durable"] if complete else None
    return stats


def fixes(rows, now):
    for row in rows:
        fields(row, "kind host id incidents matched stable preview")
    prior, new = (repairs(rows, arm, now) for arm in ("stable", "preview"))
    savings = halved = None
    if prior["uncached_per_durable"] and new["uncached_per_durable"] is not None:
        # Compare exact totals per durable fix before rounding the display.
        before = (prior["new_input"] + prior["output"]) * new["durable"]
        after = (new["new_input"] + new["output"]) * prior["durable"]
        savings, halved = (before-after)/before, 2*after <= before
    return dict(eligible=len(rows), stable=prior, preview=new, token_savings=savings,
                halved_tokens=halved)


def score(rows, now):
    seen = set()
    groups = {host: dict(tracking=[], fix=[], incidents=0) for host in HOSTS}
    installs = []
    for row in rows:
        kind, host, case = row["kind"], row["host"], row["id"]
        require(host in HOSTS and re.fullmatch("[a-z0-9-]{1,64}", case))
        key = (kind, None if kind == "install" else host, case)
        require(key not in seen)
        seen.add(key)
        groups[host]["incidents"] += count(row["incidents"])
        if kind == "install":
            installs.append(row)
        else:
            require(kind in ("tracking", "fix") and row["matched"] is True)
            groups[host][kind].append(row)
    results = {"onboarding": onboarding(installs)}
    for host, batch in groups.items():
        results[host] = dict(incidents=batch["incidents"], tracking=tracking(batch["tracking"]),
                             fixes=fixes(batch["fix"], now))
    return results


def unique(pairs):
    obj = dict(pairs)
    require(len(obj) == len(pairs))
    return obj


if __name__ == "__main__":
    try:
        data = score((json.loads(line, object_pairs_hook=unique) for line in sys.stdin),
                     int(time.time()))
    except (KeyError, TypeError, ValueError, RecursionError):
        print("Invalid beta records. Check the fields, matches and unique IDs in BETA.md.", file=sys.stderr)
        sys.exit(2)
    print(json.dumps(data, indent=2))
