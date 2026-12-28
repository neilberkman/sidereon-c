//! A whole RINEX navigation file: its header, its records, ionosphere, time and
//! Earth orientation frames and the blocks kept as text, read, changed and written.

use super::*;
use crate::broadcast::{
    broadcast_record_from_c, broadcast_record_to_c_full, empty_broadcast_record,
    empty_glonass_record, empty_iono_corrections, glonass_record_to_c, iono_corrections_to_c,
};
use crate::broadcast_records::{
    departure_to_c, glonass_record_from_c, item_at, nav_epoch_from_c, nav_epoch_to_c,
    nav_parse_error_kind, record_satellite_from_c, sbas_record_from_c, sbas_record_to_c,
};
use crate::engine_error::{
    core_error_value, engine_error_operation_boundary, record_engine_error,
    SidereonEngineErrorFamily,
};
use crate::geometry_source::write_list;
use crate::rinex_nav_modern::{
    empty_modern_broadcast_record, modern_record_from_c_raw, modern_record_to_c,
    record_rinex_nav_parse_error, record_rinex_nav_write_error,
};
use crate::solve_defaults::{empty_klobuchar_area, klobuchar_area_to_c, SidereonKlobucharArea};
use sidereon_core::rinex::nav::{
    encode_nav_file, parse_nav_file, EarthOrientation, GalileoNequickCoeffs, HeaderIonoRow,
    IonoCorrections, IonosphereFrame, IonosphereModel, KlobucharAlphaBeta, NavEntry, NavEntryKind,
    NavFile, NavHeader, NavItem, NavParseError, NavVersion, NavicNequick, NavicNequickRegion,
    SystemTimeOffset, TimeSystemCorrection, UndecodedReason,
};
use sidereon_core::rinex::observations::{ObsLeapSeconds, PgmRunByDate};

/// A whole RINEX navigation file. Opaque to C. Create it with
/// sidereon_rinex_nav_file_parse or sidereon_rinex_nav_file_new and release it with
/// sidereon_rinex_nav_file_free.
pub struct SidereonRinexNavFile {
    pub(crate) inner: NavFile,
}

/// Which part of the format an entry of a navigation file is.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonRinexNavEntryKind {
    /// A navigation record.
    Ephemeris = 0,
    /// A RINEX 4 system time offset frame.
    SystemTimeOffset = 1,
    /// A RINEX 4 Earth orientation frame.
    EarthOrientation = 2,
    /// A RINEX 4 ionosphere frame.
    Ionosphere = 3,
    /// Lines that belong to no record or frame.
    Stray = 4,
}

/// What an entry of a navigation file holds, which is also the function that reads it.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonRinexNavItem {
    /// sidereon_rinex_nav_file_broadcast_record.
    BroadcastRecord = 0,
    /// sidereon_rinex_nav_file_glonass_record.
    GlonassRecord = 1,
    /// sidereon_rinex_nav_file_sbas_record.
    SbasRecord = 2,
    /// sidereon_rinex_nav_file_modern_record: BeiDou CNAV and NavIC L1.
    ModernRecord = 3,
    /// sidereon_rinex_nav_file_system_time_offset.
    SystemTimeOffset = 4,
    /// sidereon_rinex_nav_file_earth_orientation.
    EarthOrientation = 5,
    /// sidereon_rinex_nav_file_ionosphere_frame.
    IonosphereFrame = 6,
    /// A message of the format that is kept as text only.
    NotDecoded = 7,
    /// A block that does not read, kept as text.
    Malformed = 8,
    /// Lines that belong to no record, kept as text.
    Stray = 9,
    /// sidereon_rinex_nav_file_navic_nequick.
    NavicNequick = 10,
}

/// Texts of the header of a navigation file.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonRinexNavHeaderText {
    /// Program of PGM / RUN BY / DATE; one or none.
    Program = 0,
    /// Agency of PGM / RUN BY / DATE; one or none.
    RunBy = 1,
    /// Date of PGM / RUN BY / DATE; one or none.
    Date = 2,
    /// Comments, in order.
    Comment = 3,
    /// Whole lines of the header records that have no field of their own, such as
    /// DOI, and of those whose values do not read, in order.
    OtherRecord = 4,
    /// The lines of the header as read; none for a file made in code.
    Line = 5,
}

/// Texts of an entry of a navigation file.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonRinexNavEntryText {
    /// The lines as read, each with a line feed at its end; absent for an entry made
    /// in code.
    Lines = 0,
    /// Satellite token, or the letter of the system alone where the marker of a RINEX 4
    /// system frame states no number; absent for lines that belong to no record.
    Satellite = 1,
    /// Message token of a RINEX 4 system frame or of a block kept as text; absent for
    /// the other entries. A record states its message itself.
    MessageToken = 2,
    /// Why a malformed block does not read; absent for other entries.
    Error = 3,
}

/// The record LEAP SECONDS of a header.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRinexNavLeapSeconds {
    /// Whether the header has the record.
    pub present: bool,
    /// Leap seconds now.
    pub current: i64,
    /// Whether delta_future is present.
    pub has_delta_future: bool,
    /// Leap seconds after the next or last change.
    pub delta_future: i64,
    /// Whether week is present.
    pub has_week: bool,
    /// Week of the change.
    pub week: i64,
    /// Whether day is present.
    pub has_day: bool,
    /// Day of the week of the change.
    pub day: i64,
    /// Time system, as GPS or BDT; empty where the record states none.
    pub time_system: [c_char; 8],
}

/// Values of the header of a navigation file. The other records of the header are
/// read with sidereon_rinex_nav_file_header_text, _iono_rows and
/// _time_system_corrections.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRinexNavHeader {
    /// Major version, 2 to 4.
    pub version_major: u8,
    /// Minor version, the two digits after the point: 4 for 3.04.
    pub version_minor: u8,
    /// Character of the file type: N, or G, H, J and L of RINEX 2.
    pub file_type: u32,
    /// Character of the satellite system, as M for a mixed file; 0 where the header
    /// states none.
    pub satellite_system: u32,
    /// The record LEAP SECONDS.
    pub leap_seconds: SidereonRinexNavLeapSeconds,
    /// Ionosphere coefficients of the header records. A set of zeros is present here.
    /// The header has no set of the BeiDou global model.
    pub iono: SidereonIonoCorrections,
    /// Whether the lines of the file end in carriage return and line feed.
    pub crlf: bool,
    /// Whether the last line ends with a line end.
    pub final_newline: bool,
}

/// One record of ionosphere coefficients in a header.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRinexNavIonoRow {
    /// Label: GPSA, GPSB, GAL, QZSA, QZSB, BDSA, BDSB, IRNA or IRNB. The RINEX 2
    /// records ION ALPHA and ION BETA are GPSA and GPSB.
    pub label: [c_char; 8],
    /// Whether each of values is present.
    pub has_value: [bool; 4],
    /// The coefficients.
    pub values: [f64; 4],
    /// Character of the time of transmission, as A; 0 where there is none.
    pub time_mark: u32,
    /// Satellite that sent the coefficients; empty where there is none.
    pub satellite: [c_char; 8],
}

/// One time system correction in a header.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRinexNavTimeSystemCorrection {
    /// Type, as GPUT or GAGP. The RINEX 2 record DELTA-UTC is GPUT.
    pub code: [c_char; 8],
    /// Offset, seconds.
    pub a0_s: f64,
    /// Whether a1_s_s is present.
    pub has_a1_s_s: bool,
    /// Drift, seconds per second.
    pub a1_s_s: f64,
    /// Whether reference_time_s is present.
    pub has_reference_time_s: bool,
    /// Reference time, seconds of the week.
    pub reference_time_s: f64,
    /// Whether reference_week is present.
    pub has_reference_week: bool,
    /// Reference week.
    pub reference_week: f64,
    /// Source, as G10 or EGNOS; empty where there is none.
    pub source: [c_char; 16],
    /// UTC identifier; empty where there is none.
    pub utc_id: [c_char; 8],
}

/// One entry of the body of a navigation file.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRinexNavEntry {
    /// Line of the file, from 1; 0 for an entry made in code.
    pub line: usize,
    /// SidereonRinexNavEntryKind value.
    pub kind: u32,
    /// SidereonRinexNavItem value.
    pub item: u32,
    /// Whether system is present.
    pub has_system: bool,
    /// SidereonGnssSystem value of the satellite.
    pub system: u32,
    /// SidereonNavParseErrorKind value of a malformed block; 0 for other entries.
    pub error_kind: u32,
    /// Number of departures from the format that the reader read through in the
    /// entry. sidereon_rinex_nav_file_departure lists those of the file.
    pub departure_count: usize,
}

/// A RINEX 4 system time offset frame.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRinexNavSystemTimeOffset {
    /// Satellite that sent the parameters; empty where the marker of the frame states only the
    /// system.
    pub satellite: SidereonSatelliteToken,
    /// SidereonGnssSystem value of the marker. It is that of satellite where there is one.
    pub system: u32,
    /// Message token of the frame, as LNAV.
    pub message_token: [c_char; 16],
    /// Reference epoch of the polynomial.
    pub reference_epoch: SidereonNavEpoch,
    /// Type, as GPUT.
    pub offset_code: [c_char; 24],
    /// SBAS identifier; empty where there is none.
    pub sbas_id: [c_char; 24],
    /// UTC identifier, as UTC(USNO); empty where there is none.
    pub utc_id: [c_char; 24],
    /// Transmission time as stated, seconds of the week.
    /// sidereon_rinex_nav_frame_transmission_times tells a stated time from a known
    /// one.
    pub transmission_time_sow: f64,
    /// Offset, seconds.
    pub a0_s: f64,
    /// Whether a1_s_s is present.
    pub has_a1_s_s: bool,
    /// Drift, seconds per second.
    pub a1_s_s: f64,
    /// Whether a2_s_s2 is present.
    pub has_a2_s_s2: bool,
    /// Change of the drift, seconds per second squared.
    pub a2_s_s2: f64,
}

/// A RINEX 4 Earth orientation frame. The three values of a parameter are the value,
/// its rate per day and its rate of change per day squared.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRinexNavEarthOrientation {
    /// Satellite that sent the parameters; empty where the marker of the frame states only the
    /// system.
    pub satellite: SidereonSatelliteToken,
    /// SidereonGnssSystem value of the marker. It is that of satellite where there is one.
    pub system: u32,
    /// Message token of the frame, as CNVX.
    pub message_token: [c_char; 16],
    /// Reference epoch.
    pub reference_epoch: SidereonNavEpoch,
    /// Whether each of xp_arcsec is present.
    pub has_xp: [bool; 3],
    /// Pole x, arcseconds.
    pub xp_arcsec: [f64; 3],
    /// Whether each of yp_arcsec is present.
    pub has_yp: [bool; 3],
    /// Pole y, arcseconds.
    pub yp_arcsec: [f64; 3],
    /// Whether each of dut1_s is present.
    pub has_dut1: [bool; 3],
    /// UT1 minus UTC, seconds.
    pub dut1_s: [f64; 3],
    /// Transmission time as stated, seconds of the week.
    pub transmission_time_sow: f64,
}

/// Model of a RINEX 4 ionosphere frame.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonRinexNavIonosphereModel {
    /// Klobuchar: four alpha, four beta, then the region code of QZSS where the frame
    /// states it as a value. With the message L1NV of NavIC: the issue of data, two that
    /// are blank, four alpha, four beta, then the least and the greatest longitude and the
    /// least and the greatest latitude of the area of the set, degrees.
    Klobuchar = 0,
    /// Galileo NeQuick G: ai0, ai1, ai2, then the disturbance flags where stated.
    NequickG = 1,
    /// BeiDou global ionosphere model: alpha1 to alpha9.
    Bdgim = 2,
}

/// A RINEX 4 ionosphere frame.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRinexNavIonosphereFrame {
    /// Satellite that sent the coefficients; empty where the marker of the frame states only the
    /// system.
    pub satellite: SidereonSatelliteToken,
    /// SidereonGnssSystem value of the marker. It is that of satellite where there is one.
    pub system: u32,
    /// Message token of the frame, as LNAV, D1D2, IFNV, CNVX or L1NV.
    pub message_token: [c_char; 16],
    /// Transmission epoch in the time scale of the system.
    pub transmission_epoch: SidereonNavEpoch,
    /// SidereonRinexNavIonosphereModel value.
    pub model: u32,
    /// Whether each of values is present.
    pub has_value: [bool; 15],
    /// The values in the order that the model gives.
    pub values: [f64; 15],
    /// Whether region_code is present.
    pub has_region_code: bool,
    /// Area that a Klobuchar set of QZSS is for: 0 the wide area, 1 the area around Japan.
    /// A frame states it as the ninth value, or as the subtype WIDE or JAPN of its marker
    /// where there is no ninth value.
    pub region_code: f64,
}

/// What an ionosphere frame of the NavIC L1 message states beside its coefficients.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRinexNavIonosphereArea {
    /// Whether issue_of_data is present.
    pub has_issue_of_data: bool,
    /// Issue of data.
    pub issue_of_data: f64,
    /// Whether area is present.
    pub has_area: bool,
    /// Area that the set is for.
    pub area: SidereonKlobucharArea,
}

/// One region of a NavIC NeQuick-N frame.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRinexNavNequickRegion {
    /// a0 in sfu, a1 in sfu per degree and a2 in sfu per degree squared of the effective
    /// ionisation level a0 + a1 m + a2 m^2 at the modified dip latitude m in degrees.
    pub coefficients: [f64; 3],
    /// Whether disturbance_flag is present.
    pub has_disturbance_flag: bool,
    /// Disturbance flag as stated. 0 warns of a large error of the coefficients.
    pub disturbance_flag: f64,
    /// Least and greatest longitude of the region, degrees.
    pub longitude_deg: [f64; 2],
    /// Least and greatest modified dip latitude of the region, degrees.
    pub modip_deg: [f64; 2],
}

/// A NavIC NeQuick-N ionosphere frame, the subtype NEQN of the message L1NV. No solve uses
/// its model.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRinexNavNavicNequick {
    /// Satellite that sent the parameters; empty where the marker of the frame states only
    /// the system.
    pub satellite: SidereonSatelliteToken,
    /// Transmission epoch in NavIC time.
    pub transmission_epoch: SidereonNavEpoch,
    /// Whether issue_of_data is present.
    pub has_issue_of_data: bool,
    /// Issue of data.
    pub issue_of_data: f64,
    /// The three regions in the order of the frame.
    pub regions: [SidereonRinexNavNequickRegion; 3],
}

fn optional<T: Copy>(present: bool, value: T) -> Option<T> {
    present.then_some(value)
}

/// Text of a fixed field; None for an empty one.
fn optional_token<const N: usize>(
    fn_name: &str,
    arg_name: &str,
    bytes: &[c_char; N],
) -> Result<Option<String>, SidereonStatus> {
    if bytes[0] == 0 {
        return Ok(None);
    }
    fixed_c_token_to_string(fn_name, arg_name, bytes).map(Some)
}

fn character_from_c(
    fn_name: &str,
    arg_name: &str,
    code: u32,
) -> Result<Option<char>, SidereonStatus> {
    if code == 0 {
        return Ok(None);
    }
    match u8::try_from(code) {
        Ok(byte) if byte.is_ascii_graphic() => Ok(Some(char::from(byte))),
        _ => Err(extra_invalid_arg(
            fn_name,
            format!("{arg_name} is no printable ASCII character"),
        )),
    }
}

/// Token of the satellite of a frame, empty where the marker states only the system.
fn frame_satellite_to_c(satellite: Option<GnssSatelliteId>) -> SidereonSatelliteToken {
    satellite.map_or_else(|| satellite_token_from_text(""), satellite_token)
}

/// The satellite of a frame, with the number 0 for the system alone.
fn frame_satellite_from_c(
    fn_name: &str,
    satellite: &SidereonSatelliteToken,
    system: u32,
) -> Result<GnssSatelliteId, SidereonStatus> {
    let system = gnss_system_from_c_code(fn_name, "frame.system", system)?;
    if satellite.bytes[0] == 0 {
        return Ok(GnssSatelliteId { system, prn: 0 });
    }
    let satellite = record_satellite_from_c(fn_name, "frame.satellite.bytes", satellite)?;
    if satellite.system == system {
        Ok(satellite)
    } else {
        Err(extra_invalid_arg(
            fn_name,
            format!("frame.system is not the system of {satellite}"),
        ))
    }
}

fn terms_to_c<const N: usize>(terms: &[Option<f64>; N]) -> ([bool; N], [f64; N]) {
    (
        terms.map(|term| term.is_some()),
        terms.map(|term| term.unwrap_or(0.0)),
    )
}

fn terms_from_c<const N: usize>(present: &[bool; N], values: &[f64; N]) -> [Option<f64>; N] {
    std::array::from_fn(|index| optional(present[index], values[index]))
}

/// Refuse a header that the writer refuses.
fn check_header(fn_name: &str, header: &NavHeader) -> Result<(), SidereonStatus> {
    let header = NavHeader {
        text: Vec::new(),
        ..header.clone()
    };
    encode_nav_file(&NavFile::new(header))
        .map(|_| ())
        .map_err(|error| record_rinex_nav_write_error(fn_name, error))
}

unsafe fn file_text<'a>(
    fn_name: &str,
    data: *const u8,
    data_len: usize,
) -> Result<&'a str, SidereonStatus> {
    let bytes = require_slice(data, data_len, fn_name, "data")?;
    str::from_utf8(bytes).map_err(|_| {
        set_last_error(format!("{fn_name}: data is not valid UTF-8"));
        SidereonStatus::InvalidToken
    })
}

/// Read a whole navigation file of RINEX 2, 3 or 4. A block that does not read does
/// not end the call: it is an entry whose item is Malformed, and what the reader read
/// through is listed by sidereon_rinex_nav_file_departure. Only a file without a
/// version record or without the end of its header is refused.
///
/// Safety: data must point to data_len bytes; out_file must be writable. Release the
/// file with sidereon_rinex_nav_file_free.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rinex_nav_file_parse(
    data: *const u8,
    data_len: usize,
    out_file: *mut *mut SidereonRinexNavFile,
) -> SidereonStatus {
    const OP: &str = "sidereon_rinex_nav_file_parse";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_file, OP, "out_file"));
        *out = ptr::null_mut();
        let text = c_try!(file_text(OP, data, data_len));
        let inner =
            c_try!(parse_nav_file(text).map_err(|error| record_rinex_nav_parse_error(OP, error)));
        write_boxed_handle(out, SidereonRinexNavFile { inner });
        SidereonStatus::Ok
    })
}

/// Make a navigation file without entries: file type N, mixed satellite system,
/// lines that end in a line feed. The version is stated as its number and the two
/// digits after the point, 4 and 2 for 4.02.
///
/// Safety: out_file must be writable. Release the file with
/// sidereon_rinex_nav_file_free.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rinex_nav_file_new(
    version_major: u8,
    version_minor: u8,
    out_file: *mut *mut SidereonRinexNavFile,
) -> SidereonStatus {
    const OP: &str = "sidereon_rinex_nav_file_new";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_file, OP, "out_file"));
        *out = ptr::null_mut();
        let header = NavHeader::new(NavVersion::new(version_major, version_minor));
        c_try!(check_header(OP, &header));
        let inner = NavFile::new(header);
        write_boxed_handle(out, SidereonRinexNavFile { inner });
        SidereonStatus::Ok
    })
}

/// Release a navigation file. Passing NULL is a no-op.
///
/// Safety: file must be NULL or a live handle that was not released.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rinex_nav_file_free(file: *mut SidereonRinexNavFile) {
    ffi_boundary("sidereon_rinex_nav_file_free", (), || free_boxed(file));
}

/// Copy the values of the header.
///
/// Safety: file must be a live handle and out_header must be writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rinex_nav_file_header(
    file: *const SidereonRinexNavFile,
    out_header: *mut SidereonRinexNavHeader,
) -> SidereonStatus {
    const OP: &str = "sidereon_rinex_nav_file_header";
    clear_outputs!([out_header], [file]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_header, OP, "out_header"));
        (*out).iono = empty_iono_corrections();
        let file = &c_try!(require_ref(file, OP, "file")).inner;
        let header = &file.header;
        let leap = header.leap_seconds.as_ref();
        let part = |part: Option<i64>| (part.is_some(), part.unwrap_or(0));
        let (has_delta_future, delta_future) = part(leap.and_then(|leap| leap.delta_future));
        let (has_week, week) = part(leap.and_then(|leap| leap.week));
        let (has_day, day) = part(leap.and_then(|leap| leap.day));
        *out = SidereonRinexNavHeader {
            version_major: header.version.major,
            version_minor: header.version.minor,
            file_type: header.file_type as u32,
            satellite_system: header.satellite_system.map_or(0, |system| system as u32),
            leap_seconds: SidereonRinexNavLeapSeconds {
                present: leap.is_some(),
                current: leap.map_or(0, |leap| leap.current),
                has_delta_future,
                delta_future,
                has_week,
                week,
                has_day,
                day,
                time_system: fixed_c_chars(
                    leap.and_then(|leap| leap.time_system.as_deref())
                        .unwrap_or(""),
                ),
            },
            iono: iono_corrections_to_c(&header.iono),
            crlf: file.crlf,
            final_newline: file.final_newline,
        };
        SidereonStatus::Ok
    })
}

fn iono_sets_from_c(
    fn_name: &str,
    iono: &SidereonIonoCorrections,
) -> Result<IonoCorrections, SidereonStatus> {
    let klobuchar = |set: &SidereonKlobucharAlphaBeta| {
        optional(
            set.present,
            KlobucharAlphaBeta {
                alpha: set.alpha,
                beta: set.beta,
            },
        )
    };
    if iono.has_galileo_disturbance_flags && !iono.galileo.present {
        return Err(extra_invalid_arg(
            fn_name,
            "iono states Galileo disturbance flags without Galileo coefficients",
        ));
    }
    Ok(IonoCorrections {
        gps: klobuchar(&iono.gps),
        beidou: klobuchar(&iono.beidou),
        galileo: optional(
            iono.galileo.present,
            GalileoNequickCoeffs {
                ai0: iono.galileo.ai0,
                ai1: iono.galileo.ai1,
                ai2: iono.galileo.ai2,
            },
        ),
        galileo_disturbance_flags: optional(
            iono.has_galileo_disturbance_flags,
            iono.galileo_disturbance_flags,
        ),
        qzss: klobuchar(&iono.qzss),
        navic: klobuchar(&iono.navic),
        beidou_bdgim: optional(iono.has_beidou_bdgim, iono.beidou_bdgim),
    })
}

/// Set the values of the header. Read the header first and change the values in it;
/// the comments and other records stay.
///
/// The ionosphere records are written from iono when it differs from what the records
/// of the header state, so their times of transmission and satellites are lost then;
/// sidereon_rinex_nav_file_set_iono_rows sets the records themselves. A value that the
/// version has no room for is refused and the file stays as it is. The entries are
/// written in the new version, and sidereon_rinex_nav_file_encode refuses one that it
/// cannot hold.
///
/// Safety: file must be a live handle that no other thread uses; header must point to
/// a header.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rinex_nav_file_set_header(
    file: *mut SidereonRinexNavFile,
    header: *const SidereonRinexNavHeader,
) -> SidereonStatus {
    const OP: &str = "sidereon_rinex_nav_file_set_header";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let file = &mut c_try!(require_mut(file, OP, "file")).inner;
        let stated = c_try!(require_ref(header, OP, "header"));
        let file_type = c_try!(
            c_try!(character_from_c(OP, "header.file_type", stated.file_type))
                .ok_or_else(|| extra_invalid_arg(OP, "header.file_type is required"))
        );
        let leap = &stated.leap_seconds;
        let leap_seconds = if leap.present {
            Some(ObsLeapSeconds {
                current: leap.current,
                delta_future: optional(leap.has_delta_future, leap.delta_future),
                week: optional(leap.has_week, leap.week),
                day: optional(leap.has_day, leap.day),
                time_system: c_try!(optional_token(
                    OP,
                    "header.leap_seconds.time_system",
                    &leap.time_system
                )),
            })
        } else {
            None
        };
        let iono = c_try!(iono_sets_from_c(OP, &stated.iono));
        let mut header = NavHeader {
            version: NavVersion::new(stated.version_major, stated.version_minor),
            file_type,
            satellite_system: c_try!(character_from_c(
                OP,
                "header.satellite_system",
                stated.satellite_system
            )),
            leap_seconds,
            ..file.header.clone()
        };
        if header.iono != iono {
            header.iono = iono;
            header.iono_rows.clear();
        }
        c_try!(check_header(OP, &header));
        file.header = header;
        file.crlf = stated.crlf;
        file.final_newline = stated.final_newline;
        SidereonStatus::Ok
    })
}

fn header_texts(
    fn_name: &str,
    header: &NavHeader,
    kind: u32,
) -> Result<Vec<String>, SidereonStatus> {
    use SidereonRinexNavHeaderText as Text;
    let program = |part: fn(&PgmRunByDate) -> &String| {
        header
            .program
            .as_ref()
            .map(|program| part(program).clone())
            .into_iter()
            .collect()
    };
    Ok(match kind {
        value if value == Text::Program as u32 => program(|program| &program.program),
        value if value == Text::RunBy as u32 => program(|program| &program.run_by),
        value if value == Text::Date as u32 => program(|program| &program.date),
        value if value == Text::Comment as u32 => header.comments.clone(),
        value if value == Text::OtherRecord as u32 => header.other_records.clone(),
        value if value == Text::Line as u32 => header.text.clone(),
        other => {
            return Err(extra_invalid_arg(
                fn_name,
                format!("unknown header text {other}"),
            ))
        }
    })
}

/// Write how many texts of a kind the header has. kind is a
/// SidereonRinexNavHeaderText value.
///
/// Safety: file must be a live handle and out_count must be writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rinex_nav_file_header_text_count(
    file: *const SidereonRinexNavFile,
    kind: u32,
    out_count: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_rinex_nav_file_header_text_count";
    clear_outputs!([out_count], [file]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_count, OP, "out_count"));
        let file = &c_try!(require_ref(file, OP, "file")).inner;
        *out = c_try!(header_texts(OP, &file.header, kind)).len();
        SidereonStatus::Ok
    })
}

/// Copy one text of the header, UTF-8 without a terminator. kind is a
/// SidereonRinexNavHeaderText value.
///
/// Safety: file must be a live handle; out must point to len bytes or be NULL when len
/// is 0; out_written and out_required must point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rinex_nav_file_header_text(
    file: *const SidereonRinexNavFile,
    kind: u32,
    index: usize,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_rinex_nav_file_header_text";
    clear_outputs!([out_written, out_required; out => len], [file]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let file = &c_try!(require_ref(file, OP, "file")).inner;
        let texts = c_try!(header_texts(OP, &file.header, kind));
        let text = c_try!(item_at(OP, &texts, index));
        write_list(OP, text.as_bytes(), out, len, out_written, out_required)
    })
}

/// Set the record PGM / RUN BY / DATE. NULL for all three texts takes the record out;
/// NULL for some of them is refused. A text of more than 20 characters is refused.
///
/// Safety: file must be a live handle that no other thread uses; each text must be
/// NULL or null-terminated UTF-8.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rinex_nav_file_set_program(
    file: *mut SidereonRinexNavFile,
    program: *const c_char,
    run_by: *const c_char,
    date: *const c_char,
) -> SidereonStatus {
    const OP: &str = "sidereon_rinex_nav_file_set_program";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let file = &mut c_try!(require_mut(file, OP, "file")).inner;
        if program.is_null() && run_by.is_null() && date.is_null() {
            file.header.program = None;
            return SidereonStatus::Ok;
        }
        let text = |name: &str, text: *const c_char| {
            parse_c_string_allow_empty(OP, name, text).map(|text| text.trim().to_string())
        };
        let record = PgmRunByDate {
            program: c_try!(text("program", program)),
            run_by: c_try!(text("run_by", run_by)),
            date: c_try!(text("date", date)),
        };
        let header = NavHeader {
            program: Some(record),
            ..file.header.clone()
        };
        c_try!(check_header(OP, &header));
        file.header = header;
        SidereonStatus::Ok
    })
}

/// Set the comments or the other records of the header in the place of those it has.
/// kind is Comment or OtherRecord of SidereonRinexNavHeaderText. NULL with a count of
/// 0 takes them all out; an empty list that is not NULL is refused.
///
/// A comment has at most 60 characters. An other record is a whole line with its label
/// from column 61. A record that the header has a field of its own for is refused, as
/// is a text that the header would not give back as it is.
///
/// Safety: file must be a live handle that no other thread uses; texts must point to
/// count null-terminated UTF-8 texts or be NULL.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rinex_nav_file_set_header_texts(
    file: *mut SidereonRinexNavFile,
    kind: u32,
    texts: *const *const c_char,
    count: usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_rinex_nav_file_set_header_texts";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let file = &mut c_try!(require_mut(file, OP, "file")).inner;
        let texts = c_try!(optional_list(texts, count, OP, "texts")).unwrap_or(&[]);
        let mut stated = Vec::with_capacity(texts.len());
        for &text in texts {
            stated.push(c_try!(parse_c_string_allow_empty(OP, "texts", text)));
        }
        let mut header = file.header.clone();
        if kind == SidereonRinexNavHeaderText::Comment as u32 {
            header.comments = stated
                .iter()
                .map(|text| text.trim_end_matches(' ').to_string())
                .collect();
        } else if kind == SidereonRinexNavHeaderText::OtherRecord as u32 {
            header.other_records = stated;
        } else {
            return extra_invalid_arg(
                OP,
                format!("header text {kind} is not a list that can be set"),
            );
        }
        c_try!(check_header(OP, &header));
        file.header = header;
        SidereonStatus::Ok
    })
}

fn iono_row_to_c(row: &HeaderIonoRow) -> SidereonRinexNavIonoRow {
    let (has_value, values) = terms_to_c(&row.values);
    SidereonRinexNavIonoRow {
        label: fixed_c_chars(&row.label),
        has_value,
        values,
        time_mark: row.time_mark.map_or(0, |mark| mark as u32),
        satellite: fixed_c_chars(row.satellite.as_deref().unwrap_or("")),
    }
}

fn iono_row_from_c(
    fn_name: &str,
    row: &SidereonRinexNavIonoRow,
) -> Result<HeaderIonoRow, SidereonStatus> {
    Ok(HeaderIonoRow {
        label: fixed_c_token_to_string(fn_name, "rows.label", &row.label)?,
        values: terms_from_c(&row.has_value, &row.values),
        time_mark: character_from_c(fn_name, "rows.time_mark", row.time_mark)?,
        satellite: optional_token(fn_name, "rows.satellite", &row.satellite)?,
    })
}

/// Copy the ionosphere records of the header in order, with every repeated label.
///
/// Safety: file must be a live handle; out must point to len entries or be NULL when
/// len is 0; out_written and out_required must point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rinex_nav_file_iono_rows(
    file: *const SidereonRinexNavFile,
    out: *mut SidereonRinexNavIonoRow,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_rinex_nav_file_iono_rows";
    clear_outputs!([out_written, out_required; out => len], [file]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let file = &c_try!(require_ref(file, OP, "file")).inner;
        let rows: Vec<_> = file.header.iono_rows.iter().map(iono_row_to_c).collect();
        write_list(OP, &rows, out, len, out_written, out_required)
    })
}

/// Set the ionosphere records of the header in the place of those it has, and with
/// them the coefficient sets of sidereon_rinex_nav_file_header: a later row of a label
/// replaces an earlier one. A row without a coefficient that its set needs is refused,
/// and so is one that the record or the version of the file cannot hold; the file stays
/// as it is then. NULL with a count of 0 takes the records all out; an empty list that is
/// not NULL is refused.
///
/// Safety: file must be a live handle that no other thread uses; rows must point to
/// count rows or be NULL.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rinex_nav_file_set_iono_rows(
    file: *mut SidereonRinexNavFile,
    rows: *const SidereonRinexNavIonoRow,
    count: usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_rinex_nav_file_set_iono_rows";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let file = &mut c_try!(require_mut(file, OP, "file")).inner;
        let rows = c_try!(optional_list(rows, count, OP, "rows")).unwrap_or(&[]);
        let mut stated = Vec::with_capacity(rows.len());
        for row in rows {
            stated.push(c_try!(iono_row_from_c(OP, row)));
        }
        let mut header = file.header.clone();
        c_try!(header.set_iono_rows(stated).map_err(|error| {
            record_engine_error(
                SidereonEngineErrorFamily::Facade,
                OP,
                core_error_value(&error),
            );
            extra_invalid_arg(OP, error)
        }));
        c_try!(check_header(OP, &header));
        file.header = header;
        SidereonStatus::Ok
    })
}

fn time_correction_to_c(correction: &TimeSystemCorrection) -> SidereonRinexNavTimeSystemCorrection {
    SidereonRinexNavTimeSystemCorrection {
        code: fixed_c_chars(&correction.code),
        a0_s: correction.a0_s,
        has_a1_s_s: correction.a1_s_s.is_some(),
        a1_s_s: correction.a1_s_s.unwrap_or(0.0),
        has_reference_time_s: correction.reference_time_s.is_some(),
        reference_time_s: correction.reference_time_s.unwrap_or(0.0),
        has_reference_week: correction.reference_week.is_some(),
        reference_week: correction.reference_week.unwrap_or(0.0),
        source: fixed_c_chars(correction.source.as_deref().unwrap_or("")),
        utc_id: fixed_c_chars(correction.utc_id.as_deref().unwrap_or("")),
    }
}

/// Copy the time system corrections of the header in order.
///
/// Safety: as for sidereon_rinex_nav_file_iono_rows.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rinex_nav_file_time_system_corrections(
    file: *const SidereonRinexNavFile,
    out: *mut SidereonRinexNavTimeSystemCorrection,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_rinex_nav_file_time_system_corrections";
    clear_outputs!([out_written, out_required; out => len], [file]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let file = &c_try!(require_ref(file, OP, "file")).inner;
        let rows: Vec<_> = file
            .header
            .time_system_corrections
            .iter()
            .map(time_correction_to_c)
            .collect();
        write_list(OP, &rows, out, len, out_written, out_required)
    })
}

/// Set the time system corrections of the header in the place of those it has. NULL
/// with a count of 0 takes them all out; an empty list that is not NULL is refused.
///
/// Safety: file must be a live handle that no other thread uses; corrections must
/// point to count corrections or be NULL.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rinex_nav_file_set_time_system_corrections(
    file: *mut SidereonRinexNavFile,
    corrections: *const SidereonRinexNavTimeSystemCorrection,
    count: usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_rinex_nav_file_set_time_system_corrections";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let file = &mut c_try!(require_mut(file, OP, "file")).inner;
        let corrections =
            c_try!(optional_list(corrections, count, OP, "corrections")).unwrap_or(&[]);
        let mut stated = Vec::with_capacity(corrections.len());
        for row in corrections {
            stated.push(TimeSystemCorrection {
                code: c_try!(fixed_c_token_to_string(OP, "corrections.code", &row.code)),
                a0_s: row.a0_s,
                a1_s_s: optional(row.has_a1_s_s, row.a1_s_s),
                reference_time_s: optional(row.has_reference_time_s, row.reference_time_s),
                reference_week: optional(row.has_reference_week, row.reference_week),
                source: c_try!(optional_token(OP, "corrections.source", &row.source)),
                utc_id: c_try!(optional_token(OP, "corrections.utc_id", &row.utc_id)),
            });
        }
        let header = NavHeader {
            time_system_corrections: stated,
            ..file.header.clone()
        };
        c_try!(check_header(OP, &header));
        file.header = header;
        SidereonStatus::Ok
    })
}

fn item_kind(entry: &NavEntry) -> SidereonRinexNavItem {
    use SidereonRinexNavItem as Item;
    match &entry.item {
        NavItem::Ephemeris(_) => Item::BroadcastRecord,
        NavItem::Glonass(_) => Item::GlonassRecord,
        NavItem::Sbas(_) => Item::SbasRecord,
        NavItem::SystemTimeOffset(_) => Item::SystemTimeOffset,
        NavItem::EarthOrientation(_) => Item::EarthOrientation,
        NavItem::Ionosphere(_) => Item::IonosphereFrame,
        NavItem::Undecoded(block) => match &block.reason {
            UndecodedReason::Malformed(_) => Item::Malformed,
            UndecodedReason::Stray => Item::Stray,
            UndecodedReason::NotDecoded => {
                match (entry.modern_ephemeris(), entry.navic_nequick()) {
                    (Ok(Some(_)), _) => Item::ModernRecord,
                    (_, Ok(Some(_))) => Item::NavicNequick,
                    (Ok(None), Ok(None)) => Item::NotDecoded,
                    _ => Item::Malformed,
                }
            }
        },
    }
}

fn entry_error(entry: &NavEntry) -> Option<NavParseError> {
    match &entry.item {
        NavItem::Undecoded(block) => match &block.reason {
            UndecodedReason::Malformed(error) => Some(error.clone()),
            _ => (entry.modern_ephemeris().err()).or_else(|| entry.navic_nequick().err()),
        },
        _ => None,
    }
}

/// Write the number of entries of the file.
///
/// Safety: file must be a live handle and out_count must be writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rinex_nav_file_entry_count(
    file: *const SidereonRinexNavFile,
    out_count: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_rinex_nav_file_entry_count";
    clear_outputs!([out_count], [file]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_count, OP, "out_count"));
        *out = c_try!(require_ref(file, OP, "file")).inner.entries.len();
        SidereonStatus::Ok
    })
}

/// Describe one entry of the file, by its place in the file.
///
/// Safety: file must be a live handle and out_entry must be writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rinex_nav_file_entry(
    file: *const SidereonRinexNavFile,
    index: usize,
    out_entry: *mut SidereonRinexNavEntry,
) -> SidereonStatus {
    const OP: &str = "sidereon_rinex_nav_file_entry";
    clear_outputs!([out_entry], [file]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_entry, OP, "out_entry"));
        let file = &c_try!(require_ref(file, OP, "file")).inner;
        let entry = c_try!(item_at(OP, &file.entries, index));
        let kind = match entry.kind {
            NavEntryKind::Ephemeris => SidereonRinexNavEntryKind::Ephemeris,
            NavEntryKind::SystemTimeOffset => SidereonRinexNavEntryKind::SystemTimeOffset,
            NavEntryKind::EarthOrientation => SidereonRinexNavEntryKind::EarthOrientation,
            NavEntryKind::Ionosphere => SidereonRinexNavEntryKind::Ionosphere,
            NavEntryKind::Stray => SidereonRinexNavEntryKind::Stray,
        };
        *out = SidereonRinexNavEntry {
            line: entry.line,
            kind: kind as u32,
            item: item_kind(entry) as u32,
            has_system: entry.system.is_some(),
            system: entry
                .system
                .map_or(0, |system| gnss_system_to_c(system) as u32),
            error_kind: entry_error(entry).map_or(0, |error| nav_parse_error_kind(&error) as u32),
            departure_count: entry.departures.len(),
        };
        SidereonStatus::Ok
    })
}

/// Copy a text of an entry, UTF-8 without a terminator. kind is a
/// SidereonRinexNavEntryText value. *out_present is false where the entry has no such
/// text.
///
/// Safety: file must be a live handle; out_present must be writable; out must point to
/// len bytes or be NULL when len is 0; out_written and out_required must point to
/// size_t values.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_rinex_nav_file_entry_text(
    file: *const SidereonRinexNavFile,
    index: usize,
    kind: u32,
    out_present: *mut bool,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    use SidereonRinexNavEntryText as Text;
    const OP: &str = "sidereon_rinex_nav_file_entry_text";
    clear_outputs!([out_present, out_written, out_required; out => len], [file]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let present = c_try!(require_out(out_present, OP, "out_present"));
        c_try!(init_copy_counts(OP, out_written, out_required));
        let file = &c_try!(require_ref(file, OP, "file")).inner;
        let entry = c_try!(item_at(OP, &file.entries, index));
        let marker = |satellite: Option<GnssSatelliteId>, system: GnssSystem| {
            satellite.map_or_else(|| system.letter().to_string(), |id| id.to_string())
        };
        let (satellite, message) = match &entry.item {
            NavItem::Ephemeris(record) => (record.satellite_id.to_string(), None),
            NavItem::Glonass(record) => (record.satellite_id.to_string(), None),
            NavItem::Sbas(record) => (record.satellite_id.to_string(), None),
            NavItem::SystemTimeOffset(frame) => (
                marker(frame.satellite(), frame.satellite_id.system),
                Some(frame.message_token.clone()),
            ),
            NavItem::EarthOrientation(frame) => (
                marker(frame.satellite(), frame.satellite_id.system),
                Some(frame.message_token.clone()),
            ),
            NavItem::Ionosphere(frame) => (
                marker(frame.satellite(), frame.satellite_id.system),
                Some(frame.message_token.clone()),
            ),
            NavItem::Undecoded(block) => (block.satellite.clone(), block.message_token.clone()),
        };
        let text = match kind {
            value if value == Text::Lines as u32 => (!entry.text.is_empty()).then(|| {
                entry
                    .text
                    .iter()
                    .flat_map(|line| [line.as_str(), "\n"])
                    .collect()
            }),
            value if value == Text::Satellite as u32 => {
                (!satellite.is_empty()).then_some(satellite)
            }
            value if value == Text::MessageToken as u32 => message,
            value if value == Text::Error as u32 => {
                entry_error(entry).map(|error| error.to_string())
            }
            other => return extra_invalid_arg(OP, format!("unknown entry text {other}")),
        };
        let is_present = text.is_some();
        let text: String = text.unwrap_or_default();
        let status = write_list(OP, text.as_bytes(), out, len, out_written, out_required);
        *present = is_present && status == SidereonStatus::Ok;
        status
    })
}

unsafe fn entry_of<'a>(
    fn_name: &str,
    file: *const SidereonRinexNavFile,
    index: usize,
) -> Result<&'a NavEntry, SidereonStatus> {
    let file = require_ref(file, fn_name, "file")?;
    item_at(fn_name, &file.inner.entries, index)
}

fn other_item(fn_name: &str, index: usize, what: &str) -> SidereonStatus {
    extra_invalid_arg(fn_name, format!("entry {index} is no {what}"))
}

/// Copy the GPS, QZSS, Galileo, BeiDou or NavIC record of an entry. An entry that
/// holds something else is refused.
///
/// Safety: file must be a live handle and out_record must be writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rinex_nav_file_broadcast_record(
    file: *const SidereonRinexNavFile,
    index: usize,
    out_record: *mut SidereonBroadcastRecord,
) -> SidereonStatus {
    const OP: &str = "sidereon_rinex_nav_file_broadcast_record";
    clear_outputs!([out_record], [file]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_record, OP, "out_record"));
        *out = empty_broadcast_record();
        let NavItem::Ephemeris(record) = &c_try!(entry_of(OP, file, index)).item else {
            return other_item(OP, index, "broadcast record");
        };
        *out = broadcast_record_to_c_full(record);
        SidereonStatus::Ok
    })
}

/// Copy the GLONASS record of an entry. An entry that holds something else is refused.
///
/// Safety: file must be a live handle and out_record must be writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rinex_nav_file_glonass_record(
    file: *const SidereonRinexNavFile,
    index: usize,
    out_record: *mut SidereonGlonassRecord,
) -> SidereonStatus {
    const OP: &str = "sidereon_rinex_nav_file_glonass_record";
    clear_outputs!([out_record], [file]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_record, OP, "out_record"));
        *out = empty_glonass_record();
        let NavItem::Glonass(record) = &c_try!(entry_of(OP, file, index)).item else {
            return other_item(OP, index, "GLONASS record");
        };
        *out = glonass_record_to_c(record);
        SidereonStatus::Ok
    })
}

/// Copy the SBAS record of an entry. An entry that holds something else is refused.
///
/// Safety: file must be a live handle and out_record must be writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rinex_nav_file_sbas_record(
    file: *const SidereonRinexNavFile,
    index: usize,
    out_record: *mut SidereonSbasRecord,
) -> SidereonStatus {
    const OP: &str = "sidereon_rinex_nav_file_sbas_record";
    clear_outputs!([out_record], [file]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_record, OP, "out_record"));
        let NavItem::Sbas(record) = &c_try!(entry_of(OP, file, index)).item else {
            return other_item(OP, index, "SBAS record");
        };
        *out = sbas_record_to_c(record);
        SidereonStatus::Ok
    })
}

/// Copy the BeiDou CNAV or NavIC L1 record of an entry. An entry that holds something
/// else is refused.
///
/// Safety: file must be a live handle and out_record must be writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rinex_nav_file_modern_record(
    file: *const SidereonRinexNavFile,
    index: usize,
    out_record: *mut SidereonModernBroadcastRecord,
) -> SidereonStatus {
    const OP: &str = "sidereon_rinex_nav_file_modern_record";
    clear_outputs!([out_record], [file]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_record, OP, "out_record"));
        *out = empty_modern_broadcast_record();
        let entry = c_try!(entry_of(OP, file, index));
        let Some(record) = c_try!(entry
            .modern_ephemeris()
            .map_err(|error| record_rinex_nav_parse_error(OP, error)))
        else {
            return other_item(OP, index, "BeiDou CNAV or NavIC L1 record");
        };
        *out = modern_record_to_c(&record);
        SidereonStatus::Ok
    })
}

/// Copy the system time offset frame of an entry. An entry that holds something else
/// is refused.
///
/// Safety: file must be a live handle and out_frame must be writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rinex_nav_file_system_time_offset(
    file: *const SidereonRinexNavFile,
    index: usize,
    out_frame: *mut SidereonRinexNavSystemTimeOffset,
) -> SidereonStatus {
    const OP: &str = "sidereon_rinex_nav_file_system_time_offset";
    clear_outputs!([out_frame], [file]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_frame, OP, "out_frame"));
        let NavItem::SystemTimeOffset(frame) = &c_try!(entry_of(OP, file, index)).item else {
            return other_item(OP, index, "system time offset frame");
        };
        *out = SidereonRinexNavSystemTimeOffset {
            satellite: frame_satellite_to_c(frame.satellite()),
            system: gnss_system_to_c(frame.satellite_id.system) as u32,
            message_token: fixed_c_chars(&frame.message_token),
            reference_epoch: nav_epoch_to_c(&frame.reference_epoch),
            offset_code: fixed_c_chars(&frame.offset_code),
            sbas_id: fixed_c_chars(frame.sbas_id.as_deref().unwrap_or("")),
            utc_id: fixed_c_chars(frame.utc_id.as_deref().unwrap_or("")),
            transmission_time_sow: frame.transmission_time_sow,
            a0_s: frame.a0_s,
            has_a1_s_s: frame.a1_s_s.is_some(),
            a1_s_s: frame.a1_s_s.unwrap_or(0.0),
            has_a2_s_s2: frame.a2_s_s2.is_some(),
            a2_s_s2: frame.a2_s_s2.unwrap_or(0.0),
        };
        SidereonStatus::Ok
    })
}

/// Copy the Earth orientation frame of an entry. An entry that holds something else is
/// refused.
///
/// Safety: file must be a live handle and out_frame must be writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rinex_nav_file_earth_orientation(
    file: *const SidereonRinexNavFile,
    index: usize,
    out_frame: *mut SidereonRinexNavEarthOrientation,
) -> SidereonStatus {
    const OP: &str = "sidereon_rinex_nav_file_earth_orientation";
    clear_outputs!([out_frame], [file]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_frame, OP, "out_frame"));
        let NavItem::EarthOrientation(frame) = &c_try!(entry_of(OP, file, index)).item else {
            return other_item(OP, index, "Earth orientation frame");
        };
        let (has_xp, xp_arcsec) = terms_to_c(&frame.xp);
        let (has_yp, yp_arcsec) = terms_to_c(&frame.yp);
        let (has_dut1, dut1_s) = terms_to_c(&frame.dut1);
        *out = SidereonRinexNavEarthOrientation {
            satellite: frame_satellite_to_c(frame.satellite()),
            system: gnss_system_to_c(frame.satellite_id.system) as u32,
            message_token: fixed_c_chars(&frame.message_token),
            reference_epoch: nav_epoch_to_c(&frame.reference_epoch),
            has_xp,
            xp_arcsec,
            has_yp,
            yp_arcsec,
            has_dut1,
            dut1_s,
            transmission_time_sow: frame.transmission_time_sow,
        };
        SidereonStatus::Ok
    })
}

fn ionosphere_model_code(model: &IonosphereModel) -> u32 {
    let kind = match model {
        IonosphereModel::Klobuchar { .. } => SidereonRinexNavIonosphereModel::Klobuchar,
        IonosphereModel::NequickG { .. } => SidereonRinexNavIonosphereModel::NequickG,
        IonosphereModel::Bdgim(_) => SidereonRinexNavIonosphereModel::Bdgim,
    };
    kind as u32
}

/// Copy the ionosphere frame of an entry. An entry that holds something else is
/// refused.
///
/// Safety: file must be a live handle and out_frame must be writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rinex_nav_file_ionosphere_frame(
    file: *const SidereonRinexNavFile,
    index: usize,
    out_frame: *mut SidereonRinexNavIonosphereFrame,
) -> SidereonStatus {
    const OP: &str = "sidereon_rinex_nav_file_ionosphere_frame";
    clear_outputs!([out_frame], [file]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_frame, OP, "out_frame"));
        let NavItem::Ionosphere(frame) = &c_try!(entry_of(OP, file, index)).item else {
            return other_item(OP, index, "ionosphere frame");
        };
        // The reader keeps at most the fifteen values that the longest model has.
        let terms: [Option<f64>; 15] =
            std::array::from_fn(|place| frame.values.get(place).copied().flatten());
        let (has_value, values) = terms_to_c(&terms);
        let region_code = match frame.model {
            IonosphereModel::Klobuchar { region_code, .. } => region_code,
            _ => None,
        };
        *out = SidereonRinexNavIonosphereFrame {
            satellite: frame_satellite_to_c(frame.satellite()),
            system: gnss_system_to_c(frame.satellite_id.system) as u32,
            message_token: fixed_c_chars(&frame.message_token),
            transmission_epoch: nav_epoch_to_c(&frame.transmission_epoch),
            model: ionosphere_model_code(&frame.model),
            has_value,
            values,
            has_region_code: region_code.is_some(),
            region_code: region_code.unwrap_or(0.0),
        };
        SidereonStatus::Ok
    })
}

/// Read the issue of data and the area that the ionosphere frame of an entry states. Only
/// a Klobuchar frame of the NavIC message L1NV has them; both are absent for the other
/// ionosphere frames, and the area where one of its limits is blank. An entry that holds
/// something else is refused.
///
/// Safety: file must be a live handle and out_area must be writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rinex_nav_file_ionosphere_area(
    file: *const SidereonRinexNavFile,
    index: usize,
    out_area: *mut SidereonRinexNavIonosphereArea,
) -> SidereonStatus {
    const OP: &str = "sidereon_rinex_nav_file_ionosphere_area";
    clear_outputs!([out_area], [file]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_area, OP, "out_area"));
        let NavItem::Ionosphere(frame) = &c_try!(entry_of(OP, file, index)).item else {
            return other_item(OP, index, "ionosphere frame");
        };
        let (issue_of_data, area) = (frame.issue_of_data(), frame.area());
        *out = SidereonRinexNavIonosphereArea {
            has_issue_of_data: issue_of_data.is_some(),
            issue_of_data: issue_of_data.unwrap_or(0.0),
            has_area: area.is_some(),
            area: area.map_or_else(empty_klobuchar_area, klobuchar_area_to_c),
        };
        SidereonStatus::Ok
    })
}

/// Copy the NavIC NeQuick-N ionosphere frame of an entry. An entry that holds something
/// else is refused.
///
/// Safety: file must be a live handle and out_frame must be writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rinex_nav_file_navic_nequick(
    file: *const SidereonRinexNavFile,
    index: usize,
    out_frame: *mut SidereonRinexNavNavicNequick,
) -> SidereonStatus {
    const OP: &str = "sidereon_rinex_nav_file_navic_nequick";
    clear_outputs!([out_frame], [file]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_frame, OP, "out_frame"));
        let entry = c_try!(entry_of(OP, file, index));
        let Some(frame) = c_try!(entry
            .navic_nequick()
            .map_err(|error| record_rinex_nav_parse_error(OP, error)))
        else {
            return other_item(OP, index, "NavIC NeQuick-N frame");
        };
        *out = SidereonRinexNavNavicNequick {
            satellite: frame_satellite_to_c(frame.satellite),
            transmission_epoch: nav_epoch_to_c(&frame.transmission_epoch),
            has_issue_of_data: frame.issue_of_data.is_some(),
            issue_of_data: frame.issue_of_data.unwrap_or(0.0),
            regions: frame.regions.map(|region| SidereonRinexNavNequickRegion {
                coefficients: region.coefficients,
                has_disturbance_flag: region.disturbance_flag.is_some(),
                disturbance_flag: region.disturbance_flag.unwrap_or(0.0),
                longitude_deg: region.longitude_deg,
                modip_deg: region.modip_deg,
            }),
        };
        SidereonStatus::Ok
    })
}

/// Write how many departures from the format the reader read through: those of the
/// header, which come first in the list, and all of them.
///
/// Safety: file must be a live handle; out_header_count and out_count must be
/// writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rinex_nav_file_departure_count(
    file: *const SidereonRinexNavFile,
    out_header_count: *mut usize,
    out_count: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_rinex_nav_file_departure_count";
    clear_outputs!([out_header_count, out_count], [file]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let header = c_try!(require_out(out_header_count, OP, "out_header_count"));
        let all = c_try!(require_out(out_count, OP, "out_count"));
        let file = &c_try!(require_ref(file, OP, "file")).inner;
        *header = file.header_departures().len();
        *all = file.departures().len();
        SidereonStatus::Ok
    })
}

/// Copy one departure from the format that the reader read through.
///
/// Safety: file must be a live handle and out_departure must be writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rinex_nav_file_departure(
    file: *const SidereonRinexNavFile,
    index: usize,
    out_departure: *mut SidereonNavDeparture,
) -> SidereonStatus {
    const OP: &str = "sidereon_rinex_nav_file_departure";
    clear_outputs!([out_departure], [file]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_departure, OP, "out_departure"));
        let departures = c_try!(require_ref(file, OP, "file")).inner.departures();
        *out = departure_to_c(c_try!(item_at(OP, &departures, index)));
        SidereonStatus::Ok
    })
}

/// Copy the text of a departure, UTF-8 without a terminator.
///
/// Safety: file must be a live handle; out must point to len bytes or be NULL when len
/// is 0; out_written and out_required must point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rinex_nav_file_departure_message(
    file: *const SidereonRinexNavFile,
    index: usize,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_rinex_nav_file_departure_message";
    clear_outputs!([out_written, out_required; out => len], [file]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let departures = c_try!(require_ref(file, OP, "file")).inner.departures();
        let message = c_try!(item_at(OP, &departures, index)).error.to_string();
        write_list(OP, message.as_bytes(), out, len, out_written, out_required)
    })
}

/// Append an entry that the writer can write in this file.
unsafe fn push_entry(
    fn_name: &str,
    file: *mut SidereonRinexNavFile,
    entry: impl FnOnce() -> Result<NavEntry, SidereonStatus>,
) -> SidereonStatus {
    engine_error_operation_boundary(fn_name, SidereonStatus::Panic, || {
        let file = &mut c_try!(require_mut(file, fn_name, "file")).inner;
        let entry = c_try!(entry());
        c_try!(file
            .check_entry(&entry)
            .map_err(|error| record_rinex_nav_write_error(fn_name, error)));
        file.entries.push(entry);
        SidereonStatus::Ok
    })
}

/// Append a GPS, QZSS, Galileo, BeiDou or NavIC record. The version of the file must
/// have the message of the record: CNAV and CNAV2 of GPS and QZSS need RINEX 4.
///
/// A field that states a value which the version has no place for, or would state
/// differently, is refused with its name, and nothing is appended: a Galileo group delay
/// of a GPS record, or a toc with a fraction of a second. To write the record without that
/// value, clear the field. Coefficients are rounded to the digits of their column.
///
/// Safety: file must be a live handle that no other thread uses; record must point to
/// a record.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rinex_nav_file_push_broadcast_record(
    file: *mut SidereonRinexNavFile,
    record: *const SidereonBroadcastRecord,
) -> SidereonStatus {
    const OP: &str = "sidereon_rinex_nav_file_push_broadcast_record";
    push_entry(OP, file, || {
        let record = broadcast_record_from_c(OP, require_ref(record, OP, "record")?)?;
        Ok(NavEntry::new(NavItem::Ephemeris(record)))
    })
}

/// Append a GLONASS record. The status flags, the L1-L2 delay, the URAI and the health
/// flags need RINEX 3.05 or later: in an earlier version a record that states one of them
/// is refused with the name of the field. Clear the field to write the record without it.
///
/// Safety: file must be a live handle that no other thread uses; record must point to
/// a record.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rinex_nav_file_push_glonass_record(
    file: *mut SidereonRinexNavFile,
    record: *const SidereonGlonassRecord,
) -> SidereonStatus {
    const OP: &str = "sidereon_rinex_nav_file_push_glonass_record";
    push_entry(OP, file, || {
        let record = glonass_record_from_c(OP, require_ref(record, OP, "record")?)?;
        Ok(NavEntry::new(NavItem::Glonass(record)))
    })
}

/// Append an SBAS record. A field that the version of the file has no place for is refused
/// as by sidereon_rinex_nav_file_push_broadcast_record.
///
/// Safety: file must be a live handle that no other thread uses; record must point to
/// a record.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rinex_nav_file_push_sbas_record(
    file: *mut SidereonRinexNavFile,
    record: *const SidereonSbasRecord,
) -> SidereonStatus {
    const OP: &str = "sidereon_rinex_nav_file_push_sbas_record";
    push_entry(OP, file, || {
        let record = sbas_record_from_c(OP, require_ref(record, OP, "record")?)?;
        Ok(NavEntry::new(NavItem::Sbas(record)))
    })
}

/// Append a BeiDou CNAV or NavIC L1 record. The file must be RINEX 4.
///
/// Safety: file must be a live handle that no other thread uses; record must point to
/// a record.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rinex_nav_file_push_modern_record(
    file: *mut SidereonRinexNavFile,
    record: *const SidereonModernBroadcastRecord,
) -> SidereonStatus {
    const OP: &str = "sidereon_rinex_nav_file_push_modern_record";
    push_entry(OP, file, || {
        let record = modern_record_from_c_raw(OP, require_ref(record, OP, "record")?)?;
        NavEntry::from_modern_ephemeris(&record)
            .map_err(|error| record_rinex_nav_write_error(OP, error))
    })
}

/// Append a system time offset frame. The file must be RINEX 4.
///
/// Safety: file must be a live handle that no other thread uses; frame must point to a
/// frame.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rinex_nav_file_push_system_time_offset(
    file: *mut SidereonRinexNavFile,
    frame: *const SidereonRinexNavSystemTimeOffset,
) -> SidereonStatus {
    const OP: &str = "sidereon_rinex_nav_file_push_system_time_offset";
    push_entry(OP, file, || {
        let frame = require_ref(frame, OP, "frame")?;
        Ok(NavEntry::new(NavItem::SystemTimeOffset(SystemTimeOffset {
            satellite_id: frame_satellite_from_c(OP, &frame.satellite, frame.system)?,
            message_token: fixed_c_token_to_string(
                OP,
                "frame.message_token",
                &frame.message_token,
            )?,
            reference_epoch: nav_epoch_from_c(OP, "frame.reference_epoch", &frame.reference_epoch)?,
            offset_code: fixed_c_token_to_string(OP, "frame.offset_code", &frame.offset_code)?,
            sbas_id: optional_token(OP, "frame.sbas_id", &frame.sbas_id)?,
            utc_id: optional_token(OP, "frame.utc_id", &frame.utc_id)?,
            transmission_time_sow: frame.transmission_time_sow,
            a0_s: frame.a0_s,
            a1_s_s: optional(frame.has_a1_s_s, frame.a1_s_s),
            a2_s_s2: optional(frame.has_a2_s_s2, frame.a2_s_s2),
        })))
    })
}

/// Append an Earth orientation frame. The file must be RINEX 4.
///
/// Safety: file must be a live handle that no other thread uses; frame must point to a
/// frame.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rinex_nav_file_push_earth_orientation(
    file: *mut SidereonRinexNavFile,
    frame: *const SidereonRinexNavEarthOrientation,
) -> SidereonStatus {
    const OP: &str = "sidereon_rinex_nav_file_push_earth_orientation";
    push_entry(OP, file, || {
        let frame = require_ref(frame, OP, "frame")?;
        Ok(NavEntry::new(NavItem::EarthOrientation(EarthOrientation {
            satellite_id: frame_satellite_from_c(OP, &frame.satellite, frame.system)?,
            message_token: fixed_c_token_to_string(
                OP,
                "frame.message_token",
                &frame.message_token,
            )?,
            reference_epoch: nav_epoch_from_c(OP, "frame.reference_epoch", &frame.reference_epoch)?,
            xp: terms_from_c(&frame.has_xp, &frame.xp_arcsec),
            yp: terms_from_c(&frame.has_yp, &frame.yp_arcsec),
            transmission_time_sow: frame.transmission_time_sow,
            dut1: terms_from_c(&frame.has_dut1, &frame.dut1_s),
        })))
    })
}

/// The model of a frame from its values, in the order of
/// SidereonRinexNavIonosphereModel.
fn ionosphere_model(
    fn_name: &str,
    model: u32,
    navic_l1: bool,
    region_code: Option<f64>,
    values: &[Option<f64>; 15],
) -> Result<IonosphereModel, SidereonStatus> {
    use SidereonRinexNavIonosphereModel as Model;
    let need = |place: usize| {
        values[place].ok_or_else(|| {
            extra_invalid_arg(fn_name, format!("the model needs frame.values[{place}]"))
        })
    };
    let four = |first: usize| {
        Ok([
            need(first)?,
            need(first + 1)?,
            need(first + 2)?,
            need(first + 3)?,
        ])
    };
    match model {
        value if value == Model::Klobuchar as u32 => {
            let first = if navic_l1 { 3 } else { 0 };
            Ok(IonosphereModel::Klobuchar {
                coefficients: KlobucharAlphaBeta {
                    alpha: four(first)?,
                    beta: four(first + 4)?,
                },
                region_code: region_code.or(values[8].filter(|_| !navic_l1)),
            })
        }
        value if value == Model::NequickG as u32 => Ok(IonosphereModel::NequickG {
            coefficients: GalileoNequickCoeffs {
                ai0: need(0)?,
                ai1: need(1)?,
                ai2: need(2)?,
            },
            disturbance_flags: values[3],
        }),
        value if value == Model::Bdgim as u32 => {
            let mut coefficients = [0.0; 9];
            for (place, coefficient) in coefficients.iter_mut().enumerate() {
                *coefficient = need(place)?;
            }
            Ok(IonosphereModel::Bdgim(coefficients))
        }
        other => Err(extra_invalid_arg(
            fn_name,
            format!("unknown ionosphere model {other}"),
        )),
    }
}

/// Append an ionosphere frame. The file must be RINEX 4, and the satellite system and
/// message token must be those that carry the model: Klobuchar in LNAV and CNVX of GPS
/// and QZSS, D1D2 of BeiDou and LNAV and L1NV of NavIC, NeQuick G in IFNV of Galileo, and
/// the BeiDou global model in CNVX of BeiDou. A value that the frame has no place for is
/// refused.
///
/// Safety: file must be a live handle that no other thread uses; frame must point to a
/// frame.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rinex_nav_file_push_ionosphere_frame(
    file: *mut SidereonRinexNavFile,
    frame: *const SidereonRinexNavIonosphereFrame,
) -> SidereonStatus {
    const OP: &str = "sidereon_rinex_nav_file_push_ionosphere_frame";
    push_entry(OP, file, || {
        let frame = require_ref(frame, OP, "frame")?;
        let satellite_id = frame_satellite_from_c(OP, &frame.satellite, frame.system)?;
        let message_token =
            fixed_c_token_to_string(OP, "frame.message_token", &frame.message_token)?;
        let navic_l1 = satellite_id.system == GnssSystem::Navic && message_token == "L1NV";
        let terms = terms_from_c(&frame.has_value, &frame.values);
        let count = terms
            .iter()
            .rposition(Option::is_some)
            .map_or(0, |last| last + 1);
        Ok(NavEntry::new(NavItem::Ionosphere(IonosphereFrame {
            satellite_id,
            message_token,
            transmission_epoch: nav_epoch_from_c(
                OP,
                "frame.transmission_epoch",
                &frame.transmission_epoch,
            )?,
            values: terms[..count].to_vec(),
            model: ionosphere_model(
                OP,
                frame.model,
                navic_l1,
                optional(frame.has_region_code, frame.region_code),
                &terms,
            )?,
        })))
    })
}

/// Append a NavIC NeQuick-N ionosphere frame. The file must be RINEX 4.
///
/// Safety: file must be a live handle that no other thread uses; frame must point to a
/// frame.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rinex_nav_file_push_navic_nequick(
    file: *mut SidereonRinexNavFile,
    frame: *const SidereonRinexNavNavicNequick,
) -> SidereonStatus {
    const OP: &str = "sidereon_rinex_nav_file_push_navic_nequick";
    push_entry(OP, file, || {
        let frame = require_ref(frame, OP, "frame")?;
        let epoch = nav_epoch_from_c(OP, "frame.transmission_epoch", &frame.transmission_epoch)?;
        let regions = frame.regions.map(|region| {
            let mut stated = NavicNequickRegion::new(
                region.coefficients,
                region.longitude_deg,
                region.modip_deg,
            );
            stated.disturbance_flag =
                optional(region.has_disturbance_flag, region.disturbance_flag);
            stated
        });
        let mut stated = NavicNequick::new(epoch, regions);
        stated.issue_of_data = optional(frame.has_issue_of_data, frame.issue_of_data);
        if frame.satellite.bytes[0] != 0 {
            stated.satellite = Some(record_satellite_from_c(
                OP,
                "frame.satellite.bytes",
                &frame.satellite,
            )?);
        }
        NavEntry::from_navic_nequick(&stated)
            .map_err(|error| record_rinex_nav_write_error(OP, error))
    })
}

/// Append a copy of an entry of another file, or of the file itself, with its text. It
/// is how a block that is kept as text gets into a file: read the text with
/// sidereon_rinex_nav_file_parse and copy its entry. The version of the file must hold
/// it.
///
/// Safety: file must be a live handle that no other thread uses; source must be a live
/// handle and may be file.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rinex_nav_file_push_copy(
    file: *mut SidereonRinexNavFile,
    source: *const SidereonRinexNavFile,
    index: usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_rinex_nav_file_push_copy";
    // Copied before `file` is borrowed, since both may be the same handle.
    let entry = ffi_boundary(OP, Err(SidereonStatus::Panic), || {
        entry_of(OP, source, index).cloned()
    });
    match entry {
        Ok(entry) => push_entry(OP, file, || Ok(entry)),
        Err(status) => status,
    }
}

/// Take one entry out of the file. The entries after it move one place forward.
///
/// Safety: file must be a live handle that no other thread uses.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rinex_nav_file_remove_entry(
    file: *mut SidereonRinexNavFile,
    index: usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_rinex_nav_file_remove_entry";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let file = &mut c_try!(require_mut(file, OP, "file")).inner;
        c_try!(item_at(OP, &file.entries, index));
        file.entries.remove(index);
        SidereonStatus::Ok
    })
}

/// Write the file as text. The header and every entry that were read and not changed
/// come back as they were, byte for byte; the others are formatted from their values.
/// An entry that the version of the file cannot hold is refused.
///
/// Safety: file must be a live handle; out must point to len bytes or be NULL when len
/// is 0; out_written and out_required must point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rinex_nav_file_encode(
    file: *const SidereonRinexNavFile,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_rinex_nav_file_encode";
    clear_outputs!([out_written, out_required; out => len], [file]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let file = &c_try!(require_ref(file, OP, "file")).inner;
        let text =
            c_try!(encode_nav_file(file).map_err(|error| record_rinex_nav_write_error(OP, error)));
        write_list(OP, text.as_bytes(), out, len, out_written, out_required)
    })
}
