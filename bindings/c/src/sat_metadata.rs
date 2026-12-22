//! C ABI for `sidereon::sat_metadata` (IGS satellite metadata SINEX reader and
//! dated identity lookups) and `sidereon::constellation::{from_sat_metadata_at,
//! merge_sat_metadata_at, dated_records}`.

use super::*;
use crate::engine_error::{
    engine_error_operation_boundary, record_engine_error, SidereonEngineErrorFamily,
};
use sidereon_core::constellation::{
    dated_records as core_dated_records, from_sat_metadata_at as core_from_sat_metadata_at,
    merge_sat_metadata_at as core_merge_sat_metadata_at, DatedRecord as CoreDatedRecord,
    SatMetadataSource as CoreSatMetadataSource,
};
use sidereon_core::sat_metadata::{
    MetadataEpoch as CoreMetadataEpoch, SatMetadataError,
    SatelliteIdentity as CoreSatelliteIdentity, SatelliteMetadata as CoreSatelliteMetadata,
    Svn as CoreSvn, Technique as CoreTechnique, Validity as CoreValidity,
};

/// Space Vehicle Number (`sidereon::sat_metadata::Svn`).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SidereonSvn {
    /// GNSS constellation as a `SidereonGnssSystem` code.
    pub system: u32,
    /// Three-digit spacecraft number (`0..=999`).
    pub number: u16,
}

/// UTC metadata epoch (`sidereon::sat_metadata::MetadataEpoch`): year, one-based
/// day of year, and second of day (`0..=86399`).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct SidereonMetadataEpoch {
    /// Four-digit year (`1..=9999`).
    pub year: u16,
    /// One-based day of year (`1..=366`).
    pub day_of_year: u16,
    /// Second of day (`0..=86399`).
    pub second_of_day: u32,
}

/// Half-open validity interval (`sidereon::sat_metadata::Validity`).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct SidereonMetadataValidity {
    /// Whether `start` is bounded (false for `0000:000:00000`).
    pub has_start: bool,
    /// Inclusive lower bound when `has_start` is true.
    pub start: SidereonMetadataEpoch,
    /// Whether `end` is bounded (false for `0000:000:00000`).
    pub has_end: bool,
    /// Exclusive upper bound when `has_end` is true.
    pub end: SidereonMetadataEpoch,
}

/// SINEX technique code (`sidereon::sat_metadata::Technique`).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidereonSatMetadataTechnique {
    /// `D`: DORIS.
    Doris = 0,
    /// `L`: satellite laser ranging.
    Slr = 1,
    /// `P`: GNSS.
    Gnss = 2,
}

/// Fixed-width fields of the SINEX header (`sidereon::sat_metadata::SinexHeader`).
/// Read variable-length text fields (`version`, `file_agency`, `data_agency`,
/// `line`) through the matching byte-copy accessors.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct SidereonSinexHeaderMeta {
    pub has_created: bool,
    pub created: SidereonMetadataEpoch,
    pub has_data_start: bool,
    pub data_start: SidereonMetadataEpoch,
    pub has_data_end: bool,
    pub data_end: SidereonMetadataEpoch,
}

/// Fixed-width fields of one `SATELLITE/IDENTIFIER` row.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSatelliteIdentifierMeta {
    pub svn: SidereonSvn,
    pub has_cospar_id: bool,
    pub has_norad_id: bool,
    pub norad_id: u32,
    pub has_block: bool,
    pub line: usize,
}

/// Fixed-width fields of one `SATELLITE/PRN` row.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonPrnAssignmentMeta {
    pub svn: SidereonSvn,
    pub validity: SidereonMetadataValidity,
    pub prn: SidereonSatelliteToken,
    pub line: usize,
}

/// Fixed-width fields of one `SATELLITE/PLANE` row.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonOrbitalSlotMeta {
    pub svn: SidereonSvn,
    pub validity: SidereonMetadataValidity,
    /// ASCII plane character (e.g. `'1'`, `'X'`, `'I'`, `'G'`).
    pub plane: u8,
    pub line: usize,
}

/// Fixed-width fields of one `SATELLITE/FREQUENCY_CHANNEL` row.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSatMetadataFrequencyChannelMeta {
    pub svn: SidereonSvn,
    pub validity: SidereonMetadataValidity,
    pub channel: i8,
    pub line: usize,
}

/// Fixed-width fields of one `SATELLITE/MASS` row.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSatelliteMassMeta {
    pub svn: SidereonSvn,
    pub validity: SidereonMetadataValidity,
    pub mass_kg: f64,
    pub line: usize,
}

/// Fixed-width fields of one `SATELLITE/COM` row.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonCenterOfMassMeta {
    pub svn: SidereonSvn,
    pub validity: SidereonMetadataValidity,
    pub position_m: [f64; 3],
    pub line: usize,
}

/// Fixed-width fields of one `SATELLITE/ECCENTRICITY` row.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSatMetadataEccentricityMeta {
    pub svn: SidereonSvn,
    /// `SidereonSatMetadataTechnique` value.
    pub technique: u32,
    pub position_m: [f64; 3],
    pub line: usize,
}

/// Fixed-width fields of one `SATELLITE/TX_POWER` row.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonTransmitPowerMeta {
    pub svn: SidereonSvn,
    pub validity: SidereonMetadataValidity,
    pub power_w: u16,
    pub line: usize,
}

/// One PRN reassignment event (`sidereon::sat_metadata::PrnReassignment`).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonPrnReassignment {
    pub prn: SidereonSatelliteToken,
    pub epoch: SidereonMetadataEpoch,
    pub from_svn: SidereonSvn,
    pub from_end: SidereonMetadataEpoch,
    pub to_svn: SidereonSvn,
}

/// Fixed-width fields of `sidereon::sat_metadata::SatelliteIdentity`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSatelliteIdentityMeta {
    pub svn: SidereonSvn,
    pub has_prn: bool,
    pub prn: SidereonSatelliteToken,
    pub has_cospar_id: bool,
    pub has_norad_id: bool,
    pub norad_id: u32,
    pub has_block: bool,
    pub has_launch_date: bool,
    pub launch_date: SidereonMetadataEpoch,
    pub has_decommission_epoch: bool,
    pub decommission_epoch: SidereonMetadataEpoch,
    pub has_mass_kg: bool,
    pub mass_kg: f64,
    pub has_tx_power_w: bool,
    pub tx_power_w: u16,
    pub has_frequency_channel: bool,
    pub frequency_channel: i8,
}

/// Fixed-width fields of `sidereon::constellation::SatMetadataSource`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSatMetadataSourceMeta {
    pub svn: SidereonSvn,
    pub has_norad_id: bool,
    pub norad_id: u32,
    pub has_cospar_id: bool,
    pub has_block: bool,
    pub has_frequency_channel: bool,
    pub frequency_channel: i8,
}

/// Parsed IGS satellite metadata file (`sidereon::sat_metadata::SatelliteMetadata`).
/// Create with `sidereon_satellite_metadata_parse` and release with
/// `sidereon_satellite_metadata_free`.
pub struct SidereonSatelliteMetadata {
    pub(crate) inner: CoreSatelliteMetadata,
}

/// Owned list of `SatelliteIdentity` snapshots returned by
/// `sidereon_satellite_metadata_satellites_at`. Release with
/// `sidereon_satellite_identity_list_free`.
pub struct SidereonSatelliteIdentityList {
    pub(crate) items: Vec<CoreSatelliteIdentity>,
}

/// Owned dated catalog (`DatedCatalog` or `Vec<DatedRecord>`) returned by
/// `sidereon_constellation_from_sat_metadata_at` or
/// `sidereon_constellation_merge_sat_metadata_at`. Release with
/// `sidereon_dated_catalog_free`.
pub struct SidereonDatedCatalog {
    pub(crate) epoch: Option<CoreMetadataEpoch>,
    pub(crate) records: Vec<CoreDatedRecord>,
    pub(crate) without_norad_id: Vec<CoreSvn>,
}

fn svn_to_c(svn: CoreSvn) -> SidereonSvn {
    SidereonSvn {
        system: gnss_system_to_c(svn.system()) as u32,
        number: svn.number(),
    }
}

fn svn_from_c(fn_name: &str, svn: SidereonSvn) -> Result<CoreSvn, SidereonStatus> {
    let system = gnss_system_from_c_code(fn_name, "svn.system", svn.system)?;
    CoreSvn::new(system, svn.number).map_err(|err| map_sat_metadata_error(fn_name, &err))
}

fn epoch_to_c(epoch: CoreMetadataEpoch) -> SidereonMetadataEpoch {
    SidereonMetadataEpoch {
        year: epoch.year(),
        day_of_year: epoch.day_of_year(),
        second_of_day: epoch.second_of_day(),
    }
}

fn epoch_from_c(
    fn_name: &str,
    epoch: SidereonMetadataEpoch,
) -> Result<CoreMetadataEpoch, SidereonStatus> {
    CoreMetadataEpoch::new(epoch.year, epoch.day_of_year, epoch.second_of_day)
        .map_err(|err| map_sat_metadata_error(fn_name, &err))
}

fn validity_to_c(validity: CoreValidity) -> SidereonMetadataValidity {
    SidereonMetadataValidity {
        has_start: validity.start().is_some(),
        start: validity.start().map_or_else(Default::default, epoch_to_c),
        has_end: validity.end().is_some(),
        end: validity.end().map_or_else(Default::default, epoch_to_c),
    }
}

fn technique_to_c(technique: CoreTechnique) -> u32 {
    match technique {
        CoreTechnique::Doris => SidereonSatMetadataTechnique::Doris as u32,
        CoreTechnique::Slr => SidereonSatMetadataTechnique::Slr as u32,
        CoreTechnique::Gnss => SidereonSatMetadataTechnique::Gnss as u32,
        _ => SidereonSatMetadataTechnique::Gnss as u32,
    }
}

fn identity_to_c(identity: &CoreSatelliteIdentity) -> SidereonSatelliteIdentityMeta {
    SidereonSatelliteIdentityMeta {
        svn: svn_to_c(identity.svn),
        has_prn: identity.prn.is_some(),
        prn: identity.prn.map_or(
            SidereonSatelliteToken {
                bytes: [0; SATELLITE_TOKEN_C_BYTES],
            },
            satellite_token,
        ),
        has_cospar_id: identity.cospar_id.is_some(),
        has_norad_id: identity.norad_id.is_some(),
        norad_id: identity.norad_id.unwrap_or(0),
        has_block: identity.block.is_some(),
        has_launch_date: identity.launch_date.is_some(),
        launch_date: identity
            .launch_date
            .map_or_else(Default::default, epoch_to_c),
        has_decommission_epoch: identity.decommission_epoch.is_some(),
        decommission_epoch: identity
            .decommission_epoch
            .map_or_else(Default::default, epoch_to_c),
        has_mass_kg: identity.mass_kg.is_some(),
        mass_kg: identity.mass_kg.unwrap_or(0.0),
        has_tx_power_w: identity.tx_power_w.is_some(),
        tx_power_w: identity.tx_power_w.unwrap_or(0),
        has_frequency_channel: identity.frequency_channel.is_some(),
        frequency_channel: identity.frequency_channel.unwrap_or(0),
    }
}

fn empty_identity_meta() -> SidereonSatelliteIdentityMeta {
    SidereonSatelliteIdentityMeta {
        svn: SidereonSvn {
            system: 0,
            number: 0,
        },
        has_prn: false,
        prn: SidereonSatelliteToken {
            bytes: [0; SATELLITE_TOKEN_C_BYTES],
        },
        has_cospar_id: false,
        has_norad_id: false,
        norad_id: 0,
        has_block: false,
        has_launch_date: false,
        launch_date: SidereonMetadataEpoch::default(),
        has_decommission_epoch: false,
        decommission_epoch: SidereonMetadataEpoch::default(),
        has_mass_kg: false,
        mass_kg: 0.0,
        has_tx_power_w: false,
        tx_power_w: 0,
        has_frequency_channel: false,
        frequency_channel: 0,
    }
}

fn sat_metadata_source_to_c(source: &CoreSatMetadataSource) -> SidereonSatMetadataSourceMeta {
    SidereonSatMetadataSourceMeta {
        svn: svn_to_c(source.svn),
        has_norad_id: source.norad_id.is_some(),
        norad_id: source.norad_id.unwrap_or(0),
        has_cospar_id: source.cospar_id.is_some(),
        has_block: source.block.is_some(),
        has_frequency_channel: source.frequency_channel.is_some(),
        frequency_channel: source.frequency_channel.unwrap_or(0),
    }
}

fn empty_sat_metadata_source_meta() -> SidereonSatMetadataSourceMeta {
    SidereonSatMetadataSourceMeta {
        svn: SidereonSvn {
            system: 0,
            number: 0,
        },
        has_norad_id: false,
        norad_id: 0,
        has_cospar_id: false,
        has_block: false,
        has_frequency_channel: false,
        frequency_channel: 0,
    }
}

fn sat_metadata_error_value(err: &SatMetadataError) -> serde_json::Value {
    use SatMetadataError as E;
    match err {
        E::MissingHeader => serde_json::json!({"kind": "missing_header", "fields": {}}),
        E::InvalidHeader { field, reason } => serde_json::json!({
            "kind": "invalid_header",
            "fields": {"field": field, "reason": reason},
        }),
        E::InvalidLineStart { line } => serde_json::json!({
            "kind": "invalid_line_start",
            "fields": {"line": line},
        }),
        E::UnexpectedControlLine { line } => serde_json::json!({
            "kind": "unexpected_control_line",
            "fields": {"line": line},
        }),
        E::DataOutsideBlock { line } => serde_json::json!({
            "kind": "data_outside_block",
            "fields": {"line": line},
        }),
        E::MissingBlockName { line } => serde_json::json!({
            "kind": "missing_block_name",
            "fields": {"line": line},
        }),
        E::NestedBlock { line, open, found } => serde_json::json!({
            "kind": "nested_block",
            "fields": {"line": line, "open": open, "found": found},
        }),
        E::UnmatchedBlockEnd { line, found, open } => serde_json::json!({
            "kind": "unmatched_block_end",
            "fields": {"line": line, "found": found, "open": open},
        }),
        E::UnterminatedBlock { line, block } => serde_json::json!({
            "kind": "unterminated_block",
            "fields": {"line": line, "block": block},
        }),
        E::DuplicateBlock { line, block } => serde_json::json!({
            "kind": "duplicate_block",
            "fields": {"line": line, "block": block},
        }),
        E::MissingFooter => serde_json::json!({"kind": "missing_footer", "fields": {}}),
        E::ContentAfterFooter { line } => serde_json::json!({
            "kind": "content_after_footer",
            "fields": {"line": line},
        }),
        E::InvalidField {
            line,
            block,
            field,
            reason,
        } => serde_json::json!({
            "kind": "invalid_field",
            "fields": {"line": line, "block": block, "field": field, "reason": reason},
        }),
        E::OverlappingValidity {
            line,
            other_line,
            block,
        } => serde_json::json!({
            "kind": "overlapping_validity",
            "fields": {"line": line, "other_line": other_line, "block": block},
        }),
        E::OverlappingPrn {
            line,
            other_line,
            prn,
        } => serde_json::json!({
            "kind": "overlapping_prn",
            "fields": {"line": line, "other_line": other_line, "prn": prn.to_string()},
        }),
        E::DuplicateIdentifier {
            line,
            other_line,
            field,
        } => serde_json::json!({
            "kind": "duplicate_identifier",
            "fields": {"line": line, "other_line": other_line, "field": field},
        }),
        E::InvalidEpoch { reason } => serde_json::json!({
            "kind": "invalid_epoch",
            "fields": {"reason": reason},
        }),
        E::InvalidSvn { reason } => serde_json::json!({
            "kind": "invalid_svn",
            "fields": {"reason": reason},
        }),
        other => serde_json::json!({
            "kind": "unknown",
            "fields": {"message": other.to_string()},
        }),
    }
}

fn map_sat_metadata_error(fn_name: &str, err: &SatMetadataError) -> SidereonStatus {
    set_last_error(format!("{fn_name}: {err}"));
    record_engine_error(
        SidereonEngineErrorFamily::SatMetadata,
        fn_name,
        sat_metadata_error_value(err),
    );
    SidereonStatus::InvalidArgument
}

// --- Svn value helpers ------------------------------------------------------

/// Construct and validate a Space Vehicle Number (`Svn::new`).
#[no_mangle]
pub unsafe extern "C" fn sidereon_svn_new(
    system: u32,
    number: u16,
    out: *mut SidereonSvn,
) -> SidereonStatus {
    const OP: &str = "sidereon_svn_new";
    clear_outputs!([out], []);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_uninit_out(out, OP, "out"));
        let sys = c_try!(gnss_system_from_c_code(OP, "system", system));
        let svn = match CoreSvn::new(sys, number) {
            Ok(v) => v,
            Err(err) => return map_sat_metadata_error(OP, &err),
        };
        out.write(svn_to_c(svn));
        SidereonStatus::Ok
    })
}

/// Parse a four-character SVN token (`G074`, `R802`, ...).
#[no_mangle]
pub unsafe extern "C" fn sidereon_svn_parse(
    text: *const u8,
    len: usize,
    out: *mut SidereonSvn,
) -> SidereonStatus {
    const OP: &str = "sidereon_svn_parse";
    clear_outputs!([out], [text => len]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_uninit_out(out, OP, "out"));
        let bytes = c_try!(require_slice(text, len, OP, "text"));
        let Ok(s) = str::from_utf8(bytes) else {
            set_last_error(format!("{OP}: text is not valid UTF-8"));
            return SidereonStatus::InvalidToken;
        };
        let svn: CoreSvn = match s.parse() {
            Ok(v) => v,
            Err(err) => return map_sat_metadata_error(OP, &err),
        };
        out.write(svn_to_c(svn));
        SidereonStatus::Ok
    })
}

/// Format an SVN in four-character SINEX form (e.g. `G074`). Variable-length
/// byte output contract.
#[no_mangle]
pub unsafe extern "C" fn sidereon_svn_format(
    svn: SidereonSvn,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_svn_format";
    clear_outputs!([out_written, out_required; out => len], []);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let svn = c_try!(svn_from_c(OP, svn));
        let text = svn.to_string();
        c_try!(copy_prefix_to_c(
            OP,
            "out",
            text.as_bytes(),
            out,
            len,
            out_written,
            out_required,
        ));
        SidereonStatus::Ok
    })
}

// --- MetadataEpoch & Validity helpers ---------------------------------------

/// Construct and validate a `SidereonMetadataEpoch` (`MetadataEpoch::new`).
/// Second 86400 normalizes to midnight of the following day.
#[no_mangle]
pub unsafe extern "C" fn sidereon_metadata_epoch_new(
    year: u16,
    day_of_year: u16,
    second_of_day: u32,
    out: *mut SidereonMetadataEpoch,
) -> SidereonStatus {
    const OP: &str = "sidereon_metadata_epoch_new";
    clear_outputs!([out], []);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_uninit_out(out, OP, "out"));
        let epoch = match CoreMetadataEpoch::new(year, day_of_year, second_of_day) {
            Ok(v) => v,
            Err(err) => return map_sat_metadata_error(OP, &err),
        };
        out.write(epoch_to_c(epoch));
        SidereonStatus::Ok
    })
}

/// Construct a `SidereonMetadataEpoch` from a calendar date
/// (`MetadataEpoch::from_calendar`).
#[no_mangle]
pub unsafe extern "C" fn sidereon_metadata_epoch_from_calendar(
    year: u16,
    month: u8,
    day: u8,
    second_of_day: u32,
    out: *mut SidereonMetadataEpoch,
) -> SidereonStatus {
    const OP: &str = "sidereon_metadata_epoch_from_calendar";
    clear_outputs!([out], []);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_uninit_out(out, OP, "out"));
        let epoch = match CoreMetadataEpoch::from_calendar(year, month, day, second_of_day) {
            Ok(v) => v,
            Err(err) => return map_sat_metadata_error(OP, &err),
        };
        out.write(epoch_to_c(epoch));
        SidereonStatus::Ok
    })
}

/// Construct a `SidereonMetadataEpoch` from Unix UTC microseconds
/// (`MetadataEpoch::from_utc_instant`).
#[no_mangle]
pub unsafe extern "C" fn sidereon_metadata_epoch_from_utc_unix_us(
    unix_us: i64,
    out: *mut SidereonMetadataEpoch,
) -> SidereonStatus {
    const OP: &str = "sidereon_metadata_epoch_from_utc_unix_us";
    clear_outputs!([out], []);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_uninit_out(out, OP, "out"));
        let epoch = match CoreMetadataEpoch::from_utc_instant(UtcInstant::from_unix_microseconds(
            unix_us,
        )) {
            Ok(v) => v,
            Err(err) => return map_sat_metadata_error(OP, &err),
        };
        out.write(epoch_to_c(epoch));
        SidereonStatus::Ok
    })
}

/// Convert a `SidereonMetadataEpoch` to Unix UTC microseconds
/// (`MetadataEpoch::to_utc_instant`).
#[no_mangle]
pub unsafe extern "C" fn sidereon_metadata_epoch_to_utc_unix_us(
    epoch: SidereonMetadataEpoch,
    out_unix_us: *mut i64,
) -> SidereonStatus {
    const OP: &str = "sidereon_metadata_epoch_to_utc_unix_us";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_unix_us, OP, "out_unix_us"));
        *out = 0;
        let epoch = c_try!(epoch_from_c(OP, epoch));
        *out = epoch.to_utc_instant().unix_microseconds();
        SidereonStatus::Ok
    })
}

/// Convert a `SidereonMetadataEpoch` to `(year, month, day)`
/// (`MetadataEpoch::calendar_date`).
#[no_mangle]
pub unsafe extern "C" fn sidereon_metadata_epoch_calendar_date(
    epoch: SidereonMetadataEpoch,
    out_year: *mut u16,
    out_month: *mut u8,
    out_day: *mut u8,
) -> SidereonStatus {
    const OP: &str = "sidereon_metadata_epoch_calendar_date";
    clear_outputs!([out_year, out_month, out_day], []);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_year = c_try!(require_out(out_year, OP, "out_year"));
        let out_month = c_try!(require_out(out_month, OP, "out_month"));
        let out_day = c_try!(require_out(out_day, OP, "out_day"));
        *out_year = 0;
        *out_month = 0;
        *out_day = 0;
        let epoch = c_try!(epoch_from_c(OP, epoch));
        let (y, m, d) = epoch.calendar_date();
        *out_year = y;
        *out_month = m;
        *out_day = d;
        SidereonStatus::Ok
    })
}

/// Parse a `YYYY:DDD:SSSSS` SINEX metadata epoch string.
#[no_mangle]
pub unsafe extern "C" fn sidereon_metadata_epoch_parse(
    text: *const u8,
    len: usize,
    out: *mut SidereonMetadataEpoch,
) -> SidereonStatus {
    const OP: &str = "sidereon_metadata_epoch_parse";
    clear_outputs!([out], [text => len]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_uninit_out(out, OP, "out"));
        let bytes = c_try!(require_slice(text, len, OP, "text"));
        let Ok(s) = str::from_utf8(bytes) else {
            set_last_error(format!("{OP}: text is not valid UTF-8"));
            return SidereonStatus::InvalidToken;
        };
        let epoch: CoreMetadataEpoch = match s.parse() {
            Ok(v) => v,
            Err(err) => return map_sat_metadata_error(OP, &err),
        };
        out.write(epoch_to_c(epoch));
        SidereonStatus::Ok
    })
}

/// Format a `SidereonMetadataEpoch` as `YYYY:DDD:SSSSS`. Variable-length byte
/// output contract.
#[no_mangle]
pub unsafe extern "C" fn sidereon_metadata_epoch_format(
    epoch: SidereonMetadataEpoch,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_metadata_epoch_format";
    clear_outputs!([out_written, out_required; out => len], []);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let epoch = c_try!(epoch_from_c(OP, epoch));
        let text = epoch.to_string();
        c_try!(copy_prefix_to_c(
            OP,
            "out",
            text.as_bytes(),
            out,
            len,
            out_written,
            out_required,
        ));
        SidereonStatus::Ok
    })
}

/// Test whether a half-open `SidereonMetadataValidity` contains `epoch`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_metadata_validity_contains(
    validity: SidereonMetadataValidity,
    epoch: SidereonMetadataEpoch,
    out_contains: *mut bool,
) -> SidereonStatus {
    const OP: &str = "sidereon_metadata_validity_contains";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_contains, OP, "out_contains"));
        *out = false;
        let epoch = c_try!(epoch_from_c(OP, epoch));
        let start = if validity.has_start {
            Some(c_try!(epoch_from_c(OP, validity.start)))
        } else {
            None
        };
        let end = if validity.has_end {
            Some(c_try!(epoch_from_c(OP, validity.end)))
        } else {
            None
        };
        *out = start.is_none_or(|s| s <= epoch) && end.is_none_or(|e| epoch < e);
        SidereonStatus::Ok
    })
}

// --- SatelliteMetadata parse / free / block accessors -----------------------

/// Parse an IGS satellite metadata SINEX document (`SatelliteMetadata::parse`).
/// Release with `sidereon_satellite_metadata_free`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_metadata_parse(
    text: *const u8,
    len: usize,
    out_metadata: *mut *mut SidereonSatelliteMetadata,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_metadata_parse";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_metadata, OP, "out_metadata"));
        *out = ptr::null_mut();
        let bytes = c_try!(require_slice(text, len, OP, "text"));
        let Ok(s) = str::from_utf8(bytes) else {
            set_last_error(format!("{OP}: text is not valid UTF-8"));
            return SidereonStatus::InvalidToken;
        };
        let inner = match CoreSatelliteMetadata::parse(s) {
            Ok(v) => v,
            Err(err) => return map_sat_metadata_error(OP, &err),
        };
        write_boxed_handle(out, SidereonSatelliteMetadata { inner });
        SidereonStatus::Ok
    })
}

/// Release a `SidereonSatelliteMetadata` handle. Passing NULL is a no-op.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_metadata_free(
    metadata: *mut SidereonSatelliteMetadata,
) {
    ffi_boundary("sidereon_satellite_metadata_free", (), || {
        free_boxed(metadata);
    });
}

/// Read fixed-width SINEX header metadata.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_metadata_header_meta(
    metadata: *const SidereonSatelliteMetadata,
    out_meta: *mut SidereonSinexHeaderMeta,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_metadata_header_meta";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_meta, OP, "out_meta"));
        *out = SidereonSinexHeaderMeta::default();
        let md = c_try!(require_ref(metadata, OP, "metadata"));
        let h = md.inner.header();
        *out = SidereonSinexHeaderMeta {
            has_created: h.created.is_some(),
            created: h.created.map_or_else(Default::default, epoch_to_c),
            has_data_start: h.data_start.is_some(),
            data_start: h.data_start.map_or_else(Default::default, epoch_to_c),
            has_data_end: h.data_end.is_some(),
            data_end: h.data_end.map_or_else(Default::default, epoch_to_c),
        };
        SidereonStatus::Ok
    })
}

unsafe fn copy_metadata_text(
    fn_name: &str,
    text: &str,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    c_try!(copy_prefix_to_c(
        fn_name,
        "out",
        text.as_bytes(),
        out,
        len,
        out_written,
        out_required,
    ));
    SidereonStatus::Ok
}

/// Copy a SINEX header string field (`field`: 0 = version, 1 = file_agency,
/// 2 = data_agency, 3 = full header line).
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_metadata_header_text(
    metadata: *const SidereonSatelliteMetadata,
    field: u32,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_metadata_header_text";
    clear_outputs!([out_written, out_required; out => len], [metadata]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let md = c_try!(require_ref(metadata, OP, "metadata"));
        let h = md.inner.header();
        let text = match field {
            0 => h.version.as_str(),
            1 => h.file_agency.as_str(),
            2 => h.data_agency.as_str(),
            3 => h.line.as_str(),
            other => {
                set_last_error(format!("{OP}: invalid header field {other}"));
                return SidereonStatus::InvalidArgument;
            }
        };
        copy_metadata_text(OP, text, out, len, out_written, out_required)
    })
}

/// Read the row count of each modelled block (`identifiers`, `orbital_slots`,
/// `prn_assignments`, `frequency_channels`, `masses`, `centers_of_mass`,
/// `eccentricities`, `transmit_powers`, `other_blocks`).
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_metadata_identifier_count(
    metadata: *const SidereonSatelliteMetadata,
    out_count: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_metadata_identifier_count";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_count, OP, "out_count"));
        *out = 0;
        let md = c_try!(require_ref(metadata, OP, "metadata"));
        *out = md.inner.identifiers().len();
        SidereonStatus::Ok
    })
}

/// Read fixed-width fields of `identifiers[index]`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_metadata_identifier_at(
    metadata: *const SidereonSatelliteMetadata,
    index: usize,
    out_meta: *mut SidereonSatelliteIdentifierMeta,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_metadata_identifier_at";
    clear_outputs!([out_meta], [metadata]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_uninit_out(out_meta, OP, "out_meta"));
        let md = c_try!(require_ref(metadata, OP, "metadata"));
        let Some(row) = md.inner.identifiers().get(index) else {
            set_last_error(format!("{OP}: index {index} out of range"));
            return SidereonStatus::InvalidArgument;
        };
        out.write(SidereonSatelliteIdentifierMeta {
            svn: svn_to_c(row.svn),
            has_cospar_id: row.cospar_id.is_some(),
            has_norad_id: row.norad_id.is_some(),
            norad_id: row.norad_id.unwrap_or(0),
            has_block: row.block.is_some(),
            line: row.line,
        });
        SidereonStatus::Ok
    })
}

/// Copy a text field of `identifiers[index]` (`field`: 0 = cospar_id, 1 = block,
/// 2 = comment). Empty when the optional field is absent.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_metadata_identifier_text(
    metadata: *const SidereonSatelliteMetadata,
    index: usize,
    field: u32,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_metadata_identifier_text";
    clear_outputs!([out_written, out_required; out => len], [metadata]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let md = c_try!(require_ref(metadata, OP, "metadata"));
        let Some(row) = md.inner.identifiers().get(index) else {
            set_last_error(format!("{OP}: index {index} out of range"));
            return SidereonStatus::InvalidArgument;
        };
        let text = match field {
            0 => row.cospar_id.as_deref().unwrap_or(""),
            1 => row.block.as_deref().unwrap_or(""),
            2 => row.comment.as_str(),
            other => {
                set_last_error(format!("{OP}: invalid identifier text field {other}"));
                return SidereonStatus::InvalidArgument;
            }
        };
        copy_metadata_text(OP, text, out, len, out_written, out_required)
    })
}

/// Copy all `SATELLITE/PRN` fixed-width row records. Variable-length contract.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_metadata_prn_assignments(
    metadata: *const SidereonSatelliteMetadata,
    out: *mut SidereonPrnAssignmentMeta,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_metadata_prn_assignments";
    clear_outputs!([out_written, out_required; out => len], [metadata]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let md = c_try!(require_ref(metadata, OP, "metadata"));
        let rows: Vec<SidereonPrnAssignmentMeta> = md
            .inner
            .prn_assignments()
            .iter()
            .map(|r| SidereonPrnAssignmentMeta {
                svn: svn_to_c(r.svn),
                validity: validity_to_c(r.validity),
                prn: satellite_token(r.prn),
                line: r.line,
            })
            .collect();
        c_try!(copy_prefix_to_c(
            OP,
            "out",
            &rows,
            out,
            len,
            out_written,
            out_required
        ));
        SidereonStatus::Ok
    })
}

/// Copy the comment text of `prn_assignments[index]`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_metadata_prn_assignment_comment(
    metadata: *const SidereonSatelliteMetadata,
    index: usize,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_metadata_prn_assignment_comment";
    clear_outputs!([out_written, out_required; out => len], [metadata]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let md = c_try!(require_ref(metadata, OP, "metadata"));
        let Some(row) = md.inner.prn_assignments().get(index) else {
            set_last_error(format!("{OP}: index {index} out of range"));
            return SidereonStatus::InvalidArgument;
        };
        copy_metadata_text(OP, &row.comment, out, len, out_written, out_required)
    })
}

/// Copy all `SATELLITE/PLANE` fixed-width row records.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_metadata_orbital_slots(
    metadata: *const SidereonSatelliteMetadata,
    out: *mut SidereonOrbitalSlotMeta,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_metadata_orbital_slots";
    clear_outputs!([out_written, out_required; out => len], [metadata]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let md = c_try!(require_ref(metadata, OP, "metadata"));
        let rows: Vec<SidereonOrbitalSlotMeta> = md
            .inner
            .orbital_slots()
            .iter()
            .map(|r| SidereonOrbitalSlotMeta {
                svn: svn_to_c(r.svn),
                validity: validity_to_c(r.validity),
                plane: r.plane as u8,
                line: r.line,
            })
            .collect();
        c_try!(copy_prefix_to_c(
            OP,
            "out",
            &rows,
            out,
            len,
            out_written,
            out_required
        ));
        SidereonStatus::Ok
    })
}

/// Copy a text field of `orbital_slots[index]` (`field`: 0 = slot, 1 = comment).
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_metadata_orbital_slot_text(
    metadata: *const SidereonSatelliteMetadata,
    index: usize,
    field: u32,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_metadata_orbital_slot_text";
    clear_outputs!([out_written, out_required; out => len], [metadata]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let md = c_try!(require_ref(metadata, OP, "metadata"));
        let Some(row) = md.inner.orbital_slots().get(index) else {
            set_last_error(format!("{OP}: index {index} out of range"));
            return SidereonStatus::InvalidArgument;
        };
        let text = match field {
            0 => row.slot.as_str(),
            1 => row.comment.as_str(),
            other => {
                set_last_error(format!("{OP}: invalid orbital slot text field {other}"));
                return SidereonStatus::InvalidArgument;
            }
        };
        copy_metadata_text(OP, text, out, len, out_written, out_required)
    })
}

/// Copy all `SATELLITE/FREQUENCY_CHANNEL` fixed-width row records.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_metadata_frequency_channels(
    metadata: *const SidereonSatelliteMetadata,
    out: *mut SidereonSatMetadataFrequencyChannelMeta,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_metadata_frequency_channels";
    clear_outputs!([out_written, out_required; out => len], [metadata]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let md = c_try!(require_ref(metadata, OP, "metadata"));
        let rows: Vec<SidereonSatMetadataFrequencyChannelMeta> = md
            .inner
            .frequency_channels()
            .iter()
            .map(|r| SidereonSatMetadataFrequencyChannelMeta {
                svn: svn_to_c(r.svn),
                validity: validity_to_c(r.validity),
                channel: r.channel,
                line: r.line,
            })
            .collect();
        c_try!(copy_prefix_to_c(
            OP,
            "out",
            &rows,
            out,
            len,
            out_written,
            out_required
        ));
        SidereonStatus::Ok
    })
}

/// Copy all `SATELLITE/MASS` fixed-width row records.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_metadata_masses(
    metadata: *const SidereonSatelliteMetadata,
    out: *mut SidereonSatelliteMassMeta,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_metadata_masses";
    clear_outputs!([out_written, out_required; out => len], [metadata]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let md = c_try!(require_ref(metadata, OP, "metadata"));
        let rows: Vec<SidereonSatelliteMassMeta> = md
            .inner
            .masses()
            .iter()
            .map(|r| SidereonSatelliteMassMeta {
                svn: svn_to_c(r.svn),
                validity: validity_to_c(r.validity),
                mass_kg: r.mass_kg,
                line: r.line,
            })
            .collect();
        c_try!(copy_prefix_to_c(
            OP,
            "out",
            &rows,
            out,
            len,
            out_written,
            out_required
        ));
        SidereonStatus::Ok
    })
}

/// Copy all `SATELLITE/COM` fixed-width row records.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_metadata_centers_of_mass(
    metadata: *const SidereonSatelliteMetadata,
    out: *mut SidereonCenterOfMassMeta,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_metadata_centers_of_mass";
    clear_outputs!([out_written, out_required; out => len], [metadata]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let md = c_try!(require_ref(metadata, OP, "metadata"));
        let rows: Vec<SidereonCenterOfMassMeta> = md
            .inner
            .centers_of_mass()
            .iter()
            .map(|r| SidereonCenterOfMassMeta {
                svn: svn_to_c(r.svn),
                validity: validity_to_c(r.validity),
                position_m: r.position_m,
                line: r.line,
            })
            .collect();
        c_try!(copy_prefix_to_c(
            OP,
            "out",
            &rows,
            out,
            len,
            out_written,
            out_required
        ));
        SidereonStatus::Ok
    })
}

/// Copy all `SATELLITE/ECCENTRICITY` fixed-width row records.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_metadata_eccentricities(
    metadata: *const SidereonSatelliteMetadata,
    out: *mut SidereonSatMetadataEccentricityMeta,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_metadata_eccentricities";
    clear_outputs!([out_written, out_required; out => len], [metadata]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let md = c_try!(require_ref(metadata, OP, "metadata"));
        let rows: Vec<SidereonSatMetadataEccentricityMeta> = md
            .inner
            .eccentricities()
            .iter()
            .map(|r| SidereonSatMetadataEccentricityMeta {
                svn: svn_to_c(r.svn),
                technique: technique_to_c(r.technique),
                position_m: r.position_m,
                line: r.line,
            })
            .collect();
        c_try!(copy_prefix_to_c(
            OP,
            "out",
            &rows,
            out,
            len,
            out_written,
            out_required
        ));
        SidereonStatus::Ok
    })
}

/// Copy a text field of `eccentricities[index]` (`field`: 0 = equipment,
/// 1 = comment).
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_metadata_eccentricity_text(
    metadata: *const SidereonSatelliteMetadata,
    index: usize,
    field: u32,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_metadata_eccentricity_text";
    clear_outputs!([out_written, out_required; out => len], [metadata]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let md = c_try!(require_ref(metadata, OP, "metadata"));
        let Some(row) = md.inner.eccentricities().get(index) else {
            set_last_error(format!("{OP}: index {index} out of range"));
            return SidereonStatus::InvalidArgument;
        };
        let text = match field {
            0 => row.equipment.as_str(),
            1 => row.comment.as_str(),
            other => {
                set_last_error(format!("{OP}: invalid eccentricity text field {other}"));
                return SidereonStatus::InvalidArgument;
            }
        };
        copy_metadata_text(OP, text, out, len, out_written, out_required)
    })
}

/// Copy all `SATELLITE/TX_POWER` fixed-width row records.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_metadata_transmit_powers(
    metadata: *const SidereonSatelliteMetadata,
    out: *mut SidereonTransmitPowerMeta,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_metadata_transmit_powers";
    clear_outputs!([out_written, out_required; out => len], [metadata]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let md = c_try!(require_ref(metadata, OP, "metadata"));
        let rows: Vec<SidereonTransmitPowerMeta> = md
            .inner
            .transmit_powers()
            .iter()
            .map(|r| SidereonTransmitPowerMeta {
                svn: svn_to_c(r.svn),
                validity: validity_to_c(r.validity),
                power_w: r.power_w,
                line: r.line,
            })
            .collect();
        c_try!(copy_prefix_to_c(
            OP,
            "out",
            &rows,
            out,
            len,
            out_written,
            out_required
        ));
        SidereonStatus::Ok
    })
}

/// Number of unmodelled raw blocks retained in `other_blocks`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_metadata_other_block_count(
    metadata: *const SidereonSatelliteMetadata,
    out_count: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_metadata_other_block_count";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_count, OP, "out_count"));
        *out = 0;
        let md = c_try!(require_ref(metadata, OP, "metadata"));
        *out = md.inner.other_blocks().len();
        SidereonStatus::Ok
    })
}

/// Read line number and body line count of `other_blocks[index]`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_metadata_other_block_info(
    metadata: *const SidereonSatelliteMetadata,
    index: usize,
    out_line: *mut usize,
    out_line_count: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_metadata_other_block_info";
    clear_outputs!([out_line, out_line_count], [metadata]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out_line = c_try!(require_out(out_line, OP, "out_line"));
        let out_line_count = c_try!(require_out(out_line_count, OP, "out_line_count"));
        *out_line = 0;
        *out_line_count = 0;
        let md = c_try!(require_ref(metadata, OP, "metadata"));
        let Some(block) = md.inner.other_blocks().get(index) else {
            set_last_error(format!("{OP}: index {index} out of range"));
            return SidereonStatus::InvalidArgument;
        };
        *out_line = block.line;
        *out_line_count = block.lines.len();
        SidereonStatus::Ok
    })
}

/// Copy `name` (`field == 0`) or `title` (`field == 1`) of `other_blocks[index]`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_metadata_other_block_text(
    metadata: *const SidereonSatelliteMetadata,
    index: usize,
    field: u32,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_metadata_other_block_text";
    clear_outputs!([out_written, out_required; out => len], [metadata]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let md = c_try!(require_ref(metadata, OP, "metadata"));
        let Some(block) = md.inner.other_blocks().get(index) else {
            set_last_error(format!("{OP}: index {index} out of range"));
            return SidereonStatus::InvalidArgument;
        };
        let text = match field {
            0 => block.name.as_str(),
            1 => block.title.as_str(),
            other => {
                set_last_error(format!("{OP}: invalid other_block text field {other}"));
                return SidereonStatus::InvalidArgument;
            }
        };
        copy_metadata_text(OP, text, out, len, out_written, out_required)
    })
}

/// Copy line `line_index` of `other_blocks[block_index]`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_metadata_other_block_line(
    metadata: *const SidereonSatelliteMetadata,
    block_index: usize,
    line_index: usize,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_metadata_other_block_line";
    clear_outputs!([out_written, out_required; out => len], [metadata]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let md = c_try!(require_ref(metadata, OP, "metadata"));
        let Some(block) = md.inner.other_blocks().get(block_index) else {
            set_last_error(format!("{OP}: block_index {block_index} out of range"));
            return SidereonStatus::InvalidArgument;
        };
        let Some(line) = block.lines.get(line_index) else {
            set_last_error(format!("{OP}: line_index {line_index} out of range"));
            return SidereonStatus::InvalidArgument;
        };
        copy_metadata_text(OP, line, out, len, out_written, out_required)
    })
}

// --- SatelliteMetadata query methods ----------------------------------------

/// Find the index in `identifiers` for `svn` (`SatelliteMetadata::identifier`).
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_metadata_identifier_index(
    metadata: *const SidereonSatelliteMetadata,
    svn: SidereonSvn,
    out_present: *mut bool,
    out_index: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_metadata_identifier_index";
    clear_outputs!([out_present, out_index], [metadata]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_present = c_try!(require_out(out_present, OP, "out_present"));
        let out_index = c_try!(require_out(out_index, OP, "out_index"));
        *out_present = false;
        *out_index = 0;
        let md = c_try!(require_ref(metadata, OP, "metadata"));
        let svn = c_try!(svn_from_c(OP, svn));
        if let Some(idx) = md.inner.identifiers().iter().position(|r| r.svn == svn) {
            *out_present = true;
            *out_index = idx;
        }
        SidereonStatus::Ok
    })
}

/// Copy a satellite's COSPAR ID (`SatelliteMetadata::cospar_id`).
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_metadata_cospar_id(
    metadata: *const SidereonSatelliteMetadata,
    svn: SidereonSvn,
    out_present: *mut bool,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_metadata_cospar_id";
    clear_outputs!([out_present, out_written, out_required; out => len], [metadata]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_present = c_try!(require_out(out_present, OP, "out_present"));
        *out_present = false;
        c_try!(init_copy_counts(OP, out_written, out_required));
        let md = c_try!(require_ref(metadata, OP, "metadata"));
        let svn = c_try!(svn_from_c(OP, svn));
        if let Some(cospar) = md.inner.cospar_id(svn) {
            *out_present = true;
            c_try!(copy_prefix_to_c(
                OP,
                "out",
                cospar.as_bytes(),
                out,
                len,
                out_written,
                out_required,
            ));
        }
        SidereonStatus::Ok
    })
}

/// Look up a satellite's NORAD catalog number (`SatelliteMetadata::norad_id`).
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_metadata_norad_id(
    metadata: *const SidereonSatelliteMetadata,
    svn: SidereonSvn,
    out_present: *mut bool,
    out_norad_id: *mut u32,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_metadata_norad_id";
    clear_outputs!([out_present, out_norad_id], [metadata]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_present = c_try!(require_out(out_present, OP, "out_present"));
        let out_norad_id = c_try!(require_out(out_norad_id, OP, "out_norad_id"));
        *out_present = false;
        *out_norad_id = 0;
        let md = c_try!(require_ref(metadata, OP, "metadata"));
        let svn = c_try!(svn_from_c(OP, svn));
        if let Some(id) = md.inner.norad_id(svn) {
            *out_present = true;
            *out_norad_id = id;
        }
        SidereonStatus::Ok
    })
}

/// Copy a satellite's block type (`SatelliteMetadata::block`).
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_metadata_block(
    metadata: *const SidereonSatelliteMetadata,
    svn: SidereonSvn,
    out_present: *mut bool,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_metadata_block";
    clear_outputs!([out_present, out_written, out_required; out => len], [metadata]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_present = c_try!(require_out(out_present, OP, "out_present"));
        *out_present = false;
        c_try!(init_copy_counts(OP, out_written, out_required));
        let md = c_try!(require_ref(metadata, OP, "metadata"));
        let svn = c_try!(svn_from_c(OP, svn));
        if let Some(block) = md.inner.block(svn) {
            *out_present = true;
            c_try!(copy_prefix_to_c(
                OP,
                "out",
                block.as_bytes(),
                out,
                len,
                out_written,
                out_required,
            ));
        }
        SidereonStatus::Ok
    })
}

/// Reverse-lookup SVN by NORAD catalog number (`SatelliteMetadata::svn_for_norad_id`).
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_metadata_svn_for_norad_id(
    metadata: *const SidereonSatelliteMetadata,
    norad_id: u32,
    out_present: *mut bool,
    out_svn: *mut SidereonSvn,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_metadata_svn_for_norad_id";
    clear_outputs!([out_present, out_svn], [metadata]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out_present = c_try!(require_out(out_present, OP, "out_present"));
        let out_svn = c_try!(require_out(out_svn, OP, "out_svn"));
        *out_present = false;
        *out_svn = SidereonSvn {
            system: 0,
            number: 0,
        };
        let md = c_try!(require_ref(metadata, OP, "metadata"));
        if let Some(svn) = md.inner.svn_for_norad_id(norad_id) {
            *out_present = true;
            *out_svn = svn_to_c(svn);
        }
        SidereonStatus::Ok
    })
}

/// Reverse-lookup SVN by COSPAR ID (`SatelliteMetadata::svn_for_cospar_id`).
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_metadata_svn_for_cospar_id(
    metadata: *const SidereonSatelliteMetadata,
    cospar_id: *const u8,
    cospar_len: usize,
    out_present: *mut bool,
    out_svn: *mut SidereonSvn,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_metadata_svn_for_cospar_id";
    clear_outputs!([out_present, out_svn], [metadata, cospar_id => cospar_len]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out_present = c_try!(require_out(out_present, OP, "out_present"));
        let out_svn = c_try!(require_out(out_svn, OP, "out_svn"));
        *out_present = false;
        *out_svn = SidereonSvn {
            system: 0,
            number: 0,
        };
        let md = c_try!(require_ref(metadata, OP, "metadata"));
        let bytes = c_try!(require_slice(cospar_id, cospar_len, OP, "cospar_id"));
        let Ok(s) = str::from_utf8(bytes) else {
            set_last_error(format!("{OP}: cospar_id is not valid UTF-8"));
            return SidereonStatus::InvalidToken;
        };
        if let Some(svn) = md.inner.svn_for_cospar_id(s) {
            *out_present = true;
            *out_svn = svn_to_c(svn);
        }
        SidereonStatus::Ok
    })
}

/// Look up a satellite's launch date (`SatelliteMetadata::launch_date`).
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_metadata_launch_date(
    metadata: *const SidereonSatelliteMetadata,
    svn: SidereonSvn,
    out_present: *mut bool,
    out_epoch: *mut SidereonMetadataEpoch,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_metadata_launch_date";
    clear_outputs!([out_present, out_epoch], [metadata]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_present = c_try!(require_out(out_present, OP, "out_present"));
        let out_epoch = c_try!(require_out(out_epoch, OP, "out_epoch"));
        *out_present = false;
        *out_epoch = SidereonMetadataEpoch::default();
        let md = c_try!(require_ref(metadata, OP, "metadata"));
        let svn = c_try!(svn_from_c(OP, svn));
        if let Some(ep) = md.inner.launch_date(svn) {
            *out_present = true;
            *out_epoch = epoch_to_c(ep);
        }
        SidereonStatus::Ok
    })
}

/// Look up when a satellite's last PRN assignment ended
/// (`SatelliteMetadata::decommission_epoch`).
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_metadata_decommission_epoch(
    metadata: *const SidereonSatelliteMetadata,
    svn: SidereonSvn,
    out_present: *mut bool,
    out_epoch: *mut SidereonMetadataEpoch,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_metadata_decommission_epoch";
    clear_outputs!([out_present, out_epoch], [metadata]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_present = c_try!(require_out(out_present, OP, "out_present"));
        let out_epoch = c_try!(require_out(out_epoch, OP, "out_epoch"));
        *out_present = false;
        *out_epoch = SidereonMetadataEpoch::default();
        let md = c_try!(require_ref(metadata, OP, "metadata"));
        let svn = c_try!(svn_from_c(OP, svn));
        if let Some(ep) = md.inner.decommission_epoch(svn) {
            *out_present = true;
            *out_epoch = epoch_to_c(ep);
        }
        SidereonStatus::Ok
    })
}

/// Look up the PRN a satellite holds at `epoch` (`SatelliteMetadata::prn_at`).
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_metadata_prn_at(
    metadata: *const SidereonSatelliteMetadata,
    svn: SidereonSvn,
    epoch: SidereonMetadataEpoch,
    out_present: *mut bool,
    out_prn: *mut SidereonSatelliteToken,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_metadata_prn_at";
    clear_outputs!([out_present, out_prn], [metadata]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_present = c_try!(require_out(out_present, OP, "out_present"));
        let out_prn = c_try!(require_out(out_prn, OP, "out_prn"));
        *out_present = false;
        *out_prn = SidereonSatelliteToken {
            bytes: [0; SATELLITE_TOKEN_C_BYTES],
        };
        let md = c_try!(require_ref(metadata, OP, "metadata"));
        let svn = c_try!(svn_from_c(OP, svn));
        let epoch = c_try!(epoch_from_c(OP, epoch));
        if let Some(prn) = md.inner.prn_at(svn, epoch) {
            *out_present = true;
            *out_prn = satellite_token(prn);
        }
        SidereonStatus::Ok
    })
}

/// Look up the SVN holding `prn_sat_id` at `epoch` (`SatelliteMetadata::svn_at`).
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_metadata_svn_at(
    metadata: *const SidereonSatelliteMetadata,
    prn_sat_id: *const c_char,
    epoch: SidereonMetadataEpoch,
    out_present: *mut bool,
    out_svn: *mut SidereonSvn,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_metadata_svn_at";
    clear_outputs!(
        [out_present, out_svn],
        [metadata],
        [crate::text_ranges(
            crate::MAX_SATELLITE_TOKEN_BYTES,
            [prn_sat_id]
        )]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_present = c_try!(require_out(out_present, OP, "out_present"));
        let out_svn = c_try!(require_out(out_svn, OP, "out_svn"));
        *out_present = false;
        *out_svn = SidereonSvn {
            system: 0,
            number: 0,
        };
        let md = c_try!(require_ref(metadata, OP, "metadata"));
        let prn = c_try!(parse_satellite_token(OP, prn_sat_id));
        let epoch = c_try!(epoch_from_c(OP, epoch));
        if let Some(svn) = md.inner.svn_at(prn, epoch) {
            *out_present = true;
            *out_svn = svn_to_c(svn);
        }
        SidereonStatus::Ok
    })
}

/// Copy every assignment of `prn_sat_id`, earliest first
/// (`SatelliteMetadata::prn_history`). Variable-length output contract.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_metadata_prn_history(
    metadata: *const SidereonSatelliteMetadata,
    prn_sat_id: *const c_char,
    out: *mut SidereonPrnAssignmentMeta,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_metadata_prn_history";
    clear_outputs!(
        [out_written, out_required; out => len],
        [metadata],
        [crate::text_ranges(crate::MAX_SATELLITE_TOKEN_BYTES, [prn_sat_id])]
    );
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let md = c_try!(require_ref(metadata, OP, "metadata"));
        let prn = c_try!(parse_satellite_token(OP, prn_sat_id));
        let rows: Vec<SidereonPrnAssignmentMeta> = md
            .inner
            .prn_history(prn)
            .into_iter()
            .map(|r| SidereonPrnAssignmentMeta {
                svn: svn_to_c(r.svn),
                validity: validity_to_c(r.validity),
                prn: satellite_token(r.prn),
                line: r.line,
            })
            .collect();
        c_try!(copy_prefix_to_c(
            OP,
            "out",
            &rows,
            out,
            len,
            out_written,
            out_required
        ));
        SidereonStatus::Ok
    })
}

/// Copy every PRN reassignment in `[start, end)`
/// (`SatelliteMetadata::prn_reassignments`). Variable-length output contract.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_metadata_prn_reassignments(
    metadata: *const SidereonSatelliteMetadata,
    start: SidereonMetadataEpoch,
    end: SidereonMetadataEpoch,
    out: *mut SidereonPrnReassignment,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_metadata_prn_reassignments";
    clear_outputs!([out_written, out_required; out => len], [metadata]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let md = c_try!(require_ref(metadata, OP, "metadata"));
        let start = c_try!(epoch_from_c(OP, start));
        let end = c_try!(epoch_from_c(OP, end));
        let rows: Vec<SidereonPrnReassignment> = md
            .inner
            .prn_reassignments(start, end)
            .into_iter()
            .map(|r| SidereonPrnReassignment {
                prn: satellite_token(r.prn),
                epoch: epoch_to_c(r.epoch),
                from_svn: svn_to_c(r.from_svn),
                from_end: epoch_to_c(r.from_end),
                to_svn: svn_to_c(r.to_svn),
            })
            .collect();
        c_try!(copy_prefix_to_c(
            OP,
            "out",
            &rows,
            out,
            len,
            out_written,
            out_required
        ));
        SidereonStatus::Ok
    })
}

/// Find the active `orbital_slots` index for `(svn, epoch)`
/// (`SatelliteMetadata::orbital_slot_at`).
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_metadata_orbital_slot_at(
    metadata: *const SidereonSatelliteMetadata,
    svn: SidereonSvn,
    epoch: SidereonMetadataEpoch,
    out_present: *mut bool,
    out_index: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_metadata_orbital_slot_at";
    clear_outputs!([out_present, out_index], [metadata]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_present = c_try!(require_out(out_present, OP, "out_present"));
        let out_index = c_try!(require_out(out_index, OP, "out_index"));
        *out_present = false;
        *out_index = 0;
        let md = c_try!(require_ref(metadata, OP, "metadata"));
        let svn = c_try!(svn_from_c(OP, svn));
        let epoch = c_try!(epoch_from_c(OP, epoch));
        if let Some(idx) = md
            .inner
            .orbital_slots()
            .iter()
            .position(|row| row.svn == svn && row.validity.contains(epoch))
        {
            *out_present = true;
            *out_index = idx;
        }
        SidereonStatus::Ok
    })
}

/// Look up a GLONASS satellite's frequency channel at `epoch`
/// (`SatelliteMetadata::frequency_channel_at`).
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_metadata_frequency_channel_at(
    metadata: *const SidereonSatelliteMetadata,
    svn: SidereonSvn,
    epoch: SidereonMetadataEpoch,
    out_present: *mut bool,
    out_channel: *mut i8,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_metadata_frequency_channel_at";
    clear_outputs!([out_present, out_channel], [metadata]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_present = c_try!(require_out(out_present, OP, "out_present"));
        let out_channel = c_try!(require_out(out_channel, OP, "out_channel"));
        *out_present = false;
        *out_channel = 0;
        let md = c_try!(require_ref(metadata, OP, "metadata"));
        let svn = c_try!(svn_from_c(OP, svn));
        let epoch = c_try!(epoch_from_c(OP, epoch));
        if let Some(ch) = md.inner.frequency_channel_at(svn, epoch) {
            *out_present = true;
            *out_channel = ch;
        }
        SidereonStatus::Ok
    })
}

/// Look up a satellite's mass in kilograms at `epoch`
/// (`SatelliteMetadata::mass_kg_at`).
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_metadata_mass_kg_at(
    metadata: *const SidereonSatelliteMetadata,
    svn: SidereonSvn,
    epoch: SidereonMetadataEpoch,
    out_present: *mut bool,
    out_mass_kg: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_metadata_mass_kg_at";
    clear_outputs!([out_present, out_mass_kg], [metadata]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_present = c_try!(require_out(out_present, OP, "out_present"));
        let out_mass_kg = c_try!(require_out(out_mass_kg, OP, "out_mass_kg"));
        *out_present = false;
        *out_mass_kg = 0.0;
        let md = c_try!(require_ref(metadata, OP, "metadata"));
        let svn = c_try!(svn_from_c(OP, svn));
        let epoch = c_try!(epoch_from_c(OP, epoch));
        if let Some(mass) = md.inner.mass_kg_at(svn, epoch) {
            *out_present = true;
            *out_mass_kg = mass;
        }
        SidereonStatus::Ok
    })
}

/// Look up a satellite's centre of mass `[x, y, z]` in metres at `epoch`
/// (`SatelliteMetadata::center_of_mass_at`).
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_metadata_center_of_mass_at(
    metadata: *const SidereonSatelliteMetadata,
    svn: SidereonSvn,
    epoch: SidereonMetadataEpoch,
    out_present: *mut bool,
    out_position_m: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_metadata_center_of_mass_at";
    clear_outputs!([out_present, out_position_m => 3], [metadata]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_present = c_try!(require_out(out_present, OP, "out_present"));
        *out_present = false;
        let _ = c_try!(require_out(out_position_m, OP, "out_position_m"));
        let out_slice = slice::from_raw_parts_mut(out_position_m, 3);
        out_slice.fill(0.0);
        let md = c_try!(require_ref(metadata, OP, "metadata"));
        let svn = c_try!(svn_from_c(OP, svn));
        let epoch = c_try!(epoch_from_c(OP, epoch));
        if let Some(pos) = md.inner.center_of_mass_at(svn, epoch) {
            *out_present = true;
            out_slice.copy_from_slice(&pos);
        }
        SidereonStatus::Ok
    })
}

/// Look up a satellite's total transmit power in watts at `epoch`
/// (`SatelliteMetadata::tx_power_w_at`).
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_metadata_tx_power_w_at(
    metadata: *const SidereonSatelliteMetadata,
    svn: SidereonSvn,
    epoch: SidereonMetadataEpoch,
    out_present: *mut bool,
    out_power_w: *mut u16,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_metadata_tx_power_w_at";
    clear_outputs!([out_present, out_power_w], [metadata]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_present = c_try!(require_out(out_present, OP, "out_present"));
        let out_power_w = c_try!(require_out(out_power_w, OP, "out_power_w"));
        *out_present = false;
        *out_power_w = 0;
        let md = c_try!(require_ref(metadata, OP, "metadata"));
        let svn = c_try!(svn_from_c(OP, svn));
        let epoch = c_try!(epoch_from_c(OP, epoch));
        if let Some(p) = md.inner.tx_power_w_at(svn, epoch) {
            *out_present = true;
            *out_power_w = p;
        }
        SidereonStatus::Ok
    })
}

/// Copy indices into `eccentricities` belonging to `svn`
/// (`SatelliteMetadata::eccentricities_of`). Variable-length output contract.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_metadata_eccentricities_of(
    metadata: *const SidereonSatelliteMetadata,
    svn: SidereonSvn,
    out_indices: *mut usize,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_metadata_eccentricities_of";
    clear_outputs!([out_written, out_required; out_indices => len], [metadata]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let md = c_try!(require_ref(metadata, OP, "metadata"));
        let svn = c_try!(svn_from_c(OP, svn));
        let indices: Vec<usize> = md
            .inner
            .eccentricities()
            .iter()
            .enumerate()
            .filter_map(|(i, row)| (row.svn == svn).then_some(i))
            .collect();
        c_try!(copy_prefix_to_c(
            OP,
            "out_indices",
            &indices,
            out_indices,
            len,
            out_written,
            out_required,
        ));
        SidereonStatus::Ok
    })
}

/// Read the `SatelliteIdentity` fixed-width summary of `svn` at `epoch`
/// (`SatelliteMetadata::identity_at`).
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_metadata_identity_at(
    metadata: *const SidereonSatelliteMetadata,
    svn: SidereonSvn,
    epoch: SidereonMetadataEpoch,
    out_present: *mut bool,
    out_identity: *mut SidereonSatelliteIdentityMeta,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_metadata_identity_at";
    clear_outputs!([out_present, out_identity], [metadata]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_present = c_try!(require_out(out_present, OP, "out_present"));
        let out_identity = c_try!(require_out(out_identity, OP, "out_identity"));
        *out_present = false;
        *out_identity = empty_identity_meta();
        let md = c_try!(require_ref(metadata, OP, "metadata"));
        let svn = c_try!(svn_from_c(OP, svn));
        let epoch = c_try!(epoch_from_c(OP, epoch));
        if let Some(id) = md.inner.identity_at(svn, epoch) {
            *out_present = true;
            *out_identity = identity_to_c(&id);
        }
        SidereonStatus::Ok
    })
}

/// Read the `SatelliteIdentity` fixed-width summary for `prn_sat_id` at `epoch`
/// (`SatelliteMetadata::identity_for_prn_at`).
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_metadata_identity_for_prn_at(
    metadata: *const SidereonSatelliteMetadata,
    prn_sat_id: *const c_char,
    epoch: SidereonMetadataEpoch,
    out_present: *mut bool,
    out_identity: *mut SidereonSatelliteIdentityMeta,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_metadata_identity_for_prn_at";
    clear_outputs!(
        [out_present, out_identity],
        [metadata],
        [crate::text_ranges(
            crate::MAX_SATELLITE_TOKEN_BYTES,
            [prn_sat_id]
        )]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_present = c_try!(require_out(out_present, OP, "out_present"));
        let out_identity = c_try!(require_out(out_identity, OP, "out_identity"));
        *out_present = false;
        *out_identity = empty_identity_meta();
        let md = c_try!(require_ref(metadata, OP, "metadata"));
        let prn = c_try!(parse_satellite_token(OP, prn_sat_id));
        let epoch = c_try!(epoch_from_c(OP, epoch));
        if let Some(id) = md.inner.identity_for_prn_at(prn, epoch) {
            *out_present = true;
            *out_identity = identity_to_c(&id);
        }
        SidereonStatus::Ok
    })
}

/// Snapshot every satellite holding a PRN at `epoch`, ordered by PRN
/// (`SatelliteMetadata::satellites_at`). Release with
/// `sidereon_satellite_identity_list_free`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_metadata_satellites_at(
    metadata: *const SidereonSatelliteMetadata,
    epoch: SidereonMetadataEpoch,
    out_list: *mut *mut SidereonSatelliteIdentityList,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_metadata_satellites_at";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_list, OP, "out_list"));
        *out = ptr::null_mut();
        let md = c_try!(require_ref(metadata, OP, "metadata"));
        let epoch = c_try!(epoch_from_c(OP, epoch));
        let items = md.inner.satellites_at(epoch);
        write_boxed_handle(out, SidereonSatelliteIdentityList { items });
        SidereonStatus::Ok
    })
}

/// Number of entries in a `SidereonSatelliteIdentityList`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_identity_list_count(
    list: *const SidereonSatelliteIdentityList,
    out_count: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_identity_list_count";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_count, OP, "out_count"));
        *out = 0;
        let list = c_try!(require_ref(list, OP, "list"));
        *out = list.items.len();
        SidereonStatus::Ok
    })
}

/// Read fixed-width fields of `list[index]`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_identity_list_at(
    list: *const SidereonSatelliteIdentityList,
    index: usize,
    out_identity: *mut SidereonSatelliteIdentityMeta,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_identity_list_at";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_identity, OP, "out_identity"));
        *out = empty_identity_meta();
        let list = c_try!(require_ref(list, OP, "list"));
        let Some(item) = list.items.get(index) else {
            set_last_error(format!("{OP}: index {index} out of range"));
            return SidereonStatus::InvalidArgument;
        };
        *out = identity_to_c(item);
        SidereonStatus::Ok
    })
}

/// Copy `cospar_id` (`field == 0`) or `block` (`field == 1`) of `list[index]`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_identity_list_text(
    list: *const SidereonSatelliteIdentityList,
    index: usize,
    field: u32,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_identity_list_text";
    clear_outputs!([out_written, out_required; out => len], [list]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let list = c_try!(require_ref(list, OP, "list"));
        let Some(item) = list.items.get(index) else {
            set_last_error(format!("{OP}: index {index} out of range"));
            return SidereonStatus::InvalidArgument;
        };
        let text = match field {
            0 => item.cospar_id.as_deref().unwrap_or(""),
            1 => item.block.as_deref().unwrap_or(""),
            other => {
                set_last_error(format!("{OP}: invalid identity text field {other}"));
                return SidereonStatus::InvalidArgument;
            }
        };
        copy_metadata_text(OP, text, out, len, out_written, out_required)
    })
}

/// Release a `SidereonSatelliteIdentityList`. Passing NULL is a no-op.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_identity_list_free(
    list: *mut SidereonSatelliteIdentityList,
) {
    ffi_boundary("sidereon_satellite_identity_list_free", (), || {
        free_boxed(list);
    });
}

// --- Constellation dated-catalog bridges ------------------------------------

/// Build a dated constellation catalog for `system` at `epoch` from an IGS
/// satellite metadata file (`constellation::from_sat_metadata_at`). Release
/// with `sidereon_dated_catalog_free`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_constellation_from_sat_metadata_at(
    system: u32,
    metadata: *const SidereonSatelliteMetadata,
    epoch: SidereonMetadataEpoch,
    out_catalog: *mut *mut SidereonDatedCatalog,
) -> SidereonStatus {
    const OP: &str = "sidereon_constellation_from_sat_metadata_at";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_catalog, OP, "out_catalog"));
        *out = ptr::null_mut();
        let system = c_try!(gnss_system_from_c_code(OP, "system", system));
        let md = c_try!(require_ref(metadata, OP, "metadata"));
        let epoch = c_try!(epoch_from_c(OP, epoch));
        let dated = core_from_sat_metadata_at(system, &md.inner, epoch);
        write_boxed_handle(
            out,
            SidereonDatedCatalog {
                epoch: Some(dated.epoch),
                records: dated.records,
                without_norad_id: dated.without_norad_id,
            },
        );
        SidereonStatus::Ok
    })
}

/// Overlay an IGS satellite metadata file on a `SidereonConstellation` at
/// `epoch` (`constellation::merge_sat_metadata_at`). Release with
/// `sidereon_dated_catalog_free`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_constellation_merge_sat_metadata_at(
    catalog: *const SidereonConstellation,
    metadata: *const SidereonSatelliteMetadata,
    epoch: SidereonMetadataEpoch,
    out_dated: *mut *mut SidereonDatedCatalog,
) -> SidereonStatus {
    const OP: &str = "sidereon_constellation_merge_sat_metadata_at";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_dated, OP, "out_dated"));
        *out = ptr::null_mut();
        let catalog = c_try!(require_ref(catalog, OP, "catalog"));
        let md = c_try!(require_ref(metadata, OP, "metadata"));
        let epoch = c_try!(epoch_from_c(OP, epoch));
        let records = core_merge_sat_metadata_at(&catalog.records, &md.inner, epoch);
        write_boxed_handle(
            out,
            SidereonDatedCatalog {
                epoch: Some(epoch),
                records,
                without_norad_id: Vec::new(),
            },
        );
        SidereonStatus::Ok
    })
}

/// Read the epoch associated with a `SidereonDatedCatalog`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_dated_catalog_epoch(
    dated: *const SidereonDatedCatalog,
    out_has_epoch: *mut bool,
    out_epoch: *mut SidereonMetadataEpoch,
) -> SidereonStatus {
    const OP: &str = "sidereon_dated_catalog_epoch";
    clear_outputs!([out_has_epoch, out_epoch], [dated]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out_has = c_try!(require_out(out_has_epoch, OP, "out_has_epoch"));
        let out_ep = c_try!(require_out(out_epoch, OP, "out_epoch"));
        *out_has = false;
        *out_ep = SidereonMetadataEpoch::default();
        let dated = c_try!(require_ref(dated, OP, "dated"));
        if let Some(ep) = dated.epoch {
            *out_has = true;
            *out_ep = epoch_to_c(ep);
        }
        SidereonStatus::Ok
    })
}

/// Number of dated records in a `SidereonDatedCatalog`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_dated_catalog_record_count(
    dated: *const SidereonDatedCatalog,
    out_count: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_dated_catalog_record_count";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_count, OP, "out_count"));
        *out = 0;
        let dated = c_try!(require_ref(dated, OP, "dated"));
        *out = dated.records.len();
        SidereonStatus::Ok
    })
}

/// Read the `SidereonConstellationRecord` at `index`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_dated_catalog_record_at(
    dated: *const SidereonDatedCatalog,
    index: usize,
    out_record: *mut SidereonConstellationRecord,
) -> SidereonStatus {
    const OP: &str = "sidereon_dated_catalog_record_at";
    clear_outputs!([out_record], [dated]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_uninit_out(out_record, OP, "out_record"));
        let dated = c_try!(require_ref(dated, OP, "dated"));
        let Some(row) = dated.records.get(index) else {
            set_last_error(format!("{OP}: index {index} out of range"));
            return SidereonStatus::InvalidArgument;
        };
        let r = &row.record;
        out.write(SidereonConstellationRecord {
            system: gnss_system_to_c(r.system),
            prn: r.prn,
            svn_present: r.svn.is_some(),
            svn: r.svn.unwrap_or(0),
            norad_id: r.norad_id,
            fdma_channel_present: r.fdma_channel.is_some(),
            fdma_channel: r.fdma_channel.unwrap_or(0),
            active: r.active,
            usable: r.usable,
        });
        SidereonStatus::Ok
    })
}

/// Read the matching (`conflict == false`) or conflicting (`conflict == true`)
/// `SatMetadataSource` fixed-width metadata for `dated.records[index]`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_dated_catalog_record_source_meta(
    dated: *const SidereonDatedCatalog,
    index: usize,
    conflict: bool,
    out_present: *mut bool,
    out_meta: *mut SidereonSatMetadataSourceMeta,
) -> SidereonStatus {
    const OP: &str = "sidereon_dated_catalog_record_source_meta";
    clear_outputs!([out_present, out_meta], [dated]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out_present = c_try!(require_out(out_present, OP, "out_present"));
        let out_meta = c_try!(require_out(out_meta, OP, "out_meta"));
        *out_present = false;
        *out_meta = empty_sat_metadata_source_meta();
        let dated = c_try!(require_ref(dated, OP, "dated"));
        let Some(row) = dated.records.get(index) else {
            set_last_error(format!("{OP}: index {index} out of range"));
            return SidereonStatus::InvalidArgument;
        };
        let src = if conflict {
            row.metadata_conflict.as_ref()
        } else {
            row.metadata.as_ref()
        };
        if let Some(src) = src {
            *out_present = true;
            *out_meta = sat_metadata_source_to_c(src);
        }
        SidereonStatus::Ok
    })
}

/// Copy `cospar_id` (`field == 0`) or `block` (`field == 1`) from the matching
/// (`conflict == false`) or conflicting (`conflict == true`) metadata source
/// of `dated.records[index]`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_dated_catalog_record_source_text(
    dated: *const SidereonDatedCatalog,
    index: usize,
    conflict: bool,
    field: u32,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_dated_catalog_record_source_text";
    clear_outputs!([out_written, out_required; out => len], [dated]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let dated = c_try!(require_ref(dated, OP, "dated"));
        let Some(row) = dated.records.get(index) else {
            set_last_error(format!("{OP}: index {index} out of range"));
            return SidereonStatus::InvalidArgument;
        };
        let src = if conflict {
            row.metadata_conflict.as_ref()
        } else {
            row.metadata.as_ref()
        };
        let text = match (src, field) {
            (Some(s), 0) => s.cospar_id.as_deref().unwrap_or(""),
            (Some(s), 1) => s.block.as_deref().unwrap_or(""),
            (None, 0 | 1) => "",
            (_, other) => {
                set_last_error(format!("{OP}: invalid source text field {other}"));
                return SidereonStatus::InvalidArgument;
            }
        };
        copy_metadata_text(OP, text, out, len, out_written, out_required)
    })
}

/// Copy SVNs that held a PRN at the epoch but had no NORAD catalog number
/// (`DatedCatalog::without_norad_id`). Variable-length output contract.
#[no_mangle]
pub unsafe extern "C" fn sidereon_dated_catalog_without_norad_id(
    dated: *const SidereonDatedCatalog,
    out: *mut SidereonSvn,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_dated_catalog_without_norad_id";
    clear_outputs!([out_written, out_required; out => len], [dated]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let dated = c_try!(require_ref(dated, OP, "dated"));
        let svns: Vec<SidereonSvn> = dated
            .without_norad_id
            .iter()
            .copied()
            .map(svn_to_c)
            .collect();
        c_try!(copy_prefix_to_c(
            OP,
            "out",
            &svns,
            out,
            len,
            out_written,
            out_required
        ));
        SidereonStatus::Ok
    })
}

/// Extract plain constellation records (`constellation::dated_records`) into a
/// `SidereonConstellation` handle usable with diff, validate, and CSV export.
/// Release with `sidereon_constellation_free`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_dated_catalog_to_constellation(
    dated: *const SidereonDatedCatalog,
    out_catalog: *mut *mut SidereonConstellation,
) -> SidereonStatus {
    const OP: &str = "sidereon_dated_catalog_to_constellation";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_catalog, OP, "out_catalog"));
        *out = ptr::null_mut();
        let dated = c_try!(require_ref(dated, OP, "dated"));
        let records = core_dated_records(&dated.records);
        write_boxed_handle(out, SidereonConstellation { records });
        SidereonStatus::Ok
    })
}

/// Release a `SidereonDatedCatalog`. Passing NULL is a no-op.
#[no_mangle]
pub unsafe extern "C" fn sidereon_dated_catalog_free(dated: *mut SidereonDatedCatalog) {
    ffi_boundary("sidereon_dated_catalog_free", (), || {
        free_boxed(dated);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::MaybeUninit;
    use std::path::PathBuf;

    #[test]
    fn igs_satellite_metadata_queries_and_dated_catalog_match_engine() {
        let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/sat_metadata/igs_satellite_metadata.snx");
        let text = std::fs::read_to_string(&fixture).expect("read IGS metadata fixture");
        let core = CoreSatelliteMetadata::parse(&text).expect("core parse");

        unsafe {
            let mut md: *mut SidereonSatelliteMetadata = ptr::null_mut();
            assert_eq!(
                sidereon_satellite_metadata_parse(text.as_ptr(), text.len(), &mut md),
                SidereonStatus::Ok
            );

            // Check block counts against engine
            let mut id_count = 0usize;
            assert_eq!(
                sidereon_satellite_metadata_identifier_count(md, &mut id_count),
                SidereonStatus::Ok
            );
            assert_eq!(id_count, core.identifiers().len());
            assert!(id_count > 100);

            let (mut w, mut req) = (0usize, 0usize);
            assert_eq!(
                sidereon_satellite_metadata_prn_assignments(
                    md,
                    ptr::null_mut(),
                    0,
                    &mut w,
                    &mut req
                ),
                SidereonStatus::Ok
            );
            assert_eq!(req, core.prn_assignments().len());

            // Check epoch & SVN value helpers
            let mut epoch = MaybeUninit::<SidereonMetadataEpoch>::uninit();
            assert_eq!(
                sidereon_metadata_epoch_from_calendar(2024, 1, 1, 0, epoch.as_mut_ptr()),
                SidereonStatus::Ok
            );
            let epoch = epoch.assume_init();
            let core_epoch = CoreMetadataEpoch::from_calendar(2024, 1, 1, 0).unwrap();
            assert_eq!(epoch.year, core_epoch.year());
            assert_eq!(epoch.day_of_year, core_epoch.day_of_year());

            let mut unix_us = 0i64;
            assert_eq!(
                sidereon_metadata_epoch_to_utc_unix_us(epoch, &mut unix_us),
                SidereonStatus::Ok
            );
            assert_eq!(unix_us, core_epoch.to_utc_instant().unix_microseconds());

            let mut svn_present = false;
            let mut svn = SidereonSvn {
                system: 0,
                number: 0,
            };
            assert_eq!(
                sidereon_satellite_metadata_svn_at(
                    md,
                    c"G04".as_ptr(),
                    epoch,
                    &mut svn_present,
                    &mut svn
                ),
                SidereonStatus::Ok
            );
            let core_g04: GnssSatelliteId = "G04".parse().unwrap();
            let exp_svn = core.svn_at(core_g04, core_epoch).expect("G04 svn");
            assert!(svn_present);
            assert_eq!(svn, svn_to_c(exp_svn));

            let mut has_norad = false;
            let mut norad = 0u32;
            assert_eq!(
                sidereon_satellite_metadata_norad_id(md, svn, &mut has_norad, &mut norad),
                SidereonStatus::Ok
            );
            assert_eq!(has_norad, core.norad_id(exp_svn).is_some());
            assert_eq!(norad, core.norad_id(exp_svn).unwrap_or(0));

            let mut has_mass = false;
            let mut mass_kg = 0.0;
            assert_eq!(
                sidereon_satellite_metadata_mass_kg_at(md, svn, epoch, &mut has_mass, &mut mass_kg),
                SidereonStatus::Ok
            );
            assert_eq!(has_mass, core.mass_kg_at(exp_svn, core_epoch).is_some());
            if let Some(exp_mass) = core.mass_kg_at(exp_svn, core_epoch) {
                assert_eq!(mass_kg.to_bits(), exp_mass.to_bits());
            }

            let mut has_com = false;
            let mut com = [0.0; 3];
            assert_eq!(
                sidereon_satellite_metadata_center_of_mass_at(
                    md,
                    svn,
                    epoch,
                    &mut has_com,
                    com.as_mut_ptr()
                ),
                SidereonStatus::Ok
            );
            assert_eq!(
                has_com,
                core.center_of_mass_at(exp_svn, core_epoch).is_some()
            );
            if let Some(exp_com) = core.center_of_mass_at(exp_svn, core_epoch) {
                assert_eq!(com.map(f64::to_bits), exp_com.map(f64::to_bits));
            }

            // Reassignments across 2019 match core
            let mut start_ep = MaybeUninit::<SidereonMetadataEpoch>::uninit();
            let mut end_ep = MaybeUninit::<SidereonMetadataEpoch>::uninit();
            assert_eq!(
                sidereon_metadata_epoch_new(2019, 1, 0, start_ep.as_mut_ptr()),
                SidereonStatus::Ok
            );
            assert_eq!(
                sidereon_metadata_epoch_new(2020, 1, 0, end_ep.as_mut_ptr()),
                SidereonStatus::Ok
            );
            let start_ep = start_ep.assume_init();
            let end_ep = end_ep.assume_init();
            let exp_re = core.prn_reassignments(
                CoreMetadataEpoch::new(2019, 1, 0).unwrap(),
                CoreMetadataEpoch::new(2020, 1, 0).unwrap(),
            );
            assert_eq!(
                sidereon_satellite_metadata_prn_reassignments(
                    md,
                    start_ep,
                    end_ep,
                    ptr::null_mut(),
                    0,
                    &mut w,
                    &mut req,
                ),
                SidereonStatus::Ok
            );
            assert_eq!(req, exp_re.len());

            // satellites_at matches core
            let mut list: *mut SidereonSatelliteIdentityList = ptr::null_mut();
            assert_eq!(
                sidereon_satellite_metadata_satellites_at(md, epoch, &mut list),
                SidereonStatus::Ok
            );
            let exp_sats = core.satellites_at(core_epoch);
            let mut list_count = 0usize;
            assert_eq!(
                sidereon_satellite_identity_list_count(list, &mut list_count),
                SidereonStatus::Ok
            );
            assert_eq!(list_count, exp_sats.len());
            sidereon_satellite_identity_list_free(list);

            // Constellation dated catalog: from_sat_metadata_at + dated_records + merge_sat_metadata_at
            let mut dated: *mut SidereonDatedCatalog = ptr::null_mut();
            assert_eq!(
                sidereon_constellation_from_sat_metadata_at(
                    SidereonGnssSystem::Gps as u32,
                    md,
                    epoch,
                    &mut dated,
                ),
                SidereonStatus::Ok
            );
            let exp_dated = core_from_sat_metadata_at(GnssSystem::Gps, &core, core_epoch);
            let mut rec_count = 0usize;
            assert_eq!(
                sidereon_dated_catalog_record_count(dated, &mut rec_count),
                SidereonStatus::Ok
            );
            assert_eq!(rec_count, exp_dated.records.len());

            let mut plain: *mut SidereonConstellation = ptr::null_mut();
            assert_eq!(
                sidereon_dated_catalog_to_constellation(dated, &mut plain),
                SidereonStatus::Ok
            );
            let mut overlay: *mut SidereonDatedCatalog = ptr::null_mut();
            assert_eq!(
                sidereon_constellation_merge_sat_metadata_at(plain, md, epoch, &mut overlay),
                SidereonStatus::Ok
            );
            let mut overlay_count = 0usize;
            assert_eq!(
                sidereon_dated_catalog_record_count(overlay, &mut overlay_count),
                SidereonStatus::Ok
            );
            assert_eq!(overlay_count, exp_dated.records.len());

            // Error path populates SatMetadata family
            let bad = b"not a sinex file\n";
            let mut bad_md: *mut SidereonSatelliteMetadata = ptr::null_mut();
            assert_eq!(
                sidereon_satellite_metadata_parse(bad.as_ptr(), bad.len(), &mut bad_md),
                SidereonStatus::InvalidArgument
            );
            assert!(bad_md.is_null());
            let mut info = SidereonEngineErrorInfo {
                family: SidereonEngineErrorFamily::None,
                payload_len: 0,
            };
            assert_eq!(
                sidereon_last_engine_error_info(&mut info),
                SidereonStatus::Ok
            );
            assert_eq!(info.family, SidereonEngineErrorFamily::SatMetadata);

            sidereon_dated_catalog_free(overlay);
            sidereon_constellation_free(plain);
            sidereon_dated_catalog_free(dated);
            sidereon_satellite_metadata_free(md);
        }
    }
}
