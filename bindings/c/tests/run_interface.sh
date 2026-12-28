#!/usr/bin/env bash
# The coverage check and the shared interface cases of the engine.
#
#   run_interface.sh check    compare interface/coverage.tsv with the header
#   run_interface.sh cases    run the cases against the release library, which has
#                             to be built; further arguments are case ids
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
binding_root="$(cd "${here}/.." && pwd)"
repo_root="$(cd "${binding_root}/../.." && pwd)"

case "${1:-}" in
check)
    exec python3 "${here}/check_interface.py"
    ;;
cases)
    shift
    interface_dir="$(python3 "${here}/interface_files.py")"
    cd "${binding_root}"
    target_dir="$(cargo metadata --format-version 1 --quiet --no-deps \
        | python3 -c 'import json,sys; print(json.load(sys.stdin)["target_directory"])')"
    lib_dir="${target_dir}/release"
    cc -std=c11 -Wall -Wextra -Werror -ffp-contract=off \
        -I"${binding_root}/include" -I"${here}/interface" \
        "${here}/interface/main.c" \
        -L"${lib_dir}" -lsidereon -Wl,-rpath,"${lib_dir}" -lm \
        -o "${target_dir}/interface_cases"
    exec "${target_dir}/interface_cases" "${interface_dir}" \
        "${repo_root}/interface/case-exceptions.tsv" "$@"
    ;;
*)
    echo "usage: run_interface.sh check | cases [case id...]" >&2
    exit 2
    ;;
esac
