/* Publication-lag resilience surface (core 0.36.0) through the C ABI.
 *
 * The listing rows below are real records from AIUB's whole-tree CSV as
 * recorded live on 2026-09-23, when the one-day predicted ionosphere line's
 * newest map under CODE/IONO/PRD/ was day 265 while the two-day line already
 * published day 266 - the archive state the cross-line candidate walk exists
 * for.
 */
#include "sidereon.h"
#include "w6_publication_pins.h"

#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static const char AIUB_LISTING[] =
    "CODE/IONO/PRD/COD0OPSP0D_20262640000_01D_01H_GIM.INX.gz;194613;"
    "2026-09-21T10:23:03Z;bf99b9bd1323d4425415edcaef3bd29a\n"
    "CODE/IONO/PRD/COD0OPSP0D_20262650000_01D_01H_GIM.INX.gz;195173;"
    "2026-09-22T10:00:02Z;617af90a2d509d1bda329b3cd098d46d\n"
    "CODE/IONO/PRD/COD0OPSP1D_20262650000_01D_01H_GIM.INX.gz;194282;"
    "2026-09-21T10:23:04Z;f4650077ba859b418744d48c117c7785\n"
    "CODE/IONO/PRD/COD0OPSP1D_20262660000_01D_01H_GIM.INX.gz;194061;"
    "2026-09-22T10:00:02Z;89e17e5d8fcbe79f89e6dd9fafbbd624\n";

/* A body that fits no recognized listing surface. */
static const char ERROR_PAGE_LISTING[] = "<html><h1>503 Service Unavailable</h1></html>";

/* Every expected text below is sidereon-core's own result for these inputs,
 * formed into the JSON the C route writes (bindings/c/src/data_distribution.rs),
 * from tests/valgen (w6_publication). */
static int same_text(const uint8_t *out, size_t written, const char *expected) {
    return written == strlen(expected) && memcmp(out, expected, written) == 0;
}

static int fail(const char *what) {
    char detail[512] = {0};
    sidereon_last_error_message(detail, sizeof(detail));
    fprintf(stderr, "FAIL %s: %s\n", what, detail);
    return 1;
}

int main(void) {
    uint8_t out[4096];
    size_t written = 0;
    size_t required = 0;

    /* Cross-line candidates for map date 2026-09-23 (day 266): both lines,
     * same map date, one-day first. */
    if (sidereon_data_predicted_ionex_line_candidates_json(
            2026, 9, 23, NULL, out, sizeof(out), &written, &required) !=
        SIDEREON_STATUS_OK) {
        return fail("predicted_ionex_line_candidates_json");
    }
    if (written == 0 || written != required || written >= sizeof(out)) {
        return fail("candidate JSON byte contract");
    }
    if (!same_text(out, written, W6_PUBLICATION_CANDIDATES_JSON)) {
        return fail("candidate JSON content");
    }
    out[written] = '\0';
    if (strstr((const char *)out, "\"date\":\"2026-09-22\"") != NULL ||
        strstr((const char *)out, "\"date\":\"2026-09-24\"") != NULL) {
        return fail("the walk must never substitute a neighboring map date");
    }

    /* Newest published issue per line from the recorded listing: the one-day
     * line tops out at day 265 while the two-day line already has day 266. */
    if (sidereon_data_newest_published_product_json(
            "cod_prd1", SIDEREON_PRODUCT_FAMILY_IONEX, AIUB_LISTING, out,
            sizeof(out), &written, &required) != SIDEREON_STATUS_OK) {
        return fail("newest_published_product_json cod_prd1");
    }
    if (!same_text(out, written, W6_PUBLICATION_NEWEST_COD_PRD1_JSON)) {
        return fail("cod_prd1 newest content");
    }

    if (sidereon_data_newest_published_product_json(
            "cod_prd2", SIDEREON_PRODUCT_FAMILY_IONEX, AIUB_LISTING, out,
            sizeof(out), &written, &required) != SIDEREON_STATUS_OK) {
        return fail("newest_published_product_json cod_prd2");
    }
    if (!same_text(out, written, W6_PUBLICATION_NEWEST_COD_PRD2_JSON)) {
        return fail("cod_prd2 newest content");
    }

    /* Closed dialect detection: an error page is an error status, never an
     * empty parse. */
    /* The binding maps every catalog refusal to INVALID_ARGUMENT (map_error in
     * bindings/c/src/data_distribution.rs). */
    if (!W6_PUBLICATION_ERROR_PAGE_REFUSED) {
        fprintf(stderr, "FAIL sidereon-core reads the error page as a listing\n");
        return 1;
    }
    if (sidereon_data_newest_published_product_json(
            "cod_prd1", SIDEREON_PRODUCT_FAMILY_IONEX, ERROR_PAGE_LISTING, out, sizeof(out),
            &written, &required) != SIDEREON_STATUS_INVALID_ARGUMENT) {
        fprintf(stderr, "FAIL unrecognized listing must not parse\n");
        return 1;
    }

    /* The objects of the listing, and the first of the products that it has:
     * the one-day map of day 266 is missing, the two-day map is there. */
    if (sidereon_data_parse_archive_listing_json(AIUB_LISTING, NULL, 0, &written, &required) !=
            SIDEREON_STATUS_OK ||
        written != 0 || required < 3) {
        return fail("parse_archive_listing_json");
    }
    if (sidereon_data_parse_archive_listing_json(ERROR_PAGE_LISTING, NULL, 0, &written,
                                                 &required) !=
        SIDEREON_STATUS_INVALID_ARGUMENT) {
        return fail("an error page is no listing");
    }
    struct SidereonProductIdentity maps[2];
    const char *lines[2] = {"cod_prd1", "cod_prd2"};
    for (int i = 0; i < 2; i++) {
        if (sidereon_data_product_identity(lines[i], SIDEREON_PRODUCT_FAMILY_IONEX, 2026, 9, 23,
                                           NULL, NULL, &maps[i]) != SIDEREON_STATUS_OK) {
            return fail("product_identity");
        }
    }
    bool found = false;
    size_t index = 9;
    if (sidereon_data_resolve_first_published(maps, 2, AIUB_LISTING, &found, &index) !=
            SIDEREON_STATUS_OK ||
        !found || index != 1) {
        return fail("resolve_first_published");
    }
    int64_t minutes = 0;
    if (sidereon_data_published_issue_age_minutes(2026, 9, 23, "0000", 2026, 9, 24, 1, 30, 0,
                                                  &minutes) != SIDEREON_STATUS_OK ||
        minutes != 1530) {
        return fail("published_issue_age_minutes");
    }

    /* The catalog, and the names of a terrain tile. */
    if (sidereon_data_catalog_json(NULL, 0, &written, &required) != SIDEREON_STATUS_OK ||
        required == 0) {
        return fail("catalog_json");
    }
    if (sidereon_data_terrain_tile_json(46, 7, out, sizeof(out) - 1, &written, &required) !=
            SIDEREON_STATUS_OK ||
        written != required) {
        return fail("terrain_tile_json");
    }
    out[written] = '\0';
    if (strstr((const char *)out, "\"tile_id\":\"N46E007\"") == NULL) {
        return fail("terrain tile identifier");
    }

    /* Bounded listing URLs, newest directory first. */
    if (sidereon_data_publication_listing_urls_json(
            "gfz_ult", SIDEREON_PRODUCT_FAMILY_SP3, 2026, 8, 4, out,
            sizeof(out), &written, &required) != SIDEREON_STATUS_OK) {
        return fail("publication_listing_urls_json");
    }
    if (!same_text(out, written, W6_PUBLICATION_LISTING_URLS_JSON)) {
        return fail("listing URLs content");
    }

    /* The Wuhan NRT line is cataloged: solution class round-trips through the
     * new enum value. */
    enum SidereonSolutionClass solution = SIDEREON_SOLUTION_CLASS_FINAL;
    if (sidereon_data_product_solution_class(
            "wum_nrt", SIDEREON_PRODUCT_FAMILY_SP3, &solution) !=
            SIDEREON_STATUS_OK ||
        solution != W6_PUBLICATION_WUM_NRT_SOLUTION_CLASS) {
        return fail("wum_nrt solution class");
    }

    printf("publication resilience smoke: OK\n");
    return 0;
}
