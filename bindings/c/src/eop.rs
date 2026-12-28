use super::*;
use crate::engine_error::{
    engine_error_operation_boundary, record_engine_error, SidereonEngineErrorFamily,
};
use serde_json::{json, Value};
use sidereon_core::astro::time::eop::{
    parse_eop_14_c04, parse_eop_20_c04, parse_finals2000a, parse_finals_iau1980,
    parse_iers_leap_second_dat, parse_leap_seconds_list, parse_tai_utc_dat, C04ConversionOptions,
    C04Table, EopFileError, EopFlag, FinalsConversionOptions, FinalsTable, LeapSecondFile,
    MissingFieldPolicy,
};
use sidereon_core::astro::time::scales::{LeapSecondEntry, TimeTables};

#[repr(u32)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub enum SidereonEopFileFormat {
    Finals2000a = 0,
    FinalsIau1980 = 1,
    Eop20C04 = 2,
    Eop14C04 = 3,
    LeapSecondsList = 4,
    IersLeapSecondDat = 5,
    TaiUtcDat = 6,
}

fn eop_invalid(op: &str, reason: impl std::fmt::Display) -> SidereonStatus {
    set_last_error(format!("{op}: {reason}"));
    SidereonStatus::InvalidArgument
}

fn eop_file_error_value(error: &EopFileError) -> Value {
    match error {
        EopFileError::NotUtf8 => json!({
            "kind": "not_utf8",
            "fields": {},
        }),
        EopFileError::Empty => json!({
            "kind": "empty",
            "fields": {},
        }),
        EopFileError::MalformedLine { line, reason } => json!({
            "kind": "malformed_line",
            "fields": {"line": line, "reason": reason},
        }),
        EopFileError::NonFinite { line, field } => json!({
            "kind": "non_finite",
            "fields": {"line": line, "field": field},
        }),
        EopFileError::MissingChecksum => json!({
            "kind": "missing_checksum",
            "fields": {},
        }),
        EopFileError::ChecksumMismatch {
            line,
            expected,
            computed,
        } => json!({
            "kind": "checksum_mismatch",
            "fields": {
                "line": line,
                "expected": expected,
                "computed": computed,
            },
        }),
        EopFileError::NonMonotonicEpoch { line, reason } => json!({
            "kind": "non_monotonic_epoch",
            "fields": {"line": line, "reason": reason},
        }),
        EopFileError::Conversion { reason } => json!({
            "kind": "conversion",
            "fields": {"reason": reason},
        }),
        other => json!({
            "kind": "unknown",
            "fields": {"message": other.to_string()},
        }),
    }
}

pub(crate) fn eop_error(op: &str, error: EopFileError) -> SidereonStatus {
    record_engine_error(
        SidereonEngineErrorFamily::EopFile,
        op,
        eop_file_error_value(&error),
    );
    eop_invalid(op, error)
}

enum EopRows {
    Finals(FinalsTable),
    C04(C04Table),
    Leap(LeapSecondFile),
}

/// Parsed Earth-orientation or leap-second file. Release with sidereon_eop_file_free.
pub struct SidereonEopFile {
    inner: EopRows,
}

impl SidereonEopFile {
    pub(crate) fn leap_seconds(&self) -> Option<&LeapSecondFile> {
        match &self.inner {
            EopRows::Leap(table) => Some(table),
            _ => None,
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_eop_file_parse(
    data: *const u8,
    len: usize,
    format: u32,
    out: *mut *mut SidereonEopFile,
) -> SidereonStatus {
    const OP: &str = "sidereon_eop_file_parse";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        *out = ptr::null_mut();
        let bytes = c_try!(require_slice(data, len, OP, "data"));
        let result = match format {
            0 => parse_finals2000a(bytes).map(EopRows::Finals),
            1 => parse_finals_iau1980(bytes).map(EopRows::Finals),
            2 => parse_eop_20_c04(bytes).map(EopRows::C04),
            3 => parse_eop_14_c04(bytes).map(EopRows::C04),
            4 => parse_leap_seconds_list(bytes).map(EopRows::Leap),
            5 => parse_iers_leap_second_dat(bytes).map(EopRows::Leap),
            6 => parse_tai_utc_dat(bytes).map(EopRows::Leap),
            _ => return eop_invalid(OP, "invalid EOP file format"),
        };
        let inner = c_try!(result.map_err(|e| eop_error(OP, e)));
        write_boxed_handle(out, SidereonEopFile { inner });
        SidereonStatus::Ok
    })
}

fn eop_flag(flag: Option<EopFlag>) -> Option<&'static str> {
    match flag {
        Some(EopFlag::Final) => Some("I"),
        Some(EopFlag::Predicted) => Some("P"),
        _ => None,
    }
}

fn eop_row_json(table: &EopRows, index: usize) -> Option<Value> {
    match table {
        EopRows::Finals(table) => table.rows.get(index).map(|row| {
            json!({
                    "year": row.year,
                    "month": row.month,
                    "day": row.day,
                    "mjd": row.mjd,
                    "mjd_utc": row.mjd_utc,
                    "pm_x_a_arcsec": row.pm_x_a_arcsec,
                    "pm_x_a_sigma_arcsec": row.pm_x_a_sigma_arcsec,
                    "pm_y_a_arcsec": row.pm_y_a_arcsec,
                    "pm_y_a_sigma_arcsec": row.pm_y_a_sigma_arcsec,
                    "ut1_utc_a_s": row.ut1_utc_a_s,
                    "ut1_utc_a_sigma_s": row.ut1_utc_a_sigma_s,
                    "lod_a_ms": row.lod_a_ms,
                    "lod_a_sigma_ms": row.lod_a_sigma_ms,
                    "dx_a_mas": row.dx_a_mas,
                    "dx_a_sigma_mas": row.dx_a_sigma_mas,
                    "dy_a_mas": row.dy_a_mas,
                    "dy_a_sigma_mas": row.dy_a_sigma_mas,
                    "dpsi_a_mas": row.dpsi_a_mas,
                    "dpsi_a_sigma_mas": row.dpsi_a_sigma_mas,
                    "deps_a_mas": row.deps_a_mas,
                    "deps_a_sigma_mas": row.deps_a_sigma_mas,
                    "pm_x_b_arcsec": row.pm_x_b_arcsec,
                    "pm_y_b_arcsec": row.pm_y_b_arcsec,
                    "ut1_utc_b_s": row.ut1_utc_b_s,
                    "dx_b_mas": row.dx_b_mas,
                    "dy_b_mas": row.dy_b_mas,
                    "dpsi_b_mas": row.dpsi_b_mas,
                    "deps_b_mas": row.deps_b_mas,
                    "pm_flag_a": eop_flag(row.pm_flag_a),
                    "ut1_flag_a": eop_flag(row.ut1_flag_a),
                    "celestial_flag_a": eop_flag(row.celestial_flag_a),
            })
        }),
        EopRows::C04(table) => table.rows.get(index).map(|row| {
            json!({
                    "year": row.year,
                    "month": row.month,
                    "day": row.day,
                    "hour": row.hour,
                    "mjd": row.mjd,
                    "mjd_utc": row.mjd_utc,
                    "pm_x_arcsec": row.pm_x_arcsec,
                    "pm_x_sigma_arcsec": row.pm_x_sigma_arcsec,
                    "pm_y_arcsec": row.pm_y_arcsec,
                    "pm_y_sigma_arcsec": row.pm_y_sigma_arcsec,
                    "ut1_utc_s": row.ut1_utc_s,
                    "ut1_utc_sigma_s": row.ut1_utc_sigma_s,
                    "lod_s": row.lod_s,
                    "lod_sigma_s": row.lod_sigma_s,
                    "dx_arcsec": row.dx_arcsec,
                    "dx_sigma_arcsec": row.dx_sigma_arcsec,
                    "dy_arcsec": row.dy_arcsec,
                    "dy_sigma_arcsec": row.dy_sigma_arcsec,
                    "dpsi_arcsec": row.dpsi_arcsec,
                    "dpsi_sigma_arcsec": row.dpsi_sigma_arcsec,
                    "deps_arcsec": row.deps_arcsec,
                    "deps_sigma_arcsec": row.deps_sigma_arcsec,
                    "pm_x_rate_arcsec_per_day": row.pm_x_rate_arcsec_per_day,
                    "pm_x_rate_sigma_arcsec_per_day": row.pm_x_rate_sigma_arcsec_per_day,
                    "pm_y_rate_arcsec_per_day": row.pm_y_rate_arcsec_per_day,
                    "pm_y_rate_sigma_arcsec_per_day": row.pm_y_rate_sigma_arcsec_per_day,
            })
        }),
        EopRows::Leap(table) => table.entries.get(index).map(|row| {
            json!({
                    "mjd_utc": row.mjd_utc,
                    "year": row.year,
                    "month": row.month,
                    "day": row.day,
                    "tai_utc_s": row.tai_utc_s,
                    "ntp_seconds": row.ntp_seconds,
                    "drift_ref_mjd": row.drift_ref_mjd,
                    "drift_rate_s_per_day": row.drift_rate_s_per_day,
            })
        }),
    }
}

/// Read format metadata and row count. For leap-second files this also
/// reports update and expiration information if declared.
#[no_mangle]
pub unsafe extern "C" fn sidereon_eop_file_info_json(
    file: *const SidereonEopFile,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_eop_file_info_json";
    clear_outputs!([out_written, out_required; out => len], [file]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let file = c_try!(require_ref(file, OP, "file"));
        let value = match &file.inner {
            EopRows::Finals(table) => json!({
                "convention": format!("{:?}", table.convention), "row_count": table.rows.len(),
                "first_predicted_mjd": table.first_predicted_mjd(), "last_bulletin_b_mjd": table.last_bulletin_b_mjd(),
            }),
            EopRows::C04(table) => json!({
                "series": format!("{:?}", table.series), "convention": format!("{:?}", table.convention),
                "row_count": table.rows.len(),
            }),
            EopRows::Leap(table) => json!({
                "format": format!("{:?}", table.format), "row_count": table.entries.len(),
                "updated_ntp_s": table.updated_ntp_s, "expires_ntp_s": table.expires_ntp_s,
                "expires_mjd": table.expires_mjd, "expires_date": table.expires_date,
                "sha1_digest": table.sha1_digest,
            }),
        }.to_string();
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

/// Read one row with its published column units. Blank columns are null.
#[no_mangle]
pub unsafe extern "C" fn sidereon_eop_file_row_json(
    file: *const SidereonEopFile,
    index: usize,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_eop_file_row_json";
    clear_outputs!([out_written, out_required; out => len], [file]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let file = c_try!(require_ref(file, OP, "file"));
        let Some(value) = eop_row_json(&file.inner, index) else {
            return eop_invalid(OP, "row index out of bounds");
        };
        c_try!(copy_prefix_to_c(
            OP,
            "out",
            value.to_string().as_bytes(),
            out,
            len,
            out_written,
            out_required
        ));
        SidereonStatus::Ok
    })
}

/// Look up the file's TAI - UTC offset including pre-1972 drift when present.
/// has_value reports whether the epoch is covered.
#[no_mangle]
pub unsafe extern "C" fn sidereon_eop_tai_minus_utc_at_mjd(
    file: *const SidereonEopFile,
    mjd_utc: f64,
    out: *mut f64,
    has_value: *mut u8,
) -> SidereonStatus {
    const OP: &str = "sidereon_eop_tai_minus_utc_at_mjd";
    clear_outputs!([out, has_value], [file]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let file = c_try!(require_ref(file, OP, "file"));
        let out = c_try!(require_out(out, OP, "out"));
        let has_value = c_try!(require_out(has_value, OP, "has_value"));
        let EopRows::Leap(table) = &file.inner else {
            return eop_invalid(OP, "expected a leap-second file");
        };
        if !mjd_utc.is_finite() {
            return eop_invalid(OP, "MJD must be finite");
        }
        let offset = table.tai_minus_utc_at_mjd(mjd_utc);
        *out = offset.unwrap_or(0.0);
        *has_value = u8::from(offset.is_some());
        SidereonStatus::Ok
    })
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_eop_file_free(file: *mut SidereonEopFile) {
    free_boxed(file);
}

/// What to do with a day whose length of day or celestial pole offsets are blank.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidereonEopMissingFieldPolicy {
    /// Keep the day and mark the value as missing. The engine's default. A missing
    /// length of day comes from the daily UT1-UTC values; a transformation that
    /// needs missing pole offsets is refused.
    Keep = 0,
    /// Leave the day out.
    SkipRow = 1,
    /// Take the blank value as zero.
    Zero = 2,
}

pub(crate) fn missing_field_policy_from_c(
    op: &str,
    name: &str,
    value: u32,
) -> Result<MissingFieldPolicy, SidereonStatus> {
    match value {
        v if v == SidereonEopMissingFieldPolicy::Keep as u32 => Ok(MissingFieldPolicy::Keep),
        v if v == SidereonEopMissingFieldPolicy::SkipRow as u32 => Ok(MissingFieldPolicy::SkipRow),
        v if v == SidereonEopMissingFieldPolicy::Zero as u32 => Ok(MissingFieldPolicy::Zero),
        _ => Err(eop_invalid(
            op,
            format!("{name} must be a SidereonEopMissingFieldPolicy value, got {value}"),
        )),
    }
}

/// Options for projecting parsed EOP rows to time and frame tables. Flags
/// take 0 or 1. Initialize with sidereon_eop_conversion_options_v1_default.
/// `prefer_bulletin_b` and `include_predictions` apply only to finals tables;
/// `use_pole_rates` applies only to C04 tables in `sidereon_eop_to_iers2010_provider`;
/// `skip_missing_lod` and `skip_missing_celestial_pole` apply only to
/// `sidereon_eop_to_iers2010_provider` and take a SidereonEopMissingFieldPolicy
/// value: 0, the default, keeps a row with a blank value and marks the value as
/// missing. Changing an inactive flag from its
/// default value is refused with `SIDEREON_STATUS_INVALID_ARGUMENT`.
#[repr(C)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub struct SidereonEopConversionOptionsV1 {
    pub prefer_bulletin_b: u8,
    pub include_predictions: u8,
    pub use_pole_rates: u8,
    pub skip_missing_lod: u8,
    pub skip_missing_celestial_pole: u8,
}

#[no_mangle]
pub extern "C" fn sidereon_eop_conversion_options_v1_default() -> SidereonEopConversionOptionsV1 {
    SidereonEopConversionOptionsV1 {
        prefer_bulletin_b: 1,
        include_predictions: 1,
        use_pole_rates: 1,
        skip_missing_lod: 0,
        skip_missing_celestial_pole: 0,
    }
}

fn eop_flag_bool(op: &str, name: &str, value: u8) -> Result<bool, SidereonStatus> {
    match value {
        0 => Ok(false),
        1 => Ok(true),
        _ => Err(eop_invalid(op, format!("invalid {name} flag"))),
    }
}

fn require_default_inactive_flag(
    op: &str,
    name: &str,
    value: u8,
    default: u8,
    context: &str,
) -> Result<(), SidereonStatus> {
    if value != default {
        return Err(eop_invalid(
            op,
            format!("{name} does not apply to {context}; leave it at its default ({default})"),
        ));
    }
    Ok(())
}

unsafe fn finals_iers2010_options(
    op: &str,
    options: *const SidereonEopConversionOptionsV1,
) -> Result<FinalsConversionOptions, SidereonStatus> {
    let Some(options) = options.as_ref() else {
        return Ok(FinalsConversionOptions::new());
    };
    let defaults = sidereon_eop_conversion_options_v1_default();
    let prefer_bulletin_b = eop_flag_bool(op, "prefer_bulletin_b", options.prefer_bulletin_b)?;
    let include_predictions =
        eop_flag_bool(op, "include_predictions", options.include_predictions)?;
    require_default_inactive_flag(
        op,
        "use_pole_rates",
        options.use_pole_rates,
        defaults.use_pole_rates,
        "finals tables",
    )?;
    let lod =
        missing_field_policy_from_c(op, "skip_missing_lod", u32::from(options.skip_missing_lod))?;
    let pole = missing_field_policy_from_c(
        op,
        "skip_missing_celestial_pole",
        u32::from(options.skip_missing_celestial_pole),
    )?;
    Ok(FinalsConversionOptions::new()
        .with_prefer_bulletin_b(prefer_bulletin_b)
        .with_include_predictions(include_predictions)
        .with_missing_lod(lod)
        .with_missing_celestial_pole(pole))
}

unsafe fn c04_iers2010_options(
    op: &str,
    options: *const SidereonEopConversionOptionsV1,
) -> Result<C04ConversionOptions, SidereonStatus> {
    let Some(options) = options.as_ref() else {
        return Ok(C04ConversionOptions::new());
    };
    let defaults = sidereon_eop_conversion_options_v1_default();
    require_default_inactive_flag(
        op,
        "prefer_bulletin_b",
        options.prefer_bulletin_b,
        defaults.prefer_bulletin_b,
        "C04 tables",
    )?;
    require_default_inactive_flag(
        op,
        "include_predictions",
        options.include_predictions,
        defaults.include_predictions,
        "C04 tables",
    )?;
    let use_pole_rates = eop_flag_bool(op, "use_pole_rates", options.use_pole_rates)?;
    let lod =
        missing_field_policy_from_c(op, "skip_missing_lod", u32::from(options.skip_missing_lod))?;
    let pole = missing_field_policy_from_c(
        op,
        "skip_missing_celestial_pole",
        u32::from(options.skip_missing_celestial_pole),
    )?;
    Ok(C04ConversionOptions::new()
        .with_use_pole_rates(use_pole_rates)
        .with_missing_lod(lod)
        .with_missing_celestial_pole(pole))
}

unsafe fn finals_series_options(
    op: &str,
    options: *const SidereonEopConversionOptionsV1,
    context: &str,
) -> Result<FinalsConversionOptions, SidereonStatus> {
    let Some(options) = options.as_ref() else {
        return Ok(FinalsConversionOptions::new());
    };
    let defaults = sidereon_eop_conversion_options_v1_default();
    let prefer_bulletin_b = eop_flag_bool(op, "prefer_bulletin_b", options.prefer_bulletin_b)?;
    let include_predictions =
        eop_flag_bool(op, "include_predictions", options.include_predictions)?;
    require_default_inactive_flag(
        op,
        "use_pole_rates",
        options.use_pole_rates,
        defaults.use_pole_rates,
        context,
    )?;
    require_default_inactive_flag(
        op,
        "skip_missing_lod",
        options.skip_missing_lod,
        defaults.skip_missing_lod,
        context,
    )?;
    require_default_inactive_flag(
        op,
        "skip_missing_celestial_pole",
        options.skip_missing_celestial_pole,
        defaults.skip_missing_celestial_pole,
        context,
    )?;
    Ok(FinalsConversionOptions::new()
        .with_prefer_bulletin_b(prefer_bulletin_b)
        .with_include_predictions(include_predictions))
}

unsafe fn reject_non_default_c04_series_options(
    op: &str,
    options: *const SidereonEopConversionOptionsV1,
    context: &str,
) -> Result<(), SidereonStatus> {
    let Some(options) = options.as_ref() else {
        return Ok(());
    };
    let defaults = sidereon_eop_conversion_options_v1_default();
    require_default_inactive_flag(
        op,
        "prefer_bulletin_b",
        options.prefer_bulletin_b,
        defaults.prefer_bulletin_b,
        context,
    )?;
    require_default_inactive_flag(
        op,
        "include_predictions",
        options.include_predictions,
        defaults.include_predictions,
        context,
    )?;
    require_default_inactive_flag(
        op,
        "use_pole_rates",
        options.use_pole_rates,
        defaults.use_pole_rates,
        context,
    )?;
    require_default_inactive_flag(
        op,
        "skip_missing_lod",
        options.skip_missing_lod,
        defaults.skip_missing_lod,
        context,
    )?;
    require_default_inactive_flag(
        op,
        "skip_missing_celestial_pole",
        options.skip_missing_celestial_pole,
        defaults.skip_missing_celestial_pole,
        context,
    )?;
    Ok(())
}

pub(crate) fn eop_leap_steps(
    op: &str,
    file: Option<&SidereonEopFile>,
) -> Result<Vec<LeapSecondEntry>, SidereonStatus> {
    match file.map(|file| &file.inner) {
        Some(EopRows::Leap(table)) => Ok(table.to_leap_second_entries()),
        None => Ok(TimeTables::embedded().leap_seconds.to_vec()),
        _ => Err(eop_invalid(op, "expected a leap-second file")),
    }
}

/// The UT1 entries of a file. `context` names their use in a refusal of an option.
pub(crate) unsafe fn eop_ut1_entries(
    op: &str,
    file: &SidereonEopFile,
    options: *const SidereonEopConversionOptionsV1,
    context: &str,
) -> Result<Vec<sidereon_core::astro::time::Ut1Entry>, SidereonStatus> {
    match &file.inner {
        EopRows::Finals(table) => {
            let finals = finals_series_options(op, options, &format!("finals {context}"))?;
            Ok(table.to_ut1_entries(&finals))
        }
        EopRows::C04(table) => {
            reject_non_default_c04_series_options(op, options, &format!("C04 {context}"))?;
            table.to_ut1_entries().map_err(|e| eop_error(op, e))
        }
        _ => Err(eop_invalid(op, "expected an Earth orientation file")),
    }
}

type EopConversion<T> = Result<Result<T, EopFileError>, SidereonStatus>;

/// The pole coordinates of a file, with the options of its polar motion provider.
pub(crate) unsafe fn eop_polar_motion_samples(
    op: &str,
    file: &SidereonEopFile,
    options: *const SidereonEopConversionOptionsV1,
    leaps: &[LeapSecondEntry],
) -> EopConversion<Vec<sidereon_core::astro::frames::PolarMotionSample>> {
    match &file.inner {
        EopRows::Finals(table) => {
            let finals = finals_series_options(op, options, "finals polar-motion conversion")?;
            Ok(table.to_polar_motion_samples(leaps, &finals))
        }
        EopRows::C04(table) => {
            reject_non_default_c04_series_options(op, options, "C04 polar-motion conversion")?;
            Ok(table.to_polar_motion_samples(leaps))
        }
        _ => Err(eop_invalid(op, "expected an Earth orientation file")),
    }
}

/// The daily samples of a file, with the options of its IERS 2010 provider.
pub(crate) unsafe fn eop_iers2010_samples(
    op: &str,
    file: &SidereonEopFile,
    options: *const SidereonEopConversionOptionsV1,
) -> EopConversion<Vec<sidereon_core::astro::frames::Iers2010EopSample>> {
    match &file.inner {
        EopRows::Finals(table) => {
            Ok(table.to_iers2010_samples(&finals_iers2010_options(op, options)?))
        }
        EopRows::C04(table) => Ok(table.to_iers2010_samples(&c04_iers2010_options(op, options)?)),
        _ => Err(eop_invalid(op, "expected an Earth orientation file")),
    }
}

/// Build an IERS 2010 provider for the frame and propagation APIs. NULL leap
/// file uses the embedded leap-second table. NULL options use defaults.
#[no_mangle]
pub unsafe extern "C" fn sidereon_eop_to_iers2010_provider(
    file: *const SidereonEopFile,
    leap_file: *const SidereonEopFile,
    options: *const SidereonEopConversionOptionsV1,
    out: *mut *mut SidereonIers2010EarthOrientationProvider,
) -> SidereonStatus {
    const OP: &str = "sidereon_eop_to_iers2010_provider";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        *out = ptr::null_mut();
        let file = c_try!(require_ref(file, OP, "file"));
        let leaps = c_try!(eop_leap_steps(OP, leap_file.as_ref()));
        let result = match &file.inner {
            EopRows::Finals(table) => {
                let finals = c_try!(finals_iers2010_options(OP, options));
                table.to_iers2010_provider_with_leap_seconds(leaps, &finals)
            }
            EopRows::C04(table) => {
                let c04 = c_try!(c04_iers2010_options(OP, options));
                table.to_iers2010_provider_with_leap_seconds(leaps, &c04)
            }
            _ => return eop_invalid(OP, "expected an Earth orientation file"),
        };
        let inner = c_try!(result.map_err(|e| eop_error(OP, e)));
        write_boxed_handle(
            out,
            SidereonIers2010EarthOrientationProvider {
                inner: Arc::new(inner),
            },
        );
        SidereonStatus::Ok
    })
}

/// Calculate split time scales using the supplied Earth orientation table and
/// optional leap-second file. NULL leap file uses embedded leap seconds.
/// The resulting SidereonTimeScales can be passed to the frame functions.
#[no_mangle]
pub unsafe extern "C" fn sidereon_timescales_from_scale_with_eop(
    scale: u32,
    civil: SidereonClockCivilEpoch,
    file: *const SidereonEopFile,
    leap_file: *const SidereonEopFile,
    options: *const SidereonEopConversionOptionsV1,
    out: *mut SidereonTimeScales,
) -> SidereonStatus {
    const OP: &str = "sidereon_timescales_from_scale_with_eop";
    clear_outputs!([out], [file, leap_file, options]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let file = c_try!(require_ref(file, OP, "file"));
        let out = c_try!(require_out(out, OP, "out"));
        let scale = c_try!(time_scale_from_c_code(OP, "scale", scale));
        let ut1 = c_try!(eop_ut1_entries(OP, file, options, "time-scale conversion"));
        let leaps = c_try!(eop_leap_steps(OP, leap_file.as_ref()));
        let tables =
            c_try!(TimeTables::new(&leaps, &ut1)
                .map_err(|e| crate::time::map_time_coverage_error(OP, e)));
        let result = c_try!(CoreTimeScales::from_scale_with_tables(
            scale,
            civil.year,
            i32::from(civil.month),
            i32::from(civil.day),
            i32::from(civil.hour),
            i32::from(civil.minute),
            civil.second,
            tables,
        )
        .map_err(|e| crate::time::map_time_coverage_error(OP, e)));
        *out = SidereonTimeScales::from_core(&result);
        SidereonStatus::Ok
    })
}

#[test]
fn eop_finals_and_loaded_time_scales_match_engine() {
    let bytes = include_bytes!("../tests/fixtures/eop/finals2000A_daily_excerpt.txt");
    let core = parse_finals2000a(bytes).unwrap();
    let row = core
        .rows
        .iter()
        .find(|row| row.ut1_utc_a_s.is_some())
        .unwrap();
    let civil = SidereonClockCivilEpoch {
        year: row.year,
        month: row.month,
        day: row.day,
        hour: 0,
        minute: 0,
        second: 0.0,
    };
    let ut1 = core.to_ut1_entries(&FinalsConversionOptions::default());
    let tables = TimeTables::new(TimeTables::embedded().leap_seconds, &ut1).unwrap();
    let expected = CoreTimeScales::from_utc_with_tables(
        civil.year,
        i32::from(civil.month),
        i32::from(civil.day),
        0,
        0,
        0.0,
        tables,
    )
    .unwrap();
    unsafe {
        let mut handle = ptr::null_mut();
        let mut out = std::mem::MaybeUninit::uninit();
        assert_eq!(
            sidereon_eop_file_parse(bytes.as_ptr(), bytes.len(), 0, &mut handle),
            SidereonStatus::Ok
        );
        assert_eq!(
            sidereon_timescales_from_scale_with_eop(
                SidereonTimeScale::Utc as u32,
                civil,
                handle,
                ptr::null(),
                ptr::null(),
                out.as_mut_ptr()
            ),
            SidereonStatus::Ok
        );
        let out = out.assume_init();
        assert_eq!(out.ut1_fraction.to_bits(), expected.ut1_fraction.to_bits());
        assert_eq!(out.tt_fraction.to_bits(), expected.tt_fraction.to_bits());
        sidereon_eop_file_free(handle);
    }
}

use sidereon_core::astro::frames::{
    EarthOrientationProvider, PolarMotionSeriesEarthOrientationProvider,
};

/// Skyfield-style Earth orientation with caller-loaded polar motion and UT1.
/// Release with sidereon_eop_polar_motion_provider_free.
pub struct SidereonEopPolarMotionProvider {
    pub(crate) inner: PolarMotionSeriesEarthOrientationProvider,
}

/// Build a polar-motion-series provider from a C04 or finals table.
/// NULL leap file uses embedded leap seconds.
#[no_mangle]
pub unsafe extern "C" fn sidereon_eop_to_polar_motion_provider(
    file: *const SidereonEopFile,
    leap_file: *const SidereonEopFile,
    options: *const SidereonEopConversionOptionsV1,
    out: *mut *mut SidereonEopPolarMotionProvider,
) -> SidereonStatus {
    const OP: &str = "sidereon_eop_to_polar_motion_provider";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        *out = ptr::null_mut();
        let file = c_try!(require_ref(file, OP, "file"));
        let leaps = c_try!(eop_leap_steps(OP, leap_file.as_ref()));
        let converted = match &file.inner {
            EopRows::Finals(table) => {
                let finals = c_try!(finals_series_options(
                    OP,
                    options,
                    "finals polar-motion conversion"
                ));
                table.to_polar_motion_provider(leaps, &finals)
            }
            EopRows::C04(table) => {
                c_try!(reject_non_default_c04_series_options(
                    OP,
                    options,
                    "C04 polar-motion conversion"
                ));
                table.to_polar_motion_provider(leaps)
            }
            _ => return eop_invalid(OP, "expected an Earth orientation file"),
        };
        let inner = c_try!(converted.map_err(|e| eop_error(OP, e)));
        write_boxed_handle(out, SidereonEopPolarMotionProvider { inner });
        SidereonStatus::Ok
    })
}

/// Evaluate terrestrial orientation at TDB seconds since J2000.
#[no_mangle]
pub unsafe extern "C" fn sidereon_eop_polar_motion_provider_orientation_at_tdb_seconds(
    provider: *const SidereonEopPolarMotionProvider,
    epoch_tdb_seconds: f64,
    out: *mut SidereonEarthOrientation,
) -> SidereonStatus {
    const OP: &str = "sidereon_eop_polar_motion_provider_orientation_at_tdb_seconds";
    clear_outputs!([out], [provider]);
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let provider = c_try!(require_ref(provider, OP, "provider"));
        let out = c_try!(require_out(out, OP, "out"));
        let orientation = c_try!(provider
            .inner
            .orientation_at_tdb_seconds(epoch_tdb_seconds)
            .map_err(|e| map_frame_transform_error(OP, e)));
        *out = crate::iers2010::orientation_to_c(&orientation);
        SidereonStatus::Ok
    })
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_eop_polar_motion_provider_free(
    provider: *mut SidereonEopPolarMotionProvider,
) {
    free_boxed(provider);
}

#[test]
fn eop_errors_record_engine_families_and_clear_stale_state() {
    unsafe {
        // 1. Malformed finals line records EopFile with line and reason.
        let bad_finals = b"not a valid finals record\n";
        let mut handle = ptr::null_mut();
        assert_eq!(
            sidereon_eop_file_parse(bad_finals.as_ptr(), bad_finals.len(), 0, &mut handle),
            SidereonStatus::InvalidArgument
        );
        let (info, payload) = crate::engine_error::snapshot_engine_error_for_test().unwrap();
        assert_eq!(info.family, SidereonEngineErrorFamily::EopFile);
        let detail: serde_json::Value = serde_json::from_str(&payload).unwrap();
        assert_eq!(detail["error"]["kind"], "malformed_line");
        assert_eq!(detail["error"]["fields"]["line"], 1);
        assert!(detail["error"]["fields"]["reason"].is_string());

        // 2. Leap-seconds list checksum mismatch records expected and computed digests.
        let bad_checksum = b"#$ 3900000000\n#@ 4100000000\n2272060800 10\n#h 00000000 00000000 00000000 00000000 00000000\n";
        assert_eq!(
            sidereon_eop_file_parse(
                bad_checksum.as_ptr(),
                bad_checksum.len(),
                SidereonEopFileFormat::LeapSecondsList as u32,
                &mut handle
            ),
            SidereonStatus::InvalidArgument
        );
        let (info, payload) = crate::engine_error::snapshot_engine_error_for_test().unwrap();
        assert_eq!(info.family, SidereonEngineErrorFamily::EopFile);
        let detail: serde_json::Value = serde_json::from_str(&payload).unwrap();
        assert_eq!(detail["error"]["kind"], "checksum_mismatch");
        assert_eq!(detail["error"]["fields"]["line"], 4);
        assert!(detail["error"]["fields"]["expected"].is_string());
        assert!(detail["error"]["fields"]["computed"].is_string());

        // 3. Early null failure on info_json clears stale engine error and zeroes counts.
        let (mut written, mut required) = (5, 5);
        assert_eq!(
            sidereon_eop_file_info_json(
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

        // 4. Out-of-coverage epoch in sidereon_timescales_from_scale_with_eop records TimeCoverage.
        let bytes = include_bytes!("../tests/fixtures/eop/finals2000A_daily_excerpt.txt");
        assert_eq!(
            sidereon_eop_file_parse(bytes.as_ptr(), bytes.len(), 0, &mut handle),
            SidereonStatus::Ok
        );
        let far_past = SidereonClockCivilEpoch {
            year: 1990,
            month: 1,
            day: 1,
            hour: 0,
            minute: 0,
            second: 0.0,
        };
        let mut ts = std::mem::MaybeUninit::uninit();
        assert_eq!(
            sidereon_timescales_from_scale_with_eop(
                SidereonTimeScale::Utc as u32,
                far_past,
                handle,
                ptr::null(),
                ptr::null(),
                ts.as_mut_ptr()
            ),
            SidereonStatus::Ut1OutsideCoverage
        );
        let (info, payload) = crate::engine_error::snapshot_engine_error_for_test().unwrap();
        assert_eq!(info.family, SidereonEngineErrorFamily::TimeCoverage);
        let detail: serde_json::Value = serde_json::from_str(&payload).unwrap();
        assert_eq!(detail["error"]["kind"], "outside_coverage");
        assert_eq!(detail["error"]["fields"]["reason"], "before_coverage");

        // 5. Out-of-bounds row_json clears stale TimeCoverage error.
        assert_eq!(
            sidereon_eop_file_row_json(
                handle,
                999_999,
                ptr::null_mut(),
                0,
                &mut written,
                &mut required
            ),
            SidereonStatus::InvalidArgument
        );
        assert!(crate::engine_error::snapshot_engine_error_for_test().is_none());
        sidereon_eop_file_free(handle);
    }
}

#[test]
fn eop_conversion_options_refuse_inactive_flags() {
    let finals_bytes = include_bytes!("../tests/fixtures/eop/finals2000A_daily_excerpt.txt");
    let c04_bytes = include_bytes!("../tests/fixtures/eop/eopc04_20_excerpt.txt");
    let civil = SidereonClockCivilEpoch {
        year: 2026,
        month: 11,
        day: 16,
        hour: 12,
        minute: 0,
        second: 0.0,
    };
    unsafe {
        let mut finals = ptr::null_mut();
        let mut c04 = ptr::null_mut();
        assert_eq!(
            sidereon_eop_file_parse(
                finals_bytes.as_ptr(),
                finals_bytes.len(),
                SidereonEopFileFormat::Finals2000a as u32,
                &mut finals
            ),
            SidereonStatus::Ok
        );
        assert_eq!(
            sidereon_eop_file_parse(
                c04_bytes.as_ptr(),
                c04_bytes.len(),
                SidereonEopFileFormat::Eop20C04 as u32,
                &mut c04
            ),
            SidereonStatus::Ok
        );

        let mut iers = ptr::null_mut();
        let mut pm = ptr::null_mut();
        let mut ts = std::mem::MaybeUninit::uninit();

        // Finals -> IERS2010 refuses non-default use_pole_rates.
        let mut opts = sidereon_eop_conversion_options_v1_default();
        opts.use_pole_rates = 0;
        assert_eq!(
            sidereon_eop_to_iers2010_provider(finals, ptr::null(), &opts, &mut iers),
            SidereonStatus::InvalidArgument
        );
        assert!(iers.is_null());

        // C04 -> IERS2010 refuses non-default prefer_bulletin_b and include_predictions,
        // while accepting active use_pole_rates = 0.
        let mut opts = sidereon_eop_conversion_options_v1_default();
        opts.prefer_bulletin_b = 0;
        assert_eq!(
            sidereon_eop_to_iers2010_provider(c04, ptr::null(), &opts, &mut iers),
            SidereonStatus::InvalidArgument
        );
        let mut opts = sidereon_eop_conversion_options_v1_default();
        opts.include_predictions = 0;
        assert_eq!(
            sidereon_eop_to_iers2010_provider(c04, ptr::null(), &opts, &mut iers),
            SidereonStatus::InvalidArgument
        );
        let mut opts = sidereon_eop_conversion_options_v1_default();
        opts.use_pole_rates = 0;
        assert_eq!(
            sidereon_eop_to_iers2010_provider(c04, ptr::null(), &opts, &mut iers),
            SidereonStatus::Ok
        );
        crate::iers2010::sidereon_iers2010_earth_orientation_provider_free(iers);

        // Finals -> timescales / polar motion refuse non-default skip_missing_lod,
        // skip_missing_celestial_pole, and use_pole_rates.
        for bad in [
            {
                let mut o = sidereon_eop_conversion_options_v1_default();
                o.skip_missing_lod = 1;
                o
            },
            {
                let mut o = sidereon_eop_conversion_options_v1_default();
                o.skip_missing_celestial_pole = 1;
                o
            },
            {
                let mut o = sidereon_eop_conversion_options_v1_default();
                o.use_pole_rates = 0;
                o
            },
        ] {
            assert_eq!(
                sidereon_timescales_from_scale_with_eop(
                    SidereonTimeScale::Utc as u32,
                    civil,
                    finals,
                    ptr::null(),
                    &bad,
                    ts.as_mut_ptr()
                ),
                SidereonStatus::InvalidArgument
            );
            assert_eq!(
                sidereon_eop_to_polar_motion_provider(finals, ptr::null(), &bad, &mut pm),
                SidereonStatus::InvalidArgument
            );
        }

        // C04 -> timescales / polar motion accept NULL or default, refuse any non-default flag.
        let defaults = sidereon_eop_conversion_options_v1_default();
        assert_eq!(
            sidereon_timescales_from_scale_with_eop(
                SidereonTimeScale::Utc as u32,
                civil,
                c04,
                ptr::null(),
                &defaults,
                ts.as_mut_ptr()
            ),
            SidereonStatus::Ok
        );
        assert_eq!(
            sidereon_eop_to_polar_motion_provider(c04, ptr::null(), &defaults, &mut pm),
            SidereonStatus::Ok
        );
        sidereon_eop_polar_motion_provider_free(pm);

        let mut opts = defaults;
        opts.use_pole_rates = 0;
        assert_eq!(
            sidereon_timescales_from_scale_with_eop(
                SidereonTimeScale::Utc as u32,
                civil,
                c04,
                ptr::null(),
                &opts,
                ts.as_mut_ptr()
            ),
            SidereonStatus::InvalidArgument
        );
        assert_eq!(
            sidereon_eop_to_polar_motion_provider(c04, ptr::null(), &opts, &mut pm),
            SidereonStatus::InvalidArgument
        );

        sidereon_eop_file_free(finals);
        sidereon_eop_file_free(c04);
    }
}

#[test]
fn eop_all_formats_info_rows_leaps_and_providers_match_engine() {
    let fixtures: [(SidereonEopFileFormat, &[u8]); 7] = [
        (
            SidereonEopFileFormat::Finals2000a,
            include_bytes!("../tests/fixtures/eop/finals2000A_daily_excerpt.txt"),
        ),
        (
            SidereonEopFileFormat::FinalsIau1980,
            include_bytes!("../tests/fixtures/eop/finals_iau1980_excerpt.txt"),
        ),
        (
            SidereonEopFileFormat::Eop20C04,
            include_bytes!("../tests/fixtures/eop/eopc04_20_excerpt.txt"),
        ),
        (
            SidereonEopFileFormat::Eop14C04,
            include_bytes!("../tests/fixtures/eop/eopc04_14_iau2000_excerpt.txt"),
        ),
        (
            SidereonEopFileFormat::LeapSecondsList,
            include_bytes!("../tests/fixtures/eop/iers_leap-seconds.list"),
        ),
        (
            SidereonEopFileFormat::IersLeapSecondDat,
            include_bytes!("../tests/fixtures/eop/Leap_Second.dat"),
        ),
        (
            SidereonEopFileFormat::TaiUtcDat,
            include_bytes!("../tests/fixtures/eop/tai-utc.dat"),
        ),
    ];

    unsafe {
        // 1. Parse every format and check info_json and row_json against engine counts and fields.
        for (fmt, bytes) in fixtures {
            let mut handle = ptr::null_mut();
            assert_eq!(
                sidereon_eop_file_parse(bytes.as_ptr(), bytes.len(), fmt as u32, &mut handle),
                SidereonStatus::Ok
            );
            let (mut written, mut required) = (0, 0);
            assert_eq!(
                sidereon_eop_file_info_json(
                    handle,
                    ptr::null_mut(),
                    0,
                    &mut written,
                    &mut required
                ),
                SidereonStatus::Ok
            );
            let mut buf = vec![0u8; required];
            assert_eq!(
                sidereon_eop_file_info_json(
                    handle,
                    buf.as_mut_ptr(),
                    buf.len(),
                    &mut written,
                    &mut required
                ),
                SidereonStatus::Ok
            );
            let info: serde_json::Value = serde_json::from_slice(&buf[..written]).unwrap();
            let row_count = info["row_count"].as_u64().unwrap() as usize;
            let expected_count = match fmt {
                SidereonEopFileFormat::Finals2000a => parse_finals2000a(bytes).unwrap().rows.len(),
                SidereonEopFileFormat::FinalsIau1980 => {
                    parse_finals_iau1980(bytes).unwrap().rows.len()
                }
                SidereonEopFileFormat::Eop20C04 => parse_eop_20_c04(bytes).unwrap().rows.len(),
                SidereonEopFileFormat::Eop14C04 => parse_eop_14_c04(bytes).unwrap().rows.len(),
                SidereonEopFileFormat::LeapSecondsList => {
                    parse_leap_seconds_list(bytes).unwrap().entries.len()
                }
                SidereonEopFileFormat::IersLeapSecondDat => {
                    parse_iers_leap_second_dat(bytes).unwrap().entries.len()
                }
                SidereonEopFileFormat::TaiUtcDat => parse_tai_utc_dat(bytes).unwrap().entries.len(),
            };
            assert_eq!(row_count, expected_count);

            assert_eq!(
                sidereon_eop_file_row_json(
                    handle,
                    0,
                    ptr::null_mut(),
                    0,
                    &mut written,
                    &mut required
                ),
                SidereonStatus::Ok
            );
            let mut rbuf = vec![0u8; required];
            assert_eq!(
                sidereon_eop_file_row_json(
                    handle,
                    0,
                    rbuf.as_mut_ptr(),
                    rbuf.len(),
                    &mut written,
                    &mut required
                ),
                SidereonStatus::Ok
            );
            let row: serde_json::Value = serde_json::from_slice(&rbuf[..written]).unwrap();
            assert!(row["mjd_utc"].is_i64());
            sidereon_eop_file_free(handle);
        }

        // 2. tai_minus_utc_at_mjd on tai-utc.dat (pre-1972 drift, post-1972 integer step, uncovered).
        let tai_bytes = include_bytes!("../tests/fixtures/eop/tai-utc.dat");
        let core_tai = parse_tai_utc_dat(tai_bytes).unwrap();
        let mut tai_handle = ptr::null_mut();
        assert_eq!(
            sidereon_eop_file_parse(
                tai_bytes.as_ptr(),
                tai_bytes.len(),
                SidereonEopFileFormat::TaiUtcDat as u32,
                &mut tai_handle
            ),
            SidereonStatus::Ok
        );
        for mjd in [40000.5, 58000.0, 30000.0] {
            let mut offset = 0.0;
            let mut has_val = 99u8;
            assert_eq!(
                sidereon_eop_tai_minus_utc_at_mjd(tai_handle, mjd, &mut offset, &mut has_val),
                SidereonStatus::Ok
            );
            let exp = core_tai.tai_minus_utc_at_mjd(mjd);
            assert_eq!(has_val, u8::from(exp.is_some()));
            assert_eq!(offset.to_bits(), exp.unwrap_or(0.0).to_bits());
        }
        sidereon_eop_file_free(tai_handle);

        // 3. IERS2010 and PolarMotion providers from EOP 20 C04 + loaded leap-seconds.list.
        let c04_bytes = include_bytes!("../tests/fixtures/eop/eopc04_20_excerpt.txt");
        let leap_bytes = include_bytes!("../tests/fixtures/eop/iers_leap-seconds.list");
        let core_c04 = parse_eop_20_c04(c04_bytes).unwrap();
        let core_leaps = parse_leap_seconds_list(leap_bytes).unwrap();
        let leap_entries = core_leaps.to_leap_second_entries();
        let mut c04_handle = ptr::null_mut();
        let mut leap_handle = ptr::null_mut();
        assert_eq!(
            sidereon_eop_file_parse(
                c04_bytes.as_ptr(),
                c04_bytes.len(),
                SidereonEopFileFormat::Eop20C04 as u32,
                &mut c04_handle
            ),
            SidereonStatus::Ok
        );
        assert_eq!(
            sidereon_eop_file_parse(
                leap_bytes.as_ptr(),
                leap_bytes.len(),
                SidereonEopFileFormat::LeapSecondsList as u32,
                &mut leap_handle
            ),
            SidereonStatus::Ok
        );

        let mut iers = ptr::null_mut();
        assert_eq!(
            sidereon_eop_to_iers2010_provider(c04_handle, leap_handle, ptr::null(), &mut iers),
            SidereonStatus::Ok
        );
        let core_iers = core_c04
            .to_iers2010_provider_with_leap_seconds(
                leap_entries.clone(),
                &C04ConversionOptions::new(),
            )
            .unwrap();
        let tdb_s = (61360.5 - 51544.5) * 86_400.0;
        let exp_iers = core_iers.orientation_at_tdb_seconds(tdb_s).unwrap();
        let mut actual_iers = std::mem::MaybeUninit::uninit();
        assert_eq!(
            crate::iers2010::sidereon_iers2010_earth_orientation_provider_orientation_at_tdb_seconds(
                iers,
                tdb_s,
                actual_iers.as_mut_ptr()
            ),
            SidereonStatus::Ok
        );
        let actual_iers = actual_iers.assume_init();
        let exp_iers_pole = exp_iers.polar_motion();
        assert_eq!(
            actual_iers.polar_motion_rad.map(f64::to_bits),
            [
                exp_iers_pole.xp_rad.to_bits(),
                exp_iers_pole.yp_rad.to_bits()
            ]
        );
        assert_eq!(
            actual_iers
                .earth_rotation_vector_itrf_rad_s
                .map(f64::to_bits),
            exp_iers
                .earth_rotation_vector_itrf_rad_s()
                .map(f64::to_bits)
        );
        assert_eq!(
            actual_iers
                .gcrf_to_itrf_matrix
                .map(|row| row.map(f64::to_bits)),
            exp_iers
                .gcrf_to_itrf_matrix()
                .map(|row| row.map(f64::to_bits))
        );
        crate::iers2010::sidereon_iers2010_earth_orientation_provider_free(iers);

        let mut pm = ptr::null_mut();
        assert_eq!(
            sidereon_eop_to_polar_motion_provider(c04_handle, leap_handle, ptr::null(), &mut pm),
            SidereonStatus::Ok
        );
        let core_pm = core_c04.to_polar_motion_provider(leap_entries).unwrap();
        let exp_pm = core_pm.orientation_at_tdb_seconds(tdb_s).unwrap();
        let mut actual_pm = std::mem::MaybeUninit::uninit();
        assert_eq!(
            sidereon_eop_polar_motion_provider_orientation_at_tdb_seconds(
                pm,
                tdb_s,
                actual_pm.as_mut_ptr()
            ),
            SidereonStatus::Ok
        );
        let actual_pm = actual_pm.assume_init();
        let exp_pm_pole = exp_pm.polar_motion();
        assert_eq!(
            actual_pm.polar_motion_rad.map(f64::to_bits),
            [exp_pm_pole.xp_rad.to_bits(), exp_pm_pole.yp_rad.to_bits()]
        );
        assert_eq!(
            actual_pm.earth_rotation_vector_itrf_rad_s.map(f64::to_bits),
            exp_pm.earth_rotation_vector_itrf_rad_s().map(f64::to_bits)
        );
        assert_eq!(
            actual_pm
                .gcrf_to_itrf_matrix
                .map(|row| row.map(f64::to_bits)),
            exp_pm
                .gcrf_to_itrf_matrix()
                .map(|row| row.map(f64::to_bits))
        );
        sidereon_eop_polar_motion_provider_free(pm);

        sidereon_eop_file_free(c04_handle);
        sidereon_eop_file_free(leap_handle);
    }
}

#[test]
fn eop_timescales_invalid_tables_and_civil_epochs_record_time_coverage_kinds() {
    let bytes = include_bytes!("../tests/fixtures/eop/finals2000A_daily_excerpt.txt");
    let first_line_end = bytes
        .iter()
        .position(|&b| b == b'\n')
        .map_or(bytes.len(), |idx| idx + 1);
    let single_row = &bytes[..first_line_end];

    let assert_time_coverage_kind = |expected_kind: &str| {
        let (info, payload) = crate::engine_error::snapshot_engine_error_for_test()
            .expect("expected TimeCoverage error");
        assert_eq!(info.family, SidereonEngineErrorFamily::TimeCoverage);
        let detail: serde_json::Value = serde_json::from_str(&payload).unwrap();
        assert_eq!(detail["error"]["kind"], "invalid_input");
        assert_eq!(detail["error"]["fields"]["kind"], expected_kind);
    };

    unsafe {
        // 1. Single-row UT1 table triggers TimeScaleInputErrorKind::Missing ("missing").
        let mut short_handle = ptr::null_mut();
        assert_eq!(
            sidereon_eop_file_parse(
                single_row.as_ptr(),
                single_row.len(),
                SidereonEopFileFormat::Finals2000a as u32,
                &mut short_handle
            ),
            SidereonStatus::Ok
        );
        let valid_civil = SidereonClockCivilEpoch {
            year: 2026,
            month: 11,
            day: 1,
            hour: 0,
            minute: 0,
            second: 0.0,
        };
        let mut ts = std::mem::MaybeUninit::uninit();
        assert_eq!(
            sidereon_timescales_from_scale_with_eop(
                SidereonTimeScale::Utc as u32,
                valid_civil,
                short_handle,
                ptr::null(),
                ptr::null(),
                ts.as_mut_ptr()
            ),
            SidereonStatus::InvalidArgument
        );
        assert_time_coverage_kind("missing");
        sidereon_eop_file_free(short_handle);

        // 2. Full table with invalid civil date (2001-02-29), invalid civil time, and NaN second.
        let mut handle = ptr::null_mut();
        assert_eq!(
            sidereon_eop_file_parse(
                bytes.as_ptr(),
                bytes.len(),
                SidereonEopFileFormat::Finals2000a as u32,
                &mut handle
            ),
            SidereonStatus::Ok
        );
        let bad_date = SidereonClockCivilEpoch {
            year: 2001,
            month: 2,
            day: 29,
            hour: 0,
            minute: 0,
            second: 0.0,
        };
        assert_eq!(
            sidereon_timescales_from_scale_with_eop(
                SidereonTimeScale::Utc as u32,
                bad_date,
                handle,
                ptr::null(),
                ptr::null(),
                ts.as_mut_ptr()
            ),
            SidereonStatus::InvalidArgument
        );
        assert_time_coverage_kind("invalid_civil_date");

        let bad_time = SidereonClockCivilEpoch {
            year: 2026,
            month: 11,
            day: 1,
            hour: 25,
            minute: 0,
            second: 0.0,
        };
        assert_eq!(
            sidereon_timescales_from_scale_with_eop(
                SidereonTimeScale::Utc as u32,
                bad_time,
                handle,
                ptr::null(),
                ptr::null(),
                ts.as_mut_ptr()
            ),
            SidereonStatus::InvalidArgument
        );
        assert_time_coverage_kind("invalid_civil_time");

        let bad_leap_second = SidereonClockCivilEpoch {
            year: 2026,
            month: 11,
            day: 1,
            hour: 23,
            minute: 59,
            second: 60.5,
        };
        assert_eq!(
            sidereon_timescales_from_scale_with_eop(
                SidereonTimeScale::Utc as u32,
                bad_leap_second,
                handle,
                ptr::null(),
                ptr::null(),
                ts.as_mut_ptr()
            ),
            SidereonStatus::InvalidArgument
        );
        assert_time_coverage_kind("invalid_civil_time");

        let nan_second = SidereonClockCivilEpoch {
            year: 2026,
            month: 11,
            day: 1,
            hour: 0,
            minute: 0,
            second: f64::NAN,
        };
        assert_eq!(
            sidereon_timescales_from_scale_with_eop(
                SidereonTimeScale::Utc as u32,
                nan_second,
                handle,
                ptr::null(),
                ptr::null(),
                ts.as_mut_ptr()
            ),
            SidereonStatus::InvalidArgument
        );
        assert_time_coverage_kind("non_finite");

        sidereon_eop_file_free(handle);
    }
}
