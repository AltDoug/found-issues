"""Fixed container entry point. No host mounts, credentials or network."""
import base64
import json
import os
from pathlib import Path
import subprocess
import sys


def main():
    if sys.platform != "linux" or os.getuid() != 1000 or Path.cwd() != Path("/tmp") or not Path("/.dockerenv").exists():
        raise SystemExit("Use the local pilot launcher.")
    os.umask(0o077)
    req = json.load(sys.stdin)
    spec = req["spec"]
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
    test = spec["test"]
    suite = ["bats", "--tap"] if test.endswith(".bats") else ["python3", "-B", "-m", "unittest", "-v"]
    answer = json.loads(run(*args, "--", *suite, test))
    print(json.dumps({k: answer[k] for k in ("status", "before", "after", "verified", "attempts", "reason", "guard")
                      if k in answer}))


if __name__ == "__main__":
    main()
