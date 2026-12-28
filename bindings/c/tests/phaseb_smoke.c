#include <math.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "sidereon.h"
#include "w4_pb_pins.h"

#ifndef M_PI
#define M_PI 3.14159265358979323846
#endif

static int failures = 0;

static void check(int ok, const char *what) {
    if (!ok) {
        char msg[512];
        size_t n = sidereon_last_error_message(msg, sizeof(msg));
        if (n == 0) {
            msg[0] = '\0';
        }
        /* The last error is sticky and may come from an earlier call, so it is
           reported as context rather than as the cause of this failure. */
        if (msg[0] != '\0') {
            fprintf(stderr, "FAIL: %s (last ABI error, may predate this check: %s)\n",
                    what, msg);
        } else {
            fprintf(stderr, "FAIL: %s\n", what);
        }
        failures++;
    }
}

/* Exact comparison with a generated bit pattern (tests/valgen w4_pb). */
static void check_bits(double got, uint64_t expected, const char *what) {
    uint64_t bits = 0;
    memcpy(&bits, &got, sizeof(bits));
    check(bits == expected, what);
}

static void check_vec_bits(const double *got, const uint64_t *expected, size_t n,
                           const char *what) {
    for (size_t i = 0; i < n; i++) {
        check_bits(got[i], expected[i], what);
    }
}

static uint8_t *read_file(const char *path, size_t *out_len) {
    FILE *f = fopen(path, "rb");
    if (!f) {
        fprintf(stderr, "FAIL: cannot open %s\n", path);
        failures++;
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
    uint8_t *buf = (uint8_t *)malloc((size_t)size + 1);
    if (!buf) {
        fclose(f);
        return NULL;
    }
    size_t got = fread(buf, 1, (size_t)size, f);
    fclose(f);
    buf[got] = 0;
    *out_len = got;
    return buf;
}

static int hex_nibble(char c) {
    if (c >= '0' && c <= '9') {
        return c - '0';
    }
    if (c >= 'a' && c <= 'f') {
        return 10 + c - 'a';
    }
    if (c >= 'A' && c <= 'F') {
        return 10 + c - 'A';
    }
    return -1;
}

static size_t hex_to_bytes(const char *hex, uint8_t *out, size_t cap) {
    size_t n = strlen(hex);
    if ((n % 2) != 0 || cap < n / 2) {
        return 0;
    }
    for (size_t i = 0; i < n; i += 2) {
        int hi = hex_nibble(hex[i]);
        int lo = hex_nibble(hex[i + 1]);
        if (hi < 0 || lo < 0) {
            return 0;
        }
        out[i / 2] = (uint8_t)((hi << 4) | lo);
    }
    return n / 2;
}

static SidereonSp3 *load_sp3(const char *path) {
    size_t len = 0;
    uint8_t *bytes = read_file(path, &len);
    if (!bytes) {
        return NULL;
    }
    SidereonSp3 *sp3 = NULL;
    check(sidereon_sp3_load(bytes, len, &sp3) == SIDEREON_STATUS_OK && sp3 != NULL,
          "phaseb sp3 load");
    free(bytes);
    return sp3;
}

static SidereonSpk *load_spk(const char *path) {
    size_t len = 0;
    uint8_t *bytes = read_file(path, &len);
    if (!bytes) {
        return NULL;
    }
    SidereonSpk *spk = NULL;
    check(sidereon_spk_load(bytes, len, &spk) == SIDEREON_STATUS_OK && spk != NULL,
          "phaseb spk load");
    free(bytes);
    return spk;
}

static double first_sp3_epoch(const SidereonSp3 *sp3) {
    size_t written = 0;
    size_t required = 0;
    check(sidereon_sp3_epochs_j2000_seconds(sp3, NULL, 0, &written, &required) ==
              SIDEREON_STATUS_OK &&
              required == W4_PB_SP3_EPOCH_COUNT,
          "phaseb sp3 epoch query");
    double *epochs = (double *)calloc(required, sizeof(*epochs));
    if (!epochs) {
        check(0, "phaseb sp3 epoch allocation");
        return 0.0;
    }
    check(sidereon_sp3_epochs_j2000_seconds(sp3, epochs, required, &written, &required) ==
              SIDEREON_STATUS_OK &&
              written == W4_PB_SP3_EPOCH_COUNT,
          "phaseb sp3 epoch copy");
    double first = epochs[0];
    check_bits(first, W4_PB_SP3_EPOCH0_BITS, "phaseb sp3 first epoch");
    free(epochs);
    return first;
}

static void test_labels(void) {
    uint8_t buf[32];
    size_t written = 0;
    size_t required = 0;
    memset(buf, 0, sizeof(buf));
    check(sidereon_gnss_system_label(SIDEREON_GNSS_SYSTEM_GPS, buf, sizeof(buf), &written,
                                     &required) == SIDEREON_STATUS_OK &&
              written == strlen(W4_PB_GNSS_GPS_LABEL) &&
              required == strlen(W4_PB_GNSS_GPS_LABEL) &&
              memcmp(buf, W4_PB_GNSS_GPS_LABEL, written) == 0,
          "gnss system label delegates to core");
    memset(buf, 0, sizeof(buf));
    check(sidereon_carrier_band_label(SIDEREON_CARRIER_BAND_L1, buf, sizeof(buf), &written,
                                      &required) == SIDEREON_STATUS_OK &&
              written == strlen(W4_PB_CARRIER_L1_LABEL) &&
              required == strlen(W4_PB_CARRIER_L1_LABEL) &&
              memcmp(buf, W4_PB_CARRIER_L1_LABEL, written) == 0,
          "carrier band label delegates to core");
}

static SidereonClassicalElements sample_coe(void) {
    SidereonClassicalElements coe;
    memset(&coe, 0, sizeof(coe));
    coe.a = 7000.0;
    coe.ecc = 0.01;
    coe.p = coe.a * (1.0 - coe.ecc * coe.ecc);
    coe.incl = 0.3;
    coe.raan = 0.2;
    coe.argp = 0.4;
    coe.nu = 0.5;
    coe.arglat = NAN;
    coe.truelon = NAN;
    coe.lonper = NAN;
    coe.orbit_type = SIDEREON_ORBIT_TYPE_ELLIPTICAL_INCLINED;
    return coe;
}

static void test_anomaly_and_equinoctial(void) {
    const double mu = 398600.4418;
    double ecc = 0.1;
    double mean = 0.75;
    double e_anom = 0.0;
    double recovered_mean = 0.0;
    double true_anom = 0.0;
    double recovered_eccentric = 0.0;
    SidereonKeplerSolution solved;
    check(sidereon_mean_to_eccentric_anomaly(mean, ecc, &e_anom) == SIDEREON_STATUS_OK,
          "mean to eccentric anomaly");
    check_bits(e_anom, W4_PB_E_ANOM_BITS, "eccentric anomaly");
    check(sidereon_eccentric_to_mean_anomaly(e_anom, ecc, &recovered_mean) == SIDEREON_STATUS_OK,
          "eccentric to mean anomaly");
    check_bits(recovered_mean, W4_PB_RECOVERED_MEAN_BITS, "recovered mean anomaly");
    check(sidereon_eccentric_to_true_anomaly(e_anom, ecc, &true_anom) == SIDEREON_STATUS_OK,
          "eccentric to true anomaly");
    check(sidereon_true_to_eccentric_anomaly(true_anom, ecc, &recovered_eccentric) == SIDEREON_STATUS_OK,
          "true to eccentric anomaly");
    check_bits(true_anom, W4_PB_TRUE_ANOM_BITS, "true anomaly");
    check_bits(recovered_eccentric, W4_PB_RECOVERED_ECCENTRIC_BITS, "recovered eccentric anomaly");
    check(sidereon_solve_kepler(mean, ecc, &solved) == SIDEREON_STATUS_OK &&
              solved.iterations == W4_PB_KEPLER_ITERATIONS,
          "solve kepler");
    check_bits(solved.anomaly_rad, W4_PB_KEPLER_ANOMALY_BITS, "solve kepler value");

    /* Independent Newton solution of M=E-e*sin(E), then the textbook
       eccentric-to-true relation. These checks do not use the binding's
       Kepler solver or one binding conversion as the other's oracle. */
    double reference_e = mean;
    for (int i = 0; i < 32; i++) {
        reference_e -= (reference_e - ecc * sin(reference_e) - mean) /
                       (1.0 - ecc * cos(reference_e));
    }
    const double reference_true = atan2(
        sqrt(1.0 - ecc * ecc) * sin(reference_e), cos(reference_e) - ecc);
    double direct_true = 0.0;
    double direct_mean = 0.0;
    /* The C solver's residual bound is 1e-12 + 1e-14*|M|. Here
       |d nu/dM| = sqrt(1-e^2)/(1-e*cos(E))^2 < 2; the extra ULP allowance
       covers independent trigonometric evaluation. The reverse path is
       closed form, so it uses only the ULP allowance below. */
    const double solver_tolerance =
        2.0 * (1.0e-12 + 1.0e-14 * fabs(mean)) +
        32.0 * 2.2204460492503131e-16;
    const double closed_form_tolerance = 32.0 * 2.2204460492503131e-16;
    check(sidereon_mean_to_true_anomaly(mean, ecc, &direct_true) == SIDEREON_STATUS_OK &&
              isfinite(direct_true) &&
              fabs(direct_true - reference_true) <= solver_tolerance,
          "mean to true anomaly matches independent Kepler reference");
    check(sidereon_true_to_mean_anomaly(reference_true, ecc, &direct_mean) ==
                  SIDEREON_STATUS_OK &&
              isfinite(direct_mean) &&
              fabs(direct_mean - (reference_e - ecc * sin(reference_e))) <=
                  closed_form_tolerance,
          "true to mean anomaly matches independent Kepler reference");

    SidereonClassicalElements coe = sample_coe();
    SidereonClassicalElements propagated;
    check(sidereon_propagate_kepler(&coe, mu, 0.0, &propagated) == SIDEREON_STATUS_OK,
          "propagate kepler");
    check_bits(propagated.nu, W4_PB_PROPAGATED_NU_BITS, "propagate kepler zero dt");

    SidereonEquinoctialElements eq;
    SidereonClassicalElements coe_from_eq;
    SidereonModifiedEquinoctialElements mee;
    SidereonClassicalElements coe_from_mee;
    double r[3];
    double v[3];
    double r2[3];
    double v2[3];
    check(sidereon_coe2eq(&coe, SIDEREON_RETROGRADE_FACTOR_PROGRADE, &eq) ==
              SIDEREON_STATUS_OK,
          "coe to equinoctial");
    check(sidereon_eq2coe(&eq, &coe_from_eq) == SIDEREON_STATUS_OK, "equinoctial to coe");
    check_bits(coe_from_eq.a, W4_PB_EQ_ROUND_A_BITS, "equinoctial a roundtrip");
    check(sidereon_coe2mee(&coe, SIDEREON_RETROGRADE_FACTOR_PROGRADE, &mee) ==
              SIDEREON_STATUS_OK,
          "coe to modified equinoctial");
    check(sidereon_mee2coe(&mee, &coe_from_mee) == SIDEREON_STATUS_OK,
          "modified equinoctial to coe");
    check_bits(coe_from_mee.ecc, W4_PB_MEE_ROUND_ECC_BITS, "modified equinoctial ecc roundtrip");
    check(sidereon_coe2rv(&coe, mu, r, v) == SIDEREON_STATUS_OK, "coe to rv");
    check(sidereon_rv2eq(r, v, mu, SIDEREON_RETROGRADE_FACTOR_PROGRADE, &eq) ==
              SIDEREON_STATUS_OK,
          "rv to equinoctial");
    check(sidereon_eq2rv(&eq, mu, r2, v2) == SIDEREON_STATUS_OK, "equinoctial to rv");
    check_bits(r2[0], W4_PB_EQ_RV_X_BITS, "equinoctial rv x");
    check(sidereon_rv2mee(r, v, mu, SIDEREON_RETROGRADE_FACTOR_PROGRADE, &mee) ==
              SIDEREON_STATUS_OK,
          "rv to modified equinoctial");
    check(sidereon_mee2rv(&mee, mu, r2, v2) == SIDEREON_STATUS_OK, "modified equinoctial to rv");
    check_bits(v2[1], W4_PB_MEE_RV_VY_BITS, "modified equinoctial rv vy");
}

static void test_angles_and_relative(void) {
    double x[3] = {1.0, 0.0, 0.0};
    double y[3] = {0.0, 1.0, 0.0};
    double z[3] = {0.0, 0.0, 1.0};
    double out = 0.0;
    check(sidereon_angular_separation_deg(x, y, &out) == SIDEREON_STATUS_OK,
          "angular separation vectors");
    check_bits(out, W4_PB_SEPARATION_VECTORS_BITS, "angular separation vectors value");
    check(sidereon_angular_separation_coords_deg(0.0, 0.0, 90.0, 0.0, &out) ==
              SIDEREON_STATUS_OK,
          "angular separation coords");
    check_bits(out, W4_PB_SEPARATION_COORDS_BITS, "angular separation coords value");
    check(sidereon_position_angle_deg(0.0, 0.0, 90.0, 0.0, &out) == SIDEREON_STATUS_OK,
          "position angle");
    check_bits(out, W4_PB_POSITION_ANGLE_BITS, "position angle value");
    check(sidereon_beta_angle_deg(z, x, &out) == SIDEREON_STATUS_OK, "beta angle");
    check_bits(out, W4_PB_BETA_ANGLE_BITS, "beta angle value");

    SidereonCartesianState chief = {0};
    chief.position_km[0] = 7000.0;
    chief.velocity_km_s[1] = 7.5;
    SidereonCartesianState deputy = chief;
    deputy.position_km[0] += 1.0;
    deputy.position_km[1] += 2.0;
    deputy.velocity_km_s[1] += 0.01;
    double rotation[9];
    check(sidereon_relative_rotation(SIDEREON_RELATIVE_FRAME_RTN, &chief, rotation, 9) ==
              SIDEREON_STATUS_OK,
          "relative frame rotation");
    check_vec_bits(rotation, W4_PB_RTN_ROTATION_BITS, 9, "relative frame rotation values");
    SidereonCartesianState rel;
    SidereonCartesianState recovered;
    check(sidereon_relative_state(&chief, &deputy, &rel) == SIDEREON_STATUS_OK,
          "relative state");
    check(sidereon_absolute_from_relative(&chief, &rel, &recovered) == SIDEREON_STATUS_OK,
          "absolute from relative");
    check_vec_bits(rel.position_km, W4_PB_REL_POSITION_BITS, 3, "relative state position");
    check_vec_bits(recovered.position_km, W4_PB_RECOVERED_POSITION_BITS, 3,
                   "relative absolute roundtrip");
    double n = 0.0;
    double stm[36];
    check(sidereon_relative_mean_motion_circular(7000.0, &n) == SIDEREON_STATUS_OK,
          "relative mean motion circular");
    check_bits(n, W4_PB_MEAN_MOTION_CIRCULAR_BITS, "relative mean motion circular value");
    check(sidereon_relative_mean_motion_from_state(&chief, &out) == SIDEREON_STATUS_OK,
          "relative mean motion state");
    check_bits(out, W4_PB_MEAN_MOTION_STATE_BITS, "relative mean motion state value");
    check(sidereon_cw_stm(n, 0.0, stm, 36) == SIDEREON_STATUS_OK, "cw stm");
    check_bits(stm[0], W4_PB_CW_STM_00_BITS, "cw stm entry 0");
    check(sidereon_cw_propagate(&rel, n, 0.0, &recovered) == SIDEREON_STATUS_OK,
          "cw propagate");
    check_vec_bits(recovered.position_km, W4_PB_CW_PROPAGATED_POSITION_BITS, 3, "cw zero dt");
}

static void test_observe_and_almanac(SidereonSpk *spk) {
    SidereonGeodeticStation station = {51.4779, 0.0, 0.0};
    const int64_t jan1_2025 = 1735689600000000LL;
    const int64_t feb15_2025 = 1739577600000000LL;
    const int64_t apr1_2025 = 1743465600000000LL;
    SidereonObserveOptions options;
    SidereonBodyObservation obs;
    check(sidereon_observe_options_init(&options) == SIDEREON_STATUS_OK, "observe options init");
    check(sidereon_observe(&station, jan1_2025, SIDEREON_OBSERVE_TARGET_KIND_SUN, NULL, 0, NULL,
                           NULL, &options, &obs) == SIDEREON_STATUS_OK,
          "observe sun");
    check_bits(obs.apparent.right_ascension_deg, W4_PB_SUN_APPARENT_RA_BITS, "observe sun RA");
    check_bits(obs.apparent.distance_km, W4_PB_SUN_APPARENT_DISTANCE_BITS,
               "observe sun distance");
    check(sidereon_observe(&station, jan1_2025, SIDEREON_OBSERVE_TARGET_KIND_MOON, NULL, 0, NULL,
                           NULL, &options, &obs) == SIDEREON_STATUS_OK,
          "observe moon");
    check_bits(obs.horizontal.azimuth_deg, W4_PB_MOON_AZIMUTH_BITS, "observe moon azimuth");
    if (spk) {
        check(sidereon_observe_spk_body(&station, jan1_2025, spk, 4, &obs) ==
                  SIDEREON_STATUS_OK,
              "observe spk body");
        check_bits(obs.astrometric.distance_km, W4_PB_SPK_BODY_ASTROMETRIC_DISTANCE_BITS,
                   "observe spk body distance");
    }

    size_t written = 0;
    size_t required = 0;
    check(sidereon_almanac_seasons(NULL, jan1_2025, apr1_2025, 86400.0, 60.0, NULL, 0,
                                   &written, &required) == SIDEREON_STATUS_OK &&
              required == W4_PB_SEASON_COUNT,
          "almanac seasons query");
    SidereonSeasonEvent seasons[4];
    check(sidereon_almanac_seasons(NULL, jan1_2025, apr1_2025, 86400.0, 60.0, seasons, 4,
                                   &written, &required) == SIDEREON_STATUS_OK &&
              written == W4_PB_SEASON_COUNT &&
              seasons[0].time_unix_us == W4_PB_SEASON0_TIME_UNIX_US,
          "almanac seasons fill");
    check(sidereon_almanac_moon_phases(NULL, jan1_2025, feb15_2025, 21600.0, 60.0, NULL, 0,
                                       &written, &required) == SIDEREON_STATUS_OK &&
              required == W4_PB_MOON_PHASE_COUNT,
          "almanac moon phases query");
    SidereonMoonPhaseEvent phases[8];
    check(sidereon_almanac_moon_phases(NULL, jan1_2025, feb15_2025, 21600.0, 60.0, phases, 8,
                                       &written, &required) == SIDEREON_STATUS_OK &&
              written == W4_PB_MOON_PHASE_COUNT &&
              phases[0].time_unix_us == W4_PB_MOON_PHASE0_TIME_UNIX_US,
          "almanac moon phases fill");
    SidereonPlanetaryEvent planet_events[4];
    check(sidereon_almanac_planetary_events(
              spk, SIDEREON_PLANET_MARS, SIDEREON_PLANETARY_EVENT_KIND_OPPOSITION, jan1_2025,
              feb15_2025, 21600.0, 60.0, planet_events, 4, &written, &required) ==
                  SIDEREON_STATUS_OK &&
              required == W4_PB_PLANETARY_EVENT_COUNT,
          "almanac planetary events");
    SidereonMeridianTransit transits[4];
    check(sidereon_almanac_meridian_transits(NULL, SIDEREON_TRANSIT_BODY_KIND_SUN, 0, &station,
                                             jan1_2025, jan1_2025 + 86400000000LL, 3600.0, 10.0,
                                             transits, 4, &written, &required) ==
              SIDEREON_STATUS_OK &&
              required == W4_PB_TRANSIT_COUNT &&
              transits[0].time_unix_us == W4_PB_TRANSIT0_TIME_UNIX_US,
          "almanac meridian transits");
    SidereonAlmanacEclipseEvent eclipses[4];
    check(sidereon_almanac_lunar_solar_eclipses(NULL, jan1_2025, apr1_2025, 86400.0, 60.0,
                                                eclipses, 4, &written, &required) ==
                  SIDEREON_STATUS_OK &&
              required == W4_PB_ECLIPSE_COUNT,
          "almanac eclipses");
}

static void test_drag_decay(void) {
    SidereonSpaceWeather weather;
    SidereonDragParameters drag;
    check(sidereon_space_weather_default(&weather) == SIDEREON_STATUS_OK, "space weather default");
    check(sidereon_drag_parameters_from_area_mass(2.2, 20.0, 100.0, weather, 90.0, &drag) ==
              SIDEREON_STATUS_OK,
          "drag parameters area mass");
    check_bits(drag.bc_factor_m2_kg, W4_PB_DRAG_BC_FACTOR_BITS, "drag ballistic factor");
    SidereonCartesianState state = {0};
    state.position_km[0] = 6778.0;
    state.velocity_km_s[1] = 7.67;
    double accel[3];
    check(sidereon_drag_force_acceleration(&drag, &state, accel) == SIDEREON_STATUS_OK,
          "drag force acceleration");
    check_vec_bits(accel, W4_PB_DRAG_ACCEL_BITS, 3, "drag force acceleration values");
    SidereonDecayConfig config;
    SidereonDecayEstimate estimate;
    check(sidereon_decay_config_init(&config) == SIDEREON_STATUS_OK, "decay config init");
    config.drag = drag;
    config.reentry_altitude_km = 500.0;
    check(sidereon_estimate_decay(&state, &config, &estimate) == SIDEREON_STATUS_OK,
          "estimate decay initial below threshold");
    check_bits(estimate.time_to_decay_s, W4_PB_DECAY_TIME_BITS, "estimate decay time");
}

static void test_ephemeris_sample(SidereonSp3 *sp3) {
    double t = first_sp3_epoch(sp3);
    const char *sats[] = {"G01"};
    size_t written = 0;
    size_t required = 0;
    check(sidereon_sp3_ephemeris_sample(sp3, sats, 1, t, t, 60.0, NULL, 0, &written,
                                        &required) == SIDEREON_STATUS_OK &&
              required == W4_PB_SAMPLE_ROW_COUNT,
          "sp3 ephemeris sample query");
    SidereonEphemerisSampleRow row;
    check(sidereon_sp3_ephemeris_sample(sp3, sats, 1, t, t, 60.0, &row, 1, &written,
                                        &required) == SIDEREON_STATUS_OK &&
              written == W4_PB_SAMPLE_ROW_COUNT && row.status == W4_PB_SAMPLE_ROW0_STATUS &&
              row.has_position_ecef_m == W4_PB_SAMPLE_ROW0_HAS_POSITION,
          "sp3 ephemeris sample fill");
    check_vec_bits(row.position_ecef_m, W4_PB_SAMPLE_ROW0_POSITION_BITS, 3,
                   "sp3 ephemeris sample position");
}

static void test_terrain(const char *dted_root, const char *dted_tile) {
    SidereonDtedLookupOptions options;
    check(sidereon_dted_lookup_options_init(&options) == SIDEREON_STATUS_OK &&
              options.interpolation == W4_PB_DTED_DEFAULT_INTERPOLATION,
          "dted lookup options init");
    SidereonDtedTerrain *terrain = NULL;
    double h = 0.0;
    check(sidereon_dted_terrain_new(dted_root, &terrain) == SIDEREON_STATUS_OK && terrain != NULL,
          "dted terrain new");
    if (terrain) {
        check(sidereon_dted_terrain_height_m_with_options(terrain, -106.5, 36.5, &options, &h) ==
                  SIDEREON_STATUS_OK,
              "dted terrain height");
        check_bits(h, W4_PB_DTED_HEIGHT_BITS, "dted terrain height value");
        sidereon_dted_terrain_free(terrain);
    }
    SidereonDtedTile *tile = NULL;
    int16_t elev = 0;
    check(sidereon_dted_tile_load(dted_tile, &tile) == SIDEREON_STATUS_OK && tile != NULL,
          "dted tile load");
    if (tile) {
        check(sidereon_dted_tile_get_elevation(tile, -106.5, 36.5, &elev) ==
                      SIDEREON_STATUS_OK &&
                  elev == W4_PB_DTED_TILE_ELEVATION,
              "dted tile elevation");
        sidereon_dted_tile_free(tile);
    }
}

static const uint8_t EDGE_BIA[] =
    "%=BIA 1.00 TST\n"
    "+FILE/REFERENCE\n"
    " DESCRIPTION EDGE CASE PRODUCT\n"
    "-FILE/REFERENCE\n"
    "+BIAS/DESCRIPTION\n"
    " BIAS_MODE ABSOLUTE\n"
    " TIME_SYSTEM G\n"
    " SATELLITE_CLOCK_REFERENCE_OBSERVABLES G C1W C2W\n"
    " SATELLITE_CLOCK_REFERENCE_OBSERVABLES E C1C C5Q\n"
    " OBSERVATION_SAMPLING 30\n"
    " PARAMETER_SPACING 86400\n"
    " DETERMINATION_METHOD TEST\n"
    "-BIAS/DESCRIPTION\n"
    "+BIAS/SOLUTION 11\n"
    "*BIAS SVN_ PRN STATION__ OBS1 OBS2 BIAS_START____ BIAS_END______ UNIT "
    "__ESTIMATED_VALUE____ _STD_DEV___\n"
    " OSB  G063 G             C1C       2020:001:00000 2020:002:00000 ns      "
    "1.000000000000E-01 1.00000E-02\n"
    " OSB  G063 G01           C1C       2020:001:00000 2020:002:00000 ns     "
    "-1.234567890000E+00 2.00000E-02    8.640000000000E-01 1.00000E-02\n"
    " OSB  G063 G01           C1W       2020:001:00000 2020:002:00000 ns      "
    "5.600000000000E-01 2.00000E-02\n"
    " DSB  G063 G01           C1C  C1W  2020:001:00000 2020:002:00000 ns     "
    "-1.794567890000E+00 3.00000E-02\n"
    " ISB  G063 G01           C1C  C2W  2020:001:00000 2020:002:00000 ns      "
    "2.500000000000E-01 4.00000E-02\n"
    " OSB  G063 G01           L1C       2020:001:00000 2020:002:00000 cyc    "
    "-1.050000000000E-01 1.00000E-02\n"
    " OSB       G   ALGO      C1C       2020:001:00000 2020:002:00000 ns      "
    "3.100000000000E+00 5.00000E-02\n"
    " OSB       E   ALGO      C1C       2020:001:00000 2020:002:00000 ns      "
    "4.200000000000E+00 6.00000E-02\n"
    " OSB  G063 G01 ALGO      C1C       2020:001:00000 2020:002:00000 ns      "
    "9.900000000000E+00 7.00000E-02\n"
    " OSB  E011 E11           C1C       2020:001:00000 2020:002:00000 ns      "
    "1.500000000000E+00 2.00000E-02\n"
    " OSB  G063 G01           C2W       2020:002:00000 2020:003:86399 ns     "
    "-3.000000000000E-01 2.00000E-02\n"
    "-BIAS/SOLUTION\n";

static void test_biases(const char *dcb_path, const char *bia_gz_path) {
    /* EDGE_BIA departs from Bias-SINEX 1.00 (a short header line, no %=ENDBIA
     * footer, a count after +BIAS/SOLUTION), so a strict read refuses it and a
     * lenient read keeps every row and reports each departure. */
    SidereonBiasSet *strict = NULL;
    check(!W4_PB_EDGE_STRICT_OK &&
              sidereon_bias_sinex_parse(EDGE_BIA, sizeof(EDGE_BIA) - 1, &strict) ==
                  SIDEREON_STATUS_INVALID_ARGUMENT &&
              strict == NULL,
          "bias sinex strict parse refuses departures");
    SidereonBiasSet *set = NULL;
    check(sidereon_bias_sinex_parse_with_policy(EDGE_BIA, sizeof(EDGE_BIA) - 1,
                                                SIDEREON_BIAS_READ_POLICY_LENIENT,
                                                &set) == SIDEREON_STATUS_OK &&
              set != NULL,
          "bias sinex lenient parse");
    SidereonBiasSet *bad = NULL;
    check(sidereon_bias_sinex_parse_with_policy(EDGE_BIA, sizeof(EDGE_BIA) - 1, 99, &bad) ==
                  SIDEREON_STATUS_INVALID_ARGUMENT &&
              bad == NULL,
          "bias sinex unknown policy");
    sidereon_bias_set_free(bad);
    if (set) {
        size_t count = 0;
        SidereonBiasMode mode = SIDEREON_BIAS_MODE_UNSPECIFIED;
        bool has_scale = false;
        uint32_t scale = 0;
        /* The G01 C1C row carries a slope, whose value refers to the middle of
         * its validity interval (Bias-SINEX 1.00 section 5.1), so the stated
         * value is read there exactly. */
        SidereonBiasEpoch epoch = {2020, 1, 43200};
        SidereonBiasLookup lookup;
        size_t records[4] = {0};
        check(sidereon_bias_set_record_count(set, &count) == SIDEREON_STATUS_OK &&
                  count == W4_PB_EDGE_RECORD_COUNT,
              "bias record count");
        size_t notices = 0;
        check(sidereon_bias_set_notice_count(set, &notices) == SIDEREON_STATUS_OK &&
                  notices == W4_PB_EDGE_NOTICE_COUNT,
              "bias lenient notices");
        /* The product has no %=ENDBIA footer, and its +BIAS/SOLUTION line,
         * line 14 of EDGE_BIA (phaseb_smoke.c, the "+BIAS/SOLUTION 11" line
         * of the literal above), carries a count after the block name. */
        bool missing_footer = false;
        bool block_suffix = false;
        bool text_parts_ok = true;
        for (size_t i = 0; i < notices; i++) {
            SidereonBiasNotice notice;
            check(sidereon_bias_set_notice(set, i, &notice) == SIDEREON_STATUS_OK,
                  "bias notice");
            if (notice.kind != SIDEREON_BIAS_NOTICE_KIND_DEPARTURE) {
                continue;
            }
            if (notice.departure == SIDEREON_BIAS_DEPARTURE_KIND_MISSING_FOOTER) {
                missing_footer = true;
            }
            if (notice.departure == SIDEREON_BIAS_DEPARTURE_KIND_BLOCK_START_SUFFIX &&
                notice.has_line && notice.line == 14) {
                block_suffix = true;
            }
            if (notice.departure == SIDEREON_BIAS_DEPARTURE_KIND_HEADER_LAYOUT) {
                size_t written = 1;
                size_t required = 0;
                text_parts_ok = text_parts_ok &&
                                sidereon_bias_set_notice_text(set, i,
                                                              SIDEREON_BIAS_NOTICE_TEXT_REASON,
                                                              NULL, 0, &written, &required) ==
                                    SIDEREON_STATUS_OK &&
                                written == 0 &&
                                required == W4_PB_EDGE_HEADER_LAYOUT_REASON_LEN;
            }
        }
        check(missing_footer == W4_PB_EDGE_MISSING_FOOTER &&
                  block_suffix == W4_PB_EDGE_HAS_BLOCK_START_SUFFIX && text_parts_ok,
              "bias notice kinds");
        check(sidereon_bias_set_mode(set, &mode, &has_scale, &scale) == SIDEREON_STATUS_OK &&
                  mode == W4_PB_EDGE_MODE && has_scale == W4_PB_EDGE_HAS_TIME_SCALE &&
                  scale == W4_PB_EDGE_TIME_SCALE,
              "bias mode");
        SidereonBiasHeaderInfo header;
        SidereonBiasLineCounts lines;
        SidereonBiasClockReference references[4];
        size_t reference_count = 0;
        size_t reference_total = 0;
        check(sidereon_bias_set_header(set, &header) == SIDEREON_STATUS_OK &&
                  header.has_sinex_header && !header.has_creation_epoch,
              "Bias-SINEX header");
        check(sidereon_bias_set_line_counts(set, &lines) == SIDEREON_STATUS_OK &&
                  lines.records == count && lines.lines > count,
              "Bias-SINEX lines");
        check(sidereon_bias_set_clock_reference(set, references, 4, &reference_count,
                                                &reference_total) == SIDEREON_STATUS_OK &&
                  reference_total == 2 && strcmp(references[0].obs1, "C1W") == 0 &&
                  strcmp(references[0].obs2, "C2W") == 0,
              "observables of the clock reference");
        check(sidereon_bias_set_code_osb_seconds(set, "G01", "C1C", epoch, &lookup, records, 4,
                                                 NULL, 0) == SIDEREON_STATUS_OK &&
                  lookup.status == W4_PB_EDGE_CODE_OSB_STATUS &&
                  lookup.record_count == W4_PB_EDGE_CODE_OSB_RECORD_COUNT &&
                  records[0] == W4_PB_EDGE_CODE_OSB_RECORD0,
              "bias code osb lookup");
        check_bits(lookup.value, W4_PB_EDGE_CODE_OSB_VALUE_BITS, "bias code osb value");
        SidereonBiasRecord record;
        check(sidereon_bias_set_record(set, records[0], &record) == SIDEREON_STATUS_OK &&
                  record.has_slope == W4_PB_EDGE_CODE_OSB_RECORD_HAS_SLOPE &&
                  record.family == W4_PB_EDGE_CODE_OSB_RECORD_FAMILY &&
                  record.unit == W4_PB_EDGE_CODE_OSB_RECORD_UNIT &&
                  record.has_line == W4_PB_EDGE_CODE_OSB_RECORD_HAS_LINE,
              "bias code osb source record");
        check(sidereon_bias_set_phase_osb_cycles(set, "G01", "L1C", epoch, false, 0.0, &lookup,
                                                 NULL, 0, NULL, 0) == SIDEREON_STATUS_OK &&
                  lookup.status == W4_PB_EDGE_PHASE_OSB_STATUS,
              "bias phase osb lookup");
        check_bits(lookup.value, W4_PB_EDGE_PHASE_OSB_VALUE_BITS, "bias phase osb value");
        check(sidereon_bias_set_code_dsb_seconds(set, "G01", "C1C", "C1W", epoch, &lookup, NULL,
                                                 0, NULL, 0) == SIDEREON_STATUS_OK &&
                  lookup.status == W4_PB_EDGE_CODE_DSB_STATUS,
              "bias code dsb lookup");
        check_bits(lookup.value, W4_PB_EDGE_CODE_DSB_VALUE_BITS, "bias code dsb value");
        /* A satellite no row names falls back to its system's row: the
         * lookup checks the satellite target before the system target. */
        check(sidereon_bias_set_code_osb_seconds(set, "G02", "C1C", epoch, &lookup, NULL, 0,
                                                 NULL, 0) == SIDEREON_STATUS_OK &&
                  lookup.status == W4_PB_EDGE_CODE_OSB_G02_C1C_STATUS,
              "bias code osb system fallback");
        check_bits(lookup.value, W4_PB_EDGE_CODE_OSB_G02_C1C_VALUE_BITS,
                   "bias code osb system value");
        /* No satellite or system row covers G02 C1W. */
        check(sidereon_bias_set_code_osb_seconds(set, "G02", "C1W", epoch, &lookup, NULL, 0,
                                                 NULL, 0) == SIDEREON_STATUS_OK &&
                  lookup.status == W4_PB_EDGE_CODE_OSB_G02_C1W_STATUS,
              "bias code osb absent");
        /* The product states GPS time. The same scale gives the same values. */
        check(sidereon_bias_set_code_osb_seconds_in_time_scale(
                  set, "G01", "C1C", epoch, SIDEREON_TIME_SCALE_GPST, &lookup, NULL, 0, NULL, 0) ==
                      SIDEREON_STATUS_OK &&
                  lookup.status == SIDEREON_BIAS_LOOKUP_STATUS_AVAILABLE,
              "bias code osb in GPST");
        check_bits(lookup.value, W4_PB_EDGE_CODE_OSB_VALUE_BITS, "bias code osb value in GPST");
        check(sidereon_bias_set_phase_osb_cycles_in_time_scale(
                  set, "G01", "L1C", epoch, SIDEREON_TIME_SCALE_GPST, false, 0.0, &lookup, NULL, 0,
                  NULL, 0) == SIDEREON_STATUS_OK,
              "bias phase osb in GPST");
        check_bits(lookup.value, W4_PB_EDGE_PHASE_OSB_VALUE_BITS, "bias phase osb value in GPST");
        check(sidereon_bias_set_code_dsb_seconds_in_time_scale(
                  set, "G01", "C1C", "C1W", epoch, SIDEREON_TIME_SCALE_GPST, &lookup, NULL, 0,
                  NULL, 0) == SIDEREON_STATUS_OK,
              "bias code dsb in GPST");
        check_bits(lookup.value, W4_PB_EDGE_CODE_DSB_VALUE_BITS, "bias code dsb value in GPST");
        /* Another scale is not converted. */
        check(sidereon_bias_set_code_osb_seconds_in_time_scale(
                  set, "G01", "C1C", epoch, SIDEREON_TIME_SCALE_UTC, &lookup, NULL, 0, NULL, 0) ==
                      SIDEREON_STATUS_OK &&
                  lookup.status == SIDEREON_BIAS_LOOKUP_STATUS_UNSUPPORTED_SCALE &&
                  lookup.has_product_time_scale &&
                  lookup.product_time_scale == SIDEREON_TIME_SCALE_GPST &&
                  lookup.has_query_time_scale &&
                  lookup.query_time_scale == SIDEREON_TIME_SCALE_UTC,
              "bias code osb in UTC");
        check(sidereon_bias_set_code_osb_seconds_in_time_scale(set, "G01", "C1C", epoch, 99,
                                                               &lookup, NULL, 0, NULL, 0) ==
                  SIDEREON_STATUS_INVALID_ARGUMENT,
              "bias unknown time scale");
        sidereon_bias_set_free(set);
    }

    SidereonCodeDcbOptions opts;
    memset(&opts, 0xff, sizeof(opts));
    check(sidereon_code_dcb_options_init(NULL) == SIDEREON_STATUS_NULL_POINTER &&
              sidereon_code_dcb_options_init(&opts) == SIDEREON_STATUS_OK && opts.obs1 == NULL &&
              opts.obs2 == NULL && opts.year == 0 && opts.month == 0 &&
              opts.time_scale == SIDEREON_TIME_SCALE_GPST && !opts.has_receiver_system &&
              opts.receiver_system == 0,
          "code dcb options init");
    opts.obs1 = "P1";
    opts.obs2 = "C1";
    opts.year = 2026;
    opts.month = 6;
    SidereonBiasSet *dcb = NULL;
    check(sidereon_code_dcb_load(dcb_path, &opts, &dcb) == SIDEREON_STATUS_OK && dcb != NULL,
          "code dcb load");
    if (dcb) {
        SidereonBiasEpoch epoch = {2026, 153, 0};
        SidereonBiasLookup lookup;
        check(sidereon_bias_set_code_dsb_seconds(dcb, "G01", "C1W", "C1C", epoch, &lookup, NULL,
                                                 0, NULL, 0) == SIDEREON_STATUS_OK &&
                  lookup.status == W4_PB_DCB_CODE_DSB_STATUS,
              "code dcb lookup");
        check_bits(lookup.value, W4_PB_DCB_CODE_DSB_VALUE_BITS, "code dcb value");
        check(sidereon_bias_set_code_dsb_seconds_in_time_scale(
                  dcb, "G01", "C1W", "C1C", epoch, SIDEREON_TIME_SCALE_GPST, &lookup, NULL, 0, NULL,
                  0) == SIDEREON_STATUS_OK &&
                  lookup.status == SIDEREON_BIAS_LOOKUP_STATUS_AVAILABLE,
              "code dcb lookup in GPS time");
        sidereon_bias_set_free(dcb);
    }
    SidereonBiasSet *dcb_policy = NULL;
    check(W4_PB_DCB_STRICT_OK &&
              sidereon_code_dcb_load_with_policy(dcb_path, &opts, SIDEREON_BIAS_READ_POLICY_STRICT,
                                                 &dcb_policy) == SIDEREON_STATUS_OK &&
              dcb_policy != NULL,
          "code dcb load with policy");
    sidereon_bias_set_free(dcb_policy);

    SidereonBiasSet *lossy = NULL;
    check(sidereon_bias_sinex_load_with_policy(bia_gz_path, SIDEREON_BIAS_READ_POLICY_LENIENT,
                                               &lossy) == SIDEREON_STATUS_OK &&
              lossy != NULL,
          "bias sinex gz lenient load");
    if (lossy) {
        size_t count = 0;
        size_t notices = 0;
        SidereonBiasMode mode = SIDEREON_BIAS_MODE_UNSPECIFIED;
        bool has_scale = false;
        uint32_t scale = 0;
        check(sidereon_bias_set_record_count(lossy, &count) == SIDEREON_STATUS_OK &&
                  count == W4_PB_GZ_RECORD_COUNT,
              "bias sinex gz record count");
        check(sidereon_bias_set_notice_count(lossy, &notices) == SIDEREON_STATUS_OK &&
                  notices == W4_PB_GZ_NOTICE_COUNT,
              "bias sinex gz notice count");
        check(sidereon_bias_set_mode(lossy, &mode, &has_scale, &scale) == SIDEREON_STATUS_OK &&
                  mode == W4_PB_GZ_MODE,
              "bias sinex gz mode");
    }
    sidereon_bias_set_free(lossy);
}

static void test_sbas(void) {
    static const char *const hex =
        "5366819010029EE7ED83018202819BBE1A08BF8008FFA00000004066C0";
    uint8_t body[29];
    size_t body_len = hex_to_bytes(hex, body, sizeof(body));
    check(body_len == sizeof(body), "sbas hex decode");
    SidereonSbasBlock *block = NULL;
    SidereonSbasMessageInfo info;
    check(sidereon_sbas_block_decode(body, body_len, SIDEREON_SBAS_WIRE_FORM_BODY226, &block) ==
              SIDEREON_STATUS_OK &&
              block != NULL,
          "sbas block decode");
    if (block) {
        check(sidereon_sbas_block_info(block, &info) == SIDEREON_STATUS_OK &&
                  info.kind == W4_PB_SBAS_KIND &&
                  info.long_term_count == W4_PB_SBAS_LONG_TERM_COUNT,
              "sbas block info");
        uint8_t encoded[29];
        size_t written = 0;
        size_t required = 0;
        check(sidereon_sbas_block_encode(block, encoded, sizeof(encoded), &written, &required) ==
                  SIDEREON_STATUS_OK &&
                  written == sizeof(encoded) && required == sizeof(encoded) &&
                  memcmp(encoded, body, sizeof(encoded)) == 0,
              "sbas block encode");
        SidereonSbasCorrectionStore *store = NULL;
        check(sidereon_sbas_store_new(&store) == SIDEREON_STATUS_OK && store != NULL,
              "sbas store new");
        if (store) {
            SidereonGnssWeekTow epoch = {SIDEREON_TIME_SCALE_GPST, 2400, 20.0};
            check(W4_PB_SBAS_INGEST_OK &&
                      sidereon_sbas_store_ingest(store, block, "S20", &epoch) ==
                          SIDEREON_STATUS_OK,
                  "sbas store ingest");
            bool present = true;
            SidereonSatelliteToken geo;
            check(sidereon_sbas_store_preferred_geo(store, 0.0, &present, &geo) ==
                          SIDEREON_STATUS_OK &&
                      present == W4_PB_SBAS_PREFERRED_GEO_PRESENT,
                  "sbas preferred geo");
            sidereon_sbas_store_free(store);
        }
        sidereon_sbas_block_free(block);
    }
}

static void test_ssr(void) {
    static const char *const hex =
        "d3003c4245438a3040000827968003270026dffea30000f7fff6ffff0000530000000000003e87fff8effc94002c7ffff57fffc80003004128000000000000625cf0";
    uint8_t frame[256];
    size_t frame_len = hex_to_bytes(hex, frame, sizeof(frame));
    check(frame_len > 0, "ssr hex decode");
    SidereonRtcmMessages *messages = NULL;
    check(sidereon_rtcm_decode_messages(frame, frame_len, &messages) == SIDEREON_STATUS_OK &&
              messages != NULL,
          "ssr rtcm decode");
    if (messages) {
        size_t count = 0;
        uint32_t kind = 0;
        uint16_t number = 0;
        SidereonRtcmSsrInfo info;
        size_t written = 0;
        size_t required = 0;
        check(sidereon_rtcm_messages_count(messages, &count) == SIDEREON_STATUS_OK &&
                  count == W4_PB_RTCM_MESSAGE_COUNT,
              "ssr rtcm count");
        check(sidereon_rtcm_message_kind(messages, 0, &kind, &number) == SIDEREON_STATUS_OK &&
                  kind == W4_PB_RTCM_MESSAGE0_KIND && number == W4_PB_RTCM_MESSAGE0_NUMBER,
              "ssr rtcm kind");
        check(sidereon_rtcm_message_ssr_info(messages, 0, &info) == SIDEREON_STATUS_OK &&
                  info.kind == W4_PB_SSR_KIND && info.orbit_count == W4_PB_SSR_ORBIT_COUNT &&
                  info.clock_count == W4_PB_SSR_CLOCK_COUNT,
              "ssr info");
        SidereonRtcmSsrOrbitRecord orbits[4];
        SidereonRtcmSsrClockRecord clocks[4];
        check(sidereon_rtcm_message_ssr_orbits(messages, 0, orbits, 4, &written, &required) ==
                  SIDEREON_STATUS_OK &&
                  required == W4_PB_SSR_ORBIT_COUNT,
              "ssr orbit rows");
        check(sidereon_rtcm_message_ssr_clocks(messages, 0, clocks, 4, &written, &required) ==
                  SIDEREON_STATUS_OK &&
                  required == W4_PB_SSR_CLOCK_COUNT,
              "ssr clock rows");
        SidereonSsrCorrectionStore *store = NULL;
        SidereonGnssWeekTow epoch = {SIDEREON_TIME_SCALE_GPST, 2425, 344970.0};
        check(sidereon_ssr_store_from_rtcm(frame, frame_len, &epoch, &store) ==
                  SIDEREON_STATUS_OK &&
                  store != NULL,
              "ssr store from rtcm");
        if (store) {
            bool present = false;
            SidereonSsrOrbitCorrection orbit;
            SidereonSsrClockCorrection clock;
            check(sidereon_ssr_store_orbit(store, "G30", &present, &orbit) ==
                      SIDEREON_STATUS_OK &&
                      present == W4_PB_SSR_G30_ORBIT_PRESENT,
                  "ssr store orbit");
            check_bits(orbit.radial_m, W4_PB_SSR_G30_RADIAL_BITS, "ssr store orbit radial");
            SidereonSsrOrbitCorrection full_orbit;
            SidereonSsrOrbitMetadata orbit_metadata;
            bool full_present = false;
            check(sidereon_ssr_store_orbit_full(store, "G30", &full_present, &full_orbit,
                                                &orbit_metadata) == SIDEREON_STATUS_OK &&
                      full_present == W4_PB_SSR_G30_ORBIT_PRESENT &&
                      full_orbit.source == orbit.source &&
                      full_orbit.provider_id == orbit.provider_id &&
                      full_orbit.solution_id == orbit.solution_id &&
                      full_orbit.has_nav_message == orbit.has_nav_message &&
                      full_orbit.has_nav_message_index == orbit.has_nav_message_index &&
                      full_orbit.iode == orbit.iode && full_orbit.iod_ssr == orbit.iod_ssr &&
                      full_orbit.crs_regional == orbit.crs_regional &&
                      full_orbit.reference_point == orbit.reference_point &&
                      full_orbit.radial_m == orbit.radial_m &&
                      full_orbit.along_m == orbit.along_m && full_orbit.cross_m == orbit.cross_m &&
                      full_orbit.radial_rate_m_s == orbit.radial_rate_m_s &&
                      full_orbit.along_rate_m_s == orbit.along_rate_m_s &&
                      full_orbit.cross_rate_m_s == orbit.cross_rate_m_s &&
                      full_orbit.ref_epoch_j2000_s == orbit.ref_epoch_j2000_s &&
                      full_orbit.update_interval_s == orbit.update_interval_s &&
                      !orbit_metadata.has_iod_crc && orbit_metadata.iod_crc == 0 &&
                      orbit_metadata.basis == 0 &&
                      fabs(orbit_metadata.transmitted_epoch_j2000_s -
                           (full_orbit.ref_epoch_j2000_s - full_orbit.update_interval_s / 2.0)) <
                          1e-9,
                  "ssr store full orbit metadata");
            check(sidereon_ssr_store_clock(store, "G30", &present, &clock) ==
                      SIDEREON_STATUS_OK &&
                      present == W4_PB_SSR_G30_CLOCK_PRESENT,
                  "ssr store clock");
            check_bits(clock.c0_m, W4_PB_SSR_G30_C0_BITS, "ssr store clock c0");
            SidereonSsrClockCorrection full_clock;
            SidereonSsrClockMetadata clock_metadata;
            bool full_clock_present = false;
            check(sidereon_ssr_store_clock_full(store, "G30", &full_clock_present,
                                                &full_clock, &clock_metadata) == SIDEREON_STATUS_OK &&
                      full_clock_present == W4_PB_SSR_G30_CLOCK_PRESENT &&
                      full_clock.source == clock.source &&
                      full_clock.provider_id == clock.provider_id &&
                      full_clock.solution_id == clock.solution_id &&
                      full_clock.has_nav_message == clock.has_nav_message &&
                      full_clock.has_nav_message_index == clock.has_nav_message_index &&
                      full_clock.iod_ssr == clock.iod_ssr &&
                      full_clock.c0_m == clock.c0_m && full_clock.c1_m_s == clock.c1_m_s &&
                      full_clock.c2_m_s2 == clock.c2_m_s2 &&
                      full_clock.ref_epoch_j2000_s == clock.ref_epoch_j2000_s &&
                      full_clock.update_interval_s == clock.update_interval_s &&
                      full_clock.has_high_rate == clock.has_high_rate &&
                      full_clock.high_rate_c0_m == clock.high_rate_c0_m &&
                      full_clock.high_rate_ref_epoch_j2000_s == clock.high_rate_ref_epoch_j2000_s &&
                      full_clock.high_rate_update_interval_s == clock.high_rate_update_interval_s &&
                      fabs(clock_metadata.transmitted_epoch_j2000_s -
                           (full_clock.ref_epoch_j2000_s - full_clock.update_interval_s / 2.0)) <
                          1e-9 &&
                      clock_metadata.high_rate_transmitted_epoch_j2000_s == 0.0,
                  "ssr store full clock metadata");
            sidereon_ssr_store_free(store);
        }
        SidereonSsrCorrectionStore *read_store = NULL;
        SidereonRtcmStreamDiagnostics *read_diagnostics = NULL;
        SidereonSsrIngestRefusals *refusals = NULL;
        size_t trailing = 1;
        check(sidereon_ssr_store_from_rtcm_reading(frame, frame_len, &epoch, &read_store,
                                                   &read_diagnostics, &trailing, &refusals) ==
                      SIDEREON_STATUS_OK &&
                  read_store != NULL && read_diagnostics != NULL && refusals != NULL &&
                  trailing == W4_PB_SSR_READING_TRAILING,
              "ssr store from rtcm, reading");
        size_t refusal_count = 1;
        check(refusals != NULL &&
                  sidereon_ssr_ingest_refusals_count(refusals, &refusal_count) ==
                      SIDEREON_STATUS_OK &&
                  refusal_count == W4_PB_SSR_READING_REFUSALS,
              "ssr reading ingest refusals");
        if (read_store) {
            bool present = false;
            SidereonSsrOrbitCorrection orbit;
            check(sidereon_ssr_store_orbit(read_store, "G30", &present, &orbit) ==
                          SIDEREON_STATUS_OK &&
                      present == W4_PB_SSR_READING_G30_ORBIT_PRESENT &&
                      orbit.has_nav_message == W4_PB_SSR_READING_G30_HAS_NAV_MESSAGE,
                  "ssr reading store orbit");
        }
        sidereon_ssr_store_free(read_store);
        sidereon_rtcm_stream_diagnostics_free(read_diagnostics);
        sidereon_ssr_ingest_refusals_free(refusals);
        /* One byte short of the frame: the strict build refuses it. */
        SidereonSsrCorrectionStore *short_store = NULL;
        check(!W4_PB_SSR_STRICT_PARTIAL_OK &&
                  sidereon_ssr_store_from_rtcm(frame, frame_len - 1, &epoch, &short_store) ==
                      SIDEREON_STATUS_INVALID_ARGUMENT &&
                  short_store == NULL,
              "ssr strict store refuses a partial frame");
        SidereonSsrCorrectionStore *empty = NULL;
        check(sidereon_ssr_store_new(SIDEREON_SSR_REFERENCE_POINT_CENTER_OF_MASS, &empty) ==
                  SIDEREON_STATUS_OK &&
                  empty != NULL,
              "ssr empty store new");
        if (empty) {
            bool orbit_present = true;
            SidereonSsrOrbitCorrection orbit;
            SidereonSsrOrbitMetadata orbit_metadata;
            memset(&orbit, 0xa5, sizeof(orbit));
            memset(&orbit_metadata, 0xa5, sizeof(orbit_metadata));
            check(sidereon_ssr_store_orbit_full(empty, "G01", &orbit_present, &orbit,
                                                &orbit_metadata) == SIDEREON_STATUS_OK &&
                      !orbit_present && orbit.source == 0 && orbit.provider_id == 0 &&
                      orbit.solution_id == 0 && !orbit.has_nav_message &&
                      orbit.has_nav_message_index == 0 && orbit.iode == 0 && orbit.iod_ssr == 0 &&
                      !orbit.crs_regional &&
                      orbit.reference_point == SIDEREON_SSR_REFERENCE_POINT_CENTER_OF_MASS &&
                      orbit.radial_m == 0.0 && orbit.along_m == 0.0 && orbit.cross_m == 0.0 &&
                      orbit.radial_rate_m_s == 0.0 && orbit.along_rate_m_s == 0.0 &&
                      orbit.cross_rate_m_s == 0.0 && orbit.ref_epoch_j2000_s == 0.0 &&
                      orbit.update_interval_s == 0.0 && !orbit_metadata.has_iod_crc &&
                      orbit_metadata.iod_crc == 0 && orbit_metadata.basis == 0 &&
                      orbit_metadata.transmitted_epoch_j2000_s == 0.0,
                  "ssr empty full orbit outputs");
            bool clock_present = true;
            SidereonSsrClockCorrection clock;
            SidereonSsrClockMetadata clock_metadata;
            memset(&clock, 0xa5, sizeof(clock));
            memset(&clock_metadata, 0xa5, sizeof(clock_metadata));
            check(sidereon_ssr_store_clock_full(empty, "G01", &clock_present, &clock,
                                                &clock_metadata) == SIDEREON_STATUS_OK &&
                      !clock_present && clock.source == 0 && clock.provider_id == 0 &&
                      clock.solution_id == 0 && !clock.has_nav_message &&
                      clock.has_nav_message_index == 0 && clock.iod_ssr == 0 &&
                      clock.c0_m == 0.0 && clock.c1_m_s == 0.0 && clock.c2_m_s2 == 0.0 &&
                      clock.ref_epoch_j2000_s == 0.0 && clock.update_interval_s == 0.0 &&
                      !clock.has_high_rate && clock.high_rate_c0_m == 0.0 &&
                      clock.high_rate_ref_epoch_j2000_s == 0.0 &&
                      clock.high_rate_update_interval_s == 0.0 &&
                      clock_metadata.transmitted_epoch_j2000_s == 0.0 &&
                      clock_metadata.high_rate_transmitted_epoch_j2000_s == 0.0,
                  "ssr empty full clock outputs");
        }
        sidereon_ssr_store_free(empty);

        const uint8_t sbas_crc_frame[] = {
            0xd3, 0x00, 0x1d, 0x4e, 0x4a, 0xbc, 0xde, 0x3e, 0x44, 0x8d,
            0x10, 0x10, 0xea, 0xac, 0xa8, 0x64, 0x3f, 0xe7, 0xe3, 0x81,
            0x81, 0xcf, 0xd2, 0x30, 0x7f, 0xec, 0xb8, 0x02, 0x69, 0x7f,
            0x6d, 0x70, 0x41, 0x4f, 0xf7,
        };
        SidereonGnssWeekTow sbas_epoch = {SIDEREON_TIME_SCALE_GPST, 2400, 100000.0};
        SidereonSsrCorrectionStore *sbas_store = NULL;
        check(sidereon_ssr_store_from_rtcm(sbas_crc_frame, sizeof(sbas_crc_frame),
                                            &sbas_epoch, &sbas_store) == SIDEREON_STATUS_OK &&
                  sbas_store != NULL,
              "ssr SBAS CRC fixture store");
        if (sbas_store) {
            bool sbas_present = false;
            SidereonSsrOrbitCorrection sbas_orbit;
            SidereonSsrOrbitMetadata sbas_metadata;
            check(sidereon_ssr_store_orbit_full(sbas_store, "S22", &sbas_present,
                                                &sbas_orbit, &sbas_metadata) == SIDEREON_STATUS_OK &&
                      sbas_present && sbas_orbit.source == 0 &&
                      sbas_orbit.provider_id == 0x1234 && sbas_orbit.solution_id == 4 &&
                      sbas_orbit.iode == 0x155 && sbas_orbit.iod_ssr == 9 &&
                      sbas_orbit.crs_regional && !sbas_orbit.has_nav_message &&
                      sbas_metadata.has_iod_crc && sbas_metadata.iod_crc == 0x654321 &&
                      sbas_metadata.basis == 0 &&
                      fabs(sbas_orbit.radial_m - 1.2345) < 1e-12 &&
                      fabs(sbas_orbit.along_m + 4.938) < 1e-12 &&
                      fabs(sbas_orbit.cross_m - 9.3824) < 1e-12 &&
                      fabs(sbas_metadata.transmitted_epoch_j2000_s - 820855710.0) < 1e-9 &&
                      fabs(sbas_orbit.ref_epoch_j2000_s - 820855715.0) < 1e-9 &&
                      sbas_orbit.update_interval_s == 10.0,
                  "ssr SBAS full orbit metadata");
        }
        sidereon_ssr_store_free(sbas_store);

        const uint8_t igs_4076_base_frame[] = {
            0xd3, 0x00, 0x24, 0xfe, 0xc2, 0x2e, 0x30, 0xd4, 0x00, 0x60, 0x12,
            0x37, 0x02, 0x08, 0x8f, 0xff, 0xff, 0xa0, 0x00, 0x09, 0xff, 0xff,
            0x60, 0x00, 0x06, 0xff, 0xff, 0x20, 0x00, 0x23, 0xff, 0xff, 0x60,
            0x00, 0x0a, 0x7f, 0xff, 0xfe, 0x20, 0x48, 0x21, 0x65,
        };
        const uint8_t igs_4076_high_rate_frame[] = {
            0xd3, 0x00, 0x0e, 0xfe, 0xc2, 0x30, 0x30, 0xd4, 0x00, 0x60,
            0x12, 0x37, 0x04, 0x10, 0x00, 0x13, 0x40, 0x49, 0x58, 0x67,
        };
        uint8_t igs_4076_frames[sizeof(igs_4076_base_frame) +
                                sizeof(igs_4076_high_rate_frame)];
        memcpy(igs_4076_frames, igs_4076_base_frame, sizeof(igs_4076_base_frame));
        memcpy(igs_4076_frames + sizeof(igs_4076_base_frame),
               igs_4076_high_rate_frame, sizeof(igs_4076_high_rate_frame));
        SidereonGnssWeekTow igs_epoch = {SIDEREON_TIME_SCALE_GPST, 2400, 100000.0};
        SidereonSsrCorrectionStore *igs_store = NULL;
        check(sidereon_ssr_store_from_rtcm(igs_4076_frames, sizeof(igs_4076_frames),
                                           &igs_epoch, &igs_store) == SIDEREON_STATUS_OK &&
                  igs_store != NULL,
              "ssr 4076 IGS store from public RTCM frames");
        if (igs_store) {
            bool orbit_present = false;
            SidereonSsrOrbitCorrection orbit;
            SidereonSsrOrbitMetadata orbit_metadata;
            check(sidereon_ssr_store_orbit_full(igs_store, "G01", &orbit_present,
                                                &orbit, &orbit_metadata) == SIDEREON_STATUS_OK &&
                      orbit_present && orbit.source == 2 && orbit.provider_id == 0x123 &&
                      orbit.solution_id == 7 && orbit.has_nav_message &&
                      orbit.has_nav_message_index == 0 && orbit.iode == 17 && orbit.iod_ssr == 6 &&
                      !orbit.crs_regional &&
                      orbit.reference_point == SIDEREON_SSR_REFERENCE_POINT_ANTENNA_PHASE_CENTER &&
                      fabs(orbit.radial_m - 0.0003) < 1e-15 &&
                      fabs(orbit.along_m + 0.0016) < 1e-15 &&
                      fabs(orbit.cross_m - 0.002) < 1e-15 &&
                      fabs(orbit.radial_rate_m_s + 0.000006) < 1e-15 &&
                      fabs(orbit.along_rate_m_s - 0.000028) < 1e-15 &&
                      fabs(orbit.cross_rate_m_s + 0.000032) < 1e-15 &&
                      orbit.ref_epoch_j2000_s == 820856800.0 &&
                      orbit.update_interval_s == 1.0 &&
                      !orbit_metadata.has_iod_crc && orbit_metadata.iod_crc == 0 &&
                      orbit_metadata.basis == 0 &&
                      orbit_metadata.transmitted_epoch_j2000_s == 820856800.0,
                  "ssr 4076 IGS full orbit");
            bool clock_present = false;
            SidereonSsrClockCorrection clock;
            SidereonSsrClockMetadata clock_metadata;
            check(sidereon_ssr_store_clock_full(igs_store, "G01", &clock_present,
                                                &clock, &clock_metadata) == SIDEREON_STATUS_OK &&
                      clock_present && clock.source == 2 && clock.provider_id == 0x123 &&
                      clock.solution_id == 7 && clock.has_nav_message &&
                      clock.has_nav_message_index == 0 && clock.iod_ssr == 6 &&
                      fabs(clock.c0_m + 0.001) < 1e-15 &&
                      fabs(clock.c1_m_s - 0.00002) < 1e-15 &&
                      fabs(clock.c2_m_s2 + 0.0000006) < 1e-15 &&
                      clock.ref_epoch_j2000_s == 820856800.0 && clock.update_interval_s == 1.0 &&
                      clock.has_high_rate && fabs(clock.high_rate_c0_m - 0.0077) < 1e-15 &&
                      clock.high_rate_ref_epoch_j2000_s == 820856800.0 &&
                      clock.high_rate_update_interval_s == 1.0 &&
                      clock_metadata.transmitted_epoch_j2000_s == 820856800.0 &&
                      clock_metadata.high_rate_transmitted_epoch_j2000_s == 820856800.0,
                  "ssr 4076 IGS full clock and attached high-rate");
        }
        sidereon_ssr_store_free(igs_store);
        sidereon_rtcm_messages_free(messages);
    }
}

int main(int argc, char **argv) {
    if (argc != 7) {
        fprintf(stderr,
                "usage: %s <sp3> <spk> <dted-root> <dted-tile> <dcb> <bia-gz>\n",
                argv[0]);
        return 2;
    }

    SidereonSp3 *sp3 = load_sp3(argv[1]);
    SidereonSpk *spk = load_spk(argv[2]);

    test_labels();
    test_anomaly_and_equinoctial();
    test_angles_and_relative();
    test_observe_and_almanac(spk);
    test_drag_decay();
    if (sp3) {
        test_ephemeris_sample(sp3);
    }
    test_terrain(argv[3], argv[4]);
    test_biases(argv[5], argv[6]);
    test_sbas();
    test_ssr();

    sidereon_spk_free(spk);
    sidereon_sp3_free(sp3);

    if (failures != 0) {
        fprintf(stderr, "phaseb_smoke: %d failure(s)\n", failures);
        return 1;
    }
    printf("phaseb_smoke: OK\n");
    return 0;
}
