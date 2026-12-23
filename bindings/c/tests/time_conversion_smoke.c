/* One conversion per time representation, on values that follow from the
 * definitions of the scales: UTC is 18 s behind GPST and 37 s behind TAI from
 * 2017-01-01, J2000 is Unix second 946728000 of its own scale, and a second
 * was inserted at the end of 2016. */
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
            exit(1);                                                             \
        }                                                                        \
    } while (0)

#define OK(expr) CHECK((expr) == SIDEREON_STATUS_OK)

#define UTC SIDEREON_TIME_SCALE_UTC
#define GPST SIDEREON_TIME_SCALE_GPST
#define TAI SIDEREON_TIME_SCALE_TAI
#define TT SIDEREON_TIME_SCALE_TT
#define BDT SIDEREON_TIME_SCALE_BDT
#define NEAREST SIDEREON_TIME_ROUNDING_NEAREST
#define FLOOR SIDEREON_TIME_ROUNDING_FLOOR
#define REFUSE SIDEREON_LEAP_SECOND_HANDLING_REFUSE
#define FOLLOWING SIDEREON_LEAP_SECOND_HANDLING_FOLLOWING_SECOND

/* 2017-01-01T00:00:00 and J2000 in Unix seconds. */
#define NEW_YEAR_2017 INT64_C(1483228800)
#define J2000 INT64_C(946728000)

static void refused(enum SidereonStatus status, enum SidereonEngineErrorFamily family,
                    const char *part) {
    char text[2048];
    SidereonEngineErrorInfo info;
    size_t written = 0, required = 0;
    CHECK(status == SIDEREON_STATUS_INVALID_ARGUMENT);
    OK(sidereon_last_engine_error_info(&info));
    CHECK(info.family == family);
    OK(sidereon_last_engine_error_payload((uint8_t *)text, sizeof(text) - 1, &written, &required));
    CHECK(written == required);
    text[written] = 0;
    if (!strstr(text, part)) {
        fprintf(stderr, "FAIL: no %s in %s\n", part, text);
        exit(1);
    }
}

#define REFUSED(expr, part) refused((expr), SIDEREON_ENGINE_ERROR_FAMILY_TIME_CONVERSION, part)

static bool same_date(const SidereonCalendarDateTime *a, int year, int month, int day, int hour,
                      int minute, double second) {
    return a->year == year && a->month == month && a->day == day && a->hour == hour &&
           a->minute == minute && a->second == second;
}

static void unix_counts(void) {
    SidereonClockEpoch a, b;
    int64_t count = 0, high = 0;
    uint64_t low = 0;

    OK(sidereon_instant_from_unix_seconds(TT, J2000, &a));
    CHECK(a.scale == TT);
    OK(sidereon_instant_to_whole_j2000_seconds(&a, &count));
    CHECK(count == 0);
    OK(sidereon_instant_from_unix_microseconds(UTC, NEW_YEAR_2017 * 1000000 + 1, &a));
    OK(sidereon_instant_to_unix_microseconds(&a, &count));
    CHECK(count == NEW_YEAR_2017 * 1000000 + 1);
    REFUSED(sidereon_instant_to_unix_seconds(&a, &count), "\"kind\":\"not_whole_unit\"");
    CHECK(count == 0);

    /* One nanosecond before 1970, in both forms. */
    OK(sidereon_instant_from_unix_nanoseconds(GPST, -1, UINT64_MAX, &a));
    OK(sidereon_instant_from_unix_time(GPST, -1, 999999999, &b));
    OK(sidereon_instant_to_unix_nanoseconds(&a, &high, &low));
    CHECK(high == -1 && low == UINT64_MAX);
    OK(sidereon_instant_to_unix_nanoseconds(&b, &high, &low));
    CHECK(high == -1 && low == UINT64_MAX);

    /* Leap seconds. */
    const struct {
        uint32_t scale;
        int64_t ahead_of_utc;
    } scales[] = {{UTC, 0}, {GPST, 18}, {TAI, 37}, {BDT, 4}};
    for (size_t i = 0; i < sizeof(scales) / sizeof(scales[0]); i++) {
        OK(sidereon_instant_from_utc_unix_seconds(scales[i].scale, NEW_YEAR_2017, &a));
        OK(sidereon_instant_to_unix_seconds(&a, &count));
        CHECK(count == NEW_YEAR_2017 + scales[i].ahead_of_utc);
        OK(sidereon_instant_to_utc_unix_seconds(&a, &count));
        CHECK(count == NEW_YEAR_2017);
        OK(sidereon_instant_from_utc_unix_microseconds(scales[i].scale,
                                                       NEW_YEAR_2017 * 1000000 - 250000, &a));
        OK(sidereon_instant_to_utc_unix_microseconds(&a, &count));
        CHECK(count == NEW_YEAR_2017 * 1000000 - 250000);
        OK(sidereon_instant_from_utc_unix_time(scales[i].scale, NEW_YEAR_2017, 7, &a));
        OK(sidereon_instant_from_utc_unix_nanoseconds(
            scales[i].scale, 0, (uint64_t)NEW_YEAR_2017 * 1000000000 + 7, &b));
        CHECK(a.jd_whole == b.jd_whole && a.jd_fraction == b.jd_fraction &&
              a.nanos_high == b.nanos_high && a.nanos_low == b.nanos_low);
    }
    REFUSED(sidereon_instant_from_utc_unix_seconds(TAI, INT64_C(-400000000), &a),
            "\"kind\":\"before_leap_second_table\"");
    CHECK(sidereon_instant_from_unix_seconds(99, 0, &a) == SIDEREON_STATUS_INVALID_ARGUMENT);
}

static void leap_second(void) {
    SidereonClockEpoch label, wrong;
    SidereonCalendarDateTime date;
    int64_t count = 0;
    double seconds = 1.0, fraction = 1.0;

    OK(sidereon_instant_from_calendar(UTC, 2016, 12, 31, 23, 59, 60.25, &label));
    OK(sidereon_instant_to_calendar(&label, &date));
    CHECK(date.scale == UTC && same_date(&date, 2016, 12, 31, 23, 59, 60.25));
    REFUSED(sidereon_instant_to_rounded_unix_seconds(&label, FLOOR, REFUSE, &count),
            "\"kind\":\"invalid_leap_second\"");
    OK(sidereon_instant_to_rounded_unix_seconds(&label, FLOOR, FOLLOWING, &count));
    CHECK(count == NEW_YEAR_2017);
    OK(sidereon_instant_to_rounded_unix_microseconds(&label, NEAREST, FOLLOWING, &count));
    CHECK(count == NEW_YEAR_2017 * 1000000 + 250000);
    OK(sidereon_instant_to_rounded_utc_unix_seconds(&label, FLOOR, FOLLOWING, &count));
    CHECK(count == NEW_YEAR_2017);
    OK(sidereon_instant_to_rounded_utc_unix_microseconds(&label, NEAREST, FOLLOWING, &count));
    CHECK(count == NEW_YEAR_2017 * 1000000 + 250000);
    OK(sidereon_instant_to_rounded_whole_j2000_seconds(&label, FLOOR, FOLLOWING, &count));
    CHECK(count == NEW_YEAR_2017 - J2000);
    REFUSED(sidereon_instant_to_j2000_seconds(&label, &seconds), "invalid_leap_second");
    CHECK(seconds == 0.0);
    REFUSED(sidereon_instant_to_julian_date_split(&label, &seconds, &fraction),
            "invalid_leap_second");
    CHECK(fraction == 0.0);

    /* No second was inserted a day earlier, nor ever in GPST. */
    REFUSED(sidereon_instant_from_calendar(UTC, 2016, 12, 30, 23, 59, 60.0, &wrong),
            "\"kind\":\"invalid_leap_second\"");
    REFUSED(sidereon_instant_from_calendar(GPST, 2016, 12, 31, 23, 59, 60.0, &wrong),
            "\"kind\":\"invalid_leap_second\"");
    REFUSED(sidereon_instant_from_calendar(UTC, 2016, 13, 1, 0, 0, 0.0, &wrong),
            "\"field\":\"month\"");
    CHECK(sidereon_instant_to_rounded_unix_seconds(&label, 2, REFUSE, &count) ==
          SIDEREON_STATUS_INVALID_ARGUMENT);
    CHECK(sidereon_instant_to_rounded_unix_seconds(&label, FLOOR, 2, &count) ==
          SIDEREON_STATUS_INVALID_ARGUMENT);
}

static void dates_and_weeks(void) {
    SidereonClockEpoch a, b;
    SidereonCalendarDateTime date;
    SidereonModifiedJulianDateSplit mjd;
    SidereonGnssWeekTow week = {GPST, 0, 0.0}, back;
    int64_t count = 0;
    int32_t year = 0;
    double whole = 0.0, fraction = 0.0, value = 0.0;

    OK(sidereon_instant_from_day_of_year(UTC, 2024, 60.5, &a));
    OK(sidereon_instant_to_calendar(&a, &date));
    CHECK(same_date(&date, 2024, 2, 29, 12, 0, 0.0));
    OK(sidereon_instant_to_day_of_year(&a, &year, &value));
    CHECK(year == 2024 && value == 60.5);

    OK(sidereon_instant_from_julian_date_split(TT, 2451545.0, -0.25, &a));
    OK(sidereon_instant_to_julian_date_split(&a, &whole, &fraction));
    CHECK(whole + fraction == 2451544.75 && fraction >= 0.0 && fraction < 1.0);
    OK(sidereon_normalize_julian_date_split(2451545.0, -0.25, &whole, &fraction));
    CHECK(whole + fraction == 2451544.75 && fraction >= 0.0 && fraction < 1.0);
    REFUSED(sidereon_normalize_julian_date_split(0.0 / 0.0, 0.0, &whole, &fraction),
            "\"kind\":\"not_finite\"");

    OK(sidereon_normalize_mjd_split(TT, 51545.0, -0.5, &mjd));
    CHECK(mjd.scale == TT && mjd.mjd_whole == 51544.0 && mjd.fraction == 0.5);
    OK(sidereon_julian_date_split_from_mjd_split(&mjd, &whole, &fraction));
    CHECK(whole + fraction == 2451545.0);
    OK(sidereon_mjd_split_from_julian_date_split(TT, 2451545.0, 0.0, &mjd));
    CHECK(mjd.mjd_whole == 51544.0 && mjd.fraction == 0.5);
    OK(sidereon_instant_from_normalized_mjd_split(TT, 51545.0, -0.5, &a));
    OK(sidereon_instant_to_whole_j2000_seconds(&a, &count));
    CHECK(count == 0);
    OK(sidereon_instant_to_normalized_mjd_split(&a, &mjd));
    CHECK(mjd.mjd_whole == 51544.0 && mjd.fraction == 0.5);

    OK(sidereon_instant_from_gnss_week_tow(&week, &a));
    OK(sidereon_instant_to_calendar(&a, &date));
    CHECK(date.scale == GPST && same_date(&date, 1980, 1, 6, 0, 0, 0.0));
    week.system = BDT;
    week.tow_s = 43200.5;
    OK(sidereon_instant_from_gnss_week_tow(&week, &a));
    OK(sidereon_instant_to_calendar(&a, &date));
    CHECK(same_date(&date, 2006, 1, 1, 12, 0, 0.5));
    OK(sidereon_instant_to_gnss_week_tow(&a, &back));
    CHECK(back.system == BDT && back.week == 0 && back.tow_s == 43200.5);
    OK(sidereon_instant_from_whole_j2000_seconds(TT, 0, &a));
    REFUSED(sidereon_instant_to_gnss_week_tow(&a, &back), "\"kind\":\"unsupported_scale\"");

    /* Halves go to the later second on both sides of J2000. */
    const struct {
        double seconds;
        int64_t nearest, floor;
    } halves[] = {{0.5, 1, 0}, {-0.5, 0, -1}, {-1.5, -1, -2}, {-1.25, -1, -2}, {2.25, 2, 2}};
    for (size_t i = 0; i < sizeof(halves) / sizeof(halves[0]); i++) {
        OK(sidereon_instant_from_j2000_seconds(GPST, halves[i].seconds, &a));
        OK(sidereon_instant_to_j2000_seconds(&a, &value));
        CHECK(value == halves[i].seconds);
        OK(sidereon_instant_to_rounded_whole_j2000_seconds(&a, NEAREST, REFUSE, &count));
        CHECK(count == halves[i].nearest);
        OK(sidereon_instant_to_rounded_whole_j2000_seconds(&a, FLOOR, REFUSE, &count));
        CHECK(count == halves[i].floor);
        REFUSED(sidereon_instant_to_whole_j2000_seconds(&a, &count), "not_whole_unit");
        OK(sidereon_j2000_seconds_to_julian_date_split(halves[i].seconds, &whole, &fraction));
        CHECK(whole == a.jd_whole && fraction == a.jd_fraction);
    }
    OK(sidereon_instant_from_whole_j2000_seconds(TT, INT64_MIN, &b));
    OK(sidereon_instant_to_whole_j2000_seconds(&b, &count));
    CHECK(count == INT64_MIN);
    REFUSED(sidereon_instant_from_j2000_seconds(TT, 1.0 / 0.0, &a), "\"kind\":\"not_finite\"");
}

static bool same_scales(const SidereonTimeScales *a, const SidereonTimeScales *b) {
    return a->jd_whole == b->jd_whole && a->tt_fraction == b->tt_fraction &&
           a->ut1_fraction == b->ut1_fraction && a->tdb_fraction == b->tdb_fraction;
}

static void time_scales(void) {
    SidereonTimeScales a, b;
    OK(sidereon_timescales_from_utc(2017, 1, 1, 0, 0, 0.25, &a));
    OK(sidereon_timescales_from_utc_unix_microseconds(NEW_YEAR_2017 * 1000000 + 250000, &b));
    CHECK(same_scales(&a, &b));
    OK(sidereon_timescales_from_utc_unix_time(NEW_YEAR_2017, 250000000, &b));
    CHECK(same_scales(&a, &b));
    OK(sidereon_timescales_from_utc(2017, 1, 1, 0, 0, 0.0, &a));
    OK(sidereon_timescales_from_utc_unix_seconds(NEW_YEAR_2017, &b));
    CHECK(same_scales(&a, &b));
    refused(sidereon_timescales_from_utc_unix_seconds(INT64_C(-400000000), &b),
            SIDEREON_ENGINE_ERROR_FAMILY_TIME_COVERAGE, "\"kind\"");
    CHECK(b.jd_whole == 0.0);
}

int main(void) {
    unix_counts();
    leap_second();
    dates_and_weeks();
    time_scales();
    puts("time conversion smoke passed");
    return 0;
}
