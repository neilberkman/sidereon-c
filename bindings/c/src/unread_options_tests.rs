//! A stated field that the chosen mode does not read is refused by name.

use super::*;
use crate::option_defaults::*;
use crate::ppp::*;
use crate::rtk::*;
use crate::signal::*;
use crate::solve::*;
use crate::sp3::*;
use crate::spp::*;
use crate::tropo::*;

unsafe fn init<T>(function: unsafe extern "C" fn(*mut T) -> SidereonStatus) -> T {
    let mut out = std::mem::MaybeUninit::uninit();
    assert_eq!(function(out.as_mut_ptr()), SidereonStatus::Ok);
    out.assume_init()
}

fn last_error() -> String {
    let mut message = [0u8; 512];
    let length = unsafe { sidereon_last_error_message(message.as_mut_ptr().cast(), message.len()) };
    String::from_utf8(message[..length].to_vec()).expect("UTF-8 message")
}

#[track_caller]
fn refused<T>(result: Result<T, SidereonStatus>, field: &str) {
    assert_eq!(result.err(), Some(SidereonStatus::InvalidArgument));
    let message = last_error();
    assert!(message.contains(field), "{message}");
}

#[test]
fn single_point_inputs() {
    unsafe {
        let mut inputs = init(sidereon_spp_inputs_v3_init);
        inputs.base.base.troposphere = true;
        inputs.base.base.pressure_hpa = 990.0;
        inputs.base.base.temperature_k = 280.0;
        inputs.base.base.relative_humidity = 0.4;
        assert!(build_spp_solve_inputs_v3("test", &inputs).is_ok());
        inputs.models.troposphere_model = SidereonTroposphereModel::Rtklib as u32;
        refused(build_spp_solve_inputs_v3("test", &inputs), "pressure_hpa");
        // Without the correction the weather and the model have no use at all.
        inputs.base.base.troposphere = false;
        assert!(build_spp_solve_inputs_v3("test", &inputs).is_ok());

        inputs.base.base.ionosphere = true;
        let fast = NequickGArithmetic::Fast;
        let klobuchar = build_spp_solve_inputs_v3("test", &inputs).expect("valid inputs");
        let source = &sidereon_core::ephemeris::BroadcastEphemeris::new(Vec::new()).expect("store");
        refused(
            reject_unused_nequick_g_arithmetic("test", fast, source, [&klobuchar]),
            "nequick_g_arithmetic",
        );
        inputs.galileo_nequick.present = true;
        inputs.galileo_nequick.ai0 = 60.0;
        let nequick = build_spp_solve_inputs_v3("test", &inputs).expect("valid inputs");
        // One solve of several that reads it is enough.
        assert!(
            reject_unused_nequick_g_arithmetic("test", fast, source, [&klobuchar, &nequick])
                .is_ok()
        );
    }
}

/// The init functions state no weather. The sea-level values are stated ones.
#[test]
fn stated_weather() {
    use sidereon_core::atmosphere::troposphere::Met;
    unsafe {
        let sea_level = init(sidereon_met_init);
        assert_eq!(
            [
                sea_level.pressure_hpa,
                sea_level.temperature_k,
                sea_level.relative_humidity
            ],
            [1013.25, 288.15, 0.5]
        );

        let mut inputs = init(sidereon_spp_inputs_v3_init);
        inputs.base.base.troposphere = true;
        inputs.models.troposphere_model = SidereonTroposphereModel::Rtklib as u32;
        let built = build_spp_solve_inputs_v3("test", &inputs).expect("no weather");
        assert_eq!(built.met, SurfaceMet::UNSTATED);
        inputs.base.base.pressure_hpa = sea_level.pressure_hpa;
        inputs.base.base.temperature_k = sea_level.temperature_k;
        inputs.base.base.relative_humidity = sea_level.relative_humidity;
        refused(build_spp_solve_inputs_v3("test", &inputs), "pressure_hpa");
        inputs.models.troposphere_model = SidereonTroposphereModel::SaastamoinenNiell as u32;
        let built = build_spp_solve_inputs_v3("test", &inputs).expect("sea-level weather");
        assert_eq!(built.met, SurfaceMet::STANDARD_SEA_LEVEL);

        let mut tropo = init(sidereon_ppp_float_config_init).tropo;
        tropo.enabled = true;
        let built = ppp_tropo_from_c("test", &tropo).expect("no weather");
        assert_eq!(built.met, Met::UNSTATED);
        tropo.pressure_hpa = 1013.25;
        assert_eq!(
            ppp_tropo_from_c("test", &tropo).err(),
            Some(SidereonStatus::InvalidArgument)
        );
        tropo.temperature_k = 288.15;
        tropo.relative_humidity = 0.5;
        let built = ppp_tropo_from_c("test", &tropo).expect("sea-level weather");
        assert_eq!(built.met, Met::STANDARD_SEA_LEVEL);
    }
}

#[test]
fn rtk_configurations() {
    let config = default_rtk_static_arc_config();
    assert!(rtk_static_arc_config_from_c("test", &config).is_ok());
    let mut zeros = config;
    zeros.arc.baseline_prior_sigma_m = 0.0;
    zeros.arc.update_options.ratio_threshold = 0.0;
    assert!(rtk_static_arc_config_from_c("test", &zeros).is_ok());

    let mut changed = config;
    changed.arc.update_options.ratio_threshold = 2.5;
    refused(
        rtk_static_arc_config_from_c("test", &changed),
        "update_options.ratio_threshold",
    );
    changed = config;
    changed.arc.ambiguity_prior_sigma_m = 12.0;
    refused(
        rtk_static_arc_config_from_c("test", &changed),
        "ambiguity_prior_sigma_m",
    );
    changed = config;
    changed.fixed_options.partial_ambiguity_resolution = false;
    changed.fixed_options.partial_min_ambiguities += 1;
    refused(
        rtk_static_arc_config_from_c("test", &changed),
        "partial_min_ambiguities",
    );
    changed = config;
    changed.arc.reference_satellite = c"G01".as_ptr();
    refused(
        rtk_static_arc_config_from_c("test", &changed),
        "reference_satellite",
    );
    changed = config;
    changed.arc.model.stochastic = SidereonRtkStochasticModel::Rtklib as u32;
    assert!(rtk_static_arc_config_from_c("test", &changed).is_ok());
    changed.arc.model.elevation_weighting = true;
    refused(
        rtk_static_arc_config_from_c("test", &changed),
        "elevation_weighting",
    );
}

#[test]
fn ppp_configurations() {
    unsafe {
        let mut config = init(sidereon_ppp_float_config_init);
        config.tropo.enabled = true;
        config.tropo.estimate_ztd = true;
        config.options.ztd_tolerance_m = 5e-5;
        assert!(ppp_float_config_from_c("test", &config).is_ok());
        config.tropo.estimate_ztd = false;
        refused(
            ppp_float_config_from_c("test", &config),
            "options.ztd_tolerance_m",
        );
        config.options.ztd_tolerance_m = 0.0;
        config.tropo.enabled = false;
        config.tropo.estimate_ztd = true;
        refused(
            ppp_float_config_from_c("test", &config),
            "tropo.estimate_ztd",
        );

        let mut start = init(sidereon_ppp_auto_init_options_v2_init);
        start.base.spp_troposphere = true;
        start.base.spp_initial_guess = [1.0, 2.0, 3.0, 0.0];
        start.spp_policy.coarse_search_enabled = true;
        start.spp_policy.coarse_search_seeds = 8;
        assert!(ppp_auto_init_options_v2_from_c("test", &start).is_ok());
        start.base.has_initial_guess = true;
        refused(
            ppp_auto_init_options_v2_from_c("test", &start),
            "spp_initial_guess",
        );
        start.base.spp_initial_guess = [0.0; 4];
        refused(
            ppp_auto_init_options_v2_from_c("test", &start),
            "spp_troposphere",
        );
        start.base.spp_troposphere = false;
        refused(
            ppp_auto_init_options_v2_from_c("test", &start),
            "spp_policy",
        );
        start.spp_policy = init(sidereon_spp_solve_policy_init);
        assert!(ppp_auto_init_options_v2_from_c("test", &start).is_ok());
    }
}

#[test]
fn merge_and_lambert_options() {
    unsafe {
        let sp3 = load_sp3(include_bytes!(
            "../tests/fixtures/sp3/made_up_day_20201770000_01D_05M.sp3"
        ));
        let sources = [sp3.cast_const(); 2];
        let merge = |options: &SidereonSp3MergeOptions| {
            let (mut product, mut report) = (ptr::null_mut(), ptr::null_mut());
            let status =
                sidereon_sp3_merge(sources.as_ptr(), 2, options, &mut product, &mut report);
            assert_eq!(product.is_null(), status != SidereonStatus::Ok);
            assert_eq!(report.is_null(), status != SidereonStatus::Ok);
            sidereon_sp3_free(product);
            sidereon_sp3_merge_report_free(report);
            status
        };
        let mut options = init(sidereon_sp3_merge_options_init);
        assert_eq!(merge(&options), SidereonStatus::Ok);
        options.precedence_scope = SidereonSp3MergePrecedenceScope::SatelliteArc as u32;
        for combine in [
            SidereonSp3MergeCombine::Mean,
            SidereonSp3MergeCombine::Median,
        ] {
            options.combine = combine as u32;
            refused_status(merge(&options), "precedence_scope");
            // The identity of a merge input contains the scope and takes it.
            let read = sp3_merge_options_from_c("test", &options).expect("options");
            assert_eq!(read.precedence_scope, MergePrecedenceScope::SatelliteArc);
        }
        options.combine = SidereonSp3MergeCombine::Precedence as u32;
        assert_eq!(merge(&options), SidereonStatus::Ok);
        sidereon_sp3_free(sp3);

        let (r1, r2) = ([7000.0, 0.0, 0.0], [0.0, 7000.0, 0.0]);
        let v1 = [0.0, 7.5, 0.0];
        let solve = |de, nrev| {
            let (mut a, mut b) = ([0.0; 3], [0.0; 3]);
            crate::orbit::sidereon_lambert_battin(
                r1.as_ptr(),
                r2.as_ptr(),
                v1.as_ptr(),
                0,
                de,
                nrev,
                1500.0,
                a.as_mut_ptr(),
                b.as_mut_ptr(),
            )
        };
        assert_eq!(solve(0, 0), SidereonStatus::Ok);
        assert_eq!(solve(1, 0), SidereonStatus::InvalidArgument);
    }
}

/// A count that no memory holds is an invalid argument and takes no memory.
#[test]
fn replica_count_beyond_memory() {
    unsafe {
        let mut options = init(sidereon_replica_options_init);
        options.sample_rate_hz = 2.046e6;
        options.num_samples = usize::MAX;
        let (mut written, mut required) = (7, 7);
        let status =
            sidereon_signal_replica(1, &options, ptr::null_mut(), 0, &mut written, &mut required);
        assert_eq!(status, SidereonStatus::InvalidArgument);
        assert_eq!((written, required), (0, 0));

        // The limit can be stated.
        options.num_samples = 100;
        let mut chips = [7; 100];
        let mut limited = |limit| {
            chips = [7; 100];
            let status = sidereon_signal_replica_with_limit(
                1,
                &options,
                limit,
                chips.as_mut_ptr(),
                100,
                &mut written,
                &mut required,
            );
            (status, chips, written, required)
        };
        let (status, chips, written, required) = limited(99);
        assert_eq!(status, SidereonStatus::InvalidArgument);
        assert!(last_error().contains("num_samples"));
        assert_eq!((chips, written, required), ([7; 100], 0, 0));
        let (status, chips, written, required) = limited(100);
        assert_eq!((status, written, required), (SidereonStatus::Ok, 100, 100));
        let core = sidereon_core::signal::ReplicaOptions::new(
            options.sample_rate_hz,
            100,
            options.code_phase_chips,
            options.code_doppler_hz,
        );
        assert_eq!(chips[..], sidereon_core::signal::replica(1, core).unwrap());
    }
}

/// An integrator field that the running method does not read is refused with one
/// status and the names of this interface, in every family that integrates.
#[test]
fn integrator_fields() {
    use crate::covariance::*;
    use crate::decay::*;
    use crate::ephemeris::*;
    use crate::orbit_fit::*;
    use crate::orbit_parameters::*;
    unsafe {
        #[track_caller]
        fn check(status: SidereonStatus, field: &str, method: &str) {
            assert_eq!(status, SidereonStatus::InvalidArgument, "{}", last_error());
            let message = last_error();
            assert!(message.contains(&format!("{field}: ")), "{message}");
            assert!(message.contains(method), "{message}");
            assert!(!message.contains("IntegrationMethod"), "{message}");
        }
        let state = SidereonCartesianState {
            epoch_s: 0.0,
            position_km: [7000.0, 0.0, 0.0],
            velocity_km_s: [0.0, 7.5, 0.0],
        };
        let sp3 = load_sp3(include_bytes!(
            "../tests/fixtures/sp3/made_up_day_20201770000_01D_05M.sp3"
        ));
        let satellite = c"G01".as_ptr();
        let dp54 = "SIDEREON_PROPAGATION_INTEGRATOR_DP54";
        let cases: [(u32, &str, &str); 3] = [
            (
                SidereonPropagationIntegrator::Automatic as u32,
                "initial_step_s",
                dp54,
            ),
            (
                SidereonPropagationIntegrator::Automatic as u32,
                "rel_tol",
                dp54,
            ),
            (
                SidereonPropagationIntegrator::Rk4 as u32,
                "max_step_s",
                "initial_step_s sets its step",
            ),
        ];
        for (integrator, field, method) in cases {
            macro_rules! state_field {
                ($config:expr) => {
                    $config.integrator = integrator;
                    match field {
                        "initial_step_s" => $config.initial_step_s = 7.0,
                        "rel_tol" => $config.rel_tol = 3.0e-7,
                        _ => $config.max_step_s = 77.0,
                    }
                };
            }
            let mut config = init(sidereon_state_propagation_config_init);
            config.position_km = state.position_km;
            config.velocity_km_s = state.velocity_km_s;
            state_field!(config);
            let times = [0.0, 60.0];
            let mut ephemeris = ptr::null_mut();
            check(
                sidereon_propagate_state(&config, times.as_ptr(), 2, &mut ephemeris),
                field,
                method,
            );
            assert!(ephemeris.is_null());
            let mut covariance = SidereonCovarianceMatrix6 {
                values: [[0.0; 6]; 6],
            };
            for i in 0..6 {
                covariance.values[i][i] = 1.0e-6;
            }
            let mut nodes = ptr::null_mut();
            check(
                sidereon_propagate_covariance(
                    &config,
                    &covariance,
                    times.as_ptr(),
                    2,
                    init(sidereon_covariance_propagation_options_init),
                    &mut nodes,
                ),
                field,
                method,
            );
            assert!(nodes.is_null());

            let mut decay = init(sidereon_decay_config_init);
            state_field!(decay);
            let mut estimate = std::mem::zeroed();
            check(
                sidereon_estimate_decay(&state, &decay, &mut estimate),
                field,
                method,
            );

            let mut fit = init(sidereon_orbit_fit_options_v2_init);
            state_field!(fit.base);
            let mut report = ptr::null_mut();
            check(
                sidereon_fit_sp3_ecef_precise_orbit(sp3, satellite, &fit.base, &mut report),
                field,
                method,
            );
            check(
                sidereon_fit_sp3_ecef_precise_orbit_v2(
                    sp3,
                    satellite,
                    &fit,
                    ptr::null(),
                    &mut report,
                ),
                field,
                method,
            );
            assert!(report.is_null());

            let mut parameters = sidereon_orbit_parameter_fit_options_default();
            state_field!(parameters.integrator_options);
            let mut fit = ptr::null_mut();
            check(
                sidereon_fit_sp3_ecef_orbit_parameters(
                    sp3,
                    ptr::null(),
                    satellite,
                    ptr::null(),
                    &parameters,
                    &mut fit,
                ),
                field,
                method,
            );
            assert!(fit.is_null());
        }
        sidereon_sp3_free(sp3);
    }
}

unsafe fn load_sp3(bytes: &[u8]) -> *mut SidereonSp3 {
    let mut sp3 = ptr::null_mut();
    assert_eq!(
        sidereon_sp3_load(bytes.as_ptr(), bytes.len(), &mut sp3),
        SidereonStatus::Ok
    );
    sp3
}

#[test]
fn orbit_fit_estimators() {
    use crate::orbit_fit::*;
    use crate::orbit_parameters::*;
    unsafe {
        let options = init(sidereon_orbit_fit_options_v2_init);
        let read = |options: &SidereonOrbitFitOptionsV2| {
            orbit_fit_options_v2_from_c("test", options, ptr::null(), ValidityMode::Strict)
        };
        let mut qr = options;
        qr.estimator = SidereonOrbitFitEstimator::NormalizedQr as u32;
        assert!(read(&qr).is_ok());
        // Zero is no statement, the other solver is one.
        for linear_solve in 0..=2 {
            let mut changed = qr;
            changed.linear_solve = linear_solve;
            if linear_solve == 0 || linear_solve == options.linear_solve {
                assert!(read(&changed).is_ok(), "{linear_solve}");
            } else {
                refused(read(&changed), "linear");
            }
        }
        for field in ["solver_gtol", "solver_ftol", "solver_xtol"] {
            let mut changed = qr;
            let tolerance = match field {
                "solver_gtol" => &mut changed.base.solver_gtol,
                "solver_ftol" => &mut changed.base.solver_ftol,
                _ => &mut changed.base.solver_xtol,
            };
            *tolerance = 0.0;
            assert!(read(&changed).is_ok(), "{field}");
            let tolerance = match field {
                "solver_gtol" => &mut changed.base.solver_gtol,
                "solver_ftol" => &mut changed.base.solver_ftol,
                _ => &mut changed.base.solver_xtol,
            };
            *tolerance = 3.0e-7;
            refused(read(&changed), field);
            changed.estimator = options.estimator;
            assert!(read(&changed).is_ok(), "{field}");
        }

        let sp3 = load_sp3(include_bytes!(
            "../tests/fixtures/sp3/made_up_day_20201770000_01D_05M.sp3"
        ));
        let mut parameters = sidereon_orbit_parameter_fit_options_v2_default();
        parameters.estimator.kind = SidereonOrbitParameterEstimatorKind::NormalizedQr as u32;
        parameters.max_condition_number *= 2.0;
        let mut fit = ptr::null_mut();
        let status = sidereon_fit_sp3_ecef_orbit_parameters_v2(
            sp3,
            ptr::null(),
            c"G01".as_ptr(),
            ptr::null(),
            &parameters,
            &mut fit,
        );
        refused(
            if status == SidereonStatus::Ok {
                Ok(())
            } else {
                Err(status)
            },
            "max_condition_number",
        );
        sidereon_sp3_free(sp3);
    }
}

#[track_caller]
fn refused_status(status: SidereonStatus, field: &str) {
    refused(
        match status {
            SidereonStatus::Ok => Ok(()),
            status => Err(status),
        },
        field,
    );
}

#[test]
fn fits_of_positions_and_trajectories() {
    unsafe {
        use crate::geodetic_time_series::*;
        let samples: Vec<SidereonGeodeticPositionSample> = (0..8)
            .map(|i| SidereonGeodeticPositionSample {
                epoch_year: 2020.0 + f64::from(i) * 0.25,
                position_m: [f64::from(i) * 0.01; 3],
                has_covariance_m2: false,
                covariance_m2: [0.0; 9],
            })
            .collect();
        let mut series: SidereonGeodeticPositionSeries = std::mem::zeroed();
        series.samples = samples.as_ptr();
        series.sample_count = samples.len();
        let mut model = init(sidereon_geodetic_trajectory_model_init);
        model.include_annual = false;
        model.include_semiannual = false;
        let mut options = init(sidereon_geodetic_trajectory_fit_options_init);
        options.f_scale_m *= 2.0;
        let mut trajectory = ptr::null_mut();
        refused_status(
            sidereon_geodetic_fit_trajectory(&series, &model, &options, &mut trajectory),
            "f_scale_m",
        );
        assert!(trajectory.is_null());
        options.loss = SidereonGeodeticTrajectoryLoss::Huber as u32;
        assert_eq!(
            sidereon_geodetic_fit_trajectory(&series, &model, &options, &mut trajectory),
            SidereonStatus::Ok,
            "{}",
            last_error()
        );
        sidereon_geodetic_trajectory_free(trajectory);

        use crate::source_localization::*;
        let mut options = init(sidereon_source_locate_options_init);
        options.reference_sensor = 1;
        let mut solution = ptr::null_mut();
        refused_status(
            sidereon_locate_source(ptr::null(), 0, ptr::null(), 343.0, &options, &mut solution),
            "reference_sensor",
        );
        let mut guess = std::mem::zeroed();
        refused_status(
            sidereon_closed_form_initial_guess(
                ptr::null(),
                0,
                ptr::null(),
                343.0,
                SidereonSourceSolveMode::Toa as u32,
                1,
                &mut guess,
            ),
            "reference_sensor",
        );

        use crate::sgp4::*;
        let mut config = init(sidereon_sgp4_fit_config_init);
        config.use_velocity = false;
        config.has_velocity_weight_s = true;
        config.velocity_weight_s = 100.0;
        let mut fit = ptr::null_mut();
        refused_status(
            sidereon_sgp4_fit_tle(ptr::null(), 0, &config, &mut fit),
            "velocity_weight_s",
        );
    }
}

#[test]
fn variances_shadows_and_tides() {
    unsafe {
        use crate::estimation::*;
        let entry = SidereonWeightEntry {
            sat_id: c"G01".as_ptr(),
            elevation_deg: 40.0,
            has_cn0: false,
            cn0_dbhz: 0.0,
        };
        let mut options = init(crate::combination::sidereon_pseudorange_variance_options_init);
        options.model = SidereonPseudorangeVarianceModel::Elevation as u32;
        options.cn0_scale_m2 *= 2.0;
        let (mut value, mut present) = (0.0, false);
        let mut weigh = |options: &SidereonPseudorangeVarianceOptions| {
            sidereon_weight_vector(&entry, 1, options, &mut value, &mut present)
        };
        refused_status(weigh(&options), "cn0_scale_m2");
        options.cn0_scale_m2 = 0.0;
        assert_eq!(weigh(&options), SidereonStatus::Ok);

        use crate::force_models::*;
        let mut shadow = sidereon_radiation_shadow_options_default();
        assert!(shadow.moon_eclipse_enabled);
        let mut model = ptr::null_mut();
        shadow.shadow_function = 1;
        refused_status(
            sidereon_solar_radiation_pressure_new(1.3, 0.02, shadow, &mut model),
            "moon_eclipse_enabled",
        );
        assert!(model.is_null());
        shadow.moon_eclipse_enabled = false;
        assert_eq!(
            sidereon_solar_radiation_pressure_new(1.3, 0.02, shadow, &mut model),
            SidereonStatus::Ok
        );
        sidereon_force_model_free(model);

        let sp3 = load_sp3(include_bytes!(
            "../tests/fixtures/sp3/made_up_day_20201770000_01D_05M.sp3"
        ));
        let mut options = init(sidereon_ppp_corrections_options_init);
        options.solid_earth_tide = false;
        let mut kind = SidereonPppCorrectionsErrorKind::None;
        let mut corrections = ptr::null_mut();
        let receiver = [3_582_105.0, 532_589.0, 5_232_754.0];
        let mut build = |constants: SidereonStationTideConstants| {
            sidereon_ppp_corrections_build_with_validity_and_tide_constants(
                sp3,
                ptr::null(),
                0,
                receiver.as_ptr(),
                &options,
                0,
                constants as u32,
                &mut kind,
                &mut corrections,
            )
        };
        refused_status(
            build(SidereonStationTideConstants::IersRoutine),
            "tide_constants",
        );
        assert_eq!(
            build(SidereonStationTideConstants::Conventions),
            SidereonStatus::Ok
        );
        sidereon_ppp_corrections_free(corrections);
        sidereon_sp3_free(sp3);
    }
}

#[test]
fn kinematic_measurements_and_polar_motion() {
    unsafe {
        use crate::ppp_kinematic::*;
        let mut config = ptr::null_mut();
        assert_eq!(
            sidereon_ppp_kinematic_config_default(&mut config),
            SidereonStatus::Ok
        );
        let input = || init(sidereon_ppp_float_config_init);
        let set = |input: &SidereonPppFloatConfig| {
            sidereon_ppp_kinematic_config_set_measurement_config(config, input)
        };
        assert_eq!(set(&input()), SidereonStatus::Ok, "{}", last_error());
        let mut changed = input();
        changed.has_elevation_cutoff_deg = true;
        changed.elevation_cutoff_deg = 10.0;
        refused_status(set(&changed), "elevation_cutoff_deg");
        changed = input();
        changed.residual_screen = true;
        refused_status(set(&changed), "residual_screen");
        changed = input();
        changed.options.max_iterations += 1;
        refused_status(set(&changed), "options.max_iterations");
        sidereon_ppp_kinematic_config_free(config);

        use crate::almanac::*;
        let station = SidereonGeodeticStation {
            latitude_deg: 48.0,
            longitude_deg: 11.0,
            altitude_km: 0.5,
        };
        let mut options = init(sidereon_observe_options_init);
        for target in [
            SidereonObserveTargetKind::Sun,
            SidereonObserveTargetKind::Moon,
        ] {
            let observe = |options: &SidereonObserveOptions| {
                let mut out = std::mem::zeroed();
                sidereon_observe(
                    &station,
                    1_600_000_000_000_000,
                    target as u32,
                    ptr::null(),
                    0,
                    ptr::null(),
                    ptr::null(),
                    options,
                    &mut out,
                )
            };
            options.has_polar_motion = false;
            assert_eq!(observe(&options), SidereonStatus::Ok, "{}", last_error());
            options.has_polar_motion = true;
            refused_status(observe(&options), "has_polar_motion");
        }
    }
}

/// The robust fault-detection solves use their robust argument and refuse inputs
/// that state another setting, from every source.
#[test]
fn robust_argument() {
    unsafe {
        use crate::fde::*;
        let sp3 = load_sp3(include_bytes!(
            "../tests/fixtures/sp3/made_up_day_20201770000_01D_05M.sp3"
        ));
        let nav = include_bytes!("../tests/fixtures/nav/ESBC00DNK_R_20201770000_01D_MN.rnx");
        let mut broadcast = ptr::null_mut();
        assert_eq!(
            crate::broadcast::sidereon_broadcast_ephemeris_parse_nav(
                nav.as_ptr(),
                nav.len(),
                &mut broadcast
            ),
            SidereonStatus::Ok
        );
        let mut source = std::mem::MaybeUninit::uninit();
        assert_eq!(
            crate::ephemeris_source::sidereon_ephemeris_source_ref_sp3(sp3, source.as_mut_ptr()),
            SidereonStatus::Ok
        );
        let source = source.assume_init();
        let options = init(sidereon_fde_options_init);
        let robust = init(sidereon_spp_robust_config_init);
        let mut inputs = init(sidereon_spp_inputs_v3_init);
        inputs.base.robust_enabled = true;
        inputs.base.robust = robust;
        let solve = |inputs: &SidereonSppInputsV3| {
            let mut out = ptr::null_mut();
            [
                sidereon_robust_fde_solve_spp_v2(sp3, inputs, &robust, &options, &mut out),
                sidereon_robust_fde_solve_broadcast_v2(
                    broadcast, inputs, &robust, &options, &mut out,
                ),
                sidereon_robust_fde_solve_with_source(&source, inputs, &robust, &options, &mut out),
            ]
            .map(|status| (status, last_error()))
        };
        let text = "another robust setting";
        for (_, message) in solve(&inputs) {
            assert!(!message.contains(text), "{message}");
        }
        inputs.base.robust.huber_k *= 2.0;
        let mut out = ptr::null_mut();
        refused_status(
            sidereon_robust_fde_solve_spp_v2(sp3, &inputs, &robust, &options, &mut out),
            text,
        );
        refused_status(
            sidereon_robust_fde_solve_broadcast_v2(broadcast, &inputs, &robust, &options, &mut out),
            text,
        );
        refused_status(
            sidereon_robust_fde_solve_with_source(&source, &inputs, &robust, &options, &mut out),
            text,
        );
        crate::broadcast::sidereon_broadcast_ephemeris_free(broadcast);
        sidereon_sp3_free(sp3);
    }
}
