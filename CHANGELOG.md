# Changelog

## [Unreleased]

## [4.19.0] - 2027-01-02

### Changed

- Depend on the published `sidereon` and `sidereon-core` 4.19.0 releases and `trust-region-least-squares` 0.16.1.

### Added

- Previously every C shared library included all functions. The full library remains the default. For a smaller shared library, pass `--subjects orbits`, `--subjects positioning` or `--subjects orbits,positioning` to the installer. The archive and header always include the full API. Use a separate prefix for each selection or `--replace` to change subjects. Check the shared library with `pkg-config --variable=subjects sidereon` or `Sidereon_SUBJECTS` in CMake, or require a component with `find_package(Sidereon CONFIG REQUIRED COMPONENTS orbits)`.
- Previously, C and C++ programs had to specify the header, library and system dependencies by hand. Run `python3 install.py --prefix <directory>` to build and install a relocatable package with the header, libraries, licenses and notices. Use `--replace` to replace a different version or switch between shared and archive-only installations. Link with `pkg-config --cflags --libs sidereon` (use `sidereon-static` for the archive) or use `find_package(Sidereon CONFIG REQUIRED)` and link `Sidereon::sidereon`. CMake projects can also use `add_subdirectory` on the source tree.

## [4.18.0] - 2026-12-31

### Added

- `sidereon_sbas_degradation_params_default` writes the default degradation terms of the engine, for a receiver that does not apply the degradation parameters: `eps_fc_m` 8, the other terms zero, `delta_udre` 1. ICAO Annex 10 (Volume I, Appendix B, 3.5.5.6.2) adds these 8 m to the UDRE sigma. `sidereon_sbas_degradation_params_none` still writes zeros, for a caller who knows that the terms are zero. If you took it because you do not compute the terms, take the new function: for UDREI 5 `sidereon_sbas_sigma_flt_m_for_udrei` then gives 8.91 m instead of 0.91 m, and the protection levels get larger. If you compute the terms or set `rss_udre`, start from `sidereon_sbas_degradation_params_none` and set all of them: the 8 m are used with `rss_udre` true as well.

### Changed

- Depend on the published `sidereon` and `sidereon-core` 4.18.0 releases and `trust-region-least-squares` 0.16.1.
- `sidereon_last_error_message` names the reason after `sidereon_sbas_sigma_flt_m_for_udrei` has refused: invalid terms (`delta_udre` has to be positive, the other terms non-negative, all finite), a UDREI without a variance, or a sigma beyond the range of a double. It said "invalid input" for all of them. The status is `SIDEREON_STATUS_INVALID_ARGUMENT` as before; `sidereon_sbas_udre_variance_m2` tells a satellite that is not monitored before the call.
- `sidereon_sbas_iono_grid_slant_delay_m`, `sidereon_sbas_store_iono_slant_delay_m`, the variances of the grid and position solves with such a grid take less time.

### Fixed

- `sidereon_sbas_sigma_flt_m_for_udrei` (0.15.0 to 4.17.0) and `sidereon_sbas_error_model_from_store` (4.16.0 and 4.17.0) combine the degradation terms as RTCA DO-229 and ICAO Annex 10 do. With the values of `sidereon_sbas_degradation_params_none` these sums do not change.
  - With `rss_udre` false `eps_fc_m`, `eps_rrc_m`, `eps_ltc_m` and `eps_er_m` are added to the UDRE sigma. Their sum was combined with it as a root sum square, and the sigma was too small: 1.35 m instead of 1.91 m for UDREI 5 and one term of 1 m.
  - `delta_udre` multiplies the UDRE sigma, with `rss_udre` false and true. It multiplied the variance. If you passed the square of the broadcast factor, pass the factor itself now.
  - `eps_iono_m` is added to the GIVE sigma of each grid point, before the interpolation and the obliquity factor. It was added after both, which is too small by up to the obliquity factor where the message has `RSS_iono` 0. Where it has `RSS_iono` 1, the old sigma could be too small or too large, and the new one is an upper bound.
- `sidereon_sbas_sigma_flt_m_for_udrei` gives every sigma within the range of a double. It was refused with `SIDEREON_STATUS_INVALID_ARGUMENT` where the square of a term is beyond that range, as for `eps_fc_m` 1e200.
- `sidereon_sbas_error_model_from_store` multiplies the ionospheric sigma of GLONASS satellites by 1.0384, the squared ratio of the highest GLONASS L1 carrier to that of GPS. It was up to 3.8 % too small. Pierce point and obliquity factor are those at the height of the receiver, no longer those on the ground. A receiver at or above the ionospheric shell, 350 km, is refused.
- `sidereon_sbas_iono_grid_slant_delay_m`, `sidereon_sbas_store_iono_slant_delay_m`, `sidereon_sbas_iono_grid_slant_variance_m2_with_model`, `sidereon_sbas_iono_grid_variance_at_ipp_m2` and `sidereon_sbas_error_model_from_store` take the same grid points, those that ICAO Annex 10 (3.5.5.5.4) and DO-229 select from the IGP mask. The delays followed RTKLIB since 4.4.0, and the error model and `sidereon_sbas_iono_grid_variance_at_ipp_m2` took the nearest points with a delay, whatever their distance, and with three points extrapolated outside their triangle, so a sigma could be too small. Position solves with an SBAS ionosphere grid change with them.
  - Between 55 and 85 degrees of latitude the corrections can change, by metres.
  - Between 75 and 85 degrees they are interpolated from two points at 75 and two at 85 degrees, each pair to the longitude of the pierce point. There are corrections beyond 85 degrees, up to 55 degrees from a cell of 10 by 10 degrees where there is none of 5 by 5, and in the cells across 180 degrees of longitude.
  - There is no delay and no variance, and the error model is refused with `SIDEREON_SBAS_PL_ERROR_INVALID_ERROR_MODEL`, where a selected point is "do not use" or had no delay so far, where a selected point is not monitored and the other three cannot be used, where the mask has only three points of the cell, the pierce point is outside their triangle and no cell of 10 by 10 degrees holds it, and where only a larger cell holds the pierce point. There is no variance, and the error model is refused, where a point that is used has no valid GIVE variance. Position solves leave such a satellite out with `SIDEREON_SPP_REJECTION_REASON_SBAS_IONO_UNCOVERED`.
  - Where the same points up to 75 degrees, four or three, are selected as before with the same entries, delays and variances are the same to the last bit. A point that two bands have is read from its latest entry; it was read from the lower band.
  - For `sidereon_sbas_iono_grid_from_igps` the points given are the mask. Points whose coordinates are not multiples of 5 degrees are not selected any more.
- `sidereon_dyb_axes` and `dyb` of the attitudes are orthonormal for every direction of the Sun. With the Sun nearly along the radial direction the Y axis was not perpendicular to D: by up to 1e-13 where the Sun was 1e-3 rad off, more the closer it was, and by any amount below 1e-15 rad. Below 1e-3 rad the Y axis moves by about 1e-16 divided by the angle in radians. For very short and very long vectors the axes were not unit vectors.
- `sidereon_dyb_axes` and the attitudes have these axes for every Sun that is not exactly along the radial direction. Where the product of the unit vectors rounded to zero, `sidereon_dyb_axes` refused such a Sun as degenerate geometry, and `has_dyb` was false. It also refused nonzero vectors shorter than about 1e-162 m.
- `sidereon_nominal_yaw`, `sidereon_gnss_attitude`, `sidereon_gnss_attitude_with_turn_timing`, their batch forms and the attitude providers give orthonormal body axes for a velocity nearly parallel to the position. They were off by up to about 1e-8, and by up to about 1e-7 with the Sun exactly radial and an angle of 1e-8 rad. For such a Sun the yaw, which is undefined there and decided by rounding, can change. Orbits, whose velocity is never that close to radial, keep their results.
- `sidereon_station_tide_displacement` and `sidereon_station_tide_displacement_batch` refuse a displacement beyond the range of a double with `SIDEREON_STATION_TIDE_ERROR_KIND_INVALID_INPUT` and the field `displacement`. It was infinite.
- `sidereon_dop_rtklib` gives zero for every DOP where one is beyond the range of a double, as for other geometries without a DOP. Some were infinite for satellites all within about 1e-308 rad of the horizon and for azimuths equal to within about 1e-313 rad. `sidereon_try_dop_rtklib` refused these geometries before.
- `sidereon_reliability_design` and `sidereon_reliability_araim` give finite numbers or an error. With a noncentrality near the end of the range of a double the bias, the bias-to-noise ratio and the external effect were infinite. Results within the range are given now, and others are refused with `SIDEREON_QUALITY_ERROR_KIND_INVALID_RELIABILITY_PARAMETER`, and `sidereon_reliability_araim` with the kind `invalid_allocation`.
- `sidereon_araim_satellite_ism_model_add_v3_0` refuses range errors and a bias outside [0, 1e30] m and a probability that is neither 0 nor in [1e-100, 1) with `SIDEREON_STATUS_INVALID_ARGUMENT` and the kind `invalid_ism`. It gave a model with these values, for a range error above about 1e154 m with an infinite effective sigma. `sidereon_araim` refused such a model, but `sidereon_reliability_araim` took one with an invalid bias or probability.

## [4.17.0] - 2026-12-30

### Added

- `sidereon_locate_source_batch` locates many events with one sensor array, on several threads if asked. Every row of its `SidereonSourceBatch` is the result of `sidereon_locate_source_with_subproblem` for that event, bit for bit. An event that cannot be solved does not fail the call: `sidereon_source_batch_solution` gives the status, message and engine error of the single call for it. `sidereon_source_batch_count` gives the number of rows, `sidereon_source_batch_free` releases them.

### Changed

- Depend on the published `sidereon` and `sidereon-core` 4.17.0 releases and `trust-region-least-squares` 0.16.0.
- `sidereon_locate_source`, `sidereon_locate_source_with`, `sidereon_locate_source_with_subproblem`, `sidereon_source_dop` and `sidereon_source_crlb` take less time, with the same results to the last bit.

## [4.16.0] - 2026-12-29

### Added

- `SidereonEphemerisSourceFunctions` and `sidereon_ephemeris_source_ref_v2_functions`: an ephemeris source made of a function of the caller, which gives the position of a satellite and, where known, its clock, velocity, group delay, relativistic term and variance. The address of `base` in a `SidereonEphemerisSourceRefV2` is accepted wherever a `SidereonEphemerisSourceRef` is, also by the functions of earlier releases. The function gets the time as a double and the remainder that the rounding leaves out. If it returns another value than 0, the call ends with `SIDEREON_STATUS_INVALID_ARGUMENT`.
- Every positioning call over any ephemeris source: SP3 products, broadcast ephemerides also with SBAS or SSR corrections, precise interpolants, stored products and functions of the caller. The calls for one kind of source stay.
  - Positions and velocities: `sidereon_solve_spp_batch_with_source`, `sidereon_solve_spp_with_doppler_velocity_with_source`, `sidereon_solve_with_fallback_with_source`, `sidereon_solve_velocity_with_source`, `sidereon_solve_static_position_with_source`, `sidereon_fde_solve_with_source`, `sidereon_robust_fde_solve_with_source` and `sidereon_spp_inputs_from_rtcm_msm_with_source`.
  - DGNSS and baselines: `sidereon_dgnss_pseudorange_corrections_with_source`, `sidereon_dgnss_position_solve_with_source`, `sidereon_build_rinex_rtk_arc_with_source`, `sidereon_build_dual_frequency_rinex_rtk_arc_with_source`, `sidereon_solve_static_rinex_rtk_baseline_with_source`, `sidereon_solve_wide_lane_fixed_rinex_rtk_baseline_with_source` and `sidereon_solve_static_reference_station_rinex_with_source`.
  - Precise point positions: `sidereon_solve_ppp_float_with_source`, `sidereon_solve_ppp_float_epoch_with_source`, `sidereon_solve_ppp_fixed_with_source`, `sidereon_ppp_solve_kinematic_ppp_with_source`, `sidereon_ppp_correct_kinematic_state_with_source`, `sidereon_ppp_raim_fde_float_epoch_with_source` and `sidereon_ppp_solve_float_epoch_with_raim_with_source`.
  - Observables and geometry: `sidereon_observable_states_at_j2000_s_with_source`, `sidereon_observable_states_at_shared_j2000_s_with_source`, `sidereon_predict_ranges_with_source`, `sidereon_predict_ranges_with_media`, `sidereon_ephemeris_source_observables_batch_with_media`, `sidereon_emission_media_batch_with_source`, `sidereon_geometry_visible_with_source`, `sidereon_geometry_visibility_series_with_source` and `sidereon_geometry_passes_with_source`.
- `sidereon_geometry_dop_at_epoch` and `sidereon_geometry_dop_series`: the DOP of a receiver under the satellites of any ephemeris source, at one time or over a window.
- `sidereon_dop_from_design_rows`, `sidereon_dop_geometry_cofactor`, `sidereon_dop_geometry_cofactor_from_design_rows`, `sidereon_dop_position_covariance`, `sidereon_dop_error_ellipse_from_geometry`, `sidereon_dop_horizontal_error_ellipse`, `sidereon_dop_ecef_to_enu_rotation` and `sidereon_dop_rotate_covariance_ecef_to_enu`: cofactors, covariances and error ellipses of a geometry without a solve.
- `sidereon_pseudorange_transmit_state`, `sidereon_observable_media_corrections`, `sidereon_sagnac_range_m`, `sidereon_sagnac_rotate_ecef_m`, `sidereon_doppler_to_range_rate` and `sidereon_range_rate_to_doppler`: single values that the solves use.
- `sidereon_spp_solution_residual_rms_m`: the root mean square of the residuals of a position solution.
- `sidereon_solve_spp_with_solver`: a position solve with a stated least-squares solver.
- `sidereon_estimation_strategy_reference`, `sidereon_estimation_strategy_canonical`, `sidereon_estimation_strategy_recipe` and the ambiguity policies: the strategies of the engine and the steps each consists of. `sidereon_solve_spp_with_strategy`, `sidereon_solve_rtk_float_with_strategy`, `sidereon_solve_rtk_fixed_with_strategy`, `sidereon_solve_ppp_float_with_strategy` and `sidereon_solve_ppp_fixed_with_strategy` solve by a stated one.
- `SidereonRtkFilter`: a baseline filter that takes one epoch at a time. Its state can be read and a new filter made from it.
- `sidereon_rtk_apply_elevation_mask`, `sidereon_rtk_baseline_reference_satellites`, `sidereon_rtk_smooth_baseline_code`, `sidereon_rtk_prepare_cycle_slips`, `sidereon_rtk_prepare_dual_cycle_slips` and `sidereon_rtk_double_differences`: the steps before a baseline solve as calls of their own.
- The residuals and the covariance of the baseline of float and fixed RTK solutions, the covariance of the float ambiguities, and the float solution, the residual validation and the ambiguity satellites of a fixed one.
- `sidereon_ppp_fixed_solution_residuals` and `sidereon_ppp_fixed_solution_float_solution`.
- `sidereon_ppp_correction_lookup_with_ssr_biases`: the code and phase biases of an SSR stream in a precise point position, with a report on every observation. `sidereon_ppp_correction_lookup_with_stated_biases` takes biases that the caller states.
- `sidereon_residual_diagnostics`: normalized residuals, the largest one and the chi-square test in one call.
- `sidereon_araim_geometry_from_spp_solution`: the geometry for ARAIM from a finished position solution. `sidereon_araim_enumerate_fault_modes` lists the monitored fault modes with their prior probabilities.
- `sidereon_sp3_header`, `sidereon_sp3_header_text`, `sidereon_sp3_header_satellites`, `sidereon_sp3_comment_count`, `sidereon_sp3_comment` and `sidereon_sp3_skipped_records`: the header of an SP3 product, its comments, and how many records were left out for a satellite that is not known.
- `sidereon_sp3_clock_record` and `sidereon_sp3_clock_records_at`: the clocks of satellites that have no position at an epoch.
- `sidereon_sp3_state_samples` and `sidereon_sp3_ecef_state_to_eci`: the positions with velocities of a product, for the orbit fits, and an Earth-fixed state as an inertial one. `sidereon_sp3_positioning_accuracy_samples`: the accuracies that a position solve over the product takes.
- `sidereon_precise_ephemeris_samples_from_cubic_clock_samples`: a sample source with cubic clocks instead of linear ones.
- `sidereon_ephemeris_sample_with_source` samples any ephemeris source on a regular grid, with a limit of rows. `sidereon_compare_position_series_with_source` compares one with a reference series.
- `sidereon_check_sample_continuity_json`: the continuity check for samples that are in no SP3 product.
- `sidereon_sp3_merge_report_splices_influencing_json` and `sidereon_sp3_merge_report_violations_influencing_json`: the changes of source and the violations that a time window of a merged product rests on.
- `sidereon_precise_interpolant_artifact_product_epochs`, `sidereon_precise_interpolant_artifact_product_records` and `sidereon_precise_interpolant_artifact_is_memory_mapped`: the epochs and records of the product in a store.
- The product catalog: `sidereon_data_catalog_json`, `sidereon_data_center_catalog_json` and `sidereon_data_open_mirror`; the issues and dates to try with `sidereon_data_ultra_issue_candidates_json`, `sidereon_data_latest_ultra_sp3_json`, `sidereon_data_ultra_sp3_locations_json`, `sidereon_data_gim_date_candidates_json` and `sidereon_data_predicted_day_offset`.
- `sidereon_data_parse_archive_listing_json`, `sidereon_data_resolve_first_published` and `sidereon_data_published_issue_age_minutes`: the objects of an archive listing, the first of several products that it has, and the age of an issue.
- `sidereon_data_station_observations_json`, `sidereon_data_space_weather_json`, `sidereon_data_terrain_tile_json`, `sidereon_data_terrain_tile_index` and `sidereon_data_parse_terrain_tile_id`: file names and addresses of station observations, space weather and terrain. `sidereon_data_hgt_to_dted` converts an SRTM tile to DTED.
- `sidereon_exact_cache_build_commit_record`, `sidereon_exact_cache_verify_commit_record` and `sidereon_exact_cache_identity_sha256`: the commit record of a cache entry for programs that store the entry themselves.
- `SidereonRinexNavFile`: a whole navigation file of RINEX 2, 3 or 4. `sidereon_rinex_nav_file_parse` reads the header, every record with SBAS among them, the ionosphere, time offset and Earth orientation frames, and the blocks that do not read, each with its text, its line and the departures from the format that were read through. `sidereon_rinex_nav_file_new`, the `sidereon_rinex_nav_file_set_` and the `sidereon_rinex_nav_file_push_` functions make or change a file, and `sidereon_rinex_nav_file_encode` writes it. What was read and not changed is written byte for byte. A field that states a value the version of the file has no place for, or would state differently, is refused with its name when it is set, and nothing is added: the GLONASS health flags before RINEX 3.05, or a `toc` with half a second. Clear the field to write the record without it. Frames whose marker states the system and no satellite are read and written with an empty `satellite` and their `system`. `sidereon_rinex_nav_file_ionosphere_area`, `sidereon_rinex_nav_file_navic_nequick` and `sidereon_rinex_nav_file_push_navic_nequick` are for the ionosphere frames of NavIC L1.
- `sidereon_broadcast_ephemeris_select_record_at` and `sidereon_broadcast_ephemeris_select_by_iode_at`: the record that a broadcast product uses at a time, and the GPS record with a stated issue. `sidereon_broadcast_ephemeris_state_by_iode_at` gives the position and clock from the latter.
- `sidereon_broadcast_ephemeris_retain`: keeps the records that a function of the caller accepts.
- `sidereon_broadcast_ephemeris_report_counts`, `sidereon_broadcast_ephemeris_skipped`, `sidereon_broadcast_ephemeris_departure` and their messages: the blocks of the navigation file that were left out of a broadcast product, and the departures from the format that were read through.
- `sidereon_broadcast_ephemeris_sbas_records` and `sidereon_broadcast_sbas_record_position_clock`: the SBAS records of a broadcast product and the state that one gives.
- `sidereon_broadcast_glonass_record_values` and `sidereon_broadcast_glonass_record_clock_bias_s`: the health, group delays, flags and clock of a GLONASS record.
- `sidereon_broadcast_ephemeris_single_frequency_group_delay_s` and `sidereon_broadcast_group_delay_for_message`: the group delay that a single-frequency solve applies, at a time or from the delays of a record.
- `sidereon_broadcast_ephemeris_iono_corrections_at`: the ionosphere coefficients in effect at a time.
- `sidereon_broadcast_satellite_state_cnav`: the orbit and clock from the parameters of a GPS or QZSS CNAV message. `sidereon_broadcast_is_beidou_geo` tells a geostationary BeiDou satellite.
- `sidereon_broadcast_comparison_window_epochs`: the epochs of a comparison window as a list. `sidereon_broadcast_comparison_compare_window_with_limit` compares over a window with a stated limit of epochs; `sidereon_broadcast_comparison_default_max_epochs` is the one that `sidereon_broadcast_comparison_compare_window` has.
- `sidereon_coverage_grid_station_coverage` and `sidereon_coverage_grid_visible_outcomes`: the visible satellites, the largest elevation and the failed cells of each station, and whether each cell is visible, not visible or failed.
- `sidereon_label_states_time`: whether an epoch label and a count of seconds since J2000 state one instant.
- The header of a bias product: `sidereon_bias_set_header`, `sidereon_bias_set_header_text`, `sidereon_bias_set_header_row`, `sidereon_bias_set_header_row_text` and `sidereon_bias_set_dcb_meta`. `sidereon_bias_set_set_sinex_header` and `sidereon_bias_set_set_dcb_meta` give a set the header that it needs to be written in the other format.
- `sidereon_bias_set_source_line`, `sidereon_bias_set_source_line_bytes`, `sidereon_bias_set_line_counts`, `sidereon_bias_set_skipped_line` and `sidereon_bias_set_skipped_line_detail`: every line of a bias product, what it was read as, and why a line was left out. `sidereon_bias_set_record_slope_reference` gives the epoch that a value with a slope refers to.
- `sidereon_bias_set_clock_reference`, `sidereon_bias_ionosphere_free_coefficients` and `sidereon_bias_set_code_bias_model_m`: the observables that the satellite clocks refer to, and the code bias of an ionosphere-free pair against them. `sidereon_bias_set_receiver_code_osb_seconds` and `sidereon_bias_set_receiver_code_dsb_seconds`: the biases of a receiver.
- `SidereonRtcmStreamAssembler`: decodes an RTCM stream that arrives in pieces.
- `sidereon_rtcm_message_to_broadcast_record`: the broadcast record of a GPS, QZSS, NavIC, Galileo or BeiDou ephemeris message.
- `sidereon_rtcm_encode_frame_with_reserved` and `sidereon_rtcm_frame_reserved`: the reserved bits of a frame. `sidereon_rtcm_glonass_code_phase_biases_m`: the biases of a 1230 message in metres. `sidereon_rtcm_ssr_vtec_evaluate`: the ionosphere of one VTEC message without a correction store.
- `sidereon_sbas_read_ems_log` and `sidereon_sbas_read_rtklib_log` read an SBAS log under a policy and with a reference week. The lines without a record, the records that were not read and the departures are lists of their own.
- `sidereon_sbas_block_decode_with_policy`, `sidereon_sbas_block_encode_with_policy` and `sidereon_sbas_block_departures`: SBAS messages with an unknown preamble. `sidereon_sbas_geo_state_at`: the position and clock of a geostationary satellite from its navigation message.
- `sidereon_sbas_store_new_with_options`: a correction store that corrects a satellite with its fast or its long-term correction alone, or with a stated limit for the age of the corrections.
- `sidereon_sbas_error_model_from_store`: the error model for the protection levels from the corrections of a store. `sidereon_sbas_udre_variance_m2`, `sidereon_sbas_give_variance_m2`, `sidereon_sbas_sigma_air_multipath_m`, `sidereon_sbas_obliquity_factor` and `sidereon_sbas_sis_error_variance_m2` give its parts.
- `sidereon_sbas_iono_grid_unavailable_igps` and `sidereon_sbas_iono_grid_variance_at_ipp_m2`: the points of an SBAS grid that cannot be used, and the variance at a pierce point.
- `sidereon_ssr_store_query_code_bias` and `sidereon_ssr_store_query_phase_bias`: an SSR bias with its reference epoch, the reason when it cannot be used, and for a phase the token of its arc, which `sidereon_ssr_phase_continuity_token_info` reads. `sidereon_ssr_signal_physical` gives the signal behind an index of a bias message.
- `SidereonSsrSourceOptions` for a source with SSR corrections: several regional providers, satellite antennas and the attitude for corrections that refer to the centre of mass, and the long-term UT1 outside the UT1 table with a mark of its use.
- `sidereon_ephemeris_source_single_frequency_group_delay_s`: the group delay that belongs to the clock of any ephemeris source, also one with SBAS or SSR corrections.
- `sidereon_rinex_obs_epoch_v2`, `sidereon_rinex_obs_epoch_event_record` and `sidereon_rinex_obs_epoch_cycle_slips`: the receiver clock offset, the picoseconds, the event records and the cycle slips of an epoch of an observation file.
- `sidereon_rinex_obs_values_with_filter` and `sidereon_rinex_obs_pseudoranges_with_policy`: the values and the pseudoranges of stated systems and observation codes.
- `sidereon_rinex_obs_edit_header`: changes the marker, the observer, the receiver, the antenna and the position in the header of an observation file and lists what changed.
- `SidereonCrinexStream`: a compressed observation file as its records, read with `sidereon_crinex_stream_parse` or made with `sidereon_crinex_stream_new`, and written with `sidereon_crinex_stream_to_text`.
- `sidereon_multipath_combination_m` and `sidereon_multipath_arc_rms_m`: the multipath of a series of pseudoranges and phases.
- `sidereon_tec_grid_slant_tec` and `sidereon_tec_grid_slant_delay`: the TEC and the delay between a satellite and a receiver through a TEC grid, with the shell, the smallest elevation and the conversion to geodetic coordinates as options.
- `SidereonInsFilterState`: an inertial state with the full covariance of its errors. `sidereon_ins_filter_state_ekf_correct` and `sidereon_ins_filter_state_ukf_correct` apply one Kalman correction to it, and `sidereon_fusion_filter_create_with_state` starts a fusion filter from it; `sidereon_fusion_filter_create` takes the diagonal only.
- `sidereon_fusion_error_state_system_matrix`, `sidereon_fusion_error_state_transition_matrix`, `sidereon_fusion_error_state_process_noise`, `sidereon_fusion_error_state_predict_covariance`, `sidereon_fusion_joseph_covariance_update` and `sidereon_fusion_apply_error_state`: the steps of the inertial filter as matrices.
- `sidereon_fusion_covariance_reproject_psd` and `sidereon_fusion_covariance_is_psd`: takes the rounding errors out of a covariance of any size, and tests one.
- `sidereon_fusion_filter_last_correction`: the gain, the innovation covariance and the tests of the last update of a filter, and whether a satellite position used the Earth rotation from outside the UT1 table.
- `sidereon_fusion_filter_update_tight_with_source` and `sidereon_fusion_filter_update_tight_time_sync_with_source`: updates with raw observations over any ephemeris source.
- `sidereon_fusion_rts_history_epoch_state`, `sidereon_fusion_rts_history_epoch_covariance` and `sidereon_smoothed_fusion_trajectory_epoch_state`: the velocity, the attitude, the biases and the receiver clock of a recorded and of a smoothed epoch.
- `sidereon_fusion_filter_state_json` and `sidereon_fusion_filter_restore_state_json`: the state of a fusion filter as JSON.
- `sidereon_spp_solution_ionosphere_models`: the ionosphere model that corrected each system of a position solution.
- `ionosphere` in `SidereonEphemerisSourceRefV2`: the ionosphere coefficients of every system for the solves over a source, QZSS and NavIC included, in place of those of its product. `navic_l1` is the set of the NavIC L1 message with its area, and `sidereon_klobuchar_area_contains` tells whether a receiver is in it. `sidereon_ephemeris_source_ionosphere_at` gives the ones in effect at a time.
- `sidereon_klobuchar_gps_2004_01_01`: the GPS coefficients that RTKLIB takes where it has no set, for a caller who wants to state them. `sidereon_galileo_nequick_use_gps_klobuchar`: the value for `galileo_nequick` that corrects Galileo with the GPS set.
- `sidereon_broadcast_ionosphere_delay_m`: the delay of a broadcast model at an instant in any time scale.
- `sidereon_validate_solution_values`: the checks of `sidereon_validate_receiver_solution` for a solution whose handle is no longer there.
- `sidereon_ppp_measurement_weights_from_sigmas`: the weights for code and phase noise in metres.
- `sidereon_almanac_search_defaults`, `sidereon_atmosphere_reference_indices`, `sidereon_standard_magnitude_range_km`, `sidereon_oem_default_version`, `sidereon_opm_default_version`, `sidereon_tdm_default_version` and `sidereon_ntrip_gga_position_init`: the values that the engine takes where none is stated.
- `sidereon_sp3_merge_options_validate`: the check of the merge options without products.
- `sidereon_ssr_store_staleness_s`, `sidereon_ssr_store_set_staleness_s` and `sidereon_ephemeris_source_ref_ssr_with_store_staleness`: the longest age of a correction as a property of the store.
- `sidereon_cdm_snapshot_json`, `sidereon_oem_snapshot_json` and `sidereon_opm_snapshot_json`: a complete message as JSON, and `sidereon_cdm_from_snapshot_json`, `sidereon_oem_from_snapshot_json` and `sidereon_opm_from_snapshot_json`: a message from that JSON or from own values, which the KVN and XML writers then take.
- `sidereon_cdm_relative_state`, `sidereon_oem_segment_states`, `sidereon_oem_segment_covariances`, `sidereon_opm_state` and `sidereon_opm_covariance`: the numbers of a message as structures.
- `sidereon_sgp4_satellite_from_elements` and `sidereon_sgp4_satellite_from_tle`: an SGP4 satellite from own elements or from a TLE handle, and `sidereon_sgp4_satellite_element_set`, its elements. Refused elements name their field in the engine error, family `SIDEREON_ENGINE_ERROR_FAMILY_SGP4`. `sidereon_tle_from_sgp4_satellite` makes a TLE handle of any satellite, such as one read from an OMM, for the passes, look angles, ground tracks, visibility, coverage, constellations and reduced orbits. Such a handle has no lines, so `sidereon_tle_to_lines`, `sidereon_tle_metadata` and `sidereon_omm_from_tle` refuse it.
- `sidereon_tle_encode`, `sidereon_tle_line_checksum`, `sidereon_tle_encode_catalog_number` and `sidereon_tle_decode_catalog_number`: TLE lines from own elements, and the parts of a line.
- A mode for times outside the UT1 table, and a report of its use, in the searches over UTC microseconds: `sidereon_tle_find_passes_with_validity`, `sidereon_tle_ground_track_with_validity`, `sidereon_tle_batch_ground_tracks_with_validity`, `sidereon_satellite_constellation_visible_with_validity`, `sidereon_satellite_constellation_ground_tracks_with_validity`, `sidereon_satellite_constellation_passes_with_validity` and `sidereon_coverage_look_angles_with_validity`.
- `sidereon_visibility_outcomes_from_satellites`: for each satellite whether it is above an elevation, below it, or without a position and why.
- Closest approaches of satellite handles: `sidereon_find_tca_candidates`, `sidereon_find_tca_conjunctions`, `sidereon_find_tca_conjunctions_with_propagated_covariance`, `sidereon_screen_tca_candidates`, `sidereon_screen_tca_conjunctions`, `sidereon_screen_tca_conjunctions_with_propagated_covariance` and `sidereon_screen_tca_satellite_catalog`. `sidereon_tca_collision_probability_with_propagated_covariance` takes a known approach.
- `sidereon_screen_catalog_pairs` and `sidereon_screen_state_vector_catalog`: the close pairs of a catalog of states at one epoch, the second with their collision probability.
- `sidereon_last_propagation_ut1_degraded`: whether the last propagation, force or fit of the thread used UT1 from outside the table.
- `sidereon_state_propagation_derivative`, `sidereon_dense_output_eval` and `sidereon_dense_output_segments`: the derivative of a state under a force model, and the state and the steps of a continuous output.
- `sidereon_orbit_source_steps_from_sp3` and `sidereon_orbit_source_steps_from_tle`: the positions that a reduced orbit is fitted to, with the reason for each step without one.
- `sidereon_reduced_orbit_fit_with_validity`, `sidereon_reduced_orbit_position_with_validity`, `sidereon_reduced_orbit_position_velocity_with_validity`, `sidereon_reduced_orbit_drift_with_validity`, `sidereon_reduced_orbit_fit_piecewise_with_validity`, `sidereon_reduced_orbit_piecewise_position_with_validity`, `sidereon_reduced_orbit_piecewise_position_velocity_with_validity` and `sidereon_reduced_orbit_piecewise_drift_with_validity`: reduced orbits after the end of the UT1 table, with the long-term UT1 where `permissive_ut1` is true, and a mark that it was used. `sidereon_reduced_orbit_fit_source_with_validity`, `sidereon_reduced_orbit_drift_source_with_validity`, `sidereon_reduced_orbit_fit_piecewise_source_with_validity` and `sidereon_reduced_orbit_piecewise_drift_source_with_validity` do the same over an SP3 product or an SGP4 satellite, with a limit on the number of steps.
- `sidereon_signal_replica_with_limit`: a code replica with a stated limit on its samples.
- `sidereon_find_sun_elevation_crossings`: sunrise, sunset and the ends of a twilight over a station.
- A mode for times outside the UT1 table, and a report of its use, for the Sun, the Moon and the planets: `sidereon_sun_az_el_with_validity`, `sidereon_moon_az_el_with_validity`, `sidereon_moon_illumination_with_validity`, `sidereon_find_moon_elevation_crossings_with_validity`, `sidereon_find_moon_transits_with_validity`, `sidereon_almanac_meridian_transits_with_validity`, `sidereon_observe_with_validity` and `sidereon_observe_spk_body_with_validity`. The functions without the suffix keep refusing such times.
- `sidereon_with_ut1_validity`: a computation of the caller at time scales with a UT1 from outside the table.
- `sidereon_observe_with_time_scales`: a body at time scales with own UT1 values.
- `sidereon_apparent_geocentric`, `sidereon_topocentric_apparent`, `sidereon_almanac_geocentric_ecliptic` and `sidereon_almanac_moon_phase_deg`: apparent positions of date, the ecliptic longitude and latitude of one, and the phase angle of the Moon at a UTC time. `sidereon_sun_moon_ecef_with_polar_motion` gives the Sun and the Moon in the Earth-fixed frame of the true pole.
- `SidereonTimeTables`: leap seconds and UT1 values of the caller or of a file, with `sidereon_timescales_from_scale_with_tables`, `sidereon_timescales_from_instant_with_tables` and `sidereon_timescales_from_utc_unix_time_with_tables`.
- `sidereon_timescales_coordinate_times`, `sidereon_time_tt_to_tcg_jd`, `sidereon_time_tcg_to_tt_jd`, `sidereon_time_tdb_to_tcb_jd` and `sidereon_time_tcb_to_tdb_jd`: TCG and TCB.
- The samples of an Earth orientation file: `sidereon_eop_ut1_entries`, `sidereon_eop_polar_motion_samples`, `sidereon_eop_iers2010_samples`, `sidereon_igs_erp_polar_motion_samples` and `sidereon_igs_erp_iers2010_samples`; and providers of own samples: `sidereon_eop_polar_motion_provider_new` and `sidereon_iers2010_earth_orientation_provider_new_with_tables`.
- `sidereon_eop_leap_second_expiration`: whether a leap second file has expired at a date.
- `sidereon_igs_erp_evaluate`: Earth rotation parameters at an instant of any time scale. `sidereon_igs_erp_restore_zonal_tides`, `sidereon_zonal_tide_ut1r_correction`, `sidereon_zonal_tide_ut1s_correction` and `sidereon_lunisolar_fundamental_arguments` give the zonal tides of UT1 and the length of day.
- `sidereon_earth_orientation_from_time_scales`, and conversions of a state with its velocity between ITRF and GCRF: `sidereon_earth_orientation_itrf_to_gcrf_state_km`, `sidereon_earth_orientation_gcrf_to_itrf_state_km` and the two forms of an IERS 2010 provider that end in `_state_km_at_tdb_seconds`.
- `sidereon_frame_gcrs_to_teme`, `sidereon_frame_gcrs_to_true_of_date_matrix` and `sidereon_frame_catalog_parameters_at`, the parameters of a published frame transformation at a year.
- `SidereonSpkKernels`: states from several SPK kernels together. `sidereon_spk_file_record`, `sidereon_spk_segments` and `sidereon_spk_segment_state` read the parts of one kernel, and `sidereon_spk_inertial_frame_name` and `sidereon_spk_inertial_frame_rotation` give the inertial frames.
- `sidereon_event_find_crossings`, `sidereon_event_find_extrema` and `sidereon_event_find_state_changes`: the events of a function of the caller over a time window. `sidereon_event_bisect`, `sidereon_event_bisect_iterations` and `sidereon_event_sign_change_bracketed` refine one of them.
- `sidereon_acceleration_difference_quotient_partials` and `sidereon_force_model_difference_quotient_partials`: the partial derivatives of an acceleration of the caller, or of a force model, by difference quotients.
- `sidereon_spherical_harmonic_gravity_from_coefficients` and `sidereon_spherical_harmonic_gravity_info`: a gravity field from own coefficients, and the constants of a field.
- `SidereonSolidEarthTideOptions`: solid Earth tides with own constants, by `sidereon_solid_earth_tide_gravity_new_with_options`. `sidereon_solid_earth_tide_coefficient_corrections_at_epoch` and `sidereon_solid_earth_tide_coefficient_corrections_for_bodies` give the corrections of the coefficients.
- `sidereon_solid_earth_pole_tide_coefficient_correction` gives the correction of the pole tide to the coefficients of degree 2 and order 1, and `sidereon_solid_earth_pole_tide_gravity_new_with_constants` its force with own constants of the Earth.
- `sidereon_atmosphere_nrlmsise00_detailed`: the densities of the species, the temperature of the exosphere and own switches of NRLMSISE-00. `sidereon_atmosphere_local_solar_time` gives the local solar time.
- `sidereon_nmea_write_gga_fields`: a GGA sentence with the altitude above mean sea level and the geoid separation. `sidereon_nmea_write_gns`, `sidereon_nmea_write_hdt`, `sidereon_nmea_write_ths`, `sidereon_nmea_write_rot` and `sidereon_nmea_write_proprietary` write the other sentences from own values.
- `sidereon_nmea_accumulator_new_with_options`: an accumulator with a start date and a limit of sentences for an epoch.
- `sidereon_ntrip_sourcetable_casters`, `sidereon_ntrip_sourcetable_networks`, `sidereon_ntrip_sourcetable_record_kinds`, `sidereon_ntrip_sourcetable_record_field_count` and `sidereon_ntrip_sourcetable_record_field`: every record of a sourcetable. `sidereon_ntrip_format_gga` writes the position message without a client.
- `sidereon_scenario_simulate_json_with_source`: a scenario over any ephemeris source. `sidereon_scenario_source_fingerprint` and `sidereon_ionex_content_fingerprint` give the digests that a scenario declares.
- `sidereon_scenario_validate_json`, `sidereon_scenario_epochs_from_json` and `sidereon_scenario_satellites_from_json`: the check, the epochs and the satellites of a scenario without a simulation.
- `sidereon_scenario_epoch_pseudoranges` and `sidereon_scenario_to_rinex_obs`: simulated observations as input of a position solve and as a RINEX file.
- `sidereon_geofence_crossings`: the crossings of a track without position uncertainty. `sidereon_geofence_distance_planar_fast` and `sidereon_geofence_planar_fast_path_applies` give the fast distance to the boundary, and `sidereon_geofence_vertices` and `sidereon_geofence_edge_count` the shape of a fence.
- `sidereon_geoid_grid_info` and `sidereon_geoid_grid_sample`: the extent and the samples of a geoid grid. `sidereon_coarse_orthometric_height_m` and `sidereon_coarse_ellipsoidal_height_m` convert heights with the coarse built-in grid.
- `sidereon_geodesic_ellipsoid_properties` and `sidereon_geodesic_ellipsoid_grs80`: the radii, the flattening and the area of an ellipsoid, and GRS80.
- `sidereon_gnss_almanac_record_health` and `sidereon_gnss_almanac_record_toa`: the decoded health of an almanac record and its time of applicability as an instant.
- `sidereon_galileo_effective_ionisation_level`: the ionisation level that the Galileo coefficients give.
- `sidereon_sidereal_periodicity_strength_with_sample_interval`: the scores of periods for samples of any interval.
- `sidereon_signal_weighted_psd_hz`, `sidereon_signal_weighted_code_rate_hz` and `sidereon_signal_weighted_autocorrelation`: a signal of several weighted modulations.

### Changed

- Depend on the published `sidereon` and `sidereon-core` 4.16.0 releases and `trust-region-least-squares` 0.15.0.
- The init functions give what the engine corrects by default: the ionosphere and the troposphere are both on after `sidereon_spp_inputs_init`, its `_v2` and `_v3` forms, `sidereon_spp_batch_input_v3_init`, `sidereon_static_position_epoch_v3_init`, `sidereon_rtklib_spp_inputs_init` and `sidereon_spp_inputs_init_for_sbas`. Both were off, so set only the fields you need to change. The mean difference of single-frequency positions with and without the corrections at three stations is 19.8 m, 20.2 m and 14.1 m; the mean error is 3.2 m, 3.2 m and 1.5 m with them, and 18.0 m, 18.4 m and 14.0 m without. To get the old result, set `ionosphere` and `troposphere` to false. A struct filled with zeros keeps its meaning: both are off.
- Eight zeros in `klobuchar_alpha` and `klobuchar_beta` state no GPS set. With the ionosphere on, a solve takes the GPS coefficients that the navigation product states for reception. Without any there, and where a satellite needs them, it is refused with `SIDEREON_STATUS_SOLVE` and the field `klobuchar` in the payload of `sidereon_last_engine_error_payload`. It took RTKLIB's coefficients of 2004-01-01 in both cases. This holds for `sidereon_solve_rtklib` and for epochs assembled from files without a GPS set too. The position with the set of 2004 against that of the product differs by 6.0 m and 6.1 m on average at two stations by day, at most 7.2 m, and not at a third by night. To get the old result, state the set that `sidereon_klobuchar_gps_2004_01_01` gives.
- Galileo takes NeQuick-G where the navigation product states `GAL` coefficients for reception and `galileo_nequick.present` is false, in solves of rows and of files. It took the GPS Klobuchar delay. The default of `sidereon_rinex_spp_options_v2_default` and `sidereon_rinex_spp_options_v3_init` is `SIDEREON_GALILEO_IONOSPHERE_MODEL_BROADCAST`; it was `SIDEREON_GALILEO_IONOSPHERE_MODEL_GPS_KLOBUCHAR`, which options filled with zeros still state. Positions of a GPS and Galileo station move by 0.47 m on average at night, at most 0.61 m. An epoch with 7 Galileo satellites takes about 4 ms, against 0.1 ms. To get the old result, state `SIDEREON_GALILEO_IONOSPHERE_MODEL_GPS_KLOBUCHAR` for files and what `sidereon_galileo_nequick_use_gps_klobuchar` gives in `galileo_nequick` for rows.
- Every solve except `sidereon_solve_rtklib` puts the BeiDou coefficients into the model of BDS-SIS-ICD-B1I-3.0, 5.2.4.7. It put them into the GPS form of the Klobuchar model, as RTKLIB does. The BeiDou model has its own geometry and time, and its delay is on B1I, from where it is scaled to the carrier; the old delays were scaled from L1. With a broadcast set of 2020 the delays above 50 degrees change by 0.7 m (RMS) by day and 0.3 m at night, and below 20 degrees by 2.1 m and 0.3 m, at most by 7.2 m. Positions from BeiDou alone move by 1 m in Beijing, 2 m in Singapore and 0.6 m in Prague by day, on average. No option gives the old form. A GPS set stated as the BeiDou set goes into the BeiDou model; to correct BeiDou with the GPS set, state the sets of the solve in `SidereonEphemerisSourceRefV2` with `beidou.present` false.
- QZSS satellites take the QZSS coefficients of the product and NavIC satellites the NavIC coefficients, each inside the area that the set is for. Both took the GPS set. At noon in Tokyo the delays of QZSS satellites change by 1.2 m to 1.7 m. To get the old result, state the sets of the solve in `SidereonEphemerisSourceRefV2` with these two not present.
- `sidereon_solve_with_fallback` and its other forms take the ionosphere coefficients of the broadcast product for the precise solve where the inputs state none. They took the GPS set for BeiDou and Galileo. The precise position of a GPS and BeiDou example at noon moves by 0.30 m near Prague and 1.22 m in Tokyo. To get the old result, solve over the precise source with `sidereon_solve_spp_v3` and state the coefficients.
- A solve over an SBAS-corrected source (`SIDEREON_EPHEMERIS_SOURCE_KIND_SBAS_CORRECTED`) with the ionosphere on takes the ionosphere grid of the store for every satellite, where the inputs state no grid and no coefficients and the grid is usable at reception. It took the Klobuchar delay. This holds for the solves of rows, batches, static positions, fault detection, velocities, epochs from RINEX and RTCM, and the broadcast solve of a fallback. A satellite outside of the grid is left out with `SIDEREON_SPP_REJECTION_REASON_SBAS_IONO_UNCOVERED`, so a solution can have fewer satellites, or fail with too few. `sidereon_spp_solution_ionosphere_models` tells what a solution took. To get the old result, state the coefficients: in the inputs, or in `ionosphere` of `SidereonEphemerisSourceRefV2`. `sidereon_sbas_solve_broadcast` and its other forms took the grid already and put it before stated coefficients, as before. The fast NeQuick-G arithmetic is refused beside the grid, as beside a stated one.
- `sidereon_rinex_spp_inputs_epoch_inputs_v3` gives the grid of epochs that were assembled over such a source in `sbas_iono`, without the coefficients of the product. The pointer belongs to the assembled inputs.
- A solve with `SIDEREON_PSEUDORANGE_CODE_IONOSPHERE_FREE` and `ionosphere` true is refused with `SIDEREON_STATUS_INVALID_ARGUMENT`. It subtracted the delay of the first carrier from a combination that has none. Set `ionosphere` to false, which is no longer what the init functions give.
- Eight zeros in `beidou_klobuchar_alpha` and `beidou_klobuchar_beta` with `beidou_klobuchar_enabled` true state no BeiDou set. BeiDou takes the set of the product then, and without one the GPS coefficients; it took RTKLIB's coefficients of 2004-01-01. To get the old result, state the set that `sidereon_klobuchar_gps_2004_01_01` gives as the BeiDou set.
- A static solve whose `initial_position_m` is zero starts at the `initial_guess` of its first epoch. It started at the centre of the Earth. Apart from rounding the position is the same where both converge. To start at the centre of the Earth, leave the guess of the epochs zero too.
- `SIDEREON_RAIM_WEIGHTS_MODE_BY_SATELLITE` needs a weight for every used satellite and refuses one that is there twice, with `SIDEREON_STATUS_INVALID_ARGUMENT`. A satellite without a weight had the weight 1, and of two weights the last one counted. State 1 for the satellites you left out to get the old result, or use `SIDEREON_RAIM_WEIGHTS_MODE_UNIT` for equal weights.
- A ratio threshold for the integer ambiguities is 0, which turns the test off, or at least 1, in the LAMBDA searches, fixed precise point positions and RTK. Values between them are refused; they accepted every result, as 0 does. RTK refused 0 and accepts it now.
- The `signal_policy_entries` of `SidereonRinexSppOptionsV3` refuse an empty list of codes and a code that is there twice. A system that no entry names keeps its default codes, as before.
- `sidereon_atmosphere_input_default` leaves `f107`, `f107a` and `ap` as NaN, and `sidereon_atmosphere_nrlmsise00` refuses them until they are stated. It filled in 150, 150 and 4, a quiet Sun, for a day whose values were not given. To get the old result, state the values of `sidereon_atmosphere_reference_indices`.
- `base_satellite_positions` and `rover_satellite_positions` of the RTK epochs refuse an empty list. NULL with a count of 0 takes the shared positions; so did an empty list.
- `sidereon_screen_tca_catalog` lists a satellite whose line is empty, longer than 128 bytes or not valid UTF-8 in `sidereon_tca_catalog_report_errors_json`, as it does for other lines that are no TLE, and screens the rest. These lines ended the call with `SIDEREON_STATUS_INVALID_ARGUMENT`, so read the list where you relied on that. A NULL line still ends the call.
- The error record of the relative motion functions names `chief` as the field where the state of the chief gives no orbital frame.
- An instant outside the UT1 table that a function refuses gives `SIDEREON_STATUS_UT1_OUTSIDE_COVERAGE` in `sidereon_observe`, `sidereon_observe_spk_body`, the look angles, positions and illumination of the Sun and the Moon and the functions that fill a `SidereonTimeScales`, as in the others. They gave `SIDEREON_STATUS_INVALID_ARGUMENT` or `SIDEREON_STATUS_SOLVE`. The engine error is as before.
- The same status is given by the ground tracks and look angles of TLE satellites, single, in batches and for constellations, `sidereon_doppler_range_rate_and_ratio` and `sidereon_doppler_shift`, observables and states of ephemeris sources, the broadcast solves and their velocities, solutions of RINEX epochs, DGNSS and precise point positions, reduced orbits, orbit fits, with estimated parameters too, orbit scores, static reference stations of which every mode fails for it, propagated states, decay estimates, close approaches, eclipse seasons, comparisons of broadcast records and ERP products. They gave `SIDEREON_STATUS_SOLVE` or `SIDEREON_STATUS_INVALID_ARGUMENT` where another error carried the refusal.
- `sidereon_tle_batch_look_angles` and `sidereon_tle_batch_ground_tracks` give the status of the refusal of one satellite as the functions for a single one do: `SIDEREON_STATUS_INVALID_ARGUMENT` for an epoch out of range. They gave `SIDEREON_STATUS_SOLVE` for every refusal.
- Beside a list that is too short the other outputs of a call are zero. 20 functions left a value there, or the first of two lists: `sidereon_signal_acquire`, `sidereon_rtcm_decode_frame`, `sidereon_rtcm_message_text`, `sidereon_rtcm_stream_diagnostics_departure`, `sidereon_fusion_velocity_match_outage`, `sidereon_omm_catalog_malformed_record`, `sidereon_omm_array_skipped`, `sidereon_satellite_metadata_cospar_id`, `sidereon_satellite_metadata_block`, `sidereon_sp3_merge_report_continuity_selected_nodes`, `sidereon_ssr_store_evaluate_vtec`, `sidereon_ssr_ingest_refusal`, `sidereon_eq2rv`, `sidereon_mee2rv`, `sidereon_reduced_orbit_position_velocity`, `sidereon_reduced_orbit_piecewise_position_velocity`, `sidereon_track_filter_position_innovation`, `sidereon_track_filter_state_innovation`, `sidereon_sun_moon_eci_batch` and `sidereon_sun_moon_ecef_batch`. `out_required` has the needed length, as before.
- The refusal of one epoch of a batch or a static solve names that epoch in every case, counted from 0: `epoch 1` is the second one.
- What is named twice is refused, where each satellite, ambiguity or row counts once. Name each one once.
  - Precise point positions refuse an epoch with an ambiguity id or a satellite that is there twice. Both observations were taken, and the satellite counted twice. Two signals of one satellite are solved as before: state an ambiguity id of its own for each, and different signal fields or carrier frequencies. The float and fixed solves and the fault exclusion give `SIDEREON_STATUS_SOLVE` with the ambiguity id of the later observation, the kinematic solve and `sidereon_ppp_solve_velocity_least_squares` give `SIDEREON_STATUS_INVALID_ARGUMENT`.
  - `sidereon_ppp_solve_velocity_least_squares` gives `SIDEREON_STATUS_INVALID_ARGUMENT` for every input value it refuses, such as a sigma that is not positive. It gave `SIDEREON_STATUS_SOLVE`, which stays the status for too few observations and a singular geometry.
  - The RTK arcs refuse a satellite that the base or the rover names twice in one epoch, with `SIDEREON_STATUS_INVALID_ARGUMENT` and its name, in the sequential, static, wide-lane and ionosphere-free functions. The arc solves took the last of the two observations.
  - `sidereon_raim_fde_design` and `sidereon_reliability_design` refuse two rows with one id, with `SIDEREON_STATUS_INVALID_ARGUMENT`. `sidereon_reliability_araim` and `sidereon_sbas_protection_levels` refuse a satellite that is there twice as insufficient geometry. The protection level of such a geometry came out too small.
- `sidereon_fusion_filter_restore_state` leaves the filter as it was when it refuses the bytes. A state with a refused receiver clock had already replaced the navigation state.
- SBAS records of a RINEX 2.10 navigation file are ordered by their message frame time as a second of the GPS day, as that version defines it. It was taken for a second of the week, so around midnight another record could be used. `sidereon_solve_rtklib` keeps the old order, which is that of RTKLIB.
- The refusal to write a CODE DCB product with receivers as Bias-SINEX names the DOMES number, for which the format has no place. It said `cannot fit format`. To write such a product, read it from a text that names the receivers by their four-character codes alone.
- The header states what `sidereon_eclipse_shadow_fraction` and `sidereon_eclipse_shadow_fraction_with_model` give: the hidden part of the Sun, 0 in sunlight and 1 in full shadow. It called the value the illumination. The results are unchanged.
- `sidereon_coverage_grid_max_elevation_deg`, `sidereon_coverage_grid_visible_mask`, `sidereon_coverage_grid_access_counts` and the `try` forms of the last two refuse a grid with a failed cell, with the error of the cell. They gave the values without the satellite, as if it were below the threshold. Use `sidereon_coverage_grid_station_coverage` or `sidereon_coverage_grid_visible_outcomes` to keep the other satellites.
- Precise point positions refuse an epoch whose `civil`, split Julian date and `t_rx_j2000_s` state different instants, in the float, fixed and kinematic solves and in `sidereon_ppp_corrections_build`. Each correction read one or the other, so a contradiction gave a position with corrections for another time. The parts agree within 1e-4 s, `civil` and the Julian date also in another time scale of observation files. State the same instant three times. A source made of a function of the caller counts in its `time_scale`, where `has_time_scale` is set.
- `sidereon_dgnss_apply_corrections` and the DGNSS position solves match corrections by satellite, not by the text of the name. A rover row `G5` takes the correction of base `G05`; it was dropped.
- `sidereon_reduced_orbit_fit_sp3_source`, `sidereon_reduced_orbit_fit_tle_source`, `sidereon_reduced_orbit_drift_sp3_source`, `sidereon_reduced_orbit_drift_tle_source` and the piecewise forms refuse a window with a step for which the source has no position. They fitted or compared the other steps. Choose a window that the source covers.
- `sidereon_reduced_orbit_piecewise_drift_sp3_source` and `sidereon_reduced_orbit_piecewise_drift_tle_source` refuse an orbit that was fitted in another time scale than that of the source, the one of the SP3 header or UTC. They read its times in the scale of the source, which displaces the orbit by 18 s between GPS time and UTC. Fit the orbit in the scale of the source. `sidereon_reduced_orbit_drift_sp3_source` and `sidereon_reduced_orbit_drift_tle_source` get no scale with the elements, so the header states which one they read.
- `sidereon_rinex_repair_obs` sorts and joins the epochs between two event or cycle slip records too, and the records keep their place. A file with such records kept its order and its epochs that are there twice. With `sort_records` false the epochs keep the order of the file, and an epoch that is there twice is joined where it is first; they were sorted all the same. No option gives the old result for a file with events: use the product as parsed.
- RINEX 4 `> ION`, `> STO` and `> EOP` markers that state the system and no satellite number are read. They were listed as malformed blocks, and `sidereon_parse_rinex_iono_corrections` refused a file with such an `> ION` marker.
- `sidereon_encode_rinex_nav`, `sidereon_rinex_encode_nav` and `sidereon_encode_rinex_nav_v4_modern` refuse a record that states a value the format has no place for, or would state differently, and name the field. They left the value out or changed it: a Galileo group delay on a GPS record, a `toc` with a fraction of a second, a fit interval of 21600 s for QZSS. Clear the field to write the record without it.
- `sidereon_modern_broadcast_record_to_rinex` refuses a `toc`, `toe`, `clock.toc_sow` or `elements.toe_sow` that is not the instant the frame states by `clock_epoch` and the time of week. It wrote the frame, which read back with other instants.
- `sidereon_nmea_write_gga` refuses a number that is not finite, a time or a coordinate out of range, a coordinate with more than 9 decimals and a sentence longer than 1024 bytes with `SIDEREON_STATUS_INVALID_ARGUMENT`. It wrote `NaN` or `inf` into the sentence.
- `sidereon_visible_from_satellites` and `sidereon_satellite_constellation_visible` give the error of a satellite that cannot be computed. They left it out, as if it were below the mask.
- Options without an effect are refused where they are stated with a value other than the default. They were ignored. Leave them at the values of the init functions:
  - `limit`, `earth` and `shadow_passes` in `sidereon_eclipse_season_gnss_turn_seasons`; `limit`, `scan_step_s`, `time_tolerance_s` and `shadow_passes` in `sidereon_eclipse_season_geometry`. The calls for a constellation take one set of options for both kinds of season and accept all of them.
  - `satellites` in `sidereon_clock_series_jumps` and `sidereon_post_event_broadcast_seed`, where the series or the event names the satellite.
  - `file_stamp`, `set_interval`, `set_time_of_last_obs`, `set_obs_counts` and `drop_empty_records` in `sidereon_rinex_repair_nav`; they are for observation files.
  - `carrier_hz` in the calls that predict ranges, and in `sidereon_predict_ranges_with_media` without an ionosphere delay. Predict observables for a Doppler shift.
  - The SISRE weights in `sidereon_prediction_quality_continuity`.
  - `velocity_half_step_s` in `sidereon_score_orbit_with_hermite_reference`.

## [4.15.0] - 2026-12-28

### Added

- `sidereon_bias_set_code_osb_seconds_in_time_scale`, `sidereon_bias_set_phase_osb_cycles_in_time_scale` and `sidereon_bias_set_code_dsb_seconds_in_time_scale`: the bias lookups with the time scale of the epoch as a `SidereonTimeScale` code. Nothing is converted: a scale other than that of the product gives `SIDEREON_BIAS_LOOKUP_STATUS_UNSUPPORTED_SCALE` with both scales. The functions without the ending read the epoch on the scale of the product, as before.
- `sidereon_code_dcb_options_init`: the options for reading a CODE DCB file, with GPS time as the time scale. A `SidereonCodeDcbOptions` filled with zeros still reads the file in UTC, and `sidereon_bias_set_code_dsb_seconds_in_time_scale` then refuses GPS time. Initialize the options with the function or set `time_scale` to `SIDEREON_TIME_SCALE_GPST`.
- `sidereon_tle_batch_exact_passes_error_payload`: why a satellite of a batch has no passes.
- `sgp4_code` in the `invalid_input` payloads of the pass searches: the error code of SGP4, such as 6 for a satellite that has decayed, and `null` where SGP4 gave none.

### Changed

- Depend on the published `sidereon` and `sidereon-core` 4.15.0 releases and `trust-region-least-squares` 0.15.0.
- `sidereon_sp3_merge`, `sidereon_sp3_merge_v2`, `sidereon_sp3_merge_input_identity` and `sidereon_sp3_merge_input_identity_v2` refuse an empty list of systems (`systems` not NULL, `system_count` 0) with `SIDEREON_STATUS_INVALID_ARGUMENT`. They took it as no filter and used every system, so a caller whose computed list was empty got all constellations. To merge every system, set `systems` to NULL and `system_count` to 0, as `sidereon_sp3_merge_options_init` does.
- The same rule holds for the other lists that NULL leaves out. A pointer that is not NULL with a count of 0 is now refused; it was taken as if the list were left out. Write NULL and 0 for that.
  - `systems` of `sidereon_sp3_geometry_visible`, `sidereon_sp3_geometry_visibility_series` and `sidereon_sp3_geometry_passes`, which kept every system.
  - `signal_pairs` of `SidereonRtkRinexArcOptions` and `SidereonRtkRinexDualArcOptions`, which used the default GPS signals.
  - `weights` of `SidereonStaticPositionEpoch`, `SidereonStaticPositionEpochV3` and `SidereonSgp4FitConfig`, which left the measurements unweighted.
- A selection of satellites that is switched on and holds none is refused with `SIDEREON_STATUS_INVALID_ARGUMENT`. The result was empty with `SIDEREON_STATUS_OK`, which looks like a search that found nothing.
  - `satellites` with `kind` `SIDEREON_SATELLITE_SELECTION_KIND_SATELLITES` and a `satellite_count` of 0 in the options of `sidereon_sp3_orbit_events`, its `_v2` and `_v3` forms, `sidereon_sp3_clock_events` and `sidereon_broadcast_events`, and of `sidereon_clock_series_jumps` and `sidereon_post_event_broadcast_seed`, which take the same options. For every satellite, set `kind` to `SIDEREON_SATELLITE_SELECTION_KIND_ALL`.
  - `satellites_enabled` true with a `satellite_count` of 0 in `SidereonRinexSppOptionsV3`. For every satellite, set `satellites_enabled` to false.
- `sidereon_sp3_merge` and `sidereon_sp3_merge_v2` refuse `outlier_reject_enabled` 1 with a mean or median combine, which ignored it. Set it to 0 there: these two leave out outliers by `position_tolerance_m` and `clock_tolerance_s`.
- A time window that ends before it starts is an error in every function that searches or samples one, also in `sidereon_tle_batch_find_exact_passes`, `sidereon_eclipse_season_constellation_serial` and `sidereon_eclipse_season_constellation_parallel` without satellites. These two season searches returned `SIDEREON_STATUS_OK` with the error in the result of each satellite; they now return `SIDEREON_STATUS_INVALID_ARGUMENT` and no result, so check the status of the call. The full-precision pass searches, `sidereon_sp3_geometry_passes`, `sidereon_sp3_geometry_visibility_series` and other functions returned an empty result. Equal ends are one instant in all of them: `sidereon_tle_find_passes` and `sidereon_satellite_constellation_passes` refused them and now return no passes, and `sidereon_eclipse_seasons` refused them and now gives the season under way at that instant. `sidereon_almanac_lunar_solar_eclipses` could return an eclipse whose maximum is at that instant, and now returns none, as `sidereon_almanac_lunar_solar_eclipses_jd` does.
- The pass searches return `SIDEREON_STATUS_INVALID_ARGUMENT` for a satellite that has no SGP4 state anywhere in the window, such as one that decayed before it, with the field `elements` in the payload of `sidereon_last_engine_error_payload`. They returned an empty list, as for a satellite that stays below the horizon.
- `sidereon_tle_batch_find_exact_passes` returns the passes of the other satellites when SGP4 refuses the elements of one, or gives no state for it in the window, and also when the lines of one are no valid TLE, such as a mean motion of 0, a wrong checksum, or a line that is empty, longer than 128 bytes or not valid UTF-8. Lines like these ended the whole call with `SIDEREON_STATUS_INVALID_ARGUMENT`, so check the satellites one by one where you relied on that. Only a NULL line still ends the call. For such a satellite `sidereon_tle_batch_exact_passes_pass_count`, `sidereon_tle_batch_exact_passes_values`, `sidereon_tle_batch_exact_passes_to_utc_passes` and `sidereon_tle_batch_exact_passes_ut1_degraded` return `SIDEREON_STATUS_INVALID_ARGUMENT`; they gave an empty list. Read the cause with `sidereon_tle_batch_exact_passes_error_payload`.
- With the ionosphere on and no BeiDou coefficients stated, a solve over a broadcast product uses the BeiDou Klobuchar coefficients of that product valid at reception. It applied the GPS coefficients to BeiDou. A set stated in `beidou_klobuchar_alpha` and `beidou_klobuchar_beta` is still used, and without a set in the product the GPS coefficients still apply. To keep the old result, state the GPS coefficients there.
- A Klobuchar set of eight zeros in a navigation file, in the header or a RINEX 4 ionosphere frame, counts as not transmitted, for GPS, BeiDou, QZSS and NavIC. An earlier frame with coefficients gives the set, then the header. Without one, `sidereon_parse_rinex_iono_corrections` and `sidereon_broadcast_ephemeris_iono_corrections` give `present` false; they gave the zeros with `present` true. Inputs assembled from RINEX or RTCM with such a BeiDou set have `beidou_klobuchar_enabled` false, and BeiDou takes the GPS coefficients. It took RTKLIB's coefficients of 2004, which a solve uses for a set of zeros. To get the old result, set `beidou_klobuchar_enabled` and leave `beidou_klobuchar_alpha` and `beidou_klobuchar_beta` 0. Zeros for Galileo are given as before.
- The header states the time scale of the ionosphere models: `sidereon_galileo_nequick_g_native` takes Galileo System Time, `SidereonNequickGRay` takes UTC and `sidereon_klobuchar_native` takes GPS time. The results are unchanged.

## [4.14.0] - 2026-12-27

### Added

- `SIDEREON_DEFAULT_PRODUCT_TOTAL_TIMEOUT_MS` (15 minutes): the time after which the download of one address should be given up, with all its attempts, redirects and waits, even if data still arrives.
- `sidereon_sp3_orbit_events_v3`: `sidereon_sp3_orbit_events_v2` with the constants and orbit limits of the tolerance that follows the orbit, a `SidereonSp3OrbitResidualTolerance`.
- `SIDEREON_UNTESTED_REASON_TOLERANCE_ABOVE_MAXIMUM` and `SIDEREON_UNTESTED_REASON_NO_ORBIT_LIMITS`: spans in which `sidereon_sp3_orbit_events` could not judge the hold-out residual.

### Changed

- Depend on the published `sidereon` and `sidereon-core` 4.14.0 releases and `trust-region-least-squares` 0.15.0.
- `sidereon_sp3_orbit_events` and `sidereon_sp3_orbit_events_v2` judge the hold-out residual by the tolerance that follows the orbit of the satellite, as the continuity checks do, no longer by a flat 1 m. `has_hold_out_tolerance_m` of `SidereonSp3OrbitEventOptions` and `SidereonSp3OrbitEventOptionsV2` is a `uint8_t` at the same place: 0 skips the check and 1 takes the flat `hold_out_tolerance_m`, as before, and 2, the new default, takes the orbit tolerance. To state a flat tolerance, set both fields: with 2 a value other than 0 or NaN in `hold_out_tolerance_m` is refused. For the nearly circular GNSS orbits the tolerance is lower than 1 m, so smaller discontinuities are found, and an event can begin and end a few samples farther out. A satellite without built-in orbit limits, such as one of SBAS or NavIC, is listed as untested, until limits are stated with `sidereon_sp3_orbit_events_v3` or a flat tolerance in `hold_out_tolerance_m`. At a spacing of 1800 s the interpolation error is too large for the check for most satellites, and those spans are listed as untested as well.
- A `SidereonSp3` keeps the last continuity assessment. The second call of the usual pair, one for the length and one for the bytes, no longer runs the check again, and neither does any other call with the same options: `sidereon_sp3_check_continuity`, `sidereon_sp3_continuity_report_json`, `sidereon_sp3_continuity_verdict_json` and their `_with_gap_threshold_factor`, `_with_options` and `_v2` forms.

### Fixed

- `sidereon_sp3_orbit_events`: in products with a spacing of 900 s, the Galileo satellites E14 and E18 had maneuvers that never took place. Their orbits have an eccentricity of 0.16, and the interpolation alone leaves up to 20 m there. These spans are now listed as untested.

## [4.13.1] - 2026-12-27

### Changed

- Depend on the published `sidereon` and `sidereon-core` 4.13.1 releases and `trust-region-least-squares` 0.15.0.
- The scenario determinism fingerprint from `sidereon_scenario_simulation_summary` and the JSON bytes from `sidereon_scenario_simulation_json` include the engine version. Both change with 4.13.1 even for identical scenario inputs.
- `sidereon_sgp4_fit_tle`, `sidereon_sgp4_fit_tle_with_omm_header` and `sidereon_sgp4_fit_tle_with_subproblem` accept a fraction of any sign and size in `jd_fraction` of a sample and in `epoch_jd_fraction`. They refused a fraction outside `[0, 1)`.

### Fixed

- `sidereon_sgp4_fit_tle`, `sidereon_sgp4_fit_tle_with_omm_header` and `sidereon_sgp4_fit_tle_with_subproblem`: the epoch in the fitted TLE could be up to 12 hours off without an error. It was wrong when the whole part of the split Julian date of the fit epoch was neither a midnight (`.5`) nor a noon (`.0`): 6 hours early with `2461208.25`, 6 hours late with `2461208.75`, close to 12 hours just beside a midnight. The fit epoch is the time of a sample or `epoch_jd_whole` and `epoch_jd_fraction` of the config. The OMM and the other elements were right, so SGP4 with that TLE gave positions for the wrong time. An affected fit shows it: `tle_rms_position_km` of the statistics was thousands of kilometers for a low orbit. The epoch is now right for every split.
- `sidereon_rinex_clock_bias_at_epoch` and `sidereon_rinex_clock_from_points`: in UTC, a midnight after a leap second with a negative fraction, such as `(2457754.5, -0.25)`, was taken 1 s late, and rows in the right order could be refused. At the steps before 1972 the error was the size of the step. The time is now the same for every split.
- `sidereon_rinex_clock_to_text_result`: with epochs at the nearest microsecond allowed, a UTC time in the last second before a step shorter than that second, in the years before 1972, is written as `23:59:59.x`. It was written as the midnight after it.
- `sidereon_tca_teme_to_gcrs_position_covariance` and the conjunction functions take a time less than a rounding error before a midnight, such as `(2461209.0, 0.49999999999999994)`, as that midnight. They refused it as out of range.

## [4.13.0] - 2026-12-26

### Changed

- Depend on the published `sidereon` and `sidereon-core` 4.13.0 releases and `trust-region-least-squares` 0.15.0.
- The scenario determinism fingerprint from `sidereon_scenario_simulation_summary` and the JSON bytes from `sidereon_scenario_simulation_json` include the engine version. Both change with 4.13.0 even for identical scenario inputs.

### Fixed

- `sidereon_sgp4_tle_fit_omm` and `sidereon_sgp4_tle_fit_result_payload`: the epoch of a message made from fitted elements states a whole second if the split Julian date of the elements is the one nearest to that second. With a split from midnight it was up to 8 ps beside the second for one whole second in eight, and for half of those in the second before. The epoch is now the shortest decimal that stands for the split Julian date, or the nearest femtosecond where that takes more than 15 digits. SGP4 with a message read back from its text can change. Where the epoch has whole microseconds, the message gets the epoch split that python-sgp4 makes of it, less than a microsecond from the fitted one, and B\* as stated. With more digits it is read as a TLE, with B\* rounded to five digits.

## [4.12.0] - 2026-12-25

### Added

- `SIDEREON_PRODUCT_SOURCE_OUTCOME_CACHE_FAILED`: the caller's own cache cannot be read, locked or written. It stops the source list in `sidereon_catalog_source_action` and ends every walk, as before. A `switch` without a default does not cover it.

### Changed

- Depend on the published `sidereon` and `sidereon-core` 4.12.0 releases and `trust-region-least-squares` 0.15.0.
- The scenario determinism fingerprint from `sidereon_scenario_simulation_summary` and the JSON bytes from `sidereon_scenario_simulation_json` include the engine version. Both change with 4.12.0 even for identical scenario inputs.
- `sidereon_acquisition_failure_outcome` gives `SIDEREON_PRODUCT_SOURCE_OUTCOME_CACHE_FAILED` for `SIDEREON_ACQUISITION_FAILURE_KIND_CACHE_READ` and `SIDEREON_ACQUISITION_FAILURE_KIND_CACHE_WRITE`, which were `SIDEREON_PRODUCT_SOURCE_OUTCOME_REJECTED`.
- `sidereon_candidate_walk_step`: a rejected attempt (wrong checksum or content, refused redirect, final refusal of an FTP server, any other HTTP status) no longer ends the walk if an earlier source answered that it does not have the candidate. The walk goes on to the next candidate and asks both sources there. The same holds without network access if the cache lacks the candidate for an earlier source and none before failed. Without a product the first failure is the result. The walk ended there before, so a second source could cost a center the older products of the first one. A rejection at the first source, or without such an answer before it, still ends the walk. The rule of `sidereon_catalog_source_action` for one exact product is unchanged.

## [4.11.0] - 2026-12-25

### Changed

- Depend on the published `sidereon` and `sidereon-core` 4.11.0 releases and `trust-region-least-squares` 0.15.0.
- The scenario determinism fingerprint from `sidereon_scenario_simulation_summary` and the JSON bytes from `sidereon_scenario_simulation_json` include the engine version. Both change with 4.11.0 even for identical scenario inputs.

## [4.10.0] - 2026-12-25

### Added

- `report` in the JSON of every SP3 continuity verdict: the whole report of the same check, so that a caller who also wants the counts, `attested` and every sample that was not judged does not run the check again. `sidereon_sp3_continuity_verdict_json` and its other forms give the object of `sidereon_sp3_continuity_report_json`, `sidereon_sp3_merge_report_continuity_verdict_json` that of `sidereon_sp3_merge_report_continuity_json`. `all_defects` and `all_splices` stay. The JSON is longer, so a buffer of a fixed size may no longer hold it.
- `sidereon_sp3_merge_v2` takes a `SidereonSp3OrbitResidualTolerance` for the continuity check of the merged product. With `sidereon_sp3_merge` this check only had the defaults. `sidereon_sp3_merge_input_identity_v2` takes the same argument.
- `sidereon_candidate_walk_step`, with `SidereonCandidateAttempt` and `SidereonCandidateWalkStep`, defines a walk over several candidates of a product, such as the issues of an ultra-rapid center, at an ordered list of sources. If one source does not have a candidate and another one fails with its login, a timeout, its connection or an HTTP status 408, 429 or 5xx, the walk goes on to the next candidate and does not ask the failed source again. If no candidate gives a product, the result is the first failure. The rule of `sidereon_catalog_source_action` for one exact product is unchanged.
- `SidereonAcquisitionFailureKind` names the 22 failures of a product fetch as fetch reports do: `sidereon_acquisition_failure_kind_code`, `sidereon_acquisition_failure_kind_from_code`, `sidereon_acquisition_failure_kind_from_status` for an HTTP status, and `sidereon_acquisition_failure_kind_is_own_host`, which tells a failure of the caller's cache from one of a source. `SidereonTransportFailureKind` has the reasons of a transport failure (`sidereon_transport_failure_kind_code`, `sidereon_transport_failure_kind_from_code`), and `sidereon_acquisition_failure_outcome` gives the `SidereonProductSourceOutcome` of a failure.
- `SIDEREON_PRODUCT_SOURCE_OUTCOME_LOGIN_FAILED`: HTTP status 401 or 403 of a source that takes credentials, missing or unreadable credentials, or a web page from the login host in the place of the product. `sidereon_catalog_source_action` and `sidereon_summarize_catalog_sources` treat it as `Rejected`.
- `SidereonCenterAbsenceReason` has 15 more values, one for every failure of a source, and `sidereon_center_absence_reason_from_code` and `sidereon_center_absence_reason_from_failure`. The numbers of the present values are unchanged. A `switch` without a default does not cover the new ones.

### Changed

- Depend on the published `sidereon` and `sidereon-core` 4.10.0 releases and `trust-region-least-squares` 0.15.0.
- The scenario determinism fingerprint from `sidereon_scenario_simulation_summary` and the JSON bytes from `sidereon_scenario_simulation_json` include the engine version. Both change with 4.10.0 even for identical scenario inputs.
- `sidereon_center_absence_reason_code` gives `unclassified_failure` for `SIDEREON_CENTER_ABSENCE_REASON_UNCLASSIFIED`, the name of this failure in fetch reports, instead of `unclassified`. `sidereon_center_absence_reason_from_code` reads both.

### Documentation

- `SIDEREON_SP3_MERGE_PRECEDENCE_SCOPE_CELL` and `SidereonSp3OrbitResidualTolerance` describe products that alternate between a source with a coarser and one with a finer spacing: which order needs no setting, and which `base_m` serves for the other, with its price.

## [4.9.0] - 2026-12-24

### Changed

- Depend on the published `sidereon` and `sidereon-core` 4.9.0 releases and `trust-region-least-squares` 0.15.0.
- The scenario determinism fingerprint from `sidereon_scenario_simulation_summary` and the JSON bytes from `sidereon_scenario_simulation_json` include the engine version. Both change with 4.9.0 even for identical scenario inputs.
- The SP3 continuity checks with the tolerance that follows the orbit, the default (`sidereon_sp3_continuity_report_json`, `sidereon_sp3_continuity_verdict_json`, their other forms, and `verify_continuity` of a merge), choose the built-in orbit limits of a Galileo satellite by the orbit its samples show, not by its number alone. If E14 or E18 is a satellite on a nearly circular orbit, it has the limits of the other Galileo satellites and is judged at 900 s as they are. If the samples show one orbit that is none of the published ones, such as the first one of these two satellites before March 2015, no sample passes: a residual that this orbit cannot leave is reported, and the others are untested with the reason `no_orbit_limits`. A series that shows no single orbit, because it is corrupted, keeps the limits of its number. The eccentric orbit under another Galileo number has its own limits instead of findings on undisturbed samples. Limits the caller states are used as stated.
- The built-in limits of the eccentric orbits of E14 and E18 go by the date, because their eccentricity grows. The largest eccentricity is 0.17 until the end of 2026, as before, 0.176 until the end of November 2027 and 0.21 from then on. With 0.176 the default tolerance in the middle of a run at 600 s is 0.99 m instead of 0.84 m. With 0.21 both satellites are still judged at 300 s, and no longer at 600 s, where the interpolation error is too large.
- The error texts for a missing issue are "no issue at or before target" and "no available issue at or before target". They named ultra-rapid issues, although other centers have issues too. The status codes are unchanged.

### Fixed

- The documentation of `sidereon_common_issue_plan_*`, `SidereonUltraIssue`, `sidereon_data_sp3_content_start_convention` and `sidereon_data_product_identity` named only ultra-rapid centers. Every center whose catalog entry lists issues takes part in a common issue and needs an issue time, the near-real-time center `wum_nrt` with its hourly issues included. Which centers are asked is unchanged.

## [4.8.0] - 2026-12-24

### Added

- Conversions between time representations, one function per conversion of the engine, in exact arithmetic and with the leap seconds: Unix counts in seconds, microseconds, nanoseconds and as seconds plus nanoseconds, in the same scale or from and to UTC (`sidereon_instant_from_unix_*`, `sidereon_instant_from_utc_unix_*`, `sidereon_instant_to_unix_*`, `sidereon_instant_to_utc_unix_*`), rounded counts with a stated rounding and a stated treatment of `:60` labels (`sidereon_instant_to_rounded_*`, `SidereonTimeRounding`, `SidereonLeapSecondHandling`), calendar fields and day of year (`SidereonCalendarDateTime`, `sidereon_instant_from_calendar`, `sidereon_instant_to_calendar`, `sidereon_instant_from_day_of_year`, `sidereon_instant_to_day_of_year`), two-part Julian and Modified Julian Dates (`sidereon_instant_from_julian_date_split`, `sidereon_instant_to_julian_date_split`, `sidereon_normalize_julian_date_split`, `sidereon_normalize_mjd_split`, `sidereon_mjd_split_from_julian_date_split`, `sidereon_julian_date_split_from_mjd_split`, `sidereon_instant_from_normalized_mjd_split`, `sidereon_instant_to_normalized_mjd_split`), GNSS week and seconds of week (`sidereon_instant_from_gnss_week_tow`, `sidereon_instant_to_gnss_week_tow`), and seconds since J2000 (`sidereon_instant_from_j2000_seconds`, `sidereon_instant_to_j2000_seconds`, `sidereon_j2000_seconds_to_julian_date_split`, `sidereon_instant_from_whole_j2000_seconds`, `sidereon_instant_to_whole_j2000_seconds`). Refusals are in `SIDEREON_ENGINE_ERROR_FAMILY_TIME_CONVERSION` with the kind and the name of the refused field.
- Time scales of a UTC Unix count (`sidereon_timescales_from_utc_unix_seconds`, `sidereon_timescales_from_utc_unix_microseconds`, `sidereon_timescales_from_utc_unix_time`).
- Decisions of a product fetch, for callers with their own transport: the address check of a first request and of every redirect with the credentials it may carry (`sidereon_product_request_target`, `sidereon_resolve_product_redirect`, `SidereonProductRequestTarget`, `SIDEREON_MAX_PRODUCT_REDIRECTS`), the order of catalog sources (`sidereon_catalog_source_action`, `sidereon_summarize_catalog_sources`), the failure of one of several centers (`SidereonCenterFailurePolicy`, `sidereon_center_failure_policy_default`, `sidereon_center_absence_reason_code`, `sidereon_center_absence_reason_is_failure`), and the newest issue that several ultra-rapid centers have (`sidereon_common_issue_plan_*`). Refusals are in `SIDEREON_ENGINE_ERROR_FAMILY_PRODUCT_REQUEST` and `SIDEREON_ENGINE_ERROR_FAMILY_COMMON_ISSUE`; none repeats a part of an address.
- Cache paths and lookup of product identities with and without a format version (`sidereon_data_product_cache_layout_root`, `sidereon_data_product_cache_relpath`, `sidereon_data_product_cache_lookup_alternatives`, `sidereon_data_product_identity_without_format_version`, `sidereon_data_product_identity_is_satisfied_by`, `sidereon_data_product_identity_is_served_by_cached`).
- `sidereon_solve_with_fallback_v2` with `SidereonFallbackOptions` and `sidereon_fallback_options_init`: the precise-to-broadcast fallback with the complete inputs of `SidereonSppInputsV3`, with validation limits and a coarse search for the solve on either source, and with separate inputs for broadcast. A fix of the selected product that a stated limit refuses is `SIDEREON_FALLBACK_STATUS_PRECISE_SOLVE`, and broadcast is not tried in its place.
- `sidereon_exact_cache_flight_begin`, `sidereon_exact_cache_flight_poll` and `sidereon_exact_cache_flight_free`: the single-flight open for callers that wait on their own scheduler. No call sleeps, and an entry the caller read and refused can be replaced.
- `sidereon_exact_cache_prune` removes committed cache entries by age and total size, with a dry run and a report (`SidereonExactCachePruneOptions`, `sidereon_exact_cache_prune_report_*`).
- `sidereon_spp_inputs_init` for `SidereonSppInputs`, and `sidereon_tle_ops_mode_default` for the engine's default SGP4 mode (`SIDEREON_TLE_OPS_MODE_IMPROVED`).
- Init functions for 40 option structs that had none, with the engine's defaults: `sidereon_spp_robust_config_init`, `sidereon_spp_solve_policy_init`, `sidereon_rtklib_spp_inputs_init`, `sidereon_spp_placement_options_v1_init`, `sidereon_tca_pc_options_init`, `sidereon_tca_propagated_covariance_pc_options_init`, `sidereon_tca_force_options_init`, `sidereon_force_model_components_init`, `sidereon_covariance_propagation_options_init`, `sidereon_rtk_wide_lane_options_init`, `sidereon_rtk_dual_cycle_slip_config_init`, `sidereon_rtk_wide_lane_arc_config_init`, `sidereon_rtk_ionosphere_free_arc_config_init`, `sidereon_rtk_arc_preprocessing_init`, `sidereon_rtk_arc_config_init`, `sidereon_rtk_static_arc_config_init`, `sidereon_rtk_float_config_init`, `sidereon_rtk_fixed_config_init`, `sidereon_moving_baseline_config_init`, `sidereon_fusion_mechanization_config_init`, `sidereon_inertial_imu_model_init`, `sidereon_inertial_simulation_options_init`, `sidereon_geodesic_polygon_options_v1_init`, `sidereon_geodetic_trajectory_model_init`, `sidereon_gnss_almanac_parse_options_v1_init`, `sidereon_igs_erp_eval_options_v1_init`, `sidereon_nmea_parse_options_v1_init`, `sidereon_ntrip_config_init`, `sidereon_acquisition_options_init`, `sidereon_correlate_options_init`, `sidereon_replica_options_init`, `sidereon_station_tide_options_init`, `sidereon_ppp_corrections_options_init`, `sidereon_ppp_float_config_init`, `sidereon_ppp_float_config_v2_init`, `sidereon_ppp_fixed_config_init`, `sidereon_ppp_fixed_config_v2_init`, `sidereon_ppp_kinematic_motion_model_init`, `sidereon_reduced_orbit_trust_region_options_init`, `sidereon_sp3_frame_reconciliation_options_init`. A struct filled with zeros is not the default.
- `sidereon_solve_ppp_auto_init_float_v2` and `sidereon_solve_ppp_auto_init_fixed_v2`: the auto-initialized PPP solves with `SidereonPppFloatConfigV2` and `SidereonPppFixedConfigV2`, any ephemeris source and strategy, and a `SidereonPppCorrectionLookup`. The float form takes `estimate_residual_ionosphere`.
- `sidereon_solve_ppp_float_v3`, `sidereon_solve_ppp_fixed_v3` and `sidereon_ppp_kinematic_config_set_correction_lookup`: PPP solves with the tide, wind-up, satellite antenna and code-bias tables of a `SidereonPppCorrectionLookup`, which no solve took before.
- `sidereon_solve_wide_lane_fixed_rinex_rtk_baseline_with_options` with `SidereonRtkRinexWideLaneOptions` and `sidereon_rtk_rinex_wide_lane_options_init`: the wide-lane fixed solve from RINEX with a choice of the cycle-slip policy and its thresholds, and of the wide-lane estimate, including `skip_short_fragments`. The defaults are those of `sidereon_solve_wide_lane_fixed_rinex_rtk_baseline`.
- `sidereon_doppler_velocity_options_v1_default` and `sidereon_sbas_iono_variance_model_default`.
- `sidereon_spp_validation_options_none`: limits that accept every solution. With `use_validation_options` true they switch the default limits off.
- `sidereon_spp_inputs_init_for_sbas` and `sidereon_sbas_store_has_usable_iono_grid`: the inputs of an SBAS solve, with the ionosphere correction on where the grid of the satellite is usable at the receive time. The other init functions leave `ionosphere` false and the SBAS solves take it as it is given, as in 4.7.0. `sidereon_nmea_gga_options_init` for `SidereonNmeaGgaOptions`.
- `sidereon_solve_static_reference_station_rinex_v2` takes a policy for its code solves.
- `sidereon_solve_rtk_arc_v3` and `sidereon_solve_static_rtk_arc_v3` take the least number of epochs of an ambiguity part (`SIDEREON_DEFAULT_RTK_MIN_AMBIGUITY_EPOCHS`).
- `sidereon_solve_static_position_sp3_v3_with_subproblem`, `sidereon_solve_static_position_broadcast_v3_with_subproblem`, `sidereon_sgp4_fit_tle_with_subproblem`, `sidereon_fit_broadcast_ephemeris_with_subproblem`, `sidereon_locate_source_with_subproblem` and `sidereon_geodetic_fit_trajectory_with_subproblem` take the method of the trust-region step, a `SidereonTrustRegionSubproblem`. `sidereon_trust_region_subproblem_default` gives the engine's default.
- `sidereon_solve_ppp_float_epoch_v2`, `sidereon_ppp_raim_fde_float_epoch_v2` and `sidereon_ppp_solve_float_epoch_with_raim_v2`: the PPP solves of one epoch with the tables of a `SidereonPppCorrectionLookup` and with `SidereonPppFloatConfigV2`.
- `SidereonPppAutoInitOptionsV2` and `sidereon_ppp_auto_init_options_v2_init`: the policy of the code solves that start a PPP solve, and whether they follow the troposphere setting of the PPP solve.
- `sidereon_sp3_set_extrapolation`, `sidereon_precise_ephemeris_samples_set_extrapolation`, `sidereon_precise_ephemeris_interpolant_set_extrapolation` and `sidereon_precise_interpolant_artifact_set_extrapolation` allow predictions up to 900 s outside the records. `sidereon_ephemeris_extrapolates_at_j2000_s`, `sidereon_spp_solution_extrapolated_sat_ids` and `sidereon_velocity_solution_extrapolated_sat_ids` tell where a state was extrapolated.
- `SidereonSp3ResidualToleranceKind`, `SidereonSp3OrbitResidualTolerance`, `SidereonSp3OrbitLimits`, `sidereon_sp3_continuity_report_json_v2` and `sidereon_sp3_continuity_verdict_json_v2`: a continuity tolerance that follows the orbit of each satellite, with its settings.
- `SidereonEopMissingFieldPolicy` and `sidereon_igs_erp_to_iers2010_provider_with_policy`: what a blank `LOD`, `dX` or `dY` means.
- `sidereon_coarse_geoid_undulation`, `sidereon_coarse_geoid_undulations_rad` and `sidereon_coarse_geoid_undulations_deg` read the 30-degree grid that the functions without `coarse` read in 4.7.0.
- `sidereon_is_retryable_product_status` and constants for the attempts, waits and timeouts of a product download and of the exact cache.

### Changed

- Depend on the published `sidereon` and `sidereon-core` 4.8.0 releases and `trust-region-least-squares` 0.15.0.
- The scenario determinism fingerprint from `sidereon_scenario_simulation_summary` and the JSON bytes from `sidereon_scenario_simulation_json` include the engine version. Both change with 4.8.0 even for identical scenario inputs.
- `sidereon_data_validate_exact_product_set` accepts an expected identity without a format version when exactly one available identity is equal in every other field. Such a set was refused before. A stated version still needs exactly that version. The lists of a mismatch are sorted by identity, and its text names an expected identity that accepts any version.
- Fields that report an SP3 epoch as seconds since J2000 (`sidereon_sp3_*`, precise samples, `sidereon_instant_from_utc_civil`) hold the nearest double. The last bit changes for about one in 5,000 epochs with a fraction of a second.
- Fields that report the epoch of an SP3 record (`sidereon_sp3_epoch_prediction`, coverage spans, merge reports, precise samples) count a `:60` label as the same fraction of the second that follows, as Unix time does. 4.7.0 returned one second less: 536500799.25 for 2016-12-31T23:59:60.25, now 536500800.25.
- Split Julian dates given to `sidereon_broadcast_comparison_compare*`, `sidereon_tropo_slant_delay` and `sidereon_tropo_mapping_factors*` have whole days carried before use, which can change the last bits of a result for a pair whose fraction is negative or whose whole part is not a midnight. In UTC and GLONASST a pair that stores a `:60` label is kept as it is. A day number of more than 2^50 is refused in `SIDEREON_ENGINE_ERROR_FAMILY_TIME_CONVERSION`.
- `sidereon_orbit_parameter_fit_options_default` and `sidereon_orbit_parameter_fit_options_v2_default` set `integrator` to `SIDEREON_PROPAGATION_INTEGRATOR_AUTOMATIC` (2), before `SIDEREON_PROPAGATION_INTEGRATOR_DP54` (0). A fit with the default options gives the same result.
- `sidereon_coverage_grid_visible_mask` and `sidereon_coverage_grid_access_counts` refuse a threshold that is not finite with `SIDEREON_STATUS_INVALID_ARGUMENT`, as `sidereon_coverage_grid_try_visible_mask` and `sidereon_coverage_grid_try_access_counts` do. 4.7.0 returned an empty mask and zero counts.
- `with_geodetic` is true after `sidereon_spp_inputs_v2_init`, `sidereon_spp_inputs_v3_init`, `sidereon_spp_batch_input_v3_init`, `sidereon_rinex_spp_options_init`, `sidereon_rinex_spp_options_v3_init`, `sidereon_static_position_options_init`, `sidereon_static_position_options_v2_init` and `sidereon_static_position_epoch_v3_init`, before false. The solution then also has latitude, longitude and height; its other values are the same. A struct filled with zeros asks for no geodetic output.
- The defaults are those of the engine, in the init functions and where an argument is `NULL` or a function has no option for the value. These results change; the old value is given to state it:
  - Every receiver solve refuses a position with a geocentric radius outside 6,344,752 m to 8,378,137 m, a residual RMS above 10 km or a geometry without full rank. 4.7.0 returned such positions from the solves without a policy. `sidereon_spp_validation_options_none` gives limits that accept them.
  - The troposphere model of the single-point, static, DGNSS and RINEX solves is `SIDEREON_TROPOSPHERE_MODEL_SAASTAMOINEN_NIELL`, was `SIDEREON_TROPOSPHERE_MODEL_RTKLIB`. Positions move up by 0.2 to 0.5 m. Functions without a choice of the model use the new one.
  - The init functions of the solve inputs, the RINEX options and the PPP options write 0 for pressure, temperature and humidity, was 1013.25 hPa, 288.15 K and 0.5. Three zeros mean that no weather is stated: the solve takes the standard atmosphere at the height of the receiver with a relative humidity of 0.5. They were refused as an invalid pressure. Stated values apply at the receiver as they are; stating 1013.25, 288.15 and 0.5 gives the weather 4.7.0 used, which at a height of 267 m moves the height by about 0.3 m. `sidereon_met_init` and the options of the observable functions still write the sea-level values.
  - The code solves that start a PPP solve follow the troposphere setting of the PPP solve and take its weather. They left the troposphere out unless `spp_troposphere` was true. `follow_ppp_troposphere` false in `SidereonPppAutoInitOptionsV2` gives the former start.
  - The Doppler velocity solves take the time derivative of the Earth rotation in the range, `SIDEREON_DOPPLER_EARTH_ROTATION_RANGE_DERIVATIVE`, was `SIDEREON_DOPPLER_EARTH_ROTATION_RTKLIB_RESDOP`. The range rate of a GPS satellite changes by 2 to 12 mm/s.
  - The variance of an SBAS ionosphere grid is `SIDEREON_SBAS_IONO_VARIANCE_MODEL_DO229`, was `SIDEREON_SBAS_IONO_VARIANCE_MODEL_RTKLIB_AGE_SCALED`.
  - A broadcast store selects `SIDEREON_BROADCAST_SELECTION_POLICY_LATEST_USABLE`, the usable record transmitted last, was `SIDEREON_BROADCAST_SELECTION_POLICY_RTKLIB_NEAREST_REFERENCE`.
  - RTK arcs are split at cycle slips and gaps: `has_cycle_slip` is true in the arc configurations of the init functions, with the policy `SIDEREON_RTK_CYCLE_SLIP_POLICY_SPLIT_ARC`. A part of a single epoch is left out unless an epoch or a constellation needs it, also where the policy was stated; `min_ambiguity_epochs` 1 in the `_v3` forms keeps it. `sidereon_solve_static_rinex_rtk_baseline` and the `sidereon_solve_static_reference_station_rinex` functions have no such option and leave the part out.
  - `sidereon_rtk_wide_lane_fixed_arc_config_init` also sets `has_cycle_slip` true for the wide-lane stage, was false, `min_epochs` 10, was 2, and `skip_short_fragments` true, was false. `tolerance_cycles` stays 0.5.
  - `sidereon_solve_wide_lane_fixed_rinex_rtk_baseline` splits at cycle slips and leaves out parts of fewer than 10 epochs. 4.7.0 had the fixed values `SIDEREON_RTK_CYCLE_SLIP_POLICY_DROP_SATELLITE`, `min_epochs` 2, `tolerance_cycles` 0.5 and `skip_short_fragments` false; `sidereon_solve_wide_lane_fixed_rinex_rtk_baseline_with_options` takes them.
  - The collision probability functions without a stated method use `SIDEREON_PC_METHOD_ALFANO2005`, which integrates over the circle of the hard body, was `SIDEREON_PC_METHOD_FOSTER_EQUAL_AREA`, which integrates over a square of equal area.
  - `sidereon_season_options_default` takes the shadow of the ellipsoid, `SIDEREON_EARTH_SHADOW_MODEL_WGS84_OBLATE`, was `SIDEREON_EARTH_SHADOW_MODEL_SPHERICAL`. Eclipse seasons become shorter, by 0.5 to 2 hours at the ends for GNSS and geostationary orbits.
  - The Eckstein-Hechler functions without `_with_terms` use `SIDEREON_ECKSTEIN_HECHLER_TERMS_PUBLISHED`, was `SIDEREON_ECKSTEIN_HECHLER_TERMS_OREKIT`. Positions move by about 21 m at eccentricity 0.001.
  - `sidereon_geoid_undulation`, `sidereon_geoid_undulations_rad`, `sidereon_geoid_undulations_deg`, `sidereon_orthometric_height_m` and `sidereon_ellipsoidal_height_m` read the 1-degree EGM96 grid instead of the 30-degree grid. The two differ by 20 m RMS over the Earth.
  - A blank `LOD`, `dX` or `dY` in Earth orientation data stays missing, was 0. The value 0 of `skip_missing_lod` and `skip_missing_celestial_pole` means that now; `SIDEREON_EOP_MISSING_FIELD_POLICY_ZERO` gives the former reading. A provider made by `sidereon_igs_erp_to_iers2010_provider` from a file without `dX` and `dY` refuses its epochs; `sidereon_igs_erp_to_iers2010_provider_with_policy` can read them as 0.
  - The init functions of the SP3 continuity options, and `sidereon_sp3_merge_options_init` for `verify_continuity`, select a tolerance that follows the orbit, was a flat 1.0 m. To state a tolerance, set `residual_tolerance_enabled` to 1 together with `residual_tolerance_m`; with the default of 2 a stated `residual_tolerance_m` is refused. The reports name the samples that could not be judged, and a verdict with such samples is not attested.
  - Trust-region orbit fits with the automatic integrator use Dormand-Prince 8(5,3), was 5(4). A state after one day moves by at most 0.3 mm.
  - The nonlinear fits take the step of MINPACK's `lmpar`, `SIDEREON_TRUST_REGION_SUBPROBLEM_MINPACK_LMPAR`, was `SIDEREON_TRUST_REGION_SUBPROBLEM_SCI_PY`. The minimum is the same where the Jacobian has full rank, but the path to it differs, and with it the result within the tolerances: by up to 8e-9 m for a single epoch, 0.4 mm for a single epoch and 0.5 mm in a static solve with robust weights, less than 1e-7 m for a source location that the sensors determine well and up to 0.07 m for others, 7 mm for a reduced orbit and 1 m for the TLE fit of a geostationary orbit, whose cost is no higher. The `_with_subproblem` functions and `SidereonTrlsSolveOptionsV1` take the former step, which gives the former bits. The single-epoch solves, `sidereon_solve_static_reference_station_rinex` and its `_v2` form, and the reduced-orbit fits have no option for it.
  - `sidereon_trust_region_solve_default` gives `SIDEREON_TRUST_REGION_SOLVE_OWNED_GAUSSIAN_FIRST_TIE`, was `SIDEREON_TRUST_REGION_SOLVE_NALGEBRA_LU`.
  - `sidereon_relpos_options_default` and `sidereon_relpos_options_v2_default` give options that `sidereon_rtklib_relpos_new` accepts: no dynamics and no GLONASS ambiguity resolution. It refused its own defaults.
- Float PPP solves with `estimate_residual_ionosphere` hold the sum of the states at zero, for each group of arcs connected by common epochs. 4.7.0 left a value common to the states, the ambiguities and the clocks free: the receiver clock depended on the start of the solve, was up to 8 km off, and the solution was marked as converged, or the solve failed as singular. The clocks hold the mean of the residual delays now, the position is the same to 0.1 mm where the arc determines it, and the condition adds one degree of freedom to the variance factor and the scaled covariances. An arc whose satellite motion does not determine the position is refused as singular. Solves without the option keep their bits.
- The fixed PPP solves refuse `estimate_residual_ionosphere`, and a float solution that estimated these states, with `SIDEREON_STATUS_INVALID_ARGUMENT` and the name of the field, because the states cannot be told from the ambiguities. They failed, or fixed ambiguities that the start had moved.
- One error has one status in all PPP solves: a refused input, including no epochs, is `SIDEREON_STATUS_INVALID_ARGUMENT`, and a solve that does not succeed is `SIDEREON_STATUS_SOLVE`. The `sidereon_solve_ppp_auto_init_*` functions gave `SIDEREON_STATUS_SOLVE` for both, also where the point solve of the start refuses the input, and so did `sidereon_solve_ppp_float`. `sidereon_solve_ppp_fixed` gave it for some refused inputs, and every fixed solve for an ambiguity without a wavelength or an offset.
- `sidereon_propagate_state_with_dense_output_and_method` with `SIDEREON_INTEGRATION_METHOD_DORMAND_PRINCE853` gives the final state and a NULL dense handle, as it does with RK4. It returned `SIDEREON_STATUS_INVALID_ARGUMENT`.
- The SP3 continuity checks do not judge the first or last sample of a run beside a gap where it lies outside the nodes of its prediction, whatever the tolerance; 4.7.0 could report it as a `hold_out_residual`. The window verdict JSON has the new array `influencing_untested`.
- Predictions, transmit times and state batches refuse an epoch before the first or after the last record of the satellite. They extrapolated up to 900 s without a sign of it. The `_set_extrapolation` functions allow it for a handle. Receiver solves still extrapolate, and their result names the satellites.
- An integrator field that the running method does not read is refused with `SIDEREON_STATUS_INVALID_ARGUMENT` if it is not the default: `rel_tol` and `initial_step_s` with Dormand-Prince 8(5,3), and the tolerances and step limits with RK4. They had no effect.
- A stated field that the chosen mode does not read is refused with `SIDEREON_STATUS_INVALID_ARGUMENT` and the name of the field. It had no effect. A field counts as stated when a flag says so or when it is neither 0 nor the default. The data of a correction that is switched off are accepted, and values beside a `has_` field that is false are not read, as before. The cases are:
  - surface weather with the RTKLIB troposphere model, where the troposphere is corrected;
  - `SIDEREON_NEQUICK_G_ARITHMETIC_FAST` where the ionosphere is corrected and no solve uses NeQuick-G;
  - Klobuchar, BeiDou and NeQuick-G coefficients beside an SBAS grid that corrects the ionosphere;
  - a robust setting in the inputs of a robust fault-detection solve that differs from the argument;
  - `cn0_scale_m2` with the elevation model of the pseudorange variance;
  - `elevation_weighting` with the RTKLIB stochastic model, `reference_satellite` and `reference_per_system` with another reference mode, and `partial_min_ambiguities` without partial ambiguity resolution;
  - in static RTK solves, the filter fields of the update options and the two prior sigmas;
  - in PPP, `estimate_ztd` and `estimate_tropo_gradients` with the troposphere off, `ztd_tolerance_m` without an estimated zenith delay, and `spp_initial_guess`, `spp_troposphere` and `spp_policy` beside an initial guess;
  - in `sidereon_ppp_kinematic_config_set_measurement_config`, the elevation cutoff, the residual screen and the solve options;
  - the scale of a loss with the linear loss, in least squares, trajectory, TLE and source location fits;
  - `velocity_weight_s` of a TLE fit without `use_velocity`, `reference_sensor` of a source location in another mode than TDOA, and `max_condition_number` with another estimator than the column-scaled one;
  - the solver tolerances and `linear_solve` of an orbit fit with normalized QR;
  - `precedence_scope` in `sidereon_sp3_merge` without the precedence combination. `sidereon_sp3_merge_input_identity` still accepts it and writes it into the identity, so an identity recorded by 4.7.0 can be formed again;
  - `has_polar_motion` in `sidereon_observe` for the Sun and the Moon;
  - tide constants without the solid Earth tide;
  - the shadow of the Moon with the conical shadow function, which has none;
  - the direction of energy 1 of `sidereon_lambert_battin` without a revolution.
- A coarse search takes at most 10,000 seeds. `sidereon_signal_replica` and the functions that form a list from a start, an end and a step refuse a request that no memory holds, with the status of an invalid count or step.

### Fixed

- The Doppler velocity solves apply the policy a caller states: `sidereon_solve_spp_with_doppler_velocity`, `sidereon_solve_broadcast_with_doppler_velocity` and their `_v2` and `_v3` forms. 4.7.0 returned the fix without the stated PDOP, radius and residual limits and without the coarse search from the first two, refused a GDOP limit there, and refused every stated policy in the `_v2` and `_v3` forms with `SIDEREON_STATUS_INVALID_ARGUMENT`. A position that a stated limit refuses is now `SIDEREON_STATUS_SOLVE` without a solution, and with a coarse search the position can come from another start. Without a policy the default limits apply.
- `SIDEREON_PROPAGATION_INTEGRATOR_DP54` selects DP54 in orbit fits and orbit-parameter fits. 4.7.0 used the estimator's default there, DP853 for normalized QR. `SIDEREON_PROPAGATION_INTEGRATOR_AUTOMATIC` selects the estimator's default. DP54 is 0, so a `SidereonOrbitFitOptions` or `SidereonOrbitParameterFitOptions` filled with zeros or by hand without `integrator` gets DP54 as well and its fit changes: 0.09 mm in the initial position of two GPS satellites over one day. The init functions write `SIDEREON_PROPAGATION_INTEGRATOR_AUTOMATIC`.
- Fault detection and exclusion applies the policy stated in `inputs->base.policy`, limits and coarse search, to every solve of the search, in the `_v2` and `_with_source` functions with and without robust weights. 4.7.0 refused a GDOP limit there and ignored PDOP, radius and residual limits and the coarse search. Limits that contradict those of `SidereonFdeOptions` are refused with `SIDEREON_STATUS_INVALID_ARGUMENT`.
- The batch solves apply a policy stated in a row to that row. 4.7.0 refused a GDOP limit in a row, ignored the others in `sidereon_solve_spp_batch_serial` and `sidereon_solve_spp_batch_parallel`, and refused every stated policy in the `_v3` forms. A row and a batch that state different policies are refused with `SIDEREON_STATUS_INVALID_ARGUMENT`.
- `sidereon_dgnss_position_solve`, the solves with a placement and the static solves apply a stated policy. 4.7.0 refused a GDOP limit, and in the `_v3` forms every stated policy, and ignored the others. A solution that a limit refuses is `SIDEREON_STATUS_SOLVE`.
- The static solves take one `validation`, `coarse_search_seeds`, QZSS clock and troposphere model for all epochs from the epochs that state them. Epochs that state different ones are refused with `SIDEREON_STATUS_INVALID_ARGUMENT`. The first forms and the `_v2` forms refuse `robust_enabled` of an epoch, as the `_v3` forms do; the robust setting of the solve is in its options. It was ignored.
- A `p_emt` of 0 in `SidereonAraimIntegrityAllocation` is used as stated. 4.7.0 replaced it with 1e-5, the value `sidereon_araim_allocation_lpv_200` writes.
- A stated `mu_km3_s2` with `SIDEREON_PROPAGATION_FORCE_MODEL_EARTH_PHASE_A` or `SIDEREON_PROPAGATION_FORCE_MODEL_EARTH_PHASE_B` is refused with `SIDEREON_STATUS_INVALID_ARGUMENT`. 4.7.0 ignored it. Two-body, J2 and composite models apply it as before.
- Zonal together with spherical-harmonic gravity is refused by the engine's rule in every propagation and fit, with the engine's text and error details. The status is `SIDEREON_STATUS_INVALID_ARGUMENT` everywhere. In 4.7.0 the orbit fits with an environment argument and the orbit-parameter fits returned `SIDEREON_STATUS_SOLVE`, and the first functions refused it by a check of their own with another text.
- UT1 - UTC in the last microseconds before a leap second and inside it is that of the ending day. It was one second too large.
- Precise samples from cubic clock data keep an epoch with a fraction of a second. It was placed on the whole second before, which moved a satellite by up to 3.2 km.
- Atmospheric drag has a density where the temperature of NRLMSISE-00 leaves its range, at high latitudes between about 108 and 119 km with a daily `Ap` above about 200. The density fell towards zero there, or the propagation failed.
- The lighting ratio with the Earth and Moon terms of Orekit is never below 0.
- A least-squares solve whose cost is beyond the range of binary64 fails with `SIDEREON_STATUS_SOLVE`, and the error names the number. It could return an infinite cost.
- An RTK filter goes on through an epoch with fewer than three double differences. Such an epoch could fail with a singular geometry.
- A wide-lane solve in which every fragment is too short reports the count and the minimum, instead of a solve without epochs.
- The troposphere of the single-point and PPP solves covers receivers from 5,000 m below the ellipsoid to 84,852 m above it. It was zero below -100 m and above 10,000 m. The RTKLIB model keeps its limits.
- `sidereon_navcen_parse_at` counts an active notice of the type `UNUSUFN` without a time, and does not count forecast types without a time as outages.
- With a coarse search that finds no solution, the error names the limit that refused a position, not the error of the last start.
- The pass searches with `time_tolerance_s` 0, the default (`sidereon_tle_find_passes`, `sidereon_tle_find_exact_passes`, `sidereon_tle_find_exact_passes_with_validity`, `sidereon_satellite_constellation_passes`, `sidereon_satellite_constellation_exact_passes`), find the dips below the mask between two maxima, or between a maximum and an end of the window. 4.7.0 could give two passes as one, or leave out a pass that ends before another one still open at the end of the window: from latitude 0, longitude 0 with a mask of 10 degrees, the six hours from 2026-12-23 00:00 UTC lacked the pass of COSMOS 2476 from 1,936 to 14,312 s and that of COSMOS 2485 from 0 to 11,701 s. For satellites of at most six revolutions per day at apogee they also find dips and short passes between two samples, where 4.7.0 gave two passes as one, no pass, or the start of the window as the culmination. This concerns medium, geosynchronous and eccentric orbits; all other passes keep their bits. Dips and passes of at most 0.5 s can still be missed, and with a positive `time_tolerance_s` those between two samples, which a smaller `step_seconds` finds.
- With a positive `time_tolerance_s` the same pass searches give the crest as culmination where it lies in the first or last sampling step of a pass. 4.7.0 gave the start or end of the pass, or a lower maximum, mostly for a pass open at the start of the window with its crest soon after. A crest within a second of an end of the window can still be given about half a second off. All other culminations keep their bits.

## [4.7.0] - 2026-12-22

### Added

- Terrain horizon masks for DTED and memory-mapped terrain stores, including terrain-surface, geodetic and ITRF stations, coverage policies and geoid gaps (`sidereon_terrain_horizon_*`, `sidereon_horizon_mask_*`), with typed errors in `SIDEREON_ENGINE_ERROR_FAMILY_HORIZON_MASK`.
- Regional GTX, NOAA binary and ISG 2.0 geoid readers, caller-supplied grids, datum metadata attachment and frame compatibility checks (`sidereon_geoid_grid_set_reference`, `sidereon_geoid_grid_check_frame_compatibility`), checked interpolation and height conversion (`sidereon_geoid_grid_*`), with typed lookup errors in `SIDEREON_ENGINE_ERROR_FAMILY_GEOID_LOOKUP`.
- Custom geodesic ellipsoids, polygons with optional holes, polylines and tentative vertices and edges (`sidereon_geodesic_ellipsoid_*`, `sidereon_geodesic_polygon_*`).
- ITRF2014 and ITRF2020 plate motion models and epoch transformations (`sidereon_frame_catalog_plate_*`, `sidereon_frame_catalog_propagate_position_on_plate`, `sidereon_frame_catalog_transform_between_epochs`).
- Extended NMEA messages, including GNS, HDT, THS, ROT and proprietary payloads, and VTG and GST writers (`sidereon_nmea_parse_message`, `sidereon_nmea_rewrite_message`, `sidereon_nmea_write_vtg`, `sidereon_nmea_write_gst`).
- SEM and YUMA GNSS almanacs, IGS Earth rotation parameters, and Earth orientation and leap-second file readers (`sidereon_gnss_almanac_*`, `sidereon_igs_erp_*`, `sidereon_eop_*`, `sidereon_timescales_from_scale_with_eop`), with typed errors in `SIDEREON_ENGINE_ERROR_FAMILY_GNSS_ALMANAC`, `SIDEREON_ENGINE_ERROR_FAMILY_IGS_ERP`, and `SIDEREON_ENGINE_ERROR_FAMILY_EOP_FILE`. Loaded Earth orientation data can drive time and frame calculations, with UT1 from 1960 on when paired with a standard leap-second table that starts at MJD 41317. The data catalog includes Earth orientation and leap-second products (`sidereon_data_earth_orientation_product_json`).
- Split TT and TDB Julian dates for eclipse, Moon phase and season calls (`sidereon_almanac_*_jd`, which without a kernel accept TT Julian dates from 2378495.0 to 2524595.0), and all-pairs TCA screening (`sidereon_screen_tca_catalog`, `sidereon_tca_catalog_report_*`).
- Broadcast navigation selection and BeiDou signal configuration (`sidereon_broadcast_ephemeris_set_options_v1`, `sidereon_broadcast_beidou_*`), known transmission times (`sidereon_broadcast_ephemeris_transmission_times`, `sidereon_rinex_nav_frame_transmission_times`), raw placement pseudoranges (`sidereon_solve_spp_with_placement_pseudoranges`), Doppler Earth rotation conventions (`sidereon_solve_spp_with_doppler_velocity_v2`, `sidereon_solve_broadcast_with_doppler_velocity_v2`), and SBAS ionosphere variance models (`sidereon_sbas_iono_grid_set_variance_model`, `sidereon_sbas_iono_grid_slant_variance_m2_with_model`).
- LAMBDA iteration budgets (`SidereonLambdaSearchOptionsV1`, `SIDEREON_MAX_LAMBDA_SEARCH_ITERATIONS`, `sidereon_lambda_ils_search_with_options`), a hydrostatic delay switch for relative positioning (`SidereonRelposOptionsV2`, `sidereon_rtklib_relpos_new_v2`), and the published Eckstein-Hechler terms (`sidereon_eckstein_hechler_*_with_terms`, `sidereon_eckstein_hechler_propagator_terms`).
- Defaults for new option structs: `sidereon_broadcast_options_v1_default`, `sidereon_lambda_search_options_v1_default`, `sidereon_relpos_options_v2_default`, `sidereon_tca_catalog_screening_options_v1_default`, and `sidereon_trls_solve_options_v1_default`.
- BVLS and NNLS with warm starts (`sidereon_lsq_linear_bvls`, `SidereonNnlsOptionsV1`, `sidereon_nnls_options_v1_default`, `sidereon_nnls`). `sidereon_linear_least_squares_options_v1_default` fills the options, `sidereon_linear_least_squares_summary`, `sidereon_linear_least_squares_values` and `sidereon_linear_least_squares_active_mask` read a result, and `sidereon_linear_least_squares_free` releases it. Parameters, residuals, cost and residual norm are those of the exact minimizer for the given doubles, each rounded once. Dependent columns give the minimizer of least norm. A start changes the work and not the result, except where `max_iterations` or the limit of work ends a solve.
- Dense quadratic programming (`sidereon_solve_dense_qp`, `sidereon_dense_qp_*`). Solution, objective and multipliers are those of the exact minimizer for the given doubles, each rounded once, and multipliers that are not unique have the least norm. Infeasible, unbounded and nonconvex problems are decided exactly. If the constraints have no common point, often by rounding as with `x = 0.1`, `y = 0.2` and `x + y = 0.3`, all equalities and inequalities are relaxed by the `tolerance` option, and `sidereon_dense_qp_status` then gives `SIDEREON_DENSE_QP_STATUS_RELAXED`.
- Trust-region subproblem and finite difference step options (`sidereon_solve_data_problem_with_options`, `sidereon_solve_data_problem_drop_one_with_options`). These calls return finite numbers only: a final cost beyond the range of binary64 is an error.
- Versioned IONEX batch calls (`sidereon_ionex_slant_delays_v2`, `sidereon_ionex_slant_delay_results_v2`, `sidereon_ionex_slant_delay_results_at_instants_v2`, `sidereon_ionex_slant_delay_results_at_instants_owned_v2`) accepting optional receiver ellipsoidal heights (`SidereonIonexReceiverHeight`); an omitted height retains the zero-height default.
- Full-precision satellite pass searches, instant look angles, UTC pass-epoch conversion, and `SidereonRtklibEpoch` atmospheric delays (`SidereonExactPassOptionsV1`, `SIDEREON_EXACT_PASS_OPTIONS_V1_ABI`, `sidereon_exact_pass_options_v1_init`, `SidereonLookAngleOptionsV1`, `SIDEREON_LOOK_ANGLE_OPTIONS_V1_ABI`, `sidereon_look_angle_options_v1_init`, `SidereonExactSatellitePass`, `SidereonExactPassList`, `sidereon_tle_find_exact_passes`, `sidereon_tle_find_exact_passes_with_validity`, `sidereon_exact_pass_list_count`, `sidereon_exact_pass_list_values`, `sidereon_exact_pass_list_to_utc_passes`, `sidereon_exact_pass_list_ut1_degraded`, `sidereon_exact_pass_list_free`, `SidereonTleBatchExactPasses`, `sidereon_tle_batch_find_exact_passes`, `sidereon_tle_batch_exact_passes_satellite_count`, `sidereon_tle_batch_exact_passes_pass_count`, `sidereon_tle_batch_exact_passes_values`, `sidereon_tle_batch_exact_passes_to_utc_passes`, `sidereon_tle_batch_exact_passes_ut1_degraded`, `sidereon_tle_batch_exact_passes_free`, `sidereon_tle_look_angle_at_instant`, `sidereon_tle_look_angle_at_instant_with_validity`, `sidereon_tle_look_angles_at_instants`, `sidereon_tle_look_angles_at_instants_with_validity`, `sidereon_tle_batch_look_angles_at_instants`, `sidereon_tle_batch_look_angles_at_instants_with_validity`, `sidereon_pass_instant_to_utc_epoch`, `SidereonFleetExactPass`, `SidereonSatelliteConstellationExactPasses`, `sidereon_satellite_constellation_exact_passes`, `sidereon_satellite_constellation_exact_passes_count`, `sidereon_satellite_constellation_exact_passes_values`, `sidereon_satellite_constellation_exact_passes_to_utc_passes`, `sidereon_satellite_constellation_exact_passes_ut1_degraded`, `sidereon_satellite_constellation_exact_passes_error_payload`, `sidereon_satellite_constellation_exact_passes_free`, `sidereon_satellite_constellation_look_angle_arcs_at_instants`, `sidereon_satellite_constellation_look_angles_ut1_degraded`, `SidereonTropoMappingModel`, `SidereonTropoMappingOptionsV1`, `SIDEREON_TROPO_MAPPING_OPTIONS_V1_ABI`, `sidereon_tropo_mapping_options_v1_init`, `sidereon_tropo_mapping_factors_at_rtklib_epoch`, `sidereon_tropo_mapping_factors_checked_at_rtklib_epoch`, `sidereon_tropo_slant_delay_at_rtklib_epoch`, `sidereon_ionex_slant_delay_at_rtklib_epoch`, `sidereon_ionex_slant_delay_with_policy_at_rtklib_epoch`).
- TEME-to-GCRS rotation matrix (`sidereon_frame_teme_to_gcrs_matrix`) and TEME-to-GCRS position covariance rotation (`sidereon_tca_teme_to_gcrs_position_covariance`), with GCRS frame documentation on close-approach probability functions (`SidereonTcaPcOptions`, `sidereon_tca_collision_probability`, `sidereon_find_tca_conjunctions_from_tles`, `sidereon_screen_tca_conjunctions_from_tle_catalog`).
- Split Terrestrial Time scale resolution (`sidereon_timescales_from_tt_split`, `sidereon_timescales_from_tt_split_validated`), ISO 8601 / RFC 3339 timestamp parsing and formatting with byte-offset errors (`SidereonIso8601DateFormat`, `SidereonIso8601Separator`, `SidereonIso8601PrecisionMode`, `SidereonIso8601UtcSuffix`, `SidereonIso8601ParseOptionsV1`, `SidereonIso8601FormatOptionsV1`, `SidereonIso8601DateTime`, `SIDEREON_ISO8601_PARSE_OPTIONS_V1_ABI`, `SIDEREON_ISO8601_FORMAT_OPTIONS_V1_ABI`, `SIDEREON_ISO8601_GUARANTEED_FRACTIONAL_DIGITS`, `SIDEREON_ISO8601_LEAP_SECOND_GUARANTEED_FRACTIONAL_DIGITS`, `SIDEREON_ISO8601_MAX_FIXED_FRACTIONAL_DIGITS`, `sidereon_iso8601_parse_options_v1_default`, `sidereon_iso8601_parse_options_v1_rfc3339`, `sidereon_iso8601_format_options_v1_full`, `sidereon_iso8601_format_options_v1_fixed`, `sidereon_iso8601_parse_datetime`, `sidereon_iso8601_parse_time_scales`, `sidereon_instant_parse_iso8601`, `sidereon_instant_to_iso8601`, `sidereon_instant_to_iso8601_full_precision`, `sidereon_instant_to_iso8601_with_options`, `SIDEREON_ENGINE_ERROR_FAMILY_ISO8601`), scale-dependent GPS coordinate seconds, GPS coordinate days, and two-part Modified Julian Dates (`SIDEREON_GPS_EPOCH_JD`, `SIDEREON_GPS_EPOCH_MJD`, `SIDEREON_GPS_EPOCH_JDN`, `SidereonGpsCoordSeconds`, `SidereonGpsCoordDays`, `SidereonModifiedJulianDateSplit`, `sidereon_gps_coord_seconds_new`, `sidereon_gps_coord_seconds_from_seconds`, `sidereon_gps_coord_seconds_to_seconds`, `sidereon_instant_from_gps_coord_seconds`, `sidereon_instant_gps_coord_seconds`, `sidereon_instant_from_gps_coord_seconds_split`, `sidereon_instant_gps_coord_seconds_split`, `sidereon_gps_coord_days_new`, `sidereon_gps_coord_days_to_days`, `sidereon_instant_from_gps_coord_days`, `sidereon_instant_gps_coord_days`, `sidereon_mjd_split_new`, `sidereon_mjd_split_to_mjd`, `sidereon_instant_from_mjd_split`, `sidereon_instant_mjd_split`), and CCSDS 301.0-B-4 CDS and CUC binary time codecs (`SIDEREON_CCSDS_EPOCH_MJD`, `SIDEREON_CCSDS_EPOCH_JD`, `SIDEREON_CCSDS_AGENCY_1950_EPOCH_MJD`, `SIDEREON_CCSDS_CDS_DECODE_OPTIONS_V1_ABI`, `SIDEREON_CCSDS_CUC_DECODE_OPTIONS_V1_ABI`, `SidereonCcsdsCdsEpochKind`, `SidereonCcsdsCdsDayWidth`, `SidereonCcsdsCdsSubmillisResolution`, `SidereonCcsdsCdsEpoch`, `SidereonCcsdsCdsPField`, `SidereonCcsdsCdsTime`, `SidereonCcsdsCdsDecodeOptionsV1`, `SidereonCcsdsCucEpochKind`, `SidereonCcsdsCucEpoch`, `SidereonCcsdsCucPField`, `SidereonCcsdsCucTime`, `SidereonCcsdsCucDecodeOptionsV1`, `sidereon_ccsds_cds_decode_options_v1_default`, `sidereon_ccsds_cds_p_field_from_byte`, `sidereon_ccsds_cds_p_field_to_byte`, `sidereon_ccsds_cds_decode`, `sidereon_ccsds_cds_encode`, `sidereon_instant_from_ccsds_cds`, `sidereon_instant_to_ccsds_cds`, `sidereon_ccsds_cuc_decode_options_v1_default`, `sidereon_ccsds_cuc_p_field_from_bytes`, `sidereon_ccsds_cuc_p_field_to_bytes`, `sidereon_ccsds_cuc_decode`, `sidereon_ccsds_cuc_encode`, `sidereon_instant_from_ccsds_cuc`, `sidereon_instant_to_ccsds_cuc`, `SIDEREON_ENGINE_ERROR_FAMILY_CCSDS_TIME`).
- Media-corrected and polymorphic batch observable predictions (`SIDEREON_MEDIA_PREDICT_OPTIONS_V1_ABI`, `SidereonObservableIonosphereKind`, `SidereonAppliedMediaCorrections`, `SidereonMediaPredictedObservables`, `SidereonMediaPredictOptionsV1`, `sidereon_media_predict_options_v1_init`, `sidereon_sp3_observables_batch_with_media`, `sidereon_broadcast_observables_batch_with_media`, `sidereon_ephemeris_source_observables_batch`, `sidereon_ephemeris_source_observables_batch_with_media`) and direct DTED terrain-store builders (`sidereon_mmap_terrain_from_dted_tile_list`, `sidereon_mmap_terrain_from_dted_tree`).
- Non-Earth body-fixed frames, IAU WGCCRE 2015 orientation models for 61 solar-system bodies, NAIF binary PCK (`DAF/PCK` Types 2, 3, and 20 in both byte orders with multi-kernel precedence), lunar PA/ME frames for JPL DE421 and DE440, spherical/biaxial/triaxial ellipsoids, planetocentric and planetographic coordinates with East/West longitude sense, sub-observer points, surface illumination angles, and frame-tagged surface observers with light time, solar gravitational deflection, special-relativistic stellar aberration, and the observer speed limit (`SIDEREON_NAIF_MOON_ID`, `SIDEREON_MOON_MEAN_RADIUS_KM`, `SIDEREON_MOON_PA_DE421_FRAME_ID`, `SIDEREON_MOON_ME_DE421_FRAME_ID`, `SIDEREON_MOON_PA_DE440_FRAME_ID`, `SIDEREON_MOON_ME_DE440_ME421_FRAME_ID`, `SIDEREON_BODY_OBSERVE_OPTIONS_V1_ABI`, `SIDEREON_IAU_BODY_COUNT`, `SIDEREON_BODY_NAME_C_BYTES`, `SIDEREON_PCK_NAME_C_BYTES`, `SIDEREON_PCK_WORD_C_BYTES`, `SidereonIauBody`, `SidereonMoonFrameSeries`, `SidereonBodyFixedFrameKind`, `SidereonDafByteOrder`, `SidereonPositiveLongitudeSense`, `SidereonSubPointMethod`, `SidereonBodyFixedFrame`, `SidereonBodyFixedPositionKm`, `SidereonBodyFixedStateKm`, `SidereonBodyInertialPositionKm`, `SidereonBodyInertialStateKm`, `SidereonBodyOrientation`, `SidereonBodyOrientationInfo`, `SidereonIauBodyInfo`, `SidereonIauOrientationAngles`, `SidereonBinaryPck`, `SidereonBinaryPckKernels`, `SidereonDafFileRecord`, `SidereonPckSegmentDescriptor`, `SidereonPckTransform`, `SidereonMoonFrameSeriesInfo`, `SidereonBodyEllipsoid`, `SidereonPlanetocentricPosition`, `SidereonPlanetographicPosition`, `SidereonLocalEnuBasis`, `SidereonBodySurfaceLookAngle`, `SidereonBodySurfaceObserver`, `SidereonSubPointResult`, `SidereonIlluminationAngles`, `SidereonBodyObserveOptionsV1`, `SidereonBodySurfaceObservation`, `sidereon_body_fixed_frame_*`, `sidereon_body_fixed_position_km_new`, `sidereon_body_fixed_state_km_new`, `sidereon_body_inertial_position_km_new`, `sidereon_body_inertial_state_km_new`, `sidereon_body_orientation_*`, `sidereon_iau_body_*`, `sidereon_iau_orientation*`, `sidereon_binary_pck_*`, `sidereon_moon_*`, `sidereon_body_ellipsoid_*`, `sidereon_positive_longitude_sense_*`, `sidereon_planetocentric_*`, `sidereon_body_fixed_to_planetocentric`, `sidereon_planetographic_*`, `sidereon_body_fixed_to_planetographic`, `sidereon_sub_observer_point_on_body`, `sidereon_surface_illumination_angles`, `sidereon_body_surface_observer_*`, `sidereon_body_observe_options_v1_*`, `sidereon_observe_from_body_surface_spk`, `sidereon_observe_from_body_surface_spk_kernels`, `sidereon_observe_from_body_surface_barycentric_state`, `sidereon_observe_from_body_surface_direct`), with typed errors in `SIDEREON_ENGINE_ERROR_FAMILY_BODY_FRAME`, `SIDEREON_ENGINE_ERROR_FAMILY_PCK`, and `SIDEREON_ENGINE_ERROR_FAMILY_BODY_OBSERVE`.
- RINEX 4 BeiDou-3 CNAV-1/2/3 (`CNV1`, `CNV2`, `CNV3`) and NavIC L1 (`L1NV`) ephemeris reading, programmatic construction, validation, RINEX 4 writing, evaluation, code-specific group delays, and broadcast-store selection (`SidereonModernNavMessage`, `SidereonBeidouSatelliteType`, `SidereonModernNavParametersKind`, `SidereonNavEpoch`, `SidereonBeidouCnavFields`, `SidereonNavicL1Fields`, `SidereonModernBroadcastRecord`, `SidereonModernBroadcastEvaluation`, `SidereonRinexNavModernRecords`, `SIDEREON_BEIDOU_SPP_SIGNAL_B1C_DATA`, `SIDEREON_BEIDOU_SPP_SIGNAL_B1C_PILOT`, `SIDEREON_BEIDOU_SPP_SIGNAL_B2A_DATA`, `SIDEREON_BEIDOU_SPP_SIGNAL_B2A_PILOT`, `SIDEREON_BEIDOU_SPP_SIGNAL_B2B_I`, `sidereon_modern_nav_message_from_rinex`, `sidereon_modern_nav_message_rinex_token`, `sidereon_beidou_satellite_type_from_code`, `sidereon_beidou_satellite_type_reference_axis_m`, `sidereon_beidou_cnav_fields_default`, `sidereon_navic_l1_fields_default`, `sidereon_modern_broadcast_record_validate`, `sidereon_modern_broadcast_record_from_rinex`, `sidereon_modern_broadcast_record_to_rinex`, `sidereon_parse_rinex_nav_modern_records`, `sidereon_rinex_nav_modern_records_free`, `sidereon_rinex_nav_modern_records_count`, `sidereon_rinex_nav_modern_records_item`, `sidereon_encode_rinex_nav_v4_modern`, `sidereon_modern_broadcast_record_beidou_code_delay_s`, `sidereon_modern_broadcast_record_beidou_ionosphere_free_delay_s`, `sidereon_modern_broadcast_record_navic_l1_code_delay_s`, `sidereon_modern_broadcast_record_navic_l5_code_delay_s`, `sidereon_modern_broadcast_record_issue`, `sidereon_modern_broadcast_record_validity_limit_s`, `sidereon_modern_broadcast_record_is_usable`, `sidereon_modern_broadcast_record_delta_a_m`, `sidereon_modern_broadcast_record_transmission_time_sow`, `sidereon_modern_broadcast_record_evaluate`, `sidereon_broadcast_group_delays_try_beidou_code_delay_m`, `sidereon_broadcast_ephemeris_from_modern_records`, `sidereon_broadcast_ephemeris_modern_record_count`, `sidereon_broadcast_ephemeris_modern_records`, `sidereon_broadcast_ephemeris_extend_modern_records`, `sidereon_broadcast_ephemeris_select_modern_record_at`, `sidereon_broadcast_ephemeris_select_modern_by_issue_at`), with typed errors in `SIDEREON_ENGINE_ERROR_FAMILY_RINEX_NAV` and `missing_group_delay` in `SIDEREON_ENGINE_ERROR_FAMILY_RTKLIB_SPP`. The accessors and writers accept valid parsed records with non-positive `sqrt_a` or out-of-range eccentricity and report `not_representable` for out-of-range D19.12 fields; `sidereon_modern_broadcast_record_validate`, `sidereon_modern_broadcast_record_evaluate`, `sidereon_broadcast_ephemeris_from_modern_records`, and `sidereon_broadcast_ephemeris_extend_modern_records` validate all elements.
- Versioned single-query IONEX slant-delay entry points accepting an explicit WGS84 receiver ellipsoidal height (`sidereon_ionex_slant_delay_v2`, `sidereon_ionex_slant_delay_with_policy_v2`, `sidereon_ionex_slant_delay_with_coverage_policy_v2`, `sidereon_ionex_slant_delay_at_instant_v2`, `sidereon_ionex_slant_delay_at_instant_with_policy_v2`).
- Versioned emission-media batch options and entry points exposing `VMF1` troposphere mapping, broadcast Klobuchar and Galileo NeQuick-G ionosphere models, and custom surface meteorology (`SIDEREON_EMISSION_MEDIA_OPTIONS_V2_ABI`, `SidereonEmissionMediaOptionsV2`, `sidereon_emission_media_options_v2_init`, `sidereon_sp3_emission_media_batch_at_j2000_s_v2`, `sidereon_broadcast_emission_media_batch_at_j2000_s_v2`).
- Altitude-scaled zenith wet delay (`ZwdProfile`) zenith and ECEF slant troposphere calls and split-Julian-date troposphere mapping factor calls with `VMF1` support (`SidereonTropoZenithModel`, `SidereonZwdAltitudeClamp`, `SidereonZwdProfile`, `SIDEREON_TROPO_ZENITH_OPTIONS_V1_ABI`, `SidereonTropoZenithOptionsV1`, `SidereonZwdEpoch`, `SIDEREON_ZWD_SLANT_OPTIONS_V1_ABI`, `SidereonZwdSlantOptionsV1`, `sidereon_zwd_profile_init`, `sidereon_tropo_zenith_options_v1_init`, `sidereon_zwd_slant_options_v1_init`, `sidereon_tropo_zenith_delay_with_options`, `sidereon_tropo_zwd_zenith_wet_delay`, `sidereon_tropo_zwd_delay_xyz`, `sidereon_tropo_mapping_factors_with_options`, `sidereon_tropo_mapping_factors_checked_with_options`).
- `SidereonSppInputsV3` solver entry points across batch SPP, DGNSS, exact-epoch SPP, Doppler-velocity SPP, and static positioning (`sidereon_solve_spp_batch_serial_v3`, `sidereon_solve_spp_batch_parallel_v3`, `sidereon_dgnss_position_solve_v3`, `sidereon_solve_spp_v3_at_exact_epoch`, `sidereon_solve_spp_with_doppler_velocity_v3`, `sidereon_solve_broadcast_with_doppler_velocity_v3`, `SIDEREON_STATIC_POSITION_EPOCH_V3_ABI_VERSION`, `SidereonStaticPositionEpochV3`, `sidereon_static_position_epoch_v3_init`, `sidereon_solve_static_position_sp3_v3`, `sidereon_solve_static_position_broadcast_v3`). The batch, DGNSS and static calls refuse settings other than the defaults in `inputs.base.policy` with `SIDEREON_STATUS_INVALID_ARGUMENT`.
- RINEX and RTCM SPP assembly options exposing per-constellation `signal_policy` code priorities and satellite allow-lists (`SidereonSignalPolicyEntry`, `SIDEREON_RINEX_SPP_OPTIONS_V3_ABI_VERSION`, `SidereonRinexSppOptionsV3`, `sidereon_rinex_spp_options_v3_init`, `sidereon_spp_inputs_from_rinex_obs_v3`, `sidereon_solve_spp_from_rinex_obs_v3`, `sidereon_spp_inputs_from_rinex_obs_with_source_v3`, `sidereon_solve_spp_from_rinex_obs_with_source_v3`, `sidereon_spp_inputs_from_rtcm_msm_v2`).
- TCA collision-probability options with independent per-side default-covariance switches (`SIDEREON_TCA_PC_OPTIONS_V2_ABI`, `SidereonTcaPcOptionsV2`, `sidereon_tca_pc_options_v2_init`, `sidereon_tca_collision_probability_v2`, `sidereon_find_tca_conjunctions_from_tles_v2`, `sidereon_screen_tca_conjunctions_from_tle_catalog_v2`) and propagated-covariance TCA options with RTN acceleration process noise (`SIDEREON_TCA_PROPAGATED_COVARIANCE_PC_OPTIONS_V2_ABI`, `SidereonTcaPropagatedCovariancePcOptionsV2`, `sidereon_tca_propagated_covariance_pc_options_v2_init`, `sidereon_find_tca_conjunctions_with_propagated_covariance_from_tles_v2`).
- V3 precise-orbit determination options exposing configurable geometry-quality thresholds (`SIDEREON_ORBIT_FIT_OPTIONS_V3_ABI`, `SidereonOrbitFitOptionsV3`, `sidereon_orbit_fit_options_v3_init`, `sidereon_orbit_fit_options_v3_trust_region`) and V3 orbit-fitting entry points across SP3, ECEF SP3, precise-ephemeris sample, state-sample, seeded, multi-satellite, and UT1-validity paths (`sidereon_fit_sp3_precise_orbit_v3`, `sidereon_fit_sp3_precise_orbit_with_validity_v3`, `sidereon_fit_sp3_precise_orbit_with_initial_state_v3`, `sidereon_fit_sp3_precise_orbit_with_initial_state_with_validity_v3`, `sidereon_fit_sp3_precise_orbits_v3`, `sidereon_fit_sp3_precise_orbits_with_validity_v3`, `sidereon_fit_all_sp3_precise_orbits_v3`, `sidereon_fit_all_sp3_precise_orbits_with_validity_v3`, `sidereon_fit_sp3_ecef_precise_orbit_v3`, `sidereon_fit_sp3_ecef_precise_orbit_with_validity_v3`, `sidereon_fit_sp3_ecef_precise_orbits_v3`, `sidereon_fit_sp3_ecef_precise_orbits_with_validity_v3`, `sidereon_fit_all_sp3_ecef_precise_orbits_v3`, `sidereon_fit_all_sp3_ecef_precise_orbits_with_validity_v3`, `sidereon_fit_precise_ephemeris_sample_orbit_v3`, `sidereon_fit_precise_ephemeris_sample_orbit_with_validity_v3`, `sidereon_fit_precise_ephemeris_sample_orbit_with_initial_state_v3`, `sidereon_fit_precise_ephemeris_sample_orbit_with_initial_state_with_validity_v3`, `sidereon_fit_precise_ephemeris_sample_orbits_v3`, `sidereon_fit_precise_ephemeris_sample_orbits_with_validity_v3`, `sidereon_fit_precise_ephemeris_state_sample_orbit_v3`, `sidereon_fit_precise_ephemeris_state_sample_orbit_with_validity_v3`, `sidereon_fit_precise_ephemeris_state_sample_orbits_v3`, `sidereon_fit_precise_ephemeris_state_sample_orbits_with_validity_v3`).
- Explicit space-weather policies (`SpaceWeatherSource::TableWithPolicy`) via policy-attached table handles (`sidereon_space_weather_table_with_policy`, `sidereon_space_weather_table_policy`) across sampling, drag forces, decay estimation, state and covariance propagation environments, orbit fitting, and orbit parameter fitting, plus direct policy entry points (`sidereon_sourced_drag_force_new_with_policy`, `sidereon_estimate_decay_with_space_weather_table_and_policy`, `sidereon_estimate_decay_with_source_policy_and_context`).
- V2 SP3 satellite-event options and detector passing `SidereonOrbitFitOptionsV3` (including `geometry_thresholds`) into gap-fit orbit determination (`SIDEREON_GAP_FIT_OPTIONS_V2_ABI_VERSION`, `SidereonGapFitOptionsV2`, `sidereon_gap_fit_options_v2_default`, `SIDEREON_SP3_ORBIT_EVENT_OPTIONS_V2_ABI_VERSION`, `SidereonSp3OrbitEventOptionsV2`, `sidereon_sp3_orbit_event_options_v2_default`, `sidereon_sp3_orbit_events_v2`).
- Per-epoch V3 SPP batch input bundle and V3 RINEX epoch-input accessor exposing Galileo NeQuick-G coefficients, optional SBAS ionospheric grids, and QZSS/troposphere model selectors (`SIDEREON_SPP_BATCH_INPUT_V3_ABI_VERSION`, `SidereonSppBatchInputV3`, `sidereon_spp_batch_input_v3_init`, `sidereon_solve_spp_batch_v3_serial`, `sidereon_rinex_spp_inputs_epoch_inputs_v3`).
- Add a choice of the NeQuick-G arithmetic (`SidereonNequickGArithmetic`: `SIDEREON_NEQUICK_G_ARITHMETIC_EXACT`, the default, and `SIDEREON_NEQUICK_G_ARITHMETIC_FAST`) as the `nequick_g_arithmetic` argument of `sidereon_nequick_g_stec_tecu_with_arithmetic`, `sidereon_nequick_g_delay_m_with_arithmetic` and `sidereon_*_with_nequick_g_arithmetic` for every solve that can evaluate NeQuick-G: single point (`sidereon_solve_spp_v3`, `sidereon_solve_spp_v3_at_exact_epoch`, `sidereon_solve_spp_with_placement_pseudoranges`), batch (`sidereon_solve_spp_batch_{serial,parallel}_v3`, `sidereon_solve_spp_batch_v3_serial`), Doppler (`sidereon_solve_{spp,broadcast}_with_doppler_velocity_v3`), fault exclusion (`sidereon_{fde,robust_fde}_solve_{spp_v2,broadcast_v2,with_source}`), static (`sidereon_solve_static_position_{sp3,broadcast}_v3`) and RINEX or RTCM (`sidereon_solve_spp_from_rinex_obs{,_with_source}_{v2,v3}`, `sidereon_rinex_spp_inputs_solve`). An unknown code returns `SIDEREON_STATUS_INVALID_ARGUMENT`. Assembled RINEX and RTCM inputs do not carry the choice: pass it to the call that solves them. Fast takes about a fifth of the time. Its largest error found in a million random rays from the ground to navigation satellites is about `2e-12` relative and `3e-11` TECU; rare special rays have larger errors, up to `7e-3` relative and `0.5` TECU.

### Changed

- Depend on the published `sidereon` and `sidereon-core` 4.7.0 releases and `trust-region-least-squares` 0.14.0.
- The scenario determinism fingerprint from `sidereon_scenario_simulation_summary` and the JSON bytes from `sidereon_scenario_simulation_json` include the engine version. Both change with 4.7.0 even for identical scenario inputs.
- TLE assumed-decimal decoding for `B*` and the second mean-motion derivative scales by `libm::pow(10.0, exp)` instead of integer `powi(10.0, exp)`, shifting exponent `-5` by one ULP and changing decoded values and dependent SGP4 propagations at that exponent (`sidereon_tle_load`, `sidereon_parse_tle_file`, `sidereon_omm_to_element_set`, `sidereon_sgp4_satellite_from_omm`).
- SGP4 element-set bridges and propagator constructors refuse non-SGP4 `ephemeris_type` values outside blank, `0`, or `2` (including type `4`, SGP4-XP) with a typed error (`sidereon_tle_load`, `sidereon_parse_tle_file`, `sidereon_omm_from_tle`, `sidereon_omm_to_element_set`, `sidereon_sgp4_satellite_from_omm`, and TLE propagation, pass, look-angle, and TCA screening calls). TLE and OMM parsing and writing continue to preserve any ephemeris type.
- Post-decay SGP4 rebound states are detected directly from the secular semi-major-axis polynomial in `sidereon_tle_propagate_with_decay_latch`, pass finders, look-angle and visibility helpers, coverage, and TCA screening, returning a decay failure rather than a quadratic-rebound position. Plain `sidereon_tle_propagate` retains Vallado's reference bits unchanged.
- BeiDou ionosphere-free broadcast SPP positions, clocks, residuals, covariances, and validation statistics, dependent static solutions and PPP auto-initialization, and differential code corrections account for the B3I broadcast clock datum. Precise SP3 clocks with broadcast context retain their product clock datum unless falling back to broadcast; SBAS and SSR differential code corrections use the configured BeiDou carrier and IOD-matched group delay; BeiDou source transcripts include the code delay and carrier (which can change scenario determinism fingerprints); and exact-epoch BeiDou broadcast record selection applies the 14 s GPST/BDT offset when comparing `toe` distances.
- LAMBDA's default search budget increases from 10,000 to 1,000,000 iterations (`sidereon_lambda_ils_search`, `sidereon_rtklib_relpos_*`), allowing larger ambiguity sets to fix where the previous cap remained float.
- Relative positioning recognizes BeiDou PRNs 47 through 63. `SIDEREON_RTKLIB_MAXSAT` increases from 204 to 221, increasing the state and covariance lengths for filters with ambiguity states. `sidereon_rtklib_relpos_*` also masks caller-supplied `lli` flags to the standard RINEX/RTCM `0x03` loss-of-lock bits on ingestion and cycle-slip detection.
- Gravitational light deflection inside a deflecting body's apparent disc in `sidereon_observe*` (Sun) and `sidereon_almanac_*` apparent-place reductions (Sun, Jupiter, Saturn) follows ERFA 2.0.1 `eraLdsun`/`eraLd` inside the ERFA limiter cone instead of diverging near the centre; bits outside the limiter remain unchanged.
- Pre-1972 `sidereon_timescales_from_utc*` evaluations keep rubber-second `TAI - UTC` offsets separate from the Julian-day second count and evaluate `:60` labels at day fraction `1.0` so pre-1972 UTC labels remain strictly ordered.
- RINEX 3/4 `.9999E+09` unknown transmission-time sentinels on Keplerian, GLONASS, and SBAS navigation records are treated as unknown during broadcast store selection and `(satellite, toe, issue)` deduplication while retaining the stated value for writing; GLONASS and SBAS broadcast selectors reject non-finite query epochs.
- `sidereon_fde_solve_*` admits `DegenerateGeometryGdop` to the leave-one-out exclusion search.
- Multi-satellite orbit determination (`sidereon_fit_sp3_precise_orbits*`, `sidereon_fit_sp3_ecef_precise_orbits*`, `sidereon_fit_precise_ephemeris_sample_orbits*`, `sidereon_fit_precise_ephemeris_state_sample_orbits*`) deduplicates and orders requested satellite IDs before fitting so duplicate entries do not double-count ledger residuals and constellation statistics do not depend on input order.
- Built-in and existing geoid constructors (`sidereon_geoid_grid_from_egm96_dac`, `sidereon_geoid_grid_from_proj_egm96_gtx`, `sidereon_geoid_grid_from_egm2008_raster*`) automatically attach their `GeoidReference` datum metadata (EGM96, EGM2008, or WGS 84).
- The allowed-hosts catalog includes IERS, USNO, and IANA Earth orientation and leap-second product hosts (`datacenter.iers.org`, `hpiers.obspm.fr`, `maia.usno.navy.mil`, `data.iana.org`).
- Partial eclipse lighting and shadow fractions and solar radiation pressure accelerations use the engine's cancellation-free disc-overlap calculation.
- RAIM uses the chi-square survival-function inverse (`chi2_isf`) for the global threshold, accepting upper-tail false-alarm probabilities down to the smallest positive binary64 value and potentially shifting the default threshold by one ULP.
- `sidereon_dgnss_pseudorange_corrections` and `sidereon_dgnss_position_solve` refuse duplicate base observations whose tokens parse to the same satellite (including distinct spellings such as `"G05"` and `"G5"`) with `SIDEREON_STATUS_INVALID_ARGUMENT` and `SIDEREON_ENGINE_ERROR_FAMILY_DGNSS` (`kind = "invalid_input"`, `field = "base_observations"`, `reason = "duplicate satellite observation"`) regardless of input order, instead of keeping the last entry.
- Broadcast FDE (`sidereon_fde_solve_broadcast`, `sidereon_fde_solve_broadcast_v2`, `sidereon_robust_fde_solve_broadcast`, `sidereon_robust_fde_solve_broadcast_v2`) places broadcast satellites and selects broadcast records at `t_rx_j2000_s` rather than shifting placement to `t_rx_second_of_day_s`, matching `sidereon_solve_broadcast`; broadcast SPP and FDE retain `t_rx_second_of_day_s`'s finer sub-second fraction when consistent with `t_rx_j2000_s`.
- Pre-1972 `sidereon_timescales_from_utc` evaluations keep rubber-second `TAI - UTC` offsets separate from the Julian-day second count (removing up to `2^-15 s` of TT rounding error relative to ERFA 2.0.1), evaluate pre-1972 `:60` labels at day fraction `1.0`, evaluate pre-1972 TAI-to-UTC lookups on split dates (eliminating +50 ms and +100 ms TT jumps near the 1961-08-01 and 1968-02-01 negative UTC steps), and accept valid year `0000` labels in TAI, TT, and TDB.
- Broadcast, SBAS and SSR sources measure a transmission time that lies more than a week from the reference epoch of the selected record by the full time difference, with one week crossover. 4.6.0 reduced times in seconds to the week. The clock polynomial is therefore extrapolated over whole weeks, and a satellite whose position or clock is then not finite has no state. Times within a week keep their bits.
- `sidereon_ionex_slant_delay_at_instant`, `sidereon_ionex_slant_delay_at_instant_with_policy`, and the instant-batch IONEX delay calls convert fractional-second split-Julian-date instants through exact split seconds rather than collapsing through a single binary64 J2000 second.
- `sidereon_spp_inputs_from_rinex_obs*` rolls converted receive-time civil labels whose exact second rounds up to `60.0` onto the start of the next minute instead of failing with `undefined_receive_time`, and `sidereon_spp_inputs_from_rtcm_msm` falls back to the next preferred signal code on a satellite when a higher-priority cell carries an invalid or missing pseudorange.
- `sidereon_dgnss_position_solve` rejects solutions whose doubled differential covariance or baseline vector overflows binary64 and computes baseline length via nested `hypot` when the squared norm is not normal; positioning residual RMS calculations scale non-normal squared sums so small nonzero residuals do not underflow to `0.0`.
- `sidereon_smooth_code` and `sidereon_smooth_code_v2` evaluate phase differences in exact rational arithmetic when either endpoint overflows binary64, recovering finite Hatch-smoothed code for finite phase changes; `sidereon_closed_form_initial_guess`, `sidereon_locate_source`, and `sidereon_locate_source_with` scale non-normal ToA/TDOA residual sums and opposite-sign extreme travel times to avoid overflow or SSE underflow.
- `sidereon_spk_load`, `sidereon_spk_state`, and `sidereon_spk_state_in_frame` (and SPK-backed almanac and observation calls) now read big-endian (`BIG-IEEE`) DAF/SPK files in addition to little-endian (`LTL-IEEE`) and evaluate SPK segment types 1, 5, 8, 9, 12, 13, 14, 15, 17, 18 (subtypes 0 and 1), and 19 (subtypes 0, 1, and 2) instead of returning `unsupported_binary_format` or `unsupported_state_segment_type`.
- `sidereon_broadcast_ephemeris_parse_nav` and `sidereon_broadcast_ephemeris_load_nav` now decode and retain RINEX 4 BeiDou CNAV-1/2/3 and NavIC L1 ephemerides. Legacy D1/D2 and NavIC LNAV selection stays the default under `SIDEREON_NAV_MESSAGE_PREFERENCE_PREFER_LEGACY` with legacy BeiDou codes, while selecting `SIDEREON_NAV_MESSAGE_PREFERENCE_PREFER_MODERN` or a modern BeiDou code (`B1C_DATA`, `B1C_PILOT`, `B2A_DATA`, `B2A_PILOT`, `B2B_I`) now evaluates modern records across `sidereon_broadcast_state_at_epoch_queries`, `sidereon_broadcast_observables`, `sidereon_solve_broadcast`, `sidereon_solve_rtklib`, `sidereon_solve_static_position_broadcast`, and SBAS/SSR/tight-fusion broadcast sources. Missing code group delays now report typed errors (`missing_broadcast_group_delay`, `missing_group_delay`, or `invalid_input` with `kind = "missing"`) instead of returning `NaN` or omitting the delay.
- `sidereon_spp_inputs_v2_init` and `sidereon_spp_inputs_v3_init` now initialize `day_of_year` to `1.0` and surface meteorology to `1013.25` hPa, `288.15` K, and `0.5` relative humidity, matching the engine's `SolveInputs` defaults instead of leaving invalid zero values.
- **Protection levels could be too small.** With several constellations, or with very uneven fault probabilities, `sidereon_araim`, `sidereon_araim_with_algorithm`, and `sidereon_araim_detailed` (`SIDEREON_ARAIM_ALGORITHM_CONSERVATIVE` and `SIDEREON_ARAIM_ALGORITHM_MAAST_AUTOMATIC`) left out fault modes that EU-US Working Group C Reference ADD v3.1 keeps, leaving integrity risk up to 3 % above the allocation and vertical levels up to 2 m (horizontal up to 0.3 m) too small; those modes are now kept, and other measured cases tighten by up to 0.05 m. The effective monitor threshold (`emt_m`) changes by up to 0.2 m, `p_unmonitored` counts modes excluded in the second pass, equal-prior ties no longer depend on satellite row order (shifting `SIDEREON_ARAIM_ALGORITHM_ADD_FIRST_PASS` levels by less than 0.0001 m), zero `pfa_vert` or `pfa_hor` on an active axis is now accepted when no fault modes are monitored, and out-of-range sigmas (`[1e-30, 1e30]` m, including in `sidereon_reliability_araim`, and geometry ratio `<= 1e15`), biases (`[0, 1e30]` m), tiny nonzero probabilities (`< 1e-100`), or allocations with both `phmi_vert` and `phmi_hor` zero are refused with `SIDEREON_STATUS_INVALID_ARGUMENT` and `SIDEREON_ENGINE_ERROR_FAMILY_ARAIM` (`invalid_ism` or `invalid_allocation`).
- **ARAIM results are exact for the given doubles and rounded once** (`sidereon_araim`, `sidereon_araim_with_algorithm`, `sidereon_araim_detailed`). With `SIDEREON_ARAIM_ALGORITHM_CONSERVATIVE` and `SIDEREON_ARAIM_ALGORITHM_MAAST_AUTOMATIC`, `vpl_m` is the smallest double at which the integrity equation holds, and `hpl_m` is the exact root of the sum of squares of both horizontal levels, rounded up. The levels of `SIDEREON_ARAIM_ALGORITHM_ADD_FIRST_PASS` and all other numbers are rounded to the nearest double. Budgets that the unmonitored probability or the fault priors almost use up keep full accuracy; their levels could be too small. Two jumps of the risk whose separations and biases both differ, or the risk and its target, count as equal if they agree to 3000 bits. An ordinary solution takes about as long as in 4.6.0: tens of microseconds for ten satellites, a few milliseconds for several hundred fault modes. Levels that lie exactly at the jump of a fault mode, jumps that nearly agree, and satellites placed symmetrically take up to about 50 ms with a few fault modes, and up to 0.5 s if line-of-sight components or nominal biases are below `1e-120` but not zero. Long lists take longer than in 4.6.0 where many modes need more digits: about 75 ms for 4,300 fault modes of a symmetric sky (27 ms in 4.6.0). 150,000 fault modes take about 1 s and 700 bytes of memory each. A list that no memory can be reserved for returns `SIDEREON_STATUS_SOLVE` (`numerical_failure`); a system that promises more memory than it has can still end the process.
- ARAIM has one rule for ties in the second pass. Where the level of an axis is the point at which the tail of a fault mode jumps from 1 to 1/2, the mode counts 1/2 there. A mode whose tails add up to exactly 1 is removed.
- `sidereon_cw_stm` and `sidereon_cw_propagate` return the doubles nearest to the exact values of the closed-form Hill / Clohessy-Wiltshire equations, without small-angle, near-root, or large-phase cancellation, shifting realistic matrix norms by up to `7e-13` relative (`5e-8` relative on non-root entries), propagated positions by up to `2e-11` relative, and velocities by up to `4e-12` relative. At zero elapsed time `sidereon_cw_propagate` returns the exact input state, and extreme-scale states whose propagated coordinates overflow binary64 now return `SIDEREON_STATUS_INVALID_ARGUMENT` with `SIDEREON_ENGINE_ERROR_FAMILY_RTN_FRAME` (`invalid_input`).
- Site-wise VMF1 mapping in PPP (`SIDEREON_PPP_TROPO_MAPPING_VMF1`) returns the exact values of the published VMF1 equations for the given doubles and epoch, rounded once, with the published constants read as exact decimals. For `ah` up to `0.0014`, `aw` up to `0.0012` and elevations from 3 to 90 degrees, hydrostatic factors change by up to `6e-10` relative (`9e-9` absolute) and wet factors by up to `2e-9` relative (`3e-8` absolute). Coefficients near the end of the binary64 range give the finite value of the continued fraction instead of `0.0`. A call takes about 0.4 microseconds instead of 0.05.
- `sidereon_residual_shapiro_wilk` returns the exact values of the published equations (Shapiro and Wilk 1965 for three values, Royston 1992 from four on) for the given sample, each rounded once, with the printed coefficients read as exact decimals. For ordinary residual samples of 3 to 6000 values, `W` changes by up to `7e-9` relative and `p_value` by up to `3e-6` relative. Scaling a sample with a power of two, reversing it or changing its sign does not change a bit. A sample of three with two equal values gives exactly `W = 0.75` and `p_value = 0.0`. A call takes about 3.3 times as long as before for three to five values, 1.7 times for 100 and 1.1 times from 500 on.
- `sidereon_ssr_store_evaluate_vtec` returns the exact values of the equations of IGS SSR Format Version 1.00, section 4.5.1, for the given doubles, each rounded once: pierce point, sun-fixed longitude, mapping factor, VTEC and STEC of each layer, total STEC, pseudorange delay and phase advance. Whether the satellite is above the horizon and a layer above the receiver is decided on exact values too. In 570,000 random cases with receivers on the ground, satellites above 5 degrees of elevation, pierce points up to 85 degrees of latitude and one layer of degree 4 to 16, 99.9 % of the angles change by less than `2e-13` rad. With coefficients other than `C_00` up to 5 TECU, 99.9 % of the changes are below `4e-10` TECU for VTEC, `7e-10` TECU for STEC and `2e-10` m for the delay; with coefficients up to the end of their range, below `1e-8` TECU, `3e-8` TECU and `5e-9` m. Single cases change by up to `1e-10` rad, `4e-7` TECU and `1e-7` m, and by more next to the poles, the horizon or a layer. With positive STEC, a frequency whose square overflows while the delay underflows to zero now gives a delay of `0.0` m instead of a refusal.
- `sidereon_nequick_g_stec_tecu`, `sidereon_nequick_g_delay_m` and the solves that evaluate NeQuick-G (`galileo_nequick.present` in `SidereonSppInputsV3`, or `SIDEREON_GALILEO_IONOSPHERE_MODEL_NEQUICK_G` in the RINEX options) return the exact value of the equations of European Commission Issue 1.2 for the given doubles, rounded once to the nearest double. This fixes wrong delays of up to `500` TECU (`80` m on E1) for a receiver at a pole and changes the slant TEC of 12,000 rays from the ground by up to `4e-7` TECU, 99 % of them by less than `7e-12` TECU. One ray takes about 0.6 ms on an Apple M4 core instead of 0.1 ms; `SIDEREON_NEQUICK_G_ARITHMETIC_FAST` keeps the speed. A ray from height 0 to a satellite that is below the horizon only by rounding is now refused. Large longitudes wrap without precision loss, unobstructed limb rays are accepted, and sub-surface chords return an error.
- `sidereon_atmosphere_nrlmsise00`, the NRLMSISE-00 drag forces (`sidereon_drag_force_acceleration`, `sidereon_sourced_drag_force_new`) and `sidereon_estimate_decay*` equal the NRL Fortran source of NRLMSISE-00, compiled in double precision, bit for bit. At exactly 200 km helium now gets its turbopause and chemistry correction, which changes total mass density by up to `2e-6` relative. At other altitudes, results with a daily `ap` and an explicit `lst` keep their bits; with a derived local solar time, and for drag at epochs without a split TT, densities change by up to `3e-14` relative, and by up to `1e-7` right at local midnight.
- `sidereon_atmosphere_nrlmsise00` now refuses `doy` outside `1..=366` and `lat_deg` outside `[-90, 90]` with `SIDEREON_STATUS_INVALID_ARGUMENT` and `SIDEREON_ENGINE_ERROR_FAMILY_ATMOSPHERE` (`out_of_domain`). Every finite result is returned, a negative density included: below 62.5 km, inputs with an `ap` above about 590 that were refused now give a result.
- The anomaly conversions (`sidereon_solve_kepler`, `sidereon_mean_to_eccentric_anomaly`, `sidereon_mean_to_true_anomaly`, `sidereon_eccentric_to_mean_anomaly`, `sidereon_eccentric_to_true_anomaly`, `sidereon_true_to_eccentric_anomaly`, `sidereon_true_to_mean_anomaly`) and `sidereon_propagate_kepler` return the double nearest to the exact result, near parabolic orbits and for large angles too. Realistic results of `sidereon_solve_kepler` and `sidereon_mean_to_eccentric_anomaly` change by up to `2e-10` rad for ellipses and `2e-7` relative for open orbits, the other conversions by up to `3e-14` rad, and `sidereon_propagate_kepler` by up to `2e-13` rad. `iterations` in `SidereonKeplerSolution` is still the count to convergence, zero for parabolic and circular orbits, but the count can differ: a mean anomaly of 0 with an eccentricity of 1.5 takes 1 iteration instead of 6, and an eccentricity above zero and up to `1e-10`, which gave 0, now has a count. `sidereon_true_to_eccentric_anomaly`, `sidereon_true_to_mean_anomaly`, `sidereon_propagate_kepler` and `sidereon_coe2eq` take every open-orbit true anomaly up to the last double short of the asymptote and give the exact value rounded once. 4.6.0 lost digits there and refused the last few doubles. At or beyond the asymptote the error stays `beyond_asymptote`; the double nearest to pi counts as the asymptote of a parabola.
- `sidereon_rv2coe`, `sidereon_coe2rv` and `sidereon_relative_mean_motion_from_state` are more accurate for near-circular, near-equatorial and near-parabolic orbits; every element of `sidereon_rv2coe` and every component of `sidereon_coe2rv` is the double nearest to the exact result. Realistic angles change by up to `2e-8` rad, the semi-major axis by up to `3e-14` relative, and positions and velocities by up to `4e-15` relative. `sidereon_coe2rv` refuses a circular orbit type with an eccentricity of `1e-10` or more with `degenerate_orbit`, and `sidereon_coe2eq` and `sidereon_coe2mee` refuse it with `anomaly` and the cause `inconsistent_elements`. `sidereon_rv2coe` returns an infinite `a` only for an orbital energy of exactly zero. 4.6.0 returned it for every energy within `1e-10` km^2/s^2 of zero, so `sidereon_relative_mean_motion_from_state` now accepts the ellipses among these states.
- The equinoctial conversions (`sidereon_rv2eq`, `sidereon_eq2rv`, `sidereon_rv2mee`, `sidereon_mee2rv`, `sidereon_coe2eq`, `sidereon_eq2coe`, `sidereon_coe2mee`, `sidereon_mee2coe`) return the double nearest to the exact result for every element and component. Realistic angles change by up to `6e-10` rad, eccentricity components by up to `3e-10`, inclination components by up to `7e-9`, and positions and velocities by up to `2e-10` relative. `sidereon_eq2coe` derives `arglat` and `truelon` of circular orbits from the true longitude, and `lambda` of a hyperbolic orbit from `sidereon_rv2eq` and `sidereon_coe2eq` is now `atan2(h, k)` plus the hyperbolic mean anomaly, which changes it by one or two turns where `argp + raan` (retrograde: `argp - raan`) is outside `(-pi, pi]`. All eight conversions refuse the singular inclination with `retrograde_pole` only within `1e-10` rad of it, where 4.6.0 refused it within `1e-8` rad.
- `sidereon_iod_gibbs`, `sidereon_iod_hgibbs` and `sidereon_iod_gauss_angles` return the double nearest to the exact value of the published equations for the given inputs, with the gravitational parameter exactly the decimal `398600.4415` km^3/s^2. On arcs of 20 seconds to 50 minutes between Earth orbits of 6,600 to 50,000 km, velocities change in the median by `6e-14` relative for `sidereon_iod_gibbs`, `8e-15` for `sidereon_iod_hgibbs` and `3e-11` for `sidereon_iod_gauss_angles`, and positions of `sidereon_iod_gauss_angles` by `3e-13`; short arcs change more. The 5 degree limit of the coplanarity angle and the limit of the line-of-sight determinant are decided on exact values, so an input within rounding of a limit can change between accepted and refused. `sidereon_iod_gauss_angles` now accepts orbits beyond the geostationary altitude and epochs in any order. `sidereon_iod_gibbs` refuses collinear pairs on the same side and positions that no conic section joins (`orbit_not_possible`).
- `sidereon_lambert_battin` returns the exact solution: every velocity component is the exact value for the given doubles, rounded once, for all revolution counts, both energy branches, both directions and 180-degree transfers. The gravitational parameter is exactly the decimal `398600.4415` km^3/s^2. On random transfers between radii of 6,600 and 45,000 km, velocities change by up to 4 % without revolutions (by `2e-5` relative in the median) and by up to `3e-8` relative with one to five. Fast hyperbolic transfers, which 4.6.0 could get entirely wrong, change by more. Next to the least time for a revolution count, some transfers that were refused are now solved, and some that do not exist are now refused. A finite `v1_km_s` is checked only for a 180-degree transfer, the only one that uses it.
- The two-body conversions, initial orbit determination and `sidereon_lambert_battin` refuse inputs far beyond any orbit with their existing errors, for example lengths outside `[1e-9, 1e15]` km or angles above `1e9` rad, and position and velocity on one line. Components below `1e-20` of their vector count as zero. The documentation of each call gives its range.
- The two-body conversions and initial orbit determination accept some inputs that 4.6.0 refused:
  - `sidereon_rv2coe`, `sidereon_rv2eq`, `sidereon_rv2mee` and `sidereon_relative_mean_motion_from_state` accept positions from `1e-9` km, where 4.6.0 refused those below `1e-8` km, and every angular momentum of vectors that are not on one line, where it refused those below `1e-8` km^2/s.
  - `sidereon_rv2eq` and `sidereon_rv2mee` accept states for which 4.6.0 lost the semi-major axis or `raan` on the way and returned `non_finite`. `sidereon_rv2eq` accepts open orbits next to the asymptote.
  - `sidereon_coe2mee` no longer reads `a`. `sidereon_propagate_kepler` accepts circular and equatorial element sets of `SIDEREON_ORBIT_TYPE_ELLIPTICAL_INCLINED` and circular ones of `SIDEREON_ORBIT_TYPE_ELLIPTICAL_EQUATORIAL`. 4.6.0 refused an eccentricity below `1e-10` for both types, and an equatorial inclination for the first, with `inconsistent_elements`.
  - `sidereon_iod_gibbs`, `sidereon_iod_hgibbs` and `sidereon_iod_gauss_angles` treat directions as collinear below `1e-15` rad, where 4.6.0 refused a cross product shorter than `1e-10` km^2. `sidereon_iod_gauss_angles` refuses a line-of-sight determinant below `1e-11` of the largest cross product, where 4.6.0 refused one below `1e-10`. It accepts positions closer than `1e-10` km to the center of the Earth and epochs whose two Julian date parts largely cancel.
- The two-body conversions refuse some inputs that 4.6.0 accepted:
  - `sidereon_coe2rv` and `sidereon_coe2mee` refuse a negative eccentricity. `sidereon_coe2eq` refused it already, and now does for circular orbit types too.
  - `sidereon_coe2eq` and `sidereon_coe2mee` refuse an inclination that does not fit the orbit type or lies outside `[0, pi]`, and `sidereon_propagate_kepler` one that lies `1e-10` rad or more outside `[0, pi]`. `sidereon_coe2eq` refuses a semi-major axis whose sign does not fit the eccentricity.
  - `sidereon_coe2mee` and `sidereon_mee2coe` refuse open orbits at or beyond the asymptote, where `1 + e cos(nu) <= 0`. `sidereon_coe2rv` and `sidereon_mee2rv` refuse them, and with them orbits short of it with `1 + e cos(nu)` below `5e-31`, which are parabolas within `1e-15` rad of the asymptote. 4.6.0 returned NaN for these.
- `sidereon_sgp4_fit_tle*` starts from the new equinoctial conversion, and the precise-orbit fits (`sidereon_fit_*`) without an initial state from the new Herrick-Gibbs estimate, so their results can change in the last digits.
- Orbit and orbit-parameter fits refuse estimator options out of range, such as a `position_scale_m` of zero in `SidereonNormalizedQrOptions`, with the message `Cartesian batch fit options` instead of `Cartesian batch fit parameters or measurements`. The status is unchanged.
- Pass searches with a positive time tolerance no longer refuse some searches of more than a million steps whose step is not a whole number of seconds, such as `0.7` s over 9 days.
- `sidereon_tle_find_passes` refuses a search of more than `1e8` sampling steps with `SIDEREON_STATUS_INVALID_ARGUMENT`. In `sidereon_satellite_constellation_passes` a satellite with such a search contributes no passes. 4.6.0 overflowed or ran without end for such windows and steps.
- Trust-region solves, such as `sidereon_solve_data_problem` and `sidereon_solve_data_problem_drop_one`, that end because a cost, the gradient, a sum of squared parameters or another number inside a step is beyond the range of binary64 name that number in the error message and in the engine error, in place of texts such as `non-finite Netlib operand`. The status is unchanged. Residuals or parameters above about `1e154` have squares beyond that range, higher powers inside a step can leave it earlier, and such a solve can be refused although its minimum is in range.

### Fixed

- Nominal GNSS yaw, GNSS attitude turn timing, and eclipse-season geometry return defined finite values even when intermediate vector norms or products overflow or underflow. Beta angles of ordinary orbits change in the last bits, and yaw and body axes inside turns move by up to `3e-14`.
- `sidereon_satellite_metadata_parse` rejects trailing non-space text on `%ENDSNX` footers and indexes identifier uniqueness and validity intervals in O(N log N) time.
- `sidereon_broadcast_record_fit_accuracy` validates only the sampling options (`fit_interval_s`, `sample_step_s`) rather than unread solver options, normalizes `-0.0` reference times to `+0.0`, and preserves finite radial/transverse URE components at large position differences.
- RAIM returns an error when a normalized residual, state correction, covariance or test statistic of the result is not finite. A statistic that overflows during the fault search is a detected fault, so an outlier whose square is above the binary64 range is still excluded, as in 4.6.0. It recovers finite weighted sums across intermediate overflow/subnormals, and uses Temme's uniform asymptotic expansion in chi-square inverse evaluations at large degrees of freedom (`dof >= 20,000,000`); `sidereon_pseudorange_variance` recovers finite `ElevationCn0` variances when `10^(-cn0/10)` alone underflows. With that model, `sidereon_pseudorange_variance`, `sidereon_sigmas` and `sidereon_weight_vector` can change by one ULP for ordinary inputs.
- Conjunction `sidereon_collision_probability` recovers small transverse spreads under high-aspect covariances and evaluates normalized polar grids at large scales; eclipse-season umbra bracketing avoids collapsing to the deepest instant under coarse tolerances; SP3 and broadcast satellite-event detectors order tied records deterministically; and exact SP3 validation accepts nonnegative decimal seconds with an omitted leading zero.
- Earth-orientation lookups within half an ULP of `60.0` s before a positive leap second in UTC or GLONASST resolve to `23:59:60.0` instead of jumping to the next midnight.
- Terrain-store builders and verifiers (`sidereon_mmap_terrain_from_*`, `sidereon_mmap_terrain_verify`, `sidereon_dted_*_to_mmap_store`, `sidereon_write_dted_*_to_mmap_store`) clear prior thread-local terrain-store and engine error slots at entry, and batch observable prediction calls (`sidereon_sp3_observables_batch`, `sidereon_broadcast_observables_batch`) clear prior observable error state, reject overlapping output buffers, and record per-row errors retrievable via `sidereon_observable_row_errors_snapshot`.
- `sidereon_spk_state` and `sidereon_spk_state_in_frame` on SPK Type 21 segments return the correctly rounded finite state when binary64 intermediates overflow, leaving every bit unchanged wherever a finite state was previously returned.
- `sidereon_solid_earth_tide` returns `SIDEREON_STATUS_INVALID_ARGUMENT` when a Sun or Moon position close to the geocenter gives a displacement beyond the binary64 range, instead of `SIDEREON_STATUS_OK` with NaN.
- DTED lookups return a terrain tile error when a tile file or directory cannot be examined, for example without search permission, instead of the sea-level height of a missing tile. Where several tiles of a terrain store build are damaged, the error can name another tile than in 4.6.0, because all headers are checked first.
- Geoid lookups in radians or degrees (`sidereon_geoid_grid_undulation_rad`, `sidereon_geoid_grid_undulation_deg`, their batch forms and the calls that use them) reduce a longitude of `2^55` rad (about `3.6e16`) or more in magnitude as the exact value of the number given. 4.6.0 read an unrelated meridian there, and a regional grid refused longitudes above about `3e306` rad. Smaller longitudes and `sidereon_geoid_grid_undulation_proj_rad` keep their bits.
- `sidereon_crinex_encode` and `sidereon_data_newest_published_product_json` no longer fail with `SIDEREON_STATUS_PANIC` on text with characters of more than one byte.
- `sidereon_atmosphere_nrlmsise00` now evaluates NRLMSISE-00 in 3-hour Ap-history mode when `has_ap_array` is true instead of ignoring `ap_array` and using daily scalar `ap`.
- `sidereon_sp3_orbit_events` returns `SIDEREON_STATUS_INVALID_ARGUMENT` with `SIDEREON_ENGINE_ERROR_FAMILY_SATELLITE_EVENTS` (`gap_fit_options`, with the refusal of the orbit fit as its `cause`) when no samples can be fitted with the options in `gap_fit.fit`, with or without a gap in the series. Before, every gap was listed as `SIDEREON_UNTESTED_REASON_FIT_FAILED` and a maneuver in it stayed unseen. A fit that fails on the samples of one gap is still listed for that gap.
- Orbit fits, orbit-parameter fits and gap fits with `permissive_ut1` (`permissive` for the parameter fits) set run with the built-in Earth orientation when the force model needs one (`SIDEREON_PROPAGATION_FORCE_MODEL_EARTH_PHASE_B`, solid-Earth tide, pole tide or spherical harmonics) and the call gives no provider. Before, the built-in provider stayed strict: the fits were refused with `ut1_validity_mismatch`, and a gap fit, which is permissive by default, left every gap as `SIDEREON_UNTESTED_REASON_FIT_FAILED`. Strict calls, calls without a UT1 policy and calls with a provider are unchanged; a provider whose policy differs from the call is still refused.
- A refused call writes every output it was given, also when an input or another output is NULL: a handle is NULL, a number zero, a flag false and an enumeration its first value. A status inside an output never says success: the rows of batch calls hold an error status, and a solve, test or lookup status holds a value for a result that is not there. Before, many functions checked an argument first and left handles and values as the caller had them, among them `sidereon_solve_static_position_*` with a NULL ephemeris, `sidereon_exact_cache_publish` and `sidereon_ppp_raim_global_test`. The static solves then also set `out_error` to `SIDEREON_STATIC_POSITION_ERROR_KIND_INVALID_INPUT`. Code that passes a value it still needs as an output and ignores the status now finds it cleared. The arrays of `sidereon_inertial_simulate_increments` and `sidereon_inertial_simulate_trajectory` are left unchanged. Do not let an output overlap an input or another output unless the comment of the function allows it; the outputs of such a call are unspecified when it is refused.
- **ARAIM could use a set of satellites that gives no position.** When the satellites that remain without one fault mode all lie on one cone, for example at one elevation, they do not determine a position. Rounding decided whether `sidereon_araim`, `sidereon_araim_with_algorithm` and `sidereon_araim_detailed` noticed this. With seven satellites, six of them at the same elevation, they returned a horizontal level of 18.4 m and a vertical level of 27.5 m as available, although no level exists. The result is now unavailable with infinite levels. A fault mode is monitorable when the line-of-sight components of the remaining satellites, taken per receiver clock, differ from their mean by more than `2^-46` (root sum of squares) along every direction. Levels for satellites close to one cone were too small as well.
- `sidereon_locate_source` and `sidereon_locate_source_with` refuse a solution whose cost, optimality, condition number or GDOP is beyond the range of binary64 with `SIDEREON_STATUS_INVALID_ARGUMENT` (`invalid_input`).
- `sidereon_sidereal_periodicity_strength` takes memory only for the phase bins that hold samples. 4.6.0 allocated every bin of a period, so a very long period ended the process. Where a sum, median, spread or residual of samples near the largest binary64 value is beyond the range of binary64, the whole score is computed with 53 bits and an unbounded exponent range; 4.6.0 could return NaN, a wrong score or an error there. All other scores are unchanged.
- `sidereon_sidereal_filter` refuses a period of more than `2^32` sample intervals, or one for whose phase bins the system refuses memory, with `SIDEREON_STATUS_INVALID_ARGUMENT` (`invalid_input` for `period`), where 4.6.0 ended the process. Where the system grants more memory than it can provide, a long period below that limit can still end the process. The mean of samples whose sum is beyond the range of binary64 is the exact mean rounded once. `SIDEREON_SIDEREAL_TEMPLATE_METHOD_ROBUST_MAD` rejects outliers, and `SIDEREON_SIDEREAL_TEMPLATE_METHOD_EWMA` forms its template, also where a difference of two samples is beyond that range. A series with a filtered sample beyond it is refused. 4.6.0 returned infinite, NaN or, with `ROBUST_MAD`, wrong finite values in such cases.
- `sidereon_mad_spread` gives the spread of samples of about `1e307` and more also where a sum or a deviation is beyond the range of binary64, and refuses a spread that is itself beyond it with `SIDEREON_STATUS_INVALID_ARGUMENT`. 4.6.0 could return infinity in these cases. `sidereon_ewma_update` and `sidereon_ewma_update_power_of_two` give the exact update rounded once where the difference of their arguments is beyond the range, where 4.6.0 returned an infinite or NaN value.
- `sidereon_sbas_iono_grid_from_igps` grids accept longitudes of many turns, reduced in one step. 4.6.0 took off one turn at a time, and calls that use the grid did not return for a grid point at a longitude such as `1e160` degrees. `sidereon_sbas_iono_grid_slant_delay_m` and `sidereon_sbas_store_iono_slant_delay_m` report no delay (`out_present` false) where it is beyond the range of binary64, where 4.6.0 gave an infinite one. A delay within that range is returned also where a squared frequency ratio or a sum is beyond it, such as a zero delay at `4e-148` Hz, where 4.6.0 gave a NaN or infinite delay.

## [4.6.0] - 2026-12-19

### Added

- Add IGS satellite metadata SINEX parsing and dated identity queries (`SidereonSvn`, `SidereonMetadataEpoch`, `SidereonMetadataValidity`, `SidereonSatelliteMetadata`, `SidereonSatelliteIdentityList`, `sidereon_svn_*`, `sidereon_metadata_epoch_*`, `sidereon_metadata_validity_contains`, `sidereon_satellite_metadata_*`, `sidereon_satellite_identity_list_*`), plus dated constellation catalog builders and overlays (`SidereonDatedCatalog`, `sidereon_constellation_from_sat_metadata_at`, `sidereon_constellation_merge_sat_metadata_at`, `sidereon_dated_catalog_*`) with `SIDEREON_ENGINE_ERROR_FAMILY_SAT_METADATA`.
- Add GPS LNAV and CNAV broadcast ephemeris fitting, accuracy evaluation, and broadcast field quantization (`SIDEREON_GPS_CNAV_A_REF_M`, `SIDEREON_GPS_CNAV_OMEGA_DOT_REF_SEMICIRCLES_S`, `SidereonBroadcastFitMessage`, `SidereonBroadcastFitOptions`, `SidereonBroadcastFit`, `sidereon_broadcast_fit_*`, `sidereon_fit_broadcast_ephemeris`, `sidereon_broadcast_record_fit_accuracy`, `sidereon_quantize_broadcast_record`) with `SIDEREON_ENGINE_ERROR_FAMILY_BROADCAST_FIT` and `SIDEREON_ENGINE_ERROR_FAMILY_BROADCAST_QUANTIZE`.
- Add eclipse seasons, shadow passes, season geometry, GNSS yaw-turn limits and seasons, and serial/parallel constellation sweeps (`SidereonSeasonOptions`, `SidereonSeasonGeometry`, `SidereonEclipseSeasons`, `SidereonGnssTurnLimits`, `SidereonGnssTurnSeasons`, `SidereonConstellationSeasons`, `sidereon_season_options_default`, `sidereon_eclipse_season_*`, `sidereon_eclipse_seasons*`, `sidereon_gnss_turn_seasons_*`, `sidereon_constellation_seasons_*`) with `SIDEREON_ENGINE_ERROR_FAMILY_ECLIPSE_SEASON`.
- Add prediction quality assessment and inter-prediction continuity over receiver grids (`SidereonPredictionSpan`, `SidereonReceiverGrid`, `SidereonSatelliteSelection`, `SidereonPredictionQualityOptions`, `SidereonPredictionQualityReport`, `SidereonPredictionContinuityReport`, `sidereon_prediction_span_*`, `sidereon_receiver_grid_*`, `sidereon_satellite_selection_default`, `sidereon_prediction_quality_*`, `sidereon_prediction_continuity_report_*`) with `SIDEREON_ENGINE_ERROR_FAMILY_PREDICTION_QUALITY`.
- Add satellite maneuver, clock-jump, and broadcast-outage event detection, event-free fit arcs, report combination, and post-event broadcast state recovery (`SidereonSp3OrbitEventOptions`, `SidereonGapFitOptions`, `SidereonClockJumpOptions`, `SidereonBroadcastEventOptions`, `SidereonSatelliteEventReport`, `SidereonSatelliteTimeline`, `SidereonSatelliteEvent`, `SidereonPostEventSeed`, `sidereon_sp3_orbit_events`, `sidereon_sp3_clock_events`, `sidereon_clock_series_jumps`, `sidereon_broadcast_events`, `sidereon_satellite_event_report_*`, `sidereon_satellite_timeline_*`, `sidereon_satellite_event_*`, `sidereon_post_event_broadcast_seed`, `sidereon_post_event_seed_history_s_at`) with `SIDEREON_ENGINE_ERROR_FAMILY_SATELLITE_EVENTS`.
- Add polymorphic ephemeris-source descriptors (`SidereonEphemerisSourceRef`, `sidereon_ephemeris_source_ref_*`) and optional-clock queries (`sidereon_ephemeris_source_position_optional_clock_selected_at_j2000_s` and `sidereon_*_position_optional_clock_selected_at_j2000_s`) across SP3, broadcast, precise interpolant, memory-mapped artifact, SBAS-corrected, and SSR-corrected sources.
- Add `sidereon_geometry_quality_classify` and `SidereonGeometryQualityThresholds`, `SidereonSbasIonoGrid` with epoch-preserving `SidereonSbasIgpV2` grid IGP accessors (`sidereon_sbas_store_iono_grid`, `sidereon_sbas_iono_grid_*`), `SidereonSppInputsV3`, `sidereon_solve_spp_v3`, and `sidereon_{fde,robust_fde}_solve_{spp_v2,broadcast_v2,with_source}` carrying BeiDou Klobuchar, Galileo NeQuick-G, SBAS ionospheric grid, and GLONASS channel inputs.
- Add polymorphic PPP auto-init float/fixed (`sidereon_solve_ppp_auto_init_{float,fixed}_with_source{,_and_strategy}`), polymorphic RINEX OBS SPP assembly/solve (`sidereon_{spp_inputs,solve_spp}_from_rinex_obs_with_source{,_and_models,_v2}`), and arc-level wide-lane fixed RTK (`SidereonRtkWideLaneFixedArcConfig`, `SidereonRtkWideLaneFixedArcSolution`, `sidereon_rtk_wide_lane_fixed_arc_*`, `sidereon_solve_wide_lane_fixed_rtk_arc{,_v2}`) supporting both `Static` and `Sequential` branches.
- Add Galileo HAS MT1 codec (including `SIDEREON_HAS_*_INVALID`, `SIDEREON_HAS_CLOCK_DO_NOT_USE`, and `sidereon_has_mt1_context_mask_system_{satellites,signals,cell_mask}`) and SSR store ingestion (`SidereonHasMt1Message`, `SidereonHasMt1Context`, `SidereonHasIngestionReport`, `sidereon_has_*`, `sidereon_ssr_store_ingest_has_mt1{,_with_report}`) with `SIDEREON_ENGINE_ERROR_FAMILY_HAS`, geocentric NEU frame helpers (`sidereon_frame_geocentric_{up,east,neu_basis}`), standalone integrity math helpers (`sidereon_integrity_*`) with `SIDEREON_ENGINE_ERROR_FAMILY_INTEGRITY`, named kernel tolerances (`SIDEREON_TOLERANCE_*`, `SidereonTolerances`, `sidereon_tolerances`), and the remaining `orbit_determination` validity, initial-state, multi-satellite, and oriented state-sample fitting entry points (`SidereonPreciseEphemerisStateSample`, `SidereonOrientedPreciseEphemerisStateSample`, `sidereon_fit_*`).

### Changed

- Depend on the published `sidereon` and `sidereon-core` 4.6.0 releases and `trust-region-least-squares` 0.13.1.
- The scenario determinism fingerprint from `sidereon_scenario_simulation_summary` and the JSON bytes from `sidereon_scenario_simulation_json` include the engine version. Both change with 4.6.0 even for identical scenario inputs.
- The default NTRIP `User-Agent` product also contains the engine version and is now `sidereon/4.6.0`.

## [4.5.1] - 2026-12-18

### Changed

- Depend on the published `sidereon` and `sidereon-core` 4.5.1 releases and `trust-region-least-squares` 0.13.1.
- The scenario determinism fingerprint from `sidereon_scenario_simulation_summary` and the JSON bytes from `sidereon_scenario_simulation_json` include the engine version. Both change with 4.5.1 even for identical scenario inputs.

### Fixed

- On Windows builds (both MSVC and GNU), runtime integer powers in the engine now evaluate by repeated multiplication instead of calling the C library's `pow`. Previously, that could shift zonal gravity accelerations and orbit fits that use zonal gravity by one or two units in the last place per term, and could change the last bits of robust-loss fits. Numerical outputs on Linux and macOS are unchanged.

## [4.5.0] - 2026-12-18

### Added

- Add ephemeris query time-scale accessors (`sidereon_broadcast_query_time_scale`, `sidereon_sp3_source_query_time_scale`, `sidereon_precise_interpolant_query_time_scale`, `sidereon_precise_artifact_source_query_time_scale`, `sidereon_sbas_query_time_scale`, `sidereon_ssr_query_time_scale`). Follows core `EphemerisSource::query_time_scale`.
- Add RINEX SPP receive time-scale accessors (`sidereon_broadcast_rinex_spp_receive_time_scale`, `sidereon_sp3_rinex_spp_receive_time_scale`) and map `undefined_receive_time` (`epoch_index`, `observation_scale`, `target_scale`) in `SIDEREON_ENGINE_ERROR_FAMILY_RINEX_SPP` with `SIDEREON_STATUS_INVALID_ARGUMENT`. Follows core `RinexSppAssemblySource::rinex_spp_receive_time_scale` and `RinexSppError::UndefinedReceiveTime`.
- Add GNSS attitude batch evaluation and geometric turn-window caching: `SidereonGnssAttitudeProvider` (`sidereon_gnss_attitude_provider_{new,law,clear_cache,attitude,evaluation,attitude_batch,evaluation_batch,free}`), `sidereon_gnss_attitude_batch`, `sidereon_gnss_attitude_batch_with_turn_timing`, and `sidereon_orekit_gnss_attitude_provider_attitude_batch`. Follows core `astro::attitude::gnss::GnssAttitudeProvider`, `gnss_attitude_batch`, `gnss_attitude_batch_with_turn_timing`, and `OrekitGnssAttitudeProvider::attitude_batch`.
- Add state-only orbit-fit estimator and solver selection: `SidereonOrbitFitEstimator` (`AUTO`, `NORMALIZED_QR`, `TRUST_REGION`, `sidereon_orbit_fit_estimator_default`), `SidereonTrustRegionSolve` (`NALGEBRA_LU`, `OWNED_GAUSSIAN_FIRST_TIE`, `sidereon_trust_region_solve_default`), `SidereonOrbitFitOptionsV2` (`sidereon_orbit_fit_options_v2_init`, `sidereon_orbit_fit_options_v2_trust_region`), and five V2 entry points (`sidereon_fit_sp3_precise_orbit_v2`, `sidereon_fit_sp3_ecef_precise_orbit_v2`, `sidereon_fit_sp3_ecef_precise_orbits_v2`, `sidereon_fit_all_sp3_ecef_precise_orbits_v2`, `sidereon_fit_precise_ephemeris_sample_orbit_v2`). Follows core `OrbitFitEstimator`, `OrbitFitOptions::estimator`, and `OrbitFitOptions::trust_region`.
- Add split-epoch satellite velocity queries (`sidereon_broadcast_velocity_selected_at_epoch_query`, `sidereon_sp3_velocity_selected_at_epoch_query`, `sidereon_precise_interpolant_velocity_selected_at_epoch_query`, `sidereon_precise_ephemeris_samples_velocity_selected_at_epoch_query`, `sidereon_precise_artifact_source_velocity_selected_at_epoch_query`, `sidereon_sbas_velocity_selected_at_epoch_query`, `sidereon_ssr_velocity_selected_at_epoch_query`, and `sidereon_broadcast_record_velocity_at_epoch_queries`). Follows core `ObservableEphemerisSource::velocity_selected_at_epoch_query` and `IssueAwareBroadcast::record_velocity_at_epoch_query`.

### Changed

- Depend on the published `sidereon` and `sidereon-core` 4.5.0 releases and `trust-region-least-squares` 0.13.0.
- The scenario determinism fingerprint from `sidereon_scenario_simulation_summary` and the JSON bytes from `sidereon_scenario_simulation_json` include the engine version. Both change with 4.5.0 even for identical scenario inputs.
- `sidereon_precise_ephemeris_samples_from_samples`, `sidereon_precise_ephemeris_interpolant_from_samples`, their `_with_accuracy` and `_with_gap_threshold_factor` variants, and `sidereon_fit_precise_ephemeris_sample_orbit` and `sidereon_fit_precise_ephemeris_sample_orbit_with_context` split each `SidereonPreciseEphemerisSample` and `SidereonPreciseEphemerisAccuracySample` epoch at the civil midnight that opens its day, with the double nearest to the exact fraction of the day, instead of at J2000 noon. The epoch is still the exact value of its double, as a query epoch is. A sample's node moves by a few picoseconds at most, so positions, clocks, ranges and orbit fits from these functions can change in the last bits.
- Default single-point solves (`sidereon_solve_spp*`, `sidereon_solve_broadcast*`, `sidereon_solve_spp_from_rinex_obs*`, `sidereon_solve_spp_batch*`, `sidereon_fde_spp*`, and dependent PPP auto-init, `sidereon_validate_receiver_solution`, and loose GNSS/INS `sidereon_fusion_filter_update_loose*` solves) use RTKLIB demo5 `pntpos` `estpos` iteration with `satposs` placement for broadcast ephemeris, RTKLIB `valsol` single-clock GDOP checking (rejecting 0 or > 30), and DOP computed from pre-final-update lines of sight. Robust solves start from the `estpos` fix, and the trust-region stage follows SciPy 1.18.0 on netlib without contraction. `sidereon_validate_receiver_solution` applies recovered RMS and radius values to its plausibility limits. Follows core 4.5.0 SPP and FDE changes.
- `sidereon_raim_for_solution` under `SIDEREON_RAIM_WEIGHTS_MODE_SOLUTION` matches the last pre-update residuals by satellite ID, whitens them with the current variances, and uses RTKLIB `valsol`'s reverse-order dot product for default single-point solutions. Follows core `raim_for_solution`.
- `sidereon_solve_spp_with_doppler_velocity*` evaluates RTKLIB demo5 `estvel` at the SPP position and queries satellite velocity at the split transmission epoch across broadcast, SP3, SBAS, SSR, and scenario sources; dependent loose GNSS/INS filter updates (`sidereon_fusion_filter_update_loose*`) inherit the updated positions, velocities, and covariances. Follows core `solve_with_doppler_velocity`.
- RINEX SPP assembly (`sidereon_spp_inputs_from_rinex_obs*`, `sidereon_solve_spp_from_rinex_obs*`, and code modes of `sidereon_solve_static_reference_station_rinex`) converts observation epochs from their declared time scale into GPS time for broadcast ephemerides and ionosphere/troposphere arguments, and into the product's declared time scale for SP3 and precise interpolants. `sidereon_spp_inputs_from_rtcm_msm` filters observations by `satellites` before skipping empty epochs and checking Galileo NeQuick-G coefficients. Follows core RINEX and RTCM MSM assembly changes.
- `sidereon_gnss_attitude` and `sidereon_gnss_attitude_with_turn_timing` avoid solving the preceding half orbit once the requested epoch is more than 1800 s past the current half-orbit start, returning a defined nominal attitude where 4.4.0 returned `TrajectoryUnavailable` when the preceding half orbit lies outside trajectory coverage. Follows core geometric GNSS attitude changes.
- State-only precise orbit fits (`sidereon_fit_*`) default to Orekit 13.1.10 normalized Gauss–Newton QR with Dormand–Prince 8(5,3) and automatic fallback to trust region. Normalized QR fits use each sample's TDB for frame and force queries, buffer Dormand–Prince 8(5,3) measurement passes by one second when data allow, and report the first sample's stored TDB epoch. Follows core `OrbitFitOptions` and normalized QR changes.
- `sidereon_tca_finder_options_default` sets both step and tolerance to zero, selecting Skyfield 1.54 TEME range minima (excluding one-sided boundary minima) across `sidereon_find_tca_candidates*`, `sidereon_find_tca_conjunctions*`, and `sidereon_screen_tca_*`. `sidereon_catalog_screening_options_default` selects `SIDEREON_PC_METHOD_ALFANO2005`. `sidereon_encounter_frame`, `sidereon_encounter_plane_covariance`, and `sidereon_collision_probability` follow Orekit 13.1.10 `DefaultEncounterLOF` and Hipparchus 4.0.3 projection, eigensolver, and `Alfano2005` quadrature, including conditional-Gaussian fallback for `SIDEREON_PC_METHOD_FOSTER_NUMERICAL`, edge resolution at the `SIDEREON_PC_METHOD_ALFANO2005` order cap, and zero-extent encounter-plane covariance handling. Follows core TCA, encounter, and collision-probability changes.
- `sidereon_locate_source`, `sidereon_locate_source_with`, `sidereon_closed_form_initial_guess`, and `sidereon_chan_ho_initial_guess` score seeds relative to the sensor bounding-box midpoint, retain the quadratic term and relative ToA timestamps for large layouts, apply column-scaled rank tests and overflow recovery in `sidereon_source_dop` and `sidereon_source_crlb`, reconcile near-cancelling TDOA differences, and follow SciPy 1.18.0 `least_squares` with Jacobian scaling and netlib without contraction. Follows core source-localization changes.
- Single-epoch `sidereon_solve_static_position_broadcast*` without custom weights or robust reweighting applies the `estpos` GDOP check and covariance. Multi-epoch `sidereon_solve_static_position_*` and code modes of `sidereon_solve_static_reference_station_rinex` use SciPy's dense trust-region reflective solver without contraction and take GDOP from the SVD of the unweighted design. `sidereon_dgnss_position_solve` and code modes of `sidereon_solve_static_reference_station_rinex` place base codes with RTKLIB `satposs`'s two-step `timeadd` (omitting base codes whose placement leaves signed 64-bit whole seconds), and multi-epoch code mode places rover satellites from raw rover codes while respecting the rover's `pseudorange_code` for group-delay removal. Carrier mode of `sidereon_solve_static_reference_station_rinex` reports geodetic latitude and longitude directly from Skyfield 1.54 `wgs84.geographic_position_of`, rotates carrier covariance into ENU via RTKLIB demo5 `covenu`, and evaluates per-epoch code, phase, and combined residual RMS (and multi-epoch code-DGNSS RMS diagnostics) with pairwise summation. Follows core static-positioning, DGNSS, and reference-station changes.
- `sidereon_sbas_protection_levels` evaluates weighted least-squares gain, ENU projection, covariance, and horizontal eigendecomposition on netlib DGESV/DGEMM/DSYEVD. Follows core `sbas_protection_levels`.
- `sidereon_smooth_code*` and `sidereon_smooth_iono_free_code*` evaluate each Hatch update in Orekit 13.1.10 `HatchFilter` order with a single combined division. Follows core `smooth_code` and `smooth_iono_free_code`.
- Newly written version 3 mapped stores for GPS-labelled SP3 products with default interpolation use time-scale tag 12; earlier stores remain readable. Beside a satellite outage under a non-default gap threshold factor, SP3 and precise interpolants fall back to an adjacent complete eleven-node run within one nominal spacing, updating `sidereon_sp3_check_continuity`, merge continuity verdicts, and `sidereon_*_ephemeris_variance*`. Follows core SP3 store and outage-selection changes.
- `sidereon_ionex_slant_delay*` serves finite delays on carriers below `1.2e-145` Hz using unbounded-exponent frequency scaling, and `sidereon_klobuchar*` rejects carrier-scaled delays that overflow binary64 as `InvalidInput`. Follows core IONEX and Klobuchar changes.
- `sidereon_timescales_from_scale*`, `sidereon_timescales_from_utc*`, bias queries, RINEX clock lookups, `sidereon_iau2006_rotation_from_utc`, and `sidereon_iers2010_earth_orientation_provider_*` apply shifted 02:59 GLONASST leap-second rules, custom leap-table boundaries, polar-motion sample validation before epoch-order checks, and overflow-safe DUT1/polar-motion interpolation; `sidereon_frame_geodetic_from_ecef_proj` returns `+0.0` longitude for `y = -0.0` with `x >= 0`. Follows core time-scale, Earth-orientation, and geodetic changes.
- `sidereon_sp3_geometry_visible` returns an invalid-input error for a non-finite reception epoch even when the satellite selection is empty or fully filtered. `sidereon_carrier_phase_meters`, carrier and ionosphere-free combinations (`sidereon_carrier_*`, `sidereon_combination_*`), cycle-slip detection (`sidereon_detect_cycle_slips*`), Hatch smoothers (`sidereon_smooth_code*`, `sidereon_smooth_iono_free_code*`), and `sidereon_pseudorange_variance` retain finite representable outputs (or report an invalid observation when out of binary64 range) across intermediate overflow or underflow. `sidereon_weight_vector` omits a satellite when the reciprocal of its finite variance overflows, while `sidereon_sigmas` retains representable entries at tiny nonzero elevations and near the subnormal floor. `sidereon_frame_teme_to_gcrs` retains representable velocities across astronomical-unit conversion overflow, and `sidereon_frame_catalog_transform*` and `sidereon_frame_catalog_propagate_position` follow the updated terrestrial epoch update and `HelmertTransform` overflow handling. Follows core visibility, carrier-combination, weighting, and frame overflow changes.

### Fixed

- Samples copied out of a parsed product with `sidereon_sp3_precise_ephemeris_samples` land on the product's nodes when each epoch's double holds the second its record states, as it holds every whole second, so the constructors above rebuild the product's positions, clocks and predicted ranges bit for bit. In 4.4.0 the noon split left these epochs a few picoseconds off the nodes. A query at the exact epoch of a sample whose preceding sample has no clock now returns that sample's clock.
- `sidereon_spp_inputs_from_rtcm_msm` applies `RinexSppOptions.satellites` filtering before skipping empty epochs and checking Galileo NeQuick-G coefficients. Follows core `spp_inputs_from_rtcm_msm`.
- Normalized QR orbit fits accept frame and space-weather tables bounded to the observed arc, recover finite covariance on full-rank short arcs with positive redundancy, and report the first sample's stored TDB epoch. Follows core normalized QR fixes.
- `sidereon_encounter_frame`, `sidereon_collision_probability`, multi-epoch `sidereon_solve_static_position_*`, and `sidereon_locate_source*` apply power-of-two scaling to recover finite results when intermediate products overflow binary64. Follows core overflow-scaling fixes.

## [4.4.0] - 2026-12-14

### Added

- Add RTKLIB static and kinematic relative positioning: the `SidereonRtklibRelpos` handle (`sidereon_rtklib_relpos_{new,update,solution,state,covariance,valid_satellite,free}`), `SidereonRelposOptions` with `sidereon_relpos_options_default`, `SidereonRelposEpoch`, `SidereonRelposObservation`, `SidereonRelposRoverFix`, `SidereonRelposSolution`, the `SidereonRelpos{Mode,AmbiguityMode,GlonassAmbiguityMode,Receiver,Status}` codes, `SIDEREON_RTKLIB_MAXSAT`, and `SIDEREON_ENGINE_ERROR_FAMILY_RELPOS`. Follows core `rtk_filter::RtklibRelpos`.
- Add RTKLIB satellite number conversion (`sidereon_rtklib_satellite_{number,system}`).
- Add the in-place PPP measurement update `sidereon_ppp_filter_update` with `SIDEREON_ENGINE_ERROR_FAMILY_PPP_FILTER`. A singular innovation covariance returns an error and preserves the state and covariance. Follows core `precise_positioning::ppp_filter_update`.
- Add Galileo ionosphere selection (`SidereonGalileoIonosphereModel` with `GPS_KLOBUCHAR` and `NEQUICK_G`) in V2 RINEX SPP (`SidereonRinexSppOptionsV2`, `sidereon_rinex_spp_options_v2_default`, `sidereon_spp_inputs_from_rinex_obs_v2`, `sidereon_solve_spp_from_rinex_obs_v2`), RTCM MSM SPP input assembly (`sidereon_spp_inputs_from_rtcm_msm`, `SidereonRtcmSppEpochTime`), access to the retained Galileo coefficients (`sidereon_rinex_spp_inputs_galileo_nequick`), epoch solves that apply them (`sidereon_rinex_spp_inputs_solve`), and the `missing_galileo_nequick_coefficients` RINEX SPP error. MSM observations from separate reference stations stay in separate epochs. Follows core `GalileoIonosphereModel`.
- Add RTCM 1020 GLONASS broadcast record conversion (`sidereon_rtcm_glonass_ephemeris_to_broadcast_record`) with `SIDEREON_RTCM_CONVERSION_ERROR_KIND_GLONASS_{STATUS,FREQUENCY_CHANNEL,UNSIGNED,SIGN_MAGNITUDE}_OUT_OF_RANGE`. The typed errors identify invalid status, frequency, age, accuracy, orbit and clock fields. Follows core `GlonassEphemeris::to_broadcast_record`.
- Add checked RTKLIB DOP (`sidereon_try_dop_rtklib`) with typed errors in `SIDEREON_ENGINE_ERROR_FAMILY_DOP`. Rank-deficient geometry returns a singular error. Follows core `try_dop_rtklib`.
- Add detailed direct and inverse geodesics (`sidereon_geodesic_{direct,inverse}_detailed`, `SidereonGeodesic{Direct,Inverse}DetailedResult`) with auxiliary arc, reduced length and both geodesic scales. Follows core `geodesic_direct_detailed` and `geodesic_inverse_detailed`.
- Add explicit ARG2 ocean loading (`sidereon_ocean_tide_loading_arg2`) alongside the HARDISP default. Follows core `tides::ocean_tide_loading_arg2`.
- Add checked leap-second lookup (`sidereon_try_find_leap_seconds`) and two-part UTC and TAI Julian date conversion (`sidereon_utc_to_tai_jd`, `sidereon_tai_to_utc_jd`) with `SIDEREON_ENGINE_ERROR_FAMILY_TIME_COVERAGE`. Coverage limits apply to both parts of a split date. Follows core `try_find_leap_seconds`, `utc_to_tai_jd` and `tai_to_utc_jd`.
- Add automatic integration selectors `SIDEREON_PROPAGATION_INTEGRATOR_AUTOMATIC` (2) and `SIDEREON_INTEGRATION_METHOD_AUTOMATIC` (3). Follows core `IntegrationMethod::Automatic`.
- Accept trust-region least-squares problems with fewer residuals than parameters in `sidereon_solve_data_problem`. Follows core `astro::math::least_squares::solve_trf`.

### Changed

- Depend on the published `sidereon` and `sidereon-core` 4.4.0 releases and `trust-region-least-squares` 0.12.0.
- The scenario determinism fingerprint from `sidereon_scenario_simulation_summary` and the JSON bytes from `sidereon_scenario_simulation_json` include the engine version. Both change with 4.4.0 even for identical scenario inputs.
- `sidereon_integrator_options_default`, `sidereon_integrator_options_v2_default`, `sidereon_orbit_fit_options_init`, `sidereon_decay_config_init` and initialized `SidereonStatePropagationConfig` values select `SIDEREON_PROPAGATION_INTEGRATOR_AUTOMATIC`, which uses Dormand–Prince 8(5,3) for adaptive state, variational and covariance propagation and decay estimates, and the estimator default in orbit fits. `SIDEREON_PROPAGATION_INTEGRATOR_DP54` (0) and `SIDEREON_PROPAGATION_INTEGRATOR_RK4` (1) retain their methods, and `sidereon_propagate_state_with_dense_output` uses DP54. `sidereon_integrator_options_v2_default` leaves `has_method` false. Follows core `IntegratorOptions::default().method`.
- An explicit `SIDEREON_INTEGRATION_METHOD_DORMAND_PRINCE853` in `sidereon_propagate_state_with_method`, `sidereon_propagate_variational_v2` and column-scaled orbit-parameter fits integrates in SI units. Follows core explicit `IntegrationMethod::DormandPrince853`.
- Covariance transport in `sidereon_propagate_covariance` and the covariance ephemeris forms `Φ (P Φᵀ)` without averaging mirrored entries. Follows core `Covariance6::propagate_with_stm`.
- `sidereon_sun_moon_ecef` and `sidereon_sun_moon_ecef_batch` return revised Earth-fixed Sun and Moon positions. Analytic Sun and Moon positions also change third-body accelerations, eclipse fractions, solar radiation pressure, solid Earth tides and PPP wind-up and satellite antenna corrections. Follows core `sun_moon_eci` and its Earth-fixed transform.
- `sidereon_sp3_interpolate`, `sidereon_sp3_state_at_epoch_query` and SP3-backed sources use RTKLIB's eleven-node `pephpos` orbit interpolation. A complete stencil can span a gap in the product epoch axis, and default interpolation permits extrapolation up to 900 seconds at either endpoint. Product clocks are linear between adjacent records. `sidereon_sp3_state` reads the parsed record by epoch index, preserving its flags and requiring only that record. Follows core "Parsed SP3 products evaluate positions with RTKLIB's `pephpos`" and "Parsed SP3 product clocks are linear".
- `sidereon_precise_ephemeris_samples_from_samples`, `sidereon_precise_ephemeris_interpolant_from_samples` and their `_v2`, `_with_accuracy` and `_with_gap_threshold_factor` variants use the shared SP3 epoch axis and linear clocks. Samples that retain the contributing epochs and records reproduce parsed positions and clocks with the same interpolation options. An incomplete stencil can return a gap, and a missing clock at either end of the selected interval gives no clock. If the preceding sample has no clock, a query at the next sample's exact epoch can return a position without the supplied clock. A query just after that epoch can return a clock if the following sample also has one. SP3 stores use version 3, or version 6 for UTC and GLONASS. Follows core "Default precise sample constructors".
- Reopening a version 1 or 2 precise-interpolant artifact can change cubic clock values when stored nodes match an arc eligible for refitting. These arcs follow SciPy's cubic spline with contraction disabled and Reference BLAS/LAPACK 3.12.1.
- UTC and GLONASS SP3 products keep leap-second labels distinct on a continuous axis, retain the precision of split and nanosecond queries, and write version 6 stores. Earlier store versions remain readable, and version 1 and 2 stores keep cubic clock splines. Follows core "UTC SP3 products keep a leap-second label distinct", "SP3 GLO epochs place the leap at 03:00 GLO time" and "A scalar SP3 query that uniquely identifies a retained ordinary UTC or GLO epoch".
- `sidereon_sp3_source_ephemeris_variance_at_epoch_queries`, `sidereon_precise_interpolant_ephemeris_variance_at_epoch_queries` and `sidereon_precise_artifact_source_ephemeris_variance_at_epoch_queries` return RTKLIB `pephpos` orbit and clock variances, which change SPP and static measurement weights. Follows core `EphemerisSource::ephemeris_variance_m2`.
- Exporting samples from a parsed SP3 product skips a position record that carries the SP3 missing-value sentinel, together with its accuracy row, so the exported sample and accuracy counts can be lower than the product's record count. Indexed state queries still return the record. Follows core 4.4.0.
- `sidereon_sp3_check_continuity` and the continuity verdict functions report against the eleven-node stencil. Follows core "SP3 continuity inspection".
- `sidereon_sp3_geometry_visible` and `sidereon_sp3_geometry_visibility_series` form azimuth and elevation in RTKLIB's receiver geodetic frame. Follows core `geometry::visible`.
- `sidereon_solve_spp`, `sidereon_solve_broadcast` and the `sidereon_solve_static_position_{broadcast,sp3}` solves whiten by pseudorange standard deviation, apply RTKLIB's scaled-pivot least-squares step, place transmit epochs as RTKLIB `satposs` does, and use RTKLIB `geodist` and `satazel`. Positions, clocks, residuals and covariance can change. Follows core "Single-point positioning and single-epoch static positioning whiten the settled selection", "SPP, static positioning, scenario generation, and tight GNSS-INS code prediction" and "The single-point measurement model's geometric range".
- `sidereon_klobuchar_native` and broadcast-corrected solves follow RTKLIB demo5 `ionmodel`, and Galileo pseudoranges take the GPS broadcast Klobuchar delay unless NeQuick-G is selected. Follows core `atmosphere::klobuchar` and "The single-point measurement model gives Galileo pseudoranges the GPS broadcast Klobuchar delay".
- IONEX slant delays, including `sidereon_ionex_slant_delay_at_instant_with_policy`, follow RTKLIB demo5 `iontec` and use the receiver height in the pierce point and obliquity factor. Follows core "The IONEX slant delay follows RTKLIB demo5 `iontec`" and "The IONEX slant delay uses the receiver's height".
- `sidereon_nequick_g_stec_tecu` follows the JRC NeQuick-G 0.1 reference implementation bit for bit on rays that JRC integrates over the full path. Descending rays, and rays whose closest point to the Earth lies between the receiver and the satellite, take the whole path, where JRC's integral leaves out the first leg, so their TEC can differ from JRC's in sign or size. `sidereon_nequick_g_delay_m` converts that TEC to a group delay with the Galileo equation 202 conversion, which JRC does not compute. Follows core `nequick_g_stec_tecu`.
- `sidereon_tropo_zenith_delay`, `sidereon_tropo_mapping_factors`, `sidereon_tropo_mapping_factors_checked` and `sidereon_tropo_slant_delay` follow RTKLIB `tropmodel` and `tropmapf`. Follows core `tropo_zenith` and `tropo_mapping`.
- `sidereon_sbas_store_ingest` keeps one IODI per IGP band, and `sidereon_sbas_store_iono_slant_delay_m` follows RTKLIB `sbsioncorr`. Follows core `SbasCorrectionStore::ingest` and `SbasIonoGrid::slant_delay_m`.
- `sidereon_ssr_store_evaluate_vtec` uses BNC 2.13.7's station conversion, pierce point and Legendre sum. Tangent rays, grazing incidence, polar longitude and near-zenith harmonics can change the delay or its availability. Follows core `SsrCorrectionStore::evaluate_vtec`.
- `sidereon_solve_velocity` and `sidereon_solve_velocity_broadcast` use the RTKLIB normal matrix solve with its full covariance, and broadcast satellite velocities take RTKLIB `ephpos`'s second position. Follows core "Standalone velocity least squares" and "Broadcast satellite velocities".
- `sidereon_doppler_range_rate_and_ratio` and `sidereon_doppler_shift` follow Skyfield 1.54 station and range-rate arithmetic. Follows core `range_rate_and_ratio` and `doppler_shift`.
- `sidereon_carrier_melbourne_wubbena`, the ionosphere-free combinations and the wide-lane estimates in RTK and PPP follow RTKLIB's operation order, which can change ambiguity ratios. Follows core "Melbourne–Wübbena meters" and "Ionosphere-free code and meter-valued phase".
- `sidereon_lambda_ils_search` reports RTKLIB's decorrelated best and runner-up residuals and its ordering of tied candidates. Follows core `ils::lambda_ils_search`.
- `sidereon_dop` and `sidereon_dop_with_convention` invert the weighted normal matrix as NumPy's `linalg.inv` does and no longer refuse full-rank geometry with a small elimination pivot. Follows core "Single-clock DOP" and "Multi-system positioning DOP".
- `sidereon_dop_rtklib` returns zero DOPs for a NaN elevation mask, and `sidereon_azimuth_elevation_rtklib` returns two NaNs for a receiver without a local frame. Follows core `dop_rtklib` and `azimuth_elevation_rtklib`.
- `sidereon_araim` and `sidereon_araim_with_algorithm` return `+Inf` protection levels on an axis whose integrity allocation is zero. Follows core "ARAIM protection levels on an axis whose integrity allocation is zero".
- `sidereon_error_ellipse_2x2` and `sidereon_error_metrics_error_ellipse_from_enu_m2` use the LAPACK eigendecomposition and SciPy chi-square scale. Circular horizontal ellipses report an orientation of π/2. The `sidereon_error_metrics_*` radii use scaled Jacobi eigensolves. Follows core "The confidence ellipses in `dop` and `integrity`" and "`error_metrics` 3x3 symmetric eigensolves".
- `sidereon_residual_shapiro_wilk` uses SciPy's AS R94 statistic and tail probabilities, `sidereon_mad_spread` follows SciPy's `median_abs_deviation`, and `sidereon_observation_qc_from_obs` forms signal-strength statistics with compensated sums. Follows core `quality::normality`, `estimation::mad_spread` and `observation_qc`.
- `sidereon_solve_data_problem` and `sidereon_solve_data_problem_drop_one` use SciPy's trust-region reflective iterations with Netlib, and `sidereon_covariance_from_jacobian` and `sidereon_hessian_trace` use SciPy's SVD covariance and Netlib dot products. Estimates, residuals, cost, Jacobian, optimality, iteration counts and termination status can change. Follows core `solve_trf`, "The direct `trust-region-least-squares` defaults" and "`cost` and `hessian_trace`".
- `sidereon_solid_earth_pole_tide` uses RTKLIB's geocentric station latitude and the IERS 2018 secular pole. Follows core `solid_earth_pole_tide`.
- `sidereon_ocean_tide_loading` evaluates HARDISP. `sidereon_ocean_tide_loading_arg2` selects the 4.3.0 model. Follows core `tides::ocean_tide_loading`.
- `sidereon_geoid_grid_undulation_{deg,rad,proj_rad}`, `sidereon_egm96_undulation`, `sidereon_egm96_undulations_{deg,rad}` and the height conversions use PROJ vertical-grid interpolation. Follows core "`GeoidGrid` values loaded from NGA EGM2008 rasters" and "Every other geoid grid".
- `sidereon_dted_terrain_height_m` and `sidereon_mmap_terrain_height_m` and their batch and option variants follow GDAL 3.10.3 bilinear sampling. Query coordinates near a void posting can change between a height and a coverage error. Follows core "Bilinear DTED heights".
- `sidereon_geodesic_direct` and `sidereon_geodesic_inverse` follow GeographicLib 2.2, and `sidereon_frame_geodetic_from_ecef_proj` returns coordinates for extreme ECEF positions. Follows core `geodesic_direct` and `geodetic_from_ecef_proj`.
- `sidereon_frame_gmst_radians`, `sidereon_nutation_iau2000a_radians`, `sidereon_frame_teme_to_gcrs` and `sidereon_frame_itrs_to_topocentric_skyfield` change with the revised sidereal angle, nutation and frame arithmetic. Follows core "IAU 1982 Greenwich sidereal angles", "The IAU 2000A nutation angles", "The default TEME/GCRS transforms" and `itrs_to_topocentric`.
- `sidereon_angular_separation_deg`, `sidereon_angular_separation_coords_deg`, `sidereon_position_angle_deg` and `sidereon_parallactic_angle_deg` use ERFA 2.0.1 arithmetic. Follows core `angles::angular_separation` and `parallactic_angle_deg`.
- `sidereon_timescales_from_utc` uses ERFA 2.0.1 `eraDat` for TAI−UTC before 1972 and returns an input error for a UTC label before 1960-01-01. Follows core "Pre-1972 TAI-UTC" and `TimeScales::from_utc`.
- `sidereon_tle_find_passes` with default search controls uses Skyfield 1.54 orbital-period sampling and 0.5-second event refinement. Rise, culmination and set times and peak elevations can change. `SidereonPassFinderOptions.time_tolerance_s` accepts zero, which selects this search. A positive tolerance selects dense sampling with bisection. Follows core `find_passes`.
- `sidereon_almanac_{seasons,moon_phases,lunar_solar_eclipses,meridian_transits}` use Skyfield 1.54's discrete searches, and `sidereon_observe` and `sidereon_observe_spk_body` use split TDB. Follows core `almanac::seasons`, `almanac::lunar_solar_eclipses`, `almanac::meridian_transits` and "Full SPK and supplied-state observations".
- `sidereon_rv2coe`, `sidereon_coe2rv`, `sidereon_{coe2eq,rv2eq,coe2mee,rv2mee}`, `sidereon_solve_kepler`, `sidereon_propagate_kepler` and the `sidereon_{mean,eccentric,true}_to_*_anomaly` conversions follow Vallado's reference code. Follows core `rv2coe` and `coe2rv`, `solve_kepler`, `eccentric_to_mean`, `propagate_kepler` and `coe2eq`.
- `sidereon_iod_gibbs` and `sidereon_iod_hgibbs` use Netlib dot products for velocity and angle calculations. `sidereon_lambert_battin` returns revised departure and arrival transfer velocities from Vallado's power, normalization and continued-fraction arithmetic. Follows core `iod::gibbs`, `iod::hgibbs` and `lambert::battin`.
- `sidereon_cw_propagate` and `sidereon_cw_stm` evaluate Vallado's `hillsr`. Follows core `cw_propagate`.
- `sidereon_covariance6_{eci_to_rtn,rtn_to_eci}`, `sidereon_rtn_to_eci_covariance`, `sidereon_relative_state` and `sidereon_absolute_from_relative` use Orekit 13.1.10's QSW transform. Follows core `rtn_to_eci_rotation`, `eci_to_rtn_covariance6` and `relative_state`.
- `sidereon_encounter_plane_covariance` and `sidereon_collision_probability` accept position covariances whose mirrored entries differ within `1e-9` relative tolerance. Follows core `encounter_plane_covariance`.
- `sidereon_sgp4_fit_tle` sums squared Jacobian columns pairwise and seeds from Vallado's `rv2eq`. Follows core `fit_tle`.
- `sidereon_space_weather_table_{ap_array_at,sample_at,sample_at_with_policy,space_weather_at}` follow Orekit 13.1.10 `CssiSpaceWeatherData` for daily and monthly predictions. Follows core `SpaceWeatherTable::ap_array_at` and `SpaceWeatherTable::sample_at`.
- `sidereon_atmosphere_nrlmsise00` reports an error for non-finite densities or temperatures. Follows core `atmosphere::gtd7`.
- `sidereon_rinex_clock_bias_at_{civil,epoch,gps_seconds}` interpolate as RTKLIB `pephclk` does, and `sidereon_antenna_pcv` interpolates zenith-only rows as RTKLIB `interpvar` does. Follows core `RinexClock::clock_s` and `Antenna::pcv`.
- RTCM 1019, 1041, 1042, 1044, 1045 and 1046 broadcast records use RTKLIB's scale constants, and MSM pseudoranges add in RTKLIB's order. Follows core "RTCM 1019, 1041, 1042, 1044, 1045 and 1046 broadcast records" and `spp_inputs_from_rtcm_msm`.
- `sidereon_reduced_orbit_drift` and `sidereon_reduced_orbit_piecewise_drift` rotate the metre-based state directly. Follows core "Reduced-orbit ECEF positions and velocities".
- `sidereon_inertial_gravity_ecef` evaluates normal gravity directly on the rotation axis, and `sidereon_second_of_day` reduces split Julian dates to the current day first. Follows core `gravity_ecef_mps2` and `second_of_day_from_instant`.
- Broadcast position, clock and state queries use Orekit's CNAV and CNAV-2 orbit and clock arithmetic when those messages are selected, including fallback from the default legacy preference. Follows core `satellite_position_ecef_cnav` and `satellite_state_cnav`.
- Exact-epoch DGNSS corrections use the same squared-distance accumulation as placed pseudorange geometry. Corrected ranges, rover positions, baselines and covariances can change. Observable predictions use RTKLIB transmit-epoch placement, range, line of sight and local angles. Follows core "Exact-epoch DGNSS base corrections" and the `predict` and `pseudorange_transmit_geometry` entries.
- SBAS fast and long-term corrections follow RTKLIB's expiry and PRN-mask rules. Applied SBAS clocks, range corrections and measurement weights can change. High-rate SSR clock updates with a different IOD SSR replace the stored high-rate update. Follows core `sbsfastcorr`, `sbslongcorr`, `sbssatcorr` and "An RTCM or IGS SSR high-rate clock correction".
- SPK state queries can recover finite Type 2 and Type 3 components after intermediate overflow and report an error for a non-finite Type 21 interpolant. UT1 uses Skyfield's slope-first Delta T interpolation. Follows core "SPK Type 2 position queries", `evaluate_type21_state` and "Delta T within the UT1 table".
- Earth-fixed orbit scoring uses the continuous GLONASS civil axis for reference differences. Inertial scoring uses the original leap labels for Earth orientation. Follows core "GLO orbit scoring".
- `sidereon_sp3_position_rtklib` and `sidereon_sp3_transmit_state_rtklib` sum the eccentricity dot product of the relativistic clock term in axis order, which can change its low bits.
- Extreme finite trajectories and sensitivities can remain representable through oversized Runge–Kutta stages. Step and evaluation counts can change after a step-size retry, and DP54 dense queries now report non-finite epochs or states. Follows the core Runge–Kutta and Dormand–Prince entries.

### Fixed

- An explicit DP853 request to `sidereon_propagate_state_with_dense_output_and_method` returns a typed propagation error with `SIDEREON_STATUS_INVALID_ARGUMENT`. DP853 state and variational propagation remain available.
- The PPP measurement update reports `negative_posterior_variance` with the state index when a participating state's posterior variance is negative. It returns `SIDEREON_STATUS_SOLVE` and preserves both buffers.
- RTCM MSM assembly accepts valid positive UTC leap labels and rejects skipped historical UTC labels. An invalid UTC mapping is reported as a `RinexSpp` family error of kind `observation` with cause `invalid_input`. RTCM 1020 conversion rejects age, accuracy, orbit and clock values outside their field widths.
- SP3 interpolation recovers finite positions and clocks after intermediate overflow. Sample constructors retain single-record satellites and accept finite nonzero positions outside the SP3 text range and finite clocks whose value in microseconds exceeds the binary64 range.
- Geoid undulation and height conversions return `SIDEREON_STATUS_INVALID_ARGUMENT` for non-finite coordinates and results, and batch conversions read their coordinates before writing counts into storage that may overlap them.
- Return finite undulations on extreme finite geoid grids and finite ocean loading displacements for stations whose squared radius overflows. Follows core "Scalar and batch geoid interpolation and geoid height conversion" and "ARG2 and HARDISP can return finite displacements".

## [4.3.0] - 2026-12-03

### Added

- Add RTKLIB-exact split epochs (`SidereonRtklibEpoch`, `sidereon_rtklib_epoch_{new,from_civil,checked_add_seconds,seconds_since}`), SP3 evaluation (`sidereon_sp3_{position,transmit_state}_rtklib`), single-frequency broadcast SPP (`sidereon_solve_rtklib`, `SidereonRtklibSppOptions`, `SidereonRtklibFaultExclusion`, `SidereonRtklibSppInputs`, `SidereonRtklibSppSolution` accessors, and `SIDEREON_ENGINE_ERROR_FAMILY_RTKLIB_SPP`), azimuth/elevation and DOP (`sidereon_azimuth_elevation_rtklib`, `sidereon_dop_rtklib`), and HARDISP ocean tide loading (`sidereon_ocean_tide_loading_rtklib`).
- Add ARAIM solver selection (`SidereonAraimAlgorithm`, `sidereon_araim_algorithm_default`, `sidereon_araim_with_algorithm`), detailed per-mode disposition reporting (`sidereon_araim_detailed`, `SidereonAraimDetailedResult`, `SidereonFaultModeStatus`), and handle equality (`sidereon_araim_result_equal`, `sidereon_araim_detailed_result_equal`).
- Add explicit extreme-tail and Cephes chi-square quantile functions (`sidereon_chi2_{inv,isf}_{accurate,cephes}`).
- Add GNSS attitude turn timing (`SidereonTurnTiming`, `sidereon_turn_timing_default`, `sidereon_gnss_attitude_with_turn_timing`, `SidereonGnssAttitudeEvaluation`), `sidereon_gnss_attitude_law_galileo_iov_yaw_rate`, and the stateful `SidereonOrekitGnssAttitudeProvider` handle (`_new`, `_attitude`, `_free`).
- Add Orekit metre-unit eclipse lighting/shadow functions (`sidereon_orekit_{earth,moon,earth_moon}_lighting_ratio_m`, `sidereon_orekit_earth_moon_shadow_fraction_m`), `sidereon_solar_radiation_pressure_with_pressure_and_spacecraft`, and `sidereon_solar_radiation_pressure_acceleration_with_orekit_eclipse_m`.
- Add mean-of-date vector transforms (`sidereon_frame_{gcrs_to_mean_of_date,mean_of_date_to_gcrs}_vector`), Skyfield-convention topocentric conversion (`sidereon_frame_itrs_to_topocentric_skyfield`), `SidereonIau2006Rotation` (`_new`, `_from_utc`, `_gcrs_to_cirs_matrix`, `_cirs_to_itrs_matrix`, `_to_itrs`, `_to_gcrs`, `_free`), and direct ITRF-to-GCRF metre position rotations (`sidereon_iers2010_earth_orientation_provider_itrf_to_gcrf_position_m_at_{utc_mjd,tdb_seconds}`, `sidereon_earth_orientation_itrf_to_gcrf_position_m`).
- Add Brouwer–Lyddane Orekit-terms element conversions and propagators (`sidereon_brouwer_lyddane_{mean_elements,osculating_elements,propagator_new,propagator_from_mean_elements}_with_orekit_terms`) and degree-2+ SI spherical-harmonic gravity perturbation (`sidereon_spherical_harmonic_gravity_body_fixed_perturbation_at_si`).
- Add TNW orbit error projection (`sidereon_tnw_components`), provider-backed inertial scoring (`sidereon_score_orbit_with_earth_orientation`), Earth-fixed Hermite-reference scoring (`sidereon_score_orbit_with_hermite_reference`), and `earth_orientation` mapping in `SIDEREON_ENGINE_ERROR_FAMILY_ORBIT_SCORE`.
- Add explicit `SidereonIntegrationMethod` (`RUNGE_KUTTA4`, `DORMAND_PRINCE54`, `DORMAND_PRINCE853`), `SidereonIntegratorOptionsV2`, `sidereon_propagate_state_with_method`, `sidereon_propagate_state_with_dense_output_and_method`, and `sidereon_propagate_variational_v2`.
- Add V2 orbit-parameter fit options and estimator controls (`SidereonNormalizedQrOptions`, `SidereonForceParameterScale`, `SidereonOrbitParameterEstimator`, `SidereonOrbitParameterFitOptionsV2`, `sidereon_fit_{inertial,sp3_ecef}_orbit_parameters{_with_validity,}_v2`) and formal physical covariance fits (`SidereonFormalOrbitParameterFit`, `SidereonFormalOrbitParameterCovarianceSummary`, `sidereon_fit_{inertial,sp3_ecef}_orbit_parameters_with_formal_covariance{,_and_validity}`).
- Add GCRS reduced-orbit trust-region fitting (`sidereon_reduced_orbit_fit_gcrs_trust_region`, `SidereonGcrsOffsetSample`, `SidereonReducedOrbitTrustRegionOptions`) and SI offset evaluation (`sidereon_reduced_orbit_position_velocity_gcrs_at_offset`).
- Add `sidereon_formal_orbit_parameter_fit_evaluations` for the optional Orekit evaluation count, including the seed for normalized QR.
- Add `SIDEREON_ARAIM_ALGORITHM_MAAST_AUTOMATIC` to derive fault order from event probabilities and the unmonitored-risk threshold.
- Add `sidereon_try_azimuth_elevation_rtklib` with typed DOP errors for undefined angles.

### Changed

- Pin `sidereon` and `sidereon-core` to `4.3.0`.
- Default orbit-parameter fits use normalized-QR Gauss–Newton with Dormand–Prince 8(5,3) (DP853) and agree with Orekit 13.1.10's `BatchLSEstimator` on reference fits with the same force models and ephemerides. The summary's `iterations` counts Gauss–Newton steps, and `max_iterations` defaults to 40. Both estimators honor an explicit `SidereonIntegratorOptionsV2.method` when `has_method` is true. Otherwise the legacy RK4 selector chooses RK4, and the DP54 selector chooses the estimator default (DP853 for normalized QR or DP54 for column-scaled). Select the 4.2.0 algorithm with the column-scaled estimator, `sidereon_integrator_options_v2_default()`, and `max_iterations = 25`.
- Default SPP and reduced-orbit fits use SciPy's unbounded trust-region reflective formulation with Reference BLAS/LAPACK 3.12.1.
- Default inertial orbit scoring uses Hermite reference interpolation through up to 11 records and GCRF QSW projection. UTC scoring preserves civil epoch labels and measures prediction horizons in elapsed SI seconds when the source provides a UTC origin.
- Default chi-square quantiles use Cephes incomplete-gamma inverses with a compensated fallback for non-finite arithmetic. Default ARAIM uses MAAST 0.4 up to the caller's `max_fault_order`. GNSS attitude defaults to geometric turn timing. Yaw and body axes in nominal mode follow Orekit's rotation.
- Frames, analytic Sun/Moon, Eckstein–Hechler, Holmes–Featherstone gravity and tides, `itrs_to_topocentric`, SRP, J2, VMF1, and station tides follow the updated core formulations.

## [4.2.0] - 2026-11-26

### Added

- Add Eckstein–Hechler and Brouwer–Lyddane propagation, element conversions,
  ICGEM gravity fields, JPL DE ephemerides, and IERS 2010 Earth orientation.
- Add GNSS satellite blocks and yaw laws, nominal yaw, DYB axes, lunar
  occultation, and shadow gradients.
- Evaluate GNSS attitude and GCRF samples along SP3, broadcast, scoring,
  analytic, and numerical trajectories at TDB seconds past J2000. Add
  continuous DP5(4) propagation output, and support optional IERS 2010
  Earth orientation and JPL DE Sun data for attitude trajectories.
- Expose the inclusive TDB coverage of continuous DP5(4) propagation output.
- Add composable force handles, ECOM1 and ECOM2 radiation pressure, empirical
  RTN terms, force parameter derivatives, and variational propagation.
- Add orbit prediction scoring with value equality for scoring options,
  frame reconciliation options, explicit epochs, and trajectory samples.
- Add orbit fits that estimate force parameters with the initial state, select
  the gravity tide system, and expose each force estimate with its name and
  optional formal standard deviation.
- Add ordered force handles to state ephemerides and single-epoch propagation
  with dense output, alongside the built-in gravity and drag configuration.

### Changed

- Pin `sidereon` and `sidereon-core` to `4.2.0`.

- Integrate numerical trajectories in elapsed TT and use UT1 orientation for
  drag. Solar radiation pressure uses apparent-disc occultation with WGS84
  oblate Earth and the Moon by default.
- Evaluate analytic Sun and Moon force inputs on GCRS axes and use the
  Holmes–Featherstone geopotential recursion.
- Follow Orekit's J2 operation order for acceleration and position derivatives.
- Return finite force evaluations or typed errors, recovering finite results
  when intermediate values exceed the exponent range and validating the
  inputs each model reads.

### Fixed

- Preserve the 4.1.0 argument errors for nonpositive initial steps and
  conflicting gravity selections in released propagation and orbit-fit APIs.
- Retain the orbit and supporting data in scoring sources and GNSS attitude
  trajectories so input handles may be released independently.
- Reject output slots that overlap input handles before writing to them.

## 4.1.0 - 2026-11-19

### Added

- Add batched TLE ground-track entry points (`sidereon_tle_batch_ground_tracks`, `sidereon_tle_batch_ground_tracks_shape`, `sidereon_tle_batch_ground_tracks_values`, and `sidereon_tle_batch_ground_tracks_free`) delegating to `ground_track_batch_serial` and `ground_track_batch_parallel`.

### Changed

- Pin `sidereon` and `sidereon-core` to `4.1.0`.
- Route `sidereon_satellite_constellation_ground_tracks` through `ground_track_batch_parallel`, sharing per-epoch frame matrix construction across satellites alongside the batch look-angle, visibility, and coverage-grid paths with bit-identical results.

### Fixed

- Return typed invalid-datetime errors (`field: "datetime"`, `reason: "invalid UTC instant"`) instead of panicking, returning empty results, or reporting window errors when instants outside UTC years 0 through 9999 reach coverage grids, pass searches, `sidereon_sun_moon_ecef`, `sidereon_sun_moon_ecef_batch`, `sidereon_sun_moon_eci_batch`, almanac, transit, eclipse, rise/set, and body-observation entry points.

## 4.0.0 - 2026-11-16

### Fixed

- Forward GDOP validation in broadcast SPP and reject it for V2 operations whose core driver cannot apply it.
- Apply the joint innovation gate to tight EKF updates and expose per-row coast diagnostics.
- Preserve tight cross-covariance when loose updates are rejected.
- Coast when IGG III removes every loose-update row, with gate diagnostics where applicable.
- **Breaking.** Refuse invalid or conflicting gate settings and options for the inactive filter kind.
- Report structured GDOP and ceiling values for FDE validation refusals.
- Report invalid fitted OMM headers as argument errors and preserve source lines in CelesTrak TLE handles.

### Added

- Expose chi-square inverse survival, checked coverage helpers, ADD v3.0 satellite models,
  weighted Brown RAIM protection and fault-free accuracy bounds, PPP variance-factor
  estimation flags, joint EKF/UKF gates and reports, GDOP validation, RTKLIB shared-clock
  DOP, and RTK arc mask, reference and released-hold diagnostics.
- Map core 4.0’s new PPP RAIM status and errors, SPP pseudorange rejection
  reasons, ARAIM unsupported-constellation error, and GDOP validation error.

- Add CelesTrak GP and NAVCEN source metadata and URL builders, GP response parsing, OMM conversion and source spans, fitted OMM headers, and lenient OMM KVN and XML writers.

- Add the precise-positioning dual-frequency TEC estimation, arc-leveling,
  thin-shell mapping, and ionospheric pierce-point C API.
- Add precise-positioning snapshot RAIM global testing, residual
  identification, protection levels, and one-epoch PPP fault detection and
  exclusion to the C API.
- Add precise-positioning dual-frequency cycle-slip detection, mutable
  per-satellite detector state, and running-statistic state to the C API.
- Add precise-positioning wide-lane/narrow-lane epoch preparation and float
  ambiguity cycle-slip tagging to the C API.
- Add precise-positioning kinematic PPP configuration, mutable EKF state,
  predict/correct operations, and ordered-epoch solving to the C API.
- Bring the CCSDS TDM C API to mutable, policy-aware parity: strict and lenient
  read/write policies, typed warning and departure lists, complete raw fields and
  positioned comments, header access, message/segment construction, atomic
  metadata replacement, data mutation, and parse/write/validation error classes.
- Add complete value equality for opaque CCSDS TDM handles.
- Add strategy-selected PPP auto-initialization, single-epoch and versioned
  residual-ionosphere PPP solves, owned ambiguity-search and correction-lookup
  access, complete PPP value equality, and the core low-level range-rate and
  velocity least-squares API.

### Changed

- **Breaking.** Extend `SidereonFusionUpdate`, `SidereonFusionFilterConfig`,
  `SidereonSppValidationOptions`, `SidereonSolutionValidationOptions`, and
  `SidereonRtkArcEpochMetadata`; C applications must recompile.
- **Breaking.** PPP RAIM protection levels now describe Brown snapshot-RAIM fault
  protection and require positive redundancy. Fault-free accuracy bounds have
  separate entry points.
- **Breaking.** Add distinct RAIM status and error values, pseudorange rejection
  codes, and RTK hold-release reasons.

- OMM KVN and XML writers require complete CCSDS mandatory fields.

## 3.0.6 - 2026-10-30

### Added

- Add an opt-in conservative SP3 accuracy-sigma writer with a separate report
  for position, velocity, clock, and clock-rate sigma increases. The existing
  strict writer and record-value rounding report retain their contracts.

### Fixed

- Preserve a merge output accuracy base when retained source codes cannot be
  represented exactly under one shared base; the strict writer reports the
  refusal and the explicit accuracy writer can conservatively convert it.

## 3.0.5 - 2026-10-30

### Changed

- Coordinate with sidereon-core 3.0.5 at
  `da59d0eba8e273cc37821eac5535662e5d991126`. This update includes stable
  normalization for quaternions with large finite components and enforces the open `(0, 1)`
  domain for estimation NIS confidence and CA-CFAR false-alarm probabilities,
  including rejection of positive and negative zero.
- Add an opt-in SP3 text writer that quantizes a copy to record columns and
  reports the maximum absolute change in each of eight SI fields. The existing
  strict writer and its typed refusal remain available.

### Fixed

- Keep SP3 merge and clock-alignment output on the record grid when all inputs
  are representable there, including arithmetic mean residuals, while preserving
  interpolation caches and strict refusals for overflow and sentinel collisions.

## 3.0.4 - 2026-10-18

### Fixed

- Reject RINEX 2 observation and cycle-slip epochs before observation types are declared, including empty epochs that use the version 3 record layout.

## 3.0.3 - 2026-10-12

### Fixed

- Read complemented LNAV hand-over fields correctly from full subframes through the C ABI; standalone 30-bit hand-over words retain their existing contract.
- Follow the core release whose PPP auto-init seed uses caller-supplied surface meteorology when its troposphere correction is enabled.
- Emit one public NTRIP sourcetable event when EOF follows an unterminated `ENDSOURCETABLE` line; repeated finish calls remain empty.

## 3.0.2 - 2026-10-05

### Fixed

- Validate NMEA epoch summary instants through the canonical UTC conversion, so a fractional leap second keeps its calendar fields without reporting an invalid instant.
- Return `SIDEREON_STATUS_UT1_OUTSIDE_COVERAGE` from PPP correction builders when strict UT1 coverage refuses the requested epoch, while preserving the existing typed error detail and permissive behavior.

## 3.0.1 - 2026-10-04

### Changed

- Coordinate C with sidereon-core 3.0.1 at 592ca2bd293177bcd901286080baa6350522020f; the engine numerical algorithms are unchanged in this patch release.
- Add public UT1 ABI regressions for table-backed, before-coverage and after-coverage flags, including typed frame-transform refusal.

## 3.0.0 - 2026-10-04

### Changed

- Engine update: sidereon-core 3.0.0 at e2fb3df (core revision `e2fb3dfdc392d23087ed8aa1ee028a0056b4021b`). Every breaking engine change below reaches the C surface.
- **Breaking.** `SidereonStatus` gains `SIDEREON_STATUS_UT1_OUTSIDE_COVERAGE`, returned where an entry point reads UT1 outside the UT1 table and the UT1 policy refuses it: pass searches, frame transforms, SPP, DGNSS, the static solve, ARAIM and reliability, SBAS protection levels, fusion, orbit fits, scenario synthesis and the RTK RINEX arc. `SidereonSbasPlError` gains `UT1_OUTSIDE_COVERAGE` (4) and `SidereonStaticPositionErrorKind` gains `UT1_OUTSIDE_COVERAGE` (9). An orbit fit whose orientation or propagation provider states another UT1 policy fails with `SIDEREON_STATUS_INVALID_ARGUMENT`.
- **Breaking.** `SidereonTimeScales` gains `ut1_degraded` (`SidereonUt1Degradation`), set when UT1 lies outside the UT1 table and was taken from the long-term delta-T curve; the frame transforms refuse time scales so marked. `SidereonSppMetadata` and `SidereonStaticPositionMetadata` gain `ut1_degraded`, the departure a permissive source accepted.
- **Breaking.** `SidereonSppInputs` gains `pseudorange_code` (`SidereonPseudorangeCode`, zero for single-frequency code). The broadcast group delay applies to single-frequency code only, as RTKLIB `prange` applies it; an ionosphere-free code takes none. Any other value is refused. Zero-initialized inputs keep single-frequency behaviour; callers that fill the struct field by field must set it.
- **Breaking.** `SidereonBroadcastRecordInfo` and `SidereonBroadcastRecord` gain `has_issue` and `has_sv_accuracy_m`: a GPS/QZSS CNAV-family record carries no issue of data, and CNAV URA_ED indices 15 and -16 carry no accuracy. `sidereon_broadcast_ephemeris_select_by_issue` finds no CNAV-family record. `SidereonBroadcastRecord` gains `stated` (`SidereonStatedNavFields`), the record fields the orbit and clock models do not read, carried back through `sidereon_encode_rinex_nav`. `SidereonNavMessage` gains `GALILEO_UNCLASSIFIED` (10) and `NAVIC_LNAV` (11).
- **Breaking.** `SidereonGlonassRecord` gains the stated epoch, the frequency channel as stated, the message frame time, the age of operation, the status flags, the L1/L2 group delay field, the URAI and the health flags, each optional field with its `has_*` flag. `SidereonIonoCorrections` gains the QZSS and NavIC Klobuchar sets, the Galileo disturbance flags and the BeiDou BDGIM coefficients.
- **Breaking.** `sidereon_encode_rinex_nav`, `sidereon_rinex_encode_nav` and `sidereon_rinex_repair_nav` fail with `SIDEREON_STATUS_INVALID_ARGUMENT` naming the record the NAV writer refuses.
- **Breaking.** Bias-SINEX parsing is strict: `sidereon_bias_sinex_parse`, `_parse_lossy`, `_load` and `_load_lossy` refuse a file that departs from Bias-SINEX 1.00. `sidereon_bias_sinex_parse_with_policy`, `sidereon_bias_sinex_load_with_policy`, `sidereon_code_dcb_parse_with_policy` and `sidereon_code_dcb_load_with_policy` take a `SidereonBiasReadPolicy`; a lenient read records each departure, read with `sidereon_bias_set_notice_count` and `sidereon_bias_set_notice`.
- **Breaking.** `sidereon_bias_set_code_osb_seconds`, `sidereon_bias_set_phase_osb_cycles` and `sidereon_bias_set_code_dsb_seconds` write a `SidereonBiasLookup` in place of a presence flag and value: the outcome (`SidereonBiasLookupStatus`), the value, the records it comes from and the records a later start overrides, into optional caller buffers. `sidereon_bias_set_phase_osb_cycles` takes an optional carrier frequency, which converts a phase bias stated in nanoseconds. `sidereon_bias_set_mode` gains `out_has_time_scale`, false for a product without a usable time scale. `SidereonBiasRecord` gains `family`, `unit` and the source line; a phase bias stated in nanoseconds reads as a phase bias.
- **Breaking.** `sidereon_oem_to_kvn`, `sidereon_oem_to_xml`, `sidereon_opm_to_kvn`, `sidereon_opm_to_xml`, `sidereon_omm_to_kvn`, `sidereon_omm_to_xml` and `sidereon_omm_to_json` fail with `SIDEREON_STATUS_INVALID_ARGUMENT` when the CCSDS writer refuses the message. The OMM, OPM, OEM and CDM readers are stricter as sidereon-core states. `SidereonSkippedOmm` gains `norad_id_present`.
- **Breaking.** `sidereon_rtcm_decode_messages` reads a stream in full or fails with `SIDEREON_STATUS_SP3_PARSE` naming what it did not read. `sidereon_rtcm_decode_stream_with_policy` takes a `SidereonRtcmPolicy`; the diagnostics gain `sidereon_rtcm_stream_diagnostics_crc_failures`, `_departure_count` and `_departure`, and `SidereonRtcmFrameSkipReason` gains `DEPARTURE`. `SidereonRtcmMsmInfo` gains `signal_mask`, the DF395 mask as transmitted (zero builds it from the cells), and `SidereonRtcmGlonassEphemeris` gains `negative_zero`. Every RTCM encoder refuses a value its field cannot hold.
- **Breaking.** `sidereon_ssr_store_from_rtcm` refuses input it cannot read and apply in full; `sidereon_ssr_store_from_rtcm_reading` reads every readable frame and reports the stream diagnostics, a trailing partial frame and the refused messages (`SidereonSsrIngestRefusals`). `sidereon_ssr_store_code_bias_m` and `sidereon_ssr_store_phase_bias_m` take the bias source (0 RTCM SSR, 1 Galileo HAS) with the raw signal index, which names the physical signal the source's table assigns. `SidereonSsrOrbitCorrection` and `SidereonSsrClockCorrection` gain the HAS navigation-message index.
- **Breaking.** `sidereon_sbas_block_encode` refuses a block whose field values its wire form cannot hold. The SBAS log parsers refuse record lines whose fields cannot be read at known positions. `SidereonSbasLogBlock` gains the message type the log line declared and the type its payload carries.
- **Breaking.** TLE reading is strict: `sidereon_tle_load` and `sidereon_parse_tle_file` refuse a column-69 checksum that disagrees or is not a digit. `sidereon_tle_load_with_policy` and `sidereon_parse_tle_file_with_policy` take a `SidereonTlePolicy`. `SidereonTleChecksumWarning` replaces `expected` with `kind` and `found`. `SidereonTleMetadata` gains `has_ephemeris_type`, `has_elset_number` and `has_rev_number`: a blank field reads as absent. A TLE file lists every rejected record (`sidereon_tle_file_rejected`, `_rejected_name`, `_rejected_error`) and each record's line (`sidereon_tle_file_line_number`); `sidereon_tle_file_skipped` counts the rejected records.
- **Breaking.** `SidereonSpkState` loses `has_velocity_km_s`: every supported segment type yields velocity, type 2 from its Chebyshev derivative. Segments are chosen as CSPICE `SPKSFS` and `SPKGEO` choose them. `sidereon_spk_state_in_frame` returns the state in a named NAIF inertial frame.
- **Breaking.** `SidereonSpaceWeatherPolicy` gains `allow_not_observed`, and `SidereonSpaceWeatherObservationClass` gains `NOT_OBSERVED`: a row whose flux qualifier states no observation is refused by default. `sidereon_space_weather_policy_default` and `sidereon_space_weather_policy_lenient` write the engine policies.
- **Breaking.** `SidereonPppObservation` gains the four signal codes of the observation, all NULL or all set, and `has_glonass_channel` with `glonass_channel`, the GLONASS FDMA channel of the observation. The C PPP routes take no SSR or HAS product, so no SSR or HAS bias is applied to their observations. `sidereon_solve_ppp_fixed` leaves the float-solution check to the engine, which accepts a float solution that left input epochs unsolved. `SidereonPppFloatMetadata` gains the solved-epoch count, the SSR/HAS bias exclusion count, the count of observations left unplaced, the residual screen and its removal count, and the solve options; `SidereonPppFixedMetadata` gains the solved-epoch, exclusion and unplaced counts. New accessors: `sidereon_ppp_float_solution_solved_epochs`, `_epoch_clocks`, `_ssr_bias_exclusions`, `_unplaced_observations`, `_residual_screen_removals`, and `sidereon_ppp_fixed_solution_solved_epochs`, `_epoch_clocks`, `_ssr_bias_exclusions`, `_unplaced_observations`. Each `SidereonPppSsrBiasExclusion` carries the transmission-epoch failure in full (`SidereonPppTransmitTimeFailure`: the `SidereonPppTransmitTimeFailureKind` and the values the failure states) and the application report (`SidereonPppSsrApplication`: the solution identity, the code and phase bias status of each signal, and the ionosphere-free combination status).
- **Breaking.** SSR: the RTCM SSR clock correction is applied with the sign RTKLIB applies it with; the previous sign put the satellite clock off by twice the correction. The corrected clock is formed as RTKLIB `satpos_ssr` forms it, a correction older than 90 s is not applied, and the correction epoch is placed in the week nearest the query as RTKLIB `adjweek` places it. These reach `sidereon_ssr_corrected_state`, `sidereon_ssr_solve_broadcast` and `sidereon_ssr_ephemeris_sample`.
- **Breaking.** Broadcast ephemeris: a satellite's record is selected within the validity windows RTKLIB `seleph` uses; unhealthy records are kept in the store and a selected record RTKLIB `satexclude` excludes yields no state; the broadcast clock's relativistic term takes the RTKLIB `eph2pos` form. `sidereon_broadcast_ephemeris_parse_nav` reads past a NAV block it cannot read, leaving it out, where it refused the whole file; only an unreadable header fails.
- **Breaking.** SPP and the static solve select, mask and weight the satellites at every iterate, as RTKLIB `estpos` re-runs `rescode`, where they selected once at the initial guess. Every SPP, static, DGNSS and fusion solution whose initial guess was not already its solution moves; a cold start from the geocentre and the coarse search now land on the warm-start solution. `SidereonSppSolveStatus` gains `SELECTION_SETTLED` (4), the status of a settled solve, and `OUTER_BUDGET_EXHAUSTED` (5), a robust solve whose outer budget ran out first. In `SidereonSppMetadata` and `SidereonStaticPositionMetadata`, `status` and `converged` describe how the whole solve ended, and `iterations` counts the trust-region iterations of every solve plus one per least-squares step. A solve whose selection has not settled after 10 passes fails with `SIDEREON_STATUS_SOLVE`; the static solve reports it as `SIDEREON_STATIC_POSITION_ERROR_KIND_SELECTION_UNSETTLED` (10). The carrier of a satellite is required only when the ionosphere correction is applied, and the PPP auto-init seed passes each GLONASS observation's channel.
- **Breaking.** `sidereon_tle_to_lines` and the fitted-TLE lines spell B\* and the second mean-motion derivative as python-sgp4's `export_tle` does: a zero B\* is ` 00000+0`, a zero second derivative ` 00000-0`, and values near a tie take python-sgp4's digits. OMM readers bridge B\* and the second derivative as stated where python-sgp4 reads the OMM, and an OMM epoch of whole microseconds takes python-sgp4's split, which moves the NAVSTAR 43 and GALAXY 15 epochs by about 0.3 microseconds. Passes, look angles and ground tracks propagate SGP4 at the split Skyfield uses for the same UTC instant.
- **Breaking.** The 1997 and 1999 leap seconds are dated 1997-07-01 and 1999-01-01 (IERS Bulletin C); every UTC conversion from 1997-01-01 to 1997-06-30 and from 1998-01-01 to 1998-12-31 moves by one second. RINEX clock GPS seconds are the correctly rounded value of the civil tag, and NMEA seconds are read as stated.
- **Breaking.** Solutions move through two engine changes to where a satellite is and what its clock reads. Placement: SPP, PPP and RTK place each satellite at its transmission epoch from the measured pseudorange, `t_rx - P / c - dts`, as RTKLIB `satposs` does, which moves solutions at the millimetre to decimetre level. Precise clock: the SPP, DGNSS and tightly coupled fusion code models add the relativistic term RTKLIB `peph2pos` adds to an SP3 or RINEX clock, `-2 r·v / c²`, which moves solutions from an SP3 or other precise source by metres to tens of metres. The broadcast satellite clock also no longer subtracts the single-frequency group delay; `pseudorange_code` states which code the group delay applies to.
- **Breaking.** A PPP observation whose code is zero or negative places no transmission epoch; it is left out and reported as a `SidereonPppUnplacedObservation` (`SIDEREON_PPP_UNPLACED_OBSERVATION_REASON_CODE_NOT_POSITIVE`).
- **Breaking.** Where an engine value has no C code yet, the C value reads `UNKNOWN` and a text slot of `SIDEREON_UNKNOWN_VARIANT_C_BYTES` bytes names it, one slot per enum field: `unknown_variant` in `SidereonBiasLookup`, `SidereonBiasNotice`, `SidereonPppUnplacedObservation`, `SidereonPppTransmitTimeFailure`, `SidereonPppSsrApplication`, `SidereonPppSsrSignalReport` and `SidereonClockWriteDeparture`; `time_system_unknown_variant` and `time_system_status_unknown_variant` in `SidereonRinexClockInfo`; `reading_unknown_variant` and `continuation_reading_unknown_variant` in `SidereonClockRecord`; `reading_unknown_variant` and `field_kind_unknown_variant` in `SidereonClockHeaderRecord`; `kind_unknown_variant` and `time_system_unknown_variant` in `SidereonClockNotice`. `SidereonBiasLookupStatus` and `SidereonPppUnplacedObservationReason` gain `UNKNOWN` (999). An engine error the C error kinds do not name keeps its variant name in the error text.
- **Breaking.** Every route that reports an engine UT1 refusal returns `SIDEREON_STATUS_UT1_OUTSIDE_COVERAGE`, including SPP (both input forms), SBAS and SSR SPP, the RINEX SPP routes, PPP float and fixed, the almanac, the event finder, covariance propagation, the reduced orbit, predicted observables and FDE. `SidereonFallbackStatus` gains `UT1_OUTSIDE_COVERAGE` (7). Under sidereon-core's default UT1 policy an instant outside the UT1 table is refused rather than read from the long-term delta-T curve.
- **Breaking.** Enum-typed input fields become `uint32_t` codes validated on entry, so a value outside the enum is refused with `SIDEREON_STATUS_INVALID_ARGUMENT` instead of being read as a Rust enum: `SidereonTimeScales.ut1_degraded`, `SidereonRtkArcReferenceEntry.system`, and `SidereonRtcmMsmInfo.system` and `kind`.
- **Breaking.** `SidereonBiasNotice` states each notice as typed fields: the `SidereonBiasNoticeKind`, the `SidereonBiasDepartureKind` of a departure, the line and the numbers the notice carries. `sidereon_bias_set_notice_text` copies a notice's text parts (`SidereonBiasNoticeText`) under the caller-buffer convention.
- **Breaking.** `SidereonDtedTileError`, `SidereonTerrainStoreError` and `SidereonTerrainDatumError` lose their fixed 512-byte `path`, `message`, `reason` and `remediation` fields and `SIDEREON_TERRAIN_ERROR_TEXT_C_BYTES` is removed; `sidereon_last_terrain_error_text` copies each text of the last error of a `SidereonTerrainErrorFamily` under the caller-buffer convention. `SidereonDtedHorizontalDatum` has `UNKNOWN` (999) for a datum the engine names that the binding has no code for; `SidereonDtedHorizontalDatumValue.text` carries the engine's value.

- **Breaking.** Writers refuse output that would not read back as the product: `sidereon_sp3_to_sp3_text`, `sidereon_rinex_obs_to_rinex_text`, `sidereon_antex_encode`, `sidereon_ionex_to_ionex_text`, the RINEX clock writer and the BLQ writers return `SIDEREON_STATUS_INVALID_ARGUMENT` with a required length of zero instead of writing a value that reads back as another number, an overflowed field or an epoch no record restates. Each has a `_result` route returning the refusal typed in an owned result: `SidereonSp3WriteResult`, `SidereonRinexObsWriteResult`, `SidereonAntexResult`, `SidereonRinexClockResult`, `SidereonBlqResult`.
- **Breaking.** SP3: a clock carried with a missing-orbit record is retained. `SidereonSp3EpochAgreement` gains `position_rms_present` and `position_max_present`; an absent spread is NaN, never 0.
- **Breaking.** RINEX observations: `SidereonRinexObsEpoch` gains `has_epoch`, false for an event record with blank epoch fields. `SidereonRinexObsCarrierPhase` gains `phase_shift_status` (`SidereonRinexCorrectionStatus`) and `phase_shift_conflict_count`; each epoch is read under the header in effect at it, and `sidereon_rinex_obs_carrier_phase_conflicts` copies the corrections of an ambiguous row. A version 2 downgrade refuses a change of carrier frequency. `sidereon_rinex_repair_obs` keeps its repair when the repaired product cannot be written.
- **Breaking.** RINEX clock: a `SidereonRinexClock` keeps every line it reads and restates an unedited product byte for byte. `SidereonClockPoint` gains every declared value after the bias. New routes read the header records, data records, skipped records, diagnostics, notices and source lines, edit records and the time system in place, build a product from samples, and write under a `SidereonClockWritePolicy` with its departures. `GLO` reads as UTC in every version, `IRN` has no time scale, and civil query seconds are read with every digit kept rather than rounded to the microsecond.
- **Breaking.** ANTEX: every ANTEX 1.4 record is retained, absent records stay absent, and validity seconds are held exactly (`SidereonAntexDateTime`). Frequency sections keep file order and repeats; a label whose sections differ is refused as `SIDEREON_ANTEX_ERROR_KIND_AMBIGUOUS_FREQUENCY`. Millimetre fields convert as `mm * 1e-3`, as RTKLIB `readantex`. Every ANTEX failure is typed (`sidereon_last_antex_error`).
- **Breaking.** Terrain: a DTED null posting is an unknown elevation and is refused (`SIDEREON_DTED_TILE_ERROR_KIND_NULL_POSTING`), and a tile whose DSI states a datum other than WGS84 is refused. `SidereonDtedHeightResult`, `SidereonTerrainHeightResult` and `SidereonTerrainDatumError` carry a `SidereonTerrainLookupError`; `SidereonTerrainStoreError` gains the field and the horizontal datum, and `SidereonTerrainStoreErrorKind` gains `TILE_ID_OUT_OF_RANGE`, `TILE_BOUNDS_MISMATCH` and `NON_WGS84_TILE`.
- **Breaking.** BLQ: `sidereon_blq_parse` reads every station block with its comments and column-order headers in place; the BLQ writers refuse a block the parser would not read back unchanged, with a typed error.
- **Breaking.** IONEX: `sidereon_ionex_slant_delay_with_policy` takes a `SidereonIonexSlantPolicy` and an optional typed `SidereonIonexSlantError`, and `SidereonIonexSlantDelayEvaluation.status` becomes a `SidereonIonexSlantDelayStatus` stating held, degraded and assumed mapping separately. A value a file gives as `9999` is absent: `SidereonTecSample` gains `has_vtec_tecu`, whole-second epochs and a height offset, and `SidereonTecGridSamples` gains per-map presence arrays, height maps and a header. Header records, warnings, skipped records, standalone TEC grids and batch slant evaluation have new routes. `SidereonEmissionMediaOptions` gains an IONEX slant policy. Layout: `SidereonIonexSlantDelayStatus` changes from an enum to a struct (`is_valid`, `has_held` with `coverage_error`, `has_degraded` with the node `gap`, `has_assumed_mapping` with `assumed_mapping`) and its `SIDEREON_IONEX_SLANT_DELAY_STATUS_*` constants are removed; `coverage_error` moves from `SidereonIonexSlantDelayEvaluation` into that status; and `SidereonTecGridSamplesInfo` grows by `has_height_maps` and `height_map_value_count`.
- **Breaking.** An SPP or static solve with the ionosphere correction leaves out a satellite whose carrier does not resolve and reports `SIDEREON_SPP_REJECTION_REASON_IONOSPHERE_CARRIER_UNRESOLVED`; `SIDEREON_STATIC_POSITION_ERROR_KIND_IONOSPHERE_UNSUPPORTED` is removed. The RINEX RTK arcs report unresolved carriers (`sidereon_rtk_rinex_arc_unresolved_carriers`).
- **Breaking.** Satellite tokens read the shared range `01`..`99`, so GLONASS slots `R28` and up are read rather than skipped. `sidereon_satellite_id_to_sbas_prn` converts only `S20`..`S58`, and `sidereon_sbas_store_unassigned_mask_corrections` counts corrections addressed to unassigned mask bits.
- **Breaking.** `sidereon_gnss_seconds_of_week_from_calendar` and `sidereon_gnss_week_from_calendar` refuse fields that name no calendar date and time. The TDM reader and writer follow CCSDS 503.0-B-2 strictly, refusing what the standard does not define and comments the writer cannot restate in place.
- **Breaking.** The IONEX slant-delay routes (`sidereon_ionex_slant_delay`, `_with_policy`, `_with_coverage_policy`, the batch routes and `SidereonIonexSlantRequest.epoch_j2000_s`) and `sidereon_select_ionex_over_range` read the query epoch as whole UTC seconds since J2000, the axis IONEX labels its maps on. The engine carries the query onto UTC before it meets the maps, so a query on a map label evaluates that map exactly.
- **Breaking.** Terrain: `SidereonTerrainStoreErrorKind` gains `TILE` (a DTED input the store builders could not read), with the typed tile failure in the new `SidereonTerrainStoreError.tile_error` and its path and message texts. `SidereonTerrainLookupErrorKind` gains `TILE` and `TILE_ORIGIN` with the tile, the stated origin (`origin_latitude_deg`, `origin_longitude_deg`) and the typed tile failure; single-point lookups record their texts in the new `SIDEREON_TERRAIN_ERROR_FAMILY_TERRAIN_LOOKUP` family and batch rows through `sidereon_last_terrain_batch_error_text`.
- **Breaking.** The RTCM encoder, RTCM conversion and SBAS encoder refusals return `SIDEREON_STATUS_INVALID_ARGUMENT` from the RTCM and SSR routes, with their typed detail in `sidereon_rtcm_last_error_info` and its payload.
- **Breaking.** `sidereon_sp3_merge_report_continuity_verdict_json` takes the report and the window alone, as the engine verdict does; the unused `merged` argument is removed. The verdict JSON carries every field of each defect and of each splice, including the cells a finding rests on with their roles and selections, the sources, and a hold-out residual's `node_epochs_j2000_s`.
- **Breaking.** The inertial helpers, `sidereon_solid_earth_tide_with_constants` and the station-tide routes take `const double *` and `double *` for their vectors and matrices, as the other routes do, instead of pointers to fixed arrays; each documents how many doubles it reads or writes.
- **Breaking.** `SidereonSp3MergeOptions` gains `provenance_mode` (`SidereonSp3ProvenanceMode`) and `verify_continuity_enabled` with `verify_continuity` (`SidereonSp3ContinuityOptions`, filled by `sidereon_sp3_continuity_options_for_orbit_class`, with an explicit speed bound available). `target_epoch_interval_s` is the engine's to validate: a whole number of SP3's 10-nanosecond ticks, where the binding required whole seconds. `SidereonSp3MergeFlag` and `SidereonSp3EpochAgreement` gain the exact `epoch`; `SidereonSp3AgreementSummary` gains `single_source_fraction`.
- **Breaking.** FDE and RAIM follow the engine's RTKLIB demo5 `raim_fde` exclusion rule. `SidereonFdeOptions.max_iterations` becomes `max_exclusions` (default 1, RTKLIB's single exclusion) with `max_exclusion_rms_m` (default 100 m), and `unit_weights` becomes `weights_mode` (`SidereonRaimWeightsMode`, default `SOLUTION`: each residual over the pseudorange variance the solve weighted it by). `sidereon_raim` and `sidereon_raim_normalized_residuals` take `variances_m2`, `sidereon_raim_for_solution` takes a `weights_mode`, and `SidereonRangeFdeOptions` gains `max_exclusion_rms_m`. A fault the loop leaves unresolved still returns `SIDEREON_STATUS_SOLVE`, and its last solution, exclusions, reason and detection test are read with `sidereon_last_fde_unresolved`, `_solution` and `_excluded_sats`. `sidereon_fde_solution_raim` and `_raim_normalized_residuals` read the accepted solution's detection test. `sidereon_spp_solution_pseudorange_variances` and `sidereon_spp_solution_weights` copy what the solve weighted each used satellite by. `SidereonSppSolveStatus` gains `OUTER_OSCILLATION`, and the engine's default robust `max_outer` is 100.
- SP3 merge audit trail: `SIDEREON_SP3_MERGE_FLAG_KIND_ARC_WITHHELD`, `sidereon_sp3_merge_report_omitted_epochs`, `_clock_omissions`, `_dropped_input_epochs`, `_agreement_metrics`, `_continuity_json`, `_continuity_selected_nodes`, and the per-epoch provenance (`sidereon_sp3_merge_report_provenance`, `_provenance_cells`, `_provenance_cell_members`, `_provenance_transitions`, `_provenance_coverage`). Every record carries its epoch exactly (`SidereonClockEpoch`) and as seconds since J2000.
- SP3 product coverage and node selection: `sidereon_sp3_satellite_coverage` with the grid, per-satellite position and clock spans and gaps, and `sidereon_sp3_selected_nodes`.
- SP3 continuity with a `SidereonSp3ContinuityOptions` record, which can state an explicit speed bound: `sidereon_sp3_continuity_report_json` copies the whole report (every defect, `pairs_checked`, `residuals_checked`, `residuals_skipped`), and `sidereon_sp3_continuity_verdict_json_with_options` the window verdict.
- The header now declares `SidereonSsrCorrectionSizePolicy` and the other selector enums the routes take as `uint32_t` codes (NTRIP, SGP4 fit, covariance, CNAV, broadcast group delay, observation QC, RINEX QC severity, SP3 accuracy, space weather).
- Generic owned engine error ABI: `sidereon_last_engine_error_info` reads the typed error summary (`SidereonEngineErrorInfo`: `family` and UTF-8 JSON `payload_len`), `sidereon_last_engine_error_payload` copies the Schema 1 JSON payload, and `sidereon_clear_engine_error` explicitly resets the thread-local generic error slot. The Schema 1 root object contains `schema_version` (1), `family` (`SidereonEngineErrorFamily` name), `operation`, and `error` (`kind` and `fields`); floating-point values are preserved losslessly as `{"decimal": "<string>", "bits_hex": "<16-hex-chars>"}`. Producing calls clear the generic slot before argument validation; readers, copy accessors, and `_free` functions retain it; each thread has its own TLS; and clearing the generic slot does not clear legacy diagnostic text (`sidereon_last_error_message`) or family-specific error slots. Standard two-pass `(NULL, 0)` queries write required byte counts; short buffers reject with `SIDEREON_STATUS_INVALID_ARGUMENT`, write 0 to `*out_written`, and retain the payload.
- SPP batch row-owned error ABI: `sidereon_spp_batch_error_info` and `sidereon_spp_batch_error_payload` inspect individual epochs by index. An epoch that solved reports family `SIDEREON_ENGINE_ERROR_FAMILY_NONE` (`None`) and payload length 0. A failed epoch provides structured family and Schema 1 payload owned by the `SidereonSppBatch` handle itself, independent of global thread-local storage and subsequent operations on the thread; copied bytes survive `sidereon_spp_batch_free`. Retrieving a failed solution via `sidereon_spp_batch_solution` returns `SIDEREON_STATUS_SOLVE`, retains generic thread-local storage, updates legacy diagnostic text (`sidereon_last_error_message`) with the row cause, and keeps the batch row detail intact. Legacy statuses and `sidereon_spp_batch_error` remain compatibility APIs.

## 2.1.1 - 2026-09-22

### Fixed

- CODE predicted ionosphere maps resolve to the archive AIUB now serves them from. `cod_prd1` is `CODE/IONO/PRD/COD0OPSP0D_<date>0000_01D_01H_GIM.INX.gz` and `cod_prd2` is `CODE/IONO/PRD/COD0OPSP1D_<date>0000_01D_01H_GIM.INX.gz` in `sidereon_data_distribution_location`, `sidereon_data_predicted_ionex_line_candidates_json` and the publication-status entry points. The `CODE/IONO/P1/<year>` and `CODE/IONO/P2/<year>` `COD0OPSPRD` trees they were read from stopped receiving issues after 2026-09-21 and are now empty, so every predicted-IONEX request returned not-published. For the dates both layouts carried the objects decompress to the same bytes. The two lines now carry distinct official filenames, and publication status counts only objects under `CODE/IONO/PRD/`, not the rolling copies CODE keeps at the tree root.

### Changed

- Engine update: sidereon 2.1.1 / sidereon-core 2.1.1.

## 2.1.0 - 2026-09-05

### Added

- Exposed the sidereon-core SP3 interpolation policy across the C surface:
  - SP3 loading and exact loading with an explicit gap threshold factor: `sidereon_sp3_load_with_gap_threshold_factor` and `sidereon_sp3_load_exact_with_gap_threshold_factor` (default unset `<= 0.0` uses core default 1.5).
  - SP3 interpolation gap threshold factor reader: `sidereon_sp3_gap_threshold_factor`.
  - Product-wide continuity and window continuity verdict exports with an explicit gap threshold factor: `sidereon_sp3_check_continuity_with_gap_threshold_factor` and `sidereon_sp3_continuity_verdict_json_with_gap_threshold_factor`.
  - Sample-backed sources and cached interpolants from canonical samples with an explicit gap threshold factor and metadata readers: `sidereon_precise_ephemeris_samples_from_samples_with_gap_threshold_factor`, `sidereon_precise_ephemeris_samples_gap_threshold_factor`, `sidereon_precise_ephemeris_interpolant_from_samples_with_gap_threshold_factor`, and `sidereon_precise_ephemeris_interpolant_gap_threshold_factor`.
  - Precise-interpolant memory-mappable artifact header reader: `sidereon_precise_interpolant_artifact_gap_threshold_factor`.

### Changed

- Engine update: sidereon 2.1.0 / sidereon-core 2.1.0. Additive upstream release: the SP3 coverage-gap threshold is now a validated, product-carried policy (`Sp3InterpolationOptions`, default 1.5 and bit-identical to before), the SP3 window-scoped continuity reach is derived from the interpolator's actual selectable node spans, and RINEX 4 CNAV week/TOW round trips are stable at the week boundary.

## 2.0.0 - 2026-09-02

### Changed

- Engine update: sidereon 2.0.0 / sidereon-core 2.0.0.
  Accommodates two breaking upstream changes:
  - Input options, configuration, and request structs in sidereon-core are now
    marked `#[non_exhaustive]`, so internal callers construct them through
    `Default::default()` or `new(...)` followed by field assignment rather
    than struct literal syntax.
  - The terrain, IONEX TEC grid, and dense-output APIs now return typed error
    enums (`DtedTileError`, `TecGridError`, and `DenseOutputError`) whose
    message text is unchanged.
  No C ABI changes.

## 1.4.1 - 2026-08-31

### Changed

- Engine update: sidereon 1.4.1 / sidereon-core 1.4.1, superseding 1.4.0.
  Solutions are unchanged; the engine's trust-region backend no longer
  overrides the solver's own reductions, so the reported first-order
  optimality and evaluation counts of fits match 1.3.3 again. No C ABI
  changes.

## 1.4.0 - 2026-08-31

### Changed

- Engine update: sidereon 1.4.0 / sidereon-core 1.4.0 /
  trust-region-least-squares 0.11.0. Every transcendental and fused
  multiply-add now goes through portable kernels and decompositions run on a
  portable scalar, so results are bit-identical across x86_64 and arm64;
  SVD-derived covariance and geometry diagnostics take the values 1.3.3
  produced on x86_64/glibc, and frozen iterative-fit outputs move in their
  last bits. No C ABI changes.

## 1.3.3 - 2026-08-30

### Changed

- Engine update: sidereon 1.3.3 / sidereon-core 1.3.3. Archive-listing parsing
  is no longer quadratic (154 s to 0.23 s on AIUB's ~426k-row listing), and
  transcendental math is bit-identical across x86_64 and arm64. No C ABI
  changes.

## 1.3.1 - 2026-08-29

### Changed

- Engine update: sidereon 1.3.1 / sidereon-core 1.3.1. Coordination release
  keeping the shared release number across the language interfaces, which
  ships the Go interface relicense from Apache-2.0 to MIT. No C ABI changes.

## 1.3.0 - 2026-08-29

### Added

- A route that decodes a bare RTCM SSR message body into its own handle, so
  callers reach SSR data without naming RTCM types, plus the grouped raw
  code-bias and phase-bias record and signal accessors that the existing RTCM
  message path advertised through its counts but never exposed.
- An SBAS broadcast PRN to satellite-id lookup.

### Changed

- Engine update: sidereon 1.3.0 / sidereon-core 1.3.0.
- Smoke failures no longer attribute a stale ABI error to an unrelated
  assertion.

## 1.2.0 - 2026-08-28

### Added

- Public parity routes for covariance-6 construction and ECI/RTN transforms,
  lenient NAV and SBAS EMS/RTKLIB parsers, calendar helpers, raw NAV record
  lists, rich broadcast records, RINEX clock series, single- and dual-frequency
  RTK arc builders, frequency and wavelength policy, default ionosphere-free
  pairs, GPS LNAV word helpers, and explicit DTED tile-list stores.

### Changed

- Engine update: sidereon 1.2.0 / sidereon-core 1.2.0, which corrects lenient
  RINEX 4 CNAV decoding and RTKLIB SBAS wire-form preservation.

## Unreleased

### Added

- Public C parity routes for covariance/calendar and signal/LNAV policy,
  rich broadcast and RINEX NAV/clock/GLONASS/header data, SBAS logs, RINEX
  RTK arcs, and DTED tile-list stores, including diagnostics for skipped
  extended GLONASS slots, with deterministic CI smokes covering the new
  surfaces and committed fixtures.
- Added a C route that decodes a bare RTCM SSR message body into its own
  handle, so callers reach SSR data without naming RTCM types, and added the
  grouped raw code-bias and phase-bias record and signal accessors that the
  existing RTCM message path advertised through its counts but never exposed.
- Added the public C SBAS broadcast-PRN-to-satellite-id lookup route.

## 1.1.1 - 2026-08-26

### Changed

- Engine update: sidereon 1.1.1 / sidereon-core 1.1.1, the coordination
  release restoring the shared release number across the language interfaces.
  No numerical, algorithmic, or API changes.

### Fixed

- The committed header's `SIDEREON_VERSION_MAJOR/MINOR/PATCH/STRING` macros
  still said 0.35.0 while `sidereon_version` and `sidereon_version_string`
  reported the crate version. They now agree, and the CI smoke gate checks
  them on every host. No API changes.

## 1.1.0 - 2026-08-24

### Added

- `sidereon_locate_source_with` can skip per-sensor leave-one-out influence
  solves while preserving every other source-solution output bit-for-bit; the
  existing `sidereon_locate_source` continues to include influence diagnostics.
- `sidereon_closed_form_initial_guess` names the source-localization seed
  accurately. `sidereon_chan_ho_initial_guess` remains exported as a deprecated
  alias.

### Changed

- Source-sensor influence scores are
  `max(abs(residual_s), abs(leave_one_out_residual_s)) / timing_sigma_s`;
  robust downweighting is represented only by `loss_weight`.

## 1.0.1 - 2026-08-22

### Changed

- engine update: sidereon-core 1.0.1 with trust-region-least-squares 0.10.0 (unified fail-closed HostNumerics backend seam; host power dispatch reproduces NumPy's stride-0 scalar-exponent fast paths bit-for-bit). No interface API changes.

## 1.0.0 - 2026-08-21

Sidereon 1.0.0 across every interface; additions arrive without breaking
existing callers from here.

### Added

- Exact-cache single-flight opens over the C ABI: options struct, open
  discriminant, opaque owner heartbeat/publish/release, typed timeout.
- Window-scoped continuity verdicts (`sidereon_sp3_stencil_extent`,
  verdict JSON queries) and `sidereon_data_next_issue_due_json`.

### Changed

- Engine pinned to `sidereon-core` 1.0.0.

## 0.39.1 - 2026-08-11

### Fixed

- DTED terrain lookups compute the grid cell and intra-cell fraction in
  exact integer arithmetic (engine fix): the binary64 scaling product
  rounded away up to 4096 ULP of the fraction and could flip a
  coordinate strictly below a posting into the next cell's stencil.
  No API change; heights at dyadic-exact coordinates are byte-identical.

### Changed

- Engine pinned to `sidereon-core` 0.39.1.

## 0.39.0 - 2026-08-10

### Added

- `sidereon_mmap_terrain_from_path_attested`,
  `sidereon_precise_interpolant_artifact_from_path_attested`, digest
  provenance accessors, and `_verify` escalation across both mapped
  artifact readers, mirroring the engine's attested-open contract. The
  interpolant's claim/header mismatch maps to a typed status. The ABI
  smoke gate now compiles and runs a C program exercising the new
  surface.

### Changed

- Engine pinned to `sidereon-core` 0.39.0.

## 0.38.0 - 2026-08-09

### Changed

- `sidereon_terrain_store_open_path` and the precise-interpolant path
  opener now memory-map the file read-only instead of reading it into
  memory, so opening a 30+ GB terrain store no longer costs its size in
  process memory. No ABI change: existing callers get this by upgrading.

- Engine pinned to `sidereon-core` 0.38.0 with its `mmap` feature enabled.

## 0.37.0 - 2026-08-09

### Added

- `sidereon_sp3_check_continuity` attests that a parsed or merged product
  is physically continuous, writing the number of violations plus the
  counts of what was examined so a caller can tell "checked and clean"
  from "not checked". Two checks with different jobs: a physical
  earth-fixed speed gate whose bound is a true upper bound for the orbit
  class, so it cannot false-positive and catches gross corruption; and a
  hold-out interpolation residual, which supplies the sensitivity a speed
  gate structurally cannot - adjacent GNSS MEO epochs are hundreds of
  kilometres apart, so a metre-scale splice moves the implied speed by a
  fraction of a percent. Reports rather than refuses.

### Changed

- Engine pinned to `sidereon-core` 0.37.0.

## 0.36.3 - 2026-08-04

- Builds against `sidereon` and `sidereon-core` 0.36.3:
  `sidereon_data_newest_published_product_json` accepts AIUB whole-tree CSV
  listings whose unrelated object paths contain spaces instead of rejecting
  the entire live listing over one such row. Found by downstream 0.36.1
  verification. The C ABI is unchanged.

## 0.36.0 - 2026-08-04

- Adds the publication-lag resilience surface over core 0.36.0:
  `sidereon_data_predicted_ionex_line_candidates_json` (the opt-in CODE
  `P1`/`P2` cross-line walk for one map date - never a neighboring day's
  map, each candidate keeping its own line identity),
  `sidereon_data_newest_published_product_json` (closed listing-dialect
  detection: an unrecognizable body is an error status, never an empty
  result; `observed_at` is the archive-reported modification text,
  verbatim), and `sidereon_data_publication_listing_urls_json` (bounded, at
  most two URLs, newest directory first).
- Adds `SIDEREON_PRODUCT_PUBLISHER_WHU` and
  `SIDEREON_SOLUTION_CLASS_NEAR_REAL_TIME` for the Wuhan MGEX
  near-real-time orbit line (`wum_nrt`, hourly `WUM0MGXNRT` 02D/05M over
  anonymous FTP, archive-verified from 2024-07-03), which flows through the
  existing catalog surface.
- Builds against `sidereon` and `sidereon-core` 0.36.0. The positioning and
  orbit numerical kernels are unchanged.

## 0.35.0 - 2026-07-24

- RINEX observation QC now treats a source `INTERVAL` of zero as
  standards-compatible unavailable metadata. The default QC path reports the
  informational `OBS-H19`, infers cadence from regular epochs when possible,
  and otherwise reports an unresolved interval; an explicit zero, negative,
  or non-finite caller override remains an error.
- Negative parsed source cadence metadata is reported separately as `OBS-H20`
  and is likewise excluded from QC calculations. Non-finite RINEX text remains
  a parse error; programmatically constructed non-finite headers receive
  `OBS-H20` in the core.
- `sidereon_observation_qc_to_json` carries the compact core lint findings,
  including `OBS-H19` and `OBS-H20`.
- When interval repair is requested, it replaces an unavailable source
  `INTERVAL` with an inferred cadence, or removes the record when cadence
  cannot be resolved.
- Builds against `sidereon` and `sidereon-core` 0.35.0. The C ABI and
  positioning/orbit numerical kernels are unchanged.

## 0.34.0 - 2026-07-21

- Adds `sidereon_data_supported_samples`, exposing the core's complete date-
  and issue-aware cadence set through the standard caller-buffer/count
  contract. Product constructors enforce the same set, including the GFZ
  ultra-rapid overlap and ESA ultra-rapid issue transition.
- Adds `sidereon_data_sp3_content_start_convention`, returning a typed
  filename/content epoch relationship and signed offset with strict issue
  validation. Historical GFZ ultra-rapid identity-derived exact requests now
  inherit the cataloged one-day content-start offset, including across a GPS
  week boundary.
- Exact SP3 loading now inherits the core's complete-record terminal
  validation: standards-compatible ASCII-space padding and LF/CRLF endings are
  accepted, while malformed, missing, premature, or followed-by-data `EOF`
  records still fail closed. The generated C fixture drives the shared
  cross-interface corpus through `sidereon_sp3_load_exact`; the ABI and
  numerical behavior are unchanged.
- Caller-built exact identities now reject a span that is syntactically valid
  but not cataloged for that product family. This is an integrity-policy change
  only; the C ABI and numerical calculations are unchanged.
- Builds against `sidereon` and `sidereon-core` 0.34.0.

## 0.33.1 - 2026-07-20

- CI now regenerates and compares the public header, then compiles, links, and
  runs the focused 0.33 data-distribution and exact-SP3 C ABI programs on Linux
  and macOS.
- Adds date-aware IGS combined-final SP3 identities and CDDIS locations across
  the legacy `.sp3.Z` and current long-filename `.SP3.gz` eras, plus current
  direct-BKG locations, while preserving IGS broadcast-navigation derivation.
  Historical direct-BKG layout remains explicitly unsupported.
- Appends `SIDEREON_ARCHIVE_COMPRESSION_UNIX_COMPRESS` without changing the
  existing archive-compression discriminants.
- Adds product-aware solution classification and date-aware default-cadence
  queries, including the published GFZ rapid and ultra-rapid cadence changes
  and the issue-sensitive ESA ultra-rapid transition.
- Rejects SP3/clock dates before each evidenced family start, including the
  CODE ultra long-name boundary, and rejects unmodeled pre-week-2238 CDDIS
  long-name SP3/IONEX locations. ESA `ESA0MGNFIN` final SP3 remains direct-only
  instead of being substituted at CDDIS.
- Adds owned exact-SP3 requests, exact parse/validation with half-open or
  inclusive coverage reporting, and accessors for the declared line-1 epoch
  count and start. The legacy `sidereon_sp3_load` remains permissive.
- Inherits product-specific CODE HTTPS routes and fail-closed rejection of
  unsupported center/product combinations from the 0.33.1 core.
- Builds against `sidereon` and `sidereon-core` 0.33.1 and
  `trust-region-least-squares` 0.9.2.

## 0.32.0 - 2026-07-18

- Adds `sidereon_navcen_parse_at` with owned assessment metadata and NANU
  provenance accessors, plus `sidereon_constellation_build_at`, for explicit UTC
  NAVCEN usability evaluation. Parsed forecast intervals are half-open;
  malformed timing is reported and does not invent an outage.
- The time-aware path recognizes active `UNUSUFN` notices as immediately
  unusable while retaining the legacy entry point's historical behavior.
- Keeps `sidereon_constellation_build` ABI and clock-free behavior unchanged.
- Builds against `sidereon` and `sidereon-core` 0.32.0.

## 0.31.2 - 2026-07-16

- Returns the complete merged-SP3 identity through an owned result handle,
  including canonical contributors and ordered precedence contributors.
- Uses validated fixed-width integers for every nested identity selector and
  presence flag crossing the C ABI, rejecting invalid values without undefined
  behavior.
- Adds the shared literal provenance fixture and builds against `sidereon` and
  `sidereon-core` 0.31.2.

## 0.31.0 - 2026-07-16

- Adds `sidereon_sp3_merge_input_identity`, which validates complete exact SP3
  artifact records plus the full merge policy and returns the shared versioned
  stable identity. Incomplete, malformed, mismatched, duplicate, or non-SP3
  records fail closed.
- Builds against `sidereon` and `sidereon-core` 0.31.0.

## 0.30.0 - 2026-07-16

- Adds the complete analysis-center and parsed-format-version fields to
  `SidereonProductIdentity`, plus public canonical cache-key derivation.
- Adds native exact-cache handles with bounded cross-process lock ownership,
  locked and unlocked digest-verified reads, immutable atomic publication,
  abandoned-entry cleanup, and authenticated byte/path/entry-id accessors.
- Adds `SIDEREON_STATUS_TIMEOUT` so a bounded cache-lock wait is not reported as
  an invalid argument.
- This is an intentional C ABI version advance because
  `SidereonProductIdentity` grows to retain the complete exact identity.
- Builds against `sidereon` and `sidereon-core` 0.30.0.

## 0.29.2 - 2026-07-16

- Adds `sidereon_data_validate_exact_product_set`, a fail-closed gate for a
  declared exact identity inventory. Empty declarations, duplicates, missing
  products, and undeclared products are rejected.
- Preserves prediction-tier identity during exact-set comparison. SP3
  observed/predicted timing remains available from the parser's authoritative
  record-flag summary.
- Builds against `sidereon` and `sidereon-core` 0.29.2.

## 0.29.1 - 2026-07-15

- Derives CODE predicted IONEX P1 and P2 direct locations from their current
  official tier-specific HTTPS directories, including identity-year rollover.
- Keeps same-filename P1 and P2 exact product cache keys distinct.
- Builds against `sidereon` and `sidereon-core` 0.29.1.

## 0.29.0 - 2026-07-15

- Adds pure exact GNSS product identity and explicit distribution-location
  derivation for direct archives, NASA CDDIS/Earthdata, local files, and
  in-memory input. The C library performs no hidden network or credential IO.
- Builds against `sidereon` and `sidereon-core` 0.29.0.

## 0.28.1 - 2026-07-15

- Builds against `sidereon` and `sidereon-core` 0.28.1, inheriting the repaired
  official HTTPS source for CODE ultra-rapid products and the symmetric RTK
  candidate-selection fixes.

## 0.28.0 - 2026-07-13

- Adds per-cell SP3 precedence, optional deterministic outlier rejection,
  clock-outlier report access, and observed/predicted epoch summaries.
- Builds against `sidereon` and `sidereon-core` 0.28.0.

## 0.27.1 - 2026-07-13

- Builds against `sidereon` and `sidereon-core` 0.27.1.
- Fixes LAMBDA integer least-squares searches with finite ambiguities outside
  the `int64_t` output domain: they now return
  `SIDEREON_STATUS_INVALID_ARGUMENT` instead of a successful result containing
  saturated integers and non-finite scores.

## 0.27.0 - 2026-07-12

- Builds against `sidereon` and `sidereon-core` 0.27.0.
- Adds `sidereon_geoid_grid_from_proj_egm96_gtx` for PROJ's public EGM96
  15-arcminute GTX grid.
- Adds `sidereon_geoid_grid_undulation_proj_rad` with an explicit
  fused-versus-separately-rounded arithmetic selector and typed coordinate
  error detail. Existing geoid lookup functions retain their previous bits.

## 0.26.1 - 2026-07-12

- Builds against `sidereon` and `sidereon-core` 0.26.1.
- Fixes a process/VM denial of service when parsing malicious RINEX 2
  observation input with an oversized declared epoch satellite count. C binding
  releases 0.11.1 through 0.26.0 are affected; upgrade to 0.26.1 or later.

## 0.26.0 - 2026-07-12

- Builds against `sidereon` and `sidereon-core` 0.26.0.
- Removes the unsound sequential RTK innovation-screen interface together with
  `SidereonRtkInnovationScreen`, its epoch accessor, and the three corresponding
  fields in `SidereonRtkArcUpdateOptions`. This is an intentional breaking ABI
  change matching the core 0.26.0 removal.
- Inherits the core fix that keeps near-polar TEC coordinates finite.
