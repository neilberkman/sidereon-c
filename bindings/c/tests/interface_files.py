#!/usr/bin/env python3
"""Find the shared interface files of the sidereon-core crate this package is built with.

SIDEREON_CORE_DIR, when set, is the folder of the crate. Otherwise it is the folder
of the crate that the locked dependencies resolve to, whether from the registry, a
Git revision or a path. As a program this prints the interface folder.
"""

from __future__ import annotations

import json
import os
import pathlib
import subprocess
import sys

REPOSITORY = pathlib.Path(__file__).resolve().parents[3]


def core_dir() -> pathlib.Path:
    stated = os.environ.get("SIDEREON_CORE_DIR")
    if stated:
        return pathlib.Path(stated).resolve()
    metadata = json.loads(
        subprocess.run(
            ["cargo", "metadata", "--locked", "--format-version", "1"],
            cwd=REPOSITORY / "bindings" / "c",
            check=True,
            stdout=subprocess.PIPE,
        ).stdout
    )
    found = [p["manifest_path"] for p in metadata["packages"] if p["name"] == "sidereon-core"]
    if len(found) != 1:
        raise SystemExit(f"expected one sidereon-core in the dependencies, found {len(found)}")
    return pathlib.Path(found[0]).parent


def interface_dir() -> pathlib.Path:
    folder = core_dir() / "interface"
    if not folder.is_dir():
        raise SystemExit(f"no interface files at {folder}")
    return folder


if __name__ == "__main__":
    sys.stdout.write(f"{interface_dir()}\n")
