#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "ionex_reference.inc"
#include "pntpos_frequency.inc"

static double on_carrier(double dion, double freq) {
    RTKLIB_SCALE_IONOSPHERE
    return dion;
}

static int broadcast(void) {
    double pos[3] = {0}, azel[2], seconds, coeffs[8];
    while (scanf("%la %la %la %la %la", &pos[0], &pos[1], &azel[0], &azel[1], &seconds) == 5) {
        for (int i = 0; i < 8; ++i) {
            if (scanf("%la", &coeffs[i]) != 1) return 1;
        }
        pos[0] *= D2R;
        pos[1] *= D2R;
        azel[0] *= D2R;
        azel[1] *= D2R;
        double delay = ionmodel(gpst2time(0, seconds), coeffs, pos, azel);
        printf("%a %a\n", delay, on_carrier(delay, FREQ1_CMP));
    }
    return !feof(stdin);
}

static gtime_t j2000(void) {
    return epoch2time((double[]){2000, 1, 1, 12, 0, 0});
}

static int maps(nav_t *nav) {
    double pos[3] = {0}, azel[2], seconds, freq, delay, variance;
    int endpoint, clamp_lat;
    while (scanf("%la %la %la %la %la %la %d %d", &pos[0], &pos[1], &azel[0], &azel[1],
                 &seconds, &freq, &endpoint, &clamp_lat) == 8) {
        pos[0] *= D2R;
        pos[1] *= D2R;
        azel[0] *= D2R;
        azel[1] *= D2R;
        const gtime_t time = timeadd(j2000(), seconds);
        int ok = iontec(time, nav, pos, azel, 0, &delay, &variance);
        printf("%d ", ok);
        if (endpoint >= 0) {
            ok = iondelay(time, nav->tec + endpoint, pos, azel, 0, &delay, &variance);
        } else if (clamp_lat) {
            ok = iontec(time, nav, pos, azel, 4, &delay, &variance);
        }
        if (!ok) return 1;
        printf("%a\n", freq == FREQL1 ? delay : on_carrier(delay, freq));
    }
    return !feof(stdin);
}

static int fractional(void) {
    double vtec[2][4] = {{10, 10, 10, 10}, {20, 20, 20, 20}};
    float rms[4] = {0};
    tec_t tec[2];
    for (int i = 0; i < 2; ++i) {
        tec[i] = (tec_t){
            .time = timeadd(j2000(), 631108800.0 + 3600.0 * i),
            .ndata = {2, 2, 1}, .rb = 6371.0,
            .lats = {40.0, -40.0, -80.0}, .lons = {-20.0, 20.0, 40.0},
            .hgts = {450.0, 450.0, 0.0}, .data = vtec[i], .rms = rms,
        };
    }
    nav_t nav = {.nt = 2, .tec = tec};
    return maps(&nav);
}

int main(int argc, char **argv) {
    if (argc == 1) return broadcast();
    if (argc != 2) return 1;
    if (!strcmp(argv[1], "--fractional")) return fractional();
    nav_t nav = {0};
    readtec(argv[1], &nav, 0);
    if (nav.nt != 2) return 1;
    const int status = maps(&nav);
    for (int i = 0; i < nav.nt; ++i) {
        free(nav.tec[i].data);
        free(nav.tec[i].rms);
    }
    free(nav.tec);
    return status;
}
