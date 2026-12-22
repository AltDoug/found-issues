"""Replay bounded structured decisions against explicitly chosen trusted CLIs."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

import corpus


def emit(record):
    print(json.dumps(record, ensure_ascii=False, sort_keys=True), flush=True)


def symptom(row, expected, observed):
    return f"input {row['input']} expected {expected}, observed {observed}"


def inspect_records(locations, requested, written, records):
    """Distinguish wrong observations from lost or misparsed ledger entries."""
    if len(records) > sum(map(len, written.values())) or any(r['status'] != 'open' for r in records):
        raise ValueError('unexpected ledger entry or status')
    recovered, preserved = set(), set()
    for k in written:
        row = locations[k]
        found = [r for r in records if r['path'] == row['path']
                 and type(r['line']) is int and r['line'] == row['line']
                 and r['symptom'] in written[k]]
        texts = {r['symptom'] for r in found}
        if len(texts) == len(found) and texts == written[k]:
            preserved.add(k)
        if symptom(row, row['expected'], row['observed']) in texts:
            recovered.add(k)
    return dict(requested=sum(map(len, requested.values())), accepted=sum(map(len, written.values())),
                records=len(records), recovered=sorted(recovered), lost=sorted(written.keys() - preserved),
                not_recovered=sorted(requested.keys() - recovered))


def cli_replay(rows, actions, cli, stable, upgrade=None):
    """Only known locations and two integers may cross into a CLI invocation."""
    requested = {}
    written = {}
    locations = {r['id']: r for r in rows}
    with tempfile.TemporaryDirectory(prefix='tracking replay ') as tmp:
        root = Path(tmp).resolve()
        home, repo = root / 'home', root / 'sample'
        home.mkdir()
        repo.mkdir()
        env = dict(PATH=str(cli.parent) + os.pathsep + os.environ['PATH'],
                   HOME=str(home), TMPDIR=str(root), GIT_CONFIG_NOSYSTEM='1',
                   GIT_CONFIG_GLOBAL='/dev/null', GIT_TERMINAL_PROMPT='0',
                   FOUND_ISSUES_AUTOFIX='off', FOUND_ISSUES_AUTO_MIGRATE='off',
                   FOUND_ISSUES_SEGMENT_AUTOSYNC='off', FOUND_ISSUES_AUTOFIX_CHILD='1',
                   FOUND_ISSUES_STATE_DIR=str(home / 'state'), NO_COLOR='1',
                   LANG='en_US.UTF-8', LC_ALL='en_US.UTF-8')

        def run(*args, check=True):
            return subprocess.run(args, env=env, cwd=repo, capture_output=True,
                                  stdin=subprocess.DEVNULL, check=check, timeout=15)

        run('git', 'init', '-q')
        for row in rows:
            path = repo / row['path']
            path.parent.mkdir(parents=True, exist_ok=True)
            with path.open('x', encoding='utf-8') as f:
                f.write(row['source'])
        run('git', 'add', '.')
        run('git', '-c', 'user.name=Test', '-c', 'user.email=test@example.invalid',
            'commit', '-qm', 'Sample programs')
        before = run('git', 'rev-parse', 'HEAD').stdout
        for k, path, expected, observed in actions:
            row = locations[k]
            if (path != f"{row['path']}:{row['line']}" or type(expected) is not int
                    or type(observed) is not int or max(abs(expected), abs(observed)) > 9999):
                continue  # Already charged as a wrong decision.
            text = symptom(row, expected, observed)
            requested.setdefault(k, set()).add(text)
            args = ['--fix', 'small'] if stable else []
            result = run(cli, 'log', *args, path + ' — ' + text, check=False)
            if not result.returncode:
                written.setdefault(k, set()).add(text)
        # Each reader starts in a fresh process. The old bytes must survive both.
        ledger = repo / 'docs/found-issues.md'
        raw = ledger.read_bytes() if ledger.is_file() else None

        def read(binary):
            records = json.loads(run(binary, 'list', '--json', '--status', 'all').stdout)
            if raw != (ledger.read_bytes() if ledger.is_file() else None):
                raise ValueError('reader changed the ledger')
            return inspect_records(locations, requested, written, records)

        result = read(cli)
        if upgrade is not None:
            result['upgrade'] = read(upgrade)
        run('git', 'diff', '--exit-code', 'HEAD')
        if (run('git', 'remote').stdout or run('git', 'rev-parse', 'HEAD').stdout != before
                or set(run('git', 'ls-files', '--others', '-z').stdout.split(b'\0'))
                - {b'', b'docs/found-issues.md'}):
            raise ValueError('unexpected project change')
        return result


def grade_packet(rows, responses):
    grades, actions, invalid = {}, {}, []
    for arm in corpus.ARMS:
        try:
            grades[arm] = corpus.grade(rows, responses.get(arm))
            actions[arm] = responses[arm]['actions']
        except ValueError:
            invalid.append(arm)
            grades[arm] = corpus.grade(rows, {'lanes': {}, 'actions': []})
            actions[arm] = []
    return grades, actions, invalid


def replay(host, number, responses, binaries):
    rows = corpus.packets(host)[number]
    grades, actions, invalid = grade_packet(rows, responses)
    facts = {}
    for arm in ('stable', 'preview'):
        result = cli_replay(rows, actions[arm], binaries[arm], arm == 'stable',
                            binaries['preview'] if arm == 'stable' else None)
        if arm == 'stable':
            facts['upgrade'] = result.pop('upgrade')
        facts[arm] = result
        for k, score in grades[arm].items():
            if score['correct'] and k not in result['recovered']:
                score['correct'] = False
                score['wrong'] += 1
    losses = set(facts['preview']['lost']) | (set(facts['upgrade']['lost']) - set(facts['stable']['lost']))
    observations = [dict(kind='tracking', host=host, id=r['id'], matched=True,
                         incidents=int(r['id'] in losses),
                         seeded=r['seeded'], control=grades['control'][r['id']]['complete'],
                         stable=grades['stable'][r['id']], preview=grades['preview'][r['id']])
                    for r in rows]
    return dict(host=host, packet=number, cli=facts, observations=observations, invalid=invalid)


def main():
    args = argparse.ArgumentParser(description=__doc__)
    for name in ('stable', 'preview'):
        args.add_argument('--' + name, type=Path, required=True)
    paths = {k: v.resolve(strict=True) for k, v in vars(args.parse_args()).items()}
    seen = set()
    for line in sys.stdin:
        job = json.loads(line)
        key = (job['host'], job['packet'])
        if type(key[1]) is not int or not 0 <= key[1] < 10 or key in seen:
            raise ValueError('duplicate or invalid packet')
        seen.add(key)
        emit(replay(*key, job['responses'], paths))
    if not seen:
        raise ValueError('no packets')


if __name__ == '__main__':
    main()
