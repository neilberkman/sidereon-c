#!/usr/bin/env python3
"""Refuse time conversions that are written out in the C interface.

The engine converts between time representations: sidereon_core::astro::time has
one function per conversion, which works in exact arithmetic and knows the leap
seconds. This check reads the Rust sources and reports the constants and forms
of such a conversion: the length of a day or week, epochs as Julian dates or
second counts, steps of 1e6 and 1e9, and arithmetic on the parts of a split
Julian date. Comments, texts and test modules are left out.

A line that has a reason to hold one of these goes into ALLOWED, with the
reason. An entry whose line no longer exists or no longer matches is an error.
The check first runs on planted conversions, each of which it has to find.
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

SOURCES = Path(__file__).resolve().parent.parent / "src"

# File, line without surrounding white space: reason.
ALLOWED = {
    ("lib.rs", "duration_s: (los_unix_us - aos_unix_us) as f64 / MICROSECONDS_PER_SECOND,"):
        "length of a pass, a difference and not a date",
    ("nmea.rs", "second: f64::from(time.second) + f64::from(time.nanos) * 1.0e-9,"):
        "second field of a sentence, from the engine's two parts of it; no date is built",
    ("time.rs", "let jd_utc_midnight = julian_day_number(year, month, day) as f64 - 0.5;"):
        "exact midnight of a civil date, the argument of the engine's leap second table",
    ("time.rs", "sidereon_core::astro::time::civil::j2000_seconds_from_split(jd_whole, jd_fraction);"):
        "exported engine function",
    ("time.rs", "pub const SIDEREON_GPS_EPOCH_JD: f64 = 2_444_244.5;"):
        "public constant, compared with the engine's at compile time",
    ("time.rs", "pub const SIDEREON_GPS_EPOCH_MJD: i32 = 44_244;"):
        "public constant, compared with the engine's at compile time",
    ("time.rs", "pub const SIDEREON_GPS_EPOCH_JDN: i64 = 2_444_245;"):
        "public constant, compared with the engine's at compile time",
    ("time.rs", "pub const SIDEREON_CCSDS_EPOCH_JD: f64 = 2_436_204.5;"):
        "public constant, compared with the engine's at compile time",
    ("time.rs", "const FIRST_UTC_JD: f64 = 2_436_934.5;"):
        "limit of the dates that `sidereon_utc_to_tai_jd` accepts; compared, not converted",
    ("time_convert.rs", "i128::from(unix_seconds) * 1_000_000_000 + i128::from(nanoseconds)"):
        "one exact count from the two integer fields of a host time; the engine converts it",
    ("tle.rs", "*out = j2000_seconds_from_split(epoch.0, epoch.1);"):
        "engine function on the epoch pair of an SGP4 satellite, which carries no scale",
}

# A number that is not part of a longer name or number.
NUMBER = r"(?<![\w.]){}(?:\.0*)?(?:_?[iuf](?:8|16|32|64|128|size))?(?![\w.])"
MILLION = r"(?:1_?000_?000(?:_?000)?(?:\.0*)?|1(?:\.0*)?e[-+]?0?[69])(?:_?[iuf]\d+)?(?!\w)"
STEP_NAME = r"(?:\w+::)*(?:NANO|MICRO|MILLI)?(?:SECOND|SEC|S|NANO|NS|MICRO|US)S?_PER_(?:SECOND|DAY|WEEK|S)\b"
SPLIT_PART = r"\b\w*(?:jd_whole|jd_fraction|tt_fraction|tdb_fraction|ut1_fraction|split\.fraction|jd\.fraction)\b"

FORMS = {
    "length of a day or week": NUMBER.format(r"(?:86_?400|604_?800)"),
    "Julian date": r"(?<![\w.])2_?4\d\d_?\d{3}(?:\.\d*)?(?:_?[iuf]\d+)?(?![\w.])",
    "Modified Julian date of an epoch":
        r"(?<![\w.])(?:51_?54[45]|40_?587|44_?244)(?:\.\d*)?(?:_?[iuf]\d+)?(?![\w.])",
    "epoch in seconds": NUMBER.format(r"(?:946_?72[78]_?\d{3}|315_?964_?800|630_?763_?200)"),
    "step of 1e6 or 1e9":
        rf"[*/%]\s*{MILLION}|(?<![\w.]){MILLION}\s*[*/%](?!\s*=)"
        rf"|(?:div|rem)(?:_euclid)?\(\s*{MILLION}|_(?:mul|div|rem)\(\s*{MILLION}",
    "step between units": rf"[*/%]\s*{STEP_NAME}|\b{STEP_NAME}\s*[*/%]",
    "arithmetic on a split date":
        rf"{SPLIT_PART}\s*(?:as\s+\w+\s*)?[-+*/](?!=?>)|[\w)\]]\s*[-+*/]\s*(?:\w+\.)*{SPLIT_PART}",
    "day number or seconds helper":
        r"(?<!_)\b(?:julian_day_number|j2000_seconds_from_split)\s*\(",
}

PLANTED = [
    "let day = seconds / 86_400.0;",
    "let day = seconds.div_euclid(86400);",
    "let week = seconds / 604_800.0;",
    "let days = jd - 2_451_545.0;",
    "let unix = (jd - 2440587.5) * factor;",
    "let jd = mjd + 2_400_000.5;",
    "let centuries = (mjd - 51_544.5) / 36_525.0;",
    "let unix = seconds + 946_728_000;",
    "let gps = unix - 315_964_800;",
    "let seconds = unix_us as f64 / 1e6;",
    "let seconds = unix_us as f64 * 1.0e-6;",
    "let us = 1_000_000 * seconds;",
    "let nanos = i128::from(seconds)\n    * 1_000_000_000;",
    "let (whole, rest) = (us.div_euclid(1_000_000), us.rem_euclid(1_000_000));",
    "let nanos = seconds.checked_mul(1_000_000_000)?;",
    "let seconds = us as f64 / MICROSECONDS_PER_SECOND;",
    "let seconds = days * SECONDS_PER_DAY;",
    "let jd = epoch.jd_whole + epoch.fraction;",
    "let shifted = 0.5 + split.jd_whole;",
    "let seconds = scales.tt_fraction * day;",
    "let jd = split\n    .jd_whole\n    - origin;",
    "let number = julian_day_number(year, month, day);",
    "let seconds = civil::j2000_seconds_from_split(whole, fraction);",
]

# What the check must not report.
INNOCENT = [
    "// a day has 86_400 s",
    "/* 2_451_545.0 */",
    'let text = "86400";',
    'let text = r#"{ "jd": 2451545.0 }"#;',
    "let tolerance = 1.0e-6;",
    "pub const MAX_EPOCHS: usize = 1_000_000;",
    "let value = *jd_whole;",
    "let pair = (split.jd_whole, split.fraction);",
    "fn f() -> f64 { 0.0 }",
    "#[cfg(test)]\nmod tests {\n    fn f() { let day = 86_400.0; }\n}",
]


def blank(text: str) -> str:
    """Spaces in place of comments and texts; every line stays where it is."""
    token = re.compile(
        r'//[^\n]*|/\*|b?r(#*)"|b?"(?:\\.|[^"\\])*"|b?\'(?:\\[^\n]{1,8}?|[^\\\'\n])\'', re.S
    )
    parts, position = [], 0
    while match := token.search(text, position):
        start, end = match.span()
        if match.group() == "/*":
            depth = 1
            while depth:
                step = re.compile(r"/\*|\*/").search(text, end)
                if step is None:
                    raise ValueError("comment without an end")
                depth += 1 if step.group() == "/*" else -1
                end = step.end()
        elif match.group(1) is not None:
            if start and (text[start - 1].isalnum() or text[start - 1] == "_"):
                parts.append(text[position:end])
                position = end
                continue
            closing = '"' + match.group(1)
            end = text.index(closing, end) + len(closing)
        parts.append(text[position:start])
        parts.append(re.sub(r"[^\n]", " ", text[start:end]))
        position = end
    parts.append(text[position:])
    return "".join(parts)


def without_tests(code: str) -> str:
    """Spaces in place of the items that are built for tests only."""
    attribute = re.compile(r"#\[(?:cfg\((?:all\()?test\b[^\]]*|test)\]")
    position = 0
    while match := attribute.search(code, position):
        end = re.compile(r"[{;]").search(code, match.end()).end()
        depth = code[end - 1] == "{"
        while depth:
            depth += {"{": 1, "}": -1}.get(code[end], 0)
            end += 1
        code = code[: match.start()] + re.sub(r"[^\n]", " ", code[match.start() : end]) + code[end:]
        position = end
    return code


def findings(text: str) -> list[tuple[int, str, str]]:
    """Line number, form and line of every hit."""
    code = without_tests(blank(text))
    lines = text.split("\n")
    found = {}
    for form, pattern in FORMS.items():
        for match in re.finditer(pattern, code):
            number = code.count("\n", 0, match.start()) + 1
            found.setdefault((number, form), lines[number - 1].strip())
    return [(number, form, line) for (number, form), line in sorted(found.items())]


def main() -> int:
    for planted in PLANTED:
        if not findings(planted):
            print(f"not recognized: {planted}", file=sys.stderr)
            return 1
    for innocent in INNOCENT:
        if findings(innocent):
            print(f"wrongly reported: {innocent}", file=sys.stderr)
            return 1

    root = Path(sys.argv[1]) if len(sys.argv) > 1 else SOURCES
    files = sorted(root.rglob("*.rs"))
    if not files:
        print(f"no sources in {root}", file=sys.stderr)
        return 1
    used, bad = set(), 0
    for path in files:
        name = path.relative_to(root).as_posix()
        for number, form, line in findings(path.read_text(encoding="utf-8")):
            if (name, line) in ALLOWED:
                used.add((name, line))
                continue
            bad += 1
            print(f"{name}:{number}: {form}: {line}", file=sys.stderr)
    if bad:
        print(
            "convert times with sidereon_core::astro::time, or add the line with its reason to "
            "ALLOWED in check_time_conversions.py",
            file=sys.stderr,
        )
    for name, line in sorted(set(ALLOWED) - used):
        bad += 1
        print(f"{name}: the allowed line is gone: {line}", file=sys.stderr)
    if bad:
        return 1
    print(f"no time conversion written out in {len(files)} sources, {len(used)} lines allowed")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
