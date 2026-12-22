"""Small shared process boundary for the opt-in, source-only repair pilot."""
import hashlib
import json
import os
from pathlib import Path
import shutil
import signal
import subprocess
import tempfile
import time


# Agent hosts and terminals export these. They cannot change what the pilot reads.
HARMLESS_GIT = frozenset(("GIT_EDITOR", "GIT_PAGER", "GIT_TERMINAL_PROMPT", "GIT_CONFIG_NOSYSTEM"))


def digest(data):
    return hashlib.sha256(data).hexdigest()


def encode(value):
    return json.dumps(value, ensure_ascii=False, allow_nan=False, sort_keys=True).encode()


def decode(data):
    def unique(pairs):
        if len(dict(pairs)) != len(pairs):
            raise ValueError("duplicate fields")
        return dict(pairs)
    return json.loads(data, object_pairs_hook=unique)


def executable(name):
    value = shutil.which(name)
    if not value or not Path(value).is_absolute():
        raise ValueError(f"need an absolute, installed {name} executable")
    invoked = Path(value).parent.resolve(strict=True) / Path(value).name
    path = invoked.resolve(strict=True)
    if (invoked.is_relative_to(Path.cwd()) or path.is_relative_to(Path.cwd())
            or not path.is_file() or path.stat().st_mode & 0o022):
        raise ValueError("use a trusted executable outside the project")
    # Multi-call binaries such as OrbStack choose their tool by argv[0].
    return str(invoked)


def paths():
    return os.pathsep.join(str(p) for p in map(Path, os.environ["PATH"].split(os.pathsep))
                           if p.is_absolute() and not p.resolve().is_relative_to(Path.cwd()))


class NotLaunched(ValueError):
    """No model request was sent. There is no ambiguous call to account for."""


def check_stop(stop, *, before_launch=False):
    if stop and os.path.lexists(stop):
        if before_launch:
            raise NotLaunched("stopped by request")
        raise ValueError("stopped by request")


def invoke(args, *, cwd, env, data=b"", stop=None, seconds=15, limit=2**20, label="command"):
    """Never print provider output, environment or diagnostics on an error."""
    check_stop(stop, before_launch=True)
    deadline = time.monotonic() + seconds
    with tempfile.TemporaryFile() as src, tempfile.TemporaryFile() as out:
        src.write(data)
        src.seek(0)
        check_stop(stop, before_launch=True)
        try:
            proc = subprocess.Popen(args, cwd=cwd, env=env, stdin=src, stdout=out,
                                    stderr=subprocess.DEVNULL, start_new_session=True)
        except (OSError, ValueError):
            # Limit this to process creation. Never refund an error after exec.
            raise NotLaunched(f"{label} could not start") from None
        try:
            while proc.poll() is None:
                check_stop(stop)
                remaining = deadline - time.monotonic()
                if remaining <= 0 or os.fstat(out.fileno()).st_size > limit:
                    raise ValueError(f"{label} exceeded its time or output limit")
                try:
                    proc.wait(timeout=min(remaining, 0.2))
                except subprocess.TimeoutExpired:
                    continue
            check_stop(stop)
            if time.monotonic() > deadline:
                raise ValueError(f"{label} exceeded its deadline")
        finally:
            # The launcher can exit before its helper, even on a normal
            # return. End the private group before accepting any output.
            try:
                os.killpg(proc.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            proc.wait(timeout=5)
        out.seek(0)
        value = out.read(limit + 1)
        if proc.returncode or len(value) > limit:
            raise ValueError(f"{label} failed or exceeded its output limit")
        return value
