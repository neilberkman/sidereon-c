#!/usr/bin/env bash
# Deterministic CI gate for the generated public header and current C ABI.
# The default run uses only package fixtures. The combined subject run also
# uses the engine fixtures exercised by run_smoke.sh.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
binding_root="$(cd "${here}/.." && pwd)"

cd "${binding_root}"
subjects="${1:-full}"
if [[ "$subjects" == full ]]; then
    python3 "${here}/check_time_conversions.py"
    "${here}/run_interface.sh" check
    cargo build --release
    "${here}/run_interface.sh" cases
fi
target_dir="$(cargo metadata --format-version 1 --quiet \
    | python3 -c 'import json,sys; print(json.load(sys.stdin)["target_directory"])')"
if [[ "$subjects" == full ]]; then
    lib_dir="${target_dir}/release"
else
    lib_dir="${2:?give the installed library directory}"
    python3 "${here}/check_interface.py" --lib-dir "$lib_dir" --subjects "$subjects" \
        --write-exports "$target_dir/functions"
fi
python3 "${here}/gen_sp3_terminal_record_fixture.py" \
    --output "${target_dir}/sp3_terminal_record_fixture.h"

smoke() {
    local source="$1" name="${1##*/}"
    name="${name%.c}"
    local missing object="${target_dir}/$name.o" exe="${target_dir}/${name}_ci"
    local flags=(-std=c11 -Wall -Wextra -Werror -ffp-contract=off -I"${binding_root}/include")
    local libs=(-L"${lib_dir}" -lsidereon "-Wl,-rpath" -Xlinker "${lib_dir}")
    shift
    case "$name" in
        ppp_solve_lookup_smoke|ppp_raim_fde_smoke|rtk_hold_transport_smoke|\
        tle_batch_ground_tracks_smoke|reference_models_smoke) flags+=(-I"${here}") ;;
        sp3_exact_smoke|acquisition_smoke) flags+=(-I"${target_dir}") ;;
    esac
    case "$name" in
        rinex_qc_finding_details_smoke|clock_header_field_public_smoke) ;;
        *) libs+=(-lm) ;;
    esac
    if [[ "$subjects" == full ]]; then
        cc "${flags[@]}" "$source" "${libs[@]}" -o "$exe"
    else
        # Skip only programs with a reference outside this shared library.
        cc "${flags[@]}" -c "$source" -o "$object"
        nm -u "$object" | awk '{sub(/^_/, "", $NF); if ($NF ~ /^sidereon_/) print $NF}' \
            | LC_ALL=C sort -u > "$object.needs"
        missing="$(LC_ALL=C comm -23 "$object.needs" "$target_dir/functions")"
        if [[ -n "$missing" ]]; then
            return 0
        fi
        cc "$object" "${libs[@]}" -o "$exe"
    fi
    echo "Running $name"
    "$exe" "$@"
}

smoke "${here}/ppp_velocity_smoke.c"
smoke \
    "${here}/ppp_solve_lookup_smoke.c" \
    "${here}/fixtures/sp3/made_up_day_20201770000_01D_05M.sp3"
if [[ "$subjects" == full ]]; then
    generated_header="${lib_dir}/sidereon.generated.h"
    cbindgen --quiet --config cbindgen.toml --crate sidereon-c --output "${generated_header}"
    if ! cmp -s include/sidereon.h "${generated_header}"; then
        echo "committed sidereon.h differs from cbindgen output" >&2
        diff -u include/sidereon.h "${generated_header}" >&2 || true
        exit 1
    fi
fi
smoke \
    "${here}/tdm_parity_smoke.c" \
    "${here}/fixtures/tdm/annex_e_18.kvn"
smoke \
    "${here}/rinex_obs_complete_smoke.c" \
    "${here}/fixtures/obs/ESBC00DNK_R_20201770000_01D_30S_MO_trim.rnx" \
    "${here}/fixtures/obs/rinex211_table_a7_example.rnx" \
    "${here}/fixtures/obs/WTZZ00DEU_R_20201770000_01D_30S_MO_120epoch.rnx"
smoke "${here}/sbas_prn_smoke.c"
smoke "${here}/version_smoke.c"
smoke "${here}/raw_out_initialization_smoke.c"
smoke "${here}/ssr_message_smoke.c"
smoke "${here}/source_localization_1_1_smoke.c"
smoke "${here}/attested_open_surface_smoke.c"
smoke "${here}/exact_cache_single_flight_surface_smoke.c"
smoke "${here}/data_distribution_smoke.c"
smoke "${here}/publication_resilience_smoke.c"
smoke \
    "${here}/sp3_exact_smoke.c" \
    "${here}/fixtures/sp3/GRG0MGXFIN_20201760000_01D_15M_ORB.SP3" \
    "${here}/fixtures/sp3/IGS0OPSFIN_20261200945_02H30M_15M_ORB.SP3"
smoke \
    "${here}/sp3_accuracy_rounding_smoke.c" \
    "${here}/fixtures/sp3_accuracy_306/A-velocity.sp3" \
    "${here}/fixtures/sp3_accuracy_306/B-velocity.sp3" \
    "${here}/fixtures/sp3_accuracy_306/A-unbased.sp3" \
    "${here}/fixtures/sp3_accuracy_306/B-based.sp3"
smoke \
    "${here}/rinex_qc_interval_smoke.c" \
    "${here}/fixtures/obs/ESBC00DNK_R_20201770000_01D_30S_MO_trim.rnx"
smoke \
    "${here}/rinex_qc_finding_details_smoke.c" \
    "${here}/fixtures/obs/algo0010_2015001_v1_trim.rnx" \
    "${here}/fixtures/obs/ESBC00DNK_R_20201770000_01D_30S_MO_trim.rnx" \
    "${here}/fixtures/obs/rinex211_table_a7_example.rnx" \
    "${here}/fixtures/obs/crinex_event_clocks_v3.rnx" \
    "${here}/fixtures/nav/BRD400DLR_S_20261800000_01H_MN_trim.rnx" \
    "${here}/fixtures/nav/BRDC00GOP_R_20210010000_01D_MN.rnx"
smoke \
    "${here}/window_continuity_smoke.c" \
    "${here}/fixtures/sp3/igs21114.sp3"
smoke \
    "${here}/sp3_interpolation_smoke.c" \
    "${here}/fixtures/sp3/GAP_G01_20201760000_15M.sp3"
smoke "${here}/fixed_policy_smoke.c"
smoke \
    "${here}/rinex_nav_clock_smoke.c" \
    "${here}/fixtures/nav/ESBC00DNK_R_20201770000_01D_MN.rnx" \
    "${here}/fixtures/clk/synthetic_rinex_clock.clk"
smoke \
    "${here}/clock_header_field_public_smoke.c" \
    "${here}/fixtures/clk/lossless/rinex_clock304_table_a17.clk" \
    "${here}/fixtures/clk/lossless/rinex_clock304_table_a18.clk"
smoke \
    "${here}/rinex_rtk_dted_smoke.c" \
    "${here}/fixtures/sp3/made_up_day_20201770000_01D_05M.sp3" \
    "${here}/fixtures/obs/WTZR00DEU_R_20201770000_01D_30S_MO_120epoch.rnx" \
    "${here}/fixtures/obs/WTZZ00DEU_R_20201770000_01D_30S_MO_120epoch.rnx" \
    "${here}/fixtures/dted/tiles"
smoke \
    "${here}/format_contracts_smoke.c" \
    "${here}/fixtures/antex/igs20_wettzell_trim.atx"
smoke \
    "${here}/inertial_tides_ssr_v2_smoke.c" \
    "${here}/fixtures/nav/ESBC00DNK_R_20201770000_01D_MN.rnx" \
    "${here}/fixtures/ssr/BRDC00WRD_S_20261820000_G30_G31.rnx"
smoke \
    "${here}/omm_value_smoke.c" "${here}/fixtures/omm/24876.kvn"
smoke \
    "${here}/omm_array_smoke.c" \
    "${here}/fixtures/omm/25544.json" \
    "${here}/fixtures/omm/24876.xml" \
    "${here}/fixtures/omm/24876.kvn"
smoke "${here}/ppp_tec_smoke.c"
smoke "${here}/ppp_raim_smoke.c"
smoke \
    "${here}/ppp_raim_fde_smoke.c" \
    "${here}/fixtures/sp3/made_up_day_20201770000_01D_05M.sp3"
smoke "${here}/ppp_cycle_slip_smoke.c"
smoke "${here}/ppp_prep_smoke.c"
smoke \
    "${here}/ppp_kinematic_smoke.c" \
    "${here}/fixtures/sp3/made_up_day_20201770000_01D_05M.sp3"
smoke \
    "${here}/ephemeris_functions_smoke.c" \
    "${here}/fixtures/sp3/GRG0MGXFIN_20201760000_01D_15M_ORB.SP3"
smoke "${here}/orbit_functions_smoke.c"
smoke "${here}/sky_and_time_smoke.c"
smoke "${here}/own_functions_smoke.c"
smoke \
    "${here}/celestrak_gp_smoke.c" \
    "${here}/fixtures/omm/24876.xml" "${here}/fixtures/omm/24876.kvn" \
    "${here}/fixtures/omm/25544.json" "${here}/fixtures/omm/25544_pretty.json"

for source in "${here}"/*_refusal_smoke.c; do
    smoke "$source"
    if [[ "$subjects" == full && "$source" == */catalog_refusal_smoke.c ]]; then
        python3 "${here}/check_catalog_refusal_coverage.py"
        python3 "${here}/check_output_initialization.py" \
            --header "${binding_root}/include/sidereon.h" \
            --lib-dir "${lib_dir}" --work-dir "${target_dir}"
    fi
done
smoke "${here}/rtk_hold_transport_smoke.c"
smoke "${here}/tle_batch_ground_tracks_smoke.c"
smoke "${here}/orbit_models_smoke.c"
smoke "${here}/orbit_estimates_smoke.c" "${here}/fixtures/sp3/made_up_day_20201770000_01D_05M.sp3"
smoke "${here}/orbit_contracts_smoke.c"
smoke \
    "${here}/gnss_attitude_smoke.c" \
    "${here}/fixtures/sp3/made_up_day_20201770000_01D_05M.sp3" \
    "${here}/fixtures/nav/ESBC00DNK_R_20201770000_01D_MN.rnx"
smoke \
    "${here}/reference_models_smoke.c" \
    "${here}/fixtures/sp3/IGS0OPSFIN_20261200945_02H30M_15M_ORB.SP3" \
    "${here}/fixtures/nav/ESBC00DNK_R_20201770000_01D_MN.rnx"
smoke \
    "${here}/new_surface_smoke.c" \
    "${here}/fixtures/sp3/igs21114.sp3" \
    "${here}/fixtures/nav/ESBC00DNK_R_20201770000_01D_MN.rnx" \
    "${here}/fixtures/obs/ESBC00DNK_R_20201770000_01D_30S_MO_trim.rnx" \
    "${here}/fixtures/sat_metadata/igs_satellite_metadata.snx" \
    "${here}/fixtures/sp3/IGS0OPSFIN_20240040000_01D_15M_ORB_G03_G04_G05.SP3" \
    "${here}/fixtures/sp3/IGS0OPSFIN_20240050000_01D_15M_ORB_G03_G04_G05.SP3" \
    "${here}/fixtures/sp3/IGS0OPSFIN_20240060000_01D_15M_ORB_G03_G04_G05.SP3" \
    "${here}/fixtures/nav/BRDC00IGS_R_20240050000_01D_MN_G03_G04_G05.rnx"
smoke "${here}/time_conversion_smoke.c"

python3 "${here}/gen_product_redirect_fixture.py" \
    --output "${target_dir}/product_redirect_fixture.h"
smoke "${here}/acquisition_smoke.c"
smoke \
    "${here}/release_47_smoke.c" \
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
smoke \
    "${here}/exact_time_and_batch_smoke.c" \
    "${here}/fixtures/sp3/GRG0MGXFIN_20201760000_01D_15M_ORB.SP3" \
    "${here}/fixtures/nav/ESBC00DNK_R_20201770000_01D_MN.rnx" \
    "${here}/fixtures/ionex/synthetic_2map_7x7.20i" \
    "${here}/fixtures/dted/tiles/n36_w106_1arc_v3.dt2"
smoke \
    "${here}/body_frames_smoke.c" \
    "${here}/fixtures/body_frames/moon_pa_de440_excerpt.bpc" \
    "${here}/fixtures/body_frames/moon_pa_de421_excerpt.bpc" \
    "${here}/fixtures/body_frames/earth_itrf93_excerpt.bpc" \
    "${here}/fixtures/body_frames/synthetic_type3.bpc" \
    "${here}/fixtures/body_frames/synthetic_type20.bpc" \
    "${here}/fixtures/body_frames/moon_mars_de440s_excerpt.bsp"
smoke \
    "${here}/rinex_nav_modern_smoke.c" \
    "${here}/fixtures/rinex_nav_modern/beidou.rnx" \
    "${here}/fixtures/rinex_nav_modern/navic.rnx" \
    "${here}/fixtures/rinex_nav_modern/station.rnx"
smoke \
    "${here}/spk_segment_types_smoke.c" \
    "${here}/fixtures/spk/galileo_type1.bsp" \
    "${here}/fixtures/spk/segment_types.bsp" \
    "${here}/fixtures/spk/segment_types_big.bsp"
smoke \
    "${here}/request_options_smoke.c" \
    "${here}/fixtures/rinex_nav_modern/beidou.rnx" \
    "${here}/fixtures/ionex/synthetic_2map_7x7.20i" \
    "${here}/fixtures/sp3/GRG0MGXFIN_20201760000_01D_15M_ORB.SP3" \
    "${here}/fixtures/nav/ESBC00DNK_R_20201770000_01D_MN.rnx" \
    "${here}/fixtures/obs/ESBC00DNK_R_20201770000_01D_30S_MO_trim.rnx"
smoke \
    "${here}/trust_region_step_smoke.c" \
    "${here}/fixtures/sp3/igs21114.sp3" \
    "${here}/fixtures/nav/ESBC00DNK_R_20201770000_01D_MN.rnx"

# Additional programs for subject libraries.
if [[ "$subjects" == full ]]; then
    exit 0
fi
smoke "${here}/time_offset_error_smoke.c"
smoke "${here}/time_model_error_smoke.c"
fixtures="${here}/fixtures"
sp3="${fixtures}/sp3/GRG0MGXFIN_20201760000_01D_15M_ORB.SP3"
surface="${fixtures}/sp3/IGS0OPSFIN_20261200945_02H30M_15M_ORB.SP3"
nav="${fixtures}/nav/ESBC00DNK_R_20201770000_01D_MN.rnx"
obs="${fixtures}/obs/ESBC00DNK_R_20201770000_01D_30S_MO_trim.rnx"
ppp="${fixtures}/sp3/made_up_day_20201770000_01D_05M.sp3"
smoke "${here}/constellation_smoke.c"
smoke "${here}/robustness_smoke.c" "$sp3" "$nav" "$surface"
smoke "${here}/merged_smoke.c" "$ppp"
smoke "${here}/precise_samples_smoke.c" "$sp3"
smoke "${here}/rtk_rinex_smoke.c" "$ppp" \
    "${fixtures}/obs/WTZR00DEU_R_20201770000_01D_30S_MO_120epoch.rnx" \
    "${fixtures}/obs/WTZZ00DEU_R_20201770000_01D_30S_MO_120epoch.rnx"
smoke "${here}/newgaps.c" "$surface"
smoke "${here}/ccsds_serialize.c" "${fixtures}/oem/gps.kvn" "${fixtures}/oem/gps.xml" \
    "${fixtures}/opm/osprey.kvn" "${fixtures}/opm/osprey.xml" \
    "${fixtures}/ionex/synthetic_2map_7x7.20i" "$obs"
smoke "${here}/geometry_orbits_smoke.c" "$sp3" "$nav"
smoke "${here}/extras_smoke.c" "$sp3" "${fixtures}/cdm/ccsds_example2.kvn" \
    "${fixtures}/cdm/ccsds_example2.xml" "${fixtures}/clk/synthetic_rinex_clock.clk" \
    "$nav" "${fixtures}/sp3/igs21114.sp3"
smoke "${here}/capround_smoke.c"
smoke "${here}/batch_and_encoding_smoke.c" "$sp3" "${fixtures}/omm/24876.kvn" "$obs"
smoke "${here}/full_coverage_smoke.c" "$sp3"
smoke "${here}/wave2_smoke.c" "${fixtures}/geodesic/geodtest_one.dat" \
    "${fixtures}/geoid/egm2008_25_norcal_crop.bin" "${fixtures}/tdm/annex_e_18.kvn" \
    "${fixtures}/sp3/GAP_G01_20201760000_15M.sp3"

if [[ "$subjects" == orbits,positioning ]]; then
    core="${SIDEREON_CORE_FIXTURES:-${binding_root}/../../../sidereon/crates/sidereon-core/tests/fixtures}"
    smoke "${here}/smoke.c" "$sp3" "$surface" "$ppp" "${fixtures}/spk/horizons_eros_type21.bsp" \
        "${fixtures}/antex/igs20_wettzell_trim.atx" "${fixtures}/ionex/synthetic_2map_7x7.20i" \
        "${fixtures}/obs/ESBC00DNK_R_20201770000_01D_30S_MO_trim.crx" "$obs" \
        "${fixtures}/obs/algo0010_2015001_v1_trim.crx" "${fixtures}/obs/algo0010_2015001_v1_trim.rnx" \
        "$nav" "${fixtures}/sp3/igs21114.sp3" "${fixtures}/sp3/GAP_G01_20201760000_15M.sp3" \
        "${core}/ionex/COD0OPSFIN_20240010000_01D_01H_GIM_trim.INX"
    smoke "${here}/data_and_covariance_smoke.c" "$core"
    smoke "${here}/phaseb_smoke.c" "$sp3" "${core}/almanac/almanac_de421.spk" \
        "${core}/dted/tiles" "${core}/dted/tiles/n36_w107_1arc_v3.dt2" \
        "${core}/bias/made_up_p1c1_202606.dcb" "${core}/bias/made_up_osb_202606.bia.gz"
fi
