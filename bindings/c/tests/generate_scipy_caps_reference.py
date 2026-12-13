#!/usr/bin/env python3
"""SciPy trust-region and Shapiro–Wilk references for the C smoke cases."""

import argparse
import json
import subprocess
import sys
from pathlib import Path

import numpy as np
import scipy
from scipy.optimize import least_squares


HERE = Path(__file__).resolve().parent


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--core-source", type=Path, required=True)
    parser.add_argument("--contracted-netlib", action="store_true")
    args = parser.parse_args()
    core = args.core_source.resolve()
    revision = subprocess.check_output(["git", "-C", core, "rev-parse", "HEAD"], text=True).strip()
    if revision != (HERE / "CORE_REVISION").read_text().strip():
        raise ValueError("Unexpected sidereon-core revision")
    sys.path[:0] = [str(core / "crates" / name / "fixtures-generators")
                    for name in ("sidereon-core", "trust-region-least-squares")]
    from generate_normality import shapiro_bits
    from generate_trf_data_problem import bits_flat, linear_residual, poly_residual
    from netlib_reference import PACKAGES, reference_provenance, require_netlib
    from statistics_arithmetic import portable_math_provenance
    from statistics_reference import load_swilk, verify_netlib

    versions = {"numpy": np.__version__, "scipy": scipy.__version__}
    if versions != PACKAGES:
        raise ValueError(f"Expected {PACKAGES}, got {versions}")
    if args.contracted_netlib:
        require_netlib()
        linear_algebra = None
    else:
        linear_algebra = verify_netlib()
    swilk, swilk_provenance = load_swilk()

    t = np.array([0.0, 1.0, 2.0])
    a = np.column_stack((np.ones_like(t), t))
    b = np.array([1.0, 3.0, 5.0])

    def linear(rows):
        return least_squares(lambda x: linear_residual(a[rows], b[rows], len(rows), 2, x),
                             np.zeros(2), gtol=1e-10)

    solution = linear([0, 1, 2])
    polynomial = least_squares(lambda x: poly_residual(t, b, x), np.zeros(2), gtol=1e-10)
    drops = [linear([j for j in range(3) if i != j]) for i in range(3)]
    provenance = (reference_provenance() if args.contracted_netlib else
                  {**versions, **portable_math_provenance(), "linear_algebra": linear_algebra})
    del provenance["portable_math_shim"]["intercepted_functions"]
    result = {
        "reference": {
            **provenance,
            "shapiro_wilk": swilk_provenance,
            "solver": "SciPy least_squares, trf, 2-point, ftol=xtol=1e-8, gtol=1e-10",
        },
        "trls_success": bool(solution.success),
        "trls_x": bits_flat(solution.x),
        "trls_cost": bits_flat(solution.cost),
        "trls_residuals": bits_flat(solution.fun),
        "trls_polynomial_x": bits_flat(polynomial.x),
        "trls_drop_cost_delta": bits_flat([drop.cost - solution.cost for drop in drops]),
        "trls_drop_x": bits_flat([drop.x for drop in drops]),
        "shapiro_wilk": shapiro_bits(np.array([2., 4., 4., 4., 5., 5., 7., 9.]), swilk),
    }
    print(json.dumps(result, indent=2, sort_keys=True))


if __name__ == "__main__":
    main()
