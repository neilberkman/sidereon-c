#include "sidereon.h"

#include <math.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static void check(bool cond, const char *label) {
    if (!cond) {
        char errbuf[512];
        errbuf[0] = '\0';
        sidereon_last_error_message(errbuf, sizeof(errbuf));
        fprintf(stderr, "FAIL: %s (last_error=%s)\n", label, errbuf);
        exit(1);
    }
}

static uint8_t *read_file_bytes(const char *path, size_t *out_len) {
    FILE *f = fopen(path, "rb");
    check(f != NULL, "fopen fixture");
    check(fseek(f, 0, SEEK_END) == 0, "fseek end");
    long sz = ftell(f);
    check(sz > 0, "ftell positive");
    check(fseek(f, 0, SEEK_SET) == 0, "fseek start");
    uint8_t *buf = (uint8_t *)malloc((size_t)sz);
    check(buf != NULL, "malloc fixture");
    check(fread(buf, 1, (size_t)sz, f) == (size_t)sz, "fread fixture");
    fclose(f);
    *out_len = (size_t)sz;
    return buf;
}

static void check_engine_error_contains(
    enum SidereonEngineErrorFamily expected_family,
    const char *needle,
    const char *label
) {
    struct SidereonEngineErrorInfo info;
    check(sidereon_last_engine_error_info(&info) == SIDEREON_STATUS_OK, label);
    check(info.family == expected_family, label);
    check(info.payload_len > 0, label);
    char *buf = (char *)malloc(info.payload_len + 1);
    check(buf != NULL, "malloc error payload");
    size_t written = 0;
    size_t required = 0;
    check(
        sidereon_last_engine_error_payload(
            (uint8_t *)buf,
            info.payload_len,
            &written,
            &required
        ) == SIDEREON_STATUS_OK,
        label
    );
    check(written == info.payload_len && required == info.payload_len, label);
    buf[written] = '\0';
    check(strstr(buf, needle) != NULL, label);
    free(buf);
}

int main(int argc, char **argv) {
    check(argc == 7, "usage: body_frames_smoke <moon440.bpc> <moon421.bpc> <earth.bpc> <t3.bpc> <t20.bpc> <de440s.bsp>");
    const char *moon440_path = argv[1];
    const char *moon421_path = argv[2];
    const char *earth_path = argv[3];
    const char *t3_path = argv[4];
    const char *t20_path = argv[5];
    const char *bsp_path = argv[6];

    check(SIDEREON_NAIF_MOON_ID == 301, "NAIF Moon ID constant");
    check(SIDEREON_MOON_MEAN_RADIUS_KM == 1737.4, "Moon mean radius constant");
    check(SIDEREON_MOON_PA_DE421_FRAME_ID == 31006, "Moon PA DE421 frame ID constant");
    check(SIDEREON_MOON_ME_DE421_FRAME_ID == 31007, "Moon ME DE421 frame ID constant");
    check(SIDEREON_MOON_PA_DE440_FRAME_ID == 31008, "Moon PA DE440 frame ID constant");
    check(SIDEREON_MOON_ME_DE440_ME421_FRAME_ID == 31009, "Moon ME DE440 frame ID constant");
    check(SIDEREON_BODY_OBSERVE_OPTIONS_V1_ABI == 1, "BodyObserveOptionsV1 ABI constant");
    check(SIDEREON_IAU_BODY_COUNT == 61, "IAU body count constant");

    /* IAU body catalog and orientations */
    size_t written = 0;
    size_t required = 0;
    check(sidereon_iau_body_all(NULL, 0, &written, &required) == SIDEREON_STATUS_OK, "iau_body_all count");
    check(required == SIDEREON_IAU_BODY_COUNT, "iau_body_all count value");
    uint32_t all_bodies[SIDEREON_IAU_BODY_COUNT];
    check(sidereon_iau_body_all(all_bodies, SIDEREON_IAU_BODY_COUNT, &written, &required) == SIDEREON_STATUS_OK, "iau_body_all copy");
    check(written == SIDEREON_IAU_BODY_COUNT, "iau_body_all written");

    uint32_t mars_code = 0;
    check(sidereon_iau_body_from_naif_id(499, &mars_code) == SIDEREON_STATUS_OK, "Mars NAIF lookup");
    check(mars_code == SIDEREON_IAU_BODY_MARS, "Mars code");

    struct SidereonIauBodyInfo mars_info;
    check(sidereon_iau_body_info(mars_code, &mars_info) == SIDEREON_STATUS_OK, "Mars info");
    check(mars_info.naif_id == 499, "Mars NAIF ID");
    check(strcmp(mars_info.name, "Mars") == 0, "Mars name");
    check(strcmp(mars_info.iau_frame_name, "IAU_MARS") == 0, "Mars frame name");
    check(!mars_info.is_retrograde, "Mars prograde");
    check(mars_info.positive_longitude_sense == SIDEREON_POSITIVE_LONGITUDE_SENSE_WEST, "Mars west sense");

    double et = 755000000.5;
    struct SidereonIauOrientationAngles mars_angles;
    check(sidereon_iau_orientation_angles(mars_code, et, &mars_angles) == SIDEREON_STATUS_OK, "Mars IAU angles");
    check(mars_angles.prime_meridian_rate_rad_s > 0.0, "Mars prograde rate");

    struct SidereonBodyOrientation *mars_orient = NULL;
    check(sidereon_iau_orientation(mars_code, et, &mars_orient) == SIDEREON_STATUS_OK && mars_orient != NULL, "Mars orientation");

    struct SidereonBodyOrientationInfo oinfo;
    check(sidereon_body_orientation_info(mars_orient, &oinfo) == SIDEREON_STATUS_OK, "Mars orientation info");
    check(oinfo.frame.kind == SIDEREON_BODY_FIXED_FRAME_KIND_IAU && oinfo.frame.body_id == 499, "Mars orientation frame");

    double st6[36];
    double av_icrf[3];
    double av_fixed[3];
    check(sidereon_body_orientation_state_transform_6x6(mars_orient, st6) == SIDEREON_STATUS_OK, "Mars 6x6");
    check(sidereon_body_orientation_angular_velocity_icrf_rad_s(mars_orient, av_icrf) == SIDEREON_STATUS_OK, "Mars av ICRF");
    check(sidereon_body_orientation_angular_velocity_fixed_rad_s(mars_orient, av_fixed) == SIDEREON_STATUS_OK, "Mars av fixed");

    /* Frame-tagged position/state transform and mismatch rejection */
    struct SidereonBodyFixedFrame mars_frame;
    struct SidereonBodyFixedFrame moon_frame;
    check(sidereon_body_fixed_frame_iau(SIDEREON_IAU_BODY_MARS, &mars_frame) == SIDEREON_STATUS_OK, "Mars frame");
    check(sidereon_body_fixed_frame_iau(SIDEREON_IAU_BODY_MOON, &moon_frame) == SIDEREON_STATUS_OK, "Moon frame");
    int32_t center_id = 0;
    check(sidereon_body_fixed_frame_center_body_id(&mars_frame, &center_id) == SIDEREON_STATUS_OK && center_id == 499, "Mars center ID");

    double r_mars[3] = {3396.19, 0.0, 0.0};
    struct SidereonBodyFixedPositionKm mars_pos;
    struct SidereonBodyFixedPositionKm moon_pos;
    struct SidereonBodyInertialPositionKm mars_icrf;
    check(sidereon_body_fixed_position_km_new(&mars_frame, r_mars, &mars_pos) == SIDEREON_STATUS_OK, "Mars fixed pos");
    check(sidereon_body_fixed_position_km_new(&moon_frame, r_mars, &moon_pos) == SIDEREON_STATUS_OK, "Moon fixed pos");
    check(sidereon_body_orientation_body_fixed_to_icrf_position(mars_orient, &mars_pos, &mars_icrf) == SIDEREON_STATUS_OK, "Mars to ICRF");
    check(mars_icrf.center_body_id == 499, "Mars ICRF center");
    check(
        sidereon_body_orientation_body_fixed_to_icrf_position(mars_orient, &moon_pos, &mars_icrf) == SIDEREON_STATUS_INVALID_ARGUMENT,
        "Moon pos in Mars orientation refused"
    );
    check_engine_error_contains(SIDEREON_ENGINE_ERROR_FAMILY_BODY_FRAME, "\"frame_mismatch\"", "frame mismatch payload");

    /* Binary PCK kernels (Type 2, Type 3, Type 20, ECLIPJ2000, multi-kernel pool) and Moon PA/ME */
    struct SidereonBinaryPck *pck440 = NULL;
    struct SidereonBinaryPck *pck_earth = NULL;
    struct SidereonBinaryPck *pck_t3 = NULL;
    struct SidereonBinaryPck *pck_t20 = NULL;
    check(sidereon_binary_pck_load(moon440_path, &pck440) == SIDEREON_STATUS_OK, "load moon440.bpc");
    check(sidereon_binary_pck_load(earth_path, &pck_earth) == SIDEREON_STATUS_OK, "load earth.bpc");
    check(sidereon_binary_pck_load(t3_path, &pck_t3) == SIDEREON_STATUS_OK, "load t3.bpc");
    check(sidereon_binary_pck_load(t20_path, &pck_t20) == SIDEREON_STATUS_OK, "load t20.bpc");

    struct SidereonDafFileRecord daf_rec;
    check(sidereon_binary_pck_file_record(pck440, &daf_rec) == SIDEREON_STATUS_OK, "PCK file record");
    check(strcmp(daf_rec.id_word, "DAF/PCK") == 0, "PCK id_word");
    check(daf_rec.byte_order == SIDEREON_DAF_BYTE_ORDER_LITTLE_ENDIAN, "PCK byte order");

    struct SidereonPckTransform earth_raw;
    struct SidereonPckTransform earth_j2000;
    check(sidereon_binary_pck_raw_transform(pck_earth, 3000, et, &earth_raw) == SIDEREON_STATUS_OK, "Earth raw PCK");
    check(earth_raw.base_frame_id == 17, "Earth native ECLIPJ2000");
    check(sidereon_binary_pck_transform_from_inertial_frame(pck_earth, 3000, 1, et, &earth_j2000) == SIDEREON_STATUS_OK, "Earth J2000 PCK");
    check(earth_j2000.base_frame_id == 1, "Earth rotated to J2000");

    struct SidereonBinaryPckKernels *pool = NULL;
    check(sidereon_binary_pck_kernels_new(&pool) == SIDEREON_STATUS_OK, "PCK pool new");
    check(sidereon_binary_pck_kernels_load(pool, moon421_path) == SIDEREON_STATUS_OK, "PCK pool load 421");
    check(sidereon_binary_pck_kernels_push(pool, pck440) == SIDEREON_STATUS_OK, "PCK pool push 440");
    size_t pool_len = 0;
    check(sidereon_binary_pck_kernels_len(pool, &pool_len) == SIDEREON_STATUS_OK && pool_len == 2, "PCK pool len");

    struct SidereonBodyOrientation *moon_pa = NULL;
    struct SidereonBodyOrientation *moon_me = NULL;
    struct SidereonBodyOrientation *moon_me2 = NULL;
    check(sidereon_moon_pa_orientation_from_kernels(pool, SIDEREON_MOON_FRAME_SERIES_DE440, et, &moon_pa) == SIDEREON_STATUS_OK, "Moon PA orient");
    check(sidereon_moon_me_orientation_from_kernels(pool, SIDEREON_MOON_FRAME_SERIES_DE440, et, &moon_me) == SIDEREON_STATUS_OK, "Moon ME orient");
    check(sidereon_moon_pa_to_me_orientation(moon_pa, &moon_me2) == SIDEREON_STATUS_OK, "Moon PA->ME orient");

    /* Apollo 11 Tranquility Base Sun observation + SPK observation + speed limit error */
    struct SidereonBodyEllipsoid moon_ell;
    check(sidereon_body_ellipsoid_from_iau_body(SIDEREON_IAU_BODY_MOON, &moon_ell) == SIDEREON_STATUS_OK, "Moon ellipsoid");
    struct SidereonPlanetographicPosition site;
    check(
        sidereon_planetographic_from_degrees(
            23.47315,
            0.67416,
            0.0,
            SIDEREON_POSITIVE_LONGITUDE_SENSE_EAST,
            &site
        ) == SIDEREON_STATUS_OK,
        "Apollo 11 site"
    );
    struct SidereonBodyFixedFrame moon_me_frame;
    check(sidereon_body_fixed_frame_moon_me(SIDEREON_MOON_FRAME_SERIES_DE440, &moon_me_frame) == SIDEREON_STATUS_OK, "Moon ME frame");
    struct SidereonBodySurfaceObserver observer;
    check(
        sidereon_body_surface_observer_from_planetographic(&moon_me_frame, &moon_ell, &site, &observer) == SIDEREON_STATUS_OK,
        "Moon surface observer"
    );

    size_t bsp_len = 0;
    uint8_t *bsp_bytes = read_file_bytes(bsp_path, &bsp_len);
    struct SidereonSpk *spk = NULL;
    check(sidereon_spk_load(bsp_bytes, bsp_len, &spk) == SIDEREON_STATUS_OK, "load de440s excerpt");
    free(bsp_bytes);

    struct SidereonBodyObserveOptionsV1 opts = sidereon_body_observe_options_v1_default();
    struct SidereonBodySurfaceObservation obs;
    check(
        sidereon_observe_from_body_surface_spk(&observer, moon_me, spk, 399, &opts, &obs) == SIDEREON_STATUS_OK,
        "observe Earth from Moon via SPK"
    );
    check(obs.light_time_s > 1.0 && obs.light_time_s < 2.0, "Earth-Moon light time");

    const struct SidereonSpk *stack[1] = { spk };
    struct SidereonBodySurfaceObservation obs_stack;
    check(
        sidereon_observe_from_body_surface_spk_kernels(&observer, moon_me, stack, 1, 399, &opts, &obs_stack) == SIDEREON_STATUS_OK,
        "observe Earth from Moon via SPK stack"
    );
    check(obs_stack.light_time_s == obs.light_time_s, "SPK stack matches single SPK");

    /* Apollo 11 direct barycentric observation check + speed limit error check */
    struct SidereonBodyOrientation *apollo_orient = NULL;
    check(sidereon_iau_orientation(SIDEREON_IAU_BODY_MOON, -960910900.3, &apollo_orient) == SIDEREON_STATUS_OK, "Apollo IAU Moon orient");
    struct SidereonBodySurfaceObserver apollo_obs;
    check(
        sidereon_body_surface_observer_from_planetographic(&moon_frame, &moon_ell, &site, &apollo_obs) == SIDEREON_STATUS_OK,
        "Apollo IAU observer"
    );
    double m_pos[3] = {72446925.453, -122657079.996, -53207726.861};
    double m_vel[3] = {25.931286, 12.025027, 5.122916};
    double s_pos[3] = {671989.003, 132317.495, 47411.294};
    double s_vel[3] = {-0.000876, 0.008888, 0.003830};
    struct SidereonBodySurfaceObservation apollo_res;
    check(
        sidereon_observe_from_body_surface_direct(
            &apollo_obs,
            apollo_orient,
            m_pos,
            m_vel,
            s_pos,
            s_vel,
            s_pos,
            &opts,
            &apollo_res
        ) == SIDEREON_STATUS_OK,
        "Apollo 11 Sun direct observe"
    );
    check(fabs(apollo_res.look_angle.azimuth_deg - 88.805) < 0.01, "Apollo 11 Sun azimuth");
    check(fabs(apollo_res.look_angle.elevation_deg - 10.702) < 0.01, "Apollo 11 Sun elevation");

    double too_fast[3] = {150000.0, 0.0, 0.0};
    check(
        sidereon_observe_from_body_surface_direct(
            &apollo_obs,
            apollo_orient,
            m_pos,
            too_fast,
            s_pos,
            s_vel,
            NULL,
            &opts,
            &apollo_res
        ) == SIDEREON_STATUS_INVALID_ARGUMENT,
        "speed limit refusal"
    );
    check_engine_error_contains(
        SIDEREON_ENGINE_ERROR_FAMILY_BODY_OBSERVE,
        "\"observer_speed_exceeds_limit\"",
        "speed limit JSON payload"
    );

    /* Sub-observer point and illumination angles */
    struct SidereonBodyFixedPositionKm orbiter;
    double orb_xyz[3] = {2500.0, 300.0, -400.0};
    check(sidereon_body_fixed_position_km_new(&moon_frame, orb_xyz, &orbiter) == SIDEREON_STATUS_OK, "orbiter pos");
    struct SidereonSubPointResult sub;
    check(
        sidereon_sub_observer_point_on_body(&moon_ell, &orbiter, SIDEREON_SUB_POINT_METHOD_NEAR_POINT, &sub) == SIDEREON_STATUS_OK,
        "sub-observer near point"
    );
    struct SidereonBodyFixedPositionKm sun_fixed;
    double sun_xyz[3] = {1.5e8, 0.0, 2.0e7};
    check(sidereon_body_fixed_position_km_new(&moon_frame, sun_xyz, &sun_fixed) == SIDEREON_STATUS_OK, "sun fixed pos");
    struct SidereonIlluminationAngles illum;
    check(
        sidereon_surface_illumination_angles(&moon_ell, &sub.surface_point, &orbiter, &sun_fixed, &illum) == SIDEREON_STATUS_OK,
        "surface illumination angles"
    );
    check(illum.phase_deg >= 0.0 && illum.phase_deg <= 180.0, "phase deg range");

    sidereon_body_orientation_free(apollo_orient);
    sidereon_spk_free(spk);
    sidereon_body_orientation_free(moon_me2);
    sidereon_body_orientation_free(moon_me);
    sidereon_body_orientation_free(moon_pa);
    sidereon_binary_pck_kernels_free(pool);
    sidereon_binary_pck_free(pck_t20);
    sidereon_binary_pck_free(pck_t3);
    sidereon_binary_pck_free(pck_earth);
    sidereon_binary_pck_free(pck440);
    sidereon_body_orientation_free(mars_orient);
    sidereon_body_orientation_free(NULL);
    sidereon_binary_pck_free(NULL);
    sidereon_binary_pck_kernels_free(NULL);

    printf("body_frames_smoke: ok\n");
    return 0;
}
