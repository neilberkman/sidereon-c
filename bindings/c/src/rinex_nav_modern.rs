use super::*;
use sidereon_core::rinex::nav::{
    encode_nav_file, parse_nav_file, BeidouCnavFields, BeidouSatelliteType, ModernBroadcastRecord,
    ModernNavMessage, ModernNavParameters, NavEntry, NavEpoch, NavFile, NavHeader, NavVersion,
    NavicL1Fields,
};

/// A modern RINEX 4 navigation message with its own ephemeris layout.
/// Mirrors `sidereon_core::rinex::nav::ModernNavMessage`.
#[repr(u32)]
#[non_exhaustive]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonModernNavMessage {
    /// BeiDou B-CNAV1 on B1C (`CNV1`).
    BeidouCnav1 = 0,
    /// BeiDou B-CNAV2 on B2a (`CNV2`).
    BeidouCnav2 = 1,
    /// BeiDou B-CNAV3 on B2b (`CNV3`).
    BeidouCnav3 = 2,
    /// NavIC L1 SPS (`L1NV`).
    NavicL1 = 3,
}

/// Satellite orbit type in a BeiDou civilian message (RINEX 4.02 Tables A24-A26).
/// Mirrors `sidereon_core::rinex::nav::BeidouSatelliteType`.
#[repr(u8)]
#[non_exhaustive]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonBeidouSatelliteType {
    /// Geostationary.
    Geo = 1,
    /// Inclined geosynchronous.
    Igso = 2,
    /// Medium Earth orbit.
    Meo = 3,
}

/// Discriminator selecting which message-specific fields a
/// `SidereonModernBroadcastRecord` carries.
/// Mirrors `sidereon_core::rinex::nav::ModernNavParameters`.
#[repr(u32)]
#[non_exhaustive]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonModernNavParametersKind {
    /// BeiDou civilian message fields (`beidou`).
    Beidou = 0,
    /// NavIC L1 message fields (`navic`).
    Navic = 1,
}

/// Calendar date and time as written in a RINEX navigation record body.
/// Mirrors `sidereon_core::rinex::nav::NavEpoch`.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct SidereonNavEpoch {
    /// Four-digit year.
    pub year: i32,
    /// Month in 1..=12.
    pub month: u8,
    /// Day of month in 1..=31.
    pub day: u8,
    /// Hour in 0..=23.
    pub hour: u8,
    /// Minute in 0..=59.
    pub minute: u8,
    /// Second in [0, 60).
    pub second: f64,
}

/// Fields specific to the BeiDou civilian ephemeris formats.
/// Mirrors `sidereon_core::rinex::nav::BeidouCnavFields`.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct SidereonBeidouCnavFields {
    /// Nonzero when `satellite_type` is present.
    pub has_satellite_type: u8,
    /// `SidereonBeidouSatelliteType` code (1 = GEO, 2 = IGSO, 3 = MEO).
    pub satellite_type: u8,
    /// Nonzero when `top_sow` is present.
    pub has_top_sow: u8,
    /// Prediction reference time in seconds of BDT week.
    pub top_sow: f64,
    /// Per-element presence flags for `sisai` in the order OE, OCB, OC1, OC2.
    pub has_sisai: [u8; 4],
    /// SIS accuracy indices in the order OE, OCB, OC1, OC2.
    pub sisai: [i8; 4],
    /// Nonzero when `sismai` is present.
    pub has_sismai: u8,
    /// Signal-in-space monitoring accuracy index (-1 when unavailable in RINEX 4).
    pub sismai: i8,
    /// Nonzero when `integrity` is present.
    pub has_integrity: u8,
    /// Integrity word (DIF/SIF/AIF), with B2a in the high three bits for CNV2.
    pub integrity: u8,
    /// Nonzero when `isc_b1cd_s` is present.
    pub has_isc_b1cd_s: u8,
    /// B1C data-to-pilot inter-signal correction, seconds.
    pub isc_b1cd_s: f64,
    /// Nonzero when `isc_b2ad_s` is present.
    pub has_isc_b2ad_s: u8,
    /// B2a data-to-pilot inter-signal correction, seconds.
    pub isc_b2ad_s: f64,
    /// Nonzero when `tgd_b1cp_s` is present.
    pub has_tgd_b1cp_s: u8,
    /// B1C pilot group delay relative to B3I, seconds.
    pub tgd_b1cp_s: f64,
    /// Nonzero when `tgd_b2ap_s` is present.
    pub has_tgd_b2ap_s: u8,
    /// B2a pilot group delay relative to B3I, seconds.
    pub tgd_b2ap_s: f64,
    /// Nonzero when `tgd_b2bi_s` is present.
    pub has_tgd_b2bi_s: u8,
    /// B2b I group delay relative to B3I, seconds.
    pub tgd_b2bi_s: f64,
    /// Nonzero when `iode` is present.
    pub has_iode: u8,
    /// Ephemeris issue, carried by CNV1 and CNV2.
    pub iode: u8,
    /// Nonzero when `iodc` is present.
    pub has_iodc: u8,
    /// Clock issue, carried by CNV1 and CNV2.
    pub iodc: u16,
}

/// Fields specific to the NavIC L1 ephemeris format (RINEX 4.02 Table A31).
/// Mirrors `sidereon_core::rinex::nav::NavicL1Fields`.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct SidereonNavicL1Fields {
    /// Nonzero when `iodec` is present.
    pub has_iodec: u8,
    /// Combined ephemeris and clock issue.
    pub iodec: u8,
    /// Nonzero when `urai` is present.
    pub has_urai: u8,
    /// User range accuracy index.
    pub urai: i8,
    /// Nonzero when `rsf` is present.
    pub has_rsf: u8,
    /// Reference signal flag (0 for L1 pilot, 1 for S).
    pub rsf: u8,
    /// Nonzero when `tgd_l1p_l5_s` is present.
    pub has_tgd_l1p_l5_s: u8,
    /// L1 pilot to L5 group delay for RSF 0, seconds.
    pub tgd_l1p_l5_s: f64,
    /// Nonzero when `tgd_s_l5_s` is present.
    pub has_tgd_s_l5_s: u8,
    /// S to L5 group delay for RSF 1, seconds.
    pub tgd_s_l5_s: f64,
    /// Nonzero when `isc_s_l1p_s` is present.
    pub has_isc_s_l1p_s: u8,
    /// Inter-signal correction for S when RSF is 0, seconds.
    pub isc_s_l1p_s: f64,
    /// Nonzero when `isc_l1d_l1p_s` is present.
    pub has_isc_l1d_l1p_s: u8,
    /// Inter-signal correction for L1 data when RSF is 0, seconds.
    pub isc_l1d_l1p_s: f64,
    /// Nonzero when `isc_l1p_s_s` is present.
    pub has_isc_l1p_s_s: u8,
    /// Inter-signal correction for L1 pilot when RSF is 1, seconds.
    pub isc_l1p_s_s: f64,
    /// Nonzero when `isc_l1d_s_s` is present.
    pub has_isc_l1d_s_s: u8,
    /// Inter-signal correction for L1 data when RSF is 1, seconds.
    pub isc_l1d_s_s: f64,
}

/// A BeiDou CNAV-1/2/3 or NavIC L1 ephemeris and clock record.
/// Mirrors `sidereon_core::rinex::nav::ModernBroadcastRecord`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonModernBroadcastRecord {
    /// Transmitting satellite token (NUL-terminated ASCII, e.g. `"C19"` or `"I10"`).
    pub satellite_id: SidereonSatelliteToken,
    /// `SidereonModernNavMessage` code.
    pub message: u32,
    /// Clock reference epoch as written in the first body line.
    pub clock_epoch: SidereonNavEpoch,
    /// Clock reference time in BDT for BeiDou or on the GPST axis for NavIC.
    pub toc: SidereonGnssWeekTow,
    /// Orbit reference time.
    pub toe: SidereonGnssWeekTow,
    /// Common Keplerian elements.
    pub elements: SidereonKeplerianElements,
    /// Clock polynomial, in seconds and powers of seconds.
    pub clock: SidereonClockPolynomial,
    /// Nonzero when `adot_m_s` is present.
    pub has_adot_m_s: u8,
    /// Rate of semi-major axis change in metres per second.
    pub adot_m_s: f64,
    /// Nonzero when `delta_n_dot_rad_s2` is present.
    pub has_delta_n_dot_rad_s2: u8,
    /// Rate of mean motion difference in radians per second squared.
    pub delta_n_dot_rad_s2: f64,
    /// Nonzero when `health` is present.
    pub has_health: u8,
    /// Native health word (0 means healthy for both systems).
    pub health: u8,
    /// Nonzero when `stated_transmission_time_sow` is present.
    pub has_stated_transmission_time_sow: u8,
    /// Transmission time in seconds of the week of the clock epoch, as written.
    pub stated_transmission_time_sow: f64,
    /// `SidereonModernNavParametersKind` code selecting `beidou` or `navic`.
    pub parameters_kind: u32,
    /// Active when `parameters_kind == SIDEREON_MODERN_NAV_PARAMETERS_KIND_BEIDOU`.
    pub beidou: SidereonBeidouCnavFields,
    /// Active when `parameters_kind == SIDEREON_MODERN_NAV_PARAMETERS_KIND_NAVIC`.
    pub navic: SidereonNavicL1Fields,
}

/// Output of `sidereon_modern_broadcast_record_evaluate`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonModernBroadcastEvaluation {
    /// Earth-fixed orbit and code-independent clock.
    pub state: SidereonSatelliteState,
    /// Earth-fixed velocity in metres per second.
    pub velocity_m_s: [f64; 3],
}

/// Owned list of BeiDou CNAV and NavIC L1 records decoded from a RINEX 4
/// navigation file (`NavFile::modern_ephemerides`). Release with
/// `sidereon_rinex_nav_modern_records_free`.
pub struct SidereonRinexNavModernRecords {
    records: Vec<ModernBroadcastRecord>,
}

pub(crate) fn empty_modern_broadcast_record() -> SidereonModernBroadcastRecord {
    SidereonModernBroadcastRecord {
        satellite_id: satellite_token_from_text(""),
        message: 0,
        clock_epoch: SidereonNavEpoch::default(),
        toc: SidereonGnssWeekTow {
            system: 0,
            week: 0,
            tow_s: 0.0,
        },
        toe: SidereonGnssWeekTow {
            system: 0,
            week: 0,
            tow_s: 0.0,
        },
        elements: SidereonKeplerianElements {
            sqrt_a: 0.0,
            e: 0.0,
            m0: 0.0,
            delta_n: 0.0,
            omega0: 0.0,
            i0: 0.0,
            omega: 0.0,
            omega_dot: 0.0,
            idot: 0.0,
            cuc: 0.0,
            cus: 0.0,
            crc: 0.0,
            crs: 0.0,
            cic: 0.0,
            cis: 0.0,
            toe_sow: 0.0,
        },
        clock: SidereonClockPolynomial {
            af0: 0.0,
            af1: 0.0,
            af2: 0.0,
            toc_sow: 0.0,
        },
        has_adot_m_s: 0,
        adot_m_s: 0.0,
        has_delta_n_dot_rad_s2: 0,
        delta_n_dot_rad_s2: 0.0,
        has_health: 0,
        health: 0,
        has_stated_transmission_time_sow: 0,
        stated_transmission_time_sow: 0.0,
        parameters_kind: 0,
        beidou: SidereonBeidouCnavFields::default(),
        navic: SidereonNavicL1Fields::default(),
    }
}

fn empty_modern_broadcast_evaluation() -> SidereonModernBroadcastEvaluation {
    SidereonModernBroadcastEvaluation {
        state: SidereonSatelliteState {
            orbit: SidereonOrbitState::ZERO,
            clock: SidereonClockOffset::ZERO,
        },
        velocity_m_s: [0.0; 3],
    }
}

fn record_rinex_nav_core_error(op: &str, err: CoreError) -> SidereonStatus {
    crate::engine_error::record_engine_error(
        crate::engine_error::SidereonEngineErrorFamily::RinexNav,
        op,
        crate::engine_error::core_error_value(&err),
    );
    set_last_error(format!("{op}: {err}"));
    SidereonStatus::InvalidArgument
}

pub(crate) fn record_rinex_nav_parse_error(
    op: &str,
    err: sidereon_core::rinex::nav::NavParseError,
) -> SidereonStatus {
    crate::engine_error::record_engine_error(
        crate::engine_error::SidereonEngineErrorFamily::RinexNav,
        op,
        crate::engine_error::nav_parse_error_value(&err),
    );
    set_last_error(format!("{op}: {err}"));
    SidereonStatus::InvalidArgument
}

pub(crate) fn record_rinex_nav_write_error(
    op: &str,
    err: sidereon_core::rinex::nav::NavWriteError,
) -> SidereonStatus {
    crate::engine_error::record_engine_error(
        crate::engine_error::SidereonEngineErrorFamily::RinexNav,
        op,
        crate::engine_error::nav_write_error_value(&err),
    );
    set_last_error(format!("{op}: {err}"));
    SidereonStatus::InvalidArgument
}

fn flag_to_bool(op: &str, field: &str, value: u8) -> Result<bool, SidereonStatus> {
    match value {
        0 => Ok(false),
        1 => Ok(true),
        other => Err(extra_invalid_arg(
            op,
            format!("invalid boolean flag {field} = {other} (expected 0 or 1)"),
        )),
    }
}

fn modern_nav_message_from_c(op: &str, code: u32) -> Result<ModernNavMessage, SidereonStatus> {
    match code {
        x if x == SidereonModernNavMessage::BeidouCnav1 as u32 => Ok(ModernNavMessage::BeidouCnav1),
        x if x == SidereonModernNavMessage::BeidouCnav2 as u32 => Ok(ModernNavMessage::BeidouCnav2),
        x if x == SidereonModernNavMessage::BeidouCnav3 as u32 => Ok(ModernNavMessage::BeidouCnav3),
        x if x == SidereonModernNavMessage::NavicL1 as u32 => Ok(ModernNavMessage::NavicL1),
        _ => Err(extra_invalid_arg(
            op,
            format!("invalid modern nav message code {code}"),
        )),
    }
}

fn modern_nav_message_to_c(msg: ModernNavMessage) -> u32 {
    match msg {
        ModernNavMessage::BeidouCnav1 => SidereonModernNavMessage::BeidouCnav1 as u32,
        ModernNavMessage::BeidouCnav2 => SidereonModernNavMessage::BeidouCnav2 as u32,
        ModernNavMessage::BeidouCnav3 => SidereonModernNavMessage::BeidouCnav3 as u32,
        ModernNavMessage::NavicL1 => SidereonModernNavMessage::NavicL1 as u32,
        _ => SidereonModernNavMessage::BeidouCnav1 as u32,
    }
}

fn beidou_satellite_type_from_c(op: &str, code: u8) -> Result<BeidouSatelliteType, SidereonStatus> {
    BeidouSatelliteType::from_code(code).ok_or_else(|| {
        extra_invalid_arg(
            op,
            format!("invalid BeiDou satellite type code {code} (expected 1..=3)"),
        )
    })
}

fn beidou_cnav_fields_has_any_flag(fields: &SidereonBeidouCnavFields) -> bool {
    fields.has_satellite_type != 0
        || fields.has_top_sow != 0
        || fields.has_sisai.iter().any(|&f| f != 0)
        || fields.has_sismai != 0
        || fields.has_integrity != 0
        || fields.has_isc_b1cd_s != 0
        || fields.has_isc_b2ad_s != 0
        || fields.has_tgd_b1cp_s != 0
        || fields.has_tgd_b2ap_s != 0
        || fields.has_tgd_b2bi_s != 0
        || fields.has_iode != 0
        || fields.has_iodc != 0
}

fn navic_l1_fields_has_any_flag(fields: &SidereonNavicL1Fields) -> bool {
    fields.has_iodec != 0
        || fields.has_urai != 0
        || fields.has_rsf != 0
        || fields.has_tgd_l1p_l5_s != 0
        || fields.has_tgd_s_l5_s != 0
        || fields.has_isc_s_l1p_s != 0
        || fields.has_isc_l1d_l1p_s != 0
        || fields.has_isc_l1p_s_s != 0
        || fields.has_isc_l1d_s_s != 0
}

fn beidou_cnav_fields_from_c(
    op: &str,
    c: &SidereonBeidouCnavFields,
) -> Result<BeidouCnavFields, SidereonStatus> {
    let mut fields = BeidouCnavFields::new();
    if flag_to_bool(op, "beidou.has_satellite_type", c.has_satellite_type)? {
        fields.satellite_type = Some(beidou_satellite_type_from_c(op, c.satellite_type)?);
    }
    if flag_to_bool(op, "beidou.has_top_sow", c.has_top_sow)? {
        fields.top_sow = Some(c.top_sow);
    }
    for i in 0..4 {
        if flag_to_bool(op, "beidou.has_sisai", c.has_sisai[i])? {
            fields.sisai[i] = Some(c.sisai[i]);
        }
    }
    if flag_to_bool(op, "beidou.has_sismai", c.has_sismai)? {
        fields.sismai = Some(c.sismai);
    }
    if flag_to_bool(op, "beidou.has_integrity", c.has_integrity)? {
        fields.integrity = Some(c.integrity);
    }
    if flag_to_bool(op, "beidou.has_isc_b1cd_s", c.has_isc_b1cd_s)? {
        fields.isc_b1cd_s = Some(c.isc_b1cd_s);
    }
    if flag_to_bool(op, "beidou.has_isc_b2ad_s", c.has_isc_b2ad_s)? {
        fields.isc_b2ad_s = Some(c.isc_b2ad_s);
    }
    if flag_to_bool(op, "beidou.has_tgd_b1cp_s", c.has_tgd_b1cp_s)? {
        fields.tgd_b1cp_s = Some(c.tgd_b1cp_s);
    }
    if flag_to_bool(op, "beidou.has_tgd_b2ap_s", c.has_tgd_b2ap_s)? {
        fields.tgd_b2ap_s = Some(c.tgd_b2ap_s);
    }
    if flag_to_bool(op, "beidou.has_tgd_b2bi_s", c.has_tgd_b2bi_s)? {
        fields.tgd_b2bi_s = Some(c.tgd_b2bi_s);
    }
    if flag_to_bool(op, "beidou.has_iode", c.has_iode)? {
        fields.iode = Some(c.iode);
    }
    if flag_to_bool(op, "beidou.has_iodc", c.has_iodc)? {
        fields.iodc = Some(c.iodc);
    }
    Ok(fields)
}

fn beidou_cnav_fields_to_c(f: BeidouCnavFields) -> SidereonBeidouCnavFields {
    SidereonBeidouCnavFields {
        has_satellite_type: u8::from(f.satellite_type.is_some()),
        satellite_type: f.satellite_type.map(|kind| kind as u8).unwrap_or(0),
        has_top_sow: u8::from(f.top_sow.is_some()),
        top_sow: f.top_sow.unwrap_or(0.0),
        has_sisai: f.sisai.map(|v| u8::from(v.is_some())),
        sisai: f.sisai.map(|v| v.unwrap_or(0)),
        has_sismai: u8::from(f.sismai.is_some()),
        sismai: f.sismai.unwrap_or(0),
        has_integrity: u8::from(f.integrity.is_some()),
        integrity: f.integrity.unwrap_or(0),
        has_isc_b1cd_s: u8::from(f.isc_b1cd_s.is_some()),
        isc_b1cd_s: f.isc_b1cd_s.unwrap_or(0.0),
        has_isc_b2ad_s: u8::from(f.isc_b2ad_s.is_some()),
        isc_b2ad_s: f.isc_b2ad_s.unwrap_or(0.0),
        has_tgd_b1cp_s: u8::from(f.tgd_b1cp_s.is_some()),
        tgd_b1cp_s: f.tgd_b1cp_s.unwrap_or(0.0),
        has_tgd_b2ap_s: u8::from(f.tgd_b2ap_s.is_some()),
        tgd_b2ap_s: f.tgd_b2ap_s.unwrap_or(0.0),
        has_tgd_b2bi_s: u8::from(f.tgd_b2bi_s.is_some()),
        tgd_b2bi_s: f.tgd_b2bi_s.unwrap_or(0.0),
        has_iode: u8::from(f.iode.is_some()),
        iode: f.iode.unwrap_or(0),
        has_iodc: u8::from(f.iodc.is_some()),
        iodc: f.iodc.unwrap_or(0),
    }
}

fn navic_l1_fields_from_c(
    op: &str,
    c: &SidereonNavicL1Fields,
) -> Result<NavicL1Fields, SidereonStatus> {
    let mut fields = NavicL1Fields::new();
    if flag_to_bool(op, "navic.has_iodec", c.has_iodec)? {
        fields.iodec = Some(c.iodec);
    }
    if flag_to_bool(op, "navic.has_urai", c.has_urai)? {
        fields.urai = Some(c.urai);
    }
    if flag_to_bool(op, "navic.has_rsf", c.has_rsf)? {
        fields.rsf = Some(c.rsf);
    }
    if flag_to_bool(op, "navic.has_tgd_l1p_l5_s", c.has_tgd_l1p_l5_s)? {
        fields.tgd_l1p_l5_s = Some(c.tgd_l1p_l5_s);
    }
    if flag_to_bool(op, "navic.has_tgd_s_l5_s", c.has_tgd_s_l5_s)? {
        fields.tgd_s_l5_s = Some(c.tgd_s_l5_s);
    }
    if flag_to_bool(op, "navic.has_isc_s_l1p_s", c.has_isc_s_l1p_s)? {
        fields.isc_s_l1p_s = Some(c.isc_s_l1p_s);
    }
    if flag_to_bool(op, "navic.has_isc_l1d_l1p_s", c.has_isc_l1d_l1p_s)? {
        fields.isc_l1d_l1p_s = Some(c.isc_l1d_l1p_s);
    }
    if flag_to_bool(op, "navic.has_isc_l1p_s_s", c.has_isc_l1p_s_s)? {
        fields.isc_l1p_s_s = Some(c.isc_l1p_s_s);
    }
    if flag_to_bool(op, "navic.has_isc_l1d_s_s", c.has_isc_l1d_s_s)? {
        fields.isc_l1d_s_s = Some(c.isc_l1d_s_s);
    }
    Ok(fields)
}

fn navic_l1_fields_to_c(f: NavicL1Fields) -> SidereonNavicL1Fields {
    SidereonNavicL1Fields {
        has_iodec: u8::from(f.iodec.is_some()),
        iodec: f.iodec.unwrap_or(0),
        has_urai: u8::from(f.urai.is_some()),
        urai: f.urai.unwrap_or(0),
        has_rsf: u8::from(f.rsf.is_some()),
        rsf: f.rsf.unwrap_or(0),
        has_tgd_l1p_l5_s: u8::from(f.tgd_l1p_l5_s.is_some()),
        tgd_l1p_l5_s: f.tgd_l1p_l5_s.unwrap_or(0.0),
        has_tgd_s_l5_s: u8::from(f.tgd_s_l5_s.is_some()),
        tgd_s_l5_s: f.tgd_s_l5_s.unwrap_or(0.0),
        has_isc_s_l1p_s: u8::from(f.isc_s_l1p_s.is_some()),
        isc_s_l1p_s: f.isc_s_l1p_s.unwrap_or(0.0),
        has_isc_l1d_l1p_s: u8::from(f.isc_l1d_l1p_s.is_some()),
        isc_l1d_l1p_s: f.isc_l1d_l1p_s.unwrap_or(0.0),
        has_isc_l1p_s_s: u8::from(f.isc_l1p_s_s.is_some()),
        isc_l1p_s_s: f.isc_l1p_s_s.unwrap_or(0.0),
        has_isc_l1d_s_s: u8::from(f.isc_l1d_s_s.is_some()),
        isc_l1d_s_s: f.isc_l1d_s_s.unwrap_or(0.0),
    }
}

pub(crate) fn modern_record_to_c(record: &ModernBroadcastRecord) -> SidereonModernBroadcastRecord {
    let (parameters_kind, beidou, navic) = match record.parameters {
        ModernNavParameters::Beidou(f) => (
            SidereonModernNavParametersKind::Beidou as u32,
            beidou_cnav_fields_to_c(f),
            SidereonNavicL1Fields::default(),
        ),
        ModernNavParameters::Navic(f) => (
            SidereonModernNavParametersKind::Navic as u32,
            SidereonBeidouCnavFields::default(),
            navic_l1_fields_to_c(f),
        ),
        _ => (
            SidereonModernNavParametersKind::Beidou as u32,
            SidereonBeidouCnavFields::default(),
            SidereonNavicL1Fields::default(),
        ),
    };
    SidereonModernBroadcastRecord {
        satellite_id: satellite_token(record.satellite_id),
        message: modern_nav_message_to_c(record.message),
        clock_epoch: SidereonNavEpoch {
            year: record.clock_epoch.year,
            month: record.clock_epoch.month,
            day: record.clock_epoch.day,
            hour: record.clock_epoch.hour,
            minute: record.clock_epoch.minute,
            second: record.clock_epoch.second,
        },
        toc: SidereonGnssWeekTow {
            system: time_scale_to_c_code(record.toc.system),
            week: record.toc.week,
            tow_s: record.toc.tow_s,
        },
        toe: SidereonGnssWeekTow {
            system: time_scale_to_c_code(record.toe.system),
            week: record.toe.week,
            tow_s: record.toe.tow_s,
        },
        elements: SidereonKeplerianElements {
            sqrt_a: record.elements.sqrt_a,
            e: record.elements.e,
            m0: record.elements.m0,
            delta_n: record.elements.delta_n,
            omega0: record.elements.omega0,
            i0: record.elements.i0,
            omega: record.elements.omega,
            omega_dot: record.elements.omega_dot,
            idot: record.elements.idot,
            cuc: record.elements.cuc,
            cus: record.elements.cus,
            crc: record.elements.crc,
            crs: record.elements.crs,
            cic: record.elements.cic,
            cis: record.elements.cis,
            toe_sow: record.elements.toe_sow,
        },
        clock: SidereonClockPolynomial {
            af0: record.clock.af0,
            af1: record.clock.af1,
            af2: record.clock.af2,
            toc_sow: record.clock.toc_sow,
        },
        has_adot_m_s: u8::from(record.adot_m_s.is_some()),
        adot_m_s: record.adot_m_s.unwrap_or(0.0),
        has_delta_n_dot_rad_s2: u8::from(record.delta_n_dot_rad_s2.is_some()),
        delta_n_dot_rad_s2: record.delta_n_dot_rad_s2.unwrap_or(0.0),
        has_health: u8::from(record.health.is_some()),
        health: record.health.unwrap_or(0),
        has_stated_transmission_time_sow: u8::from(record.stated_transmission_time_sow.is_some()),
        stated_transmission_time_sow: record.stated_transmission_time_sow.unwrap_or(0.0),
        parameters_kind,
        beidou,
        navic,
    }
}

fn seed_modern_broadcast_record() -> ModernBroadcastRecord {
    let satellite_id =
        GnssSatelliteId::new(GnssSystem::BeiDou, 19).expect("C19 is a valid satellite ID");
    let toc = GnssWeekTow::new(TimeScale::Bdt, 0, 0.0).expect("BDT week 0 tow 0 is valid");
    let clock_epoch = NavEpoch {
        year: 2026,
        month: 1,
        day: 1,
        hour: 0,
        minute: 0,
        second: 0.0,
    };
    let elements = sidereon_core::ephemeris::KeplerianElements {
        sqrt_a: 1.0,
        e: 0.0,
        m0: 0.0,
        delta_n: 0.0,
        omega0: 0.0,
        i0: 0.0,
        omega: 0.0,
        omega_dot: 0.0,
        idot: 0.0,
        cuc: 0.0,
        cus: 0.0,
        crc: 0.0,
        crs: 0.0,
        cic: 0.0,
        cis: 0.0,
        toe_sow: 0.0,
    };
    let clock = sidereon_core::ephemeris::ClockPolynomial {
        af0: 0.0,
        af1: 0.0,
        af2: 0.0,
        toc_sow: 0.0,
    };
    ModernBroadcastRecord::new(
        satellite_id,
        ModernNavMessage::BeidouCnav1,
        clock_epoch,
        toc,
        toc,
        elements,
        clock,
        ModernNavParameters::Beidou(BeidouCnavFields::new()),
    )
    .expect("static modern broadcast seed is valid")
}

pub(crate) fn modern_record_from_c_raw(
    op: &str,
    c: &SidereonModernBroadcastRecord,
) -> Result<ModernBroadcastRecord, SidereonStatus> {
    let sat_text = fixed_c_token_to_string(op, "record.satellite_id.bytes", &c.satellite_id.bytes)?;
    let satellite_id = GnssSatelliteId::from_str(&sat_text).map_err(|_| {
        set_last_error(format!("{op}: invalid satellite token: {sat_text}"));
        SidereonStatus::InvalidToken
    })?;
    let message = modern_nav_message_from_c(op, c.message)?;
    let clock_epoch = NavEpoch {
        year: c.clock_epoch.year,
        month: c.clock_epoch.month,
        day: c.clock_epoch.day,
        hour: c.clock_epoch.hour,
        minute: c.clock_epoch.minute,
        second: c.clock_epoch.second,
    };
    let toc = gnss_week_tow_from_c(op, &c.toc)?;
    let toe = gnss_week_tow_from_c(op, &c.toe)?;
    let parameters = match c.parameters_kind {
        x if x == SidereonModernNavParametersKind::Beidou as u32 => {
            if navic_l1_fields_has_any_flag(&c.navic) {
                return Err(extra_invalid_arg(
                    op,
                    "navic fields must not be populated when parameters_kind is Beidou",
                ));
            }
            ModernNavParameters::Beidou(beidou_cnav_fields_from_c(op, &c.beidou)?)
        }
        x if x == SidereonModernNavParametersKind::Navic as u32 => {
            if beidou_cnav_fields_has_any_flag(&c.beidou) {
                return Err(extra_invalid_arg(
                    op,
                    "beidou fields must not be populated when parameters_kind is Navic",
                ));
            }
            ModernNavParameters::Navic(navic_l1_fields_from_c(op, &c.navic)?)
        }
        other => {
            return Err(extra_invalid_arg(
                op,
                format!("invalid parameters_kind {other}"),
            ));
        }
    };
    let adot_m_s = flag_to_bool(op, "has_adot_m_s", c.has_adot_m_s)?.then_some(c.adot_m_s);
    let delta_n_dot_rad_s2 = flag_to_bool(op, "has_delta_n_dot_rad_s2", c.has_delta_n_dot_rad_s2)?
        .then_some(c.delta_n_dot_rad_s2);
    let health = flag_to_bool(op, "has_health", c.has_health)?.then_some(c.health);
    let stated_transmission_time_sow = flag_to_bool(
        op,
        "has_stated_transmission_time_sow",
        c.has_stated_transmission_time_sow,
    )?
    .then_some(c.stated_transmission_time_sow);

    let mut record = seed_modern_broadcast_record();
    record.satellite_id = satellite_id;
    record.message = message;
    record.clock_epoch = clock_epoch;
    record.toc = toc;
    record.toe = toe;
    record.elements = c.elements.to_core();
    record.clock = c.clock.to_core();
    record.adot_m_s = adot_m_s;
    record.delta_n_dot_rad_s2 = delta_n_dot_rad_s2;
    record.health = health;
    record.stated_transmission_time_sow = stated_transmission_time_sow;
    record.parameters = parameters;
    Ok(record)
}

fn validate_modern_record_full(
    op: &str,
    record: &ModernBroadcastRecord,
) -> Result<(), SidereonStatus> {
    let mut store =
        BroadcastEphemeris::new(Vec::new()).map_err(|err| record_rinex_nav_core_error(op, err))?;
    store
        .extend_modern_records([record.clone()])
        .map_err(|err| record_rinex_nav_core_error(op, err))
}

fn modern_record_from_c_validated(
    op: &str,
    c: &SidereonModernBroadcastRecord,
) -> Result<ModernBroadcastRecord, SidereonStatus> {
    let record = modern_record_from_c_raw(op, c)?;
    validate_modern_record_full(op, &record)?;
    Ok(record)
}

/// Return an empty `SidereonBeidouCnavFields` matching `BeidouCnavFields::new()`.
#[no_mangle]
pub extern "C" fn sidereon_beidou_cnav_fields_default() -> SidereonBeidouCnavFields {
    beidou_cnav_fields_to_c(BeidouCnavFields::new())
}

/// Return an empty `SidereonNavicL1Fields` matching `NavicL1Fields::new()`.
#[no_mangle]
pub extern "C" fn sidereon_navic_l1_fields_default() -> SidereonNavicL1Fields {
    navic_l1_fields_to_c(NavicL1Fields::new())
}

/// Recognize a RINEX 4 modern navigation message marker from a `SidereonGnssSystem`
/// code and a NUL-terminated message token (`"CNV1"`, `"CNV2"`, `"CNV3"`, `"L1NV"`).
///
/// Safety: `token` must be a valid NUL-terminated UTF-8 C string; `out_found`
/// and `out_message` must be non-null and disjoint.
#[no_mangle]
pub unsafe extern "C" fn sidereon_modern_nav_message_from_rinex(
    system: u32,
    token: *const c_char,
    out_found: *mut bool,
    out_message: *mut u32,
) -> SidereonStatus {
    const OP: &str = "sidereon_modern_nav_message_from_rinex";
    clear_outputs!(
        [out_found, out_message],
        [],
        [crate::text_ranges(usize::MAX, [token])]
    );
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        if !out_found.is_null() && !out_message.is_null() {
            let outputs = [
                Some((
                    c_try!(checked_output_range(OP, out_found, 1, "out_found")),
                    "out_found",
                )),
                Some((
                    c_try!(checked_output_range(OP, out_message, 1, "out_message")),
                    "out_message",
                )),
            ];
            c_try!(reject_overlapping_optional_outputs(OP, &outputs));
        }
        let out_found = c_try!(require_out(out_found, OP, "out_found"));
        let out_message = c_try!(require_out(out_message, OP, "out_message"));
        *out_found = false;
        *out_message = 0;
        let system = c_try!(gnss_system_from_c_code(OP, "system", system));
        let token = c_try!(parse_c_string(OP, "token", token));
        if let Some(msg) = ModernNavMessage::from_rinex(system, &token) {
            *out_found = true;
            *out_message = modern_nav_message_to_c(msg);
        }
        SidereonStatus::Ok
    })
}

/// Copy the RINEX 4 EPH message token bytes (`"CNV1"`, `"CNV2"`, `"CNV3"`, or
/// `"L1NV"`) for a `SidereonModernNavMessage` code using the standard caller
/// buffer and count-query contract.
///
/// Safety: `out` points to `len` writable bytes (or is NULL when `len` is 0);
/// `out_written` and `out_required` point to disjoint `size_t` values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_modern_nav_message_rinex_token(
    message: u32,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_modern_nav_message_rinex_token";
    clear_outputs!([out_written, out_required; out => len], []);
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let message = c_try!(modern_nav_message_from_c(OP, message));
        let bytes = message.rinex_token().as_bytes();
        c_try!(copy_prefix_to_c(
            OP,
            "out",
            bytes,
            out,
            len,
            out_written,
            out_required
        ));
        SidereonStatus::Ok
    })
}

/// Decode a broadcast BeiDou SatType integer code (`1` = GEO, `2` = IGSO, `3` = MEO).
///
/// Safety: `out_found` and `out_type` must be non-null and disjoint.
#[no_mangle]
pub unsafe extern "C" fn sidereon_beidou_satellite_type_from_code(
    code: u8,
    out_found: *mut bool,
    out_type: *mut u8,
) -> SidereonStatus {
    const OP: &str = "sidereon_beidou_satellite_type_from_code";
    clear_outputs!([out_found, out_type], []);
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        if !out_found.is_null() && !out_type.is_null() {
            let outputs = [
                Some((
                    c_try!(checked_output_range(OP, out_found, 1, "out_found")),
                    "out_found",
                )),
                Some((
                    c_try!(checked_output_range(OP, out_type, 1, "out_type")),
                    "out_type",
                )),
            ];
            c_try!(reject_overlapping_optional_outputs(OP, &outputs));
        }
        let out_found = c_try!(require_out(out_found, OP, "out_found"));
        let out_type = c_try!(require_out(out_type, OP, "out_type"));
        *out_found = false;
        *out_type = 0;
        if let Some(kind) = BeidouSatelliteType::from_code(code) {
            *out_found = true;
            *out_type = kind as u8;
        }
        SidereonStatus::Ok
    })
}

/// Return the ICD reference semi-major axis in metres for a
/// `SidereonBeidouSatelliteType` code.
///
/// Safety: `out_axis_m` must point to a writable `double`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_beidou_satellite_type_reference_axis_m(
    satellite_type: u8,
    out_axis_m: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_beidou_satellite_type_reference_axis_m";
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_axis_m = c_try!(require_out(out_axis_m, OP, "out_axis_m"));
        *out_axis_m = 0.0;
        let kind = c_try!(beidou_satellite_type_from_c(OP, satellite_type));
        *out_axis_m = kind.reference_axis_m();
        SidereonStatus::Ok
    })
}

/// Validate a caller-constructed `SidereonModernBroadcastRecord` against all
/// engine invariants (required fields, message-specific rules, orbit elements,
/// clock polynomial, and optional orbit-rate/health/transmission-time fields).
///
/// Safety: `record` must point to a readable `SidereonModernBroadcastRecord`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_modern_broadcast_record_validate(
    record: *const SidereonModernBroadcastRecord,
) -> SidereonStatus {
    const OP: &str = "sidereon_modern_broadcast_record_validate";
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let record = c_try!(require_ref(record, OP, "record"));
        c_try!(modern_record_from_c_validated(OP, record));
        SidereonStatus::Ok
    })
}

/// Parse a single RINEX 4 BeiDou CNAV-1/2/3 or NavIC L1 ephemeris frame
/// starting with its `> EPH ...` marker (`ModernBroadcastRecord::from_rinex`).
///
/// Safety: `frame` points to `len` readable UTF-8 bytes; `out_record` points
/// to a writable `SidereonModernBroadcastRecord`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_modern_broadcast_record_from_rinex(
    frame: *const u8,
    len: usize,
    out_record: *mut SidereonModernBroadcastRecord,
) -> SidereonStatus {
    const OP: &str = "sidereon_modern_broadcast_record_from_rinex";
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_record = c_try!(require_out(out_record, OP, "out_record"));
        *out_record = empty_modern_broadcast_record();
        let bytes = c_try!(require_slice(frame, len, OP, "frame"));
        let text = match str::from_utf8(bytes) {
            Ok(text) => text,
            Err(_) => {
                set_last_error(format!("{OP}: frame is not valid UTF-8"));
                return SidereonStatus::InvalidToken;
            }
        };
        let record = c_try!(ModernBroadcastRecord::from_rinex(text)
            .map_err(|err| record_rinex_nav_parse_error(OP, err)));
        *out_record = modern_record_to_c(&record);
        SidereonStatus::Ok
    })
}

/// Serialize one `SidereonModernBroadcastRecord` as a single RINEX 4 ephemeris
/// frame (`ModernBroadcastRecord::to_rinex`).
///
/// A `toc`, `toe`, `clock.toc_sow` or `elements.toe_sow` that is not the instant
/// the frame states by `clock_epoch` and the time of week gives
/// `SIDEREON_STATUS_INVALID_ARGUMENT`, because the frame would read back with
/// other instants.
///
/// Safety: `record` points to a readable `SidereonModernBroadcastRecord`;
/// `out` follows the standard caller-buffer and count-query contract.
#[no_mangle]
pub unsafe extern "C" fn sidereon_modern_broadcast_record_to_rinex(
    record: *const SidereonModernBroadcastRecord,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_modern_broadcast_record_to_rinex";
    clear_outputs!([out_written, out_required; out => len], [record]);
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let record = c_try!(require_ref(record, OP, "record"));
        let core_record = c_try!(modern_record_from_c_raw(OP, record));
        let text = c_try!(core_record
            .to_rinex()
            .map_err(|err| record_rinex_nav_write_error(OP, err)));
        c_try!(copy_prefix_to_c(
            OP,
            "out",
            text.as_bytes(),
            out,
            len,
            out_written,
            out_required
        ));
        SidereonStatus::Ok
    })
}

/// Parse all BeiDou CNAV-1/2/3 and NavIC L1 ephemeris records in file order
/// from a RINEX 4 navigation file (`parse_nav_file` + `NavFile::modern_ephemerides`).
/// Release the returned handle with `sidereon_rinex_nav_modern_records_free`.
///
/// Safety: `data` points to `len` readable UTF-8 bytes; `out_records` points
/// to storage for a `SidereonRinexNavModernRecords*`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_parse_rinex_nav_modern_records(
    data: *const u8,
    len: usize,
    out_records: *mut *mut SidereonRinexNavModernRecords,
) -> SidereonStatus {
    const OP: &str = "sidereon_parse_rinex_nav_modern_records";
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_records = c_try!(require_out(out_records, OP, "out_records"));
        *out_records = ptr::null_mut();
        let bytes = c_try!(require_slice(data, len, OP, "data"));
        let text = match str::from_utf8(bytes) {
            Ok(text) => text,
            Err(_) => {
                set_last_error(format!("{OP}: data is not valid UTF-8"));
                return SidereonStatus::InvalidToken;
            }
        };
        let file =
            c_try!(parse_nav_file(text).map_err(|err| record_rinex_nav_parse_error(OP, err)));
        let records: Vec<ModernBroadcastRecord> = c_try!(file
            .modern_ephemerides()
            .collect::<Result<Vec<_>, _>>()
            .map_err(|err| record_rinex_nav_parse_error(OP, err)));
        write_boxed_handle(out_records, SidereonRinexNavModernRecords { records });
        SidereonStatus::Ok
    })
}

/// Release a modern NAV record-list handle returned by
/// `sidereon_parse_rinex_nav_modern_records`. Passing NULL is a no-op.
///
/// Safety: `records` must be NULL or a live handle not already freed.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rinex_nav_modern_records_free(
    records: *mut SidereonRinexNavModernRecords,
) {
    ffi_boundary("sidereon_rinex_nav_modern_records_free", (), || {
        free_boxed(records);
    });
}

/// Write the number of modern records held in a `SidereonRinexNavModernRecords` handle.
///
/// Safety: `records` must be a live handle; `out_count` points to a `size_t`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rinex_nav_modern_records_count(
    records: *const SidereonRinexNavModernRecords,
    out_count: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_rinex_nav_modern_records_count";
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_count = c_try!(require_out(out_count, OP, "out_count"));
        *out_count = 0;
        let records = c_try!(require_ref(records, OP, "records"));
        *out_count = records.records.len();
        SidereonStatus::Ok
    })
}

/// Copy one modern NAV record by zero-based file-order index.
///
/// Safety: `records` must be a live handle; `out_record` points to a writable
/// `SidereonModernBroadcastRecord`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rinex_nav_modern_records_item(
    records: *const SidereonRinexNavModernRecords,
    index: usize,
    out_record: *mut SidereonModernBroadcastRecord,
) -> SidereonStatus {
    const OP: &str = "sidereon_rinex_nav_modern_records_item";
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_record = c_try!(require_out(out_record, OP, "out_record"));
        *out_record = empty_modern_broadcast_record();
        let records = c_try!(require_ref(records, OP, "records"));
        let Some(record) = records.records.get(index) else {
            return extra_invalid_arg(OP, format!("index {index} out of range"));
        };
        *out_record = modern_record_to_c(record);
        SidereonStatus::Ok
    })
}

/// Encode caller-supplied BeiDou CNAV and NavIC L1 records as a complete
/// RINEX 4.02 navigation file (`NavEntry::from_modern_ephemeris` + `encode_nav_file`).
///
/// Safety: `records` points to `record_count` readable records (or is NULL when
/// `record_count` is 0); `out` follows the standard caller-buffer and count-query
/// contract.
#[no_mangle]
pub unsafe extern "C" fn sidereon_encode_rinex_nav_v4_modern(
    records: *const SidereonModernBroadcastRecord,
    record_count: usize,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_encode_rinex_nav_v4_modern";
    clear_outputs!([out_written, out_required; out => len], [records => record_count]);
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let records = c_try!(require_slice(records, record_count, OP, "records"));
        let mut file = NavFile::new(NavHeader::new(NavVersion::new(4, 2)));
        file.entries.reserve(record_count);
        for record in records {
            let core_record = c_try!(modern_record_from_c_raw(OP, record));
            let entry = c_try!(NavEntry::from_modern_ephemeris(&core_record)
                .map_err(|err| record_rinex_nav_write_error(OP, err)));
            file.entries.push(entry);
        }
        let text =
            c_try!(encode_nav_file(&file).map_err(|err| record_rinex_nav_write_error(OP, err)));
        c_try!(copy_prefix_to_c(
            OP,
            "out",
            text.as_bytes(),
            out,
            len,
            out_written,
            out_required
        ));
        SidereonStatus::Ok
    })
}

/// Return the BeiDou code delay in seconds to subtract from this record's clock
/// (`ModernBroadcastRecord::beidou_code_delay_s`). Reports a typed
/// `missing_broadcast_group_delay` engine error under `SidereonEngineErrorFamily::RinexNav`
/// when the record lacks a delay for `signal`.
///
/// Safety: `record` must point to a readable `SidereonModernBroadcastRecord`;
/// `out_delay_s` must point to a writable `double`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_modern_broadcast_record_beidou_code_delay_s(
    record: *const SidereonModernBroadcastRecord,
    signal: u32,
    out_delay_s: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_modern_broadcast_record_beidou_code_delay_s";
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_delay_s = c_try!(require_out(out_delay_s, OP, "out_delay_s"));
        *out_delay_s = 0.0;
        let record = c_try!(require_ref(record, OP, "record"));
        let signal = c_try!(crate::broadcast::beidou_signal(OP, signal));
        let core_record = c_try!(modern_record_from_c_raw(OP, record));
        *out_delay_s = c_try!(core_record
            .beidou_code_delay_s(signal)
            .map_err(|err| record_rinex_nav_core_error(OP, err)));
        SidereonStatus::Ok
    })
}

/// Return the ionosphere-free BeiDou code delay in seconds referenced to this
/// record's clock (`ModernBroadcastRecord::beidou_ionosphere_free_delay_s`).
///
/// Safety: `record` must point to a readable `SidereonModernBroadcastRecord`;
/// `out_delay_s` must point to a writable `double`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_modern_broadcast_record_beidou_ionosphere_free_delay_s(
    record: *const SidereonModernBroadcastRecord,
    first: u32,
    second: u32,
    out_delay_s: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_modern_broadcast_record_beidou_ionosphere_free_delay_s";
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_delay_s = c_try!(require_out(out_delay_s, OP, "out_delay_s"));
        *out_delay_s = 0.0;
        let record = c_try!(require_ref(record, OP, "record"));
        let first = c_try!(crate::broadcast::beidou_signal(OP, first));
        let second = c_try!(crate::broadcast::beidou_signal(OP, second));
        let core_record = c_try!(modern_record_from_c_raw(OP, record));
        *out_delay_s = c_try!(core_record
            .beidou_ionosphere_free_delay_s(first, second)
            .map_err(|err| record_rinex_nav_core_error(OP, err)));
        SidereonStatus::Ok
    })
}

/// Return the NavIC L1 pilot (`data == false`) or data (`data == true`) clock
/// correction in seconds (`ModernBroadcastRecord::navic_l1_code_delay_s`).
///
/// Safety: `record` must point to a readable `SidereonModernBroadcastRecord`;
/// `out_delay_s` must point to a writable `double`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_modern_broadcast_record_navic_l1_code_delay_s(
    record: *const SidereonModernBroadcastRecord,
    data: bool,
    out_delay_s: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_modern_broadcast_record_navic_l1_code_delay_s";
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_delay_s = c_try!(require_out(out_delay_s, OP, "out_delay_s"));
        *out_delay_s = 0.0;
        let record = c_try!(require_ref(record, OP, "record"));
        let core_record = c_try!(modern_record_from_c_raw(OP, record));
        *out_delay_s = c_try!(core_record
            .navic_l1_code_delay_s(data)
            .map_err(|err| record_rinex_nav_core_error(OP, err)));
        SidereonStatus::Ok
    })
}

/// Return the NavIC L5 clock correction in seconds with frequency conversion
/// from the reference signal (`ModernBroadcastRecord::navic_l5_code_delay_s`).
///
/// Safety: `record` must point to a readable `SidereonModernBroadcastRecord`;
/// `out_delay_s` must point to a writable `double`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_modern_broadcast_record_navic_l5_code_delay_s(
    record: *const SidereonModernBroadcastRecord,
    out_delay_s: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_modern_broadcast_record_navic_l5_code_delay_s";
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_delay_s = c_try!(require_out(out_delay_s, OP, "out_delay_s"));
        *out_delay_s = 0.0;
        let record = c_try!(require_ref(record, OP, "record"));
        let core_record = c_try!(modern_record_from_c_raw(OP, record));
        *out_delay_s = c_try!(core_record
            .navic_l5_code_delay_s()
            .map_err(|err| record_rinex_nav_core_error(OP, err)));
        SidereonStatus::Ok
    })
}

/// Query the message's ephemeris issue (IODE or IODEC) when carried and present
/// (`ModernBroadcastRecord::issue`).
///
/// Safety: `record` must be readable; `out_present` and `out_issue` must be
/// non-null and disjoint.
#[no_mangle]
pub unsafe extern "C" fn sidereon_modern_broadcast_record_issue(
    record: *const SidereonModernBroadcastRecord,
    out_present: *mut bool,
    out_issue: *mut u8,
) -> SidereonStatus {
    const OP: &str = "sidereon_modern_broadcast_record_issue";
    clear_outputs!([out_present, out_issue], [record]);
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        if !out_present.is_null() && !out_issue.is_null() {
            let outputs = [
                Some((
                    c_try!(checked_output_range(OP, out_present, 1, "out_present")),
                    "out_present",
                )),
                Some((
                    c_try!(checked_output_range(OP, out_issue, 1, "out_issue")),
                    "out_issue",
                )),
            ];
            c_try!(reject_overlapping_optional_outputs(OP, &outputs));
        }
        let out_present = c_try!(require_out(out_present, OP, "out_present"));
        let out_issue = c_try!(require_out(out_issue, OP, "out_issue"));
        *out_present = false;
        *out_issue = 0;
        let record = c_try!(require_ref(record, OP, "record"));
        let core_record = c_try!(modern_record_from_c_raw(OP, record));
        if let Some(issue) = core_record.issue() {
            *out_present = true;
            *out_issue = issue;
        }
        SidereonStatus::Ok
    })
}

/// Query the ephemeris age validity limit in seconds measured from toe
/// (`ModernBroadcastRecord::validity_limit_s`).
///
/// Safety: `record` must be readable; `out_present` and `out_limit_s` must be
/// non-null and disjoint.
#[no_mangle]
pub unsafe extern "C" fn sidereon_modern_broadcast_record_validity_limit_s(
    record: *const SidereonModernBroadcastRecord,
    out_present: *mut bool,
    out_limit_s: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_modern_broadcast_record_validity_limit_s";
    clear_outputs!([out_present, out_limit_s], [record]);
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        if !out_present.is_null() && !out_limit_s.is_null() {
            let outputs = [
                Some((
                    c_try!(checked_output_range(OP, out_present, 1, "out_present")),
                    "out_present",
                )),
                Some((
                    c_try!(checked_output_range(OP, out_limit_s, 1, "out_limit_s")),
                    "out_limit_s",
                )),
            ];
            c_try!(reject_overlapping_optional_outputs(OP, &outputs));
        }
        let out_present = c_try!(require_out(out_present, OP, "out_present"));
        let out_limit_s = c_try!(require_out(out_limit_s, OP, "out_limit_s"));
        *out_present = false;
        *out_limit_s = 0.0;
        let record = c_try!(require_ref(record, OP, "record"));
        let core_record = c_try!(modern_record_from_c_raw(OP, record));
        if let Some(limit) = core_record.validity_limit_s() {
            *out_present = true;
            *out_limit_s = limit;
        }
        SidereonStatus::Ok
    })
}

/// Query whether a modern broadcast record can be selected for positioning
/// (`ModernBroadcastRecord::is_usable`).
///
/// Safety: `record` must be readable; `out_usable` must point to a writable `bool`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_modern_broadcast_record_is_usable(
    record: *const SidereonModernBroadcastRecord,
    out_usable: *mut bool,
) -> SidereonStatus {
    const OP: &str = "sidereon_modern_broadcast_record_is_usable";
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_usable = c_try!(require_out(out_usable, OP, "out_usable"));
        *out_usable = false;
        let record = c_try!(require_ref(record, OP, "record"));
        let core_record = c_try!(modern_record_from_c_raw(OP, record));
        *out_usable = core_record.is_usable();
        SidereonStatus::Ok
    })
}

/// Query the semi-major axis difference from the ICD reference in metres
/// (`ModernBroadcastRecord::delta_a_m`).
///
/// Safety: `record` must be readable; `out_present` and `out_delta_a_m` must
/// be non-null and disjoint.
#[no_mangle]
pub unsafe extern "C" fn sidereon_modern_broadcast_record_delta_a_m(
    record: *const SidereonModernBroadcastRecord,
    out_present: *mut bool,
    out_delta_a_m: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_modern_broadcast_record_delta_a_m";
    clear_outputs!([out_present, out_delta_a_m], [record]);
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        if !out_present.is_null() && !out_delta_a_m.is_null() {
            let outputs = [
                Some((
                    c_try!(checked_output_range(OP, out_present, 1, "out_present")),
                    "out_present",
                )),
                Some((
                    c_try!(checked_output_range(OP, out_delta_a_m, 1, "out_delta_a_m")),
                    "out_delta_a_m",
                )),
            ];
            c_try!(reject_overlapping_optional_outputs(OP, &outputs));
        }
        let out_present = c_try!(require_out(out_present, OP, "out_present"));
        let out_delta_a_m = c_try!(require_out(out_delta_a_m, OP, "out_delta_a_m"));
        *out_present = false;
        *out_delta_a_m = 0.0;
        let record = c_try!(require_ref(record, OP, "record"));
        let core_record = c_try!(modern_record_from_c_raw(OP, record));
        if let Some(delta_a) = core_record.delta_a_m() {
            *out_present = true;
            *out_delta_a_m = delta_a;
        }
        SidereonStatus::Ok
    })
}

/// Query the transmission time in seconds of week, omitting the unknown sentinel
/// (`ModernBroadcastRecord::transmission_time_sow`).
///
/// Safety: `record` must be readable; `out_present` and `out_sow` must be
/// non-null and disjoint.
#[no_mangle]
pub unsafe extern "C" fn sidereon_modern_broadcast_record_transmission_time_sow(
    record: *const SidereonModernBroadcastRecord,
    out_present: *mut bool,
    out_sow: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_modern_broadcast_record_transmission_time_sow";
    clear_outputs!([out_present, out_sow], [record]);
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        if !out_present.is_null() && !out_sow.is_null() {
            let outputs = [
                Some((
                    c_try!(checked_output_range(OP, out_present, 1, "out_present")),
                    "out_present",
                )),
                Some((
                    c_try!(checked_output_range(OP, out_sow, 1, "out_sow")),
                    "out_sow",
                )),
            ];
            c_try!(reject_overlapping_optional_outputs(OP, &outputs));
        }
        let out_present = c_try!(require_out(out_present, OP, "out_present"));
        let out_sow = c_try!(require_out(out_sow, OP, "out_sow"));
        *out_present = false;
        *out_sow = 0.0;
        let record = c_try!(require_ref(record, OP, "record"));
        let core_record = c_try!(modern_record_from_c_raw(OP, record));
        if let Some(sow) = core_record.transmission_time_sow() {
            *out_present = true;
            *out_sow = sow;
        }
        SidereonStatus::Ok
    })
}

/// Evaluate the Earth-fixed orbit, code-independent clock, and velocity in
/// metres per second at offsets from the record's toe and toc in seconds
/// (`ModernBroadcastRecord::evaluate`).
///
/// Safety: `record` must be readable; `out` must point to a writable
/// `SidereonModernBroadcastEvaluation`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_modern_broadcast_record_evaluate(
    record: *const SidereonModernBroadcastRecord,
    toe_offset_s: f64,
    toc_offset_s: f64,
    out: *mut SidereonModernBroadcastEvaluation,
) -> SidereonStatus {
    const OP: &str = "sidereon_modern_broadcast_record_evaluate";
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        *out = empty_modern_broadcast_evaluation();
        let record = c_try!(require_ref(record, OP, "record"));
        let core_record = c_try!(modern_record_from_c_validated(OP, record));
        let (state, velocity_m_s) = c_try!(core_record
            .evaluate(toe_offset_s, toc_offset_s)
            .map_err(|err| record_rinex_nav_core_error(OP, err)));
        *out = SidereonModernBroadcastEvaluation {
            state: SidereonSatelliteState::from_core(&state),
            velocity_m_s,
        };
        SidereonStatus::Ok
    })
}

/// Checked legacy BeiDou D1/D2 code correction in metres
/// (`BroadcastGroupDelays::try_beidou_code_delay_m`). Returns a typed
/// `missing_broadcast_group_delay` engine error under
/// `SidereonEngineErrorFamily::RinexNav` for a code specific to a modern
/// message or an absent legacy TGD for B1I or B2I.
///
/// Safety: `delays` must point to a readable `SidereonBroadcastGroupDelays`;
/// `out_delay_m` must point to a writable `double`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_group_delays_try_beidou_code_delay_m(
    delays: *const SidereonBroadcastGroupDelays,
    signal: u32,
    out_delay_m: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_broadcast_group_delays_try_beidou_code_delay_m";
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_delay_m = c_try!(require_out(out_delay_m, OP, "out_delay_m"));
        *out_delay_m = 0.0;
        let delays = crate::broadcast::broadcast_group_delays_from_c(c_try!(require_ref(
            delays, OP, "delays"
        )));
        let signal = c_try!(crate::broadcast::beidou_signal(OP, signal));
        *out_delay_m = c_try!(delays
            .try_beidou_code_delay_m(signal)
            .map_err(|err| record_rinex_nav_core_error(OP, err)));
        SidereonStatus::Ok
    })
}

/// Construct a `SidereonBroadcastEphemeris` store from caller-supplied BeiDou
/// CNAV and NavIC L1 records (`BroadcastStore::new(Vec::new())` +
/// `BroadcastStore::extend_modern_records`). Release the returned handle with
/// `sidereon_broadcast_ephemeris_free`.
///
/// Safety: `records` points to `record_count` readable records (or is NULL when
/// `record_count` is 0); `out_broadcast` points to storage for a
/// `SidereonBroadcastEphemeris*`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_ephemeris_from_modern_records(
    records: *const SidereonModernBroadcastRecord,
    record_count: usize,
    out_broadcast: *mut *mut SidereonBroadcastEphemeris,
) -> SidereonStatus {
    const OP: &str = "sidereon_broadcast_ephemeris_from_modern_records";
    clear_outputs!([out_broadcast], [records => record_count]);
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_broadcast = c_try!(require_out(out_broadcast, OP, "out_broadcast"));
        *out_broadcast = ptr::null_mut();
        let records = c_try!(require_slice(records, record_count, OP, "records"));
        let mut core_records = Vec::with_capacity(record_count);
        for record in records {
            core_records.push(c_try!(modern_record_from_c_raw(OP, record)));
        }
        let mut inner =
            c_try!(BroadcastEphemeris::new(Vec::new())
                .map_err(|err| record_rinex_nav_core_error(OP, err)));
        c_try!(inner
            .extend_modern_records(core_records.iter().cloned())
            .map_err(|err| record_rinex_nav_core_error(OP, err)));
        write_boxed_handle(
            out_broadcast,
            SidereonBroadcastEphemeris {
                inner: Arc::new(inner),
                leap_seconds: None,
            },
        );
        SidereonStatus::Ok
    })
}

/// Write the number of BeiDou CNAV and NavIC L1 records held by a broadcast
/// ephemeris store (`BroadcastStore::modern_records().len()`).
///
/// Safety: `broadcast` must be a live handle; `out_count` points to a `size_t`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_ephemeris_modern_record_count(
    broadcast: *const SidereonBroadcastEphemeris,
    out_count: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_broadcast_ephemeris_modern_record_count";
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_count = c_try!(require_out(out_count, OP, "out_count"));
        *out_count = 0;
        let broadcast = c_try!(require_ref(broadcast, OP, "broadcast"));
        *out_count = broadcast.inner.modern_records().len();
        SidereonStatus::Ok
    })
}

/// Copy the BeiDou CNAV and NavIC L1 records held by a broadcast ephemeris
/// store (`BroadcastStore::modern_records`) using the standard caller-buffer
/// and count-query contract.
///
/// Safety: `broadcast` must be a live handle; `out` points to `len` writable
/// `SidereonModernBroadcastRecord` values (or is NULL when `len` is 0);
/// `out_written` and `out_required` point to disjoint `size_t` values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_ephemeris_modern_records(
    broadcast: *const SidereonBroadcastEphemeris,
    out: *mut SidereonModernBroadcastRecord,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_broadcast_ephemeris_modern_records";
    clear_outputs!([out_written, out_required; out => len], [broadcast]);
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let broadcast = c_try!(require_ref(broadcast, OP, "broadcast"));
        let values: Vec<_> = broadcast
            .inner
            .modern_records()
            .iter()
            .map(modern_record_to_c)
            .collect();
        c_try!(copy_prefix_to_c(
            OP,
            "out",
            &values,
            out,
            len,
            out_written,
            out_required
        ));
        SidereonStatus::Ok
    })
}

/// Append validated BeiDou CNAV or NavIC L1 records to a broadcast ephemeris
/// store (`BroadcastStore::extend_modern_records`). Validates every record
/// before modifying the store. Existing handles sharing the underlying store
/// keep their prior contents.
///
/// Safety: `broadcast` must be a live handle; `records` points to `record_count`
/// readable records (or is NULL when `record_count` is 0).
#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_ephemeris_extend_modern_records(
    broadcast: *mut SidereonBroadcastEphemeris,
    records: *const SidereonModernBroadcastRecord,
    record_count: usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_broadcast_ephemeris_extend_modern_records";
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let broadcast = c_try!(require_mut(broadcast, OP, "broadcast"));
        let records = c_try!(require_slice(records, record_count, OP, "records"));
        let mut core_records = Vec::with_capacity(record_count);
        for record in records {
            core_records.push(c_try!(modern_record_from_c_raw(OP, record)));
        }
        c_try!(Arc::make_mut(&mut broadcast.inner)
            .extend_modern_records(core_records)
            .map_err(|err| record_rinex_nav_core_error(OP, err)));
        SidereonStatus::Ok
    })
}

/// Select the active BeiDou CNAV or NavIC L1 record at a GPST J2000 epoch
/// (`BroadcastStore::select_modern_record_at`), honoring the store's message
/// preference and configured first BeiDou SPP signal.
///
/// Safety: `broadcast` must be a live handle; `sat_id` must be a NUL-terminated
/// satellite token; `out_record` and `out_present` must be non-null and disjoint.
#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_ephemeris_select_modern_record_at(
    broadcast: *const SidereonBroadcastEphemeris,
    sat_id: *const c_char,
    epoch_j2000_s: f64,
    out_record: *mut SidereonModernBroadcastRecord,
    out_present: *mut bool,
) -> SidereonStatus {
    const OP: &str = "sidereon_broadcast_ephemeris_select_modern_record_at";
    clear_outputs!(
        [out_record, out_present],
        [broadcast],
        [crate::text_ranges(
            crate::MAX_SATELLITE_TOKEN_BYTES,
            [sat_id]
        )]
    );
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        if !out_record.is_null() && !out_present.is_null() {
            let outputs = [
                Some((
                    c_try!(checked_output_range(OP, out_record, 1, "out_record")),
                    "out_record",
                )),
                Some((
                    c_try!(checked_output_range(OP, out_present, 1, "out_present")),
                    "out_present",
                )),
            ];
            c_try!(reject_overlapping_optional_outputs(OP, &outputs));
        }
        let out_record = c_try!(require_out(out_record, OP, "out_record"));
        let out_present = c_try!(require_out(out_present, OP, "out_present"));
        *out_record = empty_modern_broadcast_record();
        *out_present = false;
        let broadcast = c_try!(require_ref(broadcast, OP, "broadcast"));
        let sat = c_try!(parse_satellite_token(OP, sat_id));
        if let Some(record) = broadcast.inner.select_modern_record_at(sat, epoch_j2000_s) {
            *out_record = modern_record_to_c(record);
            *out_present = true;
        }
        SidereonStatus::Ok
    })
}

/// Select the usable modern ephemeris of a specific message and issue nearest
/// to a GPST J2000 epoch (`BroadcastStore::select_modern_by_issue_at`).
///
/// Safety: `broadcast` must be a live handle; `sat_id` must be a NUL-terminated
/// satellite token; `out_record` and `out_present` must be non-null and disjoint.
#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_ephemeris_select_modern_by_issue_at(
    broadcast: *const SidereonBroadcastEphemeris,
    sat_id: *const c_char,
    message: u32,
    issue: u8,
    epoch_j2000_s: f64,
    out_record: *mut SidereonModernBroadcastRecord,
    out_present: *mut bool,
) -> SidereonStatus {
    const OP: &str = "sidereon_broadcast_ephemeris_select_modern_by_issue_at";
    clear_outputs!(
        [out_record, out_present],
        [broadcast],
        [crate::text_ranges(
            crate::MAX_SATELLITE_TOKEN_BYTES,
            [sat_id]
        )]
    );
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        if !out_record.is_null() && !out_present.is_null() {
            let outputs = [
                Some((
                    c_try!(checked_output_range(OP, out_record, 1, "out_record")),
                    "out_record",
                )),
                Some((
                    c_try!(checked_output_range(OP, out_present, 1, "out_present")),
                    "out_present",
                )),
            ];
            c_try!(reject_overlapping_optional_outputs(OP, &outputs));
        }
        let out_record = c_try!(require_out(out_record, OP, "out_record"));
        let out_present = c_try!(require_out(out_present, OP, "out_present"));
        *out_record = empty_modern_broadcast_record();
        *out_present = false;
        let broadcast = c_try!(require_ref(broadcast, OP, "broadcast"));
        let sat = c_try!(parse_satellite_token(OP, sat_id));
        let message = c_try!(modern_nav_message_from_c(OP, message));
        if let Some(record) =
            broadcast
                .inner
                .select_modern_by_issue_at(sat, message, issue, epoch_j2000_s)
        {
            *out_record = modern_record_to_c(record);
            *out_present = true;
        }
        SidereonStatus::Ok
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine_error::{snapshot_engine_error_for_test, SidereonEngineErrorFamily};
    use sidereon_core::rinex::nav::BeidouSppSignal;
    use std::ffi::CString;

    const BEIDOU_RNX: &str = include_str!("../tests/fixtures/rinex_nav_modern/beidou.rnx");
    const NAVIC_RNX: &str = include_str!("../tests/fixtures/rinex_nav_modern/navic.rnx");
    const STATION_RNX: &str = include_str!("../tests/fixtures/rinex_nav_modern/station.rnx");

    fn assert_opt_f64_bits(has: u8, val: f64, expected: Option<f64>) {
        assert_eq!(has, u8::from(expected.is_some()));
        if let Some(exp) = expected {
            assert_eq!(val.to_bits(), exp.to_bits());
        } else {
            assert_eq!(val.to_bits(), 0.0_f64.to_bits());
        }
    }

    fn assert_modern_record_matches_core(
        c: &SidereonModernBroadcastRecord,
        core: &ModernBroadcastRecord,
    ) {
        let sat = fixed_c_token_to_string("test", "satellite_id", &c.satellite_id.bytes).unwrap();
        assert_eq!(sat, core.satellite_id.to_string());
        assert_eq!(c.message, modern_nav_message_to_c(core.message));
        assert_eq!(c.clock_epoch.year, core.clock_epoch.year);
        assert_eq!(c.clock_epoch.month, core.clock_epoch.month);
        assert_eq!(c.clock_epoch.day, core.clock_epoch.day);
        assert_eq!(c.clock_epoch.hour, core.clock_epoch.hour);
        assert_eq!(c.clock_epoch.minute, core.clock_epoch.minute);
        assert_eq!(
            c.clock_epoch.second.to_bits(),
            core.clock_epoch.second.to_bits()
        );
        assert_eq!(c.toc.system, time_scale_to_c_code(core.toc.system));
        assert_eq!(c.toc.week, core.toc.week);
        assert_eq!(c.toc.tow_s.to_bits(), core.toc.tow_s.to_bits());
        assert_eq!(c.toe.system, time_scale_to_c_code(core.toe.system));
        assert_eq!(c.toe.week, core.toe.week);
        assert_eq!(c.toe.tow_s.to_bits(), core.toe.tow_s.to_bits());
        assert_eq!(c.elements.sqrt_a.to_bits(), core.elements.sqrt_a.to_bits());
        assert_eq!(c.elements.e.to_bits(), core.elements.e.to_bits());
        assert_eq!(c.elements.m0.to_bits(), core.elements.m0.to_bits());
        assert_eq!(
            c.elements.delta_n.to_bits(),
            core.elements.delta_n.to_bits()
        );
        assert_eq!(c.elements.omega0.to_bits(), core.elements.omega0.to_bits());
        assert_eq!(c.elements.i0.to_bits(), core.elements.i0.to_bits());
        assert_eq!(c.elements.omega.to_bits(), core.elements.omega.to_bits());
        assert_eq!(
            c.elements.omega_dot.to_bits(),
            core.elements.omega_dot.to_bits()
        );
        assert_eq!(c.elements.idot.to_bits(), core.elements.idot.to_bits());
        assert_eq!(c.elements.cuc.to_bits(), core.elements.cuc.to_bits());
        assert_eq!(c.elements.cus.to_bits(), core.elements.cus.to_bits());
        assert_eq!(c.elements.crc.to_bits(), core.elements.crc.to_bits());
        assert_eq!(c.elements.crs.to_bits(), core.elements.crs.to_bits());
        assert_eq!(c.elements.cic.to_bits(), core.elements.cic.to_bits());
        assert_eq!(c.elements.cis.to_bits(), core.elements.cis.to_bits());
        assert_eq!(
            c.elements.toe_sow.to_bits(),
            core.elements.toe_sow.to_bits()
        );
        assert_eq!(c.clock.af0.to_bits(), core.clock.af0.to_bits());
        assert_eq!(c.clock.af1.to_bits(), core.clock.af1.to_bits());
        assert_eq!(c.clock.af2.to_bits(), core.clock.af2.to_bits());
        assert_eq!(c.clock.toc_sow.to_bits(), core.clock.toc_sow.to_bits());
        assert_opt_f64_bits(c.has_adot_m_s, c.adot_m_s, core.adot_m_s);
        assert_opt_f64_bits(
            c.has_delta_n_dot_rad_s2,
            c.delta_n_dot_rad_s2,
            core.delta_n_dot_rad_s2,
        );
        assert_eq!(c.has_health, u8::from(core.health.is_some()));
        assert_eq!(c.health, core.health.unwrap_or(0));
        assert_opt_f64_bits(
            c.has_stated_transmission_time_sow,
            c.stated_transmission_time_sow,
            core.stated_transmission_time_sow,
        );
        match core.parameters {
            ModernNavParameters::Beidou(f) => {
                assert_eq!(
                    c.parameters_kind,
                    SidereonModernNavParametersKind::Beidou as u32
                );
                assert!(!navic_l1_fields_has_any_flag(&c.navic));
                assert_eq!(
                    c.beidou.has_satellite_type,
                    u8::from(f.satellite_type.is_some())
                );
                assert_eq!(
                    c.beidou.satellite_type,
                    f.satellite_type.map(|k| k as u8).unwrap_or(0)
                );
                assert_opt_f64_bits(c.beidou.has_top_sow, c.beidou.top_sow, f.top_sow);
                for i in 0..4 {
                    assert_eq!(c.beidou.has_sisai[i], u8::from(f.sisai[i].is_some()));
                    assert_eq!(c.beidou.sisai[i], f.sisai[i].unwrap_or(0));
                }
                assert_eq!(c.beidou.has_sismai, u8::from(f.sismai.is_some()));
                assert_eq!(c.beidou.sismai, f.sismai.unwrap_or(0));
                assert_eq!(c.beidou.has_integrity, u8::from(f.integrity.is_some()));
                assert_eq!(c.beidou.integrity, f.integrity.unwrap_or(0));
                assert_opt_f64_bits(c.beidou.has_isc_b1cd_s, c.beidou.isc_b1cd_s, f.isc_b1cd_s);
                assert_opt_f64_bits(c.beidou.has_isc_b2ad_s, c.beidou.isc_b2ad_s, f.isc_b2ad_s);
                assert_opt_f64_bits(c.beidou.has_tgd_b1cp_s, c.beidou.tgd_b1cp_s, f.tgd_b1cp_s);
                assert_opt_f64_bits(c.beidou.has_tgd_b2ap_s, c.beidou.tgd_b2ap_s, f.tgd_b2ap_s);
                assert_opt_f64_bits(c.beidou.has_tgd_b2bi_s, c.beidou.tgd_b2bi_s, f.tgd_b2bi_s);
                assert_eq!(c.beidou.has_iode, u8::from(f.iode.is_some()));
                assert_eq!(c.beidou.iode, f.iode.unwrap_or(0));
                assert_eq!(c.beidou.has_iodc, u8::from(f.iodc.is_some()));
                assert_eq!(c.beidou.iodc, f.iodc.unwrap_or(0));
            }
            ModernNavParameters::Navic(f) => {
                assert_eq!(
                    c.parameters_kind,
                    SidereonModernNavParametersKind::Navic as u32
                );
                assert!(!beidou_cnav_fields_has_any_flag(&c.beidou));
                assert_eq!(c.navic.has_iodec, u8::from(f.iodec.is_some()));
                assert_eq!(c.navic.iodec, f.iodec.unwrap_or(0));
                assert_eq!(c.navic.has_urai, u8::from(f.urai.is_some()));
                assert_eq!(c.navic.urai, f.urai.unwrap_or(0));
                assert_eq!(c.navic.has_rsf, u8::from(f.rsf.is_some()));
                assert_eq!(c.navic.rsf, f.rsf.unwrap_or(0));
                assert_opt_f64_bits(
                    c.navic.has_tgd_l1p_l5_s,
                    c.navic.tgd_l1p_l5_s,
                    f.tgd_l1p_l5_s,
                );
                assert_opt_f64_bits(c.navic.has_tgd_s_l5_s, c.navic.tgd_s_l5_s, f.tgd_s_l5_s);
                assert_opt_f64_bits(c.navic.has_isc_s_l1p_s, c.navic.isc_s_l1p_s, f.isc_s_l1p_s);
                assert_opt_f64_bits(
                    c.navic.has_isc_l1d_l1p_s,
                    c.navic.isc_l1d_l1p_s,
                    f.isc_l1d_l1p_s,
                );
                assert_opt_f64_bits(c.navic.has_isc_l1p_s_s, c.navic.isc_l1p_s_s, f.isc_l1p_s_s);
                assert_opt_f64_bits(c.navic.has_isc_l1d_s_s, c.navic.isc_l1d_s_s, f.isc_l1d_s_s);
            }
            _ => panic!("unexpected parameters variant"),
        }
    }

    #[test]
    fn modern_nav_enums_and_helpers_match_engine() {
        let cases = [
            (
                SidereonGnssSystem::BeiDou as u32,
                "CNV1",
                Some(SidereonModernNavMessage::BeidouCnav1 as u32),
            ),
            (
                SidereonGnssSystem::BeiDou as u32,
                "CNV2",
                Some(SidereonModernNavMessage::BeidouCnav2 as u32),
            ),
            (
                SidereonGnssSystem::BeiDou as u32,
                "CNV3",
                Some(SidereonModernNavMessage::BeidouCnav3 as u32),
            ),
            (
                SidereonGnssSystem::Navic as u32,
                "L1NV",
                Some(SidereonModernNavMessage::NavicL1 as u32),
            ),
            (SidereonGnssSystem::Gps as u32, "CNV1", None),
            (SidereonGnssSystem::BeiDou as u32, "L1NV", None),
            (SidereonGnssSystem::Navic as u32, "LNAV", None),
        ];
        unsafe {
            for (sys, tok, expected) in cases {
                let c_tok = CString::new(tok).unwrap();
                let mut found = false;
                let mut msg = 99_u32;
                assert_eq!(
                    sidereon_modern_nav_message_from_rinex(
                        sys,
                        c_tok.as_ptr(),
                        &mut found,
                        &mut msg
                    ),
                    SidereonStatus::Ok
                );
                assert_eq!(found, expected.is_some());
                if let Some(exp) = expected {
                    assert_eq!(msg, exp);
                    let mut buf = [0_u8; 8];
                    let (mut written, mut required) = (0, 0);
                    assert_eq!(
                        sidereon_modern_nav_message_rinex_token(
                            msg,
                            buf.as_mut_ptr(),
                            buf.len(),
                            &mut written,
                            &mut required
                        ),
                        SidereonStatus::Ok
                    );
                    assert_eq!((written, required), (tok.len(), tok.len()));
                    assert_eq!(&buf[..written], tok.as_bytes());
                } else {
                    assert_eq!(msg, 0);
                }
            }

            for (code, expected_axis) in [
                (1_u8, Some(BeidouSatelliteType::Geo.reference_axis_m())),
                (2_u8, Some(BeidouSatelliteType::Igso.reference_axis_m())),
                (3_u8, Some(BeidouSatelliteType::Meo.reference_axis_m())),
                (0_u8, None),
                (4_u8, None),
            ] {
                let mut found = false;
                let mut out_type = 99_u8;
                assert_eq!(
                    sidereon_beidou_satellite_type_from_code(code, &mut found, &mut out_type),
                    SidereonStatus::Ok
                );
                assert_eq!(found, expected_axis.is_some());
                let mut axis = -1.0_f64;
                if let Some(exp) = expected_axis {
                    assert_eq!(out_type, code);
                    assert_eq!(
                        sidereon_beidou_satellite_type_reference_axis_m(out_type, &mut axis),
                        SidereonStatus::Ok
                    );
                    assert_eq!(axis.to_bits(), exp.to_bits());
                } else {
                    assert_eq!(
                        sidereon_beidou_satellite_type_reference_axis_m(code, &mut axis),
                        SidereonStatus::InvalidArgument
                    );
                    assert_eq!(axis.to_bits(), 0.0_f64.to_bits());
                }
            }
        }
    }

    #[test]
    fn parse_write_and_methods_match_engine_bit_for_bit() {
        for text in [BEIDOU_RNX, NAVIC_RNX, STATION_RNX] {
            let core_file = parse_nav_file(text).unwrap();
            let core_records: Vec<ModernBroadcastRecord> = core_file
                .modern_ephemerides()
                .collect::<Result<Vec<_>, _>>()
                .unwrap();
            assert!(!core_records.is_empty());

            unsafe {
                let mut handle: *mut SidereonRinexNavModernRecords = ptr::null_mut();
                assert_eq!(
                    sidereon_parse_rinex_nav_modern_records(text.as_ptr(), text.len(), &mut handle),
                    SidereonStatus::Ok
                );
                let mut count = 0_usize;
                assert_eq!(
                    sidereon_rinex_nav_modern_records_count(handle, &mut count),
                    SidereonStatus::Ok
                );
                assert_eq!(count, core_records.len());

                let mut c_records = Vec::with_capacity(count);
                for (i, core) in core_records.iter().enumerate() {
                    let mut rec = empty_modern_broadcast_record();
                    assert_eq!(
                        sidereon_rinex_nav_modern_records_item(handle, i, &mut rec),
                        SidereonStatus::Ok
                    );
                    assert_modern_record_matches_core(&rec, core);

                    // Validate
                    assert_eq!(
                        sidereon_modern_broadcast_record_validate(&rec),
                        SidereonStatus::Ok
                    );

                    // Frame round-trip via to_rinex + from_rinex
                    let expected_frame = core.to_rinex().unwrap();
                    let (mut written, mut required) = (0, 0);
                    assert_eq!(
                        sidereon_modern_broadcast_record_to_rinex(
                            &rec,
                            ptr::null_mut(),
                            0,
                            &mut written,
                            &mut required
                        ),
                        SidereonStatus::Ok
                    );
                    assert_eq!((written, required), (0, expected_frame.len()));
                    let mut buf = vec![0_u8; required];
                    assert_eq!(
                        sidereon_modern_broadcast_record_to_rinex(
                            &rec,
                            buf.as_mut_ptr(),
                            buf.len(),
                            &mut written,
                            &mut required
                        ),
                        SidereonStatus::Ok
                    );
                    assert_eq!(buf.as_slice(), expected_frame.as_bytes());

                    let mut reparsed = empty_modern_broadcast_record();
                    assert_eq!(
                        sidereon_modern_broadcast_record_from_rinex(
                            buf.as_ptr(),
                            buf.len(),
                            &mut reparsed
                        ),
                        SidereonStatus::Ok
                    );
                    assert_modern_record_matches_core(&reparsed, core);

                    // Metadata & query methods
                    let mut usable = false;
                    assert_eq!(
                        sidereon_modern_broadcast_record_is_usable(&rec, &mut usable),
                        SidereonStatus::Ok
                    );
                    assert_eq!(usable, core.is_usable());

                    let mut has_issue = false;
                    let mut issue = 0_u8;
                    assert_eq!(
                        sidereon_modern_broadcast_record_issue(&rec, &mut has_issue, &mut issue),
                        SidereonStatus::Ok
                    );
                    assert_eq!(has_issue, core.issue().is_some());
                    assert_eq!(issue, core.issue().unwrap_or(0));

                    let mut has_limit = false;
                    let mut limit = 0.0_f64;
                    assert_eq!(
                        sidereon_modern_broadcast_record_validity_limit_s(
                            &rec,
                            &mut has_limit,
                            &mut limit
                        ),
                        SidereonStatus::Ok
                    );
                    assert_opt_f64_bits(u8::from(has_limit), limit, core.validity_limit_s());

                    let mut has_da = false;
                    let mut da = 0.0_f64;
                    assert_eq!(
                        sidereon_modern_broadcast_record_delta_a_m(&rec, &mut has_da, &mut da),
                        SidereonStatus::Ok
                    );
                    assert_opt_f64_bits(u8::from(has_da), da, core.delta_a_m());

                    let mut has_tx = false;
                    let mut tx = 0.0_f64;
                    assert_eq!(
                        sidereon_modern_broadcast_record_transmission_time_sow(
                            &rec,
                            &mut has_tx,
                            &mut tx
                        ),
                        SidereonStatus::Ok
                    );
                    assert_opt_f64_bits(u8::from(has_tx), tx, core.transmission_time_sow());

                    // Orbit + clock + velocity evaluation
                    let mut eval = empty_modern_broadcast_evaluation();
                    let status =
                        sidereon_modern_broadcast_record_evaluate(&rec, 900.0, 900.0, &mut eval);
                    match core.evaluate(900.0, 900.0) {
                        Ok((core_state, core_vel)) => {
                            assert_eq!(status, SidereonStatus::Ok);
                            assert_eq!(
                                eval.state.orbit.x_m.to_bits(),
                                core_state.orbit.x_m.to_bits()
                            );
                            assert_eq!(
                                eval.state.orbit.y_m.to_bits(),
                                core_state.orbit.y_m.to_bits()
                            );
                            assert_eq!(
                                eval.state.orbit.z_m.to_bits(),
                                core_state.orbit.z_m.to_bits()
                            );
                            assert_eq!(
                                eval.state.clock.dt_clock_total_s.to_bits(),
                                core_state.clock.dt_clock_total_s.to_bits()
                            );
                            for (actual, expected) in eval.velocity_m_s.iter().zip(core_vel) {
                                assert_eq!(actual.to_bits(), expected.to_bits());
                            }
                        }
                        Err(_) => {
                            assert_eq!(status, SidereonStatus::InvalidArgument);
                        }
                    }

                    // Code delays across all 9 BeiDou signals and NavIC L1/L5
                    for sig_code in 0..=8_u32 {
                        let sig = crate::broadcast::beidou_signal("test", sig_code).unwrap();
                        let mut delay_s = 0.0_f64;
                        let st = sidereon_modern_broadcast_record_beidou_code_delay_s(
                            &rec,
                            sig_code,
                            &mut delay_s,
                        );
                        match core.beidou_code_delay_s(sig) {
                            Ok(exp) => {
                                assert_eq!(st, SidereonStatus::Ok);
                                assert_eq!(delay_s.to_bits(), exp.to_bits());
                            }
                            Err(_) => {
                                assert_eq!(st, SidereonStatus::InvalidArgument);
                                let (info, payload) = snapshot_engine_error_for_test().unwrap();
                                assert_eq!(info.family, SidereonEngineErrorFamily::RinexNav);
                                let v: serde_json::Value = serde_json::from_str(&payload).unwrap();
                                assert_eq!(v["error"]["kind"], "missing_broadcast_group_delay");
                            }
                        }
                    }

                    // Ionosphere-free delay
                    for (a, b) in [
                        (
                            SidereonBeidouSppSignal::B1cPilot as u32,
                            SidereonBeidouSppSignal::B2aPilot as u32,
                        ),
                        (
                            SidereonBeidouSppSignal::B1cData as u32,
                            SidereonBeidouSppSignal::B3i as u32,
                        ),
                        (
                            SidereonBeidouSppSignal::B2bI as u32,
                            SidereonBeidouSppSignal::B3i as u32,
                        ),
                    ] {
                        let fa = crate::broadcast::beidou_signal("test", a).unwrap();
                        let fb = crate::broadcast::beidou_signal("test", b).unwrap();
                        let mut delay_s = 0.0_f64;
                        let st = sidereon_modern_broadcast_record_beidou_ionosphere_free_delay_s(
                            &rec,
                            a,
                            b,
                            &mut delay_s,
                        );
                        match core.beidou_ionosphere_free_delay_s(fa, fb) {
                            Ok(exp) => {
                                assert_eq!(st, SidereonStatus::Ok);
                                assert_eq!(delay_s.to_bits(), exp.to_bits());
                            }
                            Err(_) => {
                                assert_eq!(st, SidereonStatus::InvalidArgument);
                                let (info, _) = snapshot_engine_error_for_test().unwrap();
                                assert_eq!(info.family, SidereonEngineErrorFamily::RinexNav);
                            }
                        }
                    }

                    for data_flag in [false, true] {
                        let mut delay_s = 0.0_f64;
                        let st = sidereon_modern_broadcast_record_navic_l1_code_delay_s(
                            &rec,
                            data_flag,
                            &mut delay_s,
                        );
                        match core.navic_l1_code_delay_s(data_flag) {
                            Ok(exp) => {
                                assert_eq!(st, SidereonStatus::Ok);
                                assert_eq!(delay_s.to_bits(), exp.to_bits());
                            }
                            Err(_) => {
                                assert_eq!(st, SidereonStatus::InvalidArgument);
                                let (info, payload) = snapshot_engine_error_for_test().unwrap();
                                assert_eq!(info.family, SidereonEngineErrorFamily::RinexNav);
                                let v: serde_json::Value = serde_json::from_str(&payload).unwrap();
                                assert_eq!(v["error"]["kind"], "missing_broadcast_group_delay");
                            }
                        }
                    }

                    let mut l5_delay = 0.0_f64;
                    let l5_st =
                        sidereon_modern_broadcast_record_navic_l5_code_delay_s(&rec, &mut l5_delay);
                    match core.navic_l5_code_delay_s() {
                        Ok(exp) => {
                            assert_eq!(l5_st, SidereonStatus::Ok);
                            assert_eq!(l5_delay.to_bits(), exp.to_bits());
                        }
                        Err(_) => {
                            assert_eq!(l5_st, SidereonStatus::InvalidArgument);
                            let (info, payload) = snapshot_engine_error_for_test().unwrap();
                            assert_eq!(info.family, SidereonEngineErrorFamily::RinexNav);
                            let v: serde_json::Value = serde_json::from_str(&payload).unwrap();
                            assert_eq!(v["error"]["kind"], "missing_broadcast_group_delay");
                        }
                    }

                    c_records.push(rec);
                }

                // Out-of-range item index refused cleanly
                let mut oob = empty_modern_broadcast_record();
                assert_eq!(
                    sidereon_rinex_nav_modern_records_item(handle, count, &mut oob),
                    SidereonStatus::InvalidArgument
                );

                // Full RINEX 4.02 file encode matches NavEntry::from_modern_ephemeris + encode_nav_file
                let mut expected_file = NavFile::new(NavHeader::new(NavVersion::new(4, 2)));
                for core in &core_records {
                    expected_file
                        .entries
                        .push(NavEntry::from_modern_ephemeris(core).unwrap());
                }
                let expected_v4 = encode_nav_file(&expected_file).unwrap();
                let (mut written, mut required) = (0, 0);
                assert_eq!(
                    sidereon_encode_rinex_nav_v4_modern(
                        c_records.as_ptr(),
                        c_records.len(),
                        ptr::null_mut(),
                        0,
                        &mut written,
                        &mut required
                    ),
                    SidereonStatus::Ok
                );
                assert_eq!((written, required), (0, expected_v4.len()));
                let mut v4_buf = vec![0_u8; required];
                assert_eq!(
                    sidereon_encode_rinex_nav_v4_modern(
                        c_records.as_ptr(),
                        c_records.len(),
                        v4_buf.as_mut_ptr(),
                        v4_buf.len(),
                        &mut written,
                        &mut required
                    ),
                    SidereonStatus::Ok
                );
                assert_eq!(v4_buf.as_slice(), expected_v4.as_bytes());

                sidereon_rinex_nav_modern_records_free(handle);
            }
        }
    }

    #[test]
    fn programmatic_build_all_nonzero_fields_roundtrips_without_loss() {
        let mut cnv1 = empty_modern_broadcast_record();
        cnv1.satellite_id = satellite_token("C19".parse().unwrap());
        cnv1.message = SidereonModernNavMessage::BeidouCnav1 as u32;
        cnv1.clock_epoch = SidereonNavEpoch {
            year: 2026,
            month: 1,
            day: 4,
            hour: 1,
            minute: 30,
            second: 15.0,
        };
        cnv1.toc = SidereonGnssWeekTow {
            system: time_scale_to_c_code(TimeScale::Bdt),
            week: 1044,
            tow_s: 5415.0,
        };
        cnv1.toe = SidereonGnssWeekTow {
            system: time_scale_to_c_code(TimeScale::Bdt),
            week: 1044,
            tow_s: 5400.0,
        };
        cnv1.elements = SidereonKeplerianElements {
            sqrt_a: (27_906_100.0_f64 + 123.5).sqrt(),
            e: 0.00123456789,
            m0: 1.234567890123,
            delta_n: 3.123456789012e-9,
            omega0: -0.612253442287,
            i0: 0.987173204389,
            omega: -0.830863836699,
            omega_dot: -6.654562903541e-9,
            idot: -4.319822795102e-10,
            cuc: -9.863637387753e-6,
            cus: 5.790032446384e-6,
            crc: 255.84375,
            crs: -198.71484375,
            cic: -8.381903171539e-9,
            cis: -9.313225746155e-10,
            toe_sow: 5400.0,
        };
        cnv1.clock = SidereonClockPolynomial {
            af0: -9.595870506018e-4,
            af1: -3.493205724681e-12,
            af2: 1.25e-18,
            toc_sow: 5415.0,
        };
        cnv1.has_adot_m_s = 1;
        cnv1.adot_m_s = -1.262426376343e-2;
        cnv1.has_delta_n_dot_rad_s2 = 1;
        cnv1.delta_n_dot_rad_s2 = 1.169089922176e-13;
        cnv1.has_health = 1;
        cnv1.health = 0;
        cnv1.has_stated_transmission_time_sow = 1;
        cnv1.stated_transmission_time_sow = 1800.0;
        cnv1.parameters_kind = SidereonModernNavParametersKind::Beidou as u32;
        cnv1.beidou = SidereonBeidouCnavFields {
            has_satellite_type: 1,
            satellite_type: SidereonBeidouSatelliteType::Meo as u8,
            has_top_sow: 1,
            top_sow: 3600.0,
            has_sisai: [1, 1, 1, 1],
            sisai: [1, -5, 2, -1],
            has_sismai: 1,
            sismai: 3,
            has_integrity: 1,
            integrity: 1,
            has_isc_b1cd_s: 1,
            isc_b1cd_s: -8.73114913702e-10,
            has_isc_b2ad_s: 0,
            isc_b2ad_s: 0.0,
            has_tgd_b1cp_s: 1,
            tgd_b1cp_s: 9.487848728895e-9,
            has_tgd_b2ap_s: 1,
            tgd_b2ap_s: 1.222360879183e-9,
            has_tgd_b2bi_s: 0,
            tgd_b2bi_s: 0.0,
            has_iode: 1,
            iode: 42,
            has_iodc: 1,
            iodc: 42,
        };

        let mut navic_rsf0 = empty_modern_broadcast_record();
        navic_rsf0.satellite_id = satellite_token("I10".parse().unwrap());
        navic_rsf0.message = SidereonModernNavMessage::NavicL1 as u32;
        navic_rsf0.clock_epoch = SidereonNavEpoch {
            year: 2026,
            month: 1,
            day: 4,
            hour: 0,
            minute: 0,
            second: 0.0,
        };
        navic_rsf0.toc = SidereonGnssWeekTow {
            system: time_scale_to_c_code(TimeScale::Gpst),
            week: 2400,
            tow_s: 0.0,
        };
        navic_rsf0.toe = navic_rsf0.toc;
        navic_rsf0.elements = SidereonKeplerianElements {
            sqrt_a: 6493.495117188,
            e: 4.53153741546e-4,
            m0: 2.300305834983,
            delta_n: 7.028864208979e-9,
            omega0: 1.359342162629e-1,
            i0: 8.594830530333e-2,
            omega: -5.136403830694e-2,
            omega_dot: -5.858815471753e-9,
            idot: -4.846630453041e-10,
            cuc: -8.691102266312e-6,
            cus: -3.855675458908e-6,
            crc: 121.4375,
            crs: -259.3125,
            cic: 1.341104507446e-7,
            cis: -7.078051567078e-8,
            toe_sow: 0.0,
        };
        navic_rsf0.clock = SidereonClockPolynomial {
            af0: 1.5e-7,
            af1: 1.35e-12,
            af2: 2.5e-19,
            toc_sow: 0.0,
        };
        navic_rsf0.has_adot_m_s = 1;
        navic_rsf0.adot_m_s = 9.765625e-4;
        navic_rsf0.has_delta_n_dot_rad_s2 = 1;
        navic_rsf0.delta_n_dot_rad_s2 = 1.0e-14;
        navic_rsf0.has_health = 1;
        navic_rsf0.health = 0;
        navic_rsf0.has_stated_transmission_time_sow = 1;
        navic_rsf0.stated_transmission_time_sow = 120.0;
        navic_rsf0.parameters_kind = SidereonModernNavParametersKind::Navic as u32;
        navic_rsf0.navic = SidereonNavicL1Fields {
            has_iodec: 1,
            iodec: 7,
            has_urai: 1,
            urai: 3,
            has_rsf: 1,
            rsf: 0,
            has_tgd_l1p_l5_s: 1,
            tgd_l1p_l5_s: -3.608874976635e-9,
            has_tgd_s_l5_s: 0,
            tgd_s_l5_s: 0.0,
            has_isc_s_l1p_s: 1,
            isc_s_l1p_s: 6.984919309616e-9,
            has_isc_l1d_l1p_s: 1,
            isc_l1d_l1p_s: 5.995389074087e-9,
            has_isc_l1p_s_s: 0,
            isc_l1p_s_s: 0.0,
            has_isc_l1d_s_s: 0,
            isc_l1d_s_s: 0.0,
        };

        unsafe {
            for rec in [cnv1, navic_rsf0] {
                assert_eq!(
                    sidereon_modern_broadcast_record_validate(&rec),
                    SidereonStatus::Ok
                );
                let mut usable = false;
                assert_eq!(
                    sidereon_modern_broadcast_record_is_usable(&rec, &mut usable),
                    SidereonStatus::Ok
                );
                assert!(usable);

                let (mut written, mut required) = (0, 0);
                assert_eq!(
                    sidereon_modern_broadcast_record_to_rinex(
                        &rec,
                        ptr::null_mut(),
                        0,
                        &mut written,
                        &mut required
                    ),
                    SidereonStatus::Ok
                );
                let mut buf = vec![0_u8; required];
                assert_eq!(
                    sidereon_modern_broadcast_record_to_rinex(
                        &rec,
                        buf.as_mut_ptr(),
                        buf.len(),
                        &mut written,
                        &mut required
                    ),
                    SidereonStatus::Ok
                );
                let mut reparsed = empty_modern_broadcast_record();
                assert_eq!(
                    sidereon_modern_broadcast_record_from_rinex(
                        buf.as_ptr(),
                        buf.len(),
                        &mut reparsed
                    ),
                    SidereonStatus::Ok
                );
                // Re-encode must match byte for byte (no field lost).
                let mut buf2 = vec![0_u8; required];
                let (mut w2, mut r2) = (0, 0);
                assert_eq!(
                    sidereon_modern_broadcast_record_to_rinex(
                        &reparsed,
                        buf2.as_mut_ptr(),
                        buf2.len(),
                        &mut w2,
                        &mut r2
                    ),
                    SidereonStatus::Ok
                );
                assert_eq!(buf, buf2);
            }

            // RSF 0 NavIC L1 pilot/data and L5 delays match engine bit for bit.
            let core_navic = modern_record_from_c_validated("test", &navic_rsf0).unwrap();
            let mut l1_pilot = 0.0_f64;
            let mut l1_data = 0.0_f64;
            let mut l5 = 0.0_f64;
            assert_eq!(
                sidereon_modern_broadcast_record_navic_l1_code_delay_s(
                    &navic_rsf0,
                    false,
                    &mut l1_pilot
                ),
                SidereonStatus::Ok
            );
            assert_eq!(
                sidereon_modern_broadcast_record_navic_l1_code_delay_s(
                    &navic_rsf0,
                    true,
                    &mut l1_data
                ),
                SidereonStatus::Ok
            );
            assert_eq!(
                sidereon_modern_broadcast_record_navic_l5_code_delay_s(&navic_rsf0, &mut l5),
                SidereonStatus::Ok
            );
            assert_eq!(
                l1_pilot.to_bits(),
                core_navic.navic_l1_code_delay_s(false).unwrap().to_bits()
            );
            assert_eq!(
                l1_data.to_bits(),
                core_navic.navic_l1_code_delay_s(true).unwrap().to_bits()
            );
            assert_eq!(
                l5.to_bits(),
                core_navic.navic_l5_code_delay_s().unwrap().to_bits()
            );

            // Unknown transmission time sentinel (.9999E+09) yields has_present = false.
            let mut unknown_tx = cnv1;
            unknown_tx.stated_transmission_time_sow = 9.999e8;
            let mut has_tx = true;
            let mut tx_sow = 99.0_f64;
            assert_eq!(
                sidereon_modern_broadcast_record_transmission_time_sow(
                    &unknown_tx,
                    &mut has_tx,
                    &mut tx_sow
                ),
                SidereonStatus::Ok
            );
            assert!(!has_tx);
            assert_eq!(tx_sow.to_bits(), 0.0_f64.to_bits());

            // Error cases: wrong-mode fields, invalid flags, out-of-range health, stale error clearing.
            let mut mixed = cnv1;
            mixed.navic.has_iodec = 1;
            assert_eq!(
                sidereon_modern_broadcast_record_validate(&mixed),
                SidereonStatus::InvalidArgument
            );

            let mut bad_health = cnv1;
            bad_health.health = 9;
            assert_eq!(
                sidereon_modern_broadcast_record_validate(&bad_health),
                SidereonStatus::InvalidArgument
            );
            let (info, payload) = snapshot_engine_error_for_test().unwrap();
            assert_eq!(info.family, SidereonEngineErrorFamily::RinexNav);
            let v: serde_json::Value = serde_json::from_str(&payload).unwrap();
            assert_eq!(v["error"]["kind"], "invalid_input");

            // Pre-core invalid flag clears earlier retained engine error.
            let mut bad_flag = cnv1;
            bad_flag.has_health = 2;
            assert_eq!(
                sidereon_modern_broadcast_record_validate(&bad_flag),
                SidereonStatus::InvalidArgument
            );
            assert!(snapshot_engine_error_for_test().is_none());

            // Instants other than those the frame states are refused.
            for change in [
                |r: &mut SidereonModernBroadcastRecord| r.toc.tow_s += 60.0,
                |r: &mut SidereonModernBroadcastRecord| r.toe.tow_s += 60.0,
                |r: &mut SidereonModernBroadcastRecord| r.clock.toc_sow += 60.0,
                |r: &mut SidereonModernBroadcastRecord| r.elements.toe_sow += 60.0,
            ] {
                let mut other = cnv1;
                change(&mut other);
                let (mut w, mut r) = (7, 7);
                assert_eq!(
                    sidereon_modern_broadcast_record_to_rinex(
                        &other,
                        ptr::null_mut(),
                        0,
                        &mut w,
                        &mut r
                    ),
                    SidereonStatus::InvalidArgument
                );
                assert_eq!((w, r), (0, 0));
            }

            // Invalid clock_epoch fails to_rinex with NavWriteError::NotRepresentable.
            let mut bad_epoch = cnv1;
            bad_epoch.clock_epoch.second = 15.5;
            let (mut w, mut r) = (0, 0);
            assert_eq!(
                sidereon_modern_broadcast_record_to_rinex(
                    &bad_epoch,
                    ptr::null_mut(),
                    0,
                    &mut w,
                    &mut r
                ),
                SidereonStatus::InvalidArgument
            );
            let (info, payload) = snapshot_engine_error_for_test().unwrap();
            assert_eq!(info.family, SidereonEngineErrorFamily::RinexNav);
            let v: serde_json::Value = serde_json::from_str(&payload).unwrap();
            assert_eq!(v["error"]["kind"], "not_representable");
        }
    }

    #[test]
    fn broadcast_store_preference_selection_cow_and_group_delays_match_engine() {
        let mut core_store = BroadcastEphemeris::from_nav(BEIDOU_RNX).unwrap();
        let navic_records: Vec<ModernBroadcastRecord> = parse_nav_file(NAVIC_RNX)
            .unwrap()
            .modern_ephemerides()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        core_store
            .extend_modern_records(navic_records.iter().cloned())
            .unwrap();

        let navic_c: Vec<SidereonModernBroadcastRecord> =
            navic_records.iter().map(modern_record_to_c).collect();

        unsafe {
            let mut handle: *mut SidereonBroadcastEphemeris = ptr::null_mut();
            assert_eq!(
                sidereon_broadcast_ephemeris_parse_nav(
                    BEIDOU_RNX.as_ptr(),
                    BEIDOU_RNX.len(),
                    &mut handle
                ),
                SidereonStatus::Ok
            );
            // Hold a shared Arc clone to exercise copy-on-write on extend / preference / options.
            let shared_snapshot = Arc::clone(&(*handle).inner);
            assert_eq!(
                sidereon_broadcast_ephemeris_extend_modern_records(
                    handle,
                    navic_c.as_ptr(),
                    navic_c.len()
                ),
                SidereonStatus::Ok
            );
            // Existing snapshot stays unchanged; handle has the extended modern records.
            assert_eq!(
                shared_snapshot.modern_records().len() + navic_c.len(),
                core_store.modern_records().len()
            );

            // Hold another clone across preference and options changes to confirm extra_modern survives CoW!
            let shared_after_extend = Arc::clone(&(*handle).inner);
            let mut count = 0_usize;
            assert_eq!(
                sidereon_broadcast_ephemeris_modern_record_count(handle, &mut count),
                SidereonStatus::Ok
            );
            assert_eq!(count, core_store.modern_records().len());

            let c19 = CString::new("C19").unwrap();
            let i10 = CString::new("I10").unwrap();
            // 2026-01-04 00:00:00 BDT = 820_756_814.0 s GPST since J2000.
            let t_gpst = 820_756_814.0_f64 + 300.0;

            // Default is PreferLegacy with B1I/B3I: C19 legacy D1 wins, so select_modern_record_at is false.
            let mut sel_rec = empty_modern_broadcast_record();
            let mut sel_present = true;
            assert_eq!(
                sidereon_broadcast_ephemeris_select_modern_record_at(
                    handle,
                    c19.as_ptr(),
                    t_gpst,
                    &mut sel_rec,
                    &mut sel_present
                ),
                SidereonStatus::Ok
            );
            assert!(!sel_present);
            assert!(core_store
                .select_modern_record_at("C19".parse().unwrap(), t_gpst)
                .is_none());

            // Switching to PreferModern selects C19 modern record and I10 NavIC L1 record (and preserves extra_modern across CoW!).
            core_store.set_message_preference(
                sidereon_core::rinex::nav::NavMessagePreference::PreferModern,
            );
            assert_eq!(
                sidereon_broadcast_ephemeris_set_nav_message_preference(
                    handle,
                    SidereonNavMessagePreference::PreferModern as u32
                ),
                SidereonStatus::Ok
            );
            drop(shared_after_extend);

            let mut count_after = 0_usize;
            assert_eq!(
                sidereon_broadcast_ephemeris_modern_record_count(handle, &mut count_after),
                SidereonStatus::Ok
            );
            assert_eq!(count_after, core_store.modern_records().len());

            let mut all_modern = vec![empty_modern_broadcast_record(); count_after];
            let (mut written, mut required) = (0, 0);
            assert_eq!(
                sidereon_broadcast_ephemeris_modern_records(
                    handle,
                    all_modern.as_mut_ptr(),
                    all_modern.len(),
                    &mut written,
                    &mut required
                ),
                SidereonStatus::Ok
            );
            assert_eq!((written, required), (count_after, count_after));
            for (c_rec, core_rec) in all_modern.iter().zip(core_store.modern_records()) {
                assert_modern_record_matches_core(c_rec, core_rec);
            }

            assert_eq!(
                sidereon_broadcast_ephemeris_select_modern_record_at(
                    handle,
                    c19.as_ptr(),
                    t_gpst,
                    &mut sel_rec,
                    &mut sel_present
                ),
                SidereonStatus::Ok
            );
            assert!(sel_present);
            assert_modern_record_matches_core(
                &sel_rec,
                core_store
                    .select_modern_record_at("C19".parse().unwrap(), t_gpst)
                    .unwrap(),
            );

            assert_eq!(
                sidereon_broadcast_ephemeris_select_modern_record_at(
                    handle,
                    i10.as_ptr(),
                    t_gpst,
                    &mut sel_rec,
                    &mut sel_present
                ),
                SidereonStatus::Ok
            );
            assert!(sel_present);
            assert_modern_record_matches_core(
                &sel_rec,
                core_store
                    .select_modern_record_at("I10".parse().unwrap(), t_gpst)
                    .unwrap(),
            );

            // select_modern_by_issue_at matches engine bit for bit (NavIC I10 IODEC = 7).
            assert_eq!(
                sidereon_broadcast_ephemeris_select_modern_by_issue_at(
                    handle,
                    i10.as_ptr(),
                    SidereonModernNavMessage::NavicL1 as u32,
                    7,
                    t_gpst,
                    &mut sel_rec,
                    &mut sel_present
                ),
                SidereonStatus::Ok
            );
            assert!(sel_present);
            assert_modern_record_matches_core(
                &sel_rec,
                core_store
                    .select_modern_by_issue_at(
                        "I10".parse().unwrap(),
                        ModernNavMessage::NavicL1,
                        7,
                        t_gpst,
                    )
                    .unwrap(),
            );

            // Under PreferLegacy + modern BeiDou signal (B1cPilot/B2aPilot), C19 modern record participates and IF code matches engine.
            let shared_before_opts = Arc::clone(&(*handle).inner);
            core_store.set_message_preference(
                sidereon_core::rinex::nav::NavMessagePreference::PreferLegacy,
            );
            core_store
                .set_beidou_spp_signals(BeidouSppSignal::B1cPilot, BeidouSppSignal::B2aPilot)
                .unwrap();
            assert_eq!(
                sidereon_broadcast_ephemeris_set_nav_message_preference(
                    handle,
                    SidereonNavMessagePreference::PreferLegacy as u32
                ),
                SidereonStatus::Ok
            );
            let opts = SidereonBroadcastOptionsV1 {
                selection_policy: SidereonBroadcastSelectionPolicy::RtklibNearestReference as u32,
                beidou_first: SidereonBeidouSppSignal::B1cPilot as u32,
                beidou_second: SidereonBeidouSppSignal::B2aPilot as u32,
            };
            assert_eq!(
                sidereon_broadcast_ephemeris_set_options_v1(handle, &opts),
                SidereonStatus::Ok
            );
            drop(shared_before_opts);

            assert_eq!(
                sidereon_broadcast_ephemeris_select_modern_record_at(
                    handle,
                    c19.as_ptr(),
                    t_gpst,
                    &mut sel_rec,
                    &mut sel_present
                ),
                SidereonStatus::Ok
            );
            assert!(sel_present);
            assert_modern_record_matches_core(
                &sel_rec,
                core_store
                    .select_modern_record_at("C19".parse().unwrap(), t_gpst)
                    .unwrap(),
            );

            let rtk_epoch =
                sidereon_core::astro::time::RtklibEpoch::new(t_gpst.floor() as i64, 0.25).unwrap();
            let expected_if = core_store
                .beidou_ionosphere_free_code_at(
                    "C19".parse().unwrap(),
                    rtk_epoch,
                    22_123_456.75,
                    22_123_461.25,
                )
                .unwrap();
            let mut actual_if = 0.0_f64;
            assert_eq!(
                sidereon_broadcast_beidou_ionosphere_free_code_at(
                    handle,
                    c19.as_ptr(),
                    t_gpst.floor() as i64,
                    0.25,
                    22_123_456.75,
                    22_123_461.25,
                    &mut actual_if
                ),
                SidereonStatus::Ok
            );
            assert_eq!(actual_if.to_bits(), expected_if.to_bits());

            // Standalone from_modern_records handle also survives CoW cleanly.
            let mut mod_only: *mut SidereonBroadcastEphemeris = ptr::null_mut();
            assert_eq!(
                sidereon_broadcast_ephemeris_from_modern_records(
                    navic_c.as_ptr(),
                    navic_c.len(),
                    &mut mod_only
                ),
                SidereonStatus::Ok
            );
            let _shared_mod_only = Arc::clone(&(*mod_only).inner);
            assert_eq!(
                sidereon_broadcast_ephemeris_set_nav_message_preference(
                    mod_only,
                    SidereonNavMessagePreference::PreferModern as u32
                ),
                SidereonStatus::Ok
            );
            let mut mod_only_count = 0_usize;
            assert_eq!(
                sidereon_broadcast_ephemeris_modern_record_count(mod_only, &mut mod_only_count),
                SidereonStatus::Ok
            );
            assert_eq!(mod_only_count, navic_c.len());

            sidereon_broadcast_ephemeris_free(mod_only);
            sidereon_broadcast_ephemeris_free(handle);

            // Legacy BroadcastGroupDelays checked lookup reports MissingBroadcastGroupDelay on modern codes and absent TGD.
            let mut delays: SidereonBroadcastGroupDelays = std::mem::zeroed();
            delays.has_beidou_tgd1_s = true;
            delays.beidou_tgd1_s = 1.16e-8;
            let core_delays = crate::broadcast::broadcast_group_delays_from_c(&delays);
            let mut delay_m = 0.0_f64;
            assert_eq!(
                sidereon_broadcast_group_delays_try_beidou_code_delay_m(
                    &delays,
                    SidereonBeidouSppSignal::B1i as u32,
                    &mut delay_m
                ),
                SidereonStatus::Ok
            );
            assert_eq!(
                delay_m.to_bits(),
                core_delays
                    .try_beidou_code_delay_m(BeidouSppSignal::B1i)
                    .unwrap()
                    .to_bits()
            );
            assert_eq!(
                sidereon_broadcast_group_delays_try_beidou_code_delay_m(
                    &delays,
                    SidereonBeidouSppSignal::B2i as u32,
                    &mut delay_m
                ),
                SidereonStatus::InvalidArgument
            );
            let (info, payload) = snapshot_engine_error_for_test().unwrap();
            assert_eq!(info.family, SidereonEngineErrorFamily::RinexNav);
            let v: serde_json::Value = serde_json::from_str(&payload).unwrap();
            assert_eq!(v["error"]["kind"], "missing_broadcast_group_delay");

            assert_eq!(
                sidereon_broadcast_group_delays_try_beidou_code_delay_m(
                    &delays,
                    SidereonBeidouSppSignal::B1cData as u32,
                    &mut delay_m
                ),
                SidereonStatus::InvalidArgument
            );
            let (info, payload) = snapshot_engine_error_for_test().unwrap();
            assert_eq!(info.family, SidereonEngineErrorFamily::RinexNav);
            let v: serde_json::Value = serde_json::from_str(&payload).unwrap();
            assert_eq!(v["error"]["kind"], "missing_broadcast_group_delay");

            let mut pair_out: SidereonBeidouGroupDelay = std::mem::zeroed();
            assert_eq!(
                sidereon_broadcast_beidou_group_delays(
                    &delays,
                    SidereonBeidouSppSignal::B1cData as u32,
                    SidereonBeidouSppSignal::B3i as u32,
                    &mut pair_out
                ),
                SidereonStatus::InvalidArgument
            );
            let (info, payload) = snapshot_engine_error_for_test().unwrap();
            assert_eq!(info.family, SidereonEngineErrorFamily::RinexNav);
            let v: serde_json::Value = serde_json::from_str(&payload).unwrap();
            assert_eq!(v["error"]["kind"], "missing_broadcast_group_delay");
        }
    }

    #[test]
    fn positioning_with_modern_beidou_and_missing_delay_errors_match_engine() {
        use sidereon_core::observables::{predict as core_predict, PredictOptions};
        use sidereon_core::positioning::{
            solve_broadcast as core_solve_broadcast, solve_rtklib, Corrections, KlobucharCoeffs,
            Observation, PseudorangeCode, RtklibSppOptions, SolveInputs,
        };

        let mut core_store = BroadcastEphemeris::from_nav(STATION_RNX).unwrap();
        core_store
            .set_message_preference(sidereon_core::rinex::nav::NavMessagePreference::PreferModern);
        core_store
            .set_beidou_spp_signals(BeidouSppSignal::B1cData, BeidouSppSignal::B2aPilot)
            .unwrap();

        let receiver_ecef = [4_359_417.8_f64, 2_874_117.0, 3_650_778.3];
        let receiver_clock_m = 12.5_f64;
        // NICO00CYP epoch: 2026-01-04 00:00:00 GPST = 820_756_800.0 s since J2000.
        let t_rx_j2000_s = 820_756_800.0_f64;
        let t_rx_sod = t_rx_j2000_s.rem_euclid(86_400.0);

        let mut core_obs = Vec::new();
        for rec in core_store.modern_records() {
            if let Ok(pred) = core_predict(
                &core_store,
                rec.satellite_id,
                receiver_ecef,
                t_rx_j2000_s,
                PredictOptions::default(),
            ) {
                let geom_with_clock = pred.geometric_range_m
                    - pred.sat_clock_s.unwrap_or(0.0) * sidereon_core::constants::C_M_S
                    + receiver_clock_m;
                core_obs.push(Observation {
                    satellite_id: rec.satellite_id,
                    pseudorange_m: geom_with_clock,
                });
            }
        }
        assert!(
            core_obs.len() >= 5,
            "station.rnx yields >= 5 BeiDou CNV1 satellites"
        );

        let core_inputs = SolveInputs {
            observations: core_obs.clone(),
            t_rx_j2000_s,
            t_rx_second_of_day_s: t_rx_sod,
            day_of_year: 4.0,
            initial_guess: [receiver_ecef[0], receiver_ecef[1], receiver_ecef[2], 0.0],
            corrections: Corrections {
                ionosphere: false,
                troposphere: false,
            },
            klobuchar: KlobucharCoeffs {
                alpha: [0.0; 4],
                beta: [0.0; 4],
            },
            beidou_klobuchar: None,
            galileo_nequick: None,
            sbas_iono: None,
            glonass_channels: BTreeMap::new(),
            met: SurfaceMet {
                pressure_hpa: 1013.25,
                temperature_k: 288.15,
                relative_humidity: 0.5,
            },
            troposphere_model: sidereon_core::positioning::TroposphereModel::Rtklib,
            robust: None,
            pseudorange_code: PseudorangeCode::SingleFrequency,
            qzss_clock: sidereon_core::positioning::QzssClock::Gps,
        };
        let core_spp = core_solve_broadcast(&core_store, &core_inputs, false).unwrap();
        let rtk_epoch =
            sidereon_core::astro::time::RtklibEpoch::new(t_rx_j2000_s.floor() as i64, 0.0).unwrap();
        let core_rtklib = solve_rtklib(
            &core_store,
            &SolveInputs {
                met: SurfaceMet::UNSTATED,
                ..core_inputs.clone()
            },
            rtk_epoch,
            RtklibSppOptions::default(),
        )
        .unwrap();

        let sat_cstrings: Vec<CString> = core_obs
            .iter()
            .map(|o| CString::new(o.satellite_id.to_string()).unwrap())
            .collect();
        let c_obs: Vec<SidereonObservation> = core_obs
            .iter()
            .zip(&sat_cstrings)
            .map(|(o, name)| SidereonObservation {
                sat_id: name.as_ptr(),
                pseudorange_m: o.pseudorange_m,
            })
            .collect();

        unsafe {
            let mut handle: *mut SidereonBroadcastEphemeris = ptr::null_mut();
            assert_eq!(
                sidereon_broadcast_ephemeris_parse_nav(
                    STATION_RNX.as_ptr(),
                    STATION_RNX.len(),
                    &mut handle
                ),
                SidereonStatus::Ok
            );
            assert_eq!(
                sidereon_broadcast_ephemeris_set_nav_message_preference(
                    handle,
                    SidereonNavMessagePreference::PreferModern as u32
                ),
                SidereonStatus::Ok
            );
            let opts_b1cd = SidereonBroadcastOptionsV1 {
                selection_policy: SidereonBroadcastSelectionPolicy::RtklibNearestReference as u32,
                beidou_first: SidereonBeidouSppSignal::B1cData as u32,
                beidou_second: SidereonBeidouSppSignal::B2aPilot as u32,
            };
            assert_eq!(
                sidereon_broadcast_ephemeris_set_options_v1(handle, &opts_b1cd),
                SidereonStatus::Ok
            );

            // 1. SPP solve with B1C data matches engine bit for bit.
            let std_met = SurfaceMet {
                pressure_hpa: 1013.25,
                temperature_k: 288.15,
                relative_humidity: 0.5,
            };
            let spp_inputs = SidereonSppInputs {
                observations: c_obs.as_ptr(),
                observation_count: c_obs.len(),
                t_rx_j2000_s,
                t_rx_second_of_day_s: t_rx_sod,
                day_of_year: 4.0,
                initial_guess: [receiver_ecef[0], receiver_ecef[1], receiver_ecef[2], 0.0],
                ionosphere: false,
                troposphere: false,
                klobuchar_alpha: [0.0; 4],
                klobuchar_beta: [0.0; 4],
                pressure_hpa: std_met.pressure_hpa,
                temperature_k: std_met.temperature_k,
                relative_humidity: std_met.relative_humidity,
                with_geodetic: false,
                pseudorange_code: SidereonPseudorangeCode::SingleFrequency as u32,
            };
            let mut spp_sol: *mut SidereonSppSolution = ptr::null_mut();
            assert_eq!(
                sidereon_solve_broadcast(handle, &spp_inputs, &mut spp_sol),
                SidereonStatus::Ok
            );
            let mut spp_pos = [0.0_f64; 3];
            assert_eq!(
                sidereon_spp_solution_position(spp_sol, spp_pos.as_mut_ptr(), 3),
                SidereonStatus::Ok
            );
            let mut spp_clk = 0.0_f64;
            assert_eq!(
                sidereon_spp_solution_rx_clock_s(spp_sol, &mut spp_clk),
                SidereonStatus::Ok
            );
            assert_eq!(spp_pos[0].to_bits(), core_spp.position.x_m.to_bits());
            assert_eq!(spp_pos[1].to_bits(), core_spp.position.y_m.to_bits());
            assert_eq!(spp_pos[2].to_bits(), core_spp.position.z_m.to_bits());
            assert_eq!(spp_clk.to_bits(), core_spp.rx_clock_s.to_bits());
            sidereon_spp_solution_free(spp_sol);

            // 2. RTKLIB SPP solve with B1C data matches engine bit for bit.
            let rtklib_inputs = SidereonRtklibSppInputs {
                observations: c_obs.as_ptr(),
                observation_count: c_obs.len(),
                initial_position_m: receiver_ecef,
                ionosphere: false,
                troposphere: false,
                klobuchar_alpha: [0.0; 4],
                klobuchar_beta: [0.0; 4],
                pseudorange_code: SidereonPseudorangeCode::SingleFrequency as u32,
            };
            let c_rtk_epoch = SidereonRtklibEpoch {
                whole_j2000_s: t_rx_j2000_s.floor() as i64,
                fraction_s: 0.0,
            };
            let mut rtklib_sol: *mut SidereonRtklibSppSolution = ptr::null_mut();
            assert_eq!(
                sidereon_solve_rtklib(
                    handle,
                    &rtklib_inputs,
                    c_rtk_epoch,
                    ptr::null(),
                    &mut rtklib_sol
                ),
                SidereonStatus::Ok
            );
            let mut summary: SidereonRtklibSppSummary = std::mem::zeroed();
            assert_eq!(
                sidereon_rtklib_spp_solution_summary(rtklib_sol, &mut summary),
                SidereonStatus::Ok
            );
            for (actual, expected) in summary.position_m.iter().zip(core_rtklib.position_m) {
                assert_eq!(actual.to_bits(), expected.to_bits());
            }
            assert_eq!(
                summary.gps_clock_s.to_bits(),
                core_rtklib.gps_clock_s.to_bits()
            );
            for (actual, expected) in summary
                .inter_system_clock_s
                .iter()
                .zip(core_rtklib.inter_system_clock_s)
            {
                assert_eq!(actual.to_bits(), expected.to_bits());
            }
            sidereon_rtklib_spp_solution_free(rtklib_sol);

            // 3. Switch first BeiDou signal to B2aData (missing ISC_B2ad in CNV1-only station.rnx):
            //    verify typed missing-delay errors across SPP, RTKLIB SPP, state query,
            //    static positioning, and observables.
            let opts_missing = SidereonBroadcastOptionsV1 {
                selection_policy: SidereonBroadcastSelectionPolicy::RtklibNearestReference as u32,
                beidou_first: SidereonBeidouSppSignal::B2aData as u32,
                beidou_second: SidereonBeidouSppSignal::B3i as u32,
            };
            assert_eq!(
                sidereon_broadcast_ephemeris_set_options_v1(handle, &opts_missing),
                SidereonStatus::Ok
            );

            // 3a. SPP -> SppError::InvalidInput { field: "broadcast group delay for the selected code", kind: Missing }
            let mut err_sol: *mut SidereonSppSolution = ptr::null_mut();
            assert_eq!(
                sidereon_solve_broadcast(handle, &spp_inputs, &mut err_sol),
                SidereonStatus::Solve
            );
            assert!(err_sol.is_null());
            let (info, payload) = snapshot_engine_error_for_test().unwrap();
            assert_eq!(info.family, SidereonEngineErrorFamily::Spp);
            let v: serde_json::Value = serde_json::from_str(&payload).unwrap();
            assert_eq!(v["error"]["kind"], "invalid_input");
            assert_eq!(v["error"]["fields"]["kind"], "missing");
            assert_eq!(
                v["error"]["fields"]["field"],
                "broadcast group delay for the selected code"
            );

            // 3b. RTKLIB SPP -> RtklibSppError::MissingGroupDelay
            let mut err_rtk_sol: *mut SidereonRtklibSppSolution = ptr::null_mut();
            assert_eq!(
                sidereon_solve_rtklib(
                    handle,
                    &rtklib_inputs,
                    c_rtk_epoch,
                    ptr::null(),
                    &mut err_rtk_sol
                ),
                SidereonStatus::InvalidArgument
            );
            assert!(err_rtk_sol.is_null());
            let (info, payload) = snapshot_engine_error_for_test().unwrap();
            assert_eq!(info.family, SidereonEngineErrorFamily::RtklibSpp);
            let v: serde_json::Value = serde_json::from_str(&payload).unwrap();
            assert_eq!(v["error"]["kind"], "missing_group_delay");

            // 3c. Broadcast state query -> CoreError::MissingBroadcastGroupDelay under RinexNav
            let c19 = CString::new("C19").unwrap();
            let mut epoch_q: *mut SidereonExactEpochQuery = ptr::null_mut();
            assert_eq!(
                sidereon_exact_epoch_query_from_binary_j2000_seconds(t_rx_j2000_s, &mut epoch_q),
                SidereonStatus::Ok
            );
            let mut state_out = SidereonEphemerisSourceState::default();
            assert_eq!(
                sidereon_broadcast_state_at_epoch_queries(
                    handle,
                    c19.as_ptr(),
                    epoch_q,
                    epoch_q,
                    &mut state_out
                ),
                SidereonStatus::InvalidArgument
            );
            let (info, payload) = snapshot_engine_error_for_test().unwrap();
            assert_eq!(info.family, SidereonEngineErrorFamily::RinexNav);
            let v: serde_json::Value = serde_json::from_str(&payload).unwrap();
            assert_eq!(v["error"]["kind"], "missing_broadcast_group_delay");
            sidereon_exact_epoch_query_free(epoch_q);

            // 3d. Broadcast observables -> ObservablesError::Ephemeris(MissingBroadcastGroupDelay)
            let mut pred_out: SidereonPredictedObservables = std::mem::zeroed();
            assert_eq!(
                sidereon_broadcast_observables(
                    handle,
                    c19.as_ptr(),
                    receiver_ecef.as_ptr(),
                    t_rx_j2000_s,
                    ptr::null(),
                    &mut pred_out
                ),
                SidereonStatus::InvalidArgument
            );
            let (info, payload) = snapshot_engine_error_for_test().unwrap();
            assert_eq!(info.family, SidereonEngineErrorFamily::Observables);
            let v: serde_json::Value = serde_json::from_str(&payload).unwrap();
            assert_eq!(v["error"]["kind"], "ephemeris");
            assert_eq!(
                v["error"]["fields"]["cause"]["kind"],
                "missing_broadcast_group_delay"
            );

            // 3e. Static positioning -> StaticSolveError::EpochInput(SppError::InvalidInput(Missing))
            let mut v2_inputs: SidereonSppInputsV2 = std::mem::zeroed();
            assert_eq!(
                sidereon_spp_inputs_v2_init(&mut v2_inputs),
                SidereonStatus::Ok
            );
            v2_inputs.base = spp_inputs;
            let static_epoch = SidereonStaticPositionEpoch {
                inputs: v2_inputs,
                weights: ptr::null(),
                weight_count: 0,
            };
            let mut static_err = SidereonStaticPositionErrorKind::None;
            let mut static_sol: *mut SidereonStaticPositionSolution = ptr::null_mut();
            assert_eq!(
                sidereon_solve_static_position_broadcast(
                    handle,
                    &static_epoch,
                    1,
                    ptr::null(),
                    &mut static_err,
                    &mut static_sol
                ),
                SidereonStatus::InvalidArgument
            );
            assert!(static_sol.is_null());
            assert_eq!(static_err, SidereonStaticPositionErrorKind::EpochInput);
            let (info, payload) = snapshot_engine_error_for_test().unwrap();
            assert_eq!(info.family, SidereonEngineErrorFamily::StaticPositioning);
            let v: serde_json::Value = serde_json::from_str(&payload).unwrap();
            assert_eq!(v["error"]["kind"], "epoch_input");
            assert_eq!(v["error"]["fields"]["cause"]["kind"], "invalid_input");
            assert_eq!(v["error"]["fields"]["cause"]["fields"]["kind"], "missing");

            sidereon_broadcast_ephemeris_free(handle);
        }
    }

    #[test]
    fn parsed_records_with_nonpositive_sqrt_a_and_out_of_range_e_match_engine() {
        let bds_base = parse_nav_file(BEIDOU_RNX)
            .unwrap()
            .modern_ephemerides()
            .collect::<Result<Vec<_>, _>>()
            .unwrap()
            .into_iter()
            .find(|r| r.message == ModernNavMessage::BeidouCnav1)
            .unwrap();
        let navic_base = parse_nav_file(NAVIC_RNX)
            .unwrap()
            .modern_ephemerides()
            .collect::<Result<Vec<_>, _>>()
            .unwrap()
            .into_iter()
            .next()
            .unwrap();

        let mut bds_zero_sqrt_a = bds_base.clone();
        bds_zero_sqrt_a.elements.sqrt_a = 0.0;
        let frame_zero_sqrt_a = bds_zero_sqrt_a.to_rinex().unwrap();

        let mut bds_high_e = bds_base.clone();
        bds_high_e.elements.e = 1.05;
        let frame_high_e = bds_high_e.to_rinex().unwrap();

        let mut bds_neg_e = bds_base.clone();
        bds_neg_e.elements.e = -0.01;
        let frame_neg_e = bds_neg_e.to_rinex().unwrap();

        let mut navic_zero_sqrt_a = navic_base.clone();
        navic_zero_sqrt_a.elements.sqrt_a = 0.0;
        let frame_navic_zero = navic_zero_sqrt_a.to_rinex().unwrap();

        let frames = [
            frame_zero_sqrt_a,
            frame_high_e,
            frame_neg_e,
            frame_navic_zero,
        ];

        for frame in &frames {
            let core = ModernBroadcastRecord::from_rinex(frame).unwrap();
            assert!(!core.is_usable());

            unsafe {
                let mut c_rec = empty_modern_broadcast_record();
                assert_eq!(
                    sidereon_modern_broadcast_record_from_rinex(
                        frame.as_ptr(),
                        frame.len(),
                        &mut c_rec
                    ),
                    SidereonStatus::Ok
                );
                assert_modern_record_matches_core(&c_rec, &core);

                // Also verify full-file parsing preserves the exact same record.
                let mut file = NavFile::new(NavHeader::new(NavVersion::new(4, 2)));
                file.entries
                    .push(NavEntry::from_modern_ephemeris(&core).unwrap());
                let file_text = encode_nav_file(&file).unwrap();
                let mut parsed_list: *mut SidereonRinexNavModernRecords = ptr::null_mut();
                assert_eq!(
                    sidereon_parse_rinex_nav_modern_records(
                        file_text.as_ptr(),
                        file_text.len(),
                        &mut parsed_list
                    ),
                    SidereonStatus::Ok
                );
                let mut from_list = empty_modern_broadcast_record();
                assert_eq!(
                    sidereon_rinex_nav_modern_records_item(parsed_list, 0, &mut from_list),
                    SidereonStatus::Ok
                );
                assert_modern_record_matches_core(&from_list, &core);
                sidereon_rinex_nav_modern_records_free(parsed_list);

                // Accessors and writers succeed and match core bit-for-bit.
                let mut usable = true;
                assert_eq!(
                    sidereon_modern_broadcast_record_is_usable(&c_rec, &mut usable),
                    SidereonStatus::Ok
                );
                assert_eq!(usable, core.is_usable());

                let expected_frame = core.to_rinex().unwrap();
                let (mut written, mut required) = (0, 0);
                assert_eq!(
                    sidereon_modern_broadcast_record_to_rinex(
                        &c_rec,
                        ptr::null_mut(),
                        0,
                        &mut written,
                        &mut required
                    ),
                    SidereonStatus::Ok
                );
                let mut frame_buf = vec![0_u8; required];
                assert_eq!(
                    sidereon_modern_broadcast_record_to_rinex(
                        &c_rec,
                        frame_buf.as_mut_ptr(),
                        frame_buf.len(),
                        &mut written,
                        &mut required
                    ),
                    SidereonStatus::Ok
                );
                assert_eq!(frame_buf.as_slice(), expected_frame.as_bytes());

                let (mut v4_written, mut v4_required) = (0, 0);
                assert_eq!(
                    sidereon_encode_rinex_nav_v4_modern(
                        &c_rec,
                        1,
                        ptr::null_mut(),
                        0,
                        &mut v4_written,
                        &mut v4_required
                    ),
                    SidereonStatus::Ok
                );
                let mut v4_buf = vec![0_u8; v4_required];
                assert_eq!(
                    sidereon_encode_rinex_nav_v4_modern(
                        &c_rec,
                        1,
                        v4_buf.as_mut_ptr(),
                        v4_buf.len(),
                        &mut v4_written,
                        &mut v4_required
                    ),
                    SidereonStatus::Ok
                );
                assert_eq!(v4_buf.as_slice(), file_text.as_bytes());

                let mut has_da = true;
                let mut da = 99.0_f64;
                assert_eq!(
                    sidereon_modern_broadcast_record_delta_a_m(&c_rec, &mut has_da, &mut da),
                    SidereonStatus::Ok
                );
                assert_opt_f64_bits(u8::from(has_da), da, core.delta_a_m());

                let mut has_issue = false;
                let mut issue = 0_u8;
                assert_eq!(
                    sidereon_modern_broadcast_record_issue(&c_rec, &mut has_issue, &mut issue),
                    SidereonStatus::Ok
                );
                assert_eq!(has_issue, core.issue().is_some());
                assert_eq!(issue, core.issue().unwrap_or(0));

                let mut has_limit = false;
                let mut limit = 0.0_f64;
                assert_eq!(
                    sidereon_modern_broadcast_record_validity_limit_s(
                        &c_rec,
                        &mut has_limit,
                        &mut limit
                    ),
                    SidereonStatus::Ok
                );
                assert_opt_f64_bits(u8::from(has_limit), limit, core.validity_limit_s());

                let mut has_tx = false;
                let mut tx = 0.0_f64;
                assert_eq!(
                    sidereon_modern_broadcast_record_transmission_time_sow(
                        &c_rec,
                        &mut has_tx,
                        &mut tx
                    ),
                    SidereonStatus::Ok
                );
                assert_opt_f64_bits(u8::from(has_tx), tx, core.transmission_time_sow());

                for sig_code in 0..=8_u32 {
                    let sig = crate::broadcast::beidou_signal("test", sig_code).unwrap();
                    let mut delay_s = 0.0_f64;
                    let st = sidereon_modern_broadcast_record_beidou_code_delay_s(
                        &c_rec,
                        sig_code,
                        &mut delay_s,
                    );
                    match core.beidou_code_delay_s(sig) {
                        Ok(exp) => {
                            assert_eq!(st, SidereonStatus::Ok);
                            assert_eq!(delay_s.to_bits(), exp.to_bits());
                        }
                        Err(_) => {
                            assert_eq!(st, SidereonStatus::InvalidArgument);
                            let (info, payload) = snapshot_engine_error_for_test().unwrap();
                            assert_eq!(info.family, SidereonEngineErrorFamily::RinexNav);
                            let v: serde_json::Value = serde_json::from_str(&payload).unwrap();
                            assert_eq!(v["error"]["kind"], "missing_broadcast_group_delay");
                        }
                    }
                }

                let mut if_delay = 0.0_f64;
                let if_st = sidereon_modern_broadcast_record_beidou_ionosphere_free_delay_s(
                    &c_rec,
                    SidereonBeidouSppSignal::B1cPilot as u32,
                    SidereonBeidouSppSignal::B2aPilot as u32,
                    &mut if_delay,
                );
                match core.beidou_ionosphere_free_delay_s(
                    BeidouSppSignal::B1cPilot,
                    BeidouSppSignal::B2aPilot,
                ) {
                    Ok(exp) => {
                        assert_eq!(if_st, SidereonStatus::Ok);
                        assert_eq!(if_delay.to_bits(), exp.to_bits());
                    }
                    Err(_) => {
                        assert_eq!(if_st, SidereonStatus::InvalidArgument);
                        let (info, _) = snapshot_engine_error_for_test().unwrap();
                        assert_eq!(info.family, SidereonEngineErrorFamily::RinexNav);
                    }
                }

                for data_flag in [false, true] {
                    let mut l1_delay = 0.0_f64;
                    let st = sidereon_modern_broadcast_record_navic_l1_code_delay_s(
                        &c_rec,
                        data_flag,
                        &mut l1_delay,
                    );
                    match core.navic_l1_code_delay_s(data_flag) {
                        Ok(exp) => {
                            assert_eq!(st, SidereonStatus::Ok);
                            assert_eq!(l1_delay.to_bits(), exp.to_bits());
                        }
                        Err(_) => {
                            assert_eq!(st, SidereonStatus::InvalidArgument);
                            let (info, payload) = snapshot_engine_error_for_test().unwrap();
                            assert_eq!(info.family, SidereonEngineErrorFamily::RinexNav);
                            let v: serde_json::Value = serde_json::from_str(&payload).unwrap();
                            assert_eq!(v["error"]["kind"], "missing_broadcast_group_delay");
                        }
                    }
                }

                let mut l5_delay = 0.0_f64;
                let l5_st =
                    sidereon_modern_broadcast_record_navic_l5_code_delay_s(&c_rec, &mut l5_delay);
                match core.navic_l5_code_delay_s() {
                    Ok(exp) => {
                        assert_eq!(l5_st, SidereonStatus::Ok);
                        assert_eq!(l5_delay.to_bits(), exp.to_bits());
                    }
                    Err(_) => {
                        assert_eq!(l5_st, SidereonStatus::InvalidArgument);
                        let (info, payload) = snapshot_engine_error_for_test().unwrap();
                        assert_eq!(info.family, SidereonEngineErrorFamily::RinexNav);
                        let v: serde_json::Value = serde_json::from_str(&payload).unwrap();
                        assert_eq!(v["error"]["kind"], "missing_broadcast_group_delay");
                    }
                }

                // Validation, evaluation, and broadcast-store insertion keep full element checks.
                assert_eq!(
                    sidereon_modern_broadcast_record_validate(&c_rec),
                    SidereonStatus::InvalidArgument
                );
                let (info, payload) = snapshot_engine_error_for_test().unwrap();
                assert_eq!(info.family, SidereonEngineErrorFamily::RinexNav);
                let v: serde_json::Value = serde_json::from_str(&payload).unwrap();
                assert_eq!(v["error"]["kind"], "invalid_input");

                let mut eval = empty_modern_broadcast_evaluation();
                assert_eq!(
                    sidereon_modern_broadcast_record_evaluate(&c_rec, 0.0, 0.0, &mut eval),
                    SidereonStatus::InvalidArgument
                );
                let (info, payload) = snapshot_engine_error_for_test().unwrap();
                assert_eq!(info.family, SidereonEngineErrorFamily::RinexNav);
                let v: serde_json::Value = serde_json::from_str(&payload).unwrap();
                assert_eq!(v["error"]["kind"], "invalid_input");

                let mut store_handle: *mut SidereonBroadcastEphemeris = ptr::null_mut();
                assert_eq!(
                    sidereon_broadcast_ephemeris_from_modern_records(&c_rec, 1, &mut store_handle),
                    SidereonStatus::InvalidArgument
                );
                assert!(store_handle.is_null());
                let (info, payload) = snapshot_engine_error_for_test().unwrap();
                assert_eq!(info.family, SidereonEngineErrorFamily::RinexNav);
                let v: serde_json::Value = serde_json::from_str(&payload).unwrap();
                assert_eq!(v["error"]["kind"], "invalid_input");

                let mut empty_store: *mut SidereonBroadcastEphemeris = ptr::null_mut();
                assert_eq!(
                    sidereon_broadcast_ephemeris_from_modern_records(
                        ptr::null(),
                        0,
                        &mut empty_store
                    ),
                    SidereonStatus::Ok
                );
                assert_eq!(
                    sidereon_broadcast_ephemeris_extend_modern_records(empty_store, &c_rec, 1),
                    SidereonStatus::InvalidArgument
                );
                let (info, payload) = snapshot_engine_error_for_test().unwrap();
                assert_eq!(info.family, SidereonEngineErrorFamily::RinexNav);
                let v: serde_json::Value = serde_json::from_str(&payload).unwrap();
                assert_eq!(v["error"]["kind"], "invalid_input");
                sidereon_broadcast_ephemeris_free(empty_store);
            }
        }

        // Out-of-D19.12 orbit/clock values report NavWriteError::NotRepresentable on writers.
        let mut unrepresentable = modern_record_to_c(&bds_base);
        unrepresentable.elements.crs = 1.0e150;
        let mut unrepresentable_clock = modern_record_to_c(&bds_base);
        unrepresentable_clock.clock.af0 = f64::NAN;
        for bad in [&unrepresentable, &unrepresentable_clock] {
            unsafe {
                let (mut w, mut r) = (0, 0);
                assert_eq!(
                    sidereon_modern_broadcast_record_to_rinex(
                        bad,
                        ptr::null_mut(),
                        0,
                        &mut w,
                        &mut r
                    ),
                    SidereonStatus::InvalidArgument
                );
                let (info, payload) = snapshot_engine_error_for_test().unwrap();
                assert_eq!(info.family, SidereonEngineErrorFamily::RinexNav);
                let v: serde_json::Value = serde_json::from_str(&payload).unwrap();
                assert_eq!(v["error"]["kind"], "not_representable");

                assert_eq!(
                    sidereon_encode_rinex_nav_v4_modern(bad, 1, ptr::null_mut(), 0, &mut w, &mut r),
                    SidereonStatus::InvalidArgument
                );
                let (info, payload) = snapshot_engine_error_for_test().unwrap();
                assert_eq!(info.family, SidereonEngineErrorFamily::RinexNav);
                let v: serde_json::Value = serde_json::from_str(&payload).unwrap();
                assert_eq!(v["error"]["kind"], "not_representable");
            }
        }
    }
}
