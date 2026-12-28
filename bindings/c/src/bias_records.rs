//! What a bias product states besides its records: the header, the clock reference
//! observables, the source lines and why a line was left out; the biases of receivers
//! and the code bias of an ionosphere-free pair against the clock reference.

use super::*;
use crate::bias::{
    bias_epoch_to_c, bias_epoch_to_instant, clear_last_bias_error, code_dcb_options_from_c,
    empty_bias_epoch, record_bias_error, BiasLookupOut,
};
use crate::broadcast_records::item_at;
use crate::geometry_source::write_list;
use sidereon_core::bias::{
    BiasInfoRow, BiasLineRole, BiasLineTerminator, BiasSinexHeader, BiasSlopeReference,
    BiasSourceLine, SkipReason,
};

/// The observables that the satellite clocks of a bias product refer to, for one system.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonBiasClockReference {
    /// SidereonGnssSystem value.
    pub system: u32,
    /// First observable code, such as "C1W"; empty where the product leaves it blank.
    pub obs1: [c_char; BIAS_OBS_C_BYTES],
    /// Second observable code; empty where the product leaves it blank.
    pub obs2: [c_char; BIAS_OBS_C_BYTES],
}

/// The epoch that a value with a slope refers to.
#[repr(u32)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonBiasSlopeReferenceKind {
    /// The middle between `start` and `end`.
    Midpoint = 0,
    /// The start; the product states no end.
    Start = 1,
    /// The end; the product states no start.
    End = 2,
    /// The product states neither, so a slope has no reference epoch.
    Undefined = 3,
}

/// The reference epoch of a bias value and its slope. An epoch that `kind` does not name
/// is zero.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonBiasSlopeReference {
    /// SidereonBiasSlopeReferenceKind value.
    pub kind: u32,
    /// Start of the interval, for MIDPOINT and START.
    pub start: SidereonBiasEpoch,
    /// End of the interval, for MIDPOINT and END.
    pub end: SidereonBiasEpoch,
}

/// The code bias of an ionosphere-free pair against the clock reference pair. Fill it
/// with zeros, then set the fields.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonBiasCodeModelQuery {
    /// Satellite token, such as "G05".
    pub sat_id: *const c_char,
    /// First observable of the pair used, such as "C1C".
    pub obs1: *const c_char,
    /// Second observable of the pair used.
    pub obs2: *const c_char,
    /// Carrier frequency of `obs1` in hertz.
    pub f1_hz: f64,
    /// Carrier frequency of `obs2` in hertz.
    pub f2_hz: f64,
    /// First observable of the clock reference
    /// (sidereon_bias_set_clock_reference).
    pub reference_obs1: *const c_char,
    /// Second observable of the clock reference.
    pub reference_obs2: *const c_char,
    /// Whether `glonass_channel` is read. A channel for a satellite of another system is
    /// refused.
    pub has_glonass_channel: bool,
    /// Frequency channel of a GLONASS satellite.
    pub glonass_channel: i8,
    /// Epoch of the bias.
    pub epoch: SidereonBiasEpoch,
    /// Whether `time_scale` is read. Without it `epoch` is on the scale of the product.
    pub has_time_scale: bool,
    /// Time scale of `epoch` as SidereonTimeScale.
    pub time_scale: u32,
}

/// A receiver bias. Fill it with zeros, then set the fields.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonReceiverBiasQuery {
    /// Station as the product names it. A bare four-character code also finds the longer
    /// names that carry it, and the reverse.
    pub station: *const c_char,
    /// SidereonGnssSystem value of the signals.
    pub system: u32,
    /// Satellite token for a bias of this satellite and receiver together, NULL for the
    /// bias of the receiver alone. Its system has to be `system`.
    pub sat_id: *const c_char,
    /// Epoch of the bias.
    pub epoch: SidereonBiasEpoch,
    /// Whether `time_scale` is read. Without it `epoch` is on the scale of the product.
    pub has_time_scale: bool,
    /// Time scale of `epoch` as SidereonTimeScale.
    pub time_scale: u32,
}

/// Texts of the header of a bias product.
#[repr(u32)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonBiasHeaderText {
    /// Format version of the Bias-SINEX header line.
    Version = 0,
    /// Agency that made the file.
    FileAgency = 1,
    /// Creation time as the header line writes it.
    CreationTime = 2,
    /// Agency that provides the data.
    DataAgency = 3,
    /// Start of the solution as the header line writes it.
    Start = 4,
    /// End of the solution as the header line writes it.
    End = 5,
    /// Bias mode, "A" or "R".
    Mode = 6,
    /// Number of estimates as the header line writes it.
    EstimateCount = 7,
    /// Value of the first TIME_SYSTEM row of the description.
    TimeSystem = 8,
}

/// The header of a bias product. sidereon_bias_set_header_text copies the texts and
/// sidereon_bias_set_header_row reads the rows.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonBiasHeaderInfo {
    /// Whether the set has a Bias-SINEX header line, read or given by
    /// sidereon_bias_set_set_sinex_header.
    pub has_sinex_header: bool,
    /// Bit (1 << part) for each SidereonBiasHeaderText that is stated.
    pub stated_texts: u32,
    /// Whether the creation time of the header line is an epoch.
    pub has_creation_epoch: bool,
    /// Creation time of the header line.
    pub creation_epoch: SidereonBiasEpoch,
    /// Whether the header line states its number of estimates as a number.
    pub has_estimate_count: bool,
    /// Number of estimates that the header line states.
    pub estimate_count: u64,
    /// Number of FILE/REFERENCE rows.
    pub file_reference_count: usize,
    /// Number of BIAS/DESCRIPTION rows.
    pub description_count: usize,
    /// Whether the set has CODE DCB metadata (sidereon_bias_set_dcb_meta).
    pub has_dcb_meta: bool,
}

/// Block of a header row.
#[repr(u32)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonBiasHeaderBlock {
    /// FILE/REFERENCE.
    FileReference = 0,
    /// BIAS/DESCRIPTION.
    Description = 1,
}

/// One FILE/REFERENCE or BIAS/DESCRIPTION row.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonBiasHeaderRow {
    /// Bytes of the keyword.
    pub keyword_len: usize,
    /// Bytes of the value.
    pub value_len: usize,
    /// Line of the file, from 1.
    pub line: usize,
}

/// CODE DCB metadata of a bias set.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonBiasDcbMeta {
    /// First code of the pair, such as "P1".
    pub obs1: [c_char; BIAS_OBS_C_BYTES],
    /// Second code of the pair.
    pub obs2: [c_char; BIAS_OBS_C_BYTES],
    /// Calendar year of the product.
    pub year: i32,
    /// Month of the product, 1 to 12.
    pub month: u8,
    /// SidereonTimeScale value.
    pub time_scale: u32,
    /// Whether `receiver_system` is stated.
    pub has_receiver_system: bool,
    /// SidereonGnssSystem value of the receiver rows that name no system.
    pub receiver_system: u32,
}

/// Header line for a bias set that was not read from Bias-SINEX. Fill it with zeros, then
/// set the fields.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonBiasSinexHeader {
    /// Agency that makes the file, three characters.
    pub file_agency: *const c_char,
    /// Creation time.
    pub creation_epoch: SidereonBiasEpoch,
    /// Agency that provides the data, three characters.
    pub data_agency: *const c_char,
    /// Whether `start` is read. Without it the start is written as undefined.
    pub has_start: bool,
    /// Start of the solution.
    pub start: SidereonBiasEpoch,
    /// Whether `end` is read. Without it the end is written as undefined.
    pub has_end: bool,
    /// End of the solution.
    pub end: SidereonBiasEpoch,
}

/// What a source line is to the reader.
#[repr(u32)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonBiasLineRole {
    /// The %=BIA line.
    Header = 0,
    /// The %=ENDBIA line.
    Footer = 1,
    /// A comment.
    Comment = 2,
    /// Only blanks.
    Blank = 3,
    /// Start of a block.
    BlockStart = 4,
    /// End of a block.
    BlockEnd = 5,
    /// A FILE/REFERENCE row; `index` is its row.
    FileReference = 6,
    /// A BIAS/DESCRIPTION row; `index` is its row.
    Description = 7,
    /// A record; `index` is its record.
    Record = 8,
    /// A data row that was not read as a record; `index` counts the skipped lines
    /// (sidereon_bias_set_skipped_line).
    Skipped = 9,
    /// A row of a block that is kept without being read.
    BlockBody = 10,
    /// A line outside every block or after the footer.
    Outside = 11,
    /// A title, heading or prose line of a CODE DCB file.
    Text = 12,
}

/// How a source line ended.
#[repr(u32)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonBiasLineTerminator {
    /// A line feed.
    Lf = 0,
    /// A carriage return and a line feed.
    CrLf = 1,
    /// The end of the input.
    None = 2,
}

/// One line of the input. sidereon_bias_set_source_line_bytes copies its bytes.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonBiasSourceLine {
    /// Line of the file, from 1.
    pub number: usize,
    /// SidereonBiasLineRole value.
    pub role: u32,
    /// Whether `index` is stated.
    pub has_index: bool,
    /// Row, record or skipped line, by `role`.
    pub index: usize,
    /// SidereonBiasLineTerminator value.
    pub terminator: u32,
    /// Whether the line is UTF-8 text.
    pub is_utf8: bool,
    /// Bytes of the line without its terminator.
    pub byte_len: usize,
}

/// Why a reader left out a record.
#[repr(u32)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonRecordSkipReason {
    /// The satellite has no representation.
    UnrepresentableSatellite = 0,
    /// The record type is not read; the detail names it.
    UnsupportedRecordType = 1,
    /// A field does not read; the detail names the field and the problem.
    MalformedField = 2,
    /// The epoch has no representation.
    OutOfRangeEpoch = 3,
    /// The record ends before its last field.
    Truncated = 4,
    /// The unit is not read; the detail names it.
    UnsupportedUnit = 5,
    /// The block is not read; the detail names it.
    UnknownBlock = 6,
    /// The parts of the record disagree; the detail names how.
    InconsistentRecord = 7,
    /// The reader stated no reason for the line.
    NotStated = 999,
}

/// A data line that was not read as a record.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonBiasSkippedLine {
    /// Index of the line for sidereon_bias_set_source_line_bytes.
    pub source_line: usize,
    /// Line of the file, from 1.
    pub number: usize,
    /// SidereonRecordSkipReason value.
    pub reason: u32,
    /// Bytes of the detail that sidereon_bias_set_skipped_line_detail copies.
    pub detail_len: usize,
}

/// Number of source lines by what the reader made of them. The counts below `lines` add
/// up to it.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonBiasLineCounts {
    /// All lines.
    pub lines: usize,
    /// Header and footer lines.
    pub header_footer: usize,
    /// Comments.
    pub comments: usize,
    /// Blank lines.
    pub blank: usize,
    /// Starts and ends of blocks.
    pub block_delimiters: usize,
    /// FILE/REFERENCE and BIAS/DESCRIPTION rows.
    pub info_rows: usize,
    /// Records.
    pub records: usize,
    /// Data rows that were not read as records.
    pub skipped: usize,
    /// Rows of blocks that are kept without being read.
    pub block_body: usize,
    /// Lines outside every block and prose lines.
    pub other: usize,
}

/// Copy the observables that the satellite clocks refer to, one entry for each system
/// that the product declares without a contradiction, in the order of
/// SidereonGnssSystem. A CODE DCB set has none.
///
/// Safety: `set` is a live handle; `out` points to `len` entries or is NULL when `len` is
/// 0; `out_written` and `out_required` point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_bias_set_clock_reference(
    set: *const SidereonBiasSet,
    out: *mut SidereonBiasClockReference,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_bias_set_clock_reference";
    clear_outputs!([out_written, out_required; out => len], [set]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        clear_last_bias_error();
        c_try!(init_copy_counts(OP, out_written, out_required));
        let set = c_try!(require_ref(set, OP, "set"));
        let mut rows: Vec<_> = set
            .inner
            .clock_reference()
            .per_system
            .iter()
            .map(|(&system, (obs1, obs2))| SidereonBiasClockReference {
                system: gnss_system_to_c(system) as u32,
                obs1: fixed_c_chars(obs1),
                obs2: fixed_c_chars(obs2),
            })
            .collect();
        rows.sort_by_key(|row| row.system);
        write_list(OP, &rows, out, len, out_written, out_required)
    })
}

/// Coefficients of the ionosphere-free combination of two carriers: `alpha` for the first
/// and `beta` for the second, with a sum of one. Frequencies that are not positive or
/// that are equal are refused with SIDEREON_STATUS_INVALID_ARGUMENT.
///
/// Safety: `out_alpha` and `out_beta` point to doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_bias_ionosphere_free_coefficients(
    f1_hz: f64,
    f2_hz: f64,
    out_alpha: *mut f64,
    out_beta: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_bias_ionosphere_free_coefficients";
    clear_outputs!([out_alpha, out_beta], []);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out_alpha = c_try!(require_out(out_alpha, OP, "out_alpha"));
        let out_beta = c_try!(require_out(out_beta, OP, "out_beta"));
        let (alpha, beta) = c_try!(ionosphere_free_pair(OP, f1_hz, f2_hz));
        *out_alpha = alpha;
        *out_beta = beta;
        SidereonStatus::Ok
    })
}

fn ionosphere_free_pair(
    fn_name: &str,
    f1_hz: f64,
    f2_hz: f64,
) -> Result<(f64, f64), SidereonStatus> {
    sidereon_core::bias::ionosphere_free_coefficients(f1_hz, f2_hz).ok_or_else(|| {
        extra_invalid_arg(
            fn_name,
            "f1_hz and f2_hz must be positive frequencies that differ",
        )
    })
}

/// Code bias in metres of the ionosphere-free combination of `query->obs1` and
/// `query->obs2` relative to that of the clock reference pair. A pair that is the
/// reference has zero. Where the product has absolute biases for all four observables they
/// are used, and otherwise its differential biases.
///
/// The outcome and the record indices are written as by
/// sidereon_bias_set_code_osb_seconds.
///
/// Safety: `set` is a live handle; `query` points to a SidereonBiasCodeModelQuery with
/// live strings; `out_lookup` points to a SidereonBiasLookup; `out_records` and
/// `out_overridden` are NULL with a zero length or point to that many size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_bias_set_code_bias_model_m(
    set: *const SidereonBiasSet,
    query: *const SidereonBiasCodeModelQuery,
    out_lookup: *mut SidereonBiasLookup,
    out_records: *mut usize,
    records_len: usize,
    out_overridden: *mut usize,
    overridden_len: usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_bias_set_code_bias_model_m";
    let cleared = clear_outputs!(
        [out_lookup; out_records => records_len, out_overridden => overridden_len],
        [set, query]
    );
    mark_refused(cleared, out_lookup, |out| {
        out.status = SidereonBiasLookupStatus::Unknown
    });
    ffi_boundary(OP, SidereonStatus::Panic, || {
        clear_last_bias_error();
        let out = c_try!(BiasLookupOut::new(
            OP,
            out_lookup,
            out_records,
            records_len,
            out_overridden,
            overridden_len
        ));
        refuse_until_written(out_lookup);
        let set = c_try!(require_ref(set, OP, "set"));
        let query = c_try!(require_ref(query, OP, "query"));
        let sat = c_try!(parse_satellite_token(OP, query.sat_id));
        let obs1 = c_try!(observable(OP, "query->obs1", query.obs1));
        let obs2 = c_try!(observable(OP, "query->obs2", query.obs2));
        let reference1 = c_try!(observable(
            OP,
            "query->reference_obs1",
            query.reference_obs1
        ));
        let reference2 = c_try!(observable(
            OP,
            "query->reference_obs2",
            query.reference_obs2
        ));
        c_try!(ionosphere_free_pair(OP, query.f1_hz, query.f2_hz));
        if query.has_glonass_channel && sat.system != GnssSystem::Glonass {
            return extra_invalid_arg(
                OP,
                format!("query->glonass_channel is stated for {sat}, not a GLONASS satellite"),
            );
        }
        let scale = query.has_time_scale.then_some(query.time_scale);
        let Some(epoch) = c_try!(bias_epoch_to_instant(OP, &set.inner, query.epoch, scale)) else {
            out.write_no_product_scale();
            return SidereonStatus::Ok;
        };
        c_try!(out.write(&set.inner.code_bias_model_m(
            sat,
            (&obs1, &obs2),
            (query.f1_hz, query.f2_hz),
            query.has_glonass_channel.then_some(query.glonass_channel),
            (&reference1, &reference2),
            epoch,
        )));
        SidereonStatus::Ok
    })
}

unsafe fn observable(
    fn_name: &str,
    field: &str,
    text: *const c_char,
) -> Result<String, SidereonStatus> {
    parse_bounded_c_string(fn_name, field, text, MAX_BIAS_OBS_BYTES)
}

/// `BiasLookupOut::new` leaves ABSENT, which is an answer; a refused call has none.
unsafe fn refuse_until_written(out_lookup: *mut SidereonBiasLookup) {
    if let Some(out) = out_lookup.as_mut() {
        out.status = SidereonBiasLookupStatus::Unknown;
    }
}

/// Absolute code bias of a receiver for `obs` in seconds, for the receiver alone or for
/// one satellite and the receiver together (`query->sat_id`). Stations that answer for
/// one another with different values give SIDEREON_BIAS_LOOKUP_STATUS_AMBIGUOUS.
///
/// The outcome and the record indices are written as by
/// sidereon_bias_set_code_osb_seconds.
///
/// Safety: `set` is a live handle; `query` points to a SidereonReceiverBiasQuery with
/// live strings; `obs` is a null-terminated string; `out_lookup` points to a
/// SidereonBiasLookup; `out_records` and `out_overridden` are NULL with a zero length or
/// point to that many size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_bias_set_receiver_code_osb_seconds(
    set: *const SidereonBiasSet,
    query: *const SidereonReceiverBiasQuery,
    obs: *const c_char,
    out_lookup: *mut SidereonBiasLookup,
    out_records: *mut usize,
    records_len: usize,
    out_overridden: *mut usize,
    overridden_len: usize,
) -> SidereonStatus {
    receiver_lookup(
        "sidereon_bias_set_receiver_code_osb_seconds",
        set,
        query,
        obs,
        None,
        out_lookup,
        out_records,
        records_len,
        out_overridden,
        overridden_len,
    )
}

/// Differential code bias `obs1` minus `obs2` of a receiver in seconds. See
/// sidereon_bias_set_receiver_code_osb_seconds for the query and the outputs.
///
/// Safety: as for sidereon_bias_set_receiver_code_osb_seconds; `obs1` and `obs2` are
/// null-terminated strings.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_bias_set_receiver_code_dsb_seconds(
    set: *const SidereonBiasSet,
    query: *const SidereonReceiverBiasQuery,
    obs1: *const c_char,
    obs2: *const c_char,
    out_lookup: *mut SidereonBiasLookup,
    out_records: *mut usize,
    records_len: usize,
    out_overridden: *mut usize,
    overridden_len: usize,
) -> SidereonStatus {
    receiver_lookup(
        "sidereon_bias_set_receiver_code_dsb_seconds",
        set,
        query,
        obs1,
        Some(obs2),
        out_lookup,
        out_records,
        records_len,
        out_overridden,
        overridden_len,
    )
}

#[allow(clippy::too_many_arguments)]
unsafe fn receiver_lookup(
    fn_name: &str,
    set: *const SidereonBiasSet,
    query: *const SidereonReceiverBiasQuery,
    obs1: *const c_char,
    obs2: Option<*const c_char>,
    out_lookup: *mut SidereonBiasLookup,
    out_records: *mut usize,
    records_len: usize,
    out_overridden: *mut usize,
    overridden_len: usize,
) -> SidereonStatus {
    let cleared = clear_outputs!(
        [out_lookup; out_records => records_len, out_overridden => overridden_len],
        [set, query],
        [crate::text_ranges(
            MAX_BIAS_OBS_BYTES,
            [obs1, obs2.unwrap_or(ptr::null())]
        )]
    );
    mark_refused(cleared, out_lookup, |out| {
        out.status = SidereonBiasLookupStatus::Unknown
    });
    ffi_boundary(fn_name, SidereonStatus::Panic, || {
        clear_last_bias_error();
        let out = c_try!(BiasLookupOut::new(
            fn_name,
            out_lookup,
            out_records,
            records_len,
            out_overridden,
            overridden_len
        ));
        refuse_until_written(out_lookup);
        let set = c_try!(require_ref(set, fn_name, "set"));
        let query = c_try!(require_ref(query, fn_name, "query"));
        let station = c_try!(parse_bounded_c_string(
            fn_name,
            "query->station",
            query.station,
            MAX_BIAS_TEXT_BYTES
        ));
        let system = c_try!(gnss_system_from_c_code(
            fn_name,
            "query->system",
            query.system
        ));
        let sat = if query.sat_id.is_null() {
            None
        } else {
            let sat = c_try!(parse_satellite_token(fn_name, query.sat_id));
            if sat.system != system {
                return extra_invalid_arg(
                    fn_name,
                    format!("query->system is not the system of {sat}"),
                );
            }
            Some(sat)
        };
        let first_name = if obs2.is_some() { "obs1" } else { "obs" };
        let obs1 = c_try!(observable(fn_name, first_name, obs1));
        let obs2 = match obs2 {
            Some(obs2) => Some(c_try!(observable(fn_name, "obs2", obs2))),
            None => None,
        };
        let scale = query.has_time_scale.then_some(query.time_scale);
        let Some(epoch) = c_try!(bias_epoch_to_instant(
            fn_name,
            &set.inner,
            query.epoch,
            scale
        )) else {
            out.write_no_product_scale();
            return SidereonStatus::Ok;
        };
        let set = &set.inner;
        let lookup = match (sat, &obs2) {
            (None, None) => set.receiver_code_osb_seconds(system, &station, &obs1, epoch),
            (None, Some(obs2)) => {
                set.receiver_code_dsb_seconds(system, &station, &obs1, obs2, epoch)
            }
            (Some(sat), None) => set.sat_receiver_code_osb_seconds(sat, &station, &obs1, epoch),
            (Some(sat), Some(obs2)) => {
                set.sat_receiver_code_dsb_seconds(sat, &station, &obs1, obs2, epoch)
            }
        };
        c_try!(out.write(&lookup));
        SidereonStatus::Ok
    })
}

/// The epoch that the value of record `index` refers to, from its validity.
///
/// Safety: `set` is a live handle; `out` points to a SidereonBiasSlopeReference.
#[no_mangle]
pub unsafe extern "C" fn sidereon_bias_set_record_slope_reference(
    set: *const SidereonBiasSet,
    index: usize,
    out: *mut SidereonBiasSlopeReference,
) -> SidereonStatus {
    const OP: &str = "sidereon_bias_set_record_slope_reference";
    let cleared = clear_outputs!([out], [set]);
    mark_refused(cleared, out, |out| {
        out.kind = SidereonBiasSlopeReferenceKind::Undefined as u32
    });
    ffi_boundary(OP, SidereonStatus::Panic, || {
        clear_last_bias_error();
        let out = c_try!(require_out(out, OP, "out"));
        let set = c_try!(require_ref(set, OP, "set"));
        let record = c_try!(item_at(OP, set.inner.records(), index));
        use SidereonBiasSlopeReferenceKind as K;
        let (kind, start, end) = match record.slope_reference() {
            BiasSlopeReference::Midpoint { start, end } => (K::Midpoint, Some(start), Some(end)),
            BiasSlopeReference::Start(start) => (K::Start, Some(start), None),
            BiasSlopeReference::End(end) => (K::End, None, Some(end)),
            BiasSlopeReference::Undefined => (K::Undefined, None, None),
        };
        *out = SidereonBiasSlopeReference {
            kind: kind as u32,
            start: start.map_or_else(empty_bias_epoch, bias_epoch_to_c),
            end: end.map_or_else(empty_bias_epoch, bias_epoch_to_c),
        };
        SidereonStatus::Ok
    })
}

fn header_text(set: &BiasSet, part: u32) -> Option<&str> {
    use SidereonBiasHeaderText as T;
    let sinex = set.header().sinex.as_ref();
    let field =
        |read: fn(&BiasSinexHeader) -> &Option<String>| sinex.and_then(|h| read(h).as_deref());
    match part {
        p if p == T::Version as u32 => sinex.map(|h| h.version.as_str()),
        p if p == T::FileAgency as u32 => field(|h| &h.file_agency),
        p if p == T::CreationTime as u32 => field(|h| &h.creation_time),
        p if p == T::DataAgency as u32 => field(|h| &h.data_agency),
        p if p == T::Start as u32 => field(|h| &h.start),
        p if p == T::End as u32 => field(|h| &h.end),
        p if p == T::Mode as u32 => field(|h| &h.mode),
        p if p == T::EstimateCount as u32 => field(|h| &h.estimate_count),
        p if p == T::TimeSystem as u32 => set.time_system_label(),
        _ => None,
    }
}

/// Read the header of a bias product.
///
/// Safety: `set` is a live handle; `out` points to a SidereonBiasHeaderInfo.
#[no_mangle]
pub unsafe extern "C" fn sidereon_bias_set_header(
    set: *const SidereonBiasSet,
    out: *mut SidereonBiasHeaderInfo,
) -> SidereonStatus {
    const OP: &str = "sidereon_bias_set_header";
    clear_outputs!([out], [set]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        clear_last_bias_error();
        let out = c_try!(require_out(out, OP, "out"));
        let set = &c_try!(require_ref(set, OP, "set")).inner;
        let header = set.header();
        let sinex = header.sinex.as_ref();
        let creation = sinex.and_then(BiasSinexHeader::creation_epoch);
        let estimates = sinex.and_then(BiasSinexHeader::estimate_count_value);
        *out = SidereonBiasHeaderInfo {
            has_sinex_header: sinex.is_some(),
            stated_texts: (0..=SidereonBiasHeaderText::TimeSystem as u32)
                .filter(|&part| header_text(set, part).is_some())
                .fold(0, |stated, part| stated | 1 << part),
            has_creation_epoch: creation.is_some(),
            creation_epoch: creation.map_or_else(empty_bias_epoch, bias_epoch_to_c),
            has_estimate_count: estimates.is_some(),
            estimate_count: estimates.unwrap_or(0),
            file_reference_count: header.file_reference.len(),
            description_count: header.description.len(),
            has_dcb_meta: header.dcb_meta.is_some(),
        };
        SidereonStatus::Ok
    })
}

/// Copy a text of the header, not null-terminated. `part` is a SidereonBiasHeaderText
/// value; one that is not stated (SidereonBiasHeaderInfo::stated_texts) copies nothing.
///
/// Safety: `set` is a live handle; `out` points to `len` bytes or is NULL when `len` is 0;
/// `out_written` and `out_required` point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_bias_set_header_text(
    set: *const SidereonBiasSet,
    part: u32,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_bias_set_header_text";
    clear_outputs!([out_written, out_required; out => len], [set]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        clear_last_bias_error();
        c_try!(init_copy_counts(OP, out_written, out_required));
        let set = c_try!(require_ref(set, OP, "set"));
        if part > SidereonBiasHeaderText::TimeSystem as u32 {
            return extra_invalid_arg(OP, format!("unknown header text {part}"));
        }
        let text = header_text(&set.inner, part).unwrap_or_default();
        write_list(OP, text.as_bytes(), out, len, out_written, out_required)
    })
}

fn header_row<'a>(
    fn_name: &str,
    set: &'a BiasSet,
    block: u32,
    index: usize,
) -> Result<&'a BiasInfoRow, SidereonStatus> {
    let rows = if block == SidereonBiasHeaderBlock::FileReference as u32 {
        &set.header().file_reference
    } else if block == SidereonBiasHeaderBlock::Description as u32 {
        &set.header().description
    } else {
        return Err(extra_invalid_arg(
            fn_name,
            format!("unknown header block {block}"),
        ));
    };
    item_at(fn_name, rows, index)
}

/// Read row `index` of a header block. `block` is a SidereonBiasHeaderBlock value.
///
/// Safety: `set` is a live handle; `out` points to a SidereonBiasHeaderRow.
#[no_mangle]
pub unsafe extern "C" fn sidereon_bias_set_header_row(
    set: *const SidereonBiasSet,
    block: u32,
    index: usize,
    out: *mut SidereonBiasHeaderRow,
) -> SidereonStatus {
    const OP: &str = "sidereon_bias_set_header_row";
    clear_outputs!([out], [set]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        clear_last_bias_error();
        let out = c_try!(require_out(out, OP, "out"));
        let set = c_try!(require_ref(set, OP, "set"));
        let row = c_try!(header_row(OP, &set.inner, block, index));
        *out = SidereonBiasHeaderRow {
            keyword_len: row.keyword.len(),
            value_len: row.value.len(),
            line: row.line,
        };
        SidereonStatus::Ok
    })
}

/// Copy the keyword of row `index` of a header block, or its value where `value` is true,
/// not null-terminated.
///
/// Safety: `set` is a live handle; `out` points to `len` bytes or is NULL when `len` is 0;
/// `out_written` and `out_required` point to size_t values.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_bias_set_header_row_text(
    set: *const SidereonBiasSet,
    block: u32,
    index: usize,
    value: bool,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_bias_set_header_row_text";
    clear_outputs!([out_written, out_required; out => len], [set]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        clear_last_bias_error();
        c_try!(init_copy_counts(OP, out_written, out_required));
        let set = c_try!(require_ref(set, OP, "set"));
        let row = c_try!(header_row(OP, &set.inner, block, index));
        let text = if value { &row.value } else { &row.keyword };
        write_list(OP, text.as_bytes(), out, len, out_written, out_required)
    })
}

/// Read the CODE DCB metadata of a bias set, read with it or given by
/// sidereon_bias_set_set_dcb_meta. A set without it is refused;
/// SidereonBiasHeaderInfo::has_dcb_meta tells.
///
/// Safety: `set` is a live handle; `out` points to a SidereonBiasDcbMeta.
#[no_mangle]
pub unsafe extern "C" fn sidereon_bias_set_dcb_meta(
    set: *const SidereonBiasSet,
    out: *mut SidereonBiasDcbMeta,
) -> SidereonStatus {
    const OP: &str = "sidereon_bias_set_dcb_meta";
    clear_outputs!([out], [set]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        clear_last_bias_error();
        let out = c_try!(require_out(out, OP, "out"));
        let set = c_try!(require_ref(set, OP, "set"));
        let Some(meta) = set.inner.header().dcb_meta.as_ref() else {
            return extra_invalid_arg(OP, "the set has no CODE DCB metadata");
        };
        *out = SidereonBiasDcbMeta {
            obs1: fixed_c_chars(&meta.pair.0),
            obs2: fixed_c_chars(&meta.pair.1),
            year: meta.year,
            month: meta.month,
            time_scale: time_scale_to_c_code(meta.time_scale),
            has_receiver_system: meta.receiver_system.is_some(),
            receiver_system: meta
                .receiver_system
                .map_or(0, |system| gnss_system_to_c(system) as u32),
        };
        SidereonStatus::Ok
    })
}

/// Give a set that was not read from Bias-SINEX the header line that
/// sidereon_bias_sinex_to_text needs. The mode and the number of estimates come from the
/// set. A set read from Bias-SINEX keeps its own line and is refused, as is a header that
/// the format cannot hold; sidereon_last_bias_error has the details. A refused call
/// changes nothing.
///
/// Safety: `set` is a live handle; `header` points to a SidereonBiasSinexHeader with live
/// strings.
#[no_mangle]
pub unsafe extern "C" fn sidereon_bias_set_set_sinex_header(
    set: *mut SidereonBiasSet,
    header: *const SidereonBiasSinexHeader,
) -> SidereonStatus {
    const OP: &str = "sidereon_bias_set_set_sinex_header";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        clear_last_bias_error();
        let set = c_try!(require_mut(set, OP, "set"));
        let header = c_try!(require_ref(header, OP, "header"));
        let agency = |field, text| parse_bounded_c_string(OP, field, text, MAX_BIAS_TEXT_BYTES);
        let file_agency = c_try!(agency("header->file_agency", header.file_agency));
        let data_agency = c_try!(agency("header->data_agency", header.data_agency));
        let creation = c_try!(bias_epoch_from_c(OP, header.creation_epoch));
        let start = c_try!(optional_epoch(OP, header.has_start, header.start));
        let end = c_try!(optional_epoch(OP, header.has_end, header.end));
        let header = BiasSinexHeader::new(&file_agency, creation, &data_agency, start, end);
        match set.inner.set_sinex_header(header) {
            Ok(()) => SidereonStatus::Ok,
            Err(err) => record_bias_error(OP, err),
        }
    })
}

fn optional_epoch(
    fn_name: &str,
    stated: bool,
    epoch: SidereonBiasEpoch,
) -> Result<Option<BiasEpoch>, SidereonStatus> {
    stated
        .then(|| bias_epoch_from_c(fn_name, epoch))
        .transpose()
}

/// Give a set the metadata that sidereon_code_dcb_to_text needs. Every record has to be a
/// differential code bias of the pair over exactly the month, and the time scale that of
/// the set; sidereon_last_bias_error names the first record that differs. A set read from
/// a CODE DCB file keeps its own metadata. A refused call changes nothing.
///
/// Safety: `set` is a live handle; `options` points to a SidereonCodeDcbOptions with live
/// strings.
#[no_mangle]
pub unsafe extern "C" fn sidereon_bias_set_set_dcb_meta(
    set: *mut SidereonBiasSet,
    options: *const SidereonCodeDcbOptions,
) -> SidereonStatus {
    const OP: &str = "sidereon_bias_set_set_dcb_meta";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        clear_last_bias_error();
        let set = c_try!(require_mut(set, OP, "set"));
        c_try!(require_ref(options, OP, "options"));
        let Some(meta) = c_try!(code_dcb_options_from_c(OP, options)) else {
            return SidereonStatus::NullPointer;
        };
        match set.inner.set_dcb_meta(meta) {
            Ok(()) => SidereonStatus::Ok,
            Err(err) => record_bias_error(OP, err),
        }
    })
}

fn line_role(role: BiasLineRole) -> (SidereonBiasLineRole, Option<usize>) {
    use SidereonBiasLineRole as R;
    match role {
        BiasLineRole::Header => (R::Header, None),
        BiasLineRole::Footer => (R::Footer, None),
        BiasLineRole::Comment => (R::Comment, None),
        BiasLineRole::Blank => (R::Blank, None),
        BiasLineRole::BlockStart => (R::BlockStart, None),
        BiasLineRole::BlockEnd => (R::BlockEnd, None),
        BiasLineRole::FileReference(index) => (R::FileReference, Some(index)),
        BiasLineRole::Description(index) => (R::Description, Some(index)),
        BiasLineRole::Record(index) => (R::Record, Some(index)),
        BiasLineRole::Skipped => (R::Skipped, None),
        BiasLineRole::BlockBody => (R::BlockBody, None),
        BiasLineRole::Outside => (R::Outside, None),
        BiasLineRole::Text => (R::Text, None),
    }
}

/// Read source line `index`, from 0; SidereonBiasLineCounts::lines is their number. A set
/// that was not read from text has none.
///
/// Safety: `set` is a live handle; `out` points to a SidereonBiasSourceLine.
#[no_mangle]
pub unsafe extern "C" fn sidereon_bias_set_source_line(
    set: *const SidereonBiasSet,
    index: usize,
    out: *mut SidereonBiasSourceLine,
) -> SidereonStatus {
    const OP: &str = "sidereon_bias_set_source_line";
    clear_outputs!([out], [set]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        clear_last_bias_error();
        let out = c_try!(require_out(out, OP, "out"));
        let set = c_try!(require_ref(set, OP, "set"));
        let lines = set.inner.source_lines();
        let line = c_try!(item_at(OP, lines, index));
        let (role, mut item) = line_role(line.role);
        if role == SidereonBiasLineRole::Skipped {
            let before = &lines[..index];
            item = Some(before.iter().filter(|line| is_skipped(line)).count());
        }
        *out = SidereonBiasSourceLine {
            number: line.number,
            role: role as u32,
            has_index: item.is_some(),
            index: item.unwrap_or(0),
            terminator: match line.terminator {
                BiasLineTerminator::Lf => SidereonBiasLineTerminator::Lf,
                BiasLineTerminator::CrLf => SidereonBiasLineTerminator::CrLf,
                BiasLineTerminator::None => SidereonBiasLineTerminator::None,
            } as u32,
            is_utf8: line.bytes.is_none(),
            byte_len: line.raw().len(),
        };
        SidereonStatus::Ok
    })
}

fn is_skipped(line: &BiasSourceLine) -> bool {
    line.role == BiasLineRole::Skipped
}

/// Copy the bytes of source line `index` as they were read, without the terminator.
///
/// Safety: `set` is a live handle; `out` points to `len` bytes or is NULL when `len` is 0;
/// `out_written` and `out_required` point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_bias_set_source_line_bytes(
    set: *const SidereonBiasSet,
    index: usize,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_bias_set_source_line_bytes";
    clear_outputs!([out_written, out_required; out => len], [set]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        clear_last_bias_error();
        c_try!(init_copy_counts(OP, out_written, out_required));
        let set = c_try!(require_ref(set, OP, "set"));
        let line = c_try!(item_at(OP, set.inner.source_lines(), index));
        write_list(OP, line.raw(), out, len, out_written, out_required)
    })
}

/// The kind of a skip reason and its detail; empty where the kind says all.
pub(crate) fn skip_reason_parts(reason: &SkipReason) -> (SidereonRecordSkipReason, String) {
    use SidereonRecordSkipReason as R;
    match reason {
        SkipReason::UnrepresentableSatellite => (R::UnrepresentableSatellite, String::new()),
        SkipReason::UnsupportedRecordType(kind) => (R::UnsupportedRecordType, kind.to_string()),
        SkipReason::MalformedField(err) => (R::MalformedField, err.to_string()),
        SkipReason::OutOfRangeEpoch => (R::OutOfRangeEpoch, String::new()),
        SkipReason::Truncated => (R::Truncated, String::new()),
        SkipReason::UnsupportedUnit(unit) => (R::UnsupportedUnit, unit.clone()),
        SkipReason::UnknownBlock(block) => (R::UnknownBlock, block.clone()),
        SkipReason::InconsistentRecord(how) => (R::InconsistentRecord, how.to_string()),
    }
}

fn skipped_line(
    fn_name: &str,
    set: &BiasSet,
    index: usize,
) -> Result<(usize, usize, SidereonRecordSkipReason, String), SidereonStatus> {
    let (position, line) = set
        .source_lines()
        .iter()
        .enumerate()
        .filter(|(_, line)| is_skipped(line))
        .nth(index)
        .ok_or_else(|| extra_invalid_arg(fn_name, format!("index {index} out of range")))?;
    let (reason, detail) = set
        .diagnostics()
        .skips
        .iter()
        .find(|skip| skip.at.line == Some(line.number))
        .map_or(
            (SidereonRecordSkipReason::NotStated, String::new()),
            |skip| skip_reason_parts(&skip.reason),
        );
    Ok((position, line.number, reason, detail))
}

/// Read the data line `index` among those that were not read as records;
/// SidereonBiasLineCounts::skipped is their number.
///
/// Safety: `set` is a live handle; `out` points to a SidereonBiasSkippedLine.
#[no_mangle]
pub unsafe extern "C" fn sidereon_bias_set_skipped_line(
    set: *const SidereonBiasSet,
    index: usize,
    out: *mut SidereonBiasSkippedLine,
) -> SidereonStatus {
    const OP: &str = "sidereon_bias_set_skipped_line";
    let cleared = clear_outputs!([out], [set]);
    mark_refused(cleared, out, |out| {
        out.reason = SidereonRecordSkipReason::NotStated as u32
    });
    ffi_boundary(OP, SidereonStatus::Panic, || {
        clear_last_bias_error();
        let out = c_try!(require_out(out, OP, "out"));
        let set = c_try!(require_ref(set, OP, "set"));
        let (source_line, number, reason, detail) = c_try!(skipped_line(OP, &set.inner, index));
        *out = SidereonBiasSkippedLine {
            source_line,
            number,
            reason: reason as u32,
            detail_len: detail.len(),
        };
        SidereonStatus::Ok
    })
}

/// Copy what SidereonBiasSkippedLine::reason leaves open for skipped line `index`, such as
/// the field that does not read, not null-terminated.
///
/// Safety: `set` is a live handle; `out` points to `len` bytes or is NULL when `len` is 0;
/// `out_written` and `out_required` point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_bias_set_skipped_line_detail(
    set: *const SidereonBiasSet,
    index: usize,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_bias_set_skipped_line_detail";
    clear_outputs!([out_written, out_required; out => len], [set]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        clear_last_bias_error();
        c_try!(init_copy_counts(OP, out_written, out_required));
        let set = c_try!(require_ref(set, OP, "set"));
        let (_, _, _, detail) = c_try!(skipped_line(OP, &set.inner, index));
        write_list(OP, detail.as_bytes(), out, len, out_written, out_required)
    })
}

/// Count the source lines by what the reader made of them.
///
/// Safety: `set` is a live handle; `out` points to a SidereonBiasLineCounts.
#[no_mangle]
pub unsafe extern "C" fn sidereon_bias_set_line_counts(
    set: *const SidereonBiasSet,
    out: *mut SidereonBiasLineCounts,
) -> SidereonStatus {
    const OP: &str = "sidereon_bias_set_line_counts";
    clear_outputs!([out], [set]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        clear_last_bias_error();
        let out = c_try!(require_out(out, OP, "out"));
        let counts = c_try!(require_ref(set, OP, "set")).inner.line_counts();
        *out = SidereonBiasLineCounts {
            lines: counts.lines,
            header_footer: counts.header_footer,
            comments: counts.comments,
            blank: counts.blank,
            block_delimiters: counts.block_delimiters,
            info_rows: counts.info_rows,
            records: counts.records,
            skipped: counts.skipped,
            block_body: counts.block_body,
            other: counts.other,
        };
        SidereonStatus::Ok
    })
}
