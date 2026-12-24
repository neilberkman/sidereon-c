use super::*;
use crate::covariance::map_propagation_error;
use crate::engine_error::engine_error_operation_boundary;
use sidereon_core::astro::propagator::{
    propagate_variational, IntegrationMethod, VariationalEpoch, VariationalEquations,
    VariationalState,
};

/// Numerical integration method selector.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidereonIntegrationMethod {
    /// Fixed-step classical Runge-Kutta 4.
    RungeKutta4 = 0,
    /// Adaptive Dormand-Prince 5(4).
    DormandPrince54 = 1,
    /// Adaptive Dormand-Prince 8(5,3) with automatic initial step selection.
    DormandPrince853 = 2,
    /// Use DP853 for adaptive propagation, RK4 for fixed steps, or the fit default.
    Automatic = 3,
}

pub(crate) fn integration_method_from_c(
    operation: &str,
    code: u32,
) -> Result<IntegrationMethod, SidereonStatus> {
    match code {
        x if x == SidereonIntegrationMethod::Automatic as u32 => Ok(IntegrationMethod::Automatic),
        x if x == SidereonIntegrationMethod::RungeKutta4 as u32 => {
            Ok(IntegrationMethod::RungeKutta4)
        }
        x if x == SidereonIntegrationMethod::DormandPrince54 as u32 => {
            Ok(IntegrationMethod::DormandPrince54)
        }
        x if x == SidereonIntegrationMethod::DormandPrince853 as u32 => {
            Ok(IntegrationMethod::DormandPrince853)
        }
        other => Err(extra_invalid_arg(
            operation,
            format_args!("invalid integration method {other}"),
        )),
    }
}

pub(crate) fn integration_method_to_c(method: IntegrationMethod) -> u32 {
    match method {
        IntegrationMethod::Automatic => SidereonIntegrationMethod::Automatic as u32,
        IntegrationMethod::RungeKutta4 => SidereonIntegrationMethod::RungeKutta4 as u32,
        IntegrationMethod::DormandPrince54 => SidereonIntegrationMethod::DormandPrince54 as u32,
        IntegrationMethod::DormandPrince853 => SidereonIntegrationMethod::DormandPrince853 as u32,
        _ => u32::MAX,
    }
}

/// Numerical integrator and controls for state and variational propagation.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SidereonIntegratorOptions {
    /// Integrator as SidereonPropagationIntegrator.
    pub integrator: u32,
    /// Absolute error tolerance.
    pub abs_tol: f64,
    /// Relative error tolerance.
    /// Only Dormand-Prince 5(4) reads it. With Dormand-Prince 8(5,3), which the
    /// automatic choice runs, another value than the default is refused, and so is
    /// one of initial_step_s. RK4 reads no field but initial_step_s and max_steps.
    pub rel_tol: f64,
    /// Initial step in seconds.
    pub initial_step_s: f64,
    /// Minimum step in seconds.
    pub min_step_s: f64,
    /// Maximum step in seconds.
    pub max_step_s: f64,
    /// Maximum integration steps.
    pub max_steps: u32,
}

impl SidereonIntegratorOptions {
    pub(crate) fn from_core(integrator: u32, options: &IntegratorOptions) -> Self {
        Self {
            integrator,
            abs_tol: options.abs_tol,
            rel_tol: options.rel_tol,
            initial_step_s: options.initial_step,
            min_step_s: options.min_step,
            max_step_s: options.max_step,
            max_steps: options.max_steps,
        }
    }

    pub(crate) fn to_core(self) -> IntegratorOptions {
        IntegratorOptions::default()
            .with_method(propagation_method(self.integrator))
            .with_abs_tol(self.abs_tol)
            .with_rel_tol(self.rel_tol)
            .with_initial_step(self.initial_step_s)
            .with_min_step(self.min_step_s)
            .with_max_step(self.max_step_s)
            .with_max_steps(self.max_steps)
            .with_dense_output(false)
    }
}

/// Default numerical integration options with automatic method selection.
#[no_mangle]
pub extern "C" fn sidereon_integrator_options_default() -> SidereonIntegratorOptions {
    SidereonIntegratorOptions::from_core(
        SidereonPropagationIntegrator::Automatic as u32,
        &IntegratorOptions::default(),
    )
}

/// Numerical integrator and controls including an optional explicit integration
/// method override (such as Dormand–Prince 8(5,3)). Compare fields by value.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SidereonIntegratorOptionsV2 {
    /// SidereonPropagationIntegrator used when has_method is false. For fits,
    /// Automatic selects the estimator default, Dp54 DP54 and Rk4 RK4.
    pub integrator: u32,
    /// Whether `method` overrides the fallback integrator. Both fit estimators
    /// honor an explicit method.
    pub has_method: bool,
    /// Explicit integration method as SidereonIntegrationMethod when has_method is true.
    pub method: u32,
    /// Absolute error tolerance.
    pub abs_tol: f64,
    /// Relative error tolerance.
    /// Only Dormand-Prince 5(4) reads it. With Dormand-Prince 8(5,3), which the
    /// automatic choice runs, another value than the default is refused, and so is
    /// one of initial_step_s. RK4 reads no field but initial_step_s and max_steps.
    pub rel_tol: f64,
    /// Initial step in seconds.
    pub initial_step_s: f64,
    /// Minimum step in seconds.
    pub min_step_s: f64,
    /// Maximum step in seconds.
    pub max_step_s: f64,
    /// Maximum integration steps.
    pub max_steps: u32,
    /// Whether to retain continuous dense output when supported.
    pub dense_output: bool,
}

impl SidereonIntegratorOptionsV2 {
    pub(crate) fn from_core(integrator: u32, options: &IntegratorOptions) -> Self {
        Self {
            integrator,
            has_method: options.method.is_some(),
            method: options.method.map_or(0, integration_method_to_c),
            abs_tol: options.abs_tol,
            rel_tol: options.rel_tol,
            initial_step_s: options.initial_step,
            min_step_s: options.min_step,
            max_step_s: options.max_step,
            max_steps: options.max_steps,
            dense_output: options.dense_output,
        }
    }

    pub(crate) fn to_core(self, operation: &str) -> Result<IntegratorOptions, SidereonStatus> {
        Ok(IntegratorOptions::default()
            .with_abs_tol(self.abs_tol)
            .with_rel_tol(self.rel_tol)
            .with_initial_step(self.initial_step_s)
            .with_min_step(self.min_step_s)
            .with_max_step(self.max_step_s)
            .with_max_steps(self.max_steps)
            .with_dense_output(self.dense_output)
            .with_method(if self.has_method {
                Some(integration_method_from_c(operation, self.method)?)
            } else {
                propagation_method(self.integrator)
            }))
    }
}

/// Default V2 numerical integration options select Automatic through
/// `integrator` and leave the explicit method override unset.
#[no_mangle]
pub extern "C" fn sidereon_integrator_options_v2_default() -> SidereonIntegratorOptionsV2 {
    let options = IntegratorOptions::default().with_method(None);
    SidereonIntegratorOptionsV2::from_core(
        SidereonPropagationIntegrator::Automatic as u32,
        &options,
    )
}

/// Force evaluation epoch and integration time. Compare fields by value.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SidereonVariationalEpoch {
    /// Absolute TDB seconds past J2000 for force evaluation.
    pub tdb_j2000_s: f64,
    /// Elapsed TT seconds from the initial state.
    pub elapsed_tt_s: f64,
}

impl From<SidereonVariationalEpoch> for VariationalEpoch {
    fn from(value: SidereonVariationalEpoch) -> Self {
        Self {
            tdb_j2000_s: value.tdb_j2000_s,
            elapsed_tt_s: value.elapsed_tt_s,
        }
    }
}

impl From<VariationalEpoch> for SidereonVariationalEpoch {
    fn from(value: VariationalEpoch) -> Self {
        Self {
            tdb_j2000_s: value.tdb_j2000_s,
            elapsed_tt_s: value.elapsed_tt_s,
        }
    }
}

/// Compute the elapsed TT seconds for the requested absolute TDB epoch.
#[no_mangle]
pub extern "C" fn sidereon_variational_epoch_from_tdb_seconds(
    initial_tdb_j2000_s: f64,
    tdb_j2000_s: f64,
) -> SidereonVariationalEpoch {
    VariationalEpoch::from_tdb_seconds(initial_tdb_j2000_s, tdb_j2000_s).into()
}

/// Force model, its parameter values, and the ordered sensitivity columns.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonVariationalEquations {
    /// Live force model handle.
    pub force: *const SidereonForceModel,
    /// Replacement parameter values in force parameter order.
    pub parameters: *const f64,
    /// Number of replacement parameters.
    pub parameter_count: usize,
    /// Indices of the parameters whose sensitivities are requested.
    pub sensitivity_parameters: *const usize,
    /// Number of sensitivity columns.
    pub sensitivity_count: usize,
}

/// Owned variational trajectory. Release with sidereon_variational_trajectory_free.
pub struct SidereonVariationalTrajectory {
    states: Vec<VariationalState>,
}

/// State and state-transition matrix at one variational output epoch.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonVariationalState {
    /// Cartesian state.
    pub state: SidereonCartesianState,
    /// State-transition matrix in row-major order.
    pub state_transition: [f64; 36],
    /// Number of columns in the six-row parameter-sensitivity matrix.
    pub sensitivity_columns: usize,
}

/// Integrate the state, state-transition matrix and requested sensitivities.
///
/// Safety: epochs points to epoch_count records. The equations' force handle
/// is live and its arrays have the declared lengths. context is NULL or
/// references live handles. out is disjoint writable handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_propagate_variational(
    initial: SidereonCartesianState,
    epochs: *const SidereonVariationalEpoch,
    epoch_count: usize,
    equations: SidereonVariationalEquations,
    options: SidereonIntegratorOptions,
    context: *const SidereonPropagationContext,
    out: *mut *mut SidereonVariationalTrajectory,
) -> SidereonStatus {
    const OP: &str = "sidereon_propagate_variational";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        c_try!(reject_output_overlaps_handle(
            OP,
            out,
            "out",
            equations.force,
            "force"
        ));
        out.write(ptr::null_mut());
        let force = c_try!(require_ref(equations.force, OP, "force"));
        let parameters = c_try!(require_slice(
            equations.parameters,
            equations.parameter_count,
            OP,
            "parameters"
        ));
        let sensitivity_parameters = c_try!(require_slice(
            equations.sensitivity_parameters,
            equations.sensitivity_count,
            OP,
            "sensitivity_parameters",
        ));
        let equations = VariationalEquations {
            force: force.inner.as_ref(),
            parameters,
            sensitivity_parameters,
        };
        let epochs = c_try!(require_slice(epochs, epoch_count, OP, "epochs"));
        let epochs: Vec<_> = epochs.iter().copied().map(VariationalEpoch::from).collect();
        let integrator = c_try!(propagation_integrator_from_c(OP, options.integrator));
        let context =
            crate::force_models::force_context_from_c(context, PropagationContext::default());
        let states = c_try!(propagate_variational(
            cartesian_state_from_c(&initial),
            &epochs,
            &equations,
            integrator,
            &options.to_core(),
            &context,
        )
        .map_err(|err| map_propagation_error(OP, err)));
        out.write(Box::into_raw(Box::new(SidereonVariationalTrajectory {
            states,
        })));
        SidereonStatus::Ok
    })
}

/// Integrate the state, state-transition matrix, and requested sensitivities
/// using V2 integrator options (supporting explicit `SidereonIntegrationMethod`,
/// including Dormand–Prince 8(5,3)).
///
/// Safety: epochs points to epoch_count records. The equations' force handle
/// is live and its arrays have the declared lengths. context is NULL or
/// references live handles. out is disjoint writable handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_propagate_variational_v2(
    initial: SidereonCartesianState,
    epochs: *const SidereonVariationalEpoch,
    epoch_count: usize,
    equations: SidereonVariationalEquations,
    options: SidereonIntegratorOptionsV2,
    context: *const SidereonPropagationContext,
    out: *mut *mut SidereonVariationalTrajectory,
) -> SidereonStatus {
    const OP: &str = "sidereon_propagate_variational_v2";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        c_try!(reject_output_overlaps_handle(
            OP,
            out,
            "out",
            equations.force,
            "force"
        ));
        out.write(ptr::null_mut());
        let force = c_try!(require_ref(equations.force, OP, "force"));
        let parameters = c_try!(require_slice(
            equations.parameters,
            equations.parameter_count,
            OP,
            "parameters"
        ));
        let sensitivity_parameters = c_try!(require_slice(
            equations.sensitivity_parameters,
            equations.sensitivity_count,
            OP,
            "sensitivity_parameters",
        ));
        let equations = VariationalEquations {
            force: force.inner.as_ref(),
            parameters,
            sensitivity_parameters,
        };
        let epochs = c_try!(require_slice(epochs, epoch_count, OP, "epochs"));
        let epochs: Vec<_> = epochs.iter().copied().map(VariationalEpoch::from).collect();
        let integrator = c_try!(propagation_integrator_from_c(OP, options.integrator));
        let core_options = c_try!(options.to_core(OP));
        let context =
            crate::force_models::force_context_from_c(context, PropagationContext::default());
        let states = c_try!(propagate_variational(
            cartesian_state_from_c(&initial),
            &epochs,
            &equations,
            integrator,
            &core_options,
            &context,
        )
        .map_err(|err| map_propagation_error(OP, err)));
        out.write(Box::into_raw(Box::new(SidereonVariationalTrajectory {
            states,
        })));
        SidereonStatus::Ok
    })
}

/// Release a variational trajectory.
///
/// Safety: trajectory is NULL or a live owned trajectory.
#[no_mangle]
pub unsafe extern "C" fn sidereon_variational_trajectory_free(
    trajectory: *mut SidereonVariationalTrajectory,
) {
    ffi_boundary("sidereon_variational_trajectory_free", (), || {
        free_boxed(trajectory)
    });
}

fn variational_state_at<'a>(
    operation: &str,
    trajectory: &'a SidereonVariationalTrajectory,
    index: usize,
) -> Result<&'a VariationalState, SidereonStatus> {
    trajectory.states.get(index).ok_or_else(|| {
        extra_invalid_arg(operation, format_args!("state index {index} out of range"))
    })
}

/// Copy the state and state-transition matrix at one trajectory index.
///
/// Safety: trajectory is live and out is disjoint writable result storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_variational_trajectory_state(
    trajectory: *const SidereonVariationalTrajectory,
    index: usize,
    out: *mut SidereonVariationalState,
) -> SidereonStatus {
    const OP: &str = "sidereon_variational_trajectory_state";
    clear_outputs!([out], [trajectory]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        c_try!(reject_output_overlaps_handle(
            OP,
            out,
            "out",
            trajectory,
            "trajectory"
        ));
        let trajectory = c_try!(require_ref(trajectory, OP, "trajectory"));
        let value = c_try!(variational_state_at(OP, trajectory, index));
        out.write(SidereonVariationalState {
            state: cartesian_state_to_c(&value.state),
            state_transition: std::array::from_fn(|i| value.state_transition[(i / 6, i % 6)]),
            sensitivity_columns: value.sensitivity.ncols(),
        });
        SidereonStatus::Ok
    })
}

/// Copy the six-row sensitivity matrix in row-major order.
/// NULL and zero capacity query the full number of doubles.
///
/// Safety: trajectory is live. All outputs are writable and disjoint from
/// each other and the handle. out_matrix has capacity doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_variational_trajectory_sensitivity(
    trajectory: *const SidereonVariationalTrajectory,
    index: usize,
    out_matrix: *mut f64,
    capacity: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_variational_trajectory_sensitivity";
    clear_outputs!([out_written, out_required; out_matrix => capacity], [trajectory]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_handle_copy_counts(
            OP,
            out_matrix,
            capacity,
            out_written,
            out_required,
            trajectory,
            "trajectory"
        ));
        let trajectory = c_try!(require_ref(trajectory, OP, "trajectory"));
        let value = c_try!(variational_state_at(OP, trajectory, index));
        let columns = value.sensitivity.ncols();
        let matrix: Vec<_> = (0..value.sensitivity.len())
            .map(|i| value.sensitivity[(i / columns, i % columns)])
            .collect();
        c_try!(copy_prefix_to_c(
            OP,
            "out_matrix",
            &matrix,
            out_matrix,
            capacity,
            out_written,
            out_required
        ));
        SidereonStatus::Ok
    })
}

/// Count the states in a variational trajectory.
///
/// Safety: trajectory is live and out points to disjoint writable count storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_variational_trajectory_count(
    trajectory: *const SidereonVariationalTrajectory,
    out: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_variational_trajectory_count";
    clear_outputs!([out], [trajectory]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        c_try!(reject_output_overlaps_handle(
            OP,
            out,
            "out",
            trajectory,
            "trajectory"
        ));
        let trajectory = c_try!(require_ref(trajectory, OP, "trajectory"));
        out.write(trajectory.states.len());
        SidereonStatus::Ok
    })
}
