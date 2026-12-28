//! What an observation file has besides its values: the clock offset, the event records and
//! the cycle slips of an epoch; values and pseudoranges for stated codes; header edits;
//! compressed files as records; and the multipath of a series.

use super::*;
use crate::broadcast_records::item_at;
use crate::geometry_source::write_list;
use sidereon_core::rinex::crinex::{
    encode_stream, parse_stream, CrinexVersion, EpochRecord, ObsEpoch as CrinexObsEpoch, ObsStream,
    SatRecord,
};
use sidereon_core::rinex::observations::{ObsEpoch, ObservationValueRow};
use sidereon_core::rinex::qc::{AppliedEdit, ObsHeaderEdit};

const MAX_HEADER_TEXT_BYTES: usize = 80;
const MAX_CRINEX_LINE_BYTES: usize = 4096;
/// Bytes of a satellite as a compressed file writes it, with the final zero.
pub const CRINEX_SATELLITE_C_BYTES: usize = 4;
/// Bytes of the picoseconds of a compressed file, with the final zero.
pub const CRINEX_PICOSECONDS_C_BYTES: usize = 6;

/// One epoch of an observation file with everything that its first line states.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRinexObsEpochV2 {
    /// Whether `epoch` is stated. An event may leave it blank.
    pub has_epoch: bool,
    /// Civil epoch in the time scale of the file; zeros where it is not stated.
    pub epoch: SidereonCalendarEpoch,
    /// Epoch flag: 0 good, 1 power failure, 6 cycle slips, any other an event.
    pub flag: u8,
    /// Number of satellites with observations.
    pub satellite_count: usize,
    /// Whether `receiver_clock_offset_s` is stated.
    pub has_receiver_clock_offset_s: bool,
    /// Receiver clock offset in seconds.
    pub receiver_clock_offset_s: f64,
    /// Whether `picoseconds` is stated.
    pub has_picoseconds: bool,
    /// Picoseconds after the last digit of the seconds.
    pub picoseconds: u32,
    /// Number of satellites or records that the line states.
    pub declared_record_count: usize,
    /// Number of event records (sidereon_rinex_obs_epoch_event_record).
    pub event_record_count: usize,
    /// Number of satellites with cycle slips (sidereon_rinex_obs_epoch_cycle_slips).
    pub cycle_slip_satellite_count: usize,
}

/// Observation codes of one system.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRinexObsCodeSelection {
    /// SidereonGnssSystem value.
    pub system: u32,
    /// Null-terminated codes, such as "C1C".
    pub codes: *const *const c_char,
    /// Number of `codes`.
    pub code_count: usize,
}

/// Changes of the header of an observation file. A NULL text and a false flag leave a field
/// as it is. sidereon_rinex_obs_header_edit_init changes nothing.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRinexObsHeaderEdit {
    /// MARKER NAME.
    pub marker_name: *const c_char,
    /// MARKER NUMBER.
    pub marker_number: *const c_char,
    /// Whether the marker number is removed; not together with `marker_number`.
    pub clear_marker_number: bool,
    /// MARKER TYPE.
    pub marker_type: *const c_char,
    /// Observer of OBSERVER / AGENCY.
    pub observer: *const c_char,
    /// Agency of OBSERVER / AGENCY.
    pub agency: *const c_char,
    /// Receiver type. The three receiver fields are one record and are replaced together:
    /// with a type, a NULL number or version is written blank; without one they are
    /// refused.
    pub receiver_type: *const c_char,
    /// Receiver number.
    pub receiver_number: *const c_char,
    /// Receiver version.
    pub receiver_version: *const c_char,
    /// Antenna type. With a type, a NULL number is written blank; a number without a type is
    /// refused.
    pub antenna_type: *const c_char,
    /// Antenna number.
    pub antenna_number: *const c_char,
    /// Whether `antenna_height_m` is read.
    pub has_antenna_height_m: bool,
    /// Height of the antenna above the marker, metres.
    pub antenna_height_m: f64,
    /// Whether `antenna_eccentricity_en_m` is read.
    pub has_antenna_eccentricity_en_m: bool,
    /// East and north offset of the antenna, metres.
    pub antenna_eccentricity_en_m: [f64; 2],
    /// Whether `approx_position_m` is read.
    pub has_approx_position_m: bool,
    /// Approximate position, Earth-fixed metres.
    pub approx_position_m: [f64; 3],
}

/// The header fields that an edit changed.
pub struct SidereonRinexObsHeaderChanges {
    inner: Vec<AppliedEdit>,
}

/// Text of a header change.
#[repr(u32)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonRinexObsHeaderChangeText {
    /// Name of the field.
    Field = 0,
    /// Value before the change.
    OldValue = 1,
    /// Value after the change.
    NewValue = 2,
    /// What is unusual about the value that was accepted.
    Warning = 3,
}

/// A compressed observation file as records. Release it with sidereon_crinex_stream_free.
pub struct SidereonCrinexStream {
    inner: ObsStream,
    /// Whether a caller added records.
    made: bool,
}

/// Version of a compressed file.
#[repr(u32)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonCrinexVersion {
    /// CRINEX 1.0, for RINEX 2.
    V1 = 1,
    /// CRINEX 3.0 and 3.1, for RINEX 3 and 4.
    V3 = 3,
}

/// Size of a compressed file.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonCrinexStreamInfo {
    /// SidereonCrinexVersion value.
    pub version: u32,
    /// Number of lines of the RINEX header, END OF HEADER included.
    pub header_line_count: usize,
    /// Number of epochs, events included.
    pub epoch_count: usize,
}

/// One epoch of a compressed file.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonCrinexEpoch {
    /// Whether the epoch is an event. It then has `event_line_count` lines and nothing
    /// of the fields below them.
    pub is_event: bool,
    /// Bytes of the epoch line (sidereon_crinex_stream_epoch_line, line 0).
    pub epoch_line_len: usize,
    /// Number of lines after the epoch line of an event.
    pub event_line_count: usize,
    /// Number of satellites.
    pub satellite_count: usize,
    /// Whether `clock` is stated.
    pub has_clock: bool,
    /// Receiver clock offset as the integer that the file has: in units of 1e-12 s
    /// for RINEX 3 and 4, and of 1e-9 s for RINEX 2.
    pub clock: i64,
    /// Whether `picoseconds` is stated.
    pub has_picoseconds: bool,
    /// The five digits of the picoseconds, null-terminated.
    pub picoseconds: [c_char; CRINEX_PICOSECONDS_C_BYTES],
}

/// One satellite of an epoch of a compressed file.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonCrinexSatellite {
    /// Satellite as the file writes it, null-terminated. The letter of a RINEX 2 file can
    /// be blank.
    pub satellite: [c_char; CRINEX_SATELLITE_C_BYTES],
    /// Number of values (sidereon_crinex_stream_values).
    pub value_count: usize,
    /// Bytes of the loss-of-lock and signal-strength digits, two for each value
    /// (sidereon_crinex_stream_flags).
    pub flags_len: usize,
}

/// One value of a compressed file.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonCrinexValue {
    /// Whether the value is there. A blank field has none.
    pub has_value: bool,
    /// Value in thousandths of its unit.
    pub milli: i64,
}

/// One satellite for sidereon_crinex_stream_push_epoch.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonCrinexSatelliteRecord {
    /// Null-terminated satellite as in the epoch line.
    pub satellite: *const c_char,
    /// Values in the order of the header.
    pub values: *const SidereonCrinexValue,
    /// Number of `values`.
    pub value_count: usize,
    /// Null-terminated loss-of-lock and signal-strength digits, two for each value and blank
    /// where there is none. Blanks at the end can be left out; NULL for none at all.
    pub flags: *const c_char,
}

fn obs_epoch<'a>(
    fn_name: &str,
    obs: &'a RinexObs,
    epoch_index: usize,
) -> Result<&'a ObsEpoch, SidereonStatus> {
    obs.epochs().get(epoch_index).ok_or_else(|| {
        extra_invalid_arg(
            fn_name,
            format!(
                "epoch_index {epoch_index} out of range ({})",
                obs.epochs().len()
            ),
        )
    })
}

/// Read epoch `epoch_index` with its receiver clock offset, its picoseconds and the number
/// of its event records and cycle slips.
///
/// Safety: `obs` is a live handle; `out` points to a SidereonRinexObsEpochV2.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rinex_obs_epoch_v2(
    obs: *const SidereonRinexObs,
    epoch_index: usize,
    out: *mut SidereonRinexObsEpochV2,
) -> SidereonStatus {
    const OP: &str = "sidereon_rinex_obs_epoch_v2";
    clear_outputs!([out], [obs]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        let obs = c_try!(require_ref(obs, OP, "obs"));
        let epoch = c_try!(obs_epoch(OP, &obs.inner, epoch_index));
        *out = SidereonRinexObsEpochV2 {
            has_epoch: epoch.epoch.is_some(),
            epoch: epoch
                .epoch
                .map_or((*out).epoch, crate::rinex_epoch_time_to_c),
            flag: epoch.flag,
            satellite_count: epoch.sats.len(),
            has_receiver_clock_offset_s: epoch.rcv_clock_offset_s.is_some(),
            receiver_clock_offset_s: epoch.rcv_clock_offset_s.unwrap_or(0.0),
            has_picoseconds: epoch.epoch_picoseconds.is_some(),
            picoseconds: epoch.epoch_picoseconds.unwrap_or(0),
            declared_record_count: epoch.declared_record_count,
            event_record_count: epoch.special_records.len(),
            cycle_slip_satellite_count: epoch.cycle_slips.len(),
        };
        SidereonStatus::Ok
    })
}

/// Copy record `record_index` of an event as the file has it, not null-terminated: header
/// records and comments.
///
/// Safety: `obs` is a live handle; `out` points to `len` bytes or is NULL when `len` is 0;
/// `out_written` and `out_required` point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rinex_obs_epoch_event_record(
    obs: *const SidereonRinexObs,
    epoch_index: usize,
    record_index: usize,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_rinex_obs_epoch_event_record";
    clear_outputs!([out_written, out_required; out => len], [obs]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let obs = c_try!(require_ref(obs, OP, "obs"));
        let epoch = c_try!(obs_epoch(OP, &obs.inner, epoch_index));
        let record = c_try!(item_at(OP, &epoch.special_records, record_index));
        write_list(OP, record.as_bytes(), out, len, out_written, out_required)
    })
}

/// Copy the cycle slips of an epoch with flag 6, one entry for each satellite and code of
/// the header. `value` of an entry is the slip, in cycles for a phase, and not an
/// observation. Any other epoch has none.
///
/// Safety: `obs` is a live handle; `out` points to `len` entries or is NULL when `len` is
/// 0; `out_written` and `out_required` point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rinex_obs_epoch_cycle_slips(
    obs: *const SidereonRinexObs,
    epoch_index: usize,
    out: *mut SidereonRinexObsValue,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_rinex_obs_epoch_cycle_slips";
    clear_outputs!([out_written, out_required; out => len], [obs]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let obs = &c_try!(require_ref(obs, OP, "obs")).inner;
        let epoch = c_try!(obs_epoch(OP, obs, epoch_index));
        let mut rows = Vec::new();
        for (&sat, slips) in &epoch.cycle_slips {
            let codes = obs.obs_codes(sat.system).unwrap_or_default();
            for (code, slip) in codes.iter().zip(slips) {
                rows.push(crate::rinex::rinex_obs_value_to_c(
                    sat,
                    &ObservationValueRow {
                        code: code.clone(),
                        kind: RinexObservationKind::from_code(code),
                        value: slip.value,
                        lli: slip.lli,
                        ssi: slip.ssi,
                    },
                ));
            }
        }
        write_list(OP, &rows, out, len, out_written, out_required)
    })
}

/// The stated selections by system. A system named twice is refused, and so is a selection
/// without codes unless `every_code` allows it.
unsafe fn selections_from_c(
    fn_name: &str,
    selections: *const SidereonRinexObsCodeSelection,
    count: usize,
    every_code: bool,
) -> Result<Vec<(GnssSystem, Vec<String>)>, SidereonStatus> {
    let stated = optional_list(selections, count, fn_name, "selections")?.unwrap_or_default();
    let mut out: Vec<(GnssSystem, Vec<String>)> = Vec::with_capacity(stated.len());
    for selection in stated {
        let system = gnss_system_from_c_code(fn_name, "selections.system", selection.system)?;
        if out.iter().any(|(known, _)| *known == system) {
            return Err(extra_invalid_arg(
                fn_name,
                format!("selections name {system:?} twice"),
            ));
        }
        let list = if every_code {
            optional_list(
                selection.codes,
                selection.code_count,
                fn_name,
                "selections.codes",
            )?
            .unwrap_or_default()
        } else {
            require_filled_slice(
                selection.codes,
                selection.code_count,
                fn_name,
                "selections.codes",
            )?
        };
        let codes = list
            .iter()
            .map(|&code| {
                parse_bounded_c_string(
                    fn_name,
                    "selections.codes",
                    code,
                    crate::rinex::RINEX_OBS_CODE_C_BYTES - 1,
                )
            })
            .collect::<Result<_, _>>()?;
        out.push((system, codes));
    }
    Ok(out)
}

/// The memory that the selections point to, and their texts.
unsafe fn selection_ranges(
    selections: *const SidereonRinexObsCodeSelection,
    count: usize,
) -> Vec<crate::ByteRange> {
    let Ok(stated) = require_slice(selections, count, "", "") else {
        return Vec::new();
    };
    stated
        .iter()
        .flat_map(|selection| {
            let mut ranges = vec![crate::byte_range(selection.codes, selection.code_count)];
            ranges.extend(crate::pointee_ranges(selection.codes, selection.code_count));
            ranges
        })
        .collect()
}

/// sidereon_rinex_obs_values for stated systems and codes, in the order of the header. A
/// selection with NULL `codes` keeps every code of its system, and a system that no
/// selection names is left out. NULL `selections` keep everything.
///
/// Safety: `obs` is a live handle; `selections` points to `selection_count` entries with
/// live texts or is NULL when it is 0; `out` points to `len` entries or is NULL when `len`
/// is 0; `out_written` and `out_required` point to size_t values.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_rinex_obs_values_with_filter(
    obs: *const SidereonRinexObs,
    epoch_index: usize,
    selections: *const SidereonRinexObsCodeSelection,
    selection_count: usize,
    out: *mut SidereonRinexObsValue,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_rinex_obs_values_with_filter";
    clear_outputs!(
        [out_written, out_required; out => len],
        [obs, selections => selection_count],
        [selection_ranges(selections, selection_count)]
    );
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let obs = &c_try!(require_ref(obs, OP, "obs")).inner;
        let epoch = c_try!(obs_epoch(OP, obs, epoch_index));
        let filter = RinexObservationFilter::from_entries(c_try!(selections_from_c(
            OP,
            selections,
            selection_count,
            true
        )));
        let found = match rinex_obs_observation_values(obs, epoch, &filter) {
            Ok(found) => found,
            Err(err) => return crate::rinex::rinex_obs_error(OP, err),
        };
        let rows: Vec<_> = found
            .iter()
            .flat_map(|(sat, rows)| {
                rows.iter()
                    .map(|row| crate::rinex::rinex_obs_value_to_c(*sat, row))
            })
            .collect();
        write_list(OP, &rows, out, len, out_written, out_required)
    })
}

/// sidereon_rinex_obs_pseudoranges for stated codes. The codes of a selection are tried in
/// their order, and a satellite takes the first one with a value at this epoch.
///
/// With `keep_defaults` a system that no selection names keeps the codes that
/// sidereon_rinex_obs_pseudoranges uses for it; without it such a system is left out, and at
/// least one selection is required. A list without a code, a code twice and what is no
/// pseudorange code of the system are refused. The header does not have to declare every
/// code.
///
/// Safety: as for sidereon_rinex_obs_values_with_filter; `out` points to `len`
/// SidereonRinexObsPseudorange entries or is NULL when `len` is 0.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_rinex_obs_pseudoranges_with_policy(
    obs: *const SidereonRinexObs,
    epoch_index: usize,
    selections: *const SidereonRinexObsCodeSelection,
    selection_count: usize,
    keep_defaults: bool,
    out: *mut SidereonRinexObsPseudorange,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_rinex_obs_pseudoranges_with_policy";
    clear_outputs!(
        [out_written, out_required; out => len],
        [obs, selections => selection_count],
        [selection_ranges(selections, selection_count)]
    );
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let obs = &c_try!(require_ref(obs, OP, "obs")).inner;
        let epoch = c_try!(obs_epoch(OP, obs, epoch_index));
        let stated = c_try!(selections_from_c(OP, selections, selection_count, false));
        if !keep_defaults && stated.is_empty() {
            return extra_invalid_arg(OP, "selections are required without keep_defaults");
        }
        let mut policy = match RinexSignalPolicy::default_for(obs.header().version) {
            Ok(policy) => policy,
            Err(err) => return crate::rinex::rinex_obs_error(OP, err),
        };
        if !keep_defaults {
            policy.codes.clear();
        }
        let policy = match policy.with_codes(stated) {
            Ok(policy) => policy,
            Err(err) => return extra_invalid_arg(OP, format!("selections: {err}")),
        };
        let found = match rinex_obs_pseudoranges(obs, epoch, &policy) {
            Ok(found) => found,
            Err(err) => return crate::rinex::rinex_obs_error(OP, err),
        };
        let rows: Vec<_> = found
            .into_iter()
            .map(|(sat, pseudorange_m)| SidereonRinexObsPseudorange {
                sat_id: satellite_token(sat),
                pseudorange_m,
            })
            .collect();
        write_list(OP, &rows, out, len, out_written, out_required)
    })
}

/// Fill `*out` with an edit that changes nothing.
///
/// Safety: `out` points to a SidereonRinexObsHeaderEdit.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rinex_obs_header_edit_init(
    out: *mut SidereonRinexObsHeaderEdit,
) -> SidereonStatus {
    const OP: &str = "sidereon_rinex_obs_header_edit_init";
    clear_outputs!([out], []);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(require_uninit_out(out, OP, "out")).write(SidereonRinexObsHeaderEdit {
            marker_name: ptr::null(),
            marker_number: ptr::null(),
            clear_marker_number: false,
            marker_type: ptr::null(),
            observer: ptr::null(),
            agency: ptr::null(),
            receiver_type: ptr::null(),
            receiver_number: ptr::null(),
            receiver_version: ptr::null(),
            antenna_type: ptr::null(),
            antenna_number: ptr::null(),
            has_antenna_height_m: false,
            antenna_height_m: 0.0,
            has_antenna_eccentricity_en_m: false,
            antenna_eccentricity_en_m: [0.0; 2],
            has_approx_position_m: false,
            approx_position_m: [0.0; 3],
        });
        SidereonStatus::Ok
    })
}

unsafe fn header_edit_from_c(
    fn_name: &str,
    raw: &SidereonRinexObsHeaderEdit,
) -> Result<ObsHeaderEdit, SidereonStatus> {
    let text = |field: &str, text: *const c_char| {
        (!text.is_null())
            .then(|| parse_bounded_c_string(fn_name, field, text, MAX_HEADER_TEXT_BYTES))
            .transpose()
    };
    let mut edit = ObsHeaderEdit::new();
    if let Some(value) = text("edit->marker_name", raw.marker_name)? {
        edit = edit.marker_name(&value);
    }
    match text("edit->marker_number", raw.marker_number)? {
        Some(_) if raw.clear_marker_number => {
            return Err(extra_invalid_arg(
                fn_name,
                "edit->marker_number is stated together with clear_marker_number",
            ))
        }
        Some(value) => edit = edit.marker_number(&value),
        None if raw.clear_marker_number => edit = edit.clear_marker_number(),
        None => {}
    }
    if let Some(value) = text("edit->marker_type", raw.marker_type)? {
        edit = edit.marker_type(&value);
    }
    if let Some(value) = text("edit->observer", raw.observer)? {
        edit = edit.observer(&value);
    }
    if let Some(value) = text("edit->agency", raw.agency)? {
        edit = edit.agency(&value);
    }
    let number = text("edit->receiver_number", raw.receiver_number)?;
    let version = text("edit->receiver_version", raw.receiver_version)?;
    match text("edit->receiver_type", raw.receiver_type)? {
        Some(kind) => {
            edit = edit.receiver(
                &number.unwrap_or_default(),
                &kind,
                &version.unwrap_or_default(),
            );
        }
        None if number.is_some() || version.is_some() => {
            return Err(extra_invalid_arg(
                fn_name,
                "edit->receiver_number and receiver_version go with receiver_type",
            ))
        }
        None => {}
    }
    let number = text("edit->antenna_number", raw.antenna_number)?;
    match text("edit->antenna_type", raw.antenna_type)? {
        Some(kind) => edit = edit.antenna(&number.unwrap_or_default(), &kind),
        None if number.is_some() => {
            return Err(extra_invalid_arg(
                fn_name,
                "edit->antenna_number goes with antenna_type",
            ))
        }
        None => {}
    }
    if raw.has_antenna_height_m {
        edit = edit.antenna_height_m(raw.antenna_height_m);
    }
    if raw.has_antenna_eccentricity_en_m {
        let [east, north] = raw.antenna_eccentricity_en_m;
        edit = edit.antenna_eccentricity_en_m(east, north);
    }
    if raw.has_approx_position_m {
        edit = edit.approx_position_m(raw.approx_position_m);
    }
    Ok(edit)
}

/// The memory of the texts of an edit.
unsafe fn header_edit_ranges(edit: *const SidereonRinexObsHeaderEdit) -> Vec<crate::ByteRange> {
    edit.as_ref().map_or_else(Vec::new, |edit| {
        crate::text_ranges(
            MAX_HEADER_TEXT_BYTES,
            [
                edit.marker_name,
                edit.marker_number,
                edit.marker_type,
                edit.observer,
                edit.agency,
                edit.receiver_type,
                edit.receiver_number,
                edit.receiver_version,
                edit.antenna_type,
                edit.antenna_number,
            ],
        )
        .to_vec()
    })
}

/// Change the header of an observation file. Every value is checked first: one that the
/// format cannot hold refuses the call, and nothing changes. An edit that states nothing is
/// refused.
///
/// `*out_changes` receives the fields that were changed; release it with
/// sidereon_rinex_obs_header_changes_free. It is empty when every value was the same
/// before. sidereon_rinex_obs_to_rinex_text writes the file.
///
/// Safety: `obs` is a live handle that no other thread uses during the call; `edit` points
/// to a SidereonRinexObsHeaderEdit with live texts; `out_changes` points to a
/// SidereonRinexObsHeaderChanges*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rinex_obs_edit_header(
    obs: *mut SidereonRinexObs,
    edit: *const SidereonRinexObsHeaderEdit,
    out_changes: *mut *mut SidereonRinexObsHeaderChanges,
) -> SidereonStatus {
    const OP: &str = "sidereon_rinex_obs_edit_header";
    clear_outputs!([out_changes], [obs, edit], [header_edit_ranges(edit)]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_changes, OP, "out_changes"));
        let obs = c_try!(require_mut(obs, OP, "obs"));
        let edit = c_try!(header_edit_from_c(
            OP,
            c_try!(require_ref(edit, OP, "edit"))
        ));
        if edit == ObsHeaderEdit::new() {
            return extra_invalid_arg(OP, "edit states no change");
        }
        match edit.apply(&mut obs.inner.header) {
            Ok(inner) => {
                write_boxed_handle(out, SidereonRinexObsHeaderChanges { inner });
                SidereonStatus::Ok
            }
            Err(err) => extra_invalid_arg(OP, err),
        }
    })
}

/// Number of changed header fields.
///
/// Safety: `changes` is a live handle; `out_count` points to a size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rinex_obs_header_changes_count(
    changes: *const SidereonRinexObsHeaderChanges,
    out_count: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_rinex_obs_header_changes_count";
    clear_outputs!([out_count], [changes]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_count, OP, "out_count"));
        *out = c_try!(require_ref(changes, OP, "changes")).inner.len();
        SidereonStatus::Ok
    })
}

/// Copy a text of change `index`, not null-terminated. `part` is a
/// SidereonRinexObsHeaderChangeText value. `*out_present` is false for a value that was
/// not there and for a change without a warning.
///
/// Safety: `changes` is a live handle; `out_present` points to a bool; `out` points to
/// `len` bytes or is NULL when `len` is 0; `out_written` and `out_required` point to size_t
/// values.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_rinex_obs_header_changes_text(
    changes: *const SidereonRinexObsHeaderChanges,
    index: usize,
    part: u32,
    out_present: *mut bool,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_rinex_obs_header_changes_text";
    clear_outputs!([out_present, out_written, out_required; out => len], [changes]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        use SidereonRinexObsHeaderChangeText as T;
        c_try!(init_copy_counts(OP, out_written, out_required));
        let out_present = c_try!(require_out(out_present, OP, "out_present"));
        let changes = c_try!(require_ref(changes, OP, "changes"));
        let change = c_try!(item_at(OP, &changes.inner, index));
        let text = match part {
            x if x == T::Field as u32 => Some(change.field),
            x if x == T::OldValue as u32 => change.old_value.as_deref(),
            x if x == T::NewValue as u32 => change.new_value.as_deref(),
            x if x == T::Warning as u32 => change.warning.as_deref(),
            other => return extra_invalid_arg(OP, format!("unknown text {other}")),
        };
        let bytes = text.unwrap_or_default().as_bytes();
        let status = write_list(OP, bytes, out, len, out_written, out_required);
        *out_present = text.is_some() && status == SidereonStatus::Ok;
        status
    })
}

/// Release the changes of a header. NULL is ignored.
///
/// Safety: `changes` is a handle from sidereon_rinex_obs_edit_header or NULL.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rinex_obs_header_changes_free(
    changes: *mut SidereonRinexObsHeaderChanges,
) {
    free_boxed(changes);
}

/// The multipath combination of one band in metres, from its pseudorange and phase and the
/// phase of a second band, all in metres. It has the bias of the ambiguities, which
/// sidereon_multipath_arc_rms_m takes out with the mean of an arc.
///
/// Values that are not finite, frequencies that are not positive and equal frequencies are
/// refused.
///
/// Safety: `out_multipath_m` points to a double.
#[no_mangle]
pub unsafe extern "C" fn sidereon_multipath_combination_m(
    pseudorange_m: f64,
    phase_m: f64,
    other_phase_m: f64,
    frequency_hz: f64,
    other_frequency_hz: f64,
    out_multipath_m: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_multipath_combination_m";
    clear_outputs!([out_multipath_m], []);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_multipath_m, OP, "out_multipath_m"));
        let ranges = [pseudorange_m, phase_m, other_phase_m];
        if !ranges.iter().all(|value| value.is_finite()) {
            return extra_invalid_arg(OP, "the ranges must be finite");
        }
        let frequencies = [frequency_hz, other_frequency_hz];
        if !frequencies
            .iter()
            .all(|value| value.is_finite() && *value > 0.0)
        {
            return extra_invalid_arg(OP, "the frequencies must be positive");
        }
        if frequency_hz * frequency_hz == other_frequency_hz * other_frequency_hz {
            return extra_invalid_arg(OP, "the frequencies must differ");
        }
        let value = sidereon_core::observation_qc::mp_combination(
            pseudorange_m,
            phase_m,
            other_phase_m,
            frequency_hz,
            other_frequency_hz,
        );
        if !value.is_finite() {
            return extra_invalid_arg(OP, "the frequencies give no combination");
        }
        *out = value;
        SidereonStatus::Ok
    })
}

/// Root mean square in metres of the multipath of one arc after its mean is taken out. The
/// phase of the arc must be without a cycle slip. An empty arc is refused.
///
/// Safety: `multipath_m` points to `count` doubles; `out_rms_m` points to a double.
#[no_mangle]
pub unsafe extern "C" fn sidereon_multipath_arc_rms_m(
    multipath_m: *const f64,
    count: usize,
    out_rms_m: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_multipath_arc_rms_m";
    clear_outputs!([out_rms_m], [multipath_m => count]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_rms_m, OP, "out_rms_m"));
        let series = c_try!(require_filled_slice(multipath_m, count, OP, "multipath_m"));
        if !series.iter().all(|value| value.is_finite()) {
            return extra_invalid_arg(OP, "multipath_m must be finite");
        }
        let rms = sidereon_core::observation_qc::arc_multipath_rms(series);
        if !rms.is_finite() {
            return extra_invalid_arg(OP, "multipath_m is too large");
        }
        *out = rms;
        SidereonStatus::Ok
    })
}

/// Read a compressed observation file as records.
///
/// Safety: `data` points to `len` readable bytes; `out_stream` points to a
/// SidereonCrinexStream*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_crinex_stream_parse(
    data: *const u8,
    len: usize,
    out_stream: *mut *mut SidereonCrinexStream,
) -> SidereonStatus {
    const OP: &str = "sidereon_crinex_stream_parse";
    clear_outputs!([out_stream], [data => len]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_stream, OP, "out_stream"));
        let bytes = c_try!(require_slice(data, len, OP, "data"));
        let Ok(text) = str::from_utf8(bytes) else {
            set_last_error(format!("{OP}: data is not valid UTF-8"));
            return SidereonStatus::InvalidToken;
        };
        match parse_stream(text) {
            Ok(inner) => {
                write_boxed_handle(out, SidereonCrinexStream { inner, made: false });
                SidereonStatus::Ok
            }
            Err(err) => extra_invalid_arg(OP, err),
        }
    })
}

/// Start a compressed file without epochs. `version` is a SidereonCrinexVersion value and
/// `header` the RINEX header, whose last line is END OF HEADER.
///
/// Safety: `header` points to `len` readable bytes; `out_stream` points to a
/// SidereonCrinexStream*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_crinex_stream_new(
    version: u32,
    header: *const u8,
    len: usize,
    out_stream: *mut *mut SidereonCrinexStream,
) -> SidereonStatus {
    const OP: &str = "sidereon_crinex_stream_new";
    clear_outputs!([out_stream], [header => len]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_stream, OP, "out_stream"));
        let version = match version {
            x if x == SidereonCrinexVersion::V1 as u32 => CrinexVersion::V1,
            x if x == SidereonCrinexVersion::V3 as u32 => CrinexVersion::V3,
            other => return extra_invalid_arg(OP, format!("unknown CRINEX version {other}")),
        };
        let bytes = c_try!(require_slice(header, len, OP, "header"));
        let Ok(text) = str::from_utf8(bytes) else {
            set_last_error(format!("{OP}: header is not valid UTF-8"));
            return SidereonStatus::InvalidToken;
        };
        let stream = SidereonCrinexStream {
            inner: ObsStream {
                version,
                header: text.lines().map(str::to_owned).collect(),
                epochs: Vec::new(),
            },
            made: true,
        };
        c_try!(stream_text(OP, &stream));
        write_boxed_handle(out, stream);
        SidereonStatus::Ok
    })
}

/// The compressed text. The records of a caller are read back, so that a stream which the
/// format cannot hold is refused instead of written.
fn stream_text(fn_name: &str, stream: &SidereonCrinexStream) -> Result<String, SidereonStatus> {
    let text = encode_stream(&stream.inner);
    if stream.made && read_back(fn_name, &text)? != stream.inner {
        return Err(extra_invalid_arg(
            fn_name,
            "the format cannot hold these records",
        ));
    }
    Ok(text)
}

fn read_back(fn_name: &str, text: &str) -> Result<ObsStream, SidereonStatus> {
    parse_stream(text).map_err(|err| extra_invalid_arg(fn_name, err))
}

/// `record` without the blanks at the end of its flags, which say nothing.
fn without_end_blanks(mut record: EpochRecord) -> EpochRecord {
    if let EpochRecord::Obs(epoch) = &mut record {
        for sat in &mut epoch.sats {
            sat.flags.truncate(sat.flags.trim_end_matches(' ').len());
        }
    }
    record
}

/// Add `record` as the format holds it, if it holds it whole. The events before it are
/// written with it, because one can change the observation codes.
fn push_record(
    fn_name: &str,
    stream: &mut SidereonCrinexStream,
    record: EpochRecord,
) -> SidereonStatus {
    let mut epochs: Vec<_> = stream
        .inner
        .epochs
        .iter()
        .filter(|epoch| matches!(epoch, EpochRecord::Event { .. }))
        .cloned()
        .collect();
    epochs.push(record.clone());
    let count = epochs.len();
    let text = encode_stream(&ObsStream {
        version: stream.inner.version,
        header: stream.inner.header.clone(),
        epochs,
    });
    let mut back = c_try!(read_back(fn_name, &text)).epochs;
    let held = back.pop().filter(|held| {
        back.len() + 1 == count && without_end_blanks(held.clone()) == without_end_blanks(record)
    });
    let Some(held) = held else {
        return extra_invalid_arg(fn_name, "the format cannot hold this record");
    };
    stream.inner.epochs.push(held);
    stream.made = true;
    SidereonStatus::Ok
}

/// Add an epoch with observations. `epoch_line` is the epoch line of the RINEX file with
/// the satellites after it, as sidereon_crinex_stream_epoch_line copies it. A record that
/// the format cannot hold, or that disagrees with the epoch line, is refused and the stream
/// stays as it was.
///
/// `clock` is NULL without a receiver clock offset and `picoseconds` NULL without
/// picoseconds, which are five digits.
///
/// Safety: `stream` is a live handle that no other thread uses during the call;
/// `epoch_line` is a null-terminated string; `clock` is NULL or points to an integer;
/// `picoseconds` is NULL or a null-terminated string; `satellites` points to
/// `satellite_count` entries with live texts and values or is NULL when it is 0.
#[no_mangle]
pub unsafe extern "C" fn sidereon_crinex_stream_push_epoch(
    stream: *mut SidereonCrinexStream,
    epoch_line: *const c_char,
    clock: *const i64,
    picoseconds: *const c_char,
    satellites: *const SidereonCrinexSatelliteRecord,
    satellite_count: usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_crinex_stream_push_epoch";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let stream = c_try!(require_mut(stream, OP, "stream"));
        let descriptor = c_try!(parse_bounded_c_string(
            OP,
            "epoch_line",
            epoch_line,
            MAX_CRINEX_LINE_BYTES
        ));
        let picoseconds = if picoseconds.is_null() {
            None
        } else {
            Some(c_try!(parse_bounded_c_string(
                OP,
                "picoseconds",
                picoseconds,
                CRINEX_PICOSECONDS_C_BYTES - 1
            )))
        };
        let rows = c_try!(require_slice(satellites, satellite_count, OP, "satellites"));
        let mut sats = Vec::with_capacity(rows.len());
        for row in rows {
            let sv = c_try!(parse_bounded_c_string(
                OP,
                "satellites.satellite",
                row.satellite,
                CRINEX_SATELLITE_C_BYTES - 1
            ));
            let values = c_try!(require_slice(
                row.values,
                row.value_count,
                OP,
                "satellites.values"
            ));
            let flags = if row.flags.is_null() {
                String::new()
            } else {
                c_try!(parse_bounded_c_string(
                    OP,
                    "satellites.flags",
                    row.flags,
                    MAX_CRINEX_LINE_BYTES
                ))
            };
            let width = 2 * values.len();
            if flags.len() > width {
                return extra_invalid_arg(OP, "satellites.flags has more than two for each value");
            }
            sats.push(SatRecord {
                sv,
                values: values
                    .iter()
                    .map(|value| value.has_value.then_some(value.milli))
                    .collect(),
                flags,
            });
        }
        push_record(
            OP,
            stream,
            EpochRecord::Obs(CrinexObsEpoch {
                descriptor,
                clock: clock.as_ref().copied(),
                picoseconds,
                sats,
            }),
        )
    })
}

/// Add an event: its epoch line and the lines after it, header records or comments. An
/// event that the format cannot hold is refused and the stream stays as it was.
///
/// Safety: `stream` is a live handle that no other thread uses during the call;
/// `epoch_line` is a null-terminated string; `lines` points to `line_count` null-terminated
/// strings or is NULL when it is 0.
#[no_mangle]
pub unsafe extern "C" fn sidereon_crinex_stream_push_event(
    stream: *mut SidereonCrinexStream,
    epoch_line: *const c_char,
    lines: *const *const c_char,
    line_count: usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_crinex_stream_push_event";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let stream = c_try!(require_mut(stream, OP, "stream"));
        let descriptor = c_try!(parse_bounded_c_string(
            OP,
            "epoch_line",
            epoch_line,
            MAX_CRINEX_LINE_BYTES
        ));
        let mut texts = Vec::new();
        for &line in c_try!(require_slice(lines, line_count, OP, "lines")) {
            texts.push(c_try!(parse_bounded_c_string(
                OP,
                "lines",
                line,
                MAX_CRINEX_LINE_BYTES
            )));
        }
        push_record(
            OP,
            stream,
            EpochRecord::Event {
                descriptor,
                lines: texts,
            },
        )
    })
}

/// Read the version and the size of a compressed file.
///
/// Safety: `stream` is a live handle; `out` points to a SidereonCrinexStreamInfo.
#[no_mangle]
pub unsafe extern "C" fn sidereon_crinex_stream_info(
    stream: *const SidereonCrinexStream,
    out: *mut SidereonCrinexStreamInfo,
) -> SidereonStatus {
    const OP: &str = "sidereon_crinex_stream_info";
    clear_outputs!([out], [stream]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        let stream = &c_try!(require_ref(stream, OP, "stream")).inner;
        *out = SidereonCrinexStreamInfo {
            version: match stream.version {
                CrinexVersion::V1 => SidereonCrinexVersion::V1,
                CrinexVersion::V3 => SidereonCrinexVersion::V3,
            } as u32,
            header_line_count: stream.header.len(),
            epoch_count: stream.epochs.len(),
        };
        SidereonStatus::Ok
    })
}

/// Copy line `line_index` of the RINEX header, not null-terminated.
///
/// Safety: `stream` is a live handle; `out` points to `len` bytes or is NULL when `len` is
/// 0; `out_written` and `out_required` point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_crinex_stream_header_line(
    stream: *const SidereonCrinexStream,
    line_index: usize,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_crinex_stream_header_line";
    clear_outputs!([out_written, out_required; out => len], [stream]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let stream = c_try!(require_ref(stream, OP, "stream"));
        let line = c_try!(item_at(OP, &stream.inner.header, line_index));
        write_list(OP, line.as_bytes(), out, len, out_written, out_required)
    })
}

/// Read epoch `epoch_index`.
///
/// Safety: `stream` is a live handle; `out` points to a SidereonCrinexEpoch.
#[no_mangle]
pub unsafe extern "C" fn sidereon_crinex_stream_epoch(
    stream: *const SidereonCrinexStream,
    epoch_index: usize,
    out: *mut SidereonCrinexEpoch,
) -> SidereonStatus {
    const OP: &str = "sidereon_crinex_stream_epoch";
    clear_outputs!([out], [stream]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        let stream = c_try!(require_ref(stream, OP, "stream"));
        *out = match c_try!(item_at(OP, &stream.inner.epochs, epoch_index)) {
            EpochRecord::Obs(epoch) => SidereonCrinexEpoch {
                is_event: false,
                epoch_line_len: epoch.descriptor.len(),
                event_line_count: 0,
                satellite_count: epoch.sats.len(),
                has_clock: epoch.clock.is_some(),
                clock: epoch.clock.unwrap_or(0),
                has_picoseconds: epoch.picoseconds.is_some(),
                picoseconds: fixed_c_chars(epoch.picoseconds.as_deref().unwrap_or_default()),
            },
            EpochRecord::Event { descriptor, lines } => SidereonCrinexEpoch {
                is_event: true,
                epoch_line_len: descriptor.len(),
                event_line_count: lines.len(),
                satellite_count: 0,
                has_clock: false,
                clock: 0,
                has_picoseconds: false,
                picoseconds: [0; CRINEX_PICOSECONDS_C_BYTES],
            },
        };
        SidereonStatus::Ok
    })
}

/// Copy a line of epoch `epoch_index`, not null-terminated: the epoch line for
/// `line_index` 0, and from 1 the lines of an event.
///
/// Safety: `stream` is a live handle; `out` points to `len` bytes or is NULL when `len` is
/// 0; `out_written` and `out_required` point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_crinex_stream_epoch_line(
    stream: *const SidereonCrinexStream,
    epoch_index: usize,
    line_index: usize,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_crinex_stream_epoch_line";
    clear_outputs!([out_written, out_required; out => len], [stream]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let stream = c_try!(require_ref(stream, OP, "stream"));
        let (first, rest) = match c_try!(item_at(OP, &stream.inner.epochs, epoch_index)) {
            EpochRecord::Obs(epoch) => (&epoch.descriptor, &[][..]),
            EpochRecord::Event { descriptor, lines } => (descriptor, &lines[..]),
        };
        let line = match line_index.checked_sub(1) {
            None => first,
            Some(index) => c_try!(item_at(OP, rest, index)),
        };
        write_list(OP, line.as_bytes(), out, len, out_written, out_required)
    })
}

unsafe fn stream_satellite<'a>(
    fn_name: &str,
    stream: *const SidereonCrinexStream,
    epoch_index: usize,
    satellite_index: usize,
) -> Result<&'a SatRecord, SidereonStatus> {
    let stream: &'a SidereonCrinexStream = require_ref(stream, fn_name, "stream")?;
    match item_at(fn_name, &stream.inner.epochs, epoch_index)? {
        EpochRecord::Obs(epoch) => item_at(fn_name, &epoch.sats, satellite_index),
        EpochRecord::Event { .. } => Err(extra_invalid_arg(fn_name, "the epoch is an event")),
    }
}

/// Read satellite `satellite_index` of an epoch, in the order of the epoch line.
///
/// Safety: `stream` is a live handle; `out` points to a SidereonCrinexSatellite.
#[no_mangle]
pub unsafe extern "C" fn sidereon_crinex_stream_satellite(
    stream: *const SidereonCrinexStream,
    epoch_index: usize,
    satellite_index: usize,
    out: *mut SidereonCrinexSatellite,
) -> SidereonStatus {
    const OP: &str = "sidereon_crinex_stream_satellite";
    clear_outputs!([out], [stream]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        let sat = c_try!(stream_satellite(OP, stream, epoch_index, satellite_index));
        *out = SidereonCrinexSatellite {
            satellite: fixed_c_chars(&sat.sv),
            value_count: sat.values.len(),
            flags_len: sat.flags.len(),
        };
        SidereonStatus::Ok
    })
}

/// Copy the values of a satellite in the order of the codes of the header.
///
/// Safety: `stream` is a live handle; `out` points to `len` entries or is NULL when `len`
/// is 0; `out_written` and `out_required` point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_crinex_stream_values(
    stream: *const SidereonCrinexStream,
    epoch_index: usize,
    satellite_index: usize,
    out: *mut SidereonCrinexValue,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_crinex_stream_values";
    clear_outputs!([out_written, out_required; out => len], [stream]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let sat = c_try!(stream_satellite(OP, stream, epoch_index, satellite_index));
        let rows: Vec<_> = sat
            .values
            .iter()
            .map(|value| SidereonCrinexValue {
                has_value: value.is_some(),
                milli: value.unwrap_or(0),
            })
            .collect();
        write_list(OP, &rows, out, len, out_written, out_required)
    })
}

/// Copy the loss-of-lock and signal-strength digits of a satellite, two for each value and
/// blank where there is none, not null-terminated.
///
/// Safety: `stream` is a live handle; `out` points to `len` bytes or is NULL when `len` is
/// 0; `out_written` and `out_required` point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_crinex_stream_flags(
    stream: *const SidereonCrinexStream,
    epoch_index: usize,
    satellite_index: usize,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_crinex_stream_flags";
    clear_outputs!([out_written, out_required; out => len], [stream]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let sat = c_try!(stream_satellite(OP, stream, epoch_index, satellite_index));
        write_list(
            OP,
            sat.flags.as_bytes(),
            out,
            len,
            out_written,
            out_required,
        )
    })
}

/// Write the records as a compressed file, not null-terminated. Every epoch starts new
/// differences, so the bytes differ from those of the file that was read, and
/// sidereon_crinex_decode gives the same RINEX text for both.
///
/// Safety: `stream` is a live handle; `out` points to `len` bytes or is NULL when `len` is
/// 0; `out_written` and `out_required` point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_crinex_stream_to_text(
    stream: *const SidereonCrinexStream,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_crinex_stream_to_text";
    clear_outputs!([out_written, out_required; out => len], [stream]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let stream = c_try!(require_ref(stream, OP, "stream"));
        let text = c_try!(stream_text(OP, stream));
        write_list(OP, text.as_bytes(), out, len, out_written, out_required)
    })
}

/// Release a compressed file. NULL is ignored.
///
/// Safety: `stream` is a handle from sidereon_crinex_stream_parse or
/// sidereon_crinex_stream_new, or NULL.
#[no_mangle]
pub unsafe extern "C" fn sidereon_crinex_stream_free(stream: *mut SidereonCrinexStream) {
    free_boxed(stream);
}
