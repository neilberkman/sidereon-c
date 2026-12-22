#!/usr/bin/env python3
"""Check that refused calls leave no output of the C interface unwritten.

The public header is the table: every exported function with an output takes
part. A generated C program calls each one with null inputs, first with every
output present and then with one output after the other null. Both rounds run
with zero scalars and with scalars out of range (NaN and the largest integer;
sizes stay zero).
Outputs hold a fill pattern before each call. After a call that returns a
failure status, every output that was passed must have been written.

Two kinds of output are not checked. A buffer that a length argument follows
has length zero here. The arrays named in COUNTED have as many entries as an
input count or one shared length says, which is zero here as well.
"""

from __future__ import annotations

import argparse
import re
import subprocess
import sys
from pathlib import Path

# Functions whose outputs are arrays with one entry per input element or with
# one length for several outputs.
COUNTED = {
    "sidereon_bounded_ils_search",
    "sidereon_broadcast_emission_media_batch_at_j2000_s",
    "sidereon_broadcast_emission_media_batch_at_j2000_s_v2",
    "sidereon_broadcast_observable_states_at_j2000_s",
    "sidereon_broadcast_observable_states_at_shared_j2000_s",
    "sidereon_broadcast_observables_batch",
    "sidereon_broadcast_observables_batch_with_media",
    "sidereon_dted_terrain_height_batch_m",
    "sidereon_ephemeris_source_observables_batch",
    "sidereon_ephemeris_source_observables_batch_with_media",
    "sidereon_gnss_attitude_batch",
    "sidereon_gnss_attitude_batch_with_turn_timing",
    "sidereon_gnss_attitude_provider_attitude_batch",
    "sidereon_gnss_attitude_provider_evaluation_batch",
    "sidereon_inertial_simulate_increments",
    "sidereon_inertial_simulate_trajectory",
    "sidereon_ionex_slant_delay_results_at_instants",
    "sidereon_ionex_slant_delay_results_at_instants_v2",
    "sidereon_ionex_slant_delays",
    "sidereon_ionex_slant_delays_v2",
    "sidereon_lambda_ils_search",
    "sidereon_lambda_ils_search_with_options",
    "sidereon_lnav_encode",
    "sidereon_mmap_terrain_height_batch",
    "sidereon_mmap_terrain_orthometric_height_batch",
    "sidereon_orekit_gnss_attitude_provider_attitude_batch",
    "sidereon_precise_ephemeris_interpolant_observable_states_at_j2000_s",
    "sidereon_precise_ephemeris_interpolant_observable_states_at_shared_j2000_s",
    "sidereon_precise_ephemeris_samples_observable_states_at_j2000_s",
    "sidereon_precise_ephemeris_samples_observable_states_at_shared_j2000_s",
    "sidereon_precise_ephemeris_samples_predict_ranges",
    "sidereon_sigmas",
    "sidereon_sp3_emission_media_batch_at_j2000_s",
    "sidereon_sp3_emission_media_batch_at_j2000_s_v2",
    "sidereon_sp3_observable_states_at_j2000_s",
    "sidereon_sp3_observable_states_at_shared_j2000_s",
    "sidereon_sp3_observables_batch",
    "sidereon_sp3_observables_batch_with_media",
    "sidereon_sp3_predict_ranges",
    "sidereon_station_tide_displacement_batch",
    "sidereon_sun_moon_ecef_batch",
    "sidereon_sun_moon_eci_batch",
    "sidereon_weight_vector",
}

# Released by the function, so a filled structure is not a valid argument.
RELEASES_ITS_ARGUMENT = {
    "sidereon_dense_output_free",
    "sidereon_sidereal_filter_output_free",
}

# Outputs whose name does not begin with `out`.
OTHER_OUTPUTS = {
    "departures_required",
    "departures_written",
    "has_value",
    "present",
    "records",
    "rejected",
}

MAX_OUTPUTS = 16

PRELUDE = """#include "sidereon.h"
#include <math.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/wait.h>
#include <unistd.h>

#define STORAGE 65536
#define MAX_OUTPUTS 16

static unsigned char *storage[MAX_OUTPUTS];

static void fill(void) {
    for (int i = 0; i < MAX_OUTPUTS; i++) {
        if (!storage[i]) storage[i] = aligned_alloc(64, STORAGE);
        if (!storage[i]) abort();
        memset(storage[i], 0xA5, STORAGE);
    }
}

/* 0 for scalars of zero, 1 for scalars out of range. */
static int out_of_range;

static int written(int index) {
    for (int k = 0; k < STORAGE; k++)
        if (storage[index][k] != 0xA5) return 1;
    return 0;
}

"""

MAIN = """
int main(void) {
    int failures = 0;
    for (size_t i = 0; i < sizeof rows / sizeof *rows; i++) {
        const struct Row *row = &rows[i];
        fflush(stdout);
        pid_t child = fork();
        if (child < 0) return 2;
        if (child == 0) {
            int bad = 0;
            alarm(60);
            for (int round = 0; round < 2 * (row->count + 1); round++) {
                int null = round / 2 - 1;
                out_of_range = round % 2;
                fill();
                int status = row->call(null);
                if (status == 0) continue;
                for (int j = 0; j < row->count; j++) {
                    if (j == null || !row->checked[j] || written(j)) continue;
                    printf("%s: %s not written, status %d, null output: %s\\n", row->name,
                           row->outputs[j], status, null < 0 ? "none" : row->outputs[null]);
                    bad = 1;
                }
            }
            fflush(stdout);
            _exit(bad);
        }
        int status = 0;
        if (waitpid(child, &status, 0) != child) return 2;
        if (!WIFEXITED(status)) printf("%s: ended by signal %d\\n", row->name, WTERMSIG(status));
        if (status != 0) failures++;
    }
    printf("output initialization: %zu functions, %d failed\\n", sizeof rows / sizeof *rows,
           failures);
    return failures != 0;
}
"""

DECLARATION = re.compile(
    r"(?:^|\n)((?:enum |struct |const )?\w+(?: \*+| \*const \*|\s))"
    r"(sidereon_\w+)\(([^;{]*?)\);",
    re.S,
)
PARAMETER = re.compile(r"(.*?)(\w+)(\[[^\]]*\])?$")
LARGEST = {
    "bool": "1",
    "int8_t": "INT8_MAX",
    "int16_t": "INT16_MAX",
    "int32_t": "INT32_MAX",
    "int64_t": "INT64_MAX",
    "uint8_t": "UINT8_MAX",
    "uint16_t": "UINT16_MAX",
    "uint32_t": "UINT32_MAX",
    "uint64_t": "UINT64_MAX",
}
LENGTH = re.compile(r"len|count|capacity|size|cap$")


def generate(header: str) -> str:
    text = re.sub(r"/\*.*?\*/", "", header, flags=re.S)
    text = re.sub(r"^\s*#.*?(?<!\\)$", "", text, flags=re.M)
    calls: list[str] = []
    rows: list[str] = []
    seen: set[str] = set()
    for match in DECLARATION.finditer(text):
        returned, name = match[1].strip(), match[2]
        seen.add(name)
        listed = " ".join(match[3].split())
        if "Status" not in returned or listed == "void" or "(*" in listed:
            continue
        if name in RELEASES_ITS_ARGUMENT:
            continue
        parameters = [part.strip() for part in listed.split(",")]
        arguments: list[str] = []
        outputs: list[tuple[str, bool]] = []
        for position, parameter in enumerate(parameters):
            parts = PARAMETER.match(parameter)
            assert parts, parameter
            kind, argument, array = parts[1].strip(), parts[2], parts[3]
            following = parameters[position + 1] if position + 1 < len(parameters) else "*"
            if kind.endswith("*") or array:
                read_only = kind.startswith("const") and kind.count("*") == 1
                output = argument.startswith("out") or argument in OTHER_OUTPUTS
                if read_only or not output:
                    arguments.append("0")
                    continue
                sized = "*" not in following and LENGTH.search(following.split()[-1])
                checked = not (kind.startswith("char") or sized or name in COUNTED)
                pointer = kind + "*" if array else kind
                index = len(outputs)
                arguments.append(f"({pointer})(null == {index} ? 0 : storage[{index}])")
                outputs.append((argument, checked))
            elif re.match(r"(struct )?Sidereon\w+$", kind):
                arguments.append(f"(({kind}){{0}})")
            elif kind in ("float", "double"):
                arguments.append(f"({kind})(out_of_range ? NAN : 0.0)")
            elif kind in ("size_t", "uintptr_t"):
                arguments.append("0")
            else:
                arguments.append(f"({kind})(out_of_range ? {LARGEST.get(kind, '0')} : 0)")
        if not outputs:
            continue
        if len(outputs) > MAX_OUTPUTS:
            raise SystemExit(f"{name}: more than {MAX_OUTPUTS} outputs")
        calls.append(
            f"static int call_{len(calls)}(int null) {{\n    (void)null;\n"
            f"    return (int){name}({', '.join(arguments)});\n}}\n"
        )
        names = ", ".join(f'"{output_name}"' for output_name, _ in outputs)
        checks = ", ".join(str(int(checked)) for _, checked in outputs)
        rows.append(
            f'    {{"{name}", call_{len(rows)}, {len(outputs)}, {{{names}}}, {{{checks}}}}},\n'
        )
    unknown = (COUNTED | RELEASES_ITS_ARGUMENT) - seen
    if unknown:
        raise SystemExit(f"not in the header: {', '.join(sorted(unknown))}")
    table = (
        "struct Row {\n    const char *name;\n    int (*call)(int);\n    int count;\n"
        "    const char *outputs[MAX_OUTPUTS];\n    int checked[MAX_OUTPUTS];\n};\n\n"
        "static const struct Row rows[] = {\n" + "".join(rows) + "};\n"
    )
    return PRELUDE + "".join(calls) + "\n" + table + MAIN


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--header", type=Path, required=True)
    parser.add_argument("--lib-dir", type=Path, required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    options = parser.parse_args()
    source = options.work_dir / "output_initialization.c"
    program = options.work_dir / "output_initialization"
    source.write_text(generate(options.header.read_text(encoding="utf-8")), encoding="utf-8")
    subprocess.run(
        ["cc", "-std=c11", "-D_DEFAULT_SOURCE", "-D_DARWIN_C_SOURCE", "-O0",
         f"-I{options.header.parent}", str(source), f"-L{options.lib_dir}", "-lsidereon",
         f"-Wl,-rpath,{options.lib_dir}", "-lm", "-o", str(program)],
        check=True,
    )
    return subprocess.run([str(program)], check=False).returncode


if __name__ == "__main__":
    sys.exit(main())
