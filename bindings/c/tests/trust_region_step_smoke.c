/* The nonlinear fits with SIDEREON_TRUST_REGION_SUBPROBLEM_SCI_PY stated give
 * the bits of sidereon 4.7.0. The expected values are the results of the 4.7.0
 * library for the same inputs, with the functions that have no choice of the
 * step: with WITHOUT_STEP defined this program calls those and prints the
 * values. The inputs use only arithmetic that gives the same bits everywhere when
 * this file is compiled with -ffp-contract=off. */
#include <math.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "sidereon.h"

#define CHECK(cond)                                                              \
    do {                                                                         \
        if (!(cond)) {                                                           \
            fprintf(stderr, "FAIL %s:%d: %s\n", __FILE__, __LINE__, #cond);      \
            return 1;                                                            \
        }                                                                        \
    } while (0)

#define CHECK_OK(expr)                                                           \
    do {                                                                         \
        SidereonStatus _st = (expr);                                             \
        if (_st != SIDEREON_STATUS_OK) {                                         \
            char _msg[512];                                                      \
            sidereon_last_error_message(_msg, sizeof(_msg));                     \
            fprintf(stderr, "FAIL %s:%d: %s -> %d (%s)\n", __FILE__, __LINE__,   \
                    #expr, (int)_st, _msg);                                      \
            return 1;                                                            \
        }                                                                        \
    } while (0)

static int refused(SidereonStatus status) {
    char message[512];
    sidereon_last_error_message(message, sizeof(message));
    return status == SIDEREON_STATUS_INVALID_ARGUMENT &&
           strstr(message, "invalid trust-region subproblem") != NULL;
}

static int same_bits(const char *what, const double *got, const uint64_t *want, size_t count) {
    int same = 1;
    for (size_t i = 0; i < count; i++) {
        uint64_t bits;
        memcpy(&bits, &got[i], sizeof(bits));
        if (bits != want[i]) {
            fprintf(stderr, "%s[%zu]: got 0x%016llX (%.17g), want 0x%016llX\n", what, i,
                    (unsigned long long)bits, got[i], (unsigned long long)want[i]);
            same = 0;
        }
    }
    return same;
}

static double distance(const double *a, const double *b) {
    double sum = 0.0;
    for (int i = 0; i < 3; i++) {
        sum += (a[i] - b[i]) * (a[i] - b[i]);
    }
    return sqrt(sum);
}

static uint8_t *read_all(const char *path, size_t *out_len) {
    FILE *f = fopen(path, "rb");
    if (!f) {
        return NULL;
    }
    size_t cap = 1u << 21, len = 0, got;
    uint8_t *buf = malloc(cap);
    while (buf && (got = fread(buf + len, 1, cap - len, f)) > 0) {
        len += got;
        if (len == cap) {
            cap *= 2;
            uint8_t *grown = realloc(buf, cap);
            if (!grown) {
                free(buf);
            }
            buf = grown;
        }
    }
    fclose(f);
    *out_len = len;
    return buf;
}

#define STATIC_MAX 16

/* Two epochs of ranges to the satellites above the station, with one outlier,
 * solved with robust weights: from the broadcast records, or without them from
 * the SP3 states. */
static int static_solve(const SidereonSp3 *sp3, const SidereonBroadcastEphemeris *broadcast,
                        uint32_t step, double out[3]) {
    const double station[3] = {3582105.0, 532589.0, 5232754.0};
    const double radius = sqrt(station[0] * station[0] + station[1] * station[1] +
                               station[2] * station[2]);
    static char names[STATIC_MAX][4];
    SidereonObservation observations[2][STATIC_MAX];
    SidereonStaticPositionEpochV3 epochs[2];
    for (int e = 0; e < 2; e++) {
        const double t = 646315200.0 + 3600.0 + 1800.0 * e;
        size_t count = 0;
        for (int prn = 1; prn <= 32 && count < STATIC_MAX; prn++) {
            char name[4];
            snprintf(name, sizeof(name), "G%02d", prn);
            double satellite[3], clock;
            size_t written;
            if (sidereon_sp3_interpolate(sp3, name, &t, 1, satellite, 3, &clock, 1, &written) !=
                SIDEREON_STATUS_OK) {
                continue;
            }
            const double range = distance(satellite, station);
            double up = 0.0;
            for (int i = 0; i < 3; i++) {
                up += (satellite[i] - station[i]) * station[i];
            }
            if (up < 0.15 * range * radius) {
                continue;
            }
            size_t name_index = 0;
            while (names[name_index][0] != 0 && strcmp(names[name_index], name) != 0) {
                name_index++;
            }
            CHECK(name_index < STATIC_MAX);
            memcpy(names[name_index], name, sizeof(name));
            observations[e][count].sat_id = names[name_index];
            observations[e][count].pseudorange_m =
                range + 1000.0 - 299792458.0 * clock + 0.7 * (double)((prn * 7) % 5) + (count == 2 ? 90.0 : 0.0);
            count++;
        }
        CHECK(count >= 6);
        CHECK_OK(sidereon_static_position_epoch_v3_init(&epochs[e]));
        SidereonSppInputs *inputs = &epochs[e].inputs.base.base;
        inputs->observations = observations[e];
        inputs->observation_count = count;
        inputs->t_rx_j2000_s = t;
        inputs->t_rx_second_of_day_s = 3600.0 + 1800.0 * e;
        inputs->day_of_year = 177.0;
        inputs->ionosphere = false;
        inputs->troposphere = false;
    }
    SidereonStaticPositionOptionsV2 options;
    CHECK_OK(sidereon_static_position_options_v2_init(&options));
    for (int i = 0; i < 3; i++) {
        options.base.initial_position_m[i] = station[i] + 1000.0;
    }
    options.base.with_geodetic = false;
    options.base.robust_enabled = true;
    SidereonStaticPositionErrorKind error;
    SidereonStaticPositionSolution *solution = NULL;
#ifdef WITHOUT_STEP
    (void)step;
    if (broadcast != NULL) {
        CHECK_OK(sidereon_solve_static_position_broadcast_v3(broadcast, epochs, 2, &options,
                                                             &error, &solution));
    } else {
        CHECK_OK(sidereon_solve_static_position_sp3_v3(sp3, epochs, 2, &options, &error,
                                                       &solution));
    }
#else
    if (broadcast != NULL) {
        CHECK(refused(sidereon_solve_static_position_broadcast_v3_with_subproblem(
                  broadcast, epochs, 2, &options, 0, 2, &error, &solution)) &&
              error == SIDEREON_STATIC_POSITION_ERROR_KIND_INVALID_INPUT && solution == NULL);
        CHECK_OK(sidereon_solve_static_position_broadcast_v3_with_subproblem(
            broadcast, epochs, 2, &options, 0, step, &error, &solution));
    } else {
        CHECK(refused(sidereon_solve_static_position_sp3_v3_with_subproblem(
                  sp3, epochs, 2, &options, 0, 2, &error, &solution)) &&
              error == SIDEREON_STATIC_POSITION_ERROR_KIND_INVALID_INPUT && solution == NULL);
        CHECK_OK(sidereon_solve_static_position_sp3_v3_with_subproblem(
            sp3, epochs, 2, &options, 0, step, &error, &solution));
    }
#endif
    CHECK_OK(sidereon_static_position_solution_position(solution, out, 3));
    sidereon_static_position_solution_free(solution);
    return 0;
}

/* A geostationary orbit, one sample an hour for a day: the position of a circle,
 * turned by the same angle from sample to sample. */
static int tle_fit(uint32_t step, double out[4]) {
    const double c = 0.965740061080, s = 0.259511337759; /* 15.04106864 degrees */
    const double norm = sqrt(c * c + s * s);
    SidereonSgp4FitSample samples[25];
    memset(samples, 0, sizeof(samples));
    double x = 42164.2, y = 0.0;
    for (int i = 0; i < 25; i++) {
        samples[i].jd_whole = 2459025.5 + (double)(i / 24);
        samples[i].jd_fraction = (double)(i % 24) / 24.0;
        samples[i].position_teme_km[0] = x;
        samples[i].position_teme_km[1] = y;
        samples[i].position_teme_km[2] = 0.001 * y;
        const double turned = (c * x - s * y) / norm;
        y = (s * x + c * y) / norm;
        x = turned;
    }
    SidereonSgp4FitConfig config;
    CHECK_OK(sidereon_sgp4_fit_config_init(&config));
    config.fit_bstar = false;
    config.use_velocity = false;
    config.opsmode = SIDEREON_TLE_OPS_MODE_IMPROVED;
    SidereonSgp4TleFit *fit = NULL;
#ifdef WITHOUT_STEP
    (void)step;
    CHECK_OK(sidereon_sgp4_fit_tle(samples, 25, &config, &fit));
#else
    CHECK(refused(sidereon_sgp4_fit_tle_with_subproblem(samples, 25, &config, NULL, 0, NULL, 0, 2,
                                                        &fit)) &&
          fit == NULL);
    /* One of the two header strings alone is refused, as with an OMM header. */
    CHECK(sidereon_sgp4_fit_tle_with_subproblem(samples, 25, &config,
                                                (const uint8_t *)"2026-01-01T00:00:00", 19, NULL,
                                                0, step, &fit) != SIDEREON_STATUS_OK &&
          fit == NULL);
    CHECK_OK(sidereon_sgp4_fit_tle_with_subproblem(samples, 25, &config, NULL, 0, NULL, 0, step,
                                                   &fit));
#endif
    SidereonSgp4FitStatistics stats;
    CHECK_OK(sidereon_sgp4_tle_fit_statistics(fit, &stats));
    out[0] = stats.rms_position_km;
    out[1] = stats.max_position_km;
    out[2] = stats.cost;
    out[3] = (double)stats.nfev;
    sidereon_sgp4_tle_fit_free(fit);
    return 0;
}

static int broadcast_fit(const SidereonSp3 *sp3, uint32_t step, double out[4]) {
    SidereonEphemerisSourceRef source;
    CHECK_OK(sidereon_ephemeris_source_ref_sp3(sp3, &source));
    const SidereonGnssWeekTow toe = {
        .system = SIDEREON_TIME_SCALE_GPST, .week = 2111, .tow_s = 388800.0};
    SidereonBroadcastFit fit;
#ifdef WITHOUT_STEP
    (void)step;
    CHECK_OK(sidereon_fit_broadcast_ephemeris(&source, "G01", toe, NULL, &fit));
#else
    CHECK(refused(sidereon_fit_broadcast_ephemeris_with_subproblem(&source, "G01", toe, NULL, 2,
                                                                   &fit)));
    CHECK_OK(sidereon_fit_broadcast_ephemeris_with_subproblem(&source, "G01", toe, NULL, step,
                                                              &fit));
#endif
    out[0] = fit.cost;
    out[1] = fit.optimality;
    out[2] = fit.float_solution.accuracy.position_rms_m;
    out[3] = (double)fit.nfev;
    return 0;
}

static int source_solve(uint32_t step, double out[4]) {
    const double positions[7][2] = {{0.0, 0.0},     {100.0, 0.0},  {0.0, 100.0}, {100.0, 100.0},
                                    {50.0, -40.0}, {-30.0, 60.0}, {130.0, 45.0}};
    const double noise_s[7] = {1e-3, -2e-3, 5e-4, 4e-2, -1e-3, 2e-3, -3e-2};
    const double truth[3] = {37.0, 61.0, 0.0};
    SidereonSourceSensor sensors[7];
    double arrivals[7];
    memset(sensors, 0, sizeof(sensors));
    for (int i = 0; i < 7; i++) {
        sensors[i].dimension = 2;
        sensors[i].position_m[0] = positions[i][0];
        sensors[i].position_m[1] = positions[i][1];
        arrivals[i] = 0.25 + distance(sensors[i].position_m, truth) / 343.0 + noise_s[i];
    }
    SidereonSourceLocateOptions options;
    CHECK_OK(sidereon_source_locate_options_init(&options));
    options.timing_sigma_s = 1e-3;
    options.loss = SIDEREON_SOURCE_LOSS_CAUCHY;
    options.f_scale_s = 1e-3;
    SidereonSourceSolution *solution = NULL;
#ifdef WITHOUT_STEP
    (void)step;
    CHECK_OK(sidereon_locate_source_with(sensors, 7, arrivals, 343.0, &options, false, &solution));
#else
    CHECK(refused(sidereon_locate_source_with_subproblem(sensors, 7, arrivals, 343.0, &options,
                                                         false, 2, &solution)) &&
          solution == NULL);
    CHECK_OK(sidereon_locate_source_with_subproblem(sensors, 7, arrivals, 343.0, &options, false,
                                                    step, &solution));
#endif
    SidereonSourceSolutionSummary summary;
    CHECK_OK(sidereon_source_solution_summary(solution, &summary));
    out[0] = summary.position_m[0];
    out[1] = summary.position_m[1];
    out[2] = summary.origin_time_s;
    out[3] = (double)summary.nfev;
    sidereon_source_solution_free(solution);
    return 0;
}

static int trajectory_fit(uint32_t step, double out[4]) {
    SidereonGeodeticPositionSample samples[60];
    memset(samples, 0, sizeof(samples));
    for (int i = 0; i < 60; i++) {
        const double years = (double)i / 12.0;
        samples[i].epoch_year = 2015.0 + years;
        for (int axis = 0; axis < 3; axis++) {
            const double noise = (double)((i * 37 + axis * 11) % 17 - 8) * 5e-4;
            samples[i].position_m[axis] = 0.01 * (axis + 1) * years + noise +
                                          (i >= 30 ? 0.02 : 0.0) + (i % 13 == 5 ? 0.3 : 0.0);
        }
    }
    const SidereonGeodeticPositionSeries series = {
        .frame = SIDEREON_GEODETIC_TIME_SERIES_FRAME_ENU, .samples = samples, .sample_count = 60};
    const double offset = 2017.5;
    const SidereonGeodeticTrajectoryModel model = {.has_reference_epoch_year = true,
                                                   .reference_epoch_year = 2015.0,
                                                   .offset_epochs_year = &offset,
                                                   .offset_count = 1};
    SidereonGeodeticTrajectoryFitOptions options;
    CHECK_OK(sidereon_geodetic_trajectory_fit_options_init(&options));
    options.loss = SIDEREON_GEODETIC_TRAJECTORY_LOSS_CAUCHY;
    options.f_scale_m = 0.002;
    SidereonGeodeticTrajectory *trajectory = NULL;
#ifdef WITHOUT_STEP
    (void)step;
    CHECK_OK(sidereon_geodetic_fit_trajectory(&series, &model, &options, &trajectory));
#else
    CHECK(refused(sidereon_geodetic_fit_trajectory_with_subproblem(&series, &model, &options, 2,
                                                                   &trajectory)) &&
          trajectory == NULL);
    CHECK_OK(sidereon_geodetic_fit_trajectory_with_subproblem(&series, &model, &options, step,
                                                              &trajectory));
#endif
    SidereonGeodeticTrajectoryComponent components[3];
    SidereonGeodeticTrajectorySummary summary;
    CHECK_OK(sidereon_geodetic_trajectory_components(trajectory, components));
    CHECK_OK(sidereon_geodetic_trajectory_summary(trajectory, &summary));
    out[0] = components[0].velocity_m_per_yr;
    out[1] = components[2].position_m;
    out[2] = summary.cost;
    out[3] = (double)summary.nfev;
    sidereon_geodetic_trajectory_free(trajectory);
    return 0;
}

static int all_fits(const SidereonSp3 *sp3, const SidereonBroadcastEphemeris *broadcast,
                    uint32_t step, double out[22]) {
    return static_solve(sp3, NULL, step, out) || tle_fit(step, out + 3) ||
           broadcast_fit(sp3, step, out + 7) || source_solve(step, out + 11) ||
           trajectory_fit(step, out + 15) || static_solve(sp3, broadcast, step, out + 19);
}

int main(int argc, char **argv) {
    CHECK(argc == 3);
    size_t len = 0;
    uint8_t *bytes = read_all(argv[1], &len);
    CHECK(bytes != NULL);
    SidereonSp3 *sp3 = NULL;
    CHECK_OK(sidereon_sp3_load(bytes, len, &sp3));
    free(bytes);
    bytes = read_all(argv[2], &len);
    CHECK(bytes != NULL);
    SidereonBroadcastEphemeris *broadcast = NULL;
    CHECK_OK(sidereon_broadcast_ephemeris_parse_nav(bytes, len, &broadcast));
    free(bytes);
    /* The record selection of 4.7.0. */
    const SidereonBroadcastOptionsV1 records = {
        .selection_policy = SIDEREON_BROADCAST_SELECTION_POLICY_RTKLIB_NEAREST_REFERENCE,
        .beidou_first = SIDEREON_BEIDOU_SPP_SIGNAL_B1I,
        .beidou_second = SIDEREON_BEIDOU_SPP_SIGNAL_B3I};
    CHECK_OK(sidereon_broadcast_ephemeris_set_options_v1(broadcast, &records));

    double old_step[22];
#ifdef WITHOUT_STEP
    CHECK(all_fits(sp3, broadcast, 0, old_step) == 0);
    for (int i = 0; i < 22; i++) {
        uint64_t bits;
        memcpy(&bits, &old_step[i], sizeof(bits));
        printf("0x%016llX, /* %.17g */\n", (unsigned long long)bits, old_step[i]);
    }
#else
    static const uint64_t STATIC_BITS[3] = {
        0x414B5461DDAD49FB, 0x41204071F88D7AD2,
        0x4153F631CE5FD7D9};
    static const uint64_t TLE_BITS[4] = {
        0x3FD68885AEEC4665, 0x3FDF852E8A64EAB2,
        0x3FF8CADD48B36F8F, 0x4026000000000000};
    static const uint64_t BROADCAST_BITS[4] = {
        0x3FF6DB48EC2554F3, 0x3EAC0F11B3B9D880,
        0x3FCEE87A7B0F44AD, 0x4010000000000000};
    static const uint64_t SOURCE_BITS[4] = {
        0x4042EF5722012164, 0x404E93AEF690A930,
        0x3FCFE70CEC7A2AEF, 0x402E000000000000};
    static const uint64_t TRAJECTORY_BITS[4] = {
        0x3F858758931AB9BE, 0xBEE5AAFCB9BD97E6,
        0x3F42AF787ED2CA25, 0x4024000000000000};
    static const uint64_t STATIC_BROADCAST_BITS[3] = {
        0x414B54634620FAE8, 0x4120407395D5001A,
        0x4153F6328EAE1083};
    CHECK(all_fits(sp3, broadcast, SIDEREON_TRUST_REGION_SUBPROBLEM_SCI_PY, old_step) == 0);
    CHECK(same_bits("static", old_step, STATIC_BITS, 3) &
          same_bits("TLE", old_step + 3, TLE_BITS, 4) &
          same_bits("broadcast", old_step + 7, BROADCAST_BITS, 4) &
          same_bits("source", old_step + 11, SOURCE_BITS, 4) &
          same_bits("trajectory", old_step + 15, TRAJECTORY_BITS, 4) &
          same_bits("static broadcast", old_step + 19, STATIC_BROADCAST_BITS, 3));

    /* The default is the other step. */
    CHECK(sidereon_trust_region_subproblem_default() ==
          SIDEREON_TRUST_REGION_SUBPROBLEM_MINPACK_LMPAR);
    double new_step[22];
    CHECK(all_fits(sp3, broadcast, SIDEREON_TRUST_REGION_SUBPROBLEM_MINPACK_LMPAR, new_step) == 0);
    CHECK(memcmp(new_step, old_step, 3 * sizeof(double)) != 0);
    CHECK(memcmp(new_step + 3, old_step + 3, 4 * sizeof(double)) != 0);
    CHECK(memcmp(new_step + 11, old_step + 11, 4 * sizeof(double)) != 0);
    CHECK(memcmp(new_step + 15, old_step + 15, 4 * sizeof(double)) != 0);
    CHECK(memcmp(new_step + 19, old_step + 19, 3 * sizeof(double)) != 0);
#endif
    sidereon_broadcast_ephemeris_free(broadcast);
    sidereon_sp3_free(sp3);
    puts("trust-region step smoke passed");
    return 0;
}
