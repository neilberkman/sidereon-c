use super::*;
use crate::engine_error::{
    engine_error_operation_boundary, nmea_error_value, nmea_skip_value, nmea_warning_value,
    record_engine_error, SidereonEngineErrorFamily,
};
use serde_json::{json, Value};

// === Round-2 NMEA parse, accumulation, and GGA writing =======================

pub const NMEA_TALKER_C_BYTES: usize = 3;

pub struct SidereonNmeaLog {
    pub(crate) epochs: Vec<sidereon_core::nmea::EpochSnapshot>,
    pub(crate) sentences: Vec<sidereon_core::nmea::NmeaSentence>,
    pub(crate) diagnostics: sidereon_core::nmea::Diagnostics,
    pub(crate) sentence_count: usize,
    pub(crate) skip_count: usize,
    pub(crate) warning_count: usize,
}

/// Owned diagnostics copied from an NMEA log, accumulator, or epoch.
pub struct SidereonNmeaDiagnosticList {
    entries: Vec<OwnedNmeaDiagnostic>,
}

struct OwnedNmeaDiagnostic {
    info: SidereonNmeaDiagnosticInfo,
    payload: String,
}

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonNmeaDiagnosticSource {
    Parser = 0,
    EpochAssembly = 1,
}

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonNmeaDiagnosticKind {
    Skip = 0,
    Warning = 1,
}

/// Metadata for one owned NMEA diagnostic JSON payload.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct SidereonNmeaDiagnosticInfo {
    pub source: SidereonNmeaDiagnosticSource,
    pub kind: SidereonNmeaDiagnosticKind,
    pub has_epoch_index: bool,
    pub epoch_index: usize,
    pub payload_len: usize,
}

pub struct SidereonNmeaAccumulator {
    pub(crate) inner: sidereon_core::nmea::NmeaAccumulator,
    pub(crate) epochs: Vec<sidereon_core::nmea::EpochSnapshot>,
    pub(crate) sentences: Vec<sidereon_core::nmea::NmeaSentence>,
    pub(crate) sentence_count: usize,
    pub(crate) skip_count: usize,
    pub(crate) warning_count: usize,
    pub(crate) diagnostics: sidereon_core::nmea::Diagnostics,
}

impl SidereonNmeaAccumulator {
    pub(crate) fn over(inner: sidereon_core::nmea::NmeaAccumulator) -> Self {
        Self {
            inner,
            epochs: Vec::new(),
            sentences: Vec::new(),
            sentence_count: 0,
            skip_count: 0,
            warning_count: 0,
            diagnostics: sidereon_core::nmea::Diagnostics::new(),
        }
    }
}

/// Independently owned, ordered NMEA sentence or epoch field records.
pub struct SidereonNmeaRecordList {
    records: Vec<String>,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonNmeaSummary {
    pub sentence_count: usize,
    pub epoch_count: usize,
    pub skip_count: usize,
    pub warning_count: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonNmeaChunkSummary {
    pub sentence_count: usize,
    pub completed_epoch_count: usize,
    pub skip_count: usize,
    pub warning_count: usize,
    pub retained_len: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonNmeaEpochSummary {
    pub has_calendar_epoch: bool,
    pub calendar_epoch: SidereonCalendarEpoch,
    pub has_position: bool,
    pub position: SidereonGeodetic,
    pub has_instant_j2000_s: bool,
    pub instant_j2000_s: f64,
    pub has_pdop: bool,
    pub pdop: f64,
    pub has_hdop: bool,
    pub hdop: f64,
    pub has_vdop: bool,
    pub vdop: f64,
    pub used_satellite_count: usize,
    pub satellites_in_view: usize,
    pub sentence_count: usize,
    pub skip_count: usize,
    pub warning_count: usize,
    pub has_gga: bool,
    pub has_rmc: bool,
    pub has_gll: bool,
    pub gsa_count: usize,
    pub gsv_group_count: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonNmeaGgaOptions {
    pub talker: [c_char; NMEA_TALKER_C_BYTES],
    pub utc_seconds_of_day: f64,
    pub position: SidereonGeodetic,
    pub quality: u32,
    pub satellites_used: u8,
    pub hdop: f64,
    pub coordinate_decimals: u8,
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_nmea_parse(
    data: *const u8,
    len: usize,
    out_log: *mut *mut SidereonNmeaLog,
) -> SidereonStatus {
    clear_outputs!([out_log], [data => len]);
    ffi_boundary("sidereon_nmea_parse", SidereonStatus::Panic, || {
        let out_log = c_try!(require_out(out_log, "sidereon_nmea_parse", "out_log"));
        *out_log = ptr::null_mut();
        let bytes = c_try!(require_slice(data, len, "sidereon_nmea_parse", "data"));
        let log = nmea_log_from_parsed(sidereon_core::nmea::parse_nmea(bytes));
        write_boxed_handle(out_log, log);
        SidereonStatus::Ok
    })
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_nmea_log_summary(
    log: *const SidereonNmeaLog,
    out_summary: *mut SidereonNmeaSummary,
) -> SidereonStatus {
    clear_outputs!([out_summary], [log]);
    ffi_boundary("sidereon_nmea_log_summary", SidereonStatus::Panic, || {
        let out = c_try!(require_out(
            out_summary,
            "sidereon_nmea_log_summary",
            "out_summary"
        ));
        let log = c_try!(require_ref(log, "sidereon_nmea_log_summary", "log"));
        *out = nmea_summary(
            log.sentence_count,
            &log.epochs,
            log.skip_count,
            log.warning_count,
        );
        SidereonStatus::Ok
    })
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_nmea_log_epochs(
    log: *const SidereonNmeaLog,
    out: *mut SidereonNmeaEpochSummary,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [log]);
    ffi_boundary("sidereon_nmea_log_epochs", SidereonStatus::Panic, || {
        c_try!(init_copy_counts(
            "sidereon_nmea_log_epochs",
            out_written,
            out_required
        ));
        let log = c_try!(require_ref(log, "sidereon_nmea_log_epochs", "log"));
        let values: Vec<_> = log.epochs.iter().map(nmea_epoch_summary_to_c).collect();
        c_try!(copy_prefix_to_c(
            "sidereon_nmea_log_epochs",
            "out",
            &values,
            out,
            len,
            out_written,
            out_required,
        ));
        SidereonStatus::Ok
    })
}

/// Copy the log's accepted sentences into an owned, input-ordered field list.
/// Each payload is a JSON record with the talker and every decoded field from
/// the accepted typed sentence. Optional values are JSON `null`; enum values
/// include a stable `kind` and their raw or numeric value where applicable.
///
/// # Safety
/// `log` must be a live handle and `out` must point to one writable, aligned
/// result-list pointer.
#[no_mangle]
pub unsafe extern "C" fn sidereon_nmea_log_sentences(
    log: *const SidereonNmeaLog,
    out: *mut *mut SidereonNmeaRecordList,
) -> SidereonStatus {
    const FN: &str = "sidereon_nmea_log_sentences";
    ffi_boundary(FN, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, FN, "out"));
        *out = ptr::null_mut();
        let log = c_try!(require_ref(log, FN, "log"));
        write_boxed_handle(out, nmea_sentence_record_list(&log.sentences));
        SidereonStatus::Ok
    })
}

/// Copy the accumulator's accepted complete-line sentences into an owned,
/// input-ordered field list.
///
/// # Safety
/// `accumulator` must be live and `out` must point to one writable, aligned
/// result-list pointer.
#[no_mangle]
pub unsafe extern "C" fn sidereon_nmea_accumulator_sentences(
    accumulator: *const SidereonNmeaAccumulator,
    out: *mut *mut SidereonNmeaRecordList,
) -> SidereonStatus {
    const FN: &str = "sidereon_nmea_accumulator_sentences";
    ffi_boundary(FN, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, FN, "out"));
        *out = ptr::null_mut();
        let accumulator = c_try!(require_ref(accumulator, FN, "accumulator"));
        write_boxed_handle(out, nmea_sentence_record_list(&accumulator.sentences));
        SidereonStatus::Ok
    })
}

/// Copy all complete singleton, GSA and GSV fields for each log epoch into an
/// owned, epoch-ordered field list. Optional singleton bodies are represented
/// as JSON null when absent; GSA entries and GSV groups retain core ordering.
///
/// # Safety
/// `log` must be live and `out` must point to one writable, aligned
/// result-list pointer.
#[no_mangle]
pub unsafe extern "C" fn sidereon_nmea_log_epoch_records(
    log: *const SidereonNmeaLog,
    out: *mut *mut SidereonNmeaRecordList,
) -> SidereonStatus {
    const FN: &str = "sidereon_nmea_log_epoch_records";
    ffi_boundary(FN, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, FN, "out"));
        *out = ptr::null_mut();
        let log = c_try!(require_ref(log, FN, "log"));
        write_boxed_handle(out, nmea_epoch_record_list(&log.epochs));
        SidereonStatus::Ok
    })
}

/// Copy all complete singleton, GSA and GSV fields for each accumulated epoch
/// into an owned, epoch-ordered field list.
///
/// # Safety
/// `accumulator` must be live and `out` must point to one writable, aligned
/// result-list pointer.
#[no_mangle]
pub unsafe extern "C" fn sidereon_nmea_accumulator_epoch_records(
    accumulator: *const SidereonNmeaAccumulator,
    out: *mut *mut SidereonNmeaRecordList,
) -> SidereonStatus {
    const FN: &str = "sidereon_nmea_accumulator_epoch_records";
    ffi_boundary(FN, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, FN, "out"));
        *out = ptr::null_mut();
        let accumulator = c_try!(require_ref(accumulator, FN, "accumulator"));
        write_boxed_handle(out, nmea_epoch_record_list(&accumulator.epochs));
        SidereonStatus::Ok
    })
}

/// Free an owned NMEA sentence/epoch record list. NULL is accepted.
///
/// # Safety
/// A non-NULL pointer must be a live list returned by this binding and passed
/// here exactly once.
#[no_mangle]
pub unsafe extern "C" fn sidereon_nmea_record_list_free(list: *mut SidereonNmeaRecordList) {
    free_boxed(list);
}

/// Write the number of owned NMEA records to `out_count`.
///
/// # Safety
/// `list` must be live and `out_count` must point to one writable, aligned
/// `usize` that does not alias the list.
#[no_mangle]
pub unsafe extern "C" fn sidereon_nmea_record_list_count(
    list: *const SidereonNmeaRecordList,
    out_count: *mut usize,
) -> SidereonStatus {
    const FN: &str = "sidereon_nmea_record_list_count";
    ffi_boundary(FN, SidereonStatus::Panic, || {
        let out_count = c_try!(require_out(out_count, FN, "out_count"));
        *out_count = 0;
        let list = c_try!(require_ref(list, FN, "list"));
        *out_count = list.records.len();
        SidereonStatus::Ok
    })
}

/// Copy the JSON field payload at `index` using the standard variable-length
/// byte output contract. A too-small buffer is left untouched and the required
/// size is returned.
///
/// # Safety
/// `list` must be live. Buffer and count pointers must meet the non-aliasing
/// writable-storage contract of `copy_prefix_to_c`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_nmea_record_list_get_payload(
    list: *const SidereonNmeaRecordList,
    index: usize,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const FN: &str = "sidereon_nmea_record_list_get_payload";
    clear_outputs!([out_written, out_required; out => len], [list]);
    ffi_boundary(FN, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(FN, out_written, out_required));
        let list = c_try!(require_ref(list, FN, "list"));
        let Some(record) = list.records.get(index) else {
            set_last_error(format!(
                "{FN}: index {index} is out of range ({})",
                list.records.len()
            ));
            return SidereonStatus::InvalidArgument;
        };
        c_try!(copy_prefix_to_c(
            FN,
            "out",
            record.as_bytes(),
            out,
            len,
            out_written,
            out_required,
        ));
        SidereonStatus::Ok
    })
}

/// Copy all parser and epoch-assembly diagnostics into an independently owned
/// list. Parser-scope entries come first; epochs follow in log order. Within
/// each scope, skips precede warnings and each core diagnostic vector keeps its
/// original order.
#[no_mangle]
pub unsafe extern "C" fn sidereon_nmea_log_diagnostics(
    log: *const SidereonNmeaLog,
    out: *mut *mut SidereonNmeaDiagnosticList,
) -> SidereonStatus {
    const FN: &str = "sidereon_nmea_log_diagnostics";
    ffi_boundary(FN, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, FN, "out"));
        *out = ptr::null_mut();
        let log = c_try!(require_ref(log, FN, "log"));
        let mut entries = Vec::new();
        append_nmea_diagnostics(
            &mut entries,
            &log.diagnostics,
            SidereonNmeaDiagnosticSource::Parser,
            None,
        );
        for (index, epoch) in log.epochs.iter().enumerate() {
            append_nmea_diagnostics(
                &mut entries,
                &epoch.diagnostics,
                SidereonNmeaDiagnosticSource::EpochAssembly,
                Some(index),
            );
        }
        write_boxed_handle(out, SidereonNmeaDiagnosticList { entries });
        SidereonStatus::Ok
    })
}

/// Copy parser diagnostics and every retained epoch's assembly diagnostics into
/// an independently owned list.
#[no_mangle]
pub unsafe extern "C" fn sidereon_nmea_accumulator_diagnostics(
    accumulator: *const SidereonNmeaAccumulator,
    out: *mut *mut SidereonNmeaDiagnosticList,
) -> SidereonStatus {
    const FN: &str = "sidereon_nmea_accumulator_diagnostics";
    ffi_boundary(FN, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, FN, "out"));
        *out = ptr::null_mut();
        let accumulator = c_try!(require_ref(accumulator, FN, "accumulator"));
        let mut entries = Vec::new();
        append_nmea_diagnostics(
            &mut entries,
            &accumulator.diagnostics,
            SidereonNmeaDiagnosticSource::Parser,
            None,
        );
        for (index, epoch) in accumulator.epochs.iter().enumerate() {
            append_nmea_diagnostics(
                &mut entries,
                &epoch.diagnostics,
                SidereonNmeaDiagnosticSource::EpochAssembly,
                Some(index),
            );
        }
        write_boxed_handle(out, SidereonNmeaDiagnosticList { entries });
        SidereonStatus::Ok
    })
}

/// Copy one epoch snapshot's full assembly diagnostics into an owned list.
#[no_mangle]
pub unsafe extern "C" fn sidereon_nmea_log_epoch_diagnostics(
    log: *const SidereonNmeaLog,
    epoch_index: usize,
    out: *mut *mut SidereonNmeaDiagnosticList,
) -> SidereonStatus {
    const FN: &str = "sidereon_nmea_log_epoch_diagnostics";
    ffi_boundary(FN, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, FN, "out"));
        *out = ptr::null_mut();
        let log = c_try!(require_ref(log, FN, "log"));
        let epoch = match log.epochs.get(epoch_index) {
            Some(epoch) => epoch,
            None => {
                set_last_error(format!("{FN}: epoch index {epoch_index} is out of range"));
                return SidereonStatus::InvalidArgument;
            }
        };
        let mut entries = Vec::new();
        append_nmea_diagnostics(
            &mut entries,
            &epoch.diagnostics,
            SidereonNmeaDiagnosticSource::EpochAssembly,
            Some(epoch_index),
        );
        write_boxed_handle(out, SidereonNmeaDiagnosticList { entries });
        SidereonStatus::Ok
    })
}

/// Copy one accumulated epoch's full assembly diagnostics into an owned list.
#[no_mangle]
pub unsafe extern "C" fn sidereon_nmea_accumulator_epoch_diagnostics(
    accumulator: *const SidereonNmeaAccumulator,
    epoch_index: usize,
    out: *mut *mut SidereonNmeaDiagnosticList,
) -> SidereonStatus {
    const FN: &str = "sidereon_nmea_accumulator_epoch_diagnostics";
    ffi_boundary(FN, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, FN, "out"));
        *out = ptr::null_mut();
        let accumulator = c_try!(require_ref(accumulator, FN, "accumulator"));
        let epoch = match accumulator.epochs.get(epoch_index) {
            Some(epoch) => epoch,
            None => {
                set_last_error(format!("{FN}: epoch index {epoch_index} is out of range"));
                return SidereonStatus::InvalidArgument;
            }
        };
        let mut entries = Vec::new();
        append_nmea_diagnostics(
            &mut entries,
            &epoch.diagnostics,
            SidereonNmeaDiagnosticSource::EpochAssembly,
            Some(epoch_index),
        );
        write_boxed_handle(out, SidereonNmeaDiagnosticList { entries });
        SidereonStatus::Ok
    })
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_nmea_diagnostic_list_count(
    list: *const SidereonNmeaDiagnosticList,
    out_count: *mut usize,
) -> SidereonStatus {
    const FN: &str = "sidereon_nmea_diagnostic_list_count";
    clear_outputs!([out_count], [list]);
    ffi_boundary(FN, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_count, FN, "out_count"));
        let list = c_try!(require_ref(list, FN, "list"));
        *out = list.entries.len();
        SidereonStatus::Ok
    })
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_nmea_diagnostic_list_get_info(
    list: *const SidereonNmeaDiagnosticList,
    index: usize,
    out_info: *mut SidereonNmeaDiagnosticInfo,
) -> SidereonStatus {
    const FN: &str = "sidereon_nmea_diagnostic_list_get_info";
    clear_outputs!([out_info], [list]);
    ffi_boundary(FN, SidereonStatus::Panic, || {
        let list = c_try!(require_ref(list, FN, "list"));
        let out = c_try!(require_out(out_info, FN, "out_info"));
        let Some(entry) = list.entries.get(index) else {
            set_last_error(format!("{FN}: index {index} is out of range"));
            return SidereonStatus::InvalidArgument;
        };
        *out = entry.info;
        SidereonStatus::Ok
    })
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_nmea_diagnostic_list_get_payload(
    list: *const SidereonNmeaDiagnosticList,
    index: usize,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const FN: &str = "sidereon_nmea_diagnostic_list_get_payload";
    clear_outputs!([out_written, out_required; out => len], [list]);
    ffi_boundary(FN, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(FN, out_written, out_required));
        let list = c_try!(require_ref(list, FN, "list"));
        let Some(entry) = list.entries.get(index) else {
            set_last_error(format!("{FN}: index {index} is out of range"));
            return SidereonStatus::InvalidArgument;
        };
        c_try!(copy_prefix_to_c(
            FN,
            "out",
            entry.payload.as_bytes(),
            out,
            len,
            out_written,
            out_required,
        ));
        SidereonStatus::Ok
    })
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_nmea_diagnostic_list_free(list: *mut SidereonNmeaDiagnosticList) {
    free_boxed(list);
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_nmea_log_free(log: *mut SidereonNmeaLog) {
    free_boxed(log);
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_nmea_accumulator_new(
    out_accumulator: *mut *mut SidereonNmeaAccumulator,
) -> SidereonStatus {
    clear_outputs!([out_accumulator], []);
    ffi_boundary(
        "sidereon_nmea_accumulator_new",
        SidereonStatus::Panic,
        || {
            let out_accumulator = c_try!(require_out(
                out_accumulator,
                "sidereon_nmea_accumulator_new",
                "out_accumulator"
            ));
            *out_accumulator = ptr::null_mut();
            write_boxed_handle(
                out_accumulator,
                SidereonNmeaAccumulator::over(sidereon_core::nmea::NmeaAccumulator::new()),
            );
            SidereonStatus::Ok
        },
    )
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_nmea_accumulator_push(
    accumulator: *mut SidereonNmeaAccumulator,
    data: *const u8,
    len: usize,
    out_summary: *mut SidereonNmeaChunkSummary,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_nmea_accumulator_push",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out_summary,
                "sidereon_nmea_accumulator_push",
                "out_summary"
            ));
            *out = SidereonNmeaChunkSummary {
                sentence_count: 0,
                completed_epoch_count: 0,
                skip_count: 0,
                warning_count: 0,
                retained_len: 0,
            };
            let accumulator = c_try!(require_mut(
                accumulator,
                "sidereon_nmea_accumulator_push",
                "accumulator"
            ));
            let bytes = c_try!(require_slice(
                data,
                len,
                "sidereon_nmea_accumulator_push",
                "data"
            ));
            let output = accumulator.inner.push_bytes(bytes);
            let sentence_count = output.sentences.len();
            accumulator
                .sentences
                .extend(output.sentences.iter().cloned());
            let mut skip_count = output.diagnostics.skips.len();
            let mut warning_count = output.diagnostics.warnings.len();
            accumulator
                .diagnostics
                .skips
                .extend(output.diagnostics.skips.iter().cloned());
            accumulator
                .diagnostics
                .warnings
                .extend(output.diagnostics.warnings.iter().cloned());
            let completed_epoch_count = output.snapshots.len();
            for epoch in &output.snapshots {
                let (epoch_skips, epoch_warnings) = nmea_epoch_diagnostic_counts(epoch);
                skip_count += epoch_skips;
                warning_count += epoch_warnings;
            }
            accumulator.sentence_count += sentence_count;
            accumulator.skip_count += skip_count;
            accumulator.warning_count += warning_count;
            accumulator.epochs.extend(output.snapshots);
            *out = SidereonNmeaChunkSummary {
                sentence_count,
                completed_epoch_count,
                skip_count,
                warning_count,
                retained_len: accumulator.inner.retained_len(),
            };
            SidereonStatus::Ok
        },
    )
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_nmea_accumulator_finish(
    accumulator: *mut SidereonNmeaAccumulator,
    out_summary: *mut SidereonNmeaChunkSummary,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_nmea_accumulator_finish",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out_summary,
                "sidereon_nmea_accumulator_finish",
                "out_summary"
            ));
            *out = SidereonNmeaChunkSummary {
                sentence_count: 0,
                completed_epoch_count: 0,
                skip_count: 0,
                warning_count: 0,
                retained_len: 0,
            };
            let accumulator = c_try!(require_mut(
                accumulator,
                "sidereon_nmea_accumulator_finish",
                "accumulator"
            ));
            let output = accumulator.inner.finish_with_output();
            let sentence_count = output.sentences.len();
            accumulator
                .sentences
                .extend(output.sentences.iter().cloned());
            let mut skip_count = output.diagnostics.skips.len();
            let mut warning_count = output.diagnostics.warnings.len();
            accumulator
                .diagnostics
                .skips
                .extend(output.diagnostics.skips.iter().cloned());
            accumulator
                .diagnostics
                .warnings
                .extend(output.diagnostics.warnings.iter().cloned());
            for epoch in &output.snapshots {
                let (epoch_skips, epoch_warnings) = nmea_epoch_diagnostic_counts(epoch);
                skip_count += epoch_skips;
                warning_count += epoch_warnings;
            }
            let completed_epoch_count = output.snapshots.len();
            accumulator.sentence_count += sentence_count;
            accumulator.skip_count += skip_count;
            accumulator.warning_count += warning_count;
            accumulator.epochs.extend(output.snapshots);
            *out = SidereonNmeaChunkSummary {
                sentence_count,
                completed_epoch_count,
                skip_count,
                warning_count,
                retained_len: accumulator.inner.retained_len(),
            };
            SidereonStatus::Ok
        },
    )
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_nmea_accumulator_summary(
    accumulator: *const SidereonNmeaAccumulator,
    out_summary: *mut SidereonNmeaSummary,
) -> SidereonStatus {
    clear_outputs!([out_summary], [accumulator]);
    ffi_boundary(
        "sidereon_nmea_accumulator_summary",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out_summary,
                "sidereon_nmea_accumulator_summary",
                "out_summary"
            ));
            let accumulator = c_try!(require_ref(
                accumulator,
                "sidereon_nmea_accumulator_summary",
                "accumulator"
            ));
            *out = nmea_summary(
                accumulator.sentence_count,
                &accumulator.epochs,
                accumulator.skip_count,
                accumulator.warning_count,
            );
            SidereonStatus::Ok
        },
    )
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_nmea_accumulator_epochs(
    accumulator: *const SidereonNmeaAccumulator,
    out: *mut SidereonNmeaEpochSummary,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [accumulator]);
    ffi_boundary(
        "sidereon_nmea_accumulator_epochs",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_nmea_accumulator_epochs",
                out_written,
                out_required
            ));
            let accumulator = c_try!(require_ref(
                accumulator,
                "sidereon_nmea_accumulator_epochs",
                "accumulator"
            ));
            let values: Vec<_> = accumulator
                .epochs
                .iter()
                .map(nmea_epoch_summary_to_c)
                .collect();
            c_try!(copy_prefix_to_c(
                "sidereon_nmea_accumulator_epochs",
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

#[no_mangle]
pub unsafe extern "C" fn sidereon_nmea_accumulator_retained_len(
    accumulator: *const SidereonNmeaAccumulator,
    out_len: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_len], [accumulator]);
    ffi_boundary(
        "sidereon_nmea_accumulator_retained_len",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out_len,
                "sidereon_nmea_accumulator_retained_len",
                "out_len"
            ));
            let accumulator = c_try!(require_ref(
                accumulator,
                "sidereon_nmea_accumulator_retained_len",
                "accumulator"
            ));
            *out = accumulator.inner.retained_len();
            SidereonStatus::Ok
        },
    )
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_nmea_accumulator_free(accumulator: *mut SidereonNmeaAccumulator) {
    free_boxed(accumulator);
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_nmea_write_gga(
    options: *const SidereonNmeaGgaOptions,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const FN: &str = "sidereon_nmea_write_gga";
    clear_outputs!([out_written, out_required; out => len], [options]);
    engine_error_operation_boundary(FN, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(FN, out_written, out_required));
        let options = c_try!(require_ref(options, FN, "options"));
        let talker = c_try!(nmea_talker_from_c(FN, &options.talker));
        let time = match sidereon_core::nmea::NmeaTime::from_seconds_of_day_floor_centis(
            options.utc_seconds_of_day,
        ) {
            Ok(time) => time,
            Err(err) => {
                return nmea_write_error(FN, &err);
            }
        };
        let position = c_try!(geodetic_to_wgs84(FN, "position", options.position));
        let quality = c_try!(nmea_gga_quality_from_c(FN, options.quality));
        let gga = match sidereon_core::nmea::Gga::vrs_position(
            position,
            time,
            quality,
            options.satellites_used,
            options.hdop,
            options.coordinate_decimals,
        ) {
            Ok(gga) => gga,
            Err(err) => {
                return nmea_write_error(FN, &err);
            }
        };
        let sentence = match sidereon_core::nmea::write_gga(talker, &gga) {
            Ok(sentence) => sentence,
            Err(err) => {
                return nmea_write_error(FN, &err);
            }
        };
        c_try!(copy_prefix_to_c(
            FN,
            "out",
            sentence.as_bytes(),
            out,
            len,
            out_written,
            out_required,
        ));
        SidereonStatus::Ok
    })
}

pub(crate) fn nmea_write_error(
    fn_name: &str,
    error: &sidereon_core::nmea::NmeaError,
) -> SidereonStatus {
    record_engine_error(
        SidereonEngineErrorFamily::Nmea,
        fn_name,
        nmea_error_value(error),
    );
    set_last_error(format!("{fn_name}: {error}"));
    SidereonStatus::InvalidArgument
}

fn nmea_summary(
    sentence_count: usize,
    epochs: &[sidereon_core::nmea::EpochSnapshot],
    skip_count: usize,
    warning_count: usize,
) -> SidereonNmeaSummary {
    SidereonNmeaSummary {
        sentence_count,
        epoch_count: epochs.len(),
        skip_count,
        warning_count,
    }
}

fn nmea_sentence_record_list(
    sentences: &[sidereon_core::nmea::NmeaSentence],
) -> SidereonNmeaRecordList {
    SidereonNmeaRecordList {
        records: sentences
            .iter()
            .enumerate()
            .map(|(index, sentence)| nmea_sentence_record(index, sentence).to_string())
            .collect(),
    }
}

fn nmea_epoch_record_list(epochs: &[sidereon_core::nmea::EpochSnapshot]) -> SidereonNmeaRecordList {
    SidereonNmeaRecordList {
        records: epochs
            .iter()
            .enumerate()
            .map(|(index, epoch)| nmea_epoch_record(index, epoch).to_string())
            .collect(),
    }
}

fn nmea_sentence_record(index: usize, sentence: &sidereon_core::nmea::NmeaSentence) -> Value {
    json!({
        "kind": "sentence",
        "index": index,
        "talker": nmea_talker_value(sentence.talker),
        "body": nmea_body_value(&sentence.body),
    })
}

fn nmea_epoch_record(index: usize, epoch: &sidereon_core::nmea::EpochSnapshot) -> Value {
    json!({
        "kind": "epoch",
        "index": index,
        "time": epoch.time_of_day.map(nmea_time_value),
        "date": epoch.date.map(nmea_date_value),
        "gga": epoch.gga.as_ref().map(nmea_gga_value),
        "rmc": epoch.rmc.as_ref().map(nmea_rmc_value),
        "gll": epoch.gll.as_ref().map(nmea_gll_value),
        "gst": epoch.gst.as_ref().map(nmea_gst_value),
        "vtg": epoch.vtg.as_ref().map(nmea_vtg_value),
        "zda": epoch.zda.as_ref().map(nmea_zda_value),
        "gsa": epoch.gsa.iter().map(|entry| json!({
            "system": entry.system.map(nmea_system_value),
            "body": nmea_gsa_value(&entry.gsa),
        })).collect::<Vec<_>>(),
        "gsv": epoch.gsv.iter().map(|group| json!({
            "talker": nmea_talker_value(group.talker),
            "signal": group.signal.map(nmea_signal_value),
            "claimed_in_view": group.claimed_in_view,
            "complete": group.complete,
            "satellites": group.satellites.iter().map(nmea_gsv_satellite_value).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
        "sentence_count": epoch.sentence_count,
        "diagnostic_counts": {
            "skips": epoch.diagnostics.skips.len(),
            "warnings": epoch.diagnostics.warnings.len(),
        },
    })
}

fn nmea_system_value(system: sidereon_core::GnssSystem) -> Value {
    json!(format!("{system:?}"))
}

fn nmea_talker_value(talker: sidereon_core::nmea::NmeaTalker) -> Value {
    use sidereon_core::nmea::NmeaTalker as T;
    match talker {
        T::System(system) => json!({
            "kind": "system",
            "system": nmea_system_value(system),
            "code": match system {
                sidereon_core::GnssSystem::Gps | sidereon_core::GnssSystem::Sbas => "GP",
                sidereon_core::GnssSystem::Glonass => "GL",
                sidereon_core::GnssSystem::Galileo => "GA",
                sidereon_core::GnssSystem::BeiDou => "GB",
                sidereon_core::GnssSystem::Qzss => "GQ",
                sidereon_core::GnssSystem::Navic => "GI",
            },
        }),
        T::Combined => json!({"kind": "combined", "code": "GN"}),
        T::Other(bytes) => json!({
            "kind": "other",
            "bytes": bytes,
            "code": String::from_utf8_lossy(&bytes),
        }),
    }
}

fn nmea_time_value(time: sidereon_core::nmea::NmeaTime) -> Value {
    json!({
        "hour": time.hour,
        "minute": time.minute,
        "second": time.second,
        "nanos": time.nanos,
        "decimals": time.decimals,
    })
}

fn nmea_date_value(date: sidereon_core::nmea::NmeaDate) -> Value {
    json!({"year": date.year, "month": date.month, "day": date.day})
}

fn nmea_coordinate_value(coordinate: sidereon_core::nmea::NmeaCoordinate) -> Value {
    json!({
        "degrees": coordinate.degrees,
        "minutes_scaled": coordinate.minutes_scaled,
        "decimals": coordinate.decimals,
        "negative": coordinate.negative,
        "degrees_f64": coordinate.degrees_f64(),
    })
}

fn nmea_quality_value(quality: sidereon_core::nmea::GgaQuality) -> Value {
    use sidereon_core::nmea::GgaQuality as Q;
    let kind = match quality {
        Q::Invalid => "invalid",
        Q::GpsSps => "gps_sps",
        Q::Differential => "differential",
        Q::Pps => "pps",
        Q::RtkFixed => "rtk_fixed",
        Q::RtkFloat => "rtk_float",
        Q::Estimated => "estimated",
        Q::Manual => "manual",
        Q::Simulator => "simulator",
        Q::Other(_) => "other",
    };
    json!({"kind": kind, "value": quality.value()})
}

fn nmea_satellite_value(number: sidereon_core::nmea::NmeaSatNumber) -> Value {
    json!({
        "raw": number.raw,
        "resolved": number.resolved.map(|satellite| satellite.to_string()),
    })
}

fn nmea_signal_value(signal: sidereon_core::nmea::NmeaSignalId) -> Value {
    json!({
        "system": signal.system.map(nmea_system_value),
        "id": signal.id,
        "carrier_band": signal.carrier_band().map(|band| format!("{band:?}")),
    })
}

fn nmea_status_value(status: sidereon_core::nmea::RmcStatus) -> Value {
    use sidereon_core::nmea::RmcStatus as S;
    match status {
        S::Valid => json!({"kind": "valid", "value": "A"}),
        S::Warning => json!({"kind": "warning", "value": "V"}),
        S::Other(value) => json!({"kind": "other", "value": value.to_string()}),
    }
}

fn nmea_gga_value(gga: &sidereon_core::nmea::Gga) -> Value {
    json!({
        "kind": "gga",
        "time": gga.time.map(nmea_time_value),
        "latitude": gga.latitude.map(nmea_coordinate_value),
        "longitude": gga.longitude.map(nmea_coordinate_value),
        "quality": gga.quality.map(nmea_quality_value),
        "satellites_used": gga.satellites_used,
        "hdop": gga.hdop,
        "altitude_msl_m": gga.altitude_msl_m,
        "geoid_separation_m": gga.geoid_separation_m,
        "differential_age_s": gga.differential_age_s,
        "differential_station_id": gga.differential_station_id,
    })
}

fn nmea_rmc_value(rmc: &sidereon_core::nmea::Rmc) -> Value {
    json!({
        "kind": "rmc",
        "time": rmc.time.map(nmea_time_value),
        "status": rmc.status.map(nmea_status_value),
        "latitude": rmc.latitude.map(nmea_coordinate_value),
        "longitude": rmc.longitude.map(nmea_coordinate_value),
        "speed_over_ground_kn": rmc.speed_over_ground_kn,
        "course_over_ground_deg": rmc.course_over_ground_deg,
        "date": rmc.date.map(nmea_date_value),
        "magnetic_variation_deg": rmc.magnetic_variation_deg,
        "faa_mode": rmc.faa_mode.map(|value| value.to_string()),
        "navigational_status": rmc.navigational_status.map(|value| value.to_string()),
    })
}

fn nmea_gsa_value(gsa: &sidereon_core::nmea::Gsa) -> Value {
    use sidereon_core::nmea::{GsaFixMode as F, GsaSelectionMode as M};
    let selection_mode = gsa.selection_mode.map(|mode| match mode {
        M::Manual => json!({"kind": "manual", "value": "M"}),
        M::Automatic => json!({"kind": "automatic", "value": "A"}),
        M::Other(value) => json!({"kind": "other", "value": value.to_string()}),
    });
    let fix_mode = gsa.fix_mode.map(|mode| match mode {
        F::None => json!({"kind": "none", "value": 1}),
        F::TwoD => json!({"kind": "two_d", "value": 2}),
        F::ThreeD => json!({"kind": "three_d", "value": 3}),
        F::Other(value) => json!({"kind": "other", "value" : value}),
    });
    json!({
        "kind": "gsa",
        "selection_mode": selection_mode,
        "fix_mode": fix_mode,
        "satellites": gsa.satellites.iter().copied().map(nmea_satellite_value).collect::<Vec<_>>(),
        "pdop": gsa.pdop,
        "hdop": gsa.hdop,
        "vdop": gsa.vdop,
        "system_id": gsa.system_id,
        "system": gsa.system.map(nmea_system_value),
    })
}

fn nmea_gsv_satellite_value(satellite: &sidereon_core::nmea::GsvSatellite) -> Value {
    json!({
        "sat_number": satellite.sat_number.map(nmea_satellite_value),
        "elevation_deg": satellite.elevation_deg,
        "azimuth_deg": satellite.azimuth_deg,
        "cn0_db_hz": satellite.cn0_db_hz,
    })
}

fn nmea_gsv_value(gsv: &sidereon_core::nmea::Gsv) -> Value {
    json!({
        "kind": "gsv",
        "total_messages": gsv.total_messages,
        "message_number": gsv.message_number,
        "satellites_in_view": gsv.satellites_in_view,
        "satellites": gsv.satellites.iter().map(nmea_gsv_satellite_value).collect::<Vec<_>>(),
        "signal": gsv.signal.map(nmea_signal_value),
    })
}

fn nmea_gst_value(gst: &sidereon_core::nmea::Gst) -> Value {
    json!({
        "kind": "gst",
        "time": gst.time.map(nmea_time_value),
        "rms_range_residual_m": gst.rms_range_residual_m,
        "semi_major_error_m": gst.semi_major_error_m,
        "semi_minor_error_m": gst.semi_minor_error_m,
        "orientation_deg": gst.orientation_deg,
        "latitude_sigma_m": gst.latitude_sigma_m,
        "longitude_sigma_m": gst.longitude_sigma_m,
        "altitude_sigma_m": gst.altitude_sigma_m,
    })
}

fn nmea_vtg_value(vtg: &sidereon_core::nmea::Vtg) -> Value {
    json!({
        "kind": "vtg",
        "course_true_deg": vtg.course_true_deg,
        "course_magnetic_deg": vtg.course_magnetic_deg,
        "speed_kn": vtg.speed_kn,
        "speed_kmh": vtg.speed_kmh,
        "faa_mode": vtg.faa_mode.map(|value| value.to_string()),
    })
}

fn nmea_gll_value(gll: &sidereon_core::nmea::Gll) -> Value {
    json!({
        "kind": "gll",
        "latitude": gll.latitude.map(nmea_coordinate_value),
        "longitude": gll.longitude.map(nmea_coordinate_value),
        "time": gll.time.map(nmea_time_value),
        "status": gll.status.map(nmea_status_value),
        "faa_mode": gll.faa_mode.map(|value| value.to_string()),
    })
}

fn nmea_zda_value(zda: &sidereon_core::nmea::Zda) -> Value {
    json!({
        "kind": "zda",
        "time": zda.time.map(nmea_time_value),
        "date": zda.date.map(nmea_date_value),
        "local_zone_hours": zda.local_zone_hours,
        "local_zone_minutes": zda.local_zone_minutes,
    })
}

fn nmea_body_value(body: &sidereon_core::nmea::NmeaBody) -> Value {
    use sidereon_core::nmea::NmeaBody as B;
    match body {
        B::Gga(value) => nmea_gga_value(value),
        B::Rmc(value) => nmea_rmc_value(value),
        B::Gsa(value) => nmea_gsa_value(value),
        B::Gsv(value) => nmea_gsv_value(value),
        B::Gst(value) => nmea_gst_value(value),
        B::Vtg(value) => nmea_vtg_value(value),
        B::Gll(value) => nmea_gll_value(value),
        B::Zda(value) => nmea_zda_value(value),
    }
}

fn append_nmea_diagnostics(
    entries: &mut Vec<OwnedNmeaDiagnostic>,
    diagnostics: &sidereon_core::nmea::Diagnostics,
    source: SidereonNmeaDiagnosticSource,
    epoch_index: Option<usize>,
) {
    for skip in &diagnostics.skips {
        let payload = nmea_skip_value(skip).to_string();
        entries.push(OwnedNmeaDiagnostic {
            info: SidereonNmeaDiagnosticInfo {
                source,
                kind: SidereonNmeaDiagnosticKind::Skip,
                has_epoch_index: epoch_index.is_some(),
                epoch_index: epoch_index.unwrap_or(0),
                payload_len: payload.len(),
            },
            payload,
        });
    }
    for warning in &diagnostics.warnings {
        let payload = nmea_warning_value(warning).to_string();
        entries.push(OwnedNmeaDiagnostic {
            info: SidereonNmeaDiagnosticInfo {
                source,
                kind: SidereonNmeaDiagnosticKind::Warning,
                has_epoch_index: epoch_index.is_some(),
                epoch_index: epoch_index.unwrap_or(0),
                payload_len: payload.len(),
            },
            payload,
        });
    }
}

fn nmea_epoch_summary_to_c(epoch: &sidereon_core::nmea::EpochSnapshot) -> SidereonNmeaEpochSummary {
    let calendar_epoch = nmea_epoch_calendar(epoch);
    let instant_j2000_s = epoch.instant_utc().and_then(|_| {
        calendar_epoch.map(|epoch| {
            sidereon_core::astro::time::civil::j2000_seconds(
                epoch.year,
                epoch.month,
                epoch.day,
                epoch.hour,
                epoch.minute,
                epoch.second,
            )
        })
    });
    let position = epoch.position();
    let pdop = epoch.pdop();
    let hdop = epoch.hdop();
    let vdop = epoch.vdop();
    let (skip_count, warning_count) = nmea_epoch_diagnostic_counts(epoch);
    SidereonNmeaEpochSummary {
        has_calendar_epoch: calendar_epoch.is_some(),
        calendar_epoch: calendar_epoch.unwrap_or(SidereonCalendarEpoch {
            year: 0,
            month: 0,
            day: 0,
            hour: 0,
            minute: 0,
            second: 0.0,
        }),
        has_position: position.is_some(),
        position: position
            .as_ref()
            .map(geodetic_to_c)
            .unwrap_or_else(empty_geodetic),
        has_instant_j2000_s: instant_j2000_s.is_some(),
        instant_j2000_s: instant_j2000_s.unwrap_or(0.0),
        has_pdop: pdop.is_some(),
        pdop: pdop.unwrap_or(0.0),
        has_hdop: hdop.is_some(),
        hdop: hdop.unwrap_or(0.0),
        has_vdop: vdop.is_some(),
        vdop: vdop.unwrap_or(0.0),
        used_satellite_count: epoch.used_satellites().count(),
        satellites_in_view: epoch.satellites_in_view(),
        sentence_count: epoch.sentence_count,
        skip_count,
        warning_count,
        has_gga: epoch.gga.is_some(),
        has_rmc: epoch.rmc.is_some(),
        has_gll: epoch.gll.is_some(),
        gsa_count: epoch.gsa.len(),
        gsv_group_count: epoch.gsv.len(),
    }
}

pub(crate) fn nmea_gga_quality_from_c(
    fn_name: &str,
    quality: u32,
) -> Result<sidereon_core::nmea::GgaQuality, SidereonStatus> {
    if quality > u32::from(u8::MAX) {
        set_last_error(format!("{fn_name}: invalid GGA quality {quality}"));
        return Err(SidereonStatus::InvalidArgument);
    }
    Ok(match quality as u8 {
        0 => sidereon_core::nmea::GgaQuality::Invalid,
        1 => sidereon_core::nmea::GgaQuality::GpsSps,
        2 => sidereon_core::nmea::GgaQuality::Differential,
        3 => sidereon_core::nmea::GgaQuality::Pps,
        4 => sidereon_core::nmea::GgaQuality::RtkFixed,
        5 => sidereon_core::nmea::GgaQuality::RtkFloat,
        6 => sidereon_core::nmea::GgaQuality::Estimated,
        7 => sidereon_core::nmea::GgaQuality::Manual,
        8 => sidereon_core::nmea::GgaQuality::Simulator,
        other => sidereon_core::nmea::GgaQuality::Other(other),
    })
}

pub(crate) fn nmea_talker_from_c(
    fn_name: &str,
    talker: &[c_char; NMEA_TALKER_C_BYTES],
) -> Result<sidereon_core::nmea::NmeaTalker, SidereonStatus> {
    let talker = fixed_c_array_to_string(fn_name, "talker", talker)?;
    if talker.len() != 2 || !talker.bytes().all(|byte| byte.is_ascii()) {
        set_last_error(format!("{fn_name}: talker must be exactly two ASCII bytes"));
        return Err(SidereonStatus::InvalidArgument);
    }
    Ok(sidereon_core::nmea::NmeaTalker::parse(&talker))
}

fn nmea_log_from_parsed(
    parsed: sidereon_core::nmea::Parsed<sidereon_core::nmea::NmeaLog>,
) -> SidereonNmeaLog {
    let sentence_count = parsed.value.sentences.len();
    let epochs = sidereon_core::nmea::group_epochs(&parsed.value);
    let sentences = parsed.value.sentences;
    let mut skip_count = parsed.diagnostics.skips.len();
    let mut warning_count = parsed.diagnostics.warnings.len();
    let diagnostics = parsed.diagnostics;
    for epoch in &epochs {
        let (epoch_skips, epoch_warnings) = nmea_epoch_diagnostic_counts(epoch);
        skip_count += epoch_skips;
        warning_count += epoch_warnings;
    }
    SidereonNmeaLog {
        epochs,
        sentences,
        diagnostics,
        sentence_count,
        skip_count,
        warning_count,
    }
}

fn nmea_epoch_diagnostic_counts(epoch: &sidereon_core::nmea::EpochSnapshot) -> (usize, usize) {
    (
        epoch.diagnostics.skips.len(),
        epoch.diagnostics.warnings.len(),
    )
}

fn nmea_epoch_calendar(
    epoch: &sidereon_core::nmea::EpochSnapshot,
) -> Option<SidereonCalendarEpoch> {
    let date = epoch.date?;
    let time = epoch.time_of_day?;
    Some(SidereonCalendarEpoch {
        year: i32::from(date.year),
        month: i32::from(date.month),
        day: i32::from(date.day),
        hour: i32::from(time.hour),
        minute: i32::from(time.minute),
        second: f64::from(time.second) + f64::from(time.nanos) * 1.0e-9,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine_error::snapshot_engine_error_for_test;

    const GGA: &str = "$GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,*47";

    fn epoch_summary(
        date: Option<sidereon_core::nmea::NmeaDate>,
        time_of_day: Option<sidereon_core::nmea::NmeaTime>,
    ) -> SidereonNmeaEpochSummary {
        nmea_epoch_summary_to_c(&sidereon_core::nmea::EpochSnapshot {
            time_of_day,
            date,
            gga: None,
            rmc: None,
            gll: None,
            gst: None,
            vtg: None,
            zda: None,
            gsa: Vec::new(),
            gsv: Vec::new(),
            sentence_count: 0,
            diagnostics: sidereon_core::nmea::Diagnostics::new(),
        })
    }

    #[test]
    fn nmea_epoch_summary_preserves_published_ordinary_instant() {
        const PUBLISHED_3_0_1_INSTANT_J2000_S: f64 = 0.12345678900000001;
        let ordinary = epoch_summary(
            Some(sidereon_core::nmea::NmeaDate::new(2000, 1, 1).unwrap()),
            Some(sidereon_core::nmea::NmeaTime::parse("120000.123456789").unwrap()),
        );
        assert!(ordinary.has_calendar_epoch);
        assert!(ordinary.has_instant_j2000_s);
        assert_eq!(ordinary.instant_j2000_s, PUBLISHED_3_0_1_INSTANT_J2000_S);
    }

    #[test]
    fn nmea_epoch_summary_uses_canonical_instant_validation() {
        let date = sidereon_core::nmea::NmeaDate::new(2000, 1, 1).unwrap();

        let whole_leap = epoch_summary(
            Some(date),
            Some(sidereon_core::nmea::NmeaTime::parse("235960").unwrap()),
        );
        assert!(whole_leap.has_instant_j2000_s);
        assert_eq!(whole_leap.instant_j2000_s, 43_200.0);

        let fractional_leap = epoch_summary(
            Some(date),
            Some(sidereon_core::nmea::NmeaTime::parse("235960.123456789").unwrap()),
        );
        assert!(fractional_leap.has_calendar_epoch);
        assert_eq!(fractional_leap.calendar_epoch.second, 60.123456789);
        assert!(!fractional_leap.has_instant_j2000_s);
        assert_eq!(fractional_leap.instant_j2000_s, 0.0);

        let missing_date = epoch_summary(
            None,
            Some(sidereon_core::nmea::NmeaTime::parse("120000").unwrap()),
        );
        assert!(!missing_date.has_instant_j2000_s);
        assert_eq!(missing_date.instant_j2000_s, 0.0);

        let missing_time = epoch_summary(Some(date), None);
        assert!(!missing_time.has_instant_j2000_s);
        assert_eq!(missing_time.instant_j2000_s, 0.0);
    }

    unsafe fn diagnostic_payload(list: *const SidereonNmeaDiagnosticList, index: usize) -> String {
        let mut info = std::mem::MaybeUninit::<SidereonNmeaDiagnosticInfo>::uninit();
        assert_eq!(
            sidereon_nmea_diagnostic_list_get_info(list, index, info.as_mut_ptr()),
            SidereonStatus::Ok
        );
        let info = info.assume_init();
        let mut bytes = vec![0u8; info.payload_len];
        let mut written = 0usize;
        let mut required = 0usize;
        assert_eq!(
            sidereon_nmea_diagnostic_list_get_payload(
                list,
                index,
                bytes.as_mut_ptr(),
                bytes.len(),
                &mut written,
                &mut required,
            ),
            SidereonStatus::Ok
        );
        assert_eq!(written, info.payload_len);
        assert_eq!(required, info.payload_len);
        String::from_utf8(bytes).expect("diagnostic JSON is UTF-8")
    }

    unsafe fn record_payload(list: *const SidereonNmeaRecordList, index: usize) -> Value {
        let mut written = 0usize;
        let mut required = 0usize;
        assert_eq!(
            sidereon_nmea_record_list_get_payload(
                list,
                index,
                ptr::null_mut(),
                0,
                &mut written,
                &mut required,
            ),
            SidereonStatus::Ok
        );
        let mut bytes = vec![0u8; required];
        assert_eq!(
            sidereon_nmea_record_list_get_payload(
                list,
                index,
                bytes.as_mut_ptr(),
                bytes.len(),
                &mut written,
                &mut required,
            ),
            SidereonStatus::Ok
        );
        assert_eq!(written, required);
        serde_json::from_slice(&bytes).expect("NMEA record JSON")
    }

    #[test]
    fn nmea_record_lists_preserve_accepted_sentences_and_complete_epoch_fields() {
        unsafe {
            let core_sentences = concat!(
                "$GPRMC,123520,A,4807.038,N,01131.000,E,22.4,84.4,230394,3.1,W,A,S*72\n",
                "$GNGSA,A,3,01,02,03,04,,,,,,,,,1.5,0.9,1.2,1*3B\n",
                "$GPGSV,2,1,05,01,45,083,42,02,17,308,40,03,25,120,39,04,10,200,35,1*68\n",
                "$GPGSV,2,2,05,05,05,010,30,,,,,,,,,1*53\n",
                "$GPGST,123520,1.2,3.4,2.3,45.0,0.5,0.6,0.7*4E\n",
                "$GPVTG,84.4,T,83.1,M,22.4,N,41.5,K,A*25\n",
                "$GPGLL,4807.038,N,01131.000,E,123520,A,A*42\n",
                "$GPZDA,123520,23,03,1994,00,00*48\n",
            );
            let text = format!("{GGA}\n{core_sentences}");
            let mut log = ptr::null_mut();
            assert_eq!(
                sidereon_nmea_parse(text.as_ptr(), text.len(), &mut log),
                SidereonStatus::Ok
            );

            let mut sentences = ptr::null_mut();
            assert_eq!(
                sidereon_nmea_log_sentences(log, &mut sentences),
                SidereonStatus::Ok
            );
            let mut sentence_count = 0usize;
            assert_eq!(
                sidereon_nmea_record_list_count(sentences, &mut sentence_count),
                SidereonStatus::Ok
            );
            assert_eq!(sentence_count, 9);
            let gga = record_payload(sentences, 0);
            assert_eq!(gga["kind"], "sentence");
            assert_eq!(gga["index"], 0);
            assert_eq!(gga["body"]["kind"], "gga");
            assert_eq!(gga["body"]["quality"]["kind"], "gps_sps");
            assert_eq!(gga["body"]["latitude"]["degrees"], 48);

            let rmc = record_payload(sentences, 1);
            assert_eq!(rmc["body"]["kind"], "rmc");
            assert_eq!(rmc["body"]["date"]["year"], 1994);
            assert_eq!(rmc["body"]["status"]["kind"], "valid");

            let gsa = record_payload(sentences, 2);
            assert_eq!(gsa["talker"]["kind"], "combined");
            assert_eq!(gsa["body"]["kind"], "gsa");
            assert_eq!(gsa["body"]["selection_mode"]["kind"], "automatic");
            assert_eq!(gsa["body"]["fix_mode"]["kind"], "three_d");
            assert_eq!(gsa["body"]["satellites"][0]["raw"], 1);
            assert_eq!(gsa["body"]["satellites"][0]["resolved"], "G01");
            assert_eq!(gsa["body"]["system"], "Gps");

            let gsv = record_payload(sentences, 3);
            assert_eq!(gsv["body"]["kind"], "gsv");
            assert_eq!(gsv["body"]["total_messages"], 2);
            assert_eq!(gsv["body"]["message_number"], 1);
            assert_eq!(gsv["body"]["satellites"][0]["cn0_db_hz"], 42);
            assert_eq!(gsv["body"]["signal"]["id"], 1);

            let mut epochs = ptr::null_mut();
            assert_eq!(
                sidereon_nmea_log_epoch_records(log, &mut epochs),
                SidereonStatus::Ok
            );
            let mut epoch_count = 0usize;
            assert_eq!(
                sidereon_nmea_record_list_count(epochs, &mut epoch_count),
                SidereonStatus::Ok
            );
            assert_eq!(epoch_count, 2);
            let first_epoch = record_payload(epochs, 0);
            assert_eq!(first_epoch["gga"]["quality"]["value"], 1);
            assert!(first_epoch["rmc"].is_null());
            let second_epoch = record_payload(epochs, 1);
            assert!(second_epoch["gga"].is_null());
            assert_eq!(second_epoch["rmc"]["kind"], "rmc");
            assert_eq!(second_epoch["gst"]["rms_range_residual_m"], 1.2);
            assert_eq!(second_epoch["vtg"]["speed_kmh"], 41.5);
            assert_eq!(second_epoch["gll"]["status"]["kind"], "valid");
            assert_eq!(second_epoch["zda"]["local_zone_minutes"], 0);
            assert_eq!(second_epoch["gsa"][0]["body"]["system_id"], 1);
            assert_eq!(second_epoch["gsa"][0]["body"]["satellites"][3]["raw"], 4);
            assert_eq!(
                second_epoch["gsv"][0]["satellites"]
                    .as_array()
                    .unwrap()
                    .len(),
                7
            );
            assert_eq!(second_epoch["gsv"][0]["claimed_in_view"], 5);
            assert_eq!(
                second_epoch["gsv"][0]["satellites"][4]["sat_number"]["raw"],
                5
            );
            for empty_slot in [5, 6] {
                assert!(second_epoch["gsv"][0]["satellites"][empty_slot]["sat_number"].is_null());
                assert!(
                    second_epoch["gsv"][0]["satellites"][empty_slot]["elevation_deg"].is_null()
                );
                assert!(second_epoch["gsv"][0]["satellites"][empty_slot]["azimuth_deg"].is_null());
                assert!(second_epoch["gsv"][0]["satellites"][empty_slot]["cn0_db_hz"].is_null());
            }
            assert_eq!(second_epoch["gsv"][0]["complete"], true);
            assert_eq!(second_epoch["sentence_count"], 8);

            sidereon_nmea_log_free(log);
            assert_eq!(
                record_payload(sentences, 2)["body"]["satellites"][0]["resolved"],
                "G01"
            );
            assert_eq!(record_payload(epochs, 1)["zda"]["date"]["day"], 23);
            sidereon_nmea_record_list_free(sentences);
            sidereon_nmea_record_list_free(epochs);

            let mut accumulator = ptr::null_mut();
            assert_eq!(
                sidereon_nmea_accumulator_new(&mut accumulator),
                SidereonStatus::Ok
            );
            let mut summary = std::mem::MaybeUninit::<SidereonNmeaChunkSummary>::uninit();
            assert_eq!(
                sidereon_nmea_accumulator_push(
                    accumulator,
                    text.as_ptr(),
                    text.len(),
                    summary.as_mut_ptr(),
                ),
                SidereonStatus::Ok
            );
            let mut finished = SidereonNmeaChunkSummary {
                sentence_count: 0,
                completed_epoch_count: 0,
                skip_count: 0,
                warning_count: 0,
                retained_len: 0,
            };
            assert_eq!(
                sidereon_nmea_accumulator_finish(accumulator, &mut finished),
                SidereonStatus::Ok
            );
            assert_eq!(
                sidereon_nmea_accumulator_sentences(accumulator, &mut sentences),
                SidereonStatus::Ok
            );
            assert_eq!(
                sidereon_nmea_record_list_count(sentences, &mut sentence_count),
                SidereonStatus::Ok
            );
            assert_eq!(sentence_count, 9);
            assert_eq!(
                sidereon_nmea_accumulator_epoch_records(accumulator, &mut epochs),
                SidereonStatus::Ok
            );
            assert_eq!(
                sidereon_nmea_record_list_count(epochs, &mut epoch_count),
                SidereonStatus::Ok
            );
            assert_eq!(epoch_count, 2);
            assert_eq!(record_payload(sentences, 1)["body"]["kind"], "rmc");
            assert_eq!(record_payload(epochs, 1)["gsa"][0]["body"]["system_id"], 1);
            sidereon_nmea_record_list_free(sentences);
            sidereon_nmea_record_list_free(epochs);
            sidereon_nmea_accumulator_free(accumulator);
        }
    }

    #[test]
    fn accumulator_finish_retains_final_sentences_snapshots_and_diagnostics() {
        unsafe {
            const FIRST: &[u8] =
                b"$GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,*47\r\n";
            const FINAL: &[u8] = b"$GPGGA,123520,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,";
            let mut accumulator = ptr::null_mut();
            assert_eq!(
                sidereon_nmea_accumulator_new(&mut accumulator),
                SidereonStatus::Ok
            );
            let mut summary = std::mem::MaybeUninit::<SidereonNmeaChunkSummary>::uninit();
            assert_eq!(
                sidereon_nmea_accumulator_push(
                    accumulator,
                    FIRST.as_ptr(),
                    FIRST.len(),
                    summary.as_mut_ptr(),
                ),
                SidereonStatus::Ok
            );
            assert_eq!(summary.assume_init().sentence_count, 1);
            assert_eq!(
                sidereon_nmea_accumulator_push(
                    accumulator,
                    FINAL.as_ptr(),
                    FINAL.len(),
                    summary.as_mut_ptr(),
                ),
                SidereonStatus::Ok
            );
            assert_eq!(summary.assume_init().sentence_count, 0);
            assert_eq!(
                sidereon_nmea_accumulator_finish(accumulator, summary.as_mut_ptr()),
                SidereonStatus::Ok
            );
            let finished = summary.assume_init();
            assert_eq!(finished.sentence_count, 1);
            assert_eq!(finished.completed_epoch_count, 2);
            assert_eq!(finished.skip_count, 0);
            assert_eq!(finished.warning_count, 1);
            assert_eq!(finished.retained_len, 0);

            let mut sentence_records = ptr::null_mut();
            let mut epoch_records = ptr::null_mut();
            let mut diagnostics = ptr::null_mut();
            assert_eq!(
                sidereon_nmea_accumulator_sentences(accumulator, &mut sentence_records),
                SidereonStatus::Ok
            );
            assert_eq!(
                sidereon_nmea_accumulator_epoch_records(accumulator, &mut epoch_records),
                SidereonStatus::Ok
            );
            assert_eq!(
                sidereon_nmea_accumulator_diagnostics(accumulator, &mut diagnostics),
                SidereonStatus::Ok
            );
            let mut count = 0usize;
            assert_eq!(
                sidereon_nmea_record_list_count(sentence_records, &mut count),
                SidereonStatus::Ok
            );
            assert_eq!(count, 2);
            assert_eq!(
                record_payload(sentence_records, 1)["body"]["time"]["second"],
                20
            );
            assert_eq!(
                sidereon_nmea_record_list_count(epoch_records, &mut count),
                SidereonStatus::Ok
            );
            assert_eq!(count, 2);
            assert_eq!(record_payload(epoch_records, 0)["time"]["second"], 19);
            assert_eq!(record_payload(epoch_records, 1)["time"]["second"], 20);
            assert_eq!(
                sidereon_nmea_diagnostic_list_count(diagnostics, &mut count),
                SidereonStatus::Ok
            );
            assert_eq!(count, 1);
            let payload: serde_json::Value =
                serde_json::from_str(&diagnostic_payload(diagnostics, 0)).expect("warning JSON");
            assert_eq!(payload["fields"]["at"]["line"], 2);
            assert_eq!(payload["fields"]["warning_kind"], "missing_metadata");

            assert_eq!(
                sidereon_nmea_accumulator_finish(accumulator, summary.as_mut_ptr()),
                SidereonStatus::Ok
            );
            let repeated = summary.assume_init();
            assert_eq!(repeated.sentence_count, 0);
            assert_eq!(repeated.completed_epoch_count, 0);
            assert_eq!(repeated.skip_count, 0);
            assert_eq!(repeated.warning_count, 0);
            sidereon_nmea_accumulator_free(accumulator);
            assert_eq!(record_payload(epoch_records, 1)["time"]["second"], 20);
            assert!(diagnostic_payload(diagnostics, 0).contains("missing_metadata"));
            sidereon_nmea_record_list_free(sentence_records);
            sidereon_nmea_record_list_free(epoch_records);
            sidereon_nmea_diagnostic_list_free(diagnostics);

            let mut malformed = ptr::null_mut();
            assert_eq!(
                sidereon_nmea_accumulator_new(&mut malformed),
                SidereonStatus::Ok
            );
            let bad_line = b"bad line";
            assert_eq!(
                sidereon_nmea_accumulator_push(
                    malformed,
                    bad_line.as_ptr(),
                    bad_line.len(),
                    summary.as_mut_ptr(),
                ),
                SidereonStatus::Ok
            );
            assert_eq!(
                sidereon_nmea_accumulator_finish(malformed, summary.as_mut_ptr()),
                SidereonStatus::Ok
            );
            let malformed_summary = summary.assume_init();
            assert_eq!(malformed_summary.sentence_count, 0);
            assert_eq!(malformed_summary.completed_epoch_count, 0);
            assert_eq!(malformed_summary.skip_count, 1);
            let mut malformed_diagnostics = ptr::null_mut();
            assert_eq!(
                sidereon_nmea_accumulator_diagnostics(malformed, &mut malformed_diagnostics),
                SidereonStatus::Ok
            );
            assert_eq!(
                sidereon_nmea_diagnostic_list_count(malformed_diagnostics, &mut count),
                SidereonStatus::Ok
            );
            assert_eq!(count, 1);
            let skip: serde_json::Value =
                serde_json::from_str(&diagnostic_payload(malformed_diagnostics, 0))
                    .expect("skip JSON");
            assert_eq!(skip["fields"]["at"]["line"], 1);
            sidereon_nmea_accumulator_free(malformed);
            assert_eq!(skip["fields"]["at"]["line"], 1);
            sidereon_nmea_diagnostic_list_free(malformed_diagnostics);
        }
    }

    unsafe fn last_error_text() -> String {
        let required = sidereon_last_error_message(ptr::null_mut(), 0);
        let mut bytes = vec![0 as c_char; required + 1];
        assert_eq!(
            sidereon_last_error_message(bytes.as_mut_ptr(), bytes.len()),
            required
        );
        std::ffi::CStr::from_ptr(bytes.as_ptr())
            .to_string_lossy()
            .into_owned()
    }

    fn valid_gga_options() -> SidereonNmeaGgaOptions {
        SidereonNmeaGgaOptions {
            talker: [b'G' as c_char, b'P' as c_char, 0],
            utc_seconds_of_day: 43_519.0,
            position: SidereonGeodetic {
                lat_rad: 48.1173_f64.to_radians(),
                lon_rad: 11.5166666667_f64.to_radians(),
                height_m: 592.3,
            },
            quality: 1,
            satellites_used: 8,
            hdop: 0.9,
            coordinate_decimals: 3,
        }
    }

    #[test]
    fn nmea_owned_diagnostics_retain_parser_and_epoch_causes_after_source_free() {
        unsafe {
            let text = format!("prefix{GGA}\nbad line\n{GGA}\n");
            let mut log = ptr::null_mut();
            assert_eq!(
                sidereon_nmea_parse(text.as_ptr(), text.len(), &mut log),
                SidereonStatus::Ok
            );
            let mut list = ptr::null_mut();
            assert_eq!(
                sidereon_nmea_log_diagnostics(log, &mut list),
                SidereonStatus::Ok
            );
            let mut count = 0usize;
            assert_eq!(
                sidereon_nmea_diagnostic_list_count(list, &mut count),
                SidereonStatus::Ok
            );
            assert_eq!(count, 3);
            let mut info_out = std::mem::MaybeUninit::<SidereonNmeaDiagnosticInfo>::uninit();
            assert_eq!(
                sidereon_nmea_diagnostic_list_get_info(list, 0, info_out.as_mut_ptr()),
                SidereonStatus::Ok
            );
            let info = info_out.assume_init();
            assert_eq!(info.source, SidereonNmeaDiagnosticSource::Parser);
            assert_eq!(info.kind, SidereonNmeaDiagnosticKind::Skip);
            let skip: serde_json::Value =
                serde_json::from_str(&diagnostic_payload(list, 0)).expect("skip JSON");
            assert_eq!(skip["fields"]["at"]["line"], 2);
            assert_eq!(skip["fields"]["reason"]["kind"], "unknown_block");
            assert_eq!(
                skip["fields"]["reason"]["fields"]["block"],
                "no NMEA start delimiter"
            );

            let mut short = [0xa5u8; 2];
            let mut written = 7usize;
            let mut required = 7usize;
            assert_eq!(
                sidereon_nmea_diagnostic_list_get_payload(
                    list,
                    0,
                    short.as_mut_ptr(),
                    short.len(),
                    &mut written,
                    &mut required,
                ),
                SidereonStatus::InvalidArgument
            );
            assert_eq!(short, [0xa5; 2]);
            assert_eq!(written, 0);
            assert!(required > short.len());
            let mut refused = SidereonNmeaDiagnosticInfo {
                source: SidereonNmeaDiagnosticSource::Parser,
                kind: SidereonNmeaDiagnosticKind::Warning,
                has_epoch_index: true,
                epoch_index: 999,
                payload_len: 999,
            };
            assert_eq!(
                sidereon_nmea_diagnostic_list_get_info(list, usize::MAX, &mut refused),
                SidereonStatus::InvalidArgument
            );
            assert!(!refused.has_epoch_index);
            assert_eq!(refused.epoch_index, 0);
            assert_eq!(refused.payload_len, 0);
            assert!(diagnostic_payload(list, 0).contains("no NMEA start delimiter"));

            assert_eq!(
                sidereon_nmea_diagnostic_list_get_info(list, 1, info_out.as_mut_ptr()),
                SidereonStatus::Ok
            );
            let parser_warning_info = info_out.assume_init();
            assert_eq!(
                parser_warning_info.source,
                SidereonNmeaDiagnosticSource::Parser
            );
            assert_eq!(
                parser_warning_info.kind,
                SidereonNmeaDiagnosticKind::Warning
            );
            let parser_warning: serde_json::Value =
                serde_json::from_str(&diagnostic_payload(list, 1)).expect("parser warning JSON");
            assert_eq!(parser_warning["fields"]["warning_kind"], "mismatch");
            assert_eq!(parser_warning["fields"]["at"]["line"], 1);

            assert_eq!(
                sidereon_nmea_diagnostic_list_get_info(list, 2, info_out.as_mut_ptr()),
                SidereonStatus::Ok
            );
            let epoch_info = info_out.assume_init();
            assert_eq!(
                epoch_info.source,
                SidereonNmeaDiagnosticSource::EpochAssembly
            );
            assert!(epoch_info.has_epoch_index);
            assert_eq!(epoch_info.epoch_index, 0);
            let warning: serde_json::Value =
                serde_json::from_str(&diagnostic_payload(list, 2)).expect("warning JSON");
            assert_eq!(warning["kind"], "warning");
            assert_eq!(warning["fields"]["warning_kind"], "mismatch");

            let mut epoch_list = ptr::null_mut();
            assert_eq!(
                sidereon_nmea_log_epoch_diagnostics(log, 0, &mut epoch_list),
                SidereonStatus::Ok
            );
            assert_eq!(
                sidereon_nmea_diagnostic_list_count(epoch_list, &mut count),
                SidereonStatus::Ok
            );
            assert_eq!(count, 1);
            sidereon_nmea_diagnostic_list_free(epoch_list);

            sidereon_nmea_log_free(log);
            assert!(diagnostic_payload(list, 0).contains("no NMEA start delimiter"));
            sidereon_nmea_diagnostic_list_free(list);
            sidereon_nmea_diagnostic_list_free(ptr::null_mut());

            let mut accumulator = ptr::null_mut();
            assert_eq!(
                sidereon_nmea_accumulator_new(&mut accumulator),
                SidereonStatus::Ok
            );
            let chunk = format!("{GGA}\nbad line\n{GGA}\n");
            let mut summary = std::mem::MaybeUninit::<SidereonNmeaChunkSummary>::uninit();
            assert_eq!(
                sidereon_nmea_accumulator_push(
                    accumulator,
                    chunk.as_ptr(),
                    chunk.len(),
                    summary.as_mut_ptr(),
                ),
                SidereonStatus::Ok
            );
            let mut finished = SidereonNmeaChunkSummary {
                sentence_count: 0,
                completed_epoch_count: 0,
                skip_count: 0,
                warning_count: 0,
                retained_len: 0,
            };
            assert_eq!(
                sidereon_nmea_accumulator_finish(accumulator, &mut finished),
                SidereonStatus::Ok
            );
            assert_eq!(
                sidereon_nmea_accumulator_diagnostics(accumulator, &mut list),
                SidereonStatus::Ok
            );
            assert_eq!(
                sidereon_nmea_diagnostic_list_count(list, &mut count),
                SidereonStatus::Ok
            );
            assert_eq!(count, 2);
            sidereon_nmea_diagnostic_list_free(list);
            list = ptr::null_mut();
            assert_eq!(
                sidereon_nmea_accumulator_epoch_diagnostics(accumulator, 0, &mut list),
                SidereonStatus::Ok
            );
            assert_eq!(
                sidereon_nmea_diagnostic_list_count(list, &mut count),
                SidereonStatus::Ok
            );
            assert_eq!(count, 1);
            sidereon_nmea_diagnostic_list_free(list);
            assert_eq!(
                sidereon_nmea_accumulator_diagnostics(accumulator, &mut list),
                SidereonStatus::Ok
            );
            assert_eq!(
                sidereon_nmea_diagnostic_list_count(list, &mut count),
                SidereonStatus::Ok
            );
            assert_eq!(count, 2);
            sidereon_nmea_accumulator_free(accumulator);
            assert!(diagnostic_payload(list, 0).contains("no NMEA start delimiter"));
            sidereon_nmea_diagnostic_list_free(list);
        }
    }

    #[test]
    fn nmea_writer_records_typed_error_and_clears_it_on_success_and_null() {
        unsafe {
            let mut options = valid_gga_options();
            options.utc_seconds_of_day = f64::NAN;
            let mut output = [0u8; 128];
            let mut written = 9usize;
            let mut required = 9usize;
            assert_eq!(
                sidereon_nmea_write_gga(
                    &options,
                    output.as_mut_ptr(),
                    output.len(),
                    &mut written,
                    &mut required,
                ),
                SidereonStatus::InvalidArgument
            );
            assert_eq!(written, 0);
            assert_eq!(required, 0);
            assert_eq!(
                sidereon_last_error_message(std::ptr::null_mut(), 0),
                "sidereon_nmea_write_gga: invalid input time: must be finite and in [0, 86400)"
                    .len()
            );
            assert_eq!(
                last_error_text(),
                "sidereon_nmea_write_gga: invalid input time: must be finite and in [0, 86400)"
            );
            let error = snapshot_engine_error_for_test().expect("typed NMEA writer refusal");
            assert_eq!(error.0.family, SidereonEngineErrorFamily::Nmea);
            let payload: serde_json::Value = serde_json::from_str(&error.1).expect("error JSON");
            assert_eq!(payload["family"], "nmea");
            assert_eq!(payload["operation"], "sidereon_nmea_write_gga");
            assert_eq!(payload["error"]["kind"], "invalid_input");
            assert_eq!(payload["error"]["fields"]["field"], "time");

            options = valid_gga_options();
            assert_eq!(
                sidereon_nmea_write_gga(
                    &options,
                    output.as_mut_ptr(),
                    output.len(),
                    &mut written,
                    &mut required,
                ),
                SidereonStatus::Ok
            );
            assert!(snapshot_engine_error_for_test().is_none());

            options.utc_seconds_of_day = f64::NAN;
            assert_eq!(
                sidereon_nmea_write_gga(
                    &options,
                    output.as_mut_ptr(),
                    output.len(),
                    &mut written,
                    &mut required,
                ),
                SidereonStatus::InvalidArgument
            );
            assert!(snapshot_engine_error_for_test().is_some());
            assert_eq!(
                sidereon_nmea_write_gga(
                    ptr::null(),
                    output.as_mut_ptr(),
                    output.len(),
                    &mut written,
                    &mut required,
                ),
                SidereonStatus::NullPointer
            );
            assert_eq!(written, 0);
            assert_eq!(required, 0);
            assert!(snapshot_engine_error_for_test().is_none());
        }
    }
}

use sidereon_core::nmea::{Gst, NmeaMessage, NmeaMessageBody, NmeaParseOptions, NmeaTime, Vtg};

/// Strictness options for the extended NMEA parser. Set either flag to 1
/// to enable it. NULL options allow proprietary messages and missing checksums.
#[repr(C)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub struct SidereonNmeaParseOptionsV1 {
    pub allow_proprietary: u8,
    pub require_checksum: u8,
}

pub(crate) struct NmeaOutput {
    data: *mut u8,
    len: usize,
    written: *mut usize,
    required: *mut usize,
}

impl NmeaOutput {
    pub(crate) fn new(
        data: *mut u8,
        len: usize,
        written: *mut usize,
        required: *mut usize,
    ) -> Self {
        Self {
            data,
            len,
            written,
            required,
        }
    }
}

pub(crate) unsafe fn nmea_copy_result(
    op: &str,
    out: NmeaOutput,
    evaluate: impl FnOnce() -> Result<String, SidereonStatus>,
) -> SidereonStatus {
    engine_error_operation_boundary(op, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(op, out.written, out.required));
        let text = c_try!(evaluate());
        c_try!(copy_prefix_to_c(
            op,
            "out",
            text.as_bytes(),
            out.data,
            out.len,
            out.written,
            out.required
        ));
        SidereonStatus::Ok
    })
}

unsafe fn nmea_message_from_c(
    op: &str,
    line: *const u8,
    line_len: usize,
    options: *const SidereonNmeaParseOptionsV1,
) -> Result<sidereon_core::nmea::Parsed<NmeaMessage>, SidereonStatus> {
    let line = str::from_utf8(require_slice(line, line_len, op, "line")?).map_err(|_| {
        set_last_error(format!("{op}: line must be UTF-8"));
        SidereonStatus::InvalidToken
    })?;
    let mut core = NmeaParseOptions::default();
    if let Some(options) = options.as_ref() {
        if options.allow_proprietary > 1 || options.require_checksum > 1 {
            set_last_error(format!("{op}: invalid parser flag"));
            return Err(SidereonStatus::InvalidArgument);
        }
        core = core
            .with_proprietary(options.allow_proprietary == 1)
            .with_require_checksum(options.require_checksum == 1);
    }
    sidereon_core::nmea::parse_message_with_options(line, core)
        .map_err(|e| nmea_write_error(op, &e))
}

fn nmea_message_body_value(body: &NmeaMessageBody) -> Value {
    match body {
        NmeaMessageBody::Gga(value) => nmea_gga_value(value),
        NmeaMessageBody::Rmc(value) => nmea_rmc_value(value),
        NmeaMessageBody::Gsa(value) => nmea_gsa_value(value),
        NmeaMessageBody::Gsv(value) => nmea_gsv_value(value),
        NmeaMessageBody::Gst(value) => nmea_gst_value(value),
        NmeaMessageBody::Vtg(value) => nmea_vtg_value(value),
        NmeaMessageBody::Gll(value) => nmea_gll_value(value),
        NmeaMessageBody::Zda(value) => nmea_zda_value(value),
        NmeaMessageBody::Gns(value) => json!({
            "kind": "gns",
            "time": value.time.map(nmea_time_value),
            "latitude": value.latitude.map(nmea_coordinate_value),
            "longitude": value.longitude.map(nmea_coordinate_value),
            "mode_indicator": value.mode_indicator.iter().map(|mode| mode.as_char()).collect::<String>(),
            "satellites_used": value.satellites_used,
            "hdop": value.hdop,
            "altitude_msl_m": value.altitude_msl_m,
            "geoid_separation_m": value.geoid_separation_m,
            "differential_age_s": value.differential_age_s,
            "differential_station_id": value.differential_station_id,
            "navigational_status": value.navigational_status,
        }),
        NmeaMessageBody::Hdt(value) => {
            json!({"kind": "hdt", "heading_true_deg": value.heading_true_deg})
        }
        NmeaMessageBody::Ths(value) => json!({
            "kind": "ths",
            "heading_true_deg": value.heading_true_deg,
            "mode": value.mode.map(|v| v.as_char()),
        }),
        NmeaMessageBody::Rot(value) => json!({
            "kind": "rot",
            "rate_of_turn_deg_min": value.rate_of_turn_deg_min,
            "status": value.status.map(nmea_status_value),
        }),
        NmeaMessageBody::Proprietary(value) => json!({
            "kind": "proprietary",
            "address": value.talker,
            "fields": value.fields,
        }),
        _ => json!({"kind": "unknown"}),
    }
}

/// Parse one NMEA message to a JSON record with body, talker, checksum state,
/// and diagnostics. Includes GNS, HDT, THS, ROT and proprietary payloads.
/// The output is UTF-8 bytes without a NUL.
#[no_mangle]
pub unsafe extern "C" fn sidereon_nmea_parse_message(
    line: *const u8,
    line_len: usize,
    options: *const SidereonNmeaParseOptionsV1,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_nmea_parse_message";
    clear_outputs!([out_written, out_required; out => len], [line => line_len, options]);
    nmea_copy_result(
        OP,
        NmeaOutput {
            data: out,
            len,
            written: out_written,
            required: out_required,
        },
        || {
            let parsed = nmea_message_from_c(OP, line, line_len, options)?;
            let message = parsed.value;
            Ok(json!({
            "talker": message.talker.map(nmea_talker_value),
            "body": nmea_message_body_value(&message.body),
            "checksum_present": message.checksum.is_present(),
            "checksum_byte": message.checksum.checksum_byte(),
            "warnings": parsed.diagnostics.warnings.iter().map(nmea_warning_value).collect::<Vec<_>>(),
            "skips": parsed.diagnostics.skips.iter().map(nmea_skip_value).collect::<Vec<_>>(),
        }).to_string())
        },
    )
}

/// Parse and serialize GNS, HDT, THS, ROT, VTG, GST, GGA, or a proprietary
/// message. Proprietary payload fields and checksum presence are retained.
#[no_mangle]
pub unsafe extern "C" fn sidereon_nmea_rewrite_message(
    line: *const u8,
    line_len: usize,
    options: *const SidereonNmeaParseOptionsV1,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_nmea_rewrite_message";
    clear_outputs!([out_written, out_required; out => len], [line => line_len, options]);
    nmea_copy_result(
        OP,
        NmeaOutput {
            data: out,
            len,
            written: out_written,
            required: out_required,
        },
        || {
            use sidereon_core::nmea;
            let message = nmea_message_from_c(OP, line, line_len, options)?.value;
            let text = match (message.talker, message.body) {
                (Some(talker), NmeaMessageBody::Gga(value)) => nmea::write_gga(talker, &value),
                (Some(talker), NmeaMessageBody::Gns(value)) => nmea::write_gns(talker, &value),
                (Some(talker), NmeaMessageBody::Hdt(value)) => nmea::write_hdt(talker, &value),
                (Some(talker), NmeaMessageBody::Ths(value)) => nmea::write_ths(talker, &value),
                (Some(talker), NmeaMessageBody::Rot(value)) => nmea::write_rot(talker, &value),
                (Some(talker), NmeaMessageBody::Vtg(value)) => nmea::write_vtg(talker, &value),
                (Some(talker), NmeaMessageBody::Gst(value)) => nmea::write_gst(talker, &value),
                (_, NmeaMessageBody::Proprietary(value)) => nmea::write_proprietary(&value),
                _ => {
                    set_last_error(format!("{OP}: message has no writer"));
                    return Err(SidereonStatus::InvalidArgument);
                }
            };
            text.map_err(|e| nmea_write_error(OP, &e))
        },
    )
}

/// Bits 0 through 3 of present select the four numeric fields in declaration
/// order. FAA mode is an ASCII character or zero for absent.
#[repr(C)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub struct SidereonNmeaVtgOptionsV1 {
    pub talker: [c_char; NMEA_TALKER_C_BYTES],
    pub present: u8,
    pub faa_mode: u8,
    pub course_true_deg: f64,
    pub course_magnetic_deg: f64,
    pub speed_kn: f64,
    pub speed_kmh: f64,
}

/// Bits 0 through 6 of present select the numeric fields in declaration order.
/// Time is an optional HHMMSS[.fraction] C string.
#[repr(C)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub struct SidereonNmeaGstOptionsV1 {
    pub talker: [c_char; NMEA_TALKER_C_BYTES],
    pub present: u8,
    pub time: *const c_char,
    pub rms_range_residual_m: f64,
    pub semi_major_error_m: f64,
    pub semi_minor_error_m: f64,
    pub orientation_deg: f64,
    pub latitude_sigma_m: f64,
    pub longitude_sigma_m: f64,
    pub altitude_sigma_m: f64,
}

fn nmea_present(present: u8, bit: u32, value: f64) -> Option<f64> {
    (present & (1 << bit) != 0).then_some(value)
}

/// Write a checksummed VTG sentence using the variable-length output contract.
#[no_mangle]
pub unsafe extern "C" fn sidereon_nmea_write_vtg(
    options: *const SidereonNmeaVtgOptionsV1,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_nmea_write_vtg";
    clear_outputs!([out_written, out_required; out => len], [options]);
    nmea_copy_result(
        OP,
        NmeaOutput {
            data: out,
            len,
            written: out_written,
            required: out_required,
        },
        || {
            let v = require_ref(options, OP, "options")?;
            if v.present & !0x0f != 0 {
                return Err(extra_invalid_arg(
                    OP,
                    "unrecognized present bits in VTG options",
                ));
            }
            let talker = nmea_talker_from_c(OP, &v.talker)?;
            let value = Vtg {
                course_true_deg: nmea_present(v.present, 0, v.course_true_deg),
                course_magnetic_deg: nmea_present(v.present, 1, v.course_magnetic_deg),
                speed_kn: nmea_present(v.present, 2, v.speed_kn),
                speed_kmh: nmea_present(v.present, 3, v.speed_kmh),
                faa_mode: (v.faa_mode != 0).then_some(char::from(v.faa_mode)),
            };
            sidereon_core::nmea::write_vtg(talker, &value).map_err(|e| nmea_write_error(OP, &e))
        },
    )
}

/// Write a checksummed GST sentence using the variable-length output contract.
#[no_mangle]
pub unsafe extern "C" fn sidereon_nmea_write_gst(
    options: *const SidereonNmeaGstOptionsV1,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_nmea_write_gst";
    clear_outputs!([out_written, out_required; out => len], [options]);
    nmea_copy_result(
        OP,
        NmeaOutput {
            data: out,
            len,
            written: out_written,
            required: out_required,
        },
        || {
            let v = require_ref(options, OP, "options")?;
            if v.present & !0x7f != 0 {
                return Err(extra_invalid_arg(
                    OP,
                    "unrecognized present bits in GST options",
                ));
            }
            let talker = nmea_talker_from_c(OP, &v.talker)?;
            let time = if v.time.is_null() {
                None
            } else {
                let parsed = CStr::from_ptr(v.time)
                    .to_str()
                    .ok()
                    .and_then(|v| NmeaTime::parse(v).ok());
                if parsed.is_none() {
                    set_last_error(format!("{OP}: invalid time"));
                    return Err(SidereonStatus::InvalidArgument);
                }
                parsed
            };
            let value = Gst {
                time,
                rms_range_residual_m: nmea_present(v.present, 0, v.rms_range_residual_m),
                semi_major_error_m: nmea_present(v.present, 1, v.semi_major_error_m),
                semi_minor_error_m: nmea_present(v.present, 2, v.semi_minor_error_m),
                orientation_deg: nmea_present(v.present, 3, v.orientation_deg),
                latitude_sigma_m: nmea_present(v.present, 4, v.latitude_sigma_m),
                longitude_sigma_m: nmea_present(v.present, 5, v.longitude_sigma_m),
                altitude_sigma_m: nmea_present(v.present, 6, v.altitude_sigma_m),
            };
            sidereon_core::nmea::write_gst(talker, &value).map_err(|e| nmea_write_error(OP, &e))
        },
    )
}

#[test]
fn extended_nmea_rewrite_preserves_proprietary_fields() {
    let input = b"$PUBX,00,,123";
    let expected = sidereon_core::nmea::parse_message(str::from_utf8(input).unwrap()).unwrap();
    let NmeaMessageBody::Proprietary(message) = expected.value.body else {
        panic!("expected a proprietary message");
    };
    let expected = sidereon_core::nmea::write_proprietary(&message).unwrap();
    let mut out = [0; 128];
    let (mut written, mut required) = (0, 0);
    assert_eq!(
        unsafe {
            sidereon_nmea_rewrite_message(
                input.as_ptr(),
                input.len(),
                ptr::null(),
                out.as_mut_ptr(),
                out.len(),
                &mut written,
                &mut required,
            )
        },
        SidereonStatus::Ok
    );
    assert_eq!(written, required);
    assert_eq!(&out[..written], expected.as_bytes());
}

#[test]
fn nmea_vtg_and_gst_reject_unrecognized_present_bits() {
    let mut out = [0u8; 128];
    let (mut written, mut required) = (9, 9);
    let mut vtg = SidereonNmeaVtgOptionsV1 {
        talker: [b'G' as c_char, b'P' as c_char, 0],
        present: 0x10,
        faa_mode: b'A',
        course_true_deg: 54.7,
        course_magnetic_deg: 34.4,
        speed_kn: 5.5,
        speed_kmh: 10.2,
    };
    unsafe {
        assert_eq!(
            sidereon_nmea_write_vtg(
                &vtg,
                out.as_mut_ptr(),
                out.len(),
                &mut written,
                &mut required
            ),
            SidereonStatus::InvalidArgument
        );
        assert_eq!((written, required), (0, 0));
        vtg.present = 0x0f;
        assert_eq!(
            sidereon_nmea_write_vtg(
                &vtg,
                out.as_mut_ptr(),
                out.len(),
                &mut written,
                &mut required
            ),
            SidereonStatus::Ok
        );
        assert!(written > 0);
    }

    let mut gst = SidereonNmeaGstOptionsV1 {
        talker: [b'G' as c_char, b'N' as c_char, 0],
        present: 0x80,
        time: ptr::null(),
        rms_range_residual_m: 1.5,
        semi_major_error_m: 2.0,
        semi_minor_error_m: 1.0,
        orientation_deg: 45.0,
        latitude_sigma_m: 0.8,
        longitude_sigma_m: 0.9,
        altitude_sigma_m: 1.4,
    };
    unsafe {
        assert_eq!(
            sidereon_nmea_write_gst(
                &gst,
                out.as_mut_ptr(),
                out.len(),
                &mut written,
                &mut required
            ),
            SidereonStatus::InvalidArgument
        );
        assert_eq!((written, required), (0, 0));
        gst.present = 0x7f;
        assert_eq!(
            sidereon_nmea_write_gst(
                &gst,
                out.as_mut_ptr(),
                out.len(),
                &mut written,
                &mut required
            ),
            SidereonStatus::Ok
        );
        assert!(written > 0);
    }
}

#[test]
fn nmea_extended_parse_rewrite_and_vtg_gst_writers_match_engine() {
    use sidereon_core::nmea;
    let sentences = [
        "$GNGNS,122310.2,3722.425671,N,12258.856215,W,DAAA,14,0.9,1005.543,6.5,5.2,23,V*23",
        "$HEHDT,274.07,T*19",
        "$HETHS,274.07,A*1B",
        "$HEROT,35.6,A*1B",
        "$PUBX,00,,123",
    ];
    let mut out = [0u8; 2048];
    let (mut written, mut required) = (0, 0);
    unsafe {
        for sentence in sentences {
            let parsed_core = nmea::parse_message(sentence).unwrap();
            assert_eq!(
                sidereon_nmea_parse_message(
                    sentence.as_ptr(),
                    sentence.len(),
                    ptr::null(),
                    out.as_mut_ptr(),
                    out.len(),
                    &mut written,
                    &mut required
                ),
                SidereonStatus::Ok
            );
            let json_val: serde_json::Value =
                serde_json::from_slice(&out[..written]).expect("valid NMEA JSON");
            assert_eq!(
                json_val["checksum_present"],
                parsed_core.value.checksum.is_present()
            );
            match &parsed_core.value.body {
                NmeaMessageBody::Gns(g) => {
                    assert_eq!(json_val["body"]["kind"], "gns");
                    assert_eq!(
                        json_val["body"]["satellites_used"],
                        g.satellites_used.unwrap()
                    );
                    assert_eq!(json_val["body"]["mode_indicator"], "DAAA");
                }
                NmeaMessageBody::Hdt(h) => {
                    assert_eq!(json_val["body"]["kind"], "hdt");
                    assert_eq!(
                        json_val["body"]["heading_true_deg"]
                            .as_f64()
                            .unwrap()
                            .to_bits(),
                        h.heading_true_deg.unwrap().to_bits()
                    );
                }
                NmeaMessageBody::Ths(_t) => {
                    assert_eq!(json_val["body"]["kind"], "ths");
                    assert_eq!(json_val["body"]["mode"], "A");
                }
                NmeaMessageBody::Rot(r) => {
                    assert_eq!(json_val["body"]["kind"], "rot");
                    assert_eq!(
                        json_val["body"]["rate_of_turn_deg_min"]
                            .as_f64()
                            .unwrap()
                            .to_bits(),
                        r.rate_of_turn_deg_min.unwrap().to_bits()
                    );
                }
                NmeaMessageBody::Proprietary(p) => {
                    assert_eq!(json_val["body"]["kind"], "proprietary");
                    assert_eq!(json_val["body"]["address"], p.talker);
                }
                _ => panic!("unexpected sentence body"),
            }

            // Rewrite matches engine writer byte for byte.
            assert_eq!(
                sidereon_nmea_rewrite_message(
                    sentence.as_ptr(),
                    sentence.len(),
                    ptr::null(),
                    out.as_mut_ptr(),
                    out.len(),
                    &mut written,
                    &mut required
                ),
                SidereonStatus::Ok
            );
            let exp_text = match (parsed_core.value.talker, &parsed_core.value.body) {
                (Some(t), NmeaMessageBody::Gns(v)) => nmea::write_gns(t, v).unwrap(),
                (Some(t), NmeaMessageBody::Hdt(v)) => nmea::write_hdt(t, v).unwrap(),
                (Some(t), NmeaMessageBody::Ths(v)) => nmea::write_ths(t, v).unwrap(),
                (Some(t), NmeaMessageBody::Rot(v)) => nmea::write_rot(t, v).unwrap(),
                (_, NmeaMessageBody::Proprietary(v)) => nmea::write_proprietary(v).unwrap(),
                _ => unreachable!(),
            };
            assert_eq!(&out[..written], exp_text.as_bytes());
        }

        // Strict options refuse proprietary and missing checksums.
        let strict = SidereonNmeaParseOptionsV1 {
            allow_proprietary: 0,
            require_checksum: 1,
        };
        let prop = b"$PUBX,00,,123";
        assert_eq!(
            sidereon_nmea_parse_message(
                prop.as_ptr(),
                prop.len(),
                &strict,
                out.as_mut_ptr(),
                out.len(),
                &mut written,
                &mut required
            ),
            SidereonStatus::InvalidArgument
        );

        // VTG writer matches engine byte for byte.
        let vtg_opts = SidereonNmeaVtgOptionsV1 {
            talker: [b'G' as c_char, b'P' as c_char, 0],
            present: 0b1101,
            faa_mode: b'A',
            course_true_deg: 54.7,
            course_magnetic_deg: f64::NAN, // inactive bit 1 -> not read
            speed_kn: 5.5,
            speed_kmh: 10.2,
        };
        assert_eq!(
            sidereon_nmea_write_vtg(
                &vtg_opts,
                out.as_mut_ptr(),
                out.len(),
                &mut written,
                &mut required
            ),
            SidereonStatus::Ok
        );
        let exp_vtg = nmea::write_vtg(
            nmea_talker_from_c("test", &vtg_opts.talker).unwrap(),
            &Vtg {
                course_true_deg: Some(54.7),
                course_magnetic_deg: None,
                speed_kn: Some(5.5),
                speed_kmh: Some(10.2),
                faa_mode: Some('A'),
            },
        )
        .unwrap();
        assert_eq!(&out[..written], exp_vtg.as_bytes());

        // GST writer with time string matches engine byte for byte.
        let gst_opts = SidereonNmeaGstOptionsV1 {
            talker: [b'G' as c_char, b'N' as c_char, 0],
            present: 0x7f,
            time: c"172814.00".as_ptr(),
            rms_range_residual_m: 0.006,
            semi_major_error_m: 0.023,
            semi_minor_error_m: 0.020,
            orientation_deg: 273.6,
            latitude_sigma_m: 0.023,
            longitude_sigma_m: 0.020,
            altitude_sigma_m: 0.031,
        };
        assert_eq!(
            sidereon_nmea_write_gst(
                &gst_opts,
                out.as_mut_ptr(),
                out.len(),
                &mut written,
                &mut required
            ),
            SidereonStatus::Ok
        );
        let exp_gst = nmea::write_gst(
            nmea_talker_from_c("test", &gst_opts.talker).unwrap(),
            &Gst {
                time: Some(NmeaTime::parse("172814.00").unwrap()),
                rms_range_residual_m: Some(0.006),
                semi_major_error_m: Some(0.023),
                semi_minor_error_m: Some(0.020),
                orientation_deg: Some(273.6),
                latitude_sigma_m: Some(0.023),
                longitude_sigma_m: Some(0.020),
                altitude_sigma_m: Some(0.031),
            },
        )
        .unwrap();
        assert_eq!(&out[..written], exp_gst.as_bytes());
    }
}
