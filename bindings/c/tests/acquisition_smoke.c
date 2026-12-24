/* Decisions of a product fetch: addresses, ordered sources, centers, the
 * common issue of several centers, and identities with an open format version.
 * Nothing is requested; the addresses come from the shared table. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "product_redirect_fixture.h"

#define CHECK(cond)                                                              \
    do {                                                                         \
        if (!(cond)) {                                                           \
            fprintf(stderr, "FAIL %s:%d: %s\n", __FILE__, __LINE__, #cond);      \
            exit(1);                                                             \
        }                                                                        \
    } while (0)

#define CHECK_CASE(name, cond)                                                   \
    do {                                                                         \
        if (!(cond)) {                                                           \
            fprintf(stderr, "FAIL %s:%d: case %s: %s\n", __FILE__, __LINE__,     \
                    name, #cond);                                                \
            exit(1);                                                             \
        }                                                                        \
    } while (0)

#define OK(expr) CHECK((expr) == SIDEREON_STATUS_OK)
#define REFUSED(expr) CHECK((expr) == SIDEREON_STATUS_INVALID_ARGUMENT)
#define COUNT(array) (sizeof(array) / sizeof((array)[0]))

typedef enum SidereonStatus (*TargetText)(const SidereonProductRequestTarget *, uint8_t *, size_t,
                                          size_t *, size_t *);

static const char *target_text(TargetText read, const SidereonProductRequestTarget *target) {
    static char text[2][512];
    static int slot;
    slot = !slot;
    size_t written = 0, required = 0;
    OK(read(target, NULL, 0, &written, &required));
    CHECK(written == 0 && required < sizeof(text[slot]));
    OK(read(target, (uint8_t *)text[slot], required, &written, &required));
    CHECK(written == required);
    text[slot][written] = 0;
    return text[slot];
}

/* The payload of the last engine error, which must be of the family. */
static const char *payload(enum SidereonEngineErrorFamily family) {
    static char text[8192];
    SidereonEngineErrorInfo info;
    size_t written = 0, required = 0;
    OK(sidereon_last_engine_error_info(&info));
    CHECK(info.family == family);
    CHECK(info.payload_len > 0 && info.payload_len < sizeof(text));
    OK(sidereon_last_engine_error_payload((uint8_t *)text, sizeof(text) - 1, &written, &required));
    CHECK(written == info.payload_len);
    text[written] = 0;
    return text;
}

static void expect_kind(enum SidereonEngineErrorFamily family, const char *kind) {
    char wanted[128];
    snprintf(wanted, sizeof(wanted), "\"kind\":\"%s\"", kind);
    const char *text = payload(family);
    if (!strstr(text, wanted)) {
        fprintf(stderr, "FAIL: no %s in %s\n", wanted, text);
        exit(1);
    }
}

static void expect_refusal(const char *name, enum SidereonStatus status,
                           const SidereonProductRequestTarget *target,
                           enum SidereonProductRequestRefusal refusal,
                           enum SidereonProductRequestRefusal wanted, const char *code) {
    CHECK_CASE(name, status == SIDEREON_STATUS_INVALID_ARGUMENT);
    CHECK_CASE(name, target == NULL && refusal == wanted);
    expect_kind(SIDEREON_ENGINE_ERROR_FAMILY_PRODUCT_REQUEST, code);
    /* No part of an address is repeated. */
    char message[512];
    sidereon_last_error_message(message, sizeof(message));
    CHECK_CASE(name, !strstr(message, "://"));
    CHECK_CASE(name, !strstr(payload(SIDEREON_ENGINE_ERROR_FAMILY_PRODUCT_REQUEST), "://"));
}

static void addresses(void) {
    CHECK(FIXTURE_MAX_REDIRECTS == SIDEREON_MAX_PRODUCT_REDIRECTS);
    for (size_t i = 0; i < COUNT(ADDRESS_CASES); i++) {
        const struct AddressCase *c = &ADDRESS_CASES[i];
        SidereonProductRequestTarget *target = NULL;
        enum SidereonProductRequestRefusal refusal = SIDEREON_PRODUCT_REQUEST_REFUSAL_OTHER;
        enum SidereonStatus status =
            c->first ? sidereon_product_request_target(c->source, c->current, c->current_len,
                                                       &target, &refusal)
                     : sidereon_resolve_product_redirect(c->source, c->current, c->current_len,
                                                         c->location, c->location_len, c->followed,
                                                         &target, &refusal);
        if (c->refusal_code) {
            expect_refusal(c->name, status, target, refusal, c->refusal, c->refusal_code);
            continue;
        }
        CHECK_CASE(c->name, status == SIDEREON_STATUS_OK);
        CHECK_CASE(c->name, refusal == SIDEREON_PRODUCT_REQUEST_REFUSAL_NONE);
        SidereonProductRequestTargetInfo info;
        OK(sidereon_product_request_target_info(target, &info));
        CHECK_CASE(c->name, info.credentials == c->credentials);
        CHECK_CASE(c->name, info.upgraded_from_http == c->upgraded);
        CHECK_CASE(c->name, info.url_len == strlen(c->url) && info.host_len == strlen(c->host));
        CHECK_CASE(c->name, !strcmp(target_text(sidereon_product_request_target_url, target),
                                    c->url));
        CHECK_CASE(c->name, !strcmp(target_text(sidereon_product_request_target_host, target),
                                    c->host));
        sidereon_product_request_target_free(target);
    }

    for (size_t i = 0; i < COUNT(FLOW_CASES); i++) {
        const struct FlowCase *flow = &FLOW_CASES[i];
        char current[512] = "";
        for (size_t hop = 0; hop < flow->hop_count; hop++) {
            const struct FlowHop *h = &flow->hops[hop];
            SidereonProductRequestTarget *target = NULL;
            enum SidereonProductRequestRefusal refusal;
            enum SidereonStatus status =
                hop == 0 ? sidereon_product_request_target(flow->source, h->location,
                                                           h->location_len, &target, &refusal)
                         : sidereon_resolve_product_redirect(
                               flow->source, (const uint8_t *)current, strlen(current), h->location,
                               h->location_len, (uint8_t)(hop - 1), &target, &refusal);
            if (!h->url) {
                expect_refusal(flow->name, status, target, refusal, flow->refusal,
                               flow->refusal_code);
                continue;
            }
            CHECK_CASE(flow->name, status == SIDEREON_STATUS_OK);
            SidereonProductRequestTargetInfo info;
            OK(sidereon_product_request_target_info(target, &info));
            snprintf(current, sizeof(current), "%s",
                     target_text(sidereon_product_request_target_url, target));
            CHECK_CASE(flow->name, !strcmp(current, h->url));
            CHECK_CASE(flow->name, info.credentials == h->credentials);
            sidereon_product_request_target_free(target);
        }
    }

    /* The refusal output is optional, and bytes that are not UTF-8 are refused. */
    SidereonProductRequestTarget *target = NULL;
    const uint8_t latin1[] = {'h', 't', 't', 'p', 's', ':', '/', '/', 'a', '.', 'b', '/', 0xE4};
    REFUSED(sidereon_product_request_target(SIDEREON_DISTRIBUTION_SOURCE_DIRECT, latin1,
                                            sizeof(latin1), &target, NULL));
    expect_kind(SIDEREON_ENGINE_ERROR_FAMILY_PRODUCT_REQUEST, "malformed_url");
    REFUSED(sidereon_product_request_target(99, latin1, 1, &target, NULL));
    CHECK(target == NULL);
    sidereon_product_request_target_free(NULL);
}

static void sources_and_centers(void) {
    enum SidereonProductSourceAction action;
    for (uint32_t outcome = 0; outcome <= SIDEREON_PRODUCT_SOURCE_OUTCOME_REJECTED; outcome++) {
        OK(sidereon_catalog_source_action(outcome, &action));
        CHECK((action == SIDEREON_PRODUCT_SOURCE_ACTION_STOP) ==
              (outcome == SIDEREON_PRODUCT_SOURCE_OUTCOME_REJECTED));
    }
    REFUSED(sidereon_catalog_source_action(6, &action));
    CHECK(action == SIDEREON_PRODUCT_SOURCE_ACTION_STOP);

    enum {
        ABSENT = SIDEREON_PRODUCT_SOURCE_OUTCOME_NOT_PUBLISHED,
        RETIRED = SIDEREON_PRODUCT_SOURCE_OUTCOME_RETIRED,
        NOT_CARRIED = SIDEREON_PRODUCT_SOURCE_OUTCOME_NOT_CARRIED,
        UNAVAILABLE = SIDEREON_PRODUCT_SOURCE_OUTCOME_UNAVAILABLE,
        REJECTED = SIDEREON_PRODUCT_SOURCE_OUTCOME_REJECTED
    };
    const struct {
        uint32_t outcomes[3];
        size_t count;
        uint32_t kind;
        size_t attempt;
    } lists[] = {
        {{0}, 0, SIDEREON_PRODUCT_SOURCE_SUMMARY_KIND_NONE, 0},
        {{ABSENT, NOT_CARRIED}, 2, SIDEREON_PRODUCT_SOURCE_SUMMARY_KIND_ABSENT, 0},
        {{NOT_CARRIED, NOT_CARRIED}, 2, SIDEREON_PRODUCT_SOURCE_SUMMARY_KIND_FAILED, 0},
        {{ABSENT, RETIRED}, 2, SIDEREON_PRODUCT_SOURCE_SUMMARY_KIND_FAILED, 1},
        {{RETIRED, UNAVAILABLE}, 2, SIDEREON_PRODUCT_SOURCE_SUMMARY_KIND_FAILED, 1},
        {{UNAVAILABLE, ABSENT, REJECTED}, 3, SIDEREON_PRODUCT_SOURCE_SUMMARY_KIND_FAILED, 2},
    };
    SidereonProductSourceSummary summary;
    for (size_t i = 0; i < COUNT(lists); i++) {
        OK(sidereon_summarize_catalog_sources(lists[i].outcomes, lists[i].count, &summary));
        CHECK(summary.kind == lists[i].kind && summary.attempt == lists[i].attempt);
    }
    const uint32_t unknown[] = {ABSENT, 6};
    REFUSED(sidereon_summarize_catalog_sources(unknown, 2, &summary));

    enum SidereonCenterFailurePolicy policy = SIDEREON_CENTER_FAILURE_POLICY_RECORD;
    OK(sidereon_center_failure_policy_default(&policy));
    CHECK(policy == SIDEREON_CENTER_FAILURE_POLICY_STOP);

    const struct {
        uint32_t reason;
        const char *code;
        bool failure;
    } reasons[] = {
        {SIDEREON_CENTER_ABSENCE_REASON_NO_CANDIDATE, "no_candidate", false},
        {SIDEREON_CENTER_ABSENCE_REASON_CATALOG_UNAVAILABLE, "catalog_unavailable", false},
        {SIDEREON_CENTER_ABSENCE_REASON_OFFLINE_CACHE_MISS, "offline_cache_miss", false},
        {SIDEREON_CENTER_ABSENCE_REASON_PRODUCT_NOT_PUBLISHED, "product_not_published", false},
        {SIDEREON_CENTER_ABSENCE_REASON_CHECKSUM_MISMATCH, "checksum_mismatch", true},
        {SIDEREON_CENTER_ABSENCE_REASON_HTTP_STATUS, "http_status", true},
        {SIDEREON_CENTER_ABSENCE_REASON_UNCLASSIFIED, "unclassified", true},
    };
    for (size_t i = 0; i < COUNT(reasons); i++) {
        char code[64];
        size_t written = 0, required = 0;
        bool failure = !reasons[i].failure;
        OK(sidereon_center_absence_reason_code(reasons[i].reason, (uint8_t *)code, sizeof(code),
                                               &written, &required));
        CHECK(written == required && written == strlen(reasons[i].code));
        CHECK(!memcmp(code, reasons[i].code, written));
        OK(sidereon_center_absence_reason_is_failure(reasons[i].reason, &failure));
        CHECK(failure == reasons[i].failure);
    }
    bool failure = true;
    REFUSED(sidereon_center_absence_reason_is_failure(7, &failure));
    CHECK(!failure);
}

/* A stub archive: whether a center has an issue of 2026-10-30. */
static uint32_t ask(const char *center, const SidereonUltraIssue *issue) {
    if (!strcmp(center, "gfz_ult")) return SIDEREON_CENTER_ISSUE_OUTCOME_FAILED;
    if (issue->day != 30) return SIDEREON_CENTER_ISSUE_OUTCOME_AVAILABLE;
    if (!strcmp(center, "igs_ult") && !strcmp(issue->issue, "1800"))
        return SIDEREON_CENTER_ISSUE_OUTCOME_ABSENT;
    return SIDEREON_CENTER_ISSUE_OUTCOME_AVAILABLE;
}

static void common_issue(void) {
    const char *const centers[] = {"igs_ult", "esa_ult", "gfz_ult"};
    SidereonCommonIssuePlan *plan = NULL;
    OK(sidereon_common_issue_plan_new(centers, 3, 2026, 10, 30, 20, 0, 0,
                                      SIDEREON_COMMON_ISSUE_REQUIREMENT_AT_LEAST, 2, &plan));
    SidereonCommonIssueStep step;
    size_t written = 0, required = 0;
    OK(sidereon_common_issue_plan_step(plan, &step));
    CHECK(step.kind == SIDEREON_COMMON_ISSUE_STEP_KIND_PROBE);
    OK(sidereon_common_issue_plan_available_centers(plan, NULL, 0, &written, &required));
    CHECK(required == 0);

    /* Another center is refused and changes nothing. */
    REFUSED(sidereon_common_issue_plan_record(plan, "cod_ult", &step.issue,
                                              SIDEREON_CENTER_ISSUE_OUTCOME_AVAILABLE));
    expect_kind(SIDEREON_ENGINE_ERROR_FAMILY_COMMON_ISSUE, "unexpected_outcome");

    int asked = 0;
    for (; asked < 100; asked++) {
        OK(sidereon_common_issue_plan_step(plan, &step));
        if (step.kind != SIDEREON_COMMON_ISSUE_STEP_KIND_PROBE) break;
        OK(sidereon_common_issue_plan_record(plan, step.center.code, &step.issue,
                                             ask(step.center.code, &step.issue)));
    }
    CHECK(step.kind == SIDEREON_COMMON_ISSUE_STEP_KIND_SELECTED);
    CHECK(step.issue.year == 2026 && step.issue.month == 10 && step.issue.day == 30);
    CHECK(!strcmp(step.issue.issue, "1200") && step.center.code[0] == 0);
    CHECK(step.available_count == 2);
    SidereonAnalysisCenterCode available[2];
    OK(sidereon_common_issue_plan_available_centers(plan, available, 2, &written, &required));
    CHECK(written == 2 && required == 2);
    CHECK(!strcmp(available[0].code, "igs_ult") && !strcmp(available[1].code, "esa_ult"));
    REFUSED(sidereon_common_issue_plan_record(plan, "igs_ult", &step.issue,
                                              SIDEREON_CENTER_ISSUE_OUTCOME_AVAILABLE));
    sidereon_common_issue_plan_free(plan);

    /* All centers fail: nothing can be selected. */
    OK(sidereon_common_issue_plan_new(centers, 2, 2026, 10, 30, 20, 0, 0,
                                      SIDEREON_COMMON_ISSUE_REQUIREMENT_ALL, 0, &plan));
    for (asked = 0; asked < 100; asked++) {
        OK(sidereon_common_issue_plan_step(plan, &step));
        if (step.kind != SIDEREON_COMMON_ISSUE_STEP_KIND_PROBE) break;
        OK(sidereon_common_issue_plan_record(plan, step.center.code, &step.issue,
                                             SIDEREON_CENTER_ISSUE_OUTCOME_FAILED));
    }
    CHECK(asked == 2 && step.kind == SIDEREON_COMMON_ISSUE_STEP_KIND_EXHAUSTED);
    sidereon_common_issue_plan_free(plan);

    /* wum_nrt takes part with its hourly issues: 2000 is its alone, 1200 the newest in common. */
    const char *const hourly[] = {"wum_nrt", "igs_ult"};
    const char *const newest[] = {"2000", "1200"};
    for (size_t count = 1; count <= 2; count++) {
        OK(sidereon_common_issue_plan_new(hourly, count, 2026, 10, 30, 20, 0, 0,
                                          SIDEREON_COMMON_ISSUE_REQUIREMENT_ALL, 0, &plan));
        for (asked = 0; asked < 100; asked++) {
            OK(sidereon_common_issue_plan_step(plan, &step));
            if (step.kind != SIDEREON_COMMON_ISSUE_STEP_KIND_PROBE) break;
            OK(sidereon_common_issue_plan_record(plan, step.center.code, &step.issue,
                                                 ask(step.center.code, &step.issue)));
        }
        CHECK(step.kind == SIDEREON_COMMON_ISSUE_STEP_KIND_SELECTED);
        CHECK(step.issue.day == 30 && !strcmp(step.issue.issue, newest[count - 1]));
        CHECK(step.available_count == count);
        sidereon_common_issue_plan_free(plan);
    }

    const char *const daily[] = {"cod"};
    REFUSED(sidereon_common_issue_plan_new(daily, 1, 2026, 10, 30, 20, 0, 0,
                                           SIDEREON_COMMON_ISSUE_REQUIREMENT_ALL, 0, &plan));
    CHECK(plan == NULL);
    expect_kind(SIDEREON_ENGINE_ERROR_FAMILY_COMMON_ISSUE, "no_issue_centers");
    REFUSED(sidereon_common_issue_plan_new(centers, 3, 2026, 10, 30, 20, 0, 0,
                                           SIDEREON_COMMON_ISSUE_REQUIREMENT_AT_LEAST, 4, &plan));
    expect_kind(SIDEREON_ENGINE_ERROR_FAMILY_COMMON_ISSUE, "invalid_requirement");
    REFUSED(sidereon_common_issue_plan_new(centers, 3, 2026, 2, 30, 20, 0, 0,
                                           SIDEREON_COMMON_ISSUE_REQUIREMENT_ALL, 0, &plan));
    REFUSED(sidereon_common_issue_plan_new(centers, 3, 2026, 10, 30, 20, 0, 0, 2, 0, &plan));
    sidereon_common_issue_plan_free(NULL);
}

static SidereonProductIdentity stated(const SidereonProductIdentity *open, const char *version) {
    SidereonProductIdentity identity = *open;
    identity.has_format_version = 1;
    memset(identity.format_version, 0, sizeof(identity.format_version));
    strcpy(identity.format_version, version);
    return identity;
}

static void identities(void) {
    SidereonProductIdentity ionex, sp3;
    OK(sidereon_data_product_identity("cod_prd1", SIDEREON_PRODUCT_FAMILY_IONEX, 2026, 12, 22, NULL,
                                      NULL, &ionex));
    OK(sidereon_data_product_identity("esa_ult", SIDEREON_PRODUCT_FAMILY_SP3, 2026, 10, 30, NULL,
                                      "1800", &sp3));
    const struct {
        const SidereonProductIdentity *open;
        const char *versions[2];
        size_t alternatives;
        const char *first_alternative;
    } products[] = {
        {&ionex, {"IONEX-1.0", "IONEX-1.1"}, 2, "IONEX-1.1"},
        {&sp3, {"SP3-c", "SP3-d"}, 4, "SP3-d"},
    };
    for (size_t i = 0; i < COUNT(products); i++) {
        SidereonProductIdentity o = *products[i].open;
        CHECK(o.has_format_version == 0);
        SidereonProductIdentity c = stated(&o, products[i].versions[0]);
        SidereonProductIdentity d = stated(&o, products[i].versions[1]);
        const struct {
            SidereonProductIdentity expected[2], available[2];
            size_t expected_count, available_count;
            bool accepted;
        } sets[] = {
            {{o}, {c}, 1, 1, true},        {{o}, {o}, 1, 1, true},
            {{c}, {c}, 1, 1, true},        {{c}, {d}, 1, 1, false},
            {{c}, {o}, 1, 1, false},       {{o}, {o}, 1, 0, false},
            {{o}, {c, d}, 1, 2, false},    {{o, c}, {c}, 2, 1, false},
            {{o, c}, {c, d}, 2, 2, true},  {{c, o}, {d, c}, 2, 2, true},
            {{o}, {c, c}, 1, 2, false},
        };
        for (size_t s = 0; s < COUNT(sets); s++) {
            enum SidereonStatus status = sidereon_data_validate_exact_product_set(
                sets[s].expected, sets[s].expected_count, sets[s].available,
                sets[s].available_count);
            CHECK(status == (sets[s].accepted ? SIDEREON_STATUS_OK
                                              : SIDEREON_STATUS_INVALID_ARGUMENT));
            if (!sets[s].accepted) expect_kind(SIDEREON_ENGINE_ERROR_FAMILY_CATALOG, "mismatch");
        }

        bool satisfied = false;
        OK(sidereon_data_product_identity_is_satisfied_by(&o, &c, &satisfied));
        CHECK(satisfied);
        OK(sidereon_data_product_identity_is_satisfied_by(&c, &o, &satisfied));
        CHECK(!satisfied);
        OK(sidereon_data_product_identity_is_served_by_cached(
            &o, SIDEREON_DISTRIBUTION_SOURCE_DIRECT, SIDEREON_DISTRIBUTION_SOURCE_DIRECT, &c,
            &satisfied));
        CHECK(satisfied);
        OK(sidereon_data_product_identity_is_served_by_cached(
            &o, SIDEREON_DISTRIBUTION_SOURCE_DIRECT, SIDEREON_DISTRIBUTION_SOURCE_NASA_CDDIS, &c,
            &satisfied));
        CHECK(!satisfied);

        SidereonProductIdentity open;
        OK(sidereon_data_product_identity_without_format_version(&c, &open));
        CHECK(open.has_format_version == 0 && open.format_version[0] == 0);
        CHECK(!strcmp(open.official_filename, o.official_filename));

        SidereonProductIdentity alternatives[4];
        size_t written = 0, required = 0;
        OK(sidereon_data_product_cache_lookup_alternatives(&o, NULL, 0, &written, &required));
        CHECK(written == 0 && required == products[i].alternatives);
        OK(sidereon_data_product_cache_lookup_alternatives(&o, alternatives, 4, &written,
                                                           &required));
        CHECK(written == required && alternatives[0].has_format_version == 1);
        CHECK(!strcmp(alternatives[0].format_version, products[i].first_alternative));
        OK(sidereon_data_product_cache_lookup_alternatives(&c, alternatives, 4, &written,
                                                           &required));
        CHECK(written == 1 && alternatives[0].has_format_version == 0);

        char root[64], path[1024], other[1024];
        OK(sidereon_data_product_cache_layout_root((uint8_t *)root, sizeof(root), &written,
                                                   &required));
        size_t root_len = written;
        CHECK(root_len == strlen("products/v1") && !memcmp(root, "products/v1", root_len));
        OK(sidereon_data_product_cache_relpath(&o, SIDEREON_DISTRIBUTION_SOURCE_DIRECT,
                                               (uint8_t *)path, sizeof(path) - 1, &written,
                                               &required));
        CHECK(written == required);
        path[written] = 0;
        CHECK(!memcmp(path, root, root_len) && path[root_len] == '/');
        size_t name_len = strlen(o.official_filename);
        CHECK(written > name_len && !strcmp(path + written - name_len, o.official_filename));
        OK(sidereon_data_product_cache_relpath(&c, SIDEREON_DISTRIBUTION_SOURCE_DIRECT,
                                               (uint8_t *)other, sizeof(other) - 1, &written,
                                               &required));
        other[written] = 0;
        CHECK(strcmp(path, other) != 0);

        c.format_version[0] = 0;
        REFUSED(sidereon_data_product_identity_is_satisfied_by(&o, &c, &satisfied));
        CHECK(!satisfied);
    }
}

int main(void) {
    addresses();
    sources_and_centers();
    common_issue();
    identities();
    puts("acquisition smoke passed");
    return 0;
}
