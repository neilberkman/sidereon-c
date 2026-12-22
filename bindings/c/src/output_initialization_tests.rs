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

/// These calls read every input before they write the output, so the output may
/// lie in the memory of an input, as in 4.6.0 for the first two.
#[test]
fn accepted_calls_work_in_place() {
    use crate::data_distribution::*;
    use crate::ephemeris_source::*;
    use crate::geodesic::*;

    // The analysis center and the sampling are read from the identity that is written.
    unsafe {
        let mut id: SidereonProductIdentity = std::mem::zeroed();
        let sp3 = SidereonProductFamily::Sp3 as u32;
        let no_text = ptr::null();
        let status = sidereon_data_product_identity(
            c"esa".as_ptr(),
            sp3,
            2026,
            7,
            16,
            no_text,
            no_text,
            &mut id,
        );
        assert_eq!(status, SidereonStatus::Ok);
        let place = ptr::addr_of_mut!(id);
        let status = sidereon_data_product_identity(
            ptr::addr_of!((*place).analysis_center).cast(),
            (*place).family,
            (*place).year,
            (*place).month,
            17,
            ptr::addr_of!((*place).sample).cast(),
            no_text,
            place,
        );
        assert_eq!(status, SidereonStatus::Ok);
        let name = CStr::from_ptr(ptr::addr_of!((*place).official_filename).cast());
        assert_eq!(name, c"ESA0MGNFIN_20261980000_01D_05M_ORB.SP3");
    }

    // The satellite is read from the source reference that is written.
    unsafe {
        let nav = include_bytes!("../tests/fixtures/nav/ESBC00DNK_R_20201770000_01D_MN.rnx");
        let mut broadcast = ptr::null_mut();
        let status = crate::broadcast::sidereon_broadcast_ephemeris_parse_nav(
            nav.as_ptr(),
            nav.len(),
            &mut broadcast,
        );
        assert_eq!(status, SidereonStatus::Ok);
        let mut store = ptr::null_mut();
        assert_eq!(
            crate::sbas::sidereon_sbas_store_new(&mut store),
            SidereonStatus::Ok
        );
        let mut source: SidereonEphemerisSourceRef = std::mem::zeroed();
        let place = ptr::addr_of_mut!(source);
        for satellite in [
            c"S20".as_ptr(),
            ptr::addr_of!((*place).sbas_geo_sat.bytes).cast(),
        ] {
            let status = sidereon_ephemeris_source_ref_sbas(broadcast, store, satellite, 0, place);
            assert_eq!(status, SidereonStatus::Ok);
            let written = CStr::from_ptr(ptr::addr_of!((*place).sbas_geo_sat.bytes).cast());
            assert_eq!(written, c"S20");
        }
        crate::sbas::sidereon_sbas_store_free(store);
        crate::broadcast::sidereon_broadcast_ephemeris_free(broadcast);
    }

    // The vertices are named by a structure that is passed by value.
    unsafe {
        let ring = [[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]];
        let measure = |vertices: *const [f64; 2], out| {
            let exterior = SidereonGeodesicRing {
                vertices_deg: vertices,
                count: 4,
            };
            sidereon_geodesic_polygon_with_holes_area_perimeter(
                ptr::null(),
                exterior,
                ptr::null(),
                0,
                ptr::null(),
                out,
            )
        };
        let mut expected: SidereonGeodesicPolygonWithHolesResult = std::mem::zeroed();
        assert_eq!(measure(ring.as_ptr(), &mut expected), SidereonStatus::Ok);
        assert!(expected.perimeter_m > 4.0e5);
        let mut memory = ring;
        let place = memory.as_mut_ptr();
        assert_eq!(measure(place, place.cast()), SidereonStatus::Ok);
        let written = ptr::read(place.cast::<SidereonGeodesicPolygonWithHolesResult>());
        assert_eq!(written.area_m2, expected.area_m2);
        assert_eq!(written.perimeter_m, expected.perimeter_m);
    }
}

#[test]
fn an_accepted_call_leaves_the_rest_of_a_larger_buffer() {
    use crate::almanac::*;
    use crate::broadcast::*;

    type Batch =
        unsafe extern "C" fn(*const i64, usize, *mut f64, usize, *mut f64, usize) -> SidereonStatus;
    let batches: [Batch; 2] = [sidereon_sun_moon_eci_batch, sidereon_sun_moon_ecef_batch];
    for batch in batches {
        let epochs = [1_600_000_000_000_000_i64];
        let (mut sun, mut moon) = ([1.0; 6], [1.0; 5]);
        let status = unsafe {
            batch(
                epochs.as_ptr(),
                1,
                sun.as_mut_ptr(),
                6,
                moon.as_mut_ptr(),
                5,
            )
        };
        assert_eq!(status, SidereonStatus::Ok);
        assert!(sun[..3].iter().chain(&moon[..3]).all(|value| *value != 1.0));
        assert!(sun[3..].iter().chain(&moon[3..]).all(|value| *value == 1.0));
    }

    const LENGTH: usize = SIDEREON_LNAV_SUBFRAME_LENGTH;
    let mut subframes = [[FILL; LENGTH + 4]; 3];
    let [first, second, third] = &mut subframes;
    let status = unsafe {
        sidereon_lnav_encode(
            &std::mem::zeroed(),
            &std::mem::zeroed(),
            first.as_mut_ptr(),
            second.as_mut_ptr(),
            third.as_mut_ptr(),
            LENGTH + 4,
        )
    };
    assert_eq!(status, SidereonStatus::Ok);
    for subframe in subframes {
        assert!(subframe[..LENGTH].iter().all(|bit| *bit <= 1));
        assert_eq!(subframe[LENGTH..], [FILL; 4]);
    }
}

#[test]
fn a_text_counts_as_an_input_up_to_its_end() {
    let text = [b'G' as c_char, b'0' as c_char, b'1' as c_char, 0, 5, 5];
    let start = text.as_ptr();
    let held = |limit| unsafe { text_ranges(limit, [start, ptr::null()]) };
    assert_eq!(held(16)[0], byte_range(start, 4));
    assert_eq!(held(2)[0], byte_range(start, 2));
}
