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
    if (argc != 11) {
        fprintf(
            stderr,
            "usage: %s <dted_dir> <gtx> <nodata_gtx> <sem> <jpl_erp> "
            "<finals2000a> <c04_20> <leaps_list> <nav> <ionex>\n",
            argv[0]);
        return 2;
    }
    const char *dted_dir = argv[1];
    const char *gtx_path = argv[2];
    const char *nodata_gtx_path = argv[3];
    const char *sem_path = argv[4];
    const char *regularized_erp_path = argv[5];
    const char *finals_path = argv[6];
    const char *c04_path = argv[7];
    const char *leaps_path = argv[8];
    const char *nav_path = argv[9];
    const char *ionex_path = argv[10];

    /* 1. terrain_horizon + HorizonMask error family */
    {
        SidereonDtedTerrain *dted = NULL;
        CHECK_OK(sidereon_dted_terrain_new(dted_dir, &dted));
        SidereonHorizonStation st = {
            .kind = SIDEREON_HORIZON_STATION_KIND_TERRAIN_SURFACE_DEG,
            .coordinates = {36.5, -105.5, 0.0},
        };
        SidereonHorizonMaskOptionsV1 opt = sidereon_horizon_mask_options_v1_default();
        opt.azimuth_step_deg = 90.0;
        opt.max_range_m = 1200.0;
        SidereonHorizonMask *mask = NULL;
        CHECK_OK(sidereon_terrain_horizon_from_dted(dted, st, &opt, &mask));
        size_t written = 0, required = 0;
        CHECK_OK(sidereon_horizon_mask_sectors(mask, NULL, 0, &written, &required));
        CHECK(required == 4);
        SidereonHorizonSector sectors[4];
        CHECK_OK(sidereon_horizon_mask_sectors(mask, sectors, 4, &written, &required));
        CHECK(written == 4);
        CHECK(sectors[0].status == SIDEREON_HORIZON_SECTOR_STATUS_KNOWN);
        SidereonHorizonVerdict verdict = SIDEREON_HORIZON_VERDICT_UNKNOWN;
        CHECK_OK(sidereon_horizon_mask_verdict(mask, 0.0, 1.4, 0, &verdict));
        CHECK(verdict == SIDEREON_HORIZON_VERDICT_CLEAR);
        sidereon_horizon_mask_free(mask);

        SidereonHorizonStation off = {
            .kind = SIDEREON_HORIZON_STATION_KIND_TERRAIN_SURFACE_DEG,
            .coordinates = {10.5, 10.5, 0.0},
        };
        CHECK(sidereon_terrain_horizon_from_dted(dted, off, &opt, &mask) ==
              SIDEREON_STATUS_INVALID_ARGUMENT);
        SidereonEngineErrorInfo info = {0};
        CHECK_OK(sidereon_last_engine_error_info(&info));
        CHECK(info.family == SIDEREON_ENGINE_ERROR_FAMILY_HORIZON_MASK);
        sidereon_dted_terrain_free(dted);
    }

    /* 2. geoid: .gtx + set_reference + check_frame_compatibility + query + nodata gap */
    {
        size_t len = 0;
        uint8_t *bytes = read_all(gtx_path, &len);
        CHECK(bytes != NULL);
        SidereonGeoidGrid *grid = NULL;
        CHECK_OK(sidereon_geoid_grid_from_proj_gtx(
            bytes, len, SIDEREON_GEOID_LENGTH_UNIT_METERS, &grid));
        free(bytes);

        CHECK(sidereon_geoid_grid_check_frame_compatibility(grid, "NAD 83(2011)") ==
              SIDEREON_STATUS_INVALID_ARGUMENT);
        SidereonEngineErrorInfo info = {0};
        CHECK_OK(sidereon_last_engine_error_info(&info));
        CHECK(info.family == SIDEREON_ENGINE_ERROR_FAMILY_GEOID_LOOKUP);

        SidereonGeoidReferenceV1 ref = {
            .reference_frame = "NAD 83(2011)",
            .vertical_datum = "PRVD02",
            .model_name = "GEOID18",
            .model_year = "2018",
            .reference_ellipsoid = "GRS 80",
            .tide_system = "tide-free",
            .epsg_code = "EPSG:6641",
            .prescribed_interpolation = SIDEREON_GEOID_INTERPOLATION_NGS_INTG_SPLINE,
        };
        CHECK_OK(sidereon_geoid_grid_set_reference(grid, &ref));
        CHECK_OK(sidereon_geoid_grid_check_frame_compatibility(grid, "NAD 83(2011)"));
        int32_t prescribed = -1;
        CHECK_OK(sidereon_geoid_grid_prescribed_interpolation(grid, &prescribed));
        CHECK(prescribed == SIDEREON_GEOID_INTERPOLATION_NGS_INTG_SPLINE);
        uint8_t frame_buf[32];
        size_t written = 0, required = 0;
        CHECK_OK(sidereon_geoid_grid_reference_text(
            grid, SIDEREON_GEOID_REFERENCE_FIELD_REFERENCE_FRAME,
            frame_buf, sizeof(frame_buf), &written, &required));
        CHECK(written == strlen("NAD 83(2011)"));
        SidereonGeoidQueryV1 q = {
            .kind = SIDEREON_GEOID_QUERY_KIND_ORTHOMETRIC_HEIGHT,
            .method = SIDEREON_GEOID_INTERPOLATION_BILINEAR,
            .latitude = 18.25,
            .longitude = -66.45,
            .height_m = 100.0,
            .coordinate_frame = "NAD 83(2011)",
            .degrees = 1,
            .allow_gap = 0,
        };
        SidereonGeoidQueryResult res = {0};
        CHECK_OK(sidereon_geoid_grid_query(grid, &q, &res));
        CHECK(res.has_value == 1);
        sidereon_geoid_grid_free(grid);

        uint8_t *nd = read_all(nodata_gtx_path, &len);
        CHECK(nd != NULL);
        CHECK_OK(sidereon_geoid_grid_from_proj_gtx(
            nd, len, SIDEREON_GEOID_LENGTH_UNIT_METERS, &grid));
        free(nd);
        sidereon_geoid_grid_free(grid);
    }

    /* 3. geodesic: custom ellipsoid + polyline + holes */
    {
        SidereonGeodesicEllipsoid *ell = NULL;
        CHECK_OK(sidereon_geodesic_ellipsoid_new(6378137.0, 1.0 / 298.257222101, &ell));
        SidereonGeodesicDirectDetailedResult dir = {0};
        CHECK_OK(sidereon_geodesic_ellipsoid_direct(ell, 37.5, -122.2, 45.0, 100000.0, &dir));
        CHECK(isfinite(dir.lat2_deg));
        SidereonGeodesicPolygon *poly = NULL;
        CHECK_OK(sidereon_geodesic_polygon_new(ell, 1, &poly));
        CHECK_OK(sidereon_geodesic_polygon_add_point(poly, 0.0, 0.0));
        CHECK_OK(sidereon_geodesic_polygon_add_edge(poly, 90.0, 50000.0));
        SidereonGeodesicPolygonResult pres = {0};
        CHECK_OK(sidereon_geodesic_polygon_compute(poly, NULL, &pres));
        CHECK(pres.has_area == 0 && pres.vertices == 2);
        sidereon_geodesic_polygon_free(poly);
        double ext[4][2] = {{0.0, 0.0}, {0.0, 5.0}, {5.0, 5.0}, {5.0, 0.0}};
        double hole[4][2] = {{1.0, 1.0}, {1.0, 2.0}, {2.0, 2.0}, {2.0, 1.0}};
        SidereonGeodesicRing ext_ring = {.vertices_deg = ext, .count = 4};
        SidereonGeodesicRing hole_ring = {.vertices_deg = hole, .count = 4};
        SidereonGeodesicPolygonWithHolesResult hres = {0};
        CHECK_OK(sidereon_geodesic_polygon_with_holes_area_perimeter(
            ell, ext_ring, &hole_ring, 1, NULL, &hres));
        CHECK(hres.hole_count == 1 && hres.area_m2 > 0.0);
        sidereon_geodesic_ellipsoid_free(ell);
    }

    /* 4. frame_catalog: ITRF2020-PMM */
    {
        size_t written = 0, required = 0;
        CHECK_OK(sidereon_frame_catalog_plate_motion_poles(
            SIDEREON_PLATE_MOTION_MODEL_ITRF2020_PMM, NULL, 0, &written, &required));
        CHECK(required == 13);
        SidereonTerrestrialPosition pos = {.position_m = {-4052052.735, 4212835.980, -2545104.589}};
        SidereonTerrestrialPosition out_pos = {0};
        CHECK_OK(sidereon_frame_catalog_propagate_position_on_plate(
            &pos, "AUST", SIDEREON_PLATE_MOTION_MODEL_ITRF2020_PMM, 2015.0, 2026.0, &out_pos));
        CHECK(isfinite(out_pos.position_m[0]));
        SidereonTerrestrialState st = {0};
        CHECK_OK(sidereon_frame_catalog_transform_between_epochs(
            &pos, SIDEREON_TERRESTRIAL_FRAME_ITRF2014, 2015.0,
            SIDEREON_TERRESTRIAL_FRAME_ITRF2020, 2026.0,
            "AUST", SIDEREON_PLATE_MOTION_MODEL_ITRF2020_PMM, &st));
        CHECK(isfinite(st.position.position_m[0]));
    }

    /* 5. nmea: parse/rewrite + VTG/GST writers */
    {
        const char *hdt = "$HEHDT,274.07,T*19";
        uint8_t buf[512];
        size_t written = 0, required = 0;
        CHECK_OK(sidereon_nmea_parse_message(
            (const uint8_t *)hdt, strlen(hdt), NULL, buf, sizeof(buf), &written, &required));
        CHECK(written > 0);
        SidereonNmeaVtgOptionsV1 vtg = {
            .talker = {'G', 'P', 0},
            .present = 0x0f,
            .faa_mode = 'A',
            .course_true_deg = 54.7,
            .course_magnetic_deg = 34.4,
            .speed_kn = 5.5,
            .speed_kmh = 10.2,
        };
        CHECK_OK(sidereon_nmea_write_vtg(&vtg, buf, sizeof(buf), &written, &required));
        CHECK(written > 0);
        SidereonNmeaGstOptionsV1 gst = {
            .talker = {'G', 'N', 0},
            .present = 0x7f,
            .time = "172814.00",
            .rms_range_residual_m = 0.01,
            .semi_major_error_m = 0.02,
            .semi_minor_error_m = 0.01,
            .orientation_deg = 45.0,
            .latitude_sigma_m = 0.02,
            .longitude_sigma_m = 0.02,
            .altitude_sigma_m = 0.03,
        };
        CHECK_OK(sidereon_nmea_write_gst(&gst, buf, sizeof(buf), &written, &required));
        CHECK(written > 0);
    }

    /* 6. gnss_almanac & igs_erp */
    {
        size_t len = 0;
        uint8_t *sem = read_all(sem_path, &len);
        CHECK(sem != NULL);
        SidereonGnssAlmanac *alm = NULL;
        CHECK_OK(sidereon_gnss_almanac_parse(
            sem, len, SIDEREON_GNSS_ALMANAC_FORMAT_SEM, 2450, NULL, &alm));
        free(sem);
        size_t written = 0, required = 0;
        CHECK_OK(sidereon_gnss_almanac_records(alm, NULL, 0, &written, &required));
        CHECK(required > 0);
        uint8_t yuma_buf[65536];
        CHECK_OK(sidereon_gnss_almanac_write(
            alm, SIDEREON_GNSS_ALMANAC_FORMAT_YUMA, 0, NULL,
            yuma_buf, sizeof(yuma_buf), &written, &required));
        CHECK(written == required && written > 0);
        sidereon_gnss_almanac_free(alm);

        uint8_t *erp_bytes = read_all(regularized_erp_path, &len);
        CHECK(erp_bytes != NULL);
        SidereonIgsErp *erp = NULL;
        CHECK_OK(sidereon_igs_erp_parse(erp_bytes, len, &erp));
        free(erp_bytes);
        SidereonIgsErpValue val = {0};
        CHECK(sidereon_igs_erp_evaluate_at_utc_mjd(erp, 51246.75, NULL, &val) ==
              SIDEREON_STATUS_INVALID_ARGUMENT);
        SidereonEngineErrorInfo info = {0};
        CHECK_OK(sidereon_last_engine_error_info(&info));
        CHECK(info.family == SIDEREON_ENGINE_ERROR_FAMILY_IGS_ERP);
        SidereonIgsErpEvalOptionsV1 eopt = {.restore_zonal_tides = 1, .extrapolate = 0};
        CHECK_OK(sidereon_igs_erp_evaluate_at_utc_mjd(erp, 51246.75, &eopt, &val));
        CHECK(val.zonal_tides_restored == 1);
        SidereonIers2010EarthOrientationProvider *prov = NULL;
        CHECK_OK(sidereon_igs_erp_to_iers2010_provider(erp, 1, &prov));
        sidereon_iers2010_earth_orientation_provider_free(prov);
        sidereon_igs_erp_free(erp);
    }

    /* 7. eop & data */
    {
        size_t f_len = 0, c_len = 0, l_len = 0;
        uint8_t *f_bytes = read_all(finals_path, &f_len);
        uint8_t *c_bytes = read_all(c04_path, &c_len);
        uint8_t *l_bytes = read_all(leaps_path, &l_len);
        CHECK(f_bytes && c_bytes && l_bytes);
        SidereonEopFile *finals = NULL, *c04 = NULL, *leaps = NULL;
        CHECK_OK(sidereon_eop_file_parse(f_bytes, f_len, SIDEREON_EOP_FILE_FORMAT_FINALS2000A, &finals));
        CHECK_OK(sidereon_eop_file_parse(c_bytes, c_len, SIDEREON_EOP_FILE_FORMAT_EOP20_C04, &c04));
        CHECK_OK(sidereon_eop_file_parse(l_bytes, l_len, SIDEREON_EOP_FILE_FORMAT_LEAP_SECONDS_LIST, &leaps));
        free(f_bytes);
        free(c_bytes);
        free(l_bytes);

        SidereonClockCivilEpoch civil = {2026, 11, 16, 12, 0, 0.0};
        SidereonTimeScales ts = {0};
        CHECK_OK(sidereon_timescales_from_scale_with_eop(
            SIDEREON_TIME_SCALE_UTC, civil, c04, leaps, NULL, &ts));
        CHECK(isfinite(ts.ut1_fraction));

        SidereonEopPolarMotionProvider *pm = NULL;
        CHECK_OK(sidereon_eop_to_polar_motion_provider(c04, leaps, NULL, &pm));
        SidereonEarthOrientation ori = {0};
        CHECK_OK(sidereon_eop_polar_motion_provider_orientation_at_tdb_seconds(
            pm, (61360.5 - 51544.5) * 86400.0, &ori));
        CHECK(isfinite(ori.polar_motion_rad[0]));
        CHECK(isfinite(ori.gcrf_to_itrf_matrix[0][0]));
        sidereon_eop_polar_motion_provider_free(pm);
        sidereon_eop_file_free(finals);
        sidereon_eop_file_free(c04);
        sidereon_eop_file_free(leaps);

        uint8_t buf[512];
        size_t written = 0, required = 0;
        CHECK_OK(sidereon_data_earth_orientation_product_json(
            "eop_20_c04", buf, sizeof(buf), &written, &required));
        CHECK(written == required && written > 0);
    }

    /* 8. almanac split JD */
    {
        SidereonAlmanacJulianDate at = {.jd_whole = 2460409.0, .fraction = 0.254667};
        double deg = 0.0;
        CHECK_OK(sidereon_almanac_moon_phase_deg_jd(
            NULL, at, SIDEREON_ALMANAC_TIME_SCALE_TDB, &deg));
        CHECK(isfinite(deg));
    }

    /* 9. tca catalog screening */
    {
        const char *l1 = "1 25544U 98067A   18184.80969102  .00001614  00000-0  31745-4 0  9993";
        const char *l2 = "2 25544  51.6414 295.8524 0003435 262.6267 204.2868 15.54005638121106";
        const char *ch = "2 25544  51.6414 295.8524 0003435 262.6267 202.7868 15.64005638121100";
        SidereonTcaCatalogEntry entries[2] = {
            {.name = "ISS", .line1 = l1, .line2 = l2, .opsmode = SIDEREON_TLE_OPS_MODE_IMPROVED},
            {.name = "CHASER", .line1 = l1, .line2 = ch, .opsmode = SIDEREON_TLE_OPS_MODE_IMPROVED},
        };
        SidereonTcaCatalogScreeningOptionsV1 opts = sidereon_tca_catalog_screening_options_v1_default();
        opts.parallel = 1;
        SidereonTcaCatalogScreeningReport *rep = NULL;
        CHECK_OK(sidereon_screen_tca_catalog(
            entries, 2, 2458303.0, 0.30969102, 2458303.0, 0.30969102 + 12000.0 / 86400.0,
            30.0, &opts, &rep));
        SidereonTcaCatalogStageCounts counts = {0};
        CHECK_OK(sidereon_tca_catalog_report_stage_counts(rep, &counts));
        CHECK(counts.pairs_total == 1);
        sidereon_tca_catalog_report_free(rep);
    }

    /* 10. navigation + broadcast options + transmission times */
    {
        size_t len = 0;
        uint8_t *nav = read_all(nav_path, &len);
        CHECK(nav != NULL);
        SidereonBroadcastEphemeris *b = NULL;
        CHECK_OK(sidereon_broadcast_ephemeris_parse_nav(nav, len, &b));
        free(nav);
        SidereonBroadcastOptionsV1 bopt = sidereon_broadcast_options_v1_default();
        bopt.selection_policy = SIDEREON_BROADCAST_SELECTION_POLICY_LATEST_USABLE;
        bopt.beidou_second = SIDEREON_BEIDOU_SPP_SIGNAL_B2I;
        CHECK_OK(sidereon_broadcast_ephemeris_set_options_v1(b, &bopt));
        size_t written = 0, required = 0;
        CHECK_OK(sidereon_broadcast_ephemeris_transmission_times(b, NULL, 0, &written, &required));
        CHECK(required > 0);
        sidereon_broadcast_ephemeris_free(b);
    }

    /* 11. ils & relpos v2 & analytic Eckstein-Hechler terms */
    {
        double floats[2] = {0.0, 0.0};
        double cov[4] = {1.0, 0.0, 0.0, 1.0};
        int64_t fixed[2] = {0};
        SidereonIlsResult res = {0};
        SidereonLambdaSearchOptionsV1 lopt = sidereon_lambda_search_options_v1_default();
        CHECK(lopt.iteration_limit > 0 && lopt.iteration_limit <= SIDEREON_MAX_LAMBDA_SEARCH_ITERATIONS);
        CHECK_OK(sidereon_lambda_ils_search_with_options(
            floats, 2, cov, 4, 3.0, &lopt, fixed, &res));
        CHECK(res.fixed_status);

        SidereonRelposOptionsV2 ropt = sidereon_relpos_options_v2_default();
        ropt.base.dynamics = false;
        ropt.base.frequencies = 1;
        ropt.base.mode = SIDEREON_RELPOS_MODE_STATIC;
        ropt.base.glonass_ambiguity_mode = SIDEREON_RELPOS_GLONASS_AMBIGUITY_MODE_OFF;
        ropt.base.systems = 1u << SIDEREON_GNSS_SYSTEM_GPS;
        ropt.base.base_ecef_m[0] = 6378137.0;
        ropt.hydrostatic_troposphere = 0;
        SidereonRtklibRelpos *rel = NULL;
        CHECK_OK(sidereon_rtklib_relpos_new_v2(&ropt, &rel));
        sidereon_rtklib_relpos_free(rel);

        SidereonCircularElements mean = {7200.0, 0.001, 0.003, 0.9, 0.8, 0.3};
        SidereonZonalHarmonics grav = sidereon_zonal_harmonics_earth();
        SidereonEcksteinHechlerPropagator *prop = NULL;
        CHECK_OK(sidereon_eckstein_hechler_propagator_from_mean_elements_with_terms(
            0.0, mean, grav, SIDEREON_ECKSTEIN_HECHLER_TERMS_PUBLISHED, &prop));
        SidereonEcksteinHechlerTerms terms = SIDEREON_ECKSTEIN_HECHLER_TERMS_OREKIT;
        CHECK_OK(sidereon_eckstein_hechler_propagator_terms(prop, &terms));
        CHECK(terms == SIDEREON_ECKSTEIN_HECHLER_TERMS_PUBLISHED);
        sidereon_eckstein_hechler_propagator_free(prop);
    }

    /* 12. dense_optimization (BVLS, NNLS, QP) + TRLS options + IONEX v2 */
    {
        double a[4] = {1.0, 0.0, 0.0, 1.0};
        double b[2] = {4.0, -1.0};
        double lb[2] = {0.0, 0.0};
        double ub[2] = {2.0, INFINITY};
        SidereonDenseLinearProblem prob = {.a = a, .b = b, .rows = 2, .columns = 2};
        SidereonLinearLeastSquares *sol = NULL;
        CHECK_OK(sidereon_lsq_linear_bvls(&prob, lb, ub, NULL, &sol));
        sidereon_linear_least_squares_free(sol);

        SidereonNnlsOptionsV1 nopt = sidereon_nnls_options_v1_default();
        CHECK_OK(sidereon_nnls(&prob, &nopt, &sol));
        SidereonLinearLeastSquaresSummary sum = {0};
        CHECK_OK(sidereon_linear_least_squares_summary(sol, &sum));
        CHECK(sum.kind == 1);
        sidereon_linear_least_squares_free(sol);

        double h[4] = {2.0, 0.0, 0.0, 2.0};
        double c[2] = {-2.0, -4.0};
        SidereonDenseQpProblem qp_prob = {
            .hessian = h,
            .linear = c,
            .lower_bounds = lb,
            .upper_bounds = ub,
            .variables = 2,
            .equalities = {NULL, NULL, 0},
            .inequalities = {NULL, NULL, 0},
        };
        SidereonDenseQp *qp = NULL;
        CHECK_OK(sidereon_solve_dense_qp(&qp_prob, NULL, &qp));
        SidereonDenseQpSummary qsum = {0};
        CHECK_OK(sidereon_dense_qp_summary(qp, &qsum));
        CHECK(isfinite(qsum.objective));
        uint32_t qp_status = UINT32_MAX;
        CHECK_OK(sidereon_dense_qp_status(qp, &qp_status));
        CHECK(qp_status == SIDEREON_DENSE_QP_STATUS_OPTIMAL);
        sidereon_dense_qp_free(qp);
        qp = NULL;

        /* 0.1 + 0.2 differs from 0.3: the rows contradict each other by rounding. */
        double free_lb[2] = {-INFINITY, -INFINITY};
        double free_ub[2] = {INFINITY, INFINITY};
        double eq_rows[6] = {1.0, 0.0, 0.0, 1.0, 1.0, 1.0};
        double eq_rhs[3] = {0.1, 0.2, 0.3};
        qp_prob.lower_bounds = free_lb;
        qp_prob.upper_bounds = free_ub;
        qp_prob.equalities = (SidereonDenseQpConstraintBlock){eq_rows, eq_rhs, 3};
        CHECK_OK(sidereon_solve_dense_qp(&qp_prob, NULL, &qp));
        CHECK_OK(sidereon_dense_qp_status(qp, &qp_status));
        CHECK(qp_status == SIDEREON_DENSE_QP_STATUS_RELAXED);
        CHECK(sidereon_dense_qp_status(NULL, &qp_status) == SIDEREON_STATUS_NULL_POINTER);
        CHECK(qp_status == SIDEREON_DENSE_QP_STATUS_NONE);
        sidereon_dense_qp_free(qp);

        size_t len = 0;
        uint8_t *ix_bytes = read_all(ionex_path, &len);
        CHECK(ix_bytes != NULL);
        SidereonIonex *ix = NULL;
        CHECK_OK(sidereon_ionex_parse(ix_bytes, len, &ix));
        free(ix_bytes);
        int64_t epochs[4];
        size_t written = 0, required = 0;
        CHECK_OK(sidereon_ionex_map_epochs_j2000_s(ix, epochs, 4, &written, &required));
        CHECK(written > 0);
        SidereonIonexSlantRequest reqs[2] = {
            {0.0, 0.0, 0.0, 6.5, epochs[0], 1575420000.0},
            {0.0, 0.0, 0.0, 6.5, epochs[0], 1575420000.0},
        };
        SidereonIonexReceiverHeight heights[2] = {{1, 424.0}, {0, 0.0}};
        double delays[2] = {0.0, 0.0};
        CHECK_OK(sidereon_ionex_slant_delays_v2(ix, reqs, 2, heights, delays));
        CHECK(delays[0] != delays[1]);
        sidereon_ionex_free(ix);
    }

    printf("release_47_smoke: ok\n");
    return 0;
}
