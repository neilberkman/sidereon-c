/* C11 smoke test for SPK segment types 1, 5, 8, 9, 12-15, 17-19 in LE & BE DAFs. */

#include <math.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "sidereon.h"

static void fail(const char *msg) {
    char err[512];
    sidereon_last_error_message(err, sizeof(err));
    fprintf(stderr, "spk_segment_types_smoke FAIL: %s (last_error=%s)\n", msg, err);
    exit(1);
}

static void check_ok(SidereonStatus st, const char *what) {
    if (st != SIDEREON_STATUS_OK) {
        fail(what);
    }
}

static uint8_t *read_file_all(const char *path, size_t *out_len) {
    FILE *fp = fopen(path, "rb");
    if (!fp) {
        fprintf(stderr, "failed to open fixture: %s\n", path);
        exit(1);
    }
    if (fseek(fp, 0, SEEK_END) != 0) {
        fclose(fp);
        exit(1);
    }
    long sz = ftell(fp);
    if (sz < 0) {
        fclose(fp);
        exit(1);
    }
    rewind(fp);
    uint8_t *buf = (uint8_t *)malloc((size_t)sz);
    if (!buf) {
        fclose(fp);
        exit(1);
    }
    size_t got = fread(buf, 1, (size_t)sz, fp);
    fclose(fp);
    if (got != (size_t)sz) {
        free(buf);
        exit(1);
    }
    *out_len = got;
    return buf;
}

static void assert_states_identical(const SidereonSpkState *a, const SidereonSpkState *b, const char *what) {
    if (a->target != b->target || a->center != b->center || a->frame != b->frame) {
        fail(what);
    }
    if (memcmp(a->position_km, b->position_km, sizeof(a->position_km)) != 0 ||
        memcmp(a->velocity_km_s, b->velocity_km_s, sizeof(a->velocity_km_s)) != 0) {
        fail(what);
    }
}

int main(int argc, char **argv) {
    if (argc != 4) {
        fprintf(stderr, "usage: %s <galileo_type1.bsp> <segment_types.bsp> <segment_types_big.bsp>\n", argv[0]);
        return 2;
    }

    size_t gal_len = 0, le_len = 0, be_len = 0;
    uint8_t *gal_buf = read_file_all(argv[1], &gal_len);
    uint8_t *le_buf = read_file_all(argv[2], &le_len);
    uint8_t *be_buf = read_file_all(argv[3], &be_len);

    SidereonSpk *gal = NULL, *le = NULL, *be = NULL;
    check_ok(sidereon_spk_load(gal_buf, gal_len, &gal), "load galileo_type1.bsp");
    check_ok(sidereon_spk_load(le_buf, le_len, &le), "load segment_types.bsp");
    check_ok(sidereon_spk_load(be_buf, be_len, &be), "load segment_types_big.bsp");

    /* Galileo Type 1 real kernel (target -344 wrt Jupiter barycenter 5, native frame 11 -> J2000 1). */
    SidereonSpkState gal_native, gal_j2000;
    check_ok(sidereon_spk_state(gal, -344, 5, -134918150.0, &gal_native), "galileo native state");
    if (gal_native.frame != 11 || !isfinite(gal_native.position_km[0])) {
        fail("galileo native frame/position");
    }
    check_ok(sidereon_spk_state_in_frame(gal, -344, 5, -134918150.0, 1, &gal_j2000), "galileo J2000 state");
    if (gal_j2000.frame != 1 || !isfinite(gal_j2000.position_km[0])) {
        fail("galileo J2000 frame/position");
    }

    /* One sample target from every new SPK family (types 1, 5, 8, 9, 12, 13, 14, 15, 17, 18, 19). */
    const struct {
        int32_t target;
        int32_t center;
        double et;
        const char *label;
    } cases[] = {
        {71000, 0, 79.0, "type 1"},
        {71003, 0, -1720.0, "type 5"},
        {71006, 0, 80.0, "type 8"},
        {71009, 0, 80.0, "type 9"},
        {71012, 0, 80.0, "type 12"},
        {71015, 0, 80.0, "type 13"},
        {71018, 0, 80.0, "type 14"},
        {71024, 0, -21500.0, "type 15"},
        {71021, 0, 75.0, "type 17"},
        {71030, 0, 80.0, "type 18 subtype 0"},
        {71033, 0, 80.0, "type 18 subtype 1"},
        {71036, 0, 80.0, "type 19 subtype 0"},
        {71037, 0, 80.0, "type 19 subtype 1"},
        {71038, 0, 80.0, "type 19 subtype 2"},
        {71041, 71040, 80.0, "chained type 9 wrt type 8"},
    };
    size_t n_cases = sizeof(cases) / sizeof(cases[0]);
    for (size_t i = 0; i < n_cases; ++i) {
        SidereonSpkState s_le, s_be;
        check_ok(
            sidereon_spk_state_in_frame(le, cases[i].target, cases[i].center, cases[i].et, 1, &s_le),
            cases[i].label
        );
        check_ok(
            sidereon_spk_state_in_frame(be, cases[i].target, cases[i].center, cases[i].et, 1, &s_be),
            cases[i].label
        );
        assert_states_identical(&s_le, &s_be, cases[i].label);
    }

    /* Unknown frame (100001) returns SIDEREON_STATUS_SOLVE with non_inertial_frame_rotation. */
    SidereonSpkState bad_state;
    if (sidereon_spk_state_in_frame(gal, -344, 5, -134918150.0, 100001, &bad_state) !=
        SIDEREON_STATUS_SOLVE) {
        fail("expected SIDEREON_STATUS_SOLVE for unknown frame 100001");
    }
    SidereonEngineErrorInfo info;
    memset(&info, 0, sizeof(info));
    check_ok(sidereon_last_engine_error_info(&info), "unknown frame error info");
    if (info.family != SIDEREON_ENGINE_ERROR_FAMILY_SPK || info.payload_len == 0) {
        fail("expected SPK engine error family");
    }
    char *payload = (char *)malloc(info.payload_len + 1);
    size_t written = 0, required = 0;
    check_ok(
        sidereon_last_engine_error_payload((uint8_t *)payload, info.payload_len, &written, &required),
        "unknown frame error payload"
    );
    payload[written] = '\0';
    if (strstr(payload, "non_inertial_frame_rotation") == NULL ||
        strstr(payload, "100001") == NULL) {
        fprintf(stderr, "unexpected SPK error payload: %s\n", payload);
        free(payload);
        exit(1);
    }
    free(payload);

    sidereon_spk_free(be);
    sidereon_spk_free(le);
    sidereon_spk_free(gal);
    free(be_buf);
    free(le_buf);
    free(gal_buf);

    printf("spk_segment_types_smoke: ok\n");
    return 0;
}
