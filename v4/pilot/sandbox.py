"""Only local, pre-existing, immutable Linux images. No host bind mounts."""
import base64
import os
from pathlib import Path
import re
import secrets
import subprocess
import tempfile

from .process import decode, digest, encode, executable, invoke, paths

SCRIPT = Path(__file__).with_name("inside.py")


def environment():
    return dict(PATH=paths(), HOME=str(Path.home()), DOCKER_CLI_HINTS="false")


def identify(image, directory, stop=None):
    if not re.fullmatch(r"[a-z0-9][a-z0-9./:_-]*@sha256:[a-f0-9]{64}", image):
        raise ValueError("select an installed image by its immutable digest")
    if any(os.environ.get(k) for k in ("DOCKER_HOST", "DOCKER_CONTEXT", "DOCKER_CONFIG", "DOCKER_TLS_VERIFY")):
        raise ValueError("use a local Docker context without overrides")
    cli = executable("docker")
    env = environment()
    url = invoke([cli, "context", "inspect", "--format", "{{.Endpoints.docker.Host}}"],
                 cwd=directory, env=env, stop=stop, label="Docker context").decode().strip()
    if not url.startswith("unix:///") or not Path(url[7:]).is_socket():
        raise ValueError("need a local Docker socket")
    command = [cli, "--host", url]
    entry, = decode(invoke([*command, "image", "inspect", "--platform", "linux/amd64", image],
                           cwd=directory, env=env, stop=stop, label="local test image"))
    if (entry.get("Os") != "linux" or entry.get("Architecture") != "amd64"
            or entry.get("Config", {}).get("Volumes")
            or not re.fullmatch("sha256:[a-f0-9]{64}", entry.get("Id", ""))):
        raise ValueError("need an x86-64 Linux image without volumes")
    return dict(command=command, id=entry["Id"], script=digest(SCRIPT.read_bytes()))


def launch(spec, payload):
    directory = Path(spec["scratch"])
    stop = Path(spec["stop_file"])
    runtime = identify(spec["image"], directory, stop)
    script = SCRIPT.read_bytes()
    if runtime != spec["runtime"] or digest(script) != runtime["script"]:
        raise ValueError("runner changed")
    name = "fi-proof-" + secrets.token_hex(16)
    command = ["run", "--rm", "-i", "--init", "--name", name,
               "--log-driver=none", "--no-healthcheck",
               "--platform=linux/amd64", "--pull=never", "--network=none", "--read-only",
               "--cap-drop=ALL", "--security-opt=no-new-privileges", "--user=1000:1000",
               "--memory=1g", "--cpus=2", "--pids-limit=192",
               "--tmpfs=/tmp:rw,exec,size=512m,uid=1000,gid=1000,mode=0700",
               "-w", "/tmp", "-e", "HOME=/tmp/home", "-e", "GIT_CONFIG_NOSYSTEM=1",
               "-e", "GIT_CONFIG_GLOBAL=/dev/null", "-e", "GIT_TERMINAL_PROMPT=0",
               "--entrypoint=/usr/bin/python3", spec["image"], "-I", "-B", "-c", script.decode()]
    # An empty CLI config prevents automatic injection of the user's proxy
    # credentials. Use the inspected socket directly, without a new context.
    with tempfile.TemporaryDirectory(dir=directory) as config:
        client = [*runtime["command"], "--config", config]
        env = dict(environment(), HOME=config)
        try:
            return decode(invoke([*client, *command], cwd=directory, env=env, data=encode(payload),
                                 stop=stop, seconds=155, label="isolated check"))
        except BaseException:
            # We know the job's random name before Docker creates its ID file.
            # Forced removal also handles a created but not yet started job.
            cleanup = subprocess.run([*client, "rm", "--force", name], cwd=directory,
                                     env=env, capture_output=True, timeout=10)
            if cleanup.returncode and b"No such container" not in cleanup.stderr:
                raise ValueError(f"could not confirm removal of {name}") from None
            raise


def check(spec, data, edit):
    if digest(base64.b64decode(data["runner"])) != spec["linux"]:
        raise ValueError("runner changed")
    # Keep agent paths, actual remotes, account data and other host context
    # out of both the image and proposal. All project data travels over stdin.
    headers = {k: spec[k] for k in ("test", "case", "expect", "issue", "tree", "version", "guard")}
    if "files" in data:
        headers["source_executable"] = spec["source_executable"]
    return launch(spec, dict(data, spec=headers, edit=edit))


def observe(spec, files, edit):
    """Collect visible test output in a container that never holds the guard or ledger."""
    names = (spec["issue"]["path"], spec["test"])
    headers = dict(test=spec["test"], issue=dict(path=names[0]), source_executable=spec["source_executable"])
    return launch(spec, dict(observe=True, files={n: files[n] for n in names}, spec=headers, edit=edit)).get("output")
