/* Adapters of the calls that read or write a message or a product file. */
#ifndef SIDEREON_INTERFACE_ADAPTERS_FILES_H
#define SIDEREON_INTERFACE_ADAPTERS_FILES_H

/* The bytes of the file input `name`; NULL when the case leaves it out. */
static char *need_file(Case *self, const char *name, size_t *length) {
    const Json *file = need_kind(self, self->input, name, J_OBJECT);
    return file != NULL ? case_file(self, file, length) : NULL;
}

/* A text or JSON of the C interface, which has no terminator. */
typedef enum SidereonStatus (*TextOf)(const void *handle, size_t index, uint8_t *out, size_t len,
                                      size_t *written, size_t *required);

static char *text_of(Case *self, TextOf function, const void *handle, size_t index,
                     size_t *length) {
    size_t written = 0;
    size_t required = 0;
    must(self, function(handle, index, NULL, 0, &written, &required));
    char *text = json_alloc(required + 1);
    must(self, function(handle, index, (uint8_t *)text, required, &written, &required));
    *length = written;
    return text;
}

/* ---- products ---- */

static void rinex_clock_value(Case *self) {
    size_t length = 0;
    char *bytes = need_file(self, "product", &length);
    const char *satellite = need_text(self, self->input, "satellite");
    struct SidereonClockEpoch time;
    if (bytes == NULL || satellite == NULL || !need_time(self, "time", &time)) {
        return;
    }
    struct SidereonRinexClock *clock = NULL;
    double bias = 0.0;
    bool available = false;
    if (sidereon_rinex_clock_parse((const uint8_t *)bytes, length, &clock) != SIDEREON_STATUS_OK) {
        case_unreadable(self);
        return;
    }
    enum SidereonStatus status =
        sidereon_rinex_clock_bias_at_epoch(clock, satellite, &time, &bias, &available);
    if (status != SIDEREON_STATUS_OK) {
        refuse(self, status, "no_solution");
    } else if (!available) {
        case_error(self, "not_found", NULL);
    } else {
        case_value(self, "clock_s", json_of_f64(bias));
    }
    sidereon_rinex_clock_free(clock);
}

static void ionex_slant_delay(Case *self) {
    static const Choice policies[] = {
        {"strict", SIDEREON_IONEX_COVERAGE_POLICY_STRICT},
        {"hold", SIDEREON_IONEX_COVERAGE_POLICY_HOLD},
    };
    Ray ray;
    size_t length = 0;
    struct SidereonClockEpoch time;
    char *bytes = need_file(self, "product", &length);
    if (bytes == NULL || !need_ray(self, &ray) || !need_time(self, "time", &time)) {
        return;
    }
    struct SidereonIonexSlantPolicy policy = sidereon_ionex_slant_policy_default();
    TAKE_CHOICE(self, self->options, "coverage", policies, &policy.coverage);
    struct SidereonIonex *product = NULL;
    if (sidereon_ionex_parse((const uint8_t *)bytes, length, &product) != SIDEREON_STATUS_OK) {
        case_unreadable(self);
        return;
    }
    struct SidereonIonexSlantDelayEvaluation result;
    struct SidereonIonexSlantError error;
    enum SidereonStatus status = sidereon_ionex_slant_delay_at_instant_with_policy(
        product, ray.latitude_deg, ray.longitude_deg, ray.azimuth_deg, ray.elevation_deg, &time,
        ray.frequency_hz, policy, &result, &error, NULL);
    if (status == SIDEREON_STATUS_OK) {
        case_value(self, "delay_m", json_of_f64(result.delay_m));
    } else if (error.kind == SIDEREON_IONEX_SLANT_ERROR_KIND_OUT_OF_COVERAGE) {
        case_error(self, "not_found", NULL);
    } else {
        refuse(self, status, "no_solution");
    }
    sidereon_ionex_free(product);
}

/* ---- NMEA and RTCM ---- */

static enum SidereonStatus nmea_record_text(const void *list, size_t index, uint8_t *out,
                                            size_t len, size_t *written, size_t *required) {
    return sidereon_nmea_record_list_get_payload(list, index, out, len, written, required);
}

/* The member `name` of a record as a double or an integer, null when it is empty. */
static Json *record_number(Case *self, const Json *record, const char *name, bool whole) {
    const Json *value = json_get(record, name);
    double number = 0.0;
    int64_t integer = 0;
    if (value == NULL || value->kind == J_NULL) {
        return json_new(J_NULL);
    }
    if (whole ? !json_integer(value, &integer) : !json_double(value, &number)) {
        json_die("%s: %s of a record is not a number", self->id, name);
    }
    return whole ? json_of_integer(integer) : json_of_f64(number);
}

static void nmea_read(Case *self) {
    size_t length = 0;
    char *bytes = need_file(self, "log", &length);
    if (bytes == NULL) {
        return;
    }
    struct SidereonNmeaLog *log = NULL;
    struct SidereonNmeaSummary summary;
    struct SidereonNmeaRecordList *records = NULL;
    size_t count = 0;
    enum SidereonStatus status = sidereon_nmea_parse((const uint8_t *)bytes, length, &log);
    if (status != SIDEREON_STATUS_OK) {
        refuse(self, status, "parse");
        return;
    }
    must(self, sidereon_nmea_log_summary(log, &summary));
    case_value(self, "sentence_count", of_count(summary.sentence_count));
    case_value(self, "skipped_count", of_count(summary.skip_count));
    must(self, sidereon_nmea_log_sentences(log, &records));
    must(self, sidereon_nmea_record_list_count(records, &count));
    Json *latitudes = json_new(J_ARRAY);
    Json *longitudes = json_new(J_ARRAY);
    Json *altitudes = json_new(J_ARRAY);
    Json *qualities = json_new(J_ARRAY);
    Json *satellites = json_new(J_ARRAY);
    for (size_t i = 0; i < count; i++) {
        size_t size = 0;
        const char *text = text_of(self, nmea_record_text, records, i, &size);
        const Json *body = json_get(json_parse("NMEA record", text, size), "body");
        const Json *kind = json_get(body, "kind");
        if (kind == NULL || kind->kind != J_STRING || strcmp(kind->text, "gga") != 0) {
            continue;
        }
        json_append(latitudes, NULL,
                    record_number(self, json_get(body, "latitude"), "degrees_f64", false));
        json_append(longitudes, NULL,
                    record_number(self, json_get(body, "longitude"), "degrees_f64", false));
        json_append(altitudes, NULL, record_number(self, body, "altitude_msl_m", false));
        json_append(qualities, NULL, record_number(self, json_get(body, "quality"), "value", true));
        json_append(satellites, NULL, record_number(self, body, "satellites_used", true));
    }
    case_value(self, "gga_latitude_deg", latitudes);
    case_value(self, "gga_longitude_deg", longitudes);
    case_value(self, "gga_altitude_m", altitudes);
    case_value(self, "gga_quality", qualities);
    case_value(self, "gga_satellites_used", satellites);
    sidereon_nmea_record_list_free(records);
    sidereon_nmea_log_free(log);
}

static void nmea_write_gga(Case *self) {
    const char *talker = need_text(self, self->input, "talker");
    int64_t satellites = 0;
    struct SidereonNmeaGgaFields gga = {.has_quality = true, .quality = 1};
    struct SidereonNmeaFix *fix = &gga.fix;
    fix->has_time = true;
    fix->has_position = true;
    fix->coordinate_decimals = 4;
    fix->has_satellites_used = true;
    fix->has_hdop = true;
    fix->has_altitude_msl_m = true;
    fix->has_geoid_separation_m = true;
    if (talker == NULL ||
        !need_double(self, self->input, "second_of_day", &fix->utc_seconds_of_day) ||
        !need_double(self, self->input, "latitude_deg", &fix->latitude_deg) ||
        !need_double(self, self->input, "longitude_deg", &fix->longitude_deg) ||
        !need_integer(self, self->input, "satellites_used", &satellites) ||
        !need_double(self, self->input, "hdop", &fix->hdop) ||
        !need_double(self, self->input, "altitude_m", &fix->altitude_msl_m) ||
        !need_double(self, self->input, "geoid_separation_m", &fix->geoid_separation_m)) {
        return;
    }
    if (strlen(talker) >= sizeof gga.talker || satellites < 0 || satellites > UINT8_MAX) {
        json_die("%s: the talker or the number of satellites does not fit", self->id);
    }
    memcpy(gga.talker, talker, strlen(talker) + 1);
    fix->satellites_used = (uint8_t)satellites;

    char sentence[128] = {0};
    size_t written = 0;
    size_t required = 0;
    enum SidereonStatus status = sidereon_nmea_write_gga_fields(
        &gga, (uint8_t *)sentence, sizeof sentence - 1, &written, &required);
    if (status != SIDEREON_STATUS_OK) {
        refuse_recorded(self, status, "invalid_input");
        return;
    }
    if (written < 2 || strcmp(sentence + written - 2, "\r\n") != 0) {
        json_die("%s: the sentence has no line end", self->id);
    }
    sentence[written - 2] = 0;
    case_value(self, "sentence", json_of_text(sentence));
}

static size_t hex_bytes(Case *self, const char *text, uint8_t *out, size_t size) {
    size_t length = strlen(text);
    if (length % 2 != 0 || length / 2 > size) {
        json_die("%s: %zu hex digits", self->id, length);
    }
    for (size_t i = 0; i < length / 2; i++) {
        const char digits[] = {text[2 * i], text[2 * i + 1], 0};
        char *end = NULL;
        out[i] = (uint8_t)strtoul(digits, &end, 16);
        if (*end != 0) {
            json_die("%s: %s is no byte", self->id, digits);
        }
    }
    return length / 2;
}

static void rtcm_decode_station(Case *self) {
    const char *text = need_text(self, self->input, "frame_hex");
    if (text == NULL) {
        return;
    }
    uint8_t frame[1029];
    size_t length = hex_bytes(self, text, frame, sizeof frame);
    struct SidereonRtcmMessages *messages = NULL;
    struct SidereonRtcmStationCoordinates station;
    enum SidereonStatus status = sidereon_rtcm_decode_messages(frame, length, &messages);
    if (status == SIDEREON_STATUS_OK) {
        status = sidereon_rtcm_message_station_coordinates(messages, 0, &station);
    }
    if (status != SIDEREON_STATUS_OK) {
        case_unreadable(self);
    } else {
        const double position[] = {station.x_m, station.y_m, station.z_m};
        case_value(self, "message_number", json_of_integer(station.message_number));
        case_value(self, "station_id", json_of_integer(station.reference_station_id));
        case_value(self, "position_m", json_of_f64s(position, 3));
        case_value(self, "antenna_height_m",
                   station.has_antenna_height ? json_of_f64(station.antenna_height_m)
                                              : json_new(J_NULL));
    }
    sidereon_rtcm_messages_free(messages);
}

/* ---- orbit data messages ---- */

static Json *copy_of(Case *self, const Json *object, const char *name) {
    const Json *value = json_get(object, name);
    if (value == NULL || value->kind != J_STRING) {
        json_die("%s: no text %s", self->id, name);
    }
    return json_of_text(value->text);
}

static enum SidereonStatus oem_text(const void *message, size_t index, uint8_t *out, size_t len,
                                    size_t *written, size_t *required) {
    (void)index;
    return sidereon_oem_snapshot_json(message, out, len, written, required);
}

static void oem_read(Case *self) {
    size_t length = 0;
    char *bytes = need_file(self, "message", &length);
    if (bytes == NULL) {
        return;
    }
    struct SidereonOem *message = NULL;
    size_t count = 0;
    if (sidereon_oem_parse_kvn((const uint8_t *)bytes, length, &message) != SIDEREON_STATUS_OK) {
        case_unreadable(self);
        return;
    }
    must(self, sidereon_oem_segment_count(message, &count));
    case_value(self, "segment_count", of_count(count));

    const char *text = text_of(self, oem_text, message, 0, &length);
    const Json *segment = json_get(json_parse(self->id, text, length), "segments")->first;
    const Json *metadata = json_get(segment, "metadata");
    case_value(self, "object_id", copy_of(self, metadata, "object_id"));
    case_value(self, "ref_frame", copy_of(self, metadata, "ref_frame"));
    case_value(self, "time_system", copy_of(self, metadata, "time_system"));
    Json *epochs = json_new(J_ARRAY);
    for (const Json *row = json_get(segment, "states")->first; row != NULL; row = row->next) {
        json_append(epochs, NULL, copy_of(self, row, "epoch"));
    }
    case_value(self, "epochs", epochs);

    struct SidereonOrbitMessageState states[MAX_ROWS];
    size_t required = 0;
    must(self, sidereon_oem_segment_states(message, 0, states, MAX_ROWS, &count, &required));
    if (count != required) {
        json_die("%s: too many states", self->id);
    }
    Json *positions = json_new(J_ARRAY);
    Json *velocities = json_new(J_ARRAY);
    for (size_t i = 0; i < count; i++) {
        json_append(positions, NULL, json_of_f64s(states[i].position_km, 3));
        json_append(velocities, NULL, json_of_f64s(states[i].velocity_km_s, 3));
    }
    case_value(self, "positions_km", positions);
    case_value(self, "velocities_km_s", velocities);
    must(self, sidereon_oem_segment_covariances(message, 0, NULL, 0, &count, &required));
    case_value(self, "covariance_count", of_count(required));
    sidereon_oem_free(message);
}

static enum SidereonStatus opm_text(const void *message, size_t index, uint8_t *out, size_t len,
                                    size_t *written, size_t *required) {
    (void)index;
    return sidereon_opm_snapshot_json(message, out, len, written, required);
}

static void opm_read(Case *self) {
    size_t length = 0;
    char *bytes = need_file(self, "message", &length);
    if (bytes == NULL) {
        return;
    }
    struct SidereonOpm *message = NULL;
    if (sidereon_opm_parse_kvn((const uint8_t *)bytes, length, &message) != SIDEREON_STATUS_OK) {
        case_unreadable(self);
        return;
    }
    const char *text = text_of(self, opm_text, message, 0, &length);
    const Json *parts = json_parse(self->id, text, length);
    const Json *metadata = json_get(parts, "metadata");
    case_value(self, "object_id", copy_of(self, metadata, "object_id"));
    case_value(self, "ref_frame", copy_of(self, metadata, "ref_frame"));
    case_value(self, "time_system", copy_of(self, metadata, "time_system"));
    case_value(self, "epoch", copy_of(self, json_get(parts, "state"), "epoch"));

    struct SidereonOrbitMessageState state;
    must(self, sidereon_opm_state(message, &state));
    case_value(self, "position_km", json_of_f64s(state.position_km, 3));
    case_value(self, "velocity_km_s", json_of_f64s(state.velocity_km_s, 3));
    double mass = 0.0;
    if (!json_double(json_get(json_get(parts, "spacecraft"), "mass_kg"), &mass)) {
        json_die("%s: no mass", self->id);
    }
    case_value(self, "mass_kg", json_of_f64(mass));
    size_t maneuvers = 0;
    for (const Json *row = json_get(parts, "maneuvers")->first; row != NULL; row = row->next) {
        maneuvers++;
    }
    case_value(self, "maneuver_count", of_count(maneuvers));
    sidereon_opm_free(message);
}

static enum SidereonStatus cdm_text(const void *message, size_t field, uint8_t *out, size_t len,
                                    size_t *written, size_t *required) {
    return sidereon_cdm_string_field(message, (uint32_t)field, out, len, written, required);
}

static Json *cdm_field(Case *self, const struct SidereonCdm *message,
                       enum SidereonCdmStringField field) {
    size_t length = 0;
    return json_of_text(text_of(self, cdm_text, message, field, &length));
}

static Json *of_optional(double value) {
    return isnan(value) ? json_new(J_NULL) : json_of_f64(value);
}

static void cdm_read(Case *self) {
    size_t length = 0;
    char *bytes = need_file(self, "message", &length);
    if (bytes == NULL) {
        return;
    }
    struct SidereonCdm *message = NULL;
    if (sidereon_cdm_parse_kvn((const uint8_t *)bytes, length, &message) != SIDEREON_STATUS_OK) {
        case_unreadable(self);
        return;
    }
    double miss = 0.0;
    double speed = 0.0;
    double probability = 0.0;
    double position[3];
    double velocity[3];
    double covariance[6];
    must(self, sidereon_cdm_numbers(message, &miss, &speed, &probability, NULL));
    must(self, sidereon_cdm_object_state(message, 1, position, velocity, covariance));
    case_value(self, "message_id",
               cdm_field(self, message, SIDEREON_CDM_STRING_FIELD_MESSAGE_ID));
    case_value(self, "tca", cdm_field(self, message, SIDEREON_CDM_STRING_FIELD_TCA));
    case_value(self, "miss_distance_m", of_optional(miss));
    case_value(self, "relative_speed_m_s", of_optional(speed));
    case_value(self, "collision_probability", of_optional(probability));
    case_value(self, "object_1_name",
               cdm_field(self, message, SIDEREON_CDM_STRING_FIELD_OBJECT1_NAME));
    case_value(self, "object_2_name",
               cdm_field(self, message, SIDEREON_CDM_STRING_FIELD_OBJECT2_NAME));
    case_value(self, "object_1_position_km", json_of_f64s(position, 3));
    case_value(self, "object_1_velocity_km_s", json_of_f64s(velocity, 3));
    case_value(self, "object_1_covariance_rtn_m2", json_of_f64s(covariance, 6));
    sidereon_cdm_free(message);
}

static enum SidereonStatus omm_text(const void *message, size_t index, uint8_t *out, size_t len,
                                    size_t *written, size_t *required) {
    (void)index;
    return sidereon_omm_snapshot_json(message, out, len, written, required);
}

static void omm_read(Case *self) {
    static const char *const numbers[][2] = {
        {"mean_motion_rev_per_day", "mean_motion"},
        {"eccentricity", "eccentricity"},
        {"inclination_deg", "inclination_deg"},
        {"right_ascension_deg", "ra_of_asc_node_deg"},
        {"argument_of_perigee_deg", "arg_of_pericenter_deg"},
        {"mean_anomaly_deg", "mean_anomaly_deg"},
        {"bstar", "bstar"},
    };
    static const char *const parts[] = {"year",   "month",  "day",        "hour",
                                        "minute", "second", "microsecond"};
    size_t length = 0;
    char *bytes = need_file(self, "message", &length);
    if (bytes == NULL) {
        return;
    }
    struct SidereonOmm *message = NULL;
    if (sidereon_omm_parse((const uint8_t *)bytes, length, &message) != SIDEREON_STATUS_OK) {
        case_unreadable(self);
        return;
    }
    const char *text = text_of(self, omm_text, message, 0, &length);
    const Json *contents = json_parse("OMM", text, length);
    const char *name = take_text(self, contents, "object_name");
    const char *designator = take_text(self, contents, "object_id");
    case_value(self, "object_name", name != NULL ? json_of_text(name) : json_new(J_NULL));
    case_value(self, "object_id",
               designator != NULL ? json_of_text(designator) : json_new(J_NULL));
    case_value(self, "norad_cat_id", record_number(self, contents, "norad_cat_id", true));
    Json *epoch = json_new(J_ARRAY);
    for (size_t i = 0; i < sizeof parts / sizeof parts[0]; i++) {
        json_append(epoch, NULL,
                    record_number(self, json_get(contents, "epoch"), parts[i], true));
    }
    case_value(self, "epoch", epoch);
    for (size_t i = 0; i < sizeof numbers / sizeof numbers[0]; i++) {
        case_value(self, numbers[i][0], record_number(self, contents, numbers[i][1], false));
    }
    sidereon_omm_free(message);
}

static void tle_read(Case *self) {
    const char *line_1 = need_text(self, self->input, "line_1");
    const char *line_2 = need_text(self, self->input, "line_2");
    if (line_1 == NULL || line_2 == NULL) {
        return;
    }
    struct SidereonTle *tle = NULL;
    struct SidereonTleMetadata elements;
    size_t written = 0;
    size_t warnings = 0;
    if (sidereon_tle_load(line_1, line_2, sidereon_tle_ops_mode_default(), &tle) !=
        SIDEREON_STATUS_OK) {
        case_unreadable(self);
        return;
    }
    must(self, sidereon_tle_metadata(tle, &elements));
    must(self, sidereon_tle_checksum_warnings(tle, NULL, 0, &written, &warnings));
    case_value(self, "catalog_number", json_of_text(elements.catalog_number));
    case_value(self, "epoch_year", json_of_integer(elements.epoch_year));
    case_value(self, "epoch_day_of_year", json_of_f64(elements.epoch_day_of_year));
    case_value(self, "mean_motion_rev_per_day", json_of_f64(elements.mean_motion_rev_per_day));
    case_value(self, "eccentricity", json_of_f64(elements.eccentricity));
    case_value(self, "inclination_deg", json_of_f64(elements.inclination_deg));
    case_value(self, "right_ascension_deg", json_of_f64(elements.raan_deg));
    case_value(self, "argument_of_perigee_deg", json_of_f64(elements.arg_perigee_deg));
    case_value(self, "mean_anomaly_deg", json_of_f64(elements.mean_anomaly_deg));
    case_value(self, "bstar", json_of_f64(elements.bstar));
    case_value(self, "checksum_warning_count", of_count(warnings));
    sidereon_tle_free(tle);
}

#endif
