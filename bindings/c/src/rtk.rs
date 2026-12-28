use super::*;
use crate::ephemeris_source::{AnySource, SourceArg};
use sidereon_core::positioning::{
    solve_static_reference_station_rinex, RinexSppOptions, StaticReferenceCarrierRinexOptions,
    StaticReferenceEpochDiagnostic, StaticReferenceFixStatus, StaticReferenceModeReport,
    StaticReferenceModeStatus, StaticReferenceStationError, StaticReferenceStationMode,
    StaticReferenceStationRinexOptions, StaticReferenceStationSolution,
};
use sidereon_core::rtk::DoubleDifferenceError;
use sidereon_core::rtk_filter::{
    RtkRinexArc as CoreRtkRinexArc, RtkRinexDualFrequencyArc as CoreRtkRinexDualFrequencyArc,
    RtkRinexReceiver as CoreRtkRinexReceiver,
    RtkRinexUnresolvedCarrier as CoreRtkRinexUnresolvedCarrier,
};

/// The result of an RTK float solve. Opaque to C. Create with
/// sidereon_solve_rtk_float and release with sidereon_rtk_float_solution_free.
pub struct SidereonRtkFloatSolution {
    pub(crate) inner: FloatBaselineSolution,
    pub(crate) base_ecef_m: [f64; 3],
}

/// The result of an RTK fixed solve. Opaque to C. Create with
/// sidereon_solve_rtk_fixed and release with sidereon_rtk_fixed_solution_free.
pub struct SidereonRtkFixedSolution {
    pub(crate) inner: ValidatedFixedBaselineSolution,
    pub(crate) base_ecef_m: [f64; 3],
}

/// Fixed-size null-terminated RTK ambiguity id storage. Values returned by
/// Sidereon are always null-terminated.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtkId {
    /// Null-terminated id bytes.
    pub bytes: [c_char; 65],
}

/// RTK stochastic measurement weighting model.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonRtkStochasticModel {
    /// Simple sigma model, optionally elevation weighted.
    Simple = 0,
    /// RTKLIB-compatible floor-plus-elevation model.
    Rtklib = 1,
}

/// Terminal status of an RTK float or fixed least-squares solve.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonRtkSolveStatus {
    /// State update tolerances were reached.
    StateTolerance = 0,
    /// Maximum iterations were reached.
    MaxIterations = 1,
}

/// Integer ambiguity-fix verdict for an RTK fixed solve.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonRtkIntegerStatus {
    /// The ambiguity search accepted an integer fix.
    Fixed = 0,
    /// The ambiguity search rejected the integer fix.
    NotFixed = 1,
}

/// One satellite's base/rover measurements for an RTK epoch.
#[repr(C)]
pub struct SidereonRtkSatMeasurement {
    /// Null-terminated satellite token, for example G08.
    pub sat_id: *const c_char,
    /// Null-terminated single-difference ambiguity id.
    pub sd_ambiguity_id: *const c_char,
    /// Base receiver code observable in meters.
    pub base_code_m: f64,
    /// Base receiver carrier phase observable in meters.
    pub base_phase_m: f64,
    /// Rover receiver code observable in meters.
    pub rover_code_m: f64,
    /// Rover receiver carrier phase observable in meters.
    pub rover_phase_m: f64,
    /// Satellite transmit-position for the base receiver, ECEF meters.
    pub base_tx_pos: [f64; 3],
    /// Satellite transmit-position for the rover receiver, ECEF meters.
    pub rover_tx_pos: [f64; 3],
    /// Shared receive-time satellite position for weighting, ECEF meters.
    pub pos: [f64; 3],
}

/// One RTK epoch with per-system reference and non-reference satellite rows.
#[repr(C)]
pub struct SidereonRtkEpoch {
    /// Pointer to reference_count reference rows.
    pub references: *const SidereonRtkSatMeasurement,
    /// Number of reference rows.
    pub reference_count: usize,
    /// Pointer to nonref_count non-reference rows.
    pub nonref: *const SidereonRtkSatMeasurement,
    /// Number of non-reference rows.
    pub nonref_count: usize,
    /// Whether velocity_mps is supplied.
    pub has_velocity_mps: bool,
    /// Rover ECEF velocity in meters per second when has_velocity_mps is true.
    pub velocity_mps: [f64; 3],
    /// Elapsed seconds since the previous epoch.
    pub dt_s: f64,
}

/// RTK measurement weighting and correction model.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtkMeasurementModel {
    /// Code standard deviation in meters.
    pub code_sigma_m: f64,
    /// Carrier phase standard deviation in meters.
    pub phase_sigma_m: f64,
    /// Apply the engine's RTK Sagnac correction.
    pub sagnac: bool,
    /// One of SidereonRtkStochasticModel_* encoded as uint32_t.
    pub stochastic: u32,
    /// Simple-model elevation weighting flag. True is refused with the RTKLIB
    /// model, which always weights by elevation.
    pub elevation_weighting: bool,
}

/// Iteration controls for an RTK float solve.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtkFloatOptions {
    /// Position update tolerance in meters.
    pub position_tol_m: f64,
    /// Ambiguity update tolerance in meters.
    pub ambiguity_tol_m: f64,
    /// Maximum solver iterations.
    pub max_iterations: usize,
}

/// Iteration and integer-search controls for RTK fixed solving.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtkFixedOptions {
    /// Position update tolerance in meters.
    pub position_tol_m: f64,
    /// Ambiguity update tolerance in meters.
    pub ambiguity_tol_m: f64,
    /// Maximum solver iterations.
    pub max_iterations: usize,
    /// Integer ratio-test threshold.
    pub ratio_threshold: f64,
    /// Enable partial ambiguity resolution.
    pub partial_ambiguity_resolution: bool,
    /// Minimum ambiguities to hold during partial ambiguity resolution. A stated
    /// value is refused without partial_ambiguity_resolution.
    pub partial_min_ambiguities: usize,
}

/// Residual-validation controls for RTK fixed solving.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtkResidualValidationOptions {
    /// Whether threshold_sigma is supplied.
    pub threshold_sigma_enabled: bool,
    /// Residual rejection threshold in sigma when enabled.
    pub threshold_sigma: f64,
    /// Maximum residual-validation exclusions.
    pub max_exclusions: usize,
}

/// One RTK string-to-f64 map entry, used for wavelength and offset maps.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtkFloatMapEntry {
    /// Null-terminated ambiguity id.
    pub id: *const c_char,
    /// Map value.
    pub value: f64,
}

/// One RTK ambiguity-id to satellite-token map entry.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtkAmbiguitySatellite {
    /// Null-terminated ambiguity id.
    pub id: *const c_char,
    /// Null-terminated satellite token.
    pub sat_id: *const c_char,
}

/// RTK receiver-antenna corrections for the base and rover receivers. Set the
/// config receiver_antenna pointer to NULL to disable this correction.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtkReceiverAntennaCorrections {
    /// Base receiver calibration.
    pub base: SidereonReceiverAntennaCalibration,
    /// Rover receiver calibration.
    pub rover: SidereonReceiverAntennaCalibration,
}

/// Complete typed input bundle for an RTK float solve. Initialize model and
/// options with sidereon_rtk_measurement_model_init and
/// sidereon_rtk_float_options_init before overriding fields.
#[repr(C)]
pub struct SidereonRtkFloatConfig {
    /// Pointer to epoch_count epochs.
    pub epochs: *const SidereonRtkEpoch,
    /// Number of epochs.
    pub epoch_count: usize,
    /// Base receiver ECEF position in meters.
    pub base_ecef_m: [f64; 3],
    /// Pointer to ambiguity_id_count null-terminated ambiguity id strings.
    pub ambiguity_ids: *const *const c_char,
    /// Number of ambiguity id strings.
    pub ambiguity_id_count: usize,
    /// RTK measurement model.
    pub model: SidereonRtkMeasurementModel,
    /// Optional receiver-antenna corrections for base/rover; NULL disables them.
    pub receiver_antenna: *const SidereonRtkReceiverAntennaCorrections,
    /// Initial rover-minus-base ECEF baseline in meters.
    pub initial_baseline_m: [f64; 3],
    /// Float solve options.
    pub options: SidereonRtkFloatOptions,
}

/// Complete typed input bundle for an RTK fixed solve. Initialize model and
/// option structs with their init functions before overriding fields.
#[repr(C)]
pub struct SidereonRtkFixedConfig {
    /// Pointer to epoch_count epochs.
    pub epochs: *const SidereonRtkEpoch,
    /// Number of epochs.
    pub epoch_count: usize,
    /// Base receiver ECEF position in meters.
    pub base_ecef_m: [f64; 3],
    /// Pointer to ambiguity_id_count null-terminated ambiguity id strings.
    pub ambiguity_ids: *const *const c_char,
    /// Number of ambiguity id strings.
    pub ambiguity_id_count: usize,
    /// Pointer to ambiguity_satellite_count ambiguity-to-satellite map entries.
    pub ambiguity_satellites: *const SidereonRtkAmbiguitySatellite,
    /// Number of ambiguity-to-satellite map entries.
    pub ambiguity_satellite_count: usize,
    /// Pointer to wavelength_count ambiguity wavelength entries.
    pub wavelengths_m: *const SidereonRtkFloatMapEntry,
    /// Number of wavelength entries.
    pub wavelength_count: usize,
    /// Pointer to offset_count ambiguity offset entries.
    pub offsets_m: *const SidereonRtkFloatMapEntry,
    /// Number of offset entries.
    pub offset_count: usize,
    /// RTK measurement model.
    pub model: SidereonRtkMeasurementModel,
    /// Optional receiver-antenna corrections for base/rover; NULL disables them.
    pub receiver_antenna: *const SidereonRtkReceiverAntennaCorrections,
    /// Float solve options used before integer fixing.
    pub float_options: SidereonRtkFloatOptions,
    /// Fixed solve options.
    pub fixed_options: SidereonRtkFixedOptions,
    /// Residual validation options.
    pub residual_options: SidereonRtkResidualValidationOptions,
    /// Optional array of SidereonGnssSystem_* values encoded as uint32_t.
    pub float_only_systems: *const u32,
    /// Number of float-only system entries.
    pub float_only_system_count: usize,
    /// Initial rover-minus-base ECEF baseline in meters.
    pub initial_baseline_m: [f64; 3],
}

/// One float ambiguity estimate in meters.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtkAmbiguity {
    /// Ambiguity id.
    pub id: SidereonRtkId,
    /// Ambiguity estimate in meters.
    pub value_m: f64,
}

/// One fixed integer ambiguity estimate.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtkFixedAmbiguity {
    /// Ambiguity id.
    pub id: SidereonRtkId,
    /// Fixed ambiguity in carrier cycles.
    pub cycles: i64,
    /// Fixed ambiguity in meters after wavelength and offset scaling.
    pub value_m: f64,
}

/// Summary scalars for an RTK float solution.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtkFloatMetadata {
    /// Solver iterations.
    pub iterations: usize,
    /// Whether the solver converged.
    pub converged: bool,
    /// Terminal solve status.
    pub status: SidereonRtkSolveStatus,
    /// Code residual RMS in meters.
    pub code_rms_m: f64,
    /// Carrier phase residual RMS in meters.
    pub phase_rms_m: f64,
    /// Weighted residual RMS in meters.
    pub weighted_rms_m: f64,
    /// Number of scalar observations.
    pub n_observations: usize,
    /// Number of float ambiguity estimates.
    pub ambiguity_count: usize,
    /// Number of residual rows.
    pub residual_count: usize,
    /// Number of unique used satellites in residual order.
    pub used_sat_count: usize,
    /// Geometry observability and covariance-validation diagnostics.
    pub geometry_quality: SidereonGeometryQuality,
}

/// Summary scalars and integer-search metadata for an RTK fixed solution.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtkFixedMetadata {
    /// Solver iterations.
    pub iterations: usize,
    /// Whether the fixed re-solve converged.
    pub converged: bool,
    /// Terminal solve status.
    pub status: SidereonRtkSolveStatus,
    /// Code residual RMS in meters.
    pub code_rms_m: f64,
    /// Carrier phase residual RMS in meters.
    pub phase_rms_m: f64,
    /// Weighted residual RMS in meters.
    pub weighted_rms_m: f64,
    /// Number of scalar observations.
    pub n_observations: usize,
    /// Number of ambiguities left float in the fixed solve.
    pub free_ambiguity_count: usize,
    /// Number of fixed integer ambiguities.
    pub fixed_ambiguity_count: usize,
    /// Number of residual rows.
    pub residual_count: usize,
    /// Number of unique used satellites in residual order.
    pub used_sat_count: usize,
    /// Integer ambiguity-fix verdict.
    pub integer_status: SidereonRtkIntegerStatus,
    /// Whether integer_ratio is present.
    pub has_integer_ratio: bool,
    /// Integer ratio when present.
    pub integer_ratio: f64,
    /// Whether integer_best_score is present.
    pub has_integer_best_score: bool,
    /// Best integer-search score when present.
    pub integer_best_score: f64,
    /// Whether integer_second_best_score is present.
    pub has_integer_second_best_score: bool,
    /// Second-best integer-search score when present.
    pub integer_second_best_score: f64,
    /// Number of integer candidates evaluated or reported by the search.
    pub integer_candidates: usize,
    /// Geometry observability and covariance-validation diagnostics from the
    /// float solve used by integer fixing.
    pub geometry_quality: SidereonGeometryQuality,
}

/// Initialize an RTK measurement model with engine binding defaults.
///
/// Safety: out_model must point to a SidereonRtkMeasurementModel.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_measurement_model_init(
    out_model: *mut SidereonRtkMeasurementModel,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_rtk_measurement_model_init",
        SidereonStatus::Panic,
        || {
            let out_model = c_try!(require_out(
                out_model,
                "sidereon_rtk_measurement_model_init",
                "out_model"
            ));
            *out_model = default_rtk_measurement_model();
            SidereonStatus::Ok
        },
    )
}

/// Initialize RTK float solve options with engine binding defaults.
///
/// Safety: out_options must point to a SidereonRtkFloatOptions.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_float_options_init(
    out_options: *mut SidereonRtkFloatOptions,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_rtk_float_options_init",
        SidereonStatus::Panic,
        || {
            let out_options = c_try!(require_out(
                out_options,
                "sidereon_rtk_float_options_init",
                "out_options"
            ));
            *out_options = default_rtk_float_options();
            SidereonStatus::Ok
        },
    )
}

/// Initialize RTK fixed solve options with engine binding defaults.
///
/// Safety: out_options must point to a SidereonRtkFixedOptions.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_fixed_options_init(
    out_options: *mut SidereonRtkFixedOptions,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_rtk_fixed_options_init",
        SidereonStatus::Panic,
        || {
            let out_options = c_try!(require_out(
                out_options,
                "sidereon_rtk_fixed_options_init",
                "out_options"
            ));
            *out_options = default_rtk_fixed_options();
            SidereonStatus::Ok
        },
    )
}

/// Initialize RTK residual-validation options with engine binding defaults.
///
/// Safety: out_options must point to a SidereonRtkResidualValidationOptions.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_residual_validation_options_init(
    out_options: *mut SidereonRtkResidualValidationOptions,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_rtk_residual_validation_options_init",
        SidereonStatus::Panic,
        || {
            let out_options = c_try!(require_out(
                out_options,
                "sidereon_rtk_residual_validation_options_init",
                "out_options"
            ));
            *out_options = default_rtk_residual_options();
            SidereonStatus::Ok
        },
    )
}

/// Copy the RTK float rover-minus-base ECEF baseline into out_xyz.
///
/// Safety: sol must be a live solution handle; out_xyz must point to at least
/// len writable doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_float_solution_baseline_ecef(
    sol: *const SidereonRtkFloatSolution,
    out_xyz: *mut f64,
    len: usize,
) -> SidereonStatus {
    clear_outputs!([out_xyz => len.min(3)], [sol]);
    ffi_boundary(
        "sidereon_rtk_float_solution_baseline_ecef",
        SidereonStatus::Panic,
        || {
            c_try!(require_out(
                out_xyz,
                "sidereon_rtk_float_solution_baseline_ecef",
                "out_xyz"
            ));
            zero_f64_prefix(out_xyz, len, 3);
            let sol = c_try!(require_ref(
                sol,
                "sidereon_rtk_float_solution_baseline_ecef",
                "solution"
            ));
            c_try!(copy_exact_f64s(
                "sidereon_rtk_float_solution_baseline_ecef",
                "out_xyz",
                out_xyz,
                len,
                &sol.inner.baseline_m,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Copy the RTK float rover-minus-base baseline in the geocentric local
/// East-North-Up frame at the base receiver.
///
/// Safety: sol must be a live solution handle; out_enu must point to at least
/// len writable doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_float_solution_baseline_enu(
    sol: *const SidereonRtkFloatSolution,
    out_enu: *mut f64,
    len: usize,
) -> SidereonStatus {
    clear_outputs!([out_enu => len.min(3)], [sol]);
    ffi_boundary(
        "sidereon_rtk_float_solution_baseline_enu",
        SidereonStatus::Panic,
        || {
            c_try!(require_out(
                out_enu,
                "sidereon_rtk_float_solution_baseline_enu",
                "out_enu"
            ));
            zero_f64_prefix(out_enu, len, 3);
            let sol = c_try!(require_ref(
                sol,
                "sidereon_rtk_float_solution_baseline_enu",
                "solution"
            ));
            let enu = geocentric_enu(sol.base_ecef_m, sol.inner.baseline_m);
            c_try!(copy_exact_f64s(
                "sidereon_rtk_float_solution_baseline_enu",
                "out_enu",
                out_enu,
                len,
                &enu,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Copy RTK float metadata into *out_metadata.
///
/// Safety: sol must be a live solution handle; out_metadata must point to a
/// SidereonRtkFloatMetadata.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_float_solution_metadata(
    sol: *const SidereonRtkFloatSolution,
    out_metadata: *mut SidereonRtkFloatMetadata,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_rtk_float_solution_metadata",
        SidereonStatus::Panic,
        || {
            let out_metadata = c_try!(require_out(
                out_metadata,
                "sidereon_rtk_float_solution_metadata",
                "out_metadata"
            ));
            *out_metadata = SidereonRtkFloatMetadata {
                iterations: 0,
                converged: false,
                status: SidereonRtkSolveStatus::MaxIterations,
                code_rms_m: 0.0,
                phase_rms_m: 0.0,
                weighted_rms_m: 0.0,
                n_observations: 0,
                ambiguity_count: 0,
                residual_count: 0,
                used_sat_count: 0,
                geometry_quality: empty_geometry_quality(),
            };
            let sol = c_try!(require_ref(
                sol,
                "sidereon_rtk_float_solution_metadata",
                "solution"
            ));
            *out_metadata = rtk_float_metadata(&sol.inner);
            SidereonStatus::Ok
        },
    )
}

/// Copy float ambiguity estimates in meters. Uses the variable-length output
/// contract documented at the top of the header.
///
/// Safety: sol must be a live solution handle; out must point to at least len
/// writable entries or be NULL when len is 0; out_written and out_required must
/// point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_float_solution_ambiguities(
    sol: *const SidereonRtkFloatSolution,
    out: *mut SidereonRtkAmbiguity,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [sol]);
    ffi_boundary(
        "sidereon_rtk_float_solution_ambiguities",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_rtk_float_solution_ambiguities",
                out_written,
                out_required
            ));
            let sol = c_try!(require_ref(
                sol,
                "sidereon_rtk_float_solution_ambiguities",
                "solution"
            ));
            let values = rtk_ambiguities_to_c(&sol.inner.ambiguities_m);
            c_try!(copy_prefix_to_c(
                "sidereon_rtk_float_solution_ambiguities",
                "out",
                &values,
                out,
                len,
                out_written,
                out_required,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Copy unique used satellite tokens from RTK float residuals. Uses the
/// variable-length output contract documented at the top of the header.
///
/// Safety: sol must be a live solution handle; out must point to at least len
/// writable entries or be NULL when len is 0; out_written and out_required must
/// point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_float_solution_used_sat_ids(
    sol: *const SidereonRtkFloatSolution,
    out: *mut SidereonSatelliteToken,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [sol]);
    ffi_boundary(
        "sidereon_rtk_float_solution_used_sat_ids",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_rtk_float_solution_used_sat_ids",
                out_written,
                out_required
            ));
            let sol = c_try!(require_ref(
                sol,
                "sidereon_rtk_float_solution_used_sat_ids",
                "solution"
            ));
            let values = rtk_used_satellite_tokens(&sol.inner.residuals);
            c_try!(copy_prefix_to_c(
                "sidereon_rtk_float_solution_used_sat_ids",
                "out",
                &values,
                out,
                len,
                out_written,
                out_required,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Copy the RTK fixed rover-minus-base ECEF baseline into out_xyz.
///
/// Safety: sol must be a live solution handle; out_xyz must point to at least
/// len writable doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_fixed_solution_fixed_baseline_ecef(
    sol: *const SidereonRtkFixedSolution,
    out_xyz: *mut f64,
    len: usize,
) -> SidereonStatus {
    clear_outputs!([out_xyz => len.min(3)], [sol]);
    ffi_boundary(
        "sidereon_rtk_fixed_solution_fixed_baseline_ecef",
        SidereonStatus::Panic,
        || {
            c_try!(require_out(
                out_xyz,
                "sidereon_rtk_fixed_solution_fixed_baseline_ecef",
                "out_xyz"
            ));
            zero_f64_prefix(out_xyz, len, 3);
            let sol = c_try!(require_ref(
                sol,
                "sidereon_rtk_fixed_solution_fixed_baseline_ecef",
                "solution"
            ));
            c_try!(copy_exact_f64s(
                "sidereon_rtk_fixed_solution_fixed_baseline_ecef",
                "out_xyz",
                out_xyz,
                len,
                &sol.inner.fixed_solution.baseline_m,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Copy the RTK fixed rover-minus-base baseline in the geocentric local
/// East-North-Up frame at the base receiver.
///
/// Safety: sol must be a live solution handle; out_enu must point to at least
/// len writable doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_fixed_solution_fixed_baseline_enu(
    sol: *const SidereonRtkFixedSolution,
    out_enu: *mut f64,
    len: usize,
) -> SidereonStatus {
    clear_outputs!([out_enu => len.min(3)], [sol]);
    ffi_boundary(
        "sidereon_rtk_fixed_solution_fixed_baseline_enu",
        SidereonStatus::Panic,
        || {
            c_try!(require_out(
                out_enu,
                "sidereon_rtk_fixed_solution_fixed_baseline_enu",
                "out_enu"
            ));
            zero_f64_prefix(out_enu, len, 3);
            let sol = c_try!(require_ref(
                sol,
                "sidereon_rtk_fixed_solution_fixed_baseline_enu",
                "solution"
            ));
            let enu = geocentric_enu(sol.base_ecef_m, sol.inner.fixed_solution.baseline_m);
            c_try!(copy_exact_f64s(
                "sidereon_rtk_fixed_solution_fixed_baseline_enu",
                "out_enu",
                out_enu,
                len,
                &enu,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Copy the underlying RTK float ECEF baseline used by a fixed solve.
///
/// Safety: sol must be a live solution handle; out_xyz must point to at least
/// len writable doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_fixed_solution_float_baseline_ecef(
    sol: *const SidereonRtkFixedSolution,
    out_xyz: *mut f64,
    len: usize,
) -> SidereonStatus {
    clear_outputs!([out_xyz => len.min(3)], [sol]);
    ffi_boundary(
        "sidereon_rtk_fixed_solution_float_baseline_ecef",
        SidereonStatus::Panic,
        || {
            c_try!(require_out(
                out_xyz,
                "sidereon_rtk_fixed_solution_float_baseline_ecef",
                "out_xyz"
            ));
            zero_f64_prefix(out_xyz, len, 3);
            let sol = c_try!(require_ref(
                sol,
                "sidereon_rtk_fixed_solution_float_baseline_ecef",
                "solution"
            ));
            c_try!(copy_exact_f64s(
                "sidereon_rtk_fixed_solution_float_baseline_ecef",
                "out_xyz",
                out_xyz,
                len,
                &sol.inner.float_solution.baseline_m,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Copy RTK fixed metadata into *out_metadata.
///
/// Safety: sol must be a live solution handle; out_metadata must point to a
/// SidereonRtkFixedMetadata.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_fixed_solution_metadata(
    sol: *const SidereonRtkFixedSolution,
    out_metadata: *mut SidereonRtkFixedMetadata,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_rtk_fixed_solution_metadata",
        SidereonStatus::Panic,
        || {
            let out_metadata = c_try!(require_out(
                out_metadata,
                "sidereon_rtk_fixed_solution_metadata",
                "out_metadata"
            ));
            *out_metadata = SidereonRtkFixedMetadata {
                iterations: 0,
                converged: false,
                status: SidereonRtkSolveStatus::MaxIterations,
                code_rms_m: 0.0,
                phase_rms_m: 0.0,
                weighted_rms_m: 0.0,
                n_observations: 0,
                free_ambiguity_count: 0,
                fixed_ambiguity_count: 0,
                residual_count: 0,
                used_sat_count: 0,
                integer_status: SidereonRtkIntegerStatus::NotFixed,
                has_integer_ratio: false,
                integer_ratio: 0.0,
                has_integer_best_score: false,
                integer_best_score: 0.0,
                has_integer_second_best_score: false,
                integer_second_best_score: 0.0,
                integer_candidates: 0,
                geometry_quality: empty_geometry_quality(),
            };
            let sol = c_try!(require_ref(
                sol,
                "sidereon_rtk_fixed_solution_metadata",
                "solution"
            ));
            *out_metadata = rtk_fixed_metadata(&sol.inner);
            SidereonStatus::Ok
        },
    )
}

/// Copy fixed-solve free ambiguity estimates in meters. Uses the
/// variable-length output contract documented at the top of the header.
///
/// Safety: sol must be a live solution handle; out must point to at least len
/// writable entries or be NULL when len is 0; out_written and out_required must
/// point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_fixed_solution_free_ambiguities(
    sol: *const SidereonRtkFixedSolution,
    out: *mut SidereonRtkAmbiguity,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [sol]);
    ffi_boundary(
        "sidereon_rtk_fixed_solution_free_ambiguities",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_rtk_fixed_solution_free_ambiguities",
                out_written,
                out_required
            ));
            let sol = c_try!(require_ref(
                sol,
                "sidereon_rtk_fixed_solution_free_ambiguities",
                "solution"
            ));
            let values = rtk_ambiguities_to_c(&sol.inner.fixed_solution.free_ambiguities_m);
            c_try!(copy_prefix_to_c(
                "sidereon_rtk_fixed_solution_free_ambiguities",
                "out",
                &values,
                out,
                len,
                out_written,
                out_required,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Copy fixed integer ambiguities. Uses the variable-length output contract
/// documented at the top of the header.
///
/// Safety: sol must be a live solution handle; out must point to at least len
/// writable entries or be NULL when len is 0; out_written and out_required must
/// point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_fixed_solution_fixed_ambiguities(
    sol: *const SidereonRtkFixedSolution,
    out: *mut SidereonRtkFixedAmbiguity,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [sol]);
    ffi_boundary(
        "sidereon_rtk_fixed_solution_fixed_ambiguities",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_rtk_fixed_solution_fixed_ambiguities",
                out_written,
                out_required
            ));
            let sol = c_try!(require_ref(
                sol,
                "sidereon_rtk_fixed_solution_fixed_ambiguities",
                "solution"
            ));
            let values = c_try!(rtk_fixed_ambiguities_to_c(
                "sidereon_rtk_fixed_solution_fixed_ambiguities",
                &sol.inner
            ));
            c_try!(copy_prefix_to_c(
                "sidereon_rtk_fixed_solution_fixed_ambiguities",
                "out",
                &values,
                out,
                len,
                out_written,
                out_required,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Copy unique used satellite tokens from RTK fixed residuals. Uses the
/// variable-length output contract documented at the top of the header.
///
/// Safety: sol must be a live solution handle; out must point to at least len
/// writable entries or be NULL when len is 0; out_written and out_required must
/// point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_fixed_solution_used_sat_ids(
    sol: *const SidereonRtkFixedSolution,
    out: *mut SidereonSatelliteToken,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [sol]);
    ffi_boundary(
        "sidereon_rtk_fixed_solution_used_sat_ids",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_rtk_fixed_solution_used_sat_ids",
                out_written,
                out_required
            ));
            let sol = c_try!(require_ref(
                sol,
                "sidereon_rtk_fixed_solution_used_sat_ids",
                "solution"
            ));
            let values = rtk_used_satellite_tokens(&sol.inner.fixed_solution.residuals);
            c_try!(copy_prefix_to_c(
                "sidereon_rtk_fixed_solution_used_sat_ids",
                "out",
                &values,
                out,
                len,
                out_written,
                out_required,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Release an RTK float solution handle. Null is a no-op. A non-null handle
/// must come from sidereon_solve_rtk_float and must be freed exactly once with
/// this function.
///
/// Safety: sol must be NULL or a live handle from sidereon_solve_rtk_float.
/// Passing a handle after it has already been freed is invalid.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_float_solution_free(sol: *mut SidereonRtkFloatSolution) {
    ffi_boundary("sidereon_rtk_float_solution_free", (), || {
        free_boxed(sol);
    });
}

/// Release an RTK fixed solution handle. Null is a no-op. A non-null handle
/// must come from sidereon_solve_rtk_fixed and must be freed exactly once with
/// this function.
///
/// Safety: sol must be NULL or a live handle from sidereon_solve_rtk_fixed.
/// Passing a handle after it has already been freed is invalid.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_fixed_solution_free(sol: *mut SidereonRtkFixedSolution) {
    ffi_boundary("sidereon_rtk_fixed_solution_free", (), || {
        free_boxed(sol);
    });
}

// --- Sequential RTK baseline arc driver (sidereon_core::rtk_filter::arc) ------

/// One raw single-frequency code/carrier observation at a receiver, mirroring
/// sidereon_core::rtk_filter::RtkArcObservation.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtkArcObservation {
    /// Physical satellite id token, e.g. "G05".
    pub sat_id: *const c_char,
    /// Ambiguity-arc id. A clean arc uses the satellite id; a cycle-slip split
    /// carries a distinct id (e.g. "G05#2") so the single-difference key resets.
    pub ambiguity_id: *const c_char,
    /// Code pseudorange (metres).
    pub code_m: f64,
    /// Carrier phase range (metres).
    pub phase_m: f64,
    /// Whether the optional loss-of-lock indicator is present.
    pub has_lli: bool,
    /// Loss-of-lock indicator. Read only when has_lli is true and cycle-slip
    /// preprocessing is enabled.
    pub lli: i64,
}

/// One satellite-id-keyed ECEF position entry (metres) for an RTK arc epoch.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtkArcPositionEntry {
    /// Satellite id token, e.g. "G05".
    pub id: *const c_char,
    /// Satellite ECEF position (metres).
    pub pos: [f64; 3],
}

/// One raw RTK arc epoch, mirroring sidereon_core::rtk_filter::RtkArcEpoch. A
/// per-receiver position array that is NULL takes `satellite_positions`; an empty one
/// (not NULL, count 0) is refused. A satellite that is twice in `base` or twice in `rover`
/// is refused with SIDEREON_STATUS_INVALID_ARGUMENT.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtkArcEpoch {
    /// Base-station observations.
    pub base: *const SidereonRtkArcObservation,
    /// Number of base observations.
    pub base_count: usize,
    /// Rover observations.
    pub rover: *const SidereonRtkArcObservation,
    /// Number of rover observations.
    pub rover_count: usize,
    /// Shared receive-time satellite ECEF positions (metres).
    pub satellite_positions: *const SidereonRtkArcPositionEntry,
    /// Number of shared positions.
    pub satellite_position_count: usize,
    /// Transmit-time base satellite ECEF positions, or NULL for the shared ones.
    pub base_satellite_positions: *const SidereonRtkArcPositionEntry,
    /// Number of base positions.
    pub base_satellite_position_count: usize,
    /// Transmit-time rover satellite ECEF positions, or NULL for the shared ones.
    pub rover_satellite_positions: *const SidereonRtkArcPositionEntry,
    /// Number of rover positions.
    pub rover_satellite_position_count: usize,
    /// Whether an optional rover ECEF velocity is present.
    pub has_velocity_mps: bool,
    /// Rover ECEF velocity (metres/second) for the velocity-propagated branch.
    pub velocity_mps: [f64; 3],
    /// Whether an optional epoch time coordinate is present.
    pub has_prediction_time: bool,
    /// Epoch time coordinate (seconds) for prediction-delta computation.
    pub prediction_time_s: f64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtkArcEpochV2 {
    pub legacy: SidereonRtkArcEpoch,
    pub has_prediction_epoch: bool,
    pub prediction_epoch: *const SidereonExactEpoch,
}

/// Reference-satellite selection mode for an RTK arc, mirroring
/// sidereon_core::rtk::BaselineReferenceSelection. Pass in
/// SidereonRtkArcConfig.reference_mode as a uint32_t.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonRtkArcReferenceMode {
    /// Pick the highest-average-elevation satellite per constellation.
    Auto = 0,
    /// Use one fixed reference satellite (single-system data only).
    Satellite = 1,
    /// Use one fixed reference satellite per constellation.
    PerSystem = 2,
}

/// Cycle-slip preprocessing policy for an RTK arc, mirroring
/// sidereon_core::rtk_filter::CycleSlipPolicy. Pass in
/// SidereonRtkArcPreprocessing.cycle_slip as a uint32_t when
/// has_cycle_slip is true.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonRtkCycleSlipPolicy {
    /// Fail the solve when any slip is detected.
    Error = 0,
    /// Drop any satellite with a detected slip.
    DropSatellite = 1,
    /// Split the affected satellite into a new ambiguity arc.
    SplitArc = 2,
}

/// Receiver side reported for split cycle-slip arcs.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonRtkCycleSlipReceiver {
    /// Base receiver observation.
    Base = 0,
    /// Rover receiver observation.
    Rover = 1,
}

/// One per-constellation reference satellite for the PerSystem mode.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtkArcReferenceEntry {
    /// Constellation, a SidereonGnssSystem value; an unknown value is refused.
    pub system: u32,
    /// Reference satellite id token for that constellation, e.g. "G04".
    pub sat_id: *const c_char,
}

/// Per-epoch sequential-update controls for the RTK arc, mirroring
/// sidereon_core::rtk_filter::UpdateOpts. Initialize with
/// sidereon_rtk_arc_update_options_init, then override fields. A static solve has
/// no sequential filter: it reads only receiver_antenna_corrections and the
/// float-only systems, and refuses another stated field.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtkArcUpdateOptions {
    /// Hold sigma (metres) applied to newly fixed integer ambiguities.
    pub hold_sigma_m: f64,
    /// Position convergence tolerance (metres).
    pub position_tol_m: f64,
    /// Ambiguity convergence tolerance (metres).
    pub ambiguity_tol_m: f64,
    /// Maximum solve iterations per epoch.
    pub max_iterations: usize,
    /// Kinematic process-noise sigma (metres) for the baseline. 0 is the static
    /// filter; > 0 inflates the baseline covariance between epochs.
    pub process_noise_baseline_sigma_m: f64,
    /// When true, advance the baseline mean by velocity * elapsed seconds; when
    /// false, keep the carried baseline mean fixed.
    pub dynamics_velocity_propagated: bool,
    /// Constellations whose ambiguities never enter the LAMBDA search (float-only
    /// rows), each a SidereonGnssSystem value as a uint32_t.
    pub float_only_systems: *const u32,
    /// Number of float-only systems.
    pub float_only_system_count: usize,
    /// Emit public residual diagnostics in each epoch solution.
    pub report_residuals: bool,
    /// Whether the optional AR commitment arming gate is set.
    pub has_ar_arming_sigma_m: bool,
    /// AR arming gate: attempt the search only once the baseline posterior
    /// standard deviation is at most this many metres.
    pub ar_arming_sigma_m: f64,
    /// LAMBDA integer ratio acceptance threshold.
    pub ratio_threshold: f64,
    /// Optional receiver-antenna PCO/PCV corrections, or NULL.
    pub receiver_antenna: *const SidereonRtkReceiverAntennaCorrections,
}

/// Optional preprocessing for an RTK arc, mirroring
/// sidereon_core::rtk_filter::RtkArcPreprocessing. Zeroed fields disable every
/// stage. The init functions switch cycle-slip preprocessing on with the policy
/// SplitArc.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtkArcPreprocessing {
    /// Whether cycle-slip preprocessing is enabled.
    pub has_cycle_slip: bool,
    /// Cycle-slip policy, a SidereonRtkCycleSlipPolicy value.
    pub cycle_slip: u32,
    /// Whether Hatch code smoothing is enabled.
    pub has_hatch_window_cap: bool,
    /// Hatch code-smoothing window cap when enabled.
    pub hatch_window_cap: usize,
    /// Whether elevation masking is enabled.
    pub has_elevation_mask_deg: bool,
    /// Elevation mask in degrees when enabled.
    pub elevation_mask_deg: f64,
}

/// Sequential RTK arc driver configuration, mirroring
/// sidereon_core::rtk_filter::RtkArcConfig.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtkArcConfig {
    /// Base-station ECEF position (metres).
    pub base_m: [f64; 3],
    /// Reference-selection mode, a SidereonRtkArcReferenceMode value.
    pub reference_mode: u32,
    /// Fixed reference satellite id token for the Satellite mode (NULL otherwise, else refused).
    pub reference_satellite: *const c_char,
    /// Per-constellation references for the PerSystem mode; a count other than 0 is
    /// refused in another mode.
    pub reference_per_system: *const SidereonRtkArcReferenceEntry,
    /// Number of per-system references.
    pub reference_per_system_count: usize,
    /// Measurement model (sigmas, Sagnac, stochastic model).
    pub model: SidereonRtkMeasurementModel,
    /// Baseline prior sigma (metres) for the initial information matrix. A static
    /// solve refuses a stated value, also of the next field.
    pub baseline_prior_sigma_m: f64,
    /// Ambiguity prior sigma (metres) for each new SD ambiguity column.
    pub ambiguity_prior_sigma_m: f64,
    /// Initial baseline guess (metres, ECEF rover - base).
    pub initial_baseline_m: [f64; 3],
    /// Per-ambiguity carrier wavelengths (metres) for the integer search.
    pub wavelengths_m: *const SidereonRtkFloatMapEntry,
    /// Number of wavelength entries.
    pub wavelength_count: usize,
    /// Per-ambiguity code-to-phase metre offsets for the integer search.
    pub offsets_m: *const SidereonRtkFloatMapEntry,
    /// Number of offset entries.
    pub offset_count: usize,
    /// Per-epoch sequential-update controls.
    pub update_options: SidereonRtkArcUpdateOptions,
    /// Optional preprocessing chained before the arc solve.
    pub preprocessing: SidereonRtkArcPreprocessing,
}

/// One epoch's reported RTK arc solution metadata, mirroring the scalar fields of
/// sidereon_core::rtk_filter::RtkArcEpochSolution. Read the id and ambiguity
/// lists with the sidereon_rtk_arc_solution_epoch_* accessors.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtkArcEpochMetadata {
    /// Whether the rover elevation mask converged.
    pub elevation_mask_converged: bool,
    /// Number of released holds.
    pub released_hold_count: usize,
    /// Number of reference satellites.
    pub reference_satellite_count: usize,
    /// Number of rover-mask rejected satellites.
    pub elevation_masked_satellite_count: usize,
    /// Ambiguity-conditioned reported baseline for this epoch (metres).
    pub reported_baseline_m: [f64; 3],
    /// Carried float (Kalman posterior) baseline after this epoch (metres).
    pub float_baseline_m: [f64; 3],
    /// Whether any integer ambiguity is held after this epoch.
    pub integer_fixed: bool,
    /// Integer ratio from this epoch's ambiguity search (0 = no search ran).
    pub integer_ratio: f64,
    /// Number of single-difference ambiguity ids newly fixed this epoch.
    pub newly_fixed_count: usize,
    /// Number of held single-difference ambiguity ids after this epoch.
    pub fixed_id_count: usize,
    /// Number of double-difference ambiguity ids fixed this epoch.
    pub fixed_double_difference_count: usize,
    /// Number of satellites used this epoch.
    pub used_satellite_count: usize,
    /// Number of reported single-difference ambiguities.
    pub sd_ambiguity_count: usize,
    /// Number of public residual rows (when residual reporting is enabled).
    pub residual_count: usize,
    /// Whether a LAMBDA search ran this epoch.
    pub has_search: bool,
}

/// Selects which per-epoch single-difference id list a reader returns. Pass as a
/// uint32_t.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonRtkArcEpochIdList {
    /// Single-difference ambiguity ids newly fixed this epoch.
    NewlyFixed = 0,
    /// All held single-difference ambiguity ids after this epoch.
    FixedIds = 1,
    /// Double-difference ambiguity ids fixed this epoch.
    FixedDoubleDifferenceIds = 2,
}

/// One per-constellation reference single-difference ambiguity id of an RTK arc
/// solution.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtkArcReferenceOut {
    /// Constellation letter (e.g. "G"), null-terminated.
    pub system: SidereonRtkId,
    /// Reference single-difference ambiguity id.
    pub reference_id: SidereonRtkId,
}

/// One split cycle-slip arc reported by an RTK arc solution.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtkArcSplitArc {
    /// Receiver side, a SidereonRtkCycleSlipReceiver value.
    pub receiver: u32,
    /// Physical satellite id token.
    pub satellite_id: SidereonSatelliteToken,
    /// Ambiguity id assigned to this split arc.
    pub ambiguity_id: SidereonRtkId,
    /// First epoch index covered by this arc.
    pub start_epoch_index: usize,
    /// Last epoch index covered by this arc.
    pub end_epoch_index: usize,
    /// Number of epochs covered by this arc.
    pub n_epochs: usize,
}

/// Static RTK arc driver configuration, mirroring
/// sidereon_core::rtk_filter::RtkStaticArcConfig. The arc field carries the raw
/// arc setup; the option fields carry the float, fixed, and residual-validation
/// settings for the single float+fixed baseline solve over the arc.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtkStaticArcConfig {
    /// Raw RTK arc setup.
    pub arc: SidereonRtkArcConfig,
    /// Float solve options.
    pub float_options: SidereonRtkFloatOptions,
    /// Fixed solve options.
    pub fixed_options: SidereonRtkFixedOptions,
    /// Residual validation options.
    pub residual_options: SidereonRtkResidualValidationOptions,
}

/// One RINEX code/carrier pair used to build a single-frequency RTK arc.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtkRinexSignalPair {
    /// GNSS system as SidereonGnssSystem.
    pub system: u32,
    /// Null-terminated RINEX code observable, e.g. C1C.
    pub code_observable: [c_char; RINEX_OBS_CODE_C_BYTES],
    /// Null-terminated RINEX carrier observable, e.g. L1C.
    pub phase_observable: [c_char; RINEX_OBS_CODE_C_BYTES],
}

/// Options for building single-frequency RTK arcs from paired RINEX OBS files.
/// Initialize with sidereon_rtk_rinex_arc_options_init.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtkRinexArcOptions {
    /// Signal pairs. NULL uses the default, GPS C1C/L1C.
    pub signal_pairs: *const SidereonRtkRinexSignalPair,
    /// Number of signal pairs: 0 with NULL, at least 1 otherwise. An empty list
    /// (not NULL, count 0) is refused.
    pub signal_pair_count: usize,
    /// Whether max_epochs carries a value.
    pub has_max_epochs: bool,
    /// Optional cap on base epochs considered, in file order.
    pub max_epochs: usize,
    /// Minimum common satellites with observations and ephemeris in an epoch.
    pub min_common_satellites: usize,
    /// Fill prediction_time_s in generated arc epochs.
    pub include_prediction_time: bool,
}

/// One RINEX dual-frequency code/carrier selection.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtkRinexDualSignalPair {
    /// GNSS system as SidereonGnssSystem.
    pub system: u32,
    /// Null-terminated band-1 code observable, e.g. C1C.
    pub code1_observable: [c_char; RINEX_OBS_CODE_C_BYTES],
    /// Null-terminated band-1 carrier observable, e.g. L1C.
    pub phase1_observable: [c_char; RINEX_OBS_CODE_C_BYTES],
    /// Null-terminated band-2 code observable, e.g. C2W.
    pub code2_observable: [c_char; RINEX_OBS_CODE_C_BYTES],
    /// Null-terminated band-2 carrier observable, e.g. L2W.
    pub phase2_observable: [c_char; RINEX_OBS_CODE_C_BYTES],
}

/// Options for building dual-frequency RTK arcs from paired RINEX OBS files.
/// Initialize with sidereon_rtk_rinex_dual_arc_options_init.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtkRinexDualArcOptions {
    /// Signal pairs. NULL uses the default, GPS C1C/L1C + C2W/L2W.
    pub signal_pairs: *const SidereonRtkRinexDualSignalPair,
    /// Number of signal pairs: 0 with NULL, at least 1 otherwise. An empty list
    /// (not NULL, count 0) is refused.
    pub signal_pair_count: usize,
    /// Whether max_epochs carries a value.
    pub has_max_epochs: bool,
    /// Optional cap on base epochs considered, in file order.
    pub max_epochs: usize,
    /// Minimum common satellites with observations and ephemeris in an epoch.
    pub min_common_satellites: usize,
    /// Fill prediction_time_s in generated arc epochs.
    pub include_prediction_time: bool,
}

/// A single-frequency RTK arc built from paired RINEX observations and an SP3
/// ephemeris. Opaque to C. Create with sidereon_build_rinex_rtk_arc, read with
/// the sidereon_rtk_rinex_arc_* accessors, and release with
/// sidereon_rtk_rinex_arc_free.
pub struct SidereonRtkRinexArc {
    pub(crate) inner: CoreRtkRinexArc,
}

/// A dual-frequency RTK arc built from paired RINEX observations and an SP3
/// ephemeris. Opaque to C. Create with
/// sidereon_build_dual_frequency_rinex_rtk_arc, read with the
/// sidereon_rtk_rinex_dual_frequency_arc_* accessors, and release with
/// sidereon_rtk_rinex_dual_frequency_arc_free.
pub struct SidereonRtkRinexDualFrequencyArc {
    pub(crate) inner: CoreRtkRinexDualFrequencyArc,
}

/// The receiver whose observation file a RINEX RTK arc report comes from.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonRtkRinexReceiver {
    /// The base receiver's file.
    Base = 0,
    /// The rover receiver's file.
    Rover = 1,
}

/// A satellite's measurement a RINEX RTK arc builder left out of one epoch
/// because no configured signal pair whose values the epoch holds has every
/// carrier frequency resolved: a GLONASS slot with no `GLONASS SLOT / FRQ #`
/// channel, or a channel outside the -7..=6 FDMA allocation, such as the 7
/// real IGS headers give R28, when no configured CDMA pair covers it. Only that
/// satellite is left out of that epoch, as RTKLIB leaves out a measurement
/// whose carrier frequency is zero; the rest of the epoch and the arc are built
/// as usual. A satellite whose first held pair does not resolve but a later
/// configured pair does is not reported: its measurement is formed from the
/// later pair.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtkRinexUnresolvedCarrier {
    /// The receiver whose file holds the measurement.
    pub receiver: SidereonRtkRinexReceiver,
    /// Index of the epoch in that receiver's file.
    pub epoch_index: usize,
    /// Satellite token.
    pub sat_id: SidereonSatelliteToken,
    /// Null-terminated RINEX phase observable with no carrier frequency, exactly
    /// as the configured signal pair names it.
    pub observable_code: [c_char; RINEX_OBS_CODE_C_BYTES],
}

/// Static RTK solve config for paired raw RINEX OBS plus SP3. Initialize with
/// sidereon_rtk_rinex_static_baseline_config_init.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtkRinexStaticBaselineConfig {
    /// Base-station ECEF position (metres).
    pub base_m: [f64; 3],
    /// RINEX arc-build options.
    pub arc_options: SidereonRtkRinexArcOptions,
    /// Reference-selection mode, a SidereonRtkArcReferenceMode value.
    pub reference_mode: u32,
    /// Fixed reference satellite id token for the Satellite mode (NULL otherwise, else refused).
    pub reference_satellite: *const c_char,
    /// Per-constellation references for the PerSystem mode; a count other than 0 is
    /// refused in another mode.
    pub reference_per_system: *const SidereonRtkArcReferenceEntry,
    /// Number of per-system references.
    pub reference_per_system_count: usize,
    /// Measurement model.
    pub model: SidereonRtkMeasurementModel,
    /// Baseline prior sigma (metres). A static solve refuses a stated value.
    pub baseline_prior_sigma_m: f64,
    /// Ambiguity prior sigma (metres). A static solve refuses a stated value.
    pub ambiguity_prior_sigma_m: f64,
    /// Initial rover-minus-base ECEF baseline (metres).
    pub initial_baseline_m: [f64; 3],
    /// Sequential-update controls used by the static driver.
    pub update_options: SidereonRtkArcUpdateOptions,
    /// Optional preprocessing chained before the static solve.
    pub preprocessing: SidereonRtkArcPreprocessing,
    /// Float solve options.
    pub float_options: SidereonRtkFloatOptions,
    /// Fixed solve options.
    pub fixed_options: SidereonRtkFixedOptions,
    /// Residual validation options.
    pub residual_options: SidereonRtkResidualValidationOptions,
}

/// Static dual-frequency wide-lane fixed RTK solve config for paired raw RINEX
/// OBS plus SP3. Initialize with sidereon_rtk_rinex_wide_lane_fixed_config_init.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtkRinexWideLaneFixedConfig {
    /// Base-station ECEF position (metres).
    pub base_m: [f64; 3],
    /// RINEX dual-frequency arc-build options.
    pub arc_options: SidereonRtkRinexDualArcOptions,
    /// Reference-selection mode, a SidereonRtkArcReferenceMode value.
    pub reference_mode: u32,
    /// Fixed reference satellite id token for the Satellite mode (NULL otherwise, else refused).
    pub reference_satellite: *const c_char,
    /// Per-constellation references for the PerSystem mode; a count other than 0 is
    /// refused in another mode.
    pub reference_per_system: *const SidereonRtkArcReferenceEntry,
    /// Number of per-system references.
    pub reference_per_system_count: usize,
    /// Measurement model for the final narrow-lane solve.
    pub model: SidereonRtkMeasurementModel,
    /// Baseline prior sigma (metres). A static solve refuses a stated value.
    pub baseline_prior_sigma_m: f64,
    /// Ambiguity prior sigma (metres). A static solve refuses a stated value.
    pub ambiguity_prior_sigma_m: f64,
    /// Initial rover-minus-base ECEF baseline (metres).
    pub initial_baseline_m: [f64; 3],
    /// Sequential-update controls used by the static driver.
    pub update_options: SidereonRtkArcUpdateOptions,
    /// Float solve options.
    pub float_options: SidereonRtkFloatOptions,
    /// Fixed solve options.
    pub fixed_options: SidereonRtkFixedOptions,
    /// Residual validation options.
    pub residual_options: SidereonRtkResidualValidationOptions,
    /// Apply the core troposphere setup before the ionosphere-free combination.
    pub apply_troposphere: bool,
}

/// One receiver's dual-frequency code/carrier observation for RTK wide-lane and
/// ionosphere-free arc setup.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtkDualFrequencyObservation {
    /// Ambiguity id for this satellite arc.
    pub ambiguity_id: *const c_char,
    /// Band-1 pseudorange in metres.
    pub p1_m: f64,
    /// Band-2 pseudorange in metres.
    pub p2_m: f64,
    /// Band-1 carrier phase in cycles.
    pub phi1_cycles: f64,
    /// Band-2 carrier phase in cycles.
    pub phi2_cycles: f64,
    /// Band-1 carrier frequency in Hz.
    pub f1_hz: f64,
    /// Band-2 carrier frequency in Hz.
    pub f2_hz: f64,
    /// Whether lli1 carries a value.
    pub has_lli1: bool,
    /// Band-1 loss-of-lock indicator when has_lli1 is true.
    pub lli1: i64,
    /// Whether lli2 carries a value.
    pub has_lli2: bool,
    /// Band-2 loss-of-lock indicator when has_lli2 is true.
    pub lli2: i64,
}

/// Paired base/rover dual-frequency observation for one satellite.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtkDualFrequencySatelliteObservation {
    /// Physical satellite id token, e.g. "G05".
    pub sat_id: *const c_char,
    /// Base receiver observation.
    pub base: SidereonRtkDualFrequencyObservation,
    /// Rover receiver observation.
    pub rover: SidereonRtkDualFrequencyObservation,
}

/// One dual-frequency RTK arc epoch for wide-lane fixing and ionosphere-free
/// setup.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtkDualFrequencyArcEpoch {
    /// Split Julian day whole part.
    pub jd_whole: f64,
    /// Split Julian day fractional part.
    pub jd_fraction: f64,
    /// Optional deterministic epoch sort key. NULL means absent.
    pub epoch_sort_key: *const c_char,
    /// Whether gap_time_s carries a value.
    pub has_gap_time_s: bool,
    /// Comparable gap coordinate in seconds when has_gap_time_s is true.
    pub gap_time_s: f64,
    /// Pointer to observation_count paired satellite observations.
    pub observations: *const SidereonRtkDualFrequencySatelliteObservation,
    /// Number of paired satellite observations.
    pub observation_count: usize,
    /// Shared receive-time satellite ECEF positions (metres).
    pub satellite_positions: *const SidereonRtkArcPositionEntry,
    /// Number of shared positions.
    pub satellite_position_count: usize,
    /// Transmit-time base satellite ECEF positions; NULL takes the shared ones,
    /// an empty list is refused.
    pub base_satellite_positions: *const SidereonRtkArcPositionEntry,
    /// Number of base positions.
    pub base_satellite_position_count: usize,
    /// Transmit-time rover satellite ECEF positions; NULL takes the shared ones,
    /// an empty list is refused.
    pub rover_satellite_positions: *const SidereonRtkArcPositionEntry,
    /// Number of rover positions.
    pub rover_satellite_position_count: usize,
    /// Whether an optional rover ECEF velocity is present.
    pub has_velocity_mps: bool,
    /// Rover ECEF velocity (metres/second) for downstream prediction.
    pub velocity_mps: [f64; 3],
    /// Whether an optional epoch time coordinate is present.
    pub has_prediction_time: bool,
    /// Epoch time coordinate (seconds) for downstream prediction.
    pub prediction_time_s: f64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtkDualFrequencyArcEpochV2 {
    pub legacy: SidereonRtkDualFrequencyArcEpoch,
    pub has_gap_epoch: bool,
    pub gap_epoch: *const SidereonExactEpoch,
    pub has_prediction_epoch: bool,
    pub prediction_epoch: *const SidereonExactEpoch,
}

/// Dual-frequency cycle-slip preprocessing config for a wide-lane RTK arc.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtkDualCycleSlipConfig {
    /// Cycle-slip policy, a SidereonRtkCycleSlipPolicy value.
    pub policy: u32,
    /// Cycle-slip detector options.
    pub options: SidereonCycleSlipOptions,
}

/// Melbourne-Wubbena wide-lane integer estimation controls.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtkWideLaneOptions {
    /// Minimum epochs required per ambiguity fragment.
    pub min_epochs: usize,
    /// Integer acceptance tolerance in cycles.
    pub tolerance_cycles: f64,
    /// Drop short fragments instead of failing.
    pub skip_short_fragments: bool,
}

/// ABI version for SidereonRtkRinexWideLaneOptions.
pub const SIDEREON_RTK_RINEX_WIDE_LANE_OPTIONS_ABI_VERSION: u32 = 1;

/// Options of `sidereon_solve_wide_lane_fixed_rinex_rtk_baseline_with_options`.
/// Initialize with `sidereon_rtk_rinex_wide_lane_options_init`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtkRinexWideLaneOptions {
    /// Must remain the initialized `sizeof(SidereonRtkRinexWideLaneOptions)`.
    pub struct_size: u32,
    /// Must remain SIDEREON_RTK_RINEX_WIDE_LANE_OPTIONS_ABI_VERSION.
    pub abi_version: u32,
    /// Whether cycle slips are searched for. When false, `cycle_slip` is not read.
    pub has_cycle_slip: bool,
    /// Policy and thresholds of the dual-frequency cycle-slip preprocessing.
    pub cycle_slip: SidereonRtkDualCycleSlipConfig,
    /// Controls of the wide-lane integer estimate.
    pub wide_lane: SidereonRtkWideLaneOptions,
}

/// Wide-lane RTK arc driver configuration, mirroring
/// sidereon_core::rtk_filter::RtkWideLaneArcConfig.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtkWideLaneArcConfig {
    /// Base-station ECEF position (metres).
    pub base_m: [f64; 3],
    /// Reference-selection mode, a SidereonRtkArcReferenceMode value.
    pub reference_mode: u32,
    /// Fixed reference satellite id token for the Satellite mode (NULL otherwise, else refused).
    pub reference_satellite: *const c_char,
    /// Per-constellation references for the PerSystem mode; a count other than 0 is
    /// refused in another mode.
    pub reference_per_system: *const SidereonRtkArcReferenceEntry,
    /// Number of per-system references.
    pub reference_per_system_count: usize,
    /// Wide-lane estimation controls.
    pub options: SidereonRtkWideLaneOptions,
    /// Whether cycle_slip carries a value. The init functions write true: arcs are
    /// split at cycle slips.
    pub has_cycle_slip: bool,
    /// Optional dual-frequency cycle-slip preprocessing.
    pub cycle_slip: SidereonRtkDualCycleSlipConfig,
}

/// Ionosphere-free RTK arc setup configuration, mirroring
/// sidereon_core::rtk_filter::RtkIonosphereFreeArcConfig.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtkIonosphereFreeArcConfig {
    /// Base-station ECEF position (metres).
    pub base_m: [f64; 3],
    /// Initial rover-minus-base ECEF baseline (metres).
    pub initial_baseline_m: [f64; 3],
    /// Reference-selection mode, a SidereonRtkArcReferenceMode value.
    pub reference_mode: u32,
    /// Fixed reference satellite id token for the Satellite mode (NULL otherwise, else refused).
    pub reference_satellite: *const c_char,
    /// Per-constellation references for the PerSystem mode; a count other than 0 is
    /// refused in another mode.
    pub reference_per_system: *const SidereonRtkArcReferenceEntry,
    /// Number of per-system references.
    pub reference_per_system_count: usize,
    /// Apply the core troposphere setup before the ionosphere-free combination.
    pub apply_troposphere: bool,
}

/// One fixed wide-lane ambiguity result.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtkWideLaneCycle {
    /// Ambiguity id.
    pub id: SidereonRtkId,
    /// Fixed wide-lane cycles.
    pub cycles: i64,
}

/// One RTK ambiguity-id keyed floating value.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtkMapValue {
    /// Ambiguity id.
    pub id: SidereonRtkId,
    /// Map value.
    pub value: f64,
}

/// One ambiguity-id to satellite-token output row.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtkAmbiguitySatelliteOut {
    /// Ambiguity id.
    pub id: SidereonRtkId,
    /// Physical satellite id token.
    pub sat_id: SidereonSatelliteToken,
}

/// One output RTK arc observation with fixed-size string storage.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtkArcObservationOut {
    /// Physical satellite id token.
    pub sat_id: SidereonSatelliteToken,
    /// Ambiguity id.
    pub ambiguity_id: SidereonRtkId,
    /// Code pseudorange (metres).
    pub code_m: f64,
    /// Carrier phase range (metres).
    pub phase_m: f64,
    /// Whether the optional loss-of-lock indicator is present.
    pub has_lli: bool,
    /// Loss-of-lock indicator when has_lli is true.
    pub lli: i64,
}

/// One output satellite-id keyed ECEF position entry.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtkArcPositionOut {
    /// Satellite id token.
    pub id: SidereonSatelliteToken,
    /// Satellite ECEF position (metres).
    pub pos: [f64; 3],
}

/// One ionosphere-free output epoch's array lengths and optional fields.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtkArcEpochOutMetadata {
    /// Number of base observations.
    pub base_count: usize,
    /// Number of rover observations.
    pub rover_count: usize,
    /// Number of shared positions.
    pub satellite_position_count: usize,
    /// Number of base positions.
    pub base_satellite_position_count: usize,
    /// Number of rover positions.
    pub rover_satellite_position_count: usize,
    /// Whether velocity_mps carries a value.
    pub has_velocity_mps: bool,
    /// Rover ECEF velocity (metres/second) when present.
    pub velocity_mps: [f64; 3],
    /// Whether prediction_time_s carries a value.
    pub has_prediction_time: bool,
    /// Epoch time coordinate (seconds) when present.
    pub prediction_time_s: f64,
}

/// One output dual-frequency observation with fixed-size ambiguity-id storage.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtkDualFrequencyObservationOut {
    /// Ambiguity id.
    pub ambiguity_id: SidereonRtkId,
    /// Band-1 pseudorange in metres.
    pub p1_m: f64,
    /// Band-2 pseudorange in metres.
    pub p2_m: f64,
    /// Band-1 carrier phase in cycles.
    pub phi1_cycles: f64,
    /// Band-2 carrier phase in cycles.
    pub phi2_cycles: f64,
    /// Band-1 carrier frequency in Hz.
    pub f1_hz: f64,
    /// Band-2 carrier frequency in Hz.
    pub f2_hz: f64,
    /// Whether the band-1 loss-of-lock indicator is present.
    pub has_lli1: bool,
    /// Band-1 loss-of-lock indicator when has_lli1 is true.
    pub lli1: i64,
    /// Whether the band-2 loss-of-lock indicator is present.
    pub has_lli2: bool,
    /// Band-2 loss-of-lock indicator when has_lli2 is true.
    pub lli2: i64,
}

/// One output dual-frequency satellite observation with fixed-size satellite
/// and ambiguity-id storage.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtkDualFrequencySatelliteObservationOut {
    /// Physical satellite id token.
    pub sat_id: SidereonSatelliteToken,
    /// Base receiver observation.
    pub base: SidereonRtkDualFrequencyObservationOut,
    /// Rover receiver observation.
    pub rover: SidereonRtkDualFrequencyObservationOut,
}

/// One dual-frequency RINEX RTK arc epoch's time, array lengths, and optional
/// fields. Read epoch_sort_key with the corresponding string accessor.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtkRinexDualFrequencyArcEpochOutMetadata {
    /// Split Julian day whole part.
    pub jd_whole: f64,
    /// Split Julian day fractional part.
    pub jd_fraction: f64,
    /// Whether gap_time_s carries a value.
    pub has_gap_time_s: bool,
    /// Comparable gap coordinate in seconds when present.
    pub gap_time_s: f64,
    /// Number of paired satellite observations.
    pub observation_count: usize,
    /// Number of shared positions.
    pub satellite_position_count: usize,
    /// Number of base transmit-time positions.
    pub base_satellite_position_count: usize,
    /// Number of rover transmit-time positions.
    pub rover_satellite_position_count: usize,
    /// Whether velocity_mps carries a value.
    pub has_velocity_mps: bool,
    /// Rover ECEF velocity in metres/second when present.
    pub velocity_mps: [f64; 3],
    /// Whether prediction_time_s carries a value.
    pub has_prediction_time: bool,
    /// Epoch time coordinate in seconds when present.
    pub prediction_time_s: f64,
}

/// A solved sequential RTK arc. Opaque to C. Create with sidereon_solve_rtk_arc;
/// read with the sidereon_rtk_arc_solution_* accessors; release with
/// sidereon_rtk_arc_solution_free.
pub struct SidereonRtkArcSolution {
    pub(crate) inner: RtkArcSolution,
}

/// A solved static RTK arc. Opaque to C. Create with
/// sidereon_solve_static_rtk_arc; read with the
/// sidereon_rtk_static_arc_solution_* accessors; release with
/// sidereon_rtk_static_arc_solution_free.
pub struct SidereonRtkStaticArcSolution {
    pub(crate) inner: RtkStaticArcSolution,
}

/// A wide-lane fixed RTK arc. Opaque to C. Create with
/// sidereon_fix_wide_lane_rtk_arc; read with the
/// sidereon_rtk_wide_lane_arc_solution_* accessors; release with
/// sidereon_rtk_wide_lane_arc_solution_free.
pub struct SidereonRtkWideLaneArcSolution {
    pub(crate) inner: RtkWideLaneArcSolution,
}

/// An ionosphere-free RTK arc setup. Opaque to C. Create with
/// sidereon_prepare_ionosphere_free_rtk_arc; read with the
/// sidereon_rtk_ionosphere_free_arc_solution_* accessors; release with
/// sidereon_rtk_ionosphere_free_arc_solution_free.
pub struct SidereonRtkIonosphereFreeArcSolution {
    pub(crate) inner: RtkIonosphereFreeArcSolution,
}

/// A static dual-frequency wide-lane fixed RTK solution built from RINEX OBS.
/// Create with sidereon_solve_wide_lane_fixed_rinex_rtk_baseline; read with the
/// sidereon_rtk_wide_lane_fixed_rinex_solution_* accessors; release with
/// sidereon_rtk_wide_lane_fixed_rinex_solution_free.
pub struct SidereonRtkWideLaneFixedRinexSolution {
    pub(crate) inner: RtkWideLaneFixedStaticArcSolution,
}

/// ABI version for `SidereonRtkWideLaneFixedArcConfig`.
pub const SIDEREON_RTK_WIDE_LANE_FIXED_ARC_CONFIG_ABI_VERSION: u32 = 1;

/// Final solve branch selected by `SidereonRtkWideLaneFixedArcConfig` and
/// reported on `SidereonRtkWideLaneFixedArcSolution`.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonRtkWideLaneFixedArcSolveBranch {
    /// Batch static float + LAMBDA fixed solve (`RtkWideLaneFixedArcSolveConfig::Static`).
    Static = 0,
    /// Sequential per-epoch filter solve (`RtkWideLaneFixedArcSolveConfig::Sequential`).
    Sequential = 1,
}

/// Integer-method marker mirroring `sidereon_core::rtk_filter::RtkWideLaneFixedArcIntegerMethod`.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonRtkWideLaneFixedArcIntegerMethod {
    /// Static wide-lane + narrow-lane LAMBDA branch.
    WideLaneNarrowLaneLambda = 0,
    /// Sequential wide-lane + narrow-lane branch.
    WideLaneNarrowLaneSequential = 1,
}

/// Combined arc-level configuration for `sidereon_solve_wide_lane_fixed_rtk_arc`
/// and `sidereon_solve_wide_lane_fixed_rtk_arc_v2`, mirroring
/// `sidereon_core::rtk_filter::RtkWideLaneFixedArcConfig`.
/// Initialize with `sidereon_rtk_wide_lane_fixed_arc_config_init`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtkWideLaneFixedArcConfig {
    /// Must equal `SIDEREON_RTK_WIDE_LANE_FIXED_ARC_CONFIG_ABI_VERSION`.
    pub abi_version: u32,
    /// Wide-lane stage configuration.
    pub wide_lane: SidereonRtkWideLaneArcConfig,
    /// Ionosphere-free conversion configuration.
    pub ionosphere_free: SidereonRtkIonosphereFreeArcConfig,
    /// Selected final branch (`SidereonRtkWideLaneFixedArcSolveBranch`).
    pub solve_branch: u32,
    /// Static branch configuration (read when `solve_branch == Static`; the other
    /// one is not looked at).
    pub static_config: SidereonRtkStaticArcConfig,
    /// Sequential branch configuration (read when `solve_branch == Sequential`).
    pub sequential_config: SidereonRtkArcConfig,
}

/// Metadata for an arc-level wide-lane fixed RTK solution, mirroring
/// `sidereon_core::rtk_filter::RtkWideLaneFixedArcMetadata`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtkWideLaneFixedArcMetadata {
    /// Final path marker (`SidereonRtkWideLaneFixedArcIntegerMethod`).
    pub integer_method: u32,
    /// True after wide-lane fixing succeeded.
    pub wide_lane_fixed: bool,
    /// Number of filtered wide-lane integer ambiguity entries.
    pub wide_lane_ambiguity_count: usize,
    /// Number of satellites dropped by cycle-slip preprocessing.
    pub dropped_cycle_slip_sat_count: usize,
    /// Number of split cycle-slip arcs.
    pub split_cycle_slip_arc_count: usize,
}

/// Combined dual-frequency wide-lane fixed RTK arc solution (`Static` or
/// `Sequential`). Opaque to C. Create with
/// `sidereon_solve_wide_lane_fixed_rtk_arc` or
/// `sidereon_solve_wide_lane_fixed_rtk_arc_v2`; release with
/// `sidereon_rtk_wide_lane_fixed_arc_solution_free`.
pub struct SidereonRtkWideLaneFixedArcSolution {
    pub(crate) inner: RtkWideLaneFixedArcSolution,
}

/// Metadata for the combined wide-lane fixed RINEX RTK solution.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtkWideLaneFixedRinexMetadata {
    /// True when at least one wide-lane ambiguity was fixed and used downstream.
    pub wide_lane_fixed: bool,
    /// Number of fixed wide-lane ambiguity rows.
    pub wide_lane_ambiguity_count: usize,
    /// Number of satellites dropped by dual-frequency cycle-slip preprocessing.
    pub dropped_cycle_slip_sat_count: usize,
    /// Number of split cycle-slip arcs.
    pub split_cycle_slip_arc_count: usize,
}

/// Selected solve mode for a static reference-station coordinate.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonStaticReferenceStationMode {
    /// Code-DGNSS corrected pseudoranges stacked in a static solve.
    CodeDgnss = 0,
    /// Carrier RTK float baseline added to the reference coordinate.
    CarrierFloat = 1,
    /// Carrier RTK fixed baseline added to the reference coordinate.
    CarrierFixed = 2,
}

/// Fix status label for a static reference-station coordinate.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonStaticReferenceFixStatus {
    /// Code-DGNSS solution.
    CodeDgnss = 0,
    /// Carrier RTK float solution.
    CarrierFloat = 1,
    /// Carrier RTK fixed solution.
    CarrierFixed = 2,
}

/// Status for one enabled static reference-station mode.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonStaticReferenceModeStatus {
    /// The mode solved.
    Solved = 0,
    /// The mode failed.
    Failed = 1,
}

/// Static reference-station RINEX solve config. Initialize with
/// sidereon_static_reference_station_rinex_config_init. The carrier field uses
/// the same options as sidereon_solve_static_rinex_rtk_baseline; its base_m is
/// ignored and reference_position_m is used as the known reference coordinate.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonStaticReferenceStationRinexConfig {
    /// Known reference-station ECEF coordinate in metres.
    pub reference_position_m: [f64; 3],
    /// Enable the code-DGNSS static mode.
    pub enable_code_dgnss: bool,
    /// Enable the carrier RTK static mode.
    pub enable_carrier_rtk: bool,
    /// Include geodetic coordinates in the selected result.
    pub with_geodetic: bool,
    /// Carrier RTK options, not looked at when enable_carrier_rtk is false.
    pub carrier: SidereonRtkRinexStaticBaselineConfig,
}

/// Static reference-station solve metadata.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonStaticReferenceStationMetadata {
    /// Selected solve mode, a SidereonStaticReferenceStationMode value.
    pub mode: u32,
    /// Reported fix status, a SidereonStaticReferenceFixStatus value.
    pub fix_status: u32,
    /// Whether geodetic carries a value.
    pub has_geodetic: bool,
    /// Geodetic coordinate when requested.
    pub geodetic: SidereonGeodetic,
    /// Baseline length, rover minus reference, metres.
    pub baseline_m: f64,
    /// Whether a code-DGNSS nested solution is present.
    pub has_code_solution: bool,
    /// Whether a carrier RTK nested solution is present.
    pub has_carrier_solution: bool,
    /// Number of selected-mode diagnostic rows.
    pub diagnostic_count: usize,
    /// Number of per-mode attempt reports.
    pub mode_report_count: usize,
    /// Carrier integer status when a carrier solution is present.
    pub carrier_integer_status: SidereonRtkIntegerStatus,
    /// Whether carrier_integer_ratio carries a value.
    pub has_carrier_integer_ratio: bool,
    /// Carrier integer ratio when present.
    pub carrier_integer_ratio: f64,
    /// Number of code-DGNSS diagnostic rows when present.
    pub code_diagnostic_count: usize,
    /// Number of carrier diagnostic rows when present.
    pub carrier_diagnostic_count: usize,
}

/// Per-epoch diagnostic row from a static reference-station solve.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonStaticReferenceEpochDiagnostic {
    /// Mode that produced this diagnostic row.
    pub mode: u32,
    /// Epoch index in the assembled mode input.
    pub epoch_index: usize,
    /// Number of used satellites.
    pub used_satellite_count: usize,
    /// Number of rejected satellites.
    pub rejected_satellite_count: usize,
    /// Whether code_residual_rms_m carries a value.
    pub has_code_residual_rms_m: bool,
    /// Code residual RMS in metres.
    pub code_residual_rms_m: f64,
    /// Whether phase_residual_rms_m carries a value.
    pub has_phase_residual_rms_m: bool,
    /// Carrier residual RMS in metres.
    pub phase_residual_rms_m: f64,
    /// Whether residual_rms_m carries a value.
    pub has_residual_rms_m: bool,
    /// Total unweighted residual RMS in metres.
    pub residual_rms_m: f64,
}

/// Per-mode attempt report from a static reference-station solve.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonStaticReferenceModeReport {
    /// Attempted mode.
    pub mode: u32,
    /// Attempt status, a SidereonStaticReferenceModeStatus value.
    pub status: u32,
    /// Number of solved epochs.
    pub used_epochs: usize,
    /// Number of skipped raw RINEX epochs.
    pub skipped_epochs: usize,
    /// Number of measurements used by the final solve.
    pub used_measurements: usize,
    /// Whether a failure string exists for this mode.
    pub has_error: bool,
}

/// A solved static reference-station coordinate. Create with
/// sidereon_solve_static_reference_station_rinex; read with
/// sidereon_static_reference_station_solution_* accessors; release with
/// sidereon_static_reference_station_solution_free.
pub struct SidereonStaticReferenceStationSolution {
    pub(crate) inner: StaticReferenceStationSolution,
}

/// Initialize SidereonRtkArcUpdateOptions with the engine RTK defaults.
///
/// Safety: options must point to a writable SidereonRtkArcUpdateOptions.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_arc_update_options_init(
    options: *mut SidereonRtkArcUpdateOptions,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_rtk_arc_update_options_init",
        SidereonStatus::Panic,
        || {
            let options = c_try!(require_out(
                options,
                "sidereon_rtk_arc_update_options_init",
                "options"
            ));
            *options = default_rtk_arc_update_options_value();
            SidereonStatus::Ok
        },
    )
}

/// Initialize RINEX single-frequency RTK arc options with GPS C1C/L1C defaults.
///
/// Safety: options must point to a writable SidereonRtkRinexArcOptions.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_rinex_arc_options_init(
    options: *mut SidereonRtkRinexArcOptions,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_rtk_rinex_arc_options_init",
        SidereonStatus::Panic,
        || {
            let options = c_try!(require_out(
                options,
                "sidereon_rtk_rinex_arc_options_init",
                "options"
            ));
            *options = default_rtk_rinex_arc_options();
            SidereonStatus::Ok
        },
    )
}

/// Initialize RINEX dual-frequency RTK arc options with GPS L1/L2 defaults.
///
/// Safety: options must point to a writable SidereonRtkRinexDualArcOptions.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_rinex_dual_arc_options_init(
    options: *mut SidereonRtkRinexDualArcOptions,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_rtk_rinex_dual_arc_options_init",
        SidereonStatus::Panic,
        || {
            let options = c_try!(require_out(
                options,
                "sidereon_rtk_rinex_dual_arc_options_init",
                "options"
            ));
            *options = default_rtk_rinex_dual_arc_options();
            SidereonStatus::Ok
        },
    )
}

/// Initialize static RINEX RTK baseline config with engine defaults.
///
/// Safety: config must point to a writable SidereonRtkRinexStaticBaselineConfig.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_rinex_static_baseline_config_init(
    config: *mut SidereonRtkRinexStaticBaselineConfig,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_rtk_rinex_static_baseline_config_init",
        SidereonStatus::Panic,
        || {
            let config = c_try!(require_out(
                config,
                "sidereon_rtk_rinex_static_baseline_config_init",
                "config"
            ));
            *config = default_rtk_rinex_static_baseline_config();
            SidereonStatus::Ok
        },
    )
}

/// Initialize dual-frequency wide-lane fixed RINEX RTK config with defaults.
///
/// Safety: config must point to a writable SidereonRtkRinexWideLaneFixedConfig.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_rinex_wide_lane_fixed_config_init(
    config: *mut SidereonRtkRinexWideLaneFixedConfig,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_rtk_rinex_wide_lane_fixed_config_init",
        SidereonStatus::Panic,
        || {
            let config = c_try!(require_out(
                config,
                "sidereon_rtk_rinex_wide_lane_fixed_config_init",
                "config"
            ));
            *config = default_rtk_rinex_wide_lane_fixed_config();
            SidereonStatus::Ok
        },
    )
}

/// Initialize `SidereonRtkRinexWideLaneOptions` with the choices of
/// `sidereon_solve_wide_lane_fixed_rinex_rtk_baseline`, the engine's defaults: an
/// arc is split at a detected cycle slip, and a part with fewer than 10 epochs is
/// left out.
///
/// Safety: out_options must point to writable storage for one
/// SidereonRtkRinexWideLaneOptions.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_rinex_wide_lane_options_init(
    out_options: *mut SidereonRtkRinexWideLaneOptions,
) -> SidereonStatus {
    const FN: &str = "sidereon_rtk_rinex_wide_lane_options_init";
    ffi_boundary(FN, SidereonStatus::Panic, || {
        let out = c_try!(require_uninit_out(out_options, FN, "out_options"));
        out.write(default_rtk_rinex_wide_lane_options());
        SidereonStatus::Ok
    })
}

/// Initialize an arc-level `SidereonRtkWideLaneFixedArcConfig` with engine defaults
/// (Static branch selected by default).
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_wide_lane_fixed_arc_config_init(
    out_config: *mut SidereonRtkWideLaneFixedArcConfig,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtk_wide_lane_fixed_arc_config_init";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_uninit_out(out_config, OP, "out_config"));
        out.write(SidereonRtkWideLaneFixedArcConfig {
            abi_version: SIDEREON_RTK_WIDE_LANE_FIXED_ARC_CONFIG_ABI_VERSION,
            wide_lane: default_rtk_wide_lane_arc_config(),
            ionosphere_free: default_rtk_ionosphere_free_arc_config(),
            solve_branch: SidereonRtkWideLaneFixedArcSolveBranch::Static as u32,
            static_config: default_rtk_static_arc_config(),
            sequential_config: default_rtk_arc_config(),
        });
        SidereonStatus::Ok
    })
}

/// Initialize static reference-station RINEX config with engine defaults.
///
/// Safety: config must point to a writable
/// SidereonStaticReferenceStationRinexConfig.
#[no_mangle]
pub unsafe extern "C" fn sidereon_static_reference_station_rinex_config_init(
    config: *mut SidereonStaticReferenceStationRinexConfig,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_static_reference_station_rinex_config_init",
        SidereonStatus::Panic,
        || {
            let config = c_try!(require_out(
                config,
                "sidereon_static_reference_station_rinex_config_init",
                "config"
            ));
            *config = default_static_reference_station_rinex_config();
            SidereonStatus::Ok
        },
    )
}

/// Copy the static-arc float rover-minus-base ECEF baseline into out_xyz.
///
/// Safety: solution is a live handle; out_xyz points to at least len doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_static_arc_solution_float_baseline_ecef(
    solution: *const SidereonRtkStaticArcSolution,
    out_xyz: *mut f64,
    len: usize,
) -> SidereonStatus {
    clear_outputs!([out_xyz => len.min(3)], [solution]);
    ffi_boundary(
        "sidereon_rtk_static_arc_solution_float_baseline_ecef",
        SidereonStatus::Panic,
        || {
            let solution = c_try!(require_ref(
                solution,
                "sidereon_rtk_static_arc_solution_float_baseline_ecef",
                "solution"
            ));
            c_try!(copy_exact_f64s(
                "sidereon_rtk_static_arc_solution_float_baseline_ecef",
                "out_xyz",
                out_xyz,
                len,
                &solution.inner.float_solution.baseline_m,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Copy the static-arc fixed rover-minus-base ECEF baseline into out_xyz.
///
/// Safety: solution is a live handle; out_xyz points to at least len doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_static_arc_solution_fixed_baseline_ecef(
    solution: *const SidereonRtkStaticArcSolution,
    out_xyz: *mut f64,
    len: usize,
) -> SidereonStatus {
    clear_outputs!([out_xyz => len.min(3)], [solution]);
    ffi_boundary(
        "sidereon_rtk_static_arc_solution_fixed_baseline_ecef",
        SidereonStatus::Panic,
        || {
            let solution = c_try!(require_ref(
                solution,
                "sidereon_rtk_static_arc_solution_fixed_baseline_ecef",
                "solution"
            ));
            c_try!(copy_exact_f64s(
                "sidereon_rtk_static_arc_solution_fixed_baseline_ecef",
                "out_xyz",
                out_xyz,
                len,
                &solution.inner.fixed_solution.fixed_solution.baseline_m,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Copy static-arc float metadata into *out_metadata.
///
/// Safety: solution is a live handle; out_metadata points to a
/// SidereonRtkFloatMetadata.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_static_arc_solution_float_metadata(
    solution: *const SidereonRtkStaticArcSolution,
    out_metadata: *mut SidereonRtkFloatMetadata,
) -> SidereonStatus {
    let cleared = clear_outputs!([out_metadata], [solution]);
    mark_refused(cleared, out_metadata, |out| {
        out.status = SidereonRtkSolveStatus::MaxIterations
    });
    ffi_boundary(
        "sidereon_rtk_static_arc_solution_float_metadata",
        SidereonStatus::Panic,
        || {
            let out_metadata = c_try!(require_out(
                out_metadata,
                "sidereon_rtk_static_arc_solution_float_metadata",
                "out_metadata"
            ));
            let solution = c_try!(require_ref(
                solution,
                "sidereon_rtk_static_arc_solution_float_metadata",
                "solution"
            ));
            *out_metadata = rtk_float_metadata(&solution.inner.float_solution);
            SidereonStatus::Ok
        },
    )
}

/// Copy static-arc fixed metadata into *out_metadata.
///
/// Safety: solution is a live handle; out_metadata points to a
/// SidereonRtkFixedMetadata.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_static_arc_solution_fixed_metadata(
    solution: *const SidereonRtkStaticArcSolution,
    out_metadata: *mut SidereonRtkFixedMetadata,
) -> SidereonStatus {
    let cleared = clear_outputs!([out_metadata], [solution]);
    mark_refused(cleared, out_metadata, |out| {
        out.status = SidereonRtkSolveStatus::MaxIterations;
        out.integer_status = SidereonRtkIntegerStatus::NotFixed;
    });
    ffi_boundary(
        "sidereon_rtk_static_arc_solution_fixed_metadata",
        SidereonStatus::Panic,
        || {
            let out_metadata = c_try!(require_out(
                out_metadata,
                "sidereon_rtk_static_arc_solution_fixed_metadata",
                "out_metadata"
            ));
            let solution = c_try!(require_ref(
                solution,
                "sidereon_rtk_static_arc_solution_fixed_metadata",
                "solution"
            ));
            *out_metadata = rtk_fixed_metadata(&solution.inner.fixed_solution);
            SidereonStatus::Ok
        },
    )
}

/// Copy static-arc geometry observability and covariance-validation diagnostics
/// into *out_geometry_quality.
///
/// Safety: solution is a live handle; out_geometry_quality points to a
/// SidereonGeometryQuality.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_static_arc_solution_geometry_quality(
    solution: *const SidereonRtkStaticArcSolution,
    out_geometry_quality: *mut SidereonGeometryQuality,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_rtk_static_arc_solution_geometry_quality",
        SidereonStatus::Panic,
        || {
            let out_geometry_quality = c_try!(require_out(
                out_geometry_quality,
                "sidereon_rtk_static_arc_solution_geometry_quality",
                "out_geometry_quality"
            ));
            *out_geometry_quality = empty_geometry_quality();
            let solution = c_try!(require_ref(
                solution,
                "sidereon_rtk_static_arc_solution_geometry_quality",
                "solution"
            ));
            *out_geometry_quality = geometry_quality_to_c(&solution.inner.geometry_quality);
            SidereonStatus::Ok
        },
    )
}

/// Copy static-arc float ambiguity estimates in metres. Variable-length output
/// contract.
///
/// Safety: solution is a live handle; out points to len SidereonRtkAmbiguity or
/// NULL when 0; out_written and out_required point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_static_arc_solution_float_ambiguities(
    solution: *const SidereonRtkStaticArcSolution,
    out: *mut SidereonRtkAmbiguity,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [solution]);
    ffi_boundary(
        "sidereon_rtk_static_arc_solution_float_ambiguities",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_rtk_static_arc_solution_float_ambiguities",
                out_written,
                out_required
            ));
            let solution = c_try!(require_ref(
                solution,
                "sidereon_rtk_static_arc_solution_float_ambiguities",
                "solution"
            ));
            let rows = rtk_ambiguities_to_c(&solution.inner.float_solution.ambiguities_m);
            c_try!(copy_prefix_to_c(
                "sidereon_rtk_static_arc_solution_float_ambiguities",
                "out",
                &rows,
                out,
                len,
                out_written,
                out_required,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Copy static-arc fixed-solve free ambiguity estimates in metres. Variable-
/// length output contract.
///
/// Safety: solution is a live handle; out points to len SidereonRtkAmbiguity or
/// NULL when 0; out_written and out_required point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_static_arc_solution_fixed_free_ambiguities(
    solution: *const SidereonRtkStaticArcSolution,
    out: *mut SidereonRtkAmbiguity,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [solution]);
    ffi_boundary(
        "sidereon_rtk_static_arc_solution_fixed_free_ambiguities",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_rtk_static_arc_solution_fixed_free_ambiguities",
                out_written,
                out_required
            ));
            let solution = c_try!(require_ref(
                solution,
                "sidereon_rtk_static_arc_solution_fixed_free_ambiguities",
                "solution"
            ));
            let rows = rtk_ambiguities_to_c(
                &solution
                    .inner
                    .fixed_solution
                    .fixed_solution
                    .free_ambiguities_m,
            );
            c_try!(copy_prefix_to_c(
                "sidereon_rtk_static_arc_solution_fixed_free_ambiguities",
                "out",
                &rows,
                out,
                len,
                out_written,
                out_required,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Copy static-arc fixed integer ambiguities. Variable-length output contract.
///
/// Safety: solution is a live handle; out points to len
/// SidereonRtkFixedAmbiguity or NULL when 0; out_written and out_required point
/// to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_static_arc_solution_fixed_ambiguities(
    solution: *const SidereonRtkStaticArcSolution,
    out: *mut SidereonRtkFixedAmbiguity,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [solution]);
    ffi_boundary(
        "sidereon_rtk_static_arc_solution_fixed_ambiguities",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_rtk_static_arc_solution_fixed_ambiguities",
                out_written,
                out_required
            ));
            let solution = c_try!(require_ref(
                solution,
                "sidereon_rtk_static_arc_solution_fixed_ambiguities",
                "solution"
            ));
            let rows = c_try!(rtk_fixed_ambiguities_to_c(
                "sidereon_rtk_static_arc_solution_fixed_ambiguities",
                &solution.inner.fixed_solution,
            ));
            c_try!(copy_prefix_to_c(
                "sidereon_rtk_static_arc_solution_fixed_ambiguities",
                "out",
                &rows,
                out,
                len,
                out_written,
                out_required,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Copy static-arc ambiguity ids. Variable-length output contract.
///
/// Safety: solution is a live handle; out points to len SidereonRtkId or NULL
/// when 0; out_written and out_required point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_static_arc_solution_ambiguity_ids(
    solution: *const SidereonRtkStaticArcSolution,
    out: *mut SidereonRtkId,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [solution]);
    ffi_boundary(
        "sidereon_rtk_static_arc_solution_ambiguity_ids",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_rtk_static_arc_solution_ambiguity_ids",
                out_written,
                out_required
            ));
            let solution = c_try!(require_ref(
                solution,
                "sidereon_rtk_static_arc_solution_ambiguity_ids",
                "solution"
            ));
            let rows: Vec<SidereonRtkId> = solution
                .inner
                .ambiguity_ids
                .iter()
                .map(|id| rtk_id_token(id))
                .collect();
            c_try!(copy_prefix_to_c(
                "sidereon_rtk_static_arc_solution_ambiguity_ids",
                "out",
                &rows,
                out,
                len,
                out_written,
                out_required,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Copy static-arc ambiguity-id to satellite-token rows. Variable-length output
/// contract.
///
/// Safety: solution is a live handle; out points to len
/// SidereonRtkAmbiguitySatelliteOut or NULL when 0; out_written and out_required
/// point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_static_arc_solution_ambiguity_satellites(
    solution: *const SidereonRtkStaticArcSolution,
    out: *mut SidereonRtkAmbiguitySatelliteOut,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [solution]);
    ffi_boundary(
        "sidereon_rtk_static_arc_solution_ambiguity_satellites",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_rtk_static_arc_solution_ambiguity_satellites",
                out_written,
                out_required
            ));
            let solution = c_try!(require_ref(
                solution,
                "sidereon_rtk_static_arc_solution_ambiguity_satellites",
                "solution"
            ));
            let rows = rtk_ambiguity_satellites_to_c(&solution.inner.ambiguity_satellites);
            c_try!(copy_prefix_to_c(
                "sidereon_rtk_static_arc_solution_ambiguity_satellites",
                "out",
                &rows,
                out,
                len,
                out_written,
                out_required,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Copy static-arc references. Variable-length output contract.
///
/// Safety: solution is a live handle; out points to len
/// SidereonRtkArcReferenceOut or NULL when 0; out_written and out_required point
/// to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_static_arc_solution_references(
    solution: *const SidereonRtkStaticArcSolution,
    out: *mut SidereonRtkArcReferenceOut,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [solution]);
    ffi_boundary(
        "sidereon_rtk_static_arc_solution_references",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_rtk_static_arc_solution_references",
                out_written,
                out_required
            ));
            let solution = c_try!(require_ref(
                solution,
                "sidereon_rtk_static_arc_solution_references",
                "solution"
            ));
            let rows: Vec<SidereonRtkArcReferenceOut> = solution
                .inner
                .references
                .iter()
                .map(|(system, reference_id)| SidereonRtkArcReferenceOut {
                    system: rtk_id_token(system),
                    reference_id: rtk_id_token(reference_id),
                })
                .collect();
            c_try!(copy_prefix_to_c(
                "sidereon_rtk_static_arc_solution_references",
                "out",
                &rows,
                out,
                len,
                out_written,
                out_required,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Copy static-arc satellites dropped by preprocessing. Variable-length output
/// contract.
///
/// Safety: solution is a live handle; out points to len SidereonSatelliteToken
/// or NULL when 0; out_written and out_required point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_static_arc_solution_dropped_sats(
    solution: *const SidereonRtkStaticArcSolution,
    out: *mut SidereonSatelliteToken,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [solution]);
    ffi_boundary(
        "sidereon_rtk_static_arc_solution_dropped_sats",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_rtk_static_arc_solution_dropped_sats",
                out_written,
                out_required
            ));
            let solution = c_try!(require_ref(
                solution,
                "sidereon_rtk_static_arc_solution_dropped_sats",
                "solution"
            ));
            let rows: Vec<SidereonSatelliteToken> = solution
                .inner
                .dropped_sats
                .iter()
                .map(|id| satellite_token_from_text(id))
                .collect();
            c_try!(copy_prefix_to_c(
                "sidereon_rtk_static_arc_solution_dropped_sats",
                "out",
                &rows,
                out,
                len,
                out_written,
                out_required,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Copy static-arc split cycle-slip metadata. Variable-length output contract.
///
/// Safety: solution is a live handle; out points to len SidereonRtkArcSplitArc
/// or NULL when 0; out_written and out_required point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_static_arc_solution_split_cycle_slip_arcs(
    solution: *const SidereonRtkStaticArcSolution,
    out: *mut SidereonRtkArcSplitArc,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [solution]);
    ffi_boundary(
        "sidereon_rtk_static_arc_solution_split_cycle_slip_arcs",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_rtk_static_arc_solution_split_cycle_slip_arcs",
                out_written,
                out_required
            ));
            let solution = c_try!(require_ref(
                solution,
                "sidereon_rtk_static_arc_solution_split_cycle_slip_arcs",
                "solution"
            ));
            let rows: Vec<SidereonRtkArcSplitArc> = solution
                .inner
                .split_cycle_slip_arcs
                .iter()
                .map(rtk_arc_split_arc_to_c)
                .collect();
            c_try!(copy_prefix_to_c(
                "sidereon_rtk_static_arc_solution_split_cycle_slip_arcs",
                "out",
                &rows,
                out,
                len,
                out_written,
                out_required,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Copy static-arc satellites masked by elevation preprocessing. Variable-length
/// output contract.
///
/// Safety: solution is a live handle; out points to len SidereonSatelliteToken
/// or NULL when 0; out_written and out_required point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_static_arc_solution_elevation_masked_sats(
    solution: *const SidereonRtkStaticArcSolution,
    out: *mut SidereonSatelliteToken,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [solution]);
    ffi_boundary(
        "sidereon_rtk_static_arc_solution_elevation_masked_sats",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_rtk_static_arc_solution_elevation_masked_sats",
                out_written,
                out_required
            ));
            let solution = c_try!(require_ref(
                solution,
                "sidereon_rtk_static_arc_solution_elevation_masked_sats",
                "solution"
            ));
            let rows: Vec<SidereonSatelliteToken> = solution
                .inner
                .elevation_masked_sats
                .iter()
                .map(|id| satellite_token_from_text(id))
                .collect();
            c_try!(copy_prefix_to_c(
                "sidereon_rtk_static_arc_solution_elevation_masked_sats",
                "out",
                &rows,
                out,
                len,
                out_written,
                out_required,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Number of prepared epochs in the wide-lane arc solution.
///
/// Safety: solution is a live handle; out_count points to a size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_wide_lane_arc_solution_epoch_count(
    solution: *const SidereonRtkWideLaneArcSolution,
    out_count: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_count], [solution]);
    ffi_boundary(
        "sidereon_rtk_wide_lane_arc_solution_epoch_count",
        SidereonStatus::Panic,
        || {
            let out_count = c_try!(require_out(
                out_count,
                "sidereon_rtk_wide_lane_arc_solution_epoch_count",
                "out_count"
            ));
            let solution = c_try!(require_ref(
                solution,
                "sidereon_rtk_wide_lane_arc_solution_epoch_count",
                "solution"
            ));
            *out_count = solution.inner.epochs.len();
            SidereonStatus::Ok
        },
    )
}

/// Copy wide-lane geometry observability and covariance-validation diagnostics
/// into *out_geometry_quality.
///
/// Safety: solution is a live handle; out_geometry_quality points to a
/// SidereonGeometryQuality.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_wide_lane_arc_solution_geometry_quality(
    solution: *const SidereonRtkWideLaneArcSolution,
    out_geometry_quality: *mut SidereonGeometryQuality,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_rtk_wide_lane_arc_solution_geometry_quality",
        SidereonStatus::Panic,
        || {
            let out_geometry_quality = c_try!(require_out(
                out_geometry_quality,
                "sidereon_rtk_wide_lane_arc_solution_geometry_quality",
                "out_geometry_quality"
            ));
            *out_geometry_quality = empty_geometry_quality();
            let solution = c_try!(require_ref(
                solution,
                "sidereon_rtk_wide_lane_arc_solution_geometry_quality",
                "solution"
            ));
            *out_geometry_quality = geometry_quality_to_c(&solution.inner.geometry_quality);
            SidereonStatus::Ok
        },
    )
}

/// Copy wide-lane fixed cycles. Variable-length output contract.
///
/// Safety: solution is a live handle; out points to len
/// SidereonRtkWideLaneCycle or NULL when 0; out_written and out_required point
/// to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_wide_lane_arc_solution_wide_lane_cycles(
    solution: *const SidereonRtkWideLaneArcSolution,
    out: *mut SidereonRtkWideLaneCycle,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [solution]);
    ffi_boundary(
        "sidereon_rtk_wide_lane_arc_solution_wide_lane_cycles",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_rtk_wide_lane_arc_solution_wide_lane_cycles",
                out_written,
                out_required
            ));
            let solution = c_try!(require_ref(
                solution,
                "sidereon_rtk_wide_lane_arc_solution_wide_lane_cycles",
                "solution"
            ));
            let rows = rtk_wide_lane_cycles_to_c(&solution.inner.wide_lane_cycles);
            c_try!(copy_prefix_to_c(
                "sidereon_rtk_wide_lane_arc_solution_wide_lane_cycles",
                "out",
                &rows,
                out,
                len,
                out_written,
                out_required,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Copy wide-lane arc references. Variable-length output contract.
///
/// Safety: solution is a live handle; out points to len
/// SidereonRtkArcReferenceOut or NULL when 0; out_written and out_required point
/// to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_wide_lane_arc_solution_references(
    solution: *const SidereonRtkWideLaneArcSolution,
    out: *mut SidereonRtkArcReferenceOut,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [solution]);
    ffi_boundary(
        "sidereon_rtk_wide_lane_arc_solution_references",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_rtk_wide_lane_arc_solution_references",
                out_written,
                out_required
            ));
            let solution = c_try!(require_ref(
                solution,
                "sidereon_rtk_wide_lane_arc_solution_references",
                "solution"
            ));
            let rows: Vec<SidereonRtkArcReferenceOut> = solution
                .inner
                .references
                .iter()
                .map(|(system, reference_id)| SidereonRtkArcReferenceOut {
                    system: rtk_id_token(system),
                    reference_id: rtk_id_token(reference_id),
                })
                .collect();
            c_try!(copy_prefix_to_c(
                "sidereon_rtk_wide_lane_arc_solution_references",
                "out",
                &rows,
                out,
                len,
                out_written,
                out_required,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Copy wide-lane satellites dropped by preprocessing. Variable-length output
/// contract.
///
/// Safety: solution is a live handle; out points to len SidereonSatelliteToken
/// or NULL when 0; out_written and out_required point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_wide_lane_arc_solution_dropped_sats(
    solution: *const SidereonRtkWideLaneArcSolution,
    out: *mut SidereonSatelliteToken,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [solution]);
    ffi_boundary(
        "sidereon_rtk_wide_lane_arc_solution_dropped_sats",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_rtk_wide_lane_arc_solution_dropped_sats",
                out_written,
                out_required
            ));
            let solution = c_try!(require_ref(
                solution,
                "sidereon_rtk_wide_lane_arc_solution_dropped_sats",
                "solution"
            ));
            let rows: Vec<SidereonSatelliteToken> = solution
                .inner
                .dropped_sats
                .iter()
                .map(|id| satellite_token_from_text(id))
                .collect();
            c_try!(copy_prefix_to_c(
                "sidereon_rtk_wide_lane_arc_solution_dropped_sats",
                "out",
                &rows,
                out,
                len,
                out_written,
                out_required,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Copy wide-lane split cycle-slip metadata. Variable-length output contract.
///
/// Safety: solution is a live handle; out points to len SidereonRtkArcSplitArc
/// or NULL when 0; out_written and out_required point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_wide_lane_arc_solution_split_cycle_slip_arcs(
    solution: *const SidereonRtkWideLaneArcSolution,
    out: *mut SidereonRtkArcSplitArc,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [solution]);
    ffi_boundary(
        "sidereon_rtk_wide_lane_arc_solution_split_cycle_slip_arcs",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_rtk_wide_lane_arc_solution_split_cycle_slip_arcs",
                out_written,
                out_required
            ));
            let solution = c_try!(require_ref(
                solution,
                "sidereon_rtk_wide_lane_arc_solution_split_cycle_slip_arcs",
                "solution"
            ));
            let rows: Vec<SidereonRtkArcSplitArc> = solution
                .inner
                .split_cycle_slip_arcs
                .iter()
                .map(rtk_arc_split_arc_to_c)
                .collect();
            c_try!(copy_prefix_to_c(
                "sidereon_rtk_wide_lane_arc_solution_split_cycle_slip_arcs",
                "out",
                &rows,
                out,
                len,
                out_written,
                out_required,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Number of converted epochs in the ionosphere-free arc solution.
///
/// Safety: solution is a live handle; out_count points to a size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_ionosphere_free_arc_solution_epoch_count(
    solution: *const SidereonRtkIonosphereFreeArcSolution,
    out_count: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_count], [solution]);
    ffi_boundary(
        "sidereon_rtk_ionosphere_free_arc_solution_epoch_count",
        SidereonStatus::Panic,
        || {
            let out_count = c_try!(require_out(
                out_count,
                "sidereon_rtk_ionosphere_free_arc_solution_epoch_count",
                "out_count"
            ));
            let solution = c_try!(require_ref(
                solution,
                "sidereon_rtk_ionosphere_free_arc_solution_epoch_count",
                "solution"
            ));
            *out_count = solution.inner.epochs.len();
            SidereonStatus::Ok
        },
    )
}

/// Copy ionosphere-free arc references. Variable-length output contract.
///
/// Safety: solution is a live handle; out points to len
/// SidereonRtkArcReferenceOut or NULL when 0; out_written and out_required point
/// to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_ionosphere_free_arc_solution_references(
    solution: *const SidereonRtkIonosphereFreeArcSolution,
    out: *mut SidereonRtkArcReferenceOut,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [solution]);
    ffi_boundary(
        "sidereon_rtk_ionosphere_free_arc_solution_references",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_rtk_ionosphere_free_arc_solution_references",
                out_written,
                out_required
            ));
            let solution = c_try!(require_ref(
                solution,
                "sidereon_rtk_ionosphere_free_arc_solution_references",
                "solution"
            ));
            let rows: Vec<SidereonRtkArcReferenceOut> = solution
                .inner
                .references
                .iter()
                .map(|(system, reference_id)| SidereonRtkArcReferenceOut {
                    system: rtk_id_token(system),
                    reference_id: rtk_id_token(reference_id),
                })
                .collect();
            c_try!(copy_prefix_to_c(
                "sidereon_rtk_ionosphere_free_arc_solution_references",
                "out",
                &rows,
                out,
                len,
                out_written,
                out_required,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Copy ionosphere-free carrier wavelengths. Variable-length output contract.
///
/// Safety: solution is a live handle; out points to len SidereonRtkMapValue or
/// NULL when 0; out_written and out_required point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_ionosphere_free_arc_solution_wavelengths_m(
    solution: *const SidereonRtkIonosphereFreeArcSolution,
    out: *mut SidereonRtkMapValue,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [solution]);
    ffi_boundary(
        "sidereon_rtk_ionosphere_free_arc_solution_wavelengths_m",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_rtk_ionosphere_free_arc_solution_wavelengths_m",
                out_written,
                out_required
            ));
            let solution = c_try!(require_ref(
                solution,
                "sidereon_rtk_ionosphere_free_arc_solution_wavelengths_m",
                "solution"
            ));
            let rows = rtk_map_values_to_c(&solution.inner.wavelengths_m);
            c_try!(copy_prefix_to_c(
                "sidereon_rtk_ionosphere_free_arc_solution_wavelengths_m",
                "out",
                &rows,
                out,
                len,
                out_written,
                out_required,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Copy ionosphere-free code-to-phase offsets. Variable-length output contract.
///
/// Safety: solution is a live handle; out points to len SidereonRtkMapValue or
/// NULL when 0; out_written and out_required point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_ionosphere_free_arc_solution_offsets_m(
    solution: *const SidereonRtkIonosphereFreeArcSolution,
    out: *mut SidereonRtkMapValue,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [solution]);
    ffi_boundary(
        "sidereon_rtk_ionosphere_free_arc_solution_offsets_m",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_rtk_ionosphere_free_arc_solution_offsets_m",
                out_written,
                out_required
            ));
            let solution = c_try!(require_ref(
                solution,
                "sidereon_rtk_ionosphere_free_arc_solution_offsets_m",
                "solution"
            ));
            let rows = rtk_map_values_to_c(&solution.inner.offsets_m);
            c_try!(copy_prefix_to_c(
                "sidereon_rtk_ionosphere_free_arc_solution_offsets_m",
                "out",
                &rows,
                out,
                len,
                out_written,
                out_required,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Copy one ionosphere-free output epoch's counts and optional fields into *out.
///
/// Safety: solution is a live handle; out points to
/// SidereonRtkArcEpochOutMetadata.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_ionosphere_free_arc_solution_epoch_metadata(
    solution: *const SidereonRtkIonosphereFreeArcSolution,
    index: usize,
    out: *mut SidereonRtkArcEpochOutMetadata,
) -> SidereonStatus {
    clear_outputs!([out], [solution]);
    ffi_boundary(
        "sidereon_rtk_ionosphere_free_arc_solution_epoch_metadata",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out,
                "sidereon_rtk_ionosphere_free_arc_solution_epoch_metadata",
                "out"
            ));
            let epoch = c_try!(rtk_ionosphere_free_epoch_at(
                "sidereon_rtk_ionosphere_free_arc_solution_epoch_metadata",
                solution,
                index,
            ));
            *out = SidereonRtkArcEpochOutMetadata {
                base_count: epoch.base.len(),
                rover_count: epoch.rover.len(),
                satellite_position_count: epoch.satellite_positions_m.len(),
                base_satellite_position_count: epoch.base_satellite_positions_m.len(),
                rover_satellite_position_count: epoch.rover_satellite_positions_m.len(),
                has_velocity_mps: epoch.velocity_mps.is_some(),
                velocity_mps: epoch.velocity_mps.unwrap_or([0.0; 3]),
                has_prediction_time: epoch.prediction_time_s.is_some(),
                prediction_time_s: epoch.prediction_time_s.unwrap_or(0.0),
            };
            SidereonStatus::Ok
        },
    )
}

/// Copy one ionosphere-free output epoch's base observations. Variable-length
/// output contract.
///
/// Safety: solution is a live handle; out points to len
/// SidereonRtkArcObservationOut or NULL when 0; out_written and out_required
/// point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_ionosphere_free_arc_solution_epoch_base_observations(
    solution: *const SidereonRtkIonosphereFreeArcSolution,
    index: usize,
    out: *mut SidereonRtkArcObservationOut,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [solution]);
    ffi_boundary(
        "sidereon_rtk_ionosphere_free_arc_solution_epoch_base_observations",
        SidereonStatus::Panic,
        || {
            copy_ionosphere_free_epoch_observations(
                "sidereon_rtk_ionosphere_free_arc_solution_epoch_base_observations",
                solution,
                index,
                false,
                RtkVariableOut {
                    out,
                    len,
                    out_written,
                    out_required,
                },
            )
        },
    )
}

/// Copy one ionosphere-free output epoch's rover observations. Variable-length
/// output contract.
///
/// Safety: solution is a live handle; out points to len
/// SidereonRtkArcObservationOut or NULL when 0; out_written and out_required
/// point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_ionosphere_free_arc_solution_epoch_rover_observations(
    solution: *const SidereonRtkIonosphereFreeArcSolution,
    index: usize,
    out: *mut SidereonRtkArcObservationOut,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [solution]);
    ffi_boundary(
        "sidereon_rtk_ionosphere_free_arc_solution_epoch_rover_observations",
        SidereonStatus::Panic,
        || {
            copy_ionosphere_free_epoch_observations(
                "sidereon_rtk_ionosphere_free_arc_solution_epoch_rover_observations",
                solution,
                index,
                true,
                RtkVariableOut {
                    out,
                    len,
                    out_written,
                    out_required,
                },
            )
        },
    )
}

/// Copy one ionosphere-free output epoch's shared satellite positions. Variable-
/// length output contract.
///
/// Safety: solution is a live handle; out points to len
/// SidereonRtkArcPositionOut or NULL when 0; out_written and out_required point
/// to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_ionosphere_free_arc_solution_epoch_satellite_positions(
    solution: *const SidereonRtkIonosphereFreeArcSolution,
    index: usize,
    out: *mut SidereonRtkArcPositionOut,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [solution]);
    ffi_boundary(
        "sidereon_rtk_ionosphere_free_arc_solution_epoch_satellite_positions",
        SidereonStatus::Panic,
        || {
            copy_ionosphere_free_epoch_positions(
                "sidereon_rtk_ionosphere_free_arc_solution_epoch_satellite_positions",
                solution,
                index,
                0,
                RtkVariableOut {
                    out,
                    len,
                    out_written,
                    out_required,
                },
            )
        },
    )
}

/// Copy one ionosphere-free output epoch's base satellite positions. Variable-
/// length output contract.
///
/// Safety: solution is a live handle; out points to len
/// SidereonRtkArcPositionOut or NULL when 0; out_written and out_required point
/// to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_ionosphere_free_arc_solution_epoch_base_satellite_positions(
    solution: *const SidereonRtkIonosphereFreeArcSolution,
    index: usize,
    out: *mut SidereonRtkArcPositionOut,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [solution]);
    ffi_boundary(
        "sidereon_rtk_ionosphere_free_arc_solution_epoch_base_satellite_positions",
        SidereonStatus::Panic,
        || {
            copy_ionosphere_free_epoch_positions(
                "sidereon_rtk_ionosphere_free_arc_solution_epoch_base_satellite_positions",
                solution,
                index,
                1,
                RtkVariableOut {
                    out,
                    len,
                    out_written,
                    out_required,
                },
            )
        },
    )
}

/// Copy one ionosphere-free output epoch's rover satellite positions. Variable-
/// length output contract.
///
/// Safety: solution is a live handle; out points to len
/// SidereonRtkArcPositionOut or NULL when 0; out_written and out_required point
/// to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_ionosphere_free_arc_solution_epoch_rover_satellite_positions(
    solution: *const SidereonRtkIonosphereFreeArcSolution,
    index: usize,
    out: *mut SidereonRtkArcPositionOut,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [solution]);
    ffi_boundary(
        "sidereon_rtk_ionosphere_free_arc_solution_epoch_rover_satellite_positions",
        SidereonStatus::Panic,
        || {
            copy_ionosphere_free_epoch_positions(
                "sidereon_rtk_ionosphere_free_arc_solution_epoch_rover_satellite_positions",
                solution,
                index,
                2,
                RtkVariableOut {
                    out,
                    len,
                    out_written,
                    out_required,
                },
            )
        },
    )
}

/// Copy the combined wide-lane fixed RINEX RTK float baseline into out_xyz.
///
/// Safety: solution is a live handle; out_xyz points to at least len doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_wide_lane_fixed_rinex_solution_float_baseline_ecef(
    solution: *const SidereonRtkWideLaneFixedRinexSolution,
    out_xyz: *mut f64,
    len: usize,
) -> SidereonStatus {
    clear_outputs!([out_xyz => len.min(3)], [solution]);
    ffi_boundary(
        "sidereon_rtk_wide_lane_fixed_rinex_solution_float_baseline_ecef",
        SidereonStatus::Panic,
        || {
            let solution = c_try!(require_ref(
                solution,
                "sidereon_rtk_wide_lane_fixed_rinex_solution_float_baseline_ecef",
                "solution"
            ));
            c_try!(copy_exact_f64s(
                "sidereon_rtk_wide_lane_fixed_rinex_solution_float_baseline_ecef",
                "out_xyz",
                out_xyz,
                len,
                &solution.inner.solution.float_solution.baseline_m,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Copy the combined wide-lane fixed RINEX RTK fixed baseline into out_xyz.
///
/// Safety: solution is a live handle; out_xyz points to at least len doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_wide_lane_fixed_rinex_solution_fixed_baseline_ecef(
    solution: *const SidereonRtkWideLaneFixedRinexSolution,
    out_xyz: *mut f64,
    len: usize,
) -> SidereonStatus {
    clear_outputs!([out_xyz => len.min(3)], [solution]);
    ffi_boundary(
        "sidereon_rtk_wide_lane_fixed_rinex_solution_fixed_baseline_ecef",
        SidereonStatus::Panic,
        || {
            let solution = c_try!(require_ref(
                solution,
                "sidereon_rtk_wide_lane_fixed_rinex_solution_fixed_baseline_ecef",
                "solution"
            ));
            c_try!(copy_exact_f64s(
                "sidereon_rtk_wide_lane_fixed_rinex_solution_fixed_baseline_ecef",
                "out_xyz",
                out_xyz,
                len,
                &solution
                    .inner
                    .solution
                    .fixed_solution
                    .fixed_solution
                    .baseline_m,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Copy combined wide-lane fixed RINEX RTK float metadata into *out_metadata.
///
/// Safety: solution is a live handle; out_metadata points to a
/// SidereonRtkFloatMetadata.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_wide_lane_fixed_rinex_solution_float_metadata(
    solution: *const SidereonRtkWideLaneFixedRinexSolution,
    out_metadata: *mut SidereonRtkFloatMetadata,
) -> SidereonStatus {
    let cleared = clear_outputs!([out_metadata], [solution]);
    mark_refused(cleared, out_metadata, |out| {
        out.status = SidereonRtkSolveStatus::MaxIterations
    });
    ffi_boundary(
        "sidereon_rtk_wide_lane_fixed_rinex_solution_float_metadata",
        SidereonStatus::Panic,
        || {
            let out_metadata = c_try!(require_out(
                out_metadata,
                "sidereon_rtk_wide_lane_fixed_rinex_solution_float_metadata",
                "out_metadata"
            ));
            let solution = c_try!(require_ref(
                solution,
                "sidereon_rtk_wide_lane_fixed_rinex_solution_float_metadata",
                "solution"
            ));
            *out_metadata = rtk_float_metadata(&solution.inner.solution.float_solution);
            SidereonStatus::Ok
        },
    )
}

/// Copy combined wide-lane fixed RINEX RTK fixed metadata into *out_metadata.
///
/// Safety: solution is a live handle; out_metadata points to a
/// SidereonRtkFixedMetadata.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_wide_lane_fixed_rinex_solution_fixed_metadata(
    solution: *const SidereonRtkWideLaneFixedRinexSolution,
    out_metadata: *mut SidereonRtkFixedMetadata,
) -> SidereonStatus {
    let cleared = clear_outputs!([out_metadata], [solution]);
    mark_refused(cleared, out_metadata, |out| {
        out.status = SidereonRtkSolveStatus::MaxIterations;
        out.integer_status = SidereonRtkIntegerStatus::NotFixed;
    });
    ffi_boundary(
        "sidereon_rtk_wide_lane_fixed_rinex_solution_fixed_metadata",
        SidereonStatus::Panic,
        || {
            let out_metadata = c_try!(require_out(
                out_metadata,
                "sidereon_rtk_wide_lane_fixed_rinex_solution_fixed_metadata",
                "out_metadata"
            ));
            let solution = c_try!(require_ref(
                solution,
                "sidereon_rtk_wide_lane_fixed_rinex_solution_fixed_metadata",
                "solution"
            ));
            *out_metadata = rtk_fixed_metadata(&solution.inner.solution.fixed_solution);
            SidereonStatus::Ok
        },
    )
}

/// Copy combined wide-lane fixed RINEX RTK metadata into *out_metadata.
///
/// Safety: solution is a live handle; out_metadata points to
/// SidereonRtkWideLaneFixedRinexMetadata.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_wide_lane_fixed_rinex_solution_metadata(
    solution: *const SidereonRtkWideLaneFixedRinexSolution,
    out_metadata: *mut SidereonRtkWideLaneFixedRinexMetadata,
) -> SidereonStatus {
    clear_outputs!([out_metadata], [solution]);
    ffi_boundary(
        "sidereon_rtk_wide_lane_fixed_rinex_solution_metadata",
        SidereonStatus::Panic,
        || {
            let out_metadata = c_try!(require_out(
                out_metadata,
                "sidereon_rtk_wide_lane_fixed_rinex_solution_metadata",
                "out_metadata"
            ));
            let solution = c_try!(require_ref(
                solution,
                "sidereon_rtk_wide_lane_fixed_rinex_solution_metadata",
                "solution"
            ));
            *out_metadata = rtk_wide_lane_fixed_rinex_metadata(&solution.inner.metadata);
            SidereonStatus::Ok
        },
    )
}

/// Copy wide-lane fixed ambiguity cycles from the combined RINEX RTK solution.
/// Variable-length output contract.
///
/// Safety: solution is a live handle; out points to len SidereonRtkWideLaneCycle
/// or NULL when 0; out_written and out_required point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_wide_lane_fixed_rinex_solution_wide_lane_cycles(
    solution: *const SidereonRtkWideLaneFixedRinexSolution,
    out: *mut SidereonRtkWideLaneCycle,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [solution]);
    ffi_boundary(
        "sidereon_rtk_wide_lane_fixed_rinex_solution_wide_lane_cycles",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_rtk_wide_lane_fixed_rinex_solution_wide_lane_cycles",
                out_written,
                out_required
            ));
            let solution = c_try!(require_ref(
                solution,
                "sidereon_rtk_wide_lane_fixed_rinex_solution_wide_lane_cycles",
                "solution"
            ));
            let rows =
                rtk_wide_lane_cycles_to_c(&solution.inner.metadata.wide_lane_ambiguities_cycles);
            c_try!(copy_prefix_to_c(
                "sidereon_rtk_wide_lane_fixed_rinex_solution_wide_lane_cycles",
                "out",
                &rows,
                out,
                len,
                out_written,
                out_required,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Copy static reference-station metadata into *out_metadata.
///
/// Safety: solution is a live handle; out_metadata points to
/// SidereonStaticReferenceStationMetadata.
#[no_mangle]
pub unsafe extern "C" fn sidereon_static_reference_station_solution_metadata(
    solution: *const SidereonStaticReferenceStationSolution,
    out_metadata: *mut SidereonStaticReferenceStationMetadata,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_static_reference_station_solution_metadata",
        SidereonStatus::Panic,
        || {
            let out_metadata = c_try!(require_out(
                out_metadata,
                "sidereon_static_reference_station_solution_metadata",
                "out_metadata"
            ));
            *out_metadata = empty_static_reference_metadata();
            let solution = c_try!(require_ref(
                solution,
                "sidereon_static_reference_station_solution_metadata",
                "solution"
            ));
            *out_metadata = static_reference_metadata(&solution.inner);
            SidereonStatus::Ok
        },
    )
}

/// Copy the selected static reference-station ECEF coordinate into out_xyz.
///
/// Safety: solution is a live handle; out_xyz points to at least len doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_static_reference_station_solution_position_ecef(
    solution: *const SidereonStaticReferenceStationSolution,
    out_xyz: *mut f64,
    len: usize,
) -> SidereonStatus {
    clear_outputs!([out_xyz => len.min(3)], [solution]);
    ffi_boundary(
        "sidereon_static_reference_station_solution_position_ecef",
        SidereonStatus::Panic,
        || {
            let solution = c_try!(require_ref(
                solution,
                "sidereon_static_reference_station_solution_position_ecef",
                "solution"
            ));
            c_try!(copy_exact_f64s(
                "sidereon_static_reference_station_solution_position_ecef",
                "out_xyz",
                out_xyz,
                len,
                &solution.inner.position.as_array(),
            ));
            SidereonStatus::Ok
        },
    )
}

/// Copy the selected rover-minus-reference ECEF baseline into out_xyz.
///
/// Safety: solution is a live handle; out_xyz points to at least len doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_static_reference_station_solution_baseline_ecef(
    solution: *const SidereonStaticReferenceStationSolution,
    out_xyz: *mut f64,
    len: usize,
) -> SidereonStatus {
    clear_outputs!([out_xyz => len.min(3)], [solution]);
    ffi_boundary(
        "sidereon_static_reference_station_solution_baseline_ecef",
        SidereonStatus::Panic,
        || {
            let solution = c_try!(require_ref(
                solution,
                "sidereon_static_reference_station_solution_baseline_ecef",
                "solution"
            ));
            c_try!(copy_exact_f64s(
                "sidereon_static_reference_station_solution_baseline_ecef",
                "out_xyz",
                out_xyz,
                len,
                &solution.inner.baseline_vector_m,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Copy the selected ECEF covariance into out_cov in row-major order.
///
/// Safety: solution is a live handle; out_cov points to at least len doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_static_reference_station_solution_covariance_ecef(
    solution: *const SidereonStaticReferenceStationSolution,
    out_cov: *mut f64,
    len: usize,
) -> SidereonStatus {
    clear_outputs!([out_cov => len.min(9)], [solution]);
    ffi_boundary(
        "sidereon_static_reference_station_solution_covariance_ecef",
        SidereonStatus::Panic,
        || {
            let solution = c_try!(require_ref(
                solution,
                "sidereon_static_reference_station_solution_covariance_ecef",
                "solution"
            ));
            let values = flatten_mat3(solution.inner.covariance.position_ecef_m2);
            c_try!(copy_exact_f64s(
                "sidereon_static_reference_station_solution_covariance_ecef",
                "out_cov",
                out_cov,
                len,
                &values,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Copy the selected ENU covariance into out_cov in row-major order.
///
/// Safety: solution is a live handle; out_cov points to at least len doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_static_reference_station_solution_covariance_enu(
    solution: *const SidereonStaticReferenceStationSolution,
    out_cov: *mut f64,
    len: usize,
) -> SidereonStatus {
    clear_outputs!([out_cov => len.min(9)], [solution]);
    ffi_boundary(
        "sidereon_static_reference_station_solution_covariance_enu",
        SidereonStatus::Panic,
        || {
            let solution = c_try!(require_ref(
                solution,
                "sidereon_static_reference_station_solution_covariance_enu",
                "solution"
            ));
            let values = flatten_mat3(solution.inner.covariance.position_enu_m2);
            c_try!(copy_exact_f64s(
                "sidereon_static_reference_station_solution_covariance_enu",
                "out_cov",
                out_cov,
                len,
                &values,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Copy selected-mode static reference-station diagnostic rows. Variable-length
/// output contract.
///
/// Safety: solution is a live handle; out points to len
/// SidereonStaticReferenceEpochDiagnostic or NULL when 0; out_written and
/// out_required point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_static_reference_station_solution_diagnostics(
    solution: *const SidereonStaticReferenceStationSolution,
    out: *mut SidereonStaticReferenceEpochDiagnostic,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [solution]);
    ffi_boundary(
        "sidereon_static_reference_station_solution_diagnostics",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_static_reference_station_solution_diagnostics",
                out_written,
                out_required
            ));
            let solution = c_try!(require_ref(
                solution,
                "sidereon_static_reference_station_solution_diagnostics",
                "solution"
            ));
            let rows: Vec<SidereonStaticReferenceEpochDiagnostic> = solution
                .inner
                .diagnostics
                .iter()
                .map(static_reference_diagnostic_to_c)
                .collect();
            c_try!(copy_prefix_to_c(
                "sidereon_static_reference_station_solution_diagnostics",
                "out",
                &rows,
                out,
                len,
                out_written,
                out_required,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Copy static reference-station per-mode reports. Variable-length output
/// contract.
///
/// Safety: solution is a live handle; out points to len
/// SidereonStaticReferenceModeReport or NULL when 0; out_written and
/// out_required point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_static_reference_station_solution_mode_reports(
    solution: *const SidereonStaticReferenceStationSolution,
    out: *mut SidereonStaticReferenceModeReport,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [solution]);
    ffi_boundary(
        "sidereon_static_reference_station_solution_mode_reports",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_static_reference_station_solution_mode_reports",
                out_written,
                out_required
            ));
            let solution = c_try!(require_ref(
                solution,
                "sidereon_static_reference_station_solution_mode_reports",
                "solution"
            ));
            let rows: Vec<SidereonStaticReferenceModeReport> = solution
                .inner
                .mode_reports
                .iter()
                .map(static_reference_mode_report_to_c)
                .collect();
            c_try!(copy_prefix_to_c(
                "sidereon_static_reference_station_solution_mode_reports",
                "out",
                &rows,
                out,
                len,
                out_written,
                out_required,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Release a static RTK arc solution handle. Passing NULL is a no-op.
///
/// Safety: solution is a handle from sidereon_solve_static_rtk_arc or NULL.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_static_arc_solution_free(
    solution: *mut SidereonRtkStaticArcSolution,
) {
    free_boxed(solution);
}

/// Release a wide-lane RTK arc solution handle. Passing NULL is a no-op.
///
/// Safety: solution is a handle from sidereon_fix_wide_lane_rtk_arc or NULL.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_wide_lane_arc_solution_free(
    solution: *mut SidereonRtkWideLaneArcSolution,
) {
    free_boxed(solution);
}

/// Release an ionosphere-free RTK arc solution handle. Passing NULL is a no-op.
///
/// Safety: solution is a handle from sidereon_prepare_ionosphere_free_rtk_arc or
/// NULL.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_ionosphere_free_arc_solution_free(
    solution: *mut SidereonRtkIonosphereFreeArcSolution,
) {
    free_boxed(solution);
}

/// Release a combined wide-lane fixed RINEX RTK solution handle. Passing NULL is
/// a no-op.
///
/// Safety: solution is a handle from
/// sidereon_solve_wide_lane_fixed_rinex_rtk_baseline or NULL.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_wide_lane_fixed_rinex_solution_free(
    solution: *mut SidereonRtkWideLaneFixedRinexSolution,
) {
    free_boxed(solution);
}

fn wide_lane_fixed_arc_metadata_ref(
    solution: &RtkWideLaneFixedArcSolution,
) -> &RtkWideLaneFixedArcMetadata {
    match solution {
        RtkWideLaneFixedArcSolution::Static(s) => &s.metadata,
        RtkWideLaneFixedArcSolution::Sequential(s) => &s.metadata,
    }
}

/// Read the active branch (`SidereonRtkWideLaneFixedArcSolveBranch`) of a
/// `SidereonRtkWideLaneFixedArcSolution`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_wide_lane_fixed_arc_solution_branch(
    solution: *const SidereonRtkWideLaneFixedArcSolution,
    out_branch: *mut u32,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtk_wide_lane_fixed_arc_solution_branch";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_branch, OP, "out_branch"));
        *out = 0;
        let solution = c_try!(require_ref(solution, OP, "solution"));
        *out = match &solution.inner {
            RtkWideLaneFixedArcSolution::Static(_) => {
                SidereonRtkWideLaneFixedArcSolveBranch::Static as u32
            }
            RtkWideLaneFixedArcSolution::Sequential(_) => {
                SidereonRtkWideLaneFixedArcSolveBranch::Sequential as u32
            }
        };
        SidereonStatus::Ok
    })
}

/// Read combined metadata for a `SidereonRtkWideLaneFixedArcSolution`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_wide_lane_fixed_arc_solution_metadata(
    solution: *const SidereonRtkWideLaneFixedArcSolution,
    out_metadata: *mut SidereonRtkWideLaneFixedArcMetadata,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtk_wide_lane_fixed_arc_solution_metadata";
    clear_outputs!([out_metadata], [solution]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_metadata, OP, "out_metadata"));
        let solution = c_try!(require_ref(solution, OP, "solution"));
        let md = wide_lane_fixed_arc_metadata_ref(&solution.inner);
        let integer_method = match md.integer_method {
            sidereon_core::rtk_filter::RtkWideLaneFixedArcIntegerMethod::WideLaneNarrowLaneLambda => {
                SidereonRtkWideLaneFixedArcIntegerMethod::WideLaneNarrowLaneLambda as u32
            }
            sidereon_core::rtk_filter::RtkWideLaneFixedArcIntegerMethod::WideLaneNarrowLaneSequential => {
                SidereonRtkWideLaneFixedArcIntegerMethod::WideLaneNarrowLaneSequential as u32
            }
        };
        *out = SidereonRtkWideLaneFixedArcMetadata {
            integer_method,
            wide_lane_fixed: md.wide_lane_fixed,
            wide_lane_ambiguity_count: md.wide_lane_ambiguities_cycles.len(),
            dropped_cycle_slip_sat_count: md.dropped_cycle_slip_sats.len(),
            split_cycle_slip_arc_count: md.split_cycle_slip_arcs.len(),
        };
        SidereonStatus::Ok
    })
}

/// Copy filtered wide-lane fixed integer ambiguities from a
/// `SidereonRtkWideLaneFixedArcSolution`. Variable-length output contract.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_wide_lane_fixed_arc_solution_wide_lane_cycles(
    solution: *const SidereonRtkWideLaneFixedArcSolution,
    out: *mut SidereonRtkWideLaneCycle,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtk_wide_lane_fixed_arc_solution_wide_lane_cycles";
    clear_outputs!([out_written, out_required; out => len], [solution]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let solution = c_try!(require_ref(solution, OP, "solution"));
        let md = wide_lane_fixed_arc_metadata_ref(&solution.inner);
        let rows = rtk_wide_lane_cycles_to_c(&md.wide_lane_ambiguities_cycles);
        c_try!(copy_prefix_to_c(
            OP,
            "out",
            &rows,
            out,
            len,
            out_written,
            out_required,
        ));
        SidereonStatus::Ok
    })
}

/// Copy dropped cycle-slip satellite tokens from a
/// `SidereonRtkWideLaneFixedArcSolution`. Variable-length output contract.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_wide_lane_fixed_arc_solution_dropped_cycle_slip_sats(
    solution: *const SidereonRtkWideLaneFixedArcSolution,
    out: *mut SidereonSatelliteToken,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtk_wide_lane_fixed_arc_solution_dropped_cycle_slip_sats";
    clear_outputs!([out_written, out_required; out => len], [solution]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let solution = c_try!(require_ref(solution, OP, "solution"));
        let md = wide_lane_fixed_arc_metadata_ref(&solution.inner);
        let rows: Vec<SidereonSatelliteToken> = md
            .dropped_cycle_slip_sats
            .iter()
            .map(|token| satellite_token_from_text(token))
            .collect();
        c_try!(copy_prefix_to_c(
            OP,
            "out",
            &rows,
            out,
            len,
            out_written,
            out_required,
        ));
        SidereonStatus::Ok
    })
}

/// Copy split cycle-slip arc descriptors from a
/// `SidereonRtkWideLaneFixedArcSolution`. Variable-length output contract.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_wide_lane_fixed_arc_solution_split_cycle_slip_arcs(
    solution: *const SidereonRtkWideLaneFixedArcSolution,
    out: *mut SidereonRtkArcSplitArc,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtk_wide_lane_fixed_arc_solution_split_cycle_slip_arcs";
    clear_outputs!([out_written, out_required; out => len], [solution]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let solution = c_try!(require_ref(solution, OP, "solution"));
        let md = wide_lane_fixed_arc_metadata_ref(&solution.inner);
        let rows: Vec<SidereonRtkArcSplitArc> = md
            .split_cycle_slip_arcs
            .iter()
            .map(rtk_arc_split_arc_to_c)
            .collect();
        c_try!(copy_prefix_to_c(
            OP,
            "out",
            &rows,
            out,
            len,
            out_written,
            out_required,
        ));
        SidereonStatus::Ok
    })
}

/// Clone the wide-lane stage result out of a `SidereonRtkWideLaneFixedArcSolution`
/// as an owned `SidereonRtkWideLaneArcSolution`. Release with
/// `sidereon_rtk_wide_lane_arc_solution_free`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_wide_lane_fixed_arc_solution_wide_lane(
    solution: *const SidereonRtkWideLaneFixedArcSolution,
    out_wide_lane: *mut *mut SidereonRtkWideLaneArcSolution,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtk_wide_lane_fixed_arc_solution_wide_lane";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_wide_lane, OP, "out_wide_lane"));
        *out = ptr::null_mut();
        let solution = c_try!(require_ref(solution, OP, "solution"));
        let inner = match &solution.inner {
            RtkWideLaneFixedArcSolution::Static(s) => s.wide_lane.clone(),
            RtkWideLaneFixedArcSolution::Sequential(s) => s.wide_lane.clone(),
        };
        write_boxed_handle(out, SidereonRtkWideLaneArcSolution { inner });
        SidereonStatus::Ok
    })
}

/// Clone the ionosphere-free stage result out of a
/// `SidereonRtkWideLaneFixedArcSolution` as an owned
/// `SidereonRtkIonosphereFreeArcSolution`. Release with
/// `sidereon_rtk_ionosphere_free_arc_solution_free`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_wide_lane_fixed_arc_solution_ionosphere_free(
    solution: *const SidereonRtkWideLaneFixedArcSolution,
    out_ionosphere_free: *mut *mut SidereonRtkIonosphereFreeArcSolution,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtk_wide_lane_fixed_arc_solution_ionosphere_free";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_ionosphere_free, OP, "out_ionosphere_free"));
        *out = ptr::null_mut();
        let solution = c_try!(require_ref(solution, OP, "solution"));
        let inner = match &solution.inner {
            RtkWideLaneFixedArcSolution::Static(s) => s.ionosphere_free.clone(),
            RtkWideLaneFixedArcSolution::Sequential(s) => s.ionosphere_free.clone(),
        };
        write_boxed_handle(out, SidereonRtkIonosphereFreeArcSolution { inner });
        SidereonStatus::Ok
    })
}

/// Clone the static branch result out of a `SidereonRtkWideLaneFixedArcSolution`
/// as an owned `SidereonRtkStaticArcSolution` when `branch == Static`.
/// Sets `*out_present = false` and `*out_static = NULL` on the Sequential branch.
/// Release any non-NULL handle with `sidereon_rtk_static_arc_solution_free`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_wide_lane_fixed_arc_solution_static(
    solution: *const SidereonRtkWideLaneFixedArcSolution,
    out_present: *mut bool,
    out_static: *mut *mut SidereonRtkStaticArcSolution,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtk_wide_lane_fixed_arc_solution_static";
    clear_outputs!([out_present, out_static], [solution]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out_present = c_try!(require_out(out_present, OP, "out_present"));
        *out_present = false;
        let out = c_try!(require_out(out_static, OP, "out_static"));
        *out = ptr::null_mut();
        let solution = c_try!(require_ref(solution, OP, "solution"));
        if let RtkWideLaneFixedArcSolution::Static(s) = &solution.inner {
            *out_present = true;
            write_boxed_handle(
                out,
                SidereonRtkStaticArcSolution {
                    inner: s.solution.clone(),
                },
            );
        }
        SidereonStatus::Ok
    })
}

/// Clone the sequential branch result out of a
/// `SidereonRtkWideLaneFixedArcSolution` as an owned `SidereonRtkArcSolution`
/// when `branch == Sequential`. Sets `*out_present = false` and
/// `*out_sequential = NULL` on the Static branch. Release any non-NULL handle
/// with `sidereon_rtk_arc_solution_free`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_wide_lane_fixed_arc_solution_sequential(
    solution: *const SidereonRtkWideLaneFixedArcSolution,
    out_present: *mut bool,
    out_sequential: *mut *mut SidereonRtkArcSolution,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtk_wide_lane_fixed_arc_solution_sequential";
    clear_outputs!([out_present, out_sequential], [solution]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out_present = c_try!(require_out(out_present, OP, "out_present"));
        *out_present = false;
        let out = c_try!(require_out(out_sequential, OP, "out_sequential"));
        *out = ptr::null_mut();
        let solution = c_try!(require_ref(solution, OP, "solution"));
        if let RtkWideLaneFixedArcSolution::Sequential(s) = &solution.inner {
            *out_present = true;
            write_boxed_handle(
                out,
                SidereonRtkArcSolution {
                    inner: s.solution.clone(),
                },
            );
        }
        SidereonStatus::Ok
    })
}

/// Release a `SidereonRtkWideLaneFixedArcSolution`. Passing NULL is a no-op.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_wide_lane_fixed_arc_solution_free(
    solution: *mut SidereonRtkWideLaneFixedArcSolution,
) {
    ffi_boundary("sidereon_rtk_wide_lane_fixed_arc_solution_free", (), || {
        free_boxed(solution);
    });
}

/// Release a static reference-station solution handle. Passing NULL is a no-op.
///
/// Safety: solution is a handle from
/// sidereon_solve_static_reference_station_rinex or NULL.
#[no_mangle]
pub unsafe extern "C" fn sidereon_static_reference_station_solution_free(
    solution: *mut SidereonStaticReferenceStationSolution,
) {
    free_boxed(solution);
}

/// Number of per-epoch solutions in an RTK arc solution.
///
/// Safety: solution is a live handle; out_count points to a size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_arc_solution_epoch_count(
    solution: *const SidereonRtkArcSolution,
    out_count: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_count], [solution]);
    ffi_boundary(
        "sidereon_rtk_arc_solution_epoch_count",
        SidereonStatus::Panic,
        || {
            let out_count = c_try!(require_out(
                out_count,
                "sidereon_rtk_arc_solution_epoch_count",
                "out_count"
            ));
            let solution = c_try!(require_ref(
                solution,
                "sidereon_rtk_arc_solution_epoch_count",
                "solution"
            ));
            *out_count = solution.inner.epochs.len();
            SidereonStatus::Ok
        },
    )
}

/// Copy one epoch's reported solution metadata into *out.
///
/// Safety: solution is a live handle; out points to a SidereonRtkArcEpochMetadata.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_arc_solution_epoch_metadata(
    solution: *const SidereonRtkArcSolution,
    index: usize,
    out: *mut SidereonRtkArcEpochMetadata,
) -> SidereonStatus {
    clear_outputs!([out], [solution]);
    ffi_boundary(
        "sidereon_rtk_arc_solution_epoch_metadata",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out,
                "sidereon_rtk_arc_solution_epoch_metadata",
                "out"
            ));
            let epoch = c_try!(rtk_arc_epoch_at(
                "sidereon_rtk_arc_solution_epoch_metadata",
                solution,
                index
            ));
            *out = SidereonRtkArcEpochMetadata {
                elevation_mask_converged: epoch.elevation_mask_converged,
                released_hold_count: epoch.released_holds.len(),
                reference_satellite_count: epoch.reference_satellite_ids.len(),
                elevation_masked_satellite_count: epoch.elevation_masked_satellite_ids.len(),
                reported_baseline_m: epoch.reported_baseline_m,
                float_baseline_m: epoch.float_baseline_m,
                integer_fixed: epoch.integer_fixed,
                integer_ratio: epoch.integer_ratio,
                newly_fixed_count: epoch.newly_fixed.len(),
                fixed_id_count: epoch.fixed_ids.len(),
                fixed_double_difference_count: epoch.fixed_double_difference_ids.len(),
                used_satellite_count: epoch.used_satellite_ids.len(),
                sd_ambiguity_count: epoch.sd_ambiguities_m.len(),
                residual_count: epoch.residuals.len(),
                has_search: epoch.search.is_some(),
            };
            SidereonStatus::Ok
        },
    )
}

/// Copy one epoch's used satellite id tokens into out. Variable-length output
/// contract.
///
/// Safety: solution is a live handle; out points to len SidereonSatelliteToken or
/// NULL when 0; out_written and out_required point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_arc_solution_epoch_used_satellites(
    solution: *const SidereonRtkArcSolution,
    index: usize,
    out: *mut SidereonSatelliteToken,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [solution]);
    ffi_boundary(
        "sidereon_rtk_arc_solution_epoch_used_satellites",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_rtk_arc_solution_epoch_used_satellites",
                out_written,
                out_required
            ));
            let epoch = c_try!(rtk_arc_epoch_at(
                "sidereon_rtk_arc_solution_epoch_used_satellites",
                solution,
                index
            ));
            let rows: Vec<SidereonSatelliteToken> = epoch
                .used_satellite_ids
                .iter()
                .map(|id| satellite_token_from_text(id))
                .collect();
            c_try!(copy_prefix_to_c(
                "sidereon_rtk_arc_solution_epoch_used_satellites",
                "out",
                &rows,
                out,
                len,
                out_written,
                out_required,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Copy satellite identifiers from the epoch solution.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_arc_solution_epoch_reference_satellites(
    solution: *const SidereonRtkArcSolution,
    index: usize,
    out: *mut SidereonSatelliteToken,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [solution]);
    ffi_boundary(
        "sidereon_rtk_arc_solution_epoch_reference_satellites",
        SidereonStatus::Panic,
        || {
            c_try!(reject_outputs_overlapping_handle(
                "sidereon_rtk_arc_solution_epoch_reference_satellites",
                &[
                    (out.cast(), size_of::<SidereonSatelliteToken>(), len, "out"),
                    (out_written.cast(), size_of::<usize>(), 1, "out_written"),
                    (out_required.cast(), size_of::<usize>(), 1, "out_required")
                ],
                solution,
                "solution"
            ));
            c_try!(init_copy_counts(
                "sidereon_rtk_arc_solution_epoch_reference_satellites",
                out_written,
                out_required
            ));
            let epoch = c_try!(rtk_arc_epoch_at(
                "sidereon_rtk_arc_solution_epoch_reference_satellites",
                solution,
                index
            ));
            let rows: Vec<SidereonSatelliteToken> = epoch
                .reference_satellite_ids
                .iter()
                .map(|id| satellite_token_from_text(id))
                .collect();
            c_try!(copy_prefix_to_c(
                "sidereon_rtk_arc_solution_epoch_reference_satellites",
                "out",
                &rows,
                out,
                len,
                out_written,
                out_required,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Copy satellite identifiers from the epoch solution.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_arc_solution_epoch_elevation_masked_satellites(
    solution: *const SidereonRtkArcSolution,
    index: usize,
    out: *mut SidereonSatelliteToken,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [solution]);
    ffi_boundary(
        "sidereon_rtk_arc_solution_epoch_elevation_masked_satellites",
        SidereonStatus::Panic,
        || {
            c_try!(reject_outputs_overlapping_handle(
                "sidereon_rtk_arc_solution_epoch_elevation_masked_satellites",
                &[
                    (out.cast(), size_of::<SidereonSatelliteToken>(), len, "out"),
                    (out_written.cast(), size_of::<usize>(), 1, "out_written"),
                    (out_required.cast(), size_of::<usize>(), 1, "out_required")
                ],
                solution,
                "solution"
            ));
            c_try!(init_copy_counts(
                "sidereon_rtk_arc_solution_epoch_elevation_masked_satellites",
                out_written,
                out_required
            ));
            let epoch = c_try!(rtk_arc_epoch_at(
                "sidereon_rtk_arc_solution_epoch_elevation_masked_satellites",
                solution,
                index
            ));
            let rows: Vec<SidereonSatelliteToken> = epoch
                .elevation_masked_satellite_ids
                .iter()
                .map(|id| satellite_token_from_text(id))
                .collect();
            c_try!(copy_prefix_to_c(
                "sidereon_rtk_arc_solution_epoch_elevation_masked_satellites",
                "out",
                &rows,
                out,
                len,
                out_written,
                out_required,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Reason an RTK ambiguity hold was released.
#[repr(C)]
#[derive(Clone, Copy)]
pub enum SidereonRtkHoldReleaseReason {
    /// The replacement reference is not held.
    UnheldReference = 0,
    /// Carrier wavelengths cannot share a common integer lattice.
    IncompatibleWavelengths = 1,
}
/// An ambiguity hold released during a reference change.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonReleasedRtkHold {
    /// Released ambiguity identifier.
    pub ambiguity_id: SidereonRtkId,
    /// Release reason.
    pub reason: SidereonRtkHoldReleaseReason,
}
/// Copy the holds released at an epoch. All output arrays follow the variable-length contract.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_arc_solution_epoch_released_holds(
    solution: *const SidereonRtkArcSolution,
    index: usize,
    out: *mut SidereonReleasedRtkHold,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const FN: &str = "sidereon_rtk_arc_solution_epoch_released_holds";
    clear_outputs!([out_written, out_required; out => len], [solution]);
    ffi_boundary(FN, SidereonStatus::Panic, || {
        c_try!(reject_outputs_overlapping_handle(
            FN,
            &[
                (out.cast(), size_of::<SidereonReleasedRtkHold>(), len, "out"),
                (out_written.cast(), size_of::<usize>(), 1, "out_written"),
                (out_required.cast(), size_of::<usize>(), 1, "out_required")
            ],
            solution,
            "solution"
        ));
        c_try!(init_copy_counts(FN, out_written, out_required));
        let epoch = c_try!(rtk_arc_epoch_at(FN, solution, index));
        let rows: Vec<_> = epoch
            .released_holds
            .iter()
            .map(|h| SidereonReleasedRtkHold {
                ambiguity_id: rtk_id_token(&h.ambiguity_id),
                reason: match h.reason {
                    sidereon_core::rtk_filter::RtkHoldReleaseReason::UnheldReference => {
                        SidereonRtkHoldReleaseReason::UnheldReference
                    }
                    sidereon_core::rtk_filter::RtkHoldReleaseReason::IncompatibleWavelengths => {
                        SidereonRtkHoldReleaseReason::IncompatibleWavelengths
                    }
                },
            })
            .collect();
        c_try!(copy_prefix_to_c(
            FN,
            "out",
            &rows,
            out,
            len,
            out_written,
            out_required
        ));
        SidereonStatus::Ok
    })
}
/// Read whether the static rover elevation mask converged.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_static_arc_solution_elevation_mask_converged(
    solution: *const SidereonRtkStaticArcSolution,
    out: *mut bool,
) -> SidereonStatus {
    const FN: &str = "sidereon_rtk_static_arc_solution_elevation_mask_converged";
    clear_outputs!([out], [solution]);
    ffi_boundary(FN, SidereonStatus::Panic, || {
        c_try!(reject_output_overlaps_handle(
            FN, out, "out", solution, "solution"
        ));
        let out = c_try!(require_out(out, FN, "out"));
        *out = c_try!(require_ref(solution, FN, "solution"))
            .inner
            .elevation_mask_converged;
        SidereonStatus::Ok
    })
}

/// Copy one epoch's reported single-difference ambiguities (id, metres) in column
/// order into out. Variable-length output contract.
///
/// Safety: solution is a live handle; out points to len SidereonRtkAmbiguity or
/// NULL when 0; out_written and out_required point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_arc_solution_epoch_sd_ambiguities(
    solution: *const SidereonRtkArcSolution,
    index: usize,
    out: *mut SidereonRtkAmbiguity,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [solution]);
    ffi_boundary(
        "sidereon_rtk_arc_solution_epoch_sd_ambiguities",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_rtk_arc_solution_epoch_sd_ambiguities",
                out_written,
                out_required
            ));
            let epoch = c_try!(rtk_arc_epoch_at(
                "sidereon_rtk_arc_solution_epoch_sd_ambiguities",
                solution,
                index
            ));
            let rows = rtk_ambiguities_to_c(&epoch.sd_ambiguities_m);
            c_try!(copy_prefix_to_c(
                "sidereon_rtk_arc_solution_epoch_sd_ambiguities",
                "out",
                &rows,
                out,
                len,
                out_written,
                out_required,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Copy one of an epoch's single-difference id lists (selected by `which`, a
/// SidereonRtkArcEpochIdList value) into out. Variable-length output contract.
///
/// Safety: solution is a live handle; out points to len SidereonRtkId or NULL
/// when 0; out_written and out_required point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_arc_solution_epoch_string_ids(
    solution: *const SidereonRtkArcSolution,
    index: usize,
    which: u32,
    out: *mut SidereonRtkId,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [solution]);
    ffi_boundary(
        "sidereon_rtk_arc_solution_epoch_string_ids",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_rtk_arc_solution_epoch_string_ids",
                out_written,
                out_required
            ));
            let epoch = c_try!(rtk_arc_epoch_at(
                "sidereon_rtk_arc_solution_epoch_string_ids",
                solution,
                index
            ));
            let source = match which {
                v if v == SidereonRtkArcEpochIdList::NewlyFixed as u32 => &epoch.newly_fixed,
                v if v == SidereonRtkArcEpochIdList::FixedIds as u32 => &epoch.fixed_ids,
                v if v == SidereonRtkArcEpochIdList::FixedDoubleDifferenceIds as u32 => {
                    &epoch.fixed_double_difference_ids
                }
                _ => {
                    set_last_error(
                        "sidereon_rtk_arc_solution_epoch_string_ids: invalid id list code"
                            .to_owned(),
                    );
                    return SidereonStatus::InvalidArgument;
                }
            };
            let rows: Vec<SidereonRtkId> = source.iter().map(|id| rtk_id_token(id)).collect();
            c_try!(copy_prefix_to_c(
                "sidereon_rtk_arc_solution_epoch_string_ids",
                "out",
                &rows,
                out,
                len,
                out_written,
                out_required,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Copy the per-constellation reference single-difference ambiguity ids into out.
/// Variable-length output contract.
///
/// Safety: solution is a live handle; out points to len SidereonRtkArcReferenceOut
/// or NULL when 0; out_written and out_required point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_arc_solution_references(
    solution: *const SidereonRtkArcSolution,
    out: *mut SidereonRtkArcReferenceOut,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [solution]);
    ffi_boundary(
        "sidereon_rtk_arc_solution_references",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_rtk_arc_solution_references",
                out_written,
                out_required
            ));
            let solution = c_try!(require_ref(
                solution,
                "sidereon_rtk_arc_solution_references",
                "solution"
            ));
            let rows: Vec<SidereonRtkArcReferenceOut> = solution
                .inner
                .references
                .iter()
                .map(|(system, reference_id)| SidereonRtkArcReferenceOut {
                    system: rtk_id_token(system),
                    reference_id: rtk_id_token(reference_id),
                })
                .collect();
            c_try!(copy_prefix_to_c(
                "sidereon_rtk_arc_solution_references",
                "out",
                &rows,
                out,
                len,
                out_written,
                out_required,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Copy the satellites dropped by cycle-slip preprocessing into out.
/// Variable-length output contract.
///
/// Safety: solution is a live handle; out points to len SidereonSatelliteToken
/// or NULL when 0; out_written and out_required point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_arc_solution_dropped_sats(
    solution: *const SidereonRtkArcSolution,
    out: *mut SidereonSatelliteToken,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [solution]);
    ffi_boundary(
        "sidereon_rtk_arc_solution_dropped_sats",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_rtk_arc_solution_dropped_sats",
                out_written,
                out_required
            ));
            let solution = c_try!(require_ref(
                solution,
                "sidereon_rtk_arc_solution_dropped_sats",
                "solution"
            ));
            let rows: Vec<SidereonSatelliteToken> = solution
                .inner
                .dropped_sats
                .iter()
                .map(|id| satellite_token_from_text(id))
                .collect();
            c_try!(copy_prefix_to_c(
                "sidereon_rtk_arc_solution_dropped_sats",
                "out",
                &rows,
                out,
                len,
                out_written,
                out_required,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Copy the split cycle-slip arc metadata into out. Variable-length output
/// contract.
///
/// Safety: solution is a live handle; out points to len SidereonRtkArcSplitArc
/// or NULL when 0; out_written and out_required point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_arc_solution_split_cycle_slip_arcs(
    solution: *const SidereonRtkArcSolution,
    out: *mut SidereonRtkArcSplitArc,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [solution]);
    ffi_boundary(
        "sidereon_rtk_arc_solution_split_cycle_slip_arcs",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_rtk_arc_solution_split_cycle_slip_arcs",
                out_written,
                out_required
            ));
            let solution = c_try!(require_ref(
                solution,
                "sidereon_rtk_arc_solution_split_cycle_slip_arcs",
                "solution"
            ));
            let rows: Vec<SidereonRtkArcSplitArc> = solution
                .inner
                .split_cycle_slip_arcs
                .iter()
                .map(rtk_arc_split_arc_to_c)
                .collect();
            c_try!(copy_prefix_to_c(
                "sidereon_rtk_arc_solution_split_cycle_slip_arcs",
                "out",
                &rows,
                out,
                len,
                out_written,
                out_required,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Copy the satellites masked by elevation preprocessing into out.
/// Variable-length output contract.
///
/// Safety: solution is a live handle; out points to len SidereonSatelliteToken
/// or NULL when 0; out_written and out_required point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_arc_solution_elevation_masked_sats(
    solution: *const SidereonRtkArcSolution,
    out: *mut SidereonSatelliteToken,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [solution]);
    ffi_boundary(
        "sidereon_rtk_arc_solution_elevation_masked_sats",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_rtk_arc_solution_elevation_masked_sats",
                out_written,
                out_required
            ));
            let solution = c_try!(require_ref(
                solution,
                "sidereon_rtk_arc_solution_elevation_masked_sats",
                "solution"
            ));
            let rows: Vec<SidereonSatelliteToken> = solution
                .inner
                .elevation_masked_sats
                .iter()
                .map(|id| satellite_token_from_text(id))
                .collect();
            c_try!(copy_prefix_to_c(
                "sidereon_rtk_arc_solution_elevation_masked_sats",
                "out",
                &rows,
                out,
                len,
                out_written,
                out_required,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Copy the final posterior measurement covariance into out as row-major doubles.
/// Variable-length output contract.
///
/// Safety: solution is a live handle; out points to len doubles or NULL when 0;
/// out_written and out_required point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_arc_solution_measurement_covariance(
    solution: *const SidereonRtkArcSolution,
    out: *mut f64,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [solution]);
    ffi_boundary(
        "sidereon_rtk_arc_solution_measurement_covariance",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_rtk_arc_solution_measurement_covariance",
                out_written,
                out_required
            ));
            let solution = c_try!(require_ref(
                solution,
                "sidereon_rtk_arc_solution_measurement_covariance",
                "solution"
            ));
            c_try!(copy_prefix_to_c(
                "sidereon_rtk_arc_solution_measurement_covariance",
                "out",
                &solution.inner.measurement_covariance,
                out,
                len,
                out_written,
                out_required,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Copy the final carried filter-state baseline (metres) into out_baseline.
///
/// Safety: solution is a live handle; out_baseline points to at least len doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_arc_solution_final_baseline(
    solution: *const SidereonRtkArcSolution,
    out_baseline: *mut f64,
    len: usize,
) -> SidereonStatus {
    clear_outputs!([out_baseline => len.min(3)], [solution]);
    ffi_boundary(
        "sidereon_rtk_arc_solution_final_baseline",
        SidereonStatus::Panic,
        || {
            let solution = c_try!(require_ref(
                solution,
                "sidereon_rtk_arc_solution_final_baseline",
                "solution"
            ));
            c_try!(copy_exact_f64s(
                "sidereon_rtk_arc_solution_final_baseline",
                "out_baseline",
                out_baseline,
                len,
                &solution.inner.final_state.baseline_m,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Number of epochs incorporated into the final carried filter state.
///
/// Safety: solution is a live handle; out_count points to a size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_arc_solution_final_epoch_count(
    solution: *const SidereonRtkArcSolution,
    out_count: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_count], [solution]);
    ffi_boundary(
        "sidereon_rtk_arc_solution_final_epoch_count",
        SidereonStatus::Panic,
        || {
            let out_count = c_try!(require_out(
                out_count,
                "sidereon_rtk_arc_solution_final_epoch_count",
                "out_count"
            ));
            let solution = c_try!(require_ref(
                solution,
                "sidereon_rtk_arc_solution_final_epoch_count",
                "solution"
            ));
            *out_count = solution.inner.final_state.epoch_count;
            SidereonStatus::Ok
        },
    )
}

/// Release an RTK arc solution handle. Passing NULL is a no-op.
///
/// Safety: solution is a handle from sidereon_solve_rtk_arc or NULL.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_arc_solution_free(solution: *mut SidereonRtkArcSolution) {
    free_boxed(solution);
}

// --- RTCM 3 from-scratch message construction (sidereon_core::rtcm) -----------
//
// The C binding already decodes RTCM 3 into a SidereonRtcmMessages handle and
// encodes a held message back to a body/frame. These builders create the same
// handle from caller-supplied fields, so the existing
// sidereon_rtcm_message_encode / sidereon_rtcm_message_to_frame and the typed
// accessors close the construct -> encode -> decode loop. Each builder wraps one
// constructed sidereon_core::rtcm::Message in a single-element list.

/// Build a single-frequency RTK arc from parsed paired RINEX observations and
/// an SP3 ephemeris. The core builder performs epoch and satellite selection,
/// signal-pair extraction, transmit-time lookups, wavelength construction, and
/// skipped-epoch accounting.
///
/// Safety: sp3, base_obs, rover_obs, and options must be live handles/pointers;
/// out_arc must point to storage for a SidereonRtkRinexArc*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_build_rinex_rtk_arc(
    sp3: *const SidereonSp3,
    base_obs: *const SidereonRinexObs,
    rover_obs: *const SidereonRinexObs,
    options: *const SidereonRtkRinexArcOptions,
    out_arc: *mut *mut SidereonRtkRinexArc,
) -> SidereonStatus {
    build_rinex_rtk_arc_impl(
        "sidereon_build_rinex_rtk_arc",
        SourceArg::Sp3(sp3),
        base_obs,
        rover_obs,
        options,
        out_arc,
    )
}

pub(crate) unsafe fn build_rinex_rtk_arc_impl(
    fn_name: &str,
    source: SourceArg,
    base_obs: *const SidereonRinexObs,
    rover_obs: *const SidereonRinexObs,
    options: *const SidereonRtkRinexArcOptions,
    out_arc: *mut *mut SidereonRtkRinexArc,
) -> SidereonStatus {
    engine_error_operation_boundary(fn_name, SidereonStatus::Panic, || {
        let out_arc = c_try!(require_out(out_arc, fn_name, "out_arc"));
        *out_arc = ptr::null_mut();
        let source = c_try!(source.open(fn_name));
        let base_obs = c_try!(require_ref(base_obs, fn_name, "base_obs"));
        let rover_obs = c_try!(require_ref(rover_obs, fn_name, "rover_obs"));
        let options = c_try!(require_ref(options, fn_name, "options"));
        let options = c_try!(rtk_rinex_arc_options_from_c(fn_name, options,));
        match c_try!(source.run(fn_name, |any| build_rinex_rtk_arc(
            any.observable(),
            &base_obs.inner,
            &rover_obs.inner,
            &options
        ))) {
            Ok(inner) => {
                write_boxed_handle(out_arc, SidereonRtkRinexArc { inner });
                SidereonStatus::Ok
            }
            Err(err) => map_rtk_rinex_arc_error(fn_name, &err),
        }
    })
}

/// Build a dual-frequency RTK arc from parsed paired RINEX observations and an
/// SP3 ephemeris. The core builder performs all epoch, satellite, signal-pair,
/// transmit-time, and skipped-epoch processing.
///
/// Safety: sp3, base_obs, rover_obs, and options must be live handles/pointers;
/// out_arc must point to storage for a SidereonRtkRinexDualFrequencyArc*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_build_dual_frequency_rinex_rtk_arc(
    sp3: *const SidereonSp3,
    base_obs: *const SidereonRinexObs,
    rover_obs: *const SidereonRinexObs,
    options: *const SidereonRtkRinexDualArcOptions,
    out_arc: *mut *mut SidereonRtkRinexDualFrequencyArc,
) -> SidereonStatus {
    build_dual_frequency_rinex_rtk_arc_impl(
        "sidereon_build_dual_frequency_rinex_rtk_arc",
        SourceArg::Sp3(sp3),
        base_obs,
        rover_obs,
        options,
        out_arc,
    )
}

pub(crate) unsafe fn build_dual_frequency_rinex_rtk_arc_impl(
    fn_name: &str,
    source: SourceArg,
    base_obs: *const SidereonRinexObs,
    rover_obs: *const SidereonRinexObs,
    options: *const SidereonRtkRinexDualArcOptions,
    out_arc: *mut *mut SidereonRtkRinexDualFrequencyArc,
) -> SidereonStatus {
    engine_error_operation_boundary(fn_name, SidereonStatus::Panic, || {
        let out_arc = c_try!(require_out(out_arc, fn_name, "out_arc"));
        *out_arc = ptr::null_mut();
        let source = c_try!(source.open(fn_name));
        let base_obs = c_try!(require_ref(base_obs, fn_name, "base_obs"));
        let rover_obs = c_try!(require_ref(rover_obs, fn_name, "rover_obs"));
        let options = c_try!(require_ref(options, fn_name, "options"));
        let options = c_try!(rtk_rinex_dual_arc_options_from_c(fn_name, options,));
        match c_try!(
            source.run(fn_name, |any| build_dual_frequency_rinex_rtk_arc(
                any.observable(),
                &base_obs.inner,
                &rover_obs.inner,
                &options,
            ))
        ) {
            Ok(inner) => {
                write_boxed_handle(out_arc, SidereonRtkRinexDualFrequencyArc { inner });
                SidereonStatus::Ok
            }
            Err(err) => map_rtk_rinex_arc_error(fn_name, &err),
        }
    })
}

/// Number of epochs in a single-frequency RINEX RTK arc.
///
/// Safety: arc must be a live handle; out_count must point to a size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_rinex_arc_epoch_count(
    arc: *const SidereonRtkRinexArc,
    out_count: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_count], [arc]);
    ffi_boundary(
        "sidereon_rtk_rinex_arc_epoch_count",
        SidereonStatus::Panic,
        || {
            let out_count = c_try!(require_out(
                out_count,
                "sidereon_rtk_rinex_arc_epoch_count",
                "out_count"
            ));
            let arc = c_try!(require_ref(
                arc,
                "sidereon_rtk_rinex_arc_epoch_count",
                "arc"
            ));
            *out_count = arc.inner.epochs.len();
            SidereonStatus::Ok
        },
    )
}

/// Number of base epochs skipped by the single-frequency RINEX RTK arc
/// builder.
///
/// Safety: arc must be a live handle; out_count must point to a size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_rinex_arc_skipped_epoch_count(
    arc: *const SidereonRtkRinexArc,
    out_count: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_count], [arc]);
    ffi_boundary(
        "sidereon_rtk_rinex_arc_skipped_epoch_count",
        SidereonStatus::Panic,
        || {
            let out_count = c_try!(require_out(
                out_count,
                "sidereon_rtk_rinex_arc_skipped_epoch_count",
                "out_count"
            ));
            let arc = c_try!(require_ref(
                arc,
                "sidereon_rtk_rinex_arc_skipped_epoch_count",
                "arc"
            ));
            *out_count = arc.inner.skipped_epoch_count;
            SidereonStatus::Ok
        },
    )
}

/// Copy the measurements the single-frequency RINEX RTK arc builder left out
/// for want of a carrier frequency, in the order the builder met them: epoch by
/// epoch, base before rover, satellites in token order. Uses the
/// variable-length output contract documented at the top of the header.
///
/// Safety: arc must be a live handle; out must point to len writable
/// SidereonRtkRinexUnresolvedCarrier values or be NULL when len is 0;
/// out_written and out_required must point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_rinex_arc_unresolved_carriers(
    arc: *const SidereonRtkRinexArc,
    out: *mut SidereonRtkRinexUnresolvedCarrier,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_rtk_rinex_arc_unresolved_carriers";
    clear_outputs!([out_written, out_required; out => len], [arc]);
    ffi_boundary(FN_NAME, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(FN_NAME, out_written, out_required));
        let arc = c_try!(require_ref(arc, FN_NAME, "arc"));
        let rows = c_try!(rtk_rinex_unresolved_carriers_to_c(
            FN_NAME,
            &arc.inner.unresolved_carriers
        ));
        c_try!(copy_prefix_to_c(
            FN_NAME,
            "out",
            &rows,
            out,
            len,
            out_written,
            out_required,
        ));
        SidereonStatus::Ok
    })
}

/// Copy one single-frequency RINEX RTK arc epoch's counts and optional fields.
///
/// Safety: arc must be a live handle; out must point to a
/// SidereonRtkArcEpochOutMetadata.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_rinex_arc_epoch_metadata(
    arc: *const SidereonRtkRinexArc,
    index: usize,
    out: *mut SidereonRtkArcEpochOutMetadata,
) -> SidereonStatus {
    clear_outputs!([out], [arc]);
    ffi_boundary(
        "sidereon_rtk_rinex_arc_epoch_metadata",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out,
                "sidereon_rtk_rinex_arc_epoch_metadata",
                "out"
            ));
            let epoch = c_try!(rtk_rinex_arc_epoch_at(
                "sidereon_rtk_rinex_arc_epoch_metadata",
                arc,
                index,
            ));
            *out = rtk_arc_epoch_metadata_to_c(epoch);
            SidereonStatus::Ok
        },
    )
}

/// Copy one single-frequency RINEX RTK arc epoch's base observations.
///
/// Safety: arc must be a live handle; out points to len output entries or is
/// NULL when len is zero; out_written and out_required must point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_rinex_arc_epoch_base_observations(
    arc: *const SidereonRtkRinexArc,
    index: usize,
    out: *mut SidereonRtkArcObservationOut,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [arc]);
    ffi_boundary(
        "sidereon_rtk_rinex_arc_epoch_base_observations",
        SidereonStatus::Panic,
        || {
            copy_rinex_arc_epoch_observations(
                "sidereon_rtk_rinex_arc_epoch_base_observations",
                arc,
                index,
                false,
                RtkVariableOut {
                    out,
                    len,
                    out_written,
                    out_required,
                },
            )
        },
    )
}

/// Copy one single-frequency RINEX RTK arc epoch's rover observations.
///
/// Safety: arc must be a live handle; out points to len output entries or is
/// NULL when len is zero; out_written and out_required must point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_rinex_arc_epoch_rover_observations(
    arc: *const SidereonRtkRinexArc,
    index: usize,
    out: *mut SidereonRtkArcObservationOut,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [arc]);
    ffi_boundary(
        "sidereon_rtk_rinex_arc_epoch_rover_observations",
        SidereonStatus::Panic,
        || {
            copy_rinex_arc_epoch_observations(
                "sidereon_rtk_rinex_arc_epoch_rover_observations",
                arc,
                index,
                true,
                RtkVariableOut {
                    out,
                    len,
                    out_written,
                    out_required,
                },
            )
        },
    )
}

/// Copy one single-frequency RINEX RTK arc epoch's shared satellite positions.
///
/// Safety: arc must be a live handle; out points to len output entries or is
/// NULL when len is zero; out_written and out_required must point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_rinex_arc_epoch_satellite_positions(
    arc: *const SidereonRtkRinexArc,
    index: usize,
    out: *mut SidereonRtkArcPositionOut,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [arc]);
    ffi_boundary(
        "sidereon_rtk_rinex_arc_epoch_satellite_positions",
        SidereonStatus::Panic,
        || {
            copy_rinex_arc_epoch_positions(
                "sidereon_rtk_rinex_arc_epoch_satellite_positions",
                arc,
                index,
                0,
                RtkVariableOut {
                    out,
                    len,
                    out_written,
                    out_required,
                },
            )
        },
    )
}

/// Copy one single-frequency RINEX RTK arc epoch's base transmit-time
/// satellite positions.
///
/// Safety: arc must be a live handle; out points to len output entries or is
/// NULL when len is zero; out_written and out_required must point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_rinex_arc_epoch_base_satellite_positions(
    arc: *const SidereonRtkRinexArc,
    index: usize,
    out: *mut SidereonRtkArcPositionOut,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [arc]);
    ffi_boundary(
        "sidereon_rtk_rinex_arc_epoch_base_satellite_positions",
        SidereonStatus::Panic,
        || {
            copy_rinex_arc_epoch_positions(
                "sidereon_rtk_rinex_arc_epoch_base_satellite_positions",
                arc,
                index,
                1,
                RtkVariableOut {
                    out,
                    len,
                    out_written,
                    out_required,
                },
            )
        },
    )
}

/// Copy one single-frequency RINEX RTK arc epoch's rover transmit-time
/// satellite positions.
///
/// Safety: arc must be a live handle; out points to len output entries or is
/// NULL when len is zero; out_written and out_required must point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_rinex_arc_epoch_rover_satellite_positions(
    arc: *const SidereonRtkRinexArc,
    index: usize,
    out: *mut SidereonRtkArcPositionOut,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [arc]);
    ffi_boundary(
        "sidereon_rtk_rinex_arc_epoch_rover_satellite_positions",
        SidereonStatus::Panic,
        || {
            copy_rinex_arc_epoch_positions(
                "sidereon_rtk_rinex_arc_epoch_rover_satellite_positions",
                arc,
                index,
                2,
                RtkVariableOut {
                    out,
                    len,
                    out_written,
                    out_required,
                },
            )
        },
    )
}

/// Copy the single-frequency RINEX RTK arc's carrier wavelengths in ambiguity
/// id order.
///
/// Safety: arc must be a live handle; out points to len output entries or is
/// NULL when len is zero; out_written and out_required must point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_rinex_arc_wavelengths_m(
    arc: *const SidereonRtkRinexArc,
    out: *mut SidereonRtkMapValue,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [arc]);
    ffi_boundary(
        "sidereon_rtk_rinex_arc_wavelengths_m",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_rtk_rinex_arc_wavelengths_m",
                out_written,
                out_required
            ));
            let arc = c_try!(require_ref(
                arc,
                "sidereon_rtk_rinex_arc_wavelengths_m",
                "arc"
            ));
            let rows = rtk_map_values_to_c(&arc.inner.wavelengths_m);
            c_try!(copy_prefix_to_c(
                "sidereon_rtk_rinex_arc_wavelengths_m",
                "out",
                &rows,
                out,
                len,
                out_written,
                out_required,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Copy the single-frequency RINEX RTK arc's code-to-phase offsets in ambiguity
/// id order.
///
/// Safety: arc must be a live handle; out points to len output entries or is
/// NULL when len is zero; out_written and out_required must point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_rinex_arc_offsets_m(
    arc: *const SidereonRtkRinexArc,
    out: *mut SidereonRtkMapValue,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [arc]);
    ffi_boundary(
        "sidereon_rtk_rinex_arc_offsets_m",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_rtk_rinex_arc_offsets_m",
                out_written,
                out_required
            ));
            let arc = c_try!(require_ref(arc, "sidereon_rtk_rinex_arc_offsets_m", "arc"));
            let rows = rtk_map_values_to_c(&arc.inner.offsets_m);
            c_try!(copy_prefix_to_c(
                "sidereon_rtk_rinex_arc_offsets_m",
                "out",
                &rows,
                out,
                len,
                out_written,
                out_required,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Release a single-frequency RINEX RTK arc. Passing NULL is a no-op.
///
/// Safety: arc must be NULL or a live handle from
/// sidereon_build_rinex_rtk_arc.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_rinex_arc_free(arc: *mut SidereonRtkRinexArc) {
    free_boxed(arc);
}

/// Number of epochs in a dual-frequency RINEX RTK arc.
///
/// Safety: arc must be a live handle; out_count must point to a size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_rinex_dual_frequency_arc_epoch_count(
    arc: *const SidereonRtkRinexDualFrequencyArc,
    out_count: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_count], [arc]);
    ffi_boundary(
        "sidereon_rtk_rinex_dual_frequency_arc_epoch_count",
        SidereonStatus::Panic,
        || {
            let out_count = c_try!(require_out(
                out_count,
                "sidereon_rtk_rinex_dual_frequency_arc_epoch_count",
                "out_count"
            ));
            let arc = c_try!(require_ref(
                arc,
                "sidereon_rtk_rinex_dual_frequency_arc_epoch_count",
                "arc"
            ));
            *out_count = arc.inner.epochs.len();
            SidereonStatus::Ok
        },
    )
}

/// Number of base epochs skipped by the dual-frequency RINEX RTK arc builder.
///
/// Safety: arc must be a live handle; out_count must point to a size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_rinex_dual_frequency_arc_skipped_epoch_count(
    arc: *const SidereonRtkRinexDualFrequencyArc,
    out_count: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_count], [arc]);
    ffi_boundary(
        "sidereon_rtk_rinex_dual_frequency_arc_skipped_epoch_count",
        SidereonStatus::Panic,
        || {
            let out_count = c_try!(require_out(
                out_count,
                "sidereon_rtk_rinex_dual_frequency_arc_skipped_epoch_count",
                "out_count"
            ));
            let arc = c_try!(require_ref(
                arc,
                "sidereon_rtk_rinex_dual_frequency_arc_skipped_epoch_count",
                "arc"
            ));
            *out_count = arc.inner.skipped_epoch_count;
            SidereonStatus::Ok
        },
    )
}

/// Copy the measurements the dual-frequency RINEX RTK arc builder left out for
/// want of a carrier frequency, in the order the builder met them: epoch by
/// epoch, base before rover, satellites in token order. A pair names two phase
/// observables; each one without a frequency is reported once. Uses the
/// variable-length output contract documented at the top of the header.
///
/// Safety: arc must be a live handle; out must point to len writable
/// SidereonRtkRinexUnresolvedCarrier values or be NULL when len is 0;
/// out_written and out_required must point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_rinex_dual_frequency_arc_unresolved_carriers(
    arc: *const SidereonRtkRinexDualFrequencyArc,
    out: *mut SidereonRtkRinexUnresolvedCarrier,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_rtk_rinex_dual_frequency_arc_unresolved_carriers";
    clear_outputs!([out_written, out_required; out => len], [arc]);
    ffi_boundary(FN_NAME, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(FN_NAME, out_written, out_required));
        let arc = c_try!(require_ref(arc, FN_NAME, "arc"));
        let rows = c_try!(rtk_rinex_unresolved_carriers_to_c(
            FN_NAME,
            &arc.inner.unresolved_carriers
        ));
        c_try!(copy_prefix_to_c(
            FN_NAME,
            "out",
            &rows,
            out,
            len,
            out_written,
            out_required,
        ));
        SidereonStatus::Ok
    })
}

/// Copy one dual-frequency RINEX RTK arc epoch's time, counts, and optional
/// fields into *out. The optional sort key is copied separately.
///
/// Safety: arc must be a live handle; out must point to a
/// SidereonRtkRinexDualFrequencyArcEpochOutMetadata.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_rinex_dual_frequency_arc_epoch_metadata(
    arc: *const SidereonRtkRinexDualFrequencyArc,
    index: usize,
    out: *mut SidereonRtkRinexDualFrequencyArcEpochOutMetadata,
) -> SidereonStatus {
    clear_outputs!([out], [arc]);
    ffi_boundary(
        "sidereon_rtk_rinex_dual_frequency_arc_epoch_metadata",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out,
                "sidereon_rtk_rinex_dual_frequency_arc_epoch_metadata",
                "out"
            ));
            let epoch = c_try!(rtk_rinex_dual_frequency_arc_epoch_at(
                "sidereon_rtk_rinex_dual_frequency_arc_epoch_metadata",
                arc,
                index,
            ));
            *out = rtk_rinex_dual_frequency_epoch_metadata_to_c(epoch);
            SidereonStatus::Ok
        },
    )
}

/// Copy one dual-frequency RINEX RTK arc epoch's optional sort key as UTF-8
/// bytes without a terminating NUL.
///
/// Safety: arc must be a live handle; out points to len bytes or is NULL when
/// len is zero; out_written and out_required must point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_rinex_dual_frequency_arc_epoch_sort_key(
    arc: *const SidereonRtkRinexDualFrequencyArc,
    index: usize,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [arc]);
    ffi_boundary(
        "sidereon_rtk_rinex_dual_frequency_arc_epoch_sort_key",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_rtk_rinex_dual_frequency_arc_epoch_sort_key",
                out_written,
                out_required
            ));
            let epoch = c_try!(rtk_rinex_dual_frequency_arc_epoch_at(
                "sidereon_rtk_rinex_dual_frequency_arc_epoch_sort_key",
                arc,
                index,
            ));
            let key = epoch.epoch_sort_key.as_deref().unwrap_or("");
            c_try!(copy_prefix_to_c(
                "sidereon_rtk_rinex_dual_frequency_arc_epoch_sort_key",
                "out",
                key.as_bytes(),
                out,
                len,
                out_written,
                out_required,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Copy one dual-frequency RINEX RTK arc epoch's paired observations.
///
/// Safety: arc must be a live handle; out points to len output entries or is
/// NULL when len is zero; out_written and out_required must point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_rinex_dual_frequency_arc_epoch_observations(
    arc: *const SidereonRtkRinexDualFrequencyArc,
    index: usize,
    out: *mut SidereonRtkDualFrequencySatelliteObservationOut,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [arc]);
    ffi_boundary(
        "sidereon_rtk_rinex_dual_frequency_arc_epoch_observations",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_rtk_rinex_dual_frequency_arc_epoch_observations",
                out_written,
                out_required
            ));
            let epoch = c_try!(rtk_rinex_dual_frequency_arc_epoch_at(
                "sidereon_rtk_rinex_dual_frequency_arc_epoch_observations",
                arc,
                index,
            ));
            let rows = rtk_dual_frequency_satellite_observations_to_c(&epoch.observations);
            c_try!(copy_prefix_to_c(
                "sidereon_rtk_rinex_dual_frequency_arc_epoch_observations",
                "out",
                &rows,
                out,
                len,
                out_written,
                out_required,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Copy one dual-frequency RINEX RTK arc epoch's shared satellite positions.
///
/// Safety: arc must be a live handle; out points to len output entries or is
/// NULL when len is zero; out_written and out_required must point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_rinex_dual_frequency_arc_epoch_satellite_positions(
    arc: *const SidereonRtkRinexDualFrequencyArc,
    index: usize,
    out: *mut SidereonRtkArcPositionOut,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [arc]);
    ffi_boundary(
        "sidereon_rtk_rinex_dual_frequency_arc_epoch_satellite_positions",
        SidereonStatus::Panic,
        || {
            copy_rinex_dual_frequency_arc_epoch_positions(
                "sidereon_rtk_rinex_dual_frequency_arc_epoch_satellite_positions",
                arc,
                index,
                0,
                RtkVariableOut {
                    out,
                    len,
                    out_written,
                    out_required,
                },
            )
        },
    )
}

/// Copy one dual-frequency RINEX RTK arc epoch's base transmit-time satellite
/// positions.
///
/// Safety: arc must be a live handle; out points to len output entries or is
/// NULL when len is zero; out_written and out_required must point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_rinex_dual_frequency_arc_epoch_base_satellite_positions(
    arc: *const SidereonRtkRinexDualFrequencyArc,
    index: usize,
    out: *mut SidereonRtkArcPositionOut,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [arc]);
    ffi_boundary(
        "sidereon_rtk_rinex_dual_frequency_arc_epoch_base_satellite_positions",
        SidereonStatus::Panic,
        || {
            copy_rinex_dual_frequency_arc_epoch_positions(
                "sidereon_rtk_rinex_dual_frequency_arc_epoch_base_satellite_positions",
                arc,
                index,
                1,
                RtkVariableOut {
                    out,
                    len,
                    out_written,
                    out_required,
                },
            )
        },
    )
}

/// Copy one dual-frequency RINEX RTK arc epoch's rover transmit-time satellite
/// positions.
///
/// Safety: arc must be a live handle; out points to len output entries or is
/// NULL when len is zero; out_written and out_required must point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_rinex_dual_frequency_arc_epoch_rover_satellite_positions(
    arc: *const SidereonRtkRinexDualFrequencyArc,
    index: usize,
    out: *mut SidereonRtkArcPositionOut,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [arc]);
    ffi_boundary(
        "sidereon_rtk_rinex_dual_frequency_arc_epoch_rover_satellite_positions",
        SidereonStatus::Panic,
        || {
            copy_rinex_dual_frequency_arc_epoch_positions(
                "sidereon_rtk_rinex_dual_frequency_arc_epoch_rover_satellite_positions",
                arc,
                index,
                2,
                RtkVariableOut {
                    out,
                    len,
                    out_written,
                    out_required,
                },
            )
        },
    )
}

/// Release a dual-frequency RINEX RTK arc. Passing NULL is a no-op.
///
/// Safety: arc must be NULL or a live handle from
/// sidereon_build_dual_frequency_rinex_rtk_arc.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_rinex_dual_frequency_arc_free(
    arc: *mut SidereonRtkRinexDualFrequencyArc,
) {
    free_boxed(arc);
}

/// Solve one static RTK baseline directly from parsed RINEX OBS plus SP3. On
/// success writes a static-arc solution handle to *out_solution. Release it with
/// sidereon_rtk_static_arc_solution_free.
///
/// Safety: sp3, base_obs, rover_obs, and config must be live handles/pointers;
/// out_solution must point to storage for a SidereonRtkStaticArcSolution*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_static_rinex_rtk_baseline(
    sp3: *const SidereonSp3,
    base_obs: *const SidereonRinexObs,
    rover_obs: *const SidereonRinexObs,
    config: *const SidereonRtkRinexStaticBaselineConfig,
    out_solution: *mut *mut SidereonRtkStaticArcSolution,
) -> SidereonStatus {
    solve_static_rinex_rtk_baseline_impl(
        "sidereon_solve_static_rinex_rtk_baseline",
        SourceArg::Sp3(sp3),
        base_obs,
        rover_obs,
        config,
        out_solution,
    )
}

pub(crate) unsafe fn solve_static_rinex_rtk_baseline_impl(
    fn_name: &str,
    source: SourceArg,
    base_obs: *const SidereonRinexObs,
    rover_obs: *const SidereonRinexObs,
    config: *const SidereonRtkRinexStaticBaselineConfig,
    out_solution: *mut *mut SidereonRtkStaticArcSolution,
) -> SidereonStatus {
    engine_error_operation_boundary(fn_name, SidereonStatus::Panic, || {
        let out_solution = c_try!(require_out(out_solution, fn_name, "out_solution"));
        *out_solution = ptr::null_mut();
        let source = c_try!(source.open(fn_name));
        let base_obs = c_try!(require_ref(base_obs, fn_name, "base_obs"));
        let rover_obs = c_try!(require_ref(rover_obs, fn_name, "rover_obs"));
        let config = c_try!(require_ref(config, fn_name, "config"));
        let options = c_try!(rtk_rinex_arc_options_from_c(fn_name, &config.arc_options,));
        let arc = match c_try!(source.run(fn_name, |any| build_rinex_rtk_arc(
            any.observable(),
            &base_obs.inner,
            &rover_obs.inner,
            &options,
        ))) {
            Ok(arc) => arc,
            Err(err) => {
                return map_rtk_rinex_arc_error(fn_name, &err);
            }
        };
        let core_config = c_try!(rtk_rinex_static_config_from_c(
            fn_name,
            config,
            arc.wavelengths_m.clone(),
            arc.offsets_m.clone(),
        ));
        match solve_static_rtk_arc(&arc.epochs, &core_config) {
            Ok(inner) => {
                write_boxed_handle(out_solution, SidereonRtkStaticArcSolution { inner });
                SidereonStatus::Ok
            }
            Err(err) => map_rtk_static_arc_error(fn_name, &err),
        }
    })
}

/// Solve a multi-epoch static reference-station coordinate from parsed RINEX
/// OBS plus SP3. Release the result with
/// sidereon_static_reference_station_solution_free.
///
/// Safety: sp3, reference_obs, rover_obs, and config must be live
/// handles/pointers; out_solution must point to storage for a
/// SidereonStaticReferenceStationSolution*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_static_reference_station_rinex(
    sp3: *const SidereonSp3,
    reference_obs: *const SidereonRinexObs,
    rover_obs: *const SidereonRinexObs,
    config: *const SidereonStaticReferenceStationRinexConfig,
    out_solution: *mut *mut SidereonStaticReferenceStationSolution,
) -> SidereonStatus {
    static_reference_station_rinex_impl(
        "sidereon_solve_static_reference_station_rinex",
        SourceArg::Sp3(sp3),
        reference_obs,
        rover_obs,
        config,
        ptr::null(),
        out_solution,
    )
}

/// `sidereon_solve_static_reference_station_rinex` with the limits the code-DGNSS
/// solution has to meet and the coarse search of its solve. `code_policy` NULL takes
/// the defaults. A policy is refused when `config` does not enable the code-DGNSS
/// mode.
///
/// Safety: as `sidereon_solve_static_reference_station_rinex`; code_policy must be
/// NULL or point to a SidereonSppSolvePolicy.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_static_reference_station_rinex_v2(
    sp3: *const SidereonSp3,
    reference_obs: *const SidereonRinexObs,
    rover_obs: *const SidereonRinexObs,
    config: *const SidereonStaticReferenceStationRinexConfig,
    code_policy: *const SidereonSppSolvePolicy,
    out_solution: *mut *mut SidereonStaticReferenceStationSolution,
) -> SidereonStatus {
    static_reference_station_rinex_impl(
        "sidereon_solve_static_reference_station_rinex_v2",
        SourceArg::Sp3(sp3),
        reference_obs,
        rover_obs,
        config,
        code_policy,
        out_solution,
    )
}

/// Evaluate `$body` with `$source` bound to a source that assembles RINEX epochs. The
/// corrected broadcast ephemerides bring the GLONASS channels and the coefficients of
/// their navigation product.
macro_rules! with_station_source {
    ($any:expr, |$source:ident| $body:expr) => {{
        use sidereon_core::positioning::RinexSppSource;
        let stated = match $any {
            AnySource::Ionosphere(stated) => Some(stated.as_ref()),
            _ => None,
        };
        macro_rules! over {
            ($product:expr) => {
                match stated {
                    Some(stated) => {
                        let with_sets = stated.over($product);
                        let $source = &with_sets;
                        $body
                    }
                    None => {
                        let $source = $product;
                        $body
                    }
                }
            };
        }
        match $any.product() {
            AnySource::Sp3(product) => over!(*product),
            AnySource::Broadcast(product) => over!(*product),
            AnySource::Functions(product) => over!(product),
            AnySource::Sbas(parts, product) => {
                let product = RinexSppSource::with_broadcast_context(product, parts.broadcast());
                over!(&product)
            }
            AnySource::Ssr(broadcast, product, _) => {
                let product = RinexSppSource::with_broadcast_context(product, *broadcast);
                over!(&product)
            }
            other => {
                let product = RinexSppSource::new(other.both());
                over!(&product)
            }
        }
    }};
}

pub(crate) unsafe fn static_reference_station_rinex_impl(
    fn_name: &str,
    source: SourceArg,
    reference_obs: *const SidereonRinexObs,
    rover_obs: *const SidereonRinexObs,
    config: *const SidereonStaticReferenceStationRinexConfig,
    code_policy: *const SidereonSppSolvePolicy,
    out_solution: *mut *mut SidereonStaticReferenceStationSolution,
) -> SidereonStatus {
    engine_error_operation_boundary(fn_name, SidereonStatus::Panic, || {
        let out_solution = c_try!(require_out(out_solution, fn_name, "out_solution"));
        *out_solution = ptr::null_mut();
        let source = c_try!(source.open(fn_name));
        let reference_obs = c_try!(require_ref(reference_obs, fn_name, "reference_obs"));
        let rover_obs = c_try!(require_ref(rover_obs, fn_name, "rover_obs"));
        let config = c_try!(require_ref(config, fn_name, "config"));
        let code_options = if config.enable_code_dgnss {
            match RinexSppOptions::default_for(&rover_obs.inner) {
                Ok(options) => Some(options),
                Err(err) => {
                    set_last_error(format!("{fn_name}: {err}"));
                    return SidereonStatus::InvalidArgument;
                }
            }
        } else {
            None
        };
        let carrier_options = if config.enable_carrier_rtk {
            Some(c_try!(static_reference_carrier_options_from_c(
                fn_name, config,
            )))
        } else {
            None
        };
        let mut options = StaticReferenceStationRinexOptions::new(
            code_options,
            carrier_options,
            config.with_geodetic,
        );
        if let Some(policy) = code_policy.as_ref() {
            if !config.enable_code_dgnss {
                return extra_invalid_arg(
                    fn_name,
                    "code_policy is not read without config.enable_code_dgnss",
                );
            }
            options = options
                .with_code_policy(c_try!(crate::solve::solve_policy_from_c(fn_name, policy)));
        }
        let solved = c_try!(source.run(fn_name, |any| {
            let (reference, rover) = (&reference_obs.inner, &rover_obs.inner);
            let position = config.reference_position_m;
            with_station_source!(any, |source| solve_static_reference_station_rinex(
                source, reference, rover, position, &options,
            ))
        }));
        match solved {
            Ok(inner) => {
                write_boxed_handle(
                    out_solution,
                    SidereonStaticReferenceStationSolution { inner },
                );
                SidereonStatus::Ok
            }
            Err(err) => map_static_reference_error(fn_name, &err),
        }
    })
}

/// Solve one static dual-frequency wide-lane fixed RTK baseline directly from
/// parsed RINEX OBS plus SP3. An arc is split at a detected cycle slip, and a part
/// with fewer than 10 epochs is left out;
/// `sidereon_solve_wide_lane_fixed_rinex_rtk_baseline_with_options` takes another
/// choice. Release the result with
/// sidereon_rtk_wide_lane_fixed_rinex_solution_free.
///
/// Safety: sp3, base_obs, rover_obs, and config must be live handles/pointers;
/// out_solution must point to storage for a SidereonRtkWideLaneFixedRinexSolution*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_wide_lane_fixed_rinex_rtk_baseline(
    sp3: *const SidereonSp3,
    base_obs: *const SidereonRinexObs,
    rover_obs: *const SidereonRinexObs,
    config: *const SidereonRtkRinexWideLaneFixedConfig,
    out_solution: *mut *mut SidereonRtkWideLaneFixedRinexSolution,
) -> SidereonStatus {
    solve_wide_lane_fixed_rinex_rtk_baseline_impl(
        "sidereon_solve_wide_lane_fixed_rinex_rtk_baseline",
        SourceArg::Sp3(sp3),
        base_obs,
        rover_obs,
        config,
        ptr::null(),
        out_solution,
    )
}

/// `sidereon_solve_wide_lane_fixed_rinex_rtk_baseline` with a choice of the
/// cycle-slip preprocessing and of the wide-lane estimate. NULL options are the
/// defaults, those of the function without options.
///
/// With `SIDEREON_RTK_CYCLE_SLIP_POLICY_SPLIT_ARC` an arc between two slips can
/// have fewer epochs than `options->wide_lane.min_epochs`. The solve is then
/// refused, unless `options->wide_lane.skip_short_fragments` leaves such arcs
/// out.
///
/// Safety: as `sidereon_solve_wide_lane_fixed_rinex_rtk_baseline`; options must
/// be NULL or point to an initialized SidereonRtkRinexWideLaneOptions.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_wide_lane_fixed_rinex_rtk_baseline_with_options(
    sp3: *const SidereonSp3,
    base_obs: *const SidereonRinexObs,
    rover_obs: *const SidereonRinexObs,
    config: *const SidereonRtkRinexWideLaneFixedConfig,
    options: *const SidereonRtkRinexWideLaneOptions,
    out_solution: *mut *mut SidereonRtkWideLaneFixedRinexSolution,
) -> SidereonStatus {
    solve_wide_lane_fixed_rinex_rtk_baseline_impl(
        "sidereon_solve_wide_lane_fixed_rinex_rtk_baseline_with_options",
        SourceArg::Sp3(sp3),
        base_obs,
        rover_obs,
        config,
        options,
        out_solution,
    )
}

pub(crate) unsafe fn solve_wide_lane_fixed_rinex_rtk_baseline_impl(
    fn_name: &str,
    source: SourceArg,
    base_obs: *const SidereonRinexObs,
    rover_obs: *const SidereonRinexObs,
    config: *const SidereonRtkRinexWideLaneFixedConfig,
    options: *const SidereonRtkRinexWideLaneOptions,
    out_solution: *mut *mut SidereonRtkWideLaneFixedRinexSolution,
) -> SidereonStatus {
    engine_error_operation_boundary(fn_name, SidereonStatus::Panic, || {
        let out_solution = c_try!(require_out(out_solution, fn_name, "out_solution"));
        *out_solution = ptr::null_mut();
        let source = c_try!(source.open(fn_name));
        let base_obs = c_try!(require_ref(base_obs, fn_name, "base_obs"));
        let rover_obs = c_try!(require_ref(rover_obs, fn_name, "rover_obs"));
        let config = c_try!(require_ref(config, fn_name, "config"));
        let options = match options.as_ref() {
            Some(options) => *options,
            None => default_rtk_rinex_wide_lane_options(),
        };
        if options.struct_size as usize != std::mem::size_of::<SidereonRtkRinexWideLaneOptions>()
            || options.abi_version != SIDEREON_RTK_RINEX_WIDE_LANE_OPTIONS_ABI_VERSION
        {
            set_last_error(format!(
                "{fn_name}: unsupported options struct_size {} or abi_version {}",
                options.struct_size, options.abi_version
            ));
            return SidereonStatus::InvalidArgument;
        }
        let arc_options = c_try!(rtk_rinex_dual_arc_options_from_c(
            fn_name,
            &config.arc_options
        ));
        let arc = match c_try!(
            source.run(fn_name, |any| build_dual_frequency_rinex_rtk_arc(
                any.observable(),
                &base_obs.inner,
                &rover_obs.inner,
                &arc_options,
            ))
        ) {
            Ok(arc) => arc,
            Err(err) => return map_rtk_rinex_arc_error(fn_name, &err),
        };
        let core_config = c_try!(rtk_rinex_wide_lane_fixed_config_from_c(
            fn_name, config, &options
        ));
        match solve_wide_lane_fixed_rtk_arc(&arc.epochs, &core_config) {
            Ok(RtkWideLaneFixedArcSolution::Static(inner)) => {
                write_boxed_handle(
                    out_solution,
                    SidereonRtkWideLaneFixedRinexSolution { inner },
                );
                SidereonStatus::Ok
            }
            Ok(RtkWideLaneFixedArcSolution::Sequential(_)) => {
                set_last_error(format!("{fn_name}: expected static solution"));
                SidereonStatus::InvalidArgument
            }
            Err(err) => map_rtk_wide_lane_fixed_arc_error(fn_name, &err),
        }
    })
}

unsafe fn rtk_wide_lane_fixed_arc_config_from_c(
    fn_name: &str,
    config: &SidereonRtkWideLaneFixedArcConfig,
) -> Result<RtkWideLaneFixedArcConfig, SidereonStatus> {
    if config.abi_version != SIDEREON_RTK_WIDE_LANE_FIXED_ARC_CONFIG_ABI_VERSION {
        set_last_error(format!(
            "{fn_name}: unsupported SidereonRtkWideLaneFixedArcConfig abi_version {}",
            config.abi_version
        ));
        return Err(SidereonStatus::InvalidArgument);
    }
    let wide_lane = rtk_wide_lane_arc_config_from_c(fn_name, &config.wide_lane)?;
    let ionosphere_free = rtk_ionosphere_free_arc_config_from_c(fn_name, &config.ionosphere_free)?;
    let solve = match config.solve_branch {
        b if b == SidereonRtkWideLaneFixedArcSolveBranch::Static as u32 => {
            RtkWideLaneFixedArcSolveConfig::Static(crate::solve::rtk_static_arc_config_from_c(
                fn_name,
                &config.static_config,
            )?)
        }
        b if b == SidereonRtkWideLaneFixedArcSolveBranch::Sequential as u32 => {
            RtkWideLaneFixedArcSolveConfig::Sequential(crate::solve::rtk_arc_config_from_c(
                fn_name,
                &config.sequential_config,
            )?)
        }
        other => {
            set_last_error(format!(
                "{fn_name}: unknown SidereonRtkWideLaneFixedArcSolveBranch {other}"
            ));
            return Err(SidereonStatus::InvalidArgument);
        }
    };
    Ok(RtkWideLaneFixedArcConfig::new(
        wide_lane,
        ionosphere_free,
        solve,
    ))
}

/// Run the combined wide-lane, ionosphere-free, and final RTK arc pipeline
/// (supporting both `Static` and `Sequential` branches) over caller-built
/// dual-frequency epochs. Delegates to
/// `sidereon_core::rtk_filter::solve_wide_lane_fixed_rtk_arc`.
/// Release with `sidereon_rtk_wide_lane_fixed_arc_solution_free`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_wide_lane_fixed_rtk_arc(
    epochs: *const SidereonRtkDualFrequencyArcEpoch,
    epoch_count: usize,
    config: *const SidereonRtkWideLaneFixedArcConfig,
    out_solution: *mut *mut SidereonRtkWideLaneFixedArcSolution,
) -> SidereonStatus {
    const OP: &str = "sidereon_solve_wide_lane_fixed_rtk_arc";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_solution, OP, "out_solution"));
        *out = ptr::null_mut();
        let config = c_try!(require_ref(config, OP, "config"));
        let core_config = c_try!(rtk_wide_lane_fixed_arc_config_from_c(OP, config));
        let core_epochs = c_try!(rtk_dual_frequency_arc_epochs_from_c(
            OP,
            epochs,
            epoch_count
        ));
        match solve_wide_lane_fixed_rtk_arc(&core_epochs, &core_config) {
            Ok(inner) => {
                write_boxed_handle(out, SidereonRtkWideLaneFixedArcSolution { inner });
                SidereonStatus::Ok
            }
            Err(err) => map_rtk_wide_lane_fixed_arc_error(OP, &err),
        }
    })
}

/// Run the combined wide-lane, ionosphere-free, and final RTK arc pipeline
/// (supporting both `Static` and `Sequential` branches) over V2 dual-frequency
/// epochs (with separate rover satellite positions). Delegates to
/// `sidereon_core::rtk_filter::solve_wide_lane_fixed_rtk_arc`.
/// Release with `sidereon_rtk_wide_lane_fixed_arc_solution_free`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_wide_lane_fixed_rtk_arc_v2(
    epochs: *const SidereonRtkDualFrequencyArcEpochV2,
    epoch_count: usize,
    config: *const SidereonRtkWideLaneFixedArcConfig,
    out_solution: *mut *mut SidereonRtkWideLaneFixedArcSolution,
) -> SidereonStatus {
    const OP: &str = "sidereon_solve_wide_lane_fixed_rtk_arc_v2";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_solution, OP, "out_solution"));
        *out = ptr::null_mut();
        let config = c_try!(require_ref(config, OP, "config"));
        let core_config = c_try!(rtk_wide_lane_fixed_arc_config_from_c(OP, config));
        let core_epochs = c_try!(rtk_dual_frequency_arc_epochs_v2_from_c(
            OP,
            epochs,
            epoch_count
        ));
        match solve_wide_lane_fixed_rtk_arc(&core_epochs, &core_config) {
            Ok(inner) => {
                write_boxed_handle(out, SidereonRtkWideLaneFixedArcSolution { inner });
                SidereonStatus::Ok
            }
            Err(err) => map_rtk_wide_lane_fixed_arc_error(OP, &err),
        }
    })
}

/// Fix Melbourne-Wubbena wide-lane ambiguities over a dual-frequency RTK arc. On
/// success writes a newly owned solution handle to *out_solution. Release it
/// with sidereon_rtk_wide_lane_arc_solution_free. Delegates to
/// sidereon_core::rtk_filter::fix_wide_lane_rtk_arc.
///
/// Safety: epochs points to epoch_count SidereonRtkDualFrequencyArcEpoch (or
/// NULL when 0); config points to a SidereonRtkWideLaneArcConfig; out_solution to
/// a SidereonRtkWideLaneArcSolution*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_fix_wide_lane_rtk_arc(
    epochs: *const SidereonRtkDualFrequencyArcEpoch,
    epoch_count: usize,
    config: *const SidereonRtkWideLaneArcConfig,
    out_solution: *mut *mut SidereonRtkWideLaneArcSolution,
) -> SidereonStatus {
    engine_error_operation_boundary(
        "sidereon_fix_wide_lane_rtk_arc",
        SidereonStatus::Panic,
        || {
            let out_solution = c_try!(require_out(
                out_solution,
                "sidereon_fix_wide_lane_rtk_arc",
                "out_solution"
            ));
            *out_solution = ptr::null_mut();
            let config = c_try!(require_ref(
                config,
                "sidereon_fix_wide_lane_rtk_arc",
                "config"
            ));
            let core_config = c_try!(rtk_wide_lane_arc_config_from_c(
                "sidereon_fix_wide_lane_rtk_arc",
                config
            ));
            let core_epochs = c_try!(rtk_dual_frequency_arc_epochs_from_c(
                "sidereon_fix_wide_lane_rtk_arc",
                epochs,
                epoch_count,
            ));
            match fix_wide_lane_rtk_arc(&core_epochs, &core_config) {
                Ok(inner) => {
                    write_boxed_handle(out_solution, SidereonRtkWideLaneArcSolution { inner });
                    SidereonStatus::Ok
                }
                Err(err) => map_rtk_wide_lane_arc_error("sidereon_fix_wide_lane_rtk_arc", &err),
            }
        },
    )
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_fix_wide_lane_rtk_arc_v2(
    epochs: *const SidereonRtkDualFrequencyArcEpochV2,
    epoch_count: usize,
    config: *const SidereonRtkWideLaneArcConfig,
    out_solution: *mut *mut SidereonRtkWideLaneArcSolution,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_fix_wide_lane_rtk_arc_v2";
    engine_error_operation_boundary(FN_NAME, SidereonStatus::Panic, || {
        let out_solution = c_try!(require_out(out_solution, FN_NAME, "out_solution"));
        *out_solution = ptr::null_mut();
        let config = c_try!(require_ref(config, FN_NAME, "config"));
        let core_config = c_try!(rtk_wide_lane_arc_config_from_c(FN_NAME, config));
        let core_epochs = c_try!(rtk_dual_frequency_arc_epochs_v2_from_c(
            FN_NAME,
            epochs,
            epoch_count,
        ));
        match fix_wide_lane_rtk_arc(&core_epochs, &core_config) {
            Ok(inner) => {
                write_boxed_handle(out_solution, SidereonRtkWideLaneArcSolution { inner });
                SidereonStatus::Ok
            }
            Err(error) => map_rtk_wide_lane_arc_error(FN_NAME, &error),
        }
    })
}

/// Prepare an ionosphere-free single-frequency RTK arc from dual-frequency input
/// and fixed wide-lane cycles. On success writes a newly owned solution handle to
/// *out_solution. Release it with sidereon_rtk_ionosphere_free_arc_solution_free.
/// Delegates to sidereon_core::rtk_filter::prepare_ionosphere_free_rtk_arc.
///
/// Safety: epochs points to epoch_count SidereonRtkDualFrequencyArcEpoch (or
/// NULL when 0); wide_lane_cycles points to wide_lane_cycle_count rows (or NULL
/// when 0); config points to a SidereonRtkIonosphereFreeArcConfig; out_solution
/// to a SidereonRtkIonosphereFreeArcSolution*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_prepare_ionosphere_free_rtk_arc(
    epochs: *const SidereonRtkDualFrequencyArcEpoch,
    epoch_count: usize,
    wide_lane_cycles: *const SidereonRtkWideLaneCycle,
    wide_lane_cycle_count: usize,
    config: *const SidereonRtkIonosphereFreeArcConfig,
    out_solution: *mut *mut SidereonRtkIonosphereFreeArcSolution,
) -> SidereonStatus {
    engine_error_operation_boundary(
        "sidereon_prepare_ionosphere_free_rtk_arc",
        SidereonStatus::Panic,
        || {
            let out_solution = c_try!(require_out(
                out_solution,
                "sidereon_prepare_ionosphere_free_rtk_arc",
                "out_solution"
            ));
            *out_solution = ptr::null_mut();
            let config = c_try!(require_ref(
                config,
                "sidereon_prepare_ionosphere_free_rtk_arc",
                "config"
            ));
            let core_config = c_try!(rtk_ionosphere_free_arc_config_from_c(
                "sidereon_prepare_ionosphere_free_rtk_arc",
                config,
            ));
            let core_epochs = c_try!(rtk_dual_frequency_arc_epochs_from_c(
                "sidereon_prepare_ionosphere_free_rtk_arc",
                epochs,
                epoch_count,
            ));
            let core_cycles = c_try!(rtk_wide_lane_cycles_from_c(
                "sidereon_prepare_ionosphere_free_rtk_arc",
                wide_lane_cycles,
                wide_lane_cycle_count,
            ));
            match prepare_ionosphere_free_rtk_arc(&core_epochs, &core_cycles, &core_config) {
                Ok(inner) => {
                    write_boxed_handle(
                        out_solution,
                        SidereonRtkIonosphereFreeArcSolution { inner },
                    );
                    SidereonStatus::Ok
                }
                Err(err) => map_rtk_ionosphere_free_arc_error(
                    "sidereon_prepare_ionosphere_free_rtk_arc",
                    &err,
                ),
            }
        },
    )
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_prepare_ionosphere_free_rtk_arc_v2(
    epochs: *const SidereonRtkDualFrequencyArcEpochV2,
    epoch_count: usize,
    wide_lane_cycles: *const SidereonRtkWideLaneCycle,
    wide_lane_cycle_count: usize,
    config: *const SidereonRtkIonosphereFreeArcConfig,
    out_solution: *mut *mut SidereonRtkIonosphereFreeArcSolution,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_prepare_ionosphere_free_rtk_arc_v2";
    engine_error_operation_boundary(FN_NAME, SidereonStatus::Panic, || {
        let out_solution = c_try!(require_out(out_solution, FN_NAME, "out_solution"));
        *out_solution = ptr::null_mut();
        let config = c_try!(require_ref(config, FN_NAME, "config"));
        let core_config = c_try!(rtk_ionosphere_free_arc_config_from_c(FN_NAME, config));
        let core_epochs = c_try!(rtk_dual_frequency_arc_epochs_v2_from_c(
            FN_NAME,
            epochs,
            epoch_count,
        ));
        let core_cycles = c_try!(rtk_wide_lane_cycles_from_c(
            FN_NAME,
            wide_lane_cycles,
            wide_lane_cycle_count,
        ));
        match prepare_ionosphere_free_rtk_arc(&core_epochs, &core_cycles, &core_config) {
            Ok(inner) => {
                write_boxed_handle(out_solution, SidereonRtkIonosphereFreeArcSolution { inner });
                SidereonStatus::Ok
            }
            Err(error) => map_rtk_ionosphere_free_arc_error(FN_NAME, &error),
        }
    })
}

fn rtk_fixed_metadata(solution: &ValidatedFixedBaselineSolution) -> SidereonRtkFixedMetadata {
    rtk_fixed_metadata_from_solution(
        &solution.fixed_solution,
        &solution.float_solution.geometry_quality,
    )
}

fn rtk_ambiguities_to_c(values: &[(String, f64)]) -> Vec<SidereonRtkAmbiguity> {
    values
        .iter()
        .map(|(id, value_m)| SidereonRtkAmbiguity {
            id: rtk_id_token(id),
            value_m: *value_m,
        })
        .collect()
}

fn rtk_fixed_ambiguities_to_c(
    fn_name: &str,
    solution: &ValidatedFixedBaselineSolution,
) -> Result<Vec<SidereonRtkFixedAmbiguity>, SidereonStatus> {
    let meters = solution
        .fixed_solution
        .fixed_ambiguities_m
        .iter()
        .map(|(id, value_m)| (id.as_str(), *value_m))
        .collect::<BTreeMap<_, _>>();
    rtk_fixed_ambiguity_rows_to_c(
        fn_name,
        &solution.fixed_solution.fixed_ambiguities_cycles,
        &meters,
    )
}

fn geocentric_enu(base_ecef_m: [f64; 3], baseline_ecef_m: [f64; 3]) -> [f64; 3] {
    let (north, east, up) = geocentric_neu_basis(base_ecef_m);
    [
        dot3(baseline_ecef_m, east),
        dot3(baseline_ecef_m, north),
        dot3(baseline_ecef_m, up),
    ]
}

pub(crate) fn default_rtk_measurement_model() -> SidereonRtkMeasurementModel {
    SidereonRtkMeasurementModel {
        code_sigma_m: RTK_CODE_SIGMA_M,
        phase_sigma_m: RTK_PHASE_SIGMA_M,
        sagnac: RTK_SAGNAC,
        stochastic: SidereonRtkStochasticModel::Simple as u32,
        elevation_weighting: false,
    }
}

pub(crate) fn default_rtk_float_options() -> SidereonRtkFloatOptions {
    SidereonRtkFloatOptions {
        position_tol_m: RTK_POSITION_TOL_M,
        ambiguity_tol_m: RTK_AMBIGUITY_TOL_M,
        max_iterations: RTK_MAX_ITERATIONS,
    }
}

pub(crate) fn default_rtk_fixed_options() -> SidereonRtkFixedOptions {
    SidereonRtkFixedOptions {
        position_tol_m: RTK_POSITION_TOL_M,
        ambiguity_tol_m: RTK_AMBIGUITY_TOL_M,
        max_iterations: RTK_MAX_ITERATIONS,
        ratio_threshold: RTK_RATIO_THRESHOLD,
        partial_ambiguity_resolution: false,
        partial_min_ambiguities: RTK_PARTIAL_MIN_AMBIGUITIES,
    }
}

pub(crate) fn default_rtk_residual_options() -> SidereonRtkResidualValidationOptions {
    let defaults = ResidualValidationOpts::default();
    SidereonRtkResidualValidationOptions {
        threshold_sigma_enabled: defaults.threshold_sigma.is_some(),
        threshold_sigma: defaults.threshold_sigma.unwrap_or(0.0),
        max_exclusions: defaults.max_exclusions,
    }
}

fn default_rtk_rinex_arc_options() -> SidereonRtkRinexArcOptions {
    let defaults = RtkRinexArcOptions::gps_l1_c();
    SidereonRtkRinexArcOptions {
        signal_pairs: ptr::null(),
        signal_pair_count: 0,
        has_max_epochs: defaults.max_epochs.is_some(),
        max_epochs: defaults.max_epochs.unwrap_or(0),
        min_common_satellites: defaults.min_common_satellites,
        include_prediction_time: defaults.include_prediction_time,
    }
}

fn default_rtk_rinex_dual_arc_options() -> SidereonRtkRinexDualArcOptions {
    let defaults = RtkRinexDualArcOptions::gps_l1_l2_cw();
    SidereonRtkRinexDualArcOptions {
        signal_pairs: ptr::null(),
        signal_pair_count: 0,
        has_max_epochs: defaults.max_epochs.is_some(),
        max_epochs: defaults.max_epochs.unwrap_or(0),
        min_common_satellites: defaults.min_common_satellites,
        include_prediction_time: defaults.include_prediction_time,
    }
}

pub(crate) fn default_rtk_arc_update_options_value() -> SidereonRtkArcUpdateOptions {
    let defaults = UpdateOpts::default();
    SidereonRtkArcUpdateOptions {
        hold_sigma_m: defaults.hold_sigma_m,
        position_tol_m: defaults.position_tol_m,
        ambiguity_tol_m: defaults.ambiguity_tol_m,
        max_iterations: defaults.max_iterations,
        process_noise_baseline_sigma_m: defaults.process_noise_baseline_sigma_m,
        dynamics_velocity_propagated: defaults.dynamics_model == DynamicsModel::VelocityPropagated,
        float_only_systems: ptr::null(),
        float_only_system_count: 0,
        report_residuals: defaults.report_residuals,
        has_ar_arming_sigma_m: defaults.ar_arming_sigma_m.is_some(),
        ar_arming_sigma_m: defaults.ar_arming_sigma_m.unwrap_or(0.0),
        ratio_threshold: defaults.search.ratio_threshold,
        receiver_antenna: ptr::null(),
    }
}

fn rtk_cycle_slip_policy_to_c(policy: CycleSlipPolicy) -> u32 {
    match policy {
        CycleSlipPolicy::Error => SidereonRtkCycleSlipPolicy::Error as u32,
        CycleSlipPolicy::DropSatellite => SidereonRtkCycleSlipPolicy::DropSatellite as u32,
        CycleSlipPolicy::SplitArc => SidereonRtkCycleSlipPolicy::SplitArc as u32,
    }
}

pub(crate) fn default_rtk_arc_preprocessing() -> SidereonRtkArcPreprocessing {
    let defaults = RtkArcPreprocessing::default();
    SidereonRtkArcPreprocessing {
        has_cycle_slip: defaults.cycle_slip.is_some(),
        cycle_slip: rtk_cycle_slip_policy_to_c(defaults.cycle_slip.unwrap_or_default()),
        has_hatch_window_cap: defaults.hatch_window_cap.is_some(),
        hatch_window_cap: defaults.hatch_window_cap.unwrap_or(0),
        has_elevation_mask_deg: defaults.elevation_mask_deg.is_some(),
        elevation_mask_deg: defaults.elevation_mask_deg.unwrap_or(0.0),
    }
}

pub(crate) fn default_rtk_wide_lane_options() -> SidereonRtkWideLaneOptions {
    let defaults = WideLaneOptions::default();
    SidereonRtkWideLaneOptions {
        min_epochs: defaults.min_epochs,
        tolerance_cycles: defaults.tolerance_cycles,
        skip_short_fragments: defaults.skip_short_fragments,
    }
}

pub(crate) fn default_rtk_dual_cycle_slip_config() -> SidereonRtkDualCycleSlipConfig {
    let defaults = RtkDualCycleSlipConfig::default();
    SidereonRtkDualCycleSlipConfig {
        policy: rtk_cycle_slip_policy_to_c(defaults.policy),
        options: SidereonCycleSlipOptions {
            gf_threshold_m: defaults.options.gf_threshold_m,
            mw_threshold_cycles: defaults.options.mw_threshold_cycles,
            min_arc_gap_s: defaults.options.min_arc_gap_s,
        },
    }
}

fn default_rtk_rinex_wide_lane_options() -> SidereonRtkRinexWideLaneOptions {
    SidereonRtkRinexWideLaneOptions {
        struct_size: std::mem::size_of::<SidereonRtkRinexWideLaneOptions>() as u32,
        abi_version: SIDEREON_RTK_RINEX_WIDE_LANE_OPTIONS_ABI_VERSION,
        has_cycle_slip: true,
        cycle_slip: default_rtk_dual_cycle_slip_config(),
        wide_lane: default_rtk_wide_lane_options(),
    }
}

pub(crate) fn default_rtk_wide_lane_arc_config() -> SidereonRtkWideLaneArcConfig {
    SidereonRtkWideLaneArcConfig {
        base_m: [0.0; 3],
        reference_mode: SidereonRtkArcReferenceMode::Auto as u32,
        reference_satellite: ptr::null(),
        reference_per_system: ptr::null(),
        reference_per_system_count: 0,
        options: default_rtk_wide_lane_options(),
        has_cycle_slip: true,
        cycle_slip: default_rtk_dual_cycle_slip_config(),
    }
}

pub(crate) fn default_rtk_ionosphere_free_arc_config() -> SidereonRtkIonosphereFreeArcConfig {
    SidereonRtkIonosphereFreeArcConfig {
        base_m: [0.0; 3],
        initial_baseline_m: [0.0; 3],
        reference_mode: SidereonRtkArcReferenceMode::Auto as u32,
        reference_satellite: ptr::null(),
        reference_per_system: ptr::null(),
        reference_per_system_count: 0,
        apply_troposphere: RTK_APPLY_TROPOSPHERE,
    }
}

pub(crate) fn default_rtk_arc_config() -> SidereonRtkArcConfig {
    SidereonRtkArcConfig {
        base_m: [0.0; 3],
        reference_mode: SidereonRtkArcReferenceMode::Auto as u32,
        reference_satellite: ptr::null(),
        reference_per_system: ptr::null(),
        reference_per_system_count: 0,
        model: default_rtk_measurement_model(),
        baseline_prior_sigma_m: 30.0,
        ambiguity_prior_sigma_m: 30.0,
        initial_baseline_m: [0.0; 3],
        wavelengths_m: ptr::null(),
        wavelength_count: 0,
        offsets_m: ptr::null(),
        offset_count: 0,
        update_options: default_rtk_arc_update_options_value(),
        preprocessing: default_rtk_arc_preprocessing(),
    }
}

pub(crate) fn default_rtk_static_arc_config() -> SidereonRtkStaticArcConfig {
    SidereonRtkStaticArcConfig {
        arc: default_rtk_arc_config(),
        float_options: default_rtk_float_options(),
        fixed_options: default_rtk_fixed_options(),
        residual_options: default_rtk_residual_options(),
    }
}

fn default_rtk_rinex_static_baseline_config() -> SidereonRtkRinexStaticBaselineConfig {
    SidereonRtkRinexStaticBaselineConfig {
        base_m: [0.0; 3],
        arc_options: default_rtk_rinex_arc_options(),
        reference_mode: SidereonRtkArcReferenceMode::Auto as u32,
        reference_satellite: ptr::null(),
        reference_per_system: ptr::null(),
        reference_per_system_count: 0,
        model: default_rtk_measurement_model(),
        baseline_prior_sigma_m: 30.0,
        ambiguity_prior_sigma_m: 30.0,
        initial_baseline_m: [0.0; 3],
        update_options: default_rtk_arc_update_options_value(),
        preprocessing: default_rtk_arc_preprocessing(),
        float_options: default_rtk_float_options(),
        fixed_options: default_rtk_fixed_options(),
        residual_options: default_rtk_residual_options(),
    }
}

fn default_rtk_rinex_wide_lane_fixed_config() -> SidereonRtkRinexWideLaneFixedConfig {
    SidereonRtkRinexWideLaneFixedConfig {
        base_m: [0.0; 3],
        arc_options: default_rtk_rinex_dual_arc_options(),
        reference_mode: SidereonRtkArcReferenceMode::Auto as u32,
        reference_satellite: ptr::null(),
        reference_per_system: ptr::null(),
        reference_per_system_count: 0,
        model: default_rtk_measurement_model(),
        baseline_prior_sigma_m: 30.0,
        ambiguity_prior_sigma_m: 30.0,
        initial_baseline_m: [0.0; 3],
        update_options: default_rtk_arc_update_options_value(),
        float_options: default_rtk_float_options(),
        fixed_options: default_rtk_fixed_options(),
        residual_options: default_rtk_residual_options(),
        apply_troposphere: RTK_APPLY_TROPOSPHERE,
    }
}

fn default_static_reference_station_rinex_config() -> SidereonStaticReferenceStationRinexConfig {
    SidereonStaticReferenceStationRinexConfig {
        reference_position_m: [0.0; 3],
        enable_code_dgnss: true,
        enable_carrier_rtk: true,
        with_geodetic: DEFAULT_WITH_GEODETIC,
        carrier: default_rtk_rinex_static_baseline_config(),
    }
}

fn rtk_float_options_from_c(options: &SidereonRtkFloatOptions) -> FloatSolveOpts {
    FloatSolveOpts {
        position_tol_m: options.position_tol_m,
        ambiguity_tol_m: options.ambiguity_tol_m,
        max_iterations: options.max_iterations,
    }
}

fn rtk_fixed_options_from_c(options: &SidereonRtkFixedOptions) -> FixedSolveOpts {
    FixedSolveOpts {
        position_tol_m: options.position_tol_m,
        ambiguity_tol_m: options.ambiguity_tol_m,
        max_iterations: options.max_iterations,
        ratio_threshold: options.ratio_threshold,
        partial_ambiguity_resolution: options.partial_ambiguity_resolution,
        partial_min_ambiguities: options.partial_min_ambiguities,
    }
}

pub(crate) fn reject_unused_partial_ambiguities(
    fn_name: &str,
    options: &SidereonRtkFixedOptions,
) -> Result<(), SidereonStatus> {
    reject_unused(
        fn_name,
        "fixed_options.partial_ambiguity_resolution",
        &[(
            "fixed_options.partial_min_ambiguities",
            !options.partial_ambiguity_resolution
                && is_stated(options.partial_min_ambiguities, RTK_PARTIAL_MIN_AMBIGUITIES),
        )],
    )
}

fn rtk_residual_options_from_c(
    options: &SidereonRtkResidualValidationOptions,
) -> ResidualValidationOpts {
    ResidualValidationOpts {
        threshold_sigma: options
            .threshold_sigma_enabled
            .then_some(options.threshold_sigma),
        max_exclusions: options.max_exclusions,
    }
}

fn rtk_validated_fixed_options_from_c(
    config: &SidereonRtkRinexStaticBaselineConfig,
) -> ValidatedFixedSolveOpts {
    ValidatedFixedSolveOpts {
        float: rtk_float_options_from_c(&config.float_options),
        fixed: rtk_fixed_options_from_c(&config.fixed_options),
        residual: rtk_residual_options_from_c(&config.residual_options),
    }
}

fn rtk_validated_fixed_options_from_wide_lane_c(
    config: &SidereonRtkRinexWideLaneFixedConfig,
) -> ValidatedFixedSolveOpts {
    ValidatedFixedSolveOpts {
        float: rtk_float_options_from_c(&config.float_options),
        fixed: rtk_fixed_options_from_c(&config.fixed_options),
        residual: rtk_residual_options_from_c(&config.residual_options),
    }
}

unsafe fn rtk_rinex_arc_options_from_c(
    fn_name: &str,
    options: &SidereonRtkRinexArcOptions,
) -> Result<RtkRinexArcOptions, SidereonStatus> {
    let pairs = crate::optional_list(
        options.signal_pairs,
        options.signal_pair_count,
        fn_name,
        "arc_options.signal_pairs",
    )?;
    let mut out = if let Some(raw) = pairs {
        let mut pairs = Vec::with_capacity(raw.len());
        for (idx, pair) in raw.iter().enumerate() {
            pairs.push(RtkRinexSignalPair {
                system: gnss_system_from_c_code(
                    fn_name,
                    &format!("arc_options.signal_pairs[{idx}].system"),
                    pair.system,
                )?,
                code_observable: fixed_c_token_to_string(
                    fn_name,
                    &format!("arc_options.signal_pairs[{idx}].code_observable"),
                    &pair.code_observable,
                )?,
                phase_observable: fixed_c_token_to_string(
                    fn_name,
                    &format!("arc_options.signal_pairs[{idx}].phase_observable"),
                    &pair.phase_observable,
                )?,
            });
        }
        RtkRinexArcOptions::new(
            pairs,
            None,
            options.min_common_satellites,
            options.include_prediction_time,
        )
    } else {
        RtkRinexArcOptions::gps_l1_c()
    };
    out.max_epochs = options.has_max_epochs.then_some(options.max_epochs);
    out.min_common_satellites = options.min_common_satellites;
    out.include_prediction_time = options.include_prediction_time;
    Ok(out)
}

unsafe fn rtk_rinex_dual_arc_options_from_c(
    fn_name: &str,
    options: &SidereonRtkRinexDualArcOptions,
) -> Result<RtkRinexDualArcOptions, SidereonStatus> {
    let pairs = crate::optional_list(
        options.signal_pairs,
        options.signal_pair_count,
        fn_name,
        "arc_options.signal_pairs",
    )?;
    let mut out = if let Some(raw) = pairs {
        let mut pairs = Vec::with_capacity(raw.len());
        for (idx, pair) in raw.iter().enumerate() {
            pairs.push(RtkRinexDualSignalPair {
                system: gnss_system_from_c_code(
                    fn_name,
                    &format!("arc_options.signal_pairs[{idx}].system"),
                    pair.system,
                )?,
                code1_observable: fixed_c_token_to_string(
                    fn_name,
                    &format!("arc_options.signal_pairs[{idx}].code1_observable"),
                    &pair.code1_observable,
                )?,
                phase1_observable: fixed_c_token_to_string(
                    fn_name,
                    &format!("arc_options.signal_pairs[{idx}].phase1_observable"),
                    &pair.phase1_observable,
                )?,
                code2_observable: fixed_c_token_to_string(
                    fn_name,
                    &format!("arc_options.signal_pairs[{idx}].code2_observable"),
                    &pair.code2_observable,
                )?,
                phase2_observable: fixed_c_token_to_string(
                    fn_name,
                    &format!("arc_options.signal_pairs[{idx}].phase2_observable"),
                    &pair.phase2_observable,
                )?,
            });
        }
        RtkRinexDualArcOptions::new(
            pairs,
            None,
            options.min_common_satellites,
            options.include_prediction_time,
        )
    } else {
        RtkRinexDualArcOptions::gps_l1_l2_cw()
    };
    out.max_epochs = options.has_max_epochs.then_some(options.max_epochs);
    out.min_common_satellites = options.min_common_satellites;
    out.include_prediction_time = options.include_prediction_time;
    Ok(out)
}

unsafe fn rtk_rinex_static_config_from_c(
    fn_name: &str,
    config: &SidereonRtkRinexStaticBaselineConfig,
    wavelengths_m: BTreeMap<String, f64>,
    offsets_m: BTreeMap<String, f64>,
) -> Result<RtkStaticArcConfig, SidereonStatus> {
    reject_filter_options_in_static_rtk(
        fn_name,
        config.baseline_prior_sigma_m,
        config.ambiguity_prior_sigma_m,
        &config.update_options,
    )?;
    reject_unused_partial_ambiguities(fn_name, &config.fixed_options)?;
    let arc = RtkArcConfig::new(
        config.base_m,
        rtk_reference_selection_from_c(
            fn_name,
            config.reference_mode,
            config.reference_satellite,
            config.reference_per_system,
            config.reference_per_system_count,
        )?,
        rtk_model_from_c(fn_name, &config.model)?,
        config.baseline_prior_sigma_m,
        config.ambiguity_prior_sigma_m,
        config.initial_baseline_m,
        wavelengths_m,
        offsets_m,
        rtk_arc_update_opts_from_c(fn_name, &config.update_options)?,
        rtk_arc_preprocessing_from_c(fn_name, &config.preprocessing)?,
    );
    Ok(RtkStaticArcConfig::new(
        arc,
        rtk_validated_fixed_options_from_c(config),
    ))
}

unsafe fn static_reference_carrier_options_from_c(
    fn_name: &str,
    config: &SidereonStaticReferenceStationRinexConfig,
) -> Result<StaticReferenceCarrierRinexOptions, SidereonStatus> {
    let mut carrier = config.carrier;
    carrier.base_m = config.reference_position_m;
    Ok(StaticReferenceCarrierRinexOptions::new(
        rtk_rinex_arc_options_from_c(fn_name, &carrier.arc_options)?,
        rtk_rinex_static_config_from_c(fn_name, &carrier, BTreeMap::new(), BTreeMap::new())?,
    ))
}

unsafe fn rtk_rinex_wide_lane_static_config_from_c(
    fn_name: &str,
    config: &SidereonRtkRinexWideLaneFixedConfig,
    reference: BaselineReferenceSelection,
) -> Result<RtkStaticArcConfig, SidereonStatus> {
    reject_filter_options_in_static_rtk(
        fn_name,
        config.baseline_prior_sigma_m,
        config.ambiguity_prior_sigma_m,
        &config.update_options,
    )?;
    reject_unused_partial_ambiguities(fn_name, &config.fixed_options)?;
    // The wide-lane stage has searched the arcs for cycle slips by the policy the
    // caller chose. Its ambiguities carry the wavelengths and offsets of this solve.
    let preprocessing = RtkArcPreprocessing {
        cycle_slip: None,
        ..RtkArcPreprocessing::default()
    };
    let arc = RtkArcConfig::new(
        config.base_m,
        reference,
        rtk_model_from_c(fn_name, &config.model)?,
        config.baseline_prior_sigma_m,
        config.ambiguity_prior_sigma_m,
        config.initial_baseline_m,
        BTreeMap::new(),
        BTreeMap::new(),
        rtk_arc_update_opts_from_c(fn_name, &config.update_options)?,
        preprocessing,
    );
    Ok(RtkStaticArcConfig::new(
        arc,
        rtk_validated_fixed_options_from_wide_lane_c(config),
    ))
}

unsafe fn rtk_rinex_wide_lane_fixed_config_from_c(
    fn_name: &str,
    config: &SidereonRtkRinexWideLaneFixedConfig,
    options: &SidereonRtkRinexWideLaneOptions,
) -> Result<RtkWideLaneFixedArcConfig, SidereonStatus> {
    let reference = rtk_reference_selection_from_c(
        fn_name,
        config.reference_mode,
        config.reference_satellite,
        config.reference_per_system,
        config.reference_per_system_count,
    )?;
    let mut wide_lane_options = WideLaneOptions::new(
        options.wide_lane.min_epochs,
        options.wide_lane.tolerance_cycles,
    );
    wide_lane_options.skip_short_fragments = options.wide_lane.skip_short_fragments;
    let cycle_slip = options
        .has_cycle_slip
        .then(|| rtk_dual_cycle_slip_config_from_c(fn_name, &options.cycle_slip))
        .transpose()?;
    let wide_lane = RtkWideLaneArcConfig::new(
        config.base_m,
        reference.clone(),
        wide_lane_options,
        cycle_slip,
    );
    let ionosphere_free = RtkIonosphereFreeArcConfig::new(
        config.base_m,
        config.initial_baseline_m,
        reference.clone(),
        config.apply_troposphere,
    );
    let solve = RtkWideLaneFixedArcSolveConfig::Static(rtk_rinex_wide_lane_static_config_from_c(
        fn_name, config, reference,
    )?);
    Ok(RtkWideLaneFixedArcConfig::new(
        wide_lane,
        ionosphere_free,
        solve,
    ))
}

unsafe fn rtk_dual_frequency_arc_epochs_from_c(
    fn_name: &str,
    epochs: *const SidereonRtkDualFrequencyArcEpoch,
    epoch_count: usize,
) -> Result<Vec<RtkDualFrequencyArcEpoch>, SidereonStatus> {
    let raw_epochs = require_slice(epochs, epoch_count, fn_name, "epochs")?;
    validate_element_count::<RtkDualFrequencyArcEpoch>(fn_name, "epoch_count", raw_epochs.len())?;
    let mut out = Vec::with_capacity(raw_epochs.len());
    for (idx, epoch) in raw_epochs.iter().enumerate() {
        let observations = rtk_dual_frequency_satellite_observations_from_c(
            fn_name,
            epoch.observations,
            epoch.observation_count,
            &format!("epochs[{idx}].observations"),
        )?;
        let satellite_positions_m = rtk_arc_positions_from_c(
            fn_name,
            epoch.satellite_positions,
            epoch.satellite_position_count,
            &format!("epochs[{idx}].satellite_positions"),
        )?;
        let base_satellite_positions_m = rtk_receiver_positions_from_c(
            fn_name,
            epoch.base_satellite_positions,
            epoch.base_satellite_position_count,
            &format!("epochs[{idx}].base_satellite_positions"),
        )?;
        let rover_satellite_positions_m = rtk_receiver_positions_from_c(
            fn_name,
            epoch.rover_satellite_positions,
            epoch.rover_satellite_position_count,
            &format!("epochs[{idx}].rover_satellite_positions"),
        )?;
        out.push(RtkDualFrequencyArcEpoch {
            jd_whole: epoch.jd_whole,
            jd_fraction: epoch.jd_fraction,
            epoch_sort_key: optional_bounded_c_string(
                fn_name,
                &format!("epochs[{idx}].epoch_sort_key"),
                epoch.epoch_sort_key,
                MAX_RTK_ID_BYTES,
            )?,
            gap_time_s: epoch.has_gap_time_s.then_some(epoch.gap_time_s),
            gap_epoch: None,
            observations,
            satellite_positions_m,
            base_satellite_positions_m,
            rover_satellite_positions_m,
            velocity_mps: epoch.has_velocity_mps.then_some(epoch.velocity_mps),
            prediction_time_s: epoch.has_prediction_time.then_some(epoch.prediction_time_s),
            prediction_epoch: None,
        });
    }
    Ok(out)
}

unsafe fn rtk_dual_frequency_arc_epochs_v2_from_c(
    fn_name: &str,
    epochs: *const SidereonRtkDualFrequencyArcEpochV2,
    epoch_count: usize,
) -> Result<Vec<RtkDualFrequencyArcEpoch>, SidereonStatus> {
    let raw_epochs = require_slice(epochs, epoch_count, fn_name, "epochs")?;
    validate_element_count::<SidereonRtkDualFrequencyArcEpochV2>(
        fn_name,
        "epoch_count",
        raw_epochs.len(),
    )?;
    let mut converted = Vec::with_capacity(raw_epochs.len());
    for (index, epoch) in raw_epochs.iter().enumerate() {
        let mut core_epoch = rtk_dual_frequency_arc_epochs_from_c(fn_name, &epoch.legacy, 1)?
            .pop()
            .ok_or_else(|| {
                set_last_error(format!("{fn_name}: missing converted epoch {index}"));
                SidereonStatus::InvalidArgument
            })?;
        core_epoch.gap_epoch = if epoch.has_gap_epoch {
            Some(
                require_ref(
                    epoch.gap_epoch,
                    fn_name,
                    &format!("epochs[{index}].gap_epoch"),
                )?
                .inner,
            )
        } else {
            None
        };
        core_epoch.prediction_epoch = if epoch.has_prediction_epoch {
            Some(
                require_ref(
                    epoch.prediction_epoch,
                    fn_name,
                    &format!("epochs[{index}].prediction_epoch"),
                )?
                .inner,
            )
        } else {
            None
        };
        converted.push(core_epoch);
    }
    Ok(converted)
}

unsafe fn rtk_wide_lane_arc_config_from_c(
    fn_name: &str,
    config: &SidereonRtkWideLaneArcConfig,
) -> Result<RtkWideLaneArcConfig, SidereonStatus> {
    let reference = rtk_reference_selection_from_c(
        fn_name,
        config.reference_mode,
        config.reference_satellite,
        config.reference_per_system,
        config.reference_per_system_count,
    )?;
    let mut options =
        WideLaneOptions::new(config.options.min_epochs, config.options.tolerance_cycles);
    options.skip_short_fragments = config.options.skip_short_fragments;
    let cycle_slip = if config.has_cycle_slip {
        Some(rtk_dual_cycle_slip_config_from_c(
            fn_name,
            &config.cycle_slip,
        )?)
    } else {
        None
    };
    Ok(RtkWideLaneArcConfig::new(
        config.base_m,
        reference,
        options,
        cycle_slip,
    ))
}

unsafe fn rtk_ionosphere_free_arc_config_from_c(
    fn_name: &str,
    config: &SidereonRtkIonosphereFreeArcConfig,
) -> Result<RtkIonosphereFreeArcConfig, SidereonStatus> {
    let reference = rtk_reference_selection_from_c(
        fn_name,
        config.reference_mode,
        config.reference_satellite,
        config.reference_per_system,
        config.reference_per_system_count,
    )?;
    Ok(RtkIonosphereFreeArcConfig::new(
        config.base_m,
        config.initial_baseline_m,
        reference,
        config.apply_troposphere,
    ))
}

unsafe fn rtk_wide_lane_cycles_from_c(
    fn_name: &str,
    cycles: *const SidereonRtkWideLaneCycle,
    cycle_count: usize,
) -> Result<BTreeMap<String, i64>, SidereonStatus> {
    let raw = require_slice(cycles, cycle_count, fn_name, "wide_lane_cycles")?;
    validate_element_count::<SidereonRtkWideLaneCycle>(fn_name, "wide_lane_cycles", raw.len())?;
    let mut out = BTreeMap::new();
    for (idx, row) in raw.iter().enumerate() {
        let id = rtk_id_from_token(fn_name, &format!("wide_lane_cycles[{idx}].id"), &row.id)?;
        insert_unique_string_key(fn_name, "wide_lane_cycles", idx, &mut out, id, row.cycles)?;
    }
    Ok(out)
}

fn rtk_map_values_to_c(values: &BTreeMap<String, f64>) -> Vec<SidereonRtkMapValue> {
    values
        .iter()
        .map(|(id, value)| SidereonRtkMapValue {
            id: rtk_id_token(id),
            value: *value,
        })
        .collect()
}

fn rtk_wide_lane_cycles_to_c(values: &BTreeMap<String, i64>) -> Vec<SidereonRtkWideLaneCycle> {
    values
        .iter()
        .map(|(id, cycles)| SidereonRtkWideLaneCycle {
            id: rtk_id_token(id),
            cycles: *cycles,
        })
        .collect()
}

fn rtk_ambiguity_satellites_to_c(
    values: &BTreeMap<String, String>,
) -> Vec<SidereonRtkAmbiguitySatelliteOut> {
    values
        .iter()
        .map(|(id, sat_id)| SidereonRtkAmbiguitySatelliteOut {
            id: rtk_id_token(id),
            sat_id: satellite_token_from_text(sat_id),
        })
        .collect()
}

fn static_reference_mode_to_c(
    mode: StaticReferenceStationMode,
) -> SidereonStaticReferenceStationMode {
    match mode {
        StaticReferenceStationMode::CodeDgnss => SidereonStaticReferenceStationMode::CodeDgnss,
        StaticReferenceStationMode::CarrierFloat => {
            SidereonStaticReferenceStationMode::CarrierFloat
        }
        StaticReferenceStationMode::CarrierFixed => {
            SidereonStaticReferenceStationMode::CarrierFixed
        }
    }
}

fn static_reference_fix_status_to_c(
    status: StaticReferenceFixStatus,
) -> SidereonStaticReferenceFixStatus {
    match status {
        StaticReferenceFixStatus::CodeDgnss => SidereonStaticReferenceFixStatus::CodeDgnss,
        StaticReferenceFixStatus::CarrierFloat => SidereonStaticReferenceFixStatus::CarrierFloat,
        StaticReferenceFixStatus::CarrierFixed => SidereonStaticReferenceFixStatus::CarrierFixed,
    }
}

fn static_reference_mode_status_to_c(
    status: StaticReferenceModeStatus,
) -> SidereonStaticReferenceModeStatus {
    match status {
        StaticReferenceModeStatus::Solved => SidereonStaticReferenceModeStatus::Solved,
        StaticReferenceModeStatus::Failed => SidereonStaticReferenceModeStatus::Failed,
    }
}

fn empty_static_reference_metadata() -> SidereonStaticReferenceStationMetadata {
    SidereonStaticReferenceStationMetadata {
        mode: SidereonStaticReferenceStationMode::CodeDgnss as u32,
        fix_status: SidereonStaticReferenceFixStatus::CodeDgnss as u32,
        has_geodetic: false,
        geodetic: empty_geodetic(),
        baseline_m: 0.0,
        has_code_solution: false,
        has_carrier_solution: false,
        diagnostic_count: 0,
        mode_report_count: 0,
        carrier_integer_status: SidereonRtkIntegerStatus::NotFixed,
        has_carrier_integer_ratio: false,
        carrier_integer_ratio: f64::NAN,
        code_diagnostic_count: 0,
        carrier_diagnostic_count: 0,
    }
}

fn static_reference_metadata(
    solution: &StaticReferenceStationSolution,
) -> SidereonStaticReferenceStationMetadata {
    let carrier = solution.carrier_solution.as_ref();
    SidereonStaticReferenceStationMetadata {
        mode: static_reference_mode_to_c(solution.mode) as u32,
        fix_status: static_reference_fix_status_to_c(solution.fix_status) as u32,
        has_geodetic: solution.geodetic.is_some(),
        geodetic: solution
            .geodetic
            .as_ref()
            .map(geodetic_to_c)
            .unwrap_or_else(empty_geodetic),
        baseline_m: solution.baseline_m,
        has_code_solution: solution.code_solution.is_some(),
        has_carrier_solution: carrier.is_some(),
        diagnostic_count: solution.diagnostics.len(),
        mode_report_count: solution.mode_reports.len(),
        carrier_integer_status: carrier
            .map(|inner| rtk_integer_status_to_c(inner.integer_status))
            .unwrap_or(SidereonRtkIntegerStatus::NotFixed),
        has_carrier_integer_ratio: carrier.and_then(|inner| inner.integer_ratio).is_some(),
        carrier_integer_ratio: none_to_nan(carrier.and_then(|inner| inner.integer_ratio)),
        code_diagnostic_count: solution
            .code_solution
            .as_ref()
            .map_or(0, |inner| inner.diagnostics.len()),
        carrier_diagnostic_count: carrier.map_or(0, |inner| inner.diagnostics.len()),
    }
}

fn static_reference_diagnostic_to_c(
    diagnostic: &StaticReferenceEpochDiagnostic,
) -> SidereonStaticReferenceEpochDiagnostic {
    SidereonStaticReferenceEpochDiagnostic {
        mode: static_reference_mode_to_c(diagnostic.mode) as u32,
        epoch_index: diagnostic.epoch_index,
        used_satellite_count: diagnostic.used_satellites.len(),
        rejected_satellite_count: diagnostic.rejected_satellite_count,
        has_code_residual_rms_m: diagnostic.code_residual_rms_m.is_some(),
        code_residual_rms_m: none_to_nan(diagnostic.code_residual_rms_m),
        has_phase_residual_rms_m: diagnostic.phase_residual_rms_m.is_some(),
        phase_residual_rms_m: none_to_nan(diagnostic.phase_residual_rms_m),
        has_residual_rms_m: diagnostic.residual_rms_m.is_some(),
        residual_rms_m: none_to_nan(diagnostic.residual_rms_m),
    }
}

fn static_reference_mode_report_to_c(
    report: &StaticReferenceModeReport,
) -> SidereonStaticReferenceModeReport {
    SidereonStaticReferenceModeReport {
        mode: static_reference_mode_to_c(report.mode) as u32,
        status: static_reference_mode_status_to_c(report.status) as u32,
        used_epochs: report.used_epochs,
        skipped_epochs: report.skipped_epochs,
        used_measurements: report.used_measurements,
        has_error: report.error.is_some(),
    }
}

fn map_static_reference_error(fn_name: &str, err: &StaticReferenceStationError) -> SidereonStatus {
    set_last_error(format!("{fn_name}: {err}"));
    crate::engine_error::record_engine_error(
        crate::engine_error::SidereonEngineErrorFamily::StaticReference,
        fn_name,
        crate::engine_error::static_reference_station_error_value(err),
    );
    match err {
        StaticReferenceStationError::InvalidInput { .. }
        | StaticReferenceStationError::NoEnabledModes => SidereonStatus::InvalidArgument,
        // The coverage of UT1 is the reason where it is that of every mode.
        StaticReferenceStationError::AllModesFailed { mode_reports }
            if !mode_reports.is_empty()
                && mode_reports
                    .iter()
                    .all(|report| report.error.as_ref().is_some_and(|e| ut1_refusal(e))) =>
        {
            SidereonStatus::Ut1OutsideCoverage
        }
        StaticReferenceStationError::AllModesFailed { .. } => SidereonStatus::Solve,
    }
}

fn map_rtk_wide_lane_arc_error(fn_name: &str, err: &RtkWideLaneArcError) -> SidereonStatus {
    set_last_error(format!("{fn_name}: {err}"));
    crate::engine_error::record_engine_error(
        crate::engine_error::SidereonEngineErrorFamily::Rtk,
        fn_name,
        crate::engine_error::rtk_wide_lane_arc_error_value(err),
    );
    match err {
        RtkWideLaneArcError::EmptyEpochs
        | RtkWideLaneArcError::WideLane(WideLaneError::InvalidInput { .. })
        | RtkWideLaneArcError::Reference(DoubleDifferenceError::DuplicateObservation(_)) => {
            SidereonStatus::InvalidArgument
        }
        RtkWideLaneArcError::Reference { .. }
        | RtkWideLaneArcError::CycleSlipPrep { .. }
        | RtkWideLaneArcError::WideLane(_) => SidereonStatus::Solve,
    }
}

fn map_rtk_rinex_arc_error(
    fn_name: &str,
    err: &sidereon_core::rtk_filter::RtkRinexArcError,
) -> SidereonStatus {
    set_last_error(format!("{fn_name}: {err}"));
    crate::engine_error::record_engine_error(
        crate::engine_error::SidereonEngineErrorFamily::Rtk,
        fn_name,
        crate::engine_error::rtk_rinex_arc_error_value(err),
    );
    match err {
        sidereon_core::rtk_filter::RtkRinexArcError::InvalidInput { .. }
        | sidereon_core::rtk_filter::RtkRinexArcError::NoSignalPairs
        | sidereon_core::rtk_filter::RtkRinexArcError::NoUsableEpochs => {
            SidereonStatus::InvalidArgument
        }
        sidereon_core::rtk_filter::RtkRinexArcError::Observation(_) => {
            SidereonStatus::InvalidArgument
        }
        sidereon_core::rtk_filter::RtkRinexArcError::Ephemeris { .. } => SidereonStatus::Solve,
        sidereon_core::rtk_filter::RtkRinexArcError::Ut1OutsideCoverage(_) => {
            SidereonStatus::Ut1OutsideCoverage
        }
    }
}

fn map_rtk_static_arc_error(fn_name: &str, err: &RtkStaticArcError) -> SidereonStatus {
    set_last_error(format!("{fn_name}: {err}"));
    crate::engine_error::record_engine_error(
        crate::engine_error::SidereonEngineErrorFamily::Rtk,
        fn_name,
        crate::engine_error::rtk_static_arc_error_value(err),
    );
    match err {
        RtkStaticArcError::Arc(sidereon_core::rtk_filter::RtkArcError::Reference(
            DoubleDifferenceError::DuplicateObservation(_),
        )) => SidereonStatus::InvalidArgument,
        _ => SidereonStatus::Solve,
    }
}

fn map_rtk_wide_lane_fixed_arc_error(
    fn_name: &str,
    err: &RtkWideLaneFixedArcError,
) -> SidereonStatus {
    use sidereon_core::rtk_filter::IonosphereFreeBaselineError;
    set_last_error(format!("{fn_name}: {err}"));
    crate::engine_error::record_engine_error(
        crate::engine_error::SidereonEngineErrorFamily::Rtk,
        fn_name,
        crate::engine_error::rtk_wide_lane_fixed_arc_error_value(err),
    );
    match err {
        RtkWideLaneFixedArcError::UnsupportedMultiGnss => SidereonStatus::InvalidArgument,
        RtkWideLaneFixedArcError::WideLane(inner) => match inner {
            RtkWideLaneArcError::EmptyEpochs
            | RtkWideLaneArcError::WideLane(WideLaneError::InvalidInput { .. })
            | RtkWideLaneArcError::Reference(DoubleDifferenceError::DuplicateObservation(_)) => {
                SidereonStatus::InvalidArgument
            }
            RtkWideLaneArcError::Reference { .. }
            | RtkWideLaneArcError::CycleSlipPrep { .. }
            | RtkWideLaneArcError::WideLane(_) => SidereonStatus::Solve,
        },
        RtkWideLaneFixedArcError::IonosphereFree(inner) => match inner {
            RtkIonosphereFreeArcError::EmptyEpochs
            | RtkIonosphereFreeArcError::IonosphereFree(
                IonosphereFreeBaselineError::InvalidInput { .. }
                | IonosphereFreeBaselineError::NoEpochs,
            )
            | RtkIonosphereFreeArcError::Reference(DoubleDifferenceError::DuplicateObservation(
                _,
            )) => SidereonStatus::InvalidArgument,
            RtkIonosphereFreeArcError::Reference { .. }
            | RtkIonosphereFreeArcError::IonosphereFree(_) => SidereonStatus::Solve,
        },
        RtkWideLaneFixedArcError::Static { .. } | RtkWideLaneFixedArcError::Sequential { .. } => {
            SidereonStatus::Solve
        }
    }
}

fn map_rtk_ionosphere_free_arc_error(
    fn_name: &str,
    err: &RtkIonosphereFreeArcError,
) -> SidereonStatus {
    use sidereon_core::rtk_filter::IonosphereFreeBaselineError;
    set_last_error(format!("{fn_name}: {err}"));
    crate::engine_error::record_engine_error(
        crate::engine_error::SidereonEngineErrorFamily::Rtk,
        fn_name,
        crate::engine_error::rtk_ionosphere_free_arc_error_value(err),
    );
    match err {
        RtkIonosphereFreeArcError::EmptyEpochs
        | RtkIonosphereFreeArcError::IonosphereFree(
            IonosphereFreeBaselineError::InvalidInput { .. }
            | IonosphereFreeBaselineError::NoEpochs,
        )
        | RtkIonosphereFreeArcError::Reference(DoubleDifferenceError::DuplicateObservation(_)) => {
            SidereonStatus::InvalidArgument
        }
        RtkIonosphereFreeArcError::Reference { .. }
        | RtkIonosphereFreeArcError::IonosphereFree(_) => SidereonStatus::Solve,
    }
}

fn rtk_wide_lane_fixed_rinex_metadata(
    metadata: &RtkWideLaneFixedArcMetadata,
) -> SidereonRtkWideLaneFixedRinexMetadata {
    SidereonRtkWideLaneFixedRinexMetadata {
        wide_lane_fixed: metadata.wide_lane_fixed,
        wide_lane_ambiguity_count: metadata.wide_lane_ambiguities_cycles.len(),
        dropped_cycle_slip_sat_count: metadata.dropped_cycle_slip_sats.len(),
        split_cycle_slip_arc_count: metadata.split_cycle_slip_arcs.len(),
    }
}

pub(crate) fn rtk_arc_split_arc_to_c(arc: &CycleSlipSplitArc) -> SidereonRtkArcSplitArc {
    SidereonRtkArcSplitArc {
        receiver: rtk_cycle_slip_receiver_to_c(arc.receiver) as u32,
        satellite_id: satellite_token_from_text(&arc.satellite_id),
        ambiguity_id: rtk_id_token(&arc.ambiguity_id),
        start_epoch_index: arc.start_epoch_index,
        end_epoch_index: arc.end_epoch_index,
        n_epochs: arc.n_epochs,
    }
}

unsafe fn copy_ionosphere_free_epoch_observations(
    fn_name: &str,
    solution: *const SidereonRtkIonosphereFreeArcSolution,
    index: usize,
    rover: bool,
    output: RtkVariableOut<SidereonRtkArcObservationOut>,
) -> SidereonStatus {
    c_try!(init_copy_counts(
        fn_name,
        output.out_written,
        output.out_required
    ));
    let epoch = c_try!(rtk_ionosphere_free_epoch_at(fn_name, solution, index));
    let source = if rover { &epoch.rover } else { &epoch.base };
    let rows = rtk_arc_observations_to_c(source);
    c_try!(copy_prefix_to_c(
        fn_name,
        "out",
        &rows,
        output.out,
        output.len,
        output.out_written,
        output.out_required,
    ));
    SidereonStatus::Ok
}

unsafe fn copy_ionosphere_free_epoch_positions(
    fn_name: &str,
    solution: *const SidereonRtkIonosphereFreeArcSolution,
    index: usize,
    which: u32,
    output: RtkVariableOut<SidereonRtkArcPositionOut>,
) -> SidereonStatus {
    c_try!(init_copy_counts(
        fn_name,
        output.out_written,
        output.out_required
    ));
    let epoch = c_try!(rtk_ionosphere_free_epoch_at(fn_name, solution, index));
    let source = match which {
        0 => &epoch.satellite_positions_m,
        1 => &epoch.base_satellite_positions_m,
        _ => &epoch.rover_satellite_positions_m,
    };
    let rows = rtk_arc_positions_to_c(source);
    c_try!(copy_prefix_to_c(
        fn_name,
        "out",
        &rows,
        output.out,
        output.len,
        output.out_written,
        output.out_required,
    ));
    SidereonStatus::Ok
}

unsafe fn rtk_dual_frequency_satellite_observations_from_c(
    fn_name: &str,
    ptr: *const SidereonRtkDualFrequencySatelliteObservation,
    count: usize,
    arg_name: &str,
) -> Result<Vec<RtkDualFrequencySatelliteObservation>, SidereonStatus> {
    let raw = require_slice(ptr, count, fn_name, arg_name)?;
    validate_element_count::<RtkDualFrequencySatelliteObservation>(fn_name, arg_name, raw.len())?;
    let mut out = Vec::with_capacity(raw.len());
    for (idx, observation) in raw.iter().enumerate() {
        let satellite_id = parse_satellite_token(fn_name, observation.sat_id)?.to_string();
        let base = rtk_dual_frequency_observation_from_c(
            fn_name,
            &format!("{arg_name}[{idx}].base"),
            &observation.base,
        )?;
        let rover = rtk_dual_frequency_observation_from_c(
            fn_name,
            &format!("{arg_name}[{idx}].rover"),
            &observation.rover,
        )?;
        out.push(RtkDualFrequencySatelliteObservation {
            satellite_id,
            base,
            rover,
        });
    }
    Ok(out)
}

unsafe fn rtk_dual_cycle_slip_config_from_c(
    fn_name: &str,
    config: &SidereonRtkDualCycleSlipConfig,
) -> Result<RtkDualCycleSlipConfig, SidereonStatus> {
    Ok(RtkDualCycleSlipConfig::new(
        rtk_cycle_slip_policy_from_c(fn_name, config.policy)?,
        cycle_slip_options_from_c(&config.options),
    ))
}

fn rtk_id_from_token(
    fn_name: &str,
    arg_name: &str,
    token: &SidereonRtkId,
) -> Result<String, SidereonStatus> {
    fixed_c_token_to_string(fn_name, arg_name, &token.bytes)
}

fn rtk_arc_observations_to_c(values: &[RtkArcObservation]) -> Vec<SidereonRtkArcObservationOut> {
    values
        .iter()
        .map(|observation| SidereonRtkArcObservationOut {
            sat_id: satellite_token_from_text(&observation.satellite_id),
            ambiguity_id: rtk_id_token(&observation.ambiguity_id),
            code_m: observation.code_m,
            phase_m: observation.phase_m,
            has_lli: observation.lli.is_some(),
            lli: observation.lli.unwrap_or(0),
        })
        .collect()
}

fn rtk_arc_positions_to_c(values: &BTreeMap<String, [f64; 3]>) -> Vec<SidereonRtkArcPositionOut> {
    values
        .iter()
        .map(|(id, pos)| SidereonRtkArcPositionOut {
            id: satellite_token_from_text(id),
            pos: *pos,
        })
        .collect()
}

fn rtk_arc_epoch_metadata_to_c(epoch: &RtkArcEpoch) -> SidereonRtkArcEpochOutMetadata {
    SidereonRtkArcEpochOutMetadata {
        base_count: epoch.base.len(),
        rover_count: epoch.rover.len(),
        satellite_position_count: epoch.satellite_positions_m.len(),
        base_satellite_position_count: epoch.base_satellite_positions_m.len(),
        rover_satellite_position_count: epoch.rover_satellite_positions_m.len(),
        has_velocity_mps: epoch.velocity_mps.is_some(),
        velocity_mps: epoch.velocity_mps.unwrap_or([0.0; 3]),
        has_prediction_time: epoch.prediction_time_s.is_some(),
        prediction_time_s: epoch.prediction_time_s.unwrap_or(0.0),
    }
}

fn rtk_dual_frequency_observation_to_c(
    observation: &RtkDualFrequencyObservation,
) -> SidereonRtkDualFrequencyObservationOut {
    SidereonRtkDualFrequencyObservationOut {
        ambiguity_id: rtk_id_token(&observation.ambiguity_id),
        p1_m: observation.p1_m,
        p2_m: observation.p2_m,
        phi1_cycles: observation.phi1_cycles,
        phi2_cycles: observation.phi2_cycles,
        f1_hz: observation.f1_hz,
        f2_hz: observation.f2_hz,
        has_lli1: observation.lli1.is_some(),
        lli1: observation.lli1.unwrap_or(0),
        has_lli2: observation.lli2.is_some(),
        lli2: observation.lli2.unwrap_or(0),
    }
}

fn rtk_dual_frequency_satellite_observations_to_c(
    values: &[RtkDualFrequencySatelliteObservation],
) -> Vec<SidereonRtkDualFrequencySatelliteObservationOut> {
    values
        .iter()
        .map(
            |observation| SidereonRtkDualFrequencySatelliteObservationOut {
                sat_id: satellite_token_from_text(&observation.satellite_id),
                base: rtk_dual_frequency_observation_to_c(&observation.base),
                rover: rtk_dual_frequency_observation_to_c(&observation.rover),
            },
        )
        .collect()
}

fn rtk_rinex_dual_frequency_epoch_metadata_to_c(
    epoch: &RtkDualFrequencyArcEpoch,
) -> SidereonRtkRinexDualFrequencyArcEpochOutMetadata {
    SidereonRtkRinexDualFrequencyArcEpochOutMetadata {
        jd_whole: epoch.jd_whole,
        jd_fraction: epoch.jd_fraction,
        has_gap_time_s: epoch.gap_time_s.is_some(),
        gap_time_s: epoch.gap_time_s.unwrap_or(0.0),
        observation_count: epoch.observations.len(),
        satellite_position_count: epoch.satellite_positions_m.len(),
        base_satellite_position_count: epoch.base_satellite_positions_m.len(),
        rover_satellite_position_count: epoch.rover_satellite_positions_m.len(),
        has_velocity_mps: epoch.velocity_mps.is_some(),
        velocity_mps: epoch.velocity_mps.unwrap_or([0.0; 3]),
        has_prediction_time: epoch.prediction_time_s.is_some(),
        prediction_time_s: epoch.prediction_time_s.unwrap_or(0.0),
    }
}

unsafe fn rtk_rinex_arc_epoch_at<'a>(
    fn_name: &str,
    arc: *const SidereonRtkRinexArc,
    index: usize,
) -> Result<&'a RtkArcEpoch, SidereonStatus> {
    let handle = require_ref(arc, fn_name, "arc")?;
    handle.inner.epochs.get(index).ok_or_else(|| {
        set_last_error(format!(
            "{fn_name}: epoch index {index} out of range ({} epochs)",
            handle.inner.epochs.len()
        ));
        SidereonStatus::InvalidArgument
    })
}

unsafe fn rtk_rinex_dual_frequency_arc_epoch_at<'a>(
    fn_name: &str,
    arc: *const SidereonRtkRinexDualFrequencyArc,
    index: usize,
) -> Result<&'a RtkDualFrequencyArcEpoch, SidereonStatus> {
    let handle = require_ref(arc, fn_name, "arc")?;
    handle.inner.epochs.get(index).ok_or_else(|| {
        set_last_error(format!(
            "{fn_name}: epoch index {index} out of range ({} epochs)",
            handle.inner.epochs.len()
        ));
        SidereonStatus::InvalidArgument
    })
}

unsafe fn copy_rinex_arc_epoch_observations(
    fn_name: &str,
    arc: *const SidereonRtkRinexArc,
    index: usize,
    rover: bool,
    output: RtkVariableOut<SidereonRtkArcObservationOut>,
) -> SidereonStatus {
    c_try!(init_copy_counts(
        fn_name,
        output.out_written,
        output.out_required
    ));
    let epoch = c_try!(rtk_rinex_arc_epoch_at(fn_name, arc, index));
    let source = if rover { &epoch.rover } else { &epoch.base };
    let rows = rtk_arc_observations_to_c(source);
    c_try!(copy_prefix_to_c(
        fn_name,
        "out",
        &rows,
        output.out,
        output.len,
        output.out_written,
        output.out_required,
    ));
    SidereonStatus::Ok
}

unsafe fn copy_rinex_arc_epoch_positions(
    fn_name: &str,
    arc: *const SidereonRtkRinexArc,
    index: usize,
    which: u32,
    output: RtkVariableOut<SidereonRtkArcPositionOut>,
) -> SidereonStatus {
    c_try!(init_copy_counts(
        fn_name,
        output.out_written,
        output.out_required
    ));
    let epoch = c_try!(rtk_rinex_arc_epoch_at(fn_name, arc, index));
    let source = match which {
        0 => &epoch.satellite_positions_m,
        1 => &epoch.base_satellite_positions_m,
        2 => &epoch.rover_satellite_positions_m,
        _ => {
            set_last_error(format!("{fn_name}: invalid position selector {which}"));
            return SidereonStatus::InvalidArgument;
        }
    };
    let rows = rtk_arc_positions_to_c(source);
    c_try!(copy_prefix_to_c(
        fn_name,
        "out",
        &rows,
        output.out,
        output.len,
        output.out_written,
        output.out_required,
    ));
    SidereonStatus::Ok
}

unsafe fn copy_rinex_dual_frequency_arc_epoch_positions(
    fn_name: &str,
    arc: *const SidereonRtkRinexDualFrequencyArc,
    index: usize,
    which: u32,
    output: RtkVariableOut<SidereonRtkArcPositionOut>,
) -> SidereonStatus {
    c_try!(init_copy_counts(
        fn_name,
        output.out_written,
        output.out_required
    ));
    let epoch = c_try!(rtk_rinex_dual_frequency_arc_epoch_at(fn_name, arc, index));
    let source = match which {
        0 => &epoch.satellite_positions_m,
        1 => &epoch.base_satellite_positions_m,
        2 => &epoch.rover_satellite_positions_m,
        _ => {
            set_last_error(format!("{fn_name}: invalid position selector {which}"));
            return SidereonStatus::InvalidArgument;
        }
    };
    let rows = rtk_arc_positions_to_c(source);
    c_try!(copy_prefix_to_c(
        fn_name,
        "out",
        &rows,
        output.out,
        output.len,
        output.out_written,
        output.out_required,
    ));
    SidereonStatus::Ok
}

fn rtk_rinex_receiver_to_c(receiver: CoreRtkRinexReceiver) -> SidereonRtkRinexReceiver {
    match receiver {
        CoreRtkRinexReceiver::Base => SidereonRtkRinexReceiver::Base,
        CoreRtkRinexReceiver::Rover => SidereonRtkRinexReceiver::Rover,
    }
}

/// Marshal the unresolved-carrier reports. A satellite token or observable too
/// long for its fixed field is refused by name rather than cut short.
fn rtk_rinex_unresolved_carriers_to_c(
    fn_name: &str,
    rows: &[CoreRtkRinexUnresolvedCarrier],
) -> Result<Vec<SidereonRtkRinexUnresolvedCarrier>, SidereonStatus> {
    rows.iter()
        .enumerate()
        .map(|(index, row)| {
            if row.satellite_id.len() > MAX_SATELLITE_TOKEN_BYTES
                || row.observable_code.len() >= RINEX_OBS_CODE_C_BYTES
            {
                set_last_error(format!(
                    "{fn_name}: unresolved carrier {index} ({} {}) does not fit its fixed fields",
                    row.satellite_id, row.observable_code
                ));
                return Err(SidereonStatus::InvalidArgument);
            }
            Ok(SidereonRtkRinexUnresolvedCarrier {
                receiver: rtk_rinex_receiver_to_c(row.receiver),
                epoch_index: row.epoch_index,
                sat_id: satellite_token_from_text(&row.satellite_id),
                observable_code: fixed_c_chars(&row.observable_code),
            })
        })
        .collect()
}

fn rtk_cycle_slip_receiver_to_c(receiver: CycleSlipReceiver) -> SidereonRtkCycleSlipReceiver {
    match receiver {
        CycleSlipReceiver::Base => SidereonRtkCycleSlipReceiver::Base,
        CycleSlipReceiver::Rover => SidereonRtkCycleSlipReceiver::Rover,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dual_frequency_v2_preserves_exact_gap_and_prediction_epochs() {
        let gap_epoch = SidereonExactEpoch {
            inner: sidereon_core::astro::time::ExactEpoch::new(20_000, 123).unwrap(),
        };
        let prediction_epoch = SidereonExactEpoch {
            inner: sidereon_core::astro::time::ExactEpoch::new(20_030, 456).unwrap(),
        };
        let row = SidereonRtkDualFrequencyArcEpochV2 {
            legacy: SidereonRtkDualFrequencyArcEpoch {
                jd_whole: 2_451_545.0,
                jd_fraction: 0.0,
                epoch_sort_key: ptr::null(),
                has_gap_time_s: true,
                gap_time_s: 20_000.0,
                observations: ptr::null(),
                observation_count: 0,
                satellite_positions: ptr::null(),
                satellite_position_count: 0,
                base_satellite_positions: ptr::null(),
                base_satellite_position_count: 0,
                rover_satellite_positions: ptr::null(),
                rover_satellite_position_count: 0,
                has_velocity_mps: true,
                velocity_mps: [1.0, 2.0, 3.0],
                has_prediction_time: true,
                prediction_time_s: 20_030.0,
            },
            has_gap_epoch: true,
            gap_epoch: &gap_epoch,
            has_prediction_epoch: true,
            prediction_epoch: &prediction_epoch,
        };
        let converted = unsafe { rtk_dual_frequency_arc_epochs_v2_from_c("test", &row, 1) }
            .expect("exact dual-frequency epoch conversion");
        assert_eq!(converted[0].gap_epoch, Some(gap_epoch.inner));
        assert_eq!(converted[0].prediction_epoch, Some(prediction_epoch.inner));
        assert_eq!(converted[0].gap_time_s, Some(20_000.0));
        assert_eq!(converted[0].prediction_time_s, Some(20_030.0));

        let absent = SidereonRtkDualFrequencyArcEpochV2 {
            has_gap_epoch: false,
            gap_epoch: ptr::null(),
            has_prediction_epoch: false,
            prediction_epoch: ptr::null(),
            ..row
        };
        let converted = unsafe { rtk_dual_frequency_arc_epochs_v2_from_c("test", &absent, 1) }
            .expect("explicitly absent dual-frequency exact epochs");
        assert_eq!(converted[0].gap_epoch, None);
        assert_eq!(converted[0].prediction_epoch, None);
        assert_eq!(converted[0].gap_time_s, Some(20_000.0));
        assert_eq!(converted[0].prediction_time_s, Some(20_030.0));

        let invalid = SidereonRtkDualFrequencyArcEpochV2 {
            gap_epoch: ptr::null(),
            ..row
        };
        assert_eq!(
            unsafe { rtk_dual_frequency_arc_epochs_v2_from_c("test", &invalid, 1) },
            Err(SidereonStatus::NullPointer)
        );
    }

    fn single_arc() -> CoreRtkRinexArc {
        let observation = RtkArcObservation {
            satellite_id: "G05".to_string(),
            ambiguity_id: "G05".to_string(),
            code_m: 20_000_000.0,
            phase_m: 20_000_001.0,
            lli: Some(1),
        };
        let positions = BTreeMap::from([("G05".to_string(), [1.0, 2.0, 3.0])]);
        CoreRtkRinexArc {
            epochs: vec![RtkArcEpoch {
                base: vec![observation.clone()],
                rover: vec![observation],
                satellite_positions_m: positions.clone(),
                base_satellite_positions_m: positions.clone(),
                rover_satellite_positions_m: positions,
                velocity_mps: Some([4.0, 5.0, 6.0]),
                prediction_time_s: Some(7.0),
                prediction_epoch: None,
            }],
            wavelengths_m: BTreeMap::from([("G05".to_string(), 0.19)]),
            offsets_m: BTreeMap::from([("G05".to_string(), 0.0)]),
            skipped_epoch_count: 3,
            unresolved_carriers: vec![CoreRtkRinexUnresolvedCarrier {
                receiver: CoreRtkRinexReceiver::Rover,
                epoch_index: 4,
                satellite_id: "R28".to_string(),
                observable_code: "L1C".to_string(),
            }],
        }
    }

    fn dual_arc() -> CoreRtkRinexDualFrequencyArc {
        let observation = RtkDualFrequencyObservation {
            ambiguity_id: "G05".to_string(),
            p1_m: 20_000_000.0,
            p2_m: 20_000_010.0,
            phi1_cycles: 100_000.0,
            phi2_cycles: 80_000.0,
            f1_hz: 1_575_420_000.0,
            f2_hz: 1_227_600_000.0,
            lli1: Some(1),
            lli2: None,
        };
        let positions = BTreeMap::from([("G05".to_string(), [1.0, 2.0, 3.0])]);
        CoreRtkRinexDualFrequencyArc {
            epochs: vec![RtkDualFrequencyArcEpoch {
                jd_whole: 2_459_000.0,
                jd_fraction: 0.25,
                epoch_sort_key: Some("2020-06-25T00:00:00".to_string()),
                gap_time_s: Some(10.0),
                gap_epoch: None,
                observations: vec![RtkDualFrequencySatelliteObservation {
                    satellite_id: "G05".to_string(),
                    base: observation.clone(),
                    rover: observation,
                }],
                satellite_positions_m: positions.clone(),
                base_satellite_positions_m: positions.clone(),
                rover_satellite_positions_m: positions,
                velocity_mps: None,
                prediction_time_s: Some(11.0),
                prediction_epoch: None,
            }],
            skipped_epoch_count: 2,
            unresolved_carriers: vec![
                CoreRtkRinexUnresolvedCarrier {
                    receiver: CoreRtkRinexReceiver::Base,
                    epoch_index: 0,
                    satellite_id: "R28".to_string(),
                    observable_code: "L1C".to_string(),
                },
                CoreRtkRinexUnresolvedCarrier {
                    receiver: CoreRtkRinexReceiver::Base,
                    epoch_index: 0,
                    satellite_id: "R28".to_string(),
                    observable_code: "L2C".to_string(),
                },
            ],
        }
    }

    #[test]
    fn rinex_arc_accessors_preserve_fields_and_checked_buffers() {
        // The accessors copy the arc's own fields; each expected value is read
        // from the same arc.
        let arc = single_arc();
        let epoch = &arc.epochs[0];
        let handle = Box::into_raw(Box::new(SidereonRtkRinexArc { inner: arc.clone() }));
        let mut count = 0;
        assert_eq!(
            unsafe { sidereon_rtk_rinex_arc_epoch_count(handle, &mut count) },
            SidereonStatus::Ok
        );
        assert_eq!(count, arc.epochs.len());

        let mut skipped = 0;
        assert_eq!(
            unsafe { sidereon_rtk_rinex_arc_skipped_epoch_count(handle, &mut skipped) },
            SidereonStatus::Ok
        );
        assert_eq!(skipped, arc.skipped_epoch_count);

        let mut metadata = SidereonRtkArcEpochOutMetadata {
            base_count: 0,
            rover_count: 0,
            satellite_position_count: 0,
            base_satellite_position_count: 0,
            rover_satellite_position_count: 0,
            has_velocity_mps: false,
            velocity_mps: [0.0; 3],
            has_prediction_time: false,
            prediction_time_s: 0.0,
        };
        assert_eq!(
            unsafe { sidereon_rtk_rinex_arc_epoch_metadata(handle, 0, &mut metadata) },
            SidereonStatus::Ok
        );
        assert_eq!(metadata.base_count, epoch.base.len());
        assert!(metadata.has_velocity_mps);
        assert_eq!(
            metadata.velocity_mps.map(f64::to_bits),
            epoch.velocity_mps.expect("velocity").map(f64::to_bits)
        );
        assert_eq!(
            metadata.has_prediction_time,
            epoch.prediction_time_s.is_some()
        );

        let mut written = usize::MAX;
        let mut required = 0;
        assert_eq!(
            unsafe {
                sidereon_rtk_rinex_arc_epoch_base_observations(
                    handle,
                    0,
                    ptr::null_mut(),
                    0,
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!((written, required), (0, epoch.base.len()));
        let mut observations = vec![unsafe { std::mem::zeroed::<SidereonRtkArcObservationOut>() }];
        assert_eq!(
            unsafe {
                sidereon_rtk_rinex_arc_epoch_base_observations(
                    handle,
                    0,
                    observations.as_mut_ptr(),
                    observations.len(),
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(
            observations[0].code_m.to_bits(),
            epoch.base[0].code_m.to_bits()
        );
        assert_eq!(observations[0].has_lli, epoch.base[0].lli.is_some());

        assert_eq!(
            unsafe {
                sidereon_rtk_rinex_arc_epoch_satellite_positions(
                    handle,
                    9,
                    ptr::null_mut(),
                    0,
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::InvalidArgument
        );

        let mut maps = vec![unsafe { std::mem::zeroed::<SidereonRtkMapValue>() }];
        assert_eq!(
            unsafe {
                sidereon_rtk_rinex_arc_wavelengths_m(
                    handle,
                    maps.as_mut_ptr(),
                    maps.len(),
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(maps[0].value.to_bits(), arc.wavelengths_m["G05"].to_bits());

        unsafe {
            sidereon_rtk_rinex_arc_free(handle);
            sidereon_rtk_rinex_arc_free(ptr::null_mut());
        }
    }

    #[test]
    fn dual_rinex_arc_accessors_preserve_time_sort_key_and_lli_presence() {
        let arc = dual_arc();
        let epoch = &arc.epochs[0];
        let handle = Box::into_raw(Box::new(SidereonRtkRinexDualFrequencyArc {
            inner: arc.clone(),
        }));
        let mut metadata = SidereonRtkRinexDualFrequencyArcEpochOutMetadata {
            jd_whole: 0.0,
            jd_fraction: 0.0,
            has_gap_time_s: false,
            gap_time_s: 0.0,
            observation_count: 0,
            satellite_position_count: 0,
            base_satellite_position_count: 0,
            rover_satellite_position_count: 0,
            has_velocity_mps: false,
            velocity_mps: [0.0; 3],
            has_prediction_time: false,
            prediction_time_s: 0.0,
        };
        assert_eq!(
            unsafe {
                sidereon_rtk_rinex_dual_frequency_arc_epoch_metadata(handle, 0, &mut metadata)
            },
            SidereonStatus::Ok
        );
        assert_eq!(metadata.observation_count, epoch.observations.len());
        assert_eq!(metadata.jd_fraction.to_bits(), epoch.jd_fraction.to_bits());
        assert_eq!(metadata.has_gap_time_s, epoch.gap_time_s.is_some());
        assert_eq!(
            metadata.has_prediction_time,
            epoch.prediction_time_s.is_some()
        );

        let mut written = 0;
        let mut required = 0;
        assert_eq!(
            unsafe {
                sidereon_rtk_rinex_dual_frequency_arc_epoch_sort_key(
                    handle,
                    0,
                    ptr::null_mut(),
                    0,
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(
            required,
            epoch.epoch_sort_key.as_deref().expect("sort key").len()
        );
        let mut rows =
            vec![unsafe { std::mem::zeroed::<SidereonRtkDualFrequencySatelliteObservationOut>() }];
        assert_eq!(
            unsafe {
                sidereon_rtk_rinex_dual_frequency_arc_epoch_observations(
                    handle,
                    0,
                    rows.as_mut_ptr(),
                    rows.len(),
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        let base = &epoch.observations[0].base;
        assert_eq!(rows[0].base.p1_m.to_bits(), base.p1_m.to_bits());
        assert_eq!(rows[0].base.has_lli1, base.lli1.is_some());
        assert_eq!(rows[0].base.has_lli2, base.lli2.is_some());
        unsafe {
            sidereon_rtk_rinex_dual_frequency_arc_free(handle);
            sidereon_rtk_rinex_dual_frequency_arc_free(ptr::null_mut());
        }
    }

    #[test]
    fn rinex_arc_option_marshalling_checks_signal_pair_pointer() {
        let options = SidereonRtkRinexArcOptions {
            signal_pairs: ptr::null(),
            signal_pair_count: 1,
            has_max_epochs: false,
            max_epochs: 0,
            min_common_satellites: 4,
            include_prediction_time: true,
        };
        let error = unsafe { rtk_rinex_arc_options_from_c("test_rinex_arc_options", &options) }
            .expect_err("nonzero signal-pair count must require a pointer");
        assert_eq!(error, SidereonStatus::NullPointer);
    }

    /// NULL takes the default pairs, an empty list is refused.
    #[test]
    fn rinex_arc_signal_pairs_are_left_out_with_null() {
        let mut options = std::mem::MaybeUninit::uninit();
        let mut dual = std::mem::MaybeUninit::uninit();
        unsafe {
            sidereon_rtk_rinex_arc_options_init(options.as_mut_ptr());
            sidereon_rtk_rinex_dual_arc_options_init(dual.as_mut_ptr());
            let (mut options, mut dual) = (options.assume_init(), dual.assume_init());
            assert_eq!(
                rtk_rinex_arc_options_from_c("test", &options)
                    .expect("default pairs")
                    .signal_pairs,
                RtkRinexArcOptions::gps_l1_c().signal_pairs
            );
            assert_eq!(
                rtk_rinex_dual_arc_options_from_c("test", &dual)
                    .expect("default pairs")
                    .signal_pairs,
                RtkRinexDualArcOptions::gps_l1_l2_cw().signal_pairs
            );
            options.signal_pairs = ptr::NonNull::dangling().as_ptr();
            dual.signal_pairs = ptr::NonNull::dangling().as_ptr();
            assert_eq!(
                rtk_rinex_arc_options_from_c("test", &options).err(),
                Some(SidereonStatus::InvalidArgument)
            );
            assert_eq!(
                rtk_rinex_dual_arc_options_from_c("test", &dual).err(),
                Some(SidereonStatus::InvalidArgument)
            );
        }
    }

    fn observable_text(bytes: &[c_char; RINEX_OBS_CODE_C_BYTES]) -> String {
        let end = bytes
            .iter()
            .position(|byte| *byte == 0)
            .unwrap_or(bytes.len());
        bytes[..end]
            .iter()
            .map(|byte| c_char_to_u8(*byte) as char)
            .collect()
    }

    fn token_text(token: SidereonSatelliteToken) -> String {
        let end = token
            .bytes
            .iter()
            .position(|byte| *byte == 0)
            .unwrap_or(token.bytes.len());
        token.bytes[..end]
            .iter()
            .map(|byte| c_char_to_u8(*byte) as char)
            .collect()
    }

    #[test]
    fn rinex_arcs_report_every_unresolved_carrier_with_its_receiver_and_epoch() {
        let single = Box::into_raw(Box::new(SidereonRtkRinexArc {
            inner: single_arc(),
        }));
        let dual = Box::into_raw(Box::new(SidereonRtkRinexDualFrequencyArc {
            inner: dual_arc(),
        }));
        let empty = unsafe { std::mem::zeroed::<SidereonRtkRinexUnresolvedCarrier>() };
        let mut written = usize::MAX;
        let mut required = usize::MAX;
        assert_eq!(
            unsafe {
                sidereon_rtk_rinex_arc_unresolved_carriers(
                    single,
                    ptr::null_mut(),
                    0,
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!((written, required), (0, 1));
        let mut rows = [empty; 1];
        assert_eq!(
            unsafe {
                sidereon_rtk_rinex_arc_unresolved_carriers(
                    single,
                    rows.as_mut_ptr(),
                    rows.len(),
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(written, 1);
        assert_eq!(rows[0].receiver, SidereonRtkRinexReceiver::Rover);
        assert_eq!(rows[0].epoch_index, 4);
        assert_eq!(token_text(rows[0].sat_id), "R28");
        assert_eq!(observable_text(&rows[0].observable_code), "L1C");

        let mut dual_rows = [empty; 2];
        assert_eq!(
            unsafe {
                sidereon_rtk_rinex_dual_frequency_arc_unresolved_carriers(
                    dual,
                    dual_rows.as_mut_ptr(),
                    1,
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::InvalidArgument
        );
        assert_eq!((written, required), (0, 2));
        assert_eq!(
            unsafe {
                sidereon_rtk_rinex_dual_frequency_arc_unresolved_carriers(
                    dual,
                    dual_rows.as_mut_ptr(),
                    dual_rows.len(),
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(written, 2);
        assert_eq!(dual_rows[0].receiver, SidereonRtkRinexReceiver::Base);
        assert_eq!(observable_text(&dual_rows[0].observable_code), "L1C");
        assert_eq!(observable_text(&dual_rows[1].observable_code), "L2C");
        unsafe {
            sidereon_rtk_rinex_arc_free(single);
            sidereon_rtk_rinex_dual_frequency_arc_free(dual);
        }
    }

    #[test]
    fn rtk_and_static_reference_producers_reset_before_early_validation_and_refuse_reliably() {
        use crate::engine_error::{
            clear_engine_error, record_engine_error, sidereon_last_engine_error_info,
            sidereon_last_engine_error_payload, SidereonEngineErrorFamily, SidereonEngineErrorInfo,
        };

        let preload = || {
            clear_engine_error();
            record_engine_error(
                SidereonEngineErrorFamily::Ils,
                "preload",
                serde_json::json!({
                    "schema_version": 1,
                    "family": "ils",
                    "kind": "preloaded",
                }),
            );
        };

        let get_info = || {
            let mut info = SidereonEngineErrorInfo {
                family: SidereonEngineErrorFamily::Unknown,
                payload_len: 0,
            };
            assert_eq!(
                unsafe { sidereon_last_engine_error_info(&mut info) },
                SidereonStatus::Ok
            );
            info
        };

        let read_payload = || {
            let mut written = 0;
            let mut required = 0;
            assert_eq!(
                unsafe {
                    sidereon_last_engine_error_payload(
                        ptr::null_mut(),
                        0,
                        &mut written,
                        &mut required,
                    )
                },
                SidereonStatus::Ok
            );
            let mut buf = vec![0u8; required];
            assert_eq!(
                unsafe {
                    sidereon_last_engine_error_payload(
                        buf.as_mut_ptr(),
                        buf.len(),
                        &mut written,
                        &mut required,
                    )
                },
                SidereonStatus::Ok
            );
            serde_json::from_slice::<serde_json::Value>(&buf).unwrap()
        };

        let wl_config = SidereonRtkWideLaneArcConfig {
            base_m: [0.0; 3],
            reference_mode: SidereonRtkArcReferenceMode::Auto as u32,
            reference_satellite: ptr::null(),
            reference_per_system: ptr::null(),
            reference_per_system_count: 0,
            options: SidereonRtkWideLaneOptions {
                min_epochs: 1,
                tolerance_cycles: 0.25,
                skip_short_fragments: false,
            },
            has_cycle_slip: false,
            cycle_slip: unsafe { std::mem::zeroed() },
        };

        let if_config = SidereonRtkIonosphereFreeArcConfig {
            base_m: [0.0; 3],
            initial_baseline_m: [0.0; 3],
            reference_mode: SidereonRtkArcReferenceMode::Auto as u32,
            reference_satellite: ptr::null(),
            reference_per_system: ptr::null(),
            reference_per_system_count: 0,
            apply_troposphere: false,
        };

        // 1. sidereon_fix_wide_lane_rtk_arc
        // 1a: Early invalid (null pointer to out_solution) clears generic engine error
        preload();
        let status =
            unsafe { sidereon_fix_wide_lane_rtk_arc(ptr::null(), 0, &wl_config, ptr::null_mut()) };
        assert_eq!(status, SidereonStatus::NullPointer);
        let info = get_info();
        assert_eq!(info.family, SidereonEngineErrorFamily::None);
        assert_eq!(info.payload_len, 0);

        // 1b: Genuine core error (empty epochs) records RTK empty_epochs
        let mut out_wl = ptr::null_mut();
        let status =
            unsafe { sidereon_fix_wide_lane_rtk_arc(ptr::null(), 0, &wl_config, &mut out_wl) };
        assert_eq!(status, SidereonStatus::InvalidArgument);
        let info = get_info();
        assert_eq!(info.family, SidereonEngineErrorFamily::Rtk);
        assert!(info.payload_len > 0);
        let payload = read_payload();
        assert_eq!(payload["schema_version"], 1);
        assert_eq!(payload["family"], "rtk");
        assert_eq!(payload["operation"], "sidereon_fix_wide_lane_rtk_arc");
        assert_eq!(payload["error"]["kind"], "empty_epochs");

        // 2. sidereon_fix_wide_lane_rtk_arc_v2
        preload();
        let status = unsafe {
            sidereon_fix_wide_lane_rtk_arc_v2(ptr::null(), 0, &wl_config, ptr::null_mut())
        };
        assert_eq!(status, SidereonStatus::NullPointer);
        let info = get_info();
        assert_eq!(info.family, SidereonEngineErrorFamily::None);
        assert_eq!(info.payload_len, 0);

        let mut out_wl_v2 = ptr::null_mut();
        let status = unsafe {
            sidereon_fix_wide_lane_rtk_arc_v2(ptr::null(), 0, &wl_config, &mut out_wl_v2)
        };
        assert_eq!(status, SidereonStatus::InvalidArgument);
        let info = get_info();
        assert_eq!(info.family, SidereonEngineErrorFamily::Rtk);
        assert!(info.payload_len > 0);
        let payload = read_payload();
        assert_eq!(payload["schema_version"], 1);
        assert_eq!(payload["family"], "rtk");
        assert_eq!(payload["operation"], "sidereon_fix_wide_lane_rtk_arc_v2");
        assert_eq!(payload["error"]["kind"], "empty_epochs");

        // 3. sidereon_prepare_ionosphere_free_rtk_arc
        preload();
        let status = unsafe {
            sidereon_prepare_ionosphere_free_rtk_arc(
                ptr::null(),
                0,
                ptr::null(),
                0,
                &if_config,
                ptr::null_mut(),
            )
        };
        assert_eq!(status, SidereonStatus::NullPointer);
        let info = get_info();
        assert_eq!(info.family, SidereonEngineErrorFamily::None);
        assert_eq!(info.payload_len, 0);

        let mut out_if = ptr::null_mut();
        let status = unsafe {
            sidereon_prepare_ionosphere_free_rtk_arc(
                ptr::null(),
                0,
                ptr::null(),
                0,
                &if_config,
                &mut out_if,
            )
        };
        assert_eq!(status, SidereonStatus::InvalidArgument);
        let info = get_info();
        assert_eq!(info.family, SidereonEngineErrorFamily::Rtk);
        assert!(info.payload_len > 0);
        let payload = read_payload();
        assert_eq!(payload["schema_version"], 1);
        assert_eq!(payload["family"], "rtk");
        assert_eq!(
            payload["operation"],
            "sidereon_prepare_ionosphere_free_rtk_arc"
        );
        assert_eq!(payload["error"]["kind"], "empty_epochs");

        // 4. sidereon_prepare_ionosphere_free_rtk_arc_v2
        preload();
        let status = unsafe {
            sidereon_prepare_ionosphere_free_rtk_arc_v2(
                ptr::null(),
                0,
                ptr::null(),
                0,
                &if_config,
                ptr::null_mut(),
            )
        };
        assert_eq!(status, SidereonStatus::NullPointer);
        let info = get_info();
        assert_eq!(info.family, SidereonEngineErrorFamily::None);
        assert_eq!(info.payload_len, 0);

        let mut out_if_v2 = ptr::null_mut();
        let status = unsafe {
            sidereon_prepare_ionosphere_free_rtk_arc_v2(
                ptr::null(),
                0,
                ptr::null(),
                0,
                &if_config,
                &mut out_if_v2,
            )
        };
        assert_eq!(status, SidereonStatus::InvalidArgument);
        let info = get_info();
        assert_eq!(info.family, SidereonEngineErrorFamily::Rtk);
        assert!(info.payload_len > 0);
        let payload = read_payload();
        assert_eq!(payload["schema_version"], 1);
        assert_eq!(payload["family"], "rtk");
        assert_eq!(
            payload["operation"],
            "sidereon_prepare_ionosphere_free_rtk_arc_v2"
        );
        assert_eq!(payload["error"]["kind"], "empty_epochs");

        // 5. Early null resets across other producing entry points
        preload();
        assert_eq!(
            unsafe {
                sidereon_build_rinex_rtk_arc(
                    ptr::null(),
                    ptr::null(),
                    ptr::null(),
                    ptr::null(),
                    ptr::null_mut(),
                )
            },
            SidereonStatus::NullPointer
        );
        assert_eq!(get_info().family, SidereonEngineErrorFamily::None);
        assert_eq!(get_info().payload_len, 0);

        preload();
        assert_eq!(
            unsafe {
                sidereon_build_dual_frequency_rinex_rtk_arc(
                    ptr::null(),
                    ptr::null(),
                    ptr::null(),
                    ptr::null(),
                    ptr::null_mut(),
                )
            },
            SidereonStatus::NullPointer
        );
        assert_eq!(get_info().family, SidereonEngineErrorFamily::None);
        assert_eq!(get_info().payload_len, 0);

        preload();
        assert_eq!(
            unsafe {
                sidereon_solve_static_rinex_rtk_baseline(
                    ptr::null(),
                    ptr::null(),
                    ptr::null(),
                    ptr::null(),
                    ptr::null_mut(),
                )
            },
            SidereonStatus::NullPointer
        );
        assert_eq!(get_info().family, SidereonEngineErrorFamily::None);
        assert_eq!(get_info().payload_len, 0);

        preload();
        assert_eq!(
            unsafe {
                sidereon_solve_static_reference_station_rinex(
                    ptr::null(),
                    ptr::null(),
                    ptr::null(),
                    ptr::null(),
                    ptr::null_mut(),
                )
            },
            SidereonStatus::NullPointer
        );
        assert_eq!(get_info().family, SidereonEngineErrorFamily::None);
        assert_eq!(get_info().payload_len, 0);

        preload();
        assert_eq!(
            unsafe {
                sidereon_solve_wide_lane_fixed_rinex_rtk_baseline(
                    ptr::null(),
                    ptr::null(),
                    ptr::null(),
                    ptr::null(),
                    ptr::null_mut(),
                )
            },
            SidereonStatus::NullPointer
        );
        assert_eq!(get_info().family, SidereonEngineErrorFamily::None);
        assert_eq!(get_info().payload_len, 0);

        // 6. Getters and frees retain error
        clear_engine_error();
        record_engine_error(
            SidereonEngineErrorFamily::StaticReference,
            "test_retention",
            serde_json::json!({
                "schema_version": 1,
                "family": "static_reference",
                "kind": "preloaded_retention",
            }),
        );

        unsafe {
            sidereon_rtk_static_arc_solution_free(ptr::null_mut());
            sidereon_rtk_wide_lane_arc_solution_free(ptr::null_mut());
            sidereon_rtk_ionosphere_free_arc_solution_free(ptr::null_mut());
            sidereon_rtk_wide_lane_fixed_rinex_solution_free(ptr::null_mut());
            sidereon_static_reference_station_solution_free(ptr::null_mut());
            sidereon_rtk_rinex_arc_free(ptr::null_mut());
            sidereon_rtk_rinex_dual_frequency_arc_free(ptr::null_mut());
        }

        let info = get_info();
        assert_eq!(info.family, SidereonEngineErrorFamily::StaticReference);
        assert!(info.payload_len > 0);

        // Two-pass payload copy also retains
        let mut written = 0;
        let mut required = 0;
        assert_eq!(
            unsafe {
                sidereon_last_engine_error_payload(ptr::null_mut(), 0, &mut written, &mut required)
            },
            SidereonStatus::Ok
        );
        assert_eq!(written, 0);
        assert!(required > 0);

        let mut buf = vec![0u8; required];
        assert_eq!(
            unsafe {
                sidereon_last_engine_error_payload(
                    buf.as_mut_ptr(),
                    buf.len(),
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(written, required);

        let payload: serde_json::Value = serde_json::from_slice(&buf).unwrap();
        assert_eq!(payload["family"], "static_reference");
        assert_eq!(payload["operation"], "test_retention");
        assert_eq!(payload["error"]["kind"], "preloaded_retention");

        let info_after = get_info();
        assert_eq!(
            info_after.family,
            SidereonEngineErrorFamily::StaticReference
        );
        assert_eq!(info_after.payload_len, required);
    }

    #[test]
    fn static_reference_error_mapping_preserves_full_mode_reports_and_provenance() {
        use crate::engine_error::{
            sidereon_last_engine_error_info, sidereon_last_engine_error_payload,
            SidereonEngineErrorFamily, SidereonEngineErrorInfo,
        };
        use sidereon_core::positioning::{
            StaticReferenceModeError, StaticReferenceModeReport, StaticReferenceModeStatus,
            StaticReferenceStationError, StaticReferenceStationMode,
        };
        use sidereon_core::rtk_filter::{
            RtkRinexReceiver as CoreRtkRinexReceiver,
            RtkRinexUnresolvedCarrier as CoreRtkRinexUnresolvedCarrier,
        };

        let read_payload = || {
            let mut written = 0;
            let mut required = 0;
            assert_eq!(
                unsafe {
                    sidereon_last_engine_error_payload(
                        ptr::null_mut(),
                        0,
                        &mut written,
                        &mut required,
                    )
                },
                SidereonStatus::Ok
            );
            let mut buf = vec![0u8; required];
            assert_eq!(
                unsafe {
                    sidereon_last_engine_error_payload(
                        buf.as_mut_ptr(),
                        buf.len(),
                        &mut written,
                        &mut required,
                    )
                },
                SidereonStatus::Ok
            );
            serde_json::from_slice::<serde_json::Value>(&buf).unwrap()
        };

        // 1. InvalidInput
        let err = StaticReferenceStationError::InvalidInput {
            field: "reference_position_m",
            reason: "nonfinite coordinates",
        };
        assert_eq!(
            map_static_reference_error("test_static_ref", &err),
            SidereonStatus::InvalidArgument
        );
        let payload = read_payload();
        assert_eq!(payload["schema_version"], 1);
        assert_eq!(payload["family"], "static_reference");
        assert_eq!(payload["operation"], "test_static_ref");
        assert_eq!(payload["error"]["kind"], "invalid_input");
        assert_eq!(payload["error"]["fields"]["field"], "reference_position_m");
        assert_eq!(
            payload["error"]["fields"]["reason"],
            "nonfinite coordinates"
        );

        // 2. NoEnabledModes
        let err = StaticReferenceStationError::NoEnabledModes;
        assert_eq!(
            map_static_reference_error("test_static_ref", &err),
            SidereonStatus::InvalidArgument
        );
        let payload = read_payload();
        assert_eq!(payload["schema_version"], 1);
        assert_eq!(payload["family"], "static_reference");
        assert_eq!(payload["operation"], "test_static_ref");
        assert_eq!(payload["error"]["kind"], "no_enabled_modes");

        // 3. AllModesFailed with complete reports, errors, and unresolved carriers
        let report_code = StaticReferenceModeReport {
            mode: StaticReferenceStationMode::CodeDgnss,
            status: StaticReferenceModeStatus::Failed,
            used_epochs: 15,
            skipped_epochs: 2,
            used_measurements: 60,
            error: Some(StaticReferenceModeError::RinexAssembly {
                side: "rover",
                reason: "insufficient code satellites".to_string(),
            }),
            unresolved_carriers: Vec::new(),
        };

        let report_carrier = StaticReferenceModeReport {
            mode: StaticReferenceStationMode::CarrierFloat,
            status: StaticReferenceModeStatus::Failed,
            used_epochs: 0,
            skipped_epochs: 17,
            used_measurements: 0,
            error: Some(StaticReferenceModeError::CarrierArc {
                reason: "no usable epochs".to_string(),
            }),
            unresolved_carriers: vec![
                CoreRtkRinexUnresolvedCarrier {
                    receiver: CoreRtkRinexReceiver::Rover,
                    epoch_index: 2,
                    satellite_id: "G12".to_string(),
                    observable_code: "L1C".to_string(),
                },
                CoreRtkRinexUnresolvedCarrier {
                    receiver: CoreRtkRinexReceiver::Base,
                    epoch_index: 5,
                    satellite_id: "R03".to_string(),
                    observable_code: "L2P".to_string(),
                },
            ],
        };

        // Failures for the coverage of UT1 have its status, unless another mode failed for
        // another reason.
        let outside = |report: &StaticReferenceModeReport| StaticReferenceModeReport {
            error: Some(StaticReferenceModeError::Ut1OutsideCoverage(
                sidereon_core::astro::time::DegradeReason::AfterCoverage,
            )),
            ..report.clone()
        };
        for (reports, status) in [
            (
                vec![outside(&report_code), outside(&report_carrier)],
                SidereonStatus::Ut1OutsideCoverage,
            ),
            (
                vec![outside(&report_code), report_carrier.clone()],
                SidereonStatus::Solve,
            ),
        ] {
            let err = StaticReferenceStationError::AllModesFailed {
                mode_reports: reports,
            };
            assert_eq!(map_static_reference_error("test_static_ref", &err), status);
        }

        let err = StaticReferenceStationError::AllModesFailed {
            mode_reports: vec![report_code, report_carrier],
        };

        assert_eq!(
            map_static_reference_error("test_static_ref", &err),
            SidereonStatus::Solve
        );

        let mut info = SidereonEngineErrorInfo {
            family: SidereonEngineErrorFamily::Unknown,
            payload_len: 0,
        };
        assert_eq!(
            unsafe { sidereon_last_engine_error_info(&mut info) },
            SidereonStatus::Ok
        );
        assert_eq!(info.family, SidereonEngineErrorFamily::StaticReference);
        assert!(info.payload_len > 0);

        let payload = read_payload();
        assert_eq!(payload["schema_version"], 1);
        assert_eq!(payload["family"], "static_reference");
        assert_eq!(payload["operation"], "test_static_ref");
        assert_eq!(payload["error"]["kind"], "all_modes_failed");

        let reports = payload["error"]["fields"]["mode_reports"]
            .as_array()
            .expect("mode_reports array");
        assert_eq!(reports.len(), 2);

        assert_eq!(reports[0]["mode"], "code_dgnss");
        assert_eq!(reports[0]["status"], "failed");
        assert_eq!(reports[0]["used_epochs"], 15);
        assert_eq!(reports[0]["skipped_epochs"], 2);
        assert_eq!(reports[0]["used_measurements"], 60);
        assert_eq!(reports[0]["error"]["kind"], "rinex_assembly");
        assert_eq!(reports[0]["error"]["fields"]["side"], "rover");
        assert_eq!(
            reports[0]["error"]["fields"]["reason"],
            "insufficient code satellites"
        );
        assert_eq!(
            reports[0]["unresolved_carriers"].as_array().unwrap().len(),
            0
        );

        assert_eq!(reports[1]["mode"], "carrier_float");
        assert_eq!(reports[1]["status"], "failed");
        assert_eq!(reports[1]["used_epochs"], 0);
        assert_eq!(reports[1]["skipped_epochs"], 17);
        assert_eq!(reports[1]["used_measurements"], 0);
        assert_eq!(reports[1]["error"]["kind"], "carrier_arc");
        assert_eq!(reports[1]["error"]["fields"]["reason"], "no usable epochs");

        let uc = reports[1]["unresolved_carriers"]
            .as_array()
            .expect("unresolved carriers");
        assert_eq!(uc.len(), 2);
        assert_eq!(uc[0]["receiver"], "rover");
        assert_eq!(uc[0]["epoch_index"], 2);
        assert_eq!(uc[0]["satellite_id"], "G12");
        assert_eq!(uc[0]["observable_code"], "L1C");

        assert_eq!(uc[1]["receiver"], "base");
        assert_eq!(uc[1]["epoch_index"], 5);
        assert_eq!(uc[1]["satellite_id"], "R03");
        assert_eq!(uc[1]["observable_code"], "L2P");
    }

    #[test]
    fn wide_lane_fixed_error_mapping_preserves_stage_distinction() {
        use crate::engine_error::{
            sidereon_last_engine_error_info, sidereon_last_engine_error_payload,
            SidereonEngineErrorFamily, SidereonEngineErrorInfo,
        };
        use sidereon_core::rtk::DoubleDifferenceError;
        use sidereon_core::rtk_filter::{
            FloatSolveError, IonosphereFreeBaselineError, RtkArcError, RtkIonosphereFreeArcError,
            RtkStaticArcError, RtkWideLaneArcError, RtkWideLaneFixedArcError, WideLaneError,
        };

        let read_payload = || {
            let mut written = 0;
            let mut required = 0;
            assert_eq!(
                unsafe {
                    sidereon_last_engine_error_payload(
                        ptr::null_mut(),
                        0,
                        &mut written,
                        &mut required,
                    )
                },
                SidereonStatus::Ok
            );
            let mut buf = vec![0u8; required];
            assert_eq!(
                unsafe {
                    sidereon_last_engine_error_payload(
                        buf.as_mut_ptr(),
                        buf.len(),
                        &mut written,
                        &mut required,
                    )
                },
                SidereonStatus::Ok
            );
            serde_json::from_slice::<serde_json::Value>(&buf).unwrap()
        };

        struct TestCase {
            err: RtkWideLaneFixedArcError,
            expected_status: SidereonStatus,
            expected_kind: &'static str,
            expected_nested_kind: Option<&'static str>,
        }

        let cases = vec![
            TestCase {
                err: RtkWideLaneFixedArcError::UnsupportedMultiGnss,
                expected_status: SidereonStatus::InvalidArgument,
                expected_kind: "unsupported_multi_gnss",
                expected_nested_kind: None,
            },
            TestCase {
                err: RtkWideLaneFixedArcError::WideLane(RtkWideLaneArcError::EmptyEpochs),
                expected_status: SidereonStatus::InvalidArgument,
                expected_kind: "wide_lane",
                expected_nested_kind: Some("empty_epochs"),
            },
            TestCase {
                err: RtkWideLaneFixedArcError::WideLane(RtkWideLaneArcError::Reference(
                    DoubleDifferenceError::TooFewCommonSatellites {
                        count: 1,
                        minimum: 2,
                    },
                )),
                expected_status: SidereonStatus::Solve,
                expected_kind: "wide_lane",
                expected_nested_kind: Some("reference"),
            },
            TestCase {
                err: RtkWideLaneFixedArcError::WideLane(RtkWideLaneArcError::WideLane(
                    WideLaneError::InvalidInput {
                        field: "options",
                        reason: "bad wl input",
                    },
                )),
                expected_status: SidereonStatus::InvalidArgument,
                expected_kind: "wide_lane",
                expected_nested_kind: Some("wide_lane"),
            },
            TestCase {
                err: RtkWideLaneFixedArcError::IonosphereFree(
                    RtkIonosphereFreeArcError::EmptyEpochs,
                ),
                expected_status: SidereonStatus::InvalidArgument,
                expected_kind: "ionosphere_free",
                expected_nested_kind: Some("empty_epochs"),
            },
            TestCase {
                err: RtkWideLaneFixedArcError::IonosphereFree(
                    RtkIonosphereFreeArcError::Reference(
                        DoubleDifferenceError::ReferenceSatelliteMissing("G01".to_string()),
                    ),
                ),
                expected_status: SidereonStatus::Solve,
                expected_kind: "ionosphere_free",
                expected_nested_kind: Some("reference"),
            },
            TestCase {
                err: RtkWideLaneFixedArcError::IonosphereFree(
                    RtkIonosphereFreeArcError::IonosphereFree(
                        IonosphereFreeBaselineError::InvalidInput {
                            field: "setup",
                            reason: "bad if input",
                        },
                    ),
                ),
                expected_status: SidereonStatus::InvalidArgument,
                expected_kind: "ionosphere_free",
                expected_nested_kind: Some("ionosphere_free"),
            },
            TestCase {
                err: RtkWideLaneFixedArcError::Static(RtkStaticArcError::Float(
                    FloatSolveError::SingularGeometry,
                )),
                expected_status: SidereonStatus::Solve,
                expected_kind: "static",
                expected_nested_kind: Some("float"),
            },
            TestCase {
                err: RtkWideLaneFixedArcError::Sequential(RtkArcError::EmptyEpochs),
                expected_status: SidereonStatus::Solve,
                expected_kind: "sequential",
                expected_nested_kind: Some("empty_epochs"),
            },
        ];

        for case in cases {
            let status = map_rtk_wide_lane_fixed_arc_error("test_wl_fixed", &case.err);
            assert_eq!(status, case.expected_status);

            let mut info = SidereonEngineErrorInfo {
                family: SidereonEngineErrorFamily::Unknown,
                payload_len: 0,
            };
            assert_eq!(
                unsafe { sidereon_last_engine_error_info(&mut info) },
                SidereonStatus::Ok
            );
            assert_eq!(info.family, SidereonEngineErrorFamily::Rtk);

            let payload = read_payload();
            assert_eq!(payload["schema_version"], 1);
            assert_eq!(payload["family"], "rtk");
            assert_eq!(payload["operation"], "test_wl_fixed");
            assert_eq!(payload["error"]["kind"], case.expected_kind);

            if let Some(nested_kind) = case.expected_nested_kind {
                assert_eq!(payload["error"]["fields"]["cause"]["kind"], nested_kind);
            }
        }
    }

    #[test]
    fn rtk_rinex_and_combinations_error_mapping_variants() {
        use crate::engine_error::sidereon_last_engine_error_payload;
        use sidereon_core::rtk::DoubleDifferenceError;
        use sidereon_core::rtk_filter::{
            IonosphereFreeBaselineError, RtkIonosphereFreeArcError, RtkRinexArcError,
            RtkWideLaneArcError, WideLaneError,
        };

        let read_payload = || {
            let mut written = 0;
            let mut required = 0;
            assert_eq!(
                unsafe {
                    sidereon_last_engine_error_payload(
                        ptr::null_mut(),
                        0,
                        &mut written,
                        &mut required,
                    )
                },
                SidereonStatus::Ok
            );
            let mut buf = vec![0u8; required];
            assert_eq!(
                unsafe {
                    sidereon_last_engine_error_payload(
                        buf.as_mut_ptr(),
                        buf.len(),
                        &mut written,
                        &mut required,
                    )
                },
                SidereonStatus::Ok
            );
            serde_json::from_slice::<serde_json::Value>(&buf).unwrap()
        };

        // 1. RINEX Arc errors
        let rinex_cases = vec![
            (
                RtkRinexArcError::InvalidInput {
                    field: "min_common_satellites",
                    reason: "must be positive",
                },
                SidereonStatus::InvalidArgument,
                "invalid_input",
            ),
            (
                RtkRinexArcError::NoSignalPairs,
                SidereonStatus::InvalidArgument,
                "no_signal_pairs",
            ),
            (
                RtkRinexArcError::NoUsableEpochs,
                SidereonStatus::InvalidArgument,
                "no_usable_epochs",
            ),
            (
                RtkRinexArcError::Observation(sidereon_core::Error::Parse("bad obs".to_string())),
                SidereonStatus::InvalidArgument,
                "observation",
            ),
            (
                RtkRinexArcError::Observation(sidereon_core::Error::MissingGlonassChannel),
                SidereonStatus::InvalidArgument,
                "observation",
            ),
            (
                RtkRinexArcError::Ephemeris {
                    satellite_id: "G05".to_string(),
                    epoch_j2000_s: 123.456,
                    reason: "out of range".to_string(),
                },
                SidereonStatus::Solve,
                "ephemeris",
            ),
            (
                RtkRinexArcError::Ut1OutsideCoverage(
                    sidereon_core::astro::time::DegradeReason::AfterCoverage,
                ),
                SidereonStatus::Ut1OutsideCoverage,
                "ut1_outside_coverage",
            ),
        ];

        for (err, expected_status, expected_kind) in rinex_cases {
            assert_eq!(map_rtk_rinex_arc_error("test_rinex", &err), expected_status);
            let payload = read_payload();
            assert_eq!(payload["schema_version"], 1);
            assert_eq!(payload["family"], "rtk");
            assert_eq!(payload["operation"], "test_rinex");
            assert_eq!(payload["error"]["kind"], expected_kind);
            if expected_kind == "ephemeris" {
                assert_eq!(payload["error"]["fields"]["satellite_id"], "G05");
                assert_eq!(
                    payload["error"]["fields"]["epoch_j2000_s"]["bits_hex"],
                    format!("{:016x}", 123.456f64.to_bits())
                );
                assert_eq!(payload["error"]["fields"]["reason"], "out of range");
            } else if expected_kind == "ut1_outside_coverage" {
                assert_eq!(payload["error"]["fields"]["reason"], "after_coverage");
            } else if expected_kind == "observation" {
                match &err {
                    RtkRinexArcError::Observation(sidereon_core::Error::Parse(msg)) => {
                        assert_eq!(payload["error"]["fields"]["cause"]["kind"], "parse");
                        assert_eq!(
                            payload["error"]["fields"]["cause"]["fields"]["message"],
                            msg.as_str()
                        );
                    }
                    RtkRinexArcError::Observation(sidereon_core::Error::MissingGlonassChannel) => {
                        assert_eq!(
                            payload["error"]["fields"]["cause"]["kind"],
                            "missing_glonass_channel"
                        );
                    }
                    _ => {}
                }
            }
        }

        // 2. Ionosphere-free Arc errors
        let if_cases = vec![
            (
                RtkIonosphereFreeArcError::EmptyEpochs,
                SidereonStatus::InvalidArgument,
                "empty_epochs",
            ),
            (
                RtkIonosphereFreeArcError::Reference(
                    DoubleDifferenceError::TooFewCommonSatellites {
                        count: 1,
                        minimum: 2,
                    },
                ),
                SidereonStatus::Solve,
                "reference",
            ),
            (
                RtkIonosphereFreeArcError::IonosphereFree(
                    IonosphereFreeBaselineError::InvalidInput {
                        field: "options",
                        reason: "bad input",
                    },
                ),
                SidereonStatus::InvalidArgument,
                "ionosphere_free",
            ),
            (
                RtkIonosphereFreeArcError::IonosphereFree(IonosphereFreeBaselineError::NoEpochs),
                SidereonStatus::InvalidArgument,
                "ionosphere_free",
            ),
            (
                RtkIonosphereFreeArcError::IonosphereFree(
                    IonosphereFreeBaselineError::InconsistentFrequencies("G02".to_string()),
                ),
                SidereonStatus::Solve,
                "ionosphere_free",
            ),
        ];

        for (err, expected_status, expected_kind) in if_cases {
            assert_eq!(
                map_rtk_ionosphere_free_arc_error("test_if", &err),
                expected_status
            );
            let payload = read_payload();
            assert_eq!(payload["schema_version"], 1);
            assert_eq!(payload["family"], "rtk");
            assert_eq!(payload["operation"], "test_if");
            assert_eq!(payload["error"]["kind"], expected_kind);
        }

        // 3. Wide-lane Arc errors
        let wl_cases = vec![
            (
                RtkWideLaneArcError::EmptyEpochs,
                SidereonStatus::InvalidArgument,
                "empty_epochs",
            ),
            (
                RtkWideLaneArcError::Reference(DoubleDifferenceError::ReferenceSatelliteMissing(
                    "G03".to_string(),
                )),
                SidereonStatus::Solve,
                "reference",
            ),
            (
                RtkWideLaneArcError::CycleSlipPrep(
                    sidereon_core::rtk::CycleSlipPrepError::InvalidInput {
                        field: "epochs",
                        reason: "bad slip",
                    },
                ),
                SidereonStatus::Solve,
                "cycle_slip_prep",
            ),
            (
                RtkWideLaneArcError::WideLane(WideLaneError::InvalidInput {
                    field: "options",
                    reason: "bad wl",
                }),
                SidereonStatus::InvalidArgument,
                "wide_lane",
            ),
        ];

        for (err, expected_status, expected_kind) in wl_cases {
            assert_eq!(
                map_rtk_wide_lane_arc_error("test_wl", &err),
                expected_status
            );
            let payload = read_payload();
            assert_eq!(payload["schema_version"], 1);
            assert_eq!(payload["family"], "rtk");
            assert_eq!(payload["operation"], "test_wl");
            assert_eq!(payload["error"]["kind"], expected_kind);
        }
    }

    #[test]
    fn static_reference_station_producer_controls() {
        use crate::engine_error::{
            clear_engine_error, record_engine_error, sidereon_last_engine_error_info,
            sidereon_last_engine_error_payload, SidereonEngineErrorFamily, SidereonEngineErrorInfo,
        };
        use crate::rinex::{sidereon_rinex_obs_free, sidereon_rinex_obs_parse};
        use crate::sp3::{sidereon_sp3_free, sidereon_sp3_load};
        use serde_json::Value;
        use std::path::Path;

        let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
        let sp3_path = manifest_dir.join("tests/fixtures/sp3/made_up_day_20201770000_01D_05M.sp3");
        let wtzr_path =
            manifest_dir.join("tests/fixtures/obs/WTZR00DEU_R_20201770000_01D_30S_MO_120epoch.rnx");
        let algo_path = manifest_dir.join("tests/fixtures/obs/algo0010_2015001_v1_trim.rnx");
        let wtzz_path =
            manifest_dir.join("tests/fixtures/obs/WTZZ00DEU_R_20201770000_01D_30S_MO_120epoch.rnx");

        let sp3_bytes = std::fs::read(&sp3_path).expect("read sp3 fixture");
        let wtzr_bytes = std::fs::read(&wtzr_path).expect("read wtzr fixture");
        let algo_bytes = std::fs::read(&algo_path).expect("read algo fixture");
        let wtzz_bytes = std::fs::read(&wtzz_path).expect("read wtzz fixture");

        unsafe {
            let mut sp3 = ptr::null_mut();
            assert_eq!(
                sidereon_sp3_load(sp3_bytes.as_ptr(), sp3_bytes.len(), &mut sp3),
                SidereonStatus::Ok
            );
            assert!(!sp3.is_null());

            let mut base_obs = ptr::null_mut();
            assert_eq!(
                sidereon_rinex_obs_parse(wtzr_bytes.as_ptr(), wtzr_bytes.len(), &mut base_obs),
                SidereonStatus::Ok
            );
            assert!(!base_obs.is_null());

            let mut rover_algo = ptr::null_mut();
            assert_eq!(
                sidereon_rinex_obs_parse(algo_bytes.as_ptr(), algo_bytes.len(), &mut rover_algo),
                SidereonStatus::Ok
            );
            assert!(!rover_algo.is_null());

            let mut rover_wtzz = ptr::null_mut();
            assert_eq!(
                sidereon_rinex_obs_parse(wtzz_bytes.as_ptr(), wtzz_bytes.len(), &mut rover_wtzz),
                SidereonStatus::Ok
            );
            assert!(!rover_wtzz.is_null());

            let mut config = std::mem::zeroed();
            assert_eq!(
                sidereon_static_reference_station_rinex_config_init(&mut config),
                SidereonStatus::Ok
            );
            config.reference_position_m = [4075580.4851, 931853.5954, 4801569.9576];
            config.enable_code_dgnss = true;
            config.enable_carrier_rtk = true;

            // 1. Real all-modes-fail producer control with mismatched epochs (2020 vs 2015)
            clear_engine_error();
            record_engine_error(
                SidereonEngineErrorFamily::Rtk,
                "preloaded_mismatch",
                serde_json::json!({"kind": "preloaded_mismatch"}),
            );

            let mut out_sol = ptr::null_mut();
            let status = sidereon_solve_static_reference_station_rinex(
                sp3,
                base_obs,
                rover_algo,
                &config,
                &mut out_sol,
            );
            assert_eq!(status, SidereonStatus::Solve);
            assert!(out_sol.is_null());

            let mut info = SidereonEngineErrorInfo {
                family: SidereonEngineErrorFamily::None,
                payload_len: 0,
            };
            assert_eq!(
                sidereon_last_engine_error_info(&mut info),
                SidereonStatus::Ok
            );
            assert_eq!(info.family, SidereonEngineErrorFamily::StaticReference);
            assert!(info.payload_len > 0);

            let mut buf = vec![0u8; info.payload_len];
            let mut written = 0;
            let mut required = 0;
            assert_eq!(
                sidereon_last_engine_error_payload(
                    buf.as_mut_ptr(),
                    buf.len(),
                    &mut written,
                    &mut required,
                ),
                SidereonStatus::Ok
            );
            let payload: Value = serde_json::from_slice(&buf).expect("valid JSON payload");
            assert_eq!(payload["schema_version"], 1);
            assert_eq!(payload["family"], "static_reference");
            assert_eq!(
                payload["operation"],
                "sidereon_solve_static_reference_station_rinex"
            );
            assert_eq!(payload["error"]["kind"], "all_modes_failed");

            let reports = payload["error"]["fields"]["mode_reports"]
                .as_array()
                .expect("mode_reports array");
            assert_eq!(reports.len(), 2);
            assert_eq!(reports[0]["mode"], "code_dgnss");
            assert_eq!(reports[0]["status"], "failed");
            assert_eq!(reports[0]["error"]["kind"], "no_matched_code_epochs");

            assert_eq!(reports[1]["mode"], "carrier_fixed");
            assert_eq!(reports[1]["status"], "failed");
            assert_eq!(reports[1]["error"]["kind"], "carrier_arc");

            // 2. Real successful producer control clearing preloaded error and retained through free
            record_engine_error(
                SidereonEngineErrorFamily::Rtk,
                "preloaded_wtzz",
                serde_json::json!({"kind": "preloaded_wtzz"}),
            );

            // Bounded regression fixture preparation: truncate parsed WTZR and WTZZ handles to 24 epochs,
            // matching core oracle tests/static_reference_station.rs (wettzell_reference_station_static_returns_coordinate_and_covariance).
            assert!((*base_obs).inner.epochs.len() >= 24);
            (*base_obs).inner.epochs.truncate(24);
            assert_eq!((*base_obs).inner.epochs.len(), 24);

            assert!((*rover_wtzz).inner.epochs.len() >= 24);
            (*rover_wtzz).inner.epochs.truncate(24);
            assert_eq!((*rover_wtzz).inner.epochs.len(), 24);

            config.carrier.arc_options.has_max_epochs = true;
            config.carrier.arc_options.max_epochs = 24;
            config.carrier.arc_options.include_prediction_time = false;
            // Established carrier measurement model and preprocessing options aligned with core
            // oracle tests/static_reference_station.rs (simple_model, carrier_options):
            config.carrier.model.code_sigma_m = 2.0;
            config.carrier.model.phase_sigma_m = 0.01;
            config.carrier.model.sagnac = true;
            config.carrier.model.stochastic = SidereonRtkStochasticModel::Simple as u32;
            config.carrier.model.elevation_weighting = true;
            config.carrier.preprocessing.has_cycle_slip = true;
            config.carrier.preprocessing.cycle_slip = SidereonRtkCycleSlipPolicy::SplitArc as u32;
            config.carrier.float_options.position_tol_m = 1.0e-4;
            config.carrier.float_options.ambiguity_tol_m = 1.0e-4;
            config.carrier.float_options.max_iterations = 10;
            config.carrier.fixed_options.position_tol_m = 1.0e-4;
            config.carrier.fixed_options.ambiguity_tol_m = 1.0e-4;
            config.carrier.fixed_options.max_iterations = 10;
            config.carrier.fixed_options.ratio_threshold = 3.0;
            config.carrier.fixed_options.partial_ambiguity_resolution = true;
            config.carrier.fixed_options.partial_min_ambiguities = 4;

            let mut success_sol = ptr::null_mut();
            let status = sidereon_solve_static_reference_station_rinex(
                sp3,
                base_obs,
                rover_wtzz,
                &config,
                &mut success_sol,
            );
            assert_eq!(status, SidereonStatus::Ok);
            assert!(!success_sol.is_null());

            // Successful producer clears generic error slot
            assert_eq!(
                sidereon_last_engine_error_info(&mut info),
                SidereonStatus::Ok
            );
            assert_eq!(info.family, SidereonEngineErrorFamily::None);
            assert_eq!(info.payload_len, 0);

            // Free retains cleared slot
            sidereon_static_reference_station_solution_free(success_sol);
            assert_eq!(
                sidereon_last_engine_error_info(&mut info),
                SidereonStatus::Ok
            );
            assert_eq!(info.family, SidereonEngineErrorFamily::None);
            assert_eq!(info.payload_len, 0);

            sidereon_sp3_free(sp3);
            sidereon_rinex_obs_free(base_obs);
            sidereon_rinex_obs_free(rover_algo);
            sidereon_rinex_obs_free(rover_wtzz);
        }
    }

    #[test]
    fn wide_lane_fixed_rtk_arc_matches_core_static_and_sequential() {
        use std::ffi::CString;
        use std::mem::MaybeUninit;
        use std::path::PathBuf;

        let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let sp3_text = std::fs::read_to_string(
            manifest_dir.join("tests/fixtures/sp3/made_up_day_20201770000_01D_05M.sp3"),
        )
        .expect("read SP3");
        let base_text = std::fs::read_to_string(
            manifest_dir.join("tests/fixtures/obs/WTZR00DEU_R_20201770000_01D_30S_MO_120epoch.rnx"),
        )
        .expect("read WTZR");
        let rover_text = std::fs::read_to_string(
            manifest_dir.join("tests/fixtures/obs/WTZZ00DEU_R_20201770000_01D_30S_MO_120epoch.rnx"),
        )
        .expect("read WTZZ");

        let sp3 = Sp3::parse(sp3_text.as_bytes()).expect("parse SP3");
        let mut base_obs = sidereon::parse_rinex_obs(&base_text).expect("parse WTZR");
        let mut rover_obs = sidereon::parse_rinex_obs(&rover_text).expect("parse WTZZ");
        base_obs.epochs.truncate(12);
        rover_obs.epochs.truncate(12);

        let dual_opts = sidereon_core::rtk_filter::RtkRinexDualArcOptions::gps_l1_l2_cw();
        let built = build_dual_frequency_rinex_rtk_arc(&sp3, &base_obs, &rover_obs, &dual_opts)
            .expect("build dual arc");
        let base_m = base_obs.header.approx_position_m.expect("WTZR approx pos");

        struct EpochStorage {
            sort_key: Option<CString>,
            _sat_strs: Vec<CString>,
            _base_amb_strs: Vec<CString>,
            _rover_amb_strs: Vec<CString>,
            _pos_sat_strs: Vec<CString>,
            _base_pos_sat_strs: Vec<CString>,
            _rover_pos_sat_strs: Vec<CString>,
            observations: Vec<SidereonRtkDualFrequencySatelliteObservation>,
            sat_pos: Vec<SidereonRtkArcPositionEntry>,
            base_sat_pos: Vec<SidereonRtkArcPositionEntry>,
            rover_sat_pos: Vec<SidereonRtkArcPositionEntry>,
            gap_epoch: Option<Box<SidereonExactEpoch>>,
            pred_epoch: Option<Box<SidereonExactEpoch>>,
        }
        let mut storage = Vec::with_capacity(built.epochs.len());
        for ep in &built.epochs {
            let sort_key = ep
                .epoch_sort_key
                .as_ref()
                .map(|s| CString::new(s.as_str()).unwrap());
            let sat_strs: Vec<CString> = ep
                .observations
                .iter()
                .map(|o| CString::new(o.satellite_id.as_str()).unwrap())
                .collect();
            let base_amb_strs: Vec<CString> = ep
                .observations
                .iter()
                .map(|o| CString::new(o.base.ambiguity_id.as_str()).unwrap())
                .collect();
            let rover_amb_strs: Vec<CString> = ep
                .observations
                .iter()
                .map(|o| CString::new(o.rover.ambiguity_id.as_str()).unwrap())
                .collect();
            let pos_sat_strs: Vec<CString> = ep
                .satellite_positions_m
                .keys()
                .map(|k| CString::new(k.as_str()).unwrap())
                .collect();
            let base_pos_sat_strs: Vec<CString> = ep
                .base_satellite_positions_m
                .keys()
                .map(|k| CString::new(k.as_str()).unwrap())
                .collect();
            let rover_pos_sat_strs: Vec<CString> = ep
                .rover_satellite_positions_m
                .keys()
                .map(|k| CString::new(k.as_str()).unwrap())
                .collect();
            let observations: Vec<_> = ep
                .observations
                .iter()
                .enumerate()
                .map(|(i, o)| SidereonRtkDualFrequencySatelliteObservation {
                    sat_id: sat_strs[i].as_ptr(),
                    base: SidereonRtkDualFrequencyObservation {
                        ambiguity_id: base_amb_strs[i].as_ptr(),
                        p1_m: o.base.p1_m,
                        p2_m: o.base.p2_m,
                        phi1_cycles: o.base.phi1_cycles,
                        phi2_cycles: o.base.phi2_cycles,
                        f1_hz: o.base.f1_hz,
                        f2_hz: o.base.f2_hz,
                        has_lli1: o.base.lli1.is_some(),
                        lli1: o.base.lli1.unwrap_or(0),
                        has_lli2: o.base.lli2.is_some(),
                        lli2: o.base.lli2.unwrap_or(0),
                    },
                    rover: SidereonRtkDualFrequencyObservation {
                        ambiguity_id: rover_amb_strs[i].as_ptr(),
                        p1_m: o.rover.p1_m,
                        p2_m: o.rover.p2_m,
                        phi1_cycles: o.rover.phi1_cycles,
                        phi2_cycles: o.rover.phi2_cycles,
                        f1_hz: o.rover.f1_hz,
                        f2_hz: o.rover.f2_hz,
                        has_lli1: o.rover.lli1.is_some(),
                        lli1: o.rover.lli1.unwrap_or(0),
                        has_lli2: o.rover.lli2.is_some(),
                        lli2: o.rover.lli2.unwrap_or(0),
                    },
                })
                .collect();
            let sat_pos: Vec<_> = ep
                .satellite_positions_m
                .values()
                .zip(&pos_sat_strs)
                .map(|(&pos, s)| SidereonRtkArcPositionEntry {
                    id: s.as_ptr(),
                    pos,
                })
                .collect();
            let base_sat_pos: Vec<_> = ep
                .base_satellite_positions_m
                .values()
                .zip(&base_pos_sat_strs)
                .map(|(&pos, s)| SidereonRtkArcPositionEntry {
                    id: s.as_ptr(),
                    pos,
                })
                .collect();
            let rover_sat_pos: Vec<_> = ep
                .rover_satellite_positions_m
                .values()
                .zip(&rover_pos_sat_strs)
                .map(|(&pos, s)| SidereonRtkArcPositionEntry {
                    id: s.as_ptr(),
                    pos,
                })
                .collect();
            let gap_epoch = ep
                .gap_epoch
                .map(|inner| Box::new(SidereonExactEpoch { inner }));
            let pred_epoch = ep
                .prediction_epoch
                .map(|inner| Box::new(SidereonExactEpoch { inner }));
            storage.push(EpochStorage {
                sort_key,
                _sat_strs: sat_strs,
                _base_amb_strs: base_amb_strs,
                _rover_amb_strs: rover_amb_strs,
                _pos_sat_strs: pos_sat_strs,
                _base_pos_sat_strs: base_pos_sat_strs,
                _rover_pos_sat_strs: rover_pos_sat_strs,
                observations,
                sat_pos,
                base_sat_pos,
                rover_sat_pos,
                gap_epoch,
                pred_epoch,
            });
        }
        let c_epochs_v2: Vec<SidereonRtkDualFrequencyArcEpochV2> = built
            .epochs
            .iter()
            .zip(&storage)
            .map(|(ep, st)| SidereonRtkDualFrequencyArcEpochV2 {
                legacy: SidereonRtkDualFrequencyArcEpoch {
                    jd_whole: ep.jd_whole,
                    jd_fraction: ep.jd_fraction,
                    epoch_sort_key: st.sort_key.as_ref().map_or(ptr::null(), |s| s.as_ptr()),
                    has_gap_time_s: ep.gap_time_s.is_some(),
                    gap_time_s: ep.gap_time_s.unwrap_or(0.0),
                    observations: st.observations.as_ptr(),
                    observation_count: st.observations.len(),
                    satellite_positions: st.sat_pos.as_ptr(),
                    satellite_position_count: st.sat_pos.len(),
                    base_satellite_positions: if st.base_sat_pos.is_empty() {
                        ptr::null()
                    } else {
                        st.base_sat_pos.as_ptr()
                    },
                    base_satellite_position_count: st.base_sat_pos.len(),
                    rover_satellite_positions: if st.rover_sat_pos.is_empty() {
                        ptr::null()
                    } else {
                        st.rover_sat_pos.as_ptr()
                    },
                    rover_satellite_position_count: st.rover_sat_pos.len(),
                    has_velocity_mps: ep.velocity_mps.is_some(),
                    velocity_mps: ep.velocity_mps.unwrap_or([0.0; 3]),
                    has_prediction_time: ep.prediction_time_s.is_some(),
                    prediction_time_s: ep.prediction_time_s.unwrap_or(0.0),
                },
                has_gap_epoch: st.gap_epoch.is_some(),
                gap_epoch: st
                    .gap_epoch
                    .as_deref()
                    .map_or(ptr::null(), |e| e as *const SidereonExactEpoch),
                has_prediction_epoch: st.pred_epoch.is_some(),
                prediction_epoch: st
                    .pred_epoch
                    .as_deref()
                    .map_or(ptr::null(), |e| e as *const SidereonExactEpoch),
            })
            .collect();
        let _keep_alive = &storage;

        unsafe {
            let mut cfg = MaybeUninit::<SidereonRtkWideLaneFixedArcConfig>::uninit();
            assert_eq!(
                sidereon_rtk_wide_lane_fixed_arc_config_init(cfg.as_mut_ptr()),
                SidereonStatus::Ok
            );
            let mut cfg = cfg.assume_init();
            cfg.wide_lane.base_m = base_m;
            cfg.ionosphere_free.base_m = base_m;
            cfg.static_config.arc.base_m = base_m;
            cfg.sequential_config.base_m = base_m;
            cfg.static_config.arc.model.code_sigma_m = 2.0;
            cfg.static_config.arc.model.phase_sigma_m = 0.01;
            cfg.sequential_config.model.code_sigma_m = 2.0;
            cfg.sequential_config.model.phase_sigma_m = 0.01;

            // A satellite twice in one epoch is refused before any step.
            let doubled: Vec<_> = storage[0]
                .observations
                .iter()
                .chain(&storage[0].observations[..1])
                .copied()
                .collect();
            let mut epochs = c_epochs_v2.clone();
            epochs[0].legacy.observations = doubled.as_ptr();
            epochs[0].legacy.observation_count = doubled.len();
            let (mut fixed, mut wide, mut free) =
                (ptr::null_mut(), ptr::null_mut(), ptr::null_mut());
            let (epoch_ptr, count) = (epochs.as_ptr(), epochs.len());
            for status in [
                sidereon_solve_wide_lane_fixed_rtk_arc_v2(epoch_ptr, count, &cfg, &mut fixed),
                sidereon_fix_wide_lane_rtk_arc_v2(epoch_ptr, count, &cfg.wide_lane, &mut wide),
                sidereon_prepare_ionosphere_free_rtk_arc_v2(
                    epoch_ptr,
                    count,
                    ptr::null(),
                    0,
                    &cfg.ionosphere_free,
                    &mut free,
                ),
            ] {
                assert_eq!(status, SidereonStatus::InvalidArgument);
                let text = crate::source_positioning_tests::last_message();
                assert!(text.contains("twice in one epoch"), "{text}");
            }
            assert!(fixed.is_null() && wide.is_null() && free.is_null());

            // 1. Static branch
            cfg.solve_branch = SidereonRtkWideLaneFixedArcSolveBranch::Static as u32;
            let core_static_cfg =
                rtk_wide_lane_fixed_arc_config_from_c("test", &cfg).expect("core static cfg");
            let expected_static = solve_wide_lane_fixed_rtk_arc(&built.epochs, &core_static_cfg)
                .expect("core static solve");
            let mut c_static_sol: *mut SidereonRtkWideLaneFixedArcSolution = ptr::null_mut();
            assert_eq!(
                sidereon_solve_wide_lane_fixed_rtk_arc_v2(
                    c_epochs_v2.as_ptr(),
                    c_epochs_v2.len(),
                    &cfg,
                    &mut c_static_sol,
                ),
                SidereonStatus::Ok
            );
            let mut branch = 99u32;
            assert_eq!(
                sidereon_rtk_wide_lane_fixed_arc_solution_branch(c_static_sol, &mut branch),
                SidereonStatus::Ok
            );
            assert_eq!(
                branch,
                SidereonRtkWideLaneFixedArcSolveBranch::Static as u32
            );
            let mut md = MaybeUninit::<SidereonRtkWideLaneFixedArcMetadata>::uninit();
            assert_eq!(
                sidereon_rtk_wide_lane_fixed_arc_solution_metadata(c_static_sol, md.as_mut_ptr()),
                SidereonStatus::Ok
            );
            let md = md.assume_init();
            assert_eq!(
                md.integer_method,
                SidereonRtkWideLaneFixedArcIntegerMethod::WideLaneNarrowLaneLambda as u32
            );
            let mut has_static = false;
            let mut static_handle: *mut SidereonRtkStaticArcSolution = ptr::null_mut();
            assert_eq!(
                sidereon_rtk_wide_lane_fixed_arc_solution_static(
                    c_static_sol,
                    &mut has_static,
                    &mut static_handle,
                ),
                SidereonStatus::Ok
            );
            assert!(has_static && !static_handle.is_null());
            let mut has_seq = true;
            let mut seq_handle: *mut SidereonRtkArcSolution = ptr::null_mut();
            assert_eq!(
                sidereon_rtk_wide_lane_fixed_arc_solution_sequential(
                    c_static_sol,
                    &mut has_seq,
                    &mut seq_handle,
                ),
                SidereonStatus::Ok
            );
            assert!(!has_seq && seq_handle.is_null());
            if let RtkWideLaneFixedArcSolution::Static(exp) = &expected_static {
                assert_eq!(
                    (*static_handle)
                        .inner
                        .float_solution
                        .baseline_m
                        .map(f64::to_bits),
                    exp.solution.float_solution.baseline_m.map(f64::to_bits)
                );
                assert_eq!(
                    (*static_handle)
                        .inner
                        .fixed_solution
                        .fixed_solution
                        .baseline_m
                        .map(f64::to_bits),
                    exp.solution
                        .fixed_solution
                        .fixed_solution
                        .baseline_m
                        .map(f64::to_bits)
                );
            } else {
                panic!("expected static branch");
            }
            let mut wl_handle: *mut SidereonRtkWideLaneArcSolution = ptr::null_mut();
            let mut if_handle: *mut SidereonRtkIonosphereFreeArcSolution = ptr::null_mut();
            assert_eq!(
                sidereon_rtk_wide_lane_fixed_arc_solution_wide_lane(c_static_sol, &mut wl_handle),
                SidereonStatus::Ok
            );
            assert_eq!(
                sidereon_rtk_wide_lane_fixed_arc_solution_ionosphere_free(
                    c_static_sol,
                    &mut if_handle
                ),
                SidereonStatus::Ok
            );
            sidereon_rtk_wide_lane_arc_solution_free(wl_handle);
            sidereon_rtk_ionosphere_free_arc_solution_free(if_handle);
            sidereon_rtk_static_arc_solution_free(static_handle);
            sidereon_rtk_wide_lane_fixed_arc_solution_free(c_static_sol);

            // 2. Sequential branch
            cfg.solve_branch = SidereonRtkWideLaneFixedArcSolveBranch::Sequential as u32;
            let core_seq_cfg =
                rtk_wide_lane_fixed_arc_config_from_c("test", &cfg).expect("core seq cfg");
            let expected_seq = solve_wide_lane_fixed_rtk_arc(&built.epochs, &core_seq_cfg)
                .expect("core sequential solve");
            let mut c_seq_sol: *mut SidereonRtkWideLaneFixedArcSolution = ptr::null_mut();
            assert_eq!(
                sidereon_solve_wide_lane_fixed_rtk_arc_v2(
                    c_epochs_v2.as_ptr(),
                    c_epochs_v2.len(),
                    &cfg,
                    &mut c_seq_sol,
                ),
                SidereonStatus::Ok
            );
            assert_eq!(
                sidereon_rtk_wide_lane_fixed_arc_solution_branch(c_seq_sol, &mut branch),
                SidereonStatus::Ok
            );
            assert_eq!(
                branch,
                SidereonRtkWideLaneFixedArcSolveBranch::Sequential as u32
            );
            let mut md_seq = MaybeUninit::<SidereonRtkWideLaneFixedArcMetadata>::uninit();
            assert_eq!(
                sidereon_rtk_wide_lane_fixed_arc_solution_metadata(c_seq_sol, md_seq.as_mut_ptr()),
                SidereonStatus::Ok
            );
            let md_seq = md_seq.assume_init();
            assert_eq!(
                md_seq.integer_method,
                SidereonRtkWideLaneFixedArcIntegerMethod::WideLaneNarrowLaneSequential as u32
            );
            assert_eq!(
                sidereon_rtk_wide_lane_fixed_arc_solution_sequential(
                    c_seq_sol,
                    &mut has_seq,
                    &mut seq_handle,
                ),
                SidereonStatus::Ok
            );
            assert!(has_seq && !seq_handle.is_null());
            if let RtkWideLaneFixedArcSolution::Sequential(exp) = &expected_seq {
                assert_eq!((*seq_handle).inner.epochs.len(), exp.solution.epochs.len());
                for (g, e) in (*seq_handle).inner.epochs.iter().zip(&exp.solution.epochs) {
                    assert_eq!(
                        g.reported_baseline_m.map(f64::to_bits),
                        e.reported_baseline_m.map(f64::to_bits)
                    );
                }
            } else {
                panic!("expected sequential branch");
            }
            sidereon_rtk_arc_solution_free(seq_handle);
            sidereon_rtk_wide_lane_fixed_arc_solution_free(c_seq_sol);
        }
    }
}
