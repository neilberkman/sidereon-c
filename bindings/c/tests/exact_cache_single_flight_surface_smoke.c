#include "sidereon.h"
#include "w6_exact_cache_pins.h"

#include <stdint.h>
#include <stdio.h>

static int check(int condition, const char *message) {
    if (!condition) {
        fprintf(stderr, "exact_cache_single_flight_surface_smoke: %s\n", message);
        return 1;
    }
    return 0;
}

int main(void) {
    struct SidereonExactCacheSingleFlightOptions options;
    enum SidereonStatus status =
        sidereon_exact_cache_single_flight_options_init(&options);
    if (check(status == SIDEREON_STATUS_OK,
              "single-flight options initialization must succeed") ||
        check(options.struct_size == sizeof(options),
              "single-flight options must carry their ABI size") ||
        check(options.abi_version ==
                  SIDEREON_EXACT_CACHE_SINGLE_FLIGHT_OPTIONS_ABI_VERSION,
              "single-flight options must carry their ABI version") ||
        /* The engine's ExactCacheSingleFlightOptions::default(), from
         * tests/valgen (w6_exact_cache). */
        check(options.poll_interval_ms == W6_EXACT_CACHE_POLL_INTERVAL_MS &&
                  options.heartbeat_interval_ms == W6_EXACT_CACHE_HEARTBEAT_INTERVAL_MS &&
                  options.liveness_timeout_ms == W6_EXACT_CACHE_LIVENESS_TIMEOUT_MS &&
                  options.wait_timeout_ms == W6_EXACT_CACHE_WAIT_TIMEOUT_MS,
              "single-flight options must expose engine defaults")) {
        return 1;
    }

    enum SidereonExactCacheOpenResult result =
        SIDEREON_EXACT_CACHE_OPEN_RESULT_OWNER;
    struct SidereonExactCacheEntry *entry =
        (struct SidereonExactCacheEntry *)(uintptr_t)1;
    struct SidereonExactCacheOwner *owner =
        (struct SidereonExactCacheOwner *)(uintptr_t)1;
    status = sidereon_exact_cache_open_single_flight(
        NULL,
        NULL,
        SIDEREON_DISTRIBUTION_SOURCE_IN_MEMORY,
        &options,
        &result,
        &entry,
        &owner);
    if (check(status == SIDEREON_STATUS_NULL_POINTER,
              "single-flight open must reject a null path") ||
        check(result == SIDEREON_EXACT_CACHE_OPEN_RESULT_HIT,
              "single-flight open must initialize its discriminant") ||
        check(entry == NULL && owner == NULL,
              "single-flight open must clear both handle outputs")) {
        return 1;
    }

    struct SidereonExactCacheEntry *published =
        (struct SidereonExactCacheEntry *)(uintptr_t)1;
    status = sidereon_exact_cache_owner_publish(
        NULL, NULL, 0, NULL, 0, NULL, 0, &published);
    if (check(status == SIDEREON_STATUS_NULL_POINTER && published == NULL,
              "owner publish must reject null and clear its output") ||
        check(sidereon_exact_cache_owner_heartbeat(NULL) ==
                  SIDEREON_STATUS_NULL_POINTER,
              "owner heartbeat must reject a null handle") ||
        check(sidereon_exact_cache_single_flight_options_init(NULL) ==
                  SIDEREON_STATUS_NULL_POINTER,
              "single-flight options init must reject null")) {
        return 1;
    }

    struct SidereonExactCacheFlight *flight =
        (struct SidereonExactCacheFlight *)(uintptr_t)1;
    if (check(sidereon_exact_cache_flight_begin(
                  NULL, NULL, SIDEREON_DISTRIBUTION_SOURCE_IN_MEMORY, NULL, NULL,
                  false, &flight) == SIDEREON_STATUS_NULL_POINTER &&
                  flight == NULL,
              "flight begin must reject a null path and clear its output")) {
        return 1;
    }
    enum SidereonExactCacheFlightStep step = SIDEREON_EXACT_CACHE_FLIGHT_STEP_OTHER;
    uint64_t wait_ns = 1;
    entry = (struct SidereonExactCacheEntry *)(uintptr_t)1;
    owner = (struct SidereonExactCacheOwner *)(uintptr_t)1;
    if (check(sidereon_exact_cache_flight_poll(NULL, &step, &entry, &owner, &wait_ns) ==
                      SIDEREON_STATUS_NULL_POINTER &&
                  entry == NULL && owner == NULL && wait_ns == 0,
              "flight poll must reject null and clear its outputs")) {
        return 1;
    }

    struct SidereonExactCachePruneOptions prune;
    struct SidereonExactCachePruneReport *report =
        (struct SidereonExactCachePruneReport *)(uintptr_t)1;
    if (check(sidereon_exact_cache_prune_options_init(&prune) == SIDEREON_STATUS_OK &&
                  prune.struct_size == sizeof(prune) &&
                  prune.abi_version == SIDEREON_EXACT_CACHE_PRUNE_OPTIONS_ABI_VERSION,
              "prune options must carry their ABI size and version") ||
        check(!prune.has_max_age && !prune.has_max_total_bytes && !prune.dry_run &&
                  prune.path_grace_ms > 0,
              "prune options must start without a limit") ||
        check(sidereon_exact_cache_prune("no-such-cache", &prune, &report) ==
                      SIDEREON_STATUS_INVALID_ARGUMENT &&
                  report == NULL,
              "prune without a limit must be refused")) {
        return 1;
    }
    prune.has_max_total_bytes = true;
    struct SidereonExactCachePruneSummary summary;
    if (check(sidereon_exact_cache_prune("no-such-cache", &prune, &report) ==
                  SIDEREON_STATUS_OK,
              "a missing cache root must be an empty cache") ||
        check(sidereon_exact_cache_prune_report_summary(report, &summary) ==
                      SIDEREON_STATUS_OK &&
                  summary.entries_seen == 0 && summary.item_count == 0 &&
                  summary.untouched_count == 0,
              "a missing cache root must give an empty report")) {
        sidereon_exact_cache_prune_report_free(report);
        return 1;
    }
    sidereon_exact_cache_prune_report_free(report);
    sidereon_exact_cache_prune_report_free(NULL);
    sidereon_exact_cache_flight_free(NULL);

    sidereon_exact_cache_owner_free(NULL);
    puts("exact_cache_single_flight_surface_smoke: OK");
    return 0;
}
