use super::*;
use crate::ephemeris_source::SourceArg;

// === Receiver velocity / clock drift ========================================

/// Observation value convention for a velocity solve.
#[repr(C)]
#[derive(Clone, Copy)]
pub enum SidereonVelocityObservable {
    /// Observation values are pseudorange rates in meters per second.
    RangeRate = 0,
    /// Observation values are Doppler shifts in hertz, converted with each
    /// observation's carrier_hz.
    Doppler = 1,
}

/// One satellite observation for the velocity solve.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonVelocityObservation {
    /// Null-terminated satellite token, for example G08.
    pub sat_id: *const c_char,
    /// Pseudorange rate in m/s, or Doppler in Hz, per the solve's observable.
    pub value: f64,
    /// Carrier frequency in hertz. Used only for Doppler observations.
    pub carrier_hz: f64,
    /// Satellite clock drift in seconds per second.
    pub sat_clock_drift_s_s: f64,
}

/// Options controlling the velocity solve. Initialize with
/// sidereon_velocity_options_init for engine defaults.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonVelocityOptions {
    /// Observation value convention. Stored as a uint32_t; use the
    /// SidereonVelocityObservable discriminants.
    pub observable: u32,
    /// Apply fixed-point light-time correction in the geometry substrate.
    pub light_time: bool,
    /// Apply Earth-rotation Sagnac correction in the geometry substrate.
    pub sagnac: bool,
}

/// A receiver velocity / clock-drift solution. Create with
/// sidereon_solve_velocity and release with sidereon_velocity_solution_free.
pub struct SidereonVelocitySolution {
    pub(crate) inner: VelocitySolution,
}

/// Low-level precise-positioning range-rate solve configuration. This is plain
/// C value data and therefore has value equality field by field. Initialize it
/// with sidereon_ppp_velocity_config_init.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonPppVelocityConfig {
    /// Minimum observation count; the engine always requires at least four.
    pub minimum_observations: usize,
    /// Whether robust Huber/MAD reweighting is enabled.
    pub has_robust: bool,
    /// Robust configuration, read only when has_robust is true.
    pub robust: SidereonPppVelocityRobustConfig,
}

/// Robust controls for the low-level precise-positioning velocity solve. This
/// is plain C value data and therefore has value equality field by field.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonPppVelocityRobustConfig {
    /// Huber tuning constant.
    pub huber_k: f64,
    /// Floor on the MAD residual scale, in meters per second.
    pub scale_floor_m_s: f64,
    /// Maximum total outer solves.
    pub max_outer: usize,
    /// Outer-loop state-step tolerance, in meters per second.
    pub outer_tol_m_s: f64,
}

/// Receiver state for low-level range-rate prediction. This is plain C value
/// data and therefore has value equality field by field.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonPppReceiverVelocityState {
    /// Receiver position, in meters.
    pub position_m: [f64; 3],
    /// Receiver velocity, in meters per second.
    pub velocity_m_s: [f64; 3],
    /// Receiver clock drift as a range-rate bias, in meters per second.
    pub clock_drift_m_s: f64,
}

/// One low-level satellite range-rate observation. This is plain C value data;
/// the satellite token is compared by pointed-to text when constructing core values.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonPppVelocityObservation {
    /// Null-terminated satellite token, for example G08.
    pub sat_id: *const c_char,
    /// Satellite position, in meters.
    pub satellite_position_m: [f64; 3],
    /// Satellite velocity, in meters per second.
    pub satellite_velocity_m_s: [f64; 3],
    /// Measured pseudorange rate, in meters per second.
    pub measured_range_rate_m_s: f64,
    /// One-sigma range-rate uncertainty, in meters per second.
    pub sigma_m_s: f64,
    /// Satellite clock drift as a range-rate bias, in meters per second.
    pub satellite_clock_drift_m_s: f64,
}

/// Predicted range-rate geometry. This is plain C value data and therefore has
/// value equality field by field.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonPppRangeRatePrediction {
    /// Unit line-of-sight vector from receiver to satellite.
    pub los_unit: [f64; 3],
    /// Predicted range rate, in meters per second.
    pub range_rate_m_s: f64,
}

/// Complete result of the low-level precise-positioning velocity solve. The
/// satellite arrays are copied through separate variable-length accessors.
pub struct SidereonPppVelocitySolution {
    inner: sidereon_core::precise_positioning::VelocitySolution,
}

/// Populate *out_options with the engine's default velocity solve options
/// (range-rate observable, light-time and Sagnac corrections on).
///
/// Safety: out_options must point to a SidereonVelocityOptions.
#[no_mangle]
pub unsafe extern "C" fn sidereon_velocity_options_init(
    out_options: *mut SidereonVelocityOptions,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_velocity_options_init",
        SidereonStatus::Panic,
        || {
            let out_options = c_try!(require_out(
                out_options,
                "sidereon_velocity_options_init",
                "out_options"
            ));
            let defaults = VelocitySolveOptions::default();
            *out_options = SidereonVelocityOptions {
                observable: match defaults.observable {
                    VelocityObservable::RangeRate => SidereonVelocityObservable::RangeRate,
                    VelocityObservable::Doppler => SidereonVelocityObservable::Doppler,
                } as u32,
                light_time: defaults.light_time,
                sagnac: defaults.sagnac,
            };
            SidereonStatus::Ok
        },
    )
}

/// Solve receiver ECEF velocity and clock drift from one epoch of range-rate or
/// Doppler observations against an SP3 product. On success writes a newly owned
/// handle to *out_solution; release it with sidereon_velocity_solution_free. The
/// numbers are exactly what the engine produces.
///
/// `receiver_ecef_m` is the known receiver ECEF/ITRF position (three doubles).
/// `options` may be NULL for the engine defaults. At least four usable
/// satellites are required.
///
/// Safety: sp3 must be a live handle from sidereon_sp3_load,
/// sidereon_sp3_load_exact, or sidereon_sp3_merge;
/// observations must point to count entries (each with a valid sat_id);
/// receiver_ecef_m must point to three readable doubles; options must be NULL or
/// point to a SidereonVelocityOptions; out_solution must point to storage for a
/// SidereonVelocitySolution*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_velocity(
    sp3: *const SidereonSp3,
    observations: *const SidereonVelocityObservation,
    count: usize,
    receiver_ecef_m: *const f64,
    t_rx_j2000_s: f64,
    options: *const SidereonVelocityOptions,
    out_solution: *mut *mut SidereonVelocitySolution,
) -> SidereonStatus {
    solve_velocity_impl(
        "sidereon_solve_velocity",
        SourceArg::Sp3(sp3),
        observations,
        count,
        receiver_ecef_m,
        t_rx_j2000_s,
        options,
        out_solution,
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) unsafe fn solve_velocity_impl(
    fn_name: &str,
    source: SourceArg,
    observations: *const SidereonVelocityObservation,
    count: usize,
    receiver_ecef_m: *const f64,
    t_rx_j2000_s: f64,
    options: *const SidereonVelocityOptions,
    out_solution: *mut *mut SidereonVelocitySolution,
) -> SidereonStatus {
    engine_error_operation_boundary(fn_name, SidereonStatus::Panic, || {
        let out_solution = c_try!(require_out(out_solution, fn_name, "out_solution"));
        *out_solution = ptr::null_mut();
        let source = c_try!(source.open(fn_name));
        let raw = c_try!(require_slice(observations, count, fn_name, "observations"));
        let receiver = c_try!(require_slice(
            receiver_ecef_m,
            3,
            fn_name,
            "receiver_ecef_m"
        ));
        let receiver_ecef_m = [receiver[0], receiver[1], receiver[2]];

        let core_options = if options.is_null() {
            VelocitySolveOptions::default()
        } else {
            let options = c_try!(require_ref(options, fn_name, "options"));
            VelocitySolveOptions::default()
                .with_observable(c_try!(velocity_observable_from_c(
                    fn_name,
                    "options.observable",
                    options.observable,
                )))
                .with_light_time(options.light_time)
                .with_sagnac(options.sagnac)
        };

        let mut parsed = Vec::with_capacity(raw.len());
        for obs in raw {
            let satellite_id = c_try!(parse_satellite_token(fn_name, obs.sat_id));
            parsed.push(VelocityObservation {
                satellite_id,
                value: obs.value,
                carrier_hz: obs.carrier_hz,
                sat_clock_drift_s_s: obs.sat_clock_drift_s_s,
            });
        }

        let inner = c_try!(c_try!(source.run(fn_name, |any| guard(
            fn_name,
            SidereonStatus::Solve,
            || {
                sidereon::solve_velocity(
                    any.observable(),
                    &parsed,
                    receiver_ecef_m,
                    t_rx_j2000_s,
                    core_options,
                )
            }
        ))));
        write_boxed_handle(out_solution, SidereonVelocitySolution { inner });
        SidereonStatus::Ok
    })
}

/// Copy the receiver ECEF velocity (meters per second) into out_xyz (three
/// doubles).
///
/// Safety: solution must be a live handle from sidereon_solve_velocity; out_xyz
/// must point to len writable doubles (len must be at least 3).
#[no_mangle]
pub unsafe extern "C" fn sidereon_velocity_solution_velocity(
    solution: *const SidereonVelocitySolution,
    out_xyz: *mut f64,
    len: usize,
) -> SidereonStatus {
    clear_outputs!([out_xyz => len.min(3)], [solution]);
    ffi_boundary(
        "sidereon_velocity_solution_velocity",
        SidereonStatus::Panic,
        || {
            c_try!(require_out(
                out_xyz,
                "sidereon_velocity_solution_velocity",
                "out_xyz"
            ));
            zero_f64_prefix(out_xyz, len, 3);
            let solution = c_try!(require_ref(
                solution,
                "sidereon_velocity_solution_velocity",
                "solution"
            ));
            c_try!(copy_exact_f64s(
                "sidereon_velocity_solution_velocity",
                "out_xyz",
                out_xyz,
                len,
                &solution.inner.velocity_m_s
            ));
            SidereonStatus::Ok
        },
    )
}

/// Write the receiver speed (meters per second) to *out_speed.
///
/// Safety: solution must be a live handle from sidereon_solve_velocity; out_speed
/// must point to a double.
#[no_mangle]
pub unsafe extern "C" fn sidereon_velocity_solution_speed(
    solution: *const SidereonVelocitySolution,
    out_speed: *mut f64,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_velocity_solution_speed",
        SidereonStatus::Panic,
        || {
            let out_speed = c_try!(require_out(
                out_speed,
                "sidereon_velocity_solution_speed",
                "out_speed"
            ));
            *out_speed = 0.0;
            let solution = c_try!(require_ref(
                solution,
                "sidereon_velocity_solution_speed",
                "solution"
            ));
            *out_speed = solution.inner.speed_m_s;
            SidereonStatus::Ok
        },
    )
}

/// Write the receiver clock drift (seconds per second) to *out_drift.
///
/// Safety: solution must be a live handle from sidereon_solve_velocity; out_drift
/// must point to a double.
#[no_mangle]
pub unsafe extern "C" fn sidereon_velocity_solution_clock_drift(
    solution: *const SidereonVelocitySolution,
    out_drift: *mut f64,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_velocity_solution_clock_drift",
        SidereonStatus::Panic,
        || {
            let out_drift = c_try!(require_out(
                out_drift,
                "sidereon_velocity_solution_clock_drift",
                "out_drift"
            ));
            *out_drift = 0.0;
            let solution = c_try!(require_ref(
                solution,
                "sidereon_velocity_solution_clock_drift",
                "solution"
            ));
            *out_drift = solution.inner.clock_drift_s_s;
            SidereonStatus::Ok
        },
    )
}

/// Copy the unit-variance 4x4 state covariance in row-major order. The state is
/// [vx, vy, vz, clock_drift], where velocity is ECEF meters per second and clock
/// drift is seconds per second.
///
/// Safety: solution must be a live handle from sidereon_solve_velocity or a
/// related velocity solve; out_m2 must point to len writable doubles and len
/// must be at least 16.
#[no_mangle]
pub unsafe extern "C" fn sidereon_velocity_solution_state_covariance(
    solution: *const SidereonVelocitySolution,
    out_m2: *mut f64,
    len: usize,
) -> SidereonStatus {
    clear_outputs!([out_m2 => len.min(16)], [solution]);
    ffi_boundary(
        "sidereon_velocity_solution_state_covariance",
        SidereonStatus::Panic,
        || {
            let solution = c_try!(require_ref(
                solution,
                "sidereon_velocity_solution_state_covariance",
                "solution"
            ));
            let values = flatten_velocity_covariance(solution.inner.state_covariance);
            c_try!(copy_exact_f64s(
                "sidereon_velocity_solution_state_covariance",
                "out_m2",
                out_m2,
                len,
                &values,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Write the number of satellites that contributed rows to *out_count.
///
/// Safety: solution must be a live handle from sidereon_solve_velocity; out_count
/// must point to a size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_velocity_solution_used_sat_count(
    solution: *const SidereonVelocitySolution,
    out_count: *mut usize,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_velocity_solution_used_sat_count",
        SidereonStatus::Panic,
        || {
            let out_count = c_try!(require_out(
                out_count,
                "sidereon_velocity_solution_used_sat_count",
                "out_count"
            ));
            *out_count = 0;
            let solution = c_try!(require_ref(
                solution,
                "sidereon_velocity_solution_used_sat_count",
                "solution"
            ));
            *out_count = solution.inner.used_sats.len();
            SidereonStatus::Ok
        },
    )
}

/// Copy the used-satellite tokens, in solve order. Uses the variable-length
/// output contract documented at the top of the header.
///
/// Safety: solution must be a live handle from sidereon_solve_velocity; out (when
/// non-NULL) must point to len writable tokens; out_written and out_required must
/// point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_velocity_solution_used_sat_ids(
    solution: *const SidereonVelocitySolution,
    out: *mut SidereonSatelliteToken,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [solution]);
    ffi_boundary(
        "sidereon_velocity_solution_used_sat_ids",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_velocity_solution_used_sat_ids",
                out_written,
                out_required
            ));
            let solution = c_try!(require_ref(
                solution,
                "sidereon_velocity_solution_used_sat_ids",
                "solution"
            ));
            let values: Vec<SidereonSatelliteToken> = solution
                .inner
                .used_sats
                .iter()
                .copied()
                .map(satellite_token)
                .collect();
            c_try!(copy_prefix_to_c(
                "sidereon_velocity_solution_used_sat_ids",
                "out",
                &values,
                out,
                len,
                out_written,
                out_required,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Copy the post-fit range-rate residuals (meters per second), in the same order
/// as sidereon_velocity_solution_used_sat_ids. Uses the variable-length output
/// contract documented at the top of the header.
///
/// Safety: solution must be a live handle from sidereon_solve_velocity; out (when
/// non-NULL) must point to len writable doubles; out_written and out_required
/// must point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_velocity_solution_residuals(
    solution: *const SidereonVelocitySolution,
    out: *mut f64,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [solution]);
    ffi_boundary(
        "sidereon_velocity_solution_residuals",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_velocity_solution_residuals",
                out_written,
                out_required
            ));
            let solution = c_try!(require_ref(
                solution,
                "sidereon_velocity_solution_residuals",
                "solution"
            ));
            let values: Vec<f64> = solution
                .inner
                .residuals_m_s
                .iter()
                .map(|(_, residual)| *residual)
                .collect();
            c_try!(copy_prefix_to_c(
                "sidereon_velocity_solution_residuals",
                "out",
                &values,
                out,
                len,
                out_written,
                out_required,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Release a velocity solution handle from sidereon_solve_velocity. Passing NULL
/// is a no-op.
///
/// Safety: solution must be NULL or a live handle from sidereon_solve_velocity
/// that has not already been freed.
#[no_mangle]
pub unsafe extern "C" fn sidereon_velocity_solution_free(solution: *mut SidereonVelocitySolution) {
    ffi_boundary("sidereon_velocity_solution_free", (), || {
        free_boxed(solution);
    });
}

fn flatten_velocity_covariance(matrix: [[f64; 4]; 4]) -> [f64; 16] {
    [
        matrix[0][0],
        matrix[0][1],
        matrix[0][2],
        matrix[0][3],
        matrix[1][0],
        matrix[1][1],
        matrix[1][2],
        matrix[1][3],
        matrix[2][0],
        matrix[2][1],
        matrix[2][2],
        matrix[2][3],
        matrix[3][0],
        matrix[3][1],
        matrix[3][2],
        matrix[3][3],
    ]
}

/// Solve receiver ECEF velocity and clock drift from one epoch of range-rate or
/// Doppler observations against a broadcast source. Mirror of
/// sidereon_solve_velocity for the broadcast (navigation message) source; it
/// produces the same SidereonVelocitySolution handle, so the
/// sidereon_velocity_solution_* accessors and sidereon_velocity_solution_free
/// apply unchanged. Delegates to sidereon::solve_velocity.
///
/// Safety: broadcast must be a live handle from
/// sidereon_broadcast_ephemeris_parse_nav; observations must point to count
/// entries (each with a valid sat_id); receiver_ecef_m must point to three
/// readable doubles; options must be NULL or point to a SidereonVelocityOptions;
/// out_solution must point to storage for a SidereonVelocitySolution*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_velocity_broadcast(
    broadcast: *const SidereonBroadcastEphemeris,
    observations: *const SidereonVelocityObservation,
    count: usize,
    receiver_ecef_m: *const f64,
    t_rx_j2000_s: f64,
    options: *const SidereonVelocityOptions,
    out_solution: *mut *mut SidereonVelocitySolution,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_solve_velocity_broadcast";
    engine_error_operation_boundary(FN_NAME, SidereonStatus::Panic, || {
        let out_solution = c_try!(require_out(out_solution, FN_NAME, "out_solution"));
        *out_solution = ptr::null_mut();
        let broadcast = c_try!(require_ref(broadcast, FN_NAME, "broadcast"));
        let raw = c_try!(require_slice(observations, count, FN_NAME, "observations"));
        let receiver = c_try!(require_slice(
            receiver_ecef_m,
            3,
            FN_NAME,
            "receiver_ecef_m"
        ));
        let receiver_ecef_m = [receiver[0], receiver[1], receiver[2]];

        let core_options = if options.is_null() {
            VelocitySolveOptions::default()
        } else {
            let options = c_try!(require_ref(options, FN_NAME, "options"));
            VelocitySolveOptions::default()
                .with_observable(c_try!(velocity_observable_from_c(
                    FN_NAME,
                    "options.observable",
                    options.observable,
                )))
                .with_light_time(options.light_time)
                .with_sagnac(options.sagnac)
        };

        let mut parsed = Vec::with_capacity(raw.len());
        for obs in raw {
            let satellite_id = c_try!(parse_satellite_token(FN_NAME, obs.sat_id));
            parsed.push(VelocityObservation {
                satellite_id,
                value: obs.value,
                carrier_hz: obs.carrier_hz,
                sat_clock_drift_s_s: obs.sat_clock_drift_s_s,
            });
        }

        let inner = c_try!(guard(FN_NAME, SidereonStatus::Solve, || {
            sidereon::solve_velocity(
                broadcast.inner.as_ref(),
                &parsed,
                receiver_ecef_m,
                t_rx_j2000_s,
                core_options,
            )
        }));
        write_boxed_handle(out_solution, SidereonVelocitySolution { inner });
        SidereonStatus::Ok
    })
}

/// Initialize low-level precise-positioning velocity configuration with engine defaults.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_velocity_config_init(
    out_config: *mut SidereonPppVelocityConfig,
) -> SidereonStatus {
    const FN: &str = "sidereon_ppp_velocity_config_init";
    engine_error_operation_boundary(FN, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_config, FN, "out_config"));
        let config = sidereon_core::precise_positioning::VelocityConfig::default();
        let robust = sidereon_core::precise_positioning::VelocityRobustConfig::default();
        *out = SidereonPppVelocityConfig {
            minimum_observations: config.minimum_observations,
            has_robust: false,
            robust: SidereonPppVelocityRobustConfig {
                huber_k: robust.huber_k,
                scale_floor_m_s: robust.scale_floor_m_s,
                max_outer: robust.max_outer,
                outer_tol_m_s: robust.outer_tol_m_s,
            },
        };
        SidereonStatus::Ok
    })
}

/// Initialize robust low-level velocity controls with engine defaults.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_velocity_robust_config_init(
    out_config: *mut SidereonPppVelocityRobustConfig,
) -> SidereonStatus {
    const FN: &str = "sidereon_ppp_velocity_robust_config_init";
    ffi_boundary(FN, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_config, FN, "out_config"));
        let robust = sidereon_core::precise_positioning::VelocityRobustConfig::default();
        *out = SidereonPppVelocityRobustConfig {
            huber_k: robust.huber_k,
            scale_floor_m_s: robust.scale_floor_m_s,
            max_outer: robust.max_outer,
            outer_tol_m_s: robust.outer_tol_m_s,
        };
        SidereonStatus::Ok
    })
}

fn ppp_velocity_config_from_c(
    value: &SidereonPppVelocityConfig,
) -> sidereon_core::precise_positioning::VelocityConfig {
    let robust = value.has_robust.then(|| {
        let mut robust = sidereon_core::precise_positioning::VelocityRobustConfig::default();
        robust.huber_k = value.robust.huber_k;
        robust.scale_floor_m_s = value.robust.scale_floor_m_s;
        robust.max_outer = value.robust.max_outer;
        robust.outer_tol_m_s = value.robust.outer_tol_m_s;
        robust
    });
    let mut config = sidereon_core::precise_positioning::VelocityConfig::default();
    config.minimum_observations = value.minimum_observations;
    config.robust = robust;
    config
}

unsafe fn ppp_velocity_reject_equal_overlap<L, R>(
    fn_name: &str,
    left: *const L,
    right: *const R,
    out_equal: *mut bool,
) -> Result<(), SidereonStatus> {
    reject_output_overlaps_handle(fn_name, out_equal, "out_equal", left, "left")?;
    reject_output_overlaps_handle(fn_name, out_equal, "out_equal", right, "right")?;
    Ok(())
}

/// Compare low-level velocity configurations by complete core value.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_velocity_config_equal(
    left: *const SidereonPppVelocityConfig,
    right: *const SidereonPppVelocityConfig,
    out_equal: *mut bool,
) -> SidereonStatus {
    const FN: &str = "sidereon_ppp_velocity_config_equal";
    ffi_boundary(FN, SidereonStatus::Panic, || {
        c_try!(ppp_velocity_reject_equal_overlap(
            FN, left, right, out_equal
        ));
        let out = c_try!(require_out(out_equal, FN, "out_equal"));
        *out = false;
        let left = c_try!(require_ref(left, FN, "left"));
        let right = c_try!(require_ref(right, FN, "right"));
        *out = ppp_velocity_config_from_c(left) == ppp_velocity_config_from_c(right);
        SidereonStatus::Ok
    })
}

/// Compare robust velocity controls by complete core value.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_velocity_robust_config_equal(
    left: *const SidereonPppVelocityRobustConfig,
    right: *const SidereonPppVelocityRobustConfig,
    out_equal: *mut bool,
) -> SidereonStatus {
    const FN: &str = "sidereon_ppp_velocity_robust_config_equal";
    ffi_boundary(FN, SidereonStatus::Panic, || {
        c_try!(ppp_velocity_reject_equal_overlap(
            FN, left, right, out_equal
        ));
        let out = c_try!(require_out(out_equal, FN, "out_equal"));
        *out = false;
        let left = c_try!(require_ref(left, FN, "left"));
        let right = c_try!(require_ref(right, FN, "right"));
        *out = left.huber_k == right.huber_k
            && left.scale_floor_m_s == right.scale_floor_m_s
            && left.max_outer == right.max_outer
            && left.outer_tol_m_s == right.outer_tol_m_s;
        SidereonStatus::Ok
    })
}

/// Construct a stationary receiver state at position_m.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_receiver_velocity_state_stationary_at(
    position_m: *const f64,
    out_state: *mut SidereonPppReceiverVelocityState,
) -> SidereonStatus {
    const FN: &str = "sidereon_ppp_receiver_velocity_state_stationary_at";
    clear_outputs!([out_state], [position_m => 3]);
    ffi_boundary(FN, SidereonStatus::Panic, || {
        let position = c_try!(require_slice(position_m, 3, FN, "position_m"));
        let out = c_try!(require_out(out_state, FN, "out_state"));
        let state = sidereon_core::precise_positioning::ReceiverVelocityState::stationary_at([
            position[0],
            position[1],
            position[2],
        ]);
        *out = SidereonPppReceiverVelocityState {
            position_m: state.position_m,
            velocity_m_s: state.velocity_m_s,
            clock_drift_m_s: state.clock_drift_m_s,
        };
        SidereonStatus::Ok
    })
}

/// Compare receiver velocity states by complete core value.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_receiver_velocity_state_equal(
    left: *const SidereonPppReceiverVelocityState,
    right: *const SidereonPppReceiverVelocityState,
    out_equal: *mut bool,
) -> SidereonStatus {
    const FN: &str = "sidereon_ppp_receiver_velocity_state_equal";
    ffi_boundary(FN, SidereonStatus::Panic, || {
        c_try!(ppp_velocity_reject_equal_overlap(
            FN, left, right, out_equal
        ));
        let out = c_try!(require_out(out_equal, FN, "out_equal"));
        *out = false;
        let left = c_try!(require_ref(left, FN, "left"));
        let right = c_try!(require_ref(right, FN, "right"));
        let convert = |value: &SidereonPppReceiverVelocityState| {
            sidereon_core::precise_positioning::ReceiverVelocityState {
                position_m: value.position_m,
                velocity_m_s: value.velocity_m_s,
                clock_drift_m_s: value.clock_drift_m_s,
            }
        };
        *out = convert(left) == convert(right);
        SidereonStatus::Ok
    })
}

unsafe fn ppp_velocity_observation_from_c(
    fn_name: &str,
    value: &SidereonPppVelocityObservation,
) -> Result<sidereon_core::precise_positioning::VelocityObservation, SidereonStatus> {
    Ok(sidereon_core::precise_positioning::VelocityObservation {
        sat: parse_satellite_token(fn_name, value.sat_id)?,
        satellite_position_m: value.satellite_position_m,
        satellite_velocity_m_s: value.satellite_velocity_m_s,
        measured_range_rate_m_s: value.measured_range_rate_m_s,
        sigma_m_s: value.sigma_m_s,
        satellite_clock_drift_m_s: value.satellite_clock_drift_m_s,
    })
}

/// Compare low-level velocity observations by complete core value.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_velocity_observation_equal(
    left: *const SidereonPppVelocityObservation,
    right: *const SidereonPppVelocityObservation,
    out_equal: *mut bool,
) -> SidereonStatus {
    const FN: &str = "sidereon_ppp_velocity_observation_equal";
    ffi_boundary(FN, SidereonStatus::Panic, || {
        c_try!(ppp_velocity_reject_equal_overlap(
            FN, left, right, out_equal
        ));
        let out = c_try!(require_out(out_equal, FN, "out_equal"));
        *out = false;
        let left = c_try!(require_ref(left, FN, "left"));
        let right = c_try!(require_ref(right, FN, "right"));
        *out = c_try!(ppp_velocity_observation_from_c(FN, left))
            == c_try!(ppp_velocity_observation_from_c(FN, right));
        SidereonStatus::Ok
    })
}

/// Predict range rate for one low-level observation. Coincident or non-finite
/// geometry is refused with InvalidArgument.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_predict_range_rate_m_s(
    observation: *const SidereonPppVelocityObservation,
    receiver: *const SidereonPppReceiverVelocityState,
    out_prediction: *mut SidereonPppRangeRatePrediction,
) -> SidereonStatus {
    const FN: &str = "sidereon_ppp_predict_range_rate_m_s";
    ffi_boundary(FN, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_prediction, FN, "out_prediction"));
        *out = SidereonPppRangeRatePrediction {
            los_unit: [0.0; 3],
            range_rate_m_s: 0.0,
        };
        let observation = c_try!(require_ref(observation, FN, "observation"));
        let observation = c_try!(ppp_velocity_observation_from_c(FN, observation));
        let receiver = c_try!(require_ref(receiver, FN, "receiver"));
        let receiver = sidereon_core::precise_positioning::ReceiverVelocityState {
            position_m: receiver.position_m,
            velocity_m_s: receiver.velocity_m_s,
            clock_drift_m_s: receiver.clock_drift_m_s,
        };
        let Some(prediction) =
            sidereon_core::precise_positioning::predict_range_rate_m_s(&observation, receiver)
        else {
            set_last_error(format!(
                "{FN}: receiver and satellite geometry must be finite and non-coincident"
            ));
            return SidereonStatus::InvalidArgument;
        };
        *out = SidereonPppRangeRatePrediction {
            los_unit: prediction.los_unit,
            range_rate_m_s: prediction.range_rate_m_s,
        };
        SidereonStatus::Ok
    })
}

/// Compare range-rate predictions by complete core value.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_range_rate_prediction_equal(
    left: *const SidereonPppRangeRatePrediction,
    right: *const SidereonPppRangeRatePrediction,
    out_equal: *mut bool,
) -> SidereonStatus {
    const FN: &str = "sidereon_ppp_range_rate_prediction_equal";
    ffi_boundary(FN, SidereonStatus::Panic, || {
        c_try!(ppp_velocity_reject_equal_overlap(
            FN, left, right, out_equal
        ));
        let out = c_try!(require_out(out_equal, FN, "out_equal"));
        *out = false;
        let left = c_try!(require_ref(left, FN, "left"));
        let right = c_try!(require_ref(right, FN, "right"));
        let convert = |value: &SidereonPppRangeRatePrediction| {
            sidereon_core::precise_positioning::RangeRatePrediction {
                los_unit: value.los_unit,
                range_rate_m_s: value.range_rate_m_s,
            }
        };
        *out = convert(left) == convert(right);
        SidereonStatus::Ok
    })
}

/// Solve receiver velocity and range-rate clock drift from precomputed satellite states.
/// An input the solve refuses, such as a satellite that is there twice or a sigma
/// that is not positive, gives SIDEREON_STATUS_INVALID_ARGUMENT; too few
/// observations and a singular geometry give SIDEREON_STATUS_SOLVE.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_solve_velocity_least_squares(
    observations: *const SidereonPppVelocityObservation,
    count: usize,
    receiver_position_m: *const f64,
    config: *const SidereonPppVelocityConfig,
    out_solution: *mut *mut SidereonPppVelocitySolution,
) -> SidereonStatus {
    use sidereon_core::precise_positioning::VelocitySolveError;

    const FN: &str = "sidereon_ppp_solve_velocity_least_squares";
    engine_error_operation_boundary(FN, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_solution, FN, "out_solution"));
        *out = ptr::null_mut();
        let rows = c_try!(require_slice(observations, count, FN, "observations"));
        let position = c_try!(require_slice(
            receiver_position_m,
            3,
            FN,
            "receiver_position_m"
        ));
        let config = c_try!(require_ref(config, FN, "config"));
        let mut parsed = Vec::with_capacity(rows.len());
        for row in rows {
            parsed.push(c_try!(ppp_velocity_observation_from_c(FN, row)));
        }
        let core_config = ppp_velocity_config_from_c(config);
        let result = sidereon_core::precise_positioning::solve_velocity(
            &parsed,
            [position[0], position[1], position[2]],
            core_config,
        );
        match result {
            Ok(inner) => write_boxed_handle(out, SidereonPppVelocitySolution { inner }),
            Err(error) => {
                crate::engine_error::record_engine_error(
                    crate::engine_error::SidereonEngineErrorFamily::PppVelocity,
                    FN,
                    crate::engine_error::ppp_velocity_solve_error_value(&error),
                );
                set_last_error(format!("{FN}: {error}"));
                return match error {
                    VelocitySolveError::InvalidInput { .. } => SidereonStatus::InvalidArgument,
                    VelocitySolveError::TooFewObservations { .. }
                    | VelocitySolveError::SingularGeometry => SidereonStatus::Solve,
                };
            }
        }
        SidereonStatus::Ok
    })
}

/// Copy scalar and vector results from a low-level precise-positioning velocity solution.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_velocity_solution_values(
    solution: *const SidereonPppVelocitySolution,
    out_velocity_m_s: *mut f64,
    out_clock_drift_m_s: *mut f64,
    out_residual_rms_m_s: *mut f64,
    out_robust_iterations: *mut usize,
    out_has_robust_scale: *mut bool,
    out_robust_scale_m_s: *mut f64,
) -> SidereonStatus {
    const FN: &str = "sidereon_ppp_velocity_solution_values";
    clear_outputs!(
        [
            out_velocity_m_s => 3, out_clock_drift_m_s, out_residual_rms_m_s,
            out_robust_iterations, out_has_robust_scale, out_robust_scale_m_s
        ],
        [solution]
    );
    ffi_boundary(FN, SidereonStatus::Panic, || {
        c_try!(reject_output_overlaps_handle(
            FN,
            out_velocity_m_s,
            "out_velocity_m_s",
            solution,
            "solution"
        ));
        c_try!(reject_output_overlaps_handle(
            FN,
            out_clock_drift_m_s,
            "out_clock_drift_m_s",
            solution,
            "solution"
        ));
        c_try!(reject_output_overlaps_handle(
            FN,
            out_residual_rms_m_s,
            "out_residual_rms_m_s",
            solution,
            "solution"
        ));
        c_try!(reject_output_overlaps_handle(
            FN,
            out_robust_iterations,
            "out_robust_iterations",
            solution,
            "solution"
        ));
        c_try!(reject_output_overlaps_handle(
            FN,
            out_has_robust_scale,
            "out_has_robust_scale",
            solution,
            "solution"
        ));
        c_try!(reject_output_overlaps_handle(
            FN,
            out_robust_scale_m_s,
            "out_robust_scale_m_s",
            solution,
            "solution"
        ));
        c_try!(require_out(out_velocity_m_s, FN, "out_velocity_m_s"));
        let velocity = slice::from_raw_parts_mut(out_velocity_m_s, 3);
        velocity.fill(0.0);
        let clock = c_try!(require_out(out_clock_drift_m_s, FN, "out_clock_drift_m_s"));
        *clock = 0.0;
        let rms = c_try!(require_out(
            out_residual_rms_m_s,
            FN,
            "out_residual_rms_m_s"
        ));
        *rms = 0.0;
        let iterations = c_try!(require_out(
            out_robust_iterations,
            FN,
            "out_robust_iterations"
        ));
        *iterations = 0;
        let has_scale = c_try!(require_out(
            out_has_robust_scale,
            FN,
            "out_has_robust_scale"
        ));
        *has_scale = false;
        let scale = c_try!(require_out(
            out_robust_scale_m_s,
            FN,
            "out_robust_scale_m_s"
        ));
        *scale = 0.0;
        let solution = c_try!(require_ref(solution, FN, "solution"));
        velocity.copy_from_slice(&solution.inner.velocity_m_s);
        *clock = solution.inner.clock_drift_m_s;
        *rms = solution.inner.residual_rms_m_s;
        *iterations = solution.inner.robust_iterations;
        *has_scale = solution.inner.robust_scale_m_s.is_some();
        *scale = solution.inner.robust_scale_m_s.unwrap_or(0.0);
        SidereonStatus::Ok
    })
}

/// Compare two low-level precise-positioning velocity solutions by core value.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_velocity_solution_equal(
    left: *const SidereonPppVelocitySolution,
    right: *const SidereonPppVelocitySolution,
    out_equal: *mut bool,
) -> SidereonStatus {
    const FN: &str = "sidereon_ppp_velocity_solution_equal";
    ffi_boundary(FN, SidereonStatus::Panic, || {
        c_try!(ppp_velocity_reject_equal_overlap(
            FN, left, right, out_equal
        ));
        let out = c_try!(require_out(out_equal, FN, "out_equal"));
        *out = false;
        let left = c_try!(require_ref(left, FN, "left"));
        let right = c_try!(require_ref(right, FN, "right"));
        *out = left.inner == right.inner;
        SidereonStatus::Ok
    })
}

unsafe fn ppp_velocity_solution_satellites(
    fn_name: &str,
    values: &[GnssSatelliteId],
    out: *mut SidereonSatelliteToken,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    c_try!(init_copy_counts(fn_name, out_written, out_required));
    let values: Vec<_> = values.iter().copied().map(satellite_token).collect();
    c_try!(copy_prefix_to_c(
        fn_name,
        "out",
        &values,
        out,
        len,
        out_written,
        out_required
    ));
    SidereonStatus::Ok
}

/// Copy satellites retained by the low-level velocity solve.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_velocity_solution_used_sats(
    solution: *const SidereonPppVelocitySolution,
    out: *mut SidereonSatelliteToken,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const FN: &str = "sidereon_ppp_velocity_solution_used_sats";
    clear_outputs!([out_written, out_required; out => len], [solution]);
    ffi_boundary(FN, SidereonStatus::Panic, || {
        c_try!(reject_output_overlaps_handle(
            FN, out, "out", solution, "solution"
        ));
        c_try!(reject_output_overlaps_handle(
            FN,
            out_written,
            "out_written",
            solution,
            "solution"
        ));
        c_try!(reject_output_overlaps_handle(
            FN,
            out_required,
            "out_required",
            solution,
            "solution"
        ));
        let solution = c_try!(require_ref(solution, FN, "solution"));
        ppp_velocity_solution_satellites(
            FN,
            &solution.inner.used_sats,
            out,
            len,
            out_written,
            out_required,
        )
    })
}

/// Copy satellites downweighted by robust low-level velocity solving.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_velocity_solution_downweighted_sats(
    solution: *const SidereonPppVelocitySolution,
    out: *mut SidereonSatelliteToken,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const FN: &str = "sidereon_ppp_velocity_solution_downweighted_sats";
    clear_outputs!([out_written, out_required; out => len], [solution]);
    ffi_boundary(FN, SidereonStatus::Panic, || {
        c_try!(reject_output_overlaps_handle(
            FN, out, "out", solution, "solution"
        ));
        c_try!(reject_output_overlaps_handle(
            FN,
            out_written,
            "out_written",
            solution,
            "solution"
        ));
        c_try!(reject_output_overlaps_handle(
            FN,
            out_required,
            "out_required",
            solution,
            "solution"
        ));
        let solution = c_try!(require_ref(solution, FN, "solution"));
        ppp_velocity_solution_satellites(
            FN,
            &solution.inner.downweighted_sats,
            out,
            len,
            out_written,
            out_required,
        )
    })
}

/// Release a low-level precise-positioning velocity solution. NULL is a no-op.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_velocity_solution_free(
    solution: *mut SidereonPppVelocitySolution,
) {
    ffi_boundary("sidereon_ppp_velocity_solution_free", (), || {
        if !solution.is_null() {
            drop(Box::from_raw(solution));
        }
    });
}

// ===========================================================================
// Reduced-orbit (compact mean-element) fit / evaluation / drift. Delegates to
// sidereon_core::orbit::{fit_with_model, position, position_velocity, drift}.

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    const T_RX_J2000_S: f64 = 646_272_000.0;
    const RECEIVER: [f64; 3] = [4_500_000.0, 500_000.0, 4_500_000.0];
    const V_TRUE: [f64; 3] = [12.0, -7.0, 3.0];
    const DRIFT_TRUE: f64 = 1.0e-9;

    fn fixture_sp3() -> Sp3 {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/sp3/GRG0MGXFIN_20201760000_01D_15M_ORB.SP3");
        let bytes = fs::read(path).expect("read SP3 fixture");
        Sp3::parse(&bytes).expect("parse SP3")
    }

    fn visible_gps(sp3: &Sp3) -> Vec<GnssSatelliteId> {
        let mut planning = PredictOptions::default();
        planning.light_time = false;
        sp3.satellites()
            .iter()
            .copied()
            .filter(|sat| sat.system == GnssSystem::Gps)
            .filter(|sat| {
                observables_predict(sp3, *sat, RECEIVER, T_RX_J2000_S, planning)
                    .map(|obs| obs.elevation_deg >= 5.0)
                    .unwrap_or(false)
            })
            .collect()
    }

    fn synth_range_rate(sp3: &Sp3, sat: GnssSatelliteId) -> f64 {
        let obs = observables_predict(sp3, sat, RECEIVER, T_RX_J2000_S, PredictOptions::default())
            .expect("predict synthetic observation");
        let receiver_projection =
            obs.los_unit[0] * V_TRUE[0] + obs.los_unit[1] * V_TRUE[1] + obs.los_unit[2] * V_TRUE[2];
        obs.range_rate_m_s - receiver_projection + sidereon_core::constants::C_M_S * DRIFT_TRUE
    }

    fn assert_same_bits(got: f64, want: f64) {
        assert_eq!(got.to_bits(), want.to_bits(), "got {got:e}, want {want:e}");
    }

    #[test]
    fn doppler_velocity_covariance_matches_core_reference() {
        let sp3 = fixture_sp3();
        let sats = visible_gps(&sp3);
        assert!(sats.len() >= 4);
        let core_observations = sats
            .iter()
            .copied()
            .map(|sat| {
                let range_rate = synth_range_rate(&sp3, sat);
                VelocityObservation {
                    satellite_id: sat,
                    value: sidereon_core::velocity::range_rate_to_doppler(
                        range_rate,
                        sidereon_core::constants::F_L1_HZ,
                    )
                    .expect("range-rate to Doppler"),
                    carrier_hz: sidereon_core::constants::F_L1_HZ,
                    sat_clock_drift_s_s: 0.0,
                }
            })
            .collect::<Vec<_>>();
        let mut solve_opts = VelocitySolveOptions::default();
        solve_opts.observable = VelocityObservable::Doppler;
        // The options the C call below passes.
        solve_opts.light_time = true;
        solve_opts.sagnac = true;
        let expected = sidereon_core::velocity::solve(
            &sp3,
            &core_observations,
            RECEIVER,
            T_RX_J2000_S,
            solve_opts,
        )
        .expect("core velocity solve");

        let sat_tokens = core_observations
            .iter()
            .map(|obs| CString::new(obs.satellite_id.to_string()).expect("sat token"))
            .collect::<Vec<_>>();
        let c_observations = core_observations
            .iter()
            .zip(&sat_tokens)
            .map(|(obs, token)| SidereonVelocityObservation {
                sat_id: token.as_ptr(),
                value: obs.value,
                carrier_hz: obs.carrier_hz,
                sat_clock_drift_s_s: obs.sat_clock_drift_s_s,
            })
            .collect::<Vec<_>>();
        let sp3_handle = SidereonSp3::new(sp3);
        let options = SidereonVelocityOptions {
            observable: SidereonVelocityObservable::Doppler as u32,
            light_time: true,
            sagnac: true,
        };
        let mut solution = ptr::null_mut();
        let status = unsafe {
            sidereon_solve_velocity(
                &sp3_handle,
                c_observations.as_ptr(),
                c_observations.len(),
                RECEIVER.as_ptr(),
                T_RX_J2000_S,
                &options,
                &mut solution,
            )
        };
        assert_eq!(status, SidereonStatus::Ok);
        assert!(!solution.is_null());

        let mut velocity = [0.0; 3];
        let status =
            unsafe { sidereon_velocity_solution_velocity(solution, velocity.as_mut_ptr(), 3) };
        assert_eq!(status, SidereonStatus::Ok);
        for (got, want) in velocity.iter().zip(expected.velocity_m_s) {
            assert_same_bits(*got, want);
        }

        let mut drift = 0.0;
        let status = unsafe { sidereon_velocity_solution_clock_drift(solution, &mut drift) };
        assert_eq!(status, SidereonStatus::Ok);
        assert_same_bits(drift, expected.clock_drift_s_s);

        let mut covariance = [0.0; 16];
        let status = unsafe {
            sidereon_velocity_solution_state_covariance(solution, covariance.as_mut_ptr(), 16)
        };
        assert_eq!(status, SidereonStatus::Ok);
        let expected_covariance = flatten_velocity_covariance(expected.state_covariance);
        for (got, want) in covariance.iter().zip(expected_covariance) {
            assert_same_bits(*got, want);
        }

        unsafe { sidereon_velocity_solution_free(solution) };
    }

    #[test]
    fn test_velocity_public_refusal_and_early_null_controls() {
        use crate::engine_error::{
            clear_engine_error, sidereon_last_engine_error_info,
            sidereon_last_engine_error_payload, snapshot_engine_error_for_test,
            SidereonEngineErrorFamily, SidereonEngineErrorInfo,
        };
        use serde_json::Value;

        clear_engine_error();
        let sp3 = fixture_sp3();
        let sp3_handle = SidereonSp3::new(sp3);
        let options = SidereonVelocityOptions {
            observable: SidereonVelocityObservable::Doppler as u32,
            light_time: true,
            sagnac: true,
        };

        // 1. Refusal: empty observations triggers VelocityError::NoObservations
        let mut solution = ptr::null_mut();
        let status = unsafe {
            sidereon_solve_velocity(
                &sp3_handle,
                ptr::null(),
                0,
                RECEIVER.as_ptr(),
                T_RX_J2000_S,
                &options,
                &mut solution,
            )
        };
        assert_eq!(status, SidereonStatus::Solve);
        assert!(solution.is_null());

        let mut info = SidereonEngineErrorInfo {
            family: SidereonEngineErrorFamily::None,
            payload_len: 0,
        };
        assert_eq!(
            unsafe { sidereon_last_engine_error_info(&mut info) },
            SidereonStatus::Ok
        );
        assert_eq!(info.family, SidereonEngineErrorFamily::Facade);
        assert!(info.payload_len > 0);

        let mut buf = vec![0u8; info.payload_len];
        let mut written = 0;
        let mut required = 0;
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
        assert_eq!(written, info.payload_len);
        let payload: Value = serde_json::from_slice(&buf).expect("valid JSON payload");
        assert_eq!(payload["schema_version"], 1);
        assert_eq!(payload["family"], "facade");
        assert_eq!(payload["operation"], "sidereon_solve_velocity");
        assert_eq!(payload["error"]["kind"], "velocity");
        assert_eq!(
            payload["error"]["fields"]["cause"]["kind"],
            "no_observations"
        );

        let mut legacy_buf = vec![0 as c_char; 256];
        let needed = unsafe {
            crate::sidereon_last_error_message(legacy_buf.as_mut_ptr(), legacy_buf.len())
        };
        assert!(needed > 0);

        // 2. Early-null check: null out_solution clears TLS
        let status = unsafe {
            sidereon_solve_velocity(
                &sp3_handle,
                ptr::null(),
                0,
                RECEIVER.as_ptr(),
                T_RX_J2000_S,
                &options,
                ptr::null_mut(),
            )
        };
        assert_eq!(status, SidereonStatus::NullPointer);
        assert_eq!(
            unsafe { sidereon_last_engine_error_info(&mut info) },
            SidereonStatus::Ok
        );
        assert_eq!(info.family, SidereonEngineErrorFamily::None);
        assert_eq!(info.payload_len, 0);

        // Build the same real synthetic Doppler observations used by the
        // covariance parity test and use a successful public solve to reset a
        // genuinely populated engine-error slot.
        let sats = visible_gps(&sp3_handle.inner);
        assert!(sats.len() >= 4);
        let core_observations = sats
            .iter()
            .copied()
            .map(|sat| {
                let range_rate = synth_range_rate(&sp3_handle.inner, sat);
                VelocityObservation {
                    satellite_id: sat,
                    value: sidereon_core::velocity::range_rate_to_doppler(
                        range_rate,
                        sidereon_core::constants::F_L1_HZ,
                    )
                    .expect("range-rate to Doppler"),
                    carrier_hz: sidereon_core::constants::F_L1_HZ,
                    sat_clock_drift_s_s: 0.0,
                }
            })
            .collect::<Vec<_>>();
        let sat_tokens = core_observations
            .iter()
            .map(|obs| CString::new(obs.satellite_id.to_string()).expect("sat token"))
            .collect::<Vec<_>>();
        let c_observations = core_observations
            .iter()
            .zip(&sat_tokens)
            .map(|(obs, token)| SidereonVelocityObservation {
                sat_id: token.as_ptr(),
                value: obs.value,
                carrier_hz: obs.carrier_hz,
                sat_clock_drift_s_s: obs.sat_clock_drift_s_s,
            })
            .collect::<Vec<_>>();

        let mut seed_solution = ptr::null_mut();
        let status = unsafe {
            sidereon_solve_velocity(
                &sp3_handle,
                ptr::null(),
                0,
                RECEIVER.as_ptr(),
                T_RX_J2000_S,
                &options,
                &mut seed_solution,
            )
        };
        assert_eq!(status, SidereonStatus::Solve);
        assert!(seed_solution.is_null());
        let (success_seed_info, success_seed_payload) =
            snapshot_engine_error_for_test().expect("real refusal before successful solve");
        assert_eq!(success_seed_info.family, SidereonEngineErrorFamily::Facade);
        assert!(!success_seed_payload.is_empty());

        let mut live_solution = ptr::null_mut();
        let status = unsafe {
            sidereon_solve_velocity(
                &sp3_handle,
                c_observations.as_ptr(),
                c_observations.len(),
                RECEIVER.as_ptr(),
                T_RX_J2000_S,
                &options,
                &mut live_solution,
            )
        };
        assert_eq!(status, SidereonStatus::Ok);
        assert!(!live_solution.is_null());
        assert!(snapshot_engine_error_for_test().is_none());

        // Record a fresh refusal while retaining the live solution handle.
        let mut refused_again = ptr::null_mut();
        let status = unsafe {
            sidereon_solve_velocity(
                &sp3_handle,
                ptr::null(),
                0,
                RECEIVER.as_ptr(),
                T_RX_J2000_S,
                &options,
                &mut refused_again,
            )
        };
        assert_eq!(status, SidereonStatus::Solve);
        assert!(refused_again.is_null());
        let (base_info, base_payload) =
            snapshot_engine_error_for_test().expect("Velocity error recorded before getters");
        assert_eq!(base_info.family, SidereonEngineErrorFamily::Facade);
        assert!(!base_payload.is_empty());

        let mut velocity = [0.0; 3];
        assert_eq!(
            unsafe {
                sidereon_velocity_solution_velocity(
                    live_solution,
                    velocity.as_mut_ptr(),
                    velocity.len(),
                )
            },
            SidereonStatus::Ok
        );
        let (after_velocity_info, after_velocity_payload) =
            snapshot_engine_error_for_test().expect("retained across velocity getter");
        assert_eq!(after_velocity_info.family, base_info.family);
        assert_eq!(after_velocity_info.payload_len, base_info.payload_len);
        assert_eq!(after_velocity_payload.as_bytes(), base_payload.as_bytes());

        let mut drift = 0.0;
        assert_eq!(
            unsafe { sidereon_velocity_solution_clock_drift(live_solution, &mut drift) },
            SidereonStatus::Ok
        );
        let (after_drift_info, after_drift_payload) =
            snapshot_engine_error_for_test().expect("retained across drift getter");
        assert_eq!(after_drift_info.family, base_info.family);
        assert_eq!(after_drift_info.payload_len, base_info.payload_len);
        assert_eq!(after_drift_payload.as_bytes(), base_payload.as_bytes());

        let mut covariance = [0.0; 16];
        assert_eq!(
            unsafe {
                sidereon_velocity_solution_state_covariance(
                    live_solution,
                    covariance.as_mut_ptr(),
                    covariance.len(),
                )
            },
            SidereonStatus::Ok
        );
        let (after_covariance_info, after_covariance_payload) =
            snapshot_engine_error_for_test().expect("retained across covariance getter");
        assert_eq!(after_covariance_info.family, base_info.family);
        assert_eq!(after_covariance_info.payload_len, base_info.payload_len);
        assert_eq!(after_covariance_payload.as_bytes(), base_payload.as_bytes());

        unsafe { sidereon_velocity_solution_free(live_solution) };
        let (after_free_info, after_free_payload) =
            snapshot_engine_error_for_test().expect("retained across live solution free");
        assert_eq!(after_free_info.family, base_info.family);
        assert_eq!(after_free_info.payload_len, base_info.payload_len);
        assert_eq!(after_free_payload.as_bytes(), base_payload.as_bytes());

        clear_engine_error();
    }
}
