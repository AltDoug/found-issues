"""Package one trusted native preview as three local plugin catalogs."""
import argparse
import gzip
import hashlib
import os
from pathlib import Path
import subprocess
import tarfile
import tempfile

from package import HOSTS, MARKET, VERSION, catalog, stage

NAME = "found-issues@" + MARKET
INSTALL = {
    "claude": ('claude plugin marketplace add "$bundle" &&\n'
               f"claude plugin install {NAME}", "/found-issues:inbox", f"claude plugin uninstall {NAME}"),
    "codex": ('codex plugin marketplace add "$bundle" &&\n'
              f"codex plugin add {NAME}", "$fi", f"codex plugin remove {NAME}"),
    "agy": ('agy plugin install "$bundle/found-issues"', "/found-issues", "agy plugin uninstall found-issues"),
}


def guide(host):
    install, entry, remove = INSTALL[host]
    plugin = "found-issues" if host == "agy" else "plugins/found-issues"
    title = {"claude": "Claude Code", "codex": "Codex", "agy": "Gemini via Antigravity"}[host]
    cleanup = ""
    preflight = ""
    if host != "agy":
        preflight = f"Check `{host} plugin marketplace list` first. If `{MARKET}` exists, use a fresh profile. "
        cleanup = (f"If you added `{MARKET}` for this test, confirm the path with "
                   f"`{host} plugin marketplace list`. Only for this dedicated test catalog, "
                   f"run `{host} plugin marketplace remove {MARKET}` and check the list again. ")
    extra = ("Check /hooks in a fresh session. You decide which bundled hooks to trust. "
             "The explicit command works without hooks. " if host == "codex" else "")
    return f"""# Found Issues {VERSION} for {title}

Use a disposable project and a separate test account or profile. This
preview never starts paid jobs or merges. Existing 3.x workers can still
act independently. Keep this directory in place while testing.

## Try the CLI first

After verifying the archive against a trusted checksum, open a shell
in this extracted directory. Git is needed to record issues. No Rust,
package manager, model, GitHub account or PATH change is needed.

~~~sh
bundle="$(pwd -P)"
fi_cli="$bundle/{plugin}/bin/found-issues"
"$fi_cli" --version
demo="$(mktemp -d "${{TMPDIR:-/tmp}}/found-issues-demo.XXXXXXXX")" && (
  set -eu
  cd "$demo"
  git init -q
  printf '%s\\n' 'def rows(text): return text.split("\\n")[:-1]' > reader.py
  "$fi_cli" doctor
  "$fi_cli" log 'reader.py:1 — expected two rows without a final LF, got one'
  "$fi_cli" list --path reader.py
  printf 'Demo folder: %s\\n' "$(pwd -P)"
)
~~~

Expect one open issue. Keep the printed folder path for a fresh session.
Use the CLI alone or try the optional plugin. In a checkout used by 3.x,
run "$fi_cli" upgrade to check for earlier jobs before requesting a patch.

## Add one plugin

With your test profile active, run these commands from the same shell.
{preflight}Stop if the host reports a conflict or an error.

~~~sh
{install}
~~~

In the same shell, run `cd "$demo"`. Open a fresh {title} session there.
The conversation uses your host's allowance. {extra}Use `{entry}` and ask
“What’s still open in reader.py?” Expect the one issue from the CLI.
The sample file is uncommitted, so it is ineligible for automatic edits.
Read [{plugin}/README.md]({plugin}/README.md) before asking for a patch.

## Remove it

From the same test profile, run `{remove}`. Check `{host} plugin list`
to confirm removal. {cleanup}Keep the project and its Markdown.
Run `"$fi_cli" list --path reader.py` in the demo to confirm the issue
survived. Then you can remove the extracted folder. Host caches may
remain. Use a fresh test profile to repeat the trial. Do not switch an
active 3.x installation without checking its existing jobs and merge
permissions.
"""


def architecture(data):
    if data[:8] == b"\xcf\xfa\xed\xfe\x0c\0\0\x01":
        return "darwin-arm64"
    if data[:6] == b"\x7fELF\x02\x01" and data[18:20] == b"\x3e\0":
        return "linux-x86_64"
    raise ValueError("unsupported binary, expected Apple silicon or x86-64 Linux")


def target(binary, approved):
    # Never run a candidate until its bytes match the trusted build.
    data = binary.read_bytes()
    if hashlib.sha256(data).hexdigest() != approved:
        raise ValueError("binary mismatch")
    platform = architecture(data)
    # A concurrent rebuild can replace the source after the digest check.
    with tempfile.TemporaryDirectory() as private:
        verified = Path(private) / "found-issues"
        verified.write_bytes(data)
        verified.chmod(0o700)
        check = subprocess.run([verified.resolve(), "--version"], capture_output=True, timeout=8)
    if check.returncode or check.stderr or check.stdout != f"found-issues {VERSION}\n".encode():
        raise ValueError("wrong CLI version")
    return platform


def archive(folder, dest):
    with dest.open("xb") as raw, gzip.GzipFile(filename="", fileobj=raw, mode="wb",
                                                mtime=0, compresslevel=9) as zipped:
        with tarfile.open(fileobj=zipped, mode="w", format=tarfile.USTAR_FORMAT) as tar:
            for path in sorted(folder.rglob("*")):
                if path.is_symlink():
                    raise ValueError("unexpected link in bundle")
                if path.is_dir():
                    continue
                entry = tarfile.TarInfo(path.relative_to(folder.parent).as_posix())
                entry.size = path.stat().st_size
                entry.mode = 0o755 if path.name == "found-issues" else 0o644
                with path.open("rb") as stream:
                    tar.addfile(entry, stream)


def bundle(host, binary, approved, platform, directory, ready):
    base = f"found-issues-{VERSION}-{host}-{platform}"
    folder = directory / base
    folder.mkdir()
    stage(host, binary, approved, catalog(host, folder))
    (folder / "INSTALL.md").write_text(guide(host), encoding="utf-8")
    dest = ready / (base + ".tar.gz")
    archive(folder, dest)
    return dest


def distribute(binary, approved, output):
    if output.exists() or output.is_symlink():
        raise ValueError("choose a new directory")
    platform = target(binary, approved)
    with tempfile.TemporaryDirectory(dir=output.parent) as tmp:
        ready = Path(tmp) / "ready"
        ready.mkdir()
        sums = []
        for host in HOSTS:
            dest = bundle(host, binary, approved, platform, Path(tmp), ready)
            sums.append(f"{hashlib.sha256(dest.read_bytes()).hexdigest()}  {dest.name}\n")
        (ready / "SHA256SUMS").write_text("".join(sorted(sums)), encoding="ascii")
        # Reserve the name exclusively, even when a second build races us.
        # Publish the checksum file last, only after all archives exist.
        output.mkdir(mode=0o700)
        for path in sorted(ready.glob("*.tar.gz")) + [ready / "SHA256SUMS"]:
            os.link(path, output / path.name)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("sha256", help="expected SHA-256 from the trusted build")
    parser.add_argument("output", type=Path, help="new output directory")
    args = parser.parse_args()
    try:
        distribute(args.binary, args.sha256, args.output)
    except (OSError, ValueError, subprocess.TimeoutExpired) as error:
        parser.error(str(error))
