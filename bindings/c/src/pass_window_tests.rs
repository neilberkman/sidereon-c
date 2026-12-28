//! Pass searches over windows without a pass and for satellites without a state.

use super::*;
use crate::engine_error::snapshot_engine_error_for_test;
use crate::satellite::*;
use crate::tle::*;
use std::ffi::CString;

const LINE2: &str = "2 25544  51.6414 295.8524 0003435 262.6267 204.2868 15.54005638121106";
/// 2018-07-03 00:00 UTC, near the epoch of the elements.
const START_US: i64 = 1_530_576_000_000_000;
/// 2018-07-04 00:00 UTC.
const NEXT_DAY_US: i64 = 1_530_662_400_000_000;
/// 2018-09-01 and 2018-09-02 00:00 UTC, 60 and 61 days after the start.
const LATER_DAY_US: (i64, i64) = (1_535_760_000_000_000, 1_535_846_400_000_000);

/// The first line with a stated drag term. A large one ends the orbit in days.
fn line1(bstar: &str) -> String {
    let body = format!("1 25544U 98067A   18184.80969102  .00001614  00000-0 {bstar} 0  999");
    let sum: u32 = body
        .chars()
        .map(|c| c.to_digit(10).unwrap_or(u32::from(c == '-')))
        .sum();
    format!("{body}{}", sum % 10)
}

struct Lines([CString; 4]);

impl Lines {
    /// A satellite in orbit and one that has come down before `START_US` + 60 days.
    fn new() -> Self {
        Self(
            [
                line1(" 31745-4"),
                LINE2.into(),
                line1(" 99999-1"),
                LINE2.into(),
            ]
            .map(|line| CString::new(line).unwrap()),
        )
    }

    fn pairs(&self) -> [SidereonTlePair; 2] {
        [0, 2].map(|i| SidereonTlePair {
            line1: self.0[i].as_ptr(),
            line2: self.0[i + 1].as_ptr(),
        })
    }

    fn load(&self) -> [*mut SidereonTle; 2] {
        self.pairs().map(|pair| {
            let mut tle = ptr::null_mut();
            let mode = SidereonTleOpsMode::Improved as u32;
            let status = unsafe { sidereon_tle_load(pair.line1, pair.line2, mode, &mut tle) };
            assert_eq!(status, SidereonStatus::Ok);
            tle
        })
    }
}

fn station() -> SidereonGroundStation {
    SidereonGroundStation {
        latitude_deg: 37.7749,
        longitude_deg: -122.4194,
        altitude_m: 15.0,
    }
}

/// The error of the last call: its `field`.
fn refused_field() -> String {
    let (_, payload) = snapshot_engine_error_for_test().expect("an engine error");
    let payload: serde_json::Value = serde_json::from_str(&payload).unwrap();
    assert_eq!(payload["error"]["kind"], "invalid_input");
    payload["error"]["fields"]["field"].as_str().unwrap().into()
}

/// The error payload of one satellite of a batch.
fn batch_error(batch: *const SidereonTleBatchExactPasses, index: usize) -> serde_json::Value {
    let (mut written, mut required) = (0, 0);
    let mut copy = |out, len| unsafe {
        sidereon_tle_batch_exact_passes_error_payload(
            batch,
            index,
            out,
            len,
            &mut written,
            &mut required,
        );
        required
    };
    let mut bytes = vec![0; copy(ptr::null_mut(), 0)];
    assert_eq!(copy(bytes.as_mut_ptr(), bytes.len()), bytes.len());
    serde_json::from_slice(&bytes).expect("a payload")
}

/// The status and the number of passes of each search for one satellite.
fn single_searches(tle: *const SidereonTle, start: i64, end: i64) -> Vec<(SidereonStatus, usize)> {
    let mut results = Vec::new();
    unsafe {
        let mut list = ptr::null_mut();
        let status = sidereon_tle_find_passes(tle, &station(), start, end, ptr::null(), &mut list);
        let mut count = 0;
        if status == SidereonStatus::Ok {
            sidereon_pass_list_count(list, &mut count);
        } else {
            assert!(list.is_null());
        }
        sidereon_pass_list_free(list);
        results.push((status, count));

        for with_validity in [false, true] {
            let mut list = ptr::null_mut();
            let status = if with_validity {
                sidereon_tle_find_exact_passes_with_validity(
                    tle,
                    &station(),
                    start,
                    end,
                    ptr::null(),
                    &mut list,
                )
            } else {
                sidereon_tle_find_exact_passes(tle, &station(), start, end, ptr::null(), &mut list)
            };
            let mut count = 0;
            if status == SidereonStatus::Ok {
                sidereon_exact_pass_list_count(list, &mut count);
            } else {
                assert!(list.is_null());
            }
            sidereon_exact_pass_list_free(list);
            results.push((status, count));
        }
    }
    results
}

fn batch(
    pairs: &[SidereonTlePair],
    station: &SidereonGroundStation,
    start: i64,
    end: i64,
    parallel: bool,
) -> (SidereonStatus, *mut SidereonTleBatchExactPasses) {
    let mut batch = ptr::null_mut();
    let status = unsafe {
        sidereon_tle_batch_find_exact_passes(
            pairs.as_ptr(),
            pairs.len(),
            station,
            start,
            end,
            SidereonTleOpsMode::Improved as u32,
            parallel,
            ptr::null(),
            &mut batch,
        )
    };
    (status, batch)
}

fn pass_count(batch: *const SidereonTleBatchExactPasses, index: usize) -> (SidereonStatus, usize) {
    let mut count = usize::MAX;
    let status = unsafe { sidereon_tle_batch_exact_passes_pass_count(batch, index, &mut count) };
    (status, count)
}

#[test]
fn a_window_that_ends_before_it_starts_is_refused() {
    let lines = Lines::new();
    let tles = lines.load();
    let (start, end) = (START_US, START_US - 1);
    for (status, _) in single_searches(tles[0], start, end) {
        assert_eq!(status, SidereonStatus::InvalidArgument);
        assert_eq!(refused_field(), "end_time");
    }
    for parallel in [false, true] {
        let (status, batch) = batch(&lines.pairs(), &station(), start, end, parallel);
        assert_eq!(status, SidereonStatus::InvalidArgument);
        assert!(batch.is_null());
        assert_eq!(refused_field(), "end_time");
    }
    unsafe {
        let mut fleet = ptr::null_mut();
        let tle_refs = tles.map(|tle| tle as *const SidereonTle);
        let status = sidereon_satellite_constellation_build(tle_refs.as_ptr(), 2, &mut fleet);
        assert_eq!(status, SidereonStatus::Ok);
        let mut passes = ptr::null_mut();
        let status = sidereon_satellite_constellation_passes(
            fleet,
            &station(),
            start,
            end,
            ptr::null(),
            &mut passes,
        );
        assert_eq!(status, SidereonStatus::InvalidArgument);
        assert!(passes.is_null());
        assert_eq!(refused_field(), "end_time");
        let mut passes = ptr::null_mut();
        let status = sidereon_satellite_constellation_exact_passes(
            fleet,
            &station(),
            start,
            end,
            ptr::null(),
            &mut passes,
        );
        assert_eq!(status, SidereonStatus::InvalidArgument);
        assert!(passes.is_null());
        assert_eq!(refused_field(), "end_time");
        sidereon_satellite_constellation_free(fleet);
        for tle in tles {
            sidereon_tle_free(tle);
        }
    }
}

#[test]
fn a_batch_without_satellites_refuses_a_window_that_ends_before_it_starts() {
    for parallel in [false, true] {
        let (status, refused) = batch(&[], &station(), START_US, START_US - 1, parallel);
        assert_eq!(status, SidereonStatus::InvalidArgument);
        assert!(refused.is_null());
        assert_eq!(refused_field(), "end_time");
        let (status, empty) = batch(&[], &station(), START_US, START_US, parallel);
        assert_eq!(status, SidereonStatus::Ok);
        unsafe { sidereon_tle_batch_exact_passes_free(empty) };
    }
}

#[test]
fn lines_without_a_valid_tle_leave_the_other_satellites_their_passes() {
    let lines = Lines::new();
    let [orbiting, _] = lines.pairs();
    let still =
        CString::new("2 25544  51.6414 295.8524 0003435 262.6267 204.2868  0.00000000121109")
            .unwrap();
    let wrong_checksum =
        CString::new("2 25544  51.6414 295.8524 0003435 262.6267 204.2868 15.54005638121107")
            .unwrap();
    let no_tle = CString::new("no element set").unwrap();
    let with_line2 = |line2: &CString| SidereonTlePair {
        line1: orbiting.line1,
        line2: line2.as_ptr(),
    };
    let pairs = [
        with_line2(&still),
        orbiting,
        with_line2(&wrong_checksum),
        with_line2(&no_tle),
        orbiting,
    ];
    let (_, alone) = batch(&[orbiting], &station(), START_US, NEXT_DAY_US, false);
    let passes = pass_count(alone, 0);
    assert!(passes.1 > 0);
    for parallel in [false, true] {
        let (status, found) = batch(&pairs, &station(), START_US, NEXT_DAY_US, parallel);
        assert_eq!(status, SidereonStatus::Ok);
        for index in [1, 4] {
            assert_eq!(pass_count(found, index), passes);
        }
        for (index, field) in [
            (0, "element.mean_motion_rev_per_day"),
            (2, "elements"),
            (3, "elements"),
        ] {
            assert_eq!(
                pass_count(found, index),
                (SidereonStatus::InvalidArgument, 0)
            );
            let error = batch_error(found, index);
            assert_eq!(error["kind"], "invalid_input");
            assert_eq!(error["fields"]["field"], field, "{error}");
            assert!(error["fields"]["sgp4_code"].is_null());
        }
        assert_eq!(batch_error(found, 0)["fields"]["reason"], "not positive");
        unsafe { sidereon_tle_batch_exact_passes_free(found) };
    }
    unsafe { sidereon_tle_batch_exact_passes_free(alone) };

    let missing = SidereonTlePair {
        line1: orbiting.line1,
        line2: ptr::null(),
    };
    let (status, refused) = batch(
        &[orbiting, missing],
        &station(),
        START_US,
        NEXT_DAY_US,
        false,
    );
    assert_eq!(status, SidereonStatus::NullPointer);
    assert!(refused.is_null());
}

#[test]
fn a_window_with_equal_ends_holds_no_pass() {
    let lines = Lines::new();
    let tles = lines.load();
    for result in single_searches(tles[0], START_US, START_US) {
        assert_eq!(result, (SidereonStatus::Ok, 0));
    }
    let (status, batch) = batch(&lines.pairs()[..1], &station(), START_US, START_US, false);
    assert_eq!(status, SidereonStatus::Ok);
    assert_eq!(pass_count(batch, 0), (SidereonStatus::Ok, 0));
    unsafe {
        sidereon_tle_batch_exact_passes_free(batch);
        let mut fleet = ptr::null_mut();
        let tle_refs = [tles[0] as *const SidereonTle];
        let status = sidereon_satellite_constellation_build(tle_refs.as_ptr(), 1, &mut fleet);
        assert_eq!(status, SidereonStatus::Ok);
        let mut passes = ptr::null_mut();
        let status = sidereon_satellite_constellation_passes(
            fleet,
            &station(),
            START_US,
            START_US,
            ptr::null(),
            &mut passes,
        );
        assert_eq!(status, SidereonStatus::Ok);
        let mut count = 1;
        sidereon_satellite_constellation_passes_count(passes, &mut count);
        assert_eq!(count, 0);
        sidereon_satellite_constellation_passes_free(passes);
        sidereon_satellite_constellation_free(fleet);
        for tle in tles {
            sidereon_tle_free(tle);
        }
    }
}

#[test]
fn a_satellite_without_a_state_is_an_error_and_leaves_the_others_their_passes() {
    let lines = Lines::new();
    let tles = lines.load();
    let (start, end) = LATER_DAY_US;
    let in_orbit = single_searches(tles[0], start, end);
    assert!(in_orbit
        .iter()
        .all(|(status, count)| *status == SidereonStatus::Ok && *count > 0));
    for (status, _) in single_searches(tles[1], start, end) {
        assert_eq!(status, SidereonStatus::InvalidArgument);
        assert_eq!(refused_field(), "elements");
    }

    let payload = |copy: &dyn Fn(*mut u8, usize, *mut usize, *mut usize) -> SidereonStatus| {
        let (mut written, mut required) = (0, 0);
        let status = copy(ptr::null_mut(), 0, &mut written, &mut required);
        assert_eq!(status, SidereonStatus::Ok);
        let mut bytes = vec![0; required];
        let status = copy(bytes.as_mut_ptr(), required, &mut written, &mut required);
        assert_eq!((status, written), (SidereonStatus::Ok, required));
        serde_json::from_slice::<serde_json::Value>(&bytes).unwrap()
    };
    for parallel in [false, true] {
        let (status, batch) = batch(&lines.pairs(), &station(), start, end, parallel);
        assert_eq!(status, SidereonStatus::Ok);
        assert_eq!(pass_count(batch, 0), (SidereonStatus::Ok, in_orbit[1].1));
        assert_eq!(pass_count(batch, 1), (SidereonStatus::InvalidArgument, 0));
        let (mut degraded, mut written, mut required) = (9, 9, 9);
        unsafe {
            let status = sidereon_tle_batch_exact_passes_ut1_degraded(batch, 1, &mut degraded);
            assert_eq!(status, SidereonStatus::InvalidArgument);
            let status = sidereon_tle_batch_exact_passes_values(
                batch,
                1,
                ptr::null_mut(),
                0,
                &mut written,
                &mut required,
            );
            assert_eq!((status, required), (SidereonStatus::InvalidArgument, 0));
            let status = sidereon_tle_batch_exact_passes_to_utc_passes(
                batch,
                1,
                ptr::null_mut(),
                0,
                &mut written,
                &mut required,
            );
            assert_eq!((status, required), (SidereonStatus::InvalidArgument, 0));
            let status = sidereon_tle_batch_exact_passes_error_payload(
                batch,
                0,
                ptr::null_mut(),
                0,
                &mut written,
                &mut required,
            );
            assert_eq!(status, SidereonStatus::InvalidArgument);
        }
        let error = payload(&|out, len, written, required| unsafe {
            sidereon_tle_batch_exact_passes_error_payload(batch, 1, out, len, written, required)
        });
        assert_eq!(error["kind"], "invalid_input");
        assert_eq!(error["fields"]["field"], "elements");
        assert!(error["fields"]["sgp4_code"].is_i64(), "{error}");
        unsafe { sidereon_tle_batch_exact_passes_free(batch) };
    }

    unsafe {
        let mut fleet = ptr::null_mut();
        let tle_refs = tles.map(|tle| tle as *const SidereonTle);
        let status = sidereon_satellite_constellation_build(tle_refs.as_ptr(), 2, &mut fleet);
        assert_eq!(status, SidereonStatus::Ok);
        let mut passes = ptr::null_mut();
        let status = sidereon_satellite_constellation_passes(
            fleet,
            &station(),
            start,
            end,
            ptr::null(),
            &mut passes,
        );
        assert_eq!(status, SidereonStatus::Ok);
        let mut count = 0;
        sidereon_satellite_constellation_passes_count(passes, &mut count);
        assert_eq!(count, in_orbit[0].1);
        let error = payload(&|out, len, written, required| {
            sidereon_satellite_constellation_passes_error_payload(
                passes, 1, out, len, written, required,
            )
        });
        assert_eq!(error["fields"]["field"], "elements");
        sidereon_satellite_constellation_passes_free(passes);
        sidereon_satellite_constellation_free(fleet);
        for tle in tles {
            sidereon_tle_free(tle);
        }
    }
}

#[test]
fn a_refusal_that_concerns_the_whole_batch_fails_the_call() {
    let lines = Lines::new();
    let invalid = SidereonGroundStation {
        latitude_deg: 91.0,
        ..station()
    };
    for parallel in [false, true] {
        let (status, batch) = batch(&lines.pairs(), &invalid, START_US, NEXT_DAY_US, parallel);
        assert_eq!(status, SidereonStatus::InvalidArgument);
        assert!(batch.is_null());
        assert_eq!(refused_field(), "ground_station.latitude_deg");
    }
}

#[test]
fn an_eclipse_search_with_equal_ends_finds_none() {
    let search = |start, end| {
        let mut events = [unsafe { std::mem::zeroed::<SidereonAlmanacEclipseEvent>() }; 4];
        let (mut written, mut required) = (0, 0);
        let status = unsafe {
            sidereon_almanac_lunar_solar_eclipses(
                ptr::null(),
                start,
                end,
                3600.0,
                1.0,
                events.as_mut_ptr(),
                events.len(),
                &mut written,
                &mut required,
            )
        };
        assert_eq!((status, required), (SidereonStatus::Ok, written));
        events[..written].to_vec()
    };
    // 2024-03-01 and the 50 days after it.
    let start = 1_709_251_200_000_000;
    let eclipses = search(start, start + 50 * (NEXT_DAY_US - START_US));
    assert_eq!(eclipses.len(), 2);
    for eclipse in eclipses {
        let at = eclipse.time_maximum_unix_us;
        assert!(search(at, at).is_empty());
    }
}

#[test]
fn a_line_that_is_no_text_leaves_the_other_satellites_their_passes() {
    let lines = Lines::new();
    let [orbiting, _] = lines.pairs();
    let empty = CString::default();
    let long = CString::new("2".repeat(129)).unwrap();
    let no_utf8 = CString::new([0xff; 69]).unwrap();
    let (_, alone) = batch(&[orbiting], &station(), START_US, NEXT_DAY_US, false);
    let passes = pass_count(alone, 0);
    unsafe { sidereon_tle_batch_exact_passes_free(alone) };
    assert!(passes.1 > 0);
    for (line, reason) in [
        (&empty, "is empty"),
        (&long, "is not null-terminated within 128 bytes"),
        (&no_utf8, "is not valid UTF-8"),
    ] {
        let first = SidereonTlePair {
            line1: line.as_ptr(),
            ..orbiting
        };
        let second = SidereonTlePair {
            line2: line.as_ptr(),
            ..orbiting
        };
        for parallel in [false, true] {
            let pairs = [first, orbiting, second];
            let (status, found) = batch(&pairs, &station(), START_US, NEXT_DAY_US, parallel);
            assert_eq!(status, SidereonStatus::Ok);
            assert_eq!(pass_count(found, 1), passes);
            for (index, name) in [(0, "line 1"), (2, "line 2")] {
                assert_eq!(
                    pass_count(found, index),
                    (SidereonStatus::InvalidArgument, 0)
                );
                let error = batch_error(found, index);
                assert_eq!(error["kind"], "invalid_input");
                assert_eq!(error["fields"]["field"], "elements");
                assert_eq!(error["fields"]["reason"], format!("{name} {reason}"));
                assert!(error["fields"]["sgp4_code"].is_null());
            }
            unsafe { sidereon_tle_batch_exact_passes_free(found) };
        }
        // A NULL line is an error of the call, also after a pair that holds no TLE.
        let missing = SidereonTlePair {
            line1: ptr::null(),
            ..orbiting
        };
        let (status, refused) = batch(&[first, missing], &station(), START_US, NEXT_DAY_US, false);
        assert_eq!(status, SidereonStatus::NullPointer);
        assert!(refused.is_null());
    }
}
