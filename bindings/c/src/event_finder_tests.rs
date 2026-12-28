//! Events of functions of the caller, and the functions that give up.

use super::*;
use crate::event_finder::*;
use crate::source_positioning_tests::last_message;
use std::ffi::c_void;

const WINDOW: SidereonEventWindow = SidereonEventWindow {
    start_s: 0.0,
    end_s: 10.0,
    step_s: 0.5,
    time_tolerance_s: 1.0e-6,
};
const PI: f64 = std::f64::consts::PI;

#[derive(Default)]
struct Calls {
    count: usize,
    /// The call that gives up, 0 for none.
    failing: usize,
}

impl Calls {
    fn code(&mut self) -> i32 {
        self.count += 1;
        if self.count == self.failing {
            7
        } else {
            0
        }
    }
}

unsafe extern "C" fn sine(user_data: *mut c_void, time_s: f64, out: *mut f64) -> i32 {
    assert!((*out).is_nan());
    *out = time_s.sin();
    (*user_data.cast::<Calls>()).code()
}

unsafe extern "C" fn above(user_data: *mut c_void, time_s: f64, out: *mut bool) -> i32 {
    *out = time_s.sin() >= 0.0;
    (*user_data.cast::<Calls>()).code()
}

unsafe extern "C" fn silent(_: *mut c_void, _: f64, _: *mut f64) -> i32 {
    0
}

fn crossings(
    calls: &mut Calls,
    function: SidereonScalarTimeFunction,
    window: &SidereonEventWindow,
    threshold: f64,
) -> Result<Vec<SidereonEventCrossing>, SidereonStatus> {
    let mut rows = Vec::with_capacity(16);
    let (mut written, mut required) = (9, 9);
    unsafe {
        let status = sidereon_event_find_crossings(
            function,
            ptr::from_mut(calls).cast(),
            window,
            threshold,
            rows.as_mut_ptr(),
            16,
            &mut written,
            &mut required,
        );
        rows.set_len(written);
        assert_eq!(written, required);
        if status == SidereonStatus::Ok {
            Ok(rows)
        } else {
            assert_eq!(written, 0);
            Err(status)
        }
    }
}

#[test]
fn crossings_of_a_sine_are_found_with_their_direction() {
    use SidereonEventCrossingDirection::{Falling, Rising};
    let rows = crossings(&mut Calls::default(), Some(sine), &WINDOW, 0.5).unwrap();
    let expected = [
        (PI / 6.0, Rising),
        (5.0 * PI / 6.0, Falling),
        (13.0 * PI / 6.0, Rising),
        (17.0 * PI / 6.0, Falling),
    ];
    assert_eq!(rows.len(), expected.len());
    for (row, (time_s, direction)) in rows.iter().zip(expected) {
        assert!((row.time_s - time_s).abs() < 1.0e-6, "{row:?}");
        assert!((row.value - 0.5).abs() < 1.0e-6, "{row:?}");
        assert_eq!(row.direction, direction);
    }
}

#[test]
fn extrema_and_state_changes_are_found() {
    let mut calls = Calls::default();
    let user_data = ptr::from_mut(&mut calls).cast();
    let (mut written, mut required) = (0, 0);
    let mut extrema = Vec::with_capacity(8);
    let mut changes = Vec::with_capacity(8);
    unsafe {
        assert_eq!(
            sidereon_event_find_extrema(
                Some(sine),
                user_data,
                &WINDOW,
                extrema.as_mut_ptr(),
                8,
                &mut written,
                &mut required
            ),
            SidereonStatus::Ok
        );
        extrema.set_len(written);
        assert_eq!(
            sidereon_event_find_state_changes(
                Some(above),
                user_data,
                &WINDOW,
                changes.as_mut_ptr(),
                8,
                &mut written,
                &mut required
            ),
            SidereonStatus::Ok
        );
        changes.set_len(written);
    }
    use SidereonEventExtremumKind::{Maximum, Minimum};
    let kinds: Vec<_> = extrema.iter().map(|row| row.kind).collect();
    assert_eq!(kinds, [Maximum, Minimum, Maximum]);
    for (index, row) in extrema.iter().enumerate() {
        assert!(
            (row.time_s - PI * (index as f64 + 0.5)).abs() < 1.0e-5,
            "{row:?}"
        );
        assert!((row.value.abs() - 1.0).abs() < 1.0e-9);
    }
    assert_eq!(changes.len(), 3);
    for (index, row) in changes.iter().enumerate() {
        assert!((row.time_s - PI * (index as f64 + 1.0)).abs() < 1.0e-6);
        assert_eq!(row.previous_state, index % 2 == 0);
        assert_eq!(row.next_state, index % 2 == 1);
    }
}

#[test]
fn a_function_that_gives_up_ends_the_search() {
    for failing in [1, 3, 24] {
        let mut calls = Calls { count: 0, failing };
        assert_eq!(
            crossings(&mut calls, Some(sine), &WINDOW, 0.0),
            Err(SidereonStatus::InvalidArgument)
        );
        assert!(
            last_message().ends_with("function returned 7"),
            "{}",
            last_message()
        );
        assert_eq!(calls.count, failing);
    }
    // One that writes nothing leaves NaN, which is refused.
    assert_eq!(
        crossings(&mut Calls::default(), Some(silent), &WINDOW, 0.0),
        Err(SidereonStatus::InvalidArgument)
    );
    assert_eq!(
        crossings(&mut Calls::default(), None, &WINDOW, 0.0),
        Err(SidereonStatus::NullPointer)
    );
}

#[test]
fn windows_and_thresholds_are_checked() {
    let changed = [
        SidereonEventWindow {
            end_s: -1.0,
            ..WINDOW
        },
        SidereonEventWindow {
            step_s: 0.0,
            ..WINDOW
        },
        SidereonEventWindow {
            time_tolerance_s: f64::NAN,
            ..WINDOW
        },
    ];
    for window in changed {
        let mut calls = Calls::default();
        assert_eq!(
            crossings(&mut calls, Some(sine), &window, 0.0),
            Err(SidereonStatus::InvalidArgument)
        );
        assert_eq!(calls.count, 0);
    }
    assert_eq!(
        crossings(&mut Calls::default(), Some(sine), &WINDOW, f64::NAN),
        Err(SidereonStatus::InvalidArgument)
    );
}

#[test]
fn bisection_refines_a_bracketed_zero() {
    let mut calls = Calls::default();
    let user_data = ptr::from_mut(&mut calls).cast();
    let mut time_s = 0.0;
    let mut bracketed = false;
    unsafe {
        assert_eq!(
            sidereon_event_sign_change_bracketed(3.0_f64.sin(), 4.0_f64.sin(), &mut bracketed),
            SidereonStatus::Ok
        );
        assert!(bracketed);
        assert_eq!(
            sidereon_event_sign_change_bracketed(1.0, 2.0, &mut bracketed),
            SidereonStatus::Ok
        );
        assert!(!bracketed);
        assert_eq!(
            sidereon_event_sign_change_bracketed(1.0, f64::NAN, &mut bracketed),
            SidereonStatus::InvalidArgument
        );

        assert_eq!(
            sidereon_event_bisect(Some(sine), user_data, 3.0, 4.0, 1.0e-9, &mut time_s),
            SidereonStatus::Ok
        );
        assert!((time_s - PI).abs() < 1.0e-9);
        // A tolerance of zero ends too.
        assert_eq!(
            sidereon_event_bisect(Some(sine), user_data, 3.0, 4.0, 0.0, &mut time_s),
            SidereonStatus::Ok
        );
        assert!((time_s - PI).abs() < 1.0e-15);
        assert_eq!(
            sidereon_event_bisect_iterations(Some(sine), user_data, 3.0, 4.0, 10, &mut time_s),
            SidereonStatus::Ok
        );
        assert!((time_s - PI).abs() <= 2.0_f64.powi(-10));
        for (low, high, tolerance) in [
            (f64::NAN, 4.0, 1.0e-9),
            (3.0, f64::INFINITY, 1.0e-9),
            (3.0, 4.0, -1.0),
        ] {
            assert_eq!(
                sidereon_event_bisect(Some(sine), user_data, low, high, tolerance, &mut time_s),
                SidereonStatus::InvalidArgument
            );
            assert_eq!(time_s, 0.0);
        }
        calls = Calls {
            count: 0,
            failing: 2,
        };
        assert_eq!(
            sidereon_event_bisect_iterations(
                Some(sine),
                ptr::from_mut(&mut calls).cast(),
                3.0,
                4.0,
                10,
                &mut time_s
            ),
            SidereonStatus::InvalidArgument
        );
        assert_eq!(calls.count, 2);
    }
}
