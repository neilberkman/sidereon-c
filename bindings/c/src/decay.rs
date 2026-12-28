use super::*;
use crate::covariance::covariance_propagation_error_value;
use crate::engine_error::{
    engine_error_operation_boundary, engine_f64, record_engine_error, SidereonEngineErrorFamily,
};
use serde_json::{json, Value};

/// Orbital decay estimate controls. Initialize with sidereon_decay_config_init.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonDecayConfig {
    /// Gravity model under drag, one of SidereonPropagationForceModel.
    pub force_model: u32,
    /// One of SidereonPropagationIntegrator.
    pub integrator: u32,
    /// Absolute tolerance.
    pub abs_tol: f64,
    /// Relative tolerance.
    /// Only Dormand-Prince 5(4) reads it. With Dormand-Prince 8(5,3), which the
    /// automatic choice runs, another value than the default is refused, and so is
    /// one of initial_step_s. RK4 reads no field but initial_step_s and max_steps.
    pub rel_tol: f64,
    /// Initial integration step in seconds.
    pub initial_step_s: f64,
    /// Minimum integration step in seconds.
    pub min_step_s: f64,
    /// Maximum integration step in seconds.
    pub max_step_s: f64,
    /// Maximum internal integrator steps.
    pub max_steps: u32,
    /// Whether mu_km3_s2 overrides the selected model.
    pub mu_km3_s2_enabled: bool,
    /// Optional gravitational parameter override, km^3/s^2.
    pub mu_km3_s2: f64,
    /// Validated drag parameters.
    pub drag: SidereonDragParameters,
    /// Reentry threshold altitude, km.
    pub reentry_altitude_km: f64,
    /// Coarse scan step, s.
    pub scan_step_s: f64,
    /// Bisection time tolerance, s.
    pub crossing_tolerance_s: f64,
    /// Maximum elapsed scan horizon, s.
    pub max_duration_s: f64,
    /// Maximum coarse scan samples.
    pub max_scan_samples: u32,
}

/// Result of a drag-decay estimate.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonDecayEstimate {
    /// Seconds from the initial epoch to reentry.
    pub time_to_decay_s: f64,
    /// State at reentry.
    pub reentry_state: SidereonCartesianState,
    /// Geodetic altitude at the reported state, km.
    pub reentry_altitude_km: f64,
}

/// Initialize decay-estimate controls with core defaults.
///
/// Safety: out_config must point to a SidereonDecayConfig.
#[no_mangle]
pub unsafe extern "C" fn sidereon_decay_config_init(
    out_config: *mut SidereonDecayConfig,
) -> SidereonStatus {
    ffi_boundary("sidereon_decay_config_init", SidereonStatus::Panic, || {
        let out = c_try!(require_out(
            out_config,
            "sidereon_decay_config_init",
            "out_config"
        ));
        *out = default_decay_config();
        SidereonStatus::Ok
    })
}

/// Estimate time to reentry using drag-perturbed numerical propagation.
///
/// Safety: initial and config must point to valid structs; out_estimate must
/// point to a SidereonDecayEstimate.
#[no_mangle]
pub unsafe extern "C" fn sidereon_estimate_decay(
    initial: *const SidereonCartesianState,
    config: *const SidereonDecayConfig,
    out_estimate: *mut SidereonDecayEstimate,
) -> SidereonStatus {
    const FN: &str = "sidereon_estimate_decay";
    engine_error_operation_boundary(FN, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_estimate, FN, "out_estimate"));
        *out = SidereonDecayEstimate {
            time_to_decay_s: 0.0,
            reentry_state: SidereonCartesianState {
                epoch_s: 0.0,
                position_km: [0.0; 3],
                velocity_km_s: [0.0; 3],
            },
            reentry_altitude_km: 0.0,
        };
        let initial = c_try!(require_ref(initial, FN, "initial"));
        let config = c_try!(require_ref(config, FN, "config"));
        let config = c_try!(decay_config_from_c(FN, config));
        match estimate_decay(cartesian_state_from_c(initial), &config) {
            Ok(value) => {
                *out = decay_estimate_to_c(value);
                SidereonStatus::Ok
            }
            Err(err) => map_decay_error(FN, err),
        }
    })
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_estimate_decay_with_space_weather_table(
    initial: *const SidereonCartesianState,
    config: *const SidereonDecayConfig,
    table: *const SidereonSpaceWeatherTable,
    out_estimate: *mut SidereonDecayEstimate,
) -> SidereonStatus {
    const FN: &str = "sidereon_estimate_decay_with_space_weather_table";
    engine_error_operation_boundary(FN, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_estimate, FN, "out_estimate"));
        *out = SidereonDecayEstimate {
            time_to_decay_s: 0.0,
            reentry_state: SidereonCartesianState {
                epoch_s: 0.0,
                position_km: [0.0; 3],
                velocity_km_s: [0.0; 3],
            },
            reentry_altitude_km: 0.0,
        };
        let initial = c_try!(require_ref(initial, FN, "initial"));
        let config = c_try!(require_ref(config, FN, "config"));
        let config = c_try!(decay_config_from_c(FN, config));
        let table = c_try!(require_ref(table, FN, "table"));
        let source = table.to_space_weather_source();
        match sidereon_core::astro::propagator::estimate_decay_with_source(
            cartesian_state_from_c(initial),
            &config,
            &source,
        ) {
            Ok(value) => {
                *out = decay_estimate_to_c(value);
                SidereonStatus::Ok
            }
            Err(err) => map_decay_error(FN, err),
        }
    })
}

/// Estimate the time to reentry using a parsed space-weather table under an
/// explicit `SidereonSpaceWeatherPolicy` (`SpaceWeatherSource::TableWithPolicy`).
/// Passing NULL for `policy` selects `SpaceWeatherPolicy::default()`.
///
/// Safety: `initial`, `config`, and `table` are live/readable; `policy` may be
/// NULL or readable; `out_estimate` points to disjoint writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_estimate_decay_with_space_weather_table_and_policy(
    initial: *const SidereonCartesianState,
    config: *const SidereonDecayConfig,
    table: *const SidereonSpaceWeatherTable,
    policy: *const SidereonSpaceWeatherPolicy,
    out_estimate: *mut SidereonDecayEstimate,
) -> SidereonStatus {
    const FN: &str = "sidereon_estimate_decay_with_space_weather_table_and_policy";
    engine_error_operation_boundary(FN, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_estimate, FN, "out_estimate"));
        c_try!(reject_output_overlaps_handle(
            FN,
            out,
            "out_estimate",
            initial,
            "initial",
        ));
        c_try!(reject_output_overlaps_handle(
            FN,
            out,
            "out_estimate",
            config,
            "config",
        ));
        c_try!(reject_output_overlaps_handle(
            FN,
            out,
            "out_estimate",
            table,
            "table",
        ));
        c_try!(reject_output_overlaps_handle(
            FN,
            out,
            "out_estimate",
            policy,
            "policy",
        ));
        *out = SidereonDecayEstimate {
            time_to_decay_s: 0.0,
            reentry_state: SidereonCartesianState {
                epoch_s: 0.0,
                position_km: [0.0; 3],
                velocity_km_s: [0.0; 3],
            },
            reentry_altitude_km: 0.0,
        };
        let initial = c_try!(require_ref(initial, FN, "initial"));
        let config = c_try!(require_ref(config, FN, "config"));
        let config = c_try!(decay_config_from_c(FN, config));
        let table = c_try!(require_ref(table, FN, "table"));
        let policy = crate::space_weather::space_weather_policy_from_c(policy);
        let source = SpaceWeatherSource::TableWithPolicy(table.inner.clone(), policy);
        match sidereon_core::astro::propagator::estimate_decay_with_source(
            cartesian_state_from_c(initial),
            &config,
            &source,
        ) {
            Ok(value) => {
                *out = decay_estimate_to_c(value);
                SidereonStatus::Ok
            }
            Err(err) => map_decay_error(FN, err),
        }
    })
}

/// The engine's decay configuration for the drag of the init function.
fn default_core_decay_config() -> DecayConfig {
    let drag = DragParameters::from_bc_factor_m2_kg(
        0.01,
        SpaceWeather::default(),
        DragForce::DEFAULT_REENTRY_ALTITUDE_KM,
    )
    .expect("default drag parameters are valid");
    DecayConfig::new(drag)
}

/// The force model of the decay estimate and of propagated close-approach
/// covariances unless the caller says otherwise.
pub(crate) fn default_low_orbit_force_model() -> u32 {
    propagation_force_model_to_c(default_core_decay_config().force_model) as u32
}

fn default_decay_config() -> SidereonDecayConfig {
    let core = default_core_decay_config();
    SidereonDecayConfig {
        force_model: propagation_force_model_to_c(core.force_model) as u32,
        integrator: SidereonPropagationIntegrator::Automatic as u32,
        abs_tol: core.options.abs_tol,
        rel_tol: core.options.rel_tol,
        initial_step_s: core.options.initial_step,
        min_step_s: core.options.min_step,
        max_step_s: core.options.max_step,
        max_steps: core.options.max_steps,
        mu_km3_s2_enabled: core.mu_km3_s2.is_some(),
        mu_km3_s2: core.mu_km3_s2.unwrap_or(MU_EARTH),
        drag: drag_parameters_to_c(core.drag),
        reentry_altitude_km: core.reentry_altitude_km,
        scan_step_s: core.scan_step_s,
        crossing_tolerance_s: core.crossing_tolerance_s,
        max_duration_s: core.max_duration_s,
        max_scan_samples: core.max_scan_samples,
    }
}

fn decay_config_from_c(
    fn_name: &str,
    config: &SidereonDecayConfig,
) -> Result<DecayConfig, SidereonStatus> {
    let drag = drag_parameters_from_c(fn_name, config.drag)?;
    let options = IntegratorOptions::default()
        .with_method(propagation_method(config.integrator))
        .with_abs_tol(config.abs_tol)
        .with_rel_tol(config.rel_tol)
        .with_initial_step(config.initial_step_s)
        .with_min_step(config.min_step_s)
        .with_max_step(config.max_step_s)
        .with_max_steps(config.max_steps)
        .with_dense_output(false);
    Ok(DecayConfig::new(drag)
        .with_force_model(propagation_force_model_from_c(fn_name, config.force_model)?)
        .with_mu_km3_s2(config.mu_km3_s2_enabled.then_some(config.mu_km3_s2))
        .with_integrator(propagation_integrator_from_c(fn_name, config.integrator)?)
        .with_options(options)
        .with_reentry_altitude_km(config.reentry_altitude_km)
        .with_scan_step_s(config.scan_step_s)
        .with_crossing_tolerance_s(config.crossing_tolerance_s)
        .with_max_duration_s(config.max_duration_s)
        .with_max_scan_samples(config.max_scan_samples))
}

fn decay_estimate_to_c(value: DecayEstimate) -> SidereonDecayEstimate {
    SidereonDecayEstimate {
        time_to_decay_s: value.time_to_decay_s,
        reentry_state: cartesian_state_to_c(&value.reentry_state),
        reentry_altitude_km: value.reentry_altitude_km,
    }
}

pub fn decay_node(kind: &str, fields: Value) -> Value {
    json!({
        "kind": kind,
        "fields": fields,
    })
}

pub fn decay_error_value(error: &DecayError) -> Value {
    match error {
        DecayError::Propagation(source) => decay_node(
            "propagation",
            json!({
                "cause": covariance_propagation_error_value(source),
            }),
        ),
        DecayError::InvalidConfig(field) => decay_node(
            "invalid_config",
            json!({
                "field": field,
                "reason": field,
            }),
        ),
        DecayError::NoDecayWithinHorizon { horizon_s } => decay_node(
            "no_decay_within_horizon",
            json!({
                "horizon_s": engine_f64(*horizon_s),
            }),
        ),
        DecayError::ScanBudgetExhausted { scanned_s, samples } => decay_node(
            "scan_budget_exhausted",
            json!({
                "scanned_s": engine_f64(*scanned_s),
                "samples": samples,
            }),
        ),
    }
}

pub fn map_decay_error(fn_name: &str, err: DecayError) -> SidereonStatus {
    record_engine_error(
        SidereonEngineErrorFamily::Decay,
        fn_name,
        decay_error_value(&err),
    );
    set_last_error(crate::covariance::refused_option_text(format!(
        "{fn_name}: {err}"
    )));
    if ut1_refusal(&err) {
        return SidereonStatus::Ut1OutsideCoverage;
    }
    match err {
        DecayError::InvalidConfig(_) => SidereonStatus::InvalidArgument,
        DecayError::Propagation(ref source) if crate::covariance::is_refused_option(source) => {
            SidereonStatus::InvalidArgument
        }
        DecayError::Propagation(_)
        | DecayError::NoDecayWithinHorizon { .. }
        | DecayError::ScanBudgetExhausted { .. } => SidereonStatus::Solve,
    }
}

/// Estimate the time to reentry with explicit Earth orientation and body ephemeris.
///
/// Safety: initial and config are readable. context is NULL or readable with
/// live handles. out is disjoint writable result storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_estimate_decay_with_context(
    initial: *const SidereonCartesianState,
    config: *const SidereonDecayConfig,

    context: *const SidereonPropagationContext,
    out: *mut SidereonDecayEstimate,
) -> SidereonStatus {
    const OP: &str = "sidereon_estimate_decay_with_context";
    clear_outputs!(
        [out],
        [initial, config, context],
        [crate::context_ranges(context)]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        let initial = c_try!(require_ref(initial, OP, "initial"));
        let config = c_try!(decay_config_from_c(
            OP,
            c_try!(require_ref(config, OP, "config"))
        ));

        let context =
            crate::force_models::force_context_from_c(context, PropagationContext::default());
        let value = c_try!(
            sidereon_core::astro::propagator::estimate_decay_with_context(
                cartesian_state_from_c(initial),
                &config,
                &context,
            )
            .map_err(|err| map_decay_error(OP, err))
        );
        out.write(decay_estimate_to_c(value));
        SidereonStatus::Ok
    })
}

/// Estimate the time to reentry with explicit Earth orientation and body ephemeris.
///
/// Safety: initial and config are readable. context is NULL or readable with
/// live handles. table is live. out is disjoint writable result storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_estimate_decay_with_source_and_context(
    initial: *const SidereonCartesianState,
    config: *const SidereonDecayConfig,
    table: *const SidereonSpaceWeatherTable,
    context: *const SidereonPropagationContext,
    out: *mut SidereonDecayEstimate,
) -> SidereonStatus {
    const OP: &str = "sidereon_estimate_decay_with_source_and_context";
    clear_outputs!(
        [out],
        [initial, config, table, context],
        [crate::context_ranges(context)]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        let initial = c_try!(require_ref(initial, OP, "initial"));
        let config = c_try!(decay_config_from_c(
            OP,
            c_try!(require_ref(config, OP, "config"))
        ));
        let table = c_try!(require_ref(table, OP, "table"));
        let source = table.to_space_weather_source();
        let context =
            crate::force_models::force_context_from_c(context, PropagationContext::default());
        let value = c_try!(
            sidereon_core::astro::propagator::estimate_decay_with_source_and_context(
                cartesian_state_from_c(initial),
                &config,
                &source,
                &context,
            )
            .map_err(|err| map_decay_error(OP, err))
        );
        out.write(decay_estimate_to_c(value));
        SidereonStatus::Ok
    })
}

/// Estimate the time to reentry with an explicit space-weather policy
/// (`SpaceWeatherSource::TableWithPolicy`), Earth orientation, and body
/// ephemeris. Passing NULL for `policy` selects `SpaceWeatherPolicy::default()`.
///
/// Safety: `initial`, `config`, and `table` are live/readable; `policy` and
/// `context` may be NULL or readable; `out` is disjoint writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_estimate_decay_with_source_policy_and_context(
    initial: *const SidereonCartesianState,
    config: *const SidereonDecayConfig,
    table: *const SidereonSpaceWeatherTable,
    policy: *const SidereonSpaceWeatherPolicy,
    context: *const SidereonPropagationContext,
    out: *mut SidereonDecayEstimate,
) -> SidereonStatus {
    const OP: &str = "sidereon_estimate_decay_with_source_policy_and_context";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        c_try!(reject_output_overlaps_handle(
            OP, out, "out", initial, "initial",
        ));
        c_try!(reject_output_overlaps_handle(
            OP, out, "out", config, "config",
        ));
        c_try!(reject_output_overlaps_handle(
            OP, out, "out", table, "table",
        ));
        c_try!(reject_output_overlaps_handle(
            OP, out, "out", policy, "policy",
        ));
        c_try!(reject_output_overlaps_handle(
            OP, out, "out", context, "context",
        ));
        *out = SidereonDecayEstimate {
            time_to_decay_s: 0.0,
            reentry_state: SidereonCartesianState {
                epoch_s: 0.0,
                position_km: [0.0; 3],
                velocity_km_s: [0.0; 3],
            },
            reentry_altitude_km: 0.0,
        };
        let initial = c_try!(require_ref(initial, OP, "initial"));
        let config = c_try!(decay_config_from_c(
            OP,
            c_try!(require_ref(config, OP, "config"))
        ));
        let table = c_try!(require_ref(table, OP, "table"));
        let policy = crate::space_weather::space_weather_policy_from_c(policy);
        let source = SpaceWeatherSource::TableWithPolicy(table.inner.clone(), policy);
        let context =
            crate::force_models::force_context_from_c(context, PropagationContext::default());
        let value = c_try!(
            sidereon_core::astro::propagator::estimate_decay_with_source_and_context(
                cartesian_state_from_c(initial),
                &config,
                &source,
                &context,
            )
            .map_err(|err| map_decay_error(OP, err))
        );
        out.write(decay_estimate_to_c(value));
        SidereonStatus::Ok
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine_error::{
        clear_engine_error, sidereon_last_engine_error_info, sidereon_last_engine_error_payload,
        SidereonEngineErrorInfo,
    };
    use sidereon_core::astro::error::PropagationError;
    use sidereon_core::astro::forces::drag::DragParameters;
    use sidereon_core::astro::forces::SpaceWeather;
    use std::ptr;

    #[test]
    fn table_driven_decay_error_mapping() {
        clear_engine_error();

        let cases: Vec<(DecayError, &'static str, SidereonStatus)> = vec![
            (
                DecayError::Propagation(PropagationError::NumericalFailure(
                    "underflow".to_string(),
                )),
                "propagation",
                SidereonStatus::Solve,
            ),
            (
                DecayError::Propagation(PropagationError::InvalidInput("bad state".to_string())),
                "propagation",
                SidereonStatus::Solve,
            ),
            (
                DecayError::Propagation(PropagationError::Ut1OutsideCoverage(
                    sidereon_core::astro::time::DegradeReason::AfterCoverage,
                )),
                "propagation",
                SidereonStatus::Ut1OutsideCoverage,
            ),
            (
                DecayError::InvalidConfig("scan_step_s"),
                "invalid_config",
                SidereonStatus::InvalidArgument,
            ),
            (
                DecayError::NoDecayWithinHorizon { horizon_s: 7200.0 },
                "no_decay_within_horizon",
                SidereonStatus::Solve,
            ),
            (
                DecayError::ScanBudgetExhausted {
                    scanned_s: 1800.0,
                    samples: 30,
                },
                "scan_budget_exhausted",
                SidereonStatus::Solve,
            ),
        ];

        for (err, expected_kind, expected_status) in cases {
            let val = decay_error_value(&err);
            assert_eq!(val["kind"], json!(expected_kind));
            match &err {
                DecayError::Propagation(source) => {
                    assert_eq!(
                        val["fields"]["cause"],
                        crate::covariance::covariance_propagation_error_value(source)
                    );
                }
                DecayError::InvalidConfig(field) => {
                    assert_eq!(val["fields"]["field"], json!(field));
                    assert_eq!(val["fields"]["reason"], json!(field));
                }
                DecayError::NoDecayWithinHorizon { horizon_s } => {
                    assert_eq!(val["fields"]["horizon_s"]["decimal"], json!("7200"));
                    assert_eq!(
                        val["fields"]["horizon_s"]["bits_hex"],
                        json!(format!("{:016x}", horizon_s.to_bits()))
                    );
                }
                DecayError::ScanBudgetExhausted { scanned_s, samples } => {
                    assert_eq!(val["fields"]["scanned_s"]["decimal"], json!("1800"));
                    assert_eq!(
                        val["fields"]["scanned_s"]["bits_hex"],
                        json!(format!("{:016x}", scanned_s.to_bits()))
                    );
                    assert_eq!(val["fields"]["samples"], json!(samples));
                }
            }

            let status = map_decay_error("test_decay_op", err);
            assert_eq!(status, expected_status);

            let mut info = SidereonEngineErrorInfo {
                family: SidereonEngineErrorFamily::None,
                payload_len: 0,
            };
            assert_eq!(
                unsafe { sidereon_last_engine_error_info(&mut info) },
                SidereonStatus::Ok
            );
            assert_eq!(info.family, SidereonEngineErrorFamily::Decay);
            assert!(info.payload_len > 0);
            clear_engine_error();
        }
    }

    fn assert_retained_error(expected_family: SidereonEngineErrorFamily, expected_payload: &[u8]) {
        let mut info = SidereonEngineErrorInfo {
            family: SidereonEngineErrorFamily::None,
            payload_len: 0,
        };
        assert_eq!(
            unsafe { sidereon_last_engine_error_info(&mut info) },
            SidereonStatus::Ok
        );
        assert_eq!(info.family, expected_family);
        assert_eq!(info.payload_len, expected_payload.len());
        let mut buf = vec![0u8; expected_payload.len()];
        let mut written = 0usize;
        let mut required = 0usize;
        assert_eq!(
            unsafe {
                sidereon_last_engine_error_payload(
                    buf.as_mut_ptr(),
                    buf.len(),
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(written, expected_payload.len());
        assert_eq!(required, expected_payload.len());
        assert_eq!(buf, expected_payload);
    }

    #[test]
    fn decay_estimation_real_public_refusal_and_valid_control() {
        clear_engine_error();

        let config = SidereonDecayConfig {
            force_model: SidereonPropagationForceModel::TwoBodyJ2 as u32,
            integrator: SidereonPropagationIntegrator::Dp54 as u32,
            abs_tol: 1e-8,
            rel_tol: 1e-8,
            initial_step_s: 60.0,
            min_step_s: 0.1,
            max_step_s: 120.0,
            max_steps: 1000,
            mu_km3_s2_enabled: false,
            mu_km3_s2: MU_EARTH,
            drag: drag_parameters_to_c(
                DragParameters::from_bc_factor_m2_kg(
                    0.01,
                    SpaceWeather::default(),
                    DragForce::DEFAULT_REENTRY_ALTITUDE_KM,
                )
                .unwrap(),
            ),
            reentry_altitude_km: 100.0,
            scan_step_s: 60.0,
            crossing_tolerance_s: 1.0,
            max_duration_s: 86400.0,
            max_scan_samples: 1000,
        };

        // 1. Valid control: initial state at radius 6400 km (altitude ~21.8 km <= reentry 100 km)
        // Returns immediately with 0s to decay, no propagation needed
        let initial_low = SidereonCartesianState {
            epoch_s: 0.0,
            position_km: [6400.0, 0.0, 0.0],
            velocity_km_s: [0.0, 7.5, 0.0],
        };
        let mut estimate = SidereonDecayEstimate {
            time_to_decay_s: -1.0,
            reentry_state: initial_low,
            reentry_altitude_km: -1.0,
        };
        let status = unsafe { sidereon_estimate_decay(&initial_low, &config, &mut estimate) };
        assert_eq!(status, SidereonStatus::Ok);
        assert_eq!(estimate.time_to_decay_s, 0.0);

        let mut info = SidereonEngineErrorInfo {
            family: SidereonEngineErrorFamily::Decay,
            payload_len: 999,
        };
        assert_eq!(
            unsafe { sidereon_last_engine_error_info(&mut info) },
            SidereonStatus::Ok
        );
        assert_eq!(info.family, SidereonEngineErrorFamily::None);
        assert_eq!(info.payload_len, 0);

        // 2. Real bounded public refusal: invalid config (scan_step_s <= 0)
        let mut bad_config = config;
        bad_config.scan_step_s = -10.0;
        let status = unsafe { sidereon_estimate_decay(&initial_low, &bad_config, &mut estimate) };
        assert_eq!(status, SidereonStatus::InvalidArgument);

        assert_eq!(
            unsafe { sidereon_last_engine_error_info(&mut info) },
            SidereonStatus::Ok
        );
        assert_eq!(info.family, SidereonEngineErrorFamily::Decay);
        assert!(info.payload_len > 0);
        let expected_len = info.payload_len;

        // Two-pass payload retrieval: Pass 1 query length
        let mut payload_written = 999usize;
        let mut payload_required = 0usize;
        assert_eq!(
            unsafe {
                sidereon_last_engine_error_payload(
                    ptr::null_mut(),
                    0,
                    &mut payload_written,
                    &mut payload_required,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(payload_written, 0);
        assert_eq!(payload_required, expected_len);

        // Short-buffer check: InvalidArgument, 0 written, required set, no copy
        let mut short_buf = vec![0u8; expected_len - 1];
        assert_eq!(
            unsafe {
                sidereon_last_engine_error_payload(
                    short_buf.as_mut_ptr(),
                    short_buf.len(),
                    &mut payload_written,
                    &mut payload_required,
                )
            },
            SidereonStatus::InvalidArgument
        );
        assert_eq!(payload_written, 0);
        assert_eq!(payload_required, expected_len);

        // Pass 2: full exact buffer retrieval
        let mut payload_buf = vec![0u8; expected_len];
        assert_eq!(
            unsafe {
                sidereon_last_engine_error_payload(
                    payload_buf.as_mut_ptr(),
                    payload_buf.len(),
                    &mut payload_written,
                    &mut payload_required,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(payload_written, expected_len);
        assert_eq!(payload_required, expected_len);

        let parsed: serde_json::Value =
            serde_json::from_slice(&payload_buf).expect("valid JSON payload");
        assert_eq!(parsed["schema_version"], 1);
        assert_eq!(parsed["family"], "decay");
        assert_eq!(parsed["operation"], "sidereon_estimate_decay");
        assert_eq!(parsed["error"]["kind"], "invalid_config");
        assert_eq!(parsed["error"]["fields"]["field"], "scan_step_s");

        // 3. Real bounded public refusal: NoDecayWithinHorizon
        let initial_high = SidereonCartesianState {
            epoch_s: 0.0,
            position_km: [7000.0, 0.0, 0.0],
            velocity_km_s: [0.0, 7.5, 0.0],
        };
        let mut horizon_config = config;
        horizon_config.max_duration_s = 1.0;
        horizon_config.scan_step_s = 2.0;
        let status =
            unsafe { sidereon_estimate_decay(&initial_high, &horizon_config, &mut estimate) };
        assert_eq!(status, SidereonStatus::Solve);

        assert_eq!(
            unsafe { sidereon_last_engine_error_info(&mut info) },
            SidereonStatus::Ok
        );
        assert_eq!(info.family, SidereonEngineErrorFamily::Decay);
        let mut horizon_buf = vec![0u8; info.payload_len];
        assert_eq!(
            unsafe {
                sidereon_last_engine_error_payload(
                    horizon_buf.as_mut_ptr(),
                    horizon_buf.len(),
                    &mut payload_written,
                    &mut payload_required,
                )
            },
            SidereonStatus::Ok
        );
        let horizon_parsed: serde_json::Value =
            serde_json::from_slice(&horizon_buf).expect("valid JSON payload");
        assert_eq!(horizon_parsed["error"]["kind"], "no_decay_within_horizon");
        assert_eq!(
            horizon_parsed["error"]["fields"]["horizon_s"]["decimal"],
            json!("1")
        );

        // 4. Real bounded public refusal: ScanBudgetExhausted
        let mut budget_config = config;
        budget_config.max_duration_s = 100.0;
        budget_config.scan_step_s = 1.0;
        budget_config.max_scan_samples = 1;
        let status =
            unsafe { sidereon_estimate_decay(&initial_high, &budget_config, &mut estimate) };
        assert_eq!(status, SidereonStatus::Solve);

        assert_eq!(
            unsafe { sidereon_last_engine_error_info(&mut info) },
            SidereonStatus::Ok
        );
        assert_eq!(info.family, SidereonEngineErrorFamily::Decay);
        let mut budget_buf = vec![0u8; info.payload_len];
        assert_eq!(
            unsafe {
                sidereon_last_engine_error_payload(
                    budget_buf.as_mut_ptr(),
                    budget_buf.len(),
                    &mut payload_written,
                    &mut payload_required,
                )
            },
            SidereonStatus::Ok
        );
        let budget_parsed: serde_json::Value =
            serde_json::from_slice(&budget_buf).expect("valid JSON payload");
        assert_eq!(budget_parsed["error"]["kind"], "scan_budget_exhausted");
        assert_eq!(budget_parsed["error"]["fields"]["samples"], json!(1));

        // 5. Early-null reset
        let status = unsafe { sidereon_estimate_decay(&initial_low, &config, ptr::null_mut()) };
        assert_eq!(status, SidereonStatus::NullPointer);
        assert_eq!(
            unsafe { sidereon_last_engine_error_info(&mut info) },
            SidereonStatus::Ok
        );
        assert_eq!(info.family, SidereonEngineErrorFamily::None);
        assert_eq!(info.payload_len, 0);

        // 6. Active error retained through sidereon_decay_config_init
        let _ = unsafe { sidereon_estimate_decay(&initial_low, &bad_config, &mut estimate) };
        assert_eq!(
            unsafe { sidereon_last_engine_error_info(&mut info) },
            SidereonStatus::Ok
        );
        assert_eq!(info.family, SidereonEngineErrorFamily::Decay);

        let mut init_cfg: SidereonDecayConfig = unsafe { std::mem::zeroed() };
        assert_eq!(
            unsafe { sidereon_decay_config_init(&mut init_cfg) },
            SidereonStatus::Ok
        );
        assert_retained_error(SidereonEngineErrorFamily::Decay, &payload_buf);

        // 7. Successful-producer invalidation: seeded refusal cleared by short valid producer
        let status = unsafe { sidereon_estimate_decay(&initial_low, &config, &mut estimate) };
        assert_eq!(status, SidereonStatus::Ok);
        assert_eq!(estimate.time_to_decay_s, 0.0);
        assert_eq!(
            unsafe { sidereon_last_engine_error_info(&mut info) },
            SidereonStatus::Ok
        );
        assert_eq!(info.family, SidereonEngineErrorFamily::None);
        assert_eq!(info.payload_len, 0);

        clear_engine_error();
    }

    #[test]
    fn decay_table_with_policy_matches_engine_bitwise() {
        use crate::space_weather::{
            sidereon_space_weather_policy_lenient, sidereon_space_weather_table_free,
            sidereon_space_weather_table_parse_csv, sidereon_space_weather_table_with_policy,
        };
        use sidereon_core::astro::space_weather::{parse_csv, SpaceWeatherPolicy};
        use sidereon_core::astro::time::civil::j2000_seconds;

        const MONTHLY_CSV: &str = "DATE,BSRN,ND,KP1,KP2,KP3,KP4,KP5,KP6,KP7,KP8,KP_SUM,AP1,AP2,AP3,AP4,AP5,AP6,AP7,AP8,AP_AVG,CP,C9,ISN,F10.7_OBS,F10.7_ADJ,F10.7_DATA_TYPE,F10.7_OBS_CENTER81,F10.7_OBS_LAST81,F10.7_ADJ_CENTER81,F10.7_ADJ_LAST81\n\
            2024-05-09,2556,1,23,27,30,33,40,50,47,37,287,9,12,15,18,27,48,39,22,24,1.2,5,120,165.1,162.0,OBS,150.1,149.8,147.0,146.6\n\
            2024-05-10,2556,2,40,50,60,70,67,57,47,37,428,27,48,80,132,111,67,39,22,66,1.8,7,121,190.2,187.1,OBS,151.2,150.9,148.0,147.6\n\
            2024-05-11,2556,3,33,30,27,23,20,17,13,10,173,18,15,12,9,7,6,5,4,10,0.8,3,119,176.3,173.0,OBS,152.3,151.1,149.0,148.2\n\
            2024-06-01,2557,24,,,,,,,,,,,,,,,,,,,,,118,171.0,168.0,PRM,153.0,152.0,150.0,149.0\n";

        let core_table = Arc::new(parse_csv(MONTHLY_CSV).expect("valid CSV").value);
        let epoch_s = j2000_seconds(2024, 6, 15, 12, 0, 0.0);
        // Low perigee / very high drag area-to-mass so decay finishes within minutes.
        let initial = SidereonCartesianState {
            epoch_s,
            position_km: [6500.0, 0.0, 0.0],
            velocity_km_s: [0.0, 7.6, 0.0],
        };
        let drag = DragParameters::from_bc_factor_m2_kg(0.5, SpaceWeather::default(), 100.0)
            .expect("valid drag");
        let core_cfg = DecayConfig::new(drag)
            .with_force_model(sidereon_core::astro::propagator::PropagationForceModel::TwoBodyJ2)
            .with_scan_step_s(30.0)
            .with_max_duration_s(86_400.0);
        let core_source =
            SpaceWeatherSource::TableWithPolicy(core_table, SpaceWeatherPolicy::lenient());
        let expected = sidereon_core::astro::propagator::estimate_decay_with_source(
            cartesian_state_from_c(&initial),
            &core_cfg,
            &core_source,
        )
        .expect("core lenient decay");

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

            let mut cfg: SidereonDecayConfig = std::mem::zeroed();
            assert_eq!(sidereon_decay_config_init(&mut cfg), SidereonStatus::Ok);
            cfg.force_model = SidereonPropagationForceModel::TwoBodyJ2 as u32;
            cfg.drag = drag_parameters_to_c(drag);
            cfg.scan_step_s = 30.0;
            cfg.max_duration_s = 86_400.0;

            // Strict table refuses monthly-predicted epoch.
            let mut est: SidereonDecayEstimate = std::mem::zeroed();
            assert_eq!(
                sidereon_estimate_decay_with_space_weather_table(
                    &initial,
                    &cfg,
                    strict_table,
                    &mut est,
                ),
                SidereonStatus::Solve
            );
            let mut info = SidereonEngineErrorInfo {
                family: SidereonEngineErrorFamily::None,
                payload_len: 0,
            };
            assert_eq!(
                sidereon_last_engine_error_info(&mut info),
                SidereonStatus::Ok
            );
            assert_eq!(info.family, SidereonEngineErrorFamily::Decay);

            // All four lenient pathways match sidereon-core bit for bit.
            for mode in 0..4 {
                est = std::mem::zeroed();
                let status = match mode {
                    0 => sidereon_estimate_decay_with_space_weather_table(
                        &initial,
                        &cfg,
                        lenient_table,
                        &mut est,
                    ),
                    1 => sidereon_estimate_decay_with_space_weather_table_and_policy(
                        &initial,
                        &cfg,
                        strict_table,
                        &lenient_policy,
                        &mut est,
                    ),
                    2 => sidereon_estimate_decay_with_source_and_context(
                        &initial,
                        &cfg,
                        lenient_table,
                        ptr::null(),
                        &mut est,
                    ),
                    _ => sidereon_estimate_decay_with_source_policy_and_context(
                        &initial,
                        &cfg,
                        strict_table,
                        &lenient_policy,
                        ptr::null(),
                        &mut est,
                    ),
                };
                assert_eq!(status, SidereonStatus::Ok);
                assert_eq!(
                    est.time_to_decay_s.to_bits(),
                    expected.time_to_decay_s.to_bits()
                );
                assert_eq!(
                    est.reentry_altitude_km.to_bits(),
                    expected.reentry_altitude_km.to_bits()
                );
                assert_eq!(
                    est.reentry_state.epoch_s.to_bits(),
                    expected.reentry_state.epoch_tdb_seconds.to_bits()
                );
                for idx in 0..3 {
                    assert_eq!(
                        est.reentry_state.position_km[idx].to_bits(),
                        expected.reentry_state.position_km[idx].to_bits()
                    );
                    assert_eq!(
                        est.reentry_state.velocity_km_s[idx].to_bits(),
                        expected.reentry_state.velocity_km_s[idx].to_bits()
                    );
                }
            }

            sidereon_space_weather_table_free(lenient_table);
            sidereon_space_weather_table_free(strict_table);
        }
    }
}
