/* Adapters of the calls for time, frames, geodesy, the troposphere and orbits. */
#ifndef SIDEREON_INTERFACE_ADAPTERS_MODELS_H
#define SIDEREON_INTERFACE_ADAPTERS_MODELS_H

/* ---- troposphere ---- */

static bool need_weather(Case *self, struct SidereonMet *out) {
    return need_double(self, self->input, "pressure_hpa", &out->pressure_hpa) &&
           need_double(self, self->input, "temperature_k", &out->temperature_k) &&
           need_double(self, self->input, "relative_humidity", &out->relative_humidity);
}

static void troposphere_zenith_delay(Case *self) {
    struct SidereonGeodetic receiver;
    struct SidereonMet weather;
    struct SidereonZenithDelay delay;
    if (!need_geodetic(self, "latitude_deg", "longitude_deg", "height_m", &receiver) ||
        !need_weather(self, &weather)) {
        return;
    }
    enum SidereonStatus status = sidereon_tropo_zenith_delay(receiver, &weather, &delay);
    if (status != SIDEREON_STATUS_OK) {
        refuse_recorded(self, status, "no_solution");
        return;
    }
    case_value(self, "dry_m", json_of_f64(delay.dry_m));
    case_value(self, "wet_m", json_of_f64(delay.wet_m));
}

static void troposphere_slant_delay(Case *self) {
    struct SidereonGeodetic receiver;
    struct SidereonMet weather;
    struct SidereonClockEpoch time;
    double elevation = 0.0;
    double whole = 0.0;
    double fraction = 0.0;
    double delay = 0.0;
    if (!need_geodetic(self, "latitude_deg", "longitude_deg", "height_m", &receiver) ||
        !need_weather(self, &weather) ||
        !need_double(self, self->input, "elevation_deg", &elevation) ||
        !need_time(self, "time", &time)) {
        return;
    }
    must(self, sidereon_instant_to_julian_date_split(&time, &whole, &fraction));
    enum SidereonStatus status = sidereon_tropo_slant_delay(
        elevation * DEGREE, receiver, &weather, time.scale, whole, fraction, &delay);
    if (status == SIDEREON_STATUS_OK) {
        case_value(self, "delay_m", json_of_f64(delay));
    } else {
        refuse_recorded(self, status, "no_solution");
    }
}

/* ---- time ---- */

static void time_scale_offset(Case *self) {
    uint32_t from = 0;
    uint32_t to = 0;
    double date = 0.0;
    double offset = 0.0;
    if (!TAKE_CHOICE(self, self->input, "from", time_scales, &from)) {
        case_missing(self, "from");
        return;
    }
    if (!TAKE_CHOICE(self, self->input, "to", time_scales, &to)) {
        case_missing(self, "to");
        return;
    }
    bool dated = take_double(self, self->input, "utc_julian_date", &date);
    enum SidereonStatus status = dated ? sidereon_timescale_offset_at_s(from, to, date, &offset)
                                       : sidereon_timescale_offset_s(from, to, &offset);
    if (status == SIDEREON_STATUS_OK) {
        case_value(self, "offset_s", json_of_f64(offset));
    } else {
        refuse_recorded(self, status, "unsupported");
    }
}

/* The Julian dates of a UTC calendar time. */
static bool need_utc_scales(Case *self, struct SidereonTimeScales *out) {
    double fields[5];
    double second = 0.0;
    const Json *time = need_kind(self, self->input, "time", J_OBJECT);
    const char *scale = time != NULL ? need_text(self, time, "scale") : NULL;
    if (scale == NULL || !need_doubles(self, time, "civil", fields, 5) ||
        !need_double(self, time, "second", &second)) {
        return false;
    }
    if (strcmp(scale, "UTC") != 0) {
        json_die("%s: the time is not in UTC", self->id);
    }
    if (sidereon_timescales_from_utc((int32_t)fields[0], (int32_t)fields[1], (int32_t)fields[2],
                                     (int32_t)fields[3], (int32_t)fields[4], second,
                                     out) != SIDEREON_STATUS_OK) {
        case_error(self, "invalid_input", "time");
        return false;
    }
    return true;
}

static void time_scales_of_utc(Case *self) {
    struct SidereonTimeScales scales;
    bool covered = false;
    if (!need_utc_scales(self, &scales)) {
        return;
    }
    must(self, sidereon_ut1_coverage_covers_jd_tt(scales.jd_tt, &covered));
    case_value(self, "jd_whole", json_of_f64(scales.jd_whole));
    case_value(self, "ut1_fraction", json_of_f64(scales.ut1_fraction));
    case_value(self, "tt_fraction", json_of_f64(scales.tt_fraction));
    case_value(self, "tdb_fraction", json_of_f64(scales.tdb_fraction));
    case_value(self, "ut1_in_table", json_of_bool(covered));
}

static void time_j2000_seconds(Case *self) {
    double seconds = 0.0;
    if (need_seconds(self, "time", &seconds)) {
        case_value(self, "j2000_s", json_of_f64(seconds));
    }
}

static void time_to_gnss_week(Case *self) {
    struct SidereonClockEpoch time;
    struct SidereonGnssWeekTow week;
    if (!need_time(self, "time", &time)) {
        return;
    }
    enum SidereonStatus status = sidereon_instant_to_gnss_week_tow(&time, &week);
    if (status != SIDEREON_STATUS_OK) {
        refuse_recorded(self, status, "no_solution");
        return;
    }
    case_value(self, "week", json_of_integer(week.week));
    case_value(self, "time_of_week_s", json_of_f64(week.tow_s));
}

static void civil_values(Case *self, const struct SidereonClockEpoch *time) {
    struct SidereonCalendarDateTime calendar;
    must(self, sidereon_instant_to_calendar(time, &calendar));
    const int64_t fields[] = {calendar.year, calendar.month, calendar.day, calendar.hour,
                              calendar.minute};
    Json *civil_time = json_new(J_ARRAY);
    for (size_t i = 0; i < 5; i++) {
        json_append(civil_time, NULL, json_of_integer(fields[i]));
    }
    case_value(self, "civil", civil_time);
    case_value(self, "second", json_of_f64(calendar.second));
}

static void time_from_gnss_week(Case *self) {
    struct SidereonGnssWeekTow week = {0};
    struct SidereonClockEpoch time;
    int64_t number = 0;
    if (!TAKE_CHOICE(self, self->input, "scale", time_scales, &week.system)) {
        case_missing(self, "scale");
        return;
    }
    if (!need_integer(self, self->input, "week", &number) ||
        !need_double(self, self->input, "time_of_week_s", &week.tow_s)) {
        return;
    }
    if (number < 0 || number > UINT32_MAX) {
        case_error(self, "invalid_input", "week");
        return;
    }
    week.week = (uint32_t)number;
    enum SidereonStatus status = sidereon_instant_from_gnss_week_tow(&week, &time);
    if (status == SIDEREON_STATUS_OK) {
        civil_values(self, &time);
    } else {
        refuse_recorded(self, status, "no_solution");
    }
}

static void time_parse_iso8601(Case *self) {
    struct SidereonIso8601ParseOptionsV1 options;
    struct SidereonClockEpoch time;
    uint32_t scale = 0;
    const char *text = need_text(self, self->input, "text");
    if (text == NULL) {
        return;
    }
    if (!TAKE_CHOICE(self, self->input, "scale", time_scales, &scale)) {
        case_missing(self, "scale");
        return;
    }
    must(self, sidereon_iso8601_parse_options_v1_default(&options));
    take_bool(self, self->options, "require_utc_designator", &options.require_utc_designator);
    if (sidereon_instant_parse_iso8601((const uint8_t *)text, strlen(text), scale, &options,
                                       &time) == SIDEREON_STATUS_OK) {
        civil_values(self, &time);
    } else {
        case_error(self, "parse", NULL);
    }
}

static void time_format_iso8601(Case *self) {
    struct SidereonClockEpoch time;
    int64_t digits = 0;
    char text[64];
    size_t written = 0;
    size_t required = 0;
    if (!need_time(self, "time", &time) ||
        !need_integer(self, self->input, "fractional_digits", &digits)) {
        return;
    }
    if (digits < 0 || digits > UINT8_MAX) {
        case_error(self, "invalid_input", "fractional_digits");
        return;
    }
    enum SidereonStatus status = sidereon_instant_to_iso8601(
        &time, (uint8_t)digits, (uint8_t *)text, sizeof text - 1, &written, &required);
    if (status == SIDEREON_STATUS_OK) {
        text[written] = 0;
        case_value(self, "text", json_of_text(text));
    } else {
        refuse_recorded(self, status, "no_solution");
    }
}

/* ---- frames and geodesy ---- */

static bool need_arithmetic(Case *self, bool *skyfield) {
    if (!take_bool(self, self->input, "skyfield_arithmetic", skyfield)) {
        case_missing(self, "skyfield_arithmetic");
        return false;
    }
    return true;
}

static void frames_teme_to_gcrs(Case *self) {
    double position[3];
    double velocity[3];
    struct SidereonTimeScales time;
    bool skyfield = false;
    if (!need_doubles(self, self->input, "position_km", position, 3) ||
        !need_doubles(self, self->input, "velocity_km_s", velocity, 3) ||
        !need_utc_scales(self, &time) || !need_arithmetic(self, &skyfield)) {
        return;
    }
    double out_position[3];
    double out_velocity[3];
    enum SidereonStatus status = sidereon_frame_teme_to_gcrs(position, velocity, &time, skyfield,
                                                             out_position, out_velocity);
    if (status != SIDEREON_STATUS_OK) {
        refuse_recorded(self, status, "no_solution");
        return;
    }
    case_value(self, "position_km", json_of_f64s(out_position, 3));
    case_value(self, "velocity_km_s", json_of_f64s(out_velocity, 3));
}

static void position_value(Case *self, enum SidereonStatus status, const double *position) {
    if (status == SIDEREON_STATUS_OK) {
        case_value(self, "position_km", json_of_f64s(position, 3));
    } else {
        refuse_recorded(self, status, "no_solution");
    }
}

static void frames_gcrs_to_itrs(Case *self) {
    double position[3];
    double turned[3];
    struct SidereonTimeScales time;
    bool skyfield = false;
    if (need_doubles(self, self->input, "position_km", position, 3) &&
        need_utc_scales(self, &time) && need_arithmetic(self, &skyfield)) {
        position_value(self, sidereon_frame_gcrs_to_itrs(position, &time, skyfield, turned),
                       turned);
    }
}

static void frames_itrs_to_gcrs(Case *self) {
    double position[3];
    double turned[3];
    struct SidereonTimeScales time;
    if (need_doubles(self, self->input, "position_km", position, 3) &&
        need_utc_scales(self, &time)) {
        position_value(self, sidereon_frame_itrs_to_gcrs(position, &time, turned), turned);
    }
}

static void frames_sidereal_time(Case *self) {
    struct SidereonTimeScales time;
    double mean = 0.0;
    double apparent = 0.0;
    if (!need_utc_scales(self, &time)) {
        return;
    }
    enum SidereonStatus status = sidereon_frame_gmst_radians(&time, &mean);
    if (status == SIDEREON_STATUS_OK) {
        status = sidereon_frame_gast_radians(&time, &apparent);
    }
    if (status != SIDEREON_STATUS_OK) {
        refuse_recorded(self, status, "no_solution");
        return;
    }
    case_value(self, "mean_rad", json_of_f64(mean));
    case_value(self, "apparent_rad", json_of_f64(apparent));
}

static void geodetic_to_itrf(Case *self) {
    struct SidereonGeodetic place;
    struct SidereonItrfPosition position;
    if (!need_double(self, self->input, "latitude_rad", &place.lat_rad) ||
        !need_double(self, self->input, "longitude_rad", &place.lon_rad) ||
        !need_double(self, self->input, "height_m", &place.height_m)) {
        return;
    }
    enum SidereonStatus status = sidereon_geodetic_to_ecef(&place, &position);
    if (status == SIDEREON_STATUS_OK) {
        const double values[] = {position.x_m, position.y_m, position.z_m};
        case_value(self, "position_m", json_of_f64s(values, 3));
    } else {
        refuse_recorded(self, status, "no_solution");
    }
}

static void geodetic_from_itrf(Case *self) {
    double position[3];
    struct SidereonGeodetic place;
    if (!need_doubles(self, self->input, "position_m", position, 3)) {
        return;
    }
    enum SidereonStatus status = sidereon_ecef_to_geodetic(
        &(struct SidereonItrfPosition){position[0], position[1], position[2]}, &place);
    if (status != SIDEREON_STATUS_OK) {
        refuse_recorded(self, status, "no_solution");
        return;
    }
    case_value(self, "latitude_rad", json_of_f64(place.lat_rad));
    case_value(self, "longitude_rad", json_of_f64(place.lon_rad));
    case_value(self, "height_m", json_of_f64(place.height_m));
}

/* The input that the message of a refused geodesic names. */
static void refuse_geodesic(Case *self, enum SidereonStatus status) {
    static const char *const names[][2] = {
        {"lat1", "latitude_1_deg"},  {"lon1", "longitude_1_deg"}, {"lat2", "latitude_2_deg"},
        {"lon2", "longitude_2_deg"}, {"azi", "azimuth_1_deg"},    {"distance", "distance_m"},
    };
    char message[1024];
    const char *field = NULL;
    sidereon_last_error_message(message, sizeof message);
    for (size_t i = 0; i < sizeof names / sizeof names[0] && field == NULL; i++) {
        field = strstr(message, names[i][0]) != NULL ? names[i][1] : NULL;
    }
    case_error(self, kind_of_status(status, "no_solution"), field);
}

static void geodesic_inverse(Case *self) {
    double from[2];
    double to[2];
    struct SidereonGeodesicInverseResult result;
    if (!need_double(self, self->input, "latitude_1_deg", &from[0]) ||
        !need_double(self, self->input, "longitude_1_deg", &from[1]) ||
        !need_double(self, self->input, "latitude_2_deg", &to[0]) ||
        !need_double(self, self->input, "longitude_2_deg", &to[1])) {
        return;
    }
    enum SidereonStatus status =
        sidereon_geodesic_inverse(from[0], from[1], to[0], to[1], &result);
    if (status != SIDEREON_STATUS_OK) {
        refuse_geodesic(self, status);
        return;
    }
    case_value(self, "distance_m", json_of_f64(result.distance_m));
    case_value(self, "azimuth_1_deg", json_of_f64(result.initial_azimuth_deg));
    case_value(self, "azimuth_2_deg", json_of_f64(result.final_azimuth_deg));
}

static void geodesic_direct(Case *self) {
    double from[2];
    double azimuth = 0.0;
    double distance = 0.0;
    struct SidereonGeodesicDirectResult result;
    if (!need_double(self, self->input, "latitude_1_deg", &from[0]) ||
        !need_double(self, self->input, "longitude_1_deg", &from[1]) ||
        !need_double(self, self->input, "azimuth_1_deg", &azimuth) ||
        !need_double(self, self->input, "distance_m", &distance)) {
        return;
    }
    enum SidereonStatus status =
        sidereon_geodesic_direct(from[0], from[1], azimuth, distance, &result);
    if (status != SIDEREON_STATUS_OK) {
        refuse_geodesic(self, status);
        return;
    }
    case_value(self, "latitude_2_deg", json_of_f64(result.latitude_deg));
    case_value(self, "longitude_2_deg", json_of_f64(result.longitude_deg));
    case_value(self, "azimuth_2_deg", json_of_f64(result.final_azimuth_deg));
}

static void geoid_undulation(Case *self) {
    double latitude = 0.0;
    double longitude = 0.0;
    double undulation = 0.0;
    if (!need_double(self, self->input, "latitude_rad", &latitude) ||
        !need_double(self, self->input, "longitude_rad", &longitude)) {
        return;
    }
    enum SidereonStatus status = sidereon_egm96_undulation(latitude, longitude, &undulation);
    if (status == SIDEREON_STATUS_OK) {
        case_value(self, "undulation_m", json_of_f64(undulation));
    } else {
        refuse(self, status, "no_solution");
    }
}

/* ---- orbits ---- */

/* The element functions of C always take the gravitational parameter. The default is that
 * of sidereon_state_propagation_config_init. */
static double gravitational_parameter(Case *self) {
    struct SidereonStatePropagationConfig defaults;
    must(self, sidereon_state_propagation_config_init(&defaults));
    take_double(self, self->options, "mu_km3_s2", &defaults.mu_km3_s2);
    return defaults.mu_km3_s2;
}

static void elements_from_state(Case *self) {
    double position[3];
    double velocity[3];
    struct SidereonClassicalElements elements;
    double mu = gravitational_parameter(self);
    if (!need_doubles(self, self->input, "position_km", position, 3) ||
        !need_doubles(self, self->input, "velocity_km_s", velocity, 3)) {
        return;
    }
    enum SidereonStatus status = sidereon_rv2coe(position, velocity, mu, &elements);
    if (status != SIDEREON_STATUS_OK) {
        refuse_recorded(self, status, "no_solution");
        return;
    }
    case_value(self, "semi_latus_rectum_km", json_of_f64(elements.p));
    case_value(self, "semi_major_axis_km", json_of_f64(elements.a));
    case_value(self, "eccentricity", json_of_f64(elements.ecc));
    case_value(self, "inclination_rad", json_of_f64(elements.incl));
    case_value(self, "right_ascension_rad", json_of_f64(elements.raan));
    case_value(self, "argument_of_perigee_rad", json_of_f64(elements.argp));
    case_value(self, "true_anomaly_rad", json_of_f64(elements.nu));
}

static void elements_to_state(Case *self) {
    double position[3];
    double velocity[3];
    struct SidereonClassicalElements elements = {
        .orbit_type = SIDEREON_ORBIT_TYPE_ELLIPTICAL_INCLINED,
    };
    double mu = gravitational_parameter(self);
    if (!need_double(self, self->input, "semi_latus_rectum_km", &elements.p) ||
        !need_double(self, self->input, "eccentricity", &elements.ecc) ||
        !need_double(self, self->input, "inclination_rad", &elements.incl) ||
        !need_double(self, self->input, "right_ascension_rad", &elements.raan) ||
        !need_double(self, self->input, "argument_of_perigee_rad", &elements.argp) ||
        !need_double(self, self->input, "true_anomaly_rad", &elements.nu)) {
        return;
    }
    elements.a = elements.p / (1.0 - elements.ecc * elements.ecc);
    enum SidereonStatus status = sidereon_coe2rv(&elements, mu, position, velocity);
    if (status != SIDEREON_STATUS_OK) {
        refuse_recorded(self, status, "no_solution");
        return;
    }
    case_value(self, "position_km", json_of_f64s(position, 3));
    case_value(self, "velocity_km_s", json_of_f64s(velocity, 3));
}

static bool need_cartesian(Case *self, const char *name, struct SidereonCartesianState *out) {
    const Json *state = need_kind(self, self->input, name, J_OBJECT);
    *out = (struct SidereonCartesianState){0};
    return state != NULL && need_doubles(self, state, "position_km", out->position_km, 3) &&
           need_doubles(self, state, "velocity_km_s", out->velocity_km_s, 3);
}

static void relative_state(Case *self) {
    struct SidereonCartesianState chief;
    struct SidereonCartesianState deputy;
    struct SidereonCartesianState relative;
    if (!need_cartesian(self, "chief", &chief) || !need_cartesian(self, "deputy", &deputy)) {
        return;
    }
    enum SidereonStatus status = sidereon_relative_state(&chief, &deputy, &relative);
    if (status == SIDEREON_STATUS_OK) {
        case_value(self, "position_km", json_of_f64s(relative.position_km, 3));
        case_value(self, "velocity_km_s", json_of_f64s(relative.velocity_km_s, 3));
        return;
    }
    refuse_recorded(self, status, "no_solution");
}

static bool need_conjunction_state(Case *self, const char *name,
                                   struct SidereonConjunctionState *out) {
    const Json *state = need_kind(self, self->input, name, J_OBJECT);
    return state != NULL && need_doubles(self, state, "position_km", out->position_km, 3) &&
           need_doubles(self, state, "velocity_km_s", out->velocity_km_s, 3) &&
           need_matrix(self, state, "covariance_km2", &out->covariance_km2[0][0], 3, 3);
}

static void conjunction_collision_probability(Case *self) {
    static const Choice methods[] = {
        {"alfano_2005", SIDEREON_PC_METHOD_ALFANO2005},
        {"foster_numerical", SIDEREON_PC_METHOD_FOSTER_NUMERICAL},
        {"foster_equal_area", SIDEREON_PC_METHOD_FOSTER_EQUAL_AREA},
    };
    struct SidereonConjunctionState objects[2];
    struct SidereonTcaPcOptions defaults;
    struct SidereonCollisionPc result;
    double radius = 0.0;
    if (!need_conjunction_state(self, "object_1", &objects[0]) ||
        !need_conjunction_state(self, "object_2", &objects[1]) ||
        !need_double(self, self->input, "hard_body_radius_km", &radius)) {
        return;
    }
    /* The C function always takes the method. */
    must(self, sidereon_tca_pc_options_init(&defaults));
    TAKE_CHOICE(self, self->options, "method", methods, &defaults.method);
    enum SidereonStatus status = sidereon_collision_probability(&objects[0], &objects[1], radius,
                                                                defaults.method, &result);
    if (status != SIDEREON_STATUS_OK) {
        refuse_recorded(self, status, "no_solution");
        return;
    }
    case_value(self, "probability", json_of_f64(result.pc));
    case_value(self, "miss_distance_km", json_of_f64(result.miss_km));
    case_value(self, "relative_speed_km_s", json_of_f64(result.relative_speed_km_s));
}

static void events_eclipse_status(Case *self) {
    static const char *const labels[] = {
        [SIDEREON_ECLIPSE_STATUS_SUNLIT] = "sunlit",
        [SIDEREON_ECLIPSE_STATUS_PENUMBRA] = "penumbra",
        [SIDEREON_ECLIPSE_STATUS_UMBRA] = "umbra",
    };
    double satellite[3];
    double sun[3];
    enum SidereonEclipseStatus eclipse = SIDEREON_ECLIPSE_STATUS_SUNLIT;
    double fraction = 0.0;
    if (!need_doubles(self, self->input, "satellite_position_km", satellite, 3) ||
        !need_doubles(self, self->input, "sun_position_km", sun, 3)) {
        return;
    }
    enum SidereonStatus status = sidereon_eclipse_status(satellite, sun, &eclipse);
    if (status == SIDEREON_STATUS_OK) {
        status = sidereon_eclipse_shadow_fraction(satellite, sun, &fraction);
    }
    if (status != SIDEREON_STATUS_OK) {
        refuse_recorded(self, status, "no_solution");
        return;
    }
    case_value(self, "status", json_of_text(labels[eclipse]));
    case_value(self, "shadow_fraction", json_of_f64(fraction));
}

static void doppler_range_rate(Case *self) {
    double position[3];
    double velocity[3];
    double frequency = 0.0;
    struct SidereonGroundStation station;
    struct SidereonTimeScales time;
    struct SidereonDopplerShift shift;
    if (!need_doubles(self, self->input, "position_km", position, 3) ||
        !need_doubles(self, self->input, "velocity_km_s", velocity, 3) ||
        !need_station(self, &station) || !need_utc_scales(self, &time) ||
        !need_double(self, self->input, "frequency_hz", &frequency)) {
        return;
    }
    enum SidereonStatus status =
        sidereon_doppler_shift(position, velocity, station.latitude_deg, station.longitude_deg,
                               station.altitude_m / 1000.0, &time, frequency, &shift);
    if (status != SIDEREON_STATUS_OK) {
        refuse_recorded(self, status, "no_solution");
        return;
    }
    case_value(self, "range_rate_km_s", json_of_f64(shift.range_rate_km_s));
    case_value(self, "doppler_hz", json_of_f64(shift.doppler_hz));
}

#endif
