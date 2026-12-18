#!/usr/bin/env python3
"""Transcribe independent RTKLIB, Orekit and Skyfield reference outputs."""

import hashlib
import json
import math
import struct
from datetime import datetime, timedelta
from pathlib import Path

from generator_support import core_fixtures_dir, revision_comment


def f64(bits):
    return struct.unpack(">d", bytes.fromhex(bits))[0]


def hex_vector(values):
    return "{ " + ", ".join(f64(value).hex() for value in values) + " }"


def bits_vector(values):
    return "{ " + ", ".join(f"UINT64_C(0x{value})" for value in values) + " }"


def emit_ionex(write, oracle, fixtures):
    provenance = oracle["provenance"]
    write(f"/* RTKLIB demo5 {provenance['commit']} iontec option 0, libm {provenance['libm']}")
    write(f" * {provenance['compiler_flags']} */")
    product = next(
        product for product in oracle["products"]
        if product["file"] == "COD0OPSFIN_20240010000_01D_01H_GIM_trim.INX"
    )
    digest = hashlib.sha256((fixtures / "ionex" / product["file"]).read_bytes()).hexdigest()
    if digest != product["sha256"]:
        raise ValueError(f"IONEX product digest differs from RTKLIB reference: {product['file']}")
    write("typedef struct {")
    write("    uint64_t utc_nanos;")
    write("    double angles_deg[4];")
    write("    uint64_t delay_bits[3];")
    write("} RtklibIonexReference;")
    write("static const RtklibIonexReference IONEX_REFERENCE[] = {")
    angle_scale = math.pi / 180
    count = 0
    for row in product["cases"]:
        lat, lon, height, az, el = map(f64, row["in"])
        angles = (lat, lon, az, el)
        degrees = tuple(angle / angle_scale for angle in angles)
        if row["iontec"] != 1 or height != 0:
            continue
        # The strict policy requires an interior cell with all four nodes.
        if not row["cells"] or not all(cell[-1] == 1 for cell in row["cells"]):
            continue
        if not all(degree * angle_scale == angle for degree, angle in zip(degrees, angles)):
            continue
        whole, _, nanos = row["t"]
        deg = ", ".join(degree.hex() for degree in degrees)
        if "rescode" in row:
            rescode = row["rescode"]
            if [entry[1] for entry in rescode] != oracle["frequencies_hz"]:
                raise ValueError("IONEX reference rescode frequencies do not match oracle frequencies_hz")
            delays = [entry[2] for entry in rescode]
        else:
            delays = row["delay"]
        write(f"    {{ UINT64_C({whole * 10**9 + nanos}), {{ {deg} }}, {bits_vector(delays)} }},")
        count += 1
    if count == 0:
        raise ValueError("IONEX reference has no compatible interpolation cases")
    write("};")
    write(f"static const double IONEX_REFERENCE_FREQUENCIES[] = {hex_vector(oracle['frequencies_hz'])};")


def emit_propagation(write, oracle, _fixtures):
    write(f"/* Orekit {oracle['orekit']} NumericalPropagator with Hipparchus {oracle['hipparchus']} DP853. */")
    arc = next(case for case in oracle["cases"] if case["name"] == "j2")
    write(f"static const double OREKIT_J2_POSITION[3] = {hex_vector(arc['position_km'])};")
    write(f"static const double OREKIT_J2_VELOCITY[3] = {hex_vector(arc['velocity_km_s'])};")
    write("static const struct {")
    write("    double tdb_s;")
    write("    uint64_t position_bits[3], velocity_bits[3];")
    write("} OREKIT_J2_ARC[] = {")
    for sample in arc["samples"]:
        write(f"    {{ {f64(sample['tdb_s']).hex()},")
        write(f"      {bits_vector(sample['position_km'])},")
        write(f"      {bits_vector(sample['velocity_km_s'])} }},")
    write("};")


def emit_doppler(write, oracle, _fixtures):
    write(f"/* Skyfield {oracle['skyfield']} frame_latlon_and_rates with NumPy {oracle['numpy']}.")
    write(f" * {oracle['numpy_contraction']}, {oracle['flexiblas_backend']} BLAS. */")
    write("typedef struct {")
    write("    int year, month, day, hour, minute;")
    write("    double second;")
    write("    double position[3], velocity[3], station[3], frequency;")
    write("    uint64_t range_rate_bits, ratio_bits, shift_bits;")
    write("} SkyfieldDopplerReference;")
    write("static const SkyfieldDopplerReference SKYFIELD_DOPPLER[] = {")
    for row in oracle["doppler"]:
        utc = datetime(1970, 1, 1) + timedelta(microseconds=row["unix_us"])
        second = utc.second + utc.microsecond / 1e6
        write(f"    {{ {utc.year}, {utc.month}, {utc.day}, {utc.hour}, {utc.minute}, {second.hex()},")
        write(f"      {hex_vector(row['position_km'])}, {hex_vector(row['velocity_km_s'])},")
        write(f"      {hex_vector(row['station_deg_deg_km'])}, {f64(row['frequency_hz']).hex()},")
        fields = ("range_rate_km_s", "doppler_ratio", "doppler_hz")
        write("      " + ", ".join(f"UINT64_C(0x{row[key]})" for key in fields) + " },")
    write("};")


def main():
    fixtures = Path(core_fixtures_dir())
    lines = [revision_comment(), "#ifndef SIDEREON_NUMERICAL_REFERENCE_H",
             "#define SIDEREON_NUMERICAL_REFERENCE_H", "", "#include <stdint.h>", ""]
    for name, emit in (
        ("ionex/rtklib_iontec_oracle.json", emit_ionex),
        ("numerical/orekit_numerical.json", emit_propagation),
        ("skyfield_events.json", emit_doppler),
    ):
        emit(lines.append, json.loads((fixtures / name).read_text()), fixtures)
        lines.append("")
    lines.append("#endif")
    Path(__file__).with_name("numerical_reference.h").write_text("\n".join(lines) + "\n")


if __name__ == "__main__":
    main()
