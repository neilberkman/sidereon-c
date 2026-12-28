//! Leap second and UT1 tables of the caller, the scales TCG and TCB, and computations at
//! instants outside the UT1 table.

use super::*;
use crate::body_positions::ut1_mode;
use crate::engine_error::engine_error_operation_boundary;
use crate::eop::{eop_leap_steps, eop_ut1_entries};
use crate::geometry_source::write_list;
use crate::rinex_clock::clock_epoch_from_c;
use crate::sgp4_orbits::write_degraded;
use crate::time::map_time_coverage_error;
use crate::time_convert::host_time_nanoseconds;
use sidereon_core::astro::time as core_time;
use sidereon_core::astro::time::{LeapSecondEntry, TimeTables, Ut1Entry, Validated};
use std::ffi::c_void;

/// One step of TAI minus UTC.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SidereonLeapSecondEntry {
    /// First UTC Modified Julian Date with this value.
    pub mjd_utc: i32,
    /// TAI minus UTC, seconds.
    pub tai_minus_utc_s: f64,
}

/// One daily value of UT1 minus UTC.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SidereonUt1Entry {
    /// UTC Modified Julian Date of the value.
    pub mjd_utc: i32,
    /// UT1 minus UTC, seconds.
    pub ut1_minus_utc_s: f64,
}

pub(crate) fn leap_second_to_c(entry: &LeapSecondEntry) -> SidereonLeapSecondEntry {
    SidereonLeapSecondEntry {
        mjd_utc: entry.mjd,
        tai_minus_utc_s: entry.tai_utc,
    }
}

pub(crate) fn ut1_entry_to_c(entry: &Ut1Entry) -> SidereonUt1Entry {
    SidereonUt1Entry {
        mjd_utc: entry.mjd,
        ut1_minus_utc_s: entry.ut1_utc,
    }
}

/// A leap second table and a UT1 table that take the place of the built-in ones. Opaque to
/// C. Release with sidereon_time_tables_free.
pub struct SidereonTimeTables {
    pub(crate) leap_seconds: Vec<LeapSecondEntry>,
    pub(crate) ut1: Vec<Ut1Entry>,
    /// Whether the tables are the built-in ones, for the text of their source.
    embedded: [bool; 2],
}

impl SidereonTimeTables {
    pub(crate) fn tables(&self) -> TimeTables<'_> {
        TimeTables {
            leap_seconds: &self.leap_seconds,
            ut1_utc: &self.ut1,
        }
    }
}

fn checked_tables(
    fn_name: &str,
    leap_seconds: Option<Vec<LeapSecondEntry>>,
    ut1: Option<Vec<Ut1Entry>>,
) -> Result<SidereonTimeTables, SidereonStatus> {
    let built_in = TimeTables::embedded();
    let embedded = [leap_seconds.is_none(), ut1.is_none()];
    let leap_seconds = leap_seconds.unwrap_or_else(|| built_in.leap_seconds.to_vec());
    let ut1 = ut1.unwrap_or_else(|| built_in.ut1_utc.to_vec());
    TimeTables::new(&leap_seconds, &ut1)
        .map_err(|error| map_time_coverage_error(fn_name, error))?;
    Ok(SidereonTimeTables {
        leap_seconds,
        ut1,
        embedded,
    })
}

/// Make time tables from own entries, copied, in order of their dates. NULL with a count of
/// 0 takes the built-in table; an empty list that is not NULL is refused.
///
/// Safety: each list points to its count of entries or is NULL with a count of 0;
/// out_tables points to storage for a SidereonTimeTables*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_time_tables_new(
    leap_seconds: *const SidereonLeapSecondEntry,
    leap_second_count: usize,
    ut1: *const SidereonUt1Entry,
    ut1_count: usize,
    out_tables: *mut *mut SidereonTimeTables,
) -> SidereonStatus {
    const OP: &str = "sidereon_time_tables_new";
    clear_outputs!([out_tables], [leap_seconds => leap_second_count, ut1 => ut1_count]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_tables, OP, "out_tables"));
        let leap_seconds = c_try!(optional_list(
            leap_seconds,
            leap_second_count,
            OP,
            "leap_seconds"
        ))
        .map(|entries| {
            entries
                .iter()
                .map(|entry| LeapSecondEntry {
                    mjd: entry.mjd_utc,
                    tai_utc: entry.tai_minus_utc_s,
                })
                .collect()
        });
        let ut1 = c_try!(optional_list(ut1, ut1_count, OP, "ut1")).map(|entries| {
            entries
                .iter()
                .map(|entry| Ut1Entry {
                    mjd: entry.mjd_utc,
                    ut1_utc: entry.ut1_minus_utc_s,
                })
                .collect()
        });
        write_boxed_handle(out, c_try!(checked_tables(OP, leap_seconds, ut1)));
        SidereonStatus::Ok
    })
}

/// Make time tables from a file of Earth orientation parameters and a file of leap seconds.
/// NULL leap_file takes the built-in leap seconds; NULL options take the defaults. The
/// options are those of sidereon_timescales_from_scale_with_eop.
///
/// Safety: file is a live handle; leap_file is NULL or a live handle; options is NULL or
/// points to its structure; out_tables points to storage for a SidereonTimeTables*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_time_tables_from_eop(
    file: *const SidereonEopFile,
    leap_file: *const SidereonEopFile,
    options: *const SidereonEopConversionOptionsV1,
    out_tables: *mut *mut SidereonTimeTables,
) -> SidereonStatus {
    const OP: &str = "sidereon_time_tables_from_eop";
    clear_outputs!([out_tables], [file, leap_file, options]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_tables, OP, "out_tables"));
        let file = c_try!(require_ref(file, OP, "file"));
        let ut1 = c_try!(eop_ut1_entries(OP, file, options, "time tables"));
        let leap_seconds = match leap_file.as_ref() {
            Some(leap_file) => Some(c_try!(eop_leap_steps(OP, Some(leap_file)))),
            None => None,
        };
        write_boxed_handle(out, c_try!(checked_tables(OP, leap_seconds, Some(ut1))));
        SidereonStatus::Ok
    })
}

/// Release time tables. NULL is a no-op.
///
/// Safety: tables is NULL or a live handle that has not been freed.
#[no_mangle]
pub unsafe extern "C" fn sidereon_time_tables_free(tables: *mut SidereonTimeTables) {
    ffi_boundary("sidereon_time_tables_free", (), || free_boxed(tables));
}

/// The leap second table of time tables. source_len is the length of the text of
/// sidereon_leap_second_table_source for the built-in table and 0 for an own one.
///
/// Safety: tables is a live handle; out points to a SidereonLeapSecondTableInfo.
#[no_mangle]
pub unsafe extern "C" fn sidereon_time_tables_leap_second_info(
    tables: *const SidereonTimeTables,
    out: *mut SidereonLeapSecondTableInfo,
) -> SidereonStatus {
    const OP: &str = "sidereon_time_tables_leap_second_info";
    clear_outputs!([out], [tables]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        let tables = c_try!(require_ref(tables, OP, "tables"));
        let info = tables.tables().leap_second_table();
        *out = SidereonLeapSecondTableInfo {
            first_mjd: info.first_mjd,
            last_mjd: info.last_mjd,
            entries: info.entries,
            source_len: if tables.embedded[0] {
                core_time::leap_second_table().source.len()
            } else {
                0
            },
        };
        SidereonStatus::Ok
    })
}

/// The interval that the UT1 table of time tables covers. source_len is the length of the
/// text of sidereon_ut1_coverage_source for the built-in table and 0 for an own one.
///
/// Safety: tables is a live handle; out points to a SidereonUt1CoverageInfo.
#[no_mangle]
pub unsafe extern "C" fn sidereon_time_tables_ut1_coverage(
    tables: *const SidereonTimeTables,
    out: *mut SidereonUt1CoverageInfo,
) -> SidereonStatus {
    const OP: &str = "sidereon_time_tables_ut1_coverage";
    clear_outputs!([out], [tables]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        let tables = c_try!(require_ref(tables, OP, "tables"));
        let info = tables.tables().ut1_coverage();
        *out = SidereonUt1CoverageInfo {
            first_mjd: info.first_mjd,
            last_mjd: info.last_mjd,
            first_jd_tt: info.first_jd_tt,
            last_jd_tt: info.last_jd_tt,
            entries: info.entries,
            source_len: if tables.embedded[1] {
                core_time::scales::ut1_coverage().source.len()
            } else {
                0
            },
        };
        SidereonStatus::Ok
    })
}

/// Copy the leap second entries of time tables. Variable-length output contract.
///
/// Safety: tables is a live handle; out points to len entries or is NULL when len is 0;
/// out_written and out_required point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_time_tables_leap_seconds(
    tables: *const SidereonTimeTables,
    out: *mut SidereonLeapSecondEntry,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_time_tables_leap_seconds";
    clear_outputs!([out_written, out_required; out => len], [tables]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let tables = c_try!(require_ref(tables, OP, "tables"));
        let rows: Vec<_> = tables.leap_seconds.iter().map(leap_second_to_c).collect();
        write_list(OP, &rows, out, len, out_written, out_required)
    })
}

/// Copy the UT1 entries of time tables. Variable-length output contract.
///
/// Safety: tables is a live handle; out points to len entries or is NULL when len is 0;
/// out_written and out_required point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_time_tables_ut1_entries(
    tables: *const SidereonTimeTables,
    out: *mut SidereonUt1Entry,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_time_tables_ut1_entries";
    clear_outputs!([out_written, out_required; out => len], [tables]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let tables = c_try!(require_ref(tables, OP, "tables"));
        let rows: Vec<_> = tables.ut1.iter().map(ut1_entry_to_c).collect();
        write_list(OP, &rows, out, len, out_written, out_required)
    })
}

/// Time scales with stated tables. NULL tables are the built-in ones.
unsafe fn resolve(
    fn_name: &str,
    tables: *const SidereonTimeTables,
    (out, out_degraded): (*mut SidereonTimeScales, *mut u32),
    build: impl FnOnce(TimeTables<'_>) -> Result<Validated<CoreTimeScales>, SidereonStatus>,
) -> SidereonStatus {
    engine_error_operation_boundary(fn_name, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, fn_name, "out"));
        let tables = tables
            .as_ref()
            .map_or_else(TimeTables::embedded, SidereonTimeTables::tables);
        let found = c_try!(build(tables));
        *out = SidereonTimeScales::from_core(&found.value);
        write_degraded(out_degraded, found.degraded);
        SidereonStatus::Ok
    })
}

/// Resolve the time scales of a civil date and time in a stated scale, a
/// SidereonTimeScale. NULL tables take the built-in tables. With permissive_ut1 false an
/// instant outside the UT1 table is refused; with true it takes the long-term UT1.
/// `*out_degraded`, which may be NULL, is the SidereonUt1Degradation of the instant.
///
/// Safety: tables is NULL or a live handle; out points to a SidereonTimeScales;
/// out_degraded is NULL or writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_timescales_from_scale_with_tables(
    scale: u32,
    civil: SidereonClockCivilEpoch,
    tables: *const SidereonTimeTables,
    permissive_ut1: bool,
    out: *mut SidereonTimeScales,
    out_degraded: *mut u32,
) -> SidereonStatus {
    const OP: &str = "sidereon_timescales_from_scale_with_tables";
    clear_outputs!([out, out_degraded], [tables]);
    resolve(OP, tables, (out, out_degraded), |tables| {
        CoreTimeScales::from_scale_validated_with_tables(
            time_scale_from_c_code(OP, "scale", scale)?,
            civil.year,
            i32::from(civil.month),
            i32::from(civil.day),
            i32::from(civil.hour),
            i32::from(civil.minute),
            civil.second,
            ut1_mode(permissive_ut1),
            tables,
        )
        .map_err(|error| map_time_coverage_error(OP, error))
    })
}

/// Resolve the time scales of an instant. tables, permissive_ut1 and out_degraded are those
/// of sidereon_timescales_from_scale_with_tables.
///
/// Safety: instant points to a SidereonClockEpoch; tables is NULL or a live handle; out
/// points to a SidereonTimeScales; out_degraded is NULL or writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_timescales_from_instant_with_tables(
    instant: *const SidereonClockEpoch,
    tables: *const SidereonTimeTables,
    permissive_ut1: bool,
    out: *mut SidereonTimeScales,
    out_degraded: *mut u32,
) -> SidereonStatus {
    const OP: &str = "sidereon_timescales_from_instant_with_tables";
    clear_outputs!([out, out_degraded], [instant, tables]);
    resolve(OP, tables, (out, out_degraded), |tables| {
        let instant = require_ref(instant, OP, "instant")?;
        let instant = clock_epoch_from_c(OP, "instant", instant)?;
        core_time::CalendarDateTime::from_instant(instant)
            .map_err(|error| crate::time_convert::refuse(OP, error))?
            .to_time_scales_validated_with_tables(ut1_mode(permissive_ut1), tables)
            .map_err(|error| map_time_coverage_error(OP, error))
    })
}

/// Resolve the time scales of a UTC time in Unix seconds and nanoseconds. tables,
/// permissive_ut1 and out_degraded are those of sidereon_timescales_from_scale_with_tables.
///
/// Safety: tables is NULL or a live handle; out points to a SidereonTimeScales;
/// out_degraded is NULL or writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_timescales_from_utc_unix_time_with_tables(
    unix_seconds: i64,
    nanoseconds: u32,
    tables: *const SidereonTimeTables,
    permissive_ut1: bool,
    out: *mut SidereonTimeScales,
    out_degraded: *mut u32,
) -> SidereonStatus {
    const OP: &str = "sidereon_timescales_from_utc_unix_time_with_tables";
    clear_outputs!([out, out_degraded], [tables]);
    resolve(OP, tables, (out, out_degraded), |tables| {
        CoreTimeScales::from_utc_unix_nanoseconds_validated_with_tables(
            host_time_nanoseconds(unix_seconds, nanoseconds),
            ut1_mode(permissive_ut1),
            tables,
        )
        .map_err(|error| map_time_coverage_error(OP, error))
    })
}

/// Coordinate times of an instant.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SidereonCoordinateTimes {
    /// Full TCG Julian date.
    pub jd_tcg: f64,
    /// TCG day fraction relative to jd_whole of the time scales.
    pub tcg_fraction: f64,
    /// Full TCB Julian date.
    pub jd_tcb: f64,
    /// TCB day fraction relative to jd_whole of the time scales.
    pub tcb_fraction: f64,
}

/// TCG and TCB of time scales.
///
/// Safety: ts points to a SidereonTimeScales; out points to a SidereonCoordinateTimes.
#[no_mangle]
pub unsafe extern "C" fn sidereon_timescales_coordinate_times(
    ts: *const SidereonTimeScales,
    out: *mut SidereonCoordinateTimes,
) -> SidereonStatus {
    const OP: &str = "sidereon_timescales_coordinate_times";
    clear_outputs!([out], [ts]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        let ts = c_try!(c_try!(require_ref(ts, OP, "ts")).to_core(OP));
        let found = SidereonCoordinateTimes {
            jd_tcg: ts.jd_tcg(),
            tcg_fraction: ts.tcg_fraction(),
            jd_tcb: ts.jd_tcb(),
            tcb_fraction: ts.tcb_fraction(),
        };
        let values = [
            found.jd_tcg,
            found.tcg_fraction,
            found.jd_tcb,
            found.tcb_fraction,
        ];
        if values.iter().any(|value| !value.is_finite()) {
            return extra_invalid_arg(OP, "ts must be finite");
        }
        *out = found;
        SidereonStatus::Ok
    })
}

unsafe fn coordinate_jd(
    fn_name: &str,
    jd: f64,
    out: *mut f64,
    convert: fn(f64) -> f64,
) -> SidereonStatus {
    clear_outputs!([out], []);
    ffi_boundary(fn_name, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, fn_name, "out_jd"));
        let converted = convert(jd);
        if !converted.is_finite() {
            return extra_invalid_arg(fn_name, "the Julian date must be finite");
        }
        *out = converted;
        SidereonStatus::Ok
    })
}

/// Convert a Julian date in TT to TCG.
///
/// Safety: out_jd points to a double.
#[no_mangle]
pub unsafe extern "C" fn sidereon_time_tt_to_tcg_jd(
    jd_tt: f64,
    out_jd: *mut f64,
) -> SidereonStatus {
    coordinate_jd(
        "sidereon_time_tt_to_tcg_jd",
        jd_tt,
        out_jd,
        core_time::tt_to_tcg_jd,
    )
}

/// Convert a Julian date in TCG to TT.
///
/// Safety: out_jd points to a double.
#[no_mangle]
pub unsafe extern "C" fn sidereon_time_tcg_to_tt_jd(
    jd_tcg: f64,
    out_jd: *mut f64,
) -> SidereonStatus {
    coordinate_jd(
        "sidereon_time_tcg_to_tt_jd",
        jd_tcg,
        out_jd,
        core_time::tcg_to_tt_jd,
    )
}

/// Convert a Julian date in TDB to TCB.
///
/// Safety: out_jd points to a double.
#[no_mangle]
pub unsafe extern "C" fn sidereon_time_tdb_to_tcb_jd(
    jd_tdb: f64,
    out_jd: *mut f64,
) -> SidereonStatus {
    coordinate_jd(
        "sidereon_time_tdb_to_tcb_jd",
        jd_tdb,
        out_jd,
        core_time::tdb_to_tcb_jd,
    )
}

/// Convert a Julian date in TCB to TDB.
///
/// Safety: out_jd points to a double.
#[no_mangle]
pub unsafe extern "C" fn sidereon_time_tcb_to_tdb_jd(
    jd_tcb: f64,
    out_jd: *mut f64,
) -> SidereonStatus {
    coordinate_jd(
        "sidereon_time_tcb_to_tdb_jd",
        jd_tcb,
        out_jd,
        core_time::tcb_to_tdb_jd,
    )
}

/// A computation of the caller at time scales. ts is valid during the call only.
///
/// Return 0. Any other value ends sidereon_with_ut1_validity with
/// `SIDEREON_STATUS_INVALID_ARGUMENT`; the value is in the message. The function is called
/// once, on the thread of the caller, and must not throw a C++ exception.
pub type SidereonTimeScalesFunction =
    Option<unsafe extern "C" fn(user_data: *mut c_void, ts: *const SidereonTimeScales) -> i32>;

enum ComputationError {
    Frame(FrameTransformError),
    Returned(i32),
}

impl From<FrameTransformError> for ComputationError {
    fn from(error: FrameTransformError) -> Self {
        Self::Frame(error)
    }
}

/// Run a computation at time scales with a stated rule for a UT1 from outside the table.
///
/// The functions of the frames refuse time scales whose ut1_degraded is set. With
/// permissive_ut1 true compute gets a copy that they accept, and `*out_degraded`, which may
/// be NULL, is the SidereonUt1Degradation of ts. With false such time scales are refused
/// before compute is called.
///
/// Safety: ts points to a SidereonTimeScales; compute is not NULL and follows
/// SidereonTimeScalesFunction; out_degraded is NULL or writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_with_ut1_validity(
    ts: *const SidereonTimeScales,
    permissive_ut1: bool,
    compute: SidereonTimeScalesFunction,
    user_data: *mut c_void,
    out_degraded: *mut u32,
) -> SidereonStatus {
    const OP: &str = "sidereon_with_ut1_validity";
    clear_outputs!([out_degraded], [ts]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let ts = c_try!(c_try!(require_ref(ts, OP, "ts")).to_core(OP));
        let Some(compute) = compute else {
            set_last_error(format!("{OP}: null function"));
            return SidereonStatus::NullPointer;
        };
        let found = ft::with_ut1_validity(&ts, ut1_mode(permissive_ut1), |accepted| {
            let accepted = SidereonTimeScales::from_core(accepted);
            match compute(user_data, &accepted) {
                0 => Ok(()),
                code => Err(ComputationError::Returned(code)),
            }
        });
        match found {
            Ok(found) => {
                write_degraded(out_degraded, found.degraded);
                SidereonStatus::Ok
            }
            Err(ComputationError::Frame(error)) => map_frame_transform_error(OP, error),
            Err(ComputationError::Returned(code)) => {
                extra_invalid_arg(OP, format!("compute returned {code}"))
            }
        }
    })
}
