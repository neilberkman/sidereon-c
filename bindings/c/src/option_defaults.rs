//! Init functions of the option structs that had none. Each writes the values
//! of the engine's own default.

use super::*;
use crate::covariance::*;
use crate::fusion::*;
use crate::geodesic::*;
use crate::geodetic_time_series::*;
use crate::gnss_almanac::*;
use crate::igs_erp::*;
use crate::inertial::*;
use crate::moving::*;
use crate::nmea::*;
use crate::ntrip::*;
use crate::orbit_scoring::*;
use crate::ppp::*;
use crate::ppp_kinematic::*;
use crate::reduced::*;
use crate::rtk::*;
use crate::signal::*;
use crate::spp::*;
use crate::tca::*;
use crate::tides::*;
use std::collections::BTreeMap;

unsafe fn write_defaults<T>(
    operation: &str,
    out: *mut T,
    value: impl FnOnce() -> T,
) -> SidereonStatus {
    ffi_boundary(operation, SidereonStatus::Panic, || {
        c_try!(require_uninit_out(out, operation, "out")).write(value());
        SidereonStatus::Ok
    })
}

fn rtklib_spp_inputs() -> SidereonRtklibSppInputs {
    let defaults = SolveInputs::default();
    SidereonRtklibSppInputs {
        observations: ptr::null(),
        observation_count: 0,
        initial_position_m: [0.0; 3],
        ionosphere: defaults.corrections.ionosphere,
        troposphere: defaults.corrections.troposphere,
        klobuchar_alpha: defaults.klobuchar.alpha,
        klobuchar_beta: defaults.klobuchar.beta,
        pseudorange_code: pseudorange_code_to_c(defaults.pseudorange_code),
    }
}

fn spp_placement_options() -> SidereonSppPlacementOptionsV1 {
    let none = BTreeMap::new();
    let defaults = sidereon_core::positioning::SppPlacementOptions::new(&none);
    SidereonSppPlacementOptionsV1 {
        pseudoranges: ptr::null(),
        count: 0,
        beidou_if_bias_corrected: u8::from(defaults.beidou_if_bias_corrected),
    }
}

fn tca_pc_options() -> SidereonTcaPcOptions {
    SidereonTcaPcOptions {
        hard_body_radius_km: 0.0,
        method: default_pc_method(),
        use_default_covariance: true,
        primary_covariance_km2: core_tca::DEFAULT_TCA_POSITION_COVARIANCE_KM2,
        secondary_covariance_km2: core_tca::DEFAULT_TCA_POSITION_COVARIANCE_KM2,
    }
}

fn tca_force_options() -> SidereonTcaForceOptions {
    SidereonTcaForceOptions {
        force_components: crate::ephemeris::default_force_model_components(),
        gravity_tide_system: SidereonGravityTideSystem::TideFree as u32,
        solar_shadow: ptr::null(),
        earth_radiation_pressure: ptr::null(),
    }
}

fn covariance_propagation_options() -> SidereonCovariancePropagationOptions {
    let defaults = sidereon_core::astro::propagator::CovariancePropagationOptions::default();
    let frame = match defaults.output_frame {
        sidereon_core::astro::propagator::CovarianceFrame::Rtn => SidereonCovarianceFrame::Rtn,
        _ => SidereonCovarianceFrame::Inertial,
    } as u32;
    SidereonCovariancePropagationOptions {
        input_frame: frame,
        output_frame: frame,
        process_noise: SidereonProcessNoise {
            kind: SidereonProcessNoiseKind::None as u32,
            q_radial_km2_s3: 0.0,
            q_transverse_km2_s3: 0.0,
            q_normal_km2_s3: 0.0,
        },
    }
}

fn rtk_float_config() -> SidereonRtkFloatConfig {
    SidereonRtkFloatConfig {
        epochs: ptr::null(),
        epoch_count: 0,
        base_ecef_m: [0.0; 3],
        ambiguity_ids: ptr::null(),
        ambiguity_id_count: 0,
        model: default_rtk_measurement_model(),
        receiver_antenna: ptr::null(),
        initial_baseline_m: [0.0; 3],
        options: default_rtk_float_options(),
    }
}

fn rtk_fixed_config() -> SidereonRtkFixedConfig {
    SidereonRtkFixedConfig {
        epochs: ptr::null(),
        epoch_count: 0,
        base_ecef_m: [0.0; 3],
        ambiguity_ids: ptr::null(),
        ambiguity_id_count: 0,
        ambiguity_satellites: ptr::null(),
        ambiguity_satellite_count: 0,
        wavelengths_m: ptr::null(),
        wavelength_count: 0,
        offsets_m: ptr::null(),
        offset_count: 0,
        model: default_rtk_measurement_model(),
        receiver_antenna: ptr::null(),
        float_options: default_rtk_float_options(),
        fixed_options: default_rtk_fixed_options(),
        residual_options: default_rtk_residual_options(),
        float_only_systems: ptr::null(),
        float_only_system_count: 0,
        initial_baseline_m: [0.0; 3],
    }
}

fn moving_baseline_config() -> SidereonMovingBaselineConfig {
    let model = default_rtk_measurement_model();
    let defaults = MovingBaselineOpts::new(
        rtk_model_from_c("moving_baseline_config", &model).expect("the default model is valid"),
    );
    SidereonMovingBaselineConfig {
        epochs: ptr::null(),
        epoch_count: 0,
        model,
        float_options: default_rtk_float_options(),
        fixed_options: default_rtk_fixed_options(),
        initial_baseline_m: defaults.initial_baseline_m,
        warm_start: defaults.warm_start,
        receiver_antenna: ptr::null(),
    }
}

fn inertial_imu_model() -> SidereonInertialImuModel {
    let bias = sidereon_core::inertial::ImuBias::default();
    let calibration = sidereon_core::inertial::ImuCalibration::default();
    SidereonInertialImuModel {
        accel_bias_mps2: bias.accel_mps2,
        gyro_bias_rps: bias.gyro_rps,
        accel_scale_misalignment: inertial_mat3_to_c(calibration.accel_scale_misalignment),
        gyro_scale_misalignment: inertial_mat3_to_c(calibration.gyro_scale_misalignment),
    }
}

fn inertial_simulation_options() -> SidereonInertialSimulationOptions {
    let defaults = sidereon_core::inertial::ImuSimulationOptions::default();
    SidereonInertialSimulationOptions {
        output: match defaults.output {
            sidereon_core::inertial::ImuSimulationOutput::Rate => 0,
            sidereon_core::inertial::ImuSimulationOutput::Increment => 1,
        },
        seed: defaults.seed,
        initial_accel_bias_mps2: defaults.initial_bias.accel_mps2,
        initial_gyro_bias_rps: defaults.initial_bias.gyro_rps,
        accel_scale_misalignment: inertial_mat3_to_c(defaults.calibration.accel_scale_misalignment),
        gyro_scale_misalignment: inertial_mat3_to_c(defaults.calibration.gyro_scale_misalignment),
        has_rate_random_walk: defaults.rate_random_walk.is_some(),
        accel_random_walk_mps2_sqrt_s: 0.0,
        gyro_random_walk_rps_sqrt_s: 0.0,
    }
}

fn geodesic_polygon_options() -> SidereonGeodesicPolygonOptionsV1 {
    let defaults = sidereon_core::geodesic::GeodesicPolygonOptions::default();
    SidereonGeodesicPolygonOptionsV1 {
        reverse: u8::from(defaults.reverse),
        signed_area: u8::from(defaults.signed),
    }
}

fn geodetic_trajectory_model() -> SidereonGeodeticTrajectoryModel {
    let defaults = sidereon_core::geodetic_time_series::TrajectoryModel::default();
    SidereonGeodeticTrajectoryModel {
        has_reference_epoch_year: defaults.reference_epoch_year.is_some(),
        reference_epoch_year: defaults.reference_epoch_year.unwrap_or(0.0),
        include_annual: defaults.include_annual,
        include_semiannual: defaults.include_semiannual,
        offset_epochs_year: ptr::null(),
        offset_count: 0,
    }
}

fn gnss_almanac_parse_options() -> SidereonGnssAlmanacParseOptionsV1 {
    let defaults = sidereon_core::gnss_almanac::AlmanacParseOptions::default();
    SidereonGnssAlmanacParseOptionsV1 {
        default_system: gnss_system_to_c(defaults.default_system) as u32,
        auto_detect_qzss_prns: u8::from(defaults.auto_detect_qzss_prns),
        rollover_modulus: defaults.rollover_modulus,
    }
}

fn igs_erp_eval_options() -> SidereonIgsErpEvalOptionsV1 {
    use sidereon_core::igs_erp::{ErpEvalOptions, ErpOutOfRangePolicy, ErpZonalTidePolicy};
    let defaults = ErpEvalOptions::default();
    SidereonIgsErpEvalOptionsV1 {
        restore_zonal_tides: u8::from(
            defaults.zonal_tide_policy == ErpZonalTidePolicy::RestoreIers2010,
        ),
        extrapolate: u8::from(
            defaults.out_of_range_policy == ErpOutOfRangePolicy::ExtrapolateRtklib,
        ),
    }
}

fn nmea_parse_options() -> SidereonNmeaParseOptionsV1 {
    let defaults = sidereon_core::nmea::NmeaParseOptions::default();
    SidereonNmeaParseOptionsV1 {
        allow_proprietary: u8::from(defaults.allow_proprietary),
        require_checksum: u8::from(defaults.require_checksum),
    }
}

fn ntrip_config() -> SidereonNtripConfig {
    let defaults = sidereon_core::ntrip::NtripConfig::default();
    SidereonNtripConfig {
        host: ptr::null(),
        port: defaults.port,
        mountpoint: ptr::null(),
        version: ntrip_version_to_c(defaults.version),
        has_credentials: false,
        username: ptr::null(),
        password: ptr::null(),
        user_agent_product: ptr::null(),
        has_gga_interval_s: defaults.gga_interval_s.is_some(),
        gga_interval_s: defaults.gga_interval_s.unwrap_or(0.0),
    }
}

fn acquisition_options() -> SidereonAcquisitionOptions {
    let defaults = sidereon_core::signal::AcquisitionOptions::default();
    SidereonAcquisitionOptions {
        sample_rate_hz: defaults.sample_rate_hz,
        doppler_min_hz: defaults.doppler_min_hz,
        doppler_max_hz: defaults.doppler_max_hz,
        doppler_step_hz: defaults.doppler_step_hz,
    }
}

fn correlate_options() -> SidereonCorrelateOptions {
    let defaults = sidereon_core::signal::CorrelateOptions::default();
    SidereonCorrelateOptions {
        sample_rate_hz: defaults.sample_rate_hz,
        doppler_hz: defaults.doppler_hz,
        code_phase_chips: defaults.code_phase_chips,
        code_doppler_hz: defaults.code_doppler_hz,
    }
}

fn replica_options() -> SidereonReplicaOptions {
    let defaults = sidereon_core::signal::ReplicaOptions::one_code_period();
    SidereonReplicaOptions {
        sample_rate_hz: defaults.sample_rate_hz,
        num_samples: defaults.num_samples,
        code_phase_chips: defaults.code_phase_chips,
        code_doppler_hz: defaults.code_doppler_hz,
    }
}

fn no_ocean_loading() -> SidereonOceanLoadingBlq {
    SidereonOceanLoadingBlq {
        amplitude_m: [[0.0; SIDEREON_PPP_OCEAN_CONSTITUENTS]; 3],
        phase_deg: [[0.0; SIDEREON_PPP_OCEAN_CONSTITUENTS]; 3],
    }
}

fn station_tide_options() -> SidereonStationTideOptions {
    let defaults = sidereon_core::tides::StationDisplacementOptions::default();
    SidereonStationTideOptions {
        solid_earth_tide: defaults.solid_earth_tide,
        pole_tide: defaults.pole_tide,
        has_ocean_loading: false,
        ocean_loading: no_ocean_loading(),
        constants: sidereon_station_tide_constants_default() as u32,
        validity_mode: SidereonStationTideValidityMode::Strict as u32,
    }
}

fn ppp_corrections_options() -> SidereonPppCorrectionsOptions {
    let defaults = PppCorrectionsOptions::new();
    SidereonPppCorrectionsOptions {
        solid_earth_tide: defaults.solid_earth_tide,
        has_pole_tide: false,
        pole_tide: SidereonPoleTideOptions {
            xp_arcsec: 0.0,
            yp_arcsec: 0.0,
        },
        has_ocean_loading: false,
        ocean_loading: no_ocean_loading(),
        phase_windup: defaults.phase_windup,
        has_satellite_antenna: false,
        satellite_antenna: ptr::null(),
        has_code_bias: false,
        code_bias: ptr::null(),
        code_bias_system_pairs: ptr::null(),
        code_bias_system_pair_count: 0,
        code_bias_satellite_pairs: ptr::null(),
        code_bias_satellite_pair_count: 0,
        has_code_bias_clock_reference: false,
        code_bias_clock_reference_pairs: ptr::null(),
        code_bias_clock_reference_pair_count: 0,
    }
}

fn ppp_float_config() -> SidereonPppFloatConfig {
    SidereonPppFloatConfig {
        epochs: ptr::null(),
        epoch_count: 0,
        initial_state: SidereonPppFloatState {
            position_m: [0.0; 3],
            clocks_m: ptr::null(),
            clock_count: 0,
            ambiguities_m: ptr::null(),
            ambiguity_count: 0,
            ztd_m: 0.0,
            tropo_gradient_north_m: 0.0,
            tropo_gradient_east_m: 0.0,
        },
        weights: default_ppp_measurement_weights(),
        tropo: default_ppp_troposphere_options(),
        corrections: default_ppp_range_corrections(),
        options: default_ppp_float_options(),
        has_elevation_cutoff_deg: false,
        elevation_cutoff_deg: 0.0,
        residual_screen: false,
    }
}

fn ppp_fixed_config() -> SidereonPppFixedConfig {
    SidereonPppFixedConfig {
        epochs: ptr::null(),
        epoch_count: 0,
        weights: default_ppp_measurement_weights(),
        tropo: default_ppp_troposphere_options(),
        corrections: default_ppp_range_corrections(),
        options: default_ppp_float_options(),
        has_elevation_cutoff_deg: false,
        elevation_cutoff_deg: 0.0,
        ambiguity: default_ppp_fixed_ambiguity_options(),
    }
}

fn ppp_kinematic_motion_model() -> SidereonPppKinematicMotionModel {
    use sidereon_core::precise_positioning::KinematicMotionModel;
    let (kind, velocity_m_s) = match KinematicMotionModel::default() {
        KinematicMotionModel::Hold => (SidereonPppKinematicMotionModelKind::Hold, [0.0; 3]),
        KinematicMotionModel::ConstantVelocity { velocity_m_s } => (
            SidereonPppKinematicMotionModelKind::ConstantVelocity,
            velocity_m_s,
        ),
    };
    SidereonPppKinematicMotionModel {
        kind: kind as u32,
        velocity_m_s,
    }
}

fn sp3_frame_reconciliation_options() -> SidereonSp3FrameReconciliationOptions {
    let defaults = sidereon_core::ephemeris::Sp3FrameReconciliationOptions::default();
    SidereonSp3FrameReconciliationOptions {
        asserted_equivalent_label_sets: ptr::null(),
        label_set_count: 0,
        helmert: defaults.helmert,
    }
}

/// Fill *out with the engine's defaults: the robust weighting defaults.
///
/// Safety: out must point to writable storage for a SidereonSppRobustConfig.
#[no_mangle]
pub unsafe extern "C" fn sidereon_spp_robust_config_init(
    out: *mut SidereonSppRobustConfig,
) -> SidereonStatus {
    write_defaults(
        "sidereon_spp_robust_config_init",
        out,
        default_robust_config,
    )
}

/// Fill *out with the engine's defaults: the default solution limits, stated,
/// and no coarse search.
///
/// Safety: out must point to writable storage for a SidereonSppSolvePolicy.
#[no_mangle]
pub unsafe extern "C" fn sidereon_spp_solve_policy_init(
    out: *mut SidereonSppSolvePolicy,
) -> SidereonStatus {
    write_defaults("sidereon_spp_solve_policy_init", out, default_solve_policy)
}

/// Fill *out with limits that accept every solution with a finite position, finite
/// residuals and full-rank geometry. In a SidereonSppSolvePolicy with
/// use_validation_options true they switch the default limits off.
///
/// Safety: out must point to writable storage for a SidereonSppValidationOptions.
#[no_mangle]
pub unsafe extern "C" fn sidereon_spp_validation_options_none(
    out: *mut SidereonSppValidationOptions,
) -> SidereonStatus {
    write_defaults("sidereon_spp_validation_options_none", out, || {
        validation_options_to_c(&SolutionValidationOptions::none())
    })
}

/// Fill *out with the options of a GGA sentence for a caster that asks for the
/// rover's position: talker "GP", quality 1, 10 satellites, HDOP 1 and 7 decimals of
/// a minute. The time and the position are NaN and have to be set; the sentence is
/// refused otherwise.
///
/// Safety: out must point to writable storage for a SidereonNmeaGgaOptions.
#[no_mangle]
pub unsafe extern "C" fn sidereon_nmea_gga_options_init(
    out: *mut SidereonNmeaGgaOptions,
) -> SidereonStatus {
    write_defaults("sidereon_nmea_gga_options_init", out, || {
        SidereonNmeaGgaOptions {
            talker: [b'G' as c_char, b'P' as c_char, 0],
            utc_seconds_of_day: f64::NAN,
            position: SidereonGeodetic {
                lat_rad: f64::NAN,
                lon_rad: f64::NAN,
                height_m: f64::NAN,
            },
            quality: 1,
            satellites_used: 10,
            hdop: 1.0,
            coordinate_decimals: 7,
        }
    })
}

/// Fill *out with the engine's defaults: no observations, both corrections on
/// and the single-frequency code. The GPS set is not stated, so a solve takes that of the
/// navigation product.
///
/// Safety: out must point to writable storage for a SidereonRtklibSppInputs.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtklib_spp_inputs_init(
    out: *mut SidereonRtklibSppInputs,
) -> SidereonStatus {
    write_defaults("sidereon_rtklib_spp_inputs_init", out, rtklib_spp_inputs)
}

/// Fill *out with the engine's defaults: no pseudoranges and the usual code
/// bias corrections.
///
/// Safety: out must point to writable storage for a SidereonSppPlacementOptionsV1.
#[no_mangle]
pub unsafe extern "C" fn sidereon_spp_placement_options_v1_init(
    out: *mut SidereonSppPlacementOptionsV1,
) -> SidereonStatus {
    write_defaults(
        "sidereon_spp_placement_options_v1_init",
        out,
        spp_placement_options,
    )
}

/// Fill *out with the engine's defaults: the default method and covariance.
/// hard_body_radius_km is left at 0, which a solve refuses.
///
/// Safety: out must point to writable storage for a SidereonTcaPcOptions.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tca_pc_options_init(
    out: *mut SidereonTcaPcOptions,
) -> SidereonStatus {
    write_defaults("sidereon_tca_pc_options_init", out, tca_pc_options)
}

/// Fill *out with the engine's defaults: the values of
/// sidereon_tca_propagated_covariance_pc_options_v2_init. hard_body_radius_km
/// and the covariances are left at 0.
///
/// Safety: out must point to writable storage for a SidereonTcaPropagatedCovariancePcOptions.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tca_propagated_covariance_pc_options_init(
    out: *mut SidereonTcaPropagatedCovariancePcOptions,
) -> SidereonStatus {
    write_defaults(
        "sidereon_tca_propagated_covariance_pc_options_init",
        out,
        default_tca_propagated_covariance_pc_options,
    )
}

/// Fill *out with the engine's defaults: two-body gravity alone, in the tide-
/// free system.
///
/// Safety: out must point to writable storage for a SidereonTcaForceOptions.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tca_force_options_init(
    out: *mut SidereonTcaForceOptions,
) -> SidereonStatus {
    write_defaults("sidereon_tca_force_options_init", out, tca_force_options)
}

/// Fill *out with the engine's defaults: two-body gravity alone; the values
/// beside a flag that is off are used once the flag is set.
///
/// Safety: out must point to writable storage for a SidereonForceModelComponents.
#[no_mangle]
pub unsafe extern "C" fn sidereon_force_model_components_init(
    out: *mut SidereonForceModelComponents,
) -> SidereonStatus {
    write_defaults(
        "sidereon_force_model_components_init",
        out,
        crate::ephemeris::default_force_model_components,
    )
}

/// Fill *out with the engine's defaults: inertial frames and no process noise.
///
/// Safety: out must point to writable storage for a SidereonCovariancePropagationOptions.
#[no_mangle]
pub unsafe extern "C" fn sidereon_covariance_propagation_options_init(
    out: *mut SidereonCovariancePropagationOptions,
) -> SidereonStatus {
    write_defaults(
        "sidereon_covariance_propagation_options_init",
        out,
        covariance_propagation_options,
    )
}

/// Fill *out with the engine's defaults: the values of
/// sidereon_rtk_wide_lane_fixed_arc_config_init.
///
/// Safety: out must point to writable storage for a SidereonRtkWideLaneOptions.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_wide_lane_options_init(
    out: *mut SidereonRtkWideLaneOptions,
) -> SidereonStatus {
    write_defaults(
        "sidereon_rtk_wide_lane_options_init",
        out,
        default_rtk_wide_lane_options,
    )
}

/// Fill *out with the engine's defaults: the detector defaults and the policy
/// of sidereon_rtk_wide_lane_fixed_arc_config_init.
///
/// Safety: out must point to writable storage for a SidereonRtkDualCycleSlipConfig.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_dual_cycle_slip_config_init(
    out: *mut SidereonRtkDualCycleSlipConfig,
) -> SidereonStatus {
    write_defaults(
        "sidereon_rtk_dual_cycle_slip_config_init",
        out,
        default_rtk_dual_cycle_slip_config,
    )
}

/// Fill *out with the engine's defaults: the values of
/// sidereon_rtk_wide_lane_fixed_arc_config_init. base_m is left at 0.
///
/// Safety: out must point to writable storage for a SidereonRtkWideLaneArcConfig.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_wide_lane_arc_config_init(
    out: *mut SidereonRtkWideLaneArcConfig,
) -> SidereonStatus {
    write_defaults(
        "sidereon_rtk_wide_lane_arc_config_init",
        out,
        default_rtk_wide_lane_arc_config,
    )
}

/// Fill *out with the engine's defaults: the values of
/// sidereon_rtk_wide_lane_fixed_arc_config_init. base_m is left at 0.
///
/// Safety: out must point to writable storage for a SidereonRtkIonosphereFreeArcConfig.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_ionosphere_free_arc_config_init(
    out: *mut SidereonRtkIonosphereFreeArcConfig,
) -> SidereonStatus {
    write_defaults(
        "sidereon_rtk_ionosphere_free_arc_config_init",
        out,
        default_rtk_ionosphere_free_arc_config,
    )
}

/// Fill *out with the engine's defaults: every stage off.
///
/// Safety: out must point to writable storage for a SidereonRtkArcPreprocessing.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_arc_preprocessing_init(
    out: *mut SidereonRtkArcPreprocessing,
) -> SidereonStatus {
    write_defaults(
        "sidereon_rtk_arc_preprocessing_init",
        out,
        default_rtk_arc_preprocessing,
    )
}

/// Fill *out with the engine's defaults: the model, prior and update defaults.
/// base_m and the ambiguity maps are left empty.
///
/// Safety: out must point to writable storage for a SidereonRtkArcConfig.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_arc_config_init(
    out: *mut SidereonRtkArcConfig,
) -> SidereonStatus {
    write_defaults("sidereon_rtk_arc_config_init", out, default_rtk_arc_config)
}

/// Fill *out with the engine's defaults: the arc and solve defaults. base_m and
/// the ambiguity maps are left empty.
///
/// Safety: out must point to writable storage for a SidereonRtkStaticArcConfig.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_static_arc_config_init(
    out: *mut SidereonRtkStaticArcConfig,
) -> SidereonStatus {
    write_defaults(
        "sidereon_rtk_static_arc_config_init",
        out,
        default_rtk_static_arc_config,
    )
}

/// Fill *out with the engine's defaults: the model and solve defaults. The
/// epochs, base and ambiguities are left empty.
///
/// Safety: out must point to writable storage for a SidereonRtkFloatConfig.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_float_config_init(
    out: *mut SidereonRtkFloatConfig,
) -> SidereonStatus {
    write_defaults("sidereon_rtk_float_config_init", out, rtk_float_config)
}

/// Fill *out with the engine's defaults: the model and solve defaults. The
/// epochs, base and ambiguities are left empty.
///
/// Safety: out must point to writable storage for a SidereonRtkFixedConfig.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_fixed_config_init(
    out: *mut SidereonRtkFixedConfig,
) -> SidereonStatus {
    write_defaults("sidereon_rtk_fixed_config_init", out, rtk_fixed_config)
}

/// Fill *out with the engine's defaults: the model and solve defaults and a
/// warm start. The epochs are left empty.
///
/// Safety: out must point to writable storage for a SidereonMovingBaselineConfig.
#[no_mangle]
pub unsafe extern "C" fn sidereon_moving_baseline_config_init(
    out: *mut SidereonMovingBaselineConfig,
) -> SidereonStatus {
    write_defaults(
        "sidereon_moving_baseline_config_init",
        out,
        moving_baseline_config,
    )
}

/// Fill *out with the engine's defaults: the default coning correction.
///
/// Safety: out must point to writable storage for a SidereonFusionMechanizationConfig.
#[no_mangle]
pub unsafe extern "C" fn sidereon_fusion_mechanization_config_init(
    out: *mut SidereonFusionMechanizationConfig,
) -> SidereonStatus {
    write_defaults("sidereon_fusion_mechanization_config_init", out, || {
        SidereonFusionMechanizationConfig {
            coning_correction: default_coning_correction(),
        }
    })
}

/// Fill *out with the engine's defaults: no bias, scale or misalignment.
///
/// Safety: out must point to writable storage for a SidereonInertialImuModel.
#[no_mangle]
pub unsafe extern "C" fn sidereon_inertial_imu_model_init(
    out: *mut SidereonInertialImuModel,
) -> SidereonStatus {
    write_defaults("sidereon_inertial_imu_model_init", out, inertial_imu_model)
}

/// Fill *out with the engine's defaults: the default output, seed and an ideal
/// IMU.
///
/// Safety: out must point to writable storage for a SidereonInertialSimulationOptions.
#[no_mangle]
pub unsafe extern "C" fn sidereon_inertial_simulation_options_init(
    out: *mut SidereonInertialSimulationOptions,
) -> SidereonStatus {
    write_defaults(
        "sidereon_inertial_simulation_options_init",
        out,
        inertial_simulation_options,
    )
}

/// Fill *out with the engine's defaults: the default orientation and signed
/// area.
///
/// Safety: out must point to writable storage for a SidereonGeodesicPolygonOptionsV1.
#[no_mangle]
pub unsafe extern "C" fn sidereon_geodesic_polygon_options_v1_init(
    out: *mut SidereonGeodesicPolygonOptionsV1,
) -> SidereonStatus {
    write_defaults(
        "sidereon_geodesic_polygon_options_v1_init",
        out,
        geodesic_polygon_options,
    )
}

/// Fill *out with the engine's defaults: the default seasonal terms and no
/// offsets.
///
/// Safety: out must point to writable storage for a SidereonGeodeticTrajectoryModel.
#[no_mangle]
pub unsafe extern "C" fn sidereon_geodetic_trajectory_model_init(
    out: *mut SidereonGeodeticTrajectoryModel,
) -> SidereonStatus {
    write_defaults(
        "sidereon_geodetic_trajectory_model_init",
        out,
        geodetic_trajectory_model,
    )
}

/// Fill *out with the engine's defaults: the default system, QZSS detection and
/// week rollover.
///
/// Safety: out must point to writable storage for a SidereonGnssAlmanacParseOptionsV1.
#[no_mangle]
pub unsafe extern "C" fn sidereon_gnss_almanac_parse_options_v1_init(
    out: *mut SidereonGnssAlmanacParseOptionsV1,
) -> SidereonStatus {
    write_defaults(
        "sidereon_gnss_almanac_parse_options_v1_init",
        out,
        gnss_almanac_parse_options,
    )
}

/// Fill *out with the engine's defaults: the default tide and coverage
/// policies.
///
/// Safety: out must point to writable storage for a SidereonIgsErpEvalOptionsV1.
#[no_mangle]
pub unsafe extern "C" fn sidereon_igs_erp_eval_options_v1_init(
    out: *mut SidereonIgsErpEvalOptionsV1,
) -> SidereonStatus {
    write_defaults(
        "sidereon_igs_erp_eval_options_v1_init",
        out,
        igs_erp_eval_options,
    )
}

/// Fill *out with the engine's defaults: the parser defaults.
///
/// Safety: out must point to writable storage for a SidereonNmeaParseOptionsV1.
#[no_mangle]
pub unsafe extern "C" fn sidereon_nmea_parse_options_v1_init(
    out: *mut SidereonNmeaParseOptionsV1,
) -> SidereonStatus {
    write_defaults(
        "sidereon_nmea_parse_options_v1_init",
        out,
        nmea_parse_options,
    )
}

/// Fill *out with the engine's defaults: the default port, protocol version and
/// no credentials. host is left NULL, and a NULL user_agent_product selects the
/// product of the engine, which contains the engine version.
///
/// Safety: out must point to writable storage for a SidereonNtripConfig.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ntrip_config_init(
    out: *mut SidereonNtripConfig,
) -> SidereonStatus {
    write_defaults("sidereon_ntrip_config_init", out, ntrip_config)
}

/// Fill *out with the engine's defaults: the default sample rate and Doppler
/// search.
///
/// Safety: out must point to writable storage for a SidereonAcquisitionOptions.
#[no_mangle]
pub unsafe extern "C" fn sidereon_acquisition_options_init(
    out: *mut SidereonAcquisitionOptions,
) -> SidereonStatus {
    write_defaults(
        "sidereon_acquisition_options_init",
        out,
        acquisition_options,
    )
}

/// Fill *out with the engine's defaults: the default sample rate and no
/// offsets.
///
/// Safety: out must point to writable storage for a SidereonCorrelateOptions.
#[no_mangle]
pub unsafe extern "C" fn sidereon_correlate_options_init(
    out: *mut SidereonCorrelateOptions,
) -> SidereonStatus {
    write_defaults("sidereon_correlate_options_init", out, correlate_options)
}

/// Fill *out with the engine's defaults: one code period at the default sample
/// rate.
///
/// Safety: out must point to writable storage for a SidereonReplicaOptions.
#[no_mangle]
pub unsafe extern "C" fn sidereon_replica_options_init(
    out: *mut SidereonReplicaOptions,
) -> SidereonStatus {
    write_defaults("sidereon_replica_options_init", out, replica_options)
}

/// Fill *out with the engine's defaults: the default displacements and tide
/// constants, with strict validity.
///
/// Safety: out must point to writable storage for a SidereonStationTideOptions.
#[no_mangle]
pub unsafe extern "C" fn sidereon_station_tide_options_init(
    out: *mut SidereonStationTideOptions,
) -> SidereonStatus {
    write_defaults(
        "sidereon_station_tide_options_init",
        out,
        station_tide_options,
    )
}

/// Fill *out with the engine's defaults: every correction off.
///
/// Safety: out must point to writable storage for a SidereonPppCorrectionsOptions.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_corrections_options_init(
    out: *mut SidereonPppCorrectionsOptions,
) -> SidereonStatus {
    write_defaults(
        "sidereon_ppp_corrections_options_init",
        out,
        ppp_corrections_options,
    )
}

/// Fill *out with the engine's defaults: the weight, troposphere and solve
/// defaults. The epochs and initial state are left empty.
///
/// Safety: out must point to writable storage for a SidereonPppFloatConfig.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_float_config_init(
    out: *mut SidereonPppFloatConfig,
) -> SidereonStatus {
    write_defaults("sidereon_ppp_float_config_init", out, ppp_float_config)
}

/// Fill *out with the engine's defaults: the values of
/// sidereon_ppp_float_config_init and no residual ionosphere states.
///
/// Safety: out must point to writable storage for a SidereonPppFloatConfigV2.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_float_config_v2_init(
    out: *mut SidereonPppFloatConfigV2,
) -> SidereonStatus {
    write_defaults("sidereon_ppp_float_config_v2_init", out, || {
        SidereonPppFloatConfigV2 {
            legacy: ppp_float_config(),
            estimate_residual_ionosphere: false,
        }
    })
}

/// Fill *out with the engine's defaults: the weight, troposphere, solve and
/// ambiguity defaults. The epochs and ambiguity maps are left empty.
///
/// Safety: out must point to writable storage for a SidereonPppFixedConfig.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_fixed_config_init(
    out: *mut SidereonPppFixedConfig,
) -> SidereonStatus {
    write_defaults("sidereon_ppp_fixed_config_init", out, ppp_fixed_config)
}

/// Fill *out with the engine's defaults: the values of
/// sidereon_ppp_fixed_config_init and no residual ionosphere states.
///
/// Safety: out must point to writable storage for a SidereonPppFixedConfigV2.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_fixed_config_v2_init(
    out: *mut SidereonPppFixedConfigV2,
) -> SidereonStatus {
    write_defaults("sidereon_ppp_fixed_config_v2_init", out, || {
        SidereonPppFixedConfigV2 {
            legacy: ppp_fixed_config(),
            estimate_residual_ionosphere: false,
        }
    })
}

/// Fill *out with the engine's defaults: the default motion model.
///
/// Safety: out must point to writable storage for a SidereonPppKinematicMotionModel.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_kinematic_motion_model_init(
    out: *mut SidereonPppKinematicMotionModel,
) -> SidereonStatus {
    write_defaults(
        "sidereon_ppp_kinematic_motion_model_init",
        out,
        ppp_kinematic_motion_model,
    )
}

/// Fill *out with the engine's defaults: no override, which selects the solver
/// defaults.
///
/// Safety: out must point to writable storage for a SidereonReducedOrbitTrustRegionOptions.
#[no_mangle]
pub unsafe extern "C" fn sidereon_reduced_orbit_trust_region_options_init(
    out: *mut SidereonReducedOrbitTrustRegionOptions,
) -> SidereonStatus {
    write_defaults(
        "sidereon_reduced_orbit_trust_region_options_init",
        out,
        SidereonReducedOrbitTrustRegionOptions::default,
    )
}

/// Fill *out with the engine's defaults: no asserted labels and no Helmert
/// transforms.
///
/// Safety: out must point to writable storage for a SidereonSp3FrameReconciliationOptions.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sp3_frame_reconciliation_options_init(
    out: *mut SidereonSp3FrameReconciliationOptions,
) -> SidereonStatus {
    write_defaults(
        "sidereon_sp3_frame_reconciliation_options_init",
        out,
        sp3_frame_reconciliation_options,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    macro_rules! check_inits {
        ($(($init:ident, $ty:ty)),+ $(,)?) => {$({
            let mut value = std::mem::MaybeUninit::<$ty>::uninit();
            unsafe {
                assert_eq!($init(value.as_mut_ptr()), SidereonStatus::Ok);
                assert_eq!($init(ptr::null_mut()), SidereonStatus::NullPointer);
            }
        })+};
    }

    #[test]
    fn every_init_function_writes_and_refuses_null() {
        check_inits!(
            (sidereon_spp_robust_config_init, SidereonSppRobustConfig),
            (sidereon_spp_solve_policy_init, SidereonSppSolvePolicy),
            (sidereon_rtklib_spp_inputs_init, SidereonRtklibSppInputs),
            (
                sidereon_spp_placement_options_v1_init,
                SidereonSppPlacementOptionsV1
            ),
            (sidereon_tca_pc_options_init, SidereonTcaPcOptions),
            (
                sidereon_tca_propagated_covariance_pc_options_init,
                SidereonTcaPropagatedCovariancePcOptions
            ),
            (sidereon_tca_force_options_init, SidereonTcaForceOptions),
            (
                sidereon_force_model_components_init,
                SidereonForceModelComponents
            ),
            (
                sidereon_covariance_propagation_options_init,
                SidereonCovariancePropagationOptions
            ),
            (
                sidereon_rtk_wide_lane_options_init,
                SidereonRtkWideLaneOptions
            ),
            (
                sidereon_rtk_dual_cycle_slip_config_init,
                SidereonRtkDualCycleSlipConfig
            ),
            (
                sidereon_rtk_wide_lane_arc_config_init,
                SidereonRtkWideLaneArcConfig
            ),
            (
                sidereon_rtk_ionosphere_free_arc_config_init,
                SidereonRtkIonosphereFreeArcConfig
            ),
            (
                sidereon_rtk_arc_preprocessing_init,
                SidereonRtkArcPreprocessing
            ),
            (sidereon_rtk_arc_config_init, SidereonRtkArcConfig),
            (
                sidereon_rtk_static_arc_config_init,
                SidereonRtkStaticArcConfig
            ),
            (sidereon_rtk_float_config_init, SidereonRtkFloatConfig),
            (sidereon_rtk_fixed_config_init, SidereonRtkFixedConfig),
            (
                sidereon_moving_baseline_config_init,
                SidereonMovingBaselineConfig
            ),
            (
                sidereon_fusion_mechanization_config_init,
                SidereonFusionMechanizationConfig
            ),
            (sidereon_inertial_imu_model_init, SidereonInertialImuModel),
            (
                sidereon_inertial_simulation_options_init,
                SidereonInertialSimulationOptions
            ),
            (
                sidereon_geodesic_polygon_options_v1_init,
                SidereonGeodesicPolygonOptionsV1
            ),
            (
                sidereon_geodetic_trajectory_model_init,
                SidereonGeodeticTrajectoryModel
            ),
            (
                sidereon_gnss_almanac_parse_options_v1_init,
                SidereonGnssAlmanacParseOptionsV1
            ),
            (
                sidereon_igs_erp_eval_options_v1_init,
                SidereonIgsErpEvalOptionsV1
            ),
            (
                sidereon_nmea_parse_options_v1_init,
                SidereonNmeaParseOptionsV1
            ),
            (sidereon_ntrip_config_init, SidereonNtripConfig),
            (
                sidereon_acquisition_options_init,
                SidereonAcquisitionOptions
            ),
            (sidereon_correlate_options_init, SidereonCorrelateOptions),
            (sidereon_replica_options_init, SidereonReplicaOptions),
            (
                sidereon_station_tide_options_init,
                SidereonStationTideOptions
            ),
            (
                sidereon_ppp_corrections_options_init,
                SidereonPppCorrectionsOptions
            ),
            (sidereon_ppp_float_config_init, SidereonPppFloatConfig),
            (sidereon_ppp_float_config_v2_init, SidereonPppFloatConfigV2),
            (sidereon_ppp_fixed_config_init, SidereonPppFixedConfig),
            (sidereon_ppp_fixed_config_v2_init, SidereonPppFixedConfigV2),
            (
                sidereon_ppp_kinematic_motion_model_init,
                SidereonPppKinematicMotionModel
            ),
            (
                sidereon_reduced_orbit_trust_region_options_init,
                SidereonReducedOrbitTrustRegionOptions
            ),
            (
                sidereon_sp3_frame_reconciliation_options_init,
                SidereonSp3FrameReconciliationOptions
            )
        );
    }

    /// The values a struct filled with zeros does not have.
    #[test]
    fn defaults_are_those_of_the_engine() {
        unsafe fn init<T>(function: unsafe extern "C" fn(*mut T) -> SidereonStatus) -> T {
            let mut value = std::mem::MaybeUninit::<T>::uninit();
            assert_eq!(function(value.as_mut_ptr()), SidereonStatus::Ok);
            value.assume_init()
        }
        unsafe {
            let ntrip = init(sidereon_ntrip_config_init);
            let engine = sidereon_core::ntrip::NtripConfig::default();
            assert_eq!(ntrip.port, engine.port);
            assert!(ntrip.host.is_null() && !ntrip.has_credentials);

            let search = init(sidereon_acquisition_options_init);
            let engine = sidereon_core::signal::AcquisitionOptions::default();
            assert_eq!(search.sample_rate_hz, engine.sample_rate_hz);
            assert_eq!(search.doppler_step_hz, engine.doppler_step_hz);

            let polygon = init(sidereon_geodesic_polygon_options_v1_init);
            let engine = sidereon_core::geodesic::GeodesicPolygonOptions::default();
            assert_eq!(polygon.signed_area == 1, engine.signed);
            assert_eq!(polygon.reverse == 1, engine.reverse);

            let model = init(sidereon_geodetic_trajectory_model_init);
            let engine = sidereon_core::geodetic_time_series::TrajectoryModel::default();
            assert_eq!(model.include_annual, engine.include_annual);
            assert_eq!(model.include_semiannual, engine.include_semiannual);

            let robust = init(sidereon_spp_robust_config_init);
            let engine = RobustConfig::default();
            assert_eq!(robust.huber_k, engine.huber_k);
            assert_eq!(robust.max_outer, engine.max_outer);

            let tide = init(sidereon_station_tide_options_init);
            let engine = sidereon_core::tides::StationDisplacementOptions::default();
            assert_eq!(tide.solid_earth_tide, engine.solid_earth_tide);

            let moving = init(sidereon_moving_baseline_config_init);
            assert!(moving.warm_start);
        }
    }

    #[test]
    fn constants_and_plain_answers_are_those_of_the_engine() {
        use sidereon_core::acquisition as core;
        for status in 0..=u16::MAX {
            assert_eq!(
                crate::acquisition::sidereon_is_retryable_product_status(status),
                core::is_retryable_product_status(status)
            );
        }
        unsafe {
            let mut limits = std::mem::MaybeUninit::uninit();
            assert_eq!(
                sidereon_spp_validation_options_none(limits.as_mut_ptr()),
                SidereonStatus::Ok
            );
            assert_eq!(
                validation_options_from_c(true, &limits.assume_init()),
                SolutionValidationOptions::none()
            );
            let mut undulation = 0.0;
            assert_eq!(
                crate::geoid::sidereon_coarse_geoid_undulation(0.7, 0.2, &mut undulation),
                SidereonStatus::Ok
            );
            assert_eq!(
                undulation,
                sidereon_core::geoid::coarse_geoid_undulation(0.7, 0.2)
            );
        }
    }

    #[test]
    fn a_gga_sentence_needs_the_time_and_the_position() {
        unsafe {
            let mut options = std::mem::MaybeUninit::uninit();
            assert_eq!(
                sidereon_nmea_gga_options_init(options.as_mut_ptr()),
                SidereonStatus::Ok
            );
            let mut options: SidereonNmeaGgaOptions = options.assume_init();
            let write = |options: &SidereonNmeaGgaOptions| {
                let mut out = [0u8; 128];
                let (mut written, mut required) = (0, 0);
                let status = sidereon_nmea_write_gga(
                    options,
                    out.as_mut_ptr(),
                    out.len(),
                    &mut written,
                    &mut required,
                );
                (
                    status,
                    String::from_utf8_lossy(&out[..written]).into_owned(),
                )
            };
            assert_eq!(write(&options).0, SidereonStatus::InvalidArgument);
            options.position = SidereonGeodetic {
                lat_rad: 0.8,
                lon_rad: 0.2,
                height_m: 100.0,
            };
            assert_eq!(write(&options).0, SidereonStatus::InvalidArgument);
            options.utc_seconds_of_day = 3600.0;
            let (status, text) = write(&options);
            assert_eq!(status, SidereonStatus::Ok);
            assert!(text.starts_with("$GPGGA,010000"), "{text}");
            assert!(text.contains(",1,10,1"), "{text}");
        }
    }
}
