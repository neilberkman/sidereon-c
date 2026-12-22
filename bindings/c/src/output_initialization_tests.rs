//! Outputs of refused calls. `tests/check_output_initialization.py` calls every
//! exported function with null inputs; these cases cover what it cannot see.

use super::*;
use crate::static_positioning::*;

const FILL: u8 = 0xA5;

type ErrorKind = SidereonStaticPositionErrorKind;
type Solution = *mut SidereonStaticPositionSolution;
type StaticSolve = unsafe fn(*mut ErrorKind, *mut Solution) -> SidereonStatus;

macro_rules! static_solves {
    ($($function:ident($($code:expr)?)),+ $(,)?) => {
        [$((stringify!($function), |error, solution| unsafe {
            $function(ptr::null(), ptr::null(), 0, ptr::null(), $($code,)? error, solution)
        })),+]
    };
}

const STATIC_SOLVES: [(&str, StaticSolve); 8] = static_solves![
    sidereon_solve_static_position_sp3(),
    sidereon_solve_static_position_broadcast(),
    sidereon_solve_static_position_sp3_v2(),
    sidereon_solve_static_position_broadcast_v2(),
    sidereon_solve_static_position_sp3_v3(),
    sidereon_solve_static_position_broadcast_v3(),
    sidereon_solve_static_position_sp3_v3_with_nequick_g_arithmetic(0),
    sidereon_solve_static_position_broadcast_v3_with_nequick_g_arithmetic(0),
];

#[test]
fn static_solves_write_every_output_when_the_ephemeris_is_null() {
    for (name, solve) in STATIC_SOLVES {
        let stale = ptr::NonNull::<SidereonStaticPositionSolution>::dangling().as_ptr();

        let (mut error, mut solution) = (ErrorKind::None, stale);
        let status = unsafe { solve(&mut error, &mut solution) };
        assert_eq!(status, SidereonStatus::NullPointer, "{name}");
        assert_eq!(error, ErrorKind::InvalidInput, "{name}");
        assert!(solution.is_null(), "{name}");

        let mut solution = stale;
        let status = unsafe { solve(ptr::null_mut(), &mut solution) };
        assert_eq!(status, SidereonStatus::NullPointer, "{name}");
        assert!(solution.is_null(), "{name}");

        let mut error = ErrorKind::None;
        let status = unsafe { solve(&mut error, ptr::null_mut()) };
        assert_eq!(status, SidereonStatus::NullPointer, "{name}");
        assert_eq!(error, ErrorKind::InvalidInput, "{name}");
    }
}

type StateBatch = unsafe fn(
    usize,
    *mut f64,
    *mut f64,
    *mut bool,
    *mut SidereonObservableStateElementStatus,
    *mut SidereonStatus,
) -> SidereonStatus;

macro_rules! state_batches {
    ($($function:ident $kind:ident),+ $(,)?) => {
        [$((stringify!($function), state_batches!(@$kind $function))),+]
    };
    (@each $function:ident) => {
        |count, a, b, c, d, e| unsafe {
            $function(ptr::null(), ptr::null(), ptr::null(), count, a, b, c, d, e)
        }
    };
    (@shared $function:ident) => {
        |count, a, b, c, d, e| unsafe {
            $function(ptr::null(), ptr::null(), count, 0.0, a, b, c, d, e)
        }
    };
}

const STATE_BATCHES: [(&str, StateBatch); 8] = state_batches![
    sidereon_sp3_observable_states_at_j2000_s each,
    sidereon_sp3_observable_states_at_shared_j2000_s shared,
    sidereon_broadcast_observable_states_at_j2000_s each,
    sidereon_broadcast_observable_states_at_shared_j2000_s shared,
    sidereon_precise_ephemeris_samples_observable_states_at_j2000_s each,
    sidereon_precise_ephemeris_samples_observable_states_at_shared_j2000_s shared,
    sidereon_precise_ephemeris_interpolant_observable_states_at_j2000_s each,
    sidereon_precise_ephemeris_interpolant_observable_states_at_shared_j2000_s shared,
];

#[test]
fn state_batches_mark_every_row_as_refused_when_the_source_is_null() {
    for (name, batch) in STATE_BATCHES {
        // The clock output is present in the first round and null in the second.
        for with_clocks in [true, false] {
            let mut positions = [1.0; 6];
            let mut clocks = [1.0; 2];
            let mut has_clocks = [true; 2];
            let mut elements = [SidereonObservableStateElementStatus::Valid; 2];
            let mut results = [SidereonStatus::Ok; 2];
            let clocks_out = if with_clocks {
                clocks.as_mut_ptr()
            } else {
                ptr::null_mut()
            };
            let status = unsafe {
                batch(
                    2,
                    positions.as_mut_ptr(),
                    clocks_out,
                    has_clocks.as_mut_ptr(),
                    elements.as_mut_ptr(),
                    results.as_mut_ptr(),
                )
            };
            assert_eq!(status, SidereonStatus::NullPointer, "{name}");
            assert!(positions.iter().all(|value| *value != 1.0), "{name}");
            assert_eq!(clocks == [0.0; 2], with_clocks, "{name}");
            assert_eq!(has_clocks, [false; 2], "{name}");
            assert_eq!(
                elements,
                [SidereonObservableStateElementStatus::Error; 2],
                "{name}"
            );
            assert!(
                results.iter().all(|value| *value != SidereonStatus::Ok),
                "{name}"
            );
        }
    }
}

#[test]
fn counted_arrays_are_cleared_over_their_whole_length() {
    let mut delays = [1.0; 3];
    let status =
        unsafe { sidereon_ionex_slant_delays(ptr::null(), ptr::null(), 2, delays.as_mut_ptr()) };
    assert_eq!(status, SidereonStatus::NullPointer);
    assert_eq!(delays, [0.0, 0.0, 1.0]);

    // A length that no memory can have writes nothing.
    let mut delays = [1.0; 3];
    let status = unsafe {
        sidereon_ionex_slant_delays(ptr::null(), ptr::null(), usize::MAX, delays.as_mut_ptr())
    };
    assert_ne!(status, SidereonStatus::Ok);
    assert_eq!(delays, [1.0; 3]);
}

#[test]
fn nothing_is_cleared_when_an_output_shares_memory() {
    unsafe fn clear(first: *mut u32, second: *mut u32, input: *const u32) {
        clear_outputs!([first => 2, second], [input => 2]);
    }
    let filled = u32::from_ne_bytes([FILL; 4]);
    // (first, second, input) as offsets into one block, and the cleared words.
    for (first, second, input, cleared) in [
        (0, 2, 4, &[0, 1, 2][..]),
        (0, 4, 1, &[]),
        (0, 5, 4, &[]),
        (0, 1, 4, &[]),
        (4, 0, 2, &[4, 5, 0]),
    ] {
        let mut words = [filled; 6];
        let base = words.as_mut_ptr();
        unsafe { clear(base.add(first), base.add(second), base.add(input)) };
        for (index, word) in words.iter().enumerate() {
            let expected = if cleared.contains(&index) { 0 } else { filled };
            assert_eq!(*word, expected, "{first} {second} {input}: word {index}");
        }
    }
    // The same holds for an output inside a handle that an input array names.
    let mut handles = [filled; 2];
    let base = handles.as_mut_ptr();
    let named: [*const u32; 2] = [ptr::null(), base];
    unsafe {
        let (first, second, array) = (base, base.add(1), named.as_ptr());
        clear_outputs!([first, second], [array => 2], [pointee_ranges(array, 2)]);
    }
    assert_eq!(handles, [filled; 2]);
    // Null outputs and inputs are skipped, and an output may be unaligned.
    let mut bytes = [FILL; 9];
    unsafe {
        clear(
            ptr::null_mut(),
            bytes.as_mut_ptr().add(1).cast(),
            ptr::null(),
        )
    };
    assert_eq!(bytes, [FILL, 0, 0, 0, 0, FILL, FILL, FILL, FILL]);
}
