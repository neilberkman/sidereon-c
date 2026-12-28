use super::*;

pub struct SidereonExactEpoch {
    pub(crate) inner: sidereon_core::astro::time::ExactEpoch,
}

pub struct SidereonExactEpochQuery {
    pub(crate) inner: sidereon_core::astro::time::ExactEpochQuery,
}

/// A continuous epoch with separate integer and fractional seconds for RTKLIB
/// time arithmetic. Whole seconds are measured from J2000 in the time system
/// of the source product. Compare fields by value.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SidereonRtklibEpoch {
    /// Whole seconds since J2000.
    pub whole_j2000_s: i64,
    /// Fractional seconds, normally in `[0, 1)` (arithmetic may reach `1.0`).
    pub fraction_s: f64,
}

pub(crate) fn rtklib_epoch_to_c(
    epoch: sidereon_core::astro::time::RtklibEpoch,
) -> SidereonRtklibEpoch {
    let (whole_j2000_s, fraction_s) = epoch.parts();
    SidereonRtklibEpoch {
        whole_j2000_s,
        fraction_s,
    }
}

pub(crate) fn rtklib_epoch_from_c(
    fn_name: &str,
    arg_name: &str,
    epoch: SidereonRtklibEpoch,
) -> Result<sidereon_core::astro::time::RtklibEpoch, SidereonStatus> {
    if let Some(value) =
        sidereon_core::astro::time::RtklibEpoch::new(epoch.whole_j2000_s, epoch.fraction_s)
    {
        return Ok(value);
    }
    if epoch.fraction_s == 1.0 {
        if let Some(next_whole) = epoch.whole_j2000_s.checked_add(1) {
            if let Some(base) = sidereon_core::astro::time::RtklibEpoch::new(next_whole, 0.0) {
                if let Some(value) = base.checked_add_seconds(-1.0e-30) {
                    if value.parts() == (epoch.whole_j2000_s, 1.0) {
                        return Ok(value);
                    }
                }
            }
        }
    }
    set_last_error(format!(
        "{fn_name}: invalid {arg_name} fraction_s {}",
        epoch.fraction_s
    ));
    Err(SidereonStatus::InvalidArgument)
}

/// Construct a SidereonRtklibEpoch from whole J2000 seconds and a fraction in `[0, 1)`.
///
/// Safety: out must point to writable SidereonRtklibEpoch storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtklib_epoch_new(
    whole_j2000_s: i64,
    fraction_s: f64,
    out: *mut SidereonRtklibEpoch,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtklib_epoch_new";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        *out = SidereonRtklibEpoch::default();
        let Some(epoch) = sidereon_core::astro::time::RtklibEpoch::new(whole_j2000_s, fraction_s)
        else {
            set_last_error(format!("{OP}: fraction_s must be in [0, 1)"));
            return SidereonStatus::InvalidArgument;
        };
        *out = rtklib_epoch_to_c(epoch);
        SidereonStatus::Ok
    })
}

/// Construct a SidereonRtklibEpoch from a civil date and time in a continuous
/// time scale such as GPST.
///
/// Safety: out must point to writable SidereonRtklibEpoch storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtklib_epoch_from_civil(
    year: i32,
    month: i32,
    day: i32,
    hour: i32,
    minute: i32,
    seconds: f64,
    out: *mut SidereonRtklibEpoch,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtklib_epoch_from_civil";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        *out = SidereonRtklibEpoch::default();
        let Some(epoch) = sidereon_core::astro::time::RtklibEpoch::from_civil(
            year, month, day, hour, minute, seconds,
        ) else {
            set_last_error(format!("{OP}: invalid civil date or time"));
            return SidereonStatus::InvalidArgument;
        };
        *out = rtklib_epoch_to_c(epoch);
        SidereonStatus::Ok
    })
}

/// Add elapsed seconds to an RTKLIB epoch with overflow checking.
///
/// Safety: out must point to writable SidereonRtklibEpoch storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtklib_epoch_checked_add_seconds(
    epoch: SidereonRtklibEpoch,
    seconds: f64,
    out: *mut SidereonRtklibEpoch,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtklib_epoch_checked_add_seconds";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        *out = SidereonRtklibEpoch::default();
        let epoch = c_try!(rtklib_epoch_from_c(OP, "epoch", epoch));
        let Some(added) = epoch.checked_add_seconds(seconds) else {
            set_last_error(format!(
                "{OP}: seconds addition overflowed or was non-finite"
            ));
            return SidereonStatus::InvalidArgument;
        };
        *out = rtklib_epoch_to_c(added);
        SidereonStatus::Ok
    })
}

/// Compute the difference `epoch - earlier` in seconds using RTKLIB's split arithmetic.
///
/// Safety: out must point to a writable double.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtklib_epoch_seconds_since(
    epoch: SidereonRtklibEpoch,
    earlier: SidereonRtklibEpoch,
    out: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtklib_epoch_seconds_since";
    clear_outputs!([out], []);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        *out = 0.0;
        let epoch = c_try!(rtklib_epoch_from_c(OP, "epoch", epoch));
        let earlier = c_try!(rtklib_epoch_from_c(OP, "earlier", earlier));
        *out = epoch.seconds_since(earlier);
        SidereonStatus::Ok
    })
}

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonExactOrdering {
    Less = -1,
    Equal = 0,
    Greater = 1,
}

/// Write the fixed inter-system time-scale offset to_reading - from_reading
/// (seconds) to *out_offset_s: the value that, added to a from-scale reading,
/// yields the to-scale reading of the same instant. Both scales are
/// SidereonTimeScale values. Fails with SIDEREON_STATUS_INVALID_ARGUMENT if
/// either scale is UTC-based (UTC/GLONASST), whose offset is epoch-dependent (use
/// sidereon_timescale_offset_at_s), or for TDB.
///
/// Safety: out_offset_s must point to a double.
#[no_mangle]
pub unsafe extern "C" fn sidereon_timescale_offset_s(
    from: u32,
    to: u32,
    out_offset_s: *mut f64,
) -> SidereonStatus {
    ffi_boundary("sidereon_timescale_offset_s", SidereonStatus::Panic, || {
        let out_offset_s = c_try!(require_out(
            out_offset_s,
            "sidereon_timescale_offset_s",
            "out_offset_s"
        ));
        *out_offset_s = 0.0;
        let from = c_try!(time_scale_from_c_code(
            "sidereon_timescale_offset_s",
            "from",
            from
        ));
        let to = c_try!(time_scale_from_c_code(
            "sidereon_timescale_offset_s",
            "to",
            to
        ));
        match timescale_offset_s(from, to) {
            Ok(offset) => {
                *out_offset_s = offset;
                SidereonStatus::Ok
            }
            Err(err) => time_offset_error_to_status("sidereon_timescale_offset_s", err),
        }
    })
}

/// Write the leap-aware inter-system time-scale offset to_reading - from_reading
/// (seconds) at the UTC instant utc_jd to *out_offset_s. utc_jd is the UTC
/// Julian date, used only to resolve the leap-second count when from or to is
/// UTC-based (UTC/GLONASST); it is ignored for purely atomic pairs. Fails with
/// SIDEREON_STATUS_INVALID_ARGUMENT for TDB or when a UTC-based scale is named
/// with a non-finite utc_jd.
///
/// Safety: out_offset_s must point to a double.
#[no_mangle]
pub unsafe extern "C" fn sidereon_timescale_offset_at_s(
    from: u32,
    to: u32,
    utc_jd: f64,
    out_offset_s: *mut f64,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_timescale_offset_at_s",
        SidereonStatus::Panic,
        || {
            let out_offset_s = c_try!(require_out(
                out_offset_s,
                "sidereon_timescale_offset_at_s",
                "out_offset_s"
            ));
            *out_offset_s = 0.0;
            let from = c_try!(time_scale_from_c_code(
                "sidereon_timescale_offset_at_s",
                "from",
                from
            ));
            let to = c_try!(time_scale_from_c_code(
                "sidereon_timescale_offset_at_s",
                "to",
                to
            ));
            match timescale_offset_at_s(from, to, utc_jd) {
                Ok(offset) => {
                    *out_offset_s = offset;
                    SidereonStatus::Ok
                }
                Err(err) => time_offset_error_to_status("sidereon_timescale_offset_at_s", err),
            }
        },
    )
}

/// Leap-second table metadata.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonLeapSecondTableInfo {
    /// First Modified Julian Date covered by the table.
    pub first_mjd: i32,
    /// Last Modified Julian Date with a leap-second step.
    pub last_mjd: i32,
    /// Number of table entries.
    pub entries: usize,
    /// Byte length of the provenance string, excluding a terminator.
    pub source_len: usize,
}

/// UT1 and delta-T table metadata.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonUt1CoverageInfo {
    /// First Modified Julian Date in the UT1 table.
    pub first_mjd: i32,
    /// Last Modified Julian Date in the UT1 table.
    pub last_mjd: i32,
    /// First covered instant, TT Julian date.
    pub first_jd_tt: f64,
    /// Last covered instant, TT Julian date.
    pub last_jd_tt: f64,
    /// Number of table entries.
    pub entries: usize,
    /// Byte length of the provenance string, excluding a terminator.
    pub source_len: usize,
}

/// GNSS week and time-of-week value.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonGnssWeekTow {
    /// Time scale code, one of SidereonTimeScale.
    pub system: u32,
    /// Week number.
    pub week: u32,
    /// Seconds of week.
    pub tow_s: f64,
}

/// Copy a time-scale abbreviation such as "GPST". Delegates to
/// sidereon_core::astro::time::TimeScale::abbrev.
///
/// Safety: out must point to out_len writable bytes or be NULL when out_len is
/// zero; out_written and out_required must point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_time_scale_abbrev(
    scale: u32,
    out: *mut u8,
    out_len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => out_len], []);
    ffi_boundary("sidereon_time_scale_abbrev", SidereonStatus::Panic, || {
        c_try!(init_copy_counts(
            "sidereon_time_scale_abbrev",
            out_written,
            out_required
        ));
        let scale = c_try!(time_scale_from_c_code(
            "sidereon_time_scale_abbrev",
            "scale",
            scale
        ));
        c_try!(copy_prefix_to_c(
            "sidereon_time_scale_abbrev",
            "out",
            scale.abbrev().as_bytes(),
            out,
            out_len,
            out_written,
            out_required,
        ));
        SidereonStatus::Ok
    })
}

/// TAI minus UTC leap seconds in effect at UTC midnight for a calendar date.
/// Delegates to sidereon_core::astro::time::{julian_day_number,find_leap_seconds}.
///
/// Safety: out_leap_seconds must point to a double.
#[no_mangle]
pub unsafe extern "C" fn sidereon_leap_seconds(
    year: i32,
    month: i32,
    day: i32,
    out_leap_seconds: *mut f64,
) -> SidereonStatus {
    clear_outputs!([out_leap_seconds], []);
    ffi_boundary("sidereon_leap_seconds", SidereonStatus::Panic, || {
        let out = c_try!(require_out(
            out_leap_seconds,
            "sidereon_leap_seconds",
            "out_leap_seconds"
        ));
        *out = 0.0;
        let jd_utc_midnight = julian_day_number(year, month, day) as f64 - 0.5;
        *out = find_leap_seconds(jd_utc_midnight);
        SidereonStatus::Ok
    })
}

/// Write leap-second table metadata.
///
/// Safety: out must point to a SidereonLeapSecondTableInfo.
#[no_mangle]
pub unsafe extern "C" fn sidereon_leap_second_table_info(
    out: *mut SidereonLeapSecondTableInfo,
) -> SidereonStatus {
    clear_outputs!([out], []);
    ffi_boundary(
        "sidereon_leap_second_table_info",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(out, "sidereon_leap_second_table_info", "out"));
            let table = leap_second_table();
            *out = SidereonLeapSecondTableInfo {
                first_mjd: table.first_mjd,
                last_mjd: table.last_mjd,
                entries: table.entries,
                source_len: table.source.len(),
            };
            SidereonStatus::Ok
        },
    )
}

/// Copy leap-second table provenance text.
///
/// Safety: out must point to out_len writable bytes or be NULL when out_len is
/// zero; out_written and out_required must point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_leap_second_table_source(
    out: *mut u8,
    out_len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => out_len], []);
    ffi_boundary(
        "sidereon_leap_second_table_source",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_leap_second_table_source",
                out_written,
                out_required
            ));
            let table = leap_second_table();
            c_try!(copy_prefix_to_c(
                "sidereon_leap_second_table_source",
                "out",
                table.source.as_bytes(),
                out,
                out_len,
                out_written,
                out_required,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Write UT1 coverage metadata.
///
/// Safety: out must point to a SidereonUt1CoverageInfo.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ut1_coverage_info(
    out: *mut SidereonUt1CoverageInfo,
) -> SidereonStatus {
    clear_outputs!([out], []);
    ffi_boundary("sidereon_ut1_coverage_info", SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, "sidereon_ut1_coverage_info", "out"));
        let info = ut1_coverage();
        *out = SidereonUt1CoverageInfo {
            first_mjd: info.first_mjd,
            last_mjd: info.last_mjd,
            first_jd_tt: info.first_jd_tt,
            last_jd_tt: info.last_jd_tt,
            entries: info.entries,
            source_len: info.source.len(),
        };
        SidereonStatus::Ok
    })
}

/// Copy UT1 coverage provenance text.
///
/// Safety: out must point to out_len writable bytes or be NULL when out_len is
/// zero; out_written and out_required must point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ut1_coverage_source(
    out: *mut u8,
    out_len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => out_len], []);
    ffi_boundary(
        "sidereon_ut1_coverage_source",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_ut1_coverage_source",
                out_written,
                out_required
            ));
            let info = ut1_coverage();
            c_try!(copy_prefix_to_c(
                "sidereon_ut1_coverage_source",
                "out",
                info.source.as_bytes(),
                out,
                out_len,
                out_written,
                out_required,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Write whether a TT Julian date is inside UT1 coverage.
///
/// Safety: out must point to a bool.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ut1_coverage_covers_jd_tt(
    jd_tt: f64,
    out: *mut bool,
) -> SidereonStatus {
    clear_outputs!([out], []);
    ffi_boundary(
        "sidereon_ut1_coverage_covers_jd_tt",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out,
                "sidereon_ut1_coverage_covers_jd_tt",
                "out"
            ));
            *out = ut1_coverage().covers_jd_tt(jd_tt);
            SidereonStatus::Ok
        },
    )
}

/// Construct a GNSS week/TOW value.
///
/// Safety: out must point to a SidereonGnssWeekTow.
#[no_mangle]
pub unsafe extern "C" fn sidereon_gnss_week_tow_new(
    system: u32,
    week: u32,
    tow_s: f64,
    out: *mut SidereonGnssWeekTow,
) -> SidereonStatus {
    ffi_boundary("sidereon_gnss_week_tow_new", SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, "sidereon_gnss_week_tow_new", "out"));
        *out = SidereonGnssWeekTow {
            system,
            week: 0,
            tow_s: 0.0,
        };
        let scale = c_try!(time_scale_from_c_code(
            "sidereon_gnss_week_tow_new",
            "system",
            system
        ));
        match GnssWeekTow::new(scale, week, tow_s) {
            Ok(value) => {
                *out = gnss_week_tow_to_c(value);
                SidereonStatus::Ok
            }
            Err(err) => crate::engine_error::time_model_error(
                "sidereon_gnss_week_tow_new",
                err,
                format!("sidereon_gnss_week_tow_new: {err}"),
            ),
        }
    })
}

/// Normalize a GNSS week/TOW value.
///
/// Safety: value and out must point to SidereonGnssWeekTow values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_gnss_week_tow_normalized(
    value: *const SidereonGnssWeekTow,
    out: *mut SidereonGnssWeekTow,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_gnss_week_tow_normalized",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(out, "sidereon_gnss_week_tow_normalized", "out"));
            *out = SidereonGnssWeekTow {
                system: SidereonTimeScale::Utc as u32,
                week: 0,
                tow_s: 0.0,
            };
            let value = c_try!(require_ref(
                value,
                "sidereon_gnss_week_tow_normalized",
                "value"
            ));
            let value = c_try!(gnss_week_tow_from_c(
                "sidereon_gnss_week_tow_normalized",
                value
            ));
            match value.normalized() {
                Ok(value) => {
                    *out = gnss_week_tow_to_c(value);
                    SidereonStatus::Ok
                }
                Err(err) => crate::engine_error::time_model_error(
                    "sidereon_gnss_week_tow_normalized",
                    err,
                    format!("sidereon_gnss_week_tow_normalized: {err}"),
                ),
            }
        },
    )
}

/// Apply 1024-week rollovers to a GNSS week/TOW value.
///
/// Safety: value points to a SidereonGnssWeekTow; out_week points to a uint32_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_gnss_week_tow_unrolled_week(
    value: *const SidereonGnssWeekTow,
    rollovers: u32,
    out_week: *mut u32,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_gnss_week_tow_unrolled_week",
        SidereonStatus::Panic,
        || {
            let out_week = c_try!(require_out(
                out_week,
                "sidereon_gnss_week_tow_unrolled_week",
                "out_week"
            ));
            *out_week = 0;
            let value = c_try!(require_ref(
                value,
                "sidereon_gnss_week_tow_unrolled_week",
                "value"
            ));
            let value = c_try!(gnss_week_tow_from_c(
                "sidereon_gnss_week_tow_unrolled_week",
                value
            ));
            match value.unrolled_week(rollovers) {
                Ok(week) => {
                    *out_week = week;
                    SidereonStatus::Ok
                }
                Err(err) => crate::engine_error::time_model_error(
                    "sidereon_gnss_week_tow_unrolled_week",
                    err,
                    format!("sidereon_gnss_week_tow_unrolled_week: {err}"),
                ),
            }
        },
    )
}

/// Write the Julian Day Number of a system's week epoch, when present.
///
/// Safety: out_present points to a bool; out_jdn points to an int64_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_gnss_week_epoch_julian_day_number(
    system: u32,
    out_present: *mut bool,
    out_jdn: *mut i64,
) -> SidereonStatus {
    clear_outputs!([out_present, out_jdn], []);
    ffi_boundary(
        "sidereon_gnss_week_epoch_julian_day_number",
        SidereonStatus::Panic,
        || {
            if !out_present.is_null() && !out_jdn.is_null() {
                let outputs = [
                    Some((
                        c_try!(super::checked_output_range(
                            "sidereon_gnss_week_epoch_julian_day_number",
                            out_present,
                            1,
                            "out_present"
                        )),
                        "out_present",
                    )),
                    Some((
                        c_try!(super::checked_output_range(
                            "sidereon_gnss_week_epoch_julian_day_number",
                            out_jdn,
                            1,
                            "out_jdn"
                        )),
                        "out_jdn",
                    )),
                ];
                c_try!(super::reject_overlapping_optional_outputs(
                    "sidereon_gnss_week_epoch_julian_day_number",
                    &outputs
                ));
            }
            let out_present = c_try!(require_out(
                out_present,
                "sidereon_gnss_week_epoch_julian_day_number",
                "out_present"
            ));
            let out_jdn = c_try!(require_out(
                out_jdn,
                "sidereon_gnss_week_epoch_julian_day_number",
                "out_jdn"
            ));
            *out_present = false;
            *out_jdn = 0;
            let system = c_try!(time_scale_from_c_code(
                "sidereon_gnss_week_epoch_julian_day_number",
                "system",
                system
            ));
            if let Some(jdn) = week_epoch_julian_day_number(system) {
                *out_present = true;
                *out_jdn = jdn;
            }
            SidereonStatus::Ok
        },
    )
}

/// Write the GNSS week for a calendar date, when present.
///
/// `*out_present` is false, with `*out_week` 0, for a date before the system's
/// week epoch, for a scale without GNSS weeks, and for fields that name no
/// calendar date: a month outside 1..=12 or a day outside that month. The
/// engine reports all three as one absence, so this call does not tell them
/// apart.
///
/// Safety: out_present points to a bool; out_week points to a uint32_t; their
/// output ranges must be disjoint.
#[no_mangle]
pub unsafe extern "C" fn sidereon_gnss_week_from_calendar(
    system: u32,
    year: i64,
    month: i64,
    day: i64,
    out_present: *mut bool,
    out_week: *mut u32,
) -> SidereonStatus {
    clear_outputs!([out_present, out_week], []);
    ffi_boundary(
        "sidereon_gnss_week_from_calendar",
        SidereonStatus::Panic,
        || {
            if !out_present.is_null() && !out_week.is_null() {
                let outputs = [
                    Some((
                        c_try!(super::checked_output_range(
                            "sidereon_gnss_week_from_calendar",
                            out_present,
                            1,
                            "out_present"
                        )),
                        "out_present",
                    )),
                    Some((
                        c_try!(super::checked_output_range(
                            "sidereon_gnss_week_from_calendar",
                            out_week,
                            1,
                            "out_week"
                        )),
                        "out_week",
                    )),
                ];
                c_try!(super::reject_overlapping_optional_outputs(
                    "sidereon_gnss_week_from_calendar",
                    &outputs
                ));
            }
            let out_present = c_try!(require_out(
                out_present,
                "sidereon_gnss_week_from_calendar",
                "out_present"
            ));
            let out_week = c_try!(require_out(
                out_week,
                "sidereon_gnss_week_from_calendar",
                "out_week"
            ));
            *out_present = false;
            *out_week = 0;
            let system = c_try!(time_scale_from_c_code(
                "sidereon_gnss_week_from_calendar",
                "system",
                system
            ));
            if let Some(week) = week_from_calendar(system, year, month, day) {
                *out_present = true;
                *out_week = week;
            }
            SidereonStatus::Ok
        },
    )
}

/// Write seconds of week for a calendar date and time, counted from Sunday
/// 00:00 in the date's own system time.
///
/// The fields must name a calendar date and clock time: `month` in 1..=12,
/// `day` in 1 through the length of that month in the Gregorian calendar,
/// `hour` in 0..=23, `minute` in 0..=59 and `second` in 0..=60, where 60 is a
/// leap-second label. Any other field is refused with
/// SIDEREON_STATUS_INVALID_ARGUMENT and a thread-local message naming the
/// fields. `*out_sow_s` is set to NaN before the fields are read and keeps it on
/// a refusal, so a refused date never reads as a seconds-of-week value.
///
/// Safety: out_sow_s points to a double.
#[no_mangle]
pub unsafe extern "C" fn sidereon_gnss_seconds_of_week_from_calendar(
    year: i64,
    month: i64,
    day: i64,
    hour: i64,
    minute: i64,
    second: i64,
    out_sow_s: *mut f64,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_gnss_seconds_of_week_from_calendar",
        SidereonStatus::Panic,
        || {
            let out_sow_s = c_try!(require_out(
                out_sow_s,
                "sidereon_gnss_seconds_of_week_from_calendar",
                "out_sow_s"
            ));
            *out_sow_s = f64::NAN;
            match seconds_of_week_from_calendar(year, month, day, hour, minute, second) {
                Some(sow) => {
                    *out_sow_s = sow;
                    SidereonStatus::Ok
                }
                None => {
                    set_last_error(format!(
                        "sidereon_gnss_seconds_of_week_from_calendar: year {year} month {month} \
                         day {day} hour {hour} minute {minute} second {second} is not a calendar \
                         date and time"
                    ));
                    SidereonStatus::InvalidArgument
                }
            }
        },
    )
}

/// Split continuous seconds since a system week epoch into week and seconds of
/// week.
///
/// Safety: out_week and out_sow_s point to doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_gnss_week_and_seconds_of_week(
    continuous_seconds: f64,
    out_week: *mut f64,
    out_sow_s: *mut f64,
) -> SidereonStatus {
    clear_outputs!([out_week, out_sow_s], []);
    ffi_boundary(
        "sidereon_gnss_week_and_seconds_of_week",
        SidereonStatus::Panic,
        || {
            if !out_week.is_null() && !out_sow_s.is_null() {
                let outputs = [
                    Some((
                        c_try!(super::checked_output_range(
                            "sidereon_gnss_week_and_seconds_of_week",
                            out_week,
                            1,
                            "out_week"
                        )),
                        "out_week",
                    )),
                    Some((
                        c_try!(super::checked_output_range(
                            "sidereon_gnss_week_and_seconds_of_week",
                            out_sow_s,
                            1,
                            "out_sow_s"
                        )),
                        "out_sow_s",
                    )),
                ];
                c_try!(super::reject_overlapping_optional_outputs(
                    "sidereon_gnss_week_and_seconds_of_week",
                    &outputs
                ));
            }
            let out_week = c_try!(require_out(
                out_week,
                "sidereon_gnss_week_and_seconds_of_week",
                "out_week"
            ));
            let out_sow_s = c_try!(require_out(
                out_sow_s,
                "sidereon_gnss_week_and_seconds_of_week",
                "out_sow_s"
            ));
            let (week, sow) = week_and_seconds_of_week(continuous_seconds);
            *out_week = week;
            *out_sow_s = sow;
            SidereonStatus::Ok
        },
    )
}

/// Copy the core conventional GNSS system label into out.
#[no_mangle]
pub unsafe extern "C" fn sidereon_gnss_system_label(
    system: u32,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], []);
    ffi_boundary("sidereon_gnss_system_label", SidereonStatus::Panic, || {
        c_try!(init_copy_counts(
            "sidereon_gnss_system_label",
            out_written,
            out_required
        ));
        let system = c_try!(gnss_system_from_c_code(
            "sidereon_gnss_system_label",
            "system",
            system
        ));
        c_try!(copy_prefix_to_c(
            "sidereon_gnss_system_label",
            "out",
            system.as_str().as_bytes(),
            out,
            len,
            out_written,
            out_required,
        ));
        SidereonStatus::Ok
    })
}

// --- Civil <-> J2000 time conversions (sidereon_core::astro::time::civil) -----

/// Write the second-of-day value formed by the civil clock fields. Delegates to
/// `sidereon_core::astro::time::civil::second_of_day` and preserves fractional
/// seconds.
///
/// Safety: out must point to a double.
#[no_mangle]
pub unsafe extern "C" fn sidereon_second_of_day(
    hour: i32,
    minute: i32,
    second: f64,
    out: *mut f64,
) -> SidereonStatus {
    clear_outputs!([out], []);
    ffi_boundary("sidereon_second_of_day", SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, "sidereon_second_of_day", "out"));
        *out = sidereon_core::astro::time::civil::second_of_day(hour, minute, second);
        SidereonStatus::Ok
    })
}

/// Write the fractional day-of-year for a civil instant. January 1 at midnight
/// is `1.0`; fractional seconds are retained. The civil date is validated by
/// the public data-catalog date constructor before delegating to
/// `sidereon_core::astro::time::civil::day_of_year`.
///
/// Safety: out must point to a double.
#[no_mangle]
pub unsafe extern "C" fn sidereon_day_of_year(
    year: i32,
    month: i32,
    day: i32,
    hour: i32,
    minute: i32,
    second: f64,
    out: *mut f64,
) -> SidereonStatus {
    ffi_boundary("sidereon_day_of_year", SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, "sidereon_day_of_year", "out"));
        *out = 0.0;
        let month = match u8::try_from(month) {
            Ok(month) => month,
            Err(_) => {
                set_last_error("sidereon_day_of_year: month is outside uint8 range".to_string());
                return SidereonStatus::InvalidArgument;
            }
        };
        let day = match u8::try_from(day) {
            Ok(day) => day,
            Err(_) => {
                set_last_error("sidereon_day_of_year: day is outside uint8 range".to_string());
                return SidereonStatus::InvalidArgument;
            }
        };
        c_try!(
            sidereon_core::data::ProductDate::new(year, month, day).map_err(|err| {
                set_last_error(format!("sidereon_day_of_year: {err}"));
                SidereonStatus::InvalidArgument
            })
        );
        *out = sidereon_core::astro::time::civil::day_of_year(
            year,
            i32::from(month),
            i32::from(day),
            hour,
            minute,
            second,
        );
        SidereonStatus::Ok
    })
}

/// Write the integer day-of-year for a validated product date. January 1 is
/// `1`. Delegates to `sidereon_core::data::day_of_year` and preserves the
/// product-date integer semantics.
///
/// Safety: out must point to a uint16_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_data_day_of_year(
    year: i32,
    month: u8,
    day: u8,
    out: *mut u16,
) -> SidereonStatus {
    ffi_boundary("sidereon_data_day_of_year", SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, "sidereon_data_day_of_year", "out"));
        *out = 0;
        let date = c_try!(
            sidereon_core::data::ProductDate::new(year, month, day).map_err(|err| {
                set_last_error(format!("sidereon_data_day_of_year: {err}"));
                SidereonStatus::InvalidArgument
            },)
        );
        *out = sidereon_core::data::day_of_year(date);
        SidereonStatus::Ok
    })
}

/// J2000 seconds for a civil UTC-like calendar instant (the engine's
/// proleptic-Gregorian count). Delegates to
/// sidereon_core::astro::time::civil::j2000_seconds (infallible).
///
/// Safety: out must point to a double.
#[no_mangle]
pub unsafe extern "C" fn sidereon_civil_to_j2000_seconds(
    year: i32,
    month: i32,
    day: i32,
    hour: i32,
    minute: i32,
    second: f64,
    out: *mut f64,
) -> SidereonStatus {
    clear_outputs!([out], []);
    ffi_boundary(
        "sidereon_civil_to_j2000_seconds",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(out, "sidereon_civil_to_j2000_seconds", "out"));
            *out = sidereon_core::astro::time::civil::j2000_seconds(
                year, month, day, hour, minute, second,
            );
            SidereonStatus::Ok
        },
    )
}

/// J2000 seconds for a split Julian date. Delegates to
/// sidereon_core::astro::time::civil::j2000_seconds_from_split (infallible).
///
/// Safety: out must point to a double.
#[no_mangle]
pub unsafe extern "C" fn sidereon_split_jd_to_j2000_seconds(
    jd_whole: f64,
    jd_fraction: f64,
    out: *mut f64,
) -> SidereonStatus {
    clear_outputs!([out], []);
    ffi_boundary(
        "sidereon_split_jd_to_j2000_seconds",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out,
                "sidereon_split_jd_to_j2000_seconds",
                "out"
            ));
            *out =
                sidereon_core::astro::time::civil::j2000_seconds_from_split(jd_whole, jd_fraction);
            SidereonStatus::Ok
        },
    )
}

/// Whether an epoch label and a count of seconds since J2000 state one instant.
/// `label_j2000_s` is the label counted in its own time scale, as
/// `sidereon_civil_to_j2000_seconds` counts a civil time. `t_j2000_s` counts in the
/// scale `time_scale` (a SidereonTimeScale code), which is read only with
/// `has_time_scale`. The two agree if the label is `t_j2000_s` itself or that instant
/// in GPS time, UTC, BeiDou time or TAI, within 1e-4 s. Without a time scale
/// `t_j2000_s` can be in any of these four or in GLONASS time. Precise point
/// positions refuse an epoch for which the answer is false. The row of an assembled
/// observation file and its receive time are compared in the same way.
///
/// Safety: out must point to a bool.
#[no_mangle]
pub unsafe extern "C" fn sidereon_label_states_time(
    label_j2000_s: f64,
    t_j2000_s: f64,
    has_time_scale: bool,
    time_scale: u32,
    out: *mut bool,
) -> SidereonStatus {
    const OP: &str = "sidereon_label_states_time";
    clear_outputs!([out], []);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        for (name, value) in [("label_j2000_s", label_j2000_s), ("t_j2000_s", t_j2000_s)] {
            if !value.is_finite() {
                return extra_invalid_arg(OP, format!("{name} is not finite"));
            }
        }
        let time_scale = if has_time_scale {
            Some(c_try!(time_scale_from_c_code(OP, "time_scale", time_scale)))
        } else {
            None
        };
        *out = sidereon_core::astro::time::label_states_time(label_j2000_s, t_j2000_s, time_scale);
        SidereonStatus::Ok
    })
}

/// Civil calendar instant from integer J2000 seconds. Delegates to
/// sidereon_core::astro::time::civil::civil_from_j2000_seconds (infallible).
///
/// Safety: each out pointer must point to an int64_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_j2000_seconds_to_civil(
    seconds: i64,
    out_year: *mut i64,
    out_month: *mut i64,
    out_day: *mut i64,
    out_hour: *mut i64,
    out_minute: *mut i64,
    out_second: *mut i64,
) -> SidereonStatus {
    clear_outputs!(
        [out_year, out_month, out_day, out_hour, out_minute, out_second],
        []
    );
    ffi_boundary(
        "sidereon_j2000_seconds_to_civil",
        SidereonStatus::Panic,
        || {
            let oy = c_try!(require_out(
                out_year,
                "sidereon_j2000_seconds_to_civil",
                "out_year"
            ));
            let om = c_try!(require_out(
                out_month,
                "sidereon_j2000_seconds_to_civil",
                "out_month"
            ));
            let od = c_try!(require_out(
                out_day,
                "sidereon_j2000_seconds_to_civil",
                "out_day"
            ));
            let oh = c_try!(require_out(
                out_hour,
                "sidereon_j2000_seconds_to_civil",
                "out_hour"
            ));
            let omin = c_try!(require_out(
                out_minute,
                "sidereon_j2000_seconds_to_civil",
                "out_minute"
            ));
            let os = c_try!(require_out(
                out_second,
                "sidereon_j2000_seconds_to_civil",
                "out_second"
            ));
            let (y, mo, d, h, mi, s) =
                sidereon_core::astro::time::civil::civil_from_j2000_seconds(seconds);
            *oy = y;
            *om = mo;
            *od = d;
            *oh = h;
            *omin = mi;
            *os = s;
            SidereonStatus::Ok
        },
    )
}

/// GPS seconds for a civil GPS-time instant (used to query RINEX clock series).
/// Writes the value to *out_gps_seconds and *out_available (false if the date is
/// invalid). The second is read as the shortest decimal of the double given,
/// every digit kept, so 59.9999996 names that epoch rather than rounding into the
/// next minute. GPS time has no leap-second label; for a civil epoch in another
/// time scale, such as UTC with its 23:59:60, use sidereon_civil_to_clock_epoch.
/// Delegates to sidereon_core::rinex::clock::civil_to_gps_seconds.
///
/// Safety: out_gps_seconds points to a double; out_available points to a bool;
/// their output ranges must be disjoint.
#[no_mangle]
pub unsafe extern "C" fn sidereon_civil_to_gps_seconds(
    year: i32,
    month: u8,
    day: u8,
    hour: u8,
    minute: u8,
    second: f64,
    out_gps_seconds: *mut f64,
    out_available: *mut bool,
) -> SidereonStatus {
    clear_outputs!([out_gps_seconds, out_available], []);
    ffi_boundary(
        "sidereon_civil_to_gps_seconds",
        SidereonStatus::Panic,
        || {
            if !out_gps_seconds.is_null() && !out_available.is_null() {
                let outputs = [
                    Some((
                        c_try!(super::checked_output_range(
                            "sidereon_civil_to_gps_seconds",
                            out_gps_seconds,
                            1,
                            "out_gps_seconds"
                        )),
                        "out_gps_seconds",
                    )),
                    Some((
                        c_try!(super::checked_output_range(
                            "sidereon_civil_to_gps_seconds",
                            out_available,
                            1,
                            "out_available"
                        )),
                        "out_available",
                    )),
                ];
                c_try!(super::reject_overlapping_optional_outputs(
                    "sidereon_civil_to_gps_seconds",
                    &outputs
                ));
            }
            let out_gps_seconds = c_try!(require_out(
                out_gps_seconds,
                "sidereon_civil_to_gps_seconds",
                "out_gps_seconds"
            ));
            *out_gps_seconds = 0.0;
            let out_available = c_try!(require_out(
                out_available,
                "sidereon_civil_to_gps_seconds",
                "out_available"
            ));
            *out_available = false;
            if let Some(v) = sidereon_core::rinex::clock::civil_to_gps_seconds(
                year, month, day, hour, minute, second,
            ) {
                *out_gps_seconds = v;
                *out_available = true;
            }
            SidereonStatus::Ok
        },
    )
}

/// Split-Julian-date time scales, mirroring
/// sidereon_core::astro::time::scales::TimeScales. Build one with
/// sidereon_timescales_from_utc, then pass it to the frame-transform entry
/// points below.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonTimeScales {
    /// Integer Julian day boundary (TAI-aligned), shared by all scales.
    pub jd_whole: f64,
    /// UT1 day fraction relative to jd_whole.
    pub ut1_fraction: f64,
    /// TT day fraction relative to jd_whole.
    pub tt_fraction: f64,
    /// TDB day fraction relative to jd_whole.
    pub tdb_fraction: f64,
    /// Full UT1 Julian date.
    pub jd_ut1: f64,
    /// Full TT Julian date.
    pub jd_tt: f64,
    /// Full TDB Julian date.
    pub jd_tdb: f64,
    /// Whether UT1 lies outside the UT1 table and was taken from the long-term
    /// delta-T curve. The frame transforms that read UT1 refuse time scales
    /// marked this way. A SidereonUt1Degradation value; an unknown value is
    /// refused where the time scales are read.
    pub ut1_degraded: u32,
}

/// Which side of the UT1 table an instant lies on when its UT1 came from the
/// long-term delta-T curve rather than the table. Mirrors
/// sidereon_core::astro::time::DegradeReason, with None for an instant inside
/// the table.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonUt1Degradation {
    /// UT1 comes from the table.
    None = 0,
    /// The instant precedes the first covered table entry.
    BeforeCoverage = 1,
    /// The instant follows the last covered table entry.
    AfterCoverage = 2,
}

impl SidereonUt1Degradation {
    pub(crate) fn from_core(value: Option<sidereon_core::astro::time::DegradeReason>) -> Self {
        match value {
            None => Self::None,
            Some(sidereon_core::astro::time::DegradeReason::BeforeCoverage) => Self::BeforeCoverage,
            Some(sidereon_core::astro::time::DegradeReason::AfterCoverage) => Self::AfterCoverage,
        }
    }

    pub(crate) fn to_core(self) -> Option<sidereon_core::astro::time::DegradeReason> {
        match self {
            Self::None => None,
            Self::BeforeCoverage => Some(sidereon_core::astro::time::DegradeReason::BeforeCoverage),
            Self::AfterCoverage => Some(sidereon_core::astro::time::DegradeReason::AfterCoverage),
        }
    }
}

/// Resolve the split-Julian-date time scales for a UTC calendar instant.
/// Delegates to sidereon_core::astro::time::scales::TimeScales::from_utc.
///
/// Safety: out must point to a SidereonTimeScales.
#[no_mangle]
pub unsafe extern "C" fn sidereon_timescales_from_utc(
    year: i32,
    month: i32,
    day: i32,
    hour: i32,
    minute: i32,
    second: f64,
    out: *mut SidereonTimeScales,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_timescales_from_utc",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(out, "sidereon_timescales_from_utc", "out"));
            *out = SidereonTimeScales::zeroed();
            match CoreTimeScales::from_utc(year, month, day, hour, minute, second) {
                Ok(ts) => {
                    *out = SidereonTimeScales::from_core(&ts);
                    SidereonStatus::Ok
                }
                Err(err) => extra_invalid_arg("sidereon_timescales_from_utc", err),
            }
        },
    )
}

/// Resolve the split-Julian-date time scales directly from a split Terrestrial
/// Time Julian date `(jd_whole, tt_fraction)`. Non-finite or overflowing inputs
/// fail with `SIDEREON_ENGINE_ERROR_FAMILY_TIME_COVERAGE`. Outside UT1 table
/// coverage, falls back to the long-term delta-T curve and records the
/// departure in `out->ut1_degraded`. Delegates to
/// `sidereon_core::astro::time::TimeScales::from_tt_split`.
///
/// Safety: `out` must point to writable `SidereonTimeScales` storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_timescales_from_tt_split(
    jd_whole: f64,
    tt_fraction: f64,
    out: *mut SidereonTimeScales,
) -> SidereonStatus {
    const OP: &str = "sidereon_timescales_from_tt_split";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        *out = SidereonTimeScales::zeroed();
        match CoreTimeScales::from_tt_split(jd_whole, tt_fraction) {
            Ok(ts) => {
                *out = SidereonTimeScales::from_core(&ts);
                SidereonStatus::Ok
            }
            Err(err) => map_time_coverage_error(OP, err),
        }
    })
}

/// Resolve the split-Julian-date time scales directly from a split Terrestrial
/// Time Julian date under an explicit UT1 validity mode. When `permissive_ut1`
/// is false (Strict), instants outside UT1 table coverage return
/// `SIDEREON_STATUS_UT1_OUTSIDE_COVERAGE` with
/// `SIDEREON_ENGINE_ERROR_FAMILY_TIME_COVERAGE`. When `permissive_ut1` is true
/// (Permissive), the departure is written to `*out_degraded` (when non-NULL)
/// and `out->ut1_degraded`. Delegates to
/// `sidereon_core::astro::time::TimeScales::from_tt_split_validated`.
///
/// Safety: `out` must point to writable `SidereonTimeScales` storage;
/// `out_degraded` may be NULL or disjoint writable `uint32_t` storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_timescales_from_tt_split_validated(
    jd_whole: f64,
    tt_fraction: f64,
    permissive_ut1: bool,
    out: *mut SidereonTimeScales,
    out_degraded: *mut u32,
) -> SidereonStatus {
    const OP: &str = "sidereon_timescales_from_tt_split_validated";
    clear_outputs!([out, out_degraded], []);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        if !out.is_null() && !out_degraded.is_null() {
            let out_range = c_try!(checked_output_range(OP, out, 1, "out"));
            let deg_range = c_try!(checked_output_range(OP, out_degraded, 1, "out_degraded"));
            c_try!(reject_overlapping_outputs(
                OP,
                out_range,
                deg_range,
                "out",
                "out_degraded"
            ));
        }
        let out = c_try!(require_out(out, OP, "out"));
        *out = SidereonTimeScales::zeroed();
        if !out_degraded.is_null() {
            *out_degraded = SidereonUt1Degradation::None as u32;
        }
        let mode = if permissive_ut1 {
            sidereon_core::astro::time::ValidityMode::Permissive
        } else {
            sidereon_core::astro::time::ValidityMode::Strict
        };
        match CoreTimeScales::from_tt_split_validated(jd_whole, tt_fraction, mode) {
            Ok(validated) => {
                *out = SidereonTimeScales::from_core(&validated.value);
                if !out_degraded.is_null() {
                    *out_degraded = SidereonUt1Degradation::from_core(validated.degraded) as u32;
                }
                SidereonStatus::Ok
            }
            Err(err) => {
                let is_outside = matches!(
                    err,
                    sidereon_core::astro::time::CoverageError::OutsideCoverage(_)
                );
                let _ = map_time_coverage_error(OP, err);
                if is_outside {
                    SidereonStatus::Ut1OutsideCoverage
                } else {
                    SidereonStatus::InvalidArgument
                }
            }
        }
    })
}

// ===========================================================================
// ISO 8601 / RFC 3339 parsing and formatting (sidereon_core::astro::time::iso8601)
// ===========================================================================

/// Fractional-second digits guaranteed to survive round-trip across a full
/// 86,400-second day in a split Julian date (`11`).
pub const SIDEREON_ISO8601_GUARANTEED_FRACTIONAL_DIGITS: u8 = 11;

/// Fractional-second digits guaranteed to survive round-trip inside a UTC or
/// GLONASST `:60` leap second (`14`).
pub const SIDEREON_ISO8601_LEAP_SECOND_GUARANTEED_FRACTIONAL_DIGITS: u8 = 14;

/// Maximum fixed fractional digit width accepted by ISO 8601 formatting (`18`).
pub const SIDEREON_ISO8601_MAX_FIXED_FRACTIONAL_DIGITS: u8 = 18;

const _: () = {
    assert!(
        SIDEREON_ISO8601_GUARANTEED_FRACTIONAL_DIGITS
            == sidereon_core::astro::time::ISO8601_GUARANTEED_FRACTIONAL_DIGITS
    );
    assert!(
        SIDEREON_ISO8601_LEAP_SECOND_GUARANTEED_FRACTIONAL_DIGITS
            == sidereon_core::astro::time::ISO8601_LEAP_SECOND_GUARANTEED_FRACTIONAL_DIGITS
    );
    assert!(
        SIDEREON_ISO8601_MAX_FIXED_FRACTIONAL_DIGITS
            == sidereon_core::astro::time::ISO8601_MAX_FIXED_FRACTIONAL_DIGITS
    );
};

/// ABI version for `SidereonIso8601ParseOptionsV1`.
pub const SIDEREON_ISO8601_PARSE_OPTIONS_V1_ABI: u32 = 1;

/// ABI version for `SidereonIso8601FormatOptionsV1`.
pub const SIDEREON_ISO8601_FORMAT_OPTIONS_V1_ABI: u32 = 1;

/// Date layout emitted by ISO 8601 formatting.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonIso8601DateFormat {
    /// Extended calendar date `YYYY-MM-DD`.
    Calendar = 0,
    /// Extended ordinal date `YYYY-DDD`.
    Ordinal = 1,
}

/// Date-time separator emitted by ISO 8601 formatting.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonIso8601Separator {
    /// ISO 8601 `'T'` separator.
    T = 0,
    /// RFC 3339 ASCII space `' '` separator.
    Space = 1,
}

/// Fractional-second precision policy for ISO 8601 formatting.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonIso8601PrecisionMode {
    /// Fixed number of fractional digits (`0..=18`), using `fractional_digits`.
    Fixed = 0,
    /// Shortest decimal representation that parses back to exact split bits.
    Full = 1,
}

/// UTC suffix policy for ISO 8601 formatting. Non-UTC scales never receive a suffix.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonIso8601UtcSuffix {
    /// Append `'Z'` for `TimeScale::Utc` only.
    Auto = 0,
    /// Omit `'Z'` even for `TimeScale::Utc`.
    None = 1,
}

/// Versioned options controlling ISO 8601 / RFC 3339 parsing. Initialize with
/// `sidereon_iso8601_parse_options_v1_default` or
/// `sidereon_iso8601_parse_options_v1_rfc3339`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonIso8601ParseOptionsV1 {
    /// ABI version; must be `SIDEREON_ISO8601_PARSE_OPTIONS_V1_ABI` (1).
    pub abi_version: u32,
    /// Accept `24:00:00` end-of-day notation.
    pub allow_24_hour: bool,
    /// Require a UTC designator (`Z`/`z` or `±hh:mm`/`±hhmm`).
    pub require_utc_designator: bool,
    /// Accept an ASCII space `' '` separator in addition to `'T'`.
    pub allow_space_separator: bool,
    /// Accept ordinal dates (`YYYY-DDD`).
    pub allow_ordinal_date: bool,
    /// Accept lowercase `'t'` and `'z'` (RFC 3339).
    pub allow_lowercase: bool,
}

/// Versioned options controlling ISO 8601 / RFC 3339 formatting. Initialize
/// with `sidereon_iso8601_format_options_v1_full` or
/// `sidereon_iso8601_format_options_v1_fixed`. `fractional_digits` is read
/// only when `precision_mode == SIDEREON_ISO8601_PRECISION_MODE_FIXED`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonIso8601FormatOptionsV1 {
    /// ABI version; must be `SIDEREON_ISO8601_FORMAT_OPTIONS_V1_ABI` (1).
    pub abi_version: u32,
    /// `SidereonIso8601DateFormat` code.
    pub date_format: u32,
    /// `SidereonIso8601Separator` code.
    pub separator: u32,
    /// `SidereonIso8601PrecisionMode` code.
    pub precision_mode: u32,
    /// Fixed fractional digit width (`0..=18`); read only when `precision_mode == Fixed`.
    pub fractional_digits: u8,
    /// `SidereonIso8601UtcSuffix` code.
    pub utc_suffix: u32,
}

/// Validated civil date-time parsed from an ISO 8601 / RFC 3339 string,
/// mirroring `sidereon_core::astro::time::Iso8601DateTime`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonIso8601DateTime {
    /// Explicit `SidereonTimeScale` supplied by the caller.
    pub scale: u32,
    /// Proleptic Gregorian year (`0..=9999`), after offset and `24:00:00` normalization.
    pub year: i32,
    /// Calendar month (`1..=12`).
    pub month: u8,
    /// Day of month (`1..=31`).
    pub day: u8,
    /// Hour of day (`0..=23`).
    pub hour: u8,
    /// Minute of hour (`0..=59`).
    pub minute: u8,
    /// Whole second of minute (`0..=60`).
    pub second: u8,
    /// Fractional second in attoseconds (`0..10^18`).
    pub attosecond: u64,
    /// True when the input carried a UTC designator (`Z` or numeric offset).
    pub has_offset: bool,
    /// Signed UTC offset in minutes when `has_offset` is true; zero otherwise.
    pub offset_minutes: i16,
    /// True when the input used an ordinal date (`YYYY-DDD`).
    pub was_ordinal: bool,
    /// True when the input used end-of-day `24:00:00`.
    pub was_end_of_day: bool,
    /// Day of year (`1..=366`) for the normalized civil date.
    pub day_of_year: u16,
    /// Scale-tagged `SidereonClockEpoch` at full split-Julian-date precision.
    pub instant: SidereonClockEpoch,
}

fn map_iso8601_error(
    fn_name: &str,
    err: sidereon_core::astro::time::Iso8601Error,
) -> SidereonStatus {
    crate::engine_error::record_engine_error(
        crate::engine_error::SidereonEngineErrorFamily::Iso8601,
        fn_name,
        crate::engine_error::iso8601_error_value(&err),
    );
    set_last_error(format!("{fn_name}: {err}"));
    SidereonStatus::InvalidArgument
}

unsafe fn iso8601_parse_options_from_c(
    fn_name: &str,
    options: *const SidereonIso8601ParseOptionsV1,
) -> Result<sidereon_core::astro::time::Iso8601Options, SidereonStatus> {
    let Some(opts) = options.as_ref() else {
        return Ok(sidereon_core::astro::time::Iso8601Options::default());
    };
    if opts.abi_version != SIDEREON_ISO8601_PARSE_OPTIONS_V1_ABI {
        set_last_error(format!(
            "{fn_name}: unsupported SidereonIso8601ParseOptionsV1 abi_version {}",
            opts.abi_version
        ));
        return Err(SidereonStatus::InvalidArgument);
    }
    Ok(sidereon_core::astro::time::Iso8601Options::new()
        .with_allow_24_hour(opts.allow_24_hour)
        .with_require_utc_designator(opts.require_utc_designator)
        .with_allow_space_separator(opts.allow_space_separator)
        .with_allow_ordinal_date(opts.allow_ordinal_date)
        .with_allow_lowercase(opts.allow_lowercase))
}

unsafe fn iso8601_format_options_from_c(
    fn_name: &str,
    options: *const SidereonIso8601FormatOptionsV1,
) -> Result<sidereon_core::astro::time::Iso8601FormatOptions, SidereonStatus> {
    use sidereon_core::astro::time::{
        Iso8601DateFormat, Iso8601FormatOptions, Iso8601Precision, Iso8601Separator,
        Iso8601UtcSuffix,
    };
    let Some(opts) = options.as_ref() else {
        return Ok(Iso8601FormatOptions::full());
    };
    if opts.abi_version != SIDEREON_ISO8601_FORMAT_OPTIONS_V1_ABI {
        set_last_error(format!(
            "{fn_name}: unsupported SidereonIso8601FormatOptionsV1 abi_version {}",
            opts.abi_version
        ));
        return Err(SidereonStatus::InvalidArgument);
    }
    let date_format = match opts.date_format {
        v if v == SidereonIso8601DateFormat::Calendar as u32 => Iso8601DateFormat::Calendar,
        v if v == SidereonIso8601DateFormat::Ordinal as u32 => Iso8601DateFormat::Ordinal,
        other => {
            set_last_error(format!("{fn_name}: unknown ISO 8601 date_format {other}"));
            return Err(SidereonStatus::InvalidArgument);
        }
    };
    let separator = match opts.separator {
        v if v == SidereonIso8601Separator::T as u32 => Iso8601Separator::T,
        v if v == SidereonIso8601Separator::Space as u32 => Iso8601Separator::Space,
        other => {
            set_last_error(format!("{fn_name}: unknown ISO 8601 separator {other}"));
            return Err(SidereonStatus::InvalidArgument);
        }
    };
    let precision = match opts.precision_mode {
        v if v == SidereonIso8601PrecisionMode::Fixed as u32 => {
            Iso8601Precision::Fixed(opts.fractional_digits)
        }
        v if v == SidereonIso8601PrecisionMode::Full as u32 => Iso8601Precision::Full,
        other => {
            set_last_error(format!(
                "{fn_name}: unknown ISO 8601 precision_mode {other}"
            ));
            return Err(SidereonStatus::InvalidArgument);
        }
    };
    let utc_suffix = match opts.utc_suffix {
        v if v == SidereonIso8601UtcSuffix::Auto as u32 => Iso8601UtcSuffix::Auto,
        v if v == SidereonIso8601UtcSuffix::None as u32 => Iso8601UtcSuffix::None,
        other => {
            set_last_error(format!("{fn_name}: unknown ISO 8601 utc_suffix {other}"));
            return Err(SidereonStatus::InvalidArgument);
        }
    };
    Ok(Iso8601FormatOptions::full()
        .with_date_format(date_format)
        .with_separator(separator)
        .with_precision(precision)
        .with_utc_suffix(utc_suffix))
}

unsafe fn utf8_str_from_c_bytes<'a>(
    fn_name: &str,
    text: *const u8,
    text_len: usize,
) -> Result<&'a str, SidereonStatus> {
    let bytes = require_slice(text, text_len, fn_name, "text")?;
    std::str::from_utf8(bytes).map_err(|err| {
        let pos = err.valid_up_to();
        crate::engine_error::record_engine_error(
            crate::engine_error::SidereonEngineErrorFamily::Iso8601,
            fn_name,
            serde_json::json!({
                "kind": "unexpected_syntax",
                "fields": {"position": pos, "expected": "valid UTF-8"},
            }),
        );
        set_last_error(format!("{fn_name}: invalid UTF-8 at byte {pos}"));
        SidereonStatus::InvalidArgument
    })
}

/// Initialize default ISO 8601 / RFC 3339 parse options.
///
/// Safety: `out` must point to writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_iso8601_parse_options_v1_default(
    out: *mut SidereonIso8601ParseOptionsV1,
) -> SidereonStatus {
    const OP: &str = "sidereon_iso8601_parse_options_v1_default";
    clear_outputs!([out], []);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        let d = sidereon_core::astro::time::Iso8601Options::default();
        *out = SidereonIso8601ParseOptionsV1 {
            abi_version: SIDEREON_ISO8601_PARSE_OPTIONS_V1_ABI,
            allow_24_hour: d.allow_24_hour,
            require_utc_designator: d.require_utc_designator,
            allow_space_separator: d.allow_space_separator,
            allow_ordinal_date: d.allow_ordinal_date,
            allow_lowercase: d.allow_lowercase,
        };
        SidereonStatus::Ok
    })
}

/// Initialize strict RFC 3339 parse options.
///
/// Safety: `out` must point to writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_iso8601_parse_options_v1_rfc3339(
    out: *mut SidereonIso8601ParseOptionsV1,
) -> SidereonStatus {
    const OP: &str = "sidereon_iso8601_parse_options_v1_rfc3339";
    clear_outputs!([out], []);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        let d = sidereon_core::astro::time::Iso8601Options::rfc3339();
        *out = SidereonIso8601ParseOptionsV1 {
            abi_version: SIDEREON_ISO8601_PARSE_OPTIONS_V1_ABI,
            allow_24_hour: d.allow_24_hour,
            require_utc_designator: d.require_utc_designator,
            allow_space_separator: d.allow_space_separator,
            allow_ordinal_date: d.allow_ordinal_date,
            allow_lowercase: d.allow_lowercase,
        };
        SidereonStatus::Ok
    })
}

/// Initialize full-precision ISO 8601 format options.
///
/// Safety: `out` must point to writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_iso8601_format_options_v1_full(
    out: *mut SidereonIso8601FormatOptionsV1,
) -> SidereonStatus {
    const OP: &str = "sidereon_iso8601_format_options_v1_full";
    clear_outputs!([out], []);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        *out = SidereonIso8601FormatOptionsV1 {
            abi_version: SIDEREON_ISO8601_FORMAT_OPTIONS_V1_ABI,
            date_format: SidereonIso8601DateFormat::Calendar as u32,
            separator: SidereonIso8601Separator::T as u32,
            precision_mode: SidereonIso8601PrecisionMode::Full as u32,
            fractional_digits: 0,
            utc_suffix: SidereonIso8601UtcSuffix::Auto as u32,
        };
        SidereonStatus::Ok
    })
}

/// Initialize fixed-precision ISO 8601 format options.
///
/// Safety: `out` must point to writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_iso8601_format_options_v1_fixed(
    fractional_digits: u8,
    out: *mut SidereonIso8601FormatOptionsV1,
) -> SidereonStatus {
    const OP: &str = "sidereon_iso8601_format_options_v1_fixed";
    clear_outputs!([out], []);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        *out = SidereonIso8601FormatOptionsV1 {
            abi_version: SIDEREON_ISO8601_FORMAT_OPTIONS_V1_ABI,
            date_format: SidereonIso8601DateFormat::Calendar as u32,
            separator: SidereonIso8601Separator::T as u32,
            precision_mode: SidereonIso8601PrecisionMode::Fixed as u32,
            fractional_digits,
            utc_suffix: SidereonIso8601UtcSuffix::Auto as u32,
        };
        SidereonStatus::Ok
    })
}

/// Parse a complete ISO 8601 / RFC 3339 timestamp into civil components,
/// offset metadata, and a full-precision `SidereonClockEpoch`. `options` may
/// be NULL for engine defaults. Parse errors record their zero-based byte
/// `position` under `SIDEREON_ENGINE_ERROR_FAMILY_ISO8601`. Delegates to
/// `sidereon_core::astro::time::Iso8601DateTime::parse`.
///
/// Safety: `text` must point to `text_len` readable UTF-8 bytes (or be NULL
/// when `text_len` is 0); `out` must point to writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_iso8601_parse_datetime(
    text: *const u8,
    text_len: usize,
    scale: u32,
    options: *const SidereonIso8601ParseOptionsV1,
    out: *mut SidereonIso8601DateTime,
) -> SidereonStatus {
    const OP: &str = "sidereon_iso8601_parse_datetime";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        *out = SidereonIso8601DateTime {
            scale: 0,
            year: 0,
            month: 0,
            day: 0,
            hour: 0,
            minute: 0,
            second: 0,
            attosecond: 0,
            has_offset: false,
            offset_minutes: 0,
            was_ordinal: false,
            was_end_of_day: false,
            day_of_year: 0,
            instant: crate::rinex_clock::absent_clock_epoch(),
        };
        let scale = c_try!(time_scale_from_c_code(OP, "scale", scale));
        let opts = c_try!(iso8601_parse_options_from_c(OP, options));
        let text = c_try!(utf8_str_from_c_bytes(OP, text, text_len));
        match sidereon_core::astro::time::Iso8601DateTime::parse(text, scale, opts) {
            Ok(dt) => {
                *out = SidereonIso8601DateTime {
                    scale: time_scale_to_c_code(dt.scale),
                    year: dt.year,
                    month: dt.month,
                    day: dt.day,
                    hour: dt.hour,
                    minute: dt.minute,
                    second: dt.second,
                    attosecond: dt.attosecond,
                    has_offset: dt.offset_minutes.is_some(),
                    offset_minutes: dt.offset_minutes.unwrap_or(0),
                    was_ordinal: dt.was_ordinal,
                    was_end_of_day: dt.was_end_of_day,
                    day_of_year: dt.day_of_year(),
                    instant: crate::rinex_clock::instant_to_clock_epoch(&dt.to_instant()),
                };
                SidereonStatus::Ok
            }
            Err(err) => map_iso8601_error(OP, err),
        }
    })
}

/// Parse an ISO 8601 / RFC 3339 timestamp and resolve its `SidereonTimeScales`
/// directly via `Iso8601DateTime::parse` and `Iso8601DateTime::to_time_scales`.
///
/// Safety: `text` must point to `text_len` readable UTF-8 bytes (or be NULL
/// when `text_len` is 0); `out` must point to writable `SidereonTimeScales`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_iso8601_parse_time_scales(
    text: *const u8,
    text_len: usize,
    scale: u32,
    options: *const SidereonIso8601ParseOptionsV1,
    out: *mut SidereonTimeScales,
) -> SidereonStatus {
    const OP: &str = "sidereon_iso8601_parse_time_scales";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        *out = SidereonTimeScales::zeroed();
        let scale = c_try!(time_scale_from_c_code(OP, "scale", scale));
        let opts = c_try!(iso8601_parse_options_from_c(OP, options));
        let text = c_try!(utf8_str_from_c_bytes(OP, text, text_len));
        let dt = match sidereon_core::astro::time::Iso8601DateTime::parse(text, scale, opts) {
            Ok(dt) => dt,
            Err(err) => return map_iso8601_error(OP, err),
        };
        match dt.to_time_scales() {
            Ok(ts) => {
                *out = SidereonTimeScales::from_core(&ts);
                SidereonStatus::Ok
            }
            Err(err) => map_time_coverage_error(OP, err),
        }
    })
}

/// Parse a complete ISO 8601 / RFC 3339 timestamp directly into a scale-tagged
/// `SidereonClockEpoch`. `options` may be NULL for engine defaults. Delegates
/// to `Instant::parse_iso8601`.
///
/// Safety: `text` must point to `text_len` readable UTF-8 bytes (or be NULL
/// when `text_len` is 0); `out` must point to writable `SidereonClockEpoch`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_instant_parse_iso8601(
    text: *const u8,
    text_len: usize,
    scale: u32,
    options: *const SidereonIso8601ParseOptionsV1,
    out: *mut SidereonClockEpoch,
) -> SidereonStatus {
    const OP: &str = "sidereon_instant_parse_iso8601";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        *out = crate::rinex_clock::absent_clock_epoch();
        let scale = c_try!(time_scale_from_c_code(OP, "scale", scale));
        let opts = c_try!(iso8601_parse_options_from_c(OP, options));
        let text = c_try!(utf8_str_from_c_bytes(OP, text, text_len));
        match Instant::parse_iso8601(text, scale, opts) {
            Ok(instant) => {
                *out = crate::rinex_clock::instant_to_clock_epoch(&instant);
                SidereonStatus::Ok
            }
            Err(err) => map_iso8601_error(OP, err),
        }
    })
}

/// Format a `SidereonClockEpoch` as calendar ISO 8601 with `fractional_digits`
/// (`0..=18`) digits after the decimal point. Uses the variable-length UTF-8
/// byte output contract. Delegates to `Instant::to_iso8601`.
///
/// Safety: `instant` must point to a `SidereonClockEpoch`; `out` must point to
/// `out_len` writable bytes or be NULL when `out_len` is 0; `out_written` and
/// `out_required` must point to `size_t` values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_instant_to_iso8601(
    instant: *const SidereonClockEpoch,
    fractional_digits: u8,
    out: *mut u8,
    out_len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_instant_to_iso8601";
    clear_outputs!([out_written, out_required; out => out_len], [instant]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let instant = c_try!(require_ref(instant, OP, "instant"));
        let core_instant = c_try!(crate::rinex_clock::clock_epoch_from_c(
            OP, "instant", instant
        ));
        let formatted = match core_instant.to_iso8601(fractional_digits) {
            Ok(text) => text,
            Err(err) => return map_iso8601_error(OP, err),
        };
        c_try!(copy_prefix_to_c(
            OP,
            "out",
            formatted.as_bytes(),
            out,
            out_len,
            out_written,
            out_required,
        ));
        SidereonStatus::Ok
    })
}

/// Format a `SidereonClockEpoch` using the shortest decimal representation
/// that parses back to exact split bits. Uses the variable-length UTF-8 byte
/// output contract. Delegates to `Instant::to_iso8601_full_precision`.
///
/// Safety: `instant` must point to a `SidereonClockEpoch`; `out` must point to
/// `out_len` writable bytes or be NULL when `out_len` is 0; `out_written` and
/// `out_required` must point to `size_t` values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_instant_to_iso8601_full_precision(
    instant: *const SidereonClockEpoch,
    out: *mut u8,
    out_len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_instant_to_iso8601_full_precision";
    clear_outputs!([out_written, out_required; out => out_len], [instant]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let instant = c_try!(require_ref(instant, OP, "instant"));
        let core_instant = c_try!(crate::rinex_clock::clock_epoch_from_c(
            OP, "instant", instant
        ));
        let formatted = match core_instant.to_iso8601_full_precision() {
            Ok(text) => text,
            Err(err) => return map_iso8601_error(OP, err),
        };
        c_try!(copy_prefix_to_c(
            OP,
            "out",
            formatted.as_bytes(),
            out,
            out_len,
            out_written,
            out_required,
        ));
        SidereonStatus::Ok
    })
}

/// Format a `SidereonClockEpoch` as ISO 8601 / RFC 3339 with explicit layout,
/// separator, precision, and UTC suffix options (`options` may be NULL for
/// full-precision defaults). Uses the variable-length UTF-8 byte output
/// contract. Delegates to `Instant::to_iso8601_with_options`.
///
/// Safety: `instant` must point to a `SidereonClockEpoch`; `out` must point to
/// `out_len` writable bytes or be NULL when `out_len` is 0; `out_written` and
/// `out_required` must point to `size_t` values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_instant_to_iso8601_with_options(
    instant: *const SidereonClockEpoch,
    options: *const SidereonIso8601FormatOptionsV1,
    out: *mut u8,
    out_len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_instant_to_iso8601_with_options";
    clear_outputs!([out_written, out_required; out => out_len], [instant, options]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let instant = c_try!(require_ref(instant, OP, "instant"));
        let opts = c_try!(iso8601_format_options_from_c(OP, options));
        let core_instant = c_try!(crate::rinex_clock::clock_epoch_from_c(
            OP, "instant", instant
        ));
        let formatted = match core_instant.to_iso8601_with_options(opts) {
            Ok(text) => text,
            Err(err) => return map_iso8601_error(OP, err),
        };
        c_try!(copy_prefix_to_c(
            OP,
            "out",
            formatted.as_bytes(),
            out,
            out_len,
            out_written,
            out_required,
        ));
        SidereonStatus::Ok
    })
}

// ===========================================================================
// GPS coordinate seconds, GPS coordinate days, and split MJD
// (sidereon_core::astro::time::gps_coord)
// ===========================================================================

/// Julian Date of the GPS epoch (`1980-01-06T00:00:00`, `2444244.5`).
pub const SIDEREON_GPS_EPOCH_JD: f64 = 2_444_244.5;

/// Modified Julian Date of the GPS epoch (`1980-01-06T00:00:00`, `44244`).
pub const SIDEREON_GPS_EPOCH_MJD: i32 = 44_244;

/// Integer Julian Day Number of the GPS epoch calendar day (`2444245`).
pub const SIDEREON_GPS_EPOCH_JDN: i64 = 2_444_245;

const _: () = {
    assert!(SIDEREON_GPS_EPOCH_JD.to_bits() == sidereon_core::astro::time::GPS_EPOCH_JD.to_bits());
    assert!(SIDEREON_GPS_EPOCH_MJD == sidereon_core::astro::time::GPS_EPOCH_MJD);
    assert!(SIDEREON_GPS_EPOCH_JDN == sidereon_core::astro::time::GPS_EPOCH_JDN);
};

/// Scale-dependent continuous seconds elapsed since `1980-01-06T00:00:00` in
/// `scale`, split into whole seconds and sub-second fraction in `[0, 1)`.
/// Mirrors `sidereon_core::astro::time::GpsCoordSeconds`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SidereonGpsCoordSeconds {
    /// `SidereonTimeScale` code.
    pub scale: u32,
    /// Whole continuous seconds elapsed since `1980-01-06T00:00:00` in `scale`.
    pub whole_s: i64,
    /// Sub-second residual in `[0.0, 1.0)`.
    pub frac_s: f64,
}

/// Scale-dependent continuous days elapsed since `1980-01-06T00:00:00` in
/// `scale`, split into whole days and day fraction in `[0, 1)`.
/// Mirrors `sidereon_core::astro::time::GpsCoordDays`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SidereonGpsCoordDays {
    /// `SidereonTimeScale` code.
    pub scale: u32,
    /// Whole days elapsed since `1980-01-06T00:00:00` in `scale`.
    pub days: i64,
    /// Within-day fraction in `[0.0, 1.0)`.
    pub fraction: f64,
}

/// Scale-dependent two-part Modified Julian Date (`MJD = JD - 2400000.5`).
/// Mirrors `sidereon_core::astro::time::ModifiedJulianDateSplit`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SidereonModifiedJulianDateSplit {
    /// `SidereonTimeScale` code.
    pub scale: u32,
    /// Whole Modified Julian Day (`0.0` is `1858-11-17T00:00:00`).
    pub mjd_whole: f64,
    /// Residual day fraction relative to `mjd_whole` in `[-1.0, 1.0]`.
    pub fraction: f64,
}

fn gps_coord_seconds_from_c(
    fn_name: &str,
    coord: &SidereonGpsCoordSeconds,
) -> Result<sidereon_core::astro::time::GpsCoordSeconds, SidereonStatus> {
    let scale = time_scale_from_c_code(fn_name, "scale", coord.scale)?;
    sidereon_core::astro::time::GpsCoordSeconds::new(scale, coord.whole_s, coord.frac_s).map_err(
        |err| {
            let legacy = format!("{fn_name}: {err}");
            crate::engine_error::time_model_error(fn_name, err, legacy)
        },
    )
}

fn gps_coord_days_from_c(
    fn_name: &str,
    gps_days: &SidereonGpsCoordDays,
) -> Result<sidereon_core::astro::time::GpsCoordDays, SidereonStatus> {
    let scale = time_scale_from_c_code(fn_name, "scale", gps_days.scale)?;
    sidereon_core::astro::time::GpsCoordDays::new(scale, gps_days.days, gps_days.fraction).map_err(
        |err| {
            let legacy = format!("{fn_name}: {err}");
            crate::engine_error::time_model_error(fn_name, err, legacy)
        },
    )
}

pub(crate) fn mjd_split_from_c(
    fn_name: &str,
    mjd: &SidereonModifiedJulianDateSplit,
) -> Result<sidereon_core::astro::time::ModifiedJulianDateSplit, SidereonStatus> {
    let scale = time_scale_from_c_code(fn_name, "scale", mjd.scale)?;
    sidereon_core::astro::time::ModifiedJulianDateSplit::new(scale, mjd.mjd_whole, mjd.fraction)
        .map_err(|err| {
            let legacy = format!("{fn_name}: {err}");
            crate::engine_error::time_model_error(fn_name, err, legacy)
        })
}

/// Construct and validate a `SidereonGpsCoordSeconds`. Delegates to
/// `GpsCoordSeconds::new`.
///
/// Safety: `out` must point to writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_gps_coord_seconds_new(
    scale: u32,
    whole_s: i64,
    frac_s: f64,
    out: *mut SidereonGpsCoordSeconds,
) -> SidereonStatus {
    const OP: &str = "sidereon_gps_coord_seconds_new";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        *out = SidereonGpsCoordSeconds::default();
        let scale = c_try!(time_scale_from_c_code(OP, "scale", scale));
        match sidereon_core::astro::time::GpsCoordSeconds::new(scale, whole_s, frac_s) {
            Ok(v) => {
                *out = SidereonGpsCoordSeconds {
                    scale: time_scale_to_c_code(v.scale),
                    whole_s: v.whole_s,
                    frac_s: v.frac_s,
                };
                SidereonStatus::Ok
            }
            Err(err) => {
                let legacy = format!("{OP}: {err}");
                crate::engine_error::time_model_error(OP, err, legacy)
            }
        }
    })
}

/// Split a finite floating-point GPS coordinate seconds value into whole and
/// fractional seconds without intermediate cancellation. Delegates to
/// `GpsCoordSeconds::from_seconds`.
///
/// Safety: `out` must point to writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_gps_coord_seconds_from_seconds(
    scale: u32,
    seconds: f64,
    out: *mut SidereonGpsCoordSeconds,
) -> SidereonStatus {
    const OP: &str = "sidereon_gps_coord_seconds_from_seconds";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        *out = SidereonGpsCoordSeconds::default();
        let scale = c_try!(time_scale_from_c_code(OP, "scale", scale));
        match sidereon_core::astro::time::GpsCoordSeconds::from_seconds(scale, seconds) {
            Ok(v) => {
                *out = SidereonGpsCoordSeconds {
                    scale: time_scale_to_c_code(v.scale),
                    whole_s: v.whole_s,
                    frac_s: v.frac_s,
                };
                SidereonStatus::Ok
            }
            Err(err) => {
                let legacy = format!("{OP}: {err}");
                crate::engine_error::time_model_error(OP, err, legacy)
            }
        }
    })
}

/// Recombine a validated `SidereonGpsCoordSeconds` into a single `double`,
/// rounded once to nearest (ties to even). Delegates to
/// `GpsCoordSeconds::to_seconds`.
///
/// Safety: `coord` must point to a `SidereonGpsCoordSeconds`; `out_seconds`
/// must point to a writable double.
#[no_mangle]
pub unsafe extern "C" fn sidereon_gps_coord_seconds_to_seconds(
    coord: *const SidereonGpsCoordSeconds,
    out_seconds: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_gps_coord_seconds_to_seconds";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_seconds = c_try!(require_out(out_seconds, OP, "out_seconds"));
        *out_seconds = 0.0;
        let coord = c_try!(require_ref(coord, OP, "coord"));
        let core_coord = c_try!(gps_coord_seconds_from_c(OP, coord));
        *out_seconds = core_coord.to_seconds();
        SidereonStatus::Ok
    })
}

/// Construct a `SidereonClockEpoch` in `scale` from continuous coordinate
/// seconds elapsed since `1980-01-06T00:00:00` in `scale`. Delegates to
/// `Instant::from_gps_coord_seconds`.
///
/// Safety: `out` must point to writable `SidereonClockEpoch` storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_instant_from_gps_coord_seconds(
    scale: u32,
    seconds: f64,
    out: *mut SidereonClockEpoch,
) -> SidereonStatus {
    const OP: &str = "sidereon_instant_from_gps_coord_seconds";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        *out = crate::rinex_clock::absent_clock_epoch();
        let scale = c_try!(time_scale_from_c_code(OP, "scale", scale));
        match Instant::from_gps_coord_seconds(scale, seconds) {
            Ok(instant) => {
                *out = crate::rinex_clock::instant_to_clock_epoch(&instant);
                SidereonStatus::Ok
            }
            Err(err) => {
                let legacy = format!("{OP}: {err}");
                crate::engine_error::time_model_error(OP, err, legacy)
            }
        }
    })
}

/// Return an instant's continuous GPS coordinate seconds rounded once to
/// nearest `double`. Delegates to `Instant::gps_coord_seconds`.
///
/// Safety: `instant` must point to a `SidereonClockEpoch`; `out_seconds` must
/// point to a writable double.
#[no_mangle]
pub unsafe extern "C" fn sidereon_instant_gps_coord_seconds(
    instant: *const SidereonClockEpoch,
    out_seconds: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_instant_gps_coord_seconds";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_seconds = c_try!(require_out(out_seconds, OP, "out_seconds"));
        *out_seconds = 0.0;
        let instant = c_try!(require_ref(instant, OP, "instant"));
        let core_instant = c_try!(crate::rinex_clock::clock_epoch_from_c(
            OP, "instant", instant
        ));
        match core_instant.gps_coord_seconds() {
            Ok(seconds) => {
                *out_seconds = seconds;
                SidereonStatus::Ok
            }
            Err(err) => {
                let legacy = format!("{OP}: {err}");
                crate::engine_error::time_model_error(OP, err, legacy)
            }
        }
    })
}

/// Construct a `SidereonClockEpoch` from split `SidereonGpsCoordSeconds` at
/// full split-Julian-date precision. Delegates to
/// `Instant::from_gps_coord_seconds_split`.
///
/// Safety: `coord` must point to a `SidereonGpsCoordSeconds`; `out` must point
/// to writable `SidereonClockEpoch` storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_instant_from_gps_coord_seconds_split(
    coord: *const SidereonGpsCoordSeconds,
    out: *mut SidereonClockEpoch,
) -> SidereonStatus {
    const OP: &str = "sidereon_instant_from_gps_coord_seconds_split";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        *out = crate::rinex_clock::absent_clock_epoch();
        let coord = c_try!(require_ref(coord, OP, "coord"));
        let core_coord = c_try!(gps_coord_seconds_from_c(OP, coord));
        match Instant::from_gps_coord_seconds_split(core_coord) {
            Ok(instant) => {
                *out = crate::rinex_clock::instant_to_clock_epoch(&instant);
                SidereonStatus::Ok
            }
            Err(err) => {
                let legacy = format!("{OP}: {err}");
                crate::engine_error::time_model_error(OP, err, legacy)
            }
        }
    })
}

/// Extract split `SidereonGpsCoordSeconds` from a `SidereonClockEpoch`.
/// Delegates to `Instant::gps_coord_seconds_split`.
///
/// Safety: `instant` must point to a `SidereonClockEpoch`; `out` must point to
/// writable `SidereonGpsCoordSeconds` storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_instant_gps_coord_seconds_split(
    instant: *const SidereonClockEpoch,
    out: *mut SidereonGpsCoordSeconds,
) -> SidereonStatus {
    const OP: &str = "sidereon_instant_gps_coord_seconds_split";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        *out = SidereonGpsCoordSeconds::default();
        let instant = c_try!(require_ref(instant, OP, "instant"));
        let core_instant = c_try!(crate::rinex_clock::clock_epoch_from_c(
            OP, "instant", instant
        ));
        match core_instant.gps_coord_seconds_split() {
            Ok(v) => {
                *out = SidereonGpsCoordSeconds {
                    scale: time_scale_to_c_code(v.scale),
                    whole_s: v.whole_s,
                    frac_s: v.frac_s,
                };
                SidereonStatus::Ok
            }
            Err(err) => {
                let legacy = format!("{OP}: {err}");
                crate::engine_error::time_model_error(OP, err, legacy)
            }
        }
    })
}

/// Construct and validate a `SidereonGpsCoordDays`. Delegates to
/// `GpsCoordDays::new`.
///
/// Safety: `out` must point to writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_gps_coord_days_new(
    scale: u32,
    days: i64,
    fraction: f64,
    out: *mut SidereonGpsCoordDays,
) -> SidereonStatus {
    const OP: &str = "sidereon_gps_coord_days_new";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        *out = SidereonGpsCoordDays::default();
        let scale = c_try!(time_scale_from_c_code(OP, "scale", scale));
        match sidereon_core::astro::time::GpsCoordDays::new(scale, days, fraction) {
            Ok(v) => {
                *out = SidereonGpsCoordDays {
                    scale: time_scale_to_c_code(v.scale),
                    days: v.days,
                    fraction: v.fraction,
                };
                SidereonStatus::Ok
            }
            Err(err) => {
                let legacy = format!("{OP}: {err}");
                crate::engine_error::time_model_error(OP, err, legacy)
            }
        }
    })
}

/// Recombine a validated `SidereonGpsCoordDays` into a single `double` day
/// count, rounded once to nearest (ties to even). Delegates to
/// `GpsCoordDays::to_days`.
///
/// Safety: `gps_days` must point to a `SidereonGpsCoordDays`; `out_days` must
/// point to a writable double.
#[no_mangle]
pub unsafe extern "C" fn sidereon_gps_coord_days_to_days(
    gps_days: *const SidereonGpsCoordDays,
    out_days: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_gps_coord_days_to_days";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_days = c_try!(require_out(out_days, OP, "out_days"));
        *out_days = 0.0;
        let gps_days = c_try!(require_ref(gps_days, OP, "gps_days"));
        let core_days = c_try!(gps_coord_days_from_c(OP, gps_days));
        *out_days = core_days.to_days();
        SidereonStatus::Ok
    })
}

/// Construct a `SidereonClockEpoch` from split `SidereonGpsCoordDays`.
/// Delegates to `Instant::from_gps_coord_days`.
///
/// Safety: `gps_days` must point to a `SidereonGpsCoordDays`; `out` must point
/// to writable `SidereonClockEpoch` storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_instant_from_gps_coord_days(
    gps_days: *const SidereonGpsCoordDays,
    out: *mut SidereonClockEpoch,
) -> SidereonStatus {
    const OP: &str = "sidereon_instant_from_gps_coord_days";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        *out = crate::rinex_clock::absent_clock_epoch();
        let gps_days = c_try!(require_ref(gps_days, OP, "gps_days"));
        let core_days = c_try!(gps_coord_days_from_c(OP, gps_days));
        match Instant::from_gps_coord_days(core_days) {
            Ok(instant) => {
                *out = crate::rinex_clock::instant_to_clock_epoch(&instant);
                SidereonStatus::Ok
            }
            Err(err) => {
                let legacy = format!("{OP}: {err}");
                crate::engine_error::time_model_error(OP, err, legacy)
            }
        }
    })
}

/// Extract split `SidereonGpsCoordDays` from a `SidereonClockEpoch`. Delegates
/// to `Instant::gps_coord_days`.
///
/// Safety: `instant` must point to a `SidereonClockEpoch`; `out` must point to
/// writable `SidereonGpsCoordDays` storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_instant_gps_coord_days(
    instant: *const SidereonClockEpoch,
    out: *mut SidereonGpsCoordDays,
) -> SidereonStatus {
    const OP: &str = "sidereon_instant_gps_coord_days";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        *out = SidereonGpsCoordDays::default();
        let instant = c_try!(require_ref(instant, OP, "instant"));
        let core_instant = c_try!(crate::rinex_clock::clock_epoch_from_c(
            OP, "instant", instant
        ));
        match core_instant.gps_coord_days() {
            Ok(v) => {
                *out = SidereonGpsCoordDays {
                    scale: time_scale_to_c_code(v.scale),
                    days: v.days,
                    fraction: v.fraction,
                };
                SidereonStatus::Ok
            }
            Err(err) => {
                let legacy = format!("{OP}: {err}");
                crate::engine_error::time_model_error(OP, err, legacy)
            }
        }
    })
}

/// Construct and validate a `SidereonModifiedJulianDateSplit`. Delegates to
/// `ModifiedJulianDateSplit::new`.
///
/// Safety: `out` must point to writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_mjd_split_new(
    scale: u32,
    mjd_whole: f64,
    fraction: f64,
    out: *mut SidereonModifiedJulianDateSplit,
) -> SidereonStatus {
    const OP: &str = "sidereon_mjd_split_new";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        *out = SidereonModifiedJulianDateSplit::default();
        let scale = c_try!(time_scale_from_c_code(OP, "scale", scale));
        match sidereon_core::astro::time::ModifiedJulianDateSplit::new(scale, mjd_whole, fraction) {
            Ok(v) => {
                *out = SidereonModifiedJulianDateSplit {
                    scale: time_scale_to_c_code(v.scale),
                    mjd_whole: v.mjd_whole,
                    fraction: v.fraction,
                };
                SidereonStatus::Ok
            }
            Err(err) => {
                let legacy = format!("{OP}: {err}");
                crate::engine_error::time_model_error(OP, err, legacy)
            }
        }
    })
}

/// Recombine a validated `SidereonModifiedJulianDateSplit` into a single
/// `double` MJD. Delegates to `ModifiedJulianDateSplit::to_mjd`.
///
/// Safety: `mjd` must point to a `SidereonModifiedJulianDateSplit`; `out_mjd`
/// must point to a writable double.
#[no_mangle]
pub unsafe extern "C" fn sidereon_mjd_split_to_mjd(
    mjd: *const SidereonModifiedJulianDateSplit,
    out_mjd: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_mjd_split_to_mjd";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_mjd = c_try!(require_out(out_mjd, OP, "out_mjd"));
        *out_mjd = 0.0;
        let mjd = c_try!(require_ref(mjd, OP, "mjd"));
        let core_mjd = c_try!(mjd_split_from_c(OP, mjd));
        *out_mjd = core_mjd.to_mjd();
        SidereonStatus::Ok
    })
}

/// Construct a `SidereonClockEpoch` from a `SidereonModifiedJulianDateSplit`.
/// Delegates to `Instant::from_mjd_split`.
///
/// Safety: `mjd` must point to a `SidereonModifiedJulianDateSplit`; `out` must
/// point to writable `SidereonClockEpoch` storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_instant_from_mjd_split(
    mjd: *const SidereonModifiedJulianDateSplit,
    out: *mut SidereonClockEpoch,
) -> SidereonStatus {
    const OP: &str = "sidereon_instant_from_mjd_split";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        *out = crate::rinex_clock::absent_clock_epoch();
        let mjd = c_try!(require_ref(mjd, OP, "mjd"));
        let core_mjd = c_try!(mjd_split_from_c(OP, mjd));
        match Instant::from_mjd_split(core_mjd) {
            Ok(instant) => {
                *out = crate::rinex_clock::instant_to_clock_epoch(&instant);
                SidereonStatus::Ok
            }
            Err(err) => {
                let legacy = format!("{OP}: {err}");
                crate::engine_error::time_model_error(OP, err, legacy)
            }
        }
    })
}

/// Extract a `SidereonModifiedJulianDateSplit` from a `SidereonClockEpoch`.
/// Delegates to `Instant::mjd_split`.
///
/// Safety: `instant` must point to a `SidereonClockEpoch`; `out` must point to
/// writable `SidereonModifiedJulianDateSplit` storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_instant_mjd_split(
    instant: *const SidereonClockEpoch,
    out: *mut SidereonModifiedJulianDateSplit,
) -> SidereonStatus {
    const OP: &str = "sidereon_instant_mjd_split";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        *out = SidereonModifiedJulianDateSplit::default();
        let instant = c_try!(require_ref(instant, OP, "instant"));
        let core_instant = c_try!(crate::rinex_clock::clock_epoch_from_c(
            OP, "instant", instant
        ));
        match core_instant.mjd_split() {
            Ok(v) => {
                *out = SidereonModifiedJulianDateSplit {
                    scale: time_scale_to_c_code(v.scale),
                    mjd_whole: v.mjd_whole,
                    fraction: v.fraction,
                };
                SidereonStatus::Ok
            }
            Err(err) => {
                let legacy = format!("{OP}: {err}");
                crate::engine_error::time_model_error(OP, err, legacy)
            }
        }
    })
}

// ===========================================================================
// CCSDS 301.0-B-4 CDS and CUC binary time codes (sidereon_core::astro::time::ccsds)
// ===========================================================================

/// Modified Julian Date of the CCSDS standard Level 1 epoch (`1958-01-01`, `36204`).
pub const SIDEREON_CCSDS_EPOCH_MJD: i32 = 36_204;

/// Julian Date of the CCSDS standard Level 1 epoch (`1958-01-01`, `2436204.5`).
pub const SIDEREON_CCSDS_EPOCH_JD: f64 = 2_436_204.5;

/// Modified Julian Date of the `1950-01-01` agency epoch cited in CCSDS
/// 301.0-B-4 Annex B3.2 (`33282`).
pub const SIDEREON_CCSDS_AGENCY_1950_EPOCH_MJD: i32 = 33_282;

const _: () = {
    assert!(SIDEREON_CCSDS_EPOCH_MJD == sidereon_core::astro::time::CCSDS_EPOCH_MJD);
    assert!(
        SIDEREON_CCSDS_EPOCH_JD.to_bits() == sidereon_core::astro::time::CCSDS_EPOCH_JD.to_bits()
    );
    assert!(
        SIDEREON_CCSDS_AGENCY_1950_EPOCH_MJD
            == sidereon_core::astro::time::CCSDS_AGENCY_1950_EPOCH_MJD
    );
};

/// ABI version for `SidereonCcsdsCdsDecodeOptionsV1`.
pub const SIDEREON_CCSDS_CDS_DECODE_OPTIONS_V1_ABI: u32 = 1;

/// ABI version for `SidereonCcsdsCucDecodeOptionsV1`.
pub const SIDEREON_CCSDS_CUC_DECODE_OPTIONS_V1_ABI: u32 = 1;

/// Reference epoch kind for a CCSDS Day Segmented (CDS) time code.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonCcsdsCdsEpochKind {
    /// Level 1 standard epoch `1958-01-01T00:00:00 UTC` (MJD 36204).
    Standard1958 = 0,
    /// Level 2 agency-defined epoch at `00:00:00 UTC` of `agency_mjd`.
    Agency = 1,
}

/// Day-counter width in a CCSDS CDS T-field.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonCcsdsCdsDayWidth {
    /// 16-bit unsigned big-endian day counter (`0..=65535`).
    Bits16 = 0,
    /// 24-bit unsigned big-endian day counter (`0..=16777215`).
    Bits24 = 1,
}

/// Sub-millisecond resolution selector for CCSDS CDS time codes.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonCcsdsCdsSubmillisResolution {
    /// No sub-millisecond segment (millisecond resolution).
    None = 0,
    /// 16-bit microsecond-of-millisecond segment (`0..=999`).
    Microseconds = 1,
    /// 32-bit picosecond-of-millisecond segment (`0..=999999999`).
    Picoseconds = 2,
}

/// Reference epoch kind for a CCSDS Unsegmented (CUC) time code.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonCcsdsCucEpochKind {
    /// Level 1 standard epoch `1958-01-01T00:00:00 TAI` (MJD 36204).
    Standard1958Tai = 0,
    /// Level 2 agency-defined epoch in a continuous time scale at `agency_epoch_mjd`.
    Agency = 1,
}

/// Reference epoch for a CCSDS CDS timestamp.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SidereonCcsdsCdsEpoch {
    /// `SidereonCcsdsCdsEpochKind` code.
    pub kind: u32,
    /// Integer MJD of the agency epoch (read only when `kind == Agency`).
    pub agency_mjd: i32,
}

/// Decoded 1-octet P-field for CCSDS Day Segmented (CDS) time.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SidereonCcsdsCdsPField {
    /// False for Level 1 1958 epoch; true for Level 2 agency epoch.
    pub agency_epoch: bool,
    /// `SidereonCcsdsCdsDayWidth` code.
    pub day_width: u32,
    /// `SidereonCcsdsCdsSubmillisResolution` code.
    pub submillis_resolution: u32,
}

/// CCSDS 301.0-B-4 Day Segmented (CDS) UTC timestamp, mirroring `CcsdsCdsTime`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SidereonCcsdsCdsTime {
    /// Reference epoch (`Standard1958` or `Agency`).
    pub epoch: SidereonCcsdsCdsEpoch,
    /// `SidereonCcsdsCdsDayWidth` code.
    pub day_width: u32,
    /// Whole UTC days elapsed since `epoch`.
    pub days: u32,
    /// Milliseconds elapsed within the UTC day (`0..=86399999`, or up to `86400999` on a leap-second day).
    pub millis_of_day: u32,
    /// `SidereonCcsdsCdsSubmillisResolution` code.
    pub submillis_resolution: u32,
    /// Microseconds within the millisecond (`0..=999`, read only when `submillis_resolution == Microseconds`).
    pub microseconds: u16,
    /// Picoseconds within the millisecond (`0..=999999999`, read only when `submillis_resolution == Picoseconds`).
    pub picoseconds: u32,
}

/// Versioned decode options for CCSDS CDS binary time codes.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SidereonCcsdsCdsDecodeOptionsV1 {
    /// ABI version; must be `SIDEREON_CCSDS_CDS_DECODE_OPTIONS_V1_ABI` (1).
    pub abi_version: u32,
    /// When true, `implicit_p_field` supplies the P-field and the T-field starts at byte 0.
    pub has_implicit_p_field: bool,
    /// Implicit 1-octet CDS P-field (read only when `has_implicit_p_field` is true).
    pub implicit_p_field: u8,
    /// When true, `agency_epoch_mjd` supplies the Level 2 agency MJD.
    pub has_agency_epoch_mjd: bool,
    /// Agency epoch MJD (read only when `has_agency_epoch_mjd` is true).
    pub agency_epoch_mjd: i32,
}

/// Reference epoch and continuous scale for a CCSDS CUC timestamp.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SidereonCcsdsCucEpoch {
    /// `SidereonCcsdsCucEpochKind` code.
    pub kind: u32,
    /// Continuous `SidereonTimeScale` (read only when `kind == Agency`).
    pub agency_scale: u32,
    /// Integer MJD of the agency epoch (read only when `kind == Agency`).
    pub agency_epoch_mjd: i32,
}

/// Decoded 1- or 2-octet P-field for CCSDS Unsegmented (CUC) time.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SidereonCcsdsCucPField {
    /// False for Level 1 1958 TAI (`001`); true for Level 2 agency (`010`).
    pub agency_epoch: bool,
    /// Number of coarse whole-second octets (`1..=7`).
    pub coarse_octets: u8,
    /// Number of fine fractional-second octets (`0..=10`).
    pub fine_octets: u8,
    /// Mission-reserved bits 6-7 of the optional second P-field octet (`0..=3`).
    pub agency_reserved_bits: u8,
}

/// CCSDS 301.0-B-4 Unsegmented (CUC) continuous binary timestamp, mirroring
/// `CcsdsCucTime`. The unsigned 128-bit `fine_fraction` (up to 10 octets = 80
/// bits) is carried losslessly in `fine_fraction_high` and `fine_fraction_low`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SidereonCcsdsCucTime {
    /// Reference epoch and continuous scale.
    pub epoch: SidereonCcsdsCucEpoch,
    /// Number of coarse whole-second octets (`1..=7`).
    pub coarse_octets: u8,
    /// Number of fine fractional-second octets (`0..=10`).
    pub fine_octets: u8,
    /// Elapsed whole seconds since `epoch`.
    pub coarse_seconds: u64,
    /// High 64 bits of unsigned 128-bit binary fractional second (`fine_fraction >> 64`).
    pub fine_fraction_high: u64,
    /// Low 64 bits of unsigned 128-bit binary fractional second (`fine_fraction & u64::MAX`).
    pub fine_fraction_low: u64,
}

/// Versioned decode options for CCSDS CUC binary time codes.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SidereonCcsdsCucDecodeOptionsV1 {
    /// ABI version; must be `SIDEREON_CCSDS_CUC_DECODE_OPTIONS_V1_ABI` (1).
    pub abi_version: u32,
    /// When true, `implicit_p_field` supplies the P-field and the T-field starts at byte 0.
    pub has_implicit_p_field: bool,
    /// Implicit CUC P-field (read only when `has_implicit_p_field` is true).
    pub implicit_p_field: SidereonCcsdsCucPField,
    /// When true, `agency_scale` and `agency_epoch_mjd` supply the Level 2 agency epoch.
    pub has_agency_epoch: bool,
    /// Continuous `SidereonTimeScale` (read only when `has_agency_epoch` is true).
    pub agency_scale: u32,
    /// Integer MJD of the agency epoch (read only when `has_agency_epoch` is true).
    pub agency_epoch_mjd: i32,
}

fn map_ccsds_time_error(
    fn_name: &str,
    err: sidereon_core::astro::time::CcsdsTimeError,
) -> SidereonStatus {
    crate::engine_error::record_engine_error(
        crate::engine_error::SidereonEngineErrorFamily::CcsdsTime,
        fn_name,
        crate::engine_error::ccsds_time_error_value(&err),
    );
    set_last_error(format!("{fn_name}: {err}"));
    SidereonStatus::InvalidArgument
}

fn cds_epoch_from_c(
    fn_name: &str,
    epoch: SidereonCcsdsCdsEpoch,
) -> Result<sidereon_core::astro::time::CdsEpoch, SidereonStatus> {
    use sidereon_core::astro::time::CdsEpoch;
    match epoch.kind {
        v if v == SidereonCcsdsCdsEpochKind::Standard1958 as u32 => Ok(CdsEpoch::Standard1958),
        v if v == SidereonCcsdsCdsEpochKind::Agency as u32 => Ok(CdsEpoch::Agency {
            mjd: epoch.agency_mjd,
        }),
        other => {
            set_last_error(format!("{fn_name}: unknown CDS epoch kind {other}"));
            Err(SidereonStatus::InvalidArgument)
        }
    }
}

fn cds_epoch_to_c(epoch: sidereon_core::astro::time::CdsEpoch) -> SidereonCcsdsCdsEpoch {
    use sidereon_core::astro::time::CdsEpoch;
    match epoch {
        CdsEpoch::Standard1958 => SidereonCcsdsCdsEpoch {
            kind: SidereonCcsdsCdsEpochKind::Standard1958 as u32,
            agency_mjd: 0,
        },
        CdsEpoch::Agency { mjd } => SidereonCcsdsCdsEpoch {
            kind: SidereonCcsdsCdsEpochKind::Agency as u32,
            agency_mjd: mjd,
        },
        _ => SidereonCcsdsCdsEpoch::default(),
    }
}

fn cds_day_width_from_c(
    fn_name: &str,
    day_width: u32,
) -> Result<sidereon_core::astro::time::CdsDayWidth, SidereonStatus> {
    use sidereon_core::astro::time::CdsDayWidth;
    match day_width {
        v if v == SidereonCcsdsCdsDayWidth::Bits16 as u32 => Ok(CdsDayWidth::Bits16),
        v if v == SidereonCcsdsCdsDayWidth::Bits24 as u32 => Ok(CdsDayWidth::Bits24),
        other => {
            set_last_error(format!("{fn_name}: unknown CDS day_width {other}"));
            Err(SidereonStatus::InvalidArgument)
        }
    }
}

fn cds_day_width_to_c(day_width: sidereon_core::astro::time::CdsDayWidth) -> u32 {
    use sidereon_core::astro::time::CdsDayWidth;
    match day_width {
        CdsDayWidth::Bits16 => SidereonCcsdsCdsDayWidth::Bits16 as u32,
        CdsDayWidth::Bits24 => SidereonCcsdsCdsDayWidth::Bits24 as u32,
        _ => SidereonCcsdsCdsDayWidth::Bits16 as u32,
    }
}

fn cds_resolution_from_c(
    fn_name: &str,
    resolution: u32,
) -> Result<sidereon_core::astro::time::CdsSubmillisResolution, SidereonStatus> {
    use sidereon_core::astro::time::CdsSubmillisResolution;
    match resolution {
        v if v == SidereonCcsdsCdsSubmillisResolution::None as u32 => {
            Ok(CdsSubmillisResolution::None)
        }
        v if v == SidereonCcsdsCdsSubmillisResolution::Microseconds as u32 => {
            Ok(CdsSubmillisResolution::Microseconds)
        }
        v if v == SidereonCcsdsCdsSubmillisResolution::Picoseconds as u32 => {
            Ok(CdsSubmillisResolution::Picoseconds)
        }
        other => {
            set_last_error(format!(
                "{fn_name}: unknown CDS submillis_resolution {other}"
            ));
            Err(SidereonStatus::InvalidArgument)
        }
    }
}

fn cds_resolution_to_c(res: sidereon_core::astro::time::CdsSubmillisResolution) -> u32 {
    use sidereon_core::astro::time::CdsSubmillisResolution;
    match res {
        CdsSubmillisResolution::None => SidereonCcsdsCdsSubmillisResolution::None as u32,
        CdsSubmillisResolution::Microseconds => {
            SidereonCcsdsCdsSubmillisResolution::Microseconds as u32
        }
        CdsSubmillisResolution::Picoseconds => {
            SidereonCcsdsCdsSubmillisResolution::Picoseconds as u32
        }
        _ => SidereonCcsdsCdsSubmillisResolution::None as u32,
    }
}

fn cds_time_from_c(
    fn_name: &str,
    time: &SidereonCcsdsCdsTime,
) -> Result<sidereon_core::astro::time::CcsdsCdsTime, SidereonStatus> {
    use sidereon_core::astro::time::{CcsdsCdsTime, CdsSubmillis, CdsSubmillisResolution};
    let epoch = cds_epoch_from_c(fn_name, time.epoch)?;
    let day_width = cds_day_width_from_c(fn_name, time.day_width)?;
    let sub_millis = match cds_resolution_from_c(fn_name, time.submillis_resolution)? {
        CdsSubmillisResolution::None => CdsSubmillis::None,
        CdsSubmillisResolution::Microseconds => CdsSubmillis::Microseconds(time.microseconds),
        CdsSubmillisResolution::Picoseconds => CdsSubmillis::Picoseconds(time.picoseconds),
        _ => CdsSubmillis::None,
    };
    CcsdsCdsTime::new(epoch, day_width, time.days, time.millis_of_day, sub_millis)
        .map_err(|err| map_ccsds_time_error(fn_name, err))
}

fn cds_time_to_c(time: sidereon_core::astro::time::CcsdsCdsTime) -> SidereonCcsdsCdsTime {
    use sidereon_core::astro::time::CdsSubmillis;
    let (submillis_resolution, microseconds, picoseconds) = match time.sub_millis {
        CdsSubmillis::None => (SidereonCcsdsCdsSubmillisResolution::None as u32, 0, 0),
        CdsSubmillis::Microseconds(us) => (
            SidereonCcsdsCdsSubmillisResolution::Microseconds as u32,
            us,
            0,
        ),
        CdsSubmillis::Picoseconds(ps) => (
            SidereonCcsdsCdsSubmillisResolution::Picoseconds as u32,
            0,
            ps,
        ),
        _ => (SidereonCcsdsCdsSubmillisResolution::None as u32, 0, 0),
    };
    SidereonCcsdsCdsTime {
        epoch: cds_epoch_to_c(time.epoch),
        day_width: cds_day_width_to_c(time.day_width),
        days: time.days,
        millis_of_day: time.millis_of_day,
        submillis_resolution,
        microseconds,
        picoseconds,
    }
}

fn cuc_epoch_from_c(
    fn_name: &str,
    epoch: SidereonCcsdsCucEpoch,
) -> Result<sidereon_core::astro::time::CucEpoch, SidereonStatus> {
    use sidereon_core::astro::time::CucEpoch;
    match epoch.kind {
        v if v == SidereonCcsdsCucEpochKind::Standard1958Tai as u32 => {
            Ok(CucEpoch::Standard1958Tai)
        }
        v if v == SidereonCcsdsCucEpochKind::Agency as u32 => {
            let scale = time_scale_from_c_code(fn_name, "agency_scale", epoch.agency_scale)?;
            Ok(CucEpoch::Agency {
                scale,
                epoch_mjd: epoch.agency_epoch_mjd,
            })
        }
        other => {
            set_last_error(format!("{fn_name}: unknown CUC epoch kind {other}"));
            Err(SidereonStatus::InvalidArgument)
        }
    }
}

fn cuc_epoch_to_c(epoch: sidereon_core::astro::time::CucEpoch) -> SidereonCcsdsCucEpoch {
    use sidereon_core::astro::time::CucEpoch;
    match epoch {
        CucEpoch::Standard1958Tai => SidereonCcsdsCucEpoch {
            kind: SidereonCcsdsCucEpochKind::Standard1958Tai as u32,
            agency_scale: 0,
            agency_epoch_mjd: 0,
        },
        CucEpoch::Agency { scale, epoch_mjd } => SidereonCcsdsCucEpoch {
            kind: SidereonCcsdsCucEpochKind::Agency as u32,
            agency_scale: time_scale_to_c_code(scale),
            agency_epoch_mjd: epoch_mjd,
        },
        _ => SidereonCcsdsCucEpoch::default(),
    }
}

fn cuc_p_field_from_c(
    fn_name: &str,
    p_field: &SidereonCcsdsCucPField,
) -> Result<sidereon_core::astro::time::CcsdsCucPField, SidereonStatus> {
    let mut pf = sidereon_core::astro::time::CcsdsCucPField::new(
        p_field.agency_epoch,
        p_field.coarse_octets,
        p_field.fine_octets,
    )
    .map_err(|err| map_ccsds_time_error(fn_name, err))?;
    pf.agency_reserved_bits = p_field.agency_reserved_bits;
    Ok(pf)
}

fn cuc_p_field_to_c(pf: sidereon_core::astro::time::CcsdsCucPField) -> SidereonCcsdsCucPField {
    SidereonCcsdsCucPField {
        agency_epoch: pf.agency_epoch,
        coarse_octets: pf.coarse_octets,
        fine_octets: pf.fine_octets,
        agency_reserved_bits: pf.agency_reserved_bits,
    }
}

fn cuc_time_from_c(
    fn_name: &str,
    time: &SidereonCcsdsCucTime,
) -> Result<sidereon_core::astro::time::CcsdsCucTime, SidereonStatus> {
    let epoch = cuc_epoch_from_c(fn_name, time.epoch)?;
    let fine_fraction =
        (u128::from(time.fine_fraction_high) << 64) | u128::from(time.fine_fraction_low);
    sidereon_core::astro::time::CcsdsCucTime::new(
        epoch,
        time.coarse_octets,
        time.fine_octets,
        time.coarse_seconds,
        fine_fraction,
    )
    .map_err(|err| map_ccsds_time_error(fn_name, err))
}

fn cuc_time_to_c(time: sidereon_core::astro::time::CcsdsCucTime) -> SidereonCcsdsCucTime {
    SidereonCcsdsCucTime {
        epoch: cuc_epoch_to_c(time.epoch),
        coarse_octets: time.coarse_octets,
        fine_octets: time.fine_octets,
        coarse_seconds: time.coarse_seconds,
        fine_fraction_high: (time.fine_fraction >> 64) as u64,
        fine_fraction_low: time.fine_fraction as u64,
    }
}

/// Initialize default CCSDS CDS decode options (explicit P-field, Level 1 1958 epoch).
///
/// Safety: `out` must point to writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ccsds_cds_decode_options_v1_default(
    out: *mut SidereonCcsdsCdsDecodeOptionsV1,
) -> SidereonStatus {
    const OP: &str = "sidereon_ccsds_cds_decode_options_v1_default";
    clear_outputs!([out], []);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        *out = SidereonCcsdsCdsDecodeOptionsV1 {
            abi_version: SIDEREON_CCSDS_CDS_DECODE_OPTIONS_V1_ABI,
            has_implicit_p_field: false,
            implicit_p_field: 0,
            has_agency_epoch_mjd: false,
            agency_epoch_mjd: 0,
        };
        SidereonStatus::Ok
    })
}

/// Decode a 1-octet CCSDS CDS P-field byte. Delegates to
/// `CcsdsCdsPField::from_byte`.
///
/// Safety: `out` must point to writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ccsds_cds_p_field_from_byte(
    byte: u8,
    out: *mut SidereonCcsdsCdsPField,
) -> SidereonStatus {
    const OP: &str = "sidereon_ccsds_cds_p_field_from_byte";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        *out = SidereonCcsdsCdsPField::default();
        match sidereon_core::astro::time::CcsdsCdsPField::from_byte(byte) {
            Ok(pf) => {
                *out = SidereonCcsdsCdsPField {
                    agency_epoch: pf.agency_epoch,
                    day_width: cds_day_width_to_c(pf.day_width),
                    submillis_resolution: cds_resolution_to_c(pf.submillis_resolution),
                };
                SidereonStatus::Ok
            }
            Err(err) => map_ccsds_time_error(OP, err),
        }
    })
}

/// Encode a CCSDS CDS P-field descriptor to its wire octet. Delegates to
/// `CcsdsCdsPField::to_byte`.
///
/// Safety: `p_field` must point to a `SidereonCcsdsCdsPField`; `out_byte` must
/// point to writable `uint8_t` storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ccsds_cds_p_field_to_byte(
    p_field: *const SidereonCcsdsCdsPField,
    out_byte: *mut u8,
) -> SidereonStatus {
    const OP: &str = "sidereon_ccsds_cds_p_field_to_byte";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_byte = c_try!(require_out(out_byte, OP, "out_byte"));
        *out_byte = 0;
        let pf = c_try!(require_ref(p_field, OP, "p_field"));
        let day_width = c_try!(cds_day_width_from_c(OP, pf.day_width));
        let resolution = c_try!(cds_resolution_from_c(OP, pf.submillis_resolution));
        *out_byte =
            sidereon_core::astro::time::CcsdsCdsPField::new(pf.agency_epoch, day_width, resolution)
                .to_byte();
        SidereonStatus::Ok
    })
}

/// Decode a CCSDS 301.0-B-4 Day Segmented (CDS) binary time code. `options`
/// may be NULL for an explicit P-field with the standard 1958 epoch. Delegates
/// to `sidereon_core::astro::time::decode_ccsds_cds`.
///
/// Safety: `bytes` must point to `len` readable bytes (or be NULL when `len` is
/// 0); `out` must point to writable `SidereonCcsdsCdsTime` storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ccsds_cds_decode(
    bytes: *const u8,
    len: usize,
    options: *const SidereonCcsdsCdsDecodeOptionsV1,
    out: *mut SidereonCcsdsCdsTime,
) -> SidereonStatus {
    const OP: &str = "sidereon_ccsds_cds_decode";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        *out = SidereonCcsdsCdsTime::default();
        let data = c_try!(require_slice(bytes, len, OP, "bytes"));
        let (implicit_p_field, agency_epoch_mjd) = match options.as_ref() {
            Some(opts) => {
                if opts.abi_version != SIDEREON_CCSDS_CDS_DECODE_OPTIONS_V1_ABI {
                    set_last_error(format!(
                        "{OP}: unsupported SidereonCcsdsCdsDecodeOptionsV1 abi_version {}",
                        opts.abi_version
                    ));
                    return SidereonStatus::InvalidArgument;
                }
                (
                    opts.has_implicit_p_field.then_some(opts.implicit_p_field),
                    opts.has_agency_epoch_mjd.then_some(opts.agency_epoch_mjd),
                )
            }
            None => (None, None),
        };
        match sidereon_core::astro::time::decode_ccsds_cds(data, implicit_p_field, agency_epoch_mjd)
        {
            Ok(cds) => {
                *out = cds_time_to_c(cds);
                SidereonStatus::Ok
            }
            Err(err) => map_ccsds_time_error(OP, err),
        }
    })
}

/// Encode a CCSDS 301.0-B-4 Day Segmented (CDS) timestamp to big-endian wire
/// bytes. Uses the variable-length output contract. Delegates to
/// `sidereon_core::astro::time::encode_ccsds_cds`.
///
/// Safety: `time` must point to a `SidereonCcsdsCdsTime`; `out` must point to
/// `out_len` writable bytes or be NULL when `out_len` is 0; `out_written` and
/// `out_required` must point to `size_t` values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ccsds_cds_encode(
    time: *const SidereonCcsdsCdsTime,
    include_p_field: bool,
    out: *mut u8,
    out_len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_ccsds_cds_encode";
    clear_outputs!([out_written, out_required; out => out_len], [time]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let time = c_try!(require_ref(time, OP, "time"));
        let core_time = c_try!(cds_time_from_c(OP, time));
        let encoded = match sidereon_core::astro::time::encode_ccsds_cds(core_time, include_p_field)
        {
            Ok(bytes) => bytes,
            Err(err) => return map_ccsds_time_error(OP, err),
        };
        c_try!(copy_prefix_to_c(
            OP,
            "out",
            &encoded,
            out,
            out_len,
            out_written,
            out_required,
        ));
        SidereonStatus::Ok
    })
}

/// Convert a CCSDS CDS timestamp into a UTC `SidereonClockEpoch`. Delegates to
/// `Instant::from_ccsds_cds`.
///
/// Safety: `cds` must point to a `SidereonCcsdsCdsTime`; `out` must point to
/// writable `SidereonClockEpoch` storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_instant_from_ccsds_cds(
    cds: *const SidereonCcsdsCdsTime,
    out: *mut SidereonClockEpoch,
) -> SidereonStatus {
    const OP: &str = "sidereon_instant_from_ccsds_cds";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        *out = crate::rinex_clock::absent_clock_epoch();
        let cds = c_try!(require_ref(cds, OP, "cds"));
        let core_cds = c_try!(cds_time_from_c(OP, cds));
        match Instant::from_ccsds_cds(core_cds) {
            Ok(instant) => {
                *out = crate::rinex_clock::instant_to_clock_epoch(&instant);
                SidereonStatus::Ok
            }
            Err(err) => map_ccsds_time_error(OP, err),
        }
    })
}

/// Convert a UTC `SidereonClockEpoch` into a `SidereonCcsdsCdsTime`. Delegates
/// to `Instant::to_ccsds_cds`.
///
/// Safety: `instant` must point to a `SidereonClockEpoch`; `out` must point to
/// writable `SidereonCcsdsCdsTime` storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_instant_to_ccsds_cds(
    instant: *const SidereonClockEpoch,
    epoch: SidereonCcsdsCdsEpoch,
    day_width: u32,
    resolution: u32,
    out: *mut SidereonCcsdsCdsTime,
) -> SidereonStatus {
    const OP: &str = "sidereon_instant_to_ccsds_cds";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        *out = SidereonCcsdsCdsTime::default();
        let instant = c_try!(require_ref(instant, OP, "instant"));
        let core_instant = c_try!(crate::rinex_clock::clock_epoch_from_c(
            OP, "instant", instant
        ));
        let core_epoch = c_try!(cds_epoch_from_c(OP, epoch));
        let core_day_width = c_try!(cds_day_width_from_c(OP, day_width));
        let core_resolution = c_try!(cds_resolution_from_c(OP, resolution));
        match core_instant.to_ccsds_cds(core_epoch, core_day_width, core_resolution) {
            Ok(cds) => {
                *out = cds_time_to_c(cds);
                SidereonStatus::Ok
            }
            Err(err) => map_ccsds_time_error(OP, err),
        }
    })
}

/// Initialize default CCSDS CUC decode options (explicit P-field, Level 1 1958 TAI epoch).
///
/// Safety: `out` must point to writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ccsds_cuc_decode_options_v1_default(
    out: *mut SidereonCcsdsCucDecodeOptionsV1,
) -> SidereonStatus {
    const OP: &str = "sidereon_ccsds_cuc_decode_options_v1_default";
    clear_outputs!([out], []);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        *out = SidereonCcsdsCucDecodeOptionsV1 {
            abi_version: SIDEREON_CCSDS_CUC_DECODE_OPTIONS_V1_ABI,
            has_implicit_p_field: false,
            implicit_p_field: SidereonCcsdsCucPField::default(),
            has_agency_epoch: false,
            agency_scale: 0,
            agency_epoch_mjd: 0,
        };
        SidereonStatus::Ok
    })
}

/// Decode a 1- or 2-octet CCSDS CUC P-field from the start of `bytes`, writing
/// the decoded descriptor and consumed P-field length (`1` or `2`). Delegates
/// to `CcsdsCucPField::from_bytes`.
///
/// Safety: `bytes` must point to `len` readable bytes (or be NULL when `len` is
/// 0); `out` and optional `out_p_field_len` must point to disjoint writable
/// storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ccsds_cuc_p_field_from_bytes(
    bytes: *const u8,
    len: usize,
    out: *mut SidereonCcsdsCucPField,
    out_p_field_len: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_ccsds_cuc_p_field_from_bytes";
    clear_outputs!([out, out_p_field_len], [bytes]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        if !out.is_null() && !out_p_field_len.is_null() {
            let out_range = c_try!(checked_output_range(OP, out, 1, "out"));
            let len_range = c_try!(checked_output_range(
                OP,
                out_p_field_len,
                1,
                "out_p_field_len"
            ));
            c_try!(reject_overlapping_outputs(
                OP,
                out_range,
                len_range,
                "out",
                "out_p_field_len"
            ));
        }
        let out = c_try!(require_out(out, OP, "out"));
        *out = SidereonCcsdsCucPField::default();
        if !out_p_field_len.is_null() {
            *out_p_field_len = 0;
        }
        let data = c_try!(require_slice(bytes, len, OP, "bytes"));
        match sidereon_core::astro::time::CcsdsCucPField::from_bytes(data) {
            Ok((pf, p_len)) => {
                *out = cuc_p_field_to_c(pf);
                if !out_p_field_len.is_null() {
                    *out_p_field_len = p_len;
                }
                SidereonStatus::Ok
            }
            Err(err) => map_ccsds_time_error(OP, err),
        }
    })
}

/// Encode a CCSDS CUC P-field descriptor to 1 or 2 wire octets. Uses the
/// variable-length output contract. Delegates to `CcsdsCucPField::to_bytes`.
///
/// Safety: `p_field` must point to a `SidereonCcsdsCucPField`; `out` must point
/// to `out_len` writable bytes or be NULL when `out_len` is 0; `out_written`
/// and `out_required` must point to `size_t` values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ccsds_cuc_p_field_to_bytes(
    p_field: *const SidereonCcsdsCucPField,
    out: *mut u8,
    out_len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_ccsds_cuc_p_field_to_bytes";
    clear_outputs!([out_written, out_required; out => out_len], [p_field]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let p_field = c_try!(require_ref(p_field, OP, "p_field"));
        let core_pf = c_try!(cuc_p_field_from_c(OP, p_field));
        let encoded = match core_pf.to_bytes() {
            Ok(bytes) => bytes,
            Err(err) => return map_ccsds_time_error(OP, err),
        };
        c_try!(copy_prefix_to_c(
            OP,
            "out",
            &encoded,
            out,
            out_len,
            out_written,
            out_required,
        ));
        SidereonStatus::Ok
    })
}

/// Decode a CCSDS 301.0-B-4 Unsegmented (CUC) binary time code. `options` may
/// be NULL for an explicit P-field with the standard 1958 TAI epoch. Delegates
/// to `sidereon_core::astro::time::decode_ccsds_cuc`.
///
/// Safety: `bytes` must point to `len` readable bytes (or be NULL when `len` is
/// 0); `out` must point to writable `SidereonCcsdsCucTime` storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ccsds_cuc_decode(
    bytes: *const u8,
    len: usize,
    options: *const SidereonCcsdsCucDecodeOptionsV1,
    out: *mut SidereonCcsdsCucTime,
) -> SidereonStatus {
    const OP: &str = "sidereon_ccsds_cuc_decode";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        *out = SidereonCcsdsCucTime::default();
        let data = c_try!(require_slice(bytes, len, OP, "bytes"));
        let (implicit_p_field, agency_epoch) = match options.as_ref() {
            Some(opts) => {
                if opts.abi_version != SIDEREON_CCSDS_CUC_DECODE_OPTIONS_V1_ABI {
                    set_last_error(format!(
                        "{OP}: unsupported SidereonCcsdsCucDecodeOptionsV1 abi_version {}",
                        opts.abi_version
                    ));
                    return SidereonStatus::InvalidArgument;
                }
                let pf = if opts.has_implicit_p_field {
                    Some(c_try!(cuc_p_field_from_c(OP, &opts.implicit_p_field)))
                } else {
                    None
                };
                let agency = if opts.has_agency_epoch {
                    let scale = c_try!(time_scale_from_c_code(
                        OP,
                        "agency_scale",
                        opts.agency_scale
                    ));
                    Some((scale, opts.agency_epoch_mjd))
                } else {
                    None
                };
                (pf, agency)
            }
            None => (None, None),
        };
        match sidereon_core::astro::time::decode_ccsds_cuc(data, implicit_p_field, agency_epoch) {
            Ok(cuc) => {
                *out = cuc_time_to_c(cuc);
                SidereonStatus::Ok
            }
            Err(err) => map_ccsds_time_error(OP, err),
        }
    })
}

/// Encode a CCSDS 301.0-B-4 Unsegmented (CUC) timestamp to big-endian wire
/// bytes. Uses the variable-length output contract. Delegates to
/// `sidereon_core::astro::time::encode_ccsds_cuc`.
///
/// Safety: `time` must point to a `SidereonCcsdsCucTime`; `out` must point to
/// `out_len` writable bytes or be NULL when `out_len` is 0; `out_written` and
/// `out_required` must point to `size_t` values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ccsds_cuc_encode(
    time: *const SidereonCcsdsCucTime,
    include_p_field: bool,
    out: *mut u8,
    out_len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_ccsds_cuc_encode";
    clear_outputs!([out_written, out_required; out => out_len], [time]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let time = c_try!(require_ref(time, OP, "time"));
        let core_time = c_try!(cuc_time_from_c(OP, time));
        let encoded = match sidereon_core::astro::time::encode_ccsds_cuc(core_time, include_p_field)
        {
            Ok(bytes) => bytes,
            Err(err) => return map_ccsds_time_error(OP, err),
        };
        c_try!(copy_prefix_to_c(
            OP,
            "out",
            &encoded,
            out,
            out_len,
            out_written,
            out_required,
        ));
        SidereonStatus::Ok
    })
}

/// Convert a CCSDS CUC timestamp into a continuous-scale `SidereonClockEpoch`.
/// Delegates to `Instant::from_ccsds_cuc`.
///
/// Safety: `cuc` must point to a `SidereonCcsdsCucTime`; `out` must point to
/// writable `SidereonClockEpoch` storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_instant_from_ccsds_cuc(
    cuc: *const SidereonCcsdsCucTime,
    out: *mut SidereonClockEpoch,
) -> SidereonStatus {
    const OP: &str = "sidereon_instant_from_ccsds_cuc";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        *out = crate::rinex_clock::absent_clock_epoch();
        let cuc = c_try!(require_ref(cuc, OP, "cuc"));
        let core_cuc = c_try!(cuc_time_from_c(OP, cuc));
        match Instant::from_ccsds_cuc(core_cuc) {
            Ok(instant) => {
                *out = crate::rinex_clock::instant_to_clock_epoch(&instant);
                SidereonStatus::Ok
            }
            Err(err) => map_ccsds_time_error(OP, err),
        }
    })
}

/// Convert a continuous-scale `SidereonClockEpoch` into a
/// `SidereonCcsdsCucTime`. Refuses UTC and GLONASST scales with
/// `SIDEREON_ENGINE_ERROR_FAMILY_CCSDS_TIME`. Delegates to
/// `Instant::to_ccsds_cuc`.
///
/// Safety: `instant` must point to a `SidereonClockEpoch`; `out` must point to
/// writable `SidereonCcsdsCucTime` storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_instant_to_ccsds_cuc(
    instant: *const SidereonClockEpoch,
    epoch: SidereonCcsdsCucEpoch,
    coarse_octets: u8,
    fine_octets: u8,
    out: *mut SidereonCcsdsCucTime,
) -> SidereonStatus {
    const OP: &str = "sidereon_instant_to_ccsds_cuc";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        *out = SidereonCcsdsCucTime::default();
        let instant = c_try!(require_ref(instant, OP, "instant"));
        let core_instant = c_try!(crate::rinex_clock::clock_epoch_from_c(
            OP, "instant", instant
        ));
        let core_epoch = c_try!(cuc_epoch_from_c(OP, epoch));
        match core_instant.to_ccsds_cuc(core_epoch, coarse_octets, fine_octets) {
            Ok(cuc) => {
                *out = cuc_time_to_c(cuc);
                SidereonStatus::Ok
            }
            Err(err) => map_ccsds_time_error(OP, err),
        }
    })
}

// Shared body for the time-scales-only frame matrix entry points. cbindgen does
// not expand macros, so each public function below is written out explicitly and
// delegates here.

// --- Civil instant construction (sidereon_core::astro::time::Instant) ---------

/// Build a UTC Instant from civil-calendar fields and report its split Julian
/// date and continuous J2000 seconds. No leap second is applied. Delegates to
/// sidereon_core::astro::time::Instant::from_utc_civil.
///
/// Safety: each non-null out pointer points to a double.
#[no_mangle]
pub unsafe extern "C" fn sidereon_instant_from_utc_civil(
    year: i32,
    month: i32,
    day: i32,
    hour: i32,
    minute: i32,
    second: f64,
    out_jd_whole: *mut f64,
    out_jd_fraction: *mut f64,
    out_j2000_seconds: *mut f64,
) -> SidereonStatus {
    clear_outputs!([out_jd_whole, out_jd_fraction, out_j2000_seconds], []);
    ffi_boundary(
        "sidereon_instant_from_utc_civil",
        SidereonStatus::Panic,
        || {
            let instant = match Instant::from_utc_civil(year, month, day, hour, minute, second) {
                Ok(instant) => instant,
                Err(err) => return extra_invalid_arg("sidereon_instant_from_utc_civil", err),
            };
            let jd = match instant.julian_date() {
                Some(jd) => jd,
                None => {
                    set_last_error(
                        "sidereon_instant_from_utc_civil: instant is not a Julian-date representation"
                            .to_string(),
                    );
                    return SidereonStatus::Solve;
                }
            };
            if !out_jd_whole.is_null() {
                out_jd_whole.write(jd.jd_whole);
            }
            if !out_jd_fraction.is_null() {
                out_jd_fraction.write(jd.fraction);
            }
            if !out_j2000_seconds.is_null() {
                out_j2000_seconds.write(instant_to_j2000_seconds(&instant).unwrap_or(f64::NAN));
            }
            SidereonStatus::Ok
        },
    )
}

// --- Leap-second accessors --------------------------------------------------

/// GPS - UTC (the GNSS leap-second offset a GPS receiver applies, IS-GPS-200) at
/// a UTC Julian date, written to *out. 18 s from 2017-01-01. Delegates to the
/// core `gps_utc_offset_s`. This is NOT TAI - UTC (use
/// sidereon_tai_utc_offset_s); the two differ by a constant 19 s.
///
/// Safety: out must point to a double.
#[no_mangle]
pub unsafe extern "C" fn sidereon_gps_utc_offset_s(jd_utc: f64, out: *mut f64) -> SidereonStatus {
    clear_outputs!([out], []);
    ffi_boundary("sidereon_gps_utc_offset_s", SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, "sidereon_gps_utc_offset_s", "out"));
        *out = core_gps_utc_offset_s(jd_utc);
        SidereonStatus::Ok
    })
}

/// TAI - UTC (the IERS / Bulletin C leap-second count) at a UTC Julian date,
/// written to *out. 37 s from 2017-01-01. Delegates to the core
/// `tai_utc_offset_s`. For the GNSS "GPS - UTC" quantity use
/// sidereon_gps_utc_offset_s instead.
///
/// Safety: out must point to a double.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tai_utc_offset_s(jd_utc: f64, out: *mut f64) -> SidereonStatus {
    clear_outputs!([out], []);
    ffi_boundary("sidereon_tai_utc_offset_s", SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, "sidereon_tai_utc_offset_s", "out"));
        *out = core_tai_utc_offset_s(jd_utc);
        SidereonStatus::Ok
    })
}

fn time_offset_error_to_status(fn_name: &str, err: TimeOffsetError) -> SidereonStatus {
    let legacy_message = format!("{fn_name}: {err}");
    crate::engine_error::time_offset_error(fn_name, err, legacy_message)
}

pub(crate) fn gnss_week_tow_to_c(value: GnssWeekTow) -> SidereonGnssWeekTow {
    SidereonGnssWeekTow {
        system: time_scale_to_c_code(value.system),
        week: value.week,
        tow_s: value.tow_s,
    }
}

#[cfg(test)]
#[allow(clippy::items_after_test_module)]
mod tests {
    use super::*;

    #[test]
    fn calendar_routes_preserve_fractional_and_product_date_semantics() {
        use sidereon_core::astro::time::civil;
        use sidereon_core::data::{self as core_data, ProductDate};
        // Every expected value is sidereon-core's own result for the same
        // fields.
        let mut second_of_day = 0.0;
        assert_eq!(
            unsafe { sidereon_second_of_day(1, 2, 3.5, &mut second_of_day) },
            SidereonStatus::Ok
        );
        assert_eq!(
            second_of_day.to_bits(),
            civil::second_of_day(1, 2, 3.5).to_bits()
        );

        let mut day_of_year = 0.0;
        assert_eq!(
            unsafe { sidereon_day_of_year(2024, 1, 1, 0, 0, 0.0, &mut day_of_year) },
            SidereonStatus::Ok
        );
        assert_eq!(
            day_of_year.to_bits(),
            civil::day_of_year(2024, 1, 1, 0, 0, 0.0).to_bits()
        );
        assert_eq!(
            unsafe { sidereon_day_of_year(2024, 2, 29, 12, 0, 0.25, &mut day_of_year) },
            SidereonStatus::Ok
        );
        assert_eq!(
            day_of_year.to_bits(),
            civil::day_of_year(2024, 2, 29, 12, 0, 0.25).to_bits()
        );

        let mut product_day = 0;
        assert_eq!(
            unsafe { sidereon_data_day_of_year(2020, 3, 1, &mut product_day) },
            SidereonStatus::Ok
        );
        assert_eq!(
            product_day,
            core_data::day_of_year(ProductDate::new(2020, 3, 1).expect("core date"))
        );

        // sidereon-core refuses 2023-02-29 as a product date.
        assert!(ProductDate::new(2023, 2, 29).is_err());

        assert_eq!(
            unsafe { sidereon_day_of_year(2023, 2, 29, 0, 0, 0.0, &mut day_of_year) },
            SidereonStatus::InvalidArgument
        );
        assert_eq!(
            unsafe { sidereon_data_day_of_year(2023, 2, 29, &mut product_day) },
            SidereonStatus::InvalidArgument
        );
    }

    #[test]
    fn rtklib_epoch_preserves_rounded_unit_fraction_across_ffi() {
        let mut base = SidereonRtklibEpoch::default();
        assert_eq!(
            unsafe { sidereon_rtklib_epoch_new(100, 0.0, &mut base) },
            SidereonStatus::Ok
        );
        let mut near = SidereonRtklibEpoch::default();
        assert_eq!(
            unsafe { sidereon_rtklib_epoch_checked_add_seconds(base, -1.0e-30, &mut near) },
            SidereonStatus::Ok
        );
        assert_eq!(near.whole_j2000_s, 99);
        assert_eq!(near.fraction_s, 1.0);
        let recovered =
            rtklib_epoch_from_c("test", "epoch", near).expect("rounded unit fraction accepted");
        assert_eq!(recovered.parts(), (99, 1.0));
        assert_eq!(
            rtklib_epoch_from_c(
                "test",
                "epoch",
                SidereonRtklibEpoch {
                    whole_j2000_s: i64::MAX,
                    fraction_s: 1.0,
                },
            ),
            Err(SidereonStatus::InvalidArgument)
        );
    }

    #[test]
    fn timescales_from_utc_rejects_extreme_years() {
        let mut ts = std::mem::MaybeUninit::<SidereonTimeScales>::uninit();
        for year in [i32::MIN, -1, 10_000, i32::MAX] {
            let status =
                unsafe { sidereon_timescales_from_utc(year, 1, 1, 0, 0, 0.0, ts.as_mut_ptr()) };
            assert_eq!(status, SidereonStatus::InvalidArgument);
        }
    }
}

impl SidereonTimeScales {
    /// The value of an output before the call succeeds.
    pub(crate) fn zeroed() -> Self {
        Self {
            jd_whole: 0.0,
            ut1_fraction: 0.0,
            tt_fraction: 0.0,
            tdb_fraction: 0.0,
            jd_ut1: 0.0,
            jd_tt: 0.0,
            jd_tdb: 0.0,
            ut1_degraded: SidereonUt1Degradation::None as u32,
        }
    }

    pub(crate) fn from_core(ts: &CoreTimeScales) -> Self {
        Self {
            jd_whole: ts.jd_whole,
            ut1_fraction: ts.ut1_fraction,
            tt_fraction: ts.tt_fraction,
            tdb_fraction: ts.tdb_fraction,
            jd_ut1: ts.jd_ut1,
            jd_tt: ts.jd_tt,
            jd_tdb: ts.jd_tdb,
            ut1_degraded: SidereonUt1Degradation::from_core(ts.ut1_degraded) as u32,
        }
    }

    /// The engine time scales, refusing a `ut1_degraded` value that names no
    /// SidereonUt1Degradation.
    pub(crate) fn to_core(self, fn_name: &str) -> Result<CoreTimeScales, SidereonStatus> {
        let ut1_degraded = match self.ut1_degraded {
            x if x == SidereonUt1Degradation::None as u32 => SidereonUt1Degradation::None,
            x if x == SidereonUt1Degradation::BeforeCoverage as u32 => {
                SidereonUt1Degradation::BeforeCoverage
            }
            x if x == SidereonUt1Degradation::AfterCoverage as u32 => {
                SidereonUt1Degradation::AfterCoverage
            }
            other => {
                set_last_error(format!("{fn_name}: unknown ts.ut1_degraded {other}"));
                return Err(SidereonStatus::InvalidArgument);
            }
        };
        Ok(CoreTimeScales {
            jd_whole: self.jd_whole,
            ut1_fraction: self.ut1_fraction,
            tt_fraction: self.tt_fraction,
            tdb_fraction: self.tdb_fraction,
            jd_ut1: self.jd_ut1,
            jd_tt: self.jd_tt,
            jd_tdb: self.jd_tdb,
            ut1_degraded: ut1_degraded.to_core(),
        })
    }
}

/// Create an exact epoch from whole J2000 seconds and attoseconds.
///
/// Safety: `out_epoch` must point to one writable handle pointer.
#[no_mangle]
pub unsafe extern "C" fn sidereon_exact_epoch_new(
    seconds: i64,
    attoseconds: u64,
    out_epoch: *mut *mut SidereonExactEpoch,
) -> SidereonStatus {
    ffi_boundary("sidereon_exact_epoch_new", SidereonStatus::Panic, || {
        let out_epoch = c_try!(require_out(
            out_epoch,
            "sidereon_exact_epoch_new",
            "out_epoch"
        ));
        *out_epoch = ptr::null_mut();
        let Some(inner) = sidereon_core::astro::time::ExactEpoch::new(seconds, attoseconds) else {
            set_last_error("sidereon_exact_epoch_new: attoseconds out of range".to_owned());
            return SidereonStatus::InvalidArgument;
        };
        write_boxed_handle(out_epoch, SidereonExactEpoch { inner });
        SidereonStatus::Ok
    })
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_exact_epoch_j2000(
    out_epoch: *mut *mut SidereonExactEpoch,
) -> SidereonStatus {
    clear_outputs!([out_epoch], []);
    ffi_boundary("sidereon_exact_epoch_j2000", SidereonStatus::Panic, || {
        let out_epoch = c_try!(require_out(
            out_epoch,
            "sidereon_exact_epoch_j2000",
            "out_epoch"
        ));
        *out_epoch = ptr::null_mut();
        write_boxed_handle(
            out_epoch,
            SidereonExactEpoch {
                inner: sidereon_core::astro::time::ExactEpoch::J2000,
            },
        );
        SidereonStatus::Ok
    })
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_exact_epoch_attoseconds_per_second(
    out_attoseconds: *mut u64,
) -> SidereonStatus {
    clear_outputs!([out_attoseconds], []);
    ffi_boundary(
        "sidereon_exact_epoch_attoseconds_per_second",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out_attoseconds,
                "sidereon_exact_epoch_attoseconds_per_second",
                "out_attoseconds"
            ));
            *out = sidereon_core::astro::time::ExactEpoch::ATTOSECONDS_PER_SECOND;
            SidereonStatus::Ok
        },
    )
}

/// Parse a shortest-decimal J2000 second value as an exact epoch.
///
/// Safety: `out_epoch` must point to one writable handle pointer.
#[no_mangle]
pub unsafe extern "C" fn sidereon_exact_epoch_from_j2000_seconds(
    seconds: f64,
    out_epoch: *mut *mut SidereonExactEpoch,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_exact_epoch_from_j2000_seconds",
        SidereonStatus::Panic,
        || {
            let out_epoch = c_try!(require_out(
                out_epoch,
                "sidereon_exact_epoch_from_j2000_seconds",
                "out_epoch"
            ));
            *out_epoch = ptr::null_mut();
            let Some(inner) = sidereon_core::astro::time::ExactEpoch::from_j2000_seconds(seconds)
            else {
                set_last_error(
                    "sidereon_exact_epoch_from_j2000_seconds: invalid or unrepresentable epoch"
                        .to_owned(),
                );
                return SidereonStatus::InvalidArgument;
            };
            write_boxed_handle(out_epoch, SidereonExactEpoch { inner });
            SidereonStatus::Ok
        },
    )
}

/// Build an exact epoch from a civil date and the shortest-decimal second label.
///
/// Safety: `out_epoch` must point to one writable handle pointer.
#[no_mangle]
pub unsafe extern "C" fn sidereon_exact_epoch_from_civil(
    year: i32,
    month: i32,
    day: i32,
    hour: i32,
    minute: i32,
    second: f64,
    out_epoch: *mut *mut SidereonExactEpoch,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_exact_epoch_from_civil",
        SidereonStatus::Panic,
        || {
            let out_epoch = c_try!(require_out(
                out_epoch,
                "sidereon_exact_epoch_from_civil",
                "out_epoch"
            ));
            *out_epoch = ptr::null_mut();
            let Some(inner) = sidereon_core::astro::time::ExactEpoch::from_civil(
                year, month, day, hour, minute, second,
            ) else {
                set_last_error(
                    "sidereon_exact_epoch_from_civil: invalid or unrepresentable epoch".to_owned(),
                );
                return SidereonStatus::InvalidArgument;
            };
            write_boxed_handle(out_epoch, SidereonExactEpoch { inner });
            SidereonStatus::Ok
        },
    )
}

/// Create a query at an exact civil epoch without adding a binary offset.
///
/// Safety: `epoch` must be live; `out_query` must point to one writable handle pointer.
#[no_mangle]
pub unsafe extern "C" fn sidereon_exact_epoch_query(
    epoch: *const SidereonExactEpoch,
    out_query: *mut *mut SidereonExactEpochQuery,
) -> SidereonStatus {
    ffi_boundary("sidereon_exact_epoch_query", SidereonStatus::Panic, || {
        let out_query = c_try!(require_out(
            out_query,
            "sidereon_exact_epoch_query",
            "out_query"
        ));
        *out_query = ptr::null_mut();
        let epoch = c_try!(require_ref(epoch, "sidereon_exact_epoch_query", "epoch"));
        write_boxed_handle(
            out_query,
            SidereonExactEpochQuery {
                inner: epoch.inner.query(),
            },
        );
        SidereonStatus::Ok
    })
}

#[no_mangle]
/// Create an owned exact epoch from a query's exact origin and offset.
/// Release the result with sidereon_exact_epoch_free.
///
/// Safety: query must be a live handle and out_epoch must point to writable
/// handle-pointer storage.
pub unsafe extern "C" fn sidereon_exact_epoch_query_epoch(
    query: *const SidereonExactEpochQuery,
    out_epoch: *mut *mut SidereonExactEpoch,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_exact_epoch_query_epoch",
        SidereonStatus::Panic,
        || {
            let out_epoch = c_try!(require_out(
                out_epoch,
                "sidereon_exact_epoch_query_epoch",
                "out_epoch"
            ));
            *out_epoch = ptr::null_mut();
            let query = c_try!(require_ref(
                query,
                "sidereon_exact_epoch_query_epoch",
                "query"
            ));
            write_boxed_handle(
                out_epoch,
                SidereonExactEpoch {
                    inner: query.inner.epoch(),
                },
            );
            SidereonStatus::Ok
        },
    )
}

/// Interpret a finite `f64` as its exact binary J2000-second value.
///
/// Safety: `out_query` must point to one writable handle pointer.
#[no_mangle]
pub unsafe extern "C" fn sidereon_exact_epoch_query_from_binary_j2000_seconds(
    seconds: f64,
    out_query: *mut *mut SidereonExactEpochQuery,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_exact_epoch_query_from_binary_j2000_seconds",
        SidereonStatus::Panic,
        || {
            let out_query = c_try!(require_out(
                out_query,
                "sidereon_exact_epoch_query_from_binary_j2000_seconds",
                "out_query"
            ));
            *out_query = ptr::null_mut();
            let Some(inner) =
                sidereon_core::astro::time::ExactEpoch::from_binary_j2000_seconds(seconds)
            else {
                set_last_error(
                    "sidereon_exact_epoch_query_from_binary_j2000_seconds: non-finite seconds"
                        .to_owned(),
                );
                return SidereonStatus::InvalidArgument;
            };
            write_boxed_handle(out_query, SidereonExactEpochQuery { inner });
            SidereonStatus::Ok
        },
    )
}

/// Add a shortest-decimal second offset while retaining the exact epoch result.
///
/// Safety: `epoch` must be live; `out_epoch` must point to one writable handle pointer.
#[no_mangle]
pub unsafe extern "C" fn sidereon_exact_epoch_checked_add_seconds(
    epoch: *const SidereonExactEpoch,
    seconds: f64,
    out_epoch: *mut *mut SidereonExactEpoch,
) -> SidereonStatus {
    exact_epoch_decimal_offset(
        "sidereon_exact_epoch_checked_add_seconds",
        epoch,
        seconds,
        out_epoch,
        true,
    )
}

/// Subtract a shortest-decimal second offset while retaining the exact epoch result.
///
/// Safety: `epoch` must be live; `out_epoch` must point to one writable handle pointer.
#[no_mangle]
pub unsafe extern "C" fn sidereon_exact_epoch_checked_sub_seconds(
    epoch: *const SidereonExactEpoch,
    seconds: f64,
    out_epoch: *mut *mut SidereonExactEpoch,
) -> SidereonStatus {
    exact_epoch_decimal_offset(
        "sidereon_exact_epoch_checked_sub_seconds",
        epoch,
        seconds,
        out_epoch,
        false,
    )
}

unsafe fn exact_epoch_decimal_offset(
    fn_name: &str,
    epoch: *const SidereonExactEpoch,
    seconds: f64,
    out_epoch: *mut *mut SidereonExactEpoch,
    add: bool,
) -> SidereonStatus {
    ffi_boundary(fn_name, SidereonStatus::Panic, || {
        let out_epoch = c_try!(require_out(out_epoch, fn_name, "out_epoch"));
        *out_epoch = ptr::null_mut();
        let epoch = c_try!(require_ref(epoch, fn_name, "epoch"));
        let inner = if add {
            epoch.inner.checked_add_seconds(seconds)
        } else {
            epoch.inner.checked_sub_seconds(seconds)
        };
        let Some(inner) = inner else {
            set_last_error(format!("{fn_name}: offset is invalid or unrepresentable"));
            return SidereonStatus::InvalidArgument;
        };
        write_boxed_handle(out_epoch, SidereonExactEpoch { inner });
        SidereonStatus::Ok
    })
}

/// Add an exact binary `f64` offset to a query.
///
/// Safety: `query` must be live; `out_query` must point to one writable handle pointer.
#[no_mangle]
pub unsafe extern "C" fn sidereon_exact_epoch_query_checked_add_binary_seconds(
    query: *const SidereonExactEpochQuery,
    seconds: f64,
    out_query: *mut *mut SidereonExactEpochQuery,
) -> SidereonStatus {
    exact_epoch_query_binary_offset(
        "sidereon_exact_epoch_query_checked_add_binary_seconds",
        query,
        seconds,
        out_query,
        true,
    )
}

/// Subtract an exact binary `f64` offset from a query.
///
/// Safety: `query` must be live; `out_query` must point to one writable handle pointer.
#[no_mangle]
pub unsafe extern "C" fn sidereon_exact_epoch_query_checked_sub_binary_seconds(
    query: *const SidereonExactEpochQuery,
    seconds: f64,
    out_query: *mut *mut SidereonExactEpochQuery,
) -> SidereonStatus {
    exact_epoch_query_binary_offset(
        "sidereon_exact_epoch_query_checked_sub_binary_seconds",
        query,
        seconds,
        out_query,
        false,
    )
}

unsafe fn exact_epoch_query_binary_offset(
    fn_name: &str,
    query: *const SidereonExactEpochQuery,
    seconds: f64,
    out_query: *mut *mut SidereonExactEpochQuery,
    add: bool,
) -> SidereonStatus {
    ffi_boundary(fn_name, SidereonStatus::Panic, || {
        let out_query = c_try!(require_out(out_query, fn_name, "out_query"));
        *out_query = ptr::null_mut();
        let query = c_try!(require_ref(query, fn_name, "query"));
        let inner = if add {
            query.inner.clone().checked_add_binary_seconds(seconds)
        } else {
            query.inner.clone().checked_sub_binary_seconds(seconds)
        };
        let Some(inner) = inner else {
            set_last_error(format!("{fn_name}: binary offset must be finite"));
            return SidereonStatus::InvalidArgument;
        };
        write_boxed_handle(out_query, SidereonExactEpochQuery { inner });
        SidereonStatus::Ok
    })
}

/// Write the exact epoch components and sub-attosecond decimal residue.
///
/// Safety: `epoch` must be live; all output pointers must be writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_exact_epoch_components(
    epoch: *const SidereonExactEpoch,
    out_seconds: *mut i64,
    out_attoseconds: *mut u64,
    out_residue_digits: *mut i64,
    out_residue_places: *mut u16,
) -> SidereonStatus {
    clear_outputs!(
        [
            out_seconds,
            out_attoseconds,
            out_residue_digits,
            out_residue_places
        ],
        [epoch]
    );
    ffi_boundary(
        "sidereon_exact_epoch_components",
        SidereonStatus::Panic,
        || {
            let epoch = c_try!(require_ref(
                epoch,
                "sidereon_exact_epoch_components",
                "epoch"
            ));
            let out_seconds = c_try!(require_out(
                out_seconds,
                "sidereon_exact_epoch_components",
                "out_seconds"
            ));
            let out_attoseconds = c_try!(require_out(
                out_attoseconds,
                "sidereon_exact_epoch_components",
                "out_attoseconds"
            ));
            let out_residue_digits = c_try!(require_out(
                out_residue_digits,
                "sidereon_exact_epoch_components",
                "out_residue_digits"
            ));
            let out_residue_places = c_try!(require_out(
                out_residue_places,
                "sidereon_exact_epoch_components",
                "out_residue_places"
            ));
            let (residue_digits, residue_places) = epoch.inner.sub_attosecond();
            *out_seconds = epoch.inner.whole_seconds();
            *out_attoseconds = epoch.inner.attoseconds();
            *out_residue_digits = residue_digits;
            *out_residue_places = residue_places;
            SidereonStatus::Ok
        },
    )
}

#[no_mangle]
/// Compare exact epoch values without converting them to rounded seconds.
///
/// Safety: both epoch handles must be live and out_ordering must be writable.
pub unsafe extern "C" fn sidereon_exact_epoch_compare(
    epoch: *const SidereonExactEpoch,
    other: *const SidereonExactEpoch,
    out_ordering: *mut SidereonExactOrdering,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_exact_epoch_compare",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out_ordering,
                "sidereon_exact_epoch_compare",
                "out_ordering"
            ));
            *out = SidereonExactOrdering::Equal;
            let epoch = c_try!(require_ref(epoch, "sidereon_exact_epoch_compare", "epoch"));
            let other = c_try!(require_ref(other, "sidereon_exact_epoch_compare", "other"));
            *out = match epoch.inner.cmp(&other.inner) {
                std::cmp::Ordering::Less => SidereonExactOrdering::Less,
                std::cmp::Ordering::Equal => SidereonExactOrdering::Equal,
                std::cmp::Ordering::Greater => SidereonExactOrdering::Greater,
            };
            SidereonStatus::Ok
        },
    )
}

#[no_mangle]
/// Compare exact epoch values for equality without converting them to seconds.
///
/// Safety: both epoch handles must be live and out_equal must be writable.
pub unsafe extern "C" fn sidereon_exact_epoch_equal(
    epoch: *const SidereonExactEpoch,
    other: *const SidereonExactEpoch,
    out_equal: *mut bool,
) -> SidereonStatus {
    ffi_boundary("sidereon_exact_epoch_equal", SidereonStatus::Panic, || {
        let out = c_try!(require_out(
            out_equal,
            "sidereon_exact_epoch_equal",
            "out_equal"
        ));
        *out = false;
        let epoch = c_try!(require_ref(epoch, "sidereon_exact_epoch_equal", "epoch"));
        let other = c_try!(require_ref(other, "sidereon_exact_epoch_equal", "other"));
        *out = epoch.inner == other.inner;
        SidereonStatus::Ok
    })
}

#[no_mangle]
/// Compare query values by their exact mathematical value, independent of
/// their epoch origin and binary-offset representation.
///
/// Safety: both query handles must be live and out_equal must be writable.
pub unsafe extern "C" fn sidereon_exact_epoch_query_equal(
    query: *const SidereonExactEpochQuery,
    other: *const SidereonExactEpochQuery,
    out_equal: *mut bool,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_exact_epoch_query_equal",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out_equal,
                "sidereon_exact_epoch_query_equal",
                "out_equal"
            ));
            *out = false;
            let query = c_try!(require_ref(
                query,
                "sidereon_exact_epoch_query_equal",
                "query"
            ));
            let other = c_try!(require_ref(
                other,
                "sidereon_exact_epoch_query_equal",
                "other"
            ));
            *out = query.inner == other.inner;
            SidereonStatus::Ok
        },
    )
}

/// Write an epoch's J2000 seconds rounded once from its exact value.
///
/// Safety: `epoch` must be live; `out_seconds` must be writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_exact_epoch_j2000_seconds(
    epoch: *const SidereonExactEpoch,
    out_seconds: *mut f64,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_exact_epoch_j2000_seconds",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out_seconds,
                "sidereon_exact_epoch_j2000_seconds",
                "out_seconds"
            ));
            *out = 0.0;
            let epoch = c_try!(require_ref(
                epoch,
                "sidereon_exact_epoch_j2000_seconds",
                "epoch"
            ));
            *out = epoch.inner.j2000_seconds();
            SidereonStatus::Ok
        },
    )
}

/// Write an exact epoch as the nearest whole/fraction Julian-date pair.
///
/// Safety: `epoch` must be live; both outputs must be writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_exact_epoch_split_julian_date(
    epoch: *const SidereonExactEpoch,
    out_jd_whole: *mut f64,
    out_fraction: *mut f64,
) -> SidereonStatus {
    clear_outputs!([out_jd_whole, out_fraction], [epoch]);
    ffi_boundary(
        "sidereon_exact_epoch_split_julian_date",
        SidereonStatus::Panic,
        || {
            let out_jd_whole = c_try!(require_out(
                out_jd_whole,
                "sidereon_exact_epoch_split_julian_date",
                "out_jd_whole"
            ));
            let out_fraction = c_try!(require_out(
                out_fraction,
                "sidereon_exact_epoch_split_julian_date",
                "out_fraction"
            ));
            *out_jd_whole = 0.0;
            *out_fraction = 0.0;
            let epoch = c_try!(require_ref(
                epoch,
                "sidereon_exact_epoch_split_julian_date",
                "epoch"
            ));
            (*out_jd_whole, *out_fraction) = epoch.inner.split_julian_date();
            SidereonStatus::Ok
        },
    )
}

/// Write seconds from `earlier` to `epoch`, rounded once from the exact difference.
///
/// Safety: both handles must be live; `out_seconds` must be writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_exact_epoch_seconds_since(
    epoch: *const SidereonExactEpoch,
    earlier: *const SidereonExactEpoch,
    out_seconds: *mut f64,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_exact_epoch_seconds_since",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out_seconds,
                "sidereon_exact_epoch_seconds_since",
                "out_seconds"
            ));
            *out = 0.0;
            let epoch = c_try!(require_ref(
                epoch,
                "sidereon_exact_epoch_seconds_since",
                "epoch"
            ));
            let earlier = c_try!(require_ref(
                earlier,
                "sidereon_exact_epoch_seconds_since",
                "earlier"
            ));
            *out = epoch.inner.seconds_since(earlier.inner);
            SidereonStatus::Ok
        },
    )
}

/// Write seconds from an exact epoch query to another exact epoch.
///
/// Safety: both handles must be live; `out_seconds` must be writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_exact_epoch_query_seconds_since(
    query: *const SidereonExactEpochQuery,
    earlier: *const SidereonExactEpoch,
    out_seconds: *mut f64,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_exact_epoch_query_seconds_since",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out_seconds,
                "sidereon_exact_epoch_query_seconds_since",
                "out_seconds"
            ));
            *out = 0.0;
            let query = c_try!(require_ref(
                query,
                "sidereon_exact_epoch_query_seconds_since",
                "query"
            ));
            let earlier = c_try!(require_ref(
                earlier,
                "sidereon_exact_epoch_query_seconds_since",
                "earlier"
            ));
            *out = query.inner.seconds_since(earlier.inner);
            SidereonStatus::Ok
        },
    )
}

/// Write seconds between exact queries, rounded once from their exact difference.
///
/// Safety: both handles must be live; `out_seconds` must be writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_exact_epoch_query_seconds_since_query(
    query: *const SidereonExactEpochQuery,
    earlier: *const SidereonExactEpochQuery,
    out_seconds: *mut f64,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_exact_epoch_query_seconds_since_query",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out_seconds,
                "sidereon_exact_epoch_query_seconds_since_query",
                "out_seconds"
            ));
            *out = 0.0;
            let query = c_try!(require_ref(
                query,
                "sidereon_exact_epoch_query_seconds_since_query",
                "query"
            ));
            let earlier = c_try!(require_ref(
                earlier,
                "sidereon_exact_epoch_query_seconds_since_query",
                "earlier"
            ));
            *out = query.inner.seconds_since_query(&earlier.inner);
            SidereonStatus::Ok
        },
    )
}

/// Write query seconds since J2000 rounded once from its exact value.
///
/// Safety: `query` must be live; `out_seconds` must be writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_exact_epoch_query_j2000_seconds(
    query: *const SidereonExactEpochQuery,
    out_seconds: *mut f64,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_exact_epoch_query_j2000_seconds",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out_seconds,
                "sidereon_exact_epoch_query_j2000_seconds",
                "out_seconds"
            ));
            *out = 0.0;
            let query = c_try!(require_ref(
                query,
                "sidereon_exact_epoch_query_j2000_seconds",
                "query"
            ));
            *out = query.inner.j2000_seconds();
            SidereonStatus::Ok
        },
    )
}

/// Release an exact epoch handle.
#[no_mangle]
pub unsafe extern "C" fn sidereon_exact_epoch_free(epoch: *mut SidereonExactEpoch) {
    free_boxed(epoch);
}

/// Release an exact epoch query handle.
#[no_mangle]
pub unsafe extern "C" fn sidereon_exact_epoch_query_free(query: *mut SidereonExactEpochQuery) {
    free_boxed(query);
}

/// Return TDB minus TT in seconds at the supplied TT epoch.
#[no_mangle]
pub extern "C" fn sidereon_tdb_minus_tt_seconds(tt_j2000_s: f64) -> f64 {
    sidereon_core::astro::time::scales::tdb_minus_tt_seconds(tt_j2000_s)
}

/// Convert TT seconds past J2000 to TDB seconds past J2000.
#[no_mangle]
pub extern "C" fn sidereon_tdb_from_tt_j2000_seconds(tt_j2000_s: f64) -> f64 {
    sidereon_core::astro::time::scales::tdb_from_tt_j2000_seconds(tt_j2000_s)
}

/// Convert TDB seconds past J2000 to TT seconds past J2000.
#[no_mangle]
pub extern "C" fn sidereon_tt_from_tdb_j2000_seconds(tdb_j2000_s: f64) -> f64 {
    sidereon_core::astro::time::scales::tt_from_tdb_j2000_seconds(tdb_j2000_s)
}

#[cfg(test)]
mod exact_epoch_semantics_tests {
    use super::*;
    use sidereon_core::astro::time::ExactEpoch;

    #[test]
    fn exact_epoch_and_query_semantics_are_not_derived_from_rounded_seconds() {
        let earliest = SidereonExactEpoch {
            inner: ExactEpoch::J2000,
        };
        let next = SidereonExactEpoch {
            inner: ExactEpoch::from_j2000_seconds(1.0e-30).expect("representable exact epoch"),
        };
        let mut ordering = SidereonExactOrdering::Equal;
        assert_eq!(
            unsafe { sidereon_exact_epoch_compare(&next, &earliest, &mut ordering) },
            SidereonStatus::Ok
        );
        assert_eq!(ordering, SidereonExactOrdering::Greater);

        let coarse = SidereonExactEpoch {
            inner: ExactEpoch::new(i64::MAX, 0).expect("valid whole-second epoch"),
        };
        let coarse_query = SidereonExactEpochQuery {
            inner: coarse
                .inner
                .query()
                .checked_add_binary_seconds(0.25)
                .expect("finite query offset"),
        };
        let base_query = SidereonExactEpochQuery {
            inner: coarse.inner.query(),
        };
        let mut rounded_base = 0.0;
        let mut rounded_offset = 0.0;
        assert_eq!(
            unsafe { sidereon_exact_epoch_query_j2000_seconds(&base_query, &mut rounded_base) },
            SidereonStatus::Ok
        );
        assert_eq!(
            unsafe { sidereon_exact_epoch_query_j2000_seconds(&coarse_query, &mut rounded_offset) },
            SidereonStatus::Ok
        );
        assert_eq!(rounded_base.to_bits(), rounded_offset.to_bits());
        let mut queries_equal = true;
        assert_eq!(
            unsafe {
                sidereon_exact_epoch_query_equal(&base_query, &coarse_query, &mut queries_equal)
            },
            SidereonStatus::Ok
        );
        assert!(!queries_equal);

        let integer_epoch = SidereonExactEpoch {
            inner: ExactEpoch::new(15, 0).expect("valid whole-second epoch"),
        };
        let civil_query = SidereonExactEpochQuery {
            inner: integer_epoch.inner.query(),
        };
        let binary_query = SidereonExactEpochQuery {
            inner: ExactEpoch::from_binary_j2000_seconds(15.0).expect("finite query"),
        };
        assert_eq!(
            unsafe {
                sidereon_exact_epoch_query_equal(&civil_query, &binary_query, &mut queries_equal)
            },
            SidereonStatus::Ok
        );
        assert!(queries_equal);

        let mut returned_epoch = ptr::null_mut();
        assert_eq!(
            unsafe { sidereon_exact_epoch_query_epoch(&coarse_query, &mut returned_epoch) },
            SidereonStatus::Ok
        );
        let returned_epoch_ref = unsafe { &*returned_epoch };
        let mut epochs_equal = false;
        assert_eq!(
            unsafe { sidereon_exact_epoch_equal(returned_epoch_ref, &coarse, &mut epochs_equal) },
            SidereonStatus::Ok
        );
        assert!(epochs_equal);
        unsafe { sidereon_exact_epoch_free(returned_epoch) };

        let mut j2000 = ptr::null_mut();
        assert_eq!(
            unsafe { sidereon_exact_epoch_j2000(&mut j2000) },
            SidereonStatus::Ok
        );
        let mut epochs_equal = false;
        assert_eq!(
            unsafe { sidereon_exact_epoch_equal(&earliest, &*j2000, &mut epochs_equal) },
            SidereonStatus::Ok
        );
        assert!(epochs_equal);
        unsafe { sidereon_exact_epoch_free(j2000) };

        let mut attoseconds_per_second = 0;
        assert_eq!(
            unsafe { sidereon_exact_epoch_attoseconds_per_second(&mut attoseconds_per_second) },
            SidereonStatus::Ok
        );
        assert_eq!(attoseconds_per_second, ExactEpoch::ATTOSECONDS_PER_SECOND);
    }
}

/// Return TAI minus UTC in seconds for a UTC Julian date from 1960 onward.
///
/// Safety: out_seconds must point to a writable double.
#[no_mangle]
pub unsafe extern "C" fn sidereon_try_find_leap_seconds(
    jd_utc: f64,
    out_seconds: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_try_find_leap_seconds";
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_seconds, OP, "out_seconds"));
        out.write(0.0);
        match sidereon::astro::time::try_find_leap_seconds(jd_utc) {
            Ok(seconds) => {
                out.write(seconds);
                SidereonStatus::Ok
            }
            Err(err) => jd_error(OP, err),
        }
    })
}

const FIRST_UTC_JD: f64 = 2_436_934.5;
const LAST_UTC_JD: f64 = 1e9;

// Keep the rounding residual so a date just outside coverage stays outside.
fn split_jd_sum([a, b]: [f64; 2]) -> [f64; 2] {
    let (big, small) = if a.abs() >= b.abs() { (a, b) } else { (b, a) };
    let sum = big + small;
    let residual = if sum.is_finite() {
        small - (sum - big)
    } else {
        0.0
    };
    [sum, residual]
}

fn check_split_jd(
    parts: [f64; 2],
    first: [f64; 2],
    last: [f64; 2],
    field: &'static str,
) -> Result<(), sidereon::astro::time::CoverageError> {
    use sidereon::astro::time::{CoverageError, TimeScaleInputErrorKind};
    if !parts.iter().all(|part| part.is_finite()) {
        return Err(CoverageError::InvalidInput {
            field,
            kind: TimeScaleInputErrorKind::NonFinite,
        });
    }
    let date = split_jd_sum(parts);
    if date < split_jd_sum(first) || date > split_jd_sum(last) {
        return Err(CoverageError::InvalidInput {
            field,
            kind: TimeScaleInputErrorKind::OutOfRange,
        });
    }
    Ok(())
}

/// Convert a two-part UTC quasi-Julian date to TAI, preserving part order.
///
/// Safety: out_jd must point to two writable doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_utc_to_tai_jd(
    part1: f64,
    part2: f64,
    out_jd: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_utc_to_tai_jd";
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out_f64_array::<2>(out_jd, OP, "out_jd"));
        out.write([0.0; 2]);
        let parts = [part1, part2];
        match check_split_jd(parts, [FIRST_UTC_JD, 0.0], [LAST_UTC_JD, 0.0], "utc_jd")
            .and_then(|()| sidereon::astro::time::utc_to_tai_jd(parts))
        {
            Ok(parts) => {
                out.write(parts);
                SidereonStatus::Ok
            }
            Err(err) => jd_error(OP, err),
        }
    })
}

/// Convert a two-part TAI Julian date to UTC quasi-Julian date, preserving part order.
///
/// Safety: out_jd must point to two writable doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tai_to_utc_jd(
    part1: f64,
    part2: f64,
    out_jd: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_tai_to_utc_jd";
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out_f64_array::<2>(out_jd, OP, "out_jd"));
        out.write([0.0; 2]);
        use sidereon::astro::time::{tai_to_utc_jd, utc_to_tai_jd};

        let parts = [part1, part2];
        let first = [FIRST_UTC_JD, 0.0];
        let last = [LAST_UTC_JD, 0.0];
        // Compare the inputs in TAI before iteration can change their day.
        let result = (|| {
            check_split_jd(parts, utc_to_tai_jd(first)?, utc_to_tai_jd(last)?, "tai_jd")?;
            let utc = tai_to_utc_jd(parts)?;
            check_split_jd(utc, first, last, "tai_jd")?;
            Ok(utc)
        })();
        match result {
            Ok(parts) => {
                out.write(parts);
                SidereonStatus::Ok
            }
            Err(err) => jd_error(OP, err),
        }
    })
}

#[test]
fn split_dates_enforce_coverage_below_one_ulp() {
    use crate::engine_error::{snapshot_engine_error_for_test, SidereonEngineErrorFamily};
    let mut out = [1.0; 2];
    for (limit, delta) in [(2_436_934.5, -2.0_f64.powi(-56)), (1e9, 2.0_f64.powi(-25))] {
        for [a, b] in [[limit, delta], [delta, limit]] {
            assert_eq!(a + b, limit);
            assert_eq!(
                unsafe { sidereon_utc_to_tai_jd(a, b, out.as_mut_ptr()) },
                SidereonStatus::InvalidArgument
            );
            assert_eq!(out, [0.0; 2]);
            let (info, payload) = snapshot_engine_error_for_test().unwrap();
            assert_eq!(info.family, SidereonEngineErrorFamily::TimeCoverage);
            let detail: serde_json::Value = serde_json::from_str(&payload).unwrap();
            assert_eq!(detail["error"]["fields"]["kind"], "out_of_range");
            assert_eq!(detail["error"]["fields"]["field"], "utc_jd");
        }
        for [a, b] in [[limit, 0.0], [limit, -delta], [-delta, limit]] {
            let expected = sidereon::astro::time::utc_to_tai_jd([a, b]).unwrap();
            assert_eq!(
                unsafe { sidereon_utc_to_tai_jd(a, b, out.as_mut_ptr()) },
                SidereonStatus::Ok
            );
            assert_eq!(out.map(f64::to_bits), expected.map(f64::to_bits));
        }
    }
}

#[test]
fn inverse_accepts_tai_above_last_utc_jd_within_core_coverage() {
    let offset = 2.0_f64.powi(-25);
    for [a, b] in [[LAST_UTC_JD, offset], [offset, LAST_UTC_JD]] {
        assert_eq!(a + b, LAST_UTC_JD);
        let expected = sidereon::astro::time::tai_to_utc_jd([a, b]).unwrap();
        assert!(split_jd_sum(expected) < [LAST_UTC_JD, 0.0]);
        let mut out = [0.0; 2];
        assert_eq!(
            unsafe { sidereon_tai_to_utc_jd(a, b, out.as_mut_ptr()) },
            SidereonStatus::Ok
        );
        assert_eq!(out.map(f64::to_bits), expected.map(f64::to_bits));
    }
}

#[test]
fn inverse_reports_engine_limit_for_tai_from_upper_utc_dates() {
    use crate::engine_error::{snapshot_engine_error_for_test, SidereonEngineErrorFamily};

    for offset in [-0.0002, 0.0] {
        for [a, b] in [[LAST_UTC_JD, offset], [offset, LAST_UTC_JD]] {
            let mut tai = [0.0; 2];
            assert_eq!(
                unsafe { sidereon_utc_to_tai_jd(a, b, tai.as_mut_ptr()) },
                SidereonStatus::Ok
            );
            assert!(tai[0] + tai[1] > LAST_UTC_JD);
            let mut utc = [1.0; 2];
            assert_eq!(
                unsafe { sidereon_tai_to_utc_jd(tai[0], tai[1], utc.as_mut_ptr()) },
                SidereonStatus::InvalidArgument
            );
            assert_eq!(utc, [0.0; 2]);
            let (info, payload) = snapshot_engine_error_for_test().unwrap();
            assert_eq!(info.family, SidereonEngineErrorFamily::TimeCoverage);
            let detail: serde_json::Value = serde_json::from_str(&payload).unwrap();
            assert_eq!(detail["error"]["fields"]["kind"], "out_of_range");
            assert_eq!(detail["error"]["fields"]["field"], "tai_jd");
        }
    }
}

#[test]
fn inverse_checks_first_tai_instant_in_both_orders() {
    use crate::engine_error::{snapshot_engine_error_for_test, SidereonEngineErrorFamily};
    use sidereon::astro::time as scales;
    let [day, offset] = scales::utc_to_tai_jd([FIRST_UTC_JD, 0.0]).unwrap();
    let mut out = [1.0; 2];
    for earlier in [offset - 2.0_f64.powi(-54), offset.next_down()] {
        for [a, b] in [[day, earlier], [earlier, day]] {
            assert_eq!(
                unsafe { sidereon_tai_to_utc_jd(a, b, out.as_mut_ptr()) },
                SidereonStatus::InvalidArgument
            );
            assert_eq!(out, [0.0; 2]);
            let (info, payload) = snapshot_engine_error_for_test().unwrap();
            assert_eq!(info.family, SidereonEngineErrorFamily::TimeCoverage);
            let detail: serde_json::Value = serde_json::from_str(&payload).unwrap();
            assert_eq!(detail["error"]["fields"]["kind"], "out_of_range");
            assert_eq!(detail["error"]["fields"]["field"], "tai_jd");
        }
    }
    for t in [offset, offset.next_up()] {
        for [a, b] in [[day, t], [t, day]] {
            let expected = scales::tai_to_utc_jd([a, b]).unwrap();
            assert_eq!(
                unsafe { sidereon_tai_to_utc_jd(a, b, out.as_mut_ptr()) },
                SidereonStatus::Ok
            );
            assert_eq!(out.map(f64::to_bits), expected.map(f64::to_bits));
        }
    }
}

#[test]
fn split_dates_preserve_drift_leap_seconds_and_part_order() {
    use sidereon::astro::time as scales;
    let mut offset = 0.0;
    for date in [2439000.75, 2457754.25] {
        assert_eq!(
            unsafe { sidereon_try_find_leap_seconds(date, &mut offset) },
            SidereonStatus::Ok
        );
        assert_eq!(
            offset.to_bits(),
            scales::try_find_leap_seconds(date).unwrap().to_bits()
        );
    }
    for utc in [[2439000.5, 0.25], [0.999995, 2457753.5]] {
        let mut tai = [0.0; 2];
        let mut back = [0.0; 2];
        assert_eq!(
            unsafe { sidereon_utc_to_tai_jd(utc[0], utc[1], tai.as_mut_ptr()) },
            SidereonStatus::Ok
        );
        assert_eq!(
            tai.map(f64::to_bits),
            scales::utc_to_tai_jd(utc).unwrap().map(f64::to_bits)
        );
        assert_eq!(
            unsafe { sidereon_tai_to_utc_jd(tai[0], tai[1], back.as_mut_ptr()) },
            SidereonStatus::Ok
        );
        assert_eq!(
            back.map(f64::to_bits),
            scales::tai_to_utc_jd(tai).unwrap().map(f64::to_bits)
        );
    }
    for date in [2400000.5, f64::NAN] {
        assert_eq!(
            unsafe { sidereon_try_find_leap_seconds(date, &mut offset) },
            SidereonStatus::InvalidArgument
        );
        let mut parts = [0.0; 2];
        assert_eq!(
            unsafe { sidereon_utc_to_tai_jd(date, 0.0, parts.as_mut_ptr()) },
            SidereonStatus::InvalidArgument
        );
        assert_eq!(
            unsafe { sidereon_tai_to_utc_jd(date, 0.0, parts.as_mut_ptr()) },
            SidereonStatus::InvalidArgument
        );
    }
}

pub(crate) fn map_time_coverage_error(
    op: &str,
    err: sidereon::astro::time::CoverageError,
) -> SidereonStatus {
    use serde_json::json;
    use sidereon::astro::time::{CoverageError, DegradeReason, TimeScaleInputErrorKind};
    let detail = match &err {
        CoverageError::InvalidInput { field, kind } => {
            let reason = match kind {
                TimeScaleInputErrorKind::Missing => "missing",
                TimeScaleInputErrorKind::NonFinite => "non_finite",
                TimeScaleInputErrorKind::NotPositive => "not_positive",
                TimeScaleInputErrorKind::Negative => "negative",
                TimeScaleInputErrorKind::OutOfRange => "out_of_range",
                TimeScaleInputErrorKind::FloatParse => "float_parse",
                TimeScaleInputErrorKind::IntParse => "int_parse",
                TimeScaleInputErrorKind::InvalidCivilDate => "invalid_civil_date",
                TimeScaleInputErrorKind::InvalidCivilTime => "invalid_civil_time",
            };
            json!({"kind": "invalid_input", "fields": {"field": field, "kind": reason}})
        }
        CoverageError::OutsideCoverage(reason) => {
            let reason = match reason {
                DegradeReason::BeforeCoverage => "before_coverage",
                DegradeReason::AfterCoverage => "after_coverage",
            };
            json!({
                "kind": "outside_coverage",
                "fields": {"reason": reason, "message": err.to_string()},
            })
        }
    };
    crate::engine_error::record_engine_error(
        crate::engine_error::SidereonEngineErrorFamily::TimeCoverage,
        op,
        detail,
    );
    extra_invalid_arg(op, err)
}

fn jd_error(op: &str, err: sidereon::astro::time::CoverageError) -> SidereonStatus {
    map_time_coverage_error(op, err)
}

#[test]
fn map_time_coverage_error_preserves_every_input_error_kind() {
    use crate::engine_error::{
        engine_error_operation_boundary, snapshot_engine_error_for_test, SidereonEngineErrorFamily,
    };
    use sidereon::astro::time::{CoverageError, DegradeReason, TimeScaleInputErrorKind as K};

    let cases = [
        (K::Missing, "missing"),
        (K::NonFinite, "non_finite"),
        (K::NotPositive, "not_positive"),
        (K::Negative, "negative"),
        (K::OutOfRange, "out_of_range"),
        (K::FloatParse, "float_parse"),
        (K::IntParse, "int_parse"),
        (K::InvalidCivilDate, "invalid_civil_date"),
        (K::InvalidCivilTime, "invalid_civil_time"),
    ];
    for (kind, expected_name) in cases {
        let status =
            engine_error_operation_boundary("test_time_cov", SidereonStatus::Panic, || {
                map_time_coverage_error(
                    "test_time_cov",
                    CoverageError::InvalidInput {
                        field: "sample_field",
                        kind,
                    },
                )
            });
        assert_eq!(status, SidereonStatus::InvalidArgument);
        let (info, payload) = snapshot_engine_error_for_test().unwrap();
        assert_eq!(info.family, SidereonEngineErrorFamily::TimeCoverage);
        let detail: serde_json::Value = serde_json::from_str(&payload).unwrap();
        assert_eq!(detail["error"]["kind"], "invalid_input");
        assert_eq!(detail["error"]["fields"]["field"], "sample_field");
        assert_eq!(detail["error"]["fields"]["kind"], expected_name);
    }

    for (reason, expected_name) in [
        (DegradeReason::BeforeCoverage, "before_coverage"),
        (DegradeReason::AfterCoverage, "after_coverage"),
    ] {
        let status =
            engine_error_operation_boundary("test_time_cov", SidereonStatus::Panic, || {
                map_time_coverage_error("test_time_cov", CoverageError::OutsideCoverage(reason))
            });
        assert_eq!(status, SidereonStatus::InvalidArgument);
        let (info, payload) = snapshot_engine_error_for_test().unwrap();
        assert_eq!(info.family, SidereonEngineErrorFamily::TimeCoverage);
        let detail: serde_json::Value = serde_json::from_str(&payload).unwrap();
        assert_eq!(detail["error"]["kind"], "outside_coverage");
        assert_eq!(detail["error"]["fields"]["reason"], expected_name);
    }
}

#[cfg(test)]
mod time_formats_47_tests {
    use super::*;
    use crate::engine_error::{snapshot_engine_error_for_test, SidereonEngineErrorFamily};
    use sidereon_core::astro::time::{
        decode_ccsds_cds, decode_ccsds_cuc, encode_ccsds_cds, encode_ccsds_cuc, CcsdsCdsPField,
        CcsdsCucPField, CdsDayWidth, CdsEpoch, CdsSubmillisResolution, CucEpoch, GpsCoordDays,
        GpsCoordSeconds, Iso8601DateFormat, Iso8601DateTime, Iso8601FormatOptions, Iso8601Options,
        Iso8601Precision, Iso8601Separator, Iso8601UtcSuffix, ModifiedJulianDateSplit,
        ValidityMode,
    };

    #[test]
    fn timescales_from_tt_split_matches_engine_bitwise_and_errors() {
        for (jd_w, tt_f) in [
            (2_459_025.0, 0.125),
            (1.0e14, -99_999_997_540_975.0 + 0.125),
            (2_459_024.5, 0.5),
            (2_459_025.0, 1.000_372_5),
        ] {
            let expected = CoreTimeScales::from_tt_split(jd_w, tt_f).unwrap();
            let mut got = std::mem::MaybeUninit::<SidereonTimeScales>::uninit();
            assert_eq!(
                unsafe { sidereon_timescales_from_tt_split(jd_w, tt_f, got.as_mut_ptr()) },
                SidereonStatus::Ok
            );
            let got = unsafe { got.assume_init() };
            assert_eq!(got.jd_whole.to_bits(), expected.jd_whole.to_bits());
            assert_eq!(got.ut1_fraction.to_bits(), expected.ut1_fraction.to_bits());
            assert_eq!(got.tt_fraction.to_bits(), expected.tt_fraction.to_bits());
            assert_eq!(got.tdb_fraction.to_bits(), expected.tdb_fraction.to_bits());
            assert_eq!(got.jd_ut1.to_bits(), expected.jd_ut1.to_bits());
            assert_eq!(got.jd_tt.to_bits(), expected.jd_tt.to_bits());
            assert_eq!(got.jd_tdb.to_bits(), expected.jd_tdb.to_bits());
            assert_eq!(
                got.ut1_degraded,
                SidereonUt1Degradation::from_core(expected.ut1_degraded) as u32
            );
        }

        // Strict outside UT1 coverage returns Ut1OutsideCoverage + TimeCoverage family.
        let mut out = std::mem::MaybeUninit::<SidereonTimeScales>::uninit();
        let mut degraded = 99u32;
        assert_eq!(
            unsafe {
                sidereon_timescales_from_tt_split_validated(
                    2_500_000.0,
                    0.0,
                    false,
                    out.as_mut_ptr(),
                    &mut degraded,
                )
            },
            SidereonStatus::Ut1OutsideCoverage
        );
        let (info, payload) = snapshot_engine_error_for_test().unwrap();
        assert_eq!(info.family, SidereonEngineErrorFamily::TimeCoverage);
        let v: serde_json::Value = serde_json::from_str(&payload).unwrap();
        assert_eq!(v["error"]["kind"], "outside_coverage");
        assert_eq!(v["error"]["fields"]["reason"], "after_coverage");

        // Permissive succeeds and matches engine validated result bit for bit.
        let expected_perm =
            CoreTimeScales::from_tt_split_validated(2_500_000.0, 0.0, ValidityMode::Permissive)
                .unwrap();
        assert_eq!(
            unsafe {
                sidereon_timescales_from_tt_split_validated(
                    2_500_000.0,
                    0.0,
                    true,
                    out.as_mut_ptr(),
                    &mut degraded,
                )
            },
            SidereonStatus::Ok
        );
        let out_val = unsafe { out.assume_init() };
        assert_eq!(
            out_val.jd_ut1.to_bits(),
            expected_perm.value.jd_ut1.to_bits()
        );
        assert_eq!(
            degraded,
            SidereonUt1Degradation::from_core(expected_perm.degraded) as u32
        );

        // Non-finite fails with TimeCoverage invalid_input.
        assert_eq!(
            unsafe { sidereon_timescales_from_tt_split(f64::NAN, 0.0, out.as_mut_ptr()) },
            SidereonStatus::InvalidArgument
        );
        let (info, payload) = snapshot_engine_error_for_test().unwrap();
        assert_eq!(info.family, SidereonEngineErrorFamily::TimeCoverage);
        let v: serde_json::Value = serde_json::from_str(&payload).unwrap();
        assert_eq!(v["error"]["kind"], "invalid_input");
        assert_eq!(v["error"]["fields"]["field"], "jd_whole");
    }

    #[test]
    fn iso8601_parse_format_and_error_positions_match_engine_bitwise() {
        // Parse with non-zero UTC offset across a positive leap second!
        let text = b"2017-01-01T01:59:60.5+02:00";
        let expected_dt = Iso8601DateTime::parse(
            "2017-01-01T01:59:60.5+02:00",
            TimeScale::Utc,
            Iso8601Options::default(),
        )
        .unwrap();
        let mut dt = std::mem::MaybeUninit::<SidereonIso8601DateTime>::uninit();
        assert_eq!(
            unsafe {
                sidereon_iso8601_parse_datetime(
                    text.as_ptr(),
                    text.len(),
                    SidereonTimeScale::Utc as u32,
                    ptr::null(),
                    dt.as_mut_ptr(),
                )
            },
            SidereonStatus::Ok
        );
        let dt = unsafe { dt.assume_init() };
        assert_eq!(dt.year, expected_dt.year);
        assert_eq!(dt.month, expected_dt.month);
        assert_eq!(dt.day, expected_dt.day);
        assert_eq!(dt.hour, expected_dt.hour);
        assert_eq!(dt.minute, expected_dt.minute);
        assert_eq!(dt.second, expected_dt.second);
        assert_eq!(dt.attosecond, expected_dt.attosecond);
        assert!(dt.has_offset);
        assert_eq!(dt.offset_minutes, 120);
        assert_eq!(dt.day_of_year, expected_dt.day_of_year());
        let exp_inst = crate::rinex_clock::instant_to_clock_epoch(&expected_dt.to_instant());
        assert_eq!(dt.instant.jd_whole.to_bits(), exp_inst.jd_whole.to_bits());
        assert_eq!(
            dt.instant.jd_fraction.to_bits(),
            exp_inst.jd_fraction.to_bits()
        );

        // parse_time_scales matches Iso8601DateTime::to_time_scales bit for bit.
        let expected_ts = expected_dt.to_time_scales().unwrap();
        let mut got_ts = std::mem::MaybeUninit::<SidereonTimeScales>::uninit();
        assert_eq!(
            unsafe {
                sidereon_iso8601_parse_time_scales(
                    text.as_ptr(),
                    text.len(),
                    SidereonTimeScale::Utc as u32,
                    ptr::null(),
                    got_ts.as_mut_ptr(),
                )
            },
            SidereonStatus::Ok
        );
        let got_ts = unsafe { got_ts.assume_init() };
        assert_eq!(got_ts.jd_tt.to_bits(), expected_ts.jd_tt.to_bits());
        assert_eq!(
            got_ts.tt_fraction.to_bits(),
            expected_ts.tt_fraction.to_bits()
        );

        // Full-precision format + parse round-trip bit-exact on GPST.
        let gpst_text = b"2026-06-17T23:59:59.12345678901";
        let mut epoch = crate::rinex_clock::absent_clock_epoch();
        assert_eq!(
            unsafe {
                sidereon_instant_parse_iso8601(
                    gpst_text.as_ptr(),
                    gpst_text.len(),
                    SidereonTimeScale::Gpst as u32,
                    ptr::null(),
                    &mut epoch,
                )
            },
            SidereonStatus::Ok
        );
        let core_epoch = Instant::parse_iso8601(
            "2026-06-17T23:59:59.12345678901",
            TimeScale::Gpst,
            Iso8601Options::default(),
        )
        .unwrap();
        let expected_full = core_epoch.to_iso8601_full_precision().unwrap();
        let (mut written, mut required) = (0, 0);
        assert_eq!(
            unsafe {
                sidereon_instant_to_iso8601_full_precision(
                    &epoch,
                    ptr::null_mut(),
                    0,
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(required, expected_full.len());
        let mut buf = vec![0u8; required];
        assert_eq!(
            unsafe {
                sidereon_instant_to_iso8601_full_precision(
                    &epoch,
                    buf.as_mut_ptr(),
                    buf.len(),
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(std::str::from_utf8(&buf[..written]).unwrap(), expected_full);

        // Fixed precision carry across leap second + custom format options (ordinal, space, no Z).
        let mut fmt_opts = std::mem::MaybeUninit::<SidereonIso8601FormatOptionsV1>::uninit();
        assert_eq!(
            unsafe { sidereon_iso8601_format_options_v1_full(fmt_opts.as_mut_ptr()) },
            SidereonStatus::Ok
        );
        let mut fmt_opts = unsafe { fmt_opts.assume_init() };
        // Inactive fractional_digits=255 must NOT be checked in Full mode!
        fmt_opts.fractional_digits = 255;
        fmt_opts.date_format = SidereonIso8601DateFormat::Ordinal as u32;
        fmt_opts.separator = SidereonIso8601Separator::Space as u32;
        fmt_opts.utc_suffix = SidereonIso8601UtcSuffix::None as u32;
        let core_fmt = Iso8601FormatOptions::full()
            .with_date_format(Iso8601DateFormat::Ordinal)
            .with_separator(Iso8601Separator::Space)
            .with_precision(Iso8601Precision::Full)
            .with_utc_suffix(Iso8601UtcSuffix::None);
        let expected_custom = expected_dt
            .to_instant()
            .to_iso8601_with_options(core_fmt)
            .unwrap();
        assert_eq!(
            unsafe {
                sidereon_instant_to_iso8601_with_options(
                    &dt.instant,
                    &fmt_opts,
                    ptr::null_mut(),
                    0,
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        let mut custom_buf = vec![0u8; required];
        assert_eq!(
            unsafe {
                sidereon_instant_to_iso8601_with_options(
                    &dt.instant,
                    &fmt_opts,
                    custom_buf.as_mut_ptr(),
                    custom_buf.len(),
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(
            std::str::from_utf8(&custom_buf[..written]).unwrap(),
            expected_custom
        );

        // Error positions and variants match engine verbatim.
        let mut rfc_opts = std::mem::MaybeUninit::<SidereonIso8601ParseOptionsV1>::uninit();
        assert_eq!(
            unsafe { sidereon_iso8601_parse_options_v1_rfc3339(rfc_opts.as_mut_ptr()) },
            SidereonStatus::Ok
        );
        let rfc_opts = unsafe { rfc_opts.assume_init() };

        // 1. OffsetRequiresUtc at exact byte position 19.
        let bad_offset = b"2026-06-17T12:00:00Z";
        assert_eq!(
            unsafe {
                sidereon_instant_parse_iso8601(
                    bad_offset.as_ptr(),
                    bad_offset.len(),
                    SidereonTimeScale::Tai as u32,
                    ptr::null(),
                    &mut epoch,
                )
            },
            SidereonStatus::InvalidArgument
        );
        let (info, payload) = snapshot_engine_error_for_test().unwrap();
        assert_eq!(info.family, SidereonEngineErrorFamily::Iso8601);
        let v: serde_json::Value = serde_json::from_str(&payload).unwrap();
        assert_eq!(v["error"]["kind"], "offset_requires_utc");
        assert_eq!(v["error"]["fields"]["position"], 19);
        assert_eq!(v["error"]["fields"]["scale"], "TAI");

        // 2. MissingUtcDesignator under RFC 3339 at exact byte position 19.
        let no_z = b"2026-06-17T12:00:00";
        assert_eq!(
            unsafe {
                sidereon_instant_parse_iso8601(
                    no_z.as_ptr(),
                    no_z.len(),
                    SidereonTimeScale::Utc as u32,
                    &rfc_opts,
                    &mut epoch,
                )
            },
            SidereonStatus::InvalidArgument
        );
        let (info, payload) = snapshot_engine_error_for_test().unwrap();
        assert_eq!(info.family, SidereonEngineErrorFamily::Iso8601);
        let v: serde_json::Value = serde_json::from_str(&payload).unwrap();
        assert_eq!(v["error"]["kind"], "missing_utc_designator");
        assert_eq!(v["error"]["fields"]["position"], 19);

        // 3. InvalidPrecision > 18.
        assert_eq!(
            unsafe {
                sidereon_instant_to_iso8601(
                    &dt.instant,
                    19,
                    ptr::null_mut(),
                    0,
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::InvalidArgument
        );
        let (info, payload) = snapshot_engine_error_for_test().unwrap();
        assert_eq!(info.family, SidereonEngineErrorFamily::Iso8601);
        let v: serde_json::Value = serde_json::from_str(&payload).unwrap();
        assert_eq!(v["error"]["kind"], "invalid_precision");
        assert_eq!(v["error"]["fields"]["digits"], 19);
        assert_eq!(v["error"]["fields"]["max"], 18);

        // 4. Pre-engine bad ABI clears prior engine error.
        let bad_abi = SidereonIso8601ParseOptionsV1 {
            abi_version: 99,
            ..rfc_opts
        };
        assert_eq!(
            unsafe {
                sidereon_instant_parse_iso8601(
                    no_z.as_ptr(),
                    no_z.len(),
                    SidereonTimeScale::Utc as u32,
                    &bad_abi,
                    &mut epoch,
                )
            },
            SidereonStatus::InvalidArgument
        );
        assert!(snapshot_engine_error_for_test().is_none());
    }

    #[test]
    fn gps_coord_and_mjd_split_match_engine_bitwise_and_errors() {
        // GPS coordinate seconds (split and scalar).
        let core_coord = GpsCoordSeconds::new(TimeScale::Tt, 1_234_567_890, 0.123_456_789).unwrap();
        let mut c_coord = SidereonGpsCoordSeconds::default();
        assert_eq!(
            unsafe {
                sidereon_gps_coord_seconds_new(
                    SidereonTimeScale::Tt as u32,
                    1_234_567_890,
                    0.123_456_789,
                    &mut c_coord,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(c_coord.whole_s, core_coord.whole_s);
        assert_eq!(c_coord.frac_s.to_bits(), core_coord.frac_s.to_bits());

        let mut secs_f64 = 0.0;
        assert_eq!(
            unsafe { sidereon_gps_coord_seconds_to_seconds(&c_coord, &mut secs_f64) },
            SidereonStatus::Ok
        );
        assert_eq!(secs_f64.to_bits(), core_coord.to_seconds().to_bits());

        let mut c_inst = crate::rinex_clock::absent_clock_epoch();
        assert_eq!(
            unsafe { sidereon_instant_from_gps_coord_seconds_split(&c_coord, &mut c_inst) },
            SidereonStatus::Ok
        );
        let core_inst = Instant::from_gps_coord_seconds_split(core_coord).unwrap();
        let exp_inst = crate::rinex_clock::instant_to_clock_epoch(&core_inst);
        assert_eq!(c_inst.jd_whole.to_bits(), exp_inst.jd_whole.to_bits());
        assert_eq!(c_inst.jd_fraction.to_bits(), exp_inst.jd_fraction.to_bits());

        let mut back_coord = SidereonGpsCoordSeconds::default();
        assert_eq!(
            unsafe { sidereon_instant_gps_coord_seconds_split(&c_inst, &mut back_coord) },
            SidereonStatus::Ok
        );
        let core_back = core_inst.gps_coord_seconds_split().unwrap();
        assert_eq!(back_coord.whole_s, core_back.whole_s);
        assert_eq!(back_coord.frac_s.to_bits(), core_back.frac_s.to_bits());

        let mut inst_sec = 0.0;
        assert_eq!(
            unsafe { sidereon_instant_gps_coord_seconds(&c_inst, &mut inst_sec) },
            SidereonStatus::Ok
        );
        assert_eq!(
            inst_sec.to_bits(),
            core_inst.gps_coord_seconds().unwrap().to_bits()
        );

        // Scalar GPS coordinate seconds.
        let mut from_scalar = crate::rinex_clock::absent_clock_epoch();
        assert_eq!(
            unsafe {
                sidereon_instant_from_gps_coord_seconds(
                    SidereonTimeScale::Gpst as u32,
                    1_126_259_462.0,
                    &mut from_scalar,
                )
            },
            SidereonStatus::Ok
        );
        let core_scalar =
            Instant::from_gps_coord_seconds(TimeScale::Gpst, 1_126_259_462.0).unwrap();
        let exp_scalar = crate::rinex_clock::instant_to_clock_epoch(&core_scalar);
        assert_eq!(
            from_scalar.jd_whole.to_bits(),
            exp_scalar.jd_whole.to_bits()
        );
        assert_eq!(
            from_scalar.jd_fraction.to_bits(),
            exp_scalar.jd_fraction.to_bits()
        );

        // GPS coordinate days.
        let mut c_days = SidereonGpsCoordDays::default();
        assert_eq!(
            unsafe { sidereon_instant_gps_coord_days(&c_inst, &mut c_days) },
            SidereonStatus::Ok
        );
        let core_days = core_inst.gps_coord_days().unwrap();
        assert_eq!(c_days.days, core_days.days);
        assert_eq!(c_days.fraction.to_bits(), core_days.fraction.to_bits());
        let mut days_f64 = 0.0;
        assert_eq!(
            unsafe { sidereon_gps_coord_days_to_days(&c_days, &mut days_f64) },
            SidereonStatus::Ok
        );
        assert_eq!(days_f64.to_bits(), core_days.to_days().to_bits());
        let mut from_days = crate::rinex_clock::absent_clock_epoch();
        assert_eq!(
            unsafe { sidereon_instant_from_gps_coord_days(&c_days, &mut from_days) },
            SidereonStatus::Ok
        );
        assert_eq!(from_days.jd_whole.to_bits(), exp_inst.jd_whole.to_bits());
        assert_eq!(
            from_days.jd_fraction.to_bits(),
            exp_inst.jd_fraction.to_bits()
        );
        let _ = GpsCoordDays::new(TimeScale::Tt, c_days.days, c_days.fraction).unwrap();

        // Split MJD.
        let mut c_mjd = SidereonModifiedJulianDateSplit::default();
        assert_eq!(
            unsafe { sidereon_instant_mjd_split(&c_inst, &mut c_mjd) },
            SidereonStatus::Ok
        );
        let core_mjd = core_inst.mjd_split().unwrap();
        assert_eq!(c_mjd.mjd_whole.to_bits(), core_mjd.mjd_whole.to_bits());
        assert_eq!(c_mjd.fraction.to_bits(), core_mjd.fraction.to_bits());
        let mut mjd_f64 = 0.0;
        assert_eq!(
            unsafe { sidereon_mjd_split_to_mjd(&c_mjd, &mut mjd_f64) },
            SidereonStatus::Ok
        );
        assert_eq!(mjd_f64.to_bits(), core_mjd.to_mjd().to_bits());
        let mut from_mjd = crate::rinex_clock::absent_clock_epoch();
        assert_eq!(
            unsafe { sidereon_instant_from_mjd_split(&c_mjd, &mut from_mjd) },
            SidereonStatus::Ok
        );
        assert_eq!(from_mjd.jd_whole.to_bits(), exp_inst.jd_whole.to_bits());
        assert_eq!(
            from_mjd.jd_fraction.to_bits(),
            exp_inst.jd_fraction.to_bits()
        );
        let _ =
            ModifiedJulianDateSplit::new(TimeScale::Tt, c_mjd.mjd_whole, c_mjd.fraction).unwrap();

        // Leap-second UTC instant is refused with TimeModel family.
        let leap = Instant::parse_iso8601(
            "2016-12-31T23:59:60.5Z",
            TimeScale::Utc,
            Iso8601Options::default(),
        )
        .unwrap();
        let c_leap = crate::rinex_clock::instant_to_clock_epoch(&leap);
        assert_eq!(
            unsafe { sidereon_instant_gps_coord_seconds_split(&c_leap, &mut back_coord) },
            SidereonStatus::InvalidArgument
        );
        let (info, _) = snapshot_engine_error_for_test().unwrap();
        assert_eq!(info.family, SidereonEngineErrorFamily::TimeModel);

        // Non-finite input refused with TimeModel family.
        assert_eq!(
            unsafe {
                sidereon_gps_coord_seconds_from_seconds(
                    SidereonTimeScale::Gpst as u32,
                    f64::NAN,
                    &mut c_coord,
                )
            },
            SidereonStatus::InvalidArgument
        );
        let (info, _) = snapshot_engine_error_for_test().unwrap();
        assert_eq!(info.family, SidereonEngineErrorFamily::TimeModel);
    }

    #[test]
    fn ccsds_cds_and_cuc_codecs_match_engine_bitwise_and_errors() {
        // CDS with leap second (2016-12-31T23:59:60.500250Z) and Microseconds resolution.
        let utc_leap = Instant::parse_iso8601(
            "2016-12-31T23:59:60.500250Z",
            TimeScale::Utc,
            Iso8601Options::default(),
        )
        .unwrap();
        let c_utc_leap = crate::rinex_clock::instant_to_clock_epoch(&utc_leap);
        let core_cds = utc_leap
            .to_ccsds_cds(
                CdsEpoch::Standard1958,
                CdsDayWidth::Bits16,
                CdsSubmillisResolution::Microseconds,
            )
            .unwrap();
        let mut c_cds = SidereonCcsdsCdsTime::default();
        assert_eq!(
            unsafe {
                sidereon_instant_to_ccsds_cds(
                    &c_utc_leap,
                    SidereonCcsdsCdsEpoch {
                        kind: SidereonCcsdsCdsEpochKind::Standard1958 as u32,
                        agency_mjd: 99_999, // inactive field must be ignored
                    },
                    SidereonCcsdsCdsDayWidth::Bits16 as u32,
                    SidereonCcsdsCdsSubmillisResolution::Microseconds as u32,
                    &mut c_cds,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(c_cds.days, core_cds.days);
        assert_eq!(c_cds.millis_of_day, core_cds.millis_of_day);
        assert_eq!(c_cds.microseconds, 250);

        // Encode CDS and compare bytes verbatim.
        let expected_wire = encode_ccsds_cds(core_cds, true).unwrap();
        let (mut written, mut required) = (0, 0);
        assert_eq!(
            unsafe {
                sidereon_ccsds_cds_encode(
                    &c_cds,
                    true,
                    ptr::null_mut(),
                    0,
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(required, expected_wire.len());
        let mut wire = vec![0u8; required];
        assert_eq!(
            unsafe {
                sidereon_ccsds_cds_encode(
                    &c_cds,
                    true,
                    wire.as_mut_ptr(),
                    wire.len(),
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(wire, expected_wire);

        // Decode CDS + P-field byte round-trip + convert back to Instant.
        let mut pf = SidereonCcsdsCdsPField::default();
        assert_eq!(
            unsafe { sidereon_ccsds_cds_p_field_from_byte(wire[0], &mut pf) },
            SidereonStatus::Ok
        );
        let mut pf_byte = 0u8;
        assert_eq!(
            unsafe { sidereon_ccsds_cds_p_field_to_byte(&pf, &mut pf_byte) },
            SidereonStatus::Ok
        );
        assert_eq!(
            pf_byte,
            CcsdsCdsPField::from_byte(wire[0]).unwrap().to_byte()
        );

        let mut decoded_cds = SidereonCcsdsCdsTime::default();
        assert_eq!(
            unsafe {
                sidereon_ccsds_cds_decode(wire.as_ptr(), wire.len(), ptr::null(), &mut decoded_cds)
            },
            SidereonStatus::Ok
        );
        assert_eq!(
            decoded_cds,
            cds_time_to_c(decode_ccsds_cds(&wire, None, None).unwrap())
        );

        let mut roundtrip_inst = crate::rinex_clock::absent_clock_epoch();
        assert_eq!(
            unsafe { sidereon_instant_from_ccsds_cds(&decoded_cds, &mut roundtrip_inst) },
            SidereonStatus::Ok
        );
        let exp_rt =
            crate::rinex_clock::instant_to_clock_epoch(&Instant::from_ccsds_cds(core_cds).unwrap());
        assert_eq!(roundtrip_inst.jd_whole.to_bits(), exp_rt.jd_whole.to_bits());
        assert_eq!(
            roundtrip_inst.jd_fraction.to_bits(),
            exp_rt.jd_fraction.to_bits()
        );

        // CUC with 2-octet P-field (5 coarse + 10 fine = 80-bit fine fraction!) on Level 2 agency GPST.
        let gpst = Instant::parse_iso8601(
            "2026-06-17T12:34:56.12345678901",
            TimeScale::Gpst,
            Iso8601Options::default(),
        )
        .unwrap();
        let c_gpst = crate::rinex_clock::instant_to_clock_epoch(&gpst);
        let core_cuc_epoch = CucEpoch::Agency {
            scale: TimeScale::Gpst,
            epoch_mjd: SIDEREON_GPS_EPOCH_MJD,
        };
        let core_cuc = gpst.to_ccsds_cuc(core_cuc_epoch, 5, 10).unwrap();
        let mut c_cuc = SidereonCcsdsCucTime::default();
        assert_eq!(
            unsafe {
                sidereon_instant_to_ccsds_cuc(
                    &c_gpst,
                    SidereonCcsdsCucEpoch {
                        kind: SidereonCcsdsCucEpochKind::Agency as u32,
                        agency_scale: SidereonTimeScale::Gpst as u32,
                        agency_epoch_mjd: SIDEREON_GPS_EPOCH_MJD,
                    },
                    5,
                    10,
                    &mut c_cuc,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(c_cuc, cuc_time_to_c(core_cuc));
        // Verify upper bits of 80-bit fine_fraction are non-zero and preserved.
        assert_ne!(c_cuc.fine_fraction_high, 0);

        let expected_cuc_wire = encode_ccsds_cuc(core_cuc, true).unwrap();
        assert_eq!(
            unsafe {
                sidereon_ccsds_cuc_encode(
                    &c_cuc,
                    true,
                    ptr::null_mut(),
                    0,
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        let mut cuc_wire = vec![0u8; required];
        assert_eq!(
            unsafe {
                sidereon_ccsds_cuc_encode(
                    &c_cuc,
                    true,
                    cuc_wire.as_mut_ptr(),
                    cuc_wire.len(),
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(cuc_wire, expected_cuc_wire);

        // CUC P-field decode/encode round-trip (2 octets).
        let mut cuc_pf = SidereonCcsdsCucPField::default();
        let mut pf_len = 0usize;
        assert_eq!(
            unsafe {
                sidereon_ccsds_cuc_p_field_from_bytes(
                    cuc_wire.as_ptr(),
                    cuc_wire.len(),
                    &mut cuc_pf,
                    &mut pf_len,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(pf_len, 2);
        let mut pf_out = [0u8; 2];
        assert_eq!(
            unsafe {
                sidereon_ccsds_cuc_p_field_to_bytes(
                    &cuc_pf,
                    pf_out.as_mut_ptr(),
                    pf_out.len(),
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(written, 2);
        assert_eq!(
            pf_out.as_slice(),
            CcsdsCucPField::from_bytes(&cuc_wire)
                .unwrap()
                .0
                .to_bytes()
                .unwrap()
                .as_slice()
        );

        // Missing agency epoch returns CcsdsTime::missing_agency_epoch.
        let mut decoded_cuc = SidereonCcsdsCucTime::default();
        assert_eq!(
            unsafe {
                sidereon_ccsds_cuc_decode(
                    cuc_wire.as_ptr(),
                    cuc_wire.len(),
                    ptr::null(),
                    &mut decoded_cuc,
                )
            },
            SidereonStatus::InvalidArgument
        );
        let (info, payload) = snapshot_engine_error_for_test().unwrap();
        assert_eq!(info.family, SidereonEngineErrorFamily::CcsdsTime);
        let v: serde_json::Value = serde_json::from_str(&payload).unwrap();
        assert_eq!(v["error"]["kind"], "missing_agency_epoch");

        // Supply agency epoch -> decodes and round-trips to exact Instant bits.
        let mut cuc_dec_opts = std::mem::MaybeUninit::<SidereonCcsdsCucDecodeOptionsV1>::uninit();
        assert_eq!(
            unsafe { sidereon_ccsds_cuc_decode_options_v1_default(cuc_dec_opts.as_mut_ptr()) },
            SidereonStatus::Ok
        );
        let mut cuc_dec_opts = unsafe { cuc_dec_opts.assume_init() };
        cuc_dec_opts.has_agency_epoch = true;
        cuc_dec_opts.agency_scale = SidereonTimeScale::Gpst as u32;
        cuc_dec_opts.agency_epoch_mjd = SIDEREON_GPS_EPOCH_MJD;
        assert_eq!(
            unsafe {
                sidereon_ccsds_cuc_decode(
                    cuc_wire.as_ptr(),
                    cuc_wire.len(),
                    &cuc_dec_opts,
                    &mut decoded_cuc,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(
            decoded_cuc,
            cuc_time_to_c(
                decode_ccsds_cuc(
                    &cuc_wire,
                    None,
                    Some((TimeScale::Gpst, SIDEREON_GPS_EPOCH_MJD))
                )
                .unwrap()
            )
        );
        let mut back_gpst = crate::rinex_clock::absent_clock_epoch();
        assert_eq!(
            unsafe { sidereon_instant_from_ccsds_cuc(&decoded_cuc, &mut back_gpst) },
            SidereonStatus::Ok
        );
        let exp_cuc_inst =
            crate::rinex_clock::instant_to_clock_epoch(&Instant::from_ccsds_cuc(core_cuc).unwrap());
        assert_eq!(
            back_gpst.jd_whole.to_bits(),
            exp_cuc_inst.jd_whole.to_bits()
        );
        assert_eq!(
            back_gpst.jd_fraction.to_bits(),
            exp_cuc_inst.jd_fraction.to_bits()
        );

        // UTC refused for CUC with unsupported_scale.
        assert_eq!(
            unsafe {
                sidereon_instant_to_ccsds_cuc(
                    &c_utc_leap,
                    SidereonCcsdsCucEpoch {
                        kind: SidereonCcsdsCucEpochKind::Standard1958Tai as u32,
                        agency_scale: 999, // inactive field must be ignored
                        agency_epoch_mjd: 0,
                    },
                    4,
                    2,
                    &mut c_cuc,
                )
            },
            SidereonStatus::InvalidArgument
        );
        let (info, payload) = snapshot_engine_error_for_test().unwrap();
        assert_eq!(info.family, SidereonEngineErrorFamily::CcsdsTime);
        let v: serde_json::Value = serde_json::from_str(&payload).unwrap();
        assert_eq!(v["error"]["kind"], "unsupported_scale");
        assert_eq!(v["error"]["fields"]["actual"], "UTC");
    }

    #[test]
    fn whole_day_jan1_leap_second_and_timezone_offsets_match_engine_bitwise() {
        use sidereon_core::astro::almanac::{moon_phase_deg_jd, AlmanacTimeScale, EphemerisSource};

        // 1. Every single second of one full day (2024-06-15 00:00:00..23:59:59 UTC),
        //    including 11:58:51..11:59:22 UTC, plus Jan 1 boundaries and a positive leap second.
        let day_start_j2000_s: i64 =
            sidereon_core::astro::time::civil::j2000_seconds(2024, 6, 15, 0, 0, 0.0) as i64;
        for sec_of_day in 0..86_400_i64 {
            let h = (sec_of_day / 3_600) as i32;
            let m = ((sec_of_day % 3_600) / 60) as i32;
            let s = (sec_of_day % 60) as f64;

            // sidereon_instant_from_utc_civil matches engine Instant::from_utc_civil,
            // and instant_from_j2000_seconds matches the exact midnight split across every second.
            let (mut jd_w, mut jd_f, mut j2000_out) = (0.0, 0.0, 0.0);
            assert_eq!(
                unsafe {
                    sidereon_instant_from_utc_civil(
                        2024,
                        6,
                        15,
                        h,
                        m,
                        s,
                        &mut jd_w,
                        &mut jd_f,
                        &mut j2000_out,
                    )
                },
                SidereonStatus::Ok
            );
            let core_inst = Instant::from_utc_civil(2024, 6, 15, h, m, s).unwrap();
            let exp_inst = crate::rinex_clock::instant_to_clock_epoch(&core_inst);
            assert_eq!(jd_w.to_bits(), exp_inst.jd_whole.to_bits());
            assert_eq!(jd_f.to_bits(), exp_inst.jd_fraction.to_bits());
            let j2000_s = day_start_j2000_s + sec_of_day;
            let local_split =
                crate::instant_from_j2000_seconds("test", "epoch", TimeScale::Utc, j2000_s as f64)
                    .unwrap()
                    .julian_date()
                    .unwrap();
            assert_eq!(local_split.jd_whole.to_bits(), exp_inst.jd_whole.to_bits());
            assert_eq!(
                local_split.fraction.to_bits(),
                exp_inst.jd_fraction.to_bits()
            );

            // sidereon_timescales_from_utc and sidereon_timescales_from_tt_split match engine.
            let mut c_ts = std::mem::MaybeUninit::<SidereonTimeScales>::uninit();
            assert_eq!(
                unsafe { sidereon_timescales_from_utc(2024, 6, 15, h, m, s, c_ts.as_mut_ptr()) },
                SidereonStatus::Ok
            );
            let c_ts = unsafe { c_ts.assume_init() };
            let exp_ts = CoreTimeScales::from_utc(2024, 6, 15, h, m, s).unwrap();
            assert_eq!(c_ts.jd_whole.to_bits(), exp_ts.jd_whole.to_bits());
            assert_eq!(c_ts.tt_fraction.to_bits(), exp_ts.tt_fraction.to_bits());
            assert_eq!(c_ts.ut1_fraction.to_bits(), exp_ts.ut1_fraction.to_bits());

            let mut c_tt_ts = std::mem::MaybeUninit::<SidereonTimeScales>::uninit();
            assert_eq!(
                unsafe {
                    sidereon_timescales_from_tt_split(
                        c_ts.jd_whole,
                        c_ts.tt_fraction,
                        c_tt_ts.as_mut_ptr(),
                    )
                },
                SidereonStatus::Ok
            );
            let c_tt_ts = unsafe { c_tt_ts.assume_init() };
            let exp_tt_ts =
                CoreTimeScales::from_tt_split(exp_ts.jd_whole, exp_ts.tt_fraction).unwrap();
            assert_eq!(c_tt_ts.jd_whole.to_bits(), exp_tt_ts.jd_whole.to_bits());
            assert_eq!(
                c_tt_ts.ut1_fraction.to_bits(),
                exp_tt_ts.ut1_fraction.to_bits()
            );

            // Around the 11:58:51..11:59:22 UTC noon boundary, verify almanac split-JD,
            // Unix-microsecond sun/moon ECEF, and pass_instant_to_utc_epoch match engine bit for bit.
            if (43_125..=43_175).contains(&sec_of_day) || sec_of_day % 3_600 == 0 {
                let raw_tt_jd = crate::almanac::SidereonAlmanacJulianDate {
                    jd_whole: c_ts.jd_whole,
                    fraction: c_ts.tt_fraction,
                };
                let mut raw_phase_jd = 0.0;
                let raw_status = unsafe {
                    crate::almanac::sidereon_almanac_moon_phase_deg_jd(
                        ptr::null(),
                        raw_tt_jd,
                        0,
                        &mut raw_phase_jd,
                    )
                };
                let raw_core = moon_phase_deg_jd(
                    EphemerisSource::Analytic,
                    AlmanacTimeScale::Tt,
                    raw_tt_jd.into(),
                );
                match raw_core {
                    Ok(want) => {
                        assert_eq!(raw_status, SidereonStatus::Ok);
                        assert_eq!(raw_phase_jd.to_bits(), want.to_bits());
                    }
                    Err(_) => assert_eq!(raw_status, SidereonStatus::InvalidArgument),
                }

                // Normalized split TT Julian date (fraction carried into [0, 1)) succeeds across
                // every second including 11:58:51..11:59:22 UTC.
                let carry = c_ts.tt_fraction.floor();
                let tt_jd = crate::almanac::SidereonAlmanacJulianDate {
                    jd_whole: c_ts.jd_whole + carry,
                    fraction: c_ts.tt_fraction - carry,
                };
                let mut c_phase_jd = 0.0;
                assert_eq!(
                    unsafe {
                        crate::almanac::sidereon_almanac_moon_phase_deg_jd(
                            ptr::null(),
                            tt_jd,
                            0,
                            &mut c_phase_jd,
                        )
                    },
                    SidereonStatus::Ok
                );
                let exp_phase_jd = moon_phase_deg_jd(
                    EphemerisSource::Analytic,
                    AlmanacTimeScale::Tt,
                    tt_jd.into(),
                )
                .unwrap();
                assert_eq!(c_phase_jd.to_bits(), exp_phase_jd.to_bits());

                let unix_us = (1_718_409_600_i64 + sec_of_day) * 1_000_000;
                let (mut sun, mut moon) = ([0.0; 3], [0.0; 3]);
                assert_eq!(
                    unsafe {
                        crate::almanac::sidereon_sun_moon_ecef(
                            unix_us,
                            sun.as_mut_ptr(),
                            moon.as_mut_ptr(),
                        )
                    },
                    SidereonStatus::Ok
                );
                let exp_sm = sidereon_core::astro::bodies::sun_moon_ecef(
                    &UtcInstant::from_unix_microseconds(unix_us)
                        .try_time_scales()
                        .unwrap(),
                )
                .unwrap();
                for axis in 0..3 {
                    assert_eq!(sun[axis].to_bits(), exp_sm.sun[axis].to_bits());
                    assert_eq!(moon[axis].to_bits(), exp_sm.moon[axis].to_bits());
                }

                let mut c_rtk = SidereonRtklibEpoch::default();
                assert_eq!(
                    unsafe {
                        crate::tle::sidereon_pass_instant_to_utc_epoch(&exp_inst, &mut c_rtk)
                    },
                    SidereonStatus::Ok
                );
                let (exp_whole, exp_frac) = sidereon::pass_instant_to_utc_epoch(core_inst)
                    .unwrap()
                    .parts();
                assert_eq!(c_rtk.whole_j2000_s, exp_whole);
                assert_eq!(c_rtk.fraction_s.to_bits(), exp_frac.to_bits());
            }
        }

        // 2. January 1 boundary and positive leap second (2016-12-31T23:59:60.0/.5 UTC).
        for &(year, month, day, hour, minute, sec, iso_text) in &[
            (2024, 1, 1, 0, 0, 0.0, "2024-01-01T00:00:00Z"),
            (2024, 1, 1, 11, 59, 0.0, "2024-01-01T11:59:00Z"),
            (2024, 1, 1, 23, 59, 59.0, "2024-01-01T23:59:59Z"),
            (2016, 12, 31, 23, 59, 59.0, "2016-12-31T23:59:59Z"),
            (2016, 12, 31, 23, 59, 60.0, "2016-12-31T23:59:60Z"),
            (2016, 12, 31, 23, 59, 60.5, "2016-12-31T23:59:60.5Z"),
            (2017, 1, 1, 0, 0, 0.0, "2017-01-01T00:00:00Z"),
        ] {
            let (mut jd_w, mut jd_f, mut j2000_out) = (0.0, 0.0, 0.0);
            let civil_status = unsafe {
                sidereon_instant_from_utc_civil(
                    year,
                    month,
                    day,
                    hour,
                    minute,
                    sec,
                    &mut jd_w,
                    &mut jd_f,
                    &mut j2000_out,
                )
            };
            match Instant::from_utc_civil(year, month, day, hour, minute, sec) {
                Ok(core_inst) => {
                    assert_eq!(civil_status, SidereonStatus::Ok);
                    let exp_inst = crate::rinex_clock::instant_to_clock_epoch(&core_inst);
                    assert_eq!(jd_w.to_bits(), exp_inst.jd_whole.to_bits());
                    assert_eq!(jd_f.to_bits(), exp_inst.jd_fraction.to_bits());
                }
                Err(_) => assert_eq!(civil_status, SidereonStatus::InvalidArgument),
            }

            // TimeScales::from_utc + TimeScales::from_tt_split + ISO 8601 + pass_instant_to_utc_epoch
            // handle Jan 1 and positive :60 leap seconds identically to the engine.
            let mut c_ts = std::mem::MaybeUninit::<SidereonTimeScales>::uninit();
            assert_eq!(
                unsafe {
                    sidereon_timescales_from_utc(
                        year,
                        month,
                        day,
                        hour,
                        minute,
                        sec,
                        c_ts.as_mut_ptr(),
                    )
                },
                SidereonStatus::Ok
            );
            let c_ts = unsafe { c_ts.assume_init() };
            let exp_ts = CoreTimeScales::from_utc(year, month, day, hour, minute, sec).unwrap();
            assert_eq!(c_ts.jd_whole.to_bits(), exp_ts.jd_whole.to_bits());
            assert_eq!(c_ts.tt_fraction.to_bits(), exp_ts.tt_fraction.to_bits());
            assert_eq!(c_ts.ut1_fraction.to_bits(), exp_ts.ut1_fraction.to_bits());

            let mut c_iso = crate::rinex_clock::absent_clock_epoch();
            assert_eq!(
                unsafe {
                    sidereon_instant_parse_iso8601(
                        iso_text.as_ptr(),
                        iso_text.len(),
                        SidereonTimeScale::Utc as u32,
                        ptr::null(),
                        &mut c_iso,
                    )
                },
                SidereonStatus::Ok
            );
            let core_iso =
                Instant::parse_iso8601(iso_text, TimeScale::Utc, Iso8601Options::default())
                    .unwrap();
            let exp_iso = crate::rinex_clock::instant_to_clock_epoch(&core_iso);
            assert_eq!(c_iso.jd_whole.to_bits(), exp_iso.jd_whole.to_bits());
            assert_eq!(c_iso.jd_fraction.to_bits(), exp_iso.jd_fraction.to_bits());

            let mut c_rtk = SidereonRtklibEpoch::default();
            let rtk_status =
                unsafe { crate::tle::sidereon_pass_instant_to_utc_epoch(&c_iso, &mut c_rtk) };
            match sidereon::pass_instant_to_utc_epoch(core_iso) {
                Some(exp_rtk) => {
                    assert_eq!(rtk_status, SidereonStatus::Ok);
                    let (exp_whole, exp_frac) = exp_rtk.parts();
                    assert_eq!(c_rtk.whole_j2000_s, exp_whole);
                    assert_eq!(c_rtk.fraction_s.to_bits(), exp_frac.to_bits());
                }
                None => assert_eq!(rtk_status, SidereonStatus::InvalidArgument),
            }
        }

        // 3. Non-zero timezone offsets (Pacific -08:00 including midnight rollover and leap second).
        for &(offset_text, utc_text, expected_offset_min) in &[
            ("2026-06-17T04:00:00-08:00", "2026-06-17T12:00:00Z", -480i16),
            (
                "2026-06-17T18:30:15.25-08:00",
                "2026-06-18T02:30:15.25Z",
                -480i16,
            ),
            (
                "2016-12-31T15:59:60.5-08:00",
                "2016-12-31T23:59:60.5Z",
                -480i16,
            ),
            (
                "2017-01-01T01:59:60.5+02:00",
                "2016-12-31T23:59:60.5Z",
                120i16,
            ),
        ] {
            let mut dt_off = std::mem::MaybeUninit::<SidereonIso8601DateTime>::uninit();
            let mut dt_utc = std::mem::MaybeUninit::<SidereonIso8601DateTime>::uninit();
            assert_eq!(
                unsafe {
                    sidereon_iso8601_parse_datetime(
                        offset_text.as_ptr(),
                        offset_text.len(),
                        SidereonTimeScale::Utc as u32,
                        ptr::null(),
                        dt_off.as_mut_ptr(),
                    )
                },
                SidereonStatus::Ok
            );
            assert_eq!(
                unsafe {
                    sidereon_iso8601_parse_datetime(
                        utc_text.as_ptr(),
                        utc_text.len(),
                        SidereonTimeScale::Utc as u32,
                        ptr::null(),
                        dt_utc.as_mut_ptr(),
                    )
                },
                SidereonStatus::Ok
            );
            let dt_off = unsafe { dt_off.assume_init() };
            let dt_utc = unsafe { dt_utc.assume_init() };
            assert!(dt_off.has_offset);
            assert_eq!(dt_off.offset_minutes, expected_offset_min);
            assert_eq!(
                (
                    dt_off.year,
                    dt_off.month,
                    dt_off.day,
                    dt_off.hour,
                    dt_off.minute,
                    dt_off.second
                ),
                (
                    dt_utc.year,
                    dt_utc.month,
                    dt_utc.day,
                    dt_utc.hour,
                    dt_utc.minute,
                    dt_utc.second
                )
            );
            assert_eq!(
                dt_off.instant.jd_whole.to_bits(),
                dt_utc.instant.jd_whole.to_bits()
            );
            assert_eq!(
                dt_off.instant.jd_fraction.to_bits(),
                dt_utc.instant.jd_fraction.to_bits()
            );

            // Non-UTC scale with Pacific offset must be rejected with OffsetRequiresUtc.
            let mut inst = crate::rinex_clock::absent_clock_epoch();
            assert_eq!(
                unsafe {
                    sidereon_instant_parse_iso8601(
                        offset_text.as_ptr(),
                        offset_text.len(),
                        SidereonTimeScale::Gpst as u32,
                        ptr::null(),
                        &mut inst,
                    )
                },
                SidereonStatus::InvalidArgument
            );
            let (info, payload) = snapshot_engine_error_for_test().unwrap();
            assert_eq!(info.family, SidereonEngineErrorFamily::Iso8601);
            let v: serde_json::Value = serde_json::from_str(&payload).unwrap();
            assert_eq!(v["error"]["kind"], "offset_requires_utc");
        }
    }
}

#[cfg(test)]
mod label_tests {
    use super::*;

    #[test]
    fn a_label_states_its_instant_in_the_scales_of_observation_files() {
        let states = |offset_s: f64, scale: Option<SidereonTimeScale>| {
            let mut out = false;
            let status = unsafe {
                sidereon_label_states_time(
                    646_329_600.0,
                    646_329_600.0 + offset_s,
                    scale.is_some(),
                    scale.map_or(u32::MAX, |scale| scale as u32),
                    &mut out,
                )
            };
            assert_eq!(status, SidereonStatus::Ok);
            out
        };
        let gps = Some(SidereonTimeScale::Gpst);
        // The label itself, a UTC label, and a BeiDou label of a GPS receive time.
        for offset_s in [0.0, 18.0, 14.0] {
            assert!(states(offset_s, gps), "{offset_s}");
        }
        assert!(!states(-18.0, gps));
        assert!(states(-18.0, None));
        assert!(!states(1.0, None));

        let mut out = true;
        unsafe {
            assert_eq!(
                sidereon_label_states_time(f64::NAN, 0.0, false, 0, &mut out),
                SidereonStatus::InvalidArgument
            );
            assert!(!out);
            assert_eq!(
                sidereon_label_states_time(0.0, 0.0, true, u32::MAX, &mut out),
                SidereonStatus::InvalidArgument
            );
            assert_eq!(
                sidereon_label_states_time(0.0, 0.0, false, 0, ptr::null_mut()),
                SidereonStatus::NullPointer
            );
        }
    }
}
