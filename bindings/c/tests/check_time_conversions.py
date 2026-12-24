#!/usr/bin/env python3
"""Refuse time conversions that are written out in the C interface.

The engine converts between time representations: sidereon_core::astro::time has
one function per conversion, which works in exact arithmetic and knows the leap
seconds. This check reads the Rust sources and reports the constants and forms
of such a conversion: the length of a day or week, epochs as Julian dates or
second counts, steps of 1e6 and 1e9, whole seconds between time scales, and
arithmetic on the parts of a split Julian date. Numbers are compared by value, so
the way they are written does not matter, and the numbers of a product are
multiplied first. Comments, texts and test modules are left out.

A line that has a reason to hold one of these goes into ALLOWED, with the
reason. An entry whose line no longer exists or no longer matches is an error.
The check first runs on planted conversions, each of which it has to find.
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

SOURCES = Path(__file__).resolve().parent.parent / "src"

# File, line without surrounding white space: reason. A split date built by hand is
# written with all its fields, up to the closing brace.
ALLOWED = {
    ("lib.rs", "duration_s: (los_unix_us - aos_unix_us) as f64 / MICROSECONDS_PER_SECOND,"):
        "length of a pass, a difference and not a date",
    ("nmea.rs", "second: f64::from(time.second) + f64::from(time.nanos) * 1.0e-9,"):
        "second field of a sentence, from the engine's two parts of it; no date is built",
    ("rinex_clock.rs", "JulianDateSplit { jd_whole: epoch.jd_whole, fraction: epoch.jd_fraction, },"):
        "the two fields of a SidereonClockEpoch as they are, into the engine's type",
    ("rinex_clock.rs", "Instant::from_nanos(scale, nanos_from_words(epoch.nanos_high, epoch.nanos_low)),"):
        "the nanosecond count of a SidereonClockEpoch as it is, into the engine's type",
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
UNIT_NAME = r"(?:\w+::)*(?:DAYS?|WEEKS?|SECONDS?|SECS?|MILLIS|MICROS|NANOS)\b"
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
    "part of a split date in a method": rf"{SPLIT_PART}\s*\.\s*(?:mul_add|add|sub|mul|div|rem)\w*\(",
    "split date built by hand": r"(?<!for )(?<!-> )\bJulianDateSplit\s*\{[^{}]*(?:\},?)?",
    "instant from or to a count": r"\bInstant::from_nanos\b|\binstant\w*\s*\.\s*repr\b",
    "count of a duration as a number": r"\.as_(?:micros|nanos)\(\)\s*as\b",
    "days of a week": NUMBER.format("7").join((r"\bdays?\b\s*[*/%]\s*", "")),
    "step by a named unit":
        rf"[*/%]\s*{UNIT_NAME}|\b{UNIT_NAME}\s*[*/%]|(?:div|rem)(?:_euclid)?\(\s*{UNIT_NAME}",
    "day number or seconds helper":
        r"(?<!_)\b(?:julian_day_number|j2000_seconds_from_split)\s*\(",
}

# Numbers that a conversion needs and nothing else does, by value.
CONSTANTS = {
    **{scale * day: "length of a day or week" for day in (86_400, 604_800)
       for scale in (1, 1_000, 1_000_000, 1_000_000_000)},
    **{jd: "Julian date" for jd in (2_400_000.5, 2_440_587.5, 2_444_244.5, 2_451_545)},
    **{mjd: "Modified Julian date of an epoch" for mjd in (40_587, 44_244, 51_544, 51_544.5, 51_545)},
    **{count: "epoch in seconds" for count in
       (315_964_800, 630_763_200, 946_727_935, 946_728_000)},
    **{days: "days before the Unix epoch" for days in (719_162, 719_163)},
    32.184: "TT minus TAI",
    51.184: "TT minus GPS time",
}
STEPS = {1e6, 1e9, 1e-6, 1e-9}
# Whole seconds between time scales are ordinary numbers and count only beside
# the name of a scale.
SCALE_OFFSETS = {14, 18, 19, 33, 37}
SCALE_NAME = re.compile(
    r"(?i)(?:.*_)?(?:tai|tt|tdb|utc|gps|gpst|gst|bdt|glonasst|qzsst|unix)"
    r"(?:_?(?:s|secs?|seconds?|jd|time))?$"
)
COUNT_NAME = re.compile(r"(?i)(?:.*_)?(?:us|ns|ms|micros|nanos|millis|(?:micro|nano|milli)seconds?)$")
PART_NAME = re.compile(r"(?:.*_)?(?:whole|fraction)$")

TOKEN = re.compile(
    r"""
    (?P<number>0[xob][\da-fA-F_]+\w* |
        \d[\d_]*(?:\.(?![.\w])|\.\d[\d_]*)?(?:[eE][-+]?_*\d[\d_]*)?(?:_*[iuf](?:8|16|32|64|128|size))?)
    | (?P<name>[A-Za-z_]\w*) | (?P<sign>::|->|=>|\.\.=?|[-+*/%]=|[-+*/%.()\[\]?&!<>=,;:{}|^@#$~'"])
    """,
    re.X,
)
OPEN, CLOSE = "([", ")]"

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
    "let day = seconds / (24.0 * 3600.0);",
    "let seconds = hours * 60 * 60 * 24;",
    "let seconds = 24 * hours * 3_600;",
    "let day = seconds / 24.0 / 3600.0;",
    "let ns = us * 1_000;",
    "let ns = us.saturating_mul(1_000);",
    "let ns = value.time_us.checked_mul(1_000)?;",
    "let ms = us / 1_000;",
    "let us = (ns as i64) / 1_000;",
    "let s = ns / 10_i64.pow(9);",
    "let s = ns as f64 / 10f64.powi(9);",
    "let s = 8.64e4 * d;",
    "let s = 0.864e5 * d;",
    "let days = us / 86_400_000_000;",
    "let x = t - 9.46728e8;",
    "let jd = 2.451545e6 + x;",
    "let tt = tai + 32.184;",
    "let gps = unix + 18;",
    "let tai = epoch.gps_seconds + 19.0;",
    "let jd = whole + fraction;",
    "let jd = date.whole + date.fraction;",
    "let days = days + 719_163;",
    "let us = d.as_micros() as i64;",
    "let x = e.jd_whole.mul_add(1.0, x);",
    "let jd = JulianDateSplit { jd_whole: a, fraction: b };",
    "let t = Instant::from_nanos(s, n);",
    "let t = match instant.repr { _ => 0 };",
    "let weeks = days / 7;",
    "let day = s.div_euclid(DAY);",
    "let ns = x * NANOS;",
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
    "let km = metres / 1_000.0;",
    "let rate = 2.0 * 3_600.0;",
    "let next = index + 18;",
    "let column = row[18] + offset;",
    "let tiny = value.max(1.0e-9);",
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


class Reader:
    """The tokens of a source, with the value of constant expressions."""

    def __init__(self, code: str):
        self.tokens = []
        for match in TOKEN.finditer(code):
            kind, word = match.lastgroup, match.group()
            value = None
            if kind == "number" and word[:2] not in ("0x", "0o", "0b"):
                value = float(re.sub(r"_*[iuf](?:8|16|32|64|128|size)$", "", word).replace("_", ""))
            self.tokens.append((kind, word, value, match.start()))

    def word(self, at: int) -> str:
        return self.tokens[at][1] if 0 <= at < len(self.tokens) else ""

    def closing(self, at: int) -> int:
        """The place after the bracket that closes the one at `at`."""
        depth = 0
        while at < len(self.tokens):
            depth += (self.word(at) in OPEN) - (self.word(at) in CLOSE)
            at += 1
            if depth == 0:
                break
        return at

    def atom(self, at: int):
        """End, value if constant, and last name of the operand at `at`."""
        while self.word(at) in ("-", "&", "*", "!"):
            at += 1
        if at >= len(self.tokens) or self.word(at) in CLOSE:
            return None
        kind, word, value, _ = self.tokens[at]
        name = word if kind == "name" else ""
        if kind == "number":
            end = at + 1
        elif word == "(":
            end = self.closing(at)
            end_inner, inner, name = self.product(at + 1) or (at + 1, None, "")
            value = inner if end_inner == end - 1 else None
        elif kind == "name":
            end = at + 1
        else:
            return None
        while True:
            word = self.word(end)
            if word in (".", "::") and end + 1 < len(self.tokens) and self.tokens[end + 1][0] in ("name", "number"):
                method = self.word(end + 1)
                if method in ("pow", "powi") and self.word(end + 2) == "(":
                    power = self.product(end + 3)
                    after = self.closing(end + 2)
                    exact = value is not None and power and power[1] is not None and power[0] == after - 1
                    value = value ** power[1] if exact and abs(power[1]) < 30 else None
                    end = after
                    continue
                name, value, end = method, None, end + 2
            elif word in ("(", "["):
                value, end = None, self.closing(end)
            elif word == "?":
                end += 1
            elif word == "as":
                end += 2
                while self.word(end) == "::":
                    end += 2
            else:
                return end, value, name

    def product(self, at: int):
        """End, value if constant, and last name of the product at `at`."""
        first = self.atom(at)
        if first is None:
            return None
        end, value, name = first
        while self.word(end) in ("*", "/"):
            step = self.atom(end + 1)
            if step is None:
                break
            if value is not None and step[1] is not None and (self.word(end) == "*" or step[1]):
                value = value * step[1] if self.word(end) == "*" else value / step[1]
            else:
                value = None
            end, name = step[0], ""
        return end, value, name

    def operand_before(self, at: int) -> bool:
        kind, word = (self.tokens[at - 1][:2]) if at else ("", "")
        return kind == "number" or word in (")", "]", "?") or (
            kind == "name" and word not in ("return", "in", "if", "match", "else")
        )

    def findings(self):
        """Place and form of every hit."""
        starts = [
            at for at in range(len(self.tokens))
            if self.tokens[at][0] in ("number", "name") or self.word(at) == "("
            if self.word(at - 1) not in (".", "::")
        ]
        for at in starts:
            place = self.tokens[at][3]
            first = self.atom(at)
            if first is None:
                continue
            end, value, name = first
            if value in CONSTANTS:
                yield place, CONSTANTS[value]
            # The numbers of a chain of products, multiplied.
            if self.word(at - 1) not in ("*", "/") or not self.operand_before(at - 1):
                factor, numbers, count, stop = 1.0, 0, bool(COUNT_NAME.match(name)), end
                if value is not None:
                    factor, numbers = value, 1
                while self.word(stop) in ("*", "/") and (step := self.atom(stop + 1)):
                    count |= bool(COUNT_NAME.match(step[2]))
                    if step[1]:
                        factor = factor * step[1] if self.word(stop) == "*" else factor / step[1]
                        numbers += 1
                    stop = step[0]
                if stop > end and numbers:
                    size = max(abs(factor), 1 / abs(factor)) if factor else 0.0
                    near = next((c for c in CONSTANTS if abs(size - c) < 1e-9 * c), None)
                    if near is not None:
                        yield place, CONSTANTS[near]
                    elif any(abs(factor - step) < 1e-9 * step for step in STEPS):
                        yield place, "step of 1e6 or 1e9"
                    elif count and abs(size - 1_000) < 1e-6:
                        yield place, "step between units"
            # Sums with an offset between scales or with a part of a date.
            if self.word(end) in ("+", "-") and (second := self.atom(end + 1)):
                for number, other in ((value, second[2]), (second[1], name)):
                    if number in SCALE_OFFSETS and SCALE_NAME.match(other):
                        yield place, "seconds between time scales"
                if PART_NAME.match(name) and PART_NAME.match(second[2]):
                    yield place, "arithmetic on a split date"
        for at in range(len(self.tokens) - 3):
            if self.word(at) == "." and re.fullmatch(
                r"\w+_(?:mul|div|rem)(?:_euclid)?|(?:div|rem)_euclid", self.word(at + 1)
            ) and self.word(at + 2) == "(":
                argument = self.product(at + 3)
                if argument is None or argument[1] is None:
                    continue
                if COUNT_NAME.match(self.word(at - 1)) and argument[1] == 1_000:
                    yield self.tokens[at][3], "step between units"
                elif argument[1] in STEPS:
                    yield self.tokens[at][3], "step of 1e6 or 1e9"


def findings(text: str) -> list[tuple[int, str, str]]:
    """Line number, form and line of every hit."""
    code = without_tests(blank(text))
    lines = text.split("\n")
    found = {}
    for form, pattern in FORMS.items():
        for match in re.finditer(pattern, code):
            number = code.count("\n", 0, match.start()) + 1
            line = lines[number - 1].strip()
            if form == "split date built by hand":
                line = " ".join(match.group().split())
            found.setdefault((number, form), line)
    for place, form in Reader(code).findings():
        number = code.count("\n", 0, place) + 1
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
