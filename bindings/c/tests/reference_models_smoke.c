#include "sidereon.h"
#include "reference_models_pins.h"

#include <assert.h>
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static uint64_t bits_of(double value) {
    uint64_t bits;
    memcpy(&bits, &value, sizeof(bits));
    return bits;
}

static double from_bits(uint64_t bits) {
    double value;
    memcpy(&value, &bits, sizeof(value));
    return value;
}

static void exact(double value, uint64_t expected) {
    const uint64_t actual = bits_of(value);
    if (actual != expected) {
        fprintf(stderr, "actual %016llx expected %016llx\n",
                (unsigned long long)actual, (unsigned long long)expected);
        abort();
    }
}

static void vec3_exact(const double value[3], const uint64_t expected[3]) {
    for (size_t i = 0; i < 3; ++i) {
        exact(value[i], expected[i]);
    }
}

static void expect_error(SidereonEngineErrorFamily family, const char *family_name,
                         const char *operation, const char *kind, const char *detail) {
    SidereonEngineErrorInfo info;
    assert(sidereon_last_engine_error_info(&info) == SIDEREON_STATUS_OK);
    assert(info.family == family);
    assert(info.payload_len > 0);
    uint8_t *buf = calloc(info.payload_len + 1, 1);
    assert(buf != NULL);
    size_t written = 0, required = 0;
    assert(sidereon_last_engine_error_payload(buf, info.payload_len, &written,
                                              &required) == SIDEREON_STATUS_OK);
    assert(written == info.payload_len && required == info.payload_len);
    char expected[512];
    const int len = snprintf(expected, sizeof(expected),
                             "{\"schema_version\":1,\"family\":\"%s\",\"operation\":\"%s\","
                             "\"error\":{\"kind\":\"%s\",\"fields\":%s}}",
                             family_name, operation, kind, detail);
    assert(len > 0 && (size_t)len < sizeof(expected));
    if ((size_t)len != info.payload_len || memcmp(buf, expected, info.payload_len) != 0) {
        fprintf(stderr, "engine error payload: %s (expected %s)\n", (const char *)buf, expected);
        abort();
    }
    free(buf);
}

static void expect_message(const char *expected) {
    char actual[256];
    assert(sidereon_last_error_message(actual, sizeof(actual)) == strlen(expected));
    assert(strcmp(actual, expected) == 0);
}

static void score_bin_bits_equal(const SidereonHorizonBinStats *left,
                                 const SidereonHorizonBinStats *right) {
    exact(left->horizon_start_s, bits_of(right->horizon_start_s));
    exact(left->horizon_end_s, bits_of(right->horizon_end_s));
    const SidereonErrorStats a[] = {left->radial, left->transverse, left->normal, left->orbit_3d,
                                   left->sisre_orbit, left->clock, left->sisre};
    const SidereonErrorStats b[] = {right->radial, right->transverse, right->normal, right->orbit_3d,
                                   right->sisre_orbit, right->clock, right->sisre};
    for (size_t i = 0; i < sizeof(a) / sizeof(a[0]); ++i) {
        exact(a[i].rms_m, bits_of(b[i].rms_m));
        exact(a[i].mean_m, bits_of(b[i].mean_m));
        exact(a[i].max_abs_m, bits_of(b[i].max_abs_m));
    }
}

static uint8_t *read_file_bytes(const char *path, size_t *out_len) {
    FILE *file = fopen(path, "rb");
    assert(file != NULL);
    assert(fseek(file, 0, SEEK_END) == 0);
    long len = ftell(file);
    assert(len > 0);
    assert(fseek(file, 0, SEEK_SET) == 0);
    uint8_t *buf = malloc((size_t)len);
    assert(buf != NULL);
    assert(fread(buf, 1, (size_t)len, file) == (size_t)len);
    assert(fclose(file) == 0);
    *out_len = (size_t)len;
    return buf;
}

static SidereonClockEpoch tdb_epoch(int64_t seconds) {
    return (SidereonClockEpoch){
        .scale = SIDEREON_TIME_SCALE_TDB,
        .representation = SIDEREON_RINEX_CLOCK_INSTANT_REPRESENTATION_NANOS,
        .nanos_high = 0,
        .nanos_low = (uint64_t)seconds * UINT64_C(1000000000),
    };
}

static void check_rtklib_spp_solution(const SidereonRtklibSppSolution *sol,
                                      const uint64_t scalars[15],
                                      size_t expected_iters,
                                      size_t expected_used_count,
                                      const char *const *expected_sats,
                                      const uint64_t *expected_res,
                                      const uint64_t *expected_var,
                                      bool expected_has_excluded,
                                      const char *expected_excluded_sat) {
    SidereonRtklibSppSummary summary;
    assert(sidereon_rtklib_spp_solution_summary(sol, &summary) == SIDEREON_STATUS_OK);
    vec3_exact(summary.position_m, scalars);
    exact(summary.gps_clock_s, scalars[3]);
    for (size_t i = 0; i < 5; ++i) {
        exact(summary.inter_system_clock_s[i], scalars[4 + i]);
    }
    exact(summary.chi_square, scalars[9]);
    exact(summary.dop.gdop, scalars[10]);
    exact(summary.dop.pdop, scalars[11]);
    exact(summary.dop.hdop, scalars[12]);
    exact(summary.dop.vdop, scalars[13]);
    exact(summary.dop.tdop, scalars[14]);
    assert(summary.iterations == expected_iters);
    assert(summary.used_satellite_count == expected_used_count);
    assert(summary.has_excluded == expected_has_excluded);
    if (expected_has_excluded) {
        assert(strcmp(summary.excluded.bytes, expected_excluded_sat) == 0);
    }

    size_t written = 99, required = 99;
    assert(sidereon_rtklib_spp_solution_used_satellites(sol, NULL, 0, &written, &required) ==
           SIDEREON_STATUS_OK);
    assert(written == 0 && required == expected_used_count);
    SidereonSatelliteToken short_sats[1];
    assert(sidereon_rtklib_spp_solution_used_satellites(sol, short_sats, 1, &written, &required) ==
           SIDEREON_STATUS_INVALID_ARGUMENT);
    assert(required == expected_used_count);
    SidereonSatelliteToken *sats = calloc(expected_used_count, sizeof(*sats));
    assert(sats != NULL);
    assert(sidereon_rtklib_spp_solution_used_satellites(sol, sats, expected_used_count, &written,
                                                        &required) == SIDEREON_STATUS_OK);
    assert(written == expected_used_count && required == expected_used_count);
    for (size_t i = 0; i < expected_used_count; ++i) {
        assert(strcmp(sats[i].bytes, expected_sats[i]) == 0);
    }
    free(sats);

    double *res = calloc(expected_used_count, sizeof(*res));
    double *var = calloc(expected_used_count, sizeof(*var));
    assert(res != NULL && var != NULL);
    assert(sidereon_rtklib_spp_solution_residuals_m(sol, NULL, 0, &written, &required) ==
           SIDEREON_STATUS_OK && written == 0 && required == expected_used_count);
    assert(sidereon_rtklib_spp_solution_residuals_m(sol, res, 1, &written, &required) ==
           SIDEREON_STATUS_INVALID_ARGUMENT && required == expected_used_count);
    assert(sidereon_rtklib_spp_solution_residuals_m(sol, res, expected_used_count, &written,
                                                    &required) == SIDEREON_STATUS_OK);
    assert(written == expected_used_count);
    assert(sidereon_rtklib_spp_solution_variances_m2(sol, NULL, 0, &written, &required) ==
           SIDEREON_STATUS_OK && written == 0 && required == expected_used_count);
    assert(sidereon_rtklib_spp_solution_variances_m2(sol, var, 1, &written, &required) ==
           SIDEREON_STATUS_INVALID_ARGUMENT && required == expected_used_count);
    assert(sidereon_rtklib_spp_solution_variances_m2(sol, var, expected_used_count, &written,
                                                     &required) == SIDEREON_STATUS_OK);
    assert(written == expected_used_count);
    for (size_t i = 0; i < expected_used_count; ++i) {
        exact(res[i], expected_res[i]);
        exact(var[i], expected_var[i]);
    }
    free(res);
    free(var);
}

static void test_rtklib(const char *sp3_path, const char *nav_path) {
    SidereonRtklibEpoch e0, e1, e_civil, e_near;
    assert(sidereon_rtklib_epoch_new(646272000, 0.25, &e0) == SIDEREON_STATUS_OK);
    assert(e0.whole_j2000_s == REF_RTK_E0_WHOLE);
    exact(e0.fraction_s, REF_RTK_E0_FRAC);
    assert(sidereon_rtklib_epoch_checked_add_seconds(e0, 1.875, &e1) == SIDEREON_STATUS_OK);
    assert(e1.whole_j2000_s == REF_RTK_E1_WHOLE);
    exact(e1.fraction_s, REF_RTK_E1_FRAC);
    assert(sidereon_rtklib_epoch_from_civil(2020, 6, 25, 0, 0, 12.5, &e_civil) ==
           SIDEREON_STATUS_OK);
    assert(e_civil.whole_j2000_s == REF_RTK_ECIVIL_WHOLE);
    exact(e_civil.fraction_s, REF_RTK_ECIVIL_FRAC);
    double dt = 0.0;
    assert(sidereon_rtklib_epoch_seconds_since(e1, e0, &dt) == SIDEREON_STATUS_OK);
    exact(dt, REF_RTK_SECONDS_SINCE);

    /* Fraction rounding to 1.0 preserves exact parts across FFI boundaries. */
    SidereonRtklibEpoch base100;
    assert(sidereon_rtklib_epoch_new(100, 0.0, &base100) == SIDEREON_STATUS_OK);
    assert(sidereon_rtklib_epoch_checked_add_seconds(base100, -1e-30, &e_near) ==
           SIDEREON_STATUS_OK);
    assert(e_near.whole_j2000_s == REF_RTK_NEAR_WHOLE);
    exact(e_near.fraction_s, REF_RTK_NEAR_FRAC);
    double diff_near = 99.0;
    assert(sidereon_rtklib_epoch_seconds_since(base100, e_near, &diff_near) == SIDEREON_STATUS_OK);
    assert(diff_near == 0.0);

    /* RtklibEpoch refusals. */
    assert(sidereon_rtklib_epoch_new(0, NAN, &e0) == SIDEREON_STATUS_INVALID_ARGUMENT);
    assert(sidereon_rtklib_epoch_from_civil(2020, 13, 1, 0, 0, 0.0, &e0) ==
           SIDEREON_STATUS_INVALID_ARGUMENT);
    assert(sidereon_rtklib_epoch_checked_add_seconds(base100, INFINITY, &e0) ==
           SIDEREON_STATUS_INVALID_ARGUMENT);

    /* SP3 RTKLIB position and transmit state. */
    size_t sp3_len = 0;
    uint8_t *sp3_bytes = read_file_bytes(sp3_path, &sp3_len);
    SidereonSp3 *sp3 = NULL;
    assert(sidereon_sp3_load(sp3_bytes, sp3_len, &sp3) == SIDEREON_STATUS_OK);
    free(sp3_bytes);
    SidereonRtklibEpoch sp3_ep;
    assert(sidereon_rtklib_epoch_from_civil(2026, 4, 30, 11, 0, 0.25, &sp3_ep) ==
           SIDEREON_STATUS_OK);
    SidereonSp3State st;
    assert(sidereon_sp3_position_rtklib(sp3, "G01", sp3_ep, &st) == SIDEREON_STATUS_OK);
    vec3_exact(st.position_m, REF_RTK_SP3_POS);
    assert(st.has_velocity_m_s && st.has_clock_s && st.has_clock_rate_s_s);
    vec3_exact(st.velocity_m_s, REF_RTK_SP3_POS + 3);
    exact(st.clock_s, REF_RTK_SP3_POS[6]);
    exact(st.clock_rate_s_s, REF_RTK_SP3_POS[7]);

    SidereonRtklibEpoch tx_ep;
    SidereonSp3State tx_st;
    assert(sidereon_sp3_transmit_state_rtklib(sp3, "G01", sp3_ep, 21500000.0, &tx_ep, &tx_st) ==
           SIDEREON_STATUS_OK);
    assert(tx_ep.whole_j2000_s == REF_RTK_SP3_TX_WHOLE);
    exact(tx_ep.fraction_s, REF_RTK_SP3_TX_FRAC);
    vec3_exact(tx_st.position_m, REF_RTK_SP3_TX);
    assert(tx_st.has_clock_s);
    exact(tx_st.clock_s, REF_RTK_SP3_TX[3]);
    assert(sidereon_sp3_position_rtklib(sp3, "Z99", sp3_ep, &st) ==
           SIDEREON_STATUS_INVALID_TOKEN);
    sidereon_sp3_free(sp3);

    /* RTKLIB broadcast SPP: nominal, Always fault exclusion, Off, and all 4 error variants. */
    SidereonBroadcastEphemeris *nav = NULL;
    assert(sidereon_broadcast_ephemeris_load_nav(nav_path, &nav) == SIDEREON_STATUS_OK);

    SidereonObservation obs[REF_RTK_SPP_OBS_COUNT];
    for (size_t i = 0; i < REF_RTK_SPP_OBS_COUNT; ++i) {
        obs[i].sat_id = REF_RTK_SPP_OBS_SATS[i];
        obs[i].pseudorange_m = from_bits(REF_RTK_SPP_OBS_PR[i]);
    }
    SidereonRtklibEpoch rx_ep = {
        .whole_j2000_s = REF_RTK_SPP_RX_WHOLE,
        .fraction_s = from_bits(REF_RTK_SPP_RX_FRAC),
    };
    SidereonRtklibSppInputs inputs = {
        .observations = obs,
        .observation_count = REF_RTK_SPP_OBS_COUNT,
        .initial_position_m = {3546000.0, 527000.0, 5231000.0},
        .ionosphere = true,
        .troposphere = true,
        .klobuchar_alpha = {0.0, 0.0, 0.0, 0.0},
        .klobuchar_beta = {0.0, 0.0, 0.0, 0.0},
        .pseudorange_code = SIDEREON_PSEUDORANGE_CODE_SINGLE_FREQUENCY,
    };
    SidereonRtklibSppOptions opts = sidereon_rtklib_spp_options_default();
    assert(opts.fault_exclusion == SIDEREON_RTKLIB_FAULT_EXCLUSION_OFF);
    exact(opts.elevation_mask_rad, REF_RTK_DEFAULT_ELEV_MASK);

    SidereonRtklibSppSolution *sol = NULL;
    assert(sidereon_solve_rtklib(nav, &inputs, rx_ep, &opts, &sol) == SIDEREON_STATUS_OK);
    check_rtklib_spp_solution(sol, REF_RTK_SPP_NOM_SCALARS, REF_RTK_SPP_NOM_ITERS,
                              REF_RTK_SPP_NOM_USED_COUNT, REF_RTK_SPP_NOM_USED_SATS,
                              REF_RTK_SPP_NOM_RES, REF_RTK_SPP_NOM_VAR,
                              REF_RTK_SPP_NOM_HAS_EXCLUDED != 0, REF_RTK_SPP_NOM_EXCLUDED_SAT);
    sidereon_rtklib_spp_solution_free(sol);
    sol = NULL;

    obs[0].pseudorange_m += 500.0;
    opts.fault_exclusion = SIDEREON_RTKLIB_FAULT_EXCLUSION_ALWAYS;
    assert(sidereon_solve_rtklib(nav, &inputs, rx_ep, &opts, &sol) == SIDEREON_STATUS_OK);
    check_rtklib_spp_solution(sol, REF_RTK_SPP_EXCL_SCALARS, REF_RTK_SPP_EXCL_ITERS,
                              REF_RTK_SPP_EXCL_USED_COUNT, REF_RTK_SPP_EXCL_USED_SATS,
                              REF_RTK_SPP_EXCL_RES, REF_RTK_SPP_EXCL_VAR,
                              REF_RTK_SPP_EXCL_HAS_EXCLUDED != 0, REF_RTK_SPP_EXCL_EXCLUDED_SAT);
    sidereon_rtklib_spp_solution_free(sol);
    sol = NULL;

    opts.fault_exclusion = SIDEREON_RTKLIB_FAULT_EXCLUSION_OFF;
    assert(sidereon_solve_rtklib(nav, &inputs, rx_ep, &opts, &sol) == SIDEREON_STATUS_OK);
    check_rtklib_spp_solution(sol, REF_RTK_SPP_OFF_SCALARS, REF_RTK_SPP_OFF_ITERS,
                              REF_RTK_SPP_OFF_USED_COUNT, REF_RTK_SPP_OFF_USED_SATS,
                              REF_RTK_SPP_OFF_RES, REF_RTK_SPP_OFF_VAR,
                              REF_RTK_SPP_OFF_HAS_EXCLUDED != 0, REF_RTK_SPP_OFF_EXCLUDED_SAT);
    sidereon_rtklib_spp_solution_free(sol);
    sol = NULL;
    obs[0].pseudorange_m = from_bits(REF_RTK_SPP_OBS_PR[0]);

    /* RtklibSppError refusals: InvalidInput, Singular, Gdop, IterationLimit. */
    SidereonRtklibSppInputs iono_free_inputs = inputs;
    iono_free_inputs.pseudorange_code = SIDEREON_PSEUDORANGE_CODE_IONOSPHERE_FREE;
    opts = sidereon_rtklib_spp_options_default();
    assert(sidereon_solve_rtklib(nav, &iono_free_inputs, rx_ep, &opts, &sol) ==
           SIDEREON_STATUS_INVALID_ARGUMENT && sol == NULL);
    expect_error(SIDEREON_ENGINE_ERROR_FAMILY_RTKLIB_SPP, "rtklib_spp",
                 "sidereon_solve_rtklib", "invalid_input",
                 "{}");

    SidereonRtklibSppOptions bad_opts = sidereon_rtklib_spp_options_default();
    bad_opts.elevation_mask_rad = NAN;
    assert(sidereon_solve_rtklib(nav, &inputs, rx_ep, &bad_opts, &sol) ==
           SIDEREON_STATUS_INVALID_ARGUMENT && sol == NULL);
    expect_error(SIDEREON_ENGINE_ERROR_FAMILY_RTKLIB_SPP, "rtklib_spp",
                 "sidereon_solve_rtklib", "invalid_input",
                 "{}");

    SidereonRtklibSppInputs few_inputs = inputs;
    few_inputs.observation_count = 2;
    opts = sidereon_rtklib_spp_options_default();
    assert(sidereon_solve_rtklib(nav, &few_inputs, rx_ep, &opts, &sol) ==
           SIDEREON_STATUS_SOLVE && sol == NULL);
    expect_error(SIDEREON_ENGINE_ERROR_FAMILY_RTKLIB_SPP, "rtklib_spp",
                 "sidereon_solve_rtklib", "singular",
                 "{}");

    SidereonObservation poor_gdop_obs[4];
    const char *gdop_sats[4] = {"G02", "G05", "G09", "G30"};
    for (size_t k = 0; k < 4; ++k) {
        bool found = false;
        for (size_t i = 0; i < REF_RTK_SPP_OBS_COUNT; ++i) {
            if (strcmp(obs[i].sat_id, gdop_sats[k]) == 0) {
                poor_gdop_obs[k] = obs[i];
                found = true;
                break;
            }
        }
        assert(found);
    }
    SidereonRtklibSppInputs gdop_inputs = inputs;
    gdop_inputs.observations = poor_gdop_obs;
    gdop_inputs.observation_count = 4;
    SidereonRtklibSppOptions gdop_opts = sidereon_rtklib_spp_options_default();
    gdop_opts.elevation_mask_rad = 0.0;
    assert(sidereon_solve_rtklib(nav, &gdop_inputs, rx_ep, &gdop_opts, &sol) ==
           SIDEREON_STATUS_SOLVE && sol == NULL);
    expect_error(SIDEREON_ENGINE_ERROR_FAMILY_RTKLIB_SPP, "rtklib_spp",
                 "sidereon_solve_rtklib", "gdop",
                 "{}");

    SidereonObservation div_obs[REF_RTK_SPP_OBS_COUNT];
    for (size_t i = 0; i < REF_RTK_SPP_OBS_COUNT; ++i) {
        div_obs[i] = obs[i];
        div_obs[i].pseudorange_m += (i % 2 == 0) ? 2.0e6 : -2.0e6;
    }
    SidereonRtklibSppInputs div_inputs = inputs;
    div_inputs.observations = div_obs;
    div_inputs.ionosphere = false;
    div_inputs.troposphere = false;
    SidereonRtklibSppOptions div_opts = sidereon_rtklib_spp_options_default();
    div_opts.elevation_mask_rad = -3.14159265358979323846;
    assert(sidereon_solve_rtklib(nav, &div_inputs, rx_ep, &div_opts, &sol) ==
           SIDEREON_STATUS_SOLVE && sol == NULL);
    expect_error(SIDEREON_ENGINE_ERROR_FAMILY_RTKLIB_SPP, "rtklib_spp",
                 "sidereon_solve_rtklib", "iteration_limit",
                 "{}");
    sidereon_broadcast_ephemeris_free(nav);

    /* Geometry and DOP. */
    const double receiver[3] = {3546000.0, 527000.0, 5231000.0};
    const double sat_positions[6][3] = {
        {20200000.0, 13000000.0, 21500000.0},
        {-21300000.0, 14500000.0, 20700000.0},
        {15200000.0, -22000000.0, 19500000.0},
        {-18200000.0, -16000000.0, 21000000.0},
        {22000000.0, -12000000.0, 20200000.0},
        {-12000000.0, 23000000.0, 18000000.0},
    };
    SidereonAzimuthElevationRad azels[6];
    for (size_t i = 0; i < 6; ++i) {
        assert(sidereon_azimuth_elevation_rtklib(receiver, sat_positions[i], &azels[i]) ==
               SIDEREON_STATUS_OK);
        exact(azels[i].azimuth_rad, REF_RTK_AZEL[2 * i]);
        exact(azels[i].elevation_rad, REF_RTK_AZEL[2 * i + 1]);
        SidereonAzimuthElevationRad checked;
        assert(sidereon_try_azimuth_elevation_rtklib(receiver, sat_positions[i], &checked) ==
               SIDEREON_STATUS_OK);
        exact(checked.azimuth_rad, REF_RTK_AZEL[2 * i]);
        exact(checked.elevation_rad, REF_RTK_AZEL[2 * i + 1]);
    }
    SidereonAzimuthElevationRad undefined;
    assert(sidereon_azimuth_elevation_rtklib(receiver, receiver, &undefined) ==
           SIDEREON_STATUS_OK);
    assert(isnan(undefined.azimuth_rad) && isnan(undefined.elevation_rad));
    assert(sidereon_try_azimuth_elevation_rtklib(receiver, receiver, &undefined) ==
           SIDEREON_STATUS_INVALID_ARGUMENT);
    expect_error(SIDEREON_ENGINE_ERROR_FAMILY_DOP, "dop",
                 "sidereon_try_azimuth_elevation_rtklib", "invalid_input",
                 "{\"field\":\"satellite\",\"reason\":\"coincident with receiver\"}");
    assert(undefined.azimuth_rad == 0.0 && undefined.elevation_rad == 0.0);
    const double nonfinite[3] = {NAN, 0.0, 0.0};
    assert(sidereon_try_azimuth_elevation_rtklib(nonfinite, sat_positions[0], &undefined) ==
           SIDEREON_STATUS_INVALID_ARGUMENT);
    expect_error(SIDEREON_ENGINE_ERROR_FAMILY_DOP, "dop",
                 "sidereon_try_azimuth_elevation_rtklib", "invalid_input",
                 "{\"field\":\"receiver\",\"reason\":\"not finite\"}");
    assert(sidereon_try_azimuth_elevation_rtklib(receiver, nonfinite, &undefined) ==
           SIDEREON_STATUS_INVALID_ARGUMENT);
    expect_error(SIDEREON_ENGINE_ERROR_FAMILY_DOP, "dop",
                 "sidereon_try_azimuth_elevation_rtklib", "invalid_input",
                 "{\"field\":\"satellite\",\"reason\":\"not finite\"}");
    SidereonDop dop0, dop10;
    assert(sidereon_dop_rtklib(azels, 6, 0.0, &dop0) == SIDEREON_STATUS_OK);
    exact(dop0.gdop, REF_RTK_DOP0[0]);
    exact(dop0.pdop, REF_RTK_DOP0[1]);
    exact(dop0.hdop, REF_RTK_DOP0[2]);
    exact(dop0.vdop, REF_RTK_DOP0[3]);
    exact(dop0.tdop, REF_RTK_DOP0[4]);
    SidereonDop checked;
    assert(sidereon_try_dop_rtklib(azels, 6, 0.0, &checked) == SIDEREON_STATUS_OK);
    exact(checked.gdop, REF_RTK_DOP0[0]);
    assert(sidereon_try_dop_rtklib(azels, 3, 0.0, &checked) == SIDEREON_STATUS_SOLVE);
    expect_error(SIDEREON_ENGINE_ERROR_FAMILY_DOP, "dop", "sidereon_try_dop_rtklib",
                 "too_few_satellites", "{}");
    assert(sidereon_dop_rtklib(azels, 6, 10.0 * 3.14159265358979323846 / 180.0, &dop10) ==
           SIDEREON_STATUS_OK);
    exact(dop10.gdop, REF_RTK_DOP10[0]);
    exact(dop10.pdop, REF_RTK_DOP10[1]);
    exact(dop10.hdop, REF_RTK_DOP10[2]);
    exact(dop10.vdop, REF_RTK_DOP10[3]);
    exact(dop10.tdop, REF_RTK_DOP10[4]);

    /* Ocean tide loading RTKLIB HARDISP. */
    const SidereonOceanLoadingBlq blq = {
        .amplitude_m = {
            {0.00462, 0.00171, 0.00105, 0.00046, 0.00208, 0.00109, 0.00068, 0.00029, 0.00051, 0.00028, 0.00026},
            {0.00148, 0.00046, 0.00033, 0.00013, 0.00055, 0.00044, 0.00018, 0.00011, 0.00017, 0.00009, 0.00008},
            {0.00112, 0.00039, 0.00024, 0.00011, 0.00035, 0.00022, 0.00011, 0.00006, 0.00010, 0.00005, 0.00004},
        },
        .phase_deg = {
            {-63.7, -33.2, -85.2, -31.1, -67.3, -152.9, -69.5, 160.2, 6.0, 3.1, 1.5},
            {57.1, 86.2, 34.0, 88.5, 92.3, 12.1, 89.4, -27.5, -173.4, -176.2, -178.1},
            {64.2, 95.3, 41.6, 97.2, 54.8, -45.2, 51.3, -98.1, 15.2, 9.8, 4.1},
        },
    };
    double disp[3] = {0.0, 0.0, 0.0};
    assert(sidereon_ocean_tide_loading_rtklib(receiver, 2024, 6, 15, 12.5, &blq, disp) ==
           SIDEREON_STATUS_OK);
    vec3_exact(disp, REF_RTK_OCEAN_TIDE);
    assert(sidereon_ocean_tide_loading(receiver, 2024, 6, 15, 12.5, &blq, disp) ==
           SIDEREON_STATUS_OK);
    vec3_exact(disp, REF_RTK_OCEAN_TIDE);
    assert(sidereon_ocean_tide_loading_arg2(receiver, 2024, 6, 15, 12.5, &blq, disp) ==
           SIDEREON_STATUS_OK);
    assert(sidereon_ocean_tide_loading_rtklib(receiver, 1969, 6, 15, 12.5, &blq, disp) ==
           SIDEREON_STATUS_INVALID_ARGUMENT);
    SidereonStationTideError tide_err;
    assert(sidereon_station_tide_last_error(&tide_err) == SIDEREON_STATUS_OK);
    assert(tide_err.kind == SIDEREON_STATION_TIDE_ERROR_KIND_INVALID_INPUT);
}

static SidereonAraimRow make_araim_row(const char *id, double x, double y, double z,
                                       uint32_t system, double elev) {
    double n = sqrt(x * x + y * y + z * z);
    return (SidereonAraimRow){
        .sat_id = id,
        .line_of_sight = {.e_x = x / n, .e_y = y / n, .e_z = z / n},
        .system = system,
        .elevation_rad = elev,
    };
}

static void test_araim(void) {
    assert(sidereon_araim_algorithm_default() == SIDEREON_ARAIM_ALGORITHM_CONSERVATIVE);

    const SidereonAraimRow rows[10] = {
        make_araim_row("G01", 0.6, 0.3, 0.7, SIDEREON_GNSS_SYSTEM_GPS, 0.7),
        make_araim_row("G02", -0.5, 0.5, 0.7, SIDEREON_GNSS_SYSTEM_GPS, 0.65),
        make_araim_row("G03", 0.2, -0.7, 0.68, SIDEREON_GNSS_SYSTEM_GPS, 0.6),
        make_araim_row("G04", -0.6, -0.4, 0.68, SIDEREON_GNSS_SYSTEM_GPS, 0.55),
        make_araim_row("G05", 0.1, 0.1, 0.99, SIDEREON_GNSS_SYSTEM_GPS, 1.2),
        make_araim_row("E01", 0.7, -0.2, 0.68, SIDEREON_GNSS_SYSTEM_GALILEO, 0.72),
        make_araim_row("E02", -0.3, 0.7, 0.65, SIDEREON_GNSS_SYSTEM_GALILEO, 0.62),
        make_araim_row("E03", -0.7, -0.1, 0.7, SIDEREON_GNSS_SYSTEM_GALILEO, 0.68),
        make_araim_row("E04", 0.2, 0.65, 0.73, SIDEREON_GNSS_SYSTEM_GALILEO, 0.75),
        make_araim_row("E05", -0.1, -0.7, 0.7, SIDEREON_GNSS_SYSTEM_GALILEO, 0.66),
    };
    const uint32_t clocks[2] = {SIDEREON_GNSS_SYSTEM_GPS, SIDEREON_GNSS_SYSTEM_GALILEO};
    const SidereonAraimGeometry geometry = {
        .rows = rows,
        .row_count = 10,
        .receiver = {.lat_rad = 0.85, .lon_rad = 0.15, .height_m = 100.0},
        .clock_systems = clocks,
        .clock_system_count = 2,
    };
    const SidereonAraimSatelliteIsmModel sat_model = {
        .sigma_ura_m = 1.0,
        .sigma_ure_m = 0.5,
        .has_effective_sigma_int_m = true,
        .effective_sigma_int_m = 1.0,
        .has_effective_sigma_acc_m = true,
        .effective_sigma_acc_m = 0.5,
        .b_nom_m = 0.75,
        .p_sat = 1.0e-5,
    };
    const SidereonAraimConstellationIsm consts[2] = {
        {.system = SIDEREON_GNSS_SYSTEM_GPS, .p_const = 1.0e-4, .default_sat = sat_model},
        {.system = SIDEREON_GNSS_SYSTEM_GALILEO, .p_const = 1.0e-4, .default_sat = sat_model},
    };
    const SidereonAraimIsm ism = {
        .constellations = consts,
        .constellation_count = 2,
        .satellites = NULL,
        .satellite_count = 0,
    };
    const SidereonAraimIntegrityAllocation alloc = {
        .phmi_total = 1.0e-7,
        .phmi_vert = 9.8e-8,
        .phmi_hor = 2.0e-9,
        .pfa_vert = 3.9e-6,
        .pfa_hor = 9.0e-8,
        .p_threshold_unmonitored = 8.0e-8,
        .max_fault_order = 2,
        .p_emt = 1.0e-5,
    };

    SidereonAraimDetailedResult *cons_det = NULL;
    SidereonAraimDetailedResult *afp_det = NULL;
    SidereonAraimResult *cons_simple = NULL;
    SidereonAraimResult *cons_from_det = NULL;
    assert(sidereon_araim_detailed(&geometry, &ism, &alloc, SIDEREON_ARAIM_ALGORITHM_CONSERVATIVE,
                                   &cons_det) == SIDEREON_STATUS_OK);
    assert(sidereon_araim_with_algorithm(&geometry, &ism, &alloc,
                                         SIDEREON_ARAIM_ALGORITHM_CONSERVATIVE,
                                         &cons_simple) == SIDEREON_STATUS_OK);
    assert(sidereon_araim_detailed_result_result(cons_det, &cons_from_det) == SIDEREON_STATUS_OK);
    bool eq = false;
    assert(sidereon_araim_result_equal(cons_simple, cons_from_det, &eq) == SIDEREON_STATUS_OK && eq);
    SidereonAraimSummary sum;
    assert(sidereon_araim_result_summary(cons_from_det, &sum) == SIDEREON_STATUS_OK);
    exact(sum.hpl_m, REF_ARAIM_CONS[0]);
    exact(sum.vpl_m, REF_ARAIM_CONS[1]);
    exact(sum.emt_m, REF_ARAIM_CONS[2]);
    exact(sum.p_unmonitored, REF_ARAIM_CONS[3]);
    assert(sum.available == (REF_ARAIM_CONS_AVAIL != 0));

    size_t written = 0, required = 0;
    assert(sidereon_araim_detailed_result_mode_statuses(cons_det, NULL, 0, &written, &required) ==
           SIDEREON_STATUS_OK && written == 0 && required == REF_ARAIM_CONS_STATUS_COUNT);
    SidereonFaultModeStatus statuses[REF_ARAIM_CONS_STATUS_COUNT];
    assert(sidereon_araim_detailed_result_mode_statuses(cons_det, statuses, 1, &written,
                                                        &required) == SIDEREON_STATUS_INVALID_ARGUMENT);
    assert(sidereon_araim_detailed_result_mode_statuses(cons_det, statuses,
                                                        REF_ARAIM_CONS_STATUS_COUNT, &written,
                                                        &required) == SIDEREON_STATUS_OK);
    assert(written == REF_ARAIM_CONS_STATUS_COUNT);
    for (size_t i = 0; i < REF_ARAIM_CONS_STATUS_COUNT; ++i) {
        assert((uint32_t)statuses[i] == REF_ARAIM_CONS_STATUSES[i]);
    }

    assert(sidereon_araim_detailed(&geometry, &ism, &alloc, SIDEREON_ARAIM_ALGORITHM_ADD_FIRST_PASS,
                                   &afp_det) == SIDEREON_STATUS_OK);
    assert(sidereon_araim_detailed_result_equal(cons_det, cons_det, &eq) == SIDEREON_STATUS_OK && eq);
    SidereonAraimResult *afp_res = NULL;
    assert(sidereon_araim_detailed_result_result(afp_det, &afp_res) == SIDEREON_STATUS_OK);
    assert(sidereon_araim_result_summary(afp_res, &sum) == SIDEREON_STATUS_OK);
    exact(sum.hpl_m, REF_ARAIM_AFP[0]);
    exact(sum.vpl_m, REF_ARAIM_AFP[1]);
    exact(sum.emt_m, REF_ARAIM_AFP[2]);
    exact(sum.p_unmonitored, REF_ARAIM_AFP[3]);
    assert(sum.available == (REF_ARAIM_AFP_AVAIL != 0));
    SidereonFaultModeStatus afp_statuses[REF_ARAIM_AFP_STATUS_COUNT];
    assert(sidereon_araim_detailed_result_mode_statuses(afp_det, afp_statuses,
                                                        REF_ARAIM_AFP_STATUS_COUNT, &written,
                                                        &required) == SIDEREON_STATUS_OK);
    for (size_t i = 0; i < REF_ARAIM_AFP_STATUS_COUNT; ++i) {
        assert((uint32_t)afp_statuses[i] == REF_ARAIM_AFP_STATUSES[i]);
    }

    SidereonAraimIntegrityAllocation limited = alloc;
    limited.max_fault_order = 0;
    assert(sidereon_araim_algorithm_default() == SIDEREON_ARAIM_ALGORITHM_CONSERVATIVE);
    SidereonAraimResult *limited_res = NULL;
    assert(sidereon_araim(&geometry, &ism, &limited, &limited_res) == SIDEREON_STATUS_OK);
    assert(sidereon_araim_result_summary(limited_res, &sum) == SIDEREON_STATUS_OK);
    assert(sum.fault_mode_count == REF_ARAIM_LIMITED_MODE_COUNT);
    sidereon_araim_result_free(limited_res);

    SidereonAraimResult *auto_res = NULL, *auto_from_det = NULL;
    SidereonAraimDetailedResult *auto_det = NULL;
    assert(sidereon_araim_with_algorithm(&geometry, &ism, &limited,
                                         SIDEREON_ARAIM_ALGORITHM_MAAST_AUTOMATIC, &auto_res) ==
           SIDEREON_STATUS_OK);
    assert(sidereon_araim_detailed(&geometry, &ism, &limited,
                                   SIDEREON_ARAIM_ALGORITHM_MAAST_AUTOMATIC, &auto_det) ==
           SIDEREON_STATUS_OK);
    assert(sidereon_araim_detailed_result_result(auto_det, &auto_from_det) == SIDEREON_STATUS_OK);
    assert(sidereon_araim_result_equal(auto_res, auto_from_det, &eq) == SIDEREON_STATUS_OK && eq);
    assert(sidereon_araim_result_summary(auto_res, &sum) == SIDEREON_STATUS_OK);
    exact(sum.hpl_m, REF_ARAIM_AUTO[0]);
    exact(sum.vpl_m, REF_ARAIM_AUTO[1]);
    exact(sum.emt_m, REF_ARAIM_AUTO[2]);
    exact(sum.p_unmonitored, REF_ARAIM_AUTO[3]);
    assert(sum.available == (REF_ARAIM_AUTO_AVAIL != 0));
    assert(sum.fault_mode_count == REF_ARAIM_AUTO_STATUS_COUNT);
    assert(sum.fault_mode_count > REF_ARAIM_LIMITED_MODE_COUNT);
    SidereonFaultModeStatus auto_statuses[REF_ARAIM_AUTO_STATUS_COUNT];
    assert(sidereon_araim_detailed_result_mode_statuses(
               auto_det, auto_statuses, REF_ARAIM_AUTO_STATUS_COUNT, &written, &required) ==
           SIDEREON_STATUS_OK && written == REF_ARAIM_AUTO_STATUS_COUNT);
    for (size_t i = 0; i < written; ++i) {
        assert((uint32_t)auto_statuses[i] == REF_ARAIM_AUTO_STATUSES[i]);
    }
    sidereon_araim_result_free(auto_from_det);
    sidereon_araim_detailed_result_free(auto_det);
    sidereon_araim_result_free(auto_res);

    /* Small geometry includes an unmonitorable mode. */
    const SidereonAraimGeometry small_geom = {
        .rows = rows,
        .row_count = 5,
        .receiver = {.lat_rad = 0.85, .lon_rad = 0.15, .height_m = 100.0},
        .clock_systems = clocks,
        .clock_system_count = 1,
    };
    const SidereonAraimIsm small_ism = {
        .constellations = consts,
        .constellation_count = 1,
        .satellites = NULL,
        .satellite_count = 0,
    };
    const SidereonAraimIntegrityAllocation small_alloc = {
        .phmi_total = 1.0e-4,
        .phmi_vert = 9.0e-5,
        .phmi_hor = 1.0e-5,
        .pfa_vert = 3.9e-6,
        .pfa_hor = 9.0e-8,
        .p_threshold_unmonitored = 1.0e-12,
        .max_fault_order = 2,
        .p_emt = 1.0e-5,
    };
    SidereonAraimDetailedResult *small_det = NULL;
    assert(sidereon_araim_detailed(&small_geom, &small_ism, &small_alloc,
                                   SIDEREON_ARAIM_ALGORITHM_CONSERVATIVE, &small_det) ==
           SIDEREON_STATUS_OK);
    assert(sidereon_araim_detailed_result_equal(cons_det, small_det, &eq) == SIDEREON_STATUS_OK &&
           !eq);
    SidereonFaultModeStatus small_statuses[REF_ARAIM_SMALL_STATUS_COUNT];
    assert(sidereon_araim_detailed_result_mode_statuses(small_det, small_statuses,
                                                        REF_ARAIM_SMALL_STATUS_COUNT, &written,
                                                        &required) == SIDEREON_STATUS_OK);
    for (size_t i = 0; i < REF_ARAIM_SMALL_STATUS_COUNT; ++i) {
        assert((uint32_t)small_statuses[i] == REF_ARAIM_SMALL_STATUSES[i]);
    }

    /* Refusals: invalid algorithm code, invalid allocation, and invalid ISM limits. */
    SidereonAraimDetailedResult *bad = NULL;
    assert(sidereon_araim_detailed(&geometry, &ism, &alloc, 99, &bad) ==
           SIDEREON_STATUS_INVALID_ARGUMENT && bad == NULL);
    expect_message("sidereon_araim_detailed: invalid algorithm 99");
    SidereonAraimIntegrityAllocation bad_alloc = alloc;
    bad_alloc.phmi_total = 0.0;
    assert(sidereon_araim_detailed(&geometry, &ism, &bad_alloc,
                                   SIDEREON_ARAIM_ALGORITHM_CONSERVATIVE, &bad) ==
           SIDEREON_STATUS_INVALID_ARGUMENT && bad == NULL);
    expect_error(SIDEREON_ENGINE_ERROR_FAMILY_ARAIM, "araim",
                 "sidereon_araim_detailed", "invalid_allocation",
                 "{}");

    SidereonAraimIntegrityAllocation both_zero_alloc = alloc;
    both_zero_alloc.phmi_vert = 0.0;
    both_zero_alloc.phmi_hor = 0.0;
    assert(sidereon_araim_detailed(&geometry, &ism, &both_zero_alloc,
                                   SIDEREON_ARAIM_ALGORITHM_CONSERVATIVE, &bad) ==
           SIDEREON_STATUS_INVALID_ARGUMENT && bad == NULL);
    expect_error(SIDEREON_ENGINE_ERROR_FAMILY_ARAIM, "araim",
                 "sidereon_araim_detailed", "invalid_allocation",
                 "{}");

    SidereonAraimIntegrityAllocation tiny_prob_alloc = alloc;
    tiny_prob_alloc.p_threshold_unmonitored = 1.0e-101;
    assert(sidereon_araim_detailed(&geometry, &ism, &tiny_prob_alloc,
                                   SIDEREON_ARAIM_ALGORITHM_CONSERVATIVE, &bad) ==
           SIDEREON_STATUS_INVALID_ARGUMENT && bad == NULL);
    expect_error(SIDEREON_ENGINE_ERROR_FAMILY_ARAIM, "araim",
                 "sidereon_araim_detailed", "invalid_allocation",
                 "{}");

    SidereonAraimConstellationIsm bad_consts[2] = { consts[0], consts[1] };
    bad_consts[0].default_sat.b_nom_m = 1.0e31;
    const SidereonAraimIsm bad_bias_ism = {
        .constellations = bad_consts,
        .constellation_count = 2,
        .satellites = NULL,
        .satellite_count = 0,
    };
    assert(sidereon_araim_detailed(&geometry, &bad_bias_ism, &alloc,
                                   SIDEREON_ARAIM_ALGORITHM_CONSERVATIVE, &bad) ==
           SIDEREON_STATUS_INVALID_ARGUMENT && bad == NULL);
    expect_error(SIDEREON_ENGINE_ERROR_FAMILY_ARAIM, "araim",
                 "sidereon_araim_detailed", "invalid_ism",
                 "{}");

    /* sidereon_reliability_araim refuses effective range sigmas outside [1e-30, 1e30] m. */
    SidereonReliabilityOptions rel_opts;
    assert(sidereon_reliability_options_init(&rel_opts) == SIDEREON_STATUS_OK);
    SidereonAraimConstellationIsm rel_consts[2] = { consts[0], consts[1] };
    rel_consts[0].default_sat.has_effective_sigma_int_m = true;
    rel_consts[0].default_sat.effective_sigma_int_m = 1.0e-31;
    rel_consts[0].default_sat.has_effective_sigma_acc_m = true;
    rel_consts[0].default_sat.effective_sigma_acc_m = 1.0e-31;
    const SidereonAraimIsm rel_small_sigma_ism = {
        .constellations = rel_consts,
        .constellation_count = 2,
        .satellites = NULL,
        .satellite_count = 0,
    };
    SidereonReliabilityReport *rel_bad = NULL;
    assert(sidereon_reliability_araim(&geometry, &rel_small_sigma_ism, &rel_opts, &rel_bad) ==
           SIDEREON_STATUS_INVALID_ARGUMENT && rel_bad == NULL);
    expect_error(SIDEREON_ENGINE_ERROR_FAMILY_ARAIM, "araim",
                 "sidereon_reliability_araim", "invalid_ism",
                 "{}");

    rel_consts[0].default_sat.effective_sigma_int_m = 1.0e31;
    rel_consts[0].default_sat.effective_sigma_acc_m = 1.0e31;
    assert(sidereon_reliability_araim(&geometry, &rel_small_sigma_ism, &rel_opts, &rel_bad) ==
           SIDEREON_STATUS_INVALID_ARGUMENT && rel_bad == NULL);
    expect_error(SIDEREON_ENGINE_ERROR_FAMILY_ARAIM, "araim",
                 "sidereon_reliability_araim", "invalid_ism",
                 "{}");

    /* NRLMSISE-00 newly refused domain bounds: day of year and latitude. */
    SidereonAtmosphereInput atm_in = sidereon_atmosphere_input_default();
    const SidereonAtmosphereReferenceIndices atm_reference = sidereon_atmosphere_reference_indices();
    atm_in.f107 = atm_reference.f107;
    atm_in.f107a = atm_reference.f107a;
    atm_in.ap = atm_reference.ap;
    atm_in.year = 2024;
    atm_in.doy = 0;
    atm_in.sec = 3600.0;
    atm_in.alt_km = 400.0;
    atm_in.lat_deg = 30.0;
    atm_in.lon_deg = -90.0;
    SidereonAtmosphereOutput atm_out = {0};
    assert(sidereon_atmosphere_nrlmsise00(&atm_in, &atm_out) == SIDEREON_STATUS_INVALID_ARGUMENT);
    expect_error(SIDEREON_ENGINE_ERROR_FAMILY_ATMOSPHERE, "atmosphere",
                 "sidereon_atmosphere_nrlmsise00", "out_of_domain",
                 "{\"field\":\"doy\"}");

    atm_in.doy = 100;
    atm_in.lat_deg = 91.0;
    assert(sidereon_atmosphere_nrlmsise00(&atm_in, &atm_out) == SIDEREON_STATUS_INVALID_ARGUMENT);
    expect_error(SIDEREON_ENGINE_ERROR_FAMILY_ATMOSPHERE, "atmosphere",
                 "sidereon_atmosphere_nrlmsise00", "out_of_domain",
                 "{\"field\":\"g_lat\"}");

    sidereon_araim_detailed_result_free(small_det);
    sidereon_araim_detailed_result_free(afp_det);
    sidereon_araim_detailed_result_free(cons_det);
    sidereon_araim_result_free(afp_res);
    sidereon_araim_result_free(cons_from_det);
    sidereon_araim_result_free(cons_simple);
}

static void test_chi2(void) {
    double v = 0.0;
    assert(sidereon_chi2_inv_accurate(0.95, 4, &v) == SIDEREON_STATUS_OK);
    exact(v, REF_CHI2[0]);
    assert(sidereon_chi2_isf_accurate(0.05, 4, &v) == SIDEREON_STATUS_OK);
    exact(v, REF_CHI2[1]);
    assert(sidereon_chi2_inv_cephes(0.95, 4, &v) == SIDEREON_STATUS_OK);
    exact(v, REF_CHI2[2]);
    assert(sidereon_chi2_isf_cephes(0.05, 4, &v) == SIDEREON_STATUS_OK);
    exact(v, REF_CHI2[3]);
    assert(sidereon_chi2_isf_accurate(1.0e-300, 5, &v) == SIDEREON_STATUS_OK);
    exact(v, REF_CHI2[4]);
    assert(sidereon_chi2_isf_cephes(1.0e-300, 5, &v) == SIDEREON_STATUS_OK);
    exact(v, REF_CHI2[5]);
    assert(sidereon_chi2_inv_accurate(1.0e-300, 5, &v) == SIDEREON_STATUS_OK);
    exact(v, REF_CHI2[6]);
    assert(sidereon_chi2_inv_cephes(1.0e-300, 5, &v) == SIDEREON_STATUS_OK);
    exact(v, REF_CHI2[7]);

    /* Refusals: zero DOF and out-of-range probability. */
    assert(sidereon_chi2_inv_accurate(0.5, 0, &v) == SIDEREON_STATUS_INVALID_ARGUMENT);
    assert(sidereon_last_quality_error_kind() == SIDEREON_QUALITY_ERROR_KIND_INVALID_DOF);
    assert(sidereon_chi2_isf_cephes(0.0, 4, &v) == SIDEREON_STATUS_INVALID_ARGUMENT);
    assert(sidereon_last_quality_error_kind() == SIDEREON_QUALITY_ERROR_KIND_INVALID_PROBABILITY);
}

static void check_att_eval(const SidereonGnssAttitudeEvaluation *e, const uint64_t pins[22],
                           uint32_t expected_mode, bool has_nom, bool has_orb, bool has_dyb) {
    assert((uint32_t)e->mode == expected_mode);
    exact(e->yaw_rad, pins[0]);
    assert(e->has_nominal_yaw_rad == has_nom);
    if (has_nom) {
        exact(e->nominal_yaw_rad, pins[1]);
    }
    exact(e->beta_rad, pins[2]);
    assert(e->has_orbit_angle_rad == has_orb);
    if (has_orb) {
        exact(e->orbit_angle_rad, pins[3]);
    }
    vec3_exact(e->body_x, pins + 4);
    vec3_exact(e->body_y, pins + 7);
    vec3_exact(e->body_z, pins + 10);
    assert(e->has_dyb == has_dyb);
    if (has_dyb) {
        vec3_exact(e->dyb.d, pins + 13);
        vec3_exact(e->dyb.y, pins + 16);
        vec3_exact(e->dyb.b, pins + 19);
    }
}

static void test_gnss_attitude(void) {
    assert(sidereon_turn_timing_default() == SIDEREON_TURN_TIMING_GEOMETRIC);

    SidereonZonalHarmonics gravity = sidereon_zonal_harmonics_default();
    SidereonCircularElements circ = {
        .a_km = 26560.0,
        .ex = 0.0,
        .ey = 0.0,
        .i_rad = 0.409,
        .raan_rad = 0.0,
        .mean_latitude_argument_rad = 4.9,
    };
    SidereonEcksteinHechlerPropagator *eh = NULL;
    assert(sidereon_eckstein_hechler_propagator_from_mean_elements_with_terms(
               0.0, circ, gravity, SIDEREON_ECKSTEIN_HECHLER_TERMS_OREKIT, &eh) ==
           SIDEREON_STATUS_OK);
    SidereonOrbitAttitudeTrajectory *traj = NULL;
    assert(sidereon_orbit_attitude_trajectory_from_eckstein_hechler(eh, &traj) ==
           SIDEREON_STATUS_OK);

    SidereonGnssAttitudeLaw *gps_iir = NULL;
    assert(sidereon_gnss_attitude_law_for_block(SIDEREON_GNSS_BLOCK_GPS_IIR, 0, &gps_iir) ==
           SIDEREON_STATUS_OK);
    SidereonGnssAttitudeLaw *gal_rate = NULL;
    assert(sidereon_gnss_attitude_law_galileo_iov_yaw_rate(0.002, &gal_rate) == SIDEREON_STATUS_OK);

    SidereonGnssAttitudeEvaluation eval;
    assert(sidereon_gnss_attitude_with_turn_timing(gps_iir, traj, 0.0,
                                                   SIDEREON_TURN_TIMING_GEOMETRIC, &eval) ==
           SIDEREON_STATUS_OK);
    check_att_eval(&eval, REF_ATT_GEO, REF_ATT_GEO_MODE, REF_ATT_GEO_HAS_NOM != 0,
                   REF_ATT_GEO_HAS_ORB != 0, REF_ATT_GEO_HAS_DYB != 0);

    assert(sidereon_gnss_attitude_with_turn_timing(gps_iir, traj, 0.0,
                                                   SIDEREON_TURN_TIMING_OREKIT_SINGLE_EPOCH,
                                                   &eval) == SIDEREON_STATUS_OK);
    check_att_eval(&eval, REF_ATT_SINGLE, REF_ATT_SINGLE_MODE, REF_ATT_SINGLE_HAS_NOM != 0,
                   REF_ATT_SINGLE_HAS_ORB != 0, REF_ATT_SINGLE_HAS_DYB != 0);

    assert(sidereon_gnss_attitude_with_turn_timing(gal_rate, traj, 0.0,
                                                   SIDEREON_TURN_TIMING_OREKIT_SINGLE_EPOCH,
                                                   &eval) == SIDEREON_STATUS_OK);
    check_att_eval(&eval, REF_ATT_GAL_RATE, REF_ATT_GAL_RATE_MODE, REF_ATT_GAL_RATE_HAS_NOM != 0,
                   REF_ATT_GAL_RATE_HAS_ORB != 0, REF_ATT_GAL_RATE_HAS_DYB != 0);

    /* Stateful OrekitGnssAttitudeProvider across noon turn. */
    const double seq_epochs[4] = {-600.0, 0.0, 400.0, 800.0};
    SidereonOrekitGnssAttitudeProvider *provider = NULL;
    assert(sidereon_orekit_gnss_attitude_provider_new(gps_iir, &provider) == SIDEREON_STATUS_OK);
    for (size_t i = 0; i < 4; ++i) {
        assert(sidereon_orekit_gnss_attitude_provider_attitude(provider, traj, seq_epochs[i],
                                                               &eval) == SIDEREON_STATUS_OK);
        check_att_eval(&eval, REF_ATT_SEQ_REUSED + 22 * i, REF_ATT_SEQ_REUSED_MODES[i],
                       true, true, true);
        assert(sidereon_gnss_attitude_with_turn_timing(gps_iir, traj, seq_epochs[i],
                                                       SIDEREON_TURN_TIMING_OREKIT_SINGLE_EPOCH,
                                                       &eval) == SIDEREON_STATUS_OK);
        check_att_eval(&eval, REF_ATT_SEQ_SINGLE + 22 * i, REF_ATT_SEQ_SINGLE_MODES[i],
                       true, true, true);
    }

    /* Radial-Sun dense-output orbit: OrbitNormal has no nominal_yaw/dyb; GpsIIR refuses degenerate_geometry. */
    SidereonStatePropagationConfig cfg;
    assert(sidereon_state_propagation_config_init(&cfg) == SIDEREON_STATUS_OK);
    cfg.epoch_s = 0.0;
    for (size_t i = 0; i < 3; ++i) {
        cfg.position_km[i] = from_bits(REF_ATT_RADIAL_R0[i]);
        cfg.velocity_km_s[i] = from_bits(REF_ATT_RADIAL_V0[i]);
    }
    cfg.force_model = SIDEREON_PROPAGATION_FORCE_MODEL_TWO_BODY;
    cfg.integrator = SIDEREON_PROPAGATION_INTEGRATOR_DP54;
    SidereonCartesianState final_st;
    SidereonDenseOutput *dense = NULL;
    assert(sidereon_propagate_state_with_dense_output(&cfg, 300.0, NULL, NULL, 0, &final_st,
                                                      &dense) == SIDEREON_STATUS_OK);
    assert(dense != NULL);
    SidereonOrbitAttitudeTrajectory *radial_traj = NULL;
    assert(sidereon_orbit_attitude_trajectory_from_dense_output(dense, &radial_traj) ==
           SIDEREON_STATUS_OK);
    SidereonGnssAttitudeLaw *orbit_normal = NULL;
    assert(sidereon_gnss_attitude_law_orbit_normal(&orbit_normal) == SIDEREON_STATUS_OK);
    assert(sidereon_gnss_attitude_with_turn_timing(orbit_normal, radial_traj, 0.0,
                                                   SIDEREON_TURN_TIMING_OREKIT_SINGLE_EPOCH,
                                                   &eval) == SIDEREON_STATUS_OK);
    check_att_eval(&eval, REF_ATT_RADIAL, REF_ATT_RADIAL_MODE, false,
                   REF_ATT_RADIAL_HAS_ORB != 0, false);

    assert(sidereon_gnss_attitude_with_turn_timing(gps_iir, radial_traj, 0.0,
                                                   SIDEREON_TURN_TIMING_OREKIT_SINGLE_EPOCH,
                                                   &eval) == SIDEREON_STATUS_INVALID_ARGUMENT);
    expect_error(SIDEREON_ENGINE_ERROR_FAMILY_GNSS_ATTITUDE, "gnss_attitude",
                 "sidereon_gnss_attitude_with_turn_timing", "degenerate_geometry",
                 "{\"t_s\":{\"decimal\":\"0\",\"bits_hex\":\"0000000000000000\"}}");

    /* Invalid yaw rate evaluated through gnss_attitude_with_turn_timing and invalid TurnTiming code. */
    SidereonGnssAttitudeLaw *bad_law = NULL;
    assert(sidereon_gnss_attitude_law_galileo_iov_yaw_rate(0.0, &bad_law) == SIDEREON_STATUS_OK &&
           bad_law != NULL);
    assert(sidereon_gnss_attitude_with_turn_timing(bad_law, traj, 0.0,
                                                   SIDEREON_TURN_TIMING_OREKIT_SINGLE_EPOCH,
                                                   &eval) == SIDEREON_STATUS_INVALID_ARGUMENT);
    expect_error(SIDEREON_ENGINE_ERROR_FAMILY_GNSS_ATTITUDE, "gnss_attitude",
                 "sidereon_gnss_attitude_with_turn_timing", "invalid_parameter",
                 "{\"field\":\"yaw_rate_rad_s\",\"value\":{\"decimal\":\"0\",\"bits_hex\":\"0000000000000000\"}}");
    sidereon_gnss_attitude_law_free(bad_law);
    assert(sidereon_gnss_attitude_with_turn_timing(gps_iir, traj, 0.0, 99, &eval) ==
           SIDEREON_STATUS_INVALID_ARGUMENT);

    sidereon_gnss_attitude_law_free(orbit_normal);
    sidereon_orbit_attitude_trajectory_free(radial_traj);
    sidereon_dense_output_free(dense);
    sidereon_orekit_gnss_attitude_provider_free(provider);
    sidereon_gnss_attitude_law_free(gal_rate);
    sidereon_gnss_attitude_law_free(gps_iir);
    sidereon_orbit_attitude_trajectory_free(traj);
    sidereon_eckstein_hechler_propagator_free(eh);
}

static void test_eclipse_and_srp(void) {
    const double sun[3] = {149597870700.0, 0.0, 0.0};
    const double sat_umbra[3] = {-7000000.0, 0.0, 0.0};
    const double sat_penumbra[3] = {-10000000.0, 6410000.0, 0.0};
    const double sat_sunlit[3] = {7000000.0, 0.0, 0.0};
    const double moon_eclipse[3] = {384400000.0, 0.0, 0.0};
    const double sat_lunar[3] = {380000000.0, 1500000.0, 0.0};
    const double moon_overlap[3] = {-7000000.0 + 384400000.0, 6410000.0, 0.0};

    double v = 0.0;
    assert(sidereon_orekit_earth_lighting_ratio_m(sat_umbra, sun,
                                                  SIDEREON_EARTH_SHADOW_MODEL_SPHERICAL, &v) ==
           SIDEREON_STATUS_OK);
    exact(v, REF_ECLIPSE_RATIOS[0]);
    assert(sidereon_orekit_earth_lighting_ratio_m(sat_penumbra, sun,
                                                  SIDEREON_EARTH_SHADOW_MODEL_WGS84_OBLATE, &v) ==
           SIDEREON_STATUS_OK);
    exact(v, REF_ECLIPSE_RATIOS[1]);
    assert(sidereon_orekit_earth_lighting_ratio_m(sat_sunlit, sun,
                                                  SIDEREON_EARTH_SHADOW_MODEL_SPHERICAL, &v) ==
           SIDEREON_STATUS_OK);
    exact(v, REF_ECLIPSE_RATIOS[2]);
    assert(sidereon_orekit_moon_lighting_ratio_m(sat_lunar, sun, moon_eclipse, &v) ==
           SIDEREON_STATUS_OK);
    exact(v, REF_ECLIPSE_RATIOS[3]);
    assert(sidereon_orekit_earth_moon_lighting_ratio_m(sat_penumbra, sun, moon_overlap,
                                                       SIDEREON_EARTH_SHADOW_MODEL_WGS84_OBLATE,
                                                       &v) == SIDEREON_STATUS_OK);
    exact(v, REF_ECLIPSE_RATIOS[4]);
    assert(sidereon_orekit_earth_moon_shadow_fraction_m(sat_penumbra, sun, moon_overlap,
                                                        SIDEREON_EARTH_SHADOW_MODEL_WGS84_OBLATE,
                                                        &v) == SIDEREON_STATUS_OK);
    exact(v, REF_ECLIPSE_RATIOS[5]);

    SidereonRadiationShadowOptions shadow_moon = sidereon_radiation_shadow_options_default();
    SidereonRadiationShadowOptions shadow_no_moon = shadow_moon;
    shadow_no_moon.moon_eclipse_enabled = false;
    SidereonForceModel *srp_moon = NULL;
    SidereonForceModel *srp_no_moon = NULL;
    assert(sidereon_solar_radiation_pressure_with_pressure_and_spacecraft(
               1.25, 15.0, 1200.0, 4.56e-6, 149597870700.0, shadow_moon, &srp_moon) ==
           SIDEREON_STATUS_OK);
    assert(sidereon_solar_radiation_pressure_with_pressure_and_spacecraft(
               1.25, 15.0, 1200.0, 4.56e-6, 149597870700.0, shadow_no_moon, &srp_no_moon) ==
           SIDEREON_STATUS_OK);
    SidereonVector3 acc;
    SidereonVector3 v_sat = {{sat_penumbra[0], sat_penumbra[1], sat_penumbra[2]}};
    SidereonVector3 v_sun = {{sun[0], sun[1], sun[2]}};
    SidereonVector3 v_moon = {{moon_overlap[0], moon_overlap[1], moon_overlap[2]}};
    assert(sidereon_solar_radiation_pressure_acceleration_with_orekit_eclipse_m(
               srp_moon, v_sat, v_sun, v_moon, &acc) == SIDEREON_STATUS_OK);
    vec3_exact(acc.xyz, REF_SRP_ACC_MOON);
    assert(sidereon_solar_radiation_pressure_acceleration_with_orekit_eclipse_m(
               srp_no_moon, v_sat, v_sun, v_moon, &acc) == SIDEREON_STATUS_OK);
    vec3_exact(acc.xyz, REF_SRP_ACC_NO_MOON);

    /* Refusals: zero satellite position and invalid spacecraft mass. */
    const double zero[3] = {0.0, 0.0, 0.0};
    assert(sidereon_orekit_earth_lighting_ratio_m(zero, sun,
                                                  SIDEREON_EARTH_SHADOW_MODEL_SPHERICAL, &v) ==
           SIDEREON_STATUS_INVALID_ARGUMENT);
    expect_error(SIDEREON_ENGINE_ERROR_FAMILY_ECLIPSE, "eclipse",
                 "sidereon_orekit_earth_lighting_ratio_m", "invalid_input",
                 "{\"field\":\"sat_pos\",\"reason\":\"zero vector\"}");
    SidereonForceModel *bad_srp = NULL;
    assert(sidereon_solar_radiation_pressure_with_pressure_and_spacecraft(
               1.25, 15.0, 0.0, 4.56e-6, 149597870700.0, shadow_moon, &bad_srp) ==
           SIDEREON_STATUS_INVALID_ARGUMENT && bad_srp == NULL);
    expect_error(SIDEREON_ENGINE_ERROR_FAMILY_PROPAGATION, "propagation",
                 "sidereon_solar_radiation_pressure_with_pressure_and_spacecraft", "invalid_input",
                 "{\"message\":\"mass_kg must be finite and positive\",\"reason\":\"mass_kg must be finite and positive\"}");

    sidereon_force_model_free(srp_moon);
    sidereon_force_model_free(srp_no_moon);
}

static void test_frames_and_orientation(void) {
    SidereonTimeScales ts;
    assert(sidereon_timescales_from_utc(2020, 6, 24, 12, 0, 0.0, &ts) == SIDEREON_STATUS_OK);
    const double vec[3] = {7000.0, -1200.0, 3400.0};
    double to_mod[3], back_gcrs[3];
    assert(sidereon_frame_gcrs_to_mean_of_date_vector(vec, &ts, to_mod) == SIDEREON_STATUS_OK);
    vec3_exact(to_mod, REF_FRAME_GCRS_TO_MOD);
    assert(sidereon_frame_mean_of_date_to_gcrs_vector(to_mod, &ts, back_gcrs) ==
           SIDEREON_STATUS_OK);
    vec3_exact(back_gcrs, REF_FRAME_MOD_TO_GCRS);

    const double target_itrs[3] = {4200.0, 1200.0, 5100.0};
    double topo[3];
    assert(sidereon_frame_itrs_to_topocentric_skyfield(target_itrs, 51.4769, -0.0005, 0.05,
                                                       topo) == SIDEREON_STATUS_OK);
    vec3_exact(topo, REF_FRAME_TOPO_SKYFIELD);

    const double tt[2] = {2459024.5, 0.5};
    const double ut1[2] = {2459024.5, 0.499998};
    const double pm[2] = {1.0e-6, 1.5e-6};
    SidereonIau2006Rotation *rot_new = NULL;
    assert(sidereon_iau2006_rotation_new(tt, ut1, pm, &rot_new) == SIDEREON_STATUS_OK);
    double mat[9], out_v[3];
    assert(sidereon_iau2006_rotation_gcrs_to_cirs_matrix(rot_new, mat) == SIDEREON_STATUS_OK);
    for (size_t i = 0; i < 9; ++i) exact(mat[i], REF_IAU_GCRS_TO_CIRS[i]);
    assert(sidereon_iau2006_rotation_cirs_to_itrs_matrix(rot_new, mat) == SIDEREON_STATUS_OK);
    for (size_t i = 0; i < 9; ++i) exact(mat[i], REF_IAU_CIRS_TO_ITRS[i]);
    assert(sidereon_iau2006_rotation_to_itrs(rot_new, vec, out_v) == SIDEREON_STATUS_OK);
    vec3_exact(out_v, REF_IAU_NEW_TO_ITRS);
    assert(sidereon_iau2006_rotation_to_gcrs(rot_new, vec, out_v) == SIDEREON_STATUS_OK);
    vec3_exact(out_v, REF_IAU_NEW_TO_GCRS);

    const SidereonIers2010EopSample before = {
        .mjd_utc = 59024, .xp_arcsec = 0.12, .yp_arcsec = 0.34,
        .ut1_minus_utc_s = -0.21, .lod_s = 0.0005,
    };
    const SidereonIers2010EopSample after = {
        .mjd_utc = 59025, .xp_arcsec = 0.13, .yp_arcsec = 0.35,
        .ut1_minus_utc_s = -0.211, .lod_s = 0.0005,
    };
    const double utc_mid[2] = {2459024.5, 0.5};
    const double utc_upper[2] = {2459025.5, 0.0};
    SidereonIau2006Rotation *rot_utc = NULL, *rot_upper = NULL, *rot_pre72 = NULL;
    assert(sidereon_iau2006_rotation_from_utc(utc_mid, &before, &after, &rot_utc) ==
           SIDEREON_STATUS_OK);
    assert(sidereon_iau2006_rotation_to_itrs(rot_utc, vec, out_v) == SIDEREON_STATUS_OK);
    vec3_exact(out_v, REF_IAU_UTC_TO_ITRS);
    assert(sidereon_iau2006_rotation_from_utc(utc_upper, &before, &after, &rot_upper) ==
           SIDEREON_STATUS_OK);
    assert(sidereon_iau2006_rotation_to_gcrs(rot_upper, vec, out_v) == SIDEREON_STATUS_OK);
    vec3_exact(out_v, REF_IAU_UPPER_TO_GCRS);

    const SidereonIers2010EopSample pre72_lo = {
        .mjd_utc = 38761, .xp_arcsec = 0.05, .yp_arcsec = 0.15, .ut1_minus_utc_s = 0.01,
    };
    const SidereonIers2010EopSample pre72_hi = {
        .mjd_utc = 38762, .xp_arcsec = 0.06, .yp_arcsec = 0.16, .ut1_minus_utc_s = 0.008,
    };
    const double utc_pre72[2] = {2438761.5, 0.25};
    assert(sidereon_iau2006_rotation_from_utc(utc_pre72, &pre72_lo, &pre72_hi, &rot_pre72) ==
           SIDEREON_STATUS_OK);
    assert(sidereon_iau2006_rotation_to_itrs(rot_pre72, vec, out_v) == SIDEREON_STATUS_OK);
    vec3_exact(out_v, REF_IAU_PRE72_TO_ITRS);

    /* EarthOrientation::itrf_to_gcrf_position_m (provider UTC, provider TDB, and matrix). */
    const SidereonIers2010EopSample samples[2] = {before, after};
    SidereonIers2010EarthOrientationProvider *eop = NULL;
    assert(sidereon_iers2010_earth_orientation_provider_new(samples, 2, &eop) == SIDEREON_STATUS_OK);
    const double itrf_m[3] = {4500000.0, 500000.0, 4500000.0};
    assert(sidereon_iers2010_earth_orientation_provider_itrf_to_gcrf_position_m_at_utc_mjd(
               eop, 59024, 43200.0, itrf_m, out_v) == SIDEREON_STATUS_OK);
    vec3_exact(out_v, REF_EO_ITRF_TO_GCRF_UTC);
    double j2000_s = 0.0;
    assert(sidereon_civil_to_j2000_seconds(2020, 6, 24, 12, 0, 0.0, &j2000_s) == SIDEREON_STATUS_OK);
    assert(sidereon_iers2010_earth_orientation_provider_itrf_to_gcrf_position_m_at_tdb_seconds(
               eop, j2000_s + 69.184, itrf_m, out_v) == SIDEREON_STATUS_OK);
    vec3_exact(out_v, REF_EO_ITRF_TO_GCRF_TDB);
    assert(sidereon_earth_orientation_itrf_to_gcrf_position_m(&ts, 0.0, 0.0, itrf_m, out_v) ==
           SIDEREON_STATUS_OK);
    vec3_exact(out_v, REF_EO_MATRIX_ITRF_TO_GCRF);

    /* Refusals: non-finite JD, outside EOP interval, pre-1960 UTC, out-of-coverage provider. */
    const double nan_tt[2] = {NAN, 0.0};
    SidereonIau2006Rotation *bad_rot = NULL;
    assert(sidereon_iau2006_rotation_new(nan_tt, ut1, pm, &bad_rot) ==
           SIDEREON_STATUS_INVALID_ARGUMENT && bad_rot == NULL);
    expect_error(SIDEREON_ENGINE_ERROR_FAMILY_FRAME_TRANSFORM, "frame_transform",
                 "sidereon_iau2006_rotation_new", "invalid_input",
                 "{\"field\":\"earth orientation\",\"reason\":\"non-finite\"}");
    const double out_utc[2] = {2459026.5, 0.0};
    assert(sidereon_iau2006_rotation_from_utc(out_utc, &before, &after, &bad_rot) ==
           SIDEREON_STATUS_INVALID_ARGUMENT && bad_rot == NULL);
    expect_error(SIDEREON_ENGINE_ERROR_FAMILY_FRAME_TRANSFORM, "frame_transform",
                 "sidereon_iau2006_rotation_from_utc", "invalid_input",
                 "{\"field\":\"UTC\",\"reason\":\"outside the Earth orientation interval\"}");
    const SidereonIers2010EopSample pre60_lo = {.mjd_utc = 36500};
    const SidereonIers2010EopSample pre60_hi = {.mjd_utc = 36501};
    const double utc_pre60[2] = {2436500.5, 0.5};
    assert(sidereon_iau2006_rotation_from_utc(utc_pre60, &pre60_lo, &pre60_hi, &bad_rot) ==
           SIDEREON_STATUS_INVALID_ARGUMENT && bad_rot == NULL);
    expect_error(SIDEREON_ENGINE_ERROR_FAMILY_FRAME_TRANSFORM, "frame_transform",
                 "sidereon_iau2006_rotation_from_utc", "invalid_input",
                 "{\"field\":\"UTC\",\"reason\":\"outside the Earth orientation interval\"}");
    assert(sidereon_iers2010_earth_orientation_provider_itrf_to_gcrf_position_m_at_utc_mjd(
               eop, 59999, 0.0, itrf_m, out_v) == SIDEREON_STATUS_UT1_OUTSIDE_COVERAGE);
    expect_error(SIDEREON_ENGINE_ERROR_FAMILY_FRAME_TRANSFORM, "frame_transform",
                 "sidereon_iers2010_earth_orientation_provider_itrf_to_gcrf_position_m_at_utc_mjd", "ut1_outside_coverage",
                 "{\"reason\":\"after_coverage\"}");

    sidereon_iers2010_earth_orientation_provider_free(eop);
    sidereon_iau2006_rotation_free(rot_pre72);
    sidereon_iau2006_rotation_free(rot_upper);
    sidereon_iau2006_rotation_free(rot_utc);
    sidereon_iau2006_rotation_free(rot_new);
}

static void test_analytic_gravity_and_scoring(const char *sp3_path) {
    /* Brouwer-Lyddane with Orekit terms. */
    SidereonZonalHarmonics gravity = sidereon_zonal_harmonics_default();
    SidereonAnalyticKeplerianElements mean_kep = {
        .a_km = 7000.0,
        .e = 0.03,
        .i_rad = 0.7,
        .arg_perigee_rad = 0.2,
        .raan_rad = 0.3,
        .mean_anomaly_rad = 0.4,
    };
    SidereonBrouwerLyddanePropagator *prop_from_mean = NULL;
    assert(sidereon_brouwer_lyddane_propagator_from_mean_elements_with_orekit_terms(
               0.0, mean_kep, gravity, 1e-17, &prop_from_mean) == SIDEREON_STATUS_OK);
    SidereonCartesianState s0, s600;
    assert(sidereon_brouwer_lyddane_propagator_propagate(prop_from_mean, 0.0, &s0) ==
           SIDEREON_STATUS_OK);
    assert(sidereon_brouwer_lyddane_propagator_propagate(prop_from_mean, 600.0, &s600) ==
           SIDEREON_STATUS_OK);
    vec3_exact(s0.position_km, REF_BL_OREKIT_S0);
    vec3_exact(s0.velocity_km_s, REF_BL_OREKIT_S0 + 3);
    vec3_exact(s600.position_km, REF_BL_OREKIT_S600);
    vec3_exact(s600.velocity_km_s, REF_BL_OREKIT_S600 + 3);

    SidereonMeanConversionOptions bl_opts = sidereon_mean_conversion_options_brouwer_lyddane_default();
    SidereonBrouwerLyddanePropagator *prop_from_state = NULL;
    assert(sidereon_brouwer_lyddane_propagator_new_with_orekit_terms(
               s0, gravity, 1e-17, bl_opts, &prop_from_state) == SIDEREON_STATUS_OK);
    SidereonAnalyticKeplerianElements recovered_mean;
    assert(sidereon_brouwer_lyddane_propagator_mean_elements(prop_from_state, &recovered_mean) ==
           SIDEREON_STATUS_OK);
    exact(recovered_mean.a_km, REF_BL_OREKIT_FROM_STATE_MEAN[0]);
    exact(recovered_mean.e, REF_BL_OREKIT_FROM_STATE_MEAN[1]);
    exact(recovered_mean.i_rad, REF_BL_OREKIT_FROM_STATE_MEAN[2]);
    exact(recovered_mean.arg_perigee_rad, REF_BL_OREKIT_FROM_STATE_MEAN[3]);
    exact(recovered_mean.raan_rad, REF_BL_OREKIT_FROM_STATE_MEAN[4]);
    exact(recovered_mean.mean_anomaly_rad, REF_BL_OREKIT_FROM_STATE_MEAN[5]);

    SidereonAnalyticCartesian s0_cart;
    memcpy(s0_cart.position_km, s0.position_km, sizeof(s0.position_km));
    memcpy(s0_cart.velocity_km_s, s0.velocity_km_s, sizeof(s0.velocity_km_s));
    SidereonBrouwerLyddaneMeanElements mean_conv;
    assert(sidereon_brouwer_lyddane_mean_elements_with_orekit_terms(
               s0_cart, gravity, bl_opts, &mean_conv) == SIDEREON_STATUS_OK);
    assert(mean_conv.iterations == REF_BL_OREKIT_MEAN_ITERS);
    exact(mean_conv.elements.a_km, REF_BL_OREKIT_MEAN[0]);
    exact(mean_conv.elements.e, REF_BL_OREKIT_MEAN[1]);
    exact(mean_conv.elements.i_rad, REF_BL_OREKIT_MEAN[2]);
    exact(mean_conv.elements.arg_perigee_rad, REF_BL_OREKIT_MEAN[3]);
    exact(mean_conv.elements.raan_rad, REF_BL_OREKIT_MEAN[4]);
    exact(mean_conv.elements.mean_anomaly_rad, REF_BL_OREKIT_MEAN[5]);

    SidereonAnalyticKeplerianElements osc_conv;
    assert(sidereon_brouwer_lyddane_osculating_elements_with_orekit_terms(
               mean_kep, gravity, &osc_conv) == SIDEREON_STATUS_OK);
    exact(osc_conv.a_km, REF_BL_OREKIT_OSC[0]);
    exact(osc_conv.e, REF_BL_OREKIT_OSC[1]);
    exact(osc_conv.i_rad, REF_BL_OREKIT_OSC[2]);
    exact(osc_conv.arg_perigee_rad, REF_BL_OREKIT_OSC[3]);
    exact(osc_conv.raan_rad, REF_BL_OREKIT_OSC[4]);
    exact(osc_conv.mean_anomaly_rad, REF_BL_OREKIT_OSC[5]);

    /* AnalyticPropagationError refusals on Orekit-terms entry points. */
    SidereonBrouwerLyddanePropagator *bad_bl = NULL;
    assert(sidereon_brouwer_lyddane_propagator_from_mean_elements_with_orekit_terms(
               0.0, mean_kep, gravity, NAN, &bad_bl) == SIDEREON_STATUS_INVALID_ARGUMENT);
    expect_error(SIDEREON_ENGINE_ERROR_FAMILY_ANALYTIC_PROPAGATION, "analytic_propagation",
                 "sidereon_brouwer_lyddane_propagator_from_mean_elements_with_orekit_terms", "non_finite",
                 "{\"field\":\"m2_rad_s2\"}");
    SidereonAnalyticCartesian hyp = {.position_km = {7000.0, 0.0, 0.0}, .velocity_km_s = {0.0, 15.0, 0.0}};
    assert(sidereon_brouwer_lyddane_mean_elements_with_orekit_terms(
               hyp, gravity, bl_opts, &mean_conv) == SIDEREON_STATUS_INVALID_ARGUMENT);
    expect_error(SIDEREON_ENGINE_ERROR_FAMILY_ANALYTIC_PROPAGATION, "analytic_propagation",
                 "sidereon_brouwer_lyddane_mean_elements_with_orekit_terms", "not_elliptic",
                 "{\"field\":\"state\"}");

    sidereon_brouwer_lyddane_propagator_free(prop_from_state);
    sidereon_brouwer_lyddane_propagator_free(prop_from_mean);

    /* SphericalHarmonicGravity SI perturbation. */
    static const char gfc[] =
        "begin_of_head ================================================\n"
        "product_type               gravity_field\n"
        "modelname                  TEST_SI\n"
        "earth_gravity_constant     3.9860044150e+14\n"
        "radius                     6.3781363000e+06\n"
        "max_degree                 2\n"
        "errors                     no\n"
        "norm                       fully_normalized\n"
        "tide_system                tide_free\n"
        "end_of_head ==================================================\n"
        "gfc 0 0 1.0 0.0\n"
        "gfc 1 0 0.0 0.0\n"
        "gfc 1 1 0.0 0.0\n"
        "gfc 2 0 -4.84165371736e-04 0.0\n"
        "gfc 2 1 0.0 0.0\n"
        "gfc 2 2 2.43914352398e-06 -1.40016683654e-06\n";
    SidereonIcgemGravityField *field = NULL;
    assert(sidereon_icgem_gravity_field_parse((const uint8_t *)gfc, strlen(gfc), &field) ==
           SIDEREON_STATUS_OK);
    SidereonSphericalHarmonicGravity *shg = NULL;
    assert(sidereon_icgem_gravity_field_gravity(field, 2, 2, &shg) == SIDEREON_STATUS_OK);
    double pot_si = 0.0;
    SidereonVector3 acc_si;
    SidereonVector3 pos_m = {{6800000.0, 1200000.0, 2100000.0}};
    assert(sidereon_spherical_harmonic_gravity_body_fixed_perturbation_at_si(
               shg, pos_m, 0.0, &pot_si, &acc_si) == SIDEREON_STATUS_OK);
    exact(pot_si, REF_GRAVITY_SI[0]);
    vec3_exact(acc_si.xyz, REF_GRAVITY_SI + 1);
    SidereonVector3 zero_v = {{0.0, 0.0, 0.0}};
    assert(sidereon_spherical_harmonic_gravity_body_fixed_perturbation_at_si(
               shg, zero_v, 0.0, &pot_si, &acc_si) == SIDEREON_STATUS_SOLVE);
    expect_error(SIDEREON_ENGINE_ERROR_FAMILY_PROPAGATION, "propagation",
                 "sidereon_spherical_harmonic_gravity_body_fixed_perturbation_at_si", "numerical_failure",
                 "{\"message\":\"zero position magnitude\",\"reason\":\"zero position magnitude\"}");
    sidereon_spherical_harmonic_gravity_free(shg);
    sidereon_icgem_gravity_field_free(field);

    /* TNW projection and inertial and Earth-fixed orbit scoring. */
    SidereonVector3 tnw;
    assert(sidereon_tnw_components((SidereonVector3){{1.5, -2.25, 0.75}},
                                   (SidereonVector3){{15000000.0, 20000000.0, 5000000.0}},
                                   (SidereonVector3){{-2200.0, 1900.0, 2400.0}}, &tnw) ==
           SIDEREON_STATUS_OK);
    vec3_exact(tnw.xyz, REF_TNW);
    assert(sidereon_tnw_components((SidereonVector3){{1.0, 0.0, 0.0}},
                                   (SidereonVector3){{15000000.0, 0.0, 0.0}}, zero_v, &tnw) ==
           SIDEREON_STATUS_INVALID_ARGUMENT);
    expect_error(SIDEREON_ENGINE_ERROR_FAMILY_ORBIT_SCORE, "orbit_score",
                 "sidereon_tnw_components", "invalid_input",
                 "{\"field\":\"position_m\",\"reason\":\"zero, or parallel to the velocity\"}");

    size_t sp3_len = 0;
    uint8_t *sp3_bytes = read_file_bytes(sp3_path, &sp3_len);
    SidereonSp3 *reference = NULL;
    assert(sidereon_sp3_load(sp3_bytes, sp3_len, &reference) == SIDEREON_STATUS_OK);
    free(sp3_bytes);
    size_t epoch_count = 0;
    assert(sidereon_sp3_epoch_count(reference, &epoch_count) == SIDEREON_STATUS_OK &&
           epoch_count > 0);
    double *sp3_epochs_s = calloc(epoch_count, sizeof(*sp3_epochs_s));
    assert(sp3_epochs_s != NULL);
    size_t ep_written = 0, ep_required = 0;
    assert(sidereon_sp3_epochs_j2000_seconds(reference, sp3_epochs_s, epoch_count, &ep_written,
                                             &ep_required) == SIDEREON_STATUS_OK &&
           ep_written == epoch_count);
    SidereonTrajectorySample *traj_samples = calloc(epoch_count, sizeof(*traj_samples));
    assert(traj_samples != NULL);
    for (size_t idx = 0; idx < epoch_count; ++idx) {
        SidereonSp3State st;
        assert(sidereon_sp3_state(reference, "G01", idx, &st) == SIDEREON_STATUS_OK);
        memset(&traj_samples[idx], 0, sizeof(traj_samples[idx]));
        strcpy(traj_samples[idx].satellite.bytes, "G01");
        traj_samples[idx].epoch = (SidereonClockEpoch){
            .scale = SIDEREON_TIME_SCALE_GPST,
            .representation = SIDEREON_RINEX_CLOCK_INSTANT_REPRESENTATION_NANOS,
            .nanos_low = (uint64_t)(int64_t)llround(sp3_epochs_s[idx]) * UINT64_C(1000000000),
        };
        traj_samples[idx].position_ecef_m[0] = st.position_m[0] + 1.0;
        traj_samples[idx].position_ecef_m[1] = st.position_m[1] - 0.5;
        traj_samples[idx].position_ecef_m[2] = st.position_m[2] + 0.25;
        traj_samples[idx].has_clock_s = st.has_clock_s;
        traj_samples[idx].clock_s = st.clock_s;
    }
    free(sp3_epochs_s);
    double origin_s = 0.0;
    assert(sidereon_civil_to_j2000_seconds(2026, 4, 30, 9, 45, 0.0, &origin_s) == SIDEREON_STATUS_OK);
    SidereonClockEpoch origin = {
        .scale = SIDEREON_TIME_SCALE_GPST,
        .representation = SIDEREON_RINEX_CLOCK_INSTANT_REPRESENTATION_NANOS,
        .nanos_low = (uint64_t)(int64_t)origin_s * UINT64_C(1000000000),
    };
    SidereonOrbitSource *source = NULL;
    assert(sidereon_orbit_trajectory_new((const uint8_t *)"IGc20", 5, origin,
                                         traj_samples, epoch_count, &source) == SIDEREON_STATUS_OK);
    free(traj_samples);

    const SidereonIers2010EopSample eop_rows[2] = {
        {.mjd_utc = 61159, .xp_arcsec = 0.12, .yp_arcsec = 0.24, .ut1_minus_utc_s = 0.05,
         .lod_s = 0.001, .dx_arcsec = 0.0002, .dy_arcsec = -0.0003},
        {.mjd_utc = 61161, .xp_arcsec = 0.14, .yp_arcsec = 0.22, .ut1_minus_utc_s = 0.048,
         .lod_s = 0.0012, .dx_arcsec = 0.0003, .dy_arcsec = -0.0002},
    };
    SidereonIers2010EarthOrientationProvider *eop = NULL;
    assert(sidereon_iers2010_earth_orientation_provider_new(eop_rows, 2, &eop) == SIDEREON_STATUS_OK);
    const double edges[2] = {-1.0, 9000.0};
    const char *sats[1] = {"G01"};
    SidereonOrbitScoreOptions opts_in = sidereon_orbit_score_options_default(edges, 2);
    SidereonOrbitScoreReport *rep_in = NULL;
    assert(sidereon_score_orbit_with_earth_orientation(source, reference, sats, 1, &opts_in, eop,
                                                      &rep_in) == SIDEREON_STATUS_OK);
    SidereonHorizonBinStats bin;
    size_t b_written = 0, b_required = 0;
    assert(sidereon_orbit_score_report_satellite_bins(rep_in, 0, &bin, 1, &b_written,
                                                      &b_required) == SIDEREON_STATUS_OK &&
           b_written == 1);
    assert(bin.radial.present && bin.transverse.present && bin.normal.present && bin.orbit_3d.present);
    exact(bin.radial.rms_m, REF_HERMITE_INERTIAL[0]);
    exact(bin.transverse.rms_m, REF_HERMITE_INERTIAL[1]);
    exact(bin.normal.rms_m, REF_HERMITE_INERTIAL[2]);
    exact(bin.orbit_3d.rms_m, REF_HERMITE_INERTIAL[3]);

    const SidereonIers2010EopSample zero_rows[2] = {{.mjd_utc = 61159}, {.mjd_utc = 61161}};
    SidereonIers2010EarthOrientationProvider *zero_eop = NULL;
    assert(sidereon_iers2010_earth_orientation_provider_new(zero_rows, 2, &zero_eop) ==
           SIDEREON_STATUS_OK);
    SidereonOrbitScoreReport *rep_default = NULL, *rep_zero = NULL;
    assert(sidereon_score_orbit(source, reference, sats, 1, &opts_in, &rep_default) ==
           SIDEREON_STATUS_OK);
    assert(sidereon_score_orbit_with_earth_orientation(source, reference, sats, 1, &opts_in,
                                                       zero_eop, &rep_zero) == SIDEREON_STATUS_OK);
    bool equal = false;
    assert(sidereon_orbit_score_report_equal(rep_default, rep_zero, &equal) == SIDEREON_STATUS_OK &&
           equal);
    assert(sidereon_orbit_score_report_equal(rep_in, rep_zero, &equal) == SIDEREON_STATUS_OK &&
           !equal);
    SidereonHorizonBinStats zero_bin, default_bin;
    assert(sidereon_orbit_score_report_satellite_bins(rep_default, 0, &default_bin, 1, &b_written,
                                                      &b_required) == SIDEREON_STATUS_OK && b_written == 1);
    assert(sidereon_orbit_score_report_satellite_bins(rep_zero, 0, &zero_bin, 1, &b_written,
                                                      &b_required) == SIDEREON_STATUS_OK && b_written == 1);
    score_bin_bits_equal(&default_bin, &zero_bin);
    assert(sidereon_orbit_score_report_system_bins(rep_default, 0, &default_bin, 1, &b_written,
                                                   &b_required) == SIDEREON_STATUS_OK && b_written == 1);
    assert(sidereon_orbit_score_report_system_bins(rep_zero, 0, &zero_bin, 1, &b_written,
                                                   &b_required) == SIDEREON_STATUS_OK && b_written == 1);
    score_bin_bits_equal(&default_bin, &zero_bin);
    sidereon_orbit_score_report_free(rep_zero);
    sidereon_orbit_score_report_free(rep_default);
    sidereon_iers2010_earth_orientation_provider_free(zero_eop);

    SidereonOrbitScoreOptions opts_ef = sidereon_orbit_score_options_default(edges, 2);
    opts_ef.triad = SIDEREON_TRIAD_VELOCITY_EARTH_FIXED;
    SidereonOrbitScoreReport *rep_ef = NULL;
    assert(sidereon_score_orbit_with_hermite_reference(source, reference, sats, 1, &opts_ef,
                                                      &rep_ef) == SIDEREON_STATUS_OK);
    assert(sidereon_orbit_score_report_satellite_bins(rep_ef, 0, &bin, 1, &b_written,
                                                      &b_required) == SIDEREON_STATUS_OK &&
           b_written == 1);
    exact(bin.radial.rms_m, REF_HERMITE_EF[0]);
    exact(bin.transverse.rms_m, REF_HERMITE_EF[1]);
    exact(bin.normal.rms_m, REF_HERMITE_EF[2]);

    SidereonOrbitScoreReport *bad_rep = NULL;
    assert(sidereon_score_orbit_with_earth_orientation(source, reference, sats, 1, &opts_in, NULL,
                                                       &bad_rep) == SIDEREON_STATUS_NULL_POINTER &&
           bad_rep == NULL);
    expect_message("sidereon_score_orbit_with_earth_orientation: null provider");
    assert(sidereon_score_orbit_with_hermite_reference(source, reference, sats, 1, &opts_in,
                                                       &bad_rep) == SIDEREON_STATUS_INVALID_ARGUMENT &&
           bad_rep == NULL);
    expect_error(SIDEREON_ENGINE_ERROR_FAMILY_ORBIT_SCORE, "orbit_score",
                 "sidereon_score_orbit_with_hermite_reference", "invalid_input",
                 "{\"field\":\"orientation_at\",\"reason\":\"required for an inertial frame\"}");

    const SidereonIers2010EopSample stale_eop_rows[2] = {{.mjd_utc = 59000}, {.mjd_utc = 59001}};
    SidereonIers2010EarthOrientationProvider *stale_eop = NULL;
    assert(sidereon_iers2010_earth_orientation_provider_new(stale_eop_rows, 2, &stale_eop) ==
           SIDEREON_STATUS_OK);
    assert(sidereon_score_orbit_with_earth_orientation(
               source, reference, sats, 1, &opts_in, stale_eop,
               (SidereonOrbitScoreReport **)stale_eop) == SIDEREON_STATUS_INVALID_ARGUMENT);
    expect_message("sidereon_score_orbit_with_earth_orientation: out overlaps provider");
    assert(sidereon_score_orbit_with_earth_orientation(source, reference, sats, 1, &opts_in,
                                                      stale_eop, &bad_rep) ==
               SIDEREON_STATUS_UT1_OUTSIDE_COVERAGE &&
           bad_rep == NULL);
    expect_error(SIDEREON_ENGINE_ERROR_FAMILY_ORBIT_SCORE, "orbit_score",
                 "sidereon_score_orbit_with_earth_orientation", "earth_orientation",
                 "{\"cause\":{\"kind\":\"ut1_outside_coverage\",\"fields\":{\"reason\":\"after_coverage\"}}}");

    SidereonOrbitScoreReport *fixed_default = NULL, *fixed_provider = NULL;
    assert(sidereon_score_orbit(source, reference, sats, 1, &opts_ef, &fixed_default) ==
           SIDEREON_STATUS_OK);
    assert(sidereon_score_orbit_with_earth_orientation(source, reference, sats, 1, &opts_ef,
                                                       stale_eop, &fixed_provider) == SIDEREON_STATUS_OK);
    assert(sidereon_orbit_score_report_equal(fixed_default, fixed_provider, &equal) ==
           SIDEREON_STATUS_OK && equal);
    sidereon_orbit_score_report_free(fixed_provider);
    sidereon_orbit_score_report_free(fixed_default);

    sidereon_iers2010_earth_orientation_provider_free(stale_eop);
    sidereon_orbit_score_report_free(rep_ef);
    sidereon_orbit_score_report_free(rep_in);
    sidereon_iers2010_earth_orientation_provider_free(eop);
    sidereon_orbit_source_free(source);
    sidereon_sp3_free(reference);
}

static void check_fit_integrator(const SidereonOrbitParameterFit *fit, const uint64_t expected[7],
                                 size_t iterations) {
    SidereonOrbitParameterFitSummary summary;
    assert(sidereon_orbit_parameter_fit_summary(fit, &summary) == SIDEREON_STATUS_OK);
    vec3_exact(summary.initial_state.position_km, expected);
    vec3_exact(summary.initial_state.velocity_km_s, expected + 3);
    exact(summary.residual_stats.rms_3d_m, expected[6]);
    assert(summary.iterations == iterations);
}

static void test_fits_and_reduced_orbit(const char *sp3_path) {
    /* DP853 state propagation, dense output with method, and variational V2. */
    SidereonStatePropagationConfig cfg;
    assert(sidereon_state_propagation_config_init(&cfg) == SIDEREON_STATUS_OK);
    cfg.epoch_s = 0.0;
    cfg.position_km[0] = 7000.0;
    cfg.position_km[1] = 0.0;
    cfg.position_km[2] = 0.0;
    cfg.velocity_km_s[0] = 0.0;
    cfg.velocity_km_s[1] = 7.5;
    cfg.velocity_km_s[2] = 0.5;
    cfg.force_model = SIDEREON_PROPAGATION_FORCE_MODEL_TWO_BODY;
    cfg.integrator = SIDEREON_PROPAGATION_INTEGRATOR_DP54;

    const double ep300[1] = {300.0};
    SidereonEphemeris *ephem = NULL;
    assert(sidereon_propagate_state_with_method(&cfg, SIDEREON_INTEGRATION_METHOD_DORMAND_PRINCE853,
                                                ep300, 1, NULL, NULL, 0, &ephem) ==
           SIDEREON_STATUS_OK);
    SidereonCartesianState st;
    size_t written = 0, required = 0;
    assert(sidereon_ephemeris_states(ephem, &st, 1, &written, &required) == SIDEREON_STATUS_OK &&
           written == 1);
    vec3_exact(st.position_km, REF_DP853_STATE);
    vec3_exact(st.velocity_km_s, REF_DP853_STATE + 3);
    sidereon_ephemeris_free(ephem);

    SidereonDenseOutput *dense = NULL;
    st.epoch_s = -1.0;
    assert(sidereon_propagate_state_with_dense_output_and_method(
               &cfg, SIDEREON_INTEGRATION_METHOD_DORMAND_PRINCE853, 300.0, NULL, NULL, 0, &st,
               &dense) == SIDEREON_STATUS_OK);
    /* Dormand-Prince 8(5,3) has the final state and no dense handle. */
    assert(dense == NULL && st.epoch_s == 300.0);
    vec3_exact(st.position_km, REF_DP853_STATE);
    vec3_exact(st.velocity_km_s, REF_DP853_STATE + 3);
    assert(sidereon_propagate_state_with_dense_output_and_method(
               &cfg, SIDEREON_INTEGRATION_METHOD_DORMAND_PRINCE54, 300.0, NULL, NULL, 0, &st,
               &dense) == SIDEREON_STATUS_OK);
    assert(dense != NULL);
    SidereonDenseOutputCoverage cov;
    assert(sidereon_dense_output_coverage_tdb_seconds(dense, &cov) == SIDEREON_STATUS_OK);
    assert(cov.has_coverage && cov.start_tdb_seconds == 0.0 && cov.end_tdb_seconds == 300.0);
    SidereonOrbitAttitudeTrajectory *dense_traj = NULL;
    assert(sidereon_orbit_attitude_trajectory_from_dense_output(dense, &dense_traj) ==
           SIDEREON_STATUS_OK);
    SidereonAttitudeSample mid_sample;
    assert(sidereon_orbit_attitude_trajectory_sample(dense_traj, 150.0, &mid_sample) ==
           SIDEREON_STATUS_OK);
    vec3_exact(mid_sample.position_m, REF_DP54_DENSE_MID_SI);
    vec3_exact(mid_sample.velocity_m_s, REF_DP54_DENSE_MID_SI + 3);
    sidereon_orbit_attitude_trajectory_free(dense_traj);
    sidereon_dense_output_free(dense);

    /* Automatic adaptive propagation uses DP853. */
    const SidereonIntegratorOptionsV2 v2_default = sidereon_integrator_options_v2_default();
    SidereonForceModel *tb = NULL;
    assert(sidereon_two_body_gravity_new(398600.4418, &tb) == SIDEREON_STATUS_OK);
    const SidereonVariationalEpoch var_eps[2] = {{0.0, 0.0}, {300.0, 300.0}};
    SidereonVariationalEquations var_eq = {
        .force = tb, .parameters = NULL, .parameter_count = 0,
        .sensitivity_parameters = NULL, .sensitivity_count = 0,
    };
    SidereonCartesianState initial = {.epoch_s = 0.0, .position_km = {7000.0, 0.0, 0.0}, .velocity_km_s = {0.0, 7.5, 0.5}};
    SidereonIntegratorOptionsV2 v2_explicit_dp853 = v2_default;
    v2_explicit_dp853.has_method = true;
    v2_explicit_dp853.method = SIDEREON_INTEGRATION_METHOD_DORMAND_PRINCE853;
    const SidereonIntegratorOptionsV2 adaptive[] = {v2_default, v2_explicit_dp853};
    for (size_t i = 0; i < sizeof adaptive / sizeof adaptive[0]; ++i) {
        SidereonVariationalTrajectory *vtraj = NULL;
        assert(sidereon_propagate_variational_v2(initial, var_eps, 2, var_eq, adaptive[i], NULL, &vtraj) ==
               SIDEREON_STATUS_OK);
        SidereonVariationalState vstate;
        assert(sidereon_variational_trajectory_state(vtraj, 1, &vstate) == SIDEREON_STATUS_OK);
        vec3_exact(vstate.state.position_km, REF_DP853_VAR_STATE);
        vec3_exact(vstate.state.velocity_km_s, REF_DP853_VAR_STATE + 3);
        for (size_t j = 0; j < 36; ++j) exact(vstate.state_transition[j], REF_DP853_VAR_STM[j]);
        sidereon_variational_trajectory_free(vtraj);
    }

    SidereonIntegratorOptionsV2 v2_dp54 = v2_default;
    v2_dp54.integrator = SIDEREON_PROPAGATION_INTEGRATOR_DP54;
    SidereonIntegratorOptionsV2 v2_explicit_dp54 = v2_default;
    v2_explicit_dp54.has_method = true;
    v2_explicit_dp54.method = SIDEREON_INTEGRATION_METHOD_DORMAND_PRINCE54;
    SidereonVariationalTrajectory *legacy_dp54 = NULL, *explicit_dp54 = NULL;
    assert(sidereon_propagate_variational_v2(initial, var_eps, 2, var_eq, v2_dp54, NULL,
                                            &legacy_dp54) == SIDEREON_STATUS_OK);
    assert(sidereon_propagate_variational_v2(initial, var_eps, 2, var_eq, v2_explicit_dp54, NULL,
                                            &explicit_dp54) == SIDEREON_STATUS_OK);
    SidereonVariationalState legacy_state, explicit_state;
    assert(sidereon_variational_trajectory_state(legacy_dp54, 1, &legacy_state) == SIDEREON_STATUS_OK);
    assert(sidereon_variational_trajectory_state(explicit_dp54, 1, &explicit_state) == SIDEREON_STATUS_OK);
    assert(bits_of(legacy_state.state.position_km[0]) != REF_DP853_VAR_STATE[0]);
    for (size_t j = 0; j < 3; ++j) {
        exact(legacy_state.state.position_km[j], bits_of(explicit_state.state.position_km[j]));
        exact(legacy_state.state.velocity_km_s[j], bits_of(explicit_state.state.velocity_km_s[j]));
    }
    for (size_t j = 0; j < 36; ++j) {
        exact(legacy_state.state_transition[j], bits_of(explicit_state.state_transition[j]));
    }
    assert(!v2_default.has_method && v2_default.integrator == SIDEREON_PROPAGATION_INTEGRATOR_AUTOMATIC);
    sidereon_variational_trajectory_free(legacy_dp54);
    sidereon_variational_trajectory_free(explicit_dp54);

    /* Invalid method code refusal. */
    assert(sidereon_propagate_state_with_method(&cfg, 99, ep300, 1, NULL, NULL, 0, &ephem) ==
           SIDEREON_STATUS_INVALID_ARGUMENT);
    sidereon_force_model_free(tb);

    /* NormalizedQrOptions, OrbitParameterEstimator, and FormalOrbitParameterFit. */
    SidereonNormalizedQrOptions qr_a = sidereon_normalized_qr_options_default();
    SidereonNormalizedQrOptions qr_b = sidereon_normalized_qr_options_default();
    bool eq = false;
    assert(sidereon_normalized_qr_options_equal(&qr_a, &qr_b, &eq) == SIDEREON_STATUS_OK && eq);
    qr_b.has_position_tolerance_m = true;
    qr_b.position_tolerance_m = 1.0e-6;
    assert(sidereon_normalized_qr_options_equal(&qr_a, &qr_b, &eq) == SIDEREON_STATUS_OK && !eq);

    SidereonOrbitParameterEstimator est_def = sidereon_orbit_parameter_estimator_default();
    SidereonOrbitParameterEstimator est_col = sidereon_orbit_parameter_estimator_column_scaled();
    SidereonOrbitParameterEstimator est_qr = sidereon_orbit_parameter_estimator_normalized_qr(&qr_b);
    assert(est_def.kind == SIDEREON_ORBIT_PARAMETER_ESTIMATOR_KIND_NORMALIZED_QR);
    assert(est_col.kind == SIDEREON_ORBIT_PARAMETER_ESTIMATOR_KIND_COLUMN_SCALED);
    assert(sidereon_orbit_parameter_estimator_equal(&est_def, &est_col, &eq) == SIDEREON_STATUS_OK &&
           !eq);
    assert(sidereon_orbit_parameter_estimator_equal(&est_qr, &est_qr, &eq) == SIDEREON_STATUS_OK &&
           eq);

    SidereonInertialPositionSample samples[5];
    for (size_t i = 0; i < 5; ++i) {
        samples[i].epoch = tdb_epoch((int64_t)i * 120);
        for (size_t k = 0; k < 3; ++k) {
            samples[i].position_gcrf_m[k] = from_bits(REF_INERTIAL_SAMPLES[3 * i + k]);
        }
    }
    SidereonOrbitParameterFitOptions legacy = sidereon_orbit_parameter_fit_options_default();
    legacy.force_model = SIDEREON_PROPAGATION_FORCE_MODEL_TWO_BODY;
    SidereonOrbitParameterFit *legacy_dp853 = NULL, *legacy_rk4 = NULL;
    assert(legacy.max_iterations == 40 && legacy.integrator_options.integrator ==
           SIDEREON_PROPAGATION_INTEGRATOR_AUTOMATIC);
    assert(sidereon_fit_inertial_orbit_parameters(samples, 5, "G01", NULL, &legacy,
                                                &legacy_dp853) == SIDEREON_STATUS_OK);
    check_fit_integrator(legacy_dp853, REF_FIT_NORMALIZED_QR_STATES,
                         REF_FIT_NORMALIZED_QR_ITERATIONS[0]);
    /* The stated DP54 selector runs DP54, not the estimator default. */
    SidereonOrbitParameterFit *legacy_fit54 = NULL;
    legacy.integrator_options.integrator = SIDEREON_PROPAGATION_INTEGRATOR_DP54;
    assert(sidereon_fit_inertial_orbit_parameters(samples, 5, "G01", NULL, &legacy,
                                                &legacy_fit54) == SIDEREON_STATUS_OK);
    check_fit_integrator(legacy_fit54, REF_FIT_NORMALIZED_QR_STATES + 14,
                         REF_FIT_NORMALIZED_QR_ITERATIONS[2]);
    sidereon_orbit_parameter_fit_free(legacy_fit54);
    legacy.integrator_options.integrator = SIDEREON_PROPAGATION_INTEGRATOR_RK4;
    assert(sidereon_fit_inertial_orbit_parameters(samples, 5, "G01", NULL, &legacy,
                                                &legacy_rk4) == SIDEREON_STATUS_OK);
    check_fit_integrator(legacy_rk4, REF_FIT_NORMALIZED_QR_STATES + 7,
                         REF_FIT_NORMALIZED_QR_ITERATIONS[1]);
    assert(sidereon_orbit_parameter_fit_equal(legacy_rk4, legacy_dp853, &eq) ==
           SIDEREON_STATUS_OK && !eq);
    sidereon_orbit_parameter_fit_free(legacy_rk4);
    sidereon_orbit_parameter_fit_free(legacy_dp853);

    const uint32_t methods[] = {
        SIDEREON_INTEGRATION_METHOD_RUNGE_KUTTA4, SIDEREON_INTEGRATION_METHOD_DORMAND_PRINCE54,
        SIDEREON_INTEGRATION_METHOD_DORMAND_PRINCE853,
    };
    for (size_t estimator = 0; estimator < 2; ++estimator) {
        SidereonOrbitParameterFitOptionsV2 opts = sidereon_orbit_parameter_fit_options_v2_default();
        opts.force_model = SIDEREON_PROPAGATION_FORCE_MODEL_TWO_BODY;
        assert(!opts.integrator_options.has_method && opts.max_iterations == 40);
        const uint64_t *states = REF_FIT_NORMALIZED_QR_STATES;
        const size_t *iterations = REF_FIT_NORMALIZED_QR_ITERATIONS;
        if (estimator == 1) {
            opts.estimator = est_col;
            opts.integrator_options = sidereon_integrator_options_v2_default();
            opts.max_iterations = 25;
            states = REF_FIT_COLUMN_SCALED_STATES;
            iterations = REF_FIT_COLUMN_SCALED_ITERATIONS;
        }
        for (size_t i = 0; i <= sizeof(methods) / sizeof(methods[0]); ++i) {
            if (i > 0) {
                opts.integrator_options.has_method = true;
                opts.integrator_options.integrator = SIDEREON_PROPAGATION_INTEGRATOR_RK4;
                opts.integrator_options.method = methods[i - 1];
            }
            SidereonOrbitParameterFit *fit = NULL;
            assert(sidereon_fit_inertial_orbit_parameters_v2(samples, 5, "G01", NULL, &opts,
                                                           &fit) == SIDEREON_STATUS_OK);
            check_fit_integrator(fit, states + 7 * i, iterations[i]);
            sidereon_orbit_parameter_fit_free(fit);
        }
    }

    SidereonOrbitParameterFitOptionsV2 fit_opts = sidereon_orbit_parameter_fit_options_v2_default();
    fit_opts.force_model = SIDEREON_PROPAGATION_FORCE_MODEL_TWO_BODY;
    fit_opts.estimator = est_qr;

    SidereonFormalOrbitParameterFit *formal = NULL;
    SidereonFormalOrbitParameterFit *formal_v = NULL;
    assert(sidereon_fit_inertial_orbit_parameters_with_formal_covariance(
               samples, 5, "G01", NULL, &fit_opts, &formal) == SIDEREON_STATUS_OK);
    assert(sidereon_fit_inertial_orbit_parameters_with_formal_covariance_and_validity(
               samples, 5, "G01", NULL, &fit_opts, false, &formal_v) == SIDEREON_STATUS_OK);
    assert(sidereon_formal_orbit_parameter_fit_equal(formal, formal_v, &eq) == SIDEREON_STATUS_OK &&
           eq);
    SidereonOptionalOrbitCount evaluations;
    assert(sidereon_formal_orbit_parameter_fit_evaluations(formal, &evaluations) ==
           SIDEREON_STATUS_OK && evaluations.present &&
           evaluations.value == REF_INERTIAL_FORMAL_EVALUATIONS);
    SidereonFormalOrbitParameterCovarianceSummary fcov;
    assert(sidereon_formal_orbit_parameter_fit_covariance(formal, &fcov) == SIDEREON_STATUS_OK);
    assert(fcov.present && fcov.dimension == 6 && fcov.has_variance_factor &&
           fcov.degrees_of_freedom == REF_INERTIAL_FORMAL_DOF);
    exact(fcov.variance_factor, REF_INERTIAL_FORMAL_SCALARS[0]);

    double mat36[36];
    assert(sidereon_formal_orbit_parameter_fit_covariance_matrix(formal, false, NULL, 0, &written,
                                                                 &required) == SIDEREON_STATUS_OK &&
           written == 0 && required == 36);
    assert(sidereon_formal_orbit_parameter_fit_covariance_matrix(formal, false, mat36, 1, &written,
                                                                 &required) ==
           SIDEREON_STATUS_INVALID_ARGUMENT);
    assert(sidereon_formal_orbit_parameter_fit_covariance_matrix(formal, false, mat36, 36, &written,
                                                                 &required) == SIDEREON_STATUS_OK &&
           written == 36);
    for (size_t i = 0; i < 36; ++i) exact(mat36[i], REF_INERTIAL_FORMAL_MAT[i]);
    assert(sidereon_formal_orbit_parameter_fit_covariance_matrix(formal, true, mat36, 36, &written,
                                                                 &required) == SIDEREON_STATUS_OK);
    for (size_t i = 0; i < 36; ++i) exact(mat36[i], REF_INERTIAL_FORMAL_CORR[i]);

    const SidereonOrbitParameterName x_name = {(const uint8_t *)"x_km", 4};
    const SidereonOrbitParameterName vx_name = {(const uint8_t *)"vx_km_s", 7};
    const SidereonOrbitParameterName y_name = {(const uint8_t *)"y_km", 4};
    SidereonOptionalOrbitScalar sc;
    assert(sidereon_formal_orbit_parameter_fit_sigma(formal, x_name, &sc) == SIDEREON_STATUS_OK &&
           sc.present);
    exact(sc.value, REF_INERTIAL_FORMAL_SCALARS[1]);
    assert(sidereon_formal_orbit_parameter_fit_correlation(formal, x_name, vx_name, &sc) ==
           SIDEREON_STATUS_OK && sc.present);
    exact(sc.value, REF_INERTIAL_FORMAL_SCALARS[2]);

    /* Extracted fit matches V2 fit. */
    SidereonOrbitParameterFit *fit_from_formal = NULL;
    SidereonOrbitParameterFit *fit_v2 = NULL;
    SidereonOrbitParameterFit *fit_v2_val = NULL;
    assert(sidereon_formal_orbit_parameter_fit_fit(formal, &fit_from_formal) == SIDEREON_STATUS_OK);
    SidereonOrbitParameterFitSummary formal_summary;
    assert(sidereon_orbit_parameter_fit_summary(fit_from_formal, &formal_summary) ==
           SIDEREON_STATUS_OK && formal_summary.iterations + 1 == evaluations.value);
    assert(sidereon_fit_inertial_orbit_parameters_v2(samples, 5, "G01", NULL, &fit_opts, &fit_v2) ==
           SIDEREON_STATUS_OK);
    assert(sidereon_fit_inertial_orbit_parameters_with_validity_v2(samples, 5, "G01", NULL,
                                                                   &fit_opts, false, &fit_v2_val) ==
           SIDEREON_STATUS_OK);
    assert(sidereon_orbit_parameter_fit_equal(fit_from_formal, fit_v2, &eq) == SIDEREON_STATUS_OK &&
           eq);
    assert(sidereon_orbit_parameter_fit_equal(fit_v2, fit_v2_val, &eq) == SIDEREON_STATUS_OK && eq);
    sidereon_orbit_parameter_fit_free(fit_v2_val);
    sidereon_orbit_parameter_fit_free(fit_v2);
    sidereon_orbit_parameter_fit_free(fit_from_formal);

    SidereonOrbitParameterFitOptionsV2 column_opts = sidereon_orbit_parameter_fit_options_v2_default();
    column_opts.force_model = SIDEREON_PROPAGATION_FORCE_MODEL_TWO_BODY;
    column_opts.estimator = est_col;
    SidereonFormalOrbitParameterFit *column_formal = NULL;
    assert(sidereon_fit_inertial_orbit_parameters_with_formal_covariance(
               samples, 5, "G01", NULL, &column_opts, &column_formal) == SIDEREON_STATUS_OK);
    assert(sidereon_formal_orbit_parameter_fit_evaluations(column_formal, &evaluations) ==
           SIDEREON_STATUS_OK && evaluations.present == (REF_COLUMN_SCALED_HAS_EVALUATIONS != 0) &&
           evaluations.value == 0);
    sidereon_formal_orbit_parameter_fit_free(column_formal);

    /* Zero-DOF formal fit has present formal covariance without variance_factor. */
    SidereonFormalOrbitParameterFit *zero_dof = NULL;
    assert(sidereon_fit_inertial_orbit_parameters_with_formal_covariance(
               samples, 2, "G01", NULL, &fit_opts, &zero_dof) == SIDEREON_STATUS_OK);
    assert(sidereon_formal_orbit_parameter_fit_covariance(zero_dof, &fcov) == SIDEREON_STATUS_OK);
    assert(fcov.present && fcov.dimension == 6 && !fcov.has_variance_factor &&
           fcov.degrees_of_freedom == REF_ZERO_DOF_DOF);
    assert(sidereon_formal_orbit_parameter_fit_sigma(zero_dof, x_name, &sc) == SIDEREON_STATUS_OK &&
           sc.present);
    exact(sc.value, REF_ZERO_DOF_SIGMA_X);
    sidereon_formal_orbit_parameter_fit_free(zero_dof);

    SidereonOrbitParameterFitOptionsV2 bad_fit = fit_opts;
    bad_fit.integrator_options.has_method = true;
    bad_fit.integrator_options.method = 99;
    SidereonFormalOrbitParameterFit *bad_formal = NULL;
    assert(sidereon_fit_inertial_orbit_parameters_with_formal_covariance(
               samples, 5, "G01", NULL, &bad_fit, &bad_formal) == SIDEREON_STATUS_INVALID_ARGUMENT &&
           bad_formal == NULL);
    expect_message("sidereon_fit_inertial_orbit_parameters_with_formal_covariance: "
                   "invalid integration method 99");

    const SidereonOrbitParameterName scale_name = {(const uint8_t *)"Cr", 2};
    const SidereonForceParameterScale duplicate_scales[] = {
        {.name = scale_name, .scale = 0.125}, {.name = scale_name, .scale = 0.25},
    };
    SidereonNormalizedQrOptions duplicate_qr = qr_a;
    duplicate_qr.force_parameter_scales = duplicate_scales;
    duplicate_qr.force_parameter_scale_count = 2;
    bad_fit = fit_opts;
    bad_fit.estimator = sidereon_orbit_parameter_estimator_normalized_qr(&duplicate_qr);
    assert(sidereon_fit_inertial_orbit_parameters_with_formal_covariance(
               samples, 5, "G01", NULL, &bad_fit, &bad_formal) == SIDEREON_STATUS_INVALID_ARGUMENT &&
           bad_formal == NULL);
    expect_message("sidereon_fit_inertial_orbit_parameters_with_formal_covariance: "
                   "duplicate force parameter scale name: \"Cr\"");

    /* SP3 ECEF V2 & formal covariance fits. */
    size_t sp3_len = 0;
    uint8_t *sp3_bytes = read_file_bytes(sp3_path, &sp3_len);
    SidereonSp3 *sp3 = NULL;
    assert(sidereon_sp3_load(sp3_bytes, sp3_len, &sp3) == SIDEREON_STATUS_OK);
    free(sp3_bytes);
    const SidereonIers2010EopSample eop_rows[2] = {{.mjd_utc = 61159}, {.mjd_utc = 61161}};
    SidereonIers2010EarthOrientationProvider *eop = NULL;
    assert(sidereon_iers2010_earth_orientation_provider_new(eop_rows, 2, &eop) == SIDEREON_STATUS_OK);
    SidereonOrbitParameterFitOptionsV2 sp3_opts = sidereon_orbit_parameter_fit_options_v2_default();
    sp3_opts.force_model = SIDEREON_PROPAGATION_FORCE_MODEL_TWO_BODY;
    SidereonFormalOrbitParameterFit *sp3_formal = NULL;
    SidereonFormalOrbitParameterFit *sp3_formal_v = NULL;
    assert(sidereon_fit_sp3_ecef_orbit_parameters_with_formal_covariance(
               sp3, eop, "G01", NULL, &sp3_opts, &sp3_formal) == SIDEREON_STATUS_OK);
    assert(sidereon_fit_sp3_ecef_orbit_parameters_with_formal_covariance_and_validity(
               sp3, eop, "G01", NULL, &sp3_opts, false, &sp3_formal_v) == SIDEREON_STATUS_OK);
    assert(sidereon_formal_orbit_parameter_fit_equal(sp3_formal, sp3_formal_v, &eq) ==
           SIDEREON_STATUS_OK && eq);
    assert(sidereon_formal_orbit_parameter_fit_evaluations(sp3_formal, &evaluations) ==
           SIDEREON_STATUS_OK && evaluations.present &&
           evaluations.value == REF_SP3_FORMAL_EVALUATIONS);
    assert(sidereon_formal_orbit_parameter_fit_covariance(sp3_formal, &fcov) == SIDEREON_STATUS_OK);
    assert(fcov.present && fcov.has_variance_factor &&
           fcov.degrees_of_freedom == REF_SP3_FORMAL_DOF);
    exact(fcov.variance_factor, REF_SP3_FORMAL_SCALARS[0]);
    assert(sidereon_formal_orbit_parameter_fit_sigma(sp3_formal, x_name, &sc) == SIDEREON_STATUS_OK &&
           sc.present);
    exact(sc.value, REF_SP3_FORMAL_SCALARS[1]);
    assert(sidereon_formal_orbit_parameter_fit_correlation(sp3_formal, x_name, y_name, &sc) ==
           SIDEREON_STATUS_OK && sc.present);
    exact(sc.value, REF_SP3_FORMAL_SCALARS[2]);

    SidereonOrbitParameterFit *sp3_v2 = NULL, *sp3_v2_val = NULL;
    assert(sidereon_fit_sp3_ecef_orbit_parameters_v2(sp3, eop, "G01", NULL, &sp3_opts, &sp3_v2) ==
           SIDEREON_STATUS_OK);
    assert(sidereon_fit_sp3_ecef_orbit_parameters_with_validity_v2(sp3, eop, "G01", NULL, &sp3_opts,
                                                                   false, &sp3_v2_val) ==
           SIDEREON_STATUS_OK);
    assert(sidereon_orbit_parameter_fit_equal(sp3_v2, sp3_v2_val, &eq) == SIDEREON_STATUS_OK && eq);
    sidereon_orbit_parameter_fit_free(sp3_v2_val);
    sidereon_orbit_parameter_fit_free(sp3_v2);
    sidereon_formal_orbit_parameter_fit_free(sp3_formal_v);
    sidereon_formal_orbit_parameter_fit_free(sp3_formal);
    sidereon_iers2010_earth_orientation_provider_free(eop);
    sidereon_sp3_free(sp3);
    sidereon_formal_orbit_parameter_fit_free(formal_v);
    sidereon_formal_orbit_parameter_fit_free(formal);

    /* Reduced-orbit fit_gcrs_trust_region + position_velocity_gcrs_at_offset. */
    SidereonReducedOrbitElements truth = {
        .model = SIDEREON_REDUCED_ORBIT_MODEL_ECCENTRIC_SECULAR,
        .epoch = {.year = 2026, .month = 4, .day = 30, .hour = 10, .minute = 0, .second = 0.0},
        .a_m = 26560000.0,
        .e = 0.01,
        .i_rad = 0.96,
        .raan_rad = 1.2,
        .raan_rate_rad_s = -1.4e-8,
        .raan_rate_j2_rad_s = 0.0,
        .arg_lat_rad = 0.4,
        .mean_motion_rad_s = 1.4585e-4,
        .h = 0.006,
        .k = 0.008,
        .arg_perigee_rad = atan2(0.006, 0.008),
    };
    const double offsets[8] = {0.0, 900.0, 1800.0, 2700.0, 3600.0, 4500.0, 5400.0, 6300.0};
    SidereonGcrsOffsetSample gcrs_samples[8];
    for (size_t i = 0; i < 8; ++i) {
        gcrs_samples[i].offset_seconds = offsets[i];
        for (size_t k = 0; k < 3; ++k) {
            gcrs_samples[i].position_gcrs_m[k] = from_bits(REF_REDUCED_GCRS_SAMPLES[3 * i + k]);
        }
    }
    SidereonReducedOrbitElements perturbed = truth;
    perturbed.a_m += 200.0;
    perturbed.i_rad += 1.0e-5;
    perturbed.h += 1.0e-5;
    const double scales[8] = {1.0e5, 1.0e-3, 1.0e-3, 1.0e-9, 1.0e-3, 1.0e-3, 1.0e-3, 1.0e-7};
    const SidereonReducedOrbitTrustRegionOptions trf_opts = {.has_max_nfev = true, .max_nfev = 200};
    SidereonReducedOrbitElements fitted;
    SidereonReducedOrbitFitStats stats;
    assert(sidereon_reduced_orbit_fit_gcrs_trust_region(gcrs_samples, 8, &perturbed,
                                                        SIDEREON_TIME_SCALE_UTC, scales, 8,
                                                        &trf_opts, &fitted, &stats) ==
           SIDEREON_STATUS_OK);
    exact(fitted.a_m, REF_REDUCED_GCRS_FITTED[0]);
    exact(fitted.i_rad, REF_REDUCED_GCRS_FITTED[1]);
    exact(fitted.raan_rad, REF_REDUCED_GCRS_FITTED[2]);
    exact(fitted.raan_rate_rad_s, REF_REDUCED_GCRS_FITTED[3]);
    exact(fitted.h, REF_REDUCED_GCRS_FITTED[4]);
    exact(fitted.k, REF_REDUCED_GCRS_FITTED[5]);
    exact(fitted.arg_lat_rad, REF_REDUCED_GCRS_FITTED[6]);
    exact(fitted.mean_motion_rad_s, REF_REDUCED_GCRS_FITTED[7]);
    exact(stats.rms_m, REF_REDUCED_GCRS_FITTED[8]);
    exact(stats.max_m, REF_REDUCED_GCRS_FITTED[9]);

    double eval_pos[3], eval_vel[3];
    assert(sidereon_reduced_orbit_position_velocity_gcrs_at_offset(
               &fitted, 1234.5, SIDEREON_TIME_SCALE_UTC, eval_pos, eval_vel) == SIDEREON_STATUS_OK);
    vec3_exact(eval_pos, REF_REDUCED_GCRS_POS);
    vec3_exact(eval_vel, REF_REDUCED_GCRS_VEL);

    assert(sidereon_reduced_orbit_fit_gcrs_trust_region(gcrs_samples, 3, &perturbed,
               SIDEREON_TIME_SCALE_UTC, scales, 8, &trf_opts, &fitted, &stats) == SIDEREON_STATUS_SOLVE);
    expect_error(SIDEREON_ENGINE_ERROR_FAMILY_REDUCED_ORBIT, "reduced_orbit",
                 "sidereon_reduced_orbit_fit_gcrs_trust_region", "too_few_samples",
                 "{\"got\":3,\"required\":4}");

    const SidereonGcrsOffsetSample same_epoch[4] = {
        gcrs_samples[0], gcrs_samples[0], gcrs_samples[0], gcrs_samples[0],
    };
    assert(sidereon_reduced_orbit_fit_gcrs_trust_region(same_epoch, 4, &perturbed,
               SIDEREON_TIME_SCALE_UTC, scales, 8, &trf_opts, &fitted, &stats) == SIDEREON_STATUS_SOLVE);
    expect_error(SIDEREON_ENGINE_ERROR_FAMILY_REDUCED_ORBIT, "reduced_orbit",
                 "sidereon_reduced_orbit_fit_gcrs_trust_region", "invalid_window",
                 "{}");

    SidereonReducedOrbitTrustRegionOptions limited = trf_opts;
    limited.max_nfev = 0;
    assert(sidereon_reduced_orbit_fit_gcrs_trust_region(gcrs_samples, 8, &perturbed,
               SIDEREON_TIME_SCALE_UTC, scales, 8, &limited, &fitted, &stats) == SIDEREON_STATUS_SOLVE);
    expect_error(SIDEREON_ENGINE_ERROR_FAMILY_REDUCED_ORBIT, "reduced_orbit",
                 "sidereon_reduced_orbit_fit_gcrs_trust_region", "singular",
                 "{\"cause\":{\"kind\":\"invalid_input\",\"fields\":"
                 "{\"field\":\"max_nfev\",\"reason\":\"not positive\"}}}");

    limited.max_nfev = 1;
    assert(sidereon_reduced_orbit_fit_gcrs_trust_region(gcrs_samples, 8, &perturbed,
               SIDEREON_TIME_SCALE_UTC, scales, 8, &limited, &fitted, &stats) == SIDEREON_STATUS_SOLVE);
    expect_error(SIDEREON_ENGINE_ERROR_FAMILY_REDUCED_ORBIT, "reduced_orbit",
                 "sidereon_reduced_orbit_fit_gcrs_trust_region", "fit_did_not_converge",
                 "{}");

    assert(sidereon_reduced_orbit_fit_gcrs_trust_region(gcrs_samples, 8, &perturbed,
                                                        SIDEREON_TIME_SCALE_UTC, scales, 3,
                                                        &trf_opts, &fitted, &stats) ==
           SIDEREON_STATUS_INVALID_ARGUMENT);
    expect_error(SIDEREON_ENGINE_ERROR_FAMILY_REDUCED_ORBIT, "reduced_orbit",
                 "sidereon_reduced_orbit_fit_gcrs_trust_region", "invalid_input",
                 "{\"field\":\"parameter scales\",\"reason\":\"length mismatch\"}");
    double bad_scales[8] = {0.0, 1e-3, 1e-3, 1e-9, 1e-3, 1e-3, 1e-3, 1e-7};
    assert(sidereon_reduced_orbit_fit_gcrs_trust_region(gcrs_samples, 8, &perturbed,
                                                        SIDEREON_TIME_SCALE_UTC, bad_scales, 8,
                                                        &trf_opts, &fitted, &stats) ==
           SIDEREON_STATUS_INVALID_ARGUMENT);
    expect_error(SIDEREON_ENGINE_ERROR_FAMILY_REDUCED_ORBIT, "reduced_orbit",
                 "sidereon_reduced_orbit_fit_gcrs_trust_region", "invalid_input",
                 "{\"field\":\"parameter scale\",\"reason\":\"must be positive\"}");

    assert(sidereon_reduced_orbit_position_velocity_gcrs_at_offset(
               &truth, NAN, SIDEREON_TIME_SCALE_UTC, eval_pos, eval_vel) ==
           SIDEREON_STATUS_INVALID_ARGUMENT);
    expect_error(SIDEREON_ENGINE_ERROR_FAMILY_REDUCED_ORBIT, "reduced_orbit",
                 "sidereon_reduced_orbit_position_velocity_gcrs_at_offset", "invalid_input",
                 "{\"field\":\"elapsed seconds\",\"reason\":\"must be finite\"}");
    SidereonReducedOrbitElements invalid = truth;
    invalid.a_m = 0.0;
    assert(sidereon_reduced_orbit_position_velocity_gcrs_at_offset(
               &invalid, 0.0, SIDEREON_TIME_SCALE_UTC, eval_pos, eval_vel) ==
           SIDEREON_STATUS_INVALID_ARGUMENT);
    expect_error(SIDEREON_ENGINE_ERROR_FAMILY_REDUCED_ORBIT, "reduced_orbit",
                 "sidereon_reduced_orbit_position_velocity_gcrs_at_offset", "invalid_input",
                 "{\"field\":\"elements.a_m\",\"reason\":\"must be positive\"}");
    assert(sidereon_reduced_orbit_position_velocity_gcrs_at_offset(
               &truth, 0.0, 99, eval_pos, eval_vel) == SIDEREON_STATUS_INVALID_ARGUMENT);
    expect_message("sidereon_reduced_orbit_position_velocity_gcrs_at_offset: invalid scale time scale 99");
    assert(sidereon_reduced_orbit_position_velocity_gcrs_at_offset(
               NULL, 0.0, SIDEREON_TIME_SCALE_UTC, eval_pos, eval_vel) == SIDEREON_STATUS_NULL_POINTER);
    expect_message("sidereon_reduced_orbit_position_velocity_gcrs_at_offset: null elements");
    invalid = truth;
    invalid.model = 99;
    assert(sidereon_reduced_orbit_position_velocity_gcrs_at_offset(
               &invalid, 0.0, SIDEREON_TIME_SCALE_UTC, eval_pos, eval_vel) ==
           SIDEREON_STATUS_INVALID_ARGUMENT);
    expect_message("sidereon_reduced_orbit_position_velocity_gcrs_at_offset: "
                   "invalid elements.model reduced-orbit model");
    assert(sidereon_reduced_orbit_position_velocity_gcrs_at_offset(
               &truth, 0.0, SIDEREON_TIME_SCALE_UTC, NULL, eval_vel) == SIDEREON_STATUS_NULL_POINTER);
    expect_message("sidereon_reduced_orbit_position_velocity_gcrs_at_offset: null out_position_m");
    assert(sidereon_reduced_orbit_position_velocity_gcrs_at_offset(
               &truth, 0.0, SIDEREON_TIME_SCALE_UTC, eval_pos, NULL) == SIDEREON_STATUS_NULL_POINTER);
    expect_message("sidereon_reduced_orbit_position_velocity_gcrs_at_offset: null out_velocity_m_s");
    assert(sidereon_reduced_orbit_position_velocity_gcrs_at_offset(
               &truth, 0.0, SIDEREON_TIME_SCALE_UTC, eval_pos, eval_pos) ==
           SIDEREON_STATUS_INVALID_ARGUMENT);
    expect_message("sidereon_reduced_orbit_position_velocity_gcrs_at_offset: "
                   "out_position_m overlaps out_velocity_m_s");
}

static void test_epoch_updates(void) {
    SidereonRelposOptions opts = sidereon_relpos_options_default();
    SidereonRtklibRelpos *filter = NULL;
    /* The default options make a filter. */
    assert(!opts.dynamics);
    assert(opts.glonass_ambiguity_mode == SIDEREON_RELPOS_GLONASS_AMBIGUITY_MODE_OFF);
    assert(sidereon_rtklib_relpos_new(&opts, &filter) == SIDEREON_STATUS_OK);
    sidereon_rtklib_relpos_free(filter);
    filter = NULL;
    opts.base_ecef_m[0] = 6378137.0;
    assert(sidereon_rtklib_relpos_new(&opts, &filter) == SIDEREON_STATUS_OK);
    SidereonRelposEpoch epoch = {0};
    bool solved = true;
    assert(sidereon_rtklib_relpos_update(filter, &epoch, &solved) == SIDEREON_STATUS_OK);
    assert(!solved);
    SidereonRelposSolution solution;
    assert(sidereon_rtklib_relpos_solution(filter, &solution) == SIDEREON_STATUS_OK);
    assert(solution.status == SIDEREON_RELPOS_STATUS_NONE);
    size_t written, required;
    assert(sidereon_rtklib_relpos_state(filter, NULL, 0, &written, &required) == SIDEREON_STATUS_OK);
    assert(written == 0 && required == 3 + opts.frequencies * SIDEREON_RTKLIB_MAXSAT);
    sidereon_rtklib_relpos_free(filter);

    double state = 1.0, covariance = 2.0;
    const double zero = 0.0;
    assert(sidereon_ppp_filter_update(&state, 1, &covariance, 1, &zero, 1, &zero, 1, &zero, 1) ==
           SIDEREON_STATUS_SOLVE);
    assert(state == 1.0 && covariance == 2.0);
    expect_error(SIDEREON_ENGINE_ERROR_FAMILY_PPP_FILTER, "ppp_filter",
                 "sidereon_ppp_filter_update", "singular_innovation", "{}");
    assert(sidereon_ppp_filter_update(NULL, 0, NULL, 0, NULL, 0, NULL, 0, NULL, 0) ==
           SIDEREON_STATUS_OK);

    SidereonRinexSppOptionsV2 spp = sidereon_rinex_spp_options_v2_default();
    assert(spp.galileo_ionosphere == SIDEREON_GALILEO_IONOSPHERE_MODEL_BROADCAST);
    double tai[2], utc[2], offset;
    assert(sidereon_try_find_leap_seconds(2457754.5, &offset) == SIDEREON_STATUS_OK);
    assert(sidereon_utc_to_tai_jd(2457754.5, 0.0, tai) == SIDEREON_STATUS_OK);
    assert(sidereon_tai_to_utc_jd(tai[0], tai[1], utc) == SIDEREON_STATUS_OK);
    assert(utc[0] == 2457754.5 && utc[1] == 0.0);

    SidereonGeodesicInverseDetailedResult inverse;
    SidereonGeodesicDirectDetailedResult direct;
    assert(sidereon_geodesic_inverse_detailed(30, 10, -30, -170, &inverse) == SIDEREON_STATUS_OK);
    assert(sidereon_geodesic_direct_detailed(30, 10, inverse.azi1_deg, inverse.s12_m, &direct) ==
           SIDEREON_STATUS_OK);
    exact(direct.s12_m, bits_of(inverse.s12_m));
}

int main(int argc, char **argv) {
    assert(argc == 3);
    test_epoch_updates();
    test_rtklib(argv[1], argv[2]);
    test_araim();
    test_chi2();
    test_gnss_attitude();
    test_eclipse_and_srp();
    test_frames_and_orientation();
    test_analytic_gravity_and_scoring(argv[1]);
    test_fits_and_reduced_orbit(argv[1]);
    printf("reference_models_smoke: OK\n");
    return 0;
}
