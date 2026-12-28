use super::*;
use crate::engine_error::{
    engine_error_operation_boundary, field_error_value, record_engine_error,
    SidereonEngineErrorFamily,
};
use crate::rinex_clock::{clock_epoch_from_c, instant_to_clock_epoch};
use serde_json::{json, Value};
use sidereon_core::gnss_almanac::{
    AlmanacError, AlmanacFormat, AlmanacHealth, AlmanacParseOptions, AlmanacRecord,
    AlmanacWriteOptions, GnssAlmanac,
};

/// A SEM or YUMA GNSS almanac. Release with sidereon_gnss_almanac_free.
pub struct SidereonGnssAlmanac {
    inner: GnssAlmanac,
}

#[repr(u32)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub enum SidereonGnssAlmanacFormat {
    Sem = 0,
    Yuma = 1,
}

#[repr(C)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub struct SidereonGnssAlmanacParseOptionsV1 {
    /// SidereonGnssSystem code.
    pub default_system: u32,
    pub auto_detect_qzss_prns: u8,
    pub rollover_modulus: u32,
}

#[repr(C)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub struct SidereonGnssAlmanacRecord {
    /// SidereonGnssSystem code.
    pub system: u32,
    pub satellite_prn: u8,
    /// PRN stored in the file. Zero selects the canonical file PRN on input.
    pub file_prn: u16,
    /// -1 marks absent SEM metadata.
    pub svn: i32,
    pub ura: i32,
    pub satellite_config: i32,
    pub health: u8,
    pub week: u32,
    pub raw_week: u32,
    pub toa_s: f64,
    pub eccentricity: f64,
    pub inclination_rad: f64,
    pub omega_dot_rad_s: f64,
    pub sqrt_a_m_sqrt: f64,
    pub omega0_rad: f64,
    pub argument_of_perigee_rad: f64,
    pub mean_anomaly_rad: f64,
    pub af0_s: f64,
    pub af1_s_s: f64,
}

impl From<&AlmanacRecord> for SidereonGnssAlmanacRecord {
    fn from(record: &AlmanacRecord) -> Self {
        Self {
            system: gnss_system_to_c(record.satellite.system) as u32,
            satellite_prn: record.satellite.prn,
            file_prn: record.prn,
            svn: record.svn.map_or(-1, i32::from),
            ura: record.ura.map_or(-1, i32::from),
            satellite_config: record.satellite_config.map_or(-1, i32::from),
            health: record.health,
            week: record.week,
            raw_week: record.raw_week,
            toa_s: record.toa_s,
            eccentricity: record.eccentricity,
            inclination_rad: record.inclination_rad,
            omega_dot_rad_s: record.omega_dot_rad_s,
            sqrt_a_m_sqrt: record.sqrt_a_m_sqrt,
            omega0_rad: record.omega0_rad,
            argument_of_perigee_rad: record.argument_of_perigee_rad,
            mean_anomaly_rad: record.mean_anomaly_rad,
            af0_s: record.af0_s,
            af1_s_s: record.af1_s_s,
        }
    }
}

fn almanac_error(op: &str, error: impl std::fmt::Display) -> SidereonStatus {
    set_last_error(format!("{op}: {error}"));
    SidereonStatus::InvalidArgument
}

fn gnss_almanac_error_value(error: &AlmanacError) -> Value {
    match error {
        AlmanacError::EmptyInput => json!({
            "kind": "empty_input",
            "fields": {},
        }),
        AlmanacError::InvalidUtf8 => json!({
            "kind": "invalid_utf8",
            "fields": {},
        }),
        AlmanacError::MalformedLine { line, reason } => json!({
            "kind": "malformed_line",
            "fields": {"line": line, "reason": reason},
        }),
        AlmanacError::MissingField { record, field } => json!({
            "kind": "missing_field",
            "fields": {"record": record, "field": field},
        }),
        AlmanacError::MalformedField { line, error } => json!({
            "kind": "malformed_field",
            "fields": {"line": line, "cause": field_error_value(error)},
        }),
        AlmanacError::RecordCountMismatch { declared, actual } => json!({
            "kind": "record_count_mismatch",
            "fields": {"declared": declared, "actual": actual},
        }),
        AlmanacError::UnsupportedPrn { prn, system } => json!({
            "kind": "unsupported_prn",
            "fields": {"prn": prn, "system": format!("{system:?}")},
        }),
        AlmanacError::InvalidReferenceTime { reason } => json!({
            "kind": "invalid_reference_time",
            "fields": {"reason": reason},
        }),
        AlmanacError::InvalidOrbit { field, reason } => json!({
            "kind": "invalid_orbit",
            "fields": {"field": field, "reason": reason},
        }),
        AlmanacError::KeplerDidNotConverge { satellite } => json!({
            "kind": "kepler_did_not_converge",
            "fields": {"satellite": satellite.to_string()},
        }),
        AlmanacError::InvalidSemWrite { reason } => json!({
            "kind": "invalid_sem_write",
            "fields": {"reason": reason},
        }),
        other => json!({
            "kind": "unknown",
            "fields": {"message": other.to_string()},
        }),
    }
}

fn map_gnss_almanac_error(op: &str, error: &AlmanacError) -> SidereonStatus {
    record_engine_error(
        SidereonEngineErrorFamily::GnssAlmanac,
        op,
        gnss_almanac_error_value(error),
    );
    almanac_error(op, error)
}

fn almanac_format(op: &str, code: u32) -> Result<AlmanacFormat, SidereonStatus> {
    match code {
        0 => Ok(AlmanacFormat::Sem),
        1 => Ok(AlmanacFormat::Yuma),
        _ => Err(almanac_error(op, "invalid almanac format")),
    }
}

fn optional_metadata<T: TryFrom<i32>>(op: &str, value: i32) -> Result<Option<T>, SidereonStatus> {
    if value == -1 {
        Ok(None)
    } else {
        T::try_from(value)
            .map(Some)
            .map_err(|_| almanac_error(op, "invalid SEM metadata"))
    }
}

fn almanac_record_from_c(
    op: &str,
    value: &SidereonGnssAlmanacRecord,
) -> Result<AlmanacRecord, SidereonStatus> {
    let system = gnss_system_from_c_code(op, "system", value.system)?;
    let satellite =
        GnssSatelliteId::new(system, value.satellite_prn).map_err(|e| almanac_error(op, e))?;
    let mut core = AlmanacRecord::new(satellite, value.week, value.toa_s)
        .map_err(|e| map_gnss_almanac_error(op, &e))?;
    if value.file_prn != 0 {
        core.prn = value.file_prn;
    }
    core.svn = optional_metadata(op, value.svn)?;
    core.ura = optional_metadata(op, value.ura)?;
    core.satellite_config = optional_metadata(op, value.satellite_config)?;
    core.raw_week = value.raw_week;
    core.health = value.health;
    core.eccentricity = value.eccentricity;
    core.inclination_rad = value.inclination_rad;
    core.omega_dot_rad_s = value.omega_dot_rad_s;
    core.sqrt_a_m_sqrt = value.sqrt_a_m_sqrt;
    core.omega0_rad = value.omega0_rad;
    core.argument_of_perigee_rad = value.argument_of_perigee_rad;
    core.mean_anomaly_rad = value.mean_anomaly_rad;
    core.af0_s = value.af0_s;
    core.af1_s_s = value.af1_s_s;
    Ok(core)
}

/// What the health of an almanac record says about the satellite.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidereonAlmanacHealthStatus {
    /// The navigation data and all signals are healthy.
    Healthy = 0,
    /// Some signals are healthy and others are not.
    PartiallyHealthy = 1,
    /// The satellite is unhealthy, out of service or absent.
    Unhealthy = 2,
}

/// Health of an almanac record, decoded for its system.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SidereonAlmanacHealth {
    /// SidereonAlmanacHealthStatus code.
    pub status: u32,
    /// Whether the health is zero: all signals are healthy.
    pub all_signals_healthy: bool,
    /// Whether the record is one of GPS and the gps_ fields hold.
    pub has_gps: bool,
    /// Upper three bits of the health: state of the navigation data, 0 for good.
    pub gps_nav_data_health: u8,
    /// Lower five bits of the health: state of the signals, 0 for good.
    pub gps_signal_health: u8,
    /// Whether the health marks a satellite that does not exist.
    pub gps_satellite_absent: bool,
    /// Whether the record is one of QZSS and the qzss_ fields hold.
    pub has_qzss: bool,
    /// Whether L1 C/A is healthy.
    pub qzss_l1ca_healthy: bool,
    /// Whether L2C is healthy.
    pub qzss_l2c_healthy: bool,
    /// Whether L5 is healthy.
    pub qzss_l5_healthy: bool,
    /// Whether L1C is healthy.
    pub qzss_l1c_healthy: bool,
    /// Whether L1C/B is healthy.
    pub qzss_l1cb_healthy: bool,
}

/// Decode the health of an almanac record. The word of GPS has a part for the navigation
/// data and one for the signals; that of QZSS has one bit for each signal. For the other
/// systems only zero is healthy.
///
/// Safety: record points to a SidereonGnssAlmanacRecord; out is writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_gnss_almanac_record_health(
    record: *const SidereonGnssAlmanacRecord,
    out: *mut SidereonAlmanacHealth,
) -> SidereonStatus {
    const OP: &str = "sidereon_gnss_almanac_record_health";
    clear_outputs!([out], [record]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        let record = c_try!(almanac_record_from_c(
            OP,
            c_try!(require_ref(record, OP, "record"))
        ));
        let status = match record.health_status() {
            AlmanacHealth::Healthy => SidereonAlmanacHealthStatus::Healthy,
            AlmanacHealth::PartiallyHealthy => SidereonAlmanacHealthStatus::PartiallyHealthy,
            AlmanacHealth::Unhealthy => SidereonAlmanacHealthStatus::Unhealthy,
            _ => return almanac_error(OP, "the health has no code"),
        };
        let mut health = SidereonAlmanacHealth {
            status: status as u32,
            all_signals_healthy: record.is_all_signals_healthy(),
            ..Default::default()
        };
        if let Some(gps) = record.gps_health() {
            health.has_gps = true;
            health.gps_nav_data_health = gps.nav_data_health;
            health.gps_signal_health = gps.signal_health;
            health.gps_satellite_absent = gps.satellite_absent;
        }
        if let Some(qzss) = record.qzss_health() {
            health.has_qzss = true;
            health.qzss_l1ca_healthy = qzss.l1ca_healthy;
            health.qzss_l2c_healthy = qzss.l2c_healthy;
            health.qzss_l5_healthy = qzss.l5_healthy;
            health.qzss_l1c_healthy = qzss.l1c_healthy;
            health.qzss_l1cb_healthy = qzss.l1cb_healthy;
        }
        *out = health;
        SidereonStatus::Ok
    })
}

/// Get the time of applicability of an almanac record as an instant: BeiDou time for BeiDou
/// and GPS time for the other systems.
///
/// Safety: record points to a SidereonGnssAlmanacRecord; out is writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_gnss_almanac_record_toa(
    record: *const SidereonGnssAlmanacRecord,
    out: *mut SidereonClockEpoch,
) -> SidereonStatus {
    const OP: &str = "sidereon_gnss_almanac_record_toa";
    clear_outputs!([out], [record]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        let record = c_try!(almanac_record_from_c(
            OP,
            c_try!(require_ref(record, OP, "record"))
        ));
        let toa = c_try!(record
            .toa_instant()
            .map_err(|error| map_gnss_almanac_error(OP, &error)));
        *out = instant_to_clock_epoch(&toa);
        SidereonStatus::Ok
    })
}

/// Parse SEM or YUMA bytes using the continuous reference week in the selected
/// constellation's time scale. NULL options use the GPS and QZSS defaults.
#[no_mangle]
pub unsafe extern "C" fn sidereon_gnss_almanac_parse(
    data: *const u8,
    len: usize,
    format: u32,
    reference_week: u32,
    options: *const SidereonGnssAlmanacParseOptionsV1,
    out: *mut *mut SidereonGnssAlmanac,
) -> SidereonStatus {
    const OP: &str = "sidereon_gnss_almanac_parse";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        *out = ptr::null_mut();
        let bytes = c_try!(require_slice(data, len, OP, "data"));
        let text = c_try!(str::from_utf8(bytes)
            .map_err(|_| map_gnss_almanac_error(OP, &AlmanacError::InvalidUtf8)));
        let mut core = AlmanacParseOptions::default();
        if let Some(options) = options.as_ref() {
            core.default_system = c_try!(gnss_system_from_c_code(
                OP,
                "default system",
                options.default_system
            ));
            if options.auto_detect_qzss_prns > 1 {
                return almanac_error(OP, "invalid QZSS detection flag");
            }
            core.auto_detect_qzss_prns = options.auto_detect_qzss_prns == 1;
            core.rollover_modulus = options.rollover_modulus;
        }
        let result = match c_try!(almanac_format(OP, format)) {
            AlmanacFormat::Sem => {
                GnssAlmanac::parse_sem_with_reference_week(text, reference_week, core)
            }
            AlmanacFormat::Yuma => {
                GnssAlmanac::parse_yuma_with_reference_week(text, reference_week, core)
            }
            _ => return almanac_error(OP, "unsupported almanac format"),
        };
        let inner = c_try!(result.map_err(|e| map_gnss_almanac_error(OP, &e)));
        write_boxed_handle(out, SidereonGnssAlmanac { inner });
        SidereonStatus::Ok
    })
}

/// Construct an almanac from caller-owned records. The handle owns a copy.
#[no_mangle]
pub unsafe extern "C" fn sidereon_gnss_almanac_new(
    format: u32,
    records: *const SidereonGnssAlmanacRecord,
    len: usize,
    out: *mut *mut SidereonGnssAlmanac,
) -> SidereonStatus {
    const OP: &str = "sidereon_gnss_almanac_new";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        *out = ptr::null_mut();
        let format = c_try!(almanac_format(OP, format));
        let records = c_try!(require_slice(records, len, OP, "records"));
        let records = c_try!(records
            .iter()
            .map(|row| almanac_record_from_c(OP, row))
            .collect::<Result<_, _>>());
        write_boxed_handle(
            out,
            SidereonGnssAlmanac {
                inner: GnssAlmanac::new(format, records),
            },
        );
        SidereonStatus::Ok
    })
}

/// Copy records in file order with the variable-length output contract.
#[no_mangle]
pub unsafe extern "C" fn sidereon_gnss_almanac_records(
    almanac: *const SidereonGnssAlmanac,
    out: *mut SidereonGnssAlmanacRecord,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_gnss_almanac_records";
    clear_outputs!([out_written, out_required; out => len], [almanac]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let almanac = c_try!(require_ref(almanac, OP, "almanac"));
        let records: Vec<_> = almanac
            .inner
            .records
            .iter()
            .map(SidereonGnssAlmanacRecord::from)
            .collect();
        c_try!(copy_prefix_to_c(
            OP,
            "out",
            &records,
            out,
            len,
            out_written,
            out_required
        ));
        SidereonStatus::Ok
    })
}

/// Serialize to SEM or YUMA. Week mode 1 emits truncated weeks and 0 emits
/// continuous weeks. For SEM, NULL title uses the input title or CURRENT.ALM;
/// for YUMA, title must be NULL.
#[no_mangle]
pub unsafe extern "C" fn sidereon_gnss_almanac_write(
    almanac: *const SidereonGnssAlmanac,
    format: u32,
    week_modulo_1024: u8,
    title: *const c_char,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_gnss_almanac_write";
    clear_outputs!(
        [out_written, out_required; out => len],
        [almanac],
        [crate::text_ranges(usize::MAX, [title])]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let almanac = c_try!(require_ref(almanac, OP, "almanac"));
        if week_modulo_1024 > 1 {
            return almanac_error(OP, "invalid week mode");
        }
        let options = AlmanacWriteOptions::new().with_week_modulo_1024(week_modulo_1024 == 1);
        let result = match c_try!(almanac_format(OP, format)) {
            AlmanacFormat::Sem => {
                let title = if title.is_null() {
                    almanac.inner.title.as_deref().unwrap_or("CURRENT.ALM")
                } else {
                    c_try!(CStr::from_ptr(title)
                        .to_str()
                        .map_err(|e| almanac_error(OP, e)))
                };
                almanac.inner.to_sem_with_options(title, options)
            }
            AlmanacFormat::Yuma => {
                if !title.is_null() {
                    return almanac_error(OP, "title is only used for SEM output");
                }
                almanac.inner.to_yuma_with_options(options)
            }
            _ => return almanac_error(OP, "unsupported almanac format"),
        };
        let value = c_try!(result.map_err(|e| map_gnss_almanac_error(OP, &e)));
        c_try!(copy_prefix_to_c(
            OP,
            "out",
            value.as_bytes(),
            out,
            len,
            out_written,
            out_required
        ));
        SidereonStatus::Ok
    })
}

#[repr(C)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub struct SidereonGnssAlmanacState {
    pub position_ecef_m: [f64; 3],
    pub clock_bias_s: f64,
    pub tk_s: f64,
}

/// Evaluate the record at a scale-tagged epoch.
#[no_mangle]
pub unsafe extern "C" fn sidereon_gnss_almanac_satellite_state_at(
    almanac: *const SidereonGnssAlmanac,
    index: usize,
    epoch: *const SidereonClockEpoch,
    out: *mut SidereonGnssAlmanacState,
) -> SidereonStatus {
    const OP: &str = "sidereon_gnss_almanac_satellite_state_at";
    clear_outputs!([out], [almanac, epoch]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let almanac = c_try!(require_ref(almanac, OP, "almanac"));
        let epoch = c_try!(clock_epoch_from_c(
            OP,
            "epoch",
            c_try!(require_ref(epoch, OP, "epoch"))
        ));
        let out = c_try!(require_out(out, OP, "out"));
        let Some(record) = almanac.inner.records.get(index) else {
            return almanac_error(OP, "record index out of bounds");
        };
        let state = c_try!(record
            .satellite_state_at(epoch)
            .map_err(|e| map_gnss_almanac_error(OP, &e)));
        *out = SidereonGnssAlmanacState {
            position_ecef_m: state.position_ecef_m.as_array(),
            clock_bias_s: state.clock_bias_s,
            tk_s: state.tk_s,
        };
        SidereonStatus::Ok
    })
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_gnss_almanac_free(almanac: *mut SidereonGnssAlmanac) {
    free_boxed(almanac);
}

#[test]
fn navcen_sem_and_yuma_records_match_engine() {
    for (format, text) in [
        (
            0,
            include_str!("../tests/fixtures/gnss_almanac/navcen_2026_w402.al3"),
        ),
        (
            1,
            include_str!("../tests/fixtures/gnss_almanac/navcen_2026_w402.alm"),
        ),
    ] {
        let options = AlmanacParseOptions::default();
        let expected = if format == 0 {
            GnssAlmanac::parse_sem_with_reference_week(text, 2450, options)
        } else {
            GnssAlmanac::parse_yuma_with_reference_week(text, 2450, options)
        }
        .unwrap();
        let mut handle = ptr::null_mut();
        unsafe {
            assert_eq!(
                sidereon_gnss_almanac_parse(
                    text.as_ptr(),
                    text.len(),
                    format,
                    2450,
                    ptr::null(),
                    &mut handle
                ),
                SidereonStatus::Ok
            );
            let mut actual = Vec::with_capacity(expected.records.len());
            let (mut written, mut required) = (0, 0);
            assert_eq!(
                sidereon_gnss_almanac_records(
                    handle,
                    actual.as_mut_ptr(),
                    actual.capacity(),
                    &mut written,
                    &mut required
                ),
                SidereonStatus::Ok
            );
            actual.set_len(written);
            assert_eq!(actual.len(), expected.records.len());
            for (actual, expected) in actual.iter().zip(&expected.records) {
                assert_eq!(actual.week, expected.week);
                assert_eq!(
                    actual.mean_anomaly_rad.to_bits(),
                    expected.mean_anomaly_rad.to_bits()
                );
                assert_eq!(
                    actual.sqrt_a_m_sqrt.to_bits(),
                    expected.sqrt_a_m_sqrt.to_bits()
                );
            }
            sidereon_gnss_almanac_free(handle);
        }
    }
}

#[test]
fn gnss_almanac_errors_record_engine_family_and_clear_stale_state() {
    unsafe {
        let mut handle = ptr::null_mut();
        // Empty input -> GnssAlmanac::empty_input
        assert_eq!(
            sidereon_gnss_almanac_parse(b"".as_ptr(), 0, 0, 2450, ptr::null(), &mut handle),
            SidereonStatus::InvalidArgument
        );
        let (info, payload) = crate::engine_error::snapshot_engine_error_for_test().unwrap();
        assert_eq!(info.family, SidereonEngineErrorFamily::GnssAlmanac);
        let detail: serde_json::Value = serde_json::from_str(&payload).unwrap();
        assert_eq!(detail["error"]["kind"], "empty_input");

        // Invalid UTF-8 -> GnssAlmanac::invalid_utf8
        let bad_utf8 = [0xffu8, 0xfeu8];
        assert_eq!(
            sidereon_gnss_almanac_parse(
                bad_utf8.as_ptr(),
                bad_utf8.len(),
                0,
                2450,
                ptr::null(),
                &mut handle
            ),
            SidereonStatus::InvalidArgument
        );
        let (info, payload) = crate::engine_error::snapshot_engine_error_for_test().unwrap();
        assert_eq!(info.family, SidereonEngineErrorFamily::GnssAlmanac);
        let detail: serde_json::Value = serde_json::from_str(&payload).unwrap();
        assert_eq!(detail["error"]["kind"], "invalid_utf8");

        // Null handle on records clears stale engine error and zeroes counts.
        let (mut written, mut required) = (7, 7);
        assert_eq!(
            sidereon_gnss_almanac_records(
                ptr::null(),
                ptr::null_mut(),
                0,
                &mut written,
                &mut required
            ),
            SidereonStatus::NullPointer
        );
        assert_eq!((written, required), (0, 0));
        assert!(crate::engine_error::snapshot_engine_error_for_test().is_none());

        // YUMA write refuses non-null title rather than silently ignoring it.
        let text = include_str!("../tests/fixtures/gnss_almanac/navcen_2026_w402.alm");
        assert_eq!(
            sidereon_gnss_almanac_parse(
                text.as_ptr(),
                text.len(),
                SidereonGnssAlmanacFormat::Yuma as u32,
                2450,
                ptr::null(),
                &mut handle
            ),
            SidereonStatus::Ok
        );
        assert_eq!(
            sidereon_gnss_almanac_write(
                handle,
                SidereonGnssAlmanacFormat::Yuma as u32,
                0,
                c"UNUSED.ALM".as_ptr(),
                ptr::null_mut(),
                0,
                &mut written,
                &mut required
            ),
            SidereonStatus::InvalidArgument
        );
        assert_eq!((written, required), (0, 0));
        sidereon_gnss_almanac_free(handle);
    }
}

#[test]
fn gnss_almanac_new_write_and_satellite_state_match_engine() {
    let sem_text = include_str!("../tests/fixtures/gnss_almanac/navcen_2026_w402.al3");
    let expected =
        GnssAlmanac::parse_sem_with_reference_week(sem_text, 2450, AlmanacParseOptions::default())
            .unwrap();
    let c_records: Vec<SidereonGnssAlmanacRecord> = expected
        .records
        .iter()
        .map(SidereonGnssAlmanacRecord::from)
        .collect();
    let mut handle = ptr::null_mut();
    unsafe {
        assert_eq!(
            sidereon_gnss_almanac_new(
                SidereonGnssAlmanacFormat::Sem as u32,
                c_records.as_ptr(),
                c_records.len(),
                &mut handle
            ),
            SidereonStatus::Ok
        );

        // 1. Write SEM (continuous and mod-1024, custom and NULL title) and YUMA, compare bytes.
        let constructed = GnssAlmanac::new(AlmanacFormat::Sem, expected.records.clone());
        for week_mod in [0u8, 1u8] {
            let core_opts = AlmanacWriteOptions::new().with_week_modulo_1024(week_mod == 1);
            let exp_sem = constructed
                .to_sem_with_options("TEST.ALM", core_opts)
                .unwrap();
            let (mut written, mut required) = (0, 0);
            assert_eq!(
                sidereon_gnss_almanac_write(
                    handle,
                    SidereonGnssAlmanacFormat::Sem as u32,
                    week_mod,
                    c"TEST.ALM".as_ptr(),
                    ptr::null_mut(),
                    0,
                    &mut written,
                    &mut required
                ),
                SidereonStatus::Ok
            );
            assert_eq!((written, required), (0, exp_sem.len()));
            let mut buf = vec![0u8; required];
            assert_eq!(
                sidereon_gnss_almanac_write(
                    handle,
                    SidereonGnssAlmanacFormat::Sem as u32,
                    week_mod,
                    c"TEST.ALM".as_ptr(),
                    buf.as_mut_ptr(),
                    buf.len(),
                    &mut written,
                    &mut required
                ),
                SidereonStatus::Ok
            );
            assert_eq!(written, exp_sem.len());
            assert_eq!(buf.as_slice(), exp_sem.as_bytes());

            let exp_yuma = constructed.to_yuma_with_options(core_opts).unwrap();
            let mut ybuf = vec![0u8; exp_yuma.len()];
            assert_eq!(
                sidereon_gnss_almanac_write(
                    handle,
                    SidereonGnssAlmanacFormat::Yuma as u32,
                    week_mod,
                    ptr::null(),
                    ybuf.as_mut_ptr(),
                    ybuf.len(),
                    &mut written,
                    &mut required
                ),
                SidereonStatus::Ok
            );
            assert_eq!(written, exp_yuma.len());
            assert_eq!(ybuf.as_slice(), exp_yuma.as_bytes());
        }

        // 2. Satellite state evaluation matches AlmanacRecord::satellite_state_at bit for bit.
        // GPS week 2450, toa_s + 3600 s expressed as Julian date in GPST.
        let rec0 = &expected.records[0];
        let epoch =
            sidereon_core::astro::time::instant_from_gps_week_tow(rec0.week, rec0.toa_s + 3600.0)
                .unwrap();
        let c_epoch = crate::rinex_clock::instant_to_clock_epoch(&epoch);
        let core_epoch = clock_epoch_from_c("test", "epoch", &c_epoch).unwrap();
        let exp_state = rec0.satellite_state_at(core_epoch).unwrap();
        let mut actual = std::mem::MaybeUninit::uninit();
        assert_eq!(
            sidereon_gnss_almanac_satellite_state_at(handle, 0, &c_epoch, actual.as_mut_ptr()),
            SidereonStatus::Ok
        );
        let actual = actual.assume_init();
        assert_eq!(
            actual.position_ecef_m.map(f64::to_bits),
            exp_state.position_ecef_m.as_array().map(f64::to_bits)
        );
        assert_eq!(
            actual.clock_bias_s.to_bits(),
            exp_state.clock_bias_s.to_bits()
        );
        assert_eq!(actual.tk_s.to_bits(), exp_state.tk_s.to_bits());
        sidereon_gnss_almanac_free(handle);
    }
}
