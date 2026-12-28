use super::*;
use crate::engine_error::{
    degrade_reason_name, engine_error_operation_boundary, engine_f64, record_engine_error,
    SidereonEngineErrorFamily,
};
use crate::orbit::rtn_frame_error_value;
use crate::reduced::solve_error_value;
use serde_json::{json, Value};

fn orbit_fit_node(kind: &str, fields: Value) -> Value {
    json!({
        "kind": kind,
        "fields": fields,
    })
}

fn observability_tier_name(
    tier: sidereon_core::geometry_quality::ObservabilityTier,
) -> &'static str {
    use sidereon_core::geometry_quality::ObservabilityTier as T;
    match tier {
        T::RankDeficient => "rank_deficient",
        T::ZeroRedundancy => "zero_redundancy",
        T::Weak => "weak",
        T::Nominal => "nominal",
    }
}

fn validity_mode_name(mode: sidereon_core::astro::time::ValidityMode) -> &'static str {
    match mode {
        sidereon_core::astro::time::ValidityMode::Strict => "strict",
        sidereon_core::astro::time::ValidityMode::Permissive => "permissive",
    }
}

fn ut1_provider_role_name(role: sidereon_core::ephemeris::Ut1ProviderRole) -> &'static str {
    match role {
        sidereon_core::ephemeris::Ut1ProviderRole::Orientation => "orientation",
        sidereon_core::ephemeris::Ut1ProviderRole::Propagation => "propagation",
    }
}

pub(crate) fn geometry_quality_value(
    quality: &sidereon_core::geometry_quality::GeometryQuality,
) -> Value {
    json!({
        "tier": observability_tier_name(quality.tier),
        "redundancy": quality.redundancy,
        "rank": quality.rank,
        "condition_number": engine_f64(quality.condition_number),
        "gdop": engine_f64(quality.gdop),
        "raim_checkable": quality.raim_checkable,
        "covariance_validated": quality.covariance_validated,
    })
}

pub(crate) fn frame_transform_error_value(
    error: &sidereon_core::astro::frames::transforms::FrameTransformError,
) -> Value {
    use sidereon_core::astro::frames::transforms::FrameTransformError as E;
    match error {
        E::InvalidInput { field, reason } => orbit_fit_node(
            "invalid_input",
            json!({
                "field": field,
                "reason": reason,
            }),
        ),
        E::Ut1OutsideCoverage { reason } => orbit_fit_node(
            "ut1_outside_coverage",
            json!({
                "reason": degrade_reason_name(*reason),
            }),
        ),
    }
}

pub(crate) fn propagation_error_value(
    error: &sidereon_core::astro::error::PropagationError,
) -> Value {
    use sidereon_core::astro::error::PropagationError as E;
    match error {
        E::InvalidInput(message) => orbit_fit_node(
            "invalid_input",
            json!({
                "message": message,
            }),
        ),
        E::NumericalFailure(message) => orbit_fit_node(
            "numerical_failure",
            json!({
                "message": message,
            }),
        ),
        E::MaxStepsExceeded => orbit_fit_node("max_steps_exceeded", json!({})),
        E::EventFailure(message) => orbit_fit_node(
            "event_failure",
            json!({
                "message": message,
            }),
        ),
        E::ForceModelFailure(message) => orbit_fit_node(
            "force_model_failure",
            json!({
                "message": message,
            }),
        ),
        E::Ut1OutsideCoverage(reason) => orbit_fit_node(
            "ut1_outside_coverage",
            json!({
                "reason": degrade_reason_name(*reason),
            }),
        ),
    }
}

pub(crate) fn orbit_fit_error_value(error: &sidereon_core::ephemeris::OrbitFitError) -> Value {
    use sidereon_core::ephemeris::OrbitFitError as E;
    match error {
        E::EmptySelection => orbit_fit_node("empty_selection", json!({})),
        E::InvalidOption { field, reason } => orbit_fit_node(
            "invalid_option",
            json!({
                "field": field,
                "reason": reason,
            }),
        ),
        E::TooFewSamples {
            satellite,
            got,
            required,
        } => orbit_fit_node(
            "too_few_samples",
            json!({
                "satellite": satellite.to_string(),
                "got": got,
                "required": required,
            }),
        ),
        E::NonMonotonicEpochs { satellite } => orbit_fit_node(
            "non_monotonic_epochs",
            json!({
                "satellite": satellite.to_string(),
            }),
        ),
        E::MixedTimeScales => orbit_fit_node("mixed_time_scales", json!({})),
        E::InvalidEpoch { satellite, reason } => orbit_fit_node(
            "invalid_epoch",
            json!({
                "satellite": satellite.to_string(),
                "reason": reason,
            }),
        ),
        E::InvalidObservation { satellite, reason } => orbit_fit_node(
            "invalid_observation",
            json!({
                "satellite": satellite.to_string(),
                "reason": reason,
            }),
        ),
        E::Frame { satellite, source } => orbit_fit_node(
            "frame",
            json!({
                "satellite": satellite.to_string(),
                "cause": frame_transform_error_value(source),
            }),
        ),
        E::Propagation { satellite, source } => orbit_fit_node(
            "propagation",
            json!({
                "satellite": satellite.to_string(),
                "cause": propagation_error_value(source),
            }),
        ),
        E::LeastSquares { satellite, source } => orbit_fit_node(
            "least_squares",
            json!({
                "satellite": satellite.to_string(),
                "cause": solve_error_value(source),
            }),
        ),
        E::SingularGeometry {
            satellite,
            geometry_quality,
        } => orbit_fit_node(
            "singular_geometry",
            json!({
                "satellite": satellite.to_string(),
                "geometry_quality": geometry_quality_value(geometry_quality),
            }),
        ),
        E::DidNotConverge {
            satellite,
            iterations,
        } => orbit_fit_node(
            "did_not_converge",
            json!({
                "satellite": satellite.to_string(),
                "iterations": iterations,
            }),
        ),
        E::Ut1OutsideCoverage(reason) => orbit_fit_node(
            "ut1_outside_coverage",
            json!({
                "reason": degrade_reason_name(*reason),
            }),
        ),
        E::Ut1ValidityMismatch {
            fit,
            provider,
            provider_mode,
        } => orbit_fit_node(
            "ut1_validity_mismatch",
            json!({
                "fit": validity_mode_name(*fit),
                "provider": ut1_provider_role_name(*provider),
                "provider_mode": validity_mode_name(*provider_mode),
            }),
        ),
        E::RtnFrame { satellite, reason } => orbit_fit_node(
            "rtn_frame",
            json!({
                "satellite": satellite.to_string(),
                "cause": rtn_frame_error_value(reason),
            }),
        ),
    }
}

/// The payload of refused orbit-fit options: the node [`orbit_fit_error_value`]
/// gives the same refusal, without a satellite.
pub(crate) fn orbit_fit_options_error_value(
    error: &sidereon_core::ephemeris::OrbitFitOptionsError,
) -> Value {
    use sidereon_core::ephemeris::OrbitFitOptionsError as E;
    match error {
        E::InvalidOption { field, reason } => orbit_fit_node(
            "invalid_option",
            json!({
                "field": field,
                "reason": reason,
            }),
        ),
        E::Ut1ValidityMismatch {
            fit,
            provider,
            provider_mode,
        } => orbit_fit_node(
            "ut1_validity_mismatch",
            json!({
                "fit": validity_mode_name(*fit),
                "provider": ut1_provider_role_name(*provider),
                "provider_mode": validity_mode_name(*provider_mode),
            }),
        ),
        E::Propagation(source) => orbit_fit_node(
            "propagation",
            json!({
                "cause": propagation_error_value(source),
            }),
        ),
        E::LeastSquares(source) => orbit_fit_node(
            "least_squares",
            json!({
                "cause": solve_error_value(source),
            }),
        ),
        E::DidNotConverge { iterations } => orbit_fit_node(
            "did_not_converge",
            json!({
                "iterations": iterations,
            }),
        ),
        other => orbit_fit_node(
            "unknown",
            json!({
                "message": other.to_string(),
            }),
        ),
    }
}

/// Covariance state for a fitted orbit.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonOrbitFitCovarianceKind {
    /// A finite covariance matrix is present.
    Estimated = 0,
    /// The arc has no positive residual degrees of freedom.
    Unbounded = 1,
}

/// Fitted initial-state covariance for [x, y, z, vx, vy, vz].
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonOrbitFitCovariance {
    /// Covariance tag, as SidereonOrbitFitCovarianceKind.
    pub kind: u32,
    /// Row-major 6x6 covariance when kind is Estimated.
    pub matrix: [f64; 36],
}

/// Initial-state fit result for one satellite.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonOrbitFitSolution {
    /// Satellite fitted by this solution.
    pub satellite: SidereonSatelliteToken,
    /// Estimated inertial initial state.
    pub initial_state: SidereonCartesianState,
    /// Fitted state covariance tag and matrix.
    pub covariance: SidereonOrbitFitCovariance,
    /// Singular-value geometry diagnostics.
    pub geometry_quality: SidereonGeometryQuality,
    /// Three-dimensional RMS residual of the seeded state, meters.
    pub seed_rms_3d_m: f64,
    /// Three-dimensional RMS residual of the fitted state, meters.
    pub fit_rms_3d_m: f64,
    /// Accepted nonlinear least-squares iterations.
    pub iterations: usize,
}

/// Arc span covered by a residual ledger.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonOrbitArcSpan {
    /// Time scale shared by residual epochs, as SidereonTimeScale.
    pub time_scale: u32,
    /// First residual epoch, seconds since J2000 in time_scale.
    pub start_j2000_s: f64,
    /// Last residual epoch, seconds since J2000 in time_scale.
    pub end_j2000_s: f64,
    /// Arc duration, seconds.
    pub duration_s: f64,
}

/// RTN residual RMS summary.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonOrbitResidualStats {
    /// Radial RMS residual, meters.
    pub radial_rms_m: f64,
    /// Along-track RMS residual, meters.
    pub along_rms_m: f64,
    /// Cross-track RMS residual, meters.
    pub cross_rms_m: f64,
    /// Three-dimensional RMS residual, meters.
    pub rms_3d_m: f64,
    /// Number of residual epochs.
    pub n: usize,
    /// Whether n is below the configured ledger minimum.
    pub low_sample_count: bool,
}

/// Per-satellite residual ledger entry.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonOrbitSatelliteResidualEntry {
    /// Satellite for this ledger entry.
    pub satellite: SidereonSatelliteToken,
    /// Residual statistics.
    pub stats: SidereonOrbitResidualStats,
}

/// Per-constellation residual ledger entry.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonOrbitConstellationResidualEntry {
    /// GNSS system for this ledger entry.
    pub system: u32,
    /// Residual statistics.
    pub stats: SidereonOrbitResidualStats,
}

/// Least-squares estimator for a state-only precise-orbit fit.
#[repr(C)]
#[non_exhaustive]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SidereonOrbitFitEstimator {
    /// Try normalized QR and use trust region if it fails. Non-default
    /// trust-region stopping tolerances or linear solver select trust region directly.
    #[default]
    Auto = 0,
    /// Normalized Gauss–Newton iteration with six Cartesian drivers.
    /// Returns an error if the fit fails.
    NormalizedQr = 1,
    /// Levenberg-damped solver with a finite-difference Jacobian.
    TrustRegion = 2,
}

/// Return the core default precise-orbit fit estimator.
#[no_mangle]
pub extern "C" fn sidereon_orbit_fit_estimator_default() -> SidereonOrbitFitEstimator {
    match sidereon_core::orbit_determination::OrbitFitEstimator::default() {
        sidereon_core::orbit_determination::OrbitFitEstimator::Auto => {
            SidereonOrbitFitEstimator::Auto
        }
        sidereon_core::orbit_determination::OrbitFitEstimator::NormalizedQr => {
            SidereonOrbitFitEstimator::NormalizedQr
        }
        sidereon_core::orbit_determination::OrbitFitEstimator::TrustRegion => {
            SidereonOrbitFitEstimator::TrustRegion
        }
        _ => SidereonOrbitFitEstimator::Auto,
    }
}

/// Dense subproblem solver used by trust-region least squares.
#[repr(C)]
#[non_exhaustive]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SidereonTrustRegionSolve {
    /// Dense LU factorization.
    #[default]
    NalgebraLu = 0,
    /// Deterministic fixed-order Gaussian elimination with partial pivoting.
    OwnedGaussianFirstTie = 1,
}

/// Return the core default trust-region linear solver.
#[no_mangle]
pub extern "C" fn sidereon_trust_region_solve_default() -> SidereonTrustRegionSolve {
    match sidereon_core::astro::math::least_squares::TrustRegionSolve::default() {
        sidereon_core::astro::math::least_squares::TrustRegionSolve::NalgebraLu => {
            SidereonTrustRegionSolve::NalgebraLu
        }
        sidereon_core::astro::math::least_squares::TrustRegionSolve::OwnedGaussianFirstTie => {
            SidereonTrustRegionSolve::OwnedGaussianFirstTie
        }
    }
}

fn orbit_fit_estimator_from_c(
    fn_name: &str,
    code: u32,
) -> Result<sidereon_core::orbit_determination::OrbitFitEstimator, SidereonStatus> {
    match code {
        x if x == SidereonOrbitFitEstimator::Auto as u32 => {
            Ok(sidereon_core::orbit_determination::OrbitFitEstimator::Auto)
        }
        x if x == SidereonOrbitFitEstimator::NormalizedQr as u32 => {
            Ok(sidereon_core::orbit_determination::OrbitFitEstimator::NormalizedQr)
        }
        x if x == SidereonOrbitFitEstimator::TrustRegion as u32 => {
            Ok(sidereon_core::orbit_determination::OrbitFitEstimator::TrustRegion)
        }
        other => {
            set_last_error(format!("{fn_name}: invalid orbit-fit estimator {other}"));
            Err(SidereonStatus::InvalidArgument)
        }
    }
}

fn orbit_fit_estimator_to_c(value: sidereon_core::orbit_determination::OrbitFitEstimator) -> u32 {
    match value {
        sidereon_core::orbit_determination::OrbitFitEstimator::Auto => {
            SidereonOrbitFitEstimator::Auto as u32
        }
        sidereon_core::orbit_determination::OrbitFitEstimator::NormalizedQr => {
            SidereonOrbitFitEstimator::NormalizedQr as u32
        }
        sidereon_core::orbit_determination::OrbitFitEstimator::TrustRegion => {
            SidereonOrbitFitEstimator::TrustRegion as u32
        }
        _ => SidereonOrbitFitEstimator::Auto as u32,
    }
}

fn trust_region_solve_from_c(
    fn_name: &str,
    code: u32,
) -> Result<sidereon_core::astro::math::least_squares::TrustRegionSolve, SidereonStatus> {
    match code {
        x if x == SidereonTrustRegionSolve::NalgebraLu as u32 => {
            Ok(sidereon_core::astro::math::least_squares::TrustRegionSolve::NalgebraLu)
        }
        x if x == SidereonTrustRegionSolve::OwnedGaussianFirstTie as u32 => {
            Ok(sidereon_core::astro::math::least_squares::TrustRegionSolve::OwnedGaussianFirstTie)
        }
        other => {
            set_last_error(format!(
                "{fn_name}: invalid trust-region linear solver {other}"
            ));
            Err(SidereonStatus::InvalidArgument)
        }
    }
}

fn trust_region_solve_to_c(
    value: sidereon_core::astro::math::least_squares::TrustRegionSolve,
) -> u32 {
    match value {
        sidereon_core::astro::math::least_squares::TrustRegionSolve::NalgebraLu => {
            SidereonTrustRegionSolve::NalgebraLu as u32
        }
        sidereon_core::astro::math::least_squares::TrustRegionSolve::OwnedGaussianFirstTie => {
            SidereonTrustRegionSolve::OwnedGaussianFirstTie as u32
        }
    }
}

/// Options controlling a precise-orbit fit. For estimator, linear-solve,
/// explicit integration method, and `geometry_thresholds` controls, use
/// `SidereonOrbitFitOptionsV3` with the `sidereon_fit_*_v3` entry points.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonOrbitFitOptions {
    /// Force model selector, as SidereonPropagationForceModel.
    pub force_model: u32,
    /// Additive force components for Composite, and optional SRP for EarthPhaseA.
    pub force_components: SidereonForceModelComponents,
    /// Whether mu_km3_s2 overrides the engine default in legacy and composite paths.
    pub mu_km3_s2_enabled: bool,
    /// Gravitational parameter in km^3/s^2 when enabled. `EarthPhaseA` and `EarthPhaseB`
    /// have their own gravitational parameter; a value given here is refused with
    /// them. In a `Composite` it applies to two-body and zonal gravity; the other
    /// components keep their own values.
    pub mu_km3_s2: f64,
    /// Integrator selector, as SidereonPropagationIntegrator.
    pub integrator: u32,
    /// Absolute propagation tolerance.
    pub abs_tol: f64,
    /// Relative propagation tolerance.
    /// Only Dormand-Prince 5(4) reads it. With Dormand-Prince 8(5,3), which the
    /// automatic choice runs, another value than the default is refused, and so is
    /// one of initial_step_s. RK4 reads no field but initial_step_s and max_steps.
    pub rel_tol: f64,
    /// Initial integration step, seconds.
    pub initial_step_s: f64,
    /// Minimum integration step, seconds.
    pub min_step_s: f64,
    /// Maximum integration step, seconds.
    pub max_step_s: f64,
    /// Maximum integration steps.
    pub max_steps: u32,
    /// Nonlinear solve gradient tolerance.
    pub solver_gtol: f64,
    /// Nonlinear solve cost tolerance.
    pub solver_ftol: f64,
    /// Nonlinear solve step tolerance.
    pub solver_xtol: f64,
    /// Maximum nonlinear residual evaluations.
    pub solver_max_nfev: usize,
    /// Minimum residual count before a ledger entry is not marked low-n.
    pub min_ledger_samples: usize,
    /// Whether drag is layered on the selected force model.
    pub has_drag: bool,
    /// Drag parameters when has_drag is true.
    pub drag: SidereonDragParameters,
}

/// Extended options controlling a precise-orbit fit, exposing estimator
/// selection, trust-region subproblem solver, and explicit integration method.
/// To configure `OrbitFitOptions::geometry_thresholds`, use
/// `SidereonOrbitFitOptionsV3` with the `sidereon_fit_*_v3` entry points.
#[repr(C)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub struct SidereonOrbitFitOptionsV2 {
    /// Base orbit-fit options (force model, integrator, tolerances, solver options, drag).
    pub base: SidereonOrbitFitOptions,
    /// Estimator selector, as SidereonOrbitFitEstimator.
    pub estimator: u32,
    /// Linear solver of the trust-region step, as SidereonTrustRegionSolve. With
    /// the normalized QR estimator, which has none, a value other than 0 and the
    /// default is refused, as the solver tolerances are.
    pub linear_solve: u32,
    /// Whether explicit_method overrides base.integrator's method selection.
    pub has_explicit_method: bool,
    /// Integration method as SidereonIntegrationMethod when has_explicit_method is true.
    pub explicit_method: u32,
}

/// ABI version for `SidereonOrbitFitOptionsV3`.
pub const SIDEREON_ORBIT_FIT_OPTIONS_V3_ABI: u32 = 1;

/// Extended options controlling a precise-orbit fit, adding configurable
/// geometry-quality classification thresholds (`OrbitFitOptions::geometry_thresholds`)
/// on top of `SidereonOrbitFitOptionsV2`.
#[repr(C)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub struct SidereonOrbitFitOptionsV3 {
    /// ABI version; must be `SIDEREON_ORBIT_FIT_OPTIONS_V3_ABI` (1).
    pub abi_version: u32,
    /// V2 orbit-fit options (base options, estimator, linear solve, explicit method).
    pub base: SidereonOrbitFitOptionsV2,
    /// Geometry-quality classification thresholds (`cond_cutoff`, `gdop_cutoff`)
    /// applied to the final design matrix. Both cutoffs must be finite and positive.
    pub geometry_thresholds: SidereonGeometryQualityThresholds,
}

/// Precise-orbit fit report. Opaque to C. Create with
/// sidereon_fit_sp3_precise_orbit or sidereon_fit_precise_ephemeris_sample_orbit
/// and release with sidereon_orbit_fit_report_free.
pub struct SidereonOrbitFitReport {
    pub(crate) inner: sidereon_core::ephemeris::OrbitFitReport,
}

pub(crate) fn orbit_fit_options_v2_from_core(
    defaults: &sidereon_core::ephemeris::OrbitFitOptions,
) -> SidereonOrbitFitOptionsV2 {
    let drag = DragParameters::from_bc_factor_m2_kg(
        0.01,
        SpaceWeather::default(),
        DragForce::DEFAULT_REENTRY_ALTITUDE_KM,
    )
    .expect("default orbit-fit drag parameters are valid");
    let base = SidereonOrbitFitOptions {
        force_model: force_model_kind_to_c(&defaults.force_model) as u32,
        force_components: crate::ephemeris::default_force_model_components(),
        mu_km3_s2_enabled: false,
        mu_km3_s2: MU_EARTH,
        integrator: match defaults.integrator {
            IntegratorKind::Dp54 => SidereonPropagationIntegrator::Automatic as u32,
            IntegratorKind::Rk4 => SidereonPropagationIntegrator::Rk4 as u32,
        },
        abs_tol: defaults.integrator_options.abs_tol,
        rel_tol: defaults.integrator_options.rel_tol,
        initial_step_s: defaults.integrator_options.initial_step,
        min_step_s: defaults.integrator_options.min_step,
        max_step_s: defaults.integrator_options.max_step,
        max_steps: defaults.integrator_options.max_steps,
        solver_gtol: defaults.solver_options.gtol,
        solver_ftol: defaults.solver_options.ftol,
        solver_xtol: defaults.solver_options.xtol,
        solver_max_nfev: defaults.solver_options.max_nfev,
        min_ledger_samples: defaults.min_ledger_samples,
        has_drag: false,
        drag: drag_parameters_to_c(drag),
    };
    let (has_explicit_method, explicit_method) = match defaults.integrator_options.method {
        None | Some(IntegrationMethod::Automatic) => {
            (false, SidereonIntegrationMethod::Automatic as u32)
        }
        Some(method) => (true, crate::variational::integration_method_to_c(method)),
    };
    SidereonOrbitFitOptionsV2 {
        base,
        estimator: orbit_fit_estimator_to_c(defaults.estimator),
        linear_solve: trust_region_solve_to_c(defaults.linear_solve),
        has_explicit_method,
        explicit_method,
    }
}

/// Initialize orbit-fit options with core defaults.
///
/// Safety: out_options must point to SidereonOrbitFitOptions.
#[no_mangle]
pub unsafe extern "C" fn sidereon_orbit_fit_options_init(
    out_options: *mut SidereonOrbitFitOptions,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_orbit_fit_options_init",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out_options,
                "sidereon_orbit_fit_options_init",
                "out_options"
            ));
            *out = default_orbit_fit_options_c();
            SidereonStatus::Ok
        },
    )
}

/// Initialize extended orbit-fit options with core defaults (`Auto` estimator).
///
/// Safety: out_options must point to SidereonOrbitFitOptionsV2.
#[no_mangle]
pub unsafe extern "C" fn sidereon_orbit_fit_options_v2_init(
    out_options: *mut SidereonOrbitFitOptionsV2,
) -> SidereonStatus {
    const OP: &str = "sidereon_orbit_fit_options_v2_init";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_options, OP, "out_options"));
        let defaults = sidereon_core::ephemeris::OrbitFitOptions::default();
        *out = orbit_fit_options_v2_from_core(&defaults);
        SidereonStatus::Ok
    })
}

/// Initialize extended orbit-fit options for the damped finite-difference
/// trust-region estimator and its default integration settings.
///
/// Safety: out_options must point to SidereonOrbitFitOptionsV2.
#[no_mangle]
pub unsafe extern "C" fn sidereon_orbit_fit_options_v2_trust_region(
    linear_solve: u32,
    out_options: *mut SidereonOrbitFitOptionsV2,
) -> SidereonStatus {
    const OP: &str = "sidereon_orbit_fit_options_v2_trust_region";
    clear_outputs!([out_options], []);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_options, OP, "out_options"));
        let linear_solve = c_try!(trust_region_solve_from_c(OP, linear_solve));
        let defaults = sidereon_core::ephemeris::OrbitFitOptions::trust_region(linear_solve);
        *out = orbit_fit_options_v2_from_core(&defaults);
        SidereonStatus::Ok
    })
}

pub(crate) fn orbit_fit_options_v3_from_core(
    defaults: &sidereon_core::ephemeris::OrbitFitOptions,
) -> SidereonOrbitFitOptionsV3 {
    SidereonOrbitFitOptionsV3 {
        abi_version: SIDEREON_ORBIT_FIT_OPTIONS_V3_ABI,
        base: orbit_fit_options_v2_from_core(defaults),
        geometry_thresholds: SidereonGeometryQualityThresholds {
            cond_cutoff: defaults.geometry_thresholds.cond_cutoff,
            gdop_cutoff: defaults.geometry_thresholds.gdop_cutoff,
        },
    }
}

/// Initialize V3 orbit-fit options with core defaults (`Auto` estimator and
/// default `GeometryQualityThresholds`).
///
/// Safety: `out_options` must point to writable `SidereonOrbitFitOptionsV3` storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_orbit_fit_options_v3_init(
    out_options: *mut SidereonOrbitFitOptionsV3,
) -> SidereonStatus {
    const OP: &str = "sidereon_orbit_fit_options_v3_init";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_options, OP, "out_options"));
        let defaults = sidereon_core::ephemeris::OrbitFitOptions::default();
        *out = orbit_fit_options_v3_from_core(&defaults);
        SidereonStatus::Ok
    })
}

/// Initialize V3 orbit-fit options for the damped finite-difference
/// trust-region estimator, its default integration settings, and default
/// `GeometryQualityThresholds`.
///
/// Safety: `out_options` must point to writable `SidereonOrbitFitOptionsV3` storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_orbit_fit_options_v3_trust_region(
    linear_solve: u32,
    out_options: *mut SidereonOrbitFitOptionsV3,
) -> SidereonStatus {
    const OP: &str = "sidereon_orbit_fit_options_v3_trust_region";
    clear_outputs!([out_options], []);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_options, OP, "out_options"));
        let linear_solve = c_try!(trust_region_solve_from_c(OP, linear_solve));
        let defaults = sidereon_core::ephemeris::OrbitFitOptions::trust_region(linear_solve);
        *out = orbit_fit_options_v3_from_core(&defaults);
        SidereonStatus::Ok
    })
}

/// Fit one satellite from a parsed SP3 product. On success writes a report
/// handle to *out_report.
///
/// Safety: sp3 must be live; sat_id must be a null-terminated satellite token;
/// options may be NULL for defaults; out_report must point to handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_fit_sp3_precise_orbit(
    sp3: *const SidereonSp3,
    sat_id: *const c_char,
    options: *const SidereonOrbitFitOptions,
    out_report: *mut *mut SidereonOrbitFitReport,
) -> SidereonStatus {
    sidereon_fit_sp3_precise_orbit_impl(
        "sidereon_fit_sp3_precise_orbit",
        sp3,
        sat_id,
        options,
        None,
        out_report,
    )
}

/// Fit with explicit propagation context and radiation options.
///
/// Safety: inputs follow sidereon_fit_sp3_precise_orbit. environment may be NULL or point to a
/// readable environment with live handles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_fit_sp3_precise_orbit_with_context(
    sp3: *const SidereonSp3,
    sat_id: *const c_char,
    options: *const SidereonOrbitFitOptions,
    environment: *const SidereonStatePropagationEnvironment,
    out_report: *mut *mut SidereonOrbitFitReport,
) -> SidereonStatus {
    sidereon_fit_sp3_precise_orbit_impl(
        "sidereon_fit_sp3_precise_orbit_with_context",
        sp3,
        sat_id,
        options,
        Some(environment),
        out_report,
    )
}

/// Fit one satellite from a parsed SP3 product using extended orbit-fit options
/// (explicit estimator, trust-region solver, integration method, and optional
/// propagation environment). On success writes a report handle to *out_report.
///
/// Safety: sp3 must be live; sat_id must be a null-terminated satellite token;
/// options and environment may be NULL for defaults; out_report must point to
/// disjoint writable handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_fit_sp3_precise_orbit_v2(
    sp3: *const SidereonSp3,
    sat_id: *const c_char,
    options: *const SidereonOrbitFitOptionsV2,
    environment: *const SidereonStatePropagationEnvironment,
    out_report: *mut *mut SidereonOrbitFitReport,
) -> SidereonStatus {
    const OP: &str = "sidereon_fit_sp3_precise_orbit_v2";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_report, OP, "out_report"));
        c_try!(reject_output_overlaps_handle(
            OP,
            out,
            "out_report",
            sp3,
            "sp3"
        ));
        c_try!(reject_output_overlaps_handle(
            OP,
            out,
            "out_report",
            options,
            "options"
        ));
        c_try!(reject_output_overlaps_handle(
            OP,
            out,
            "out_report",
            environment,
            "environment"
        ));
        *out = ptr::null_mut();
        let sp3 = c_try!(require_ref(sp3, OP, "sp3"));
        let sat = c_try!(parse_satellite_token(OP, sat_id));
        let options = c_try!(orbit_fit_options_v2_from_c(
            OP,
            options,
            environment,
            ValidityMode::Strict
        ));
        match sidereon_core::ephemeris::fit_sp3_precise_orbit(&sp3.inner, sat, &options) {
            Ok(inner) => {
                write_boxed_handle(out, SidereonOrbitFitReport { inner });
                SidereonStatus::Ok
            }
            Err(err) => map_orbit_fit_error(OP, err),
        }
    })
}

unsafe fn sidereon_fit_sp3_precise_orbit_impl(
    operation: &str,
    sp3: *const SidereonSp3,
    sat_id: *const c_char,
    options: *const SidereonOrbitFitOptions,
    environment: Option<*const SidereonStatePropagationEnvironment>,
    out_report: *mut *mut SidereonOrbitFitReport,
) -> SidereonStatus {
    engine_error_operation_boundary(operation, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_report, operation, "out_report"));
        *out = ptr::null_mut();
        let sp3 = c_try!(require_ref(sp3, operation, "sp3"));
        let sat = c_try!(parse_satellite_token(operation, sat_id,));
        let options = c_try!(orbit_fit_options_from_c(
            operation,
            options,
            environment,
            ValidityMode::Strict
        ));
        match sidereon_core::ephemeris::fit_sp3_precise_orbit(&sp3.inner, sat, &options) {
            Ok(inner) => {
                write_boxed_handle(out, SidereonOrbitFitReport { inner });
                SidereonStatus::Ok
            }
            Err(err) => map_orbit_fit_error(operation, err),
        }
    })
}

/// Fit one satellite from a parsed ECEF SP3 product. On success writes a report
/// handle to *out_report.
///
/// The Earth-orientation provider is constructed internally with zero polar
/// motion.
///
/// Safety: sp3 must be live; sat_id must be a null-terminated satellite token;
/// options may be NULL for defaults; out_report must point to handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_fit_sp3_ecef_precise_orbit(
    sp3: *const SidereonSp3,
    sat_id: *const c_char,
    options: *const SidereonOrbitFitOptions,
    out_report: *mut *mut SidereonOrbitFitReport,
) -> SidereonStatus {
    sidereon_fit_sp3_ecef_precise_orbit_impl(
        "sidereon_fit_sp3_ecef_precise_orbit",
        sp3,
        sat_id,
        options,
        None,
        out_report,
    )
}

/// Fit with explicit propagation context and radiation options.
///
/// Safety: inputs follow sidereon_fit_sp3_ecef_precise_orbit. environment may be NULL or point to a
/// readable environment with live handles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_fit_sp3_ecef_precise_orbit_with_context(
    sp3: *const SidereonSp3,
    sat_id: *const c_char,
    options: *const SidereonOrbitFitOptions,
    environment: *const SidereonStatePropagationEnvironment,
    out_report: *mut *mut SidereonOrbitFitReport,
) -> SidereonStatus {
    sidereon_fit_sp3_ecef_precise_orbit_impl(
        "sidereon_fit_sp3_ecef_precise_orbit_with_context",
        sp3,
        sat_id,
        options,
        Some(environment),
        out_report,
    )
}

/// Fit one satellite from a parsed ECEF SP3 product using extended orbit-fit
/// options and an optional propagation environment.
///
/// The Earth-orientation provider is constructed internally with zero polar
/// motion.
///
/// Safety: sp3 must be live; sat_id must be a null-terminated satellite token;
/// options and environment may be NULL for defaults; out_report must point to
/// disjoint writable handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_fit_sp3_ecef_precise_orbit_v2(
    sp3: *const SidereonSp3,
    sat_id: *const c_char,
    options: *const SidereonOrbitFitOptionsV2,
    environment: *const SidereonStatePropagationEnvironment,
    out_report: *mut *mut SidereonOrbitFitReport,
) -> SidereonStatus {
    const OP: &str = "sidereon_fit_sp3_ecef_precise_orbit_v2";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_report, OP, "out_report"));
        c_try!(reject_output_overlaps_handle(
            OP,
            out,
            "out_report",
            sp3,
            "sp3"
        ));
        c_try!(reject_output_overlaps_handle(
            OP,
            out,
            "out_report",
            options,
            "options"
        ));
        c_try!(reject_output_overlaps_handle(
            OP,
            out,
            "out_report",
            environment,
            "environment"
        ));
        *out = ptr::null_mut();
        let sp3 = c_try!(require_ref(sp3, OP, "sp3"));
        let sat = c_try!(parse_satellite_token(OP, sat_id));
        let options = c_try!(orbit_fit_options_v2_from_c(
            OP,
            options,
            environment,
            ValidityMode::Strict
        ));
        let orientation = TdbEarthOrientationProvider::new();
        match sidereon_core::ephemeris::fit_sp3_ecef_precise_orbit(
            &sp3.inner,
            sat,
            &orientation,
            &options,
        ) {
            Ok(inner) => {
                write_boxed_handle(out, SidereonOrbitFitReport { inner });
                SidereonStatus::Ok
            }
            Err(err) => map_orbit_fit_error(OP, err),
        }
    })
}

unsafe fn sidereon_fit_sp3_ecef_precise_orbit_impl(
    operation: &str,
    sp3: *const SidereonSp3,
    sat_id: *const c_char,
    options: *const SidereonOrbitFitOptions,
    environment: Option<*const SidereonStatePropagationEnvironment>,
    out_report: *mut *mut SidereonOrbitFitReport,
) -> SidereonStatus {
    engine_error_operation_boundary(operation, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_report, operation, "out_report"));
        *out = ptr::null_mut();
        let sp3 = c_try!(require_ref(sp3, operation, "sp3"));
        let sat = c_try!(parse_satellite_token(operation, sat_id,));
        let options = c_try!(orbit_fit_options_from_c(
            operation,
            options,
            environment,
            ValidityMode::Strict
        ));
        let orientation = TdbEarthOrientationProvider::new();
        match sidereon_core::ephemeris::fit_sp3_ecef_precise_orbit(
            &sp3.inner,
            sat,
            &orientation,
            &options,
        ) {
            Ok(inner) => {
                write_boxed_handle(out, SidereonOrbitFitReport { inner });
                SidereonStatus::Ok
            }
            Err(err) => map_orbit_fit_error(operation, err),
        }
    })
}

/// Fit selected satellites from a parsed ECEF SP3 product.
///
/// Safety: sp3 must be live; satellites must point to satellite_count fixed
/// tokens; options may be NULL; out_report must point to handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_fit_sp3_ecef_precise_orbits(
    sp3: *const SidereonSp3,
    satellites: *const SidereonSatelliteToken,
    satellite_count: usize,
    options: *const SidereonOrbitFitOptions,
    out_report: *mut *mut SidereonOrbitFitReport,
) -> SidereonStatus {
    sidereon_fit_sp3_ecef_precise_orbits_impl(
        "sidereon_fit_sp3_ecef_precise_orbits",
        sp3,
        satellites,
        satellite_count,
        options,
        None,
        out_report,
    )
}

/// Fit with explicit propagation context and radiation options.
///
/// Safety: inputs follow sidereon_fit_sp3_ecef_precise_orbits. environment may be NULL or point to a
/// readable environment with live handles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_fit_sp3_ecef_precise_orbits_with_context(
    sp3: *const SidereonSp3,
    satellites: *const SidereonSatelliteToken,
    satellite_count: usize,
    options: *const SidereonOrbitFitOptions,
    environment: *const SidereonStatePropagationEnvironment,
    out_report: *mut *mut SidereonOrbitFitReport,
) -> SidereonStatus {
    sidereon_fit_sp3_ecef_precise_orbits_impl(
        "sidereon_fit_sp3_ecef_precise_orbits_with_context",
        sp3,
        satellites,
        satellite_count,
        options,
        Some(environment),
        out_report,
    )
}

/// Fit selected satellites from a parsed ECEF SP3 product using extended
/// orbit-fit options and an optional propagation environment.
///
/// Safety: sp3 must be live; satellites must point to satellite_count fixed
/// tokens; options and environment may be NULL; out_report must point to
/// disjoint writable handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_fit_sp3_ecef_precise_orbits_v2(
    sp3: *const SidereonSp3,
    satellites: *const SidereonSatelliteToken,
    satellite_count: usize,
    options: *const SidereonOrbitFitOptionsV2,
    environment: *const SidereonStatePropagationEnvironment,
    out_report: *mut *mut SidereonOrbitFitReport,
) -> SidereonStatus {
    const OP: &str = "sidereon_fit_sp3_ecef_precise_orbits_v2";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_report, OP, "out_report"));
        c_try!(reject_output_overlaps_handle(
            OP,
            out,
            "out_report",
            sp3,
            "sp3"
        ));
        c_try!(reject_output_overlaps_handle(
            OP,
            out,
            "out_report",
            options,
            "options"
        ));
        c_try!(reject_output_overlaps_handle(
            OP,
            out,
            "out_report",
            environment,
            "environment"
        ));
        *out = ptr::null_mut();
        let sp3 = c_try!(require_ref(sp3, OP, "sp3"));
        let satellites = c_try!(satellite_tokens_from_c(OP, satellites, satellite_count));
        let options = c_try!(orbit_fit_options_v2_from_c(
            OP,
            options,
            environment,
            ValidityMode::Strict
        ));
        let orientation = TdbEarthOrientationProvider::new();
        match sidereon_core::ephemeris::fit_sp3_ecef_precise_orbits(
            &sp3.inner,
            &satellites,
            &orientation,
            &options,
        ) {
            Ok(inner) => {
                write_boxed_handle(out, SidereonOrbitFitReport { inner });
                SidereonStatus::Ok
            }
            Err(err) => map_orbit_fit_error(OP, err),
        }
    })
}

unsafe fn sidereon_fit_sp3_ecef_precise_orbits_impl(
    operation: &str,
    sp3: *const SidereonSp3,
    satellites: *const SidereonSatelliteToken,
    satellite_count: usize,
    options: *const SidereonOrbitFitOptions,
    environment: Option<*const SidereonStatePropagationEnvironment>,
    out_report: *mut *mut SidereonOrbitFitReport,
) -> SidereonStatus {
    engine_error_operation_boundary(operation, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_report, operation, "out_report"));
        *out = ptr::null_mut();
        let sp3 = c_try!(require_ref(sp3, operation, "sp3"));
        let satellites = c_try!(satellite_tokens_from_c(
            operation,
            satellites,
            satellite_count
        ));
        let options = c_try!(orbit_fit_options_from_c(
            operation,
            options,
            environment,
            ValidityMode::Strict
        ));
        let orientation = TdbEarthOrientationProvider::new();
        match sidereon_core::ephemeris::fit_sp3_ecef_precise_orbits(
            &sp3.inner,
            &satellites,
            &orientation,
            &options,
        ) {
            Ok(inner) => {
                write_boxed_handle(out, SidereonOrbitFitReport { inner });
                SidereonStatus::Ok
            }
            Err(err) => map_orbit_fit_error(operation, err),
        }
    })
}

/// Fit every satellite from a parsed ECEF SP3 product.
///
/// Safety: sp3 must be live; options may be NULL; out_report must point to
/// handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_fit_all_sp3_ecef_precise_orbits(
    sp3: *const SidereonSp3,
    options: *const SidereonOrbitFitOptions,
    out_report: *mut *mut SidereonOrbitFitReport,
) -> SidereonStatus {
    sidereon_fit_all_sp3_ecef_precise_orbits_impl(
        "sidereon_fit_all_sp3_ecef_precise_orbits",
        sp3,
        options,
        None,
        out_report,
    )
}

/// Fit with explicit propagation context and radiation options.
///
/// Safety: inputs follow sidereon_fit_all_sp3_ecef_precise_orbits. environment may be NULL or point to a
/// readable environment with live handles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_fit_all_sp3_ecef_precise_orbits_with_context(
    sp3: *const SidereonSp3,
    options: *const SidereonOrbitFitOptions,
    environment: *const SidereonStatePropagationEnvironment,
    out_report: *mut *mut SidereonOrbitFitReport,
) -> SidereonStatus {
    sidereon_fit_all_sp3_ecef_precise_orbits_impl(
        "sidereon_fit_all_sp3_ecef_precise_orbits_with_context",
        sp3,
        options,
        Some(environment),
        out_report,
    )
}

/// Fit every satellite from a parsed ECEF SP3 product using extended orbit-fit
/// options and an optional propagation environment.
///
/// Safety: sp3 must be live; options and environment may be NULL; out_report
/// must point to disjoint writable handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_fit_all_sp3_ecef_precise_orbits_v2(
    sp3: *const SidereonSp3,
    options: *const SidereonOrbitFitOptionsV2,
    environment: *const SidereonStatePropagationEnvironment,
    out_report: *mut *mut SidereonOrbitFitReport,
) -> SidereonStatus {
    const OP: &str = "sidereon_fit_all_sp3_ecef_precise_orbits_v2";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_report, OP, "out_report"));
        c_try!(reject_output_overlaps_handle(
            OP,
            out,
            "out_report",
            sp3,
            "sp3"
        ));
        c_try!(reject_output_overlaps_handle(
            OP,
            out,
            "out_report",
            options,
            "options"
        ));
        c_try!(reject_output_overlaps_handle(
            OP,
            out,
            "out_report",
            environment,
            "environment"
        ));
        *out = ptr::null_mut();
        let sp3 = c_try!(require_ref(sp3, OP, "sp3"));
        let options = c_try!(orbit_fit_options_v2_from_c(
            OP,
            options,
            environment,
            ValidityMode::Strict
        ));
        let orientation = TdbEarthOrientationProvider::new();
        match sidereon_core::ephemeris::fit_all_sp3_ecef_precise_orbits(
            &sp3.inner,
            &orientation,
            &options,
        ) {
            Ok(inner) => {
                write_boxed_handle(out, SidereonOrbitFitReport { inner });
                SidereonStatus::Ok
            }
            Err(err) => map_orbit_fit_error(OP, err),
        }
    })
}

unsafe fn sidereon_fit_all_sp3_ecef_precise_orbits_impl(
    operation: &str,
    sp3: *const SidereonSp3,
    options: *const SidereonOrbitFitOptions,
    environment: Option<*const SidereonStatePropagationEnvironment>,
    out_report: *mut *mut SidereonOrbitFitReport,
) -> SidereonStatus {
    engine_error_operation_boundary(operation, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_report, operation, "out_report"));
        *out = ptr::null_mut();
        let sp3 = c_try!(require_ref(sp3, operation, "sp3"));
        let options = c_try!(orbit_fit_options_from_c(
            operation,
            options,
            environment,
            ValidityMode::Strict
        ));
        let orientation = TdbEarthOrientationProvider::new();
        match sidereon_core::ephemeris::fit_all_sp3_ecef_precise_orbits(
            &sp3.inner,
            &orientation,
            &options,
        ) {
            Ok(inner) => {
                write_boxed_handle(out, SidereonOrbitFitReport { inner });
                SidereonStatus::Ok
            }
            Err(err) => map_orbit_fit_error(operation, err),
        }
    })
}

/// Fit one satellite from canonical precise-ephemeris samples. On success
/// writes a report handle to *out_report.
///
/// Safety: samples points to count sample structs; sat_id must be a
/// null-terminated satellite token; options may be NULL; out_report must point
/// to handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_fit_precise_ephemeris_sample_orbit(
    samples: *const SidereonPreciseEphemerisSample,
    count: usize,
    sat_id: *const c_char,
    options: *const SidereonOrbitFitOptions,
    out_report: *mut *mut SidereonOrbitFitReport,
) -> SidereonStatus {
    sidereon_fit_precise_ephemeris_sample_orbit_impl(
        "sidereon_fit_precise_ephemeris_sample_orbit",
        samples,
        count,
        sat_id,
        options,
        None,
        out_report,
    )
}

/// Fit with explicit propagation context and radiation options.
///
/// Safety: inputs follow sidereon_fit_precise_ephemeris_sample_orbit. environment may be NULL or point to a
/// readable environment with live handles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_fit_precise_ephemeris_sample_orbit_with_context(
    samples: *const SidereonPreciseEphemerisSample,
    count: usize,
    sat_id: *const c_char,
    options: *const SidereonOrbitFitOptions,
    environment: *const SidereonStatePropagationEnvironment,
    out_report: *mut *mut SidereonOrbitFitReport,
) -> SidereonStatus {
    sidereon_fit_precise_ephemeris_sample_orbit_impl(
        "sidereon_fit_precise_ephemeris_sample_orbit_with_context",
        samples,
        count,
        sat_id,
        options,
        Some(environment),
        out_report,
    )
}

/// Fit one satellite from canonical precise-ephemeris samples using extended
/// orbit-fit options and an optional propagation environment. On success writes
/// a report handle to *out_report.
///
/// Safety: samples points to count sample structs; sat_id must be a
/// null-terminated satellite token; options and environment may be NULL;
/// out_report must point to disjoint writable handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_fit_precise_ephemeris_sample_orbit_v2(
    samples: *const SidereonPreciseEphemerisSample,
    count: usize,
    sat_id: *const c_char,
    options: *const SidereonOrbitFitOptionsV2,
    environment: *const SidereonStatePropagationEnvironment,
    out_report: *mut *mut SidereonOrbitFitReport,
) -> SidereonStatus {
    const OP: &str = "sidereon_fit_precise_ephemeris_sample_orbit_v2";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_report, OP, "out_report"));
        c_try!(reject_output_overlaps_handle(
            OP,
            out,
            "out_report",
            options,
            "options"
        ));
        c_try!(reject_output_overlaps_handle(
            OP,
            out,
            "out_report",
            environment,
            "environment"
        ));
        *out = ptr::null_mut();
        let raw = c_try!(require_slice(samples, count, OP, "samples"));
        let mut parsed = Vec::with_capacity(raw.len());
        for sample in raw {
            parsed.push(c_try!(crate::precise::precise_sample_from_c(OP, sample)));
        }
        let sat = c_try!(parse_satellite_token(OP, sat_id));
        let options = c_try!(orbit_fit_options_v2_from_c(
            OP,
            options,
            environment,
            ValidityMode::Strict
        ));
        match sidereon_core::ephemeris::fit_precise_ephemeris_sample_orbit(&parsed, sat, &options) {
            Ok(inner) => {
                write_boxed_handle(out, SidereonOrbitFitReport { inner });
                SidereonStatus::Ok
            }
            Err(err) => map_orbit_fit_error(OP, err),
        }
    })
}

unsafe fn sidereon_fit_precise_ephemeris_sample_orbit_impl(
    operation: &str,
    samples: *const SidereonPreciseEphemerisSample,
    count: usize,
    sat_id: *const c_char,
    options: *const SidereonOrbitFitOptions,
    environment: Option<*const SidereonStatePropagationEnvironment>,
    out_report: *mut *mut SidereonOrbitFitReport,
) -> SidereonStatus {
    engine_error_operation_boundary(operation, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_report, operation, "out_report"));
        *out = ptr::null_mut();
        let raw = c_try!(require_slice(samples, count, operation, "samples"));
        let mut parsed = Vec::with_capacity(raw.len());
        for sample in raw {
            parsed.push(c_try!(crate::precise::precise_sample_from_c(
                operation, sample,
            )));
        }
        let sat = c_try!(parse_satellite_token(operation, sat_id,));
        let options = c_try!(orbit_fit_options_from_c(
            operation,
            options,
            environment,
            ValidityMode::Strict
        ));
        match sidereon_core::ephemeris::fit_precise_ephemeris_sample_orbit(&parsed, sat, &options) {
            Ok(inner) => {
                write_boxed_handle(out, SidereonOrbitFitReport { inner });
                SidereonStatus::Ok
            }
            Err(err) => map_orbit_fit_error(operation, err),
        }
    })
}

/// Copy fitted initial-state solutions. Uses the variable-length output
/// contract.
///
/// Safety: report must be live; out may be NULL only when len is zero.
#[no_mangle]
pub unsafe extern "C" fn sidereon_orbit_fit_report_fits(
    report: *const SidereonOrbitFitReport,
    out: *mut SidereonOrbitFitSolution,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [report]);
    ffi_boundary(
        "sidereon_orbit_fit_report_fits",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_orbit_fit_report_fits",
                out_written,
                out_required
            ));
            let report = c_try!(require_ref(
                report,
                "sidereon_orbit_fit_report_fits",
                "report"
            ));
            let fits: Vec<_> = report
                .inner
                .fits
                .values()
                .map(orbit_fit_solution_to_c)
                .collect();
            c_try!(copy_prefix_to_c(
                "sidereon_orbit_fit_report_fits",
                "out",
                &fits,
                out,
                len,
                out_written,
                out_required,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Copy per-satellite residual ledger entries. Uses the variable-length output
/// contract.
///
/// Safety: report must be live; out may be NULL only when len is zero.
#[no_mangle]
pub unsafe extern "C" fn sidereon_orbit_fit_report_satellite_ledger(
    report: *const SidereonOrbitFitReport,
    out: *mut SidereonOrbitSatelliteResidualEntry,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [report]);
    ffi_boundary(
        "sidereon_orbit_fit_report_satellite_ledger",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_orbit_fit_report_satellite_ledger",
                out_written,
                out_required
            ));
            let report = c_try!(require_ref(
                report,
                "sidereon_orbit_fit_report_satellite_ledger",
                "report"
            ));
            let entries: Vec<_> = report
                .inner
                .ledger
                .per_sat
                .iter()
                .map(|(&satellite, &stats)| SidereonOrbitSatelliteResidualEntry {
                    satellite: satellite_token(satellite),
                    stats: orbit_residual_stats_to_c(stats),
                })
                .collect();
            c_try!(copy_prefix_to_c(
                "sidereon_orbit_fit_report_satellite_ledger",
                "out",
                &entries,
                out,
                len,
                out_written,
                out_required,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Copy per-constellation residual ledger entries. Uses the variable-length
/// output contract.
///
/// Safety: report must be live; out may be NULL only when len is zero.
#[no_mangle]
pub unsafe extern "C" fn sidereon_orbit_fit_report_constellation_ledger(
    report: *const SidereonOrbitFitReport,
    out: *mut SidereonOrbitConstellationResidualEntry,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [report]);
    ffi_boundary(
        "sidereon_orbit_fit_report_constellation_ledger",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_orbit_fit_report_constellation_ledger",
                out_written,
                out_required
            ));
            let report = c_try!(require_ref(
                report,
                "sidereon_orbit_fit_report_constellation_ledger",
                "report"
            ));
            let entries: Vec<_> = report
                .inner
                .ledger
                .per_constellation
                .iter()
                .map(
                    |(&system, &stats)| SidereonOrbitConstellationResidualEntry {
                        system: gnss_system_to_c(system) as u32,
                        stats: orbit_residual_stats_to_c(stats),
                    },
                )
                .collect();
            c_try!(copy_prefix_to_c(
                "sidereon_orbit_fit_report_constellation_ledger",
                "out",
                &entries,
                out,
                len,
                out_written,
                out_required,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Copy the residual ledger arc span.
///
/// Safety: report must be live; out_span must point to SidereonOrbitArcSpan.
#[no_mangle]
pub unsafe extern "C" fn sidereon_orbit_fit_report_arc_span(
    report: *const SidereonOrbitFitReport,
    out_span: *mut SidereonOrbitArcSpan,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_orbit_fit_report_arc_span",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out_span,
                "sidereon_orbit_fit_report_arc_span",
                "out_span"
            ));
            *out = SidereonOrbitArcSpan {
                time_scale: SidereonTimeScale::Utc as u32,
                start_j2000_s: 0.0,
                end_j2000_s: 0.0,
                duration_s: 0.0,
            };
            let report = c_try!(require_ref(
                report,
                "sidereon_orbit_fit_report_arc_span",
                "report"
            ));
            *out = orbit_arc_span_to_c(report.inner.ledger.arc_span);
            SidereonStatus::Ok
        },
    )
}

/// Release an orbit-fit report handle. Null is a no-op.
///
/// Safety: report must be NULL or a live handle from an orbit-fit function.
#[no_mangle]
pub unsafe extern "C" fn sidereon_orbit_fit_report_free(report: *mut SidereonOrbitFitReport) {
    ffi_boundary("sidereon_orbit_fit_report_free", (), || {
        free_boxed(report);
    });
}

/// One ECEF precise-ephemeris state sample carrying both position and velocity
/// (`sidereon::ephemeris::PreciseEphemerisStateSample`).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonPreciseEphemerisStateSample {
    /// Satellite token (e.g. G01).
    pub sat: SidereonSatelliteToken,
    /// Sample epoch time scale as `SidereonTimeScale`.
    pub time_scale: u32,
    /// Sample epoch, seconds since J2000 in `time_scale`.
    pub epoch_j2000_s: f64,
    /// Satellite ECEF position in the ITRF/IGS frame, metres.
    pub position_ecef_m: [f64; 3],
    /// Satellite ECEF velocity in the ITRF/IGS frame, metres/second.
    pub velocity_ecef_m_s: [f64; 3],
    /// Whether `clock_s` is present.
    pub has_clock_s: bool,
    /// Satellite clock offset in seconds, when present.
    pub clock_s: f64,
    /// Whether `clock_rate_s_s` is present.
    pub has_clock_rate_s_s: bool,
    /// Satellite clock rate in seconds/second, when present.
    pub clock_rate_s_s: f64,
    /// Whether this epoch carries the SP3 `E` clock-event flag.
    pub clock_event: bool,
}

/// One ECEF SP3 state sample paired with the time scales and polar motion used
/// to evaluate its Earth orientation
/// (`sidereon::orbit_determination::OrientedPreciseEphemerisStateSample`).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonOrientedPreciseEphemerisStateSample {
    /// ECEF SP3 position and velocity sample.
    pub sample: SidereonPreciseEphemerisStateSample,
    /// Time scales at `sample.epoch` used to construct Earth orientation.
    pub time_scales: SidereonTimeScales,
    /// Polar motion `(xp_rad, yp_rad)` in radians.
    pub polar_motion_rad: [f64; 2],
    /// If true, evaluate Earth orientation under permissive UT1 validity;
    /// otherwise strict UT1 validity is used.
    pub permissive_orientation_ut1: bool,
}

fn orbit_fit_validity_mode(permissive: bool) -> sidereon_core::astro::time::ValidityMode {
    if permissive {
        sidereon_core::astro::time::ValidityMode::Permissive
    } else {
        sidereon_core::astro::time::ValidityMode::Strict
    }
}

unsafe fn write_validated_orbit_fit_report(
    fn_name: &str,
    out_report: *mut *mut SidereonOrbitFitReport,
    out_degraded: *mut bool,
    result: Result<
        sidereon_core::astro::time::Validated<sidereon_core::orbit_determination::OrbitFitReport>,
        sidereon_core::ephemeris::OrbitFitError,
    >,
) -> SidereonStatus {
    match result {
        Ok(validated) => {
            record_degrade_reason(validated.degraded);
            if !out_degraded.is_null() {
                *out_degraded = validated.degraded.is_some();
            }
            write_boxed_handle(
                out_report,
                SidereonOrbitFitReport {
                    inner: validated.value,
                },
            );
            SidereonStatus::Ok
        }
        Err(err) => map_orbit_fit_error(fn_name, err),
    }
}

pub(crate) unsafe fn oriented_state_samples_from_c(
    fn_name: &str,
    samples: *const SidereonOrientedPreciseEphemerisStateSample,
    count: usize,
) -> Result<
    Vec<sidereon_core::orbit_determination::OrientedPreciseEphemerisStateSample>,
    SidereonStatus,
> {
    let raw = require_slice(samples, count, fn_name, "samples")?;
    let mut out = Vec::with_capacity(raw.len());
    for entry in raw {
        let sat = parse_satellite_token(fn_name, entry.sample.sat.bytes.as_ptr())?;
        let scale = time_scale_from_c_code(fn_name, "sample.time_scale", entry.sample.time_scale)?;
        let epoch =
            instant_from_j2000_seconds(fn_name, "sample", scale, entry.sample.epoch_j2000_s)?;
        let mut core_sample = sidereon_core::ephemeris::PreciseEphemerisStateSample::new(
            sat,
            epoch,
            entry.sample.position_ecef_m,
            entry.sample.velocity_ecef_m_s,
            entry.sample.has_clock_s.then_some(entry.sample.clock_s),
            entry
                .sample
                .has_clock_rate_s_s
                .then_some(entry.sample.clock_rate_s_s),
        );
        core_sample.clock_event = entry.sample.clock_event;
        let ts = entry.time_scales.to_core(fn_name)?;
        let polar = sidereon_core::astro::frames::transforms::PolarMotion {
            xp_rad: entry.polar_motion_rad[0],
            yp_rad: entry.polar_motion_rad[1],
        };
        let mode = orbit_fit_validity_mode(entry.permissive_orientation_ut1);
        let orientation =
            sidereon_core::astro::frames::EarthOrientation::from_time_scales_with_validity(
                &ts, polar, mode,
            )
            .map_err(|err| map_frame_transform_error(fn_name, err))?
            .value;
        out.push(
            sidereon_core::orbit_determination::OrientedPreciseEphemerisStateSample::new(
                core_sample,
                orientation,
            ),
        );
    }
    Ok(out)
}

unsafe fn cartesian_state_from_c(
    fn_name: &str,
    state: *const SidereonCartesianState,
) -> Result<CartesianState, SidereonStatus> {
    let state = require_ref(state, fn_name, "initial_state")?;
    Ok(CartesianState {
        epoch_tdb_seconds: state.epoch_s,
        position_km: state.position_km.into(),
        velocity_km_s: state.velocity_km_s.into(),
    })
}

/// Fit one satellite from a parsed SP3 product under an explicit UT1 validity
/// mode (`sidereon::orbit_determination::fit_sp3_precise_orbit_with_validity`).
#[no_mangle]
pub unsafe extern "C" fn sidereon_fit_sp3_precise_orbit_with_validity(
    sp3: *const SidereonSp3,
    sat_id: *const c_char,
    options: *const SidereonOrbitFitOptionsV2,
    environment: *const SidereonStatePropagationEnvironment,
    permissive_ut1: bool,
    out_report: *mut *mut SidereonOrbitFitReport,
    out_degraded: *mut bool,
) -> SidereonStatus {
    const OP: &str = "sidereon_fit_sp3_precise_orbit_with_validity";
    clear_outputs!(
        [out_report, out_degraded],
        [sp3, options, environment],
        [
            crate::environment_ranges(environment),
            crate::text_ranges(crate::MAX_SATELLITE_TOKEN_BYTES, [sat_id])
        ]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_report, OP, "out_report"));
        *out = ptr::null_mut();
        if !out_degraded.is_null() {
            *out_degraded = false;
        }
        record_degrade_reason(None);
        let sp3 = c_try!(require_ref(sp3, OP, "sp3"));
        let sat = c_try!(parse_satellite_token(OP, sat_id));
        let mode = orbit_fit_validity_mode(permissive_ut1);
        let options = c_try!(orbit_fit_options_v2_from_c(OP, options, environment, mode));
        write_validated_orbit_fit_report(
            OP,
            out,
            out_degraded,
            sidereon::orbit_determination::fit_sp3_precise_orbit_with_validity(
                &sp3.inner, sat, &options, mode,
            ),
        )
    })
}

/// Fit one satellite from a parsed SP3 product with an explicit arc-start
/// initial-state seed
/// (`sidereon::orbit_determination::fit_sp3_precise_orbit_with_initial_state`).
#[no_mangle]
pub unsafe extern "C" fn sidereon_fit_sp3_precise_orbit_with_initial_state(
    sp3: *const SidereonSp3,
    sat_id: *const c_char,
    initial_state: *const SidereonCartesianState,
    options: *const SidereonOrbitFitOptionsV2,
    environment: *const SidereonStatePropagationEnvironment,
    out_report: *mut *mut SidereonOrbitFitReport,
) -> SidereonStatus {
    const OP: &str = "sidereon_fit_sp3_precise_orbit_with_initial_state";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_report, OP, "out_report"));
        *out = ptr::null_mut();
        let sp3 = c_try!(require_ref(sp3, OP, "sp3"));
        let sat = c_try!(parse_satellite_token(OP, sat_id));
        let seed = c_try!(cartesian_state_from_c(OP, initial_state));
        let options = c_try!(orbit_fit_options_v2_from_c(
            OP,
            options,
            environment,
            ValidityMode::Strict
        ));
        match sidereon::orbit_determination::fit_sp3_precise_orbit_with_initial_state(
            &sp3.inner, sat, seed, &options,
        ) {
            Ok(inner) => {
                write_boxed_handle(out, SidereonOrbitFitReport { inner });
                SidereonStatus::Ok
            }
            Err(err) => map_orbit_fit_error(OP, err),
        }
    })
}

/// Fit one satellite from a parsed SP3 product with an explicit initial-state
/// seed and UT1 validity mode
/// (`sidereon::orbit_determination::fit_sp3_precise_orbit_with_initial_state_with_validity`).
#[allow(clippy::too_many_arguments)]
#[no_mangle]
pub unsafe extern "C" fn sidereon_fit_sp3_precise_orbit_with_initial_state_with_validity(
    sp3: *const SidereonSp3,
    sat_id: *const c_char,
    initial_state: *const SidereonCartesianState,
    options: *const SidereonOrbitFitOptionsV2,
    environment: *const SidereonStatePropagationEnvironment,
    permissive_ut1: bool,
    out_report: *mut *mut SidereonOrbitFitReport,
    out_degraded: *mut bool,
) -> SidereonStatus {
    const OP: &str = "sidereon_fit_sp3_precise_orbit_with_initial_state_with_validity";
    clear_outputs!(
        [out_report, out_degraded],
        [sp3, initial_state, options, environment],
        [
            crate::environment_ranges(environment),
            crate::text_ranges(crate::MAX_SATELLITE_TOKEN_BYTES, [sat_id])
        ]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_report, OP, "out_report"));
        *out = ptr::null_mut();
        if !out_degraded.is_null() {
            *out_degraded = false;
        }
        record_degrade_reason(None);
        let sp3 = c_try!(require_ref(sp3, OP, "sp3"));
        let sat = c_try!(parse_satellite_token(OP, sat_id));
        let seed = c_try!(cartesian_state_from_c(OP, initial_state));
        let mode = orbit_fit_validity_mode(permissive_ut1);
        let options = c_try!(orbit_fit_options_v2_from_c(OP, options, environment, mode));
        write_validated_orbit_fit_report(
            OP,
            out,
            out_degraded,
            sidereon::orbit_determination::fit_sp3_precise_orbit_with_initial_state_with_validity(
                &sp3.inner, sat, seed, &options, mode,
            ),
        )
    })
}

/// Fit selected satellites from a parsed SP3 product
/// (`sidereon::orbit_determination::fit_sp3_precise_orbits`).
#[no_mangle]
pub unsafe extern "C" fn sidereon_fit_sp3_precise_orbits(
    sp3: *const SidereonSp3,
    satellites: *const SidereonSatelliteToken,
    satellite_count: usize,
    options: *const SidereonOrbitFitOptionsV2,
    environment: *const SidereonStatePropagationEnvironment,
    out_report: *mut *mut SidereonOrbitFitReport,
) -> SidereonStatus {
    const OP: &str = "sidereon_fit_sp3_precise_orbits";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_report, OP, "out_report"));
        *out = ptr::null_mut();
        let sp3 = c_try!(require_ref(sp3, OP, "sp3"));
        let satellites = c_try!(satellite_tokens_from_c(OP, satellites, satellite_count));
        let options = c_try!(orbit_fit_options_v2_from_c(
            OP,
            options,
            environment,
            ValidityMode::Strict
        ));
        match sidereon::orbit_determination::fit_sp3_precise_orbits(
            &sp3.inner,
            &satellites,
            &options,
        ) {
            Ok(inner) => {
                write_boxed_handle(out, SidereonOrbitFitReport { inner });
                SidereonStatus::Ok
            }
            Err(err) => map_orbit_fit_error(OP, err),
        }
    })
}

/// Fit selected satellites from a parsed SP3 product under an explicit UT1
/// validity mode (`sidereon::orbit_determination::fit_sp3_precise_orbits_with_validity`).
#[allow(clippy::too_many_arguments)]
#[no_mangle]
pub unsafe extern "C" fn sidereon_fit_sp3_precise_orbits_with_validity(
    sp3: *const SidereonSp3,
    satellites: *const SidereonSatelliteToken,
    satellite_count: usize,
    options: *const SidereonOrbitFitOptionsV2,
    environment: *const SidereonStatePropagationEnvironment,
    permissive_ut1: bool,
    out_report: *mut *mut SidereonOrbitFitReport,
    out_degraded: *mut bool,
) -> SidereonStatus {
    const OP: &str = "sidereon_fit_sp3_precise_orbits_with_validity";
    clear_outputs!(
        [out_report, out_degraded],
        [sp3, satellites => satellite_count, options, environment],
        [crate::environment_ranges(environment)]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_report, OP, "out_report"));
        *out = ptr::null_mut();
        if !out_degraded.is_null() {
            *out_degraded = false;
        }
        record_degrade_reason(None);
        let sp3 = c_try!(require_ref(sp3, OP, "sp3"));
        let satellites = c_try!(satellite_tokens_from_c(OP, satellites, satellite_count));
        let mode = orbit_fit_validity_mode(permissive_ut1);
        let options = c_try!(orbit_fit_options_v2_from_c(OP, options, environment, mode));
        write_validated_orbit_fit_report(
            OP,
            out,
            out_degraded,
            sidereon::orbit_determination::fit_sp3_precise_orbits_with_validity(
                &sp3.inner,
                &satellites,
                &options,
                mode,
            ),
        )
    })
}

/// Fit every satellite declared in a parsed SP3 product
/// (`sidereon::orbit_determination::fit_all_sp3_precise_orbits`).
#[no_mangle]
pub unsafe extern "C" fn sidereon_fit_all_sp3_precise_orbits(
    sp3: *const SidereonSp3,
    options: *const SidereonOrbitFitOptionsV2,
    environment: *const SidereonStatePropagationEnvironment,
    out_report: *mut *mut SidereonOrbitFitReport,
) -> SidereonStatus {
    const OP: &str = "sidereon_fit_all_sp3_precise_orbits";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_report, OP, "out_report"));
        *out = ptr::null_mut();
        let sp3 = c_try!(require_ref(sp3, OP, "sp3"));
        let options = c_try!(orbit_fit_options_v2_from_c(
            OP,
            options,
            environment,
            ValidityMode::Strict
        ));
        match sidereon::orbit_determination::fit_all_sp3_precise_orbits(&sp3.inner, &options) {
            Ok(inner) => {
                write_boxed_handle(out, SidereonOrbitFitReport { inner });
                SidereonStatus::Ok
            }
            Err(err) => map_orbit_fit_error(OP, err),
        }
    })
}

/// Fit every satellite declared in a parsed SP3 product under an explicit UT1
/// validity mode (`sidereon::orbit_determination::fit_all_sp3_precise_orbits_with_validity`).
#[no_mangle]
pub unsafe extern "C" fn sidereon_fit_all_sp3_precise_orbits_with_validity(
    sp3: *const SidereonSp3,
    options: *const SidereonOrbitFitOptionsV2,
    environment: *const SidereonStatePropagationEnvironment,
    permissive_ut1: bool,
    out_report: *mut *mut SidereonOrbitFitReport,
    out_degraded: *mut bool,
) -> SidereonStatus {
    const OP: &str = "sidereon_fit_all_sp3_precise_orbits_with_validity";
    clear_outputs!(
        [out_report, out_degraded],
        [sp3, options, environment],
        [crate::environment_ranges(environment)]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_report, OP, "out_report"));
        *out = ptr::null_mut();
        if !out_degraded.is_null() {
            *out_degraded = false;
        }
        record_degrade_reason(None);
        let sp3 = c_try!(require_ref(sp3, OP, "sp3"));
        let mode = orbit_fit_validity_mode(permissive_ut1);
        let options = c_try!(orbit_fit_options_v2_from_c(OP, options, environment, mode));
        write_validated_orbit_fit_report(
            OP,
            out,
            out_degraded,
            sidereon::orbit_determination::fit_all_sp3_precise_orbits_with_validity(
                &sp3.inner, &options, mode,
            ),
        )
    })
}

/// Fit one satellite from an ECEF SP3 product under an explicit UT1 validity
/// mode (`sidereon::orbit_determination::fit_sp3_ecef_precise_orbit_with_validity`).
/// Pass NULL for `orientation_provider` to use the embedded TDB provider with `permissive_ut1`.
#[allow(clippy::too_many_arguments)]
#[no_mangle]
pub unsafe extern "C" fn sidereon_fit_sp3_ecef_precise_orbit_with_validity(
    sp3: *const SidereonSp3,
    sat_id: *const c_char,
    orientation_provider: *const SidereonIers2010EarthOrientationProvider,
    options: *const SidereonOrbitFitOptionsV2,
    environment: *const SidereonStatePropagationEnvironment,
    permissive_ut1: bool,
    out_report: *mut *mut SidereonOrbitFitReport,
    out_degraded: *mut bool,
) -> SidereonStatus {
    const OP: &str = "sidereon_fit_sp3_ecef_precise_orbit_with_validity";
    clear_outputs!(
        [out_report, out_degraded],
        [sp3, orientation_provider, options, environment],
        [
            crate::environment_ranges(environment),
            crate::text_ranges(crate::MAX_SATELLITE_TOKEN_BYTES, [sat_id])
        ]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_report, OP, "out_report"));
        *out = ptr::null_mut();
        if !out_degraded.is_null() {
            *out_degraded = false;
        }
        record_degrade_reason(None);
        let sp3 = c_try!(require_ref(sp3, OP, "sp3"));
        let sat = c_try!(parse_satellite_token(OP, sat_id));
        let mode = orbit_fit_validity_mode(permissive_ut1);
        let options = c_try!(orbit_fit_options_v2_from_c(OP, options, environment, mode));
        let embedded = TdbEarthOrientationProvider::new().with_validity(mode);
        let orientation: &dyn sidereon_core::astro::frames::EarthOrientationProvider =
            if orientation_provider.is_null() {
                &embedded
            } else {
                (*orientation_provider).inner.as_ref()
            };
        write_validated_orbit_fit_report(
            OP,
            out,
            out_degraded,
            sidereon::orbit_determination::fit_sp3_ecef_precise_orbit_with_validity(
                &sp3.inner,
                sat,
                orientation,
                &options,
                mode,
            ),
        )
    })
}

/// Fit selected satellites from an ECEF SP3 product under an explicit UT1
/// validity mode (`sidereon::orbit_determination::fit_sp3_ecef_precise_orbits_with_validity`).
#[allow(clippy::too_many_arguments)]
#[no_mangle]
pub unsafe extern "C" fn sidereon_fit_sp3_ecef_precise_orbits_with_validity(
    sp3: *const SidereonSp3,
    satellites: *const SidereonSatelliteToken,
    satellite_count: usize,
    orientation_provider: *const SidereonIers2010EarthOrientationProvider,
    options: *const SidereonOrbitFitOptionsV2,
    environment: *const SidereonStatePropagationEnvironment,
    permissive_ut1: bool,
    out_report: *mut *mut SidereonOrbitFitReport,
    out_degraded: *mut bool,
) -> SidereonStatus {
    const OP: &str = "sidereon_fit_sp3_ecef_precise_orbits_with_validity";
    clear_outputs!(
        [out_report, out_degraded],
        [sp3, satellites => satellite_count, orientation_provider, options, environment],
        [crate::environment_ranges(environment)]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_report, OP, "out_report"));
        *out = ptr::null_mut();
        if !out_degraded.is_null() {
            *out_degraded = false;
        }
        record_degrade_reason(None);
        let sp3 = c_try!(require_ref(sp3, OP, "sp3"));
        let satellites = c_try!(satellite_tokens_from_c(OP, satellites, satellite_count));
        let mode = orbit_fit_validity_mode(permissive_ut1);
        let options = c_try!(orbit_fit_options_v2_from_c(OP, options, environment, mode));
        let embedded = TdbEarthOrientationProvider::new().with_validity(mode);
        let orientation: &dyn sidereon_core::astro::frames::EarthOrientationProvider =
            if orientation_provider.is_null() {
                &embedded
            } else {
                (*orientation_provider).inner.as_ref()
            };
        write_validated_orbit_fit_report(
            OP,
            out,
            out_degraded,
            sidereon::orbit_determination::fit_sp3_ecef_precise_orbits_with_validity(
                &sp3.inner,
                &satellites,
                orientation,
                &options,
                mode,
            ),
        )
    })
}

/// Fit every satellite from an ECEF SP3 product under an explicit UT1 validity
/// mode (`sidereon::orbit_determination::fit_all_sp3_ecef_precise_orbits_with_validity`).
#[allow(clippy::too_many_arguments)]
#[no_mangle]
pub unsafe extern "C" fn sidereon_fit_all_sp3_ecef_precise_orbits_with_validity(
    sp3: *const SidereonSp3,
    orientation_provider: *const SidereonIers2010EarthOrientationProvider,
    options: *const SidereonOrbitFitOptionsV2,
    environment: *const SidereonStatePropagationEnvironment,
    permissive_ut1: bool,
    out_report: *mut *mut SidereonOrbitFitReport,
    out_degraded: *mut bool,
) -> SidereonStatus {
    const OP: &str = "sidereon_fit_all_sp3_ecef_precise_orbits_with_validity";
    clear_outputs!(
        [out_report, out_degraded],
        [sp3, orientation_provider, options, environment],
        [crate::environment_ranges(environment)]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_report, OP, "out_report"));
        *out = ptr::null_mut();
        if !out_degraded.is_null() {
            *out_degraded = false;
        }
        record_degrade_reason(None);
        let sp3 = c_try!(require_ref(sp3, OP, "sp3"));
        let mode = orbit_fit_validity_mode(permissive_ut1);
        let options = c_try!(orbit_fit_options_v2_from_c(OP, options, environment, mode));
        let embedded = TdbEarthOrientationProvider::new().with_validity(mode);
        let orientation: &dyn sidereon_core::astro::frames::EarthOrientationProvider =
            if orientation_provider.is_null() {
                &embedded
            } else {
                (*orientation_provider).inner.as_ref()
            };
        write_validated_orbit_fit_report(
            OP,
            out,
            out_degraded,
            sidereon::orbit_determination::fit_all_sp3_ecef_precise_orbits_with_validity(
                &sp3.inner,
                orientation,
                &options,
                mode,
            ),
        )
    })
}

/// Fit one satellite from precise-ephemeris samples under an explicit UT1
/// validity mode (`sidereon::orbit_determination::fit_precise_ephemeris_sample_orbit_with_validity`).
#[allow(clippy::too_many_arguments)]
#[no_mangle]
pub unsafe extern "C" fn sidereon_fit_precise_ephemeris_sample_orbit_with_validity(
    samples: *const SidereonPreciseEphemerisSample,
    count: usize,
    sat_id: *const c_char,
    options: *const SidereonOrbitFitOptionsV2,
    environment: *const SidereonStatePropagationEnvironment,
    permissive_ut1: bool,
    out_report: *mut *mut SidereonOrbitFitReport,
    out_degraded: *mut bool,
) -> SidereonStatus {
    const OP: &str = "sidereon_fit_precise_ephemeris_sample_orbit_with_validity";
    clear_outputs!(
        [out_report, out_degraded],
        [samples => count, options, environment],
        [
            crate::environment_ranges(environment),
            crate::text_ranges(crate::MAX_SATELLITE_TOKEN_BYTES, [sat_id])
        ]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_report, OP, "out_report"));
        *out = ptr::null_mut();
        if !out_degraded.is_null() {
            *out_degraded = false;
        }
        record_degrade_reason(None);
        let raw = c_try!(require_slice(samples, count, OP, "samples"));
        let mut parsed = Vec::with_capacity(raw.len());
        for sample in raw {
            parsed.push(c_try!(crate::precise::precise_sample_from_c(OP, sample)));
        }
        let sat = c_try!(parse_satellite_token(OP, sat_id));
        let mode = orbit_fit_validity_mode(permissive_ut1);
        let options = c_try!(orbit_fit_options_v2_from_c(OP, options, environment, mode));
        write_validated_orbit_fit_report(
            OP,
            out,
            out_degraded,
            sidereon::orbit_determination::fit_precise_ephemeris_sample_orbit_with_validity(
                &parsed, sat, &options, mode,
            ),
        )
    })
}

/// Fit one satellite from precise-ephemeris samples with a caller-supplied
/// initial state (`sidereon::orbit_determination::fit_precise_ephemeris_sample_orbit_with_initial_state`).
#[no_mangle]
pub unsafe extern "C" fn sidereon_fit_precise_ephemeris_sample_orbit_with_initial_state(
    samples: *const SidereonPreciseEphemerisSample,
    count: usize,
    sat_id: *const c_char,
    initial_state: *const SidereonCartesianState,
    options: *const SidereonOrbitFitOptionsV2,
    environment: *const SidereonStatePropagationEnvironment,
    out_report: *mut *mut SidereonOrbitFitReport,
) -> SidereonStatus {
    const OP: &str = "sidereon_fit_precise_ephemeris_sample_orbit_with_initial_state";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_report, OP, "out_report"));
        *out = ptr::null_mut();
        let raw = c_try!(require_slice(samples, count, OP, "samples"));
        let mut parsed = Vec::with_capacity(raw.len());
        for sample in raw {
            parsed.push(c_try!(crate::precise::precise_sample_from_c(OP, sample)));
        }
        let sat = c_try!(parse_satellite_token(OP, sat_id));
        let seed = c_try!(cartesian_state_from_c(OP, initial_state));
        let options = c_try!(orbit_fit_options_v2_from_c(
            OP,
            options,
            environment,
            ValidityMode::Strict
        ));
        match sidereon::orbit_determination::fit_precise_ephemeris_sample_orbit_with_initial_state(
            &parsed, sat, seed, &options,
        ) {
            Ok(inner) => {
                write_boxed_handle(out, SidereonOrbitFitReport { inner });
                SidereonStatus::Ok
            }
            Err(err) => map_orbit_fit_error(OP, err),
        }
    })
}

/// Fit one satellite from precise-ephemeris samples with an initial state and
/// explicit UT1 validity mode
/// (`sidereon::orbit_determination::fit_precise_ephemeris_sample_orbit_with_initial_state_with_validity`).
#[allow(clippy::too_many_arguments)]
#[no_mangle]
pub unsafe extern "C" fn sidereon_fit_precise_ephemeris_sample_orbit_with_initial_state_with_validity(
    samples: *const SidereonPreciseEphemerisSample,
    count: usize,
    sat_id: *const c_char,
    initial_state: *const SidereonCartesianState,
    options: *const SidereonOrbitFitOptionsV2,
    environment: *const SidereonStatePropagationEnvironment,
    permissive_ut1: bool,
    out_report: *mut *mut SidereonOrbitFitReport,
    out_degraded: *mut bool,
) -> SidereonStatus {
    const OP: &str = "sidereon_fit_precise_ephemeris_sample_orbit_with_initial_state_with_validity";
    clear_outputs!(
        [out_report, out_degraded],
        [samples => count, initial_state, options, environment],
        [
            crate::environment_ranges(environment),
            crate::text_ranges(crate::MAX_SATELLITE_TOKEN_BYTES, [sat_id])
        ]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_report, OP, "out_report"));
        *out = ptr::null_mut();
        if !out_degraded.is_null() {
            *out_degraded = false;
        }
        record_degrade_reason(None);
        let raw = c_try!(require_slice(samples, count, OP, "samples"));
        let mut parsed = Vec::with_capacity(raw.len());
        for sample in raw {
            parsed.push(c_try!(crate::precise::precise_sample_from_c(OP, sample)));
        }
        let sat = c_try!(parse_satellite_token(OP, sat_id));
        let seed = c_try!(cartesian_state_from_c(OP, initial_state));
        let mode = orbit_fit_validity_mode(permissive_ut1);
        let options = c_try!(orbit_fit_options_v2_from_c(OP, options, environment, mode));
        write_validated_orbit_fit_report(
            OP,
            out,
            out_degraded,
            sidereon::orbit_determination::fit_precise_ephemeris_sample_orbit_with_initial_state_with_validity(
                &parsed, sat, seed, &options, mode,
            ),
        )
    })
}

/// Fit selected satellites from precise-ephemeris samples
/// (`sidereon::orbit_determination::fit_precise_ephemeris_sample_orbits`).
#[no_mangle]
pub unsafe extern "C" fn sidereon_fit_precise_ephemeris_sample_orbits(
    samples: *const SidereonPreciseEphemerisSample,
    count: usize,
    satellites: *const SidereonSatelliteToken,
    satellite_count: usize,
    options: *const SidereonOrbitFitOptionsV2,
    environment: *const SidereonStatePropagationEnvironment,
    out_report: *mut *mut SidereonOrbitFitReport,
) -> SidereonStatus {
    const OP: &str = "sidereon_fit_precise_ephemeris_sample_orbits";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_report, OP, "out_report"));
        *out = ptr::null_mut();
        let raw = c_try!(require_slice(samples, count, OP, "samples"));
        let mut parsed = Vec::with_capacity(raw.len());
        for sample in raw {
            parsed.push(c_try!(crate::precise::precise_sample_from_c(OP, sample)));
        }
        let satellites = c_try!(satellite_tokens_from_c(OP, satellites, satellite_count));
        let options = c_try!(orbit_fit_options_v2_from_c(
            OP,
            options,
            environment,
            ValidityMode::Strict
        ));
        match sidereon::orbit_determination::fit_precise_ephemeris_sample_orbits(
            &parsed,
            &satellites,
            &options,
        ) {
            Ok(inner) => {
                write_boxed_handle(out, SidereonOrbitFitReport { inner });
                SidereonStatus::Ok
            }
            Err(err) => map_orbit_fit_error(OP, err),
        }
    })
}

/// Fit selected satellites from precise-ephemeris samples under an explicit UT1
/// validity mode (`sidereon::orbit_determination::fit_precise_ephemeris_sample_orbits_with_validity`).
#[allow(clippy::too_many_arguments)]
#[no_mangle]
pub unsafe extern "C" fn sidereon_fit_precise_ephemeris_sample_orbits_with_validity(
    samples: *const SidereonPreciseEphemerisSample,
    count: usize,
    satellites: *const SidereonSatelliteToken,
    satellite_count: usize,
    options: *const SidereonOrbitFitOptionsV2,
    environment: *const SidereonStatePropagationEnvironment,
    permissive_ut1: bool,
    out_report: *mut *mut SidereonOrbitFitReport,
    out_degraded: *mut bool,
) -> SidereonStatus {
    const OP: &str = "sidereon_fit_precise_ephemeris_sample_orbits_with_validity";
    clear_outputs!(
        [out_report, out_degraded],
        [samples => count, satellites => satellite_count, options, environment],
        [crate::environment_ranges(environment)]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_report, OP, "out_report"));
        *out = ptr::null_mut();
        if !out_degraded.is_null() {
            *out_degraded = false;
        }
        record_degrade_reason(None);
        let raw = c_try!(require_slice(samples, count, OP, "samples"));
        let mut parsed = Vec::with_capacity(raw.len());
        for sample in raw {
            parsed.push(c_try!(crate::precise::precise_sample_from_c(OP, sample)));
        }
        let satellites = c_try!(satellite_tokens_from_c(OP, satellites, satellite_count));
        let mode = orbit_fit_validity_mode(permissive_ut1);
        let options = c_try!(orbit_fit_options_v2_from_c(OP, options, environment, mode));
        write_validated_orbit_fit_report(
            OP,
            out,
            out_degraded,
            sidereon::orbit_determination::fit_precise_ephemeris_sample_orbits_with_validity(
                &parsed,
                &satellites,
                &options,
                mode,
            ),
        )
    })
}

/// Fit one satellite from oriented ECEF SP3 state samples
/// (`sidereon::orbit_determination::fit_precise_ephemeris_state_sample_orbit`).
#[no_mangle]
pub unsafe extern "C" fn sidereon_fit_precise_ephemeris_state_sample_orbit(
    samples: *const SidereonOrientedPreciseEphemerisStateSample,
    count: usize,
    sat_id: *const c_char,
    options: *const SidereonOrbitFitOptionsV2,
    environment: *const SidereonStatePropagationEnvironment,
    out_report: *mut *mut SidereonOrbitFitReport,
) -> SidereonStatus {
    const OP: &str = "sidereon_fit_precise_ephemeris_state_sample_orbit";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_report, OP, "out_report"));
        *out = ptr::null_mut();
        let parsed = c_try!(oriented_state_samples_from_c(OP, samples, count));
        let sat = c_try!(parse_satellite_token(OP, sat_id));
        let options = c_try!(orbit_fit_options_v2_from_c(
            OP,
            options,
            environment,
            ValidityMode::Strict
        ));
        match sidereon::orbit_determination::fit_precise_ephemeris_state_sample_orbit(
            &parsed, sat, &options,
        ) {
            Ok(inner) => {
                write_boxed_handle(out, SidereonOrbitFitReport { inner });
                SidereonStatus::Ok
            }
            Err(err) => map_orbit_fit_error(OP, err),
        }
    })
}

/// Fit one satellite from oriented ECEF SP3 state samples under an explicit UT1
/// validity mode (`sidereon::orbit_determination::fit_precise_ephemeris_state_sample_orbit_with_validity`).
#[allow(clippy::too_many_arguments)]
#[no_mangle]
pub unsafe extern "C" fn sidereon_fit_precise_ephemeris_state_sample_orbit_with_validity(
    samples: *const SidereonOrientedPreciseEphemerisStateSample,
    count: usize,
    sat_id: *const c_char,
    options: *const SidereonOrbitFitOptionsV2,
    environment: *const SidereonStatePropagationEnvironment,
    permissive_ut1: bool,
    out_report: *mut *mut SidereonOrbitFitReport,
    out_degraded: *mut bool,
) -> SidereonStatus {
    const OP: &str = "sidereon_fit_precise_ephemeris_state_sample_orbit_with_validity";
    clear_outputs!(
        [out_report, out_degraded],
        [samples => count, options, environment],
        [
            crate::environment_ranges(environment),
            crate::text_ranges(crate::MAX_SATELLITE_TOKEN_BYTES, [sat_id])
        ]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_report, OP, "out_report"));
        *out = ptr::null_mut();
        if !out_degraded.is_null() {
            *out_degraded = false;
        }
        record_degrade_reason(None);
        let parsed = c_try!(oriented_state_samples_from_c(OP, samples, count));
        let sat = c_try!(parse_satellite_token(OP, sat_id));
        let mode = orbit_fit_validity_mode(permissive_ut1);
        let options = c_try!(orbit_fit_options_v2_from_c(OP, options, environment, mode));
        write_validated_orbit_fit_report(
            OP,
            out,
            out_degraded,
            sidereon::orbit_determination::fit_precise_ephemeris_state_sample_orbit_with_validity(
                &parsed, sat, &options, mode,
            ),
        )
    })
}

/// Fit selected satellites from oriented ECEF SP3 state samples
/// (`sidereon::orbit_determination::fit_precise_ephemeris_state_sample_orbits`).
#[no_mangle]
pub unsafe extern "C" fn sidereon_fit_precise_ephemeris_state_sample_orbits(
    samples: *const SidereonOrientedPreciseEphemerisStateSample,
    count: usize,
    satellites: *const SidereonSatelliteToken,
    satellite_count: usize,
    options: *const SidereonOrbitFitOptionsV2,
    environment: *const SidereonStatePropagationEnvironment,
    out_report: *mut *mut SidereonOrbitFitReport,
) -> SidereonStatus {
    const OP: &str = "sidereon_fit_precise_ephemeris_state_sample_orbits";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_report, OP, "out_report"));
        *out = ptr::null_mut();
        let parsed = c_try!(oriented_state_samples_from_c(OP, samples, count));
        let satellites = c_try!(satellite_tokens_from_c(OP, satellites, satellite_count));
        let options = c_try!(orbit_fit_options_v2_from_c(
            OP,
            options,
            environment,
            ValidityMode::Strict
        ));
        match sidereon::orbit_determination::fit_precise_ephemeris_state_sample_orbits(
            &parsed,
            &satellites,
            &options,
        ) {
            Ok(inner) => {
                write_boxed_handle(out, SidereonOrbitFitReport { inner });
                SidereonStatus::Ok
            }
            Err(err) => map_orbit_fit_error(OP, err),
        }
    })
}

/// Fit selected satellites from oriented ECEF SP3 state samples under an
/// explicit UT1 validity mode
/// (`sidereon::orbit_determination::fit_precise_ephemeris_state_sample_orbits_with_validity`).
#[allow(clippy::too_many_arguments)]
#[no_mangle]
pub unsafe extern "C" fn sidereon_fit_precise_ephemeris_state_sample_orbits_with_validity(
    samples: *const SidereonOrientedPreciseEphemerisStateSample,
    count: usize,
    satellites: *const SidereonSatelliteToken,
    satellite_count: usize,
    options: *const SidereonOrbitFitOptionsV2,
    environment: *const SidereonStatePropagationEnvironment,
    permissive_ut1: bool,
    out_report: *mut *mut SidereonOrbitFitReport,
    out_degraded: *mut bool,
) -> SidereonStatus {
    const OP: &str = "sidereon_fit_precise_ephemeris_state_sample_orbits_with_validity";
    clear_outputs!(
        [out_report, out_degraded],
        [samples => count, satellites => satellite_count, options, environment],
        [crate::environment_ranges(environment)]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_report, OP, "out_report"));
        *out = ptr::null_mut();
        if !out_degraded.is_null() {
            *out_degraded = false;
        }
        record_degrade_reason(None);
        let parsed = c_try!(oriented_state_samples_from_c(OP, samples, count));
        let satellites = c_try!(satellite_tokens_from_c(OP, satellites, satellite_count));
        let mode = orbit_fit_validity_mode(permissive_ut1);
        let options = c_try!(orbit_fit_options_v2_from_c(OP, options, environment, mode));
        write_validated_orbit_fit_report(
            OP,
            out,
            out_degraded,
            sidereon::orbit_determination::fit_precise_ephemeris_state_sample_orbits_with_validity(
                &parsed,
                &satellites,
                &options,
                mode,
            ),
        )
    })
}

pub(crate) unsafe fn orbit_fit_options_v2_from_c(
    fn_name: &str,
    options: *const SidereonOrbitFitOptionsV2,
    environment: *const SidereonStatePropagationEnvironment,
    mode: ValidityMode,
) -> Result<sidereon_core::ephemeris::OrbitFitOptions, SidereonStatus> {
    if options.is_null() {
        return orbit_fit_options_from_c(fn_name, ptr::null(), Some(environment), mode);
    }
    let options = require_ref(options, fn_name, "options")?;
    let mut core = orbit_fit_options_from_c(fn_name, &options.base, Some(environment), mode)?;
    core.estimator = orbit_fit_estimator_from_c(fn_name, options.estimator)?;
    let default = sidereon_core::ephemeris::OrbitFitOptions::default();
    let linear_solve = trust_region_solve_from_c(fn_name, options.linear_solve)?;
    if options.estimator == SidereonOrbitFitEstimator::NormalizedQr as u32 {
        reject_unused(
            fn_name,
            "an estimator other than SIDEREON_ORBIT_FIT_ESTIMATOR_NORMALIZED_QR",
            &[
                (
                    "solver_gtol",
                    is_stated(options.base.solver_gtol, default.solver_options.gtol),
                ),
                (
                    "solver_ftol",
                    is_stated(options.base.solver_ftol, default.solver_options.ftol),
                ),
                (
                    "solver_xtol",
                    is_stated(options.base.solver_xtol, default.solver_options.xtol),
                ),
                (
                    "linear_solve",
                    options.linear_solve != 0 && linear_solve != default.linear_solve,
                ),
            ],
        )?;
    }
    core.linear_solve = linear_solve;
    if options.has_explicit_method {
        core.integrator_options.method = Some(crate::variational::integration_method_from_c(
            fn_name,
            options.explicit_method,
        )?);
    }
    Ok(core)
}

pub(crate) unsafe fn orbit_fit_options_v3_from_c(
    fn_name: &str,
    options: *const SidereonOrbitFitOptionsV3,
    environment: *const SidereonStatePropagationEnvironment,
    mode: ValidityMode,
) -> Result<sidereon_core::ephemeris::OrbitFitOptions, SidereonStatus> {
    if options.is_null() {
        return orbit_fit_options_from_c(fn_name, ptr::null(), Some(environment), mode);
    }
    let options = require_ref(options, fn_name, "options")?;
    if options.abi_version != SIDEREON_ORBIT_FIT_OPTIONS_V3_ABI {
        set_last_error(format!(
            "{fn_name}: unsupported SidereonOrbitFitOptionsV3 abi_version {}",
            options.abi_version
        ));
        return Err(SidereonStatus::InvalidArgument);
    }
    let thresholds = options.geometry_thresholds;
    if !thresholds.cond_cutoff.is_finite() || thresholds.cond_cutoff <= 0.0 {
        set_last_error(format!(
            "{fn_name}: geometry_thresholds.cond_cutoff must be finite and positive"
        ));
        return Err(SidereonStatus::InvalidArgument);
    }
    if !thresholds.gdop_cutoff.is_finite() || thresholds.gdop_cutoff <= 0.0 {
        set_last_error(format!(
            "{fn_name}: geometry_thresholds.gdop_cutoff must be finite and positive"
        ));
        return Err(SidereonStatus::InvalidArgument);
    }
    let mut core = orbit_fit_options_v2_from_c(fn_name, &options.base, environment, mode)?;
    core.geometry_thresholds = sidereon_core::geometry_quality::GeometryQualityThresholds {
        cond_cutoff: thresholds.cond_cutoff,
        gdop_cutoff: thresholds.gdop_cutoff,
    };
    Ok(core)
}

unsafe fn prepare_v3_report_outputs(
    fn_name: &str,
    out_report: *mut *mut SidereonOrbitFitReport,
    out_degraded: Option<*mut bool>,
    options: *const SidereonOrbitFitOptionsV3,
    environment: *const SidereonStatePropagationEnvironment,
) -> Result<*mut *mut SidereonOrbitFitReport, SidereonStatus> {
    let report_range = if out_report.is_null() {
        None
    } else {
        Some((
            checked_output_range(fn_name, out_report, 1, "out_report")?,
            "out_report",
        ))
    };
    let degraded_range = match out_degraded {
        Some(ptr) if !ptr.is_null() => Some((
            checked_output_range(fn_name, ptr, 1, "out_degraded")?,
            "out_degraded",
        )),
        _ => None,
    };
    reject_overlapping_optional_outputs(fn_name, &[report_range, degraded_range])?;
    let out = require_out(out_report, fn_name, "out_report")?;
    reject_output_overlaps_handle(fn_name, out, "out_report", options, "options")?;
    reject_output_overlaps_handle(fn_name, out, "out_report", environment, "environment")?;
    *out = ptr::null_mut();
    if let Some(degraded) = out_degraded {
        if !degraded.is_null() {
            *degraded = false;
        }
        record_degrade_reason(None);
    }
    Ok(out)
}

/// Fit one satellite from a parsed SP3 product using V3 orbit-fit options
/// (including `geometry_thresholds`) and an optional propagation environment.
///
/// Safety: `sp3` must be live; `sat_id` must be a NUL-terminated satellite token;
/// `options` and `environment` may be NULL for defaults; `out_report` must point
/// to disjoint writable handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_fit_sp3_precise_orbit_v3(
    sp3: *const SidereonSp3,
    sat_id: *const c_char,
    options: *const SidereonOrbitFitOptionsV3,
    environment: *const SidereonStatePropagationEnvironment,
    out_report: *mut *mut SidereonOrbitFitReport,
) -> SidereonStatus {
    const OP: &str = "sidereon_fit_sp3_precise_orbit_v3";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(prepare_v3_report_outputs(
            OP,
            out_report,
            None,
            options,
            environment
        ));
        c_try!(reject_output_overlaps_handle(
            OP,
            out,
            "out_report",
            sp3,
            "sp3"
        ));
        let sp3 = c_try!(require_ref(sp3, OP, "sp3"));
        let sat = c_try!(parse_satellite_token(OP, sat_id));
        let options = c_try!(orbit_fit_options_v3_from_c(
            OP,
            options,
            environment,
            ValidityMode::Strict
        ));
        match sidereon_core::ephemeris::fit_sp3_precise_orbit(&sp3.inner, sat, &options) {
            Ok(inner) => {
                write_boxed_handle(out, SidereonOrbitFitReport { inner });
                SidereonStatus::Ok
            }
            Err(err) => map_orbit_fit_error(OP, err),
        }
    })
}

/// Fit one satellite from a parsed SP3 product using V3 orbit-fit options under
/// an explicit UT1 validity mode.
///
/// Safety: `sp3` must be live; `sat_id` must be a NUL-terminated satellite token;
/// `options`, `environment`, and `out_degraded` may be NULL; `out_report` must
/// point to disjoint writable handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_fit_sp3_precise_orbit_with_validity_v3(
    sp3: *const SidereonSp3,
    sat_id: *const c_char,
    options: *const SidereonOrbitFitOptionsV3,
    environment: *const SidereonStatePropagationEnvironment,
    permissive_ut1: bool,
    out_report: *mut *mut SidereonOrbitFitReport,
    out_degraded: *mut bool,
) -> SidereonStatus {
    const OP: &str = "sidereon_fit_sp3_precise_orbit_with_validity_v3";
    clear_outputs!(
        [out_report, out_degraded],
        [sp3, options, environment],
        [
            crate::environment_ranges(environment),
            crate::text_ranges(crate::MAX_SATELLITE_TOKEN_BYTES, [sat_id])
        ]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(prepare_v3_report_outputs(
            OP,
            out_report,
            Some(out_degraded),
            options,
            environment,
        ));
        c_try!(reject_output_overlaps_handle(
            OP,
            out,
            "out_report",
            sp3,
            "sp3"
        ));
        let sp3 = c_try!(require_ref(sp3, OP, "sp3"));
        let sat = c_try!(parse_satellite_token(OP, sat_id));
        let mode = orbit_fit_validity_mode(permissive_ut1);
        let options = c_try!(orbit_fit_options_v3_from_c(OP, options, environment, mode));
        write_validated_orbit_fit_report(
            OP,
            out,
            out_degraded,
            sidereon::orbit_determination::fit_sp3_precise_orbit_with_validity(
                &sp3.inner, sat, &options, mode,
            ),
        )
    })
}

/// Fit one satellite from a parsed SP3 product with an explicit arc-start
/// initial-state seed using V3 orbit-fit options.
///
/// Safety: `sp3` must be live; `sat_id` must be a NUL-terminated satellite token;
/// `initial_state` must be readable; `options` and `environment` may be NULL;
/// `out_report` must point to disjoint writable handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_fit_sp3_precise_orbit_with_initial_state_v3(
    sp3: *const SidereonSp3,
    sat_id: *const c_char,
    initial_state: *const SidereonCartesianState,
    options: *const SidereonOrbitFitOptionsV3,
    environment: *const SidereonStatePropagationEnvironment,
    out_report: *mut *mut SidereonOrbitFitReport,
) -> SidereonStatus {
    const OP: &str = "sidereon_fit_sp3_precise_orbit_with_initial_state_v3";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(prepare_v3_report_outputs(
            OP,
            out_report,
            None,
            options,
            environment
        ));
        c_try!(reject_output_overlaps_handle(
            OP,
            out,
            "out_report",
            sp3,
            "sp3"
        ));
        c_try!(reject_output_overlaps_handle(
            OP,
            out,
            "out_report",
            initial_state,
            "initial_state",
        ));
        let sp3 = c_try!(require_ref(sp3, OP, "sp3"));
        let sat = c_try!(parse_satellite_token(OP, sat_id));
        let seed = c_try!(cartesian_state_from_c(OP, initial_state));
        let options = c_try!(orbit_fit_options_v3_from_c(
            OP,
            options,
            environment,
            ValidityMode::Strict
        ));
        match sidereon::orbit_determination::fit_sp3_precise_orbit_with_initial_state(
            &sp3.inner, sat, seed, &options,
        ) {
            Ok(inner) => {
                write_boxed_handle(out, SidereonOrbitFitReport { inner });
                SidereonStatus::Ok
            }
            Err(err) => map_orbit_fit_error(OP, err),
        }
    })
}

/// Fit one satellite from a parsed SP3 product with an explicit initial-state
/// seed and UT1 validity mode using V3 orbit-fit options.
///
/// Safety: `sp3` must be live; `sat_id` must be a NUL-terminated satellite token;
/// `initial_state` must be readable; `options`, `environment`, and `out_degraded`
/// may be NULL; `out_report` must point to disjoint writable handle storage.
#[allow(clippy::too_many_arguments)]
#[no_mangle]
pub unsafe extern "C" fn sidereon_fit_sp3_precise_orbit_with_initial_state_with_validity_v3(
    sp3: *const SidereonSp3,
    sat_id: *const c_char,
    initial_state: *const SidereonCartesianState,
    options: *const SidereonOrbitFitOptionsV3,
    environment: *const SidereonStatePropagationEnvironment,
    permissive_ut1: bool,
    out_report: *mut *mut SidereonOrbitFitReport,
    out_degraded: *mut bool,
) -> SidereonStatus {
    const OP: &str = "sidereon_fit_sp3_precise_orbit_with_initial_state_with_validity_v3";
    clear_outputs!(
        [out_report, out_degraded],
        [sp3, initial_state, options, environment],
        [
            crate::environment_ranges(environment),
            crate::text_ranges(crate::MAX_SATELLITE_TOKEN_BYTES, [sat_id])
        ]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(prepare_v3_report_outputs(
            OP,
            out_report,
            Some(out_degraded),
            options,
            environment,
        ));
        c_try!(reject_output_overlaps_handle(
            OP,
            out,
            "out_report",
            sp3,
            "sp3"
        ));
        c_try!(reject_output_overlaps_handle(
            OP,
            out,
            "out_report",
            initial_state,
            "initial_state",
        ));
        let sp3 = c_try!(require_ref(sp3, OP, "sp3"));
        let sat = c_try!(parse_satellite_token(OP, sat_id));
        let seed = c_try!(cartesian_state_from_c(OP, initial_state));
        let mode = orbit_fit_validity_mode(permissive_ut1);
        let options = c_try!(orbit_fit_options_v3_from_c(OP, options, environment, mode));
        write_validated_orbit_fit_report(
            OP,
            out,
            out_degraded,
            sidereon::orbit_determination::fit_sp3_precise_orbit_with_initial_state_with_validity(
                &sp3.inner, sat, seed, &options, mode,
            ),
        )
    })
}

/// Fit selected satellites from a parsed SP3 product using V3 orbit-fit options.
///
/// Safety: `sp3` must be live; `satellites` points to `satellite_count` tokens;
/// `options` and `environment` may be NULL; `out_report` must point to disjoint
/// writable handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_fit_sp3_precise_orbits_v3(
    sp3: *const SidereonSp3,
    satellites: *const SidereonSatelliteToken,
    satellite_count: usize,
    options: *const SidereonOrbitFitOptionsV3,
    environment: *const SidereonStatePropagationEnvironment,
    out_report: *mut *mut SidereonOrbitFitReport,
) -> SidereonStatus {
    const OP: &str = "sidereon_fit_sp3_precise_orbits_v3";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(prepare_v3_report_outputs(
            OP,
            out_report,
            None,
            options,
            environment
        ));
        c_try!(reject_output_overlaps_handle(
            OP,
            out,
            "out_report",
            sp3,
            "sp3"
        ));
        let sp3 = c_try!(require_ref(sp3, OP, "sp3"));
        let satellites = c_try!(satellite_tokens_from_c(OP, satellites, satellite_count));
        let options = c_try!(orbit_fit_options_v3_from_c(
            OP,
            options,
            environment,
            ValidityMode::Strict
        ));
        match sidereon::orbit_determination::fit_sp3_precise_orbits(
            &sp3.inner,
            &satellites,
            &options,
        ) {
            Ok(inner) => {
                write_boxed_handle(out, SidereonOrbitFitReport { inner });
                SidereonStatus::Ok
            }
            Err(err) => map_orbit_fit_error(OP, err),
        }
    })
}

/// Fit selected satellites from a parsed SP3 product using V3 orbit-fit options
/// under an explicit UT1 validity mode.
///
/// Safety: `sp3` must be live; `satellites` points to `satellite_count` tokens;
/// `options`, `environment`, and `out_degraded` may be NULL; `out_report` must
/// point to disjoint writable handle storage.
#[allow(clippy::too_many_arguments)]
#[no_mangle]
pub unsafe extern "C" fn sidereon_fit_sp3_precise_orbits_with_validity_v3(
    sp3: *const SidereonSp3,
    satellites: *const SidereonSatelliteToken,
    satellite_count: usize,
    options: *const SidereonOrbitFitOptionsV3,
    environment: *const SidereonStatePropagationEnvironment,
    permissive_ut1: bool,
    out_report: *mut *mut SidereonOrbitFitReport,
    out_degraded: *mut bool,
) -> SidereonStatus {
    const OP: &str = "sidereon_fit_sp3_precise_orbits_with_validity_v3";
    clear_outputs!(
        [out_report, out_degraded],
        [sp3, satellites => satellite_count, options, environment],
        [crate::environment_ranges(environment)]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(prepare_v3_report_outputs(
            OP,
            out_report,
            Some(out_degraded),
            options,
            environment,
        ));
        c_try!(reject_output_overlaps_handle(
            OP,
            out,
            "out_report",
            sp3,
            "sp3"
        ));
        let sp3 = c_try!(require_ref(sp3, OP, "sp3"));
        let satellites = c_try!(satellite_tokens_from_c(OP, satellites, satellite_count));
        let mode = orbit_fit_validity_mode(permissive_ut1);
        let options = c_try!(orbit_fit_options_v3_from_c(OP, options, environment, mode));
        write_validated_orbit_fit_report(
            OP,
            out,
            out_degraded,
            sidereon::orbit_determination::fit_sp3_precise_orbits_with_validity(
                &sp3.inner,
                &satellites,
                &options,
                mode,
            ),
        )
    })
}

/// Fit every satellite declared in a parsed SP3 product using V3 orbit-fit options.
///
/// Safety: `sp3` must be live; `options` and `environment` may be NULL;
/// `out_report` must point to disjoint writable handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_fit_all_sp3_precise_orbits_v3(
    sp3: *const SidereonSp3,
    options: *const SidereonOrbitFitOptionsV3,
    environment: *const SidereonStatePropagationEnvironment,
    out_report: *mut *mut SidereonOrbitFitReport,
) -> SidereonStatus {
    const OP: &str = "sidereon_fit_all_sp3_precise_orbits_v3";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(prepare_v3_report_outputs(
            OP,
            out_report,
            None,
            options,
            environment
        ));
        c_try!(reject_output_overlaps_handle(
            OP,
            out,
            "out_report",
            sp3,
            "sp3"
        ));
        let sp3 = c_try!(require_ref(sp3, OP, "sp3"));
        let options = c_try!(orbit_fit_options_v3_from_c(
            OP,
            options,
            environment,
            ValidityMode::Strict
        ));
        match sidereon::orbit_determination::fit_all_sp3_precise_orbits(&sp3.inner, &options) {
            Ok(inner) => {
                write_boxed_handle(out, SidereonOrbitFitReport { inner });
                SidereonStatus::Ok
            }
            Err(err) => map_orbit_fit_error(OP, err),
        }
    })
}

/// Fit every satellite declared in a parsed SP3 product using V3 orbit-fit
/// options under an explicit UT1 validity mode.
///
/// Safety: `sp3` must be live; `options`, `environment`, and `out_degraded` may
/// be NULL; `out_report` must point to disjoint writable handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_fit_all_sp3_precise_orbits_with_validity_v3(
    sp3: *const SidereonSp3,
    options: *const SidereonOrbitFitOptionsV3,
    environment: *const SidereonStatePropagationEnvironment,
    permissive_ut1: bool,
    out_report: *mut *mut SidereonOrbitFitReport,
    out_degraded: *mut bool,
) -> SidereonStatus {
    const OP: &str = "sidereon_fit_all_sp3_precise_orbits_with_validity_v3";
    clear_outputs!(
        [out_report, out_degraded],
        [sp3, options, environment],
        [crate::environment_ranges(environment)]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(prepare_v3_report_outputs(
            OP,
            out_report,
            Some(out_degraded),
            options,
            environment,
        ));
        c_try!(reject_output_overlaps_handle(
            OP,
            out,
            "out_report",
            sp3,
            "sp3"
        ));
        let sp3 = c_try!(require_ref(sp3, OP, "sp3"));
        let mode = orbit_fit_validity_mode(permissive_ut1);
        let options = c_try!(orbit_fit_options_v3_from_c(OP, options, environment, mode));
        write_validated_orbit_fit_report(
            OP,
            out,
            out_degraded,
            sidereon::orbit_determination::fit_all_sp3_precise_orbits_with_validity(
                &sp3.inner, &options, mode,
            ),
        )
    })
}

/// Fit one satellite from a parsed ECEF SP3 product using V3 orbit-fit options
/// and an optional propagation environment.
///
/// Safety: `sp3` must be live; `sat_id` must be a NUL-terminated satellite token;
/// `options` and `environment` may be NULL; `out_report` must point to disjoint
/// writable handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_fit_sp3_ecef_precise_orbit_v3(
    sp3: *const SidereonSp3,
    sat_id: *const c_char,
    options: *const SidereonOrbitFitOptionsV3,
    environment: *const SidereonStatePropagationEnvironment,
    out_report: *mut *mut SidereonOrbitFitReport,
) -> SidereonStatus {
    const OP: &str = "sidereon_fit_sp3_ecef_precise_orbit_v3";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(prepare_v3_report_outputs(
            OP,
            out_report,
            None,
            options,
            environment
        ));
        c_try!(reject_output_overlaps_handle(
            OP,
            out,
            "out_report",
            sp3,
            "sp3"
        ));
        let sp3 = c_try!(require_ref(sp3, OP, "sp3"));
        let sat = c_try!(parse_satellite_token(OP, sat_id));
        let options = c_try!(orbit_fit_options_v3_from_c(
            OP,
            options,
            environment,
            ValidityMode::Strict
        ));
        let orientation = TdbEarthOrientationProvider::new();
        match sidereon_core::ephemeris::fit_sp3_ecef_precise_orbit(
            &sp3.inner,
            sat,
            &orientation,
            &options,
        ) {
            Ok(inner) => {
                write_boxed_handle(out, SidereonOrbitFitReport { inner });
                SidereonStatus::Ok
            }
            Err(err) => map_orbit_fit_error(OP, err),
        }
    })
}

/// Fit one satellite from an ECEF SP3 product using V3 orbit-fit options under
/// an explicit UT1 validity mode. Pass NULL for `orientation_provider` to use
/// the embedded TDB provider with `permissive_ut1`.
///
/// Safety: `sp3` must be live; `sat_id` must be a NUL-terminated satellite token;
/// `orientation_provider`, `options`, `environment`, and `out_degraded` may be
/// NULL; `out_report` must point to disjoint writable handle storage.
#[allow(clippy::too_many_arguments)]
#[no_mangle]
pub unsafe extern "C" fn sidereon_fit_sp3_ecef_precise_orbit_with_validity_v3(
    sp3: *const SidereonSp3,
    sat_id: *const c_char,
    orientation_provider: *const SidereonIers2010EarthOrientationProvider,
    options: *const SidereonOrbitFitOptionsV3,
    environment: *const SidereonStatePropagationEnvironment,
    permissive_ut1: bool,
    out_report: *mut *mut SidereonOrbitFitReport,
    out_degraded: *mut bool,
) -> SidereonStatus {
    const OP: &str = "sidereon_fit_sp3_ecef_precise_orbit_with_validity_v3";
    clear_outputs!(
        [out_report, out_degraded],
        [sp3, orientation_provider, options, environment],
        [
            crate::environment_ranges(environment),
            crate::text_ranges(crate::MAX_SATELLITE_TOKEN_BYTES, [sat_id])
        ]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(prepare_v3_report_outputs(
            OP,
            out_report,
            Some(out_degraded),
            options,
            environment,
        ));
        c_try!(reject_output_overlaps_handle(
            OP,
            out,
            "out_report",
            sp3,
            "sp3"
        ));
        c_try!(reject_output_overlaps_handle(
            OP,
            out,
            "out_report",
            orientation_provider,
            "orientation_provider",
        ));
        let sp3 = c_try!(require_ref(sp3, OP, "sp3"));
        let sat = c_try!(parse_satellite_token(OP, sat_id));
        let mode = orbit_fit_validity_mode(permissive_ut1);
        let options = c_try!(orbit_fit_options_v3_from_c(OP, options, environment, mode));
        let embedded = TdbEarthOrientationProvider::new().with_validity(mode);
        let orientation: &dyn sidereon_core::astro::frames::EarthOrientationProvider =
            if orientation_provider.is_null() {
                &embedded
            } else {
                (*orientation_provider).inner.as_ref()
            };
        write_validated_orbit_fit_report(
            OP,
            out,
            out_degraded,
            sidereon::orbit_determination::fit_sp3_ecef_precise_orbit_with_validity(
                &sp3.inner,
                sat,
                orientation,
                &options,
                mode,
            ),
        )
    })
}

/// Fit selected satellites from a parsed ECEF SP3 product using V3 orbit-fit
/// options and an optional propagation environment.
///
/// Safety: `sp3` must be live; `satellites` points to `satellite_count` tokens;
/// `options` and `environment` may be NULL; `out_report` must point to disjoint
/// writable handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_fit_sp3_ecef_precise_orbits_v3(
    sp3: *const SidereonSp3,
    satellites: *const SidereonSatelliteToken,
    satellite_count: usize,
    options: *const SidereonOrbitFitOptionsV3,
    environment: *const SidereonStatePropagationEnvironment,
    out_report: *mut *mut SidereonOrbitFitReport,
) -> SidereonStatus {
    const OP: &str = "sidereon_fit_sp3_ecef_precise_orbits_v3";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(prepare_v3_report_outputs(
            OP,
            out_report,
            None,
            options,
            environment
        ));
        c_try!(reject_output_overlaps_handle(
            OP,
            out,
            "out_report",
            sp3,
            "sp3"
        ));
        let sp3 = c_try!(require_ref(sp3, OP, "sp3"));
        let satellites = c_try!(satellite_tokens_from_c(OP, satellites, satellite_count));
        let options = c_try!(orbit_fit_options_v3_from_c(
            OP,
            options,
            environment,
            ValidityMode::Strict
        ));
        let orientation = TdbEarthOrientationProvider::new();
        match sidereon_core::ephemeris::fit_sp3_ecef_precise_orbits(
            &sp3.inner,
            &satellites,
            &orientation,
            &options,
        ) {
            Ok(inner) => {
                write_boxed_handle(out, SidereonOrbitFitReport { inner });
                SidereonStatus::Ok
            }
            Err(err) => map_orbit_fit_error(OP, err),
        }
    })
}

/// Fit selected satellites from an ECEF SP3 product using V3 orbit-fit options
/// under an explicit UT1 validity mode.
///
/// Safety: `sp3` must be live; `satellites` points to `satellite_count` tokens;
/// `orientation_provider`, `options`, `environment`, and `out_degraded` may be
/// NULL; `out_report` must point to disjoint writable handle storage.
#[allow(clippy::too_many_arguments)]
#[no_mangle]
pub unsafe extern "C" fn sidereon_fit_sp3_ecef_precise_orbits_with_validity_v3(
    sp3: *const SidereonSp3,
    satellites: *const SidereonSatelliteToken,
    satellite_count: usize,
    orientation_provider: *const SidereonIers2010EarthOrientationProvider,
    options: *const SidereonOrbitFitOptionsV3,
    environment: *const SidereonStatePropagationEnvironment,
    permissive_ut1: bool,
    out_report: *mut *mut SidereonOrbitFitReport,
    out_degraded: *mut bool,
) -> SidereonStatus {
    const OP: &str = "sidereon_fit_sp3_ecef_precise_orbits_with_validity_v3";
    clear_outputs!(
        [out_report, out_degraded],
        [sp3, satellites => satellite_count, orientation_provider, options, environment],
        [crate::environment_ranges(environment)]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(prepare_v3_report_outputs(
            OP,
            out_report,
            Some(out_degraded),
            options,
            environment,
        ));
        c_try!(reject_output_overlaps_handle(
            OP,
            out,
            "out_report",
            sp3,
            "sp3"
        ));
        c_try!(reject_output_overlaps_handle(
            OP,
            out,
            "out_report",
            orientation_provider,
            "orientation_provider",
        ));
        let sp3 = c_try!(require_ref(sp3, OP, "sp3"));
        let satellites = c_try!(satellite_tokens_from_c(OP, satellites, satellite_count));
        let mode = orbit_fit_validity_mode(permissive_ut1);
        let options = c_try!(orbit_fit_options_v3_from_c(OP, options, environment, mode));
        let embedded = TdbEarthOrientationProvider::new().with_validity(mode);
        let orientation: &dyn sidereon_core::astro::frames::EarthOrientationProvider =
            if orientation_provider.is_null() {
                &embedded
            } else {
                (*orientation_provider).inner.as_ref()
            };
        write_validated_orbit_fit_report(
            OP,
            out,
            out_degraded,
            sidereon::orbit_determination::fit_sp3_ecef_precise_orbits_with_validity(
                &sp3.inner,
                &satellites,
                orientation,
                &options,
                mode,
            ),
        )
    })
}

/// Fit every satellite from a parsed ECEF SP3 product using V3 orbit-fit
/// options and an optional propagation environment.
///
/// Safety: `sp3` must be live; `options` and `environment` may be NULL;
/// `out_report` must point to disjoint writable handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_fit_all_sp3_ecef_precise_orbits_v3(
    sp3: *const SidereonSp3,
    options: *const SidereonOrbitFitOptionsV3,
    environment: *const SidereonStatePropagationEnvironment,
    out_report: *mut *mut SidereonOrbitFitReport,
) -> SidereonStatus {
    const OP: &str = "sidereon_fit_all_sp3_ecef_precise_orbits_v3";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(prepare_v3_report_outputs(
            OP,
            out_report,
            None,
            options,
            environment
        ));
        c_try!(reject_output_overlaps_handle(
            OP,
            out,
            "out_report",
            sp3,
            "sp3"
        ));
        let sp3 = c_try!(require_ref(sp3, OP, "sp3"));
        let options = c_try!(orbit_fit_options_v3_from_c(
            OP,
            options,
            environment,
            ValidityMode::Strict
        ));
        let orientation = TdbEarthOrientationProvider::new();
        match sidereon_core::ephemeris::fit_all_sp3_ecef_precise_orbits(
            &sp3.inner,
            &orientation,
            &options,
        ) {
            Ok(inner) => {
                write_boxed_handle(out, SidereonOrbitFitReport { inner });
                SidereonStatus::Ok
            }
            Err(err) => map_orbit_fit_error(OP, err),
        }
    })
}

/// Fit every satellite from an ECEF SP3 product using V3 orbit-fit options
/// under an explicit UT1 validity mode.
///
/// Safety: `sp3` must be live; `orientation_provider`, `options`, `environment`,
/// and `out_degraded` may be NULL; `out_report` must point to disjoint writable
/// handle storage.
#[allow(clippy::too_many_arguments)]
#[no_mangle]
pub unsafe extern "C" fn sidereon_fit_all_sp3_ecef_precise_orbits_with_validity_v3(
    sp3: *const SidereonSp3,
    orientation_provider: *const SidereonIers2010EarthOrientationProvider,
    options: *const SidereonOrbitFitOptionsV3,
    environment: *const SidereonStatePropagationEnvironment,
    permissive_ut1: bool,
    out_report: *mut *mut SidereonOrbitFitReport,
    out_degraded: *mut bool,
) -> SidereonStatus {
    const OP: &str = "sidereon_fit_all_sp3_ecef_precise_orbits_with_validity_v3";
    clear_outputs!(
        [out_report, out_degraded],
        [sp3, orientation_provider, options, environment],
        [crate::environment_ranges(environment)]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(prepare_v3_report_outputs(
            OP,
            out_report,
            Some(out_degraded),
            options,
            environment,
        ));
        c_try!(reject_output_overlaps_handle(
            OP,
            out,
            "out_report",
            sp3,
            "sp3"
        ));
        c_try!(reject_output_overlaps_handle(
            OP,
            out,
            "out_report",
            orientation_provider,
            "orientation_provider",
        ));
        let sp3 = c_try!(require_ref(sp3, OP, "sp3"));
        let mode = orbit_fit_validity_mode(permissive_ut1);
        let options = c_try!(orbit_fit_options_v3_from_c(OP, options, environment, mode));
        let embedded = TdbEarthOrientationProvider::new().with_validity(mode);
        let orientation: &dyn sidereon_core::astro::frames::EarthOrientationProvider =
            if orientation_provider.is_null() {
                &embedded
            } else {
                (*orientation_provider).inner.as_ref()
            };
        write_validated_orbit_fit_report(
            OP,
            out,
            out_degraded,
            sidereon::orbit_determination::fit_all_sp3_ecef_precise_orbits_with_validity(
                &sp3.inner,
                orientation,
                &options,
                mode,
            ),
        )
    })
}

/// Fit one satellite from canonical precise-ephemeris samples using V3
/// orbit-fit options and an optional propagation environment.
///
/// Safety: `samples` points to `count` sample structs; `sat_id` must be a
/// NUL-terminated satellite token; `options` and `environment` may be NULL;
/// `out_report` must point to disjoint writable handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_fit_precise_ephemeris_sample_orbit_v3(
    samples: *const SidereonPreciseEphemerisSample,
    count: usize,
    sat_id: *const c_char,
    options: *const SidereonOrbitFitOptionsV3,
    environment: *const SidereonStatePropagationEnvironment,
    out_report: *mut *mut SidereonOrbitFitReport,
) -> SidereonStatus {
    const OP: &str = "sidereon_fit_precise_ephemeris_sample_orbit_v3";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(prepare_v3_report_outputs(
            OP,
            out_report,
            None,
            options,
            environment
        ));
        let raw = c_try!(require_slice(samples, count, OP, "samples"));
        let mut parsed = Vec::with_capacity(raw.len());
        for sample in raw {
            parsed.push(c_try!(crate::precise::precise_sample_from_c(OP, sample)));
        }
        let sat = c_try!(parse_satellite_token(OP, sat_id));
        let options = c_try!(orbit_fit_options_v3_from_c(
            OP,
            options,
            environment,
            ValidityMode::Strict
        ));
        match sidereon_core::ephemeris::fit_precise_ephemeris_sample_orbit(&parsed, sat, &options) {
            Ok(inner) => {
                write_boxed_handle(out, SidereonOrbitFitReport { inner });
                SidereonStatus::Ok
            }
            Err(err) => map_orbit_fit_error(OP, err),
        }
    })
}

/// Fit one satellite from precise-ephemeris samples using V3 orbit-fit options
/// under an explicit UT1 validity mode.
///
/// Safety: `samples` points to `count` sample structs; `sat_id` must be a
/// NUL-terminated satellite token; `options`, `environment`, and `out_degraded`
/// may be NULL; `out_report` must point to disjoint writable handle storage.
#[allow(clippy::too_many_arguments)]
#[no_mangle]
pub unsafe extern "C" fn sidereon_fit_precise_ephemeris_sample_orbit_with_validity_v3(
    samples: *const SidereonPreciseEphemerisSample,
    count: usize,
    sat_id: *const c_char,
    options: *const SidereonOrbitFitOptionsV3,
    environment: *const SidereonStatePropagationEnvironment,
    permissive_ut1: bool,
    out_report: *mut *mut SidereonOrbitFitReport,
    out_degraded: *mut bool,
) -> SidereonStatus {
    const OP: &str = "sidereon_fit_precise_ephemeris_sample_orbit_with_validity_v3";
    clear_outputs!(
        [out_report, out_degraded],
        [samples => count, options, environment],
        [
            crate::environment_ranges(environment),
            crate::text_ranges(crate::MAX_SATELLITE_TOKEN_BYTES, [sat_id])
        ]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(prepare_v3_report_outputs(
            OP,
            out_report,
            Some(out_degraded),
            options,
            environment,
        ));
        let raw = c_try!(require_slice(samples, count, OP, "samples"));
        let mut parsed = Vec::with_capacity(raw.len());
        for sample in raw {
            parsed.push(c_try!(crate::precise::precise_sample_from_c(OP, sample)));
        }
        let sat = c_try!(parse_satellite_token(OP, sat_id));
        let mode = orbit_fit_validity_mode(permissive_ut1);
        let options = c_try!(orbit_fit_options_v3_from_c(OP, options, environment, mode));
        write_validated_orbit_fit_report(
            OP,
            out,
            out_degraded,
            sidereon::orbit_determination::fit_precise_ephemeris_sample_orbit_with_validity(
                &parsed, sat, &options, mode,
            ),
        )
    })
}

/// Fit one satellite from precise-ephemeris samples with a caller-supplied
/// initial state using V3 orbit-fit options.
///
/// Safety: `samples` points to `count` sample structs; `sat_id` must be a
/// NUL-terminated satellite token; `initial_state` must be readable; `options`
/// and `environment` may be NULL; `out_report` must point to disjoint writable
/// handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_fit_precise_ephemeris_sample_orbit_with_initial_state_v3(
    samples: *const SidereonPreciseEphemerisSample,
    count: usize,
    sat_id: *const c_char,
    initial_state: *const SidereonCartesianState,
    options: *const SidereonOrbitFitOptionsV3,
    environment: *const SidereonStatePropagationEnvironment,
    out_report: *mut *mut SidereonOrbitFitReport,
) -> SidereonStatus {
    const OP: &str = "sidereon_fit_precise_ephemeris_sample_orbit_with_initial_state_v3";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(prepare_v3_report_outputs(
            OP,
            out_report,
            None,
            options,
            environment
        ));
        c_try!(reject_output_overlaps_handle(
            OP,
            out,
            "out_report",
            initial_state,
            "initial_state",
        ));
        let raw = c_try!(require_slice(samples, count, OP, "samples"));
        let mut parsed = Vec::with_capacity(raw.len());
        for sample in raw {
            parsed.push(c_try!(crate::precise::precise_sample_from_c(OP, sample)));
        }
        let sat = c_try!(parse_satellite_token(OP, sat_id));
        let seed = c_try!(cartesian_state_from_c(OP, initial_state));
        let options = c_try!(orbit_fit_options_v3_from_c(
            OP,
            options,
            environment,
            ValidityMode::Strict
        ));
        match sidereon::orbit_determination::fit_precise_ephemeris_sample_orbit_with_initial_state(
            &parsed, sat, seed, &options,
        ) {
            Ok(inner) => {
                write_boxed_handle(out, SidereonOrbitFitReport { inner });
                SidereonStatus::Ok
            }
            Err(err) => map_orbit_fit_error(OP, err),
        }
    })
}

/// Fit one satellite from precise-ephemeris samples with an initial state and
/// explicit UT1 validity mode using V3 orbit-fit options.
///
/// Safety: `samples` points to `count` sample structs; `sat_id` must be a
/// NUL-terminated satellite token; `initial_state` must be readable; `options`,
/// `environment`, and `out_degraded` may be NULL; `out_report` must point to
/// disjoint writable handle storage.
#[allow(clippy::too_many_arguments)]
#[no_mangle]
pub unsafe extern "C" fn sidereon_fit_precise_ephemeris_sample_orbit_with_initial_state_with_validity_v3(
    samples: *const SidereonPreciseEphemerisSample,
    count: usize,
    sat_id: *const c_char,
    initial_state: *const SidereonCartesianState,
    options: *const SidereonOrbitFitOptionsV3,
    environment: *const SidereonStatePropagationEnvironment,
    permissive_ut1: bool,
    out_report: *mut *mut SidereonOrbitFitReport,
    out_degraded: *mut bool,
) -> SidereonStatus {
    const OP: &str =
        "sidereon_fit_precise_ephemeris_sample_orbit_with_initial_state_with_validity_v3";
    clear_outputs!(
        [out_report, out_degraded],
        [samples => count, initial_state, options, environment],
        [
            crate::environment_ranges(environment),
            crate::text_ranges(crate::MAX_SATELLITE_TOKEN_BYTES, [sat_id])
        ]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(prepare_v3_report_outputs(
            OP,
            out_report,
            Some(out_degraded),
            options,
            environment,
        ));
        c_try!(reject_output_overlaps_handle(
            OP,
            out,
            "out_report",
            initial_state,
            "initial_state",
        ));
        let raw = c_try!(require_slice(samples, count, OP, "samples"));
        let mut parsed = Vec::with_capacity(raw.len());
        for sample in raw {
            parsed.push(c_try!(crate::precise::precise_sample_from_c(OP, sample)));
        }
        let sat = c_try!(parse_satellite_token(OP, sat_id));
        let seed = c_try!(cartesian_state_from_c(OP, initial_state));
        let mode = orbit_fit_validity_mode(permissive_ut1);
        let options = c_try!(orbit_fit_options_v3_from_c(OP, options, environment, mode));
        write_validated_orbit_fit_report(
            OP,
            out,
            out_degraded,
            sidereon::orbit_determination::fit_precise_ephemeris_sample_orbit_with_initial_state_with_validity(
                &parsed, sat, seed, &options, mode,
            ),
        )
    })
}

/// Fit selected satellites from precise-ephemeris samples using V3 orbit-fit
/// options.
///
/// Safety: `samples` points to `count` sample structs; `satellites` points to
/// `satellite_count` tokens; `options` and `environment` may be NULL;
/// `out_report` must point to disjoint writable handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_fit_precise_ephemeris_sample_orbits_v3(
    samples: *const SidereonPreciseEphemerisSample,
    count: usize,
    satellites: *const SidereonSatelliteToken,
    satellite_count: usize,
    options: *const SidereonOrbitFitOptionsV3,
    environment: *const SidereonStatePropagationEnvironment,
    out_report: *mut *mut SidereonOrbitFitReport,
) -> SidereonStatus {
    const OP: &str = "sidereon_fit_precise_ephemeris_sample_orbits_v3";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(prepare_v3_report_outputs(
            OP,
            out_report,
            None,
            options,
            environment
        ));
        let raw = c_try!(require_slice(samples, count, OP, "samples"));
        let mut parsed = Vec::with_capacity(raw.len());
        for sample in raw {
            parsed.push(c_try!(crate::precise::precise_sample_from_c(OP, sample)));
        }
        let satellites = c_try!(satellite_tokens_from_c(OP, satellites, satellite_count));
        let options = c_try!(orbit_fit_options_v3_from_c(
            OP,
            options,
            environment,
            ValidityMode::Strict
        ));
        match sidereon::orbit_determination::fit_precise_ephemeris_sample_orbits(
            &parsed,
            &satellites,
            &options,
        ) {
            Ok(inner) => {
                write_boxed_handle(out, SidereonOrbitFitReport { inner });
                SidereonStatus::Ok
            }
            Err(err) => map_orbit_fit_error(OP, err),
        }
    })
}

/// Fit selected satellites from precise-ephemeris samples using V3 orbit-fit
/// options under an explicit UT1 validity mode.
///
/// Safety: `samples` points to `count` sample structs; `satellites` points to
/// `satellite_count` tokens; `options`, `environment`, and `out_degraded` may
/// be NULL; `out_report` must point to disjoint writable handle storage.
#[allow(clippy::too_many_arguments)]
#[no_mangle]
pub unsafe extern "C" fn sidereon_fit_precise_ephemeris_sample_orbits_with_validity_v3(
    samples: *const SidereonPreciseEphemerisSample,
    count: usize,
    satellites: *const SidereonSatelliteToken,
    satellite_count: usize,
    options: *const SidereonOrbitFitOptionsV3,
    environment: *const SidereonStatePropagationEnvironment,
    permissive_ut1: bool,
    out_report: *mut *mut SidereonOrbitFitReport,
    out_degraded: *mut bool,
) -> SidereonStatus {
    const OP: &str = "sidereon_fit_precise_ephemeris_sample_orbits_with_validity_v3";
    clear_outputs!(
        [out_report, out_degraded],
        [samples => count, satellites => satellite_count, options, environment],
        [crate::environment_ranges(environment)]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(prepare_v3_report_outputs(
            OP,
            out_report,
            Some(out_degraded),
            options,
            environment,
        ));
        let raw = c_try!(require_slice(samples, count, OP, "samples"));
        let mut parsed = Vec::with_capacity(raw.len());
        for sample in raw {
            parsed.push(c_try!(crate::precise::precise_sample_from_c(OP, sample)));
        }
        let satellites = c_try!(satellite_tokens_from_c(OP, satellites, satellite_count));
        let mode = orbit_fit_validity_mode(permissive_ut1);
        let options = c_try!(orbit_fit_options_v3_from_c(OP, options, environment, mode));
        write_validated_orbit_fit_report(
            OP,
            out,
            out_degraded,
            sidereon::orbit_determination::fit_precise_ephemeris_sample_orbits_with_validity(
                &parsed,
                &satellites,
                &options,
                mode,
            ),
        )
    })
}

/// Fit one satellite from oriented ECEF SP3 state samples using V3 orbit-fit
/// options.
///
/// Safety: `samples` points to `count` sample structs; `sat_id` must be a
/// NUL-terminated satellite token; `options` and `environment` may be NULL;
/// `out_report` must point to disjoint writable handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_fit_precise_ephemeris_state_sample_orbit_v3(
    samples: *const SidereonOrientedPreciseEphemerisStateSample,
    count: usize,
    sat_id: *const c_char,
    options: *const SidereonOrbitFitOptionsV3,
    environment: *const SidereonStatePropagationEnvironment,
    out_report: *mut *mut SidereonOrbitFitReport,
) -> SidereonStatus {
    const OP: &str = "sidereon_fit_precise_ephemeris_state_sample_orbit_v3";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(prepare_v3_report_outputs(
            OP,
            out_report,
            None,
            options,
            environment
        ));
        let parsed = c_try!(oriented_state_samples_from_c(OP, samples, count));
        let sat = c_try!(parse_satellite_token(OP, sat_id));
        let options = c_try!(orbit_fit_options_v3_from_c(
            OP,
            options,
            environment,
            ValidityMode::Strict
        ));
        match sidereon::orbit_determination::fit_precise_ephemeris_state_sample_orbit(
            &parsed, sat, &options,
        ) {
            Ok(inner) => {
                write_boxed_handle(out, SidereonOrbitFitReport { inner });
                SidereonStatus::Ok
            }
            Err(err) => map_orbit_fit_error(OP, err),
        }
    })
}

/// Fit one satellite from oriented ECEF SP3 state samples using V3 orbit-fit
/// options under an explicit UT1 validity mode.
///
/// Safety: `samples` points to `count` sample structs; `sat_id` must be a
/// NUL-terminated satellite token; `options`, `environment`, and `out_degraded`
/// may be NULL; `out_report` must point to disjoint writable handle storage.
#[allow(clippy::too_many_arguments)]
#[no_mangle]
pub unsafe extern "C" fn sidereon_fit_precise_ephemeris_state_sample_orbit_with_validity_v3(
    samples: *const SidereonOrientedPreciseEphemerisStateSample,
    count: usize,
    sat_id: *const c_char,
    options: *const SidereonOrbitFitOptionsV3,
    environment: *const SidereonStatePropagationEnvironment,
    permissive_ut1: bool,
    out_report: *mut *mut SidereonOrbitFitReport,
    out_degraded: *mut bool,
) -> SidereonStatus {
    const OP: &str = "sidereon_fit_precise_ephemeris_state_sample_orbit_with_validity_v3";
    clear_outputs!(
        [out_report, out_degraded],
        [samples => count, options, environment],
        [
            crate::environment_ranges(environment),
            crate::text_ranges(crate::MAX_SATELLITE_TOKEN_BYTES, [sat_id])
        ]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(prepare_v3_report_outputs(
            OP,
            out_report,
            Some(out_degraded),
            options,
            environment,
        ));
        let parsed = c_try!(oriented_state_samples_from_c(OP, samples, count));
        let sat = c_try!(parse_satellite_token(OP, sat_id));
        let mode = orbit_fit_validity_mode(permissive_ut1);
        let options = c_try!(orbit_fit_options_v3_from_c(OP, options, environment, mode));
        write_validated_orbit_fit_report(
            OP,
            out,
            out_degraded,
            sidereon::orbit_determination::fit_precise_ephemeris_state_sample_orbit_with_validity(
                &parsed, sat, &options, mode,
            ),
        )
    })
}

/// Fit selected satellites from oriented ECEF SP3 state samples using V3
/// orbit-fit options.
///
/// Safety: `samples` points to `count` sample structs; `satellites` points to
/// `satellite_count` tokens; `options` and `environment` may be NULL;
/// `out_report` must point to disjoint writable handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_fit_precise_ephemeris_state_sample_orbits_v3(
    samples: *const SidereonOrientedPreciseEphemerisStateSample,
    count: usize,
    satellites: *const SidereonSatelliteToken,
    satellite_count: usize,
    options: *const SidereonOrbitFitOptionsV3,
    environment: *const SidereonStatePropagationEnvironment,
    out_report: *mut *mut SidereonOrbitFitReport,
) -> SidereonStatus {
    const OP: &str = "sidereon_fit_precise_ephemeris_state_sample_orbits_v3";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(prepare_v3_report_outputs(
            OP,
            out_report,
            None,
            options,
            environment
        ));
        let parsed = c_try!(oriented_state_samples_from_c(OP, samples, count));
        let satellites = c_try!(satellite_tokens_from_c(OP, satellites, satellite_count));
        let options = c_try!(orbit_fit_options_v3_from_c(
            OP,
            options,
            environment,
            ValidityMode::Strict
        ));
        match sidereon::orbit_determination::fit_precise_ephemeris_state_sample_orbits(
            &parsed,
            &satellites,
            &options,
        ) {
            Ok(inner) => {
                write_boxed_handle(out, SidereonOrbitFitReport { inner });
                SidereonStatus::Ok
            }
            Err(err) => map_orbit_fit_error(OP, err),
        }
    })
}

/// Fit selected satellites from oriented ECEF SP3 state samples using V3
/// orbit-fit options under an explicit UT1 validity mode.
///
/// Safety: `samples` points to `count` sample structs; `satellites` points to
/// `satellite_count` tokens; `options`, `environment`, and `out_degraded` may
/// be NULL; `out_report` must point to disjoint writable handle storage.
#[allow(clippy::too_many_arguments)]
#[no_mangle]
pub unsafe extern "C" fn sidereon_fit_precise_ephemeris_state_sample_orbits_with_validity_v3(
    samples: *const SidereonOrientedPreciseEphemerisStateSample,
    count: usize,
    satellites: *const SidereonSatelliteToken,
    satellite_count: usize,
    options: *const SidereonOrbitFitOptionsV3,
    environment: *const SidereonStatePropagationEnvironment,
    permissive_ut1: bool,
    out_report: *mut *mut SidereonOrbitFitReport,
    out_degraded: *mut bool,
) -> SidereonStatus {
    const OP: &str = "sidereon_fit_precise_ephemeris_state_sample_orbits_with_validity_v3";
    clear_outputs!(
        [out_report, out_degraded],
        [samples => count, satellites => satellite_count, options, environment],
        [crate::environment_ranges(environment)]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(prepare_v3_report_outputs(
            OP,
            out_report,
            Some(out_degraded),
            options,
            environment,
        ));
        let parsed = c_try!(oriented_state_samples_from_c(OP, samples, count));
        let satellites = c_try!(satellite_tokens_from_c(OP, satellites, satellite_count));
        let mode = orbit_fit_validity_mode(permissive_ut1);
        let options = c_try!(orbit_fit_options_v3_from_c(OP, options, environment, mode));
        write_validated_orbit_fit_report(
            OP,
            out,
            out_degraded,
            sidereon::orbit_determination::fit_precise_ephemeris_state_sample_orbits_with_validity(
                &parsed,
                &satellites,
                &options,
                mode,
            ),
        )
    })
}

unsafe fn orbit_fit_options_from_c(
    fn_name: &str,
    options: *const SidereonOrbitFitOptions,
    environment: Option<*const SidereonStatePropagationEnvironment>,
    mode: ValidityMode,
) -> Result<sidereon_core::ephemeris::OrbitFitOptions, SidereonStatus> {
    let owned_default;
    let options = if options.is_null() {
        owned_default = default_orbit_fit_options_c();
        &owned_default
    } else {
        require_ref(options, fn_name, "options")?
    };
    if options.initial_step_s <= 0.0 {
        set_last_error(format!("{fn_name}: initial_step_s must be positive"));
        return Err(SidereonStatus::InvalidArgument);
    }
    let propagation_config = SidereonStatePropagationConfig {
        epoch_s: 0.0,
        position_km: [0.0; 3],
        velocity_km_s: [0.0; 3],
        force_model: options.force_model,
        integrator: options.integrator,
        abs_tol: options.abs_tol,
        rel_tol: options.rel_tol,
        initial_step_s: options.initial_step_s,
        min_step_s: options.min_step_s,
        max_step_s: options.max_step_s,
        max_steps: options.max_steps,
        mu_km3_s2_enabled: options.mu_km3_s2_enabled,
        mu_km3_s2: options.mu_km3_s2,
        has_drag: false,
        drag: options.drag,
        force_components: options.force_components,
    };
    let environment = environment.and_then(|env| env.as_ref());
    let tide = environment.map_or(Ok(CoreTideSystem::TideFree), |env| {
        gravity_tide_system_from_c(fn_name, env.gravity_tide_system)
    })?;
    let mut force_model = propagation_force_model_kind_from_c(fn_name, &propagation_config, tide)?;
    let drag = if options.has_drag {
        Some(drag_parameters_from_c(fn_name, options.drag)?)
    } else {
        None
    };
    let integrator_options = IntegratorOptions::default()
        .with_method(propagation_method(options.integrator))
        .with_abs_tol(options.abs_tol)
        .with_rel_tol(options.rel_tol)
        .with_initial_step(options.initial_step_s)
        .with_min_step(options.min_step_s)
        .with_max_step(options.max_step_s)
        .with_max_steps(options.max_steps)
        .with_dense_output(false);

    let mut solver_options = sidereon_core::astro::math::least_squares::SolveOptions::default();
    solver_options.gtol = options.solver_gtol;
    solver_options.ftol = options.solver_ftol;
    solver_options.xtol = options.solver_xtol;
    solver_options.max_nfev = options.solver_max_nfev;

    let mut o = sidereon_core::ephemeris::OrbitFitOptions::default()
        .with_integrator(propagation_integrator_from_c(fn_name, options.integrator)?)
        .with_integrator_options(integrator_options)
        .with_solver_options(solver_options)
        .with_linear_solve(
            sidereon_core::astro::math::least_squares::TrustRegionSolve::OwnedGaussianFirstTie,
        )
        .with_geometry_thresholds(
            sidereon_core::geometry_quality::GeometryQualityThresholds::default(),
        )
        .with_min_ledger_samples(options.min_ledger_samples)
        .with_drag(drag)
        .with_space_weather(None)
        .with_propagation_context(propagation_context_from_c(&propagation_config, mode));
    if let Some(env) = environment {
        crate::force_models::configure_radiation(
            fn_name,
            &mut force_model,
            env.solar_shadow,
            env.earth_radiation_pressure,
        )?;
        if let Some(table) = env.space_weather.as_ref() {
            o = o.with_space_weather(Some(table.to_space_weather_source()));
        }
        let context =
            crate::force_models::force_context_from_c(env.context, o.propagation_context.clone());
        o = o.with_propagation_context(context);
    }
    Ok(o.with_force_model(force_model))
}

fn default_orbit_fit_options_c() -> SidereonOrbitFitOptions {
    let defaults = sidereon_core::ephemeris::OrbitFitOptions::default();
    let drag = DragParameters::from_bc_factor_m2_kg(
        0.01,
        SpaceWeather::default(),
        DragForce::DEFAULT_REENTRY_ALTITUDE_KM,
    )
    .expect("default orbit-fit drag parameters are valid");
    SidereonOrbitFitOptions {
        force_model: force_model_kind_to_c(&defaults.force_model) as u32,
        force_components: crate::ephemeris::default_force_model_components(),
        mu_km3_s2_enabled: false,
        mu_km3_s2: MU_EARTH,
        integrator: match defaults.integrator {
            IntegratorKind::Dp54 => SidereonPropagationIntegrator::Automatic as u32,
            IntegratorKind::Rk4 => SidereonPropagationIntegrator::Rk4 as u32,
        },
        abs_tol: defaults.integrator_options.abs_tol,
        rel_tol: defaults.integrator_options.rel_tol,
        initial_step_s: defaults.integrator_options.initial_step,
        min_step_s: defaults.integrator_options.min_step,
        max_step_s: defaults.integrator_options.max_step,
        max_steps: defaults.integrator_options.max_steps,
        solver_gtol: defaults.solver_options.gtol,
        solver_ftol: defaults.solver_options.ftol,
        solver_xtol: defaults.solver_options.xtol,
        solver_max_nfev: defaults.solver_options.max_nfev,
        min_ledger_samples: defaults.min_ledger_samples,
        has_drag: false,
        drag: drag_parameters_to_c(drag),
    }
}

unsafe fn satellite_tokens_from_c(
    fn_name: &str,
    satellites: *const SidereonSatelliteToken,
    satellite_count: usize,
) -> Result<Vec<GnssSatelliteId>, SidereonStatus> {
    let raw = require_slice(satellites, satellite_count, fn_name, "satellites")?;
    let mut parsed = Vec::with_capacity(raw.len());
    for (idx, token) in raw.iter().enumerate() {
        let text = fixed_c_array_to_string(fn_name, &format!("satellites[{idx}]"), &token.bytes)?;
        parsed.push(GnssSatelliteId::from_str(&text).map_err(|_| {
            set_last_error(format!("{fn_name}: invalid satellite token: {text}"));
            SidereonStatus::InvalidToken
        })?);
    }
    Ok(parsed)
}

fn orbit_fit_solution_to_c(
    solution: &sidereon_core::ephemeris::OrbitFitSolution,
) -> SidereonOrbitFitSolution {
    SidereonOrbitFitSolution {
        satellite: satellite_token(solution.satellite),
        initial_state: cartesian_state_to_c(&solution.initial_state),
        covariance: orbit_fit_covariance_to_c(&solution.covariance),
        geometry_quality: geometry_quality_to_c(&solution.geometry_quality),
        seed_rms_3d_m: solution.seed_rms_3d_m,
        fit_rms_3d_m: solution.fit_rms_3d_m,
        iterations: solution.iterations,
    }
}

fn orbit_fit_covariance_to_c(
    covariance: &sidereon_core::ephemeris::OrbitFitCovariance,
) -> SidereonOrbitFitCovariance {
    match covariance {
        sidereon_core::ephemeris::OrbitFitCovariance::Estimated { matrix } => {
            SidereonOrbitFitCovariance {
                kind: SidereonOrbitFitCovarianceKind::Estimated as u32,
                matrix: flatten_mat6(**matrix),
            }
        }
        sidereon_core::ephemeris::OrbitFitCovariance::Unbounded => SidereonOrbitFitCovariance {
            kind: SidereonOrbitFitCovarianceKind::Unbounded as u32,
            matrix: [f64::NAN; 36],
        },
    }
}

pub(crate) fn orbit_residual_stats_to_c(
    stats: sidereon_core::ephemeris::OrbitResidualStats,
) -> SidereonOrbitResidualStats {
    SidereonOrbitResidualStats {
        radial_rms_m: stats.radial_rms_m,
        along_rms_m: stats.along_rms_m,
        cross_rms_m: stats.cross_rms_m,
        rms_3d_m: stats.rms_3d_m,
        n: stats.n,
        low_sample_count: stats.low_sample_count,
    }
}

fn orbit_arc_span_to_c(span: sidereon_core::ephemeris::OrbitArcSpan) -> SidereonOrbitArcSpan {
    SidereonOrbitArcSpan {
        time_scale: time_scale_to_c_code(span.time_scale),
        start_j2000_s: span.start_j2000_s,
        end_j2000_s: span.end_j2000_s,
        duration_s: span.duration_s,
    }
}

fn flatten_mat6(matrix: [[f64; 6]; 6]) -> [f64; 36] {
    let mut out = [0.0; 36];
    for row in 0..6 {
        for col in 0..6 {
            out[row * 6 + col] = matrix[row][col];
        }
    }
    out
}

fn map_orbit_fit_error(
    fn_name: &str,
    err: sidereon_core::ephemeris::OrbitFitError,
) -> SidereonStatus {
    record_engine_error(
        SidereonEngineErrorFamily::OrbitFit,
        fn_name,
        orbit_fit_error_value(&err),
    );
    let status = orbit_fit_status(&err);
    set_last_error(crate::covariance::refused_option_text(format!(
        "{fn_name}: {err}"
    )));
    status
}

pub(crate) fn orbit_fit_status(err: &sidereon_core::ephemeris::OrbitFitError) -> SidereonStatus {
    if ut1_refusal(err) {
        return SidereonStatus::Ut1OutsideCoverage;
    }
    match err {
        sidereon_core::ephemeris::OrbitFitError::EmptySelection
        | sidereon_core::ephemeris::OrbitFitError::InvalidOption { .. }
        | sidereon_core::ephemeris::OrbitFitError::TooFewSamples { .. }
        | sidereon_core::ephemeris::OrbitFitError::NonMonotonicEpochs { .. }
        | sidereon_core::ephemeris::OrbitFitError::MixedTimeScales
        | sidereon_core::ephemeris::OrbitFitError::InvalidEpoch { .. }
        | sidereon_core::ephemeris::OrbitFitError::InvalidObservation { .. }
        | sidereon_core::ephemeris::OrbitFitError::Frame { .. } => SidereonStatus::InvalidArgument,
        sidereon_core::ephemeris::OrbitFitError::Propagation { source, .. }
            if crate::covariance::is_refused_option(source) =>
        {
            SidereonStatus::InvalidArgument
        }
        sidereon_core::ephemeris::OrbitFitError::Propagation { .. }
        | sidereon_core::ephemeris::OrbitFitError::LeastSquares { .. }
        | sidereon_core::ephemeris::OrbitFitError::SingularGeometry { .. }
        | sidereon_core::ephemeris::OrbitFitError::DidNotConverge { .. }
        | sidereon_core::ephemeris::OrbitFitError::RtnFrame { .. } => SidereonStatus::Solve,
        sidereon_core::ephemeris::OrbitFitError::Ut1OutsideCoverage(_) => {
            SidereonStatus::Ut1OutsideCoverage
        }
        sidereon_core::ephemeris::OrbitFitError::Ut1ValidityMismatch { .. } => {
            SidereonStatus::InvalidArgument
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine_error::{
        sidereon_last_engine_error_info, sidereon_last_engine_error_payload,
        SidereonEngineErrorFamily, SidereonEngineErrorInfo,
    };
    use sidereon_core::astro::covariance::RtnFrameError;
    use sidereon_core::astro::error::PropagationError;
    use sidereon_core::astro::frames::transforms::FrameTransformError;
    use sidereon_core::astro::math::least_squares::SolveError;
    use sidereon_core::astro::time::{DegradeReason, ValidityMode};
    use sidereon_core::ephemeris::{OrbitFitError as OFE, Ut1ProviderRole};
    use sidereon_core::geometry_quality::{GeometryQuality, ObservabilityTier};
    use sidereon_core::GnssSatelliteId;
    use std::ptr;
    use std::str::FromStr;

    const IGS_SP3_BYTES: &[u8] =
        include_bytes!("../tests/fixtures/sp3/IGS0OPSFIN_20261200945_02H30M_15M_ORB.SP3");

    #[test]
    fn released_orbit_fits_refuse_conflicting_gravity() {
        let mut options = default_orbit_fit_options_c();
        options.force_model = SidereonPropagationForceModel::Composite as u32;
        options.force_components.has_zonal = true;
        options.force_components.has_spherical_harmonic = true;
        let sat = c"G01".as_ptr();
        let token = satellite_token_from_text("G01");
        let check = |status, report: *mut SidereonOrbitFitReport| {
            assert_conflicting_gravity_refusal(status);
            assert!(report.is_null());
        };
        unsafe {
            let mut sp3 = ptr::null_mut();
            assert_eq!(
                crate::sp3::sidereon_sp3_load(
                    IGS_SP3_BYTES.as_ptr(),
                    IGS_SP3_BYTES.len(),
                    &mut sp3
                ),
                SidereonStatus::Ok
            );
            let mut report = ptr::null_mut();
            check(
                sidereon_fit_sp3_precise_orbit(sp3, sat, &options, &mut report),
                report,
            );
            check(
                sidereon_fit_sp3_ecef_precise_orbit(sp3, sat, &options, &mut report),
                report,
            );
            check(
                sidereon_fit_sp3_ecef_precise_orbits(sp3, &token, 1, &options, &mut report),
                report,
            );
            check(
                sidereon_fit_all_sp3_ecef_precise_orbits(sp3, &options, &mut report),
                report,
            );
            let mut v2 = std::mem::MaybeUninit::uninit();
            assert_eq!(
                sidereon_orbit_fit_options_v2_init(v2.as_mut_ptr()),
                SidereonStatus::Ok
            );
            let mut v2 = v2.assume_init();
            v2.base = options;
            check(
                sidereon_fit_sp3_precise_orbit_v2(sp3, sat, &v2, ptr::null(), &mut report),
                report,
            );
            let mut v3 = std::mem::MaybeUninit::uninit();
            assert_eq!(
                sidereon_orbit_fit_options_v3_init(v3.as_mut_ptr()),
                SidereonStatus::Ok
            );
            let mut v3 = v3.assume_init();
            v3.base = v2;
            check(
                sidereon_fit_sp3_precise_orbit_v3(sp3, sat, &v3, ptr::null(), &mut report),
                report,
            );
            let mut parameters =
                crate::orbit_parameters::sidereon_orbit_parameter_fit_options_default();
            parameters.force_model = options.force_model;
            parameters.force_components = options.force_components;
            let mut fit = ptr::null_mut();
            assert_conflicting_gravity_refusal(
                crate::orbit_parameters::sidereon_fit_sp3_ecef_orbit_parameters(
                    sp3,
                    ptr::null(),
                    sat,
                    ptr::null(),
                    &parameters,
                    &mut fit,
                ),
            );
            assert!(fit.is_null());
            // Without samples the engine reports that first.
            assert_eq!(
                sidereon_fit_precise_ephemeris_sample_orbit(
                    ptr::null(),
                    0,
                    sat,
                    &options,
                    &mut report,
                ),
                SidereonStatus::InvalidArgument
            );
            assert!(report.is_null());
            crate::sp3::sidereon_sp3_free(sp3);
        }
    }

    #[test]
    fn refused_options_have_the_payload_of_the_fit_without_a_satellite() {
        use sidereon_core::ephemeris::OrbitFitOptionsError as Refused;

        let satellite = GnssSatelliteId::from_str("G01").expect("valid satellite token");
        let mismatch = (
            ValidityMode::Permissive,
            Ut1ProviderRole::Propagation,
            ValidityMode::Strict,
        );
        let cases = [
            (
                Refused::InvalidOption {
                    field: "min_ledger_samples",
                    reason: "not positive",
                },
                OFE::InvalidOption {
                    field: "min_ledger_samples",
                    reason: "not positive",
                },
            ),
            (
                Refused::Ut1ValidityMismatch {
                    fit: mismatch.0,
                    provider: mismatch.1,
                    provider_mode: mismatch.2,
                },
                OFE::Ut1ValidityMismatch {
                    fit: mismatch.0,
                    provider: mismatch.1,
                    provider_mode: mismatch.2,
                },
            ),
            (
                Refused::Propagation(PropagationError::MaxStepsExceeded),
                OFE::Propagation {
                    satellite,
                    source: PropagationError::MaxStepsExceeded,
                },
            ),
            (
                Refused::LeastSquares(SolveError::SingularJacobian),
                OFE::LeastSquares {
                    satellite,
                    source: SolveError::SingularJacobian,
                },
            ),
            (
                Refused::DidNotConverge { iterations: 1 },
                OFE::DidNotConverge {
                    satellite,
                    iterations: 1,
                },
            ),
        ];
        for (refused, fit) in cases {
            let mut expected = orbit_fit_error_value(&fit);
            let fields = expected["fields"].as_object_mut().expect("fields object");
            fields.remove("satellite");
            assert_eq!(orbit_fit_options_error_value(&refused), expected);
        }
    }

    #[test]
    fn test_orbit_fit_error_mapping_and_nested_payloads() {
        let sat1 = GnssSatelliteId::from_str("G01").expect("valid satellite token");
        let sat2 = GnssSatelliteId::from_str("G02").expect("valid satellite token");
        let sat3 = GnssSatelliteId::from_str("G03").expect("valid satellite token");
        let sat4 = GnssSatelliteId::from_str("G04").expect("valid satellite token");
        let sat5 = GnssSatelliteId::from_str("G05").expect("valid satellite token");
        let sat6 = GnssSatelliteId::from_str("G06").expect("valid satellite token");
        let sat7 = GnssSatelliteId::from_str("G07").expect("valid satellite token");
        let sat8 = GnssSatelliteId::from_str("G08").expect("valid satellite token");
        let sat9 = GnssSatelliteId::from_str("G09").expect("valid satellite token");
        let sat10 = GnssSatelliteId::from_str("G10").expect("valid satellite token");
        let sat11 = GnssSatelliteId::from_str("G11").expect("valid satellite token");
        let sat12 = GnssSatelliteId::from_str("G12").expect("valid satellite token");
        let sat13 = GnssSatelliteId::from_str("G13").expect("valid satellite token");
        let sat14 = GnssSatelliteId::from_str("G14").expect("valid satellite token");
        let sat15 = GnssSatelliteId::from_str("G15").expect("valid satellite token");
        let sat16 = GnssSatelliteId::from_str("G16").expect("valid satellite token");
        let sat17 = GnssSatelliteId::from_str("G17").expect("valid satellite token");

        // 1. EmptySelection
        let val = orbit_fit_error_value(&OFE::EmptySelection);
        assert_eq!(val["kind"], "empty_selection");
        assert_eq!(val["fields"], json!({}));

        // 2. InvalidOption
        let val = orbit_fit_error_value(&OFE::InvalidOption {
            field: "abs_tol",
            reason: "must be positive",
        });
        assert_eq!(val["kind"], "invalid_option");
        assert_eq!(val["fields"]["field"], "abs_tol");
        assert_eq!(val["fields"]["reason"], "must be positive");

        // 3. TooFewSamples
        let val = orbit_fit_error_value(&OFE::TooFewSamples {
            satellite: sat1,
            got: 1,
            required: 4,
        });
        assert_eq!(val["kind"], "too_few_samples");
        assert_eq!(val["fields"]["satellite"], "G01");
        assert_eq!(val["fields"]["got"], 1);
        assert_eq!(val["fields"]["required"], 4);

        // 4. NonMonotonicEpochs
        let val = orbit_fit_error_value(&OFE::NonMonotonicEpochs { satellite: sat2 });
        assert_eq!(val["kind"], "non_monotonic_epochs");
        assert_eq!(val["fields"]["satellite"], "G02");

        // 5. MixedTimeScales
        let val = orbit_fit_error_value(&OFE::MixedTimeScales);
        assert_eq!(val["kind"], "mixed_time_scales");
        assert_eq!(val["fields"], json!({}));

        // 6. InvalidEpoch
        let val = orbit_fit_error_value(&OFE::InvalidEpoch {
            satellite: sat3,
            reason: "out of time table bounds".to_string(),
        });
        assert_eq!(val["kind"], "invalid_epoch");
        assert_eq!(val["fields"]["satellite"], "G03");
        assert_eq!(val["fields"]["reason"], "out of time table bounds");

        // 7. InvalidObservation
        let val = orbit_fit_error_value(&OFE::InvalidObservation {
            satellite: sat4,
            reason: "non-finite position component",
        });
        assert_eq!(val["kind"], "invalid_observation");
        assert_eq!(val["fields"]["satellite"], "G04");
        assert_eq!(val["fields"]["reason"], "non-finite position component");

        // 8. Frame (nested FrameTransformError)
        let val = orbit_fit_error_value(&OFE::Frame {
            satellite: sat5,
            source: FrameTransformError::InvalidInput {
                field: "epoch",
                reason: "components must be finite",
            },
        });
        assert_eq!(val["kind"], "frame");
        assert_eq!(val["fields"]["satellite"], "G05");
        assert_eq!(val["fields"]["cause"]["kind"], "invalid_input");
        assert_eq!(val["fields"]["cause"]["fields"]["field"], "epoch");
        assert_eq!(
            val["fields"]["cause"]["fields"]["reason"],
            "components must be finite"
        );

        let val_frame_ut1 = orbit_fit_error_value(&OFE::Frame {
            satellite: sat6,
            source: FrameTransformError::Ut1OutsideCoverage {
                reason: DegradeReason::BeforeCoverage,
            },
        });
        assert_eq!(val_frame_ut1["kind"], "frame");
        assert_eq!(val_frame_ut1["fields"]["satellite"], "G06");
        assert_eq!(
            val_frame_ut1["fields"]["cause"]["kind"],
            "ut1_outside_coverage"
        );
        assert_eq!(
            val_frame_ut1["fields"]["cause"]["fields"]["reason"],
            "before_coverage"
        );

        // 9. Propagation (nested PropagationError)
        let val = orbit_fit_error_value(&OFE::Propagation {
            satellite: sat7,
            source: PropagationError::MaxStepsExceeded,
        });
        assert_eq!(val["kind"], "propagation");
        assert_eq!(val["fields"]["satellite"], "G07");
        assert_eq!(val["fields"]["cause"]["kind"], "max_steps_exceeded");
        assert_eq!(val["fields"]["cause"]["fields"], json!({}));

        let val = orbit_fit_error_value(&OFE::Propagation {
            satellite: sat8,
            source: PropagationError::Ut1OutsideCoverage(DegradeReason::AfterCoverage),
        });
        assert_eq!(val["kind"], "propagation");
        assert_eq!(val["fields"]["satellite"], "G08");
        assert_eq!(val["fields"]["cause"]["kind"], "ut1_outside_coverage");
        assert_eq!(val["fields"]["cause"]["fields"]["reason"], "after_coverage");

        let val = orbit_fit_error_value(&OFE::Propagation {
            satellite: sat9,
            source: PropagationError::InvalidInput("initial step zero".to_string()),
        });
        assert_eq!(val["kind"], "propagation");
        assert_eq!(val["fields"]["satellite"], "G09");
        assert_eq!(val["fields"]["cause"]["kind"], "invalid_input");
        assert_eq!(
            val["fields"]["cause"]["fields"]["message"],
            "initial step zero"
        );

        let val = orbit_fit_error_value(&OFE::Propagation {
            satellite: sat10,
            source: PropagationError::NumericalFailure("state divergence".to_string()),
        });
        assert_eq!(val["kind"], "propagation");
        assert_eq!(val["fields"]["satellite"], "G10");
        assert_eq!(val["fields"]["cause"]["kind"], "numerical_failure");
        assert_eq!(
            val["fields"]["cause"]["fields"]["message"],
            "state divergence"
        );

        let val = orbit_fit_error_value(&OFE::Propagation {
            satellite: sat11,
            source: PropagationError::EventFailure("root search missed".to_string()),
        });
        assert_eq!(val["kind"], "propagation");
        assert_eq!(val["fields"]["satellite"], "G11");
        assert_eq!(val["fields"]["cause"]["kind"], "event_failure");
        assert_eq!(
            val["fields"]["cause"]["fields"]["message"],
            "root search missed"
        );

        let val = orbit_fit_error_value(&OFE::Propagation {
            satellite: sat12,
            source: PropagationError::ForceModelFailure("atmosphere table expired".to_string()),
        });
        assert_eq!(val["kind"], "propagation");
        assert_eq!(val["fields"]["satellite"], "G12");
        assert_eq!(val["fields"]["cause"]["kind"], "force_model_failure");
        assert_eq!(
            val["fields"]["cause"]["fields"]["message"],
            "atmosphere table expired"
        );

        // 10. LeastSquares (nested SolveError)
        let val = orbit_fit_error_value(&OFE::LeastSquares {
            satellite: sat13,
            source: SolveError::SingularJacobian,
        });
        assert_eq!(val["kind"], "least_squares");
        assert_eq!(val["fields"]["satellite"], "G13");
        assert_eq!(val["fields"]["cause"]["kind"], "singular_jacobian");
        assert_eq!(val["fields"]["cause"]["fields"], json!({}));

        let val = orbit_fit_error_value(&OFE::LeastSquares {
            satellite: sat14,
            source: SolveError::InvalidInput {
                field: "y",
                reason: "contains NaN",
            },
        });
        assert_eq!(val["kind"], "least_squares");
        assert_eq!(val["fields"]["satellite"], "G14");
        assert_eq!(val["fields"]["cause"]["kind"], "invalid_input");
        assert_eq!(val["fields"]["cause"]["fields"]["field"], "y");
        assert_eq!(val["fields"]["cause"]["fields"]["reason"], "contains NaN");

        // 11. SingularGeometry (nested GeometryQuality)
        let cond_val = 1.25e9_f64;
        let gdop_val = 25.5_f64;
        let quality = GeometryQuality {
            tier: ObservabilityTier::RankDeficient,
            redundancy: -2,
            rank: 4,
            condition_number: cond_val,
            gdop: gdop_val,
            raim_checkable: false,
            covariance_validated: false,
        };
        let val = orbit_fit_error_value(&OFE::SingularGeometry {
            satellite: sat15,
            geometry_quality: quality,
        });
        assert_eq!(val["kind"], "singular_geometry");
        assert_eq!(val["fields"]["satellite"], "G15");
        let gq = &val["fields"]["geometry_quality"];
        assert_eq!(gq["tier"], "rank_deficient");
        assert_eq!(gq["redundancy"], -2);
        assert_eq!(gq["rank"], 4);
        assert_eq!(gq["condition_number"]["decimal"], cond_val.to_string());
        assert_eq!(
            gq["condition_number"]["bits_hex"],
            format!("{:016x}", cond_val.to_bits())
        );
        assert_eq!(gq["gdop"]["decimal"], gdop_val.to_string());
        assert_eq!(
            gq["gdop"]["bits_hex"],
            format!("{:016x}", gdop_val.to_bits())
        );
        assert_eq!(gq["raim_checkable"], false);
        assert_eq!(gq["covariance_validated"], false);

        // 12. DidNotConverge
        let val = orbit_fit_error_value(&OFE::DidNotConverge {
            satellite: sat16,
            iterations: 50,
        });
        assert_eq!(val["kind"], "did_not_converge");
        assert_eq!(val["fields"]["satellite"], "G16");
        assert_eq!(val["fields"]["iterations"], 50);

        // 13. Ut1OutsideCoverage
        let val = orbit_fit_error_value(&OFE::Ut1OutsideCoverage(DegradeReason::AfterCoverage));
        assert_eq!(val["kind"], "ut1_outside_coverage");
        assert_eq!(val["fields"]["reason"], "after_coverage");

        // 14. Ut1ValidityMismatch
        let val = orbit_fit_error_value(&OFE::Ut1ValidityMismatch {
            fit: ValidityMode::Strict,
            provider: Ut1ProviderRole::Orientation,
            provider_mode: ValidityMode::Permissive,
        });
        assert_eq!(val["kind"], "ut1_validity_mismatch");
        assert_eq!(val["fields"]["fit"], "strict");
        assert_eq!(val["fields"]["provider"], "orientation");
        assert_eq!(val["fields"]["provider_mode"], "permissive");

        // 15. RtnFrame (nested RtnFrameError)
        let val = orbit_fit_error_value(&OFE::RtnFrame {
            satellite: sat17,
            reason: RtnFrameError::ZeroPosition,
        });
        assert_eq!(val["kind"], "rtn_frame");
        assert_eq!(val["fields"]["satellite"], "G17");
        assert_eq!(val["fields"]["cause"]["kind"], "zero_position");
        assert_eq!(val["fields"]["cause"]["fields"], json!({}));

        let val_rtn_parallel = orbit_fit_error_value(&OFE::RtnFrame {
            satellite: sat17,
            reason: RtnFrameError::ParallelPositionVelocity,
        });
        assert_eq!(
            val_rtn_parallel["fields"]["cause"]["kind"],
            "parallel_position_velocity"
        );

        let val_rtn_inv = orbit_fit_error_value(&OFE::RtnFrame {
            satellite: sat17,
            reason: RtnFrameError::InvalidInput {
                field: "cov_rtn",
                reason: "matrix must be symmetric",
            },
        });
        assert_eq!(val_rtn_inv["fields"]["cause"]["kind"], "invalid_input");
        assert_eq!(val_rtn_inv["fields"]["cause"]["fields"]["field"], "cov_rtn");
        assert_eq!(
            val_rtn_inv["fields"]["cause"]["fields"]["reason"],
            "matrix must be symmetric"
        );
    }

    #[test]
    fn test_orbit_fit_public_control_and_refusal_lifecycle() {
        unsafe {
            let mut sp3: *mut SidereonSp3 = ptr::null_mut();
            assert_eq!(
                crate::sp3::sidereon_sp3_load(
                    IGS_SP3_BYTES.as_ptr(),
                    IGS_SP3_BYTES.len(),
                    &mut sp3
                ),
                SidereonStatus::Ok
            );
            assert!(!sp3.is_null());

            let mut options: SidereonOrbitFitOptions = std::mem::zeroed();
            assert_eq!(
                sidereon_orbit_fit_options_init(&mut options),
                SidereonStatus::Ok
            );
            options.force_model = SidereonPropagationForceModel::TwoBody as u32;

            let mut report: *mut SidereonOrbitFitReport = ptr::null_mut();

            // 1. Valid control: fit G01 with bounded two-body model from IGS SP3 (production default max_nfev=500)
            let fit_status =
                sidereon_fit_sp3_ecef_precise_orbit(sp3, c"G01".as_ptr(), &options, &mut report);
            if fit_status != SidereonStatus::Ok {
                let mut info = SidereonEngineErrorInfo {
                    family: SidereonEngineErrorFamily::None,
                    payload_len: 0,
                };
                let _ = sidereon_last_engine_error_info(&mut info);
                let payload_str = if info.payload_len > 0 {
                    let mut pbuf = vec![0u8; info.payload_len];
                    let mut written = 0;
                    let mut required = 0;
                    let _ = sidereon_last_engine_error_payload(
                        pbuf.as_mut_ptr(),
                        pbuf.len(),
                        &mut written,
                        &mut required,
                    );
                    String::from_utf8_lossy(&pbuf).into_owned()
                } else {
                    String::new()
                };
                let mut err_msg_buf = [0 as c_char; 512];
                let len =
                    crate::sidereon_last_error_message(err_msg_buf.as_mut_ptr(), err_msg_buf.len());
                let msg = if len > 0 {
                    std::ffi::CStr::from_ptr(err_msg_buf.as_ptr())
                        .to_string_lossy()
                        .into_owned()
                } else {
                    String::new()
                };
                panic!(
                    "sidereon_fit_sp3_ecef_precise_orbit failed: status={:?}, message={:?}, engine_family={:?}, payload={}",
                    fit_status, msg, info.family, payload_str
                );
            }
            assert_eq!(fit_status, SidereonStatus::Ok);
            assert!(!report.is_null());

            // Verify engine error info is initially clear
            let mut info = SidereonEngineErrorInfo {
                family: SidereonEngineErrorFamily::None,
                payload_len: 0,
            };
            assert_eq!(
                sidereon_last_engine_error_info(&mut info),
                SidereonStatus::Ok
            );
            assert_eq!(info.family, SidereonEngineErrorFamily::None);
            assert_eq!(info.payload_len, 0);

            // 2. Real public refusal while valid report handle remains alive:
            // fit sample orbit with zero samples
            let mut bad_report: *mut SidereonOrbitFitReport = ptr::null_mut();
            assert_eq!(
                sidereon_fit_precise_ephemeris_sample_orbit(
                    ptr::null(),
                    0,
                    c"G01".as_ptr(),
                    &options,
                    &mut bad_report,
                ),
                SidereonStatus::InvalidArgument
            );
            assert!(bad_report.is_null());

            assert_eq!(
                sidereon_last_engine_error_info(&mut info),
                SidereonStatus::Ok
            );
            assert_eq!(info.family, SidereonEngineErrorFamily::OrbitFit);
            assert!(info.payload_len > 0);
            let expected_len = info.payload_len;

            // Two-pass payload check: short buffer returns InvalidArgument, writes 0, leaves payload intact
            let mut short_buf = [0u8; 4];
            let mut written_short = 999;
            let mut required_short = 0;
            assert_eq!(
                sidereon_last_engine_error_payload(
                    short_buf.as_mut_ptr(),
                    short_buf.len(),
                    &mut written_short,
                    &mut required_short,
                ),
                SidereonStatus::InvalidArgument
            );
            assert_eq!(written_short, 0);
            assert_eq!(required_short, expected_len);

            // Full buffer retrieves payload and captures owned snapshot
            let mut captured_payload = vec![0u8; expected_len];
            let mut written_full = 0;
            let mut required_full = 0;
            assert_eq!(
                sidereon_last_engine_error_payload(
                    captured_payload.as_mut_ptr(),
                    captured_payload.len(),
                    &mut written_full,
                    &mut required_full,
                ),
                SidereonStatus::Ok
            );
            assert_eq!(written_full, expected_len);
            assert_eq!(required_full, expected_len);

            let payload: serde_json::Value =
                serde_json::from_slice(&captured_payload).expect("valid json engine error payload");
            assert_eq!(payload["schema_version"], 1);
            assert_eq!(payload["family"], "orbit_fit");
            assert_eq!(
                payload["operation"],
                "sidereon_fit_precise_ephemeris_sample_orbit"
            );
            assert_eq!(payload["error"]["kind"], "too_few_samples");
            assert_eq!(payload["error"]["fields"]["satellite"], "G01");
            assert_eq!(payload["error"]["fields"]["got"], 0);
            assert_eq!(payload["error"]["fields"]["required"], 2);

            // 3. Active payload retention across LIVE report getters:
            // Check that report getters succeed and retain the active engine error and payload
            let mut fits = [std::mem::zeroed::<SidereonOrbitFitSolution>(); 2];
            let mut written = 0;
            let mut required = 0;
            assert_eq!(
                sidereon_orbit_fit_report_fits(
                    report,
                    fits.as_mut_ptr(),
                    fits.len(),
                    &mut written,
                    &mut required,
                ),
                SidereonStatus::Ok
            );
            assert_eq!(written, 1);
            assert_eq!(required, 1);
            assert_eq!(
                sidereon_last_engine_error_info(&mut info),
                SidereonStatus::Ok
            );
            assert_eq!(info.family, SidereonEngineErrorFamily::OrbitFit);
            assert_eq!(info.payload_len, expected_len);
            let mut verify_buf = vec![0u8; expected_len];
            assert_eq!(
                sidereon_last_engine_error_payload(
                    verify_buf.as_mut_ptr(),
                    verify_buf.len(),
                    &mut written,
                    &mut required,
                ),
                SidereonStatus::Ok
            );
            assert_eq!(verify_buf, captured_payload);

            let mut sat_entries = [std::mem::zeroed::<SidereonOrbitSatelliteResidualEntry>(); 2];
            assert_eq!(
                sidereon_orbit_fit_report_satellite_ledger(
                    report,
                    sat_entries.as_mut_ptr(),
                    sat_entries.len(),
                    &mut written,
                    &mut required,
                ),
                SidereonStatus::Ok
            );
            assert_eq!(written, 1);
            assert_eq!(
                sidereon_last_engine_error_info(&mut info),
                SidereonStatus::Ok
            );
            assert_eq!(info.family, SidereonEngineErrorFamily::OrbitFit);
            assert_eq!(info.payload_len, expected_len);
            assert_eq!(
                sidereon_last_engine_error_payload(
                    verify_buf.as_mut_ptr(),
                    verify_buf.len(),
                    &mut written,
                    &mut required,
                ),
                SidereonStatus::Ok
            );
            assert_eq!(verify_buf, captured_payload);

            let mut const_entries =
                [std::mem::zeroed::<SidereonOrbitConstellationResidualEntry>(); 2];
            assert_eq!(
                sidereon_orbit_fit_report_constellation_ledger(
                    report,
                    const_entries.as_mut_ptr(),
                    const_entries.len(),
                    &mut written,
                    &mut required,
                ),
                SidereonStatus::Ok
            );
            assert_eq!(written, 1);
            assert_eq!(
                sidereon_last_engine_error_info(&mut info),
                SidereonStatus::Ok
            );
            assert_eq!(info.family, SidereonEngineErrorFamily::OrbitFit);
            assert_eq!(info.payload_len, expected_len);
            assert_eq!(
                sidereon_last_engine_error_payload(
                    verify_buf.as_mut_ptr(),
                    verify_buf.len(),
                    &mut written,
                    &mut required,
                ),
                SidereonStatus::Ok
            );
            assert_eq!(verify_buf, captured_payload);

            let mut span = std::mem::zeroed::<SidereonOrbitArcSpan>();
            assert_eq!(
                sidereon_orbit_fit_report_arc_span(report, &mut span),
                SidereonStatus::Ok
            );
            assert!(span.duration_s > 0.0);
            assert_eq!(
                sidereon_last_engine_error_info(&mut info),
                SidereonStatus::Ok
            );
            assert_eq!(info.family, SidereonEngineErrorFamily::OrbitFit);
            assert_eq!(info.payload_len, expected_len);
            assert_eq!(
                sidereon_last_engine_error_payload(
                    verify_buf.as_mut_ptr(),
                    verify_buf.len(),
                    &mut written,
                    &mut required,
                ),
                SidereonStatus::Ok
            );
            assert_eq!(verify_buf, captured_payload);

            // Free the LIVE report handle: retains active error and payload
            sidereon_orbit_fit_report_free(report);
            assert_eq!(
                sidereon_last_engine_error_info(&mut info),
                SidereonStatus::Ok
            );
            assert_eq!(info.family, SidereonEngineErrorFamily::OrbitFit);
            assert_eq!(info.payload_len, expected_len);
            assert_eq!(
                sidereon_last_engine_error_payload(
                    verify_buf.as_mut_ptr(),
                    verify_buf.len(),
                    &mut written,
                    &mut required,
                ),
                SidereonStatus::Ok
            );
            assert_eq!(verify_buf, captured_payload);

            // Early null reset: calling with invalid out_report resets error details
            assert_eq!(
                sidereon_fit_sp3_ecef_precise_orbit(
                    sp3,
                    c"G01".as_ptr(),
                    &options,
                    ptr::null_mut(),
                ),
                SidereonStatus::NullPointer
            );
            assert_eq!(
                sidereon_last_engine_error_info(&mut info),
                SidereonStatus::Ok
            );
            assert_eq!(info.family, SidereonEngineErrorFamily::None);
            assert_eq!(info.payload_len, 0);

            // Success reset: re-trigger refusal then run valid control to verify reset to None
            assert_eq!(
                sidereon_fit_precise_ephemeris_sample_orbit(
                    ptr::null(),
                    0,
                    c"G01".as_ptr(),
                    &options,
                    &mut bad_report,
                ),
                SidereonStatus::InvalidArgument
            );
            assert_eq!(
                sidereon_last_engine_error_info(&mut info),
                SidereonStatus::Ok
            );
            assert_eq!(info.family, SidereonEngineErrorFamily::OrbitFit);

            let mut success_report: *mut SidereonOrbitFitReport = ptr::null_mut();
            assert_eq!(
                sidereon_fit_sp3_ecef_precise_orbit(
                    sp3,
                    c"G01".as_ptr(),
                    &options,
                    &mut success_report,
                ),
                SidereonStatus::Ok
            );
            assert_eq!(
                sidereon_last_engine_error_info(&mut info),
                SidereonStatus::Ok
            );
            assert_eq!(info.family, SidereonEngineErrorFamily::None);
            assert_eq!(info.payload_len, 0);

            sidereon_orbit_fit_report_free(success_report);
            crate::sp3::sidereon_sp3_free(sp3);
        }
    }

    fn assert_fit_report_matches_core(
        report: *const SidereonOrbitFitReport,
        expected: &sidereon_core::ephemeris::OrbitFitReport,
    ) {
        unsafe {
            let mut written = 0;
            let mut required = 0;
            assert_eq!(
                sidereon_orbit_fit_report_fits(
                    report,
                    ptr::null_mut(),
                    0,
                    &mut written,
                    &mut required,
                ),
                SidereonStatus::Ok
            );
            assert_eq!(required, expected.fits.len());
            let mut fits = vec![std::mem::zeroed::<SidereonOrbitFitSolution>(); required];
            assert_eq!(
                sidereon_orbit_fit_report_fits(
                    report,
                    fits.as_mut_ptr(),
                    fits.len(),
                    &mut written,
                    &mut required,
                ),
                SidereonStatus::Ok
            );
            assert_eq!(written, expected.fits.len());
            for (actual, core_fit) in fits.iter().zip(expected.fits.values()) {
                assert_eq!(
                    actual.satellite.bytes,
                    satellite_token(core_fit.satellite).bytes
                );
                assert_eq!(
                    actual.initial_state.epoch_s.to_bits(),
                    core_fit.initial_state.epoch_tdb_seconds.to_bits()
                );
                for idx in 0..3 {
                    assert_eq!(
                        actual.initial_state.position_km[idx].to_bits(),
                        core_fit.initial_state.position_km[idx].to_bits()
                    );
                    assert_eq!(
                        actual.initial_state.velocity_km_s[idx].to_bits(),
                        core_fit.initial_state.velocity_km_s[idx].to_bits()
                    );
                }
                assert_eq!(
                    actual.seed_rms_3d_m.to_bits(),
                    core_fit.seed_rms_3d_m.to_bits()
                );
                assert_eq!(
                    actual.fit_rms_3d_m.to_bits(),
                    core_fit.fit_rms_3d_m.to_bits()
                );
                assert_eq!(actual.iterations, core_fit.iterations);
                let expected_geom = geometry_quality_to_c(&core_fit.geometry_quality);
                assert_eq!(actual.geometry_quality.tier, expected_geom.tier);
                assert_eq!(actual.geometry_quality.redundancy, expected_geom.redundancy);
                assert_eq!(actual.geometry_quality.rank, expected_geom.rank);
                assert_eq!(
                    actual.geometry_quality.condition_number.to_bits(),
                    expected_geom.condition_number.to_bits()
                );
                assert_eq!(
                    actual.geometry_quality.gdop.to_bits(),
                    expected_geom.gdop.to_bits()
                );
                assert_eq!(
                    actual.geometry_quality.raim_checkable,
                    expected_geom.raim_checkable
                );
                assert_eq!(
                    actual.geometry_quality.covariance_validated,
                    expected_geom.covariance_validated
                );
                match &core_fit.covariance {
                    sidereon_core::ephemeris::OrbitFitCovariance::Estimated { matrix } => {
                        assert_eq!(
                            actual.covariance.kind,
                            SidereonOrbitFitCovarianceKind::Estimated as u32
                        );
                        let expected_flat = flatten_mat6(**matrix);
                        for (actual_val, expected_val) in
                            actual.covariance.matrix.iter().zip(expected_flat.iter())
                        {
                            assert_eq!(actual_val.to_bits(), expected_val.to_bits());
                        }
                    }
                    sidereon_core::ephemeris::OrbitFitCovariance::Unbounded => {
                        assert_eq!(
                            actual.covariance.kind,
                            SidereonOrbitFitCovarianceKind::Unbounded as u32
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn orbit_fit_v2_estimators_and_trust_region_match_core() {
        assert_eq!(
            sidereon_orbit_fit_estimator_default(),
            SidereonOrbitFitEstimator::Auto
        );
        assert_eq!(
            sidereon_trust_region_solve_default(),
            SidereonTrustRegionSolve::OwnedGaussianFirstTie
        );

        let core_sp3 = Sp3::parse(IGS_SP3_BYTES).expect("valid SP3");
        let sat = GnssSatelliteId::from_str("G01").expect("G01");
        let orientation = TdbEarthOrientationProvider::new();

        unsafe {
            let mut sp3: *mut SidereonSp3 = ptr::null_mut();
            assert_eq!(
                crate::sp3::sidereon_sp3_load(
                    IGS_SP3_BYTES.as_ptr(),
                    IGS_SP3_BYTES.len(),
                    &mut sp3
                ),
                SidereonStatus::Ok
            );

            // 1. Auto estimator matches OrbitFitOptions::default()
            let mut opts_auto: SidereonOrbitFitOptionsV2 = std::mem::zeroed();
            assert_eq!(
                sidereon_orbit_fit_options_v2_init(&mut opts_auto),
                SidereonStatus::Ok
            );
            assert_eq!(opts_auto.estimator, SidereonOrbitFitEstimator::Auto as u32);
            assert_eq!(
                opts_auto.linear_solve,
                SidereonTrustRegionSolve::OwnedGaussianFirstTie as u32
            );
            assert!(!opts_auto.has_explicit_method);
            opts_auto.base.force_model = SidereonPropagationForceModel::TwoBody as u32;

            let mut core_auto = sidereon_core::ephemeris::OrbitFitOptions::default();
            core_auto.force_model = ForceModelKind::TwoBody {
                mu_km3_s2: MU_EARTH,
            };
            let expected_auto = sidereon_core::ephemeris::fit_sp3_ecef_precise_orbit(
                &core_sp3,
                sat,
                &orientation,
                &core_auto,
            )
            .expect("core auto fit");

            let mut report_auto: *mut SidereonOrbitFitReport = ptr::null_mut();
            assert_eq!(
                sidereon_fit_sp3_ecef_precise_orbit_v2(
                    sp3,
                    c"G01".as_ptr(),
                    &opts_auto,
                    ptr::null(),
                    &mut report_auto,
                ),
                SidereonStatus::Ok
            );
            assert_fit_report_matches_core(report_auto, &expected_auto);
            sidereon_orbit_fit_report_free(report_auto);

            // 2. NormalizedQr matches OrbitFitEstimator::NormalizedQr
            let mut opts_qr = opts_auto;
            opts_qr.estimator = SidereonOrbitFitEstimator::NormalizedQr as u32;
            let mut core_qr = core_auto.clone();
            core_qr.estimator = sidereon_core::orbit_determination::OrbitFitEstimator::NormalizedQr;
            let expected_qr = sidereon_core::ephemeris::fit_sp3_ecef_precise_orbit(
                &core_sp3,
                sat,
                &orientation,
                &core_qr,
            )
            .expect("core normalized QR fit");
            let mut report_qr: *mut SidereonOrbitFitReport = ptr::null_mut();
            assert_eq!(
                sidereon_fit_sp3_ecef_precise_orbit_v2(
                    sp3,
                    c"G01".as_ptr(),
                    &opts_qr,
                    ptr::null(),
                    &mut report_qr,
                ),
                SidereonStatus::Ok
            );
            assert_fit_report_matches_core(report_qr, &expected_qr);
            sidereon_orbit_fit_report_free(report_qr);

            // 3. TrustRegion helper matches OrbitFitOptions::trust_region for both solvers
            for (c_solve, core_solve) in [
                (
                    SidereonTrustRegionSolve::OwnedGaussianFirstTie as u32,
                    sidereon_core::astro::math::least_squares::TrustRegionSolve::OwnedGaussianFirstTie,
                ),
                (
                    SidereonTrustRegionSolve::NalgebraLu as u32,
                    sidereon_core::astro::math::least_squares::TrustRegionSolve::NalgebraLu,
                ),
            ] {
                let mut opts_tr: SidereonOrbitFitOptionsV2 = std::mem::zeroed();
                assert_eq!(
                    sidereon_orbit_fit_options_v2_trust_region(c_solve, &mut opts_tr),
                    SidereonStatus::Ok
                );
                assert_eq!(
                    opts_tr.estimator,
                    SidereonOrbitFitEstimator::TrustRegion as u32
                );
                assert_eq!(opts_tr.linear_solve, c_solve);
                opts_tr.base.force_model = SidereonPropagationForceModel::TwoBody as u32;

                let mut core_tr =
                    sidereon_core::ephemeris::OrbitFitOptions::trust_region(core_solve);
                core_tr.force_model = ForceModelKind::TwoBody {
                    mu_km3_s2: MU_EARTH,
                };
                let expected_tr = sidereon_core::ephemeris::fit_sp3_ecef_precise_orbit(
                    &core_sp3,
                    sat,
                    &orientation,
                    &core_tr,
                )
                .expect("core trust-region fit");

                let mut report_tr: *mut SidereonOrbitFitReport = ptr::null_mut();
                assert_eq!(
                    sidereon_fit_sp3_ecef_precise_orbit_v2(
                        sp3,
                        c"G01".as_ptr(),
                        &opts_tr,
                        ptr::null(),
                        &mut report_tr,
                    ),
                    SidereonStatus::Ok
                );
                assert_fit_report_matches_core(report_tr, &expected_tr);
                // Confirm trust-region and normalized QR take distinct estimator paths.
                assert_ne!(
                    expected_tr.fits[&sat].fit_rms_3d_m.to_bits(),
                    expected_qr.fits[&sat].fit_rms_3d_m.to_bits()
                );
                sidereon_orbit_fit_report_free(report_tr);
            }

            // 4. Multi-satellite _v2 entry point matches core.
            let sat_token = satellite_token(sat);
            let mut report_multi: *mut SidereonOrbitFitReport = ptr::null_mut();
            assert_eq!(
                sidereon_fit_sp3_ecef_precise_orbits_v2(
                    sp3,
                    &sat_token,
                    1,
                    &opts_qr,
                    ptr::null(),
                    &mut report_multi,
                ),
                SidereonStatus::Ok
            );
            assert_fit_report_matches_core(report_multi, &expected_qr);
            sidereon_orbit_fit_report_free(report_multi);

            // 5. Invalid enum codes are rejected cleanly.
            let mut bad_opts: SidereonOrbitFitOptionsV2 = std::mem::zeroed();
            assert_eq!(
                sidereon_orbit_fit_options_v2_trust_region(99, &mut bad_opts),
                SidereonStatus::InvalidArgument
            );
            let mut bad_est = opts_auto;
            bad_est.estimator = 99;
            let mut bad_report: *mut SidereonOrbitFitReport = ptr::null_mut();
            assert_eq!(
                sidereon_fit_sp3_ecef_precise_orbit_v2(
                    sp3,
                    c"G01".as_ptr(),
                    &bad_est,
                    ptr::null(),
                    &mut bad_report,
                ),
                SidereonStatus::InvalidArgument
            );
            assert!(bad_report.is_null());

            let mut bad_method = opts_auto;
            bad_method.has_explicit_method = true;
            bad_method.explicit_method = 99;
            assert_eq!(
                sidereon_fit_sp3_ecef_precise_orbit_v2(
                    sp3,
                    c"G01".as_ptr(),
                    &bad_method,
                    ptr::null(),
                    &mut bad_report,
                ),
                SidereonStatus::InvalidArgument
            );
            assert!(bad_report.is_null());

            crate::sp3::sidereon_sp3_free(sp3);
        }
    }

    fn two_satellite_igs_sp3_bytes() -> Vec<u8> {
        let text = std::str::from_utf8(IGS_SP3_BYTES).expect("UTF-8 IGS SP3");
        let mut out = String::with_capacity(4096);
        let mut plus_line = 0usize;
        let mut plus_plus_line = 0usize;
        for line in text.lines() {
            if line.starts_with("+ ") || line.starts_with("+  ") {
                plus_line += 1;
                if plus_line == 1 {
                    out.push_str("+    2   G01G02  0  0  0  0  0  0  0  0  0  0  0  0  0  0  0\n");
                } else {
                    out.push_str("+          0  0  0  0  0  0  0  0  0  0  0  0  0  0  0  0  0\n");
                }
            } else if line.starts_with("++") {
                plus_plus_line += 1;
                if plus_plus_line == 1 {
                    out.push_str("++         2  1  0  0  0  0  0  0  0  0  0  0  0  0  0  0  0\n");
                } else {
                    out.push_str("++         0  0  0  0  0  0  0  0  0  0  0  0  0  0  0  0  0\n");
                }
            } else if line.starts_with('P') {
                if line.starts_with("PG01") || line.starts_with("PG02") {
                    out.push_str(line);
                    out.push('\n');
                }
            } else {
                out.push_str(line);
                out.push('\n');
            }
        }
        out.into_bytes()
    }

    #[test]
    fn orbit_fit_v2_sp3_all_ecef_and_sample_entry_points_match_core() {
        let two_sat_bytes = two_satellite_igs_sp3_bytes();
        let core_sp3 = Sp3::parse(&two_sat_bytes).expect("valid 2-satellite SP3");
        assert_eq!(core_sp3.satellites().len(), 2);
        let sat = GnssSatelliteId::from_str("G01").expect("G01");
        let orientation = TdbEarthOrientationProvider::new();

        unsafe {
            let mut sp3: *mut SidereonSp3 = ptr::null_mut();
            assert_eq!(
                crate::sp3::sidereon_sp3_load(
                    two_sat_bytes.as_ptr(),
                    two_sat_bytes.len(),
                    &mut sp3
                ),
                SidereonStatus::Ok
            );

            // 1. sidereon_fit_sp3_precise_orbit_v2 with NULL options matches OrbitFitOptions::default().
            let core_default = sidereon_core::ephemeris::OrbitFitOptions::default();
            let expected_sp3_default =
                sidereon_core::ephemeris::fit_sp3_precise_orbit(&core_sp3, sat, &core_default)
                    .expect("core default SP3 fit");
            let mut report: *mut SidereonOrbitFitReport = ptr::null_mut();
            assert_eq!(
                sidereon_fit_sp3_precise_orbit_v2(
                    sp3,
                    c"G01".as_ptr(),
                    ptr::null(),
                    ptr::null(),
                    &mut report,
                ),
                SidereonStatus::Ok
            );
            assert_fit_report_matches_core(report, &expected_sp3_default);
            sidereon_orbit_fit_report_free(report);

            // 2. sidereon_fit_sp3_precise_orbit_v2 with explicit TrustRegion + has_explicit_method = true (DP54).
            let mut opts_explicit_dp54: SidereonOrbitFitOptionsV2 = std::mem::zeroed();
            assert_eq!(
                sidereon_orbit_fit_options_v2_trust_region(
                    SidereonTrustRegionSolve::OwnedGaussianFirstTie as u32,
                    &mut opts_explicit_dp54,
                ),
                SidereonStatus::Ok
            );
            opts_explicit_dp54.base.force_model = SidereonPropagationForceModel::TwoBody as u32;
            opts_explicit_dp54.has_explicit_method = true;
            opts_explicit_dp54.explicit_method = SidereonIntegrationMethod::DormandPrince54 as u32;

            let mut core_explicit_dp54 = sidereon_core::ephemeris::OrbitFitOptions::trust_region(
                sidereon_core::astro::math::least_squares::TrustRegionSolve::OwnedGaussianFirstTie,
            );
            core_explicit_dp54.force_model = ForceModelKind::TwoBody {
                mu_km3_s2: MU_EARTH,
            };
            core_explicit_dp54.integrator_options.method = Some(IntegrationMethod::DormandPrince54);

            let expected_sp3_explicit = sidereon_core::ephemeris::fit_sp3_precise_orbit(
                &core_sp3,
                sat,
                &core_explicit_dp54,
            )
            .expect("core explicit DP54 SP3 fit");
            report = ptr::null_mut();
            assert_eq!(
                sidereon_fit_sp3_precise_orbit_v2(
                    sp3,
                    c"G01".as_ptr(),
                    &opts_explicit_dp54,
                    ptr::null(),
                    &mut report,
                ),
                SidereonStatus::Ok
            );
            assert_fit_report_matches_core(report, &expected_sp3_explicit);
            sidereon_orbit_fit_report_free(report);

            // 3. sidereon_fit_all_sp3_ecef_precise_orbits_v2 with NULL options matches core for all satellites.
            let expected_all_default = sidereon_core::ephemeris::fit_all_sp3_ecef_precise_orbits(
                &core_sp3,
                &orientation,
                &core_default,
            )
            .expect("core default all-ECEF fit");
            assert_eq!(expected_all_default.fits.len(), 2);
            report = ptr::null_mut();
            assert_eq!(
                sidereon_fit_all_sp3_ecef_precise_orbits_v2(
                    sp3,
                    ptr::null(),
                    ptr::null(),
                    &mut report,
                ),
                SidereonStatus::Ok
            );
            assert_fit_report_matches_core(report, &expected_all_default);
            sidereon_orbit_fit_report_free(report);

            // 4. sidereon_fit_all_sp3_ecef_precise_orbits_v2 with NormalizedQr and explicit DP853 method.
            let mut opts_all_qr: SidereonOrbitFitOptionsV2 = std::mem::zeroed();
            assert_eq!(
                sidereon_orbit_fit_options_v2_init(&mut opts_all_qr),
                SidereonStatus::Ok
            );
            opts_all_qr.base.force_model = SidereonPropagationForceModel::TwoBody as u32;
            opts_all_qr.estimator = SidereonOrbitFitEstimator::NormalizedQr as u32;
            opts_all_qr.has_explicit_method = true;
            opts_all_qr.explicit_method = SidereonIntegrationMethod::DormandPrince853 as u32;

            let mut core_all_qr = sidereon_core::ephemeris::OrbitFitOptions::default();
            core_all_qr.force_model = ForceModelKind::TwoBody {
                mu_km3_s2: MU_EARTH,
            };
            core_all_qr.estimator =
                sidereon_core::orbit_determination::OrbitFitEstimator::NormalizedQr;
            core_all_qr.integrator_options.method = Some(IntegrationMethod::DormandPrince853);

            let expected_all_qr = sidereon_core::ephemeris::fit_all_sp3_ecef_precise_orbits(
                &core_sp3,
                &orientation,
                &core_all_qr,
            )
            .expect("core NormalizedQr all-ECEF fit");
            report = ptr::null_mut();
            assert_eq!(
                sidereon_fit_all_sp3_ecef_precise_orbits_v2(
                    sp3,
                    &opts_all_qr,
                    ptr::null(),
                    &mut report,
                ),
                SidereonStatus::Ok
            );
            assert_fit_report_matches_core(report, &expected_all_qr);
            sidereon_orbit_fit_report_free(report);

            // 5. sidereon_fit_precise_ephemeris_sample_orbit_v2 with NULL options and explicit DP853 TrustRegion.
            let mut written = 0usize;
            let mut required = 0usize;
            assert_eq!(
                crate::sp3::sidereon_sp3_precise_ephemeris_samples(
                    sp3,
                    ptr::null_mut(),
                    0,
                    &mut written,
                    &mut required,
                ),
                SidereonStatus::Ok
            );
            assert!(required > 0);
            let mut c_samples =
                vec![std::mem::zeroed::<SidereonPreciseEphemerisSample>(); required];
            assert_eq!(
                crate::sp3::sidereon_sp3_precise_ephemeris_samples(
                    sp3,
                    c_samples.as_mut_ptr(),
                    c_samples.len(),
                    &mut written,
                    &mut required,
                ),
                SidereonStatus::Ok
            );
            assert_eq!(written, required);
            let core_samples = core_sp3.precise_ephemeris_samples();
            assert_eq!(core_samples.len(), c_samples.len());

            let expected_sample_default =
                sidereon_core::ephemeris::fit_precise_ephemeris_sample_orbit(
                    &core_samples,
                    sat,
                    &core_default,
                )
                .expect("core default sample fit");
            report = ptr::null_mut();
            assert_eq!(
                sidereon_fit_precise_ephemeris_sample_orbit_v2(
                    c_samples.as_ptr(),
                    c_samples.len(),
                    c"G01".as_ptr(),
                    ptr::null(),
                    ptr::null(),
                    &mut report,
                ),
                SidereonStatus::Ok
            );
            assert_fit_report_matches_core(report, &expected_sample_default);
            sidereon_orbit_fit_report_free(report);

            let mut opts_sample_tr_dp853: SidereonOrbitFitOptionsV2 = std::mem::zeroed();
            assert_eq!(
                sidereon_orbit_fit_options_v2_trust_region(
                    SidereonTrustRegionSolve::NalgebraLu as u32,
                    &mut opts_sample_tr_dp853,
                ),
                SidereonStatus::Ok
            );
            opts_sample_tr_dp853.base.force_model = SidereonPropagationForceModel::TwoBody as u32;
            opts_sample_tr_dp853.has_explicit_method = true;
            opts_sample_tr_dp853.explicit_method =
                SidereonIntegrationMethod::DormandPrince853 as u32;

            let mut core_sample_tr_dp853 = sidereon_core::ephemeris::OrbitFitOptions::trust_region(
                sidereon_core::astro::math::least_squares::TrustRegionSolve::NalgebraLu,
            );
            core_sample_tr_dp853.force_model = ForceModelKind::TwoBody {
                mu_km3_s2: MU_EARTH,
            };
            core_sample_tr_dp853.integrator_options.method =
                Some(IntegrationMethod::DormandPrince853);

            let expected_sample_tr_dp853 =
                sidereon_core::ephemeris::fit_precise_ephemeris_sample_orbit(
                    &core_samples,
                    sat,
                    &core_sample_tr_dp853,
                )
                .expect("core explicit DP853 TrustRegion sample fit");
            report = ptr::null_mut();
            assert_eq!(
                sidereon_fit_precise_ephemeris_sample_orbit_v2(
                    c_samples.as_ptr(),
                    c_samples.len(),
                    c"G01".as_ptr(),
                    &opts_sample_tr_dp853,
                    ptr::null(),
                    &mut report,
                ),
                SidereonStatus::Ok
            );
            assert_fit_report_matches_core(report, &expected_sample_tr_dp853);
            // The stated method takes effect: 5(4) gives another fit.
            let mut core_sample_tr_dp54 = sidereon_core::ephemeris::OrbitFitOptions::trust_region(
                sidereon_core::astro::math::least_squares::TrustRegionSolve::NalgebraLu,
            );
            core_sample_tr_dp54.force_model = ForceModelKind::TwoBody {
                mu_km3_s2: MU_EARTH,
            };
            core_sample_tr_dp54.integrator_options.method =
                Some(IntegrationMethod::DormandPrince54);
            let expected_sample_tr_dp54 =
                sidereon_core::ephemeris::fit_precise_ephemeris_sample_orbit(
                    &core_samples,
                    sat,
                    &core_sample_tr_dp54,
                )
                .expect("core explicit DP54 TrustRegion sample fit");
            assert_ne!(
                expected_sample_tr_dp853.fits[&sat].fit_rms_3d_m.to_bits(),
                expected_sample_tr_dp54.fits[&sat].fit_rms_3d_m.to_bits()
            );
            sidereon_orbit_fit_report_free(report);

            // Verify newly exposed orbit_determination entry points match core bit-for-bit.
            let mut opts_two_body = std::mem::MaybeUninit::<SidereonOrbitFitOptionsV2>::uninit();
            assert_eq!(
                sidereon_orbit_fit_options_v2_init(opts_two_body.as_mut_ptr()),
                SidereonStatus::Ok
            );
            let mut opts_two_body = opts_two_body.assume_init();
            opts_two_body.base.force_model = SidereonPropagationForceModel::TwoBody as u32;
            let mut core_two_body = sidereon::orbit_determination::OrbitFitOptions::default();
            core_two_body.force_model = ForceModelKind::TwoBody {
                mu_km3_s2: MU_EARTH,
            };

            let mut degraded = true;
            let expected_valid =
                sidereon::orbit_determination::fit_sp3_precise_orbit_with_validity(
                    &(*sp3).inner,
                    sat,
                    &core_two_body,
                    sidereon_core::astro::time::ValidityMode::Strict,
                )
                .expect("core valid sp3 fit");
            assert_eq!(
                sidereon_fit_sp3_precise_orbit_with_validity(
                    sp3,
                    c"G01".as_ptr(),
                    &opts_two_body,
                    ptr::null(),
                    false,
                    &mut report,
                    &mut degraded,
                ),
                SidereonStatus::Ok
            );
            assert_eq!(degraded, expected_valid.degraded.is_some());
            assert_fit_report_matches_core(report, &expected_valid.value);
            let seed = expected_valid.value.fits[&sat].initial_state;
            sidereon_orbit_fit_report_free(report);

            let c_seed = SidereonCartesianState {
                epoch_s: seed.epoch_tdb_seconds,
                position_km: seed.position_km.into(),
                velocity_km_s: seed.velocity_km_s.into(),
            };
            let expected_seeded =
                sidereon::orbit_determination::fit_sp3_precise_orbit_with_initial_state(
                    &(*sp3).inner,
                    sat,
                    seed,
                    &core_two_body,
                )
                .expect("core seeded sp3 fit");
            assert_eq!(
                sidereon_fit_sp3_precise_orbit_with_initial_state(
                    sp3,
                    c"G01".as_ptr(),
                    &c_seed,
                    &opts_two_body,
                    ptr::null(),
                    &mut report,
                ),
                SidereonStatus::Ok
            );
            assert_fit_report_matches_core(report, &expected_seeded);
            sidereon_orbit_fit_report_free(report);

            let sat_tokens = [satellite_token_from_text("G01")];
            let expected_multi = sidereon::orbit_determination::fit_sp3_precise_orbits(
                &(*sp3).inner,
                &[sat],
                &core_two_body,
            )
            .expect("core multi sp3 fit");
            assert_eq!(
                sidereon_fit_sp3_precise_orbits(
                    sp3,
                    sat_tokens.as_ptr(),
                    sat_tokens.len(),
                    &opts_two_body,
                    ptr::null(),
                    &mut report,
                ),
                SidereonStatus::Ok
            );
            assert_fit_report_matches_core(report, &expected_multi);
            sidereon_orbit_fit_report_free(report);

            let expected_sample_multi =
                sidereon::orbit_determination::fit_precise_ephemeris_sample_orbits(
                    &core_samples,
                    &[sat],
                    &core_two_body,
                )
                .expect("core sample multi fit");
            assert_eq!(
                sidereon_fit_precise_ephemeris_sample_orbits(
                    c_samples.as_ptr(),
                    c_samples.len(),
                    sat_tokens.as_ptr(),
                    sat_tokens.len(),
                    &opts_two_body,
                    ptr::null(),
                    &mut report,
                ),
                SidereonStatus::Ok
            );
            assert_fit_report_matches_core(report, &expected_sample_multi);
            sidereon_orbit_fit_report_free(report);

            let expected_ecef_valid =
                sidereon::orbit_determination::fit_sp3_ecef_precise_orbit_with_validity(
                    &(*sp3).inner,
                    sat,
                    &TdbEarthOrientationProvider::new(),
                    &core_two_body,
                    sidereon_core::astro::time::ValidityMode::Strict,
                )
                .expect("core ecef valid fit");
            assert_eq!(
                sidereon_fit_sp3_ecef_precise_orbit_with_validity(
                    sp3,
                    c"G01".as_ptr(),
                    ptr::null(),
                    &opts_two_body,
                    ptr::null(),
                    false,
                    &mut report,
                    &mut degraded,
                ),
                SidereonStatus::Ok
            );
            assert_eq!(degraded, expected_ecef_valid.degraded.is_some());
            assert_fit_report_matches_core(report, &expected_ecef_valid.value);
            sidereon_orbit_fit_report_free(report);

            crate::sp3::sidereon_sp3_free(sp3);
        }
    }

    /// With a UT1 policy in the call and no provider in the environment, the
    /// built-in Earth orientation of the force model has the policy of the call.
    #[test]
    fn built_in_orientation_has_the_ut1_policy_of_the_fit() {
        type Configure = fn(&mut SidereonOrbitFitOptions);
        let models: [Configure; 4] = [
            |fit| fit.force_model = SidereonPropagationForceModel::EarthPhaseB as u32,
            |fit| {
                fit.force_model = SidereonPropagationForceModel::Composite as u32;
                fit.force_components.has_solid_earth_tide = true;
            },
            |fit| {
                fit.force_model = SidereonPropagationForceModel::Composite as u32;
                fit.force_components.has_solid_earth_pole_tide = true;
            },
            |fit| {
                fit.force_model = SidereonPropagationForceModel::Composite as u32;
                fit.force_components.has_spherical_harmonic = true;
                fit.force_components.spherical_harmonic_max_degree = 4;
                fit.force_components.spherical_harmonic_max_order = 4;
            },
        ];
        let sat = GnssSatelliteId::from_str("G01").expect("G01");
        unsafe {
            let mut sp3 = ptr::null_mut();
            assert_eq!(
                crate::sp3::sidereon_sp3_load(
                    IGS_SP3_BYTES.as_ptr(),
                    IGS_SP3_BYTES.len(),
                    &mut sp3
                ),
                SidereonStatus::Ok
            );
            for configure in models {
                for mode in [ValidityMode::Permissive, ValidityMode::Strict] {
                    let permissive = mode == ValidityMode::Permissive;
                    let mut v2 = std::mem::MaybeUninit::uninit();
                    assert_eq!(
                        sidereon_orbit_fit_options_v2_init(v2.as_mut_ptr()),
                        SidereonStatus::Ok
                    );
                    let mut v2 = v2.assume_init();
                    configure(&mut v2.base);
                    v2.base.integrator = SidereonPropagationIntegrator::Rk4 as u32;
                    v2.base.initial_step_s = 300.0;
                    let mut v3 = std::mem::MaybeUninit::uninit();
                    assert_eq!(
                        sidereon_orbit_fit_options_v3_init(v3.as_mut_ptr()),
                        SidereonStatus::Ok
                    );
                    let mut v3 = v3.assume_init();
                    configure(&mut v3.base.base);
                    v3.base.base.integrator = SidereonPropagationIntegrator::Rk4 as u32;
                    v3.base.base.initial_step_s = 300.0;

                    let mut core = orbit_fit_options_v2_from_c("test", &v2, ptr::null(), mode)
                        .expect("valid options");
                    core.propagation_context = PropagationContext::new()
                        .with_body_fixed_frame_provider(Arc::new(
                            TdbEarthOrientationProvider::new().with_validity(mode),
                        ));
                    let expected =
                        sidereon::orbit_determination::fit_sp3_precise_orbit_with_validity(
                            &(*sp3).inner,
                            sat,
                            &core,
                            mode,
                        )
                        .expect("engine fit");

                    let mut report = ptr::null_mut();
                    let mut degraded = false;
                    assert_eq!(
                        sidereon_fit_sp3_precise_orbit_with_validity(
                            sp3,
                            c"G01".as_ptr(),
                            &v2,
                            ptr::null(),
                            permissive,
                            &mut report,
                            &mut degraded,
                        ),
                        SidereonStatus::Ok
                    );
                    assert_eq!(degraded, expected.degraded.is_some());
                    assert_fit_report_matches_core(report, &expected.value);
                    sidereon_orbit_fit_report_free(report);

                    report = ptr::null_mut();
                    assert_eq!(
                        sidereon_fit_sp3_precise_orbit_with_validity_v3(
                            sp3,
                            c"G01".as_ptr(),
                            &v3,
                            ptr::null(),
                            permissive,
                            &mut report,
                            &mut degraded,
                        ),
                        SidereonStatus::Ok
                    );
                    assert_eq!(degraded, expected.degraded.is_some());
                    assert_fit_report_matches_core(report, &expected.value);
                    sidereon_orbit_fit_report_free(report);
                }
            }
            crate::sp3::sidereon_sp3_free(sp3);
        }
    }

    #[test]
    fn orbit_fit_v3_geometry_thresholds_match_core_and_validate() {
        use sidereon_core::geometry_quality::{GeometryQualityThresholds, ObservabilityTier};

        let core_sp3 = Sp3::parse(IGS_SP3_BYTES).expect("valid SP3");
        let sat = GnssSatelliteId::from_str("G01").expect("G01");

        unsafe {
            let mut sp3: *mut SidereonSp3 = ptr::null_mut();
            assert_eq!(
                crate::sp3::sidereon_sp3_load(
                    IGS_SP3_BYTES.as_ptr(),
                    IGS_SP3_BYTES.len(),
                    &mut sp3,
                ),
                SidereonStatus::Ok
            );

            // Verify V3 initializers match core defaults.
            let mut opts_default = std::mem::MaybeUninit::<SidereonOrbitFitOptionsV3>::uninit();
            assert_eq!(
                sidereon_orbit_fit_options_v3_init(opts_default.as_mut_ptr()),
                SidereonStatus::Ok
            );
            let mut opts = opts_default.assume_init();
            let core_default_thresh = GeometryQualityThresholds::default();
            assert_eq!(opts.abi_version, SIDEREON_ORBIT_FIT_OPTIONS_V3_ABI);
            assert_eq!(
                opts.geometry_thresholds.cond_cutoff.to_bits(),
                core_default_thresh.cond_cutoff.to_bits()
            );
            assert_eq!(
                opts.geometry_thresholds.gdop_cutoff.to_bits(),
                core_default_thresh.gdop_cutoff.to_bits()
            );

            let mut opts_tr = std::mem::MaybeUninit::<SidereonOrbitFitOptionsV3>::uninit();
            assert_eq!(
                sidereon_orbit_fit_options_v3_trust_region(
                    SidereonTrustRegionSolve::OwnedGaussianFirstTie as u32,
                    opts_tr.as_mut_ptr(),
                ),
                SidereonStatus::Ok
            );
            let opts_tr = opts_tr.assume_init();
            assert_eq!(opts_tr.abi_version, SIDEREON_ORBIT_FIT_OPTIONS_V3_ABI);
            assert_eq!(
                opts_tr.base.estimator,
                SidereonOrbitFitEstimator::TrustRegion as u32
            );
            assert_eq!(
                opts_tr.base.linear_solve,
                SidereonTrustRegionSolve::OwnedGaussianFirstTie as u32
            );
            assert_eq!(
                opts_tr.geometry_thresholds.cond_cutoff.to_bits(),
                core_default_thresh.cond_cutoff.to_bits()
            );
            assert_eq!(
                opts_tr.geometry_thresholds.gdop_cutoff.to_bits(),
                core_default_thresh.gdop_cutoff.to_bits()
            );

            // Baseline fit with TwoBody and default thresholds to inspect actual cond/gdop.
            opts.base.base.force_model = SidereonPropagationForceModel::TwoBody as u32;
            let mut core_opts = sidereon::orbit_determination::OrbitFitOptions::default();
            core_opts.force_model = ForceModelKind::TwoBody {
                mu_km3_s2: MU_EARTH,
            };
            let baseline =
                sidereon::orbit_determination::fit_sp3_precise_orbit(&core_sp3, sat, &core_opts)
                    .expect("baseline core fit");
            let base_geom = baseline.fits[&sat].geometry_quality;
            assert!(base_geom.condition_number.is_finite() && base_geom.condition_number > 0.0);
            assert!(base_geom.gdop.is_finite() && base_geom.gdop > 0.0);

            // Choose loose thresholds so the tier is guaranteed Nominal, and tight thresholds
            // (both via cond_cutoff and via gdop_cutoff) so the tier flips to Weak.
            let loose = GeometryQualityThresholds {
                cond_cutoff: base_geom.condition_number * 10.0 + 1.0,
                gdop_cutoff: base_geom.gdop * 10.0 + 1.0,
            };
            let tight_cond = GeometryQualityThresholds {
                cond_cutoff: base_geom.condition_number * 0.5,
                gdop_cutoff: loose.gdop_cutoff,
            };
            let tight_gdop = GeometryQualityThresholds {
                cond_cutoff: loose.cond_cutoff,
                gdop_cutoff: base_geom.gdop * 0.5,
            };

            let mut core_loose = core_opts.clone();
            core_loose.geometry_thresholds = loose;
            let exp_loose =
                sidereon::orbit_determination::fit_sp3_precise_orbit(&core_sp3, sat, &core_loose)
                    .expect("core loose fit");
            assert_eq!(
                exp_loose.fits[&sat].geometry_quality.tier,
                ObservabilityTier::Nominal
            );

            let mut core_tight_cond = core_opts.clone();
            core_tight_cond.geometry_thresholds = tight_cond;
            let exp_tight_cond = sidereon::orbit_determination::fit_sp3_precise_orbit(
                &core_sp3,
                sat,
                &core_tight_cond,
            )
            .expect("core tight cond fit");
            assert_eq!(
                exp_tight_cond.fits[&sat].geometry_quality.tier,
                ObservabilityTier::Weak
            );

            let mut core_tight_gdop = core_opts.clone();
            core_tight_gdop.geometry_thresholds = tight_gdop;
            let exp_tight_gdop = sidereon::orbit_determination::fit_sp3_precise_orbit(
                &core_sp3,
                sat,
                &core_tight_gdop,
            )
            .expect("core tight gdop fit");
            assert_eq!(
                exp_tight_gdop.fits[&sat].geometry_quality.tier,
                ObservabilityTier::Weak
            );

            for (thresholds, expected) in [
                (loose, &exp_loose),
                (tight_cond, &exp_tight_cond),
                (tight_gdop, &exp_tight_gdop),
            ] {
                let mut v3 = opts;
                v3.geometry_thresholds = SidereonGeometryQualityThresholds {
                    cond_cutoff: thresholds.cond_cutoff,
                    gdop_cutoff: thresholds.gdop_cutoff,
                };
                let mut report: *mut SidereonOrbitFitReport = ptr::null_mut();
                assert_eq!(
                    sidereon_fit_sp3_precise_orbit_v3(
                        sp3,
                        c"G01".as_ptr(),
                        &v3,
                        ptr::null(),
                        &mut report,
                    ),
                    SidereonStatus::Ok
                );
                assert_fit_report_matches_core(report, expected);
                sidereon_orbit_fit_report_free(report);
            }

            // Also verify ECEF, multi-satellite, seeded, and validity V3 entry points
            // propagate tight geometry_thresholds bit-for-bit against sidereon-core.
            let mut v3_tight = opts;
            v3_tight.geometry_thresholds = SidereonGeometryQualityThresholds {
                cond_cutoff: tight_cond.cond_cutoff,
                gdop_cutoff: tight_cond.gdop_cutoff,
            };

            let mut report: *mut SidereonOrbitFitReport = ptr::null_mut();
            let mut degraded = true;
            let exp_valid = sidereon::orbit_determination::fit_sp3_precise_orbit_with_validity(
                &core_sp3,
                sat,
                &core_tight_cond,
                sidereon_core::astro::time::ValidityMode::Strict,
            )
            .expect("core tight valid");
            assert_eq!(
                sidereon_fit_sp3_precise_orbit_with_validity_v3(
                    sp3,
                    c"G01".as_ptr(),
                    &v3_tight,
                    ptr::null(),
                    false,
                    &mut report,
                    &mut degraded,
                ),
                SidereonStatus::Ok
            );
            assert_eq!(degraded, exp_valid.degraded.is_some());
            assert_fit_report_matches_core(report, &exp_valid.value);
            sidereon_orbit_fit_report_free(report);

            let exp_ecef = sidereon::orbit_determination::fit_sp3_ecef_precise_orbit(
                &core_sp3,
                sat,
                &TdbEarthOrientationProvider::new(),
                &core_tight_cond,
            )
            .expect("core ecef tight");
            assert_eq!(
                sidereon_fit_sp3_ecef_precise_orbit_v3(
                    sp3,
                    c"G01".as_ptr(),
                    &v3_tight,
                    ptr::null(),
                    &mut report,
                ),
                SidereonStatus::Ok
            );
            assert_fit_report_matches_core(report, &exp_ecef);
            sidereon_orbit_fit_report_free(report);

            let sat_tokens = [satellite_token_from_text("G01")];
            let exp_multi = sidereon::orbit_determination::fit_sp3_precise_orbits(
                &core_sp3,
                &[sat],
                &core_tight_cond,
            )
            .expect("core multi tight");
            assert_eq!(
                sidereon_fit_sp3_precise_orbits_v3(
                    sp3,
                    sat_tokens.as_ptr(),
                    sat_tokens.len(),
                    &v3_tight,
                    ptr::null(),
                    &mut report,
                ),
                SidereonStatus::Ok
            );
            assert_fit_report_matches_core(report, &exp_multi);
            sidereon_orbit_fit_report_free(report);

            // Seed a real engine error first, then verify invalid thresholds and ABI version
            // return SIDEREON_STATUS_INVALID_ARGUMENT, exact op prefix, and clear the engine error.
            let mut err_report: *mut SidereonOrbitFitReport = ptr::null_mut();
            assert_eq!(
                sidereon_fit_sp3_precise_orbit_v3(
                    sp3,
                    c"G99".as_ptr(),
                    &v3_tight,
                    ptr::null(),
                    &mut err_report,
                ),
                SidereonStatus::InvalidArgument
            );
            let mut info = std::mem::MaybeUninit::<SidereonEngineErrorInfo>::uninit();
            assert_eq!(
                sidereon_last_engine_error_info(info.as_mut_ptr()),
                SidereonStatus::Ok
            );
            assert_eq!(
                info.assume_init().family,
                SidereonEngineErrorFamily::OrbitFit
            );

            for bad_thresholds in [
                SidereonGeometryQualityThresholds {
                    cond_cutoff: f64::NAN,
                    gdop_cutoff: 10.0,
                },
                SidereonGeometryQualityThresholds {
                    cond_cutoff: f64::INFINITY,
                    gdop_cutoff: 10.0,
                },
                SidereonGeometryQualityThresholds {
                    cond_cutoff: 0.0,
                    gdop_cutoff: 10.0,
                },
                SidereonGeometryQualityThresholds {
                    cond_cutoff: -5.0,
                    gdop_cutoff: 10.0,
                },
                SidereonGeometryQualityThresholds {
                    cond_cutoff: 1.0e8,
                    gdop_cutoff: f64::NAN,
                },
                SidereonGeometryQualityThresholds {
                    cond_cutoff: 1.0e8,
                    gdop_cutoff: f64::NEG_INFINITY,
                },
                SidereonGeometryQualityThresholds {
                    cond_cutoff: 1.0e8,
                    gdop_cutoff: 0.0,
                },
                SidereonGeometryQualityThresholds {
                    cond_cutoff: 1.0e8,
                    gdop_cutoff: -1.0,
                },
            ] {
                let mut bad_v3 = opts;
                bad_v3.geometry_thresholds = bad_thresholds;
                let mut rejected: *mut SidereonOrbitFitReport = ptr::null_mut();
                assert_eq!(
                    sidereon_fit_sp3_precise_orbit_v3(
                        sp3,
                        c"G01".as_ptr(),
                        &bad_v3,
                        ptr::null(),
                        &mut rejected,
                    ),
                    SidereonStatus::InvalidArgument
                );
                assert!(rejected.is_null());
                let mut msg_buf = [0 as c_char; 256];
                sidereon_last_error_message(msg_buf.as_mut_ptr(), msg_buf.len());
                let msg = std::ffi::CStr::from_ptr(msg_buf.as_ptr()).to_string_lossy();
                assert!(
                    msg.starts_with("sidereon_fit_sp3_precise_orbit_v3:"),
                    "unexpected error message: {msg}"
                );
                assert_eq!(
                    sidereon_last_engine_error_info(info.as_mut_ptr()),
                    SidereonStatus::Ok
                );
                assert_eq!(info.assume_init().family, SidereonEngineErrorFamily::None);
            }

            let mut bad_abi = opts;
            bad_abi.abi_version = 99;
            let mut rejected: *mut SidereonOrbitFitReport = ptr::null_mut();
            assert_eq!(
                sidereon_fit_sp3_precise_orbit_v3(
                    sp3,
                    c"G01".as_ptr(),
                    &bad_abi,
                    ptr::null(),
                    &mut rejected,
                ),
                SidereonStatus::InvalidArgument
            );
            assert!(rejected.is_null());

            crate::sp3::sidereon_sp3_free(sp3);
        }
    }

    #[test]
    fn orbit_fit_v3_with_space_weather_table_policy_matches_core_bitwise() {
        use crate::space_weather::{
            sidereon_space_weather_policy_lenient, sidereon_space_weather_table_free,
            sidereon_space_weather_table_parse_csv, sidereon_space_weather_table_with_policy,
        };
        use sidereon_core::astro::forces::SpaceWeatherSource;
        use sidereon_core::astro::space_weather::{parse_csv, SpaceWeatherPolicy};
        use sidereon_core::astro::time::civil::j2000_seconds;
        use sidereon_core::astro::time::TimeScale;

        const MONTHLY_CSV: &str = "DATE,BSRN,ND,KP1,KP2,KP3,KP4,KP5,KP6,KP7,KP8,KP_SUM,AP1,AP2,AP3,AP4,AP5,AP6,AP7,AP8,AP_AVG,CP,C9,ISN,F10.7_OBS,F10.7_ADJ,F10.7_DATA_TYPE,F10.7_OBS_CENTER81,F10.7_OBS_LAST81,F10.7_ADJ_CENTER81,F10.7_ADJ_LAST81\n\
            2024-05-09,2556,1,23,27,30,33,40,50,47,37,287,9,12,15,18,27,48,39,22,24,1.2,5,120,165.1,162.0,OBS,150.1,149.8,147.0,146.6\n\
            2024-05-10,2556,2,40,50,60,70,67,57,47,37,428,27,48,80,132,111,67,39,22,66,1.8,7,121,190.2,187.1,OBS,151.2,150.9,148.0,147.6\n\
            2024-05-11,2556,3,33,30,27,23,20,17,13,10,173,18,15,12,9,7,6,5,4,10,0.8,3,119,176.3,173.0,OBS,152.3,151.1,149.0,148.2\n\
            2024-06-01,2557,24,,,,,,,,,,,,,,,,,,,,,118,171.0,168.0,PRM,153.0,152.0,150.0,149.0\n";

        let core_table = Arc::new(parse_csv(MONTHLY_CSV).expect("valid CSV").value);
        let t0 = j2000_seconds(2024, 6, 15, 12, 0, 0.0);
        let sat = GnssSatelliteId::from_str("G01").expect("G01");
        let drag = DragParameters::from_bc_factor_m2_kg(
            0.02,
            SpaceWeather::default(),
            DragForce::DEFAULT_REENTRY_ALTITUDE_KM,
        )
        .expect("valid drag");
        let seed_state = CartesianState {
            epoch_tdb_seconds: t0,
            position_km: [6778.137, 0.0, 0.0].into(),
            velocity_km_s: [0.0, 7.6686, 0.0].into(),
        };
        let prop = StatePropagator {
            initial: seed_state,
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
        let epochs: Vec<f64> = (0..=10).map(|i| t0 + (i as f64) * 60.0).collect();
        let truth_states = prop.ephemeris(&epochs).expect("truth LEO arc");
        let core_samples: Vec<sidereon_core::ephemeris::PreciseEphemerisSample> = truth_states
            .iter()
            .map(|st| {
                sidereon_core::ephemeris::PreciseEphemerisSample::new(
                    sat,
                    instant_from_j2000_seconds(
                        "test",
                        "epoch",
                        TimeScale::Tdb,
                        st.epoch_tdb_seconds,
                    )
                    .expect("valid TDB instant"),
                    [
                        st.position_km.x * 1000.0,
                        st.position_km.y * 1000.0,
                        st.position_km.z * 1000.0,
                    ],
                    None,
                )
            })
            .collect();
        let c_samples: Vec<SidereonPreciseEphemerisSample> = core_samples
            .iter()
            .zip(truth_states.iter())
            .map(|(s, st)| SidereonPreciseEphemerisSample {
                sat: satellite_token_from_text("G01"),
                time_scale: SidereonTimeScale::Tdb as u32,
                epoch_j2000_s: st.epoch_tdb_seconds,
                position_ecef_m: s.position_ecef_m,
                has_clock_s: false,
                clock_s: 0.0,
                clock_event: false,
            })
            .collect();

        let mut core_opts = sidereon::orbit_determination::OrbitFitOptions::default();
        core_opts.force_model = ForceModelKind::TwoBody {
            mu_km3_s2: MU_EARTH,
        };
        core_opts.drag = Some(drag);
        core_opts.space_weather = Some(SpaceWeatherSource::TableWithPolicy(
            core_table,
            SpaceWeatherPolicy::lenient(),
        ));
        let expected = sidereon::orbit_determination::fit_precise_ephemeris_sample_orbit(
            &core_samples,
            sat,
            &core_opts,
        )
        .expect("core lenient orbit fit");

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

            let mut opts = std::mem::MaybeUninit::<SidereonOrbitFitOptionsV3>::uninit();
            assert_eq!(
                sidereon_orbit_fit_options_v3_init(opts.as_mut_ptr()),
                SidereonStatus::Ok
            );
            let mut opts = opts.assume_init();
            opts.base.base.force_model = SidereonPropagationForceModel::TwoBody as u32;
            opts.base.base.has_drag = true;
            opts.base.base.drag = drag_parameters_to_c(drag);

            let strict_env = SidereonStatePropagationEnvironment {
                gravity_tide_system: SidereonGravityTideSystem::TideFree as u32,
                solar_shadow: ptr::null(),
                earth_radiation_pressure: ptr::null(),
                context: ptr::null(),
                space_weather: strict_table,
            };
            let mut report: *mut SidereonOrbitFitReport = ptr::null_mut();
            assert_eq!(
                sidereon_fit_precise_ephemeris_sample_orbit_v3(
                    c_samples.as_ptr(),
                    c_samples.len(),
                    c"G01".as_ptr(),
                    &opts,
                    &strict_env,
                    &mut report,
                ),
                SidereonStatus::Solve
            );
            assert!(report.is_null());

            let lenient_env = SidereonStatePropagationEnvironment {
                space_weather: lenient_table,
                ..strict_env
            };
            assert_eq!(
                sidereon_fit_precise_ephemeris_sample_orbit_v3(
                    c_samples.as_ptr(),
                    c_samples.len(),
                    c"G01".as_ptr(),
                    &opts,
                    &lenient_env,
                    &mut report,
                ),
                SidereonStatus::Ok
            );
            assert_fit_report_matches_core(report, &expected);
            sidereon_orbit_fit_report_free(report);
            sidereon_space_weather_table_free(lenient_table);
            sidereon_space_weather_table_free(strict_table);
        }
    }
}
