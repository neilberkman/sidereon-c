//! Conversions between time representations, one export per engine conversion
//! of `sidereon_core::astro::time`.
//!
//! Every function names its time scale, converts once in exact arithmetic and
//! refuses an input it cannot represent. A refusal is
//! `SIDEREON_STATUS_INVALID_ARGUMENT` with a payload in
//! `SIDEREON_ENGINE_ERROR_FAMILY_TIME_CONVERSION` that carries a stable kind
//! and the name of the refused field.

use super::*;
use crate::engine_error::{engine_error_operation_boundary, time_conversion_error};
use crate::rinex_clock::{
    absent_clock_epoch, clock_epoch_from_c, instant_to_clock_epoch, nanos_from_words,
    nanos_to_words,
};
use crate::time::{
    gnss_week_tow_to_c, map_time_coverage_error, SidereonGnssWeekTow,
    SidereonModifiedJulianDateSplit, SidereonTimeScales,
};
use sidereon_core::astro::time::{
    self as core_time, CoverageError, LeapSecondHandling, TimeConversionError, TimeRounding,
};

/// Which whole unit the `sidereon_instant_to_rounded_*` functions return.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidereonTimeRounding {
    /// The nearest whole unit. A value halfway between two units goes to the
    /// later one, before and after the epoch alike.
    Nearest = 0,
    /// The last whole unit at or before the instant, before and after the epoch
    /// alike.
    Floor = 1,
}

/// What the `sidereon_instant_to_rounded_*` functions do with a `:60` label,
/// which a Unix or J2000 count cannot hold apart from the second after it.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidereonLeapSecondHandling {
    /// Refuse it with the kind `invalid_leap_second`.
    Refuse = 0,
    /// Count it as the same fraction of the second that follows, as Unix time
    /// does: `23:59:60.25` UTC becomes the count of `00:00:00.25` of the next
    /// day. The count is then that of two different instants.
    FollowingSecond = 1,
}

/// Scale-tagged proleptic Gregorian calendar fields with a fractional second.
/// Mirrors `sidereon_core::astro::time::CalendarDateTime`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SidereonCalendarDateTime {
    /// `SidereonTimeScale` code.
    pub scale: u32,
    /// Year in `0..=9999`.
    pub year: i32,
    /// Month in `1..=12`.
    pub month: u8,
    /// Day of month, from 1.
    pub day: u8,
    /// Hour in `0..=23`.
    pub hour: u8,
    /// Minute in `0..=59`.
    pub minute: u8,
    /// Second in `[0, 60)`, or `60.x` in an inserted UTC or GLONASST second.
    pub second: f64,
}

pub(crate) fn refuse(op: &str, error: TimeConversionError) -> SidereonStatus {
    let message = format!("{op}: {error}");
    time_conversion_error(op, error, message)
}

unsafe fn write_instant(
    op: &str,
    scale_name: &str,
    scale: u32,
    out: *mut SidereonClockEpoch,
    build: impl FnOnce(TimeScale) -> Result<Instant, TimeConversionError>,
) -> SidereonStatus {
    engine_error_operation_boundary(op, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, op, "out"));
        *out = absent_clock_epoch();
        let scale = c_try!(time_scale_from_c_code(op, scale_name, scale));
        match build(scale) {
            Ok(instant) => {
                *out = instant_to_clock_epoch(&instant);
                SidereonStatus::Ok
            }
            Err(error) => refuse(op, error),
        }
    })
}

unsafe fn read_instant<T: Copy>(
    op: &str,
    instant: *const SidereonClockEpoch,
    (out, zero): (*mut T, T),
    read: impl FnOnce(Instant) -> Result<T, TimeConversionError>,
) -> SidereonStatus {
    engine_error_operation_boundary(op, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, op, "out"));
        *out = zero;
        let instant = c_try!(require_ref(instant, op, "instant"));
        let instant = c_try!(clock_epoch_from_c(op, "instant", instant));
        match read(instant) {
            Ok(value) => {
                *out = value;
                SidereonStatus::Ok
            }
            Err(error) => refuse(op, error),
        }
    })
}

/// Read an instant into two outputs. Both are zeroed by the caller first.
unsafe fn read_instant_pair<A: Copy, B: Copy>(
    op: &str,
    instant: *const SidereonClockEpoch,
    outs: (*mut A, &str, *mut B, &str),
    read: impl FnOnce(Instant) -> Result<(A, B), TimeConversionError>,
) -> SidereonStatus {
    engine_error_operation_boundary(op, SidereonStatus::Panic, || {
        let instant = c_try!(require_ref(instant, op, "instant"));
        let instant = c_try!(clock_epoch_from_c(op, "instant", instant));
        write_pair(op, outs, read(instant))
    })
}

unsafe fn write_pair<A: Copy, B: Copy>(
    op: &str,
    (out_a, name_a, out_b, name_b): (*mut A, &str, *mut B, &str),
    value: Result<(A, B), TimeConversionError>,
) -> SidereonStatus {
    let out_a = c_try!(require_out(out_a, op, name_a));
    let out_b = c_try!(require_out(out_b, op, name_b));
    match value {
        Ok((a, b)) => {
            *out_a = a;
            *out_b = b;
            SidereonStatus::Ok
        }
        Err(error) => refuse(op, error),
    }
}

unsafe fn read_rounded(
    op: &str,
    instant: *const SidereonClockEpoch,
    rounding: u32,
    leap_second: u32,
    out: *mut i64,
    read: impl FnOnce(Instant, TimeRounding, LeapSecondHandling) -> Result<i64, TimeConversionError>,
) -> SidereonStatus {
    engine_error_operation_boundary(op, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, op, "out"));
        *out = 0;
        let instant = c_try!(require_ref(instant, op, "instant"));
        let instant = c_try!(clock_epoch_from_c(op, "instant", instant));
        let rounding = match rounding {
            v if v == SidereonTimeRounding::Nearest as u32 => TimeRounding::Nearest,
            v if v == SidereonTimeRounding::Floor as u32 => TimeRounding::Floor,
            other => return extra_invalid_arg(op, format!("invalid rounding {other}")),
        };
        let leap_second = match leap_second {
            v if v == SidereonLeapSecondHandling::Refuse as u32 => LeapSecondHandling::Refuse,
            v if v == SidereonLeapSecondHandling::FollowingSecond as u32 => {
                LeapSecondHandling::FollowingSecond
            }
            other => return extra_invalid_arg(op, format!("invalid leap_second {other}")),
        };
        match read(instant, rounding, leap_second) {
            Ok(value) => {
                *out = value;
                SidereonStatus::Ok
            }
            Err(error) => refuse(op, error),
        }
    })
}

unsafe fn write_time_scales(
    op: &str,
    out: *mut SidereonTimeScales,
    build: impl FnOnce() -> Result<core_time::TimeScales, CoverageError>,
) -> SidereonStatus {
    engine_error_operation_boundary(op, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, op, "out"));
        *out = SidereonTimeScales::zeroed();
        match build() {
            Ok(scales) => {
                *out = SidereonTimeScales::from_core(&scales);
                SidereonStatus::Ok
            }
            Err(error) => map_time_coverage_error(op, error),
        }
    })
}

/// Nanosecond count of a host time that a language keeps in two fields.
pub(crate) fn host_time_nanoseconds(unix_seconds: i64, nanoseconds: u32) -> i128 {
    i128::from(unix_seconds) * 1_000_000_000 + i128::from(nanoseconds)
}

// --- Unix counts ---

/// Instant of a whole count of Unix seconds in the same scale: days of 86,400 s
/// from `1970-01-01T00:00:00` in `scale`, without leap seconds. Delegates to
/// `instant_from_unix_seconds`.
///
/// Safety: `out` must point to writable `SidereonClockEpoch` storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_instant_from_unix_seconds(
    scale: u32,
    unix_seconds: i64,
    out: *mut SidereonClockEpoch,
) -> SidereonStatus {
    const OP: &str = "sidereon_instant_from_unix_seconds";
    write_instant(OP, "scale", scale, out, |scale| {
        core_time::instant_from_unix_seconds(scale, unix_seconds)
    })
}

/// Instant of a whole count of Unix microseconds in the same scale: days of 86,400 s
/// from `1970-01-01T00:00:00` in `scale`, without leap seconds. Delegates to
/// `instant_from_unix_microseconds`.
///
/// Safety: `out` must point to writable `SidereonClockEpoch` storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_instant_from_unix_microseconds(
    scale: u32,
    unix_microseconds: i64,
    out: *mut SidereonClockEpoch,
) -> SidereonStatus {
    const OP: &str = "sidereon_instant_from_unix_microseconds";
    write_instant(OP, "scale", scale, out, |scale| {
        core_time::instant_from_unix_microseconds(scale, unix_microseconds)
    })
}

/// Instant of a whole count of Unix nanoseconds in the same scale. The signed
/// 128-bit count is passed as two's-complement words, as in
/// `SidereonClockEpoch`. Delegates to `instant_from_unix_nanoseconds`.
///
/// Safety: `out` must point to writable `SidereonClockEpoch` storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_instant_from_unix_nanoseconds(
    scale: u32,
    unix_nanoseconds_high: i64,
    unix_nanoseconds_low: u64,
    out: *mut SidereonClockEpoch,
) -> SidereonStatus {
    const OP: &str = "sidereon_instant_from_unix_nanoseconds";
    let count = nanos_from_words(unix_nanoseconds_high, unix_nanoseconds_low);
    write_instant(OP, "scale", scale, out, |scale| {
        core_time::instant_from_unix_nanoseconds(scale, count)
    })
}

/// Instant of a host time given as Unix seconds and nanoseconds in the same
/// scale. `nanoseconds` counts forward from
/// `unix_seconds`, also before 1970. Delegates to
/// `instant_from_unix_nanoseconds`.
///
/// Safety: `out` must point to writable `SidereonClockEpoch` storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_instant_from_unix_time(
    scale: u32,
    unix_seconds: i64,
    nanoseconds: u32,
    out: *mut SidereonClockEpoch,
) -> SidereonStatus {
    const OP: &str = "sidereon_instant_from_unix_time";
    let count = host_time_nanoseconds(unix_seconds, nanoseconds);
    write_instant(OP, "scale", scale, out, |scale| {
        core_time::instant_from_unix_nanoseconds(scale, count)
    })
}

/// Instant in `target_scale` of a UTC count of Unix seconds, with the leap seconds
/// applied. A time before 1960 is refused for every scale but UTC and GLONASST
/// with the kind `before_leap_second_table`. Delegates to
/// `utc_unix_seconds_to_instant`.
///
/// Safety: `out` must point to writable `SidereonClockEpoch` storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_instant_from_utc_unix_seconds(
    target_scale: u32,
    utc_unix_seconds: i64,
    out: *mut SidereonClockEpoch,
) -> SidereonStatus {
    const OP: &str = "sidereon_instant_from_utc_unix_seconds";
    write_instant(OP, "target_scale", target_scale, out, |scale| {
        core_time::utc_unix_seconds_to_instant(scale, utc_unix_seconds)
    })
}

/// Instant in `target_scale` of a UTC count of Unix microseconds, with the leap seconds
/// applied. A time before 1960 is refused for every scale but UTC and GLONASST
/// with the kind `before_leap_second_table`. Delegates to
/// `utc_unix_microseconds_to_instant`.
///
/// Safety: `out` must point to writable `SidereonClockEpoch` storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_instant_from_utc_unix_microseconds(
    target_scale: u32,
    utc_unix_microseconds: i64,
    out: *mut SidereonClockEpoch,
) -> SidereonStatus {
    const OP: &str = "sidereon_instant_from_utc_unix_microseconds";
    write_instant(OP, "target_scale", target_scale, out, |scale| {
        core_time::utc_unix_microseconds_to_instant(scale, utc_unix_microseconds)
    })
}

/// Instant in `target_scale` of a UTC count of Unix nanoseconds, with the leap
/// seconds applied. The signed 128-bit count is passed as two's-complement
/// words. Delegates to `utc_unix_nanoseconds_to_instant`.
///
/// Safety: `out` must point to writable `SidereonClockEpoch` storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_instant_from_utc_unix_nanoseconds(
    target_scale: u32,
    utc_unix_nanoseconds_high: i64,
    utc_unix_nanoseconds_low: u64,
    out: *mut SidereonClockEpoch,
) -> SidereonStatus {
    const OP: &str = "sidereon_instant_from_utc_unix_nanoseconds";
    let count = nanos_from_words(utc_unix_nanoseconds_high, utc_unix_nanoseconds_low);
    write_instant(OP, "target_scale", target_scale, out, |scale| {
        core_time::utc_unix_nanoseconds_to_instant(scale, count)
    })
}

/// Instant in `target_scale` of a UTC host time given as Unix seconds and
/// nanoseconds, with the leap seconds applied. `nanoseconds` counts forward from
/// `unix_seconds`, also before 1970. Delegates to `utc_unix_nanoseconds_to_instant`.
///
/// Safety: `out` must point to writable `SidereonClockEpoch` storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_instant_from_utc_unix_time(
    target_scale: u32,
    unix_seconds: i64,
    nanoseconds: u32,
    out: *mut SidereonClockEpoch,
) -> SidereonStatus {
    const OP: &str = "sidereon_instant_from_utc_unix_time";
    let count = host_time_nanoseconds(unix_seconds, nanoseconds);
    write_instant(OP, "target_scale", target_scale, out, |scale| {
        core_time::utc_unix_nanoseconds_to_instant(scale, count)
    })
}

/// Whole Unix seconds of an instant in its own scale. A
/// remainder below the unit is refused with the kind `not_whole_unit`, a `:60`
/// label with `invalid_leap_second`. Delegates to
/// `instant_to_unix_seconds`.
///
/// Safety: `instant` must point to a `SidereonClockEpoch`; `out` must point to
/// writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_instant_to_unix_seconds(
    instant: *const SidereonClockEpoch,
    out: *mut i64,
) -> SidereonStatus {
    const OP: &str = "sidereon_instant_to_unix_seconds";
    read_instant(OP, instant, (out, 0), core_time::instant_to_unix_seconds)
}

/// Whole Unix microseconds of an instant in its own scale. A
/// remainder below the unit is refused with the kind `not_whole_unit`, a `:60`
/// label with `invalid_leap_second`. Delegates to
/// `instant_to_unix_microseconds`.
///
/// Safety: `instant` must point to a `SidereonClockEpoch`; `out` must point to
/// writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_instant_to_unix_microseconds(
    instant: *const SidereonClockEpoch,
    out: *mut i64,
) -> SidereonStatus {
    const OP: &str = "sidereon_instant_to_unix_microseconds";
    read_instant(
        OP,
        instant,
        (out, 0),
        core_time::instant_to_unix_microseconds,
    )
}

/// Whole Unix nanoseconds of an instant in its own scale, as
/// the two's-complement words of a signed 128-bit count. Refusals are those of
/// `sidereon_instant_to_unix_microseconds`. Delegates to
/// `instant_to_unix_nanoseconds`.
///
/// Safety: `instant` must point to a `SidereonClockEpoch`; both outputs must point
/// to writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_instant_to_unix_nanoseconds(
    instant: *const SidereonClockEpoch,
    out_high: *mut i64,
    out_low: *mut u64,
) -> SidereonStatus {
    const OP: &str = "sidereon_instant_to_unix_nanoseconds";
    clear_outputs!([out_high, out_low], [instant]);
    read_instant_pair(
        OP,
        instant,
        (out_high, "out_high", out_low, "out_low"),
        |instant| core_time::instant_to_unix_nanoseconds(instant).map(nanos_to_words),
    )
}

/// Whole Unix seconds of an instant as UTC, with the leap seconds applied. A
/// remainder below the unit is refused with the kind `not_whole_unit`, a `:60`
/// label with `invalid_leap_second`. Delegates to
/// `instant_to_utc_unix_seconds`.
///
/// Safety: `instant` must point to a `SidereonClockEpoch`; `out` must point to
/// writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_instant_to_utc_unix_seconds(
    instant: *const SidereonClockEpoch,
    out: *mut i64,
) -> SidereonStatus {
    const OP: &str = "sidereon_instant_to_utc_unix_seconds";
    read_instant(
        OP,
        instant,
        (out, 0),
        core_time::instant_to_utc_unix_seconds,
    )
}

/// Whole Unix microseconds of an instant as UTC, with the leap seconds applied. A
/// remainder below the unit is refused with the kind `not_whole_unit`, a `:60`
/// label with `invalid_leap_second`. Delegates to
/// `instant_to_utc_unix_microseconds`.
///
/// Safety: `instant` must point to a `SidereonClockEpoch`; `out` must point to
/// writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_instant_to_utc_unix_microseconds(
    instant: *const SidereonClockEpoch,
    out: *mut i64,
) -> SidereonStatus {
    const OP: &str = "sidereon_instant_to_utc_unix_microseconds";
    read_instant(
        OP,
        instant,
        (out, 0),
        core_time::instant_to_utc_unix_microseconds,
    )
}

/// Whole Unix nanoseconds of an instant as UTC, with the leap seconds applied, as
/// the two's-complement words of a signed 128-bit count. Refusals are those of
/// `sidereon_instant_to_utc_unix_microseconds`. Delegates to
/// `instant_to_utc_unix_nanoseconds`.
///
/// Safety: `instant` must point to a `SidereonClockEpoch`; both outputs must point
/// to writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_instant_to_utc_unix_nanoseconds(
    instant: *const SidereonClockEpoch,
    out_high: *mut i64,
    out_low: *mut u64,
) -> SidereonStatus {
    const OP: &str = "sidereon_instant_to_utc_unix_nanoseconds";
    clear_outputs!([out_high, out_low], [instant]);
    read_instant_pair(
        OP,
        instant,
        (out_high, "out_high", out_low, "out_low"),
        |instant| core_time::instant_to_utc_unix_nanoseconds(instant).map(nanos_to_words),
    )
}

/// Rounded Unix seconds of an instant in its own scale.
/// `rounding` is a `SidereonTimeRounding` value and `leap_second` a
/// `SidereonLeapSecondHandling` value. The exact value is rounded once. Delegates
/// to `instant_to_rounded_unix_seconds`.
///
/// Safety: `instant` must point to a `SidereonClockEpoch`; `out` must point to
/// writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_instant_to_rounded_unix_seconds(
    instant: *const SidereonClockEpoch,
    rounding: u32,
    leap_second: u32,
    out: *mut i64,
) -> SidereonStatus {
    const OP: &str = "sidereon_instant_to_rounded_unix_seconds";
    read_rounded(
        OP,
        instant,
        rounding,
        leap_second,
        out,
        core_time::instant_to_rounded_unix_seconds,
    )
}

/// Rounded Unix microseconds of an instant in its own scale.
/// `rounding` is a `SidereonTimeRounding` value and `leap_second` a
/// `SidereonLeapSecondHandling` value. The exact value is rounded once. Delegates
/// to `instant_to_rounded_unix_microseconds`.
///
/// Safety: `instant` must point to a `SidereonClockEpoch`; `out` must point to
/// writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_instant_to_rounded_unix_microseconds(
    instant: *const SidereonClockEpoch,
    rounding: u32,
    leap_second: u32,
    out: *mut i64,
) -> SidereonStatus {
    const OP: &str = "sidereon_instant_to_rounded_unix_microseconds";
    read_rounded(
        OP,
        instant,
        rounding,
        leap_second,
        out,
        core_time::instant_to_rounded_unix_microseconds,
    )
}

/// Rounded UTC Unix seconds of an instant in any scale.
/// `rounding` is a `SidereonTimeRounding` value and `leap_second` a
/// `SidereonLeapSecondHandling` value. The exact value is rounded once. Delegates
/// to `instant_to_rounded_utc_unix_seconds`.
///
/// Safety: `instant` must point to a `SidereonClockEpoch`; `out` must point to
/// writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_instant_to_rounded_utc_unix_seconds(
    instant: *const SidereonClockEpoch,
    rounding: u32,
    leap_second: u32,
    out: *mut i64,
) -> SidereonStatus {
    const OP: &str = "sidereon_instant_to_rounded_utc_unix_seconds";
    read_rounded(
        OP,
        instant,
        rounding,
        leap_second,
        out,
        core_time::instant_to_rounded_utc_unix_seconds,
    )
}

/// Rounded UTC Unix microseconds of an instant in any scale.
/// `rounding` is a `SidereonTimeRounding` value and `leap_second` a
/// `SidereonLeapSecondHandling` value. The exact value is rounded once. Delegates
/// to `instant_to_rounded_utc_unix_microseconds`.
///
/// Safety: `instant` must point to a `SidereonClockEpoch`; `out` must point to
/// writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_instant_to_rounded_utc_unix_microseconds(
    instant: *const SidereonClockEpoch,
    rounding: u32,
    leap_second: u32,
    out: *mut i64,
) -> SidereonStatus {
    const OP: &str = "sidereon_instant_to_rounded_utc_unix_microseconds";
    read_rounded(
        OP,
        instant,
        rounding,
        leap_second,
        out,
        core_time::instant_to_rounded_utc_unix_microseconds,
    )
}

/// Rounded whole seconds since J2000 of an instant in its own scale.
/// `rounding` is a `SidereonTimeRounding` value and `leap_second` a
/// `SidereonLeapSecondHandling` value. The exact value is rounded once. Delegates
/// to `instant_to_rounded_whole_j2000_seconds`.
///
/// Safety: `instant` must point to a `SidereonClockEpoch`; `out` must point to
/// writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_instant_to_rounded_whole_j2000_seconds(
    instant: *const SidereonClockEpoch,
    rounding: u32,
    leap_second: u32,
    out: *mut i64,
) -> SidereonStatus {
    const OP: &str = "sidereon_instant_to_rounded_whole_j2000_seconds";
    read_rounded(
        OP,
        instant,
        rounding,
        leap_second,
        out,
        core_time::instant_to_rounded_whole_j2000_seconds,
    )
}

// --- Calendar fields and day of the year ---

/// Instant of calendar fields with a fractional second in `scale`. The second is
/// read as its shortest decimal. `:60` is accepted only for a second that UTC or
/// GLONASST inserted; any other gives the kind `invalid_leap_second`. Delegates
/// to `instant_from_calendar`.
///
/// Safety: `out` must point to writable `SidereonClockEpoch` storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_instant_from_calendar(
    scale: u32,
    year: i32,
    month: u8,
    day: u8,
    hour: u8,
    minute: u8,
    second: f64,
    out: *mut SidereonClockEpoch,
) -> SidereonStatus {
    const OP: &str = "sidereon_instant_from_calendar";
    write_instant(OP, "scale", scale, out, |scale| {
        core_time::instant_from_calendar(scale, year, month, day, hour, minute, second)
    })
}

/// Calendar fields of an instant in its own scale. A stored `:60` label comes
/// back as second 60. Delegates to `instant_to_calendar`.
///
/// Safety: `instant` must point to a `SidereonClockEpoch`; `out` must point to
/// writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_instant_to_calendar(
    instant: *const SidereonClockEpoch,
    out: *mut SidereonCalendarDateTime,
) -> SidereonStatus {
    const OP: &str = "sidereon_instant_to_calendar";
    read_instant(
        OP,
        instant,
        (out, SidereonCalendarDateTime::default()),
        |instant| {
            core_time::instant_to_calendar(instant).map(|fields| SidereonCalendarDateTime {
                scale: time_scale_to_c_code(fields.scale),
                year: fields.year,
                month: fields.month,
                day: fields.day,
                hour: fields.hour,
                minute: fields.minute,
                second: fields.second,
            })
        },
    )
}

/// Instant of a year and a one-based fractional day of the year in `scale`, as a
/// TLE epoch states them in UTC. The day is read as its shortest decimal.
/// Delegates to `instant_from_day_of_year`.
///
/// Safety: `out` must point to writable `SidereonClockEpoch` storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_instant_from_day_of_year(
    scale: u32,
    year: i32,
    day_of_year: f64,
    out: *mut SidereonClockEpoch,
) -> SidereonStatus {
    const OP: &str = "sidereon_instant_from_day_of_year";
    write_instant(OP, "scale", scale, out, |scale| {
        core_time::instant_from_day_of_year(scale, year, day_of_year)
    })
}

/// Year and one-based fractional day of the year of an instant in its own scale.
/// Delegates to `instant_to_day_of_year`.
///
/// Safety: `instant` must point to a `SidereonClockEpoch`; both outputs must point
/// to writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_instant_to_day_of_year(
    instant: *const SidereonClockEpoch,
    out_year: *mut i32,
    out_day_of_year: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_instant_to_day_of_year";
    clear_outputs!([out_year, out_day_of_year], [instant]);
    read_instant_pair(
        OP,
        instant,
        (out_year, "out_year", out_day_of_year, "out_day_of_year"),
        core_time::instant_to_day_of_year,
    )
}

// --- Two-part Julian and Modified Julian Dates ---

/// Instant of a two-part Julian date in `scale`. Whole days are carried exactly,
/// so the stored fraction lies in `[0, 1)`; a UTC or GLONASST pair that stores a
/// `:60` label, as SP3 and RINEX clock epochs do, is kept bit for bit. Pass one
/// `double` or a negative fraction in UTC through
/// `sidereon_normalize_julian_date_split` first if it is a date and not such a
/// label. Delegates to `instant_from_julian_date_split`.
///
/// Safety: `out` must point to writable `SidereonClockEpoch` storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_instant_from_julian_date_split(
    scale: u32,
    jd_whole: f64,
    fraction: f64,
    out: *mut SidereonClockEpoch,
) -> SidereonStatus {
    const OP: &str = "sidereon_instant_from_julian_date_split";
    write_instant(OP, "scale", scale, out, |scale| {
        core_time::instant_from_julian_date_split(scale, jd_whole, fraction)
    })
}

/// Two-part Julian date of an instant in its own scale, with the fraction in
/// `[0, 1)`. Refuses a `:60` label, which has no continuous date; the
/// `SidereonClockEpoch` itself holds its stored pair. Delegates to
/// `instant_to_julian_date_split`.
///
/// Safety: `instant` must point to a `SidereonClockEpoch`; both outputs must point
/// to writable doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_instant_to_julian_date_split(
    instant: *const SidereonClockEpoch,
    out_jd_whole: *mut f64,
    out_fraction: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_instant_to_julian_date_split";
    clear_outputs!([out_jd_whole, out_fraction], [instant]);
    read_instant_pair(
        OP,
        instant,
        (out_jd_whole, "out_jd_whole", out_fraction, "out_fraction"),
        |instant| {
            core_time::instant_to_julian_date_split(instant)
                .map(|split| (split.jd_whole, split.fraction))
        },
    )
}

/// Carry the whole days of a two-part Julian date exactly, so that the fraction
/// lies in `[0, 1)`. The function has no scale and cannot recognize a stored
/// `:60` label, which must not be passed to it. Delegates to
/// `normalize_julian_date_split`.
///
/// Safety: both outputs must point to writable doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_normalize_julian_date_split(
    jd_whole: f64,
    fraction: f64,
    out_jd_whole: *mut f64,
    out_fraction: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_normalize_julian_date_split";
    clear_outputs!([out_jd_whole, out_fraction], []);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let split = core_time::normalize_julian_date_split(jd_whole, fraction);
        write_pair(
            OP,
            (out_jd_whole, "out_jd_whole", out_fraction, "out_fraction"),
            split.map(|split| (split.jd_whole, split.fraction)),
        )
    })
}

fn mjd_split_to_c(split: core_time::ModifiedJulianDateSplit) -> SidereonModifiedJulianDateSplit {
    SidereonModifiedJulianDateSplit {
        scale: time_scale_to_c_code(split.scale),
        mjd_whole: split.mjd_whole,
        fraction: split.fraction,
    }
}

/// Carry the whole days of a two-part Modified Julian Date exactly, so that the
/// whole part is an integer and the fraction lies in `[0, 1)`. Delegates to
/// `normalize_mjd_split`.
///
/// Safety: `out` must point to writable `SidereonModifiedJulianDateSplit` storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_normalize_mjd_split(
    scale: u32,
    mjd_whole: f64,
    fraction: f64,
    out: *mut SidereonModifiedJulianDateSplit,
) -> SidereonStatus {
    const OP: &str = "sidereon_normalize_mjd_split";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        *out = SidereonModifiedJulianDateSplit::default();
        let scale = c_try!(time_scale_from_c_code(OP, "scale", scale));
        match core_time::normalize_mjd_split(scale, mjd_whole, fraction) {
            Ok(split) => {
                *out = mjd_split_to_c(split);
                SidereonStatus::Ok
            }
            Err(error) => refuse(OP, error),
        }
    })
}

/// Modified Julian Date of a two-part Julian date in `scale`. Delegates to
/// `mjd_split_from_julian_date_split`.
///
/// Safety: `out` must point to writable `SidereonModifiedJulianDateSplit` storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_mjd_split_from_julian_date_split(
    scale: u32,
    jd_whole: f64,
    fraction: f64,
    out: *mut SidereonModifiedJulianDateSplit,
) -> SidereonStatus {
    const OP: &str = "sidereon_mjd_split_from_julian_date_split";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        *out = SidereonModifiedJulianDateSplit::default();
        let scale = c_try!(time_scale_from_c_code(OP, "scale", scale));
        match core_time::mjd_split_from_julian_date_split(scale, jd_whole, fraction) {
            Ok(split) => {
                *out = mjd_split_to_c(split);
                SidereonStatus::Ok
            }
            Err(error) => refuse(OP, error),
        }
    })
}

/// Two-part Julian date of a Modified Julian Date. Delegates to
/// `julian_date_split_from_mjd_split`.
///
/// Safety: `mjd` must point to a `SidereonModifiedJulianDateSplit`;
/// both outputs must point to writable doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_julian_date_split_from_mjd_split(
    mjd: *const SidereonModifiedJulianDateSplit,
    out_jd_whole: *mut f64,
    out_fraction: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_julian_date_split_from_mjd_split";
    clear_outputs!([out_jd_whole, out_fraction], [mjd]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let mjd = c_try!(require_ref(mjd, OP, "mjd"));
        let mjd = c_try!(crate::time::mjd_split_from_c(OP, mjd));
        let split = core_time::julian_date_split_from_mjd_split(mjd);
        write_pair(
            OP,
            (out_jd_whole, "out_jd_whole", out_fraction, "out_fraction"),
            split.map(|split| (split.jd_whole, split.fraction)),
        )
    })
}

/// Instant of a two-part Modified Julian Date in `scale`, with whole days
/// carried. A negative fraction is a date here, never a `:60` label; the older
/// `sidereon_instant_from_mjd_split` keeps the pair as it is. Delegates to
/// `instant_from_mjd_split`.
///
/// Safety: `out` must point to writable `SidereonClockEpoch` storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_instant_from_normalized_mjd_split(
    scale: u32,
    mjd_whole: f64,
    fraction: f64,
    out: *mut SidereonClockEpoch,
) -> SidereonStatus {
    const OP: &str = "sidereon_instant_from_normalized_mjd_split";
    write_instant(OP, "scale", scale, out, |scale| {
        core_time::instant_from_mjd_split(scale, mjd_whole, fraction)
    })
}

/// Two-part Modified Julian Date of an instant in its own scale, with an integer
/// whole part and the fraction in `[0, 1)`. Refuses a `:60` label. Delegates to
/// `instant_to_mjd_split`.
///
/// Safety: `instant` must point to a `SidereonClockEpoch`; `out` must point to
/// writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_instant_to_normalized_mjd_split(
    instant: *const SidereonClockEpoch,
    out: *mut SidereonModifiedJulianDateSplit,
) -> SidereonStatus {
    const OP: &str = "sidereon_instant_to_normalized_mjd_split";
    read_instant(
        OP,
        instant,
        (out, SidereonModifiedJulianDateSplit::default()),
        |instant| core_time::instant_to_mjd_split(instant).map(mjd_split_to_c),
    )
}

// --- GNSS week and seconds of week ---

/// Instant of a GNSS week and seconds of week. The scale is `week_tow->system`:
/// GPST, GST, QZSST or BDT. The Galileo week is the continuous RINEX week.
/// Delegates to `instant_from_gnss_week_tow`.
///
/// Safety: `week_tow` must point to a `SidereonGnssWeekTow`; `out` must point to
/// writable `SidereonClockEpoch` storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_instant_from_gnss_week_tow(
    week_tow: *const SidereonGnssWeekTow,
    out: *mut SidereonClockEpoch,
) -> SidereonStatus {
    const OP: &str = "sidereon_instant_from_gnss_week_tow";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        *out = absent_clock_epoch();
        let week_tow = c_try!(require_ref(week_tow, OP, "week_tow"));
        let week_tow = c_try!(gnss_week_tow_from_c(OP, week_tow));
        match core_time::instant_from_gnss_week_tow(week_tow) {
            Ok(instant) => {
                *out = instant_to_clock_epoch(&instant);
                SidereonStatus::Ok
            }
            Err(error) => refuse(OP, error),
        }
    })
}

/// GNSS week and seconds of week of an instant in GPST, GST, QZSST or BDT. Any
/// other scale gives the kind `unsupported_scale`. Delegates to
/// `instant_to_gnss_week_tow`.
///
/// Safety: `instant` must point to a `SidereonClockEpoch`; `out` must point to
/// writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_instant_to_gnss_week_tow(
    instant: *const SidereonClockEpoch,
    out: *mut SidereonGnssWeekTow,
) -> SidereonStatus {
    const OP: &str = "sidereon_instant_to_gnss_week_tow";
    let zero = SidereonGnssWeekTow {
        system: SidereonTimeScale::Utc as u32,
        week: 0,
        tow_s: 0.0,
    };
    read_instant(OP, instant, (out, zero), |instant| {
        core_time::instant_to_gnss_week_tow(instant).map(gnss_week_tow_to_c)
    })
}

// --- Seconds since J2000 ---

/// Instant of seconds since J2000 in `scale`, from the exact binary value of the
/// `double`. Delegates to `instant_from_j2000_seconds`.
///
/// Safety: `out` must point to writable `SidereonClockEpoch` storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_instant_from_j2000_seconds(
    scale: u32,
    j2000_seconds: f64,
    out: *mut SidereonClockEpoch,
) -> SidereonStatus {
    const OP: &str = "sidereon_instant_from_j2000_seconds";
    write_instant(OP, "scale", scale, out, |scale| {
        core_time::instant_from_j2000_seconds(scale, j2000_seconds)
    })
}

/// Seconds since J2000 of an instant in its own scale, rounded once to the
/// nearest `double`. Refuses a `:60` label. Delegates to
/// `instant_to_j2000_seconds`.
///
/// Safety: `instant` must point to a `SidereonClockEpoch`; `out` must point to
/// writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_instant_to_j2000_seconds(
    instant: *const SidereonClockEpoch,
    out: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_instant_to_j2000_seconds";
    read_instant(OP, instant, (out, 0.0), core_time::instant_to_j2000_seconds)
}

/// Two-part Julian date of the exact binary value of a count of seconds since
/// J2000: the civil midnight that opens its day and the nearest fraction of the
/// day. Delegates to `split_julian_date_from_binary_j2000_seconds`.
///
/// Safety: both outputs must point to writable doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_j2000_seconds_to_julian_date_split(
    j2000_seconds: f64,
    out_jd_whole: *mut f64,
    out_fraction: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_j2000_seconds_to_julian_date_split";
    clear_outputs!([out_jd_whole, out_fraction], []);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let split = core_time::split_julian_date_from_binary_j2000_seconds(j2000_seconds);
        write_pair(
            OP,
            (out_jd_whole, "out_jd_whole", out_fraction, "out_fraction"),
            split.map(|split| (split.jd_whole, split.fraction)),
        )
    })
}

/// Instant of a whole count of seconds since J2000 in `scale`. Every `int64_t` is
/// accepted. Delegates to `instant_from_whole_j2000_seconds`.
///
/// Safety: `out` must point to writable `SidereonClockEpoch` storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_instant_from_whole_j2000_seconds(
    scale: u32,
    j2000_seconds: i64,
    out: *mut SidereonClockEpoch,
) -> SidereonStatus {
    const OP: &str = "sidereon_instant_from_whole_j2000_seconds";
    write_instant(OP, "scale", scale, out, |scale| {
        Ok(core_time::instant_from_whole_j2000_seconds(
            scale,
            j2000_seconds,
        ))
    })
}

/// Whole seconds since J2000 of an instant in its own scale. Nothing is rounded:
/// a fraction gives the kind `not_whole_unit`. Delegates to
/// `instant_to_whole_j2000_seconds`.
///
/// Safety: `instant` must point to a `SidereonClockEpoch`; `out` must point to
/// writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_instant_to_whole_j2000_seconds(
    instant: *const SidereonClockEpoch,
    out: *mut i64,
) -> SidereonStatus {
    const OP: &str = "sidereon_instant_to_whole_j2000_seconds";
    read_instant(
        OP,
        instant,
        (out, 0),
        core_time::instant_to_whole_j2000_seconds,
    )
}

// --- Time scales of a UTC Unix count ---

/// Time scales of a UTC count of Unix seconds. A time before 1960 or in a label skipped in
/// 1961 or 1968 is refused with `SIDEREON_ENGINE_ERROR_FAMILY_TIME_COVERAGE`.
/// Delegates to `TimeScales::from_utc_unix_seconds`.
///
/// Safety: `out` must point to writable `SidereonTimeScales` storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_timescales_from_utc_unix_seconds(
    utc_unix_seconds: i64,
    out: *mut SidereonTimeScales,
) -> SidereonStatus {
    const OP: &str = "sidereon_timescales_from_utc_unix_seconds";
    write_time_scales(OP, out, || {
        core_time::TimeScales::from_utc_unix_seconds(utc_unix_seconds)
    })
}

/// Time scales of a UTC count of Unix microseconds. A time before 1960 or in a label skipped in
/// 1961 or 1968 is refused with `SIDEREON_ENGINE_ERROR_FAMILY_TIME_COVERAGE`.
/// Delegates to `TimeScales::from_utc_unix_microseconds`.
///
/// Safety: `out` must point to writable `SidereonTimeScales` storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_timescales_from_utc_unix_microseconds(
    utc_unix_microseconds: i64,
    out: *mut SidereonTimeScales,
) -> SidereonStatus {
    const OP: &str = "sidereon_timescales_from_utc_unix_microseconds";
    write_time_scales(OP, out, || {
        core_time::TimeScales::from_utc_unix_microseconds(utc_unix_microseconds)
    })
}

/// Time scales of a UTC host time given as Unix seconds and nanoseconds.
/// `nanoseconds` counts forward from
/// `unix_seconds`, also before 1970. A time before 1960 or in a label skipped in
/// 1961 or 1968 is refused with `SIDEREON_ENGINE_ERROR_FAMILY_TIME_COVERAGE`.
/// Delegates to `TimeScales::from_utc_unix_nanoseconds`.
///
/// Safety: `out` must point to writable `SidereonTimeScales` storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_timescales_from_utc_unix_time(
    unix_seconds: i64,
    nanoseconds: u32,
    out: *mut SidereonTimeScales,
) -> SidereonStatus {
    const OP: &str = "sidereon_timescales_from_utc_unix_time";
    let count = host_time_nanoseconds(unix_seconds, nanoseconds);
    write_time_scales(OP, out, || {
        core_time::TimeScales::from_utc_unix_nanoseconds(count)
    })
}
