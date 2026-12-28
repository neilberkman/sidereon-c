//! Reduced orbits before and after the end of the UT1 table, against the engine.

use super::*;
use crate::reduced::*;
use crate::reduced_validity::*;
use crate::source_positioning_tests::last_message;
use crate::sp3::SidereonSp3;
use crate::tle::*;
use sidereon_core::astro::time::{Validated, ValidityMode};
use sidereon_core::orbit as engine;
use std::mem::MaybeUninit;

const UTC: u32 = SidereonTimeScale::Utc as u32;
const GPST: u32 = SidereonTimeScale::Gpst as u32;
const AFTER: u32 = SidereonUt1Degradation::AfterCoverage as u32;

fn epoch(year: i32, minute: i32) -> SidereonCalendarEpoch {
    SidereonCalendarEpoch {
        year,
        month: 1,
        day: 1,
        hour: minute / 60,
        minute: minute % 60,
        second: 0.0,
    }
}

/// A satellite of the first day of 2018 or 2050; the UT1 table ends between them.
unsafe fn satellite(year: i32) -> *mut SidereonTle {
    let line1 = CString::new(format!(
        "1 25544U 98067A   {}001.00000000  .00001614  00000-0  31745-4 0  9993",
        year % 100
    ))
    .unwrap();
    let line2 = c"2 25544  51.6414 295.8524 0003435 262.6267 204.2868 15.54005638121106";
    let mut tle = ptr::null_mut();
    let status = sidereon_tle_load_with_policy(
        line1.as_ptr(),
        line2.as_ptr(),
        SidereonTleOpsMode::Improved as u32,
        SidereonTlePolicy::Lenient as u32,
        &mut tle,
    );
    assert_eq!(status, SidereonStatus::Ok, "{}", last_message());
    tle
}

fn sampling(year: i32) -> SidereonReducedOrbitSourceSampling {
    SidereonReducedOrbitSourceSampling {
        t0: epoch(year, 0),
        t1: epoch(year, 90),
        cadence_s: 300.0,
    }
}

fn of_tle(tle: *const SidereonTle) -> SidereonReducedOrbitSource {
    SidereonReducedOrbitSource {
        sp3: ptr::null(),
        sat_id: ptr::null(),
        tle,
    }
}

/// What a call gives in the strict and in the permissive mode, with its mark. The strict
/// mode refuses only the late epochs.
#[track_caller]
fn both_modes<T>(late: bool, call: impl Fn(bool, *mut T, *mut u32) -> SidereonStatus) -> T {
    let mut degraded = 9;
    let mut out = MaybeUninit::uninit();
    let strict = call(false, out.as_mut_ptr(), &mut degraded);
    let expected = if late {
        SidereonStatus::Ut1OutsideCoverage
    } else {
        SidereonStatus::Ok
    };
    assert_eq!(strict, expected, "{}", last_message());
    assert_eq!(degraded, 0);
    let mut out = MaybeUninit::uninit();
    let status = call(true, out.as_mut_ptr(), ptr::null_mut());
    assert_eq!(status, SidereonStatus::Ok, "{}", last_message());
    let mut out = MaybeUninit::uninit();
    let status = call(true, out.as_mut_ptr(), &mut degraded);
    assert_eq!(status, SidereonStatus::Ok, "{}", last_message());
    assert_eq!(degraded, if late { AFTER } else { 0 });
    unsafe { out.assume_init() }
}

fn entries(report: &engine::DriftReport) -> String {
    format!("{report:?}")
}

unsafe fn drift(report: *mut SidereonReducedOrbitDriftReport) -> (String, usize) {
    let taken = Box::from_raw(report);
    (entries(&taken.inner), taken.requested_samples)
}

/// The samples of the source at its steps, taken from the engine.
fn truth(tle: *const SidereonTle, year: i32) -> Vec<SidereonEcefSample> {
    let options =
        reduced_orbit_source_drift_options_from_c(&SidereonReducedOrbitSourceDriftOptions {
            sampling: sampling(year),
            threshold_m: 1.0,
        });
    let source = engine::ReducedOrbitSource::Sgp4 {
        satellite: unsafe { &(*tle).satellite },
    };
    engine::sample_reduced_orbit_source_steps(
        source,
        options.sampling,
        engine::DEFAULT_MAX_SOURCE_STEPS,
        ValidityMode::Permissive,
    )
    .unwrap()
    .value
    .into_iter()
    .enumerate()
    .map(|(step, row)| {
        let sample = row.outcome.expect("a position");
        SidereonEcefSample {
            epoch: epoch(year, 5 * step as i32),
            x_m: sample.x_m,
            y_m: sample.y_m,
            z_m: sample.z_m,
        }
    })
    .collect()
}

#[test]
fn an_orbit_of_samples_states_the_use_of_ut1() {
    for (year, late) in [(2018, false), (2050, true)] {
        unsafe {
            let tle = satellite(year);
            let samples = truth(tle, year);
            let core: Vec<EcefSample> = samples.iter().map(ecef_sample_from_c).collect();
            let expected = engine::fit_with_validity(
                &core,
                TimeScale::Utc,
                reduced_orbit_model_from_c("test", "model", 0).unwrap(),
                ValidityMode::Permissive,
            )
            .unwrap()
            .value;
            let mut stats = MaybeUninit::<SidereonReducedOrbitFitStats>::uninit();
            let stats_out = stats.as_mut_ptr();
            let elements = both_modes(late, |permissive, out, degraded| {
                sidereon_reduced_orbit_fit_with_validity(
                    samples.as_ptr(),
                    samples.len(),
                    UTC,
                    0,
                    permissive,
                    out,
                    stats_out,
                    degraded,
                )
            });
            let core_elements = reduced_orbit_elements_from_c("test", &elements).unwrap();
            assert_eq!(core_elements, expected.elements);
            let stats = stats.assume_init();
            assert_eq!(
                (stats.rms_m, stats.max_m, stats.n_samples),
                (
                    expected.stats.rms_m,
                    expected.stats.max_m,
                    expected.stats.n_samples
                )
            );

            let at = epoch(year, 17);
            let mode = ValidityMode::Permissive;
            let core_at = calendar_epoch_from_c(&at);
            let frame =
                reduced_orbit_frame_from_c("test", "frame", SidereonReducedOrbitFrame::Ecef as u32)
                    .unwrap();
            let state = engine::position_velocity_with_validity(
                &core_elements,
                core_at,
                TimeScale::Utc,
                frame,
                mode,
            )
            .unwrap()
            .value;
            let ecef = SidereonReducedOrbitFrame::Ecef as u32;
            let position: [f64; 3] =
                both_modes(late, |permissive, out: *mut [f64; 3], degraded| {
                    sidereon_reduced_orbit_position_with_validity(
                        &elements,
                        &at,
                        UTC,
                        ecef,
                        permissive,
                        out.cast(),
                        degraded,
                    )
                });
            assert_eq!(position, state.0);
            let mut velocity = [0.0; 3];
            let velocity_out = velocity.as_mut_ptr();
            let position: [f64; 3] =
                both_modes(late, |permissive, out: *mut [f64; 3], degraded| {
                    sidereon_reduced_orbit_position_velocity_with_validity(
                        &elements,
                        &at,
                        UTC,
                        ecef,
                        permissive,
                        out.cast(),
                        velocity_out,
                        degraded,
                    )
                });
            assert_eq!((position, velocity), state);
            // The inertial frame does not read UT1.
            let mut degraded = 9;
            let mut inertial = [0.0; 3];
            assert_eq!(
                sidereon_reduced_orbit_position_with_validity(
                    &elements,
                    &at,
                    UTC,
                    SidereonReducedOrbitFrame::Gcrs as u32,
                    true,
                    inertial.as_mut_ptr(),
                    &mut degraded,
                ),
                SidereonStatus::Ok
            );
            assert_eq!(degraded, 0);

            let expected =
                engine::drift_with_validity(&core_elements, &core, TimeScale::Utc, 500.0, mode)
                    .unwrap()
                    .value;
            let report = both_modes(late, |permissive, out, degraded| {
                sidereon_reduced_orbit_drift_with_validity(
                    &elements,
                    samples.as_ptr(),
                    samples.len(),
                    UTC,
                    500.0,
                    permissive,
                    out,
                    degraded,
                )
            });
            assert_eq!(drift(report), (entries(&expected), samples.len()));

            let (t0, t1) = (epoch(year, 0), epoch(year, 90));
            let piecewise = both_modes(late, |permissive, out, degraded| {
                sidereon_reduced_orbit_fit_piecewise_with_validity(
                    samples.as_ptr(),
                    samples.len(),
                    UTC,
                    0,
                    &t0,
                    &t1,
                    2700,
                    permissive,
                    out,
                    degraded,
                )
            });
            let core_piecewise = engine::fit_piecewise_with_validity(
                &core,
                TimeScale::Utc,
                reduced_orbit_model_from_c("test", "model", 0).unwrap(),
                calendar_epoch_from_c(&t0),
                calendar_epoch_from_c(&t1),
                2700,
                mode,
            )
            .unwrap()
            .value;
            assert_eq!((*piecewise).inner, core_piecewise);
            let state = engine::piecewise_position_velocity_with_validity(
                &core_piecewise,
                core_at,
                TimeScale::Utc,
                frame,
                mode,
            )
            .unwrap()
            .value;
            let position: [f64; 3] =
                both_modes(late, |permissive, out: *mut [f64; 3], degraded| {
                    sidereon_reduced_orbit_piecewise_position_with_validity(
                        piecewise,
                        &at,
                        ecef,
                        permissive,
                        out.cast(),
                        degraded,
                    )
                });
            assert_eq!(position, state.0);
            let position: [f64; 3] =
                both_modes(late, |permissive, out: *mut [f64; 3], degraded| {
                    sidereon_reduced_orbit_piecewise_position_velocity_with_validity(
                        piecewise,
                        &at,
                        ecef,
                        permissive,
                        out.cast(),
                        velocity_out,
                        degraded,
                    )
                });
            assert_eq!((position, velocity), state);
            let expected = engine::piecewise_drift_with_validity(
                &core_piecewise,
                &core,
                TimeScale::Utc,
                500.0,
                mode,
            )
            .unwrap()
            .value;
            let report = both_modes(late, |permissive, out, degraded| {
                sidereon_reduced_orbit_piecewise_drift_with_validity(
                    piecewise,
                    samples.as_ptr(),
                    samples.len(),
                    500.0,
                    permissive,
                    out,
                    degraded,
                )
            });
            assert_eq!(drift(report), (entries(&expected), samples.len()));
            sidereon_reduced_orbit_piecewise_free(piecewise);
            sidereon_tle_free(tle);
        }
    }
}

#[test]
fn an_orbit_of_a_source_states_the_use_of_ut1() {
    for (year, late) in [(2018, false), (2050, true)] {
        unsafe {
            let tle = satellite(year);
            let source = of_tle(tle);
            let core_source = || engine::ReducedOrbitSource::Sgp4 {
                satellite: &(*tle).satellite,
            };
            let fit = SidereonReducedOrbitSourceFitOptions {
                sampling: sampling(year),
                model: 0,
            };
            let compare = SidereonReducedOrbitSourceDriftOptions {
                sampling: sampling(year),
                threshold_m: 500.0,
            };
            let mode = ValidityMode::Permissive;
            let mut stats = MaybeUninit::<SidereonReducedOrbitSourceFitStats>::uninit();
            let stats_out = stats.as_mut_ptr();
            let elements = both_modes(late, |permissive, out, degraded| {
                sidereon_reduced_orbit_fit_source_with_validity(
                    &source, &fit, 0, permissive, out, stats_out, degraded,
                )
            });
            let expected = engine::fit_reduced_orbit_source_with_validity(
                core_source(),
                reduced_orbit_source_fit_options_from_c("test", &fit).unwrap(),
                mode,
            )
            .unwrap()
            .value;
            let core_elements = reduced_orbit_elements_from_c("test", &elements).unwrap();
            assert_eq!(core_elements, expected.orbit.elements);
            let stats = stats.assume_init();
            assert_eq!(stats.requested_samples, expected.requested_samples);
            assert_eq!(stats.fit.rms_m, expected.orbit.stats.rms_m);

            let options = reduced_orbit_source_drift_options_from_c(&compare);
            let expected: Validated<engine::ReducedOrbitSourceDrift> =
                engine::drift_reduced_orbit_source_with_validity(
                    &core_elements,
                    core_source(),
                    options,
                    mode,
                )
                .unwrap();
            let steps = expected.value.requested_samples;
            let report = both_modes(late, |permissive, out, degraded| {
                sidereon_reduced_orbit_drift_source_with_validity(
                    &elements, UTC, &source, &compare, 0, permissive, out, degraded,
                )
            });
            assert_eq!(drift(report), (entries(&expected.value.report), steps));

            let mut stats = MaybeUninit::<SidereonReducedOrbitPiecewiseSourceFitStats>::uninit();
            let stats_out = stats.as_mut_ptr();
            let piecewise = both_modes(late, |permissive, out, degraded| {
                sidereon_reduced_orbit_fit_piecewise_source_with_validity(
                    &source, &fit, 2700.0, 0, permissive, out, stats_out, degraded,
                )
            });
            assert_eq!(stats.assume_init().requested_samples, steps);
            let report = both_modes(late, |permissive, out, degraded| {
                sidereon_reduced_orbit_piecewise_drift_source_with_validity(
                    piecewise, &source, &compare, 0, permissive, out, degraded,
                )
            });
            let expected = engine::drift_piecewise_reduced_orbit_source_with_validity(
                &(*piecewise).inner,
                core_source(),
                reduced_orbit_source_drift_options_from_c(&compare),
                mode,
            )
            .unwrap()
            .value;
            assert_eq!(drift(report), (entries(&expected.report), steps));

            // The number of steps can be limited: 19 of them, from 0 to 90 minutes.
            assert_eq!(steps, 19);
            let mut out = ptr::null_mut();
            let mut limited = |max_steps| {
                let status = sidereon_reduced_orbit_drift_source_with_validity(
                    &elements,
                    UTC,
                    &source,
                    &compare,
                    max_steps,
                    true,
                    &mut out,
                    ptr::null_mut(),
                );
                if !out.is_null() {
                    drift(out);
                }
                status
            };
            assert_eq!(limited(18), SidereonStatus::InvalidArgument);
            assert_eq!(limited(19), SidereonStatus::Ok);
            sidereon_reduced_orbit_piecewise_free(piecewise);
            sidereon_tle_free(tle);
        }
    }
}

/// An orbit in GPS time has another place in UTC, 18 s apart.
#[test]
fn an_orbit_in_another_time_scale_than_the_source_is_refused() {
    unsafe {
        let tle = satellite(2018);
        let source = of_tle(tle);
        let samples = truth(tle, 2018);
        let compare = SidereonReducedOrbitSourceDriftOptions {
            sampling: sampling(2018),
            threshold_m: 500.0,
        };
        let mut elements = MaybeUninit::uninit();
        let mut stats = MaybeUninit::uninit();
        assert_eq!(
            sidereon_reduced_orbit_fit(
                samples.as_ptr(),
                samples.len(),
                GPST,
                0,
                elements.as_mut_ptr(),
                stats.as_mut_ptr(),
            ),
            SidereonStatus::Ok
        );
        let elements = elements.assume_init();
        let mut report = ptr::null_mut();
        let refused = |status| {
            assert_eq!(status, SidereonStatus::InvalidArgument);
            let message = last_message();
            assert!(
                message.contains("GPS") && message.contains("UTC"),
                "{message}"
            );
        };
        refused(sidereon_reduced_orbit_drift_source_with_validity(
            &elements,
            GPST,
            &source,
            &compare,
            0,
            false,
            &mut report,
            ptr::null_mut(),
        ));
        assert!(report.is_null());

        let (t0, t1) = (epoch(2018, 0), epoch(2018, 90));
        let mut piecewise = ptr::null_mut();
        assert_eq!(
            sidereon_reduced_orbit_fit_piecewise(
                samples.as_ptr(),
                samples.len(),
                GPST,
                0,
                &t0,
                &t1,
                2700,
                &mut piecewise,
            ),
            SidereonStatus::Ok
        );
        refused(sidereon_reduced_orbit_piecewise_drift_source_with_validity(
            piecewise,
            &source,
            &compare,
            0,
            false,
            &mut report,
            ptr::null_mut(),
        ));
        refused(sidereon_reduced_orbit_piecewise_drift_tle_source(
            piecewise,
            tle,
            &compare,
            &mut report,
        ));
        assert!(report.is_null());
        sidereon_reduced_orbit_piecewise_free(piecewise);

        // One source, and a satellite only with the product that has it.
        let product = SidereonSp3::new(
            Sp3::parse(include_bytes!(
                "../tests/fixtures/sp3/GRG0MGXFIN_20201760000_01D_15M_ORB.SP3"
            ))
            .expect("product"),
        );
        let g01 = c"G01".as_ptr();
        for (sp3, sat_id, tle, text) in [
            (ptr::null(), ptr::null(), ptr::null(), "exactly one"),
            (&raw const product, g01, tle.cast_const(), "exactly one"),
            (ptr::null(), g01, tle.cast_const(), "sat_id"),
        ] {
            let source = SidereonReducedOrbitSource { sp3, sat_id, tle };
            let status = sidereon_reduced_orbit_drift_source_with_validity(
                &elements,
                UTC,
                &source,
                &compare,
                0,
                false,
                &mut report,
                ptr::null_mut(),
            );
            assert_eq!(status, SidereonStatus::InvalidArgument);
            assert!(last_message().contains(text), "{}", last_message());
        }
        let source = SidereonReducedOrbitSource {
            sp3: &product,
            sat_id: g01,
            tle: ptr::null(),
        };
        let at = |hour| SidereonCalendarEpoch {
            year: 2020,
            month: 6,
            day: 24,
            hour,
            minute: 0,
            second: 0.0,
        };
        let fit = SidereonReducedOrbitSourceFitOptions {
            sampling: SidereonReducedOrbitSourceSampling {
                t0: at(1),
                t1: at(13),
                cadence_s: 900.0,
            },
            model: 0,
        };
        let mut elements = MaybeUninit::uninit();
        let mut stats = MaybeUninit::uninit();
        let status = sidereon_reduced_orbit_fit_source_with_validity(
            &source,
            &fit,
            0,
            false,
            elements.as_mut_ptr(),
            stats.as_mut_ptr(),
            ptr::null_mut(),
        );
        assert_eq!(status, SidereonStatus::Ok, "{}", last_message());
        assert_eq!(stats.assume_init().requested_samples, 49);
        sidereon_tle_free(tle);
    }
}
