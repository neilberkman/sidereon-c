#include <math.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "sidereon.h"

#define CHECK(cond)                                                            \
    do {                                                                       \
        if (!(cond)) {                                                         \
            fprintf(stderr, "FAIL %s:%d: %s\n", __FILE__, __LINE__, #cond);    \
            return 1;                                                          \
        }                                                                      \
    } while (0)

#define CHECK_OK(expr)                                                         \
    do {                                                                       \
        SidereonStatus _st = (expr);                                           \
        if (_st != SIDEREON_STATUS_OK) {                                       \
            char _msg[512];                                                    \
            sidereon_last_error_message(_msg, sizeof(_msg));                   \
            fprintf(stderr, "FAIL %s:%d: %s -> %d (%s)\n", __FILE__, __LINE__, \
                    #expr, (int)_st, _msg);                                    \
            return 1;                                                          \
        }                                                                      \
    } while (0)

static uint8_t *read_all(const char *path, size_t *out_len) {
    FILE *f = fopen(path, "rb");
    if (!f) {
        fprintf(stderr, "could not open fixture: %s\n", path);
        return NULL;
    }
    if (fseek(f, 0, SEEK_END) != 0) {
        fclose(f);
        return NULL;
    }
    long sz = ftell(f);
    if (sz < 0) {
        fclose(f);
        return NULL;
    }
    rewind(f);
    uint8_t *buf = (uint8_t *)malloc((size_t)sz + 1);
    if (!buf) {
        fclose(f);
        return NULL;
    }
    size_t got = fread(buf, 1, (size_t)sz, f);
    fclose(f);
    if (got != (size_t)sz) {
        free(buf);
        return NULL;
    }
    buf[sz] = 0;
    *out_len = (size_t)sz;
    return buf;
}

int main(int argc, char **argv) {
    if (argc != 5) {
        fprintf(stderr, "usage: %s <sp3> <nav> <ionex> <dted_tile>\n", argv[0]);
        return 2;
    }
    const char *sp3_path = argv[1];
    const char *nav_path = argv[2];
    const char *ionex_path = argv[3];
    const char *dted_tile_path = argv[4];

    /* 1. Exact pass times, look angles at instants, UTC epoch conversion, and epoch delays */
    {
        const char *l1 = "1 25544U 98067A   18184.30969102  .00001641  00000-0  32119-4 0  9994";
        const char *l2 = "2 25544  51.6414 295.8524 0003435 262.6267 204.2868 15.54005638121106";
        SidereonTle *tle = NULL;
        CHECK_OK(sidereon_tle_load(l1, l2, SIDEREON_TLE_OPS_MODE_IMPROVED, &tle));

        SidereonGroundStation station = {
            .latitude_deg = 37.7749,
            .longitude_deg = -122.4194,
            .altitude_m = 20.0,
        };
        const int64_t start_us = 1530619200LL * 1000000LL; /* 2018-07-03T12:00:00Z */
        const int64_t end_us = start_us + 86400LL * 1000000LL;

        SidereonExactPassList *exact_list = NULL;
        CHECK_OK(sidereon_tle_find_exact_passes(tle, &station, start_us, end_us, NULL, &exact_list));
        size_t count = 0;
        CHECK_OK(sidereon_exact_pass_list_count(exact_list, &count));
        CHECK(count > 0);

        SidereonExactSatellitePass *passes =
            (SidereonExactSatellitePass *)calloc(count, sizeof(SidereonExactSatellitePass));
        SidereonSatellitePass *utc_passes =
            (SidereonSatellitePass *)calloc(count, sizeof(SidereonSatellitePass));
        CHECK(passes != NULL && utc_passes != NULL);
        size_t written = 0, required = 0;
        CHECK_OK(sidereon_exact_pass_list_values(exact_list, passes, count, &written, &required));
        CHECK(written == count && required == count);
        CHECK_OK(sidereon_exact_pass_list_to_utc_passes(
            exact_list, utc_passes, count, &written, &required));
        CHECK(written == count && required == count);

        SidereonLookAngle look = {0};
        CHECK_OK(sidereon_tle_look_angle_at_instant(tle, &station, &passes[0].culmination, &look));
        CHECK(isfinite(look.elevation_deg) && look.elevation_deg > 0.0);

        SidereonRtklibEpoch rtk_epoch = {0};
        CHECK_OK(sidereon_pass_instant_to_utc_epoch(&passes[0].culmination, &rtk_epoch));
        CHECK(isfinite(rtk_epoch.fraction_s) && rtk_epoch.fraction_s >= 0.0 &&
              rtk_epoch.fraction_s <= 1.0);

        SidereonGeodetic rx = {
            .lat_rad = 37.7749 * 3.141592653589793 / 180.0,
            .lon_rad = -122.4194 * 3.141592653589793 / 180.0,
            .height_m = 20.0,
        };
        SidereonMet met = {
            .pressure_hpa = 1013.25,
            .temperature_k = 288.15,
            .relative_humidity = 0.5,
        };
        SidereonTropoMappingOptionsV1 map_opts;
        CHECK_OK(sidereon_tropo_mapping_options_v1_init(&map_opts));
        SidereonMappingFactors factors = {0};
        CHECK_OK(sidereon_tropo_mapping_factors_at_rtklib_epoch(
            0.5, rx, rtk_epoch, &map_opts, &factors));
        CHECK(isfinite(factors.dry) && factors.dry > 1.0);
        double slant_tropo = 0.0;
        CHECK_OK(sidereon_tropo_slant_delay_at_rtklib_epoch(0.5, rx, &met, rtk_epoch, &slant_tropo));
        CHECK(isfinite(slant_tropo) && slant_tropo > 0.0);

        size_t ix_len = 0;
        uint8_t *ix_bytes = read_all(ionex_path, &ix_len);
        CHECK(ix_bytes != NULL);
        SidereonIonex *ionex = NULL;
        CHECK_OK(sidereon_ionex_parse(ix_bytes, ix_len, &ionex));
        free(ix_bytes);
        int64_t map_epochs[4] = {0};
        CHECK_OK(sidereon_ionex_map_epochs_j2000_s(ionex, map_epochs, 4, &written, &required));
        CHECK(written > 0);
        SidereonRtklibEpoch ix_epoch = {
            .whole_j2000_s = map_epochs[0] + 60,
            .fraction_s = 0.25,
        };
        SidereonGeodetic ix_rx = {.lat_rad = 0.0, .lon_rad = 0.0, .height_m = 0.0};
        double ix_delay = 0.0;
        SidereonIonexEpochError ix_err = {0};
        CHECK_OK(sidereon_ionex_slant_delay_at_rtklib_epoch(
            ionex, ix_rx, 0.7, 1.0, ix_epoch, 1575420000.0, &ix_delay, &ix_err));
        CHECK(isfinite(ix_delay) && ix_delay > 0.0);

        sidereon_ionex_free(ionex);
        free(passes);
        free(utc_passes);
        sidereon_exact_pass_list_free(exact_list);
        sidereon_tle_free(tle);
    }

    /* 2. Covariance frame: TEME -> GCRS rotation matrix and covariance rotation */
    {
        SidereonTimeScales ts = {0};
        CHECK_OK(sidereon_timescales_from_utc(2020, 7, 2, 17, 28, 42.0, &ts));
        double rot[9] = {0};
        CHECK_OK(sidereon_frame_teme_to_gcrs_matrix(&ts, rot));
        double diag0 = rot[0] * rot[0] + rot[3] * rot[3] + rot[6] * rot[6];
        CHECK(fabs(diag0 - 1.0) < 1e-12);

        double cov_teme[9] = {
            4.0, 0.2, -0.1,
            0.2, 9.0, 0.3,
            -0.1, 0.3, 1.5,
        };
        double cov_gcrs[9] = {0};
        CHECK_OK(sidereon_tca_teme_to_gcrs_position_covariance(
            cov_teme, ts.jd_whole, ts.ut1_fraction, cov_gcrs));
        double trace_in = cov_teme[0] + cov_teme[4] + cov_teme[8];
        double trace_out = cov_gcrs[0] + cov_gcrs[4] + cov_gcrs[8];
        CHECK(fabs(trace_in - trace_out) < 1e-11);
        CHECK(fabs(cov_gcrs[1] - cov_gcrs[3]) < 1e-12);
    }

    /* 3. Time formats: ISO 8601 / RFC 3339, GPS coord, split MJD, CCSDS CDS/CUC, TT split */
    {
        SidereonTimeScales tt_ts = {0};
        CHECK_OK(sidereon_timescales_from_tt_split(2459025.0, 0.125, &tt_ts));
        CHECK(isfinite(tt_ts.jd_ut1));

        const char *pacific = "2026-06-17T04:00:00-08:00";
        SidereonIso8601DateTime dt = {0};
        CHECK_OK(sidereon_iso8601_parse_datetime(
            (const uint8_t *)pacific, strlen(pacific), SIDEREON_TIME_SCALE_UTC, NULL, &dt));
        CHECK(dt.year == 2026 && dt.month == 6 && dt.day == 17 && dt.hour == 12);
        CHECK(dt.has_offset && dt.offset_minutes == -480);

        char iso_buf[64] = {0};
        size_t written = 0, required = 0;
        CHECK_OK(sidereon_instant_to_iso8601_full_precision(
            &dt.instant, (uint8_t *)iso_buf, sizeof(iso_buf) - 1, &written, &required));
        CHECK(written == required && strcmp(iso_buf, "2026-06-17T12:00:00Z") == 0);

        /* Offset on non-UTC scale reports Iso8601 family with exact position */
        SidereonClockEpoch bad_epoch = {0};
        CHECK(sidereon_instant_parse_iso8601(
                  (const uint8_t *)pacific, strlen(pacific), SIDEREON_TIME_SCALE_GPST, NULL,
                  &bad_epoch) == SIDEREON_STATUS_INVALID_ARGUMENT);
        SidereonEngineErrorInfo err_info = {0};
        CHECK_OK(sidereon_last_engine_error_info(&err_info));
        CHECK(err_info.family == SIDEREON_ENGINE_ERROR_FAMILY_ISO8601);

        /* GPS coord seconds/days and split MJD round-trip */
        SidereonGpsCoordSeconds coord = {0};
        CHECK_OK(sidereon_gps_coord_seconds_new(SIDEREON_TIME_SCALE_GPST, 1234567890LL, 0.25, &coord));
        SidereonClockEpoch gpst_epoch = {0};
        CHECK_OK(sidereon_instant_from_gps_coord_seconds_split(&coord, &gpst_epoch));
        SidereonGpsCoordDays days = {0};
        CHECK_OK(sidereon_instant_gps_coord_days(&gpst_epoch, &days));
        SidereonModifiedJulianDateSplit mjd = {0};
        CHECK_OK(sidereon_instant_mjd_split(&gpst_epoch, &mjd));
        CHECK(mjd.mjd_whole > (double)SIDEREON_GPS_EPOCH_MJD);

        /* CCSDS CDS & CUC round-trip */
        SidereonCcsdsCdsEpoch cds_ep = {.kind = SIDEREON_CCSDS_CDS_EPOCH_KIND_STANDARD1958,
                                        .agency_mjd = 0};
        SidereonCcsdsCdsTime cds = {0};
        CHECK_OK(sidereon_instant_to_ccsds_cds(
            &dt.instant, cds_ep, SIDEREON_CCSDS_CDS_DAY_WIDTH_BITS16,
            SIDEREON_CCSDS_CDS_SUBMILLIS_RESOLUTION_MICROSECONDS, &cds));
        uint8_t cds_wire[16] = {0};
        CHECK_OK(sidereon_ccsds_cds_encode(
            &cds, true, cds_wire, sizeof(cds_wire), &written, &required));
        CHECK(written == required && written > 0);
        SidereonCcsdsCdsTime cds_back = {0};
        CHECK_OK(sidereon_ccsds_cds_decode(cds_wire, written, NULL, &cds_back));
        CHECK(cds_back.days == cds.days && cds_back.millis_of_day == cds.millis_of_day);

        SidereonCcsdsCucEpoch cuc_ep = {
            .kind = SIDEREON_CCSDS_CUC_EPOCH_KIND_AGENCY,
            .agency_scale = SIDEREON_TIME_SCALE_GPST,
            .agency_epoch_mjd = SIDEREON_GPS_EPOCH_MJD,
        };
        SidereonCcsdsCucTime cuc = {0};
        CHECK_OK(sidereon_instant_to_ccsds_cuc(&gpst_epoch, cuc_ep, 4, 3, &cuc));
        uint8_t cuc_wire[16] = {0};
        CHECK_OK(sidereon_ccsds_cuc_encode(
            &cuc, true, cuc_wire, sizeof(cuc_wire), &written, &required));
        CHECK(written == required && written > 0);
        SidereonCcsdsCucDecodeOptionsV1 cuc_opts;
        CHECK_OK(sidereon_ccsds_cuc_decode_options_v1_default(&cuc_opts));
        cuc_opts.has_agency_epoch = true;
        cuc_opts.agency_scale = SIDEREON_TIME_SCALE_GPST;
        cuc_opts.agency_epoch_mjd = SIDEREON_GPS_EPOCH_MJD;
        SidereonCcsdsCucTime cuc_back = {0};
        CHECK_OK(sidereon_ccsds_cuc_decode(cuc_wire, written, &cuc_opts, &cuc_back));
        CHECK(cuc_back.coarse_seconds == cuc.coarse_seconds);
    }

    /* 4. Batch predictions with media + direct DTED terrain builder */
    {
        size_t sp3_len = 0;
        uint8_t *sp3_bytes = read_all(sp3_path, &sp3_len);
        CHECK(sp3_bytes != NULL);
        SidereonSp3 *sp3 = NULL;
        CHECK_OK(sidereon_sp3_load(sp3_bytes, sp3_len, &sp3));
        free(sp3_bytes);

        size_t nav_len = 0;
        uint8_t *nav_bytes = read_all(nav_path, &nav_len);
        CHECK(nav_bytes != NULL);
        SidereonBroadcastEphemeris *bcast = NULL;
        CHECK_OK(sidereon_broadcast_ephemeris_parse_nav(nav_bytes, nav_len, &bcast));
        free(nav_bytes);

        SidereonPredictRequest reqs[2] = {
            {.sat_id = "G01", .receiver_ecef_m = {6378137.0, 0.0, 0.0}, .t_rx_j2000_s = 646272000.0},
            {.sat_id = "G99", .receiver_ecef_m = {6378137.0, 0.0, 0.0}, .t_rx_j2000_s = 646272000.0},
        };
        SidereonMediaPredictOptionsV1 mopts;
        CHECK_OK(sidereon_media_predict_options_v1_init(&mopts));
        mopts.troposphere_enabled = true;
        mopts.ionosphere_kind = SIDEREON_OBSERVABLE_IONOSPHERE_KIND_BROADCAST_KLOBUCHAR;

        SidereonMediaPredictedObservables media_out[2];
        bool ok[2] = {false, false};
        CHECK_OK(sidereon_sp3_observables_batch_with_media(sp3, reqs, 2, &mopts, media_out, ok));
        CHECK(ok[0] && !ok[1]);
        CHECK(media_out[0].range_m > media_out[0].prediction.geometric_range_m);

        SidereonEphemerisSourceRef src_ref;
        CHECK_OK(sidereon_ephemeris_source_ref_sp3(sp3, &src_ref));
        SidereonMediaPredictedObservables poly_out[2];
        bool poly_ok[2] = {false, false};
        CHECK_OK(sidereon_ephemeris_source_observables_batch_with_media(
            &src_ref, reqs, 2, &mopts, poly_out, poly_ok));
        CHECK(poly_ok[0] && !poly_ok[1]);
        CHECK(poly_out[0].range_m == media_out[0].range_m);

        SidereonPredictRequest bc_reqs[2] = {
            {
                .sat_id = "G05",
                .receiver_ecef_m = {3582105.0, 532590.0, 5232754.0},
                .t_rx_j2000_s = 646315200.0,
            },
            {
                .sat_id = "G99",
                .receiver_ecef_m = {3582105.0, 532590.0, 5232754.0},
                .t_rx_j2000_s = 646315200.0,
            },
        };
        SidereonMediaPredictedObservables bc_out[2];
        bool bc_ok[2] = {false, false};
        CHECK_OK(sidereon_broadcast_observables_batch_with_media(
            bcast, bc_reqs, 2, &mopts, bc_out, bc_ok));
        CHECK(bc_ok[0] && !bc_ok[1] && bc_out[0].range_m > bc_out[0].prediction.geometric_range_m);

        /* Direct DTED tile list builder -> Verified MmapTerrain */
        SidereonDtedTileListEntry tile = {
            .tile_id = {.lat_index = 36, .lon_index = -106},
            .path = dted_tile_path,
        };
        SidereonMmapTerrain *terrain = NULL;
        CHECK_OK(sidereon_mmap_terrain_from_dted_tile_list(&tile, 1, &terrain));
        SidereonDigestProvenance prov = SIDEREON_DIGEST_PROVENANCE_ATTESTED;
        CHECK_OK(sidereon_mmap_terrain_digest_provenance(terrain, &prov));
        CHECK(prov == SIDEREON_DIGEST_PROVENANCE_VERIFIED);
        SidereonOrthometricHeightM height = {0};
        CHECK_OK(sidereon_mmap_terrain_height_m(terrain, -105.5, 36.5, &height));
        CHECK(isfinite(height.value_m));
        sidereon_mmap_terrain_free(terrain);

        /* 5. DGNSS duplicate base observations refusal ("G05" vs "G5") */
        double base_pos[3] = {3977619.2, 699426.7, 4912524.1};
        SidereonCodeObservation dup_base[2] = {
            {.sat_id = "G05", .pseudorange_m = 21000000.0},
            {.sat_id = "G5", .pseudorange_m = 21000100.0},
        };
        SidereonDgnssCorrections *corr = NULL;
        CHECK(sidereon_dgnss_pseudorange_corrections(
                  sp3, base_pos, dup_base, 2, 646272000.0, &corr) ==
              SIDEREON_STATUS_INVALID_ARGUMENT);
        CHECK(corr == NULL);
        SidereonEngineErrorInfo dgnss_info = {0};
        CHECK_OK(sidereon_last_engine_error_info(&dgnss_info));
        CHECK(dgnss_info.family == SIDEREON_ENGINE_ERROR_FAMILY_DGNSS);

        sidereon_broadcast_ephemeris_free(bcast);
        sidereon_sp3_free(sp3);
    }

    printf("exact_time_and_batch_smoke: ok\n");
    return 0;
}
