//! The steps of an RTK baseline one by one: elevation mask, reference
//! satellites, code smoothing, cycle slips, double differences and the filter
//! that takes one epoch at a time.

use super::*;
use crate::geometry_source::write_list;
use crate::rtk::{
    default_rtk_arc_update_options_value, default_rtk_measurement_model, rtk_arc_split_arc_to_c,
};
use crate::solve::{rtk_arc_observations_from_c, rtk_epochs_from_c};
use sidereon_core::rtk::{
    self as core, BaselineReferenceSelection, CodeSmoothingEpoch, CodeSmoothingObservation,
    CycleSlipPrepError, CycleSlipReceiver, DoubleDifferenceError, DualCycleSlipEpoch,
    DualCycleSlipObservation, ReferenceSelection,
};
use sidereon_core::rtk_filter::{
    update_epoch, EpochUpdate, FilterState, FilterStateValidationError, IntegerSearchMeta,
    ResidualComponentKind, UpdateError,
};

/// The observations of one epoch at the base and at the rover.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtkObservationEpoch {
    /// Pointer to base_count observations of the base.
    pub base: *const SidereonRtkArcObservation,
    /// Number of base observations.
    pub base_count: usize,
    /// Pointer to rover_count observations of the rover.
    pub rover: *const SidereonRtkArcObservation,
    /// Number of rover observations.
    pub rover_count: usize,
}

/// The satellite positions of one epoch.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtkPositionEpoch {
    /// Pointer to position_count satellite positions, Earth-fixed meters.
    pub positions: *const SidereonRtkArcPositionEntry,
    /// Number of positions.
    pub position_count: usize,
}

/// The satellites one epoch offers as reference, with their positions.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtkReferenceEpoch {
    /// Pointer to satellite_count tokens of the satellites base and rover share.
    pub satellites: *const *const c_char,
    /// Number of tokens.
    pub satellite_count: usize,
    /// Pointer to position_count satellite positions, Earth-fixed meters.
    pub positions: *const SidereonRtkArcPositionEntry,
    /// Number of positions.
    pub position_count: usize,
}

/// The reference satellite of one constellation.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtkReferenceSatellite {
    /// SidereonGnssSystem code.
    pub system: u32,
    /// Satellite token.
    pub sat_id: SidereonSatelliteToken,
}

/// One dual-frequency observation of a receiver.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtkDualCycleSlipObservation {
    /// Satellite token.
    pub sat_id: *const c_char,
    /// Codes, phases, frequencies and loss-of-lock indicators.
    pub observation: SidereonRtkDualFrequencyObservation,
}

/// The dual-frequency observations of one epoch at the base and at the rover.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtkDualObservationEpoch {
    /// Text that orders the epochs.
    pub epoch_sort_key: *const c_char,
    /// Whether gap_time_s carries a value.
    pub has_gap_time_s: bool,
    /// Time in seconds on any one scale, for the length of a gap.
    pub gap_time_s: f64,
    /// Exact instant for the length of a gap, or NULL.
    pub gap_epoch: *const SidereonExactEpoch,
    /// Pointer to base_count observations of the base.
    pub base: *const SidereonRtkDualCycleSlipObservation,
    /// Number of base observations.
    pub base_count: usize,
    /// Pointer to rover_count observations of the rover.
    pub rover: *const SidereonRtkDualCycleSlipObservation,
    /// Number of rover observations.
    pub rover_count: usize,
}

/// One dual-frequency observation after the cycle slips were handled.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtkDualCycleSlipObservationOut {
    /// Satellite token.
    pub sat_id: SidereonSatelliteToken,
    /// Codes, phases, frequencies, loss-of-lock indicators and ambiguity id.
    pub observation: SidereonRtkDualFrequencyObservationOut,
}

/// The elevation of one satellite, in any unit that all entries share.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtkSatelliteElevation {
    /// Satellite token.
    pub sat_id: *const c_char,
    /// Elevation.
    pub elevation: f64,
}

/// One double difference of code and phase.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtkDoubleDifference {
    /// Satellite token.
    pub sat_id: SidereonSatelliteToken,
    /// Token of the reference satellite.
    pub reference_sat_id: SidereonSatelliteToken,
    /// Ambiguity id of the double difference.
    pub ambiguity_id: SidereonRtkId,
    /// Code, meters.
    pub code_m: f64,
    /// Phase, meters.
    pub phase_m: f64,
}

/// The reference ambiguity of one constellation in a baseline filter.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtkFilterReference {
    /// SidereonGnssSystem code.
    pub system: u32,
    /// Single-difference ambiguity id of the reference satellite.
    pub ambiguity_id: *const c_char,
}

/// The reference ambiguity of one constellation in the state of a filter.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtkFilterReferenceOut {
    /// SidereonGnssSystem code.
    pub system: u32,
    /// Single-difference ambiguity id of the reference satellite.
    pub ambiguity_id: SidereonRtkId,
}

/// The state of a baseline filter in full, to continue a filter from it.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtkFilterState {
    /// Version of the layout of the state, that of SidereonRtkFilterStateInfo. An update
    /// refuses a state of another version.
    pub version: u16,
    /// Pointer to reference_count reference ambiguities.
    pub references: *const SidereonRtkFilterReference,
    /// Number of reference ambiguities.
    pub reference_count: usize,
    /// Rover minus base, Earth-fixed meters.
    pub baseline_m: [f64; 3],
    /// Pointer to ambiguity_count single-difference ambiguities, meters, in the
    /// order of the information matrix.
    pub ambiguities: *const SidereonRtkFloatMapEntry,
    /// Number of ambiguities.
    pub ambiguity_count: usize,
    /// Pointer to the information matrix, row by row; its dimension is
    /// 3 + ambiguity_count.
    pub information: *const f64,
    /// Number of values of information.
    pub information_count: usize,
    /// Prior standard deviation of a new ambiguity, meters.
    pub ambiguity_prior_sigma_m: f64,
    /// Number of epochs the filter has taken.
    pub epoch_count: usize,
    /// Pointer to fixed_count held ambiguities.
    pub fixed: *const SidereonRtkHeldAmbiguity,
    /// Number of held ambiguities.
    pub fixed_count: usize,
}

/// One integer ambiguity a filter holds.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtkHeldAmbiguity {
    /// Ambiguity id of the double difference.
    pub id: *const c_char,
    /// Integer, cycles.
    pub cycles: i64,
    /// Whether value_m carries a value.
    pub has_value_m: bool,
    /// Held value, meters.
    pub value_m: f64,
}

/// One integer ambiguity in the state of a filter.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtkHeldAmbiguityOut {
    /// Ambiguity id of the double difference.
    pub id: SidereonRtkId,
    /// Integer, cycles.
    pub cycles: i64,
    /// Whether value_m carries a value.
    pub has_value_m: bool,
    /// Held value, meters.
    pub value_m: f64,
}

/// The numbers of the state of a baseline filter. The lists have accessors.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtkFilterStateInfo {
    /// Version of the layout of the state.
    pub version: u16,
    /// Rover minus base, Earth-fixed meters, with the ambiguities not fixed.
    pub baseline_m: [f64; 3],
    /// Prior standard deviation of a new ambiguity, meters.
    pub ambiguity_prior_sigma_m: f64,
    /// Number of epochs the filter has taken.
    pub epoch_count: usize,
    /// Number of reference ambiguities.
    pub reference_count: usize,
    /// Number of single-difference ambiguities.
    pub ambiguity_count: usize,
    /// Number of held ambiguities.
    pub fixed_count: usize,
}

/// What an update of a baseline filter reads beside the epoch. Initialize it
/// with sidereon_rtk_filter_update_config_init.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtkFilterUpdateConfig {
    /// Position of the base, Earth-fixed meters.
    pub base_ecef_m: [f64; 3],
    /// Measurement model.
    pub model: SidereonRtkMeasurementModel,
    /// Pointer to wavelength_count carrier wavelengths, meters, by ambiguity id
    /// of the single difference.
    pub wavelengths_m: *const SidereonRtkFloatMapEntry,
    /// Number of wavelengths.
    pub wavelength_count: usize,
    /// Pointer to offset_count offsets, meters, by ambiguity id of the single
    /// difference.
    pub offsets_m: *const SidereonRtkFloatMapEntry,
    /// Number of offsets.
    pub offset_count: usize,
    /// Controls of the update.
    pub options: SidereonRtkArcUpdateOptions,
}

/// The numbers of one update of a baseline filter. The lists have accessors.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtkFilterUpdateInfo {
    /// Reported baseline, Earth-fixed meters. With an accepted integer search
    /// it is the baseline with those integers held; the state of the filter
    /// keeps the other one.
    pub reported_baseline_m: [f64; 3],
    /// Whether the ambiguities were estimated again with the integers held.
    pub has_reported_ambiguities: bool,
    /// Ratio of the integer search, 0 without a search.
    pub integer_ratio: f64,
    /// Whether the filter holds any integer after this update.
    pub integer_fixed: bool,
    /// Whether an integer search ran.
    pub has_search: bool,
    /// Number of ambiguities fixed in this epoch.
    pub newly_fixed_count: usize,
    /// Number of ambiguities held after this epoch.
    pub fixed_count: usize,
    /// Number of residual rows; none unless the options ask for them.
    pub residual_count: usize,
    /// Observability of this epoch.
    pub geometry_quality: SidereonGeometryQuality,
}

/// The numbers of an integer search. Counts belong to the lists of
/// sidereon_rtk_filter_update_search_ids.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtkIntegerSearch {
    /// Verdict of the search.
    pub integer_status: SidereonRtkIntegerStatus,
    /// Whether integer_ratio carries a value.
    pub has_integer_ratio: bool,
    /// Second-best score over best score.
    pub integer_ratio: f64,
    /// Whether integer_best_score carries a value.
    pub has_integer_best_score: bool,
    /// Best score.
    pub integer_best_score: f64,
    /// Whether integer_second_best_score carries a value.
    pub has_integer_second_best_score: bool,
    /// Second-best score.
    pub integer_second_best_score: f64,
    /// Number of candidates.
    pub integer_candidates: usize,
    /// Whether the search may fix a part of the ambiguities.
    pub partial_enabled: bool,
    /// Whether it fixed a part of them.
    pub partial_fixed: bool,
    /// Whether subsets_evaluated carries a value.
    pub has_subsets_evaluated: bool,
    /// Number of subsets the search for a part evaluated.
    pub subsets_evaluated: usize,
}

/// One residual row of an RTK solve.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtkResidual {
    /// Index of the epoch.
    pub epoch_index: usize,
    /// Satellite token.
    pub sat_id: SidereonSatelliteToken,
    /// Token of the reference satellite.
    pub reference_sat_id: SidereonSatelliteToken,
    /// Ambiguity id of the double difference.
    pub ambiguity_id: SidereonRtkId,
    /// Code residual, meters.
    pub code_m: f64,
    /// Phase residual, meters.
    pub phase_m: f64,
    /// Standard deviation of the code, meters.
    pub code_sigma_m: f64,
    /// Standard deviation of the phase, meters.
    pub phase_sigma_m: f64,
    /// Code residual over its standard deviation.
    pub code_normalized: f64,
    /// Phase residual over its standard deviation.
    pub phase_normalized: f64,
}

/// One observation that the check of the residuals took out of a fixed solve.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtkResidualOutlier {
    /// Index of the epoch.
    pub epoch_index: usize,
    /// Satellite token.
    pub sat_id: SidereonSatelliteToken,
    /// Token of the reference satellite.
    pub reference_sat_id: SidereonSatelliteToken,
    /// Ambiguity id of the double difference.
    pub ambiguity_id: SidereonRtkId,
    /// Whether the phase stood out; false for the code.
    pub is_phase: bool,
    /// Residual, meters.
    pub residual_m: f64,
    /// Standard deviation, meters.
    pub sigma_m: f64,
    /// Residual over its standard deviation.
    pub normalized_residual: f64,
    /// Limit it exceeded.
    pub threshold_sigma: f64,
}

/// What the check of the residuals of a fixed solve did.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtkResidualValidation {
    /// Whether the check was asked for. Without it the other fields are 0.
    pub checked: bool,
    /// Limit in standard deviations.
    pub threshold_sigma: f64,
    /// Most satellites it may take out.
    pub max_exclusions: usize,
    /// Number of observations it took out.
    pub exclusion_count: usize,
}

/// The satellites above an elevation mask. Release it with
/// sidereon_rtk_elevation_mask_result_free.
pub struct SidereonRtkElevationMaskResult {
    inner: core::ElevationMaskResult,
}

/// Epochs after the code was smoothed or the cycle slips were handled. Release
/// it with sidereon_rtk_prepared_epochs_free.
pub struct SidereonRtkPreparedEpochs {
    epochs: Vec<CodeSmoothingEpoch>,
    dropped: Vec<String>,
    split_arcs: Vec<CycleSlipSplitArc>,
}

/// Dual-frequency epochs after the cycle slips were handled. Release it with
/// sidereon_rtk_prepared_dual_epochs_free.
pub struct SidereonRtkPreparedDualEpochs {
    inner: core::DualCycleSlipPrepResult,
}

/// The double differences of one epoch. Release it with
/// sidereon_rtk_double_differences_free.
pub struct SidereonRtkDoubleDifferences {
    inner: core::DoubleDifferenceResult,
}

/// A baseline filter that takes one epoch at a time. Create it with
/// sidereon_rtk_filter_new or sidereon_rtk_filter_from_state and release it
/// with sidereon_rtk_filter_free.
pub struct SidereonRtkFilter {
    state: FilterState,
}

/// The result of one update of a baseline filter. Release it with
/// sidereon_rtk_filter_update_free.
pub struct SidereonRtkFilterUpdate {
    inner: EpochUpdate,
}

fn rtk_id_checked(fn_name: &str, id: &str) -> Result<SidereonRtkId, SidereonStatus> {
    if id.len() > MAX_RTK_ID_BYTES {
        return Err(extra_invalid_arg(
            fn_name,
            format!("the ambiguity id {id} is longer than {MAX_RTK_ID_BYTES} bytes"),
        ));
    }
    Ok(rtk_id_token(id))
}

/// The ids of a result, or the status where one does not fit.
fn check_ids<'a>(
    fn_name: &str,
    ids: impl IntoIterator<Item = &'a String>,
) -> Result<(), SidereonStatus> {
    ids.into_iter()
        .try_for_each(|id| rtk_id_checked(fn_name, id).map(|_| ()))
}

fn tokens(ids: &[String]) -> Vec<SidereonSatelliteToken> {
    ids.iter().map(|id| satellite_token_from_text(id)).collect()
}

fn rtk_ids(ids: &[String]) -> Vec<SidereonRtkId> {
    ids.iter().map(|id| rtk_id_token(id)).collect()
}

fn system_code(letter: &str) -> u32 {
    letter
        .chars()
        .next()
        .and_then(GnssSystem::from_letter)
        .map_or(0, |system| gnss_system_to_c(system) as u32)
}

fn map_double_difference_error(fn_name: &str, error: &DoubleDifferenceError) -> SidereonStatus {
    use DoubleDifferenceError as E;
    crate::engine_error::record_engine_error(
        SidereonEngineErrorFamily::Rtk,
        fn_name,
        crate::engine_error::double_difference_error_value(error),
    );
    set_last_error(format!("{fn_name}: {error:?}"));
    match error {
        E::TooFewCommonSatellites { .. } | E::NoCommonReferenceSatellite(_) => {
            SidereonStatus::Solve
        }
        _ => SidereonStatus::InvalidArgument,
    }
}

fn map_cycle_slip_error(fn_name: &str, error: &CycleSlipPrepError) -> SidereonStatus {
    crate::engine_error::record_engine_error(
        SidereonEngineErrorFamily::Rtk,
        fn_name,
        crate::engine_error::cycle_slip_error_value(error),
    );
    set_last_error(format!("{fn_name}: {error:?}"));
    match error {
        CycleSlipPrepError::InvalidInput { .. } => SidereonStatus::InvalidArgument,
        CycleSlipPrepError::CycleSlipDetected { .. } => SidereonStatus::Solve,
    }
}

fn map_filter_state_error(fn_name: &str, error: &FilterStateValidationError) -> SidereonStatus {
    crate::engine_error::record_engine_error(
        SidereonEngineErrorFamily::Rtk,
        fn_name,
        crate::engine_error::filter_state_error_value(error),
    );
    set_last_error(format!("{fn_name}: {error}"));
    SidereonStatus::InvalidArgument
}

fn map_update_error(fn_name: &str, error: &UpdateError) -> SidereonStatus {
    use UpdateError as E;
    crate::engine_error::record_engine_error(
        SidereonEngineErrorFamily::Rtk,
        fn_name,
        crate::engine_error::update_error_value(error),
    );
    set_last_error(format!("{fn_name}: {error}"));
    match error {
        E::SingularGeometry | E::Ils(_) => SidereonStatus::Solve,
        _ => SidereonStatus::InvalidArgument,
    }
}

/// A list of epochs that must not be empty.
unsafe fn stated_epochs<'a, T>(
    fn_name: &str,
    epochs: *const T,
    epoch_count: usize,
) -> Result<&'a [T], SidereonStatus> {
    let epochs = require_slice(epochs, epoch_count, fn_name, "epochs")?;
    if epochs.is_empty() {
        return Err(extra_invalid_arg(fn_name, "epochs must not be empty"));
    }
    Ok(epochs)
}

unsafe fn observations_from_c(
    fn_name: &str,
    ptr: *const SidereonRtkArcObservation,
    count: usize,
    arg_name: &str,
) -> Result<Vec<CodeSmoothingObservation>, SidereonStatus> {
    Ok(
        rtk_arc_observations_from_c(fn_name, ptr, count, arg_name, true)?
            .into_iter()
            .map(|row| CodeSmoothingObservation {
                satellite_id: row.satellite_id,
                ambiguity_id: row.ambiguity_id,
                code_m: row.code_m,
                phase_m: row.phase_m,
                lli: row.lli,
            })
            .collect(),
    )
}

unsafe fn observation_epochs_from_c(
    fn_name: &str,
    epochs: *const SidereonRtkObservationEpoch,
    epoch_count: usize,
) -> Result<Vec<CodeSmoothingEpoch>, SidereonStatus> {
    stated_epochs(fn_name, epochs, epoch_count)?
        .iter()
        .enumerate()
        .map(|(index, epoch)| {
            Ok(CodeSmoothingEpoch {
                base_observations: observations_from_c(
                    fn_name,
                    epoch.base,
                    epoch.base_count,
                    &format!("epochs[{index}].base"),
                )?,
                rover_observations: observations_from_c(
                    fn_name,
                    epoch.rover,
                    epoch.rover_count,
                    &format!("epochs[{index}].rover"),
                )?,
            })
        })
        .collect()
}

unsafe fn dual_observations_from_c(
    fn_name: &str,
    ptr: *const SidereonRtkDualCycleSlipObservation,
    count: usize,
    arg_name: &str,
) -> Result<Vec<DualCycleSlipObservation>, SidereonStatus> {
    require_slice(ptr, count, fn_name, arg_name)?
        .iter()
        .enumerate()
        .map(|(index, row)| {
            let satellite_id = parse_satellite_token(fn_name, row.sat_id)?.to_string();
            let row = rtk_dual_frequency_observation_from_c(
                fn_name,
                &format!("{arg_name}[{index}].observation"),
                &row.observation,
            )?;
            Ok(DualCycleSlipObservation {
                satellite_id,
                ambiguity_id: row.ambiguity_id,
                p1_m: row.p1_m,
                p2_m: row.p2_m,
                phi1_cycles: row.phi1_cycles,
                phi2_cycles: row.phi2_cycles,
                f1_hz: row.f1_hz,
                f2_hz: row.f2_hz,
                lli1: row.lli1,
                lli2: row.lli2,
            })
        })
        .collect()
}

fn dual_observation_to_c(row: &DualCycleSlipObservation) -> SidereonRtkDualCycleSlipObservationOut {
    SidereonRtkDualCycleSlipObservationOut {
        sat_id: satellite_token_from_text(&row.satellite_id),
        observation: SidereonRtkDualFrequencyObservationOut {
            ambiguity_id: rtk_id_token(&row.ambiguity_id),
            p1_m: row.p1_m,
            p2_m: row.p2_m,
            phi1_cycles: row.phi1_cycles,
            phi2_cycles: row.phi2_cycles,
            f1_hz: row.f1_hz,
            f2_hz: row.f2_hz,
            has_lli1: row.lli1.is_some(),
            lli1: row.lli1.unwrap_or(0),
            has_lli2: row.lli2.is_some(),
            lli2: row.lli2.unwrap_or(0),
        },
    }
}

fn observation_to_c(row: &CodeSmoothingObservation) -> SidereonRtkArcObservationOut {
    SidereonRtkArcObservationOut {
        sat_id: satellite_token_from_text(&row.satellite_id),
        ambiguity_id: rtk_id_token(&row.ambiguity_id),
        code_m: row.code_m,
        phase_m: row.phase_m,
        has_lli: row.lli.is_some(),
        lli: row.lli.unwrap_or(0),
    }
}

pub(crate) fn residual_to_c(row: &FloatResidual) -> SidereonRtkResidual {
    SidereonRtkResidual {
        epoch_index: row.epoch_index,
        sat_id: satellite_token_from_text(&row.satellite_id),
        reference_sat_id: satellite_token_from_text(&row.reference_satellite_id),
        ambiguity_id: rtk_id_token(&row.ambiguity_id),
        code_m: row.code_m,
        phase_m: row.phase_m,
        code_sigma_m: row.code_sigma_m,
        phase_sigma_m: row.phase_sigma_m,
        code_normalized: row.code_normalized,
        phase_normalized: row.phase_normalized,
    }
}

fn receiver_from_c(fn_name: &str, receiver: u32) -> Result<CycleSlipReceiver, SidereonStatus> {
    match receiver {
        value if value == SidereonRtkCycleSlipReceiver::Base as u32 => Ok(CycleSlipReceiver::Base),
        value if value == SidereonRtkCycleSlipReceiver::Rover as u32 => {
            Ok(CycleSlipReceiver::Rover)
        }
        _ => Err(extra_invalid_arg(fn_name, "invalid receiver")),
    }
}

fn entry_at<'a, T>(fn_name: &str, entries: &'a [T], index: usize) -> Result<&'a T, SidereonStatus> {
    entries.get(index).ok_or_else(|| {
        extra_invalid_arg(
            fn_name,
            format!(
                "epoch index {index} out of range ({} epochs)",
                entries.len()
            ),
        )
    })
}

/// Tell for every epoch which satellites stand above an elevation mask at the
/// base.
///
/// Safety: base_ecef_m must point to three doubles; epochs must point to
/// epoch_count entries with valid lists; out_result must point to a handle
/// pointer.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_apply_elevation_mask(
    base_ecef_m: *const f64,
    epochs: *const SidereonRtkPositionEpoch,
    epoch_count: usize,
    mask_deg: f64,
    out_result: *mut *mut SidereonRtkElevationMaskResult,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtk_apply_elevation_mask";
    clear_outputs!([out_result], [base_ecef_m => 3, epochs => epoch_count]);
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_result = c_try!(require_out(out_result, OP, "out_result"));
        let base = c_try!(read_vec3(OP, "base_ecef_m", base_ecef_m));
        let epochs = c_try!(c_try!(stated_epochs(OP, epochs, epoch_count))
            .iter()
            .enumerate()
            .map(|(index, epoch)| {
                Ok(core::ElevationMaskEpoch {
                    satellite_positions_m: rtk_arc_positions_from_c(
                        OP,
                        epoch.positions,
                        epoch.position_count,
                        &format!("epochs[{index}].positions"),
                    )?,
                })
            })
            .collect::<Result<Vec<_>, _>>());
        match core::apply_elevation_mask(base, &epochs, mask_deg) {
            Ok(inner) => {
                write_boxed_handle(out_result, SidereonRtkElevationMaskResult { inner });
                SidereonStatus::Ok
            }
            Err(error) => map_double_difference_error(OP, &error),
        }
    })
}

/// Number of epochs of an elevation mask result.
///
/// Safety: result must be a live handle and out_count must be writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_elevation_mask_result_epoch_count(
    result: *const SidereonRtkElevationMaskResult,
    out_count: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtk_elevation_mask_result_epoch_count";
    clear_outputs!([out_count], [result]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_count, OP, "out_count"));
        let handle = c_try!(require_ref(result, OP, "result"));
        *out = handle.inner.epochs.len();
        SidereonStatus::Ok
    })
}

/// Copy the satellites of one epoch that stand above the mask.
///
/// Safety: result must be a live handle; out must point to len entries or be NULL
/// when len is 0; out_written and out_required must point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_elevation_mask_result_kept_satellites(
    result: *const SidereonRtkElevationMaskResult,
    epoch_index: usize,
    out: *mut SidereonSatelliteToken,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtk_elevation_mask_result_kept_satellites";
    clear_outputs!([out_written, out_required; out => len], [result]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let handle = c_try!(require_ref(result, OP, "result"));
        let values: Vec<SidereonSatelliteToken> =
            tokens(&c_try!(entry_at(OP, &handle.inner.epochs, epoch_index)).kept_satellite_ids);
        write_list(OP, &values, out, len, out_written, out_required)
    })
}

/// Copy the satellites that the mask took out in any epoch.
///
/// Safety: result must be a live handle; out must point to len entries or be NULL
/// when len is 0; out_written and out_required must point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_elevation_mask_result_masked_satellites(
    result: *const SidereonRtkElevationMaskResult,
    out: *mut SidereonSatelliteToken,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtk_elevation_mask_result_masked_satellites";
    clear_outputs!([out_written, out_required; out => len], [result]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let handle = c_try!(require_ref(result, OP, "result"));
        let values: Vec<SidereonSatelliteToken> = tokens(&handle.inner.masked_satellite_ids);
        write_list(OP, &values, out, len, out_written, out_required)
    })
}

/// Release an elevation mask result. Passing NULL is a no-op.
///
/// Safety: result must be NULL or a live handle that was not released.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_elevation_mask_result_free(
    result: *mut SidereonRtkElevationMaskResult,
) {
    ffi_boundary("sidereon_rtk_elevation_mask_result_free", (), || {
        free_boxed(result)
    });
}

/// Choose the reference satellite of every constellation of a baseline. With
/// the mode SIDEREON_RTK_ARC_REFERENCE_MODE_AUTO the satellite with the highest
/// average elevation at the base is taken among those that all epochs share;
/// the other modes check the stated satellites.
///
/// Safety: base_ecef_m must point to three doubles; epochs must point to
/// epoch_count entries with valid lists; reference_satellite must be NULL or a
/// token; reference_per_system must point to reference_per_system_count
/// entries; out must point to len entries or be NULL when len is 0;
/// out_written and out_required must point to size_t values.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_rtk_baseline_reference_satellites(
    base_ecef_m: *const f64,
    epochs: *const SidereonRtkReferenceEpoch,
    epoch_count: usize,
    reference_mode: u32,
    reference_satellite: *const c_char,
    reference_per_system: *const SidereonRtkArcReferenceEntry,
    reference_per_system_count: usize,
    out: *mut SidereonRtkReferenceSatellite,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtk_baseline_reference_satellites";
    clear_outputs!(
        [out_written, out_required; out => len],
        [
            base_ecef_m => 3,
            epochs => epoch_count,
            reference_per_system => reference_per_system_count
        ],
        [crate::text_ranges(MAX_RTK_ID_BYTES, [reference_satellite])]
    );
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let base = c_try!(read_vec3(OP, "base_ecef_m", base_ecef_m));
        let selection = c_try!(rtk_reference_selection_from_c(
            OP,
            reference_mode,
            reference_satellite,
            reference_per_system,
            reference_per_system_count
        ));
        let epochs = c_try!(c_try!(stated_epochs(OP, epochs, epoch_count))
            .iter()
            .enumerate()
            .map(|(index, epoch)| {
                let satellites = require_slice(
                    epoch.satellites,
                    epoch.satellite_count,
                    OP,
                    &format!("epochs[{index}].satellites"),
                )?;
                Ok(core::BaselineReferenceEpoch {
                    available_satellite_ids: satellites
                        .iter()
                        .map(|&token| Ok(parse_satellite_token(OP, token)?.to_string()))
                        .collect::<Result<_, SidereonStatus>>()?,
                    satellite_positions_m: rtk_arc_positions_from_c(
                        OP,
                        epoch.positions,
                        epoch.position_count,
                        &format!("epochs[{index}].positions"),
                    )?,
                })
            })
            .collect::<Result<Vec<_>, _>>());
        match core::baseline_reference_satellites(base, &epochs, selection) {
            Ok(references) => {
                let values = references_to_c(&references);
                write_list(OP, &values, out, len, out_written, out_required)
            }
            Err(error) => map_double_difference_error(OP, &error),
        }
    })
}

fn references_to_c(references: &BTreeMap<String, String>) -> Vec<SidereonRtkReferenceSatellite> {
    references
        .iter()
        .map(|(system, satellite)| SidereonRtkReferenceSatellite {
            system: system_code(system),
            sat_id: satellite_token_from_text(satellite),
        })
        .collect()
}

/// Smooth the code of base and rover with the phase, each receiver and each
/// ambiguity id on its own, over at most hatch_window_cap epochs. The smoothing
/// starts anew where bit 0 of a loss-of-lock indicator is set.
///
/// Safety: epochs must point to epoch_count entries with valid lists;
/// out_epochs must point to a handle pointer.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_smooth_baseline_code(
    epochs: *const SidereonRtkObservationEpoch,
    epoch_count: usize,
    hatch_window_cap: usize,
    out_epochs: *mut *mut SidereonRtkPreparedEpochs,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtk_smooth_baseline_code";
    clear_outputs!([out_epochs], [epochs => epoch_count]);
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_epochs = c_try!(require_out(out_epochs, OP, "out_epochs"));
        let epochs = c_try!(observation_epochs_from_c(OP, epochs, epoch_count));
        match core::hatch_smooth_baseline_code_epochs(&epochs, hatch_window_cap) {
            Ok(epochs) => {
                write_boxed_handle(
                    out_epochs,
                    SidereonRtkPreparedEpochs {
                        epochs,
                        dropped: Vec::new(),
                        split_arcs: Vec::new(),
                    },
                );
                SidereonStatus::Ok
            }
            Err(core::CodeSmoothingError::InvalidWindowCap) => extra_invalid_arg(
                OP,
                format!("hatch_window_cap {hatch_window_cap} is not valid"),
            ),
        }
    })
}

/// Handle the cycle slips that the loss-of-lock indicators of base and rover
/// tell. cycle_slip_policy is a SidereonRtkCycleSlipPolicy code: refuse a slip,
/// drop the satellite, or give the observations after it a new ambiguity id.
///
/// Safety: epochs must point to epoch_count entries with valid lists;
/// out_epochs must point to a handle pointer.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_prepare_cycle_slips(
    epochs: *const SidereonRtkObservationEpoch,
    epoch_count: usize,
    cycle_slip_policy: u32,
    out_epochs: *mut *mut SidereonRtkPreparedEpochs,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtk_prepare_cycle_slips";
    clear_outputs!([out_epochs], [epochs => epoch_count]);
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_epochs = c_try!(require_out(out_epochs, OP, "out_epochs"));
        let policy = c_try!(rtk_cycle_slip_policy_from_c(OP, cycle_slip_policy));
        let epochs = c_try!(observation_epochs_from_c(OP, epochs, epoch_count));
        match core::prepare_cycle_slip_baseline_epochs(&epochs, policy) {
            Ok(result) => {
                c_try!(check_ids(
                    OP,
                    result.split_arcs.iter().map(|arc| &arc.ambiguity_id)
                ));
                write_boxed_handle(
                    out_epochs,
                    SidereonRtkPreparedEpochs {
                        epochs: result.epochs,
                        dropped: result.dropped_sats,
                        split_arcs: result.split_arcs,
                    },
                );
                SidereonStatus::Ok
            }
            Err(error) => map_cycle_slip_error(OP, &error),
        }
    })
}

/// Number of prepared epochs, in the order of the input.
///
/// Safety: epochs must be a live handle and out_count must be writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_prepared_epochs_epoch_count(
    epochs: *const SidereonRtkPreparedEpochs,
    out_count: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtk_prepared_epochs_epoch_count";
    clear_outputs!([out_count], [epochs]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_count, OP, "out_count"));
        let handle = c_try!(require_ref(epochs, OP, "epochs"));
        *out = handle.epochs.len();
        SidereonStatus::Ok
    })
}

/// Copy the observations of one epoch. receiver is a
/// SidereonRtkCycleSlipReceiver code.
///
/// Safety: epochs must be a live handle; out must point to len entries or be NULL
/// when len is 0; out_written and out_required must point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_prepared_epochs_observations(
    epochs: *const SidereonRtkPreparedEpochs,
    epoch_index: usize,
    receiver: u32,
    out: *mut SidereonRtkArcObservationOut,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtk_prepared_epochs_observations";
    clear_outputs!([out_written, out_required; out => len], [epochs]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let handle = c_try!(require_ref(epochs, OP, "epochs"));
        let values: Vec<SidereonRtkArcObservationOut> = {
            let epoch = c_try!(entry_at(OP, &handle.epochs, epoch_index));
            match c_try!(receiver_from_c(OP, receiver)) {
                CycleSlipReceiver::Base => &epoch.base_observations,
                CycleSlipReceiver::Rover => &epoch.rover_observations,
            }
            .iter()
            .map(observation_to_c)
            .collect()
        };
        write_list(OP, &values, out, len, out_written, out_required)
    })
}

/// Copy the satellites dropped because of a cycle slip.
///
/// Safety: epochs must be a live handle; out must point to len entries or be NULL
/// when len is 0; out_written and out_required must point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_prepared_epochs_dropped_satellites(
    epochs: *const SidereonRtkPreparedEpochs,
    out: *mut SidereonSatelliteToken,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtk_prepared_epochs_dropped_satellites";
    clear_outputs!([out_written, out_required; out => len], [epochs]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let handle = c_try!(require_ref(epochs, OP, "epochs"));
        let values: Vec<SidereonSatelliteToken> = tokens(&handle.dropped);
        write_list(OP, &values, out, len, out_written, out_required)
    })
}

/// Copy the arcs that a cycle slip split off, with their new ambiguity ids.
///
/// Safety: epochs must be a live handle; out must point to len entries or be NULL
/// when len is 0; out_written and out_required must point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_prepared_epochs_split_arcs(
    epochs: *const SidereonRtkPreparedEpochs,
    out: *mut SidereonRtkArcSplitArc,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtk_prepared_epochs_split_arcs";
    clear_outputs!([out_written, out_required; out => len], [epochs]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let handle = c_try!(require_ref(epochs, OP, "epochs"));
        let values: Vec<SidereonRtkArcSplitArc> = handle
            .split_arcs
            .iter()
            .map(rtk_arc_split_arc_to_c)
            .collect();
        write_list(OP, &values, out, len, out_written, out_required)
    })
}

/// Release prepared epochs. Passing NULL is a no-op.
///
/// Safety: epochs must be NULL or a live handle that was not released.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_prepared_epochs_free(epochs: *mut SidereonRtkPreparedEpochs) {
    ffi_boundary("sidereon_rtk_prepared_epochs_free", (), || {
        free_boxed(epochs)
    });
}

/// Handle the cycle slips of dual-frequency observations of base and rover:
/// those the loss-of-lock indicators tell and those found in the geometry-free
/// and the Melbourne-Wubbena combination and in gaps. Epochs are put in the
/// order of epoch_sort_key to find them.
///
/// Safety: epochs must point to epoch_count entries with valid lists; config
/// must point to a SidereonRtkDualCycleSlipConfig; out_epochs must point to a
/// handle pointer.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_prepare_dual_cycle_slips(
    epochs: *const SidereonRtkDualObservationEpoch,
    epoch_count: usize,
    config: *const SidereonRtkDualCycleSlipConfig,
    out_epochs: *mut *mut SidereonRtkPreparedDualEpochs,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtk_prepare_dual_cycle_slips";
    clear_outputs!([out_epochs], [epochs => epoch_count, config]);
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_epochs = c_try!(require_out(out_epochs, OP, "out_epochs"));
        let config = c_try!(require_ref(config, OP, "config"));
        let policy = c_try!(rtk_cycle_slip_policy_from_c(OP, config.policy));
        let options = cycle_slip_options_from_c(&config.options);
        let epochs = c_try!(c_try!(stated_epochs(OP, epochs, epoch_count))
            .iter()
            .enumerate()
            .map(|(index, epoch)| {
                Ok(DualCycleSlipEpoch {
                    epoch_sort_key: parse_bounded_c_string(
                        OP,
                        &format!("epochs[{index}].epoch_sort_key"),
                        epoch.epoch_sort_key,
                        MAX_RTK_ID_BYTES,
                    )?,
                    gap_time_s: epoch.has_gap_time_s.then_some(epoch.gap_time_s),
                    gap_epoch: epoch.gap_epoch.as_ref().map(|epoch| epoch.inner),
                    base_observations: dual_observations_from_c(
                        OP,
                        epoch.base,
                        epoch.base_count,
                        &format!("epochs[{index}].base"),
                    )?,
                    rover_observations: dual_observations_from_c(
                        OP,
                        epoch.rover,
                        epoch.rover_count,
                        &format!("epochs[{index}].rover"),
                    )?,
                })
            })
            .collect::<Result<Vec<_>, SidereonStatus>>());
        match core::prepare_dual_cycle_slip_baseline_epochs(&epochs, policy, options) {
            Ok(inner) => {
                c_try!(check_ids(
                    OP,
                    inner.split_arcs.iter().map(|arc| &arc.ambiguity_id)
                ));
                write_boxed_handle(out_epochs, SidereonRtkPreparedDualEpochs { inner });
                SidereonStatus::Ok
            }
            Err(error) => map_cycle_slip_error(OP, &error),
        }
    })
}

/// Number of prepared epochs, in the order of the input.
///
/// Safety: epochs must be a live handle and out_count must be writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_prepared_dual_epochs_epoch_count(
    epochs: *const SidereonRtkPreparedDualEpochs,
    out_count: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtk_prepared_dual_epochs_epoch_count";
    clear_outputs!([out_count], [epochs]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_count, OP, "out_count"));
        let handle = c_try!(require_ref(epochs, OP, "epochs"));
        *out = handle.inner.epochs.len();
        SidereonStatus::Ok
    })
}

/// Copy the observations of one epoch. receiver is a
/// SidereonRtkCycleSlipReceiver code.
///
/// Safety: epochs must be a live handle; out must point to len entries or be NULL
/// when len is 0; out_written and out_required must point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_prepared_dual_epochs_observations(
    epochs: *const SidereonRtkPreparedDualEpochs,
    epoch_index: usize,
    receiver: u32,
    out: *mut SidereonRtkDualCycleSlipObservationOut,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtk_prepared_dual_epochs_observations";
    clear_outputs!([out_written, out_required; out => len], [epochs]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let handle = c_try!(require_ref(epochs, OP, "epochs"));
        let values: Vec<SidereonRtkDualCycleSlipObservationOut> = {
            let epoch = c_try!(entry_at(OP, &handle.inner.epochs, epoch_index));
            match c_try!(receiver_from_c(OP, receiver)) {
                CycleSlipReceiver::Base => &epoch.base_observations,
                CycleSlipReceiver::Rover => &epoch.rover_observations,
            }
            .iter()
            .map(dual_observation_to_c)
            .collect()
        };
        write_list(OP, &values, out, len, out_written, out_required)
    })
}

/// Copy the satellites dropped because of a cycle slip.
///
/// Safety: epochs must be a live handle; out must point to len entries or be NULL
/// when len is 0; out_written and out_required must point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_prepared_dual_epochs_dropped_satellites(
    epochs: *const SidereonRtkPreparedDualEpochs,
    out: *mut SidereonSatelliteToken,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtk_prepared_dual_epochs_dropped_satellites";
    clear_outputs!([out_written, out_required; out => len], [epochs]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let handle = c_try!(require_ref(epochs, OP, "epochs"));
        let values: Vec<SidereonSatelliteToken> = tokens(&handle.inner.dropped_sats);
        write_list(OP, &values, out, len, out_written, out_required)
    })
}

/// Copy the arcs that a cycle slip split off, with their new ambiguity ids.
///
/// Safety: epochs must be a live handle; out must point to len entries or be NULL
/// when len is 0; out_written and out_required must point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_prepared_dual_epochs_split_arcs(
    epochs: *const SidereonRtkPreparedDualEpochs,
    out: *mut SidereonRtkArcSplitArc,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtk_prepared_dual_epochs_split_arcs";
    clear_outputs!([out_written, out_required; out => len], [epochs]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let handle = c_try!(require_ref(epochs, OP, "epochs"));
        let values: Vec<SidereonRtkArcSplitArc> = handle
            .inner
            .split_arcs
            .iter()
            .map(rtk_arc_split_arc_to_c)
            .collect();
        write_list(OP, &values, out, len, out_written, out_required)
    })
}

/// Release prepared epochs. Passing NULL is a no-op.
///
/// Safety: epochs must be NULL or a live handle that was not released.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_prepared_dual_epochs_free(
    epochs: *mut SidereonRtkPreparedDualEpochs,
) {
    ffi_boundary("sidereon_rtk_prepared_dual_epochs_free", (), || {
        free_boxed(epochs)
    });
}

/// Form the double differences of one epoch. The loss-of-lock indicators are
/// not read. With the mode SIDEREON_RTK_ARC_REFERENCE_MODE_AUTO and elevations
/// the common satellite with the highest elevation of a constellation is its
/// reference, without elevations the one with the lowest satellite id.
///
/// Safety: base and rover must point to base_count and rover_count
/// observations; reference_satellite must be NULL or a token;
/// reference_per_system must point to reference_per_system_count entries;
/// elevations must be NULL or point to elevation_count entries; out_result must
/// point to a handle pointer.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_rtk_double_differences(
    base: *const SidereonRtkArcObservation,
    base_count: usize,
    rover: *const SidereonRtkArcObservation,
    rover_count: usize,
    reference_mode: u32,
    reference_satellite: *const c_char,
    reference_per_system: *const SidereonRtkArcReferenceEntry,
    reference_per_system_count: usize,
    elevations: *const SidereonRtkSatelliteElevation,
    elevation_count: usize,
    out_result: *mut *mut SidereonRtkDoubleDifferences,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtk_double_differences";
    clear_outputs!(
        [out_result],
        [
            base => base_count,
            rover => rover_count,
            reference_per_system => reference_per_system_count,
            elevations => elevation_count
        ],
        [crate::text_ranges(MAX_RTK_ID_BYTES, [reference_satellite])]
    );
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_result = c_try!(require_out(out_result, OP, "out_result"));
        let selection = match c_try!(rtk_reference_selection_from_c(
            OP,
            reference_mode,
            reference_satellite,
            reference_per_system,
            reference_per_system_count
        )) {
            BaselineReferenceSelection::Auto => ReferenceSelection::Auto,
            BaselineReferenceSelection::Satellite(id) => ReferenceSelection::Satellite(id),
            BaselineReferenceSelection::PerSystem(ids) => ReferenceSelection::PerSystem(ids),
        };
        let base = c_try!(difference_observations_from_c(OP, base, base_count, "base"));
        let rover = c_try!(difference_observations_from_c(
            OP,
            rover,
            rover_count,
            "rover"
        ));
        let elevations = c_try!(optional_list(elevations, elevation_count, OP, "elevations"));
        let result = match elevations {
            None => core::double_differences(&base, &rover, selection),
            Some(rows) => {
                let mut elevations = BTreeMap::new();
                for (index, row) in rows.iter().enumerate() {
                    let id = c_try!(parse_satellite_token(OP, row.sat_id)).to_string();
                    c_try!(insert_unique_string_key(
                        OP,
                        "elevations",
                        index,
                        &mut elevations,
                        id,
                        row.elevation
                    ));
                }
                core::double_differences_with_elevations(&base, &rover, selection, &elevations)
            }
        };
        match result {
            Ok(inner) => {
                c_try!(check_ids(
                    OP,
                    inner.double_differences.iter().map(|row| &row.ambiguity_id)
                ));
                write_boxed_handle(out_result, SidereonRtkDoubleDifferences { inner });
                SidereonStatus::Ok
            }
            Err(error) => map_double_difference_error(OP, &error),
        }
    })
}

unsafe fn difference_observations_from_c(
    fn_name: &str,
    ptr: *const SidereonRtkArcObservation,
    count: usize,
    arg_name: &str,
) -> Result<Vec<core::Observation>, SidereonStatus> {
    Ok(
        rtk_arc_observations_from_c(fn_name, ptr, count, arg_name, false)?
            .into_iter()
            .map(|row| core::Observation {
                satellite_id: row.satellite_id,
                ambiguity_id: row.ambiguity_id,
                code_m: row.code_m,
                phase_m: row.phase_m,
            })
            .collect(),
    )
}

/// Copy the double differences.
///
/// Safety: result must be a live handle; out must point to len entries or be NULL
/// when len is 0; out_written and out_required must point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_double_differences_rows(
    result: *const SidereonRtkDoubleDifferences,
    out: *mut SidereonRtkDoubleDifference,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtk_double_differences_rows";
    clear_outputs!([out_written, out_required; out => len], [result]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let handle = c_try!(require_ref(result, OP, "result"));
        let values: Vec<SidereonRtkDoubleDifference> = handle
            .inner
            .double_differences
            .iter()
            .map(|row| SidereonRtkDoubleDifference {
                sat_id: satellite_token_from_text(&row.satellite_id),
                reference_sat_id: satellite_token_from_text(&row.reference_satellite_id),
                ambiguity_id: rtk_id_token(&row.ambiguity_id),
                code_m: row.code_m,
                phase_m: row.phase_m,
            })
            .collect();
        write_list(OP, &values, out, len, out_written, out_required)
    })
}

/// Copy the reference satellites, one for each constellation.
///
/// Safety: result must be a live handle; out must point to len entries or be NULL
/// when len is 0; out_written and out_required must point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_double_differences_references(
    result: *const SidereonRtkDoubleDifferences,
    out: *mut SidereonRtkReferenceSatellite,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtk_double_differences_references";
    clear_outputs!([out_written, out_required; out => len], [result]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let handle = c_try!(require_ref(result, OP, "result"));
        let values: Vec<SidereonRtkReferenceSatellite> = match &handle.inner.reference_satellite_id
        {
            core::ReferenceReport::Satellite(id) => vec![SidereonRtkReferenceSatellite {
                system: system_code(id),
                sat_id: satellite_token_from_text(id),
            }],
            core::ReferenceReport::PerSystem(ids) => references_to_c(ids),
        };
        write_list(OP, &values, out, len, out_written, out_required)
    })
}

/// Copy the satellites that only one of the receivers observed.
///
/// Safety: result must be a live handle; out must point to len entries or be NULL
/// when len is 0; out_written and out_required must point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_double_differences_dropped_satellites(
    result: *const SidereonRtkDoubleDifferences,
    out: *mut SidereonSatelliteToken,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtk_double_differences_dropped_satellites";
    clear_outputs!([out_written, out_required; out => len], [result]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let handle = c_try!(require_ref(result, OP, "result"));
        let values: Vec<SidereonSatelliteToken> = tokens(&handle.inner.dropped_sats);
        write_list(OP, &values, out, len, out_written, out_required)
    })
}

/// Release double differences. Passing NULL is a no-op.
///
/// Safety: result must be NULL or a live handle that was not released.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_double_differences_free(
    result: *mut SidereonRtkDoubleDifferences,
) {
    ffi_boundary("sidereon_rtk_double_differences_free", (), || {
        free_boxed(result)
    });
}

unsafe fn filter_references_from_c(
    fn_name: &str,
    references: *const SidereonRtkFilterReference,
    count: usize,
) -> Result<BTreeMap<String, String>, SidereonStatus> {
    let rows = require_slice(references, count, fn_name, "references")?;
    if rows.is_empty() {
        return Err(extra_invalid_arg(fn_name, "references must not be empty"));
    }
    let mut out = BTreeMap::new();
    for (index, row) in rows.iter().enumerate() {
        let system =
            gnss_system_from_c_code(fn_name, &format!("references[{index}].system"), row.system)?;
        let id = parse_bounded_c_string(
            fn_name,
            &format!("references[{index}].ambiguity_id"),
            row.ambiguity_id,
            MAX_RTK_ID_BYTES,
        )?;
        insert_unique_string_key(
            fn_name,
            "references",
            index,
            &mut out,
            gnss_system_to_letter(system).to_owned(),
            id,
        )?;
    }
    Ok(out)
}

/// Create a baseline filter before its first epoch. references names the
/// single-difference ambiguity of the reference satellite of every
/// constellation the epochs hold.
///
/// Safety: references must point to reference_count entries; baseline_m must
/// point to three doubles; out_filter must point to a handle pointer.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_filter_new(
    references: *const SidereonRtkFilterReference,
    reference_count: usize,
    baseline_m: *const f64,
    baseline_prior_sigma_m: f64,
    ambiguity_prior_sigma_m: f64,
    out_filter: *mut *mut SidereonRtkFilter,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtk_filter_new";
    clear_outputs!([out_filter], [references => reference_count, baseline_m => 3]);
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_filter = c_try!(require_out(out_filter, OP, "out_filter"));
        let baseline_m = c_try!(read_vec3(OP, "baseline_m", baseline_m));
        let references = c_try!(filter_references_from_c(OP, references, reference_count));
        match FilterState::new(
            references,
            baseline_m,
            baseline_prior_sigma_m,
            ambiguity_prior_sigma_m,
        ) {
            Ok(state) => {
                write_boxed_handle(out_filter, SidereonRtkFilter { state });
                SidereonStatus::Ok
            }
            Err(error) => map_filter_state_error(OP, &error),
        }
    })
}

/// Create a baseline filter that goes on from a state, for example one read
/// with the accessors of an earlier filter. The next update checks the state.
///
/// Safety: state must point to a SidereonRtkFilterState with valid lists;
/// out_filter must point to a handle pointer.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_filter_from_state(
    state: *const SidereonRtkFilterState,
    out_filter: *mut *mut SidereonRtkFilter,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtk_filter_from_state";
    clear_outputs!([out_filter], [state]);
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_filter = c_try!(require_out(out_filter, OP, "out_filter"));
        let raw = c_try!(require_ref(state, OP, "state"));
        let references = c_try!(filter_references_from_c(
            OP,
            raw.references,
            raw.reference_count
        ));
        let mut ids = BTreeMap::new();
        let mut sd_ambiguity_ids = Vec::new();
        let mut sd_ambiguities_m = Vec::new();
        for (index, row) in c_try!(require_slice(
            raw.ambiguities,
            raw.ambiguity_count,
            OP,
            "ambiguities"
        ))
        .iter()
        .enumerate()
        {
            let id = c_try!(parse_bounded_c_string(
                OP,
                &format!("ambiguities[{index}].id"),
                row.id,
                MAX_RTK_ID_BYTES
            ));
            c_try!(insert_unique_string_key(
                OP,
                "ambiguities",
                index,
                &mut ids,
                id.clone(),
                ()
            ));
            sd_ambiguity_ids.push(id);
            sd_ambiguities_m.push(row.value);
        }
        let information = c_try!(require_slice(
            raw.information,
            raw.information_count,
            OP,
            "information"
        ));
        let dimension = 3 + sd_ambiguity_ids.len();
        if dimension.checked_mul(dimension) != Some(information.len()) {
            return extra_invalid_arg(
                OP,
                format!(
                    "information holds {} values, not the square of 3 + {} ambiguities",
                    information.len(),
                    sd_ambiguity_ids.len()
                ),
            );
        }
        let mut fixed_cycles = BTreeMap::new();
        let mut fixed_m = BTreeMap::new();
        for (index, row) in c_try!(require_slice(raw.fixed, raw.fixed_count, OP, "fixed"))
            .iter()
            .enumerate()
        {
            let id = c_try!(parse_bounded_c_string(
                OP,
                &format!("fixed[{index}].id"),
                row.id,
                MAX_RTK_ID_BYTES
            ));
            if row.has_value_m {
                fixed_m.insert(id.clone(), row.value_m);
            }
            c_try!(insert_unique_string_key(
                OP,
                "fixed",
                index,
                &mut fixed_cycles,
                id,
                row.cycles
            ));
        }
        let state = FilterState {
            version: raw.version,
            references,
            sd_ambiguity_ids,
            baseline_m: raw.baseline_m,
            sd_ambiguities_m,
            information: information.to_vec(),
            ambiguity_prior_sigma_m: raw.ambiguity_prior_sigma_m,
            epoch_count: raw.epoch_count,
            fixed_cycles,
            fixed_m,
        };
        write_boxed_handle(out_filter, SidereonRtkFilter { state });
        SidereonStatus::Ok
    })
}

/// Fill *out_config with the engine's defaults. The position of the base and
/// the wavelengths stay to be stated.
///
/// Safety: out_config must point to a SidereonRtkFilterUpdateConfig.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_filter_update_config_init(
    out_config: *mut SidereonRtkFilterUpdateConfig,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtk_filter_update_config_init";
    clear_outputs!([out_config], []);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_config, OP, "out_config"));
        *out = SidereonRtkFilterUpdateConfig {
            base_ecef_m: [0.0; 3],
            model: default_rtk_measurement_model(),
            wavelengths_m: ptr::null(),
            wavelength_count: 0,
            offsets_m: ptr::null(),
            offset_count: 0,
            options: default_rtk_arc_update_options_value(),
        };
        SidereonStatus::Ok
    })
}

/// Update a baseline filter with one epoch. Where the update fails the filter
/// keeps its state.
///
/// Safety: filter must be a live handle that no other thread uses; epoch and
/// config must point to a SidereonRtkEpoch and a SidereonRtkFilterUpdateConfig
/// with valid lists; out_update must point to a handle pointer.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_filter_update(
    filter: *mut SidereonRtkFilter,
    epoch: *const SidereonRtkEpoch,
    config: *const SidereonRtkFilterUpdateConfig,
    out_update: *mut *mut SidereonRtkFilterUpdate,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtk_filter_update";
    clear_outputs!([out_update], [filter, epoch, config]);
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_update = c_try!(require_out(out_update, OP, "out_update"));
        let filter = c_try!(filter.as_mut().ok_or_else(|| {
            set_last_error(format!("{OP}: null filter"));
            SidereonStatus::NullPointer
        }));
        c_try!(require_ref(epoch, OP, "epoch"));
        let config = c_try!(require_ref(config, OP, "config"));
        let epochs = c_try!(rtk_epochs_from_c(OP, epoch, 1));
        let model = c_try!(rtk_model_from_c(OP, &config.model));
        let wavelengths = c_try!(rtk_f64_map_from_c(
            OP,
            config.wavelengths_m,
            config.wavelength_count,
            "wavelengths_m"
        ));
        let offsets = c_try!(rtk_f64_map_from_c(
            OP,
            config.offsets_m,
            config.offset_count,
            "offsets_m"
        ));
        let options = c_try!(rtk_arc_update_opts_from_c(OP, &config.options));
        match update_epoch(
            filter.state.clone(),
            &epochs[0],
            config.base_ecef_m,
            &model,
            &wavelengths,
            &offsets,
            &options,
        ) {
            Ok(inner) => {
                let ids = inner
                    .state
                    .fixed_cycles
                    .keys()
                    .chain(inner.residuals.iter().map(|row| &row.ambiguity_id))
                    .chain(&inner.newly_fixed);
                c_try!(check_ids(OP, ids));
                filter.state = inner.state.clone();
                write_boxed_handle(out_update, SidereonRtkFilterUpdate { inner });
                SidereonStatus::Ok
            }
            Err(error) => map_update_error(OP, &error),
        }
    })
}

/// Copy the numbers of the state of a filter.
///
/// Safety: filter must be a live handle and out_state must be writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_filter_state(
    filter: *const SidereonRtkFilter,
    out_state: *mut SidereonRtkFilterStateInfo,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtk_filter_state";
    clear_outputs!([out_state], [filter]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_state, OP, "out_state"));
        let handle = c_try!(require_ref(filter, OP, "filter"));
        *out = SidereonRtkFilterStateInfo {
            version: handle.state.version,
            baseline_m: handle.state.baseline_m,
            ambiguity_prior_sigma_m: handle.state.ambiguity_prior_sigma_m,
            epoch_count: handle.state.epoch_count,
            reference_count: handle.state.references.len(),
            ambiguity_count: handle.state.sd_ambiguity_ids.len(),
            fixed_count: handle.state.fixed_cycles.len(),
        };
        SidereonStatus::Ok
    })
}

/// Copy the reference ambiguities of a filter.
///
/// Safety: filter must be a live handle; out must point to len entries or be NULL
/// when len is 0; out_written and out_required must point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_filter_references(
    filter: *const SidereonRtkFilter,
    out: *mut SidereonRtkFilterReferenceOut,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtk_filter_references";
    clear_outputs!([out_written, out_required; out => len], [filter]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let handle = c_try!(require_ref(filter, OP, "filter"));
        let values: Vec<SidereonRtkFilterReferenceOut> = handle
            .state
            .references
            .iter()
            .map(|(system, id)| SidereonRtkFilterReferenceOut {
                system: system_code(system),
                ambiguity_id: rtk_id_token(id),
            })
            .collect();
        write_list(OP, &values, out, len, out_written, out_required)
    })
}

/// Copy the single-difference ambiguities of a filter, meters, in the order of
/// its information matrix.
///
/// Safety: filter must be a live handle; out must point to len entries or be NULL
/// when len is 0; out_written and out_required must point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_filter_ambiguities(
    filter: *const SidereonRtkFilter,
    out: *mut SidereonRtkAmbiguity,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtk_filter_ambiguities";
    clear_outputs!([out_written, out_required; out => len], [filter]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let handle = c_try!(require_ref(filter, OP, "filter"));
        let values: Vec<SidereonRtkAmbiguity> = handle
            .state
            .sd_ambiguity_ids
            .iter()
            .zip(&handle.state.sd_ambiguities_m)
            .map(|(id, &value_m)| SidereonRtkAmbiguity {
                id: rtk_id_token(id),
                value_m,
            })
            .collect();
        write_list(OP, &values, out, len, out_written, out_required)
    })
}

/// Copy the information matrix of a filter row by row, the inverse of the
/// covariance: first the three components of the baseline, then the ambiguities.
///
/// Safety: filter must be a live handle; out must point to len entries or be NULL
/// when len is 0; out_written and out_required must point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_filter_information(
    filter: *const SidereonRtkFilter,
    out: *mut f64,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtk_filter_information";
    clear_outputs!([out_written, out_required; out => len], [filter]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let handle = c_try!(require_ref(filter, OP, "filter"));
        let values: Vec<f64> = handle.state.information.clone();
        write_list(OP, &values, out, len, out_written, out_required)
    })
}

/// Copy the integer ambiguities a filter holds.
///
/// Safety: filter must be a live handle; out must point to len entries or be NULL
/// when len is 0; out_written and out_required must point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_filter_held_ambiguities(
    filter: *const SidereonRtkFilter,
    out: *mut SidereonRtkHeldAmbiguityOut,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtk_filter_held_ambiguities";
    clear_outputs!([out_written, out_required; out => len], [filter]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let handle = c_try!(require_ref(filter, OP, "filter"));
        let values: Vec<SidereonRtkHeldAmbiguityOut> = handle
            .state
            .fixed_cycles
            .iter()
            .map(|(id, &cycles)| {
                let value_m = handle.state.fixed_m.get(id).copied();
                SidereonRtkHeldAmbiguityOut {
                    id: rtk_id_token(id),
                    cycles,
                    has_value_m: value_m.is_some(),
                    value_m: value_m.unwrap_or(0.0),
                }
            })
            .collect();
        write_list(OP, &values, out, len, out_written, out_required)
    })
}

/// Release a baseline filter. Passing NULL is a no-op.
///
/// Safety: filter must be NULL or a live handle that was not released.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_filter_free(filter: *mut SidereonRtkFilter) {
    ffi_boundary("sidereon_rtk_filter_free", (), || free_boxed(filter));
}

/// Copy the numbers of an update.
///
/// Safety: update must be a live handle and out_info must be writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_filter_update_info(
    update: *const SidereonRtkFilterUpdate,
    out_info: *mut SidereonRtkFilterUpdateInfo,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtk_filter_update_info";
    clear_outputs!([out_info], [update]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_info, OP, "out_info"));
        let handle = c_try!(require_ref(update, OP, "update"));
        *out = SidereonRtkFilterUpdateInfo {
            reported_baseline_m: handle.inner.reported_baseline_m,
            has_reported_ambiguities: handle.inner.reported_sd_ambiguities_m.is_some(),
            integer_ratio: handle.inner.integer_ratio,
            integer_fixed: handle.inner.integer_fixed,
            has_search: handle.inner.search.is_some(),
            newly_fixed_count: handle.inner.newly_fixed.len(),
            fixed_count: handle.inner.fixed_ids.len(),
            residual_count: handle.inner.residuals.len(),
            geometry_quality: geometry_quality_to_c(&handle.inner.geometry_quality),
        };
        SidereonStatus::Ok
    })
}

/// Copy the ambiguities of the reported baseline: those estimated again with the
/// integers held where there are any, else those of the state.
///
/// Safety: update must be a live handle; out must point to len entries or be NULL
/// when len is 0; out_written and out_required must point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_filter_update_ambiguities(
    update: *const SidereonRtkFilterUpdate,
    out: *mut SidereonRtkAmbiguity,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtk_filter_update_ambiguities";
    clear_outputs!([out_written, out_required; out => len], [update]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let handle = c_try!(require_ref(update, OP, "update"));
        let values: Vec<SidereonRtkAmbiguity> = {
            let state = &handle.inner.state;
            let reported = handle.inner.reported_sd_ambiguities_m.as_ref();
            state
                .sd_ambiguity_ids
                .iter()
                .zip(reported.unwrap_or(&state.sd_ambiguities_m))
                .map(|(id, &value_m)| SidereonRtkAmbiguity {
                    id: rtk_id_token(id),
                    value_m,
                })
                .collect()
        };
        write_list(OP, &values, out, len, out_written, out_required)
    })
}

/// Copy the ambiguity ids fixed in this epoch.
///
/// Safety: update must be a live handle; out must point to len entries or be NULL
/// when len is 0; out_written and out_required must point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_filter_update_newly_fixed(
    update: *const SidereonRtkFilterUpdate,
    out: *mut SidereonRtkId,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtk_filter_update_newly_fixed";
    clear_outputs!([out_written, out_required; out => len], [update]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let handle = c_try!(require_ref(update, OP, "update"));
        let values: Vec<SidereonRtkId> = rtk_ids(&handle.inner.newly_fixed);
        write_list(OP, &values, out, len, out_written, out_required)
    })
}

/// Copy all ambiguity ids held after this epoch.
///
/// Safety: update must be a live handle; out must point to len entries or be NULL
/// when len is 0; out_written and out_required must point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_filter_update_fixed(
    update: *const SidereonRtkFilterUpdate,
    out: *mut SidereonRtkId,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtk_filter_update_fixed";
    clear_outputs!([out_written, out_required; out => len], [update]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let handle = c_try!(require_ref(update, OP, "update"));
        let values: Vec<SidereonRtkId> = rtk_ids(&handle.inner.fixed_ids);
        write_list(OP, &values, out, len, out_written, out_required)
    })
}

/// Copy the residual rows; there are none unless the options asked for them.
///
/// Safety: update must be a live handle; out must point to len entries or be NULL
/// when len is 0; out_written and out_required must point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_filter_update_residuals(
    update: *const SidereonRtkFilterUpdate,
    out: *mut SidereonRtkResidual,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtk_filter_update_residuals";
    clear_outputs!([out_written, out_required; out => len], [update]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let handle = c_try!(require_ref(update, OP, "update"));
        let values: Vec<SidereonRtkResidual> =
            handle.inner.residuals.iter().map(residual_to_c).collect();
        write_list(OP, &values, out, len, out_written, out_required)
    })
}

/// Copy the numbers of the integer search. Without a search the call is refused;
/// has_search of the info tells whether there was one.
///
/// Safety: update must be a live handle and out_search must be writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_filter_update_search(
    update: *const SidereonRtkFilterUpdate,
    out_search: *mut SidereonRtkIntegerSearch,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtk_filter_update_search";
    let cleared = clear_outputs!([out_search], [update]);
    mark_refused(cleared, out_search, |out| {
        out.integer_status = SidereonRtkIntegerStatus::NotFixed;
    });
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_search, OP, "out_search"));
        let handle = c_try!(require_ref(update, OP, "update"));
        *out = c_try!(search_of(OP, handle)).0;
        SidereonStatus::Ok
    })
}

/// Copy ambiguity ids of the integer search. free is false for the ones it fixed
/// and true for the ones it left; both lists are empty unless it may fix a part.
/// Without a search the call is refused.
///
/// Safety: update must be a live handle; out must point to len entries or be NULL
/// when len is 0; out_written and out_required must point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_filter_update_search_ids(
    update: *const SidereonRtkFilterUpdate,
    free: bool,
    out: *mut SidereonRtkId,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtk_filter_update_search_ids";
    clear_outputs!([out_written, out_required; out => len], [update]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let handle = c_try!(require_ref(update, OP, "update"));
        let values: Vec<SidereonRtkId> = {
            let partial = &c_try!(search_of(OP, handle)).1.partial;
            rtk_ids(if free {
                &partial.free_ambiguities
            } else {
                &partial.fixed_ambiguities
            })
        };
        write_list(OP, &values, out, len, out_written, out_required)
    })
}

/// Release the result of an update. Passing NULL is a no-op.
///
/// Safety: update must be NULL or a live handle that was not released.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_filter_update_free(update: *mut SidereonRtkFilterUpdate) {
    ffi_boundary("sidereon_rtk_filter_update_free", (), || free_boxed(update));
}

fn search_of<'a>(
    fn_name: &str,
    update: &'a SidereonRtkFilterUpdate,
) -> Result<(SidereonRtkIntegerSearch, &'a IntegerSearchMeta), SidereonStatus> {
    let search = update
        .inner
        .search
        .as_ref()
        .ok_or_else(|| extra_invalid_arg(fn_name, "no integer search ran in this epoch"))?;
    let subsets = search.partial.exhaustive_subsets_evaluated;
    Ok((
        SidereonRtkIntegerSearch {
            integer_status: rtk_integer_status_to_c(search.integer_status),
            has_integer_ratio: search.integer_ratio.is_some(),
            integer_ratio: search.integer_ratio.unwrap_or(0.0),
            has_integer_best_score: search.integer_best_score.is_some(),
            integer_best_score: search.integer_best_score.unwrap_or(0.0),
            has_integer_second_best_score: search.integer_second_best_score.is_some(),
            integer_second_best_score: search.integer_second_best_score.unwrap_or(0.0),
            integer_candidates: search.integer_candidates,
            partial_enabled: search.partial.enabled,
            partial_fixed: search.partial.fixed,
            has_subsets_evaluated: subsets.is_some(),
            subsets_evaluated: subsets.unwrap_or(0),
        },
        search,
    ))
}

fn flat(matrix: &[[f64; 3]; 3]) -> Vec<f64> {
    matrix.iter().flatten().copied().collect()
}

/// Copy the residual rows of a float solution.
///
/// Safety: solution must be a live handle; out must point to len entries or be NULL
/// when len is 0; out_written and out_required must point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_float_solution_residuals(
    solution: *const SidereonRtkFloatSolution,
    out: *mut SidereonRtkResidual,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtk_float_solution_residuals";
    clear_outputs!([out_written, out_required; out => len], [solution]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let handle = c_try!(require_ref(solution, OP, "solution"));
        let values: Vec<SidereonRtkResidual> =
            handle.inner.residuals.iter().map(residual_to_c).collect();
        write_list(OP, &values, out, len, out_written, out_required)
    })
}

/// Copy the covariance of the baseline of a float solution, nine values row by
/// row, square meters.
///
/// Safety: solution must be a live handle; out must point to len entries or be NULL
/// when len is 0; out_written and out_required must point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_float_solution_baseline_covariance(
    solution: *const SidereonRtkFloatSolution,
    out: *mut f64,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtk_float_solution_baseline_covariance";
    clear_outputs!([out_written, out_required; out => len], [solution]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let handle = c_try!(require_ref(solution, OP, "solution"));
        let values: Vec<f64> = flat(&handle.inner.baseline_covariance_m2);
        write_list(OP, &values, out, len, out_written, out_required)
    })
}

/// Copy the covariance of the ambiguities of a float solution row by row, square
/// meters, in the order of sidereon_rtk_float_solution_ambiguities. With inverse
/// its inverse is copied, as the integer search reads it.
///
/// Safety: solution must be a live handle; out must point to len entries or be NULL
/// when len is 0; out_written and out_required must point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_float_solution_ambiguity_covariance(
    solution: *const SidereonRtkFloatSolution,
    inverse: bool,
    out: *mut f64,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtk_float_solution_ambiguity_covariance";
    clear_outputs!([out_written, out_required; out => len], [solution]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let handle = c_try!(require_ref(solution, OP, "solution"));
        let values: Vec<f64> = if inverse {
            handle.inner.ambiguity_covariance_inverse_m.clone()
        } else {
            handle.inner.ambiguity_covariance_m.clone()
        };
        write_list(OP, &values, out, len, out_written, out_required)
    })
}

/// Copy the float solution that a fixed solution started from into a handle of its
/// own. Release it with sidereon_rtk_float_solution_free.
///
/// Safety: solution must be a live handle and out_solution must be writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_fixed_solution_float_solution(
    solution: *const SidereonRtkFixedSolution,
    out_solution: *mut *mut SidereonRtkFloatSolution,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtk_fixed_solution_float_solution";
    clear_outputs!([out_solution], [solution]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_solution, OP, "out_solution"));
        let handle = c_try!(require_ref(solution, OP, "solution"));
        *out = Box::into_raw(Box::new(SidereonRtkFloatSolution {
            inner: handle.inner.float_solution.clone(),
            base_ecef_m: handle.base_ecef_m,
        }));
        SidereonStatus::Ok
    })
}

/// Copy the residual rows of a fixed solution.
///
/// Safety: solution must be a live handle; out must point to len entries or be NULL
/// when len is 0; out_written and out_required must point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_fixed_solution_residuals(
    solution: *const SidereonRtkFixedSolution,
    out: *mut SidereonRtkResidual,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtk_fixed_solution_residuals";
    clear_outputs!([out_written, out_required; out => len], [solution]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let handle = c_try!(require_ref(solution, OP, "solution"));
        let values: Vec<SidereonRtkResidual> = handle
            .inner
            .fixed_solution
            .residuals
            .iter()
            .map(residual_to_c)
            .collect();
        write_list(OP, &values, out, len, out_written, out_required)
    })
}

/// Copy the covariance of the baseline of a fixed solution, nine values row by
/// row, square meters.
///
/// Safety: solution must be a live handle; out must point to len entries or be NULL
/// when len is 0; out_written and out_required must point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_fixed_solution_baseline_covariance(
    solution: *const SidereonRtkFixedSolution,
    out: *mut f64,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtk_fixed_solution_baseline_covariance";
    clear_outputs!([out_written, out_required; out => len], [solution]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let handle = c_try!(require_ref(solution, OP, "solution"));
        let values: Vec<f64> = flat(&handle.inner.fixed_solution.baseline_covariance_m2);
        write_list(OP, &values, out, len, out_written, out_required)
    })
}

/// Tell what the check of the residuals of a fixed solve did.
///
/// Safety: solution must be a live handle and out_validation must be writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_fixed_solution_validation(
    solution: *const SidereonRtkFixedSolution,
    out_validation: *mut SidereonRtkResidualValidation,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtk_fixed_solution_validation";
    clear_outputs!([out_validation], [solution]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_validation, OP, "out_validation"));
        let handle = c_try!(require_ref(solution, OP, "solution"));
        *out = {
            let check = handle.inner.residual_validation.as_ref();
            SidereonRtkResidualValidation {
                checked: check.is_some(),
                threshold_sigma: check.map_or(0.0, |check| check.threshold_sigma),
                max_exclusions: check.map_or(0, |check| check.max_exclusions),
                exclusion_count: check.map_or(0, |check| check.exclusions.len()),
            }
        };
        SidereonStatus::Ok
    })
}

/// Copy the observations that the check of the residuals took out, in the order it
/// took them.
///
/// Safety: solution must be a live handle; out must point to len entries or be NULL
/// when len is 0; out_written and out_required must point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_fixed_solution_validation_exclusions(
    solution: *const SidereonRtkFixedSolution,
    out: *mut SidereonRtkResidualOutlier,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtk_fixed_solution_validation_exclusions";
    clear_outputs!([out_written, out_required; out => len], [solution]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let handle = c_try!(require_ref(solution, OP, "solution"));
        let values: Vec<SidereonRtkResidualOutlier> = handle
            .inner
            .residual_validation
            .iter()
            .flat_map(|check| &check.exclusions)
            .map(|row| SidereonRtkResidualOutlier {
                epoch_index: row.epoch_index,
                sat_id: satellite_token_from_text(&row.satellite_id),
                reference_sat_id: satellite_token_from_text(&row.reference_satellite_id),
                ambiguity_id: rtk_id_token(&row.ambiguity_id),
                is_phase: row.kind == ResidualComponentKind::Phase,
                residual_m: row.residual_m,
                sigma_m: row.sigma_m,
                normalized_residual: row.normalized_residual,
                threshold_sigma: row.threshold_sigma,
            })
            .collect();
        write_list(OP, &values, out, len, out_written, out_required)
    })
}

/// Copy the satellites that the check of the residuals took out.
///
/// Safety: solution must be a live handle; out must point to len entries or be NULL
/// when len is 0; out_written and out_required must point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_fixed_solution_validation_excluded_satellites(
    solution: *const SidereonRtkFixedSolution,
    out: *mut SidereonSatelliteToken,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtk_fixed_solution_validation_excluded_satellites";
    clear_outputs!([out_written, out_required; out => len], [solution]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let handle = c_try!(require_ref(solution, OP, "solution"));
        let values: Vec<SidereonSatelliteToken> = handle
            .inner
            .residual_validation
            .iter()
            .flat_map(|check| tokens(&check.excluded_sats))
            .collect();
        write_list(OP, &values, out, len, out_written, out_required)
    })
}

/// Copy the ambiguity ids of a fixed solve with their satellites.
///
/// Safety: solution must be a live handle; out must point to len entries or be NULL
/// when len is 0; out_written and out_required must point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtk_fixed_solution_ambiguity_satellites(
    solution: *const SidereonRtkFixedSolution,
    out: *mut SidereonRtkAmbiguitySatelliteOut,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtk_fixed_solution_ambiguity_satellites";
    clear_outputs!([out_written, out_required; out => len], [solution]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let handle = c_try!(require_ref(solution, OP, "solution"));
        let values: Vec<SidereonRtkAmbiguitySatelliteOut> = handle
            .inner
            .ambiguity_satellites
            .iter()
            .map(|(id, satellite)| SidereonRtkAmbiguitySatelliteOut {
                id: rtk_id_token(id),
                sat_id: satellite_token_from_text(satellite),
            })
            .collect();
        write_list(OP, &values, out, len, out_written, out_required)
    })
}
