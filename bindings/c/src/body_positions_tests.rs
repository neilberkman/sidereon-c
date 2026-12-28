//! The Sun, the Moon and the planets at a station: the UT1 modes against the functions
//! without one, and the apparent positions against each other.

use super::*;
use crate::almanac::*;
use crate::body_positions::*;
use crate::source_positioning_tests::last_message;
use crate::time_convert::*;
use std::mem::MaybeUninit;

/// 2018-07-04 00:00 UTC.
const START_US: i64 = 1_530_662_400_000_000;
/// 2050-01-01 00:00 UTC, after the UT1 table.
const LATE_US: i64 = 2_524_608_000_000_000;
/// Length of a search, about 28 hours: every daily event occurs at least once.
const SEARCH_US: i64 = 100_000_000_000;
const KERNEL: &[u8] = include_bytes!("../tests/fixtures/body_frames/moon_mars_de440s_excerpt.bsp");
/// 2023-12-04, inside the kernel.
const KERNEL_US: i64 = 1_701_728_000_000_000;

fn station() -> SidereonGeodeticStation {
    SidereonGeodeticStation {
        latitude_deg: 51.5074,
        longitude_deg: -0.1278,
        altitude_km: 0.011,
    }
}

fn ok(status: SidereonStatus) {
    assert_eq!(status, SidereonStatus::Ok, "{}", last_message());
}

/// Read a structure that a call fills.
fn filled<T>(call: impl FnOnce(*mut T) -> SidereonStatus) -> T {
    let mut out = MaybeUninit::<T>::zeroed();
    ok(call(out.as_mut_ptr()));
    unsafe { out.assume_init() }
}

/// Read a list of the variable-length output contract.
fn list<T: Copy>(
    mut call: impl FnMut(*mut T, usize, *mut usize, *mut usize) -> SidereonStatus,
) -> Vec<T> {
    let (mut written, mut required) = (9, 9);
    ok(call(ptr::null_mut(), 0, &mut written, &mut required));
    assert_eq!(written, 0);
    let mut rows = Vec::<T>::with_capacity(required);
    ok(call(
        rows.as_mut_ptr(),
        required,
        &mut written,
        &mut required,
    ));
    assert_eq!(written, required);
    unsafe { rows.set_len(written) };
    rows
}

fn time_scales(unix_us: i64) -> SidereonTimeScales {
    filled(|out| unsafe { sidereon_timescales_from_utc_unix_microseconds(unix_us, out) })
}

fn load_kernel() -> *mut SidereonSpk {
    filled(|out| unsafe { sidereon_spk_load(KERNEL.as_ptr(), KERNEL.len(), out) })
}

/// A function at an instant with a UT1 mode: inside the table both modes give the value of
/// the function without a mode, after it only the permissive one gives a value.
fn check_modes<T: Copy, const N: usize>(
    plain: impl Fn(i64, *mut T) -> SidereonStatus,
    with_mode: impl Fn(i64, bool, *mut T, *mut u32) -> SidereonStatus,
    values: impl Fn(&T) -> [f64; N],
) {
    let bits = |value: &T| values(value).map(f64::to_bits);
    let expected = bits(&filled(|out| plain(START_US, out)));
    for permissive in [false, true] {
        let mut degraded = 9;
        let found = filled(|out| with_mode(START_US, permissive, out, &mut degraded));
        assert_eq!((bits(&found), degraded), (expected, 0));
    }
    let mut degraded = 9;
    let mut refused = MaybeUninit::<T>::zeroed();
    let status = with_mode(LATE_US, false, refused.as_mut_ptr(), &mut degraded);
    assert_eq!(status, SidereonStatus::Ut1OutsideCoverage);
    assert_eq!(degraded, 0);
    let late = filled(|out| with_mode(LATE_US, true, out, &mut degraded));
    assert_eq!(degraded, SidereonUt1Degradation::AfterCoverage as u32);
    assert!(values(&late).iter().all(|value| value.is_finite()));
    assert_ne!(bits(&late), [0; N]);
    ok(with_mode(
        LATE_US,
        true,
        refused.as_mut_ptr(),
        ptr::null_mut(),
    ));
}

#[test]
fn look_angles_and_illumination_state_the_use_of_ut1() {
    let site = station();
    unsafe {
        let direction =
            |value: &SidereonBodyAzEl| [value.azimuth_deg, value.elevation_deg, value.range_km];
        check_modes(
            |time, out| sidereon_sun_az_el(&site, time, out),
            |time, permissive, out, degraded| {
                sidereon_sun_az_el_with_validity(&site, time, permissive, out, degraded)
            },
            direction,
        );
        check_modes(
            |time, out| sidereon_moon_az_el(&site, time, out),
            |time, permissive, out, degraded| {
                sidereon_moon_az_el_with_validity(&site, time, permissive, out, degraded)
            },
            direction,
        );
        check_modes(
            |time, out| sidereon_moon_illumination(&site, time, out),
            |time, permissive, out, degraded| {
                sidereon_moon_illumination_with_validity(&site, time, permissive, out, degraded)
            },
            |value| [value.illuminated_fraction, value.phase_angle_deg],
        );
    }
}

fn observed(value: &SidereonBodyObservation) -> [f64; 6] {
    [
        value.astrometric.right_ascension_deg,
        value.apparent.right_ascension_deg,
        value.apparent.declination_deg,
        value.horizontal.azimuth_deg,
        value.horizontal.elevation_deg,
        value.hour_angle_deg,
    ]
}

#[test]
fn observations_take_a_mode_or_time_scales() {
    let site = station();
    let (none, no_vector) = (ptr::null(), ptr::null());
    unsafe {
        let sun = SidereonObserveTargetKind::Sun as u32;
        check_modes(
            |time, out| {
                sidereon_observe(
                    &site,
                    time,
                    sun,
                    none,
                    0,
                    no_vector,
                    no_vector,
                    ptr::null(),
                    out,
                )
            },
            |time, permissive, out, degraded| {
                sidereon_observe_with_validity(
                    &site,
                    time,
                    sun,
                    none,
                    0,
                    no_vector,
                    no_vector,
                    ptr::null(),
                    permissive,
                    out,
                    degraded,
                )
            },
            observed,
        );

        let kernel = load_kernel();
        let expected = filled(|out| sidereon_observe_spk_body(&site, KERNEL_US, kernel, 301, out));
        let mut degraded = 9;
        let found = filled(|out| {
            sidereon_observe_spk_body_with_validity(
                &site,
                KERNEL_US,
                kernel,
                301,
                false,
                out,
                &mut degraded,
            )
        });
        assert_eq!(
            observed(&found).map(f64::to_bits),
            observed(&expected).map(f64::to_bits)
        );
        assert_eq!(degraded, 0);

        let mut scales = time_scales(KERNEL_US);
        let target = SidereonObserveTargetKind::Spk as u32;
        let observe = |scales: &SidereonTimeScales, out| {
            sidereon_observe_with_time_scales(
                &site,
                scales,
                target,
                kernel,
                301,
                no_vector,
                no_vector,
                ptr::null(),
                out,
            )
        };
        let found = filled(|out| observe(&scales, out));
        for (found, expected) in observed(&found).into_iter().zip(observed(&expected)) {
            assert!((found - expected).abs() < 1.0e-9, "{found} {expected}");
        }
        scales.ut1_degraded = SidereonUt1Degradation::AfterCoverage as u32;
        let mut refused = MaybeUninit::uninit();
        assert_eq!(
            observe(&scales, refused.as_mut_ptr()),
            SidereonStatus::Ut1OutsideCoverage
        );
        sidereon_spk_free(kernel);
    }
}

#[test]
fn searches_state_the_use_of_ut1() {
    let site = station();
    let end = START_US + SEARCH_US;
    unsafe {
        let expected: Vec<i64> = list(|out, len, written, required| {
            sidereon_find_moon_elevation_crossings(
                &site,
                START_US,
                end,
                ptr::null(),
                out,
                len,
                written,
                required,
            )
        })
        .iter()
        .map(|row: &SidereonMoonElevationCrossing| row.time_unix_us)
        .collect();
        assert!(!expected.is_empty());
        let mut degraded = 9;
        let found: Vec<i64> = list(|out, len, written, required| {
            sidereon_find_moon_elevation_crossings_with_validity(
                &site,
                START_US,
                end,
                ptr::null(),
                false,
                out,
                len,
                written,
                required,
                &mut degraded,
            )
        })
        .iter()
        .map(|row: &SidereonMoonElevationCrossing| row.time_unix_us)
        .collect();
        assert_eq!((found, degraded), (expected, 0));

        let expected: Vec<i64> = list(|out, len, written, required| {
            sidereon_find_moon_transits(
                &site, START_US, end, 300.0, 1.0, out, len, written, required,
            )
        })
        .iter()
        .map(|row: &SidereonMoonTransit| row.time_unix_us)
        .collect();
        assert!(!expected.is_empty());
        let found: Vec<i64> = list(|out, len, written, required| {
            sidereon_find_moon_transits_with_validity(
                &site,
                START_US,
                end,
                300.0,
                1.0,
                false,
                out,
                len,
                written,
                required,
                ptr::null_mut(),
            )
        })
        .iter()
        .map(|row: &SidereonMoonTransit| row.time_unix_us)
        .collect();
        assert_eq!(found, expected);

        let sun = SidereonTransitBodyKind::Sun as u32;
        let expected: Vec<i64> = list(|out, len, written, required| {
            sidereon_almanac_meridian_transits(
                ptr::null(),
                sun,
                0,
                &site,
                START_US,
                end,
                300.0,
                1.0,
                out,
                len,
                written,
                required,
            )
        })
        .iter()
        .map(|row: &SidereonMeridianTransit| row.time_unix_us)
        .collect();
        assert!(!expected.is_empty());
        let transits = |start, permissive, out, len, written, required, degraded| {
            sidereon_almanac_meridian_transits_with_validity(
                ptr::null(),
                sun,
                0,
                &site,
                start,
                start + SEARCH_US,
                300.0,
                1.0,
                permissive,
                out,
                len,
                written,
                required,
                degraded,
            )
        };
        let found: Vec<i64> = list(|out, len, written, required| {
            transits(START_US, false, out, len, written, required, &mut degraded)
        })
        .iter()
        .map(|row: &SidereonMeridianTransit| row.time_unix_us)
        .collect();
        assert_eq!((found, degraded), (expected, 0));
        let (mut written, mut required) = (9, 9);
        let refused = transits(
            LATE_US,
            false,
            ptr::null_mut(),
            0,
            &mut written,
            &mut required,
            &mut degraded,
        );
        assert_eq!(refused, SidereonStatus::Ut1OutsideCoverage);
        assert_eq!((written, required, degraded), (0, 0, 0));
        let late = list(|out, len, written, required| {
            transits(LATE_US, true, out, len, written, required, &mut degraded)
        });
        assert!(!late.is_empty());
        assert_eq!(degraded, SidereonUt1Degradation::AfterCoverage as u32);
        // A list that is too short marks nothing.
        let mut row = MaybeUninit::uninit();
        let short = transits(
            LATE_US,
            true,
            row.as_mut_ptr(),
            late.len() - 1,
            &mut written,
            &mut required,
            &mut degraded,
        );
        if late.len() == 2 {
            assert_eq!(short, SidereonStatus::InvalidArgument);
        }
        assert_eq!((written, required, degraded), (0, late.len(), 0));
    }
}

#[test]
fn sunrise_follows_dawn_and_sunset_precedes_dusk() {
    let site = station();
    let mut options = filled(|out| unsafe { sidereon_sun_elevation_options_init(out) });
    let search = |options: *const SidereonSunElevationOptions| {
        list(|out, len, written, required| unsafe {
            sidereon_find_sun_elevation_crossings(
                &site,
                START_US,
                START_US + SEARCH_US,
                options,
                false,
                out,
                len,
                written,
                required,
                ptr::null_mut(),
            )
        })
    };
    let first = |rows: &[SidereonSunElevationCrossing], kind| {
        rows.iter()
            .find(|row| row.kind == kind)
            .expect("a crossing of this kind")
            .time_unix_us
    };
    let days = search(ptr::null());
    for row in &days {
        assert!((row.elevation_deg - options.elevation_threshold_deg).abs() < 0.01);
    }
    let same = search(&options);
    assert_eq!(days.len(), same.len());
    assert_eq!(days[0].time_unix_us, same[0].time_unix_us);
    options.elevation_threshold_deg = -6.0;
    let twilight = search(&options);
    let (rising, setting) = (
        SidereonSunRiseSetKind::Rising,
        SidereonSunRiseSetKind::Setting,
    );
    // The window starts at midnight, so that the first crossing is the dawn.
    let times = [
        first(&twilight, rising),
        first(&days, rising),
        first(&days, setting),
        first(&twilight, setting),
    ];
    assert!(times.windows(2).all(|pair| pair[0] < pair[1]), "{times:?}");

    options.step_seconds = 0.0;
    let mut counts = [9; 2];
    let status = unsafe {
        sidereon_find_sun_elevation_crossings(
            &site,
            START_US,
            START_US + SEARCH_US,
            &options,
            false,
            ptr::null_mut(),
            0,
            &mut counts[0],
            &mut counts[1],
            ptr::null_mut(),
        )
    };
    assert_eq!(status, SidereonStatus::InvalidArgument);
}

#[test]
fn polar_motion_turns_the_sun_and_the_moon() {
    let scales = time_scales(START_US);
    let with_pole = |xp: f64, yp: f64| {
        let (mut sun, mut moon) = ([0.0; 3], [0.0; 3]);
        ok(unsafe {
            sidereon_sun_moon_ecef_with_polar_motion(
                &scales,
                xp,
                yp,
                sun.as_mut_ptr(),
                moon.as_mut_ptr(),
            )
        });
        (sun, moon)
    };
    let engine = sidereon_core::astro::bodies::sun_moon_ecef(&scales.to_core("test").unwrap())
        .expect("positions of the Sun and the Moon");
    assert_eq!(with_pole(0.0, 0.0), (engine.sun, engine.moon));
    let (sun, _) = with_pole(1.0e-6, 2.0e-6);
    let turned = sun
        .iter()
        .zip(engine.sun)
        .map(|(a, b)| (a - b).powi(2))
        .sum::<f64>()
        .sqrt();
    // An angle of at most 2.3e-6 rad at one astronomical unit.
    assert!((1.0e3..3.5e5).contains(&turned), "{turned}");
    let mut refused = [[9.0; 3]; 2];
    assert_eq!(
        unsafe {
            sidereon_sun_moon_ecef_with_polar_motion(
                &scales,
                f64::NAN,
                0.0,
                refused[0].as_mut_ptr(),
                refused[1].as_mut_ptr(),
            )
        },
        SidereonStatus::InvalidArgument
    );
    assert_eq!(refused, [[0.0; 3]; 2]);
}

#[test]
fn apparent_positions_agree_with_the_phase_and_the_look_angles() {
    let site = station();
    let scales = time_scales(START_US);
    let kernel = load_kernel();
    unsafe {
        let longitude = |naif| {
            let mut position = [0.0; 3];
            let (mut longitude, mut latitude) = (0.0, 0.0);
            ok(sidereon_apparent_geocentric(
                ptr::null(),
                naif,
                &scales,
                position.as_mut_ptr(),
            ));
            ok(sidereon_almanac_geocentric_ecliptic(
                position.as_ptr(),
                &scales,
                &mut longitude,
                &mut latitude,
            ));
            (longitude, latitude)
        };
        let (sun, moon) = (longitude(10), longitude(301));
        // Early July: the Sun is 102 degrees from the equinox and on the ecliptic.
        assert!((sun.0 - 102.0).abs() < 0.5 && sun.1.abs() < 0.01, "{sun:?}");
        assert!(moon.1.abs() < 5.4);
        let phase = filled(|out| sidereon_almanac_moon_phase_deg(ptr::null(), START_US, out));
        let difference: f64 = (moon.0 - sun.0).rem_euclid(360.0);
        assert!((phase - difference).abs() < 1.0e-6, "{phase} {difference}");

        let apparent =
            filled(|out| sidereon_topocentric_apparent(ptr::null(), 10, &site, &scales, out));
        let look = filled(|out| sidereon_sun_az_el(&site, START_US, out));
        assert!((apparent.altitude_deg - look.elevation_deg).abs() < 0.02);
        assert!((apparent.distance_km / look.range_km - 1.0).abs() < 1.0e-3);

        let mars = time_scales(KERNEL_US);
        let mut position = [0.0; 3];
        ok(sidereon_apparent_geocentric(
            kernel,
            301,
            &mars,
            position.as_mut_ptr(),
        ));
        let distance = position.iter().map(|x| x * x).sum::<f64>().sqrt();
        assert!((3.5e8..4.1e8).contains(&distance), "{distance}");
        // The analytic source has no planets.
        assert_ne!(
            sidereon_apparent_geocentric(ptr::null(), 4, &mars, position.as_mut_ptr()),
            SidereonStatus::Ok
        );
        assert_eq!(position, [0.0; 3]);
        sidereon_spk_free(kernel);
    }
}

#[test]
fn the_shadow_fraction_is_the_hidden_part_of_the_sun() {
    let sun = [1.496e8, 0.0, 0.0];
    let fraction = |satellite: [f64; 3]| {
        let mut out = [9.0; 2];
        unsafe {
            ok(sidereon_eclipse_shadow_fraction(
                satellite.as_ptr(),
                sun.as_ptr(),
                &mut out[0],
            ));
            ok(sidereon_eclipse_shadow_fraction_with_model(
                satellite.as_ptr(),
                sun.as_ptr(),
                0,
                &mut out[1],
            ));
        }
        out
    };
    assert_eq!(fraction([7_000.0, 0.0, 0.0]), [0.0; 2]);
    assert_eq!(fraction([-7_000.0, 0.0, 0.0]), [1.0; 2]);
    for part in fraction([-42_164.0, 6_378.0, 0.0]) {
        assert!(part > 0.0 && part < 1.0, "{part}");
    }
}
