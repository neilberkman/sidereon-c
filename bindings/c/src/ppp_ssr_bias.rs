//! Code and phase biases of an SSR stream in a precise point position.

use super::*;
use crate::ephemeris_source::{with_source, AnySource};
use crate::geometry_source::write_list;
use crate::ppp::{ppp_id_checked, ssr_application_to_c, ssr_signal_key_to_c, ssr_solution_id_to_c};
use sidereon_core::precise_positioning::{
    PppCorrectionLookup, SsrBiasRecord, SsrPppAggregateStatus, SsrPppBiasApplicationReport,
    SsrPppBiasOptions,
};
use sidereon_core::ssr::{PhaseContinuityToken, SignalCode};

/// The arc a phase bias belongs to. Take it from the report of one call and
/// state it in the next, so that a break of the arc is noticed. Release it with
/// sidereon_ssr_phase_continuity_token_free.
pub struct SidereonSsrPhaseContinuityToken {
    pub(crate) inner: PhaseContinuityToken,
}

/// The arc on which the ambiguity of one satellite was estimated.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonPppPhaseContinuity {
    /// Ambiguity id of the observations.
    pub ambiguity_id: *const c_char,
    /// RINEX 3 band and attribute of the signal, for example 1C.
    pub signal: *const c_char,
    /// The arc.
    pub token: *const SidereonSsrPhaseContinuityToken,
}

/// Which biases of an SSR stream a precise point position takes. Initialize it
/// with sidereon_ppp_ssr_bias_options_init.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonPppSsrBiasOptions {
    /// Whether every observation needs its code biases.
    pub apply_code_biases: bool,
    /// Whether every observation needs its phase biases.
    pub apply_phase_biases: bool,
    /// Pointer to continuity_count arcs the ambiguities were estimated on, or
    /// NULL. They are refused without apply_phase_biases.
    pub continuity: *const SidereonPppPhaseContinuity,
    /// Number of arcs.
    pub continuity_count: usize,
}

/// How many of the asked biases were applied.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidereonPppSsrBiasStatus {
    /// None was asked for.
    EmptyOrOptedOut = 0,
    /// All of them.
    AllApplied = 1,
    /// Some of them.
    PartiallyApplied = 2,
    /// None of them.
    NoneApplied = 3,
    /// A status a later engine adds.
    Unknown = 999,
}

/// The counts of a report on SSR biases.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SidereonPppSsrBiasSummary {
    /// How many of the asked biases were applied.
    pub status: SidereonPppSsrBiasStatus,
    /// Observations with a code bias.
    pub code_applied_count: usize,
    /// Observations whose code bias was asked for and is missing.
    pub code_failed_count: usize,
    /// Observations with a phase bias.
    pub phase_applied_count: usize,
    /// Observations whose phase bias was asked for and is missing.
    pub phase_failed_count: usize,
    /// Observations whose ambiguity has to be started anew.
    pub phase_discontinuity_count: usize,
    /// Number of observations of the report.
    pub observation_count: usize,
}

/// What a report on SSR biases says about one observation.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonPppSsrBiasObservation {
    /// Index of the epoch.
    pub epoch_index: usize,
    /// Satellite id.
    pub satellite_id: SidereonPppId,
    /// Ambiguity id.
    pub ambiguity_id: SidereonPppId,
    /// The biases asked for and what came of them.
    pub application: SidereonPppSsrApplication,
}

/// One record of an SSR stream that an applied bias was formed from.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonPppSsrBiasRecord {
    /// Whether the record is present; the other fields are 0 without it.
    pub present: bool,
    /// Signal.
    pub signal: SidereonSsrSignalKey,
    /// Solution the record belongs to.
    pub solution: SidereonSsrSolutionId,
    /// IOD SSR.
    pub iod_ssr: u8,
    /// Reference epoch, seconds since J2000.
    pub ref_epoch_j2000_s: f64,
}

/// The ionosphere-free biases of one observation in a correction lookup.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonPppSsrBias {
    /// Index of the epoch.
    pub epoch_index: usize,
    /// Satellite token.
    pub sat_id: SidereonSatelliteToken,
    /// Ambiguity id.
    pub ambiguity_id: SidereonPppId,
    /// Whether code_bias_m carries a value.
    pub has_code_bias_m: bool,
    /// Bias added to the modeled code, meters.
    pub code_bias_m: f64,
    /// Whether phase_bias_m carries a value.
    pub has_phase_bias_m: bool,
    /// Bias added to the residual of the phase, meters.
    pub phase_bias_m: f64,
    /// Records of the code bias; stated biases have none.
    pub code_records: [SidereonPppSsrBiasRecord; 2],
    /// Records of the phase bias; stated biases have none.
    pub phase_records: [SidereonPppSsrBiasRecord; 2],
}

/// The ionosphere-free biases of one observation as the caller states them.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonPppStatedBias {
    /// Index of the epoch.
    pub epoch_index: usize,
    /// Satellite token.
    pub sat_id: *const c_char,
    /// Ambiguity id.
    pub ambiguity_id: *const c_char,
    /// Whether code_bias_m is stated.
    pub has_code_bias_m: bool,
    /// Bias added to the modeled code, meters.
    pub code_bias_m: f64,
    /// Whether phase_bias_m is stated.
    pub has_phase_bias_m: bool,
    /// Bias added to the residual of the phase, meters.
    pub phase_bias_m: f64,
}

/// What came of every bias asked for. Release it with
/// sidereon_ppp_ssr_bias_report_free.
pub struct SidereonPppSsrBiasReport {
    inner: SsrPppBiasApplicationReport,
}

/// Fill *out_options with the engine's defaults: every observation needs its
/// code and its phase biases.
///
/// Safety: out_options must point to a SidereonPppSsrBiasOptions.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_ssr_bias_options_init(
    out_options: *mut SidereonPppSsrBiasOptions,
) -> SidereonStatus {
    const OP: &str = "sidereon_ppp_ssr_bias_options_init";
    clear_outputs!([out_options], []);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_options, OP, "out_options"));
        let defaults = SsrPppBiasOptions::default();
        *out = SidereonPppSsrBiasOptions {
            apply_code_biases: defaults.apply_code_biases,
            apply_phase_biases: defaults.apply_phase_biases,
            continuity: ptr::null(),
            continuity_count: 0,
        };
        SidereonStatus::Ok
    })
}

unsafe fn bias_options_from_c(
    fn_name: &str,
    options: *const SidereonPppSsrBiasOptions,
) -> Result<SsrPppBiasOptions, SidereonStatus> {
    let Some(raw) = options.as_ref() else {
        return Ok(SsrPppBiasOptions::default());
    };
    let mut options = SsrPppBiasOptions::default()
        .with_apply_code_biases(raw.apply_code_biases)
        .with_apply_phase_biases(raw.apply_phase_biases);
    let rows = optional_list(raw.continuity, raw.continuity_count, fn_name, "continuity")?;
    if !raw.apply_phase_biases {
        reject_unused(
            fn_name,
            "apply_phase_biases",
            &[("continuity", rows.is_some())],
        )?;
    }
    for (index, row) in rows.unwrap_or_default().iter().enumerate() {
        let ambiguity_id = parse_bounded_c_string(
            fn_name,
            &format!("continuity[{index}].ambiguity_id"),
            row.ambiguity_id,
            MAX_PPP_ID_BYTES,
        )?;
        let name = format!("continuity[{index}].signal");
        let text = parse_bounded_c_string(fn_name, &name, row.signal, 3)?;
        let signal = SignalCode::parse(&text).ok_or_else(|| {
            extra_invalid_arg(
                fn_name,
                format!("{name} {text:?} is not a RINEX 3 signal code"),
            )
        })?;
        let token = require_ref(row.token, fn_name, &format!("continuity[{index}].token"))?;
        if options
            .phase_continuity_tokens
            .insert((ambiguity_id, signal), token.inner)
            .is_some()
        {
            return Err(extra_invalid_arg(
                fn_name,
                format!("continuity[{index}] names an ambiguity and signal twice"),
            ));
        }
    }
    Ok(options)
}

/// Take the code and phase biases of an SSR stream into a correction lookup.
/// Each observation takes the biases of the signals it was formed from, at its
/// transmission time and from the solution whose orbit and clock corrections
/// source applies. An observation whose bias is missing is left out by the
/// solves, and the report tells why.
///
/// source must be broadcast ephemerides with an SSR store, the one the solve
/// takes; epochs must be the epochs of the solve. lookup holds the other
/// corrections and stays as it is; NULL stands for none. options may be NULL
/// for the engine's defaults.
///
/// Safety: lookup must be NULL or a live handle; source must be a live
/// reference; epochs must point to epoch_count epochs with valid lists;
/// options must be NULL or point to a SidereonPppSsrBiasOptions with a valid
/// list; out_lookup and out_report must point to handle pointers.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_correction_lookup_with_ssr_biases(
    lookup: *const SidereonPppCorrectionLookup,
    source: *const SidereonEphemerisSourceRef,
    epochs: *const SidereonPppEpoch,
    epoch_count: usize,
    options: *const SidereonPppSsrBiasOptions,
    out_lookup: *mut *mut SidereonPppCorrectionLookup,
    out_report: *mut *mut SidereonPppSsrBiasReport,
) -> SidereonStatus {
    const OP: &str = "sidereon_ppp_correction_lookup_with_ssr_biases";
    clear_outputs!(
        [out_lookup, out_report],
        [lookup, source, epochs => epoch_count, options],
        [crate::source_ranges(source)]
    );
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_lookup = c_try!(require_out(out_lookup, OP, "out_lookup"));
        let out_report = c_try!(require_out(out_report, OP, "out_report"));
        let options = c_try!(bias_options_from_c(OP, options));
        let epochs = c_try!(crate::solve::ppp_epochs_from_c(OP, epochs, epoch_count));
        if epochs.is_empty() {
            return extra_invalid_arg(OP, "epochs must not be empty");
        }
        let (tables, degraded) = lookup.as_ref().map_or_else(
            || {
                (
                    PppCorrectionLookup::default(),
                    SidereonPppCorrectionsDegradeReason::None,
                )
            },
            |lookup| (lookup.inner.clone(), lookup.degraded),
        );
        let (inner, report) = c_try!(with_source(OP, source, |any| match any.product() {
            AnySource::Ssr(_, corrected, _) =>
                Ok(tables.with_ssr_biases(corrected, &epochs, &options)),
            _ => Err(extra_invalid_arg(
                OP,
                "source must be broadcast ephemerides with an SSR store"
            )),
        }));
        write_boxed_handle(out_lookup, SidereonPppCorrectionLookup { inner, degraded });
        write_boxed_handle(out_report, SidereonPppSsrBiasReport { inner: report });
        SidereonStatus::Ok
    })
}

/// State the ionosphere-free biases of observations in a correction lookup, in
/// place of those of an SSR stream. The result is a new lookup with the other
/// corrections of lookup. An observation without a stated code bias is left
/// out by the solves where any row states one, and likewise for the phase. A
/// row that states neither is refused.
///
/// Safety: lookup must be NULL or a live handle; biases must point to
/// bias_count rows; out_lookup must point to a handle pointer.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_correction_lookup_with_stated_biases(
    lookup: *const SidereonPppCorrectionLookup,
    biases: *const SidereonPppStatedBias,
    bias_count: usize,
    out_lookup: *mut *mut SidereonPppCorrectionLookup,
) -> SidereonStatus {
    const OP: &str = "sidereon_ppp_correction_lookup_with_stated_biases";
    clear_outputs!([out_lookup], [lookup, biases => bias_count]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_lookup, OP, "out_lookup"));
        let rows = c_try!(require_slice(biases, bias_count, OP, "biases"));
        if rows.is_empty() {
            return extra_invalid_arg(OP, "biases must not be empty");
        }
        let (mut inner, degraded) = lookup.as_ref().map_or_else(
            || {
                (
                    PppCorrectionLookup::default(),
                    SidereonPppCorrectionsDegradeReason::None,
                )
            },
            |lookup| (lookup.inner.clone(), lookup.degraded),
        );
        inner.ssr_code_bias_m.clear();
        inner.phase_bias_m.clear();
        inner.ssr_code_bias_records.clear();
        inner.phase_bias_records.clear();
        inner.ssr_bias_report = None;
        for (index, row) in rows.iter().enumerate() {
            let satellite = c_try!(parse_satellite_token(OP, row.sat_id));
            let ambiguity_id = c_try!(parse_bounded_c_string(
                OP,
                &format!("biases[{index}].ambiguity_id"),
                row.ambiguity_id,
                MAX_PPP_ID_BYTES
            ));
            if !row.has_code_bias_m && !row.has_phase_bias_m {
                return extra_invalid_arg(OP, format!("biases[{index}] states no bias"));
            }
            let key = (satellite, row.epoch_index, ambiguity_id);
            for (stated, name, value, table) in [
                (
                    row.has_code_bias_m,
                    "code_bias_m",
                    row.code_bias_m,
                    &mut inner.ssr_code_bias_m,
                ),
                (
                    row.has_phase_bias_m,
                    "phase_bias_m",
                    row.phase_bias_m,
                    &mut inner.phase_bias_m,
                ),
            ] {
                if !stated {
                    continue;
                }
                if !value.is_finite() {
                    return extra_invalid_arg(OP, format!("biases[{index}].{name} is not finite"));
                }
                if table.insert(key.clone(), value).is_some() {
                    return extra_invalid_arg(
                        OP,
                        format!("biases[{index}].{name} is stated twice"),
                    );
                }
            }
        }
        inner.ssr_code_bias_enabled = !inner.ssr_code_bias_m.is_empty();
        inner.phase_bias_enabled = !inner.phase_bias_m.is_empty();
        write_boxed_handle(out, SidereonPppCorrectionLookup { inner, degraded });
        SidereonStatus::Ok
    })
}

fn record_to_c(record: Option<&SsrBiasRecord>) -> SidereonPppSsrBiasRecord {
    match record {
        // Zero bytes are a valid value of every field.
        None => unsafe { std::mem::zeroed() },
        Some(record) => SidereonPppSsrBiasRecord {
            present: true,
            signal: ssr_signal_key_to_c(record.signal),
            solution: ssr_solution_id_to_c(&record.solution),
            iod_ssr: record.iod_ssr,
            ref_epoch_j2000_s: record.ref_epoch_j2000_s,
        },
    }
}

fn biases_to_c(
    fn_name: &str,
    lookup: &PppCorrectionLookup,
) -> Result<Vec<SidereonPppSsrBias>, SidereonStatus> {
    let keys: BTreeSet<_> = lookup
        .ssr_code_bias_m
        .keys()
        .chain(lookup.phase_bias_m.keys())
        .collect();
    keys.into_iter()
        .map(|key| {
            let code = lookup.ssr_code_bias_m.get(key).copied();
            let phase = lookup.phase_bias_m.get(key).copied();
            let code_records = lookup.ssr_code_bias_records.get(key);
            let phase_records = lookup.phase_bias_records.get(key);
            Ok(SidereonPppSsrBias {
                epoch_index: key.1,
                sat_id: satellite_token(key.0),
                ambiguity_id: ppp_id_checked(fn_name, "ambiguity_id", &key.2)?,
                has_code_bias_m: code.is_some(),
                code_bias_m: code.unwrap_or(0.0),
                has_phase_bias_m: phase.is_some(),
                phase_bias_m: phase.unwrap_or(0.0),
                code_records: [0, 1].map(|i| record_to_c(code_records.map(|rows| &rows[i]))),
                phase_records: [0, 1].map(|i| record_to_c(phase_records.map(|rows| &rows[i]))),
            })
        })
        .collect()
}

/// Copy the code and phase biases of a correction lookup, those of an SSR stream or
/// the stated ones.
///
/// Safety: lookup must be a live handle; out must point to len entries or be NULL
/// when len is 0; out_written and out_required must point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_correction_lookup_ssr_biases(
    lookup: *const SidereonPppCorrectionLookup,
    out: *mut SidereonPppSsrBias,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_ppp_correction_lookup_ssr_biases";
    clear_outputs!([out_written, out_required; out => len], [lookup]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let handle = c_try!(require_ref(lookup, OP, "lookup"));
        let values: Vec<SidereonPppSsrBias> = c_try!(biases_to_c(OP, &handle.inner));
        write_list(OP, &values, out, len, out_written, out_required)
    })
}

/// Copy the counts of a report on SSR biases.
///
/// Safety: report must be a live handle and out_summary must be writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_ssr_bias_report_summary(
    report: *const SidereonPppSsrBiasReport,
    out_summary: *mut SidereonPppSsrBiasSummary,
) -> SidereonStatus {
    const OP: &str = "sidereon_ppp_ssr_bias_report_summary";
    clear_outputs!([out_summary], [report]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_summary, OP, "out_summary"));
        let handle = c_try!(require_ref(report, OP, "report"));
        *out = SidereonPppSsrBiasSummary {
            status: match handle.inner.status {
                SsrPppAggregateStatus::EmptyOrOptedOut => SidereonPppSsrBiasStatus::EmptyOrOptedOut,
                SsrPppAggregateStatus::AllApplied => SidereonPppSsrBiasStatus::AllApplied,
                SsrPppAggregateStatus::PartiallyApplied => {
                    SidereonPppSsrBiasStatus::PartiallyApplied
                }
                SsrPppAggregateStatus::NoneApplied => SidereonPppSsrBiasStatus::NoneApplied,
                #[allow(unreachable_patterns)]
                _ => SidereonPppSsrBiasStatus::Unknown,
            },
            code_applied_count: handle.inner.code_applied_count,
            code_failed_count: handle.inner.code_failed_count,
            phase_applied_count: handle.inner.phase_applied_count,
            phase_failed_count: handle.inner.phase_failed_count,
            phase_discontinuity_count: handle.inner.phase_discontinuity_resets_needed,
            observation_count: handle.inner.observation_reports.len(),
        };
        SidereonStatus::Ok
    })
}

/// Copy what a report on SSR biases says about every observation.
///
/// Safety: report must be a live handle; out must point to len entries or be NULL
/// when len is 0; out_written and out_required must point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_ssr_bias_report_observations(
    report: *const SidereonPppSsrBiasReport,
    out: *mut SidereonPppSsrBiasObservation,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_ppp_ssr_bias_report_observations";
    clear_outputs!([out_written, out_required; out => len], [report]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let handle = c_try!(require_ref(report, OP, "report"));
        let values: Vec<SidereonPppSsrBiasObservation> = c_try!(handle
            .inner
            .observation_reports
            .iter()
            .map(|row| {
                Ok(SidereonPppSsrBiasObservation {
                    epoch_index: row.epoch_index,
                    satellite_id: ppp_id_checked(OP, "satellite_id", &row.satellite_id)?,
                    ambiguity_id: ppp_id_checked(OP, "ambiguity_id", &row.ambiguity_id)?,
                    application: ssr_application_to_c(row),
                })
            })
            .collect::<Result<_, _>>());
        write_list(OP, &values, out, len, out_written, out_required)
    })
}

/// Give the arc of the phase bias of an observation in a handle of its own, or NULL
/// where the record names none. signal_index is 0 for the first and 1 for the
/// second phase signal of the observation.
///
/// Safety: report must be a live handle and out_token must be writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_ssr_bias_report_phase_continuity(
    report: *const SidereonPppSsrBiasReport,
    observation_index: usize,
    signal_index: u32,
    out_token: *mut *mut SidereonSsrPhaseContinuityToken,
) -> SidereonStatus {
    const OP: &str = "sidereon_ppp_ssr_bias_report_phase_continuity";
    clear_outputs!([out_token], [report]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_token, OP, "out_token"));
        let handle = c_try!(require_ref(report, OP, "report"));
        *out = {
            let rows = &handle.inner.observation_reports;
            let row = c_try!(rows.get(observation_index).ok_or_else(|| {
                extra_invalid_arg(
                    OP,
                    format!(
                        "observation_index {observation_index} out of range ({} observations)",
                        rows.len()
                    ),
                )
            }));
            let signal = match signal_index {
                0 => &row.phase1_report,
                1 => &row.phase2_report,
                _ => return extra_invalid_arg(OP, "signal_index must be 0 or 1"),
            };
            signal
                .as_ref()
                .and_then(|report| report.query_result.continuity_token)
                .map_or(ptr::null_mut(), |inner| {
                    Box::into_raw(Box::new(SidereonSsrPhaseContinuityToken { inner }))
                })
        };
        SidereonStatus::Ok
    })
}

/// Release a report on SSR biases. Passing NULL is a no-op.
///
/// Safety: report must be NULL or a live handle that was not released.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_ssr_bias_report_free(report: *mut SidereonPppSsrBiasReport) {
    ffi_boundary("sidereon_ppp_ssr_bias_report_free", (), || {
        free_boxed(report)
    });
}

/// Release the arc of a phase bias. Passing NULL is a no-op.
///
/// Safety: token must be NULL or a live handle that was not released.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ssr_phase_continuity_token_free(
    token: *mut SidereonSsrPhaseContinuityToken,
) {
    ffi_boundary("sidereon_ssr_phase_continuity_token_free", (), || {
        free_boxed(token)
    });
}
