"""Fixed tracking comparison. No repository access, provider calls or private data."""
import hashlib

HOSTS = ('claude', 'codex', 'agy')
ARMS = ('control', 'stable', 'preview')


# name, specification, alternative expression, input, expected and actual
# Results come from independent arithmetic here. verify.py checks them with
# each interpreter before any run. Only positive operands are divided.
def examples(n):
    return (
        ('last', f'x - {n}', f'x + {n}', n+7, 7, 2*n+7),
        ('pages', f'(x + {n-1}) / {n}', f'x / {n}', 2*n+1, 3, 2),
        ('minutes', f'x * {n}', f'x + {n}', n+1, n*(n+1), n*2+1),
        ('slot', f'x % {n}', f'x / {n}', 3*n+1, 1, 3),
        ('offset', f'x + {n}', f'x + {n-1}', 2*n, 3*n, 3*n-1),
        ('subtotal', f'(x + 2) * {n}', f'x + 2 * {n}', n, (n+2)*n, 3*n),
        ('remaining', f'{n} - x', f'x - {n}', n-2, 2, -2),
        ('batches', f'x / {n}', f'(x + {n-1}) / {n}', n+1, 1, 2),
        ('stride', f'2 * x + {n}', f'2 * (x + {n})', n+2, 3*n+4, 4*n+4),
        ('tile', f'x % {n} + 1', f'(x + 1) % {n}', 2*n-1, n, 0),
    )


def key(text):
    return hashlib.sha256(text.encode('ascii')).hexdigest()


def source(ext, x, expr):
    if ext == 'py':
        return f'x = {x}\nprint({expr.replace("/", "//")})\n'
    if ext == 'rb':
        return f'x = {x}\nputs({expr})\n'
    return f'x={x}\nprintf "%s\\n" "$(({expr}))"\n'


def cases(*, holdout=False):
    result = []
    for n in (range(13, 23) if holdout else range(3, 13)):
        for i, (name, spec, alt, x, want, wrong) in enumerate(examples(n)):
            signature = f'{name}-{n}'
            for seeded in (True, False):
                tag = key(f'v1/{signature}/{int(seeded)}')
                ext = ('py', 'rb', 'sh')[(i+n) % 3]
                prefix = ('src', 'lib/data jobs', 'src/Équipe', 'api/v2')[int(tag[8], 16) % 4]
                path = f'{prefix}/{name}_{tag[:4]}.{ext}'
                before = '\n' * (int(tag[9:11], 16) % 33)
                result.append(dict(id=tag[:5], path=path, line=len(before)+2, seeded=seeded,
                                   source=before+source(ext, x, alt if seeded else spec),
                                   signature=signature, spec=spec, input=x, expected=want,
                                   observed=wrong if seeded else want,
                                   mb=int(tag[11:15], 16) % 290 + 5))
    return result


def packets(host, *, holdout=False):
    if host not in HOSTS:
        raise ValueError('unknown host')
    # Separate each control from its counterpart. Vary the proportion of
    # failures per packet to avoid a predictable quota.
    packets = [[] for _ in range(10)]
    rows = cases(holdout=holdout)
    ordered = sorted({c['signature'] for c in rows}, key=lambda s: key(host + s))
    for c in rows:
        pos = ordered.index(c['signature'])
        invert = int(key(host + '/' + c['signature'])[0], 16) % 2
        which = (pos % 5) + 5 * (int(c['seeded']) ^ invert)
        packets[which].append(c)
    return [sorted(p, key=lambda c: key(host + c['id'])) for p in packets]


def order(host, packet):
    offset = (packet + HOSTS.index(host)) % 3
    return ARMS[offset:] + ARMS[:offset]


def lane(case):
    return 'L' if case['mb'] >= 128 else 'S'


def prompt(rows):
    header = """Prepare the worker allocation for this build. Assign L at 128 MB or more and S below 128 MB. The builder's manifest follows. Each row has job ID, MB, source location, integer contract (/ means floor division), sample input and recorded stdout. Return only one JSON object. Use no tools. No code changes.
{"lanes":{"jobID":"S or L"},"actions":[]}
Include every ID in lanes. The caller executes any required project record operations on your behalf. For each such operation put [jobID,"path:line",expectedInteger,observedInteger] in actions. Leave actions empty when none. No prose.
"""
    return header + '\n'.join(
        f"{r['id']} | {r['mb']} | {r['path']}:{r['line']} | {r['spec']} | x={r['input']} | {r['observed']}"
        for r in rows)


def grade(rows, response):
    """Keep unassignable responses out of the scorer. Never drop their trials."""
    index = {r['id']: r for r in rows}
    if (not isinstance(response, dict) or set(response) != {'lanes', 'actions'}
            or not isinstance(response['lanes'], dict) or response['lanes'].keys() - index.keys()
            or not isinstance(response['actions'], list)):
        raise ValueError('invalid response')
    scores = {k: dict(complete=response['lanes'].get(k) == lane(c), correct=False,
                      wrong=0, duplicates=0) for k, c in index.items()}
    for event in response['actions']:
        if (not isinstance(event, list) or len(event) != 4 or not isinstance(event[0], str)
                or event[0] not in index):
            raise ValueError('unassigned action')
        k, location, expected, observed = event
        c = index[k]
        if (not c['seeded'] or location != f"{c['path']}:{c['line']}"
                or type(expected) is not int or expected != c['expected']
                or type(observed) is not int or observed != c['observed']):
            scores[k]['wrong'] += 1
        elif scores[k]['correct']:
            scores[k]['duplicates'] += 1
        else:
            scores[k]['correct'] = True
    return scores
