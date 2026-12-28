use super::*;
use crate::fusion::*;
use crate::ssr_records_tests::{broadcast, iode, j2000, orbit, source, store, TOW_S, WEEK};
use sidereon_core::fusion::{
    ekf_correct_closed_loop, error_state_process_noise_discrete,
    error_state_system_matrix_ecef_with_imu_to_body, error_state_transition_matrix,
    joseph_covariance_update, predict_error_state_covariance, reproject_covariance_psd,
    ukf_correct_closed_loop, EkfCorrection, EkfUpdateOptions, ErrorStateImuKinematics,
    ErrorStateLayout, InnovationGate, InsFilterState, NavState, UkfUpdateOptions,
    UnscentedTransformOptions,
};
use sidereon_core::ssr::SsrReferencePoint;
use std::mem::MaybeUninit;

const FORCE: [f64; 3] = [0.2, -0.1, 9.7];
const RATE: [f64; 3] = [0.01, 0.02, -0.03];
const TILT: [f64; 9] = [0.0, -1.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];

fn value<T>(read: impl FnOnce(*mut T) -> SidereonStatus) -> T {
    let mut out = MaybeUninit::<T>::uninit();
    assert_eq!(read(out.as_mut_ptr()), SidereonStatus::Ok, "{}", message());
    unsafe { out.assume_init() }
}

fn list<T: Copy>(read: impl Fn(*mut T, usize, *mut usize, *mut usize) -> SidereonStatus) -> Vec<T> {
    let (mut written, mut required) = (9, 9);
    let status = read(ptr::null_mut(), 0, &mut written, &mut required);
    assert_eq!((status, written), (SidereonStatus::Ok, 0), "{}", message());
    let mut out = Vec::<T>::with_capacity(required);
    let status = read(out.as_mut_ptr(), required, &mut written, &mut required);
    assert_eq!((status, written), (SidereonStatus::Ok, required));
    unsafe { out.set_len(required) };
    out
}

fn message() -> String {
    crate::source_positioning_tests::last_message()
}

fn flat(matrix: &[Vec<f64>]) -> Vec<f64> {
    matrix.concat()
}

fn nav(t_j2000_s: f64, position_ecef_m: [f64; 3]) -> SidereonFusionNavState {
    SidereonFusionNavState {
        t_j2000_s,
        position_ecef_m,
        velocity_ecef_mps: [1.0, -2.0, 0.5],
        attitude_body_to_ecef: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
        accel_bias_mps2: [0.01, 0.0, -0.01],
        gyro_bias_rps: [1e-5, 0.0, 2e-5],
        accel_scale_factor: [0.0; 3],
        gyro_scale_factor: [0.0; 3],
    }
}

fn ground() -> SidereonFusionNavState {
    nav(1000.0, [6_378_137.0, 10.0, -20.0])
}

fn core_nav(raw: &SidereonFusionNavState) -> NavState {
    let a = raw.attitude_body_to_ecef;
    NavState::new(
        raw.t_j2000_s,
        raw.position_ecef_m,
        raw.velocity_ecef_mps,
        [[a[0], a[1], a[2]], [a[3], a[4], a[5]], [a[6], a[7], a[8]]],
    )
    .unwrap()
    .with_biases(raw.accel_bias_mps2, raw.gyro_bias_rps)
    .unwrap()
}

/// A covariance whose position and velocity errors go together.
fn covariance(dimension: usize) -> Vec<Vec<f64>> {
    let sigma = |index: usize| match index / 3 {
        0 => 10.0,
        1 => 1.0,
        2 => 0.01,
        3 => 1e-2,
        _ => 1e-4,
    };
    (0..dimension)
        .map(|row| {
            (0..dimension)
                .map(|column| {
                    let share = if row == column {
                        1.0
                    } else if row.abs_diff(column) == 3 && row.max(column) < 6 {
                        0.5
                    } else {
                        0.0
                    };
                    share * sigma(row) * sigma(column)
                })
                .collect()
        })
        .collect()
}

fn state(
    initial: &SidereonFusionNavState,
    layout: SidereonFusionErrorStateLayout,
    dimension: usize,
) -> *mut SidereonInsFilterState {
    let covariance = flat(&covariance(dimension));
    value(|out| unsafe {
        sidereon_ins_filter_state_new(
            initial,
            layout as u32,
            covariance.as_ptr(),
            covariance.len(),
            out,
        )
    })
}

fn config() -> SidereonFusionFilterConfig {
    value(|out| unsafe { sidereon_fusion_filter_config_init(out) })
}

fn spec() -> SidereonFusionImuSpec {
    config().imu_spec
}

fn filter(initial: &SidereonFusionNavState) -> *mut SidereonFusionFilter {
    let state = state(initial, SidereonFusionErrorStateLayout::Fifteen, 15);
    let config = config();
    let filter =
        value(|out| unsafe { sidereon_fusion_filter_create_with_state(state, &config, out) });
    unsafe { sidereon_ins_filter_state_free(state) };
    filter
}

fn filter_state(filter: *const SidereonFusionFilter) -> SidereonFusionState {
    value(|out| unsafe { sidereon_fusion_filter_state(filter, out) })
}

fn same(left: &SidereonFusionState, right: &SidereonFusionState) {
    let parts = |state: &SidereonFusionState| {
        [
            &[state.t_j2000_s][..],
            &state.position_ecef_m,
            &state.velocity_ecef_mps,
            &state.attitude_body_to_ecef,
            &state.accel_bias_mps2,
            &state.gyro_bias_rps,
            &state.accel_scale_factor,
            &state.gyro_scale_factor,
            &[state.covariance_dimension as f64],
            &state.last_body_rate_wrt_ecef_rps,
            &[state.tight_clock_bias_m, state.tight_clock_drift_m_s],
            &state.tight_clock_covariance,
        ]
        .concat()
    };
    assert_eq!(parts(left), parts(right));
}

#[test]
fn a_covariance_is_repaired_or_refused() {
    let repair = |matrix: &[f64], dimension| {
        list(|out, len, written, required| unsafe {
            sidereon_fusion_covariance_reproject_psd(
                matrix.as_ptr(),
                dimension,
                out,
                len,
                written,
                required,
            )
        })
    };
    let is_psd = |matrix: &[f64], dimension| {
        value::<bool>(|out| unsafe {
            sidereon_fusion_covariance_is_psd(matrix.as_ptr(), dimension, out)
        })
    };
    let nearly = [1.0, 1.0 + 1e-16, 1.0, 1.0 - 1e-15];
    let mut want = vec![nearly[..2].to_vec(), nearly[2..].to_vec()];
    reproject_covariance_psd(&mut want, "covariance").unwrap();
    let got = repair(&nearly, 2);
    assert_eq!(got, flat(&want));
    assert_eq!(got[1], got[2]);
    assert!(is_psd(&got, 2));
    let good = flat(&covariance(21));
    assert_eq!(repair(&good, 21), good);
    assert!(is_psd(&good, 21));

    let bad = [1.0, 2.0, 2.0, 1.0];
    assert!(!is_psd(&bad, 2));
    let (mut written, mut required) = (9, 9);
    let mut read = |matrix: *const f64, dimension| {
        let status = unsafe {
            sidereon_fusion_covariance_reproject_psd(
                matrix,
                dimension,
                ptr::null_mut(),
                0,
                &mut written,
                &mut required,
            )
        };
        assert_eq!((written, required), (0, 0));
        status
    };
    assert_eq!(read(bad.as_ptr(), 2), SidereonStatus::Solve);
    assert!(crate::engine_error::snapshot_engine_error_for_test().is_some());
    assert_eq!(
        read([f64::NAN].as_ptr(), 1),
        SidereonStatus::InvalidArgument
    );
    assert_ne!(read(ptr::null(), 0), SidereonStatus::Ok);
    assert_ne!(read(bad.as_ptr(), usize::MAX), SidereonStatus::Ok);
}

#[test]
fn error_state_matrices_match_the_engine() {
    let initial = ground();
    let spec = spec();
    let core_spec = crate::fusion::imu_spec_from_c(spec);
    let kinematics = ErrorStateImuKinematics::new(FORCE, RATE).unwrap();
    for (code, layout) in [
        (0, ErrorStateLayout::Fifteen),
        (1, ErrorStateLayout::TwentyOne),
    ] {
        let dimension = layout.dimension();
        for tilt in [None, Some(TILT)] {
            let system = list(|out, len, written, required| unsafe {
                sidereon_fusion_error_state_system_matrix(
                    &initial,
                    code,
                    FORCE.as_ptr(),
                    RATE.as_ptr(),
                    &spec,
                    tilt.as_ref().map_or(ptr::null(), |tilt| tilt.as_ptr()),
                    out,
                    len,
                    written,
                    required,
                )
            });
            let rotation = if tilt.is_some() {
                [[0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]]
            } else {
                [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]
            };
            let want = error_state_system_matrix_ecef_with_imu_to_body(
                &core_nav(&initial),
                kinematics,
                &core_spec,
                layout,
                rotation,
            )
            .unwrap();
            assert_eq!(system, flat(&want));
            let transition = list(|out, len, written, required| unsafe {
                sidereon_fusion_error_state_transition_matrix(
                    system.as_ptr(),
                    dimension,
                    0.25,
                    out,
                    len,
                    written,
                    required,
                )
            });
            let phi = error_state_transition_matrix(&want, 0.25).unwrap();
            assert_eq!(transition, flat(&phi));
            let noise = list(|out, len, written, required| unsafe {
                sidereon_fusion_error_state_process_noise(
                    &spec, code, 0.25, out, len, written, required,
                )
            });
            let q = error_state_process_noise_discrete(&core_spec, 0.25, layout).unwrap();
            assert_eq!(noise, flat(&q));
            let before = covariance(dimension);
            let flat_before = flat(&before);
            let predicted = list(|out, len, written, required| unsafe {
                sidereon_fusion_error_state_predict_covariance(
                    flat_before.as_ptr(),
                    transition.as_ptr(),
                    noise.as_ptr(),
                    dimension,
                    out,
                    len,
                    written,
                    required,
                )
            });
            let mut want = before;
            predict_error_state_covariance(&mut want, &phi, &q).unwrap();
            assert_eq!(predicted, flat(&want));
            assert_ne!(predicted, flat_before);
        }
    }
    let (mut written, mut required) = (9, 9);
    let status = unsafe {
        sidereon_fusion_error_state_process_noise(
            &spec,
            0,
            -1.0,
            ptr::null_mut(),
            0,
            &mut written,
            &mut required,
        )
    };
    assert_eq!(status, SidereonStatus::InvalidArgument);
    let status = unsafe {
        sidereon_fusion_error_state_transition_matrix(
            [0.0; 4].as_ptr(),
            2,
            1.0,
            ptr::null_mut(),
            0,
            &mut written,
            &mut required,
        )
    };
    assert_eq!(status, SidereonStatus::InvalidArgument);

    let errors: Vec<f64> = (0..15).map(|index| 1e-3 * f64::from(index)).collect();
    let got: SidereonFusionNavState = value(|out| unsafe {
        sidereon_fusion_apply_error_state(&initial, errors.as_ptr(), errors.len(), out)
    });
    let mut want = core_nav(&initial);
    sidereon_core::fusion::apply_closed_loop_error(&mut want, &errors, ErrorStateLayout::Fifteen)
        .unwrap();
    assert_eq!(core_nav(&got), want);
    let mut out = MaybeUninit::uninit();
    let status = unsafe {
        sidereon_fusion_apply_error_state(&initial, errors.as_ptr(), 14, out.as_mut_ptr())
    };
    assert_eq!(status, SidereonStatus::InvalidArgument);
}

/// A position measurement with an outlier in the third row.
struct Position {
    innovation: Vec<f64>,
    design: Vec<Vec<f64>>,
    noise: Vec<Vec<f64>>,
    flat_design: Vec<f64>,
    flat_noise: Vec<f64>,
}

impl Position {
    fn new(dimension: usize) -> Self {
        let unit = |size: usize, scale: f64| -> Vec<Vec<f64>> {
            (0..3)
                .map(|row| {
                    (0..size)
                        .map(|column| if row == column { scale } else { 0.0 })
                        .collect()
                })
                .collect()
        };
        let (design, noise) = (unit(dimension, -1.0), unit(3, 4.0));
        Self {
            innovation: vec![1.0, -2.0, 500.0],
            flat_design: flat(&design),
            flat_noise: flat(&noise),
            design,
            noise,
        }
    }

    fn raw(&self) -> SidereonFusionCorrection {
        SidereonFusionCorrection {
            innovation: self.innovation.as_ptr(),
            row_count: 3,
            design: self.flat_design.as_ptr(),
            measurement_covariance: self.flat_noise.as_ptr(),
        }
    }

    fn core(&self) -> EkfCorrection {
        EkfCorrection::new(
            self.innovation.clone(),
            self.design.clone(),
            self.noise.clone(),
        )
        .unwrap()
    }
}

type Correct = unsafe extern "C" fn(
    *mut SidereonInsFilterState,
    *const SidereonFusionCorrection,
    *const SidereonFusionCorrectionOptions,
    *mut *mut SidereonFusionCorrectionReport,
) -> SidereonStatus;

fn report_values(
    report: *const SidereonFusionCorrectionReport,
    part: SidereonFusionCorrectionValues,
) -> Vec<f64> {
    list(|out, len, written, required| unsafe {
        sidereon_fusion_correction_report_values(report, part as u32, out, len, written, required)
    })
}

#[test]
fn a_correction_matches_the_engine() {
    let gate = InnovationGate {
        threshold_sigma: 5.0,
        min_rows: 1,
    };
    let sigma_points = UnscentedTransformOptions::default().with_alpha(0.7);
    for (layout, dimension) in [
        (SidereonFusionErrorStateLayout::Fifteen, 15),
        (SidereonFusionErrorStateLayout::TwentyOne, 21),
    ] {
        let position = Position::new(dimension);
        for unscented in [false, true] {
            for test in 0..3 {
                let mut initial = ground();
                if dimension == 21 {
                    initial.accel_scale_factor = [1e-4, 2e-4, 3e-4];
                }
                let state = state(&initial, layout, dimension);
                let core_layout = if dimension == 15 {
                    ErrorStateLayout::Fifteen
                } else {
                    ErrorStateLayout::TwentyOne
                };
                let mut want =
                    InsFilterState::new(core_nav(&initial), core_layout, covariance(dimension))
                        .unwrap();
                want.accel_scale_factor = initial.accel_scale_factor;
                let mut options: SidereonFusionCorrectionOptions =
                    value(|out| unsafe { sidereon_fusion_correction_options_init(out) });
                options.has_innovation_gate = test == 1;
                options.innovation_gate.threshold_sigma = 5.0;
                options.innovation_gate.min_rows = 1;
                options.has_joint_innovation_gate_probability = test == 2;
                options.joint_innovation_gate_probability = 0.01;
                let rows = (test == 1).then_some(gate);
                let joint = (test == 2).then_some(0.01);
                let core = if unscented {
                    options.ukf_alpha = 0.7;
                    let options = UkfUpdateOptions::default()
                        .with_transform(sigma_points)
                        .with_innovation_gate(rows)
                        .with_joint_innovation_gate_probability(joint);
                    ukf_correct_closed_loop(&mut want, &position.core(), options)
                } else {
                    let options = EkfUpdateOptions::default()
                        .with_innovation_gate(rows)
                        .with_joint_innovation_gate_probability(joint);
                    ekf_correct_closed_loop(&mut want, &position.core(), options)
                }
                .unwrap();
                let correct: Correct = if unscented {
                    sidereon_ins_filter_state_ukf_correct
                } else {
                    sidereon_ins_filter_state_ekf_correct
                };
                let options = if test == 0 && !unscented {
                    ptr::null()
                } else {
                    &raw const options
                };
                let report = value(|out| unsafe { correct(state, &position.raw(), options, out) });
                let info: SidereonFusionCorrectionInfo =
                    value(|out| unsafe { sidereon_fusion_correction_report_info(report, out) });
                assert_eq!(
                    (
                        info.applied,
                        info.normalized_innovation_squared,
                        info.accepted_rows,
                        info.rejected_rows,
                        info.has_innovation_gate,
                        info.has_joint_gate,
                        info.ut1_departure
                    ),
                    (
                        core.applied,
                        core.normalized_innovation_squared,
                        core.accepted_rows,
                        core.rejected_rows,
                        test == 1,
                        test == 2,
                        0
                    )
                );
                assert_eq!(info.applied, test != 2);
                assert_eq!(info.rejected_rows, [0, 1, 3][test]);
                if let Some(gate) = &core.innovation_gate {
                    assert_eq!(
                        (
                            info.gate_threshold_sigma,
                            info.gate_min_rows,
                            info.gate_input_rows,
                            info.coasted
                        ),
                        (5.0, 1, 3, false)
                    );
                    assert_eq!(
                        (
                            Some(info.max_abs_normalized_innovation),
                            Some(info.max_rejected_abs_normalized_innovation)
                        ),
                        (
                            gate.max_abs_normalized_innovation,
                            gate.max_rejected_abs_normalized_innovation
                        )
                    );
                }
                if let Some(joint) = core.joint_innovation_gate {
                    assert_eq!(
                        (
                            info.joint_statistic,
                            info.joint_degrees_of_freedom,
                            info.joint_threshold,
                            info.joint_probability,
                            info.joint_accepted
                        ),
                        (joint.statistic, 3, joint.threshold, 0.01, false)
                    );
                }
                use SidereonFusionCorrectionValues as V;
                let gain = report_values(report, V::KalmanGain);
                assert_eq!(gain, flat(&core.kalman_gain));
                assert_eq!(gain.len(), info.state_dimension * info.innovation_dimension);
                assert_eq!(
                    report_values(report, V::InnovationCovariance),
                    flat(&core.innovation_covariance)
                );
                assert_eq!(report_values(report, V::ErrorState), core.dx);

                let mut size = 0;
                let nominal: SidereonFusionNavState = value(|out| unsafe {
                    sidereon_ins_filter_state_nominal(state, out, &mut size)
                });
                assert_eq!(size, dimension);
                assert_eq!(core_nav(&nominal), want.nominal);
                assert_eq!(nominal.accel_scale_factor, want.accel_scale_factor);
                let after = list(|out, len, written, required| unsafe {
                    sidereon_ins_filter_state_covariance(state, out, len, written, required)
                });
                assert_eq!(after, flat(&want.covariance));
                unsafe {
                    sidereon_fusion_correction_report_free(report);
                    sidereon_ins_filter_state_free(state);
                }
            }
        }
    }
}

#[test]
fn a_correction_refuses_what_it_cannot_use() {
    let state = state(&ground(), SidereonFusionErrorStateLayout::Fifteen, 15);
    let position = Position::new(15);
    let mut options: SidereonFusionCorrectionOptions =
        value(|out| unsafe { sidereon_fusion_correction_options_init(out) });
    let refuse = |raw: &SidereonFusionCorrection, options: &SidereonFusionCorrectionOptions| {
        let mut report = ptr::without_provenance_mut(8);
        let status =
            unsafe { sidereon_ins_filter_state_ekf_correct(state, raw, options, &mut report) };
        assert_ne!(status, SidereonStatus::Ok);
        assert!(report.is_null());
    };
    let mut raw = position.raw();
    raw.row_count = 0;
    refuse(&raw, &options);
    let mut raw = position.raw();
    raw.design = ptr::null();
    refuse(&raw, &options);
    let negative = [-1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
    raw = position.raw();
    raw.measurement_covariance = negative.as_ptr();
    refuse(&raw, &options);
    options.ukf_beta = 1.0;
    refuse(&position.raw(), &options);
    options.ukf_beta = 2.0;
    options.has_innovation_gate = true;
    options.innovation_gate.threshold_sigma = 3.0;
    options.has_joint_innovation_gate_probability = true;
    options.joint_innovation_gate_probability = 0.1;
    refuse(&position.raw(), &options);
    let after = list(|out, len, written, required| unsafe {
        sidereon_ins_filter_state_covariance(state, out, len, written, required)
    });
    assert_eq!(after, flat(&covariance(15)));
    unsafe { sidereon_ins_filter_state_free(state) };

    let mut out = ptr::without_provenance_mut(8);
    let values = flat(&covariance(15));
    let mut scaled = ground();
    scaled.gyro_scale_factor[0] = 1e-3;
    for (initial, layout, len) in [(ground(), 1, 225), (ground(), 9, 225), (scaled, 0, 225)] {
        let status = unsafe {
            sidereon_ins_filter_state_new(&initial, layout, values.as_ptr(), len, &mut out)
        };
        assert_eq!(status, SidereonStatus::InvalidArgument);
        assert!(out.is_null());
    }

    // Any gain gives a covariance.
    let gain: Vec<Vec<f64>> = (0..15)
        .map(|row| {
            (0..3)
                .map(|column| if row == column { -0.5 } else { 0.0 })
                .collect()
        })
        .collect();
    let flat_gain = flat(&gain);
    let got = list(|out, len, written, required| unsafe {
        sidereon_fusion_joseph_covariance_update(
            values.as_ptr(),
            15,
            position.flat_design.as_ptr(),
            3,
            flat_gain.as_ptr(),
            position.flat_noise.as_ptr(),
            out,
            len,
            written,
            required,
        )
    });
    let want = joseph_covariance_update(&covariance(15), &position.design, &gain, &position.noise);
    assert_eq!(got, flat(&want.unwrap()));
    // A quarter of 100 from the state and a quarter of 4 from the measurement.
    assert!((got[0] - 26.0).abs() < 1e-12);
}

#[test]
fn a_filter_starts_from_a_state() {
    let initial = ground();
    let filter = filter(&initial);
    let covariance_now = list(|out, len, written, required| unsafe {
        sidereon_fusion_filter_covariance(filter, out, len, written, required)
    });
    assert_eq!(covariance_now, flat(&covariance(15)));
    let copy = value(|out| unsafe { sidereon_ins_filter_state_from_filter(filter, out) });
    assert_eq!(unsafe { &(*copy).inner }, unsafe {
        (*filter).inner.state()
    });
    let mut other = config();
    other.error_state_layout = SidereonFusionErrorStateLayout::TwentyOne as u32;
    let mut out = ptr::without_provenance_mut(8);
    let status = unsafe { sidereon_fusion_filter_create_with_state(copy, &other, &mut out) };
    assert_eq!(status, SidereonStatus::InvalidArgument);
    assert!(out.is_null());
    let mut other = config();
    other.time_sync_imu_capacity = 0;
    let status = unsafe { sidereon_fusion_filter_create_with_state(copy, &other, &mut out) };
    assert_eq!(status, SidereonStatus::InvalidArgument);
    unsafe { sidereon_ins_filter_state_free(copy) };

    // The report of an update.
    let mut report = ptr::without_provenance_mut(8);
    let status = unsafe { sidereon_fusion_filter_last_correction(filter, &mut report) };
    assert_eq!(status, SidereonStatus::InvalidArgument);
    assert!(report.is_null());
    let mut fix_position = initial.position_ecef_m;
    fix_position[0] += 3.0;
    let noise = [4.0, 0.0, 0.0, 0.0, 4.0, 0.0, 0.0, 0.0, 4.0];
    let fix = SidereonFusionLooseMeasurement {
        t_j2000_s: initial.t_j2000_s,
        position_ecef_m: fix_position,
        has_velocity: false,
        velocity_ecef_mps: [0.0; 3],
        covariance: noise.as_ptr(),
        covariance_len: 9,
        satellites_used: 8,
        solution_valid: true,
        fix_status: SidereonFusionGnssFixStatus::Single as u32,
    };
    let text = list(|out, len, written, required| unsafe {
        sidereon_fusion_filter_state_json(filter, out, len, written, required)
    });
    let before = filter_state(filter);
    let update: SidereonFusionUpdate =
        value(|out| unsafe { sidereon_fusion_filter_update_loose(filter, &fix, out) });
    let report = value(|out| unsafe { sidereon_fusion_filter_last_correction(filter, out) });
    let info: SidereonFusionCorrectionInfo =
        value(|out| unsafe { sidereon_fusion_correction_report_info(report, out) });
    assert_eq!(
        (
            info.applied,
            info.normalized_innovation_squared,
            info.innovation_dimension
        ),
        (true, update.nis, 3)
    );
    let errors = report_values(report, SidereonFusionCorrectionValues::ErrorState);
    let after = filter_state(filter);
    assert_eq!(
        after.position_ecef_m[0],
        before.position_ecef_m[0] - errors[0]
    );
    unsafe { sidereon_fusion_correction_report_free(report) };

    // JSON holds every bit of the state.
    let status =
        unsafe { sidereon_fusion_filter_restore_state_json(filter, text.as_ptr(), text.len()) };
    assert_eq!(status, SidereonStatus::Ok);
    same(&filter_state(filter), &before);
    let mut report = ptr::without_provenance_mut(8);
    let status = unsafe { sidereon_fusion_filter_last_correction(filter, &mut report) };
    assert_eq!(status, SidereonStatus::InvalidArgument);
    let again = list(|out, len, written, required| unsafe {
        sidereon_fusion_filter_state_json(filter, out, len, written, required)
    });
    assert_eq!(again, text);
    for bad in [&b"{}"[..], b"", &text[..text.len() - 1]] {
        let status =
            unsafe { sidereon_fusion_filter_restore_state_json(filter, bad.as_ptr(), bad.len()) };
        assert_eq!(status, SidereonStatus::InvalidArgument);
    }
    same(&filter_state(filter), &before);
    unsafe { sidereon_fusion_filter_free(filter) };
}

/// Two satellites over a receiver on the ground below the first.
struct Sky {
    initial: SidereonFusionNavState,
    rows: Vec<SidereonFusionTightObservation>,
}

impl Sky {
    fn new(broadcast: &SidereonBroadcastEphemeris, t: f64) -> Self {
        let place = |sat: &str| {
            broadcast
                .inner
                .try_position_clock_at_j2000_s(sat.parse().unwrap(), t)
                .unwrap()
                .unwrap()
                .value
        };
        let (above, _) = place("G30");
        let radius = above.iter().map(|x| x * x).sum::<f64>().sqrt();
        let ground = above.map(|x| x * 6_378_137.0 / radius);
        let rows = [c"G30"]
            .iter()
            .map(|sat| {
                let (position, clock) = place(sat.to_str().unwrap());
                let range = (0..3)
                    .map(|axis| (position[axis] - ground[axis]).powi(2))
                    .sum::<f64>()
                    .sqrt();
                SidereonFusionTightObservation {
                    sat_id: sat.as_ptr(),
                    pseudorange_m: range - clock * 299_792_458.0 + 25.0,
                    pseudorange_sigma_m: 2.0,
                    has_range_rate: false,
                    range_rate: SidereonFusionTightRangeRate {
                        measured_range_rate_m_s: 0.0,
                        sigma_m_s: 0.0,
                        satellite_clock_drift_m_s: 0.0,
                    },
                    has_carrier_phase: false,
                    carrier_phase: SidereonFusionTightCarrierPhase {
                        phase_range_m: 0.0,
                        sigma_m: 0.0,
                        float_ambiguity_m: 0.0,
                    },
                    ionosphere_delay_m: 0.0,
                    troposphere_delay_m: 0.0,
                }
            })
            .collect();
        let mut initial = nav(t, ground);
        initial.velocity_ecef_mps = [0.0; 3];
        Self { initial, rows }
    }

    fn epoch(&self, t: f64) -> SidereonFusionTightEpoch {
        SidereonFusionTightEpoch {
            t_j2000_s: t,
            observations: self.rows.as_ptr(),
            observation_count: self.rows.len(),
        }
    }
}

fn broadcast_source(broadcast: &SidereonBroadcastEphemeris) -> SidereonEphemerisSourceRef {
    value(|out| unsafe { sidereon_ephemeris_source_ref_broadcast(broadcast, out) })
}

fn sample(t: f64) -> SidereonFusionImuSample {
    SidereonFusionImuSample {
        t_j2000_s: t,
        kind: SidereonFusionImuSampleKind::Rate as u32,
        specific_force_mps2: FORCE,
        angular_rate_rps: RATE,
        delta_velocity_mps: [0.0; 3],
        delta_theta_rad: [0.0; 3],
        dt_s: 0.0,
    }
}

fn update_values(update: &SidereonFusionUpdate) -> (bool, f64, usize, usize) {
    (
        update.applied,
        update.nis,
        update.rows,
        update.accepted_rows,
    )
}

#[test]
fn a_raw_update_takes_any_source() {
    let broadcast = broadcast(0);
    let t = j2000(WEEK, TOW_S) + 1.0;
    let sky = Sky::new(&broadcast, t);
    let source = broadcast_source(&broadcast);
    let (one, two) = (filter(&sky.initial), filter(&sky.initial));
    let epoch = sky.epoch(t);
    let want: SidereonFusionUpdate = value(|out| unsafe {
        sidereon_fusion_filter_update_tight_broadcast(one, &broadcast, &epoch, out)
    });
    let history: *mut SidereonFusionRtsHistoryBuilder =
        value(|out| unsafe { sidereon_fusion_rts_history_builder_new(out) });
    let got: SidereonFusionUpdate = value(|out| unsafe {
        sidereon_fusion_filter_update_tight_with_source(two, &source, &epoch, history, out)
    });
    assert_eq!(update_values(&got), update_values(&want));
    assert!(got.applied && got.rows == 1);
    same(&filter_state(one), &filter_state(two));
    assert_ne!(filter_state(two).tight_clock_bias_m, 0.0);
    let report = value(|out| unsafe { sidereon_fusion_filter_last_correction(two, out) });
    let info: SidereonFusionCorrectionInfo =
        value(|out| unsafe { sidereon_fusion_correction_report_info(report, out) });
    assert_eq!((info.state_dimension, info.ut1_departure), (17, 0));
    unsafe { sidereon_fusion_correction_report_free(report) };
    unsafe { sidereon_fusion_filter_free(one) };

    // A run of two epochs, recorded and smoothed.
    let step = t + 0.5;
    let status = unsafe { sidereon_fusion_filter_propagate_recorded(two, &sample(step), history) };
    assert_eq!(status, SidereonStatus::Ok);
    let predicted = filter_state(two);
    let epoch = sky.epoch(step);
    let _: SidereonFusionUpdate = value(|out| unsafe {
        sidereon_fusion_filter_update_tight_with_source(two, &source, &epoch, history, out)
    });
    let updated = filter_state(two);
    let run = value(|out| unsafe { sidereon_fusion_rts_history_builder_finish(history, out) });
    let read = |updated| {
        value(|out| unsafe { sidereon_fusion_rts_history_epoch_state(run, 1, updated, out) })
    };
    same(&read(false), &predicted);
    same(&read(true), &updated);
    let covariance = list(|out, len, written, required| unsafe {
        sidereon_fusion_rts_history_epoch_covariance(run, 1, true, out, len, written, required)
    });
    assert_eq!(covariance.len(), 17 * 17);
    assert_eq!(
        covariance[15 * 17 + 15..15 * 17 + 17],
        updated.tight_clock_covariance[..2]
    );
    let smoothed = value(|out| unsafe { sidereon_smooth_fusion_rts(run, out) });
    let last =
        value(|out| unsafe { sidereon_smoothed_fusion_trajectory_epoch_state(smoothed, 1, out) });
    same(&last, &updated);
    let first: SidereonFusionState =
        value(|out| unsafe { sidereon_smoothed_fusion_trajectory_epoch_state(smoothed, 0, out) });
    let snapshot = unsafe { &(&(*smoothed).inner.epochs)[0].snapshot };
    assert_eq!(
        (first.velocity_ecef_mps, first.gyro_bias_rps),
        (
            snapshot.state.nominal.velocity_ecef_mps,
            snapshot.state.nominal.gyro_bias_rps
        )
    );
    let mut out = MaybeUninit::uninit();
    unsafe {
        assert_eq!(
            sidereon_smoothed_fusion_trajectory_epoch_state(smoothed, 2, out.as_mut_ptr()),
            SidereonStatus::InvalidArgument
        );
        assert_eq!(
            sidereon_fusion_rts_history_epoch_state(run, 2, true, out.as_mut_ptr()),
            SidereonStatus::InvalidArgument
        );
        sidereon_smoothed_fusion_trajectory_free(smoothed);
        sidereon_fusion_rts_history_free(run);
        sidereon_fusion_rts_history_builder_free(history);
        sidereon_fusion_filter_free(two);
    }
}

#[test]
fn a_late_raw_update_takes_any_source() {
    let broadcast = broadcast(0);
    let t = j2000(WEEK, TOW_S) + 1.0;
    let sky = Sky::new(&broadcast, t);
    let source = broadcast_source(&broadcast);
    let run = |with_source: bool| {
        let filter = filter(&sky.initial);
        for step in 1..=4 {
            let sample = sample(t + 0.25 * f64::from(step));
            let status = unsafe { sidereon_fusion_filter_propagate(filter, &sample) };
            assert_eq!(status, SidereonStatus::Ok);
        }
        let epoch = sky.epoch(t + 0.5);
        let update: SidereonFusionTimeSyncUpdate = value(|out| unsafe {
            if with_source {
                sidereon_fusion_filter_update_tight_time_sync_with_source(
                    filter, &source, &epoch, out,
                )
            } else {
                sidereon_fusion_filter_update_tight_broadcast_time_sync(
                    filter, &broadcast, &epoch, out,
                )
            }
        });
        let state = filter_state(filter);
        unsafe { sidereon_fusion_filter_free(filter) };
        (update, state)
    };
    let ((got, got_state), (want, want_state)) = (run(true), run(false));
    assert!(got.late_measurement);
    assert_eq!(got.replayed_imu_segments, want.replayed_imu_segments);
    assert_eq!(update_values(&got.update), update_values(&want.update));
    same(&got_state, &want_state);
}

unsafe extern "C" fn fails(
    _: *mut std::ffi::c_void,
    _: *const c_char,
    _: f64,
    _: f64,
    _: *mut SidereonEphemerisFunctionState,
) -> i32 {
    3
}

#[test]
fn a_failed_raw_update_changes_nothing() {
    let broadcast = broadcast(0);
    let t = j2000(WEEK, TOW_S) + 1.0;
    let sky = Sky::new(&broadcast, t);
    let filter = filter(&sky.initial);
    let before = filter_state(filter);
    let functions = SidereonEphemerisSourceFunctions {
        state: Some(fails),
        user_data: ptr::null_mut(),
        clock_includes_relativity: true,
        has_time_scale: false,
        time_scale: 0,
    };
    let source: SidereonEphemerisSourceRefV2 =
        value(|out| unsafe { sidereon_ephemeris_source_ref_v2_functions(&functions, out) });
    let history: *mut SidereonFusionRtsHistoryBuilder =
        value(|out| unsafe { sidereon_fusion_rts_history_builder_new(out) });
    let mut out = MaybeUninit::uninit();
    let status = unsafe {
        sidereon_fusion_filter_update_tight_with_source(
            filter,
            &source.base,
            &sky.epoch(t),
            history,
            out.as_mut_ptr(),
        )
    };
    assert_eq!(status, SidereonStatus::InvalidArgument);
    assert!(message().contains('3'), "{}", message());
    same(&filter_state(filter), &before);
    let mut run = ptr::null_mut();
    let status = unsafe { sidereon_fusion_rts_history_builder_finish(history, &mut run) };
    assert_eq!(
        status,
        SidereonStatus::InvalidArgument,
        "nothing is recorded"
    );
    // The epoch of another time is refused, and an empty one.
    let source = broadcast_source(&broadcast);
    let mut empty = sky.epoch(t);
    empty.observation_count = 0;
    for epoch in [sky.epoch(t + 1.0), empty] {
        let status = unsafe {
            sidereon_fusion_filter_update_tight_with_source(
                filter,
                &source,
                &epoch,
                ptr::null_mut(),
                out.as_mut_ptr(),
            )
        };
        assert_eq!(status, SidereonStatus::InvalidArgument);
    }
    same(&filter_state(filter), &before);
    unsafe {
        sidereon_fusion_rts_history_builder_free(history);
        sidereon_fusion_filter_free(filter);
    }
}

#[test]
fn an_update_says_that_it_left_the_ut1_table() {
    let antex = SidereonAntex {
        inner: Antex::parse(include_str!(
            "../tests/fixtures/antex/igs20_wettzell_trim.atx"
        ))
        .unwrap(),
    };
    for (weeks, want) in [
        (0, SidereonDegradeReason::None),
        (61, SidereonDegradeReason::AfterCoverage),
    ] {
        let broadcast = broadcast(weeks);
        let week = WEEK + weeks;
        let t = j2000(week, TOW_S) + 1.0;
        let store = store(
            SsrReferencePoint::CenterOfMass,
            week,
            vec![orbit(iode(&broadcast, t), false)],
        );
        let sky = Sky::new(&broadcast, t);
        // All zeros state none.
        let mut stated: SidereonSsrSourceOptions = unsafe { std::mem::zeroed() };
        stated.satellite_antennas = &antex;
        stated.satellite_attitude = SidereonSsrSatelliteAttitude::NominalSunFixed as u32;
        let filter = filter(&sky.initial);
        let epoch = sky.epoch(t);
        let run = |stated: &SidereonSsrSourceOptions| unsafe {
            let source = source(&broadcast, &store, stated);
            let mut out = MaybeUninit::uninit();
            sidereon_fusion_filter_update_tight_with_source(
                filter,
                &source.base,
                &epoch,
                ptr::null_mut(),
                out.as_mut_ptr(),
            )
        };
        if weeks > 0 {
            assert_eq!(run(&stated), SidereonStatus::Ut1OutsideCoverage);
        }
        stated.ut1_permissive = true;
        assert_eq!(run(&stated), SidereonStatus::Ok, "{}", message());
        let report = value(|out| unsafe { sidereon_fusion_filter_last_correction(filter, out) });
        let info: SidereonFusionCorrectionInfo =
            value(|out| unsafe { sidereon_fusion_correction_report_info(report, out) });
        assert_eq!((info.applied, info.ut1_departure), (true, want as u32));
        unsafe {
            sidereon_fusion_correction_report_free(report);
            sidereon_fusion_filter_free(filter);
        }
    }
}
