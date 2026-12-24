use super::*;
use crate::engine_error::{
    engine_error_operation_boundary, engine_f64, record_engine_error, SidereonEngineErrorFamily,
};
use crate::force_models::{
    additional_forces_from_c, configure_radiation, force_context_from_c,
    reject_output_overlaps_forces,
};
use crate::orbit_fit::{orbit_fit_error_value, orbit_residual_stats_to_c};
use crate::rinex_clock::clock_epoch_from_c;
use serde_json::json;
use sidereon_core::astro::time::ValidityMode;
use sidereon_core::orbit_determination::{
    self as od, OrbitParameterCovariance, OrbitParameterFit, OrbitParameterFitError,
    OrbitParameterFitOptions,
};

/// Borrowed UTF-8 input for an orbit parameter name.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonOrbitParameterName {
    /// UTF-8 bytes.
    pub data: *const u8,
    /// Number of bytes.
    pub len: usize,
}

/// One inertial position observation at a time-scale-tagged epoch.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonInertialPositionSample {
    /// Observation instant, as a split date or exact nanosecond count.
    pub epoch: SidereonClockEpoch,
    /// Observed GCRF position in metres.
    pub position_gcrf_m: [f64; 3],
}

/// Configuration for initial state and force-parameter estimation.
///
/// This V1 struct holds `SidereonIntegratorOptions` and uses the default
/// estimator (`NormalizedQr`). To select an explicit integration method
/// (`SidereonIntegratorOptionsV2`) or configure the estimator
/// (`SidereonOrbitParameterEstimator`), use `SidereonOrbitParameterFitOptionsV2`
/// with the `sidereon_fit_*_orbit_parameters*_v2` and
/// `*_with_formal_covariance*` entry points.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonOrbitParameterFitOptions {
    /// Built-in model as SidereonPropagationForceModel.
    pub force_model: u32,
    /// Additive components for a composite, or SRP and EGM96 inputs for phase presets.
    pub force_components: SidereonForceModelComponents,
    /// Gravity tide system as SidereonGravityTideSystem.
    pub gravity_tide_system: u32,
    /// Optional solar radiation pressure lighting override.
    pub solar_shadow: *const SidereonRadiationShadowOptions,
    /// Optional Earth albedo and infrared pressure component.
    pub earth_radiation_pressure: *const SidereonEarthRadiationPressureOptions,
    /// Optional central gravity override in km³/s². `EarthPhaseA` and `EarthPhaseB`
    /// have their own gravitational parameter; a value given here is refused with
    /// them. In a `Composite` it applies to two-body and zonal gravity; the other
    /// components keep their own values.
    pub mu_km3_s2: *const f64,
    /// Optional drag parameters.
    pub drag: *const SidereonDragParameters,
    /// Optional space-weather table when drag is enabled.
    pub space_weather: *const SidereonSpaceWeatherTable,
    /// Additional force handles in evaluation order.
    pub additional_forces: *const *const SidereonForceModel,
    /// Number of additional force handles.
    pub additional_force_count: usize,
    /// Force parameter names in estimation order.
    pub estimated_parameters: *const SidereonOrbitParameterName,
    /// Number of force parameter names.
    pub estimated_parameter_count: usize,
    /// Integrator and step controls.
    pub integrator_options: SidereonIntegratorOptions,
    /// Optional propagation context.
    pub propagation_context: *const SidereonPropagationContext,
    /// A-priori standard deviation of a position component, m.
    pub observation_sigma_m: f64,
    /// Maximum number of Gauss–Newton steps.
    pub max_iterations: usize,
    /// Maximum component change in normalized driver coordinates for normalized QR,
    /// or full-step length in formal standard deviations for column-scaled fits.
    pub convergence_threshold: f64,
    /// Maximum condition number of the scaled normal equations for column-scaled fits.
    /// A stated value is refused with another estimator.
    pub max_condition_number: f64,
    /// Residual count below which ledger entries are marked low-sample.
    pub min_ledger_samples: usize,
}

/// Default options for estimating the initial state and force parameters.
#[no_mangle]
pub extern "C" fn sidereon_orbit_parameter_fit_options_default() -> SidereonOrbitParameterFitOptions
{
    let value = OrbitParameterFitOptions::default();
    SidereonOrbitParameterFitOptions {
        force_model: force_model_kind_to_c(&value.force_model) as u32,
        force_components: crate::ephemeris::default_force_model_components(),
        gravity_tide_system: SidereonGravityTideSystem::TideFree as u32,
        solar_shadow: ptr::null(),
        earth_radiation_pressure: ptr::null(),
        mu_km3_s2: ptr::null(),
        drag: ptr::null(),
        space_weather: ptr::null(),
        additional_forces: ptr::null(),
        additional_force_count: 0,
        estimated_parameters: ptr::null(),
        estimated_parameter_count: 0,
        integrator_options: SidereonIntegratorOptions::from_core(
            SidereonPropagationIntegrator::Automatic as u32,
            &value.integrator_options,
        ),
        propagation_context: ptr::null(),
        observation_sigma_m: value.observation_sigma_m,
        max_iterations: value.max_iterations,
        convergence_threshold: value.convergence_threshold,
        max_condition_number: value.max_condition_number,
        min_ledger_samples: value.min_ledger_samples,
    }
}

unsafe fn options_from_c(
    operation: &str,
    input: &SidereonOrbitParameterFitOptions,
    mode: ValidityMode,
) -> Result<OrbitParameterFitOptions, SidereonStatus> {
    options_v2_from_c(operation, &(*input).into(), mode)
}

unsafe fn options_v2_from_c(
    operation: &str,
    input: &SidereonOrbitParameterFitOptionsV2,
    mode: ValidityMode,
) -> Result<OrbitParameterFitOptions, SidereonStatus> {
    let mut config = crate::ephemeris::default_state_propagation_config();
    config.force_model = input.force_model;
    config.force_components = input.force_components;
    if let Some(mu) = input.mu_km3_s2.as_ref() {
        config.mu_km3_s2_enabled = true;
        config.mu_km3_s2 = *mu;
    }
    let mut options = OrbitParameterFitOptions::default();
    let tide_system = gravity_tide_system_from_c(operation, input.gravity_tide_system)?;
    options.force_model = propagation_force_model_kind_from_c(operation, &config, tide_system)?;
    configure_radiation(
        operation,
        &mut options.force_model,
        input.solar_shadow,
        input.earth_radiation_pressure,
    )?;
    options.drag = input
        .drag
        .as_ref()
        .map(|drag| drag_parameters_from_c(operation, *drag))
        .transpose()?;
    options.space_weather = input
        .space_weather
        .as_ref()
        .map(SidereonSpaceWeatherTable::to_space_weather_source);
    options.additional_forces = additional_forces_from_c(
        operation,
        input.additional_forces,
        input.additional_force_count,
    )?;
    options.estimated_parameters = require_slice(
        input.estimated_parameters,
        input.estimated_parameter_count,
        operation,
        "estimated_parameters",
    )?
    .iter()
    .map(|name| text_bytes_from_c(operation, name.data, name.len).map(str::to_owned))
    .collect::<Result<_, _>>()?;
    options.integrator =
        propagation_integrator_from_c(operation, input.integrator_options.integrator)?;
    options.integrator_options = input.integrator_options.to_core(operation)?;
    options.estimator = estimator_from_c(operation, &input.estimator)?;
    options.propagation_context = force_context_from_c(
        input.propagation_context,
        propagation_context_from_c(&config, mode),
    );
    options.observation_sigma_m = input.observation_sigma_m;
    options.max_iterations = input.max_iterations;
    options.convergence_threshold = input.convergence_threshold;
    if options.estimator != od::OrbitParameterEstimator::ColumnScaled {
        reject_unused(
            operation,
            "the column-scaled estimator",
            &[(
                "max_condition_number",
                is_stated(input.max_condition_number, options.max_condition_number),
            )],
        )?;
    }
    options.max_condition_number = input.max_condition_number;
    options.min_ledger_samples = input.min_ledger_samples;
    Ok(options)
}

fn parameter_fit_error_value(err: &OrbitParameterFitError) -> serde_json::Value {
    use OrbitParameterFitError as E;
    let weakest = |terms: &[(String, f64)]| {
        terms
            .iter()
            .map(|(name, value)| json!([name, engine_f64(*value)]))
            .collect::<Vec<_>>()
    };
    let (kind, fields) = match err {
        E::Fit(cause) => ("fit", json!({"cause":orbit_fit_error_value(cause)})),
        E::InvalidParameter { name, reason } => {
            ("invalid_parameter", json!({"name":name,"reason":reason}))
        }
        E::UnobservableParameter { satellite, name } => (
            "unobservable_parameter",
            json!({"satellite":satellite.to_string(),"name":name}),
        ),
        E::SingularNormalEquations {
            satellite,
            condition_number,
            weakest: terms,
        } => (
            "singular_normal_equations",
            json!({
                "satellite":satellite.to_string(), "condition_number":engine_f64(*condition_number), "weakest":weakest(terms),
            }),
        ),
        E::IllConditionedNormalEquations {
            satellite,
            condition_number,
            limit,
            weakest: terms,
        } => (
            "ill_conditioned_normal_equations",
            json!({
                "satellite":satellite.to_string(), "condition_number":engine_f64(*condition_number),
                "limit":engine_f64(*limit), "weakest":weakest(terms),
            }),
        ),
        E::NumericalFailure {
            satellite,
            quantity,
        } => (
            "numerical_failure",
            json!({"satellite":satellite.to_string(),"quantity":quantity}),
        ),
        E::DidNotConverge {
            satellite,
            iterations,
            last_step_sigmas,
        } => (
            "did_not_converge",
            json!({
                "satellite":satellite.to_string(), "iterations":iterations, "last_step_sigmas":engine_f64(*last_step_sigmas),
            }),
        ),
    };
    json!({"kind":kind, "fields":fields})
}

fn map_parameter_fit_error(operation: &str, err: OrbitParameterFitError) -> SidereonStatus {
    use OrbitParameterFitError as E;
    let status = match &err {
        E::Fit(cause) => crate::orbit_fit::orbit_fit_status(cause),
        E::InvalidParameter { .. } => SidereonStatus::InvalidArgument,
        _ => SidereonStatus::Solve,
    };
    record_engine_error(
        SidereonEngineErrorFamily::OrbitParameterFit,
        operation,
        parameter_fit_error_value(&err),
    );
    set_last_error(crate::covariance::refused_option_text(format!(
        "{operation}: {err}"
    )));
    status
}

/// Owned orbit parameter fit. Release with sidereon_orbit_parameter_fit_free.
pub struct SidereonOrbitParameterFit {
    inner: OrbitParameterFit,
    degraded: SidereonUt1Degradation,
}

unsafe fn write_fit(
    operation: &str,
    out: *mut *mut SidereonOrbitParameterFit,
    options: *const SidereonOrbitParameterFitOptions,
    guard: impl FnOnce() -> Result<(), SidereonStatus>,
    fit: impl FnOnce() -> Result<(OrbitParameterFit, SidereonUt1Degradation), SidereonStatus>,
) -> SidereonStatus {
    engine_error_operation_boundary(operation, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, operation, "out"));
        c_try!(guard());
        c_try!(reject_output_overlaps_handle(
            operation, out, "out", options, "options"
        ));
        if let Some(options) = options.as_ref() {
            c_try!(reject_output_overlaps_handle(
                operation,
                out,
                "out",
                options.space_weather,
                "space_weather"
            ));
            c_try!(reject_output_overlaps_handle(
                operation,
                out,
                "out",
                options.propagation_context,
                "propagation_context"
            ));
            if let Some(context) = options.propagation_context.as_ref() {
                c_try!(reject_output_overlaps_handle(
                    operation,
                    out,
                    "out",
                    context.de_ephemeris,
                    "de_ephemeris"
                ));
                c_try!(reject_output_overlaps_handle(
                    operation,
                    out,
                    "out",
                    context.earth_orientation,
                    "earth_orientation"
                ));
            }
            c_try!(reject_output_overlaps_forces(
                operation,
                out,
                "out",
                options.additional_forces,
                options.additional_force_count
            ));
        }
        out.write(ptr::null_mut());
        let (inner, degraded) = c_try!(fit());
        out.write(Box::into_raw(Box::new(SidereonOrbitParameterFit {
            inner,
            degraded,
        })));
        SidereonStatus::Ok
    })
}

fn validity_mode(permissive: bool) -> ValidityMode {
    if permissive {
        ValidityMode::Permissive
    } else {
        ValidityMode::Strict
    }
}

/// Fit the initial state and force parameters to inertial position observations.
///
/// Safety: all input pointers are readable for their declared lengths and
/// contain live handles. satellite is NUL-terminated. initial_state can be NULL.
/// samples has count entries.
/// out is disjoint writable handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_fit_inertial_orbit_parameters(
    samples: *const SidereonInertialPositionSample,
    count: usize,
    satellite: *const c_char,
    initial_state: *const SidereonCartesianState,
    options: *const SidereonOrbitParameterFitOptions,
    out: *mut *mut SidereonOrbitParameterFit,
) -> SidereonStatus {
    const OP: &str = "sidereon_fit_inertial_orbit_parameters";
    write_fit(
        OP,
        out,
        options,
        || Ok(()),
        || {
            let satellite = parse_satellite_token(OP, satellite)?;
            let initial_state = initial_state.as_ref().map(cartesian_state_from_c);
            let options = options_from_c(
                OP,
                require_ref(options, OP, "options")?,
                ValidityMode::Strict,
            )?;

            let rows = require_slice(samples, count, OP, "samples")?;
            let samples = rows
                .iter()
                .map(|row| {
                    Ok(od::InertialPositionSample {
                        epoch: clock_epoch_from_c(OP, "epoch", &row.epoch)?,
                        position_gcrf_m: row.position_gcrf_m,
                    })
                })
                .collect::<Result<Vec<_>, SidereonStatus>>()?;
            let fit =
                od::fit_inertial_orbit_parameters(&samples, satellite, initial_state, &options)
                    .map_err(|err| map_parameter_fit_error(OP, err))?;
            Ok((fit, SidereonUt1Degradation::None))
        },
    )
}

/// Fit the initial state and force parameters to inertial position observations.
///
/// Safety: all input pointers are readable for their declared lengths and
/// contain live handles. satellite is NUL-terminated. initial_state can be NULL.
/// samples has count entries.
/// out is disjoint writable handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_fit_inertial_orbit_parameters_with_validity(
    samples: *const SidereonInertialPositionSample,
    count: usize,
    satellite: *const c_char,
    initial_state: *const SidereonCartesianState,
    options: *const SidereonOrbitParameterFitOptions,
    permissive: bool,
    out: *mut *mut SidereonOrbitParameterFit,
) -> SidereonStatus {
    const OP: &str = "sidereon_fit_inertial_orbit_parameters_with_validity";
    write_fit(
        OP,
        out,
        options,
        || Ok(()),
        || {
            let satellite = parse_satellite_token(OP, satellite)?;
            let initial_state = initial_state.as_ref().map(cartesian_state_from_c);
            let mode = validity_mode(permissive);
            let options = options_from_c(OP, require_ref(options, OP, "options")?, mode)?;
            let rows = require_slice(samples, count, OP, "samples")?;
            let samples = rows
                .iter()
                .map(|row| {
                    Ok(od::InertialPositionSample {
                        epoch: clock_epoch_from_c(OP, "epoch", &row.epoch)?,
                        position_gcrf_m: row.position_gcrf_m,
                    })
                })
                .collect::<Result<Vec<_>, SidereonStatus>>()?;
            let fit = od::fit_inertial_orbit_parameters_with_validity(
                &samples,
                satellite,
                initial_state,
                &options,
                mode,
            )
            .map_err(|err| map_parameter_fit_error(OP, err))?;
            Ok((fit.value, SidereonUt1Degradation::from_core(fit.degraded)))
        },
    )
}

/// Fit the initial state and force parameters to SP3 positions rotated into GCRF.
///
/// Safety: all input pointers are readable for their declared lengths and
/// contain live handles. satellite is NUL-terminated. initial_state can be NULL.
/// provider can be NULL to use embedded Earth orientation.
/// out is disjoint writable handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_fit_sp3_ecef_orbit_parameters(
    product: *const SidereonSp3,
    provider: *const SidereonIers2010EarthOrientationProvider,
    satellite: *const c_char,
    initial_state: *const SidereonCartesianState,
    options: *const SidereonOrbitParameterFitOptions,
    out: *mut *mut SidereonOrbitParameterFit,
) -> SidereonStatus {
    const OP: &str = "sidereon_fit_sp3_ecef_orbit_parameters";
    write_fit(
        OP,
        out,
        options,
        || {
            reject_output_overlaps_handle(OP, out, "out", product, "product")?;
            reject_output_overlaps_handle(OP, out, "out", provider, "provider")
        },
        || {
            let satellite = parse_satellite_token(OP, satellite)?;
            let initial_state = initial_state.as_ref().map(cartesian_state_from_c);
            let mode = ValidityMode::Strict;
            let options = options_from_c(OP, require_ref(options, OP, "options")?, mode)?;
            let product = require_ref(product, OP, "product")?;
            let embedded = TdbEarthOrientationProvider::new().with_validity(mode);
            let orientation: &dyn sidereon_core::astro::frames::EarthOrientationProvider = provider
                .as_ref()
                .map_or(&embedded as _, |provider| provider.inner.as_ref());
            let fit = od::fit_sp3_ecef_orbit_parameters(
                &product.inner,
                satellite,
                orientation,
                initial_state,
                &options,
            )
            .map_err(|err| map_parameter_fit_error(OP, err))?;
            Ok((fit, SidereonUt1Degradation::None))
        },
    )
}

/// Fit the initial state and force parameters to SP3 positions rotated into GCRF.
///
/// Safety: all input pointers are readable for their declared lengths and
/// contain live handles. satellite is NUL-terminated. initial_state can be NULL.
/// provider can be NULL to use embedded Earth orientation.
/// out is disjoint writable handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_fit_sp3_ecef_orbit_parameters_with_validity(
    product: *const SidereonSp3,
    provider: *const SidereonIers2010EarthOrientationProvider,
    satellite: *const c_char,
    initial_state: *const SidereonCartesianState,
    options: *const SidereonOrbitParameterFitOptions,
    permissive: bool,
    out: *mut *mut SidereonOrbitParameterFit,
) -> SidereonStatus {
    const OP: &str = "sidereon_fit_sp3_ecef_orbit_parameters_with_validity";
    write_fit(
        OP,
        out,
        options,
        || {
            reject_output_overlaps_handle(OP, out, "out", product, "product")?;
            reject_output_overlaps_handle(OP, out, "out", provider, "provider")
        },
        || {
            let satellite = parse_satellite_token(OP, satellite)?;
            let initial_state = initial_state.as_ref().map(cartesian_state_from_c);
            let mode = validity_mode(permissive);
            let options = options_from_c(OP, require_ref(options, OP, "options")?, mode)?;
            let product = require_ref(product, OP, "product")?;
            let embedded = TdbEarthOrientationProvider::new().with_validity(mode);
            let orientation: &dyn sidereon_core::astro::frames::EarthOrientationProvider = provider
                .as_ref()
                .map_or(&embedded as _, |provider| provider.inner.as_ref());
            let fit = od::fit_sp3_ecef_orbit_parameters_with_validity(
                &product.inner,
                satellite,
                orientation,
                initial_state,
                &options,
                mode,
            )
            .map_err(|err| map_parameter_fit_error(OP, err))?;
            Ok((fit.value, SidereonUt1Degradation::from_core(fit.degraded)))
        },
    )
}

/// Release a force-parameter fit result.
///
/// Safety: fit is NULL or a live owned result.
#[no_mangle]
pub unsafe extern "C" fn sidereon_orbit_parameter_fit_free(fit: *mut SidereonOrbitParameterFit) {
    ffi_boundary("sidereon_orbit_parameter_fit_free", (), || free_boxed(fit));
}

/// Summary of a force-parameter fit.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonOrbitParameterFitSummary {
    /// Fitted satellite.
    pub satellite: SidereonSatelliteToken,
    /// Estimated initial state at the first observation.
    pub initial_state: SidereonCartesianState,
    /// Number of estimated force parameters.
    pub force_parameter_count: usize,
    /// Number of initial-state and force parameters.
    pub parameter_count: usize,
    /// Post-fit residual statistics.
    pub residual_stats: SidereonOrbitResidualStats,
    /// Initial guess three-dimensional RMS residual, m.
    pub seed_rms_3d_m: f64,
    /// Number of Gauss–Newton steps. See sidereon_formal_orbit_parameter_fit_evaluations
    /// for the normalized-QR evaluation count.
    pub iterations: usize,
    /// Condition number of the normal equations after scaling to unit diagonal.
    pub condition_number: f64,
    /// First UT1 degradation, if any.
    pub ut1_degraded: SidereonUt1Degradation,
}

/// Read an orbit parameter fit summary.
///
/// Safety: fit is live and out is disjoint writable result storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_orbit_parameter_fit_summary(
    fit: *const SidereonOrbitParameterFit,
    out: *mut SidereonOrbitParameterFitSummary,
) -> SidereonStatus {
    const OP: &str = "sidereon_orbit_parameter_fit_summary";
    clear_outputs!([out], [fit]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        c_try!(reject_output_overlaps_handle(OP, out, "out", fit, "fit"));
        let fit = c_try!(require_ref(fit, OP, "fit"));
        let result = &fit.inner;
        out.write(SidereonOrbitParameterFitSummary {
            satellite: satellite_token_from_text(&result.satellite.to_string()),
            initial_state: cartesian_state_to_c(&result.initial_state),
            force_parameter_count: result.force_parameters.len(),
            parameter_count: result.parameter_names.len(),
            residual_stats: orbit_residual_stats_to_c(result.residual_stats),
            seed_rms_3d_m: result.seed_rms_3d_m,
            iterations: result.iterations,
            condition_number: result.condition_number,
            ut1_degraded: fit.degraded,
        });
        SidereonStatus::Ok
    })
}

/// One post-fit RTN residual. Compare fields by value.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SidereonOrbitRtnResidual {
    /// Observation epoch in TDB and elapsed TT since the estimated initial state.
    pub variational_epoch: SidereonVariationalEpoch,
    /// Radial residual in metres.
    pub radial_m: f64,
    /// Along-track residual in metres.
    pub along_m: f64,
    /// Cross-track residual in metres.
    pub cross_m: f64,
}

/// Copy the full residual list in observation order.
/// NULL and zero capacity query the required count.
///
/// Safety: fit is live. All outputs are writable and disjoint from each other
/// and the handle. out has capacity records.
#[no_mangle]
pub unsafe extern "C" fn sidereon_orbit_parameter_fit_residuals(
    fit: *const SidereonOrbitParameterFit,
    out: *mut SidereonOrbitRtnResidual,
    capacity: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_orbit_parameter_fit_residuals";
    clear_outputs!([out_written, out_required; out => capacity], [fit]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_handle_copy_counts(
            OP,
            out,
            capacity,
            out_written,
            out_required,
            fit,
            "fit"
        ));
        let fit = c_try!(require_ref(fit, OP, "fit"));
        let rows: Vec<_> = fit
            .inner
            .residuals
            .iter()
            .map(|row| SidereonOrbitRtnResidual {
                variational_epoch: row.variational_epoch().into(),
                radial_m: row.radial_m,
                along_m: row.along_m,
                cross_m: row.cross_m,
            })
            .collect();
        c_try!(copy_prefix_to_c(
            OP,
            "out",
            &rows,
            out,
            capacity,
            out_written,
            out_required
        ));
        SidereonStatus::Ok
    })
}

/// Metadata for the scaled covariance and correlation matrices.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SidereonOrbitParameterCovariance {
    /// Whether estimated covariance and correlation matrices are available.
    pub estimated: bool,
    /// Number of rows and columns in each matrix, when estimated.
    pub dimension: usize,
    /// A-posteriori variance factor, when estimated.
    pub variance_factor: f64,
    /// Residual degrees of freedom.
    pub degrees_of_freedom: usize,
}

/// Read orbit parameter covariance metadata.
///
/// Safety: fit is live and out is disjoint writable result storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_orbit_parameter_fit_covariance(
    fit: *const SidereonOrbitParameterFit,
    out: *mut SidereonOrbitParameterCovariance,
) -> SidereonStatus {
    const OP: &str = "sidereon_orbit_parameter_fit_covariance";
    clear_outputs!([out], [fit]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        c_try!(reject_output_overlaps_handle(OP, out, "out", fit, "fit"));
        let fit = c_try!(require_ref(fit, OP, "fit"));
        out.write(match &fit.inner.covariance {
            OrbitParameterCovariance::Estimated {
                matrix,
                variance_factor,
                degrees_of_freedom,
                ..
            } => SidereonOrbitParameterCovariance {
                estimated: true,
                dimension: matrix.nrows(),
                variance_factor: *variance_factor,
                degrees_of_freedom: *degrees_of_freedom,
            },
            OrbitParameterCovariance::Unbounded => SidereonOrbitParameterCovariance::default(),
        });
        SidereonStatus::Ok
    })
}

/// Copy the scaled covariance or correlation matrix in row-major order.
/// Unbounded covariance has zero entries. NULL and zero capacity query the full length.
///
/// Safety: fit is live. Outputs are writable and disjoint from each other
/// and the handle. out has capacity doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_orbit_parameter_fit_covariance_matrix(
    fit: *const SidereonOrbitParameterFit,
    correlation: bool,
    out: *mut f64,
    capacity: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_orbit_parameter_fit_covariance_matrix";
    clear_outputs!([out_written, out_required; out => capacity], [fit]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_handle_copy_counts(
            OP,
            out,
            capacity,
            out_written,
            out_required,
            fit,
            "fit"
        ));
        let fit = c_try!(require_ref(fit, OP, "fit"));
        let values = match &fit.inner.covariance {
            OrbitParameterCovariance::Estimated {
                matrix,
                correlation: correlations,
                ..
            } => {
                let matrix = if correlation { correlations } else { matrix };
                let columns = matrix.ncols();
                (0..matrix.len())
                    .map(|i| matrix[(i / columns, i % columns)])
                    .collect()
            }
            OrbitParameterCovariance::Unbounded => Vec::new(),
        };
        c_try!(copy_prefix_to_c(
            OP,
            "out",
            &values,
            out,
            capacity,
            out_written,
            out_required
        ));
        SidereonStatus::Ok
    })
}

/// Estimated force parameter with its formal uncertainty. For value equality
/// of the estimate, compare the name, initial value, and estimated value.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SidereonEstimatedForceParameter {
    /// Whether an estimate is present.
    pub present: bool,
    /// Configured value before fitting.
    pub initial_value: f64,
    /// Estimated value.
    pub value: f64,
    /// Formal standard deviation, when covariance is available.
    pub sigma: SidereonOptionalOrbitScalar,
}

fn estimated_force_parameter_to_c(
    fit: &OrbitParameterFit,
    value: &od::EstimatedForceParameter,
) -> SidereonEstimatedForceParameter {
    SidereonEstimatedForceParameter {
        present: true,
        initial_value: value.initial_value,
        value: value.value,
        sigma: fit.sigma(&value.name).into(),
    }
}

/// Read an estimated force parameter by name.
///
/// Safety: fit is live, name's bytes are readable and out is disjoint writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_orbit_parameter_fit_force_parameter(
    fit: *const SidereonOrbitParameterFit,
    name: SidereonOrbitParameterName,
    out: *mut SidereonEstimatedForceParameter,
) -> SidereonStatus {
    const OP: &str = "sidereon_orbit_parameter_fit_force_parameter";
    clear_outputs!([out], [fit]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        c_try!(reject_output_overlaps_handle(OP, out, "out", fit, "fit"));
        let fit = c_try!(require_ref(fit, OP, "fit"));
        let name = c_try!(text_bytes_from_c(OP, name.data, name.len));
        let estimate = fit
            .inner
            .force_parameter(name)
            .map(|value| estimated_force_parameter_to_c(&fit.inner, value));
        out.write(estimate.unwrap_or_default());
        SidereonStatus::Ok
    })
}

/// Read an estimated force parameter by row index in the fit's force parameter
/// list. The UTF-8 name has no terminator. NULL and zero capacity query the
/// full byte count. The row count is available in the fit summary.
///
/// Safety: fit is live. Outputs are writable and disjoint from each other
/// and the handle. out_name has capacity bytes.
#[no_mangle]
pub unsafe extern "C" fn sidereon_orbit_parameter_fit_force_parameter_at(
    fit: *const SidereonOrbitParameterFit,
    index: usize,
    out_name: *mut u8,
    capacity: usize,
    out_written: *mut usize,
    out_required: *mut usize,
    out_parameter: *mut SidereonEstimatedForceParameter,
) -> SidereonStatus {
    const OP: &str = "sidereon_orbit_parameter_fit_force_parameter_at";
    clear_outputs!([out_written, out_required, out_parameter; out_name => capacity], [fit]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out_parameter = c_try!(require_out(out_parameter, OP, "out_parameter"));
        c_try!(reject_output_overlaps_handle(
            OP,
            out_parameter,
            "out_parameter",
            fit,
            "fit"
        ));
        let result = &c_try!(require_ref(fit, OP, "fit")).inner;
        let row = result.force_parameters.get(index);
        let name_bytes = row.map_or(&[][..], |row| row.name.as_bytes());
        let name_count = if capacity >= name_bytes.len() {
            name_bytes.len()
        } else {
            0
        };
        c_try!(reject_outputs_overlapping_handle(
            OP,
            &[
                (out_name.cast(), 1, name_count, "out_name"),
                (out_written.cast(), size_of::<usize>(), 1, "out_written"),
                (out_required.cast(), size_of::<usize>(), 1, "out_required"),
            ],
            out_parameter,
            "out_parameter",
        ));
        c_try!(init_handle_copy_counts(
            OP,
            out_name,
            name_count,
            out_written,
            out_required,
            fit,
            "fit"
        ));
        let Some(row) = row else {
            return extra_invalid_arg(
                OP,
                format_args!("force parameter index {index} out of range"),
            );
        };
        c_try!(copy_prefix_to_c(
            OP,
            "out_name",
            name_bytes,
            out_name,
            capacity,
            out_written,
            out_required
        ));
        out_parameter.write(estimated_force_parameter_to_c(result, row));
        SidereonStatus::Ok
    })
}

/// Compare two force-parameter fits by value.
///
/// Safety: both fits are live and out is disjoint writable result storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_orbit_parameter_fit_equal(
    left: *const SidereonOrbitParameterFit,
    right: *const SidereonOrbitParameterFit,
    out: *mut bool,
) -> SidereonStatus {
    const OP: &str = "sidereon_orbit_parameter_fit_equal";
    clear_outputs!([out], [left, right]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        c_try!(reject_output_overlaps_handle(OP, out, "out", left, "left"));
        c_try!(reject_output_overlaps_handle(
            OP, out, "out", right, "right"
        ));
        let left = c_try!(require_ref(left, OP, "left"));
        let right = c_try!(require_ref(right, OP, "right"));
        out.write(left.inner == right.inner);
        SidereonStatus::Ok
    })
}

/// Copy a parameter name in covariance order. The UTF-8 name has no terminator.
/// NULL and zero capacity query the full byte count.
///
/// Safety: fit is live. All outputs are writable and disjoint from each other
/// and the handle. out_name has capacity bytes.
#[no_mangle]
pub unsafe extern "C" fn sidereon_orbit_parameter_fit_parameter_name(
    fit: *const SidereonOrbitParameterFit,
    index: usize,
    out_name: *mut u8,
    capacity: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_orbit_parameter_fit_parameter_name";
    clear_outputs!([out_written, out_required; out_name => capacity], [fit]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_handle_copy_counts(
            OP,
            out_name,
            capacity,
            out_written,
            out_required,
            fit,
            "fit"
        ));
        let fit = c_try!(require_ref(fit, OP, "fit"));
        let Some(name) = fit.inner.parameter_names.get(index) else {
            return extra_invalid_arg(OP, format_args!("parameter index {index} out of range"));
        };
        c_try!(copy_prefix_to_c(
            OP,
            "out_name",
            name.as_bytes(),
            out_name,
            capacity,
            out_written,
            out_required
        ));
        SidereonStatus::Ok
    })
}

/// Number of names for the initial-state parameters.
#[no_mangle]
pub extern "C" fn sidereon_state_parameter_name_count() -> usize {
    od::STATE_PARAMETER_NAMES.len()
}

/// Copy an initial-state parameter name in covariance order. The UTF-8 name
/// has no terminator. NULL and zero capacity query the full byte count.
///
/// Safety: all outputs are writable and disjoint. out_name has capacity bytes.
#[no_mangle]
pub unsafe extern "C" fn sidereon_state_parameter_name(
    index: usize,
    out_name: *mut u8,
    capacity: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_state_parameter_name";
    clear_outputs!([out_written, out_required; out_name => capacity], []);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let Some(name) = od::STATE_PARAMETER_NAMES.get(index) else {
            return extra_invalid_arg(
                OP,
                format_args!("state parameter index {index} out of range"),
            );
        };
        c_try!(copy_prefix_to_c(
            OP,
            "out_name",
            name.as_bytes(),
            out_name,
            capacity,
            out_written,
            out_required
        ));
        SidereonStatus::Ok
    })
}

/// Read the standard deviation of a parameter from the scaled covariance.
///
/// Safety: fit is live, name bytes are readable and out is disjoint writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_orbit_parameter_fit_sigma(
    fit: *const SidereonOrbitParameterFit,
    name: SidereonOrbitParameterName,
    out: *mut SidereonOptionalOrbitScalar,
) -> SidereonStatus {
    const OP: &str = "sidereon_orbit_parameter_fit_sigma";
    clear_outputs!([out], [fit]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        c_try!(reject_output_overlaps_handle(OP, out, "out", fit, "fit"));
        let fit = c_try!(require_ref(fit, OP, "fit"));
        let name = c_try!(text_bytes_from_c(OP, name.data, name.len));
        out.write(fit.inner.sigma(name).into());
        SidereonStatus::Ok
    })
}

/// Read the correlation between two named parameters.
///
/// Safety: fit is live, name bytes are readable and out is disjoint writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_orbit_parameter_fit_correlation(
    fit: *const SidereonOrbitParameterFit,
    first: SidereonOrbitParameterName,
    second: SidereonOrbitParameterName,
    out: *mut SidereonOptionalOrbitScalar,
) -> SidereonStatus {
    const OP: &str = "sidereon_orbit_parameter_fit_correlation";
    clear_outputs!([out], [fit]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        c_try!(reject_output_overlaps_handle(OP, out, "out", fit, "fit"));
        let fit = c_try!(require_ref(fit, OP, "fit"));
        let first = c_try!(text_bytes_from_c(OP, first.data, first.len));
        let second = c_try!(text_bytes_from_c(OP, second.data, second.len));
        out.write(fit.inner.correlation(first, second).into());
        SidereonStatus::Ok
    })
}

/// One per-parameter driver scale override for normalized-QR orbit parameter estimation.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonForceParameterScale {
    /// Parameter name in UTF-8 bytes.
    pub name: SidereonOrbitParameterName,
    /// Positive driver scale in the parameter's units.
    pub scale: f64,
}

/// Driver scales and factorization thresholds for normalized Gauss–Newton
/// orbit parameter estimation.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonNormalizedQrOptions {
    /// Position driver scale in metres.
    pub position_scale_m: f64,
    /// Whether `position_tolerance_m` overrides the tolerance derived from `integrator_options.abs_tol`.
    pub has_position_tolerance_m: bool,
    /// Cartesian position tolerance in metres for DP853 step control when present.
    pub position_tolerance_m: f64,
    /// Absolute threshold on the QR diagonal of the normalized design matrix.
    pub qr_threshold: f64,
    /// Absolute threshold on the QR diagonal of the formal normal matrix.
    pub covariance_threshold: f64,
    /// Maximum number of evaluations of measurements and their Jacobian.
    pub max_evaluations: usize,
    /// Per-parameter scale overrides by name.
    pub force_parameter_scales: *const SidereonForceParameterScale,
    /// Number of per-parameter scale overrides.
    pub force_parameter_scale_count: usize,
}

/// Default normalized-QR options for orbit parameter estimation.
#[no_mangle]
pub extern "C" fn sidereon_normalized_qr_options_default() -> SidereonNormalizedQrOptions {
    let value = od::NormalizedQrOptions::default();
    SidereonNormalizedQrOptions {
        position_scale_m: value.position_scale_m,
        has_position_tolerance_m: value.position_tolerance_m.is_some(),
        position_tolerance_m: value.position_tolerance_m.unwrap_or(0.0),
        qr_threshold: value.qr_threshold,
        covariance_threshold: value.covariance_threshold,
        max_evaluations: value.max_evaluations,
        force_parameter_scales: ptr::null(),
        force_parameter_scale_count: 0,
    }
}

unsafe fn normalized_qr_options_from_c(
    operation: &str,
    input: &SidereonNormalizedQrOptions,
) -> Result<od::NormalizedQrOptions, SidereonStatus> {
    let mut options = od::NormalizedQrOptions::default();
    options.position_scale_m = input.position_scale_m;
    options.position_tolerance_m = input
        .has_position_tolerance_m
        .then_some(input.position_tolerance_m);
    options.qr_threshold = input.qr_threshold;
    options.covariance_threshold = input.covariance_threshold;
    options.max_evaluations = input.max_evaluations;
    let scales = require_slice(
        input.force_parameter_scales,
        input.force_parameter_scale_count,
        operation,
        "force_parameter_scales",
    )?;
    for entry in scales {
        let name = text_bytes_from_c(operation, entry.name.data, entry.name.len)?.to_owned();
        match options.force_parameter_scales.entry(name) {
            std::collections::btree_map::Entry::Vacant(slot) => {
                slot.insert(entry.scale);
            }
            std::collections::btree_map::Entry::Occupied(slot) => {
                return Err(extra_invalid_arg(
                    operation,
                    format_args!("duplicate force parameter scale name: {:?}", slot.key()),
                ));
            }
        }
    }
    Ok(options)
}

/// Compare two normalized-QR option structs by value (including scale maps).
///
/// Safety: input pointers and scale arrays are readable; out points to writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_normalized_qr_options_equal(
    left: *const SidereonNormalizedQrOptions,
    right: *const SidereonNormalizedQrOptions,
    out: *mut bool,
) -> SidereonStatus {
    const OP: &str = "sidereon_normalized_qr_options_equal";
    clear_outputs!([out], [left, right]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        let left = c_try!(normalized_qr_options_from_c(
            OP,
            c_try!(require_ref(left, OP, "left"))
        ));
        let right = c_try!(normalized_qr_options_from_c(
            OP,
            c_try!(require_ref(right, OP, "right"))
        ));
        *out = left == right;
        SidereonStatus::Ok
    })
}

/// Estimator algorithm selector for a force-parameter orbit fit.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidereonOrbitParameterEstimatorKind {
    /// Column-scaled least squares with line search.
    ColumnScaled = 0,
    /// Direct Gauss–Newton with normalized drivers and QR factorization.
    NormalizedQr = 1,
}

/// Estimator selection and configuration for a force-parameter orbit fit.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonOrbitParameterEstimator {
    /// Estimator variant as SidereonOrbitParameterEstimatorKind.
    pub kind: u32,
    /// Normalized-QR options, read only when kind is NormalizedQr.
    pub normalized_qr: SidereonNormalizedQrOptions,
}

/// Default orbit parameter estimator (`NormalizedQr` with default options).
#[no_mangle]
pub extern "C" fn sidereon_orbit_parameter_estimator_default() -> SidereonOrbitParameterEstimator {
    match od::OrbitParameterEstimator::default() {
        od::OrbitParameterEstimator::ColumnScaled => {
            sidereon_orbit_parameter_estimator_column_scaled()
        }
        od::OrbitParameterEstimator::NormalizedQr(_) | _ => SidereonOrbitParameterEstimator {
            kind: SidereonOrbitParameterEstimatorKind::NormalizedQr as u32,
            normalized_qr: sidereon_normalized_qr_options_default(),
        },
    }
}

/// Column-scaled least-squares orbit parameter estimator.
#[no_mangle]
pub extern "C" fn sidereon_orbit_parameter_estimator_column_scaled(
) -> SidereonOrbitParameterEstimator {
    SidereonOrbitParameterEstimator {
        kind: SidereonOrbitParameterEstimatorKind::ColumnScaled as u32,
        normalized_qr: sidereon_normalized_qr_options_default(),
    }
}

/// Normalized-QR Gauss–Newton orbit parameter estimator. Pass NULL for
/// `options` to use core default `NormalizedQrOptions`.
///
/// Safety: options is NULL or points to a readable SidereonNormalizedQrOptions.
#[no_mangle]
pub unsafe extern "C" fn sidereon_orbit_parameter_estimator_normalized_qr(
    options: *const SidereonNormalizedQrOptions,
) -> SidereonOrbitParameterEstimator {
    let normalized_qr = options
        .as_ref()
        .copied()
        .unwrap_or_else(|| sidereon_normalized_qr_options_default());
    SidereonOrbitParameterEstimator {
        kind: SidereonOrbitParameterEstimatorKind::NormalizedQr as u32,
        normalized_qr,
    }
}

unsafe fn estimator_from_c(
    operation: &str,
    input: &SidereonOrbitParameterEstimator,
) -> Result<od::OrbitParameterEstimator, SidereonStatus> {
    match input.kind {
        x if x == SidereonOrbitParameterEstimatorKind::ColumnScaled as u32 => {
            Ok(od::OrbitParameterEstimator::ColumnScaled)
        }
        x if x == SidereonOrbitParameterEstimatorKind::NormalizedQr as u32 => {
            Ok(od::OrbitParameterEstimator::NormalizedQr(
                normalized_qr_options_from_c(operation, &input.normalized_qr)?,
            ))
        }
        other => Err(extra_invalid_arg(
            operation,
            format_args!("invalid orbit parameter estimator kind {other}"),
        )),
    }
}

/// Compare two orbit parameter estimators by value.
///
/// Safety: input pointers and any scale arrays are readable; out points to writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_orbit_parameter_estimator_equal(
    left: *const SidereonOrbitParameterEstimator,
    right: *const SidereonOrbitParameterEstimator,
    out: *mut bool,
) -> SidereonStatus {
    const OP: &str = "sidereon_orbit_parameter_estimator_equal";
    clear_outputs!([out], [left, right]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        let left = c_try!(estimator_from_c(OP, c_try!(require_ref(left, OP, "left"))));
        let right = c_try!(estimator_from_c(
            OP,
            c_try!(require_ref(right, OP, "right"))
        ));
        *out = left == right;
        SidereonStatus::Ok
    })
}

/// Extended configuration for initial state and force-parameter estimation,
/// exposing explicit estimator selection and integration method controls.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonOrbitParameterFitOptionsV2 {
    /// Built-in model as SidereonPropagationForceModel.
    pub force_model: u32,
    /// Additive components for a composite, or SRP and EGM96 inputs for phase presets.
    pub force_components: SidereonForceModelComponents,
    /// Gravity tide system as SidereonGravityTideSystem.
    pub gravity_tide_system: u32,
    /// Optional solar radiation pressure lighting override.
    pub solar_shadow: *const SidereonRadiationShadowOptions,
    /// Optional Earth albedo and infrared pressure component.
    pub earth_radiation_pressure: *const SidereonEarthRadiationPressureOptions,
    /// Optional central gravity override in km³/s². `EarthPhaseA` and `EarthPhaseB`
    /// have their own gravitational parameter; a value given here is refused with
    /// them. In a `Composite` it applies to two-body and zonal gravity; the other
    /// components keep their own values.
    pub mu_km3_s2: *const f64,
    /// Optional drag parameters.
    pub drag: *const SidereonDragParameters,
    /// Optional space-weather table when drag is enabled.
    pub space_weather: *const SidereonSpaceWeatherTable,
    /// Additional force handles in evaluation order.
    pub additional_forces: *const *const SidereonForceModel,
    /// Number of additional force handles.
    pub additional_force_count: usize,
    /// Force parameter names in estimation order.
    pub estimated_parameters: *const SidereonOrbitParameterName,
    /// Number of force parameter names.
    pub estimated_parameter_count: usize,
    /// Integrator and step controls. An explicit method overrides the legacy
    /// RK4 selector and the estimator default.
    pub integrator_options: SidereonIntegratorOptionsV2,
    /// Optional propagation context.
    pub propagation_context: *const SidereonPropagationContext,
    /// A-priori standard deviation of a position component, m.
    pub observation_sigma_m: f64,
    /// Maximum number of Gauss–Newton steps. The normalized-QR evaluation limit
    /// also counts the seed evaluation.
    pub max_iterations: usize,
    /// Maximum component change in normalized driver coordinates for normalized QR,
    /// or full-step length in formal standard deviations for column-scaled fits.
    pub convergence_threshold: f64,
    /// Maximum condition number of the scaled normal equations for column-scaled fits.
    /// A stated value is refused with another estimator.
    pub max_condition_number: f64,
    /// Residual count below which ledger entries are marked low-sample.
    pub min_ledger_samples: usize,
    /// Estimator selection and normalized-QR controls.
    pub estimator: SidereonOrbitParameterEstimator,
}

impl From<SidereonOrbitParameterFitOptions> for SidereonOrbitParameterFitOptionsV2 {
    fn from(value: SidereonOrbitParameterFitOptions) -> Self {
        Self {
            force_model: value.force_model,
            force_components: value.force_components,
            gravity_tide_system: value.gravity_tide_system,
            solar_shadow: value.solar_shadow,
            earth_radiation_pressure: value.earth_radiation_pressure,
            mu_km3_s2: value.mu_km3_s2,
            drag: value.drag,
            space_weather: value.space_weather,
            additional_forces: value.additional_forces,
            additional_force_count: value.additional_force_count,
            estimated_parameters: value.estimated_parameters,
            estimated_parameter_count: value.estimated_parameter_count,
            propagation_context: value.propagation_context,
            observation_sigma_m: value.observation_sigma_m,
            max_iterations: value.max_iterations,
            convergence_threshold: value.convergence_threshold,
            max_condition_number: value.max_condition_number,
            min_ledger_samples: value.min_ledger_samples,
            integrator_options: SidereonIntegratorOptionsV2::from_core(
                value.integrator_options.integrator,
                &value.integrator_options.to_core(),
            ),
            estimator: sidereon_orbit_parameter_estimator_default(),
        }
    }
}

/// Default V2 options for estimating the initial state and force parameters.
#[no_mangle]
pub extern "C" fn sidereon_orbit_parameter_fit_options_v2_default(
) -> SidereonOrbitParameterFitOptionsV2 {
    let value = OrbitParameterFitOptions::default();
    SidereonOrbitParameterFitOptionsV2 {
        integrator_options: SidereonIntegratorOptionsV2::from_core(
            SidereonPropagationIntegrator::Automatic as u32,
            &value.integrator_options,
        ),
        ..sidereon_orbit_parameter_fit_options_default().into()
    }
}

unsafe fn write_fit_v2<T>(
    operation: &str,
    out: *mut *mut T,
    options: *const SidereonOrbitParameterFitOptionsV2,
    guard: impl FnOnce() -> Result<(), SidereonStatus>,
    fit: impl FnOnce() -> Result<T, SidereonStatus>,
) -> SidereonStatus {
    engine_error_operation_boundary(operation, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, operation, "out"));
        c_try!(guard());
        c_try!(reject_output_overlaps_handle(
            operation, out, "out", options, "options"
        ));
        if let Some(options) = options.as_ref() {
            c_try!(reject_output_overlaps_handle(
                operation,
                out,
                "out",
                options.space_weather,
                "space_weather"
            ));
            c_try!(reject_output_overlaps_handle(
                operation,
                out,
                "out",
                options.propagation_context,
                "propagation_context"
            ));
            if let Some(context) = options.propagation_context.as_ref() {
                c_try!(reject_output_overlaps_handle(
                    operation,
                    out,
                    "out",
                    context.de_ephemeris,
                    "de_ephemeris"
                ));
                c_try!(reject_output_overlaps_handle(
                    operation,
                    out,
                    "out",
                    context.earth_orientation,
                    "earth_orientation"
                ));
            }
            c_try!(reject_output_overlaps_forces(
                operation,
                out,
                "out",
                options.additional_forces,
                options.additional_force_count
            ));
        }
        out.write(ptr::null_mut());
        let value = c_try!(fit());
        out.write(Box::into_raw(Box::new(value)));
        SidereonStatus::Ok
    })
}

/// Summary of the unscaled physical formal covariance `(H^T W H)^-1`.
/// Compare fields by value.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SidereonFormalOrbitParameterCovarianceSummary {
    /// Whether a finite formal covariance matrix was formed.
    pub present: bool,
    /// Matrix dimension (number of parameters), zero when not present.
    pub dimension: usize,
    /// Whether an a-posteriori variance factor is defined (`degrees_of_freedom > 0`).
    pub has_variance_factor: bool,
    /// A-posteriori variance factor `s0^2` when defined.
    pub variance_factor: f64,
    /// Residual degrees of freedom.
    pub degrees_of_freedom: usize,
}

/// Owned orbit parameter fit paired with its unscaled physical formal covariance.
/// Release with `sidereon_formal_orbit_parameter_fit_free`.
pub struct SidereonFormalOrbitParameterFit {
    inner: od::FormalOrbitParameterFit,
    degraded: SidereonUt1Degradation,
}

/// Optional orbit-parameter fit count.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct SidereonOptionalOrbitCount {
    /// Whether the count is available.
    pub present: bool,
    /// Count, or zero when absent.
    pub value: usize,
}

/// Fit the initial state and force parameters to inertial position observations
/// using V2 options (supporting explicit estimator and integration method).
///
/// Safety: all input pointers are readable for their declared lengths and
/// contain live handles. satellite is NUL-terminated. initial_state can be NULL.
/// samples has count entries. out is disjoint writable handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_fit_inertial_orbit_parameters_v2(
    samples: *const SidereonInertialPositionSample,
    count: usize,
    satellite: *const c_char,
    initial_state: *const SidereonCartesianState,
    options: *const SidereonOrbitParameterFitOptionsV2,
    out: *mut *mut SidereonOrbitParameterFit,
) -> SidereonStatus {
    const OP: &str = "sidereon_fit_inertial_orbit_parameters_v2";
    write_fit_v2(
        OP,
        out,
        options,
        || Ok(()),
        || {
            let satellite = parse_satellite_token(OP, satellite)?;
            let initial_state = initial_state.as_ref().map(cartesian_state_from_c);
            let options = options_v2_from_c(
                OP,
                require_ref(options, OP, "options")?,
                ValidityMode::Strict,
            )?;
            let rows = require_slice(samples, count, OP, "samples")?;
            let samples = rows
                .iter()
                .map(|row| {
                    Ok(od::InertialPositionSample {
                        epoch: clock_epoch_from_c(OP, "epoch", &row.epoch)?,
                        position_gcrf_m: row.position_gcrf_m,
                    })
                })
                .collect::<Result<Vec<_>, SidereonStatus>>()?;
            let inner =
                od::fit_inertial_orbit_parameters(&samples, satellite, initial_state, &options)
                    .map_err(|err| map_parameter_fit_error(OP, err))?;
            Ok(SidereonOrbitParameterFit {
                inner,
                degraded: SidereonUt1Degradation::None,
            })
        },
    )
}

/// Fit the initial state and force parameters to inertial position observations
/// using V2 options and an explicit UT1 validity mode.
///
/// Safety: all input pointers are readable for their declared lengths and
/// contain live handles. satellite is NUL-terminated. initial_state can be NULL.
/// samples has count entries. out is disjoint writable handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_fit_inertial_orbit_parameters_with_validity_v2(
    samples: *const SidereonInertialPositionSample,
    count: usize,
    satellite: *const c_char,
    initial_state: *const SidereonCartesianState,
    options: *const SidereonOrbitParameterFitOptionsV2,
    permissive: bool,
    out: *mut *mut SidereonOrbitParameterFit,
) -> SidereonStatus {
    const OP: &str = "sidereon_fit_inertial_orbit_parameters_with_validity_v2";
    write_fit_v2(
        OP,
        out,
        options,
        || Ok(()),
        || {
            let satellite = parse_satellite_token(OP, satellite)?;
            let initial_state = initial_state.as_ref().map(cartesian_state_from_c);
            let mode = validity_mode(permissive);
            let options = options_v2_from_c(OP, require_ref(options, OP, "options")?, mode)?;
            let rows = require_slice(samples, count, OP, "samples")?;
            let samples = rows
                .iter()
                .map(|row| {
                    Ok(od::InertialPositionSample {
                        epoch: clock_epoch_from_c(OP, "epoch", &row.epoch)?,
                        position_gcrf_m: row.position_gcrf_m,
                    })
                })
                .collect::<Result<Vec<_>, SidereonStatus>>()?;
            let fit = od::fit_inertial_orbit_parameters_with_validity(
                &samples,
                satellite,
                initial_state,
                &options,
                mode,
            )
            .map_err(|err| map_parameter_fit_error(OP, err))?;
            Ok(SidereonOrbitParameterFit {
                inner: fit.value,
                degraded: SidereonUt1Degradation::from_core(fit.degraded),
            })
        },
    )
}

/// Fit the initial state and force parameters to SP3 positions rotated into GCRF
/// using V2 options.
///
/// Safety: all input pointers are readable for their declared lengths and
/// contain live handles. satellite is NUL-terminated. initial_state can be NULL.
/// provider can be NULL to use embedded Earth orientation. out is disjoint writable handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_fit_sp3_ecef_orbit_parameters_v2(
    product: *const SidereonSp3,
    provider: *const SidereonIers2010EarthOrientationProvider,
    satellite: *const c_char,
    initial_state: *const SidereonCartesianState,
    options: *const SidereonOrbitParameterFitOptionsV2,
    out: *mut *mut SidereonOrbitParameterFit,
) -> SidereonStatus {
    const OP: &str = "sidereon_fit_sp3_ecef_orbit_parameters_v2";
    write_fit_v2(
        OP,
        out,
        options,
        || {
            reject_output_overlaps_handle(OP, out, "out", product, "product")?;
            reject_output_overlaps_handle(OP, out, "out", provider, "provider")
        },
        || {
            let satellite = parse_satellite_token(OP, satellite)?;
            let initial_state = initial_state.as_ref().map(cartesian_state_from_c);
            let options = options_v2_from_c(
                OP,
                require_ref(options, OP, "options")?,
                ValidityMode::Strict,
            )?;
            let product = require_ref(product, OP, "product")?;
            let embedded = TdbEarthOrientationProvider::new().with_validity(ValidityMode::Strict);
            let orientation: &dyn sidereon_core::astro::frames::EarthOrientationProvider = provider
                .as_ref()
                .map_or(&embedded as _, |provider| provider.inner.as_ref());
            let inner = od::fit_sp3_ecef_orbit_parameters(
                &product.inner,
                satellite,
                orientation,
                initial_state,
                &options,
            )
            .map_err(|err| map_parameter_fit_error(OP, err))?;
            Ok(SidereonOrbitParameterFit {
                inner,
                degraded: SidereonUt1Degradation::None,
            })
        },
    )
}

/// Fit the initial state and force parameters to SP3 positions rotated into GCRF
/// using V2 options and an explicit UT1 validity mode.
///
/// Safety: all input pointers are readable for their declared lengths and
/// contain live handles. satellite is NUL-terminated. initial_state can be NULL.
/// provider can be NULL to use embedded Earth orientation. out is disjoint writable handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_fit_sp3_ecef_orbit_parameters_with_validity_v2(
    product: *const SidereonSp3,
    provider: *const SidereonIers2010EarthOrientationProvider,
    satellite: *const c_char,
    initial_state: *const SidereonCartesianState,
    options: *const SidereonOrbitParameterFitOptionsV2,
    permissive: bool,
    out: *mut *mut SidereonOrbitParameterFit,
) -> SidereonStatus {
    const OP: &str = "sidereon_fit_sp3_ecef_orbit_parameters_with_validity_v2";
    write_fit_v2(
        OP,
        out,
        options,
        || {
            reject_output_overlaps_handle(OP, out, "out", product, "product")?;
            reject_output_overlaps_handle(OP, out, "out", provider, "provider")
        },
        || {
            let satellite = parse_satellite_token(OP, satellite)?;
            let initial_state = initial_state.as_ref().map(cartesian_state_from_c);
            let mode = validity_mode(permissive);
            let options = options_v2_from_c(OP, require_ref(options, OP, "options")?, mode)?;
            let product = require_ref(product, OP, "product")?;
            let embedded = TdbEarthOrientationProvider::new().with_validity(mode);
            let orientation: &dyn sidereon_core::astro::frames::EarthOrientationProvider = provider
                .as_ref()
                .map_or(&embedded as _, |provider| provider.inner.as_ref());
            let fit = od::fit_sp3_ecef_orbit_parameters_with_validity(
                &product.inner,
                satellite,
                orientation,
                initial_state,
                &options,
                mode,
            )
            .map_err(|err| map_parameter_fit_error(OP, err))?;
            Ok(SidereonOrbitParameterFit {
                inner: fit.value,
                degraded: SidereonUt1Degradation::from_core(fit.degraded),
            })
        },
    )
}

/// Fit the initial state and force parameters to inertial position observations
/// and retain both the scaled fit and unscaled physical formal covariance.
///
/// Safety: all input pointers are readable for their declared lengths and
/// contain live handles. satellite is NUL-terminated. initial_state can be NULL.
/// samples has count entries. out is disjoint writable handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_fit_inertial_orbit_parameters_with_formal_covariance(
    samples: *const SidereonInertialPositionSample,
    count: usize,
    satellite: *const c_char,
    initial_state: *const SidereonCartesianState,
    options: *const SidereonOrbitParameterFitOptionsV2,
    out: *mut *mut SidereonFormalOrbitParameterFit,
) -> SidereonStatus {
    const OP: &str = "sidereon_fit_inertial_orbit_parameters_with_formal_covariance";
    write_fit_v2(
        OP,
        out,
        options,
        || Ok(()),
        || {
            let satellite = parse_satellite_token(OP, satellite)?;
            let initial_state = initial_state.as_ref().map(cartesian_state_from_c);
            let options = options_v2_from_c(
                OP,
                require_ref(options, OP, "options")?,
                ValidityMode::Strict,
            )?;
            let rows = require_slice(samples, count, OP, "samples")?;
            let samples = rows
                .iter()
                .map(|row| {
                    Ok(od::InertialPositionSample {
                        epoch: clock_epoch_from_c(OP, "epoch", &row.epoch)?,
                        position_gcrf_m: row.position_gcrf_m,
                    })
                })
                .collect::<Result<Vec<_>, SidereonStatus>>()?;
            let inner = od::fit_inertial_orbit_parameters_with_formal_covariance(
                &samples,
                satellite,
                initial_state,
                &options,
            )
            .map_err(|err| map_parameter_fit_error(OP, err))?;
            Ok(SidereonFormalOrbitParameterFit {
                inner,
                degraded: SidereonUt1Degradation::None,
            })
        },
    )
}

/// Fit the initial state and force parameters to inertial position observations
/// with formal covariance under an explicit UT1 validity mode.
///
/// Safety: all input pointers are readable for their declared lengths and
/// contain live handles. satellite is NUL-terminated. initial_state can be NULL.
/// samples has count entries. out is disjoint writable handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_fit_inertial_orbit_parameters_with_formal_covariance_and_validity(
    samples: *const SidereonInertialPositionSample,
    count: usize,
    satellite: *const c_char,
    initial_state: *const SidereonCartesianState,
    options: *const SidereonOrbitParameterFitOptionsV2,
    permissive: bool,
    out: *mut *mut SidereonFormalOrbitParameterFit,
) -> SidereonStatus {
    const OP: &str = "sidereon_fit_inertial_orbit_parameters_with_formal_covariance_and_validity";
    write_fit_v2(
        OP,
        out,
        options,
        || Ok(()),
        || {
            let satellite = parse_satellite_token(OP, satellite)?;
            let initial_state = initial_state.as_ref().map(cartesian_state_from_c);
            let mode = validity_mode(permissive);
            let options = options_v2_from_c(OP, require_ref(options, OP, "options")?, mode)?;
            let rows = require_slice(samples, count, OP, "samples")?;
            let samples = rows
                .iter()
                .map(|row| {
                    Ok(od::InertialPositionSample {
                        epoch: clock_epoch_from_c(OP, "epoch", &row.epoch)?,
                        position_gcrf_m: row.position_gcrf_m,
                    })
                })
                .collect::<Result<Vec<_>, SidereonStatus>>()?;
            let fit = od::fit_inertial_orbit_parameters_with_formal_covariance_and_validity(
                &samples,
                satellite,
                initial_state,
                &options,
                mode,
            )
            .map_err(|err| map_parameter_fit_error(OP, err))?;
            Ok(SidereonFormalOrbitParameterFit {
                inner: fit.value,
                degraded: SidereonUt1Degradation::from_core(fit.degraded),
            })
        },
    )
}

/// Fit the initial state and force parameters to SP3 positions rotated into GCRF
/// and retain both the scaled fit and unscaled physical formal covariance.
///
/// Safety: all input pointers are readable for their declared lengths and
/// contain live handles. satellite is NUL-terminated. initial_state can be NULL.
/// provider can be NULL to use embedded Earth orientation. out is disjoint writable handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_fit_sp3_ecef_orbit_parameters_with_formal_covariance(
    product: *const SidereonSp3,
    provider: *const SidereonIers2010EarthOrientationProvider,
    satellite: *const c_char,
    initial_state: *const SidereonCartesianState,
    options: *const SidereonOrbitParameterFitOptionsV2,
    out: *mut *mut SidereonFormalOrbitParameterFit,
) -> SidereonStatus {
    const OP: &str = "sidereon_fit_sp3_ecef_orbit_parameters_with_formal_covariance";
    write_fit_v2(
        OP,
        out,
        options,
        || {
            reject_output_overlaps_handle(OP, out, "out", product, "product")?;
            reject_output_overlaps_handle(OP, out, "out", provider, "provider")
        },
        || {
            let satellite = parse_satellite_token(OP, satellite)?;
            let initial_state = initial_state.as_ref().map(cartesian_state_from_c);
            let options = options_v2_from_c(
                OP,
                require_ref(options, OP, "options")?,
                ValidityMode::Strict,
            )?;
            let product = require_ref(product, OP, "product")?;
            let embedded = TdbEarthOrientationProvider::new().with_validity(ValidityMode::Strict);
            let orientation: &dyn sidereon_core::astro::frames::EarthOrientationProvider = provider
                .as_ref()
                .map_or(&embedded as _, |provider| provider.inner.as_ref());
            let inner = od::fit_sp3_ecef_orbit_parameters_with_formal_covariance(
                &product.inner,
                satellite,
                orientation,
                initial_state,
                &options,
            )
            .map_err(|err| map_parameter_fit_error(OP, err))?;
            Ok(SidereonFormalOrbitParameterFit {
                inner,
                degraded: SidereonUt1Degradation::None,
            })
        },
    )
}

/// Fit the initial state and force parameters to SP3 positions rotated into GCRF
/// with formal covariance under an explicit UT1 validity mode.
///
/// Safety: all input pointers are readable for their declared lengths and
/// contain live handles. satellite is NUL-terminated. initial_state can be NULL.
/// provider can be NULL to use embedded Earth orientation. out is disjoint writable handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_fit_sp3_ecef_orbit_parameters_with_formal_covariance_and_validity(
    product: *const SidereonSp3,
    provider: *const SidereonIers2010EarthOrientationProvider,
    satellite: *const c_char,
    initial_state: *const SidereonCartesianState,
    options: *const SidereonOrbitParameterFitOptionsV2,
    permissive: bool,
    out: *mut *mut SidereonFormalOrbitParameterFit,
) -> SidereonStatus {
    const OP: &str = "sidereon_fit_sp3_ecef_orbit_parameters_with_formal_covariance_and_validity";
    write_fit_v2(
        OP,
        out,
        options,
        || {
            reject_output_overlaps_handle(OP, out, "out", product, "product")?;
            reject_output_overlaps_handle(OP, out, "out", provider, "provider")
        },
        || {
            let satellite = parse_satellite_token(OP, satellite)?;
            let initial_state = initial_state.as_ref().map(cartesian_state_from_c);
            let mode = validity_mode(permissive);
            let options = options_v2_from_c(OP, require_ref(options, OP, "options")?, mode)?;
            let product = require_ref(product, OP, "product")?;
            let embedded = TdbEarthOrientationProvider::new().with_validity(mode);
            let orientation: &dyn sidereon_core::astro::frames::EarthOrientationProvider = provider
                .as_ref()
                .map_or(&embedded as _, |provider| provider.inner.as_ref());
            let fit = od::fit_sp3_ecef_orbit_parameters_with_formal_covariance_and_validity(
                &product.inner,
                satellite,
                orientation,
                initial_state,
                &options,
                mode,
            )
            .map_err(|err| map_parameter_fit_error(OP, err))?;
            Ok(SidereonFormalOrbitParameterFit {
                inner: fit.value,
                degraded: SidereonUt1Degradation::from_core(fit.degraded),
            })
        },
    )
}

/// Release a formal orbit parameter fit result. Passing NULL is a no-op.
///
/// Safety: fit is NULL or a live owned result.
#[no_mangle]
pub unsafe extern "C" fn sidereon_formal_orbit_parameter_fit_free(
    fit: *mut SidereonFormalOrbitParameterFit,
) {
    ffi_boundary("sidereon_formal_orbit_parameter_fit_free", (), || {
        free_boxed(fit)
    });
}

/// Compare two formal orbit parameter fits by value.
///
/// Safety: both fits are live and out is disjoint writable result storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_formal_orbit_parameter_fit_equal(
    left: *const SidereonFormalOrbitParameterFit,
    right: *const SidereonFormalOrbitParameterFit,
    out: *mut bool,
) -> SidereonStatus {
    const OP: &str = "sidereon_formal_orbit_parameter_fit_equal";
    clear_outputs!([out], [left, right]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        c_try!(reject_output_overlaps_handle(OP, out, "out", left, "left"));
        c_try!(reject_output_overlaps_handle(
            OP, out, "out", right, "right"
        ));
        let left = c_try!(require_ref(left, OP, "left"));
        let right = c_try!(require_ref(right, OP, "right"));
        out.write(left.inner == right.inner);
        SidereonStatus::Ok
    })
}

/// Copy the underlying `SidereonOrbitParameterFit` handle from a formal fit.
/// Release the returned handle with `sidereon_orbit_parameter_fit_free`.
///
/// Safety: formal is live and out_fit is disjoint writable handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_formal_orbit_parameter_fit_fit(
    formal: *const SidereonFormalOrbitParameterFit,
    out_fit: *mut *mut SidereonOrbitParameterFit,
) -> SidereonStatus {
    const OP: &str = "sidereon_formal_orbit_parameter_fit_fit";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out_fit = c_try!(require_out(out_fit, OP, "out_fit"));
        c_try!(reject_output_overlaps_handle(
            OP, out_fit, "out_fit", formal, "formal"
        ));
        out_fit.write(ptr::null_mut());
        let formal = c_try!(require_ref(formal, OP, "formal"));
        out_fit.write(Box::into_raw(Box::new(SidereonOrbitParameterFit {
            inner: formal.inner.fit.clone(),
            degraded: formal.degraded,
        })));
        SidereonStatus::Ok
    })
}

/// Read the number of measurement and Jacobian evaluations, including the seed,
/// for a normalized-QR fit. The count is absent for column-scaled fits.
///
/// Safety: formal is live and out is disjoint writable result storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_formal_orbit_parameter_fit_evaluations(
    formal: *const SidereonFormalOrbitParameterFit,
    out: *mut SidereonOptionalOrbitCount,
) -> SidereonStatus {
    const OP: &str = "sidereon_formal_orbit_parameter_fit_evaluations";
    clear_outputs!([out], [formal]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        c_try!(reject_output_overlaps_handle(
            OP, out, "out", formal, "formal"
        ));
        let formal = c_try!(require_ref(formal, OP, "formal"));
        let count = formal.inner.evaluations;
        out.write(SidereonOptionalOrbitCount {
            present: count.is_some(),
            value: count.unwrap_or_default(),
        });
        SidereonStatus::Ok
    })
}

/// Read summary metadata of the unscaled physical formal covariance.
///
/// Safety: formal is live and out is disjoint writable result storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_formal_orbit_parameter_fit_covariance(
    formal: *const SidereonFormalOrbitParameterFit,
    out: *mut SidereonFormalOrbitParameterCovarianceSummary,
) -> SidereonStatus {
    const OP: &str = "sidereon_formal_orbit_parameter_fit_covariance";
    clear_outputs!([out], [formal]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        c_try!(reject_output_overlaps_handle(
            OP, out, "out", formal, "formal"
        ));
        let formal = c_try!(require_ref(formal, OP, "formal"));
        out.write(match &formal.inner.formal_covariance {
            Some(cov) => SidereonFormalOrbitParameterCovarianceSummary {
                present: true,
                dimension: cov.matrix.nrows(),
                has_variance_factor: cov.variance_factor.is_some(),
                variance_factor: cov.variance_factor.unwrap_or(0.0),
                degrees_of_freedom: cov.degrees_of_freedom,
            },
            None => SidereonFormalOrbitParameterCovarianceSummary::default(),
        });
        SidereonStatus::Ok
    })
}

/// Copy the unscaled physical formal covariance matrix (when `correlation` is
/// false) or correlation matrix (when `correlation` is true) in row-major order.
/// Reports zero required elements when formal covariance is absent.
///
/// Safety: formal is live; all outputs are writable and disjoint from each other
/// and the handle; out has capacity doubles or is NULL when capacity is 0.
#[no_mangle]
pub unsafe extern "C" fn sidereon_formal_orbit_parameter_fit_covariance_matrix(
    formal: *const SidereonFormalOrbitParameterFit,
    correlation: bool,
    out: *mut f64,
    capacity: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_formal_orbit_parameter_fit_covariance_matrix";
    clear_outputs!([out_written, out_required; out => capacity], [formal]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_handle_copy_counts(
            OP,
            out,
            capacity,
            out_written,
            out_required,
            formal,
            "formal"
        ));
        let formal = c_try!(require_ref(formal, OP, "formal"));
        let Some(cov) = &formal.inner.formal_covariance else {
            c_try!(copy_prefix_to_c(
                OP,
                "out",
                &[] as &[f64],
                out,
                capacity,
                out_written,
                out_required
            ));
            return SidereonStatus::Ok;
        };
        let source = if correlation {
            &cov.correlation
        } else {
            &cov.matrix
        };
        let n = source.nrows();
        let mut flat = Vec::with_capacity(n * n);
        for row in 0..n {
            for col in 0..n {
                flat.push(source[(row, col)]);
            }
        }
        c_try!(copy_prefix_to_c(
            OP,
            "out",
            &flat,
            out,
            capacity,
            out_written,
            out_required
        ));
        SidereonStatus::Ok
    })
}

/// Read the unscaled formal standard deviation of a named parameter.
///
/// Safety: formal is live, name bytes are readable and out is disjoint writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_formal_orbit_parameter_fit_sigma(
    formal: *const SidereonFormalOrbitParameterFit,
    name: SidereonOrbitParameterName,
    out: *mut SidereonOptionalOrbitScalar,
) -> SidereonStatus {
    const OP: &str = "sidereon_formal_orbit_parameter_fit_sigma";
    clear_outputs!([out], [formal]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        c_try!(reject_output_overlaps_handle(
            OP, out, "out", formal, "formal"
        ));
        let formal = c_try!(require_ref(formal, OP, "formal"));
        let name = c_try!(text_bytes_from_c(OP, name.data, name.len));
        out.write(formal.inner.sigma(name).into());
        SidereonStatus::Ok
    })
}

/// Read the formal correlation between two named parameters.
///
/// Safety: formal is live, name bytes are readable and out is disjoint writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_formal_orbit_parameter_fit_correlation(
    formal: *const SidereonFormalOrbitParameterFit,
    first: SidereonOrbitParameterName,
    second: SidereonOrbitParameterName,
    out: *mut SidereonOptionalOrbitScalar,
) -> SidereonStatus {
    const OP: &str = "sidereon_formal_orbit_parameter_fit_correlation";
    clear_outputs!([out], [formal]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        c_try!(reject_output_overlaps_handle(
            OP, out, "out", formal, "formal"
        ));
        let formal = c_try!(require_ref(formal, OP, "formal"));
        let first = c_try!(text_bytes_from_c(OP, first.data, first.len));
        let second = c_try!(text_bytes_from_c(OP, second.data, second.len));
        out.write(formal.inner.correlation(first, second).into());
        SidereonStatus::Ok
    })
}

#[cfg(test)]
mod error_tests {
    use super::*;

    #[test]
    fn orbit_parameter_fit_error_details() {
        use OrbitParameterFitError as E;
        let cases = [
            (
                E::Fit(sidereon_core::ephemeris::OrbitFitError::EmptySelection),
                "fit",
                json!({"cause":{"kind":"empty_selection","fields":{}}}),
            ),
            (
                E::InvalidParameter {
                    name: String::from("sample"),
                    reason: "sample",
                },
                "invalid_parameter",
                json!({"name":"sample", "reason":"sample"}),
            ),
            (
                E::UnobservableParameter {
                    satellite: "G03".parse().unwrap(),
                    name: String::from("sample"),
                },
                "unobservable_parameter",
                json!({"satellite":"G03", "name":"sample"}),
            ),
            (
                E::SingularNormalEquations {
                    satellite: "G03".parse().unwrap(),
                    condition_number: 0.5,
                    weakest: vec![(String::from("sample"), 0.5)],
                },
                "singular_normal_equations",
                json!({"satellite":"G03", "condition_number":{"decimal":"0.5","bits_hex":"3fe0000000000000"}, "weakest":[["sample",{"decimal":"0.5","bits_hex":"3fe0000000000000"}]]}),
            ),
            (
                E::IllConditionedNormalEquations {
                    satellite: "G03".parse().unwrap(),
                    condition_number: 0.5,
                    limit: 0.5,
                    weakest: vec![(String::from("sample"), 0.5)],
                },
                "ill_conditioned_normal_equations",
                json!({"satellite":"G03", "condition_number":{"decimal":"0.5","bits_hex":"3fe0000000000000"}, "limit":{"decimal":"0.5","bits_hex":"3fe0000000000000"}, "weakest":[["sample",{"decimal":"0.5","bits_hex":"3fe0000000000000"}]]}),
            ),
            (
                E::NumericalFailure {
                    satellite: "G03".parse().unwrap(),
                    quantity: "sample",
                },
                "numerical_failure",
                json!({"satellite":"G03", "quantity":"sample"}),
            ),
            (
                E::DidNotConverge {
                    satellite: "G03".parse().unwrap(),
                    iterations: 3,
                    last_step_sigmas: 0.5,
                },
                "did_not_converge",
                json!({"satellite":"G03", "iterations":3, "last_step_sigmas":{"decimal":"0.5","bits_hex":"3fe0000000000000"}}),
            ),
        ];
        for (error, kind, fields) in cases {
            assert_eq!(
                parameter_fit_error_value(&error),
                json!({"kind":kind,"fields":fields})
            );
        }
    }

    #[test]
    fn orbit_parameter_fit_v2_defaults_and_table_with_policy_match_core_bitwise() {
        use crate::space_weather::{
            sidereon_space_weather_policy_lenient, sidereon_space_weather_table_free,
            sidereon_space_weather_table_parse_csv, sidereon_space_weather_table_with_policy,
        };
        use sidereon_core::astro::forces::SpaceWeatherSource;
        use sidereon_core::astro::space_weather::{parse_csv, SpaceWeatherPolicy};
        use sidereon_core::astro::time::TimeScale;

        const MONTHLY_CSV: &str = "DATE,BSRN,ND,KP1,KP2,KP3,KP4,KP5,KP6,KP7,KP8,KP_SUM,AP1,AP2,AP3,AP4,AP5,AP6,AP7,AP8,AP_AVG,CP,C9,ISN,F10.7_OBS,F10.7_ADJ,F10.7_DATA_TYPE,F10.7_OBS_CENTER81,F10.7_OBS_LAST81,F10.7_ADJ_CENTER81,F10.7_ADJ_LAST81\n\
            2024-05-09,2556,1,23,27,30,33,40,50,47,37,287,9,12,15,18,27,48,39,22,24,1.2,5,120,165.1,162.0,OBS,150.1,149.8,147.0,146.6\n\
            2024-05-10,2556,2,40,50,60,70,67,57,47,37,428,27,48,80,132,111,67,39,22,66,1.8,7,121,190.2,187.1,OBS,151.2,150.9,148.0,147.6\n\
            2024-05-11,2556,3,33,30,27,23,20,17,13,10,173,18,15,12,9,7,6,5,4,10,0.8,3,119,176.3,173.0,OBS,152.3,151.1,149.0,148.2\n\
            2024-06-01,2557,24,,,,,,,,,,,,,,,,,,,,,118,171.0,168.0,PRM,153.0,152.0,150.0,149.0\n";

        // Verify V2 default struct matches OrbitParameterFitOptions::default() across fields,
        // including Orekit step bounds (min_step = 1e-3, max_step = 300.0, method = None).
        let core_defaults = OrbitParameterFitOptions::default();
        let c_defaults = sidereon_orbit_parameter_fit_options_v2_default();
        assert_eq!(
            c_defaults.integrator_options.min_step_s.to_bits(),
            core_defaults.integrator_options.min_step.to_bits()
        );
        assert_eq!(
            c_defaults.integrator_options.max_step_s.to_bits(),
            core_defaults.integrator_options.max_step.to_bits()
        );
        assert_eq!(
            c_defaults.integrator_options.abs_tol.to_bits(),
            core_defaults.integrator_options.abs_tol.to_bits()
        );
        assert!(!c_defaults.integrator_options.has_method);
        assert_eq!(c_defaults.max_iterations, core_defaults.max_iterations);
        assert_eq!(
            c_defaults.observation_sigma_m.to_bits(),
            core_defaults.observation_sigma_m.to_bits()
        );
        assert_eq!(
            c_defaults.convergence_threshold.to_bits(),
            core_defaults.convergence_threshold.to_bits()
        );
        assert_eq!(
            c_defaults.max_condition_number.to_bits(),
            core_defaults.max_condition_number.to_bits()
        );
        assert_eq!(
            c_defaults.min_ledger_samples,
            core_defaults.min_ledger_samples
        );
        assert_eq!(
            c_defaults.estimator.kind,
            SidereonOrbitParameterEstimatorKind::NormalizedQr as u32
        );

        let core_table = Arc::new(parse_csv(MONTHLY_CSV).expect("valid CSV").value);
        let t0 = sidereon_core::astro::time::civil::j2000_seconds(2024, 6, 15, 12, 0, 0.0);
        let sat = GnssSatelliteId::from_str("G01").expect("G01");
        let drag = DragParameters::from_bc_factor_m2_kg(
            0.025,
            SpaceWeather::default(),
            DragForce::DEFAULT_REENTRY_ALTITUDE_KM,
        )
        .expect("valid drag");
        let true_state = CartesianState {
            epoch_tdb_seconds: t0,
            position_km: [6678.137, 0.0, 0.0].into(),
            velocity_km_s: [0.0, 7.7258, 0.0].into(),
        };
        let prop = StatePropagator {
            initial: true_state,
            force_model: ForceModelKind::TwoBody {
                mu_km3_s2: MU_EARTH,
            },
            integrator: IntegratorKind::Dp54,
            options: IntegratorOptions::default(),
            drag: Some(drag),
            space_weather: Some(SpaceWeatherSource::TableWithPolicy(
                core_table.clone(),
                SpaceWeatherPolicy::lenient(),
            )),
        };
        let epochs: Vec<f64> = (0..=15).map(|i| t0 + (i as f64) * 120.0).collect();
        let truth_states = prop.ephemeris(&epochs).expect("truth LEO arc");
        let core_samples: Vec<od::InertialPositionSample> = truth_states
            .iter()
            .map(|st| od::InertialPositionSample {
                epoch: instant_from_j2000_seconds(
                    "test",
                    "epoch",
                    TimeScale::Tdb,
                    st.epoch_tdb_seconds,
                )
                .expect("valid TDB instant"),
                position_gcrf_m: [
                    st.position_km.x * 1000.0,
                    st.position_km.y * 1000.0,
                    st.position_km.z * 1000.0,
                ],
            })
            .collect();
        let c_samples: Vec<SidereonInertialPositionSample> = core_samples
            .iter()
            .map(|s| SidereonInertialPositionSample {
                epoch: crate::rinex_clock::instant_to_clock_epoch(&s.epoch),
                position_gcrf_m: s.position_gcrf_m,
            })
            .collect();

        let seed_state = CartesianState {
            epoch_tdb_seconds: t0,
            position_km: [6678.147, -0.005, 0.003].into(),
            velocity_km_s: [0.0001, 7.72575, -0.0001].into(),
        };
        let mut core_opts = OrbitParameterFitOptions::default();
        core_opts.force_model = ForceModelKind::TwoBody {
            mu_km3_s2: MU_EARTH,
        };
        core_opts.drag = Some(drag);
        core_opts.space_weather = Some(SpaceWeatherSource::TableWithPolicy(
            core_table,
            SpaceWeatherPolicy::lenient(),
        ));
        core_opts.integrator_options.max_steps = 50_000;
        let expected =
            od::fit_inertial_orbit_parameters(&core_samples, sat, Some(seed_state), &core_opts)
                .expect("core lenient orbit parameter fit");

        unsafe {
            let mut strict_table: *mut SidereonSpaceWeatherTable = ptr::null_mut();
            assert_eq!(
                sidereon_space_weather_table_parse_csv(
                    MONTHLY_CSV.as_ptr(),
                    MONTHLY_CSV.len(),
                    &mut strict_table,
                ),
                SidereonStatus::Ok
            );
            let mut lenient_policy: SidereonSpaceWeatherPolicy = std::mem::zeroed();
            assert_eq!(
                sidereon_space_weather_policy_lenient(&mut lenient_policy),
                SidereonStatus::Ok
            );
            let mut lenient_table: *mut SidereonSpaceWeatherTable = ptr::null_mut();
            assert_eq!(
                sidereon_space_weather_table_with_policy(
                    strict_table,
                    &lenient_policy,
                    &mut lenient_table,
                ),
                SidereonStatus::Ok
            );

            let c_drag = drag_parameters_to_c(drag);
            let c_seed = SidereonCartesianState {
                epoch_s: seed_state.epoch_tdb_seconds,
                position_km: seed_state.position_km.into(),
                velocity_km_s: seed_state.velocity_km_s.into(),
            };

            let mut opts = sidereon_orbit_parameter_fit_options_v2_default();
            opts.force_model = SidereonPropagationForceModel::TwoBody as u32;
            opts.drag = &c_drag;
            opts.integrator_options.max_steps = 50_000;
            // Mutating max_steps preserves OrbitParameterFitOptions's step bounds.
            assert_eq!(
                opts.integrator_options.min_step_s.to_bits(),
                core_defaults.integrator_options.min_step.to_bits()
            );
            assert_eq!(
                opts.integrator_options.max_step_s.to_bits(),
                core_defaults.integrator_options.max_step.to_bits()
            );

            // Strict table fails on monthly-predicted epoch.
            opts.space_weather = strict_table;
            let mut fit: *mut SidereonOrbitParameterFit = ptr::null_mut();
            assert_eq!(
                sidereon_fit_inertial_orbit_parameters_v2(
                    c_samples.as_ptr(),
                    c_samples.len(),
                    c"G01".as_ptr(),
                    &c_seed,
                    &opts,
                    &mut fit,
                ),
                SidereonStatus::Solve
            );
            assert!(fit.is_null());

            // Lenient policy-attached table succeeds and matches sidereon-core bit for bit.
            opts.space_weather = lenient_table;
            assert_eq!(
                sidereon_fit_inertial_orbit_parameters_v2(
                    c_samples.as_ptr(),
                    c_samples.len(),
                    c"G01".as_ptr(),
                    &c_seed,
                    &opts,
                    &mut fit,
                ),
                SidereonStatus::Ok
            );
            assert!(!fit.is_null());
            let mut summary: SidereonOrbitParameterFitSummary = std::mem::zeroed();
            assert_eq!(
                sidereon_orbit_parameter_fit_summary(fit, &mut summary),
                SidereonStatus::Ok
            );
            assert_eq!(
                summary.initial_state.epoch_s.to_bits(),
                expected.initial_state.epoch_tdb_seconds.to_bits()
            );
            for idx in 0..3 {
                assert_eq!(
                    summary.initial_state.position_km[idx].to_bits(),
                    expected.initial_state.position_km[idx].to_bits()
                );
                assert_eq!(
                    summary.initial_state.velocity_km_s[idx].to_bits(),
                    expected.initial_state.velocity_km_s[idx].to_bits()
                );
            }
            assert_eq!(
                summary.residual_stats.rms_3d_m.to_bits(),
                expected.residual_stats.rms_3d_m.to_bits()
            );
            assert_eq!(
                summary.seed_rms_3d_m.to_bits(),
                expected.seed_rms_3d_m.to_bits()
            );
            assert_eq!(summary.iterations, expected.iterations);
            assert_eq!(
                summary.condition_number.to_bits(),
                expected.condition_number.to_bits()
            );
            let mut cov = [0.0_f64; 36];
            let mut written = 0usize;
            let mut required = 0usize;
            assert_eq!(
                sidereon_orbit_parameter_fit_covariance_matrix(
                    fit,
                    false,
                    cov.as_mut_ptr(),
                    cov.len(),
                    &mut written,
                    &mut required,
                ),
                SidereonStatus::Ok
            );
            let OrbitParameterCovariance::Estimated { matrix, .. } = &expected.covariance else {
                panic!("expected estimated covariance");
            };
            let cols = matrix.ncols();
            assert_eq!(written, matrix.len());
            for row in 0..matrix.nrows() {
                for col in 0..cols {
                    assert_eq!(
                        cov[row * cols + col].to_bits(),
                        matrix[(row, col)].to_bits()
                    );
                }
            }

            sidereon_orbit_parameter_fit_free(fit);
            sidereon_space_weather_table_free(lenient_table);
            sidereon_space_weather_table_free(strict_table);
        }
    }

    /// With a UT1 policy in the call and no provider in the context, the
    /// built-in Earth orientation of the force model has the policy of the call.
    #[test]
    fn built_in_orientation_has_the_ut1_policy_of_the_parameter_fit() {
        let sat = GnssSatelliteId::from_str("G01").expect("G01");
        let bytes =
            include_bytes!("../tests/fixtures/sp3/IGS0OPSFIN_20261200945_02H30M_15M_ORB.SP3");
        let mut options = sidereon_orbit_parameter_fit_options_v2_default();
        options.force_model = SidereonPropagationForceModel::EarthPhaseB as u32;
        unsafe {
            let mut sp3 = ptr::null_mut();
            assert_eq!(
                crate::sp3::sidereon_sp3_load(bytes.as_ptr(), bytes.len(), &mut sp3),
                SidereonStatus::Ok
            );
            for mode in [ValidityMode::Permissive, ValidityMode::Strict] {
                let provider = TdbEarthOrientationProvider::new().with_validity(mode);
                let mut core = options_v2_from_c("test", &options, mode).expect("valid options");
                core.propagation_context =
                    PropagationContext::new().with_body_fixed_frame_provider(Arc::new(provider));
                let expected = od::fit_sp3_ecef_orbit_parameters_with_validity(
                    &(*sp3).inner,
                    sat,
                    &provider,
                    None,
                    &core,
                    mode,
                )
                .expect("engine fit");
                let mut fit = ptr::null_mut();
                assert_eq!(
                    sidereon_fit_sp3_ecef_orbit_parameters_with_validity_v2(
                        sp3,
                        ptr::null(),
                        c"G01".as_ptr(),
                        ptr::null(),
                        &options,
                        mode == ValidityMode::Permissive,
                        &mut fit,
                    ),
                    SidereonStatus::Ok
                );
                assert_eq!((*fit).inner, expected.value);
                assert_eq!(
                    (*fit).degraded,
                    SidereonUt1Degradation::from_core(expected.degraded)
                );
                sidereon_orbit_parameter_fit_free(fit);
            }
            crate::sp3::sidereon_sp3_free(sp3);
        }
    }
}
