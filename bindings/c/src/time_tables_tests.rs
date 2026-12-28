//! Time tables of the caller, coordinate times and computations outside the UT1 table.

use super::*;
use crate::eop::*;
use crate::frame::*;
use crate::rinex_clock::*;
use crate::source_positioning_tests::last_message;
use crate::time_convert::*;
use crate::time_tables::*;
use std::ffi::c_void;
use std::mem::MaybeUninit;

const C04: &[u8] = include_bytes!("../tests/fixtures/eop/eopc04_20_excerpt.txt");
/// 2018-07-04 00:00 UTC.
const START_S: i64 = 1_530_662_400;
/// 2050-01-01 00:00 UTC, after the UT1 table.
const LATE_S: i64 = 2_524_608_000;

fn ok(status: SidereonStatus) {
    assert_eq!(status, SidereonStatus::Ok, "{}", last_message());
}

fn bits(ts: &SidereonTimeScales) -> [u64; 7] {
    [
        ts.jd_whole,
        ts.ut1_fraction,
        ts.tt_fraction,
        ts.tdb_fraction,
        ts.jd_ut1,
        ts.jd_tt,
        ts.jd_tdb,
    ]
    .map(f64::to_bits)
}

unsafe fn from_unix(
    seconds: i64,
    tables: *const SidereonTimeTables,
    permissive: bool,
) -> (SidereonStatus, SidereonTimeScales, u32) {
    let mut out = SidereonTimeScales::zeroed();
    let mut degraded = 9;
    let status = sidereon_timescales_from_utc_unix_time_with_tables(
        seconds,
        0,
        tables,
        permissive,
        &mut out,
        &mut degraded,
    );
    (status, out, degraded)
}

#[test]
fn own_entries_take_the_place_of_the_built_in_tables() {
    unsafe {
        let mut built_in = ptr::null_mut();
        ok(sidereon_time_tables_new(
            ptr::null(),
            0,
            ptr::null(),
            0,
            &mut built_in,
        ));
        let (status, expected, degraded) = from_unix(START_S, ptr::null(), false);
        ok(status);
        assert_eq!(degraded, 0);
        let (status, found, _) = from_unix(START_S, built_in, false);
        ok(status);
        assert_eq!(bits(&found), bits(&expected));

        let (mut written, mut required) = (0, 0);
        ok(sidereon_time_tables_leap_seconds(
            built_in,
            ptr::null_mut(),
            0,
            &mut written,
            &mut required,
        ));
        let mut leaps = vec![
            SidereonLeapSecondEntry {
                mjd_utc: 0,
                tai_minus_utc_s: 0.0
            };
            required
        ];
        ok(sidereon_time_tables_leap_seconds(
            built_in,
            leaps.as_mut_ptr(),
            leaps.len(),
            &mut written,
            &mut required,
        ));
        assert_eq!(leaps.last().unwrap().tai_minus_utc_s, 37.0);
        let mut info = MaybeUninit::<SidereonLeapSecondTableInfo>::uninit();
        ok(sidereon_time_tables_leap_second_info(
            built_in,
            info.as_mut_ptr(),
        ));
        let info = info.assume_init();
        assert_eq!((info.entries, info.last_mjd), (written, 57_754));
        assert!(info.source_len > 0);
        sidereon_time_tables_free(built_in);

        // Half a second is added to UT1 around the date.
        let mut own = ptr::null_mut();
        let day = 58_303;
        let ut1: Vec<_> = (day - 3..=day + 3)
            .map(|mjd_utc| SidereonUt1Entry {
                mjd_utc,
                ut1_minus_utc_s: 0.5,
            })
            .collect();
        ok(sidereon_time_tables_new(
            leaps.as_ptr(),
            leaps.len(),
            ut1.as_ptr(),
            ut1.len(),
            &mut own,
        ));
        let (status, moved, degraded) = from_unix(START_S, own, false);
        ok(status);
        assert_eq!(degraded, 0);
        assert_eq!(moved.jd_tt.to_bits(), expected.jd_tt.to_bits());
        let ut1_minus_utc = 69.184 - (moved.tt_fraction - moved.ut1_fraction) * 86_400.0;
        assert!((ut1_minus_utc - 0.5).abs() < 1.0e-6, "{ut1_minus_utc}");
        let mut coverage = MaybeUninit::<SidereonUt1CoverageInfo>::uninit();
        ok(sidereon_time_tables_ut1_coverage(
            own,
            coverage.as_mut_ptr(),
        ));
        let coverage = coverage.assume_init();
        assert_eq!(
            (coverage.first_mjd, coverage.last_mjd, coverage.source_len),
            (day - 3, day + 3, 0)
        );
        // The built-in table covers this date and the own one does not.
        let later = START_S + 1_000_000;
        ok(from_unix(later, ptr::null(), false).0);
        assert_eq!(
            from_unix(later, own, false).0,
            SidereonStatus::Ut1OutsideCoverage
        );
        let (status, _, degraded) = from_unix(later, own, true);
        ok(status);
        assert_eq!(degraded, SidereonUt1Degradation::AfterCoverage as u32);
        let mut copied = vec![ut1[0]; ut1.len()];
        ok(sidereon_time_tables_ut1_entries(
            own,
            copied.as_mut_ptr(),
            copied.len(),
            &mut written,
            &mut required,
        ));
        assert_eq!(copied, ut1);
        sidereon_time_tables_free(own);

        let mut refused = ptr::null_mut();
        assert_eq!(
            sidereon_time_tables_new(ptr::null(), 0, ut1.as_ptr(), 0, &mut refused),
            SidereonStatus::InvalidArgument
        );
        let reversed: Vec<_> = ut1.iter().rev().copied().collect();
        assert_eq!(
            sidereon_time_tables_new(
                ptr::null(),
                0,
                reversed.as_ptr(),
                reversed.len(),
                &mut refused
            ),
            SidereonStatus::InvalidArgument
        );
        assert!(refused.is_null());
    }
}

#[test]
fn tables_of_a_file_resolve_dates_and_instants() {
    let civil = SidereonClockCivilEpoch {
        year: 2026,
        month: 11,
        day: 18,
        hour: 12,
        minute: 0,
        second: 0.0,
    };
    unsafe {
        let mut file = ptr::null_mut();
        ok(sidereon_eop_file_parse(
            C04.as_ptr(),
            C04.len(),
            SidereonEopFileFormat::Eop20C04 as u32,
            &mut file,
        ));
        let utc = SidereonTimeScale::Utc as u32;
        let mut expected = SidereonTimeScales::zeroed();
        ok(sidereon_timescales_from_scale_with_eop(
            utc,
            civil,
            file,
            ptr::null(),
            ptr::null(),
            &mut expected,
        ));
        let mut tables = ptr::null_mut();
        ok(sidereon_time_tables_from_eop(
            file,
            ptr::null(),
            ptr::null(),
            &mut tables,
        ));
        let mut found = [SidereonTimeScales::zeroed(); 3];
        ok(sidereon_timescales_from_scale_with_tables(
            utc,
            civil,
            tables,
            false,
            &mut found[0],
            ptr::null_mut(),
        ));
        let seconds = 1_795_003_200;
        let mut instant = MaybeUninit::uninit();
        ok(sidereon_instant_from_utc_unix_seconds(
            utc,
            seconds,
            instant.as_mut_ptr(),
        ));
        ok(sidereon_timescales_from_instant_with_tables(
            instant.as_ptr(),
            tables,
            false,
            &mut found[1],
            ptr::null_mut(),
        ));
        let (status, scales, _) = from_unix(seconds, tables, false);
        ok(status);
        found[2] = scales;
        for found in &found {
            assert_eq!(bits(found), bits(&expected));
        }
        let mut refused = SidereonTimeScales::zeroed();
        assert_eq!(
            sidereon_timescales_from_scale_with_tables(
                999,
                civil,
                tables,
                false,
                &mut refused,
                ptr::null_mut()
            ),
            SidereonStatus::InvalidArgument
        );
        let mut again = ptr::null_mut();
        assert_eq!(
            sidereon_time_tables_from_eop(file, file, ptr::null(), &mut again),
            SidereonStatus::InvalidArgument
        );
        sidereon_time_tables_free(tables);
        sidereon_eop_file_free(file);
    }
}

#[test]
fn coordinate_times_follow_their_definitions() {
    let (_, ts, _) = unsafe { from_unix(START_S, ptr::null(), false) };
    unsafe {
        let mut times = MaybeUninit::uninit();
        ok(sidereon_timescales_coordinate_times(
            &ts,
            times.as_mut_ptr(),
        ));
        let times: SidereonCoordinateTimes = times.assume_init();
        let mut jd = [0.0; 4];
        ok(sidereon_time_tt_to_tcg_jd(ts.jd_tt, &mut jd[0]));
        ok(sidereon_time_tcg_to_tt_jd(jd[0], &mut jd[1]));
        ok(sidereon_time_tdb_to_tcb_jd(ts.jd_tdb, &mut jd[2]));
        ok(sidereon_time_tcb_to_tdb_jd(jd[2], &mut jd[3]));
        assert_eq!((jd[0], jd[2]), (times.jd_tcg, times.jd_tcb));
        assert!((jd[1] - ts.jd_tt).abs() < 1.0e-9);
        assert!((jd[3] - ts.jd_tdb).abs() < 1.0e-9);
        // Since 1977: 6.969290134e-10 of 15159 days, and 1.550519768e-8 of them.
        let ahead = [
            (times.tcg_fraction - ts.tt_fraction) * 86_400.0,
            (times.tcb_fraction - ts.tdb_fraction) * 86_400.0,
        ];
        assert!((ahead[0] - 0.9128).abs() < 1.0e-3, "{ahead:?}");
        assert!((ahead[1] - 20.31).abs() < 1.0e-2, "{ahead:?}");
        let mut refused = 9.0;
        assert_eq!(
            sidereon_time_tt_to_tcg_jd(f64::NAN, &mut refused),
            SidereonStatus::InvalidArgument
        );
        assert_eq!(refused, 0.0);
    }
}

struct Computation {
    calls: u32,
    answer: i32,
    status: SidereonStatus,
    matrix: [f64; 9],
}

unsafe extern "C" fn compute(user_data: *mut c_void, ts: *const SidereonTimeScales) -> i32 {
    let computation = &mut *user_data.cast::<Computation>();
    computation.calls += 1;
    computation.status = sidereon_frame_gcrs_to_itrs_matrix(ts, computation.matrix.as_mut_ptr());
    computation.answer
}

#[test]
fn a_computation_of_the_caller_takes_the_long_term_ut1() {
    unsafe {
        let (status, late, _) = from_unix(LATE_S, ptr::null(), true);
        ok(status);
        let mut matrix = [0.0; 9];
        assert_eq!(
            sidereon_frame_gcrs_to_itrs_matrix(&late, matrix.as_mut_ptr()),
            SidereonStatus::Ut1OutsideCoverage
        );
        let mut computation = Computation {
            calls: 0,
            answer: 0,
            status: SidereonStatus::Panic,
            matrix,
        };
        let data = (&mut computation as *mut Computation).cast::<c_void>();
        let mut degraded = 9;
        assert_eq!(
            sidereon_with_ut1_validity(&late, false, Some(compute), data, &mut degraded),
            SidereonStatus::Ut1OutsideCoverage
        );
        assert_eq!(((*data.cast::<Computation>()).calls, degraded), (0, 0));
        ok(sidereon_with_ut1_validity(
            &late,
            true,
            Some(compute),
            data,
            &mut degraded,
        ));
        let run = &mut *data.cast::<Computation>();
        assert_eq!((run.calls, run.status), (1, SidereonStatus::Ok));
        assert_eq!(degraded, SidereonUt1Degradation::AfterCoverage as u32);
        assert!(run.matrix.iter().any(|value| *value != 0.0));
        run.answer = 7;
        assert_eq!(
            sidereon_with_ut1_validity(&late, true, Some(compute), data, &mut degraded),
            SidereonStatus::InvalidArgument
        );
        assert!(last_message().contains("compute returned 7"));
        assert_eq!(
            sidereon_with_ut1_validity(&late, true, None, data, &mut degraded),
            SidereonStatus::NullPointer
        );
    }
}

#[test]
fn a_state_returns_from_teme_and_the_equator_of_date_is_a_rotation() {
    let (_, ts, _) = unsafe { from_unix(START_S, ptr::null(), false) };
    let state = [6_524.834, 6_862.875, 6_448.296, 4.901, 5.533, -1.976];
    for skyfield in [false, true] {
        let (mut gcrs, mut teme) = ([0.0; 6], [0.0; 6]);
        unsafe {
            let split = |values: *mut f64| (values, values.add(3));
            let (position, velocity) = split(gcrs.as_mut_ptr());
            ok(sidereon_frame_teme_to_gcrs(
                state.as_ptr(),
                state.as_ptr().add(3),
                &ts,
                skyfield,
                position,
                velocity,
            ));
            let (out_position, out_velocity) = split(teme.as_mut_ptr());
            ok(sidereon_frame_gcrs_to_teme(
                position,
                velocity,
                &ts,
                skyfield,
                out_position,
                out_velocity,
            ));
        }
        for (found, expected) in teme.iter().zip(state) {
            assert!((found - expected).abs() < 1.0e-8, "{found} {expected}");
        }
    }
    let mut matrix = [0.0; 9];
    ok(unsafe { sidereon_frame_gcrs_to_true_of_date_matrix(&ts, matrix.as_mut_ptr()) });
    let engine = ft::gcrs_to_true_of_date_matrix(&ts.to_core("test").unwrap()).expect("a rotation");
    assert_eq!(matrix, engine.concat().as_slice());
}
