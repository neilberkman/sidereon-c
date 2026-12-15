/*
 * Focused C smoke for the sample-backed precise-ephemeris source and the batch
 * range predictor. Each exercise delegates to the engine; this program only
 * marshals inputs and asserts the surfaced structure:
 *
 *   1. Extract a loaded SP3 product's canonical precise-ephemeris samples
 *      (sidereon_sp3_precise_ephemeris_samples), using the variable-length
 *      query/copy contract.
 *   2. Rebuild an interpolatable source from those samples
 *      (sidereon_precise_ephemeris_samples_from_samples) and assert the batch
 *      range predictor (sidereon_sp3_predict_ranges vs
 *      sidereon_precise_ephemeris_samples_predict_ranges) and the interpolated
 *      satellite states equal the SP3-parsed source bit for bit.
 *   3. Assert the one-call batch is bit-identical to per-request length-1 calls.
 *   4. Assert the validation-error paths for empty and one-record inputs
 *      return SIDEREON_STATUS_INVALID_ARGUMENT and leave no handle.
 *   5. Assert the sample constructors accept a finite clock whose value in
 *      microseconds exceeds the binary64 range.
 *
 * Build/run is driven by tests/run_smoke.sh, which passes the GRG SP3 as argv.
 */
#include <float.h>
#include <math.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "sidereon.h"
/* sidereon-core's samples, predictions and refusals for these inputs, from
 * tests/valgen (w6_precise_samples). */
#include "w6_precise_samples_pins.h"

static int fail(const char *what, int code) {
    char message[512];
    size_t written = sidereon_last_error_message(message, sizeof(message));
    if (written > 0) {
        fprintf(stderr, "FAIL: %s: %s\n", what, message);
    } else {
        fprintf(stderr, "FAIL: %s\n", what);
    }
    return code;
}

static uint8_t *read_file(const char *path, size_t *out_len) {
    FILE *f = fopen(path, "rb");
    if (f == NULL) {
        return NULL;
    }
    if (fseek(f, 0, SEEK_END) != 0) {
        fclose(f);
        return NULL;
    }
    long size = ftell(f);
    if (size < 0) {
        fclose(f);
        return NULL;
    }
    rewind(f);
    uint8_t *buf = malloc((size_t)size);
    if (buf == NULL) {
        fclose(f);
        return NULL;
    }
    if (fread(buf, 1, (size_t)size, f) != (size_t)size) {
        free(buf);
        fclose(f);
        return NULL;
    }
    fclose(f);
    *out_len = (size_t)size;
    return buf;
}

static uint64_t f64_to_bits(double value) {
    uint64_t bits;
    memcpy(&bits, &value, sizeof(bits));
    return bits;
}

static int test_clock_after_missing_sample(void) {
    enum { SAMPLE_COUNT = 12 };
    const double supplied_clock_s = 5.0e-6;
    SidereonPreciseEphemerisSample samples[SAMPLE_COUNT];
    for (int i = 0; i < SAMPLE_COUNT; i++) {
        samples[i] = (SidereonPreciseEphemerisSample){
            .sat = { .bytes = "G01" },
            .time_scale = SIDEREON_TIME_SCALE_GPST,
            .epoch_j2000_s = 900.0 * i,
            .position_ecef_m = {20200000.0 + 1000.0 * i, 14000000.0, 21000000.0},
            .has_clock_s = i != 6,
            .clock_s = i == 6 ? 0.0 : supplied_clock_s,
        };
    }

    SidereonPreciseEphemerisSamples *source = NULL;
    if (sidereon_precise_ephemeris_samples_from_samples(samples, SAMPLE_COUNT, &source) !=
            SIDEREON_STATUS_OK ||
        source == NULL) {
        return fail("precise samples: build source with a missing clock", 1);
    }

    /* Between the sample without a clock (5400 s) and the next one, at the
     * next one's exact epoch, and one microsecond after it. */
    const char *satellites[] = {"G01"};
    const double epochs[W6_PS_MISSING_CLOCK_QUERY_COUNT] = {5850.0, 6300.0, 6300.0 + 1.0e-6};
    bool has_clock[W6_PS_MISSING_CLOCK_QUERY_COUNT];
    double clock_s[W6_PS_MISSING_CLOCK_QUERY_COUNT];
    for (size_t i = 0; i < W6_PS_MISSING_CLOCK_QUERY_COUNT; i++) {
        double position[3];
        enum SidereonObservableStateElementStatus element_status;
        enum SidereonStatus result_status;
        if (sidereon_precise_ephemeris_samples_observable_states_at_shared_j2000_s(
                source, satellites, 1, epochs[i], position, &clock_s[i], &has_clock[i],
                &element_status, &result_status) != SIDEREON_STATUS_OK ||
            result_status != SIDEREON_STATUS_OK ||
            element_status != SIDEREON_OBSERVABLE_STATE_ELEMENT_STATUS_VALID) {
            sidereon_precise_ephemeris_samples_free(source);
            return fail("precise samples: observable state after a missing clock", 1);
        }
    }
    sidereon_precise_ephemeris_samples_free(source);

    for (size_t i = 0; i < W6_PS_MISSING_CLOCK_QUERY_COUNT; i++) {
        if (has_clock[i] != W6_PS_MISSING_CLOCK_HAS_CLOCK[i] ||
            (has_clock[i] && f64_to_bits(clock_s[i]) != W6_PS_MISSING_CLOCK_CLOCK_BITS[i])) {
            return fail("precise samples: clock next to a sample without a clock", 1);
        }
    }
    /* A missing clock at one end of the interval gives no clock between the
     * nodes; at the next sample's exact epoch that sample's own clock is held. */
    if (has_clock[0]) {
        return fail("precise samples: clock should be absent at 5850 s", 1);
    }
    if (!has_clock[1] || f64_to_bits(clock_s[1]) != f64_to_bits(supplied_clock_s)) {
        return fail("precise samples: supplied clock should be held at 6300 s", 1);
    }
    return 0;
}

/* Twelve G01 samples 900 s apart whose first clock is DBL_MAX: finite, but
 * beyond the binary64 range in microseconds. Both sample constructors accept
 * them, and the state at the second sample epoch is sidereon-core's. */
static int test_clock_overflowing_microseconds(void) {
    enum { SAMPLE_COUNT = 12 };
    SidereonPreciseEphemerisSample samples[SAMPLE_COUNT];
    for (int i = 0; i < SAMPLE_COUNT; i++) {
        samples[i] = (SidereonPreciseEphemerisSample){
            .sat = { .bytes = "G01" },
            .time_scale = SIDEREON_TIME_SCALE_GPST,
            .epoch_j2000_s = 900.0 * i,
            .position_ecef_m = {20200000.0 + 1000.0 * i, 14000000.0, 21000000.0},
            .has_clock_s = true,
            .clock_s = i == 0 ? DBL_MAX : 5.0e-6,
        };
    }

    SidereonPreciseEphemerisSamples *source = NULL;
    if (sidereon_precise_ephemeris_samples_from_samples(samples, SAMPLE_COUNT, &source) !=
            SIDEREON_STATUS_OK ||
        source == NULL) {
        return fail("precise samples: DBL_MAX clock refused", 1);
    }
    SidereonPreciseEphemerisInterpolant *interpolant = NULL;
    if (sidereon_precise_ephemeris_interpolant_from_samples(samples, SAMPLE_COUNT,
                                                            &interpolant) != SIDEREON_STATUS_OK ||
        interpolant == NULL) {
        sidereon_precise_ephemeris_samples_free(source);
        return fail("precise interpolant: DBL_MAX clock refused", 1);
    }

    const char *satellites[] = {"G01"};
    double position[2][3];
    double clock_s[2];
    bool has_clock[2];
    enum SidereonObservableStateElementStatus element_status[2];
    enum SidereonStatus result_status[2];
    enum SidereonStatus source_status =
        sidereon_precise_ephemeris_samples_observable_states_at_shared_j2000_s(
            source, satellites, 1, 900.0, position[0], &clock_s[0], &has_clock[0],
            &element_status[0], &result_status[0]);
    enum SidereonStatus interpolant_status =
        sidereon_precise_ephemeris_interpolant_observable_states_at_shared_j2000_s(
            interpolant, satellites, 1, 900.0, position[1], &clock_s[1], &has_clock[1],
            &element_status[1], &result_status[1]);
    sidereon_precise_ephemeris_interpolant_free(interpolant);
    sidereon_precise_ephemeris_samples_free(source);
    if (source_status != SIDEREON_STATUS_OK || interpolant_status != SIDEREON_STATUS_OK) {
        return fail("precise samples: state after a DBL_MAX clock", 1);
    }
    for (int k = 0; k < 2; k++) {
        if (result_status[k] != SIDEREON_STATUS_OK ||
            element_status[k] != W6_PS_US_OVERFLOW_ELEMENT_STATUS ||
            has_clock[k] != W6_PS_US_OVERFLOW_HAS_CLOCK || !isfinite(clock_s[k]) ||
            f64_to_bits(clock_s[k]) != W6_PS_US_OVERFLOW_CLOCK_BITS) {
            return fail("precise samples: clock at the second epoch after a DBL_MAX clock", 1);
        }
        for (int axis = 0; axis < 3; axis++) {
            if (f64_to_bits(position[k][axis]) != W6_PS_US_OVERFLOW_POSITION_BITS[axis]) {
                return fail("precise samples: position after a DBL_MAX clock", 1);
            }
        }
    }
    return 0;
}

static bool prediction_bit_identical(const SidereonRangePrediction *a,
                                     const SidereonRangePrediction *b) {
    if (f64_to_bits(a->geometric_range_m) != f64_to_bits(b->geometric_range_m)) {
        return false;
    }
    if (f64_to_bits(a->transmit_time_j2000_s) != f64_to_bits(b->transmit_time_j2000_s)) {
        return false;
    }
    if (a->has_sat_clock_s != b->has_sat_clock_s) {
        return false;
    }
    if (a->has_sat_clock_s && f64_to_bits(a->sat_clock_s) != f64_to_bits(b->sat_clock_s)) {
        return false;
    }
    for (int k = 0; k < 3; k++) {
        if (f64_to_bits(a->sat_pos_ecef_m[k]) != f64_to_bits(b->sat_pos_ecef_m[k])) {
            return false;
        }
    }
    return true;
}

/* The prediction for request i equals the pinned engine values bit for bit. */
static bool prediction_is(const SidereonRangePrediction *p, int i, const uint64_t *range,
                          const uint64_t *transmit, const bool *has_clock, const uint64_t *clock,
                          const uint64_t *sat_pos) {
    if (f64_to_bits(p->geometric_range_m) != range[i] ||
        f64_to_bits(p->transmit_time_j2000_s) != transmit[i] ||
        p->has_sat_clock_s != has_clock[i] || f64_to_bits(p->sat_clock_s) != clock[i]) {
        return false;
    }
    for (int k = 0; k < 3; k++) {
        if (f64_to_bits(p->sat_pos_ecef_m[k]) != sat_pos[i * 3 + k]) {
            return false;
        }
    }
    return true;
}

#define REQUEST_COUNT 3

int main(int argc, char **argv) {
    if (argc < 2) {
        fprintf(stderr, "usage: %s <grg_sp3>\n", argv[0]);
        return 2;
    }
    if (test_clock_after_missing_sample() != 0 || test_clock_overflowing_microseconds() != 0) {
        return 1;
    }
    const char *sp3_path = argv[1];

    size_t sp3_len = 0;
    uint8_t *sp3_bytes = read_file(sp3_path, &sp3_len);
    if (sp3_bytes == NULL) {
        fprintf(stderr, "FAIL: could not read SP3 fixture %s\n", sp3_path);
        return 1;
    }

    SidereonSp3 *sp3 = NULL;
    if (sidereon_sp3_load(sp3_bytes, sp3_len, &sp3) != SIDEREON_STATUS_OK) {
        free(sp3_bytes);
        return fail("sidereon_sp3_load", 1);
    }
    free(sp3_bytes);

    int rc = 1;
    SidereonPreciseEphemerisSample *samples = NULL;
    SidereonPreciseEphemerisSamples *source = NULL;

    /* (1) Extract the canonical samples: query the count, then fill. */
    size_t written = 0;
    size_t required = 0;
    if (sidereon_sp3_precise_ephemeris_samples(sp3, NULL, 0, &written, &required) !=
            SIDEREON_STATUS_OK ||
        written != 0) {
        rc = fail("precise samples: count query", 1);
        goto cleanup;
    }
    if (required != W6_PS_SAMPLE_COUNT) {
        rc = fail("precise samples: sample count", 1);
        goto cleanup;
    }
    samples = calloc(required, sizeof(*samples));
    if (samples == NULL) {
        rc = fail("precise samples: alloc", 1);
        goto cleanup;
    }
    if (sidereon_sp3_precise_ephemeris_samples(sp3, samples, required, &written, &required) !=
            SIDEREON_STATUS_OK ||
        written != required) {
        rc = fail("precise samples: fill", 1);
        goto cleanup;
    }

    /* (2) Rebuild a sample-backed source from the extracted samples. */
    if (sidereon_precise_ephemeris_samples_from_samples(samples, required, &source) !=
            SIDEREON_STATUS_OK ||
        source == NULL) {
        rc = fail("precise samples: from_samples", 1);
        goto cleanup;
    }

    /* Pick an interior sample so the satellite has coverage at and around its
     * epoch; predict at the node and at off-node epochs to exercise the
     * interpolation, not just the node values. */
    size_t mid = required / 2;
    const SidereonSatelliteToken target = samples[mid].sat;
    const char *sat_id = target.bytes;
    double t0 = samples[mid].epoch_j2000_s;
    if (strncmp(sat_id, W6_PS_MID_SAT, sizeof(samples[mid].sat.bytes)) != 0 ||
        f64_to_bits(t0) != W6_PS_MID_EPOCH_BITS) {
        rc = fail("precise samples: interior sample", 1);
        goto cleanup;
    }
    double t_rx[REQUEST_COUNT] = {t0 - 300.0, t0, t0 + 300.0};
    double receiver[3] = {4027894.0, 307046.0, 4919474.0};

    SidereonRangePredictionRequest requests[REQUEST_COUNT];
    for (int i = 0; i < REQUEST_COUNT; i++) {
        requests[i].sat_id = sat_id;
        requests[i].receiver_ecef_m[0] = receiver[0];
        requests[i].receiver_ecef_m[1] = receiver[1];
        requests[i].receiver_ecef_m[2] = receiver[2];
        requests[i].t_rx_j2000_s = t_rx[i];
    }

    SidereonRangePrediction from_sp3[REQUEST_COUNT];
    SidereonRangePrediction from_samples[REQUEST_COUNT];
    if (sidereon_sp3_predict_ranges(sp3, requests, REQUEST_COUNT, NULL, from_sp3) !=
        SIDEREON_STATUS_OK) {
        rc = fail("predict_ranges: SP3 source", 1);
        goto cleanup;
    }
    if (sidereon_precise_ephemeris_samples_predict_ranges(source, requests, REQUEST_COUNT, NULL,
                                                          from_samples) != SIDEREON_STATUS_OK) {
        rc = fail("predict_ranges: samples source", 1);
        goto cleanup;
    }
    for (int i = 0; i < REQUEST_COUNT; i++) {
        if (!prediction_is(&from_sp3[i], i, W6_PS_SP3_RANGE_BITS, W6_PS_SP3_TRANSMIT_BITS,
                           W6_PS_SP3_HAS_CLOCK, W6_PS_SP3_CLOCK_BITS, W6_PS_SP3_SAT_POS_BITS)) {
            rc = fail("predict_ranges: SP3 source value", 1);
            goto cleanup;
        }
        /* The source rebuilt from the copied-out samples reproduces the parsed
         * product's range, transmit time, clock and satellite position bit for
         * bit. */
        if (!prediction_bit_identical(&from_sp3[i], &from_samples[i])) {
            rc = fail("predict_ranges: samples source differs from the SP3 source", 1);
            goto cleanup;
        }
        if (!prediction_is(&from_samples[i], i, W6_PS_SAMPLES_RANGE_BITS,
                           W6_PS_SAMPLES_TRANSMIT_BITS, W6_PS_SAMPLES_HAS_CLOCK,
                           W6_PS_SAMPLES_CLOCK_BITS, W6_PS_SAMPLES_SAT_POS_BITS)) {
            rc = fail("predict_ranges: samples source value", 1);
            goto cleanup;
        }
    }

    /* (3) The one-call batch must be bit-identical to per-request length-1 calls
     * on the same source. */
    for (int i = 0; i < REQUEST_COUNT; i++) {
        SidereonRangePrediction single;
        if (sidereon_precise_ephemeris_samples_predict_ranges(source, &requests[i], 1, NULL,
                                                              &single) != SIDEREON_STATUS_OK) {
            rc = fail("predict_ranges: per-request call", 1);
            goto cleanup;
        }
        if (!prediction_bit_identical(&single, &from_samples[i])) {
            rc = fail("predict_ranges: batch != per-request", 1);
            goto cleanup;
        }
    }

    /* (4a) Validation error: sidereon-core refuses an empty set, which the
     * binding reports as InvalidArgument with no handle. */
    if (!W6_PS_EMPTY_REFUSED || !W6_PS_LONE_REFUSED) {
        rc = fail("validation: sidereon-core accepts an empty or single-sample set", 1);
        goto cleanup;
    }
    SidereonPreciseEphemerisSamples *empty_handle = (SidereonPreciseEphemerisSamples *)0x1;
    if (sidereon_precise_ephemeris_samples_from_samples(NULL, 0, &empty_handle) !=
            SIDEREON_STATUS_INVALID_ARGUMENT ||
        empty_handle != NULL) {
        rc = fail("validation: empty sample set not rejected", 1);
        goto cleanup;
    }

    /* (4b) The input has no satellite with two samples. */
    SidereonPreciseEphemerisSample lone = samples[mid];
    lone.clock_event = false;
    SidereonPreciseEphemerisSamples *lone_handle = (SidereonPreciseEphemerisSamples *)0x1;
    if (sidereon_precise_ephemeris_samples_from_samples(&lone, 1, &lone_handle) !=
            SIDEREON_STATUS_INVALID_ARGUMENT ||
        lone_handle != NULL) {
        rc = fail("validation: one-record input accepted", 1);
        goto cleanup;
    }

    /* (4c) Validation error: an absurd epoch (finite but far outside the i64
     * whole-second range) must be rejected with InvalidArgument, not silently
     * clamped by a saturating cast. Two samples so only the epoch is at fault. */
    SidereonPreciseEphemerisSample absurd[2] = {samples[mid], samples[mid]};
    absurd[0].epoch_j2000_s = 1.0e300;
    absurd[1].epoch_j2000_s = 1.0e300 + 900.0;
    SidereonPreciseEphemerisSamples *absurd_handle = (SidereonPreciseEphemerisSamples *)0x1;
    if (sidereon_precise_ephemeris_samples_from_samples(absurd, 2, &absurd_handle) !=
            SIDEREON_STATUS_INVALID_ARGUMENT ||
        absurd_handle != NULL) {
        rc = fail("validation: out-of-range epoch not rejected", 1);
        goto cleanup;
    }

    const SidereonSatelliteToken sparse = samples[1].sat;
    if (strcmp(sparse.bytes, sat_id) == 0) {
        rc = fail("sparse satellite must differ from the prediction target", 1);
        goto cleanup;
    }
    size_t retained = 0;
    bool have_sparse = false;
    for (size_t i = 0; i < required; i++) {
        if (strcmp(samples[i].sat.bytes, sparse.bytes) == 0) {
            if (have_sparse) {
                continue;
            }
            have_sparse = true;
        }
        samples[retained++] = samples[i];
    }
    sidereon_precise_ephemeris_samples_free(source);
    source = NULL;
    SidereonRangePrediction sparse_prediction;
    if (sidereon_precise_ephemeris_samples_from_samples(samples, retained, &source) !=
            SIDEREON_STATUS_OK ||
        sidereon_precise_ephemeris_samples_predict_ranges(source, requests, 1, NULL,
                                                          &sparse_prediction) != SIDEREON_STATUS_OK ||
        !prediction_bit_identical(&sparse_prediction, &from_samples[0])) {
        rc = fail("predict_ranges: source with a single-record satellite", 1);
        goto cleanup;
    }

    printf("precise_samples_smoke: OK (%zu samples, %d requests)\n", required, REQUEST_COUNT);
    rc = 0;

cleanup:
    sidereon_precise_ephemeris_samples_free(source);
    free(samples);
    sidereon_sp3_free(sp3);
    return rc;
}
