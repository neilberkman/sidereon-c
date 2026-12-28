/*
 * Events and accelerations of functions of the caller, a gravity field from coefficients,
 * the composition of the atmosphere, NMEA sentences, a sourcetable, a fence and a signal of
 * two parts.
 */
#include <math.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

#include "sidereon.h"

#define MAX_ROWS 8
#define MU_KM3_S2 398600.4415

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

typedef struct {
    double rate;
    int calls_left;
} Wave;

static int32_t wave_value(void *user_data, double time_s, double *out_value) {
    Wave *wave = user_data;
    if (wave->calls_left-- == 0) {
        return 3;
    }
    *out_value = sin(wave->rate * time_s);
    return 0;
}

static int32_t wave_is_positive(void *user_data, double time_s, bool *out_state) {
    const Wave *wave = user_data;
    *out_state = sin(wave->rate * time_s) >= 0.0;
    return 0;
}

static void events(void) {
    const SidereonEventWindow window = {
        .start_s = 0.0, .end_s = 10.0, .step_s = 0.5, .time_tolerance_s = 1.0e-6};
    const double pi = acos(-1.0);
    Wave wave = {.rate = 1.0, .calls_left = 100000};
    SidereonEventCrossing crossings[MAX_ROWS];
    SidereonEventExtremum extrema[MAX_ROWS];
    SidereonEventStateChange changes[MAX_ROWS];
    size_t written = 0;
    size_t required = 0;
    ok(sidereon_event_find_crossings(wave_value, &wave, &window, 0.5, crossings, MAX_ROWS, &written,
                                     &required),
       "crossings");
    check(written == 4 && crossings[0].direction == SIDEREON_EVENT_CROSSING_DIRECTION_RISING &&
              fabs(crossings[0].time_s - pi / 6.0) < 1.0e-5,
          "the first crossing");
    ok(sidereon_event_find_extrema(wave_value, &wave, &window, extrema, MAX_ROWS, &written,
                                   &required),
       "extrema");
    check(written == 3 && extrema[1].kind == SIDEREON_EVENT_EXTREMUM_KIND_MINIMUM, "a minimum");
    ok(sidereon_event_find_state_changes(wave_is_positive, &wave, &window, changes, MAX_ROWS,
                                         &written, &required),
       "state changes");
    check(written == 3 && changes[0].previous_state && !changes[0].next_state, "a change");
    double time_s = 0.0;
    ok(sidereon_event_bisect(wave_value, &wave, 3.0, 4.0, 1.0e-9, &time_s), "bisection");
    check(fabs(time_s - pi) < 1.0e-9, "the zero");

    wave.calls_left = 5;
    check(sidereon_event_find_crossings(wave_value, &wave, &window, 0.5, crossings, MAX_ROWS,
                                        &written, &required) == SIDEREON_STATUS_INVALID_ARGUMENT,
          "a function that gives up");
    char message[256] = {0};
    sidereon_last_error_message(message, sizeof(message));
    check(strstr(message, "function returned 3") != NULL, "its return value in the message");
}

static int32_t two_body(void *user_data, const SidereonCartesianState *state,
                        const double *parameters, size_t parameter_count,
                        double *out_acceleration_km_s2) {
    (void)parameters;
    (void)parameter_count;
    const double mu = *(const double *)user_data;
    const double *p = state->position_km;
    const double r = sqrt(p[0] * p[0] + p[1] * p[1] + p[2] * p[2]);
    for (int axis = 0; axis < 3; axis++) {
        out_acceleration_km_s2[axis] = -mu * p[axis] / (r * r * r);
    }
    return 0;
}

static void forces(void) {
    double mu = MU_KM3_S2;
    const SidereonCartesianState state = {.position_km = {7000.0, 0.0, 0.0},
                                          .velocity_km_s = {0.0, 7.5, 0.0}};
    SidereonAccelerationPartials partials;
    ok(sidereon_acceleration_difference_quotient_partials(two_body, &mu, &state, NULL, 0,
                                                          &partials),
       "difference quotients");
    const double expected = 2.0 * mu / (7000.0 * 7000.0 * 7000.0);
    check(fabs(partials.wrt_position[0] / expected - 1.0) < 1.0e-6, "the radial derivative");

    const SidereonSphericalHarmonicCoefficient j2 = {
        .degree = 2, .order = 0, .c = -4.84165371736e-4, .s = 0.0};
    SidereonSphericalHarmonicGravity *gravity = NULL;
    ok(sidereon_spherical_harmonic_gravity_from_coefficients(
           mu, 6378.1363, 2, 0, &j2, 1, SIDEREON_GRAVITY_TIDE_SYSTEM_TIDE_FREE, &gravity),
       "a field of one coefficient");
    SidereonSolidEarthTideOptions options;
    ok(sidereon_solid_earth_tide_options_for_geopotential(gravity, &options), "its tides");
    check(options.reference_radius_km == 6378.1363, "the radius of the field");
    SidereonIers2010EopSample samples[2] = {
        {.mjd_utc = 59025, .xp_arcsec = 0.1, .yp_arcsec = 0.2, .ut1_minus_utc_s = -0.2}};
    samples[1] = samples[0];
    samples[1].mjd_utc = 59026;
    SidereonIers2010EarthOrientationProvider *orientation = NULL;
    ok(sidereon_iers2010_earth_orientation_provider_new(samples, 2, &orientation),
       "an Earth orientation");
    const SidereonPropagationContext context = {.earth_orientation = orientation};
    SidereonSphericalHarmonicCoefficient rows[SIDEREON_SOLID_EARTH_TIDE_COEFFICIENT_COUNT];
    ok(sidereon_solid_earth_tide_coefficient_corrections_at_epoch(&options, 646358400.0, &context,
                                                                  rows),
       "corrections");
    check(rows[0].degree == 2 && fabs(rows[0].c) > 1.0e-11 && fabs(rows[0].c) < 1.0e-7,
          "the size of a correction");
    sidereon_iers2010_earth_orientation_provider_free(orientation);
    sidereon_spherical_harmonic_gravity_free(gravity);
}

static void atmosphere(void) {
    SidereonAtmosphereInput input = sidereon_atmosphere_input_default();
    input.year = 2024;
    input.doy = 172;
    input.sec = 29000.0;
    input.alt_km = 400.0;
    input.lat_deg = 60.0;
    input.lon_deg = -70.0;
    input.f107 = 150.0;
    input.f107a = 150.0;
    input.ap = 4.0;
    SidereonAtmosphereOptions options;
    SidereonAtmosphereComposition found;
    ok(sidereon_atmosphere_options_init(&options), "options of the atmosphere");
    ok(sidereon_atmosphere_nrlmsise00_detailed(&input, &options, &found), "the composition");
    check(found.oxygen > found.nitrogen_molecules &&
              found.exospheric_temperature_k > found.temperature_k,
          "atomic oxygen leads at 400 km");
    options.switches[9] = -1;
    check(sidereon_atmosphere_nrlmsise00_detailed(&input, &options, &found) ==
              SIDEREON_STATUS_INVALID_ARGUMENT,
          "an Ap history that is not there");
}

static void messages(void) {
    SidereonNmeaGgaFields gga = {.talker = "GP", .has_quality = true, .quality = 1};
    gga.fix = (SidereonNmeaFix){.has_time = true,
                                .utc_seconds_of_day = 45319.0,
                                .has_position = true,
                                .latitude_deg = 48.1173,
                                .longitude_deg = -11.5166666667,
                                .coordinate_decimals = 4,
                                .has_satellites_used = true,
                                .satellites_used = 8,
                                .has_hdop = true,
                                .hdop = 0.9,
                                .has_altitude_msl_m = true,
                                .altitude_msl_m = 545.4,
                                .has_geoid_separation_m = true,
                                .geoid_separation_m = 46.9};
    char text[128] = {0};
    size_t written = 0;
    size_t required = 0;
    ok(sidereon_nmea_write_gga_fields(&gga, (uint8_t *)text, sizeof(text) - 1, &written, &required),
       "a GGA sentence");
    check(strcmp(text, "$GPGGA,123519.00,4807.0380,N,01131.0000,W,1,08,0.90,545.4,M,46.9,M,,*4B"
                       "\r\n") == 0,
          "its text");
    memset(text, 0, sizeof(text));
    ok(sidereon_nmea_write_hdt("GP", true, 274.07, (uint8_t *)text, sizeof(text) - 1, &written,
                               &required),
       "an HDT sentence");
    check(strcmp(text, "$GPHDT,274.07,T*03\r\n") == 0, "the heading");

    static const char table_text[] =
        "CAS;caster.example.test;2101;Caster;Op;0;USA;40.0;-105.0;0.0.0.0;0;more;text\r\n"
        "ENDSOURCETABLE\r\n";
    SidereonNtripSourcetable *table = NULL;
    ok(sidereon_ntrip_sourcetable_parse((const uint8_t *)table_text, strlen(table_text), &table),
       "a sourcetable");
    SidereonNtripCasterInfo caster;
    ok(sidereon_ntrip_sourcetable_casters(table, &caster, 1, &written, &required), "its casters");
    check(written == 1 && caster.port == 2101 && strcmp(caster.misc, "more;text") == 0,
          "the caster");
    memset(text, 0, sizeof(text));
    ok(sidereon_ntrip_sourcetable_record_field(table, 0, 0, (uint8_t *)text, sizeof(text) - 1,
                                               &written, &required),
       "a field");
    check(strcmp(text, "CAS") == 0, "the type of the record");
    sidereon_ntrip_sourcetable_free(table);
}

static SidereonGeodetic at(double lat_deg, double lon_deg) {
    const double degree = acos(-1.0) / 180.0;
    return (SidereonGeodetic){.lat_rad = lat_deg * degree, .lon_rad = lon_deg * degree};
}

static void shapes_and_signals(void) {
    const SidereonGeodetic corners[] = {at(0.0, 0.0), at(0.0, 0.01), at(0.01, 0.01), at(0.01, 0.0)};
    const SidereonGeodetic track[] = {at(0.005, -0.005), at(0.005, 0.005), at(0.005, 0.02)};
    SidereonGeofenceErrorKind error;
    SidereonGeofence *fence = NULL;
    SidereonGeofenceCrossingEvent rows[MAX_ROWS];
    size_t written = 0;
    size_t required = 0;
    ok(sidereon_geofence_create(corners, 4, &error, &fence), "a fence");
    ok(sidereon_geofence_crossings(fence, track, 3, &error, rows, MAX_ROWS, &written, &required),
       "the crossings");
    check(written == 2 && rows[0].sample_index == 1 && rows[1].sample_index == 2, "in and out");
    bool present = false;
    double distance_m = 0.0;
    ok(sidereon_geofence_distance_planar_fast(fence, track[1], &error, &present, &distance_m),
       "the planar distance");
    check(present && fabs(distance_m - 555.0) < 5.0, "half the width of the fence");
    sidereon_geofence_free(fence);

    SidereonGeodesicEllipsoidProperties wgs84;
    ok(sidereon_geodesic_ellipsoid_properties(NULL, &wgs84), "the ellipsoid");
    check(wgs84.equatorial_radius_m == 6378137.0, "its radius");

    const SidereonSignalWeightedComponent parts[] = {
        {.weight = 10.0 / 11.0,
         .modulation = {.kind = SIDEREON_SIGNAL_ANALYSIS_MODULATION_KIND_BOC_SINE,
                        .m = 1.0,
                        .n = 1.0}},
        {.weight = 1.0 / 11.0,
         .modulation = {.kind = SIDEREON_SIGNAL_ANALYSIS_MODULATION_KIND_BOC_SINE,
                        .m = 6.0,
                        .n = 1.0}}};
    double value = 0.0;
    ok(sidereon_signal_weighted_autocorrelation(parts, 2, 0.0, 24.0e6, &value),
       "an autocorrelation");
    check(fabs(value - 1.0) < 1.0e-9, "the peak");
}

int main(void) {
    events();
    forces();
    atmosphere();
    messages();
    shapes_and_signals();
    if (failures != 0) {
        fprintf(stderr, "%d checks failed\n", failures);
        return 1;
    }
    puts("own_functions_smoke: ok");
    return 0;
}
