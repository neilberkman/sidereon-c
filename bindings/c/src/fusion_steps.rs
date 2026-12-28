//! The steps of the inertial filter as calls of their own: the error-state matrices, one
//! Kalman correction of a stated state, a filter from a full covariance, raw GNSS updates
//! over any ephemeris source, and the states of a recorded and of a smoothed run.

use super::*;
use crate::ephemeris_source::{on_source, with_source};
use crate::fusion::{
    flatten_mat3_local, flatten_matrix, fusion_filter_config_from_c, fusion_filter_from_state,
    fusion_history_epoch, fusion_innovation_gate_from_c, fusion_layout_from_c,
    fusion_state_parts_to_c, imu_spec_from_c, map_fusion_codec_error, map_fusion_error,
    matrix_from_flat, nav_state_from_c, smoothed_fusion_epoch, tight_epoch_from_c,
    tight_epoch_ranges, SidereonFusionFilter, SidereonFusionFilterConfig, SidereonFusionImuSpec,
    SidereonFusionInnovationGate, SidereonFusionNavState, SidereonFusionRtsHistory,
    SidereonFusionRtsHistoryBuilder, SidereonFusionState, SidereonFusionTightEpoch,
    SidereonFusionTimeSyncUpdate, SidereonFusionUpdate, SidereonSmoothedFusionTrajectory,
};
use crate::geometry_source::write_list;
use sidereon_core::fusion::{
    ekf_correct_closed_loop, error_state_process_noise_discrete,
    error_state_system_matrix_ecef_with_imu_to_body, error_state_transition_matrix,
    joseph_covariance_update, predict_error_state_covariance, reproject_covariance_psd,
    ukf_correct_closed_loop, EkfCorrection, EkfCorrectionReport, EkfUpdateOptions,
    ErrorStateImuKinematics, FusionError, InertialFilterSnapshot, InsFilterState,
    SerializableFusionState, UkfUpdateOptions, UnscentedTransformOptions,
};
use sidereon_core::observables::ObservableEphemerisSource;

/// A navigation state with the covariance of its errors, which a Kalman correction changes.
/// Release it with sidereon_ins_filter_state_free.
pub struct SidereonInsFilterState {
    pub(crate) inner: InsFilterState,
}

/// What a Kalman correction did. Release it with sidereon_fusion_correction_report_free.
pub struct SidereonFusionCorrectionReport {
    inner: EkfCorrectionReport,
    ut1_departure: SidereonDegradeReason,
}

/// A linear measurement of the error state with `row_count` rows.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonFusionCorrection {
    /// Measured minus predicted, `row_count` values.
    pub innovation: *const f64,
    /// Number of rows, at least 1.
    pub row_count: usize,
    /// Row-major derivatives by the error state, `row_count` times the dimension of the
    /// state.
    pub design: *const f64,
    /// Row-major covariance of the measurement, `row_count` times `row_count`.
    pub measurement_covariance: *const f64,
}

/// Tests of the innovation before a correction. At most one of the two can be stated.
/// sidereon_fusion_correction_options_init states none.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonFusionCorrectionOptions {
    /// Whether `innovation_gate` is read.
    pub has_innovation_gate: bool,
    /// Leaves out single rows.
    pub innovation_gate: SidereonFusionInnovationGate,
    /// Whether `joint_innovation_gate_probability` is read.
    pub has_joint_innovation_gate_probability: bool,
    /// Probability that a good measurement fails the test of all rows together, between 0
    /// and 1.
    pub joint_innovation_gate_probability: f64,
    /// Spread of the sigma points. The unscented correction reads the three values; the
    /// extended one refuses others than those of
    /// sidereon_fusion_correction_options_init.
    pub ukf_alpha: f64,
    /// Shape of the distribution of the sigma points.
    pub ukf_beta: f64,
    /// Second scale of the sigma points.
    pub ukf_kappa: f64,
}

/// Summary of a Kalman correction.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SidereonFusionCorrectionInfo {
    /// Whether the state and the covariance were changed.
    pub applied: bool,
    /// Normalized innovation squared.
    pub normalized_innovation_squared: f64,
    /// Number of rows that were used.
    pub accepted_rows: usize,
    /// Number of rows that were left out.
    pub rejected_rows: usize,
    /// Dimension of the error state, with the two receiver clock states for raw GNSS
    /// updates.
    pub state_dimension: usize,
    /// Number of rows of the innovation covariance and columns of the gain.
    pub innovation_dimension: usize,
    /// Whether single rows were tested, and the fields up to `coasted` are set.
    pub has_innovation_gate: bool,
    /// Limit of the test in sigma.
    pub gate_threshold_sigma: f64,
    /// Smallest number of rows for a correction.
    pub gate_min_rows: usize,
    /// Number of rows before the test.
    pub gate_input_rows: usize,
    /// Whether `max_abs_normalized_innovation` is set.
    pub has_max_abs_normalized_innovation: bool,
    /// Largest normalized innovation of all rows.
    pub max_abs_normalized_innovation: f64,
    /// Whether `max_rejected_abs_normalized_innovation` is set.
    pub has_max_rejected_abs_normalized_innovation: bool,
    /// Largest normalized innovation of the rows that were left out.
    pub max_rejected_abs_normalized_innovation: f64,
    /// Whether too few rows were left for a correction.
    pub coasted: bool,
    /// Whether all rows were tested together, and the joint fields are set.
    pub has_joint_gate: bool,
    /// Statistic of the joint test.
    pub joint_statistic: f64,
    /// Degrees of freedom of the joint test.
    pub joint_degrees_of_freedom: usize,
    /// Limit of the statistic.
    pub joint_threshold: f64,
    /// Probability that the limit belongs to.
    pub joint_probability: f64,
    /// Whether the joint test accepted the measurement.
    pub joint_accepted: bool,
    /// SidereonDegradeReason value: whether a satellite position used the Earth rotation
    /// from outside the UT1 table.
    pub ut1_departure: u32,
}

/// Values of a Kalman correction.
#[repr(u32)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonFusionCorrectionValues {
    /// Covariance of the innovation, `innovation_dimension` squared.
    InnovationCovariance = 0,
    /// Gain, `state_dimension` rows and `innovation_dimension` columns.
    KalmanGain = 1,
    /// Estimated errors of the state, `state_dimension` values.
    ErrorState = 2,
}

unsafe fn covariance_from_c(
    fn_name: &str,
    arg_name: &str,
    values: *const f64,
    dimension: usize,
) -> Result<Vec<Vec<f64>>, SidereonStatus> {
    let count = square(fn_name, dimension)?;
    let values = require_filled_slice(values, count, fn_name, arg_name)?;
    matrix_from_flat(fn_name, values, dimension)
}

fn square(fn_name: &str, dimension: usize) -> Result<usize, SidereonStatus> {
    dimension
        .checked_mul(dimension)
        .ok_or_else(|| extra_invalid_arg(fn_name, "dimension is too large"))
}

/// `rows` by `columns` values.
unsafe fn rows_from_c(
    fn_name: &str,
    arg_name: &str,
    values: *const f64,
    rows: usize,
    columns: usize,
) -> Result<Vec<Vec<f64>>, SidereonStatus> {
    let count = rows
        .checked_mul(columns)
        .ok_or_else(|| extra_invalid_arg(fn_name, format!("{arg_name} is too large")))?;
    let values = require_filled_slice(values, count, fn_name, arg_name)?;
    Ok(values.chunks(columns).map(<[f64]>::to_vec).collect())
}

unsafe fn write_matrix(
    fn_name: &str,
    matrix: Result<Vec<Vec<f64>>, FusionError>,
    out: *mut f64,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    match matrix {
        Ok(matrix) => write_list(
            fn_name,
            &flatten_matrix(&matrix),
            out,
            len,
            out_written,
            out_required,
        ),
        Err(err) => map_fusion_error(fn_name, err),
    }
}

/// Make a covariance exactly symmetric and take out negative eigenvalues of the size of a
/// rounding error. A matrix with a larger negative eigenvalue is refused.
///
/// `covariance` and `out` are row-major with `dimension` rows.
///
/// Safety: `covariance` points to `dimension` squared doubles; `out` points to `len`
/// doubles or is NULL when `len` is 0; `out_written` and `out_required` point to size_t
/// values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_fusion_covariance_reproject_psd(
    covariance: *const f64,
    dimension: usize,
    out: *mut f64,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_fusion_covariance_reproject_psd";
    clear_outputs!(
        [out_written, out_required; out => len],
        [covariance => dimension.saturating_mul(dimension)]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let mut matrix = c_try!(covariance_from_c(OP, "covariance", covariance, dimension));
        let done = reproject_covariance_psd(&mut matrix, "covariance").map(|()| matrix);
        write_matrix(OP, done, out, len, out_written, out_required)
    })
}

/// Whether a covariance of any size is symmetric and positive semidefinite up to rounding
/// errors, as the filter requires it.
///
/// Safety: `covariance` points to `dimension` squared doubles; `out` points to a bool.
#[no_mangle]
pub unsafe extern "C" fn sidereon_fusion_covariance_is_psd(
    covariance: *const f64,
    dimension: usize,
    out: *mut bool,
) -> SidereonStatus {
    const OP: &str = "sidereon_fusion_covariance_is_psd";
    clear_outputs!([out], [covariance => dimension.saturating_mul(dimension)]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        let matrix = c_try!(covariance_from_c(OP, "covariance", covariance, dimension));
        match sidereon_core::fusion::covariance_is_positive_semidefinite(&matrix) {
            Ok(answer) => {
                *out = answer;
                SidereonStatus::Ok
            }
            Err(err) => map_fusion_error(OP, err),
        }
    })
}

/// The system matrix of the error state in Earth-fixed axes, per second, row-major. The
/// order of the error state is position, velocity, attitude, accelerometer bias and
/// gyroscope bias, and for the layout TwentyOne the two scale factors.
///
/// `specific_force_body_mps2` and `angular_rate_body_rps` are in the axes of the body.
/// `imu_to_body_dcm` is a row-major rotation matrix, or NULL for sensor axes along those
/// of the body. The scale factors of `state` have no influence.
///
/// Safety: `state` and `imu_spec` point to one struct; the vectors point to 3 doubles;
/// `imu_to_body_dcm` is NULL or points to 9 doubles; `out` points to `len` doubles or is
/// NULL when `len` is 0; `out_written` and `out_required` point to size_t values.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_fusion_error_state_system_matrix(
    state: *const SidereonFusionNavState,
    layout: u32,
    specific_force_body_mps2: *const f64,
    angular_rate_body_rps: *const f64,
    imu_spec: *const SidereonFusionImuSpec,
    imu_to_body_dcm: *const f64,
    out: *mut f64,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_fusion_error_state_system_matrix";
    clear_outputs!(
        [out_written, out_required; out => len],
        [
            state,
            specific_force_body_mps2 => 3,
            angular_rate_body_rps => 3,
            imu_spec,
            imu_to_body_dcm => 9
        ]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let state = c_try!(nav_state_from_c(
            OP,
            c_try!(require_ref(state, OP, "state"))
        ));
        let layout = c_try!(fusion_layout_from_c(OP, layout));
        let force = *c_try!(require_f64_array::<3>(
            specific_force_body_mps2,
            OP,
            "specific_force_body_mps2"
        ));
        let rate = *c_try!(require_f64_array::<3>(
            angular_rate_body_rps,
            OP,
            "angular_rate_body_rps"
        ));
        let spec = imu_spec_from_c(*c_try!(require_ref(imu_spec, OP, "imu_spec")));
        let rotation = if imu_to_body_dcm.is_null() {
            [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]
        } else {
            c_try!(read_mat3(OP, "imu_to_body_dcm", imu_to_body_dcm))
        };
        let matrix = ErrorStateImuKinematics::new(force, rate).and_then(|kinematics| {
            error_state_system_matrix_ecef_with_imu_to_body(
                &state, kinematics, &spec, layout, rotation,
            )
        });
        write_matrix(OP, matrix, out, len, out_written, out_required)
    })
}

/// The transition matrix of the error state over `dt_s` seconds, to the second order, from
/// a system matrix. `dimension` is 15 or 21.
///
/// Safety: `system_matrix` points to `dimension` squared doubles; `out` points to `len`
/// doubles or is NULL when `len` is 0; `out_written` and `out_required` point to size_t
/// values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_fusion_error_state_transition_matrix(
    system_matrix: *const f64,
    dimension: usize,
    dt_s: f64,
    out: *mut f64,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_fusion_error_state_transition_matrix";
    clear_outputs!(
        [out_written, out_required; out => len],
        [system_matrix => dimension.saturating_mul(dimension)]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let matrix = c_try!(rows_from_c(
            OP,
            "system_matrix",
            system_matrix,
            dimension,
            dimension
        ));
        let transition = error_state_transition_matrix(&matrix, dt_s);
        write_matrix(OP, transition, out, len, out_written, out_required)
    })
}

/// The covariance that the noise of the sensors adds to the error state over `dt_s`
/// seconds, row-major.
///
/// Safety: `imu_spec` points to one struct; `out` points to `len` doubles or is NULL when
/// `len` is 0; `out_written` and `out_required` point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_fusion_error_state_process_noise(
    imu_spec: *const SidereonFusionImuSpec,
    layout: u32,
    dt_s: f64,
    out: *mut f64,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_fusion_error_state_process_noise";
    clear_outputs!([out_written, out_required; out => len], [imu_spec]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let spec = imu_spec_from_c(*c_try!(require_ref(imu_spec, OP, "imu_spec")));
        let layout = c_try!(fusion_layout_from_c(OP, layout));
        let noise = error_state_process_noise_discrete(&spec, dt_s, layout);
        write_matrix(OP, noise, out, len, out_written, out_required)
    })
}

/// The covariance after a step with a transition matrix and a process noise. `dimension` is
/// 15 or 21 and holds for the three matrices.
///
/// Safety: the matrices point to `dimension` squared doubles; `out` points to `len` doubles
/// or is NULL when `len` is 0; `out_written` and `out_required` point to size_t values.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_fusion_error_state_predict_covariance(
    covariance: *const f64,
    transition_matrix: *const f64,
    process_noise: *const f64,
    dimension: usize,
    out: *mut f64,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_fusion_error_state_predict_covariance";
    let count = dimension.saturating_mul(dimension);
    clear_outputs!(
        [out_written, out_required; out => len],
        [covariance => count, transition_matrix => count, process_noise => count]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let mut matrix = c_try!(covariance_from_c(OP, "covariance", covariance, dimension));
        let transition = c_try!(rows_from_c(
            OP,
            "transition_matrix",
            transition_matrix,
            dimension,
            dimension
        ));
        let noise = c_try!(covariance_from_c(
            OP,
            "process_noise",
            process_noise,
            dimension
        ));
        let done = predict_error_state_covariance(&mut matrix, &transition, &noise);
        write_matrix(
            OP,
            done.map(|()| matrix),
            out,
            len,
            out_written,
            out_required,
        )
    })
}

/// The covariance after a correction with any gain, in the form of Joseph.
///
/// `design` has `row_count` rows of `dimension` values, `kalman_gain` has `dimension` rows
/// of `row_count` values, and `measurement_covariance` is `row_count` squared.
///
/// Safety: the matrices point to the stated numbers of doubles; `out` points to `len`
/// doubles or is NULL when `len` is 0; `out_written` and `out_required` point to size_t
/// values.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_fusion_joseph_covariance_update(
    covariance: *const f64,
    dimension: usize,
    design: *const f64,
    row_count: usize,
    kalman_gain: *const f64,
    measurement_covariance: *const f64,
    out: *mut f64,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_fusion_joseph_covariance_update";
    let mixed = dimension.saturating_mul(row_count);
    clear_outputs!(
        [out_written, out_required; out => len],
        [
            covariance => dimension.saturating_mul(dimension),
            design => mixed,
            kalman_gain => mixed,
            measurement_covariance => row_count.saturating_mul(row_count)
        ]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let covariance = c_try!(covariance_from_c(OP, "covariance", covariance, dimension));
        let design = c_try!(rows_from_c(OP, "design", design, row_count, dimension));
        let gain = c_try!(rows_from_c(
            OP,
            "kalman_gain",
            kalman_gain,
            dimension,
            row_count
        ));
        let noise = c_try!(covariance_from_c(
            OP,
            "measurement_covariance",
            measurement_covariance,
            row_count
        ));
        let done = joseph_covariance_update(&covariance, &design, &gain, &noise);
        write_matrix(OP, done, out, len, out_written, out_required)
    })
}

/// `state` with estimated errors taken out, as a correction does it. `error_state` has the
/// 15 values in the order of sidereon_fusion_error_state_system_matrix; the scale factors
/// stay as they are.
///
/// Safety: `state` and `out` point to one struct; `error_state` points to `len` doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_fusion_apply_error_state(
    state: *const SidereonFusionNavState,
    error_state: *const f64,
    len: usize,
    out: *mut SidereonFusionNavState,
) -> SidereonStatus {
    const OP: &str = "sidereon_fusion_apply_error_state";
    clear_outputs!([out], [state, error_state => len]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        let raw = c_try!(require_ref(state, OP, "state"));
        let mut nominal = c_try!(nav_state_from_c(OP, raw));
        let errors = c_try!(require_filled_slice(error_state, len, OP, "error_state"));
        let layout = sidereon_core::fusion::ErrorStateLayout::Fifteen;
        match sidereon_core::fusion::apply_closed_loop_error(&mut nominal, errors, layout) {
            Ok(()) => {
                *out = nav_state_to_c(&nominal, raw.accel_scale_factor, raw.gyro_scale_factor);
                SidereonStatus::Ok
            }
            Err(err) => map_fusion_error(OP, err),
        }
    })
}

fn nav_state_to_c(
    state: &sidereon_core::fusion::NavState,
    accel_scale_factor: [f64; 3],
    gyro_scale_factor: [f64; 3],
) -> SidereonFusionNavState {
    SidereonFusionNavState {
        t_j2000_s: state.t_j2000_s,
        position_ecef_m: state.position_ecef_m,
        velocity_ecef_mps: state.velocity_ecef_mps,
        attitude_body_to_ecef: flatten_mat3_local(state.attitude_body_to_ecef),
        accel_bias_mps2: state.accel_bias_mps2,
        gyro_bias_rps: state.gyro_bias_rps,
        accel_scale_factor,
        gyro_scale_factor,
    }
}

/// Make a state from a navigation state and the full covariance of its errors, row-major in
/// the order of sidereon_fusion_error_state_system_matrix. `layout` is a
/// SidereonFusionErrorStateLayout value; its dimension squared is `covariance_len`. Scale
/// factors other than 0 are refused for the layout Fifteen.
///
/// Safety: `initial` points to one struct; `covariance` points to `covariance_len` doubles;
/// `out_state` points to a SidereonInsFilterState*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ins_filter_state_new(
    initial: *const SidereonFusionNavState,
    layout: u32,
    covariance: *const f64,
    covariance_len: usize,
    out_state: *mut *mut SidereonInsFilterState,
) -> SidereonStatus {
    const OP: &str = "sidereon_ins_filter_state_new";
    clear_outputs!([out_state], [initial, covariance => covariance_len]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_state, OP, "out_state"));
        let initial = c_try!(require_ref(initial, OP, "initial"));
        let layout = c_try!(fusion_layout_from_c(OP, layout));
        let values = c_try!(require_filled_slice(
            covariance,
            covariance_len,
            OP,
            "covariance"
        ));
        let covariance = c_try!(matrix_from_flat(OP, values, layout.dimension()));
        let nominal = c_try!(nav_state_from_c(OP, initial));
        let state = InsFilterState::new(nominal, layout, covariance).and_then(|mut state| {
            state.accel_scale_factor = initial.accel_scale_factor;
            state.gyro_scale_factor = initial.gyro_scale_factor;
            state.validate().map(|()| state)
        });
        match state {
            Ok(inner) => {
                write_boxed_handle(out, SidereonInsFilterState { inner });
                SidereonStatus::Ok
            }
            Err(err) => map_fusion_error(OP, err),
        }
    })
}

/// Copy the state and the covariance that a filter has now.
///
/// Safety: `filter` is a live handle; `out_state` points to a SidereonInsFilterState*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ins_filter_state_from_filter(
    filter: *const SidereonFusionFilter,
    out_state: *mut *mut SidereonInsFilterState,
) -> SidereonStatus {
    const OP: &str = "sidereon_ins_filter_state_from_filter";
    clear_outputs!([out_state], [filter]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_state, OP, "out_state"));
        let inner = c_try!(require_ref(filter, OP, "filter"))
            .inner
            .state()
            .clone();
        write_boxed_handle(out, SidereonInsFilterState { inner });
        SidereonStatus::Ok
    })
}

/// Read the navigation state and the dimension of its error state.
///
/// Safety: `state` is a live handle; `out` and `out_dimension` point to one value of their
/// type.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ins_filter_state_nominal(
    state: *const SidereonInsFilterState,
    out: *mut SidereonFusionNavState,
    out_dimension: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_ins_filter_state_nominal";
    clear_outputs!([out, out_dimension], [state]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        let out_dimension = c_try!(require_out(out_dimension, OP, "out_dimension"));
        let state = &c_try!(require_ref(state, OP, "state")).inner;
        *out = nav_state_to_c(
            &state.nominal,
            state.accel_scale_factor,
            state.gyro_scale_factor,
        );
        *out_dimension = state.dimension();
        SidereonStatus::Ok
    })
}

/// Copy the row-major covariance of the error state.
///
/// Safety: `state` is a live handle; `out` points to `len` doubles or is NULL when `len` is
/// 0; `out_written` and `out_required` point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ins_filter_state_covariance(
    state: *const SidereonInsFilterState,
    out: *mut f64,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_ins_filter_state_covariance";
    clear_outputs!([out_written, out_required; out => len], [state]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let state = c_try!(require_ref(state, OP, "state"));
        let values = flatten_matrix(&state.inner.covariance);
        write_list(OP, &values, out, len, out_written, out_required)
    })
}

/// Release a state. NULL is ignored.
///
/// Safety: `state` is a handle from sidereon_ins_filter_state_new or
/// sidereon_ins_filter_state_from_filter, or NULL.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ins_filter_state_free(state: *mut SidereonInsFilterState) {
    free_boxed(state);
}

/// Make a fusion filter that starts from a state with its full covariance.
/// `config->error_state_layout` has to be the layout of the state. The state is copied.
///
/// Safety: `state` is a live handle; `config` points to one struct; `out_filter` points to
/// a SidereonFusionFilter*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_fusion_filter_create_with_state(
    state: *const SidereonInsFilterState,
    config: *const SidereonFusionFilterConfig,
    out_filter: *mut *mut SidereonFusionFilter,
) -> SidereonStatus {
    const OP: &str = "sidereon_fusion_filter_create_with_state";
    clear_outputs!([out_filter], [state, config]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_filter, OP, "out_filter"));
        let state = &c_try!(require_ref(state, OP, "state")).inner;
        let raw = c_try!(require_ref(config, OP, "config"));
        if c_try!(fusion_layout_from_c(OP, raw.error_state_layout)) != state.layout() {
            return extra_invalid_arg(OP, "config->error_state_layout is not that of the state");
        }
        let config = c_try!(fusion_filter_config_from_c(OP, raw));
        let filter = c_try!(fusion_filter_from_state(OP, state.clone(), config, raw));
        write_boxed_handle(out, filter);
        SidereonStatus::Ok
    })
}

/// Fill `*out` with options without a test and with the default sigma points.
///
/// Safety: `out` points to a SidereonFusionCorrectionOptions.
#[no_mangle]
pub unsafe extern "C" fn sidereon_fusion_correction_options_init(
    out: *mut SidereonFusionCorrectionOptions,
) -> SidereonStatus {
    const OP: &str = "sidereon_fusion_correction_options_init";
    clear_outputs!([out], []);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(require_uninit_out(out, OP, "out")).write(default_options());
        SidereonStatus::Ok
    })
}

fn default_options() -> SidereonFusionCorrectionOptions {
    let transform = UnscentedTransformOptions::default();
    SidereonFusionCorrectionOptions {
        has_innovation_gate: false,
        innovation_gate: SidereonFusionInnovationGate {
            threshold_sigma: 0.0,
            min_rows: 0,
        },
        has_joint_innovation_gate_probability: false,
        joint_innovation_gate_probability: 0.0,
        ukf_alpha: transform.alpha,
        ukf_beta: transform.beta,
        ukf_kappa: transform.kappa,
    }
}

unsafe fn correction_from_c(
    fn_name: &str,
    correction: *const SidereonFusionCorrection,
    dimension: usize,
) -> Result<EkfCorrection, SidereonStatus> {
    let raw = require_ref(correction, fn_name, "correction")?;
    let rows = raw.row_count;
    EkfCorrection::new(
        require_filled_slice(raw.innovation, rows, fn_name, "correction->innovation")?.to_vec(),
        rows_from_c(fn_name, "correction->design", raw.design, rows, dimension)?,
        covariance_from_c(
            fn_name,
            "correction->measurement_covariance",
            raw.measurement_covariance,
            rows,
        )?,
    )
    .map_err(|err| map_fusion_error(fn_name, err))
}

unsafe fn correct(
    fn_name: &str,
    state: *mut SidereonInsFilterState,
    correction: *const SidereonFusionCorrection,
    options: *const SidereonFusionCorrectionOptions,
    out_report: *mut *mut SidereonFusionCorrectionReport,
    unscented: bool,
) -> SidereonStatus {
    engine_error_operation_boundary(fn_name, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_report, fn_name, "out_report"));
        *out = ptr::null_mut();
        let state = &mut c_try!(require_mut(state, fn_name, "state")).inner;
        let correction = c_try!(correction_from_c(fn_name, correction, state.dimension()));
        let options = options.as_ref().copied().unwrap_or_else(default_options);
        let gate =
            fusion_innovation_gate_from_c(options.has_innovation_gate, options.innovation_gate);
        let joint = options
            .has_joint_innovation_gate_probability
            .then_some(options.joint_innovation_gate_probability);
        let transform = UnscentedTransformOptions::default()
            .with_alpha(options.ukf_alpha)
            .with_beta(options.ukf_beta)
            .with_kappa(options.ukf_kappa);
        // A refused correction leaves the state as it was.
        let mut next = state.clone();
        let report = if unscented {
            let options = UkfUpdateOptions::default()
                .with_transform(transform)
                .with_innovation_gate(gate)
                .with_joint_innovation_gate_probability(joint);
            ukf_correct_closed_loop(&mut next, &correction, options)
        } else {
            if transform != UnscentedTransformOptions::default() {
                return extra_invalid_arg(
                    fn_name,
                    "options state sigma points, which the extended correction does not have",
                );
            }
            let options = EkfUpdateOptions::default()
                .with_innovation_gate(gate)
                .with_joint_innovation_gate_probability(joint);
            ekf_correct_closed_loop(&mut next, &correction, options)
        };
        match report {
            Ok(inner) => {
                *state = next;
                write_boxed_handle(
                    out,
                    SidereonFusionCorrectionReport {
                        inner,
                        ut1_departure: SidereonDegradeReason::None,
                    },
                );
                SidereonStatus::Ok
            }
            Err(err) => map_fusion_error(fn_name, err),
        }
    })
}

/// Correct a state and its covariance with one measurement, as the extended Kalman filter
/// does. The estimated errors are taken out of the state. NULL `options` test nothing. A
/// measurement that fails a test is reported and leaves the state as it was; so does an
/// error.
///
/// Safety: `state` is a live handle that no other thread uses during the call;
/// `correction` points to one struct with live arrays; `options` is NULL or points to one
/// struct; `out_report` points to a SidereonFusionCorrectionReport*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ins_filter_state_ekf_correct(
    state: *mut SidereonInsFilterState,
    correction: *const SidereonFusionCorrection,
    options: *const SidereonFusionCorrectionOptions,
    out_report: *mut *mut SidereonFusionCorrectionReport,
) -> SidereonStatus {
    correct(
        "sidereon_ins_filter_state_ekf_correct",
        state,
        correction,
        options,
        out_report,
        false,
    )
}

/// sidereon_ins_filter_state_ekf_correct with the sigma points of the unscented Kalman
/// filter.
///
/// Safety: as for sidereon_ins_filter_state_ekf_correct.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ins_filter_state_ukf_correct(
    state: *mut SidereonInsFilterState,
    correction: *const SidereonFusionCorrection,
    options: *const SidereonFusionCorrectionOptions,
    out_report: *mut *mut SidereonFusionCorrectionReport,
) -> SidereonStatus {
    correct(
        "sidereon_ins_filter_state_ukf_correct",
        state,
        correction,
        options,
        out_report,
        true,
    )
}

/// The report of the last update of a filter that succeeded, of any kind, with its gain and
/// innovation covariance and whether it used the Earth rotation from outside the UT1 table.
/// A filter without an update, or whose state was restored after it, is refused.
///
/// Safety: `filter` is a live handle; `out_report` points to a
/// SidereonFusionCorrectionReport*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_fusion_filter_last_correction(
    filter: *const SidereonFusionFilter,
    out_report: *mut *mut SidereonFusionCorrectionReport,
) -> SidereonStatus {
    const OP: &str = "sidereon_fusion_filter_last_correction";
    clear_outputs!([out_report], [filter]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_report, OP, "out_report"));
        let filter = c_try!(require_ref(filter, OP, "filter"));
        let Some(update) = &filter.last_update else {
            return extra_invalid_arg(OP, "the filter has no update");
        };
        let report = SidereonFusionCorrectionReport {
            inner: update.ekf.clone(),
            ut1_departure: update
                .ut1_degraded
                .map_or(SidereonDegradeReason::None, crate::degrade_reason_to_c),
        };
        write_boxed_handle(out, report);
        SidereonStatus::Ok
    })
}

/// Read the summary of a correction.
///
/// Safety: `report` is a live handle; `out` points to a SidereonFusionCorrectionInfo.
#[no_mangle]
pub unsafe extern "C" fn sidereon_fusion_correction_report_info(
    report: *const SidereonFusionCorrectionReport,
    out: *mut SidereonFusionCorrectionInfo,
) -> SidereonStatus {
    const OP: &str = "sidereon_fusion_correction_report_info";
    clear_outputs!([out], [report]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        let report = c_try!(require_ref(report, OP, "report"));
        let inner = &report.inner;
        let gate = inner.innovation_gate.as_ref();
        let largest = gate.and_then(|gate| gate.max_abs_normalized_innovation);
        let rejected = gate.and_then(|gate| gate.max_rejected_abs_normalized_innovation);
        let joint = inner.joint_innovation_gate;
        *out = SidereonFusionCorrectionInfo {
            applied: inner.applied,
            normalized_innovation_squared: inner.normalized_innovation_squared,
            accepted_rows: inner.accepted_rows,
            rejected_rows: inner.rejected_rows,
            state_dimension: inner.dx.len(),
            innovation_dimension: inner.innovation_covariance.len(),
            has_innovation_gate: gate.is_some(),
            gate_threshold_sigma: gate.map_or(0.0, |gate| gate.threshold_sigma),
            gate_min_rows: gate.map_or(0, |gate| gate.min_rows),
            gate_input_rows: gate.map_or(0, |gate| gate.input_rows),
            has_max_abs_normalized_innovation: largest.is_some(),
            max_abs_normalized_innovation: largest.unwrap_or(0.0),
            has_max_rejected_abs_normalized_innovation: rejected.is_some(),
            max_rejected_abs_normalized_innovation: rejected.unwrap_or(0.0),
            coasted: gate.is_some_and(|gate| gate.coasted),
            has_joint_gate: joint.is_some(),
            joint_statistic: joint.map_or(0.0, |joint| joint.statistic),
            joint_degrees_of_freedom: joint.map_or(0, |joint| joint.degrees_of_freedom),
            joint_threshold: joint.map_or(0.0, |joint| joint.threshold),
            joint_probability: joint.map_or(0.0, |joint| joint.false_alarm_probability),
            joint_accepted: joint.is_some_and(|joint| joint.accepted),
            ut1_departure: report.ut1_departure as u32,
        };
        SidereonStatus::Ok
    })
}

/// Copy values of a correction, row-major. `part` is a SidereonFusionCorrectionValues value.
///
/// Safety: `report` is a live handle; `out` points to `len` doubles or is NULL when `len` is
/// 0; `out_written` and `out_required` point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_fusion_correction_report_values(
    report: *const SidereonFusionCorrectionReport,
    part: u32,
    out: *mut f64,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_fusion_correction_report_values";
    clear_outputs!([out_written, out_required; out => len], [report]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        use SidereonFusionCorrectionValues as V;
        c_try!(init_copy_counts(OP, out_written, out_required));
        let report = &c_try!(require_ref(report, OP, "report")).inner;
        let values = match part {
            x if x == V::InnovationCovariance as u32 => {
                flatten_matrix(&report.innovation_covariance)
            }
            x if x == V::KalmanGain as u32 => flatten_matrix(&report.kalman_gain),
            x if x == V::ErrorState as u32 => report.dx.clone(),
            other => return extra_invalid_arg(OP, format!("unknown values {other}")),
        };
        write_list(OP, &values, out, len, out_written, out_required)
    })
}

/// Release a report. NULL is ignored.
///
/// Safety: `report` is a handle from a correction or from
/// sidereon_fusion_filter_last_correction, or NULL.
#[no_mangle]
pub unsafe extern "C" fn sidereon_fusion_correction_report_free(
    report: *mut SidereonFusionCorrectionReport,
) {
    free_boxed(report);
}

/// Run `body` with the filter, any ephemeris source and the epoch.
unsafe fn tight_with_source<T>(
    fn_name: &str,
    filter: *mut SidereonFusionFilter,
    source: *const SidereonEphemerisSourceRef,
    epoch: *const SidereonFusionTightEpoch,
    body: impl FnOnce(
        &mut SidereonFusionFilter,
        &dyn ObservableEphemerisSource,
        &sidereon_core::fusion::TightGnssEpoch,
    ) -> Result<T, FusionError>,
) -> Result<T, SidereonStatus> {
    let filter = require_mut(filter, fn_name, "filter")?;
    let epoch = tight_epoch_from_c(fn_name, epoch)?;
    // A function of the caller that fails ends the call after the update, so the filter is
    // changed only when both succeed.
    let mut next = SidereonFusionFilter {
        inner: filter.inner.clone(),
        last_update: None,
    };
    let done = with_source(fn_name, source, |any| {
        on_source!(any, |source| body(&mut next, source, &epoch))
            .map_err(|err| map_fusion_error(fn_name, err))
    })?;
    *filter = next;
    Ok(done)
}

/// Update a filter with the raw GNSS observations of an epoch over any ephemeris source. A
/// call that fails leaves the filter as it was.
///
/// `history` is NULL, or records the update for the smoother.
///
/// Safety: `filter` is a live handle that no other thread uses during the call; `source`
/// points to an initialized source with live handles; `epoch` points to one struct with
/// live observations; `history` is NULL or a live handle; `out_update` points to a
/// SidereonFusionUpdate.
#[no_mangle]
pub unsafe extern "C" fn sidereon_fusion_filter_update_tight_with_source(
    filter: *mut SidereonFusionFilter,
    source: *const SidereonEphemerisSourceRef,
    epoch: *const SidereonFusionTightEpoch,
    history: *mut SidereonFusionRtsHistoryBuilder,
    out_update: *mut SidereonFusionUpdate,
) -> SidereonStatus {
    const OP: &str = "sidereon_fusion_filter_update_tight_with_source";
    clear_outputs!(
        [out_update],
        [filter, source, epoch, history],
        [tight_epoch_ranges(epoch), crate::source_ranges(source)]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_update, OP, "out_update"));
        let mut recorded = history.as_ref().map(|history| history.inner.clone());
        let update = c_try!(tight_with_source(
            OP,
            filter,
            source,
            epoch,
            |filter, source, epoch| {
                let update = match &mut recorded {
                    Some(history) => filter.inner.update_tight_recorded(source, epoch, history)?,
                    None => filter.inner.update_tight(source, epoch)?,
                };
                Ok(filter.keep_update(update))
            }
        ));
        if let (Some(history), Some(recorded)) = (history.as_mut(), recorded) {
            history.inner = recorded;
        }
        *out = update;
        SidereonStatus::Ok
    })
}

/// sidereon_fusion_filter_update_tight_with_source for an epoch that may lie before that of
/// the filter: the filter goes back to it and runs the samples after it again.
///
/// Safety: as for sidereon_fusion_filter_update_tight_with_source; `out_update` points to a
/// SidereonFusionTimeSyncUpdate.
#[no_mangle]
pub unsafe extern "C" fn sidereon_fusion_filter_update_tight_time_sync_with_source(
    filter: *mut SidereonFusionFilter,
    source: *const SidereonEphemerisSourceRef,
    epoch: *const SidereonFusionTightEpoch,
    out_update: *mut SidereonFusionTimeSyncUpdate,
) -> SidereonStatus {
    const OP: &str = "sidereon_fusion_filter_update_tight_time_sync_with_source";
    clear_outputs!(
        [out_update],
        [filter, source, epoch],
        [tight_epoch_ranges(epoch), crate::source_ranges(source)]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_update, OP, "out_update"));
        *out = c_try!(tight_with_source(
            OP,
            filter,
            source,
            epoch,
            |filter, source, epoch| {
                let update = filter.inner.update_tight_time_sync(source, epoch)?;
                Ok(filter.keep_time_sync_update(update))
            }
        ));
        SidereonStatus::Ok
    })
}

/// Write the state of a filter with its retained history as JSON, not null-terminated. Every
/// double is there as `bits`, the integer of its 64 bits, so that nothing is lost.
///
/// Safety: `filter` is a live handle; `out` points to `len` bytes or is NULL when `len` is
/// 0; `out_written` and `out_required` point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_fusion_filter_state_json(
    filter: *const SidereonFusionFilter,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_fusion_filter_state_json";
    clear_outputs!([out_written, out_required; out => len], [filter]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let filter = c_try!(require_ref(filter, OP, "filter"));
        let text = filter
            .inner
            .serializable_state()
            .and_then(|state| state.to_json_string());
        match text {
            Ok(text) => write_list(OP, text.as_bytes(), out, len, out_written, out_required),
            Err(err) => map_fusion_codec_error(OP, err),
        }
    })
}

/// Set a filter to a state from sidereon_fusion_filter_state_json. A text that is not such a
/// state is refused and the filter stays as it was.
///
/// Safety: `filter` is a live handle that no other thread uses during the call; `text`
/// points to `len` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn sidereon_fusion_filter_restore_state_json(
    filter: *mut SidereonFusionFilter,
    text: *const u8,
    len: usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_fusion_filter_restore_state_json";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let filter = c_try!(require_mut(filter, OP, "filter"));
        let bytes = c_try!(require_filled_slice(text, len, OP, "text"));
        let Ok(text) = str::from_utf8(bytes) else {
            set_last_error(format!("{OP}: text is not valid UTF-8"));
            return SidereonStatus::InvalidToken;
        };
        let mut next = filter.inner.clone();
        let done = SerializableFusionState::from_json_str(text)
            .and_then(|state| next.restore_serializable_state(&state));
        match done {
            Ok(()) => {
                *filter = SidereonFusionFilter {
                    inner: next,
                    last_update: None,
                };
                SidereonStatus::Ok
            }
            Err(err) => map_fusion_codec_error(OP, err),
        }
    })
}

fn snapshot_to_c(snapshot: &InertialFilterSnapshot) -> SidereonFusionState {
    let tight = &snapshot.tight;
    let bias = snapshot.state.dimension() + sidereon_core::fusion::TIGHT_CLOCK_BIAS_OFFSET;
    let drift = snapshot.state.dimension() + sidereon_core::fusion::TIGHT_CLOCK_DRIFT_OFFSET;
    let covariance = |row: usize, column: usize| tight.augmented_covariance[row][column];
    fusion_state_parts_to_c(
        &snapshot.state,
        snapshot.last_body_rate_wrt_ecef_rps,
        (tight.clock_bias_m, tight.clock_drift_m_s),
        [
            covariance(bias, bias),
            covariance(bias, drift),
            covariance(drift, bias),
            covariance(drift, drift),
        ],
    )
}

/// The snapshot of a recorded epoch before or after its update.
unsafe fn recorded<'a>(
    fn_name: &str,
    history: *const SidereonFusionRtsHistory,
    index: usize,
    updated: bool,
) -> Result<&'a InertialFilterSnapshot, SidereonStatus> {
    let history: &'a SidereonFusionRtsHistory = require_ref(history, fn_name, "history")?;
    let epoch = fusion_history_epoch(fn_name, history, index)?;
    Ok(if updated {
        &epoch.updated
    } else {
        &epoch.predicted
    })
}

/// Read the whole state of a recorded epoch: position, velocity, attitude, biases, scale
/// factors and receiver clock. `updated` chooses the state after the update of the epoch,
/// and otherwise it is the one before.
///
/// Safety: `history` is a live handle; `out` points to a SidereonFusionState.
#[no_mangle]
pub unsafe extern "C" fn sidereon_fusion_rts_history_epoch_state(
    history: *const SidereonFusionRtsHistory,
    index: usize,
    updated: bool,
    out: *mut SidereonFusionState,
) -> SidereonStatus {
    const OP: &str = "sidereon_fusion_rts_history_epoch_state";
    clear_outputs!([out], [history]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        *out = snapshot_to_c(c_try!(recorded(OP, history, index, updated)));
        SidereonStatus::Ok
    })
}

/// Copy the row-major covariance of a recorded epoch over the error state and the two
/// receiver clock states, `augmented_dimension` squared values.
///
/// Safety: `history` is a live handle; `out` points to `len` doubles or is NULL when `len`
/// is 0; `out_written` and `out_required` point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_fusion_rts_history_epoch_covariance(
    history: *const SidereonFusionRtsHistory,
    index: usize,
    updated: bool,
    out: *mut f64,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_fusion_rts_history_epoch_covariance";
    clear_outputs!([out_written, out_required; out => len], [history]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let snapshot = c_try!(recorded(OP, history, index, updated));
        let values = flatten_matrix(&snapshot.tight.augmented_covariance);
        write_list(OP, &values, out, len, out_written, out_required)
    })
}

/// Read the whole smoothed state of an epoch: position, velocity, attitude, biases, scale
/// factors and receiver clock.
///
/// Safety: `trajectory` is a live handle; `out` points to a SidereonFusionState.
#[no_mangle]
pub unsafe extern "C" fn sidereon_smoothed_fusion_trajectory_epoch_state(
    trajectory: *const SidereonSmoothedFusionTrajectory,
    index: usize,
    out: *mut SidereonFusionState,
) -> SidereonStatus {
    const OP: &str = "sidereon_smoothed_fusion_trajectory_epoch_state";
    clear_outputs!([out], [trajectory]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        let trajectory = c_try!(require_ref(trajectory, OP, "trajectory"));
        let epoch = c_try!(smoothed_fusion_epoch(OP, trajectory, index));
        *out = snapshot_to_c(&epoch.snapshot);
        SidereonStatus::Ok
    })
}
