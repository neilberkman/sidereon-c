#!/usr/bin/env python3
"""Check that refused calls leave no output of the C interface unwritten.

The public header is the table: every exported function with an output takes
part. A generated C program calls each one with null inputs, with every length
and count argument from 0 to 3, first with every output present and then with
one output after the other null, and with zero scalars and scalars out of range
(NaN and the largest integer).

Every output has exactly the size the call may write. It ends at a page without
access, and the bytes in front of it are checked too, so a write outside of it
is found. Each call runs with two fill patterns. A byte that shows the pattern
in both runs was not written; after a call that returns a failure status, no
output that was passed may have such a byte, padding aside.

A status inside an output must not say success after a refused call; SUCCESS
lists the values.

Buffers that a length argument follows are left alone by most refused calls;
only those listed in ELEMENTS are cleared.

The calls above are refused for their inputs, before an output has a value. A
call that is refused later, because a list has no room, is checked in the
sources: a function that hands out a list writes a value to its other outputs
only after the list, and one that hands out several checks the room of each
before it writes the first.
"""

from __future__ import annotations

import argparse
import re
import subprocess
import sys
from pathlib import Path

# Outputs of more than one element, by their number of elements. `n` is the
# value of every length and count argument of the call.
ELEMENTS = {
    "2": {
        "sidereon_tai_to_utc_jd": "out_jd",
        "sidereon_utc_to_tai_jd": "out_jd",
    },
    "3": {
        "sidereon_apparent_geocentric": "out_position_m",
        "sidereon_earth_orientation_gcrf_to_itrf_state_km": "out_position_km out_velocity_km_s",
        "sidereon_earth_orientation_itrf_to_gcrf_state_km": "out_position_km out_velocity_km_s",
        "sidereon_frame_gcrs_to_teme": "out_position_km out_velocity_km_s",
        "sidereon_iers2010_earth_orientation_provider_gcrf_to_itrf_state_km_at_tdb_seconds":
            "out_position_km out_velocity_km_s",
        "sidereon_iers2010_earth_orientation_provider_itrf_to_gcrf_state_km_at_tdb_seconds":
            "out_position_km out_velocity_km_s",
        "sidereon_sbas_geo_state_at": "out_position_ecef_m",
        "sidereon_reduced_orbit_piecewise_position_velocity_with_validity":
            "out_position_m out_velocity_m_s",
        "sidereon_reduced_orbit_piecewise_position_with_validity": "out_position_m",
        "sidereon_reduced_orbit_position_velocity_with_validity": "out_position_m out_velocity_m_s",
        "sidereon_reduced_orbit_position_with_validity": "out_position_m",
        "sidereon_antenna_pco": "out_neu",
        "sidereon_body_ellipsoid_nearest_point": "out_nearest_km",
        "sidereon_body_ellipsoid_surface_intercept": "out_point_km",
        "sidereon_body_ellipsoid_surface_normal": "out_normal",
        "sidereon_body_ellipsoid_surface_point_at_direction": "out_surface_km",
        "sidereon_body_orientation_angular_velocity_fixed_rad_s": "out_rad_s",
        "sidereon_body_orientation_angular_velocity_icrf_rad_s": "out_rad_s",
        "sidereon_body_surface_observer_surface_normal": "out_normal",
        "sidereon_broadcast_ephemeris_state_by_iode_at": "out_position_ecef_m",
        "sidereon_broadcast_observable_state": "out_position_ecef_m",
        "sidereon_broadcast_record_velocity_at_epoch_queries": "out_velocity_ecef_m_s",
        "sidereon_broadcast_sbas_record_position_clock": "out_position_ecef_m",
        "sidereon_broadcast_velocity_selected_at_epoch_query": "out_velocity_ecef_m_s",
        "sidereon_cdm_object_state": "out_position out_velocity",
        "sidereon_coe2rv": "out_r_km out_v_km_s",
        "sidereon_drag_force_acceleration": "out_accel_km_s2",
        "sidereon_earth_orientation_itrf_to_gcrf_position_m": "out_position_gcrf_m",
        "sidereon_empirical_harmonic_all": "out",
        "sidereon_eq2rv": "out_r_km out_v_km_s",
        "sidereon_force_j2_acceleration": "out_accel",
        "sidereon_force_twobody_acceleration": "out_accel",
        "sidereon_frame_gcrs_to_itrs": "out_position_km",
        "sidereon_frame_gcrs_to_itrs_with_polar_motion": "out_position_km",
        "sidereon_frame_gcrs_to_mean_of_date_vector": "out_vector",
        "sidereon_frame_gcrs_to_topocentric": "out_topocentric",
        "sidereon_frame_geocentric_east": "out_east",
        "sidereon_frame_geocentric_neu_basis": "out_north out_east out_up",
        "sidereon_frame_geocentric_up": "out_up",
        "sidereon_frame_geodetic_from_ecef_proj": "out_geodetic",
        "sidereon_frame_geodetic_to_itrs": "out_position_km",
        "sidereon_frame_itrs_to_gcrs": "out_position_km",
        "sidereon_frame_itrs_to_gcrs_with_polar_motion": "out_position_km",
        "sidereon_frame_itrs_to_geodetic": "out_geodetic",
        "sidereon_frame_itrs_to_topocentric_skyfield": "out_topocentric",
        "sidereon_frame_mat3_vec3_mul": "out",
        "sidereon_frame_mean_of_date_to_gcrs_vector": "out_vector",
        "sidereon_frame_teme_to_gcrs": "out_position_km out_velocity_km_s",
        "sidereon_geodetic_motion_field_common_mode": "out_common_mode",
        "sidereon_iau2006_rotation_to_gcrs": "out_vector",
        "sidereon_iau2006_rotation_to_itrs": "out_vector",
        "sidereon_iers2010_earth_orientation_provider_itrf_to_gcrf_position_m_at_tdb_seconds":
            "out_position_gcrf_m",
        "sidereon_iers2010_earth_orientation_provider_itrf_to_gcrf_position_m_at_utc_mjd":
            "out_position_gcrf_m",
        "sidereon_inertial_attitude_yaw_pitch_roll": "out_yaw_pitch_roll_rad",
        "sidereon_inertial_gravity_ecef": "out_gravity_ecef_mps2",
        "sidereon_iod_gauss_angles": "out_position_km out_velocity_km_s",
        "sidereon_iod_gibbs": "out_v2_km_s",
        "sidereon_iod_hgibbs": "out_v2_km_s",
        "sidereon_lambert_battin": "out_v1_km_s out_v2_km_s",
        "sidereon_mee2rv": "out_r_km out_v_km_s",
        "sidereon_ocean_tide_loading": "out_m",
        "sidereon_ocean_tide_loading_arg2": "out_m",
        "sidereon_ocean_tide_loading_rtklib": "out_m",
        "sidereon_ppp_velocity_solution_values": "out_velocity_m_s",
        "sidereon_precise_artifact_source_velocity_selected_at_epoch_query":
            "out_velocity_ecef_m_s",
        "sidereon_precise_ephemeris_samples_velocity_selected_at_epoch_query":
            "out_velocity_ecef_m_s",
        "sidereon_precise_interpolant_velocity_selected_at_epoch_query": "out_velocity_ecef_m_s",
        "sidereon_reduced_orbit_piecewise_position_velocity": "out_pos out_vel",
        "sidereon_reduced_orbit_position_velocity": "out_pos out_vel",
        "sidereon_reduced_orbit_position_velocity_gcrs_at_offset":
            "out_position_m out_velocity_m_s",
        "sidereon_rtn_axis_all": "out",
        "sidereon_sagnac_rotate_ecef_m": "out_position_ecef_m",
        "sidereon_satellite_metadata_center_of_mass_at": "out_position_m",
        "sidereon_sbas_corrected_state": "out_position_ecef_m",
        "sidereon_sbas_velocity_selected_at_epoch_query": "out_velocity_ecef_m_s",
        "sidereon_solid_earth_pole_tide": "out_m",
        "sidereon_solid_earth_tide": "out_m",
        "sidereon_solid_earth_tide_with_constants": "out_displacement_ecef_m",
        "sidereon_sp3_observable_state": "out_position_ecef_m",
        "sidereon_sp3_velocity_selected_at_epoch_query": "out_velocity_ecef_m_s",
        "sidereon_ssr_corrected_state": "out_position_ecef_m",
        "sidereon_ssr_velocity_selected_at_epoch_query": "out_velocity_ecef_m_s",
        "sidereon_sun_moon_ecef": "out_sun_m out_moon_m",
        "sidereon_sun_moon_ecef_with_polar_motion": "out_sun_m out_moon_m",
        "sidereon_sun_moon_eci": "out_sun_m out_moon_m",
    },
    "4": {
        "sidereon_encounter_plane_covariance": "out",
        "sidereon_inertial_imu_spec_bias_statistics": "out_values",
    },
    "5": {
        "sidereon_clock_power_law_noise_fit_coefficients": "out_coefficients",
        "sidereon_lunisolar_fundamental_arguments": "out_arguments_rad",
        "sidereon_nutation_fundamental_arguments": "out",
    },
    "6": {
        "sidereon_cdm_object_state": "out_covariance_rtn",
        "sidereon_tle_encode_catalog_number": "out",
    },
    "7": {
        "sidereon_ecom2_d2b1_coefficients_to_array": "out",
        "sidereon_space_weather_table_ap_array_at": "out_ap_array",
    },
    "9": {
        "sidereon_dop_ecef_to_enu_rotation": "out_rotation",
        "sidereon_dop_rotate_covariance_ecef_to_enu": "out_covariance_enu_m2",
        "sidereon_ecom1_coefficients_to_array": "out",
        "sidereon_ecom2_d4b1_coefficients_to_array": "out",
        "sidereon_frame_gcrs_to_itrs_matrix": "out_matrix",
        "sidereon_frame_gcrs_to_itrs_matrix_with_polar_motion": "out_matrix",
        "sidereon_frame_gcrs_to_mean_of_date_matrix": "out_matrix",
        "sidereon_frame_gcrs_to_true_of_date_matrix": "out_matrix",
        "sidereon_frame_itrs_to_gcrs_matrix": "out_matrix",
        "sidereon_frame_itrs_to_gcrs_matrix_with_polar_motion": "out_matrix",
        "sidereon_frame_mean_of_date_to_gcrs_matrix": "out_matrix",
        "sidereon_frame_mean_of_date_to_itrs_matrix": "out_matrix",
        "sidereon_frame_mean_of_date_to_itrs_matrix_with_polar_motion": "out_matrix",
        "sidereon_frame_polar_motion_matrix": "out_matrix",
        "sidereon_frame_teme_to_gcrs_matrix": "out_matrix",
        "sidereon_iau2006_rotation_cirs_to_itrs_matrix": "out_matrix",
        "sidereon_iau2006_rotation_gcrs_to_cirs_matrix": "out_matrix",
        "sidereon_inertial_quaternion_to_dcm": "out",
        "sidereon_inertial_reorthonormalize_dcm": "out",
        "sidereon_inertial_rodrigues_delta_dcm": "out_dcm",
        "sidereon_moon_me_to_pa_matrix": "out_matrix",
        "sidereon_moon_pa_to_me_matrix": "out_matrix",
        "sidereon_nutation_matrix": "out_matrix",
        "sidereon_precession_icrs_to_j2000_matrix": "out_matrix",
        "sidereon_precession_matrix": "out_matrix",
        "sidereon_rtn_to_eci_covariance": "out_cov_eci",
        "sidereon_spk_inertial_frame_rotation": "out_matrix",
        "sidereon_tca_teme_to_gcrs_position_covariance": "out_covariance_gcrs_km2",
    },
    "10": {
        "sidereon_solid_earth_tide_coefficient_corrections_at_epoch": "out",
        "sidereon_solid_earth_tide_coefficient_corrections_for_bodies": "out",
    },
    "15": {
        "sidereon_cdm_object_velocity_covariance": "out_covariance",
    },
    "36": {
        "sidereon_body_orientation_state_transform_6x6": "out_matrix",
        "sidereon_state_transition_matrix_to_with_context": "out",
    },
    "3 * n": {
        "sidereon_broadcast_emission_media_batch_at_j2000_s": "out_positions_ecef_m",
        "sidereon_broadcast_emission_media_batch_at_j2000_s_v2": "out_positions_ecef_m",
        "sidereon_broadcast_observable_states_at_j2000_s": "out_positions_ecef_m",
        "sidereon_broadcast_observable_states_at_shared_j2000_s": "out_positions_ecef_m",
        "sidereon_emission_media_batch_with_source": "out_positions_ecef_m",
        "sidereon_observable_states_at_j2000_s_with_source": "out_positions_ecef_m",
        "sidereon_observable_states_at_shared_j2000_s_with_source": "out_positions_ecef_m",
        "sidereon_precise_ephemeris_interpolant_observable_states_at_j2000_s":
            "out_positions_ecef_m",
        "sidereon_precise_ephemeris_interpolant_observable_states_at_shared_j2000_s":
            "out_positions_ecef_m",
        "sidereon_precise_ephemeris_samples_observable_states_at_j2000_s": "out_positions_ecef_m",
        "sidereon_precise_ephemeris_samples_observable_states_at_shared_j2000_s":
            "out_positions_ecef_m",
        "sidereon_sp3_emission_media_batch_at_j2000_s": "out_positions_ecef_m",
        "sidereon_sp3_emission_media_batch_at_j2000_s_v2": "out_positions_ecef_m",
        "sidereon_sp3_observable_states_at_j2000_s": "out_positions_ecef_m",
        "sidereon_sp3_observable_states_at_shared_j2000_s": "out_positions_ecef_m",
    },
    "n": {
        "sidereon_bounded_ils_search": "out_fixed",
        "sidereon_broadcast_emission_media_batch_at_j2000_s":
            "out_has_positions out_clocks_s out_has_clocks_s out_ionosphere_slant_delays_m "
            "out_has_ionosphere_slant_delays_m out_troposphere_delays_m "
            "out_has_troposphere_delays_m out_statuses out_result_statuses",
        "sidereon_broadcast_emission_media_batch_at_j2000_s_v2":
            "out_has_positions out_clocks_s out_has_clocks_s out_ionosphere_slant_delays_m "
            "out_has_ionosphere_slant_delays_m out_troposphere_delays_m "
            "out_has_troposphere_delays_m out_statuses out_result_statuses",
        "sidereon_broadcast_observable_states_at_j2000_s":
            "out_clocks_s out_has_clocks_s out_element_statuses out_result_statuses",
        "sidereon_broadcast_observable_states_at_shared_j2000_s":
            "out_clocks_s out_has_clocks_s out_element_statuses out_result_statuses",
        "sidereon_broadcast_observables_batch": "out out_ok",
        "sidereon_broadcast_observables_batch_with_media": "out out_ok",
        "sidereon_cw_stm": "out_row_major",
        "sidereon_dgnss_solution_baseline": "out_vector_m",
        "sidereon_dted_terrain_height_batch_m": "out",
        "sidereon_emission_media_batch_with_source":
            "out_has_positions out_clocks_s out_has_clocks_s out_ionosphere_slant_delays_m "
            "out_has_ionosphere_slant_delays_m out_troposphere_delays_m "
            "out_has_troposphere_delays_m out_statuses out_result_statuses",
        "sidereon_ephemeris_source_observables_batch": "out out_ok",
        "sidereon_ephemeris_source_observables_batch_with_media": "out out_ok",
        "sidereon_gnss_attitude_batch": "out",
        "sidereon_gnss_attitude_batch_with_turn_timing": "out",
        "sidereon_gnss_attitude_provider_attitude_batch": "out",
        "sidereon_gnss_attitude_provider_evaluation_batch": "out",
        "sidereon_ionex_slant_delay_results_at_instants": "out_rows",
        "sidereon_ionex_slant_delay_results_at_instants_v2": "out_rows",
        "sidereon_ionex_slant_delays": "out_delays_m",
        "sidereon_ionex_slant_delays_v2": "out_delays_m",
        "sidereon_lambda_ils_search": "out_fixed",
        "sidereon_lambda_ils_search_with_options": "out_fixed",
        "sidereon_lnav_encode": "out_sf1 out_sf2 out_sf3",
        "sidereon_lnav_parity": "out_parity",
        "sidereon_mmap_terrain_height_batch": "out",
        "sidereon_mmap_terrain_orthometric_height_batch": "out",
        "sidereon_observable_state_missing_position_ecef_m": "out_position_ecef_m",
        "sidereon_observable_states_at_j2000_s_with_source":
            "out_clocks_s out_has_clocks_s out_element_statuses out_result_statuses",
        "sidereon_observable_states_at_shared_j2000_s_with_source":
            "out_clocks_s out_has_clocks_s out_element_statuses out_result_statuses",
        "sidereon_orekit_gnss_attitude_provider_attitude_batch": "out",
        "sidereon_ppp_fixed_solution_float_position": "out_xyz",
        "sidereon_ppp_fixed_solution_position": "out_xyz",
        "sidereon_ppp_float_solution_position": "out_xyz",
        "sidereon_precise_ephemeris_interpolant_observable_states_at_j2000_s":
            "out_clocks_s out_has_clocks_s out_element_statuses out_result_statuses",
        "sidereon_precise_ephemeris_interpolant_observable_states_at_shared_j2000_s":
            "out_clocks_s out_has_clocks_s out_element_statuses out_result_statuses",
        "sidereon_precise_ephemeris_samples_observable_states_at_j2000_s":
            "out_clocks_s out_has_clocks_s out_element_statuses out_result_statuses",
        "sidereon_precise_ephemeris_samples_observable_states_at_shared_j2000_s":
            "out_clocks_s out_has_clocks_s out_element_statuses out_result_statuses",
        "sidereon_precise_ephemeris_samples_predict_ranges": "out",
        "sidereon_predict_ranges_with_media": "out",
        "sidereon_predict_ranges_with_source": "out",
        "sidereon_reduced_orbit_piecewise_position": "out_xyz",
        "sidereon_reduced_orbit_position": "out_xyz",
        "sidereon_relative_rotation": "out_row_major",
        "sidereon_rtk_arc_solution_final_baseline": "out_baseline",
        "sidereon_rtk_fixed_solution_fixed_baseline_ecef": "out_xyz",
        "sidereon_rtk_fixed_solution_fixed_baseline_enu": "out_enu",
        "sidereon_rtk_fixed_solution_float_baseline_ecef": "out_xyz",
        "sidereon_rtk_float_solution_baseline_ecef": "out_xyz",
        "sidereon_rtk_float_solution_baseline_enu": "out_enu",
        "sidereon_rtk_static_arc_solution_fixed_baseline_ecef": "out_xyz",
        "sidereon_rtk_static_arc_solution_float_baseline_ecef": "out_xyz",
        "sidereon_rtk_wide_lane_fixed_rinex_solution_fixed_baseline_ecef": "out_xyz",
        "sidereon_rtk_wide_lane_fixed_rinex_solution_float_baseline_ecef": "out_xyz",
        "sidereon_sigmas": "out_values out_present",
        "sidereon_sp3_emission_media_batch_at_j2000_s":
            "out_has_positions out_clocks_s out_has_clocks_s out_ionosphere_slant_delays_m "
            "out_has_ionosphere_slant_delays_m out_troposphere_delays_m "
            "out_has_troposphere_delays_m out_statuses out_result_statuses",
        "sidereon_sp3_emission_media_batch_at_j2000_s_v2":
            "out_has_positions out_clocks_s out_has_clocks_s out_ionosphere_slant_delays_m "
            "out_has_ionosphere_slant_delays_m out_troposphere_delays_m "
            "out_has_troposphere_delays_m out_statuses out_result_statuses",
        "sidereon_sp3_observable_states_at_j2000_s":
            "out_clocks_s out_has_clocks_s out_element_statuses out_result_statuses",
        "sidereon_sp3_observable_states_at_shared_j2000_s":
            "out_clocks_s out_has_clocks_s out_element_statuses out_result_statuses",
        "sidereon_sp3_observables_batch": "out out_ok",
        "sidereon_sp3_observables_batch_with_media": "out out_ok",
        "sidereon_sp3_predict_ranges": "out",
        "sidereon_spp_solution_position": "out_xyz",
        "sidereon_spp_solution_position_covariance_ecef_m2": "out_m2",
        "sidereon_spp_solution_position_covariance_enu_m2": "out_m2",
        "sidereon_static_position_solution_position": "out_xyz",
        "sidereon_static_position_solution_position_covariance_ecef_m2": "out_m2",
        "sidereon_static_position_solution_position_covariance_enu_m2": "out_m2",
        "sidereon_static_reference_station_solution_baseline_ecef": "out_xyz",
        "sidereon_static_reference_station_solution_covariance_ecef": "out_cov",
        "sidereon_static_reference_station_solution_covariance_enu": "out_cov",
        "sidereon_static_reference_station_solution_position_ecef": "out_xyz",
        "sidereon_station_tide_displacement_batch": "out_rows",
        "sidereon_sun_moon_ecef_batch": "out_sun_m out_moon_m",
        "sidereon_sun_moon_eci_batch": "out_sun_m out_moon_m",
        "sidereon_tle_batch_ground_tracks_with_validity": "out_degraded",
        "sidereon_velocity_solution_state_covariance": "out_m2",
        "sidereon_velocity_solution_velocity": "out_xyz",
        "sidereon_weight_vector": "out_values out_present",
    },
}

# The value of a status that stands for a result. No status in an output, nor in
# a structure or array inside it, may hold it after a refused call.
SUCCESS = {
    "SidereonBiasLookupStatus": "SIDEREON_BIAS_LOOKUP_STATUS_AVAILABLE",
    "SidereonEmissionMediaStatus": "SIDEREON_EMISSION_MEDIA_STATUS_VALID",
    "SidereonEphemerisSampleStatus": "SIDEREON_EPHEMERIS_SAMPLE_STATUS_VALID",
    "SidereonFallbackStatus": "SIDEREON_FALLBACK_STATUS_OK",
    "SidereonFaultModeStatus": "SIDEREON_FAULT_MODE_STATUS_MONITORED",
    "SidereonHasActiveProvenanceStatus": "SIDEREON_HAS_ACTIVE_PROVENANCE_STATUS_ACTIVE_HAS_USABLE",
    "SidereonMovingBaselineStatus": "SIDEREON_MOVING_BASELINE_STATUS_FIXED",
    "SidereonObservableStateElementStatus": "SIDEREON_OBSERVABLE_STATE_ELEMENT_STATUS_VALID",
    "SidereonPppIntegerStatus": "SIDEREON_PPP_INTEGER_STATUS_FIXED",
    "SidereonPppKinematicEpochStatus": "SIDEREON_PPP_KINEMATIC_EPOCH_STATUS_UPDATED",
    "SidereonPppRaimFdeStatus": "SIDEREON_PPP_RAIM_FDE_STATUS_CLEAN",
    "SidereonPppRaimStatus": "SIDEREON_PPP_RAIM_STATUS_PASSED",
    "SidereonPppSolveStatus": "SIDEREON_PPP_SOLVE_STATUS_STATE_TOLERANCE",
    "SidereonPppSsrIfCombinationStatus": "SIDEREON_PPP_SSR_IF_COMBINATION_STATUS_APPLIED",
    "SidereonRinexCorrectionStatus": "SIDEREON_RINEX_CORRECTION_STATUS_AVAILABLE",
    "SidereonRtkIntegerStatus": "SIDEREON_RTK_INTEGER_STATUS_FIXED",
    "SidereonRtkSolveStatus": "SIDEREON_RTK_SOLVE_STATUS_STATE_TOLERANCE",
    "SidereonSelectionStatus": "SIDEREON_SELECTION_STATUS_OK",
    "SidereonSppSolveStatus": "SIDEREON_SPP_SOLVE_STATUS_GRADIENT_TOLERANCE",
    "SidereonSsrBiasStatus": "SIDEREON_SSR_BIAS_STATUS_AVAILABLE",
    "SidereonStaticPositionInfluenceStatus": "SIDEREON_STATIC_POSITION_INFLUENCE_STATUS_SOLVED",
    "SidereonStaticReferenceModeStatus": "SIDEREON_STATIC_REFERENCE_MODE_STATUS_SOLVED",
    "SidereonStatus": "SIDEREON_STATUS_OK",
}

# Arrays that a refused call leaves as they are.
UNTOUCHED = {
    "sidereon_inertial_simulate_increments",
    "sidereon_inertial_simulate_trajectory",
}

# Released by the function, so a filled structure is not a valid argument.
RELEASES_ITS_ARGUMENT = {
    "sidereon_dense_output_free",
    "sidereon_sidereal_filter_output_free",
}

# Outputs whose name does not begin with `out`.
OTHER_OUTPUTS = {
    "departures_required",
    "departures_written",
    "has_value",
    "present",
    "records",
    "rejected",
}

MAX_OUTPUTS = 16

PRELUDE = """#include <sidereon.h>
#include <math.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/wait.h>
#include <unistd.h>

#define STORAGE 65536
#define MARGIN 64
#define MAX_OUTPUTS 16

/* Every output ends where the page without access begins. */
static unsigned char *ends[MAX_OUTPUTS];

static void reserve(void) {
    size_t page = (size_t)sysconf(_SC_PAGESIZE);
    for (int i = 0; i < MAX_OUTPUTS; i++) {
        unsigned char *area = mmap(0, STORAGE + page, PROT_READ | PROT_WRITE,
                                   MAP_PRIVATE | MAP_ANON, -1, 0);
        if (area == MAP_FAILED || STORAGE % page) abort();
        ends[i] = area + STORAGE;
        if (mprotect(ends[i], page, PROT_NONE)) abort();
    }
}

/* 0 for scalars of zero, 1 for scalars out of range. */
static int out_of_range;
/* The value of every length and count argument. */
static size_t n;

"""

MAIN = """
static const char *null_name(const struct Row *row, int null) {
    return null < 0 ? "none" : row->outputs[null];
}

/* One set of arguments with both fill patterns; 1 when an output is wrong. */
static int check(const struct Row *row, int null) {
    static const unsigned char patterns[2] = {0xA5, 0x5A};
    static unsigned char stale[MAX_OUTPUTS][STORAGE], mark[STORAGE];
    static int reported[MAX_OUTPUTS];
    size_t bytes[MAX_OUTPUTS];
    int bad = 0;
    row->sizes(bytes);
    for (int run = 0; run < 2; run++) {
        for (int j = 0; j < row->count; j++) {
            if (bytes[j] + MARGIN > STORAGE) abort();
            memset(ends[j] - bytes[j] - MARGIN, patterns[run], bytes[j] + MARGIN);
        }
        int status = row->call(null, bytes);
        for (int j = 0; j < row->count; j++) {
            const unsigned char *start = ends[j] - bytes[j];
            size_t unwritten = 0;
            for (int k = 1; k <= MARGIN; k++) {
                if (start[-k] == patterns[run]) continue;
                printf("%s: wrote in front of %s, n %zu, null output: %s\\n", row->name,
                       row->outputs[j], n, null_name(row, null));
                return 1;
            }
            memset(mark, row->cover[j] == 0, bytes[j]);
            for (size_t k = 0; row->cover[j] && k < bytes[j]; k += row->element[j])
                row->cover[j](mark + k);
            for (size_t k = 0; k < bytes[j]; k++) {
                int same = start[k] == patterns[run];
                if (run == 0) stale[j][k] = (unsigned char)same;
                else unwritten += same && stale[j][k] && mark[k];
            }
            if (status == 0 || j == null || !row->checked[j] || reported[j]) continue;
            if (row->refused[j] && !row->refused[j](start, bytes[j])) {
                printf("%s: %s says success, status %d, n %zu, null output: %s\\n", row->name,
                       row->outputs[j], status, n, null_name(row, null));
                bad = reported[j] = 1;
            }
            if (run == 0 || !unwritten) continue;
            printf("%s: %zu of %zu bytes of %s not written, status %d, n %zu, null output: %s\\n",
                   row->name, unwritten, bytes[j], row->outputs[j], status, n,
                   null_name(row, null));
            bad = reported[j] = 1;
        }
    }
    return bad;
}

int main(void) {
    int failures = 0;
    /* The arguments of the current call, readable after a crash of the child. */
    volatile int *current = mmap(0, 2 * sizeof(int), PROT_READ | PROT_WRITE,
                                 MAP_SHARED | MAP_ANON, -1, 0);
    if (current == MAP_FAILED) return 2;
    reserve();
    for (size_t i = 0; i < sizeof rows / sizeof *rows; i++) {
        const struct Row *row = &rows[i];
        fflush(stdout);
        pid_t child = fork();
        if (child < 0) return 2;
        if (child == 0) {
            int bad = 0;
            alarm(60);
            for (n = 0; n <= 3; n++)
                for (out_of_range = 0; out_of_range < 2; out_of_range++)
                    for (int null = -1; null < row->count; null++) {
                        current[0] = (int)n;
                        current[1] = null;
                        bad |= check(row, null);
                    }
            fflush(stdout);
            _exit(bad);
        }
        int status = 0;
        if (waitpid(child, &status, 0) != child) return 2;
        if (!WIFEXITED(status))
            printf("%s: ended by signal %d, n %d, null output: %s\\n", row->name,
                   WTERMSIG(status), current[0], null_name(row, current[1]));
        if (status != 0) failures++;
    }
    printf("output initialization: %zu functions, %d failed\\n", sizeof rows / sizeof *rows,
           failures);
    return failures != 0;
}
"""

DECLARATION = re.compile(
    r"(?:^|\n)((?:enum |struct |const )?\w+(?: \*+| \*const \*|\s))"
    r"(sidereon_\w+)\(([^;{]*?)\);",
    re.S,
)
STRUCT = re.compile(r"typedef struct (\w+) \{(.*?)\n\}", re.S)
PARAMETER = re.compile(r"(.*?)(\w+)(\[[^\]]*\])?$")
LARGEST = {
    "bool": "1",
    "int8_t": "INT8_MAX",
    "int16_t": "INT16_MAX",
    "int32_t": "INT32_MAX",
    "int64_t": "INT64_MAX",
    "uint8_t": "UINT8_MAX",
    "uint16_t": "UINT16_MAX",
    "uint32_t": "UINT32_MAX",
    "uint64_t": "UINT64_MAX",
}
LENGTH = re.compile(r"len|count|capacity|size|cap$")


def fields(body: str) -> list[tuple[str, str, str]]:
    """Type, name and array extent of every member of a structure."""
    members = (PARAMETER.match(" ".join(member.split())) for member in body.split(";"))
    return [(parts[1].strip(), parts[2], parts[3] or "") for parts in members if parts and parts[1]]


def coverage(name: str, structs: dict[str, str], made: dict[str, str]) -> None:
    """Add functions that mark the bytes of a structure that are not padding."""
    if name in made:
        return
    made[name] = ""
    lines = ""
    for kind, member, _ in fields(structs[name]):
        inner = kind.split()[-1]
        size = f"sizeof(((struct {name} *)0)->{member})"
        start = f"mark + offsetof(struct {name}, {member})"
        if "*" in kind or inner not in structs:
            lines += f"    memset({start}, 1, {size});\n"
            continue
        coverage(inner, structs, made)
        lines += (
            f"    for (size_t i = 0; i < {size}; i += sizeof(struct {inner}))\n"
            f"        cover_{inner}({start} + i);\n"
        )
    made[name] = f"static void cover_{name}(unsigned char *mark) {{\n{lines}}}\n"
    # A structure follows the ones inside it.
    made[name] = made.pop(name)


def statuses(kind: str, place: str, structs: dict[str, str]) -> list[str]:
    """Comparisons that are true when a status at `place` says success."""
    name = kind.split()[-1]
    if name in SUCCESS:
        return [f"{place} == {SUCCESS[name]}"]
    if "*" in kind or name not in structs:
        return []
    found: list[str] = []
    for inner, member, extent in fields(structs[name]):
        array = re.fullmatch(r"\[(\d+)\]", extent)
        for index in range(int(array[1])) if array else (None,):
            inside = f"{place}.{member}" + ("" if index is None else f"[{index}]")
            found += statuses(inner, inside, structs)
    return found


def generate(header: str) -> str:
    text = re.sub(r"/\*.*?\*/", "", header, flags=re.S)
    text = re.sub(r"^\s*#.*?(?<!\\)$", "", text, flags=re.M)
    calls: list[str] = []
    rows: list[str] = []
    helpers: list[str] = []
    made: dict[str, str] = {}
    seen: set[str] = set()
    structs = {body[1]: body[2] for body in STRUCT.finditer(text)}
    elements = {
        (name, argument): number
        for number, functions in ELEMENTS.items()
        for name, arguments in functions.items()
        for argument in arguments.split()
    }
    for match in DECLARATION.finditer(text):
        returned, name = match[1].strip(), match[2]
        seen.add(name)
        listed = " ".join(match[3].split())
        if "Status" not in returned or listed == "void" or "(*" in listed:
            continue
        if name in RELEASES_ITS_ARGUMENT:
            continue
        parameters = [part.strip() for part in listed.split(",")]
        arguments: list[str] = []
        outputs: list[tuple[str, bool, str]] = []
        tests: list[str] = []
        covers: list[str] = []
        sizes: list[str] = []
        for position, parameter in enumerate(parameters):
            parts = PARAMETER.match(parameter)
            assert parts, parameter
            kind, argument, array = parts[1].strip(), parts[2], parts[3]
            following = parameters[position + 1] if position + 1 < len(parameters) else "*"
            if kind.endswith("*") or array:
                read_only = kind.startswith("const") and kind.count("*") == 1
                output = argument.startswith("out") or argument in OTHER_OUTPUTS
                if read_only or not output:
                    arguments.append("0")
                    continue
                sized = "*" not in following and LENGTH.search(following.split()[-1])
                listed_elements = elements.pop((name, argument), None)
                checked = listed_elements is not None or not (
                    kind.startswith("char") or sized or name in UNTOUCHED
                )
                number = listed_elements or ("n" if sized or name in UNTOUCHED else "1")
                pointer = kind + "*" if array else kind
                element = pointer[:-1].strip()
                index = len(outputs)
                present = f"ends[{index}] - bytes[{index}]"
                arguments.append(f"({pointer})(null == {index} ? 0 : {present})")
                size = f"sizeof({element}) * ({number})"
                outputs.append((argument, checked, size))
                sizes.append(f"sizeof({element})")
                covers.append("0")
                if element.startswith("struct") and "*" not in element:
                    coverage(element.split()[1], structs, made)
                    covers[-1] = f"cover_{element.split()[1]}"
                conditions = statuses(element, "row[i]", structs)
                tests.append(f"refused_{len(calls)}_{index}" if conditions else "0")
                if conditions:
                    helpers.append(
                        f"static int {tests[-1]}(const unsigned char *start, size_t bytes) {{\n"
                        f"    const {element} *row = (const {element} *)start;\n"
                        f"    for (size_t i = 0; i < bytes / sizeof *row; i++)\n"
                        f"        if ({' || '.join(conditions)}) return 0;\n    return 1;\n}}\n"
                    )
            elif re.match(r"(struct )?Sidereon\w+$", kind):
                arguments.append(f"(({kind}){{0}})")
            elif kind in ("float", "double"):
                arguments.append(f"({kind})(out_of_range ? NAN : 0.0)")
            elif kind in ("size_t", "uintptr_t"):
                arguments.append("n")
            else:
                arguments.append(f"({kind})(out_of_range ? {LARGEST.get(kind, '0')} : 0)")
        if not outputs:
            continue
        if len(outputs) > MAX_OUTPUTS:
            raise SystemExit(f"{name}: more than {MAX_OUTPUTS} outputs")
        calls.append(
            f"static void sizes_{len(calls)}(size_t *bytes) {{\n"
            + "".join(f"    bytes[{i}] = {size};\n" for i, (_, _, size) in enumerate(outputs))
            + f"}}\nstatic int call_{len(calls)}(int null, const size_t *bytes) {{\n"
            f"    return (int){name}({', '.join(arguments)});\n}}\n"
        )
        names = ", ".join(f'"{output_name}"' for output_name, _, _ in outputs)
        checks = ", ".join(str(int(checked)) for _, checked, _ in outputs)
        rows.append(
            f'    {{"{name}", call_{len(rows)}, sizes_{len(rows)}, {len(outputs)}, '
            f"{{{names}}}, {{{checks}}}, {{{', '.join(tests)}}}, {{{', '.join(covers)}}},\n"
            f"     {{{', '.join(sizes)}}}}},\n"
        )
    unknown = (UNTOUCHED | RELEASES_ITS_ARGUMENT) - seen
    unknown |= {f"{name} {argument}" for name, argument in elements}
    if unknown:
        raise SystemExit(f"not in the header: {', '.join(sorted(unknown))}")
    table = (
        "struct Row {\n    const char *name;\n    int (*call)(int, const size_t *);\n"
        "    void (*sizes)(size_t *);\n    int count;\n"
        "    const char *outputs[MAX_OUTPUTS];\n    int checked[MAX_OUTPUTS];\n"
        "    int (*refused[MAX_OUTPUTS])(const unsigned char *, size_t);\n"
        "    void (*cover[MAX_OUTPUTS])(unsigned char *);\n    size_t element[MAX_OUTPUTS];\n};\n\n"
        "static const struct Row rows[] = {\n" + "".join(rows) + "};\n"
    )
    return PRELUDE + "".join([*made.values(), *helpers, *calls]) + "\n" + table + MAIN


# Functions that write a list to a buffer of the caller and refuse a short one.
# Helpers that call one of them count too.
LIST_WRITERS = {"copy_prefix_to_c", "copy_exact_f64s"}

FUNCTION = re.compile(r"^[ ]*(?:pub(?:\([^)]*\))? )?(?:unsafe )?(?:extern \"C\" )?fn (\w+)", re.M)

# The values of an output that holds nothing yet.
EMPTY = re.compile(
    r"-?0(?:\.0)?|false|None|f64::NAN|ptr::null(?:_mut)?\(\)"
    r"|\[\s*(?:0(?:\.0)?|false)\s*;\s*[\w:]+\s*\]"
    r"|(?:unsafe\s*\{\s*)?(?:std::)?mem::zeroed\(\)(?:\s*\})?"
    r"|(?:\w+::)*(?:default|zeroed|empty)\(\)|(?:\w+::)*(?:default|zeroed|empty)_\w+\(\)"
    r"|(?:\w+::)+[A-Z]\w*(?:\s+as\s+u32)?"
)

LITERAL = re.compile(
    r"//[^\n]*|r(#+)\".*?\"\1|\"(?:\\.|[^\"\\])*\"|'(?:\\[^\n]|[^'\\\n])'", re.S
)

OPEN, CLOSE = "([{", ")]}"


def group(text: str, start: int) -> int:
    """The end of the bracket group that opens at `start`."""
    depth = 0
    for index in range(start, len(text)):
        depth += (text[index] in OPEN) - (text[index] in CLOSE)
        if depth == 0:
            return index + 1
    raise SystemExit("unbalanced brackets in the sources")


def until(text: str, start: int, stop: str) -> int:
    """The next `stop` outside of brackets, or the end of the group."""
    index = start
    while index < len(text) and text[index] != stop and text[index] not in CLOSE:
        index = group(text, index) if text[index] in OPEN else index + 1
    return index


def empty(value: str) -> bool:
    value = value.strip()
    if EMPTY.fullmatch(value):
        return True
    fields = re.fullmatch(r"[\w:]+\s*\{(.*)\}", value, re.S)
    if not fields:
        return False
    text, start = fields[1], 0
    while start < len(text):
        end = until(text, start, ",")
        field = text[start:end].strip()
        if field and not (":" in field and empty(field.split(":", 1)[1])):
            return False
        start = end + 1
    return True


def functions(source: str) -> dict[str, tuple[str, str]]:
    """The arguments and the body of every function."""
    # Comments and the brackets of literals go; they are not code.
    source = LITERAL.sub(
        lambda match: "" if match[0].startswith("//") else re.sub(r"[^\w\"#']", " ", match[0]),
        source,
    )
    found = {}
    for match in FUNCTION.finditer(source):
        opening = source.index("(", match.end())
        closing = group(source, opening)
        body = closing
        while body < len(source) and source[body] not in "{;":
            body = group(source, body) if source[body] in OPEN else body + 1
        if body < len(source) and source[body] == "{":
            found[match[1]] = (source[opening:closing], source[body:group(source, body)])
    return found


def calls_of(names: set[str]) -> re.Pattern:
    return re.compile(r"\b(" + "|".join(sorted(names)) + r")(?:::<[^>]*>)?\(")


def output_order(sources: Path) -> list[str]:
    """Functions that fill an output and may refuse a list after it."""
    found: dict[str, tuple[str, str]] = {}
    for path in sorted(sources.glob("**/*.rs")):
        if not path.name.endswith("tests.rs"):
            found.update(functions(path.read_text(encoding="utf-8")))
    writers = set(LIST_WRITERS)
    while True:
        calls = calls_of(writers)
        more = {
            name for name, (arguments, body) in found.items()
            if not name.startswith("sidereon_") and "*mut" in arguments and calls.search(body)
        }
        if more <= writers:
            break
        writers |= more
    calls = calls_of(writers)
    exported = 0
    refused = []
    for name, (arguments, body) in sorted(found.items()):
        if name in LIST_WRITERS or not calls.search(body):
            continue
        exported += name.startswith("sidereon_")
        outputs = set(re.findall(r"\b(\w+)\s*:\s*\*mut", arguments))
        outputs |= set(re.findall(r"let (\w+)[^=;]*= c_try!\(\s*require_\w*out\w*\(", body))
        for write in re.finditer(
            r"\*(\w+)\s*=(?!=)|\(\*(\w+)\)(?:\.\w+)+\s*=(?!=)|\b(\w+)(?:\.\w+)+\s*=(?!=)"
            r"|\b(\w+)\.write(?=\()", body):
            output = next(filter(None, write.groups()))
            end = until(body, write.end(), ";")
            value = body[write.end():end].strip()
            if output not in outputs or empty(value[1:-1] if write[4] else value):
                continue
            if later := calls.search(body, end):
                refused.append(f"{name}: writes {output} before {later[1]}")
                break
        checked: set[str] = set()
        written = False
        for call in re.finditer(r"\b(require_room|copy_exact_f64s)\(", body):
            values = body[call.end():group(body, call.end() - 1) - 1]
            values = [value.strip() for value in re.split(r",(?![^\[]*\])", values)]
            output = values[2]
            if call[1] == "copy_exact_f64s" and written and output not in checked:
                # A fixed number of elements behind a null check cannot be refused.
                guard = rf"if !{output}\.is_null\(\) \{{\s*c_try!\($"
                if not (values[3].isdigit() and re.search(guard, body[:call.start()])):
                    refused.append(f"{name}: does not check {output} before the first list")
            if call[1] == "copy_exact_f64s" and not re.fullmatch(r"&\[(?:0\.0,?\s*)+\]", values[4]):
                written = True
            checked.add(output)
    if exported < 300:
        raise SystemExit(f"only {exported} functions with a list in {sources}")
    return refused


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--header", type=Path, required=True)
    parser.add_argument("--lib-dir", type=Path, required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    options = parser.parse_args()
    order = output_order(Path(__file__).resolve().parent.parent / "src")
    for line in order:
        print(line, file=sys.stderr)
    source = options.work_dir / "output_initialization.c"
    program = options.work_dir / "output_initialization"
    source.write_text(generate(options.header.read_text(encoding="utf-8")), encoding="utf-8")
    subprocess.run(
        ["cc", "-std=c11", "-D_DEFAULT_SOURCE", "-D_DARWIN_C_SOURCE", "-O0",
         f"-I{options.header.parent}", str(source), f"-L{options.lib_dir}", "-lsidereon",
         f"-Wl,-rpath,{options.lib_dir}", "-lm", "-o", str(program)],
        check=True,
    )
    return subprocess.run([str(program)], check=False).returncode or bool(order)


if __name__ == "__main__":
    sys.exit(main())
