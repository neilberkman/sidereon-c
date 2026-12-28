/*
 * The Sun and the Moon at a station, own time tables, a computation of the caller outside
 * the UT1 table, samples of polar motion, and the frames of SPK kernels.
 */
#include <math.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

#include "sidereon.h"

#define MAX_ROWS 64
#define START_US INT64_C(1530662400000000) /* 2018-07-04 */
#define DAY_US INT64_C(86400000000)
#define LATE_S INT64_C(2524608000) /* 2050-01-01, after the UT1 table */

static const SidereonGeodeticStation LONDON = {
    .latitude_deg = 51.5074, .longitude_deg = -0.1278, .altitude_km = 0.011};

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

static void sun_and_moon(void) {
    SidereonSunElevationOptions options;
    SidereonSunElevationCrossing rows[MAX_ROWS];
    size_t written = 0;
    size_t required = 0;
    uint32_t degraded = 9;
    ok(sidereon_sun_elevation_options_init(&options), "options of the search");
    options.elevation_threshold_deg = -6.0;
    ok(sidereon_find_sun_elevation_crossings(&LONDON, START_US, START_US + DAY_US, &options, false,
                                             rows, MAX_ROWS, &written, &required, &degraded),
       "civil twilight");
    check(written == 2 && degraded == SIDEREON_UT1_DEGRADATION_NONE &&
              rows[0].kind == SIDEREON_SUN_RISE_SET_KIND_RISING &&
              rows[1].kind == SIDEREON_SUN_RISE_SET_KIND_SETTING &&
              fabs(rows[0].elevation_deg + 6.0) < 0.01,
          "dawn and dusk");

    SidereonBodyAzEl direction;
    const int64_t late_us = LATE_S * INT64_C(1000000);
    check(sidereon_moon_az_el_with_validity(&LONDON, late_us, false, &direction, &degraded) ==
              SIDEREON_STATUS_UT1_OUTSIDE_COVERAGE,
          "a late instant is refused");
    ok(sidereon_moon_az_el_with_validity(&LONDON, late_us, true, &direction, &degraded),
       "a late instant with the long-term UT1");
    check(degraded == SIDEREON_UT1_DEGRADATION_AFTER_COVERAGE, "its mark");

    SidereonTimeScales ts;
    double sun[3];
    double longitude = 0.0;
    double latitude = 0.0;
    ok(sidereon_timescales_from_utc_unix_microseconds(START_US, &ts), "time scales");
    ok(sidereon_apparent_geocentric(NULL, 10, &ts, sun), "apparent Sun");
    ok(sidereon_almanac_geocentric_ecliptic(sun, &ts, &longitude, &latitude), "ecliptic");
    check(fabs(longitude - 102.0) < 0.5 && fabs(latitude) < 0.01, "the Sun in early July");
}

typedef struct {
    double matrix[9];
    SidereonStatus status;
} Rotation;

static int32_t rotation_at(void *user_data, const SidereonTimeScales *ts) {
    Rotation *rotation = user_data;
    rotation->status = sidereon_frame_gcrs_to_itrs_matrix(ts, rotation->matrix);
    return 0;
}

static void tables_and_time(void) {
    SidereonUt1Entry ut1[7];
    for (int i = 0; i < 7; i++) {
        ut1[i] = (SidereonUt1Entry){.mjd_utc = 58300 + i, .ut1_minus_utc_s = 0.25};
    }
    SidereonTimeTables *tables = NULL;
    SidereonTimeScales ts;
    SidereonUt1CoverageInfo coverage;
    ok(sidereon_time_tables_new(NULL, 0, ut1, 7, &tables), "own tables");
    ok(sidereon_time_tables_ut1_coverage(tables, &coverage), "their coverage");
    check(coverage.first_mjd == 58300 && coverage.entries == 7, "the entries");
    ok(sidereon_timescales_from_utc_unix_time_with_tables(START_US / 1000000, 0, tables, false,
                                                          &ts, NULL),
       "time scales with own tables");
    SidereonCoordinateTimes times;
    ok(sidereon_timescales_coordinate_times(&ts, &times), "TCG and TCB");
    check(times.jd_tcg > ts.jd_tt && times.jd_tcb > ts.jd_tdb, "ahead of TT and TDB");
    sidereon_time_tables_free(tables);

    SidereonTimeScales late;
    uint32_t degraded = 9;
    Rotation rotation = {.status = SIDEREON_STATUS_PANIC};
    ok(sidereon_timescales_from_utc_unix_time_with_tables(LATE_S, 0, NULL, true, &late, NULL),
       "late time scales");
    ok(sidereon_with_ut1_validity(&late, true, rotation_at, &rotation, &degraded),
       "own computation");
    check(rotation.status == SIDEREON_STATUS_OK && rotation.matrix[0] != 0.0 &&
              degraded == SIDEREON_UT1_DEGRADATION_AFTER_COVERAGE,
          "its rotation");
}

static void polar_motion_and_states(void) {
    const SidereonPolarMotionSample samples[] = {
        {.epoch_tdb_seconds = 5.8e8, .xp_rad = 1.0e-6, .yp_rad = 2.0e-6},
        {.epoch_tdb_seconds = 5.9e8, .xp_rad = 3.0e-6, .yp_rad = 2.0e-6},
    };
    SidereonEopPolarMotionProvider *provider = NULL;
    SidereonPolarMotionSample pole;
    ok(sidereon_eop_polar_motion_provider_new(samples, 2, NULL, false, &provider), "provider");
    ok(sidereon_eop_polar_motion_provider_polar_motion_at_tdb_seconds(provider, 5.85e8, &pole),
       "its pole");
    check(fabs(pole.xp_rad - 2.0e-6) < 1.0e-18, "half way");
    sidereon_eop_polar_motion_provider_free(provider);

    SidereonTimeScales ts;
    const double position[3] = {4000.0, -2500.0, 4400.0};
    const double rest[3] = {0.0, 0.0, 0.0};
    double inertial[2][3];
    double back[2][3];
    ok(sidereon_timescales_from_utc_unix_microseconds(START_US, &ts), "time scales");
    ok(sidereon_earth_orientation_itrf_to_gcrf_state_km(&ts, 0.1, 0.3, position, rest, inertial[0],
                                                        inertial[1]),
       "state to GCRF");
    ok(sidereon_earth_orientation_gcrf_to_itrf_state_km(&ts, 0.1, 0.3, inertial[0], inertial[1],
                                                        back[0], back[1]),
       "state to ITRF");
    check(fabs(back[0][0] - position[0]) < 1.0e-9 && fabs(back[1][0]) < 1.0e-12, "the same state");
}

static void kernels(void) {
    uint8_t name[32];
    size_t written = 0;
    size_t required = 0;
    size_t count = 9;
    double matrix[9];
    SidereonSpkKernels *set = NULL;
    SidereonSpkState state;
    ok(sidereon_spk_inertial_frame_name(17, name, sizeof(name), &written, &required), "name");
    check(written == 10 && memcmp(name, "ECLIPJ2000", 10) == 0, "the ecliptic frame");
    ok(sidereon_spk_inertial_frame_rotation(1, 17, matrix), "rotation");
    check(matrix[0] == 1.0 && matrix[5] > 0.39, "about the X axis");
    ok(sidereon_spk_kernels_new(&set), "set of kernels");
    ok(sidereon_spk_kernels_len(set, &count), "their number");
    check(count == 0, "no kernel yet");
    check(sidereon_spk_kernels_state(set, 301, 399, 0.0, &state) != SIDEREON_STATUS_OK,
          "no state without a kernel");
    sidereon_spk_kernels_free(set);
}

int main(void) {
    sun_and_moon();
    tables_and_time();
    polar_motion_and_states();
    kernels();
    if (failures > 0) {
        fprintf(stderr, "%d failures\n", failures);
        return 1;
    }
    printf("sky_and_time_smoke OK\n");
    return 0;
}
