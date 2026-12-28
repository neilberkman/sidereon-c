/* C11 smoke test for BeiDou-3 CNAV-1/2/3 and NavIC L1 modern RINEX NAV C ABI. */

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
    fprintf(stderr, "rinex_nav_modern_smoke FAIL: %s (last_error=%s)\n", msg, err);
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
    uint8_t *buf = (uint8_t *)malloc((size_t)sz + 1);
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
    buf[got] = 0;
    *out_len = got;
    return buf;
}

static void check_engine_error(
    SidereonEngineErrorFamily expected_family,
    const char *expected_substring,
    const char *what
) {
    SidereonEngineErrorInfo info;
    memset(&info, 0, sizeof(info));
    check_ok(sidereon_last_engine_error_info(&info), what);
    if (info.family != expected_family) {
        fprintf(stderr, "%s: expected family %d, got %d\n", what, (int)expected_family, (int)info.family);
        exit(1);
    }
    char *payload = (char *)malloc(info.payload_len + 1);
    if (!payload) {
        exit(1);
    }
    size_t written = 0;
    size_t required = 0;
    check_ok(
        sidereon_last_engine_error_payload(
            (uint8_t *)payload, info.payload_len, &written, &required
        ),
        what
    );
    payload[written] = '\0';
    if (strstr(payload, expected_substring) == NULL) {
        fprintf(stderr, "%s: payload missing '%s': %s\n", what, expected_substring, payload);
        free(payload);
        exit(1);
    }
    free(payload);
}

/* Keeps the records of the satellite system whose letter user_data points to. */
static int32_t keep_system(void *user_data, const SidereonBroadcastRecord *record,
                           bool *out_keep) {
    *out_keep = record->sat_id.bytes[0] == *(const char *)user_data;
    return 0;
}

/* A whole file comes back byte for byte, and a new file is made of its entries, an
 * SBAS record and a header of its own. */
static void whole_file(const uint8_t *data, size_t len) {
    SidereonRinexNavFile *file = NULL;
    check_ok(sidereon_rinex_nav_file_parse(data, len, &file), "nav_file_parse");
    size_t written = 0, required = 0;
    check_ok(sidereon_rinex_nav_file_encode(file, NULL, 0, &written, &required), "encode size");
    if (required != len) {
        fail("a file that is not changed keeps its size");
    }
    uint8_t *text = (uint8_t *)malloc(required);
    if (text == NULL) {
        fail("malloc");
    }
    check_ok(sidereon_rinex_nav_file_encode(file, text, required, &written, &required), "encode");
    if (written != len || memcmp(text, data, len) != 0) {
        fail("a file that is not changed comes back byte for byte");
    }
    free(text);

    size_t count = 0, modern = 0, header_departures = 0, departures = 0;
    check_ok(sidereon_rinex_nav_file_entry_count(file, &count), "entry_count");
    check_ok(sidereon_rinex_nav_file_departure_count(file, &header_departures, &departures),
             "departure_count");
    SidereonRinexNavFile *built = NULL;
    check_ok(sidereon_rinex_nav_file_new(4, 2, &built), "nav_file_new");
    for (size_t i = 0; i < count; i++) {
        SidereonRinexNavEntry entry;
        check_ok(sidereon_rinex_nav_file_entry(file, i, &entry), "entry");
        if (entry.item == SIDEREON_RINEX_NAV_ITEM_MODERN_RECORD) {
            SidereonModernBroadcastRecord record;
            check_ok(sidereon_rinex_nav_file_modern_record(file, i, &record), "modern_record");
            check_ok(sidereon_rinex_nav_file_push_modern_record(built, &record), "push modern");
            modern++;
        }
    }
    if (count == 0 || modern != count || departures != 0) {
        fail("the station file holds BeiDou CNAV records alone");
    }

    SidereonSbasRecord sbas;
    memset(&sbas, 0, sizeof(sbas));
    memcpy(sbas.sat_id.bytes, "S20", 3);
    sbas.epoch.year = 2026;
    sbas.epoch.month = 6;
    sbas.epoch.day = 29;
    sbas.pos_m[0] = -24000000.0;
    sbas.pos_m[1] = 34500000.0;
    sbas.vel_m_s[2] = 0.5;
    check_ok(sidereon_rinex_nav_file_push_sbas_record(built, &sbas), "push sbas");
    SidereonRinexNavHeader header;
    check_ok(sidereon_rinex_nav_file_header(built, &header), "header");
    header.leap_seconds.present = true;
    header.leap_seconds.current = 18;
    check_ok(sidereon_rinex_nav_file_set_header(built, &header), "set_header");
    check_ok(sidereon_rinex_nav_file_set_program(built, "maker", "agency", ""), "set_program");
    const char *comments[2] = {"first", "second"};
    check_ok(sidereon_rinex_nav_file_set_header_texts(
                 built, SIDEREON_RINEX_NAV_HEADER_TEXT_COMMENT, comments, 2),
             "set comments");
    check_ok(sidereon_rinex_nav_file_encode(built, NULL, 0, &written, &required), "built size");
    text = (uint8_t *)malloc(required);
    if (text == NULL) {
        fail("malloc");
    }
    check_ok(sidereon_rinex_nav_file_encode(built, text, required, &written, &required), "built");

    SidereonBroadcastEphemeris *product = NULL;
    check_ok(sidereon_broadcast_ephemeris_parse_nav(text, written, &product), "parse built");
    size_t sbas_count = 0;
    check_ok(sidereon_broadcast_ephemeris_sbas_record_count(product, &sbas_count), "sbas count");
    SidereonSbasRecord read;
    check_ok(sidereon_broadcast_ephemeris_sbas_records(product, &read, 1, &written, &required),
             "sbas records");
    double position[3], clock = 1.0;
    check_ok(sidereon_broadcast_sbas_record_position_clock(&read, 835963210.0, position, &clock),
             "sbas position");
    /* 2026-06-29 00:00:00 is 835963200 s after J2000. */
    if (sbas_count != 1 || position[0] != -24000000.0 || fabs(position[2] - 5.0) > 1e-9 ||
        clock != 0.0) {
        fail("the SBAS record of the built file");
    }
    char system = 'G';
    check_ok(sidereon_broadcast_ephemeris_retain(product, keep_system, &system), "retain");
    if (sidereon_broadcast_ephemeris_retain(product, NULL, NULL) != SIDEREON_STATUS_NULL_POINTER) {
        fail("a filter is required");
    }
    sidereon_broadcast_ephemeris_free(product);
    free(text);
    sidereon_rinex_nav_file_free(built);
    sidereon_rinex_nav_file_free(file);
}

int main(int argc, char **argv) {
    if (argc != 4) {
        fprintf(stderr, "usage: %s <beidou.rnx> <navic.rnx> <station.rnx>\n", argv[0]);
        return 2;
    }

    size_t beidou_len = 0, navic_len = 0, station_len = 0;
    uint8_t *beidou_buf = read_file_all(argv[1], &beidou_len);
    uint8_t *navic_buf = read_file_all(argv[2], &navic_len);
    uint8_t *station_buf = read_file_all(argv[3], &station_len);

    /* 1. Enum helpers. */
    bool found = false;
    uint32_t msg = 0;
    check_ok(
        sidereon_modern_nav_message_from_rinex(SIDEREON_GNSS_SYSTEM_BEI_DOU, "CNV1", &found, &msg),
        "from_rinex CNV1"
    );
    if (!found || msg != SIDEREON_MODERN_NAV_MESSAGE_BEIDOU_CNAV1) {
        fail("CNV1 decode mismatch");
    }
    uint8_t tok[8];
    size_t written = 0, required = 0;
    check_ok(
        sidereon_modern_nav_message_rinex_token(msg, tok, sizeof(tok), &written, &required),
        "rinex_token CNV1"
    );
    if (written != 4 || memcmp(tok, "CNV1", 4) != 0) {
        fail("CNV1 token text mismatch");
    }

    uint8_t sat_type = 0;
    check_ok(sidereon_beidou_satellite_type_from_code(3, &found, &sat_type), "from_code MEO");
    if (!found || sat_type != SIDEREON_BEIDOU_SATELLITE_TYPE_MEO) {
        fail("MEO code mismatch");
    }
    double ref_axis = 0.0;
    check_ok(sidereon_beidou_satellite_type_reference_axis_m(sat_type, &ref_axis), "ref_axis MEO");
    if (ref_axis != 27906100.0) {
        fail("MEO reference axis mismatch");
    }

    /* 2. Parse RINEX 4 modern records from beidou.rnx and navic.rnx. */
    SidereonRinexNavModernRecords *bds_list = NULL;
    check_ok(
        sidereon_parse_rinex_nav_modern_records(beidou_buf, beidou_len, &bds_list),
        "parse beidou.rnx modern records"
    );
    size_t bds_count = 0;
    check_ok(sidereon_rinex_nav_modern_records_count(bds_list, &bds_count), "beidou modern count");
    if (bds_count != 6) {
        fail("expected 6 modern records in beidou.rnx");
    }

    SidereonModernBroadcastRecord c19_cnv1;
    check_ok(sidereon_rinex_nav_modern_records_item(bds_list, 0, &c19_cnv1), "beidou item 0");
    if (c19_cnv1.message != SIDEREON_MODERN_NAV_MESSAGE_BEIDOU_CNAV1 ||
        c19_cnv1.parameters_kind != SIDEREON_MODERN_NAV_PARAMETERS_KIND_BEIDOU) {
        fail("item 0 message/parameters mismatch");
    }

    bool usable = false;
    check_ok(sidereon_modern_broadcast_record_is_usable(&c19_cnv1, &usable), "c19 is_usable");
    if (!usable) {
        fail("expected C19 CNV1 usable");
    }

    /* Evaluate orbit + clock + velocity. */
    SidereonModernBroadcastEvaluation eval;
    check_ok(
        sidereon_modern_broadcast_record_evaluate(&c19_cnv1, 900.0, 900.0, &eval),
        "c19 evaluate"
    );
    if (!isfinite(eval.state.orbit.x_m) || !isfinite(eval.velocity_m_s[0])) {
        fail("non-finite evaluation output");
    }

    /* Round-trip one frame through to_rinex + from_rinex and a full RINEX 4.02 file. */
    check_ok(
        sidereon_modern_broadcast_record_to_rinex(&c19_cnv1, NULL, 0, &written, &required),
        "to_rinex size query"
    );
    uint8_t *frame_buf = (uint8_t *)malloc(required);
    check_ok(
        sidereon_modern_broadcast_record_to_rinex(&c19_cnv1, frame_buf, required, &written, &required),
        "to_rinex write"
    );
    SidereonModernBroadcastRecord reparsed;
    check_ok(
        sidereon_modern_broadcast_record_from_rinex(frame_buf, written, &reparsed),
        "from_rinex roundtrip"
    );
    if (reparsed.beidou.tgd_b1cp_s != c19_cnv1.beidou.tgd_b1cp_s) {
        fail("from_rinex roundtrip lost tgd_b1cp_s");
    }
    free(frame_buf);

    /* Code delays and missing-delay error on CNV1. */
    double b1cd_delay = 0.0;
    check_ok(
        sidereon_modern_broadcast_record_beidou_code_delay_s(
            &c19_cnv1, SIDEREON_BEIDOU_SPP_SIGNAL_B1C_DATA, &b1cd_delay
        ),
        "c19 B1C data delay"
    );
    if (!isfinite(b1cd_delay)) {
        fail("non-finite B1C data delay");
    }
    double missing_delay = 0.0;
    if (sidereon_modern_broadcast_record_beidou_code_delay_s(
            &c19_cnv1, SIDEREON_BEIDOU_SPP_SIGNAL_B2A_DATA, &missing_delay
        ) != SIDEREON_STATUS_INVALID_ARGUMENT) {
        fail("expected missing B2aData delay on CNV1");
    }
    check_engine_error(
        SIDEREON_ENGINE_ERROR_FAMILY_RINEX_NAV,
        "missing_broadcast_group_delay",
        "c19 missing B2aData delay"
    );

    /* Parse NavIC L1 and check L1/L5 delays + full RINEX 4.02 encode. */
    SidereonRinexNavModernRecords *navic_list = NULL;
    check_ok(
        sidereon_parse_rinex_nav_modern_records(navic_buf, navic_len, &navic_list),
        "parse navic.rnx"
    );
    SidereonModernBroadcastRecord i10_l1nv;
    check_ok(sidereon_rinex_nav_modern_records_item(navic_list, 0, &i10_l1nv), "navic item 0");
    double navic_l1_data = 0.0, navic_l5 = 0.0;
    check_ok(
        sidereon_modern_broadcast_record_navic_l1_code_delay_s(&i10_l1nv, true, &navic_l1_data),
        "navic L1 data delay"
    );
    check_ok(
        sidereon_modern_broadcast_record_navic_l5_code_delay_s(&i10_l1nv, &navic_l5),
        "navic L5 delay"
    );
    if (!isfinite(navic_l1_data) || !isfinite(navic_l5)) {
        fail("non-finite NavIC delays");
    }

    SidereonModernBroadcastRecord combined[2] = {c19_cnv1, i10_l1nv};
    check_ok(
        sidereon_encode_rinex_nav_v4_modern(combined, 2, NULL, 0, &written, &required),
        "encode_rinex_nav_v4_modern size"
    );
    uint8_t *v4_buf = (uint8_t *)malloc(required);
    check_ok(
        sidereon_encode_rinex_nav_v4_modern(combined, 2, v4_buf, required, &written, &required),
        "encode_rinex_nav_v4_modern write"
    );
    free(v4_buf);

    /* 3. Broadcast store preference, extend_modern_records, selection, and missing-delay error. */
    SidereonBroadcastEphemeris *store = NULL;
    check_ok(
        sidereon_broadcast_ephemeris_parse_nav(beidou_buf, beidou_len, &store),
        "parse beidou.rnx into broadcast store"
    );
    check_ok(
        sidereon_broadcast_ephemeris_extend_modern_records(store, &i10_l1nv, 1),
        "extend_modern_records with I10"
    );
    size_t modern_count = 0;
    check_ok(
        sidereon_broadcast_ephemeris_modern_record_count(store, &modern_count),
        "modern_record_count"
    );
    if (modern_count != 7) {
        fail("expected 7 modern records after extend");
    }
    check_ok(
        sidereon_broadcast_ephemeris_set_nav_message_preference(
            store, SIDEREON_NAV_MESSAGE_PREFERENCE_PREFER_MODERN
        ),
        "set PreferModern"
    );
    SidereonModernBroadcastRecord selected;
    bool present = false;
    check_ok(
        sidereon_broadcast_ephemeris_select_modern_by_issue_at(
            store, "I10", SIDEREON_MODERN_NAV_MESSAGE_NAVIC_L1, 7, 820756814.0 + 300.0,
            &selected, &present
        ),
        "select I10 by issue 7"
    );
    if (!present) {
        fail("expected I10 issue 7 selected");
    }

    /* 4. Positioning with station.rnx: B1cData succeeds; B2aData fails with typed MissingGroupDelay. */
    SidereonBroadcastEphemeris *station = NULL;
    check_ok(
        sidereon_broadcast_ephemeris_parse_nav(station_buf, station_len, &station),
        "parse station.rnx"
    );
    check_ok(
        sidereon_broadcast_ephemeris_set_nav_message_preference(
            station, SIDEREON_NAV_MESSAGE_PREFERENCE_PREFER_MODERN
        ),
        "station PreferModern"
    );
    SidereonBroadcastOptionsV1 opts = sidereon_broadcast_options_v1_default();
    opts.beidou_first = SIDEREON_BEIDOU_SPP_SIGNAL_B2A_DATA;
    opts.beidou_second = SIDEREON_BEIDOU_SPP_SIGNAL_B3I;
    check_ok(sidereon_broadcast_ephemeris_set_options_v1(station, &opts), "station set B2aData");

    double rx[3] = {4359417.8, 2874117.0, 3650778.3};
    SidereonPredictedObservables pred;
    if (sidereon_broadcast_observables(station, "C19", rx, 820756800.0, NULL, &pred) !=
        SIDEREON_STATUS_INVALID_ARGUMENT) {
        fail("expected missing delay error on station.rnx with B2aData");
    }
    check_engine_error(
        SIDEREON_ENGINE_ERROR_FAMILY_OBSERVABLES,
        "missing_broadcast_group_delay",
        "station observables missing B2aData delay"
    );

    sidereon_broadcast_ephemeris_free(station);
    sidereon_broadcast_ephemeris_free(store);
    sidereon_rinex_nav_modern_records_free(navic_list);
    sidereon_rinex_nav_modern_records_free(bds_list);
    whole_file(station_buf, station_len);

    free(station_buf);
    free(navic_buf);
    free(beidou_buf);

    printf("rinex_nav_modern_smoke: ok\n");
    return 0;
}
