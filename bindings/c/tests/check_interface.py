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
"""

from __future__ import annotations

import argparse
import pathlib
import re
import sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
from interface_files import REPOSITORY, interface_dir  # noqa: E402

COVERAGE = REPOSITORY / "interface" / "coverage.tsv"
HEADER = REPOSITORY / "bindings" / "c" / "include" / "sidereon.h"
COVERAGE_COLUMNS = ["feature", "digest", "status", "names", "reason"]
FEATURE_COLUMNS = ["feature", "digest", "title", "items"]
STATUSES = ("full", "partial", "absent")


def read_table(path: pathlib.Path, columns: list[str]) -> list[tuple[int, dict[str, str]]]:
    rows: list[tuple[int, dict[str, str]]] = []
    header = None
    with path.open(encoding="utf-8", newline="") as lines:
        for number, line in enumerate(lines, 1):
            line = line.rstrip("\n")
            if not line or line.startswith("#"):
                continue
            cells = line.split("\t")
            if header is None:
                header = cells
                if header != columns:
                    raise SystemExit(f"{path}:{number}: the columns have to be {columns}")
                continue
            if len(cells) != len(columns):
                raise SystemExit(f"{path}:{number}: {len(cells)} cells, not {len(columns)}")
            rows.append((number, dict(zip(columns, cells))))
    if header is None:
        raise SystemExit(f"{path}: no header line")
    return rows


def header_names(text: str) -> set[str]:
    """The functions, types and constants that the header declares."""
    code = re.sub(r"/\*.*?\*/|//[^\n]*", " ", text, flags=re.S)
    names = set(re.findall(r"\b(sidereon_\w+)\s*\(", code))
    names |= set(re.findall(r"^#define\s+(SIDEREON_\w+)[ \t]+\S", code, flags=re.M))
    names |= set(re.findall(r"^typedef\s+(?:struct|union|enum)\s+\w+\s+(Sidereon\w+)\s*;", code, flags=re.M))
    names |= set(re.findall(r"^\}\s*(Sidereon\w+)\s*;", code, flags=re.M))
    names |= set(re.findall(r"^typedef\s+[^;{}]*?\b(Sidereon\w+)\s*;", code, flags=re.M))
    for body in re.findall(r"\benum\b[^{};]*\{([^}]*)\}", code):
        names |= set(re.findall(r"(?:^|,)\s*(SIDEREON_\w+)", body))
    return names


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
    arguments = parser.parse_args()
    rows = read_table(interface_dir() / "features.tsv", FEATURE_COLUMNS)
    features = {row["feature"]: row["digest"] for _, row in rows}
    if not features:
        raise SystemExit("the engine lists no features")
    if arguments.accept:
        accept(arguments.accept, features)
    coverage = read_table(COVERAGE, COVERAGE_COLUMNS)
    problems = check(features, coverage, header_names(HEADER.read_text(encoding="utf-8")))
    for problem in problems:
        print(problem, file=sys.stderr)
    if problems:
        print(f"{len(problems)} problems", file=sys.stderr)
        return 1
    counts = {status: sum(row["status"] == status for _, row in coverage) for status in STATUSES}
    print(f"{len(coverage)} features: " + ", ".join(f"{counts[s]} {s}" for s in STATUSES))
    return 0


if __name__ == "__main__":
    sys.exit(main())
