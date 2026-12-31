use super::*;

// --- SBAS decode, correction store, and corrected broadcast source ----------

pub struct SidereonSbasBlock {
    pub(crate) inner: SbasBlock,
    pub(crate) departures: Vec<sidereon_core::sbas::SbasDeparture>,
}

/// An owned SBAS ionospheric grid (`sidereon_core::sbas::SbasIonoGrid`).
/// Create with `sidereon_sbas_store_iono_grid` or `sidereon_sbas_iono_grid_from_igps`
/// and release with `sidereon_sbas_iono_grid_free`.
pub struct SidereonSbasIonoGrid {
    pub(crate) inner: sidereon_core::sbas::SbasIonoGrid,
}

/// One timestamped SBAS text-log block. The payload bytes are owned by the
/// parent `SidereonSbasLogBlocks` handle and copied with its bytes accessor.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSbasLogBlock {
    /// SBAS satellite token.
    pub sat_id: SidereonSatelliteToken,
    /// GPST week and time of week of the logged block.
    pub epoch: SidereonGnssWeekTow,
    /// Wire form of the payload.
    pub form: SidereonSbasWireForm,
    /// Number of payload bytes available through the bytes accessor.
    pub byte_count: usize,
    /// Whether the log line stated a message type (the EMS message-type field,
    /// the fourth RTKLIB header field, or the NovAtel OEM4 message ID).
    pub has_declared_message_type: bool,
    /// The message type the log line stated, when present. The type the bytes
    /// carry can differ from it.
    pub declared_message_type: u8,
    /// Whether the payload carries a message type.
    pub has_message_type: bool,
    /// The message type the payload bytes carry, when present.
    pub message_type: u8,
}

/// Owned timestamped SBAS text-log blocks returned by the EMS or RTKLIB
/// parsers. Payloads remain valid until this handle is freed.
pub struct SidereonSbasLogBlocks {
    pub(crate) blocks: Vec<sidereon_core::sbas::SbasLogBlock>,
    /// The other lines of the log, where the reader kept them. Its own blocks are empty.
    pub(crate) lines: Option<sidereon_core::sbas::SbasLog>,
}

/// Map an SBAS broadcast PRN to its canonical GNSS satellite-id token.
/// Delegates to `sidereon_core::sbas::sbas_prn_to_sat`. The output is the
/// non-null-terminated token bytes (for example, `S20`) written with the
/// variable-length output contract. If the core has no mapping, the call
/// succeeds with zero required and written bytes.
///
/// Safety: out must point to len writable bytes or be NULL when len is zero;
/// out_written and out_required must point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_prn_to_satellite_id(
    broadcast_prn: u16,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], []);
    ffi_boundary(
        "sidereon_sbas_prn_to_satellite_id",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_sbas_prn_to_satellite_id",
                out_written,
                out_required
            ));
            let satellite_id = sidereon_core::sbas::sbas_prn_to_sat(broadcast_prn);
            let token = satellite_id
                .map(|satellite_id| satellite_id.to_string())
                .unwrap_or_default();
            c_try!(copy_prefix_to_c(
                "sidereon_sbas_prn_to_satellite_id",
                "out",
                token.as_bytes(),
                out,
                len,
                out_written,
                out_required,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Map an SBAS satellite-id token (`S20`..`S58`) to its broadcast PRN
/// (120..158). Delegates to `sidereon_core::sbas::sat_to_sbas_prn`.
/// *out_present is false, with *out_prn 0, for a token of another
/// constellation and for an SBAS slot outside 20..58: `S01`, `S19`, `S59` and
/// `S99` are valid satellite tokens but name no broadcast PRN.
///
/// Safety: sat_id is a null-terminated satellite token; out_prn points to a
/// uint16_t; out_present points to a bool.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_id_to_sbas_prn(
    sat_id: *const c_char,
    out_prn: *mut u16,
    out_present: *mut bool,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_satellite_id_to_sbas_prn";
    ffi_boundary(FN_NAME, SidereonStatus::Panic, || {
        if !out_prn.is_null() {
            *out_prn = 0;
        }
        if !out_present.is_null() {
            *out_present = false;
        }
        let out_prn = c_try!(require_out(out_prn, FN_NAME, "out_prn"));
        let out_present = c_try!(require_out(out_present, FN_NAME, "out_present"));
        let sat = c_try!(parse_satellite_token(FN_NAME, sat_id));
        if let Some(prn) = sidereon_core::sbas::sat_to_sbas_prn(sat) {
            *out_prn = prn;
            *out_present = true;
        }
        SidereonStatus::Ok
    })
}

/// Parse comma-delimited EMS SBAS text-log lines. This is a text parser and
/// does not perform binary SBAS message decoding. Lines are read under the
/// strict policy with default options: a record line whose fields cannot be
/// read at known positions, or whose checksum differs, fails the call. Blank
/// and comment lines are passed over.
///
/// Safety: data points to len readable bytes; out_blocks points to an owned
/// list handle slot.
#[no_mangle]
pub unsafe extern "C" fn sidereon_parse_sbas_ems_lines(
    data: *const u8,
    len: usize,
    out_blocks: *mut *mut SidereonSbasLogBlocks,
) -> SidereonStatus {
    clear_outputs!([out_blocks], [data => len]);
    parse_sbas_log_lines(
        "sidereon_parse_sbas_ems_lines",
        data,
        len,
        out_blocks,
        sidereon_core::sbas::parse_ems_lines,
    )
}

/// Parse RTKLIB SBAS text-log lines. This is a text parser and does not
/// perform binary SBAS message decoding. Lines are read under the strict
/// policy with default options: a record line whose fields cannot be read at
/// known positions, or whose checksum differs, fails the call. Blank and
/// comment lines are passed over.
///
/// Safety: data points to len readable bytes; out_blocks points to an owned
/// list handle slot.
#[no_mangle]
pub unsafe extern "C" fn sidereon_parse_sbas_rtklib_lines(
    data: *const u8,
    len: usize,
    out_blocks: *mut *mut SidereonSbasLogBlocks,
) -> SidereonStatus {
    clear_outputs!([out_blocks], [data => len]);
    parse_sbas_log_lines(
        "sidereon_parse_sbas_rtklib_lines",
        data,
        len,
        out_blocks,
        sidereon_core::sbas::parse_rtklib_lines,
    )
}

unsafe fn parse_sbas_log_lines(
    fn_name: &str,
    data: *const u8,
    len: usize,
    out_blocks: *mut *mut SidereonSbasLogBlocks,
    parser: fn(&str) -> sidereon_core::Result<Vec<sidereon_core::sbas::SbasLogBlock>>,
) -> SidereonStatus {
    ffi_boundary(fn_name, SidereonStatus::Panic, || {
        let out_blocks = c_try!(require_out(out_blocks, fn_name, "out_blocks"));
        *out_blocks = ptr::null_mut();
        let bytes = c_try!(require_slice(data, len, fn_name, "data"));
        let text = match str::from_utf8(bytes) {
            Ok(text) => text,
            Err(_) => {
                set_last_error(format!("{fn_name}: data is not valid UTF-8"));
                return SidereonStatus::InvalidToken;
            }
        };
        let blocks = match parser(text) {
            Ok(blocks) => blocks,
            Err(err) => {
                set_last_error(format!("{fn_name}: {err}"));
                return SidereonStatus::InvalidArgument;
            }
        };
        write_boxed_handle(
            out_blocks,
            SidereonSbasLogBlocks {
                blocks,
                lines: None,
            },
        );
        SidereonStatus::Ok
    })
}

/// Release an SBAS text-log block list. Passing NULL is a no-op.
///
/// Safety: blocks is NULL or a live handle returned by an SBAS line parser.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_log_blocks_free(blocks: *mut SidereonSbasLogBlocks) {
    free_boxed(blocks);
}

/// Write the number of SBAS text-log blocks.
///
/// Safety: blocks is a live handle; out_count points to a size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_log_blocks_count(
    blocks: *const SidereonSbasLogBlocks,
    out_count: *mut usize,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_sbas_log_blocks_count",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out_count,
                "sidereon_sbas_log_blocks_count",
                "out_count"
            ));
            *out = 0;
            let blocks = c_try!(require_ref(
                blocks,
                "sidereon_sbas_log_blocks_count",
                "blocks"
            ));
            *out = blocks.blocks.len();
            SidereonStatus::Ok
        },
    )
}

/// Copy one SBAS text-log block's metadata by deterministic input order.
///
/// Safety: blocks is a live handle; out_block points to a writable metadata
/// value.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_log_blocks_item(
    blocks: *const SidereonSbasLogBlocks,
    index: usize,
    out_block: *mut SidereonSbasLogBlock,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_sbas_log_blocks_item",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out_block,
                "sidereon_sbas_log_blocks_item",
                "out_block"
            ));
            *out = empty_sbas_log_block();
            let blocks = c_try!(require_ref(
                blocks,
                "sidereon_sbas_log_blocks_item",
                "blocks"
            ));
            let Some(block) = blocks.blocks.get(index) else {
                set_last_error(format!(
                    "sidereon_sbas_log_blocks_item: index {index} out of range"
                ));
                return SidereonStatus::InvalidArgument;
            };
            *out = sbas_log_block_to_c(block);
            SidereonStatus::Ok
        },
    )
}

/// Copy one SBAS text-log payload using the standard variable-output contract.
///
/// Safety: blocks is a live handle; out points to len writable bytes or is NULL
/// when len is zero; the count pointers point to writable size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_log_blocks_bytes(
    blocks: *const SidereonSbasLogBlocks,
    index: usize,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [blocks]);
    ffi_boundary(
        "sidereon_sbas_log_blocks_bytes",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_sbas_log_blocks_bytes",
                out_written,
                out_required
            ));
            let blocks = c_try!(require_ref(
                blocks,
                "sidereon_sbas_log_blocks_bytes",
                "blocks"
            ));
            let Some(block) = blocks.blocks.get(index) else {
                set_last_error(format!(
                    "sidereon_sbas_log_blocks_bytes: index {index} out of range"
                ));
                return SidereonStatus::InvalidArgument;
            };
            c_try!(copy_prefix_to_c(
                "sidereon_sbas_log_blocks_bytes",
                "out",
                &block.bytes,
                out,
                len,
                out_written,
                out_required,
            ));
            SidereonStatus::Ok
        },
    )
}

fn sbas_log_block_to_c(block: &sidereon_core::sbas::SbasLogBlock) -> SidereonSbasLogBlock {
    SidereonSbasLogBlock {
        sat_id: satellite_token(block.satellite_id),
        epoch: SidereonGnssWeekTow {
            system: time_scale_to_c_code(block.epoch.system),
            week: block.epoch.week,
            tow_s: block.epoch.tow_s,
        },
        form: match block.form {
            SbasWireForm::Framed250 => SidereonSbasWireForm::Framed250,
            SbasWireForm::Body226 => SidereonSbasWireForm::Body226,
        },
        byte_count: block.bytes.len(),
        has_declared_message_type: block.declared_message_type.is_some(),
        declared_message_type: block.declared_message_type.unwrap_or(0),
        has_message_type: block.message_type().is_some(),
        message_type: block.message_type().unwrap_or(0),
    }
}

pub(crate) fn empty_sbas_log_block() -> SidereonSbasLogBlock {
    SidereonSbasLogBlock {
        sat_id: satellite_token_from_text(""),
        epoch: SidereonGnssWeekTow {
            system: SidereonTimeScale::Gpst as u32,
            week: 0,
            tow_s: 0.0,
        },
        form: SidereonSbasWireForm::Body226,
        byte_count: 0,
        has_declared_message_type: false,
        declared_message_type: 0,
        has_message_type: false,
        message_type: 0,
    }
}

pub struct SidereonSbasCorrectionStore {
    pub(crate) inner: SbasCorrectionStore,
}

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonSbasWireForm {
    Framed250 = 0,
    Body226 = 1,
}

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonSbasMessageKind {
    DoNotUse = 0,
    PrnMask = 1,
    FastCorrections = 2,
    Integrity = 3,
    FastDegradation = 4,
    GeoNav = 5,
    NetworkTime = 6,
    GeoAlmanac = 7,
    IgpMask = 8,
    MixedCorrections = 9,
    LongTermCorrections = 10,
    IonoDelays = 11,
    Unsupported = 12,
}

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonSbasSolveMode {
    MixedAugmentation = 0,
    SbasOnly = 1,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSbasMessageInfo {
    pub form: SidereonSbasWireForm,
    pub kind: SidereonSbasMessageKind,
    pub message_type: u8,
    pub preamble: u8,
    pub fast_count: usize,
    pub long_term_count: usize,
    pub iono_delay_count: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSbasFastCorrection {
    pub prc_m: f64,
    pub rrc_m_s: f64,
    pub udrei: u8,
    pub t_of_j2000_s: f64,
    pub iodf: u8,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSbasLongTermCorrection {
    pub iode: u8,
    pub delta_ecef_m: [f64; 3],
    pub delta_ecef_rate_m_s: [f64; 3],
    pub delta_af0_s: f64,
    pub delta_af1_s_s: f64,
    pub t0_j2000_s: f64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSbasGeoState {
    pub position_ecef_m: [f64; 3],
    pub velocity_ecef_m_s: [f64; 3],
    pub acceleration_ecef_m_s2: [f64; 3],
    pub clock_offset_s: f64,
    pub clock_drift_s_s: f64,
    pub t0_j2000_s: f64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSbasIgp {
    pub lat_deg: f64,
    pub lon_deg: f64,
    pub vertical_delay_m: f64,
    pub has_give_variance_m2: bool,
    pub give_variance_m2: f64,
}

/// SBAS ionospheric grid point with its reference epoch (`SbasIgp`).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSbasIgpV2 {
    /// Grid latitude, longitude, vertical delay, and optional GIVE variance.
    pub base: SidereonSbasIgp,
    /// Reference epoch of this IGP, seconds since J2000.
    pub t0_j2000_s: f64,
}

/// Decoded SBAS PRN mask message payload.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSbasPrnMask {
    /// SBAS preamble byte.
    pub preamble: u8,
    /// IODP value.
    pub iodp: u8,
    /// PRN mask bits in SBAS broadcast order.
    pub mask: [bool; 210],
}

/// Decoded SBAS fast-correction message payload.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSbasRawFastCorrections {
    /// SBAS preamble byte.
    pub preamble: u8,
    /// Message type, 2 through 5.
    pub message_type: u8,
    /// IODF value.
    pub iodf: u8,
    /// IODP value.
    pub iodp: u8,
    /// Raw pseudorange correction fields.
    pub prc: [i16; 13],
    /// UDREI values.
    pub udrei: [u8; 13],
}

/// Decoded SBAS integrity message payload.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSbasIntegrity {
    /// SBAS preamble byte.
    pub preamble: u8,
    /// IODF values.
    pub iodf: [u8; 4],
    /// UDREI values.
    pub udrei: [u8; 51],
}

/// Decoded SBAS fast-degradation message payload.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSbasFastDegradation {
    /// SBAS preamble byte.
    pub preamble: u8,
    /// System latency, seconds.
    pub system_latency_s: u8,
    /// IODP value.
    pub iodp: u8,
    /// Degradation indicator values.
    pub ai: [u8; 51],
}

/// Decoded SBAS GEO navigation message payload. Position fields are meters,
/// velocity fields are meters per second, acceleration fields are meters per
/// second squared, and clock fields are seconds or seconds per second.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSbasGeoNavMessage {
    /// SBAS preamble byte.
    pub preamble: u8,
    /// Time of day, seconds.
    pub time_of_day_s: u16,
    /// URA indicator.
    pub ura: u8,
    /// Raw X position, scaled by the core store when ingested.
    pub x_m: i32,
    /// Raw Y position, scaled by the core store when ingested.
    pub y_m: i32,
    /// Raw Z position, scaled by the core store when ingested.
    pub z_m: i32,
    /// Raw X velocity field.
    pub x_rate_m_s: i32,
    /// Raw Y velocity field.
    pub y_rate_m_s: i32,
    /// Raw Z velocity field.
    pub z_rate_m_s: i32,
    /// Raw X acceleration field.
    pub x_accel_m_s2: i16,
    /// Raw Y acceleration field.
    pub y_accel_m_s2: i16,
    /// Raw Z acceleration field.
    pub z_accel_m_s2: i16,
    /// Raw clock offset field.
    pub a_gf0_s: i16,
    /// Raw clock drift field.
    pub a_gf1_s_s: i16,
}

/// Decoded SBAS IGP mask message payload.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSbasIgpMask {
    /// SBAS preamble byte.
    pub preamble: u8,
    /// IGP band number.
    pub band_number: u8,
    /// IODI value.
    pub iodi: u8,
    /// IGP mask bits in SBAS broadcast order.
    pub mask: [bool; 201],
}

/// Decoded fast-correction part of an SBAS mixed-correction message.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSbasMixedFastCorrections {
    /// IODF value.
    pub iodf: u8,
    /// IODP value.
    pub iodp: u8,
    /// SBAS block id.
    pub block_id: u8,
    /// Raw pseudorange correction fields.
    pub prc: [i16; 6],
    /// UDREI values.
    pub udrei: [u8; 6],
}

/// Metadata for one SBAS long-term-correction half.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSbasLongTermHalfInfo {
    /// Whether the half carries velocity-code records.
    pub velocity_code: bool,
    /// IODP value.
    pub iodp: u8,
    /// Number of long-term records in the half.
    pub record_count: usize,
}

/// Decoded SBAS long-term-correction record.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSbasLongTermRecord {
    /// Monitored satellite index within the active PRN mask.
    pub monitored_index: u8,
    /// IODE value.
    pub iode: u8,
    /// Raw X correction field.
    pub delta_x: i32,
    /// Raw Y correction field.
    pub delta_y: i32,
    /// Raw Z correction field.
    pub delta_z: i32,
    /// Raw X-rate correction field.
    pub delta_x_rate: i32,
    /// Raw Y-rate correction field.
    pub delta_y_rate: i32,
    /// Raw Z-rate correction field.
    pub delta_z_rate: i32,
    /// Raw clock-offset correction field.
    pub delta_a_f0: i32,
    /// Raw clock-drift correction field.
    pub delta_a_f1: i32,
    /// Whether time_of_day_s carries a value.
    pub has_time_of_day_s: bool,
    /// Time of day, seconds, when present.
    pub time_of_day_s: u32,
}

/// Decoded SBAS ionospheric grid-point delay.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSbasIgpDelay {
    /// Raw vertical-delay field.
    pub vertical_delay: u16,
    /// GIVEI value.
    pub givei: u8,
}

/// Decoded SBAS ionospheric-delay message payload.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSbasIonoDelays {
    /// SBAS preamble byte.
    pub preamble: u8,
    /// IGP band number.
    pub band_number: u8,
    /// SBAS block id.
    pub block_id: u8,
    /// IODI value.
    pub iodi: u8,
    /// Fifteen decoded grid-point delays.
    pub entries: [SidereonSbasIgpDelay; 15],
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_block_decode(
    bytes: *const u8,
    len: usize,
    form: u32,
    out_block: *mut *mut SidereonSbasBlock,
) -> SidereonStatus {
    ffi_boundary("sidereon_sbas_block_decode", SidereonStatus::Panic, || {
        let out = c_try!(require_out(
            out_block,
            "sidereon_sbas_block_decode",
            "out_block"
        ));
        *out = ptr::null_mut();
        let bytes = c_try!(require_slice(
            bytes,
            len,
            "sidereon_sbas_block_decode",
            "bytes"
        ));
        let form = c_try!(sbas_wire_form_from_c("sidereon_sbas_block_decode", form));
        match SbasBlock::decode(bytes, form) {
            Ok(inner) => {
                write_boxed_handle(
                    out,
                    SidereonSbasBlock {
                        inner,
                        departures: Vec::new(),
                    },
                );
                SidereonStatus::Ok
            }
            Err(err) => map_sbas_error("sidereon_sbas_block_decode", err),
        }
    })
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_block_info(
    block: *const SidereonSbasBlock,
    out_info: *mut SidereonSbasMessageInfo,
) -> SidereonStatus {
    clear_outputs!([out_info], [block]);
    ffi_boundary("sidereon_sbas_block_info", SidereonStatus::Panic, || {
        let out = c_try!(require_out(
            out_info,
            "sidereon_sbas_block_info",
            "out_info"
        ));
        let block = c_try!(require_ref(block, "sidereon_sbas_block_info", "block"));
        *out = sbas_message_info(&block.inner);
        SidereonStatus::Ok
    })
}

/// Read a decoded SBAS PRN mask payload. If the block is not a PRN mask,
/// out_present is false and out_mask is zeroed.
///
/// Safety: block must be a live handle; out_present and out_mask must point to
/// writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_block_prn_mask(
    block: *const SidereonSbasBlock,
    out_present: *mut bool,
    out_mask: *mut SidereonSbasPrnMask,
) -> SidereonStatus {
    clear_outputs!([out_present, out_mask], [block]);
    ffi_boundary(
        "sidereon_sbas_block_prn_mask",
        SidereonStatus::Panic,
        || {
            let out_present = c_try!(require_out(
                out_present,
                "sidereon_sbas_block_prn_mask",
                "out_present"
            ));
            *out_present = false;
            let out = c_try!(require_out(
                out_mask,
                "sidereon_sbas_block_prn_mask",
                "out_mask"
            ));
            *out = SidereonSbasPrnMask {
                preamble: 0,
                iodp: 0,
                mask: [false; 210],
            };
            let block = c_try!(require_ref(block, "sidereon_sbas_block_prn_mask", "block"));
            if let SbasMessage::PrnMask(value) = &block.inner.message {
                *out_present = true;
                *out = sbas_prn_mask_to_c(value);
            }
            SidereonStatus::Ok
        },
    )
}

/// Read a decoded SBAS fast-correction payload. If the block is not a fast
/// correction, out_present is false and out_fast is zeroed.
///
/// Safety: block must be a live handle; out_present and out_fast must point to
/// writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_block_fast_corrections(
    block: *const SidereonSbasBlock,
    out_present: *mut bool,
    out_fast: *mut SidereonSbasRawFastCorrections,
) -> SidereonStatus {
    clear_outputs!([out_present, out_fast], [block]);
    ffi_boundary(
        "sidereon_sbas_block_fast_corrections",
        SidereonStatus::Panic,
        || {
            let out_present = c_try!(require_out(
                out_present,
                "sidereon_sbas_block_fast_corrections",
                "out_present"
            ));
            *out_present = false;
            let out = c_try!(require_out(
                out_fast,
                "sidereon_sbas_block_fast_corrections",
                "out_fast"
            ));
            *out = SidereonSbasRawFastCorrections {
                preamble: 0,
                message_type: 0,
                iodf: 0,
                iodp: 0,
                prc: [0; 13],
                udrei: [0; 13],
            };
            let block = c_try!(require_ref(
                block,
                "sidereon_sbas_block_fast_corrections",
                "block"
            ));
            if let SbasMessage::FastCorrections(value) = &block.inner.message {
                *out_present = true;
                *out = sbas_raw_fast_to_c(value);
            }
            SidereonStatus::Ok
        },
    )
}

/// Read a decoded SBAS integrity payload. If the block is not an integrity
/// message, out_present is false and out_integrity is zeroed.
///
/// Safety: block must be a live handle; out_present and out_integrity must point
/// to writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_block_integrity(
    block: *const SidereonSbasBlock,
    out_present: *mut bool,
    out_integrity: *mut SidereonSbasIntegrity,
) -> SidereonStatus {
    clear_outputs!([out_present, out_integrity], [block]);
    ffi_boundary(
        "sidereon_sbas_block_integrity",
        SidereonStatus::Panic,
        || {
            let out_present = c_try!(require_out(
                out_present,
                "sidereon_sbas_block_integrity",
                "out_present"
            ));
            *out_present = false;
            let out = c_try!(require_out(
                out_integrity,
                "sidereon_sbas_block_integrity",
                "out_integrity"
            ));
            *out = SidereonSbasIntegrity {
                preamble: 0,
                iodf: [0; 4],
                udrei: [0; 51],
            };
            let block = c_try!(require_ref(block, "sidereon_sbas_block_integrity", "block"));
            if let SbasMessage::Integrity(value) = &block.inner.message {
                *out_present = true;
                *out = sbas_integrity_to_c(value);
            }
            SidereonStatus::Ok
        },
    )
}

/// Read a decoded SBAS fast-degradation payload. If the block is not a
/// fast-degradation message, out_present is false and out_degradation is zeroed.
///
/// Safety: block must be a live handle; out_present and out_degradation must
/// point to writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_block_fast_degradation(
    block: *const SidereonSbasBlock,
    out_present: *mut bool,
    out_degradation: *mut SidereonSbasFastDegradation,
) -> SidereonStatus {
    clear_outputs!([out_present, out_degradation], [block]);
    ffi_boundary(
        "sidereon_sbas_block_fast_degradation",
        SidereonStatus::Panic,
        || {
            let out_present = c_try!(require_out(
                out_present,
                "sidereon_sbas_block_fast_degradation",
                "out_present"
            ));
            *out_present = false;
            let out = c_try!(require_out(
                out_degradation,
                "sidereon_sbas_block_fast_degradation",
                "out_degradation"
            ));
            *out = SidereonSbasFastDegradation {
                preamble: 0,
                system_latency_s: 0,
                iodp: 0,
                ai: [0; 51],
            };
            let block = c_try!(require_ref(
                block,
                "sidereon_sbas_block_fast_degradation",
                "block"
            ));
            if let SbasMessage::FastDegradation(value) = &block.inner.message {
                *out_present = true;
                *out = sbas_fast_degradation_to_c(value);
            }
            SidereonStatus::Ok
        },
    )
}

/// Read a decoded SBAS GEO navigation payload. If the block is not a GEO
/// navigation message, out_present is false and out_geo_nav is zeroed.
///
/// Safety: block must be a live handle; out_present and out_geo_nav must point
/// to writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_block_geo_nav(
    block: *const SidereonSbasBlock,
    out_present: *mut bool,
    out_geo_nav: *mut SidereonSbasGeoNavMessage,
) -> SidereonStatus {
    clear_outputs!([out_present, out_geo_nav], [block]);
    ffi_boundary("sidereon_sbas_block_geo_nav", SidereonStatus::Panic, || {
        let out_present = c_try!(require_out(
            out_present,
            "sidereon_sbas_block_geo_nav",
            "out_present"
        ));
        *out_present = false;
        let out = c_try!(require_out(
            out_geo_nav,
            "sidereon_sbas_block_geo_nav",
            "out_geo_nav"
        ));
        *out = SidereonSbasGeoNavMessage {
            preamble: 0,
            time_of_day_s: 0,
            ura: 0,
            x_m: 0,
            y_m: 0,
            z_m: 0,
            x_rate_m_s: 0,
            y_rate_m_s: 0,
            z_rate_m_s: 0,
            x_accel_m_s2: 0,
            y_accel_m_s2: 0,
            z_accel_m_s2: 0,
            a_gf0_s: 0,
            a_gf1_s_s: 0,
        };
        let block = c_try!(require_ref(block, "sidereon_sbas_block_geo_nav", "block"));
        if let SbasMessage::GeoNav(value) = &block.inner.message {
            *out_present = true;
            *out = sbas_geo_nav_message_to_c(value);
        }
        SidereonStatus::Ok
    })
}

/// Read a decoded SBAS IGP mask payload. If the block is not an IGP mask,
/// out_present is false and out_mask is zeroed.
///
/// Safety: block must be a live handle; out_present and out_mask must point to
/// writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_block_igp_mask(
    block: *const SidereonSbasBlock,
    out_present: *mut bool,
    out_mask: *mut SidereonSbasIgpMask,
) -> SidereonStatus {
    clear_outputs!([out_present, out_mask], [block]);
    ffi_boundary(
        "sidereon_sbas_block_igp_mask",
        SidereonStatus::Panic,
        || {
            let out_present = c_try!(require_out(
                out_present,
                "sidereon_sbas_block_igp_mask",
                "out_present"
            ));
            *out_present = false;
            let out = c_try!(require_out(
                out_mask,
                "sidereon_sbas_block_igp_mask",
                "out_mask"
            ));
            *out = SidereonSbasIgpMask {
                preamble: 0,
                band_number: 0,
                iodi: 0,
                mask: [false; 201],
            };
            let block = c_try!(require_ref(block, "sidereon_sbas_block_igp_mask", "block"));
            if let SbasMessage::IgpMask(value) = &block.inner.message {
                *out_present = true;
                *out = sbas_igp_mask_to_c(value);
            }
            SidereonStatus::Ok
        },
    )
}

/// Read the decoded fast-correction part of an SBAS mixed-correction payload.
/// If the block is not mixed corrections, out_present is false and out_fast is
/// zeroed.
///
/// Safety: block must be a live handle; out_present and out_fast must point to
/// writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_block_mixed_fast_corrections(
    block: *const SidereonSbasBlock,
    out_present: *mut bool,
    out_fast: *mut SidereonSbasMixedFastCorrections,
) -> SidereonStatus {
    clear_outputs!([out_present, out_fast], [block]);
    ffi_boundary(
        "sidereon_sbas_block_mixed_fast_corrections",
        SidereonStatus::Panic,
        || {
            let out_present = c_try!(require_out(
                out_present,
                "sidereon_sbas_block_mixed_fast_corrections",
                "out_present"
            ));
            *out_present = false;
            let out = c_try!(require_out(
                out_fast,
                "sidereon_sbas_block_mixed_fast_corrections",
                "out_fast"
            ));
            *out = SidereonSbasMixedFastCorrections {
                iodf: 0,
                iodp: 0,
                block_id: 0,
                prc: [0; 6],
                udrei: [0; 6],
            };
            let block = c_try!(require_ref(
                block,
                "sidereon_sbas_block_mixed_fast_corrections",
                "block"
            ));
            if let SbasMessage::MixedCorrections(value) = &block.inner.message {
                *out_present = true;
                *out = sbas_mixed_fast_to_c(&value.fast);
            }
            SidereonStatus::Ok
        },
    )
}

/// Read long-term half metadata from a long-term or mixed-correction block.
/// Long-term correction blocks have half_index 0 and 1. Mixed correction blocks
/// expose their long-term half at half_index 0.
///
/// Safety: block must be a live handle; out_present and out_info must point to
/// writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_block_long_term_half_info(
    block: *const SidereonSbasBlock,
    half_index: usize,
    out_present: *mut bool,
    out_info: *mut SidereonSbasLongTermHalfInfo,
) -> SidereonStatus {
    clear_outputs!([out_present, out_info], [block]);
    ffi_boundary(
        "sidereon_sbas_block_long_term_half_info",
        SidereonStatus::Panic,
        || {
            let out_present = c_try!(require_out(
                out_present,
                "sidereon_sbas_block_long_term_half_info",
                "out_present"
            ));
            *out_present = false;
            let out = c_try!(require_out(
                out_info,
                "sidereon_sbas_block_long_term_half_info",
                "out_info"
            ));
            *out = SidereonSbasLongTermHalfInfo {
                velocity_code: false,
                iodp: 0,
                record_count: 0,
            };
            let block = c_try!(require_ref(
                block,
                "sidereon_sbas_block_long_term_half_info",
                "block"
            ));
            if let Some(half) = sbas_long_half_for_index(&block.inner.message, half_index) {
                *out_present = true;
                *out = sbas_long_half_to_c(half);
            }
            SidereonStatus::Ok
        },
    )
}

/// Copy decoded long-term records from one long-term half. Uses the
/// variable-length output contract.
///
/// Safety: block must be a live handle; out points to len
/// SidereonSbasLongTermRecord entries or NULL when len is 0; out_written and
/// out_required point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_block_long_term_records(
    block: *const SidereonSbasBlock,
    half_index: usize,
    out: *mut SidereonSbasLongTermRecord,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [block]);
    ffi_boundary(
        "sidereon_sbas_block_long_term_records",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_sbas_block_long_term_records",
                out_written,
                out_required
            ));
            let block = c_try!(require_ref(
                block,
                "sidereon_sbas_block_long_term_records",
                "block"
            ));
            let records: Vec<SidereonSbasLongTermRecord> =
                sbas_long_half_for_index(&block.inner.message, half_index)
                    .map(|half| half.records.iter().map(sbas_long_record_to_c).collect())
                    .unwrap_or_default();
            c_try!(copy_prefix_to_c(
                "sidereon_sbas_block_long_term_records",
                "out",
                &records,
                out,
                len,
                out_written,
                out_required,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Read a decoded SBAS ionospheric-delay payload. If the block is not an
/// ionospheric-delay message, out_present is false and out_delays is zeroed.
///
/// Safety: block must be a live handle; out_present and out_delays must point to
/// writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_block_iono_delays(
    block: *const SidereonSbasBlock,
    out_present: *mut bool,
    out_delays: *mut SidereonSbasIonoDelays,
) -> SidereonStatus {
    clear_outputs!([out_present, out_delays], [block]);
    ffi_boundary(
        "sidereon_sbas_block_iono_delays",
        SidereonStatus::Panic,
        || {
            let out_present = c_try!(require_out(
                out_present,
                "sidereon_sbas_block_iono_delays",
                "out_present"
            ));
            *out_present = false;
            let out = c_try!(require_out(
                out_delays,
                "sidereon_sbas_block_iono_delays",
                "out_delays"
            ));
            *out = SidereonSbasIonoDelays {
                preamble: 0,
                band_number: 0,
                block_id: 0,
                iodi: 0,
                entries: [SidereonSbasIgpDelay {
                    vertical_delay: 0,
                    givei: 0,
                }; 15],
            };
            let block = c_try!(require_ref(
                block,
                "sidereon_sbas_block_iono_delays",
                "block"
            ));
            if let SbasMessage::IonoDelays(value) = &block.inner.message {
                *out_present = true;
                *out = sbas_iono_delays_to_c(value);
            }
            SidereonStatus::Ok
        },
    )
}

/// Copy raw 212-bit message data bytes for DoNotUse, NetworkTime, GeoAlmanac,
/// and unsupported SBAS message blocks. Other decoded message kinds return zero
/// required bytes.
///
/// Safety: block must be a live handle; out points to len writable bytes or NULL
/// when len is 0; out_written and out_required point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_block_raw_data(
    block: *const SidereonSbasBlock,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [block]);
    ffi_boundary(
        "sidereon_sbas_block_raw_data",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_sbas_block_raw_data",
                out_written,
                out_required
            ));
            let block = c_try!(require_ref(block, "sidereon_sbas_block_raw_data", "block"));
            let data = sbas_raw_data(&block.inner.message).unwrap_or(&[]);
            c_try!(copy_prefix_to_c(
                "sidereon_sbas_block_raw_data",
                "out",
                data,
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
pub unsafe extern "C" fn sidereon_sbas_block_encode(
    block: *const SidereonSbasBlock,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [block]);
    ffi_boundary("sidereon_sbas_block_encode", SidereonStatus::Panic, || {
        crate::rtcm::clear_rtcm_typed_error();
        c_try!(init_copy_counts(
            "sidereon_sbas_block_encode",
            out_written,
            out_required
        ));
        let block = c_try!(require_ref(block, "sidereon_sbas_block_encode", "block"));
        let bytes = match block.inner.encode() {
            Ok(bytes) => bytes,
            Err(err) => {
                crate::rtcm::record_rtcm_typed_error(&err);
                set_last_error(format!("sidereon_sbas_block_encode: {err}"));
                return SidereonStatus::InvalidArgument;
            }
        };
        c_try!(copy_prefix_to_c(
            "sidereon_sbas_block_encode",
            "out",
            &bytes,
            out,
            len,
            out_written,
            out_required,
        ));
        SidereonStatus::Ok
    })
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_block_free(block: *mut SidereonSbasBlock) {
    free_boxed(block);
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_store_new(
    out_store: *mut *mut SidereonSbasCorrectionStore,
) -> SidereonStatus {
    clear_outputs!([out_store], []);
    ffi_boundary("sidereon_sbas_store_new", SidereonStatus::Panic, || {
        let out = c_try!(require_out(
            out_store,
            "sidereon_sbas_store_new",
            "out_store"
        ));
        *out = ptr::null_mut();
        write_boxed_handle(
            out,
            SidereonSbasCorrectionStore {
                inner: SbasCorrectionStore::new(),
            },
        );
        SidereonStatus::Ok
    })
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_store_ingest(
    store: *mut SidereonSbasCorrectionStore,
    block: *const SidereonSbasBlock,
    geo_sat_id: *const c_char,
    epoch: *const SidereonGnssWeekTow,
) -> SidereonStatus {
    ffi_boundary("sidereon_sbas_store_ingest", SidereonStatus::Panic, || {
        let store = c_try!(require_mut(store, "sidereon_sbas_store_ingest", "store"));
        let block = c_try!(require_ref(block, "sidereon_sbas_store_ingest", "block"));
        let geo = c_try!(parse_satellite_token(
            "sidereon_sbas_store_ingest",
            geo_sat_id
        ));
        let epoch = c_try!(require_ref(epoch, "sidereon_sbas_store_ingest", "epoch"));
        let epoch = c_try!(gnss_week_tow_from_c("sidereon_sbas_store_ingest", epoch));
        match store.inner.ingest(&block.inner.message, geo, epoch) {
            Ok(()) => SidereonStatus::Ok,
            Err(err) => map_sbas_error("sidereon_sbas_store_ingest", err),
        }
    })
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_store_ready_geos(
    store: *const SidereonSbasCorrectionStore,
    t_j2000_s: f64,
    out: *mut SidereonSatelliteToken,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [store]);
    ffi_boundary(
        "sidereon_sbas_store_ready_geos",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_sbas_store_ready_geos",
                out_written,
                out_required
            ));
            let store = c_try!(require_ref(
                store,
                "sidereon_sbas_store_ready_geos",
                "store"
            ));
            let values: Vec<SidereonSatelliteToken> = store
                .inner
                .ready_geos(t_j2000_s)
                .into_iter()
                .map(satellite_token)
                .collect();
            c_try!(copy_prefix_to_c(
                "sidereon_sbas_store_ready_geos",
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
pub unsafe extern "C" fn sidereon_sbas_store_preferred_geo(
    store: *const SidereonSbasCorrectionStore,
    t_j2000_s: f64,
    out_present: *mut bool,
    out_geo: *mut SidereonSatelliteToken,
) -> SidereonStatus {
    clear_outputs!([out_present, out_geo], [store]);
    ffi_boundary(
        "sidereon_sbas_store_preferred_geo",
        SidereonStatus::Panic,
        || {
            let out_present = c_try!(require_out(
                out_present,
                "sidereon_sbas_store_preferred_geo",
                "out_present"
            ));
            *out_present = false;
            let out_geo = c_try!(require_out(
                out_geo,
                "sidereon_sbas_store_preferred_geo",
                "out_geo"
            ));
            *out_geo = satellite_token_from_text("");
            let store = c_try!(require_ref(
                store,
                "sidereon_sbas_store_preferred_geo",
                "store"
            ));
            if let Some(geo) = store.inner.ready_geos(t_j2000_s).first().copied() {
                *out_present = true;
                *out_geo = satellite_token(geo);
            }
            SidereonStatus::Ok
        },
    )
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_store_fast_correction(
    store: *const SidereonSbasCorrectionStore,
    geo_sat_id: *const c_char,
    sat_id: *const c_char,
    out_present: *mut bool,
    out_correction: *mut SidereonSbasFastCorrection,
) -> SidereonStatus {
    clear_outputs!(
        [out_present, out_correction],
        [store],
        [crate::text_ranges(
            crate::MAX_SATELLITE_TOKEN_BYTES,
            [geo_sat_id, sat_id]
        )]
    );
    ffi_boundary(
        "sidereon_sbas_store_fast_correction",
        SidereonStatus::Panic,
        || {
            let out_present = c_try!(require_out(
                out_present,
                "sidereon_sbas_store_fast_correction",
                "out_present"
            ));
            *out_present = false;
            let out = c_try!(require_out(
                out_correction,
                "sidereon_sbas_store_fast_correction",
                "out_correction"
            ));
            *out = SidereonSbasFastCorrection {
                prc_m: 0.0,
                rrc_m_s: 0.0,
                udrei: 0,
                t_of_j2000_s: 0.0,
                iodf: 0,
            };
            let store = c_try!(require_ref(
                store,
                "sidereon_sbas_store_fast_correction",
                "store"
            ));
            let geo = c_try!(parse_satellite_token(
                "sidereon_sbas_store_fast_correction",
                geo_sat_id
            ));
            let sat = c_try!(parse_satellite_token(
                "sidereon_sbas_store_fast_correction",
                sat_id
            ));
            if let Some(value) = store.inner.fast(geo, sat) {
                *out_present = true;
                *out = sbas_fast_to_c(value);
            }
            SidereonStatus::Ok
        },
    )
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_store_long_term_correction(
    store: *const SidereonSbasCorrectionStore,
    geo_sat_id: *const c_char,
    sat_id: *const c_char,
    out_present: *mut bool,
    out_correction: *mut SidereonSbasLongTermCorrection,
) -> SidereonStatus {
    clear_outputs!(
        [out_present, out_correction],
        [store],
        [crate::text_ranges(
            crate::MAX_SATELLITE_TOKEN_BYTES,
            [geo_sat_id, sat_id]
        )]
    );
    ffi_boundary(
        "sidereon_sbas_store_long_term_correction",
        SidereonStatus::Panic,
        || {
            let out_present = c_try!(require_out(
                out_present,
                "sidereon_sbas_store_long_term_correction",
                "out_present"
            ));
            *out_present = false;
            let out = c_try!(require_out(
                out_correction,
                "sidereon_sbas_store_long_term_correction",
                "out_correction"
            ));
            *out = SidereonSbasLongTermCorrection {
                iode: 0,
                delta_ecef_m: [0.0; 3],
                delta_ecef_rate_m_s: [0.0; 3],
                delta_af0_s: 0.0,
                delta_af1_s_s: 0.0,
                t0_j2000_s: 0.0,
            };
            let store = c_try!(require_ref(
                store,
                "sidereon_sbas_store_long_term_correction",
                "store"
            ));
            let geo = c_try!(parse_satellite_token(
                "sidereon_sbas_store_long_term_correction",
                geo_sat_id
            ));
            let sat = c_try!(parse_satellite_token(
                "sidereon_sbas_store_long_term_correction",
                sat_id
            ));
            if let Some(value) = store.inner.long_term(geo, sat) {
                *out_present = true;
                *out = sbas_long_to_c(value);
            }
            SidereonStatus::Ok
        },
    )
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_store_geo_nav(
    store: *const SidereonSbasCorrectionStore,
    geo_sat_id: *const c_char,
    out_present: *mut bool,
    out_state: *mut SidereonSbasGeoState,
) -> SidereonStatus {
    clear_outputs!(
        [out_present, out_state],
        [store],
        [crate::text_ranges(
            crate::MAX_SATELLITE_TOKEN_BYTES,
            [geo_sat_id]
        )]
    );
    ffi_boundary("sidereon_sbas_store_geo_nav", SidereonStatus::Panic, || {
        let out_present = c_try!(require_out(
            out_present,
            "sidereon_sbas_store_geo_nav",
            "out_present"
        ));
        *out_present = false;
        let out = c_try!(require_out(
            out_state,
            "sidereon_sbas_store_geo_nav",
            "out_state"
        ));
        *out = SidereonSbasGeoState {
            position_ecef_m: [0.0; 3],
            velocity_ecef_m_s: [0.0; 3],
            acceleration_ecef_m_s2: [0.0; 3],
            clock_offset_s: 0.0,
            clock_drift_s_s: 0.0,
            t0_j2000_s: 0.0,
        };
        let store = c_try!(require_ref(store, "sidereon_sbas_store_geo_nav", "store"));
        let geo = c_try!(parse_satellite_token(
            "sidereon_sbas_store_geo_nav",
            geo_sat_id
        ));
        if let Some(value) = store.inner.geo_nav(geo) {
            *out_present = true;
            *out = sbas_geo_state_to_c(value);
        }
        SidereonStatus::Ok
    })
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_store_iono_grid_igps(
    store: *const SidereonSbasCorrectionStore,
    geo_sat_id: *const c_char,
    out: *mut SidereonSbasIgp,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!(
        [out_written, out_required; out => len],
        [store],
        [crate::text_ranges(crate::MAX_SATELLITE_TOKEN_BYTES, [geo_sat_id])]
    );
    ffi_boundary(
        "sidereon_sbas_store_iono_grid_igps",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_sbas_store_iono_grid_igps",
                out_written,
                out_required
            ));
            let store = c_try!(require_ref(
                store,
                "sidereon_sbas_store_iono_grid_igps",
                "store"
            ));
            let geo = c_try!(parse_satellite_token(
                "sidereon_sbas_store_iono_grid_igps",
                geo_sat_id
            ));
            let values: Vec<SidereonSbasIgp> = store
                .inner
                .iono_grid(geo)
                .map(|grid| grid.igps().iter().map(sbas_igp_to_c).collect())
                .unwrap_or_else(Vec::new);
            c_try!(copy_prefix_to_c(
                "sidereon_sbas_store_iono_grid_igps",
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

/// Evaluate the SBAS slant ionospheric delay in metres from the grid that the
/// store holds for `geo_sat_id`. `out_present` is false when there is no delay, as
/// in `sidereon_sbas_iono_grid_slant_delay_m`, or no grid.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_store_iono_slant_delay_m(
    store: *const SidereonSbasCorrectionStore,
    geo_sat_id: *const c_char,
    receiver: *const SidereonGeodetic,
    elevation_rad: f64,
    azimuth_rad: f64,
    frequency_hz: f64,
    out_present: *mut bool,
    out_delay_m: *mut f64,
) -> SidereonStatus {
    clear_outputs!(
        [out_present, out_delay_m],
        [store, receiver],
        [crate::text_ranges(
            crate::MAX_SATELLITE_TOKEN_BYTES,
            [geo_sat_id]
        )]
    );
    ffi_boundary(
        "sidereon_sbas_store_iono_slant_delay_m",
        SidereonStatus::Panic,
        || {
            let out_present = c_try!(require_out(
                out_present,
                "sidereon_sbas_store_iono_slant_delay_m",
                "out_present"
            ));
            *out_present = false;
            let out = c_try!(require_out(
                out_delay_m,
                "sidereon_sbas_store_iono_slant_delay_m",
                "out_delay_m"
            ));
            *out = 0.0;
            let store = c_try!(require_ref(
                store,
                "sidereon_sbas_store_iono_slant_delay_m",
                "store"
            ));
            let geo = c_try!(parse_satellite_token(
                "sidereon_sbas_store_iono_slant_delay_m",
                geo_sat_id
            ));
            let receiver = c_try!(require_ref(
                receiver,
                "sidereon_sbas_store_iono_slant_delay_m",
                "receiver"
            ));
            let receiver = c_try!(geodetic_to_wgs84(
                "sidereon_sbas_store_iono_slant_delay_m",
                "receiver",
                *receiver
            ));
            if let Some(delay) = store.inner.iono_grid(geo).and_then(|grid| {
                grid.slant_delay_m(receiver, elevation_rad, azimuth_rad, frequency_hz)
            }) {
                *out_present = true;
                *out = delay;
            }
            SidereonStatus::Ok
        },
    )
}

/// Write whether `store` holds an ionospheric grid of `geo_sat_id` that a solve at
/// `t_rx_j2000_s` can use: one with grid points that is neither expired nor
/// withdrawn.
///
/// Safety: `store` must be a live handle; `geo_sat_id` must be a bounded
/// null-terminated satellite token; `out_usable` must point to a bool.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_store_has_usable_iono_grid(
    store: *const SidereonSbasCorrectionStore,
    geo_sat_id: *const c_char,
    t_rx_j2000_s: f64,
    out_usable: *mut bool,
) -> SidereonStatus {
    const OP: &str = "sidereon_sbas_store_has_usable_iono_grid";
    clear_outputs!(
        [out_usable],
        [store],
        [crate::text_ranges(
            crate::MAX_SATELLITE_TOKEN_BYTES,
            [geo_sat_id]
        )]
    );
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_usable, OP, "out_usable"));
        *out = false;
        let store = c_try!(require_ref(store, OP, "store"));
        let geo = c_try!(parse_satellite_token(OP, geo_sat_id));
        *out = store.inner.has_usable_iono_grid(geo, t_rx_j2000_s);
        SidereonStatus::Ok
    })
}

/// `sidereon_spp_inputs_init` for a solve with the corrections of an SBAS GEO.
/// Writes `t_rx_j2000_s`. The ionosphere correction is on, as `sidereon_spp_inputs_init`
/// has it: with the grid of the GEO where it is usable, otherwise with the coefficients of
/// the navigation product. `sidereon_sbas_store_has_usable_iono_grid` tells whether the
/// store has a usable grid at that time. A value set afterwards applies as it is.
///
/// Safety: `store` must be a live handle; `geo_sat_id` must be a bounded
/// null-terminated satellite token; `out_inputs` must point to writable storage for
/// a SidereonSppInputs.
#[no_mangle]
pub unsafe extern "C" fn sidereon_spp_inputs_init_for_sbas(
    store: *const SidereonSbasCorrectionStore,
    geo_sat_id: *const c_char,
    t_rx_j2000_s: f64,
    out_inputs: *mut SidereonSppInputs,
) -> SidereonStatus {
    const OP: &str = "sidereon_spp_inputs_init_for_sbas";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_uninit_out(out_inputs, OP, "out_inputs"));
        let mut inputs = default_spp_inputs_v2().base;
        out.write(inputs);
        c_try!(require_ref(store, OP, "store"));
        c_try!(parse_satellite_token(OP, geo_sat_id));
        if !t_rx_j2000_s.is_finite() {
            return extra_invalid_arg(OP, "t_rx_j2000_s must be finite");
        }
        inputs.t_rx_j2000_s = t_rx_j2000_s;
        (*out_inputs) = inputs;
        SidereonStatus::Ok
    })
}

/// Clone the SBAS ionospheric grid currently assembled for `geo_sat_id` out of
/// `store` as an owned `SidereonSbasIonoGrid` handle. Release it with
/// `sidereon_sbas_iono_grid_free`.
///
/// If the store holds no grid for `geo_sat_id`, `*out_present` is set to false
/// and `*out_grid` is set to NULL.
///
/// Safety: `store` must be a live handle; `geo_sat_id` must be a bounded
/// null-terminated satellite token; `out_present` and `out_grid` must be valid
/// writable pointers.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_store_iono_grid(
    store: *const SidereonSbasCorrectionStore,
    geo_sat_id: *const c_char,
    out_present: *mut bool,
    out_grid: *mut *mut SidereonSbasIonoGrid,
) -> SidereonStatus {
    const OP: &str = "sidereon_sbas_store_iono_grid";
    clear_outputs!(
        [out_present, out_grid],
        [store],
        [crate::text_ranges(
            crate::MAX_SATELLITE_TOKEN_BYTES,
            [geo_sat_id]
        )]
    );
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out_present = c_try!(require_out(out_present, OP, "out_present"));
        *out_present = false;
        let out_grid = c_try!(require_out(out_grid, OP, "out_grid"));
        *out_grid = ptr::null_mut();
        let store = c_try!(require_ref(store, OP, "store"));
        let geo = c_try!(parse_satellite_token(OP, geo_sat_id));
        if let Some(grid) = store.inner.iono_grid(geo) {
            *out_present = true;
            write_boxed_handle(
                out_grid,
                SidereonSbasIonoGrid {
                    inner: grid.clone(),
                },
            );
        }
        SidereonStatus::Ok
    })
}

/// Construct an owned `SidereonSbasIonoGrid` directly from IGP records and an
/// IODI value (`SbasIonoGrid::new`), preserving each IGP's reference epoch
/// `t0_j2000_s`. Release with `sidereon_sbas_iono_grid_free`.
///
/// For the interpolation the records are the points of the IGP mask. A grid made from the
/// points of another one does not know that grid's points that are not monitored or "do not
/// use", so it can give a delay and a variance where the other gives none. Of several
/// records for one point the first is taken.
///
/// Safety: `igps` must point to `igp_count` readable `SidereonSbasIgpV2` rows
/// (or be NULL when `igp_count == 0`); `out_grid` must point to writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_iono_grid_from_igps(
    iodi: u8,
    igps: *const SidereonSbasIgpV2,
    igp_count: usize,
    out_grid: *mut *mut SidereonSbasIonoGrid,
) -> SidereonStatus {
    const OP: &str = "sidereon_sbas_iono_grid_from_igps";
    clear_outputs!([out_grid], [igps => igp_count]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out_grid = c_try!(require_out(out_grid, OP, "out_grid"));
        *out_grid = ptr::null_mut();
        let slice = c_try!(require_slice(igps, igp_count, OP, "igps"));
        let mut core_igps = Vec::with_capacity(slice.len());
        for row in slice {
            core_igps.push(sidereon_core::sbas::SbasIgp {
                lat_deg: row.base.lat_deg,
                lon_deg: row.base.lon_deg,
                vertical_delay_m: row.base.vertical_delay_m,
                give_variance_m2: row
                    .base
                    .has_give_variance_m2
                    .then_some(row.base.give_variance_m2),
                t0_j2000_s: row.t0_j2000_s,
            });
        }
        write_boxed_handle(
            out_grid,
            SidereonSbasIonoGrid {
                inner: sidereon_core::sbas::SbasIonoGrid::new(core_igps, iodi),
            },
        );
        SidereonStatus::Ok
    })
}

/// Read the IODI byte of an owned `SidereonSbasIonoGrid`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_iono_grid_iodi(
    grid: *const SidereonSbasIonoGrid,
    out_iodi: *mut u8,
) -> SidereonStatus {
    const OP: &str = "sidereon_sbas_iono_grid_iodi";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_iodi, OP, "out_iodi"));
        *out = 0;
        let grid = c_try!(require_ref(grid, OP, "grid"));
        *out = grid.inner.iodi;
        SidereonStatus::Ok
    })
}

/// Copy the IGP entries (including each IGP's `t0_j2000_s` reference epoch) of
/// an owned `SidereonSbasIonoGrid` using the variable-length output contract.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_iono_grid_igps(
    grid: *const SidereonSbasIonoGrid,
    out: *mut SidereonSbasIgpV2,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_sbas_iono_grid_igps";
    clear_outputs!([out_written, out_required; out => len], [grid]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let grid = c_try!(require_ref(grid, OP, "grid"));
        let values: Vec<SidereonSbasIgpV2> =
            grid.inner.igps().iter().map(sbas_igp_v2_to_c).collect();
        c_try!(copy_prefix_to_c(
            OP,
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

/// Evaluate the SBAS slant ionospheric delay in metres from an owned
/// `SidereonSbasIonoGrid`. The grid points are those that ICAO Annex 10 (Volume I,
/// Appendix B, 3.5.5.5.4) and DO-229 select from the IGP mask, and not always those of
/// RTKLIB `sbsioncorr`. The variances of the grid and
/// `sidereon_sbas_error_model_from_store` take the same points and weights.
///
/// `out_present` is false when there is no delay: where no points are selected, where a
/// selected point is "do not use" or had no delay so far, where a selected point is not
/// monitored and the other three cannot be used, for a receiver at or above the shell or a
/// line of sight that does not cross the shell ahead of it, for a frequency that is not
/// positive and finite, and where the delay is beyond the range of binary64.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_iono_grid_slant_delay_m(
    grid: *const SidereonSbasIonoGrid,
    receiver: *const SidereonGeodetic,
    elevation_rad: f64,
    azimuth_rad: f64,
    frequency_hz: f64,
    out_present: *mut bool,
    out_delay_m: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_sbas_iono_grid_slant_delay_m";
    clear_outputs!([out_present, out_delay_m], [grid, receiver]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out_present = c_try!(require_out(out_present, OP, "out_present"));
        *out_present = false;
        let out = c_try!(require_out(out_delay_m, OP, "out_delay_m"));
        *out = 0.0;
        let grid = c_try!(require_ref(grid, OP, "grid"));
        let receiver = c_try!(require_ref(receiver, OP, "receiver"));
        let receiver = c_try!(geodetic_to_wgs84(OP, "receiver", *receiver));
        if let Some(delay) =
            grid.inner
                .slant_delay_m(receiver, elevation_rad, azimuth_rad, frequency_hz)
        {
            *out_present = true;
            *out = delay;
        }
        SidereonStatus::Ok
    })
}

/// Release an owned `SidereonSbasIonoGrid`. Passing NULL is a no-op.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_iono_grid_free(grid: *mut SidereonSbasIonoGrid) {
    ffi_boundary("sidereon_sbas_iono_grid_free", (), || {
        free_boxed(grid);
    });
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_corrected_state(
    broadcast: *const SidereonBroadcastEphemeris,
    store: *const SidereonSbasCorrectionStore,
    geo_sat_id: *const c_char,
    mode: u32,
    sat_id: *const c_char,
    t_j2000_s: f64,
    out_present: *mut bool,
    out_position_ecef_m: *mut f64,
    out_clock_s: *mut f64,
) -> SidereonStatus {
    clear_outputs!(
        [out_present, out_position_ecef_m => 3, out_clock_s],
        [broadcast, store],
        [crate::text_ranges(crate::MAX_SATELLITE_TOKEN_BYTES, [geo_sat_id, sat_id])]
    );
    ffi_boundary(
        "sidereon_sbas_corrected_state",
        SidereonStatus::Panic,
        || {
            let out_present = c_try!(require_out(
                out_present,
                "sidereon_sbas_corrected_state",
                "out_present"
            ));
            *out_present = false;
            c_try!(require_out(
                out_position_ecef_m,
                "sidereon_sbas_corrected_state",
                "out_position_ecef_m"
            ));
            zero_f64_prefix(out_position_ecef_m, 3, 3);
            let out_clock = c_try!(require_out(
                out_clock_s,
                "sidereon_sbas_corrected_state",
                "out_clock_s"
            ));
            *out_clock = 0.0;
            let broadcast = c_try!(require_ref(
                broadcast,
                "sidereon_sbas_corrected_state",
                "broadcast"
            ));
            let store = c_try!(require_ref(store, "sidereon_sbas_corrected_state", "store"));
            let geo = c_try!(parse_satellite_token(
                "sidereon_sbas_corrected_state",
                geo_sat_id
            ));
            let mode = c_try!(sbas_solve_mode_from_c(
                "sidereon_sbas_corrected_state",
                mode
            ));
            let sat = c_try!(parse_satellite_token(
                "sidereon_sbas_corrected_state",
                sat_id
            ));
            let corrected =
                SbasCorrectedEphemeris::new(broadcast.inner.as_ref(), &store.inner, geo)
                    .with_mode(mode);
            if let Some((position, clock)) = corrected.position_clock_at_j2000_s(sat, t_j2000_s) {
                c_try!(copy_exact_f64s(
                    "sidereon_sbas_corrected_state",
                    "out_position_ecef_m",
                    out_position_ecef_m,
                    3,
                    &position
                ));
                *out_present = true;
                *out_clock = clock;
            }
            SidereonStatus::Ok
        },
    )
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_corrected_state_at_epoch_queries(
    broadcast: *const SidereonBroadcastEphemeris,
    store: *const SidereonSbasCorrectionStore,
    geo_sat_id: *const c_char,
    mode: u32,
    sat_id: *const c_char,
    state_epoch: *const SidereonExactEpochQuery,
    selection_epoch: *const SidereonExactEpochQuery,
    out: *mut SidereonEphemerisSourceState,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_sbas_corrected_state_at_epoch_queries";
    crate::engine_error::engine_error_operation_boundary(FN_NAME, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, FN_NAME, "out"));
        *out = SidereonEphemerisSourceState::default();
        record_degrade_reason(None);
        let broadcast = c_try!(require_ref(broadcast, FN_NAME, "broadcast"));
        let store = c_try!(require_ref(store, FN_NAME, "store"));
        let geo = c_try!(parse_satellite_token(FN_NAME, geo_sat_id));
        let mode = c_try!(sbas_solve_mode_from_c(FN_NAME, mode));
        let satellite = c_try!(parse_satellite_token(FN_NAME, sat_id));
        let state_epoch = c_try!(require_ref(state_epoch, FN_NAME, "state_epoch"));
        let selection_epoch = c_try!(require_ref(selection_epoch, FN_NAME, "selection_epoch"));
        let corrected = SbasCorrectedEphemeris::new(broadcast.inner.as_ref(), &store.inner, geo)
            .with_mode(mode);
        let state = c_try!(guard_core(
            || {
                sidereon_core::positioning::EphemerisSource::try_position_clock_group_delay_selected_at_epoch_query(
                &corrected, satellite, &state_epoch.inner, &selection_epoch.inner,
            )
            },
            |error| crate::precise::precise_source_error_to_status(FN_NAME, error),
        ));
        if let Some(state) = state {
            record_degrade_reason(state.degraded);
            *out = SidereonEphemerisSourceState {
                has_state: true,
                position_ecef_m: state.value.0,
                clock_s: state.value.1,
                has_group_delay: state.value.2.is_some(),
                group_delay_s: state.value.2.unwrap_or_default(),
                degraded: state.degraded.is_some(),
            };
        }
        SidereonStatus::Ok
    })
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_transmit_epoch_clock_at_epoch_queries(
    broadcast: *const SidereonBroadcastEphemeris,
    store: *const SidereonSbasCorrectionStore,
    geo_sat_id: *const c_char,
    mode: u32,
    sat_id: *const c_char,
    transmit_epoch: *const SidereonExactEpochQuery,
    selection_epoch: *const SidereonExactEpochQuery,
    out_has_clock: *mut bool,
    out_clock_s: *mut f64,
    out_degraded: *mut bool,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_sbas_transmit_epoch_clock_at_epoch_queries";
    clear_outputs!(
        [out_has_clock, out_clock_s, out_degraded],
        [broadcast, store, transmit_epoch, selection_epoch],
        [crate::text_ranges(
            crate::MAX_SATELLITE_TOKEN_BYTES,
            [geo_sat_id, sat_id]
        )]
    );
    crate::engine_error::engine_error_operation_boundary(FN_NAME, SidereonStatus::Panic, || {
        let out_has_clock = c_try!(require_out(out_has_clock, FN_NAME, "out_has_clock"));
        let out_clock_s = c_try!(require_out(out_clock_s, FN_NAME, "out_clock_s"));
        let out_degraded = c_try!(require_out(out_degraded, FN_NAME, "out_degraded"));
        *out_has_clock = false;
        *out_clock_s = 0.0;
        *out_degraded = false;
        record_degrade_reason(None);
        let broadcast = c_try!(require_ref(broadcast, FN_NAME, "broadcast"));
        let store = c_try!(require_ref(store, FN_NAME, "store"));
        let geo = c_try!(parse_satellite_token(FN_NAME, geo_sat_id));
        let mode = c_try!(sbas_solve_mode_from_c(FN_NAME, mode));
        let satellite = c_try!(parse_satellite_token(FN_NAME, sat_id));
        let transmit_epoch = c_try!(require_ref(transmit_epoch, FN_NAME, "transmit_epoch"));
        let selection_epoch = c_try!(require_ref(selection_epoch, FN_NAME, "selection_epoch"));
        let corrected = SbasCorrectedEphemeris::new(broadcast.inner.as_ref(), &store.inner, geo)
            .with_mode(mode);
        let clock = c_try!(guard_core(
            || sidereon_core::positioning::EphemerisSource::try_transmit_epoch_clock_at_epoch_query(
                &corrected,
                satellite,
                &transmit_epoch.inner,
                &selection_epoch.inner,
            ),
            |error| crate::precise::precise_source_error_to_status(FN_NAME, error),
        ));
        if let Some(clock) = clock {
            *out_has_clock = true;
            *out_clock_s = clock.value;
            record_degrade_reason(clock.degraded);
            *out_degraded = clock.degraded.is_some();
        }
        SidereonStatus::Ok
    })
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_clock_relativity_at_epoch_query(
    broadcast: *const SidereonBroadcastEphemeris,
    store: *const SidereonSbasCorrectionStore,
    geo_sat_id: *const c_char,
    mode: u32,
    sat_id: *const c_char,
    epoch: *const SidereonExactEpochQuery,
    position_ecef_m: *const f64,
    out_kind: *mut SidereonClockRelativityKind,
    out_term_s: *mut f64,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_sbas_clock_relativity_at_epoch_query";
    clear_outputs!(
        [out_kind, out_term_s],
        [broadcast, store, epoch, position_ecef_m => 3],
        [crate::text_ranges(crate::MAX_SATELLITE_TOKEN_BYTES, [geo_sat_id, sat_id])]
    );
    ffi_boundary(FN_NAME, SidereonStatus::Panic, || {
        let out_kind = c_try!(require_out(out_kind, FN_NAME, "out_kind"));
        let out_term_s = c_try!(require_out(out_term_s, FN_NAME, "out_term_s"));
        *out_kind = SidereonClockRelativityKind::NotApplicable;
        *out_term_s = 0.0;
        let broadcast = c_try!(require_ref(broadcast, FN_NAME, "broadcast"));
        let store = c_try!(require_ref(store, FN_NAME, "store"));
        let geo = c_try!(parse_satellite_token(FN_NAME, geo_sat_id));
        let mode = c_try!(sbas_solve_mode_from_c(FN_NAME, mode));
        let satellite = c_try!(parse_satellite_token(FN_NAME, sat_id));
        let epoch = c_try!(require_ref(epoch, FN_NAME, "epoch"));
        let position = c_try!(require_slice(
            position_ecef_m,
            3,
            FN_NAME,
            "position_ecef_m"
        ));
        let position = [position[0], position[1], position[2]];
        let corrected = SbasCorrectedEphemeris::new(broadcast.inner.as_ref(), &store.inner, geo)
            .with_mode(mode);
        match sidereon_core::positioning::EphemerisSource::clock_relativity_for_state_at_epoch_query(
            &corrected,
            satellite,
            &epoch.inner,
            position,
        ) {
            sidereon_core::positioning::ClockRelativity::NotApplicable => {}
            sidereon_core::positioning::ClockRelativity::Term(term) => {
                *out_kind = SidereonClockRelativityKind::Term;
                *out_term_s = term;
            }
            sidereon_core::positioning::ClockRelativity::Unavailable => {
                *out_kind = SidereonClockRelativityKind::Unavailable;
            }
        }
        SidereonStatus::Ok
    })
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_ephemeris_variance_at_epoch_queries(
    broadcast: *const SidereonBroadcastEphemeris,
    store: *const SidereonSbasCorrectionStore,
    geo_sat_id: *const c_char,
    mode: u32,
    sat_id: *const c_char,
    state_epoch: *const SidereonExactEpochQuery,
    selection_epoch: *const SidereonExactEpochQuery,
    out_variance_m2: *mut f64,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_sbas_ephemeris_variance_at_epoch_queries";
    ffi_boundary(FN_NAME, SidereonStatus::Panic, || {
        let out_variance_m2 = c_try!(require_out(out_variance_m2, FN_NAME, "out_variance_m2"));
        *out_variance_m2 = 0.0;
        let broadcast = c_try!(require_ref(broadcast, FN_NAME, "broadcast"));
        let store = c_try!(require_ref(store, FN_NAME, "store"));
        let geo = c_try!(parse_satellite_token(FN_NAME, geo_sat_id));
        let mode = c_try!(sbas_solve_mode_from_c(FN_NAME, mode));
        let satellite = c_try!(parse_satellite_token(FN_NAME, sat_id));
        let state_epoch = c_try!(require_ref(state_epoch, FN_NAME, "state_epoch"));
        let selection_epoch = c_try!(require_ref(selection_epoch, FN_NAME, "selection_epoch"));
        let corrected = SbasCorrectedEphemeris::new(broadcast.inner.as_ref(), &store.inner, geo)
            .with_mode(mode);
        *out_variance_m2 =
            sidereon_core::positioning::EphemerisSource::ephemeris_variance_at_epoch_query(
                &corrected,
                satellite,
                &state_epoch.inner,
                &selection_epoch.inner,
            );
        SidereonStatus::Ok
    })
}

/// Query the time scale this SBAS-corrected source is queried in
/// (`EphemerisSource::query_time_scale`), writing a `SidereonTimeScale` code
/// when present.
///
/// Safety: broadcast and store must be live; geo_sat_id must be a
/// NUL-terminated satellite token; output pointers must be non-null and disjoint.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_query_time_scale(
    broadcast: *const SidereonBroadcastEphemeris,
    store: *const SidereonSbasCorrectionStore,
    geo_sat_id: *const c_char,
    mode: u32,
    out_has_time_scale: *mut bool,
    out_time_scale: *mut u32,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_sbas_query_time_scale";
    clear_outputs!(
        [out_has_time_scale, out_time_scale],
        [broadcast, store],
        [crate::text_ranges(
            crate::MAX_SATELLITE_TOKEN_BYTES,
            [geo_sat_id]
        )]
    );
    write_optional_time_scale_result(FN_NAME, out_has_time_scale, out_time_scale, || {
        let broadcast = require_ref(broadcast, FN_NAME, "broadcast")?;
        let store = require_ref(store, FN_NAME, "store")?;
        let geo = parse_satellite_token(FN_NAME, geo_sat_id)?;
        let mode = sbas_solve_mode_from_c(FN_NAME, mode)?;
        let corrected = SbasCorrectedEphemeris::new(broadcast.inner.as_ref(), &store.inner, geo)
            .with_mode(mode);
        Ok(sidereon_core::positioning::EphemerisSource::query_time_scale(&corrected))
    })
}

/// Evaluate ECEF satellite velocity in m/s at a split transmission epoch from
/// this SBAS-corrected source
/// (`ObservableEphemerisSource::velocity_selected_at_epoch_query`).
///
/// Safety: broadcast, store and epoch must be live; geo_sat_id and sat_id must
/// be NUL-terminated satellite tokens; out_velocity_ecef_m_s must point to 3
/// writable doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_velocity_selected_at_epoch_query(
    broadcast: *const SidereonBroadcastEphemeris,
    store: *const SidereonSbasCorrectionStore,
    geo_sat_id: *const c_char,
    mode: u32,
    sat_id: *const c_char,
    epoch: *const SidereonExactEpochQuery,
    selection_j2000_s: f64,
    out_velocity_ecef_m_s: *mut f64,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_sbas_velocity_selected_at_epoch_query";
    clear_outputs!(
        [out_velocity_ecef_m_s => 3],
        [broadcast, store, epoch],
        [crate::text_ranges(crate::MAX_SATELLITE_TOKEN_BYTES, [geo_sat_id, sat_id])]
    );
    crate::engine_error::observables_error_operation_boundary(
        FN_NAME,
        SidereonStatus::Panic,
        || {
            let broadcast = c_try!(require_ref(broadcast, FN_NAME, "broadcast"));
            let store = c_try!(require_ref(store, FN_NAME, "store"));
            let geo = c_try!(parse_satellite_token(FN_NAME, geo_sat_id));
            let mode = c_try!(sbas_solve_mode_from_c(FN_NAME, mode));
            let corrected =
                SbasCorrectedEphemeris::new(broadcast.inner.as_ref(), &store.inner, geo)
                    .with_mode(mode);
            c_try!(velocity_selected_at_epoch_query_common(
                FN_NAME,
                &corrected,
                sat_id,
                epoch,
                selection_j2000_s,
                out_velocity_ecef_m_s,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Solve one epoch with broadcast ephemeris corrected by the messages of an SBAS
/// GEO. With `inputs->ionosphere` true the grid of the GEO is the ionosphere where
/// `sidereon_sbas_store_has_usable_iono_grid` holds at the receive time; an expired
/// or withdrawn grid is not used. The grid goes before coefficients that the inputs
/// state; a solve over a `SidereonEphemerisSourceRef` of the same source puts stated
/// coefficients before the grid. `sidereon_spp_inputs_init_for_sbas` writes the
/// engine's default of that field.
///
/// Safety: broadcast and store must be live handles; geo_sat_id must be a bounded
/// null-terminated satellite token; inputs must point to a SidereonSppInputs;
/// out_solution must point to storage for a SidereonSppSolution*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_solve_broadcast(
    broadcast: *const SidereonBroadcastEphemeris,
    store: *const SidereonSbasCorrectionStore,
    geo_sat_id: *const c_char,
    mode: u32,
    inputs: *const SidereonSppInputs,
    out_solution: *mut *mut SidereonSppSolution,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_sbas_solve_broadcast";
    engine_error_operation_boundary(FN_NAME, SidereonStatus::Panic, || {
        let out_solution = c_try!(require_out(out_solution, FN_NAME, "out_solution"));
        *out_solution = ptr::null_mut();
        let broadcast = c_try!(require_ref(broadcast, FN_NAME, "broadcast"));
        let store = c_try!(require_ref(store, FN_NAME, "store"));
        let geo = c_try!(parse_satellite_token(FN_NAME, geo_sat_id));
        let mode = c_try!(sbas_solve_mode_from_c(FN_NAME, mode));
        let inputs = c_try!(require_ref(inputs, FN_NAME, "inputs"));
        let corrected = SbasCorrectedEphemeris::new(broadcast.inner.as_ref(), &store.inner, geo)
            .with_mode(mode);
        let mut solve_inputs = c_try!(build_spp_solve_inputs(
            FN_NAME,
            inputs,
            None,
            None,
            BTreeMap::new(),
        ));
        corrected.apply_ionosphere(&mut solve_inputs, Some(inputs.ionosphere));
        let inner = c_try!(guard(FN_NAME, SidereonStatus::Solve, || {
            sidereon::solve_spp(
                &corrected,
                &solve_inputs,
                inputs.with_geodetic,
                SolvePolicy::default(),
            )
        }));
        write_boxed_handle(out_solution, SidereonSppSolution { inner });
        SidereonStatus::Ok
    })
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_solve_broadcast_at_exact_epoch(
    broadcast: *const SidereonBroadcastEphemeris,
    store: *const SidereonSbasCorrectionStore,
    geo_sat_id: *const c_char,
    mode: u32,
    inputs: *const SidereonSppInputs,
    receive_epoch: *const SidereonExactEpoch,
    out_solution: *mut *mut SidereonSppSolution,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_sbas_solve_broadcast_at_exact_epoch";
    engine_error_operation_boundary(FN_NAME, SidereonStatus::Panic, || {
        let out_solution = c_try!(require_out(out_solution, FN_NAME, "out_solution"));
        *out_solution = ptr::null_mut();
        let broadcast = c_try!(require_ref(broadcast, FN_NAME, "broadcast"));
        let store = c_try!(require_ref(store, FN_NAME, "store"));
        let geo = c_try!(parse_satellite_token(FN_NAME, geo_sat_id));
        let mode = c_try!(sbas_solve_mode_from_c(FN_NAME, mode));
        let inputs = c_try!(require_ref(inputs, FN_NAME, "inputs"));
        let receive_epoch = c_try!(require_ref(receive_epoch, FN_NAME, "receive_epoch"));
        let corrected = SbasCorrectedEphemeris::new(broadcast.inner.as_ref(), &store.inner, geo)
            .with_mode(mode);
        let mut solve_inputs = c_try!(build_spp_solve_inputs(
            FN_NAME,
            inputs,
            None,
            None,
            BTreeMap::new(),
        ));
        solve_inputs.t_rx_j2000_s = receive_epoch.inner.j2000_seconds();
        corrected.apply_ionosphere(&mut solve_inputs, Some(inputs.ionosphere));
        let exact_inputs = sidereon_core::positioning::ExactSolveInputs {
            inputs: solve_inputs,
            receive_epoch: receive_epoch.inner,
        };
        let inner = c_try!(guard_result(FN_NAME, SidereonStatus::Solve, || {
            sidereon_core::positioning::solve_with_exact_epoch(
                &corrected,
                &exact_inputs,
                inputs.with_geodetic,
            )
        }));
        write_boxed_handle(out_solution, SidereonSppSolution { inner });
        SidereonStatus::Ok
    })
}

#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_sbas_solve_broadcast_v2_with_models_at_exact_epoch(
    broadcast: *const SidereonBroadcastEphemeris,
    store: *const SidereonSbasCorrectionStore,
    geo_sat_id: *const c_char,
    mode: u32,
    inputs: *const SidereonSppInputsV2,
    models: *const SidereonSppModelOptions,
    receive_epoch: *const SidereonExactEpoch,
    out_solution: *mut *mut SidereonSppSolution,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_sbas_solve_broadcast_v2_with_models_at_exact_epoch";
    engine_error_operation_boundary(FN_NAME, SidereonStatus::Panic, || {
        let out_solution = c_try!(require_out(out_solution, FN_NAME, "out_solution"));
        *out_solution = ptr::null_mut();
        let broadcast = c_try!(require_ref(broadcast, FN_NAME, "broadcast"));
        let store = c_try!(require_ref(store, FN_NAME, "store"));
        let geo = c_try!(parse_satellite_token(FN_NAME, geo_sat_id));
        let mode = c_try!(sbas_solve_mode_from_c(FN_NAME, mode));
        let inputs = c_try!(require_ref(inputs, FN_NAME, "inputs"));
        let receive_epoch = c_try!(require_ref(receive_epoch, FN_NAME, "receive_epoch"));
        let corrected = SbasCorrectedEphemeris::new(broadcast.inner.as_ref(), &store.inner, geo)
            .with_mode(mode);
        let mut solve_inputs = c_try!(crate::spp::build_spp_solve_inputs_with_models(
            FN_NAME, inputs, models
        ));
        solve_inputs.t_rx_j2000_s = receive_epoch.inner.j2000_seconds();
        corrected.apply_ionosphere(&mut solve_inputs, Some(inputs.base.ionosphere));
        let exact_inputs = sidereon_core::positioning::ExactSolveInputs {
            inputs: solve_inputs,
            receive_epoch: receive_epoch.inner,
        };
        let policy = c_try!(solve_policy_from_c(FN_NAME, &inputs.policy));
        let solution = c_try!(guard_result(FN_NAME, SidereonStatus::Solve, || {
            sidereon_core::positioning::solve_with_exact_epoch_and_policy(
                &corrected,
                &exact_inputs,
                inputs.base.with_geodetic,
                policy,
            )
        }));
        write_boxed_handle(out_solution, SidereonSppSolution { inner: solution });
        SidereonStatus::Ok
    })
}

/// Corrections a source GEO addressed to one active PRN-mask bit that names no
/// satellite the store holds.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SidereonSbasUnassignedMaskCorrections {
    /// One-based DO-229 PRN mask number of the bit.
    pub mask_number: u8,
    /// Number of corrections addressed to it.
    pub count: u64,
}

/// Copy the corrections a source GEO addressed to active PRN-mask bits that name
/// no satellite the store holds (a future-GNSS or unassigned mask number), per
/// mask number in ascending order. Such a bit keeps its place among the active
/// bits, so the corrections after it still reach their own satellites; the
/// corrections addressed to it are applied to no satellite and are counted here
/// instead of being dropped. *out_present is false, with nothing copied, when
/// the GEO has no partition in the store. Uses the standard caller-buffer
/// convention.
///
/// Safety: store is a live handle; geo_sat_id is a null-terminated satellite
/// token; out_present points to a bool; out points to len writable
/// SidereonSbasUnassignedMaskCorrections values or is NULL when len is 0;
/// out_written and out_required point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_store_unassigned_mask_corrections(
    store: *const SidereonSbasCorrectionStore,
    geo_sat_id: *const c_char,
    out_present: *mut bool,
    out: *mut SidereonSbasUnassignedMaskCorrections,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_sbas_store_unassigned_mask_corrections";
    clear_outputs!(
        [out_present, out_written, out_required; out => len],
        [store],
        [crate::text_ranges(crate::MAX_SATELLITE_TOKEN_BYTES, [geo_sat_id])]
    );
    ffi_boundary(FN_NAME, SidereonStatus::Panic, || {
        if !out_present.is_null() {
            *out_present = false;
        }
        c_try!(init_copy_counts(FN_NAME, out_written, out_required));
        let out_present = c_try!(require_out(out_present, FN_NAME, "out_present"));
        let store = c_try!(require_ref(store, FN_NAME, "store"));
        let geo = c_try!(parse_satellite_token(FN_NAME, geo_sat_id));
        let Some(counts) = store.inner.unassigned_mask_corrections(geo) else {
            return SidereonStatus::Ok;
        };
        let values: Vec<SidereonSbasUnassignedMaskCorrections> = counts
            .iter()
            .map(
                |(&mask_number, &count)| SidereonSbasUnassignedMaskCorrections {
                    mask_number,
                    count,
                },
            )
            .collect();
        c_try!(copy_prefix_to_c(
            FN_NAME,
            "out",
            &values,
            out,
            len,
            out_written,
            out_required,
        ));
        *out_present = true;
        SidereonStatus::Ok
    })
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_store_free(store: *mut SidereonSbasCorrectionStore) {
    free_boxed(store);
}

pub(crate) fn sbas_wire_form_from_c(
    fn_name: &str,
    form: u32,
) -> Result<SbasWireForm, SidereonStatus> {
    match form {
        value if value == SidereonSbasWireForm::Framed250 as u32 => Ok(SbasWireForm::Framed250),
        value if value == SidereonSbasWireForm::Body226 as u32 => Ok(SbasWireForm::Body226),
        _ => {
            set_last_error(format!("{fn_name}: invalid SBAS wire form"));
            Err(SidereonStatus::InvalidArgument)
        }
    }
}

pub(crate) fn sbas_solve_mode_from_c(
    fn_name: &str,
    mode: u32,
) -> Result<SbasSolveMode, SidereonStatus> {
    match mode {
        value if value == SidereonSbasSolveMode::MixedAugmentation as u32 => {
            Ok(SbasSolveMode::MixedAugmentation)
        }
        value if value == SidereonSbasSolveMode::SbasOnly as u32 => Ok(SbasSolveMode::SbasOnly),
        _ => {
            set_last_error(format!("{fn_name}: invalid SBAS solve mode"));
            Err(SidereonStatus::InvalidArgument)
        }
    }
}

fn sbas_message_info(block: &SbasBlock) -> SidereonSbasMessageInfo {
    let message = &block.message;
    SidereonSbasMessageInfo {
        form: match block.form {
            SbasWireForm::Framed250 => SidereonSbasWireForm::Framed250,
            SbasWireForm::Body226 => SidereonSbasWireForm::Body226,
        },
        kind: sbas_message_kind_to_c(message),
        message_type: message.message_type(),
        preamble: sbas_message_preamble(message),
        fast_count: match message {
            SbasMessage::FastCorrections(_) => 13,
            SbasMessage::MixedCorrections(_) => 6,
            _ => 0,
        },
        long_term_count: match message {
            SbasMessage::LongTermCorrections(m) => m.halves.iter().map(|h| h.records.len()).sum(),
            SbasMessage::MixedCorrections(m) => m.long_term.records.len(),
            _ => 0,
        },
        iono_delay_count: match message {
            SbasMessage::IonoDelays(_) => 15,
            _ => 0,
        },
    }
}

fn sbas_fast_to_c(value: &SbasFastCorrection) -> SidereonSbasFastCorrection {
    SidereonSbasFastCorrection {
        prc_m: value.prc_m,
        rrc_m_s: value.rrc_m_s,
        udrei: value.udrei,
        t_of_j2000_s: value.t_of_j2000_s,
        iodf: value.iodf,
    }
}

fn sbas_long_to_c(value: &SbasLongTermCorrection) -> SidereonSbasLongTermCorrection {
    SidereonSbasLongTermCorrection {
        iode: value.iode,
        delta_ecef_m: value.delta_ecef_m,
        delta_ecef_rate_m_s: value.delta_ecef_rate_m_s,
        delta_af0_s: value.delta_af0_s,
        delta_af1_s_s: value.delta_af1_s_s,
        t0_j2000_s: value.t0_j2000_s,
    }
}

fn sbas_geo_state_to_c(value: &SbasGeoState) -> SidereonSbasGeoState {
    SidereonSbasGeoState {
        position_ecef_m: value.position_ecef_m,
        velocity_ecef_m_s: value.velocity_ecef_m_s,
        acceleration_ecef_m_s2: value.acceleration_ecef_m_s2,
        clock_offset_s: value.clock_offset_s,
        clock_drift_s_s: value.clock_drift_s_s,
        t0_j2000_s: value.t0_j2000_s,
    }
}

fn sbas_igp_to_c(value: &SbasIgp) -> SidereonSbasIgp {
    SidereonSbasIgp {
        lat_deg: value.lat_deg,
        lon_deg: value.lon_deg,
        vertical_delay_m: value.vertical_delay_m,
        has_give_variance_m2: value.give_variance_m2.is_some(),
        give_variance_m2: value.give_variance_m2.unwrap_or(0.0),
    }
}

fn sbas_igp_v2_to_c(value: &SbasIgp) -> SidereonSbasIgpV2 {
    SidereonSbasIgpV2 {
        base: sbas_igp_to_c(value),
        t0_j2000_s: value.t0_j2000_s,
    }
}

fn sbas_prn_mask_to_c(value: &SbasPrnMask) -> SidereonSbasPrnMask {
    SidereonSbasPrnMask {
        preamble: value.preamble,
        iodp: value.iodp,
        mask: value.mask,
    }
}

fn sbas_raw_fast_to_c(value: &SbasFastCorrections) -> SidereonSbasRawFastCorrections {
    SidereonSbasRawFastCorrections {
        preamble: value.preamble,
        message_type: value.message_type,
        iodf: value.iodf,
        iodp: value.iodp,
        prc: value.prc,
        udrei: value.udrei,
    }
}

fn sbas_integrity_to_c(value: &SbasIntegrity) -> SidereonSbasIntegrity {
    SidereonSbasIntegrity {
        preamble: value.preamble,
        iodf: value.iodf,
        udrei: value.udrei,
    }
}

fn sbas_fast_degradation_to_c(value: &SbasFastDegradation) -> SidereonSbasFastDegradation {
    SidereonSbasFastDegradation {
        preamble: value.preamble,
        system_latency_s: value.system_latency_s,
        iodp: value.iodp,
        ai: value.ai,
    }
}

fn sbas_geo_nav_message_to_c(value: &SbasGeoNav) -> SidereonSbasGeoNavMessage {
    SidereonSbasGeoNavMessage {
        preamble: value.preamble,
        time_of_day_s: value.time_of_day_s,
        ura: value.ura,
        x_m: value.x_m,
        y_m: value.y_m,
        z_m: value.z_m,
        x_rate_m_s: value.x_rate_m_s,
        y_rate_m_s: value.y_rate_m_s,
        z_rate_m_s: value.z_rate_m_s,
        x_accel_m_s2: value.x_accel_m_s2,
        y_accel_m_s2: value.y_accel_m_s2,
        z_accel_m_s2: value.z_accel_m_s2,
        a_gf0_s: value.a_gf0_s,
        a_gf1_s_s: value.a_gf1_s_s,
    }
}

fn sbas_igp_mask_to_c(value: &SbasIgpMask) -> SidereonSbasIgpMask {
    SidereonSbasIgpMask {
        preamble: value.preamble,
        band_number: value.band_number,
        iodi: value.iodi,
        mask: value.mask,
    }
}

fn sbas_mixed_fast_to_c(value: &SbasMixedFastCorrections) -> SidereonSbasMixedFastCorrections {
    SidereonSbasMixedFastCorrections {
        iodf: value.iodf,
        iodp: value.iodp,
        block_id: value.block_id,
        prc: value.prc,
        udrei: value.udrei,
    }
}

fn sbas_long_half_to_c(value: &SbasLongTermHalf) -> SidereonSbasLongTermHalfInfo {
    SidereonSbasLongTermHalfInfo {
        velocity_code: value.velocity_code,
        iodp: value.iodp,
        record_count: value.records.len(),
    }
}

fn sbas_long_record_to_c(value: &SbasLongTermRecord) -> SidereonSbasLongTermRecord {
    SidereonSbasLongTermRecord {
        monitored_index: value.monitored_index,
        iode: value.iode,
        delta_x: value.delta_x,
        delta_y: value.delta_y,
        delta_z: value.delta_z,
        delta_x_rate: value.delta_x_rate,
        delta_y_rate: value.delta_y_rate,
        delta_z_rate: value.delta_z_rate,
        delta_a_f0: value.delta_a_f0,
        delta_a_f1: value.delta_a_f1,
        has_time_of_day_s: value.time_of_day_s.is_some(),
        time_of_day_s: value.time_of_day_s.unwrap_or(0),
    }
}

fn sbas_iono_delays_to_c(value: &SbasIonoDelays) -> SidereonSbasIonoDelays {
    SidereonSbasIonoDelays {
        preamble: value.preamble,
        band_number: value.band_number,
        block_id: value.block_id,
        iodi: value.iodi,
        entries: std::array::from_fn(|idx| sbas_igp_delay_to_c(&value.entries[idx])),
    }
}

fn sbas_long_half_for_index(message: &SbasMessage, index: usize) -> Option<&SbasLongTermHalf> {
    match message {
        SbasMessage::LongTermCorrections(value) => value.halves.get(index),
        SbasMessage::MixedCorrections(value) if index == 0 => Some(&value.long_term),
        _ => None,
    }
}

fn sbas_raw_data(message: &SbasMessage) -> Option<&[u8]> {
    match message {
        SbasMessage::DoNotUse(value) => Some(&value.data),
        SbasMessage::NetworkTime(value) => Some(&value.data),
        SbasMessage::GeoAlmanac(value) => Some(&value.data),
        SbasMessage::Unsupported(value) => Some(&value.data),
        _ => None,
    }
}

pub(crate) fn map_sbas_error(fn_name: &str, err: CoreError) -> SidereonStatus {
    set_last_error(format!("{fn_name}: {err}"));
    match err {
        CoreError::InvalidInput(_) | CoreError::Parse(_) => SidereonStatus::InvalidArgument,
        CoreError::Ut1OutsideCoverage(_) => SidereonStatus::Ut1OutsideCoverage,
        // `sidereon_core::Error` is non-exhaustive: a failure a later engine
        // adds keeps its variant name in the message.
        other => {
            set_last_error(format!("{fn_name}: {other} ({other:?})"));
            SidereonStatus::Solve
        }
    }
}

fn sbas_message_kind_to_c(message: &SbasMessage) -> SidereonSbasMessageKind {
    match message {
        SbasMessage::DoNotUse(_) => SidereonSbasMessageKind::DoNotUse,
        SbasMessage::PrnMask(_) => SidereonSbasMessageKind::PrnMask,
        SbasMessage::FastCorrections(_) => SidereonSbasMessageKind::FastCorrections,
        SbasMessage::Integrity(_) => SidereonSbasMessageKind::Integrity,
        SbasMessage::FastDegradation(_) => SidereonSbasMessageKind::FastDegradation,
        SbasMessage::GeoNav(_) => SidereonSbasMessageKind::GeoNav,
        SbasMessage::NetworkTime(_) => SidereonSbasMessageKind::NetworkTime,
        SbasMessage::GeoAlmanac(_) => SidereonSbasMessageKind::GeoAlmanac,
        SbasMessage::IgpMask(_) => SidereonSbasMessageKind::IgpMask,
        SbasMessage::MixedCorrections(_) => SidereonSbasMessageKind::MixedCorrections,
        SbasMessage::LongTermCorrections(_) => SidereonSbasMessageKind::LongTermCorrections,
        SbasMessage::IonoDelays(_) => SidereonSbasMessageKind::IonoDelays,
        SbasMessage::Unsupported(_) => SidereonSbasMessageKind::Unsupported,
    }
}

fn sbas_message_preamble(message: &SbasMessage) -> u8 {
    match message {
        SbasMessage::DoNotUse(m) => m.preamble,
        SbasMessage::PrnMask(m) => m.preamble,
        SbasMessage::FastCorrections(m) => m.preamble,
        SbasMessage::Integrity(m) => m.preamble,
        SbasMessage::FastDegradation(m) => m.preamble,
        SbasMessage::GeoNav(m) => m.preamble,
        SbasMessage::NetworkTime(m) => m.preamble,
        SbasMessage::GeoAlmanac(m) => m.preamble,
        SbasMessage::IgpMask(m) => m.preamble,
        SbasMessage::MixedCorrections(m) => m.preamble,
        SbasMessage::LongTermCorrections(m) => m.preamble,
        SbasMessage::IonoDelays(m) => m.preamble,
        SbasMessage::Unsupported(m) => m.preamble,
    }
}

fn sbas_igp_delay_to_c(value: &SbasIgpDelay) -> SidereonSbasIgpDelay {
    SidereonSbasIgpDelay {
        vertical_delay: value.vertical_delay,
        givei: value.givei,
    }
}

#[cfg(test)]
pub(crate) mod sbas_mask_c_tests {
    use super::*;
    use sidereon_core::sbas::{SbasFastCorrections, SbasMessage, SbasPrnMask, SpareBits};

    fn epoch(tow_s: f64) -> GnssWeekTow {
        GnssWeekTow::new(TimeScale::Gpst, 2400, tow_s).expect("valid epoch")
    }

    #[test]
    fn corrections_to_an_unassigned_mask_bit_are_counted_by_mask_number() {
        let geo = sidereon_core::sbas::sbas_prn_to_sat(120).expect("S20");
        let mut mask = [false; 210];
        mask[0] = true; // G01
        mask[70] = true; // mask number 71, future GNSS
        mask[119] = true; // SBAS PRN 120
        let mut store = SidereonSbasCorrectionStore {
            inner: SbasCorrectionStore::new(),
        };
        store
            .inner
            .ingest(
                &SbasMessage::PrnMask(SbasPrnMask {
                    preamble: 0x53,
                    iodp: 1,
                    mask,
                    reserved: SpareBits::new(),
                }),
                geo,
                epoch(10.0),
            )
            .expect("mask");
        let mut prc = [0i16; 13];
        prc[0] = 8;
        prc[1] = 16;
        prc[2] = 24;
        store
            .inner
            .ingest(
                &SbasMessage::FastCorrections(SbasFastCorrections {
                    preamble: 0x53,
                    message_type: 2,
                    iodf: 1,
                    iodp: 1,
                    prc,
                    udrei: [0u8; 13],
                    reserved: SpareBits::new(),
                }),
                geo,
                epoch(20.0),
            )
            .expect("fast corrections");

        // sidereon-core's own counts for the same store.
        let core_counts: Vec<SidereonSbasUnassignedMaskCorrections> = store
            .inner
            .unassigned_mask_corrections(geo)
            .expect("core counts for S20")
            .iter()
            .map(
                |(&mask_number, &count)| SidereonSbasUnassignedMaskCorrections {
                    mask_number,
                    count,
                },
            )
            .collect();
        let geo_token = CString::new("S20").expect("token");
        let mut present = false;
        let mut rows = [SidereonSbasUnassignedMaskCorrections {
            mask_number: 0,
            count: 0,
        }; 2];
        let mut written = 0;
        let mut required = 0;
        assert_eq!(
            unsafe {
                sidereon_sbas_store_unassigned_mask_corrections(
                    &store,
                    geo_token.as_ptr(),
                    &mut present,
                    rows.as_mut_ptr(),
                    rows.len(),
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        assert!(present);
        assert_eq!((written, required), (core_counts.len(), core_counts.len()));
        assert_eq!(&rows[..written], core_counts.as_slice());

        // sidereon-core holds no counts for a GEO that sent nothing.
        let s21 = sidereon_core::sbas::sbas_prn_to_sat(121).expect("S21");
        assert!(store.inner.unassigned_mask_corrections(s21).is_none());
        let other_geo = CString::new("S21").expect("token");
        assert_eq!(
            unsafe {
                sidereon_sbas_store_unassigned_mask_corrections(
                    &store,
                    other_geo.as_ptr(),
                    &mut present,
                    rows.as_mut_ptr(),
                    rows.len(),
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        assert!(!present);
        assert_eq!((written, required), (0, 0));
    }

    #[test]
    fn only_the_broadcast_window_converts_to_an_sbas_prn() {
        // The window edges and the tokens just outside it; the expected PRN
        // is sidereon-core's own conversion of the same satellite.
        for token in ["S20", "S58", "S19", "S59", "S99", "G01"] {
            let expected = sidereon_core::sbas::sat_to_sbas_prn(
                token.parse::<GnssSatelliteId>().expect("satellite token"),
            );
            let token = CString::new(token).expect("token");
            let mut prn = u16::MAX;
            let mut present = true;
            assert_eq!(
                unsafe {
                    sidereon_satellite_id_to_sbas_prn(token.as_ptr(), &mut prn, &mut present)
                },
                SidereonStatus::Ok
            );
            assert_eq!(present.then_some(prn), expected);
            if expected.is_none() {
                assert_eq!(prn, 0);
            }
        }
    }

    /// A store with a grid of one usable point from S20, received at `tow_s` of a GPS week.
    pub(crate) fn store_with_grid(week: u32, tow_s: f64) -> SidereonSbasCorrectionStore {
        use sidereon_core::sbas::{SbasIgpDelay, SbasIgpMask, SbasIonoDelays};
        let geo = sidereon_core::sbas::sbas_prn_to_sat(120).expect("S20");
        let mut store = SbasCorrectionStore::new();
        let mut mask = [false; 201];
        mask[0] = true;
        let mut entries: [SbasIgpDelay; 15] = core::array::from_fn(|_| SbasIgpDelay::default());
        entries[0] = SbasIgpDelay {
            vertical_delay: 8,
            givei: 0,
        };
        for (message, received_s) in [
            (
                SbasMessage::IgpMask(SbasIgpMask {
                    preamble: 0x53,
                    band_number: 0,
                    iodi: 1,
                    mask,
                    reserved: SpareBits(vec![(0, 4), (0, 1)]),
                }),
                tow_s - 1.0,
            ),
            (
                SbasMessage::IonoDelays(SbasIonoDelays {
                    preamble: 0x53,
                    band_number: 0,
                    block_id: 0,
                    iodi: 1,
                    entries,
                    reserved: SpareBits(vec![(0, 7)]),
                }),
                tow_s,
            ),
        ] {
            let received = GnssWeekTow::new(TimeScale::Gpst, week, received_s).expect("epoch");
            store.ingest(&message, geo, received).expect("message");
        }
        SidereonSbasCorrectionStore { inner: store }
    }

    #[test]
    fn inputs_for_sbas_correct_the_ionosphere() {
        let store = store_with_grid(2400, 2.0);
        // J2000 is second 561 600 of GPS week 1042.
        let grid_t = f64::from(2400 - 1042) * 604_800.0 + 2.0 - 561_600.0;
        let answers = |geo: &CStr, t: f64| unsafe {
            let mut usable = false;
            assert_eq!(
                sidereon_sbas_store_has_usable_iono_grid(&store, geo.as_ptr(), t, &mut usable),
                SidereonStatus::Ok
            );
            let mut inputs = std::mem::MaybeUninit::uninit();
            assert_eq!(
                sidereon_spp_inputs_init_for_sbas(&store, geo.as_ptr(), t, inputs.as_mut_ptr()),
                SidereonStatus::Ok
            );
            let inputs: SidereonSppInputs = inputs.assume_init();
            assert_eq!(inputs.t_rx_j2000_s, t);
            assert!(inputs.ionosphere && inputs.troposphere);
            assert_eq!(
                usable,
                store.inner.has_usable_iono_grid(
                    GnssSatelliteId::from_str(geo.to_str().expect("text")).expect("satellite"),
                    t
                )
            );
            usable
        };
        assert!(answers(c"S20", grid_t + 1.0));
        assert!(!answers(c"S20", grid_t + 7200.0));
        assert!(!answers(c"S21", grid_t + 1.0));
        unsafe {
            let mut inputs = default_spp_inputs_v2().base;
            assert_eq!(
                sidereon_spp_inputs_init_for_sbas(&store, c"S20".as_ptr(), f64::NAN, &mut inputs),
                SidereonStatus::InvalidArgument
            );
        }
    }

    #[test]
    fn test_sbas_public_control_and_early_null_checks() {
        use crate::engine_error::{
            sidereon_last_engine_error_info, sidereon_last_engine_error_payload,
            SidereonEngineErrorFamily, SidereonEngineErrorInfo,
        };

        unsafe fn trigger_refusal() {
            let malformed = b"INVALID SP3";
            let mut refused = ptr::null_mut();
            let status =
                crate::sp3::sidereon_sp3_load(malformed.as_ptr(), malformed.len(), &mut refused);
            assert_eq!(status, SidereonStatus::Sp3Parse);
            assert!(refused.is_null());
        }

        // 1. Seed through a real public refusal
        unsafe { trigger_refusal() };
        let mut info = SidereonEngineErrorInfo {
            family: SidereonEngineErrorFamily::None,
            payload_len: 0,
        };
        assert_eq!(
            unsafe { sidereon_last_engine_error_info(&mut info) },
            SidereonStatus::Ok
        );
        assert_eq!(info.family, SidereonEngineErrorFamily::Facade);
        assert!(info.payload_len > 0);

        // 2. Early null out_solution clears TLS via engine_error_operation_boundary
        let status = unsafe {
            sidereon_sbas_solve_broadcast(
                ptr::null(),
                ptr::null(),
                ptr::null(),
                0,
                ptr::null(),
                ptr::null_mut(),
            )
        };
        assert_eq!(status, SidereonStatus::NullPointer);
        assert_eq!(
            unsafe { sidereon_last_engine_error_info(&mut info) },
            SidereonStatus::Ok
        );
        assert_eq!(info.family, SidereonEngineErrorFamily::None);
        assert_eq!(info.payload_len, 0);

        // 3. Re-seed refusal before testing successful producer reset
        unsafe { trigger_refusal() };
        assert_eq!(
            unsafe { sidereon_last_engine_error_info(&mut info) },
            SidereonStatus::Ok
        );
        assert_eq!(info.family, SidereonEngineErrorFamily::Facade);
        assert!(info.payload_len > 0);

        // 4. Successful producer: valid SP3 load clears TLS
        let valid = include_bytes!("../tests/fixtures/sp3/GRG0MGXFIN_20201760000_01D_15M_ORB.SP3");
        let mut live_sp3 = ptr::null_mut();
        let status =
            unsafe { crate::sp3::sidereon_sp3_load(valid.as_ptr(), valid.len(), &mut live_sp3) };
        assert_eq!(status, SidereonStatus::Ok);
        assert!(!live_sp3.is_null());
        unsafe { crate::sp3::sidereon_sp3_free(live_sp3) };

        assert_eq!(
            unsafe { sidereon_last_engine_error_info(&mut info) },
            SidereonStatus::Ok
        );
        assert_eq!(info.family, SidereonEngineErrorFamily::None);
        assert_eq!(info.payload_len, 0);

        // 5. Pre-seed refusal into TLS and create live store handle
        let mut store = ptr::null_mut();
        assert_eq!(
            unsafe { sidereon_sbas_store_new(&mut store) },
            SidereonStatus::Ok
        );
        assert!(!store.is_null());

        unsafe { trigger_refusal() };
        let mut seed_info = SidereonEngineErrorInfo {
            family: SidereonEngineErrorFamily::None,
            payload_len: 0,
        };
        assert_eq!(
            unsafe { sidereon_last_engine_error_info(&mut seed_info) },
            SidereonStatus::Ok
        );
        assert_eq!(seed_info.family, SidereonEngineErrorFamily::Facade);
        assert!(seed_info.payload_len > 0);
        let mut seed_payload = vec![0u8; seed_info.payload_len];
        let mut written = 0;
        let mut required = 0;
        assert_eq!(
            unsafe {
                sidereon_last_engine_error_payload(
                    seed_payload.as_mut_ptr(),
                    seed_payload.len(),
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(written, seed_info.payload_len);

        let verify_seed_tls = || {
            let mut cur_info = SidereonEngineErrorInfo {
                family: SidereonEngineErrorFamily::None,
                payload_len: 0,
            };
            assert_eq!(
                unsafe { sidereon_last_engine_error_info(&mut cur_info) },
                SidereonStatus::Ok
            );
            assert_eq!(cur_info.family, SidereonEngineErrorFamily::Facade);
            assert_eq!(cur_info.payload_len, seed_info.payload_len);
            let mut cur_payload = vec![0u8; cur_info.payload_len];
            let mut w = 0;
            let mut r = 0;
            assert_eq!(
                unsafe {
                    sidereon_last_engine_error_payload(
                        cur_payload.as_mut_ptr(),
                        cur_payload.len(),
                        &mut w,
                        &mut r,
                    )
                },
                SidereonStatus::Ok
            );
            assert_eq!(cur_payload, seed_payload);
        };

        // 6. Live reader on store retains complete generic TLS
        let mut geo_written = 999;
        let mut geo_required = 999;
        assert_eq!(
            unsafe {
                sidereon_sbas_store_ready_geos(
                    store,
                    0.0,
                    ptr::null_mut(),
                    0,
                    &mut geo_written,
                    &mut geo_required,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(geo_written, 0);
        assert_eq!(geo_required, 0);
        verify_seed_tls();

        // 7. Free retains complete generic TLS
        unsafe { sidereon_sbas_store_free(store) };
        verify_seed_tls();

        // 8. Actual unrelated successful producer resets TLS
        let mut sp3_reset = ptr::null_mut();
        let status =
            unsafe { crate::sp3::sidereon_sp3_load(valid.as_ptr(), valid.len(), &mut sp3_reset) };
        assert_eq!(status, SidereonStatus::Ok);
        assert!(!sp3_reset.is_null());
        unsafe { crate::sp3::sidereon_sp3_free(sp3_reset) };

        let mut reset_info = SidereonEngineErrorInfo {
            family: SidereonEngineErrorFamily::Facade,
            payload_len: 999,
        };
        assert_eq!(
            unsafe { sidereon_last_engine_error_info(&mut reset_info) },
            SidereonStatus::Ok
        );
        assert_eq!(reset_info.family, SidereonEngineErrorFamily::None);
        assert_eq!(reset_info.payload_len, 0);
    }

    #[test]
    fn sbas_time_scale_and_split_epoch_velocity_match_core() {
        use sidereon_core::astro::time::ExactEpoch;
        use sidereon_core::observables::ObservableEphemerisSource as CoreObservableSource;
        use sidereon_core::positioning::EphemerisSource as CoreEphemerisSource;

        let nav_bytes = include_bytes!("../tests/fixtures/nav/ESBC00DNK_R_20201770000_01D_MN.rnx");
        let mut broadcast = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_broadcast_ephemeris_parse_nav(
                    nav_bytes.as_ptr(),
                    nav_bytes.len(),
                    &mut broadcast,
                )
            },
            SidereonStatus::Ok
        );
        let mut store = ptr::null_mut();
        assert_eq!(
            unsafe { sidereon_sbas_store_new(&mut store) },
            SidereonStatus::Ok
        );
        let nav_ref = unsafe { &*broadcast };
        let store_ref = unsafe { &*store };
        let geo: GnssSatelliteId = "S35".parse().expect("S35");
        let core_corrected =
            SbasCorrectedEphemeris::new(nav_ref.inner.as_ref(), &store_ref.inner, geo)
                .with_mode(SbasSolveMode::MixedAugmentation);

        let mut has_scale = false;
        let mut scale_code = 999u32;
        assert_eq!(
            unsafe {
                sidereon_sbas_query_time_scale(
                    broadcast,
                    store,
                    c"S35".as_ptr(),
                    SidereonSbasSolveMode::MixedAugmentation as u32,
                    &mut has_scale,
                    &mut scale_code,
                )
            },
            SidereonStatus::Ok
        );
        let core_scale = CoreEphemerisSource::query_time_scale(&core_corrected);
        assert_eq!(has_scale, core_scale.is_some());
        assert_eq!(
            scale_code,
            time_scale_to_c_code(core_scale.expect("SBAS query scale"))
        );

        let sat: GnssSatelliteId = "G01".parse().expect("G01");
        let selection_s = 646_329_600.0;
        let query = ExactEpoch::from_binary_j2000_seconds(646_329_599.0)
            .expect("base")
            .checked_add_binary_seconds(0.925_123_456)
            .expect("query");
        let query_handle = SidereonExactEpochQuery {
            inner: query.clone(),
        };
        let core_vel = CoreObservableSource::velocity_selected_at_epoch_query(
            &core_corrected,
            sat,
            &query,
            selection_s,
        )
        .expect("core SBAS velocity");
        let mut got_vel = [0.0; 3];
        assert_eq!(
            unsafe {
                sidereon_sbas_velocity_selected_at_epoch_query(
                    broadcast,
                    store,
                    c"S35".as_ptr(),
                    SidereonSbasSolveMode::MixedAugmentation as u32,
                    c"G01".as_ptr(),
                    &query_handle,
                    selection_s,
                    got_vel.as_mut_ptr(),
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(got_vel.map(f64::to_bits), core_vel.map(f64::to_bits));

        unsafe {
            sidereon_sbas_store_free(store);
            sidereon_broadcast_ephemeris_free(broadcast);
        }
    }
}

use sidereon_core::sbas::SbasIonoVarianceModel;

#[repr(u32)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub enum SidereonSbasIonoVarianceModel {
    RtklibAgeScaled = 0,
    Do229 = 1,
}

/// The engine's default SidereonSbasIonoVarianceModel, which a new grid has.
#[no_mangle]
pub extern "C" fn sidereon_sbas_iono_variance_model_default() -> u32 {
    match SbasIonoVarianceModel::default() {
        SbasIonoVarianceModel::Do229 => SidereonSbasIonoVarianceModel::Do229 as u32,
        _ => SidereonSbasIonoVarianceModel::RtklibAgeScaled as u32,
    }
}

fn sbas_variance_model(op: &str, model: u32) -> Result<SbasIonoVarianceModel, SidereonStatus> {
    match model {
        0 => Ok(SbasIonoVarianceModel::RtklibAgeScaled),
        1 => Ok(SbasIonoVarianceModel::Do229),
        _ => Err(extra_invalid_arg(
            op,
            "invalid SBAS ionosphere variance model",
        )),
    }
}

/// Select the variance model used when this grid is supplied to SPP. Requires
/// exclusive access for the duration of the call.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_iono_grid_set_variance_model(
    grid: *mut SidereonSbasIonoGrid,
    model: u32,
) -> SidereonStatus {
    const OP: &str = "sidereon_sbas_iono_grid_set_variance_model";
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let grid = c_try!(require_mut(grid, OP, "grid"));
        grid.inner
            .set_variance_model(c_try!(sbas_variance_model(OP, model)));
        SidereonStatus::Ok
    })
}

/// Evaluate slant delay variance using a SidereonSbasIonoVarianceModel.
/// has_value is 0 when the grid did not supply a variance, where
/// sidereon_sbas_iono_grid_slant_delay_m gives no delay for another reason than
/// its size, for an epoch that is not finite, and where the variance is beyond the
/// range of binary64.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_iono_grid_slant_variance_m2_with_model(
    grid: *const SidereonSbasIonoGrid,
    receiver: SidereonGeodetic,
    elevation_rad: f64,
    azimuth_rad: f64,
    frequency_hz: f64,
    t_j2000_s: f64,
    model: u32,
    out: *mut f64,
    has_value: *mut u8,
) -> SidereonStatus {
    const OP: &str = "sidereon_sbas_iono_grid_slant_variance_m2_with_model";
    clear_outputs!([out, has_value], [grid]);
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let grid = c_try!(require_ref(grid, OP, "grid"));
        let receiver = c_try!(geodetic_to_wgs84(OP, "receiver", receiver));
        let model = c_try!(sbas_variance_model(OP, model));
        let out = c_try!(require_out(out, OP, "out"));
        let has_value = c_try!(require_out(has_value, OP, "has_value"));
        let value = grid.inner.slant_variance_m2_with_model(
            receiver,
            elevation_rad,
            azimuth_rad,
            frequency_hz,
            t_j2000_s,
            model,
        );
        *out = value.unwrap_or(0.0);
        *has_value = u8::from(value.is_some());
        SidereonStatus::Ok
    })
}

#[test]
fn grid_longitudes_of_many_turns_and_delays_beyond_binary64() {
    // 40 * 2^600 degrees leave the remainder 40 on division by a full turn.
    let delay = |west: f64, frequency_hz: f64| {
        let igps = [(0.0, west), (0.0, 45.0), (5.0, west), (5.0, 45.0)];
        let mut delay_m = 1.0;
        let igps = igps.map(|(lat_deg, lon_deg)| {
            delay_m += 1.0;
            SidereonSbasIgpV2 {
                base: SidereonSbasIgp {
                    lat_deg,
                    lon_deg,
                    vertical_delay_m: delay_m,
                    give_variance_m2: 0.0,
                    has_give_variance_m2: false,
                },
                t0_j2000_s: 0.0,
            }
        });
        let receiver = SidereonGeodetic {
            lat_rad: 2.5_f64.to_radians(),
            lon_rad: 42.5_f64.to_radians(),
            height_m: 0.0,
        };
        let mut grid = ptr::null_mut();
        let (mut present, mut value) = (false, 1.0);
        unsafe {
            assert_eq!(
                sidereon_sbas_iono_grid_from_igps(0, igps.as_ptr(), igps.len(), &mut grid),
                SidereonStatus::Ok
            );
            assert_eq!(
                sidereon_sbas_iono_grid_slant_delay_m(
                    grid,
                    &receiver,
                    std::f64::consts::FRAC_PI_2,
                    0.0,
                    frequency_hz,
                    &mut present,
                    &mut value,
                ),
                SidereonStatus::Ok
            );
            sidereon_sbas_iono_grid_free(grid);
        }
        (present, value.to_bits())
    };
    let near = delay(40.0, 1_575_420_000.0);
    assert!(near.0);
    for west in [400.0, -3560.0, 40.0 * 2.0_f64.powi(600)] {
        assert_eq!(delay(west, 1_575_420_000.0), near, "{west}");
    }
    assert!(delay(40.0, 1.0e-140).0);
    assert_eq!(delay(40.0, 1.0e-150), (false, 0.0_f64.to_bits()));
}

#[test]
fn sbas_iono_variance_models_match_engine() {
    let mut c_igps = Vec::new();
    let mut core_igps = Vec::new();
    for lat in [35.0, 40.0, 45.0] {
        for lon in [-125.0, -120.0, -115.0] {
            c_igps.push(SidereonSbasIgpV2 {
                base: SidereonSbasIgp {
                    lat_deg: lat,
                    lon_deg: lon,
                    vertical_delay_m: 2.5,
                    give_variance_m2: 0.25,
                    has_give_variance_m2: true,
                },
                t0_j2000_s: 1_000.0,
            });
            core_igps.push(sidereon_core::sbas::SbasIgp {
                lat_deg: lat,
                lon_deg: lon,
                vertical_delay_m: 2.5,
                give_variance_m2: Some(0.25),
                t0_j2000_s: 1_000.0,
            });
        }
    }
    let mut core_grid = sidereon_core::sbas::SbasIonoGrid::new(core_igps, 3);
    let mut handle = ptr::null_mut();
    let receiver = SidereonGeodetic {
        lat_rad: 38.0_f64.to_radians(),
        lon_rad: (-121.0_f64).to_radians(),
        height_m: 100.0,
    };
    let core_rx =
        Wgs84Geodetic::new(receiver.lat_rad, receiver.lon_rad, receiver.height_m).unwrap();
    let el = 35.0_f64.to_radians();
    let az = 45.0_f64.to_radians();
    let freq = 1_575_420_000.0;
    let query_t = 1_250.0; // 250 s age so RtklibAgeScaled != Do229

    unsafe {
        assert_eq!(
            sidereon_sbas_iono_grid_from_igps(3, c_igps.as_ptr(), c_igps.len(), &mut handle),
            SidereonStatus::Ok
        );
        let mut var_rtk = 0.0;
        let mut has_rtk = 0u8;
        assert_eq!(
            sidereon_sbas_iono_grid_slant_variance_m2_with_model(
                handle,
                receiver,
                el,
                az,
                freq,
                query_t,
                SidereonSbasIonoVarianceModel::RtklibAgeScaled as u32,
                &mut var_rtk,
                &mut has_rtk
            ),
            SidereonStatus::Ok
        );
        let exp_rtk = core_grid
            .slant_variance_m2_with_model(
                core_rx,
                el,
                az,
                freq,
                query_t,
                SbasIonoVarianceModel::RtklibAgeScaled,
            )
            .unwrap();
        assert_eq!(has_rtk, 1);
        assert_eq!(var_rtk.to_bits(), exp_rtk.to_bits());

        let mut var_do229 = 0.0;
        let mut has_do229 = 0u8;
        assert_eq!(
            sidereon_sbas_iono_grid_slant_variance_m2_with_model(
                handle,
                receiver,
                el,
                az,
                freq,
                query_t,
                SidereonSbasIonoVarianceModel::Do229 as u32,
                &mut var_do229,
                &mut has_do229
            ),
            SidereonStatus::Ok
        );
        let exp_do229 = core_grid
            .slant_variance_m2_with_model(
                core_rx,
                el,
                az,
                freq,
                query_t,
                SbasIonoVarianceModel::Do229,
            )
            .unwrap();
        assert_eq!(has_do229, 1);
        assert_eq!(var_do229.to_bits(), exp_do229.to_bits());
        assert_ne!(var_rtk.to_bits(), var_do229.to_bits());

        // set_variance_model updates the handle's configured model.
        assert_eq!(
            sidereon_sbas_iono_grid_set_variance_model(
                handle,
                SidereonSbasIonoVarianceModel::Do229 as u32
            ),
            SidereonStatus::Ok
        );
        core_grid.set_variance_model(SbasIonoVarianceModel::Do229);
        assert_eq!((*handle).inner.variance_model(), core_grid.variance_model());

        // Uncovered region reports has_value = 0.
        let far_rx = SidereonGeodetic {
            lat_rad: (-30.0_f64).to_radians(),
            lon_rad: 100.0_f64.to_radians(),
            height_m: 0.0,
        };
        let mut far_var = 1.0;
        let mut has_far = 1u8;
        assert_eq!(
            sidereon_sbas_iono_grid_slant_variance_m2_with_model(
                handle,
                far_rx,
                el,
                az,
                freq,
                query_t,
                SidereonSbasIonoVarianceModel::Do229 as u32,
                &mut far_var,
                &mut has_far
            ),
            SidereonStatus::Ok
        );
        assert_eq!(has_far, 0);
        assert_eq!(far_var.to_bits(), 0.0_f64.to_bits());

        sidereon_sbas_iono_grid_free(handle);
    }
}
