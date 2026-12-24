//! C ABI for `sidereon::broadcast_fit` (GPS LNAV and CNAV broadcast ephemeris
//! fitting, accuracy evaluation, and broadcast field quantization).

use super::*;
use crate::broadcast::{
    broadcast_record_from_c, broadcast_record_to_c_full, empty_broadcast_record, nav_message_to_c,
};
use crate::engine_error::{
    engine_error_operation_boundary, engine_f64, record_engine_error, SidereonEngineErrorFamily,
};
use crate::ephemeris_source::{with_ephemeris_source, SidereonEphemerisSourceRef};
use sidereon_core::broadcast_fit::{
    broadcast_record_fit_accuracy as core_broadcast_record_fit_accuracy,
    fit_broadcast_ephemeris as core_fit_broadcast_ephemeris,
    quantize_broadcast_record as core_quantize_broadcast_record, BroadcastFit as CoreBroadcastFit,
    BroadcastFitAccuracy as CoreBroadcastFitAccuracy, BroadcastFitError,
    BroadcastFitMessage as CoreBroadcastFitMessage, BroadcastFitOptions as CoreBroadcastFitOptions,
    BroadcastFitSolution as CoreBroadcastFitSolution, BroadcastQuantizeError, GPS_CNAV_A_REF_M,
    GPS_CNAV_OMEGA_DOT_REF_SEMICIRCLES_S,
};

/// Semi-major axis reference for GPS CNAV `Delta_A` in metres (IS-GPS-200 Table 30-I).
pub const SIDEREON_GPS_CNAV_A_REF_M: f64 = 26_559_710.0;
const _: () = assert!(SIDEREON_GPS_CNAV_A_REF_M.to_bits() == GPS_CNAV_A_REF_M.to_bits());

/// Rate of right ascension reference for GPS CNAV `Delta_Omega_dot` in
/// semicircles per second (IS-GPS-200 Table 30-I).
pub const SIDEREON_GPS_CNAV_OMEGA_DOT_REF_SEMICIRCLES_S: f64 = -2.6e-9;
const _: () = assert!(
    SIDEREON_GPS_CNAV_OMEGA_DOT_REF_SEMICIRCLES_S.to_bits()
        == GPS_CNAV_OMEGA_DOT_REF_SEMICIRCLES_S.to_bits()
);

/// ABI version for `SidereonBroadcastFitOptions`.
pub const SIDEREON_BROADCAST_FIT_OPTIONS_ABI_VERSION: u32 = 1;

/// GPS navigation message whose parameter set is fitted
/// (`sidereon::broadcast_fit::BroadcastFitMessage`).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidereonBroadcastFitMessage {
    /// Legacy navigation message (IS-GPS-200 Tables 20-I and 20-III).
    GpsLnav = 0,
    /// Civil navigation message (IS-GPS-200 Tables 30-I and 30-III).
    GpsCnav = 1,
}

/// Configuration for `sidereon_fit_broadcast_ephemeris` and
/// `sidereon_broadcast_record_fit_accuracy`. Initialize with
/// `sidereon_broadcast_fit_options_default` or
/// `sidereon_broadcast_fit_options_for_message`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SidereonBroadcastFitOptions {
    /// Must equal `SIDEREON_BROADCAST_FIT_OPTIONS_ABI_VERSION`.
    pub abi_version: u32,
    /// `SidereonBroadcastFitMessage` selector.
    pub message: u32,
    /// Length of the fit interval in seconds, centred on `toe`.
    pub fit_interval_s: f64,
    /// Sample spacing across the fit interval in seconds.
    pub sample_step_s: f64,
    /// Relative cost-reduction convergence tolerance.
    pub ftol: f64,
    /// Relative step-norm convergence tolerance on scaled unknowns.
    pub xtol: f64,
    /// Gradient infinity-norm convergence tolerance on scaled unknowns.
    pub gtol: f64,
    /// Maximum number of residual evaluations.
    pub max_nfev: usize,
}

/// Differences between a fitted or supplied broadcast record and an ephemeris
/// source over the fit samples (`sidereon::broadcast_fit::BroadcastFitAccuracy`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SidereonBroadcastFitAccuracy {
    pub position_max_m: f64,
    pub position_rms_m: f64,
    pub orbit_ure_max_m: f64,
    pub orbit_ure_rms_m: f64,
    pub clock_max_m: f64,
    pub clock_rms_m: f64,
    pub ure_max_m: f64,
    pub ure_rms_m: f64,
}

/// One fitted parameter set and its accuracy against the source
/// (`sidereon::broadcast_fit::BroadcastFitSolution`).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonBroadcastFitSolution {
    pub record: SidereonBroadcastRecord,
    pub accuracy: SidereonBroadcastFitAccuracy,
}

/// Result of `sidereon_fit_broadcast_ephemeris`
/// (`sidereon::broadcast_fit::BroadcastFit`).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonBroadcastFit {
    /// Parameter set as solved in binary64.
    pub float_solution: SidereonBroadcastFitSolution,
    /// Parameter set quantized to transmitted IS-GPS-200 field resolution.
    pub quantized: SidereonBroadcastFitSolution,
    /// Number of samples across the fit interval.
    pub sample_count: usize,
    /// Solver termination code (1..=4 converged; 0 spent `max_nfev`).
    pub status: i32,
    /// Residual evaluations (Jacobians excluded).
    pub nfev: usize,
    /// Jacobian evaluations.
    pub njev: usize,
    /// Final cost (half sum of squared position residuals, m^2).
    pub cost: f64,
    /// Final gradient infinity norm on scaled unknowns.
    pub optimality: f64,
}

fn fit_message_from_c(fn_name: &str, code: u32) -> Result<CoreBroadcastFitMessage, SidereonStatus> {
    match code {
        v if v == SidereonBroadcastFitMessage::GpsLnav as u32 => {
            Ok(CoreBroadcastFitMessage::GpsLnav)
        }
        v if v == SidereonBroadcastFitMessage::GpsCnav as u32 => {
            Ok(CoreBroadcastFitMessage::GpsCnav)
        }
        other => {
            set_last_error(format!(
                "{fn_name}: unknown SidereonBroadcastFitMessage {other}"
            ));
            Err(SidereonStatus::InvalidArgument)
        }
    }
}

fn fit_options_to_c(opts: &CoreBroadcastFitOptions) -> SidereonBroadcastFitOptions {
    let message = match opts.message {
        CoreBroadcastFitMessage::GpsLnav => SidereonBroadcastFitMessage::GpsLnav as u32,
        CoreBroadcastFitMessage::GpsCnav => SidereonBroadcastFitMessage::GpsCnav as u32,
        _ => SidereonBroadcastFitMessage::GpsLnav as u32,
    };
    SidereonBroadcastFitOptions {
        abi_version: SIDEREON_BROADCAST_FIT_OPTIONS_ABI_VERSION,
        message,
        fit_interval_s: opts.fit_interval_s,
        sample_step_s: opts.sample_step_s,
        ftol: opts.ftol,
        xtol: opts.xtol,
        gtol: opts.gtol,
        max_nfev: opts.max_nfev,
    }
}

fn fit_options_from_c(
    fn_name: &str,
    opts: &SidereonBroadcastFitOptions,
) -> Result<CoreBroadcastFitOptions, SidereonStatus> {
    if opts.abi_version != SIDEREON_BROADCAST_FIT_OPTIONS_ABI_VERSION {
        set_last_error(format!(
            "{fn_name}: unsupported SidereonBroadcastFitOptions abi_version {}",
            opts.abi_version
        ));
        return Err(SidereonStatus::InvalidArgument);
    }
    let message = fit_message_from_c(fn_name, opts.message)?;
    Ok(CoreBroadcastFitOptions::for_message(message)
        .with_fit_interval_s(opts.fit_interval_s)
        .with_sample_step_s(opts.sample_step_s)
        .with_ftol(opts.ftol)
        .with_xtol(opts.xtol)
        .with_gtol(opts.gtol)
        .with_max_nfev(opts.max_nfev))
}

fn fit_accuracy_to_c(acc: &CoreBroadcastFitAccuracy) -> SidereonBroadcastFitAccuracy {
    SidereonBroadcastFitAccuracy {
        position_max_m: acc.position_max_m,
        position_rms_m: acc.position_rms_m,
        orbit_ure_max_m: acc.orbit_ure_max_m,
        orbit_ure_rms_m: acc.orbit_ure_rms_m,
        clock_max_m: acc.clock_max_m,
        clock_rms_m: acc.clock_rms_m,
        ure_max_m: acc.ure_max_m,
        ure_rms_m: acc.ure_rms_m,
    }
}

fn fit_solution_to_c(sol: &CoreBroadcastFitSolution) -> SidereonBroadcastFitSolution {
    SidereonBroadcastFitSolution {
        record: broadcast_record_to_c_full(&sol.record),
        accuracy: fit_accuracy_to_c(&sol.accuracy),
    }
}

fn empty_fit_solution() -> SidereonBroadcastFitSolution {
    SidereonBroadcastFitSolution {
        record: empty_broadcast_record(),
        accuracy: SidereonBroadcastFitAccuracy::default(),
    }
}

fn empty_fit() -> SidereonBroadcastFit {
    SidereonBroadcastFit {
        float_solution: empty_fit_solution(),
        quantized: empty_fit_solution(),
        sample_count: 0,
        status: 0,
        nfev: 0,
        njev: 0,
        cost: 0.0,
        optimality: 0.0,
    }
}

fn fit_to_c(fit: &CoreBroadcastFit) -> SidereonBroadcastFit {
    SidereonBroadcastFit {
        float_solution: fit_solution_to_c(&fit.float),
        quantized: fit_solution_to_c(&fit.quantized),
        sample_count: fit.sample_count,
        status: fit.status,
        nfev: fit.nfev,
        njev: fit.njev,
        cost: fit.cost,
        optimality: fit.optimality,
    }
}

fn broadcast_quantize_error_value(err: &BroadcastQuantizeError) -> serde_json::Value {
    use BroadcastQuantizeError as E;
    match err {
        E::UnsupportedRecord { satellite, message } => serde_json::json!({
            "kind": "unsupported_record",
            "fields": {
                "satellite": satellite.to_string(),
                "message": format!("{message:?}"),
            },
        }),
        E::ReferenceTime {
            field,
            tow_s,
            step_s,
        } => serde_json::json!({
            "kind": "reference_time",
            "fields": {
                "field": field,
                "tow_s": engine_f64(*tow_s),
                "step_s": engine_f64(*step_s),
            },
        }),
        E::OutOfRange { field, value } => serde_json::json!({
            "kind": "out_of_range",
            "fields": {
                "field": field,
                "value": engine_f64(*value),
            },
        }),
        other => serde_json::json!({
            "kind": "unknown",
            "fields": {"message": other.to_string()},
        }),
    }
}

fn broadcast_fit_error_value(err: &BroadcastFitError) -> serde_json::Value {
    use BroadcastFitError as E;
    match err {
        E::InvalidInput { field, reason } => serde_json::json!({
            "kind": "invalid_input",
            "fields": {"field": field, "reason": reason},
        }),
        E::NotGps(sat) => serde_json::json!({
            "kind": "not_gps",
            "fields": {"satellite": sat.to_string()},
        }),
        E::ReferenceTimeNotRepresentable { tow_s, step_s } => serde_json::json!({
            "kind": "reference_time_not_representable",
            "fields": {"tow_s": engine_f64(*tow_s), "step_s": engine_f64(*step_s)},
        }),
        E::SourceTimeUndefined {
            time_scale,
            t_j2000_s,
        } => serde_json::json!({
            "kind": "source_time_undefined",
            "fields": {
                "time_scale": time_scale.abbrev(),
                "t_j2000_s": engine_f64(*t_j2000_s),
            },
        }),
        E::TooFewSamples { samples, needed } => serde_json::json!({
            "kind": "too_few_samples",
            "fields": {"samples": samples, "needed": needed},
        }),
        E::SourceGap {
            satellite,
            t_j2000_s,
        } => serde_json::json!({
            "kind": "source_gap",
            "fields": {
                "satellite": satellite.to_string(),
                "t_j2000_s": engine_f64(*t_j2000_s),
            },
        }),
        E::Source(source) => serde_json::json!({
            "kind": "source",
            "fields": {"message": source.to_string()},
        }),
        E::ClockRelativityUnavailable {
            satellite,
            t_j2000_s,
        } => serde_json::json!({
            "kind": "clock_relativity_unavailable",
            "fields": {
                "satellite": satellite.to_string(),
                "t_j2000_s": engine_f64(*t_j2000_s),
            },
        }),
        E::NotElliptical => serde_json::json!({"kind": "not_elliptical", "fields": {}}),
        E::RecordState { tk_s, source } => serde_json::json!({
            "kind": "record_state",
            "fields": {"tk_s": engine_f64(*tk_s), "message": source.to_string()},
        }),
        E::DifferenceNotFinite { tk_s } => serde_json::json!({
            "kind": "difference_not_finite",
            "fields": {"tk_s": engine_f64(*tk_s)},
        }),
        E::Solver(trf) => serde_json::json!({
            "kind": "solver",
            "fields": {"message": trf.to_string()},
        }),
        E::DidNotConverge { result } => serde_json::json!({
            "kind": "did_not_converge",
            "fields": {
                "status": result.status,
                "nfev": result.nfev,
                "njev": result.njev,
                "cost": engine_f64(result.cost),
                "optimality": engine_f64(result.optimality),
            },
        }),
        E::NotRepresentable { source, .. } => serde_json::json!({
            "kind": "not_representable",
            "fields": {"cause": broadcast_quantize_error_value(source)},
        }),
        other => serde_json::json!({
            "kind": "unknown",
            "fields": {"message": other.to_string()},
        }),
    }
}

fn map_broadcast_fit_error(fn_name: &str, err: &BroadcastFitError) -> SidereonStatus {
    set_last_error(format!("{fn_name}: {err}"));
    record_engine_error(
        SidereonEngineErrorFamily::BroadcastFit,
        fn_name,
        broadcast_fit_error_value(err),
    );
    match err {
        BroadcastFitError::InvalidInput { .. }
        | BroadcastFitError::NotGps(_)
        | BroadcastFitError::ReferenceTimeNotRepresentable { .. }
        | BroadcastFitError::TooFewSamples { .. } => SidereonStatus::InvalidArgument,
        BroadcastFitError::Source(CoreError::Ut1OutsideCoverage(_)) => {
            SidereonStatus::Ut1OutsideCoverage
        }
        _ => SidereonStatus::Solve,
    }
}

/// Nominal curve-fit interval in seconds for `message`
/// (`BroadcastFitMessage::nominal_fit_interval_s`).
#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_fit_message_nominal_fit_interval_s(
    message: u32,
    out_s: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_broadcast_fit_message_nominal_fit_interval_s";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_s, OP, "out_s"));
        *out = 0.0;
        let msg = c_try!(fit_message_from_c(OP, message));
        *out = msg.nominal_fit_interval_s();
        SidereonStatus::Ok
    })
}

/// Reference-time grid step (`toe`/`toc` scale factor) in seconds for `message`
/// (`BroadcastFitMessage::reference_time_step_s`).
#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_fit_message_reference_time_step_s(
    message: u32,
    out_s: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_broadcast_fit_message_reference_time_step_s";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_s, OP, "out_s"));
        *out = 0.0;
        let msg = c_try!(fit_message_from_c(OP, message));
        *out = msg.reference_time_step_s();
        SidereonStatus::Ok
    })
}

/// Corresponding `SidereonNavMessage` code for `message`
/// (`BroadcastFitMessage::nav_message`).
#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_fit_message_nav_message(
    message: u32,
    out_nav_message: *mut u32,
) -> SidereonStatus {
    const OP: &str = "sidereon_broadcast_fit_message_nav_message";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_nav_message, OP, "out_nav_message"));
        *out = 0;
        let msg = c_try!(fit_message_from_c(OP, message));
        *out = nav_message_to_c(msg.nav_message());
        SidereonStatus::Ok
    })
}

/// Initialize `SidereonBroadcastFitOptions` with engine defaults (GPS LNAV,
/// four-hour fit interval, 300 s step).
#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_fit_options_default(
    out: *mut SidereonBroadcastFitOptions,
) -> SidereonStatus {
    const OP: &str = "sidereon_broadcast_fit_options_default";
    clear_outputs!([out], []);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_uninit_out(out, OP, "out"));
        out.write(fit_options_to_c(&CoreBroadcastFitOptions::default()));
        SidereonStatus::Ok
    })
}

/// Initialize `SidereonBroadcastFitOptions` for a specific
/// `SidereonBroadcastFitMessage`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_fit_options_for_message(
    message: u32,
    out: *mut SidereonBroadcastFitOptions,
) -> SidereonStatus {
    const OP: &str = "sidereon_broadcast_fit_options_for_message";
    clear_outputs!([out], []);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_uninit_out(out, OP, "out"));
        let msg = c_try!(fit_message_from_c(OP, message));
        out.write(fit_options_to_c(&CoreBroadcastFitOptions::for_message(msg)));
        SidereonStatus::Ok
    })
}

/// Fit a GPS LNAV or CNAV broadcast ephemeris and clock parameter set to any
/// ephemeris source described by `SidereonEphemerisSourceRef`.
///
/// Pass NULL for `options` to use `BroadcastFitOptions::default()`.
/// When the fit returns `SIDEREON_STATUS_SOLVE` with engine error kind
/// `"did_not_converge"`, `*out_fit` receives the partial fit as it stood; when
/// the kind is `"not_representable"`, `out_fit->float_solution` receives the
/// binary64 solution. `sidereon_fit_broadcast_ephemeris_with_subproblem` also
/// takes the method of the trust-region step.
#[no_mangle]
pub unsafe extern "C" fn sidereon_fit_broadcast_ephemeris(
    source: *const SidereonEphemerisSourceRef,
    sat_id: *const c_char,
    toe: SidereonGnssWeekTow,
    options: *const SidereonBroadcastFitOptions,
    out_fit: *mut SidereonBroadcastFit,
) -> SidereonStatus {
    fit_broadcast_ephemeris_impl(
        "sidereon_fit_broadcast_ephemeris",
        source,
        sat_id,
        toe,
        options,
        None,
        out_fit,
    )
}

/// `sidereon_fit_broadcast_ephemeris` with a choice of the trust-region step, a
/// `SidereonTrustRegionSubproblem` code. `sidereon_fit_broadcast_ephemeris` uses
/// `sidereon_trust_region_subproblem_default`. An unknown code is refused with
/// `SIDEREON_STATUS_INVALID_ARGUMENT`. On an error `*out_fit` is cleared, or has
/// the partial results that `sidereon_fit_broadcast_ephemeris` describes.
#[no_mangle]
pub unsafe extern "C" fn sidereon_fit_broadcast_ephemeris_with_subproblem(
    source: *const SidereonEphemerisSourceRef,
    sat_id: *const c_char,
    toe: SidereonGnssWeekTow,
    options: *const SidereonBroadcastFitOptions,
    subproblem: u32,
    out_fit: *mut SidereonBroadcastFit,
) -> SidereonStatus {
    fit_broadcast_ephemeris_impl(
        "sidereon_fit_broadcast_ephemeris_with_subproblem",
        source,
        sat_id,
        toe,
        options,
        Some(subproblem),
        out_fit,
    )
}

unsafe fn fit_broadcast_ephemeris_impl(
    op: &'static str,
    source: *const SidereonEphemerisSourceRef,
    sat_id: *const c_char,
    toe: SidereonGnssWeekTow,
    options: *const SidereonBroadcastFitOptions,
    subproblem: Option<u32>,
    out_fit: *mut SidereonBroadcastFit,
) -> SidereonStatus {
    engine_error_operation_boundary(op, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_fit, op, "out_fit"));
        *out = empty_fit();
        let satellite = c_try!(parse_satellite_token(op, sat_id));
        let toe = c_try!(gnss_week_tow_from_c(op, &toe));
        let mut core_opts = if options.is_null() {
            CoreBroadcastFitOptions::default()
        } else {
            c_try!(fit_options_from_c(op, &*options))
        };
        if let Some(subproblem) = subproblem {
            core_opts.subproblem =
                c_try!(crate::trls::trust_region_subproblem_from_c(op, subproblem));
        }
        let res = match with_ephemeris_source(op, source, |eph| {
            core_fit_broadcast_ephemeris(eph, satellite, toe, &core_opts)
        }) {
            Ok(res) => res,
            Err(status) => return status,
        };
        match res {
            Ok(fit) => {
                *out = fit_to_c(&fit);
                SidereonStatus::Ok
            }
            Err(err) => {
                match &err {
                    BroadcastFitError::DidNotConverge { result } => {
                        *out = fit_to_c(result);
                    }
                    BroadcastFitError::NotRepresentable { float, .. } => {
                        (*out).float_solution = fit_solution_to_c(float);
                    }
                    _ => {}
                }
                map_broadcast_fit_error(op, &err)
            }
        }
    })
}

/// Evaluate differences of a GPS LNAV or CNAV `SidereonBroadcastRecord` against
/// any ephemeris source over the fit samples
/// (`sidereon::broadcast_fit::broadcast_record_fit_accuracy`).
#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_record_fit_accuracy(
    source: *const SidereonEphemerisSourceRef,
    record: *const SidereonBroadcastRecord,
    options: *const SidereonBroadcastFitOptions,
    out_accuracy: *mut SidereonBroadcastFitAccuracy,
) -> SidereonStatus {
    const OP: &str = "sidereon_broadcast_record_fit_accuracy";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_accuracy, OP, "out_accuracy"));
        *out = SidereonBroadcastFitAccuracy::default();
        let record = c_try!(require_ref(record, OP, "record"));
        let core_record = c_try!(broadcast_record_from_c(OP, record));
        let core_opts = if options.is_null() {
            CoreBroadcastFitOptions::default()
        } else {
            c_try!(fit_options_from_c(OP, &*options))
        };
        let res = match with_ephemeris_source(OP, source, |eph| {
            core_broadcast_record_fit_accuracy(eph, &core_record, &core_opts)
        }) {
            Ok(res) => res,
            Err(status) => return status,
        };
        match res {
            Ok(acc) => {
                *out = fit_accuracy_to_c(&acc);
                SidereonStatus::Ok
            }
            Err(err) => map_broadcast_fit_error(OP, &err),
        }
    })
}

/// Quantize a GPS LNAV or CNAV `SidereonBroadcastRecord` to transmitted
/// IS-GPS-200 field scale factors (`sidereon::broadcast_fit::quantize_broadcast_record`).
/// In-place aliasing (`record == out_quantized`) is supported.
#[no_mangle]
pub unsafe extern "C" fn sidereon_quantize_broadcast_record(
    record: *const SidereonBroadcastRecord,
    out_quantized: *mut SidereonBroadcastRecord,
) -> SidereonStatus {
    const OP: &str = "sidereon_quantize_broadcast_record";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_quantized, OP, "out_quantized"));
        let core_record = match require_ref(record, OP, "record")
            .and_then(|record| broadcast_record_from_c(OP, record))
        {
            Ok(v) => v,
            Err(status) => {
                out.write(empty_broadcast_record());
                return status;
            }
        };
        match core_quantize_broadcast_record(&core_record) {
            Ok(quantized) => {
                out.write(broadcast_record_to_c_full(&quantized));
                SidereonStatus::Ok
            }
            Err(err) => {
                out.write(empty_broadcast_record());
                set_last_error(format!("{OP}: {err}"));
                record_engine_error(
                    SidereonEngineErrorFamily::BroadcastQuantize,
                    OP,
                    broadcast_quantize_error_value(&err),
                );
                SidereonStatus::InvalidArgument
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ephemeris_source::sidereon_ephemeris_source_ref_sp3;
    use std::mem::MaybeUninit;
    use std::path::PathBuf;

    #[test]
    fn broadcast_fit_lnav_cnav_accuracy_and_quantize_match_engine_bit_exact() {
        let sp3_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/sp3/COD0MGXFIN_20201770000_01D_05M_ORB.SP3");
        let sp3_bytes = std::fs::read(&sp3_path).expect("read SP3");

        unsafe {
            let mut sp3: *mut SidereonSp3 = ptr::null_mut();
            assert_eq!(
                sidereon_sp3_load(sp3_bytes.as_ptr(), sp3_bytes.len(), &mut sp3),
                SidereonStatus::Ok
            );
            let mut src = MaybeUninit::<SidereonEphemerisSourceRef>::uninit();
            assert_eq!(
                sidereon_ephemeris_source_ref_sp3(sp3, src.as_mut_ptr()),
                SidereonStatus::Ok
            );
            let src = src.assume_init();

            // 2020-06-25 12:00:00 GPST => GPS week 2111, tow 388800 s (multiple of both 16 and 300)
            let toe_c = SidereonGnssWeekTow {
                system: time_scale_to_c_code(TimeScale::Gpst),
                week: 2111,
                tow_s: 388_800.0,
            };
            let toe_core = GnssWeekTow::new(TimeScale::Gpst, 2111, 388_800.0).unwrap();
            let sat: GnssSatelliteId = "G01".parse().unwrap();

            for (msg_c, msg_core) in [
                (
                    SidereonBroadcastFitMessage::GpsLnav as u32,
                    CoreBroadcastFitMessage::GpsLnav,
                ),
                (
                    SidereonBroadcastFitMessage::GpsCnav as u32,
                    CoreBroadcastFitMessage::GpsCnav,
                ),
            ] {
                let mut opts_c = MaybeUninit::<SidereonBroadcastFitOptions>::uninit();
                assert_eq!(
                    sidereon_broadcast_fit_options_for_message(msg_c, opts_c.as_mut_ptr()),
                    SidereonStatus::Ok
                );
                let opts_c = opts_c.assume_init();
                let opts_core = CoreBroadcastFitOptions::for_message(msg_core);

                let exp = core_fit_broadcast_ephemeris(&(*sp3).inner, sat, toe_core, &opts_core)
                    .expect("core fit");
                let mut got = MaybeUninit::<SidereonBroadcastFit>::uninit();
                assert_eq!(
                    sidereon_fit_broadcast_ephemeris(
                        &src,
                        c"G01".as_ptr(),
                        toe_c,
                        &opts_c,
                        got.as_mut_ptr(),
                    ),
                    SidereonStatus::Ok
                );
                let got = got.assume_init();

                assert_eq!(got.sample_count, exp.sample_count);
                assert_eq!(got.status, exp.status);
                assert_eq!(got.nfev, exp.nfev);
                assert_eq!(got.njev, exp.njev);
                assert_eq!(got.cost.to_bits(), exp.cost.to_bits());
                assert_eq!(got.optimality.to_bits(), exp.optimality.to_bits());
                assert_eq!(
                    got.float_solution.accuracy.position_rms_m.to_bits(),
                    exp.float.accuracy.position_rms_m.to_bits()
                );
                assert_eq!(
                    got.float_solution.accuracy.ure_rms_m.to_bits(),
                    exp.float.accuracy.ure_rms_m.to_bits()
                );
                assert_eq!(
                    got.quantized.accuracy.position_rms_m.to_bits(),
                    exp.quantized.accuracy.position_rms_m.to_bits()
                );
                assert_eq!(
                    got.quantized.accuracy.ure_max_m.to_bits(),
                    exp.quantized.accuracy.ure_max_m.to_bits()
                );

                // Quantization onto the transmitted grid matches core bit-for-bit
                let mut q_rec = empty_broadcast_record();
                assert_eq!(
                    sidereon_quantize_broadcast_record(&got.float_solution.record, &mut q_rec),
                    SidereonStatus::Ok
                );
                assert_eq!(
                    q_rec.elements.sqrt_a.to_bits(),
                    got.quantized.record.elements.sqrt_a.to_bits()
                );
                assert_eq!(
                    q_rec.clock.af0.to_bits(),
                    got.quantized.record.clock.af0.to_bits()
                );

                // Standalone accuracy check matches quantized accuracy bit-for-bit
                let mut acc = SidereonBroadcastFitAccuracy::default();
                assert_eq!(
                    sidereon_broadcast_record_fit_accuracy(&src, &q_rec, &opts_c, &mut acc),
                    SidereonStatus::Ok
                );
                assert_eq!(
                    acc.position_rms_m.to_bits(),
                    exp.quantized.accuracy.position_rms_m.to_bits()
                );
                assert_eq!(
                    acc.ure_rms_m.to_bits(),
                    exp.quantized.accuracy.ure_rms_m.to_bits()
                );
            }

            // Message metadata accessors match core
            let mut interval = 0.0;
            let mut step = 0.0;
            let mut nav_msg = 0u32;
            assert_eq!(
                sidereon_broadcast_fit_message_nominal_fit_interval_s(
                    SidereonBroadcastFitMessage::GpsCnav as u32,
                    &mut interval
                ),
                SidereonStatus::Ok
            );
            assert_eq!(
                interval.to_bits(),
                CoreBroadcastFitMessage::GpsCnav
                    .nominal_fit_interval_s()
                    .to_bits()
            );
            assert_eq!(
                sidereon_broadcast_fit_message_reference_time_step_s(
                    SidereonBroadcastFitMessage::GpsCnav as u32,
                    &mut step
                ),
                SidereonStatus::Ok
            );
            assert_eq!(
                step.to_bits(),
                CoreBroadcastFitMessage::GpsCnav
                    .reference_time_step_s()
                    .to_bits()
            );
            assert_eq!(
                sidereon_broadcast_fit_message_nav_message(
                    SidereonBroadcastFitMessage::GpsCnav as u32,
                    &mut nav_msg
                ),
                SidereonStatus::Ok
            );
            assert_eq!(nav_msg, SidereonNavMessage::GpsCnav as u32);

            // Error family on non-GPS satellite
            let mut bad_fit = empty_fit();
            assert_eq!(
                sidereon_fit_broadcast_ephemeris(
                    &src,
                    c"E01".as_ptr(),
                    toe_c,
                    ptr::null(),
                    &mut bad_fit,
                ),
                SidereonStatus::InvalidArgument
            );
            let mut info = SidereonEngineErrorInfo {
                family: SidereonEngineErrorFamily::None,
                payload_len: 0,
            };
            assert_eq!(
                sidereon_last_engine_error_info(&mut info),
                SidereonStatus::Ok
            );
            assert_eq!(info.family, SidereonEngineErrorFamily::BroadcastFit);

            // In-place aliasing (`record == out_quantized`) matches out-of-place bit-for-bit
            let mut fit_for_alias = empty_fit();
            assert_eq!(
                sidereon_fit_broadcast_ephemeris(
                    &src,
                    c"G01".as_ptr(),
                    toe_c,
                    ptr::null(),
                    &mut fit_for_alias,
                ),
                SidereonStatus::Ok
            );
            let mut in_place = fit_for_alias.float_solution.record;
            assert_eq!(
                sidereon_quantize_broadcast_record(&in_place, &mut in_place),
                SidereonStatus::Ok
            );
            assert_eq!(
                in_place.sat_id.bytes,
                fit_for_alias.quantized.record.sat_id.bytes
            );
            assert_eq!(
                in_place.elements.sqrt_a.to_bits(),
                fit_for_alias.quantized.record.elements.sqrt_a.to_bits()
            );
            assert_eq!(
                in_place.elements.e.to_bits(),
                fit_for_alias.quantized.record.elements.e.to_bits()
            );
            assert_eq!(
                in_place.clock.af0.to_bits(),
                fit_for_alias.quantized.record.clock.af0.to_bits()
            );

            sidereon_sp3_free(sp3);
        }
    }
}
