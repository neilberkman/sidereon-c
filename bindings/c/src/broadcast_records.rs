//! Records of a broadcast product: which of them holds at an instant, the state
//! from the record of a stated issue, their group delays, the GLONASS and SBAS
//! records, what the reader left out, and the epochs of a comparison window.

use super::*;
use crate::broadcast::{
    broadcast_group_delays_from_c, broadcast_record_to_c_full, empty_broadcast_record,
    empty_iono_corrections, iono_corrections_to_c, nav_message_from_c, precise_split_from_c,
};
use crate::engine_error::{
    core_error_value, engine_error_operation_boundary, record_engine_error,
    SidereonEngineErrorFamily,
};
use crate::geometry_source::write_list;
use sidereon_core::broadcast_comparison::{
    compare_window_epochs_with_limit, compare_window_with_limit, CompareWindow,
    DEFAULT_MAX_WINDOW_EPOCHS,
};
use sidereon_core::ephemeris::{satellite_state_cnav, CnavRates};
use sidereon_core::rinex::nav::{
    GlonassRecord, NavDiagnostic, NavEpoch, NavParseError, SbasRecord,
};

/// What a navigation reader found wrong with a block or a header record.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonNavParseErrorKind {
    /// No supported RINEX VERSION / TYPE record.
    UnsupportedHeader = 0,
    /// No END OF HEADER record.
    MissingHeaderEnd = 1,
    /// The record has fewer lines than its message has.
    TruncatedRecord = 2,
    /// A field of a record does not read.
    BadField = 3,
    /// A value of a header record does not read.
    BadHeaderField = 4,
    /// A line that belongs to no record.
    UnexpectedLine = 5,
    /// The record has more lines than its message has.
    ExtraRecordLines = 6,
}

/// A departure from the format that the reader read through.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonNavDeparture {
    /// Line of the file, from 1.
    pub line: usize,
    /// Satellite token of the block; empty for a header record.
    pub satellite: SidereonSatelliteToken,
    /// SidereonNavParseErrorKind value.
    pub kind: u32,
}

/// A navigation block that the reader could not read.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSkippedNavRecord {
    /// Line of the file, from 1.
    pub line: usize,
    /// Satellite token of the block; empty for lines that belong to no record.
    pub satellite: SidereonSatelliteToken,
}

/// Values that follow from the fields of a GLONASS record.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonGlonassRecordValues {
    /// Whether the record states a healthy satellite.
    pub is_healthy: bool,
    /// Reference epoch in GPS time, seconds past J2000.
    pub toe_gpst_j2000_s: f64,
    /// Whether single_frequency_group_delay_s is present.
    pub has_single_frequency_group_delay_s: bool,
    /// Group delay that a single-frequency pseudorange model subtracts from the
    /// clock, seconds.
    pub single_frequency_group_delay_s: f64,
    /// Whether l1_l2_group_delay_s is present.
    pub has_l1_l2_group_delay_s: bool,
    /// Group delay difference of L1 and L2, seconds. Absent where the field is
    /// blank or states an unknown value.
    pub l1_l2_group_delay_s: f64,
    /// Whether message_frame_time_s is present.
    pub has_message_frame_time_s: bool,
    /// Message frame time, seconds. Absent where the field is blank or states an
    /// unknown value.
    pub message_frame_time_s: f64,
    /// Whether status_flags is present.
    pub has_status_flags: bool,
    /// Status flags as bits.
    pub status_flags: u32,
    /// Whether health_flags is present.
    pub has_health_flags: bool,
    /// Health flags as bits.
    pub health_flags: u32,
}

/// One SBAS record: an Earth-fixed state at a reference epoch and a clock of first
/// order.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSbasRecord {
    /// Satellite token; S20 is PRN 120.
    pub sat_id: SidereonSatelliteToken,
    /// Reference epoch in GPS time.
    pub epoch: SidereonNavEpoch,
    /// Clock bias, seconds.
    pub af0_s: f64,
    /// Clock drift, seconds per second.
    pub af1_s_s: f64,
    /// Whether message_frame_time_s is present.
    pub has_message_frame_time_s: bool,
    /// Transmission time of the message as stated, seconds of the GPS week.
    /// sidereon_broadcast_ephemeris_transmission_times tells a stated time from a
    /// known one.
    pub message_frame_time_s: f64,
    /// Position at the reference epoch, metres.
    pub pos_m: [f64; 3],
    /// Velocity at the reference epoch, metres per second.
    pub vel_m_s: [f64; 3],
    /// Acceleration, metres per second squared.
    pub acc_m_s2: [f64; 3],
    /// Health; 0 is healthy.
    pub health: f64,
    /// Whether ura_m is present.
    pub has_ura_m: bool,
    /// Accuracy as stated, metres.
    pub ura_m: f64,
    /// Whether iodn is present.
    pub has_iodn: bool,
    /// Issue of the navigation data.
    pub iodn: f64,
}

/// Function of the caller that decides whether a broadcast record stays.
///
/// Set `out_keep` to true to keep `record`; it is false when the function is
/// called. Return 0. Any other value ends the call with
/// SIDEREON_STATUS_INVALID_ARGUMENT and the product keeps all of its records.
///
/// The function is called on the thread of the caller, once for a record. It must
/// not throw a C++ exception and must not use or free the product.
pub type SidereonBroadcastRecordFilter = Option<
    unsafe extern "C" fn(
        user_data: *mut std::ffi::c_void,
        record: *const SidereonBroadcastRecord,
        out_keep: *mut bool,
    ) -> i32,
>;

/// A satellite token of a block as read. A text that is too long for a token is cut.
pub(crate) fn block_token(text: &str) -> SidereonSatelliteToken {
    SidereonSatelliteToken {
        bytes: fixed_c_chars(text),
    }
}

pub(crate) fn nav_parse_error_kind(error: &NavParseError) -> SidereonNavParseErrorKind {
    match error {
        NavParseError::UnsupportedHeader(_) => SidereonNavParseErrorKind::UnsupportedHeader,
        NavParseError::MissingHeaderEnd => SidereonNavParseErrorKind::MissingHeaderEnd,
        NavParseError::TruncatedRecord(_) => SidereonNavParseErrorKind::TruncatedRecord,
        NavParseError::BadField { .. } => SidereonNavParseErrorKind::BadField,
        NavParseError::BadHeaderField { .. } => SidereonNavParseErrorKind::BadHeaderField,
        NavParseError::UnexpectedLine { .. } => SidereonNavParseErrorKind::UnexpectedLine,
        NavParseError::ExtraRecordLines { .. } => SidereonNavParseErrorKind::ExtraRecordLines,
    }
}

pub(crate) fn departure_to_c(departure: &NavDiagnostic) -> SidereonNavDeparture {
    SidereonNavDeparture {
        line: departure.line,
        satellite: block_token(&departure.satellite),
        kind: nav_parse_error_kind(&departure.error) as u32,
    }
}

pub(crate) fn nav_epoch_to_c(epoch: &NavEpoch) -> SidereonNavEpoch {
    SidereonNavEpoch {
        year: epoch.year,
        month: epoch.month,
        day: epoch.day,
        hour: epoch.hour,
        minute: epoch.minute,
        second: epoch.second,
    }
}

pub(crate) fn nav_epoch_from_c(
    fn_name: &str,
    arg_name: &str,
    epoch: &SidereonNavEpoch,
) -> Result<NavEpoch, SidereonStatus> {
    // Whether the date exists; the epoch itself is kept as stated.
    sidereon_core::astro::time::ExactEpoch::from_civil(
        epoch.year,
        i32::from(epoch.month),
        i32::from(epoch.day),
        i32::from(epoch.hour),
        i32::from(epoch.minute),
        epoch.second,
    )
    .ok_or_else(|| extra_invalid_arg(fn_name, format!("{arg_name} is no date and time")))?;
    Ok(NavEpoch {
        year: epoch.year,
        month: epoch.month,
        day: epoch.day,
        hour: epoch.hour,
        minute: epoch.minute,
        second: epoch.second,
    })
}

pub(crate) fn record_satellite_from_c(
    fn_name: &str,
    arg_name: &str,
    token: &SidereonSatelliteToken,
) -> Result<GnssSatelliteId, SidereonStatus> {
    let text = fixed_c_token_to_string(fn_name, arg_name, &token.bytes)?;
    GnssSatelliteId::from_str(&text).map_err(|_| {
        set_last_error(format!("{fn_name}: invalid satellite token: {text}"));
        SidereonStatus::InvalidToken
    })
}

fn required_system(
    fn_name: &str,
    satellite: GnssSatelliteId,
    system: GnssSystem,
    name: &str,
) -> Result<GnssSatelliteId, SidereonStatus> {
    if satellite.system == system {
        Ok(satellite)
    } else {
        Err(extra_invalid_arg(
            fn_name,
            format!("{satellite} is no {name} satellite"),
        ))
    }
}

pub(crate) fn glonass_record_from_c(
    fn_name: &str,
    record: &SidereonGlonassRecord,
) -> Result<GlonassRecord, SidereonStatus> {
    let satellite_id = required_system(
        fn_name,
        record_satellite_from_c(fn_name, "record.sat_id.bytes", &record.sat_id)?,
        GnssSystem::Glonass,
        "GLONASS",
    )?;
    Ok(GlonassRecord {
        satellite_id,
        toe_utc_j2000_s: record.toe_utc_j2000_s,
        epoch_utc_j2000_s: record.epoch_utc_j2000_s,
        pos_m: record.pos_m,
        vel_m_s: record.vel_m_s,
        acc_m_s2: record.acc_m_s2,
        clk_bias: record.clk_bias,
        gamma_n: record.gamma_n,
        sv_health: record.sv_health,
        freq_channel: record.freq_channel,
        stated_freq_channel: record.stated_freq_channel,
        message_frame_time_s: record
            .has_message_frame_time_s
            .then_some(record.message_frame_time_s),
        age_days: record.has_age_days.then_some(record.age_days),
        status_flags: record.has_status_flags.then_some(record.status_flags),
        l1_l2_group_delay_field_s: record
            .has_l1_l2_group_delay_field_s
            .then_some(record.l1_l2_group_delay_field_s),
        urai: record.has_urai.then_some(record.urai),
        health_flags: record.has_health_flags.then_some(record.health_flags),
    })
}

pub(crate) fn sbas_record_to_c(record: &SbasRecord) -> SidereonSbasRecord {
    SidereonSbasRecord {
        sat_id: satellite_token(record.satellite_id),
        epoch: nav_epoch_to_c(&record.epoch),
        af0_s: record.af0_s,
        af1_s_s: record.af1_s_s,
        has_message_frame_time_s: record.message_frame_time_s.is_some(),
        message_frame_time_s: record.message_frame_time_s.unwrap_or(0.0),
        pos_m: record.pos_m,
        vel_m_s: record.vel_m_s,
        acc_m_s2: record.acc_m_s2,
        health: record.health,
        has_ura_m: record.ura_m.is_some(),
        ura_m: record.ura_m.unwrap_or(0.0),
        has_iodn: record.iodn.is_some(),
        iodn: record.iodn.unwrap_or(0.0),
    }
}

pub(crate) fn sbas_record_from_c(
    fn_name: &str,
    record: &SidereonSbasRecord,
) -> Result<SbasRecord, SidereonStatus> {
    let satellite_id = required_system(
        fn_name,
        record_satellite_from_c(fn_name, "record.sat_id.bytes", &record.sat_id)?,
        GnssSystem::Sbas,
        "SBAS",
    )?;
    Ok(SbasRecord {
        satellite_id,
        epoch: nav_epoch_from_c(fn_name, "record.epoch", &record.epoch)?,
        af0_s: record.af0_s,
        af1_s_s: record.af1_s_s,
        message_frame_time_s: record
            .has_message_frame_time_s
            .then_some(record.message_frame_time_s),
        pos_m: record.pos_m,
        vel_m_s: record.vel_m_s,
        acc_m_s2: record.acc_m_s2,
        health: record.health,
        ura_m: record.has_ura_m.then_some(record.ura_m),
        iodn: record.has_iodn.then_some(record.iodn),
    })
}

pub(crate) fn require_finite_time(
    fn_name: &str,
    name: &str,
    value: f64,
) -> Result<(), SidereonStatus> {
    if value.is_finite() {
        Ok(())
    } else {
        Err(extra_invalid_arg(fn_name, format!("{name} must be finite")))
    }
}

/// Evaluate the orbit and clock of a GPS or QZSS CNAV message at one instant.
///
/// adot_m_s is the rate of the semi-major axis and delta_n0_dot_rad_s2 the rate of
/// the mean motion difference, the adot_m_s and delta_n0_dot_rad_s2 of
/// SidereonBroadcastCnavParameters. tgd_s is subtracted from the clock; pass 0 for a
/// clock without a group delay. sidereon_broadcast_satellite_state is the function
/// for the other messages, and the only one that takes a geostationary BeiDou satellite.
///
/// Safety: elements, clock and consts must point to their structs; out must be
/// writable.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_broadcast_satellite_state_cnav(
    elements: *const SidereonKeplerianElements,
    adot_m_s: f64,
    delta_n0_dot_rad_s2: f64,
    clock: *const SidereonClockPolynomial,
    consts: *const SidereonConstellationConstants,
    t_sow_s: f64,
    tgd_s: f64,
    out: *mut SidereonSatelliteState,
) -> SidereonStatus {
    const OP: &str = "sidereon_broadcast_satellite_state_cnav";
    clear_outputs!([out], [elements, clock, consts]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        let elements = c_try!(require_ref(elements, OP, "elements")).to_core();
        let clock = c_try!(require_ref(clock, OP, "clock")).to_core();
        let consts = c_try!(require_ref(consts, OP, "consts")).to_core();
        let rates = CnavRates {
            adot_m_s,
            delta_n0_dot_rad_s2,
        };
        let state = c_try!(satellite_state_cnav(
            &elements, &rates, &clock, &consts, t_sow_s, tgd_s
        )
        .map_err(|error| {
            record_engine_error(
                SidereonEngineErrorFamily::RinexNav,
                OP,
                core_error_value(&error),
            );
            extra_invalid_arg(OP, error)
        }));
        *out = SidereonSatelliteState::from_core(&state);
        SidereonStatus::Ok
    })
}

/// Write whether a satellite is a BeiDou satellite in a geostationary orbit, whose
/// broadcast orbit is evaluated in a rotated frame. It is false for a satellite of
/// another system.
///
/// Safety: sat_id must be a null-terminated satellite token and out_is_geo must be
/// writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_is_beidou_geo(
    sat_id: *const c_char,
    out_is_geo: *mut bool,
) -> SidereonStatus {
    const OP: &str = "sidereon_broadcast_is_beidou_geo";
    clear_outputs!(
        [out_is_geo],
        [],
        [crate::text_ranges(MAX_SATELLITE_TOKEN_BYTES, [sat_id])]
    );
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_is_geo, OP, "out_is_geo"));
        let satellite = c_try!(parse_satellite_token(OP, sat_id));
        *out = sidereon_core::ephemeris::is_beidou_geo(satellite);
        SidereonStatus::Ok
    })
}

/// Write the values that follow from the fields of a GLONASS record: its health, its
/// reference epoch in GPS time, its group delays and its flags as bits.
///
/// Safety: record must point to a record and out_values must be writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_glonass_record_values(
    record: *const SidereonGlonassRecord,
    out_values: *mut SidereonGlonassRecordValues,
) -> SidereonStatus {
    const OP: &str = "sidereon_broadcast_glonass_record_values";
    clear_outputs!([out_values], [record]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_values, OP, "out_values"));
        let record = c_try!(require_ref(record, OP, "record"));
        let record = c_try!(glonass_record_from_c(OP, record));
        let single = record.single_frequency_group_delay_s();
        let between = record.l1_l2_group_delay_s();
        let frame_time = record.known_message_frame_time_s();
        let status = record.status_flags_word();
        let health = record.health_flags_word();
        *out = SidereonGlonassRecordValues {
            is_healthy: record.is_healthy(),
            toe_gpst_j2000_s: record.toe_gpst_j2000_s(),
            has_single_frequency_group_delay_s: single.is_some(),
            single_frequency_group_delay_s: single.unwrap_or(0.0),
            has_l1_l2_group_delay_s: between.is_some(),
            l1_l2_group_delay_s: between.unwrap_or(0.0),
            has_message_frame_time_s: frame_time.is_some(),
            message_frame_time_s: frame_time.unwrap_or(0.0),
            has_status_flags: status.is_some(),
            status_flags: status.unwrap_or(0),
            has_health_flags: health.is_some(),
            health_flags: health.unwrap_or(0),
        };
        SidereonStatus::Ok
    })
}

/// Write the clock bias of a GLONASS record at a time of the satellite clock, GPS
/// time in seconds past J2000.
///
/// Safety: record must point to a record and out_clock_bias_s must be writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_glonass_record_clock_bias_s(
    record: *const SidereonGlonassRecord,
    t_sv_gpst_j2000_s: f64,
    out_clock_bias_s: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_broadcast_glonass_record_clock_bias_s";
    clear_outputs!([out_clock_bias_s], [record]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_clock_bias_s, OP, "out_clock_bias_s"));
        let record = c_try!(require_ref(record, OP, "record"));
        let record = c_try!(glonass_record_from_c(OP, record));
        c_try!(require_finite_time(
            OP,
            "t_sv_gpst_j2000_s",
            t_sv_gpst_j2000_s
        ));
        *out = record.clock_bias_s(t_sv_gpst_j2000_s);
        SidereonStatus::Ok
    })
}

/// Write the group delay in seconds that a single-frequency user of a message
/// applies, out of the delays of a record: TGD of GPS, QZSS and NavIC LNAV, BGD
/// E5b/E1 of Galileo I/NAV, BGD E5a/E1 of Galileo F/NAV, TGD1 of BeiDou, and TGD
/// less the L1 C/A correction of a CNAV message. *out_present is false where the
/// delays do not have the term.
///
/// system is a SidereonGnssSystem value and message a SidereonNavMessage value.
///
/// Safety: delays must point to a set of delays; out_present and out_value_s must be
/// writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_group_delay_for_message(
    delays: *const SidereonBroadcastGroupDelays,
    system: u32,
    message: u32,
    out_present: *mut bool,
    out_value_s: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_broadcast_group_delay_for_message";
    clear_outputs!([out_present, out_value_s], [delays]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let present = c_try!(require_out(out_present, OP, "out_present"));
        let out = c_try!(require_out(out_value_s, OP, "out_value_s"));
        let delays = c_try!(require_ref(delays, OP, "delays"));
        let system = c_try!(gnss_system_from_c_code(OP, "system", system));
        let message = c_try!(nav_message_from_c(OP, message));
        let value = broadcast_group_delays_from_c(delays).for_message(system, message);
        *present = value.is_some();
        *out = value.unwrap_or(0.0);
        SidereonStatus::Ok
    })
}

/// Copy the broadcast ionosphere coefficients in effect at an instant, GPS time in
/// seconds past J2000: those of the header, each set replaced by the RINEX 4
/// ionosphere frame of its system transmitted latest at or before the instant.
/// sidereon_broadcast_ephemeris_iono_corrections takes the latest of all frames.
///
/// Safety: broadcast must be a live handle and out must be writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_ephemeris_iono_corrections_at(
    broadcast: *const SidereonBroadcastEphemeris,
    t_j2000_s: f64,
    out: *mut SidereonIonoCorrections,
) -> SidereonStatus {
    const OP: &str = "sidereon_broadcast_ephemeris_iono_corrections_at";
    clear_outputs!([out], [broadcast]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        *out = empty_iono_corrections();
        let broadcast = c_try!(require_ref(broadcast, OP, "broadcast"));
        c_try!(require_finite_time(OP, "t_j2000_s", t_j2000_s));
        *out = iono_corrections_to_c(&broadcast.inner.iono_corrections_at(t_j2000_s));
        SidereonStatus::Ok
    })
}

unsafe fn write_selected_record(
    fn_name: &str,
    broadcast: *const SidereonBroadcastEphemeris,
    sat_id: *const c_char,
    t_j2000_s: f64,
    out_found: *mut bool,
    out_record: *mut SidereonBroadcastRecord,
    select: impl Fn(
        &BroadcastEphemeris,
        GnssSatelliteId,
    ) -> Option<&sidereon_core::rinex::nav::BroadcastRecord>,
) -> SidereonStatus {
    ffi_boundary(fn_name, SidereonStatus::Panic, || {
        let found = c_try!(require_out(out_found, fn_name, "out_found"));
        let out = c_try!(require_out(out_record, fn_name, "out_record"));
        *out = empty_broadcast_record();
        let broadcast = c_try!(require_ref(broadcast, fn_name, "broadcast"));
        let satellite = c_try!(parse_satellite_token(fn_name, sat_id));
        c_try!(require_finite_time(fn_name, "t_j2000_s", t_j2000_s));
        if let Some(record) = select(&broadcast.inner, satellite) {
            *found = true;
            *out = broadcast_record_to_c_full(record);
        }
        SidereonStatus::Ok
    })
}

/// Copy the record that the product uses for a satellite at an instant, GPS time in
/// seconds past J2000. *out_found is false where no record holds then, and for
/// GLONASS and SBAS, whose records have no Keplerian elements. BeiDou CNAV and NavIC
/// L1 records are selected with sidereon_broadcast_ephemeris_select_modern_record_at.
///
/// Safety: broadcast must be a live handle, sat_id a null-terminated satellite token;
/// out_found and out_record must be writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_ephemeris_select_record_at(
    broadcast: *const SidereonBroadcastEphemeris,
    sat_id: *const c_char,
    t_j2000_s: f64,
    out_found: *mut bool,
    out_record: *mut SidereonBroadcastRecord,
) -> SidereonStatus {
    clear_outputs!(
        [out_found, out_record],
        [broadcast],
        [crate::text_ranges(MAX_SATELLITE_TOKEN_BYTES, [sat_id])]
    );
    write_selected_record(
        "sidereon_broadcast_ephemeris_select_record_at",
        broadcast,
        sat_id,
        t_j2000_s,
        out_found,
        out_record,
        |store, satellite| store.select_record_at(satellite, t_j2000_s),
    )
}

/// Copy the GPS LNAV record with an issue of data ephemeris that holds at an instant,
/// GPS time in seconds past J2000. *out_found is false where there is none.
///
/// Safety: as for sidereon_broadcast_ephemeris_select_record_at.
#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_ephemeris_select_by_iode_at(
    broadcast: *const SidereonBroadcastEphemeris,
    sat_id: *const c_char,
    iode: u8,
    t_j2000_s: f64,
    out_found: *mut bool,
    out_record: *mut SidereonBroadcastRecord,
) -> SidereonStatus {
    clear_outputs!(
        [out_found, out_record],
        [broadcast],
        [crate::text_ranges(MAX_SATELLITE_TOKEN_BYTES, [sat_id])]
    );
    write_selected_record(
        "sidereon_broadcast_ephemeris_select_by_iode_at",
        broadcast,
        sat_id,
        t_j2000_s,
        out_found,
        out_record,
        |store, satellite| store.select_by_iode_at(satellite, iode, t_j2000_s),
    )
}

/// Write the Earth-fixed position in metres and the clock in seconds of a GPS
/// satellite from the LNAV record with an issue of data ephemeris, at an instant in
/// GPS time, seconds past J2000. The clock leaves out the group delay, as the other
/// states of the product do. *out_found is false where no record with the issue holds
/// then.
///
/// Safety: broadcast must be a live handle, sat_id a null-terminated satellite token;
/// out_position_ecef_m must hold 3 doubles; out_found and out_clock_s must be
/// writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_ephemeris_state_by_iode_at(
    broadcast: *const SidereonBroadcastEphemeris,
    sat_id: *const c_char,
    iode: u8,
    t_j2000_s: f64,
    out_found: *mut bool,
    out_position_ecef_m: *mut f64,
    out_clock_s: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_broadcast_ephemeris_state_by_iode_at";
    clear_outputs!(
        [out_found, out_position_ecef_m => 3, out_clock_s],
        [broadcast],
        [crate::text_ranges(MAX_SATELLITE_TOKEN_BYTES, [sat_id])]
    );
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let found = c_try!(require_out(out_found, OP, "out_found"));
        c_try!(require_out_array(
            out_position_ecef_m,
            3,
            OP,
            "out_position_ecef_m"
        ));
        let clock = c_try!(require_out(out_clock_s, OP, "out_clock_s"));
        let broadcast = c_try!(require_ref(broadcast, OP, "broadcast"));
        let satellite = c_try!(parse_satellite_token(OP, sat_id));
        c_try!(require_finite_time(OP, "t_j2000_s", t_j2000_s));
        if let Some((position, clock_s)) =
            broadcast.inner.state_by_iode_at(satellite, iode, t_j2000_s)
        {
            *found = true;
            ptr::copy_nonoverlapping(position.as_ptr(), out_position_ecef_m, 3);
            *clock = clock_s;
        }
        SidereonStatus::Ok
    })
}

/// Write the group delay in seconds that a single-frequency solve applies to a
/// satellite at an instant, GPS time in seconds past J2000, from the record that the
/// product uses then. The clock of the product does not include it; a
/// single-frequency pseudorange model subtracts it from that clock. *out_present is
/// false where no record holds, where a GLONASS record states no delay, and for SBAS.
///
/// Safety: broadcast must be a live handle, sat_id a null-terminated satellite token;
/// out_present and out_value_s must be writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_ephemeris_single_frequency_group_delay_s(
    broadcast: *const SidereonBroadcastEphemeris,
    sat_id: *const c_char,
    t_j2000_s: f64,
    out_present: *mut bool,
    out_value_s: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_broadcast_ephemeris_single_frequency_group_delay_s";
    clear_outputs!(
        [out_present, out_value_s],
        [broadcast],
        [crate::text_ranges(MAX_SATELLITE_TOKEN_BYTES, [sat_id])]
    );
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let present = c_try!(require_out(out_present, OP, "out_present"));
        let out = c_try!(require_out(out_value_s, OP, "out_value_s"));
        let broadcast = c_try!(require_ref(broadcast, OP, "broadcast"));
        let satellite = c_try!(parse_satellite_token(OP, sat_id));
        c_try!(require_finite_time(OP, "t_j2000_s", t_j2000_s));
        let value = broadcast
            .inner
            .single_frequency_group_delay_s(satellite, t_j2000_s);
        *present = value.is_some();
        *out = value.unwrap_or(0.0);
        SidereonStatus::Ok
    })
}

/// Keep only the records of the product that a function of the caller accepts.
///
/// The function sees the records of sidereon_broadcast_ephemeris_records_full, and
/// the Galileo F/NAV records that the product holds for the choice of a group delay.
/// GLONASS, SBAS, BeiDou CNAV and NavIC L1 records stay. The selection policy still
/// applies to the records kept, so an unhealthy record that the function accepts is
/// left out where the policy leaves it out. A source made from the product before
/// this call keeps all of its records.
///
/// Safety: broadcast must be a live handle that no other thread uses; filter must be
/// a function as SidereonBroadcastRecordFilter describes it.
#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_ephemeris_retain(
    broadcast: *mut SidereonBroadcastEphemeris,
    filter: SidereonBroadcastRecordFilter,
    user_data: *mut std::ffi::c_void,
) -> SidereonStatus {
    const OP: &str = "sidereon_broadcast_ephemeris_retain";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let broadcast = c_try!(require_mut(broadcast, OP, "broadcast"));
        let Some(filter) = filter else {
            set_last_error(format!("{OP}: null filter"));
            return SidereonStatus::NullPointer;
        };
        let mut store = BroadcastEphemeris::clone(&broadcast.inner);
        let mut refused = None;
        store.retain(|record| {
            if refused.is_some() {
                return true;
            }
            let record = broadcast_record_to_c_full(record);
            let mut keep = false;
            let code = filter(user_data, &record, &mut keep);
            if code != 0 {
                refused = Some(code);
            }
            keep
        });
        if let Some(code) = refused {
            return extra_invalid_arg(OP, format!("the filter returned {code}"));
        }
        broadcast.inner = Arc::new(store);
        SidereonStatus::Ok
    })
}

/// Write the number of records that sidereon_broadcast_ephemeris_sbas_records copies.
///
/// Safety: broadcast must be a live handle and out_count must be writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_ephemeris_sbas_record_count(
    broadcast: *const SidereonBroadcastEphemeris,
    out_count: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_broadcast_ephemeris_sbas_record_count";
    clear_outputs!([out_count], [broadcast]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_count, OP, "out_count"));
        let broadcast = c_try!(require_ref(broadcast, OP, "broadcast"));
        *out = broadcast.inner.sbas_records().len();
        SidereonStatus::Ok
    })
}

/// Copy the SBAS records of the product.
///
/// Safety: broadcast must be a live handle; out must point to len entries or be NULL
/// when len is 0; out_written and out_required must point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_ephemeris_sbas_records(
    broadcast: *const SidereonBroadcastEphemeris,
    out: *mut SidereonSbasRecord,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_broadcast_ephemeris_sbas_records";
    clear_outputs!([out_written, out_required; out => len], [broadcast]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let broadcast = c_try!(require_ref(broadcast, OP, "broadcast"));
        let values: Vec<_> = broadcast
            .inner
            .sbas_records()
            .iter()
            .map(sbas_record_to_c)
            .collect();
        write_list(OP, &values, out, len, out_written, out_required)
    })
}

/// Write the Earth-fixed position in metres and the clock bias in seconds that an
/// SBAS record gives at an instant, GPS time in seconds past J2000. The record is
/// evaluated at any distance from its reference epoch; the product itself uses it
/// only near that epoch.
///
/// Safety: record must point to a record; out_position_ecef_m must hold 3 doubles
/// and out_clock_s must be writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_sbas_record_position_clock(
    record: *const SidereonSbasRecord,
    t_j2000_s: f64,
    out_position_ecef_m: *mut f64,
    out_clock_s: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_broadcast_sbas_record_position_clock";
    clear_outputs!([out_position_ecef_m => 3, out_clock_s], [record]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(require_out_array(
            out_position_ecef_m,
            3,
            OP,
            "out_position_ecef_m"
        ));
        let clock = c_try!(require_out(out_clock_s, OP, "out_clock_s"));
        let record = c_try!(require_ref(record, OP, "record"));
        let record = c_try!(sbas_record_from_c(OP, record));
        c_try!(require_finite_time(OP, "t_j2000_s", t_j2000_s));
        let (position, clock_s) = record.position_clock_at_j2000_s(t_j2000_s);
        if !position.iter().chain([&clock_s]).all(|v| v.is_finite()) {
            return extra_invalid_arg(OP, "the record gives no finite state");
        }
        ptr::copy_nonoverlapping(position.as_ptr(), out_position_ecef_m, 3);
        *clock = clock_s;
        SidereonStatus::Ok
    })
}

/// Write how many blocks of the navigation file the reader could not read and left
/// out, and how many departures from the format it read through.
///
/// Safety: broadcast must be a live handle; out_skipped and out_departures must be
/// writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_ephemeris_report_counts(
    broadcast: *const SidereonBroadcastEphemeris,
    out_skipped: *mut usize,
    out_departures: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_broadcast_ephemeris_report_counts";
    clear_outputs!([out_skipped, out_departures], [broadcast]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let skipped = c_try!(require_out(out_skipped, OP, "out_skipped"));
        let departures = c_try!(require_out(out_departures, OP, "out_departures"));
        let broadcast = c_try!(require_ref(broadcast, OP, "broadcast"));
        *skipped = broadcast.inner.skipped().len();
        *departures = broadcast.inner.departures().len();
        SidereonStatus::Ok
    })
}

/// Copy one block that the reader left out, by its place in the order of the file.
///
/// Safety: broadcast must be a live handle and out_skipped must be writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_ephemeris_skipped(
    broadcast: *const SidereonBroadcastEphemeris,
    index: usize,
    out_skipped: *mut SidereonSkippedNavRecord,
) -> SidereonStatus {
    const OP: &str = "sidereon_broadcast_ephemeris_skipped";
    clear_outputs!([out_skipped], [broadcast]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_skipped, OP, "out_skipped"));
        let broadcast = c_try!(require_ref(broadcast, OP, "broadcast"));
        let skipped = c_try!(item_at(OP, broadcast.inner.skipped(), index));
        *out = SidereonSkippedNavRecord {
            line: skipped.line,
            satellite: block_token(&skipped.satellite),
        };
        SidereonStatus::Ok
    })
}

/// Copy the text that says why a block was left out, UTF-8 without a terminator.
///
/// Safety: broadcast must be a live handle; out must point to len bytes or be NULL
/// when len is 0; out_written and out_required must point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_ephemeris_skipped_message(
    broadcast: *const SidereonBroadcastEphemeris,
    index: usize,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_broadcast_ephemeris_skipped_message";
    clear_outputs!([out_written, out_required; out => len], [broadcast]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let broadcast = c_try!(require_ref(broadcast, OP, "broadcast"));
        let skipped = c_try!(item_at(OP, broadcast.inner.skipped(), index));
        let message = skipped.message.as_bytes();
        write_list(OP, message, out, len, out_written, out_required)
    })
}

/// Copy one departure from the format that the reader read through, by its place in
/// the order of the file.
///
/// Safety: broadcast must be a live handle and out_departure must be writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_ephemeris_departure(
    broadcast: *const SidereonBroadcastEphemeris,
    index: usize,
    out_departure: *mut SidereonNavDeparture,
) -> SidereonStatus {
    const OP: &str = "sidereon_broadcast_ephemeris_departure";
    clear_outputs!([out_departure], [broadcast]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_departure, OP, "out_departure"));
        let broadcast = c_try!(require_ref(broadcast, OP, "broadcast"));
        let departure = c_try!(item_at(OP, broadcast.inner.departures(), index));
        *out = departure_to_c(departure);
        SidereonStatus::Ok
    })
}

/// Copy the text of a departure, UTF-8 without a terminator.
///
/// Safety: as for sidereon_broadcast_ephemeris_skipped_message.
#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_ephemeris_departure_message(
    broadcast: *const SidereonBroadcastEphemeris,
    index: usize,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_broadcast_ephemeris_departure_message";
    clear_outputs!([out_written, out_required; out => len], [broadcast]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let broadcast = c_try!(require_ref(broadcast, OP, "broadcast"));
        let departure = c_try!(item_at(OP, broadcast.inner.departures(), index));
        let message = departure.error.to_string();
        write_list(OP, message.as_bytes(), out, len, out_written, out_required)
    })
}

pub(crate) fn item_at<'a, T>(
    fn_name: &str,
    items: &'a [T],
    index: usize,
) -> Result<&'a T, SidereonStatus> {
    items
        .get(index)
        .ok_or_else(|| extra_invalid_arg(fn_name, format!("index {index} out of range")))
}

fn compare_window_core(
    window: &SidereonCompareWindow,
    precise_start: JulianDateSplit,
) -> CompareWindow {
    CompareWindow {
        broadcast_window_j2000_s: (
            window.broadcast_window_start_j2000_s,
            window.broadcast_window_end_j2000_s,
        ),
        precise_start,
        step_s: window.step_s,
        velocity_half_s: window.velocity_half_s,
    }
}

fn map_comparison_error(fn_name: &str, error: sidereon_core::Error) -> SidereonStatus {
    record_engine_error(
        SidereonEngineErrorFamily::RinexNav,
        fn_name,
        core_error_value(&error),
    );
    let status = status_or_ut1(&error, SidereonStatus::InvalidArgument);
    extra_invalid_arg(fn_name, error);
    status
}

/// Return the most epochs that sidereon_broadcast_comparison_compare_window takes.
#[no_mangle]
pub extern "C" fn sidereon_broadcast_comparison_default_max_epochs() -> u64 {
    DEFAULT_MAX_WINDOW_EPOCHS
}

/// Copy the epochs of a comparison window: from its start in steps to its end, with
/// the end itself as the last epoch. They are the epochs that
/// sidereon_broadcast_comparison_compare_window compares, except across a leap
/// second of a product in UTC or GLONASS time: here a day has 86400 s.
///
/// The window is refused when it has more than max_epochs epochs, when it ends before
/// it starts, and when a step or a half step is not positive.
///
/// Safety: window must point to a window; out must point to len entries or be NULL
/// when len is 0; out_written and out_required must point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_comparison_window_epochs(
    window: *const SidereonCompareWindow,
    max_epochs: u64,
    out: *mut SidereonCompareEpoch,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_broadcast_comparison_window_epochs";
    clear_outputs!([out_written, out_required; out => len], [window]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let window = c_try!(require_ref(window, OP, "window"));
        let start = c_try!(JulianDateSplit::new(
            window.precise_start_jd_whole,
            window.precise_start_jd_fraction
        )
        .map_err(|error| {
            let message = format!("{OP}: {error}");
            crate::engine_error::time_model_error(OP, error, message)
        }));
        let window = compare_window_core(window, start);
        let epochs: Vec<_> = c_try!(compare_window_epochs_with_limit(&window, max_epochs)
            .map_err(|error| map_comparison_error(OP, error)))
        .iter()
        .map(|epoch| SidereonCompareEpoch {
            broadcast_t_j2000_s: epoch.broadcast_t_j2000_s,
            precise_jd_whole: epoch.precise.jd_whole,
            precise_jd_fraction: epoch.precise.fraction,
            precise_plus_jd_whole: epoch.precise_plus.jd_whole,
            precise_plus_jd_fraction: epoch.precise_plus.fraction,
            precise_minus_jd_whole: epoch.precise_minus.jd_whole,
            precise_minus_jd_fraction: epoch.precise_minus.fraction,
        })
        .collect();
        write_list(OP, &epochs, out, len, out_written, out_required)
    })
}

/// sidereon_broadcast_comparison_compare_window with the most epochs that the window
/// may have. An empty list of satellites is refused.
///
/// Safety: broadcast and precise must be live handles; satellites must point to
/// satellite_count null-terminated tokens; window must point to a window; out_report
/// must be writable. Release the report with sidereon_broadcast_comparison_free.
#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_comparison_compare_window_with_limit(
    broadcast: *const SidereonBroadcastEphemeris,
    precise: *const SidereonSp3,
    satellites: *const *const c_char,
    satellite_count: usize,
    window: *const SidereonCompareWindow,
    max_epochs: u64,
    out_report: *mut *mut SidereonBroadcastComparison,
) -> SidereonStatus {
    const OP: &str = "sidereon_broadcast_comparison_compare_window_with_limit";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_report, OP, "out_report"));
        *out = ptr::null_mut();
        let broadcast = c_try!(require_ref(broadcast, OP, "broadcast"));
        let precise = c_try!(require_ref(precise, OP, "precise"));
        let window = c_try!(require_ref(window, OP, "window"));
        let tokens = c_try!(require_filled_slice(
            satellites,
            satellite_count,
            OP,
            "satellites"
        ));
        let mut satellites = Vec::with_capacity(tokens.len());
        for &token in tokens {
            satellites.push(c_try!(parse_satellite_token(OP, token)));
        }
        let start = c_try!(precise_split_from_c(
            OP,
            &precise.inner,
            window.precise_start_jd_whole,
            window.precise_start_jd_fraction
        ));
        let report = c_try!(compare_window_with_limit(
            &broadcast.inner,
            &precise.inner,
            &satellites,
            &compare_window_core(window, start),
            max_epochs,
        )
        .map_err(|error| map_comparison_error(OP, error)));
        write_boxed_handle(out, SidereonBroadcastComparison { inner: report });
        SidereonStatus::Ok
    })
}
