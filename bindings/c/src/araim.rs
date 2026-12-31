use super::*;
use crate::engine_error::{
    degrade_reason_name, engine_error_operation_boundary, record_engine_error,
    SidereonEngineErrorFamily,
};
use crate::geometry_source::write_list;
use serde_json::{json, Value};

// --- ARAIM integrity (sidereon_core::araim) ---------------------------------

/// One satellite row in an ARAIM geometry snapshot.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonAraimRow {
    /// Null-terminated satellite token.
    pub sat_id: *const c_char,
    /// Receiver-to-satellite ECEF unit line of sight.
    pub line_of_sight: SidereonLineOfSight,
    /// GNSS system as SidereonGnssSystem.
    pub system: u32,
    /// Elevation angle at the receiver, radians.
    pub elevation_rad: f64,
}

/// ARAIM geometry input. `rows` and `clock_systems` are caller-owned arrays.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonAraimGeometry {
    /// Satellite rows.
    pub rows: *const SidereonAraimRow,
    /// Number of satellite rows.
    pub row_count: usize,
    /// Receiver WGS84 geodetic position.
    pub receiver: SidereonGeodetic,
    /// Receiver-clock systems as SidereonGnssSystem values.
    pub clock_systems: *const u32,
    /// Number of receiver-clock systems.
    pub clock_system_count: usize,
}

/// Per-satellite ARAIM integrity and accuracy model without an identity.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonAraimSatelliteIsmModel {
    /// Integrity one-sigma SIS range error, meters.
    pub sigma_ura_m: f64,
    /// Accuracy and continuity one-sigma SIS range error, meters.
    pub sigma_ure_m: f64,
    /// Whether effective_sigma_int_m overrides the derived integrity sigma.
    pub has_effective_sigma_int_m: bool,
    /// Effective integrity one-sigma range error after local terms, meters.
    pub effective_sigma_int_m: f64,
    /// Whether effective_sigma_acc_m overrides the derived accuracy sigma.
    pub has_effective_sigma_acc_m: bool,
    /// Effective accuracy one-sigma range error after local terms, meters.
    pub effective_sigma_acc_m: f64,
    /// Nominal SIS bias bound, meters.
    pub b_nom_m: f64,
    /// Prior probability for a satellite fault.
    pub p_sat: f64,
}

/// Construct the ADD v3.0 dual-frequency satellite model at the given elevation.
/// The system must be supported by Appendix A.
///
/// Refused with SIDEREON_STATUS_INVALID_ARGUMENT and SIDEREON_ENGINE_ERROR_FAMILY_ARAIM
/// (kind "invalid_ism") are `sigma_ura_m`, `sigma_ure_m` and `b_nom_m` outside [0, 1e30] m,
/// a `p_sat` that is neither 0 nor in [1e-100, 1), and an elevation outside 5 to 90 degrees.
///
/// Safety: out must be writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_araim_satellite_ism_model_add_v3_0(
    system: u32,
    elevation_rad: f64,
    sigma_ura_m: f64,
    sigma_ure_m: f64,
    b_nom_m: f64,
    p_sat: f64,
    out: *mut SidereonAraimSatelliteIsmModel,
) -> SidereonStatus {
    const FN: &str = "sidereon_araim_satellite_ism_model_add_v3_0";
    clear_outputs!([out], []);
    engine_error_operation_boundary(FN, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, FN, "out"));
        let system = c_try!(gnss_system_from_c_code(FN, "system", system));
        match SatelliteIsmModel::add_v3_0(
            system,
            elevation_rad,
            sigma_ura_m,
            sigma_ure_m,
            b_nom_m,
            p_sat,
        ) {
            Ok(model) => {
                *out = SidereonAraimSatelliteIsmModel {
                    sigma_ura_m: model.sigma_ura_m,
                    sigma_ure_m: model.sigma_ure_m,
                    has_effective_sigma_int_m: model.effective_sigma_int_m.is_some(),
                    effective_sigma_int_m: model.effective_sigma_int_m.unwrap_or(0.0),
                    has_effective_sigma_acc_m: model.effective_sigma_acc_m.is_some(),
                    effective_sigma_acc_m: model.effective_sigma_acc_m.unwrap_or(0.0),
                    b_nom_m: model.b_nom_m,
                    p_sat: model.p_sat,
                };
                SidereonStatus::Ok
            }
            Err(error) => map_araim_error(FN, error),
        }
    })
}

/// Per-constellation ARAIM ISM default.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonAraimConstellationIsm {
    /// GNSS system as SidereonGnssSystem.
    pub system: u32,
    /// Prior probability for a constellation-wide fault.
    pub p_const: f64,
    /// Default satellite model for this constellation.
    pub default_sat: SidereonAraimSatelliteIsmModel,
}

/// Per-satellite ARAIM ISM override.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonAraimSatelliteIsm {
    /// Null-terminated satellite token.
    pub sat_id: *const c_char,
    /// Integrity one-sigma SIS range error, meters.
    pub sigma_ura_m: f64,
    /// Accuracy and continuity one-sigma SIS range error, meters.
    pub sigma_ure_m: f64,
    /// Whether effective_sigma_int_m overrides the derived integrity sigma.
    pub has_effective_sigma_int_m: bool,
    /// Effective integrity one-sigma range error after local terms, meters.
    pub effective_sigma_int_m: f64,
    /// Whether effective_sigma_acc_m overrides the derived accuracy sigma.
    pub has_effective_sigma_acc_m: bool,
    /// Effective accuracy one-sigma range error after local terms, meters.
    pub effective_sigma_acc_m: f64,
    /// Nominal SIS bias bound, meters.
    pub b_nom_m: f64,
    /// Prior probability for a satellite fault.
    pub p_sat: f64,
}

/// ARAIM integrity support message input. Arrays are caller-owned.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonAraimIsm {
    /// Per-constellation defaults.
    pub constellations: *const SidereonAraimConstellationIsm,
    /// Number of constellation rows.
    pub constellation_count: usize,
    /// Per-satellite overrides.
    pub satellites: *const SidereonAraimSatelliteIsm,
    /// Number of satellite override rows.
    pub satellite_count: usize,
}

/// Integrity and continuity risk allocation for one ARAIM solve.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonAraimIntegrityAllocation {
    /// Total probability of hazardous misleading information.
    pub phmi_total: f64,
    /// Vertical PHMI allocation.
    pub phmi_vert: f64,
    /// Horizontal PHMI allocation.
    pub phmi_hor: f64,
    /// Vertical false-alert allocation.
    pub pfa_vert: f64,
    /// Horizontal false-alert allocation.
    pub pfa_hor: f64,
    /// Maximum acceptable unmonitored fault probability mass.
    pub p_threshold_unmonitored: f64,
    /// Fault-prior threshold used for the effective monitor threshold.
    pub p_emt: f64,
    /// Maximum number of satellite and constellation faults in one mode. Zero keeps
    /// only the fault-free mode. SIDEREON_ARAIM_ALGORITHM_MAAST_AUTOMATIC determines
    /// its own maximum.
    pub max_fault_order: usize,
}

/// ARAIM protection-level summary. HPL, VPL, EMT, and accuracy sigma fields are
/// meters.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonAraimSummary {
    /// Horizontal protection level, meters. Infinite when phmi_hor is zero or
    /// available is false.
    pub hpl_m: f64,
    /// Vertical protection level, meters. Infinite when phmi_vert is zero or
    /// available is false.
    pub vpl_m: f64,
    /// All-in-view horizontal accuracy sigma, meters.
    pub sigma_acc_h_m: f64,
    /// All-in-view vertical accuracy sigma, meters.
    pub sigma_acc_v_m: f64,
    /// Effective monitor threshold, meters.
    pub emt_m: f64,
    /// Fault probability mass that is not monitored: modes that are not enumerated,
    /// unmonitorable modes, and modes that the second pass removes.
    pub p_unmonitored: f64,
    /// True when ARAIM met the allocation and all roots converged.
    pub available: bool,
    /// Alias for available, kept for compatibility.
    pub availability: bool,
    /// Number of fault-mode rows available.
    pub fault_mode_count: usize,
}

/// One ARAIM fault-mode row. Sigma, bias, and threshold arrays are local
/// `[east, north, up]` meters.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonAraimFaultMode {
    /// Number of excluded satellites for this mode.
    pub excluded_count: usize,
    /// Whether excluded_constellation carries a GNSS system.
    pub has_excluded_constellation: bool,
    /// Excluded constellation as SidereonGnssSystem when present.
    pub excluded_constellation: u32,
    /// Fault prior probability for this mode.
    pub prior: f64,
    /// Integrity sigma in local ENU, meters. Infinite when monitorable is false,
    /// as are the bias and the threshold.
    pub sigma_int_enu_m: [f64; 3],
    /// Nominal bias bound in local ENU, meters.
    pub bias_enu_m: [f64; 3],
    /// Separation monitor threshold in local ENU, meters.
    pub threshold_enu_m: [f64; 3],
    /// True when the remaining satellites give a position, see
    /// SIDEREON_FAULT_MODE_STATUS_UNMONITORABLE.
    pub monitorable: bool,
}

/// ARAIM protection-level result. Opaque to C. Create with sidereon_araim and
/// release with sidereon_araim_result_free.
pub struct SidereonAraimResult {
    pub(crate) inner: CoreAraimResult,
}

/// Initialize the ARAIM LPV-200 integrity allocation, with `p_emt` 1e-5. A
/// `p_emt` of 0, as in a struct filled with zeros, is used as it is stated.
///
/// Safety: out_allocation must point to a SidereonAraimIntegrityAllocation.
#[no_mangle]
pub unsafe extern "C" fn sidereon_araim_allocation_lpv_200(
    out_allocation: *mut SidereonAraimIntegrityAllocation,
) -> SidereonStatus {
    clear_outputs!([out_allocation], []);
    ffi_boundary(
        "sidereon_araim_allocation_lpv_200",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out_allocation,
                "sidereon_araim_allocation_lpv_200",
                "out_allocation"
            ));
            *out = araim_allocation_to_c(IntegrityAllocation::lpv_200());
            SidereonStatus::Ok
        },
    )
}

/// Run the ARAIM multi-hypothesis protection-level solve. HPL, VPL, EMT, and
/// accuracy sigma outputs are meters and are read from the result summary.
/// Uses the default two-pass WG-C Reference ADD v3.1 MHSS algorithm, honoring
/// `allocation->max_fault_order`.
///
/// The input doubles are taken as exact numbers, and every result is the exact
/// one rounded once: `hpl_m` and `vpl_m` up, all other numbers to the nearest
/// double. Results do not depend on the order of the satellites. Two jumps of the
/// risk whose separations and biases both differ, or the risk and its target,
/// count as equal if they agree to 3000 bits. Two different numbers of the
/// geometry are taken as equal by chance once in about 2^186.
///
/// Time and memory grow with the number of fault modes: about 1 s and 0.1 GB for
/// 150,000. Lists of millions of modes take up to 4 kB for each. A level at the
/// jump of a fault mode, mirrored satellites, and jumps that nearly agree take up
/// to about 50 ms for a few modes, and line-of-sight components or nominal biases
/// that are not zero but below `1e-120` up to 0.5 s.
///
/// Input limits:
/// - Effective integrity and accuracy one-sigma range errors must lie in
///   `[1e-30, 1e30]` m (`sigma_ura_m <= 1e30` m), with the largest-to-smallest
///   integrity sigma ratio and largest-to-smallest accuracy sigma ratio across
///   the geometry each at most `1e15`, nominal biases `b_nom_m` in `[0, 1e30]` m,
///   and fault priors (`p_sat`, `p_const`) equal to `0` or in `[1e-100, 1)`.
///   The accuracy sigma of a satellite must not exceed its integrity sigma.
///   Inputs outside these bounds return `SIDEREON_STATUS_INVALID_ARGUMENT` with
///   `SIDEREON_ENGINE_ERROR_FAMILY_ARAIM` (`kind = "invalid_ism"`).
/// - Allocation probabilities (`phmi_total`, `phmi_vert`, `phmi_hor`, `pfa_vert`,
///   `pfa_hor`, `p_threshold_unmonitored`, `p_emt`) must be `0` where allowed
///   (disabled axis, zero unmonitored threshold, or zero `pfa` on an active axis
///   when no fault modes are monitored; `p_emt`, where `0` takes every fault mode
///   into the EMT) or in `[1e-100, 1)`. `phmi_total` must be strictly positive, and `phmi_vert` and
///   `phmi_hor` cannot both be zero. Their sum must not exceed `phmi_total`,
///   `p_threshold_unmonitored` must be below `phmi_total`, and an axis with a zero
///   `phmi` takes a zero `pfa`. Violations return
///   `SIDEREON_STATUS_INVALID_ARGUMENT` with `SIDEREON_ENGINE_ERROR_FAMILY_ARAIM`
///   (`kind = "invalid_allocation"`).
/// - A list of fault modes that no memory can be reserved for returns
///   `SIDEREON_STATUS_SOLVE` (`kind = "numerical_failure"`). A system that promises
///   more memory than it has can still end the process.
///
/// Safety: geometry, ism, allocation, and out_result must point to their
/// documented storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_araim(
    geometry: *const SidereonAraimGeometry,
    ism: *const SidereonAraimIsm,
    allocation: *const SidereonAraimIntegrityAllocation,
    out_result: *mut *mut SidereonAraimResult,
) -> SidereonStatus {
    engine_error_operation_boundary("sidereon_araim", SidereonStatus::Panic, || {
        let out_result = c_try!(require_out(out_result, "sidereon_araim", "out_result"));
        *out_result = ptr::null_mut();
        let geometry = c_try!(require_ref(geometry, "sidereon_araim", "geometry"));
        let ism = c_try!(require_ref(ism, "sidereon_araim", "ism"));
        let allocation = c_try!(require_ref(allocation, "sidereon_araim", "allocation"));
        let geometry = c_try!(araim_geometry_from_c("sidereon_araim", geometry));
        let ism = c_try!(araim_ism_from_c("sidereon_araim", ism));
        let allocation = araim_allocation_from_c(allocation);
        match core_araim(&geometry, &ism, &allocation) {
            Ok(inner) => {
                write_boxed_handle(out_result, SidereonAraimResult { inner });
                SidereonStatus::Ok
            }
            Err(err) => map_araim_error("sidereon_araim", err),
        }
    })
}

/// Read ARAIM result summary fields. HPL, VPL, EMT, and accuracy sigma fields
/// are meters.
///
/// Safety: result must be a live handle; out_summary must point to a
/// SidereonAraimSummary.
#[no_mangle]
pub unsafe extern "C" fn sidereon_araim_result_summary(
    result: *const SidereonAraimResult,
    out_summary: *mut SidereonAraimSummary,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_araim_result_summary",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out_summary,
                "sidereon_araim_result_summary",
                "out_summary"
            ));
            *out = SidereonAraimSummary {
                hpl_m: 0.0,
                vpl_m: 0.0,
                sigma_acc_h_m: 0.0,
                sigma_acc_v_m: 0.0,
                emt_m: 0.0,
                p_unmonitored: 0.0,
                available: false,
                availability: false,
                fault_mode_count: 0,
            };
            let result = c_try!(require_ref(
                result,
                "sidereon_araim_result_summary",
                "result"
            ));
            *out = araim_summary_to_c(&result.inner);
            SidereonStatus::Ok
        },
    )
}

/// Copy ARAIM fault-mode rows. Sigma, bias, and threshold arrays are meters in
/// local `[east, north, up]` order. Uses the variable-length output contract.
///
/// Safety: result must be a live handle; out points to len SidereonAraimFaultMode
/// entries or NULL when len is 0; out_written and out_required point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_araim_result_fault_modes(
    result: *const SidereonAraimResult,
    out: *mut SidereonAraimFaultMode,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [result]);
    ffi_boundary(
        "sidereon_araim_result_fault_modes",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_araim_result_fault_modes",
                out_written,
                out_required
            ));
            let result = c_try!(require_ref(
                result,
                "sidereon_araim_result_fault_modes",
                "result"
            ));
            let values: Vec<SidereonAraimFaultMode> = result
                .inner
                .fault_modes
                .iter()
                .map(araim_fault_mode_to_c)
                .collect();
            c_try!(copy_prefix_to_c(
                "sidereon_araim_result_fault_modes",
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

/// Copy excluded satellite tokens for one ARAIM fault mode. Uses the
/// variable-length output contract.
///
/// Safety: result must be a live handle; out points to len
/// SidereonSatelliteToken entries or NULL when len is 0; out_written and
/// out_required point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_araim_result_fault_mode_excluded_sats(
    result: *const SidereonAraimResult,
    mode_index: usize,
    out: *mut SidereonSatelliteToken,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [result]);
    ffi_boundary(
        "sidereon_araim_result_fault_mode_excluded_sats",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_araim_result_fault_mode_excluded_sats",
                out_written,
                out_required
            ));
            let result = c_try!(require_ref(
                result,
                "sidereon_araim_result_fault_mode_excluded_sats",
                "result"
            ));
            let Some(mode) = result.inner.fault_modes.get(mode_index) else {
                set_last_error(format!(
                    "sidereon_araim_result_fault_mode_excluded_sats: mode_index {mode_index} out of range"
                ));
                return SidereonStatus::InvalidArgument;
            };
            let values: Vec<SidereonSatelliteToken> =
                mode.excluded.iter().copied().map(satellite_token).collect();
            c_try!(copy_prefix_to_c(
                "sidereon_araim_result_fault_mode_excluded_sats",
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

/// Release an ARAIM result handle. Passing NULL is a no-op.
///
/// Safety: result must be NULL or a live handle from sidereon_araim.
#[no_mangle]
pub unsafe extern "C" fn sidereon_araim_result_free(result: *mut SidereonAraimResult) {
    ffi_boundary("sidereon_araim_result_free", (), || {
        free_boxed(result);
    });
}

/// Compare two ARAIM results by value.
///
/// Safety: left and right must be live handles; out points to disjoint writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_araim_result_equal(
    left: *const SidereonAraimResult,
    right: *const SidereonAraimResult,
    out: *mut bool,
) -> SidereonStatus {
    const OP: &str = "sidereon_araim_result_equal";
    clear_outputs!([out], [left, right]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        c_try!(reject_output_overlaps_handle(OP, out, "out", left, "left"));
        c_try!(reject_output_overlaps_handle(
            OP, out, "out", right, "right"
        ));
        let left = c_try!(require_ref(left, OP, "left"));
        let right = c_try!(require_ref(right, OP, "right"));
        *out = left.inner == right.inner;
        SidereonStatus::Ok
    })
}

/// Algorithm selector for an ARAIM multi-hypothesis snapshot.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonAraimAlgorithm {
    /// Two-pass WG-C Reference ADD v3.1 MHSS algorithm up to the supplied
    /// max_fault_order (default). The vertical level is the smallest double at
    /// which the integrity equation holds, and the horizontal level the exact root
    /// of the sum of squares of both horizontal levels, rounded up.
    Conservative = 0,
    /// Single-pass WG-C Reference ADD v3.1 / v3.0 equations without the removal of
    /// modes in a second pass. The levels are the exact ones rounded to the nearest
    /// double.
    AddFirstPass = 1,
    /// Two-pass WG-C Reference ADD v3.1 MHSS algorithm with automatic maximum
    /// fault order derived from event probabilities and the unmonitored-risk
    /// threshold (Milestone 3 Report Annex A). The levels are rounded as those of
    /// the conservative algorithm.
    MaastAutomatic = 2,
}

/// Return the core default ARAIM algorithm.
#[no_mangle]
pub extern "C" fn sidereon_araim_algorithm_default() -> SidereonAraimAlgorithm {
    match sidereon_core::araim::AraimAlgorithm::default() {
        sidereon_core::araim::AraimAlgorithm::Conservative => SidereonAraimAlgorithm::Conservative,
        sidereon_core::araim::AraimAlgorithm::AddFirstPass => SidereonAraimAlgorithm::AddFirstPass,
        sidereon_core::araim::AraimAlgorithm::MaastAutomatic => {
            SidereonAraimAlgorithm::MaastAutomatic
        }
        _ => SidereonAraimAlgorithm::Conservative,
    }
}

/// Disposition of an enumerated ARAIM fault mode.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonFaultModeStatus {
    /// Retained in the final protection-level and monitor-threshold calculation.
    Monitored = 0,
    /// Excluded because the remaining satellites give no position: along some
    /// direction, the line-of-sight components of the satellites of each clock
    /// deviate from their mean by at most 2^-46 (root sum of squares).
    Unmonitorable = 1,
    /// Full-rank subset removed in the second allocation pass and moved to `p_unmonitored`.
    RemovedInAllocation = 2,
}

/// Detailed ARAIM protection-level result pairing an `SidereonAraimResult` with
/// per-mode status values. Opaque to C. Create with `sidereon_araim_detailed`
/// and release with `sidereon_araim_detailed_result_free`.
pub struct SidereonAraimDetailedResult {
    inner: sidereon_core::araim::AraimDetailedResult,
}

fn araim_algorithm_from_c(
    fn_name: &str,
    code: u32,
) -> Result<sidereon_core::araim::AraimAlgorithm, SidereonStatus> {
    match code {
        x if x == SidereonAraimAlgorithm::Conservative as u32 => {
            Ok(sidereon_core::araim::AraimAlgorithm::Conservative)
        }
        x if x == SidereonAraimAlgorithm::AddFirstPass as u32 => {
            Ok(sidereon_core::araim::AraimAlgorithm::AddFirstPass)
        }
        x if x == SidereonAraimAlgorithm::MaastAutomatic as u32 => {
            Ok(sidereon_core::araim::AraimAlgorithm::MaastAutomatic)
        }
        other => {
            set_last_error(format!("{fn_name}: invalid algorithm {other}"));
            Err(SidereonStatus::InvalidArgument)
        }
    }
}

fn fault_mode_status_to_c(
    operation: &str,
    status: sidereon_core::araim::FaultModeStatus,
) -> Result<SidereonFaultModeStatus, SidereonStatus> {
    let value = match status {
        sidereon_core::araim::FaultModeStatus::Monitored => SidereonFaultModeStatus::Monitored,
        sidereon_core::araim::FaultModeStatus::Unmonitorable => {
            SidereonFaultModeStatus::Unmonitorable
        }
        sidereon_core::araim::FaultModeStatus::RemovedInAllocation => {
            SidereonFaultModeStatus::RemovedInAllocation
        }
        _ => {
            return Err(extra_invalid_arg(
                operation,
                "unknown ARAIM fault mode status",
            ))
        }
    };
    Ok(value)
}

/// Run the ARAIM multi-hypothesis protection-level solve with an explicit algorithm.
///
/// Results are exact and rounded once as in `sidereon_araim`; see
/// `SidereonAraimAlgorithm` for the rounding of the levels.
///
/// Input limits match `sidereon_araim`: effective range sigmas in `[1e-30, 1e30]` m
/// (`sigma_ura_m <= 1e30` m), integrity and accuracy sigma ratios at most `1e15`,
/// no accuracy sigma above the integrity sigma of the same satellite, biases
/// `b_nom_m` in `[0, 1e30]` m, fault priors `0` or in `[1e-100, 1)`
/// (`invalid_ism`), and allocation probabilities `0` where allowed (not both
/// `phmi_vert` and `phmi_hor` zero; `phmi_total > 0`; `p_emt == 0.0` is taken as
/// stated) or in `[1e-100, 1)` (`invalid_allocation`). A list of fault modes
/// that no memory can be reserved for returns `SIDEREON_STATUS_SOLVE`
/// (`numerical_failure`).
///
/// Safety: geometry, ism, allocation, and out_result must point to their
/// documented storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_araim_with_algorithm(
    geometry: *const SidereonAraimGeometry,
    ism: *const SidereonAraimIsm,
    allocation: *const SidereonAraimIntegrityAllocation,
    algorithm: u32,
    out_result: *mut *mut SidereonAraimResult,
) -> SidereonStatus {
    const OP: &str = "sidereon_araim_with_algorithm";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_result = c_try!(require_out(out_result, OP, "out_result"));
        *out_result = ptr::null_mut();
        let geometry = c_try!(require_ref(geometry, OP, "geometry"));
        let ism = c_try!(require_ref(ism, OP, "ism"));
        let allocation = c_try!(require_ref(allocation, OP, "allocation"));
        let algorithm = c_try!(araim_algorithm_from_c(OP, algorithm));
        let geometry = c_try!(araim_geometry_from_c(OP, geometry));
        let ism = c_try!(araim_ism_from_c(OP, ism));
        let allocation = araim_allocation_from_c(allocation);
        match sidereon_core::araim::araim_with_algorithm(&geometry, &ism, &allocation, algorithm) {
            Ok(inner) => {
                write_boxed_handle(out_result, SidereonAraimResult { inner });
                SidereonStatus::Ok
            }
            Err(err) => map_araim_error(OP, err),
        }
    })
}

/// Run the ARAIM multi-hypothesis protection-level solve with an explicit algorithm
/// and retain per-mode disposition statuses.
///
/// Results are exact and rounded once as in `sidereon_araim`; see
/// `SidereonAraimAlgorithm` for the rounding of the levels.
///
/// Input limits match `sidereon_araim`: effective range sigmas in `[1e-30, 1e30]` m
/// (`sigma_ura_m <= 1e30` m), integrity and accuracy sigma ratios at most `1e15`,
/// no accuracy sigma above the integrity sigma of the same satellite, biases
/// `b_nom_m` in `[0, 1e30]` m, fault priors `0` or in `[1e-100, 1)`
/// (`invalid_ism`), and allocation probabilities `0` where allowed (not both
/// `phmi_vert` and `phmi_hor` zero; `phmi_total > 0`; `p_emt == 0.0` is taken as
/// stated) or in `[1e-100, 1)` (`invalid_allocation`). A list of fault modes
/// that no memory can be reserved for returns `SIDEREON_STATUS_SOLVE`
/// (`numerical_failure`).
///
/// Safety: geometry, ism, allocation, and out_result must point to their
/// documented storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_araim_detailed(
    geometry: *const SidereonAraimGeometry,
    ism: *const SidereonAraimIsm,
    allocation: *const SidereonAraimIntegrityAllocation,
    algorithm: u32,
    out_result: *mut *mut SidereonAraimDetailedResult,
) -> SidereonStatus {
    const OP: &str = "sidereon_araim_detailed";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_result = c_try!(require_out(out_result, OP, "out_result"));
        *out_result = ptr::null_mut();
        let geometry = c_try!(require_ref(geometry, OP, "geometry"));
        let ism = c_try!(require_ref(ism, OP, "ism"));
        let allocation = c_try!(require_ref(allocation, OP, "allocation"));
        let algorithm = c_try!(araim_algorithm_from_c(OP, algorithm));
        let geometry = c_try!(araim_geometry_from_c(OP, geometry));
        let ism = c_try!(araim_ism_from_c(OP, ism));
        let allocation = araim_allocation_from_c(allocation);
        match sidereon_core::araim::araim_detailed(&geometry, &ism, &allocation, algorithm) {
            Ok(inner) => {
                write_boxed_handle(out_result, SidereonAraimDetailedResult { inner });
                SidereonStatus::Ok
            }
            Err(err) => map_araim_error(OP, err),
        }
    })
}

/// Copy the underlying `SidereonAraimResult` handle from a detailed ARAIM result.
/// Release the returned handle with `sidereon_araim_result_free`.
///
/// Safety: detailed is live; out_result points to disjoint writable handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_araim_detailed_result_result(
    detailed: *const SidereonAraimDetailedResult,
    out_result: *mut *mut SidereonAraimResult,
) -> SidereonStatus {
    const OP: &str = "sidereon_araim_detailed_result_result";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out_result = c_try!(require_out(out_result, OP, "out_result"));
        c_try!(reject_output_overlaps_handle(
            OP,
            out_result,
            "out_result",
            detailed,
            "detailed"
        ));
        *out_result = ptr::null_mut();
        let detailed = c_try!(require_ref(detailed, OP, "detailed"));
        write_boxed_handle(
            out_result,
            SidereonAraimResult {
                inner: detailed.inner.result.clone(),
            },
        );
        SidereonStatus::Ok
    })
}

/// Copy per-mode disposition statuses aligned with `fault_modes`.
/// Uses the variable-length output contract.
///
/// Safety: detailed is live; out points to capacity SidereonFaultModeStatus entries
/// or is NULL when capacity is 0; all outputs are writable and disjoint.
#[no_mangle]
pub unsafe extern "C" fn sidereon_araim_detailed_result_mode_statuses(
    detailed: *const SidereonAraimDetailedResult,
    out: *mut SidereonFaultModeStatus,
    capacity: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_araim_detailed_result_mode_statuses";
    clear_outputs!([out_written, out_required; out => capacity], [detailed]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_handle_copy_counts(
            OP,
            out,
            capacity,
            out_written,
            out_required,
            detailed,
            "detailed"
        ));
        let detailed = c_try!(require_ref(detailed, OP, "detailed"));
        let values = c_try!(detailed
            .inner
            .mode_statuses
            .iter()
            .copied()
            .map(|status| fault_mode_status_to_c(OP, status))
            .collect::<Result<Vec<_>, _>>());
        c_try!(copy_prefix_to_c(
            OP,
            "out",
            &values,
            out,
            capacity,
            out_written,
            out_required
        ));
        SidereonStatus::Ok
    })
}

/// Compare two detailed ARAIM results by value.
///
/// Safety: left and right are live handles; out points to disjoint writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_araim_detailed_result_equal(
    left: *const SidereonAraimDetailedResult,
    right: *const SidereonAraimDetailedResult,
    out: *mut bool,
) -> SidereonStatus {
    const OP: &str = "sidereon_araim_detailed_result_equal";
    clear_outputs!([out], [left, right]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        c_try!(reject_output_overlaps_handle(OP, out, "out", left, "left"));
        c_try!(reject_output_overlaps_handle(
            OP, out, "out", right, "right"
        ));
        let left = c_try!(require_ref(left, OP, "left"));
        let right = c_try!(require_ref(right, OP, "right"));
        *out = left.inner == right.inner;
        SidereonStatus::Ok
    })
}

/// Release a detailed ARAIM result handle. Passing NULL is a no-op.
///
/// Safety: result must be NULL or a live handle from `sidereon_araim_detailed`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_araim_detailed_result_free(
    result: *mut SidereonAraimDetailedResult,
) {
    ffi_boundary("sidereon_araim_detailed_result_free", (), || {
        free_boxed(result);
    });
}

fn araim_allocation_to_c(value: IntegrityAllocation) -> SidereonAraimIntegrityAllocation {
    SidereonAraimIntegrityAllocation {
        phmi_total: value.phmi_total,
        phmi_vert: value.phmi_vert,
        phmi_hor: value.phmi_hor,
        pfa_vert: value.pfa_vert,
        pfa_hor: value.pfa_hor,
        p_threshold_unmonitored: value.p_threshold_unmonitored,
        p_emt: value.p_emt,
        max_fault_order: value.max_fault_order,
    }
}

fn araim_allocation_from_c(value: &SidereonAraimIntegrityAllocation) -> IntegrityAllocation {
    IntegrityAllocation {
        phmi_total: value.phmi_total,
        phmi_vert: value.phmi_vert,
        phmi_hor: value.phmi_hor,
        pfa_vert: value.pfa_vert,
        pfa_hor: value.pfa_hor,
        p_threshold_unmonitored: value.p_threshold_unmonitored,
        p_emt: value.p_emt,
        max_fault_order: value.max_fault_order,
    }
}

pub(crate) unsafe fn araim_geometry_from_c(
    fn_name: &str,
    value: &SidereonAraimGeometry,
) -> Result<AraimGeometry, SidereonStatus> {
    let rows = require_slice(value.rows, value.row_count, fn_name, "geometry.rows")?;
    let mut parsed_rows = Vec::with_capacity(rows.len());
    for (idx, row) in rows.iter().enumerate() {
        let id = parse_satellite_token(fn_name, row.sat_id)?;
        let system =
            gnss_system_from_c_code(fn_name, &format!("geometry.rows[{idx}].system"), row.system)?;
        parsed_rows.push(AraimRow {
            id,
            line_of_sight: LineOfSight::new(
                row.line_of_sight.e_x,
                row.line_of_sight.e_y,
                row.line_of_sight.e_z,
            ),
            system,
            elevation_rad: row.elevation_rad,
        });
    }
    let receiver = geodetic_to_wgs84(fn_name, "geometry.receiver", value.receiver)?;
    let raw_systems = require_slice(
        value.clock_systems,
        value.clock_system_count,
        fn_name,
        "geometry.clock_systems",
    )?;
    let mut clock_systems = Vec::with_capacity(raw_systems.len());
    for (idx, &system) in raw_systems.iter().enumerate() {
        clock_systems.push(gnss_system_from_c_code(
            fn_name,
            &format!("geometry.clock_systems[{idx}]"),
            system,
        )?);
    }
    // The caller supplies the rows directly, so no UT1 was read to form them.
    Ok(AraimGeometry {
        rows: parsed_rows,
        receiver,
        clock_systems,
        ut1_degraded: None,
    })
}

pub(crate) unsafe fn araim_ism_from_c(
    fn_name: &str,
    value: &SidereonAraimIsm,
) -> Result<Ism, SidereonStatus> {
    let raw_constellations = require_slice(
        value.constellations,
        value.constellation_count,
        fn_name,
        "ism.constellations",
    )?;
    let mut constellations = Vec::with_capacity(raw_constellations.len());
    for (idx, row) in raw_constellations.iter().enumerate() {
        let system = gnss_system_from_c_code(
            fn_name,
            &format!("ism.constellations[{idx}].system"),
            row.system,
        )?;
        constellations.push(ConstellationIsm::new(
            system,
            row.p_const,
            araim_sat_model_from_c(row.default_sat),
        ));
    }

    let raw_satellites = require_slice(
        value.satellites,
        value.satellite_count,
        fn_name,
        "ism.satellites",
    )?;
    let mut satellites = Vec::with_capacity(raw_satellites.len());
    for row in raw_satellites {
        let id = parse_satellite_token(fn_name, row.sat_id)?;
        satellites.push(
            if row.has_effective_sigma_int_m || row.has_effective_sigma_acc_m {
                SatelliteIsm::new_with_effective_sigmas(
                    id,
                    row.sigma_ura_m,
                    row.sigma_ure_m,
                    row.b_nom_m,
                    row.p_sat,
                    row.effective_sigma_int_m,
                    row.effective_sigma_acc_m,
                )
            } else {
                SatelliteIsm::new(id, row.sigma_ura_m, row.sigma_ure_m, row.b_nom_m, row.p_sat)
            },
        );
    }
    Ok(Ism::new(constellations, satellites))
}

/// The geometry of a finished position solution for ARAIM. Release it with
/// sidereon_araim_solution_geometry_free.
pub struct SidereonAraimSolutionGeometry {
    inner: AraimGeometry,
    // The rows of the view point into these texts.
    _tokens: Vec<std::ffi::CString>,
    rows: Vec<SidereonAraimRow>,
    clock_systems: Vec<u32>,
}

/// Form the geometry for ARAIM from a finished position solution: the lines of
/// sight from its position to its satellites at the receive time t_rx_j2000_s,
/// seconds since J2000, over the ephemeris source it was solved with.
///
/// Safety: solution must be a live handle; source must be a live reference;
/// out_geometry must point to a handle pointer.
#[no_mangle]
pub unsafe extern "C" fn sidereon_araim_geometry_from_spp_solution(
    solution: *const SidereonSppSolution,
    source: *const SidereonEphemerisSourceRef,
    t_rx_j2000_s: f64,
    out_geometry: *mut *mut SidereonAraimSolutionGeometry,
) -> SidereonStatus {
    const OP: &str = "sidereon_araim_geometry_from_spp_solution";
    clear_outputs!(
        [out_geometry],
        [solution, source],
        [crate::source_ranges(source)]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_geometry, OP, "out_geometry"));
        let solution = c_try!(require_ref(solution, OP, "solution"));
        let result = c_try!(crate::ephemeris_source::with_ephemeris_source(
            OP,
            source,
            |source| AraimGeometry::from_receiver_solution(&solution.inner, source, t_rx_j2000_s)
        ));
        let inner = match result {
            Ok(inner) => inner,
            Err(error) => return map_araim_error(OP, error),
        };
        let tokens: Vec<_> = inner
            .rows
            .iter()
            .map(|row| std::ffi::CString::new(row.id.to_string()).unwrap_or_default())
            .collect();
        let rows = inner
            .rows
            .iter()
            .zip(&tokens)
            .map(|(row, token)| SidereonAraimRow {
                sat_id: token.as_ptr(),
                line_of_sight: SidereonLineOfSight {
                    e_x: row.line_of_sight.e_x,
                    e_y: row.line_of_sight.e_y,
                    e_z: row.line_of_sight.e_z,
                },
                system: gnss_system_to_c(row.system) as u32,
                elevation_rad: row.elevation_rad,
            })
            .collect();
        let clock_systems = inner
            .clock_systems
            .iter()
            .map(|&system| gnss_system_to_c(system) as u32)
            .collect();
        write_boxed_handle(
            out,
            SidereonAraimSolutionGeometry {
                inner,
                _tokens: tokens,
                rows,
                clock_systems,
            },
        );
        SidereonStatus::Ok
    })
}

/// Give the geometry as the input of the ARAIM functions. Its lists belong to the
/// handle and are valid until the handle is released.
///
/// Safety: geometry must be a live handle and out_view must be writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_araim_solution_geometry_view(
    geometry: *const SidereonAraimSolutionGeometry,
    out_view: *mut SidereonAraimGeometry,
) -> SidereonStatus {
    const OP: &str = "sidereon_araim_solution_geometry_view";
    clear_outputs!([out_view], [geometry]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_view, OP, "out_view"));
        let handle = c_try!(require_ref(geometry, OP, "geometry"));
        *out = SidereonAraimGeometry {
            rows: handle.rows.as_ptr(),
            row_count: handle.rows.len(),
            receiver: SidereonGeodetic {
                lat_rad: handle.inner.receiver.lat_rad,
                lon_rad: handle.inner.receiver.lon_rad,
                height_m: handle.inner.receiver.height_m,
            },
            clock_systems: handle.clock_systems.as_ptr(),
            clock_system_count: handle.clock_systems.len(),
        };
        SidereonStatus::Ok
    })
}

/// Tell whether a satellite position of the geometry read UT1 outside the UT1
/// table, and on which side.
///
/// Safety: geometry must be a live handle and out_degradation must be writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_araim_solution_geometry_ut1_degradation(
    geometry: *const SidereonAraimSolutionGeometry,
    out_degradation: *mut SidereonUt1Degradation,
) -> SidereonStatus {
    const OP: &str = "sidereon_araim_solution_geometry_ut1_degradation";
    clear_outputs!([out_degradation], [geometry]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_degradation, OP, "out_degradation"));
        let handle = c_try!(require_ref(geometry, OP, "geometry"));
        *out = SidereonUt1Degradation::from_core(handle.inner.ut1_degraded);
        SidereonStatus::Ok
    })
}

/// Release the geometry of a position solution. Passing NULL is a no-op.
///
/// Safety: geometry must be NULL or a live handle that was not released.
#[no_mangle]
pub unsafe extern "C" fn sidereon_araim_solution_geometry_free(
    geometry: *mut SidereonAraimSolutionGeometry,
) {
    ffi_boundary("sidereon_araim_solution_geometry_free", (), || {
        free_boxed(geometry)
    });
}

/// One fault mode ARAIM monitors, before a protection level is formed.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SidereonAraimFaultHypothesis {
    /// Number of satellites the mode takes out.
    pub excluded_count: usize,
    /// Whether the mode takes out a whole constellation.
    pub has_excluded_constellation: bool,
    /// That constellation, a SidereonGnssSystem code.
    pub excluded_constellation: u32,
    /// Prior probability of the mode.
    pub prior: f64,
}

/// The fault modes of a geometry. Release it with
/// sidereon_araim_fault_hypotheses_free.
pub struct SidereonAraimFaultHypotheses {
    inner: Vec<sidereon_core::araim::FaultHypothesis>,
}

/// List the fault modes that ARAIM monitors for a geometry, with their prior
/// probabilities and without a protection level. The first one takes out
/// nothing. The limits of the inputs are those of sidereon_araim.
///
/// Safety: geometry, ism and allocation must point to their documented storage;
/// out_modes must point to a handle pointer.
#[no_mangle]
pub unsafe extern "C" fn sidereon_araim_enumerate_fault_modes(
    geometry: *const SidereonAraimGeometry,
    ism: *const SidereonAraimIsm,
    allocation: *const SidereonAraimIntegrityAllocation,
    out_modes: *mut *mut SidereonAraimFaultHypotheses,
) -> SidereonStatus {
    const OP: &str = "sidereon_araim_enumerate_fault_modes";
    clear_outputs!([out_modes], [geometry, ism, allocation]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_modes, OP, "out_modes"));
        let geometry = c_try!(require_ref(geometry, OP, "geometry"));
        let ism = c_try!(require_ref(ism, OP, "ism"));
        let allocation = c_try!(require_ref(allocation, OP, "allocation"));
        let geometry = c_try!(araim_geometry_from_c(OP, geometry));
        let ism = c_try!(araim_ism_from_c(OP, ism));
        let allocation = araim_allocation_from_c(allocation);
        match sidereon_core::araim::enumerate_fault_modes(&geometry, &ism, &allocation) {
            Ok(inner) => {
                write_boxed_handle(out, SidereonAraimFaultHypotheses { inner });
                SidereonStatus::Ok
            }
            Err(error) => map_araim_error(OP, error),
        }
    })
}

/// Copy the fault modes.
///
/// Safety: modes must be a live handle; out must point to len entries or be NULL
/// when len is 0; out_written and out_required must point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_araim_fault_hypotheses_rows(
    modes: *const SidereonAraimFaultHypotheses,
    out: *mut SidereonAraimFaultHypothesis,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_araim_fault_hypotheses_rows";
    clear_outputs!([out_written, out_required; out => len], [modes]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let handle = c_try!(require_ref(modes, OP, "modes"));
        let values: Vec<SidereonAraimFaultHypothesis> = handle
            .inner
            .iter()
            .map(|mode| SidereonAraimFaultHypothesis {
                excluded_count: mode.excluded.len(),
                has_excluded_constellation: mode.excluded_constellation.is_some(),
                excluded_constellation: mode
                    .excluded_constellation
                    .map_or(0, |system| gnss_system_to_c(system) as u32),
                prior: mode.prior,
            })
            .collect();
        write_list(OP, &values, out, len, out_written, out_required)
    })
}

/// Copy the satellites that one fault mode takes out.
///
/// Safety: modes must be a live handle; out must point to len entries or be NULL
/// when len is 0; out_written and out_required must point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_araim_fault_hypotheses_excluded_satellites(
    modes: *const SidereonAraimFaultHypotheses,
    mode_index: usize,
    out: *mut SidereonSatelliteToken,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_araim_fault_hypotheses_excluded_satellites";
    clear_outputs!([out_written, out_required; out => len], [modes]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let handle = c_try!(require_ref(modes, OP, "modes"));
        let values: Vec<SidereonSatelliteToken> = {
            let mode = c_try!(handle.inner.get(mode_index).ok_or_else(|| {
                extra_invalid_arg(
                    OP,
                    format!(
                        "mode_index {mode_index} out of range ({} modes)",
                        handle.inner.len()
                    ),
                )
            }));
            mode.excluded.iter().copied().map(satellite_token).collect()
        };
        write_list(OP, &values, out, len, out_written, out_required)
    })
}

/// Release a list of fault modes. Passing NULL is a no-op.
///
/// Safety: modes must be NULL or a live handle that was not released.
#[no_mangle]
pub unsafe extern "C" fn sidereon_araim_fault_hypotheses_free(
    modes: *mut SidereonAraimFaultHypotheses,
) {
    ffi_boundary("sidereon_araim_fault_hypotheses_free", (), || {
        free_boxed(modes)
    });
}

fn araim_node(kind: &str, fields: Value) -> Value {
    json!({
        "kind": kind,
        "fields": fields,
    })
}

pub(crate) fn araim_error_value(error: &AraimError) -> Value {
    use AraimError as E;
    match error {
        E::UnsupportedConstellation(system) => araim_node(
            "unsupported_constellation",
            json!({"system": gnss_system_to_c(*system) as u32}),
        ),
        E::InsufficientGeometry => araim_node("insufficient_geometry", json!({})),
        E::UnmonitorableFaultMass => araim_node("unmonitorable_fault_mass", json!({})),
        E::NumericalFailure => araim_node("numerical_failure", json!({})),
        E::InvalidIsm => araim_node("invalid_ism", json!({})),
        E::InvalidAllocation => araim_node("invalid_allocation", json!({})),
        E::Ut1OutsideCoverage(reason) => araim_node(
            "ut1_outside_coverage",
            json!({
                "reason": degrade_reason_name(*reason),
            }),
        ),
    }
}

pub(crate) fn map_araim_error_retaining(fn_name: &str, err: &AraimError) -> SidereonStatus {
    set_last_error(format!("{fn_name}: {err}"));
    match err {
        AraimError::UnsupportedConstellation(_)
        | AraimError::InvalidIsm
        | AraimError::InvalidAllocation => SidereonStatus::InvalidArgument,
        AraimError::InsufficientGeometry
        | AraimError::UnmonitorableFaultMass
        | AraimError::NumericalFailure => SidereonStatus::Solve,
        AraimError::Ut1OutsideCoverage(_) => SidereonStatus::Ut1OutsideCoverage,
    }
}

fn map_araim_error(fn_name: &str, err: AraimError) -> SidereonStatus {
    record_engine_error(
        SidereonEngineErrorFamily::Araim,
        fn_name,
        araim_error_value(&err),
    );
    map_araim_error_retaining(fn_name, &err)
}

fn araim_summary_to_c(value: &CoreAraimResult) -> SidereonAraimSummary {
    SidereonAraimSummary {
        hpl_m: value.hpl_m,
        vpl_m: value.vpl_m,
        sigma_acc_h_m: value.sigma_acc_h_m,
        sigma_acc_v_m: value.sigma_acc_v_m,
        emt_m: value.emt_m,
        p_unmonitored: value.p_unmonitored,
        available: value.available,
        availability: value.available,
        fault_mode_count: value.fault_modes.len(),
    }
}

fn araim_fault_mode_to_c(value: &sidereon_core::araim::FaultMode) -> SidereonAraimFaultMode {
    SidereonAraimFaultMode {
        excluded_count: value.excluded.len(),
        has_excluded_constellation: value.excluded_constellation.is_some(),
        excluded_constellation: value
            .excluded_constellation
            .map(|system| gnss_system_to_c(system) as u32)
            .unwrap_or(SidereonGnssSystem::Gps as u32),
        prior: value.prior,
        sigma_int_enu_m: value.sigma_int_enu_m,
        bias_enu_m: value.bias_enu_m,
        threshold_enu_m: value.threshold_enu_m,
        monitorable: value.monitorable,
    }
}

fn araim_sat_model_from_c(value: SidereonAraimSatelliteIsmModel) -> SatelliteIsmModel {
    if value.has_effective_sigma_int_m || value.has_effective_sigma_acc_m {
        SatelliteIsmModel::new_with_effective_sigmas(
            value.sigma_ura_m,
            value.sigma_ure_m,
            value.b_nom_m,
            value.p_sat,
            value.effective_sigma_int_m,
            value.effective_sigma_acc_m,
        )
    } else {
        SatelliteIsmModel::new(
            value.sigma_ura_m,
            value.sigma_ure_m,
            value.b_nom_m,
            value.p_sat,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine_error::{
        clear_engine_error, sidereon_last_engine_error_info, sidereon_last_engine_error_payload,
        SidereonEngineErrorInfo,
    };
    use sidereon_core::astro::time::DegradeReason;

    #[test]
    fn the_add_model_refuses_values_outside_its_limits() {
        let model = |[ura, ure, bias, p_sat]: [f64; 4]| unsafe {
            let mut out = std::mem::MaybeUninit::uninit();
            let status = sidereon_araim_satellite_ism_model_add_v3_0(
                SidereonGnssSystem::Gps as u32,
                std::f64::consts::FRAC_PI_2,
                ura,
                ure,
                bias,
                p_sat,
                out.as_mut_ptr(),
            );
            (status, out.assume_init().effective_sigma_int_m)
        };
        assert_eq!(model([1e30, 1e30, 1e30, 0.0]), (SidereonStatus::Ok, 1e30));
        for values in [
            [1.1e30, 0.5, 0.5, 1e-5],
            [0.75, 1.1e30, 0.5, 1e-5],
            [-1.0, 0.5, 0.5, 1e-5],
            [0.75, 0.5, 1.1e30, 1e-5],
            [0.75, 0.5, -1.0, 1e-5],
            [0.75, 0.5, 0.5, 1e-101],
            [0.75, 0.5, 0.5, 1.0],
            [0.75, 0.5, 0.5, f64::NAN],
        ] {
            assert_eq!(
                model(values),
                (SidereonStatus::InvalidArgument, 0.0),
                "{values:?}"
            );
        }
    }

    #[test]
    fn table_driven_araim_error_mapping() {
        let cases = [
            (
                AraimError::InsufficientGeometry,
                "insufficient_geometry",
                json!({}),
                SidereonStatus::Solve,
            ),
            (
                AraimError::UnmonitorableFaultMass,
                "unmonitorable_fault_mass",
                json!({}),
                SidereonStatus::Solve,
            ),
            (
                AraimError::NumericalFailure,
                "numerical_failure",
                json!({}),
                SidereonStatus::Solve,
            ),
            (
                AraimError::InvalidIsm,
                "invalid_ism",
                json!({}),
                SidereonStatus::InvalidArgument,
            ),
            (
                AraimError::InvalidAllocation,
                "invalid_allocation",
                json!({}),
                SidereonStatus::InvalidArgument,
            ),
            (
                AraimError::Ut1OutsideCoverage(DegradeReason::BeforeCoverage),
                "ut1_outside_coverage",
                json!({"reason": "before_coverage"}),
                SidereonStatus::Ut1OutsideCoverage,
            ),
            (
                AraimError::Ut1OutsideCoverage(DegradeReason::AfterCoverage),
                "ut1_outside_coverage",
                json!({"reason": "after_coverage"}),
                SidereonStatus::Ut1OutsideCoverage,
            ),
        ];

        for (err, kind, fields, status) in cases {
            let v = araim_error_value(&err);
            assert_eq!(v["kind"], json!(kind));
            assert_eq!(v["fields"], fields);
            assert_eq!(map_araim_error_retaining("test", &err), status);
        }
    }

    const INV_SQRT_3: f64 = 0.577_350_269_189_625_8;

    fn last_error_kind() -> Value {
        let (info, payload) = crate::engine_error::snapshot_engine_error_for_test().unwrap();
        assert_eq!(info.family, SidereonEngineErrorFamily::Araim);
        let payload: Value = serde_json::from_str(&payload).unwrap();
        payload["error"]["kind"].clone()
    }

    #[test]
    fn satellites_of_one_elevation_give_no_position_and_sigmas_are_checked() {
        // Without G01 the other six have the same up component at latitude and
        // longitude zero, where up is the x axis.
        let tokens = [c"G01", c"G02", c"G03", c"G04", c"G05", c"G06", c"G07"];
        let rows: Vec<_> = tokens
            .iter()
            .enumerate()
            .map(|(index, token)| {
                let elevation_rad: f64 = if index == 0 { 0.35 } else { 0.85 };
                let azimuth = 0.9 * index as f64;
                SidereonAraimRow {
                    sat_id: token.as_ptr(),
                    line_of_sight: SidereonLineOfSight {
                        e_x: elevation_rad.sin(),
                        e_y: elevation_rad.cos() * azimuth.sin(),
                        e_z: elevation_rad.cos() * azimuth.cos(),
                    },
                    system: SidereonGnssSystem::Gps as u32,
                    elevation_rad,
                }
            })
            .collect();
        let clock_systems = [SidereonGnssSystem::Gps as u32];
        let geometry = SidereonAraimGeometry {
            rows: rows.as_ptr(),
            row_count: rows.len(),
            receiver: SidereonGeodetic {
                lat_rad: 0.0,
                lon_rad: 0.0,
                height_m: 0.0,
            },
            clock_systems: clock_systems.as_ptr(),
            clock_system_count: clock_systems.len(),
        };
        let allocation = araim_allocation_to_c(IntegrityAllocation::lpv_200());
        let solve = |sigma_acc_m: f64, algorithm: SidereonAraimAlgorithm| {
            let constellation = SidereonAraimConstellationIsm {
                system: SidereonGnssSystem::Gps as u32,
                p_const: 1.0e-8,
                default_sat: SidereonAraimSatelliteIsmModel {
                    sigma_ura_m: 1.0,
                    sigma_ure_m: 0.5,
                    has_effective_sigma_int_m: true,
                    effective_sigma_int_m: 1.0,
                    has_effective_sigma_acc_m: true,
                    effective_sigma_acc_m: sigma_acc_m,
                    b_nom_m: 0.1,
                    p_sat: 1.0e-5,
                },
            };
            let ism = SidereonAraimIsm {
                constellations: &constellation,
                constellation_count: 1,
                satellites: ptr::null(),
                satellite_count: 0,
            };
            let mut detailed = ptr::null_mut();
            let status = unsafe {
                sidereon_araim_detailed(
                    &geometry,
                    &ism,
                    &allocation,
                    algorithm as u32,
                    &mut detailed,
                )
            };
            (status, detailed)
        };
        for algorithm in [
            SidereonAraimAlgorithm::Conservative,
            SidereonAraimAlgorithm::AddFirstPass,
            SidereonAraimAlgorithm::MaastAutomatic,
        ] {
            let (status, detailed) = solve(0.5, algorithm);
            assert_eq!(status, SidereonStatus::Ok);
            let inner = unsafe { &(*detailed).inner };
            let summary = araim_summary_to_c(&inner.result);
            assert!(!summary.available && !summary.availability);
            assert_eq!([summary.hpl_m, summary.vpl_m], [f64::INFINITY; 2]);
            let index = inner
                .result
                .fault_modes
                .iter()
                .position(|mode| mode.excluded.len() == 1 && mode.excluded[0].prn == 1)
                .unwrap();
            let mode = araim_fault_mode_to_c(&inner.result.fault_modes[index]);
            assert!(!mode.monitorable);
            assert_eq!(mode.sigma_int_enu_m, [f64::INFINITY; 3]);
            assert_eq!(
                fault_mode_status_to_c("test", inner.mode_statuses[index]),
                Ok(SidereonFaultModeStatus::Unmonitorable)
            );
            unsafe { sidereon_araim_detailed_result_free(detailed) };
        }

        // The accuracy sigma of a satellite must not exceed its integrity sigma.
        let (status, detailed) = solve(1.5, SidereonAraimAlgorithm::Conservative);
        assert_eq!(status, SidereonStatus::InvalidArgument);
        assert!(detailed.is_null());
        assert_eq!(last_error_kind(), "invalid_ism");
    }

    #[test]
    fn a_stated_p_emt_reaches_the_engine() {
        for p_emt in [0.0, 1.0e-5, 1.0e-3] {
            let mut allocation = araim_allocation_to_c(IntegrityAllocation::lpv_200());
            assert_eq!(allocation.p_emt, 1.0e-5);
            allocation.p_emt = p_emt;
            assert_eq!(araim_allocation_from_c(&allocation).p_emt, p_emt);
        }
    }

    #[test]
    fn araim_producer_real_refusal_valid_control_and_retention() {
        clear_engine_error();

        let constellation = SidereonAraimConstellationIsm {
            system: SidereonGnssSystem::Gps as u32,
            p_const: 0.0,
            default_sat: SidereonAraimSatelliteIsmModel {
                sigma_ura_m: 2.0,
                sigma_ure_m: 1.0,
                has_effective_sigma_int_m: false,
                effective_sigma_int_m: 0.0,
                has_effective_sigma_acc_m: false,
                effective_sigma_acc_m: 0.0,
                b_nom_m: 0.25,
                p_sat: 0.0,
            },
        };
        let ism = SidereonAraimIsm {
            constellations: &constellation,
            constellation_count: 1,
            satellites: ptr::null(),
            satellite_count: 0,
        };

        let allocation = SidereonAraimIntegrityAllocation {
            phmi_total: 1.0e-7,
            phmi_vert: 9.8e-8,
            phmi_hor: 2.0e-9,
            pfa_vert: 3.9e-6,
            pfa_hor: 9.0e-8,
            p_threshold_unmonitored: 0.0,
            p_emt: 1.0e-5,
            max_fault_order: 0,
        };

        let clock_systems = [SidereonGnssSystem::Gps as u32];
        let empty_geometry = SidereonAraimGeometry {
            rows: ptr::null(),
            row_count: 0,
            receiver: SidereonGeodetic {
                lat_rad: 0.0,
                lon_rad: 0.0,
                height_m: 0.0,
            },
            clock_systems: clock_systems.as_ptr(),
            clock_system_count: clock_systems.len(),
        };

        unsafe {
            // Real public refusal: empty geometry rows
            let mut out_handle: *mut SidereonAraimResult = ptr::null_mut();
            assert_eq!(
                sidereon_araim(&empty_geometry, &ism, &allocation, &mut out_handle,),
                SidereonStatus::Solve
            );
            assert!(out_handle.is_null());

            let mut info = SidereonEngineErrorInfo {
                family: SidereonEngineErrorFamily::None,
                payload_len: 0,
            };
            assert_eq!(
                sidereon_last_engine_error_info(&mut info),
                SidereonStatus::Ok
            );
            assert_eq!(info.family, SidereonEngineErrorFamily::Araim);
            assert!(info.payload_len > 0);
            let expected_len = info.payload_len;

            // Two-pass payload retrieval: Pass 1 query with null/0 buffer
            let mut written = 999;
            let mut required = 0;
            assert_eq!(
                sidereon_last_engine_error_payload(ptr::null_mut(), 0, &mut written, &mut required),
                SidereonStatus::Ok
            );
            assert_eq!(written, 0);
            assert_eq!(required, expected_len);

            // Short buffer query returns InvalidArgument, 0 written, full required, and retains
            let mut short_buf = vec![0u8; expected_len - 1];
            assert_eq!(
                sidereon_last_engine_error_payload(
                    short_buf.as_mut_ptr(),
                    short_buf.len(),
                    &mut written,
                    &mut required,
                ),
                SidereonStatus::InvalidArgument
            );
            assert_eq!(written, 0);
            assert_eq!(required, expected_len);

            // Pass 2: Exact buffer query succeeds
            let mut buf = vec![0u8; expected_len];
            assert_eq!(
                sidereon_last_engine_error_payload(
                    buf.as_mut_ptr(),
                    buf.len(),
                    &mut written,
                    &mut required,
                ),
                SidereonStatus::Ok
            );
            assert_eq!(written, expected_len);
            assert_eq!(required, expected_len);

            let parsed: Value =
                serde_json::from_slice(&buf).expect("ARAIM error payload must be valid JSON");
            assert_eq!(parsed["schema_version"], 1);
            assert_eq!(parsed["family"], "araim");
            assert_eq!(parsed["operation"], "sidereon_araim");
            assert_eq!(parsed["error"]["kind"], "insufficient_geometry");
            assert_eq!(parsed["error"]["fields"], json!({}));

            // Valid control: 4-satellite tetrahedron geometry
            let rows = [
                SidereonAraimRow {
                    sat_id: c"G01".as_ptr(),
                    line_of_sight: SidereonLineOfSight {
                        e_x: INV_SQRT_3,
                        e_y: INV_SQRT_3,
                        e_z: INV_SQRT_3,
                    },
                    system: SidereonGnssSystem::Gps as u32,
                    elevation_rad: std::f64::consts::FRAC_PI_2,
                },
                SidereonAraimRow {
                    sat_id: c"G02".as_ptr(),
                    line_of_sight: SidereonLineOfSight {
                        e_x: INV_SQRT_3,
                        e_y: -INV_SQRT_3,
                        e_z: -INV_SQRT_3,
                    },
                    system: SidereonGnssSystem::Gps as u32,
                    elevation_rad: std::f64::consts::FRAC_PI_2,
                },
                SidereonAraimRow {
                    sat_id: c"G03".as_ptr(),
                    line_of_sight: SidereonLineOfSight {
                        e_x: -INV_SQRT_3,
                        e_y: INV_SQRT_3,
                        e_z: -INV_SQRT_3,
                    },
                    system: SidereonGnssSystem::Gps as u32,
                    elevation_rad: std::f64::consts::FRAC_PI_2,
                },
                SidereonAraimRow {
                    sat_id: c"G04".as_ptr(),
                    line_of_sight: SidereonLineOfSight {
                        e_x: -INV_SQRT_3,
                        e_y: -INV_SQRT_3,
                        e_z: INV_SQRT_3,
                    },
                    system: SidereonGnssSystem::Gps as u32,
                    elevation_rad: std::f64::consts::FRAC_PI_2,
                },
            ];
            let valid_geometry = SidereonAraimGeometry {
                rows: rows.as_ptr(),
                row_count: rows.len(),
                receiver: SidereonGeodetic {
                    lat_rad: 0.0,
                    lon_rad: 0.0,
                    height_m: 0.0,
                },
                clock_systems: clock_systems.as_ptr(),
                clock_system_count: clock_systems.len(),
            };

            let mut valid_handle: *mut SidereonAraimResult = ptr::null_mut();
            assert_eq!(
                sidereon_araim(&valid_geometry, &ism, &allocation, &mut valid_handle,),
                SidereonStatus::Ok
            );
            assert!(!valid_handle.is_null());

            // Success resets the engine-error slot
            assert_eq!(
                sidereon_last_engine_error_info(&mut info),
                SidereonStatus::Ok
            );
            assert_eq!(info.family, SidereonEngineErrorFamily::None);
            assert_eq!(info.payload_len, 0);

            // Re-seed a real public refusal while valid_handle is live
            let mut failed_handle: *mut SidereonAraimResult = ptr::null_mut();
            assert_eq!(
                sidereon_araim(&empty_geometry, &ism, &allocation, &mut failed_handle),
                SidereonStatus::Solve
            );
            assert!(failed_handle.is_null());

            assert_eq!(
                sidereon_last_engine_error_info(&mut info),
                SidereonStatus::Ok
            );
            assert_eq!(info.family, SidereonEngineErrorFamily::Araim);
            let reseeded_len = info.payload_len;
            assert!(reseeded_len > 0);

            // Capture owned payload bytes
            let mut payload_before = vec![0u8; reseeded_len];
            let mut written = 0;
            let mut required = 0;
            assert_eq!(
                sidereon_last_engine_error_payload(
                    payload_before.as_mut_ptr(),
                    payload_before.len(),
                    &mut written,
                    &mut required,
                ),
                SidereonStatus::Ok
            );
            assert_eq!(written, reseeded_len);

            // Summary reader retains
            let mut summary = SidereonAraimSummary {
                hpl_m: 0.0,
                vpl_m: 0.0,
                sigma_acc_h_m: 0.0,
                sigma_acc_v_m: 0.0,
                emt_m: 0.0,
                p_unmonitored: 0.0,
                available: false,
                availability: false,
                fault_mode_count: 0,
            };
            assert_eq!(
                sidereon_araim_result_summary(valid_handle, &mut summary),
                SidereonStatus::Ok
            );
            assert!(summary.available);
            assert_eq!(
                sidereon_last_engine_error_info(&mut info),
                SidereonStatus::Ok
            );
            assert_eq!(info.family, SidereonEngineErrorFamily::Araim);
            assert_eq!(info.payload_len, reseeded_len);

            // Fault modes reader retains
            let mut mode_written = 0;
            let mut mode_required = 0;
            assert_eq!(
                sidereon_araim_result_fault_modes(
                    valid_handle,
                    ptr::null_mut(),
                    0,
                    &mut mode_written,
                    &mut mode_required,
                ),
                SidereonStatus::Ok
            );
            assert!(mode_required > 0);
            assert_eq!(
                sidereon_last_engine_error_info(&mut info),
                SidereonStatus::Ok
            );
            assert_eq!(info.family, SidereonEngineErrorFamily::Araim);
            assert_eq!(info.payload_len, reseeded_len);

            // Excluded sats reader retains
            let mut sat_written = 0;
            let mut sat_required = 0;
            assert_eq!(
                sidereon_araim_result_fault_mode_excluded_sats(
                    valid_handle,
                    0,
                    ptr::null_mut(),
                    0,
                    &mut sat_written,
                    &mut sat_required,
                ),
                SidereonStatus::Ok
            );
            assert_eq!(
                sidereon_last_engine_error_info(&mut info),
                SidereonStatus::Ok
            );
            assert_eq!(info.family, SidereonEngineErrorFamily::Araim);
            assert_eq!(info.payload_len, reseeded_len);

            // Verify payload is retained after getters and compare bytes
            let mut payload_after = vec![0u8; reseeded_len];
            assert_eq!(
                sidereon_last_engine_error_payload(
                    payload_after.as_mut_ptr(),
                    payload_after.len(),
                    &mut written,
                    &mut required,
                ),
                SidereonStatus::Ok
            );
            assert_eq!(written, reseeded_len);
            assert_eq!(payload_before, payload_after);

            // Destructor retains
            sidereon_araim_result_free(valid_handle);
            assert_eq!(
                sidereon_last_engine_error_info(&mut info),
                SidereonStatus::Ok
            );
            assert_eq!(info.family, SidereonEngineErrorFamily::Araim);
            assert_eq!(info.payload_len, reseeded_len);

            // Early argument reset: passing null out_result clears slot
            assert_eq!(
                sidereon_araim(&valid_geometry, &ism, &allocation, ptr::null_mut(),),
                SidereonStatus::NullPointer
            );
            assert_eq!(
                sidereon_last_engine_error_info(&mut info),
                SidereonStatus::Ok
            );
            assert_eq!(info.family, SidereonEngineErrorFamily::None);
            assert_eq!(info.payload_len, 0);
        }
    }

    #[test]
    fn araim_refuses_out_of_range_sigmas_biases_probabilities_and_allocations() {
        clear_engine_error();

        let clock_systems = [SidereonGnssSystem::Gps as u32];
        let rows = [
            SidereonAraimRow {
                sat_id: c"G01".as_ptr(),
                line_of_sight: SidereonLineOfSight {
                    e_x: INV_SQRT_3,
                    e_y: INV_SQRT_3,
                    e_z: INV_SQRT_3,
                },
                system: SidereonGnssSystem::Gps as u32,
                elevation_rad: std::f64::consts::FRAC_PI_2,
            },
            SidereonAraimRow {
                sat_id: c"G02".as_ptr(),
                line_of_sight: SidereonLineOfSight {
                    e_x: INV_SQRT_3,
                    e_y: -INV_SQRT_3,
                    e_z: -INV_SQRT_3,
                },
                system: SidereonGnssSystem::Gps as u32,
                elevation_rad: std::f64::consts::FRAC_PI_2,
            },
            SidereonAraimRow {
                sat_id: c"G03".as_ptr(),
                line_of_sight: SidereonLineOfSight {
                    e_x: -INV_SQRT_3,
                    e_y: INV_SQRT_3,
                    e_z: -INV_SQRT_3,
                },
                system: SidereonGnssSystem::Gps as u32,
                elevation_rad: std::f64::consts::FRAC_PI_2,
            },
            SidereonAraimRow {
                sat_id: c"G04".as_ptr(),
                line_of_sight: SidereonLineOfSight {
                    e_x: -INV_SQRT_3,
                    e_y: -INV_SQRT_3,
                    e_z: INV_SQRT_3,
                },
                system: SidereonGnssSystem::Gps as u32,
                elevation_rad: std::f64::consts::FRAC_PI_2,
            },
        ];
        let geometry = SidereonAraimGeometry {
            rows: rows.as_ptr(),
            row_count: rows.len(),
            receiver: SidereonGeodetic {
                lat_rad: 0.0,
                lon_rad: 0.0,
                height_m: 0.0,
            },
            clock_systems: clock_systems.as_ptr(),
            clock_system_count: clock_systems.len(),
        };
        let base_const = SidereonAraimConstellationIsm {
            system: SidereonGnssSystem::Gps as u32,
            p_const: 0.0,
            default_sat: SidereonAraimSatelliteIsmModel {
                sigma_ura_m: 2.0,
                sigma_ure_m: 1.0,
                has_effective_sigma_int_m: false,
                effective_sigma_int_m: 0.0,
                has_effective_sigma_acc_m: false,
                effective_sigma_acc_m: 0.0,
                b_nom_m: 0.25,
                p_sat: 0.0,
            },
        };
        let base_ism = SidereonAraimIsm {
            constellations: &base_const,
            constellation_count: 1,
            satellites: ptr::null(),
            satellite_count: 0,
        };
        let base_alloc = SidereonAraimIntegrityAllocation {
            phmi_total: 1.0e-7,
            phmi_vert: 9.8e-8,
            phmi_hor: 2.0e-9,
            pfa_vert: 3.9e-6,
            pfa_hor: 9.0e-8,
            p_threshold_unmonitored: 0.0,
            p_emt: 1.0e-5,
            max_fault_order: 0,
        };

        let assert_araim_error = |expected_op: &str, expected_kind: &str| unsafe {
            let mut info = SidereonEngineErrorInfo {
                family: SidereonEngineErrorFamily::None,
                payload_len: 0,
            };
            assert_eq!(
                sidereon_last_engine_error_info(&mut info),
                SidereonStatus::Ok
            );
            assert_eq!(info.family, SidereonEngineErrorFamily::Araim);
            let mut buf = vec![0u8; info.payload_len];
            let (mut written, mut required) = (0, 0);
            assert_eq!(
                sidereon_last_engine_error_payload(
                    buf.as_mut_ptr(),
                    buf.len(),
                    &mut written,
                    &mut required,
                ),
                SidereonStatus::Ok
            );
            let payload: Value = serde_json::from_slice(&buf).expect("valid JSON");
            assert_eq!(payload["schema_version"], 1);
            assert_eq!(payload["family"], "araim");
            assert_eq!(payload["operation"], expected_op);
            assert_eq!(payload["error"]["kind"], expected_kind);
            assert_eq!(payload["error"]["fields"], json!({}));
        };

        unsafe {
            // 1. Out-of-range sigmas, biases, and fault priors -> invalid_ism.
            let mut bad_ura = base_const;
            bad_ura.default_sat.sigma_ura_m = 1.0e31;
            let mut bad_eff_small = base_const;
            bad_eff_small.default_sat.has_effective_sigma_int_m = true;
            bad_eff_small.default_sat.effective_sigma_int_m = 1.0e-31;
            bad_eff_small.default_sat.has_effective_sigma_acc_m = true;
            bad_eff_small.default_sat.effective_sigma_acc_m = 1.0;
            let mut bad_bias = base_const;
            bad_bias.default_sat.b_nom_m = 1.0e31;
            let mut bad_psat = base_const;
            bad_psat.default_sat.p_sat = 1.0e-101;
            let mut bad_pconst = base_const;
            bad_pconst.p_const = 1.0e-101;

            for bad_c in [bad_ura, bad_eff_small, bad_bias, bad_psat, bad_pconst] {
                let bad_ism = SidereonAraimIsm {
                    constellations: &bad_c,
                    constellation_count: 1,
                    satellites: ptr::null(),
                    satellite_count: 0,
                };
                let mut res: *mut SidereonAraimResult = ptr::null_mut();
                assert_eq!(
                    sidereon_araim(&geometry, &bad_ism, &base_alloc, &mut res),
                    SidereonStatus::InvalidArgument
                );
                assert!(res.is_null());
                assert_araim_error("sidereon_araim", "invalid_ism");
            }

            // 2. Geometry sigma ratio > 1e15 across satellites -> invalid_ism.
            let ratio_sats = [
                SidereonAraimSatelliteIsm {
                    sat_id: c"G01".as_ptr(),
                    sigma_ura_m: 1.0,
                    sigma_ure_m: 1.0,
                    has_effective_sigma_int_m: true,
                    effective_sigma_int_m: 1.0e-10,
                    has_effective_sigma_acc_m: true,
                    effective_sigma_acc_m: 1.0,
                    b_nom_m: 0.0,
                    p_sat: 0.0,
                },
                SidereonAraimSatelliteIsm {
                    sat_id: c"G02".as_ptr(),
                    sigma_ura_m: 1.0,
                    sigma_ure_m: 1.0,
                    has_effective_sigma_int_m: true,
                    effective_sigma_int_m: 1.0e6,
                    has_effective_sigma_acc_m: true,
                    effective_sigma_acc_m: 1.0,
                    b_nom_m: 0.0,
                    p_sat: 0.0,
                },
            ];
            let ratio_ism = SidereonAraimIsm {
                constellations: &base_const,
                constellation_count: 1,
                satellites: ratio_sats.as_ptr(),
                satellite_count: ratio_sats.len(),
            };
            let mut res: *mut SidereonAraimResult = ptr::null_mut();
            assert_eq!(
                sidereon_araim_with_algorithm(
                    &geometry,
                    &ratio_ism,
                    &base_alloc,
                    SidereonAraimAlgorithm::Conservative as u32,
                    &mut res,
                ),
                SidereonStatus::InvalidArgument
            );
            assert!(res.is_null());
            assert_araim_error("sidereon_araim_with_algorithm", "invalid_ism");

            // 3. Invalid allocations: both phmi_vert and phmi_hor zero; tiny nonzero probabilities.
            let mut both_zero = base_alloc;
            both_zero.phmi_vert = 0.0;
            both_zero.phmi_hor = 0.0;
            let mut tiny_phmi = base_alloc;
            tiny_phmi.phmi_total = 1.0e-101;
            tiny_phmi.phmi_vert = 1.0e-101;
            tiny_phmi.phmi_hor = 0.0;
            let mut tiny_unmon = base_alloc;
            tiny_unmon.p_threshold_unmonitored = 1.0e-101;
            let mut tiny_emt = base_alloc;
            tiny_emt.p_emt = 1.0e-101;
            let mut tiny_pfa = base_alloc;
            tiny_pfa.pfa_vert = 1.0e-101;

            for bad_alloc in [both_zero, tiny_phmi, tiny_unmon, tiny_emt, tiny_pfa] {
                let mut det: *mut SidereonAraimDetailedResult = ptr::null_mut();
                assert_eq!(
                    sidereon_araim_detailed(
                        &geometry,
                        &base_ism,
                        &bad_alloc,
                        SidereonAraimAlgorithm::Conservative as u32,
                        &mut det,
                    ),
                    SidereonStatus::InvalidArgument
                );
                assert!(det.is_null());
                assert_araim_error("sidereon_araim_detailed", "invalid_allocation");
            }

            // 4. Zero pfa_vert/pfa_hor on active axes is accepted when no fault modes are monitored.
            let mut zero_pfa = base_alloc;
            zero_pfa.pfa_vert = 0.0;
            zero_pfa.pfa_hor = 0.0;
            let mut ok_res: *mut SidereonAraimResult = ptr::null_mut();
            assert_eq!(
                sidereon_araim(&geometry, &base_ism, &zero_pfa, &mut ok_res),
                SidereonStatus::Ok
            );
            assert!(!ok_res.is_null());
            sidereon_araim_result_free(ok_res);
        }
    }
}
