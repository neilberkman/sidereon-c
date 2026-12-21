#include "sidereon.h"

#include <math.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static void die(const char *msg) {
    char err[512];
    err[0] = '\0';
    sidereon_last_error_message(err, sizeof(err));
    fprintf(stderr, "request_options_smoke failed: %s (last_error=%s)\n", msg, err);
    exit(1);
}

#define CHECK(cond, msg) \
    do {                 \
        if (!(cond)) {   \
            die(msg);    \
        }                \
    } while (0)

static char *read_file_all(const char *path, size_t *out_len) {
    FILE *f = fopen(path, "rb");
    if (!f) {
        die("fopen fixture");
    }
    if (fseek(f, 0, SEEK_END) != 0) {
        die("fseek end");
    }
    long sz = ftell(f);
    if (sz < 0) {
        die("ftell");
    }
    if (fseek(f, 0, SEEK_SET) != 0) {
        die("fseek set");
    }
    char *buf = (char *)malloc((size_t)sz + 1);
    if (!buf) {
        die("malloc");
    }
    if (sz > 0 && fread(buf, 1, (size_t)sz, f) != (size_t)sz) {
        die("fread");
    }
    buf[sz] = '\0';
    fclose(f);
    *out_len = (size_t)sz;
    return buf;
}

static void test_modern_rinex_nav_nonpositive_sqrt_a(const char *beidou_path) {
    size_t len = 0;
    char *data = read_file_all(beidou_path, &len);
    SidereonRinexNavModernRecords *recs = NULL;
    CHECK(sidereon_parse_rinex_nav_modern_records((const uint8_t *)data, len, &recs) ==
              SIDEREON_STATUS_OK,
          "parse modern nav records");
    SidereonModernBroadcastRecord rec;
    CHECK(sidereon_rinex_nav_modern_records_item(recs, 0, &rec) == SIDEREON_STATUS_OK,
          "get first modern record");
    rec.elements.sqrt_a = 0.0;

    bool usable = true;
    CHECK(sidereon_modern_broadcast_record_is_usable(&rec, &usable) == SIDEREON_STATUS_OK &&
              !usable,
          "sqrt_a=0 is_usable returns false without error");

    bool has_da = true;
    double da = 1.0;
    CHECK(sidereon_modern_broadcast_record_delta_a_m(&rec, &has_da, &da) == SIDEREON_STATUS_OK &&
              !has_da,
          "sqrt_a=0 delta_a_m returns absent");

    size_t written = 0, required = 0;
    CHECK(sidereon_modern_broadcast_record_to_rinex(&rec, NULL, 0, &written, &required) ==
              SIDEREON_STATUS_OK &&
              required > 0,
          "sqrt_a=0 to_rinex size query");
    uint8_t *frame = (uint8_t *)malloc(required);
    CHECK(frame != NULL, "malloc frame");
    CHECK(sidereon_modern_broadcast_record_to_rinex(&rec, frame, required, &written, &required) ==
              SIDEREON_STATUS_OK,
          "sqrt_a=0 to_rinex");
    SidereonModernBroadcastRecord reparsed;
    CHECK(sidereon_modern_broadcast_record_from_rinex(frame, written, &reparsed) ==
              SIDEREON_STATUS_OK &&
              reparsed.elements.sqrt_a == 0.0,
          "sqrt_a=0 from_rinex");
    CHECK(sidereon_modern_broadcast_record_validate(&reparsed) == SIDEREON_STATUS_INVALID_ARGUMENT,
          "sqrt_a=0 validate still rejects");

    bool has_issue = false;
    uint8_t issue = 0;
    CHECK(sidereon_modern_broadcast_record_issue(&reparsed, &has_issue, &issue) ==
              SIDEREON_STATUS_OK,
          "sqrt_a=0 issue");
    bool has_limit = false;
    double limit_s = 0.0;
    CHECK(sidereon_modern_broadcast_record_validity_limit_s(&reparsed, &has_limit, &limit_s) ==
              SIDEREON_STATUS_OK &&
              has_limit,
          "sqrt_a=0 validity_limit_s");
    double b3i_delay = 1.0;
    CHECK(sidereon_modern_broadcast_record_beidou_code_delay_s(
              &reparsed, SIDEREON_BEIDOU_SPP_SIGNAL_B3I, &b3i_delay) == SIDEREON_STATUS_OK &&
              b3i_delay == 0.0,
          "sqrt_a=0 beidou_code_delay_s");

    free(frame);
    sidereon_rinex_nav_modern_records_free(recs);
    free(data);
}

static void test_ionex_single_query_v2(const char *ionex_path) {
    size_t len = 0;
    char *data = read_file_all(ionex_path, &len);
    SidereonIonex *ionex = NULL;
    CHECK(sidereon_ionex_parse((const uint8_t *)data, len, &ionex) == SIDEREON_STATUS_OK,
          "parse ionex");
    int64_t epochs[4] = {0};
    size_t written = 0, required = 0;
    CHECK(sidereon_ionex_map_epochs_j2000_s(ionex, epochs, 4, &written, &required) ==
              SIDEREON_STATUS_OK &&
              written > 0,
          "ionex map epochs");

    double d0 = 0.0, d3k = 0.0;
    CHECK(sidereon_ionex_slant_delay_v2(ionex, 0.0, 0.0, 0.0, 0.0, 10.0, epochs[0], 1575.42e6,
                                        &d0) == SIDEREON_STATUS_OK,
          "ionex v2 h=0");
    CHECK(sidereon_ionex_slant_delay_v2(ionex, 0.0, 0.0, 3000.0, 0.0, 10.0, epochs[0], 1575.42e6,
                                        &d3k) == SIDEREON_STATUS_OK,
          "ionex v2 h=3km");
    CHECK(d3k > d0, "ionex v2 h=3km increases slant delay");

    SidereonIonexSlantDelayEvaluation eval;
    SidereonIonexSlantError serr;
    CHECK(sidereon_ionex_slant_delay_with_policy_v2(
              ionex, 0.0, 0.0, 3000.0, 0.0, 10.0, epochs[0], 1575.42e6,
              sidereon_ionex_slant_policy_default(), &eval, &serr) == SIDEREON_STATUS_OK &&
              eval.delay_m == d3k,
          "ionex with_policy_v2");
    CHECK(sidereon_ionex_slant_delay_with_coverage_policy_v2(
              ionex, 0.0, 0.0, 3000.0, 0.0, 10.0, epochs[0], 1575.42e6,
              SIDEREON_IONEX_COVERAGE_POLICY_STRICT, &eval, &serr) == SIDEREON_STATUS_OK &&
              eval.delay_m == d3k,
          "ionex with_coverage_policy_v2");

    SidereonIonexEpochError eerr;
    CHECK(sidereon_ionex_slant_delay_v2(ionex, 0.0, 0.0, NAN, 0.0, 10.0, epochs[0], 1575.42e6,
                                        &d0) == SIDEREON_STATUS_INVALID_ARGUMENT,
          "ionex v2 rejects NaN height");

    const char *iso_epoch = "2020-06-24T00:00:00Z";
    SidereonClockEpoch instant = {0};
    CHECK(sidereon_instant_parse_iso8601((const uint8_t *)iso_epoch, strlen(iso_epoch),
                                         SIDEREON_TIME_SCALE_UTC, NULL,
                                         &instant) == SIDEREON_STATUS_OK,
          "parse ionex map epoch instant");
    double d_inst = 0.0;
    CHECK(sidereon_ionex_slant_delay_at_instant_v2(ionex, 0.0, 0.0, 3000.0, 0.0, 10.0, &instant,
                                                   1575.42e6, &d_inst,
                                                   &eerr) == SIDEREON_STATUS_OK &&
              d_inst == d3k,
          "ionex at_instant_v2");
    CHECK(sidereon_ionex_slant_delay_at_instant_with_policy_v2(
              ionex, 0.0, 0.0, 3000.0, 0.0, 10.0, &instant, 1575.42e6,
              sidereon_ionex_slant_policy_default(), &eval, &serr, &eerr) == SIDEREON_STATUS_OK &&
              eval.delay_m == d3k,
          "ionex at_instant_with_policy_v2");

    sidereon_ionex_free(ionex);
    free(data);
}

static void test_tropo_zwd_and_vmf1(void) {
    SidereonGeodetic rx = {47.0 * 3.14159265358979323846 / 180.0,
                           11.0 * 3.14159265358979323846 / 180.0, 1250.0};
    SidereonMet met = {875.0, 280.0, 0.65};
    SidereonTropoZenithOptionsV1 zopts;
    CHECK(sidereon_tropo_zenith_options_v1_init(&zopts) == SIDEREON_STATUS_OK,
          "tropo zenith options init");
    zopts.model = SIDEREON_TROPO_ZENITH_MODEL_ZWD_ALTITUDE_SCALED;
    zopts.zwd_profile.sea_level_zenith_wet_delay_m = 0.30;
    SidereonZenithDelay zdelay;
    CHECK(sidereon_tropo_zenith_delay_with_options(rx, &met, &zopts, &zdelay) ==
              SIDEREON_STATUS_OK &&
              zdelay.dry_m > 0.0 && zdelay.wet_m > 0.0,
          "tropo zenith delay with ZWD options");

    SidereonZwdProfile prof;
    CHECK(sidereon_zwd_profile_init(&prof) == SIDEREON_STATUS_OK, "zwd profile init");
    double zwd = 0.0;
    CHECK(sidereon_tropo_zwd_zenith_wet_delay(&prof, 1250.0, &zwd) == SIDEREON_STATUS_OK &&
              zwd > 0.0,
          "zwd zenith wet delay");

    SidereonZwdSlantOptionsV1 sopts;
    CHECK(sidereon_zwd_slant_options_v1_init(&sopts) == SIDEREON_STATUS_OK,
          "zwd slant options init");
    sopts.epoch.day_of_year = 185;
    double sat_xyz[3] = {15000000.0, 11000000.0, 18000000.0};
    double rx_xyz[3] = {4280000.0, 830000.0, 4640000.0};
    double slant_m = 0.0;
    CHECK(sidereon_tropo_zwd_delay_xyz(&sopts, sat_xyz, rx_xyz, NULL, &slant_m) ==
              SIDEREON_STATUS_OK &&
              slant_m > 0.0,
          "zwd slant delay xyz");

    SidereonTropoMappingOptionsV1 mopts;
    CHECK(sidereon_tropo_mapping_options_v1_init(&mopts) == SIDEREON_STATUS_OK,
          "tropo mapping options init");
    mopts.model = SIDEREON_TROPO_MAPPING_MODEL_VMF1;
    mopts.vmf1_ah = 0.00123203;
    mopts.vmf1_aw = 0.0005565;
    SidereonMappingFactors mf;
    SidereonTropoMappingError merr;
    double el = 10.0 * 3.14159265358979323846 / 180.0;
    CHECK(sidereon_tropo_mapping_factors_with_options(el, rx, SIDEREON_TIME_SCALE_GPST, 2459025.5,
                                                      0.25, &mopts, &mf) == SIDEREON_STATUS_OK &&
              mf.dry > 5.0 && mf.wet > 5.0,
          "split-JD VMF1 mapping factors");
    CHECK(sidereon_tropo_mapping_factors_checked_with_options(
              el, rx, SIDEREON_TIME_SCALE_GPST, 2459025.5, 0.25, &mopts, &mf, &merr) ==
              SIDEREON_STATUS_OK &&
              merr.kind == SIDEREON_TROPO_MAPPING_ERROR_KIND_NONE,
          "split-JD VMF1 checked mapping factors");
}

static void test_emission_media_and_positioning_v3(const char *sp3_path, const char *nav_path,
                                                   const char *obs_path) {
    size_t sp3_len = 0;
    char *sp3_data = read_file_all(sp3_path, &sp3_len);
    SidereonSp3 *sp3 = NULL;
    CHECK(sidereon_sp3_load((const uint8_t *)sp3_data, sp3_len, &sp3) == SIDEREON_STATUS_OK,
          "load sp3");
    SidereonBroadcastEphemeris *nav = NULL;
    CHECK(sidereon_broadcast_ephemeris_load_nav(nav_path, &nav) == SIDEREON_STATUS_OK, "load nav");
    size_t obs_len = 0;
    char *obs_data = read_file_all(obs_path, &obs_len);
    SidereonRinexObs *obs = NULL;
    CHECK(sidereon_rinex_obs_parse((const uint8_t *)obs_data, obs_len, &obs) == SIDEREON_STATUS_OK,
          "parse obs");

    /* Emission media V2 with VMF1 + Klobuchar. */
    SidereonEmissionMediaOptionsV2 em_opts;
    CHECK(sidereon_emission_media_options_v2_init(&em_opts) == SIDEREON_STATUS_OK,
          "emission media options v2 init");
    em_opts.troposphere_enabled = true;
    em_opts.tropo_mapping_model = SIDEREON_TROPO_MAPPING_MODEL_VMF1;
    em_opts.tropo_vmf1_ah = 0.00123;
    em_opts.tropo_vmf1_aw = 0.00055;
    em_opts.ionosphere_kind = SIDEREON_OBSERVABLE_IONOSPHERE_KIND_BROADCAST_KLOBUCHAR;
    const char *sats[1] = {"G01"};
    double epochs[1] = {646275600.0};
    double rx[3] = {3582105.0, 532590.0, 5232754.0};
    double pos[3] = {0};
    bool has_pos[1] = {false};
    double clk[1] = {0};
    bool has_clk[1] = {false};
    double iono[1] = {0};
    bool has_iono[1] = {false};
    double tropo[1] = {0};
    bool has_tropo[1] = {false};
    SidereonEmissionMediaStatus statuses[1] = {SIDEREON_EMISSION_MEDIA_STATUS_ERROR};
    SidereonStatus rstatuses[1] = {SIDEREON_STATUS_PANIC};
    CHECK(sidereon_sp3_emission_media_batch_at_j2000_s_v2(
              sp3, sats, epochs, 1, rx, &em_opts, pos, has_pos, clk, has_clk, iono, has_iono,
              tropo, has_tropo, statuses, rstatuses) == SIDEREON_STATUS_OK,
          "sp3 emission media batch v2");
    double bc_epochs[1] = {646358400.0};
    CHECK(sidereon_broadcast_emission_media_batch_at_j2000_s_v2(
              nav, sats, bc_epochs, 1, rx, &em_opts, pos, has_pos, clk, has_clk, iono, has_iono,
              tropo, has_tropo, statuses, rstatuses) == SIDEREON_STATUS_OK,
          "broadcast emission media batch v2");

    /* SPP defaults (day_of_year == 1.0, standard SurfaceMet). */
    SidereonSppInputsV3 v3;
    CHECK(sidereon_spp_inputs_v3_init(&v3) == SIDEREON_STATUS_OK, "spp inputs v3 init");
    CHECK(v3.base.base.day_of_year == 1.0 && v3.base.base.pressure_hpa == 1013.25 &&
              v3.base.base.temperature_k == 288.15 && v3.base.base.relative_humidity == 0.5,
          "spp inputs v3 engine defaults");

    /* RINEX SPP V3 with signal_policy override + satellites allow-list. */
    SidereonRinexSppOptionsV3 ropts;
    CHECK(sidereon_rinex_spp_options_v3_init(&ropts) == SIDEREON_STATUS_OK,
          "rinex spp options v3 init");
    const char *gps_codes[2] = {"C1W", "C1C"};
    SidereonSignalPolicyEntry entry = {SIDEREON_GNSS_SYSTEM_GPS, gps_codes, 2};
    ropts.signal_policy_entries = &entry;
    ropts.signal_policy_entry_count = 1;
    SidereonRinexSppSolutions *rsols = NULL;
    CHECK(sidereon_solve_spp_from_rinex_obs_v3(nav, obs, &ropts, false, NULL, &rsols) ==
              SIDEREON_STATUS_OK &&
              rsols != NULL,
          "solve spp from rinex obs v3");
    sidereon_rinex_spp_solutions_free(rsols);

    SidereonEphemerisSourceRef src_ref;
    CHECK(sidereon_ephemeris_source_ref_broadcast(nav, &src_ref) == SIDEREON_STATUS_OK,
          "source ref broadcast");
    SidereonRinexSppInputs *rinputs = NULL;
    CHECK(sidereon_spp_inputs_from_rinex_obs_with_source_v3(obs, &src_ref, &ropts, &rinputs) ==
              SIDEREON_STATUS_OK &&
              rinputs != NULL,
          "spp inputs from rinex obs with source v3");
    sidereon_rinex_spp_inputs_free(rinputs);

    /* Duplicate placement satellite rejected. */
    SidereonSppPlacementPseudorange dup_rows[2] = {{"G01", 22000000.0}, {"G01", 22000100.0}};
    SidereonSppPlacementOptionsV1 placement = {dup_rows, 2, 0};
    SidereonSppSolution *psol = NULL;
    CHECK(sidereon_solve_spp_with_placement_pseudoranges(&src_ref, &v3, &placement, &psol) ==
              SIDEREON_STATUS_INVALID_ARGUMENT &&
              psol == NULL,
          "placement pseudoranges refuses duplicate satellite");

    /* Static position epoch V3 init + empty-epoch validation. */
    SidereonStaticPositionEpochV3 sep;
    CHECK(sidereon_static_position_epoch_v3_init(&sep) == SIDEREON_STATUS_OK,
          "static epoch v3 init");
    SidereonStaticPositionErrorKind serr = SIDEREON_STATIC_POSITION_ERROR_KIND_NONE;
    SidereonStaticPositionSolution *ssol = NULL;
    CHECK(sidereon_solve_static_position_sp3_v3(sp3, NULL, 0, NULL, &serr, &ssol) ==
              SIDEREON_STATUS_INVALID_ARGUMENT &&
              serr == SIDEREON_STATIC_POSITION_ERROR_KIND_EMPTY_EPOCHS,
          "static position sp3 v3 empty epochs");
    CHECK(sidereon_solve_static_position_broadcast_v3(nav, NULL, 0, NULL, &serr, &ssol) ==
              SIDEREON_STATUS_INVALID_ARGUMENT &&
              serr == SIDEREON_STATIC_POSITION_ERROR_KIND_EMPTY_EPOCHS,
          "static position broadcast v3 empty epochs");

    /* Batch SPP V3 (0 epochs) succeeds cleanly. */
    SidereonSppBatch *batch = NULL;
    CHECK(sidereon_solve_spp_batch_serial_v3(sp3, NULL, 0, false, &v3.base.policy, &batch) ==
              SIDEREON_STATUS_OK,
          "batch serial v3");
    sidereon_spp_batch_free(batch);
    CHECK(sidereon_solve_spp_batch_parallel_v3(sp3, NULL, 0, false, &v3.base.policy, &batch) ==
              SIDEREON_STATUS_OK,
          "batch parallel v3");
    sidereon_spp_batch_free(batch);

    sidereon_rinex_obs_free(obs);
    free(obs_data);
    sidereon_broadcast_ephemeris_free(nav);
    sidereon_sp3_free(sp3);
    free(sp3_data);
}

static void test_tca_v2(void) {
    SidereonTcaPcOptionsV2 pc_v2;
    CHECK(sidereon_tca_pc_options_v2_init(&pc_v2) == SIDEREON_STATUS_OK, "tca pc options v2 init");
    pc_v2.hard_body_radius_km = 0.010;
    pc_v2.method = SIDEREON_PC_METHOD_FOSTER_EQUAL_AREA;
    pc_v2.use_default_primary_covariance = false;
    memset(pc_v2.primary_covariance_km2, 0, sizeof(pc_v2.primary_covariance_km2));
    pc_v2.primary_covariance_km2[0][0] = 0.01;
    pc_v2.primary_covariance_km2[1][1] = 0.01;
    pc_v2.primary_covariance_km2[2][2] = 0.01;
    pc_v2.use_default_secondary_covariance = true;

    SidereonTcaCandidate cand = {2458303.0, 0.30969102, 0.0, 0.050, {0.050, 0.0, 0.0},
                                 {0.0, 7.5, 0.0}};
    SidereonTcaConjunction conj;
    CHECK(sidereon_tca_collision_probability_v2(&cand, &pc_v2, &conj) == SIDEREON_STATUS_OK &&
              conj.collision_probability.pc > 0.0,
          "tca collision probability v2 single-side default");

    SidereonTcaPropagatedCovariancePcOptionsV2 prop_v2;
    CHECK(sidereon_tca_propagated_covariance_pc_options_v2_init(&prop_v2) == SIDEREON_STATUS_OK,
          "tca prop cov pc options v2 init");
    prop_v2.base.hard_body_radius_km = 0.02;
    prop_v2.base.primary_covariance0[0][0] = 0.01;
    prop_v2.base.primary_covariance0[1][1] = 0.01;
    prop_v2.base.primary_covariance0[2][2] = 0.01;
    prop_v2.base.primary_covariance0[3][3] = 1e-7;
    prop_v2.base.primary_covariance0[4][4] = 1e-7;
    prop_v2.base.primary_covariance0[5][5] = 1e-7;
    memcpy(prop_v2.base.secondary_covariance0, prop_v2.base.primary_covariance0,
           sizeof(prop_v2.base.primary_covariance0));
    prop_v2.process_noise.kind = SIDEREON_PROCESS_NOISE_KIND_RTN_ACCELERATION_PSD;
    prop_v2.process_noise.q_radial_km2_s3 = 1e-10;
    prop_v2.process_noise.q_transverse_km2_s3 = 1e-9;
    prop_v2.process_noise.q_normal_km2_s3 = 1e-10;

    const char *l1 = "1 25544U 98067A   18184.80969102  .00001614  00000-0  31745-4 0  9993";
    const char *l2 = "2 25544  51.6414 295.8524 0003435 262.6267 204.2868 15.54005638121106";
    const char *ch = "2 25544  51.6414 295.8524 0003435 262.6267 202.7868 15.64005638121100";
    SidereonTcaFinderOptions fopts;
    CHECK(sidereon_tca_finder_options_init(&fopts) == SIDEREON_STATUS_OK, "tca finder init");
    size_t written = 0, required = 0;
    CHECK(sidereon_find_tca_conjunctions_with_propagated_covariance_from_tles_v2(
              l1, l2, l1, ch, 2458303.0, 0.30969102, 2458303.0, 0.30969102 + 12000.0 / 86400.0,
              &fopts, &prop_v2, NULL, NULL, 0, &written, &required) == SIDEREON_STATUS_OK &&
              required > 0,
          "tca propagated covariance v2 with process noise");
}

int main(int argc, char **argv) {
    CHECK(argc == 6, "expected 5 fixture paths");
    test_modern_rinex_nav_nonpositive_sqrt_a(argv[1]);
    test_ionex_single_query_v2(argv[2]);
    test_tropo_zwd_and_vmf1();
    test_emission_media_and_positioning_v3(argv[3], argv[4], argv[5]);
    test_tca_v2();
    printf("request_options_smoke: ok\n");
    return 0;
}
