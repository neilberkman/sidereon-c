//! The parts of a propagation and the steps of an orbit source.

use super::*;
use crate::ephemeris::*;
use crate::force_models::*;
use crate::gravity_field::*;
use crate::iers2010::*;
use crate::orbit_steps::*;
use crate::reduced::*;
use crate::source_positioning_tests::last_message;
use crate::tle::*;
use std::mem::MaybeUninit;

const STATE: SidereonCartesianState = SidereonCartesianState {
    epoch_s: 0.0,
    position_km: [7000.0, 0.0, 0.0],
    velocity_km_s: [0.0, 7.5, 1.0],
};

#[test]
fn a_continuous_output_has_the_steps_and_states_of_the_propagation() {
    let mut config = default_state_propagation_config();
    config.epoch_s = STATE.epoch_s;
    config.position_km = STATE.position_km;
    config.velocity_km_s = STATE.velocity_km_s;
    config.force_model = SidereonPropagationForceModel::TwoBody as u32;
    let mut last = MaybeUninit::uninit();
    let mut dense = ptr::null_mut();
    let mut state = MaybeUninit::<SidereonCartesianState>::uninit();
    unsafe {
        assert_eq!(
            sidereon_propagate_state_with_dense_output(
                &config,
                600.0,
                ptr::null(),
                ptr::null(),
                0,
                last.as_mut_ptr(),
                &mut dense
            ),
            SidereonStatus::Ok,
            "{}",
            last_message()
        );
        let (mut written, mut required) = (0, 0);
        assert_eq!(
            sidereon_dense_output_segments(dense, ptr::null_mut(), 0, &mut written, &mut required),
            SidereonStatus::Ok
        );
        let mut segments = Vec::with_capacity(required);
        assert_eq!(
            sidereon_dense_output_segments(
                dense,
                segments.as_mut_ptr(),
                required,
                &mut written,
                &mut required
            ),
            SidereonStatus::Ok
        );
        segments.set_len(written);
        let first: &SidereonDenseSegment = &segments[0];
        assert_eq!(first.start.position_km, STATE.position_km);
        let total: f64 = segments.iter().map(|segment| segment.step_s).sum();
        assert!((total - 600.0).abs() < 1e-9);

        // The first stage is the derivative at the start.
        let (mut model, mut derivative) = (ptr::null_mut(), MaybeUninit::uninit());
        assert_eq!(
            sidereon_two_body_gravity_new(MU_EARTH, &mut model),
            SidereonStatus::Ok
        );
        assert_eq!(
            sidereon_state_propagation_derivative(
                model,
                STATE,
                ptr::null(),
                derivative.as_mut_ptr()
            ),
            SidereonStatus::Ok
        );
        let derivative = derivative.assume_init();
        assert_eq!(derivative.position_rate_km_s, STATE.velocity_km_s);
        // The epochs in the segment are rounded to a double.
        let near = |a: [f64; 3], b: [f64; 3]| {
            let far = |(a, b): (f64, f64)| (a - b).abs() > 1e-8 * a.abs();
            !a.into_iter().zip(b).any(far)
        };
        let stage = first.stages[0];
        assert!(near(
            derivative.position_rate_km_s,
            stage.position_rate_km_s
        ));
        assert!(near(
            derivative.velocity_rate_km_s2,
            stage.velocity_rate_km_s2
        ));
        sidereon_force_model_free(model);

        assert_eq!(
            sidereon_dense_output_eval(dense, 600.0, state.as_mut_ptr()),
            SidereonStatus::Ok
        );
        assert_eq!(
            state.assume_init().position_km,
            last.assume_init().position_km
        );
        let middle = (*dense).inner.eval(123.0).unwrap();
        assert_eq!(
            sidereon_dense_output_eval(dense, 123.0, state.as_mut_ptr()),
            SidereonStatus::Ok
        );
        assert_eq!(state.assume_init().velocity_km_s, middle.velocity_array());
        for outside in [601.0, f64::NAN] {
            assert_eq!(
                sidereon_dense_output_eval(dense, outside, state.as_mut_ptr()),
                SidereonStatus::InvalidArgument
            );
        }
        sidereon_dense_output_free(dense);
    }
}

/// The record belongs to one call: a later one without such an instant clears it.
#[test]
fn a_force_after_the_ut1_table_is_reported() {
    // 2025-11-21 and the day after; the state is of 2028.
    let samples = [61_000, 61_001].map(|mjd_utc| SidereonIers2010EopSample {
        mjd_utc,
        xp_arcsec: 0.1,
        yp_arcsec: 0.3,
        ut1_minus_utc_s: 0.05,
        lod_s: 0.0,
        dx_arcsec: 0.0,
        dy_arcsec: 0.0,
        has_pole_rates: false,
        pole_rates_rad_s: [0.0; 2],
    });
    let late = SidereonCartesianState {
        epoch_s: 883_569_600.0,
        ..STATE
    };
    let inside = SidereonCartesianState {
        // Noon of the first day.
        epoch_s: (61_000.0 - 51_544.5) * 86_400.0 + 43_200.0,
        ..STATE
    };
    let (mut strict, mut permissive) = (ptr::null_mut(), ptr::null_mut());
    let (mut gravity, mut model) = (ptr::null_mut(), ptr::null_mut());
    let mut degraded = 9;
    unsafe {
        assert_eq!(
            sidereon_iers2010_earth_orientation_provider_new(samples.as_ptr(), 2, &mut strict),
            SidereonStatus::Ok,
            "{}",
            last_message()
        );
        assert_eq!(
            sidereon_iers2010_earth_orientation_provider_with_validity(
                strict,
                true,
                &mut permissive
            ),
            SidereonStatus::Ok
        );
        assert_eq!(
            sidereon_spherical_harmonic_gravity_egm96(4, 4, &mut gravity),
            SidereonStatus::Ok
        );
        assert_eq!(
            sidereon_spherical_harmonic_gravity_as_force_model(gravity, &mut model),
            SidereonStatus::Ok
        );
        let mut run = |provider, state, expected, code: SidereonUt1Degradation| {
            let context = SidereonPropagationContext {
                de_ephemeris: ptr::null(),
                earth_orientation: provider,
            };
            let mut out = MaybeUninit::uninit();
            let status =
                sidereon_force_model_acceleration(model, state, &context, out.as_mut_ptr());
            assert_eq!(status, expected, "{}", last_message());
            assert_eq!(
                sidereon_last_propagation_ut1_degraded(&mut degraded),
                SidereonStatus::Ok
            );
            assert_eq!(degraded, code as u32);
        };
        use SidereonUt1Degradation::{AfterCoverage, None};
        run(permissive, late, SidereonStatus::Ok, AfterCoverage);
        run(permissive, inside, SidereonStatus::Ok, None);
        run(strict, late, SidereonStatus::Ut1OutsideCoverage, None);
        sidereon_force_model_free(model);
        sidereon_spherical_harmonic_gravity_free(gravity);
        sidereon_iers2010_earth_orientation_provider_free(permissive);
        sidereon_iers2010_earth_orientation_provider_free(strict);
    }
}

#[test]
fn a_step_of_a_source_has_a_position_or_its_reason() {
    let epoch = |month, day, minute| SidereonCalendarEpoch {
        year: 2018,
        month,
        day,
        hour: 0,
        minute,
        second: 0.0,
    };
    let sampling = |t0, t1| SidereonReducedOrbitSourceSampling {
        t0,
        t1,
        cadence_s: 60.0,
    };
    let near = sampling(epoch(7, 4, 0), epoch(7, 4, 2));
    // Days later the drag of the second satellite has brought it down.
    let later = sampling(epoch(9, 1, 0), epoch(9, 1, 2));
    let lines = [
        c"1 25544U 98067A   18184.80969102  .00001614  00000-0  31745-4 0  9993",
        c"1 25544U 98067A   18184.80969102  .00001614  00000-0  99999-1 0  9999",
    ];
    let line2 = c"2 25544  51.6414 295.8524 0003435 262.6267 204.2868 15.54005638121106";
    let read = |steps| unsafe {
        let mut rows = [MaybeUninit::<SidereonOrbitSourceStep>::uninit(); 3];
        let (mut written, mut required) = (0, 0);
        assert_eq!(
            sidereon_orbit_source_steps_values(
                steps,
                rows.as_mut_ptr().cast(),
                3,
                &mut written,
                &mut required
            ),
            SidereonStatus::Ok
        );
        assert_eq!((written, required), (3, 3));
        rows.map(|row| row.assume_init())
    };
    unsafe {
        let [good, down] = lines.map(|line1| {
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
        });
        let mut degraded = 9;
        let mut steps = ptr::null_mut();
        let mut sample = |tle, window: &SidereonReducedOrbitSourceSampling, max_steps, out| {
            sidereon_orbit_source_steps_from_tle(
                tle,
                window,
                max_steps,
                ptr::null(),
                &mut degraded,
                out,
            )
        };
        assert_eq!(sample(good, &near, 0, &mut steps), SidereonStatus::Ok);
        let rows = read(steps);
        for (minute, row) in rows.iter().enumerate() {
            assert_eq!((row.kind, row.epoch.minute), (0, minute as i32));
            let radius = row
                .position_ecef_m
                .map(|x| x * x)
                .iter()
                .sum::<f64>()
                .sqrt();
            assert!((6.7e6..6.9e6).contains(&radius), "{radius}");
        }
        let (mut written, mut required) = (0, 0);
        let mut payload = [0; 512];
        let mut detail = |steps, index| {
            sidereon_orbit_source_steps_error_payload(
                steps,
                index,
                payload.as_mut_ptr(),
                512,
                &mut written,
                &mut required,
            )
        };
        assert_eq!(detail(steps, 0), SidereonStatus::InvalidArgument);
        sidereon_orbit_source_steps_free(steps);

        assert_eq!(sample(down, &later, 0, &mut steps), SidereonStatus::Ok);
        let rows = read(steps);
        assert!(rows
            .iter()
            .all(|row| row.kind == SidereonOrbitSourceStepKind::Sgp4 as u32));
        assert_eq!(detail(steps, 2), SidereonStatus::Ok);
        let payload: serde_json::Value =
            serde_json::from_slice(&payload[..written]).expect("a payload");
        assert_eq!(payload["kind"], "sgp4");
        assert!(payload["error"]["kind"].is_string());
        sidereon_orbit_source_steps_free(steps);

        assert_eq!(
            sample(good, &near, 2, &mut steps),
            SidereonStatus::InvalidArgument
        );
        assert!(steps.is_null());
        sidereon_tle_free(good);
        sidereon_tle_free(down);
    }
}
