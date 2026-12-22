//! Galileo HAS MT1 codec, types, helpers, and SSR store ingestion
//! (`sidereon::has` and `SsrCorrectionStore::ingest_has_mt1*`).

use super::*;
use crate::engine_error::{
    engine_error_operation_boundary, record_engine_error, SidereonEngineErrorFamily,
};
use serde_json::json;
use sidereon::has::{
    dcm_multiplier as core_dcm_multiplier,
    has_mt1_reference_j2000_s as core_has_mt1_reference_j2000_s,
    has_validity_interval_s as core_has_validity_interval_s, HasClockBlock, HasClockCorrection,
    HasClockSystem, HasCodeBias, HasCodeBiasBlock, HasGnssMask, HasMaskBlock, HasMt1Context,
    HasMt1Header, HasMt1Message, HasOrbitBlock, HasOrbitCorrection, HasPhaseBias,
    HasPhaseBiasBlock, HasPhaseBiasConversion, HAS_CLOCK_DO_NOT_USE, HAS_CLOCK_INVALID,
    HAS_CODE_BIAS_INVALID, HAS_ORBIT_ALONG_CROSS_INVALID, HAS_ORBIT_RADIAL_INVALID,
    HAS_PHASE_BIAS_INVALID,
};
use sidereon_core::ssr::{
    ActiveProvenanceStatus, HasCodeBiasIngestionRecord, HasIngestionReport,
    HasPhaseBiasIngestionRecord, IngestionActionReason, SsrSignalKey, SsrSource,
};

/// HAS orbit delta radial invalid / not available sentinel (-4096).
pub const SIDEREON_HAS_ORBIT_RADIAL_INVALID: i16 = -4096;
const _: () = assert!(SIDEREON_HAS_ORBIT_RADIAL_INVALID == HAS_ORBIT_RADIAL_INVALID);
/// HAS orbit delta along-track and cross-track invalid sentinel (-2048).
pub const SIDEREON_HAS_ORBIT_ALONG_CROSS_INVALID: i16 = -2048;
const _: () = assert!(SIDEREON_HAS_ORBIT_ALONG_CROSS_INVALID == HAS_ORBIT_ALONG_CROSS_INVALID);
/// HAS clock delta data unavailable sentinel (-4096).
pub const SIDEREON_HAS_CLOCK_INVALID: i16 = -4096;
const _: () = assert!(SIDEREON_HAS_CLOCK_INVALID == HAS_CLOCK_INVALID);
/// HAS clock delta satellite shall-not-be-used sentinel (+4095).
pub const SIDEREON_HAS_CLOCK_DO_NOT_USE: i16 = 4095;
const _: () = assert!(SIDEREON_HAS_CLOCK_DO_NOT_USE == HAS_CLOCK_DO_NOT_USE);
/// HAS code-bias invalid / not available sentinel (-1024).
pub const SIDEREON_HAS_CODE_BIAS_INVALID: i16 = -1024;
const _: () = assert!(SIDEREON_HAS_CODE_BIAS_INVALID == HAS_CODE_BIAS_INVALID);
/// HAS phase-bias invalid / not available sentinel (-1024).
pub const SIDEREON_HAS_PHASE_BIAS_INVALID: i16 = -1024;
const _: () = assert!(SIDEREON_HAS_PHASE_BIAS_INVALID == HAS_PHASE_BIAS_INVALID);

/// Decoded or caller-built Galileo HAS MT1 payload. Release with
/// `sidereon_has_mt1_message_free`.
pub struct SidereonHasMt1Message {
    pub(crate) inner: HasMt1Message,
}

/// Immutable validated HAS MT1 mask context produced by decoding a message with
/// an inline mask block. Release with `sidereon_has_mt1_context_free`.
pub struct SidereonHasMt1Context {
    pub(crate) inner: HasMt1Context,
}

/// Detailed report returned by `sidereon_ssr_store_ingest_has_mt1_with_report`.
/// Release with `sidereon_has_ingestion_report_free`.
pub struct SidereonHasIngestionReport {
    pub(crate) inner: HasIngestionReport,
}

/// Galileo HAS MT1 32-bit header fields.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SidereonHasMt1Header {
    /// Time of hour in GST seconds (0..=3599).
    pub toh_s: u16,
    /// Mask content block present.
    pub mask: bool,
    /// Orbit correction content block present.
    pub orbit: bool,
    /// Clock full-set content block present.
    pub clock_full_set: bool,
    /// Clock subset content block present.
    pub clock_subset: bool,
    /// Code-bias content block present.
    pub code_bias: bool,
    /// Phase-bias content block present.
    pub phase_bias: bool,
    /// Reserved 4-bit field.
    pub reserved: u8,
    /// Mask identifier (0..=31).
    pub mask_id: u8,
    /// IOD set identifier (0..=31).
    pub iod_set_id: u8,
}

/// Metadata for one GNSS entry inside an HAS MT1 mask block.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SidereonHasGnssMaskMeta {
    /// Constellation as `SidereonGnssSystem`.
    pub system: u32,
    /// Number of satellite PRNs in this mask.
    pub satellite_count: usize,
    /// Number of signal indices in this mask.
    pub signal_count: usize,
    /// Whether an explicit row-major cell mask is present.
    pub has_cell_mask: bool,
    /// Number of entries in the cell mask when present.
    pub cell_mask_count: usize,
    /// HAS navigation-message index.
    pub nav_message: u8,
}

/// One satellite's HAS orbit correction record.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonHasOrbitCorrection {
    /// Corrected satellite token.
    pub sat: SidereonSatelliteToken,
    /// Navigation-message index NM stated by the mask.
    pub nav_message: u8,
    /// Reference navigation issue of data.
    pub iode: u32,
    /// Whether `radial_m` is available.
    pub has_radial_m: bool,
    /// Delta radial in metres, when available.
    pub radial_m: f64,
    /// Whether `along_m` is available.
    pub has_along_m: bool,
    /// Delta along-track in metres, when available.
    pub along_m: f64,
    /// Whether `cross_m` is available.
    pub has_cross_m: bool,
    /// Delta cross-track in metres, when available.
    pub cross_m: f64,
}

/// Per-GNSS clock multiplier entry in an HAS clock block.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SidereonHasClockSystem {
    /// Constellation as `SidereonGnssSystem`.
    pub system: u32,
    /// Delta clock multiplier index (0..=3).
    pub multiplier_index: u8,
}

/// One satellite's HAS clock correction record.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonHasClockCorrection {
    /// Corrected satellite token.
    pub sat: SidereonSatelliteToken,
    /// Navigation-message index NM stated by the mask.
    pub nav_message: u8,
    /// Whether `correction_m` is available.
    pub has_correction_m: bool,
    /// Delta clock in metres, when available.
    pub correction_m: f64,
    /// Whether the satellite shall not be used (sentinel +4095).
    pub do_not_use: bool,
}

/// One satellite signal's HAS code-bias record.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonHasCodeBias {
    /// Corrected satellite token.
    pub sat: SidereonSatelliteToken,
    /// HAS signal index.
    pub signal_id: u8,
    /// Whether `bias_m` is available.
    pub has_bias_m: bool,
    /// Code bias in metres, when available.
    pub bias_m: f64,
}

/// One satellite signal's HAS phase-bias record.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonHasPhaseBias {
    /// Corrected satellite token.
    pub sat: SidereonSatelliteToken,
    /// HAS signal index.
    pub signal_id: u8,
    /// Whether `bias_cycles` is available.
    pub has_bias_cycles: bool,
    /// Phase bias in cycles, when available.
    pub bias_cycles: f64,
    /// Phase discontinuity indicator.
    pub discontinuity_indicator: u8,
}

/// Status of converting an HAS phase bias from cycles to metres.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidereonHasPhaseBiasConversionKind {
    /// Converted to metres with carrier frequency.
    Available = 0,
    /// Transmitted as unavailable sentinel.
    TransmittedUnavailable = 1,
    /// Carrier frequency is unknown or unassigned for this satellite/signal.
    UnknownSignal = 2,
    /// Numerical input is non-finite or invalid.
    InvalidInput = 3,
}

/// Result of converting an HAS phase bias from cycles to metres.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SidereonHasPhaseBiasConversion {
    /// Conversion outcome.
    pub kind: SidereonHasPhaseBiasConversionKind,
    /// Phase bias in metres when `kind == Available`.
    pub bias_m: f64,
    /// Carrier frequency in Hz when `kind == Available`.
    pub frequency_hz: f64,
}

/// Action outcome and reason for an ingested HAS bias record.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidereonHasIngestionActionReason {
    /// Initial record accepted into store.
    AcceptedInitialRecord = 0,
    /// Newer record accepted and replaced older record.
    AcceptedNewerRecord = 1,
    /// Usable record accepted over equal-epoch unavailable.
    AcceptedUsableOverUnavailable = 2,
    /// Updated record accepted at equal epoch.
    AcceptedUpdatedRecord = 3,
    /// First unavailable record stored with full metadata.
    AcceptedFirstUnavailableWithMetadata = 4,
    /// Newer unavailable record cleared older HAS record.
    AcceptedUnavailableClearingOlderHas = 5,
    /// Active RTCM record retained when HAS unavailable arrived.
    RetainedActiveRtcmOnHasUnavailable = 6,
    /// Equal-epoch equivalent unavailable record retained.
    RetainedEquivalentUnavailable = 7,
    /// Record refused because older than established HAS watermark.
    RefusedOlderThanWatermark = 8,
    /// Unavailable record refused under equal-epoch usable record.
    RefusedEqualEpochUnavailableUnderUsable = 9,
    /// Future engine variant.
    Unknown = 999,
}

/// Resulting active provenance status of an ingested HAS bias record.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidereonHasActiveProvenanceStatus {
    /// Active entry is Galileo HAS usable.
    ActiveHasUsable = 0,
    /// Active entry is Galileo HAS unavailable.
    ActiveHasUnavailable = 1,
    /// Active entry is RTCM SSR usable.
    ActiveRtcmUsable = 2,
    /// No active entry present.
    NoActiveEntry = 3,
}

/// Diagnostic report row for one HAS code-bias record evaluated during ingestion.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonHasCodeBiasIngestionRecord {
    /// Corrected satellite token.
    pub sat: SidereonSatelliteToken,
    /// Raw HAS signal index as transmitted.
    pub raw_signal_id: u8,
    /// Whether the signal resolved to a physical RINEX band/attribute code.
    pub has_physical_signal: bool,
    /// Physical RINEX 3 band/attribute bytes (`"1C"`, etc., NUL-padded) when present.
    pub physical_signal_code: [u8; 4],
    /// Source format code (`0` RTCM SSR, `1` Galileo HAS, `2` IGS SSR).
    pub source: u32,
    /// Provider identifier.
    pub provider_id: u16,
    /// Solution identifier.
    pub solution_id: u8,
    /// Reference epoch, seconds since J2000.
    pub ref_epoch_j2000_s: f64,
    /// Whether `native_bias_m` is available.
    pub has_native_bias_m: bool,
    /// Transmitted code bias in metres, when available.
    pub native_bias_m: f64,
    /// Ingestion decision reason.
    pub reason: SidereonHasIngestionActionReason,
    /// Resulting active provenance status.
    pub resulting_status: SidereonHasActiveProvenanceStatus,
}

/// Diagnostic report row for one HAS phase-bias record evaluated during ingestion.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonHasPhaseBiasIngestionRecord {
    /// Corrected satellite token.
    pub sat: SidereonSatelliteToken,
    /// Raw HAS signal index as transmitted.
    pub raw_signal_id: u8,
    /// Whether the signal resolved to a physical RINEX band/attribute code.
    pub has_physical_signal: bool,
    /// Physical RINEX 3 band/attribute bytes (`"1C"`, etc., NUL-padded) when present.
    pub physical_signal_code: [u8; 4],
    /// Source format code (`0` RTCM SSR, `1` Galileo HAS, `2` IGS SSR).
    pub source: u32,
    /// Provider identifier.
    pub provider_id: u16,
    /// Solution identifier.
    pub solution_id: u8,
    /// Reference epoch, seconds since J2000.
    pub ref_epoch_j2000_s: f64,
    /// Whether `native_cycles` is available.
    pub has_native_cycles: bool,
    /// Transmitted phase bias in cycles, when available.
    pub native_cycles: f64,
    /// Transmitted phase discontinuity indicator.
    pub pdi: u8,
    /// Whether a continuity token is present.
    pub has_continuity_token: bool,
    /// Continuity token arc generation, when present.
    pub continuity_generation: u32,
    /// Ingestion decision reason.
    pub reason: SidereonHasIngestionActionReason,
    /// Resulting active provenance status.
    pub resulting_status: SidereonHasActiveProvenanceStatus,
}

fn map_has_core_error(fn_name: &str, err: sidereon_core::Error) -> SidereonStatus {
    let (kind, status) = match &err {
        sidereon_core::Error::Parse(_) => ("parse", SidereonStatus::InvalidArgument),
        sidereon_core::Error::InvalidInput(_) => ("invalid_input", SidereonStatus::InvalidArgument),
        _ => ("core_error", SidereonStatus::InvalidArgument),
    };
    record_engine_error(
        SidereonEngineErrorFamily::Has,
        fn_name,
        json!({
            "kind": kind,
            "fields": { "message": err.to_string() },
        }),
    );
    set_last_error(format!("{fn_name}: {err}"));
    status
}

unsafe fn copy_has_slice<T: Copy>(
    fn_name: &str,
    out_name: &str,
    values: &[T],
    out: *mut T,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    match copy_prefix_to_c(
        fn_name,
        out_name,
        values,
        out,
        len,
        out_written,
        out_required,
    ) {
        Ok(()) => SidereonStatus::Ok,
        Err(status) => status,
    }
}

unsafe fn parse_has_sat_token(
    fn_name: &str,
    token: &SidereonSatelliteToken,
) -> Result<GnssSatelliteId, SidereonStatus> {
    parse_satellite_token(fn_name, token.bytes.as_ptr())
}

fn has_header_to_c(h: HasMt1Header) -> SidereonHasMt1Header {
    SidereonHasMt1Header {
        toh_s: h.toh_s,
        mask: h.mask,
        orbit: h.orbit,
        clock_full_set: h.clock_full_set,
        clock_subset: h.clock_subset,
        code_bias: h.code_bias,
        phase_bias: h.phase_bias,
        reserved: h.reserved,
        mask_id: h.mask_id,
        iod_set_id: h.iod_set_id,
    }
}

fn has_header_from_c(h: SidereonHasMt1Header) -> HasMt1Header {
    HasMt1Header {
        toh_s: h.toh_s,
        mask: h.mask,
        orbit: h.orbit,
        clock_full_set: h.clock_full_set,
        clock_subset: h.clock_subset,
        code_bias: h.code_bias,
        phase_bias: h.phase_bias,
        reserved: h.reserved,
        mask_id: h.mask_id,
        iod_set_id: h.iod_set_id,
    }
}

fn has_gnss_mask_meta(mask: &HasGnssMask) -> SidereonHasGnssMaskMeta {
    SidereonHasGnssMaskMeta {
        system: gnss_system_to_c(mask.system) as u32,
        satellite_count: mask.satellites.len(),
        signal_count: mask.signals.len(),
        has_cell_mask: mask.cell_mask.is_some(),
        cell_mask_count: mask.cell_mask.as_ref().map_or(0, Vec::len),
        nav_message: mask.nav_message,
    }
}

fn has_orbit_to_c(rec: HasOrbitCorrection) -> SidereonHasOrbitCorrection {
    SidereonHasOrbitCorrection {
        sat: satellite_token(rec.sat),
        nav_message: rec.nav_message,
        iode: rec.iode,
        has_radial_m: rec.radial_m.is_some(),
        radial_m: rec.radial_m.unwrap_or(0.0),
        has_along_m: rec.along_m.is_some(),
        along_m: rec.along_m.unwrap_or(0.0),
        has_cross_m: rec.cross_m.is_some(),
        cross_m: rec.cross_m.unwrap_or(0.0),
    }
}

unsafe fn has_orbit_from_c(
    fn_name: &str,
    rec: SidereonHasOrbitCorrection,
) -> Result<HasOrbitCorrection, SidereonStatus> {
    let sat = parse_has_sat_token(fn_name, &rec.sat)?;
    Ok(HasOrbitCorrection {
        sat,
        nav_message: rec.nav_message,
        iode: rec.iode,
        radial_m: rec.has_radial_m.then_some(rec.radial_m),
        along_m: rec.has_along_m.then_some(rec.along_m),
        cross_m: rec.has_cross_m.then_some(rec.cross_m),
    })
}

fn has_clock_system_to_c(sys: HasClockSystem) -> SidereonHasClockSystem {
    SidereonHasClockSystem {
        system: gnss_system_to_c(sys.system) as u32,
        multiplier_index: sys.multiplier_index,
    }
}

fn has_clock_system_from_c(
    fn_name: &str,
    sys: SidereonHasClockSystem,
) -> Result<HasClockSystem, SidereonStatus> {
    let system = gnss_system_from_c_code(fn_name, "system", sys.system)?;
    Ok(HasClockSystem {
        system,
        multiplier_index: sys.multiplier_index,
    })
}

fn has_clock_to_c(rec: HasClockCorrection) -> SidereonHasClockCorrection {
    SidereonHasClockCorrection {
        sat: satellite_token(rec.sat),
        nav_message: rec.nav_message,
        has_correction_m: rec.correction_m.is_some(),
        correction_m: rec.correction_m.unwrap_or(0.0),
        do_not_use: rec.do_not_use,
    }
}

unsafe fn has_clock_from_c(
    fn_name: &str,
    rec: SidereonHasClockCorrection,
) -> Result<HasClockCorrection, SidereonStatus> {
    let sat = parse_has_sat_token(fn_name, &rec.sat)?;
    Ok(HasClockCorrection {
        sat,
        nav_message: rec.nav_message,
        correction_m: rec.has_correction_m.then_some(rec.correction_m),
        do_not_use: rec.do_not_use,
    })
}

fn has_code_bias_to_c(rec: HasCodeBias) -> SidereonHasCodeBias {
    SidereonHasCodeBias {
        sat: satellite_token(rec.sat),
        signal_id: rec.signal_id,
        has_bias_m: rec.bias_m.is_some(),
        bias_m: rec.bias_m.unwrap_or(0.0),
    }
}

unsafe fn has_code_bias_from_c(
    fn_name: &str,
    rec: SidereonHasCodeBias,
) -> Result<HasCodeBias, SidereonStatus> {
    let sat = parse_has_sat_token(fn_name, &rec.sat)?;
    Ok(HasCodeBias {
        sat,
        signal_id: rec.signal_id,
        bias_m: rec.has_bias_m.then_some(rec.bias_m),
    })
}

fn has_phase_bias_to_c(rec: HasPhaseBias) -> SidereonHasPhaseBias {
    SidereonHasPhaseBias {
        sat: satellite_token(rec.sat),
        signal_id: rec.signal_id,
        has_bias_cycles: rec.bias_cycles.is_some(),
        bias_cycles: rec.bias_cycles.unwrap_or(0.0),
        discontinuity_indicator: rec.discontinuity_indicator,
    }
}

unsafe fn has_phase_bias_from_c(
    fn_name: &str,
    rec: SidereonHasPhaseBias,
) -> Result<HasPhaseBias, SidereonStatus> {
    let sat = parse_has_sat_token(fn_name, &rec.sat)?;
    Ok(HasPhaseBias {
        sat,
        signal_id: rec.signal_id,
        bias_cycles: rec.has_bias_cycles.then_some(rec.bias_cycles),
        discontinuity_indicator: rec.discontinuity_indicator,
    })
}

fn ssr_source_to_u32(source: SsrSource) -> u32 {
    match source {
        SsrSource::RtcmSsr => 0,
        SsrSource::GalileoHas => 1,
        SsrSource::IgsSsr => 2,
    }
}

fn ingestion_reason_to_c(reason: IngestionActionReason) -> SidereonHasIngestionActionReason {
    match reason {
        IngestionActionReason::AcceptedInitialRecord => {
            SidereonHasIngestionActionReason::AcceptedInitialRecord
        }
        IngestionActionReason::AcceptedNewerRecord => {
            SidereonHasIngestionActionReason::AcceptedNewerRecord
        }
        IngestionActionReason::AcceptedUsableOverUnavailable => {
            SidereonHasIngestionActionReason::AcceptedUsableOverUnavailable
        }
        IngestionActionReason::AcceptedUpdatedRecord => {
            SidereonHasIngestionActionReason::AcceptedUpdatedRecord
        }
        IngestionActionReason::AcceptedFirstUnavailableWithMetadata => {
            SidereonHasIngestionActionReason::AcceptedFirstUnavailableWithMetadata
        }
        IngestionActionReason::AcceptedUnavailableClearingOlderHas => {
            SidereonHasIngestionActionReason::AcceptedUnavailableClearingOlderHas
        }
        IngestionActionReason::RetainedActiveRtcmOnHasUnavailable => {
            SidereonHasIngestionActionReason::RetainedActiveRtcmOnHasUnavailable
        }
        IngestionActionReason::RetainedEquivalentUnavailable => {
            SidereonHasIngestionActionReason::RetainedEquivalentUnavailable
        }
        IngestionActionReason::RefusedOlderThanWatermark => {
            SidereonHasIngestionActionReason::RefusedOlderThanWatermark
        }
        IngestionActionReason::RefusedEqualEpochUnavailableUnderUsable => {
            SidereonHasIngestionActionReason::RefusedEqualEpochUnavailableUnderUsable
        }
        _ => SidereonHasIngestionActionReason::Unknown,
    }
}

fn provenance_status_to_c(status: ActiveProvenanceStatus) -> SidereonHasActiveProvenanceStatus {
    match status {
        ActiveProvenanceStatus::ActiveHasUsable => {
            SidereonHasActiveProvenanceStatus::ActiveHasUsable
        }
        ActiveProvenanceStatus::ActiveHasUnavailable => {
            SidereonHasActiveProvenanceStatus::ActiveHasUnavailable
        }
        ActiveProvenanceStatus::ActiveRtcmUsable => {
            SidereonHasActiveProvenanceStatus::ActiveRtcmUsable
        }
        ActiveProvenanceStatus::NoActiveEntry => SidereonHasActiveProvenanceStatus::NoActiveEntry,
    }
}

fn signal_key_to_c(key: SsrSignalKey) -> (bool, [u8; 4]) {
    let mut code = [0u8; 4];
    match key {
        SsrSignalKey::Physical(signal) => {
            let text = signal.code().to_string();
            for (dst, src) in code.iter_mut().zip(text.as_bytes()) {
                *dst = *src;
            }
            (true, code)
        }
        SsrSignalKey::Unknown(_) => (false, code),
    }
}

fn has_code_ingestion_to_c(rec: &HasCodeBiasIngestionRecord) -> SidereonHasCodeBiasIngestionRecord {
    let (has_physical_signal, physical_signal_code) = signal_key_to_c(rec.key);
    SidereonHasCodeBiasIngestionRecord {
        sat: satellite_token(rec.sat),
        raw_signal_id: rec.signal.index(),
        has_physical_signal,
        physical_signal_code,
        source: ssr_source_to_u32(rec.source),
        provider_id: rec.solution.provider_id,
        solution_id: rec.solution.solution_id,
        ref_epoch_j2000_s: rec.ref_epoch_j2000_s,
        has_native_bias_m: rec.native_bias_m.is_some(),
        native_bias_m: rec.native_bias_m.unwrap_or(0.0),
        reason: ingestion_reason_to_c(rec.reason),
        resulting_status: provenance_status_to_c(rec.resulting_status),
    }
}

fn has_phase_ingestion_to_c(
    rec: &HasPhaseBiasIngestionRecord,
) -> SidereonHasPhaseBiasIngestionRecord {
    let (has_physical_signal, physical_signal_code) = signal_key_to_c(rec.key);
    SidereonHasPhaseBiasIngestionRecord {
        sat: satellite_token(rec.sat),
        raw_signal_id: rec.signal.index(),
        has_physical_signal,
        physical_signal_code,
        source: ssr_source_to_u32(rec.source),
        provider_id: rec.solution.provider_id,
        solution_id: rec.solution.solution_id,
        ref_epoch_j2000_s: rec.ref_epoch_j2000_s,
        has_native_cycles: rec.native_cycles.is_some(),
        native_cycles: rec.native_cycles.unwrap_or(0.0),
        pdi: rec.pdi,
        has_continuity_token: rec.continuity_token.is_some(),
        continuity_generation: rec.continuity_token.map_or(0, |token| token.generation()),
        reason: ingestion_reason_to_c(rec.reason),
        resulting_status: provenance_status_to_c(rec.resulting_status),
    }
}

/// Delta clock multiplier value for a 2-bit HAS DCM index (`sidereon::has::dcm_multiplier`).
#[no_mangle]
pub extern "C" fn sidereon_has_dcm_multiplier(value: u8) -> f64 {
    core_dcm_multiplier(value)
}

/// Resolve an HAS MT1 time-of-hour to J2000 seconds using the GST reception
/// epoch (`sidereon::has::has_mt1_reference_j2000_s`).
///
/// Safety: reception_gst must point to a SidereonGnssWeekTow; out_j2000_s must
/// point to writable double storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_has_mt1_reference_j2000_s(
    reception_gst: *const SidereonGnssWeekTow,
    toh_s: u16,
    out_j2000_s: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_has_mt1_reference_j2000_s";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_j2000_s = c_try!(require_out(out_j2000_s, OP, "out_j2000_s"));
        *out_j2000_s = 0.0;
        let reception = c_try!(require_ref(reception_gst, OP, "reception_gst"));
        let reception = c_try!(gnss_week_tow_from_c(OP, reception));
        match core_has_mt1_reference_j2000_s(reception, toh_s) {
            Ok(epoch_s) => {
                *out_j2000_s = epoch_s;
                SidereonStatus::Ok
            }
            Err(err) => map_has_core_error(OP, err),
        }
    })
}

/// HAS validity interval in seconds for a 4-bit VI index
/// (`sidereon::has::has_validity_interval_s`).
///
/// Safety: out_has_value and out_seconds must point to disjoint writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_has_validity_interval_s(
    index: u8,
    out_has_value: *mut bool,
    out_seconds: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_has_validity_interval_s";
    clear_outputs!([out_has_value, out_seconds], []);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        if !out_has_value.is_null() && !out_seconds.is_null() {
            let outputs = [
                Some((
                    c_try!(checked_output_range(OP, out_has_value, 1, "out_has_value")),
                    "out_has_value",
                )),
                Some((
                    c_try!(checked_output_range(OP, out_seconds, 1, "out_seconds")),
                    "out_seconds",
                )),
            ];
            c_try!(reject_overlapping_optional_outputs(OP, &outputs));
        }
        let out_has_value = c_try!(require_out(out_has_value, OP, "out_has_value"));
        let out_seconds = c_try!(require_out(out_seconds, OP, "out_seconds"));
        *out_has_value = false;
        *out_seconds = 0.0;
        if let Some(seconds) = core_has_validity_interval_s(index) {
            *out_has_value = true;
            *out_seconds = seconds;
        }
        SidereonStatus::Ok
    })
}

/// Convert an HAS phase-bias record from cycles to metres and carrier frequency
/// (`HasPhaseBias::conversion`).
///
/// Safety: record and out_conversion must point to valid storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_has_phase_bias_conversion(
    record: *const SidereonHasPhaseBias,
    out_conversion: *mut SidereonHasPhaseBiasConversion,
) -> SidereonStatus {
    const OP: &str = "sidereon_has_phase_bias_conversion";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_conversion, OP, "out_conversion"));
        *out = SidereonHasPhaseBiasConversion {
            kind: SidereonHasPhaseBiasConversionKind::InvalidInput,
            bias_m: 0.0,
            frequency_hz: 0.0,
        };
        let record = c_try!(require_ref(record, OP, "record"));
        let core_rec = c_try!(has_phase_bias_from_c(OP, *record));
        *out = match core_rec.conversion() {
            HasPhaseBiasConversion::Available {
                bias_m,
                frequency_hz,
            } => SidereonHasPhaseBiasConversion {
                kind: SidereonHasPhaseBiasConversionKind::Available,
                bias_m,
                frequency_hz,
            },
            HasPhaseBiasConversion::TransmittedUnavailable => SidereonHasPhaseBiasConversion {
                kind: SidereonHasPhaseBiasConversionKind::TransmittedUnavailable,
                bias_m: 0.0,
                frequency_hz: 0.0,
            },
            HasPhaseBiasConversion::UnknownSignal => SidereonHasPhaseBiasConversion {
                kind: SidereonHasPhaseBiasConversionKind::UnknownSignal,
                bias_m: 0.0,
                frequency_hz: 0.0,
            },
            HasPhaseBiasConversion::InvalidInput => SidereonHasPhaseBiasConversion {
                kind: SidereonHasPhaseBiasConversionKind::InvalidInput,
                bias_m: 0.0,
                frequency_hz: 0.0,
            },
        };
        SidereonStatus::Ok
    })
}

/// Convert an HAS phase-bias record to metres when available (`HasPhaseBias::bias_m`).
///
/// Safety: record must point to a SidereonHasPhaseBias; out_has_bias and
/// out_bias_m must point to disjoint writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_has_phase_bias_m(
    record: *const SidereonHasPhaseBias,
    out_has_bias: *mut bool,
    out_bias_m: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_has_phase_bias_m";
    clear_outputs!([out_has_bias, out_bias_m], [record]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        if !out_has_bias.is_null() && !out_bias_m.is_null() {
            let outputs = [
                Some((
                    c_try!(checked_output_range(OP, out_has_bias, 1, "out_has_bias")),
                    "out_has_bias",
                )),
                Some((
                    c_try!(checked_output_range(OP, out_bias_m, 1, "out_bias_m")),
                    "out_bias_m",
                )),
            ];
            c_try!(reject_overlapping_optional_outputs(OP, &outputs));
        }
        let out_has_bias = c_try!(require_out(out_has_bias, OP, "out_has_bias"));
        let out_bias_m = c_try!(require_out(out_bias_m, OP, "out_bias_m"));
        *out_has_bias = false;
        *out_bias_m = 0.0;
        let record = c_try!(require_ref(record, OP, "record"));
        let core_rec = c_try!(has_phase_bias_from_c(OP, *record));
        if let Some(bias_m) = core_rec.bias_m() {
            *out_has_bias = true;
            *out_bias_m = bias_m;
        }
        SidereonStatus::Ok
    })
}

/// Create an empty HAS MT1 message with the supplied header. Release with
/// `sidereon_has_mt1_message_free`.
///
/// Safety: header must point to a SidereonHasMt1Header; out_message must point
/// to writable handle-pointer storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_has_mt1_message_new(
    header: *const SidereonHasMt1Header,
    out_message: *mut *mut SidereonHasMt1Message,
) -> SidereonStatus {
    const OP: &str = "sidereon_has_mt1_message_new";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_message = c_try!(require_out(out_message, OP, "out_message"));
        *out_message = ptr::null_mut();
        let header = c_try!(require_ref(header, OP, "header"));
        write_boxed_handle(
            out_message,
            SidereonHasMt1Message {
                inner: HasMt1Message {
                    header: has_header_from_c(*header),
                    mask: None,
                    orbit: None,
                    clock_full_set: None,
                    clock_subset: None,
                    code_bias: None,
                    phase_bias: None,
                    padding_bits: Vec::new(),
                },
            },
        );
        SidereonStatus::Ok
    })
}

/// Decode one recovered Galileo HAS MT1 payload statelessly (`HasMt1Message::decode`).
/// Release with `sidereon_has_mt1_message_free`.
///
/// Safety: body must point to body_len readable bytes (or NULL if 0);
/// out_message must point to writable handle-pointer storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_has_mt1_message_decode(
    body: *const u8,
    body_len: usize,
    out_message: *mut *mut SidereonHasMt1Message,
) -> SidereonStatus {
    const OP: &str = "sidereon_has_mt1_message_decode";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_message = c_try!(require_out(out_message, OP, "out_message"));
        *out_message = ptr::null_mut();
        let bytes = c_try!(require_slice(body, body_len, OP, "body"));
        match HasMt1Message::decode(bytes) {
            Ok(inner) => {
                write_boxed_handle(out_message, SidereonHasMt1Message { inner });
                SidereonStatus::Ok
            }
            Err(err) => map_has_core_error(OP, err),
        }
    })
}

/// Decode one recovered Galileo HAS MT1 payload using an optional prior
/// `SidereonHasMt1Context` (`HasMt1Message::decode_with_context`). If the
/// decoded payload carries an inline mask block and `out_yielded_context` is
/// non-NULL, writes a newly owned `SidereonHasMt1Context` handle there;
/// otherwise sets `*out_yielded_context` to NULL.
///
/// Safety: body must point to body_len readable bytes; context may be NULL or a
/// live handle; out_message must point to writable handle-pointer storage;
/// out_yielded_context may be NULL or point to disjoint writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_has_mt1_message_decode_with_context(
    body: *const u8,
    body_len: usize,
    context: *const SidereonHasMt1Context,
    out_message: *mut *mut SidereonHasMt1Message,
    out_yielded_context: *mut *mut SidereonHasMt1Context,
) -> SidereonStatus {
    const OP: &str = "sidereon_has_mt1_message_decode_with_context";
    clear_outputs!([out_message, out_yielded_context], [body => body_len, context]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        if !out_message.is_null() && !out_yielded_context.is_null() {
            let outputs = [
                Some((
                    c_try!(checked_output_range(OP, out_message, 1, "out_message")),
                    "out_message",
                )),
                Some((
                    c_try!(checked_output_range(
                        OP,
                        out_yielded_context,
                        1,
                        "out_yielded_context"
                    )),
                    "out_yielded_context",
                )),
            ];
            c_try!(reject_overlapping_optional_outputs(OP, &outputs));
        }
        let out_message = c_try!(require_out(out_message, OP, "out_message"));
        c_try!(reject_output_overlaps_handle(
            OP,
            out_message,
            "out_message",
            context,
            "context"
        ));
        *out_message = ptr::null_mut();
        if !out_yielded_context.is_null() {
            c_try!(reject_output_overlaps_handle(
                OP,
                out_yielded_context,
                "out_yielded_context",
                context,
                "context"
            ));
            *out_yielded_context = ptr::null_mut();
        }
        let bytes = c_try!(require_slice(body, body_len, OP, "body"));
        let ctx_ref = if context.is_null() {
            None
        } else {
            Some(&(*context).inner)
        };
        match HasMt1Message::decode_with_context(bytes, ctx_ref) {
            Ok((inner, yielded)) => {
                write_boxed_handle(out_message, SidereonHasMt1Message { inner });
                if !out_yielded_context.is_null() {
                    if let Some(ctx) = yielded {
                        write_boxed_handle(
                            out_yielded_context,
                            SidereonHasMt1Context { inner: ctx },
                        );
                    }
                }
                SidereonStatus::Ok
            }
            Err(err) => map_has_core_error(OP, err),
        }
    })
}

/// Encode an HAS MT1 message to bytes (`HasMt1Message::encode`), following the
/// variable-length buffer contract.
///
/// Safety: message must be live; out_bytes may be NULL when out_len is 0;
/// out_written and out_required must point to disjoint writable size_t storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_has_mt1_message_encode(
    message: *const SidereonHasMt1Message,
    out_bytes: *mut u8,
    out_len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_has_mt1_message_encode";
    clear_outputs!([out_written, out_required; out_bytes => out_len], [message]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let message = c_try!(require_ref(message, OP, "message"));
        match message.inner.encode() {
            Ok(bytes) => copy_has_slice(
                OP,
                "out_bytes",
                &bytes,
                out_bytes,
                out_len,
                out_written,
                out_required,
            ),
            Err(err) => {
                let _ = init_copy_counts(OP, out_written, out_required);
                map_has_core_error(OP, err)
            }
        }
    })
}

/// Encode an HAS MT1 message to bytes with an optional prior mask context
/// (`HasMt1Message::encode_with_context`), following the variable-length buffer
/// contract.
///
/// Safety: message must be live; context may be NULL or live; out_bytes may be
/// NULL when out_len is 0; out_written and out_required must point to disjoint
/// writable size_t storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_has_mt1_message_encode_with_context(
    message: *const SidereonHasMt1Message,
    context: *const SidereonHasMt1Context,
    out_bytes: *mut u8,
    out_len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_has_mt1_message_encode_with_context";
    clear_outputs!([out_written, out_required; out_bytes => out_len], [message, context]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let message = c_try!(require_ref(message, OP, "message"));
        let ctx_ref = if context.is_null() {
            None
        } else {
            Some(&(*context).inner)
        };
        match message.inner.encode_with_context(ctx_ref) {
            Ok(bytes) => copy_has_slice(
                OP,
                "out_bytes",
                &bytes,
                out_bytes,
                out_len,
                out_written,
                out_required,
            ),
            Err(err) => {
                let _ = init_copy_counts(OP, out_written, out_required);
                map_has_core_error(OP, err)
            }
        }
    })
}

/// Release an HAS MT1 message handle. Passing NULL is a no-op.
///
/// Safety: message must be NULL or a live handle from an HAS message constructor.
#[no_mangle]
pub unsafe extern "C" fn sidereon_has_mt1_message_free(message: *mut SidereonHasMt1Message) {
    ffi_boundary("sidereon_has_mt1_message_free", (), || free_boxed(message));
}

/// Release an HAS MT1 context handle. Passing NULL is a no-op.
///
/// Safety: context must be NULL or a live handle from decode_with_context.
#[no_mangle]
pub unsafe extern "C" fn sidereon_has_mt1_context_free(context: *mut SidereonHasMt1Context) {
    ffi_boundary("sidereon_has_mt1_context_free", (), || free_boxed(context));
}

/// Read the header of an HAS MT1 message.
///
/// Safety: message must be live; out_header must point to writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_has_mt1_message_header(
    message: *const SidereonHasMt1Message,
    out_header: *mut SidereonHasMt1Header,
) -> SidereonStatus {
    const OP: &str = "sidereon_has_mt1_message_header";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_header = c_try!(require_out(out_header, OP, "out_header"));
        *out_header = SidereonHasMt1Header::default();
        let message = c_try!(require_ref(message, OP, "message"));
        *out_header = has_header_to_c(message.inner.header);
        SidereonStatus::Ok
    })
}

/// Set or initialize the mask block reserved field on an HAS MT1 message.
///
/// Safety: message must be a live mutable handle.
#[no_mangle]
pub unsafe extern "C" fn sidereon_has_mt1_message_set_mask_reserved(
    message: *mut SidereonHasMt1Message,
    reserved: u8,
) -> SidereonStatus {
    const OP: &str = "sidereon_has_mt1_message_set_mask_reserved";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let message = c_try!(require_mut(message, OP, "message"));
        let mask = message.inner.mask.get_or_insert_with(|| HasMaskBlock {
            systems: Vec::new(),
            reserved: 0,
        });
        mask.reserved = reserved;
        message.inner.header.mask = true;
        SidereonStatus::Ok
    })
}

/// Append one GNSS mask entry to an HAS MT1 message's mask block.
/// Pass `cell_mask = NULL` and `cell_mask_count = 0` when no cell mask is set.
///
/// Safety: message must be a live mutable handle; pointer slices must match their counts.
#[allow(clippy::too_many_arguments)]
#[no_mangle]
pub unsafe extern "C" fn sidereon_has_mt1_message_add_gnss_mask(
    message: *mut SidereonHasMt1Message,
    system: u32,
    satellites: *const u8,
    satellite_count: usize,
    signals: *const u8,
    signal_count: usize,
    has_cell_mask: bool,
    cell_mask: *const bool,
    cell_mask_count: usize,
    nav_message: u8,
) -> SidereonStatus {
    const OP: &str = "sidereon_has_mt1_message_add_gnss_mask";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let message = c_try!(require_mut(message, OP, "message"));
        let system = c_try!(gnss_system_from_c_code(OP, "system", system));
        let satellites =
            c_try!(require_slice(satellites, satellite_count, OP, "satellites")).to_vec();
        let signals = c_try!(require_slice(signals, signal_count, OP, "signals")).to_vec();
        let cell_mask = if has_cell_mask {
            Some(c_try!(require_slice(cell_mask, cell_mask_count, OP, "cell_mask")).to_vec())
        } else {
            None
        };
        let mask = message.inner.mask.get_or_insert_with(|| HasMaskBlock {
            systems: Vec::new(),
            reserved: 0,
        });
        mask.systems.push(HasGnssMask {
            system,
            satellites,
            signals,
            cell_mask,
            nav_message,
        });
        message.inner.header.mask = true;
        SidereonStatus::Ok
    })
}

/// Clear the mask block from an HAS MT1 message.
///
/// Safety: message must be a live mutable handle.
#[no_mangle]
pub unsafe extern "C" fn sidereon_has_mt1_message_clear_mask(
    message: *mut SidereonHasMt1Message,
) -> SidereonStatus {
    const OP: &str = "sidereon_has_mt1_message_clear_mask";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let message = c_try!(require_mut(message, OP, "message"));
        message.inner.mask = None;
        message.inner.header.mask = false;
        SidereonStatus::Ok
    })
}

/// Set the orbit correction block on an HAS MT1 message.
///
/// Safety: message must be a live mutable handle; records must point to record_count entries.
#[no_mangle]
pub unsafe extern "C" fn sidereon_has_mt1_message_set_orbit(
    message: *mut SidereonHasMt1Message,
    validity_interval: u8,
    records: *const SidereonHasOrbitCorrection,
    record_count: usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_has_mt1_message_set_orbit";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let message = c_try!(require_mut(message, OP, "message"));
        let slice = c_try!(require_slice(records, record_count, OP, "records"));
        let mut parsed = Vec::with_capacity(slice.len());
        for &rec in slice {
            parsed.push(c_try!(has_orbit_from_c(OP, rec)));
        }
        message.inner.orbit = Some(HasOrbitBlock {
            validity_interval,
            records: parsed,
        });
        message.inner.header.orbit = true;
        SidereonStatus::Ok
    })
}

/// Set the clock full-set or clock subset block on an HAS MT1 message.
/// Pass `is_subset = false` for full-set, `true` for subset.
///
/// Safety: message must be a live mutable handle; slice pointers must match their counts.
#[allow(clippy::too_many_arguments)]
#[no_mangle]
pub unsafe extern "C" fn sidereon_has_mt1_message_set_clock_block(
    message: *mut SidereonHasMt1Message,
    is_subset: bool,
    validity_interval: u8,
    systems: *const SidereonHasClockSystem,
    system_count: usize,
    records: *const SidereonHasClockCorrection,
    record_count: usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_has_mt1_message_set_clock_block";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let message = c_try!(require_mut(message, OP, "message"));
        let sys_slice = c_try!(require_slice(systems, system_count, OP, "systems"));
        let rec_slice = c_try!(require_slice(records, record_count, OP, "records"));
        let mut parsed_systems = Vec::with_capacity(sys_slice.len());
        for &sys in sys_slice {
            parsed_systems.push(c_try!(has_clock_system_from_c(OP, sys)));
        }
        let mut parsed_records = Vec::with_capacity(rec_slice.len());
        for &rec in rec_slice {
            parsed_records.push(c_try!(has_clock_from_c(OP, rec)));
        }
        let block = HasClockBlock {
            validity_interval,
            systems: parsed_systems,
            records: parsed_records,
        };
        if is_subset {
            message.inner.clock_subset = Some(block);
            message.inner.header.clock_subset = true;
        } else {
            message.inner.clock_full_set = Some(block);
            message.inner.header.clock_full_set = true;
        }
        SidereonStatus::Ok
    })
}

/// Set the code-bias block on an HAS MT1 message.
///
/// Safety: message must be a live mutable handle; records must point to record_count entries.
#[no_mangle]
pub unsafe extern "C" fn sidereon_has_mt1_message_set_code_bias(
    message: *mut SidereonHasMt1Message,
    validity_interval: u8,
    records: *const SidereonHasCodeBias,
    record_count: usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_has_mt1_message_set_code_bias";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let message = c_try!(require_mut(message, OP, "message"));
        let slice = c_try!(require_slice(records, record_count, OP, "records"));
        let mut parsed = Vec::with_capacity(slice.len());
        for &rec in slice {
            parsed.push(c_try!(has_code_bias_from_c(OP, rec)));
        }
        message.inner.code_bias = Some(HasCodeBiasBlock {
            validity_interval,
            records: parsed,
        });
        message.inner.header.code_bias = true;
        SidereonStatus::Ok
    })
}

/// Set the phase-bias block on an HAS MT1 message.
///
/// Safety: message must be a live mutable handle; records must point to record_count entries.
#[no_mangle]
pub unsafe extern "C" fn sidereon_has_mt1_message_set_phase_bias(
    message: *mut SidereonHasMt1Message,
    validity_interval: u8,
    records: *const SidereonHasPhaseBias,
    record_count: usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_has_mt1_message_set_phase_bias";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let message = c_try!(require_mut(message, OP, "message"));
        let slice = c_try!(require_slice(records, record_count, OP, "records"));
        let mut parsed = Vec::with_capacity(slice.len());
        for &rec in slice {
            parsed.push(c_try!(has_phase_bias_from_c(OP, rec)));
        }
        message.inner.phase_bias = Some(HasPhaseBiasBlock {
            validity_interval,
            records: parsed,
        });
        message.inner.header.phase_bias = true;
        SidereonStatus::Ok
    })
}

/// Set the trailing padding bits on an HAS MT1 message.
///
/// Safety: message must be a live mutable handle; bits must point to bit_count booleans.
#[no_mangle]
pub unsafe extern "C" fn sidereon_has_mt1_message_set_padding_bits(
    message: *mut SidereonHasMt1Message,
    bits: *const bool,
    bit_count: usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_has_mt1_message_set_padding_bits";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let message = c_try!(require_mut(message, OP, "message"));
        let slice = c_try!(require_slice(bits, bit_count, OP, "bits"));
        message.inner.padding_bits = slice.to_vec();
        SidereonStatus::Ok
    })
}

// --- Read accessors for mask blocks (shared between Message and Context) ---

unsafe fn write_mask_summary(
    op: &str,
    mask: Option<&HasMaskBlock>,
    out_has_mask: *mut bool,
    out_reserved: *mut u8,
    out_system_count: *mut usize,
) -> SidereonStatus {
    if !out_has_mask.is_null() && !out_reserved.is_null() && !out_system_count.is_null() {
        let outputs = [
            Some((
                c_try!(checked_output_range(op, out_has_mask, 1, "out_has_mask")),
                "out_has_mask",
            )),
            Some((
                c_try!(checked_output_range(op, out_reserved, 1, "out_reserved")),
                "out_reserved",
            )),
            Some((
                c_try!(checked_output_range(
                    op,
                    out_system_count,
                    1,
                    "out_system_count"
                )),
                "out_system_count",
            )),
        ];
        c_try!(reject_overlapping_optional_outputs(op, &outputs));
    }
    let out_has_mask = c_try!(require_out(out_has_mask, op, "out_has_mask"));
    let out_reserved = c_try!(require_out(out_reserved, op, "out_reserved"));
    let out_system_count = c_try!(require_out(out_system_count, op, "out_system_count"));
    *out_has_mask = false;
    *out_reserved = 0;
    *out_system_count = 0;
    if let Some(mask) = mask {
        *out_has_mask = true;
        *out_reserved = mask.reserved;
        *out_system_count = mask.systems.len();
    }
    SidereonStatus::Ok
}

unsafe fn write_mask_system(
    op: &str,
    mask: Option<&HasMaskBlock>,
    index: usize,
    out_meta: *mut SidereonHasGnssMaskMeta,
) -> SidereonStatus {
    let out_meta = c_try!(require_out(out_meta, op, "out_meta"));
    *out_meta = SidereonHasGnssMaskMeta::default();
    let Some(sys) = mask.and_then(|m| m.systems.get(index)) else {
        set_last_error(format!("{op}: mask system index {index} out of range"));
        return SidereonStatus::InvalidArgument;
    };
    *out_meta = has_gnss_mask_meta(sys);
    SidereonStatus::Ok
}

/// Read mask block presence, reserved bits, and GNSS mask count from a message.
#[no_mangle]
pub unsafe extern "C" fn sidereon_has_mt1_message_mask_summary(
    message: *const SidereonHasMt1Message,
    out_has_mask: *mut bool,
    out_reserved: *mut u8,
    out_system_count: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_has_mt1_message_mask_summary";
    clear_outputs!([out_has_mask, out_reserved, out_system_count], [message]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        if !out_has_mask.is_null() && !out_reserved.is_null() && !out_system_count.is_null() {
            let outputs = [
                Some((
                    c_try!(checked_output_range(OP, out_has_mask, 1, "out_has_mask")),
                    "out_has_mask",
                )),
                Some((
                    c_try!(checked_output_range(OP, out_reserved, 1, "out_reserved")),
                    "out_reserved",
                )),
                Some((
                    c_try!(checked_output_range(
                        OP,
                        out_system_count,
                        1,
                        "out_system_count"
                    )),
                    "out_system_count",
                )),
            ];
            c_try!(reject_overlapping_optional_outputs(OP, &outputs));
        }
        let out_has_mask_ptr = c_try!(require_out(out_has_mask, OP, "out_has_mask"));
        let out_reserved_ptr = c_try!(require_out(out_reserved, OP, "out_reserved"));
        let out_system_count_ptr = c_try!(require_out(out_system_count, OP, "out_system_count"));
        *out_has_mask_ptr = false;
        *out_reserved_ptr = 0;
        *out_system_count_ptr = 0;
        let message = c_try!(require_ref(message, OP, "message"));
        write_mask_summary(
            OP,
            message.inner.mask.as_ref(),
            out_has_mask,
            out_reserved,
            out_system_count,
        )
    })
}

/// Read metadata for one GNSS mask entry of a message.
#[no_mangle]
pub unsafe extern "C" fn sidereon_has_mt1_message_mask_system_meta(
    message: *const SidereonHasMt1Message,
    index: usize,
    out_meta: *mut SidereonHasGnssMaskMeta,
) -> SidereonStatus {
    const OP: &str = "sidereon_has_mt1_message_mask_system_meta";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_meta_ptr = c_try!(require_out(out_meta, OP, "out_meta"));
        *out_meta_ptr = SidereonHasGnssMaskMeta::default();
        let message = c_try!(require_ref(message, OP, "message"));
        write_mask_system(OP, message.inner.mask.as_ref(), index, out_meta)
    })
}

/// Copy satellite PRNs of one GNSS mask entry of a message.
#[no_mangle]
pub unsafe extern "C" fn sidereon_has_mt1_message_mask_system_satellites(
    message: *const SidereonHasMt1Message,
    index: usize,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_has_mt1_message_mask_system_satellites";
    clear_outputs!([out_written, out_required; out => len], [message]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let message = c_try!(require_ref(message, OP, "message"));
        let Some(sys) = message
            .inner
            .mask
            .as_ref()
            .and_then(|m| m.systems.get(index))
        else {
            set_last_error(format!("{OP}: mask system index {index} out of range"));
            return SidereonStatus::InvalidArgument;
        };
        copy_has_slice(
            OP,
            "out",
            &sys.satellites,
            out,
            len,
            out_written,
            out_required,
        )
    })
}

/// Copy signal indices of one GNSS mask entry of a message.
#[no_mangle]
pub unsafe extern "C" fn sidereon_has_mt1_message_mask_system_signals(
    message: *const SidereonHasMt1Message,
    index: usize,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_has_mt1_message_mask_system_signals";
    clear_outputs!([out_written, out_required; out => len], [message]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let message = c_try!(require_ref(message, OP, "message"));
        let Some(sys) = message
            .inner
            .mask
            .as_ref()
            .and_then(|m| m.systems.get(index))
        else {
            set_last_error(format!("{OP}: mask system index {index} out of range"));
            return SidereonStatus::InvalidArgument;
        };
        copy_has_slice(OP, "out", &sys.signals, out, len, out_written, out_required)
    })
}

/// Copy optional row-major cell mask booleans of one GNSS mask entry of a message.
#[no_mangle]
pub unsafe extern "C" fn sidereon_has_mt1_message_mask_system_cell_mask(
    message: *const SidereonHasMt1Message,
    index: usize,
    out: *mut bool,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_has_mt1_message_mask_system_cell_mask";
    clear_outputs!([out_written, out_required; out => len], [message]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let message = c_try!(require_ref(message, OP, "message"));
        let Some(sys) = message
            .inner
            .mask
            .as_ref()
            .and_then(|m| m.systems.get(index))
        else {
            set_last_error(format!("{OP}: mask system index {index} out of range"));
            return SidereonStatus::InvalidArgument;
        };
        let slice = sys.cell_mask.as_deref().unwrap_or(&[]);
        copy_has_slice(OP, "out", slice, out, len, out_written, out_required)
    })
}

/// Read `mask_id` and `iod_set_id` from a validated HAS MT1 context.
#[no_mangle]
pub unsafe extern "C" fn sidereon_has_mt1_context_ids(
    context: *const SidereonHasMt1Context,
    out_mask_id: *mut u8,
    out_iod_set_id: *mut u8,
) -> SidereonStatus {
    const OP: &str = "sidereon_has_mt1_context_ids";
    clear_outputs!([out_mask_id, out_iod_set_id], [context]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        if !out_mask_id.is_null() && !out_iod_set_id.is_null() {
            let outputs = [
                Some((
                    c_try!(checked_output_range(OP, out_mask_id, 1, "out_mask_id")),
                    "out_mask_id",
                )),
                Some((
                    c_try!(checked_output_range(
                        OP,
                        out_iod_set_id,
                        1,
                        "out_iod_set_id"
                    )),
                    "out_iod_set_id",
                )),
            ];
            c_try!(reject_overlapping_optional_outputs(OP, &outputs));
        }
        let out_mask_id = c_try!(require_out(out_mask_id, OP, "out_mask_id"));
        let out_iod_set_id = c_try!(require_out(out_iod_set_id, OP, "out_iod_set_id"));
        *out_mask_id = 0;
        *out_iod_set_id = 0;
        let context = c_try!(require_ref(context, OP, "context"));
        *out_mask_id = context.inner.mask_id();
        *out_iod_set_id = context.inner.iod_set_id();
        SidereonStatus::Ok
    })
}

/// Read mask reserved bits and system count from a validated HAS MT1 context.
#[no_mangle]
pub unsafe extern "C" fn sidereon_has_mt1_context_mask_summary(
    context: *const SidereonHasMt1Context,
    out_reserved: *mut u8,
    out_system_count: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_has_mt1_context_mask_summary";
    clear_outputs!([out_reserved, out_system_count], [context]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        if !out_reserved.is_null() && !out_system_count.is_null() {
            let outputs = [
                Some((
                    c_try!(checked_output_range(OP, out_reserved, 1, "out_reserved")),
                    "out_reserved",
                )),
                Some((
                    c_try!(checked_output_range(
                        OP,
                        out_system_count,
                        1,
                        "out_system_count"
                    )),
                    "out_system_count",
                )),
            ];
            c_try!(reject_overlapping_optional_outputs(OP, &outputs));
        }
        let out_reserved = c_try!(require_out(out_reserved, OP, "out_reserved"));
        let out_system_count = c_try!(require_out(out_system_count, OP, "out_system_count"));
        *out_reserved = 0;
        *out_system_count = 0;
        let context = c_try!(require_ref(context, OP, "context"));
        *out_reserved = context.inner.mask().reserved;
        *out_system_count = context.inner.mask().systems.len();
        SidereonStatus::Ok
    })
}

/// Read metadata for one GNSS mask entry of a validated HAS MT1 context.
#[no_mangle]
pub unsafe extern "C" fn sidereon_has_mt1_context_mask_system_meta(
    context: *const SidereonHasMt1Context,
    index: usize,
    out_meta: *mut SidereonHasGnssMaskMeta,
) -> SidereonStatus {
    const OP: &str = "sidereon_has_mt1_context_mask_system_meta";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_meta_ptr = c_try!(require_out(out_meta, OP, "out_meta"));
        *out_meta_ptr = SidereonHasGnssMaskMeta::default();
        let context = c_try!(require_ref(context, OP, "context"));
        write_mask_system(OP, Some(context.inner.mask()), index, out_meta)
    })
}

/// Copy satellite PRNs of one GNSS mask entry of a validated HAS MT1 context.
#[no_mangle]
pub unsafe extern "C" fn sidereon_has_mt1_context_mask_system_satellites(
    context: *const SidereonHasMt1Context,
    index: usize,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_has_mt1_context_mask_system_satellites";
    clear_outputs!([out_written, out_required; out => len], [context]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let context = c_try!(require_ref(context, OP, "context"));
        let Some(sys) = context.inner.mask().systems.get(index) else {
            set_last_error(format!("{OP}: mask system index {index} out of range"));
            return SidereonStatus::InvalidArgument;
        };
        copy_has_slice(
            OP,
            "out",
            &sys.satellites,
            out,
            len,
            out_written,
            out_required,
        )
    })
}

/// Copy signal indices of one GNSS mask entry of a validated HAS MT1 context.
#[no_mangle]
pub unsafe extern "C" fn sidereon_has_mt1_context_mask_system_signals(
    context: *const SidereonHasMt1Context,
    index: usize,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_has_mt1_context_mask_system_signals";
    clear_outputs!([out_written, out_required; out => len], [context]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let context = c_try!(require_ref(context, OP, "context"));
        let Some(sys) = context.inner.mask().systems.get(index) else {
            set_last_error(format!("{OP}: mask system index {index} out of range"));
            return SidereonStatus::InvalidArgument;
        };
        copy_has_slice(OP, "out", &sys.signals, out, len, out_written, out_required)
    })
}

/// Copy optional row-major cell mask booleans of one GNSS mask entry of a
/// validated HAS MT1 context.
#[no_mangle]
pub unsafe extern "C" fn sidereon_has_mt1_context_mask_system_cell_mask(
    context: *const SidereonHasMt1Context,
    index: usize,
    out: *mut bool,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_has_mt1_context_mask_system_cell_mask";
    clear_outputs!([out_written, out_required; out => len], [context]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let context = c_try!(require_ref(context, OP, "context"));
        let Some(sys) = context.inner.mask().systems.get(index) else {
            set_last_error(format!("{OP}: mask system index {index} out of range"));
            return SidereonStatus::InvalidArgument;
        };
        let slice = sys.cell_mask.as_deref().unwrap_or(&[]);
        copy_has_slice(OP, "out", slice, out, len, out_written, out_required)
    })
}

/// Read orbit block presence, validity interval index, and record count.
#[no_mangle]
pub unsafe extern "C" fn sidereon_has_mt1_message_orbit_meta(
    message: *const SidereonHasMt1Message,
    out_has_orbit: *mut bool,
    out_validity_interval: *mut u8,
    out_record_count: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_has_mt1_message_orbit_meta";
    clear_outputs!(
        [out_has_orbit, out_validity_interval, out_record_count],
        [message]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_has_orbit = c_try!(require_out(out_has_orbit, OP, "out_has_orbit"));
        let out_vi = c_try!(require_out(
            out_validity_interval,
            OP,
            "out_validity_interval"
        ));
        let out_count = c_try!(require_out(out_record_count, OP, "out_record_count"));
        *out_has_orbit = false;
        *out_vi = 0;
        *out_count = 0;
        let message = c_try!(require_ref(message, OP, "message"));
        if let Some(orbit) = &message.inner.orbit {
            *out_has_orbit = true;
            *out_vi = orbit.validity_interval;
            *out_count = orbit.records.len();
        }
        SidereonStatus::Ok
    })
}

/// Copy orbit correction records of an HAS MT1 message.
#[no_mangle]
pub unsafe extern "C" fn sidereon_has_mt1_message_orbit_records(
    message: *const SidereonHasMt1Message,
    out: *mut SidereonHasOrbitCorrection,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_has_mt1_message_orbit_records";
    clear_outputs!([out_written, out_required; out => len], [message]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let message = c_try!(require_ref(message, OP, "message"));
        let records: Vec<SidereonHasOrbitCorrection> = message
            .inner
            .orbit
            .as_ref()
            .map(|b| b.records.iter().copied().map(has_orbit_to_c).collect())
            .unwrap_or_default();
        copy_has_slice(OP, "out", &records, out, len, out_written, out_required)
    })
}

/// Read clock full-set (`is_subset = false`) or clock subset (`is_subset = true`)
/// block metadata.
#[no_mangle]
pub unsafe extern "C" fn sidereon_has_mt1_message_clock_meta(
    message: *const SidereonHasMt1Message,
    is_subset: bool,
    out_has_block: *mut bool,
    out_validity_interval: *mut u8,
    out_system_count: *mut usize,
    out_record_count: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_has_mt1_message_clock_meta";
    clear_outputs!(
        [
            out_has_block,
            out_validity_interval,
            out_system_count,
            out_record_count
        ],
        [message]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_has = c_try!(require_out(out_has_block, OP, "out_has_block"));
        let out_vi = c_try!(require_out(
            out_validity_interval,
            OP,
            "out_validity_interval"
        ));
        let out_sys = c_try!(require_out(out_system_count, OP, "out_system_count"));
        let out_rec = c_try!(require_out(out_record_count, OP, "out_record_count"));
        *out_has = false;
        *out_vi = 0;
        *out_sys = 0;
        *out_rec = 0;
        let message = c_try!(require_ref(message, OP, "message"));
        let block = if is_subset {
            message.inner.clock_subset.as_ref()
        } else {
            message.inner.clock_full_set.as_ref()
        };
        if let Some(block) = block {
            *out_has = true;
            *out_vi = block.validity_interval;
            *out_sys = block.systems.len();
            *out_rec = block.records.len();
        }
        SidereonStatus::Ok
    })
}

/// Copy per-system clock multipliers from the full-set or subset clock block.
#[no_mangle]
pub unsafe extern "C" fn sidereon_has_mt1_message_clock_systems(
    message: *const SidereonHasMt1Message,
    is_subset: bool,
    out: *mut SidereonHasClockSystem,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_has_mt1_message_clock_systems";
    clear_outputs!([out_written, out_required; out => len], [message]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let message = c_try!(require_ref(message, OP, "message"));
        let block = if is_subset {
            message.inner.clock_subset.as_ref()
        } else {
            message.inner.clock_full_set.as_ref()
        };
        let systems: Vec<SidereonHasClockSystem> = block
            .map(|b| {
                b.systems
                    .iter()
                    .copied()
                    .map(has_clock_system_to_c)
                    .collect()
            })
            .unwrap_or_default();
        copy_has_slice(OP, "out", &systems, out, len, out_written, out_required)
    })
}

/// Copy clock correction records from the full-set or subset clock block.
#[no_mangle]
pub unsafe extern "C" fn sidereon_has_mt1_message_clock_records(
    message: *const SidereonHasMt1Message,
    is_subset: bool,
    out: *mut SidereonHasClockCorrection,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_has_mt1_message_clock_records";
    clear_outputs!([out_written, out_required; out => len], [message]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let message = c_try!(require_ref(message, OP, "message"));
        let block = if is_subset {
            message.inner.clock_subset.as_ref()
        } else {
            message.inner.clock_full_set.as_ref()
        };
        let records: Vec<SidereonHasClockCorrection> = block
            .map(|b| b.records.iter().copied().map(has_clock_to_c).collect())
            .unwrap_or_default();
        copy_has_slice(OP, "out", &records, out, len, out_written, out_required)
    })
}

/// Read code-bias block metadata.
#[no_mangle]
pub unsafe extern "C" fn sidereon_has_mt1_message_code_bias_meta(
    message: *const SidereonHasMt1Message,
    out_has_block: *mut bool,
    out_validity_interval: *mut u8,
    out_record_count: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_has_mt1_message_code_bias_meta";
    clear_outputs!(
        [out_has_block, out_validity_interval, out_record_count],
        [message]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_has = c_try!(require_out(out_has_block, OP, "out_has_block"));
        let out_vi = c_try!(require_out(
            out_validity_interval,
            OP,
            "out_validity_interval"
        ));
        let out_count = c_try!(require_out(out_record_count, OP, "out_record_count"));
        *out_has = false;
        *out_vi = 0;
        *out_count = 0;
        let message = c_try!(require_ref(message, OP, "message"));
        if let Some(block) = &message.inner.code_bias {
            *out_has = true;
            *out_vi = block.validity_interval;
            *out_count = block.records.len();
        }
        SidereonStatus::Ok
    })
}

/// Copy code-bias records of an HAS MT1 message.
#[no_mangle]
pub unsafe extern "C" fn sidereon_has_mt1_message_code_bias_records(
    message: *const SidereonHasMt1Message,
    out: *mut SidereonHasCodeBias,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_has_mt1_message_code_bias_records";
    clear_outputs!([out_written, out_required; out => len], [message]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let message = c_try!(require_ref(message, OP, "message"));
        let records: Vec<SidereonHasCodeBias> = message
            .inner
            .code_bias
            .as_ref()
            .map(|b| b.records.iter().copied().map(has_code_bias_to_c).collect())
            .unwrap_or_default();
        copy_has_slice(OP, "out", &records, out, len, out_written, out_required)
    })
}

/// Read phase-bias block metadata.
#[no_mangle]
pub unsafe extern "C" fn sidereon_has_mt1_message_phase_bias_meta(
    message: *const SidereonHasMt1Message,
    out_has_block: *mut bool,
    out_validity_interval: *mut u8,
    out_record_count: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_has_mt1_message_phase_bias_meta";
    clear_outputs!(
        [out_has_block, out_validity_interval, out_record_count],
        [message]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_has = c_try!(require_out(out_has_block, OP, "out_has_block"));
        let out_vi = c_try!(require_out(
            out_validity_interval,
            OP,
            "out_validity_interval"
        ));
        let out_count = c_try!(require_out(out_record_count, OP, "out_record_count"));
        *out_has = false;
        *out_vi = 0;
        *out_count = 0;
        let message = c_try!(require_ref(message, OP, "message"));
        if let Some(block) = &message.inner.phase_bias {
            *out_has = true;
            *out_vi = block.validity_interval;
            *out_count = block.records.len();
        }
        SidereonStatus::Ok
    })
}

/// Copy phase-bias records of an HAS MT1 message.
#[no_mangle]
pub unsafe extern "C" fn sidereon_has_mt1_message_phase_bias_records(
    message: *const SidereonHasMt1Message,
    out: *mut SidereonHasPhaseBias,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_has_mt1_message_phase_bias_records";
    clear_outputs!([out_written, out_required; out => len], [message]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let message = c_try!(require_ref(message, OP, "message"));
        let records: Vec<SidereonHasPhaseBias> = message
            .inner
            .phase_bias
            .as_ref()
            .map(|b| b.records.iter().copied().map(has_phase_bias_to_c).collect())
            .unwrap_or_default();
        copy_has_slice(OP, "out", &records, out, len, out_written, out_required)
    })
}

/// Copy trailing padding bits of an HAS MT1 message.
#[no_mangle]
pub unsafe extern "C" fn sidereon_has_mt1_message_padding_bits(
    message: *const SidereonHasMt1Message,
    out: *mut bool,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_has_mt1_message_padding_bits";
    clear_outputs!([out_written, out_required; out => len], [message]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let message = c_try!(require_ref(message, OP, "message"));
        copy_has_slice(
            OP,
            "out",
            &message.inner.padding_bits,
            out,
            len,
            out_written,
            out_required,
        )
    })
}

/// Ingest one decoded Galileo HAS MT1 message into an SSR correction store
/// (`SsrCorrectionStore::ingest_has_mt1`).
///
/// Safety: store must be a live mutable handle; message and reception_gst must
/// point to live values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ssr_store_ingest_has_mt1(
    store: *mut SidereonSsrCorrectionStore,
    message: *const SidereonHasMt1Message,
    reception_gst: *const SidereonGnssWeekTow,
) -> SidereonStatus {
    const OP: &str = "sidereon_ssr_store_ingest_has_mt1";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let store = c_try!(require_mut(store, OP, "store"));
        let message = c_try!(require_ref(message, OP, "message"));
        let reception_gst = c_try!(require_ref(reception_gst, OP, "reception_gst"));
        let reception_gst = c_try!(gnss_week_tow_from_c(OP, reception_gst));
        match store.inner.ingest_has_mt1(&message.inner, reception_gst) {
            Ok(()) => SidereonStatus::Ok,
            Err(err) => map_has_core_error(OP, err),
        }
    })
}

/// Ingest one decoded Galileo HAS MT1 message into an SSR correction store and
/// return the detailed ingestion report (`SsrCorrectionStore::ingest_has_mt1_with_report`).
/// Release `*out_report` with `sidereon_has_ingestion_report_free`.
///
/// Safety: store must be a live mutable handle; message and reception_gst must
/// point to live values; out_report must point to writable handle-pointer storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ssr_store_ingest_has_mt1_with_report(
    store: *mut SidereonSsrCorrectionStore,
    message: *const SidereonHasMt1Message,
    reception_gst: *const SidereonGnssWeekTow,
    out_report: *mut *mut SidereonHasIngestionReport,
) -> SidereonStatus {
    const OP: &str = "sidereon_ssr_store_ingest_has_mt1_with_report";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_report = c_try!(require_out(out_report, OP, "out_report"));
        *out_report = ptr::null_mut();
        let store = c_try!(require_mut(store, OP, "store"));
        let message = c_try!(require_ref(message, OP, "message"));
        let reception_gst = c_try!(require_ref(reception_gst, OP, "reception_gst"));
        let reception_gst = c_try!(gnss_week_tow_from_c(OP, reception_gst));
        match store
            .inner
            .ingest_has_mt1_with_report(&message.inner, reception_gst)
        {
            Ok(inner) => {
                write_boxed_handle(out_report, SidereonHasIngestionReport { inner });
                SidereonStatus::Ok
            }
            Err(err) => map_has_core_error(OP, err),
        }
    })
}

/// Release an HAS ingestion report handle. Passing NULL is a no-op.
#[no_mangle]
pub unsafe extern "C" fn sidereon_has_ingestion_report_free(
    report: *mut SidereonHasIngestionReport,
) {
    ffi_boundary("sidereon_has_ingestion_report_free", (), || {
        free_boxed(report)
    });
}

/// Query whether an HAS ingestion report recorded any watermark refusal.
#[no_mangle]
pub unsafe extern "C" fn sidereon_has_ingestion_report_has_refusals(
    report: *const SidereonHasIngestionReport,
    out_has_refusals: *mut bool,
) -> SidereonStatus {
    const OP: &str = "sidereon_has_ingestion_report_has_refusals";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_has_refusals, OP, "out_has_refusals"));
        *out = false;
        let report = c_try!(require_ref(report, OP, "report"));
        *out = report.inner.has_refusals();
        SidereonStatus::Ok
    })
}

/// Copy code-bias ingestion report rows.
#[no_mangle]
pub unsafe extern "C" fn sidereon_has_ingestion_report_code_records(
    report: *const SidereonHasIngestionReport,
    out: *mut SidereonHasCodeBiasIngestionRecord,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_has_ingestion_report_code_records";
    clear_outputs!([out_written, out_required; out => len], [report]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let report = c_try!(require_ref(report, OP, "report"));
        let rows: Vec<SidereonHasCodeBiasIngestionRecord> = report
            .inner
            .code_records
            .iter()
            .map(has_code_ingestion_to_c)
            .collect();
        copy_has_slice(OP, "out", &rows, out, len, out_written, out_required)
    })
}

/// Copy phase-bias ingestion report rows.
#[no_mangle]
pub unsafe extern "C" fn sidereon_has_ingestion_report_phase_records(
    report: *const SidereonHasIngestionReport,
    out: *mut SidereonHasPhaseBiasIngestionRecord,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_has_ingestion_report_phase_records";
    clear_outputs!([out_written, out_required; out => len], [report]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let report = c_try!(require_ref(report, OP, "report"));
        let rows: Vec<SidereonHasPhaseBiasIngestionRecord> = report
            .inner
            .phase_records
            .iter()
            .map(has_phase_ingestion_to_c)
            .collect();
        copy_has_slice(OP, "out", &rows, out, len, out_written, out_required)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ssr::{sidereon_ssr_store_free, sidereon_ssr_store_new};

    #[test]
    fn has_helpers_codec_and_ssr_ingestion_match_engine_bit_for_bit() {
        assert_eq!(SIDEREON_HAS_ORBIT_RADIAL_INVALID, HAS_ORBIT_RADIAL_INVALID);
        assert_eq!(
            SIDEREON_HAS_ORBIT_ALONG_CROSS_INVALID,
            HAS_ORBIT_ALONG_CROSS_INVALID
        );
        assert_eq!(SIDEREON_HAS_CLOCK_INVALID, HAS_CLOCK_INVALID);
        assert_eq!(SIDEREON_HAS_CLOCK_DO_NOT_USE, HAS_CLOCK_DO_NOT_USE);
        assert_eq!(SIDEREON_HAS_CODE_BIAS_INVALID, HAS_CODE_BIAS_INVALID);
        assert_eq!(SIDEREON_HAS_PHASE_BIAS_INVALID, HAS_PHASE_BIAS_INVALID);

        for v in 0..=3u8 {
            assert_eq!(
                sidereon_has_dcm_multiplier(v).to_bits(),
                core_dcm_multiplier(v).to_bits()
            );
        }
        for idx in 0..=16u8 {
            let mut has = false;
            let mut secs = 0.0;
            assert_eq!(
                unsafe { sidereon_has_validity_interval_s(idx, &mut has, &mut secs) },
                SidereonStatus::Ok
            );
            match core_has_validity_interval_s(idx) {
                Some(exp) => {
                    assert!(has);
                    assert_eq!(secs.to_bits(), exp.to_bits());
                }
                None => assert!(!has),
            }
        }

        let gst_week_tow = SidereonGnssWeekTow {
            system: SidereonTimeScale::Gst as u32,
            week: 1200,
            tow_s: 3650.0,
        };
        let mut ref_s = 0.0;
        assert_eq!(
            unsafe { sidereon_has_mt1_reference_j2000_s(&gst_week_tow, 40, &mut ref_s) },
            SidereonStatus::Ok
        );
        let core_ref = core_has_mt1_reference_j2000_s(
            GnssWeekTow::new(TimeScale::Gst, 1200, 3650.0).expect("gst"),
            40,
        )
        .expect("core ref");
        assert_eq!(ref_s.to_bits(), core_ref.to_bits());

        // Build an inline-mask message with orbit, clock full-set, code bias, and phase bias.
        let header = SidereonHasMt1Header {
            toh_s: 40,
            mask: true,
            orbit: true,
            clock_full_set: true,
            clock_subset: false,
            code_bias: true,
            phase_bias: true,
            reserved: 0,
            mask_id: 3,
            iod_set_id: 7,
        };
        let mut msg: *mut SidereonHasMt1Message = ptr::null_mut();
        assert_eq!(
            unsafe { sidereon_has_mt1_message_new(&header, &mut msg) },
            SidereonStatus::Ok
        );
        let sats = [1u8];
        let sigs = [0u8];
        let cells = [true];
        assert_eq!(
            unsafe {
                sidereon_has_mt1_message_add_gnss_mask(
                    msg,
                    SidereonGnssSystem::Galileo as u32,
                    sats.as_ptr(),
                    sats.len(),
                    sigs.as_ptr(),
                    sigs.len(),
                    true,
                    cells.as_ptr(),
                    cells.len(),
                    0,
                )
            },
            SidereonStatus::Ok
        );
        let orbit_rec = SidereonHasOrbitCorrection {
            sat: satellite_token_from_text("E01"),
            nav_message: 0,
            iode: 12,
            has_radial_m: true,
            radial_m: 0.25,
            has_along_m: true,
            along_m: -0.16,
            has_cross_m: true,
            cross_m: 0.08,
        };
        assert_eq!(
            unsafe { sidereon_has_mt1_message_set_orbit(msg, 4, &orbit_rec, 1) },
            SidereonStatus::Ok
        );
        let clk_sys = SidereonHasClockSystem {
            system: SidereonGnssSystem::Galileo as u32,
            multiplier_index: 0,
        };
        let clk_rec = SidereonHasClockCorrection {
            sat: satellite_token_from_text("E01"),
            nav_message: 0,
            has_correction_m: true,
            correction_m: 0.125,
            do_not_use: false,
        };
        assert_eq!(
            unsafe {
                sidereon_has_mt1_message_set_clock_block(msg, false, 1, &clk_sys, 1, &clk_rec, 1)
            },
            SidereonStatus::Ok
        );
        let code_rec = SidereonHasCodeBias {
            sat: satellite_token_from_text("E01"),
            signal_id: 0,
            has_bias_m: true,
            bias_m: 0.40,
        };
        assert_eq!(
            unsafe { sidereon_has_mt1_message_set_code_bias(msg, 5, &code_rec, 1) },
            SidereonStatus::Ok
        );
        let phase_rec = SidereonHasPhaseBias {
            sat: satellite_token_from_text("E01"),
            signal_id: 0,
            has_bias_cycles: true,
            bias_cycles: 0.50,
            discontinuity_indicator: 2,
        };
        assert_eq!(
            unsafe { sidereon_has_mt1_message_set_phase_bias(msg, 5, &phase_rec, 1) },
            SidereonStatus::Ok
        );

        // Phase bias conversion matches engine bit-for-bit.
        let mut conv = SidereonHasPhaseBiasConversion {
            kind: SidereonHasPhaseBiasConversionKind::InvalidInput,
            bias_m: 0.0,
            frequency_hz: 0.0,
        };
        assert_eq!(
            unsafe { sidereon_has_phase_bias_conversion(&phase_rec, &mut conv) },
            SidereonStatus::Ok
        );
        let core_pb = HasPhaseBias {
            sat: "E01".parse().expect("E01"),
            signal_id: 0,
            bias_cycles: Some(0.50),
            discontinuity_indicator: 2,
        };
        match core_pb.conversion() {
            HasPhaseBiasConversion::Available {
                bias_m,
                frequency_hz,
            } => {
                assert_eq!(conv.kind, SidereonHasPhaseBiasConversionKind::Available);
                assert_eq!(conv.bias_m.to_bits(), bias_m.to_bits());
                assert_eq!(conv.frequency_hz.to_bits(), frequency_hz.to_bits());
            }
            other => panic!("unexpected conversion {other:?}"),
        }

        // Encode and decode with context.
        let mut written = 0usize;
        let mut required = 0usize;
        assert_eq!(
            unsafe {
                sidereon_has_mt1_message_encode(
                    msg,
                    ptr::null_mut(),
                    0,
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        assert!(required > 0);
        let mut bytes = vec![0u8; required];
        assert_eq!(
            unsafe {
                sidereon_has_mt1_message_encode(
                    msg,
                    bytes.as_mut_ptr(),
                    bytes.len(),
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        let core_encoded = unsafe { &*msg }.inner.encode().expect("core encode");
        assert_eq!(bytes, core_encoded);

        let mut decoded: *mut SidereonHasMt1Message = ptr::null_mut();
        let mut ctx: *mut SidereonHasMt1Context = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_has_mt1_message_decode_with_context(
                    bytes.as_ptr(),
                    bytes.len(),
                    ptr::null(),
                    &mut decoded,
                    &mut ctx,
                )
            },
            SidereonStatus::Ok
        );
        assert!(!decoded.is_null());
        assert!(!ctx.is_null());

        let mut mask_id = 0u8;
        let mut iod_set_id = 0u8;
        assert_eq!(
            unsafe { sidereon_has_mt1_context_ids(ctx, &mut mask_id, &mut iod_set_id) },
            SidereonStatus::Ok
        );
        assert_eq!(mask_id, 3);
        assert_eq!(iod_set_id, 7);

        // Read mask system meta + satellites/signals/cell_mask arrays from context.
        let mut ctx_meta = SidereonHasGnssMaskMeta::default();
        assert_eq!(
            unsafe { sidereon_has_mt1_context_mask_system_meta(ctx, 0, &mut ctx_meta) },
            SidereonStatus::Ok
        );
        let core_sys = &unsafe { &*ctx }.inner.mask().systems[0];
        assert_eq!(ctx_meta.satellite_count, core_sys.satellites.len());
        assert_eq!(ctx_meta.signal_count, core_sys.signals.len());
        assert_eq!(
            ctx_meta.cell_mask_count,
            core_sys.cell_mask.as_ref().map_or(0, Vec::len)
        );

        let mut ctx_sats = vec![0u8; ctx_meta.satellite_count];
        let mut w = 0usize;
        let mut r = 0usize;
        assert_eq!(
            unsafe {
                sidereon_has_mt1_context_mask_system_satellites(
                    ctx,
                    0,
                    ctx_sats.as_mut_ptr(),
                    ctx_sats.len(),
                    &mut w,
                    &mut r,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(w, core_sys.satellites.len());
        assert_eq!(r, core_sys.satellites.len());
        assert_eq!(ctx_sats, core_sys.satellites);

        let mut ctx_sigs = vec![0u8; ctx_meta.signal_count];
        assert_eq!(
            unsafe {
                sidereon_has_mt1_context_mask_system_signals(
                    ctx,
                    0,
                    ctx_sigs.as_mut_ptr(),
                    ctx_sigs.len(),
                    &mut w,
                    &mut r,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(w, core_sys.signals.len());
        assert_eq!(r, core_sys.signals.len());
        assert_eq!(ctx_sigs, core_sys.signals);

        let expected_cell = core_sys.cell_mask.as_deref().unwrap_or(&[]);
        let mut ctx_cell = vec![false; expected_cell.len().max(1)];
        assert_eq!(
            unsafe {
                sidereon_has_mt1_context_mask_system_cell_mask(
                    ctx,
                    0,
                    ctx_cell.as_mut_ptr(),
                    expected_cell.len(),
                    &mut w,
                    &mut r,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(w, expected_cell.len());
        assert_eq!(r, expected_cell.len());
        assert_eq!(&ctx_cell[..w], expected_cell);

        // Verify Has engine-error JSON uses schema v1 `"fields"` envelope, and that
        // NULL handles to mask accessors clear stale engine errors and zero outputs.
        let trigger_has_error = || {
            let mut bad_msg: *mut SidereonHasMt1Message = ptr::null_mut();
            let mut bad_ctx: *mut SidereonHasMt1Context = ptr::null_mut();
            let bad_bytes = [0u8; 1];
            assert_eq!(
                unsafe {
                    sidereon_has_mt1_message_decode_with_context(
                        bad_bytes.as_ptr(),
                        bad_bytes.len(),
                        ptr::null(),
                        &mut bad_msg,
                        &mut bad_ctx,
                    )
                },
                SidereonStatus::InvalidArgument
            );
            let mut info = SidereonEngineErrorInfo {
                family: SidereonEngineErrorFamily::None,
                payload_len: 0,
            };
            assert_eq!(
                unsafe { crate::engine_error::sidereon_last_engine_error_info(&mut info) },
                SidereonStatus::Ok
            );
            assert_eq!(info.family, SidereonEngineErrorFamily::Has);
            assert!(info.payload_len > 0);
            let mut json_buf = vec![0u8; info.payload_len + 1];
            let mut jw = 0usize;
            let mut jr = 0usize;
            assert_eq!(
                unsafe {
                    crate::engine_error::sidereon_last_engine_error_payload(
                        json_buf.as_mut_ptr(),
                        json_buf.len(),
                        &mut jw,
                        &mut jr,
                    )
                },
                SidereonStatus::Ok
            );
            let parsed: serde_json::Value =
                serde_json::from_slice(&json_buf[..jw]).expect("valid HAS error JSON");
            assert_eq!(parsed["schema_version"], 1);
            assert_eq!(parsed["family"], "has");
            assert!(parsed["error"]["fields"].is_object());
            assert!(parsed["error"]["fields"]["message"].is_string());
            assert!(parsed["error"].get("message").is_none());
        };

        trigger_has_error();
        let mut has_mask = true;
        let mut reserved = 7u8;
        let mut sys_count = 99usize;
        assert_eq!(
            unsafe {
                sidereon_has_mt1_message_mask_summary(
                    ptr::null(),
                    &mut has_mask,
                    &mut reserved,
                    &mut sys_count,
                )
            },
            SidereonStatus::NullPointer
        );
        assert!(!has_mask);
        assert_eq!(reserved, 0);
        assert_eq!(sys_count, 0);
        let mut cleared = SidereonEngineErrorInfo {
            family: SidereonEngineErrorFamily::Has,
            payload_len: 1,
        };
        assert_eq!(
            unsafe { crate::engine_error::sidereon_last_engine_error_info(&mut cleared) },
            SidereonStatus::Ok
        );
        assert_eq!(cleared.family, SidereonEngineErrorFamily::None);
        assert_eq!(cleared.payload_len, 0);

        trigger_has_error();
        let mut sentinel_meta = SidereonHasGnssMaskMeta {
            system: 9,
            has_cell_mask: true,
            nav_message: 3,
            satellite_count: 5,
            signal_count: 4,
            cell_mask_count: 20,
        };
        assert_eq!(
            unsafe {
                sidereon_has_mt1_message_mask_system_meta(ptr::null(), 0, &mut sentinel_meta)
            },
            SidereonStatus::NullPointer
        );
        assert_eq!(sentinel_meta.satellite_count, 0);
        assert_eq!(sentinel_meta.system, 0);
        assert!(!sentinel_meta.has_cell_mask);
        assert_eq!(
            unsafe { crate::engine_error::sidereon_last_engine_error_info(&mut cleared) },
            SidereonStatus::Ok
        );
        assert_eq!(cleared.family, SidereonEngineErrorFamily::None);

        trigger_has_error();
        let mut sentinel_ctx_meta = SidereonHasGnssMaskMeta {
            system: 9,
            has_cell_mask: true,
            nav_message: 3,
            satellite_count: 5,
            signal_count: 4,
            cell_mask_count: 20,
        };
        assert_eq!(
            unsafe {
                sidereon_has_mt1_context_mask_system_meta(ptr::null(), 0, &mut sentinel_ctx_meta)
            },
            SidereonStatus::NullPointer
        );
        assert_eq!(sentinel_ctx_meta.satellite_count, 0);
        assert_eq!(sentinel_ctx_meta.system, 0);
        assert!(!sentinel_ctx_meta.has_cell_mask);
        assert_eq!(
            unsafe { crate::engine_error::sidereon_last_engine_error_info(&mut cleared) },
            SidereonStatus::Ok
        );
        assert_eq!(cleared.family, SidereonEngineErrorFamily::None);

        // Ingest into SSR correction store with report.
        let mut store: *mut SidereonSsrCorrectionStore = ptr::null_mut();
        assert_eq!(
            unsafe { sidereon_ssr_store_new(0, &mut store) },
            SidereonStatus::Ok
        );
        let mut report: *mut SidereonHasIngestionReport = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_ssr_store_ingest_has_mt1_with_report(
                    store,
                    decoded,
                    &gst_week_tow,
                    &mut report,
                )
            },
            SidereonStatus::Ok
        );
        let mut has_refusals = true;
        assert_eq!(
            unsafe { sidereon_has_ingestion_report_has_refusals(report, &mut has_refusals) },
            SidereonStatus::Ok
        );
        assert!(!has_refusals);

        let mut code_w = 0usize;
        let mut code_r = 0usize;
        assert_eq!(
            unsafe {
                sidereon_has_ingestion_report_code_records(
                    report,
                    ptr::null_mut(),
                    0,
                    &mut code_w,
                    &mut code_r,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(code_r, 1);

        unsafe {
            sidereon_has_ingestion_report_free(report);
            sidereon_ssr_store_free(store);
            sidereon_has_mt1_context_free(ctx);
            sidereon_has_mt1_message_free(decoded);
            sidereon_has_mt1_message_free(msg);
        }
    }
}
