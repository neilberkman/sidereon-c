#!/usr/bin/env python3
"""Compare interface/coverage.tsv with the features of the engine and the C header.

Every feature that the pinned sidereon-core lists in interface/features.tsv has one
row, which says whether the header offers it and by which names. The check fails when

- a feature has no row, or a row names a feature the engine does not have,
- the digest of a row is not that of the engine: the feature has changed, and
  somebody has to look at the row again,
- a name is not declared in the header,
- a row that is not full has no reason, or a full one has a reason or no names.

--accept FEATURE... copies the engine's digest into rows that have been looked at.
--lib-dir DIR checks the full archive and the selected shared library.
"""

from __future__ import annotations

import argparse
import pathlib
import re
import subprocess
import sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
from interface_files import REPOSITORY, interface_dir  # noqa: E402

sys.path.insert(0, str(REPOSITORY / "bindings/c"))
from subjects import COVERAGE, COVERAGE_COLUMNS, export_groups, read_table, subject_exports  # noqa: E402

HEADER = REPOSITORY / "bindings" / "c" / "include" / "sidereon.h"
FEATURE_COLUMNS = ["feature", "digest", "title", "items"]
STATUSES = ("full", "partial", "absent")
BUILDS = ("full", "orbits", "positioning", "orbits,positioning")


def header_names(code: str) -> set[str]:
    """The functions, types and constants that the header declares."""
    names = set(re.findall(r"\b(sidereon_\w+)\s*\(", code))
    names |= set(re.findall(r"^#define\s+(SIDEREON_\w+)[ \t]+\S", code, flags=re.M))
    names |= set(re.findall(r"^typedef\s+(?:struct|union|enum)\s+\w+\s+(Sidereon\w+)\s*;", code, flags=re.M))
    names |= set(re.findall(r"^\}\s*(Sidereon\w+)\s*;", code, flags=re.M))
    names |= set(re.findall(r"^typedef\s+[^;{}]*?\b(Sidereon\w+)\s*;", code, flags=re.M))
    for body in re.findall(r"\benum\b[^{};]*\{([^}]*)\}", code):
        names |= set(re.findall(r"(?:^|,)\s*(SIDEREON_\w+)", body))
    return names


def check_handles(code, groups, coverage):
    """An opaque handle needs a constructor, a use and a release in the same library."""
    handles = {name: (set(), set(), set())
               for name in re.findall(r"typedef struct (Sidereon\w+) \1;", code)}
    for result, name, args in re.findall(r"([^;{}]*?)\b(sidereon_\w+)\s*\(([^;{}]*)\);", code):
        for handle in re.findall(r"(Sidereon\w+)\s*\*", result):
            if handle in handles:
                handles[handle][0].add(name)
        for handle, pointer in re.findall(r"(Sidereon\w+)\s*(\*+)", args):
            if handle in handles:
                create, use, release = handles[handle]
                if pointer == "**":
                    create.add(name)
                elif name.endswith("_free"):
                    release.add(name)
                else:
                    use.add(name)
    features = {row["feature"]: set(row["names"].split()) for _, row in coverage}
    for _, row in read_table(COVERAGE.with_name("support.tsv"), ["owner", "names"]):
        if row["owner"] in features:
            features[row["owner"]].update(row["names"].split())
    for build in BUILDS:
        exports = subject_exports(groups, None if build == "full" else build.split(","))
        for handle, (create, use, release) in handles.items():
            if not (create | use | release) & exports:
                continue
            for role, names in (("constructor", create), ("reader", use), ("release", release)):
                if not names & exports:
                    raise SystemExit(f"{build}: {handle} has no {role}")
            # Only unrelated features may omit a reader of this handle.
            missing = use - exports
            if missing:
                for feature, names in features.items():
                    if create & exports & names and missing & names:
                        raise SystemExit(f"{build}: {handle} lacks {sorted(missing & names)} from {feature}")


def check(features: dict[str, str], coverage: list[tuple[int, dict[str, str]]], names: set[str]) -> list[str]:
    problems: list[str] = []
    seen: dict[str, int] = {}
    previous = ""
    for number, row in coverage:
        feature, status, reason = row["feature"], row["status"], row["reason"]
        where = f"{COVERAGE.name}:{number}: {feature}"
        if feature in seen:
            problems.append(f"{where}: also in line {seen[feature]}")
        seen[feature] = number
        if feature < previous:
            problems.append(f"{where}: not sorted, after {previous}")
        previous = feature
        if feature not in features:
            problems.append(f"{where}: the engine has no such feature")
        elif row["digest"] != features[feature]:
            problems.append(
                f"{where}: digest {row['digest']}, the engine has {features[feature]}; look at the "
                "row again, then run check_interface.py --accept " + feature
            )
        listed = row["names"].split()
        if status not in STATUSES:
            problems.append(f"{where}: status {status!r} is none of {', '.join(STATUSES)}")
        if status in ("full", "partial") and not listed:
            problems.append(f"{where}: {status} without names")
        if status == "absent" and listed:
            problems.append(f"{where}: absent with names")
        if status == "full" and reason:
            problems.append(f"{where}: full with a reason")
        if status in ("partial", "absent") and not reason.strip():
            problems.append(f"{where}: {status} without a reason")
        problems += [f"{where}: {name} is not in the header" for name in listed if name not in names]
        if len(set(listed)) != len(listed):
            problems.append(f"{where}: a name twice")
    problems += [f"{feature}: no row in {COVERAGE.name}" for feature in sorted(features.keys() - seen.keys())]
    return problems


def check_exports(directory, functions, selected):
    mac = sys.platform == "darwin"
    shared = "libsidereon.dylib" if mac else "libsidereon.so"
    for name, expected in [(shared, selected), ("libsidereon.a", functions)]:
        if mac:
            flags = ["-gjU", "--no-llvm-bc"]
        else:
            flags = ["-g", "--defined-only", "-j"]
            if name == shared:
                flags.append("-D")
        output = subprocess.check_output(["nm", *flags, directory / name], text=True)
        actual = {line[1:] if mac and line.startswith("_") else line
                  for line in output.splitlines() if line and not line.endswith(":")}
        if name != shared:
            # Archives also contain the engine and the Rust standard library.
            actual = {n for n in actual if n.startswith("sidereon_")}
        if actual != expected:
            raise SystemExit(f"{name}: missing {sorted(expected - actual)}\n"
                             f"{name}: unexpected {sorted(actual - expected)}")
        print(f"{name}: {len(actual)} exported functions")


def accept(wanted: list[str], features: dict[str, str]) -> None:
    unknown = sorted(set(wanted) - features.keys())
    if unknown:
        raise SystemExit(f"the engine has no feature {', '.join(unknown)}")
    left = set(wanted)
    lines = COVERAGE.read_text(encoding="utf-8").split("\n")
    for index, line in enumerate(lines):
        cells = line.split("\t")
        if not line.startswith("#") and cells[0] in left:
            cells[1] = features[cells[0]]
            lines[index] = "\t".join(cells)
            left.discard(cells[0])
    if left:
        raise SystemExit(f"no row for {', '.join(sorted(left))}")
    COVERAGE.write_text("\n".join(lines), encoding="utf-8")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--accept", nargs="+", metavar="FEATURE", help="copy the digests of these features")
    parser.add_argument("--lib-dir", type=pathlib.Path)
    parser.add_argument("--write-exports", type=pathlib.Path, help="write the expected names, one per line")
    parser.add_argument("--subjects", choices=BUILDS, default="full")
    arguments = parser.parse_args()
    rows = read_table(interface_dir() / "features.tsv", FEATURE_COLUMNS)
    features = {row["feature"]: row["digest"] for _, row in rows}
    if not features:
        raise SystemExit("the engine lists no features")
    if arguments.accept:
        accept(arguments.accept, features)
    coverage = read_table(COVERAGE, COVERAGE_COLUMNS)
    code = re.sub(r"/\*.*?\*/|//[^\n]*", " ", HEADER.read_text(encoding="utf-8"), flags=re.S)
    names = header_names(code)
    problems = check(features, coverage, names)
    for problem in problems:
        print(problem, file=sys.stderr)
    if problems:
        print(f"{len(problems)} problems", file=sys.stderr)
        return 1
    counts = {status: sum(row["status"] == status for _, row in coverage) for status in STATUSES}
    print(f"{len(coverage)} features: " + ", ".join(f"{counts[s]} {s}" for s in STATUSES))
    functions = {n for n in names if n.startswith("sidereon_")}
    groups = export_groups()
    listed = set.union(*groups.values())
    if listed != functions:
        raise SystemExit(f"Unassigned functions: {sorted(functions - listed)}\n"
                         f"Undeclared functions: {sorted(listed - functions)}")
    check_handles(code, groups, coverage)
    subjects = None if arguments.subjects == "full" else arguments.subjects.split(",")
    expected = subject_exports(groups, subjects)
    if arguments.lib_dir:
        check_exports(arguments.lib_dir, functions, expected)
    if arguments.write_exports:
        arguments.write_exports.write_text("\n".join(sorted(expected)) + "\n", encoding="utf-8")
    return 0


if __name__ == "__main__":
    sys.exit(main())
