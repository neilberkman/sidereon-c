use super::*;
use crate::engine_error::{
    engine_error_operation_boundary, record_engine_error, SidereonEngineErrorFamily,
};

fn error_node(kind: &str, fields: serde_json::Value) -> serde_json::Value {
    serde_json::json!({
        "kind": kind,
        "fields": fields,
    })
}

pub(crate) fn conjunction_error_value(
    error: &sidereon_core::astro::conjunction::ConjunctionError,
) -> serde_json::Value {
    use sidereon_core::astro::conjunction::ConjunctionError as E;
    match error {
        E::NonFinite { field } => error_node("non_finite", serde_json::json!({ "field": field })),
        E::NotPositive { field } => {
            error_node("not_positive", serde_json::json!({ "field": field }))
        }
        E::UndefinedFrame => error_node("undefined_frame", serde_json::json!({})),
    }
}

pub(crate) fn event_finder_error_value(
    error: &sidereon_core::astro::events::EventFinderError,
) -> serde_json::Value {
    use sidereon_core::astro::events::EventFinderError as E;
    match error {
        E::InvalidInput { field, reason } => error_node(
            "invalid_input",
            serde_json::json!({
                "field": field,
                "reason": reason,
            }),
        ),
        E::Ut1OutsideCoverage(reason) => error_node(
            "ut1_outside_coverage",
            serde_json::json!({
                "reason": crate::engine_error::degrade_reason_name(*reason),
            }),
        ),
    }
}

pub(crate) fn tca_error_value(error: &core_tca::TcaError) -> serde_json::Value {
    use core_tca::TcaError as E;
    match error {
        E::InvalidInput { field, reason } => error_node(
            "invalid_input",
            serde_json::json!({
                "field": field,
                "reason": reason,
            }),
        ),
        E::Init { object, source } => error_node(
            "init",
            serde_json::json!({
                "object": match object {
                    core_tca::TcaObject::Primary => "primary",
                    core_tca::TcaObject::Secondary => "secondary",
                },
                "cause": crate::tle::sgp4_error_value(source),
            }),
        ),
        E::Propagate { object, source } => error_node(
            "propagate",
            serde_json::json!({
                "object": match object {
                    core_tca::TcaObject::Primary => "primary",
                    core_tca::TcaObject::Secondary => "secondary",
                },
                "cause": crate::tle::sgp4_error_value(source),
            }),
        ),
        E::CovariancePropagation { object, reason } => error_node(
            "covariance_propagation",
            serde_json::json!({
                "object": match object {
                    core_tca::TcaObject::Primary => "primary",
                    core_tca::TcaObject::Secondary => "secondary",
                },
                "reason": reason,
            }),
        ),
        E::EventFinder(finder) => error_node(
            "event_finder",
            serde_json::json!({
                "cause": event_finder_error_value(finder),
            }),
        ),
        E::Conjunction(conj) => error_node(
            "conjunction",
            serde_json::json!({
                "cause": conjunction_error_value(conj),
            }),
        ),
    }
}

fn map_conjunction_error(
    fn_name: &str,
    err: sidereon_core::astro::conjunction::ConjunctionError,
) -> SidereonStatus {
    record_engine_error(
        SidereonEngineErrorFamily::Conjunction,
        fn_name,
        conjunction_error_value(&err),
    );
    extra_invalid_arg(fn_name, err)
}

// --- Conjunction / collision probability (sidereon_core::astro::conjunction) --

/// Collision-probability computation method.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonPcMethod {
    /// Foster equal-area (2D) Pc.
    FosterEqualArea = 0,
    /// Foster numerical (2D) Pc.
    FosterNumerical = 1,
    /// Alfano 2005 Pc.
    Alfano2005 = 2,
}

/// One object's state for a conjunction, mirroring
/// sidereon_core::astro::conjunction::ConjunctionState.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonConjunctionState {
    /// ECI position, km.
    pub position_km: [f64; 3],
    /// ECI velocity, km/s.
    pub velocity_km_s: [f64; 3],
    /// 3x3 position covariance, km^2, row-major.
    pub covariance_km2: [[f64; 3]; 3],
}

/// Encounter (B-plane) frame, mirroring
/// sidereon_core::astro::conjunction::EncounterFrame.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonEncounterFrame {
    /// Frame x-axis unit vector.
    pub x_hat: [f64; 3],
    /// Frame y-axis unit vector.
    pub y_hat: [f64; 3],
    /// Frame z-axis unit vector.
    pub z_hat: [f64; 3],
    /// Relative position, km.
    pub relative_position_km: [f64; 3],
    /// Relative velocity, km/s.
    pub relative_velocity_km_s: [f64; 3],
    /// Miss distance, km.
    pub miss_km: f64,
    /// Relative speed, km/s.
    pub relative_speed_km_s: f64,
}

/// Collision probability result, mirroring
/// sidereon_core::astro::conjunction::CollisionPc.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonCollisionPc {
    /// Probability of collision.
    pub pc: f64,
    /// Miss distance, km.
    pub miss_km: f64,
    /// Relative speed, km/s.
    pub relative_speed_km_s: f64,
    /// Encounter-plane sigma along x, km.
    pub sigma_x_km: f64,
    /// Encounter-plane sigma along z, km.
    pub sigma_z_km: f64,
}

/// Build the encounter (B-plane) frame from two objects' position/velocity.
/// Delegates to sidereon_core::astro::conjunction::encounter_frame.
///
/// Safety: each pointer must point to 3 doubles; out to a SidereonEncounterFrame.
#[no_mangle]
pub unsafe extern "C" fn sidereon_encounter_frame(
    r1_km: *const f64,
    v1_km_s: *const f64,
    r2_km: *const f64,
    v2_km_s: *const f64,
    out: *mut SidereonEncounterFrame,
) -> SidereonStatus {
    engine_error_operation_boundary("sidereon_encounter_frame", SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, "sidereon_encounter_frame", "out"));
        *out = SidereonEncounterFrame {
            x_hat: [0.0; 3],
            y_hat: [0.0; 3],
            z_hat: [0.0; 3],
            relative_position_km: [0.0; 3],
            relative_velocity_km_s: [0.0; 3],
            miss_km: 0.0,
            relative_speed_km_s: 0.0,
        };
        let r1 = c_try!(read_vec3("sidereon_encounter_frame", "r1_km", r1_km));
        let v1 = c_try!(read_vec3("sidereon_encounter_frame", "v1_km_s", v1_km_s));
        let r2 = c_try!(read_vec3("sidereon_encounter_frame", "r2_km", r2_km));
        let v2 = c_try!(read_vec3("sidereon_encounter_frame", "v2_km_s", v2_km_s));
        match sidereon_core::astro::conjunction::encounter_frame(r1, v1, r2, v2) {
            Ok(f) => {
                *out = SidereonEncounterFrame {
                    x_hat: f.x_hat,
                    y_hat: f.y_hat,
                    z_hat: f.z_hat,
                    relative_position_km: f.relative_position_km,
                    relative_velocity_km_s: f.relative_velocity_km_s,
                    miss_km: f.miss_km,
                    relative_speed_km_s: f.relative_speed_km_s,
                };
                SidereonStatus::Ok
            }
            Err(err) => map_conjunction_error("sidereon_encounter_frame", err),
        }
    })
}

/// Two-object collision probability for a hard-body radius (km) and method.
/// Delegates to sidereon_core::astro::conjunction::collision_probability.
///
/// Safety: object1 and object2 point to SidereonConjunctionState; out to a
/// SidereonCollisionPc.
#[no_mangle]
pub unsafe extern "C" fn sidereon_collision_probability(
    object1: *const SidereonConjunctionState,
    object2: *const SidereonConjunctionState,
    hard_body_radius_km: f64,
    method: u32,
    out: *mut SidereonCollisionPc,
) -> SidereonStatus {
    engine_error_operation_boundary(
        "sidereon_collision_probability",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(out, "sidereon_collision_probability", "out"));
            *out = SidereonCollisionPc {
                pc: 0.0,
                miss_km: 0.0,
                relative_speed_km_s: 0.0,
                sigma_x_km: 0.0,
                sigma_z_km: 0.0,
            };
            let o1 = c_try!(require_ref(
                object1,
                "sidereon_collision_probability",
                "object1"
            ));
            let o2 = c_try!(require_ref(
                object2,
                "sidereon_collision_probability",
                "object2"
            ));
            let method = match method {
                v if v == SidereonPcMethod::FosterEqualArea as u32 => {
                    sidereon_core::astro::conjunction::PcMethod::FosterEqualArea
                }
                v if v == SidereonPcMethod::FosterNumerical as u32 => {
                    sidereon_core::astro::conjunction::PcMethod::FosterNumerical
                }
                v if v == SidereonPcMethod::Alfano2005 as u32 => {
                    sidereon_core::astro::conjunction::PcMethod::Alfano2005
                }
                _ => {
                    set_last_error("sidereon_collision_probability: invalid method".to_string());
                    return SidereonStatus::InvalidArgument;
                }
            };
            let s1 = sidereon_core::astro::conjunction::ConjunctionState {
                position_km: o1.position_km,
                velocity_km_s: o1.velocity_km_s,
                covariance_km2: o1.covariance_km2,
            };
            let s2 = sidereon_core::astro::conjunction::ConjunctionState {
                position_km: o2.position_km,
                velocity_km_s: o2.velocity_km_s,
                covariance_km2: o2.covariance_km2,
            };
            match sidereon_core::astro::conjunction::collision_probability(
                &s1,
                &s2,
                hard_body_radius_km,
                method,
            ) {
                Ok(pc) => {
                    *out = SidereonCollisionPc {
                        pc: pc.pc,
                        miss_km: pc.miss_km,
                        relative_speed_km_s: pc.relative_speed_km_s,
                        sigma_x_km: pc.sigma_x_km,
                        sigma_z_km: pc.sigma_z_km,
                    };
                    SidereonStatus::Ok
                }
                Err(err) => map_conjunction_error("sidereon_collision_probability", err),
            }
        },
    )
}

// --- Encounter-plane covariance projection (sidereon_core::astro::conjunction)

/// Project a 3x3 ECI position covariance (km^2, row-major in cov_km2) into the 2D
/// encounter plane, writing the 2x2 result row-major into out (4 doubles).
/// Delegates to
/// sidereon_core::astro::conjunction::encounter_plane_covariance.
///
/// Safety: frame points to a SidereonEncounterFrame; cov_km2 points to 9
/// doubles; out points to 4 doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_encounter_plane_covariance(
    frame: *const SidereonEncounterFrame,
    cov_km2: *const f64,
    out: *mut f64,
) -> SidereonStatus {
    engine_error_operation_boundary(
        "sidereon_encounter_plane_covariance",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out,
                "sidereon_encounter_plane_covariance",
                "out"
            ));
            for idx in 0..4 {
                *out.add(idx) = 0.0;
            }
            let frame = c_try!(require_ref(
                frame,
                "sidereon_encounter_plane_covariance",
                "frame"
            ));
            let cov = c_try!(read_mat3(
                "sidereon_encounter_plane_covariance",
                "cov_km2",
                cov_km2
            ));
            let core_frame = sidereon_core::astro::conjunction::EncounterFrame {
                x_hat: frame.x_hat,
                y_hat: frame.y_hat,
                z_hat: frame.z_hat,
                relative_position_km: frame.relative_position_km,
                relative_velocity_km_s: frame.relative_velocity_km_s,
                miss_km: frame.miss_km,
                relative_speed_km_s: frame.relative_speed_km_s,
            };
            match sidereon_core::astro::conjunction::encounter_plane_covariance(&core_frame, &cov) {
                Ok(m) => {
                    *out.add(0) = m[0][0];
                    *out.add(1) = m[0][1];
                    *out.add(2) = m[1][0];
                    *out.add(3) = m[1][1];
                    SidereonStatus::Ok
                }
                Err(err) => map_conjunction_error("sidereon_encounter_plane_covariance", err),
            }
        },
    )
}

/// TCA coarse-search options, mirroring
/// sidereon_core::astro::tca::TcaFinderOptions.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonTcaFinderOptions {
    /// Coarse sampling step used to bracket local range minima, seconds.
    pub coarse_step_seconds: f64,
    /// Time tolerance to which each local minimum is refined, seconds.
    pub time_tolerance_seconds: f64,
}

/// One local time-of-closest-approach candidate, mirroring
/// sidereon_core::astro::tca::TcaCandidate.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonTcaCandidate {
    /// Refined absolute TCA, Julian date whole part.
    pub tca_time_jd_whole: f64,
    /// Refined absolute TCA, Julian date fractional part.
    pub tca_time_jd_fraction: f64,
    /// Refined seconds since the search window start.
    pub tca_seconds_since_window_start: f64,
    /// Miss distance, km.
    pub miss_distance_km: f64,
    /// Primary minus secondary TEME position, km.
    pub relative_position_km: [f64; 3],
    /// Primary minus secondary TEME velocity, km/s.
    pub relative_velocity_km_s: [f64; 3],
}

/// Collision-probability options for a TCA candidate, mirroring
/// sidereon_core::astro::tca::TcaPcOptions. When `use_default_covariance` is
/// true the fallback per-object position covariances are used and the matrix
/// fields are ignored. Caller-supplied `primary_covariance_km2` and
/// `secondary_covariance_km2` are read in GCRS (km^2), matching the frame into
/// which `sidereon_tca_collision_probability` rotates the TEME relative state;
/// rotate TEME position covariances at the TCA epoch with
/// `sidereon_tca_teme_to_gcrs_position_covariance` first.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonTcaPcOptions {
    /// Hard-body radius, km.
    pub hard_body_radius_km: f64,
    /// One of SidereonPcMethod as uint32_t.
    pub method: u32,
    /// Use the fallback TCA position covariances.
    pub use_default_covariance: bool,
    /// Primary GCRS position covariance, km^2 (row-major; not TEME).
    pub primary_covariance_km2: [[f64; 3]; 3],
    /// Secondary GCRS position covariance, km^2 (row-major; not TEME).
    pub secondary_covariance_km2: [[f64; 3]; 3],
}

/// ABI version for `SidereonTcaPcOptionsV2`.
pub const SIDEREON_TCA_PC_OPTIONS_V2_ABI: u32 = 1;

/// Collision-probability options for a TCA candidate with independent per-side
/// default-covariance flags, mirroring `sidereon_core::astro::tca::TcaPcOptions`.
/// Initialize with `sidereon_tca_pc_options_v2_init`.
///
/// When `use_default_primary_covariance` is true, `primary_covariance_km2` is
/// not read and the engine's `DEFAULT_TCA_POSITION_COVARIANCE_KM2` (`I_3` km^2)
/// is used for the primary object. Likewise for `use_default_secondary_covariance`.
/// Caller-supplied covariances must be expressed in **GCRS** (km^2).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonTcaPcOptionsV2 {
    /// ABI version; must be `SIDEREON_TCA_PC_OPTIONS_V2_ABI` (1).
    pub abi_version: u32,
    /// Hard-body radius, km.
    pub hard_body_radius_km: f64,
    /// One of `SidereonPcMethod` as `uint32_t`.
    pub method: u32,
    /// Use the engine default covariance (`I_3` km^2) for the primary object.
    pub use_default_primary_covariance: bool,
    /// Primary 3x3 position covariance in **GCRS**, km^2, row-major (read only
    /// when `use_default_primary_covariance` is false).
    pub primary_covariance_km2: [[f64; 3]; 3],
    /// Use the engine default covariance (`I_3` km^2) for the secondary object.
    pub use_default_secondary_covariance: bool,
    /// Secondary 3x3 position covariance in **GCRS**, km^2, row-major (read only
    /// when `use_default_secondary_covariance` is false).
    pub secondary_covariance_km2: [[f64; 3]; 3],
}

/// A TCA candidate paired with its collision probability, mirroring
/// sidereon_core::astro::tca::TcaConjunction.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonTcaConjunction {
    /// Refined TCA candidate.
    pub candidate: SidereonTcaCandidate,
    /// Collision probability at the TCA.
    pub collision_probability: SidereonCollisionPc,
}

/// One threshold-screening hit, mirroring
/// sidereon_core::astro::tca::TcaScreeningHit.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonTcaScreeningHit {
    /// Index of the secondary in the caller-supplied catalog.
    pub secondary_index: usize,
    /// Refined TCA candidate at or below the threshold.
    pub candidate: SidereonTcaCandidate,
}

/// One threshold-screening hit with Pc, mirroring
/// sidereon_core::astro::tca::TcaScreeningConjunctionHit.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonTcaScreeningConjunctionHit {
    /// Index of the secondary in the caller-supplied catalog.
    pub secondary_index: usize,
    /// TCA and Pc for this threshold breach.
    pub conjunction: SidereonTcaConjunction,
}

/// Propagated-covariance Pc options for a TCA candidate, mirroring
/// sidereon_core::astro::tca::TcaPropagatedCovariancePcOptions. The 6x6 initial
/// state covariances are row-major and validated by the engine.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonTcaPropagatedCovariancePcOptions {
    /// Hard-body radius, km.
    pub hard_body_radius_km: f64,
    /// One of SidereonPcMethod as uint32_t.
    pub method: u32,
    /// Primary initial 6x6 state covariance at its TLE epoch (row-major).
    pub primary_covariance0: [[f64; 6]; 6],
    /// Secondary initial 6x6 state covariance at its TLE epoch (row-major).
    pub secondary_covariance0: [[f64; 6]; 6],
    /// One of SidereonPropagationForceModel as uint32_t (covariance transport).
    pub force_model: u32,
    /// One of SidereonPropagationIntegrator as uint32_t (covariance transport).
    pub integrator: u32,
    /// Absolute tolerance.
    pub abs_tol: f64,
    /// Relative tolerance.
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
    /// Whether mu_km3_s2 overrides the engine default Earth value.
    pub mu_km3_s2_enabled: bool,
    /// Gravitational parameter in km^3/s^2 when enabled. `EarthPhaseA` and `EarthPhaseB`
    /// have their own gravitational parameter; a value given here is refused with
    /// them. In a `Composite` it applies to two-body and zonal gravity; the other
    /// components keep their own values.
    pub mu_km3_s2: f64,
}

/// ABI version for `SidereonTcaPropagatedCovariancePcOptionsV2`.
pub const SIDEREON_TCA_PROPAGATED_COVARIANCE_PC_OPTIONS_V2_ABI: u32 = 1;

/// Propagated-covariance Pc options with additive RTN acceleration process
/// noise, mirroring every field of
/// `sidereon_core::astro::tca::TcaPropagatedCovariancePcOptions`. Initialize
/// with `sidereon_tca_propagated_covariance_pc_options_v2_init`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonTcaPropagatedCovariancePcOptionsV2 {
    /// ABI version; must be `SIDEREON_TCA_PROPAGATED_COVARIANCE_PC_OPTIONS_V2_ABI` (1).
    pub abi_version: u32,
    /// Base propagated-covariance options (hard-body radius, Pc method, initial
    /// 6x6 covariances, force model, integrator, and tolerances).
    pub base: SidereonTcaPropagatedCovariancePcOptions,
    /// Additive RTN acceleration process noise applied during covariance transport.
    pub process_noise: SidereonProcessNoise,
}

/// Additional built-in force options for TCA covariance transport.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonTcaForceOptions {
    /// Force components for the selected model.
    pub force_components: SidereonForceModelComponents,
    /// Gravity tide system as SidereonGravityTideSystem.
    pub gravity_tide_system: u32,
    /// Optional solar radiation pressure lighting override.
    pub solar_shadow: *const SidereonRadiationShadowOptions,
    /// Optional Earth albedo and infrared radiation pressure.
    pub earth_radiation_pressure: *const SidereonEarthRadiationPressureOptions,
}

/// One borrowed TLE pair for a TCA secondary catalog.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonTcaTlePair {
    /// Null-terminated TLE line 1.
    pub line1: *const c_char,
    /// Null-terminated TLE line 2.
    pub line2: *const c_char,
}

/// Fill *out_options with the engine default TCA finder options.
///
/// Safety: out_options must point to writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tca_finder_options_init(
    out_options: *mut SidereonTcaFinderOptions,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_tca_finder_options_init",
        SidereonStatus::Panic,
        || {
            let out_options = c_try!(require_out(
                out_options,
                "sidereon_tca_finder_options_init",
                "out_options"
            ));
            let d = core_tca::TcaFinderOptions::default();
            *out_options = SidereonTcaFinderOptions {
                coarse_step_seconds: d.coarse_step_seconds,
                time_tolerance_seconds: d.time_tolerance_seconds,
            };
            SidereonStatus::Ok
        },
    )
}

pub(crate) fn default_pc_method() -> u32 {
    pc_method_to_c(PcMethod::default()) as u32
}

pub(crate) fn pc_method_to_c(method: PcMethod) -> SidereonPcMethod {
    match method {
        PcMethod::FosterEqualArea => SidereonPcMethod::FosterEqualArea,
        PcMethod::FosterNumerical => SidereonPcMethod::FosterNumerical,
        PcMethod::Alfano2005 => SidereonPcMethod::Alfano2005,
    }
}

pub(crate) fn default_tca_propagated_covariance_pc_options(
) -> SidereonTcaPropagatedCovariancePcOptions {
    let int_defaults = IntegratorOptions::default();
    SidereonTcaPropagatedCovariancePcOptions {
        hard_body_radius_km: 0.0,
        method: default_pc_method(),
        primary_covariance0: [[0.0; 6]; 6],
        secondary_covariance0: [[0.0; 6]; 6],
        force_model: crate::decay::default_low_orbit_force_model(),
        integrator: SidereonPropagationIntegrator::Automatic as u32,
        abs_tol: int_defaults.abs_tol,
        rel_tol: int_defaults.rel_tol,
        initial_step_s: int_defaults.initial_step,
        min_step_s: int_defaults.min_step,
        max_step_s: int_defaults.max_step,
        max_steps: int_defaults.max_steps,
        mu_km3_s2_enabled: false,
        mu_km3_s2: MU_EARTH,
    }
}

/// Fill `*out_options` with the engine defaults for `SidereonTcaPcOptionsV2`
/// (`Alfano2005`, both default covariance flags enabled).
///
/// Safety: `out_options` must point to writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tca_pc_options_v2_init(
    out_options: *mut SidereonTcaPcOptionsV2,
) -> SidereonStatus {
    const OP: &str = "sidereon_tca_pc_options_v2_init";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out_options = c_try!(require_out(out_options, OP, "out_options"));
        *out_options = SidereonTcaPcOptionsV2 {
            abi_version: SIDEREON_TCA_PC_OPTIONS_V2_ABI,
            hard_body_radius_km: 0.0,
            method: default_pc_method(),
            use_default_primary_covariance: true,
            primary_covariance_km2: core_tca::DEFAULT_TCA_POSITION_COVARIANCE_KM2,
            use_default_secondary_covariance: true,
            secondary_covariance_km2: core_tca::DEFAULT_TCA_POSITION_COVARIANCE_KM2,
        };
        SidereonStatus::Ok
    })
}

/// Fill `*out_options` with the engine defaults for
/// `SidereonTcaPropagatedCovariancePcOptionsV2` (`TwoBodyJ2`, `Automatic`
/// Dormand-Prince integrator, default tolerances, `ProcessNoise::None`).
///
/// Safety: `out_options` must point to writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tca_propagated_covariance_pc_options_v2_init(
    out_options: *mut SidereonTcaPropagatedCovariancePcOptionsV2,
) -> SidereonStatus {
    const OP: &str = "sidereon_tca_propagated_covariance_pc_options_v2_init";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out_options = c_try!(require_out(out_options, OP, "out_options"));
        *out_options = SidereonTcaPropagatedCovariancePcOptionsV2 {
            abi_version: SIDEREON_TCA_PROPAGATED_COVARIANCE_PC_OPTIONS_V2_ABI,
            base: default_tca_propagated_covariance_pc_options(),
            process_noise: SidereonProcessNoise {
                kind: SidereonProcessNoiseKind::None as u32,
                q_radial_km2_s3: 0.0,
                q_transverse_km2_s3: 0.0,
                q_normal_km2_s3: 0.0,
            },
        };
        SidereonStatus::Ok
    })
}

/// Find local TCA candidates between two satellites given by TLE strings, over a
/// search window expressed as split Julian dates. Variable-length output
/// contract. Delegates to
/// sidereon_core::astro::tca::find_tca_candidates_from_tles.
///
/// Safety: the four line pointers are null-terminated TLE lines; options points
/// to a SidereonTcaFinderOptions; out points to len SidereonTcaCandidate or NULL
/// when len is 0; out_written and out_required point to size_t.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_find_tca_candidates_from_tles(
    primary_line1: *const c_char,
    primary_line2: *const c_char,
    secondary_line1: *const c_char,
    secondary_line2: *const c_char,
    window_start_jd_whole: f64,
    window_start_jd_fraction: f64,
    window_end_jd_whole: f64,
    window_end_jd_fraction: f64,
    options: *const SidereonTcaFinderOptions,
    out: *mut SidereonTcaCandidate,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!(
        [out_written, out_required; out => len],
        [options],
        [
            crate::text_ranges(crate::MAX_TLE_LINE_BYTES, [primary_line1, primary_line2, secondary_line1, secondary_line2])
        ]
    );
    engine_error_operation_boundary(
        "sidereon_find_tca_candidates_from_tles",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_find_tca_candidates_from_tles",
                out_written,
                out_required
            ));
            let p1 = c_try!(tle_line_from_c(
                "sidereon_find_tca_candidates_from_tles",
                "primary_line1",
                primary_line1
            ));
            let p2 = c_try!(tle_line_from_c(
                "sidereon_find_tca_candidates_from_tles",
                "primary_line2",
                primary_line2
            ));
            let s1 = c_try!(tle_line_from_c(
                "sidereon_find_tca_candidates_from_tles",
                "secondary_line1",
                secondary_line1
            ));
            let s2 = c_try!(tle_line_from_c(
                "sidereon_find_tca_candidates_from_tles",
                "secondary_line2",
                secondary_line2
            ));
            let options = c_try!(require_ref(
                options,
                "sidereon_find_tca_candidates_from_tles",
                "options"
            ));
            let candidates = match core_tca::find_tca_candidates_from_tles(
                &p1,
                &p2,
                &s1,
                &s2,
                TcaJulianDate(window_start_jd_whole, window_start_jd_fraction),
                TcaJulianDate(window_end_jd_whole, window_end_jd_fraction),
                tca_finder_options_from_c(options),
            ) {
                Ok(c) => c,
                Err(err) => return map_tca_error("sidereon_find_tca_candidates_from_tles", err),
            };
            let mapped: Vec<SidereonTcaCandidate> = candidates
                .iter()
                .map(SidereonTcaCandidate::from_core)
                .collect();
            c_try!(copy_prefix_to_c(
                "sidereon_find_tca_candidates_from_tles",
                "out",
                &mapped,
                out,
                len,
                out_written,
                out_required,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Rotate a 3x3 Cartesian TEME position covariance matrix (km^2, row-major)
/// into GCRS at `(jd_whole, jd_fraction)` (`P_gcrs = R * P_teme * R^T`),
/// writing the 9 row-major doubles into `out_covariance_gcrs_km2`. Uses the
/// same TEME->GCRS rotation matrix `R` that `sidereon_tca_collision_probability`
/// applies to the candidate relative state. Delegates to
/// `sidereon_core::astro::tca::teme_to_gcrs_position_covariance`.
///
/// Safety: `covariance_teme_km2` points to 9 readable doubles;
/// `out_covariance_gcrs_km2` points to 9 writable doubles (may alias the input).
#[no_mangle]
pub unsafe extern "C" fn sidereon_tca_teme_to_gcrs_position_covariance(
    covariance_teme_km2: *const f64,
    jd_whole: f64,
    jd_fraction: f64,
    out_covariance_gcrs_km2: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_tca_teme_to_gcrs_position_covariance";
    clear_outputs!([out_covariance_gcrs_km2 => 9], [covariance_teme_km2 => 9]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out_f64_array::<9>(
            out_covariance_gcrs_km2,
            OP,
            "out_covariance_gcrs_km2"
        ));
        let cov = c_try!(read_mat3(OP, "covariance_teme_km2", covariance_teme_km2));
        out.write([0.0; 9]);
        match core_tca::teme_to_gcrs_position_covariance(cov, TcaJulianDate(jd_whole, jd_fraction))
        {
            Ok(rotated) => {
                out.write([
                    rotated[0][0],
                    rotated[0][1],
                    rotated[0][2],
                    rotated[1][0],
                    rotated[1][1],
                    rotated[1][2],
                    rotated[2][0],
                    rotated[2][1],
                    rotated[2][2],
                ]);
                SidereonStatus::Ok
            }
            Err(err) => map_tca_error(OP, err),
        }
    })
}

/// Compute Pc in GCRS for an already-refined TEME TCA candidate.
/// `options.primary_covariance_km2` and `options.secondary_covariance_km2` are
/// read in GCRS (km^2), not TEME; rotate TEME covariances at `candidate`'s TCA
/// epoch with `sidereon_tca_teme_to_gcrs_position_covariance` (or
/// `sidereon_frame_teme_to_gcrs_matrix`) before calling. Delegates to
/// sidereon_core::astro::tca::tca_collision_probability.
///
/// Safety: candidate points to a SidereonTcaCandidate; options to a
/// SidereonTcaPcOptions; out to a SidereonTcaConjunction.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tca_collision_probability(
    candidate: *const SidereonTcaCandidate,
    options: *const SidereonTcaPcOptions,
    out: *mut SidereonTcaConjunction,
) -> SidereonStatus {
    engine_error_operation_boundary(
        "sidereon_tca_collision_probability",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out,
                "sidereon_tca_collision_probability",
                "out"
            ));
            *out = SidereonTcaConjunction {
                candidate: SidereonTcaCandidate::ZERO,
                collision_probability: SidereonCollisionPc {
                    pc: 0.0,
                    miss_km: 0.0,
                    relative_speed_km_s: 0.0,
                    sigma_x_km: 0.0,
                    sigma_z_km: 0.0,
                },
            };
            let candidate = c_try!(require_ref(
                candidate,
                "sidereon_tca_collision_probability",
                "candidate"
            ))
            .to_core();
            let options = c_try!(require_ref(
                options,
                "sidereon_tca_collision_probability",
                "options"
            ));
            let pc_options = c_try!(tca_pc_options_from_c(
                "sidereon_tca_collision_probability",
                options
            ));
            match core_tca::tca_collision_probability(candidate, pc_options) {
                Ok(c) => {
                    *out = SidereonTcaConjunction::from_core(&c);
                    SidereonStatus::Ok
                }
                Err(err) => map_tca_error("sidereon_tca_collision_probability", err),
            }
        },
    )
}

/// Evaluate collision probability in GCRS for a TCA candidate using
/// `SidereonTcaPcOptionsV2` (independent per-side default-covariance flags).
/// Delegates to `sidereon_core::astro::tca::tca_collision_probability`.
///
/// Safety: `candidate` points to a `SidereonTcaCandidate`; `options` points to
/// a `SidereonTcaPcOptionsV2`; `out` points to writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tca_collision_probability_v2(
    candidate: *const SidereonTcaCandidate,
    options: *const SidereonTcaPcOptionsV2,
    out: *mut SidereonTcaConjunction,
) -> SidereonStatus {
    const OP: &str = "sidereon_tca_collision_probability_v2";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        *out = SidereonTcaConjunction {
            candidate: SidereonTcaCandidate::ZERO,
            collision_probability: SidereonCollisionPc {
                pc: 0.0,
                miss_km: 0.0,
                relative_speed_km_s: 0.0,
                sigma_x_km: 0.0,
                sigma_z_km: 0.0,
            },
        };
        let candidate = c_try!(require_ref(candidate, OP, "candidate")).to_core();
        let options = c_try!(require_ref(options, OP, "options"));
        let pc_options = c_try!(tca_pc_options_v2_from_c(OP, options));
        match core_tca::tca_collision_probability(candidate, pc_options) {
            Ok(c) => {
                *out = SidereonTcaConjunction::from_core(&c);
                SidereonStatus::Ok
            }
            Err(err) => map_tca_error(OP, err),
        }
    })
}

/// Find TCA candidates between two TLE strings and compute Pc in GCRS at each
/// TCA (`pc_options` covariances are read in GCRS, km^2, not TEME).
/// Variable-length output contract. Delegates to
/// sidereon_core::astro::tca::find_tca_conjunctions_from_tles.
///
/// Safety: the four line pointers are null-terminated TLE lines; tca_options
/// points to a SidereonTcaFinderOptions; pc_options to a SidereonTcaPcOptions;
/// out points to len SidereonTcaConjunction or NULL when len is 0; out_written
/// and out_required point to size_t.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_find_tca_conjunctions_from_tles(
    primary_line1: *const c_char,
    primary_line2: *const c_char,
    secondary_line1: *const c_char,
    secondary_line2: *const c_char,
    window_start_jd_whole: f64,
    window_start_jd_fraction: f64,
    window_end_jd_whole: f64,
    window_end_jd_fraction: f64,
    tca_options: *const SidereonTcaFinderOptions,
    pc_options: *const SidereonTcaPcOptions,
    out: *mut SidereonTcaConjunction,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!(
        [out_written, out_required; out => len],
        [tca_options, pc_options],
        [
            crate::text_ranges(crate::MAX_TLE_LINE_BYTES, [primary_line1, primary_line2, secondary_line1, secondary_line2])
        ]
    );
    engine_error_operation_boundary(
        "sidereon_find_tca_conjunctions_from_tles",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_find_tca_conjunctions_from_tles",
                out_written,
                out_required
            ));
            let p1 = c_try!(tle_line_from_c(
                "sidereon_find_tca_conjunctions_from_tles",
                "primary_line1",
                primary_line1
            ));
            let p2 = c_try!(tle_line_from_c(
                "sidereon_find_tca_conjunctions_from_tles",
                "primary_line2",
                primary_line2
            ));
            let s1 = c_try!(tle_line_from_c(
                "sidereon_find_tca_conjunctions_from_tles",
                "secondary_line1",
                secondary_line1
            ));
            let s2 = c_try!(tle_line_from_c(
                "sidereon_find_tca_conjunctions_from_tles",
                "secondary_line2",
                secondary_line2
            ));
            let tca_options = c_try!(require_ref(
                tca_options,
                "sidereon_find_tca_conjunctions_from_tles",
                "tca_options"
            ));
            let pc_options = c_try!(require_ref(
                pc_options,
                "sidereon_find_tca_conjunctions_from_tles",
                "pc_options"
            ));
            let pc = c_try!(tca_pc_options_from_c(
                "sidereon_find_tca_conjunctions_from_tles",
                pc_options
            ));
            let conjunctions = match core_tca::find_tca_conjunctions_from_tles(
                core_tca::TcaTle::new(&p1, &p2),
                core_tca::TcaTle::new(&s1, &s2),
                TcaJulianDate(window_start_jd_whole, window_start_jd_fraction),
                TcaJulianDate(window_end_jd_whole, window_end_jd_fraction),
                tca_finder_options_from_c(tca_options),
                pc,
            ) {
                Ok(c) => c,
                Err(err) => return map_tca_error("sidereon_find_tca_conjunctions_from_tles", err),
            };
            let mapped: Vec<SidereonTcaConjunction> = conjunctions
                .iter()
                .map(SidereonTcaConjunction::from_core)
                .collect();
            c_try!(copy_prefix_to_c(
                "sidereon_find_tca_conjunctions_from_tles",
                "out",
                &mapped,
                out,
                len,
                out_written,
                out_required,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Find TCA candidates between two TLE strings and compute Pc in GCRS using
/// `SidereonTcaPcOptionsV2` (independent per-side default-covariance flags).
/// Variable-length output contract. Delegates to
/// `sidereon_core::astro::tca::find_tca_conjunctions_from_tles`.
///
/// Safety: the four line pointers are null-terminated TLE lines; `tca_options`
/// points to a `SidereonTcaFinderOptions`; `pc_options` points to a
/// `SidereonTcaPcOptionsV2`; `out` points to `len` entries or NULL when 0;
/// `out_written` and `out_required` point to `size_t`.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_find_tca_conjunctions_from_tles_v2(
    primary_line1: *const c_char,
    primary_line2: *const c_char,
    secondary_line1: *const c_char,
    secondary_line2: *const c_char,
    window_start_jd_whole: f64,
    window_start_jd_fraction: f64,
    window_end_jd_whole: f64,
    window_end_jd_fraction: f64,
    tca_options: *const SidereonTcaFinderOptions,
    pc_options: *const SidereonTcaPcOptionsV2,
    out: *mut SidereonTcaConjunction,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_find_tca_conjunctions_from_tles_v2";
    clear_outputs!(
        [out_written, out_required; out => len],
        [tca_options, pc_options],
        [
            crate::text_ranges(crate::MAX_TLE_LINE_BYTES, [primary_line1, primary_line2, secondary_line1, secondary_line2])
        ]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let p1 = c_try!(tle_line_from_c(OP, "primary_line1", primary_line1));
        let p2 = c_try!(tle_line_from_c(OP, "primary_line2", primary_line2));
        let s1 = c_try!(tle_line_from_c(OP, "secondary_line1", secondary_line1));
        let s2 = c_try!(tle_line_from_c(OP, "secondary_line2", secondary_line2));
        let tca_options = c_try!(require_ref(tca_options, OP, "tca_options"));
        let pc_options = c_try!(require_ref(pc_options, OP, "pc_options"));
        let pc = c_try!(tca_pc_options_v2_from_c(OP, pc_options));
        let conjunctions = match core_tca::find_tca_conjunctions_from_tles(
            core_tca::TcaTle::new(&p1, &p2),
            core_tca::TcaTle::new(&s1, &s2),
            TcaJulianDate(window_start_jd_whole, window_start_jd_fraction),
            TcaJulianDate(window_end_jd_whole, window_end_jd_fraction),
            tca_finder_options_from_c(tca_options),
            pc,
        ) {
            Ok(c) => c,
            Err(err) => return map_tca_error(OP, err),
        };
        let mapped: Vec<SidereonTcaConjunction> = conjunctions
            .iter()
            .map(SidereonTcaConjunction::from_core)
            .collect();
        c_try!(copy_prefix_to_c(
            OP,
            "out",
            &mapped,
            out,
            len,
            out_written,
            out_required,
        ));
        SidereonStatus::Ok
    })
}

/// Find TCA candidates between two TLE strings and compute Pc after propagating
/// each object's initial state covariance to the candidate TCA. Variable-length
/// output contract. Delegates to
/// sidereon_core::astro::tca::find_tca_conjunctions_with_propagated_covariance_from_tles.
///
/// Safety: the four line pointers are null-terminated TLE lines; tca_options
/// points to a SidereonTcaFinderOptions; pc_options to a
/// SidereonTcaPropagatedCovariancePcOptions; out points to len
/// SidereonTcaConjunction or NULL when len is 0; out_written and out_required
/// point to size_t.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_find_tca_conjunctions_with_propagated_covariance_from_tles(
    primary_line1: *const c_char,
    primary_line2: *const c_char,
    secondary_line1: *const c_char,
    secondary_line2: *const c_char,
    window_start_jd_whole: f64,
    window_start_jd_fraction: f64,
    window_end_jd_whole: f64,
    window_end_jd_fraction: f64,
    tca_options: *const SidereonTcaFinderOptions,
    pc_options: *const SidereonTcaPropagatedCovariancePcOptions,
    out: *mut SidereonTcaConjunction,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!(
        [out_written, out_required; out => len],
        [tca_options, pc_options],
        [
            crate::text_ranges(crate::MAX_TLE_LINE_BYTES, [primary_line1, primary_line2, secondary_line1, secondary_line2])
        ]
    );
    sidereon_find_tca_conjunctions_with_propagated_covariance_from_tles_impl(
        "sidereon_find_tca_conjunctions_with_propagated_covariance_from_tles",
        primary_line1,
        primary_line2,
        secondary_line1,
        secondary_line2,
        window_start_jd_whole,
        window_start_jd_fraction,
        window_end_jd_whole,
        window_end_jd_fraction,
        tca_options,
        pc_options,
        ptr::null(),
        None,
        out,
        len,
        out_written,
        out_required,
    )
}

/// Find TCA conjunctions with a configurable built-in force set for covariance transport.
///
/// Safety: TLE lines are NUL-terminated; control records are readable. force_options
/// is NULL or points to readable controls. Outputs are writable and disjoint.
#[no_mangle]
pub unsafe extern "C" fn sidereon_find_tca_conjunctions_with_propagated_covariance_from_tles_with_force_options(
    primary_line1: *const c_char,
    primary_line2: *const c_char,
    secondary_line1: *const c_char,
    secondary_line2: *const c_char,
    window_start_jd_whole: f64,
    window_start_jd_fraction: f64,
    window_end_jd_whole: f64,
    window_end_jd_fraction: f64,
    tca_options: *const SidereonTcaFinderOptions,
    pc_options: *const SidereonTcaPropagatedCovariancePcOptions,
    force_options: *const SidereonTcaForceOptions,
    out: *mut SidereonTcaConjunction,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!(
        [out_written, out_required; out => len],
        [tca_options, pc_options, force_options],
        [
            crate::text_ranges(crate::MAX_TLE_LINE_BYTES, [primary_line1, primary_line2, secondary_line1, secondary_line2])
        ]
    );
    sidereon_find_tca_conjunctions_with_propagated_covariance_from_tles_impl(
        "sidereon_find_tca_conjunctions_with_propagated_covariance_from_tles_with_force_options",
        primary_line1,
        primary_line2,
        secondary_line1,
        secondary_line2,
        window_start_jd_whole,
        window_start_jd_fraction,
        window_end_jd_whole,
        window_end_jd_fraction,
        tca_options,
        pc_options,
        force_options,
        None,
        out,
        len,
        out_written,
        out_required,
    )
}

/// Find TCA conjunctions between two TLE strings and compute Pc after
/// propagating each object's initial 6x6 state covariance to the candidate TCA
/// using `SidereonTcaPropagatedCovariancePcOptionsV2` (supporting additive RTN
/// acceleration process noise and optional built-in force options).
///
/// Safety: TLE lines are NUL-terminated; `tca_options` and `pc_options` are
/// readable; `force_options` is NULL or readable; outputs are writable and
/// disjoint.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_find_tca_conjunctions_with_propagated_covariance_from_tles_v2(
    primary_line1: *const c_char,
    primary_line2: *const c_char,
    secondary_line1: *const c_char,
    secondary_line2: *const c_char,
    window_start_jd_whole: f64,
    window_start_jd_fraction: f64,
    window_end_jd_whole: f64,
    window_end_jd_fraction: f64,
    tca_options: *const SidereonTcaFinderOptions,
    pc_options: *const SidereonTcaPropagatedCovariancePcOptionsV2,
    force_options: *const SidereonTcaForceOptions,
    out: *mut SidereonTcaConjunction,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_find_tca_conjunctions_with_propagated_covariance_from_tles_v2";
    clear_outputs!(
        [out_written, out_required; out => len],
        [tca_options, pc_options, force_options],
        [
            crate::text_ranges(crate::MAX_TLE_LINE_BYTES, [primary_line1, primary_line2, secondary_line1, secondary_line2])
        ]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let pc_v2 = c_try!(require_ref(pc_options, OP, "pc_options"));
        if pc_v2.abi_version != SIDEREON_TCA_PROPAGATED_COVARIANCE_PC_OPTIONS_V2_ABI {
            return extra_invalid_arg(
                OP,
                format!(
                    "unsupported SidereonTcaPropagatedCovariancePcOptionsV2 abi_version {}",
                    pc_v2.abi_version
                ),
            );
        }
        let process_noise = c_try!(crate::covariance::process_noise_from_c(
            OP,
            pc_v2.process_noise
        ));
        sidereon_find_tca_conjunctions_with_propagated_covariance_from_tles_impl(
            OP,
            primary_line1,
            primary_line2,
            secondary_line1,
            secondary_line2,
            window_start_jd_whole,
            window_start_jd_fraction,
            window_end_jd_whole,
            window_end_jd_fraction,
            tca_options,
            &pc_v2.base,
            force_options,
            Some(process_noise),
            out,
            len,
            out_written,
            out_required,
        )
    })
}

/// The options of a propagated covariance with their force model and integrator.
pub(crate) unsafe fn propagated_covariance_options_from_c(
    operation: &str,
    pc_options: &SidereonTcaPropagatedCovariancePcOptions,
    force_options: *const SidereonTcaForceOptions,
    process_noise: Option<sidereon_core::astro::propagator::ProcessNoise>,
) -> Result<core_tca::TcaPropagatedCovariancePcOptions, SidereonStatus> {
    let method = pc_method_from_c(operation, pc_options.method)?;
    let force_model = if let Some(options) = force_options.as_ref() {
        let mut config = crate::ephemeris::default_state_propagation_config();
        config.force_model = pc_options.force_model;
        config.force_components = options.force_components;
        config.mu_km3_s2_enabled = pc_options.mu_km3_s2_enabled;
        config.mu_km3_s2 = pc_options.mu_km3_s2;
        let tide = gravity_tide_system_from_c(operation, options.gravity_tide_system)?;
        let mut model = propagation_force_model_kind_from_c(operation, &config, tide)?;
        crate::force_models::configure_radiation(
            operation,
            &mut model,
            options.solar_shadow,
            options.earth_radiation_pressure,
        )?;
        model
    } else {
        force_model_kind_from_c(
            operation,
            pc_options.force_model,
            pc_options.mu_km3_s2_enabled,
            pc_options.mu_km3_s2,
        )?
    };
    let integrator = propagation_integrator_from_c(operation, pc_options.integrator)?;
    let covariance = |name: &str, values: [[f64; 6]; 6]| {
        Covariance6::try_from_matrix(values)
            .map_err(|err| extra_invalid_arg(operation, format!("{name}: {err:?}")))
    };
    let primary_covariance0 = covariance("primary_covariance0", pc_options.primary_covariance0)?;
    let secondary_covariance0 =
        covariance("secondary_covariance0", pc_options.secondary_covariance0)?;
    let mut options = core_tca::TcaPropagatedCovariancePcOptions::new(
        pc_options.hard_body_radius_km,
        method,
        primary_covariance0,
        secondary_covariance0,
    );
    options.force_model = force_model;
    options.integrator = integrator;
    options.integrator_options = IntegratorOptions::default()
        .with_method(propagation_method(pc_options.integrator))
        .with_abs_tol(pc_options.abs_tol)
        .with_rel_tol(pc_options.rel_tol)
        .with_initial_step(pc_options.initial_step_s)
        .with_min_step(pc_options.min_step_s)
        .with_max_step(pc_options.max_step_s)
        .with_max_steps(pc_options.max_steps)
        .with_dense_output(false);
    options.process_noise =
        process_noise.unwrap_or(sidereon_core::astro::propagator::ProcessNoise::None);
    Ok(options)
}

/// The options of the second version, whose version number and process noise are checked.
pub(crate) unsafe fn propagated_covariance_options_v2_from_c(
    operation: &str,
    pc_options: *const SidereonTcaPropagatedCovariancePcOptionsV2,
    force_options: *const SidereonTcaForceOptions,
) -> Result<core_tca::TcaPropagatedCovariancePcOptions, SidereonStatus> {
    let options = require_ref(pc_options, operation, "pc_options")?;
    if options.abi_version != SIDEREON_TCA_PROPAGATED_COVARIANCE_PC_OPTIONS_V2_ABI {
        return Err(extra_invalid_arg(
            operation,
            format!(
                "unsupported SidereonTcaPropagatedCovariancePcOptionsV2 abi_version {}",
                options.abi_version
            ),
        ));
    }
    let noise = crate::covariance::process_noise_from_c(operation, options.process_noise)?;
    propagated_covariance_options_from_c(operation, &options.base, force_options, Some(noise))
}

#[allow(clippy::too_many_arguments)]
unsafe fn sidereon_find_tca_conjunctions_with_propagated_covariance_from_tles_impl(
    operation: &str,
    primary_line1: *const c_char,
    primary_line2: *const c_char,
    secondary_line1: *const c_char,
    secondary_line2: *const c_char,
    window_start_jd_whole: f64,
    window_start_jd_fraction: f64,
    window_end_jd_whole: f64,
    window_end_jd_fraction: f64,
    tca_options: *const SidereonTcaFinderOptions,
    pc_options: *const SidereonTcaPropagatedCovariancePcOptions,
    force_options: *const SidereonTcaForceOptions,
    process_noise: Option<sidereon_core::astro::propagator::ProcessNoise>,
    out: *mut SidereonTcaConjunction,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    engine_error_operation_boundary(operation, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(operation, out_written, out_required));
        let p1 = c_try!(tle_line_from_c(operation, "primary_line1", primary_line1));
        let p2 = c_try!(tle_line_from_c(operation, "primary_line2", primary_line2));
        let s1 = c_try!(tle_line_from_c(
            operation,
            "secondary_line1",
            secondary_line1
        ));
        let s2 = c_try!(tle_line_from_c(
            operation,
            "secondary_line2",
            secondary_line2
        ));
        let tca_options = c_try!(require_ref(tca_options, operation, "tca_options"));
        let pc_options = c_try!(require_ref(pc_options, operation, "pc_options"));
        let prop_options = c_try!(propagated_covariance_options_from_c(
            operation,
            pc_options,
            force_options,
            process_noise
        ));
        let conjunctions =
            match core_tca::find_tca_conjunctions_with_propagated_covariance_from_tles(
                core_tca::TcaTle::new(&p1, &p2),
                core_tca::TcaTle::new(&s1, &s2),
                TcaJulianDate(window_start_jd_whole, window_start_jd_fraction),
                TcaJulianDate(window_end_jd_whole, window_end_jd_fraction),
                tca_finder_options_from_c(tca_options),
                prop_options,
            ) {
                Ok(c) => c,
                Err(err) => return map_tca_error(operation, err),
            };
        let mapped: Vec<SidereonTcaConjunction> = conjunctions
            .iter()
            .map(SidereonTcaConjunction::from_core)
            .collect();
        c_try!(copy_prefix_to_c(
            operation,
            "out",
            &mapped,
            out,
            len,
            out_written,
            out_required
        ));
        SidereonStatus::Ok
    })
}

// Read a secondary TLE catalog into owned line pairs, returning them so the
// borrowed TcaTle views built from them stay valid for the screen call.

/// Serially screen a primary TLE against a secondary TLE catalog for threshold
/// TCAs. Variable-length output contract. Delegates to
/// sidereon_core::astro::tca::screen_tca_candidates_from_tle_catalog_serial.
///
/// Safety: the two primary line pointers are null-terminated TLE lines;
/// secondaries points to secondary_count SidereonTcaTlePair; options to a
/// SidereonTcaFinderOptions; out points to len SidereonTcaScreeningHit or NULL
/// when len is 0; out_written and out_required point to size_t.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_screen_tca_candidates_from_tle_catalog(
    primary_line1: *const c_char,
    primary_line2: *const c_char,
    secondaries: *const SidereonTcaTlePair,
    secondary_count: usize,
    window_start_jd_whole: f64,
    window_start_jd_fraction: f64,
    window_end_jd_whole: f64,
    window_end_jd_fraction: f64,
    miss_distance_threshold_km: f64,
    options: *const SidereonTcaFinderOptions,
    out: *mut SidereonTcaScreeningHit,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!(
        [out_written, out_required; out => len],
        [secondaries => secondary_count, options],
        [crate::text_ranges(crate::MAX_TLE_LINE_BYTES, [primary_line1, primary_line2])]
    );
    engine_error_operation_boundary(
        "sidereon_screen_tca_candidates_from_tle_catalog",
        SidereonStatus::Panic,
        || {
            let fname = "sidereon_screen_tca_candidates_from_tle_catalog";
            c_try!(init_copy_counts(fname, out_written, out_required));
            let p1 = c_try!(tle_line_from_c(fname, "primary_line1", primary_line1));
            let p2 = c_try!(tle_line_from_c(fname, "primary_line2", primary_line2));
            let options = c_try!(require_ref(options, fname, "options"));
            let secondary_lines = c_try!(tca_secondary_lines_from_c(
                fname,
                secondaries,
                secondary_count
            ));
            let secondary_tles: Vec<core_tca::TcaTle> = secondary_lines
                .iter()
                .map(|(l1, l2)| core_tca::TcaTle::new(l1.as_str(), l2.as_str()))
                .collect();
            let window = core_tca::TcaWindow::new(
                TcaJulianDate(window_start_jd_whole, window_start_jd_fraction),
                TcaJulianDate(window_end_jd_whole, window_end_jd_fraction),
            );
            let hits = match core_tca::screen_tca_candidates_from_tle_catalog_serial(
                core_tca::TcaTle::new(&p1, &p2),
                &secondary_tles,
                window,
                miss_distance_threshold_km,
                tca_finder_options_from_c(options),
            ) {
                Ok(h) => h,
                Err(err) => return map_tca_error(fname, err),
            };
            let mapped: Vec<SidereonTcaScreeningHit> = hits
                .iter()
                .map(|h| SidereonTcaScreeningHit {
                    secondary_index: h.secondary_index,
                    candidate: SidereonTcaCandidate::from_core(&h.candidate),
                })
                .collect();
            c_try!(copy_prefix_to_c(
                fname,
                "out",
                &mapped,
                out,
                len,
                out_written,
                out_required
            ));
            SidereonStatus::Ok
        },
    )
}

/// Serially screen a primary TLE against a secondary TLE catalog and compute Pc
/// in GCRS for each threshold breach (`pc_options` covariances are read in
/// GCRS, km^2, not TEME). Variable-length output contract. Delegates to
/// sidereon_core::astro::tca::screen_tca_conjunctions_from_tle_catalog_serial.
///
/// Safety: the two primary line pointers are null-terminated TLE lines;
/// secondaries points to secondary_count SidereonTcaTlePair; tca_options to a
/// SidereonTcaFinderOptions; pc_options to a SidereonTcaPcOptions; out points to
/// len SidereonTcaScreeningConjunctionHit or NULL when len is 0; out_written and
/// out_required point to size_t.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_screen_tca_conjunctions_from_tle_catalog(
    primary_line1: *const c_char,
    primary_line2: *const c_char,
    secondaries: *const SidereonTcaTlePair,
    secondary_count: usize,
    window_start_jd_whole: f64,
    window_start_jd_fraction: f64,
    window_end_jd_whole: f64,
    window_end_jd_fraction: f64,
    miss_distance_threshold_km: f64,
    tca_options: *const SidereonTcaFinderOptions,
    pc_options: *const SidereonTcaPcOptions,
    out: *mut SidereonTcaScreeningConjunctionHit,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!(
        [out_written, out_required; out => len],
        [secondaries => secondary_count, tca_options, pc_options],
        [crate::text_ranges(crate::MAX_TLE_LINE_BYTES, [primary_line1, primary_line2])]
    );
    engine_error_operation_boundary(
        "sidereon_screen_tca_conjunctions_from_tle_catalog",
        SidereonStatus::Panic,
        || {
            let fname = "sidereon_screen_tca_conjunctions_from_tle_catalog";
            c_try!(init_copy_counts(fname, out_written, out_required));
            let p1 = c_try!(tle_line_from_c(fname, "primary_line1", primary_line1));
            let p2 = c_try!(tle_line_from_c(fname, "primary_line2", primary_line2));
            let tca_options = c_try!(require_ref(tca_options, fname, "tca_options"));
            let pc_options = c_try!(require_ref(pc_options, fname, "pc_options"));
            let pc = c_try!(tca_pc_options_from_c(fname, pc_options));
            let secondary_lines = c_try!(tca_secondary_lines_from_c(
                fname,
                secondaries,
                secondary_count
            ));
            let secondary_tles: Vec<core_tca::TcaTle> = secondary_lines
                .iter()
                .map(|(l1, l2)| core_tca::TcaTle::new(l1.as_str(), l2.as_str()))
                .collect();
            let window = core_tca::TcaWindow::new(
                TcaJulianDate(window_start_jd_whole, window_start_jd_fraction),
                TcaJulianDate(window_end_jd_whole, window_end_jd_fraction),
            );
            let hits = match core_tca::screen_tca_conjunctions_from_tle_catalog_serial(
                core_tca::TcaTle::new(&p1, &p2),
                &secondary_tles,
                window,
                miss_distance_threshold_km,
                tca_finder_options_from_c(tca_options),
                pc,
            ) {
                Ok(h) => h,
                Err(err) => return map_tca_error(fname, err),
            };
            let mapped: Vec<SidereonTcaScreeningConjunctionHit> = hits
                .iter()
                .map(|h| SidereonTcaScreeningConjunctionHit {
                    secondary_index: h.secondary_index,
                    conjunction: SidereonTcaConjunction::from_core(&h.conjunction),
                })
                .collect();
            c_try!(copy_prefix_to_c(
                fname,
                "out",
                &mapped,
                out,
                len,
                out_written,
                out_required
            ));
            SidereonStatus::Ok
        },
    )
}

/// Serially screen a primary TLE against a secondary TLE catalog and compute
/// Pc in GCRS for each threshold breach using `SidereonTcaPcOptionsV2`
/// (independent per-side default-covariance flags). Variable-length output
/// contract. Delegates to
/// `sidereon_core::astro::tca::screen_tca_conjunctions_from_tle_catalog_serial`.
///
/// Safety: the two primary line pointers are null-terminated TLE lines;
/// `secondaries` points to `secondary_count` entries; `tca_options` points to
/// a `SidereonTcaFinderOptions`; `pc_options` points to a
/// `SidereonTcaPcOptionsV2`; `out` points to `len` entries or NULL when 0;
/// `out_written` and `out_required` point to `size_t`.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_screen_tca_conjunctions_from_tle_catalog_v2(
    primary_line1: *const c_char,
    primary_line2: *const c_char,
    secondaries: *const SidereonTcaTlePair,
    secondary_count: usize,
    window_start_jd_whole: f64,
    window_start_jd_fraction: f64,
    window_end_jd_whole: f64,
    window_end_jd_fraction: f64,
    miss_distance_threshold_km: f64,
    tca_options: *const SidereonTcaFinderOptions,
    pc_options: *const SidereonTcaPcOptionsV2,
    out: *mut SidereonTcaScreeningConjunctionHit,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_screen_tca_conjunctions_from_tle_catalog_v2";
    clear_outputs!(
        [out_written, out_required; out => len],
        [secondaries => secondary_count, tca_options, pc_options],
        [crate::text_ranges(crate::MAX_TLE_LINE_BYTES, [primary_line1, primary_line2])]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let p1 = c_try!(tle_line_from_c(OP, "primary_line1", primary_line1));
        let p2 = c_try!(tle_line_from_c(OP, "primary_line2", primary_line2));
        let tca_options = c_try!(require_ref(tca_options, OP, "tca_options"));
        let pc_options = c_try!(require_ref(pc_options, OP, "pc_options"));
        let pc = c_try!(tca_pc_options_v2_from_c(OP, pc_options));
        let secondary_lines = c_try!(tca_secondary_lines_from_c(OP, secondaries, secondary_count));
        let secondary_tles: Vec<core_tca::TcaTle> = secondary_lines
            .iter()
            .map(|(l1, l2)| core_tca::TcaTle::new(l1.as_str(), l2.as_str()))
            .collect();
        let window = core_tca::TcaWindow::new(
            TcaJulianDate(window_start_jd_whole, window_start_jd_fraction),
            TcaJulianDate(window_end_jd_whole, window_end_jd_fraction),
        );
        let hits = match core_tca::screen_tca_conjunctions_from_tle_catalog_serial(
            core_tca::TcaTle::new(&p1, &p2),
            &secondary_tles,
            window,
            miss_distance_threshold_km,
            tca_finder_options_from_c(tca_options),
            pc,
        ) {
            Ok(h) => h,
            Err(err) => return map_tca_error(OP, err),
        };
        let mapped: Vec<SidereonTcaScreeningConjunctionHit> = hits
            .iter()
            .map(|h| SidereonTcaScreeningConjunctionHit {
                secondary_index: h.secondary_index,
                conjunction: SidereonTcaConjunction::from_core(&h.conjunction),
            })
            .collect();
        c_try!(copy_prefix_to_c(
            OP,
            "out",
            &mapped,
            out,
            len,
            out_written,
            out_required
        ));
        SidereonStatus::Ok
    })
}

/// Compose the concrete [`ForceModelKind`] for the non-propagator paths (the TCA
/// propagated-covariance API) that take the same force-model selector and
/// gravitational-parameter override but feed a [`ForceModelKind`] directly rather
/// than running [`propagate_states`]. The composition (filling the canonical
/// Earth reference radius and J2 for the J2 variant, defaulting the gravitational
/// parameter) is the core driver's via [`PropagationConfig::force_model_kind`], so
/// no force-model constant policy lives in the binding.
fn force_model_kind_from_c(
    fn_name: &str,
    force_model: u32,
    mu_km3_s2_enabled: bool,
    mu_km3_s2: f64,
) -> Result<ForceModelKind, SidereonStatus> {
    let mut config = PropagationConfig::new(0.0, [0.0; 3], [0.0; 3]);
    config.force_model = propagation_force_model_from_c(fn_name, force_model)?;
    config.mu_km3_s2 = mu_km3_s2_enabled.then_some(mu_km3_s2);
    Ok(config.force_model_kind())
}

impl SidereonTcaCandidate {
    pub(crate) fn from_core(c: &core_tca::TcaCandidate) -> Self {
        Self {
            tca_time_jd_whole: c.tca_time.0,
            tca_time_jd_fraction: c.tca_time.1,
            tca_seconds_since_window_start: c.tca_seconds_since_window_start,
            miss_distance_km: c.miss_distance_km,
            relative_position_km: c.relative_position_km,
            relative_velocity_km_s: c.relative_velocity_km_s,
        }
    }

    pub(crate) fn to_core(self) -> core_tca::TcaCandidate {
        core_tca::TcaCandidate {
            tca_time: TcaJulianDate(self.tca_time_jd_whole, self.tca_time_jd_fraction),
            tca_seconds_since_window_start: self.tca_seconds_since_window_start,
            miss_distance_km: self.miss_distance_km,
            relative_position_km: self.relative_position_km,
            relative_velocity_km_s: self.relative_velocity_km_s,
        }
    }

    pub(crate) const ZERO: Self = Self {
        tca_time_jd_whole: 0.0,
        tca_time_jd_fraction: 0.0,
        tca_seconds_since_window_start: 0.0,
        miss_distance_km: 0.0,
        relative_position_km: [0.0; 3],
        relative_velocity_km_s: [0.0; 3],
    };
}

impl SidereonTcaConjunction {
    pub(crate) fn from_core(c: &core_tca::TcaConjunction) -> Self {
        Self {
            candidate: SidereonTcaCandidate::from_core(&c.candidate),
            collision_probability: SidereonCollisionPc {
                pc: c.collision_probability.pc,
                miss_km: c.collision_probability.miss_km,
                relative_speed_km_s: c.collision_probability.relative_speed_km_s,
                sigma_x_km: c.collision_probability.sigma_x_km,
                sigma_z_km: c.collision_probability.sigma_z_km,
            },
        }
    }
}

pub(crate) fn map_tca_error(fn_name: &str, err: core_tca::TcaError) -> SidereonStatus {
    record_engine_error(
        SidereonEngineErrorFamily::Tca,
        fn_name,
        tca_error_value(&err),
    );
    extra_invalid_arg(
        fn_name,
        crate::covariance::refused_option_text(err.to_string()),
    );
    status_or_ut1(&err, SidereonStatus::InvalidArgument)
}

pub(crate) fn tca_finder_options_from_c(
    o: &SidereonTcaFinderOptions,
) -> core_tca::TcaFinderOptions {
    core_tca::TcaFinderOptions::default()
        .with_coarse_step_seconds(o.coarse_step_seconds)
        .with_time_tolerance_seconds(o.time_tolerance_seconds)
}

fn tca_pc_options_from_c(
    fn_name: &str,
    o: &SidereonTcaPcOptions,
) -> Result<core_tca::TcaPcOptions, SidereonStatus> {
    let method = pc_method_from_c(fn_name, o.method)?;
    let given = !o.use_default_covariance;
    Ok(core_tca::TcaPcOptions::from_optional_covariances(
        o.hard_body_radius_km,
        method,
        given.then_some(o.primary_covariance_km2),
        given.then_some(o.secondary_covariance_km2),
    ))
}

pub(crate) fn tca_pc_options_v2_from_c(
    fn_name: &str,
    o: &SidereonTcaPcOptionsV2,
) -> Result<core_tca::TcaPcOptions, SidereonStatus> {
    if o.abi_version != SIDEREON_TCA_PC_OPTIONS_V2_ABI {
        set_last_error(format!(
            "{fn_name}: unsupported SidereonTcaPcOptionsV2 abi_version {}",
            o.abi_version
        ));
        return Err(SidereonStatus::InvalidArgument);
    }
    let method = pc_method_from_c(fn_name, o.method)?;
    Ok(core_tca::TcaPcOptions::from_optional_covariances(
        o.hard_body_radius_km,
        method,
        (!o.use_default_primary_covariance).then_some(o.primary_covariance_km2),
        (!o.use_default_secondary_covariance).then_some(o.secondary_covariance_km2),
    ))
}

unsafe fn tca_secondary_lines_from_c(
    fn_name: &str,
    secondaries: *const SidereonTcaTlePair,
    count: usize,
) -> Result<Vec<(String, String)>, SidereonStatus> {
    let rows = require_slice(secondaries, count, fn_name, "secondaries")?;
    let mut out = Vec::with_capacity(count);
    for row in rows {
        let line1 = tle_line_from_c(fn_name, "secondary.line1", row.line1)?;
        let line2 = tle_line_from_c(fn_name, "secondary.line2", row.line2)?;
        out.push((line1, line2));
    }
    Ok(out)
}

pub(crate) fn pc_method_from_c(fn_name: &str, method: u32) -> Result<PcMethod, SidereonStatus> {
    match method {
        v if v == SidereonPcMethod::FosterEqualArea as u32 => Ok(PcMethod::FosterEqualArea),
        v if v == SidereonPcMethod::FosterNumerical as u32 => Ok(PcMethod::FosterNumerical),
        v if v == SidereonPcMethod::Alfano2005 as u32 => Ok(PcMethod::Alfano2005),
        _ => {
            set_last_error(format!("{fn_name}: invalid Pc method"));
            Err(SidereonStatus::InvalidArgument)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine_error::{
        clear_engine_error, sidereon_last_engine_error_info, sidereon_last_engine_error_payload,
        SidereonEngineErrorInfo,
    };
    use serde_json::json;
    use sidereon_core::astro::conjunction::ConjunctionError;
    use sidereon_core::astro::events::EventFinderError;
    use sidereon_core::astro::sgp4::Error as Sgp4Error;
    use sidereon_core::astro::tca::{TcaError, TcaObject};
    use sidereon_core::astro::time::DegradeReason;
    use std::ffi::CStr;
    use std::ptr;

    fn get_last_error_string() -> String {
        unsafe {
            let len = sidereon_last_error_message(ptr::null_mut(), 0);
            if len == 0 {
                return String::new();
            }
            let mut buf = vec![0 as c_char; len + 1];
            sidereon_last_error_message(buf.as_mut_ptr(), buf.len());
            CStr::from_ptr(buf.as_ptr()).to_string_lossy().into_owned()
        }
    }

    fn get_last_engine_error_payload() -> (SidereonEngineErrorInfo, serde_json::Value) {
        unsafe {
            let mut info = SidereonEngineErrorInfo {
                family: SidereonEngineErrorFamily::None,
                payload_len: 0,
            };
            let status = sidereon_last_engine_error_info(&mut info);
            assert_eq!(status, SidereonStatus::Ok);

            let mut written = 0usize;
            let mut required = 0usize;
            let status =
                sidereon_last_engine_error_payload(ptr::null_mut(), 0, &mut written, &mut required);
            assert_eq!(status, SidereonStatus::Ok);
            assert_eq!(written, 0);
            assert_eq!(required, info.payload_len);

            if required == 0 {
                return (info, json!(null));
            }

            let mut buf = vec![0u8; required];
            let status = sidereon_last_engine_error_payload(
                buf.as_mut_ptr(),
                buf.len(),
                &mut written,
                &mut required,
            );
            assert_eq!(status, SidereonStatus::Ok);
            assert_eq!(written, required);
            let payload_str = String::from_utf8(buf).expect("valid utf-8 payload");
            let parsed = serde_json::from_str(&payload_str).expect("parse json");
            (info, parsed)
        }
    }

    #[test]
    fn test_conjunction_error_mapper_variants() {
        let cases = vec![
            (
                ConjunctionError::NonFinite {
                    field: "object1.position_km",
                },
                json!({
                    "kind": "non_finite",
                    "fields": { "field": "object1.position_km" }
                }),
            ),
            (
                ConjunctionError::NotPositive {
                    field: "hard_body_radius_km",
                },
                json!({
                    "kind": "not_positive",
                    "fields": { "field": "hard_body_radius_km" }
                }),
            ),
            (
                ConjunctionError::UndefinedFrame,
                json!({
                    "kind": "undefined_frame",
                    "fields": {}
                }),
            ),
        ];

        for (err, expected) in cases {
            assert_eq!(conjunction_error_value(&err), expected);
        }
    }

    #[test]
    fn test_event_finder_error_mapper_variants() {
        let cases = vec![
            (
                EventFinderError::InvalidInput {
                    field: "step_seconds",
                    reason: "must be positive",
                },
                json!({
                    "kind": "invalid_input",
                    "fields": {
                        "field": "step_seconds",
                        "reason": "must be positive"
                    }
                }),
            ),
            (
                EventFinderError::Ut1OutsideCoverage(DegradeReason::BeforeCoverage),
                json!({
                    "kind": "ut1_outside_coverage",
                    "fields": { "reason": "before_coverage" }
                }),
            ),
            (
                EventFinderError::Ut1OutsideCoverage(DegradeReason::AfterCoverage),
                json!({
                    "kind": "ut1_outside_coverage",
                    "fields": { "reason": "after_coverage" }
                }),
            ),
        ];

        for (err, expected) in cases {
            assert_eq!(event_finder_error_value(&err), expected);
        }
    }

    #[test]
    fn test_tca_error_mapper_variants() {
        let cases = vec![
            (
                TcaError::InvalidInput {
                    field: "window_start",
                    reason: "not finite",
                },
                json!({
                    "kind": "invalid_input",
                    "fields": {
                        "field": "window_start",
                        "reason": "not finite"
                    }
                }),
            ),
            (
                TcaError::Init {
                    object: TcaObject::Primary,
                    source: Sgp4Error::InvalidTle("corrupt line 2".to_string()),
                },
                json!({
                    "kind": "init",
                    "fields": {
                        "object": "primary",
                        "cause": {
                            "kind": "invalid_tle",
                            "fields": { "message": "corrupt line 2" }
                        }
                    }
                }),
            ),
            (
                TcaError::Propagate {
                    object: TcaObject::Secondary,
                    source: Sgp4Error::NonFiniteOutput { field: "velocity" },
                },
                json!({
                    "kind": "propagate",
                    "fields": {
                        "object": "secondary",
                        "cause": {
                            "kind": "non_finite_output",
                            "fields": { "field": "velocity" }
                        }
                    }
                }),
            ),
            (
                TcaError::CovariancePropagation {
                    object: TcaObject::Primary,
                    reason: "integration divergence".to_string(),
                },
                json!({
                    "kind": "covariance_propagation",
                    "fields": {
                        "object": "primary",
                        "reason": "integration divergence"
                    }
                }),
            ),
            (
                TcaError::EventFinder(EventFinderError::InvalidInput {
                    field: "window",
                    reason: "empty window",
                }),
                json!({
                    "kind": "event_finder",
                    "fields": {
                        "cause": {
                            "kind": "invalid_input",
                            "fields": {
                                "field": "window",
                                "reason": "empty window"
                            }
                        }
                    }
                }),
            ),
            (
                TcaError::Conjunction(ConjunctionError::UndefinedFrame),
                json!({
                    "kind": "conjunction",
                    "fields": {
                        "cause": {
                            "kind": "undefined_frame",
                            "fields": {}
                        }
                    }
                }),
            ),
        ];

        for (err, expected) in cases {
            assert_eq!(tca_error_value(&err), expected);
        }
    }

    #[test]
    fn test_encounter_frame_valid_control_and_real_producer_refusal() {
        clear_engine_error();

        // 1. Valid control
        let r1 = [7000.0, 0.0, 0.0];
        let v1 = [0.0, 7.5, 0.0];
        let r2 = [7000.05, 0.02, 0.0];
        let v2 = [0.0, -7.5, 0.1];
        let mut frame = SidereonEncounterFrame {
            x_hat: [0.0; 3],
            y_hat: [0.0; 3],
            z_hat: [0.0; 3],
            relative_position_km: [0.0; 3],
            relative_velocity_km_s: [0.0; 3],
            miss_km: 0.0,
            relative_speed_km_s: 0.0,
        };

        let status = unsafe {
            sidereon_encounter_frame(
                r1.as_ptr(),
                v1.as_ptr(),
                r2.as_ptr(),
                v2.as_ptr(),
                &mut frame,
            )
        };
        assert_eq!(status, SidereonStatus::Ok);
        assert!(frame.relative_speed_km_s > 0.0);

        // TLS cleared on success
        let (info, payload) = get_last_engine_error_payload();
        assert_eq!(info.family, SidereonEngineErrorFamily::None);
        assert_eq!(payload, json!(null));

        // 2. Real refusal: identical velocities -> zero relative velocity -> UndefinedFrame
        let v2_same = [0.0, 7.5, 0.0];
        let status = unsafe {
            sidereon_encounter_frame(
                r1.as_ptr(),
                v1.as_ptr(),
                r2.as_ptr(),
                v2_same.as_ptr(),
                &mut frame,
            )
        };
        assert_eq!(status, SidereonStatus::InvalidArgument);

        let (info, payload) = get_last_engine_error_payload();
        assert_eq!(info.family, SidereonEngineErrorFamily::Conjunction);
        assert_eq!(payload["schema_version"], 1);
        assert_eq!(payload["family"], "conjunction");
        assert_eq!(payload["operation"], "sidereon_encounter_frame");
        assert_eq!(payload["error"]["kind"], "undefined_frame");
        assert_eq!(payload["error"]["fields"], json!({}));

        let msg = get_last_error_string();
        assert!(msg.contains("encounter frame is undefined"));

        // 3. Seeded success reset: running valid control clears previous failure
        let status = unsafe {
            sidereon_encounter_frame(
                r1.as_ptr(),
                v1.as_ptr(),
                r2.as_ptr(),
                v2.as_ptr(),
                &mut frame,
            )
        };
        assert_eq!(status, SidereonStatus::Ok);
        let (info, payload) = get_last_engine_error_payload();
        assert_eq!(info.family, SidereonEngineErrorFamily::None);
        assert_eq!(payload, json!(null));
    }

    #[test]
    fn test_tca_find_candidates_real_refusal_and_early_null_clear() {
        clear_engine_error();

        let l1 = b"1 25544U 98067A   18184.80969102  .00001614  00000-0  31745-4 0  9993\0";
        let l2 = b"2 25544  51.6414 295.8524 0003435 262.6267 204.2868 15.54005638121106\0";
        let l2_bad = b"INVALID LINE 2\0";

        let opts = SidereonTcaFinderOptions {
            coarse_step_seconds: 60.0,
            time_tolerance_seconds: 0.1,
        };

        // 1. Valid control: good pair succeeds and leaves engine error empty
        let mut out_written = 999usize;
        let mut out_required = 999usize;

        let status = unsafe {
            sidereon_find_tca_candidates_from_tles(
                l1.as_ptr() as *const c_char,
                l2.as_ptr() as *const c_char,
                l1.as_ptr() as *const c_char,
                l2.as_ptr() as *const c_char,
                2458303.0,
                0.5,
                2458304.0,
                0.5,
                &opts,
                ptr::null_mut(),
                0,
                &mut out_written,
                &mut out_required,
            )
        };
        assert_eq!(status, SidereonStatus::Ok);
        let (info, payload) = get_last_engine_error_payload();
        assert_eq!(info.family, SidereonEngineErrorFamily::None);
        assert_eq!(payload, json!(null));

        // 2. Real producer refusal: corrupt only line 2 to isolate Init/primary/invalid_tle
        let status = unsafe {
            sidereon_find_tca_candidates_from_tles(
                l1.as_ptr() as *const c_char,
                l2_bad.as_ptr() as *const c_char,
                l1.as_ptr() as *const c_char,
                l2.as_ptr() as *const c_char,
                2458303.0,
                0.5,
                2458304.0,
                0.5,
                &opts,
                ptr::null_mut(),
                0,
                &mut out_written,
                &mut out_required,
            )
        };

        assert_eq!(status, SidereonStatus::InvalidArgument);
        assert_eq!(out_written, 0);
        assert_eq!(out_required, 0);

        let (info, payload) = get_last_engine_error_payload();
        assert_eq!(info.family, SidereonEngineErrorFamily::Tca);
        assert_eq!(payload["schema_version"], 1);
        assert_eq!(payload["family"], "tca");
        assert_eq!(
            payload["operation"],
            "sidereon_find_tca_candidates_from_tles"
        );
        assert_eq!(payload["error"]["kind"], "init");
        assert_eq!(payload["error"]["fields"]["object"], "primary");
        assert_eq!(payload["error"]["fields"]["cause"]["kind"], "invalid_tle");

        // 3. Early NULL call clears retained engine error
        let status = unsafe {
            sidereon_find_tca_candidates_from_tles(
                ptr::null(),
                l2.as_ptr() as *const c_char,
                l1.as_ptr() as *const c_char,
                l2.as_ptr() as *const c_char,
                2458303.0,
                0.5,
                2458304.0,
                0.5,
                &opts,
                ptr::null_mut(),
                0,
                &mut out_written,
                &mut out_required,
            )
        };
        assert_eq!(status, SidereonStatus::NullPointer);
        let (info, payload) = get_last_engine_error_payload();
        assert_eq!(info.family, SidereonEngineErrorFamily::None);
        assert_eq!(payload, json!(null));
    }
}

/// Named TLE input. Name and both lines are NUL-terminated UTF-8 strings.
#[repr(C)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub struct SidereonTcaCatalogEntry {
    pub name: *const c_char,
    pub line1: *const c_char,
    pub line2: *const c_char,
    /// SidereonTleOpsMode code.
    pub opsmode: u32,
}

#[repr(C)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub struct SidereonTcaCatalogScreeningOptionsV1 {
    pub finder: SidereonTcaFinderOptions,
    pub max_grid_memory_bytes: u64,
    /// 0 selects serial execution and 1 selects parallel execution.
    pub parallel: u8,
}

#[no_mangle]
pub extern "C" fn sidereon_tca_catalog_screening_options_v1_default(
) -> SidereonTcaCatalogScreeningOptionsV1 {
    let core = core_tca::TcaCatalogScreeningOptions::default();
    SidereonTcaCatalogScreeningOptionsV1 {
        finder: SidereonTcaFinderOptions {
            coarse_step_seconds: core.finder.coarse_step_seconds,
            time_tolerance_seconds: core.finder.time_tolerance_seconds,
        },
        max_grid_memory_bytes: core.max_grid_memory_bytes as u64,
        parallel: 0,
    }
}

#[repr(C)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub struct SidereonTcaCatalogHit {
    pub primary_index: u64,
    pub secondary_index: u64,
    pub candidate: SidereonTcaCandidate,
}

#[repr(C)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub struct SidereonTcaCatalogStageCounts {
    pub pairs_total: u64,
    pub discarded_radial: u64,
    pub discarded_orbit_geometry: u64,
    pub discarded_time_window: u64,
    pub discarded_grid: u64,
    pub searched_pairs: u64,
    pub unbounded_satellites: u64,
    pub time_tiles: u64,
}

/// Owned catalog screening report. Release with sidereon_tca_catalog_report_free.
pub struct SidereonTcaCatalogScreeningReport {
    core: core_tca::TcaCatalogScreeningReport,
    indices: Vec<usize>,
    errors: Vec<(usize, serde_json::Value)>,
}

/// Screen every unordered pair in a catalog. Invalid TLE or SGP4 records, also lines that
/// are empty, longer than 128 bytes or not valid UTF-8, appear in the report's satellite
/// errors. A NULL line or name ends the call. Hit indices refer to input rows.
/// NULL options use the default finder, grid memory budget and serial execution.
#[no_mangle]
pub unsafe extern "C" fn sidereon_screen_tca_catalog(
    catalog: *const SidereonTcaCatalogEntry,
    count: usize,
    window_start_jd_whole: f64,
    window_start_jd_fraction: f64,
    window_end_jd_whole: f64,
    window_end_jd_fraction: f64,
    miss_distance_threshold_km: f64,
    options: *const SidereonTcaCatalogScreeningOptionsV1,
    out: *mut *mut SidereonTcaCatalogScreeningReport,
) -> SidereonStatus {
    const OP: &str = "sidereon_screen_tca_catalog";
    use serde_json::json;
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        *out = ptr::null_mut();
        let rows = c_try!(require_slice(catalog, count, OP, "catalog"));
        let mut entries = Vec::with_capacity(count);
        let mut indices = Vec::with_capacity(count);
        let mut errors = Vec::new();
        for (index, row) in rows.iter().enumerate() {
            let name = c_try!(parse_bounded_c_string(OP, "name", row.name, 1024));
            let mode = c_try!(tle_ops_mode_from_c(OP, row.opsmode));
            let line1 = c_try!(catalog_line(OP, "line1", row.line1));
            let line2 = c_try!(catalog_line(OP, "line2", row.line2));
            let elements = line1.and_then(|line1| {
                let line2 = line2?;
                sidereon_tle::parse(&line1, &line2)
                    .and_then(|value| value.elements.to_element_set())
                    .map_err(|error| error.to_string())
            });
            match elements {
                Ok(elements) => {
                    entries.push(core_tca::TcaCatalogEntry::new(name, elements).with_opsmode(mode));
                    indices.push(index);
                }
                Err(message) => errors.push((
                    index,
                    json!({"index": index, "name": name, "kind": "tle", "message": message}),
                )),
            }
        }
        let window = tca_window(
            window_start_jd_whole,
            window_start_jd_fraction,
            window_end_jd_whole,
            window_end_jd_fraction,
        );
        let report = c_try!(screen_catalog_entries(
            OP,
            &entries,
            indices,
            errors,
            window,
            miss_distance_threshold_km,
            options
        ));
        write_boxed_handle(out, report);
        SidereonStatus::Ok
    })
}

pub(crate) fn tca_window(
    start_whole: f64,
    start_fraction: f64,
    end_whole: f64,
    end_fraction: f64,
) -> core_tca::TcaWindow {
    core_tca::TcaWindow::new(
        TcaJulianDate(start_whole, start_fraction),
        TcaJulianDate(end_whole, end_fraction),
    )
}

/// The text of a catalog line, or what is wrong with it. NULL is an error of the call.
unsafe fn catalog_line(
    fn_name: &str,
    arg_name: &str,
    line: *const c_char,
) -> Result<Result<String, String>, SidereonStatus> {
    if line.is_null() {
        set_last_error(format!("{fn_name}: null {arg_name}"));
        return Err(SidereonStatus::NullPointer);
    }
    Ok(bounded_c_text(line, MAX_TLE_LINE_BYTES)
        .map_err(|(_, reason)| format!("{arg_name} {reason}")))
}

/// Screen all pairs. `indices` has the row of each entry in the list of the caller, and
/// `errors` the rows without an entry.
pub(crate) unsafe fn screen_catalog_entries(
    fn_name: &str,
    entries: &[core_tca::TcaCatalogEntry],
    indices: Vec<usize>,
    mut errors: Vec<(usize, serde_json::Value)>,
    window: core_tca::TcaWindow,
    miss_distance_threshold_km: f64,
    options: *const SidereonTcaCatalogScreeningOptionsV1,
) -> Result<SidereonTcaCatalogScreeningReport, SidereonStatus> {
    use serde_json::json;
    let options = options
        .as_ref()
        .copied()
        .unwrap_or_else(|| sidereon_tca_catalog_screening_options_v1_default());
    let memory = usize::try_from(options.max_grid_memory_bytes)
        .map_err(|error| extra_invalid_arg(fn_name, error))?;
    let config = core_tca::TcaCatalogScreeningOptions::new()
        .with_finder(tca_finder_options_from_c(&options.finder))
        .with_max_grid_memory_bytes(memory);
    let evaluate = match options.parallel {
        0 => core_tca::screen_tca_catalog_serial,
        1 => core_tca::screen_tca_catalog_parallel,
        _ => return Err(extra_invalid_arg(fn_name, "invalid parallel flag")),
    };
    let core = evaluate(entries, window, miss_distance_threshold_km, config)
        .map_err(|error| map_tca_error(fn_name, error))?;
    errors.extend(core.errors.iter().map(|error| {
        let index = indices[error.index];
        (index, json!({
            "index": index, "name": error.name, "kind": "sgp4",
            "error": crate::tle::sgp4_error_value(&error.error), "message": error.error.to_string(),
        }))
    }));
    errors.sort_by_key(|(index, _)| *index);
    Ok(SidereonTcaCatalogScreeningReport {
        core,
        indices,
        errors,
    })
}

/// Copy hits in input pair and TCA order, using the variable-length output contract.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tca_catalog_report_hits(
    report: *const SidereonTcaCatalogScreeningReport,
    out: *mut SidereonTcaCatalogHit,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_tca_catalog_report_hits";
    clear_outputs!([out_written, out_required; out => len], [report]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let report = c_try!(require_ref(report, OP, "report"));
        let hits: Vec<_> = report
            .core
            .hits
            .iter()
            .map(|hit| SidereonTcaCatalogHit {
                primary_index: report.indices[hit.primary_index] as u64,
                secondary_index: report.indices[hit.secondary_index] as u64,
                candidate: SidereonTcaCandidate::from_core(&hit.candidate),
            })
            .collect();
        c_try!(copy_prefix_to_c(
            OP,
            "out",
            &hits,
            out,
            len,
            out_written,
            out_required
        ));
        SidereonStatus::Ok
    })
}

/// Copy a JSON array of satellite failures ordered by original input index.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tca_catalog_report_errors_json(
    report: *const SidereonTcaCatalogScreeningReport,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_tca_catalog_report_errors_json";
    clear_outputs!([out_written, out_required; out => len], [report]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let report = c_try!(require_ref(report, OP, "report"));
        let errors: Vec<_> = report.errors.iter().map(|(_, error)| error).collect();
        let text = c_try!(serde_json::to_string(&errors).map_err(|e| extra_invalid_arg(OP, e)));
        c_try!(copy_prefix_to_c(
            OP,
            "out",
            text.as_bytes(),
            out,
            len,
            out_written,
            out_required
        ));
        SidereonStatus::Ok
    })
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_tca_catalog_report_stage_counts(
    report: *const SidereonTcaCatalogScreeningReport,
    out: *mut SidereonTcaCatalogStageCounts,
) -> SidereonStatus {
    const OP: &str = "sidereon_tca_catalog_report_stage_counts";
    clear_outputs!([out], [report]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let report = c_try!(require_ref(report, OP, "report"));
        let out = c_try!(require_out(out, OP, "out"));
        let stats = report.core.stats;
        *out = SidereonTcaCatalogStageCounts {
            pairs_total: stats.pairs_total,
            discarded_radial: stats.discarded_radial,
            discarded_orbit_geometry: stats.discarded_orbit_geometry,
            discarded_time_window: stats.discarded_time_window,
            discarded_grid: stats.discarded_grid,
            searched_pairs: stats.searched_pairs,
            unbounded_satellites: stats.unbounded_satellites as u64,
            time_tiles: stats.time_tiles as u64,
        };
        SidereonStatus::Ok
    })
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_tca_catalog_report_free(
    report: *mut SidereonTcaCatalogScreeningReport,
) {
    free_boxed(report);
}

#[test]
fn tca_catalog_iss_chaser_matches_engine() {
    let line1 = c"1 25544U 98067A   18184.80969102  .00001614  00000-0  31745-4 0  9993";
    let line2 = c"2 25544  51.6414 295.8524 0003435 262.6267 204.2868 15.54005638121106";
    let chaser = c"2 25544  51.6414 295.8524 0003435 262.6267 202.7868 15.64005638121100";
    let sat = Satellite::from_tle(line1.to_str().unwrap(), line2.to_str().unwrap()).unwrap();
    let elements = |line: &CStr| {
        Satellite::from_tle(line1.to_str().unwrap(), line.to_str().unwrap())
            .unwrap()
            .elements()
            .clone()
    };
    let catalog = [
        core_tca::TcaCatalogEntry::new("ISS", elements(line2)),
        core_tca::TcaCatalogEntry::new("CHASER", elements(chaser)),
    ];
    let window =
        core_tca::TcaWindow::from_start_and_duration_seconds(sat.epoch_jd(), 12_000.0).unwrap();
    let expected = core_tca::screen_tca_catalog_serial(
        &catalog,
        window,
        30.0,
        core_tca::TcaCatalogScreeningOptions::default(),
    )
    .unwrap();
    assert_eq!(expected.hits.len(), 1);
    let rows = [
        SidereonTcaCatalogEntry {
            name: c"ISS".as_ptr(),
            line1: line1.as_ptr(),
            line2: line2.as_ptr(),
            opsmode: SidereonTleOpsMode::Improved as u32,
        },
        SidereonTcaCatalogEntry {
            name: c"CHASER".as_ptr(),
            line1: line1.as_ptr(),
            line2: chaser.as_ptr(),
            opsmode: SidereonTleOpsMode::Improved as u32,
        },
    ];
    unsafe {
        let mut handle = ptr::null_mut();
        assert_eq!(
            sidereon_screen_tca_catalog(
                rows.as_ptr(),
                2,
                window.start.0,
                window.start.1,
                window.end.0,
                window.end.1,
                30.0,
                ptr::null(),
                &mut handle
            ),
            SidereonStatus::Ok
        );
        let mut hit = std::mem::MaybeUninit::uninit();
        let (mut written, mut required) = (0, 0);
        assert_eq!(
            sidereon_tca_catalog_report_hits(
                handle,
                hit.as_mut_ptr(),
                1,
                &mut written,
                &mut required
            ),
            SidereonStatus::Ok
        );
        assert_eq!((written, required), (1, 1));
        let hit = hit.assume_init();
        let expected = SidereonTcaCandidate::from_core(&expected.hits[0].candidate);
        assert_eq!(
            hit.candidate.miss_distance_km.to_bits(),
            expected.miss_distance_km.to_bits()
        );
        assert_eq!(
            hit.candidate.tca_time_jd_fraction.to_bits(),
            expected.tca_time_jd_fraction.to_bits()
        );
        sidereon_tca_catalog_report_free(handle);
    }
}

/// Copy one hit's primary (0) or secondary (1) name as UTF-8 bytes.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tca_catalog_report_hit_name(
    report: *const SidereonTcaCatalogScreeningReport,
    hit_index: usize,
    secondary: u8,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_tca_catalog_report_hit_name";
    clear_outputs!([out_written, out_required; out => len], [report]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let report = c_try!(require_ref(report, OP, "report"));
        let hit = c_try!(report
            .core
            .hits
            .get(hit_index)
            .ok_or_else(|| extra_invalid_arg(OP, "invalid hit index")));
        let name = match secondary {
            0 => &hit.primary_name,
            1 => &hit.secondary_name,
            _ => return extra_invalid_arg(OP, "invalid secondary flag"),
        };
        c_try!(copy_prefix_to_c(
            OP,
            "out",
            name.as_bytes(),
            out,
            len,
            out_written,
            out_required
        ));
        SidereonStatus::Ok
    })
}

#[test]
fn tca_catalog_parallel_errors_stage_counts_and_hit_names_match_engine() {
    let line1 = c"1 25544U 98067A   18184.80969102  .00001614  00000-0  31745-4 0  9993";
    let line2 = c"2 25544  51.6414 295.8524 0003435 262.6267 204.2868 15.54005638121106";
    let chaser = c"2 25544  51.6414 295.8524 0003435 262.6267 202.7868 15.64005638121100";
    let bad_l1 = c"1 99999U 98067A   18184.80969102  .00001614  00000-0  31745-4 4  9999";
    let sat = Satellite::from_tle(line1.to_str().unwrap(), line2.to_str().unwrap()).unwrap();
    let elements = |line: &CStr| {
        Satellite::from_tle(line1.to_str().unwrap(), line.to_str().unwrap())
            .unwrap()
            .elements()
            .clone()
    };
    let core_catalog = [
        core_tca::TcaCatalogEntry::new("ISS", elements(line2)),
        core_tca::TcaCatalogEntry::new("CHASER", elements(chaser)),
    ];
    let window =
        core_tca::TcaWindow::from_start_and_duration_seconds(sat.epoch_jd(), 12_000.0).unwrap();
    let expected = core_tca::screen_tca_catalog_parallel(
        &core_catalog,
        window,
        30.0,
        core_tca::TcaCatalogScreeningOptions::default(),
    )
    .unwrap();
    let rows = [
        SidereonTcaCatalogEntry {
            name: c"BAD_TLE".as_ptr(),
            line1: bad_l1.as_ptr(),
            line2: line2.as_ptr(),
            opsmode: SidereonTleOpsMode::Improved as u32,
        },
        SidereonTcaCatalogEntry {
            name: c"ISS".as_ptr(),
            line1: line1.as_ptr(),
            line2: line2.as_ptr(),
            opsmode: SidereonTleOpsMode::Improved as u32,
        },
        SidereonTcaCatalogEntry {
            name: c"CHASER".as_ptr(),
            line1: line1.as_ptr(),
            line2: chaser.as_ptr(),
            opsmode: SidereonTleOpsMode::Improved as u32,
        },
    ];
    let mut opts = sidereon_tca_catalog_screening_options_v1_default();
    opts.parallel = 1;
    unsafe {
        let mut handle = ptr::null_mut();
        assert_eq!(
            sidereon_screen_tca_catalog(
                rows.as_ptr(),
                rows.len(),
                window.start.0,
                window.start.1,
                window.end.0,
                window.end.1,
                30.0,
                &opts,
                &mut handle
            ),
            SidereonStatus::Ok
        );

        // Hits use original input indices (1 and 2, skipping index 0 BAD_TLE).
        let mut hit = std::mem::MaybeUninit::uninit();
        let (mut written, mut required) = (0, 0);
        assert_eq!(
            sidereon_tca_catalog_report_hits(
                handle,
                hit.as_mut_ptr(),
                1,
                &mut written,
                &mut required
            ),
            SidereonStatus::Ok
        );
        assert_eq!((written, required), (1, 1));
        let hit = hit.assume_init();
        assert_eq!((hit.primary_index, hit.secondary_index), (1, 2));
        let exp_cand = SidereonTcaCandidate::from_core(&expected.hits[0].candidate);
        assert_eq!(
            hit.candidate.miss_distance_km.to_bits(),
            exp_cand.miss_distance_km.to_bits()
        );

        // Hit names (primary = 0, secondary = 1).
        let mut name_buf = [0u8; 32];
        assert_eq!(
            sidereon_tca_catalog_report_hit_name(
                handle,
                0,
                0,
                name_buf.as_mut_ptr(),
                name_buf.len(),
                &mut written,
                &mut required
            ),
            SidereonStatus::Ok
        );
        assert_eq!(&name_buf[..written], b"ISS");
        assert_eq!(
            sidereon_tca_catalog_report_hit_name(
                handle,
                0,
                1,
                name_buf.as_mut_ptr(),
                name_buf.len(),
                &mut written,
                &mut required
            ),
            SidereonStatus::Ok
        );
        assert_eq!(&name_buf[..written], b"CHASER");

        // Stage counts match engine stats exactly.
        let mut counts = std::mem::MaybeUninit::uninit();
        assert_eq!(
            sidereon_tca_catalog_report_stage_counts(handle, counts.as_mut_ptr()),
            SidereonStatus::Ok
        );
        let counts = counts.assume_init();
        assert_eq!(counts.pairs_total, expected.stats.pairs_total);
        assert_eq!(counts.discarded_radial, expected.stats.discarded_radial);
        assert_eq!(
            counts.discarded_orbit_geometry,
            expected.stats.discarded_orbit_geometry
        );
        assert_eq!(
            counts.discarded_time_window,
            expected.stats.discarded_time_window
        );
        assert_eq!(counts.discarded_grid, expected.stats.discarded_grid);
        assert_eq!(counts.searched_pairs, expected.stats.searched_pairs);
        assert_eq!(
            counts.unbounded_satellites,
            expected.stats.unbounded_satellites as u64
        );
        assert_eq!(counts.time_tiles, expected.stats.time_tiles as u64);

        // Errors JSON records BAD_TLE at index 0.
        assert_eq!(
            sidereon_tca_catalog_report_errors_json(
                handle,
                ptr::null_mut(),
                0,
                &mut written,
                &mut required
            ),
            SidereonStatus::Ok
        );
        let mut err_buf = vec![0u8; required];
        assert_eq!(
            sidereon_tca_catalog_report_errors_json(
                handle,
                err_buf.as_mut_ptr(),
                err_buf.len(),
                &mut written,
                &mut required
            ),
            SidereonStatus::Ok
        );
        let errs: serde_json::Value = serde_json::from_slice(&err_buf[..written]).unwrap();
        let arr = errs.as_array().unwrap();
        assert_eq!(arr.len(), 1);
        assert_eq!(arr[0]["index"], 0);
        assert_eq!(arr[0]["name"], "BAD_TLE");
        assert_eq!(arr[0]["kind"], "tle");

        sidereon_tca_catalog_report_free(handle);
    }
}

#[cfg(test)]
#[test]
fn tca_teme_to_gcrs_position_covariance_matches_engine_bitwise_and_errors() {
    let jd_whole = 2_459_033.0;
    let jd_fraction = 0.228_272_370_692_795_07;
    let cov_teme = [
        [1.0e-2, 2.0e-3, -1.0e-3],
        [2.0e-3, 4.0e-2, 5.0e-4],
        [-1.0e-3, 5.0e-4, 5.0e-3],
    ];
    let flat_in = [
        cov_teme[0][0],
        cov_teme[0][1],
        cov_teme[0][2],
        cov_teme[1][0],
        cov_teme[1][1],
        cov_teme[1][2],
        cov_teme[2][0],
        cov_teme[2][1],
        cov_teme[2][2],
    ];
    let expected =
        core_tca::teme_to_gcrs_position_covariance(cov_teme, TcaJulianDate(jd_whole, jd_fraction))
            .unwrap();

    let mut flat_out = [0.0; 9];
    assert_eq!(
        unsafe {
            sidereon_tca_teme_to_gcrs_position_covariance(
                flat_in.as_ptr(),
                jd_whole,
                jd_fraction,
                flat_out.as_mut_ptr(),
            )
        },
        SidereonStatus::Ok
    );
    for row in 0..3 {
        for col in 0..3 {
            assert_eq!(
                flat_out[row * 3 + col].to_bits(),
                expected[row][col].to_bits()
            );
        }
    }

    // In-place aliasing produces identical bits.
    let mut in_place = flat_in;
    assert_eq!(
        unsafe {
            sidereon_tca_teme_to_gcrs_position_covariance(
                in_place.as_ptr(),
                jd_whole,
                jd_fraction,
                in_place.as_mut_ptr(),
            )
        },
        SidereonStatus::Ok
    );
    assert_eq!(in_place.map(f64::to_bits), flat_out.map(f64::to_bits));

    // Feed rotated GCRS covariance into sidereon_tca_collision_probability and
    // compare bit-for-bit with core_tca::tca_collision_probability.
    let candidate = SidereonTcaCandidate {
        tca_time_jd_whole: jd_whole,
        tca_time_jd_fraction: jd_fraction,
        tca_seconds_since_window_start: 0.0,
        miss_distance_km: 0.05,
        relative_position_km: [0.03, -0.04, 0.0],
        relative_velocity_km_s: [0.0, 0.0, 7.5],
    };
    let gcrs_mat = [
        [flat_out[0], flat_out[1], flat_out[2]],
        [flat_out[3], flat_out[4], flat_out[5]],
        [flat_out[6], flat_out[7], flat_out[8]],
    ];
    let pc_opts = SidereonTcaPcOptions {
        hard_body_radius_km: 0.02,
        method: SidereonPcMethod::Alfano2005 as u32,
        use_default_covariance: false,
        primary_covariance_km2: gcrs_mat,
        secondary_covariance_km2: gcrs_mat,
    };
    let mut conj = std::mem::MaybeUninit::<SidereonTcaConjunction>::uninit();
    assert_eq!(
        unsafe { sidereon_tca_collision_probability(&candidate, &pc_opts, conj.as_mut_ptr()) },
        SidereonStatus::Ok
    );
    let conj = unsafe { conj.assume_init() };
    let core_conj = core_tca::tca_collision_probability(
        candidate.to_core(),
        core_tca::TcaPcOptions::with_covariances(
            0.02,
            sidereon_core::astro::conjunction::PcMethod::Alfano2005,
            expected,
            expected,
        ),
    )
    .unwrap();
    assert_eq!(
        conj.collision_probability.pc.to_bits(),
        core_conj.collision_probability.pc.to_bits()
    );

    // Non-finite matrix entry fails with Tca engine error.
    let mut bad_in = flat_in;
    bad_in[4] = f64::NAN;
    assert_eq!(
        unsafe {
            sidereon_tca_teme_to_gcrs_position_covariance(
                bad_in.as_ptr(),
                jd_whole,
                jd_fraction,
                flat_out.as_mut_ptr(),
            )
        },
        SidereonStatus::InvalidArgument
    );
    let mut info = std::mem::MaybeUninit::<SidereonEngineErrorInfo>::uninit();
    assert_eq!(
        unsafe { sidereon_last_engine_error_info(info.as_mut_ptr()) },
        SidereonStatus::Ok
    );
    assert_eq!(
        unsafe { info.assume_init() }.family,
        SidereonEngineErrorFamily::Tca
    );

    // Out-of-range Julian date fails with Tca engine error.
    assert_eq!(
        unsafe {
            sidereon_tca_teme_to_gcrs_position_covariance(
                flat_in.as_ptr(),
                1.0e20,
                0.0,
                flat_out.as_mut_ptr(),
            )
        },
        SidereonStatus::InvalidArgument
    );

    // Pre-engine null pointer error clears prior engine error.
    assert_eq!(
        unsafe {
            sidereon_tca_teme_to_gcrs_position_covariance(
                ptr::null(),
                jd_whole,
                jd_fraction,
                flat_out.as_mut_ptr(),
            )
        },
        SidereonStatus::NullPointer
    );
    assert_eq!(
        unsafe { sidereon_last_engine_error_info(info.as_mut_ptr()) },
        SidereonStatus::Ok
    );
    assert_eq!(
        unsafe { info.assume_init() }.family,
        SidereonEngineErrorFamily::None
    );
}

#[test]
fn tca_propagated_covariance_v2_process_noise_matches_engine_bitwise() {
    let line1 = c"1 25544U 98067A   18184.80969102  .00001614  00000-0  31745-4 0  9993";
    let line2 = c"2 25544  51.6414 295.8524 0003435 262.6267 204.2868 15.54005638121106";
    let chaser = c"2 25544  51.6414 295.8524 0003435 262.6267 202.7868 15.64005638121100";
    let sat = Satellite::from_tle(line1.to_str().unwrap(), line2.to_str().unwrap()).unwrap();
    let window =
        core_tca::TcaWindow::from_start_and_duration_seconds(sat.epoch_jd(), 12_000.0).unwrap();

    let mut cov0 = [[0.0_f64; 6]; 6];
    cov0[0][0] = 0.01;
    cov0[1][1] = 0.02;
    cov0[2][2] = 0.01;
    cov0[3][3] = 1.0e-7;
    cov0[4][4] = 1.0e-7;
    cov0[5][5] = 1.0e-7;

    let mut tca_opts = std::mem::MaybeUninit::<SidereonTcaFinderOptions>::uninit();
    assert_eq!(
        unsafe { sidereon_tca_finder_options_init(tca_opts.as_mut_ptr()) },
        SidereonStatus::Ok
    );
    let tca_opts = unsafe { tca_opts.assume_init() };

    let mut pc_v2 = std::mem::MaybeUninit::<SidereonTcaPropagatedCovariancePcOptionsV2>::uninit();
    assert_eq!(
        unsafe { sidereon_tca_propagated_covariance_pc_options_v2_init(pc_v2.as_mut_ptr()) },
        SidereonStatus::Ok
    );
    let mut pc_v2 = unsafe { pc_v2.assume_init() };
    pc_v2.base.hard_body_radius_km = 0.02;
    pc_v2.base.method = SidereonPcMethod::FosterEqualArea as u32;
    pc_v2.base.primary_covariance0 = cov0;
    pc_v2.base.secondary_covariance0 = cov0;
    pc_v2.process_noise = SidereonProcessNoise {
        kind: SidereonProcessNoiseKind::RtnAccelerationPsd as u32,
        q_radial_km2_s3: 1.0e-10,
        q_transverse_km2_s3: 1.0e-9,
        q_normal_km2_s3: 1.0e-10,
    };

    let core_cov0 = Covariance6::try_from_matrix(cov0).unwrap();
    let mut core_opts_q = core_tca::TcaPropagatedCovariancePcOptions::new(
        0.02,
        PcMethod::FosterEqualArea,
        core_cov0,
        core_cov0,
    );
    core_opts_q.process_noise =
        sidereon_core::astro::propagator::ProcessNoise::RtnAccelerationPsd {
            q_radial_km2_s3: 1.0e-10,
            q_transverse_km2_s3: 1.0e-9,
            q_normal_km2_s3: 1.0e-10,
        };
    let core_opts_none = core_tca::TcaPropagatedCovariancePcOptions::new(
        0.02,
        PcMethod::FosterEqualArea,
        core_cov0,
        core_cov0,
    );
    let expected_q = core_tca::find_tca_conjunctions_with_propagated_covariance_from_tles(
        core_tca::TcaTle::new(line1.to_str().unwrap(), line2.to_str().unwrap()),
        core_tca::TcaTle::new(line1.to_str().unwrap(), chaser.to_str().unwrap()),
        window.start,
        window.end,
        core_tca::TcaFinderOptions::default(),
        core_opts_q,
    )
    .unwrap();
    let expected_none = core_tca::find_tca_conjunctions_with_propagated_covariance_from_tles(
        core_tca::TcaTle::new(line1.to_str().unwrap(), line2.to_str().unwrap()),
        core_tca::TcaTle::new(line1.to_str().unwrap(), chaser.to_str().unwrap()),
        window.start,
        window.end,
        core_tca::TcaFinderOptions::default(),
        core_opts_none,
    )
    .unwrap();
    assert!(!expected_q.is_empty());
    assert_ne!(
        expected_q[0].collision_probability.sigma_x_km.to_bits(),
        expected_none[0].collision_probability.sigma_x_km.to_bits()
    );

    let (mut written, mut required) = (0usize, 0usize);
    assert_eq!(
        unsafe {
            sidereon_find_tca_conjunctions_with_propagated_covariance_from_tles_v2(
                line1.as_ptr(),
                line2.as_ptr(),
                line1.as_ptr(),
                chaser.as_ptr(),
                window.start.0,
                window.start.1,
                window.end.0,
                window.end.1,
                &tca_opts,
                &pc_v2,
                ptr::null(),
                ptr::null_mut(),
                0,
                &mut written,
                &mut required,
            )
        },
        SidereonStatus::Ok
    );
    assert_eq!(required, expected_q.len());
    let mut out = vec![
        SidereonTcaConjunction {
            candidate: SidereonTcaCandidate::ZERO,
            collision_probability: SidereonCollisionPc {
                pc: 0.0,
                miss_km: 0.0,
                relative_speed_km_s: 0.0,
                sigma_x_km: 0.0,
                sigma_z_km: 0.0,
            },
        };
        required
    ];
    assert_eq!(
        unsafe {
            sidereon_find_tca_conjunctions_with_propagated_covariance_from_tles_v2(
                line1.as_ptr(),
                line2.as_ptr(),
                line1.as_ptr(),
                chaser.as_ptr(),
                window.start.0,
                window.start.1,
                window.end.0,
                window.end.1,
                &tca_opts,
                &pc_v2,
                ptr::null(),
                out.as_mut_ptr(),
                out.len(),
                &mut written,
                &mut required,
            )
        },
        SidereonStatus::Ok
    );
    for (got, exp) in out.iter().zip(&expected_q) {
        assert_eq!(
            got.collision_probability.pc.to_bits(),
            exp.collision_probability.pc.to_bits()
        );
        assert_eq!(
            got.collision_probability.sigma_x_km.to_bits(),
            exp.collision_probability.sigma_x_km.to_bits()
        );
        assert_eq!(
            got.collision_probability.sigma_z_km.to_bits(),
            exp.collision_probability.sigma_z_km.to_bits()
        );
    }

    // Negative process-noise PSD fails with Tca engine error; bad ABI clears stale error.
    let mut bad_q = pc_v2;
    bad_q.process_noise.q_radial_km2_s3 = -1.0;
    assert_eq!(
        unsafe {
            sidereon_find_tca_conjunctions_with_propagated_covariance_from_tles_v2(
                line1.as_ptr(),
                line2.as_ptr(),
                line1.as_ptr(),
                chaser.as_ptr(),
                window.start.0,
                window.start.1,
                window.end.0,
                window.end.1,
                &tca_opts,
                &bad_q,
                ptr::null(),
                ptr::null_mut(),
                0,
                &mut written,
                &mut required,
            )
        },
        SidereonStatus::InvalidArgument
    );
    let mut info = std::mem::MaybeUninit::<SidereonEngineErrorInfo>::uninit();
    assert_eq!(
        unsafe { sidereon_last_engine_error_info(info.as_mut_ptr()) },
        SidereonStatus::Ok
    );
    assert_eq!(
        unsafe { info.assume_init() }.family,
        SidereonEngineErrorFamily::Tca
    );

    let mut bad_abi = pc_v2;
    bad_abi.abi_version = 99;
    assert_eq!(
        unsafe {
            sidereon_find_tca_conjunctions_with_propagated_covariance_from_tles_v2(
                line1.as_ptr(),
                line2.as_ptr(),
                line1.as_ptr(),
                chaser.as_ptr(),
                window.start.0,
                window.start.1,
                window.end.0,
                window.end.1,
                &tca_opts,
                &bad_abi,
                ptr::null(),
                ptr::null_mut(),
                0,
                &mut written,
                &mut required,
            )
        },
        SidereonStatus::InvalidArgument
    );
    assert_eq!(
        unsafe { sidereon_last_engine_error_info(info.as_mut_ptr()) },
        SidereonStatus::Ok
    );
    assert_eq!(
        unsafe { info.assume_init() }.family,
        SidereonEngineErrorFamily::None
    );

    let mut bad_kind = pc_v2;
    bad_kind.process_noise.kind = 77;
    assert_eq!(
        unsafe {
            sidereon_find_tca_conjunctions_with_propagated_covariance_from_tles_v2(
                line1.as_ptr(),
                line2.as_ptr(),
                line1.as_ptr(),
                chaser.as_ptr(),
                window.start.0,
                window.start.1,
                window.end.0,
                window.end.1,
                &tca_opts,
                &bad_kind,
                ptr::null(),
                ptr::null_mut(),
                0,
                &mut written,
                &mut required,
            )
        },
        SidereonStatus::InvalidArgument
    );
}

#[test]
fn tca_pc_options_v2_independent_default_covariances_match_engine_bitwise() {
    let candidate = SidereonTcaCandidate {
        tca_time_jd_whole: 2_458_303.0,
        tca_time_jd_fraction: 0.309_691_02,
        tca_seconds_since_window_start: 0.0,
        miss_distance_km: 0.050,
        relative_position_km: [0.050, 0.0, 0.0],
        relative_velocity_km_s: [0.0, 7.5, 0.0],
    };
    let diag = |s: f64| [[s, 0.0, 0.0], [0.0, s, 0.0], [0.0, 0.0, s]];
    let nan_mat = [[f64::NAN; 3]; 3];

    let mut base_v2 = std::mem::MaybeUninit::<SidereonTcaPcOptionsV2>::uninit();
    assert_eq!(
        unsafe { sidereon_tca_pc_options_v2_init(base_v2.as_mut_ptr()) },
        SidereonStatus::Ok
    );
    let base_v2 = unsafe { base_v2.assume_init() };

    let cases = [
        (
            false,
            diag(0.01),
            true,
            nan_mat,
            diag(0.01),
            core_tca::DEFAULT_TCA_POSITION_COVARIANCE_KM2,
        ),
        (
            false,
            diag(100.0),
            true,
            nan_mat,
            diag(100.0),
            core_tca::DEFAULT_TCA_POSITION_COVARIANCE_KM2,
        ),
        (
            true,
            nan_mat,
            false,
            diag(0.01),
            core_tca::DEFAULT_TCA_POSITION_COVARIANCE_KM2,
            diag(0.01),
        ),
    ];
    let both_default = core_tca::tca_collision_probability(
        candidate.to_core(),
        core_tca::TcaPcOptions::with_default_covariance(0.010, PcMethod::FosterEqualArea),
    )
    .unwrap();
    for (def_p, mat_p, def_s, mat_s, exp_p, exp_s) in cases {
        let mut opts = base_v2;
        opts.hard_body_radius_km = 0.010;
        opts.method = SidereonPcMethod::FosterEqualArea as u32;
        opts.use_default_primary_covariance = def_p;
        opts.primary_covariance_km2 = mat_p;
        opts.use_default_secondary_covariance = def_s;
        opts.secondary_covariance_km2 = mat_s;

        let expected = core_tca::tca_collision_probability(
            candidate.to_core(),
            core_tca::TcaPcOptions::with_covariances(
                0.010,
                PcMethod::FosterEqualArea,
                exp_p,
                exp_s,
            ),
        )
        .unwrap();
        assert_ne!(
            expected.collision_probability.pc.to_bits(),
            both_default.collision_probability.pc.to_bits()
        );

        let mut conj = std::mem::MaybeUninit::<SidereonTcaConjunction>::uninit();
        assert_eq!(
            unsafe { sidereon_tca_collision_probability_v2(&candidate, &opts, conj.as_mut_ptr()) },
            SidereonStatus::Ok
        );
        let conj = unsafe { conj.assume_init() };
        assert_eq!(
            conj.collision_probability.pc.to_bits(),
            expected.collision_probability.pc.to_bits()
        );
        assert_eq!(
            conj.collision_probability.sigma_x_km.to_bits(),
            expected.collision_probability.sigma_x_km.to_bits()
        );
        assert_eq!(
            conj.collision_probability.sigma_z_km.to_bits(),
            expected.collision_probability.sigma_z_km.to_bits()
        );
    }

    let line1 = c"1 25544U 98067A   18184.80969102  .00001614  00000-0  31745-4 0  9993";
    let line2 = c"2 25544  51.6414 295.8524 0003435 262.6267 204.2868 15.54005638121106";
    let chaser = c"2 25544  51.6414 295.8524 0003435 262.6267 202.7868 15.64005638121100";
    let sat = Satellite::from_tle(line1.to_str().unwrap(), line2.to_str().unwrap()).unwrap();
    let window =
        core_tca::TcaWindow::from_start_and_duration_seconds(sat.epoch_jd(), 12_000.0).unwrap();
    let mut tca_opts = std::mem::MaybeUninit::<SidereonTcaFinderOptions>::uninit();
    assert_eq!(
        unsafe { sidereon_tca_finder_options_init(tca_opts.as_mut_ptr()) },
        SidereonStatus::Ok
    );
    let tca_opts = unsafe { tca_opts.assume_init() };

    let mut pc_opts = base_v2;
    pc_opts.hard_body_radius_km = 0.02;
    pc_opts.method = SidereonPcMethod::FosterEqualArea as u32;
    pc_opts.use_default_primary_covariance = false;
    pc_opts.primary_covariance_km2 = diag(0.05);
    pc_opts.use_default_secondary_covariance = true;
    pc_opts.secondary_covariance_km2 = nan_mat;

    let core_pc = core_tca::TcaPcOptions::with_covariances(
        0.02,
        PcMethod::FosterEqualArea,
        diag(0.05),
        core_tca::DEFAULT_TCA_POSITION_COVARIANCE_KM2,
    );
    let exp_conj = core_tca::find_tca_conjunctions_from_tles(
        core_tca::TcaTle::new(line1.to_str().unwrap(), line2.to_str().unwrap()),
        core_tca::TcaTle::new(line1.to_str().unwrap(), chaser.to_str().unwrap()),
        window.start,
        window.end,
        core_tca::TcaFinderOptions::default(),
        core_pc,
    )
    .unwrap();
    let (mut written, mut required) = (0usize, 0usize);
    let mut out = vec![
        SidereonTcaConjunction {
            candidate: SidereonTcaCandidate::ZERO,
            collision_probability: SidereonCollisionPc {
                pc: 0.0,
                miss_km: 0.0,
                relative_speed_km_s: 0.0,
                sigma_x_km: 0.0,
                sigma_z_km: 0.0,
            },
        };
        exp_conj.len().max(1)
    ];
    assert_eq!(
        unsafe {
            sidereon_find_tca_conjunctions_from_tles_v2(
                line1.as_ptr(),
                line2.as_ptr(),
                line1.as_ptr(),
                chaser.as_ptr(),
                window.start.0,
                window.start.1,
                window.end.0,
                window.end.1,
                &tca_opts,
                &pc_opts,
                out.as_mut_ptr(),
                out.len(),
                &mut written,
                &mut required,
            )
        },
        SidereonStatus::Ok
    );
    assert_eq!(written, exp_conj.len());
    for (got, exp) in out[..written].iter().zip(&exp_conj) {
        assert_eq!(
            got.collision_probability.pc.to_bits(),
            exp.collision_probability.pc.to_bits()
        );
    }

    let sec_pair = [SidereonTcaTlePair {
        line1: line1.as_ptr(),
        line2: chaser.as_ptr(),
    }];
    let exp_hits = core_tca::screen_tca_conjunctions_from_tle_catalog_serial(
        core_tca::TcaTle::new(line1.to_str().unwrap(), line2.to_str().unwrap()),
        &[core_tca::TcaTle::new(
            line1.to_str().unwrap(),
            chaser.to_str().unwrap(),
        )],
        window,
        30.0,
        core_tca::TcaFinderOptions::default(),
        core_pc,
    )
    .unwrap();
    let mut hits = vec![
        SidereonTcaScreeningConjunctionHit {
            secondary_index: 0,
            conjunction: SidereonTcaConjunction {
                candidate: SidereonTcaCandidate::ZERO,
                collision_probability: SidereonCollisionPc {
                    pc: 0.0,
                    miss_km: 0.0,
                    relative_speed_km_s: 0.0,
                    sigma_x_km: 0.0,
                    sigma_z_km: 0.0,
                },
            },
        };
        exp_hits.len().max(1)
    ];
    assert_eq!(
        unsafe {
            sidereon_screen_tca_conjunctions_from_tle_catalog_v2(
                line1.as_ptr(),
                line2.as_ptr(),
                sec_pair.as_ptr(),
                sec_pair.len(),
                window.start.0,
                window.start.1,
                window.end.0,
                window.end.1,
                30.0,
                &tca_opts,
                &pc_opts,
                hits.as_mut_ptr(),
                hits.len(),
                &mut written,
                &mut required,
            )
        },
        SidereonStatus::Ok
    );
    assert_eq!(written, exp_hits.len());
    for (got, exp) in hits[..written].iter().zip(&exp_hits) {
        assert_eq!(got.secondary_index, exp.secondary_index);
        assert_eq!(
            got.conjunction.collision_probability.pc.to_bits(),
            exp.conjunction.collision_probability.pc.to_bits()
        );
    }

    // Invalid ABI version rejected cleanly.
    let mut bad_abi = pc_opts;
    bad_abi.abi_version = 99;
    let mut conj = std::mem::MaybeUninit::<SidereonTcaConjunction>::uninit();
    assert_eq!(
        unsafe { sidereon_tca_collision_probability_v2(&candidate, &bad_abi, conj.as_mut_ptr()) },
        SidereonStatus::InvalidArgument
    );
}
