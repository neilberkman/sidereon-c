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
    if (argc != 9) {
        fprintf(
            stderr,
            "usage: %s <sp3> <nav> <obs> <igs_sat_metadata.snx> "
            "<g03_sp3_004> <g03_sp3_005> <g03_sp3_006> <g03_nav_005>\n",
            argv[0]);
        return 2;
    }
    const char *sp3_path = argv[1];
    const char *nav_path = argv[2];
    const char *obs_path = argv[3];
    const char *snx_path = argv[4];
    const char *g03_sp3_004_path = argv[5];
    const char *g03_sp3_005_path = argv[6];
    const char *g03_sp3_006_path = argv[7];
    const char *g03_nav_005_path = argv[8];

    /* 1. tolerances */
    SidereonTolerances tol = sidereon_tolerances();
    CHECK(tol.pivot_epsilon == SIDEREON_TOLERANCE_PIVOT_EPSILON);
    CHECK(tol.frequency_match_eps_hz == SIDEREON_TOLERANCE_FREQUENCY_MATCH_EPS_HZ);
    CHECK(tol.lambda_reduction_eps == SIDEREON_TOLERANCE_LAMBDA_REDUCTION_EPS);

    /* 2. frame geocentric basis */
    const double pos_ecef[3] = {3545677.12, 526096.24, 5232117.85};
    double up[3] = {0}, east[3] = {0}, north[3] = {0}, e2[3] = {0}, u2[3] = {0};
    CHECK_OK(sidereon_frame_geocentric_up(pos_ecef, up));
    CHECK_OK(sidereon_frame_geocentric_east(up, east));
    CHECK_OK(sidereon_frame_geocentric_neu_basis(pos_ecef, north, e2, u2));
    CHECK(fabs(up[0] - u2[0]) == 0.0);
    CHECK(fabs(east[1] - e2[1]) == 0.0);

    /* 3. integrity helpers */
    const double cov2[4] = {4.0, 0.5, 0.5, 1.0};
    SidereonErrorEllipse2 ellipse;
    CHECK_OK(sidereon_integrity_error_ellipse_2x2(cov2, 0.95, &ellipse));
    CHECK(ellipse.semi_major >= ellipse.semi_minor);
    CHECK(ellipse.semi_minor > 0.0);
    double q = sidereon_integrity_normal_q(1.959963984540054);
    CHECK(q > 0.024 && q < 0.026);
    bool has_inv = false;
    double q_inv = 0.0;
    CHECK_OK(sidereon_integrity_normal_q_inv(q, &has_inv, &q_inv));
    CHECK(has_inv && fabs(q_inv - 1.959963984540054) < 1e-12);

    /* 4. geometry quality classifier */
    SidereonGeometryQualityThresholds q_thresh = sidereon_geometry_quality_thresholds_default();
    CHECK(q_thresh.cond_cutoff > 0.0 && q_thresh.gdop_cutoff > 0.0);
    SidereonGeometryQuality gq;
    CHECK_OK(sidereon_geometry_quality_classify(4, 4, 3, 5.0, 2.0, false, &q_thresh, &gq));
    CHECK(gq.tier == SIDEREON_OBSERVABILITY_TIER_NOMINAL);
    CHECK(gq.raim_checkable && gq.covariance_validated);
    CHECK_OK(sidereon_geometry_quality_classify(3, 4, 2, 5.0, 2.0, true, &q_thresh, &gq));
    CHECK(gq.tier == SIDEREON_OBSERVABILITY_TIER_RANK_DEFICIENT);

    /* 5. Galileo HAS MT1 helpers */
    CHECK(SIDEREON_HAS_ORBIT_RADIAL_INVALID == -4096);
    CHECK(SIDEREON_HAS_CLOCK_DO_NOT_USE == 4095);
    CHECK(sidereon_has_dcm_multiplier(0) == 1.0 && sidereon_has_dcm_multiplier(1) == 2.0);
    SidereonHasMt1Header has_hdr = {0};
    has_hdr.toh_s = 120;
    has_hdr.mask = true;
    has_hdr.mask_id = 1;
    has_hdr.iod_set_id = 2;
    SidereonHasMt1Message *has_msg = NULL;
    CHECK_OK(sidereon_has_mt1_message_new(&has_hdr, &has_msg));
    const uint8_t prns[1] = {1};
    const uint8_t sigs[1] = {0};
    const bool cell_mask[1] = {true};
    CHECK_OK(sidereon_has_mt1_message_add_gnss_mask(
        has_msg, SIDEREON_GNSS_SYSTEM_GPS, prns, 1, sigs, 1, true, cell_mask, 1, 0));
    size_t enc_written = 0, enc_required = 0;
    CHECK_OK(sidereon_has_mt1_message_encode(has_msg, NULL, 0, &enc_written, &enc_required));
    CHECK(enc_required > 0);
    uint8_t *enc_buf = (uint8_t *)malloc(enc_required);
    CHECK(enc_buf != NULL);
    CHECK_OK(sidereon_has_mt1_message_encode(has_msg, enc_buf, enc_required, &enc_written, &enc_required));
    SidereonHasMt1Message *has_dec = NULL;
    SidereonHasMt1Context *has_ctx = NULL;
    CHECK_OK(sidereon_has_mt1_message_decode_with_context(
        enc_buf, enc_written, NULL, &has_dec, &has_ctx));
    uint8_t ctx_prns[1] = {0};
    uint8_t ctx_sigs[1] = {0};
    bool ctx_cell[1] = {false};
    size_t cw = 0, cr = 0;
    CHECK_OK(sidereon_has_mt1_context_mask_system_satellites(has_ctx, 0, ctx_prns, 1, &cw, &cr));
    CHECK(cw == 1 && cr == 1 && ctx_prns[0] == 1);
    CHECK_OK(sidereon_has_mt1_context_mask_system_signals(has_ctx, 0, ctx_sigs, 1, &cw, &cr));
    CHECK(cw == 1 && cr == 1 && ctx_sigs[0] == 0);
    CHECK_OK(sidereon_has_mt1_context_mask_system_cell_mask(has_ctx, 0, ctx_cell, 1, &cw, &cr));
    CHECK(cw == 1 && cr == 1 && ctx_cell[0] == true);
    free(enc_buf);
    sidereon_has_mt1_context_free(has_ctx);
    sidereon_has_mt1_message_free(has_dec);
    sidereon_has_mt1_message_free(has_msg);

    /* Load SP3, broadcast NAV, RINEX OBS, and IGS sat_metadata fixtures */
    size_t sp3_len = 0, nav_len = 0, obs_len = 0, snx_len = 0;
    uint8_t *sp3_bytes = read_all(sp3_path, &sp3_len);
    uint8_t *nav_bytes = read_all(nav_path, &nav_len);
    uint8_t *obs_bytes = read_all(obs_path, &obs_len);
    uint8_t *snx_bytes = read_all(snx_path, &snx_len);
    CHECK(sp3_bytes && nav_bytes && obs_bytes && snx_bytes);

    SidereonSp3 *sp3 = NULL;
    SidereonBroadcastEphemeris *nav = NULL;
    SidereonRinexObs *obs = NULL;
    SidereonSatelliteMetadata *sat_md = NULL;
    CHECK_OK(sidereon_sp3_load(sp3_bytes, sp3_len, &sp3));
    CHECK_OK(sidereon_broadcast_ephemeris_parse_nav(nav_bytes, nav_len, &nav));
    CHECK_OK(sidereon_rinex_obs_parse(obs_bytes, obs_len, &obs));
    CHECK_OK(sidereon_satellite_metadata_parse(snx_bytes, snx_len, &sat_md));

    /* 6. EphemerisSourceRef + position_optional_clock_selected_at_j2000_s */
    SidereonEphemerisSourceRef sp3_ref, nav_ref;
    CHECK_OK(sidereon_ephemeris_source_ref_sp3(sp3, &sp3_ref));
    CHECK_OK(sidereon_ephemeris_source_ref_broadcast(nav, &nav_ref));
    SidereonEphemerisPositionOptionalClock state_sp3, state_poly;
    CHECK_OK(sidereon_sp3_source_position_optional_clock_selected_at_j2000_s(
        sp3, "G01", 646336800.0, 646336800.0, &state_sp3));
    CHECK_OK(sidereon_ephemeris_source_position_optional_clock_selected_at_j2000_s(
        &sp3_ref, "G01", 646336800.0, 646336800.0, &state_poly));
    CHECK(state_sp3.has_state && state_poly.has_state);
    CHECK(state_sp3.position_ecef_m[0] == state_poly.position_ecef_m[0]);

    /* 7. RINEX OBS SPP convenience with SP3 + broadcast context */
    SidereonEphemerisSourceRef sp3_ctx_ref = sp3_ref;
    CHECK_OK(sidereon_ephemeris_source_ref_set_rinex_broadcast_context(&sp3_ctx_ref, nav));
    SidereonRinexSppInputs *rinex_in = NULL;
    CHECK_OK(sidereon_spp_inputs_from_rinex_obs_with_source(obs, &sp3_ctx_ref, NULL, &rinex_in));
    size_t rinex_in_count = 0;
    CHECK_OK(sidereon_rinex_spp_inputs_count(rinex_in, &rinex_in_count));
    CHECK(rinex_in_count > 0);
    sidereon_rinex_spp_inputs_free(rinex_in);

    SidereonRinexSppOptionsV2 rinex_opts_v2 = sidereon_rinex_spp_options_v2_default();
    rinex_opts_v2.galileo_ionosphere = SIDEREON_GALILEO_IONOSPHERE_MODEL_NEQUICK_G;
    SidereonRinexSppInputs *rinex_in_v2 = NULL;
    CHECK_OK(sidereon_spp_inputs_from_rinex_obs_with_source_v2(
        obs, &sp3_ctx_ref, &rinex_opts_v2, &rinex_in_v2));
    size_t rinex_in_v2_count = 0;
    CHECK_OK(sidereon_rinex_spp_inputs_count(rinex_in_v2, &rinex_in_v2_count));
    CHECK(rinex_in_v2_count > 0);
    sidereon_rinex_spp_inputs_free(rinex_in_v2);

    /* The NeQuick-G arithmetic of a solve. */
    SidereonRinexSppSolutions *rinex_fast = NULL;
    CHECK_OK(sidereon_solve_spp_from_rinex_obs_with_source_v2_with_nequick_g_arithmetic(
        &sp3_ctx_ref, obs, &rinex_opts_v2, false, NULL,
        SIDEREON_NEQUICK_G_ARITHMETIC_FAST, &rinex_fast));
    size_t rinex_fast_count = 0;
    CHECK_OK(sidereon_rinex_spp_solutions_count(rinex_fast, &rinex_fast_count));
    CHECK(rinex_fast_count == rinex_in_v2_count);
    sidereon_rinex_spp_solutions_free(rinex_fast);
    CHECK(sidereon_solve_spp_from_rinex_obs_with_source_v2_with_nequick_g_arithmetic(
              &sp3_ctx_ref, obs, &rinex_opts_v2, false, NULL, 2, &rinex_fast) ==
          SIDEREON_STATUS_INVALID_ARGUMENT);
    CHECK(rinex_fast == NULL);

    /* 8. SBAS iono grid handle + SPP inputs V3 init */
    SidereonSbasIgpV2 igps[4] = {
        {{50.0, 5.0, 2.0, true, 0.25}, 646315200.0},
        {{50.0, 10.0, 2.0, true, 0.25}, 646315200.0},
        {{55.0, 5.0, 2.0, true, 0.25}, 646315200.0},
        {{55.0, 10.0, 2.0, true, 0.25}, 646315200.0},
    };
    SidereonSbasIonoGrid *sbas_grid = NULL;
    CHECK_OK(sidereon_sbas_iono_grid_from_igps(1, igps, 4, &sbas_grid));
    uint8_t iodi = 0;
    CHECK_OK(sidereon_sbas_iono_grid_iodi(sbas_grid, &iodi));
    CHECK(iodi == 1);
    SidereonSbasIgpV2 igps_out[4];
    size_t igp_w = 0, igp_r = 0;
    CHECK_OK(sidereon_sbas_iono_grid_igps(sbas_grid, igps_out, 4, &igp_w, &igp_r));
    CHECK(igp_w == 4 && igp_r == 4 && igps_out[0].t0_j2000_s == 646315200.0);
    SidereonSppInputsV3 spp_v3;
    CHECK_OK(sidereon_spp_inputs_v3_init(&spp_v3));
    CHECK(spp_v3.abi_version == SIDEREON_SPP_INPUTS_V3_ABI_VERSION);
    spp_v3.sbas_iono = sbas_grid;
    sidereon_sbas_iono_grid_free(sbas_grid);

    /* 9. Wide-lane fixed RTK arc config init + empty-epoch validation */
    SidereonRtkWideLaneFixedArcConfig wl_cfg;
    CHECK_OK(sidereon_rtk_wide_lane_fixed_arc_config_init(&wl_cfg));
    CHECK(wl_cfg.abi_version == SIDEREON_RTK_WIDE_LANE_FIXED_ARC_CONFIG_ABI_VERSION);
    SidereonRtkWideLaneFixedArcSolution *wl_sol = NULL;
    CHECK(sidereon_solve_wide_lane_fixed_rtk_arc_v2(NULL, 0, &wl_cfg, &wl_sol) != SIDEREON_STATUS_OK);
    CHECK(wl_sol == NULL);

    /* 10. sat_metadata + dated constellation */
    SidereonMetadataEpoch ep2024;
    CHECK_OK(sidereon_metadata_epoch_from_calendar(2024, 1, 1, 0, &ep2024));
    bool has_svn = false;
    SidereonSvn svn_g04;
    CHECK_OK(sidereon_satellite_metadata_svn_at(sat_md, "G04", ep2024, &has_svn, &svn_g04));
    CHECK(has_svn && svn_g04.system == SIDEREON_GNSS_SYSTEM_GPS && svn_g04.number == 74);
    SidereonDatedCatalog *dated = NULL;
    CHECK_OK(sidereon_constellation_from_sat_metadata_at(
        SIDEREON_GNSS_SYSTEM_GPS, sat_md, ep2024, &dated));
    size_t dated_count = 0;
    CHECK_OK(sidereon_dated_catalog_record_count(dated, &dated_count));
    CHECK(dated_count >= 24);
    SidereonConstellation *plain_cat = NULL;
    CHECK_OK(sidereon_dated_catalog_to_constellation(dated, &plain_cat));
    SidereonDatedCatalog *overlay = NULL;
    CHECK_OK(sidereon_constellation_merge_sat_metadata_at(plain_cat, sat_md, ep2024, &overlay));
    sidereon_dated_catalog_free(overlay);
    sidereon_constellation_free(plain_cat);
    sidereon_dated_catalog_free(dated);

    /* 11. broadcast_fit (LNAV) */
    SidereonBroadcastFitOptions fit_opts;
    CHECK_OK(sidereon_broadcast_fit_options_for_message(
        SIDEREON_BROADCAST_FIT_MESSAGE_GPS_LNAV, &fit_opts));
    SidereonGnssWeekTow toe = {
        .system = SIDEREON_TIME_SCALE_GPST,
        .week = 2111,
        .tow_s = 388800.0,
    };
    SidereonBroadcastFit fit_out;
    CHECK_OK(sidereon_fit_broadcast_ephemeris(&sp3_ref, "G01", toe, &fit_opts, &fit_out));
    CHECK(fit_out.status > 0 && fit_out.quantized.accuracy.position_rms_m < 1.0);
    SidereonBroadcastRecord q_rec;
    CHECK_OK(sidereon_quantize_broadcast_record(&fit_out.float_solution.record, &q_rec));
    SidereonBroadcastFitAccuracy q_acc;
    CHECK_OK(sidereon_broadcast_record_fit_accuracy(&sp3_ref, &q_rec, &fit_opts, &q_acc));
    CHECK(q_acc.position_rms_m == fit_out.quantized.accuracy.position_rms_m);

    /* 12. eclipse_season */
    double beta_lim = 0.0;
    CHECK_OK(sidereon_eclipse_season_yaw_rate_beta_limit_rad(0.0001459, 0.00192, &beta_lim));
    CHECK(beta_lim > 0.0);
    SidereonGnssAttitudeLaw *law = NULL;
    CHECK_OK(sidereon_gnss_attitude_law_for_block(SIDEREON_GNSS_BLOCK_GPS_IIF, 0, &law));
    SidereonGnssTurnLimits turn_limits;
    CHECK_OK(sidereon_eclipse_season_gnss_turn_limits(law, &turn_limits));
    CHECK(turn_limits.noon.present && turn_limits.midnight.present);
    SidereonZonalHarmonics zh = {
        .mu_km3_s2 = 398600.4418,
        .re_km = 6378.137,
        .c20 = -1.08262668e-3,
        .c30 = 2.53265648e-6,
        .c40 = 1.61962159e-6,
        .c50 = 2.27296082e-7,
        .c60 = -5.40681239e-7,
    };
    SidereonCircularElements circ = {
        .a_km = 26560.0,
        .ex = 0.0,
        .ey = 0.0,
        .i_rad = 55.0 * (3.14159265358979323846 / 180.0),
        .raan_rad = 0.0,
        .mean_latitude_argument_rad = 0.0,
    };
    const double start_tdb = 25.0 * 365.25 * 86400.0;
    SidereonEcksteinHechlerPropagator *prop = NULL;
    SidereonOrbitAttitudeTrajectory *traj = NULL;
    CHECK_OK(sidereon_eckstein_hechler_propagator_from_mean_elements(start_tdb, circ, zh, &prop));
    CHECK_OK(sidereon_orbit_attitude_trajectory_from_eckstein_hechler(prop, &traj));
    SidereonSeasonOptions s_opts;
    CHECK_OK(sidereon_season_options_default(&s_opts));
    s_opts.shadow_passes = false;
    SidereonEclipseSeasons *seasons = NULL;
    CHECK_OK(sidereon_eclipse_seasons(traj, start_tdb, start_tdb + 200.0 * 86400.0, &s_opts, &seasons));
    size_t season_count = 0;
    CHECK_OK(sidereon_eclipse_seasons_count(seasons, &season_count));
    CHECK(season_count >= 1);
    SidereonGnssTurnSeasons *turns = NULL;
    CHECK(sidereon_eclipse_season_gnss_turn_seasons(
              law, traj, start_tdb, start_tdb + 200.0 * 86400.0, &s_opts, &turns) ==
          SIDEREON_STATUS_INVALID_ARGUMENT);
    CHECK_OK(sidereon_eclipse_season_gnss_turn_seasons(
        law, traj, start_tdb, start_tdb + 200.0 * 86400.0, NULL, &turns));
    const SidereonGnssAttitudeLaw *laws_arr[1] = {law};
    const SidereonOrbitAttitudeTrajectory *trajs_arr[1] = {traj};
    SidereonConstellationSeasons *c_seasons = NULL;
    CHECK_OK(sidereon_eclipse_season_constellation_parallel(
        laws_arr, trajs_arr, 1, start_tdb, start_tdb + 200.0 * 86400.0, &s_opts, &c_seasons));
    sidereon_constellation_seasons_free(c_seasons);
    sidereon_gnss_turn_seasons_free(turns);
    sidereon_eclipse_seasons_free(seasons);
    sidereon_orbit_attitude_trajectory_free(traj);
    sidereon_eckstein_hechler_propagator_free(prop);
    sidereon_gnss_attitude_law_free(law);

    /* 13. prediction_quality */
    SidereonPredictionSpan p_span;
    CHECK_OK(sidereon_prediction_span_new(646336800.0, 646340400.0, 900.0, &p_span));
    SidereonReceiverGrid *r_grid = NULL;
    CHECK_OK(sidereon_receiver_grid_equal_area(6, 12, &r_grid));
    SidereonPredictionQualityOptions pq_opts;
    CHECK_OK(sidereon_prediction_quality_options_default(&pq_opts));
    pq_opts.grid = r_grid;
    const char *pq_sats[2] = {"G01", "G02"};
    SidereonPredictionQualityReport *pq_report = NULL;
    CHECK_OK(sidereon_prediction_quality_assess(
        &nav_ref, &sp3_ref, pq_sats, 2, p_span, &pq_opts, &pq_report));
    size_t pq_count = 0;
    CHECK_OK(sidereon_prediction_quality_report_satellite_count(pq_report, &pq_count));
    CHECK(pq_count == 2);
    SidereonSatellitePredictionSummary pq_sum;
    CHECK_OK(sidereon_prediction_quality_report_satellite_summary(pq_report, 0, &pq_sum));
    CHECK(pq_sum.coverage.scored == 5 && pq_sum.orbit_3d.present);
    SidereonPredictionContinuityReport *pq_cont = NULL;
    CHECK_OK(sidereon_prediction_quality_continuity(
        &sp3_ref, &nav_ref, pq_sats, 2, p_span, &pq_opts, &pq_cont));
    sidereon_prediction_continuity_report_free(pq_cont);
    sidereon_prediction_quality_report_free(pq_report);
    sidereon_receiver_grid_free(r_grid);

    /* 14. satellite_events on the 2024-01-05 G03 maneuver fixtures */
    size_t g03_004_len = 0, g03_005_len = 0, g03_006_len = 0, g03_nav_len = 0;
    uint8_t *g03_004_bytes = read_all(g03_sp3_004_path, &g03_004_len);
    uint8_t *g03_005_bytes = read_all(g03_sp3_005_path, &g03_005_len);
    uint8_t *g03_006_bytes = read_all(g03_sp3_006_path, &g03_006_len);
    uint8_t *g03_nav_bytes = read_all(g03_nav_005_path, &g03_nav_len);
    CHECK(g03_004_bytes && g03_005_bytes && g03_006_bytes && g03_nav_bytes);
    SidereonSp3 *g03_004 = NULL, *g03_005 = NULL, *g03_006 = NULL;
    SidereonBroadcastEphemeris *g03_nav = NULL;
    CHECK_OK(sidereon_sp3_load(g03_004_bytes, g03_004_len, &g03_004));
    CHECK_OK(sidereon_sp3_load(g03_005_bytes, g03_005_len, &g03_005));
    CHECK_OK(sidereon_sp3_load(g03_006_bytes, g03_006_len, &g03_006));
    CHECK_OK(sidereon_broadcast_ephemeris_parse_nav(g03_nav_bytes, g03_nav_len, &g03_nav));

    const SidereonSp3 *g03_sp3s[3] = {g03_004, g03_005, g03_006};
    SidereonSp3OrbitEventOptions orb_ev_opts = sidereon_sp3_orbit_event_options_default();
    SidereonSatelliteEventReport *orb_rep = NULL;
    CHECK_OK(sidereon_sp3_orbit_events(g03_sp3s, 3, &orb_ev_opts, &orb_rep));

    SidereonSp3OrbitEventOptionsV2 orb_ev_v2_opts = sidereon_sp3_orbit_event_options_v2_default();
    orb_ev_v2_opts.gap_fit.use_custom_fit = true;
    orb_ev_v2_opts.gap_fit.fit.geometry_thresholds.cond_cutoff = 1.0e7;
    orb_ev_v2_opts.gap_fit.fit.geometry_thresholds.gdop_cutoff = 8.0;
    SidereonSatelliteEventReport *orb_v2_rep = NULL;
    CHECK_OK(sidereon_sp3_orbit_events_v2(g03_sp3s, 3, &orb_ev_v2_opts, &orb_v2_rep));
    size_t orb_v1_ev_count = 0, orb_v2_ev_count = 0;
    CHECK_OK(sidereon_satellite_event_report_event_count(orb_rep, &orb_v1_ev_count));
    CHECK_OK(sidereon_satellite_event_report_event_count(orb_v2_rep, &orb_v2_ev_count));
    CHECK(orb_v1_ev_count == orb_v2_ev_count);
    sidereon_satellite_event_report_free(orb_v2_rep);

    SidereonSp3OrbitResidualTolerance orb_tolerance;
    CHECK_OK(sidereon_sp3_orbit_residual_tolerance_init(&orb_tolerance));
    CHECK(orb_ev_v2_opts.has_hold_out_tolerance_m == SIDEREON_SP3_RESIDUAL_TOLERANCE_KIND_ORBIT);
    SidereonSatelliteEventReport *orb_v3_rep = NULL;
    size_t orb_v3_ev_count = 0;
    CHECK_OK(sidereon_sp3_orbit_events_v3(g03_sp3s, 3, &orb_ev_v2_opts, &orb_tolerance, &orb_v3_rep));
    CHECK_OK(sidereon_satellite_event_report_event_count(orb_v3_rep, &orb_v3_ev_count));
    CHECK(orb_v3_ev_count == orb_v2_ev_count);
    sidereon_satellite_event_report_free(orb_v3_rep);

    SidereonClockJumpOptions clk_ev_opts = sidereon_clock_jump_options_default();
    SidereonSatelliteEventReport *clk_rep = NULL;
    CHECK_OK(sidereon_sp3_clock_events(g03_sp3s, 3, &clk_ev_opts, &clk_rep));

    SidereonBroadcastEventOptions bcast_ev_opts = sidereon_broadcast_event_options_default();
    SidereonSatelliteEventReport *bcast_rep = NULL;
    CHECK_OK(sidereon_broadcast_events(g03_nav, &bcast_ev_opts, &bcast_rep));

    SidereonSatelliteEventReport *comb_rep = NULL;
    CHECK_OK(sidereon_satellite_event_report_combine(orb_rep, bcast_rep, &comb_rep));

    bool has_g03_tl = false;
    SidereonSatelliteTimeline *g03_tl = NULL;
    CHECK_OK(sidereon_satellite_event_report_timeline(orb_rep, "G03", &has_g03_tl, &g03_tl));
    CHECK(has_g03_tl && g03_tl != NULL);
    SidereonSatelliteTimelineSummary g03_tl_sum;
    CHECK_OK(sidereon_satellite_timeline_summary(g03_tl, &g03_tl_sum));
    CHECK(g03_tl_sum.event_count == 1);

    bool has_clean_hist = false;
    double clean_hist_s = 0.0;
    CHECK_OK(sidereon_satellite_timeline_clean_history_after_s(
        g03_tl, 0, &has_clean_hist, &clean_hist_s));
    CHECK(has_clean_hist && clean_hist_s > 0.0);

    size_t arc_w = 0, arc_r = 0;
    CHECK_OK(sidereon_satellite_timeline_event_free_arcs(
        g03_tl, SIDEREON_FIT_TARGET_ORBIT, NULL, 0, &arc_w, &arc_r));
    CHECK(arc_r == 2);

    SidereonSatelliteEvent *g03_ev = NULL;
    CHECK_OK(sidereon_satellite_timeline_event(g03_tl, 0, &g03_ev));
    SidereonPostEventSeed seed;
    CHECK_OK(sidereon_post_event_broadcast_seed(
        g03_nav, g03_ev, false, 0.0, &bcast_ev_opts, &seed));
    CHECK(seed.has_issue_of_data && seed.issue_of_data_issue == 46);
    CHECK(seed.broadcast_history_s > 0.0);
    double hist_at_toe = 0.0;
    CHECK_OK(sidereon_post_event_seed_history_s_at(&seed, seed.toe_j2000_s, &hist_at_toe));
    CHECK(hist_at_toe >= 0.0);

    SidereonClockSample clk_samples[40];
    for (int i = 0; i < 40; ++i) {
        double dt = 30.0 * (double)i;
        clk_samples[i].epoch_j2000_s = 7.5e8 + dt;
        clk_samples[i].clock_s = 1.0e-4 + 1.0e-11 * dt + (i > 20 ? 5.0e-9 : 0.0);
    }
    SidereonSatelliteTimeline *jump_tl = NULL;
    CHECK_OK(sidereon_clock_series_jumps("G03", clk_samples, 40, &clk_ev_opts, &jump_tl));
    SidereonSatelliteTimelineSummary jump_sum;
    CHECK_OK(sidereon_satellite_timeline_summary(jump_tl, &jump_sum));
    CHECK(jump_sum.event_count == 1);

    sidereon_satellite_timeline_free(jump_tl);
    sidereon_satellite_event_free(g03_ev);
    sidereon_satellite_timeline_free(g03_tl);
    sidereon_satellite_event_report_free(comb_rep);
    sidereon_satellite_event_report_free(bcast_rep);
    sidereon_satellite_event_report_free(clk_rep);
    sidereon_satellite_event_report_free(orb_rep);
    sidereon_broadcast_ephemeris_free(g03_nav);
    sidereon_sp3_free(g03_006);
    sidereon_sp3_free(g03_005);
    sidereon_sp3_free(g03_004);
    free(g03_nav_bytes);
    free(g03_006_bytes);
    free(g03_005_bytes);
    free(g03_004_bytes);

    sidereon_satellite_metadata_free(sat_md);
    sidereon_rinex_obs_free(obs);
    sidereon_broadcast_ephemeris_free(nav);
    sidereon_sp3_free(sp3);
    free(sp3_bytes);
    free(nav_bytes);
    free(obs_bytes);
    free(snx_bytes);

    printf("new_surface_smoke OK\n");
    return 0;
}
