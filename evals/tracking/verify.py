"""Execute only deterministic, in-tree corpus programs. Never run model output."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

import corpus


def verify(holdout=False):
    rows = corpus.cases(holdout=holdout)
    commands = {'py': [sys.executable, '-I', '-B'], 'rb': ['ruby', '--disable-gems'],
                'sh': ['sh']}
    with tempfile.TemporaryDirectory() as directory:
        root = Path(directory)
        for row in rows:
            file = root / row['path']
            file.parent.mkdir(parents=True, exist_ok=True)
            with file.open('x', encoding='utf-8') as f:
                f.write(row['source'])
            result = subprocess.run([*commands[file.suffix[1:]], str(file)], cwd=root,
                                    env=dict(PATH=os.environ['PATH'], HOME=str(root), LC_ALL='C'),
                                    stdin=subprocess.DEVNULL, capture_output=True,
                                    check=True, timeout=5)
            if result.stderr or result.stdout != f"{row['observed']}\n".encode():
                raise ValueError(f"output mismatch for {row['id']}")
    challenge = json.dumps(rows, sort_keys=True).encode()
    print(f'{len(rows)} programs matched, sha256 {hashlib.sha256(challenge).hexdigest()}')


if __name__ == '__main__':
    verify()
    verify(holdout=True)
