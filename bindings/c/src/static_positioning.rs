use super::*;

/// A multi-epoch static pseudorange position solution. Opaque to C. Create with
/// sidereon_solve_static_position_sp3 or sidereon_solve_static_position_broadcast
/// and release with sidereon_static_position_solution_free.
pub struct SidereonStaticPositionSolution {
    pub(crate) inner: CoreStaticSolution,
}

/// One static-position epoch, expressed with the existing SPP V2 input bundle.
/// A policy stated in `inputs.policy` applies to the whole solve; epochs that state
/// different policies are refused with SIDEREON_STATUS_INVALID_ARGUMENT, as is
/// `inputs.robust_enabled`, which the solve options take.
/// To pass Galileo NeQuick-G coefficients or an SBAS ionospheric grid per
/// epoch, use `SidereonStaticPositionEpochV3` with
/// `sidereon_solve_static_position_sp3_v3` or
/// `sidereon_solve_static_position_broadcast_v3`.
#[repr(C)]
pub struct SidereonStaticPositionEpoch {
    /// Single-epoch SPP fields for this receive epoch.
    pub inputs: SidereonSppInputsV2,
    /// Positive measurement-weight multipliers, or NULL for none, aligned with
    /// inputs.base.observations.
    pub weights: *const f64,
    /// Number of entries in weights: 0 with NULL, the number of observations
    /// otherwise. An empty list (not NULL, count 0) is refused.
    pub weight_count: usize,
}

/// ABI version for `SidereonStaticPositionEpochV3`.
pub const SIDEREON_STATIC_POSITION_EPOCH_V3_ABI_VERSION: u32 = 1;

/// One static-position epoch using the full `SidereonSppInputsV3` bundle
/// (exposing Galileo NeQuick-G and SBAS ionospheric grid per epoch alongside
/// BeiDou Klobuchar, GLONASS channels, meteorology, and pseudorange code).
/// Initialize with `sidereon_static_position_epoch_v3_init`.
///
/// The solve has one QZSS clock model, one troposphere model and one policy. A model
/// left at its default in `SidereonStaticPositionOptionsV2`, and the policy, are taken
/// from the epochs that state them, that is, differ from the default in
/// `inputs.models` or `inputs.base.policy`. Epochs that state different limits or
/// coarse searches are refused with `SIDEREON_STATUS_INVALID_ARGUMENT`. An epoch without the troposphere correction does
/// not count for the troposphere model, nor one without a QZSS pseudorange for the QZSS
/// clock. Robust reweighting is stated in the solve options only;
/// `inputs.base.robust_enabled` is refused. The start is
/// `SidereonStaticPositionOptions.initial_position_m`, and the position in
/// `inputs.base.base.initial_guess` of the first epoch where that is zero. Of the other
/// epochs only the clock of `initial_guess` is read.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonStaticPositionEpochV3 {
    /// Must equal `SIDEREON_STATIC_POSITION_EPOCH_V3_ABI_VERSION` (1).
    pub abi_version: u32,
    /// Single-epoch V3 SPP fields for this receive epoch.
    pub inputs: crate::spp::SidereonSppInputsV3,
    /// Positive measurement-weight multipliers, or NULL for none, aligned with
    /// `inputs.base.base.observations`.
    pub weights: *const f64,
    /// Number of entries in `weights`: 0 with NULL, the number of observations
    /// otherwise. An empty list (not NULL, count 0) is refused.
    pub weight_count: usize,
}

/// Initialize a `SidereonStaticPositionEpochV3` with engine defaults.
///
/// Safety: `out_epoch` must point to writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_static_position_epoch_v3_init(
    out_epoch: *mut SidereonStaticPositionEpochV3,
) -> SidereonStatus {
    const OP: &str = "sidereon_static_position_epoch_v3_init";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_uninit_out(out_epoch, OP, "out_epoch"));
        let mut inputs = std::mem::MaybeUninit::<crate::spp::SidereonSppInputsV3>::uninit();
        let st = crate::spp::sidereon_spp_inputs_v3_init(inputs.as_mut_ptr());
        if st != SidereonStatus::Ok {
            return st;
        }
        out.write(SidereonStaticPositionEpochV3 {
            abi_version: SIDEREON_STATIC_POSITION_EPOCH_V3_ABI_VERSION,
            inputs: inputs.assume_init(),
            weights: ptr::null(),
            weight_count: 0,
        });
        SidereonStatus::Ok
    })
}

/// Static-position solver options. Initialize with
/// sidereon_static_position_options_init for engine defaults.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonStaticPositionOptions {
    /// Initial shared receiver ECEF position in meters. Zeros, as the init functions write
    /// them, state none: the solve starts at the position of the first epoch's
    /// `initial_guess`.
    pub initial_position_m: [f64; 3],
    /// Whether to include the geodetic position in the result. The init functions
    /// set it; in a struct filled with zeros it is false.
    pub with_geodetic: bool,
    /// Whether robust Huber/IRLS reweighting is enabled.
    pub robust_enabled: bool,
    /// Robust reweighting controls, used only when robust_enabled is true.
    pub robust: SidereonSppRobustConfig,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonStaticPositionOptionsV2 {
    pub base: SidereonStaticPositionOptions,
    pub models: SidereonSppModelOptions,
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_static_position_options_v2_init(
    out_options: *mut SidereonStaticPositionOptionsV2,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_static_position_options_v2_init",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out_options,
                "sidereon_static_position_options_v2_init",
                "out_options"
            ));
            let core_defaults = CoreStaticSolveOptions::default();
            let robust = default_robust_config();
            *out = SidereonStaticPositionOptionsV2 {
                base: SidereonStaticPositionOptions {
                    initial_position_m: core_defaults.initial_position_m,
                    with_geodetic: DEFAULT_WITH_GEODETIC,
                    robust_enabled: false,
                    robust,
                },
                models: crate::spp::default_spp_model_options(),
            };
            SidereonStatus::Ok
        },
    )
}

/// Static-position solve error category returned through out_error fields.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonStaticPositionErrorKind {
    /// No static-position error occurred.
    None = 0,
    /// No epochs were supplied.
    EmptyEpochs = 1,
    /// A public static solve input was malformed.
    InvalidInput = 2,
    /// A per-epoch SPP input was malformed.
    EpochInput = 3,
    /// The same satellite appeared twice in one epoch.
    DuplicateObservation = 4,
    /// Too few accepted measurements remained for the stacked state. An
    /// ionosphere-corrected epoch leaves out a satellite whose carrier does not
    /// resolve and reports it as a rejected satellite with
    /// SIDEREON_SPP_REJECTION_REASON_IONOSPHERE_CARRIER_UNRESOLVED, so such an
    /// epoch fails only when too few measurements remain. Value 5, which named
    /// the removed whole-solve ionosphere refusal, is not reused.
    TooFewMeasurements = 6,
    /// A satellite lost ephemeris during the solve.
    EphemerisLost = 7,
    /// The stacked design was rank deficient.
    Singular = 8,
    /// The ephemeris source read UT1 outside the UT1 table and its UT1 policy
    /// refused it.
    Ut1OutsideCoverage = 9,
    /// The per-epoch satellite selection did not settle within the solve's
    /// pass budget (RTKLIB's `MAXITR`); the error text states the passes run.
    SelectionUnsettled = 10,
}

/// One solved epoch-local receiver clock.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonStaticPositionClockBias {
    /// Epoch index in the input slice.
    pub epoch_index: usize,
    /// GNSS system.
    pub system: SidereonGnssSystem,
    /// Receiver clock bias in seconds.
    pub clock_s: f64,
}

/// One post-fit residual from a static-position solve.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonStaticPositionResidual {
    /// Epoch index in the input slice.
    pub epoch_index: usize,
    /// Satellite token.
    pub sat_id: SidereonSatelliteToken,
    /// Unweighted observed-minus-computed pseudorange residual, meters.
    pub residual_m: f64,
    /// Base row weight before robust reweighting.
    pub base_weight: f64,
    /// Final row weight after robust reweighting.
    pub effective_weight: f64,
    /// Ratio effective_weight/base_weight.
    pub robust_weight_ratio: f64,
}

/// Static-position solve metadata.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonStaticPositionMetadata {
    /// The trust-region iterations of every solve plus one per least-squares
    /// step.
    pub iterations: usize,
    /// Whether the whole solve converged. A robust solve that spent its outer
    /// budget reports false with OUTER_BUDGET_EXHAUSTED, and one that cycled
    /// false with OUTER_OSCILLATION.
    pub converged: bool,
    /// How the whole solve ended; a settled solve reports SELECTION_SETTLED.
    pub status: SidereonSppSolveStatus,
    /// Number of robust outer iterations performed.
    pub outer_iterations: usize,
    /// Whether final_robust_scale_m is present.
    pub has_final_robust_scale_m: bool,
    /// Final MAD robust scale in meters when present.
    pub final_robust_scale_m: f64,
    /// Number of measurements used by the final solve.
    pub used_measurements: usize,
    /// Number of fitted state parameters.
    pub n_parameters: usize,
    /// Degrees of freedom.
    pub redundancy: i64,
    /// Geometry observability and covariance-validation diagnostics.
    pub geometry_quality: SidereonGeometryQuality,
    /// UT1 departure a permissive UT1 policy of the ephemeris source accepted
    /// while forming the solve; SIDEREON_UT1_DEGRADATION_NONE when UT1 came
    /// from the table or was not read.
    pub ut1_degraded: SidereonUt1Degradation,
}

/// Status for a leave-one-out diagnostic solve.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonStaticPositionInfluenceStatus {
    /// The diagnostic solve completed.
    Solved = 0,
    /// The omitted data left too few measurements.
    TooFewMeasurements = 1,
    /// The omitted data left rank-deficient geometry.
    SingularGeometry = 2,
    /// Input validation failed for the diagnostic subset.
    InvalidInput = 3,
    /// Ephemeris was unavailable for the diagnostic subset.
    EphemerisUnavailable = 4,
    /// The diagnostic subset failed for another solve reason.
    SolveFailed = 5,
}

/// Leave-one-epoch-out diagnostic.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonStaticPositionEpochInfluence {
    /// Epoch index omitted from the diagnostic solve.
    pub epoch_index: usize,
    /// Number of measurements omitted.
    pub omitted_measurements: usize,
    /// Diagnostic status.
    pub status: SidereonStaticPositionInfluenceStatus,
    /// Whether position_delta_m and position_delta_norm_m are present.
    pub has_position_delta_m: bool,
    /// Difference diagnostic_position minus full_position, ECEF meters.
    pub position_delta_m: [f64; 3],
    /// Norm of position_delta_m, meters.
    pub position_delta_norm_m: f64,
    /// Whether residual_rms_m is present.
    pub has_residual_rms_m: bool,
    /// Diagnostic residual RMS, meters.
    pub residual_rms_m: f64,
    /// Minimum robust weight ratio among this epoch's full-solve rows.
    pub min_robust_weight_ratio: f64,
}

/// Leave-one-satellite-out diagnostic for one epoch.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonStaticPositionSatelliteInfluence {
    /// Epoch index containing the omitted satellite.
    pub epoch_index: usize,
    /// Omitted satellite token.
    pub sat_id: SidereonSatelliteToken,
    /// Diagnostic status.
    pub status: SidereonStaticPositionInfluenceStatus,
    /// Whether position_delta_m and position_delta_norm_m are present.
    pub has_position_delta_m: bool,
    /// Difference diagnostic_position minus full_position, ECEF meters.
    pub position_delta_m: [f64; 3],
    /// Norm of position_delta_m, meters.
    pub position_delta_norm_m: f64,
    /// Whether residual_rms_m is present.
    pub has_residual_rms_m: bool,
    /// Diagnostic residual RMS, meters.
    pub residual_rms_m: f64,
    /// Full-solve residual for this satellite, meters.
    pub residual_m: f64,
    /// Base row weight before robust reweighting.
    pub base_weight: f64,
    /// Final row weight after robust reweighting.
    pub effective_weight: f64,
    /// Ratio effective_weight/base_weight.
    pub robust_weight_ratio: f64,
}

/// Leave-one-satellite-out diagnostic across all epochs where a satellite appears.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonStaticPositionSatelliteBatchInfluence {
    /// Omitted satellite token.
    pub sat_id: SidereonSatelliteToken,
    /// Number of measurements omitted across the static batch.
    pub omitted_measurements: usize,
    /// Diagnostic status.
    pub status: SidereonStaticPositionInfluenceStatus,
    /// Whether position_delta_m and position_delta_norm_m are present.
    pub has_position_delta_m: bool,
    /// Difference diagnostic_position minus full_position, ECEF meters.
    pub position_delta_m: [f64; 3],
    /// Norm of position_delta_m, meters.
    pub position_delta_norm_m: f64,
    /// Whether residual_rms_m is present.
    pub has_residual_rms_m: bool,
    /// Diagnostic residual RMS, meters.
    pub residual_rms_m: f64,
    /// Minimum robust weight ratio among this satellite's full-solve rows.
    pub min_robust_weight_ratio: f64,
}

/// Populate *out_options with static-position engine defaults.
///
/// Safety: out_options must point to a SidereonStaticPositionOptions.
#[no_mangle]
pub unsafe extern "C" fn sidereon_static_position_options_init(
    out_options: *mut SidereonStaticPositionOptions,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_static_position_options_init",
        SidereonStatus::Panic,
        || {
            let out_options = c_try!(require_out(
                out_options,
                "sidereon_static_position_options_init",
                "out_options"
            ));
            let defaults = CoreStaticSolveOptions::default();
            *out_options = SidereonStaticPositionOptions {
                initial_position_m: defaults.initial_position_m,
                with_geodetic: DEFAULT_WITH_GEODETIC,
                robust_enabled: false,
                robust: default_robust_config(),
            };
            SidereonStatus::Ok
        },
    )
}

/// Solve a static multi-epoch pseudorange position from a loaded SP3 source.
///
/// Safety: sp3 must be a live handle; epochs points to epoch_count epoch
/// structs or is NULL when epoch_count is 0; options may be NULL for defaults;
/// out_error and out_solution must point to writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_static_position_sp3(
    sp3: *const SidereonSp3,
    epochs: *const SidereonStaticPositionEpoch,
    epoch_count: usize,
    options: *const SidereonStaticPositionOptions,
    out_error: *mut SidereonStaticPositionErrorKind,
    out_solution: *mut *mut SidereonStaticPositionSolution,
) -> SidereonStatus {
    clear_outputs!([out_error, out_solution], [sp3, epochs => epoch_count, options]);
    engine_error_operation_boundary(
        "sidereon_solve_static_position_sp3",
        SidereonStatus::Panic,
        || {
            let sp3 = c_try!(static_position_validation(
                out_error,
                require_ref(sp3, "sidereon_solve_static_position_sp3", "sp3")
            ));
            solve_static_position_common(
                "sidereon_solve_static_position_sp3",
                &sp3.inner,
                epochs,
                epoch_count,
                options,
                out_error,
                out_solution,
            )
        },
    )
}

/// Solve a static multi-epoch pseudorange position from broadcast ephemeris.
///
/// Safety: broadcast must be a live handle; epochs points to epoch_count epoch
/// structs or is NULL when epoch_count is 0; options may be NULL for defaults;
/// out_error and out_solution must point to writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_static_position_broadcast(
    broadcast: *const SidereonBroadcastEphemeris,
    epochs: *const SidereonStaticPositionEpoch,
    epoch_count: usize,
    options: *const SidereonStaticPositionOptions,
    out_error: *mut SidereonStaticPositionErrorKind,
    out_solution: *mut *mut SidereonStaticPositionSolution,
) -> SidereonStatus {
    clear_outputs!([out_error, out_solution], [broadcast, epochs => epoch_count, options]);
    engine_error_operation_boundary(
        "sidereon_solve_static_position_broadcast",
        SidereonStatus::Panic,
        || {
            let broadcast = c_try!(static_position_validation(
                out_error,
                require_ref(
                    broadcast,
                    "sidereon_solve_static_position_broadcast",
                    "broadcast"
                )
            ));
            solve_static_position_common(
                "sidereon_solve_static_position_broadcast",
                broadcast.inner.as_ref(),
                epochs,
                epoch_count,
                options,
                out_error,
                out_solution,
            )
        },
    )
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_static_position_sp3_v2(
    sp3: *const SidereonSp3,
    epochs: *const SidereonStaticPositionEpoch,
    epoch_count: usize,
    options: *const SidereonStaticPositionOptionsV2,
    out_error: *mut SidereonStaticPositionErrorKind,
    out_solution: *mut *mut SidereonStaticPositionSolution,
) -> SidereonStatus {
    const FN: &str = "sidereon_solve_static_position_sp3_v2";
    clear_outputs!([out_error, out_solution], [sp3, epochs => epoch_count, options]);
    engine_error_operation_boundary(FN, SidereonStatus::Panic, || {
        let sp3 = c_try!(static_position_validation(
            out_error,
            require_ref(sp3, FN, "sp3")
        ));
        solve_static_position_v2_common(
            FN,
            &sp3.inner,
            epochs,
            epoch_count,
            options,
            out_error,
            out_solution,
        )
    })
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_static_position_broadcast_v2(
    broadcast: *const SidereonBroadcastEphemeris,
    epochs: *const SidereonStaticPositionEpoch,
    epoch_count: usize,
    options: *const SidereonStaticPositionOptionsV2,
    out_error: *mut SidereonStaticPositionErrorKind,
    out_solution: *mut *mut SidereonStaticPositionSolution,
) -> SidereonStatus {
    const FN: &str = "sidereon_solve_static_position_broadcast_v2";
    clear_outputs!([out_error, out_solution], [broadcast, epochs => epoch_count, options]);
    engine_error_operation_boundary(FN, SidereonStatus::Panic, || {
        let broadcast = c_try!(static_position_validation(
            out_error,
            require_ref(broadcast, FN, "broadcast")
        ));
        solve_static_position_v2_common(
            FN,
            broadcast.inner.as_ref(),
            epochs,
            epoch_count,
            options,
            out_error,
            out_solution,
        )
    })
}

/// Solve a static multi-epoch pseudorange position from a loaded SP3 source
/// using `SidereonStaticPositionEpochV3` (supporting per-epoch Galileo
/// NeQuick-G and SBAS ionospheric grids) and optional
/// `SidereonStaticPositionOptionsV2` (NULL selects engine defaults).
/// Settings of the whole solve that epochs state are taken as described at
/// `SidereonStaticPositionEpochV3`.
///
/// Safety: `sp3` must be a live handle; `epochs` points to `epoch_count`
/// entries or is NULL when `epoch_count == 0`; `options` may be NULL;
/// `out_error` and `out_solution` must point to writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_static_position_sp3_v3(
    sp3: *const SidereonSp3,
    epochs: *const SidereonStaticPositionEpochV3,
    epoch_count: usize,
    options: *const SidereonStaticPositionOptionsV2,
    out_error: *mut SidereonStaticPositionErrorKind,
    out_solution: *mut *mut SidereonStaticPositionSolution,
) -> SidereonStatus {
    clear_outputs!([out_error, out_solution], [sp3, epochs => epoch_count, options]);
    solve_static_position_sp3_v3_impl(
        "sidereon_solve_static_position_sp3_v3",
        sp3,
        epochs,
        epoch_count,
        options,
        crate::ionex::default_nequick_g_arithmetic(),
        None,
        out_error,
        out_solution,
    )
}

/// `sidereon_solve_static_position_sp3_v3` with a choice of the NeQuick-G
/// arithmetic, a `SidereonNequickGArithmetic` code.
/// `sidereon_solve_static_position_sp3_v3` is exact. An unknown code is refused
/// with `SIDEREON_STATUS_INVALID_ARGUMENT`. The choice holds for every epoch.
/// NeQuick-G is evaluated where an epoch has `galileo_nequick.present`,
/// corrects the ionosphere and has no SBAS grid. Where the ionosphere is
/// corrected without it, the fast code is refused with
/// `SIDEREON_STATUS_INVALID_ARGUMENT`.
///
/// Safety: `sp3` must be a live handle; `epochs` points to `epoch_count`
/// entries or is NULL when `epoch_count == 0`; `options` may be NULL;
/// `out_error` and `out_solution` must point to writable storage.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_solve_static_position_sp3_v3_with_nequick_g_arithmetic(
    sp3: *const SidereonSp3,
    epochs: *const SidereonStaticPositionEpochV3,
    epoch_count: usize,
    options: *const SidereonStaticPositionOptionsV2,
    nequick_g_arithmetic: u32,
    out_error: *mut SidereonStaticPositionErrorKind,
    out_solution: *mut *mut SidereonStaticPositionSolution,
) -> SidereonStatus {
    clear_outputs!([out_error, out_solution], [sp3, epochs => epoch_count, options]);
    solve_static_position_sp3_v3_impl(
        "sidereon_solve_static_position_sp3_v3_with_nequick_g_arithmetic",
        sp3,
        epochs,
        epoch_count,
        options,
        nequick_g_arithmetic,
        None,
        out_error,
        out_solution,
    )
}

/// `sidereon_solve_static_position_sp3_v3_with_nequick_g_arithmetic` with a
/// choice of the trust-region step, a `SidereonTrustRegionSubproblem` code. The
/// other static solves use `sidereon_trust_region_subproblem_default`. An unknown
/// code is refused with `SIDEREON_STATUS_INVALID_ARGUMENT`. The choice holds for
/// the leave-one-out solves too. On an error `*out_solution` is NULL and
/// `*out_error` has the kind of the error.
///
/// Safety: `sp3` must be a live handle; `epochs` points to `epoch_count`
/// entries or is NULL when `epoch_count == 0`; `options` may be NULL;
/// `out_error` and `out_solution` must point to writable storage.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_solve_static_position_sp3_v3_with_subproblem(
    sp3: *const SidereonSp3,
    epochs: *const SidereonStaticPositionEpochV3,
    epoch_count: usize,
    options: *const SidereonStaticPositionOptionsV2,
    nequick_g_arithmetic: u32,
    subproblem: u32,
    out_error: *mut SidereonStaticPositionErrorKind,
    out_solution: *mut *mut SidereonStaticPositionSolution,
) -> SidereonStatus {
    clear_outputs!([out_error, out_solution], [sp3, epochs => epoch_count, options]);
    solve_static_position_sp3_v3_impl(
        "sidereon_solve_static_position_sp3_v3_with_subproblem",
        sp3,
        epochs,
        epoch_count,
        options,
        nequick_g_arithmetic,
        Some(subproblem),
        out_error,
        out_solution,
    )
}

#[allow(clippy::too_many_arguments)]
unsafe fn solve_static_position_sp3_v3_impl(
    operation: &'static str,
    sp3: *const SidereonSp3,
    epochs: *const SidereonStaticPositionEpochV3,
    epoch_count: usize,
    options: *const SidereonStaticPositionOptionsV2,
    nequick_g_arithmetic: u32,
    subproblem: Option<u32>,
    out_error: *mut SidereonStaticPositionErrorKind,
    out_solution: *mut *mut SidereonStaticPositionSolution,
) -> SidereonStatus {
    engine_error_operation_boundary(operation, SidereonStatus::Panic, || {
        let sp3 = c_try!(static_position_validation(
            out_error,
            require_ref(sp3, operation, "sp3")
        ));
        solve_static_position_v3_common(
            operation,
            &sp3.inner,
            epochs,
            epoch_count,
            options,
            nequick_g_arithmetic,
            subproblem,
            out_error,
            out_solution,
        )
    })
}

/// Solve a static multi-epoch pseudorange position from broadcast ephemeris
/// using `SidereonStaticPositionEpochV3` (supporting per-epoch Galileo
/// NeQuick-G and SBAS ionospheric grids) and optional
/// `SidereonStaticPositionOptionsV2` (NULL selects engine defaults).
/// Settings of the whole solve that epochs state are taken as described at
/// `SidereonStaticPositionEpochV3`.
///
/// Safety: `broadcast` must be a live handle; `epochs` points to `epoch_count`
/// entries or is NULL when `epoch_count == 0`; `options` may be NULL;
/// `out_error` and `out_solution` must point to writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_static_position_broadcast_v3(
    broadcast: *const SidereonBroadcastEphemeris,
    epochs: *const SidereonStaticPositionEpochV3,
    epoch_count: usize,
    options: *const SidereonStaticPositionOptionsV2,
    out_error: *mut SidereonStaticPositionErrorKind,
    out_solution: *mut *mut SidereonStaticPositionSolution,
) -> SidereonStatus {
    clear_outputs!([out_error, out_solution], [broadcast, epochs => epoch_count, options]);
    solve_static_position_broadcast_v3_impl(
        "sidereon_solve_static_position_broadcast_v3",
        broadcast,
        epochs,
        epoch_count,
        options,
        crate::ionex::default_nequick_g_arithmetic(),
        None,
        out_error,
        out_solution,
    )
}

/// `sidereon_solve_static_position_broadcast_v3` with a choice of the NeQuick-G
/// arithmetic, a `SidereonNequickGArithmetic` code.
/// `sidereon_solve_static_position_broadcast_v3` is exact. An unknown code is
/// refused with `SIDEREON_STATUS_INVALID_ARGUMENT`. The choice holds for every
/// epoch. NeQuick-G is evaluated where an epoch corrects the ionosphere without
/// an SBAS grid and its inputs or the navigation product state Galileo
/// coefficients. Where the ionosphere is corrected without them, the fast code
/// is refused with `SIDEREON_STATUS_INVALID_ARGUMENT`.
///
/// Safety: `broadcast` must be a live handle; `epochs` points to `epoch_count`
/// entries or is NULL when `epoch_count == 0`; `options` may be NULL;
/// `out_error` and `out_solution` must point to writable storage.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_solve_static_position_broadcast_v3_with_nequick_g_arithmetic(
    broadcast: *const SidereonBroadcastEphemeris,
    epochs: *const SidereonStaticPositionEpochV3,
    epoch_count: usize,
    options: *const SidereonStaticPositionOptionsV2,
    nequick_g_arithmetic: u32,
    out_error: *mut SidereonStaticPositionErrorKind,
    out_solution: *mut *mut SidereonStaticPositionSolution,
) -> SidereonStatus {
    clear_outputs!([out_error, out_solution], [broadcast, epochs => epoch_count, options]);
    solve_static_position_broadcast_v3_impl(
        "sidereon_solve_static_position_broadcast_v3_with_nequick_g_arithmetic",
        broadcast,
        epochs,
        epoch_count,
        options,
        nequick_g_arithmetic,
        None,
        out_error,
        out_solution,
    )
}

/// `sidereon_solve_static_position_broadcast_v3_with_nequick_g_arithmetic` with a
/// choice of the trust-region step, a `SidereonTrustRegionSubproblem` code. The
/// other static solves use `sidereon_trust_region_subproblem_default`. An unknown
/// code is refused with `SIDEREON_STATUS_INVALID_ARGUMENT`. The choice holds for
/// the leave-one-out solves too. On an error `*out_solution` is NULL and
/// `*out_error` has the kind of the error.
///
/// Safety: `broadcast` must be a live handle; `epochs` points to `epoch_count`
/// entries or is NULL when `epoch_count == 0`; `options` may be NULL;
/// `out_error` and `out_solution` must point to writable storage.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_solve_static_position_broadcast_v3_with_subproblem(
    broadcast: *const SidereonBroadcastEphemeris,
    epochs: *const SidereonStaticPositionEpochV3,
    epoch_count: usize,
    options: *const SidereonStaticPositionOptionsV2,
    nequick_g_arithmetic: u32,
    subproblem: u32,
    out_error: *mut SidereonStaticPositionErrorKind,
    out_solution: *mut *mut SidereonStaticPositionSolution,
) -> SidereonStatus {
    clear_outputs!([out_error, out_solution], [broadcast, epochs => epoch_count, options]);
    solve_static_position_broadcast_v3_impl(
        "sidereon_solve_static_position_broadcast_v3_with_subproblem",
        broadcast,
        epochs,
        epoch_count,
        options,
        nequick_g_arithmetic,
        Some(subproblem),
        out_error,
        out_solution,
    )
}

#[allow(clippy::too_many_arguments)]
unsafe fn solve_static_position_broadcast_v3_impl(
    operation: &'static str,
    broadcast: *const SidereonBroadcastEphemeris,
    epochs: *const SidereonStaticPositionEpochV3,
    epoch_count: usize,
    options: *const SidereonStaticPositionOptionsV2,
    nequick_g_arithmetic: u32,
    subproblem: Option<u32>,
    out_error: *mut SidereonStaticPositionErrorKind,
    out_solution: *mut *mut SidereonStaticPositionSolution,
) -> SidereonStatus {
    engine_error_operation_boundary(operation, SidereonStatus::Panic, || {
        let broadcast = c_try!(static_position_validation(
            out_error,
            require_ref(broadcast, operation, "broadcast")
        ));
        solve_static_position_v3_common(
            operation,
            broadcast.inner.as_ref(),
            epochs,
            epoch_count,
            options,
            nequick_g_arithmetic,
            subproblem,
            out_error,
            out_solution,
        )
    })
}

#[allow(clippy::too_many_arguments)]
pub(crate) unsafe fn solve_static_position_v3_common<E: EphemerisSource + ?Sized>(
    fn_name: &str,
    source: &E,
    epochs: *const SidereonStaticPositionEpochV3,
    epoch_count: usize,
    options: *const SidereonStaticPositionOptionsV2,
    nequick_g_arithmetic: u32,
    subproblem: Option<u32>,
    out_error: *mut SidereonStaticPositionErrorKind,
    out_solution: *mut *mut SidereonStaticPositionSolution,
) -> SidereonStatus {
    c_try!(init_static_position_error(
        out_error,
        SidereonStaticPositionErrorKind::None
    ));
    let out_solution = c_try!(static_position_validation(
        out_error,
        require_out(out_solution, fn_name, "out_solution")
    ));
    *out_solution = ptr::null_mut();
    let arithmetic = c_try!(static_position_validation(
        out_error,
        nequick_g_arithmetic_from_c(fn_name, nequick_g_arithmetic)
    ));
    let plain_source = source;
    let source = NequickGArithmeticSource::new(source, arithmetic);
    let solve_options = match options.as_ref() {
        Some(value) => {
            let (qzss_clock, troposphere_model) = c_try!(static_position_validation(
                out_error,
                crate::spp::spp_model_options_from_c(fn_name, &value.models)
            ));
            let mut opts = c_try!(static_position_validation(
                out_error,
                static_options_from_c(fn_name, &value.base)
            ));
            opts.qzss_clock = qzss_clock;
            opts.troposphere_model = troposphere_model;
            opts
        }
        None => CoreStaticSolveOptions::default(),
    };
    let mut solve_options = solve_options;
    if let Some(subproblem) = subproblem {
        solve_options.subproblem = c_try!(static_position_validation(
            out_error,
            crate::trls::trust_region_subproblem_from_c(fn_name, subproblem)
        ));
    }
    let (epochs, solve_options) = c_try!(static_position_validation(
        out_error,
        static_epochs_v3_from_c(fn_name, epochs, epoch_count, solve_options)
    ));
    c_try!(static_position_validation(
        out_error,
        crate::spp::reject_nequick_g_arithmetic_unless_read(
            fn_name,
            arithmetic,
            epochs.iter().map(|epoch| {
                (
                    epoch.corrections.ionosphere,
                    crate::spp::takes_nequick_g(plain_source, &epoch.into(), true),
                )
            })
        )
    ));
    match core_solve_static(&source, &epochs, solve_options) {
        Ok(inner) => {
            write_boxed_handle(out_solution, SidereonStaticPositionSolution { inner });
            SidereonStatus::Ok
        }
        Err(err) => map_static_position_error(fn_name, err, out_error),
    }
}

unsafe fn solve_static_position_v2_common<E: EphemerisSource>(
    fn_name: &str,
    source: &E,
    epochs: *const SidereonStaticPositionEpoch,
    epoch_count: usize,
    options: *const SidereonStaticPositionOptionsV2,
    out_error: *mut SidereonStaticPositionErrorKind,
    out_solution: *mut *mut SidereonStaticPositionSolution,
) -> SidereonStatus {
    c_try!(init_static_position_error(
        out_error,
        SidereonStaticPositionErrorKind::None
    ));
    let out_solution = c_try!(static_position_validation(
        out_error,
        require_out(out_solution, fn_name, "out_solution")
    ));
    *out_solution = ptr::null_mut();
    let options = match options.as_ref() {
        Some(value) => *value,
        None => {
            set_last_error(format!("{fn_name}: options must not be NULL"));
            let _ = init_static_position_error(
                out_error,
                SidereonStaticPositionErrorKind::InvalidInput,
            );
            return SidereonStatus::InvalidArgument;
        }
    };
    let (qzss_clock, troposphere_model) =
        match crate::spp::spp_model_options_from_c(fn_name, &options.models) {
            Ok(models) => models,
            Err(status) => {
                let _ = init_static_position_error(
                    out_error,
                    SidereonStaticPositionErrorKind::InvalidInput,
                );
                return status;
            }
        };
    let mut solve_options = c_try!(static_position_validation(
        out_error,
        static_options_from_c(fn_name, &options.base)
    ));
    solve_options.qzss_clock = qzss_clock;
    solve_options.troposphere_model = troposphere_model;
    let (epochs, solve_options) = c_try!(static_position_validation(
        out_error,
        static_epochs_from_c(fn_name, epochs, epoch_count, solve_options)
    ));
    match core_solve_static(source, &epochs, solve_options) {
        Ok(inner) => {
            write_boxed_handle(out_solution, SidereonStaticPositionSolution { inner });
            SidereonStatus::Ok
        }
        Err(err) => map_static_position_error(fn_name, err, out_error),
    }
}

/// Copy the static receiver ECEF position [x_m, y_m, z_m] into out_xyz.
///
/// Safety: solution must be a live handle; out_xyz must point to len writable
/// doubles and len must be at least 3.
#[no_mangle]
pub unsafe extern "C" fn sidereon_static_position_solution_position(
    solution: *const SidereonStaticPositionSolution,
    out_xyz: *mut f64,
    len: usize,
) -> SidereonStatus {
    clear_outputs!([out_xyz => len.min(3)], [solution]);
    ffi_boundary(
        "sidereon_static_position_solution_position",
        SidereonStatus::Panic,
        || {
            let solution = c_try!(require_ref(
                solution,
                "sidereon_static_position_solution_position",
                "solution"
            ));
            let p = solution.inner.position.as_array();
            c_try!(copy_exact_f64s(
                "sidereon_static_position_solution_position",
                "out_xyz",
                out_xyz,
                len,
                &p,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Copy the optional geodetic receiver position and set *out_present.
///
/// Safety: solution must be a live handle; out_geodetic and out_present must
/// point to disjoint writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_static_position_solution_geodetic(
    solution: *const SidereonStaticPositionSolution,
    out_geodetic: *mut SidereonGeodetic,
    out_present: *mut bool,
) -> SidereonStatus {
    clear_outputs!([out_geodetic, out_present], [solution]);
    ffi_boundary(
        "sidereon_static_position_solution_geodetic",
        SidereonStatus::Panic,
        || {
            if !out_geodetic.is_null() && !out_present.is_null() {
                let outputs = [
                    Some((
                        c_try!(super::checked_output_range(
                            "sidereon_static_position_solution_geodetic",
                            out_geodetic,
                            1,
                            "out_geodetic"
                        )),
                        "out_geodetic",
                    )),
                    Some((
                        c_try!(super::checked_output_range(
                            "sidereon_static_position_solution_geodetic",
                            out_present,
                            1,
                            "out_present"
                        )),
                        "out_present",
                    )),
                ];
                c_try!(super::reject_overlapping_optional_outputs(
                    "sidereon_static_position_solution_geodetic",
                    &outputs
                ));
            }
            let out_geodetic = c_try!(require_out(
                out_geodetic,
                "sidereon_static_position_solution_geodetic",
                "out_geodetic"
            ));
            *out_geodetic = empty_geodetic();
            let out_present = c_try!(require_out(
                out_present,
                "sidereon_static_position_solution_geodetic",
                "out_present"
            ));
            *out_present = false;
            let solution = c_try!(require_ref(
                solution,
                "sidereon_static_position_solution_geodetic",
                "solution"
            ));
            if let Some(geodetic) = solution.inner.geodetic {
                *out_geodetic = geodetic_to_c(&geodetic);
                *out_present = true;
            }
            SidereonStatus::Ok
        },
    )
}

/// Copy static-position solve metadata.
///
/// Safety: solution must be a live handle; out_metadata must point to writable
/// storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_static_position_solution_metadata(
    solution: *const SidereonStaticPositionSolution,
    out_metadata: *mut SidereonStaticPositionMetadata,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_static_position_solution_metadata",
        SidereonStatus::Panic,
        || {
            let out_metadata = c_try!(require_out(
                out_metadata,
                "sidereon_static_position_solution_metadata",
                "out_metadata"
            ));
            *out_metadata = empty_static_position_metadata();
            let solution = c_try!(require_ref(
                solution,
                "sidereon_static_position_solution_metadata",
                "solution"
            ));
            *out_metadata =
                static_metadata_to_c(&solution.inner.metadata, &solution.inner.geometry_quality);
            SidereonStatus::Ok
        },
    )
}

/// Copy the 3x3 ECEF position covariance in row-major order.
///
/// Safety: solution must be a live handle; out_m2 must point to len writable
/// doubles and len must be at least 9.
#[no_mangle]
pub unsafe extern "C" fn sidereon_static_position_solution_position_covariance_ecef_m2(
    solution: *const SidereonStaticPositionSolution,
    out_m2: *mut f64,
    len: usize,
) -> SidereonStatus {
    clear_outputs!([out_m2 => len.min(9)], [solution]);
    ffi_boundary(
        "sidereon_static_position_solution_position_covariance_ecef_m2",
        SidereonStatus::Panic,
        || {
            let solution = c_try!(require_ref(
                solution,
                "sidereon_static_position_solution_position_covariance_ecef_m2",
                "solution"
            ));
            let values = flatten_mat3(solution.inner.covariance.position_ecef_m2);
            c_try!(copy_exact_f64s(
                "sidereon_static_position_solution_position_covariance_ecef_m2",
                "out_m2",
                out_m2,
                len,
                &values,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Copy the 3x3 ENU position covariance in row-major order.
///
/// Safety: solution must be a live handle; out_m2 must point to len writable
/// doubles and len must be at least 9.
#[no_mangle]
pub unsafe extern "C" fn sidereon_static_position_solution_position_covariance_enu_m2(
    solution: *const SidereonStaticPositionSolution,
    out_m2: *mut f64,
    len: usize,
) -> SidereonStatus {
    clear_outputs!([out_m2 => len.min(9)], [solution]);
    ffi_boundary(
        "sidereon_static_position_solution_position_covariance_enu_m2",
        SidereonStatus::Panic,
        || {
            let solution = c_try!(require_ref(
                solution,
                "sidereon_static_position_solution_position_covariance_enu_m2",
                "solution"
            ));
            let values = flatten_mat3(solution.inner.covariance.position_enu_m2);
            c_try!(copy_exact_f64s(
                "sidereon_static_position_solution_position_covariance_enu_m2",
                "out_m2",
                out_m2,
                len,
                &values,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Copy the full static state covariance in row-major order. Output uses the
/// variable-length contract documented in the header.
///
/// Safety: solution must be a live handle; out must point to len doubles or be
/// NULL when len is 0; out_written and out_required must point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_static_position_solution_state_covariance_m2(
    solution: *const SidereonStaticPositionSolution,
    out: *mut f64,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [solution]);
    ffi_boundary(
        "sidereon_static_position_solution_state_covariance_m2",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_static_position_solution_state_covariance_m2",
                out_written,
                out_required
            ));
            let solution = c_try!(require_ref(
                solution,
                "sidereon_static_position_solution_state_covariance_m2",
                "solution"
            ));
            let values: Vec<f64> = solution
                .inner
                .covariance
                .state_m2
                .iter()
                .flat_map(|row| row.iter().copied())
                .collect();
            c_try!(copy_prefix_to_c(
                "sidereon_static_position_solution_state_covariance_m2",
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

/// Copy epoch-local receiver clocks. Output uses the variable-length contract.
///
/// Safety: solution must be a live handle; out must point to len entries or be
/// NULL when len is 0; out_written and out_required must point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_static_position_solution_clock_biases(
    solution: *const SidereonStaticPositionSolution,
    out: *mut SidereonStaticPositionClockBias,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [solution]);
    ffi_boundary(
        "sidereon_static_position_solution_clock_biases",
        SidereonStatus::Panic,
        || {
            let solution = c_try!(require_ref(
                solution,
                "sidereon_static_position_solution_clock_biases",
                "solution"
            ));
            let values: Vec<SidereonStaticPositionClockBias> = solution
                .inner
                .per_epoch_clock
                .iter()
                .map(static_clock_to_c)
                .collect();
            c_try!(copy_prefix_to_c(
                "sidereon_static_position_solution_clock_biases",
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

/// Copy post-fit residual rows. Output uses the variable-length contract.
///
/// Safety: solution must be a live handle; out must point to len entries or be
/// NULL when len is 0; out_written and out_required must point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_static_position_solution_residuals(
    solution: *const SidereonStaticPositionSolution,
    out: *mut SidereonStaticPositionResidual,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [solution]);
    ffi_boundary(
        "sidereon_static_position_solution_residuals",
        SidereonStatus::Panic,
        || {
            let solution = c_try!(require_ref(
                solution,
                "sidereon_static_position_solution_residuals",
                "solution"
            ));
            let values: Vec<SidereonStaticPositionResidual> = solution
                .inner
                .residuals_m
                .iter()
                .map(static_residual_to_c)
                .collect();
            c_try!(copy_prefix_to_c(
                "sidereon_static_position_solution_residuals",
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

/// Copy rejected satellites for one input epoch. Output uses the
/// variable-length contract.
///
/// Safety: solution must be a live handle; out must point to len entries or be
/// NULL when len is 0; out_written and out_required must point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_static_position_solution_rejected_sats(
    solution: *const SidereonStaticPositionSolution,
    epoch_index: usize,
    out: *mut SidereonSppRejectedSat,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [solution]);
    ffi_boundary(
        "sidereon_static_position_solution_rejected_sats",
        SidereonStatus::Panic,
        || {
            let solution = c_try!(require_ref(
                solution,
                "sidereon_static_position_solution_rejected_sats",
                "solution"
            ));
            let Some(rows) = solution.inner.rejected_sats.get(epoch_index) else {
                set_last_error(format!(
                    "sidereon_static_position_solution_rejected_sats: epoch_index {epoch_index} out of range"
                ));
                return SidereonStatus::InvalidArgument;
            };
            let values: Vec<SidereonSppRejectedSat> = rows
                .iter()
                .map(|rejected| SidereonSppRejectedSat {
                    sat_id: satellite_token(rejected.satellite_id),
                    reason: spp_rejection_reason_to_c(rejected.reason),
                })
                .collect();
            c_try!(copy_prefix_to_c(
                "sidereon_static_position_solution_rejected_sats",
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

/// Copy static-position rejected satellites with strict-SSR size payloads.
/// The existing accessor remains ABI-compatible.
///
/// # Safety
/// `solution` must be a live handle and the output pointers must satisfy the
/// variable-length buffer contract.
#[no_mangle]
pub unsafe extern "C" fn sidereon_static_position_solution_rejected_sats_v2(
    solution: *const SidereonStaticPositionSolution,
    epoch_index: usize,
    out: *mut SidereonSppRejectedSatV2,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const FN: &str = "sidereon_static_position_solution_rejected_sats_v2";
    clear_outputs!([out_written, out_required; out => len], [solution]);
    ffi_boundary(FN, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(FN, out_written, out_required));
        let solution = c_try!(require_ref(solution, FN, "solution"));
        let Some(rows) = solution.inner.rejected_sats.get(epoch_index) else {
            set_last_error(format!("{FN}: epoch_index {epoch_index} out of range"));
            return SidereonStatus::InvalidArgument;
        };
        let values = super::spp::rejected_sats_v2_to_c(rows);
        c_try!(copy_prefix_to_c(
            FN,
            "out",
            &values,
            out,
            len,
            out_written,
            out_required
        ));
        SidereonStatus::Ok
    })
}

/// Copy leave-one-epoch-out diagnostics. Output uses the variable-length contract.
///
/// Safety: solution must be a live handle; out must point to len entries or be
/// NULL when len is 0; out_written and out_required must point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_static_position_solution_epoch_influence(
    solution: *const SidereonStaticPositionSolution,
    out: *mut SidereonStaticPositionEpochInfluence,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [solution]);
    ffi_boundary(
        "sidereon_static_position_solution_epoch_influence",
        SidereonStatus::Panic,
        || {
            let solution = c_try!(require_ref(
                solution,
                "sidereon_static_position_solution_epoch_influence",
                "solution"
            ));
            let values: Vec<SidereonStaticPositionEpochInfluence> = solution
                .inner
                .per_epoch_influence
                .iter()
                .map(epoch_influence_to_c)
                .collect();
            c_try!(copy_prefix_to_c(
                "sidereon_static_position_solution_epoch_influence",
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

/// Copy leave-one-satellite-out diagnostics by epoch. Output uses the
/// variable-length contract.
///
/// Safety: solution must be a live handle; out must point to len entries or be
/// NULL when len is 0; out_written and out_required must point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_static_position_solution_satellite_influence(
    solution: *const SidereonStaticPositionSolution,
    out: *mut SidereonStaticPositionSatelliteInfluence,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [solution]);
    ffi_boundary(
        "sidereon_static_position_solution_satellite_influence",
        SidereonStatus::Panic,
        || {
            let solution = c_try!(require_ref(
                solution,
                "sidereon_static_position_solution_satellite_influence",
                "solution"
            ));
            let values: Vec<SidereonStaticPositionSatelliteInfluence> = solution
                .inner
                .per_satellite_influence
                .iter()
                .map(satellite_influence_to_c)
                .collect();
            c_try!(copy_prefix_to_c(
                "sidereon_static_position_solution_satellite_influence",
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

/// Copy leave-one-satellite-out diagnostics grouped across epochs. Output uses
/// the variable-length contract.
///
/// Safety: solution must be a live handle; out must point to len entries or be
/// NULL when len is 0; out_written and out_required must point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_static_position_solution_satellite_batch_influence(
    solution: *const SidereonStaticPositionSolution,
    out: *mut SidereonStaticPositionSatelliteBatchInfluence,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [solution]);
    ffi_boundary(
        "sidereon_static_position_solution_satellite_batch_influence",
        SidereonStatus::Panic,
        || {
            let solution = c_try!(require_ref(
                solution,
                "sidereon_static_position_solution_satellite_batch_influence",
                "solution"
            ));
            let values: Vec<SidereonStaticPositionSatelliteBatchInfluence> = solution
                .inner
                .per_satellite_batch_influence
                .iter()
                .map(satellite_batch_influence_to_c)
                .collect();
            c_try!(copy_prefix_to_c(
                "sidereon_static_position_solution_satellite_batch_influence",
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

/// Release a static-position solution handle. Passing NULL is a no-op.
///
/// Safety: solution must be NULL or a live handle from a static-position solve
/// that has not already been freed.
#[no_mangle]
pub unsafe extern "C" fn sidereon_static_position_solution_free(
    solution: *mut SidereonStaticPositionSolution,
) {
    ffi_boundary("sidereon_static_position_solution_free", (), || {
        free_boxed(solution);
    });
}

#[allow(clippy::too_many_arguments)]
unsafe fn solve_static_position_common(
    fn_name: &str,
    source: &dyn EphemerisSource,
    epochs: *const SidereonStaticPositionEpoch,
    epoch_count: usize,
    options: *const SidereonStaticPositionOptions,
    out_error: *mut SidereonStaticPositionErrorKind,
    out_solution: *mut *mut SidereonStaticPositionSolution,
) -> SidereonStatus {
    c_try!(init_static_position_error(
        out_error,
        SidereonStaticPositionErrorKind::None
    ));
    let out_solution = c_try!(static_position_validation(
        out_error,
        require_out(out_solution, fn_name, "out_solution")
    ));
    *out_solution = ptr::null_mut();
    let options = c_try!(static_position_validation(
        out_error,
        static_options_from_c(fn_name, options)
    ));
    let (epochs, options) = c_try!(static_position_validation(
        out_error,
        static_epochs_from_c(fn_name, epochs, epoch_count, options)
    ));
    match core_solve_static(source, &epochs, options) {
        Ok(inner) => {
            write_boxed_handle(out_solution, SidereonStaticPositionSolution { inner });
            SidereonStatus::Ok
        }
        Err(err) => map_static_position_error(fn_name, err, out_error),
    }
}

unsafe fn init_static_position_error(
    out_error: *mut SidereonStaticPositionErrorKind,
    value: SidereonStaticPositionErrorKind,
) -> Result<(), SidereonStatus> {
    let out_error = require_out(out_error, "sidereon_static_position", "out_error")?;
    *out_error = value;
    Ok(())
}

pub(crate) unsafe fn static_position_validation<T>(
    out_error: *mut SidereonStaticPositionErrorKind,
    result: Result<T, SidereonStatus>,
) -> Result<T, SidereonStatus> {
    result.inspect_err(|_| {
        let _ =
            init_static_position_error(out_error, SidereonStaticPositionErrorKind::InvalidInput);
    })
}

/// The settings of a whole static solve that its epochs can state as well. One the
/// solve options leave at the default is taken from the epochs that state it.
struct StaticSharedSettings<'a> {
    fn_name: &'a str,
    qzss_clock: Option<sidereon_core::positioning::QzssClock>,
    troposphere_model: Option<sidereon_core::positioning::TroposphereModel>,
    validation: Option<SolutionValidationOptions>,
    coarse_search_seeds: Option<usize>,
}

impl<'a> StaticSharedSettings<'a> {
    fn new(fn_name: &'a str, options: &CoreStaticSolveOptions) -> Self {
        let default = CoreStaticSolveOptions::default();
        Self {
            fn_name,
            qzss_clock: (options.qzss_clock != default.qzss_clock).then_some(options.qzss_clock),
            troposphere_model: (options.troposphere_model != default.troposphere_model)
                .then_some(options.troposphere_model),
            validation: None,
            coarse_search_seeds: None,
        }
    }

    fn take<T: Copy + PartialEq>(
        fn_name: &str,
        index: usize,
        name: &str,
        shared: &mut Option<T>,
        stated: Option<T>,
    ) -> Result<(), SidereonStatus> {
        let Some(stated) = stated else {
            return Ok(());
        };
        let Some(before) = shared else {
            *shared = Some(stated);
            return Ok(());
        };
        if *before == stated {
            return Ok(());
        }
        Err(extra_invalid_arg(
            fn_name,
            format!(
                "epochs[{index}].{name} differs from the value stated in the solve options or by an earlier epoch"
            ),
        ))
    }

    /// Whether an epoch states robust reweighting, which only the solve options take.
    fn reject_robust(
        &self,
        index: usize,
        inputs: &SidereonSppInputsV2,
    ) -> Result<(), SidereonStatus> {
        if inputs.robust_enabled {
            return Err(extra_invalid_arg(
                self.fn_name,
                format!(
                    "epochs[{index}] must configure robust reweighting on the solve options, not per-epoch inputs"
                ),
            ));
        }
        Ok(())
    }

    fn take_policy(
        &mut self,
        index: usize,
        policy: &SidereonSppSolvePolicy,
    ) -> Result<(), SidereonStatus> {
        let stated = crate::solve::solve_policy_from_c(&epoch_name(self.fn_name, index), policy)?;
        let limits =
            !crate::spp::has_default_limits(policy.use_validation_options, &policy.validation);
        Self::take(
            self.fn_name,
            index,
            "policy.validation",
            &mut self.validation,
            limits.then_some(stated.validation),
        )?;
        Self::take(
            self.fn_name,
            index,
            "policy.coarse_search_seeds",
            &mut self.coarse_search_seeds,
            stated.coarse_search_seeds,
        )
    }

    /// The models of an epoch. One that does not correct the troposphere, or has no
    /// QZSS pseudorange, does not read the model in question.
    fn take_models(&mut self, index: usize, inputs: &SolveInputs) -> Result<(), SidereonStatus> {
        let default = SolveInputs::default();
        let qzss = inputs
            .observations
            .iter()
            .any(|observation| observation.satellite_id.system == GnssSystem::Qzss);
        Self::take(
            self.fn_name,
            index,
            "inputs.models.qzss_clock",
            &mut self.qzss_clock,
            (qzss && inputs.qzss_clock != default.qzss_clock).then_some(inputs.qzss_clock),
        )?;
        Self::take(
            self.fn_name,
            index,
            "inputs.models.troposphere_model",
            &mut self.troposphere_model,
            (inputs.corrections.troposphere
                && inputs.troposphere_model != default.troposphere_model)
                .then_some(inputs.troposphere_model),
        )
    }

    /// The options with the shared settings, and the weather of each epoch checked
    /// against the troposphere model of the solve.
    fn apply(
        self,
        options: CoreStaticSolveOptions,
        epochs: &[CoreStaticEpoch],
    ) -> Result<CoreStaticSolveOptions, SidereonStatus> {
        let validation = self.validation.unwrap_or(options.validation);
        let qzss_clock = self.qzss_clock.unwrap_or(options.qzss_clock);
        let troposphere_model = self.troposphere_model.unwrap_or(options.troposphere_model);
        for (index, epoch) in epochs.iter().enumerate() {
            crate::spp::reject_unread_weather(
                &epoch_name(self.fn_name, index),
                epoch.corrections,
                epoch.met,
                troposphere_model,
            )?;
        }
        Ok(options
            .with_validation(validation)
            .with_coarse_search_seeds(self.coarse_search_seeds)
            .with_qzss_clock(qzss_clock)
            .with_troposphere_model(troposphere_model))
    }
}

/// The options with the initial guess of the first epoch as the start where they state
/// none.
fn with_start(options: CoreStaticSolveOptions, guess: Option<[f64; 4]>) -> CoreStaticSolveOptions {
    let first = guess.map(|initial_guess| SolveInputs {
        initial_guess,
        ..SolveInputs::default()
    });
    options.with_start_of_first_epoch(first.as_slice())
}

/// The name of a function in the refusal of the inputs of one epoch, as in the batch
/// solves.
fn epoch_name(fn_name: &str, index: usize) -> String {
    format!("{fn_name} epoch {index}")
}

unsafe fn static_epochs_from_c(
    fn_name: &str,
    epochs: *const SidereonStaticPositionEpoch,
    epoch_count: usize,
    options: CoreStaticSolveOptions,
) -> Result<(Vec<CoreStaticEpoch>, CoreStaticSolveOptions), SidereonStatus> {
    let raw = require_slice(epochs, epoch_count, fn_name, "epochs")?;
    let mut out = Vec::with_capacity(raw.len());
    let mut start = None;
    let mut shared = StaticSharedSettings::new(fn_name, &options);
    for (idx, epoch) in raw.iter().enumerate() {
        shared.reject_robust(idx, &epoch.inputs)?;
        shared.take_policy(idx, &epoch.inputs.policy)?;
        let epoch_fn = epoch_name(fn_name, idx);
        let glonass_channels = glonass_channels_from_c(&epoch_fn, &epoch.inputs)?;
        let solve_inputs = build_spp_solve_inputs(
            &epoch_fn,
            &epoch.inputs.base,
            beidou_klobuchar_from_c(&epoch.inputs),
            None,
            glonass_channels,
        )?;
        let weights = static_weights_from_c(
            fn_name,
            idx,
            epoch.weights,
            epoch.weight_count,
            epoch.inputs.base.observation_count,
        )?;
        start.get_or_insert(solve_inputs.initial_guess);
        let mut core_epoch = CoreStaticEpoch::from_solve_inputs(solve_inputs);
        core_epoch.weights = weights;
        out.push(core_epoch);
    }
    let options = shared.apply(with_start(options, start), &out)?;
    Ok((out, options))
}

unsafe fn static_weights_from_c(
    fn_name: &str,
    idx: usize,
    weights: *const f64,
    weight_count: usize,
    observation_count: usize,
) -> Result<Option<Vec<f64>>, SidereonStatus> {
    let name = format!("epochs[{idx}].weights");
    let weights = crate::optional_list(weights, weight_count, fn_name, &name)?;
    if weights.is_some_and(|weights| weights.len() != observation_count) {
        set_last_error(format!(
            "{fn_name}: epochs[{idx}].weight_count must match observation_count"
        ));
        return Err(SidereonStatus::InvalidArgument);
    }
    Ok(weights.map(<[f64]>::to_vec))
}

unsafe fn static_epochs_v3_from_c(
    fn_name: &str,
    epochs: *const SidereonStaticPositionEpochV3,
    epoch_count: usize,
    solve_options: CoreStaticSolveOptions,
) -> Result<(Vec<CoreStaticEpoch>, CoreStaticSolveOptions), SidereonStatus> {
    let raw = require_slice(epochs, epoch_count, fn_name, "epochs")?;
    let mut out = Vec::with_capacity(raw.len());
    let mut start = None;
    let mut shared = StaticSharedSettings::new(fn_name, &solve_options);
    for (idx, epoch) in raw.iter().enumerate() {
        if epoch.abi_version != SIDEREON_STATIC_POSITION_EPOCH_V3_ABI_VERSION {
            set_last_error(format!(
                "{fn_name}: unsupported SidereonStaticPositionEpochV3 abi_version {} at epoch {idx}",
                epoch.abi_version
            ));
            return Err(SidereonStatus::InvalidArgument);
        }
        shared.reject_robust(idx, &epoch.inputs.base)?;
        shared.take_policy(idx, &epoch.inputs.base.policy)?;
        let solve_inputs =
            crate::spp::build_spp_solve_inputs_v3(&epoch_name(fn_name, idx), &epoch.inputs)?;
        shared.take_models(idx, &solve_inputs)?;
        let weights = static_weights_from_c(
            fn_name,
            idx,
            epoch.weights,
            epoch.weight_count,
            epoch.inputs.base.base.observation_count,
        )?;
        start.get_or_insert(solve_inputs.initial_guess);
        let mut core_epoch = CoreStaticEpoch::from_solve_inputs(solve_inputs);
        core_epoch.weights = weights;
        out.push(core_epoch);
    }
    let options = shared.apply(with_start(solve_options, start), &out)?;
    Ok((out, options))
}

unsafe fn static_options_from_c(
    fn_name: &str,
    options: *const SidereonStaticPositionOptions,
) -> Result<CoreStaticSolveOptions, SidereonStatus> {
    let options = match options.as_ref() {
        Some(options) => *options,
        None => {
            let defaults = CoreStaticSolveOptions::default();
            return Ok(defaults);
        }
    };
    if options.robust_enabled && options.robust.max_outer == 0 {
        set_last_error(format!("{fn_name}: robust.max_outer must be positive"));
        return Err(SidereonStatus::InvalidArgument);
    }
    let robust = options.robust_enabled.then(|| {
        RobustConfig::default()
            .with_huber_k(options.robust.huber_k)
            .with_scale_floor_m(options.robust.scale_floor_m)
            .with_max_outer(options.robust.max_outer)
            .with_outer_tol_m(options.robust.outer_tol_m)
    });
    Ok(CoreStaticSolveOptions::default()
        .with_initial_position_m(options.initial_position_m)
        .with_geodetic(options.with_geodetic)
        .with_robust(robust))
}

fn static_position_error_kind(err: &CoreStaticSolveError) -> SidereonStaticPositionErrorKind {
    match err {
        CoreStaticSolveError::EmptyEpochs => SidereonStaticPositionErrorKind::EmptyEpochs,
        CoreStaticSolveError::InvalidInput { .. } => SidereonStaticPositionErrorKind::InvalidInput,
        CoreStaticSolveError::EpochInput { .. } => SidereonStaticPositionErrorKind::EpochInput,
        CoreStaticSolveError::DuplicateObservation { .. } => {
            SidereonStaticPositionErrorKind::DuplicateObservation
        }
        CoreStaticSolveError::TooFewMeasurements { .. } => {
            SidereonStaticPositionErrorKind::TooFewMeasurements
        }
        CoreStaticSolveError::EphemerisLost { .. } => {
            SidereonStaticPositionErrorKind::EphemerisLost
        }
        CoreStaticSolveError::Singular(_) => SidereonStaticPositionErrorKind::Singular,
        CoreStaticSolveError::SelectionUnsettled { .. } => {
            SidereonStaticPositionErrorKind::SelectionUnsettled
        }
        CoreStaticSolveError::Ut1OutsideCoverage(_) => {
            SidereonStaticPositionErrorKind::Ut1OutsideCoverage
        }
    }
}

unsafe fn map_static_position_error(
    fn_name: &str,
    err: CoreStaticSolveError,
    out_error: *mut SidereonStaticPositionErrorKind,
) -> SidereonStatus {
    let kind = static_position_error_kind(&err);
    let _ = init_static_position_error(out_error, kind);
    set_last_error(format!("{fn_name}: {err}"));
    crate::engine_error::record_engine_error(
        crate::engine_error::SidereonEngineErrorFamily::StaticPositioning,
        fn_name,
        static_position_error_value(&err),
    );
    match kind {
        SidereonStaticPositionErrorKind::InvalidInput
        | SidereonStaticPositionErrorKind::EpochInput
        | SidereonStaticPositionErrorKind::DuplicateObservation
        | SidereonStaticPositionErrorKind::EmptyEpochs => SidereonStatus::InvalidArgument,
        SidereonStaticPositionErrorKind::Ut1OutsideCoverage => SidereonStatus::Ut1OutsideCoverage,
        _ => SidereonStatus::Solve,
    }
}

fn static_position_error_value(error: &CoreStaticSolveError) -> serde_json::Value {
    use sidereon_core::static_positioning::StaticSolveError as E;
    match error {
        E::EmptyEpochs => serde_json::json!({"kind": "empty_epochs", "fields": {}}),
        E::InvalidInput { field, kind } => crate::engine_error::spp_error_value(
            &sidereon_core::positioning::SppError::InvalidInput { field, kind: *kind },
        ),
        E::EpochInput {
            epoch_index,
            source,
        } => serde_json::json!({
            "kind": "epoch_input",
            "fields": {
                "epoch_index": epoch_index,
                "cause": crate::engine_error::spp_error_value(source),
            },
        }),
        E::DuplicateObservation {
            epoch_index,
            satellite,
        } => serde_json::json!({
            "kind": "duplicate_observation",
            "fields": {
                "epoch_index": epoch_index,
                "satellite_id": satellite.to_string(),
            },
        }),
        E::TooFewMeasurements { used, required } => serde_json::json!({
            "kind": "too_few_measurements",
            "fields": {"used": used, "required": required},
        }),
        E::EphemerisLost {
            epoch_index,
            satellite,
        } => serde_json::json!({
            "kind": "ephemeris_lost",
            "fields": {
                "epoch_index": epoch_index,
                "satellite_id": satellite.to_string(),
            },
        }),
        E::Singular(cause) => serde_json::json!({
            "kind": "singular",
            "fields": {
                "cause": crate::engine_error::least_squares_solve_error_value(cause),
            },
        }),
        E::SelectionUnsettled { passes } => serde_json::json!({
            "kind": "selection_unsettled",
            "fields": {"passes": passes},
        }),
        E::Ut1OutsideCoverage(reason) => serde_json::json!({
            "kind": "ut1_outside_coverage",
            "fields": {"reason": crate::engine_error::degrade_reason_name(*reason)},
        }),
    }
}

fn flatten_mat3(matrix: [[f64; 3]; 3]) -> [f64; 9] {
    [
        matrix[0][0],
        matrix[0][1],
        matrix[0][2],
        matrix[1][0],
        matrix[1][1],
        matrix[1][2],
        matrix[2][0],
        matrix[2][1],
        matrix[2][2],
    ]
}

fn static_solve_status_to_c(status: Status) -> SidereonSppSolveStatus {
    match status {
        Status::GradientTolerance => SidereonSppSolveStatus::GradientTolerance,
        Status::CostTolerance => SidereonSppSolveStatus::CostTolerance,
        Status::StepTolerance => SidereonSppSolveStatus::StepTolerance,
        Status::MaxEvaluations => SidereonSppSolveStatus::MaxEvaluations,
        Status::SelectionSettled => SidereonSppSolveStatus::SelectionSettled,
        Status::OuterBudgetExhausted => SidereonSppSolveStatus::OuterBudgetExhausted,
        Status::OuterOscillation => SidereonSppSolveStatus::OuterOscillation,
    }
}

fn empty_static_position_metadata() -> SidereonStaticPositionMetadata {
    SidereonStaticPositionMetadata {
        iterations: 0,
        converged: false,
        status: SidereonSppSolveStatus::MaxEvaluations,
        outer_iterations: 0,
        has_final_robust_scale_m: false,
        final_robust_scale_m: 0.0,
        used_measurements: 0,
        n_parameters: 0,
        redundancy: 0,
        geometry_quality: empty_geometry_quality(),
        ut1_degraded: SidereonUt1Degradation::None,
    }
}

fn static_metadata_to_c(
    metadata: &CoreStaticSolutionMetadata,
    geometry_quality: &CoreGeometryQuality,
) -> SidereonStaticPositionMetadata {
    SidereonStaticPositionMetadata {
        iterations: metadata.iterations,
        converged: metadata.converged,
        status: static_solve_status_to_c(metadata.status),
        outer_iterations: metadata.outer_iterations,
        has_final_robust_scale_m: metadata.final_robust_scale_m.is_some(),
        final_robust_scale_m: metadata.final_robust_scale_m.unwrap_or(0.0),
        used_measurements: metadata.used_measurements,
        n_parameters: metadata.n_parameters,
        redundancy: metadata.redundancy as i64,
        geometry_quality: geometry_quality_to_c(geometry_quality),
        ut1_degraded: SidereonUt1Degradation::from_core(metadata.ut1_degraded),
    }
}

fn static_clock_to_c(clock: &CoreStaticClockBias) -> SidereonStaticPositionClockBias {
    SidereonStaticPositionClockBias {
        epoch_index: clock.epoch_index,
        system: gnss_system_to_c(clock.system),
        clock_s: clock.clock_s,
    }
}

fn static_residual_to_c(residual: &CoreStaticResidual) -> SidereonStaticPositionResidual {
    SidereonStaticPositionResidual {
        epoch_index: residual.epoch_index,
        sat_id: satellite_token(residual.satellite_id),
        residual_m: residual.residual_m,
        base_weight: residual.base_weight,
        effective_weight: residual.effective_weight,
        robust_weight_ratio: residual.robust_weight_ratio,
    }
}

fn spp_rejection_reason_to_c(reason: CoreSppRejectionReason) -> SidereonSppRejectionReason {
    match reason {
        CoreSppRejectionReason::NonFinitePseudorange => {
            SidereonSppRejectionReason::NonFinitePseudorange
        }
        CoreSppRejectionReason::NonPositivePseudorange => {
            SidereonSppRejectionReason::NonPositivePseudorange
        }
        CoreSppRejectionReason::NoEphemeris => SidereonSppRejectionReason::NoEphemeris,
        CoreSppRejectionReason::LowElevation => SidereonSppRejectionReason::LowElevation,
        CoreSppRejectionReason::SbasWithdrawn => SidereonSppRejectionReason::SbasWithdrawn,
        CoreSppRejectionReason::SbasIonoUncovered => SidereonSppRejectionReason::SbasIonoUncovered,
        CoreSppRejectionReason::IonosphereCarrierUnresolved => {
            SidereonSppRejectionReason::IonosphereCarrierUnresolved
        }
        CoreSppRejectionReason::SsrCorrectionExceedsLimit(_) => {
            SidereonSppRejectionReason::SsrCorrectionExceedsLimit
        }
    }
}

fn influence_status_to_c(
    status: CoreStaticInfluenceStatus,
) -> SidereonStaticPositionInfluenceStatus {
    match status {
        CoreStaticInfluenceStatus::Solved => SidereonStaticPositionInfluenceStatus::Solved,
        CoreStaticInfluenceStatus::TooFewMeasurements => {
            SidereonStaticPositionInfluenceStatus::TooFewMeasurements
        }
        CoreStaticInfluenceStatus::SingularGeometry => {
            SidereonStaticPositionInfluenceStatus::SingularGeometry
        }
        CoreStaticInfluenceStatus::InvalidInput => {
            SidereonStaticPositionInfluenceStatus::InvalidInput
        }
        CoreStaticInfluenceStatus::EphemerisUnavailable => {
            SidereonStaticPositionInfluenceStatus::EphemerisUnavailable
        }
        CoreStaticInfluenceStatus::SolveFailed => {
            SidereonStaticPositionInfluenceStatus::SolveFailed
        }
    }
}

fn optional_delta(delta: Option<[f64; 3]>) -> (bool, [f64; 3]) {
    match delta {
        Some(delta) => (true, delta),
        None => (false, [0.0; 3]),
    }
}

fn epoch_influence_to_c(
    influence: &CoreStaticEpochInfluence,
) -> SidereonStaticPositionEpochInfluence {
    let (has_delta, delta) = optional_delta(influence.position_delta_m);
    SidereonStaticPositionEpochInfluence {
        epoch_index: influence.epoch_index,
        omitted_measurements: influence.omitted_measurements,
        status: influence_status_to_c(influence.status),
        has_position_delta_m: has_delta,
        position_delta_m: delta,
        position_delta_norm_m: influence.position_delta_norm_m.unwrap_or(0.0),
        has_residual_rms_m: influence.residual_rms_m.is_some(),
        residual_rms_m: influence.residual_rms_m.unwrap_or(0.0),
        min_robust_weight_ratio: influence.min_robust_weight_ratio,
    }
}

fn satellite_influence_to_c(
    influence: &CoreStaticSatelliteInfluence,
) -> SidereonStaticPositionSatelliteInfluence {
    let (has_delta, delta) = optional_delta(influence.position_delta_m);
    SidereonStaticPositionSatelliteInfluence {
        epoch_index: influence.epoch_index,
        sat_id: satellite_token(influence.satellite_id),
        status: influence_status_to_c(influence.status),
        has_position_delta_m: has_delta,
        position_delta_m: delta,
        position_delta_norm_m: influence.position_delta_norm_m.unwrap_or(0.0),
        has_residual_rms_m: influence.residual_rms_m.is_some(),
        residual_rms_m: influence.residual_rms_m.unwrap_or(0.0),
        residual_m: influence.residual_m,
        base_weight: influence.base_weight,
        effective_weight: influence.effective_weight,
        robust_weight_ratio: influence.robust_weight_ratio,
    }
}

fn satellite_batch_influence_to_c(
    influence: &CoreStaticSatelliteBatchInfluence,
) -> SidereonStaticPositionSatelliteBatchInfluence {
    let (has_delta, delta) = optional_delta(influence.position_delta_m);
    SidereonStaticPositionSatelliteBatchInfluence {
        sat_id: satellite_token(influence.satellite_id),
        omitted_measurements: influence.omitted_measurements,
        status: influence_status_to_c(influence.status),
        has_position_delta_m: has_delta,
        position_delta_m: delta,
        position_delta_norm_m: influence.position_delta_norm_m.unwrap_or(0.0),
        has_residual_rms_m: influence.residual_rms_m.is_some(),
        residual_rms_m: influence.residual_rms_m.unwrap_or(0.0),
        min_robust_weight_ratio: influence.min_robust_weight_ratio,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::MaybeUninit;

    #[derive(Debug, Clone)]
    struct FixedEphemeris {
        positions: BTreeMap<GnssSatelliteId, [f64; 3]>,
    }

    impl EphemerisSource for FixedEphemeris {
        fn position_clock_at_j2000_s(
            &self,
            sat: GnssSatelliteId,
            _t_j2000_s: f64,
        ) -> Option<([f64; 3], f64)> {
            self.positions
                .get(&sat)
                .copied()
                .map(|position| (position, 0.0))
        }
    }

    const TRUTH: [f64; 3] = [6_378_137.0, 0.0, 0.0];
    const RANGE_M: f64 = 20_200_000.0;

    fn gps(prn: u8) -> GnssSatelliteId {
        GnssSatelliteId::new(GnssSystem::Gps, prn).expect("valid GPS id")
    }

    fn zero_klobuchar() -> KlobucharCoeffs {
        KlobucharCoeffs {
            alpha: [0.0; 4],
            beta: [0.0; 4],
        }
    }

    fn sat_position(azimuth_deg: f64, elevation_deg: f64) -> [f64; 3] {
        let los = line_of_sight_from_az_el_deg(
            azimuth_deg,
            elevation_deg,
            Wgs84Geodetic {
                lat_rad: 0.0,
                lon_rad: 0.0,
                height_m: 0.0,
            },
        )
        .expect("valid line of sight");
        [
            TRUTH[0] + RANGE_M * los.e_x,
            TRUTH[1] + RANGE_M * los.e_y,
            TRUTH[2] + RANGE_M * los.e_z,
        ]
    }

    fn epoch_angles(epoch_index: usize) -> Vec<(f64, f64)> {
        match epoch_index {
            0 => vec![
                (0.0, 58.0),
                (60.0, 47.0),
                (130.0, 42.0),
                (210.0, 53.0),
                (300.0, 38.0),
                (20.0, 32.0),
            ],
            _ => vec![
                (25.0, 55.0),
                (90.0, 44.0),
                (155.0, 49.0),
                (240.0, 36.0),
                (315.0, 46.0),
                (350.0, 31.0),
            ],
        }
    }

    fn make_store(epoch_count: usize) -> FixedEphemeris {
        let mut positions = BTreeMap::new();
        for epoch_index in 0..epoch_count {
            for (sat_index, (azimuth_deg, elevation_deg)) in
                epoch_angles(epoch_index).into_iter().enumerate()
            {
                let sat = gps((epoch_index * 10 + sat_index + 1) as u8);
                positions.insert(sat, sat_position(azimuth_deg, elevation_deg));
            }
        }
        FixedEphemeris { positions }
    }

    fn geometric_range(position: [f64; 3]) -> f64 {
        ((position[0] - TRUTH[0]).powi(2)
            + (position[1] - TRUTH[1]).powi(2)
            + (position[2] - TRUTH[2]).powi(2))
        .sqrt()
    }

    fn make_epoch(eph: &FixedEphemeris, epoch_index: usize, clock_m: f64) -> CoreStaticEpoch {
        let measurements = epoch_angles(epoch_index)
            .into_iter()
            .enumerate()
            .map(|(sat_index, _)| {
                let sat = gps((epoch_index * 10 + sat_index + 1) as u8);
                let position = eph.positions[&sat];
                Observation {
                    satellite_id: sat,
                    pseudorange_m: geometric_range(position) + clock_m,
                }
            })
            .collect();
        CoreStaticEpoch {
            measurements,
            weights: None,
            t_rx_j2000_s: 1000.0 + epoch_index as f64 * 30.0,
            t_rx_second_of_day_s: 12_000.0,
            day_of_year: 120.0 + epoch_index as f64,
            clock_initial_m: 0.0,
            corrections: Corrections::NONE,
            klobuchar: zero_klobuchar(),
            beidou_klobuchar: None,
            galileo_nequick: None,
            sbas_iono: None,
            glonass_channels: BTreeMap::new(),
            met: SurfaceMet::default(),
            pseudorange_code: sidereon_core::positioning::PseudorangeCode::SingleFrequency,
        }
    }

    fn options() -> CoreStaticSolveOptions {
        let mut o = CoreStaticSolveOptions::default();
        o.initial_position_m = [TRUTH[0] + 120.0, TRUTH[1] - 80.0, TRUTH[2] + 50.0];
        o.with_geodetic = true;
        o.robust = None;
        o
    }

    fn c_options(options: CoreStaticSolveOptions) -> SidereonStaticPositionOptions {
        SidereonStaticPositionOptions {
            initial_position_m: options.initial_position_m,
            with_geodetic: options.with_geodetic,
            robust_enabled: false,
            robust: default_robust_config(),
        }
    }

    fn c_epoch_inputs(
        core_epochs: &[CoreStaticEpoch],
    ) -> (
        Vec<Vec<CString>>,
        Vec<Vec<SidereonObservation>>,
        Vec<SidereonStaticPositionEpoch>,
    ) {
        let mut tokens = Vec::new();
        let mut observations = Vec::new();
        for epoch in core_epochs {
            let epoch_tokens = epoch
                .measurements
                .iter()
                .map(|obs| CString::new(obs.satellite_id.to_string()).expect("sat token"))
                .collect::<Vec<_>>();
            let epoch_observations = epoch
                .measurements
                .iter()
                .zip(&epoch_tokens)
                .map(|(obs, token)| SidereonObservation {
                    sat_id: token.as_ptr(),
                    pseudorange_m: obs.pseudorange_m,
                })
                .collect::<Vec<_>>();
            tokens.push(epoch_tokens);
            observations.push(epoch_observations);
        }

        let mut c_epochs = Vec::new();
        for (idx, epoch) in core_epochs.iter().enumerate() {
            let mut inputs = MaybeUninit::<SidereonSppInputsV2>::uninit();
            let status = unsafe { sidereon_spp_inputs_v2_init(inputs.as_mut_ptr()) };
            assert_eq!(status, SidereonStatus::Ok);
            let mut inputs = unsafe { inputs.assume_init() };
            inputs.base = SidereonSppInputs {
                observations: observations[idx].as_ptr(),
                observation_count: observations[idx].len(),
                t_rx_j2000_s: epoch.t_rx_j2000_s,
                t_rx_second_of_day_s: epoch.t_rx_second_of_day_s,
                day_of_year: epoch.day_of_year,
                initial_guess: [
                    TRUTH[0] + 120.0,
                    TRUTH[1] - 80.0,
                    TRUTH[2] + 50.0,
                    epoch.clock_initial_m,
                ],
                ionosphere: false,
                troposphere: false,
                klobuchar_alpha: [0.0; 4],
                klobuchar_beta: [0.0; 4],
                pressure_hpa: SurfaceMet::default().pressure_hpa,
                temperature_k: SurfaceMet::default().temperature_k,
                relative_humidity: SurfaceMet::default().relative_humidity,
                with_geodetic: true,
                pseudorange_code: pseudorange_code_to_c(epoch.pseudorange_code),
            };
            c_epochs.push(SidereonStaticPositionEpoch {
                inputs,
                weights: ptr::null(),
                weight_count: 0,
            });
        }
        (tokens, observations, c_epochs)
    }

    fn assert_same_bits(got: f64, want: f64) {
        assert_eq!(got.to_bits(), want.to_bits(), "got {got:e}, want {want:e}");
    }

    fn flatten_state(matrix: &[Vec<f64>]) -> Vec<f64> {
        matrix.iter().flat_map(|row| row.iter().copied()).collect()
    }

    #[test]
    fn static_position_solution_matches_core_reference() {
        let eph = make_store(2);
        let core_epochs = vec![make_epoch(&eph, 0, 12.0), make_epoch(&eph, 1, 16.0)];
        let core_options = options();
        let expected =
            core_solve_static(&eph, &core_epochs, core_options).expect("core static solve");

        let (_tokens, _observations, c_epochs) = c_epoch_inputs(&core_epochs);
        let c_options = c_options(core_options);
        let mut error = SidereonStaticPositionErrorKind::None;
        let mut solution = ptr::null_mut();
        let status = unsafe {
            solve_static_position_common(
                "test_static_position",
                &eph,
                c_epochs.as_ptr(),
                c_epochs.len(),
                &c_options,
                &mut error,
                &mut solution,
            )
        };
        assert_eq!(status, SidereonStatus::Ok);
        assert_eq!(error, SidereonStaticPositionErrorKind::None);
        assert!(!solution.is_null());

        let mut position = [0.0; 3];
        let status = unsafe {
            sidereon_static_position_solution_position(solution, position.as_mut_ptr(), 3)
        };
        assert_eq!(status, SidereonStatus::Ok);
        for (got, want) in position.iter().zip(expected.position.as_array()) {
            assert_same_bits(*got, want);
        }

        let mut geodetic = empty_geodetic();
        let mut present = false;
        let status = unsafe {
            sidereon_static_position_solution_geodetic(solution, &mut geodetic, &mut present)
        };
        assert_eq!(status, SidereonStatus::Ok);
        assert_eq!(present, expected.geodetic.is_some());
        let expected_geodetic = expected.geodetic.expect("geodetic");
        assert_same_bits(geodetic.lat_rad, expected_geodetic.lat_rad);
        assert_same_bits(geodetic.lon_rad, expected_geodetic.lon_rad);
        assert_same_bits(geodetic.height_m, expected_geodetic.height_m);

        let mut metadata = empty_static_position_metadata();
        let status = unsafe { sidereon_static_position_solution_metadata(solution, &mut metadata) };
        assert_eq!(status, SidereonStatus::Ok);
        assert_eq!(metadata.iterations, expected.metadata.iterations);
        assert_eq!(metadata.converged, expected.metadata.converged);
        assert_eq!(
            metadata.status,
            static_solve_status_to_c(expected.metadata.status)
        );
        assert_eq!(
            metadata.used_measurements,
            expected.metadata.used_measurements
        );
        assert_eq!(metadata.n_parameters, expected.metadata.n_parameters);
        assert_eq!(metadata.redundancy, expected.metadata.redundancy as i64);

        let mut ecef = [0.0; 9];
        let status = unsafe {
            sidereon_static_position_solution_position_covariance_ecef_m2(
                solution,
                ecef.as_mut_ptr(),
                9,
            )
        };
        assert_eq!(status, SidereonStatus::Ok);
        for (got, want) in ecef
            .iter()
            .zip(flatten_mat3(expected.covariance.position_ecef_m2))
        {
            assert_same_bits(*got, want);
        }

        let expected_state = flatten_state(&expected.covariance.state_m2);
        let mut written = 0usize;
        let mut required = 0usize;
        let status = unsafe {
            sidereon_static_position_solution_state_covariance_m2(
                solution,
                ptr::null_mut(),
                0,
                &mut written,
                &mut required,
            )
        };
        assert_eq!(status, SidereonStatus::Ok);
        assert_eq!(written, 0);
        assert_eq!(required, expected_state.len());
        let mut state = vec![0.0; required];
        let status = unsafe {
            sidereon_static_position_solution_state_covariance_m2(
                solution,
                state.as_mut_ptr(),
                state.len(),
                &mut written,
                &mut required,
            )
        };
        assert_eq!(status, SidereonStatus::Ok);
        assert_eq!(written, expected_state.len());
        for (got, want) in state.iter().zip(expected_state) {
            assert_same_bits(*got, want);
        }

        let mut clock_required = 0usize;
        let status = unsafe {
            sidereon_static_position_solution_clock_biases(
                solution,
                ptr::null_mut(),
                0,
                &mut written,
                &mut clock_required,
            )
        };
        assert_eq!(status, SidereonStatus::Ok);
        assert_eq!(clock_required, expected.per_epoch_clock.len());
        let mut clocks = vec![
            SidereonStaticPositionClockBias {
                epoch_index: 0,
                system: SidereonGnssSystem::Gps,
                clock_s: 0.0,
            };
            clock_required
        ];
        let status = unsafe {
            sidereon_static_position_solution_clock_biases(
                solution,
                clocks.as_mut_ptr(),
                clocks.len(),
                &mut written,
                &mut clock_required,
            )
        };
        assert_eq!(status, SidereonStatus::Ok);
        for (got, want) in clocks.iter().zip(&expected.per_epoch_clock) {
            assert_eq!(got.epoch_index, want.epoch_index);
            assert_eq!(got.system, gnss_system_to_c(want.system));
            assert_same_bits(got.clock_s, want.clock_s);
        }

        let mut residual_required = 0usize;
        let status = unsafe {
            sidereon_static_position_solution_residuals(
                solution,
                ptr::null_mut(),
                0,
                &mut written,
                &mut residual_required,
            )
        };
        assert_eq!(status, SidereonStatus::Ok);
        assert_eq!(residual_required, expected.residuals_m.len());

        let mut influence_required = 0usize;
        let status = unsafe {
            sidereon_static_position_solution_epoch_influence(
                solution,
                ptr::null_mut(),
                0,
                &mut written,
                &mut influence_required,
            )
        };
        assert_eq!(status, SidereonStatus::Ok);
        assert_eq!(influence_required, expected.per_epoch_influence.len());

        unsafe { sidereon_static_position_solution_free(solution) };
    }

    #[test]
    fn static_position_pre_core_validation_sets_typed_error() {
        let eph = make_store(1);
        let core_epochs = vec![make_epoch(&eph, 0, 12.0)];
        let (_tokens, _observations, mut c_epochs) = c_epoch_inputs(&core_epochs);

        let mut invalid_options = c_options(options());
        invalid_options.robust_enabled = true;
        invalid_options.robust.max_outer = 0;
        let mut error = SidereonStaticPositionErrorKind::None;
        let mut solution = ptr::null_mut();
        let status = unsafe {
            solve_static_position_common(
                "test_static_position_invalid_options",
                &eph,
                c_epochs.as_ptr(),
                c_epochs.len(),
                &invalid_options,
                &mut error,
                &mut solution,
            )
        };
        assert_eq!(status, SidereonStatus::InvalidArgument);
        assert_eq!(error, SidereonStaticPositionErrorKind::InvalidInput);
        assert!(solution.is_null());

        let weight = 1.0;
        c_epochs[0].weights = &weight;
        assert_eq!(c_epochs[0].weight_count, 0);
        let status = unsafe {
            solve_static_position_common(
                "test_static_position_empty_weights",
                &eph,
                c_epochs.as_ptr(),
                c_epochs.len(),
                &c_options(options()),
                &mut error,
                &mut solution,
            )
        };
        assert_eq!(status, SidereonStatus::InvalidArgument);
        assert_eq!(error, SidereonStaticPositionErrorKind::InvalidInput);
        assert!(solution.is_null());

        c_epochs[0].weight_count = 1;
        let valid_options = c_options(options());
        error = SidereonStaticPositionErrorKind::None;
        let status = unsafe {
            solve_static_position_common(
                "test_static_position_bad_weights",
                &eph,
                c_epochs.as_ptr(),
                c_epochs.len(),
                &valid_options,
                &mut error,
                &mut solution,
            )
        };
        assert_eq!(status, SidereonStatus::InvalidArgument);
        assert_eq!(error, SidereonStaticPositionErrorKind::InvalidInput);
        assert!(solution.is_null());
    }

    #[test]
    fn empty_static_solve_records_the_core_error_in_the_public_payload_slot() {
        crate::engine_error::clear_engine_error();
        let eph = make_store(1);
        let valid_options = c_options(options());
        let mut error = SidereonStaticPositionErrorKind::None;
        let mut solution = ptr::null_mut();
        let status = unsafe {
            solve_static_position_common(
                "test_static_position_empty_epochs",
                &eph,
                ptr::null(),
                0,
                &valid_options,
                &mut error,
                &mut solution,
            )
        };
        assert_eq!(status, SidereonStatus::InvalidArgument);
        assert_eq!(error, SidereonStaticPositionErrorKind::EmptyEpochs);
        assert!(solution.is_null());

        let mut info = MaybeUninit::<crate::SidereonEngineErrorInfo>::uninit();
        assert_eq!(
            unsafe { crate::sidereon_last_engine_error_info(info.as_mut_ptr()) },
            SidereonStatus::Ok
        );
        let info = unsafe { info.assume_init() };
        assert_eq!(
            info.family,
            crate::SidereonEngineErrorFamily::StaticPositioning
        );
        assert!(info.payload_len > 0);

        let mut written = 0usize;
        let mut required = 0usize;
        assert_eq!(
            unsafe {
                crate::sidereon_last_engine_error_payload(
                    ptr::null_mut(),
                    0,
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(written, 0);
        assert_eq!(required, info.payload_len);
        let mut payload = vec![0u8; required];
        assert_eq!(
            unsafe {
                crate::sidereon_last_engine_error_payload(
                    payload.as_mut_ptr(),
                    payload.len(),
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(written, required);
        let value: serde_json::Value = serde_json::from_slice(&payload).expect("JSON payload");
        assert_eq!(value["family"], "static_positioning");
        assert_eq!(value["operation"], "test_static_position_empty_epochs");
        assert_eq!(value["error"]["kind"], "empty_epochs");
        assert_eq!(value["error"]["fields"], serde_json::json!({}));
    }

    #[test]
    fn static_position_error_mapper_preserves_every_variant_and_nested_cause() {
        use sidereon_core::astro::math::least_squares::SolveError as LeastSquaresError;
        use sidereon_core::positioning::{SppError, SppInputErrorKind};

        let cases = [
            (
                CoreStaticSolveError::EmptyEpochs,
                serde_json::json!({"kind":"empty_epochs", "fields":{}}),
            ),
            (
                CoreStaticSolveError::InvalidInput {
                    field: "pressure_hpa",
                    kind: SppInputErrorKind::NotPositive,
                },
                serde_json::json!({
                    "kind":"invalid_input",
                    "fields":{"field":"pressure_hpa", "kind":"not_positive"}
                }),
            ),
            (
                CoreStaticSolveError::EpochInput {
                    epoch_index: 2,
                    source: SppError::TooFewSatellites {
                        used: 0,
                        required: 4,
                    },
                },
                serde_json::json!({
                    "kind":"epoch_input",
                    "fields":{
                        "epoch_index":2,
                        "cause":{"kind":"too_few_satellites", "fields":{"used":0, "required":4}}
                    }
                }),
            ),
            (
                CoreStaticSolveError::DuplicateObservation {
                    epoch_index: 3,
                    satellite: gps(7),
                },
                serde_json::json!({
                    "kind":"duplicate_observation",
                    "fields":{"epoch_index":3, "satellite_id":"G07"}
                }),
            ),
            (
                CoreStaticSolveError::TooFewMeasurements {
                    used: 5,
                    required: 6,
                },
                serde_json::json!({
                    "kind":"too_few_measurements",
                    "fields":{"used":5, "required":6}
                }),
            ),
            (
                CoreStaticSolveError::EphemerisLost {
                    epoch_index: 4,
                    satellite: gps(9),
                },
                serde_json::json!({
                    "kind":"ephemeris_lost",
                    "fields":{"epoch_index":4, "satellite_id":"G09"}
                }),
            ),
            (
                CoreStaticSolveError::Singular(LeastSquaresError::SingularJacobian),
                serde_json::json!({
                    "kind":"singular",
                    "fields":{"cause":{"kind":"singular_jacobian", "fields":{}}}
                }),
            ),
            (
                CoreStaticSolveError::SelectionUnsettled { passes: 5 },
                serde_json::json!({
                    "kind":"selection_unsettled",
                    "fields":{"passes":5}
                }),
            ),
            (
                CoreStaticSolveError::Ut1OutsideCoverage(
                    sidereon_core::astro::time::DegradeReason::AfterCoverage,
                ),
                serde_json::json!({
                    "kind":"ut1_outside_coverage",
                    "fields":{"reason":"after_coverage"}
                }),
            ),
        ];

        for (error, expected) in cases {
            assert_eq!(static_position_error_value(&error), expected);
        }
    }

    #[test]
    fn static_position_v3_exposes_galileo_nequick_and_models_matching_engine_bitwise() {
        let sp3_bytes =
            include_bytes!("../tests/fixtures/sp3/GRG0MGXFIN_20201760000_01D_15M_ORB.SP3");
        let sp3 = SidereonSp3::new(
            Sp3::parse(sp3_bytes)
                .unwrap()
                .with_interpolation_options(Sp3InterpolationOptions::default()),
        );
        let nav_bytes = include_bytes!("../tests/fixtures/nav/ESBC00DNK_R_20201770000_01D_MN.rnx");
        let mut broadcast_handle = ptr::null_mut();
        assert_eq!(
            unsafe {
                crate::broadcast::sidereon_broadcast_ephemeris_parse_nav(
                    nav_bytes.as_ptr(),
                    nav_bytes.len(),
                    &mut broadcast_handle,
                )
            },
            SidereonStatus::Ok
        );
        let broadcast_ref = unsafe { &*broadcast_handle };

        let rx_true = [3_582_105.0_f64, 532_590.0, 5_232_754.0];
        let t_rx_sp3 = 646_272_000.0 + 3600.0;
        let mut core_obs = Vec::new();
        for sys in [GnssSystem::Gps, GnssSystem::Galileo] {
            for prn in 1..=36 {
                let Ok(sat) = GnssSatelliteId::new(sys, prn) else {
                    continue;
                };
                if let Ok(pred) = observables_predict(
                    &sp3.inner,
                    sat,
                    rx_true,
                    t_rx_sp3,
                    PredictOptions::default(),
                ) {
                    if pred.elevation_deg > 12.0 {
                        let pr = pred.geometric_range_m
                            - pred.sat_clock_s.unwrap_or(0.0) * sidereon_core::constants::C_M_S
                            + 12.0;
                        core_obs.push(Observation {
                            satellite_id: sat,
                            pseudorange_m: pr,
                        });
                    }
                }
            }
        }
        assert!(core_obs
            .iter()
            .any(|o| o.satellite_id.system == GnssSystem::Galileo));
        assert!(core_obs.len() >= 6);

        let sat_c: Vec<std::ffi::CString> = core_obs
            .iter()
            .map(|o| std::ffi::CString::new(o.satellite_id.to_string()).unwrap())
            .collect();
        let c_obs: Vec<SidereonObservation> = core_obs
            .iter()
            .zip(&sat_c)
            .map(|(o, s)| SidereonObservation {
                sat_id: s.as_ptr(),
                pseudorange_m: o.pseudorange_m,
            })
            .collect();

        unsafe {
            let mut ep = std::mem::MaybeUninit::<SidereonStaticPositionEpochV3>::uninit();
            assert_eq!(
                sidereon_static_position_epoch_v3_init(ep.as_mut_ptr()),
                SidereonStatus::Ok
            );
            let mut ep = ep.assume_init();
            ep.inputs.base.base.observations = c_obs.as_ptr();
            ep.inputs.base.base.observation_count = c_obs.len();
            ep.inputs.base.base.t_rx_j2000_s = t_rx_sp3;
            ep.inputs.base.base.t_rx_second_of_day_s = 3600.0;
            ep.inputs.base.base.day_of_year = 176.0;
            ep.inputs.base.base.ionosphere = true;
            ep.inputs.base.base.troposphere = true;
            ep.inputs.base.base.klobuchar_alpha = KlobucharCoeffs::GPS_2004_01_01.alpha;
            ep.inputs.base.base.klobuchar_beta = KlobucharCoeffs::GPS_2004_01_01.beta;
            ep.inputs.galileo_nequick = SidereonGalileoNequickCoeffs {
                present: true,
                ai0: 63.7,
                ai1: 0.0,
                ai2: 0.0,
            };

            let mut opts = std::mem::MaybeUninit::<SidereonStaticPositionOptionsV2>::uninit();
            assert_eq!(
                sidereon_static_position_options_v2_init(opts.as_mut_ptr()),
                SidereonStatus::Ok
            );
            let mut opts = opts.assume_init();
            opts.base.initial_position_m = [rx_true[0] + 50.0, rx_true[1] - 50.0, rx_true[2]];
            opts.base.with_geodetic = true;
            opts.models.troposphere_model = SidereonTroposphereModel::SaastamoinenNiell as u32;
            opts.models.qzss_clock = SidereonQzssClock::Separate as u32;

            let core_si = SolveInputs {
                observations: core_obs.clone(),
                t_rx_j2000_s: t_rx_sp3,
                t_rx_second_of_day_s: 3600.0,
                day_of_year: 176.0,
                corrections: Corrections {
                    ionosphere: true,
                    troposphere: true,
                },
                klobuchar: KlobucharCoeffs::GPS_2004_01_01,
                galileo_nequick: Some(GalileoNequickCoeffs {
                    ai0: 63.7,
                    ai1: 0.0,
                    ai2: 0.0,
                }),
                ..SolveInputs::default()
            };
            let core_ep_nequick = CoreStaticEpoch::from_solve_inputs(core_si.clone());
            let mut core_si_no_nequick = core_si;
            core_si_no_nequick.galileo_nequick = None;
            let core_ep_klob = CoreStaticEpoch::from_solve_inputs(core_si_no_nequick);

            let mut core_opts = CoreStaticSolveOptions::default();
            core_opts.initial_position_m = opts.base.initial_position_m;
            core_opts.with_geodetic = true;
            core_opts.troposphere_model =
                sidereon_core::positioning::TroposphereModel::SaastamoinenNiell;
            core_opts.qzss_clock = sidereon_core::positioning::QzssClock::Separate;

            let expected_nequick =
                core_solve_static(&sp3.inner, &[core_ep_nequick], core_opts).unwrap();
            let expected_klob = core_solve_static(&sp3.inner, &[core_ep_klob], core_opts).unwrap();
            assert_ne!(
                expected_nequick.position.x_m.to_bits(),
                expected_klob.position.x_m.to_bits()
            );

            let mut err_kind = SidereonStaticPositionErrorKind::None;
            let mut sol = ptr::null_mut();
            assert_eq!(
                sidereon_solve_static_position_sp3_v3(&sp3, &ep, 1, &opts, &mut err_kind, &mut sol),
                SidereonStatus::Ok
            );
            assert_eq!(err_kind, SidereonStaticPositionErrorKind::None);
            let mut pos = [0.0_f64; 3];
            assert_eq!(
                sidereon_static_position_solution_position(sol, pos.as_mut_ptr(), 3),
                SidereonStatus::Ok
            );
            assert_eq!(pos[0].to_bits(), expected_nequick.position.x_m.to_bits());
            assert_eq!(pos[1].to_bits(), expected_nequick.position.y_m.to_bits());
            assert_eq!(pos[2].to_bits(), expected_nequick.position.z_m.to_bits());
            sidereon_static_position_solution_free(sol);

            // Also verify broadcast V3 with NULL options (default options) matches engine bit-for-bit.
            let t_rx_bc = 646_358_400.0;
            let mut bc_obs = Vec::new();
            for prn in 1..=32 {
                let sat = GnssSatelliteId::new(GnssSystem::Gps, prn).unwrap();
                if let Ok(pred) = observables_predict(
                    broadcast_ref.inner.as_ref(),
                    sat,
                    rx_true,
                    t_rx_bc,
                    PredictOptions::default(),
                ) {
                    if pred.elevation_deg > 12.0 {
                        let pr = pred.geometric_range_m
                            - pred.sat_clock_s.unwrap_or(0.0) * sidereon_core::constants::C_M_S;
                        bc_obs.push(Observation {
                            satellite_id: sat,
                            pseudorange_m: pr,
                        });
                    }
                }
            }
            assert!(bc_obs.len() >= 5);
            let bc_sat_c: Vec<std::ffi::CString> = bc_obs
                .iter()
                .map(|o| std::ffi::CString::new(o.satellite_id.to_string()).unwrap())
                .collect();
            let bc_c_obs: Vec<SidereonObservation> = bc_obs
                .iter()
                .zip(&bc_sat_c)
                .map(|(o, s)| SidereonObservation {
                    sat_id: s.as_ptr(),
                    pseudorange_m: o.pseudorange_m,
                })
                .collect();
            let mut bc_ep = ep;
            bc_ep.inputs.base.base.observations = bc_c_obs.as_ptr();
            bc_ep.inputs.base.base.observation_count = bc_c_obs.len();
            bc_ep.inputs.base.base.t_rx_j2000_s = t_rx_bc;
            bc_ep.inputs.base.base.ionosphere = false;
            bc_ep.inputs.base.base.troposphere = false;
            bc_ep.inputs.galileo_nequick.present = false;
            let core_bc_si = SolveInputs {
                observations: bc_obs,
                corrections: Corrections::NONE,
                t_rx_j2000_s: t_rx_bc,
                t_rx_second_of_day_s: 3600.0,
                day_of_year: 176.0,
                ..SolveInputs::default()
            };
            let expected_bc = core_solve_static(
                broadcast_ref.inner.as_ref(),
                &[CoreStaticEpoch::from_solve_inputs(core_bc_si)],
                CoreStaticSolveOptions::default(),
            )
            .unwrap();
            let mut bc_sol = ptr::null_mut();
            assert_eq!(
                sidereon_solve_static_position_broadcast_v3(
                    broadcast_handle,
                    &bc_ep,
                    1,
                    ptr::null(),
                    &mut err_kind,
                    &mut bc_sol
                ),
                SidereonStatus::Ok
            );
            assert_eq!(
                sidereon_static_position_solution_position(bc_sol, pos.as_mut_ptr(), 3),
                SidereonStatus::Ok
            );
            assert_eq!(pos[0].to_bits(), expected_bc.position.x_m.to_bits());
            assert_eq!(pos[1].to_bits(), expected_bc.position.y_m.to_bits());
            assert_eq!(pos[2].to_bits(), expected_bc.position.z_m.to_bits());
            sidereon_static_position_solution_free(bc_sol);

            // Refusals: per-epoch robust_enabled, conflicting per-epoch models, bad ABI version.
            let mut bad_robust = ep;
            bad_robust.inputs.base.robust_enabled = true;
            assert_eq!(
                sidereon_solve_static_position_sp3_v3(
                    &sp3,
                    &bad_robust,
                    1,
                    &opts,
                    &mut err_kind,
                    &mut sol
                ),
                SidereonStatus::InvalidArgument
            );
            assert_eq!(err_kind, SidereonStaticPositionErrorKind::InvalidInput);

            let mut first_robust: SidereonStaticPositionEpoch = std::mem::zeroed();
            first_robust.inputs = bad_robust.inputs.base;
            assert_eq!(
                sidereon_solve_static_position_sp3(
                    &sp3,
                    &first_robust,
                    1,
                    &opts.base,
                    &mut err_kind,
                    &mut sol
                ),
                SidereonStatus::InvalidArgument
            );
            assert_eq!(err_kind, SidereonStaticPositionErrorKind::InvalidInput);

            let mut bad_abi = ep;
            bad_abi.abi_version = 99;
            assert_eq!(
                sidereon_solve_static_position_sp3_v3(
                    &sp3,
                    &bad_abi,
                    1,
                    &opts,
                    &mut err_kind,
                    &mut sol
                ),
                SidereonStatus::InvalidArgument
            );
            assert_eq!(err_kind, SidereonStaticPositionErrorKind::InvalidInput);

            // Two epochs. A model or a policy that one of them states is that of the
            // solve; the other epoch leaves it at the default.
            let with_limits = |epoch: SidereonStaticPositionEpochV3, max_pdop: f64| {
                let mut stated = epoch;
                stated.inputs.base.policy.use_validation_options = true;
                stated.inputs.base.policy.validation.max_pdop_enabled = true;
                stated.inputs.base.policy.validation.max_pdop = max_pdop;
                stated
            };
            ep.inputs.galileo_nequick.present = false;
            let mut later = ep;
            later.inputs.base.base.t_rx_j2000_s += 1.0e-3;
            let mut later_rtklib = later;
            later_rtklib.inputs.models.troposphere_model = SidereonTroposphereModel::Rtklib as u32;
            let mut later_rtklib_off = later_rtklib;
            later_rtklib_off.inputs.base.base.troposphere = false;
            let mut later_coarse = later;
            later_coarse.inputs.base.policy.coarse_search_enabled = true;
            later_coarse.inputs.base.policy.coarse_search_seeds = 4;
            let expected = |later: &SidereonStaticPositionEpochV3,
                            change: fn(&mut CoreStaticSolveOptions)| {
                let epochs = [&ep, later].map(|epoch| {
                    CoreStaticEpoch::from_solve_inputs(
                        crate::spp::build_spp_solve_inputs_v3("test", &epoch.inputs).unwrap(),
                    )
                });
                let mut options = CoreStaticSolveOptions::default()
                    .with_initial_position_m(opts.base.initial_position_m);
                change(&mut options);
                core_solve_static(&sp3.inner, &epochs, options)
                    .map(|solution| solution.position.as_array().map(f64::to_bits))
                    .map_err(|error| format!("{error}"))
            };
            let mut start = opts;
            start.models = std::mem::zeroed();
            start.models.troposphere_model = SidereonTroposphereModel::SaastamoinenNiell as u32;
            let mut solve_pair = |later: &SidereonStaticPositionEpochV3| {
                let pair = [ep, *later];
                let mut sol = ptr::null_mut();
                let status = sidereon_solve_static_position_sp3_v3(
                    &sp3,
                    pair.as_ptr(),
                    2,
                    &start,
                    &mut err_kind,
                    &mut sol,
                );
                let position = sol
                    .as_ref()
                    .map(|sol| sol.inner.position.as_array().map(f64::to_bits));
                sidereon_static_position_solution_free(sol);
                (status, position)
            };
            let ok =
                |position: Result<[u64; 3], String>| (SidereonStatus::Ok, Some(position.unwrap()));
            let plain = ok(expected(&later, |_| ()));
            assert_eq!(solve_pair(&later), plain);
            let rtklib = ok(expected(&later_rtklib, |options| {
                options.troposphere_model = sidereon_core::positioning::TroposphereModel::Rtklib;
            }));
            assert_ne!(rtklib, plain);
            assert_eq!(solve_pair(&later_rtklib), rtklib);
            // An epoch without the troposphere correction does not choose the model.
            assert_eq!(
                solve_pair(&later_rtklib_off),
                ok(expected(&later_rtklib_off, |_| ()))
            );
            assert_eq!(
                solve_pair(&later_coarse),
                ok(expected(&later, |options| {
                    options.coarse_search_seeds = Some(4);
                }))
            );
            assert_eq!(solve_pair(&with_limits(later, 1_000.0)), plain);
            assert!(expected(&later, |options| {
                options.validation.max_pdop = Some(0.01);
            })
            .is_err());
            assert_eq!(
                solve_pair(&with_limits(later, 0.01)),
                (SidereonStatus::Solve, None)
            );

            // Epochs that state different limits are refused, in the first functions too.
            let pair = [with_limits(ep, 6.0), with_limits(later, 7.0)];
            let first_pair = pair.map(|epoch| SidereonStaticPositionEpoch {
                inputs: epoch.inputs.base,
                weights: ptr::null(),
                weight_count: 0,
            });
            let mut rejected = ptr::null_mut();
            assert_eq!(
                sidereon_solve_static_position_sp3_v3(
                    &sp3,
                    pair.as_ptr(),
                    2,
                    &opts,
                    &mut err_kind,
                    &mut rejected
                ),
                SidereonStatus::InvalidArgument
            );
            assert_eq!(err_kind, SidereonStaticPositionErrorKind::InvalidInput);
            assert!(rejected.is_null());
            let mut msg_buf = [0 as c_char; 256];
            sidereon_last_error_message(msg_buf.as_mut_ptr(), msg_buf.len());
            let msg = std::ffi::CStr::from_ptr(msg_buf.as_ptr()).to_string_lossy();
            assert!(
                msg.starts_with(
                    "sidereon_solve_static_position_sp3_v3: epochs[1].policy.validation"
                ),
                "unexpected error: {msg}"
            );
            assert_eq!(
                sidereon_solve_static_position_sp3(
                    &sp3,
                    first_pair.as_ptr(),
                    2,
                    &opts.base,
                    &mut err_kind,
                    &mut rejected
                ),
                SidereonStatus::InvalidArgument
            );
            // A limit applies in every static solve.
            let strict = with_limits(ep, 0.01);
            let first_strict = SidereonStaticPositionEpoch {
                inputs: strict.inputs.base,
                weights: ptr::null(),
                weight_count: 0,
            };
            assert_eq!(
                sidereon_solve_static_position_sp3(
                    &sp3,
                    &first_strict,
                    1,
                    &opts.base,
                    &mut err_kind,
                    &mut rejected
                ),
                SidereonStatus::Solve
            );
            assert_eq!(err_kind, SidereonStaticPositionErrorKind::Singular);
            assert_eq!(
                sidereon_solve_static_position_broadcast_v3(
                    broadcast_handle,
                    &with_limits(bc_ep, 0.01),
                    1,
                    ptr::null(),
                    &mut err_kind,
                    &mut rejected
                ),
                SidereonStatus::Solve
            );
            assert!(rejected.is_null());

            crate::broadcast::sidereon_broadcast_ephemeris_free(broadcast_handle);
        }
    }
}
