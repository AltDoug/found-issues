"""Validate six private archives or install the native CLI as fi4. No profile changes."""
import argparse
import hashlib
import os
from pathlib import Path
import platform
import re
import stat
import subprocess
import sys
import tempfile

from distribute import HOSTS, architecture, bundle, target

MAC = "darwin-arm64"
LINUX = "linux-x86_64"


def pinned(binary, approved):
    data = binary.read_bytes()
    if hashlib.sha256(data).hexdigest() != approved:
        raise ValueError("binary does not match the independent build digest")
    return data


def signature(binary, team=None):
    """Always check integrity on macOS. Only --team requests an online ticket check."""
    if sys.platform != "darwin":
        raise ValueError("Apple signing checks require macOS")
    args = ["/usr/bin/codesign", "--verify", "--strict"]
    if team is not None:
        if not re.fullmatch("[A-Z0-9]{10}", team):
            raise ValueError("supply the intended Apple team ID")
        # Apple TN3127, Developer ID Application. Fail before the online
        # lookup for an ad-hoc build or another team's signing identity.
        args.append("-R=anchor apple generic and certificate 1[field.1.2.840.113635.100.6.2.6] "
                    f'and certificate leaf[field.1.2.840.113635.100.6.1.13] and certificate leaf[subject.OU] = "{team}"')
    path = binary.resolve(strict=True)
    if subprocess.run([*args, path], capture_output=True, timeout=15).returncode:
        raise ValueError("Developer ID signature does not match" if team else "invalid Mac signature")
    if team is not None:
        details = subprocess.run(["/usr/bin/codesign", "-d", "--verbose=4", path],
                                 capture_output=True, timeout=15, check=True).stderr
        if not (re.search(rb"(?m)^Timestamp=.+$", details)
                and re.search(rb"(?m)^CodeDirectory .*\bflags=0x[0-9a-f]+\([^)]*\bruntime\b", details)):
            raise ValueError("check the secure timestamp and hardened runtime")
        if subprocess.run([*args, "--check-notarization", path], capture_output=True, timeout=60).returncode:
            raise ValueError("could not confirm the notarization ticket")


def verify(assets, executables, team=None):
    """Rebuild instead of extracting or running anything from an archive."""
    if set(executables) != {MAC, LINUX}:
        raise ValueError("both platform builds required")
    sums = []
    names = {"SHA256SUMS"}
    with tempfile.TemporaryDirectory() as tmp:
        scratch = Path(tmp)
        for arch, (binary, digest) in executables.items():
            data = pinned(binary, digest)
            if architecture(data) != arch:
                raise ValueError("wrong architecture")
            trusted = scratch / arch
            trusted.write_bytes(data)
            if arch == MAC and team is not None:
                signature(trusted, team)
            for host in HOSTS:
                expected = bundle(host, trusted, digest, arch, scratch, scratch)
                names.add(expected.name)
                actual = assets / expected.name
                payload = expected.read_bytes()
                if (not actual.is_file() or actual.is_symlink() or actual.stat().st_size != len(payload)
                        or actual.read_bytes() != payload):
                    raise ValueError(f"archive differs from the trusted build for {host} on {arch}")
                sums.append(f"{hashlib.sha256(payload).hexdigest()}  {actual.name}\n")
    manifest = assets / "SHA256SUMS"
    if (len(sums) != 6 or names != set(os.listdir(assets)) or not stat.S_ISREG(manifest.lstat().st_mode)
            or manifest.read_bytes() != "".join(sorted(sums)).encode("ascii")):
        raise ValueError("unexpected file, missing archive or mismatched SHA256SUMS")
    return len(sums)


def install(binary, approved, home):
    """One standalone command. Never activate a plugin or replace an occupied name."""
    data = pinned(binary, approved)
    machine = (sys.platform, platform.machine())
    if architecture(data) != {("darwin", "arm64"): MAC, ("linux", "x86_64"): LINUX}.get(machine):
        raise ValueError("choose the native build for this machine")
    directory = home.resolve(strict=True)
    for name in (".local", "bin"):
        directory = directory / name
        directory.mkdir(mode=0o700, exist_ok=True)
        meta = directory.lstat()
        if not stat.S_ISDIR(meta.st_mode) or meta.st_uid != os.getuid() or meta.st_mode & 0o022:
            raise ValueError("need an owned, unshared directory without links")
    dest = directory / "fi4"
    with tempfile.TemporaryDirectory(dir=directory) as tmp:
        exe = Path(tmp) / "fi4"
        exe.write_bytes(data)
        exe.chmod(0o700)
        if sys.platform == "darwin":
            signature(exe)
        target(exe, approved)
        os.link(exe, dest)
    return dest


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="action", required=True)
    local = commands.add_parser("install", help="install one trusted private CLI alongside 3.x")
    local.add_argument("binary", type=Path)
    local.add_argument("sha256")
    check = commands.add_parser("verify", help="rebuild all archives and compare each byte")
    check.add_argument("assets", type=Path)
    for name in ("mac", "linux"):
        check.add_argument("--" + name, nargs=2, required=True, metavar=("BINARY", "SHA256"))
    check.add_argument("--team", help="require this Developer ID team, hardened runtime, timestamp and online ticket")
    args = parser.parse_args()
    try:
        if args.action == "install":
            print("Installed private CLI", install(args.binary, args.sha256, Path.home()))
        else:
            inputs = {arch: (Path(pair[0]), pair[1]) for arch, pair in ((MAC, args.mac), (LINUX, args.linux))}
            total = verify(args.assets, inputs, args.team)
            print(f"{total} archives match the pinned builds.")
            print("Apple signature and ticket verified." if args.team else "Private check only. Apple distribution unverified.")
    except (OSError, ValueError, subprocess.SubprocessError) as exc:
        parser.error(str(exc))


if __name__ == "__main__":
    main()
