#include <sidereon.h>
#include <stdio.h>
#include <string.h>

static int failure(const char *step) {
    char text[256];
    sidereon_last_error_message(text, sizeof text);
    fprintf(stderr, "Product cache %s failed. %s\n", step, text);
    return 1;
}

int main(int argc, char **argv) {
    SidereonProductIdentity identity;
    if (argc != 2 || sidereon_data_product_identity("cod", SIDEREON_PRODUCT_FAMILY_SP3,
            2026, 7, 12, NULL, NULL, &identity) != SIDEREON_STATUS_OK) return failure("identity");

    SidereonExactCache *cache = NULL;
    uint32_t source = SIDEREON_DISTRIBUTION_SOURCE_IN_MEMORY;
    SidereonStatus opened = sidereon_exact_cache_open(argv[1], &identity, source, 1000, &cache);
#ifdef _WIN32
    char text[256];
    sidereon_last_error_message(text, sizeof text);
    if (opened != SIDEREON_STATUS_INVALID_ARGUMENT || cache != NULL ||
        !strstr(text, "unsupported on this platform")) return failure("platform refusal");
    return 0;
#else
    if (opened != SIDEREON_STATUS_OK) return failure("open");
    SidereonExactCache *blocked = NULL;
    if (sidereon_exact_cache_open(argv[1], &identity, source, 0, &blocked) !=
        SIDEREON_STATUS_TIMEOUT || blocked != NULL) return failure("lock exclusion");

    const uint8_t product[] = "validated product", archive[] = "archive", provenance[] = "{}";
    SidereonExactCacheEntry *entry = NULL;
    if (sidereon_exact_cache_publish(cache, product, sizeof product - 1,
            archive, sizeof archive - 1, provenance, sizeof provenance - 1,
            &entry) != SIDEREON_STATUS_OK) return failure("publish");
    sidereon_exact_cache_entry_free(entry);
    sidereon_exact_cache_free(cache);

    bool hit = false;
    entry = NULL;
    if (sidereon_exact_cache_read_unlocked(argv[1], &identity, source, &hit, &entry) !=
        SIDEREON_STATUS_OK || !hit) return failure("read");
    uint8_t bytes[sizeof product];
    size_t written, required;
    SidereonStatus status = sidereon_exact_cache_entry_copy_bytes(entry,
        SIDEREON_EXACT_CACHE_COMPONENT_PRODUCT, bytes, sizeof bytes, &written, &required);
    sidereon_exact_cache_entry_free(entry);
    if (status != SIDEREON_STATUS_OK || written != sizeof product - 1 ||
        required != written || memcmp(bytes, product, written) != 0) return failure("bytes");
    return 0;
#endif
}
