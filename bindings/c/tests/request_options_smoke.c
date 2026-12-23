#include "sidereon.h"

#include <math.h>
#include <stdbool.h>
#include <stddef.h>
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

    /* Verify with_coverage_policy_v2 records its own exact operation name on both
       Atmosphere engine errors and pre-engine refusals. */
    CHECK(sidereon_ionex_slant_delay_with_coverage_policy_v2(
              ionex, 0.0, 0.0, 3000.0, 0.0, 10.0, epochs[0] + 864000, 1575.42e6,
              SIDEREON_IONEX_COVERAGE_POLICY_STRICT, &eval, &serr) == SIDEREON_STATUS_SOLVE,
          "ionex with_coverage_policy_v2 out of coverage");
    SidereonEngineErrorInfo einfo;
    CHECK(sidereon_last_engine_error_info(&einfo) == SIDEREON_STATUS_OK &&
              einfo.family == SIDEREON_ENGINE_ERROR_FAMILY_ATMOSPHERE && einfo.payload_len > 0,
          "ionex with_coverage_policy_v2 engine error family");
    char *payload = (char *)malloc(einfo.payload_len + 1);
    CHECK(payload != NULL, "malloc payload");
    size_t p_written = 0, p_required = 0;
    CHECK(sidereon_last_engine_error_payload((uint8_t *)payload, einfo.payload_len, &p_written,
                                             &p_required) == SIDEREON_STATUS_OK,
          "ionex with_coverage_policy_v2 payload");
    payload[p_written] = '\0';
    CHECK(strstr(payload, "\"operation\":\"sidereon_ionex_slant_delay_with_coverage_policy_v2\"") !=
              NULL,
          "ionex with_coverage_policy_v2 envelope operation name");
    free(payload);

    CHECK(sidereon_ionex_slant_delay_with_coverage_policy_v2(
              ionex, 0.0, 0.0, 3000.0, 0.0, 10.0, epochs[0], 1575.42e6, 99, &eval, &serr) ==
              SIDEREON_STATUS_INVALID_ARGUMENT,
          "ionex with_coverage_policy_v2 rejects invalid policy");
    char err_msg[256] = {0};
    sidereon_last_error_message(err_msg, sizeof(err_msg));
    CHECK(strncmp(err_msg, "sidereon_ionex_slant_delay_with_coverage_policy_v2:",
                  strlen("sidereon_ionex_slant_delay_with_coverage_policy_v2:")) == 0,
          "ionex with_coverage_policy_v2 pre-engine error prefix");
    CHECK(sidereon_last_engine_error_info(&einfo) == SIDEREON_STATUS_OK &&
              einfo.family == SIDEREON_ENGINE_ERROR_FAMILY_NONE,
          "ionex with_coverage_policy_v2 clears engine error on pre-engine refusal");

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
    SidereonSppInputsV3 extracted_v3;
    CHECK(sidereon_rinex_spp_inputs_epoch_inputs_v3(rinputs, 0, &extracted_v3) ==
              SIDEREON_STATUS_OK &&
              extracted_v3.abi_version == SIDEREON_SPP_INPUTS_V3_ABI_VERSION &&
              extracted_v3.models.qzss_clock == ropts.base.models.qzss_clock &&
              extracted_v3.models.troposphere_model == ropts.base.models.troposphere_model,
          "rinex spp inputs epoch inputs v3 preserves models and abi");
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

    /* Per-epoch SidereonSppBatchInputV3 ABI layout, init, empty batch, and wrong-size guard. */
    CHECK(offsetof(SidereonSppBatchInputV3, struct_size) == 0 &&
              offsetof(SidereonSppBatchInputV3, abi_version) == 4 &&
              sizeof(SidereonSppBatchInputV3) > sizeof(SidereonSppBatchInputV2),
          "SidereonSppBatchInputV3 C ABI layout");
    SidereonSppBatchInputV3 b3_row;
    CHECK(sidereon_spp_batch_input_v3_init(&b3_row) == SIDEREON_STATUS_OK &&
              b3_row.struct_size == (uint32_t)sizeof(SidereonSppBatchInputV3) &&
              b3_row.abi_version == SIDEREON_SPP_BATCH_INPUT_V3_ABI_VERSION,
          "spp batch input v3 init");
    CHECK(sidereon_solve_spp_batch_v3_serial(sp3, NULL, 0, &batch) == SIDEREON_STATUS_OK,
          "batch v3 serial empty");
    sidereon_spp_batch_free(batch);
    b3_row.struct_size = 0;
    batch = NULL;
    CHECK(sidereon_solve_spp_batch_v3_serial(sp3, &b3_row, 1, &batch) ==
              SIDEREON_STATUS_INVALID_ARGUMENT &&
              batch == NULL,
          "batch v3 serial rejects wrong struct_size");

    /* A policy stated in a row applies to the row. Two that differ are refused,
     * and so is any stated policy where the solve has none. */
    SidereonSppInputsV3 bad_policy_v3 = v3;
    bad_policy_v3.base.policy.coarse_search_enabled = true;
    SidereonSppSolvePolicy other_policy = v3.base.policy;
    other_policy.use_validation_options = true;
    other_policy.validation.max_pdop_enabled = true;
    other_policy.validation.max_pdop = 6.0;
    batch = NULL;
    CHECK(sidereon_solve_spp_batch_serial_v3(sp3, &bad_policy_v3, 1, false, &v3.base.policy,
                                             &batch) == SIDEREON_STATUS_OK &&
              batch != NULL,
          "batch serial v3 takes a per-epoch policy");
    sidereon_spp_batch_free(batch);
    batch = NULL;
    CHECK(sidereon_solve_spp_batch_parallel_v3(sp3, &bad_policy_v3, 1, false, &v3.base.policy,
                                               &batch) == SIDEREON_STATUS_OK &&
              batch != NULL,
          "batch parallel v3 takes a per-epoch policy");
    sidereon_spp_batch_free(batch);
    batch = NULL;
    CHECK(sidereon_solve_spp_batch_serial_v3(sp3, &bad_policy_v3, 1, false, &other_policy,
                                             &batch) == SIDEREON_STATUS_INVALID_ARGUMENT &&
              batch == NULL,
          "batch serial v3 refuses two policies that differ");
    CHECK(sidereon_solve_spp_batch_parallel_v3(sp3, &bad_policy_v3, 1, false, &other_policy,
                                               &batch) == SIDEREON_STATUS_INVALID_ARGUMENT &&
              batch == NULL,
          "batch parallel v3 refuses two policies that differ");
    SidereonDgnssSolution *dsol = NULL;
    CHECK(sidereon_dgnss_position_solve_v3(sp3, rx, NULL, 0, NULL, 0, &bad_policy_v3, &dsol) ==
              SIDEREON_STATUS_INVALID_ARGUMENT &&
              dsol == NULL,
          "dgnss v3 refuses non-default inputs policy");
    SidereonStaticPositionEpochV3 bad_sep = sep;
    bad_sep.inputs.base.policy.use_validation_options = true;
    bad_sep.inputs.base.policy.validation.max_pdop_enabled = true;
    bad_sep.inputs.base.policy.validation.max_pdop = 6.0;
    CHECK(sidereon_solve_static_position_sp3_v3(sp3, &bad_sep, 1, NULL, &serr, &ssol) ==
              SIDEREON_STATUS_INVALID_ARGUMENT &&
              ssol == NULL,
          "static sp3 v3 refuses non-default per-epoch policy");
    CHECK(sidereon_solve_static_position_broadcast_v3(nav, &bad_sep, 1, NULL, &serr, &ssol) ==
              SIDEREON_STATUS_INVALID_ARGUMENT &&
              ssol == NULL,
          "static broadcast v3 refuses non-default per-epoch policy");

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

static void test_orbit_fit_v3_and_space_weather_policy(const char *sp3_path) {
    size_t sp3_len = 0;
    char *sp3_data = read_file_all(sp3_path, &sp3_len);
    SidereonSp3 *sp3 = NULL;
    CHECK(sidereon_sp3_load((const uint8_t *)sp3_data, sp3_len, &sp3) == SIDEREON_STATUS_OK,
          "load sp3 for orbit fit v3");

    SidereonOrbitFitOptionsV3 v3;
    CHECK(sidereon_orbit_fit_options_v3_init(&v3) == SIDEREON_STATUS_OK &&
              v3.abi_version == SIDEREON_ORBIT_FIT_OPTIONS_V3_ABI,
          "orbit fit options v3 init");
    SidereonOrbitFitOptionsV3 v3_tr;
    CHECK(sidereon_orbit_fit_options_v3_trust_region(
              SIDEREON_TRUST_REGION_SOLVE_OWNED_GAUSSIAN_FIRST_TIE, &v3_tr) == SIDEREON_STATUS_OK,
          "orbit fit options v3 trust region");

    v3.base.base.force_model = SIDEREON_PROPAGATION_FORCE_MODEL_TWO_BODY;
    SidereonOrbitFitReport *report = NULL;
    CHECK(sidereon_fit_sp3_precise_orbit_v3(sp3, "G01", &v3, NULL, &report) == SIDEREON_STATUS_OK &&
              report != NULL,
          "orbit fit sp3 v3 baseline");
    SidereonOrbitFitSolution sol;
    size_t written = 0, required = 0;
    CHECK(sidereon_orbit_fit_report_fits(report, &sol, 1, &written, &required) ==
              SIDEREON_STATUS_OK &&
              written == 1,
          "orbit fit v3 read baseline solution");
    sidereon_orbit_fit_report_free(report);

    /* Loose thresholds classify Nominal; tight cond_cutoff flips to Weak. */
    v3.geometry_thresholds.cond_cutoff = sol.geometry_quality.condition_number * 10.0 + 1.0;
    v3.geometry_thresholds.gdop_cutoff = sol.geometry_quality.gdop * 10.0 + 1.0;
    report = NULL;
    CHECK(sidereon_fit_sp3_precise_orbit_v3(sp3, "G01", &v3, NULL, &report) == SIDEREON_STATUS_OK,
          "orbit fit v3 loose");
    SidereonOrbitFitSolution sol_loose;
    CHECK(sidereon_orbit_fit_report_fits(report, &sol_loose, 1, &written, &required) ==
              SIDEREON_STATUS_OK &&
              sol_loose.geometry_quality.tier == SIDEREON_OBSERVABILITY_TIER_NOMINAL,
          "orbit fit v3 loose tier Nominal");
    sidereon_orbit_fit_report_free(report);

    v3.geometry_thresholds.cond_cutoff = sol.geometry_quality.condition_number * 0.5;
    report = NULL;
    CHECK(sidereon_fit_sp3_precise_orbit_v3(sp3, "G01", &v3, NULL, &report) == SIDEREON_STATUS_OK,
          "orbit fit v3 tight");
    SidereonOrbitFitSolution sol_tight;
    CHECK(sidereon_orbit_fit_report_fits(report, &sol_tight, 1, &written, &required) ==
              SIDEREON_STATUS_OK &&
              sol_tight.geometry_quality.tier == SIDEREON_OBSERVABILITY_TIER_WEAK,
          "orbit fit v3 tight tier Weak");
    sidereon_orbit_fit_report_free(report);

    /* Invalid threshold cutoff refused cleanly. */
    v3.geometry_thresholds.cond_cutoff = 0.0;
    report = NULL;
    CHECK(sidereon_fit_sp3_precise_orbit_v3(sp3, "G01", &v3, NULL, &report) ==
              SIDEREON_STATUS_INVALID_ARGUMENT &&
              report == NULL,
          "orbit fit v3 rejects non-positive cond_cutoff");

    /* Satellite events V2 (SidereonGapFitOptionsV2 with SidereonOrbitFitOptionsV3). */
    CHECK(offsetof(SidereonGapFitOptionsV2, struct_size) == 0 &&
              offsetof(SidereonGapFitOptionsV2, abi_version) == 4 &&
              sizeof(SidereonGapFitOptionsV2) > sizeof(SidereonGapFitOptions) &&
              offsetof(SidereonSp3OrbitEventOptionsV2, struct_size) == 0 &&
              offsetof(SidereonSp3OrbitEventOptionsV2, abi_version) == 4 &&
              sizeof(SidereonSp3OrbitEventOptionsV2) > sizeof(SidereonSp3OrbitEventOptions),
          "SidereonSp3OrbitEventOptionsV2 C ABI layout");
    SidereonSp3OrbitEventOptionsV2 ev_v2 = sidereon_sp3_orbit_event_options_v2_default();
    CHECK(ev_v2.struct_size == (uint32_t)sizeof(SidereonSp3OrbitEventOptionsV2) &&
              ev_v2.abi_version == SIDEREON_SP3_ORBIT_EVENT_OPTIONS_V2_ABI_VERSION &&
              ev_v2.gap_fit.struct_size == (uint32_t)sizeof(SidereonGapFitOptionsV2) &&
              ev_v2.gap_fit.abi_version == SIDEREON_GAP_FIT_OPTIONS_V2_ABI_VERSION &&
              ev_v2.gap_fit.fit.abi_version == SIDEREON_ORBIT_FIT_OPTIONS_V3_ABI,
          "sp3 orbit event options v2 default");
    const SidereonSp3 *sp3_arr[1] = {sp3};
    SidereonSatelliteEventReport *ev_rep = NULL;
    CHECK(sidereon_sp3_orbit_events_v2(sp3_arr, 1, &ev_v2, &ev_rep) == SIDEREON_STATUS_OK &&
              ev_rep != NULL,
          "sp3 orbit events v2 default");
    sidereon_satellite_event_report_free(ev_rep);

    ev_v2.gap_fit.use_custom_fit = true;
    ev_v2.gap_fit.fit.geometry_thresholds.cond_cutoff = 0.0;
    ev_rep = NULL;
    CHECK(sidereon_sp3_orbit_events_v2(sp3_arr, 1, &ev_v2, &ev_rep) ==
              SIDEREON_STATUS_INVALID_ARGUMENT &&
              ev_rep == NULL,
          "sp3 orbit events v2 rejects non-positive cond_cutoff");
    /* Fit options no samples can be fitted with end the call, gap or not. */
    ev_v2 = sidereon_sp3_orbit_event_options_v2_default();
    ev_v2.gap_fit.use_custom_fit = true;
    ev_v2.gap_fit.fit.base.base.max_steps = 0;
    SidereonEngineErrorInfo ev_error;
    CHECK(sidereon_sp3_orbit_events_v2(sp3_arr, 1, &ev_v2, &ev_rep) ==
              SIDEREON_STATUS_INVALID_ARGUMENT &&
              ev_rep == NULL &&
              sidereon_last_engine_error_info(&ev_error) == SIDEREON_STATUS_OK &&
              ev_error.family == SIDEREON_ENGINE_ERROR_FAMILY_SATELLITE_EVENTS,
          "sp3 orbit events v2 returns refused gap-fit options");
    ev_v2 = sidereon_sp3_orbit_event_options_v2_default();
    ev_v2.struct_size = 0;
    CHECK(sidereon_sp3_orbit_events_v2(sp3_arr, 1, &ev_v2, &ev_rep) ==
              SIDEREON_STATUS_INVALID_ARGUMENT &&
              ev_rep == NULL,
          "sp3 orbit events v2 rejects wrong struct_size");

    sidereon_sp3_free(sp3);
    free(sp3_data);

    /* SpaceWeatherSource::TableWithPolicy on monthly-predicted rows (blank AP_AVG). */
    const char *monthly_csv =
        "DATE,BSRN,ND,KP1,KP2,KP3,KP4,KP5,KP6,KP7,KP8,KP_SUM,AP1,AP2,AP3,AP4,AP5,AP6,AP7,AP8,"
        "AP_AVG,CP,C9,ISN,F10.7_OBS,F10.7_ADJ,F10.7_DATA_TYPE,F10.7_OBS_CENTER81,"
        "F10.7_OBS_LAST81,F10.7_ADJ_CENTER81,F10.7_ADJ_LAST81\n"
        "2024-05-09,2556,1,23,27,30,33,40,50,47,37,287,9,12,15,18,27,48,39,22,24,1.2,5,120,165.1,"
        "162.0,OBS,150.1,149.8,147.0,146.6\n"
        "2024-05-10,2556,2,40,50,60,70,67,57,47,37,428,27,48,80,132,111,67,39,22,66,1.8,7,121,"
        "190.2,187.1,OBS,151.2,150.9,148.0,147.6\n"
        "2024-05-11,2556,3,33,30,27,23,20,17,13,10,173,18,15,12,9,7,6,5,4,10,0.8,3,119,176.3,"
        "173.0,OBS,152.3,151.1,149.0,148.2\n"
        "2024-06-01,2557,24,,,,,,,,,,,,,,,,,,,,,118,171.0,168.0,PRM,153.0,152.0,150.0,149.0\n";
    SidereonSpaceWeatherTable *strict_table = NULL;
    CHECK(sidereon_space_weather_table_parse_csv((const uint8_t *)monthly_csv, strlen(monthly_csv),
                                                 &strict_table) == SIDEREON_STATUS_OK,
          "parse monthly space weather csv");
    SidereonSpaceWeatherPolicy lenient_policy;
    CHECK(sidereon_space_weather_policy_lenient(&lenient_policy) == SIDEREON_STATUS_OK,
          "lenient space weather policy");
    SidereonSpaceWeatherTable *lenient_table = NULL;
    CHECK(sidereon_space_weather_table_with_policy(strict_table, &lenient_policy, &lenient_table) ==
              SIDEREON_STATUS_OK,
          "space weather table with policy");
    SidereonSpaceWeatherPolicy queried_policy;
    CHECK(sidereon_space_weather_table_policy(lenient_table, &queried_policy) ==
              SIDEREON_STATUS_OK &&
              !queried_policy.require_geomagnetic && queried_policy.allow_not_observed,
          "space weather table policy query");

    double monthly_epoch = 0.0;
    CHECK(sidereon_civil_to_j2000_seconds(2024, 6, 15, 12, 0, 0.0, &monthly_epoch) ==
              SIDEREON_STATUS_OK,
          "civil to j2000 seconds");
    SidereonSpaceWeatherSample sw_sample;
    CHECK(sidereon_space_weather_table_sample_at(strict_table, monthly_epoch, &sw_sample) ==
              SIDEREON_STATUS_INVALID_ARGUMENT,
          "strict table refuses monthly predicted epoch");
    CHECK(sidereon_space_weather_table_sample_at(lenient_table, monthly_epoch, &sw_sample) ==
              SIDEREON_STATUS_OK &&
              sw_sample.ap_defaulted,
          "lenient table accepts monthly predicted epoch");

    SidereonForceModel *drag_force = NULL;
    CHECK(sidereon_sourced_drag_force_new_with_policy(0.02, 100.0, strict_table, &lenient_policy,
                                                      &drag_force) == SIDEREON_STATUS_OK,
          "sourced drag force new with policy");
    SidereonCartesianState leo = {monthly_epoch, {6778.137, 0.0, 0.0}, {0.0, 7.6686, 0.0}};
    SidereonVector3 accel = {{0.0, 0.0, 0.0}};
    CHECK(sidereon_force_model_acceleration(drag_force, leo, NULL, &accel) == SIDEREON_STATUS_OK &&
              accel.xyz[1] < 0.0,
          "sourced drag force with policy acceleration");
    sidereon_force_model_free(drag_force);

    SidereonDecayConfig dcfg;
    CHECK(sidereon_decay_config_init(&dcfg) == SIDEREON_STATUS_OK, "decay config init");
    SidereonSpaceWeather quiet_sw;
    CHECK(sidereon_space_weather_default(&quiet_sw) == SIDEREON_STATUS_OK, "default space weather");
    CHECK(sidereon_drag_parameters_from_bc_factor(0.5, quiet_sw, 100.0, &dcfg.drag) ==
              SIDEREON_STATUS_OK,
          "decay drag parameters");
    dcfg.scan_step_s = 30.0;
    dcfg.max_duration_s = 86400.0;
    SidereonCartesianState decay_state = {monthly_epoch, {6500.0, 0.0, 0.0}, {0.0, 7.6, 0.0}};
    SidereonDecayEstimate dest;
    CHECK(sidereon_estimate_decay_with_space_weather_table(&decay_state, &dcfg, strict_table,
                                                           &dest) == SIDEREON_STATUS_SOLVE,
          "strict decay refuses monthly predicted epoch");
    CHECK(sidereon_estimate_decay_with_space_weather_table_and_policy(
              &decay_state, &dcfg, strict_table, &lenient_policy, &dest) == SIDEREON_STATUS_OK &&
              dest.time_to_decay_s > 0.0,
          "lenient decay succeeds on monthly predicted epoch");
    SidereonDecayEstimate dest2;
    CHECK(sidereon_estimate_decay_with_source_policy_and_context(
              &decay_state, &dcfg, strict_table, &lenient_policy, NULL, &dest2) ==
              SIDEREON_STATUS_OK &&
              dest2.time_to_decay_s == dest.time_to_decay_s,
          "lenient decay with source policy and context matches");

    sidereon_space_weather_table_free(lenient_table);
    sidereon_space_weather_table_free(strict_table);
}

int main(int argc, char **argv) {
    CHECK(argc == 6, "expected 5 fixture paths");
    test_modern_rinex_nav_nonpositive_sqrt_a(argv[1]);
    test_ionex_single_query_v2(argv[2]);
    test_tropo_zwd_and_vmf1();
    test_emission_media_and_positioning_v3(argv[3], argv[4], argv[5]);
    test_tca_v2();
    test_orbit_fit_v3_and_space_weather_policy(argv[3]);
    printf("request_options_smoke: ok\n");
    return 0;
}
