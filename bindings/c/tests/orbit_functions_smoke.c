/*
 * Satellites from own elements: passes, closest approaches, and the steps of an orbit;
 * and a message made from own values.
 */
#include <math.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "sidereon.h"

#define MAX_ROWS 64
#define LINE1 "1 25544U 98067A   18184.80969102  .00001614  00000-0  31745-4 0  9993"
#define LINE2 "2 25544  51.6414 295.8524 0003435 262.6267 204.2868 15.54005638121106"
#define CHASER "2 25544  51.6414 295.8524 0003435 262.6267 202.7868 15.64005638121100"
#define START_US INT64_C(1530662400000000) /* 2018-07-04 */
#define DAY_US INT64_C(86400000000)

static int failures = 0;

static void check(bool ok, const char *what) {
    if (!ok) {
        char message[512] = {0};
        sidereon_last_error_message(message, sizeof(message));
        fprintf(stderr, "FAIL: %s (last error: %s)\n", what, message);
        failures++;
    }
}

static void ok(SidereonStatus status, const char *what) {
    check(status == SIDEREON_STATUS_OK, what);
}

static SidereonTle *load(const char *line2) {
    SidereonTle *tle = NULL;
    ok(sidereon_tle_load(LINE1, line2, sidereon_tle_ops_mode_default(), &tle), "TLE");
    return tle;
}

static void passes_of_elements(void) {
    const SidereonGroundStation station = {
        .latitude_deg = 51.5074, .longitude_deg = -0.1278, .altitude_m = 11.0};
    SidereonTle *with_lines = load(LINE2);
    SidereonSgp4Satellite *read = NULL;
    SidereonSgp4Satellite *made = NULL;
    SidereonTle *without_lines = NULL;
    SidereonOmmElementSet elements;
    ok(sidereon_sgp4_satellite_from_tle(with_lines, &read), "satellite of a TLE");
    ok(sidereon_sgp4_satellite_element_set(read, &elements), "its elements");
    ok(sidereon_sgp4_satellite_from_elements(&elements, sidereon_tle_ops_mode_default(), &made),
       "satellite of elements");
    ok(sidereon_tle_from_sgp4_satellite(made, NULL, &without_lines), "handle for the passes");

    const SidereonTle *const both[] = {with_lines, without_lines};
    SidereonSatellitePass rows[2][MAX_ROWS];
    size_t counts[2] = {0};
    size_t required = 0;
    for (int i = 0; i < 2; i++) {
        SidereonPassList *passes = NULL;
        SidereonExactPassOptionsV1 options;
        uint32_t degraded = 9;
        ok(sidereon_exact_pass_options_v1_init(&options), "options");
        options.elevation_mask_deg = 10.0;
        ok(sidereon_tle_find_passes_with_validity(both[i], &station, START_US, START_US + DAY_US,
                                                  &options, &degraded, &passes),
           "passes");
        ok(sidereon_pass_list_values(passes, rows[i], MAX_ROWS, &counts[i], &required), "values");
        check(degraded == SIDEREON_UT1_DEGRADATION_NONE, "inside the UT1 table");
        sidereon_pass_list_free(passes);
    }
    check(counts[0] == 4 && counts[1] == 4, "four passes");
    for (size_t i = 0; i < counts[1]; i++) {
        check(rows[0][i].aos_unix_us == rows[1][i].aos_unix_us &&
                  rows[0][i].max_elevation_deg == rows[1][i].max_elevation_deg,
              "the same pass");
    }

    SidereonTleLines lines;
    check(sidereon_tle_to_lines(without_lines, &lines) == SIDEREON_STATUS_INVALID_ARGUMENT,
          "no lines to give");
    char number[6];
    ok(sidereon_tle_encode_catalog_number(100000, number), "catalog number");
    check(strcmp(number, "A0000") == 0, "A0000");
    sidereon_tle_free(without_lines);
    sidereon_sgp4_satellite_free(made);
    sidereon_sgp4_satellite_free(read);
    sidereon_tle_free(with_lines);
}

static void closest_approaches(void) {
    const char *const second_lines[] = {LINE2, CHASER};
    SidereonSgp4Satellite *satellites[2] = {NULL, NULL};
    for (int i = 0; i < 2; i++) {
        SidereonTle *tle = load(second_lines[i]);
        ok(sidereon_sgp4_satellite_from_tle(tle, &satellites[i]), "satellite");
        sidereon_tle_free(tle);
    }
    double whole = 0.0;
    double fraction = 0.0;
    ok(sidereon_sgp4_satellite_epoch_jd(satellites[0], &whole, &fraction), "epoch");
    const double end = fraction + 12000.0 / 86400.0;
    SidereonTcaFinderOptions options;
    SidereonTcaCandidate found[MAX_ROWS];
    SidereonTcaCandidate by_lines[MAX_ROWS];
    size_t count = 0;
    size_t same = 0;
    size_t required = 0;
    ok(sidereon_tca_finder_options_init(&options), "finder options");
    ok(sidereon_find_tca_candidates(satellites[0], satellites[1], whole, fraction, whole, end,
                                    &options, found, MAX_ROWS, &count, &required),
       "approaches");
    ok(sidereon_find_tca_candidates_from_tles(LINE1, LINE2, LINE1, CHASER, whole, fraction, whole,
                                              end, &options, by_lines, MAX_ROWS, &same, &required),
       "approaches of the lines");
    check(count > 0 && count == same &&
              found[0].miss_distance_km == by_lines[0].miss_distance_km,
          "the same approaches");

    const SidereonSgp4Satellite *const catalog[] = {satellites[1]};
    SidereonTcaScreeningHit hit;
    ok(sidereon_screen_tca_candidates(satellites[0], catalog, 1, whole, fraction, whole, end, 30.0,
                                      &options, true, &hit, 1, &count, &required),
       "screening");
    check(count == 1 && required == 1 && hit.secondary_index == 0, "one satellite nearby");

    /* A row that is no TLE is listed; the other two are screened. */
    const uint32_t mode = sidereon_tle_ops_mode_default();
    const SidereonTcaCatalogEntry entries[] = {
        {.name = "ISS", .line1 = LINE1, .line2 = LINE2, .opsmode = mode},
        {.name = "EMPTY", .line1 = "", .line2 = "", .opsmode = mode},
        {.name = "CHASER", .line1 = LINE1, .line2 = CHASER, .opsmode = mode},
    };
    SidereonTcaCatalogScreeningReport *report = NULL;
    SidereonTcaCatalogHit pair;
    char errors[512] = {0};
    ok(sidereon_screen_tca_catalog(entries, 3, whole, fraction, whole, end, 30.0, NULL, &report),
       "catalog");
    ok(sidereon_tca_catalog_report_hits(report, &pair, 1, &count, &required), "pairs");
    check(count == 1 && pair.primary_index == 0 && pair.secondary_index == 2, "the pair");
    ok(sidereon_tca_catalog_report_errors_json(report, (uint8_t *)errors, sizeof errors - 1,
                                               &count, &required),
       "errors");
    check(strstr(errors, "\"index\":1") != NULL && strstr(errors, "line1 is empty") != NULL,
          "the row that is no TLE");
    sidereon_tca_catalog_report_free(report);
    sidereon_sgp4_satellite_free(satellites[0]);
    sidereon_sgp4_satellite_free(satellites[1]);
}

static void steps_of_a_propagation(void) {
    SidereonStatePropagationConfig config;
    SidereonCartesianState last;
    SidereonCartesianState state;
    SidereonDenseOutput *output = NULL;
    static SidereonDenseSegment segments[256];
    size_t count = 0;
    size_t required = 0;
    uint32_t degraded = 9;
    ok(sidereon_state_propagation_config_init(&config), "config");
    config.position_km[0] = 7000.0;
    config.velocity_km_s[1] = 7.5;
    ok(sidereon_propagate_state_with_dense_output(&config, 600.0, NULL, NULL, 0, &last, &output),
       "propagation");
    ok(sidereon_dense_output_segments(output, segments, 256, &count, &required), "steps");
    check(count > 0 && count == required && segments[0].start.position_km[0] == 7000.0 &&
              segments[count - 1].end.position_km[1] == last.position_km[1],
          "the steps join the ends");
    ok(sidereon_dense_output_eval(output, 300.0, &state), "state between the steps");
    check(hypot(state.position_km[0], state.position_km[1]) > 6900.0, "on the orbit");
    check(sidereon_dense_output_eval(output, 601.0, &state) == SIDEREON_STATUS_INVALID_ARGUMENT,
          "after the end");
    ok(sidereon_last_propagation_ut1_degraded(&degraded), "UT1 record");
    check(degraded == SIDEREON_UT1_DEGRADATION_NONE, "no instant outside the UT1 table");
    sidereon_dense_output_free(output);

    const SidereonReducedOrbitSourceSampling sampling = {
        .t0 = {.year = 2018, .month = 7, .day = 4},
        .t1 = {.year = 2018, .month = 7, .day = 4, .minute = 2},
        .cadence_s = 60.0,
    };
    SidereonTle *tle = load(LINE2);
    SidereonOrbitSourceSteps *steps = NULL;
    SidereonOrbitSourceStep rows[3];
    ok(sidereon_orbit_source_steps_from_tle(tle, &sampling, 0, NULL, &degraded, &steps),
       "steps of a source");
    ok(sidereon_orbit_source_steps_values(steps, rows, 3, &count, &required), "positions");
    check(count == 3 && rows[2].epoch.minute == 2 &&
              rows[2].kind == SIDEREON_ORBIT_SOURCE_STEP_KIND_POSITION,
          "three positions");
    sidereon_orbit_source_steps_free(steps);
    sidereon_tle_free(tle);
}

static void message_of_own_values(void) {
    static const char json[] =
        "{\"ccsds_opm_vers\": \"2.0\", \"creation_date\": \"2024-01-01T00:00:00\","
        " \"originator\": \"OWN\","
        " \"metadata\": {\"object_name\": \"A\", \"object_id\": \"2024-001A\","
        " \"center_name\": \"EARTH\", \"ref_frame\": \"GCRF\", \"time_system\": \"UTC\"},"
        " \"state\": {\"epoch\": \"2024-01-01T00:00:00\", \"position_km\": [7000.1, 0, 0],"
        " \"velocity_km_s\": [0, 7.5, 0]}}";
    static uint8_t text[4096];
    size_t length = 0;
    size_t required = 0;
    SidereonOpm *made = NULL;
    SidereonOpm *read = NULL;
    SidereonOrbitMessageState state;
    ok(sidereon_opm_from_snapshot_json((const uint8_t *)json, strlen(json), &made), "message");
    ok(sidereon_opm_to_kvn(made, text, sizeof text, &length, &required), "KVN");
    ok(sidereon_opm_parse_kvn(text, length, &read), "KVN read");
    ok(sidereon_opm_state(read, &state), "state");
    check(state.position_km[0] == 7000.1 && state.velocity_km_s[1] == 7.5, "its numbers");
    sidereon_opm_free(read);
    sidereon_opm_free(made);
    check(sidereon_opm_from_snapshot_json((const uint8_t *)"{}", 2, &made) ==
                  SIDEREON_STATUS_INVALID_ARGUMENT &&
              made == NULL,
          "a message without its items");
}

int main(void) {
    passes_of_elements();
    closest_approaches();
    steps_of_a_propagation();
    message_of_own_values();
    if (failures != 0) {
        fprintf(stderr, "orbit_functions_smoke: %d failure(s)\n", failures);
        return 1;
    }
    puts("orbit_functions_smoke: OK");
    return 0;
}
