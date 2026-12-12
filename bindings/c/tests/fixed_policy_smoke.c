/*
 * Deterministic C ABI smoke for the fixed-value and policy parity routes.
 * All declarations come from the generated public sidereon.h header.
 */
#include <math.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

#include "sidereon.h"
#include "w6_fixed_policy_pins.h"

static int failures;

static void check_condition(int condition, const char *what) {
    if (!condition) {
        char error[256] = {0};
        sidereon_last_error_message(error, sizeof(error));
        /* The last error is sticky and may come from an earlier call, so it is
           reported as context rather than as the cause of this failure. */
        if (error[0] != '\0') {
            fprintf(stderr, "FAIL: %s (last ABI error, may predate this check: %s)\n",
                    what, error);
        } else {
            fprintf(stderr, "FAIL: %s\n", what);
        }
        failures++;
    }
}

static void check_status(SidereonStatus actual,
                         SidereonStatus expected,
                         const char *what) {
    check_condition(actual == expected, what);
}

static uint64_t f64_bits(double value) {
    uint64_t bits;
    memcpy(&bits, &value, sizeof(bits));
    return bits;
}

static int f64_same(double left, double right) {
    return f64_bits(left) == f64_bits(right);
}

static int matrix_same(const SidereonCovarianceMatrix6 *left,
                       const SidereonCovarianceMatrix6 *right) {
    for (size_t row = 0; row < 6; row++) {
        for (size_t column = 0; column < 6; column++) {
            if (!f64_same(left->values[row][column], right->values[row][column])) {
                return 0;
            }
        }
    }
    return 1;
}

static int matrix_close(const SidereonCovarianceMatrix6 *left,
                        const SidereonCovarianceMatrix6 *right,
                        double tolerance) {
    for (size_t row = 0; row < 6; row++) {
        for (size_t column = 0; column < 6; column++) {
            if (fabs(left->values[row][column] - right->values[row][column]) > tolerance) {
                return 0;
            }
        }
    }
    return 1;
}

/* Every expected value below is sidereon-core's own result for the inputs
 * this program passes, from tests/valgen (w6_fixed_policy). The binding maps
 * each engine refusal on these routes to INVALID_ARGUMENT. */
static int matrix_is(const SidereonCovarianceMatrix6 *matrix, const uint64_t expected[36]) {
    for (size_t row = 0; row < 6; row++) {
        for (size_t column = 0; column < 6; column++) {
            if (f64_bits(matrix->values[row][column]) != expected[row * 6 + column]) {
                return 0;
            }
        }
    }
    return 1;
}

static SidereonStatus refusal_status(bool refused) {
    return refused ? SIDEREON_STATUS_INVALID_ARGUMENT : SIDEREON_STATUS_OK;
}

static void set_bits(uint8_t *bits, size_t offset, size_t width, uint64_t value) {
    for (size_t index = 0; index < width; index++) {
        bits[offset + index] = (uint8_t)((value >> (width - index - 1)) & 1U);
    }
}

static void test_covariance(void) {
    const double diagonal_values[6] = {1, 4, 9, 16, 25, 36};
    SidereonCovarianceMatrix6 covariance = {{{0}}};
    SidereonCovarianceMatrix6 scaled = {{{0}}};
    SidereonCovarianceMatrix6 restored = {{{0}}};
    SidereonCovarianceMatrix6 other = {{{0}}};
    SidereonCovarianceMatrix6 interpolated = {{{0}}};
    SidereonCovariance6Validation validation = {false, false};

    check_status(sidereon_covariance6_from_diagonal(diagonal_values, 6, &covariance),
                 SIDEREON_STATUS_OK,
                 "covariance diagonal construction");
    check_condition(matrix_is(&covariance, W6_FP_COVARIANCE_BITS), "covariance diagonal layout");
    check_status(sidereon_covariance6_validate(&covariance, &validation),
                 SIDEREON_STATUS_OK,
                 "covariance validation");
    check_condition(validation.symmetric == W6_FP_COVARIANCE_SYMMETRIC &&
                        validation.positive_semidefinite == W6_FP_COVARIANCE_PSD,
                    "covariance validation flags");

    double invalid_diagonal[6] = {1, 2, 3, 4, 5, -1};
    check_status(sidereon_covariance6_from_diagonal(invalid_diagonal, 6, &scaled),
                 refusal_status(W6_FP_NEGATIVE_DIAGONAL_REFUSED),
                 "invalid non-PSD covariance construction");
    SidereonCovarianceMatrix6 invalid = covariance;
    invalid.values[5][5] = -1.0;
    check_status(sidereon_covariance6_validate(&invalid, &validation),
                 refusal_status(W6_FP_INVALID_MATRIX_REFUSED),
                 "invalid non-PSD covariance validation");
    check_condition(!validation.symmetric && !validation.positive_semidefinite,
                    "invalid covariance output flags");

    check_status(sidereon_covariance6_km_to_m(&covariance, &scaled),
                 SIDEREON_STATUS_OK,
                 "covariance km to m");
    check_condition(matrix_is(&scaled, W6_FP_KM_TO_M_BITS), "covariance exact km to m scale");
    check_status(sidereon_covariance6_m_to_km(&scaled, &restored),
                 SIDEREON_STATUS_OK,
                 "covariance m to km");
    check_condition(matrix_same(&restored, &covariance), "covariance exact scale round trip");

    const double other_diagonal[6] = {4, 9, 16, 25, 36, 49};
    check_status(sidereon_covariance6_from_diagonal(other_diagonal, 6, &other),
                 SIDEREON_STATUS_OK,
                 "second covariance construction");
    check_status(sidereon_covariance6_interpolate_psd(&covariance, &other, 0.0, &interpolated),
                 SIDEREON_STATUS_OK,
                 "covariance interpolation start");
    check_condition(matrix_same(&interpolated, &covariance), "covariance interpolation start value");
    check_status(sidereon_covariance6_interpolate_psd(&covariance, &other, 1.0, &interpolated),
                 SIDEREON_STATUS_OK,
                 "covariance interpolation end");
    check_condition(matrix_same(&interpolated, &other), "covariance interpolation end value");
    check_status(sidereon_covariance6_interpolate_psd(&covariance, &other, 0.5, &interpolated),
                 SIDEREON_STATUS_OK,
                 "covariance interpolation interior");
    check_condition(matrix_is(&interpolated, W6_FP_INTERPOLATED_HALF_BITS),
                    "covariance interpolation interior value");

    SidereonCartesianState state = {0, {7000, 1000, 2000}, {-1, 7.2, 2}};
    SidereonCovarianceMatrix6 rtn = {{{0}}};
    SidereonCovarianceMatrix6 recovered_eci = {{{0}}};
    check_status(sidereon_covariance6_eci_to_rtn(&covariance, &state, &rtn),
                 SIDEREON_STATUS_OK,
                 "covariance ECI to RTN");
    check_status(sidereon_covariance6_rtn_to_eci(&rtn, &state, &recovered_eci),
                 SIDEREON_STATUS_OK,
                 "covariance RTN to ECI");
    check_condition(matrix_is(&rtn, W6_FP_RTN_BITS), "covariance ECI to RTN value");
    check_condition(matrix_is(&recovered_eci, W6_FP_RECOVERED_ECI_BITS),
                    "covariance RTN to ECI value");
    check_condition(matrix_close(&recovered_eci, &covariance, 1.0e-12),
                    "covariance transform round trip");
    SidereonCartesianState invalid_state = {0, {0, 0, 0}, {1, 0, 0}};
    check_status(sidereon_covariance6_eci_to_rtn(&covariance, &invalid_state, &rtn),
                 refusal_status(W6_FP_ZERO_POSITION_RTN_REFUSED),
                 "invalid covariance transform state");
}

static void test_calendar(void) {
    double second_of_day = 0.0;
    double day_of_year = 0.0;
    uint16_t product_day = 0;
    check_status(sidereon_second_of_day(1, 2, 3.5, &second_of_day),
                 SIDEREON_STATUS_OK,
                 "second of day");
    check_condition(f64_bits(second_of_day) == W6_FP_SECOND_OF_DAY_BITS,
                    "fractional second of day");
    check_status(sidereon_day_of_year(2024, 1, 1, 0, 0, 0.0, &day_of_year),
                 SIDEREON_STATUS_OK,
                 "calendar January first");
    check_condition(f64_bits(day_of_year) == W6_FP_DOY_2024_01_01_BITS,
                    "calendar January first value");
    check_status(sidereon_day_of_year(2024, 2, 29, 12, 0, 0.25, &day_of_year),
                 SIDEREON_STATUS_OK,
                 "calendar leap date");
    check_condition(f64_bits(day_of_year) == W6_FP_DOY_2024_02_29_BITS,
                    "calendar fractional leap date");
    check_status(sidereon_data_day_of_year(2020, 3, 1, &product_day),
                 SIDEREON_STATUS_OK,
                 "product day of year");
    check_condition(product_day == W6_FP_PRODUCT_DOY_2020_03_01, "product day integer value");
    check_status(sidereon_day_of_year(2023, 2, 29, 0, 0, 0.0, &day_of_year),
                 refusal_status(W6_FP_2023_02_29_REFUSED),
                 "invalid non-leap date");
}

static void test_rinex_policy(void) {
    double frequency = 0.0;
    double wavelength = 0.0;
    check_status(sidereon_rinex_band_frequency_hz(SIDEREON_GNSS_SYSTEM_GPS,
                                                  "1",
                                                  false,
                                                  0,
                                                  &frequency),
                 refusal_status(!W6_FP_GPS_BAND1_HZ_PRESENT),
                 "GPS RINEX band frequency");
    check_condition(f64_bits(frequency) == W6_FP_GPS_BAND1_HZ_BITS, "GPS RINEX band frequency value");
    check_status(sidereon_rinex_band_wavelength_m(SIDEREON_GNSS_SYSTEM_GPS,
                                                  "1",
                                                  false,
                                                  0,
                                                  &wavelength),
                 refusal_status(!W6_FP_GPS_BAND1_WAVELENGTH_M_PRESENT),
                 "GPS RINEX band wavelength");
    check_condition(f64_bits(wavelength) == W6_FP_GPS_BAND1_WAVELENGTH_M_BITS,
                    "RINEX frequency wavelength policy");
    check_status(sidereon_rinex_band_frequency_hz(SIDEREON_GNSS_SYSTEM_GLONASS,
                                                  "1",
                                                  true,
                                                  -4,
                                                  &frequency),
                 refusal_status(!W6_FP_GLONASS_BAND1_CHANNEL_M4_HZ_PRESENT),
                 "GLONASS channel frequency");
    check_condition(f64_bits(frequency) == W6_FP_GLONASS_BAND1_CHANNEL_M4_HZ_BITS,
                    "GLONASS channel frequency value");
    check_status(sidereon_rinex_band_frequency_hz(SIDEREON_GNSS_SYSTEM_GLONASS,
                                                  "1",
                                                  false,
                                                  0,
                                                  &frequency),
                 refusal_status(!W6_FP_GLONASS_BAND1_NO_CHANNEL_HZ_PRESENT),
                 "missing GLONASS channel");

    check_status(sidereon_rinex_observation_frequency_hz(SIDEREON_GNSS_SYSTEM_BEI_DOU,
                                                         "C1I",
                                                         3.02,
                                                         false,
                                                         0,
                                                         &frequency),
                 refusal_status(!W6_FP_BDS_C1I_302_HZ_PRESENT),
                 "BeiDou RINEX observation frequency");
    check_condition(f64_bits(frequency) == W6_FP_BDS_C1I_302_HZ_BITS,
                    "BeiDou RINEX version 3.02 policy");
    check_status(sidereon_rinex_observation_frequency_hz(SIDEREON_GNSS_SYSTEM_BEI_DOU,
                                                         "C1I",
                                                         3.03,
                                                         false,
                                                         0,
                                                         &frequency),
                 refusal_status(!W6_FP_BDS_C1I_303_HZ_PRESENT),
                 "BeiDou RINEX version 3.03 frequency");
    check_condition(f64_bits(frequency) == W6_FP_BDS_C1I_303_HZ_BITS,
                    "BeiDou RINEX version 3.03 policy");
    check_status(sidereon_rinex_observation_wavelength_m(SIDEREON_GNSS_SYSTEM_BEI_DOU,
                                                         "C1I",
                                                         3.03,
                                                         false,
                                                         0,
                                                         &wavelength),
                 refusal_status(!W6_FP_BDS_C1I_303_WAVELENGTH_M_PRESENT),
                 "BeiDou RINEX observation wavelength");
    check_condition(f64_bits(wavelength) == W6_FP_BDS_C1I_303_WAVELENGTH_M_BITS,
                    "RINEX observation wavelength policy");

    const uint32_t systems[3] = {SIDEREON_GNSS_SYSTEM_GPS,
                                 SIDEREON_GNSS_SYSTEM_GALILEO,
                                 SIDEREON_GNSS_SYSTEM_BEI_DOU};
    const bool pair_present[3] = {W6_FP_PAIR_GPS_PRESENT, W6_FP_PAIR_GALILEO_PRESENT,
                                  W6_FP_PAIR_BEIDOU_PRESENT};
    const SidereonCarrierBand first[3] = {W6_FP_PAIR_GPS_BAND1, W6_FP_PAIR_GALILEO_BAND1,
                                          W6_FP_PAIR_BEIDOU_BAND1};
    const SidereonCarrierBand second[3] = {W6_FP_PAIR_GPS_BAND2, W6_FP_PAIR_GALILEO_BAND2,
                                           W6_FP_PAIR_BEIDOU_BAND2};
    for (size_t index = 0; index < 3; index++) {
        SidereonCarrierPair pair = {SIDEREON_CARRIER_BAND_L1, SIDEREON_CARRIER_BAND_L1};
        bool present = false;
        check_status(sidereon_default_iono_free_pair(systems[index], &pair, &present),
                     SIDEREON_STATUS_OK,
                     "default ionosphere-free pair");
        check_condition(present == pair_present[index] && pair.band1 == first[index] &&
                            pair.band2 == second[index],
                        "default ionosphere-free pair value");
    }
    SidereonCarrierPair no_pair = {SIDEREON_CARRIER_BAND_L1, SIDEREON_CARRIER_BAND_L1};
    bool present = true;
    check_status(sidereon_default_iono_free_pair(SIDEREON_GNSS_SYSTEM_GLONASS,
                                                 &no_pair,
                                                 &present),
                 SIDEREON_STATUS_OK,
                 "GLONASS default pair absence");
    check_condition(present == W6_FP_PAIR_GLONASS_PRESENT,
                    "GLONASS default ionosphere-free pair presence");
}

static void test_lnav_words(void) {
    uint8_t how[30] = {0};
    uint8_t subframe[300] = {0};
    uint64_t tow = 0;
    uint64_t subframe_id = 0;
    set_bits(how, 0, 17, 12345);
    set_bits(how, 19, 3, 5);
    memcpy(subframe + 30, how, sizeof(how));
    check_status(sidereon_lnav_tow(how, sizeof(how), &tow), SIDEREON_STATUS_OK, "LNAV HOW TOW");
    check_condition(tow == W6_FP_LNAV_HOW_TOW, "LNAV HOW TOW value");
    check_status(sidereon_lnav_subframe_id(how, sizeof(how), &subframe_id),
                 SIDEREON_STATUS_OK,
                 "LNAV HOW subframe ID");
    check_condition(subframe_id == W6_FP_LNAV_HOW_SUBFRAME_ID, "LNAV HOW subframe ID value");
    check_status(sidereon_lnav_tow(subframe, sizeof(subframe), &tow),
                 SIDEREON_STATUS_OK,
                 "LNAV subframe TOW");
    check_condition(tow == W6_FP_LNAV_SUBFRAME_TOW, "LNAV subframe TOW value");
    check_status(sidereon_lnav_subframe_id(subframe, sizeof(subframe), &subframe_id),
                 SIDEREON_STATUS_OK,
                 "LNAV subframe ID");
    check_condition(subframe_id == W6_FP_LNAV_SUBFRAME_SUBFRAME_ID, "LNAV subframe ID value");
    uint8_t malformed[29] = {0};
    check_status(sidereon_lnav_tow(malformed, sizeof(malformed), &tow),
                 refusal_status(W6_FP_LNAV_29_BIT_TOW_REFUSED),
                 "LNAV malformed TOW length");

    uint8_t source[24] = {0};
    uint8_t parity[6] = {0};
    uint8_t word[30] = {0};
    check_status(sidereon_lnav_parity(source, sizeof(source), 1, 0, parity, sizeof(parity)),
                 SIDEREON_STATUS_OK,
                 "LNAV parity D29/D30 dependency");
    check_condition(memcmp(parity, W6_FP_LNAV_PARITY, sizeof(parity)) == 0,
                    "LNAV parity value");
    memcpy(word + 24, parity, sizeof(parity));
    bool valid = false;
    check_status(sidereon_lnav_parity_valid(word, sizeof(word), 1, 0, &valid),
                 SIDEREON_STATUS_OK,
                 "LNAV parity validity");
    check_condition(valid == W6_FP_LNAV_WORD_VALID, "LNAV parity valid word");
    word[0] = 1;
    check_status(sidereon_lnav_parity_valid(word, sizeof(word), 1, 0, &valid),
                 SIDEREON_STATUS_OK,
                 "LNAV invalid parity word");
    check_condition(valid == W6_FP_LNAV_FLIPPED_WORD_VALID, "LNAV parity invalid word");
    check_status(sidereon_lnav_parity(source, sizeof(source), 0, 0, parity, 5),
                 SIDEREON_STATUS_INVALID_ARGUMENT,
                 "LNAV parity output length");
    check_status(sidereon_lnav_parity(malformed, sizeof(malformed), 0, 0, parity, sizeof(parity)),
                 refusal_status(W6_FP_LNAV_29_BIT_PARITY_REFUSED),
                 "LNAV parity input length");
}

int main(void) {
    test_covariance();
    test_calendar();
    test_rinex_policy();
    test_lnav_words();
    if (failures != 0) {
        fprintf(stderr, "fixed_policy_smoke: %d failure(s)\n", failures);
        return 1;
    }
    puts("fixed_policy_smoke: OK");
    return 0;
}
