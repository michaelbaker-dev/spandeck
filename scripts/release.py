"""Select and check Spandeck release packages on the Linux Actions runner."""

import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tomllib


TARGETS = (
    "aarch64-apple-darwin",
    "x86_64-apple-darwin",
    "x86_64-unknown-linux-gnu",
    "aarch64-unknown-linux-gnu",
    "x86_64-pc-windows-msvc",
)


def version():
    tag = "v" + tomllib.loads(Path("Cargo.toml").read_text())["workspace"]["package"]["version"]
    if not re.fullmatch(r"v[0-9]+\.[0-9]+\.[0-9]+(?:-[0-9A-Za-z.-]+)?", tag):
        sys.exit(f"Unexpected release version {tag!r}")
    return tag


def output(name, value):
    with open(os.environ["GITHUB_OUTPUT"], "a") as out:
        print(f"{name}={value}", file=out)


def prepare(tag):
    # Once released, avoid rebuilding five targets on every ordinary edit.
    # Exercise the full packaging path when changing the pipeline itself.
    changed = subprocess.check_output(
        ["git", "diff", "--name-only", "HEAD^", "HEAD"], text=True
    ).splitlines()
    pipeline = {
        ".github/workflows/ci.yml", ".github/workflows/packages.yml",
        ".github/workflows/release.yml", "scripts/release.py",
    }
    if pipeline.intersection(changed) or not subprocess.check_output(
        ["git", "ls-remote", "--tags", "--refs", "origin", f"refs/tags/{tag}"]
    ):
        output("tag", tag)


def api(path):
    return json.loads(subprocess.check_output(["gh", "api", path]))


def trusted(run, repo, sha):
    # A PR can use the same commit and artifact names. Only trust a completed
    # push to this repository's main branch in our own CI workflow.
    return (
        run["event"] == "push"
        and run["head_branch"] == "main"
        and run["head_sha"] == sha
        and run["head_repository"]["full_name"] == repo
        and run["status"] == "completed"
        and run["conclusion"] == "success"
    )


def candidate(repo, sha):
    root = f"repos/{repo}/actions"
    runs = api(f"{root}/workflows/ci.yml/runs?event=push&branch=main&head_sha={sha}&per_page=1")
    for run in runs["workflow_runs"]:
        if not trusted(run, repo, sha):
            continue
        artifacts = api(f"{root}/runs/{run['id']}/artifacts")["artifacts"]
        available = {a["name"] for a in artifacts if not a["expired"] and a["size_in_bytes"] > 0}
        if all(f"dist-{target}" in available for target in TARGETS):
            return run["id"]
    return ""


def verify(directory, tag):
    # Check the exact ten names before reading checksums or signing anything.
    archives = [
        f"spandeck-{tag}-{t}" + (".zip" if t.endswith("msvc") else ".tar.gz")
        for t in TARGETS
    ]
    expected = set(archives) | {name + ".sha256" for name in archives}
    found = {p.name for p in directory.iterdir()}
    if expected != found:
        sys.exit(f"Missing or unexpected release files: {sorted(expected ^ found)}")
    for name in archives:
        path = directory / name
        if not path.stat().st_size:
            sys.exit(f"Empty archive: {name}")
        with path.open("rb") as f:
            digest = hashlib.file_digest(f, "sha256").hexdigest()
        if (directory / (name + ".sha256")).read_bytes() != f"{digest}  {name}\n".encode():
            sys.exit(f"Invalid checksum for {name}")
        print(f"Verified {name}")


if __name__ == "__main__":
    tag = version()
    match sys.argv[1:]:
        case ["prepare"]:
            prepare(tag)
        case ["select"]:
            if os.environ["GITHUB_REF_TYPE"] == "tag" and os.environ["GITHUB_REF_NAME"] != tag:
                sys.exit(f"Tag must match the workspace version {tag}")
            output("tag", tag)
            run = candidate(os.environ["GITHUB_REPOSITORY"], os.environ["GITHUB_SHA"])
            print(f"Using packages from CI run {run}" if run else "Building packages from source")
            output("run", run)
        case ["verify"]:
            verify(Path("dist"), tag)
        case _:
            sys.exit("usage: release.py prepare|select|verify")
