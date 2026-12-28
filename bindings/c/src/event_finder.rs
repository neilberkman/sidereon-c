//! Crossings, extrema and state changes of a function of the caller in a window of time.

use super::*;
use crate::almanac::map_event_finder_error;
use crate::engine_error::engine_error_operation_boundary;
use crate::geometry_source::write_list;
use sidereon_core::astro::events::root::{
    bisect_crossing_by_iterations, sign_change_bracketed, try_bisect_crossing_until, RootError,
};
use sidereon_core::astro::events::{
    CrossingDirection, EventFinder, EventFinderError, ExtremumKind,
};
use std::cell::Cell;
use std::ffi::c_void;

/// Function of the caller that gives a number at a time.
///
/// Write the value to `out_value`, which is NaN when the function is called, and return 0.
/// Any other return value ends the call with `SIDEREON_STATUS_INVALID_ARGUMENT`; it is in
/// the message. A value that is not finite ends the call too. The function is called on
/// the thread of the caller, has to give the same answer each time and must not throw a
/// C++ exception.
pub type SidereonScalarTimeFunction =
    Option<unsafe extern "C" fn(user_data: *mut c_void, time_s: f64, out_value: *mut f64) -> i32>;

/// Function of the caller that gives a state, such as visible or not, at a time.
///
/// Write the state to `out_state`, which is false when the function is called, and return
/// 0. The rules are those of `SidereonScalarTimeFunction`.
pub type SidereonStateTimeFunction =
    Option<unsafe extern "C" fn(user_data: *mut c_void, time_s: f64, out_state: *mut bool) -> i32>;

/// Window of a search for events, in seconds of any scale that the function of the caller
/// takes, such as seconds since J2000.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SidereonEventWindow {
    /// First time.
    pub start_s: f64,
    /// Last time, not before the first.
    pub end_s: f64,
    /// Distance of the samples, above 0. Two events between two samples are not seen. A
    /// search has at most a million samples.
    pub step_s: f64,
    /// Width of the interval at which the refinement of a time ends, above 0.
    pub time_tolerance_s: f64,
}

/// Direction of a crossing.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidereonEventCrossingDirection {
    /// The value goes from below the threshold to it or above it.
    Rising = 0,
    /// The value goes below the threshold.
    Falling = 1,
}

/// Kind of an extremum.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidereonEventExtremumKind {
    /// Largest value of its neighbourhood.
    Maximum = 0,
    /// Smallest value of its neighbourhood.
    Minimum = 1,
}

/// Crossing of a threshold.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SidereonEventCrossing {
    /// Time, seconds.
    pub time_s: f64,
    /// Value of the function at that time.
    pub value: f64,
    /// Direction of the crossing.
    pub direction: SidereonEventCrossingDirection,
}

/// Local maximum or minimum.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SidereonEventExtremum {
    /// Time, seconds.
    pub time_s: f64,
    /// Value of the function at that time.
    pub value: f64,
    /// Maximum or minimum.
    pub kind: SidereonEventExtremumKind,
}

/// Change of a state.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SidereonEventStateChange {
    /// Time of the change, seconds.
    pub time_s: f64,
    /// State before it.
    pub previous_state: bool,
    /// State after it.
    pub next_state: bool,
}

/// A function of the caller with its first return value that is not zero.
struct Called<F> {
    function: F,
    user_data: *mut c_void,
    returned: Cell<i32>,
}

impl<F: Copy> Called<F> {
    fn new(op: &str, function: Option<F>, user_data: *mut c_void) -> Result<Self, SidereonStatus> {
        let function = function.ok_or_else(|| {
            set_last_error(format!("{op}: null function"));
            SidereonStatus::NullPointer
        })?;
        Ok(Self {
            function,
            user_data,
            returned: Cell::new(0),
        })
    }

    /// The value that `call` writes over `start`, or `start` after a return value that is
    /// not zero. The function is not called again then.
    fn value<T: Copy>(&self, start: T, call: impl FnOnce(F, *mut c_void, *mut T) -> i32) -> T {
        if self.returned.get() != 0 {
            return start;
        }
        let mut value = start;
        self.returned
            .set(call(self.function, self.user_data, &mut value));
        if self.returned.get() == 0 {
            value
        } else {
            start
        }
    }

    /// The status of a call whose function gave up, or the result of the engine.
    fn checked<T>(
        &self,
        op: &str,
        result: Result<T, EventFinderError>,
    ) -> Result<T, SidereonStatus> {
        match self.returned.get() {
            0 => result.map_err(|error| map_event_finder_error(op, error)),
            code => Err(extra_invalid_arg(op, format!("function returned {code}"))),
        }
    }
}

type ScalarFunction = unsafe extern "C" fn(*mut c_void, f64, *mut f64) -> i32;
type StateFunction = unsafe extern "C" fn(*mut c_void, f64, *mut bool) -> i32;

impl Called<ScalarFunction> {
    fn at(&self, time_s: f64) -> f64 {
        self.value(f64::NAN, |function, user_data, out| unsafe {
            function(user_data, time_s, out)
        })
    }
}

impl Called<StateFunction> {
    fn at(&self, time_s: f64) -> bool {
        self.value(false, |function, user_data, out| unsafe {
            function(user_data, time_s, out)
        })
    }
}

unsafe fn finder(
    op: &str,
    window: *const SidereonEventWindow,
) -> Result<EventFinder, SidereonStatus> {
    let window = require_ref(window, op, "window")?;
    EventFinder::new(
        window.start_s,
        window.end_s,
        window.step_s,
        window.time_tolerance_s,
    )
    .map_err(|error| map_event_finder_error(op, error))
}

/// Find the times at which a function of the caller crosses a threshold. Output uses the
/// variable-length contract documented in the header; every call runs the search, the one
/// that asks for the number of rows too.
///
/// Safety: function is not NULL and follows SidereonScalarTimeFunction; window points to a
/// SidereonEventWindow; out points to len rows or is NULL when len is 0; out_written and
/// out_required are writable.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_event_find_crossings(
    function: SidereonScalarTimeFunction,
    user_data: *mut c_void,
    window: *const SidereonEventWindow,
    threshold: f64,
    out: *mut SidereonEventCrossing,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_event_find_crossings";
    clear_outputs!([out_written, out_required; out => len], [window]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let finder = c_try!(finder(OP, window));
        let called = c_try!(Called::new(OP, function, user_data));
        let found = finder.find_crossings(|time_s| called.at(time_s), threshold);
        let rows: Vec<_> = c_try!(called.checked(OP, found))
            .into_iter()
            .map(|event| SidereonEventCrossing {
                time_s: event.time_seconds,
                value: event.value,
                direction: match event.direction {
                    CrossingDirection::Rising => SidereonEventCrossingDirection::Rising,
                    CrossingDirection::Falling => SidereonEventCrossingDirection::Falling,
                },
            })
            .collect();
        write_list(OP, &rows, out, len, out_written, out_required)
    })
}

/// Find the local maxima and minima of a function of the caller. The ends of the window
/// are none. Output as sidereon_event_find_crossings.
///
/// Safety: as sidereon_event_find_crossings.
#[no_mangle]
pub unsafe extern "C" fn sidereon_event_find_extrema(
    function: SidereonScalarTimeFunction,
    user_data: *mut c_void,
    window: *const SidereonEventWindow,
    out: *mut SidereonEventExtremum,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_event_find_extrema";
    clear_outputs!([out_written, out_required; out => len], [window]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let finder = c_try!(finder(OP, window));
        let called = c_try!(Called::new(OP, function, user_data));
        let found = finder.find_extrema(|time_s| called.at(time_s));
        let rows: Vec<_> = c_try!(called.checked(OP, found))
            .into_iter()
            .map(|event| SidereonEventExtremum {
                time_s: event.time_seconds,
                value: event.value,
                kind: match event.kind {
                    ExtremumKind::Maximum => SidereonEventExtremumKind::Maximum,
                    ExtremumKind::Minimum => SidereonEventExtremumKind::Minimum,
                },
            })
            .collect();
        write_list(OP, &rows, out, len, out_written, out_required)
    })
}

/// Find the times at which a state of the caller changes. Output as
/// sidereon_event_find_crossings.
///
/// Safety: function is not NULL and follows SidereonStateTimeFunction; the rest as
/// sidereon_event_find_crossings.
#[no_mangle]
pub unsafe extern "C" fn sidereon_event_find_state_changes(
    function: SidereonStateTimeFunction,
    user_data: *mut c_void,
    window: *const SidereonEventWindow,
    out: *mut SidereonEventStateChange,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_event_find_state_changes";
    clear_outputs!([out_written, out_required; out => len], [window]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let finder = c_try!(finder(OP, window));
        let called = c_try!(Called::new(OP, function, user_data));
        let found = finder.find_state_changes(|time_s| called.at(time_s));
        let rows: Vec<_> = c_try!(called.checked(OP, found))
            .into_iter()
            .map(|event| SidereonEventStateChange {
                time_s: event.time_seconds,
                previous_state: event.previous_state,
                next_state: event.next_state,
            })
            .collect();
        write_list(OP, &rows, out, len, out_written, out_required)
    })
}

/// State whether two values lie on opposite sides of zero, so that a zero lies between
/// their times. Zero counts as positive. Values that are not finite are refused.
///
/// Safety: out is writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_event_sign_change_bracketed(
    low_value: f64,
    high_value: f64,
    out: *mut bool,
) -> SidereonStatus {
    const OP: &str = "sidereon_event_sign_change_bracketed";
    clear_outputs!([out], []);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        *out = c_try!(
            sign_change_bracketed(low_value, high_value).map_err(|error| {
                map_event_finder_error(OP, finder_error(error, |never| match never {}))
            })
        );
        SidereonStatus::Ok
    })
}

fn finder_error<E>(
    error: RootError<E>,
    predicate: impl FnOnce(E) -> EventFinderError,
) -> EventFinderError {
    match error {
        RootError::InvalidInput { field, reason } => {
            EventFinderError::InvalidInput { field, reason }
        }
        RootError::Predicate(error) => predicate(error),
    }
}

fn finite_input(value: f64, field: &'static str) -> Result<f64, EventFinderError> {
    if value.is_finite() {
        Ok(value)
    } else {
        Err(EventFinderError::InvalidInput {
            field,
            reason: "not finite",
        })
    }
}

fn midpoint(low: f64, high: f64) -> f64 {
    (low + high) * 0.5
}

/// Refine the time of a zero by bisection until the interval is no wider than
/// time_tolerance_s, and give its middle.
///
/// The values at low_s and high_s have to lie on opposite sides of zero, see
/// sidereon_event_sign_change_bracketed. This is not checked: without a zero between them
/// the result is a time next to one of the ends. A tolerance of 0 ends at neighbouring
/// binary numbers.
///
/// Safety: function is not NULL and follows SidereonScalarTimeFunction; out_time_s is
/// writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_event_bisect(
    function: SidereonScalarTimeFunction,
    user_data: *mut c_void,
    low_s: f64,
    high_s: f64,
    time_tolerance_s: f64,
    out_time_s: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_event_bisect";
    clear_outputs!([out_time_s], []);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_time_s, OP, "out_time_s"));
        let called = c_try!(Called::new(OP, function, user_data));
        let input = || {
            finite_input(low_s, "low_s")?;
            finite_input(high_s, "high_s")?;
            if finite_input(time_tolerance_s, "time_tolerance_s")? < 0.0 {
                return Err(EventFinderError::InvalidInput {
                    field: "time_tolerance_s",
                    reason: "negative",
                });
            }
            Ok(())
        };
        c_try!(input().map_err(|error| map_event_finder_error(OP, error)));
        let found = try_bisect_crossing_until(
            low_s,
            high_s,
            |time_s| finite_input(called.at(time_s), "value"),
            midpoint,
            |low, high| (high - low).abs() <= time_tolerance_s,
        )
        .map_err(|error| finder_error(error, |error| error));
        *out = c_try!(called.checked(OP, found));
        SidereonStatus::Ok
    })
}

/// Refine the time of a zero as sidereon_event_bisect by a number of halvings.
///
/// Safety: as sidereon_event_bisect.
#[no_mangle]
pub unsafe extern "C" fn sidereon_event_bisect_iterations(
    function: SidereonScalarTimeFunction,
    user_data: *mut c_void,
    low_s: f64,
    high_s: f64,
    iterations: usize,
    out_time_s: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_event_bisect_iterations";
    clear_outputs!([out_time_s], []);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_time_s, OP, "out_time_s"));
        let called = c_try!(Called::new(OP, function, user_data));
        c_try!(finite_input(low_s, "low_s")
            .and_then(|_| finite_input(high_s, "high_s"))
            .map_err(|error| map_event_finder_error(OP, error)));
        let found = bisect_crossing_by_iterations(
            low_s,
            high_s,
            iterations,
            |time_s| called.at(time_s),
            midpoint,
        )
        .map_err(|error| finder_error(error, |never| match never {}));
        *out = c_try!(called.checked(OP, found));
        SidereonStatus::Ok
    })
}
