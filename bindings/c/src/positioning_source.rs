//! Positioning over any ephemeris source.

use super::*;
use crate::ephemeris_source::{on_source, settle_handle, with_source, SourceArg};
use crate::ppp_kinematic::{
    SidereonPppKinematicConfig, SidereonPppKinematicResult, SidereonPppKinematicState,
    SidereonPppKinematicUpdateSummary,
};
use crate::spp::{SidereonDopplerVelocityOptionsV1, SidereonSppInputsV3};
use sidereon_core::estimation::recipe::SolverRecipe;
use sidereon_core::positioning::NequickGArithmeticSource;

/// The linear solver of an estimation.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidereonSolverRecipe {
    /// Trust-region least squares with operations in a fixed order and an own
    /// Gaussian elimination. The bits are the same on every platform.
    OwnedDeterministicTrf = 0,
    /// Trust-region least squares with the LU factorization of release 4.2.0.
    NalgebraTrfLegacy = 1,
    /// Gaussian elimination that takes the first of equal pivots, for baselines.
    FlatGaussianFirstTie = 2,
    /// Gaussian elimination that takes the last of equal pivots, for precise
    /// point positions.
    DenseGaussianLastTie = 3,
    /// The trust-region step of SciPy on portable kernels.
    ScipyHostLapackReference = 4,
    /// Cholesky factorization with operations in a fixed order, for baselines
    /// and precise point positions.
    OwnedDeterministicCholesky = 5,
}

pub(crate) fn solver_recipe_from_c(
    fn_name: &str,
    code: u32,
) -> Result<SolverRecipe, SidereonStatus> {
    use SidereonSolverRecipe as C;
    [
        (
            C::OwnedDeterministicTrf,
            SolverRecipe::OwnedDeterministicTrf,
        ),
        (C::NalgebraTrfLegacy, SolverRecipe::NalgebraTrfLegacy),
        (C::FlatGaussianFirstTie, SolverRecipe::FlatGaussianFirstTie),
        (C::DenseGaussianLastTie, SolverRecipe::DenseGaussianLastTie),
        (
            C::ScipyHostLapackReference,
            SolverRecipe::ScipyHostLapackReference,
        ),
        (
            C::OwnedDeterministicCholesky,
            SolverRecipe::OwnedDeterministicCholesky,
        ),
    ]
    .into_iter()
    .find_map(|(c, recipe)| (c as u32 == code).then_some(recipe))
    .ok_or_else(|| extra_invalid_arg(fn_name, format!("unknown SidereonSolverRecipe {code}")))
}

/// Solve one position over any ephemeris source with a stated solver, a
/// SidereonSolverRecipe code. sidereon_solve_spp_v3 solves the normal equations
/// of RTKLIB instead.
///
/// Each new selection of satellites is solved by trust-region least squares,
/// and a selection that holds takes weighted least-squares steps until one is
/// shorter than 1e-4 m. The codes OWNED_DETERMINISTIC_TRF, NALGEBRA_TRF_LEGACY
/// and SCIPY_HOST_LAPACK_REFERENCE choose the trust-region step; the other
/// codes take the step of MINPACK. nequick_g_arithmetic is a
/// SidereonNequickGArithmetic code as in
/// sidereon_solve_spp_v3_with_nequick_g_arithmetic. inputs->base.policy
/// applies.
///
/// Safety: source must be a live reference; inputs must point to a valid
/// SidereonSppInputsV3; out_solution must point to a handle pointer. Release
/// the solution with sidereon_spp_solution_free.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_spp_with_solver(
    source: *const SidereonEphemerisSourceRef,
    inputs: *const SidereonSppInputsV3,
    solver: u32,
    nequick_g_arithmetic: u32,
    out_solution: *mut *mut SidereonSppSolution,
) -> SidereonStatus {
    const OP: &str = "sidereon_solve_spp_with_solver";
    clear_outputs!(
        [out_solution],
        [source, inputs],
        [crate::source_ranges(source)]
    );
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_solution, OP, "out_solution"));
        let solver = c_try!(solver_recipe_from_c(OP, solver));
        c_try!(solve_spp_stated(
            OP,
            source,
            inputs,
            nequick_g_arithmetic,
            out,
            |source, inputs, with_geodetic, policy| {
                sidereon_core::positioning::solve_with_solver_and_policy(
                    source,
                    inputs,
                    with_geodetic,
                    solver,
                    policy,
                )
            },
        ));
        SidereonStatus::Ok
    })
}

/// Solve one position over any ephemeris source with an engine function that
/// takes the source, the inputs, whether to give the geodetic position, and the
/// policy.
pub(crate) unsafe fn solve_spp_stated(
    fn_name: &str,
    source: *const SidereonEphemerisSourceRef,
    inputs: *const SidereonSppInputsV3,
    nequick_g_arithmetic: u32,
    out: *mut *mut SidereonSppSolution,
    solve: impl FnOnce(
        &dyn sidereon_core::positioning::EphemerisSource,
        &sidereon_core::positioning::SolveInputs,
        bool,
        SolvePolicy,
    ) -> Result<
        sidereon_core::positioning::ReceiverSolution,
        sidereon_core::positioning::SolvePolicyError,
    >,
) -> Result<(), SidereonStatus> {
    let arithmetic = crate::ionex::nequick_g_arithmetic_from_c(fn_name, nequick_g_arithmetic)?;
    let inputs = require_ref(inputs, fn_name, "inputs")?;
    let solve_inputs = crate::spp::build_spp_solve_inputs_v3(fn_name, inputs)?;
    crate::spp::reject_unused_nequick_g_arithmetic_with_source(
        fn_name,
        arithmetic,
        source,
        &solve_inputs,
    )?;
    let policy = crate::solve::solve_policy_from_c(fn_name, &inputs.base.policy)?;
    let solved = crate::ephemeris_source::with_ephemeris_source(fn_name, source, |source| {
        solve(
            &NequickGArithmeticSource::new(source, arithmetic),
            &solve_inputs,
            inputs.base.base.with_geodetic,
            policy,
        )
    })?;
    match solved {
        Ok(inner) => {
            write_boxed_handle(out, SidereonSppSolution { inner });
            Ok(())
        }
        Err(err) => {
            set_last_error(format!("{fn_name}: {err}"));
            match &err {
                sidereon_core::positioning::SolvePolicyError::Solve(err) => {
                    crate::engine_error::RecordEngineError::record_engine_error(fn_name, err)
                }
                refused => {
                    crate::engine_error::RecordEngineError::record_engine_error(fn_name, refused)
                }
            }
            Err(SidereonStatus::Solve)
        }
    }
}

/// Solve independent epochs over any ephemeris source. inputs, with_geodetic,
/// policy and the result follow sidereon_solve_spp_batch_serial_v3, and
/// nequick_g_arithmetic follows its _with_nequick_g_arithmetic form.
///
/// parallel spreads the epochs over the processors with the same results. A
/// source of functions is called on the thread of the call only and refuses
/// it.
///
/// Safety: source must be a live reference; inputs must point to input_count
/// entries; policy must point to a SidereonSppSolvePolicy; out_batch must point
/// to a handle pointer.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_solve_spp_batch_with_source(
    source: *const SidereonEphemerisSourceRef,
    inputs: *const SidereonSppInputsV3,
    input_count: usize,
    with_geodetic: bool,
    policy: *const SidereonSppSolvePolicy,
    nequick_g_arithmetic: u32,
    parallel: bool,
    out_batch: *mut *mut SidereonSppBatch,
) -> SidereonStatus {
    const OP: &str = "sidereon_solve_spp_batch_with_source";
    clear_outputs!(
        [out_batch],
        [source, inputs => input_count, policy],
        [crate::source_ranges(source)]
    );
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        crate::solve::solve_spp_batch_v3_impl(
            OP,
            SourceArg::Any(source),
            inputs,
            input_count,
            with_geodetic,
            policy,
            nequick_g_arithmetic,
            out_batch,
            parallel,
        )
    })
}

/// Solve position and velocity over any ephemeris source. The arguments follow
/// sidereon_solve_spp_with_doppler_velocity_v3_with_nequick_g_arithmetic.
///
/// Safety: source must be a live reference; inputs must point to a valid
/// SidereonSppInputsV3; doppler_observations must point to doppler_count
/// entries; options must be NULL or readable; out_solution must point to a
/// handle pointer.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_solve_spp_with_doppler_velocity_with_source(
    source: *const SidereonEphemerisSourceRef,
    inputs: *const SidereonSppInputsV3,
    doppler_observations: *const SidereonSppDopplerObservation,
    doppler_count: usize,
    options: *const SidereonDopplerVelocityOptionsV1,
    nequick_g_arithmetic: u32,
    out_solution: *mut *mut SidereonSppDopplerSolution,
) -> SidereonStatus {
    const OP: &str = "sidereon_solve_spp_with_doppler_velocity_with_source";
    clear_outputs!(
        [out_solution],
        [source, inputs, doppler_observations => doppler_count, options],
        [crate::source_ranges(source)]
    );
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(require_out(out_solution, OP, "out_solution"));
        let arithmetic = c_try!(crate::ionex::nequick_g_arithmetic_from_c(
            OP,
            nequick_g_arithmetic
        ));
        let config = c_try!(crate::spp::doppler_options_from_c(OP, options.as_ref()));
        let result = with_source(OP, source, |any| {
            Ok(on_source!(any, |source| {
                crate::spp::solve_spp_with_doppler_v3_common(
                    OP,
                    &NequickGArithmeticSource::new(source, arithmetic),
                    arithmetic,
                    inputs,
                    doppler_observations,
                    doppler_count,
                    out_solution,
                    config,
                )
            }))
        });
        settle_handle(out_solution, result)
    })
}

/// Solve with precise products and fall back to any other ephemeris source, for
/// example to broadcast ephemerides with SBAS or SSR corrections. The other
/// arguments, the statuses and the sourced solution follow
/// sidereon_solve_with_fallback_v2: a solution from fallback counts as a
/// broadcast one.
///
/// Safety: precise must point to precise_count readable handles; fallback must
/// be a live reference; inputs must point to a valid SidereonSppInputsV3;
/// options must be NULL or readable with the structs it points to;
/// out_solution must point to a handle pointer.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_with_fallback_with_source(
    precise: *const *const SidereonSp3,
    precise_count: usize,
    fallback: *const SidereonEphemerisSourceRef,
    inputs: *const SidereonSppInputsV3,
    options: *const SidereonFallbackOptions,
    out_solution: *mut *mut SidereonSourcedSolution,
) -> SidereonFallbackStatus {
    clear_outputs!(
        [out_solution],
        [precise => precise_count, fallback, inputs, options],
        [
            crate::source_ranges(fallback),
            crate::pointee_ranges(precise, precise_count)
        ]
    );
    crate::solve::solve_with_fallback_impl(
        "sidereon_solve_with_fallback_with_source",
        precise,
        precise_count,
        SourceArg::Any(fallback),
        inputs,
        options,
        out_solution,
    )
}

/// Write the root mean square of the post-fit pseudorange residuals of the used
/// satellites, metres. Zero for a solution without residuals.
///
/// Safety: solution must be a live handle; out_rms_m must point to a double.
#[no_mangle]
pub unsafe extern "C" fn sidereon_spp_solution_residual_rms_m(
    solution: *const SidereonSppSolution,
    out_rms_m: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_spp_solution_residual_rms_m";
    clear_outputs!([out_rms_m], [solution]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_rms_m, OP, "out_rms_m"));
        *out = c_try!(require_ref(solution, OP, "solution"))
            .inner
            .residual_rms_m();
        SidereonStatus::Ok
    })
}

/// Solve receiver velocity and clock drift from the range rates or Doppler
/// values of one epoch at a known position, over any ephemeris source. The
/// other arguments and the result follow sidereon_solve_velocity.
///
/// Safety: source must be a live reference; observations must point to count
/// entries; receiver_ecef_m must point to three doubles; options must be NULL
/// or readable; out_solution must point to a handle pointer.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_solve_velocity_with_source(
    source: *const SidereonEphemerisSourceRef,
    observations: *const SidereonVelocityObservation,
    count: usize,
    receiver_ecef_m: *const f64,
    t_rx_j2000_s: f64,
    options: *const SidereonVelocityOptions,
    out_solution: *mut *mut SidereonVelocitySolution,
) -> SidereonStatus {
    clear_outputs!(
        [out_solution],
        [source, observations => count, receiver_ecef_m => 3, options],
        [crate::source_ranges(source)]
    );
    crate::velocity::solve_velocity_impl(
        "sidereon_solve_velocity_with_source",
        SourceArg::Any(source),
        observations,
        count,
        receiver_ecef_m,
        t_rx_j2000_s,
        options,
        out_solution,
    )
}

unsafe fn velocity_conversion(
    fn_name: &str,
    out: *mut f64,
    value: Result<f64, sidereon_core::velocity::VelocityError>,
) -> SidereonStatus {
    match value {
        Ok(value) => {
            *out = value;
            SidereonStatus::Ok
        }
        Err(err) => {
            set_last_error(format!("{fn_name}: {err}"));
            crate::engine_error::RecordEngineError::record_engine_error(
                fn_name,
                &sidereon::Error::Velocity(err),
            );
            SidereonStatus::InvalidArgument
        }
    }
}

/// Convert a Doppler shift, hertz, on a carrier, hertz, into the rate at which
/// the range grows, metres per second.
///
/// Safety: out_range_rate_m_s must point to a double.
#[no_mangle]
pub unsafe extern "C" fn sidereon_doppler_to_range_rate(
    doppler_hz: f64,
    carrier_hz: f64,
    out_range_rate_m_s: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_doppler_to_range_rate";
    clear_outputs!([out_range_rate_m_s], []);
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_range_rate_m_s, OP, "out_range_rate_m_s"));
        velocity_conversion(
            OP,
            out,
            sidereon_core::velocity::doppler_to_range_rate(doppler_hz, carrier_hz),
        )
    })
}

/// Convert the rate at which the range grows, metres per second, into the
/// Doppler shift, hertz, on a carrier, hertz.
///
/// Safety: out_doppler_hz must point to a double.
#[no_mangle]
pub unsafe extern "C" fn sidereon_range_rate_to_doppler(
    range_rate_m_s: f64,
    carrier_hz: f64,
    out_doppler_hz: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_range_rate_to_doppler";
    clear_outputs!([out_doppler_hz], []);
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_doppler_hz, OP, "out_doppler_hz"));
        velocity_conversion(
            OP,
            out,
            sidereon_core::velocity::range_rate_to_doppler(range_rate_m_s, carrier_hz),
        )
    })
}

/// Solve one position from several epochs over any ephemeris source. The other
/// arguments and the result follow
/// sidereon_solve_static_position_sp3_v3_with_subproblem.
///
/// Safety: source must be a live reference; epochs must point to epoch_count
/// entries; options may be NULL; out_error and out_solution must be writable.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_solve_static_position_with_source(
    source: *const SidereonEphemerisSourceRef,
    epochs: *const SidereonStaticPositionEpochV3,
    epoch_count: usize,
    options: *const SidereonStaticPositionOptionsV2,
    nequick_g_arithmetic: u32,
    subproblem: u32,
    out_error: *mut SidereonStaticPositionErrorKind,
    out_solution: *mut *mut SidereonStaticPositionSolution,
) -> SidereonStatus {
    const OP: &str = "sidereon_solve_static_position_with_source";
    clear_outputs!(
        [out_error, out_solution],
        [source, epochs => epoch_count, options],
        [crate::source_ranges(source)]
    );
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let result = crate::ephemeris_source::with_ephemeris_source(OP, source, |source| {
            crate::static_positioning::solve_static_position_v3_common(
                OP,
                source,
                epochs,
                epoch_count,
                options,
                nequick_g_arithmetic,
                Some(subproblem),
                out_error,
                out_solution,
            )
        });
        if let Err(status) = result {
            let _ =
                crate::static_positioning::static_position_validation::<()>(out_error, Err(status));
        }
        settle_handle(out_solution, result)
    })
}

/// Form the pseudorange corrections of a base station over any ephemeris
/// source. The other arguments and the result follow
/// sidereon_dgnss_pseudorange_corrections.
///
/// Safety: source must be a live reference; base_position_m must point to three
/// doubles; base_observations must point to base_count entries;
/// out_corrections must point to a handle pointer.
#[no_mangle]
pub unsafe extern "C" fn sidereon_dgnss_pseudorange_corrections_with_source(
    source: *const SidereonEphemerisSourceRef,
    base_position_m: *const f64,
    base_observations: *const SidereonCodeObservation,
    base_count: usize,
    t_rx_j2000_s: f64,
    out_corrections: *mut *mut SidereonDgnssCorrections,
) -> SidereonStatus {
    clear_outputs!(
        [out_corrections],
        [source, base_position_m => 3, base_observations => base_count],
        [crate::source_ranges(source)]
    );
    crate::dgnss::pseudorange_corrections_impl(
        "sidereon_dgnss_pseudorange_corrections_with_source",
        SourceArg::Any(source),
        base_position_m,
        base_observations,
        base_count,
        t_rx_j2000_s,
        out_corrections,
    )
}

/// Solve the position of a rover with the corrections of a base station over
/// any ephemeris source. The other arguments and the result follow
/// sidereon_dgnss_position_solve_v3.
///
/// Safety: source must be a live reference; base_position_m must point to three
/// doubles; the observation arrays must hold their counts of entries; inputs
/// must point to a valid SidereonSppInputsV3; out_solution must point to a
/// handle pointer.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_dgnss_position_solve_with_source(
    source: *const SidereonEphemerisSourceRef,
    base_position_m: *const f64,
    base_observations: *const SidereonCodeObservation,
    base_count: usize,
    rover_observations: *const SidereonCodeObservation,
    rover_count: usize,
    inputs: *const SidereonSppInputsV3,
    out_solution: *mut *mut SidereonDgnssSolution,
) -> SidereonStatus {
    clear_outputs!(
        [out_solution],
        [source, base_position_m => 3, base_observations => base_count,
         rover_observations => rover_count, inputs],
        [crate::source_ranges(source)]
    );
    crate::dgnss::position_solve_v3_impl(
        "sidereon_dgnss_position_solve_with_source",
        SourceArg::Any(source),
        base_position_m,
        base_observations,
        base_count,
        rover_observations,
        rover_count,
        inputs,
        out_solution,
    )
}

/// Build a single-frequency baseline arc from RINEX observations over any
/// ephemeris source. The other arguments and the result follow
/// sidereon_build_rinex_rtk_arc.
///
/// Safety: source must be a live reference; base_obs and rover_obs must be live
/// handles; options must be readable; out_arc must point to a handle pointer.
#[no_mangle]
pub unsafe extern "C" fn sidereon_build_rinex_rtk_arc_with_source(
    source: *const SidereonEphemerisSourceRef,
    base_obs: *const SidereonRinexObs,
    rover_obs: *const SidereonRinexObs,
    options: *const SidereonRtkRinexArcOptions,
    out_arc: *mut *mut SidereonRtkRinexArc,
) -> SidereonStatus {
    clear_outputs!(
        [out_arc],
        [source, base_obs, rover_obs, options],
        [crate::source_ranges(source)]
    );
    crate::rtk::build_rinex_rtk_arc_impl(
        "sidereon_build_rinex_rtk_arc_with_source",
        SourceArg::Any(source),
        base_obs,
        rover_obs,
        options,
        out_arc,
    )
}

/// Build a dual-frequency baseline arc from RINEX observations over any
/// ephemeris source. The other arguments and the result follow
/// sidereon_build_dual_frequency_rinex_rtk_arc.
///
/// Safety: source must be a live reference; base_obs and rover_obs must be live
/// handles; options must be readable; out_arc must point to a handle pointer.
#[no_mangle]
pub unsafe extern "C" fn sidereon_build_dual_frequency_rinex_rtk_arc_with_source(
    source: *const SidereonEphemerisSourceRef,
    base_obs: *const SidereonRinexObs,
    rover_obs: *const SidereonRinexObs,
    options: *const SidereonRtkRinexDualArcOptions,
    out_arc: *mut *mut SidereonRtkRinexDualFrequencyArc,
) -> SidereonStatus {
    clear_outputs!(
        [out_arc],
        [source, base_obs, rover_obs, options],
        [crate::source_ranges(source)]
    );
    crate::rtk::build_dual_frequency_rinex_rtk_arc_impl(
        "sidereon_build_dual_frequency_rinex_rtk_arc_with_source",
        SourceArg::Any(source),
        base_obs,
        rover_obs,
        options,
        out_arc,
    )
}

/// Solve one static baseline from RINEX observations over any ephemeris source.
/// The other arguments and the result follow
/// sidereon_solve_static_rinex_rtk_baseline.
///
/// Safety: source must be a live reference; base_obs and rover_obs must be live
/// handles; config must be readable; out_solution must point to a handle
/// pointer.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_static_rinex_rtk_baseline_with_source(
    source: *const SidereonEphemerisSourceRef,
    base_obs: *const SidereonRinexObs,
    rover_obs: *const SidereonRinexObs,
    config: *const SidereonRtkRinexStaticBaselineConfig,
    out_solution: *mut *mut SidereonRtkStaticArcSolution,
) -> SidereonStatus {
    clear_outputs!(
        [out_solution],
        [source, base_obs, rover_obs, config],
        [crate::source_ranges(source)]
    );
    crate::rtk::solve_static_rinex_rtk_baseline_impl(
        "sidereon_solve_static_rinex_rtk_baseline_with_source",
        SourceArg::Any(source),
        base_obs,
        rover_obs,
        config,
        out_solution,
    )
}

/// Solve one static baseline with fixed wide lanes from RINEX observations over
/// any ephemeris source. The other arguments and the result follow
/// sidereon_solve_wide_lane_fixed_rinex_rtk_baseline_with_options.
///
/// Safety: source must be a live reference; base_obs and rover_obs must be live
/// handles; config must be readable; options must be NULL or readable;
/// out_solution must point to a handle pointer.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_wide_lane_fixed_rinex_rtk_baseline_with_source(
    source: *const SidereonEphemerisSourceRef,
    base_obs: *const SidereonRinexObs,
    rover_obs: *const SidereonRinexObs,
    config: *const SidereonRtkRinexWideLaneFixedConfig,
    options: *const SidereonRtkRinexWideLaneOptions,
    out_solution: *mut *mut SidereonRtkWideLaneFixedRinexSolution,
) -> SidereonStatus {
    clear_outputs!(
        [out_solution],
        [source, base_obs, rover_obs, config, options],
        [crate::source_ranges(source)]
    );
    crate::rtk::solve_wide_lane_fixed_rinex_rtk_baseline_impl(
        "sidereon_solve_wide_lane_fixed_rinex_rtk_baseline_with_source",
        SourceArg::Any(source),
        base_obs,
        rover_obs,
        config,
        options,
        out_solution,
    )
}

/// Solve a rover position with a reference station from RINEX observations over an
/// ephemeris source of any kind. The other arguments and the result follow
/// sidereon_solve_static_reference_station_rinex_v2.
///
/// Safety: source must be a live reference; reference_obs and rover_obs must be
/// live handles; config must be readable; code_policy must be NULL or readable;
/// out_solution must point to a handle pointer.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_static_reference_station_rinex_with_source(
    source: *const SidereonEphemerisSourceRef,
    reference_obs: *const SidereonRinexObs,
    rover_obs: *const SidereonRinexObs,
    config: *const SidereonStaticReferenceStationRinexConfig,
    code_policy: *const SidereonSppSolvePolicy,
    out_solution: *mut *mut SidereonStaticReferenceStationSolution,
) -> SidereonStatus {
    clear_outputs!(
        [out_solution],
        [source, reference_obs, rover_obs, config, code_policy],
        [crate::source_ranges(source)]
    );
    crate::rtk::static_reference_station_rinex_impl(
        "sidereon_solve_static_reference_station_rinex_with_source",
        SourceArg::Any(source),
        reference_obs,
        rover_obs,
        config,
        code_policy,
        out_solution,
    )
}

/// Solve a float precise point position from a stated start over any ephemeris
/// source. The other arguments and the result follow
/// sidereon_solve_ppp_float_v3.
///
/// Safety: source must be a live reference; config must be readable;
/// correction_lookup must be NULL or a live handle; out_solution must point to
/// a handle pointer.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_ppp_float_with_source(
    source: *const SidereonEphemerisSourceRef,
    config: *const SidereonPppFloatConfigV2,
    correction_lookup: *const SidereonPppCorrectionLookup,
    out_solution: *mut *mut SidereonPppFloatSolution,
) -> SidereonStatus {
    clear_outputs!(
        [out_solution],
        [source, config, correction_lookup],
        [crate::source_ranges(source)]
    );
    crate::solve::solve_ppp_float_impl(
        "sidereon_solve_ppp_float_with_source",
        None,
        SourceArg::Any(source),
        config,
        correction_lookup,
        out_solution,
    )
}

/// Solve one epoch of a float precise point position over any ephemeris source.
/// The other arguments and the result follow
/// sidereon_solve_ppp_float_epoch_v2.
///
/// Safety: source must be a live reference; config must be readable;
/// correction_lookup must be NULL or a live handle; out_solution must point to
/// a handle pointer.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_ppp_float_epoch_with_source(
    source: *const SidereonEphemerisSourceRef,
    config: *const SidereonPppFloatConfigV2,
    correction_lookup: *const SidereonPppCorrectionLookup,
    out_solution: *mut *mut SidereonPppFloatSolution,
) -> SidereonStatus {
    clear_outputs!(
        [out_solution],
        [source, config, correction_lookup],
        [crate::source_ranges(source)]
    );
    crate::solve::solve_ppp_float_epoch_impl(
        "sidereon_solve_ppp_float_epoch_with_source",
        SourceArg::Any(source),
        config,
        correction_lookup,
        out_solution,
    )
}

/// Fix the ambiguities of a float solution over any ephemeris source. The other
/// arguments and the result follow sidereon_solve_ppp_fixed_v3.
///
/// Safety: source must be a live reference; float_solution must be a live
/// handle; config must be readable; correction_lookup must be NULL or a live
/// handle; out_solution must point to a handle pointer.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_ppp_fixed_with_source(
    source: *const SidereonEphemerisSourceRef,
    float_solution: *const SidereonPppFloatSolution,
    config: *const SidereonPppFixedConfigV2,
    correction_lookup: *const SidereonPppCorrectionLookup,
    out_solution: *mut *mut SidereonPppFixedSolution,
) -> SidereonStatus {
    clear_outputs!(
        [out_solution],
        [source, float_solution, config, correction_lookup],
        [crate::source_ranges(source)]
    );
    crate::solve::solve_ppp_fixed_impl(
        "sidereon_solve_ppp_fixed_with_source",
        None,
        SourceArg::Any(source),
        float_solution,
        config,
        correction_lookup,
        out_solution,
    )
}

/// Find and exclude faulty satellites in one epoch of a float precise point
/// position over any ephemeris source. The other arguments and the result
/// follow sidereon_ppp_raim_fde_float_epoch_v2.
///
/// Safety: source must be a live reference; config must be readable;
/// correction_lookup must be NULL or a live handle; out must point to a handle
/// pointer.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_raim_fde_float_epoch_with_source(
    source: *const SidereonEphemerisSourceRef,
    config: *const SidereonPppFloatConfigV2,
    correction_lookup: *const SidereonPppCorrectionLookup,
    raim_config: SidereonPppRaimConfig,
    out: *mut *mut SidereonPppRaimFdeResult,
) -> SidereonStatus {
    clear_outputs!(
        [out],
        [source, config, correction_lookup],
        [crate::source_ranges(source)]
    );
    crate::ppp_raim::fde_impl(
        "sidereon_ppp_raim_fde_float_epoch_with_source",
        SourceArg::Any(source),
        config,
        correction_lookup,
        raim_config,
        out,
        false,
    )
}

/// Solve one epoch of a float precise point position with fault exclusion over
/// any ephemeris source. The other arguments and the result follow
/// sidereon_ppp_solve_float_epoch_with_raim_v2.
///
/// Safety: source must be a live reference; config must be readable;
/// correction_lookup must be NULL or a live handle; out must point to a handle
/// pointer.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_solve_float_epoch_with_raim_with_source(
    source: *const SidereonEphemerisSourceRef,
    config: *const SidereonPppFloatConfigV2,
    correction_lookup: *const SidereonPppCorrectionLookup,
    raim_config: SidereonPppRaimConfig,
    out: *mut *mut SidereonPppRaimFdeResult,
) -> SidereonStatus {
    clear_outputs!(
        [out],
        [source, config, correction_lookup],
        [crate::source_ranges(source)]
    );
    crate::ppp_raim::fde_impl(
        "sidereon_ppp_solve_float_epoch_with_raim_with_source",
        SourceArg::Any(source),
        config,
        correction_lookup,
        raim_config,
        out,
        true,
    )
}

/// Correct a kinematic state with one epoch over any ephemeris source. The
/// other arguments and the result follow sidereon_ppp_correct_kinematic_state.
/// When a function of the caller fails, the state keeps its earlier values.
///
/// Safety: source must be a live reference; epoch must be readable; state and
/// config must be live handles; out must point to a handle pointer.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_correct_kinematic_state_with_source(
    source: *const SidereonEphemerisSourceRef,
    epoch_index: usize,
    epoch: *const SidereonPppEpoch,
    state: *mut SidereonPppKinematicState,
    config: *const SidereonPppKinematicConfig,
    out: *mut *mut SidereonPppKinematicUpdateSummary,
) -> SidereonStatus {
    clear_outputs!(
        [out],
        [source, epoch, state, config],
        [crate::source_ranges(source)]
    );
    let earlier = state
        .as_ref()
        .map(|state| (state.inner.clone(), state.covariance_m2.clone()));
    let status = crate::ppp_kinematic::correct_kinematic_state_impl(
        "sidereon_ppp_correct_kinematic_state_with_source",
        SourceArg::Any(source),
        epoch_index,
        epoch,
        state,
        config,
        out,
    );
    if status != SidereonStatus::Ok {
        if let (Some(state), Some((inner, covariance_m2))) = (state.as_mut(), earlier) {
            state.inner = inner;
            state.covariance_m2 = covariance_m2;
        }
    }
    status
}

/// Solve a kinematic precise point position over any ephemeris source. The
/// other arguments and the result follow sidereon_ppp_solve_kinematic_ppp.
///
/// Safety: source must be a live reference; epochs must point to epoch_count
/// entries; config must be a live handle; out must point to a handle pointer.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_solve_kinematic_ppp_with_source(
    source: *const SidereonEphemerisSourceRef,
    epochs: *const SidereonPppEpoch,
    epoch_count: usize,
    config: *const SidereonPppKinematicConfig,
    out: *mut *mut SidereonPppKinematicResult,
) -> SidereonStatus {
    clear_outputs!(
        [out],
        [source, epochs => epoch_count, config],
        [crate::source_ranges(source)]
    );
    crate::ppp_kinematic::solve_kinematic_ppp_impl(
        "sidereon_ppp_solve_kinematic_ppp_with_source",
        SourceArg::Any(source),
        epochs,
        epoch_count,
        config,
        out,
    )
}
