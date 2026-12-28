//! Difference quotients of own accelerations, fields from coefficients and the corrections
//! of the solid Earth tides.

use super::*;
use crate::force_models::*;
use crate::gravity_field::*;
use crate::iers2010::*;
use crate::own_forces::*;
use crate::source_positioning_tests::last_message;
use sidereon_core::astro::forces::{SolidEarthPoleTideGravity, SolidEarthTideGravity};
use sidereon_core::astro::propagator::PropagationContext;
use std::ffi::c_void;
use std::mem::MaybeUninit;

const MU: f64 = 398_600.441_5;
const STATE: SidereonCartesianState = SidereonCartesianState {
    epoch_s: 646_272_000.0,
    position_km: [6_700.0, -1_200.0, 900.0],
    velocity_km_s: [1.1, 7.2, 0.4],
};

fn ok(status: SidereonStatus) {
    assert_eq!(status, SidereonStatus::Ok, "{}", last_message());
}

fn filled<T>(call: impl FnOnce(*mut T) -> SidereonStatus) -> T {
    let mut out = MaybeUninit::<T>::zeroed();
    ok(call(out.as_mut_ptr()));
    unsafe { out.assume_init() }
}

/// Run `body` with a context that has an Earth orientation around the epoch of STATE.
fn with_orientation(body: impl FnOnce(&SidereonPropagationContext)) {
    let samples = [59_024, 59_025, 59_026].map(|mjd_utc| SidereonIers2010EopSample {
        mjd_utc,
        xp_arcsec: 0.1,
        yp_arcsec: 0.2,
        ut1_minus_utc_s: -0.2,
        lod_s: 0.001,
        dx_arcsec: 0.0,
        dy_arcsec: 0.0,
        has_pole_rates: false,
        pole_rates_rad_s: [0.0; 2],
    });
    let provider = filled(|out| unsafe {
        sidereon_iers2010_earth_orientation_provider_new(samples.as_ptr(), samples.len(), out)
    });
    body(&SidereonPropagationContext {
        de_ephemeris: ptr::null(),
        earth_orientation: provider,
    });
    unsafe { sidereon_iers2010_earth_orientation_provider_free(provider) };
}

struct Force {
    calls: usize,
    failing: usize,
}

/// Two-body gravity and a drag of parameters[0] times the velocity.
unsafe extern "C" fn drag(
    user_data: *mut c_void,
    state: *const SidereonCartesianState,
    parameters: *const f64,
    parameter_count: usize,
    out: *mut f64,
) -> i32 {
    let force = &mut *user_data.cast::<Force>();
    force.calls += 1;
    if force.calls == force.failing {
        return -4;
    }
    let state = &*state;
    assert_eq!(state.epoch_s, STATE.epoch_s);
    let drag = if parameter_count == 0 {
        assert!(parameters.is_null());
        0.0
    } else {
        *parameters
    };
    let [x, y, z] = state.position_km;
    let r = (x * x + y * y + z * z).sqrt();
    for axis in 0..3 {
        *out.add(axis) =
            -MU * state.position_km[axis] / (r * r * r) - drag * state.velocity_km_s[axis];
    }
    0
}

unsafe extern "C" fn silent(
    _: *mut c_void,
    _: *const SidereonCartesianState,
    _: *const f64,
    _: usize,
    _: *mut f64,
) -> i32 {
    0
}

fn assert_close(found: &[f64; 9], expected: &[f64; 9], tolerance: f64) {
    for (found, expected) in found.iter().zip(expected) {
        assert!((found - expected).abs() <= tolerance, "{found} {expected}");
    }
}

#[test]
fn difference_quotients_agree_with_the_derivatives() {
    let two_body = filled(|out| unsafe { sidereon_two_body_gravity_new(MU, out) });
    let exact: SidereonAccelerationPartials = filled(|out| unsafe {
        sidereon_force_model_acceleration_partials(
            two_body,
            STATE,
            ptr::null(),
            0,
            ptr::null(),
            out,
        )
    });
    let of_model: SidereonAccelerationPartials = filled(|out| unsafe {
        sidereon_force_model_difference_quotient_partials(
            two_body,
            &STATE,
            ptr::null(),
            0,
            ptr::null(),
            out,
        )
    });
    let mut force = Force {
        calls: 0,
        failing: 0,
    };
    let of_function: SidereonAccelerationPartials = filled(|out| unsafe {
        sidereon_acceleration_difference_quotient_partials(
            Some(drag),
            ptr::from_mut(&mut force).cast(),
            &STATE,
            &0.25,
            1,
            out,
        )
    });
    assert_eq!(force.calls, 12);
    // The derivatives are of the size 2.5e-6 per second squared.
    assert_close(&of_model.wrt_position, &exact.wrt_position, 1.0e-12);
    assert_close(&of_function.wrt_position, &exact.wrt_position, 1.0e-12);
    assert_eq!(of_model.wrt_velocity, [0.0; 9]);
    assert_close(
        &of_function.wrt_velocity,
        &[-0.25, 0.0, 0.0, 0.0, -0.25, 0.0, 0.0, 0.0, -0.25],
        1.0e-8,
    );
    unsafe { sidereon_force_model_free(two_body) };
}

#[test]
fn an_own_acceleration_that_fails_is_refused() {
    let mut out: SidereonAccelerationPartials = unsafe { std::mem::zeroed() };
    let mut call = |function, failing| {
        let mut force = Force { calls: 0, failing };
        let status = unsafe {
            sidereon_acceleration_difference_quotient_partials(
                function,
                ptr::from_mut(&mut force).cast(),
                &STATE,
                ptr::null(),
                0,
                &mut out,
            )
        };
        (status, force.calls)
    };
    assert_eq!(call(Some(drag), 0), (SidereonStatus::Ok, 12));
    assert_eq!(call(Some(drag), 5), (SidereonStatus::InvalidArgument, 5));
    assert!(last_message().ends_with("function returned -4"));
    assert_eq!(call(None, 0).0, SidereonStatus::NullPointer);
    assert_ne!(call(Some(silent), 0).0, SidereonStatus::Ok);
    assert!(last_message().contains("not finite"), "{}", last_message());
}

#[test]
fn a_field_from_coefficients_is_the_field_they_come_from() {
    unsafe {
        let egm96 = filled(|out| sidereon_spherical_harmonic_gravity_egm96(4, 3, out));
        let info: SidereonSphericalHarmonicGravityInfo =
            filled(|out| sidereon_spherical_harmonic_gravity_info(egm96, out));
        assert_eq!((info.max_degree, info.max_order), (4, 3));
        assert_eq!(
            info.tide_system,
            crate::ephemeris::SidereonGravityTideSystem::TideFree as u32
        );
        let mut rows = Vec::new();
        for degree in 2..=4_u16 {
            for order in 0..=degree.min(3) {
                let row: SidereonOptionalHarmonicCoefficient = filled(|out| {
                    sidereon_spherical_harmonic_gravity_coefficient_at(
                        egm96, degree, order, 0.0, out,
                    )
                });
                rows.push(SidereonSphericalHarmonicCoefficient {
                    degree,
                    order,
                    c: row.coefficient.c,
                    s: row.coefficient.s,
                });
            }
        }
        // One above the degree is left out.
        rows.push(SidereonSphericalHarmonicCoefficient {
            degree: 5,
            order: 0,
            c: 1.0e-7,
            s: 0.0,
        });
        let create = |rows: &[SidereonSphericalHarmonicCoefficient], tide_system, out| {
            sidereon_spherical_harmonic_gravity_from_coefficients(
                info.mu_km3_s2,
                info.reference_radius_km,
                4,
                3,
                rows.as_ptr(),
                rows.len(),
                tide_system,
                out,
            )
        };
        let own = filled(|out| create(&rows, info.tide_system, out));
        let equal: bool = filled(|out| sidereon_spherical_harmonic_gravity_equal(egm96, own, out));
        assert!(equal);

        let mut out = ptr::NonNull::dangling().as_ptr();
        let twice = [rows[0], rows[0]];
        assert_eq!(create(&twice, 0, &mut out), SidereonStatus::InvalidArgument);
        assert!(out.is_null());
        assert_eq!(create(&rows, 99, &mut out), SidereonStatus::InvalidArgument);

        let options: SidereonSolidEarthTideOptions =
            filled(|out| sidereon_solid_earth_tide_options_for_geopotential(own, out));
        assert_eq!(options.mu_earth_km3_s2, info.mu_km3_s2);
        assert_eq!(options.reference_radius_km, info.reference_radius_km);
        sidereon_spherical_harmonic_gravity_free(own);
        sidereon_spherical_harmonic_gravity_free(egm96);
    }
}

fn found_nothing() -> Rows {
    unsafe { std::mem::zeroed() }
}

type Rows = [SidereonSphericalHarmonicCoefficient; SIDEREON_SOLID_EARTH_TIDE_COEFFICIENT_COUNT];

fn bits(rows: impl IntoIterator<Item = (u16, u16, f64, f64)>) -> Vec<(u16, u16, u64, u64)> {
    rows.into_iter()
        .map(|(n, m, c, s)| (n, m, c.to_bits(), s.to_bits()))
        .collect()
}

#[test]
fn tide_corrections_are_those_of_the_engine() {
    let defaults: SidereonSolidEarthTideOptions =
        filled(|out| unsafe { sidereon_solid_earth_tide_options_init(out) });
    let mut steady = defaults;
    steady.frequency_dependent = false;
    let engine_steady = SolidEarthTideGravity {
        frequency_dependent: false,
        ..Default::default()
    };
    with_orientation(|stated| {
        let context = unsafe { force_context_from_c(stated, PropagationContext::default()) };
        for (options, tide) in [
            (ptr::null(), SolidEarthTideGravity::default()),
            (ptr::from_ref(&defaults), SolidEarthTideGravity::default()),
            (ptr::from_ref(&steady), engine_steady),
        ] {
            let found: Rows = filled(|out: *mut Rows| unsafe {
                sidereon_solid_earth_tide_coefficient_corrections_at_epoch(
                    options,
                    STATE.epoch_s,
                    stated,
                    out.cast(),
                )
            });
            let expected = tide
                .coefficient_corrections_at_epoch(STATE.epoch_s, &context)
                .unwrap();
            assert_eq!(
                bits(found.map(|row| (row.degree, row.order, row.c, row.s))),
                bits(expected.map(|row| (row.degree, row.order, row.c, row.s)))
            );
            assert_eq!((found[0].degree, found[0].order), (2, 0));
        }
        let mut rows: Rows = found_nothing();
        // Without an orientation there are no corrections.
        assert_eq!(
            unsafe {
                sidereon_solid_earth_tide_coefficient_corrections_at_epoch(
                    ptr::null(),
                    STATE.epoch_s,
                    ptr::null(),
                    rows.as_mut_ptr(),
                )
            },
            SidereonStatus::InvalidArgument
        );
    });

    let sun = [1.2e8, -8.0e7, 3.0e7];
    let moon = [-3.1e5, 2.0e5, 9.0e4];
    let found: Rows = filled(|out: *mut Rows| unsafe {
        sidereon_solid_earth_tide_coefficient_corrections_for_bodies(
            ptr::null(),
            sun.as_ptr(),
            moon.as_ptr(),
            out.cast(),
        )
    });
    let expected = SolidEarthTideGravity::default()
        .coefficient_corrections_for_body_fixed_bodies(sun, moon)
        .unwrap();
    assert_eq!(
        bits(found.map(|row| (row.degree, row.order, row.c, row.s))),
        bits(expected.map(|row| (row.degree, row.order, row.c, row.s)))
    );
}

#[test]
fn tide_options_change_the_force_and_are_checked() {
    let mut options: SidereonSolidEarthTideOptions =
        filled(|out| unsafe { sidereon_solid_earth_tide_options_init(out) });
    with_orientation(|context| {
        let acceleration = |model: *mut SidereonForceModel| {
            let found: SidereonVector3 = filled(|out| unsafe {
                sidereon_force_model_acceleration(model, STATE, context, out)
            });
            unsafe { sidereon_force_model_free(model) };
            found.xyz.map(f64::to_bits)
        };
        let with = |options: *const SidereonSolidEarthTideOptions| {
            acceleration(filled(|out| unsafe {
                sidereon_solid_earth_tide_gravity_new_with_options(options, out)
            }))
        };
        let plain = acceleration(filled(|out| unsafe {
            sidereon_solid_earth_tide_gravity_new(options.tide_system, out)
        }));
        assert_eq!(with(ptr::null()), plain);
        assert_eq!(with(&options), plain);
        options.gm_moon_km3_s2 *= 2.0;
        assert_ne!(with(&options), plain);
    });

    let mut out = ptr::null_mut();
    for change in [
        |o: &mut SidereonSolidEarthTideOptions| o.gm_sun_km3_s2 = 0.0,
        |o: &mut SidereonSolidEarthTideOptions| o.mu_earth_km3_s2 = f64::NAN,
        |o: &mut SidereonSolidEarthTideOptions| o.reference_radius_km = -1.0,
        |o: &mut SidereonSolidEarthTideOptions| o.tide_system = 77,
    ] {
        let mut changed = options;
        change(&mut changed);
        let status =
            unsafe { sidereon_solid_earth_tide_gravity_new_with_options(&changed, &mut out) };
        assert_eq!(status, SidereonStatus::InvalidArgument);
        assert!(out.is_null());
    }
}

/// The pole tide gives the correction of the engine, and its force takes own constants.
#[test]
fn the_pole_tide_gives_its_correction_and_takes_constants() {
    let time: SidereonTimeScales = filled(|out| unsafe {
        crate::time_convert::sidereon_timescales_from_utc_unix_microseconds(
            1_593_000_000_000_000,
            out,
        )
    });
    let found: SidereonSphericalHarmonicCoefficient = filled(|out| unsafe {
        sidereon_solid_earth_pole_tide_coefficient_correction(&time, 0.1, 0.35, out)
    });
    let pole = crate::frame::polar_motion_from_arcsec("test", 0.1, 0.35).unwrap();
    let expected = SolidEarthPoleTideGravity::default()
        .coefficient_correction(time.to_core("test").unwrap(), pole)
        .unwrap();
    assert_eq!((found.degree, found.order), (2, 1));
    assert_eq!(
        [found.c, found.s].map(f64::to_bits),
        [expected.c, expected.s].map(f64::to_bits)
    );
    assert!(found.c != 0.0 && found.s != 0.0);
    let mut out = found;
    assert_eq!(
        unsafe {
            sidereon_solid_earth_pole_tide_coefficient_correction(&time, f64::NAN, 0.35, &mut out)
        },
        SidereonStatus::InvalidArgument
    );
    assert_eq!((out.degree, out.c), (0, 0.0));

    with_orientation(|stated| {
        let acceleration = |model: *mut SidereonForceModel| {
            let found: SidereonVector3 = filled(|out| unsafe {
                sidereon_force_model_acceleration(model, STATE, stated, out)
            });
            unsafe { sidereon_force_model_free(model) };
            found.xyz
        };
        let own = |mu, radius| {
            acceleration(filled(|out| unsafe {
                sidereon_solid_earth_pole_tide_gravity_new_with_constants(mu, radius, out)
            }))
        };
        let constants = SolidEarthPoleTideGravity::default();
        let (mu, radius) = (constants.mu_earth_km3_s2, constants.reference_radius_km);
        let plain = acceleration(filled(|out| unsafe {
            sidereon_solid_earth_pole_tide_gravity_new(out)
        }));
        assert_eq!(own(mu, radius), plain);
        assert_ne!(own(mu, 2.0 * radius), plain);
    });
    for (mu, radius) in [(0.0, 6_378.0), (MU, f64::NAN)] {
        let mut out = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_solid_earth_pole_tide_gravity_new_with_constants(mu, radius, &mut out)
            },
            SidereonStatus::InvalidArgument
        );
        assert!(out.is_null());
    }
}
