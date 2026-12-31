//! SBAS logs with every line accounted for, messages read under a policy, the options of a
//! correction store, the parts of the error budget and the error model from a store.

use super::*;
use crate::broadcast_records::item_at;
use crate::geometry_source::write_list;
use crate::sbas::{map_sbas_error, sbas_wire_form_from_c};
use crate::sbas_pl::{
    airborne_model_from_c, degradation_params_from_c, map_sbas_pl_error, protection_ranges,
    sbas_protection_geometry_from_c, sbas_sis_error_from_c,
};
use sidereon_core::sbas::{
    parse_ems_log, parse_rtklib_log, SbasDeparture, SbasIgpUnavailableReason, SbasLineRefusal,
    SbasLog, SbasLogOptions, SbasPolicy, SbasSkippedLineKind,
};

/// How an SBAS reader or writer treats a departure from the format.
#[repr(u32)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonSbasPolicy {
    /// Refuse the first departure.
    Strict = 0,
    /// Read or write through it and record it.
    Lenient = 1,
}

/// Kind of a departure from the SBAS format.
#[repr(u32)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonSbasDepartureKind {
    /// The first eight bits are no SBAS preamble; `preamble` has them.
    UnrecognizedPreamble = 0,
    /// The type that a log states differs from the type in the message;
    /// `declared_message_type` and `carried_message_type` have both.
    DeclaredMessageType = 1,
    /// A departure this interface has no name for.
    Unknown = 999,
}

/// A departure that was read or written through. Values that do not belong to `kind` are
/// zero.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSbasDeparture {
    /// SidereonSbasDepartureKind value.
    pub kind: u32,
    /// Line of the log, from 1; zero for a single block.
    pub line: usize,
    /// First eight bits of the message.
    pub preamble: u8,
    /// Message type that the log states.
    pub declared_message_type: u8,
    /// Message type in the message.
    pub carried_message_type: u8,
}

/// How an SBAS log is read. All zeros: the strict policy and no reference week.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSbasLogOptions {
    /// SidereonSbasPolicy value.
    pub policy: u32,
    /// Whether `reference_week` is read.
    pub has_reference_week: bool,
    /// A whole GPS week near the time of the log. It gives the whole week of a NovAtel
    /// OEM3 $FRMA line, which writes ten bits of it.
    pub reference_week: u32,
}

/// Why a line of an SBAS log holds no record.
#[repr(u32)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonSbasSkippedLineKind {
    /// Only blanks.
    Blank = 0,
    /// A comment.
    Comment = 1,
    /// Text such as a heading.
    NonRecord = 2,
}

/// A line of an SBAS log that holds no record.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSbasSkippedLine {
    /// Line of the log, from 1.
    pub line: usize,
    /// SidereonSbasSkippedLineKind value.
    pub kind: u32,
}

/// Why a record line of an SBAS log was not read.
#[repr(u32)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonSbasLineRefusalKind {
    /// The week has ten bits and SidereonSbasLogOptions::reference_week is not stated;
    /// `week` has them.
    AmbiguousWeek = 0,
    /// The checksum is not that of the line; `written_checksum` and `computed_checksum`
    /// have both.
    ChecksumMismatch = 1,
    /// A reason this interface has no name for.
    Unknown = 999,
}

/// A record line of an SBAS log that was not read. Values that do not belong to `kind` are
/// zero.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSbasRefusedLine {
    /// Line of the log, from 1.
    pub line: usize,
    /// SidereonSbasLineRefusalKind value.
    pub kind: u32,
    /// Week as written.
    pub week: u32,
    /// Whether the checksum of the line reads as a number.
    pub has_written_checksum: bool,
    /// Checksum as written.
    pub written_checksum: u32,
    /// Checksum of the text of the line.
    pub computed_checksum: u32,
}

/// Options of a correction store. All zeros give the store of sidereon_sbas_store_new.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSbasStoreOptions {
    /// Whether a satellite is corrected with its fast or its long-term correction alone
    /// where the other is missing. Without it such a satellite has no SBAS state.
    pub allow_partial: bool,
    /// Whether `max_staleness_s` is read. Without it a corrected state takes fast
    /// corrections for 30 s and long-term corrections for 1800 s; ionospheric grids, the
    /// navigation of geostationary satellites and the fast corrections of
    /// sidereon_sbas_error_model_from_store hold for 360 s.
    pub has_max_staleness: bool,
    /// Greatest age of every correction in seconds.
    pub max_staleness_s: f64,
}

/// Why a grid point cannot be used.
#[repr(u32)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonSbasIgpUnavailableReason {
    /// The delay is 511: do not use.
    DoNotUse = 0,
    /// The GIVE indicator is 15: not monitored.
    NotMonitored = 1,
}

/// A grid point that its latest message makes unusable.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSbasUnavailableIgp {
    /// Latitude in degrees.
    pub lat_deg: f64,
    /// Longitude in degrees.
    pub lon_deg: f64,
    /// Vertical delay as sent, nine bits.
    pub vertical_delay: u16,
    /// GIVE indicator as sent.
    pub givei: u8,
    /// SidereonSbasIgpUnavailableReason value.
    pub reason: u32,
}

fn policy_from_c(fn_name: &str, policy: u32) -> Result<SbasPolicy, SidereonStatus> {
    match policy {
        x if x == SidereonSbasPolicy::Strict as u32 => Ok(SbasPolicy::Strict),
        x if x == SidereonSbasPolicy::Lenient as u32 => Ok(SbasPolicy::Lenient),
        other => Err(extra_invalid_arg(
            fn_name,
            format!("unknown SBAS policy {other}"),
        )),
    }
}

fn departure_to_c(line: usize, departure: &SbasDeparture) -> SidereonSbasDeparture {
    let mut out = SidereonSbasDeparture {
        kind: SidereonSbasDepartureKind::Unknown as u32,
        line,
        preamble: 0,
        declared_message_type: 0,
        carried_message_type: 0,
    };
    match departure {
        SbasDeparture::UnrecognizedPreamble { preamble } => {
            out.kind = SidereonSbasDepartureKind::UnrecognizedPreamble as u32;
            out.preamble = *preamble;
        }
        SbasDeparture::DeclaredMessageType { declared, carried } => {
            out.kind = SidereonSbasDepartureKind::DeclaredMessageType as u32;
            out.declared_message_type = *declared;
            out.carried_message_type = *carried;
        }
        _ => {}
    }
    out
}

/// sidereon_sbas_block_decode under `policy`, a SidereonSbasPolicy value.
/// SIDEREON_SBAS_POLICY_LENIENT reads a block with an unknown preamble;
/// sidereon_sbas_block_departures lists it. A wrong length or CRC is refused under both.
///
/// Safety: `bytes` points to `len` readable bytes; `out_block` points to a
/// SidereonSbasBlock*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_block_decode_with_policy(
    bytes: *const u8,
    len: usize,
    form: u32,
    policy: u32,
    out_block: *mut *mut SidereonSbasBlock,
) -> SidereonStatus {
    const OP: &str = "sidereon_sbas_block_decode_with_policy";
    clear_outputs!([out_block], [bytes => len]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_block, OP, "out_block"));
        let bytes = c_try!(require_slice(bytes, len, OP, "bytes"));
        let form = c_try!(sbas_wire_form_from_c(OP, form));
        let policy = c_try!(policy_from_c(OP, policy));
        match SbasBlock::decode_with_policy(bytes, form, policy) {
            Ok((inner, departures)) => {
                write_boxed_handle(out, SidereonSbasBlock { inner, departures });
                SidereonStatus::Ok
            }
            Err(err) => map_sbas_error(OP, err),
        }
    })
}

/// Copy the departures that a block was read through; none for one read under the strict
/// policy.
///
/// Safety: `block` is a live handle; `out` points to `len` entries or is NULL when `len`
/// is 0; `out_written` and `out_required` point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_block_departures(
    block: *const SidereonSbasBlock,
    out: *mut SidereonSbasDeparture,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_sbas_block_departures";
    clear_outputs!([out_written, out_required; out => len], [block]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let block = c_try!(require_ref(block, OP, "block"));
        let rows: Vec<_> = block
            .departures
            .iter()
            .map(|departure| departure_to_c(0, departure))
            .collect();
        write_list(OP, &rows, out, len, out_written, out_required)
    })
}

/// sidereon_sbas_block_encode under `policy`, a SidereonSbasPolicy value. A block that was
/// read through a departure is written back as it was under
/// SIDEREON_SBAS_POLICY_LENIENT.
///
/// Safety: as for sidereon_sbas_block_encode.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_block_encode_with_policy(
    block: *const SidereonSbasBlock,
    policy: u32,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_sbas_block_encode_with_policy";
    clear_outputs!([out_written, out_required; out => len], [block]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        crate::rtcm::clear_rtcm_typed_error();
        c_try!(init_copy_counts(OP, out_written, out_required));
        let block = c_try!(require_ref(block, OP, "block"));
        let policy = c_try!(policy_from_c(OP, policy));
        match block.inner.encode_with_policy(policy) {
            Ok((bytes, _)) => write_list(OP, &bytes, out, len, out_written, out_required),
            Err(err) => {
                crate::rtcm::record_rtcm_typed_error(&err);
                extra_invalid_arg(OP, err)
            }
        }
    })
}

/// Position in metres and clock offset in seconds of a geostationary satellite at
/// `t_j2000_s`, seconds since J2000 in GPS time, from the state that its navigation
/// message gives (sidereon_sbas_store_geo_nav).
///
/// Safety: `state` points to a SidereonSbasGeoState; `out_position_ecef_m` points to 3
/// doubles and `out_clock_s` to one.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_geo_state_at(
    state: *const SidereonSbasGeoState,
    t_j2000_s: f64,
    out_position_ecef_m: *mut f64,
    out_clock_s: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_sbas_geo_state_at";
    clear_outputs!([out_clock_s, out_position_ecef_m => 3], [state]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out_position = c_try!(require_out_f64_array::<3>(
            out_position_ecef_m,
            OP,
            "out_position_ecef_m"
        ));
        let out_clock = c_try!(require_out(out_clock_s, OP, "out_clock_s"));
        let state = c_try!(require_ref(state, OP, "state"));
        let (position, clock) = SbasGeoState {
            position_ecef_m: state.position_ecef_m,
            velocity_ecef_m_s: state.velocity_ecef_m_s,
            acceleration_ecef_m_s2: state.acceleration_ecef_m_s2,
            clock_offset_s: state.clock_offset_s,
            clock_drift_s_s: state.clock_drift_s_s,
            t0_j2000_s: state.t0_j2000_s,
            // The accuracy index does not enter the position or the clock.
            ura_index: 0,
        }
        .state_at(t_j2000_s);
        if !position
            .iter()
            .chain([&clock])
            .all(|value| value.is_finite())
        {
            return extra_invalid_arg(OP, "state and t_j2000_s give no finite position and clock");
        }
        *out_position = position;
        *out_clock = clock;
        SidereonStatus::Ok
    })
}

/// Read an EMS log. sidereon_sbas_log_blocks_item reads the records of `*out_blocks`,
/// sidereon_sbas_log_blocks_skipped_lines the lines without one,
/// sidereon_sbas_log_blocks_refused_lines the records that were not read and
/// sidereon_sbas_log_blocks_departures what the lenient policy read through. Every line is
/// in one of the first three. A record whose fields do not read fails the call.
///
/// `options` may be NULL for the strict policy without a reference week.
///
/// Safety: `data` points to `len` readable bytes; `options` is NULL or points to a
/// SidereonSbasLogOptions; `out_blocks` points to a SidereonSbasLogBlocks*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_read_ems_log(
    data: *const u8,
    len: usize,
    options: *const SidereonSbasLogOptions,
    out_blocks: *mut *mut SidereonSbasLogBlocks,
) -> SidereonStatus {
    clear_outputs!([out_blocks], [data => len, options]);
    read_log(
        "sidereon_sbas_read_ems_log",
        data,
        len,
        options,
        out_blocks,
        parse_ems_log,
    )
}

/// Read an RTKLIB SBAS log. See sidereon_sbas_read_ems_log for the options and the result.
///
/// Safety: as for sidereon_sbas_read_ems_log.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_read_rtklib_log(
    data: *const u8,
    len: usize,
    options: *const SidereonSbasLogOptions,
    out_blocks: *mut *mut SidereonSbasLogBlocks,
) -> SidereonStatus {
    clear_outputs!([out_blocks], [data => len, options]);
    read_log(
        "sidereon_sbas_read_rtklib_log",
        data,
        len,
        options,
        out_blocks,
        parse_rtklib_log,
    )
}

unsafe fn read_log(
    fn_name: &str,
    data: *const u8,
    len: usize,
    options: *const SidereonSbasLogOptions,
    out_blocks: *mut *mut SidereonSbasLogBlocks,
    read: fn(&str, SbasLogOptions) -> sidereon_core::Result<SbasLog>,
) -> SidereonStatus {
    ffi_boundary(fn_name, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_blocks, fn_name, "out_blocks"));
        let bytes = c_try!(require_slice(data, len, fn_name, "data"));
        let mut core = SbasLogOptions::default();
        if let Some(options) = options.as_ref() {
            core.policy = c_try!(policy_from_c(fn_name, options.policy));
            core.reference_week = options.has_reference_week.then_some(options.reference_week);
        }
        let Ok(text) = str::from_utf8(bytes) else {
            set_last_error(format!("{fn_name}: data is not valid UTF-8"));
            return SidereonStatus::InvalidToken;
        };
        match read(text, core) {
            Ok(mut log) => {
                let blocks = std::mem::take(&mut log.blocks);
                let lines = Some(log);
                write_boxed_handle(out, SidereonSbasLogBlocks { blocks, lines });
                SidereonStatus::Ok
            }
            Err(err) => extra_invalid_arg(fn_name, err),
        }
    })
}

unsafe fn log_lines<'a>(
    fn_name: &str,
    blocks: *const SidereonSbasLogBlocks,
) -> Result<&'a SbasLog, SidereonStatus> {
    let blocks = require_ref(blocks, fn_name, "blocks")?;
    blocks.lines.as_ref().ok_or_else(|| {
        extra_invalid_arg(
            fn_name,
            "the records were read without their lines; read the log with sidereon_sbas_read_ems_log or sidereon_sbas_read_rtklib_log",
        )
    })
}

/// Copy the lines of a log that hold no record. Records from
/// sidereon_parse_sbas_ems_lines or sidereon_parse_sbas_rtklib_lines, which keep no lines,
/// are refused.
///
/// Safety: `blocks` is a live handle; `out` points to `len` entries or is NULL when `len`
/// is 0; `out_written` and `out_required` point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_log_blocks_skipped_lines(
    blocks: *const SidereonSbasLogBlocks,
    out: *mut SidereonSbasSkippedLine,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_sbas_log_blocks_skipped_lines";
    clear_outputs!([out_written, out_required; out => len], [blocks]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let rows: Vec<_> = c_try!(log_lines(OP, blocks))
            .skipped_lines
            .iter()
            .map(|skipped| SidereonSbasSkippedLine {
                line: skipped.line,
                kind: match skipped.kind {
                    SbasSkippedLineKind::Blank => SidereonSbasSkippedLineKind::Blank,
                    SbasSkippedLineKind::Comment => SidereonSbasSkippedLineKind::Comment,
                    SbasSkippedLineKind::NonRecord => SidereonSbasSkippedLineKind::NonRecord,
                } as u32,
            })
            .collect();
        write_list(OP, &rows, out, len, out_written, out_required)
    })
}

/// Copy the record lines of a log that were not read, with the reason. See
/// sidereon_sbas_log_blocks_skipped_lines for the records that are refused.
///
/// Safety: as for sidereon_sbas_log_blocks_skipped_lines.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_log_blocks_refused_lines(
    blocks: *const SidereonSbasLogBlocks,
    out: *mut SidereonSbasRefusedLine,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_sbas_log_blocks_refused_lines";
    clear_outputs!([out_written, out_required; out => len], [blocks]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let rows: Vec<_> = c_try!(log_lines(OP, blocks))
            .refused_lines
            .iter()
            .map(|refused| {
                let mut row = SidereonSbasRefusedLine {
                    line: refused.line,
                    kind: SidereonSbasLineRefusalKind::Unknown as u32,
                    week: 0,
                    has_written_checksum: false,
                    written_checksum: 0,
                    computed_checksum: 0,
                };
                match refused.reason {
                    SbasLineRefusal::AmbiguousWeek { week } => {
                        row.kind = SidereonSbasLineRefusalKind::AmbiguousWeek as u32;
                        row.week = week;
                    }
                    SbasLineRefusal::ChecksumMismatch { written, computed } => {
                        row.kind = SidereonSbasLineRefusalKind::ChecksumMismatch as u32;
                        row.has_written_checksum = written.is_some();
                        row.written_checksum = written.unwrap_or(0);
                        row.computed_checksum = computed;
                    }
                    _ => {}
                }
                row
            })
            .collect();
        write_list(OP, &rows, out, len, out_written, out_required)
    })
}

/// Copy the departures that the lenient policy read through, with their lines. See
/// sidereon_sbas_log_blocks_skipped_lines for the records that are refused.
///
/// Safety: as for sidereon_sbas_log_blocks_skipped_lines.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_log_blocks_departures(
    blocks: *const SidereonSbasLogBlocks,
    out: *mut SidereonSbasDeparture,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_sbas_log_blocks_departures";
    clear_outputs!([out_written, out_required; out => len], [blocks]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let rows: Vec<_> = c_try!(log_lines(OP, blocks))
            .departures
            .iter()
            .map(|found| departure_to_c(found.line, &found.departure))
            .collect();
        write_list(OP, &rows, out, len, out_written, out_required)
    })
}

/// Make an empty correction store with options. The options hold for every use of the
/// store: corrected states, position solves and sidereon_sbas_error_model_from_store.
///
/// Safety: `options` points to a SidereonSbasStoreOptions; `out_store` points to a
/// SidereonSbasCorrectionStore*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_store_new_with_options(
    options: *const SidereonSbasStoreOptions,
    out_store: *mut *mut SidereonSbasCorrectionStore,
) -> SidereonStatus {
    const OP: &str = "sidereon_sbas_store_new_with_options";
    clear_outputs!([out_store], [options]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_store, OP, "out_store"));
        let options = c_try!(require_ref(options, OP, "options"));
        let mut inner = SbasCorrectionStore::new().allow_partial(options.allow_partial);
        if options.has_max_staleness {
            let limit = options.max_staleness_s;
            if !(limit.is_finite() && limit >= 0.0) {
                return extra_invalid_arg(
                    OP,
                    "options->max_staleness_s must be finite and not negative",
                );
            }
            inner = inner.with_policy(StalenessPolicy::seconds(limit));
        }
        write_boxed_handle(out, SidereonSbasCorrectionStore { inner });
        SidereonStatus::Ok
    })
}

/// Variance in square metres behind a UDRE indicator, 0 to 13. `*out_present` is false
/// for 14, not monitored, and 15, do not use. A greater value is refused.
///
/// Safety: `out_present` points to a bool and `out_variance_m2` to a double.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_udre_variance_m2(
    udrei: u8,
    out_present: *mut bool,
    out_variance_m2: *mut f64,
) -> SidereonStatus {
    indicator_variance(
        "sidereon_sbas_udre_variance_m2",
        "udrei",
        udrei,
        sidereon_core::sbas::udre_variance_m2_for_udrei,
        out_present,
        out_variance_m2,
    )
}

/// Variance in square metres behind a GIVE indicator, 0 to 14. `*out_present` is false
/// for 15, not monitored. A greater value is refused.
///
/// Safety: `out_present` points to a bool and `out_variance_m2` to a double.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_give_variance_m2(
    givei: u8,
    out_present: *mut bool,
    out_variance_m2: *mut f64,
) -> SidereonStatus {
    indicator_variance(
        "sidereon_sbas_give_variance_m2",
        "givei",
        givei,
        sidereon_core::sbas::give_variance_m2_for_givei,
        out_present,
        out_variance_m2,
    )
}

unsafe fn indicator_variance(
    fn_name: &str,
    field: &str,
    indicator: u8,
    variance: fn(u8) -> Option<f64>,
    out_present: *mut bool,
    out_variance_m2: *mut f64,
) -> SidereonStatus {
    clear_outputs!([out_present, out_variance_m2], []);
    ffi_boundary(fn_name, SidereonStatus::Panic, || {
        let out_present = c_try!(require_out(out_present, fn_name, "out_present"));
        let out_variance = c_try!(require_out(out_variance_m2, fn_name, "out_variance_m2"));
        if indicator > 15 {
            return extra_invalid_arg(fn_name, format!("{field} {indicator} is above 15"));
        }
        let value = variance(indicator);
        *out_present = value.is_some();
        *out_variance = value.unwrap_or(0.0);
        SidereonStatus::Ok
    })
}

/// One-sigma multipath error in metres of an airborne receiver at an elevation in radians.
/// sidereon_sbas_airborne_sigma_air_m adds the noise of the receiver.
///
/// Safety: `out_sigma_m` points to a double.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_sigma_air_multipath_m(
    elevation_rad: f64,
    out_sigma_m: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_sbas_sigma_air_multipath_m";
    clear_outputs!([out_sigma_m], []);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_sigma_m, OP, "out_sigma_m"));
        let sigma = sidereon_core::sbas_pl::sigma_air_multipath_m(elevation_rad);
        *out = c_try!(sigma.ok_or_else(|| extra_invalid_arg(OP, "invalid elevation_rad")));
        SidereonStatus::Ok
    })
}

/// Factor from the vertical to the slant ionospheric delay at an elevation in radians, for
/// the shell of SBAS at 350 km.
///
/// Safety: `out_factor` points to a double.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_obliquity_factor(
    elevation_rad: f64,
    out_factor: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_sbas_obliquity_factor";
    clear_outputs!([out_factor], []);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_factor, OP, "out_factor"));
        let factor = sidereon_core::sbas_pl::sbas_obliquity_factor(elevation_rad);
        *out = c_try!(factor.ok_or_else(|| extra_invalid_arg(OP, "invalid elevation_rad")));
        SidereonStatus::Ok
    })
}

/// Range variance in square metres of one row of an error model, the sum of the squares of
/// its four parts. A row with a negative or non-finite part, or of zero, is refused.
///
/// Safety: `row` points to a SidereonSbasSisError; `out_variance_m2` points to a double.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_sis_error_variance_m2(
    row: *const SidereonSbasSisError,
    out_variance_m2: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_sbas_sis_error_variance_m2";
    clear_outputs!([out_variance_m2], [row]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_variance_m2, OP, "out_variance_m2"));
        let row = c_try!(require_ref(row, OP, "row"));
        let variance = c_try!(sbas_sis_error_from_c(OP, row)).variance_m2();
        *out = c_try!(variance.ok_or_else(|| extra_invalid_arg(OP, "invalid row")));
        SidereonStatus::Ok
    })
}

/// Copy the grid points that their latest message makes unusable. The other points are
/// those of sidereon_sbas_iono_grid_igps.
///
/// Safety: `grid` is a live handle; `out` points to `len` entries or is NULL when `len` is
/// 0; `out_written` and `out_required` point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_iono_grid_unavailable_igps(
    grid: *const SidereonSbasIonoGrid,
    out: *mut SidereonSbasUnavailableIgp,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_sbas_iono_grid_unavailable_igps";
    clear_outputs!([out_written, out_required; out => len], [grid]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let rows: Vec<_> = c_try!(require_ref(grid, OP, "grid"))
            .inner
            .unavailable_igps()
            .iter()
            .map(|point| SidereonSbasUnavailableIgp {
                lat_deg: point.lat_deg,
                lon_deg: point.lon_deg,
                vertical_delay: point.vertical_delay,
                givei: point.givei,
                reason: match point.reason {
                    SbasIgpUnavailableReason::DoNotUse => {
                        SidereonSbasIgpUnavailableReason::DoNotUse
                    }
                    SbasIgpUnavailableReason::NotMonitored => {
                        SidereonSbasIgpUnavailableReason::NotMonitored
                    }
                } as u32,
            })
            .collect();
        write_list(OP, &rows, out, len, out_written, out_required)
    })
}

/// GIVE variance in square metres of the vertical delay at a pierce point, interpolated
/// from the grid points that ICAO Annex 10 (Volume I, Appendix B, 3.5.5.5.4) and DO-229
/// select from the IGP mask. `sidereon_sbas_iono_grid_slant_delay_m` takes the same points
/// and weights.
///
/// `*out_present` is false where no points are selected, where a selected point is "do not
/// use" or had no delay so far, where a selected point is not monitored and the other three
/// cannot be used, and where a point that is used has no GIVE variance.
///
/// Safety: `grid` is a live handle; `out_present` points to a bool and `out_variance_m2`
/// to a double.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_iono_grid_variance_at_ipp_m2(
    grid: *const SidereonSbasIonoGrid,
    lat_deg: f64,
    lon_deg: f64,
    out_present: *mut bool,
    out_variance_m2: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_sbas_iono_grid_variance_at_ipp_m2";
    clear_outputs!([out_present, out_variance_m2], [grid]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out_present = c_try!(require_out(out_present, OP, "out_present"));
        let out_variance = c_try!(require_out(out_variance_m2, OP, "out_variance_m2"));
        let grid = c_try!(require_ref(grid, OP, "grid"));
        if !(lat_deg.abs() <= 90.0 && lon_deg.is_finite()) {
            return extra_invalid_arg(OP, "lat_deg must be within 90 degrees and lon_deg finite");
        }
        let variance = grid.inner.variance_at_ipp(lat_deg, lon_deg);
        *out_present = variance.is_some();
        *out_variance = variance.unwrap_or(0.0);
        SidereonStatus::Ok
    })
}

/// The error model of a geometry from the corrections of one geostationary satellite at
/// `epoch_j2000_s`, seconds since J2000 in GPS time. It has one row for each row of the
/// geometry in the same order; `sat_id` of a row is the pointer that the geometry has, so
/// the rows can go into a SidereonSbasErrorModel while that text stays in place.
///
/// The call is refused with SIDEREON_STATUS_INVALID_ARGUMENT and
/// SIDEREON_SBAS_PL_ERROR_INVALID_ERROR_MODEL when a satellite has no fresh fast correction,
/// is not monitored or not to be used, or has no GIVE variance at its pierce point, for
/// example where a selected grid point is "do not use". The same is returned for invalid
/// terms in `degradation`: `delta_udre` has to be positive, the other terms non-negative,
/// all finite. To tell the two apart, check the terms before the call; those of
/// `sidereon_sbas_degradation_params_default` and `_none` are valid.
///
/// The ionospheric sigma comes from the grid points and weights of
/// `sidereon_sbas_iono_grid_slant_delay_m`, with `eps_iono_m` added to the GIVE sigma of
/// each point first, times the obliquity factor at the height of the receiver. That of a
/// GLONASS satellite is multiplied by 1.0384, the squared ratio of the highest GLONASS L1
/// carrier, 1605.375 MHz, to that of GPS, since the store does not hold the channel.
///
/// Safety: `store` is a live handle; `geo_sat_id` is a null-terminated string; `geometry`,
/// `airborne` and `degradation` point to their structures; `out_rows` points to `len`
/// entries or is NULL when `len` is 0; the other outputs point to writable values.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_sbas_error_model_from_store(
    store: *const SidereonSbasCorrectionStore,
    geo_sat_id: *const c_char,
    geometry: *const SidereonSbasProtectionGeometry,
    airborne: *const SidereonAirborneModel,
    epoch_j2000_s: f64,
    degradation: *const SidereonDegradationParams,
    out_rows: *mut SidereonSbasSisError,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
    out_error: *mut SidereonSbasPlError,
) -> SidereonStatus {
    const OP: &str = "sidereon_sbas_error_model_from_store";
    clear_outputs!(
        [out_written, out_required, out_error; out_rows => len],
        [store, geometry, airborne, degradation],
        [
            protection_ranges(geometry, ptr::null()),
            crate::text_ranges(crate::MAX_SATELLITE_TOKEN_BYTES, [geo_sat_id])
        ]
    );
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let out_error = c_try!(require_out(out_error, OP, "out_error"));
        let store = c_try!(require_ref(store, OP, "store"));
        let geo = c_try!(parse_satellite_token(OP, geo_sat_id));
        let geometry = c_try!(require_ref(geometry, OP, "geometry"));
        let airborne = airborne_model_from_c(c_try!(require_ref(airborne, OP, "airborne")));
        let degradation =
            degradation_params_from_c(c_try!(require_ref(degradation, OP, "degradation")));
        let stated = c_try!(require_filled_slice(
            geometry.rows,
            geometry.row_count,
            OP,
            "geometry.rows"
        ));
        let model = match CoreSbasErrorModel::from_store(
            &store.inner,
            geo,
            &c_try!(sbas_protection_geometry_from_c(OP, geometry)),
            &airborne,
            epoch_j2000_s,
            &degradation,
        ) {
            Ok(model) => model,
            Err(err) => return map_sbas_pl_error(OP, err, &mut *out_error),
        };
        let mut rows = Vec::with_capacity(model.rows.len());
        for (index, row) in model.rows.iter().enumerate() {
            rows.push(SidereonSbasSisError {
                sat_id: c_try!(item_at(OP, stated, index)).sat_id,
                sigma_flt_m: row.sigma_flt_m,
                sigma_uire_m: row.sigma_uire_m,
                sigma_air_m: row.sigma_air_m,
                sigma_tropo_m: row.sigma_tropo_m,
            });
        }
        c_try!(copy_prefix_to_c(
            OP,
            "out_rows",
            &rows,
            out_rows,
            len,
            out_written,
            out_required
        ));
        SidereonStatus::Ok
    })
}
