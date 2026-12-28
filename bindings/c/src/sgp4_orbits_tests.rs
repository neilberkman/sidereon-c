//! Satellites without TLE lines, and instants outside the UT1 table.

use super::*;
use crate::coverage::*;
use crate::omm::SidereonOmmElementSet;
use crate::satellite::*;
use crate::sgp4_orbits::*;
use crate::source_positioning_tests::last_message;
use crate::time_convert::*;
use crate::tle::*;
use std::mem::MaybeUninit;

const LINE1: &CStr = c"1 25544U 98067A   18184.80969102  .00001614  00000-0  31745-4 0  9993";
const LINE2: &CStr = c"2 25544  51.6414 295.8524 0003435 262.6267 204.2868 15.54005638121106";
/// 2018-07-04 00:00 UTC, near the epoch of the elements.
const START_US: i64 = 1_530_662_400_000_000;
/// 2050-01-01 00:00 UTC, after the UT1 table.
const LATE_US: i64 = 2_524_608_000_000_000;
/// Length of a search, about 22 hours.
const SEARCH_US: i64 = 80_000_000_000;

fn station() -> SidereonGroundStation {
    SidereonGroundStation {
        latitude_deg: 37.7749,
        longitude_deg: -122.4194,
        altitude_m: 15.0,
    }
}

fn load() -> *mut SidereonTle {
    let mut tle = ptr::null_mut();
    let mode = SidereonTleOpsMode::Improved as u32;
    let status = unsafe { sidereon_tle_load(LINE1.as_ptr(), LINE2.as_ptr(), mode, &mut tle) };
    assert_eq!(status, SidereonStatus::Ok, "{}", last_message());
    tle
}

/// The elements of the satellite, without its lines.
fn elements() -> SidereonOmmElementSet {
    let tle = load();
    let mut satellite = ptr::null_mut();
    let mut elements = MaybeUninit::uninit();
    unsafe {
        assert_eq!(
            sidereon_sgp4_satellite_from_tle(tle, &mut satellite),
            SidereonStatus::Ok
        );
        assert_eq!(
            sidereon_sgp4_satellite_element_set(satellite, elements.as_mut_ptr()),
            SidereonStatus::Ok
        );
        sidereon_sgp4_satellite_free(satellite);
        sidereon_tle_free(tle);
        elements.assume_init()
    }
}

fn without_lines(elements: &SidereonOmmElementSet, id: *const c_char) -> *mut SidereonTle {
    let mode = SidereonTleOpsMode::Improved as u32;
    let (mut satellite, mut tle) = (ptr::null_mut(), ptr::null_mut());
    unsafe {
        assert_eq!(
            sidereon_sgp4_satellite_from_elements(elements, mode, &mut satellite),
            SidereonStatus::Ok,
            "{}",
            last_message()
        );
        assert_eq!(
            sidereon_tle_from_sgp4_satellite(satellite, id, &mut tle),
            SidereonStatus::Ok,
            "{}",
            last_message()
        );
        sidereon_sgp4_satellite_free(satellite);
    }
    tle
}

fn late_elements() -> SidereonOmmElementSet {
    let mut elements = elements();
    let mut instant = MaybeUninit::uninit();
    unsafe {
        assert_eq!(
            sidereon_instant_from_unix_microseconds(
                SidereonTimeScale::Utc as u32,
                LATE_US,
                instant.as_mut_ptr()
            ),
            SidereonStatus::Ok
        );
        assert_eq!(
            sidereon_instant_to_julian_date_split(
                instant.as_ptr(),
                &mut elements.epoch_whole,
                &mut elements.epoch_fraction
            ),
            SidereonStatus::Ok
        );
    }
    elements
}

fn pass_bits(passes: *mut SidereonPassList) -> Vec<[u64; 2]> {
    let passes = unsafe { Box::from_raw(passes) };
    passes
        .inner
        .iter()
        .map(|pass| {
            [
                pass.aos.unix_microseconds() as u64,
                pass.max_elevation_deg.to_bits(),
            ]
        })
        .collect()
}

#[test]
fn a_satellite_without_lines_has_the_passes_of_its_elements() {
    let (with, without) = (load(), without_lines(&elements(), ptr::null()));
    unsafe {
        let passes = [with, without].map(|tle| {
            let mut passes = ptr::null_mut();
            assert_eq!(
                sidereon_tle_find_passes(
                    tle,
                    &station(),
                    START_US,
                    START_US + SEARCH_US,
                    ptr::null(),
                    &mut passes
                ),
                SidereonStatus::Ok
            );
            pass_bits(passes)
        });
        assert!(!passes[0].is_empty());
        assert_eq!(passes[0], passes[1]);

        let mut lines = MaybeUninit::uninit();
        assert_eq!(
            sidereon_tle_to_lines(without, lines.as_mut_ptr()),
            SidereonStatus::InvalidArgument
        );
        assert!(last_message().contains("did not come from TLE lines"));

        // The id of a constellation: the catalog number, or the stated one.
        let named = without_lines(&elements(), c"OWN".as_ptr());
        let handles = [without.cast_const(), named.cast_const()];
        let mut fleet = ptr::null_mut();
        assert_eq!(
            sidereon_satellite_constellation_build(handles.as_ptr(), 2, &mut fleet),
            SidereonStatus::Ok
        );
        assert_eq!((*fleet).ids, ["25544", "OWN"]);
        sidereon_satellite_constellation_free(fleet);

        let unnamed = SidereonOmmElementSet {
            catalog_number_present: false,
            ..elements()
        };
        let mode = SidereonTleOpsMode::Improved as u32;
        let (mut satellite, mut tle) = (ptr::null_mut(), ptr::null_mut());
        assert_eq!(
            sidereon_sgp4_satellite_from_elements(&unnamed, mode, &mut satellite),
            SidereonStatus::Ok
        );
        assert_eq!(
            sidereon_tle_from_sgp4_satellite(satellite, ptr::null(), &mut tle),
            SidereonStatus::InvalidArgument
        );
        assert!(tle.is_null() && last_message().contains("id"));
        sidereon_sgp4_satellite_free(satellite);

        // Through a satellite handle and back the lines stay.
        assert_eq!(
            sidereon_sgp4_satellite_from_tle(with, &mut satellite),
            SidereonStatus::Ok
        );
        assert_eq!(
            sidereon_tle_from_sgp4_satellite(satellite, ptr::null(), &mut tle),
            SidereonStatus::Ok
        );
        assert_eq!((*tle).elements, (*with).elements);
        sidereon_sgp4_satellite_free(satellite);
        for handle in [tle, named, with, without] {
            sidereon_tle_free(handle);
        }
    }
}

#[test]
fn a_catalog_number_and_a_checksum_match_the_lines() {
    let mut field = [0; 6];
    for (number, text) in [
        (5, c"00005"),
        (99_999, c"99999"),
        (100_000, c"A0000"),
        (339_999, c"Z9999"),
    ] {
        let mut back = 0;
        unsafe {
            assert_eq!(
                sidereon_tle_encode_catalog_number(number, field.as_mut_ptr()),
                SidereonStatus::Ok
            );
            assert_eq!(CStr::from_ptr(field.as_ptr()), text);
            assert_eq!(
                sidereon_tle_decode_catalog_number(field.as_ptr(), &mut back),
                SidereonStatus::Ok
            );
        }
        assert_eq!(back, number);
    }
    let mut number = 1;
    let mut digit = 0;
    unsafe {
        assert_eq!(
            sidereon_tle_encode_catalog_number(340_000, field.as_mut_ptr()),
            SidereonStatus::InvalidArgument
        );
        assert_eq!(
            sidereon_tle_decode_catalog_number(c"I0000".as_ptr(), &mut number),
            SidereonStatus::InvalidArgument
        );
        assert_eq!(
            sidereon_tle_line_checksum(LINE1.as_ptr(), &mut digit),
            SidereonStatus::Ok
        );
    }
    assert_eq!((number, digit), (0, 3));
}

#[test]
fn own_elements_are_written_as_lines() {
    let tle = load();
    let mut elements = MaybeUninit::uninit();
    let mut lines = MaybeUninit::<SidereonTleLines>::uninit();
    let text = |line: &SidereonTleLine| unsafe { CStr::from_ptr(line.bytes.as_ptr()).to_owned() };
    unsafe {
        assert_eq!(
            sidereon_tle_metadata(tle, elements.as_mut_ptr()),
            SidereonStatus::Ok
        );
        let mut elements = elements.assume_init();
        assert_eq!(
            sidereon_tle_encode(&elements, lines.as_mut_ptr()),
            SidereonStatus::Ok,
            "{}",
            last_message()
        );
        // The writer has one spelling for a zero of the second derivative.
        let mut again = ptr::null_mut();
        let written = lines.assume_init_ref();
        assert_eq!(text(&written.line2).as_c_str(), LINE2);
        assert_eq!(
            sidereon_tle_load(
                written.line1.bytes.as_ptr(),
                written.line2.bytes.as_ptr(),
                SidereonTleOpsMode::Improved as u32,
                &mut again
            ),
            SidereonStatus::Ok
        );
        assert_eq!((*again).satellite.elements(), (*tle).satellite.elements());
        sidereon_tle_free(again);
        elements.mean_motion_dot = 1.0;
        assert_eq!(
            sidereon_tle_encode(&elements, lines.as_mut_ptr()),
            SidereonStatus::InvalidArgument
        );
        elements.classification = [b'U' as c_char; 32];
        assert_eq!(
            sidereon_tle_encode(&elements, lines.as_mut_ptr()),
            SidereonStatus::InvalidArgument
        );
        assert!(last_message().contains("classification"));
        sidereon_tle_free(tle);
    }
}

/// Each function refuses an instant after the UT1 table, and with the permissive mode
/// says so.
#[test]
fn an_instant_after_the_ut1_table_is_refused_or_reported() {
    let after = SidereonUt1Degradation::AfterCoverage as u32;
    let outside = SidereonStatus::Ut1OutsideCoverage;
    let tle = without_lines(&late_elements(), ptr::null());
    let tles = [tle.cast_const()];
    let epochs = [LATE_US, LATE_US + 60_000_000];
    let place = station();
    let look = |permissive_ut1| SidereonLookAngleOptionsV1 {
        abi_version: SIDEREON_LOOK_ANGLE_OPTIONS_V1_ABI,
        permissive_ut1,
    };
    let mut search = MaybeUninit::uninit();
    unsafe {
        assert_eq!(
            sidereon_exact_pass_options_v1_init(search.as_mut_ptr()),
            SidereonStatus::Ok
        );
        let mut search = search.assume_init();
        let mut fleet = ptr::null_mut();
        assert_eq!(
            sidereon_satellite_constellation_build(tles.as_ptr(), 1, &mut fleet),
            SidereonStatus::Ok
        );
        for permissive in [false, true] {
            search.permissive_ut1 = permissive;
            let look = look(permissive);
            let expected = if permissive {
                SidereonStatus::Ok
            } else {
                outside
            };
            let degraded_as = if permissive { after } else { 0 };
            let mut degraded = 9;

            let mut passes = ptr::null_mut();
            let status = sidereon_tle_find_passes_with_validity(
                tle,
                &place,
                LATE_US,
                LATE_US + SEARCH_US,
                &search,
                &mut degraded,
                &mut passes,
            );
            assert_eq!((status, degraded), (expected, degraded_as));
            assert_eq!(passes.is_null(), !permissive);
            if permissive {
                assert!(!pass_bits(passes).is_empty());
            }

            let mut track = ptr::null_mut();
            let status = sidereon_tle_ground_track_with_validity(
                tle,
                epochs.as_ptr(),
                2,
                &look,
                &mut degraded,
                &mut track,
            );
            assert_eq!(status == SidereonStatus::Ok, permissive);
            assert_eq!((track.is_null(), degraded), (!permissive, degraded_as));
            sidereon_ground_track_free(track);

            let mut batch = ptr::null_mut();
            let status = sidereon_tle_batch_ground_tracks_with_validity(
                tles.as_ptr(),
                1,
                epochs.as_ptr(),
                2,
                &look,
                false,
                &mut degraded,
                &mut batch,
            );
            assert_eq!(status == SidereonStatus::Ok, permissive);
            assert_eq!((batch.is_null(), degraded), (!permissive, degraded_as));
            sidereon_tle_batch_ground_tracks_free(batch);

            let mut visible = ptr::null_mut();
            let status = sidereon_satellite_constellation_visible_with_validity(
                fleet,
                &place,
                LATE_US,
                -90.0,
                &look,
                &mut degraded,
                &mut visible,
            );
            assert_eq!((status, degraded), (expected, degraded_as));
            if permissive {
                assert_eq!((*visible).inner.len(), 1);
            }
            sidereon_visible_list_free(visible);

            // These two keep the error with the satellite.
            let mut tracks = ptr::null_mut();
            assert_eq!(
                sidereon_satellite_constellation_ground_tracks_with_validity(
                    fleet,
                    epochs.as_ptr(),
                    2,
                    &look,
                    &mut tracks
                ),
                SidereonStatus::Ok
            );
            assert_eq!((&(*tracks).errors)[0].is_none(), permissive);
            assert_eq!(
                sidereon_satellite_constellation_ground_tracks_ut1_degraded(
                    tracks,
                    0,
                    &mut degraded
                ),
                SidereonStatus::Ok
            );
            assert_eq!(degraded, degraded_as);
            sidereon_satellite_constellation_ground_tracks_free(tracks);
            let mut passes = ptr::null_mut();
            assert_eq!(
                sidereon_satellite_constellation_passes_with_validity(
                    fleet,
                    &place,
                    LATE_US,
                    LATE_US + SEARCH_US,
                    &search,
                    &mut passes
                ),
                SidereonStatus::Ok
            );
            assert_eq!((&(*passes).errors)[0].is_none(), permissive);
            assert_eq!((*passes).inner.is_empty(), !permissive);
            assert_eq!(
                sidereon_satellite_constellation_passes_ut1_degraded(passes, 0, &mut degraded),
                SidereonStatus::Ok
            );
            assert_eq!(degraded, degraded_as);
            sidereon_satellite_constellation_passes_free(passes);

            let mut grid = ptr::null_mut();
            assert_eq!(
                sidereon_coverage_look_angles_with_validity(
                    tles.as_ptr(),
                    1,
                    &place,
                    1,
                    LATE_US,
                    &look,
                    &mut degraded,
                    &mut grid
                ),
                SidereonStatus::Ok
            );
            assert_eq!((&(*grid).inner)[0][0].is_ok(), permissive);
            assert_eq!(degraded, degraded_as);
            sidereon_coverage_grid_free(grid);
        }
        sidereon_satellite_constellation_free(fleet);
        sidereon_tle_free(tle);
    }
}

/// A satellite that SGP4 cannot propagate keeps its error, and the others their rows.
#[test]
fn every_satellite_has_its_own_visibility() {
    let decayed = SidereonOmmElementSet {
        bstar: 0.99999,
        ..elements()
    };
    let handles = [
        without_lines(&elements(), ptr::null()),
        without_lines(&decayed, ptr::null()),
    ];
    let tles = handles.map(|handle| handle.cast_const());
    let mut outcomes = ptr::null_mut();
    let (mut written, mut required, mut degraded) = (0, 0, 9);
    unsafe {
        for (least, first) in [
            (-90.0, SidereonVisibility::Visible),
            (90.0, SidereonVisibility::Hidden),
        ] {
            assert_eq!(
                sidereon_visibility_outcomes_from_satellites(
                    tles.as_ptr(),
                    ptr::null(),
                    2,
                    &station(),
                    START_US + 60 * SEARCH_US,
                    least,
                    ptr::null(),
                    &mut degraded,
                    &mut outcomes
                ),
                SidereonStatus::Ok,
                "{}",
                last_message()
            );
            assert_eq!(degraded, 0);
            let mut codes = [9; 2];
            assert_eq!(
                sidereon_visibility_outcomes_codes(
                    outcomes,
                    codes.as_mut_ptr(),
                    2,
                    &mut written,
                    &mut required
                ),
                SidereonStatus::Ok
            );
            assert_eq!(codes, [first as u32, SidereonVisibility::Failed as u32]);
            let mut row = MaybeUninit::uninit();
            let status = sidereon_visibility_outcomes_satellite(outcomes, 0, row.as_mut_ptr());
            if first == SidereonVisibility::Visible {
                assert_eq!(status, SidereonStatus::Ok);
                let row = row.assume_init();
                assert_eq!(CStr::from_ptr(row.catalog_number.as_ptr()), c"25544");
            } else {
                assert_eq!(status, SidereonStatus::InvalidArgument);
            }
            let mut payload = [0; 256];
            assert_eq!(
                sidereon_visibility_outcomes_error_payload(
                    outcomes,
                    1,
                    payload.as_mut_ptr(),
                    256,
                    &mut written,
                    &mut required
                ),
                SidereonStatus::Ok
            );
            let payload: serde_json::Value =
                serde_json::from_slice(&payload[..written]).expect("a payload");
            assert_eq!(payload["kind"], "invalid_input");
            sidereon_visibility_outcomes_free(outcomes);
        }
        for handle in handles {
            sidereon_tle_free(handle);
        }
    }
}

#[test]
fn refused_elements_name_their_field() {
    use crate::engine_error::{snapshot_engine_error_for_test, SidereonEngineErrorFamily};
    let refused = SidereonOmmElementSet {
        eccentricity: 1.0,
        ..elements()
    };
    let mut satellite = ptr::null_mut();
    let status = unsafe {
        sidereon_sgp4_satellite_from_elements(
            &refused,
            SidereonTleOpsMode::Improved as u32,
            &mut satellite,
        )
    };
    assert_eq!(status, SidereonStatus::InvalidArgument);
    assert!(satellite.is_null());
    let (info, payload) = snapshot_engine_error_for_test().expect("an engine error");
    assert_eq!(info.family, SidereonEngineErrorFamily::Sgp4);
    assert!(payload.contains("\"element.eccentricity\""), "{payload}");
}
