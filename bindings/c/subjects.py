"""C functions provided by each shared library."""

from __future__ import annotations

import pathlib
import re


COVERAGE = pathlib.Path(__file__).resolve().parents[2] / "interface/coverage.tsv"
COVERAGE_COLUMNS = ["feature", "digest", "status", "names", "reason"]
SUBJECTS = ("orbits", "positioning")


def read_table(path: pathlib.Path, columns: list[str]) -> list[tuple[int, dict[str, str]]]:
    rows: list[tuple[int, dict[str, str]]] = []
    header = None
    with path.open(encoding="utf-8", newline="") as lines:
        for number, line in enumerate(lines, 1):
            line = line.rstrip("\r\n")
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


def export_groups():
    """A name on several features is available with any of them.

    support.tsv adds C accessors, defaults and handle operations to their
    features. Shared runtime functions and numerical routines without an
    engine feature use a subject directly.
    """
    coverage = read_table(COVERAGE, COVERAGE_COLUMNS)
    rows = read_table(COVERAGE.with_name("subjects.tsv"), ["feature", "subject"])
    if [r["feature"] for _, r in rows] != [r["feature"] for _, r in coverage]:
        raise SystemExit("subjects.tsv must list the same features in order as coverage.tsv")
    owners = {r["feature"]: r["subject"] for _, r in rows}
    groups = {"both": set(), "orbits": set(), "positioning": set(), "full only": set()}
    for _, row in coverage:
        owner = owners[row["feature"]]
        if owner not in groups:
            raise SystemExit(f"subjects.tsv: unknown subject {owner!r} for {row['feature']}")
        groups[owner].update(n for n in row["names"].split() if n.startswith("sidereon_"))

    owners.update({"shared": "both", "orbits": "orbits", "full only": "full only"})
    support = read_table(COVERAGE.with_name("support.tsv"), ["owner", "names"])
    previous = ""
    for number, row in support:
        owner = row["owner"]
        names = row["names"].split()
        if owner not in owners or owner <= previous or not names or names != sorted(set(names)):
            raise SystemExit(f"support.tsv:{number}: expected a known owner and sorted, unique names")
        previous = owner
        groups[owners[owner]].update(names)
    for name in set.union(*groups.values()):
        if not re.fullmatch(r"sidereon_[a-zA-Z0-9_]+", name):
            raise SystemExit(f"Invalid C function name {name!r}")
    return groups


def subject_exports(groups, subjects):
    if not subjects:
        return set.union(*groups.values())
    return groups["both"].union(*(groups[s] for s in subjects))
