/*
 * Positioning over an ephemeris source that the program itself supplies.
 *
 * argv: <sp3>
 *
 * The state function hands on the satellites of an SP3 product, so a solve over it
 * has to agree with the solve over the product.
 */
#include <math.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "sidereon.h"

#define MAX_SATELLITES 64
#define LIGHT_M_S 299792458.0

static int failures = 0;

static void check(bool ok, const char *what) {
    if (!ok) {
        char message[512] = {0};
        sidereon_last_error_message(message, sizeof(message));
        fprintf(stderr, "FAIL: %s (last error: %s)\n", what, message);
        failures++;
    }
}

struct product {
    const SidereonSp3 *sp3;
    int failing;
    size_t calls;
};

static bool product_state(const SidereonSp3 *sp3, const char *satellite, double t_j2000_s,
                          double position[3], double *clock_s, bool *has_clock) {
    SidereonObservableStateElementStatus element;
    SidereonStatus result;
    return sidereon_sp3_observable_states_at_shared_j2000_s(sp3, &satellite, 1, t_j2000_s, position,
                                                            clock_s, has_clock, &element,
                                                            &result) == SIDEREON_STATUS_OK &&
           result == SIDEREON_STATUS_OK;
}

static int32_t state_of_product(void *user_data, const char *satellite, double t_j2000_s,
                                double t_remainder_s, SidereonEphemerisFunctionState *out) {
    struct product *product = user_data;
    double around[2][3];
    double unused_clock;
    bool unused_has_clock;
    product->calls++;
    if (product->failing != 0) {
        return product->failing;
    }
    if (!product_state(product->sp3, satellite, t_j2000_s, out->position_ecef_m, &out->clock_s,
                       &out->has_clock) ||
        !product_state(product->sp3, satellite, t_j2000_s - 0.5, around[0], &unused_clock,
                       &unused_has_clock) ||
        !product_state(product->sp3, satellite, t_j2000_s + 0.5, around[1], &unused_clock,
                       &unused_has_clock)) {
        return 0;
    }
    /* The clocks of an SP3 product leave out the relativistic term -2 r.v / c^2. */
    double dot = 0.0;
    for (int axis = 0; axis < 3; axis++) {
        double velocity = around[1][axis] - around[0][axis]; /* over 1 s */
        dot += out->position_ecef_m[axis] * velocity;
        out->position_ecef_m[axis] += velocity * t_remainder_s;
    }
    out->has_state = true;
    out->has_clock_relativity = true;
    out->clock_relativity_s = -2.0 * dot / (LIGHT_M_S * LIGHT_M_S);
    return 0;
}

static SidereonSp3 *load_sp3(const char *path) {
    FILE *file = fopen(path, "rb");
    if (file == NULL) {
        return NULL;
    }
    fseek(file, 0, SEEK_END);
    long size = ftell(file);
    rewind(file);
    uint8_t *bytes = malloc((size_t)size);
    SidereonSp3 *sp3 = NULL;
    if (bytes != NULL && fread(bytes, 1, (size_t)size, file) == (size_t)size) {
        /* With the default factor a solve reads the product by the time arithmetic of
           RTKLIB, which functions do not follow to the last digits. */
        sidereon_sp3_load_with_gap_threshold_factor(bytes, (size_t)size, 1.75, &sp3);
    }
    free(bytes);
    fclose(file);
    return sp3;
}

int main(int argc, char **argv) {
    SidereonSp3 *sp3 = argc == 2 ? load_sp3(argv[1]) : NULL;
    if (sp3 == NULL) {
        fprintf(stderr, "usage: %s <sp3>\n", argv[0]);
        return 2;
    }
    const double receiver[3] = {3582105.0, 532590.0, 5232754.0};
    const double t_rx = 646272000.0 + 3600.0;
    const uint32_t gps[1] = {SIDEREON_GNSS_SYSTEM_GPS};

    SidereonEphemerisSourceRef by_product;
    check(sidereon_ephemeris_source_ref_sp3(sp3, &by_product) == SIDEREON_STATUS_OK,
          "reference to the product");

    SidereonGeometryVisible visible[MAX_SATELLITES];
    size_t count = 0;
    size_t required = 0;
    check(sidereon_geometry_visible_with_source(&by_product, NULL, 0, receiver, t_rx, 10.0, gps, 1,
                                                visible, MAX_SATELLITES, &count,
                                                &required) == SIDEREON_STATUS_OK &&
              count == required && count >= 6,
          "visible satellites");

    SidereonRangePredictionRequest requests[MAX_SATELLITES];
    SidereonRangePrediction ranges[MAX_SATELLITES];
    SidereonObservation observations[MAX_SATELLITES];
    const char *satellites[MAX_SATELLITES];
    for (size_t i = 0; i < count; i++) {
        satellites[i] = visible[i].satellite.bytes;
        requests[i].sat_id = satellites[i];
        memcpy(requests[i].receiver_ecef_m, receiver, sizeof(receiver));
        requests[i].t_rx_j2000_s = t_rx;
    }
    SidereonObservablesOptions options;
    sidereon_observables_options_init(&options);
    check(sidereon_predict_ranges_with_source(&by_product, requests, count, &options, false,
                                              ranges) == SIDEREON_STATUS_OK,
          "ranges over the product");
    for (size_t i = 0; i < count; i++) {
        observations[i].sat_id = satellites[i];
        observations[i].pseudorange_m =
            ranges[i].geometric_range_m - LIGHT_M_S * ranges[i].sat_clock_s + 45.0;
    }

    SidereonSppInputsV3 inputs;
    check(sidereon_spp_inputs_v3_init(&inputs) == SIDEREON_STATUS_OK, "inputs init");
    inputs.base.base.observations = observations;
    inputs.base.base.observation_count = count;
    inputs.base.base.t_rx_j2000_s = t_rx;
    inputs.base.base.t_rx_second_of_day_s = 3600.0;
    inputs.base.base.day_of_year = 176.0;
    /* The pseudoranges are made without delays. */
    inputs.base.base.ionosphere = false;
    inputs.base.base.troposphere = false;
    memcpy(inputs.base.base.initial_guess, receiver, sizeof(receiver));

    struct product product = {.sp3 = sp3};
    SidereonEphemerisSourceFunctions functions = {
        .state = state_of_product,
        .user_data = &product,
        .has_time_scale = true,
        .time_scale = SIDEREON_TIME_SCALE_GPST,
    };
    SidereonEphemerisSourceRefV2 by_functions;
    check(sidereon_ephemeris_source_ref_v2_functions(&functions, &by_functions) ==
              SIDEREON_STATUS_OK,
          "reference to the functions");

    double positions[2][3] = {{0}};
    double rms[2] = {0};
    const SidereonEphemerisSourceRef *sources[2] = {&by_product, &by_functions.base};
    for (int i = 0; i < 2; i++) {
        SidereonSppSolution *solution = NULL;
        check(sidereon_solve_spp_v3(sources[i], &inputs, &solution) == SIDEREON_STATUS_OK,
              "position solve");
        check(sidereon_spp_solution_position(solution, positions[i], 3) == SIDEREON_STATUS_OK &&
                  sidereon_spp_solution_residual_rms_m(solution, &rms[i]) == SIDEREON_STATUS_OK,
              "position and residuals");
        sidereon_spp_solution_free(solution);
    }
    check(product.calls > 0, "the function was called");
    for (int axis = 0; axis < 3; axis++) {
        check(fabs(positions[0][axis] - positions[1][axis]) < 1e-3,
              "the position over functions is that over the product");
    }
    check(fabs(rms[0] - rms[1]) < 1e-3, "the residuals agree");

    SidereonGeometryDopResult *dop = NULL;
    SidereonGeometryDopOptions dop_options;
    check(sidereon_geometry_dop_options_init(&dop_options) == SIDEREON_STATUS_OK, "DOP options");
    dop_options.scan_satellites = satellites;
    dop_options.scan_satellite_count = count;
    check(sidereon_geometry_dop_at_epoch(&by_functions.base, receiver, t_rx, &dop_options, &dop) ==
              SIDEREON_STATUS_OK,
          "DOP over functions");
    SidereonGeometryDopPoint point = {0};
    check(sidereon_geometry_dop_result_points(dop, &point, 1, &count, &required) ==
                  SIDEREON_STATUS_OK &&
              required == 1 && point.dop.pdop > 0.5 && point.dop.pdop < 10.0,
          "DOP values");
    sidereon_geometry_dop_result_free(dop);

    /* A function that fails ends the solve. */
    product.failing = -4;
    SidereonSppSolution *refused = NULL;
    char message[512] = {0};
    check(sidereon_solve_spp_v3(&by_functions.base, &inputs, &refused) ==
                  SIDEREON_STATUS_INVALID_ARGUMENT &&
              refused == NULL,
          "a failing function");
    sidereon_last_error_message(message, sizeof(message));
    check(strstr(message, "returned -4") != NULL, "the message has the value of the function");

    sidereon_sp3_free(sp3);
    if (failures != 0) {
        fprintf(stderr, "ephemeris_functions_smoke: %d failure(s)\n", failures);
        return 1;
    }
    puts("ephemeris_functions_smoke: OK");
    return 0;
}
