#include <sidereon.h>
#include <stdio.h>
#include <string.h>

#include "../prop_fixture.h"

int main(void) {
    SidereonTle *tle = NULL;
    SidereonTlePropagation *arc = NULL;
    SidereonTemeState states[PROP_EPOCH_COUNT];
    size_t written, required;
    if (sidereon_tle_load(PROP_TLE_LINE1, PROP_TLE_LINE2, PROP_TLE_OPSMODE, &tle) !=
        SIDEREON_STATUS_OK) return 1;
    SidereonStatus status = sidereon_tle_propagate(tle, PROP_EPOCHS_UNIX_US, PROP_EPOCH_COUNT, &arc);
    sidereon_tle_free(tle);
    if (status != SIDEREON_STATUS_OK) return 2;
    status = sidereon_tle_propagation_states(arc, states, PROP_EPOCH_COUNT, &written, &required);
    sidereon_tle_propagation_free(arc);
    if (status != SIDEREON_STATUS_OK || written != PROP_EPOCH_COUNT || required != written) return 3;
    for (size_t i = 0; i < written; ++i) {
        const double *xyz = states[i].position_km;
        printf("TEME %.17g %.17g %.17g\n", xyz[0], xyz[1], xyz[2]);
        if (memcmp(xyz, PROP_TEME_POSITION_BITS[i], sizeof(states[i].position_km)) ||
            memcmp(states[i].velocity_km_s, PROP_TEME_VELOCITY_BITS[i],
                   sizeof(states[i].velocity_km_s))) return 4;
    }
    return 0;
}
