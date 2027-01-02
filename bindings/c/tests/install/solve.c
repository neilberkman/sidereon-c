#include <sidereon.h>
#include <stdio.h>
#include <string.h>

#include "../spp_fixture.h"

static double number(uint64_t bits) {
    double value;
    memcpy(&value, &bits, sizeof(value));
    return value;
}

int main(void) {
    FILE *file = fopen(SPP_SP3_FILE, "rb");
    if (!file || fseek(file, 0, SEEK_END) != 0) return 1;
    long length = ftell(file);
    if (length <= 0) return 1;
    rewind(file);
    uint8_t *data = (uint8_t *)malloc((size_t)length);
    if (!data || fread(data, 1, (size_t)length, file) != (size_t)length) return 1;
    fclose(file);
    SidereonSp3 *sp3 = NULL;
    if (sidereon_sp3_load(data, (size_t)length, &sp3) != SIDEREON_STATUS_OK) return 2;
    free(data);

    SidereonObservation obs[SPP_OBS_COUNT];
    for (size_t i = 0; i < SPP_OBS_COUNT; ++i) {
        obs[i].sat_id = SPP_SAT_IDS[i];
        obs[i].pseudorange_m = number(SPP_PSEUDORANGE_BITS[i]);
    }
    SidereonSppInputs inputs;
    if (sidereon_spp_inputs_init(&inputs) != SIDEREON_STATUS_OK) return 3;
    inputs.observations = obs;
    inputs.observation_count = SPP_OBS_COUNT;
    inputs.t_rx_j2000_s = number(SPP_T_RX_J2000_S_BITS);
    inputs.t_rx_second_of_day_s = number(SPP_T_RX_SOD_S_BITS);
    inputs.day_of_year = number(SPP_DOY_BITS);
    memcpy(inputs.initial_guess, SPP_INITIAL_GUESS_BITS, sizeof(inputs.initial_guess));
    inputs.ionosphere = false;
    inputs.troposphere = false;
    inputs.pseudorange_code = SIDEREON_PSEUDORANGE_CODE_SINGLE_FREQUENCY;

    SidereonSppSolution *solution = NULL;
    double xyz[3];
    if (sidereon_solve_spp(sp3, &inputs, &solution) != SIDEREON_STATUS_OK ||
        sidereon_spp_solution_position(solution, xyz, 3) != SIDEREON_STATUS_OK) return 4;
    sidereon_spp_solution_free(solution);
    sidereon_sp3_free(sp3);
    printf("Position %.17g %.17g %.17g\n", xyz[0], xyz[1], xyz[2]);
    return memcmp(xyz, SPP_EXPECTED_X_BITS, sizeof(xyz)) != 0;
}
