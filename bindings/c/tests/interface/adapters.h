/* One adapter for each call of the shared interface cases (cases/CALLS.md of the engine).
 *
 * An input that the C call always takes, as an argument or a member of a structure, is
 * refused here with case_missing when a case leaves it out. An option that a case leaves
 * out keeps the value of the _init function, or the pointer to it stays NULL. */
#ifndef SIDEREON_INTERFACE_ADAPTERS_H
#define SIDEREON_INTERFACE_ADAPTERS_H

#include <math.h>
#include <stdlib.h>

#include "case.h"

enum { MAX_ROWS = 256 };

/* ---- reading a case ---- */

static bool take_double(Case *self, const Json *object, const char *name, double *out) {
    const Json *value = json_get(object, name);
    if (value == NULL) {
        return false;
    }
    if (!json_double(value, out)) {
        json_die("%s: %s is not a number", self->id, name);
    }
    return true;
}

static bool need_double(Case *self, const Json *object, const char *name, double *out) {
    if (!take_double(self, object, name, out)) {
        case_missing(self, name);
        return false;
    }
    return true;
}

static bool take_integer(Case *self, const Json *object, const char *name, int64_t *out) {
    const Json *value = json_get(object, name);
    if (value == NULL) {
        return false;
    }
    if (!json_integer(value, out)) {
        json_die("%s: %s is not an integer", self->id, name);
    }
    return true;
}

static bool need_integer(Case *self, const Json *object, const char *name, int64_t *out) {
    if (!take_integer(self, object, name, out)) {
        case_missing(self, name);
        return false;
    }
    return true;
}

static bool take_size(Case *self, const Json *object, const char *name, size_t *out) {
    int64_t number = 0;
    if (!take_integer(self, object, name, &number)) {
        return false;
    }
    if (number < 0) {
        json_die("%s: %s is negative", self->id, name);
    }
    *out = (size_t)number;
    return true;
}

static bool take_bool(Case *self, const Json *object, const char *name, bool *out) {
    const Json *value = json_get(object, name);
    if (value == NULL) {
        return false;
    }
    if (value->kind != J_BOOL) {
        json_die("%s: %s is not a boolean", self->id, name);
    }
    *out = value->boolean;
    return true;
}

static const char *take_text(Case *self, const Json *object, const char *name) {
    const Json *value = json_get(object, name);
    if (value != NULL && value->kind != J_STRING) {
        json_die("%s: %s is not a string", self->id, name);
    }
    return value != NULL ? value->text : NULL;
}

static const char *need_text(Case *self, const Json *object, const char *name) {
    const char *text = take_text(self, object, name);
    if (text == NULL) {
        case_missing(self, name);
    }
    return text;
}

static const Json *take_kind(Case *self, const Json *object, const char *name, JsonKind kind) {
    const Json *value = json_get(object, name);
    if (value != NULL && value->kind != kind) {
        json_die("%s: %s is not %s", self->id, name, kind == J_ARRAY ? "a list" : "an object");
    }
    return value;
}

static const Json *need_kind(Case *self, const Json *object, const char *name, JsonKind kind) {
    const Json *value = take_kind(self, object, name, kind);
    if (value == NULL) {
        case_missing(self, name);
    }
    return value;
}

/* A list of `count` numbers. */
static void read_doubles(Case *self, const Json *list, const char *name, double *out,
                         size_t count) {
    if (list->kind != J_ARRAY || list->count != count) {
        json_die("%s: %s has not %zu numbers", self->id, name, count);
    }
    for (const Json *item = list->first; item != NULL; item = item->next) {
        if (!json_double(item, out++)) {
            json_die("%s: %s has a value that is no number", self->id, name);
        }
    }
}

static bool take_doubles(Case *self, const Json *object, const char *name, double *out,
                         size_t count) {
    const Json *list = take_kind(self, object, name, J_ARRAY);
    if (list == NULL) {
        return false;
    }
    read_doubles(self, list, name, out, count);
    return true;
}

/* `count` lists of `width` numbers each. */
static bool need_matrix(Case *self, const Json *object, const char *name, double *out,
                        size_t count, size_t width) {
    const Json *rows = need_kind(self, object, name, J_ARRAY);
    if (rows == NULL) {
        return false;
    }
    if (rows->count != count) {
        json_die("%s: %s has not %zu rows", self->id, name, count);
    }
    for (const Json *row = rows->first; row != NULL; row = row->next, out += width) {
        read_doubles(self, row, name, out, width);
    }
    return true;
}

static bool need_doubles(Case *self, const Json *object, const char *name, double *out,
                         size_t count) {
    if (!take_doubles(self, object, name, out, count)) {
        case_missing(self, name);
        return false;
    }
    return true;
}

/* A list of numbers of any length up to MAX_ROWS. */
static bool need_series(Case *self, const char *name, double *out, size_t *count) {
    const Json *list = need_kind(self, self->input, name, J_ARRAY);
    if (list == NULL) {
        return false;
    }
    if (list->count > MAX_ROWS) {
        json_die("%s: %s has more than %d values", self->id, name, MAX_ROWS);
    }
    *count = list->count;
    return take_doubles(self, self->input, name, out, *count);
}

/* A list of strings of any length up to MAX_ROWS. */
static size_t texts(Case *self, const Json *list, const char **out) {
    size_t count = 0;
    for (const Json *item = list->first; item != NULL; item = item->next) {
        if (item->kind != J_STRING || count == MAX_ROWS) {
            json_die("%s: a list of at most %d strings is expected", self->id, MAX_ROWS);
        }
        out[count++] = item->text;
    }
    return count;
}

typedef struct {
    const char *label;
    uint32_t code;
} Choice;

/* The code of a label; false when the option is not stated. */
static bool take_choice(Case *self, const Json *object, const char *name, const Choice *choices,
                        size_t count, uint32_t *out) {
    const char *label = take_text(self, object, name);
    if (label == NULL) {
        return false;
    }
    for (size_t i = 0; i < count; i++) {
        if (strcmp(choices[i].label, label) == 0) {
            *out = choices[i].code;
            return true;
        }
    }
    json_die("%s: %s has no value %s", self->id, name, label);
    return false;
}

#define TAKE_CHOICE(self, object, name, choices, out) \
    take_choice(self, object, name, choices, sizeof(choices) / sizeof((choices)[0]), out)

static const double DEGREE = 3.14159265358979323846 / 180.0;

/* A place given in degrees, at height 0 unless a height is named. */
static bool need_geodetic(Case *self, const char *latitude, const char *longitude,
                          const char *height, struct SidereonGeodetic *out) {
    double degrees[2];
    out->height_m = 0.0;
    if (!need_double(self, self->input, latitude, &degrees[0]) ||
        !need_double(self, self->input, longitude, &degrees[1]) ||
        (height != NULL && !need_double(self, self->input, height, &out->height_m))) {
        return false;
    }
    out->lat_rad = degrees[0] * DEGREE;
    out->lon_rad = degrees[1] * DEGREE;
    return true;
}

/* ---- refusals ---- */

/* The kind and the field of an engine error, from its JSON description. The outermost
 * error that names a field decides; otherwise the innermost cause does. */
static void refuse_described(Case *self, const Json *error, const char *otherwise) {
    static const struct {
        const char *cause;
        const char *kind;
        const char *field;
    } causes[] = {
        {"no_observations", "invalid_input", "observations"},
        {"duplicate_observation", "invalid_input", "observations"},
        {"invalid_observation", "invalid_input", "observations"},
        {"invalid_carrier", "invalid_input", "carrier_hz"},
        {"invalid_receiver_state", "invalid_input", "receiver_position_m"},
        {"missing_approx_position", "invalid_input", "initial_position_m"},
        {"missing_galileo_nequick_coefficients", "invalid_input", "galileo_ionosphere"},
        {"empty_epochs", "invalid_input", "epochs"},
        {"epoch_required", "invalid_input", "utc_julian_date"},
        {"unsupported", "unsupported", NULL},
        {"invalid_precision", "invalid_input", "fractional_digits"},
        {"undefined_frame", "no_solution", NULL},
        {"degenerate_geometry_rank_deficient", "no_solution", NULL},
        {"degenerate_geometry_gdop", "no_solution", NULL},
        {"degenerate_geometry_pdop", "no_solution", NULL},
        {"implausible_position", "no_solution", NULL},
        {"no_convergence", "no_solution", NULL},
        {"invalid_input", "invalid_input", NULL},
        {"ut1_outside_coverage", "unsupported", NULL},
    };
    /* The names of the C interface that differ from those of the cases. */
    static const char *const names[][2] = {
        {"coarse_step_seconds", "step_s"},
        {"element.eccentricity", "eccentricity"},
        {"step_seconds", "step_s"},
        {"time_tolerance_seconds", "time_tolerance_s"},
        {"end_time", "end"},
        {"start_time", "start"},
        {"los", "lines_of_sight"},
        {"tow_s", "time_of_week_s"},
        {"gcrs_position_km", "position_km"},
    };
    while (error != NULL && error->kind == J_OBJECT) {
        const Json *kind = json_get(error, "kind");
        const Json *members = json_get(error, "fields");
        const Json *field = members != NULL ? json_get(members, "field") : NULL;
        const Json *cause = members != NULL ? json_get(members, "cause") : NULL;
        if (field != NULL && field->kind == J_STRING) {
            const char *name = field->text;
            for (size_t i = 0; i < sizeof names / sizeof names[0]; i++) {
                if (strcmp(names[i][0], name) == 0) {
                    name = names[i][1];
                    break;
                }
            }
            case_error(self, "invalid_input", name);
            return;
        }
        if (cause != NULL && cause->kind == J_OBJECT) {
            error = cause;
            continue;
        }
        for (size_t i = 0; kind != NULL && i < sizeof causes / sizeof causes[0]; i++) {
            if (kind->kind == J_STRING && strcmp(kind->text, causes[i].cause) == 0) {
                case_error(self, causes[i].kind, causes[i].field);
                return;
            }
        }
        break;
    }
    case_error(self, otherwise, NULL);
}

static const char *kind_of_status(enum SidereonStatus status, const char *failed) {
    switch (status) {
    case SIDEREON_STATUS_INVALID_ARGUMENT:
    case SIDEREON_STATUS_INVALID_TOKEN:
        return "invalid_input";
    case SIDEREON_STATUS_SP3_PARSE:
        return "parse";
    case SIDEREON_STATUS_SOLVE:
        return failed;
    case SIDEREON_STATUS_UT1_OUTSIDE_COVERAGE:
        return "unsupported";
    default:
        return "unexpected status";
    }
}

/* A refusal by a function that tells its reason by status and message only. `failed` is
 * the meaning of SIDEREON_STATUS_SOLVE for the call. */
static void refuse(Case *self, enum SidereonStatus status, const char *failed) {
    case_error(self, kind_of_status(status, failed), NULL);
}

/* A refusal by a function that also leaves an engine error record. */
static void refuse_recorded(Case *self, enum SidereonStatus status, const char *failed) {
    const char *otherwise = kind_of_status(status, failed);
    size_t written = 0;
    size_t required = 0;
    (void)sidereon_last_engine_error_payload(NULL, 0, &written, &required);
    if (required == 0) {
        case_error(self, otherwise, NULL);
        return;
    }
    char *text = json_alloc(required + 1);
    if (sidereon_last_engine_error_payload((uint8_t *)text, required, &written, &required) !=
        SIDEREON_STATUS_OK) {
        json_die("%s: the engine error cannot be read", self->id);
    }
    refuse_described(self, json_get(json_parse("engine error", text, written), "error"),
                     otherwise);
}

/* A call that has no reason to fail once the call under test has succeeded. */
static void must(Case *self, enum SidereonStatus status) {
    if (status != SIDEREON_STATUS_OK) {
        char message[1024];
        sidereon_last_error_message(message, sizeof message);
        json_die("%s: status %d: %s", self->id, (int)status, message);
    }
}

/* ---- times ---- */

static const Choice time_scales[] = {
    {"UTC", SIDEREON_TIME_SCALE_UTC},   {"TAI", SIDEREON_TIME_SCALE_TAI},
    {"TT", SIDEREON_TIME_SCALE_TT},     {"TCG", SIDEREON_TIME_SCALE_TCG},
    {"TDB", SIDEREON_TIME_SCALE_TDB},   {"TCB", SIDEREON_TIME_SCALE_TCB},
    {"GPST", SIDEREON_TIME_SCALE_GPST}, {"GST", SIDEREON_TIME_SCALE_GST},
    {"BDT", SIDEREON_TIME_SCALE_BDT},   {"GLONASST", SIDEREON_TIME_SCALE_GLONASST},
    {"QZSST", SIDEREON_TIME_SCALE_QZSST},
};

static const char *time_scale_label(uint32_t code) {
    for (size_t i = 0; i < sizeof time_scales / sizeof time_scales[0]; i++) {
        if (time_scales[i].code == code) {
            return time_scales[i].label;
        }
    }
    return "?";
}

static bool civil(Case *self, const Json *time, uint32_t scale, struct SidereonClockEpoch *out) {
    double fields[5];
    double second = 0.0;
    if (!need_doubles(self, time, "civil", fields, 5) ||
        !need_double(self, time, "second", &second)) {
        return false;
    }
    enum SidereonStatus status = sidereon_instant_from_calendar(
        scale, (int32_t)fields[0], (uint8_t)fields[1], (uint8_t)fields[2], (uint8_t)fields[3],
        (uint8_t)fields[4], second, out);
    if (status != SIDEREON_STATUS_OK) {
        case_error(self, "invalid_input", "time");
        return false;
    }
    return true;
}

/* A time with its scale. */
static bool time_of(Case *self, const Json *object, const char *name,
                    struct SidereonClockEpoch *out) {
    const Json *time = need_kind(self, object, name, J_OBJECT);
    uint32_t scale = 0;
    int64_t unix_us = 0;
    if (time == NULL) {
        return false;
    }
    if (!TAKE_CHOICE(self, time, "scale", time_scales, &scale)) {
        case_missing(self, "scale");
        return false;
    }
    if (!take_integer(self, time, "unix_us", &unix_us)) {
        return civil(self, time, scale, out);
    }
    if (sidereon_instant_from_unix_microseconds(scale, unix_us, out) != SIDEREON_STATUS_OK) {
        case_error(self, "invalid_input", name);
        return false;
    }
    return true;
}

static bool need_time(Case *self, const char *name, struct SidereonClockEpoch *out) {
    return time_of(self, self->input, name, out);
}

static bool need_seconds(Case *self, const char *name, double *out) {
    struct SidereonClockEpoch epoch;
    if (!need_time(self, name, &epoch)) {
        return false;
    }
    must(self, sidereon_instant_to_j2000_seconds(&epoch, out));
    return true;
}

/* Whole microseconds since 1970 of a time in UTC. */
static bool need_unix_us(Case *self, const char *name, int64_t *out) {
    const Json *time = need_kind(self, self->input, name, J_OBJECT);
    const char *scale = time != NULL ? need_text(self, time, "scale") : NULL;
    if (scale == NULL) {
        return false;
    }
    if (strcmp(scale, "UTC") != 0) {
        json_die("%s: %s is not in UTC", self->id, name);
    }
    return need_integer(self, time, "unix_us", out);
}

/* The second of the day and the fractional day of the year, on the scale of the epoch. */
static void day_fields(Case *self, const struct SidereonClockEpoch *epoch, double *second_of_day,
                       double *day_of_year) {
    struct SidereonCalendarDateTime calendar;
    int32_t year = 0;
    must(self, sidereon_instant_to_calendar(epoch, &calendar));
    must(self, sidereon_instant_to_day_of_year(epoch, &year, day_of_year));
    *second_of_day = calendar.hour * 3600.0 + calendar.minute * 60.0 + calendar.second;
}

/* ---- results ---- */

static Json *of_tokens(const struct SidereonSatelliteToken *tokens, size_t count) {
    Json *list = json_new(J_ARRAY);
    for (size_t i = 0; i < count; i++) {
        json_append(list, NULL, json_of_text(tokens[i].bytes));
    }
    return list;
}

static Json *of_count(size_t count) {
    return json_of_integer((int64_t)count);
}

/* ---- positioning ---- */

static struct SidereonBroadcastEphemeris *navigation(Case *self) {
    const Json *file = need_kind(self, self->input, "navigation", J_OBJECT);
    if (file == NULL) {
        return NULL;
    }
    size_t length = 0;
    char *bytes = case_file(self, file, &length);
    struct SidereonBroadcastEphemeris *broadcast = NULL;
    if (sidereon_broadcast_ephemeris_parse_nav((const uint8_t *)bytes, length, &broadcast) !=
        SIDEREON_STATUS_OK) {
        case_unreadable(self);
    }
    free(bytes);
    return broadcast;
}

static struct SidereonRinexObs *observation_file(Case *self) {
    const Json *file = need_kind(self, self->input, "observations", J_OBJECT);
    if (file == NULL) {
        return NULL;
    }
    size_t length = 0;
    char *bytes = case_file(self, file, &length);
    struct SidereonRinexObs *observations = NULL;
    if (sidereon_rinex_obs_parse((const uint8_t *)bytes, length, &observations) !=
        SIDEREON_STATUS_OK) {
        case_unreadable(self);
    }
    free(bytes);
    return observations;
}

static const Choice troposphere_models[] = {
    {"rtklib", SIDEREON_TROPOSPHERE_MODEL_RTKLIB},
    {"saastamoinen_niell", SIDEREON_TROPOSPHERE_MODEL_SAASTAMOINEN_NIELL},
};

static const Choice galileo_models[] = {
    {"gps_klobuchar", SIDEREON_GALILEO_IONOSPHERE_MODEL_GPS_KLOBUCHAR},
    {"nequick_g", SIDEREON_GALILEO_IONOSPHERE_MODEL_NEQUICK_G},
};

static bool robust_options(Case *self, struct SidereonSppRobustConfig *out) {
    const Json *stated = take_kind(self, self->options, "robust", J_OBJECT);
    if (stated == NULL) {
        return false;
    }
    take_double(self, stated, "huber_k", &out->huber_k);
    take_double(self, stated, "scale_floor_m", &out->scale_floor_m);
    take_size(self, stated, "max_outer", &out->max_outer);
    take_double(self, stated, "outer_tol_m", &out->outer_tol_m);
    return true;
}

/* False when a member of the weather is missing. */
static bool weather_options(Case *self, double *pressure, double *temperature, double *humidity) {
    const Json *stated = take_kind(self, self->options, "weather", J_OBJECT);
    return stated == NULL || (need_double(self, stated, "pressure_hpa", pressure) &&
                              need_double(self, stated, "temperature_k", temperature) &&
                              need_double(self, stated, "relative_humidity", humidity));
}

/* Whether a limit is stated. */
static bool policy_options(Case *self, struct SidereonSppSolvePolicy *out) {
    double max_gdop = 0.0;
    double max_pdop = 0.0;
    bool gdop = take_double(self, self->options, "max_gdop", &max_gdop);
    bool pdop = take_double(self, self->options, "max_pdop", &max_pdop);
    if (gdop) {
        out->validation.max_gdop_enabled = true;
        out->validation.max_gdop = max_gdop;
    }
    if (pdop) {
        out->validation.max_pdop_enabled = true;
        out->validation.max_pdop = max_pdop;
    }
    out->use_validation_options = out->use_validation_options || gdop || pdop;
    return gdop || pdop;
}

static const Choice systems[] = {
    {"G", SIDEREON_GNSS_SYSTEM_GPS},     {"R", SIDEREON_GNSS_SYSTEM_GLONASS},
    {"E", SIDEREON_GNSS_SYSTEM_GALILEO}, {"C", SIDEREON_GNSS_SYSTEM_BEI_DOU},
    {"J", SIDEREON_GNSS_SYSTEM_QZSS},    {"I", SIDEREON_GNSS_SYSTEM_NAVIC},
    {"S", SIDEREON_GNSS_SYSTEM_SBAS},
};

static uint32_t system_code(Case *self, const char *letter) {
    for (size_t i = 0; i < sizeof systems / sizeof systems[0]; i++) {
        if (strcmp(systems[i].label, letter) == 0) {
            return systems[i].code;
        }
    }
    json_die("%s: no system %s", self->id, letter);
    return 0;
}

static const char *letter_of_system(Case *self, uint32_t code) {
    for (size_t i = 0; i < sizeof systems / sizeof systems[0]; i++) {
        if (systems[i].code == code) {
            return systems[i].label;
        }
    }
    json_die("%s: system %u has no letter", self->id, code);
    return NULL;
}

/* The model that corrected each used system, by the letter of the system. */
static Json *ionosphere_models(Case *self, const struct SidereonSppSolution *solution) {
    static const Choice models[] = {
        {"gps_klobuchar", SIDEREON_APPLIED_IONOSPHERE_GPS_KLOBUCHAR},
        {"beidou_klobuchar", SIDEREON_APPLIED_IONOSPHERE_BEIDOU_KLOBUCHAR},
        {"nequick_g", SIDEREON_APPLIED_IONOSPHERE_NEQUICK_G},
        {"qzss_wide_area_klobuchar", SIDEREON_APPLIED_IONOSPHERE_QZSS_WIDE_AREA_KLOBUCHAR},
        {"qzss_japan_area_klobuchar", SIDEREON_APPLIED_IONOSPHERE_QZSS_JAPAN_AREA_KLOBUCHAR},
        {"navic_klobuchar", SIDEREON_APPLIED_IONOSPHERE_NAVIC_KLOBUCHAR},
        {"sbas_grid", SIDEREON_APPLIED_IONOSPHERE_SBAS_GRID},
    };
    struct SidereonSystemIonosphere rows[MAX_ROWS];
    size_t count = 0;
    size_t required = 0;
    Json *out = json_new(J_OBJECT);
    must(self, sidereon_spp_solution_ionosphere_models(solution, rows, MAX_ROWS, &count,
                                                       &required));
    for (size_t i = 0; i < count; i++) {
        const char *letter = letter_of_system(self, rows[i].system);
        const char *model = NULL;
        for (size_t j = 0; j < sizeof models / sizeof models[0]; j++) {
            if (models[j].code == rows[i].model) {
                model = models[j].label;
            }
        }
        if (model == NULL) {
            json_die("%s: ionosphere model %u is not known", self->id, rows[i].model);
        }
        json_append(out, letter, json_of_text(model));
    }
    return out;
}

/* Reads the solution results and frees the solution. */
static void solution_values(Case *self, struct SidereonSppSolution *solution) {
    double position[3];
    double clock = 0.0;
    struct SidereonGeodetic geodetic;
    bool present = false;
    struct SidereonSatelliteToken used[MAX_ROWS];
    struct SidereonSppRejectedSat rejected[MAX_ROWS];
    struct SidereonSatelliteToken rejected_tokens[MAX_ROWS];
    double residuals[MAX_ROWS];
    double residual_rms = 0.0;
    struct SidereonSppMetadata metadata;
    struct SidereonDop dop;
    size_t count = 0;
    size_t required = 0;

    must(self, sidereon_spp_solution_position(solution, position, 3));
    case_value(self, "position_m", json_of_f64s(position, 3));
    must(self, sidereon_spp_solution_rx_clock_s(solution, &clock));
    case_value(self, "clock_s", json_of_f64(clock));
    must(self, sidereon_spp_solution_geodetic(solution, &geodetic, &present));
    if (present) {
        case_value(self, "latitude_longitude_rad",
                   json_of_f64s((const double[]){geodetic.lat_rad, geodetic.lon_rad}, 2));
        case_value(self, "height_m", json_of_f64(geodetic.height_m));
    }
    must(self, sidereon_spp_solution_used_sat_ids(solution, used, MAX_ROWS, &count, &required));
    case_value(self, "used_satellites", of_tokens(used, count));
    must(self,
         sidereon_spp_solution_rejected_sats(solution, rejected, MAX_ROWS, &count, &required));
    for (size_t i = 0; i < count; i++) {
        rejected_tokens[i] = rejected[i].sat_id;
    }
    case_value(self, "rejected_satellites", of_tokens(rejected_tokens, count));
    must(self, sidereon_spp_solution_residuals(solution, residuals, MAX_ROWS, &count, &required));
    case_value(self, "residuals_m", json_of_f64s(residuals, count));
    must(self, sidereon_spp_solution_residual_rms_m(solution, &residual_rms));
    case_value(self, "residual_rms_m", json_of_f64(residual_rms));
    must(self, sidereon_spp_solution_metadata(solution, &metadata));
    case_value(self, "converged", json_of_bool(metadata.converged));
    case_value(self, "ionosphere_applied", json_of_bool(metadata.ionosphere_applied));
    case_value(self, "ionosphere_models", ionosphere_models(self, solution));
    case_value(self, "troposphere_applied", json_of_bool(metadata.troposphere_applied));
    case_value(self, "redundancy", json_of_integer(metadata.redundancy));
    if (sidereon_spp_solution_dop(solution, &dop) == SIDEREON_STATUS_OK) {
        case_value(self, "gdop", json_of_f64(dop.gdop));
        case_value(self, "pdop", json_of_f64(dop.pdop));
    } else {
        case_value(self, "gdop", json_new(J_NULL));
        case_value(self, "pdop", json_new(J_NULL));
    }
    sidereon_spp_solution_free(solution);
}

static bool rinex_options(Case *self, struct SidereonRinexSppOptionsV3 *out,
                          const char **satellites) {
    must(self, sidereon_rinex_spp_options_v3_init(out));
    struct SidereonRinexSppOptions *base = &out->base.base;
    take_bool(self, self->options, "ionosphere", &base->ionosphere);
    take_bool(self, self->options, "troposphere", &base->troposphere);
    TAKE_CHOICE(self, self->options, "troposphere_model", troposphere_models,
                &out->base.models.troposphere_model);
    TAKE_CHOICE(self, self->options, "galileo_ionosphere", galileo_models,
                &out->base.galileo_ionosphere);
    if (robust_options(self, &base->robust)) {
        base->robust_enabled = true;
    }
    if (take_doubles(self, self->options, "initial_position_m", base->initial_guess, 3)) {
        base->initial_guess_enabled = true;
        base->initial_guess[3] = 0.0;
    }
    const Json *list = take_kind(self, self->options, "satellites", J_ARRAY);
    if (list != NULL) {
        out->satellites_enabled = true;
        out->satellite_count = texts(self, list, satellites);
        out->satellites = satellites;
    }
    return weather_options(self, &base->pressure_hpa, &base->temperature_k,
                           &base->relative_humidity);
}

/* What both RINEX calls take. */
typedef struct {
    struct SidereonRinexObs *observations;
    struct SidereonBroadcastEphemeris *broadcast;
    int64_t epoch_index;
    struct SidereonRinexSppOptionsV3 options;
    const char *satellites[MAX_ROWS];
    struct SidereonSppSolvePolicy policy;
    bool has_policy;
} RinexInputs;

static bool rinex_inputs(Case *self, RinexInputs *out) {
    must(self, sidereon_spp_solve_policy_init(&out->policy));
    out->observations = observation_file(self);
    out->broadcast = out->observations != NULL ? navigation(self) : NULL;
    if (out->broadcast == NULL ||
        !need_integer(self, self->input, "epoch_index", &out->epoch_index) ||
        !rinex_options(self, &out->options, out->satellites)) {
        return false;
    }
    out->has_policy = policy_options(self, &out->policy);
    return true;
}

static void rinex_inputs_free(RinexInputs *inputs) {
    sidereon_broadcast_ephemeris_free(inputs->broadcast);
    sidereon_rinex_obs_free(inputs->observations);
}

static void no_such_epoch(Case *self) {
    case_error(self, "not_found", NULL);
}

static void rinex_row(Case *self, const struct SidereonRinexSppSolutions *rows, size_t index) {
    bool solved = false;
    must(self, sidereon_rinex_spp_solution_ok(rows, index, &solved));
    if (solved) {
        struct SidereonSppSolution *solution = NULL;
        must(self, sidereon_rinex_spp_solution(rows, index, &solution));
        solution_values(self, solution);
        return;
    }
    uint8_t text[4096];
    size_t written = 0;
    size_t required = 0;
    must(self, sidereon_rinex_spp_solution_error_payload(rows, index, text, sizeof text, &written,
                                                         &required));
    const Json *payload = json_parse("engine error", json_copy((char *)text, written), written);
    refuse_described(self, json_get(payload, "error"), "no_solution");
}

static void spp_solve_rinex(Case *self) {
    RinexInputs inputs = {0};
    struct SidereonRinexSppSolutions *rows = NULL;
    if (rinex_inputs(self, &inputs)) {
        enum SidereonStatus status = sidereon_solve_spp_from_rinex_obs_v3(
            inputs.broadcast, inputs.observations, &inputs.options, true,
            inputs.has_policy ? &inputs.policy : NULL, &rows);
        if (status != SIDEREON_STATUS_OK) {
            refuse_recorded(self, status, "no_solution");
        }
    }
    if (rows != NULL) {
        size_t count = 0;
        bool found = false;
        must(self, sidereon_rinex_spp_solutions_count(rows, &count));
        for (size_t i = 0; i < count && !found; i++) {
            struct SidereonRinexSppEpoch epoch;
            must(self, sidereon_rinex_spp_solutions_epoch(rows, i, &epoch));
            found = (int64_t)epoch.epoch_index == inputs.epoch_index;
            if (found) {
                rinex_row(self, rows, i);
            }
        }
        if (!found) {
            no_such_epoch(self);
        }
    }
    sidereon_rinex_spp_solutions_free(rows);
    rinex_inputs_free(&inputs);
}

static void solve_inputs(Case *self, const struct SidereonBroadcastEphemeris *broadcast,
                         const struct SidereonSppInputsV3 *inputs) {
    struct SidereonEphemerisSourceRef source;
    struct SidereonSppSolution *solution = NULL;
    must(self, sidereon_ephemeris_source_ref_broadcast(broadcast, &source));
    enum SidereonStatus status = sidereon_solve_spp_v3(&source, inputs, &solution);
    if (status != SIDEREON_STATUS_OK) {
        refuse_recorded(self, status, "no_solution");
        return;
    }
    solution_values(self, solution);
}

static void spp_solve_assembled(Case *self) {
    RinexInputs inputs = {0};
    struct SidereonRinexSppInputs *rows = NULL;
    if (rinex_inputs(self, &inputs)) {
        enum SidereonStatus status = sidereon_spp_inputs_from_rinex_obs_v3(
            inputs.observations, inputs.broadcast, &inputs.options, &rows);
        if (status != SIDEREON_STATUS_OK) {
            refuse_recorded(self, status, "no_solution");
        }
    }
    if (rows != NULL) {
        size_t count = 0;
        bool found = false;
        must(self, sidereon_rinex_spp_inputs_count(rows, &count));
        for (size_t i = 0; i < count && !found; i++) {
            struct SidereonRinexSppEpoch epoch;
            must(self, sidereon_rinex_spp_inputs_epoch(rows, i, &epoch));
            found = (int64_t)epoch.epoch_index == inputs.epoch_index;
            if (found) {
                struct SidereonSppInputsV3 assembled;
                must(self, sidereon_rinex_spp_inputs_epoch_inputs_v3(rows, i, &assembled));
                assembled.base.base.with_geodetic = true;
                policy_options(self, &assembled.base.policy);
                solve_inputs(self, inputs.broadcast, &assembled);
            }
        }
        if (!found) {
            no_such_epoch(self);
        }
    }
    sidereon_rinex_spp_inputs_free(rows);
    rinex_inputs_free(&inputs);
}

typedef struct {
    struct SidereonSppInputsV3 inputs;
    struct SidereonObservation observations[MAX_ROWS];
    struct SidereonGlonassChannel channels[MAX_ROWS];
} RowInputs;

static bool klobuchar_options(Case *self, const char *name, double *alpha, double *beta,
                              bool *stated) {
    const Json *set = take_kind(self, self->options, name, J_OBJECT);
    *stated = set != NULL;
    return set == NULL || (need_doubles(self, set, "alpha", alpha, 4) &&
                           need_doubles(self, set, "beta", beta, 4));
}

/* `epoch` holds the time and the observations. */
static bool row_inputs(Case *self, const Json *epoch, RowInputs *out) {
    struct SidereonSppInputsV3 *inputs = &out->inputs;
    must(self, sidereon_spp_inputs_v3_init(inputs));
    struct SidereonSppInputsV2 *middle = &inputs->base;
    struct SidereonSppInputs *base = &middle->base;
    struct SidereonClockEpoch time;
    if (!time_of(self, epoch, "time", &time)) {
        return false;
    }
    must(self, sidereon_instant_to_j2000_seconds(&time, &base->t_rx_j2000_s));
    day_fields(self, &time, &base->t_rx_second_of_day_s, &base->day_of_year);

    const Json *rows = need_kind(self, epoch, "observations", J_ARRAY);
    if (rows == NULL) {
        return false;
    }
    for (const Json *row = rows->first; row != NULL; row = row->next) {
        if (base->observation_count == MAX_ROWS) {
            json_die("%s: too many observations", self->id);
        }
        struct SidereonObservation *item = &out->observations[base->observation_count++];
        item->sat_id = need_text(self, row, "satellite");
        if (item->sat_id == NULL ||
            !need_double(self, row, "pseudorange_m", &item->pseudorange_m)) {
            return false;
        }
    }
    base->observations = out->observations;
    base->with_geodetic = true;
    take_bool(self, self->options, "ionosphere", &base->ionosphere);
    take_bool(self, self->options, "troposphere", &base->troposphere);
    if (take_doubles(self, self->options, "initial_position_m", base->initial_guess, 3)) {
        base->initial_guess[3] = 0.0;
    }
    TAKE_CHOICE(self, self->options, "troposphere_model", troposphere_models,
                &inputs->models.troposphere_model);
    if (robust_options(self, &middle->robust)) {
        middle->robust_enabled = true;
    }
    policy_options(self, &middle->policy);
    bool stated = false;
    if (!klobuchar_options(self, "klobuchar", base->klobuchar_alpha, base->klobuchar_beta,
                           &stated) ||
        !klobuchar_options(self, "beidou_klobuchar", middle->beidou_klobuchar_alpha,
                           middle->beidou_klobuchar_beta, &middle->beidou_klobuchar_enabled)) {
        return false;
    }
    double nequick[3];
    if (take_doubles(self, self->options, "galileo_nequick", nequick, 3)) {
        inputs->galileo_nequick =
            (struct SidereonGalileoNequickCoeffs){true, nequick[0], nequick[1], nequick[2]};
    }
    const char *galileo = take_text(self, self->options, "galileo_ionosphere");
    if (galileo != NULL) {
        if (strcmp(galileo, "gps_klobuchar") != 0) {
            json_die("%s: galileo_ionosphere has no value %s for rows", self->id, galileo);
        }
        must(self, sidereon_galileo_nequick_use_gps_klobuchar(&inputs->galileo_nequick));
    }
    const Json *channels = take_kind(self, self->options, "glonass_channels", J_ARRAY);
    for (const Json *item = channels != NULL ? channels->first : NULL; item != NULL;
         item = item->next) {
        int64_t slot = 0;
        int64_t channel = 0;
        if (middle->glonass_channel_count == MAX_ROWS) {
            json_die("%s: too many channels", self->id);
        }
        if (!need_integer(self, item, "slot", &slot) ||
            !need_integer(self, item, "channel", &channel)) {
            return false;
        }
        out->channels[middle->glonass_channel_count++] =
            (struct SidereonGlonassChannel){(uint8_t)slot, (int8_t)channel};
        middle->glonass_channels = out->channels;
    }
    return weather_options(self, &base->pressure_hpa, &base->temperature_k,
                           &base->relative_humidity);
}

static void spp_solve_rows(Case *self) {
    RowInputs rows = {0};
    struct SidereonBroadcastEphemeris *broadcast = navigation(self);
    if (broadcast != NULL && row_inputs(self, self->input, &rows)) {
        solve_inputs(self, broadcast, &rows.inputs);
    }
    sidereon_broadcast_ephemeris_free(broadcast);
}

static const char *quality_field(void) {
    switch (sidereon_last_quality_error_kind()) {
    case SIDEREON_QUALITY_ERROR_KIND_INVALID_PROBABILITY:
        return "p_fa";
    case SIDEREON_QUALITY_ERROR_KIND_INVALID_RESIDUALS:
        return "residuals_m";
    case SIDEREON_QUALITY_ERROR_KIND_MISSING_VARIANCES:
    case SIDEREON_QUALITY_ERROR_KIND_INVALID_VARIANCE:
        return "variances_m2";
    case SIDEREON_QUALITY_ERROR_KIND_INVALID_WEIGHT:
        return "weights";
    case SIDEREON_QUALITY_ERROR_KIND_INVALID_SYSTEM_COUNT:
        return "system_count";
    case SIDEREON_QUALITY_ERROR_KIND_INVALID_DOF:
        return "degrees_of_freedom";
    default:
        return NULL;
    }
}

static void fde_solve_rows(Case *self) {
    RowInputs rows = {0};
    struct SidereonFdeOptions options;
    struct SidereonFdeSolution *result = NULL;
    struct SidereonBroadcastEphemeris *broadcast = navigation(self);
    if (broadcast != NULL && row_inputs(self, self->input, &rows)) {
        must(self, sidereon_fde_options_init(&options));
        take_double(self, self->options, "p_fa", &options.p_fa);
        take_size(self, self->options, "max_exclusions", &options.max_exclusions);
        take_double(self, self->options, "max_exclusion_rms_m", &options.max_exclusion_rms_m);
        if (rows.inputs.base.policy.use_validation_options) {
            options.use_validation_options = true;
            options.validation = rows.inputs.base.policy.validation;
        }
        enum SidereonStatus status =
            sidereon_fde_solve_broadcast_v2(broadcast, &rows.inputs, &options, &result);
        if (status != SIDEREON_STATUS_OK) {
            refuse_recorded(self, status, "no_solution");
            /* The settings of the test have an error kind of their own. */
            const char *field = quality_field();
            if (field != NULL && strstr(self->error_message, "RAIM options invalid") != NULL) {
                self->error_field = json_copy(field, strlen(field));
            }
        }
    }
    if (result != NULL) {
        struct SidereonSppSolution *solution = NULL;
        struct SidereonSatelliteToken excluded[MAX_ROWS];
        struct SidereonRaimResult raim;
        size_t count = 0;
        size_t required = 0;
        must(self, sidereon_fde_solution_solution(result, &solution));
        solution_values(self, solution);
        must(self,
             sidereon_fde_solution_excluded_sats(result, excluded, MAX_ROWS, &count, &required));
        case_value(self, "excluded_satellites", of_tokens(excluded, count));
        must(self, sidereon_fde_solution_raim(result, &raim));
        case_value(self, "fault_detected", json_of_bool(raim.fault_detected));
    }
    sidereon_fde_solution_free(result);
    sidereon_broadcast_ephemeris_free(broadcast);
}

static void static_values(Case *self, const struct SidereonStaticPositionSolution *solution,
                          size_t epoch_count) {
    double position[3];
    double clocks[MAX_ROWS];
    struct SidereonStaticPositionClockBias biases[MAX_ROWS];
    struct SidereonStaticPositionResidual residuals[MAX_ROWS];
    size_t count = 0;
    size_t required = 0;
    must(self, sidereon_static_position_solution_position(solution, position, 3));
    case_value(self, "position_m", json_of_f64s(position, 3));
    must(self, sidereon_static_position_solution_clock_biases(solution, biases, MAX_ROWS, &count,
                                                              &required));
    for (size_t i = 0; i < count; i++) {
        clocks[i] = biases[i].clock_s;
    }
    case_value(self, "clocks_s", json_of_f64s(clocks, count));
    must(self, sidereon_static_position_solution_residuals(solution, residuals, MAX_ROWS, &count,
                                                           &required));
    Json *used = json_new(J_ARRAY);
    for (size_t epoch = 0; epoch < epoch_count; epoch++) {
        Json *satellites = json_append(used, NULL, json_new(J_ARRAY));
        for (size_t i = 0; i < count; i++) {
            if (residuals[i].epoch_index == epoch) {
                json_append(satellites, NULL, json_of_text(residuals[i].sat_id.bytes));
            }
        }
    }
    case_value(self, "used_satellites", used);
}

/* The start, robust weighting and the models belong to the whole solve in C. */
static void static_solve(Case *self) {
    const Json *list = need_kind(self, self->input, "epochs", J_ARRAY);
    struct SidereonBroadcastEphemeris *broadcast = list != NULL ? navigation(self) : NULL;
    if (broadcast == NULL) {
        return;
    }
    struct SidereonStaticPositionEpochV3 *epochs = json_alloc(list->count * sizeof *epochs);
    struct SidereonStaticPositionOptionsV2 options;
    size_t count = 0;
    bool read = true;
    must(self, sidereon_static_position_options_v2_init(&options));
    take_doubles(self, self->options, "initial_position_m", options.base.initial_position_m, 3);
    options.base.robust_enabled = robust_options(self, &options.base.robust);
    for (const Json *epoch = list->first; epoch != NULL && read; epoch = epoch->next) {
        RowInputs *rows = json_alloc(sizeof *rows);
        must(self, sidereon_static_position_epoch_v3_init(&epochs[count]));
        read = row_inputs(self, epoch, rows);
        rows->inputs.base.robust_enabled = false;
        epochs[count++].inputs = rows->inputs;
    }
    /* Without an epoch nothing has read the options. */
    if (read && count == 0) {
        RowInputs *rows = json_alloc(sizeof *rows);
        take_bool(self, self->options, "ionosphere", &rows->inputs.base.base.ionosphere);
        take_bool(self, self->options, "troposphere", &rows->inputs.base.base.troposphere);
    }
    if (read) {
        struct SidereonStaticPositionSolution *solution = NULL;
        enum SidereonStaticPositionErrorKind error;
        enum SidereonStatus status = sidereon_solve_static_position_broadcast_v3(
            broadcast, epochs, count, &options, &error, &solution);
        if (status == SIDEREON_STATUS_OK) {
            static_values(self, solution, count);
        } else {
            refuse_recorded(self, status, "no_solution");
        }
        sidereon_static_position_solution_free(solution);
    }
    sidereon_broadcast_ephemeris_free(broadcast);
}

static void dop_from_line_of_sight(Case *self) {
    struct SidereonLineOfSight lines[MAX_ROWS];
    double weights[MAX_ROWS];
    size_t count = 0;
    struct SidereonGeodetic receiver;
    struct SidereonDop dop;
    const Json *list = need_kind(self, self->input, "lines_of_sight", J_ARRAY);
    if (list == NULL || !need_series(self, "weights", weights, &count) ||
        !need_geodetic(self, "latitude_deg", "longitude_deg", NULL, &receiver)) {
        return;
    }
    if (list->count != count) {
        json_die("%s: one weight for each line of sight is expected", self->id);
    }
    size_t index = 0;
    for (const Json *line = list->first; line != NULL; line = line->next) {
        double vector[3];
        read_doubles(self, line, "lines_of_sight", vector, 3);
        lines[index++] = (struct SidereonLineOfSight){vector[0], vector[1], vector[2]};
    }
    enum SidereonStatus status = sidereon_dop(lines, weights, count, receiver, &dop);
    if (status != SIDEREON_STATUS_OK) {
        refuse_recorded(self, status, "no_solution");
        return;
    }
    case_value(self, "gdop", json_of_f64(dop.gdop));
    case_value(self, "pdop", json_of_f64(dop.pdop));
    case_value(self, "hdop", json_of_f64(dop.hdop));
    case_value(self, "vdop", json_of_f64(dop.vdop));
    case_value(self, "tdop", json_of_f64(dop.tdop));
}

static enum SidereonStatus pseudoranges_of_signals(Case *self,
                                                   const struct SidereonRinexObs *observations,
                                                   size_t epoch_index, const Json *signals,
                                                   struct SidereonRinexObsPseudorange *rows,
                                                   size_t *count, size_t *required) {
    struct SidereonRinexObsCodeSelection selections[sizeof systems / sizeof systems[0]];
    size_t selected = 0;
    for (const Json *item = signals->first; item != NULL; item = item->next) {
        const Json *list = take_kind(self, signals, item->key, J_ARRAY);
        const char **codes = json_alloc(MAX_ROWS * sizeof *codes);
        if (selected == sizeof systems / sizeof systems[0]) {
            json_die("%s: too many systems", self->id);
        }
        selections[selected++] = (struct SidereonRinexObsCodeSelection){
            system_code(self, item->key), codes, texts(self, list, codes)};
    }
    enum SidereonStatus status = sidereon_rinex_obs_pseudoranges_with_policy(
        observations, epoch_index, selections, selected, true, rows, MAX_ROWS, count, required);
    for (size_t i = 0; i < selected; i++) {
        free((void *)selections[i].codes);
    }
    return status;
}

static void rinex_obs_pseudoranges(Case *self) {
    int64_t epoch_index = 0;
    size_t epochs = 0;
    struct SidereonRinexObs *observations = observation_file(self);
    if (observations != NULL && need_integer(self, self->input, "epoch_index", &epoch_index)) {
        struct SidereonRinexObsPseudorange rows[MAX_ROWS];
        size_t count = 0;
        size_t required = 0;
        must(self, sidereon_rinex_obs_epoch_count(observations, &epochs));
        const Json *signals = take_kind(self, self->options, "signals", J_OBJECT);
        enum SidereonStatus status =
            signals != NULL
                ? pseudoranges_of_signals(self, observations, (size_t)epoch_index, signals, rows,
                                          &count, &required)
                : sidereon_rinex_obs_pseudoranges(observations, (size_t)epoch_index, rows,
                                                  MAX_ROWS, &count, &required);
        if (status == SIDEREON_STATUS_OK) {
            Json *satellites = json_new(J_ARRAY);
            Json *ranges = json_new(J_ARRAY);
            for (size_t i = 0; i < count; i++) {
                json_append(satellites, NULL, json_of_text(rows[i].sat_id.bytes));
                json_append(ranges, NULL, json_of_f64(rows[i].pseudorange_m));
            }
            case_value(self, "satellites", satellites);
            case_value(self, "pseudoranges_m", ranges);
        } else if ((size_t)epoch_index >= epochs) {
            no_such_epoch(self);
        } else if (signals != NULL && status == SIDEREON_STATUS_INVALID_ARGUMENT) {
            case_error(self, "invalid_input", "signals");
        } else {
            refuse(self, status, "no_solution");
        }
    }
    sidereon_rinex_obs_free(observations);
}

static void combinations_ionosphere_free(Case *self) {
    double observation[2];
    double frequency[2];
    double combined = 0.0;
    if (!need_double(self, self->input, "observation_1_m", &observation[0]) ||
        !need_double(self, self->input, "observation_2_m", &observation[1]) ||
        !need_double(self, self->input, "frequency_1_hz", &frequency[0]) ||
        !need_double(self, self->input, "frequency_2_hz", &frequency[1])) {
        return;
    }
    enum SidereonStatus status = sidereon_combination_ionosphere_free(
        observation[0], observation[1], frequency[0], frequency[1], &combined);
    if (status == SIDEREON_STATUS_OK) {
        case_value(self, "combined_m", json_of_f64(combined));
    } else {
        refuse(self, status, "no_solution");
    }
}

static bool velocity_rows(Case *self, struct SidereonVelocityObservation *out, size_t *count) {
    const Json *rows = need_kind(self, self->input, "observations", J_ARRAY);
    if (rows == NULL) {
        return false;
    }
    for (const Json *row = rows->first; row != NULL; row = row->next) {
        if (*count == MAX_ROWS) {
            json_die("%s: too many observations", self->id);
        }
        struct SidereonVelocityObservation *item = &out[(*count)++];
        *item = (struct SidereonVelocityObservation){0};
        item->sat_id = need_text(self, row, "satellite");
        if (item->sat_id == NULL || !need_double(self, row, "doppler_hz", &item->value) ||
            !need_double(self, row, "carrier_hz", &item->carrier_hz)) {
            return false;
        }
        take_double(self, row, "satellite_clock_drift_s_s", &item->sat_clock_drift_s_s);
    }
    return true;
}

static void velocity_solve_doppler(Case *self) {
    struct SidereonVelocityObservation rows[MAX_ROWS];
    size_t count = 0;
    double time = 0.0;
    double receiver[3];
    struct SidereonVelocityOptions options;
    struct SidereonVelocitySolution *solution = NULL;
    struct SidereonBroadcastEphemeris *broadcast = navigation(self);
    if (broadcast != NULL && velocity_rows(self, rows, &count) &&
        need_seconds(self, "time", &time) &&
        need_doubles(self, self->input, "receiver_position_m", receiver, 3)) {
        must(self, sidereon_velocity_options_init(&options));
        options.observable = SIDEREON_VELOCITY_OBSERVABLE_DOPPLER;
        take_bool(self, self->options, "light_time", &options.light_time);
        take_bool(self, self->options, "sagnac", &options.sagnac);
        enum SidereonStatus status = sidereon_solve_velocity_broadcast(
            broadcast, rows, count, receiver, time, &options, &solution);
        if (status != SIDEREON_STATUS_OK) {
            refuse_recorded(self, status, "no_solution");
        }
    }
    if (solution != NULL) {
        double velocity[3];
        double number = 0.0;
        double residuals[MAX_ROWS];
        struct SidereonSatelliteToken used[MAX_ROWS];
        size_t required = 0;
        must(self, sidereon_velocity_solution_velocity(solution, velocity, 3));
        case_value(self, "velocity_m_s", json_of_f64s(velocity, 3));
        must(self, sidereon_velocity_solution_speed(solution, &number));
        case_value(self, "speed_m_s", json_of_f64(number));
        must(self, sidereon_velocity_solution_clock_drift(solution, &number));
        case_value(self, "clock_drift_s_s", json_of_f64(number));
        must(self, sidereon_velocity_solution_used_sat_ids(solution, used, MAX_ROWS, &count,
                                                           &required));
        case_value(self, "used_satellites", of_tokens(used, count));
        must(self, sidereon_velocity_solution_residuals(solution, residuals, MAX_ROWS, &count,
                                                        &required));
        case_value(self, "residuals_m_s", json_of_f64s(residuals, count));
    }
    sidereon_velocity_solution_free(solution);
    sidereon_broadcast_ephemeris_free(broadcast);
}

static void velocity_doppler_to_range_rate(Case *self) {
    double doppler = 0.0;
    double carrier = 0.0;
    double range_rate = 0.0;
    if (!need_double(self, self->input, "doppler_hz", &doppler) ||
        !need_double(self, self->input, "carrier_hz", &carrier)) {
        return;
    }
    enum SidereonStatus status = sidereon_doppler_to_range_rate(doppler, carrier, &range_rate);
    if (status != SIDEREON_STATUS_OK) {
        refuse_recorded(self, status, "invalid_input");
        return;
    }
    case_value(self, "range_rate_m_s", json_of_f64(range_rate));
}

static void raim_check(Case *self) {
    static const Choice weights[] = {
        {"solution", SIDEREON_RAIM_WEIGHTS_MODE_SOLUTION},
        {"unit", SIDEREON_RAIM_WEIGHTS_MODE_UNIT},
    };
    const char *satellites[MAX_ROWS];
    double residuals[MAX_ROWS];
    double variances[MAX_ROWS];
    size_t count = 0;
    struct SidereonFdeOptions defaults;
    struct SidereonRaimResult result;
    const Json *list = need_kind(self, self->input, "satellites", J_ARRAY);
    if (list == NULL || !need_series(self, "residuals_m", residuals, &count)) {
        return;
    }
    if (texts(self, list, satellites) != count) {
        json_die("%s: one residual for each satellite is expected", self->id);
    }
    bool has_variances = take_doubles(self, self->input, "variances_m2", variances, count);
    /* sidereon_raim takes every value; the defaults are those of sidereon_fde_options_init. */
    must(self, sidereon_fde_options_init(&defaults));
    take_double(self, self->options, "p_fa", &defaults.p_fa);
    TAKE_CHOICE(self, self->options, "weights", weights, &defaults.weights_mode);
    struct SidereonFdeRaimWeight stated[MAX_ROWS];
    size_t stated_count = 0;
    const Json *by_satellite = take_kind(self, self->options, "satellite_weights", J_OBJECT);
    if (by_satellite != NULL) {
        defaults.weights_mode = SIDEREON_RAIM_WEIGHTS_MODE_BY_SATELLITE;
        for (Json *item = by_satellite->first; item != NULL; item = item->next) {
            if (stated_count == MAX_ROWS || item->key == NULL) {
                json_die("%s: at most %d weights by satellite are expected", self->id, MAX_ROWS);
            }
            stated[stated_count].sat_id = item->key;
            take_double(self, by_satellite, item->key, &stated[stated_count++].weight);
        }
    }
    defaults.n_systems_enabled =
        take_integer(self, self->options, "system_count", &defaults.n_systems);
    enum SidereonStatus status = sidereon_raim(
        satellites, residuals, has_variances ? variances : NULL, count, defaults.p_fa,
        defaults.weights_mode, stated_count > 0 ? stated : NULL, stated_count, defaults.n_systems_enabled, defaults.n_systems, &result);
    if (status != SIDEREON_STATUS_OK) {
        case_error(self, kind_of_status(status, "no_solution"), quality_field());
        return;
    }
    case_value(self, "fault_detected", json_of_bool(result.fault_detected));
    case_value(self, "test_statistic", json_of_f64(result.test_statistic));
    case_value(self, "threshold",
               result.has_threshold ? json_of_f64(result.threshold) : json_new(J_NULL));
    case_value(self, "degrees_of_freedom", json_of_integer(result.dof));
    case_value(self, "testable", json_of_bool(result.testable));
    case_value(self, "worst_satellite",
               result.has_worst_sat ? json_of_text(result.worst_sat) : json_new(J_NULL));
}

static void quality_check_solution(Case *self) {
    struct SidereonSolutionValues values = {0};
    struct SidereonSolutionValidationOptions options;
    double residuals[MAX_ROWS];
    if (!need_doubles(self, self->input, "position_m", values.position_ecef_m, 3) ||
        !need_series(self, "residuals_m", residuals, &values.residual_count)) {
        return;
    }
    values.residuals_m = residuals;
    values.has_pdop = take_double(self, self->input, "pdop", &values.pdop);
    values.has_single_clock_gdop =
        take_double(self, self->input, "gdop", &values.single_clock_gdop);
    must(self, sidereon_solution_validation_options_init(&options));
    if (take_double(self, self->options, "max_pdop", &options.max_pdop)) {
        options.has_max_pdop = true;
    }
    if (take_double(self, self->options, "max_gdop", &options.max_gdop)) {
        options.has_max_gdop = true;
    }
    enum SidereonStatus status = sidereon_validate_solution_values(&values, &options);
    if (status != SIDEREON_STATUS_OK) {
        refuse_recorded(self, status, "no_solution");
        return;
    }
    case_value(self, "accepted", json_of_bool(true));
}

static void almanac_seasons(Case *self) {
    static const char *const names[] = {
        [SIDEREON_SEASON_KIND_MARCH_EQUINOX] = "march_equinox",
        [SIDEREON_SEASON_KIND_JUNE_SOLSTICE] = "june_solstice",
        [SIDEREON_SEASON_KIND_SEPTEMBER_EQUINOX] = "september_equinox",
        [SIDEREON_SEASON_KIND_DECEMBER_SOLSTICE] = "december_solstice",
    };
    struct SidereonAlmanacSearchDefaults search = sidereon_almanac_search_defaults();
    struct SidereonSeasonEvent rows[MAX_ROWS];
    int64_t start = 0;
    int64_t end = 0;
    size_t count = 0;
    size_t required = 0;
    if (!need_unix_us(self, "start", &start) || !need_unix_us(self, "end", &end)) {
        return;
    }
    take_double(self, self->options, "step_s", &search.step_seconds);
    take_double(self, self->options, "time_tolerance_s", &search.time_tolerance_seconds);
    enum SidereonStatus status =
        sidereon_almanac_seasons(NULL, start, end, search.step_seconds,
                                 search.time_tolerance_seconds, rows, MAX_ROWS, &count, &required);
    if (status != SIDEREON_STATUS_OK) {
        refuse_recorded(self, status, "no_solution");
        return;
    }
    Json *kinds = json_new(J_ARRAY);
    Json *times = json_new(J_ARRAY);
    for (size_t i = 0; i < count; i++) {
        json_append(kinds, NULL, json_of_text(names[rows[i].kind]));
        json_append(times, NULL, json_of_integer(rows[i].time_unix_us));
    }
    case_value(self, "kinds", kinds);
    case_value(self, "times_unix_us", times);
}

static void raim_chi2_inv(Case *self) {
    double probability = 0.0;
    int64_t degrees = 0;
    double quantile = 0.0;
    if (!need_double(self, self->input, "probability", &probability) ||
        !need_integer(self, self->input, "degrees_of_freedom", &degrees)) {
        return;
    }
    enum SidereonStatus status = sidereon_chi2_inv(probability, (size_t)degrees, &quantile);
    if (status != SIDEREON_STATUS_OK) {
        const char *field = quality_field();
        case_error(self, kind_of_status(status, "no_solution"),
                   field != NULL && strcmp(field, "p_fa") == 0 ? "probability" : field);
        return;
    }
    case_value(self, "quantile", json_of_f64(quantile));
}

/* ---- precise orbits ---- */

static struct SidereonSp3 *sp3_file(Case *self, const Json *file) {
    size_t length = 0;
    char *bytes = case_file(self, file, &length);
    struct SidereonSp3 *product = NULL;
    enum SidereonStatus status = sidereon_sp3_load((const uint8_t *)bytes, length, &product);
    if (status != SIDEREON_STATUS_OK) {
        refuse(self, status, "parse");
    }
    free(bytes);
    return product;
}

static int by_system(const void *a, const void *b) {
    static const char order[] = "GRECJIS";
    const char *left = ((const struct SidereonSatelliteToken *)a)->bytes;
    const char *right = ((const struct SidereonSatelliteToken *)b)->bytes;
    const char *first = strchr(order, left[0]);
    const char *second = strchr(order, right[0]);
    return first != second ? (first < second ? -1 : 1) : strcmp(left + 1, right + 1);
}

/* The epochs, and the satellites that have a position at any epoch, sorted. */
static void sp3_contents(Case *self, const struct SidereonSp3 *product) {
    struct SidereonSatelliteToken tokens[MAX_ROWS];
    size_t epochs = 0;
    size_t count = 0;
    size_t required = 0;
    size_t kept = 0;
    must(self, sidereon_sp3_epoch_count(product, &epochs));
    case_value(self, "epoch_count", of_count(epochs));
    must(self, sidereon_sp3_satellites(product, tokens, MAX_ROWS, &count, &required));
    for (size_t i = 0; i < count; i++) {
        for (size_t epoch = 0; epoch < epochs; epoch++) {
            struct SidereonSp3State state;
            if (sidereon_sp3_state(product, tokens[i].bytes, epoch, &state) ==
                SIDEREON_STATUS_OK) {
                tokens[kept++] = tokens[i];
                break;
            }
        }
    }
    qsort(tokens, kept, sizeof tokens[0], by_system);
    case_value(self, "satellites", of_tokens(tokens, kept));
}

static void sp3_header_text(Case *self, const struct SidereonSp3 *product, const char *name,
                            uint32_t field) {
    char text[64] = {0};
    bool present = false;
    size_t written = 0;
    size_t required = 0;
    must(self, sidereon_sp3_header_text(product, field, &present, (uint8_t *)text,
                                        sizeof text - 1, &written, &required));
    case_value(self, name, json_of_text(text));
}

static void sp3_read(Case *self) {
    const Json *file = need_kind(self, self->input, "product", J_OBJECT);
    struct SidereonSp3 *product = file != NULL ? sp3_file(self, file) : NULL;
    if (product != NULL) {
        bool present = false;
        uint32_t scale = 0;
        sp3_contents(self, product);
        must(self, sidereon_sp3_source_query_time_scale(product, &present, &scale));
        if (present) {
            case_value(self, "time_scale", json_of_text(time_scale_label(scale)));
        }
        struct SidereonSp3Header header;
        must(self, sidereon_sp3_header(product, &header));
        case_value(self, "epoch_interval_s", json_of_f64(header.epoch_interval_s));
        sp3_header_text(self, product, "coordinate_system",
                        SIDEREON_SP3_HEADER_TEXT_COORDINATE_SYSTEM);
        sp3_header_text(self, product, "agency", SIDEREON_SP3_HEADER_TEXT_AGENCY);
        size_t skipped = 0;
        must(self, sidereon_sp3_skipped_records(product, &skipped));
        case_value(self, "skipped_records", of_count(skipped));
    }
    sidereon_sp3_free(product);
}

static void sp3_position(Case *self) {
    const Json *file = need_kind(self, self->input, "product", J_OBJECT);
    const char *satellite = need_text(self, self->input, "satellite");
    struct SidereonClockEpoch time;
    if (file == NULL || satellite == NULL || !need_time(self, "time", &time)) {
        return;
    }
    struct SidereonSp3 *product = sp3_file(self, file);
    if (product != NULL) {
        bool present = false;
        uint32_t scale = 0;
        double seconds = 0.0;
        double position[3];
        double clock = 0.0;
        size_t written = 0;
        must(self, sidereon_sp3_source_query_time_scale(product, &present, &scale));
        if (!present || scale != time.scale) {
            case_unsupported(self, "query of a product on another time scale than its own");
        } else {
            must(self, sidereon_instant_to_j2000_seconds(&time, &seconds));
            enum SidereonStatus status = sidereon_sp3_interpolate(
                product, satellite, &seconds, 1, position, 3, &clock, 1, &written);
            if (status == SIDEREON_STATUS_OK) {
                case_value(self, "position_m", json_of_f64s(position, 3));
                case_value(self, "clock_s", isnan(clock) ? json_new(J_NULL) : json_of_f64(clock));
            } else {
                char message[2048];
                sidereon_last_error_message(message, sizeof message);
                case_error(self,
                           strstr(message, "unknown satellite") != NULL
                               ? "not_found"
                               : kind_of_status(status, "not_found"),
                           NULL);
            }
        }
    }
    sidereon_sp3_free(product);
}

static bool merge_options(Case *self, struct SidereonSp3MergeOptions *out, uint32_t *systems) {
    static const Choice combines[] = {
        {"mean", SIDEREON_SP3_MERGE_COMBINE_MEAN},
        {"median", SIDEREON_SP3_MERGE_COMBINE_MEDIAN},
        {"precedence", SIDEREON_SP3_MERGE_COMBINE_PRECEDENCE},
    };
    static const Choice scopes[] = {
        {"cell", SIDEREON_SP3_MERGE_PRECEDENCE_SCOPE_CELL},
        {"satellite_arc", SIDEREON_SP3_MERGE_PRECEDENCE_SCOPE_SATELLITE_ARC},
    };
    const Json *stated = self->options;
    must(self, sidereon_sp3_merge_options_init(out));
    take_double(self, stated, "position_tolerance_m", &out->position_tolerance_m);
    take_double(self, stated, "clock_tolerance_s", &out->clock_tolerance_s);
    take_size(self, stated, "min_agree", &out->min_agree);
    take_size(self, stated, "clock_min_common", &out->clock_min_common);
    TAKE_CHOICE(self, stated, "combine", combines, &out->combine);
    TAKE_CHOICE(self, stated, "precedence_scope", scopes, &out->precedence_scope);
    if (take_double(self, stated, "target_epoch_interval_s", &out->target_epoch_interval_s)) {
        out->target_epoch_interval_s_enabled = 1;
    }
    const Json *list = take_kind(self, stated, "systems", J_ARRAY);
    if (list != NULL) {
        const char *letters[MAX_ROWS];
        out->system_count = texts(self, list, letters);
        for (size_t i = 0; i < out->system_count; i++) {
            systems[i] = system_code(self, letters[i]);
        }
        out->systems = systems;
    }
    const Json *outliers = take_kind(self, stated, "outlier_reject", J_OBJECT);
    if (outliers == NULL) {
        return true;
    }
    out->outlier_reject_enabled = 1;
    return need_double(self, outliers, "position_tolerance_m",
                       &out->outlier_reject_position_tolerance_m) &&
           need_double(self, outliers, "clock_tolerance_s",
                       &out->outlier_reject_clock_tolerance_s);
}

/* The option that the message of a refused merge names. */
static const char *merge_field(void) {
    static const char *const options[] = {
        "systems",          "precedence_scope",  "outlier_reject",          "min_agree",
        "clock_min_common", "target_epoch_interval_s", "position_tolerance_m", "clock_tolerance_s",
    };
    char message[2048];
    sidereon_last_error_message(message, sizeof message);
    for (size_t i = 0; i < sizeof options / sizeof options[0]; i++) {
        if (strstr(message, options[i]) != NULL) {
            return options[i];
        }
    }
    return NULL;
}

static void merge_values(Case *self, const struct SidereonSp3 *product,
                         const struct SidereonSp3MergeReport *report, const char *satellite,
                         size_t epoch_index) {
    static const Choice counts[] = {
        {"single_source_count", SIDEREON_SP3_MERGE_FLAG_KIND_SINGLE_SOURCE},
        {"quarantined_count", SIDEREON_SP3_MERGE_FLAG_KIND_QUARANTINED},
        {"position_outlier_count", SIDEREON_SP3_MERGE_FLAG_KIND_POSITION_OUTLIER},
        {"clock_outlier_count", SIDEREON_SP3_MERGE_FLAG_KIND_CLOCK_OUTLIER},
    };
    sp3_contents(self, product);
    for (size_t i = 0; i < sizeof counts / sizeof counts[0]; i++) {
        size_t count = 0;
        must(self, sidereon_sp3_merge_report_flag_count(report, counts[i].code, &count));
        case_value(self, counts[i].label, of_count(count));
    }
    if (satellite == NULL) {
        return;
    }
    struct SidereonSp3State state;
    if (sidereon_sp3_state(product, satellite, epoch_index, &state) != SIDEREON_STATUS_OK) {
        case_error(self, "not_found", NULL);
        return;
    }
    case_value(self, "position_m", json_of_f64s(state.position_m, 3));
    case_value(self, "clock_s", state.has_clock_s ? json_of_f64(state.clock_s) : json_new(J_NULL));
}

static void sp3_merge(Case *self) {
    struct SidereonSp3 *products[MAX_ROWS];
    size_t count = 0;
    bool loaded = true;
    struct SidereonSp3MergeOptions options;
    uint32_t systems[MAX_ROWS];
    const char *satellite = NULL;
    size_t epoch_index = 0;
    const Json *sample = take_kind(self, self->input, "sample", J_OBJECT);
    if (sample != NULL) {
        satellite = need_text(self, sample, "satellite");
        if (!take_size(self, sample, "epoch_index", &epoch_index)) {
            case_missing(self, "epoch_index");
        }
        if (self->refused_before) {
            return;
        }
    }
    const Json *files = need_kind(self, self->input, "products", J_ARRAY);
    for (const Json *file = files != NULL ? files->first : NULL; file != NULL && loaded;
         file = file->next) {
        if (count == MAX_ROWS) {
            json_die("%s: too many products", self->id);
        }
        products[count] = sp3_file(self, file);
        loaded = products[count] != NULL;
        count += loaded;
    }
    if (files != NULL && loaded && merge_options(self, &options, systems)) {
        struct SidereonSp3 *product = NULL;
        struct SidereonSp3MergeReport *report = NULL;
        enum SidereonStatus status = sidereon_sp3_merge(
            (const struct SidereonSp3 *const *)products, count, &options, &product, &report);
        if (status == SIDEREON_STATUS_OK) {
            merge_values(self, product, report, satellite, epoch_index);
        } else {
            case_error(self, kind_of_status(status, "invalid_input"), merge_field());
        }
        sidereon_sp3_merge_report_free(report);
        sidereon_sp3_free(product);
    }
    for (size_t i = 0; i < count; i++) {
        sidereon_sp3_free(products[i]);
    }
}

/* ---- broadcast ephemerides ---- */

static Json *of_klobuchar(const struct SidereonKlobucharAlphaBeta *set) {
    if (!set->present) {
        return json_new(J_NULL);
    }
    Json *value = json_new(J_OBJECT);
    json_append(value, "alpha", json_of_f64s(set->alpha, 4));
    json_append(value, "beta", json_of_f64s(set->beta, 4));
    return value;
}

static void broadcast_read(Case *self) {
    struct SidereonBroadcastEphemeris *broadcast = navigation(self);
    if (broadcast == NULL) {
        return;
    }
    size_t count = 0;
    size_t required = 0;
    double leap = 0.0;
    bool present = false;
    struct SidereonIonoCorrections iono;
    struct SidereonFrequencyChannel channels[MAX_ROWS];
    must(self, sidereon_broadcast_ephemeris_record_count(broadcast, &count));
    case_value(self, "record_count", of_count(count));
    must(self, sidereon_broadcast_ephemeris_glonass_record_count(broadcast, &count));
    case_value(self, "glonass_record_count", of_count(count));
    must(self, sidereon_broadcast_ephemeris_leap_seconds(broadcast, &leap, &present));
    if (!present) {
        case_value(self, "leap_seconds", json_new(J_NULL));
    } else if (leap == floor(leap)) {
        case_value(self, "leap_seconds", json_of_integer((int64_t)leap));
    } else {
        case_value(self, "leap_seconds", json_of_f64(leap));
    }
    must(self, sidereon_broadcast_ephemeris_iono_corrections(broadcast, &iono));
    case_value(self, "gps_klobuchar", of_klobuchar(&iono.gps));
    case_value(self, "beidou_klobuchar", of_klobuchar(&iono.beidou));
    const double nequick[] = {iono.galileo.ai0, iono.galileo.ai1, iono.galileo.ai2};
    case_value(self, "galileo_nequick",
               iono.galileo.present ? json_of_f64s(nequick, 3) : json_new(J_NULL));
    must(self, sidereon_broadcast_ephemeris_glonass_frequency_channels(
                   broadcast, channels, MAX_ROWS, &count, &required));
    Json *list = json_new(J_ARRAY);
    for (size_t i = 0; i < count; i++) {
        Json *item = json_new(J_OBJECT);
        json_append(item, "slot", json_of_integer(channels[i].slot));
        json_append(item, "channel", json_of_integer(channels[i].channel));
        json_append(list, NULL, item);
    }
    case_value(self, "glonass_channels", list);
    sidereon_broadcast_ephemeris_free(broadcast);
}

static void broadcast_position(Case *self) {
    struct SidereonBroadcastEphemeris *broadcast = navigation(self);
    const char *satellite = need_text(self, self->input, "satellite");
    double seconds = 0.0;
    if (broadcast != NULL && satellite != NULL && need_seconds(self, "time", &seconds)) {
        struct SidereonEphemerisPositionOptionalClock state;
        enum SidereonStatus status = sidereon_broadcast_position_optional_clock_selected_at_j2000_s(
            broadcast, satellite, seconds, seconds, &state);
        if (status != SIDEREON_STATUS_OK) {
            refuse(self, status, "not_found");
        } else if (!state.has_state) {
            case_error(self, "not_found", NULL);
        } else {
            case_value(self, "position_m", json_of_f64s(state.position_ecef_m, 3));
            case_value(self, "clock_s",
                       state.has_clock ? json_of_f64(state.clock_s) : json_new(J_NULL));
        }
    }
    sidereon_broadcast_ephemeris_free(broadcast);
}

/* ---- biases ---- */

/* A bias time has no scale of its own: the option states it, else it is the product's. */
static bool bias_time(Case *self, struct SidereonBiasEpoch *out, uint32_t *scale, bool *stated) {
    const Json *time = need_kind(self, self->input, "time", J_OBJECT);
    struct SidereonClockEpoch epoch;
    struct SidereonCalendarDateTime calendar;
    double day = 0.0;
    *stated = TAKE_CHOICE(self, self->options, "time_scale", time_scales, scale);
    /* The calendar fields alone are converted, which any scale without leap seconds does. */
    if (time == NULL || !civil(self, time, SIDEREON_TIME_SCALE_GPST, &epoch)) {
        return false;
    }
    must(self, sidereon_instant_to_calendar(&epoch, &calendar));
    must(self, sidereon_instant_to_day_of_year(&epoch, &out->year, &day));
    if (calendar.second != floor(calendar.second)) {
        case_unsupported(self, "bias lookup at a fraction of a second");
        return false;
    }
    out->day_of_year = (uint16_t)day;
    out->second_of_day =
        calendar.hour * 3600u + calendar.minute * 60u + (uint32_t)calendar.second;
    return true;
}

static void bias_value(Case *self, const char *name, enum SidereonStatus status,
                       const struct SidereonBiasLookup *found) {
    if (status != SIDEREON_STATUS_OK) {
        refuse(self, status, "no_solution");
        return;
    }
    switch (found->status) {
    case SIDEREON_BIAS_LOOKUP_STATUS_AVAILABLE:
        case_value(self, name, json_of_f64(found->value));
        break;
    case SIDEREON_BIAS_LOOKUP_STATUS_ABSENT:
        case_error(self, "not_found", NULL);
        break;
    case SIDEREON_BIAS_LOOKUP_STATUS_UNSUPPORTED_SCALE:
        case_error(self, "invalid_input", "time_scale");
        break;
    default:
        case_error(self, "no_solution", NULL);
    }
}

/* Code and phase biases of a Bias-SINEX file differ in the function alone. */
static void bias_osb(Case *self, bool phase) {
    const Json *file = need_kind(self, self->input, "product", J_OBJECT);
    const char *satellite = need_text(self, self->input, "satellite");
    const char *observable = need_text(self, self->input, "observable");
    struct SidereonBiasEpoch epoch;
    uint32_t scale = 0;
    bool stated = false;
    double carrier = 0.0;
    bool has_carrier = phase && take_double(self, self->input, "carrier_hz", &carrier);
    if (file == NULL || satellite == NULL || observable == NULL ||
        !bias_time(self, &epoch, &scale, &stated)) {
        return;
    }
    size_t length = 0;
    char *bytes = case_file(self, file, &length);
    struct SidereonBiasSet *set = NULL;
    if (sidereon_bias_sinex_parse((const uint8_t *)bytes, length, &set) != SIDEREON_STATUS_OK) {
        case_unreadable(self);
    } else {
        struct SidereonBiasLookup found;
        enum SidereonStatus status;
        if (phase && stated) {
            status = sidereon_bias_set_phase_osb_cycles_in_time_scale(
                set, satellite, observable, epoch, scale, has_carrier, carrier, &found, NULL, 0,
                NULL, 0);
        } else if (phase) {
            status = sidereon_bias_set_phase_osb_cycles(set, satellite, observable, epoch,
                                                        has_carrier, carrier, &found, NULL, 0,
                                                        NULL, 0);
        } else if (stated) {
            status = sidereon_bias_set_code_osb_seconds_in_time_scale(
                set, satellite, observable, epoch, scale, &found, NULL, 0, NULL, 0);
        } else {
            status = sidereon_bias_set_code_osb_seconds(set, satellite, observable, epoch, &found,
                                                        NULL, 0, NULL, 0);
        }
        bias_value(self, phase ? "bias_cycles" : "bias_s", status, &found);
    }
    sidereon_bias_set_free(set);
    free(bytes);
}

static void bias_code_osb(Case *self) {
    bias_osb(self, false);
}

static void bias_phase_osb(Case *self) {
    bias_osb(self, true);
}

static void bias_code_dcb(Case *self) {
    const Json *file = need_kind(self, self->input, "product", J_OBJECT);
    const char *satellite = need_text(self, self->input, "satellite");
    const Json *pair = need_kind(self, self->input, "pair", J_ARRAY);
    const Json *asked = need_kind(self, self->input, "observables", J_ARRAY);
    int64_t year = 0;
    int64_t month = 0;
    struct SidereonBiasEpoch epoch;
    uint32_t scale = 0;
    bool stated = false;
    const char *names[MAX_ROWS];
    const char *observables[MAX_ROWS];
    if (file == NULL || satellite == NULL || pair == NULL || asked == NULL ||
        !need_integer(self, self->input, "year", &year) ||
        !need_integer(self, self->input, "month", &month) ||
        !bias_time(self, &epoch, &scale, &stated)) {
        return;
    }
    if (texts(self, pair, names) != 2 || texts(self, asked, observables) != 2) {
        json_die("%s: a pair has two names", self->id);
    }
    if (month < 0 || month > UINT8_MAX) {
        case_error(self, "invalid_input", "month");
        return;
    }
    struct SidereonCodeDcbOptions options;
    must(self, sidereon_code_dcb_options_init(&options));
    options.obs1 = names[0];
    options.obs2 = names[1];
    options.year = (int32_t)year;
    options.month = (uint8_t)month;
    size_t length = 0;
    char *bytes = case_file(self, file, &length);
    struct SidereonBiasSet *set = NULL;
    enum SidereonStatus status =
        sidereon_code_dcb_parse((const uint8_t *)bytes, length, &options, &set);
    if (status != SIDEREON_STATUS_OK) {
        refuse_recorded(self, status, "parse");
    } else {
        struct SidereonBiasLookup found;
        size_t count = 0;
        status = stated ? sidereon_bias_set_code_dsb_seconds_in_time_scale(
                              set, satellite, observables[0], observables[1], epoch, scale, &found,
                              NULL, 0, NULL, 0)
                        : sidereon_bias_set_code_dsb_seconds(set, satellite, observables[0],
                                                             observables[1], epoch, &found, NULL,
                                                             0, NULL, 0);
        bias_value(self, "bias_s", status, &found);
        must(self, sidereon_bias_set_record_count(set, &count));
        case_value(self, "record_count", of_count(count));
    }
    sidereon_bias_set_free(set);
    free(bytes);
}

/* ---- ionosphere ---- */

typedef struct {
    double latitude_deg;
    double longitude_deg;
    double azimuth_deg;
    double elevation_deg;
    double frequency_hz;
} Ray;

static bool need_ray(Case *self, Ray *out) {
    return need_double(self, self->input, "latitude_deg", &out->latitude_deg) &&
           need_double(self, self->input, "longitude_deg", &out->longitude_deg) &&
           need_double(self, self->input, "azimuth_deg", &out->azimuth_deg) &&
           need_double(self, self->input, "elevation_deg", &out->elevation_deg) &&
           need_double(self, self->input, "frequency_hz", &out->frequency_hz);
}

static void delay_value(Case *self, enum SidereonStatus status, double delay) {
    if (status == SIDEREON_STATUS_OK) {
        case_value(self, "delay_m", json_of_f64(delay));
    } else {
        refuse(self, status, "no_solution");
    }
}

static void ionosphere_klobuchar_delay(Case *self) {
    Ray ray;
    double alpha[4];
    double beta[4];
    double seconds = 0.0;
    double delay = 0.0;
    if (!need_ray(self, &ray) || !need_doubles(self, self->input, "alpha", alpha, 4) ||
        !need_doubles(self, self->input, "beta", beta, 4) ||
        !need_double(self, self->input, "gps_seconds", &seconds)) {
        return;
    }
    enum SidereonStatus status = sidereon_klobuchar_native(
        alpha, beta, ray.latitude_deg, ray.longitude_deg, ray.azimuth_deg, ray.elevation_deg,
        seconds, ray.frequency_hz, &delay);
    delay_value(self, status, delay);
}

static void ionosphere_galileo_nequick_delay(Case *self) {
    Ray ray;
    double coefficients[3];
    struct SidereonClockEpoch time;
    struct SidereonBroadcastIonosphereModel model = {0};
    double delay = 0.0;
    if (!need_ray(self, &ray) ||
        !need_doubles(self, self->input, "coefficients", coefficients, 3) ||
        !need_time(self, "time", &time)) {
        return;
    }
    const struct SidereonGeodetic receiver = {ray.latitude_deg * DEGREE,
                                              ray.longitude_deg * DEGREE, 0.0};
    model.galileo_nequick = (struct SidereonGalileoNequickCoeffs){
        true, coefficients[0], coefficients[1], coefficients[2]};
    enum SidereonStatus status = sidereon_broadcast_ionosphere_delay_m(
        &receiver, ray.elevation_deg * DEGREE, ray.azimuth_deg * DEGREE, &time, ray.frequency_hz,
        &model, &delay);
    delay_value(self, status, delay);
}

/* ---- SGP4 and passes ---- */

static struct SidereonTle *tle_handle(Case *self) {
    static const Choice modes[] = {
        {"improved", SIDEREON_TLE_OPS_MODE_IMPROVED},
        {"afspc", SIDEREON_TLE_OPS_MODE_AFSPC},
    };
    const char *lines[MAX_ROWS];
    const Json *list = need_kind(self, self->input, "tle", J_ARRAY);
    uint32_t mode = sidereon_tle_ops_mode_default();
    TAKE_CHOICE(self, self->options, "mode", modes, &mode);
    if (list == NULL) {
        return NULL;
    }
    if (texts(self, list, lines) != 2) {
        json_die("%s: a TLE has two lines", self->id);
    }
    struct SidereonTle *tle = NULL;
    if (sidereon_tle_load(lines[0], lines[1], mode, &tle) != SIDEREON_STATUS_OK) {
        case_unreadable(self);
    }
    return tle;
}

static void teme_values(Case *self, const struct SidereonTemeState *state) {
    case_value(self, "position_km", json_of_f64s(state->position_km, 3));
    case_value(self, "velocity_km_s", json_of_f64s(state->velocity_km_s, 3));
}

static void sgp4_propagate(Case *self) {
    struct SidereonTle *tle = tle_handle(self);
    int64_t time = 0;
    if (tle != NULL && need_unix_us(self, "time", &time)) {
        struct SidereonTlePropagation *arc = NULL;
        enum SidereonStatus status = sidereon_tle_propagate(tle, &time, 1, &arc);
        if (status == SIDEREON_STATUS_OK) {
            struct SidereonTemeState state;
            size_t written = 0;
            size_t required = 0;
            must(self, sidereon_tle_propagation_states(arc, &state, 1, &written, &required));
            teme_values(self, &state);
        } else {
            refuse(self, status, "propagation");
        }
        sidereon_tle_propagation_free(arc);
    }
    sidereon_tle_free(tle);
}

static void sgp4_propagate_minutes(Case *self) {
    struct SidereonTle *tle = tle_handle(self);
    double minutes = 0.0;
    if (tle != NULL && need_double(self, self->input, "minutes_since_epoch", &minutes)) {
        struct SidereonSgp4DecayLatch *latch = NULL;
        struct SidereonTemeState state;
        must(self, sidereon_sgp4_decay_latch_new(&latch));
        enum SidereonStatus status =
            sidereon_tle_propagate_with_decay_latch(tle, minutes, latch, &state);
        if (status == SIDEREON_STATUS_OK) {
            teme_values(self, &state);
        } else {
            refuse(self, status, "propagation");
        }
        sidereon_sgp4_decay_latch_free(latch);
    }
    sidereon_tle_free(tle);
}

static bool need_station(Case *self, struct SidereonGroundStation *out) {
    const Json *station = need_kind(self, self->input, "station", J_OBJECT);
    return station != NULL && need_double(self, station, "latitude_deg", &out->latitude_deg) &&
           need_double(self, station, "longitude_deg", &out->longitude_deg) &&
           need_double(self, station, "altitude_m", &out->altitude_m);
}

static void passes_look_angle(Case *self) {
    struct SidereonTle *tle = tle_handle(self);
    struct SidereonGroundStation station;
    int64_t time = 0;
    if (tle != NULL && need_station(self, &station) && need_unix_us(self, "time", &time)) {
        struct SidereonLookAngles *angles = NULL;
        enum SidereonStatus status = sidereon_tle_look_angles(tle, &station, &time, 1, &angles);
        if (status == SIDEREON_STATUS_OK) {
            struct SidereonLookAngle angle;
            size_t written = 0;
            size_t required = 0;
            must(self, sidereon_look_angles_values(angles, &angle, 1, &written, &required));
            case_value(self, "azimuth_deg", json_of_f64(angle.azimuth_deg));
            case_value(self, "elevation_deg", json_of_f64(angle.elevation_deg));
            case_value(self, "range_km", json_of_f64(angle.range_km));
        } else {
            refuse_recorded(self, status, "propagation");
        }
        sidereon_look_angles_free(angles);
    }
    sidereon_tle_free(tle);
}

static void pass_values(Case *self, const struct SidereonExactPassList *passes) {
    struct SidereonSatellitePass rows[MAX_ROWS];
    size_t count = 0;
    size_t required = 0;
    must(self,
         sidereon_exact_pass_list_to_utc_passes(passes, rows, MAX_ROWS, &count, &required));
    if (count != required) {
        json_die("%s: too many passes", self->id);
    }
    Json *rise = json_new(J_ARRAY);
    Json *culmination = json_new(J_ARRAY);
    Json *set = json_new(J_ARRAY);
    Json *elevation = json_new(J_ARRAY);
    for (size_t i = 0; i < count; i++) {
        json_append(rise, NULL, json_of_integer(rows[i].aos_unix_us));
        json_append(culmination, NULL, json_of_integer(rows[i].culmination_unix_us));
        json_append(set, NULL, json_of_integer(rows[i].los_unix_us));
        json_append(elevation, NULL, json_of_f64(rows[i].max_elevation_deg));
    }
    case_value(self, "count", of_count(count));
    case_value(self, "rise_unix_us", rise);
    case_value(self, "culmination_unix_us", culmination);
    case_value(self, "set_unix_us", set);
    case_value(self, "max_elevation_deg", elevation);
}

/* The passes of a satellite in the window of the case; consumes the handle. */
static void satellite_passes(Case *self, struct SidereonTle *tle) {
    struct SidereonGroundStation station;
    int64_t start = 0;
    int64_t end = 0;
    if (tle != NULL && need_station(self, &station) && need_unix_us(self, "start", &start) &&
        need_unix_us(self, "end", &end)) {
        struct SidereonPassFinderOptions options;
        struct SidereonExactPassList *passes = NULL;
        must(self, sidereon_pass_finder_options_init(&options));
        take_double(self, self->options, "elevation_mask_deg", &options.elevation_mask_deg);
        take_double(self, self->options, "step_s", &options.step_seconds);
        take_double(self, self->options, "time_tolerance_s", &options.time_tolerance_s);
        enum SidereonStatus status =
            sidereon_tle_find_exact_passes(tle, &station, start, end, &options, &passes);
        if (status == SIDEREON_STATUS_OK) {
            pass_values(self, passes);
        } else {
            refuse_recorded(self, status, "propagation");
        }
        sidereon_exact_pass_list_free(passes);
    }
    sidereon_tle_free(tle);
}

static void passes_find(Case *self) {
    satellite_passes(self, tle_handle(self));
}

static void passes_find_elements(Case *self) {
    static const Choice modes[] = {
        {"improved", SIDEREON_TLE_OPS_MODE_IMPROVED},
        {"afspc", SIDEREON_TLE_OPS_MODE_AFSPC},
    };
    const Json *given = need_kind(self, self->input, "elements", J_OBJECT);
    const Json *epoch = given != NULL ? need_kind(self, given, "epoch", J_OBJECT) : NULL;
    const char *scale = epoch != NULL ? need_text(self, epoch, "scale") : NULL;
    int64_t unix_us = 0;
    struct SidereonOmmElementSet elements = {0};
    struct SidereonGroundStation station;
    int64_t start = 0;
    int64_t end = 0;
    if (!need_station(self, &station) || !need_unix_us(self, "start", &start) ||
        !need_unix_us(self, "end", &end) || scale == NULL || !need_integer(self, epoch, "unix_us", &unix_us) ||
        !need_double(self, given, "bstar", &elements.bstar) ||
        !need_double(self, given, "eccentricity", &elements.eccentricity) ||
        !need_double(self, given, "inclination_deg", &elements.inclination_deg) ||
        !need_double(self, given, "right_ascension_deg", &elements.right_ascension_deg) ||
        !need_double(self, given, "argument_of_perigee_deg", &elements.argument_of_perigee_deg) ||
        !need_double(self, given, "mean_anomaly_deg", &elements.mean_anomaly_deg) ||
        !need_double(self, given, "mean_motion_rev_per_day", &elements.mean_motion_rev_per_day)) {
        return;
    }
    if (strcmp(scale, "UTC") != 0) {
        json_die("%s: the epoch is not in UTC", self->id);
    }
    struct SidereonClockEpoch instant;
    must(self,
         sidereon_instant_from_unix_microseconds(SIDEREON_TIME_SCALE_UTC, unix_us, &instant));
    must(self, sidereon_instant_to_julian_date_split(&instant, &elements.epoch_whole,
                                                     &elements.epoch_fraction));
    uint32_t mode = sidereon_tle_ops_mode_default();
    TAKE_CHOICE(self, self->options, "mode", modes, &mode);
    struct SidereonSgp4Satellite *satellite = NULL;
    struct SidereonTle *tle = NULL;
    enum SidereonStatus status = sidereon_sgp4_satellite_from_elements(&elements, mode, &satellite);
    if (status != SIDEREON_STATUS_OK) {
        refuse_recorded(self, status, "invalid_input");
        return;
    }
    must(self, sidereon_tle_from_sgp4_satellite(satellite, "elements", &tle));
    sidereon_sgp4_satellite_free(satellite);
    satellite_passes(self, tle);
}

/* ---- numerical propagation ---- */

static bool state_config(Case *self, struct SidereonStatePropagationConfig *out) {
    static const Choice models[] = {
        {"two_body", SIDEREON_PROPAGATION_FORCE_MODEL_TWO_BODY},
        {"two_body_j2", SIDEREON_PROPAGATION_FORCE_MODEL_TWO_BODY_J2},
    };
    must(self, sidereon_state_propagation_config_init(out));
    TAKE_CHOICE(self, self->options, "force_model", models, &out->force_model);
    if (take_double(self, self->options, "mu_km3_s2", &out->mu_km3_s2)) {
        out->mu_km3_s2_enabled = true;
    }
    return need_double(self, self->input, "epoch_tdb_j2000_s", &out->epoch_s) &&
           need_doubles(self, self->input, "position_km", out->position_km, 3) &&
           need_doubles(self, self->input, "velocity_km_s", out->velocity_km_s, 3);
}

static void propagation_state(Case *self) {
    struct SidereonStatePropagationConfig config;
    double times[MAX_ROWS];
    size_t count = 0;
    if (!state_config(self, &config) || !need_series(self, "times_tdb_j2000_s", times, &count)) {
        return;
    }
    struct SidereonEphemeris *ephemeris = NULL;
    enum SidereonStatus status = sidereon_propagate_state(&config, times, count, &ephemeris);
    if (status != SIDEREON_STATUS_OK) {
        refuse_recorded(self, status, "propagation");
        return;
    }
    struct SidereonCartesianState states[MAX_ROWS];
    size_t required = 0;
    Json *positions = json_new(J_ARRAY);
    Json *velocities = json_new(J_ARRAY);
    must(self, sidereon_ephemeris_states(ephemeris, states, MAX_ROWS, &count, &required));
    for (size_t i = 0; i < count; i++) {
        json_append(positions, NULL, json_of_f64s(states[i].position_km, 3));
        json_append(velocities, NULL, json_of_f64s(states[i].velocity_km_s, 3));
    }
    case_value(self, "positions_km", positions);
    case_value(self, "velocities_km_s", velocities);
    sidereon_ephemeris_free(ephemeris);
}

static bool covariance_options(Case *self, struct SidereonCovariancePropagationOptions *out) {
    static const Choice frames[] = {
        {"inertial", SIDEREON_COVARIANCE_FRAME_INERTIAL},
        {"rtn", SIDEREON_COVARIANCE_FRAME_RTN},
    };
    must(self, sidereon_covariance_propagation_options_init(out));
    TAKE_CHOICE(self, self->options, "output_frame", frames, &out->output_frame);
    if (!TAKE_CHOICE(self, self->input, "covariance_frame", frames, &out->input_frame)) {
        case_missing(self, "covariance_frame");
        return false;
    }
    const Json *noise = take_kind(self, self->options, "process_noise_km2_s3", J_OBJECT);
    if (noise == NULL) {
        return true;
    }
    out->process_noise.kind = SIDEREON_PROCESS_NOISE_KIND_RTN_ACCELERATION_PSD;
    return need_double(self, noise, "radial", &out->process_noise.q_radial_km2_s3) &&
           need_double(self, noise, "transverse", &out->process_noise.q_transverse_km2_s3) &&
           need_double(self, noise, "normal", &out->process_noise.q_normal_km2_s3);
}

static void propagation_covariance(Case *self) {
    struct SidereonStatePropagationConfig config;
    struct SidereonCovariancePropagationOptions options;
    struct SidereonCovarianceMatrix6 initial;
    double times[MAX_ROWS];
    size_t count = 0;
    if (!state_config(self, &config) || 
        !need_matrix(self, self->input, "covariance", &initial.values[0][0], 6, 6) ||
        !need_series(self, "times_tdb_j2000_s", times, &count) ||
        !covariance_options(self, &options)) {
        return;
    }
    struct SidereonCovarianceEphemeris *ephemeris = NULL;
    enum SidereonStatus status =
        sidereon_propagate_covariance(&config, &initial, times, count, options, &ephemeris);
    if (status != SIDEREON_STATUS_OK) {
        refuse_recorded(self, status, "propagation");
        return;
    }
    struct SidereonCovarianceNode nodes[MAX_ROWS];
    size_t required = 0;
    must(self, sidereon_covariance_ephemeris_nodes(ephemeris, nodes, MAX_ROWS, &count, &required));
    if (count > 0) {
        const struct SidereonCovarianceNode *last = &nodes[count - 1];
        Json *rows = json_new(J_ARRAY);
        for (size_t i = 0; i < 6; i++) {
            json_append(rows, NULL, json_of_f64s(last->covariance.values[i], 6));
        }
        case_value(self, "last_covariance", rows);
        case_value(self, "last_position_km", json_of_f64s(last->state.position_km, 3));
    }
    sidereon_covariance_ephemeris_free(ephemeris);
}

#include "adapters_models.h"
#include "adapters_files.h"

/* The names a case may use with a call, those of the objects within an input or option
 * included. main.c refuses any other name, also in a case that ends before its adapter
 * has read everything. */
#define CONTENT "file text "
#define TIME "civil second scale "
#define UTC_TIME "unix_us scale "
#define SYSTEMS "G R E C J I S"

typedef struct {
    const char *call;
    Adapter run;
    const char *input;
    const char *options;
} AdapterEntry;

static const AdapterEntry adapters[] = {
    {"spp.solve_rinex", spp_solve_rinex,
     CONTENT "observations navigation epoch_index",
     "ionosphere troposphere weather pressure_hpa temperature_k "
     "relative_humidity troposphere_model robust huber_k scale_floor_m "
     "max_outer outer_tol_m initial_position_m max_pdop max_gdop satellites "
     "galileo_ionosphere"},
    {"spp.solve_assembled", spp_solve_assembled,
     CONTENT "observations navigation epoch_index",
     "ionosphere troposphere weather pressure_hpa temperature_k "
     "relative_humidity troposphere_model robust huber_k scale_floor_m "
     "max_outer outer_tol_m initial_position_m max_pdop max_gdop satellites "
     "galileo_ionosphere"},
    {"spp.solve_rows", spp_solve_rows,
     CONTENT TIME "navigation time observations satellite pseudorange_m",
     "ionosphere troposphere weather pressure_hpa temperature_k "
     "relative_humidity troposphere_model robust huber_k scale_floor_m "
     "max_outer outer_tol_m initial_position_m max_pdop max_gdop klobuchar "
     "beidou_klobuchar alpha beta galileo_nequick glonass_channels slot "
     "channel galileo_ionosphere"},
    {"static.solve", static_solve,
     CONTENT TIME "navigation epochs time observations satellite pseudorange_m",
     "ionosphere troposphere weather pressure_hpa temperature_k "
     "relative_humidity troposphere_model robust huber_k scale_floor_m "
     "max_outer outer_tol_m initial_position_m klobuchar beidou_klobuchar "
     "alpha beta galileo_nequick galileo_ionosphere glonass_channels slot channel"},
    {"dop.from_line_of_sight", dop_from_line_of_sight,
     "lines_of_sight weights latitude_deg longitude_deg",
     ""},
    {"rinex_obs.pseudoranges", rinex_obs_pseudoranges,
     CONTENT "observations epoch_index",
     "signals " SYSTEMS},
    {"combinations.ionosphere_free", combinations_ionosphere_free,
     "observation_1_m observation_2_m frequency_1_hz frequency_2_hz",
     ""},
    {"fde.solve_rows", fde_solve_rows,
     CONTENT TIME "navigation time observations satellite pseudorange_m",
     "ionosphere troposphere weather pressure_hpa temperature_k "
     "relative_humidity troposphere_model robust huber_k scale_floor_m "
     "max_outer outer_tol_m initial_position_m max_pdop max_gdop klobuchar "
     "beidou_klobuchar alpha beta galileo_nequick glonass_channels slot "
     "channel galileo_ionosphere p_fa max_exclusions max_exclusion_rms_m"},
    {"velocity.solve_doppler", velocity_solve_doppler,
     CONTENT TIME "navigation time receiver_position_m observations satellite doppler_hz "
     "carrier_hz satellite_clock_drift_s_s",
     "light_time sagnac"},
    {"velocity.doppler_to_range_rate", velocity_doppler_to_range_rate,
     "doppler_hz carrier_hz",
     ""},
    {"raim.check", raim_check,
     "satellites residuals_m variances_m2",
     "p_fa weights satellite_weights system_count G01 G02 G03 G04 G05 G06"},
    {"quality.check_solution", quality_check_solution,
     "position_m residuals_m pdop gdop",
     "max_pdop max_gdop"},
    {"almanac.seasons", almanac_seasons,
     UTC_TIME "start end",
     "step_s time_tolerance_s"},
    {"raim.chi2_inv", raim_chi2_inv,
     "probability degrees_of_freedom",
     ""},
    {"sp3.read", sp3_read,
     CONTENT "product",
     ""},
    {"sp3.position", sp3_position,
     CONTENT TIME "product satellite time",
     ""},
    {"sp3.merge", sp3_merge,
     CONTENT "products sample satellite epoch_index",
     "position_tolerance_m clock_tolerance_s min_agree clock_min_common "
     "combine precedence_scope outlier_reject target_epoch_interval_s systems"},
    {"broadcast.read", broadcast_read,
     CONTENT "navigation",
     ""},
    {"broadcast.position", broadcast_position,
     CONTENT TIME "navigation satellite time",
     ""},
    {"bias.code_osb", bias_code_osb,
     CONTENT "product satellite observable time civil second",
     "time_scale"},
    {"bias.code_dcb", bias_code_dcb,
     CONTENT "product pair year month satellite observables time civil second",
     "time_scale"},
    {"bias.phase_osb", bias_phase_osb,
     CONTENT "product satellite observable time civil second carrier_hz",
     "time_scale"},
    {"ionosphere.klobuchar_delay", ionosphere_klobuchar_delay,
     "latitude_deg longitude_deg azimuth_deg elevation_deg frequency_hz alpha "
     "beta gps_seconds",
     ""},
    {"ionosphere.galileo_nequick_delay", ionosphere_galileo_nequick_delay,
     TIME "latitude_deg longitude_deg azimuth_deg elevation_deg frequency_hz "
     "coefficients time",
     ""},
    {"sgp4.propagate", sgp4_propagate,
     UTC_TIME "tle time",
     "mode"},
    {"sgp4.propagate_minutes", sgp4_propagate_minutes,
     "tle minutes_since_epoch",
     "mode"},
    {"passes.look_angle", passes_look_angle,
     UTC_TIME "station latitude_deg longitude_deg altitude_m tle time",
     "mode"},
    {"passes.find", passes_find,
     UTC_TIME "station latitude_deg longitude_deg altitude_m tle start end",
     "mode elevation_mask_deg step_s time_tolerance_s"},
    {"passes.find_elements", passes_find_elements,
     UTC_TIME "station latitude_deg longitude_deg altitude_m elements epoch bstar "
     "eccentricity inclination_deg right_ascension_deg "
     "argument_of_perigee_deg mean_anomaly_deg mean_motion_rev_per_day start "
     "end",
     "mode elevation_mask_deg step_s time_tolerance_s"},
    {"propagation.state", propagation_state,
     "epoch_tdb_j2000_s position_km velocity_km_s times_tdb_j2000_s",
     "force_model mu_km3_s2"},
    {"propagation.covariance", propagation_covariance,
     "epoch_tdb_j2000_s position_km velocity_km_s times_tdb_j2000_s "
     "covariance covariance_frame",
     "force_model mu_km3_s2 process_noise_km2_s3 radial transverse normal "
     "output_frame"},
    {"rinex_clock.value", rinex_clock_value,
     CONTENT TIME "product satellite time",
     ""},
    {"ionex.slant_delay", ionex_slant_delay,
     CONTENT TIME "latitude_deg longitude_deg azimuth_deg elevation_deg frequency_hz "
     "product time",
     "coverage"},
    {"troposphere.zenith_delay", troposphere_zenith_delay,
     "latitude_deg longitude_deg height_m pressure_hpa temperature_k "
     "relative_humidity",
     ""},
    {"troposphere.slant_delay", troposphere_slant_delay,
     TIME "latitude_deg longitude_deg height_m pressure_hpa temperature_k "
     "relative_humidity elevation_deg time",
     ""},
    {"time.scale_offset", time_scale_offset,
     "from to utc_julian_date",
     ""},
    {"time.scales", time_scales_of_utc,
     TIME "time",
     ""},
    {"time.j2000_seconds", time_j2000_seconds,
     TIME "time",
     ""},
    {"time.to_gnss_week", time_to_gnss_week,
     TIME "time",
     ""},
    {"time.from_gnss_week", time_from_gnss_week,
     "scale week time_of_week_s",
     ""},
    {"time.parse_iso8601", time_parse_iso8601,
     "text scale",
     "require_utc_designator"},
    {"time.format_iso8601", time_format_iso8601,
     TIME "time fractional_digits",
     ""},
    {"frames.teme_to_gcrs", frames_teme_to_gcrs,
     TIME "position_km velocity_km_s time skyfield_arithmetic",
     ""},
    {"frames.gcrs_to_itrs", frames_gcrs_to_itrs,
     TIME "position_km time skyfield_arithmetic",
     ""},
    {"frames.itrs_to_gcrs", frames_itrs_to_gcrs,
     TIME "position_km time",
     ""},
    {"frames.sidereal_time", frames_sidereal_time,
     TIME "time",
     ""},
    {"geodetic.to_itrf", geodetic_to_itrf,
     "latitude_rad longitude_rad height_m",
     ""},
    {"geodetic.from_itrf", geodetic_from_itrf,
     "position_m",
     ""},
    {"geodesic.inverse", geodesic_inverse,
     "latitude_1_deg longitude_1_deg latitude_2_deg longitude_2_deg",
     ""},
    {"geodesic.direct", geodesic_direct,
     "latitude_1_deg longitude_1_deg azimuth_1_deg distance_m",
     ""},
    {"geoid.undulation", geoid_undulation,
     "latitude_rad longitude_rad",
     ""},
    {"elements.from_state", elements_from_state,
     "position_km velocity_km_s",
     "mu_km3_s2"},
    {"elements.to_state", elements_to_state,
     "semi_latus_rectum_km eccentricity inclination_rad right_ascension_rad "
     "argument_of_perigee_rad true_anomaly_rad",
     "mu_km3_s2"},
    {"relative.state", relative_state,
     "chief deputy position_km velocity_km_s",
     ""},
    {"conjunction.collision_probability", conjunction_collision_probability,
     "object_1 object_2 position_km velocity_km_s covariance_km2 "
     "hard_body_radius_km",
     "method"},
    {"events.eclipse_status", events_eclipse_status,
     "satellite_position_km sun_position_km",
     ""},
    {"doppler.range_rate", doppler_range_rate,
     TIME "station latitude_deg longitude_deg altitude_m position_km velocity_km_s "
     "time frequency_hz",
     ""},
    {"nmea.read", nmea_read,
     CONTENT "log",
     ""},
    {"nmea.write_gga", nmea_write_gga,
     "talker second_of_day latitude_deg longitude_deg satellites_used hdop "
     "altitude_m geoid_separation_m",
     ""},
    {"rtcm.decode_station", rtcm_decode_station,
     "frame_hex",
     ""},
    {"oem.read", oem_read,
     CONTENT "message",
     ""},
    {"opm.read", opm_read,
     CONTENT "message",
     ""},
    {"cdm.read", cdm_read,
     CONTENT "message",
     ""},
    {"omm.read", omm_read,
     CONTENT "message",
     ""},
    {"tle.read", tle_read,
     "line_1 line_2",
     ""},
};

#endif
