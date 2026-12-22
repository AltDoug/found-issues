"""Fixed container entry point. No host mounts, credentials or network."""
import base64
import hashlib
import json
import os
from pathlib import Path
import select
import signal
import subprocess
import sys
import time


def project_files(repo, spec, files):
    """A supervised proof receives one file, two trusted tests and a single ledger row."""
    expected = {spec["issue"]["path"], spec["test"], spec["guard"], "docs/found-issues.md"}
    projection = dict(files=files, source_executable=spec["source_executable"])
    data = json.dumps(projection, ensure_ascii=False, allow_nan=False, sort_keys=True).encode()
    if (type(spec["source_executable"]) is not bool or len(expected) != 4 or set(files) != expected or
            hashlib.sha256(data).hexdigest() != spec["tree"]):
        raise ValueError("proof inputs changed")
    for name, text in files.items():
        path = Path(name)
        if path.is_absolute() or str(path) != name or any(p.startswith(".") for p in path.parts):
            raise ValueError("invalid proof filename")
        dest = repo / path
        dest.parent.mkdir(parents=True, exist_ok=True)
        with dest.open("xb") as stream:
            stream.write(text.encode())
        if name == spec["issue"]["path"] and spec["source_executable"]:
            dest.chmod(0o700)


def capture(command, cwd, *, seconds=40, limit=2**19):
    """Return (exit code, output), or (None, reason) after a deadline or too much output."""
    proc = subprocess.Popen(command, cwd=cwd, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                            stderr=subprocess.STDOUT, bufsize=0, start_new_session=True)
    deadline, data = time.monotonic() + seconds, bytearray()
    try:
        while True:
            left = deadline - time.monotonic()
            if left <= 0 or not select.select([proc.stdout], [], [], left)[0]:
                return None, f"The visible tests did not finish within {seconds} seconds."
            more = os.read(proc.stdout.fileno(), 65536)
            if not more:
                return proc.wait(timeout=max(1, left)), bytes(data)
            data.extend(more)
            if len(data) > limit:
                return None, "The visible tests printed more than 512 KiB."
    except subprocess.TimeoutExpired:
        return None, f"The visible tests did not finish within {seconds} seconds."
    finally:
        try:
            os.killpg(proc.pid, signal.SIGKILL)
        except (ProcessLookupError, PermissionError):
            pass
        proc.wait()
        proc.stdout.close()


def observe(root, spec, files, suite, edit):
    """Run the visible test beside the source only. An edit could print any other file it can reach."""
    source, test = spec["issue"]["path"], spec["test"]
    if set(files) != {source, test}:
        raise ValueError("output needs the source and visible test only")
    shown = dict(files)
    if edit is not None:
        shown[source] = shown[source].replace(edit["old"], edit["new"], 1)
    root.mkdir()
    for name, text in shown.items():
        path = root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(text.encode())
        if name == source and spec["source_executable"]:
            path.chmod(0o700)
    code, data = capture([*suite, test], root)
    if code is None:
        return data
    if not code:
        return None
    text = data.decode(errors="replace").replace(str(root), ".")
    if suite[0] == "bats":
        # Keep failed cases and their diagnostics. Passing cases are noise.
        kept, failed = [], False
        for line in text.splitlines():
            failed = line.startswith("not ok ") or (failed and line.startswith("#"))
            if failed:
                kept.append(line)
        text = "\n".join(kept)
    else:
        text = text[max(0, text.find("=" * 70)):]
    return text[-16384:]


def main():
    if sys.platform != "linux" or os.getuid() != 1000 or Path.cwd() != Path("/tmp") or not Path("/.dockerenv").exists():
        raise SystemExit("Use the local pilot launcher.")
    os.umask(0o077)
    req = json.load(sys.stdin)
    spec = req["spec"]
    suite = ["bats", "--tap"] if spec["test"].endswith(".bats") else ["python3", "-B", "-m", "unittest", "-v"]
    if req.get("observe"):
        # A separate container. The guard and ledger were never here.
        Path.home().mkdir()
        print(json.dumps(dict(output=observe(Path("/tmp/visible"), spec, req["files"], suite, req["edit"]))))
        return
    root = Path("/tmp/proof")
    root.mkdir()
    Path.home().mkdir()
    native = root / "found-issues"
    native.write_bytes(base64.b64decode(req["runner"], validate=True))
    native.chmod(0o700)
    repo = root / "checkout"
    repo.mkdir()

    def run(*args, data=b""):
        return subprocess.run(args, cwd=repo, check=True, capture_output=True,
                              timeout=140, input=data).stdout

    if run(native, "--version").decode() != spec["version"]:
        raise ValueError("runner versions differ")
    run("git", "init", "-q", "--object-format=sha1")
    if "files" in req:
        project_files(repo, spec, req["files"])
        run("git", "add", "--force", "--", ".")
    else:
        run("git", "index-pack", "--strict", "--stdin", data=base64.b64decode(req["pack"], validate=True))
        run("git", "read-tree", spec["tree"])
        if run("git", "write-tree").decode().strip() != spec["tree"]:
            raise ValueError("snapshot is incomplete")
        run("git", "checkout-index", "--all")
    run("git", "-c", "user.name=Local check", "-c", "user.email=test@example.invalid",
        "commit", "-qm", "Local proof")
    review = json.loads(run(native, "review", str(spec["issue"]["line_no"])))
    if review.get("issue") != spec["issue"] or not review.get("ticket"):
        raise ValueError("issue changed")
    args = [native, "fix", review["ticket"], "--case", spec["case"], "--expect", spec["expect"],
            "--scratch", root, "--timeout", "40"]
    if spec["guard"]:
        args.extend(["--guard", spec["guard"]])
    if req["edit"] is not None:
        proposal = root / "proposal.json"
        proposal.write_text(json.dumps(req["edit"]))
        args.extend(["--edit", proposal])
    answer = json.loads(run(*args, "--", *suite, spec["test"]))
    result = {k: answer[k] for k in ("status", "before", "after", "verified", "attempts", "reason", "guard")
              if k in answer}
    # Say nothing extra when only the guard failed. It has to stay independent.
    result["visible_failed"] = req["edit"] is not None and (
        answer["status"] != "checks_passed" and answer.get("attempts") == 1
        and (answer.get("after") or {}).get("failed") != 0)
    # The native CLI refuses a scattered or distant change before it runs a test.
    result["out_of_scope"] = answer.get("attempts") == 0 and "contiguous" in answer.get("reason", "")
    print(json.dumps(result))


if __name__ == "__main__":
    main()
