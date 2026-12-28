//! Closest approaches of satellite handles against those of TLE lines.

use super::*;
use crate::force_models::SidereonVector3;
use crate::sgp4_orbits::*;
use crate::source_positioning_tests::last_message;
use crate::tca::*;
use crate::tca_satellites::*;
use crate::tle::*;
use std::mem::MaybeUninit;

const LINE1: &CStr = c"1 25544U 98067A   18184.80969102  .00001614  00000-0  31745-4 0  9993";
const LINE2: &CStr = c"2 25544  51.6414 295.8524 0003435 262.6267 204.2868 15.54005638121106";
const CHASER: &CStr = c"2 25544  51.6414 295.8524 0003435 262.6267 202.7868 15.64005638121100";

struct Pair {
    satellites: [*mut SidereonSgp4Satellite; 2],
    /// The window: start and end as whole days and fractions, 0.14 days apart.
    window: [f64; 4],
    finder: SidereonTcaFinderOptions,
}

impl Pair {
    fn new() -> Self {
        unsafe {
            let satellites = [LINE2, CHASER].map(|line2| {
                let (mut tle, mut satellite) = (ptr::null_mut(), ptr::null_mut());
                let mode = SidereonTleOpsMode::Improved as u32;
                assert_eq!(
                    sidereon_tle_load(LINE1.as_ptr(), line2.as_ptr(), mode, &mut tle),
                    SidereonStatus::Ok,
                    "{}",
                    last_message()
                );
                assert_eq!(
                    sidereon_sgp4_satellite_from_tle(tle, &mut satellite),
                    SidereonStatus::Ok
                );
                sidereon_tle_free(tle);
                satellite
            });
            let epoch = (*satellites[0]).inner.epoch_jd();
            let mut finder = MaybeUninit::uninit();
            assert_eq!(
                sidereon_tca_finder_options_init(finder.as_mut_ptr()),
                SidereonStatus::Ok
            );
            Self {
                satellites,
                window: [epoch.0, epoch.1, epoch.0, epoch.1 + 0.14],
                finder: finder.assume_init(),
            }
        }
    }

    fn secondaries(&self) -> [*const SidereonSgp4Satellite; 2] {
        // The chaser is the second of the list.
        self.satellites.map(|satellite| satellite.cast_const())
    }
}

impl Drop for Pair {
    fn drop(&mut self) {
        for satellite in self.satellites {
            unsafe { sidereon_sgp4_satellite_free(satellite) };
        }
    }
}

/// All rows of a call with the variable-length output contract.
#[track_caller]
fn rows<T: Copy>(call: impl Fn(*mut T, usize, *mut usize, *mut usize) -> SidereonStatus) -> Vec<T> {
    let (mut written, mut required) = (0, 0);
    let status = call(ptr::null_mut(), 0, &mut written, &mut required);
    assert_eq!(status, SidereonStatus::Ok, "{}", last_message());
    let mut out: Vec<T> = Vec::with_capacity(required);
    let status = call(out.as_mut_ptr(), required, &mut written, &mut required);
    assert_eq!((status, written), (SidereonStatus::Ok, required));
    unsafe { out.set_len(written) };
    out
}

fn bits(candidate: &SidereonTcaCandidate) -> [u64; 3] {
    [
        candidate.tca_seconds_since_window_start,
        candidate.miss_distance_km,
        candidate.relative_velocity_km_s[1],
    ]
    .map(f64::to_bits)
}

fn pc_options() -> SidereonTcaPcOptionsV2 {
    let mut options = MaybeUninit::uninit();
    unsafe {
        assert_eq!(
            sidereon_tca_pc_options_v2_init(options.as_mut_ptr()),
            SidereonStatus::Ok
        );
        SidereonTcaPcOptionsV2 {
            hard_body_radius_km: 0.02,
            ..options.assume_init()
        }
    }
}

fn propagated_options() -> SidereonTcaPropagatedCovariancePcOptionsV2 {
    let mut options = MaybeUninit::uninit();
    unsafe {
        assert_eq!(
            sidereon_tca_propagated_covariance_pc_options_v2_init(options.as_mut_ptr()),
            SidereonStatus::Ok
        );
        let mut options = options.assume_init();
        options.base.hard_body_radius_km = 0.02;
        options
    }
}

fn covariance() -> [[f64; 6]; 6] {
    let mut covariance = [[0.0; 6]; 6];
    for axis in 0..3 {
        covariance[axis][axis] = 1e-2;
        covariance[axis + 3][axis + 3] = 1e-10;
    }
    covariance
}

#[test]
fn handles_give_the_approaches_of_their_lines() {
    let pair = Pair::new();
    let [first, second] = pair.satellites;
    let [w0, w1, w2, w3] = pair.window;
    let finder = &pair.finder;
    unsafe {
        let by_lines = rows(|out, len, written, required| {
            sidereon_find_tca_candidates_from_tles(
                LINE1.as_ptr(),
                LINE2.as_ptr(),
                LINE1.as_ptr(),
                CHASER.as_ptr(),
                w0,
                w1,
                w2,
                w3,
                finder,
                out,
                len,
                written,
                required,
            )
        });
        let candidates = rows(|out, len, written, required| {
            sidereon_find_tca_candidates(
                first, second, w0, w1, w2, w3, finder, out, len, written, required,
            )
        });
        assert!(!candidates.is_empty());
        assert_eq!(
            candidates.iter().map(bits).collect::<Vec<_>>(),
            by_lines.iter().map(bits).collect::<Vec<_>>()
        );

        let pc = pc_options();
        let conjunctions = rows(|out, len, written, required| {
            sidereon_find_tca_conjunctions(
                first, second, w0, w1, w2, w3, finder, &pc, out, len, written, required,
            )
        });
        assert_eq!(conjunctions.len(), candidates.len());

        let mut propagated = propagated_options();
        propagated.base.primary_covariance0 = covariance();
        propagated.base.secondary_covariance0 = covariance();
        let with_covariance = rows(|out, len, written, required| {
            sidereon_find_tca_conjunctions_with_propagated_covariance(
                first,
                second,
                w0,
                w1,
                w2,
                w3,
                finder,
                &propagated,
                ptr::null(),
                out,
                len,
                written,
                required,
            )
        });
        let mut known = MaybeUninit::<SidereonTcaConjunction>::uninit();
        assert_eq!(
            sidereon_tca_collision_probability_with_propagated_covariance(
                first,
                second,
                &candidates[0],
                &propagated,
                ptr::null(),
                known.as_mut_ptr()
            ),
            SidereonStatus::Ok,
            "{}",
            last_message()
        );
        assert_eq!(
            known.assume_init().collision_probability.pc.to_bits(),
            with_covariance[0].collision_probability.pc.to_bits()
        );

        // A catalog of the satellite itself is refused by nothing but its distance 0;
        // the chaser alone is within 30 km.
        let secondaries = pair.secondaries();
        for parallel in [false, true] {
            let hits = rows(|out, len, written, required| {
                sidereon_screen_tca_candidates(
                    first,
                    secondaries[1..].as_ptr(),
                    1,
                    w0,
                    w1,
                    w2,
                    w3,
                    30.0,
                    finder,
                    parallel,
                    out,
                    len,
                    written,
                    required,
                )
            });
            assert_eq!(hits.len(), 1);
            let hit = hits[0].candidate;
            assert!(candidates.iter().any(|row| bits(row) == bits(&hit)));

            let with_pc = rows(|out, len, written, required| {
                sidereon_screen_tca_conjunctions(
                    first,
                    secondaries[1..].as_ptr(),
                    1,
                    w0,
                    w1,
                    w2,
                    w3,
                    30.0,
                    finder,
                    &pc,
                    parallel,
                    out,
                    len,
                    written,
                    required,
                )
            });
            assert_eq!(bits(&with_pc[0].conjunction.candidate), bits(&hit));

            let own = secondaries.map(|satellite| SidereonTcaSatelliteWithCovariance {
                satellite,
                covariance0: covariance(),
            });
            let screen = |options: &SidereonTcaPropagatedCovariancePcOptionsV2,
                          out,
                          len,
                          written,
                          required| {
                sidereon_screen_tca_conjunctions_with_propagated_covariance(
                    &own[0],
                    &own[1],
                    1,
                    w0,
                    w1,
                    w2,
                    w3,
                    30.0,
                    finder,
                    options,
                    ptr::null(),
                    parallel,
                    out,
                    len,
                    written,
                    required,
                )
            };
            let options = propagated_options();
            let hits =
                rows(|out, len, written, required| screen(&options, out, len, written, required));
            let same = with_covariance
                .iter()
                .find(|row| bits(&row.candidate) == bits(&hits[0].conjunction.candidate))
                .expect("the same approach");
            assert_eq!(
                hits[0].conjunction.collision_probability.pc.to_bits(),
                same.collision_probability.pc.to_bits()
            );
            // Covariances in the options would not be read.
            let (mut written, mut required) = (0, 0);
            assert_eq!(
                screen(&propagated, ptr::null_mut(), 0, &mut written, &mut required),
                SidereonStatus::InvalidArgument
            );
            assert!(last_message().contains("covariances of pc_options"));
        }
    }
}

#[test]
fn a_catalog_of_handles_or_of_bad_lines_is_screened() {
    let pair = Pair::new();
    let [w0, w1, w2, w3] = pair.window;
    let names = [c"ISS", c"CHASER"];
    let catalog = [0, 1].map(|index| SidereonTcaCatalogSatellite {
        name: names[index].as_ptr(),
        satellite: pair.satellites[index],
    });
    let hits = |report| {
        rows(|out, len, written, required| unsafe {
            sidereon_tca_catalog_report_hits(report, out, len, written, required)
        })
    };
    unsafe {
        let mut report = ptr::null_mut();
        assert_eq!(
            sidereon_screen_tca_satellite_catalog(
                catalog.as_ptr(),
                2,
                w0,
                w1,
                w2,
                w3,
                30.0,
                ptr::null(),
                &mut report
            ),
            SidereonStatus::Ok,
            "{}",
            last_message()
        );
        let by_handles = hits(report);
        assert_eq!(by_handles.len(), 1);
        sidereon_tca_catalog_report_free(report);

        let long = CString::new("1".repeat(200)).unwrap();
        let entry =
            |name: &CStr, line1: *const c_char, line2: *const c_char| SidereonTcaCatalogEntry {
                name: name.as_ptr(),
                line1,
                line2,
                opsmode: SidereonTleOpsMode::Improved as u32,
            };
        let mut lines = [
            entry(c"EMPTY", c"".as_ptr(), LINE2.as_ptr()),
            entry(c"ISS", LINE1.as_ptr(), LINE2.as_ptr()),
            entry(c"LONG", LINE1.as_ptr(), long.as_ptr()),
            entry(c"BYTES", c"\xff".as_ptr(), LINE2.as_ptr()),
            entry(c"CHASER", LINE1.as_ptr(), CHASER.as_ptr()),
        ];
        let screen = |lines: &[SidereonTcaCatalogEntry], report| {
            sidereon_screen_tca_catalog(
                lines.as_ptr(),
                lines.len(),
                w0,
                w1,
                w2,
                w3,
                30.0,
                ptr::null(),
                report,
            )
        };
        assert_eq!(
            screen(&lines, &mut report),
            SidereonStatus::Ok,
            "{}",
            last_message()
        );
        let by_lines = hits(report);
        assert_eq!(
            (by_lines[0].primary_index, by_lines[0].secondary_index),
            (1, 4)
        );
        assert_eq!(bits(&by_lines[0].candidate), bits(&by_handles[0].candidate));
        let errors = rows(|out, len, written, required| {
            sidereon_tca_catalog_report_errors_json(report, out, len, written, required)
        });
        let errors: serde_json::Value = serde_json::from_slice(&errors).expect("JSON");
        let part = |row: usize, key: &str| errors[row][key].clone();
        assert_eq!(errors.as_array().unwrap().len(), 3);
        assert_eq!(
            [part(0, "index"), part(1, "index"), part(2, "index")],
            [0, 2, 3]
        );
        for (row, text) in [
            "line1 is empty",
            "line2 is not null-term",
            "line1 is not valid UTF",
        ]
        .into_iter()
        .enumerate()
        {
            assert_eq!(part(row, "kind"), "tle");
            let message = part(row, "message");
            assert!(message.as_str().unwrap().contains(text), "{message}");
        }
        sidereon_tca_catalog_report_free(report);
        lines[0].line1 = ptr::null();
        assert_eq!(screen(&lines, &mut report), SidereonStatus::NullPointer);
        assert!(report.is_null());
    }
}

#[test]
fn state_vectors_are_screened_by_distance_and_probability() {
    let object = |x: f64, covariance_km2: f64| SidereonCatalogStateVector {
        position_km: [7000.0 + x, 0.0, 0.0],
        velocity_km_s: [0.0, 7.5 + x, 0.1 * x],
        covariance_km2: [
            [covariance_km2, 0.0, 0.0],
            [0.0, covariance_km2, 0.0],
            [0.0, 0.0, covariance_km2],
        ],
        hard_body_radius_km: 0.01,
    };
    // The last two objects have the same velocity, so their pair has no encounter plane.
    let mut objects = [
        object(0.0, 0.01),
        object(0.5, 0.01),
        object(0.5, 0.01),
        object(900.0, 0.01),
    ];
    objects[2].position_km[2] = 0.2;
    let positions = objects.map(|object| SidereonVector3 {
        xyz: object.position_km,
    });
    unsafe {
        let pairs = rows(|out, len, written, required| {
            sidereon_screen_catalog_pairs(positions.as_ptr(), 4, 50.0, out, len, written, required)
        });
        let indices: Vec<_> = pairs
            .iter()
            .map(|pair| (pair.first_index, pair.second_index))
            .collect();
        assert_eq!(indices, [(0, 1), (0, 2), (1, 2)]);
        assert_eq!(pairs[0].miss_km, 0.5);

        let mut screening = ptr::null_mut();
        assert_eq!(
            sidereon_screen_state_vector_catalog(objects.as_ptr(), 4, ptr::null(), &mut screening),
            SidereonStatus::Ok
        );
        let found = rows(|out, len, written, required| {
            sidereon_catalog_screening_rows(screening, out, len, written, required)
        });
        assert_eq!(found.len(), 3);
        assert!(found[0].has_probability && found[0].probability.pc >= found[1].probability.pc);
        assert!(!found[2].has_probability);
        let payload = rows(|out, len, written, required| {
            sidereon_catalog_screening_error_payload(screening, 2, out, len, written, required)
        });
        let payload: serde_json::Value = serde_json::from_slice(&payload).expect("JSON");
        assert!(payload["kind"].is_string());
        sidereon_catalog_screening_free(screening);

        let mut options = MaybeUninit::uninit();
        assert_eq!(
            sidereon_catalog_screening_options_init(options.as_mut_ptr()),
            SidereonStatus::Ok
        );
        let options = options.assume_init();
        assert_eq!(options.miss_threshold_km, 50.0);
        for refused in [
            SidereonCatalogScreeningOptions {
                miss_threshold_km: f64::NAN,
                ..options
            },
            SidereonCatalogScreeningOptions {
                pc_threshold: 2.0,
                ..options
            },
            SidereonCatalogScreeningOptions {
                method: 99,
                ..options
            },
        ] {
            assert_eq!(
                sidereon_screen_state_vector_catalog(objects.as_ptr(), 4, &refused, &mut screening),
                SidereonStatus::InvalidArgument
            );
        }
        objects[1].position_km[0] = f64::NAN;
        assert_eq!(
            sidereon_screen_state_vector_catalog(objects.as_ptr(), 4, ptr::null(), &mut screening),
            SidereonStatus::InvalidArgument
        );
        assert!(last_message().contains("object 1"));
    }
}

#[test]
fn a_catalog_that_is_not_there_is_refused_whatever_its_count() {
    for count in [1, 1 << 38, 1 << 61, usize::MAX] {
        let mut out = ptr::null_mut();
        let status = unsafe {
            sidereon_screen_tca_satellite_catalog(
                ptr::null(),
                count,
                2_458_303.5,
                0.0,
                2_458_303.5,
                0.1,
                10.0,
                ptr::null(),
                &mut out,
            )
        };
        assert!(
            matches!(
                status,
                SidereonStatus::InvalidArgument | SidereonStatus::NullPointer
            ),
            "{status:?}"
        );
        assert!(out.is_null());
    }
}
