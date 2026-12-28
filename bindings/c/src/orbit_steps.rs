//! The parts of a numerical propagation: the derivative of a state, the steps of a
//! continuous output and the use of values outside the UT1 table; and the positions of a
//! source at the steps of a window.

use super::*;
use crate::engine_error::engine_error_operation_boundary;
use crate::ephemeris::SidereonDenseOutput;
use crate::force_models::{force_context_from_c, SidereonForceModel, SidereonPropagationContext};
use crate::geometry_source::write_list;
use crate::reduced::*;
use crate::sp3::SidereonSp3;
use crate::tle::{look_angle_options_v1_from_c, sgp4_error_value, SidereonTle};
use sidereon_core::astro::integrators::DynamicsModel;
use sidereon_core::astro::propagator::dense_output::DenseOutputError;
use sidereon_core::astro::propagator::OrbitalDynamics;
use sidereon_core::orbit::{
    sample_reduced_orbit_source_steps, ReducedOrbitSourceStep, ReducedOrbitSourceStepError,
};
use std::cell::RefCell;

thread_local! {
    /// The record of the last propagation on this thread. It holds no ephemeris and no
    /// provider of the caller.
    static LAST_CONTEXT: RefCell<Option<PropagationContext>> = const { RefCell::new(None) };
}

/// Keep the record of departures that `context` shares with the contexts made from it.
pub(crate) fn record_departures_of(context: &PropagationContext) {
    LAST_CONTEXT.with(|last| *last.borrow_mut() = Some(context.clone()));
}

/// Read whether the last propagation on this thread used a force at an instant outside
/// the UT1 table: `*out_degraded` is the SidereonUt1Degradation of the first such instant.
/// It covers the calls that take a SidereonPropagationContext, a
/// SidereonStatePropagationEnvironment or a SidereonStatePropagationConfig. Only an Earth
/// orientation provider with the permissive mode lets a propagation use such instants;
/// otherwise the call is refused. Read it before the next one of these calls on the
/// thread.
///
/// Safety: out_degraded points to a uint32_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_last_propagation_ut1_degraded(
    out_degraded: *mut u32,
) -> SidereonStatus {
    const OP: &str = "sidereon_last_propagation_ut1_degraded";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_degraded, OP, "out_degraded"));
        let reason = LAST_CONTEXT.with(|last| {
            last.borrow()
                .as_ref()
                .and_then(PropagationContext::ut1_departure)
        });
        *out = SidereonUt1Degradation::from_core(reason) as u32;
        SidereonStatus::Ok
    })
}

/// The rate of change of a Cartesian state.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SidereonStateDerivative {
    /// Rate of the position, km/s.
    pub position_rate_km_s: [f64; 3],
    /// Rate of the velocity, km/s².
    pub velocity_rate_km_s2: [f64; 3],
}

/// Evaluate the equations of motion that the integrators solve: the derivative of a state
/// under a force model. `context` may be NULL.
///
/// Safety: model is a live handle; context is NULL or points to its structure with live
/// handles; out points to a SidereonStateDerivative.
#[no_mangle]
pub unsafe extern "C" fn sidereon_state_propagation_derivative(
    model: *const SidereonForceModel,
    state: SidereonCartesianState,
    context: *const SidereonPropagationContext,
    out: *mut SidereonStateDerivative,
) -> SidereonStatus {
    const OP: &str = "sidereon_state_propagation_derivative";
    clear_outputs!([out], [model, context], [crate::context_ranges(context)]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        let model = c_try!(require_ref(model, OP, "model"));
        let context = force_context_from_c(context, PropagationContext::default());
        let dynamics = OrbitalDynamics {
            force_model: model.inner.as_ref(),
        };
        let derivative = c_try!(dynamics
            .derivative(&cartesian_state_from_c(&state), &context)
            .map_err(|error| crate::covariance::map_propagation_error(OP, error)));
        *out = SidereonStateDerivative {
            position_rate_km_s: derivative.dpos_km_s.into(),
            velocity_rate_km_s2: derivative.dvel_km_s2.into(),
        };
        SidereonStatus::Ok
    })
}

fn map_dense_output_error(fn_name: &str, error: DenseOutputError) -> SidereonStatus {
    set_last_error(format!("{fn_name}: {error}"));
    match error {
        DenseOutputError::NonFiniteState { .. } => SidereonStatus::Solve,
        _ => SidereonStatus::InvalidArgument,
    }
}

/// Evaluate a continuous output at a TDB time in seconds past J2000. A time outside its
/// coverage is refused.
///
/// Safety: output is a live handle; out points to a SidereonCartesianState.
#[no_mangle]
pub unsafe extern "C" fn sidereon_dense_output_eval(
    output: *const SidereonDenseOutput,
    tdb_seconds: f64,
    out: *mut SidereonCartesianState,
) -> SidereonStatus {
    const OP: &str = "sidereon_dense_output_eval";
    clear_outputs!([out], [output]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        let output = c_try!(require_ref(output, OP, "output"));
        let state = c_try!(output
            .inner
            .eval(tdb_seconds)
            .map_err(|error| map_dense_output_error(OP, error)));
        *out = cartesian_state_to_c(&state);
        SidereonStatus::Ok
    })
}

/// One accepted step of the integration behind a continuous output.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonDenseSegment {
    /// Start of the step, TDB seconds past J2000.
    pub start_tdb_seconds: f64,
    /// Length of the step, seconds; negative in a propagation backwards.
    pub step_s: f64,
    /// State at the start.
    pub start: SidereonCartesianState,
    /// State at the end.
    pub end: SidereonCartesianState,
    /// Derivatives at the seven stages of the Dormand-Prince 5(4) step, per second of
    /// step_s. The integration counts the seconds since the start, so they differ from
    /// the derivatives there by the rounding of the epochs.
    pub stages: [SidereonStateDerivative; 7],
}

/// Copy the integration steps of a continuous output in the order of the propagation.
/// Variable-length output contract.
///
/// Safety: output is a live handle; out points to len entries or is NULL when len is 0;
/// out_written and out_required point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_dense_output_segments(
    output: *const SidereonDenseOutput,
    out: *mut SidereonDenseSegment,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_dense_output_segments";
    clear_outputs!([out_written, out_required; out => len], [output]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let output = c_try!(require_ref(output, OP, "output"));
        let segments: Vec<_> = output
            .inner
            .segments
            .iter()
            .map(|segment| SidereonDenseSegment {
                start_tdb_seconds: segment.t_start,
                step_s: segment.h,
                start: cartesian_state_to_c(&segment.y_start),
                end: cartesian_state_to_c(&segment.y_end),
                stages: segment.ks.map(|stage| SidereonStateDerivative {
                    position_rate_km_s: stage.dpos_km_s.into(),
                    velocity_rate_km_s2: stage.dvel_km_s2.into(),
                }),
            })
            .collect();
        write_list(OP, &segments, out, len, out_written, out_required)
    })
}

/// Why a source has no position at a step.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidereonOrbitSourceStepKind {
    /// The position is there.
    Position = 0,
    /// The label of the step names no instant of UTC.
    NoInstant = 1,
    /// The SP3 product has no position.
    Sp3 = 2,
    /// SGP4 refused the epoch.
    Sgp4 = 3,
    /// The state has no conversion to the Earth-fixed frame.
    Frame = 4,
}

/// One step of a source.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonOrbitSourceStep {
    /// Epoch in the time scale of the source: that of the SP3 header, UTC for SGP4.
    pub epoch: SidereonCalendarEpoch,
    /// SidereonOrbitSourceStepKind code.
    pub kind: u32,
    /// Earth-fixed position, metres; zeros without one.
    pub position_ecef_m: [f64; 3],
}

/// The steps of a source. Opaque to C. Release with sidereon_orbit_source_steps_free.
pub struct SidereonOrbitSourceSteps {
    steps: Vec<ReducedOrbitSourceStep>,
}

/// Sample an SP3 satellite at the steps of a window, as the fits and drifts over a source
/// do. A step without a position does not end the call; it has its reason instead.
/// `max_steps` 0 takes the limit of the engine.
///
/// Safety: sp3 is a live handle; sat_id is null-terminated within 8 bytes; sampling points
/// to its structure; out points to handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_orbit_source_steps_from_sp3(
    sp3: *const SidereonSp3,
    sat_id: *const c_char,
    sampling: *const SidereonReducedOrbitSourceSampling,
    max_steps: u64,
    out: *mut *mut SidereonOrbitSourceSteps,
) -> SidereonStatus {
    const OP: &str = "sidereon_orbit_source_steps_from_sp3";
    clear_outputs!([out], [sp3, sampling]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        let sp3 = c_try!(require_ref(sp3, OP, "sp3"));
        let source = ReducedOrbitSource::Sp3 {
            product: &sp3.inner,
            satellite: c_try!(parse_satellite_token(OP, sat_id)),
        };
        let mode = sidereon_core::astro::time::ValidityMode::Strict;
        let (steps, _) = c_try!(source_steps(OP, source, sampling, max_steps, mode));
        write_boxed_handle(out, steps);
        SidereonStatus::Ok
    })
}

/// Sample an SGP4 satellite at the steps of a window in UTC, as the fits and drifts over a
/// source do. A step without a position does not end the call; it has its reason instead.
/// `max_steps` 0 takes the limit of the engine. NULL options refuse a step outside the UT1
/// table. `*out_degraded` is the SidereonUt1Degradation of the steps; it may be NULL.
///
/// Safety: tle is a live handle; sampling points to its structure; options is NULL or
/// points to its structure; out_degraded is NULL or, like out, writable and disjoint.
#[no_mangle]
pub unsafe extern "C" fn sidereon_orbit_source_steps_from_tle(
    tle: *const SidereonTle,
    sampling: *const SidereonReducedOrbitSourceSampling,
    max_steps: u64,
    options: *const SidereonLookAngleOptionsV1,
    out_degraded: *mut u32,
    out: *mut *mut SidereonOrbitSourceSteps,
) -> SidereonStatus {
    const OP: &str = "sidereon_orbit_source_steps_from_tle";
    clear_outputs!([out_degraded, out], [tle, sampling, options]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        let source = ReducedOrbitSource::Sgp4 {
            satellite: &c_try!(require_ref(tle, OP, "tle")).satellite,
        };
        let mode = c_try!(look_angle_options_v1_from_c(OP, options));
        let (steps, degraded) = c_try!(source_steps(OP, source, sampling, max_steps, mode));
        if let Some(out_degraded) = out_degraded.as_mut() {
            *out_degraded = SidereonUt1Degradation::from_core(degraded) as u32;
        }
        write_boxed_handle(out, steps);
        SidereonStatus::Ok
    })
}

unsafe fn source_steps(
    fn_name: &str,
    source: ReducedOrbitSource<'_>,
    sampling: *const SidereonReducedOrbitSourceSampling,
    max_steps: u64,
    mode: sidereon_core::astro::time::ValidityMode,
) -> Result<
    (
        SidereonOrbitSourceSteps,
        Option<sidereon_core::astro::time::DegradeReason>,
    ),
    SidereonStatus,
> {
    let sampling = require_ref(sampling, fn_name, "sampling")?;
    let sampling = ReducedOrbitSourceSampling::new(
        calendar_epoch_from_c(&sampling.t0),
        calendar_epoch_from_c(&sampling.t1),
        sampling.cadence_s,
    );
    let max_steps = if max_steps == 0 {
        sidereon_core::orbit::DEFAULT_MAX_SOURCE_STEPS
    } else {
        max_steps
    };
    let steps = sample_reduced_orbit_source_steps(source, sampling, max_steps, mode)
        .map_err(|error| map_reduced_orbit_source_error(fn_name, error))?;
    Ok((
        SidereonOrbitSourceSteps { steps: steps.value },
        steps.degraded,
    ))
}

/// Copy the steps of a source. Variable-length output contract.
///
/// Safety: steps is a live handle; out points to len entries or is NULL when len is 0;
/// out_written and out_required point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_orbit_source_steps_values(
    steps: *const SidereonOrbitSourceSteps,
    out: *mut SidereonOrbitSourceStep,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_orbit_source_steps_values";
    clear_outputs!([out_written, out_required; out => len], [steps]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let steps = c_try!(require_ref(steps, OP, "steps"));
        let rows: Vec<_> = steps
            .steps
            .iter()
            .map(|step| {
                use ReducedOrbitSourceStepError as E;
                use SidereonOrbitSourceStepKind as Kind;
                let (kind, position_ecef_m) = match &step.outcome {
                    Ok(sample) => (Kind::Position, [sample.x_m, sample.y_m, sample.z_m]),
                    Err(E::NoInstant) => (Kind::NoInstant, [0.0; 3]),
                    Err(E::Sp3(_)) => (Kind::Sp3, [0.0; 3]),
                    Err(E::Sgp4(_)) => (Kind::Sgp4, [0.0; 3]),
                    Err(_) => (Kind::Frame, [0.0; 3]),
                };
                SidereonOrbitSourceStep {
                    epoch: calendar_epoch_to_c(step.epoch),
                    kind: kind as u32,
                    position_ecef_m,
                }
            })
            .collect();
        write_list(OP, &rows, out, len, out_written, out_required)
    })
}

/// Copy the reason why a step has no position as JSON with `kind`, `message` and, for
/// SGP4, `error`; UTF-8 without a terminator. A step with a position is refused.
/// Variable-length output contract.
///
/// Safety: steps is a live handle; out points to len bytes or is NULL when len is 0;
/// out_written and out_required point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_orbit_source_steps_error_payload(
    steps: *const SidereonOrbitSourceSteps,
    index: usize,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_orbit_source_steps_error_payload";
    clear_outputs!([out_written, out_required; out => len], [steps]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        use ReducedOrbitSourceStepError as E;
        c_try!(init_copy_counts(OP, out_written, out_required));
        let steps = c_try!(require_ref(steps, OP, "steps"));
        let error = match steps.steps.get(index).map(|step| &step.outcome) {
            None => return extra_invalid_arg(OP, format!("index {index} out of range")),
            Some(Ok(_)) => return extra_invalid_arg(OP, format!("step {index} has a position")),
            Some(Err(error)) => error,
        };
        let (kind, detail) = match error {
            E::NoInstant => ("no_instant", None),
            E::Sp3(_) => ("sp3", None),
            E::Sgp4(error) => ("sgp4", Some(sgp4_error_value(error))),
            _ => ("frame", None),
        };
        let mut payload = serde_json::json!({"kind": kind, "message": error.to_string()});
        if let Some(detail) = detail {
            payload["error"] = detail;
        }
        write_list(
            OP,
            payload.to_string().as_bytes(),
            out,
            len,
            out_written,
            out_required,
        )
    })
}

/// Release the steps of a source. NULL is allowed.
///
/// Safety: steps is a handle of a sidereon_orbit_source_steps_from_* call or NULL.
#[no_mangle]
pub unsafe extern "C" fn sidereon_orbit_source_steps_free(steps: *mut SidereonOrbitSourceSteps) {
    ffi_boundary("sidereon_orbit_source_steps_free", (), || free_boxed(steps));
}
