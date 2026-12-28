use super::*;

/// One RAIM per-satellite inverse-variance weight for an FDE solve. Supplied as
/// an array on SidereonFdeOptions when weights_mode is BySatellite. A satellite
/// absent from the array defaults to unit weight, matching the engine RAIM
/// contract.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonFdeRaimWeight {
    /// Null-terminated satellite token, for example G08. The terminator must
    /// appear within 16 bytes.
    pub sat_id: *const c_char,
    /// Inverse-variance RAIM weight for this satellite; must be finite and
    /// positive.
    pub weight: f64,
}

/// Options for a fault-detection-and-exclusion solve. Initialize with
/// sidereon_fde_options_init, then override fields.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonFdeOptions {
    /// RAIM false-alarm probability, in the open interval (0, 1).
    pub p_fa: f64,
    /// Maximum number of exclusions. The default, 1, is RTKLIB demo5's single
    /// raim_fde exclusion; a larger budget repeats detection and a fresh
    /// leave-one-out search on the remaining set. Zero permits fault detection
    /// but no exclusion.
    pub max_exclusions: usize,
    /// The largest unweighted post-fit residual RMS, metres, an exclusion may
    /// leave; the default is RTKLIB demo5's initial rms of 100 m.
    pub max_exclusion_rms_m: f64,
    /// Which weights the detection statistic uses, a SidereonRaimWeightsMode
    /// value. The default, Solution, standardizes each residual by the
    /// pseudorange variance the solve weighted it by.
    pub weights_mode: u32,
    /// Pointer to weight_count per-satellite weights, used only when
    /// weights_mode is BySatellite. May be NULL when weight_count is 0.
    pub weights: *const SidereonFdeRaimWeight,
    /// Number of weight entries pointed to by weights.
    pub weight_count: usize,
    /// When true, override the distinct GNSS clock-system count RAIM uses for its
    /// degrees of freedom with n_systems; when false the engine counts the
    /// distinct systems among the used satellites.
    pub n_systems_enabled: bool,
    /// Distinct GNSS clock-system count override (must be >= 1), used only when
    /// n_systems_enabled is true.
    pub n_systems: i64,
    /// When false, the engine default validation gates apply to each
    /// per-iteration solve; when true, the validation field is applied.
    pub use_validation_options: bool,
    /// Per-iteration solution validation gates. A GDOP refusal is available via
    /// sidereon_last_engine_error_payload, including gdop and max_gdop.
    pub validation: SidereonSppValidationOptions,
}

/// The result of an FDE solve: the surviving receiver solution, the satellites
/// excluded in exclusion order, the exclusion count and the accepted
/// solution's detection test. Opaque to C. Create with sidereon_fde_solve_spp
/// or sidereon_fde_solve_broadcast and release with sidereon_fde_solution_free.
pub struct SidereonFdeSolution {
    pub(crate) solution: ReceiverSolution,
    pub(crate) excluded: Vec<String>,
    pub(crate) iterations: usize,
    pub(crate) raim: RaimResult,
}

/// Why an FDE solve ended with a fault still detected
/// (sidereon_core::quality::FdeUnresolvedReason).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonFdeUnresolvedReason {
    /// No unresolved FDE solve is recorded for this thread.
    None = 0,
    /// The exclusion budget (max_exclusions) was spent.
    ExclusionBudgetExhausted = 1,
    /// No leave-one-out re-solve was admissible: every candidate failed to
    /// solve, used fewer than five satellites, or left a residual RMS above
    /// max_exclusion_rms_m.
    NoAdmissibleExclusion = 2,
    /// A reason a later engine names that this binding has no code for yet.
    Unknown = 999,
}

/// The state the most recent FDE solve on this thread stopped in with a fault
/// still detected (SIDEREON_STATUS_SOLVE with an unresolved fault).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonFdeUnresolvedInfo {
    /// Why the loop stopped; None when no unresolved solve is recorded.
    pub reason: SidereonFdeUnresolvedReason,
    /// Satellites excluded before it stopped, copied by
    /// sidereon_last_fde_unresolved_excluded_sats.
    pub excluded_count: usize,
    /// The detection test of the last solution, with fault_detected true.
    pub raim: SidereonRaimResult,
}

thread_local! {
    static LAST_FDE_UNRESOLVED: std::cell::RefCell<Option<FdeUnresolved<ReceiverSolution>>> =
        const { std::cell::RefCell::new(None) };
}

fn fde_operation_boundary<T>(fn_name: &str, panic_value: T, body: impl FnOnce() -> T) -> T {
    LAST_FDE_UNRESOLVED.with(|slot| *slot.borrow_mut() = None);
    LAST_QUALITY_ERROR_KIND.with(|slot| slot.set(SidereonQualityErrorKind::None));
    crate::engine_error::engine_error_operation_boundary(fn_name, panic_value, body)
}

/// Fill *out_options with the default FDE options: sidereon-core's
/// FdeOptions::default() (the solve's own variances as RAIM weights, the
/// engine false-alarm probability, RTKLIB demo5's single exclusion and 100 m
/// exclusion RMS cap), no system-count override, and the engine default
/// validation gates. Override fields before solving.
///
/// Safety: out_options must point to writable storage for a SidereonFdeOptions.
#[no_mangle]
pub unsafe extern "C" fn sidereon_fde_options_init(
    out_options: *mut SidereonFdeOptions,
) -> SidereonStatus {
    ffi_boundary("sidereon_fde_options_init", SidereonStatus::Panic, || {
        let out_options = c_try!(require_uninit_out(
            out_options,
            "sidereon_fde_options_init",
            "out_options"
        ));
        out_options.write(default_fde_options());
        SidereonStatus::Ok
    })
}

/// Run fault detection and exclusion against an SP3 precise product. On success
/// writes a newly owned FDE solution handle to *out_solution (release with
/// sidereon_fde_solution_free). Uses the legacy SidereonSppInputs ABI, so this
/// path supplies no GLONASS channels or BeiDou Klobuchar coefficients, matching
/// sidereon_solve_spp.
///
/// Safety: sp3 must be a live handle; inputs must point to a valid
/// SidereonSppInputs whose observations field points to observation_count valid
/// entries with bounded null-terminated sat_id values; options must point to a
/// valid SidereonFdeOptions (with weights pointing to weight_count entries when
/// weights_mode is BySatellite); out_solution must point to storage for a
/// SidereonFdeSolution*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_fde_solve_spp(
    sp3: *const SidereonSp3,
    inputs: *const SidereonSppInputs,
    options: *const SidereonFdeOptions,
    out_solution: *mut *mut SidereonFdeSolution,
) -> SidereonStatus {
    fde_operation_boundary("sidereon_fde_solve_spp", SidereonStatus::Panic, || {
        let out_solution = c_try!(require_out(
            out_solution,
            "sidereon_fde_solve_spp",
            "out_solution"
        ));
        *out_solution = ptr::null_mut();
        let sp3 = c_try!(require_ref(sp3, "sidereon_fde_solve_spp", "sp3"));
        let inputs = c_try!(require_ref(inputs, "sidereon_fde_solve_spp", "inputs"));
        let options = &FdeOptionsWithPolicy::from(c_try!(require_ref(
            options,
            "sidereon_fde_solve_spp",
            "options"
        )));
        let solve_inputs = c_try!(build_spp_solve_inputs(
            "sidereon_fde_solve_spp",
            inputs,
            None,
            None,
            BTreeMap::new(),
        ));
        run_fde(
            "sidereon_fde_solve_spp",
            &sp3.inner,
            solve_inputs,
            inputs.with_geodetic,
            options,
            out_solution,
        )
    })
}

/// Run fault detection and exclusion against a broadcast (navigation-message)
/// ephemeris. On success writes a newly owned FDE solution handle to
/// *out_solution (release with sidereon_fde_solution_free). Uses the legacy
/// SidereonSppInputs ABI, matching sidereon_solve_broadcast.
///
/// Safety: broadcast must be a live handle; inputs must point to a valid
/// SidereonSppInputs whose observations field points to observation_count valid
/// entries with bounded null-terminated sat_id values; options must point to a
/// valid SidereonFdeOptions; out_solution must point to storage for a
/// SidereonFdeSolution*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_fde_solve_broadcast(
    broadcast: *const SidereonBroadcastEphemeris,
    inputs: *const SidereonSppInputs,
    options: *const SidereonFdeOptions,
    out_solution: *mut *mut SidereonFdeSolution,
) -> SidereonStatus {
    fde_operation_boundary(
        "sidereon_fde_solve_broadcast",
        SidereonStatus::Panic,
        || {
            let out_solution = c_try!(require_out(
                out_solution,
                "sidereon_fde_solve_broadcast",
                "out_solution"
            ));
            *out_solution = ptr::null_mut();
            let broadcast = c_try!(require_ref(
                broadcast,
                "sidereon_fde_solve_broadcast",
                "broadcast"
            ));
            let inputs = c_try!(require_ref(
                inputs,
                "sidereon_fde_solve_broadcast",
                "inputs"
            ));
            let options = &FdeOptionsWithPolicy::from(c_try!(require_ref(
                options,
                "sidereon_fde_solve_broadcast",
                "options"
            )));
            let solve_inputs = c_try!(build_spp_solve_inputs(
                "sidereon_fde_solve_broadcast",
                inputs,
                None,
                None,
                BTreeMap::new(),
            ));
            run_fde(
                "sidereon_fde_solve_broadcast",
                broadcast.inner.as_ref(),
                solve_inputs,
                inputs.with_geodetic,
                options,
                out_solution,
            )
        },
    )
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_robust_fde_solve_spp(
    sp3: *const SidereonSp3,
    inputs: *const SidereonSppInputs,
    robust: *const SidereonSppRobustConfig,
    options: *const SidereonFdeOptions,
    out_solution: *mut *mut SidereonFdeSolution,
) -> SidereonStatus {
    fde_operation_boundary(
        "sidereon_robust_fde_solve_spp",
        SidereonStatus::Panic,
        || {
            let out_solution = c_try!(require_out(
                out_solution,
                "sidereon_robust_fde_solve_spp",
                "out_solution"
            ));
            *out_solution = ptr::null_mut();
            let sp3 = c_try!(require_ref(sp3, "sidereon_robust_fde_solve_spp", "sp3"));
            let inputs = c_try!(require_ref(
                inputs,
                "sidereon_robust_fde_solve_spp",
                "inputs"
            ));
            let robust = c_try!(require_ref(
                robust,
                "sidereon_robust_fde_solve_spp",
                "robust"
            ));
            let options = &FdeOptionsWithPolicy::from(c_try!(require_ref(
                options,
                "sidereon_robust_fde_solve_spp",
                "options"
            )));
            let solve_inputs = c_try!(build_spp_solve_inputs(
                "sidereon_robust_fde_solve_spp",
                inputs,
                None,
                None,
                BTreeMap::new(),
            ));
            run_robust_fde(
                "sidereon_robust_fde_solve_spp",
                &sp3.inner,
                solve_inputs,
                inputs.with_geodetic,
                robust_config_value_from_c(robust),
                options,
                out_solution,
            )
        },
    )
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_robust_fde_solve_broadcast(
    broadcast: *const SidereonBroadcastEphemeris,
    inputs: *const SidereonSppInputs,
    robust: *const SidereonSppRobustConfig,
    options: *const SidereonFdeOptions,
    out_solution: *mut *mut SidereonFdeSolution,
) -> SidereonStatus {
    fde_operation_boundary(
        "sidereon_robust_fde_solve_broadcast",
        SidereonStatus::Panic,
        || {
            let out_solution = c_try!(require_out(
                out_solution,
                "sidereon_robust_fde_solve_broadcast",
                "out_solution"
            ));
            *out_solution = ptr::null_mut();
            let broadcast = c_try!(require_ref(
                broadcast,
                "sidereon_robust_fde_solve_broadcast",
                "broadcast"
            ));
            let inputs = c_try!(require_ref(
                inputs,
                "sidereon_robust_fde_solve_broadcast",
                "inputs"
            ));
            let robust = c_try!(require_ref(
                robust,
                "sidereon_robust_fde_solve_broadcast",
                "robust"
            ));
            let options = &FdeOptionsWithPolicy::from(c_try!(require_ref(
                options,
                "sidereon_robust_fde_solve_broadcast",
                "options"
            )));
            let solve_inputs = c_try!(build_spp_solve_inputs(
                "sidereon_robust_fde_solve_broadcast",
                inputs,
                None,
                None,
                BTreeMap::new(),
            ));
            run_robust_fde(
                "sidereon_robust_fde_solve_broadcast",
                broadcast.inner.as_ref(),
                solve_inputs,
                inputs.with_geodetic,
                robust_config_value_from_c(robust),
                options,
                out_solution,
            )
        },
    )
}

/// Run fault detection and exclusion against an SP3 precise product using the
/// full `SidereonSppInputsV3` input struct (supporting BeiDou Klobuchar,
/// Galileo NeQuick-G, SBAS ionospheric grid, GLONASS FDMA channels, QZSS clock
/// and troposphere model selection).
#[no_mangle]
pub unsafe extern "C" fn sidereon_fde_solve_spp_v2(
    sp3: *const SidereonSp3,
    inputs: *const crate::spp::SidereonSppInputsV3,
    options: *const SidereonFdeOptions,
    out_solution: *mut *mut SidereonFdeSolution,
) -> SidereonStatus {
    fde_solve_spp_v2_impl(
        "sidereon_fde_solve_spp_v2",
        sp3,
        inputs,
        options,
        crate::ionex::default_nequick_g_arithmetic(),
        out_solution,
    )
}

/// `sidereon_fde_solve_spp_v2` with a choice of the NeQuick-G arithmetic, a
/// `SidereonNequickGArithmetic` code. `sidereon_fde_solve_spp_v2` is exact. An
/// unknown code is refused with `SIDEREON_STATUS_INVALID_ARGUMENT`. NeQuick-G
/// is evaluated where `inputs.galileo_nequick.present` is set, the ionosphere
/// is corrected and no SBAS grid is given. Where the ionosphere is corrected
/// without it, the fast code is refused with
/// `SIDEREON_STATUS_INVALID_ARGUMENT`.
///
/// Safety: as `sidereon_fde_solve_spp_v2`.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_fde_solve_spp_v2_with_nequick_g_arithmetic(
    sp3: *const SidereonSp3,
    inputs: *const crate::spp::SidereonSppInputsV3,
    options: *const SidereonFdeOptions,
    nequick_g_arithmetic: u32,
    out_solution: *mut *mut SidereonFdeSolution,
) -> SidereonStatus {
    fde_solve_spp_v2_impl(
        "sidereon_fde_solve_spp_v2_with_nequick_g_arithmetic",
        sp3,
        inputs,
        options,
        nequick_g_arithmetic,
        out_solution,
    )
}

#[allow(clippy::too_many_arguments)]
unsafe fn fde_solve_spp_v2_impl(
    operation: &'static str,
    sp3: *const SidereonSp3,
    inputs: *const crate::spp::SidereonSppInputsV3,
    options: *const SidereonFdeOptions,
    nequick_g_arithmetic: u32,
    out_solution: *mut *mut SidereonFdeSolution,
) -> SidereonStatus {
    fde_operation_boundary(operation, SidereonStatus::Panic, || {
        let out_solution = c_try!(require_out(out_solution, operation, "out_solution"));
        *out_solution = ptr::null_mut();
        let arithmetic = c_try!(nequick_g_arithmetic_from_c(operation, nequick_g_arithmetic));
        let sp3 = c_try!(require_ref(sp3, operation, "sp3"));
        let inputs = c_try!(require_ref(inputs, operation, "inputs"));
        let options = &c_try!(fde_options_with_policy(
            operation,
            c_try!(require_ref(options, operation, "options")),
            &inputs.base.policy
        ));
        let solve_inputs = c_try!(crate::spp::build_spp_solve_inputs_v3(operation, inputs));
        c_try!(crate::spp::reject_unused_nequick_g_arithmetic(
            operation,
            arithmetic,
            &sp3.inner,
            [&solve_inputs]
        ));
        run_fde(
            operation,
            &NequickGArithmeticSource::new(&sp3.inner, arithmetic),
            solve_inputs,
            inputs.base.base.with_geodetic,
            options,
            out_solution,
        )
    })
}

/// Run fault detection and exclusion against a broadcast navigation ephemeris
/// using the full `SidereonSppInputsV3` input struct (supporting BeiDou
/// Klobuchar, Galileo NeQuick-G, SBAS ionospheric grid, GLONASS FDMA channels,
/// QZSS clock and troposphere model selection).
#[no_mangle]
pub unsafe extern "C" fn sidereon_fde_solve_broadcast_v2(
    broadcast: *const SidereonBroadcastEphemeris,
    inputs: *const crate::spp::SidereonSppInputsV3,
    options: *const SidereonFdeOptions,
    out_solution: *mut *mut SidereonFdeSolution,
) -> SidereonStatus {
    fde_solve_broadcast_v2_impl(
        "sidereon_fde_solve_broadcast_v2",
        broadcast,
        inputs,
        options,
        crate::ionex::default_nequick_g_arithmetic(),
        out_solution,
    )
}

/// `sidereon_fde_solve_broadcast_v2` with a choice of the NeQuick-G arithmetic,
/// a `SidereonNequickGArithmetic` code. `sidereon_fde_solve_broadcast_v2` is
/// exact. An unknown code is refused with `SIDEREON_STATUS_INVALID_ARGUMENT`.
/// NeQuick-G is evaluated where the ionosphere is corrected without an SBAS
/// grid and the inputs or the navigation product state Galileo coefficients.
/// Where the ionosphere is corrected without them, the fast code is refused
/// with `SIDEREON_STATUS_INVALID_ARGUMENT`.
///
/// Safety: as `sidereon_fde_solve_broadcast_v2`.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_fde_solve_broadcast_v2_with_nequick_g_arithmetic(
    broadcast: *const SidereonBroadcastEphemeris,
    inputs: *const crate::spp::SidereonSppInputsV3,
    options: *const SidereonFdeOptions,
    nequick_g_arithmetic: u32,
    out_solution: *mut *mut SidereonFdeSolution,
) -> SidereonStatus {
    fde_solve_broadcast_v2_impl(
        "sidereon_fde_solve_broadcast_v2_with_nequick_g_arithmetic",
        broadcast,
        inputs,
        options,
        nequick_g_arithmetic,
        out_solution,
    )
}

#[allow(clippy::too_many_arguments)]
unsafe fn fde_solve_broadcast_v2_impl(
    operation: &'static str,
    broadcast: *const SidereonBroadcastEphemeris,
    inputs: *const crate::spp::SidereonSppInputsV3,
    options: *const SidereonFdeOptions,
    nequick_g_arithmetic: u32,
    out_solution: *mut *mut SidereonFdeSolution,
) -> SidereonStatus {
    fde_operation_boundary(operation, SidereonStatus::Panic, || {
        let out_solution = c_try!(require_out(out_solution, operation, "out_solution"));
        *out_solution = ptr::null_mut();
        let arithmetic = c_try!(nequick_g_arithmetic_from_c(operation, nequick_g_arithmetic));
        let broadcast = c_try!(require_ref(broadcast, operation, "broadcast"));
        let inputs = c_try!(require_ref(inputs, operation, "inputs"));
        let options = &c_try!(fde_options_with_policy(
            operation,
            c_try!(require_ref(options, operation, "options")),
            &inputs.base.policy
        ));
        let solve_inputs = c_try!(crate::spp::build_spp_solve_inputs_v3(operation, inputs));
        c_try!(crate::spp::reject_unused_nequick_g_arithmetic(
            operation,
            arithmetic,
            broadcast.inner.as_ref(),
            [&solve_inputs]
        ));
        run_fde(
            operation,
            &NequickGArithmeticSource::new(broadcast.inner.as_ref(), arithmetic),
            solve_inputs,
            inputs.base.base.with_geodetic,
            options,
            out_solution,
        )
    })
}

/// Run fault detection and exclusion against any ephemeris source described by
/// `SidereonEphemerisSourceRef` using the full `SidereonSppInputsV3` struct.
#[no_mangle]
pub unsafe extern "C" fn sidereon_fde_solve_with_source(
    source: *const crate::ephemeris_source::SidereonEphemerisSourceRef,
    inputs: *const crate::spp::SidereonSppInputsV3,
    options: *const SidereonFdeOptions,
    out_solution: *mut *mut SidereonFdeSolution,
) -> SidereonStatus {
    fde_solve_with_source_impl(
        "sidereon_fde_solve_with_source",
        source,
        inputs,
        options,
        crate::ionex::default_nequick_g_arithmetic(),
        out_solution,
    )
}

/// `sidereon_fde_solve_with_source` with a choice of the NeQuick-G arithmetic, a
/// `SidereonNequickGArithmetic` code. `sidereon_fde_solve_with_source` is exact. An
/// unknown code is refused with `SIDEREON_STATUS_INVALID_ARGUMENT`. NeQuick-G is
/// evaluated where the ionosphere is corrected without an SBAS grid, stated or of the
/// source, and the inputs or the navigation product state Galileo coefficients. Where
/// the ionosphere is corrected otherwise, the fast code is refused with
/// `SIDEREON_STATUS_INVALID_ARGUMENT`.
///
/// Safety: as `sidereon_fde_solve_with_source`.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_fde_solve_with_source_with_nequick_g_arithmetic(
    source: *const crate::ephemeris_source::SidereonEphemerisSourceRef,
    inputs: *const crate::spp::SidereonSppInputsV3,
    options: *const SidereonFdeOptions,
    nequick_g_arithmetic: u32,
    out_solution: *mut *mut SidereonFdeSolution,
) -> SidereonStatus {
    fde_solve_with_source_impl(
        "sidereon_fde_solve_with_source_with_nequick_g_arithmetic",
        source,
        inputs,
        options,
        nequick_g_arithmetic,
        out_solution,
    )
}

#[allow(clippy::too_many_arguments)]
unsafe fn fde_solve_with_source_impl(
    operation: &'static str,
    source: *const crate::ephemeris_source::SidereonEphemerisSourceRef,
    inputs: *const crate::spp::SidereonSppInputsV3,
    options: *const SidereonFdeOptions,
    nequick_g_arithmetic: u32,
    out_solution: *mut *mut SidereonFdeSolution,
) -> SidereonStatus {
    fde_operation_boundary(operation, SidereonStatus::Panic, || {
        let out_ptr = out_solution;
        let out_ref = c_try!(require_out(out_ptr, operation, "out_solution"));
        *out_ref = ptr::null_mut();
        let arithmetic = c_try!(nequick_g_arithmetic_from_c(operation, nequick_g_arithmetic));
        let inputs = c_try!(require_ref(inputs, operation, "inputs"));
        let options = &c_try!(fde_options_with_policy(
            operation,
            c_try!(require_ref(options, operation, "options")),
            &inputs.base.policy
        ));
        let solve_inputs = c_try!(crate::spp::build_spp_solve_inputs_v3(operation, inputs));
        c_try!(crate::spp::reject_unused_nequick_g_arithmetic_with_source(
            operation,
            arithmetic,
            source,
            &solve_inputs
        ));
        let with_geodetic = inputs.base.base.with_geodetic;
        let result = crate::ephemeris_source::with_ephemeris_source(operation, source, |eph| {
            let eph = &NequickGArithmeticSource::new(eph, arithmetic);
            run_fde(
                operation,
                eph,
                solve_inputs,
                with_geodetic,
                options,
                out_ptr,
            )
        });
        crate::ephemeris_source::settle_handle(out_ptr, result)
    })
}

/// Run robust fault detection and exclusion against an SP3 precise product
/// using `SidereonSppInputsV3`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_robust_fde_solve_spp_v2(
    sp3: *const SidereonSp3,
    inputs: *const crate::spp::SidereonSppInputsV3,
    robust: *const SidereonSppRobustConfig,
    options: *const SidereonFdeOptions,
    out_solution: *mut *mut SidereonFdeSolution,
) -> SidereonStatus {
    robust_fde_solve_spp_v2_impl(
        "sidereon_robust_fde_solve_spp_v2",
        sp3,
        inputs,
        robust,
        options,
        crate::ionex::default_nequick_g_arithmetic(),
        out_solution,
    )
}

/// `sidereon_robust_fde_solve_spp_v2` with a choice of the NeQuick-G
/// arithmetic, a `SidereonNequickGArithmetic` code.
/// `sidereon_robust_fde_solve_spp_v2` is exact. An unknown code is refused with
/// `SIDEREON_STATUS_INVALID_ARGUMENT`. NeQuick-G is evaluated where
/// `inputs.galileo_nequick.present` is set, the ionosphere is corrected and no
/// SBAS grid is given. Where the ionosphere is corrected without it, the fast
/// code is refused with `SIDEREON_STATUS_INVALID_ARGUMENT`.
///
/// Safety: as `sidereon_robust_fde_solve_spp_v2`.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_robust_fde_solve_spp_v2_with_nequick_g_arithmetic(
    sp3: *const SidereonSp3,
    inputs: *const crate::spp::SidereonSppInputsV3,
    robust: *const SidereonSppRobustConfig,
    options: *const SidereonFdeOptions,
    nequick_g_arithmetic: u32,
    out_solution: *mut *mut SidereonFdeSolution,
) -> SidereonStatus {
    robust_fde_solve_spp_v2_impl(
        "sidereon_robust_fde_solve_spp_v2_with_nequick_g_arithmetic",
        sp3,
        inputs,
        robust,
        options,
        nequick_g_arithmetic,
        out_solution,
    )
}

#[allow(clippy::too_many_arguments)]
unsafe fn robust_fde_solve_spp_v2_impl(
    operation: &'static str,
    sp3: *const SidereonSp3,
    inputs: *const crate::spp::SidereonSppInputsV3,
    robust: *const SidereonSppRobustConfig,
    options: *const SidereonFdeOptions,
    nequick_g_arithmetic: u32,
    out_solution: *mut *mut SidereonFdeSolution,
) -> SidereonStatus {
    fde_operation_boundary(operation, SidereonStatus::Panic, || {
        let out_solution = c_try!(require_out(out_solution, operation, "out_solution"));
        *out_solution = ptr::null_mut();
        let arithmetic = c_try!(nequick_g_arithmetic_from_c(operation, nequick_g_arithmetic));
        let sp3 = c_try!(require_ref(sp3, operation, "sp3"));
        let inputs = c_try!(require_ref(inputs, operation, "inputs"));
        let robust = c_try!(require_ref(robust, operation, "robust"));
        c_try!(reject_other_robust(operation, &inputs.base, robust));
        let options = &c_try!(fde_options_with_policy(
            operation,
            c_try!(require_ref(options, operation, "options")),
            &inputs.base.policy
        ));
        let solve_inputs = c_try!(crate::spp::build_spp_solve_inputs_v3(operation, inputs));
        c_try!(crate::spp::reject_unused_nequick_g_arithmetic(
            operation,
            arithmetic,
            &sp3.inner,
            [&solve_inputs]
        ));
        run_robust_fde(
            operation,
            &NequickGArithmeticSource::new(&sp3.inner, arithmetic),
            solve_inputs,
            inputs.base.base.with_geodetic,
            robust_config_value_from_c(robust),
            options,
            out_solution,
        )
    })
}

/// Run robust fault detection and exclusion against a broadcast navigation
/// ephemeris using `SidereonSppInputsV3`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_robust_fde_solve_broadcast_v2(
    broadcast: *const SidereonBroadcastEphemeris,
    inputs: *const crate::spp::SidereonSppInputsV3,
    robust: *const SidereonSppRobustConfig,
    options: *const SidereonFdeOptions,
    out_solution: *mut *mut SidereonFdeSolution,
) -> SidereonStatus {
    robust_fde_solve_broadcast_v2_impl(
        "sidereon_robust_fde_solve_broadcast_v2",
        broadcast,
        inputs,
        robust,
        options,
        crate::ionex::default_nequick_g_arithmetic(),
        out_solution,
    )
}

/// `sidereon_robust_fde_solve_broadcast_v2` with a choice of the NeQuick-G
/// arithmetic, a `SidereonNequickGArithmetic` code.
/// `sidereon_robust_fde_solve_broadcast_v2` is exact. An unknown code is
/// refused with `SIDEREON_STATUS_INVALID_ARGUMENT`. NeQuick-G is evaluated
/// where the ionosphere is corrected without an SBAS grid and the inputs or the
/// navigation product state Galileo coefficients. Where the ionosphere is
/// corrected without them, the fast code is refused with
/// `SIDEREON_STATUS_INVALID_ARGUMENT`.
///
/// Safety: as `sidereon_robust_fde_solve_broadcast_v2`.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_robust_fde_solve_broadcast_v2_with_nequick_g_arithmetic(
    broadcast: *const SidereonBroadcastEphemeris,
    inputs: *const crate::spp::SidereonSppInputsV3,
    robust: *const SidereonSppRobustConfig,
    options: *const SidereonFdeOptions,
    nequick_g_arithmetic: u32,
    out_solution: *mut *mut SidereonFdeSolution,
) -> SidereonStatus {
    robust_fde_solve_broadcast_v2_impl(
        "sidereon_robust_fde_solve_broadcast_v2_with_nequick_g_arithmetic",
        broadcast,
        inputs,
        robust,
        options,
        nequick_g_arithmetic,
        out_solution,
    )
}

#[allow(clippy::too_many_arguments)]
unsafe fn robust_fde_solve_broadcast_v2_impl(
    operation: &'static str,
    broadcast: *const SidereonBroadcastEphemeris,
    inputs: *const crate::spp::SidereonSppInputsV3,
    robust: *const SidereonSppRobustConfig,
    options: *const SidereonFdeOptions,
    nequick_g_arithmetic: u32,
    out_solution: *mut *mut SidereonFdeSolution,
) -> SidereonStatus {
    fde_operation_boundary(operation, SidereonStatus::Panic, || {
        let out_solution = c_try!(require_out(out_solution, operation, "out_solution"));
        *out_solution = ptr::null_mut();
        let arithmetic = c_try!(nequick_g_arithmetic_from_c(operation, nequick_g_arithmetic));
        let broadcast = c_try!(require_ref(broadcast, operation, "broadcast"));
        let inputs = c_try!(require_ref(inputs, operation, "inputs"));
        let robust = c_try!(require_ref(robust, operation, "robust"));
        c_try!(reject_other_robust(operation, &inputs.base, robust));
        let options = &c_try!(fde_options_with_policy(
            operation,
            c_try!(require_ref(options, operation, "options")),
            &inputs.base.policy
        ));
        let solve_inputs = c_try!(crate::spp::build_spp_solve_inputs_v3(operation, inputs));
        c_try!(crate::spp::reject_unused_nequick_g_arithmetic(
            operation,
            arithmetic,
            broadcast.inner.as_ref(),
            [&solve_inputs]
        ));
        run_robust_fde(
            operation,
            &NequickGArithmeticSource::new(broadcast.inner.as_ref(), arithmetic),
            solve_inputs,
            inputs.base.base.with_geodetic,
            robust_config_value_from_c(robust),
            options,
            out_solution,
        )
    })
}

/// Run robust fault detection and exclusion against any ephemeris source
/// described by `SidereonEphemerisSourceRef` using `SidereonSppInputsV3`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_robust_fde_solve_with_source(
    source: *const crate::ephemeris_source::SidereonEphemerisSourceRef,
    inputs: *const crate::spp::SidereonSppInputsV3,
    robust: *const SidereonSppRobustConfig,
    options: *const SidereonFdeOptions,
    out_solution: *mut *mut SidereonFdeSolution,
) -> SidereonStatus {
    robust_fde_solve_with_source_impl(
        "sidereon_robust_fde_solve_with_source",
        source,
        inputs,
        robust,
        options,
        crate::ionex::default_nequick_g_arithmetic(),
        out_solution,
    )
}

/// `sidereon_robust_fde_solve_with_source` with a choice of the NeQuick-G arithmetic, a
/// `SidereonNequickGArithmetic` code. `sidereon_robust_fde_solve_with_source` is exact.
/// An unknown code is refused with `SIDEREON_STATUS_INVALID_ARGUMENT`. NeQuick-G is
/// evaluated where the ionosphere is corrected without an SBAS grid, stated or of the
/// source, and the inputs or the navigation product state Galileo coefficients. Where
/// the ionosphere is corrected otherwise, the fast code is refused with
/// `SIDEREON_STATUS_INVALID_ARGUMENT`.
///
/// Safety: as `sidereon_robust_fde_solve_with_source`.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_robust_fde_solve_with_source_with_nequick_g_arithmetic(
    source: *const crate::ephemeris_source::SidereonEphemerisSourceRef,
    inputs: *const crate::spp::SidereonSppInputsV3,
    robust: *const SidereonSppRobustConfig,
    options: *const SidereonFdeOptions,
    nequick_g_arithmetic: u32,
    out_solution: *mut *mut SidereonFdeSolution,
) -> SidereonStatus {
    robust_fde_solve_with_source_impl(
        "sidereon_robust_fde_solve_with_source_with_nequick_g_arithmetic",
        source,
        inputs,
        robust,
        options,
        nequick_g_arithmetic,
        out_solution,
    )
}

#[allow(clippy::too_many_arguments)]
unsafe fn robust_fde_solve_with_source_impl(
    operation: &'static str,
    source: *const crate::ephemeris_source::SidereonEphemerisSourceRef,
    inputs: *const crate::spp::SidereonSppInputsV3,
    robust: *const SidereonSppRobustConfig,
    options: *const SidereonFdeOptions,
    nequick_g_arithmetic: u32,
    out_solution: *mut *mut SidereonFdeSolution,
) -> SidereonStatus {
    fde_operation_boundary(operation, SidereonStatus::Panic, || {
        let out_ptr = out_solution;
        let out_ref = c_try!(require_out(out_ptr, operation, "out_solution"));
        *out_ref = ptr::null_mut();
        let arithmetic = c_try!(nequick_g_arithmetic_from_c(operation, nequick_g_arithmetic));
        let inputs = c_try!(require_ref(inputs, operation, "inputs"));
        let robust = c_try!(require_ref(robust, operation, "robust"));
        c_try!(reject_other_robust(operation, &inputs.base, robust));
        let options = &c_try!(fde_options_with_policy(
            operation,
            c_try!(require_ref(options, operation, "options")),
            &inputs.base.policy
        ));
        let solve_inputs = c_try!(crate::spp::build_spp_solve_inputs_v3(operation, inputs));
        c_try!(crate::spp::reject_unused_nequick_g_arithmetic_with_source(
            operation,
            arithmetic,
            source,
            &solve_inputs
        ));
        let with_geodetic = inputs.base.base.with_geodetic;
        let robust_cfg = robust_config_value_from_c(robust);
        let result = crate::ephemeris_source::with_ephemeris_source(operation, source, |eph| {
            let eph = &NequickGArithmeticSource::new(eph, arithmetic);
            run_robust_fde(
                operation,
                eph,
                solve_inputs,
                with_geodetic,
                robust_cfg,
                options,
                out_ptr,
            )
        });
        crate::ephemeris_source::settle_handle(out_ptr, result)
    })
}

/// Copy the surviving receiver solution out of an FDE solution into a newly owned
/// SidereonSppSolution, so the full spp solution accessors apply. Release the new
/// handle with sidereon_spp_solution_free.
///
/// Safety: sol must be a live handle; out_solution must point to storage for a
/// SidereonSppSolution*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_fde_solution_solution(
    sol: *const SidereonFdeSolution,
    out_solution: *mut *mut SidereonSppSolution,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_fde_solution_solution",
        SidereonStatus::Panic,
        || {
            let out_solution = c_try!(require_out(
                out_solution,
                "sidereon_fde_solution_solution",
                "out_solution"
            ));
            *out_solution = ptr::null_mut();
            let sol = c_try!(require_ref(sol, "sidereon_fde_solution_solution", "sol"));
            write_boxed_handle(
                out_solution,
                SidereonSppSolution {
                    inner: sol.solution.clone(),
                },
            );
            SidereonStatus::Ok
        },
    )
}

/// Write the number of exclusions performed to *out_iterations.
///
/// Safety: sol must be a live handle; out_iterations must point to a size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_fde_solution_iterations(
    sol: *const SidereonFdeSolution,
    out_iterations: *mut usize,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_fde_solution_iterations",
        SidereonStatus::Panic,
        || {
            let out_iterations = c_try!(require_out(
                out_iterations,
                "sidereon_fde_solution_iterations",
                "out_iterations"
            ));
            *out_iterations = 0;
            let sol = c_try!(require_ref(sol, "sidereon_fde_solution_iterations", "sol"));
            *out_iterations = sol.iterations;
            SidereonStatus::Ok
        },
    )
}

/// Copy the excluded satellite tokens in exclusion order. Uses the variable-length
/// output contract documented at the top of the header.
///
/// Safety: sol must be a live handle; out must point to at least len writable
/// entries or be NULL when len is 0; out_written and out_required must point to
/// size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_fde_solution_excluded_sats(
    sol: *const SidereonFdeSolution,
    out: *mut SidereonSatelliteToken,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [sol]);
    ffi_boundary(
        "sidereon_fde_solution_excluded_sats",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_fde_solution_excluded_sats",
                out_written,
                out_required
            ));
            let sol = c_try!(require_ref(
                sol,
                "sidereon_fde_solution_excluded_sats",
                "sol"
            ));
            let values: Vec<SidereonSatelliteToken> = sol
                .excluded
                .iter()
                .map(|token| satellite_token_from_text(token))
                .collect();
            c_try!(copy_prefix_to_c(
                "sidereon_fde_solution_excluded_sats",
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

/// Write the detection test of the accepted solution: testable is false when
/// the accepted set has no redundancy left to test.
///
/// Safety: sol must be a live handle; out must point to a SidereonRaimResult.
#[no_mangle]
pub unsafe extern "C" fn sidereon_fde_solution_raim(
    sol: *const SidereonFdeSolution,
    out: *mut SidereonRaimResult,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_fde_solution_raim";
    ffi_boundary(FN_NAME, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, FN_NAME, "out"));
        *out = crate::raim::empty_raim_result();
        let sol = c_try!(require_ref(sol, FN_NAME, "sol"));
        *out = crate::raim::raim_result_to_c(&sol.raim, &sol.solution.residuals_m);
        SidereonStatus::Ok
    })
}

/// Copy the weighted residuals of the accepted solution's detection test,
/// ordered by satellite token. Uses the variable-length output contract.
///
/// Safety: sol must be a live handle; out must point to len writable
/// SidereonRaimNormalizedResidual values or be NULL when len is 0; out_written
/// and out_required must point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_fde_solution_raim_normalized_residuals(
    sol: *const SidereonFdeSolution,
    out: *mut SidereonRaimNormalizedResidual,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_fde_solution_raim_normalized_residuals";
    clear_outputs!([out_written, out_required; out => len], [sol]);
    ffi_boundary(FN_NAME, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(FN_NAME, out_written, out_required));
        let sol = c_try!(require_ref(sol, FN_NAME, "sol"));
        let rows = crate::raim::raim_normalized_residuals_to_c(&sol.raim);
        c_try!(copy_prefix_to_c(
            FN_NAME,
            "out",
            &rows,
            out,
            len,
            out_written,
            out_required,
        ));
        SidereonStatus::Ok
    })
}

/// Write the state the most recent FDE solve on this thread stopped in with a
/// fault still detected. Every FDE solve clears it first, so reason is None
/// unless the last one returned SIDEREON_STATUS_SOLVE for an unresolved fault.
///
/// Safety: out_info must point to a SidereonFdeUnresolvedInfo.
#[no_mangle]
pub unsafe extern "C" fn sidereon_last_fde_unresolved(
    out_info: *mut SidereonFdeUnresolvedInfo,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_last_fde_unresolved";
    clear_outputs!([out_info], []);
    ffi_boundary(FN_NAME, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_info, FN_NAME, "out_info"));
        *out = SidereonFdeUnresolvedInfo {
            reason: SidereonFdeUnresolvedReason::None,
            excluded_count: 0,
            raim: crate::raim::empty_raim_result(),
        };
        LAST_FDE_UNRESOLVED.with(|slot| {
            if let Some(unresolved) = slot.borrow().as_ref() {
                *out = SidereonFdeUnresolvedInfo {
                    reason: fde_unresolved_reason_to_c(unresolved.reason),
                    excluded_count: unresolved.excluded.len(),
                    raim: crate::raim::raim_result_to_c(
                        &unresolved.raim,
                        &unresolved.solution.residuals_m,
                    ),
                };
            }
        });
        SidereonStatus::Ok
    })
}

/// Copy the last solution of the most recent unresolved FDE solve on this
/// thread into a newly owned SidereonSppSolution (release it with
/// sidereon_spp_solution_free); *out_solution is NULL when none is recorded.
///
/// Safety: out_solution must point to storage for a SidereonSppSolution*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_last_fde_unresolved_solution(
    out_solution: *mut *mut SidereonSppSolution,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_last_fde_unresolved_solution";
    clear_outputs!([out_solution], []);
    ffi_boundary(FN_NAME, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_solution, FN_NAME, "out_solution"));
        *out = ptr::null_mut();
        let solution = LAST_FDE_UNRESOLVED.with(|slot| {
            slot.borrow()
                .as_ref()
                .map(|unresolved| unresolved.solution.clone())
        });
        if let Some(inner) = solution {
            write_boxed_handle(out, SidereonSppSolution { inner });
        }
        SidereonStatus::Ok
    })
}

/// Copy the satellites the most recent unresolved FDE solve on this thread
/// excluded, in exclusion order. Uses the variable-length output contract.
///
/// Safety: out must point to len writable SidereonSatelliteToken values or be
/// NULL when len is 0; out_written and out_required must point to size_t
/// values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_last_fde_unresolved_excluded_sats(
    out: *mut SidereonSatelliteToken,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_last_fde_unresolved_excluded_sats";
    clear_outputs!([out_written, out_required; out => len], []);
    ffi_boundary(FN_NAME, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(FN_NAME, out_written, out_required));
        let values: Vec<SidereonSatelliteToken> = LAST_FDE_UNRESOLVED.with(|slot| {
            slot.borrow()
                .as_ref()
                .map(|unresolved| {
                    unresolved
                        .excluded
                        .iter()
                        .map(|token| satellite_token_from_text(token))
                        .collect()
                })
                .unwrap_or_default()
        });
        c_try!(copy_prefix_to_c(
            FN_NAME,
            "out",
            &values,
            out,
            len,
            out_written,
            out_required,
        ));
        SidereonStatus::Ok
    })
}

/// Copy the stored weighted residuals from the unresolved FDE's detection
/// test, ordered by satellite token. The result is retained on the current
/// thread until the next FDE solve producer begins.
///
/// Safety: out must point to len writable SidereonRaimNormalizedResidual
/// values or be NULL when len is 0; out_written and out_required must point to
/// size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_last_fde_unresolved_raim_normalized_residuals(
    out: *mut SidereonRaimNormalizedResidual,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_last_fde_unresolved_raim_normalized_residuals";
    clear_outputs!([out_written, out_required; out => len], []);
    ffi_boundary(FN_NAME, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(FN_NAME, out_written, out_required));
        let rows = LAST_FDE_UNRESOLVED.with(|slot| {
            slot.borrow()
                .as_ref()
                .map(|unresolved| crate::raim::raim_normalized_residuals_to_c(&unresolved.raim))
                .unwrap_or_default()
        });
        c_try!(copy_prefix_to_c(
            FN_NAME,
            "out",
            &rows,
            out,
            len,
            out_written,
            out_required,
        ));
        SidereonStatus::Ok
    })
}

/// Release an FDE solution handle from sidereon_fde_solve_spp or
/// sidereon_fde_solve_broadcast. Passing NULL is a no-op.
///
/// Safety: sol must be NULL or a live handle from sidereon_fde_solve_spp or
/// sidereon_fde_solve_broadcast that has not already been freed.
#[no_mangle]
pub unsafe extern "C" fn sidereon_fde_solution_free(sol: *mut SidereonFdeSolution) {
    ffi_boundary("sidereon_fde_solution_free", (), || {
        free_boxed(sol);
    });
}

// === CCSDS OEM and OPM navigation data messages ============================
//
// Forgiving readers and round-trippable writers for the CCSDS Orbit Ephemeris
// Message (OEM) and Orbit Parameter Message (OPM), in both KVN and XML
// encodings. Each message parses into an opaque handle; the handle serializes
// back to either encoding. This mirrors the SP3 handle idiom: parse to a handle,
// serialize from the handle, release with the matching _free.

fn robust_config_value_from_c(config: &SidereonSppRobustConfig) -> RobustConfig {
    RobustConfig::default()
        .with_huber_k(config.huber_k)
        .with_scale_floor_m(config.scale_floor_m)
        .with_max_outer(config.max_outer)
        .with_outer_tol_m(config.outer_tol_m)
}

fn default_fde_options() -> SidereonFdeOptions {
    let defaults = FdeOptions::default();
    SidereonFdeOptions {
        p_fa: defaults.raim.p_fa,
        max_exclusions: defaults.max_exclusions,
        max_exclusion_rms_m: defaults.max_exclusion_rms_m,
        weights_mode: SidereonRaimWeightsMode::Solution as u32,
        weights: ptr::null(),
        weight_count: 0,
        n_systems_enabled: false,
        n_systems: 0,
        use_validation_options: false,
        validation: default_validation_options(),
    }
}

/// The options of a search and the coarse search stated in the policy of its inputs.
struct FdeOptionsWithPolicy {
    options: SidereonFdeOptions,
    coarse_search_seeds: Option<usize>,
}

impl From<&SidereonFdeOptions> for FdeOptionsWithPolicy {
    fn from(options: &SidereonFdeOptions) -> Self {
        Self {
            options: *options,
            coarse_search_seeds: None,
        }
    }
}

/// The options with the policy stated in the inputs. Its limits apply to every solve
/// of the search, like those of the options.
fn fde_options_with_policy(
    fn_name: &str,
    options: &SidereonFdeOptions,
    policy: &SidereonSppSolvePolicy,
) -> Result<FdeOptionsWithPolicy, SidereonStatus> {
    let coarse_search_seeds =
        crate::solve::solve_policy_from_c(fn_name, policy)?.coarse_search_seeds;
    let mut options = *options;
    if crate::spp::has_default_limits(policy.use_validation_options, &policy.validation) {
        return Ok(FdeOptionsWithPolicy {
            options,
            coarse_search_seeds,
        });
    }
    if !crate::spp::has_default_limits(options.use_validation_options, &options.validation)
        && validation_options_from_c(true, &options.validation)
            != validation_options_from_c(true, &policy.validation)
    {
        return Err(extra_invalid_arg(
            fn_name,
            "options.validation and policy.validation of the inputs state different limits",
        ));
    }
    options.use_validation_options = true;
    options.validation = policy.validation;
    Ok(FdeOptionsWithPolicy {
        options,
        coarse_search_seeds,
    })
}

/// The engine FDE options the C record and the policy state.
unsafe fn fde_spp_options_from_c(
    fn_name: &str,
    stated: &FdeOptionsWithPolicy,
) -> Result<FdeSppOptions, SidereonStatus> {
    let options = &stated.options;
    let raim = raim_options_from_fde_c(fn_name, options)?;
    let validation = validation_options_from_c(options.use_validation_options, &options.validation);
    let mut fde = FdeOptions::new(raim, options.max_exclusions);
    fde.max_exclusion_rms_m = options.max_exclusion_rms_m;
    Ok(FdeSppOptions::new(fde, validation).with_coarse_search_seeds(stated.coarse_search_seeds))
}

/// Write an FDE outcome into a newly owned handle, or map its failure. A fault
/// the loop could not resolve keeps its last solution, exclusions and detection
/// test for sidereon_last_fde_unresolved.
unsafe fn fde_outcome_to_c(
    fn_name: &str,
    outcome: Result<FdeResult<ReceiverSolution>, FdeError<ReceiverSolution, FdeSppError>>,
    out_solution: *mut *mut SidereonFdeSolution,
    options: &SidereonFdeOptions,
) -> SidereonStatus {
    match outcome {
        Ok(found) => {
            write_boxed_handle(
                out_solution,
                SidereonFdeSolution {
                    solution: found.solution,
                    excluded: found.excluded,
                    iterations: found.iterations,
                    raim: found.raim,
                },
            );
            SidereonStatus::Ok
        }
        Err(FdeError::FaultUnresolved(unresolved)) => {
            set_last_error(format!(
                "{fn_name}: RAIM fault unresolved ({:?}) after excluding {:?}, test statistic {}",
                unresolved.reason, unresolved.excluded, unresolved.raim.test_statistic
            ));
            LAST_FDE_UNRESOLVED.with(|slot| *slot.borrow_mut() = Some(*unresolved));
            SidereonStatus::Solve
        }
        Err(FdeError::Solve(FdeSppError::Spp(error))) => {
            set_last_error(format!("{fn_name}: {error}"));
            if ut1_refusal(&error) {
                SidereonStatus::Ut1OutsideCoverage
            } else {
                SidereonStatus::Solve
            }
        }
        Err(FdeError::Solve(FdeSppError::Validation(error))) => {
            let mut detail = crate::engine_error::solution_validation_error_value(&error);
            if let (
                sidereon_core::quality::SolutionValidationError::DegenerateGeometryGdop(_),
                true,
                true,
            ) = (
                &error,
                options.use_validation_options,
                options.validation.max_gdop_enabled,
            ) {
                detail["fields"]["max_gdop"] =
                    crate::engine_error::engine_f64(options.validation.max_gdop);
            }
            crate::engine_error::record_engine_error(
                crate::engine_error::SidereonEngineErrorFamily::SolutionValidation,
                fn_name,
                detail,
            );
            set_last_error(format!("{fn_name}: solution validation failed: {error:?}"));
            SidereonStatus::Solve
        }
        Err(FdeError::Raim(error)) => {
            record_quality_error_kind(error);
            set_last_error(format!("{fn_name}: RAIM options invalid: {error:?}"));
            SidereonStatus::InvalidArgument
        }
    }
}

/// Drive [`fde_spp`] over any ephemeris source and write the surviving solution
/// into a newly owned handle. The detect/exclude/re-solve loop, the per-iteration
/// engine SPP solve, and the [`validate_receiver_solution`] gate are all the core
/// driver's own; this function only marshals the options in and the result out.
unsafe fn run_fde(
    fn_name: &str,
    eph: &dyn EphemerisSource,
    inputs: SolveInputs,
    with_geodetic: bool,
    options: &FdeOptionsWithPolicy,
    out_solution: *mut *mut SidereonFdeSolution,
) -> SidereonStatus {
    let out_solution = match require_out(out_solution, fn_name, "out_solution") {
        Ok(out) => out,
        Err(status) => return status,
    };
    *out_solution = ptr::null_mut();
    let fde_options = match fde_spp_options_from_c(fn_name, options) {
        Ok(options) => options,
        Err(status) => return status,
    };
    fde_outcome_to_c(
        fn_name,
        fde_spp(eph, &inputs, with_geodetic, &fde_options),
        out_solution,
        &options.options,
    )
}

unsafe fn run_robust_fde(
    fn_name: &str,
    eph: &dyn EphemerisSource,
    inputs: SolveInputs,
    with_geodetic: bool,
    robust: RobustConfig,
    options: &FdeOptionsWithPolicy,
    out_solution: *mut *mut SidereonFdeSolution,
) -> SidereonStatus {
    let out_solution = match require_out(out_solution, fn_name, "out_solution") {
        Ok(out) => out,
        Err(status) => return status,
    };
    *out_solution = ptr::null_mut();
    let fde_options = match fde_spp_options_from_c(fn_name, options) {
        Ok(options) => options,
        Err(status) => return status,
    };
    fde_outcome_to_c(
        fn_name,
        spp_robust_fde_driver(eph, &inputs, with_geodetic, robust, &fde_options),
        out_solution,
        &options.options,
    )
}

/// Refuse inputs that state another robust setting than the argument, which the
/// solve uses.
fn reject_other_robust(
    fn_name: &str,
    inputs: &SidereonSppInputsV2,
    robust: &SidereonSppRobustConfig,
) -> Result<(), SidereonStatus> {
    if robust_config_from_c(inputs)
        .is_some_and(|stated| stated != robust_config_value_from_c(robust))
    {
        return Err(extra_invalid_arg(
            fn_name,
            "the inputs state another robust setting than the robust argument, which the solve uses",
        ));
    }
    Ok(())
}

/// Build the engine [`RaimOptions`] from the C FDE options.
unsafe fn raim_options_from_fde_c(
    fn_name: &str,
    options: &SidereonFdeOptions,
) -> Result<RaimOptions, SidereonStatus> {
    let weights = crate::raim::raim_weights_from_c(
        fn_name,
        options.weights_mode,
        options.weights,
        options.weight_count,
    )?;
    let n_systems = options
        .n_systems_enabled
        .then_some(options.n_systems as isize);
    let mut o = RaimOptions::default();
    o.p_fa = options.p_fa;
    o.weights = weights;
    o.n_systems = n_systems;
    Ok(o)
}

fn fde_unresolved_reason_to_c(reason: FdeUnresolvedReason) -> SidereonFdeUnresolvedReason {
    match reason {
        FdeUnresolvedReason::ExclusionBudgetExhausted => {
            SidereonFdeUnresolvedReason::ExclusionBudgetExhausted
        }
        FdeUnresolvedReason::NoAdmissibleExclusion => {
            SidereonFdeUnresolvedReason::NoAdmissibleExclusion
        }
        // `FdeUnresolvedReason` is non-exhaustive; the message names the
        // variant a later engine adds.
        _ => SidereonFdeUnresolvedReason::Unknown,
    }
}

#[cfg(test)]
mod broadcast_fde_v2_tests {
    use super::*;
    use crate::ephemeris_source::{
        sidereon_ephemeris_source_ref_broadcast, SidereonEphemerisSourceRef,
    };
    use crate::sbas::{
        sidereon_sbas_iono_grid_free, sidereon_sbas_iono_grid_from_igps,
        sidereon_sbas_iono_grid_igps, sidereon_sbas_iono_grid_iodi, SidereonSbasIgp,
        SidereonSbasIgpV2, SidereonSbasIonoGrid,
    };
    use crate::spp::{
        sidereon_spp_inputs_v3_init, SidereonSppInputsV3, SIDEREON_SPP_INPUTS_V3_ABI_VERSION,
    };
    use std::ffi::CString;
    use std::mem::MaybeUninit;
    use std::path::PathBuf;

    #[test]
    fn fde_solve_broadcast_v2_matches_core_for_all_solve_input_channels() {
        let nav_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/nav/ESBC00DNK_R_20201770000_01D_MN.rnx");
        let obs_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/obs/ESBC00DNK_R_20201770000_01D_30S_MO_trim.rnx");
        let nav_bytes = std::fs::read(&nav_path).expect("read ESBC nav");
        let obs_bytes = std::fs::read(&obs_path).expect("read ESBC obs");

        let mut broadcast: *mut SidereonBroadcastEphemeris = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_broadcast_ephemeris_parse_nav(
                    nav_bytes.as_ptr(),
                    nav_bytes.len(),
                    &mut broadcast,
                )
            },
            SidereonStatus::Ok
        );
        let obs_text = std::str::from_utf8(&obs_bytes).expect("utf8 obs");
        let obs_core = sidereon::parse_rinex_obs(obs_text).expect("parse ESBC obs");
        let nav_core = unsafe { (*broadcast).inner.as_ref() };

        let mut rinex_opts =
            sidereon::RinexSppOptions::default_for(&obs_core).expect("default_for");
        rinex_opts.galileo_ionosphere = sidereon::GalileoIonosphereModel::NequickG;
        let assembled = sidereon::spp_inputs_from_rinex_obs(&obs_core, nav_core, &rinex_opts)
            .expect("assemble");
        let mut base_inputs = assembled[0].inputs.clone();
        // Ensure all four channels are populated to exercise every field of SolveInputs:
        // 1) BeiDou Klobuchar, 2) Galileo NeQuick-G, 3) GLONASS channels, 4) optional SBAS iono grid.
        if base_inputs.beidou_klobuchar.is_none() {
            base_inputs.beidou_klobuchar = Some(KlobucharCoeffs {
                alpha: [1.1e-8, 2.2e-8, -5.9e-8, 0.0],
                beta: [9.0e4, 1.6e4, -1.3e5, 0.0],
            });
        }
        if base_inputs.galileo_nequick.is_none() {
            base_inputs.galileo_nequick = Some(GalileoNequickCoeffs {
                ai0: 42.5,
                ai1: 0.12,
                ai2: -0.002,
            });
        }
        // Inject a large outlier on one satellite so FDE performs an exclusion.
        if let Some(obs) = base_inputs.observations.first_mut() {
            obs.pseudorange_m += 250.0;
        }

        // Case A: BeiDou Klobuchar + Galileo NeQuick-G + GLONASS channels (no SBAS grid)
        let sat_cstrings: Vec<CString> = base_inputs
            .observations
            .iter()
            .map(|o| CString::new(o.satellite_id.to_string()).unwrap())
            .collect();
        let c_obs: Vec<SidereonObservation> = base_inputs
            .observations
            .iter()
            .zip(&sat_cstrings)
            .map(|(o, s)| SidereonObservation {
                sat_id: s.as_ptr(),
                pseudorange_m: o.pseudorange_m,
            })
            .collect();
        let c_glonass: Vec<SidereonGlonassChannel> = base_inputs
            .glonass_channels
            .iter()
            .map(|(&slot, &channel)| SidereonGlonassChannel { slot, channel })
            .collect();

        let mut inputs_v3 = MaybeUninit::<SidereonSppInputsV3>::uninit();
        assert_eq!(
            unsafe { sidereon_spp_inputs_v3_init(inputs_v3.as_mut_ptr()) },
            SidereonStatus::Ok
        );
        let mut inputs_v3 = unsafe { inputs_v3.assume_init() };
        assert_eq!(inputs_v3.abi_version, SIDEREON_SPP_INPUTS_V3_ABI_VERSION);
        inputs_v3.base.base.observations = c_obs.as_ptr();
        inputs_v3.base.base.observation_count = c_obs.len();
        inputs_v3.base.base.t_rx_j2000_s = base_inputs.t_rx_j2000_s;
        inputs_v3.base.base.t_rx_second_of_day_s = base_inputs.t_rx_second_of_day_s;
        inputs_v3.base.base.day_of_year = base_inputs.day_of_year;
        inputs_v3.base.base.initial_guess = base_inputs.initial_guess;
        inputs_v3.base.base.ionosphere = base_inputs.corrections.ionosphere;
        inputs_v3.base.base.troposphere = base_inputs.corrections.troposphere;
        inputs_v3.base.base.klobuchar_alpha = base_inputs.klobuchar.alpha;
        inputs_v3.base.base.klobuchar_beta = base_inputs.klobuchar.beta;
        inputs_v3.base.base.pressure_hpa = base_inputs.met.pressure_hpa;
        inputs_v3.base.base.temperature_k = base_inputs.met.temperature_k;
        inputs_v3.base.base.relative_humidity = base_inputs.met.relative_humidity;
        inputs_v3.base.base.with_geodetic = true;
        if let Some(bds) = base_inputs.beidou_klobuchar {
            inputs_v3.base.beidou_klobuchar_enabled = true;
            inputs_v3.base.beidou_klobuchar_alpha = bds.alpha;
            inputs_v3.base.beidou_klobuchar_beta = bds.beta;
        }
        if let Some(gal) = base_inputs.galileo_nequick {
            inputs_v3.galileo_nequick = SidereonGalileoNequickCoeffs {
                present: true,
                ai0: gal.ai0,
                ai1: gal.ai1,
                ai2: gal.ai2,
            };
        }
        inputs_v3.base.glonass_channels = if c_glonass.is_empty() {
            ptr::null()
        } else {
            c_glonass.as_ptr()
        };
        inputs_v3.base.glonass_channel_count = c_glonass.len();

        let mut fde_opts = MaybeUninit::<SidereonFdeOptions>::uninit();
        assert_eq!(
            unsafe { sidereon_fde_options_init(fde_opts.as_mut_ptr()) },
            SidereonStatus::Ok
        );
        let fde_opts = unsafe { fde_opts.assume_init() };

        let expected = fde_spp(nav_core, &base_inputs, true, &FdeSppOptions::default())
            .expect("core fde_spp without sbas");

        let mut c_sol: *mut SidereonFdeSolution = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_fde_solve_broadcast_v2(broadcast, &inputs_v3, &fde_opts, &mut c_sol)
            },
            SidereonStatus::Ok
        );
        let got = unsafe { &*c_sol };
        assert_eq!(got.iterations, expected.iterations);
        assert_eq!(got.excluded, expected.excluded);
        assert_eq!(
            got.solution.position.x_m.to_bits(),
            expected.solution.position.x_m.to_bits()
        );
        assert_eq!(
            got.solution.position.y_m.to_bits(),
            expected.solution.position.y_m.to_bits()
        );
        assert_eq!(
            got.solution.position.z_m.to_bits(),
            expected.solution.position.z_m.to_bits()
        );
        assert_eq!(
            got.raim.test_statistic.to_bits(),
            expected.raim.test_statistic.to_bits()
        );
        unsafe { sidereon_fde_solution_free(c_sol) };

        // Case B: Supply a covering SBAS ionospheric grid around Esbjerg (~55N, 8E)
        // with a real 2020 reference epoch (non-zero t0_j2000_s), verifying both
        // round-trip preservation of t0_j2000_s and bit-exact SPP + FDE variance
        // weighting against core (and that t0_j2000_s == 0.0 differs).
        let igp_epoch_s = base_inputs.t_rx_j2000_s - 60.0;
        let mut c_igps = Vec::new();
        let mut core_igps = Vec::new();
        let mut core_igps_zero_t0 = Vec::new();
        for lat in [40.0, 45.0, 50.0, 55.0, 60.0, 65.0, 75.0] {
            for lon in [-20.0, -10.0, -5.0, 0.0, 5.0, 10.0, 15.0, 20.0, 30.0, 40.0] {
                c_igps.push(SidereonSbasIgpV2 {
                    base: SidereonSbasIgp {
                        lat_deg: lat,
                        lon_deg: lon,
                        vertical_delay_m: 2.5,
                        has_give_variance_m2: true,
                        give_variance_m2: 0.25,
                    },
                    t0_j2000_s: igp_epoch_s,
                });
                core_igps.push(sidereon_core::sbas::SbasIgp {
                    lat_deg: lat,
                    lon_deg: lon,
                    vertical_delay_m: 2.5,
                    give_variance_m2: Some(0.25),
                    t0_j2000_s: igp_epoch_s,
                });
                core_igps_zero_t0.push(sidereon_core::sbas::SbasIgp {
                    lat_deg: lat,
                    lon_deg: lon,
                    vertical_delay_m: 2.5,
                    give_variance_m2: Some(0.25),
                    t0_j2000_s: 0.0,
                });
            }
        }
        let mut sbas_grid: *mut SidereonSbasIonoGrid = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_sbas_iono_grid_from_igps(3, c_igps.as_ptr(), c_igps.len(), &mut sbas_grid)
            },
            SidereonStatus::Ok
        );
        // The variance of this model depends on the age of the grid points.
        assert_eq!(
            unsafe {
                crate::sbas::sidereon_sbas_iono_grid_set_variance_model(
                    sbas_grid,
                    crate::sbas::SidereonSbasIonoVarianceModel::RtklibAgeScaled as u32,
                )
            },
            SidereonStatus::Ok
        );
        let mut got_iodi = 0u8;
        assert_eq!(
            unsafe { sidereon_sbas_iono_grid_iodi(sbas_grid, &mut got_iodi) },
            SidereonStatus::Ok
        );
        assert_eq!(got_iodi, 3);
        let (mut written, mut required) = (0usize, 0usize);
        assert_eq!(
            unsafe {
                sidereon_sbas_iono_grid_igps(
                    sbas_grid,
                    ptr::null_mut(),
                    0,
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(required, c_igps.len());
        let mut round_tripped = vec![c_igps[0]; required];
        assert_eq!(
            unsafe {
                sidereon_sbas_iono_grid_igps(
                    sbas_grid,
                    round_tripped.as_mut_ptr(),
                    round_tripped.len(),
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(written, c_igps.len());
        for row in &round_tripped {
            assert_eq!(row.t0_j2000_s.to_bits(), igp_epoch_s.to_bits());
        }

        let mut with_sbas_inputs = base_inputs.clone();
        with_sbas_inputs.sbas_iono = Some(
            sidereon_core::sbas::SbasIonoGrid::new(core_igps, 3)
                .with_variance_model(sidereon_core::sbas::SbasIonoVarianceModel::RtklibAgeScaled),
        );
        let mut with_zero_t0_inputs = base_inputs.clone();
        with_zero_t0_inputs.sbas_iono = Some(
            sidereon_core::sbas::SbasIonoGrid::new(core_igps_zero_t0, 3)
                .with_variance_model(sidereon_core::sbas::SbasIonoVarianceModel::RtklibAgeScaled),
        );
        inputs_v3.sbas_iono = sbas_grid;
        // The grid corrects every satellite, so coefficients beside it are refused.
        let mut refused: *mut SidereonFdeSolution = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_fde_solve_broadcast_v2(broadcast, &inputs_v3, &fde_opts, &mut refused)
            },
            SidereonStatus::InvalidArgument
        );
        assert!(refused.is_null());
        inputs_v3.base.base.klobuchar_alpha = [0.0; 4];
        inputs_v3.base.base.klobuchar_beta = [0.0; 4];
        inputs_v3.base.beidou_klobuchar_enabled = false;
        inputs_v3.galileo_nequick.present = false;

        let expected_sbas = fde_spp(nav_core, &with_sbas_inputs, true, &FdeSppOptions::default())
            .expect("core fde_spp with sbas");
        let expected_zero_t0 = fde_spp(
            nav_core,
            &with_zero_t0_inputs,
            true,
            &FdeSppOptions::default(),
        )
        .expect("core fde_spp with zero t0");
        assert_ne!(
            expected_sbas.solution.position.x_m.to_bits(),
            expected_zero_t0.solution.position.x_m.to_bits(),
            "non-zero t0_j2000_s must change weighted SBAS FDE position relative to t0=0"
        );

        let mut src = MaybeUninit::<SidereonEphemerisSourceRef>::uninit();
        assert_eq!(
            unsafe { sidereon_ephemeris_source_ref_broadcast(broadcast, src.as_mut_ptr()) },
            SidereonStatus::Ok
        );
        let src = unsafe { src.assume_init() };

        let mut c_sol_sbas: *mut SidereonFdeSolution = ptr::null_mut();
        assert_eq!(
            unsafe { sidereon_fde_solve_with_source(&src, &inputs_v3, &fde_opts, &mut c_sol_sbas) },
            SidereonStatus::Ok
        );
        let got_sbas = unsafe { &*c_sol_sbas };
        assert_eq!(got_sbas.iterations, expected_sbas.iterations);
        assert_eq!(got_sbas.excluded, expected_sbas.excluded);
        assert_eq!(
            got_sbas.solution.position.x_m.to_bits(),
            expected_sbas.solution.position.x_m.to_bits()
        );
        assert_eq!(
            got_sbas.solution.position.y_m.to_bits(),
            expected_sbas.solution.position.y_m.to_bits()
        );
        assert_eq!(
            got_sbas.solution.position.z_m.to_bits(),
            expected_sbas.solution.position.z_m.to_bits()
        );

        // Also pin sidereon_solve_spp_v3 bit-for-bit with non-zero t0_j2000_s.
        let expected_spp = sidereon::solve_spp(
            nav_core,
            &with_sbas_inputs,
            true,
            sidereon_core::positioning::SolvePolicy::default(),
        )
        .expect("core spp with sbas");
        let mut c_spp_sbas: *mut SidereonSppSolution = ptr::null_mut();
        assert_eq!(
            unsafe { crate::spp::sidereon_solve_spp_v3(&src, &inputs_v3, &mut c_spp_sbas) },
            SidereonStatus::Ok
        );
        let got_spp = unsafe { &(*c_spp_sbas).inner };
        assert_eq!(
            got_spp.position.x_m.to_bits(),
            expected_spp.position.x_m.to_bits()
        );
        assert_eq!(
            got_spp.position.y_m.to_bits(),
            expected_spp.position.y_m.to_bits()
        );
        assert_eq!(
            got_spp.position.z_m.to_bits(),
            expected_spp.position.z_m.to_bits()
        );

        // Case C: limits stated in inputs.base.policy apply in all 6 FDE V2/source
        // entry points, and so does a coarse search. Contradicting limits are refused.
        let sp3_bytes = std::fs::read(
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/sp3/igs21114.sp3"),
        )
        .expect("read SP3");
        let mut sp3: *mut SidereonSp3 = ptr::null_mut();
        assert_eq!(
            unsafe { sidereon_sp3_load(sp3_bytes.as_ptr(), sp3_bytes.len(), &mut sp3) },
            SidereonStatus::Ok
        );
        let robust = inputs_v3.base.robust;
        let run = |inputs: &crate::spp::SidereonSppInputsV3, options: &SidereonFdeOptions| {
            [0, 1, 2, 3, 4, 5].map(|entry| unsafe {
                let mut out: *mut SidereonFdeSolution = ptr::null_mut();
                let status = match entry {
                    0 => sidereon_fde_solve_spp_v2(sp3, inputs, options, &mut out),
                    1 => sidereon_fde_solve_broadcast_v2(broadcast, inputs, options, &mut out),
                    2 => sidereon_fde_solve_with_source(&src, inputs, options, &mut out),
                    3 => sidereon_robust_fde_solve_spp_v2(sp3, inputs, &robust, options, &mut out),
                    4 => sidereon_robust_fde_solve_broadcast_v2(
                        broadcast, inputs, &robust, options, &mut out,
                    ),
                    _ => sidereon_robust_fde_solve_with_source(
                        &src, inputs, &robust, options, &mut out,
                    ),
                };
                assert_eq!(status == SidereonStatus::Ok, !out.is_null());
                let position = out.as_ref().map(|out| {
                    let position = &out.solution.position;
                    [position.x_m, position.y_m, position.z_m].map(f64::to_bits)
                });
                sidereon_fde_solution_free(out);
                (status, position)
            })
        };
        let plain = run(&inputs_v3, &fde_opts);
        assert!(plain
            .iter()
            .all(|(status, _)| *status == SidereonStatus::Ok));
        let limits: [fn(&mut SidereonSppValidationOptions); 4] = [
            |limits| {
                limits.max_gdop_enabled = true;
                limits.max_gdop = 0.01;
            },
            |limits| {
                limits.max_pdop_enabled = true;
                limits.max_pdop = 0.01;
            },
            |limits| limits.min_plausible_radius_m = 7.0e6,
            |limits| limits.max_converged_residual_rms_m = 1.0e-15,
        ];
        for limit in limits {
            let mut stated = inputs_v3;
            stated.base.policy.use_validation_options = true;
            limit(&mut stated.base.policy.validation);
            for (status, _) in run(&stated, &fde_opts) {
                assert_eq!(status, SidereonStatus::Solve);
            }
        }
        let mut wide = inputs_v3;
        wide.base.policy.use_validation_options = true;
        wide.base.policy.validation.max_gdop_enabled = true;
        wide.base.policy.validation.max_gdop = 1_000.0;
        assert_eq!(run(&wide, &fde_opts), plain);
        let mut options = fde_opts;
        options.use_validation_options = true;
        options.validation = wide.base.policy.validation;
        assert_eq!(run(&wide, &options), plain);
        options.validation.max_gdop = 999.0;
        for (status, _) in run(&wide, &options) {
            assert_eq!(status, SidereonStatus::InvalidArgument);
        }
        let mut coarse = inputs_v3;
        coarse.base.policy.coarse_search_enabled = true;
        coarse.base.policy.coarse_search_seeds = 4;
        assert!(run(&coarse, &fde_opts)
            .iter()
            .all(|(status, _)| *status == SidereonStatus::Ok));
        coarse.base.policy.coarse_search_seeds = 10_001;
        assert!(run(&coarse, &fde_opts)
            .iter()
            .all(|(status, _)| *status == SidereonStatus::Solve));

        unsafe {
            sidereon_sp3_free(sp3);
            sidereon_spp_solution_free(c_spp_sbas);
            sidereon_fde_solution_free(c_sol_sbas);
            sidereon_sbas_iono_grid_free(sbas_grid);
            sidereon_broadcast_ephemeris_free(broadcast);
        }
    }
}
