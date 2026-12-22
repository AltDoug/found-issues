"""Stage an allowlisted preview for a *disposable* local plugin profile."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import shutil
import tempfile

ROOT = Path(__file__).resolve().parent
HOSTS = {"claude": ("claude", "inbox"), "codex": ("codex", "fi"),
         "agy": ("antigravity", "found-issues")}


MARKET = "found-issues-local"
VERSION = "4.0.0-alpha.3"


def catalog(host, root):
    if host == "agy":
        return root / "found-issues"
    plugin = {"name": "found-issues", "source": "./plugins/found-issues"}
    data = {"name": MARKET, "plugins": [plugin]}
    if host == "claude":
        path = root / ".claude-plugin/marketplace.json"
        data["owner"] = {"name": "Found Issues"}
        plugin["description"] = "Track a bug locally."
    else:
        path = root / ".agents/plugins/marketplace.json"
        data["interface"] = {"displayName": "Found Issues Local"}
        plugin.update(source={"source": "local", "path": "./plugins/found-issues"},
                      policy={"installation": "AVAILABLE", "authentication": "ON_INSTALL"},
                      category="Productivity")
    path.parent.mkdir(parents=True)
    path.write_text(json.dumps(data), encoding="utf-8")
    (root / "plugins").mkdir()
    return root / "plugins/found-issues"


def hooks(host):
    """Only the bundled manifest registers handlers. Never write user hooks."""
    if host == "agy":
        command = {"type": "command", "command": "./bin/found-issues hook", "timeout": 3}
        return "hooks.json", {"found-issues": {
            "SessionStart": [command],
            "PostToolUse": [{"matcher": "^(read_file|write_file|edit_file)$", "hooks": [command]}],
            "PreInvocation": [command],
        }}
    base = "PLUGIN_ROOT" if host == "codex" else "CLAUDE_PLUGIN_ROOT"
    command = {"type": "command", "command": f'"${{{base}}}/bin/found-issues" hook',
               "timeout": 3}
    matcher = "^apply_patch$" if host == "codex" else "^(Read|Edit|Write|MultiEdit)$"
    return "hooks/hooks.json", {"hooks": {
        "SessionStart": [{"hooks": [command]}],
        "PostToolUse": [{"matcher": matcher, "hooks": [command]}],
    }}


def contains_build_root(payload, root):
    if root == root.parent or bytes(root) not in payload:
        return False
    if len(root.parts) > 2:
        return True
    # Top-level mounts such as /src and /build also occur in compiler metadata.
    if root.name == "src":
        # Both Rust filenames and the linker's /checkout/src/llvm-project/llvm
        # contain an interior /src. Keep the first component in /src/src/...
        payload = re.sub(rb"(/\w[\w.-]*)/src(?=/)", rb"\1", payload)
        payload = re.sub(rb"\breader/src(?=/[\w./-]+\.rs)", b"reader", payload)
    return re.search(re.escape(bytes(root)) + rb"(?![\w.-])", payload) is not None


def stage(host, binary, approved, destination):
    kind, entry = HOSTS[host]
    payload = binary.read_bytes()
    if not payload or hashlib.sha256(payload).hexdigest() != approved:
        raise ValueError("binary mismatch, refusing to stage")
    paths = (b"/Users/", b"/home/", b"/.t3/worktrees/", b"/private/var/folders/")
    roots = (ROOT, ROOT.parent, Path.home().resolve())
    if any(path in payload for path in paths) or any(contains_build_root(payload, p) for p in roots):
        raise ValueError("private build path in executable, rebuild with bash v4/build.bash")
    if destination.exists() or destination.is_symlink():
        raise ValueError("choose a new directory in a disposable profile")
    manifest = {"name": "found-issues", "version": VERSION,
                "description": "Track evidence in Markdown and prepare one fix for review.",
                "license": "MIT", "author": {"name": "AltDoug"}}
    if host == "agy":
        manifest.update(author="AltDoug", displayName="Found Issues", logo="assets/icon.png")
    if host == "codex":
        manifest.update(skills="./skills", hooks="./hooks/hooks.json")
    hook_file, spec = hooks(host)
    skill = (ROOT / "skill.md").read_text(encoding="utf-8").replace("@ENTRY@", entry)
    with tempfile.TemporaryDirectory(dir=destination.parent) as scratch:
        package = Path(scratch) / "found-issues"
        for name, text in ((f".{kind}-plugin/plugin.json", json.dumps(manifest, indent=2) + "\n"),
                           (hook_file, json.dumps(spec, indent=2) + "\n"),
                           (f"skills/{entry}/SKILL.md", skill)):
            path = package / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text, encoding="utf-8")
        (package / "LICENSE").write_bytes((ROOT.parent / "LICENSE").read_bytes() + b"\n"
                                          + (ROOT / "THIRD-PARTY.md").read_bytes())
        for source, dest in (("v4/help.md", "README.md"),
                             ("assets/brand/logo-icon-512.png", "assets/icon.png")):
            path = package / dest
            path.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(ROOT.parent / source, path)
        exe = package / "bin/found-issues"
        exe.parent.mkdir()
        exe.write_bytes(payload)
        exe.chmod(0o755)
        package.rename(destination)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("host", choices=HOSTS)
    parser.add_argument("binary", type=Path)
    parser.add_argument("sha256", help="expected SHA-256 from the trusted build")
    parser.add_argument("destination", type=Path, help="new folder under the temporary profile")
    args = parser.parse_args()
    try:
        stage(args.host, args.binary, args.sha256, args.destination)
    except (ValueError, OSError) as error:
        parser.error(str(error))
