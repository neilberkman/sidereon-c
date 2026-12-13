#!/usr/bin/env python3
"""RTKLIB demo5 references for Klobuchar carrier scaling and synthetic IONEX."""

import argparse
import hashlib
import json
import re
import struct
import subprocess
import sys
import tempfile
from pathlib import Path


HERE = Path(__file__).resolve().parent
RTKLIB_REVISION = "75a2e56275485b21a67bd35bc94bbeb8936e1a74"
FLAGS = ("-std=gnu99", "-O2", "-ffp-contract=off", "-fno-fast-math",
         "-ffunction-sections", "-fdata-sections", "-DORACLE_MATH_TAN")


def git(path, *args):
    return subprocess.check_output(["git", "-C", path, *args], text=True).strip()


def hex_from_bits(bits):
    return struct.unpack(">d", bytes.fromhex(bits[2:]))[0].hex()


def build_oracle(rtk, math, work):
    pntpos = (rtk / "pntpos.c").read_text()
    square, = re.findall(r"^#define SQR\(x\).*", pntpos, re.M)
    carrier, = re.findall(r"^\s+(dion\*=SQR\(FREQL1/freq\);)$", pntpos, re.M)
    (work / "pntpos_frequency.inc").write_text(f"{square}\n#define RTKLIB_SCALE_IONOSPHERE {carrier}\n")

    # The latitude hold regression lock uses the edge cell with the original
    # ray's obliquity. RTKLIB itself rejects that ray.
    ionex = (rtk / "ionex.c").read_text()
    before = "        if (!interptec(tec,i,posp,&vtec,&rms)) return 0;"
    assert ionex.count(before) == 1
    clamp = "        if ((opt&4) && posp[0]>tec->lats[0]*D2R) posp[0]=tec->lats[0]*D2R;\n"
    (work / "ionex_reference.inc").write_text(ionex.replace(before, clamp + before))

    subprocess.run(["cargo", "build", "--offline", "--release", "--locked",
                    "--manifest-path", math / "Cargo.toml", "--target-dir", work / "math"],
                   check=True)
    binary = work / "rtklib_iono_reference"
    strip = "-Wl,-dead_strip" if sys.platform == "darwin" else "-Wl,--gc-sections"
    subprocess.run(["cc", *FLAGS, "-I", rtk, "-I", work, "-include", math / "math.h", strip,
                    "-o", binary, HERE / "rtklib_iono_reference.c", rtk / "rtkcmn.c",
                    rtk / "trace.c", work / "math/release/libgeometry_oracle_math.a", "-lm", "-lpthread"],
                   check=True)
    return binary


def evaluate(binary, args, rows):
    data = "".join(" ".join(row) + "\n" for row in rows)
    result = subprocess.run([binary, *args], input=data, check=True, text=True, stdout=subprocess.PIPE)
    return [line.split() for line in result.stdout.splitlines()]


def broadcast_reference(binary, fixtures):
    media = json.loads((fixtures / "rtklib_media.json").read_text())
    cases = media["klobuchar_native"]
    fields = ("lat_deg", "lon_deg", "az_deg", "el_deg", "t_gps_s")
    rows = [[hex_from_bits(x) for x in
             [*(c[f"{field}_bits"] for field in fields), *c["alpha_bits"], *c["beta_bits"]]]
            for c in cases]
    result = {}
    for case, (l1, b1i) in zip(cases, evaluate(binary, [], rows), strict=True):
        if float.fromhex(l1) != float.fromhex(hex_from_bits(case["rtklib_delay_l1_m_bits"])):
            raise ValueError(f"Klobuchar L1 changed for {case['name']}")
        result[case["name"]] = float.fromhex(b1i).hex()
    return result


def fixed_columns(path):
    """Place the synthetic product's fields in the IONEX reference columns."""
    records = {"HGT1 / HGT2 / DHGT", "LAT1 / LAT2 / DLAT", "LON1 / LON2 / DLON",
               "LAT/LON1/LON2/DLON/H", "EPOCH OF CURRENT MAP"}
    lines = []
    for line in path.read_text().splitlines():
        if line.endswith("IONEX VERSION / TYPE"):
            line = line[:20] + "I" + line[21:]
        for record in records:
            if record not in line:
                continue
            fields = re.findall(r"[+-]?\d+(?:\.\d+)?", line.split(record)[0])
            if record == "EPOCH OF CURRENT MAP":
                prefix = "".join(f"{int(field):6d}" for field in fields)
            else:
                prefix = "  " + "".join(f"{float(field):6.1f}" for field in fields)
            line = f"{prefix:60s}{record}"
            break
        lines.append(line)
    return "\n".join(lines) + "\n"


def map_reference(binary, fixtures, work):
    golden = json.loads((fixtures / "ionex_golden.json").read_text())
    name = golden["ionex_file"]["name"]
    path = HERE / "fixtures/ionex" / name
    reference_product = work / name
    reference_product.write_text(fixed_columns(path))
    first, last = golden["ionex_file"]["map_epochs_s"]
    rows = []
    coverage = []
    for case in golden["cases"]:
        i = case["inputs"]
        epoch = i["epoch_s"]
        endpoint = 0 if epoch < first else 1 if epoch >= last else -1
        clamp = case["name"] == "low_el_lat_clamp"
        error = ("EPOCH_BEFORE_FIRST_MAP" if epoch < first else
                 "EPOCH_AFTER_LAST_MAP" if epoch > last else
                 "LATITUDE_OUT_OF_RANGE" if clamp else "NONE")
        coverage.append(error)
        rows.append([*(i[f"{key}_deg"] for key in ("lat", "lon", "az", "el")),
                     str(epoch), i["frequency_hz"], str(endpoint), str(int(clamp))])
    result = {}
    for case, error, (rtklib_ok, delay) in zip(
            golden["cases"], coverage, evaluate(binary, [reference_product], rows), strict=True):
        # iontec stops before the last map. The single-map iondelay result
        # at that node also defines the delay on a held last map.
        strict_ok = error == "NONE" and case["inputs"]["epoch_s"] != last
        if bool(int(rtklib_ok)) != strict_ok:
            raise ValueError(f"Unexpected RTKLIB coverage for {case['name']}")
        result[case["name"]] = {"coverage": error, "delay_m": float.fromhex(delay).hex()}
        if error == "LATITUDE_OUT_OF_RANGE":
            result[case["name"]]["regression_lock"] = "Latitude hold at the edge cell with the original ray obliquity"
    return hashlib.sha256(path.read_bytes()).hexdigest(), result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--rtklib-source", type=Path, required=True)
    parser.add_argument("--core-source", type=Path, required=True)
    args = parser.parse_args()
    rtk = args.rtklib_source.resolve() / "src"
    if git(rtk.parent, "rev-parse", "HEAD") != RTKLIB_REVISION or git(
            rtk.parent, "status", "--porcelain", "--untracked-files=all", "--", "src"):
        raise ValueError("Expected the clean RTKLIB demo5 reference revision")
    core = args.core_source.resolve()
    if git(core, "rev-parse", "HEAD") != (HERE / "CORE_REVISION").read_text().strip():
        raise ValueError("Unexpected sidereon-core revision")
    fixtures = core / "crates/sidereon-core/tests/fixtures"
    math = core / "crates/sidereon-core/fixtures-generators/portable-math"
    with tempfile.TemporaryDirectory() as scratch:
        binary = build_oracle(rtk, math, Path(scratch))
        b1i = broadcast_reference(binary, fixtures)
        product_sha256, maps = map_reference(binary, fixtures, Path(scratch))
        (status, exact_delay), = evaluate(binary, ["--fractional"], [
            ["0", "0", "0", "90", "631110600.5", "1575420000", "-1", "0"]
        ])
        if status != "1":
            raise ValueError("RTKLIB refused the fractional IONEX epoch")
        reference = {
            "rtklib": RTKLIB_REVISION,
            "libm": "0.2.16",
            "compiler_flags": " ".join([*FLAGS, "-include portable-math/math.h"]),
            "ionex_product_sha256": product_sha256,
            "klobuchar_b1i_m": b1i,
            "ionex": maps,
            "ionex_fractional_delay_bits": struct.pack(">d", float.fromhex(exact_delay)).hex(),
        }
    (HERE / "fixtures/rtklib_iono_reference.json").write_text(json.dumps(reference, indent=2) + "\n")


if __name__ == "__main__":
    main()
