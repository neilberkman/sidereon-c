#!/usr/bin/env bash
# Deterministic CI gate for the generated public header and current C ABI.
# The exhaustive run_smoke.sh remains available locally; this focused gate uses
# only fixtures committed to this repository so it can run on every CI host.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
binding_root="$(cd "${here}/.." && pwd)"

cd "${binding_root}"
python3 "${here}/check_time_conversions.py"
"${here}/run_interface.sh" check
cargo build --release
"${here}/run_interface.sh" cases

target_dir="$(cargo metadata --format-version 1 --quiet \
    | python3 -c 'import json,sys; print(json.load(sys.stdin)["target_directory"])')"
lib_dir="${target_dir}/release"
python3 "${here}/gen_sp3_terminal_record_fixture.py" \
    --output "${target_dir}/sp3_terminal_record_fixture.h"
generated_header="${lib_dir}/sidereon.generated.h"

cc -std=c11 -Wall -Wextra -Werror -ffp-contract=off \
    -I"${binding_root}/include" \
    "${here}/ppp_velocity_smoke.c" \
    -L"${lib_dir}" -lsidereon -Wl,-rpath,"${lib_dir}" -lm \
    -o "${target_dir}/ppp_velocity_smoke_ci"
"${target_dir}/ppp_velocity_smoke_ci"

cc -std=c11 -Wall -Wextra -Werror -ffp-contract=off \
    -I"${binding_root}/include" -I"${here}" \
    "${here}/ppp_solve_lookup_smoke.c" \
    -L"${lib_dir}" -lsidereon -Wl,-rpath,"${lib_dir}" -lm \
    -o "${target_dir}/ppp_solve_lookup_smoke_ci"
"${target_dir}/ppp_solve_lookup_smoke_ci" \
    "${here}/fixtures/sp3/made_up_day_20201770000_01D_05M.sp3"

cbindgen --quiet --config cbindgen.toml --crate sidereon-c --output "${generated_header}"
if ! cmp -s include/sidereon.h "${generated_header}"; then
    echo "committed sidereon.h differs from cbindgen output" >&2
    diff -u include/sidereon.h "${generated_header}" >&2 || true
    exit 1
fi

cc -std=c11 -Wall -Wextra -Werror -ffp-contract=off \
    -I"${binding_root}/include" \
    "${here}/tdm_parity_smoke.c" \
    -L"${lib_dir}" -lsidereon -Wl,-rpath,"${lib_dir}" -lm \
    -o "${target_dir}/tdm_parity_smoke_ci"
"${target_dir}/tdm_parity_smoke_ci" "${here}/fixtures/tdm/annex_e_18.kvn"

cc -std=c11 -Wall -Wextra -Werror -ffp-contract=off \
    -I"${binding_root}/include" \
    "${here}/rinex_obs_complete_smoke.c" \
    -L"${lib_dir}" \
    -lsidereon \
    -Wl,-rpath,"${lib_dir}" \
    -lm \
    -o "${target_dir}/rinex_obs_complete_smoke_ci"
"${target_dir}/rinex_obs_complete_smoke_ci" \
    "${here}/fixtures/obs/ESBC00DNK_R_20201770000_01D_30S_MO_trim.rnx" \
    "${here}/fixtures/obs/rinex211_table_a7_example.rnx" \
    "${here}/fixtures/obs/WTZZ00DEU_R_20201770000_01D_30S_MO_120epoch.rnx"

cc -std=c11 -Wall -Wextra -Werror -ffp-contract=off \
    -I"${binding_root}/include" \
    "${here}/sbas_prn_smoke.c" \
    -L"${lib_dir}" \
    -lsidereon \
    -Wl,-rpath,"${lib_dir}" \
    -lm \
    -o "${target_dir}/sbas_prn_smoke_ci"
"${target_dir}/sbas_prn_smoke_ci"

cc -std=c11 -Wall -Wextra -Werror -ffp-contract=off \
    -I"${binding_root}/include" \
    "${here}/version_smoke.c" \
    -L"${lib_dir}" \
    -lsidereon \
    -Wl,-rpath,"${lib_dir}" \
    -lm \
    -o "${target_dir}/version_smoke_ci"
"${target_dir}/version_smoke_ci"

cc -std=c11 -Wall -Wextra -Werror -ffp-contract=off \
    -I"${binding_root}/include" \
    "${here}/raw_out_initialization_smoke.c" \
    -L"${lib_dir}" \
    -lsidereon \
    -Wl,-rpath,"${lib_dir}" \
    -lm \
    -o "${target_dir}/raw_out_initialization_smoke_ci"
"${target_dir}/raw_out_initialization_smoke_ci"

cc -std=c11 -Wall -Wextra -Werror -ffp-contract=off \
    -I"${binding_root}/include" \
    "${here}/ssr_message_smoke.c" \
    -L"${lib_dir}" \
    -lsidereon \
    -Wl,-rpath,"${lib_dir}" \
    -lm \
    -o "${target_dir}/ssr_message_smoke_ci"
"${target_dir}/ssr_message_smoke_ci"

cc -std=c11 -Wall -Wextra -Werror -ffp-contract=off \
    -I"${binding_root}/include" \
    "${here}/source_localization_1_1_smoke.c" \
    -L"${lib_dir}" \
    -lsidereon \
    -Wl,-rpath,"${lib_dir}" \
    -lm \
    -o "${target_dir}/source_localization_1_1_smoke_ci"
"${target_dir}/source_localization_1_1_smoke_ci"

cc -std=c11 -Wall -Wextra -Werror -ffp-contract=off \
    -I"${binding_root}/include" \
    "${here}/attested_open_surface_smoke.c" \
    -L"${lib_dir}" \
    -lsidereon \
    -Wl,-rpath,"${lib_dir}" \
    -lm \
    -o "${target_dir}/attested_open_surface_smoke_ci"
"${target_dir}/attested_open_surface_smoke_ci"

cc -std=c11 -Wall -Wextra -Werror -ffp-contract=off \
    -I"${binding_root}/include" \
    "${here}/exact_cache_single_flight_surface_smoke.c" \
    -L"${lib_dir}" \
    -lsidereon \
    -Wl,-rpath,"${lib_dir}" \
    -lm \
    -o "${target_dir}/exact_cache_single_flight_surface_smoke_ci"
"${target_dir}/exact_cache_single_flight_surface_smoke_ci"

cc -std=c11 -Wall -Wextra -Werror -ffp-contract=off \
    -I"${binding_root}/include" \
    "${here}/data_distribution_smoke.c" \
    -L"${lib_dir}" \
    -lsidereon \
    -Wl,-rpath,"${lib_dir}" \
    -lm \
    -o "${target_dir}/data_distribution_smoke_ci"
"${target_dir}/data_distribution_smoke_ci"

cc -std=c11 -Wall -Wextra -Werror -ffp-contract=off \
    -I"${binding_root}/include" \
    "${here}/publication_resilience_smoke.c" \
    -L"${lib_dir}" \
    -lsidereon \
    -Wl,-rpath,"${lib_dir}" \
    -lm \
    -o "${target_dir}/publication_resilience_smoke_ci"
"${target_dir}/publication_resilience_smoke_ci"

cc -std=c11 -Wall -Wextra -Werror -ffp-contract=off \
    -I"${binding_root}/include" \
    -I"${target_dir}" \
    "${here}/sp3_exact_smoke.c" \
    -L"${lib_dir}" \
    -lsidereon \
    -Wl,-rpath,"${lib_dir}" \
    -lm \
    -o "${target_dir}/sp3_exact_smoke_ci"
"${target_dir}/sp3_exact_smoke_ci" \
    "${here}/fixtures/sp3/GRG0MGXFIN_20201760000_01D_15M_ORB.SP3" \
    "${here}/fixtures/sp3/IGS0OPSFIN_20261200945_02H30M_15M_ORB.SP3"

cc -std=c11 -Wall -Wextra -Werror -ffp-contract=off \
    -I"${binding_root}/include" \
    "${here}/sp3_accuracy_rounding_smoke.c" \
    -L"${lib_dir}" \
    -lsidereon \
    -Wl,-rpath,"${lib_dir}" \
    -lm \
    -o "${target_dir}/sp3_accuracy_rounding_smoke_ci"
"${target_dir}/sp3_accuracy_rounding_smoke_ci" \
    "${here}/fixtures/sp3_accuracy_306/A-velocity.sp3" \
    "${here}/fixtures/sp3_accuracy_306/B-velocity.sp3" \
    "${here}/fixtures/sp3_accuracy_306/A-unbased.sp3" \
    "${here}/fixtures/sp3_accuracy_306/B-based.sp3"

cc -std=c11 -Wall -Wextra -Werror -ffp-contract=off \
    -I"${binding_root}/include" \
    "${here}/rinex_qc_interval_smoke.c" \
    -L"${lib_dir}" \
    -lsidereon \
    -Wl,-rpath,"${lib_dir}" \
    -lm \
    -o "${target_dir}/rinex_qc_interval_smoke_ci"
"${target_dir}/rinex_qc_interval_smoke_ci" \
    "${here}/fixtures/obs/ESBC00DNK_R_20201770000_01D_30S_MO_trim.rnx"

cc -std=c11 -Wall -Wextra -Werror -ffp-contract=off \
    -I"${binding_root}/include" \
    "${here}/rinex_qc_finding_details_smoke.c" \
    -L"${lib_dir}" \
    -lsidereon \
    -Wl,-rpath,"${lib_dir}" \
    -o "${target_dir}/rinex_qc_finding_details_smoke_ci"
"${target_dir}/rinex_qc_finding_details_smoke_ci" \
    "${here}/fixtures/obs/algo0010_2015001_v1_trim.rnx" \
    "${here}/fixtures/obs/ESBC00DNK_R_20201770000_01D_30S_MO_trim.rnx" \
    "${here}/fixtures/obs/rinex211_table_a7_example.rnx" \
    "${here}/fixtures/obs/crinex_event_clocks_v3.rnx" \
    "${here}/fixtures/nav/BRD400DLR_S_20261800000_01H_MN_trim.rnx" \
    "${here}/fixtures/nav/BRDC00GOP_R_20210010000_01D_MN.rnx"

cc -std=c11 -Wall -Wextra -Werror -ffp-contract=off \
    -I"${binding_root}/include" \
    "${here}/window_continuity_smoke.c" \
    -L"${lib_dir}" \
    -lsidereon \
    -Wl,-rpath,"${lib_dir}" \
    -lm \
    -o "${target_dir}/window_continuity_smoke_ci"
"${target_dir}/window_continuity_smoke_ci" \
    "${here}/fixtures/sp3/igs21114.sp3"

cc -std=c11 -Wall -Wextra -Werror -ffp-contract=off \
    -I"${binding_root}/include" \
    "${here}/sp3_interpolation_smoke.c" \
    -L"${lib_dir}" \
    -lsidereon \
    -Wl,-rpath,"${lib_dir}" \
    -lm \
    -o "${target_dir}/sp3_interpolation_smoke_ci"
"${target_dir}/sp3_interpolation_smoke_ci" \
    "${here}/fixtures/sp3/GAP_G01_20201760000_15M.sp3"

cc -std=c11 -Wall -Wextra -Werror -ffp-contract=off \
    -I"${binding_root}/include" \
    "${here}/fixed_policy_smoke.c" \
    -L"${lib_dir}" \
    -lsidereon \
    -Wl,-rpath,"${lib_dir}" \
    -lm \
    -o "${target_dir}/fixed_policy_smoke_ci"
"${target_dir}/fixed_policy_smoke_ci"

cc -std=c11 -Wall -Wextra -Werror -ffp-contract=off \
    -I"${binding_root}/include" \
    "${here}/rinex_nav_clock_smoke.c" \
    -L"${lib_dir}" \
    -lsidereon \
    -Wl,-rpath,"${lib_dir}" \
    -lm \
    -o "${target_dir}/rinex_nav_clock_smoke_ci"
"${target_dir}/rinex_nav_clock_smoke_ci" \
    "${here}/fixtures/nav/ESBC00DNK_R_20201770000_01D_MN.rnx" \
    "${here}/fixtures/clk/synthetic_rinex_clock.clk"

cc -std=c11 -Wall -Wextra -Werror -ffp-contract=off \
    -I"${binding_root}/include" \
    "${here}/clock_header_field_public_smoke.c" \
    -L"${lib_dir}" \
    -lsidereon \
    -Wl,-rpath,"${lib_dir}" \
    -o "${target_dir}/clock_header_field_public_smoke_ci"
"${target_dir}/clock_header_field_public_smoke_ci" \
    "${here}/fixtures/clk/lossless/rinex_clock304_table_a17.clk" \
    "${here}/fixtures/clk/lossless/rinex_clock304_table_a18.clk"

cc -std=c11 -Wall -Wextra -Werror -ffp-contract=off \
    -I"${binding_root}/include" \
    "${here}/rinex_rtk_dted_smoke.c" \
    -L"${lib_dir}" \
    -lsidereon \
    -Wl,-rpath,"${lib_dir}" \
    -lm \
    -o "${target_dir}/rinex_rtk_dted_smoke_ci"
"${target_dir}/rinex_rtk_dted_smoke_ci" \
    "${here}/fixtures/sp3/made_up_day_20201770000_01D_05M.sp3" \
    "${here}/fixtures/obs/WTZR00DEU_R_20201770000_01D_30S_MO_120epoch.rnx" \
    "${here}/fixtures/obs/WTZZ00DEU_R_20201770000_01D_30S_MO_120epoch.rnx" \
    "${here}/fixtures/dted/tiles"

cc -std=c11 -Wall -Wextra -Werror -ffp-contract=off \
    -I"${binding_root}/include" \
    "${here}/format_contracts_smoke.c" \
    -L"${lib_dir}" \
    -lsidereon \
    -Wl,-rpath,"${lib_dir}" \
    -lm \
    -o "${target_dir}/format_contracts_smoke_ci"
"${target_dir}/format_contracts_smoke_ci" \
    "${here}/fixtures/antex/igs20_wettzell_trim.atx"

cc -std=c11 -Wall -Wextra -Werror -ffp-contract=off \
    -I"${binding_root}/include" \
    "${here}/inertial_tides_ssr_v2_smoke.c" \
    -L"${lib_dir}" \
    -lsidereon \
    -Wl,-rpath,"${lib_dir}" \
    -lm \
    -o "${target_dir}/inertial_tides_ssr_v2_smoke_ci"
"${target_dir}/inertial_tides_ssr_v2_smoke_ci" \
    "${here}/fixtures/nav/ESBC00DNK_R_20201770000_01D_MN.rnx" \
    "${here}/fixtures/ssr/BRDC00WRD_S_20261820000_G30_G31.rnx"

cc -std=c11 -Wall -Wextra -Werror -ffp-contract=off \
    -I"${binding_root}/include" \
    "${here}/omm_value_smoke.c" \
    -L"${lib_dir}" \
    -lsidereon \
    -Wl,-rpath,"${lib_dir}" \
    -lm \
    -o "${target_dir}/omm_value_smoke_ci"
"${target_dir}/omm_value_smoke_ci" "${here}/fixtures/omm/24876.kvn"

cc -std=c11 -Wall -Wextra -Werror -ffp-contract=off \
    -I"${binding_root}/include" \
    "${here}/omm_array_smoke.c" \
    -L"${lib_dir}" \
    -lsidereon \
    -Wl,-rpath,"${lib_dir}" \
    -lm \
    -o "${target_dir}/omm_array_smoke_ci"
"${target_dir}/omm_array_smoke_ci" \
    "${here}/fixtures/omm/25544.json" \
    "${here}/fixtures/omm/24876.xml" \
    "${here}/fixtures/omm/24876.kvn"

cc -std=c11 -Wall -Wextra -Werror -ffp-contract=off \
    -I"${binding_root}/include" \
    "${here}/ppp_tec_smoke.c" \
    -L"${lib_dir}" \
    -lsidereon \
    -Wl,-rpath,"${lib_dir}" \
    -lm \
    -o "${target_dir}/ppp_tec_smoke_ci"
"${target_dir}/ppp_tec_smoke_ci"

cc -std=c11 -Wall -Wextra -Werror -ffp-contract=off \
    -I"${binding_root}/include" \
    "${here}/ppp_raim_smoke.c" \
    -L"${lib_dir}" \
    -lsidereon \
    -Wl,-rpath,"${lib_dir}" \
    -lm \
    -o "${target_dir}/ppp_raim_smoke_ci"
"${target_dir}/ppp_raim_smoke_ci"

cc -std=c11 -Wall -Wextra -Werror -ffp-contract=off \
    -I"${binding_root}/include" -I"${here}" \
    "${here}/ppp_raim_fde_smoke.c" \
    -L"${lib_dir}" \
    -lsidereon \
    -Wl,-rpath,"${lib_dir}" \
    -lm \
    -o "${target_dir}/ppp_raim_fde_smoke_ci"
"${target_dir}/ppp_raim_fde_smoke_ci" \
    "${here}/fixtures/sp3/made_up_day_20201770000_01D_05M.sp3"

cc -std=c11 -Wall -Wextra -Werror -ffp-contract=off \
    -I"${binding_root}/include" \
    "${here}/ppp_cycle_slip_smoke.c" \
    -L"${lib_dir}" \
    -lsidereon \
    -Wl,-rpath,"${lib_dir}" \
    -lm \
    -o "${target_dir}/ppp_cycle_slip_smoke_ci"
"${target_dir}/ppp_cycle_slip_smoke_ci"

cc -std=c11 -Wall -Wextra -Werror -ffp-contract=off \
    -I"${binding_root}/include" \
    "${here}/ppp_prep_smoke.c" \
    -L"${lib_dir}" \
    -lsidereon \
    -Wl,-rpath,"${lib_dir}" \
    -lm \
    -o "${target_dir}/ppp_prep_smoke_ci"
"${target_dir}/ppp_prep_smoke_ci"

cc -std=c11 -Wall -Wextra -Werror -ffp-contract=off \
    -I"${binding_root}/include" \
    "${here}/ppp_kinematic_smoke.c" \
    -L"${lib_dir}" \
    -lsidereon \
    -Wl,-rpath,"${lib_dir}" \
    -lm \
    -o "${target_dir}/ppp_kinematic_smoke_ci"
"${target_dir}/ppp_kinematic_smoke_ci" \
    "${here}/fixtures/sp3/made_up_day_20201770000_01D_05M.sp3"

cc -std=c11 -Wall -Wextra -Werror -ffp-contract=off \
    -I"${binding_root}/include" \
    "${here}/ephemeris_functions_smoke.c" \
    -L"${lib_dir}" \
    -lsidereon \
    -Wl,-rpath,"${lib_dir}" \
    -lm \
    -o "${target_dir}/ephemeris_functions_smoke_ci"
"${target_dir}/ephemeris_functions_smoke_ci" \
    "${here}/fixtures/sp3/GRG0MGXFIN_20201760000_01D_15M_ORB.SP3"

cc -std=c11 -Wall -Wextra -Werror -ffp-contract=off \
    -I"${binding_root}/include" "${here}/orbit_functions_smoke.c" \
    -L"${lib_dir}" -lsidereon -Wl,-rpath,"${lib_dir}" -lm \
    -o "${target_dir}/orbit_functions_smoke_ci"
"${target_dir}/orbit_functions_smoke_ci"

cc -std=c11 -Wall -Wextra -Werror -ffp-contract=off \
    -I"${binding_root}/include" "${here}/sky_and_time_smoke.c" \
    -L"${lib_dir}" -lsidereon -Wl,-rpath,"${lib_dir}" -lm \
    -o "${target_dir}/sky_and_time_smoke_ci"
"${target_dir}/sky_and_time_smoke_ci"

cc -std=c11 -Wall -Wextra -Werror -ffp-contract=off \
    -I"${binding_root}/include" "${here}/own_functions_smoke.c" \
    -L"${lib_dir}" -lsidereon -Wl,-rpath,"${lib_dir}" -lm \
    -o "${target_dir}/own_functions_smoke_ci"
"${target_dir}/own_functions_smoke_ci"

cc -std=c11 -Wall -Wextra -Werror -ffp-contract=off \
    -I"${binding_root}/include" "${here}/celestrak_gp_smoke.c" \
    -L"${lib_dir}" -lsidereon -Wl,-rpath,"${lib_dir}" -lm \
    -o "${target_dir}/celestrak_gp_smoke_ci"
"${target_dir}/celestrak_gp_smoke_ci" \
    "${here}/fixtures/omm/24876.xml" "${here}/fixtures/omm/24876.kvn" \
    "${here}/fixtures/omm/25544.json" "${here}/fixtures/omm/25544_pretty.json"

cc -std=c11 -Wall -Wextra -Werror -ffp-contract=off \
    -I"${binding_root}/include" "${here}/catalog_refusal_smoke.c" \
    -L"${lib_dir}" -lsidereon -Wl,-rpath,"${lib_dir}" -lm \
    -o "${target_dir}/catalog_refusal_smoke_ci"
"${target_dir}/catalog_refusal_smoke_ci"
python3 "${here}/check_catalog_refusal_coverage.py"

python3 "${here}/check_output_initialization.py" \
    --header "${binding_root}/include/sidereon.h" \
    --lib-dir "${lib_dir}" --work-dir "${target_dir}"

cc -std=c11 -Wall -Wextra -Werror -ffp-contract=off \
    -I"${binding_root}/include" "${here}/parity_refusal_smoke.c" \
    -L"${lib_dir}" -lsidereon -Wl,-rpath,"${lib_dir}" -lm \
    -o "${target_dir}/parity_refusal_smoke_ci"
"${target_dir}/parity_refusal_smoke_ci"

cc -std=c11 -Wall -Wextra -Werror -ffp-contract=off \
    -I"${binding_root}/include" -I"${here}" "${here}/rtk_hold_transport_smoke.c" \
    -L"${lib_dir}" -lsidereon -Wl,-rpath,"${lib_dir}" -lm \
    -o "${target_dir}/rtk_hold_transport_smoke_ci"
"${target_dir}/rtk_hold_transport_smoke_ci"

cc -std=c11 -Wall -Wextra -Werror -ffp-contract=off \
    -I"${binding_root}/include" -I"${here}" "${here}/tle_batch_ground_tracks_smoke.c" \
    -L"${lib_dir}" -lsidereon -Wl,-rpath,"${lib_dir}" -lm \
    -o "${target_dir}/tle_batch_ground_tracks_smoke_ci"
"${target_dir}/tle_batch_ground_tracks_smoke_ci"

for family in orbit_models orbit_estimates orbit_contracts; do
    cc -std=c11 -Wall -Wextra -Werror -ffp-contract=off \
        -I"${binding_root}/include" "${here}/${family}_smoke.c" \
        -L"${lib_dir}" -lsidereon -Wl,-rpath,"${lib_dir}" -lm \
        -o "${target_dir}/${family}_smoke_ci"
    if [ "${family}" = orbit_estimates ]; then
        "${target_dir}/${family}_smoke_ci" \
            "${here}/fixtures/sp3/made_up_day_20201770000_01D_05M.sp3"
    else
        "${target_dir}/${family}_smoke_ci"
    fi
done

cc -std=c11 -Wall -Wextra -Werror -ffp-contract=off \
    -I"${binding_root}/include" "${here}/gnss_attitude_smoke.c" \
    -L"${lib_dir}" -lsidereon -Wl,-rpath,"${lib_dir}" -lm \
    -o "${target_dir}/gnss_attitude_smoke_ci"
"${target_dir}/gnss_attitude_smoke_ci" \
    "${here}/fixtures/sp3/made_up_day_20201770000_01D_05M.sp3" \
    "${here}/fixtures/nav/ESBC00DNK_R_20201770000_01D_MN.rnx"

cc -std=c11 -Wall -Wextra -Werror -ffp-contract=off \
    -I"${binding_root}/include" -I"${here}" "${here}/reference_models_smoke.c" \
    -L"${lib_dir}" -lsidereon -Wl,-rpath,"${lib_dir}" -lm \
    -o "${target_dir}/reference_models_smoke_ci"
"${target_dir}/reference_models_smoke_ci" \
    "${here}/fixtures/sp3/IGS0OPSFIN_20261200945_02H30M_15M_ORB.SP3" \
    "${here}/fixtures/nav/ESBC00DNK_R_20201770000_01D_MN.rnx"

cc -std=c11 -Wall -Wextra -Werror -ffp-contract=off \
    -I"${binding_root}/include" "${here}/new_surface_smoke.c" \
    -L"${lib_dir}" -lsidereon -Wl,-rpath,"${lib_dir}" -lm \
    -o "${target_dir}/new_surface_smoke_ci"
"${target_dir}/new_surface_smoke_ci" \
    "${here}/fixtures/sp3/igs21114.sp3" \
    "${here}/fixtures/nav/ESBC00DNK_R_20201770000_01D_MN.rnx" \
    "${here}/fixtures/obs/ESBC00DNK_R_20201770000_01D_30S_MO_trim.rnx" \
    "${here}/fixtures/sat_metadata/igs_satellite_metadata.snx" \
    "${here}/fixtures/sp3/IGS0OPSFIN_20240040000_01D_15M_ORB_G03_G04_G05.SP3" \
    "${here}/fixtures/sp3/IGS0OPSFIN_20240050000_01D_15M_ORB_G03_G04_G05.SP3" \
    "${here}/fixtures/sp3/IGS0OPSFIN_20240060000_01D_15M_ORB_G03_G04_G05.SP3" \
    "${here}/fixtures/nav/BRDC00IGS_R_20240050000_01D_MN_G03_G04_G05.rnx"

cc -std=c11 -Wall -Wextra -Werror -ffp-contract=off \
    -I"${binding_root}/include" "${here}/time_conversion_smoke.c" \
    -L"${lib_dir}" -lsidereon -Wl,-rpath,"${lib_dir}" -lm \
    -o "${target_dir}/time_conversion_smoke_ci"
"${target_dir}/time_conversion_smoke_ci"

python3 "${here}/gen_product_redirect_fixture.py" \
    --output "${target_dir}/product_redirect_fixture.h"
cc -std=c11 -Wall -Wextra -Werror -ffp-contract=off \
    -I"${binding_root}/include" -I"${target_dir}" "${here}/acquisition_smoke.c" \
    -L"${lib_dir}" -lsidereon -Wl,-rpath,"${lib_dir}" -lm \
    -o "${target_dir}/acquisition_smoke_ci"
"${target_dir}/acquisition_smoke_ci"

cc -std=c11 -Wall -Wextra -Werror -ffp-contract=off \
    -I"${binding_root}/include" "${here}/release_47_smoke.c" \
    -L"${lib_dir}" -lsidereon -Wl,-rpath,"${lib_dir}" -lm \
    -o "${target_dir}/release_47_smoke_ci"
"${target_dir}/release_47_smoke_ci" \
    "${here}/fixtures/dted/tiles" \
    "${here}/fixtures/geoid/geoid18_prvi_window.gtx" \
    "${here}/fixtures/geoid/nrcan_ht2_nodata_window.gtx" \
    "${here}/fixtures/gnss_almanac/navcen_2026_w402.al3" \
    "${here}/fixtures/igs_erp/made_up_ut1r_lodr_1000.erp" \
    "${here}/fixtures/eop/finals2000A_daily_excerpt.txt" \
    "${here}/fixtures/eop/eopc04_20_excerpt.txt" \
    "${here}/fixtures/eop/iers_leap-seconds.list" \
    "${here}/fixtures/nav/ESBC00DNK_R_20201770000_01D_MN.rnx" \
    "${here}/fixtures/ionex/synthetic_2map_7x7.20i"

cc -std=c11 -Wall -Wextra -Werror -ffp-contract=off \
    -I"${binding_root}/include" "${here}/exact_time_and_batch_smoke.c" \
    -L"${lib_dir}" -lsidereon -Wl,-rpath,"${lib_dir}" -lm \
    -o "${target_dir}/exact_time_and_batch_smoke_ci"
"${target_dir}/exact_time_and_batch_smoke_ci" \
    "${here}/fixtures/sp3/GRG0MGXFIN_20201760000_01D_15M_ORB.SP3" \
    "${here}/fixtures/nav/ESBC00DNK_R_20201770000_01D_MN.rnx" \
    "${here}/fixtures/ionex/synthetic_2map_7x7.20i" \
    "${here}/fixtures/dted/tiles/n36_w106_1arc_v3.dt2"

cc -std=c11 -Wall -Wextra -Werror -ffp-contract=off \
    -I"${binding_root}/include" "${here}/body_frames_smoke.c" \
    -L"${lib_dir}" -lsidereon -Wl,-rpath,"${lib_dir}" -lm \
    -o "${target_dir}/body_frames_smoke_ci"
"${target_dir}/body_frames_smoke_ci" \
    "${here}/fixtures/body_frames/moon_pa_de440_excerpt.bpc" \
    "${here}/fixtures/body_frames/moon_pa_de421_excerpt.bpc" \
    "${here}/fixtures/body_frames/earth_itrf93_excerpt.bpc" \
    "${here}/fixtures/body_frames/synthetic_type3.bpc" \
    "${here}/fixtures/body_frames/synthetic_type20.bpc" \
    "${here}/fixtures/body_frames/moon_mars_de440s_excerpt.bsp"

cc -std=c11 -Wall -Wextra -Werror -ffp-contract=off \
    -I"${binding_root}/include" "${here}/rinex_nav_modern_smoke.c" \
    -L"${lib_dir}" -lsidereon -Wl,-rpath,"${lib_dir}" -lm \
    -o "${target_dir}/rinex_nav_modern_smoke_ci"
"${target_dir}/rinex_nav_modern_smoke_ci" \
    "${here}/fixtures/rinex_nav_modern/beidou.rnx" \
    "${here}/fixtures/rinex_nav_modern/navic.rnx" \
    "${here}/fixtures/rinex_nav_modern/station.rnx"

cc -std=c11 -Wall -Wextra -Werror -ffp-contract=off \
    -I"${binding_root}/include" "${here}/spk_segment_types_smoke.c" \
    -L"${lib_dir}" -lsidereon -Wl,-rpath,"${lib_dir}" -lm \
    -o "${target_dir}/spk_segment_types_smoke_ci"
"${target_dir}/spk_segment_types_smoke_ci" \
    "${here}/fixtures/spk/galileo_type1.bsp" \
    "${here}/fixtures/spk/segment_types.bsp" \
    "${here}/fixtures/spk/segment_types_big.bsp"

cc -std=c11 -Wall -Wextra -Werror -ffp-contract=off \
    -I"${binding_root}/include" "${here}/request_options_smoke.c" \
    -L"${lib_dir}" -lsidereon -Wl,-rpath,"${lib_dir}" -lm \
    -o "${target_dir}/request_options_smoke_ci"
"${target_dir}/request_options_smoke_ci" \
    "${here}/fixtures/rinex_nav_modern/beidou.rnx" \
    "${here}/fixtures/ionex/synthetic_2map_7x7.20i" \
    "${here}/fixtures/sp3/GRG0MGXFIN_20201760000_01D_15M_ORB.SP3" \
    "${here}/fixtures/nav/ESBC00DNK_R_20201770000_01D_MN.rnx" \
    "${here}/fixtures/obs/ESBC00DNK_R_20201770000_01D_30S_MO_trim.rnx"

cc -std=c11 -Wall -Wextra -Werror -ffp-contract=off \
    -I"${binding_root}/include" "${here}/trust_region_step_smoke.c" \
    -L"${lib_dir}" -lsidereon -Wl,-rpath,"${lib_dir}" -lm \
    -o "${target_dir}/trust_region_step_smoke_ci"
"${target_dir}/trust_region_step_smoke_ci" \
    "${here}/fixtures/sp3/igs21114.sp3" \
    "${here}/fixtures/nav/ESBC00DNK_R_20201770000_01D_MN.rnx"
