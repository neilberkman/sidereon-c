use super::*;
use serde_json::json;
#[cfg(test)]
use sidereon_core::positioning::solve_with_doppler_velocity as core_solve_with_doppler_velocity;
use sidereon_core::positioning::SolvePolicyError;

/// The result of an SPP solve. Opaque to C. Create with sidereon_solve_spp or
/// sidereon_solve_spp_v2 and release with sidereon_spp_solution_free.
pub struct SidereonSppSolution {
    pub(crate) inner: ReceiverSolution,
}

/// A combined SPP position plus optional Doppler velocity result. Opaque to C.
/// Create with sidereon_solve_spp_with_doppler_velocity or
/// sidereon_solve_broadcast_with_doppler_velocity and release with
/// sidereon_spp_doppler_solution_free.
pub struct SidereonSppDopplerSolution {
    pub(crate) receiver: ReceiverSolution,
    pub(crate) velocity: Option<VelocitySolution>,
    pub(crate) velocity_error: Option<VelocityError>,
    pub(crate) velocity_error_detail: Option<SppBatchRowError>,
}

/// Caller-populated inputs for a single SPP solve. Mirrors the engine solve
/// input field for field; the binding adds no defaults or modeling of its own.
/// Initialize with sidereon_spp_inputs_init for the engine's defaults.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSppInputs {
    /// Pointer to observation_count observations.
    pub observations: *const SidereonObservation,
    /// Number of observations pointed to by observations.
    pub observation_count: usize,
    /// Receiver time, seconds past J2000.
    pub t_rx_j2000_s: f64,
    /// Receiver time, second of day.
    pub t_rx_second_of_day_s: f64,
    /// Day of year (1-based, fractional allowed).
    pub day_of_year: f64,
    /// Initial state guess [x_m, y_m, z_m, clock_state].
    pub initial_guess: [f64; 4],
    /// Correct the ionosphere. The init functions set it; in a struct filled with zeros
    /// it is false. It must be false with the pseudorange code
    /// SIDEREON_PSEUDORANGE_CODE_IONOSPHERE_FREE, which has no ionosphere delay left.
    pub ionosphere: bool,
    /// Correct the troposphere. The init functions set it; in a struct filled with zeros
    /// it is false.
    pub troposphere: bool,
    /// Alpha coefficients of the GPS Klobuchar set. Eight zeros in alpha and beta, as the
    /// init functions write them, state no set: a solve takes that of the navigation
    /// product at reception. Where the product has none either and a satellite needs it,
    /// the solve is refused with SIDEREON_STATUS_SOLVE and the field `klobuchar` in the
    /// payload of sidereon_last_engine_error_payload.
    /// sidereon_klobuchar_gps_2004_01_01 gives a set to state then.
    pub klobuchar_alpha: [f64; 4],
    /// Beta coefficients of the GPS Klobuchar set.
    pub klobuchar_beta: [f64; 4],
    /// Surface pressure at the receiver, hPa. Pressure, temperature and humidity all
    /// 0, as the init functions write them, mean that no weather is stated: the solve
    /// takes the standard atmosphere at the receiver's height with a relative humidity
    /// of 0.5. Other values apply as they are, 1013.25, 288.15 and 0.5 included.
    /// Stated weather is refused with the RTKLIB troposphere model, which does not
    /// read it.
    pub pressure_hpa: f64,
    /// Surface temperature, K.
    pub temperature_k: f64,
    /// Relative humidity, 0..1.
    pub relative_humidity: f64,
    /// Also recover the geodetic (lat/lon/height) form of the position. The init
    /// functions set it; in a struct filled with zeros it is false.
    pub with_geodetic: bool,
    /// Which code the pseudoranges are. The broadcast single-frequency group
    /// delay (TGD, BGD) applies to single-frequency code only, as RTKLIB
    /// `prange` applies it to P1 and none under IFLC. A SidereonPseudorangeCode
    /// value; zero-initialized inputs read as
    /// SIDEREON_PSEUDORANGE_CODE_SINGLE_FREQUENCY, and any other value is
    /// refused with SIDEREON_STATUS_INVALID_ARGUMENT.
    pub pseudorange_code: u32,
}

/// Which code an SPP solve's pseudoranges are. Mirrors
/// sidereon_core::positioning::PseudorangeCode.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonPseudorangeCode {
    /// A single-frequency code (L1 C/A, E1, B1I): the broadcast group delay
    /// applies.
    SingleFrequency = 0,
    /// The ionosphere-free combination: no broadcast group delay applies.
    IonosphereFree = 1,
}

pub(crate) fn pseudorange_code_from_c(
    fn_name: &str,
    code: u32,
) -> Result<sidereon_core::positioning::PseudorangeCode, SidereonStatus> {
    match code {
        x if x == SidereonPseudorangeCode::SingleFrequency as u32 => {
            Ok(sidereon_core::positioning::PseudorangeCode::SingleFrequency)
        }
        x if x == SidereonPseudorangeCode::IonosphereFree as u32 => {
            Ok(sidereon_core::positioning::PseudorangeCode::IonosphereFree)
        }
        other => {
            set_last_error(format!("{fn_name}: unknown pseudorange_code {other}"));
            Err(SidereonStatus::InvalidArgument)
        }
    }
}

pub(crate) fn pseudorange_code_to_c(value: sidereon_core::positioning::PseudorangeCode) -> u32 {
    match value {
        sidereon_core::positioning::PseudorangeCode::SingleFrequency => {
            SidereonPseudorangeCode::SingleFrequency as u32
        }
        sidereon_core::positioning::PseudorangeCode::IonosphereFree => {
            SidereonPseudorangeCode::IonosphereFree as u32
        }
    }
}

/// Huber/IRLS robust reweighting controls for SPP V2 inputs. Used only when
/// robust_enabled is true.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSppRobustConfig {
    /// Huber tuning constant.
    pub huber_k: f64,
    /// Minimum robust scale in meters.
    pub scale_floor_m: f64,
    /// Maximum outer robust solves, including the warm start. The engine
    /// default (DEFAULT_ROBUST_MAX_OUTER, 100) is a safeguard: the reweighting
    /// ends when the position settles, when it cycles, or at this cap.
    pub max_outer: usize,
    /// Outer-loop position step tolerance in meters.
    pub outer_tol_m: f64,
}

/// Business-level SPP validation gates.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSppValidationOptions {
    /// Enable the GDOP ceiling.
    pub max_gdop_enabled: bool,
    /// GDOP ceiling when enabled.
    pub max_gdop: f64,
    /// Whether max_pdop is enforced.
    pub max_pdop_enabled: bool,
    /// Optional PDOP ceiling, used only when max_pdop_enabled is true.
    pub max_pdop: f64,
    /// Minimum plausible geocentric receiver radius in meters.
    pub min_plausible_radius_m: f64,
    /// Maximum plausible geocentric receiver radius in meters.
    pub max_plausible_radius_m: f64,
    /// Maximum residual RMS in meters for a solution flagged converged.
    pub max_converged_residual_rms_m: f64,
}

/// SPP solve policy controls.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSppSolvePolicy {
    /// When false, the engine default validation gates are used.
    pub use_validation_options: bool,
    /// Validation gates, used only when use_validation_options is true.
    pub validation: SidereonSppValidationOptions,
    /// Whether to try near-surface coarse-search seeds after the initial guess.
    pub coarse_search_enabled: bool,
    /// Number of coarse-search seeds to generate when enabled.
    pub coarse_search_seeds: usize,
}

/// Extended SPP inputs that expose every engine control currently hidden by the
/// legacy SidereonSppInputs ABI. Initialize with sidereon_spp_inputs_v2_init,
/// then fill base with the ordinary SPP inputs and override optional controls.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSppInputsV2 {
    /// The legacy SPP input fields.
    pub base: SidereonSppInputs,
    /// Whether BeiDou Klobuchar coefficients are supplied. Their delay is that on B1I.
    /// Without them, or with eight zeros, a solve over a broadcast product takes the
    /// BeiDou coefficients of that product valid at reception. Where the product has
    /// none, and over any other ephemeris, BeiDou takes the GPS coefficients.
    pub beidou_klobuchar_enabled: bool,
    /// BeiDou Klobuchar alpha coefficients.
    pub beidou_klobuchar_alpha: [f64; 4],
    /// BeiDou Klobuchar beta coefficients.
    pub beidou_klobuchar_beta: [f64; 4],
    /// Whether robust Huber/IRLS reweighting is enabled.
    pub robust_enabled: bool,
    /// Robust reweighting controls.
    pub robust: SidereonSppRobustConfig,
    /// Solve policy controls. A policy is stated by a coarse search or by a limit
    /// that differs from the engine's. In a batch it applies to its row. A static
    /// solve takes what its epochs state alike, and a DGNSS solve applies it to the
    /// rover. sidereon_solve_with_fallback_v2 has a policy of its own and refuses
    /// one stated here with SIDEREON_STATUS_INVALID_ARGUMENT.
    pub policy: SidereonSppSolvePolicy,
    /// Pointer to glonass_channel_count GLONASS FDMA channel entries, keyed by
    /// slot. Required for any GLONASS observation solved with the ionosphere
    /// correction: the per-satellite G1 carrier is resolved from this map to
    /// scale the L1 Klobuchar delay. NULL with a zero count means no channels,
    /// which leaves every non-GLONASS solve bit-identical. A GLONASS observation
    /// solved with the ionosphere correction and no matching channel, or a
    /// channel outside the -7..=6 FDMA allocation, is left out of the solve and
    /// reported as a rejected satellite with
    /// SIDEREON_SPP_REJECTION_REASON_IONOSPHERE_CARRIER_UNRESOLVED; the rest of
    /// the epoch is solved. Duplicate slots are rejected.
    pub glonass_channels: *const SidereonGlonassChannel,
    /// Number of GLONASS channel entries pointed to by glonass_channels.
    pub glonass_channel_count: usize,
}

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonQzssClock {
    Gps = 0,
    Separate = 1,
}

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonTroposphereModel {
    Rtklib = 0,
    SaastamoinenNiell = 1,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSppModelOptions {
    pub qzss_clock: u32,
    pub troposphere_model: u32,
}

/// Per-epoch input bundle for `sidereon_solve_spp_batch_v2_serial`.
///
/// This V2 struct holds `SidereonSppInputsV2` and does not carry Galileo
/// NeQuick-G coefficients or an SBAS ionospheric grid. Use
/// `SidereonSppBatchInputV3` with `sidereon_solve_spp_batch_v3_serial` to pass
/// all `SolveInputs` fields per epoch.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSppBatchInputV2 {
    pub inputs: SidereonSppInputsV2,
    pub models: SidereonSppModelOptions,
}

/// ABI version for `SidereonSppBatchInputV3`.
pub const SIDEREON_SPP_BATCH_INPUT_V3_ABI_VERSION: u32 = 1;

/// Per-epoch input bundle for `sidereon_solve_spp_batch_v3_serial`, holding the
/// complete `SidereonSppInputsV3` struct (including Galileo NeQuick-G
/// coefficients, optional SBAS ionospheric grid, QZSS clock and troposphere
/// model selectors, per-epoch `with_geodetic`, and per-epoch `policy`).
/// Initialize with `sidereon_spp_batch_input_v3_init`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSppBatchInputV3 {
    /// Must equal `sizeof(SidereonSppBatchInputV3)`.
    pub struct_size: u32,
    /// Must equal `SIDEREON_SPP_BATCH_INPUT_V3_ABI_VERSION`.
    pub abi_version: u32,
    /// Complete V3 per-epoch SPP inputs.
    pub inputs: SidereonSppInputsV3,
}

/// Initialize a `SidereonSppBatchInputV3` struct with engine defaults,
/// `struct_size`, and `abi_version`.
///
/// Safety: `out_input` must point to writable `SidereonSppBatchInputV3` storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_spp_batch_input_v3_init(
    out_input: *mut SidereonSppBatchInputV3,
) -> SidereonStatus {
    const OP: &str = "sidereon_spp_batch_input_v3_init";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_uninit_out(out_input, OP, "out_input"));
        let mut inputs = std::mem::MaybeUninit::<SidereonSppInputsV3>::uninit();
        let st = sidereon_spp_inputs_v3_init(inputs.as_mut_ptr());
        if st != SidereonStatus::Ok {
            return st;
        }
        out.write(SidereonSppBatchInputV3 {
            struct_size: std::mem::size_of::<SidereonSppBatchInputV3>() as u32,
            abi_version: SIDEREON_SPP_BATCH_INPUT_V3_ABI_VERSION,
            inputs: inputs.assume_init(),
        });
        SidereonStatus::Ok
    })
}

/// ABI version for `SidereonSppInputsV3`.
pub const SIDEREON_SPP_INPUTS_V3_ABI_VERSION: u32 = 1;

/// Complete SPP solve inputs exposing every field of `sidereon_core::spp::SolveInputs`:
/// legacy inputs, BeiDou Klobuchar, Galileo NeQuick-G, optional SBAS ionospheric grid,
/// GLONASS FDMA channels, robust Huber/IRLS controls, policy, and QZSS/troposphere
/// model selectors. Initialize with `sidereon_spp_inputs_v3_init`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSppInputsV3 {
    /// Must equal `SIDEREON_SPP_INPUTS_V3_ABI_VERSION`.
    pub abi_version: u32,
    /// V2 SPP inputs (legacy inputs, BeiDou Klobuchar, robust config, solve policy, GLONASS channels).
    pub base: SidereonSppInputsV2,
    /// Galileo NeQuick-G coefficients. With `present` false a solve takes those of the
    /// navigation product at reception, and the GPS Klobuchar set where it has none.
    /// `sidereon_galileo_nequick_use_gps_klobuchar` states the GPS set for Galileo
    /// whatever the product has.
    pub galileo_nequick: SidereonGalileoNequickCoeffs,
    /// Optional SBAS ionospheric grid handle, or NULL. It corrects every satellite:
    /// where the ionosphere is corrected, coefficients beside it are refused. With NULL
    /// and no stated coefficients, a solve over an SBAS-corrected source takes the grid
    /// of that source.
    pub sbas_iono: *const crate::sbas::SidereonSbasIonoGrid,
    /// QZSS clock and troposphere model selectors.
    pub models: SidereonSppModelOptions,
}

/// Initialize a `SidereonSppInputsV3` struct with engine defaults.
///
/// Safety: `out_inputs` must point to writable `SidereonSppInputsV3` storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_spp_inputs_v3_init(
    out_inputs: *mut SidereonSppInputsV3,
) -> SidereonStatus {
    const OP: &str = "sidereon_spp_inputs_v3_init";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_uninit_out(out_inputs, OP, "out_inputs"));
        out.write(SidereonSppInputsV3 {
            abi_version: SIDEREON_SPP_INPUTS_V3_ABI_VERSION,
            base: default_spp_inputs_v2(),
            galileo_nequick: SidereonGalileoNequickCoeffs {
                present: false,
                ai0: 0.0,
                ai1: 0.0,
                ai2: 0.0,
            },
            sbas_iono: ptr::null(),
            models: default_spp_model_options(),
        });
        SidereonStatus::Ok
    })
}

pub(crate) fn galileo_nequick_from_c(
    coeffs: &SidereonGalileoNequickCoeffs,
) -> Option<GalileoNequickCoeffs> {
    coeffs.present.then_some(GalileoNequickCoeffs {
        ai0: coeffs.ai0,
        ai1: coeffs.ai1,
        ai2: coeffs.ai2,
    })
}

pub(crate) unsafe fn build_spp_solve_inputs_v3(
    fn_name: &str,
    inputs: &SidereonSppInputsV3,
) -> Result<SolveInputs, SidereonStatus> {
    if inputs.abi_version != SIDEREON_SPP_INPUTS_V3_ABI_VERSION {
        set_last_error(format!(
            "{fn_name}: unsupported SidereonSppInputsV3 abi_version {}",
            inputs.abi_version
        ));
        return Err(SidereonStatus::InvalidArgument);
    }
    let mut solve_inputs =
        build_spp_solve_inputs_with_models(fn_name, &inputs.base, &inputs.models)?;
    solve_inputs.galileo_nequick = galileo_nequick_from_c(&inputs.galileo_nequick);
    if !inputs.sbas_iono.is_null() {
        solve_inputs.sbas_iono = Some((*inputs.sbas_iono).inner.clone());
        if solve_inputs.corrections.ionosphere {
            for (name, stated) in [
                (
                    "klobuchar_alpha and klobuchar_beta",
                    solve_inputs.klobuchar != KlobucharCoeffs::UNSTATED,
                ),
                ("beidou_klobuchar", solve_inputs.beidou_klobuchar.is_some()),
                ("galileo_nequick", solve_inputs.galileo_nequick.is_some()),
            ] {
                if stated {
                    return Err(extra_invalid_arg(
                        fn_name,
                        format!(
                            "{name} not used: sbas_iono corrects the ionosphere of every satellite"
                        ),
                    ));
                }
            }
        }
    }
    Ok(solve_inputs)
}

/// Solve a single SPP epoch against any ephemeris source described by
/// `SidereonEphemerisSourceRef` using the complete `SidereonSppInputsV3` struct.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_spp_v3(
    source: *const crate::ephemeris_source::SidereonEphemerisSourceRef,
    inputs: *const SidereonSppInputsV3,
    out_solution: *mut *mut SidereonSppSolution,
) -> SidereonStatus {
    solve_spp_v3_impl(
        "sidereon_solve_spp_v3",
        source,
        inputs,
        crate::ionex::default_nequick_g_arithmetic(),
        out_solution,
    )
}

/// `sidereon_solve_spp_v3` with a choice of the NeQuick-G arithmetic, a
/// `SidereonNequickGArithmetic` code. `sidereon_solve_spp_v3` is exact. An unknown code
/// is refused with `SIDEREON_STATUS_INVALID_ARGUMENT`. NeQuick-G is evaluated where the
/// ionosphere is corrected without an SBAS grid, stated or of the source, and the
/// inputs or the navigation product state Galileo coefficients. Where the ionosphere is
/// corrected otherwise, the fast code is refused with
/// `SIDEREON_STATUS_INVALID_ARGUMENT`.
///
/// Safety: as `sidereon_solve_spp_v3`.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_solve_spp_v3_with_nequick_g_arithmetic(
    source: *const crate::ephemeris_source::SidereonEphemerisSourceRef,
    inputs: *const SidereonSppInputsV3,
    nequick_g_arithmetic: u32,
    out_solution: *mut *mut SidereonSppSolution,
) -> SidereonStatus {
    solve_spp_v3_impl(
        "sidereon_solve_spp_v3_with_nequick_g_arithmetic",
        source,
        inputs,
        nequick_g_arithmetic,
        out_solution,
    )
}

#[allow(clippy::too_many_arguments)]
unsafe fn solve_spp_v3_impl(
    operation: &'static str,
    source: *const crate::ephemeris_source::SidereonEphemerisSourceRef,
    inputs: *const SidereonSppInputsV3,
    nequick_g_arithmetic: u32,
    out_solution: *mut *mut SidereonSppSolution,
) -> SidereonStatus {
    crate::engine_error::engine_error_operation_boundary(operation, SidereonStatus::Panic, || {
        let out_ptr = out_solution;
        let out_ref = c_try!(require_out(out_ptr, operation, "out_solution"));
        *out_ref = ptr::null_mut();
        let arithmetic = c_try!(nequick_g_arithmetic_from_c(operation, nequick_g_arithmetic));
        let inputs = c_try!(require_ref(inputs, operation, "inputs"));
        let solve_inputs = c_try!(build_spp_solve_inputs_v3(operation, inputs));
        c_try!(reject_unused_nequick_g_arithmetic_with_source(
            operation,
            arithmetic,
            source,
            &solve_inputs
        ));
        let policy = c_try!(crate::solve::solve_policy_from_c(
            operation,
            &inputs.base.policy
        ));
        let with_geodetic = inputs.base.base.with_geodetic;
        let solve_res = crate::ephemeris_source::with_ephemeris_source(operation, source, |eph| {
            let eph = &NequickGArithmeticSource::new(eph, arithmetic);
            guard(operation, SidereonStatus::Solve, || {
                sidereon::solve_spp(eph, &solve_inputs, with_geodetic, policy)
            })
        });
        match solve_res {
            Ok(Ok(inner)) => {
                write_boxed_handle(out_ptr, SidereonSppSolution { inner });
                SidereonStatus::Ok
            }
            Ok(Err(status)) | Err(status) => status,
        }
    })
}

/// Solve a single SPP epoch at an exact receive epoch against any ephemeris
/// source described by `SidereonEphemerisSourceRef` using `SidereonSppInputsV3`.
/// `receive_epoch` takes the place of `t_rx_j2000_s` in `inputs`, which is not read.
///
/// Safety: `source`, `inputs`, and `receive_epoch` must point to live/readable
/// values; `out_solution` must point to writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_spp_v3_at_exact_epoch(
    source: *const crate::ephemeris_source::SidereonEphemerisSourceRef,
    inputs: *const SidereonSppInputsV3,
    receive_epoch: *const SidereonExactEpoch,
    out_solution: *mut *mut SidereonSppSolution,
) -> SidereonStatus {
    solve_spp_v3_at_exact_epoch_impl(
        "sidereon_solve_spp_v3_at_exact_epoch",
        source,
        inputs,
        receive_epoch,
        crate::ionex::default_nequick_g_arithmetic(),
        out_solution,
    )
}

/// `sidereon_solve_spp_v3_at_exact_epoch` with a choice of the NeQuick-G arithmetic, a
/// `SidereonNequickGArithmetic` code. `sidereon_solve_spp_v3_at_exact_epoch` is exact.
/// An unknown code is refused with `SIDEREON_STATUS_INVALID_ARGUMENT`. NeQuick-G is
/// evaluated where the ionosphere is corrected without an SBAS grid, stated or of the
/// source, and the inputs or the navigation product state Galileo coefficients. Where
/// the ionosphere is corrected otherwise, the fast code is refused with
/// `SIDEREON_STATUS_INVALID_ARGUMENT`.
///
/// Safety: `source`, `inputs`, and `receive_epoch` must point to live/readable
/// values; `out_solution` must point to writable storage.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_solve_spp_v3_at_exact_epoch_with_nequick_g_arithmetic(
    source: *const crate::ephemeris_source::SidereonEphemerisSourceRef,
    inputs: *const SidereonSppInputsV3,
    receive_epoch: *const SidereonExactEpoch,
    nequick_g_arithmetic: u32,
    out_solution: *mut *mut SidereonSppSolution,
) -> SidereonStatus {
    solve_spp_v3_at_exact_epoch_impl(
        "sidereon_solve_spp_v3_at_exact_epoch_with_nequick_g_arithmetic",
        source,
        inputs,
        receive_epoch,
        nequick_g_arithmetic,
        out_solution,
    )
}

#[allow(clippy::too_many_arguments)]
unsafe fn solve_spp_v3_at_exact_epoch_impl(
    operation: &'static str,
    source: *const crate::ephemeris_source::SidereonEphemerisSourceRef,
    inputs: *const SidereonSppInputsV3,
    receive_epoch: *const SidereonExactEpoch,
    nequick_g_arithmetic: u32,
    out_solution: *mut *mut SidereonSppSolution,
) -> SidereonStatus {
    crate::engine_error::engine_error_operation_boundary(operation, SidereonStatus::Panic, || {
        let out_ptr = out_solution;
        let out_ref = c_try!(require_out(out_ptr, operation, "out_solution"));
        *out_ref = ptr::null_mut();
        let arithmetic = c_try!(nequick_g_arithmetic_from_c(operation, nequick_g_arithmetic));
        let inputs = c_try!(require_ref(inputs, operation, "inputs"));
        let receive_epoch = c_try!(require_ref(receive_epoch, operation, "receive_epoch"));
        let mut solve_inputs = c_try!(build_spp_solve_inputs_v3(operation, inputs));
        solve_inputs.t_rx_j2000_s = receive_epoch.inner.j2000_seconds();
        c_try!(reject_unused_nequick_g_arithmetic_with_source(
            operation,
            arithmetic,
            source,
            &solve_inputs
        ));
        let exact_inputs = sidereon_core::positioning::ExactSolveInputs {
            inputs: solve_inputs,
            receive_epoch: receive_epoch.inner,
        };
        let policy = c_try!(crate::solve::solve_policy_from_c(
            operation,
            &inputs.base.policy
        ));
        let with_geodetic = inputs.base.base.with_geodetic;
        let solve_res = crate::ephemeris_source::with_ephemeris_source(operation, source, |eph| {
            let eph = &NequickGArithmeticSource::new(eph, arithmetic);
            guard_result(operation, SidereonStatus::Solve, || {
                sidereon_core::positioning::solve_with_exact_epoch_and_policy(
                    eph,
                    &exact_inputs,
                    with_geodetic,
                    policy,
                )
            })
        });
        match solve_res {
            Ok(Ok(inner)) => {
                write_boxed_handle(out_ptr, SidereonSppSolution { inner });
                SidereonStatus::Ok
            }
            Ok(Err(status)) | Err(status) => status,
        }
    })
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_spp_model_options_init(
    out_options: *mut SidereonSppModelOptions,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_spp_model_options_init",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out_options,
                "sidereon_spp_model_options_init",
                "out_options"
            ));
            *out = default_spp_model_options();
            SidereonStatus::Ok
        },
    )
}

pub(super) fn spp_model_options_from_c(
    fn_name: &str,
    options: &SidereonSppModelOptions,
) -> Result<
    (
        sidereon_core::positioning::QzssClock,
        sidereon_core::positioning::TroposphereModel,
    ),
    SidereonStatus,
> {
    let qzss_clock = match options.qzss_clock {
        value if value == SidereonQzssClock::Gps as u32 => {
            sidereon_core::positioning::QzssClock::Gps
        }
        value if value == SidereonQzssClock::Separate as u32 => {
            sidereon_core::positioning::QzssClock::Separate
        }
        value => {
            set_last_error(format!("{fn_name}: invalid QZSS clock selector {value}"));
            return Err(SidereonStatus::InvalidArgument);
        }
    };
    let troposphere_model = match options.troposphere_model {
        value if value == SidereonTroposphereModel::Rtklib as u32 => {
            sidereon_core::positioning::TroposphereModel::Rtklib
        }
        value if value == SidereonTroposphereModel::SaastamoinenNiell as u32 => {
            sidereon_core::positioning::TroposphereModel::SaastamoinenNiell
        }
        value => {
            set_last_error(format!("{fn_name}: invalid troposphere selector {value}"));
            return Err(SidereonStatus::InvalidArgument);
        }
    };
    Ok((qzss_clock, troposphere_model))
}

pub(super) unsafe fn build_spp_solve_inputs_with_models(
    fn_name: &str,
    inputs: &SidereonSppInputsV2,
    options: *const SidereonSppModelOptions,
) -> Result<SolveInputs, SidereonStatus> {
    let mut solve_inputs = build_spp_solve_inputs(
        fn_name,
        &inputs.base,
        beidou_klobuchar_from_c(inputs),
        robust_config_from_c(inputs),
        glonass_channels_from_c(fn_name, inputs)?,
    )?;
    if !options.is_null() {
        let (qzss_clock, troposphere_model) = spp_model_options_from_c(fn_name, &*options)?;
        solve_inputs.qzss_clock = qzss_clock;
        solve_inputs.troposphere_model = troposphere_model;
        reject_unread_weather(
            fn_name,
            solve_inputs.corrections,
            solve_inputs.met,
            troposphere_model,
        )?;
    }
    Ok(solve_inputs)
}

/// Refuse surface weather beside the RTKLIB troposphere model, which takes the
/// standard atmosphere. With the troposphere off the weather is accepted: C cannot
/// tell a correction that is stated as off from one that is not stated.
pub(crate) fn reject_unread_weather(
    fn_name: &str,
    corrections: Corrections,
    met: SurfaceMet,
    model: sidereon_core::positioning::TroposphereModel,
) -> Result<(), SidereonStatus> {
    if corrections.troposphere
        && model == sidereon_core::positioning::TroposphereModel::Rtklib
        && met != SurfaceMet::UNSTATED
    {
        return Err(extra_invalid_arg(
            fn_name,
            "pressure_hpa, temperature_k and relative_humidity are not used by troposphere_model SIDEREON_TROPOSPHERE_MODEL_RTKLIB",
        ));
    }
    Ok(())
}

/// Refuse the fast NeQuick-G arithmetic where the ionosphere is corrected and no
/// solve over `source` corrects it with NeQuick-G. Without any correction it is
/// accepted, as above.
pub(crate) fn reject_unused_nequick_g_arithmetic<'a>(
    fn_name: &str,
    arithmetic: NequickGArithmetic,
    source: &dyn EphemerisSource,
    inputs: impl IntoIterator<Item = &'a SolveInputs>,
) -> Result<(), SidereonStatus> {
    reject_nequick_g_arithmetic_unless_read(
        fn_name,
        arithmetic,
        inputs.into_iter().map(|inputs| {
            (
                inputs.corrections.ionosphere,
                takes_nequick_g(source, &StatedIonosphere::from(inputs), true),
            )
        }),
    )
}

/// The same over the source of a reference.
pub(crate) unsafe fn reject_unused_nequick_g_arithmetic_with_source(
    fn_name: &str,
    arithmetic: NequickGArithmetic,
    source: *const crate::ephemeris_source::SidereonEphemerisSourceRef,
    inputs: &SolveInputs,
) -> Result<(), SidereonStatus> {
    crate::ephemeris_source::with_ephemeris_source(fn_name, source, |source| {
        reject_unused_nequick_g_arithmetic(fn_name, arithmetic, source, [inputs])
    })?
}

/// What the inputs of a solve state for the ionosphere.
pub(crate) struct StatedIonosphere<'a> {
    klobuchar: &'a KlobucharCoeffs,
    beidou_klobuchar: Option<&'a KlobucharCoeffs>,
    galileo_nequick: Option<GalileoNequickCoeffs>,
    sbas_iono: bool,
    t_rx_j2000_s: f64,
}

impl<'a> From<&'a SolveInputs> for StatedIonosphere<'a> {
    fn from(inputs: &'a SolveInputs) -> Self {
        Self {
            klobuchar: &inputs.klobuchar,
            beidou_klobuchar: inputs.beidou_klobuchar.as_ref(),
            galileo_nequick: inputs.galileo_nequick,
            sbas_iono: inputs.sbas_iono.is_some(),
            t_rx_j2000_s: inputs.t_rx_j2000_s,
        }
    }
}

impl<'a> From<&'a sidereon_core::positioning::StaticEpoch> for StatedIonosphere<'a> {
    fn from(epoch: &'a sidereon_core::positioning::StaticEpoch) -> Self {
        Self {
            klobuchar: &epoch.klobuchar,
            beidou_klobuchar: epoch.beidou_klobuchar.as_ref(),
            galileo_nequick: epoch.galileo_nequick,
            sbas_iono: epoch.sbas_iono.is_some(),
            t_rx_j2000_s: epoch.t_rx_j2000_s,
        }
    }
}

/// Whether a solve with the ionosphere on gives Galileo NeQuick-G: with the stated
/// coefficients, or with those of the product at reception. An SBAS grid corrects every
/// satellite in its place, a stated one or that of `source`, which is taken where no
/// coefficients are stated and `source_grid` is set. A source with times in another scale
/// than GPS time counts as one with coefficients, since the time to look them up at is
/// not at hand.
pub(crate) fn takes_nequick_g(
    source: &(impl EphemerisSource + ?Sized),
    stated: &StatedIonosphere<'_>,
    source_grid: bool,
) -> bool {
    // Eight zeros state no set, as the engine reads them.
    let states = |set: &KlobucharCoeffs| {
        set.alpha
            .iter()
            .chain(&set.beta)
            .any(|value| value * value != 0.0)
    };
    if stated.sbas_iono {
        return false;
    }
    if let Some(coeffs) = stated.galileo_nequick {
        return coeffs != GalileoNequickCoeffs::USE_GPS_KLOBUCHAR;
    }
    if !matches!(source.query_time_scale(), None | Some(TimeScale::Gpst)) {
        return true;
    }
    let takes_grid =
        source_grid && !states(stated.klobuchar) && !stated.beidou_klobuchar.is_some_and(states);
    if takes_grid
        && source
            .sbas_iono_grid_at_gpst_j2000_s(stated.t_rx_j2000_s)
            .is_some()
    {
        return false;
    }
    source
        .broadcast_ionosphere_at_gpst_j2000_s(stated.t_rx_j2000_s)
        .galileo
        .is_some()
}

/// The same for solves given as whether each corrects the ionosphere, and whether
/// NeQuick-G is what it corrects Galileo satellites with then.
pub(crate) fn reject_nequick_g_arithmetic_unless_read(
    fn_name: &str,
    arithmetic: NequickGArithmetic,
    solves: impl IntoIterator<Item = (bool, bool)>,
) -> Result<(), SidereonStatus> {
    if arithmetic == NequickGArithmetic::default() {
        return Ok(());
    }
    let mut corrected = false;
    for (ionosphere, nequick_g) in solves {
        if ionosphere && nequick_g {
            return Ok(());
        }
        corrected |= ionosphere;
    }
    if corrected {
        return Err(unused_nequick_g_arithmetic(fn_name));
    }
    Ok(())
}

fn unused_nequick_g_arithmetic(fn_name: &str) -> SidereonStatus {
    extra_invalid_arg(
        fn_name,
        "nequick_g_arithmetic is not used: nothing corrects the ionosphere with NeQuick-G",
    )
}

/// Why an SPP observation was excluded from the final solve.
///
/// Invalid pseudoranges are rejected before satellite selection. Remaining rows
/// report the first reason in the core policy order: strict SSR correction-size
/// refusal, NoEphemeris, LowElevation, SbasIonoUncovered, then
/// IonosphereCarrierUnresolved. A satellite both below the mask and without a
/// carrier is reported as LowElevation. SbasWithdrawn is not reported by SPP.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonSppRejectionReason {
    /// No usable ephemeris was available at the transmit epoch.
    NoEphemeris = 0,
    /// The satellite was below the elevation mask.
    LowElevation = 1,
    /// The SBAS correction has withdrawn this satellite.
    SbasWithdrawn = 2,
    /// The SBAS ionosphere grid does not cover this line of sight.
    SbasIonoUncovered = 3,
    /// The ionosphere correction was requested and the satellite has no
    /// resolvable carrier frequency to scale the L1 delay to: a GLONASS
    /// satellite with no channel in glonass_channels, or a channel outside the
    /// -7..=6 FDMA allocation. GPS, QZSS, SBAS, Galileo, BeiDou and NavIC have
    /// fixed carriers and are never reported with this reason. The satellite is
    /// left out, as RTKLIB `rescode` leaves out a satellite whose `sat2freq` is
    /// zero, and the rest of the epoch is solved.
    IonosphereCarrierUnresolved = 4,
    /// Strict SSR size policy refused the orbit/clock correction. Read the exact
    /// magnitudes from the V2 rejected-satellite record.
    SsrCorrectionExceedsLimit = 5,
    /// Pseudorange is NaN or infinite.
    NonFinitePseudorange = 6,
    /// Pseudorange is zero or negative.
    NonPositivePseudorange = 7,
}

/// A rejected satellite and the first reason it was excluded.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSppRejectedSat {
    /// Satellite token.
    pub sat_id: SidereonSatelliteToken,
    /// Rejection reason.
    pub reason: SidereonSppRejectionReason,
}

/// Rejected satellite with the exact SSR size payload when the rejection was
/// caused by the strict correction-size policy.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSppRejectedSatV2 {
    /// Satellite token.
    pub sat_id: SidereonSatelliteToken,
    /// First rejection reason.
    pub reason: SidereonSppRejectionReason,
    /// Whether the reason carries SSR correction magnitudes.
    pub has_size: bool,
    /// Refused orbit correction magnitude in metres; zero when absent.
    pub orbit_m: f64,
    /// Refused clock correction in metres, preserving its sign; zero when absent.
    pub clock_m: f64,
}

/// Receiver clock for one GNSS system.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSppSystemClock {
    /// GNSS system.
    pub system: SidereonGnssSystem,
    /// Absolute receiver clock for this system in seconds.
    pub rx_clock_s: f64,
}

/// Per-constellation time (clock) DOP for one GNSS system: the square root of
/// that system's clock cofactor variance from the converged geometry.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSppSystemTdop {
    /// GNSS system.
    pub system: SidereonGnssSystem,
    /// Time DOP for this system. The reference system's value equals
    /// SidereonDop.tdop.
    pub tdop: f64,
}

/// One Doppler row for an SPP-family receiver velocity solve.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSppDopplerObservation {
    /// Null-terminated satellite token, for example G08.
    pub sat_id: *const c_char,
    /// Doppler shift in hertz.
    pub doppler_hz: f64,
    /// Carrier frequency in hertz.
    pub carrier_hz: f64,
    /// Satellite clock drift in seconds per second.
    pub sat_clock_drift_s_s: f64,
}

/// SPP Doppler velocity solve error category.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonSppDopplerVelocityErrorKind {
    /// No Doppler velocity error occurred.
    None = 0,
    /// No Doppler rows were supplied.
    NoObservations = 1,
    /// Fewer than four usable satellites remained.
    TooFewSatellites = 2,
    /// The velocity normal matrix was singular.
    SingularGeometry = 3,
    /// A satellite appeared more than once.
    DuplicateObservation = 4,
    /// Doppler conversion needed a positive finite carrier frequency.
    InvalidCarrier = 5,
    /// A scalar input was malformed.
    InvalidInput = 6,
    /// A Doppler row carried a non-finite value.
    InvalidObservation = 7,
    /// The receiver state or receive epoch was non-finite.
    InvalidReceiverState = 8,
}

/// Solver termination status.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonSppSolveStatus {
    /// First-order optimality tolerance was reached.
    GradientTolerance = 0,
    /// Relative cost reduction tolerance was reached.
    CostTolerance = 1,
    /// Relative step tolerance was reached.
    StepTolerance = 2,
    /// Maximum residual evaluations were reached.
    MaxEvaluations = 3,
    /// The positioning solve ended with a least-squares step below its
    /// tolerance at a satellite selection that held (RTKLIB `estpos`'s
    /// `norm(dx) < 1E-4`), or a robust solve's position and selection
    /// settled. The solve converged.
    SelectionSettled = 4,
    /// A robust-reweighted solve spent its outer solve budget before its
    /// position and selection settled. The solve did not converge.
    OuterBudgetExhausted = 5,
    /// A robust reweighting returned within outer_tol_m of a state it reached
    /// two or more solves earlier, at the same selection, by a step no smaller
    /// than the one that led there: it was cycling (typically the robust scale
    /// alternating between two medians) and stopped there. The solve did not
    /// converge.
    OuterOscillation = 6,
}

/// Iteration, convergence, correction, and validation metadata for SPP.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSppMetadata {
    /// The trust-region iterations of every solve plus one per least-squares
    /// step.
    pub iterations: usize,
    /// Whether the whole solve converged. A robust solve that spent its outer
    /// budget reports false with OUTER_BUDGET_EXHAUSTED, and one that cycled
    /// false with OUTER_OSCILLATION.
    pub converged: bool,
    /// How the whole solve ended; a settled solve reports SELECTION_SETTLED.
    pub status: SidereonSppSolveStatus,
    /// Whether ionosphere correction was applied.
    pub ionosphere_applied: bool,
    /// Whether troposphere correction was applied.
    pub troposphere_applied: bool,
    /// Number of robust outer iterations beyond the warm start.
    pub outer_iterations: usize,
    /// Whether final_robust_scale_m is present.
    pub has_final_robust_scale_m: bool,
    /// Final robust MAD scale in meters when present.
    pub final_robust_scale_m: f64,
    /// Number of satellites used in the final solve.
    pub used_count: usize,
    /// Number of GNSS systems in the final solve.
    pub system_count: usize,
    /// Degrees of freedom, used_count minus position and clock parameters.
    pub redundancy: i64,
    /// Whether residual-based RAIM can test the final solve.
    pub raim_checkable: bool,
    /// Geometry observability and covariance-validation diagnostics.
    pub geometry_quality: SidereonGeometryQuality,
    /// UT1 departure a permissive UT1 policy of the ephemeris source accepted
    /// while forming the solve; SIDEREON_UT1_DEGRADATION_NONE when UT1 came
    /// from the table or was not read.
    pub ut1_degraded: SidereonUt1Degradation,
}

/// Initialize the ordinary SPP inputs with the engine's defaults. Set the
/// observations, the receive time and the initial guess after this call.
///
/// `with_geodetic` is an ordinary flag: in a struct filled with zeros it is
/// false, and the solution then has no geodetic coordinates. After this call it
/// is true.
///
/// Safety: out_inputs must point to a SidereonSppInputs.
#[no_mangle]
pub unsafe extern "C" fn sidereon_spp_inputs_init(
    out_inputs: *mut SidereonSppInputs,
) -> SidereonStatus {
    ffi_boundary("sidereon_spp_inputs_init", SidereonStatus::Panic, || {
        let out_inputs = c_try!(require_out(
            out_inputs,
            "sidereon_spp_inputs_init",
            "out_inputs"
        ));
        *out_inputs = default_spp_inputs_v2().base;
        SidereonStatus::Ok
    })
}

/// Initialize an SPP V2 input struct with engine defaults for optional controls.
/// After this call, fill inputs->base with the ordinary SPP fields and override
/// any V2 controls needed by the solve.
///
/// Safety: out_inputs must point to a SidereonSppInputsV2.
#[no_mangle]
pub unsafe extern "C" fn sidereon_spp_inputs_v2_init(
    out_inputs: *mut SidereonSppInputsV2,
) -> SidereonStatus {
    ffi_boundary("sidereon_spp_inputs_v2_init", SidereonStatus::Panic, || {
        let out_inputs = c_try!(require_out(
            out_inputs,
            "sidereon_spp_inputs_v2_init",
            "out_inputs"
        ));
        *out_inputs = default_spp_inputs_v2();
        SidereonStatus::Ok
    })
}

/// Copy the ECEF position [x_m, y_m, z_m] into out_xyz, which must hold at
/// least 3 doubles.
///
/// Safety: sol must be a live solution handle; out_xyz must point to at least
/// len writable doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_spp_solution_position(
    sol: *const SidereonSppSolution,
    out_xyz: *mut f64,
    len: usize,
) -> SidereonStatus {
    clear_outputs!([out_xyz => len.min(3)], [sol]);
    ffi_boundary(
        "sidereon_spp_solution_position",
        SidereonStatus::Panic,
        || {
            c_try!(require_out(
                out_xyz,
                "sidereon_spp_solution_position",
                "out_xyz"
            ));
            zero_f64_prefix(out_xyz, len, 3);
            let sol = c_try!(require_ref(
                sol,
                "sidereon_spp_solution_position",
                "solution"
            ));
            let p = &sol.inner.position;
            c_try!(copy_exact_f64s(
                "sidereon_spp_solution_position",
                "out_xyz",
                out_xyz,
                len,
                &[p.x_m, p.y_m, p.z_m],
            ));
            SidereonStatus::Ok
        },
    )
}

/// Copy the geodetic receiver position into *out_geodetic and set *out_present.
/// If the solve did not request geodetic output, *out_present is false and
/// *out_geodetic is all zeros.
///
/// Safety: sol must be a live solution handle; out_geodetic and out_present
/// must point to writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_spp_solution_geodetic(
    sol: *const SidereonSppSolution,
    out_geodetic: *mut SidereonGeodetic,
    out_present: *mut bool,
) -> SidereonStatus {
    clear_outputs!([out_geodetic, out_present], [sol]);
    ffi_boundary(
        "sidereon_spp_solution_geodetic",
        SidereonStatus::Panic,
        || {
            let out_geodetic = c_try!(require_out(
                out_geodetic,
                "sidereon_spp_solution_geodetic",
                "out_geodetic"
            ));
            *out_geodetic = empty_geodetic();
            let out_present = c_try!(require_out(
                out_present,
                "sidereon_spp_solution_geodetic",
                "out_present"
            ));
            *out_present = false;
            let sol = c_try!(require_ref(
                sol,
                "sidereon_spp_solution_geodetic",
                "solution"
            ));
            if let Some(geodetic) = sol.inner.geodetic {
                *out_geodetic = SidereonGeodetic {
                    lat_rad: geodetic.lat_rad,
                    lon_rad: geodetic.lon_rad,
                    height_m: geodetic.height_m,
                };
                *out_present = true;
            }
            SidereonStatus::Ok
        },
    )
}

/// Write the receiver clock bias in seconds to *out_rx_clock_s.
///
/// Safety: sol must be a live solution handle; out_rx_clock_s must point to a
/// double.
#[no_mangle]
pub unsafe extern "C" fn sidereon_spp_solution_rx_clock_s(
    sol: *const SidereonSppSolution,
    out_rx_clock_s: *mut f64,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_spp_solution_rx_clock_s",
        SidereonStatus::Panic,
        || {
            let out_rx_clock_s = c_try!(require_out(
                out_rx_clock_s,
                "sidereon_spp_solution_rx_clock_s",
                "out_rx_clock_s"
            ));
            *out_rx_clock_s = 0.0;
            let sol = c_try!(require_ref(
                sol,
                "sidereon_spp_solution_rx_clock_s",
                "solution"
            ));
            *out_rx_clock_s = sol.inner.rx_clock_s;
            SidereonStatus::Ok
        },
    )
}

/// Write the optional receiver clock drift in seconds per second and set
/// *out_present. Pseudorange-only solves set *out_present false and drift 0.
///
/// Safety: sol must be a live solution handle; out_present and out_drift_s_s
/// must point to writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_spp_solution_rx_clock_drift_s_s(
    sol: *const SidereonSppSolution,
    out_present: *mut bool,
    out_drift_s_s: *mut f64,
) -> SidereonStatus {
    clear_outputs!([out_present, out_drift_s_s], [sol]);
    ffi_boundary(
        "sidereon_spp_solution_rx_clock_drift_s_s",
        SidereonStatus::Panic,
        || {
            let out_present = c_try!(require_out(
                out_present,
                "sidereon_spp_solution_rx_clock_drift_s_s",
                "out_present"
            ));
            *out_present = false;
            let out_drift_s_s = c_try!(require_out(
                out_drift_s_s,
                "sidereon_spp_solution_rx_clock_drift_s_s",
                "out_drift_s_s"
            ));
            *out_drift_s_s = 0.0;
            let sol = c_try!(require_ref(
                sol,
                "sidereon_spp_solution_rx_clock_drift_s_s",
                "solution"
            ));
            if let Some(drift) = sol.inner.rx_clock_drift_s_s {
                *out_present = true;
                *out_drift_s_s = drift;
            }
            SidereonStatus::Ok
        },
    )
}

/// Copy the SPP 3x3 ECEF position covariance in row-major order.
///
/// Safety: sol must be a live solution handle; out_m2 must point to len writable
/// doubles and len must be at least 9.
#[no_mangle]
pub unsafe extern "C" fn sidereon_spp_solution_position_covariance_ecef_m2(
    sol: *const SidereonSppSolution,
    out_m2: *mut f64,
    len: usize,
) -> SidereonStatus {
    clear_outputs!([out_m2 => len.min(9)], [sol]);
    ffi_boundary(
        "sidereon_spp_solution_position_covariance_ecef_m2",
        SidereonStatus::Panic,
        || {
            let sol = c_try!(require_ref(
                sol,
                "sidereon_spp_solution_position_covariance_ecef_m2",
                "solution"
            ));
            let values = flatten_spp_mat3(sol.inner.position_covariance.ecef_m2);
            c_try!(copy_exact_f64s(
                "sidereon_spp_solution_position_covariance_ecef_m2",
                "out_m2",
                out_m2,
                len,
                &values,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Copy the SPP 3x3 ENU position covariance in row-major order.
///
/// Safety: sol must be a live solution handle; out_m2 must point to len writable
/// doubles and len must be at least 9.
#[no_mangle]
pub unsafe extern "C" fn sidereon_spp_solution_position_covariance_enu_m2(
    sol: *const SidereonSppSolution,
    out_m2: *mut f64,
    len: usize,
) -> SidereonStatus {
    clear_outputs!([out_m2 => len.min(9)], [sol]);
    ffi_boundary(
        "sidereon_spp_solution_position_covariance_enu_m2",
        SidereonStatus::Panic,
        || {
            let sol = c_try!(require_ref(
                sol,
                "sidereon_spp_solution_position_covariance_enu_m2",
                "solution"
            ));
            let values = flatten_spp_mat3(sol.inner.position_covariance.enu_m2);
            c_try!(copy_exact_f64s(
                "sidereon_spp_solution_position_covariance_enu_m2",
                "out_m2",
                out_m2,
                len,
                &values,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Write the number of satellites that contributed to the accepted solution to
/// *out_count.
///
/// Safety: sol must be a live solution handle; out_count must point to a size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_spp_solution_used_sat_count(
    sol: *const SidereonSppSolution,
    out_count: *mut usize,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_spp_solution_used_sat_count",
        SidereonStatus::Panic,
        || {
            let out_count = c_try!(require_out(
                out_count,
                "sidereon_spp_solution_used_sat_count",
                "out_count"
            ));
            *out_count = 0;
            let sol = c_try!(require_ref(
                sol,
                "sidereon_spp_solution_used_sat_count",
                "solution"
            ));
            *out_count = sol.inner.used_sats.len();
            SidereonStatus::Ok
        },
    )
}

/// Copy used satellite tokens in solution order. Uses the variable-length
/// output contract documented at the top of the header.
///
/// Safety: sol must be a live solution handle; out must point to at least len
/// writable entries or be NULL when len is 0; out_written and out_required must
/// point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_spp_solution_used_sat_ids(
    sol: *const SidereonSppSolution,
    out: *mut SidereonSatelliteToken,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [sol]);
    ffi_boundary(
        "sidereon_spp_solution_used_sat_ids",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_spp_solution_used_sat_ids",
                out_written,
                out_required
            ));
            let sol = c_try!(require_ref(
                sol,
                "sidereon_spp_solution_used_sat_ids",
                "solution"
            ));
            let values: Vec<SidereonSatelliteToken> = sol
                .inner
                .used_sats
                .iter()
                .copied()
                .map(satellite_token)
                .collect();
            c_try!(copy_prefix_to_c(
                "sidereon_spp_solution_used_sat_ids",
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

/// Copy rejected satellites and reasons. Uses the variable-length output
/// contract documented at the top of the header.
///
/// Safety: sol must be a live solution handle; out must point to at least len
/// writable entries or be NULL when len is 0; out_written and out_required must
/// point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_spp_solution_rejected_sats(
    sol: *const SidereonSppSolution,
    out: *mut SidereonSppRejectedSat,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [sol]);
    ffi_boundary(
        "sidereon_spp_solution_rejected_sats",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_spp_solution_rejected_sats",
                out_written,
                out_required
            ));
            let sol = c_try!(require_ref(
                sol,
                "sidereon_spp_solution_rejected_sats",
                "solution"
            ));
            let values: Vec<SidereonSppRejectedSat> = sol
                .inner
                .rejected_sats
                .iter()
                .map(|rejected| SidereonSppRejectedSat {
                    sat_id: satellite_token(rejected.satellite_id),
                    reason: rejection_reason_to_c(rejected.reason),
                })
                .collect();
            c_try!(copy_prefix_to_c(
                "sidereon_spp_solution_rejected_sats",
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

/// Copy rejected satellites with optional strict-SSR refusal magnitudes.
/// Existing rejected-satellite records remain ABI-compatible through the V1
/// accessor.
///
/// # Safety
/// `sol` must be a live handle; output/count pointers must satisfy the standard
/// variable-length buffer contract.
#[no_mangle]
pub unsafe extern "C" fn sidereon_spp_solution_rejected_sats_v2(
    sol: *const SidereonSppSolution,
    out: *mut SidereonSppRejectedSatV2,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const FN: &str = "sidereon_spp_solution_rejected_sats_v2";
    clear_outputs!([out_written, out_required; out => len], [sol]);
    ffi_boundary(FN, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(FN, out_written, out_required));
        let sol = c_try!(require_ref(sol, FN, "solution"));
        let values = rejected_sats_v2_to_c(&sol.inner.rejected_sats);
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

/// Copy per-system receiver clocks. Uses the variable-length output contract
/// documented at the top of the header.
///
/// Safety: sol must be a live solution handle; out must point to at least len
/// writable entries or be NULL when len is 0; out_written and out_required must
/// point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_spp_solution_system_clocks(
    sol: *const SidereonSppSolution,
    out: *mut SidereonSppSystemClock,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [sol]);
    ffi_boundary(
        "sidereon_spp_solution_system_clocks",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_spp_solution_system_clocks",
                out_written,
                out_required
            ));
            let sol = c_try!(require_ref(
                sol,
                "sidereon_spp_solution_system_clocks",
                "solution"
            ));
            let values: Vec<SidereonSppSystemClock> = sol
                .inner
                .system_clocks_s
                .iter()
                .map(|(system, rx_clock_s)| SidereonSppSystemClock {
                    system: gnss_system_to_c(*system),
                    rx_clock_s: *rx_clock_s,
                })
                .collect();
            c_try!(copy_prefix_to_c(
                "sidereon_spp_solution_system_clocks",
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

/// Copy the per-constellation time (clock) DOP, one SidereonSppSystemTdop per
/// GNSS in the solve, in ascending system order (matching system_clocks). The
/// first entry's value equals SidereonDop.tdop. Empty only when the geometry is
/// rank-deficient (no DOP). Uses the variable-length output contract documented
/// at the top of the header.
///
/// Safety: sol must be a live solution handle; out must point to at least len
/// writable SidereonSppSystemTdop or be NULL when len is 0; out_written and
/// out_required must point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_spp_solution_system_tdops(
    sol: *const SidereonSppSolution,
    out: *mut SidereonSppSystemTdop,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [sol]);
    ffi_boundary(
        "sidereon_spp_solution_system_tdops",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_spp_solution_system_tdops",
                out_written,
                out_required
            ));
            let sol = c_try!(require_ref(
                sol,
                "sidereon_spp_solution_system_tdops",
                "solution"
            ));
            let values: Vec<SidereonSppSystemTdop> = sol
                .inner
                .system_tdops
                .iter()
                .map(|(system, tdop)| SidereonSppSystemTdop {
                    system: gnss_system_to_c(*system),
                    tdop: *tdop,
                })
                .collect();
            c_try!(copy_prefix_to_c(
                "sidereon_spp_solution_system_tdops",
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

/// Copy the post-fit residuals (meters, in used-satellite order) into out.
/// Variable-length output contract: out_written and out_required must be valid
/// pointers. Pass out as NULL and len as 0 to query the required count without
/// copying. Otherwise out must point to at least len writable doubles. If len is
/// smaller than *out_required, the function returns
/// SIDEREON_STATUS_INVALID_ARGUMENT, copies nothing, and leaves *out_written as 0.
/// On success, *out_written is the number copied.
///
/// Safety: sol must be a live solution handle; out must point to at least len
/// writable doubles or be NULL when len is 0; out_written and out_required must
/// point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_spp_solution_residuals(
    sol: *const SidereonSppSolution,
    out: *mut f64,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [sol]);
    ffi_boundary(
        "sidereon_spp_solution_residuals",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_spp_solution_residuals",
                out_written,
                out_required
            ));
            let sol = c_try!(require_ref(
                sol,
                "sidereon_spp_solution_residuals",
                "solution"
            ));
            c_try!(copy_prefix_to_c(
                "sidereon_spp_solution_residuals",
                "out",
                &sol.inner.residuals_m,
                out,
                len,
                out_written,
                out_required,
            ));
            SidereonStatus::Ok
        },
    )
}

fn solution_pseudorange_variances(solution: &ReceiverSolution) -> &[f64] {
    &solution.pseudorange_variances_m2
}

fn solution_weights(solution: &ReceiverSolution) -> &[f64] {
    &solution.weights
}

unsafe fn copy_solution_f64s(
    fn_name: &str,
    sol: *const SidereonSppSolution,
    select: fn(&ReceiverSolution) -> &[f64],
    out: *mut f64,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    c_try!(init_copy_counts(fn_name, out_written, out_required));
    let sol = c_try!(require_ref(sol, fn_name, "solution"));
    c_try!(copy_prefix_to_c(
        fn_name,
        "out",
        select(&sol.inner),
        out,
        len,
        out_written,
        out_required,
    ));
    SidereonStatus::Ok
}

/// Copy the pseudorange variance (square metres) of each used satellite, in
/// used-satellite order: the RTKLIB rescode variance the solve weighted its
/// residual by, which RAIM standardizes the residual with. Uses the
/// variable-length output contract.
///
/// Safety: sol must be a live solution handle; out must point to at least len
/// writable doubles or be NULL when len is 0; out_written and out_required must
/// point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_spp_solution_pseudorange_variances(
    sol: *const SidereonSppSolution,
    out: *mut f64,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_spp_solution_pseudorange_variances";
    clear_outputs!([out_written, out_required; out => len], [sol]);
    ffi_boundary(FN_NAME, SidereonStatus::Panic, || {
        copy_solution_f64s(
            FN_NAME,
            sol,
            solution_pseudorange_variances,
            out,
            len,
            out_written,
            out_required,
        )
    })
}

/// Copy the weight each used satellite carried in the reported solve, in
/// used-satellite order: the inverse pseudorange variance, times the final
/// Huber factor on the robust path. Uses the variable-length output contract.
///
/// Safety: sol must be a live solution handle; out must point to at least len
/// writable doubles or be NULL when len is 0; out_written and out_required must
/// point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_spp_solution_weights(
    sol: *const SidereonSppSolution,
    out: *mut f64,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_spp_solution_weights";
    clear_outputs!([out_written, out_required; out => len], [sol]);
    ffi_boundary(FN_NAME, SidereonStatus::Panic, || {
        copy_solution_f64s(
            FN_NAME,
            sol,
            solution_weights,
            out,
            len,
            out_written,
            out_required,
        )
    })
}

/// Copy the DOP (geometry-covariance) scalars into *out_dop. Fails with
/// SIDEREON_STATUS_INVALID_ARGUMENT if the converged geometry was rank-deficient
/// (the engine produced no DOP).
///
/// Safety: sol must be a live solution handle; out_dop must point to a
/// SidereonDop.
#[no_mangle]
pub unsafe extern "C" fn sidereon_spp_solution_dop(
    sol: *const SidereonSppSolution,
    out_dop: *mut SidereonDop,
) -> SidereonStatus {
    ffi_boundary("sidereon_spp_solution_dop", SidereonStatus::Panic, || {
        let out_dop = c_try!(require_uninit_out(
            out_dop,
            "sidereon_spp_solution_dop",
            "out_dop"
        ));
        out_dop.write(SidereonDop {
            gdop: 0.0,
            pdop: 0.0,
            hdop: 0.0,
            vdop: 0.0,
            tdop: 0.0,
        });
        let sol = c_try!(require_ref(sol, "sidereon_spp_solution_dop", "solution"));
        let Some(dop) = sol.inner.dop.as_ref() else {
            set_last_error("sidereon_spp_solution_dop: geometry is rank-deficient, no DOP");
            return SidereonStatus::InvalidArgument;
        };
        out_dop.write(SidereonDop {
            gdop: dop.gdop,
            pdop: dop.pdop,
            hdop: dop.hdop,
            vdop: dop.vdop,
            tdop: dop.tdop,
        });
        SidereonStatus::Ok
    })
}

/// Copy the RTKLIB shared-clock DOP, when geometry permits.
#[no_mangle]
pub unsafe extern "C" fn sidereon_spp_solution_rtklib_single_clock_dop(
    sol: *const SidereonSppSolution,
    out_dop: *mut SidereonDop,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_spp_solution_rtklib_single_clock_dop",
        SidereonStatus::Panic,
        || {
            c_try!(reject_output_overlaps_handle(
                "sidereon_spp_solution_rtklib_single_clock_dop",
                out_dop,
                "out_dop",
                sol,
                "solution"
            ));
            let out_dop = c_try!(require_uninit_out(
                out_dop,
                "sidereon_spp_solution_rtklib_single_clock_dop",
                "out_dop"
            ));
            out_dop.write(SidereonDop {
                gdop: 0.0,
                pdop: 0.0,
                hdop: 0.0,
                vdop: 0.0,
                tdop: 0.0,
            });
            let sol = c_try!(require_ref(
                sol,
                "sidereon_spp_solution_rtklib_single_clock_dop",
                "solution"
            ));
            let Some(dop) = sol.inner.rtklib_single_clock_dop.as_ref() else {
                set_last_error("sidereon_spp_solution_rtklib_single_clock_dop: geometry is rank-deficient, no DOP");
                return SidereonStatus::InvalidArgument;
            };
            out_dop.write(SidereonDop {
                gdop: dop.gdop,
                pdop: dop.pdop,
                hdop: dop.hdop,
                vdop: dop.vdop,
                tdop: dop.tdop,
            });
            SidereonStatus::Ok
        },
    )
}

/// Copy solver metadata into *out_metadata.
///
/// Safety: sol must be a live solution handle; out_metadata must point to a
/// SidereonSppMetadata.
#[no_mangle]
pub unsafe extern "C" fn sidereon_spp_solution_metadata(
    sol: *const SidereonSppSolution,
    out_metadata: *mut SidereonSppMetadata,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_spp_solution_metadata",
        SidereonStatus::Panic,
        || {
            let out_metadata = c_try!(require_out(
                out_metadata,
                "sidereon_spp_solution_metadata",
                "out_metadata"
            ));
            *out_metadata = empty_metadata();
            let sol = c_try!(require_ref(
                sol,
                "sidereon_spp_solution_metadata",
                "solution"
            ));
            let metadata = &sol.inner.metadata;
            *out_metadata = SidereonSppMetadata {
                iterations: metadata.iterations,
                converged: metadata.converged,
                status: solve_status_to_c(metadata.status),
                ionosphere_applied: metadata.ionosphere_applied,
                troposphere_applied: metadata.troposphere_applied,
                outer_iterations: metadata.outer_iterations,
                has_final_robust_scale_m: metadata.final_robust_scale_m.is_some(),
                final_robust_scale_m: metadata.final_robust_scale_m.unwrap_or(0.0),
                used_count: metadata.used_count,
                system_count: metadata.systems.len(),
                redundancy: metadata.redundancy as i64,
                raim_checkable: metadata.raim_checkable,
                geometry_quality: geometry_quality_to_c(&sol.inner.geometry_quality),
                ut1_degraded: SidereonUt1Degradation::from_core(metadata.ut1_degraded),
            };
            SidereonStatus::Ok
        },
    )
}

/// Release a solution handle. Null is a no-op. A non-null handle must come from
/// sidereon_solve_spp or sidereon_solve_spp_v2 and must be freed exactly once
/// with this function.
///
/// Safety: sol must be NULL or a live handle from sidereon_solve_spp or
/// sidereon_solve_spp_v2. Passing a handle after it has already been freed is
/// invalid.
#[no_mangle]
pub unsafe extern "C" fn sidereon_spp_solution_free(sol: *mut SidereonSppSolution) {
    ffi_boundary("sidereon_spp_solution_free", (), || {
        free_boxed(sol);
    });
}

/// Solve SPP position from an SP3 source and attach a Doppler velocity solution
/// when the Doppler rows are usable.
///
/// `inputs->policy` applies to the position. One it refuses gives
/// `SIDEREON_STATUS_SOLVE` and no solution.
///
/// Safety: sp3 must be a live handle; inputs must point to a valid SPP V2 input;
/// doppler_observations points to doppler_count rows or is NULL when count is 0;
/// out_solution must point to storage for a SidereonSppDopplerSolution*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_spp_with_doppler_velocity(
    sp3: *const SidereonSp3,
    inputs: *const SidereonSppInputsV2,
    doppler_observations: *const SidereonSppDopplerObservation,
    doppler_count: usize,
    out_solution: *mut *mut SidereonSppDopplerSolution,
) -> SidereonStatus {
    clear_outputs!([out_solution], [sp3, inputs, doppler_observations => doppler_count]);
    crate::engine_error::engine_error_operation_boundary(
        "sidereon_solve_spp_with_doppler_velocity",
        SidereonStatus::Panic,
        || {
            let sp3 = c_try!(require_ref(
                sp3,
                "sidereon_solve_spp_with_doppler_velocity",
                "sp3"
            ));
            solve_spp_with_doppler_common(
                "sidereon_solve_spp_with_doppler_velocity",
                &sp3.inner,
                inputs,
                doppler_observations,
                doppler_count,
                out_solution,
                DopplerVelocityOptions::default(),
            )
        },
    )
}

/// Solve SPP position from broadcast ephemeris and attach a Doppler velocity
/// solution when the Doppler rows are usable.
///
/// `inputs->policy` applies to the position. One it refuses gives
/// `SIDEREON_STATUS_SOLVE` and no solution.
///
/// Safety: broadcast must be a live handle; inputs must point to a valid SPP V2
/// input; doppler_observations points to doppler_count rows or is NULL when
/// count is 0; out_solution must point to storage for a SidereonSppDopplerSolution*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_broadcast_with_doppler_velocity(
    broadcast: *const SidereonBroadcastEphemeris,
    inputs: *const SidereonSppInputsV2,
    doppler_observations: *const SidereonSppDopplerObservation,
    doppler_count: usize,
    out_solution: *mut *mut SidereonSppDopplerSolution,
) -> SidereonStatus {
    clear_outputs!([out_solution], [broadcast, inputs, doppler_observations => doppler_count]);
    crate::engine_error::engine_error_operation_boundary(
        "sidereon_solve_broadcast_with_doppler_velocity",
        SidereonStatus::Panic,
        || {
            let broadcast = c_try!(require_ref(
                broadcast,
                "sidereon_solve_broadcast_with_doppler_velocity",
                "broadcast"
            ));
            solve_spp_with_doppler_common(
                "sidereon_solve_broadcast_with_doppler_velocity",
                broadcast.inner.as_ref(),
                inputs,
                doppler_observations,
                doppler_count,
                out_solution,
                DopplerVelocityOptions::default(),
            )
        },
    )
}

/// Copy the receiver solution from a combined SPP Doppler result into a newly
/// owned SPP solution handle.
///
/// Safety: solution must be a live combined handle; out_receiver must point to
/// storage for a SidereonSppSolution*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_spp_doppler_solution_receiver(
    solution: *const SidereonSppDopplerSolution,
    out_receiver: *mut *mut SidereonSppSolution,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_spp_doppler_solution_receiver",
        SidereonStatus::Panic,
        || {
            let out_receiver = c_try!(require_out(
                out_receiver,
                "sidereon_spp_doppler_solution_receiver",
                "out_receiver"
            ));
            *out_receiver = ptr::null_mut();
            let solution = c_try!(require_ref(
                solution,
                "sidereon_spp_doppler_solution_receiver",
                "solution"
            ));
            write_boxed_handle(
                out_receiver,
                SidereonSppSolution {
                    inner: solution.receiver.clone(),
                },
            );
            SidereonStatus::Ok
        },
    )
}

/// Write whether a combined result carries a Doppler velocity solution.
///
/// Safety: solution must be a live combined handle; out_has_velocity must point
/// to a bool.
#[no_mangle]
pub unsafe extern "C" fn sidereon_spp_doppler_solution_has_velocity(
    solution: *const SidereonSppDopplerSolution,
    out_has_velocity: *mut bool,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_spp_doppler_solution_has_velocity",
        SidereonStatus::Panic,
        || {
            let out_has_velocity = c_try!(require_out(
                out_has_velocity,
                "sidereon_spp_doppler_solution_has_velocity",
                "out_has_velocity"
            ));
            *out_has_velocity = false;
            let solution = c_try!(require_ref(
                solution,
                "sidereon_spp_doppler_solution_has_velocity",
                "solution"
            ));
            *out_has_velocity = solution.velocity.is_some();
            SidereonStatus::Ok
        },
    )
}

/// Copy the Doppler velocity solution into a newly owned velocity handle.
/// Returns SIDEREON_STATUS_SOLVE when no velocity solution is present.
///
/// Safety: solution must be a live combined handle; out_velocity must point to
/// storage for a SidereonVelocitySolution*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_spp_doppler_solution_velocity(
    solution: *const SidereonSppDopplerSolution,
    out_velocity: *mut *mut SidereonVelocitySolution,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_spp_doppler_solution_velocity",
        SidereonStatus::Panic,
        || {
            let out_velocity = c_try!(require_out(
                out_velocity,
                "sidereon_spp_doppler_solution_velocity",
                "out_velocity"
            ));
            *out_velocity = ptr::null_mut();
            let solution = c_try!(require_ref(
                solution,
                "sidereon_spp_doppler_solution_velocity",
                "solution"
            ));
            let Some(velocity) = &solution.velocity else {
                set_last_error("sidereon_spp_doppler_solution_velocity: no velocity solution");
                return SidereonStatus::Solve;
            };
            write_boxed_handle(
                out_velocity,
                SidereonVelocitySolution {
                    inner: velocity.clone(),
                },
            );
            SidereonStatus::Ok
        },
    )
}

/// Write the retained Doppler velocity error kind. The kind is None when the
/// combined result has a velocity solution or no Doppler rows were supplied.
///
/// Safety: solution must be a live combined handle; out_error must point to
/// writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_spp_doppler_solution_velocity_error_kind(
    solution: *const SidereonSppDopplerSolution,
    out_error: *mut SidereonSppDopplerVelocityErrorKind,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_spp_doppler_solution_velocity_error_kind",
        SidereonStatus::Panic,
        || {
            let out_error = c_try!(require_out(
                out_error,
                "sidereon_spp_doppler_solution_velocity_error_kind",
                "out_error"
            ));
            *out_error = SidereonSppDopplerVelocityErrorKind::None;
            let solution = c_try!(require_ref(
                solution,
                "sidereon_spp_doppler_solution_velocity_error_kind",
                "solution"
            ));
            *out_error = solution
                .velocity_error
                .as_ref()
                .map(spp_doppler_velocity_error_to_c)
                .unwrap_or(SidereonSppDopplerVelocityErrorKind::None);
            SidereonStatus::Ok
        },
    )
}

/// Read the owned structured velocity-error summary retained by a combined
/// SPP Doppler result. Successful or absent velocity results report None/0.
#[no_mangle]
pub unsafe extern "C" fn sidereon_spp_doppler_solution_velocity_error_info(
    solution: *const SidereonSppDopplerSolution,
    out_info: *mut SidereonEngineErrorInfo,
) -> SidereonStatus {
    const FN: &str = "sidereon_spp_doppler_solution_velocity_error_info";
    ffi_boundary(FN, SidereonStatus::Panic, || {
        let out_info = c_try!(require_out(out_info, FN, "out_info"));
        *out_info = SidereonEngineErrorInfo {
            family: SidereonEngineErrorFamily::None,
            payload_len: 0,
        };
        let solution = c_try!(require_ref(solution, FN, "solution"));
        if let Some(error) = solution.velocity_error_detail.as_ref() {
            *out_info = SidereonEngineErrorInfo {
                family: error.family,
                payload_len: error.payload.len(),
            };
        }
        SidereonStatus::Ok
    })
}

/// Copy the complete owned velocity-error JSON payload retained by a combined
/// SPP Doppler result.
#[no_mangle]
pub unsafe extern "C" fn sidereon_spp_doppler_solution_velocity_error_payload(
    solution: *const SidereonSppDopplerSolution,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const FN: &str = "sidereon_spp_doppler_solution_velocity_error_payload";
    clear_outputs!([out_written, out_required; out => len], [solution]);
    ffi_boundary(FN, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(FN, out_written, out_required));
        let solution = c_try!(require_ref(solution, FN, "solution"));
        let payload = solution
            .velocity_error_detail
            .as_ref()
            .map_or(&[][..], |error| error.payload.as_bytes());
        c_try!(copy_prefix_to_c(
            FN,
            "out",
            payload,
            out,
            len,
            out_written,
            out_required,
        ));
        SidereonStatus::Ok
    })
}

/// Release a combined SPP Doppler solution handle. Passing NULL is a no-op.
///
/// Safety: solution must be NULL or a live handle from a combined SPP Doppler
/// solve that has not already been freed.
#[no_mangle]
pub unsafe extern "C" fn sidereon_spp_doppler_solution_free(
    solution: *mut SidereonSppDopplerSolution,
) {
    ffi_boundary("sidereon_spp_doppler_solution_free", (), || {
        free_boxed(solution);
    });
}

/// Receiver-solution plausibility-gate options, mirroring
/// sidereon_core::quality::SolutionValidationOptions.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSolutionValidationOptions {
    /// Enable the GDOP ceiling.
    pub has_max_gdop: bool,
    /// GDOP ceiling when enabled.
    pub max_gdop: f64,
    /// Whether max_pdop is enforced.
    pub has_max_pdop: bool,
    /// PDOP ceiling when has_max_pdop is true.
    pub max_pdop: f64,
    /// Minimum plausible geocentric radius, meters.
    pub min_plausible_radius_m: f64,
    /// Maximum plausible geocentric radius, meters.
    pub max_plausible_radius_m: f64,
    /// Maximum plausible RMS for a converged solution, meters.
    pub max_converged_residual_rms_m: f64,
}

/// Fill *out_options with the engine default receiver-solution validation gates.
///
/// Safety: out_options must point to writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solution_validation_options_init(
    out_options: *mut SidereonSolutionValidationOptions,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_solution_validation_options_init",
        SidereonStatus::Panic,
        || {
            let out_options = c_try!(require_out(
                out_options,
                "sidereon_solution_validation_options_init",
                "out_options"
            ));
            let d = SolutionValidationOptions::default();
            *out_options = SidereonSolutionValidationOptions {
                has_max_gdop: d.max_gdop.is_some(),
                max_gdop: d.max_gdop.unwrap_or(0.0),
                has_max_pdop: d.max_pdop.is_some(),
                max_pdop: d.max_pdop.unwrap_or(0.0),
                min_plausible_radius_m: d.min_plausible_radius_m,
                max_plausible_radius_m: d.max_plausible_radius_m,
                max_converged_residual_rms_m: d.max_converged_residual_rms_m,
            };
            SidereonStatus::Ok
        },
    )
}

pub(crate) fn solution_validation_options_from_c(
    options: &SidereonSolutionValidationOptions,
) -> SolutionValidationOptions {
    SolutionValidationOptions::default()
        .with_max_gdop(options.has_max_gdop.then_some(options.max_gdop))
        .with_max_pdop(options.has_max_pdop.then_some(options.max_pdop))
        .with_min_plausible_radius_m(options.min_plausible_radius_m)
        .with_max_plausible_radius_m(options.max_plausible_radius_m)
        .with_max_converged_residual_rms_m(options.max_converged_residual_rms_m)
}

pub(crate) fn solution_validation_status(
    fn_name: &str,
    result: Result<(), sidereon_core::quality::SolutionValidationError>,
) -> SidereonStatus {
    let Err(err) = result else {
        return SidereonStatus::Ok;
    };
    set_last_error(format!("{fn_name}: {err}"));
    crate::engine_error::record_engine_error(
        crate::engine_error::SidereonEngineErrorFamily::SolutionValidation,
        fn_name,
        crate::engine_error::solution_validation_error_value(&err),
    );
    SidereonStatus::InvalidArgument
}

/// Apply the receiver-solution plausibility gates to an SPP solution handle.
/// Returns SIDEREON_STATUS_OK when the solution passes; otherwise returns
/// SIDEREON_STATUS_INVALID_ARGUMENT and records the failing gate. Delegates to
/// sidereon_core::quality::validate_receiver_solution.
///
/// Safety: solution is a live SPP-solution handle; options points to a
/// SidereonSolutionValidationOptions.
#[no_mangle]
pub unsafe extern "C" fn sidereon_validate_receiver_solution(
    solution: *const SidereonSppSolution,
    options: *const SidereonSolutionValidationOptions,
) -> SidereonStatus {
    crate::engine_error::engine_error_operation_boundary(
        "sidereon_validate_receiver_solution",
        SidereonStatus::Panic,
        || {
            let solution = c_try!(require_ref(
                solution,
                "sidereon_validate_receiver_solution",
                "solution"
            ));
            let options = c_try!(require_ref(
                options,
                "sidereon_validate_receiver_solution",
                "options"
            ));
            let opts = solution_validation_options_from_c(options);
            solution_validation_status(
                "sidereon_validate_receiver_solution",
                validate_receiver_solution(&solution.inner, opts),
            )
        },
    )
}

// ============================================================================

// --- Batch SPP (sidereon_core::positioning::solve_spp_batch_serial / _parallel) ------

/// Structured per-row failure recorded for an epoch solve in an SPP batch.
#[derive(Clone, Debug)]
pub(crate) struct SppBatchRowError {
    pub(crate) message: String,
    pub(crate) family: SidereonEngineErrorFamily,
    pub(crate) payload: String,
}

pub(crate) fn spp_batch_row_error_from_facade(
    row_fn: &str,
    err: sidereon::Error,
) -> SppBatchRowError {
    let message = err.to_string();
    let (family, error_node) = match &err {
        sidereon::Error::Spp(sidereon_core::positioning::SolvePolicyError::Solve(spp_err)) => (
            SidereonEngineErrorFamily::Spp,
            crate::engine_error::spp_error_value(spp_err),
        ),
        sidereon::Error::Spp(policy_err) => (
            SidereonEngineErrorFamily::SppPolicy,
            crate::engine_error::solve_policy_error_value(policy_err),
        ),
        _ => (
            SidereonEngineErrorFamily::Facade,
            crate::engine_error::facade_error_value(&err),
        ),
    };
    let payload = json!({
        "schema_version": 1,
        "family": family.name(),
        "operation": row_fn,
        "error": error_node,
    })
    .to_string();
    SppBatchRowError {
        message,
        family,
        payload,
    }
}

/// A batch of independent SPP epoch solves over one shared ephemeris. Opaque to
/// C. Create with sidereon_solve_spp_batch_serial or
/// sidereon_solve_spp_batch_parallel; read per-epoch results with the
/// sidereon_spp_batch_* accessors; release with sidereon_spp_batch_free. Element
/// i is the solve of input i; a per-epoch solve failure is recorded for that
/// element and does not fail the batch.
pub struct SidereonSppBatch {
    pub(crate) inner: Vec<Result<ReceiverSolution, SppBatchRowError>>,
}

/// Options for assembling RINEX OBS epochs into SPP inputs. Initialize with
/// sidereon_rinex_spp_options_init, then override fields as needed. A NULL
/// options pointer on the RINEX-SPP entry points uses these defaults.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRinexSppOptions {
    /// Correct the ionosphere, with the coefficients of the navigation product or, over
    /// an SBAS-corrected source with a usable grid, with that grid.
    pub ionosphere: bool,
    /// Apply the troposphere correction.
    pub troposphere: bool,
    /// Whether initial_guess overrides the RINEX header APPROX POSITION XYZ.
    pub initial_guess_enabled: bool,
    /// Optional initial state guess [x_m, y_m, z_m, clock_state].
    pub initial_guess: [f64; 4],
    /// Surface pressure at the receiver, hPa. Pressure, temperature and humidity all
    /// 0, as the init functions write them, mean that no weather is stated: the solve
    /// takes the standard atmosphere at the receiver's height with a relative humidity
    /// of 0.5. Other values apply as they are, 1013.25, 288.15 and 0.5 included.
    /// Stated weather is refused with the RTKLIB troposphere model, which does not
    /// read it.
    pub pressure_hpa: f64,
    /// Surface temperature, K.
    pub temperature_k: f64,
    /// Relative humidity, 0..1.
    pub relative_humidity: f64,
    /// Whether robust Huber/IRLS reweighting is applied to each assembled solve.
    pub robust_enabled: bool,
    /// Robust reweighting controls, used only when robust_enabled is true.
    pub robust: SidereonSppRobustConfig,
}

/// One assembled RINEX OBS epoch summary for SPP.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRinexSppEpoch {
    /// Index in the source RINEX observation file.
    pub epoch_index: usize,
    /// Civil epoch exactly as it appears in the RINEX observation file.
    pub epoch: SidereonCalendarEpoch,
    /// Number of selected pseudorange observations in the assembled SPP input.
    pub observation_count: usize,
}

/// A set of SPP inputs assembled from RINEX OBS epochs. Opaque to C. Create with
/// sidereon_spp_inputs_from_rinex_obs and release with
/// sidereon_rinex_spp_inputs_free.
pub struct SidereonRinexSppInputs {
    pub(crate) inner: Vec<RinexSppEpochInputs>,
    c_rows: Vec<SidereonSppInputsV2>,
    _observations: Vec<Vec<SidereonObservation>>,
    _sat_ids: Vec<Vec<CString>>,
    _glonass_channels: Vec<Vec<SidereonGlonassChannel>>,
    /// The SBAS grids of the epochs, for the pointers in the inputs handed out.
    sbas_grids: Vec<Option<Box<crate::sbas::SidereonSbasIonoGrid>>>,
}

/// Serial per-epoch SPP solve results assembled from RINEX OBS epochs. Opaque to
/// C. Create with sidereon_solve_spp_from_rinex_obs and release with
/// sidereon_rinex_spp_solutions_free.
pub struct SidereonRinexSppSolutions {
    pub(crate) inner: Vec<RinexSppEpochSolution>,
}

/// Initialize RINEX-SPP options to the engine defaults: RINEX-version-specific
/// signal selection, ionosphere and troposphere on, RINEX header initial guess,
/// standard atmosphere, and robust reweighting off.
///
/// Safety: out_options must point to writable SidereonRinexSppOptions storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rinex_spp_options_init(
    out_options: *mut SidereonRinexSppOptions,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_rinex_spp_options_init",
        SidereonStatus::Panic,
        || {
            let out_options = c_try!(require_out(
                out_options,
                "sidereon_rinex_spp_options_init",
                "out_options"
            ));
            *out_options = default_rinex_spp_options();
            SidereonStatus::Ok
        },
    )
}

/// Assemble every usable RINEX OBS epoch into SPP inputs using a broadcast NAV
/// source for atmosphere metadata and GLONASS channel context. On success writes
/// a newly owned handle to *out_inputs. Release it with
/// sidereon_rinex_spp_inputs_free. Delegates to
/// sidereon::spp_inputs_from_rinex_obs.
///
/// Safety: obs and broadcast must be live handles; options may be NULL for
/// defaults; out_inputs must point to storage for a SidereonRinexSppInputs*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_spp_inputs_from_rinex_obs(
    obs: *const SidereonRinexObs,
    broadcast: *const SidereonBroadcastEphemeris,
    options: *const SidereonRinexSppOptions,
    out_inputs: *mut *mut SidereonRinexSppInputs,
) -> SidereonStatus {
    crate::engine_error::engine_error_operation_boundary(
        "sidereon_spp_inputs_from_rinex_obs",
        SidereonStatus::Panic,
        || {
            let out_inputs = c_try!(require_out(
                out_inputs,
                "sidereon_spp_inputs_from_rinex_obs",
                "out_inputs"
            ));
            *out_inputs = ptr::null_mut();
            let obs = c_try!(require_ref(
                obs,
                "sidereon_spp_inputs_from_rinex_obs",
                "obs"
            ));
            let broadcast = c_try!(require_ref(
                broadcast,
                "sidereon_spp_inputs_from_rinex_obs",
                "broadcast"
            ));
            let options = c_try!(rinex_spp_options_from_c(
                "sidereon_spp_inputs_from_rinex_obs",
                obs,
                options
            ));
            let inner = match sidereon::spp_inputs_from_rinex_obs(
                &obs.inner,
                broadcast.inner.as_ref(),
                &options,
            ) {
                Ok(inner) => inner,
                Err(err) => {
                    return map_rinex_spp_error("sidereon_spp_inputs_from_rinex_obs", err);
                }
            };
            write_boxed_handle(out_inputs, SidereonRinexSppInputs::from_core(inner));
            SidereonStatus::Ok
        },
    )
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_spp_inputs_from_rinex_obs_with_models(
    obs: *const SidereonRinexObs,
    broadcast: *const SidereonBroadcastEphemeris,
    options: *const SidereonRinexSppOptions,
    models: *const SidereonSppModelOptions,
    out_inputs: *mut *mut SidereonRinexSppInputs,
) -> SidereonStatus {
    const FN: &str = "sidereon_spp_inputs_from_rinex_obs_with_models";
    crate::engine_error::engine_error_operation_boundary(FN, SidereonStatus::Panic, || {
        let out_inputs = c_try!(require_out(out_inputs, FN, "out_inputs"));
        *out_inputs = ptr::null_mut();
        let obs = c_try!(require_ref(obs, FN, "obs"));
        let broadcast = c_try!(require_ref(broadcast, FN, "broadcast"));
        let mut options = c_try!(rinex_spp_options_from_c(FN, obs, options));
        if !models.is_null() {
            let (qzss_clock, troposphere_model) =
                c_try!(crate::spp::spp_model_options_from_c(FN, &*models));
            options.qzss_clock = qzss_clock;
            options.troposphere_model = troposphere_model;
        }
        let inner = match sidereon::spp_inputs_from_rinex_obs(
            &obs.inner,
            broadcast.inner.as_ref(),
            &options,
        ) {
            Ok(inner) => inner,
            Err(err) => return map_rinex_spp_error(FN, err),
        };
        write_boxed_handle(out_inputs, SidereonRinexSppInputs::from_core(inner));
        SidereonStatus::Ok
    })
}

/// Solve every usable RINEX OBS epoch serially against a broadcast NAV source.
/// Per-epoch solve failures are retained in the returned handle and do not fail
/// the overall call. Release the returned handle with
/// sidereon_rinex_spp_solutions_free. Delegates to
/// sidereon::solve_spp_from_rinex_obs.
///
/// Safety: broadcast and obs must be live handles; options and policy may be
/// NULL for defaults; out_solutions must point to storage for a
/// SidereonRinexSppSolutions*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_spp_from_rinex_obs(
    broadcast: *const SidereonBroadcastEphemeris,
    obs: *const SidereonRinexObs,
    options: *const SidereonRinexSppOptions,
    with_geodetic: bool,
    policy: *const SidereonSppSolvePolicy,
    out_solutions: *mut *mut SidereonRinexSppSolutions,
) -> SidereonStatus {
    crate::engine_error::engine_error_operation_boundary(
        "sidereon_solve_spp_from_rinex_obs",
        SidereonStatus::Panic,
        || {
            let out_solutions = c_try!(require_out(
                out_solutions,
                "sidereon_solve_spp_from_rinex_obs",
                "out_solutions"
            ));
            *out_solutions = ptr::null_mut();
            let broadcast = c_try!(require_ref(
                broadcast,
                "sidereon_solve_spp_from_rinex_obs",
                "broadcast"
            ));
            let obs = c_try!(require_ref(obs, "sidereon_solve_spp_from_rinex_obs", "obs"));
            let options = c_try!(rinex_spp_options_from_c(
                "sidereon_solve_spp_from_rinex_obs",
                obs,
                options,
            ));
            let policy = if policy.is_null() {
                SolvePolicy::default()
            } else {
                c_try!(crate::solve::solve_policy_from_c(
                    "sidereon_solve_spp_from_rinex_obs",
                    &*policy
                ))
            };
            let inner = match sidereon::solve_spp_from_rinex_obs(
                broadcast.inner.as_ref(),
                &obs.inner,
                &options,
                with_geodetic,
                policy,
            ) {
                Ok(inner) => inner,
                Err(err) => {
                    return map_rinex_spp_error("sidereon_solve_spp_from_rinex_obs", err);
                }
            };
            write_boxed_handle(out_solutions, SidereonRinexSppSolutions { inner });
            SidereonStatus::Ok
        },
    )
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_spp_from_rinex_obs_with_models(
    broadcast: *const SidereonBroadcastEphemeris,
    obs: *const SidereonRinexObs,
    options: *const SidereonRinexSppOptions,
    models: *const SidereonSppModelOptions,
    with_geodetic: bool,
    policy: *const SidereonSppSolvePolicy,
    out_solutions: *mut *mut SidereonRinexSppSolutions,
) -> SidereonStatus {
    const FN: &str = "sidereon_solve_spp_from_rinex_obs_with_models";
    crate::engine_error::engine_error_operation_boundary(FN, SidereonStatus::Panic, || {
        let out_solutions = c_try!(require_out(out_solutions, FN, "out_solutions"));
        *out_solutions = ptr::null_mut();
        let broadcast = c_try!(require_ref(broadcast, FN, "broadcast"));
        let obs = c_try!(require_ref(obs, FN, "obs"));
        let mut options = c_try!(rinex_spp_options_from_c(FN, obs, options));
        if !models.is_null() {
            let (qzss_clock, troposphere_model) =
                c_try!(crate::spp::spp_model_options_from_c(FN, &*models));
            options.qzss_clock = qzss_clock;
            options.troposphere_model = troposphere_model;
        }
        let policy = if policy.is_null() {
            SolvePolicy::default()
        } else {
            c_try!(crate::solve::solve_policy_from_c(FN, &*policy))
        };
        let inner = match sidereon::solve_spp_from_rinex_obs(
            broadcast.inner.as_ref(),
            &obs.inner,
            &options,
            with_geodetic,
            policy,
        ) {
            Ok(inner) => inner,
            Err(err) => return map_rinex_spp_error(FN, err),
        };
        write_boxed_handle(out_solutions, SidereonRinexSppSolutions { inner });
        SidereonStatus::Ok
    })
}

/// Assemble every usable RINEX OBS epoch into SPP inputs against any
/// `SidereonEphemerisSourceRef` (`Sp3`, `Broadcast`, or any source wrapped as
/// `RinexSppSource` with or without a broadcast navigation context).
/// Delegates to `sidereon::spp_inputs_from_rinex_obs`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_spp_inputs_from_rinex_obs_with_source(
    obs: *const SidereonRinexObs,
    source: *const crate::ephemeris_source::SidereonEphemerisSourceRef,
    options: *const SidereonRinexSppOptions,
    out_inputs: *mut *mut SidereonRinexSppInputs,
) -> SidereonStatus {
    sidereon_spp_inputs_from_rinex_obs_with_source_and_models(
        obs,
        source,
        options,
        ptr::null(),
        out_inputs,
    )
}

/// Assemble every usable RINEX OBS epoch into SPP inputs against any
/// `SidereonEphemerisSourceRef` with optional `SidereonSppModelOptions`.
/// Delegates to `sidereon::spp_inputs_from_rinex_obs`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_spp_inputs_from_rinex_obs_with_source_and_models(
    obs: *const SidereonRinexObs,
    source: *const crate::ephemeris_source::SidereonEphemerisSourceRef,
    options: *const SidereonRinexSppOptions,
    models: *const SidereonSppModelOptions,
    out_inputs: *mut *mut SidereonRinexSppInputs,
) -> SidereonStatus {
    const FN: &str = "sidereon_spp_inputs_from_rinex_obs_with_source_and_models";
    struct Visitor<'a> {
        obs: &'a RinexObs,
        options: &'a sidereon::RinexSppOptions,
    }
    impl
        crate::ephemeris_source::RinexSppSourceVisitor<
            Result<Vec<RinexSppEpochInputs>, sidereon::RinexSppError>,
        > for Visitor<'_>
    {
        fn visit<S: EphemerisSource + sidereon_core::positioning::RinexSppAssemblySource>(
            self,
            source: &S,
        ) -> Result<Vec<RinexSppEpochInputs>, sidereon::RinexSppError> {
            sidereon::spp_inputs_from_rinex_obs(self.obs, source, self.options)
        }
    }
    crate::engine_error::engine_error_operation_boundary(FN, SidereonStatus::Panic, || {
        let out_inputs = c_try!(require_out(out_inputs, FN, "out_inputs"));
        *out_inputs = ptr::null_mut();
        let obs = c_try!(require_ref(obs, FN, "obs"));
        let mut core_options = c_try!(rinex_spp_options_from_c(FN, obs, options));
        if !models.is_null() {
            let (qzss_clock, troposphere_model) =
                c_try!(crate::spp::spp_model_options_from_c(FN, &*models));
            core_options.qzss_clock = qzss_clock;
            core_options.troposphere_model = troposphere_model;
        }
        let result = c_try!(crate::ephemeris_source::with_rinex_spp_assembly_source(
            FN,
            source,
            Visitor {
                obs: &obs.inner,
                options: &core_options,
            },
        ));
        match result {
            Ok(inner) => {
                write_boxed_handle(out_inputs, SidereonRinexSppInputs::from_core(inner));
                SidereonStatus::Ok
            }
            Err(err) => map_rinex_spp_error(FN, err),
        }
    })
}

/// Solve every usable RINEX OBS epoch serially against any
/// `SidereonEphemerisSourceRef` (`Sp3`, `Broadcast`, or any source wrapped as
/// `RinexSppSource` with or without a broadcast navigation context).
/// Delegates to `sidereon::solve_spp_from_rinex_obs`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_spp_from_rinex_obs_with_source(
    source: *const crate::ephemeris_source::SidereonEphemerisSourceRef,
    obs: *const SidereonRinexObs,
    options: *const SidereonRinexSppOptions,
    with_geodetic: bool,
    policy: *const SidereonSppSolvePolicy,
    out_solutions: *mut *mut SidereonRinexSppSolutions,
) -> SidereonStatus {
    sidereon_solve_spp_from_rinex_obs_with_source_and_models(
        source,
        obs,
        options,
        ptr::null(),
        with_geodetic,
        policy,
        out_solutions,
    )
}

/// Solve every usable RINEX OBS epoch serially against any
/// `SidereonEphemerisSourceRef` with optional `SidereonSppModelOptions`.
/// Delegates to `sidereon::solve_spp_from_rinex_obs`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_spp_from_rinex_obs_with_source_and_models(
    source: *const crate::ephemeris_source::SidereonEphemerisSourceRef,
    obs: *const SidereonRinexObs,
    options: *const SidereonRinexSppOptions,
    models: *const SidereonSppModelOptions,
    with_geodetic: bool,
    policy: *const SidereonSppSolvePolicy,
    out_solutions: *mut *mut SidereonRinexSppSolutions,
) -> SidereonStatus {
    const FN: &str = "sidereon_solve_spp_from_rinex_obs_with_source_and_models";
    struct Visitor<'a> {
        obs: &'a RinexObs,
        options: &'a sidereon::RinexSppOptions,
        with_geodetic: bool,
        policy: SolvePolicy,
    }
    impl
        crate::ephemeris_source::RinexSppSourceVisitor<
            Result<Vec<RinexSppEpochSolution>, sidereon::RinexSppError>,
        > for Visitor<'_>
    {
        fn visit<S: EphemerisSource + sidereon_core::positioning::RinexSppAssemblySource>(
            self,
            source: &S,
        ) -> Result<Vec<RinexSppEpochSolution>, sidereon::RinexSppError> {
            sidereon::solve_spp_from_rinex_obs(
                source,
                self.obs,
                self.options,
                self.with_geodetic,
                self.policy,
            )
        }
    }
    crate::engine_error::engine_error_operation_boundary(FN, SidereonStatus::Panic, || {
        let out_solutions = c_try!(require_out(out_solutions, FN, "out_solutions"));
        *out_solutions = ptr::null_mut();
        let obs = c_try!(require_ref(obs, FN, "obs"));
        let mut core_options = c_try!(rinex_spp_options_from_c(FN, obs, options));
        if !models.is_null() {
            let (qzss_clock, troposphere_model) =
                c_try!(crate::spp::spp_model_options_from_c(FN, &*models));
            core_options.qzss_clock = qzss_clock;
            core_options.troposphere_model = troposphere_model;
        }
        let policy = if policy.is_null() {
            SolvePolicy::default()
        } else {
            c_try!(crate::solve::solve_policy_from_c(FN, &*policy))
        };
        let result = c_try!(crate::ephemeris_source::with_rinex_spp_assembly_source(
            FN,
            source,
            Visitor {
                obs: &obs.inner,
                options: &core_options,
                with_geodetic,
                policy,
            },
        ));
        match result {
            Ok(inner) => {
                write_boxed_handle(out_solutions, SidereonRinexSppSolutions { inner });
                SidereonStatus::Ok
            }
            Err(err) => map_rinex_spp_error(FN, err),
        }
    })
}

/// Assemble every usable RINEX OBS epoch into SPP inputs against any
/// `SidereonEphemerisSourceRef` (`Sp3`, `Broadcast`, or any source wrapped as
/// `RinexSppSource` with or without a broadcast navigation context) using
/// `SidereonRinexSppOptionsV2` (including `GalileoIonosphereModel::NequickG`).
/// Release the result with `sidereon_rinex_spp_inputs_free`.
///
/// Safety: handles must be live, `source` and `options` readable (`options`
/// may be NULL for defaults), and `out_inputs` writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_spp_inputs_from_rinex_obs_with_source_v2(
    obs: *const SidereonRinexObs,
    source: *const crate::ephemeris_source::SidereonEphemerisSourceRef,
    options: *const SidereonRinexSppOptionsV2,
    out_inputs: *mut *mut SidereonRinexSppInputs,
) -> SidereonStatus {
    const OP: &str = "sidereon_spp_inputs_from_rinex_obs_with_source_v2";
    struct Visitor<'a> {
        obs: &'a RinexObs,
        options: &'a sidereon::RinexSppOptions,
    }
    impl
        crate::ephemeris_source::RinexSppSourceVisitor<
            Result<Vec<RinexSppEpochInputs>, sidereon::RinexSppError>,
        > for Visitor<'_>
    {
        fn visit<S: EphemerisSource + sidereon_core::positioning::RinexSppAssemblySource>(
            self,
            source: &S,
        ) -> Result<Vec<RinexSppEpochInputs>, sidereon::RinexSppError> {
            sidereon::spp_inputs_from_rinex_obs(self.obs, source, self.options)
        }
    }
    spp_handle(OP, out_inputs, "out_inputs", || {
        let obs = require_ref(obs, OP, "obs")?;
        let opts = spp_assembly_options(OP, Some(obs), options)?;
        let result = crate::ephemeris_source::with_rinex_spp_assembly_source(
            OP,
            source,
            Visitor {
                obs: &obs.inner,
                options: &opts,
            },
        )?;
        result
            .map(SidereonRinexSppInputs::from_core)
            .map_err(|err| map_rinex_spp_error(OP, err))
    })
}

/// Solve every usable RINEX OBS epoch serially against any
/// `SidereonEphemerisSourceRef` (`Sp3`, `Broadcast`, or any source wrapped as
/// `RinexSppSource` with or without a broadcast navigation context) using
/// `SidereonRinexSppOptionsV2` (including `GalileoIonosphereModel::NequickG`).
/// Release the result with `sidereon_rinex_spp_solutions_free`.
///
/// Safety: handles must be live, `source`, `options`, and `policy` readable
/// (`options` and `policy` may be NULL for defaults), and `out_solutions`
/// writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_spp_from_rinex_obs_with_source_v2(
    source: *const crate::ephemeris_source::SidereonEphemerisSourceRef,
    obs: *const SidereonRinexObs,
    options: *const SidereonRinexSppOptionsV2,
    with_geodetic: bool,
    policy: *const SidereonSppSolvePolicy,
    out_solutions: *mut *mut SidereonRinexSppSolutions,
) -> SidereonStatus {
    solve_spp_from_rinex_obs_with_source_v2_impl(
        "sidereon_solve_spp_from_rinex_obs_with_source_v2",
        source,
        obs,
        options,
        with_geodetic,
        policy,
        crate::ionex::default_nequick_g_arithmetic(),
        out_solutions,
    )
}

/// `sidereon_solve_spp_from_rinex_obs_with_source_v2` with a choice of the
/// NeQuick-G arithmetic, a `SidereonNequickGArithmetic` code.
/// `sidereon_solve_spp_from_rinex_obs_with_source_v2` is exact. An unknown code
/// is refused with `SIDEREON_STATUS_INVALID_ARGUMENT`. NeQuick-G is evaluated
/// where the options correct the ionosphere with
/// `SIDEREON_GALILEO_IONOSPHERE_MODEL_NEQUICK_G`, or with
/// `SIDEREON_GALILEO_IONOSPHERE_MODEL_BROADCAST` in epochs where the source has
/// Galileo coefficients and no usable SBAS grid, which goes before them. With
/// `SIDEREON_GALILEO_IONOSPHERE_MODEL_GPS_KLOBUCHAR` the fast code is refused with
/// `SIDEREON_STATUS_INVALID_ARGUMENT`.
///
/// Safety: handles must be live, `source`, `options`, and `policy` readable
/// (`options` and `policy` may be NULL for defaults), and `out_solutions`
/// writable.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_solve_spp_from_rinex_obs_with_source_v2_with_nequick_g_arithmetic(
    source: *const crate::ephemeris_source::SidereonEphemerisSourceRef,
    obs: *const SidereonRinexObs,
    options: *const SidereonRinexSppOptionsV2,
    with_geodetic: bool,
    policy: *const SidereonSppSolvePolicy,
    nequick_g_arithmetic: u32,
    out_solutions: *mut *mut SidereonRinexSppSolutions,
) -> SidereonStatus {
    solve_spp_from_rinex_obs_with_source_v2_impl(
        "sidereon_solve_spp_from_rinex_obs_with_source_v2_with_nequick_g_arithmetic",
        source,
        obs,
        options,
        with_geodetic,
        policy,
        nequick_g_arithmetic,
        out_solutions,
    )
}

#[allow(clippy::too_many_arguments)]
unsafe fn solve_spp_from_rinex_obs_with_source_v2_impl(
    operation: &'static str,
    source: *const crate::ephemeris_source::SidereonEphemerisSourceRef,
    obs: *const SidereonRinexObs,
    options: *const SidereonRinexSppOptionsV2,
    with_geodetic: bool,
    policy: *const SidereonSppSolvePolicy,
    nequick_g_arithmetic: u32,
    out_solutions: *mut *mut SidereonRinexSppSolutions,
) -> SidereonStatus {
    struct Visitor<'a> {
        obs: &'a RinexObs,
        options: &'a sidereon::RinexSppOptions,
        with_geodetic: bool,
        policy: SolvePolicy,
        arithmetic: NequickGArithmetic,
    }
    impl
        crate::ephemeris_source::RinexSppSourceVisitor<
            Result<Vec<RinexSppEpochSolution>, sidereon::RinexSppError>,
        > for Visitor<'_>
    {
        fn visit<S: EphemerisSource + sidereon_core::positioning::RinexSppAssemblySource>(
            self,
            source: &S,
        ) -> Result<Vec<RinexSppEpochSolution>, sidereon::RinexSppError> {
            sidereon::solve_spp_from_rinex_obs(
                &NequickGArithmeticSource::new(source, self.arithmetic),
                self.obs,
                self.options,
                self.with_geodetic,
                self.policy,
            )
        }
    }
    spp_handle(operation, out_solutions, "out_solutions", || {
        let obs = require_ref(obs, operation, "obs")?;
        let opts = spp_assembly_options(operation, Some(obs), options)?;
        let arithmetic = nequick_g_arithmetic_from_c(operation, nequick_g_arithmetic)?;
        let opts = with_nequick_g_arithmetic(operation, opts, arithmetic)?;
        let policy = match policy.as_ref() {
            None => SolvePolicy::default(),
            Some(raw) => crate::solve::solve_policy_from_c(operation, raw)?,
        };
        let result = crate::ephemeris_source::with_rinex_spp_assembly_source(
            operation,
            source,
            Visitor {
                obs: &obs.inner,
                options: &opts,
                with_geodetic,
                policy,
                arithmetic,
            },
        )?;
        result
            .map(|inner| SidereonRinexSppSolutions { inner })
            .map_err(|err| map_rinex_spp_error(operation, err))
    })
}

/// Assemble every usable RINEX OBS epoch into SPP inputs against any
/// `SidereonEphemerisSourceRef` using `SidereonRinexSppOptionsV3` (exposing
/// per-constellation `signal_policy` overrides and `satellites` allow-list).
/// Release the result with `sidereon_rinex_spp_inputs_free`.
///
/// Safety: handles must be live, `source` and `options` readable (`options`
/// may be NULL for defaults), and `out_inputs` writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_spp_inputs_from_rinex_obs_with_source_v3(
    obs: *const SidereonRinexObs,
    source: *const crate::ephemeris_source::SidereonEphemerisSourceRef,
    options: *const SidereonRinexSppOptionsV3,
    out_inputs: *mut *mut SidereonRinexSppInputs,
) -> SidereonStatus {
    const OP: &str = "sidereon_spp_inputs_from_rinex_obs_with_source_v3";
    struct Visitor<'a> {
        obs: &'a RinexObs,
        options: &'a sidereon::RinexSppOptions,
    }
    impl
        crate::ephemeris_source::RinexSppSourceVisitor<
            Result<Vec<RinexSppEpochInputs>, sidereon::RinexSppError>,
        > for Visitor<'_>
    {
        fn visit<S: EphemerisSource + sidereon_core::positioning::RinexSppAssemblySource>(
            self,
            source: &S,
        ) -> Result<Vec<RinexSppEpochInputs>, sidereon::RinexSppError> {
            sidereon::spp_inputs_from_rinex_obs(self.obs, source, self.options)
        }
    }
    spp_handle(OP, out_inputs, "out_inputs", || {
        let obs = require_ref(obs, OP, "obs")?;
        let opts = spp_assembly_options_v3(OP, Some(obs), options)?;
        let result = crate::ephemeris_source::with_rinex_spp_assembly_source(
            OP,
            source,
            Visitor {
                obs: &obs.inner,
                options: &opts,
            },
        )?;
        result
            .map(SidereonRinexSppInputs::from_core)
            .map_err(|err| map_rinex_spp_error(OP, err))
    })
}

/// Solve every usable RINEX OBS epoch serially against any
/// `SidereonEphemerisSourceRef` using `SidereonRinexSppOptionsV3` (exposing
/// per-constellation `signal_policy` overrides and `satellites` allow-list).
/// Release the result with `sidereon_rinex_spp_solutions_free`.
///
/// Safety: handles must be live, `source`, `options`, and `policy` readable
/// (`options` and `policy` may be NULL for defaults), and `out_solutions`
/// writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_spp_from_rinex_obs_with_source_v3(
    source: *const crate::ephemeris_source::SidereonEphemerisSourceRef,
    obs: *const SidereonRinexObs,
    options: *const SidereonRinexSppOptionsV3,
    with_geodetic: bool,
    policy: *const SidereonSppSolvePolicy,
    out_solutions: *mut *mut SidereonRinexSppSolutions,
) -> SidereonStatus {
    solve_spp_from_rinex_obs_with_source_v3_impl(
        "sidereon_solve_spp_from_rinex_obs_with_source_v3",
        source,
        obs,
        options,
        with_geodetic,
        policy,
        crate::ionex::default_nequick_g_arithmetic(),
        out_solutions,
    )
}

/// `sidereon_solve_spp_from_rinex_obs_with_source_v3` with a choice of the
/// NeQuick-G arithmetic, a `SidereonNequickGArithmetic` code.
/// `sidereon_solve_spp_from_rinex_obs_with_source_v3` is exact. An unknown code
/// is refused with `SIDEREON_STATUS_INVALID_ARGUMENT`. NeQuick-G is evaluated
/// where the options correct the ionosphere with
/// `SIDEREON_GALILEO_IONOSPHERE_MODEL_NEQUICK_G`, or with
/// `SIDEREON_GALILEO_IONOSPHERE_MODEL_BROADCAST` in epochs where the source has
/// Galileo coefficients and no usable SBAS grid, which goes before them. With
/// `SIDEREON_GALILEO_IONOSPHERE_MODEL_GPS_KLOBUCHAR` the fast code is refused with
/// `SIDEREON_STATUS_INVALID_ARGUMENT`.
///
/// Safety: handles must be live, `source`, `options`, and `policy` readable
/// (`options` and `policy` may be NULL for defaults), and `out_solutions`
/// writable.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_solve_spp_from_rinex_obs_with_source_v3_with_nequick_g_arithmetic(
    source: *const crate::ephemeris_source::SidereonEphemerisSourceRef,
    obs: *const SidereonRinexObs,
    options: *const SidereonRinexSppOptionsV3,
    with_geodetic: bool,
    policy: *const SidereonSppSolvePolicy,
    nequick_g_arithmetic: u32,
    out_solutions: *mut *mut SidereonRinexSppSolutions,
) -> SidereonStatus {
    solve_spp_from_rinex_obs_with_source_v3_impl(
        "sidereon_solve_spp_from_rinex_obs_with_source_v3_with_nequick_g_arithmetic",
        source,
        obs,
        options,
        with_geodetic,
        policy,
        nequick_g_arithmetic,
        out_solutions,
    )
}

#[allow(clippy::too_many_arguments)]
unsafe fn solve_spp_from_rinex_obs_with_source_v3_impl(
    operation: &'static str,
    source: *const crate::ephemeris_source::SidereonEphemerisSourceRef,
    obs: *const SidereonRinexObs,
    options: *const SidereonRinexSppOptionsV3,
    with_geodetic: bool,
    policy: *const SidereonSppSolvePolicy,
    nequick_g_arithmetic: u32,
    out_solutions: *mut *mut SidereonRinexSppSolutions,
) -> SidereonStatus {
    struct Visitor<'a> {
        obs: &'a RinexObs,
        options: &'a sidereon::RinexSppOptions,
        with_geodetic: bool,
        policy: SolvePolicy,
        arithmetic: NequickGArithmetic,
    }
    impl
        crate::ephemeris_source::RinexSppSourceVisitor<
            Result<Vec<RinexSppEpochSolution>, sidereon::RinexSppError>,
        > for Visitor<'_>
    {
        fn visit<S: EphemerisSource + sidereon_core::positioning::RinexSppAssemblySource>(
            self,
            source: &S,
        ) -> Result<Vec<RinexSppEpochSolution>, sidereon::RinexSppError> {
            sidereon::solve_spp_from_rinex_obs(
                &NequickGArithmeticSource::new(source, self.arithmetic),
                self.obs,
                self.options,
                self.with_geodetic,
                self.policy,
            )
        }
    }
    spp_handle(operation, out_solutions, "out_solutions", || {
        let obs = require_ref(obs, operation, "obs")?;
        let opts = spp_assembly_options_v3(operation, Some(obs), options)?;
        let arithmetic = nequick_g_arithmetic_from_c(operation, nequick_g_arithmetic)?;
        let opts = with_nequick_g_arithmetic(operation, opts, arithmetic)?;
        let policy = match policy.as_ref() {
            None => SolvePolicy::default(),
            Some(raw) => crate::solve::solve_policy_from_c(operation, raw)?,
        };
        let result = crate::ephemeris_source::with_rinex_spp_assembly_source(
            operation,
            source,
            Visitor {
                obs: &obs.inner,
                options: &opts,
                with_geodetic,
                policy,
                arithmetic,
            },
        )?;
        result
            .map(|inner| SidereonRinexSppSolutions { inner })
            .map_err(|err| map_rinex_spp_error(operation, err))
    })
}

/// Write the number of assembled RINEX-SPP epochs to *out_count.
///
/// Safety: inputs is a live handle; out_count points to a size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rinex_spp_inputs_count(
    inputs: *const SidereonRinexSppInputs,
    out_count: *mut usize,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_rinex_spp_inputs_count",
        SidereonStatus::Panic,
        || {
            let out_count = c_try!(require_out(
                out_count,
                "sidereon_rinex_spp_inputs_count",
                "out_count"
            ));
            *out_count = 0;
            let inputs = c_try!(require_ref(
                inputs,
                "sidereon_rinex_spp_inputs_count",
                "inputs"
            ));
            *out_count = inputs.inner.len();
            SidereonStatus::Ok
        },
    )
}

/// Copy metadata for assembled RINEX-SPP epoch `index`.
///
/// Safety: inputs is a live handle; out_epoch points to
/// SidereonRinexSppEpoch storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rinex_spp_inputs_epoch(
    inputs: *const SidereonRinexSppInputs,
    index: usize,
    out_epoch: *mut SidereonRinexSppEpoch,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_rinex_spp_inputs_epoch",
        SidereonStatus::Panic,
        || {
            let out_epoch = c_try!(require_out(
                out_epoch,
                "sidereon_rinex_spp_inputs_epoch",
                "out_epoch"
            ));
            *out_epoch = empty_rinex_spp_epoch();
            let inputs = c_try!(require_ref(
                inputs,
                "sidereon_rinex_spp_inputs_epoch",
                "inputs"
            ));
            let epoch = c_try!(rinex_spp_input_at(
                "sidereon_rinex_spp_inputs_epoch",
                &inputs.inner,
                index
            ));
            *out_epoch = rinex_spp_epoch_inputs_to_c(epoch);
            SidereonStatus::Ok
        },
    )
}

/// Copy assembled SPP inputs for epoch `index`. Pointer fields in the copied
/// SidereonSppInputsV2 borrow storage owned by `inputs` and remain valid until
/// sidereon_rinex_spp_inputs_free is called.
///
/// This V2 view omits Galileo NeQuick-G coefficients, the SBAS ionosphere grid
/// and QZSS/troposphere model selectors. Use
/// `sidereon_rinex_spp_inputs_epoch_inputs_v3` to read the complete `SidereonSppInputsV3` bundle.
///
/// Safety: inputs is a live handle; out_inputs points to SidereonSppInputsV2
/// storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rinex_spp_inputs_epoch_inputs(
    inputs: *const SidereonRinexSppInputs,
    index: usize,
    out_inputs: *mut SidereonSppInputsV2,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_rinex_spp_inputs_epoch_inputs",
        SidereonStatus::Panic,
        || {
            let out_inputs = c_try!(require_out(
                out_inputs,
                "sidereon_rinex_spp_inputs_epoch_inputs",
                "out_inputs"
            ));
            *out_inputs = default_spp_inputs_v2();
            let inputs = c_try!(require_ref(
                inputs,
                "sidereon_rinex_spp_inputs_epoch_inputs",
                "inputs"
            ));
            let row = match inputs.c_rows.get(index) {
                Some(row) => row,
                None => {
                    set_last_error(format!(
                        "sidereon_rinex_spp_inputs_epoch_inputs: index {index} out of range ({} epochs)",
                        inputs.c_rows.len()
                    ));
                    return SidereonStatus::InvalidArgument;
                }
            };
            *out_inputs = *row;
            SidereonStatus::Ok
        },
    )
}

/// Copy assembled V3 SPP inputs for epoch `index`, preserving Galileo
/// NeQuick-G coefficients and QZSS/troposphere model selectors alongside all
/// V2 fields. `sbas_iono` has the grid of an SBAS-corrected source where the
/// epoch was assembled with it, and is NULL otherwise; do not free it. The grid
/// corrects every satellite, so the coefficients of the product are left out
/// beside it, as the solves require. Pointer fields in the copied `SidereonSppInputsV3`, `sbas_iono` too, borrow storage
/// owned by `inputs` and remain valid until `sidereon_rinex_spp_inputs_free` is
/// called.
///
/// Safety: `inputs` is a live handle; `out_inputs` points to writable
/// `SidereonSppInputsV3` storage disjoint from `inputs`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rinex_spp_inputs_epoch_inputs_v3(
    inputs: *const SidereonRinexSppInputs,
    index: usize,
    out_inputs: *mut SidereonSppInputsV3,
) -> SidereonStatus {
    const OP: &str = "sidereon_rinex_spp_inputs_epoch_inputs_v3";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_inputs = c_try!(require_uninit_out(out_inputs, OP, "out_inputs"));
        c_try!(reject_output_overlaps_handle(
            OP,
            out_inputs,
            "out_inputs",
            inputs,
            "inputs",
        ));
        let default_v3 = SidereonSppInputsV3 {
            abi_version: SIDEREON_SPP_INPUTS_V3_ABI_VERSION,
            base: default_spp_inputs_v2(),
            galileo_nequick: SidereonGalileoNequickCoeffs {
                present: false,
                ai0: 0.0,
                ai1: 0.0,
                ai2: 0.0,
            },
            sbas_iono: ptr::null(),
            models: default_spp_model_options(),
        };
        out_inputs.write(default_v3);
        let inputs = c_try!(require_ref(inputs, OP, "inputs"));
        let (Some(row), Some(epoch)) = (inputs.c_rows.get(index), inputs.inner.get(index)) else {
            set_last_error(format!(
                "{OP}: index {index} out of range ({} epochs)",
                inputs.c_rows.len()
            ));
            return SidereonStatus::InvalidArgument;
        };
        let grid = inputs.sbas_grids[index].as_deref();
        let mut base = *row;
        if grid.is_some() {
            base.base.klobuchar_alpha = [0.0; 4];
            base.base.klobuchar_beta = [0.0; 4];
            base.beidou_klobuchar_enabled = false;
            base.beidou_klobuchar_alpha = [0.0; 4];
            base.beidou_klobuchar_beta = [0.0; 4];
        }
        let galileo_nequick = match epoch.inputs.galileo_nequick.filter(|_| grid.is_none()) {
            Some(c) => SidereonGalileoNequickCoeffs {
                present: true,
                ai0: c.ai0,
                ai1: c.ai1,
                ai2: c.ai2,
            },
            None => SidereonGalileoNequickCoeffs {
                present: false,
                ai0: 0.0,
                ai1: 0.0,
                ai2: 0.0,
            },
        };
        let models =
            spp_model_options_to_c(epoch.inputs.qzss_clock, epoch.inputs.troposphere_model);
        out_inputs.write(SidereonSppInputsV3 {
            abi_version: SIDEREON_SPP_INPUTS_V3_ABI_VERSION,
            base,
            galileo_nequick,
            sbas_iono: grid.map_or(ptr::null(), ptr::from_ref),
            models,
        });
        SidereonStatus::Ok
    })
}

/// Release RINEX-SPP assembled inputs. Passing NULL is a no-op.
///
/// Safety: inputs must be NULL or a live handle from
/// sidereon_spp_inputs_from_rinex_obs that has not already been freed.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rinex_spp_inputs_free(inputs: *mut SidereonRinexSppInputs) {
    free_boxed(inputs);
}

/// Write the number of per-epoch RINEX-SPP solve results to *out_count.
///
/// Safety: solutions is a live handle; out_count points to a size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rinex_spp_solutions_count(
    solutions: *const SidereonRinexSppSolutions,
    out_count: *mut usize,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_rinex_spp_solutions_count",
        SidereonStatus::Panic,
        || {
            let out_count = c_try!(require_out(
                out_count,
                "sidereon_rinex_spp_solutions_count",
                "out_count"
            ));
            *out_count = 0;
            let solutions = c_try!(require_ref(
                solutions,
                "sidereon_rinex_spp_solutions_count",
                "solutions"
            ));
            *out_count = solutions.inner.len();
            SidereonStatus::Ok
        },
    )
}

/// Copy metadata for RINEX-SPP solve result `index`.
///
/// Safety: solutions is a live handle; out_epoch points to
/// SidereonRinexSppEpoch storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rinex_spp_solutions_epoch(
    solutions: *const SidereonRinexSppSolutions,
    index: usize,
    out_epoch: *mut SidereonRinexSppEpoch,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_rinex_spp_solutions_epoch",
        SidereonStatus::Panic,
        || {
            let out_epoch = c_try!(require_out(
                out_epoch,
                "sidereon_rinex_spp_solutions_epoch",
                "out_epoch"
            ));
            *out_epoch = empty_rinex_spp_epoch();
            let solutions = c_try!(require_ref(
                solutions,
                "sidereon_rinex_spp_solutions_epoch",
                "solutions"
            ));
            let epoch = c_try!(rinex_spp_solution_at(
                "sidereon_rinex_spp_solutions_epoch",
                &solutions.inner,
                index
            ));
            *out_epoch = rinex_spp_epoch_solution_to_c(epoch);
            SidereonStatus::Ok
        },
    )
}

/// Write whether RINEX-SPP result `index` solved to *out_ok.
///
/// Safety: solutions is a live handle; out_ok points to a bool.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rinex_spp_solution_ok(
    solutions: *const SidereonRinexSppSolutions,
    index: usize,
    out_ok: *mut bool,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_rinex_spp_solution_ok",
        SidereonStatus::Panic,
        || {
            let out_ok = c_try!(require_out(
                out_ok,
                "sidereon_rinex_spp_solution_ok",
                "out_ok"
            ));
            *out_ok = false;
            let solutions = c_try!(require_ref(
                solutions,
                "sidereon_rinex_spp_solution_ok",
                "solutions"
            ));
            let epoch = c_try!(rinex_spp_solution_at(
                "sidereon_rinex_spp_solution_ok",
                &solutions.inner,
                index
            ));
            *out_ok = epoch.solution.is_ok();
            SidereonStatus::Ok
        },
    )
}

/// Copy RINEX-SPP result `index` into a newly owned SidereonSppSolution handle.
/// Returns SIDEREON_STATUS_SOLVE when that epoch failed to solve.
///
/// Safety: solutions is a live handle; out_solution points to storage for a
/// SidereonSppSolution*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rinex_spp_solution(
    solutions: *const SidereonRinexSppSolutions,
    index: usize,
    out_solution: *mut *mut SidereonSppSolution,
) -> SidereonStatus {
    ffi_boundary("sidereon_rinex_spp_solution", SidereonStatus::Panic, || {
        let out_solution = c_try!(require_out(
            out_solution,
            "sidereon_rinex_spp_solution",
            "out_solution"
        ));
        *out_solution = ptr::null_mut();
        let solutions = c_try!(require_ref(
            solutions,
            "sidereon_rinex_spp_solution",
            "solutions"
        ));
        let epoch = c_try!(rinex_spp_solution_at(
            "sidereon_rinex_spp_solution",
            &solutions.inner,
            index
        ));
        match &epoch.solution {
            Ok(solution) => {
                write_boxed_handle(
                    out_solution,
                    SidereonSppSolution {
                        inner: solution.clone(),
                    },
                );
                SidereonStatus::Ok
            }
            Err(err) => {
                set_last_error(format!(
                    "sidereon_rinex_spp_solution: epoch {index} did not solve: {err}"
                ));
                status_or_ut1(err, SidereonStatus::Solve)
            }
        }
    })
}

/// Copy RINEX-SPP result `index`'s solve-failure message into a caller buffer
/// (not null-terminated). A solved epoch reports *out_required 0. Uses the
/// variable-length output contract.
///
/// Safety: solutions is a live handle; out points to len writable bytes or NULL
/// when len is 0; out_written and out_required point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rinex_spp_solution_error(
    solutions: *const SidereonRinexSppSolutions,
    index: usize,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [solutions]);
    ffi_boundary(
        "sidereon_rinex_spp_solution_error",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_rinex_spp_solution_error",
                out_written,
                out_required
            ));
            let solutions = c_try!(require_ref(
                solutions,
                "sidereon_rinex_spp_solution_error",
                "solutions"
            ));
            let epoch = c_try!(rinex_spp_solution_at(
                "sidereon_rinex_spp_solution_error",
                &solutions.inner,
                index
            ));
            let message = match &epoch.solution {
                Ok(_) => String::new(),
                Err(err) => err.to_string(),
            };
            c_try!(copy_prefix_to_c(
                "sidereon_rinex_spp_solution_error",
                "out",
                message.as_bytes(),
                out,
                len,
                out_written,
                out_required,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Read the typed engine-error family and required JSON payload size for one
/// RINEX-SPP epoch. A successful epoch reports family None and payload_len 0.
/// The payload bytes can be copied with sidereon_rinex_spp_solution_error_payload.
///
/// Safety: solutions is a live handle; out_info points to a
/// SidereonEngineErrorInfo.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rinex_spp_solution_error_info(
    solutions: *const SidereonRinexSppSolutions,
    index: usize,
    out_info: *mut SidereonEngineErrorInfo,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_rinex_spp_solution_error_info";
    ffi_boundary(FN_NAME, SidereonStatus::Panic, || {
        let out_info = c_try!(require_out(out_info, FN_NAME, "out_info"));
        *out_info = SidereonEngineErrorInfo {
            family: SidereonEngineErrorFamily::None,
            payload_len: 0,
        };
        let solutions = c_try!(require_ref(solutions, FN_NAME, "solutions"));
        let epoch = c_try!(rinex_spp_solution_at(FN_NAME, &solutions.inner, index));
        if let Err(error) = &epoch.solution {
            let row_error = rinex_spp_row_error(error);
            *out_info = SidereonEngineErrorInfo {
                family: row_error.family,
                payload_len: row_error.payload.len(),
            };
        }
        SidereonStatus::Ok
    })
}

/// Copy the owned-schema JSON details for a failed RINEX-SPP epoch. The
/// legacy sidereon_rinex_spp_solution_error continues to return its diagnostic
/// string. A successful epoch copies zero bytes.
///
/// Safety: solutions is a live handle; out points to len writable bytes or
/// NULL when len is zero; out_written and out_required point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rinex_spp_solution_error_payload(
    solutions: *const SidereonRinexSppSolutions,
    index: usize,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_rinex_spp_solution_error_payload";
    clear_outputs!([out_written, out_required; out => len], [solutions]);
    ffi_boundary(FN_NAME, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(FN_NAME, out_written, out_required));
        let solutions = c_try!(require_ref(solutions, FN_NAME, "solutions"));
        let epoch = c_try!(rinex_spp_solution_at(FN_NAME, &solutions.inner, index));
        let payload = match &epoch.solution {
            Ok(_) => String::new(),
            Err(error) => rinex_spp_row_error(error).payload,
        };
        c_try!(copy_prefix_to_c(
            FN_NAME,
            "out",
            payload.as_bytes(),
            out,
            len,
            out_written,
            out_required,
        ));
        SidereonStatus::Ok
    })
}

fn rinex_spp_row_error(error: &sidereon_core::positioning::SolvePolicyError) -> SppBatchRowError {
    spp_batch_row_error_from_facade(
        "sidereon_rinex_spp_solution_error_payload",
        sidereon::Error::Spp(error.clone()),
    )
}

/// Release RINEX-SPP solve results. Passing NULL is a no-op.
///
/// Safety: solutions must be NULL or a live handle from
/// sidereon_solve_spp_from_rinex_obs that has not already been freed.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rinex_spp_solutions_free(
    solutions: *mut SidereonRinexSppSolutions,
) {
    free_boxed(solutions);
}

/// Write the number of per-epoch results in a batch to *out_count.
///
/// Safety: batch is a live handle; out_count points to a size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_spp_batch_count(
    batch: *const SidereonSppBatch,
    out_count: *mut usize,
) -> SidereonStatus {
    ffi_boundary("sidereon_spp_batch_count", SidereonStatus::Panic, || {
        let out_count = c_try!(require_out(
            out_count,
            "sidereon_spp_batch_count",
            "out_count"
        ));
        *out_count = 0;
        let batch = c_try!(require_ref(batch, "sidereon_spp_batch_count", "batch"));
        *out_count = batch.inner.len();
        SidereonStatus::Ok
    })
}

/// Write whether epoch `index` solved to *out_ok.
///
/// Safety: batch is a live handle; out_ok points to a bool.
#[no_mangle]
pub unsafe extern "C" fn sidereon_spp_batch_epoch_ok(
    batch: *const SidereonSppBatch,
    index: usize,
    out_ok: *mut bool,
) -> SidereonStatus {
    ffi_boundary("sidereon_spp_batch_epoch_ok", SidereonStatus::Panic, || {
        let out_ok = c_try!(require_out(out_ok, "sidereon_spp_batch_epoch_ok", "out_ok"));
        *out_ok = false;
        let batch = c_try!(require_ref(batch, "sidereon_spp_batch_epoch_ok", "batch"));
        let entry = match batch.inner.get(index) {
            Some(entry) => entry,
            None => {
                set_last_error(format!(
                    "sidereon_spp_batch_epoch_ok: index {index} out of range ({} results)",
                    batch.inner.len()
                ));
                return SidereonStatus::InvalidArgument;
            }
        };
        *out_ok = entry.is_ok();
        SidereonStatus::Ok
    })
}

/// Copy epoch `index`'s solution into a newly owned SidereonSppSolution handle,
/// readable with the ordinary sidereon_spp_solution_* accessors and released with
/// sidereon_spp_solution_free. Returns SIDEREON_STATUS_SOLVE if that epoch did
/// not solve (its message is recorded for sidereon_last_error_message).
///
/// Safety: batch is a live handle; out_solution points to storage for a
/// SidereonSppSolution*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_spp_batch_solution(
    batch: *const SidereonSppBatch,
    index: usize,
    out_solution: *mut *mut SidereonSppSolution,
) -> SidereonStatus {
    ffi_boundary("sidereon_spp_batch_solution", SidereonStatus::Panic, || {
        let out_solution = c_try!(require_out(
            out_solution,
            "sidereon_spp_batch_solution",
            "out_solution"
        ));
        *out_solution = ptr::null_mut();
        let batch = c_try!(require_ref(batch, "sidereon_spp_batch_solution", "batch"));
        let entry = match batch.inner.get(index) {
            Some(entry) => entry,
            None => {
                set_last_error(format!(
                    "sidereon_spp_batch_solution: index {index} out of range ({} results)",
                    batch.inner.len()
                ));
                return SidereonStatus::InvalidArgument;
            }
        };
        match entry {
            Ok(solution) => {
                write_boxed_handle(
                    out_solution,
                    SidereonSppSolution {
                        inner: solution.clone(),
                    },
                );
                SidereonStatus::Ok
            }
            Err(row_err) => {
                set_last_error(format!(
                    "sidereon_spp_batch_solution: epoch {index} did not solve: {}",
                    row_err.message
                ));
                SidereonStatus::Solve
            }
        }
    })
}

/// Copy epoch `index`'s solve-failure message into a caller buffer (not
/// null-terminated). An epoch that solved reports *out_required 0 and writes
/// nothing. Variable-length output contract.
///
/// Safety: batch is a live handle; out points to len writable bytes or NULL when
/// len is 0; out_written and out_required point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_spp_batch_error(
    batch: *const SidereonSppBatch,
    index: usize,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [batch]);
    ffi_boundary("sidereon_spp_batch_error", SidereonStatus::Panic, || {
        c_try!(init_copy_counts(
            "sidereon_spp_batch_error",
            out_written,
            out_required
        ));
        let batch = c_try!(require_ref(batch, "sidereon_spp_batch_error", "batch"));
        let entry = match batch.inner.get(index) {
            Some(entry) => entry,
            None => {
                set_last_error(format!(
                    "sidereon_spp_batch_error: index {index} out of range ({} results)",
                    batch.inner.len()
                ));
                return SidereonStatus::InvalidArgument;
            }
        };
        let message = match entry {
            Ok(_) => "",
            Err(row_err) => row_err.message.as_str(),
        };
        c_try!(copy_prefix_to_c(
            "sidereon_spp_batch_error",
            "out",
            message.as_bytes(),
            out,
            len,
            out_written,
            out_required,
        ));
        SidereonStatus::Ok
    })
}

/// Read the structured error summary for epoch `index` in an SPP batch.
/// An epoch that solved reports SidereonEngineErrorFamily::None and payload_len 0.
///
/// Safety: batch is a live handle; out_info points to a SidereonEngineErrorInfo.
#[no_mangle]
pub unsafe extern "C" fn sidereon_spp_batch_error_info(
    batch: *const SidereonSppBatch,
    index: usize,
    out_info: *mut SidereonEngineErrorInfo,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_spp_batch_error_info";
    ffi_boundary(FN_NAME, SidereonStatus::Panic, || {
        let out_info = c_try!(require_out(out_info, FN_NAME, "out_info"));
        *out_info = SidereonEngineErrorInfo {
            family: SidereonEngineErrorFamily::None,
            payload_len: 0,
        };
        let batch = c_try!(require_ref(batch, FN_NAME, "batch"));
        let entry = match batch.inner.get(index) {
            Some(entry) => entry,
            None => {
                set_last_error(format!(
                    "{FN_NAME}: index {index} out of range ({} results)",
                    batch.inner.len()
                ));
                return SidereonStatus::InvalidArgument;
            }
        };
        match entry {
            Ok(_) => {
                *out_info = SidereonEngineErrorInfo {
                    family: SidereonEngineErrorFamily::None,
                    payload_len: 0,
                };
                SidereonStatus::Ok
            }
            Err(row_err) => {
                *out_info = SidereonEngineErrorInfo {
                    family: row_err.family,
                    payload_len: row_err.payload.len(),
                };
                SidereonStatus::Ok
            }
        }
    })
}

/// Copy the owned Schema 1 UTF-8 JSON payload for epoch `index` in an SPP batch.
/// Follows standard variable-length copy semantics. An epoch that solved reports
/// *out_written 0 and *out_required 0.
///
/// Safety: batch is a live handle; out points to len writable bytes or NULL when
/// len is 0; out_written and out_required point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_spp_batch_error_payload(
    batch: *const SidereonSppBatch,
    index: usize,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_spp_batch_error_payload";
    clear_outputs!([out_written, out_required; out => len], [batch]);
    ffi_boundary(FN_NAME, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(FN_NAME, out_written, out_required));
        let batch = c_try!(require_ref(batch, FN_NAME, "batch"));
        let entry = match batch.inner.get(index) {
            Some(entry) => entry,
            None => {
                set_last_error(format!(
                    "{FN_NAME}: index {index} out of range ({} results)",
                    batch.inner.len()
                ));
                return SidereonStatus::InvalidArgument;
            }
        };
        let payload = match entry {
            Ok(_) => "",
            Err(row_err) => row_err.payload.as_str(),
        };
        c_try!(copy_prefix_to_c(
            FN_NAME,
            "out",
            payload.as_bytes(),
            out,
            len,
            out_written,
            out_required,
        ));
        SidereonStatus::Ok
    })
}

/// Release a batch SPP handle. Passing NULL is a no-op.
///
/// Safety: batch must be a handle from a sidereon_solve_spp_batch_* call or NULL.
#[no_mangle]
pub unsafe extern "C" fn sidereon_spp_batch_free(batch: *mut SidereonSppBatch) {
    free_boxed(batch);
}

/// Solve a batch of independent SPP epochs serially with per-epoch models,
/// geodetic flags, and solve policies (`SidereonSppBatchInputV2`). Use
/// `sidereon_solve_spp_batch_v3_serial` with `SidereonSppBatchInputV3` to pass
/// Galileo NeQuick-G coefficients and SBAS ionospheric grids per epoch.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_spp_batch_v2_serial(
    sp3: *const SidereonSp3,
    epochs: *const SidereonSppBatchInputV2,
    epoch_count: usize,
    out_batch: *mut *mut SidereonSppBatch,
) -> SidereonStatus {
    const FN: &str = "sidereon_solve_spp_batch_v2_serial";
    engine_error_operation_boundary(FN, SidereonStatus::Panic, || {
        let out_batch = c_try!(require_out(out_batch, FN, "out_batch"));
        *out_batch = ptr::null_mut();
        let sp3 = c_try!(require_ref(sp3, FN, "sp3"));
        let epochs = c_try!(require_slice(epochs, epoch_count, FN, "epochs"));
        let mut results = Vec::with_capacity(epochs.len());
        for (index, epoch) in epochs.iter().enumerate() {
            let row_fn = format!("{FN} epoch {index}");
            let solve_inputs =
                match build_spp_solve_inputs_with_models(&row_fn, &epoch.inputs, &epoch.models) {
                    Ok(inputs) => inputs,
                    Err(status) => return status,
                };
            let policy = match crate::solve::solve_policy_from_c(&row_fn, &epoch.inputs.policy) {
                Ok(policy) => policy,
                Err(status) => return status,
            };
            let result = sidereon::solve_spp(
                &sp3.inner,
                &solve_inputs,
                epoch.inputs.base.with_geodetic,
                policy,
            )
            .map_err(|error| spp_batch_row_error_from_facade(&row_fn, error));
            results.push(result);
        }
        write_boxed_handle(out_batch, SidereonSppBatch { inner: results });
        SidereonStatus::Ok
    })
}

/// Solve a batch of independent SPP epochs serially using
/// `SidereonSppBatchInputV3`, honoring per-epoch Galileo NeQuick-G
/// coefficients, optional SBAS ionospheric grid, QZSS clock and troposphere
/// model selectors, `with_geodetic`, and `policy`. On success writes a newly
/// owned batch handle to `*out_batch`; release with `sidereon_spp_batch_free`.
///
/// Safety: `sp3` is a live handle; `epochs` points to `epoch_count` readable
/// `SidereonSppBatchInputV3` rows (or NULL when `epoch_count == 0`);
/// `out_batch` points to disjoint writable handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_spp_batch_v3_serial(
    sp3: *const SidereonSp3,
    epochs: *const SidereonSppBatchInputV3,
    epoch_count: usize,
    out_batch: *mut *mut SidereonSppBatch,
) -> SidereonStatus {
    solve_spp_batch_v3_serial_impl(
        "sidereon_solve_spp_batch_v3_serial",
        sp3,
        epochs,
        epoch_count,
        crate::ionex::default_nequick_g_arithmetic(),
        out_batch,
    )
}

/// `sidereon_solve_spp_batch_v3_serial` with a choice of the NeQuick-G
/// arithmetic, a `SidereonNequickGArithmetic` code.
/// `sidereon_solve_spp_batch_v3_serial` is exact. An unknown code is refused
/// with `SIDEREON_STATUS_INVALID_ARGUMENT`. The choice holds for every epoch.
/// NeQuick-G is evaluated where an epoch has `galileo_nequick.present`,
/// corrects the ionosphere and has no SBAS grid. Where the ionosphere is
/// corrected without it, the fast code is refused with
/// `SIDEREON_STATUS_INVALID_ARGUMENT`.
///
/// Safety: `sp3` is a live handle; `epochs` points to `epoch_count` readable
/// `SidereonSppBatchInputV3` rows (or NULL when `epoch_count == 0`);
/// `out_batch` points to disjoint writable handle storage.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_solve_spp_batch_v3_serial_with_nequick_g_arithmetic(
    sp3: *const SidereonSp3,
    epochs: *const SidereonSppBatchInputV3,
    epoch_count: usize,
    nequick_g_arithmetic: u32,
    out_batch: *mut *mut SidereonSppBatch,
) -> SidereonStatus {
    solve_spp_batch_v3_serial_impl(
        "sidereon_solve_spp_batch_v3_serial_with_nequick_g_arithmetic",
        sp3,
        epochs,
        epoch_count,
        nequick_g_arithmetic,
        out_batch,
    )
}

#[allow(clippy::too_many_arguments)]
unsafe fn solve_spp_batch_v3_serial_impl(
    operation: &'static str,
    sp3: *const SidereonSp3,
    epochs: *const SidereonSppBatchInputV3,
    epoch_count: usize,
    nequick_g_arithmetic: u32,
    out_batch: *mut *mut SidereonSppBatch,
) -> SidereonStatus {
    engine_error_operation_boundary(operation, SidereonStatus::Panic, || {
        let out_batch = c_try!(require_out(out_batch, operation, "out_batch"));
        let out_range = c_try!(checked_output_range(operation, out_batch, 1, "out_batch"));
        c_try!(reject_output_overlaps_handle(
            operation,
            out_batch,
            "out_batch",
            sp3,
            "sp3",
        ));
        if !epochs.is_null() && epoch_count > 0 {
            let epochs_range = c_try!(checked_output_range(
                operation,
                epochs.cast_mut(),
                epoch_count,
                "epochs",
            ));
            c_try!(reject_overlapping_outputs(
                operation,
                out_range,
                epochs_range,
                "out_batch",
                "epochs",
            ));
            let epoch_slice = c_try!(require_slice(epochs, epoch_count, operation, "epochs"));
            let expected_size = std::mem::size_of::<SidereonSppBatchInputV3>();
            for (index, epoch) in epoch_slice.iter().enumerate() {
                let row_fn = format!("{operation} epoch {index}");
                c_try!(reject_output_overlaps_handle(
                    &row_fn,
                    out_batch,
                    "out_batch",
                    epoch.inputs.sbas_iono,
                    "sbas_iono",
                ));
                if epoch.struct_size as usize == expected_size
                    && epoch.abi_version == SIDEREON_SPP_BATCH_INPUT_V3_ABI_VERSION
                {
                    if !epoch.inputs.base.base.observations.is_null()
                        && epoch.inputs.base.base.observation_count > 0
                    {
                        let obs_range = c_try!(checked_output_range(
                            &row_fn,
                            epoch.inputs.base.base.observations.cast_mut(),
                            epoch.inputs.base.base.observation_count,
                            "observations",
                        ));
                        c_try!(reject_overlapping_outputs(
                            &row_fn,
                            out_range,
                            obs_range,
                            "out_batch",
                            "observations",
                        ));
                    }
                    if !epoch.inputs.base.glonass_channels.is_null()
                        && epoch.inputs.base.glonass_channel_count > 0
                    {
                        let chan_range = c_try!(checked_output_range(
                            &row_fn,
                            epoch.inputs.base.glonass_channels.cast_mut(),
                            epoch.inputs.base.glonass_channel_count,
                            "glonass_channels",
                        ));
                        c_try!(reject_overlapping_outputs(
                            &row_fn,
                            out_range,
                            chan_range,
                            "out_batch",
                            "glonass_channels",
                        ));
                    }
                }
            }
        }
        struct PreparedSppBatchEpoch {
            solve_inputs: SolveInputs,
            with_geodetic: bool,
            policy: SolvePolicy,
        }
        let prepared = (|| -> Result<_, SidereonStatus> {
            let arithmetic = nequick_g_arithmetic_from_c(operation, nequick_g_arithmetic)?;
            let sp3 = require_ref(sp3, operation, "sp3")?;
            let epochs = require_slice(epochs, epoch_count, operation, "epochs")?;
            let expected_size = std::mem::size_of::<SidereonSppBatchInputV3>();
            let mut decoded = Vec::with_capacity(epochs.len());
            for (index, epoch) in epochs.iter().enumerate() {
                let row_fn = format!("{operation} epoch {index}");
                if epoch.struct_size as usize != expected_size {
                    set_last_error(format!(
                        "{row_fn}: SidereonSppBatchInputV3 struct_size must be {expected_size}"
                    ));
                    return Err(SidereonStatus::InvalidArgument);
                }
                if epoch.abi_version != SIDEREON_SPP_BATCH_INPUT_V3_ABI_VERSION {
                    set_last_error(format!(
                        "{row_fn}: unsupported SidereonSppBatchInputV3 abi_version {}",
                        epoch.abi_version
                    ));
                    return Err(SidereonStatus::InvalidArgument);
                }
                let solve_inputs = build_spp_solve_inputs_v3(&row_fn, &epoch.inputs)?;
                let policy = crate::solve::solve_policy_from_c(&row_fn, &epoch.inputs.base.policy)?;
                decoded.push(PreparedSppBatchEpoch {
                    solve_inputs,
                    with_geodetic: epoch.inputs.base.base.with_geodetic,
                    policy,
                });
            }
            reject_unused_nequick_g_arithmetic(
                operation,
                arithmetic,
                &sp3.inner,
                decoded.iter().map(|epoch| &epoch.solve_inputs),
            )?;
            Ok((
                NequickGArithmeticSource::new(&sp3.inner, arithmetic),
                decoded,
            ))
        })();
        *out_batch = ptr::null_mut();
        let (source, prepared): (_, Vec<PreparedSppBatchEpoch>) = c_try!(prepared);
        let mut results = Vec::with_capacity(prepared.len());
        for (index, epoch) in prepared.into_iter().enumerate() {
            let row_fn = format!("{operation} epoch {index}");
            let result = sidereon::solve_spp(
                &source,
                &epoch.solve_inputs,
                epoch.with_geodetic,
                epoch.policy,
            )
            .map_err(|error| spp_batch_row_error_from_facade(&row_fn, error));
            results.push(result);
        }
        write_boxed_handle(out_batch, SidereonSppBatch { inner: results });
        SidereonStatus::Ok
    })
}

impl SidereonRinexSppInputs {
    fn from_core(inner: Vec<RinexSppEpochInputs>) -> Self {
        let mut sat_ids = Vec::with_capacity(inner.len());
        let mut observations: Vec<Vec<SidereonObservation>> = Vec::with_capacity(inner.len());
        let mut glonass_channels: Vec<Vec<SidereonGlonassChannel>> =
            Vec::with_capacity(inner.len());

        for epoch in &inner {
            let ids: Vec<CString> = epoch
                .inputs
                .observations
                .iter()
                .map(|obs| CString::new(obs.satellite_id.to_string()).expect("satellite token"))
                .collect::<Vec<_>>();
            let obs_rows = epoch
                .inputs
                .observations
                .iter()
                .zip(ids.iter())
                .map(|(obs, sat_id)| SidereonObservation {
                    sat_id: sat_id.as_ptr(),
                    pseudorange_m: obs.pseudorange_m,
                })
                .collect::<Vec<_>>();
            let channel_rows = epoch
                .inputs
                .glonass_channels
                .iter()
                .map(|(slot, channel)| SidereonGlonassChannel {
                    slot: *slot,
                    channel: *channel,
                })
                .collect();
            sat_ids.push(ids);
            observations.push(obs_rows);
            glonass_channels.push(channel_rows);
        }

        let c_rows = inner
            .iter()
            .enumerate()
            .map(|(idx, epoch)| {
                rinex_spp_solve_inputs_to_c_row(
                    &epoch.inputs,
                    &observations[idx],
                    &glonass_channels[idx],
                )
            })
            .collect();

        let sbas_grids = inner
            .iter()
            .map(|epoch| {
                let inner = epoch.inputs.sbas_iono.clone()?;
                Some(Box::new(crate::sbas::SidereonSbasIonoGrid { inner }))
            })
            .collect();

        Self {
            inner,
            c_rows,
            _observations: observations,
            _sat_ids: sat_ids,
            _glonass_channels: glonass_channels,
            sbas_grids,
        }
    }
}

fn default_rinex_spp_options() -> SidereonRinexSppOptions {
    let defaults = RinexSppOptions::new(
        RinexSignalPolicy::default_for(3.04).expect("3.04 is a supported RINEX version"),
    );
    let met = defaults.met;
    SidereonRinexSppOptions {
        ionosphere: defaults.corrections.ionosphere,
        troposphere: defaults.corrections.troposphere,
        initial_guess_enabled: false,
        initial_guess: [0.0; 4],
        pressure_hpa: met.pressure_hpa,
        temperature_k: met.temperature_k,
        relative_humidity: met.relative_humidity,
        robust_enabled: false,
        robust: default_robust_config(),
    }
}

unsafe fn rinex_spp_options_from_c(
    fn_name: &str,
    obs: &SidereonRinexObs,
    options: *const SidereonRinexSppOptions,
) -> Result<RinexSppOptions, SidereonStatus> {
    let out = RinexSppOptions::default_for(&obs.inner).map_err(|err| {
        set_last_error(format!("{fn_name}: {err}"));
        SidereonStatus::InvalidArgument
    })?;
    if options.is_null() {
        return Ok(out);
    }
    Ok(apply_rinex_spp_options(out, &*options))
}

fn apply_rinex_spp_options(
    mut out: RinexSppOptions,
    options: &SidereonRinexSppOptions,
) -> RinexSppOptions {
    out.corrections = Corrections {
        ionosphere: options.ionosphere,
        troposphere: options.troposphere,
    };
    out.qzss_clock = sidereon_core::positioning::QzssClock::default();
    out.troposphere_model = sidereon_core::positioning::TroposphereModel::default();
    if options.initial_guess_enabled {
        out.initial_guess = Some(options.initial_guess);
    }
    out.met = SurfaceMet {
        pressure_hpa: options.pressure_hpa,
        temperature_k: options.temperature_k,
        relative_humidity: options.relative_humidity,
    };
    if options.robust_enabled {
        out.robust = Some(
            RobustConfig::default()
                .with_huber_k(options.robust.huber_k)
                .with_scale_floor_m(options.robust.scale_floor_m)
                .with_max_outer(options.robust.max_outer)
                .with_outer_tol_m(options.robust.outer_tol_m),
        );
    }
    out
}

fn spp_model_options_to_c(
    qzss_clock: sidereon_core::positioning::QzssClock,
    troposphere_model: sidereon_core::positioning::TroposphereModel,
) -> SidereonSppModelOptions {
    use sidereon_core::positioning::{QzssClock, TroposphereModel};
    SidereonSppModelOptions {
        qzss_clock: match qzss_clock {
            QzssClock::Gps => SidereonQzssClock::Gps as u32,
            QzssClock::Separate => SidereonQzssClock::Separate as u32,
        },
        troposphere_model: match troposphere_model {
            TroposphereModel::Rtklib => SidereonTroposphereModel::Rtklib as u32,
            TroposphereModel::SaastamoinenNiell => {
                SidereonTroposphereModel::SaastamoinenNiell as u32
            }
        },
    }
}

/// The engine's default models of a solve.
pub(crate) fn default_spp_model_options() -> SidereonSppModelOptions {
    spp_model_options_to_c(
        sidereon_core::positioning::QzssClock::default(),
        sidereon_core::positioning::TroposphereModel::default(),
    )
}

fn rinex_spp_solve_inputs_to_c_row(
    inputs: &SolveInputs,
    observations: &[SidereonObservation],
    glonass_channels: &[SidereonGlonassChannel],
) -> SidereonSppInputsV2 {
    let robust = inputs.robust.unwrap_or_default();
    SidereonSppInputsV2 {
        base: SidereonSppInputs {
            observations: observations.as_ptr(),
            observation_count: observations.len(),
            t_rx_j2000_s: inputs.t_rx_j2000_s,
            t_rx_second_of_day_s: inputs.t_rx_second_of_day_s,
            day_of_year: inputs.day_of_year,
            initial_guess: inputs.initial_guess,
            ionosphere: inputs.corrections.ionosphere,
            troposphere: inputs.corrections.troposphere,
            klobuchar_alpha: inputs.klobuchar.alpha,
            klobuchar_beta: inputs.klobuchar.beta,
            pressure_hpa: inputs.met.pressure_hpa,
            temperature_k: inputs.met.temperature_k,
            relative_humidity: inputs.met.relative_humidity,
            with_geodetic: DEFAULT_WITH_GEODETIC,
            pseudorange_code: pseudorange_code_to_c(inputs.pseudorange_code),
        },
        beidou_klobuchar_enabled: inputs.beidou_klobuchar.is_some(),
        beidou_klobuchar_alpha: inputs
            .beidou_klobuchar
            .map(|coeffs| coeffs.alpha)
            .unwrap_or([0.0; 4]),
        beidou_klobuchar_beta: inputs
            .beidou_klobuchar
            .map(|coeffs| coeffs.beta)
            .unwrap_or([0.0; 4]),
        robust_enabled: inputs.robust.is_some(),
        robust: SidereonSppRobustConfig {
            huber_k: robust.huber_k,
            scale_floor_m: robust.scale_floor_m,
            max_outer: robust.max_outer,
            outer_tol_m: robust.outer_tol_m,
        },
        policy: default_solve_policy(),
        glonass_channels: glonass_channels.as_ptr(),
        glonass_channel_count: glonass_channels.len(),
    }
}

fn empty_rinex_spp_epoch() -> SidereonRinexSppEpoch {
    SidereonRinexSppEpoch {
        epoch_index: 0,
        epoch: SidereonCalendarEpoch {
            year: 0,
            month: 0,
            day: 0,
            hour: 0,
            minute: 0,
            second: 0.0,
        },
        observation_count: 0,
    }
}

fn rinex_spp_epoch_inputs_to_c(epoch: &RinexSppEpochInputs) -> SidereonRinexSppEpoch {
    SidereonRinexSppEpoch {
        epoch_index: epoch.epoch_index,
        epoch: rinex_epoch_time_to_c(epoch.epoch),
        observation_count: epoch.inputs.observations.len(),
    }
}

fn rinex_spp_epoch_solution_to_c(epoch: &RinexSppEpochSolution) -> SidereonRinexSppEpoch {
    let observation_count = epoch
        .solution
        .as_ref()
        .map(|solution| solution.metadata.used_count + solution.rejected_sats.len())
        .unwrap_or(0);
    SidereonRinexSppEpoch {
        epoch_index: epoch.epoch_index,
        epoch: rinex_epoch_time_to_c(epoch.epoch),
        observation_count,
    }
}

fn rinex_spp_input_at<'a>(
    fn_name: &str,
    inputs: &'a [RinexSppEpochInputs],
    index: usize,
) -> Result<&'a RinexSppEpochInputs, SidereonStatus> {
    inputs.get(index).ok_or_else(|| {
        set_last_error(format!(
            "{fn_name}: index {index} out of range ({} epochs)",
            inputs.len()
        ));
        SidereonStatus::InvalidArgument
    })
}

fn rinex_spp_solution_at<'a>(
    fn_name: &str,
    solutions: &'a [RinexSppEpochSolution],
    index: usize,
) -> Result<&'a RinexSppEpochSolution, SidereonStatus> {
    solutions.get(index).ok_or_else(|| {
        set_last_error(format!(
            "{fn_name}: index {index} out of range ({} results)",
            solutions.len()
        ));
        SidereonStatus::InvalidArgument
    })
}

fn map_rinex_spp_error(fn_name: &str, err: RinexSppError) -> SidereonStatus {
    set_last_error(format!("{fn_name}: {err}"));
    crate::engine_error::record_engine_error(
        crate::engine_error::SidereonEngineErrorFamily::RinexSpp,
        fn_name,
        crate::engine_error::rinex_spp_error_value(&err),
    );
    match &err {
        RinexSppError::Observation(CoreError::Ut1OutsideCoverage(_)) => {
            SidereonStatus::Ut1OutsideCoverage
        }
        RinexSppError::Observation(_)
        | RinexSppError::MissingApproxPosition
        | RinexSppError::MissingGalileoNequickCoefficients { .. }
        | RinexSppError::UndefinedReceiveTime { .. } => SidereonStatus::InvalidArgument,
        // `RinexSppError` is non-exhaustive: a failure a later engine adds
        // keeps the engine's text, variant name included, in the message.
        other => {
            set_last_error(format!("{fn_name}: {other} ({other:?})"));
            SidereonStatus::InvalidArgument
        }
    }
}

fn rejection_reason_to_c(
    reason: sidereon_core::positioning::RejectionReason,
) -> SidereonSppRejectionReason {
    match reason {
        sidereon_core::positioning::RejectionReason::NonFinitePseudorange => {
            SidereonSppRejectionReason::NonFinitePseudorange
        }
        sidereon_core::positioning::RejectionReason::NonPositivePseudorange => {
            SidereonSppRejectionReason::NonPositivePseudorange
        }
        sidereon_core::positioning::RejectionReason::NoEphemeris => {
            SidereonSppRejectionReason::NoEphemeris
        }
        sidereon_core::positioning::RejectionReason::LowElevation => {
            SidereonSppRejectionReason::LowElevation
        }
        sidereon_core::positioning::RejectionReason::SbasWithdrawn => {
            SidereonSppRejectionReason::SbasWithdrawn
        }
        sidereon_core::positioning::RejectionReason::SbasIonoUncovered => {
            SidereonSppRejectionReason::SbasIonoUncovered
        }
        sidereon_core::positioning::RejectionReason::IonosphereCarrierUnresolved => {
            SidereonSppRejectionReason::IonosphereCarrierUnresolved
        }
        sidereon_core::positioning::RejectionReason::SsrCorrectionExceedsLimit(_) => {
            SidereonSppRejectionReason::SsrCorrectionExceedsLimit
        }
    }
}

pub(super) fn rejected_sats_v2_to_c(
    values: &[sidereon_core::positioning::RejectedSat],
) -> Vec<SidereonSppRejectedSatV2> {
    values
        .iter()
        .map(|value| {
            let (reason, size) = match value.reason {
                sidereon_core::positioning::RejectionReason::SsrCorrectionExceedsLimit(size) => (
                    SidereonSppRejectionReason::SsrCorrectionExceedsLimit,
                    Some(size),
                ),
                other => (rejection_reason_to_c(other), None),
            };
            SidereonSppRejectedSatV2 {
                sat_id: satellite_token(value.satellite_id),
                reason,
                has_size: size.is_some(),
                orbit_m: size.map_or(0.0, |size| size.orbit_m),
                clock_m: size.map_or(0.0, |size| size.clock_m),
            }
        })
        .collect()
}

#[allow(clippy::too_many_arguments)]
unsafe fn solve_spp_with_doppler_common<E>(
    fn_name: &str,
    source: &E,
    inputs: *const SidereonSppInputsV2,
    doppler_observations: *const SidereonSppDopplerObservation,
    doppler_count: usize,
    out_solution: *mut *mut SidereonSppDopplerSolution,
    options: DopplerVelocityOptions,
) -> SidereonStatus
where
    E: EphemerisSource + ObservableEphemerisSource,
{
    let out_solution = c_try!(require_out(out_solution, fn_name, "out_solution"));
    *out_solution = ptr::null_mut();
    let inputs = c_try!(require_ref(inputs, fn_name, "inputs"));
    let policy = c_try!(crate::solve::solve_policy_from_c(fn_name, &inputs.policy));
    let glonass_channels = c_try!(glonass_channels_from_c(fn_name, inputs));
    let solve_inputs = c_try!(build_spp_solve_inputs(
        fn_name,
        &inputs.base,
        beidou_klobuchar_from_c(inputs),
        robust_config_from_c(inputs),
        glonass_channels,
    ));
    let doppler = c_try!(spp_doppler_observations_from_c(
        fn_name,
        doppler_observations,
        doppler_count
    ));
    write_doppler_solution(
        fn_name,
        source,
        &solve_inputs,
        &doppler,
        inputs.base.with_geodetic,
        options,
        policy,
        out_solution,
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) unsafe fn solve_spp_with_doppler_v3_common<E>(
    fn_name: &str,
    source: &E,
    arithmetic: NequickGArithmetic,
    inputs: *const SidereonSppInputsV3,
    doppler_observations: *const SidereonSppDopplerObservation,
    doppler_count: usize,
    out_solution: *mut *mut SidereonSppDopplerSolution,
    options: DopplerVelocityOptions,
) -> SidereonStatus
where
    E: EphemerisSource + ObservableEphemerisSource,
{
    let out_solution = c_try!(require_out(out_solution, fn_name, "out_solution"));
    *out_solution = ptr::null_mut();
    let inputs = c_try!(require_ref(inputs, fn_name, "inputs"));
    let policy = c_try!(crate::solve::solve_policy_from_c(
        fn_name,
        &inputs.base.policy
    ));
    let solve_inputs = c_try!(build_spp_solve_inputs_v3(fn_name, inputs));
    c_try!(reject_unused_nequick_g_arithmetic(
        fn_name,
        arithmetic,
        source,
        [&solve_inputs]
    ));
    let doppler = c_try!(spp_doppler_observations_from_c(
        fn_name,
        doppler_observations,
        doppler_count
    ));
    write_doppler_solution(
        fn_name,
        source,
        &solve_inputs,
        &doppler,
        inputs.base.base.with_geodetic,
        options,
        policy,
        out_solution,
    )
}

/// The position and Doppler solve of every C form. The limits and the coarse
/// search of the policy apply to the position.
#[allow(clippy::too_many_arguments)]
unsafe fn write_doppler_solution<E>(
    fn_name: &str,
    source: &E,
    solve_inputs: &SolveInputs,
    doppler: &[CoreDopplerObservation],
    with_geodetic: bool,
    options: DopplerVelocityOptions,
    policy: SolvePolicy,
    out_solution: *mut *mut SidereonSppDopplerSolution,
) -> SidereonStatus
where
    E: EphemerisSource + ObservableEphemerisSource,
{
    let solved = solve_with_doppler_velocity_with_policy(
        source,
        solve_inputs,
        doppler,
        with_geodetic,
        options,
        policy,
    );
    match solved {
        Ok(solution) => {
            let velocity_error_detail = solution.velocity_error.as_ref().map(|error| {
                spp_batch_row_error_from_facade(fn_name, sidereon::Error::Velocity(*error))
            });
            write_boxed_handle(
                out_solution,
                SidereonSppDopplerSolution {
                    receiver: solution.receiver,
                    velocity: solution.velocity,
                    velocity_error: solution.velocity_error,
                    velocity_error_detail,
                },
            );
            SidereonStatus::Ok
        }
        Err(SolvePolicyError::Solve(err)) => {
            set_last_error(format!("{fn_name}: {err}"));
            crate::engine_error::RecordEngineError::record_engine_error(fn_name, &err);
            status_or_ut1(&err, SidereonStatus::Solve)
        }
        Err(err) => {
            set_last_error(format!("{fn_name}: {err}"));
            crate::engine_error::RecordEngineError::record_engine_error(fn_name, &err);
            status_or_ut1(&err, SidereonStatus::Solve)
        }
    }
}

unsafe fn spp_doppler_observations_from_c(
    fn_name: &str,
    observations: *const SidereonSppDopplerObservation,
    count: usize,
) -> Result<Vec<CoreDopplerObservation>, SidereonStatus> {
    let raw = require_slice(observations, count, fn_name, "doppler_observations")?;
    let mut parsed = Vec::with_capacity(raw.len());
    for obs in raw {
        parsed.push(CoreDopplerObservation {
            satellite_id: parse_satellite_token(fn_name, obs.sat_id)?,
            doppler_hz: obs.doppler_hz,
            carrier_hz: obs.carrier_hz,
            sat_clock_drift_s_s: obs.sat_clock_drift_s_s,
        });
    }
    Ok(parsed)
}

fn spp_doppler_velocity_error_to_c(error: &VelocityError) -> SidereonSppDopplerVelocityErrorKind {
    match error {
        VelocityError::NoObservations => SidereonSppDopplerVelocityErrorKind::NoObservations,
        VelocityError::TooFewSatellites { .. } => {
            SidereonSppDopplerVelocityErrorKind::TooFewSatellites
        }
        VelocityError::SingularGeometry => SidereonSppDopplerVelocityErrorKind::SingularGeometry,
        VelocityError::DuplicateObservation { .. } => {
            SidereonSppDopplerVelocityErrorKind::DuplicateObservation
        }
        VelocityError::InvalidCarrier { .. } => SidereonSppDopplerVelocityErrorKind::InvalidCarrier,
        VelocityError::InvalidInput { .. } => SidereonSppDopplerVelocityErrorKind::InvalidInput,
        VelocityError::InvalidObservation { .. } => {
            SidereonSppDopplerVelocityErrorKind::InvalidObservation
        }
        VelocityError::InvalidReceiverState => {
            SidereonSppDopplerVelocityErrorKind::InvalidReceiverState
        }
    }
}

fn flatten_spp_mat3(matrix: [[f64; 3]; 3]) -> [f64; 9] {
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

fn solve_status_to_c(status: Status) -> SidereonSppSolveStatus {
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

fn empty_metadata() -> SidereonSppMetadata {
    SidereonSppMetadata {
        iterations: 0,
        converged: false,
        status: SidereonSppSolveStatus::MaxEvaluations,
        ionosphere_applied: false,
        troposphere_applied: false,
        outer_iterations: 0,
        has_final_robust_scale_m: false,
        final_robust_scale_m: 0.0,
        used_count: 0,
        system_count: 0,
        redundancy: 0,
        raim_checkable: false,
        geometry_quality: empty_geometry_quality(),
        ut1_degraded: SidereonUt1Degradation::None,
    }
}

/// Policy for RTKLIB's ordered leave-one-out fault exclusion in `sidereon_solve_rtklib`.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonRtklibFaultExclusion {
    /// Run the full solve alone.
    Off = 0,
    /// Run exclusion when the full solve fails.
    OnFailure = 1,
    /// Run exclusion even when the full solve succeeds.
    Always = 2,
}

/// Options for RTKLIB's single-frequency broadcast SPP estimator. Compare fields by value.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SidereonRtklibSppOptions {
    /// Inclusive elevation cutoff, radians.
    pub elevation_mask_rad: f64,
    /// Fault exclusion policy as SidereonRtklibFaultExclusion.
    pub fault_exclusion: u32,
}

/// Return the core default RTKLIB SPP options.
#[no_mangle]
pub extern "C" fn sidereon_rtklib_spp_options_default() -> SidereonRtklibSppOptions {
    let opts = sidereon_core::positioning::RtklibSppOptions::default();
    SidereonRtklibSppOptions {
        elevation_mask_rad: opts.elevation_mask_rad,
        fault_exclusion: match opts.fault_exclusion {
            sidereon_core::positioning::RtklibFaultExclusion::Off => {
                SidereonRtklibFaultExclusion::Off as u32
            }
            sidereon_core::positioning::RtklibFaultExclusion::OnFailure => {
                SidereonRtklibFaultExclusion::OnFailure as u32
            }
            sidereon_core::positioning::RtklibFaultExclusion::Always => {
                SidereonRtklibFaultExclusion::Always as u32
            }
            _ => SidereonRtklibFaultExclusion::Off as u32,
        },
    }
}

/// Inputs read by RTKLIB's single-frequency broadcast SPP estimator.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtklibSppInputs {
    /// Pointer to observation_count single-frequency pseudorange observations.
    pub observations: *const SidereonObservation,
    /// Number of observations pointed to by observations.
    pub observation_count: usize,
    /// Initial ECEF receiver position guess in metres `[x, y, z]`.
    pub initial_position_m: [f64; 3],
    /// Correct the ionosphere of every system with the GPS Klobuchar set.
    /// sidereon_rtklib_spp_inputs_init sets it; in a struct filled with zeros it is false.
    pub ionosphere: bool,
    /// Correct the troposphere with Saastamoinen and the standard atmosphere.
    /// sidereon_rtklib_spp_inputs_init sets it; in a struct filled with zeros it is false.
    pub troposphere: bool,
    /// Alpha coefficients of the GPS Klobuchar set. Eight zeros in alpha and beta state no
    /// set: the solve takes that of the navigation product at reception, and is refused
    /// where it has none. RTKLIB takes the set of sidereon_klobuchar_gps_2004_01_01 there.
    pub klobuchar_alpha: [f64; 4],
    /// GPS Klobuchar beta coefficients.
    pub klobuchar_beta: [f64; 4],
    /// Pseudorange code as SidereonPseudorangeCode (must be SingleFrequency).
    pub pseudorange_code: u32,
}

/// Summary fields of an RTKLIB single-frequency broadcast SPP solution.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtklibSppSummary {
    /// Receiver ECEF position in metres, after the last update.
    pub position_m: [f64; 3],
    /// GPS clock offset in seconds.
    pub gps_clock_s: f64,
    /// Inter-system clock offsets in seconds (GLONASS, Galileo, BeiDou, NavIC, QZSS).
    pub inter_system_clock_s: [f64; 5],
    /// Count of least-squares updates in the selected solve.
    pub iterations: usize,
    /// Reverse-order dot product of the pre-update whitened residuals.
    pub chi_square: f64,
    /// Single-clock dilution of precision at the last pre-update iterate.
    pub dop: SidereonDop,
    /// Whether fault exclusion dropped a satellite.
    pub has_excluded: bool,
    /// Excluded satellite token when has_excluded is true.
    pub excluded: SidereonSatelliteToken,
    /// Number of satellites retained at the last pre-update iterate.
    pub used_satellite_count: usize,
}

/// Owned RTKLIB single-frequency broadcast SPP solution. Create with
/// `sidereon_solve_rtklib` and release with `sidereon_rtklib_spp_solution_free`.
pub struct SidereonRtklibSppSolution {
    inner: sidereon_core::positioning::RtklibSppSolution,
}

fn rtklib_fault_exclusion_from_c(
    fn_name: &str,
    code: u32,
) -> Result<sidereon_core::positioning::RtklibFaultExclusion, SidereonStatus> {
    match code {
        x if x == SidereonRtklibFaultExclusion::Off as u32 => {
            Ok(sidereon_core::positioning::RtklibFaultExclusion::Off)
        }
        x if x == SidereonRtklibFaultExclusion::OnFailure as u32 => {
            Ok(sidereon_core::positioning::RtklibFaultExclusion::OnFailure)
        }
        x if x == SidereonRtklibFaultExclusion::Always as u32 => {
            Ok(sidereon_core::positioning::RtklibFaultExclusion::Always)
        }
        other => {
            set_last_error(format!("{fn_name}: invalid fault_exclusion {other}"));
            Err(SidereonStatus::InvalidArgument)
        }
    }
}

fn rtklib_spp_error_value(error: sidereon_core::positioning::RtklibSppError) -> serde_json::Value {
    use sidereon_core::positioning::RtklibSppError as E;
    let kind = match error {
        E::InvalidInput => "invalid_input",
        E::Singular => "singular",
        E::IterationLimit => "iteration_limit",
        E::Gdop => "gdop",
        E::MissingGroupDelay => "missing_group_delay",
        _ => "unknown",
    };
    json!({"kind": kind, "fields": {}})
}

fn map_rtklib_spp_error(
    operation: &str,
    error: sidereon_core::positioning::RtklibSppError,
) -> SidereonStatus {
    let status = match error {
        sidereon_core::positioning::RtklibSppError::InvalidInput
        | sidereon_core::positioning::RtklibSppError::MissingGroupDelay => {
            SidereonStatus::InvalidArgument
        }
        _ => SidereonStatus::Solve,
    };
    crate::engine_error::record_engine_error(
        SidereonEngineErrorFamily::RtklibSpp,
        operation,
        rtklib_spp_error_value(error),
    );
    set_last_error(format!("{operation}: {error}"));
    status
}

/// Solve a single-frequency broadcast epoch with RTKLIB's iterative normal equations.
///
/// Pass NULL for `options` to use the core default options.
///
/// The solve takes no SBAS grid. For a row that was assembled over an SBAS-corrected source,
/// which has a grid and no coefficients, it takes the GPS set of the navigation product.
///
/// Safety: source is a live handle; inputs points to a readable
/// SidereonRtklibSppInputs; options is NULL or readable; out_solution points to
/// disjoint writable handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_rtklib(
    source: *const SidereonBroadcastEphemeris,
    inputs: *const SidereonRtklibSppInputs,
    receive_epoch: SidereonRtklibEpoch,
    options: *const SidereonRtklibSppOptions,
    out_solution: *mut *mut SidereonRtklibSppSolution,
) -> SidereonStatus {
    const OP: &str = "sidereon_solve_rtklib";
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_solution = c_try!(require_out(out_solution, OP, "out_solution"));
        c_try!(reject_output_overlaps_handle(
            OP,
            out_solution,
            "out_solution",
            source,
            "source"
        ));
        c_try!(reject_output_overlaps_handle(
            OP,
            out_solution,
            "out_solution",
            inputs,
            "inputs"
        ));
        c_try!(reject_output_overlaps_handle(
            OP,
            out_solution,
            "out_solution",
            options,
            "options"
        ));
        *out_solution = ptr::null_mut();
        let source = c_try!(require_ref(source, OP, "source"));
        let inputs = c_try!(require_ref(inputs, OP, "inputs"));
        let receive_epoch = c_try!(crate::time::rtklib_epoch_from_c(
            OP,
            "receive_epoch",
            receive_epoch
        ));
        let core_options = match options.as_ref() {
            Some(opt) => {
                let mut value = sidereon_core::positioning::RtklibSppOptions::default();
                value.elevation_mask_rad = opt.elevation_mask_rad;
                value.fault_exclusion =
                    c_try!(rtklib_fault_exclusion_from_c(OP, opt.fault_exclusion));
                value
            }
            None => sidereon_core::positioning::RtklibSppOptions::default(),
        };
        let raw_observations = c_try!(require_slice(
            inputs.observations,
            inputs.observation_count,
            OP,
            "observations"
        ));
        c_try!(validate_element_count::<Observation>(
            OP,
            "observation_count",
            raw_observations.len()
        ));
        let mut observations = Vec::with_capacity(raw_observations.len());
        for obs in raw_observations {
            let satellite_id = c_try!(parse_satellite_token(OP, obs.sat_id));
            observations.push(Observation {
                satellite_id,
                pseudorange_m: obs.pseudorange_m,
            });
        }
        let pseudorange_code = c_try!(pseudorange_code_from_c(OP, inputs.pseudorange_code));
        let core_inputs = SolveInputs {
            observations,
            t_rx_j2000_s: 0.0,
            t_rx_second_of_day_s: 0.0,
            day_of_year: 1.0,
            initial_guess: [
                inputs.initial_position_m[0],
                inputs.initial_position_m[1],
                inputs.initial_position_m[2],
                0.0,
            ],
            corrections: Corrections {
                ionosphere: inputs.ionosphere,
                troposphere: inputs.troposphere,
            },
            klobuchar: KlobucharCoeffs {
                alpha: inputs.klobuchar_alpha,
                beta: inputs.klobuchar_beta,
            },
            beidou_klobuchar: None,
            galileo_nequick: None,
            sbas_iono: None,
            glonass_channels: BTreeMap::new(),
            met: SurfaceMet::default(),
            pseudorange_code,
            robust: None,
            qzss_clock: sidereon_core::positioning::QzssClock::Gps,
            troposphere_model: sidereon_core::positioning::TroposphereModel::Rtklib,
        };
        match sidereon_core::positioning::solve_rtklib(
            &source.inner,
            &core_inputs,
            receive_epoch,
            core_options,
        ) {
            Ok(inner) => {
                write_boxed_handle(out_solution, SidereonRtklibSppSolution { inner });
                SidereonStatus::Ok
            }
            Err(err) => map_rtklib_spp_error(OP, err),
        }
    })
}

/// Release an RTKLIB SPP solution handle. Passing NULL is a no-op.
///
/// Safety: solution is NULL or a live handle from `sidereon_solve_rtklib`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtklib_spp_solution_free(
    solution: *mut SidereonRtklibSppSolution,
) {
    ffi_boundary("sidereon_rtklib_spp_solution_free", (), || {
        free_boxed(solution)
    });
}

/// Read scalar summary fields from an RTKLIB SPP solution.
///
/// Safety: solution is a live handle and out_summary points to disjoint writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtklib_spp_solution_summary(
    solution: *const SidereonRtklibSppSolution,
    out_summary: *mut SidereonRtklibSppSummary,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtklib_spp_solution_summary";
    clear_outputs!([out_summary], [solution]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_summary, OP, "out_summary"));
        c_try!(reject_output_overlaps_handle(
            OP,
            out,
            "out_summary",
            solution,
            "solution"
        ));
        let solution = c_try!(require_ref(solution, OP, "solution"));
        let inner = &solution.inner;
        *out = SidereonRtklibSppSummary {
            position_m: inner.position_m,
            gps_clock_s: inner.gps_clock_s,
            inter_system_clock_s: inner.inter_system_clock_s,
            iterations: inner.iterations,
            chi_square: inner.chi_square,
            dop: dop_to_c(inner.dop.clone()),
            has_excluded: inner.excluded.is_some(),
            excluded: inner
                .excluded
                .map(satellite_token)
                .unwrap_or_else(|| satellite_token_from_text("")),
            used_satellite_count: inner.used_satellites.len(),
        };
        SidereonStatus::Ok
    })
}

/// Copy retained satellite tokens from an RTKLIB SPP solution in observation order.
/// Uses the variable-length output contract.
///
/// Safety: solution is live; out points to capacity SidereonSatelliteToken entries
/// or is NULL when capacity is 0; all outputs are writable and disjoint.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtklib_spp_solution_used_satellites(
    solution: *const SidereonRtklibSppSolution,
    out: *mut SidereonSatelliteToken,
    capacity: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtklib_spp_solution_used_satellites";
    clear_outputs!([out_written, out_required; out => capacity], [solution]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_handle_copy_counts(
            OP,
            out,
            capacity,
            out_written,
            out_required,
            solution,
            "solution"
        ));
        let solution = c_try!(require_ref(solution, OP, "solution"));
        let tokens: Vec<SidereonSatelliteToken> = solution
            .inner
            .used_satellites
            .iter()
            .copied()
            .map(satellite_token)
            .collect();
        c_try!(copy_prefix_to_c(
            OP,
            "out",
            &tokens,
            out,
            capacity,
            out_written,
            out_required
        ));
        SidereonStatus::Ok
    })
}

/// Copy unweighted pseudorange residuals in metres from an RTKLIB SPP solution.
/// Uses the variable-length output contract.
///
/// Safety: solution is live; out points to capacity doubles or is NULL when
/// capacity is 0; all outputs are writable and disjoint.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtklib_spp_solution_residuals_m(
    solution: *const SidereonRtklibSppSolution,
    out: *mut f64,
    capacity: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtklib_spp_solution_residuals_m";
    clear_outputs!([out_written, out_required; out => capacity], [solution]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_handle_copy_counts(
            OP,
            out,
            capacity,
            out_written,
            out_required,
            solution,
            "solution"
        ));
        let solution = c_try!(require_ref(solution, OP, "solution"));
        c_try!(copy_prefix_to_c(
            OP,
            "out",
            &solution.inner.residuals_m,
            out,
            capacity,
            out_written,
            out_required
        ));
        SidereonStatus::Ok
    })
}

/// Copy pseudorange variances in square metres from an RTKLIB SPP solution.
/// Uses the variable-length output contract.
///
/// Safety: solution is live; out points to capacity doubles or is NULL when
/// capacity is 0; all outputs are writable and disjoint.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtklib_spp_solution_variances_m2(
    solution: *const SidereonRtklibSppSolution,
    out: *mut f64,
    capacity: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtklib_spp_solution_variances_m2";
    clear_outputs!([out_written, out_required; out => capacity], [solution]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_handle_copy_counts(
            OP,
            out,
            capacity,
            out_written,
            out_required,
            solution,
            "solution"
        ));
        let solution = c_try!(require_ref(solution, OP, "solution"));
        c_try!(copy_prefix_to_c(
            OP,
            "out",
            &solution.inner.variances_m2,
            out,
            capacity,
            out_written,
            out_required
        ));
        SidereonStatus::Ok
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::mem::MaybeUninit;
    use std::path::PathBuf;

    #[test]
    fn rtklib_spp_error_maps_all_variants_with_status_and_payload() {
        use sidereon_core::positioning::RtklibSppError as E;
        let cases = [
            (
                E::InvalidInput,
                SidereonStatus::InvalidArgument,
                "invalid_input",
            ),
            (E::Singular, SidereonStatus::Solve, "singular"),
            (E::IterationLimit, SidereonStatus::Solve, "iteration_limit"),
            (E::Gdop, SidereonStatus::Solve, "gdop"),
            (
                E::MissingGroupDelay,
                SidereonStatus::InvalidArgument,
                "missing_group_delay",
            ),
        ];
        for (err, expected_status, expected_kind) in cases {
            assert_eq!(
                rtklib_spp_error_value(err),
                json!({"kind": expected_kind, "fields": {}})
            );
            let status = map_rtklib_spp_error("sidereon_solve_rtklib", err);
            assert_eq!(status, expected_status);
        }
    }

    #[test]
    fn rinex_spp_epoch_error_retains_policy_family_and_typed_payload() {
        let error = sidereon_core::positioning::SolvePolicyError::NoCoarseSolution;
        let retained = rinex_spp_row_error(&error);
        assert_eq!(retained.family, SidereonEngineErrorFamily::SppPolicy);
        let value: serde_json::Value =
            serde_json::from_str(&retained.payload).expect("valid retained row JSON");
        assert_eq!(value["schema_version"], 1);
        assert_eq!(value["family"], "spp_policy");
        assert_eq!(
            value["operation"],
            "sidereon_rinex_spp_solution_error_payload"
        );
        assert_eq!(value["error"]["kind"], "no_coarse_solution");

        let nested = sidereon_core::positioning::SolvePolicyError::Solve(
            sidereon_core::positioning::SppError::TooFewSatellites {
                used: 2,
                required: 4,
            },
        );
        let retained = rinex_spp_row_error(&nested);
        assert_eq!(retained.family, SidereonEngineErrorFamily::Spp);
        let value: serde_json::Value =
            serde_json::from_str(&retained.payload).expect("valid nested row JSON");
        assert_eq!(value["family"], "spp");
        assert_eq!(value["error"]["kind"], "too_few_satellites");
        assert_eq!(value["error"]["fields"]["used"], 2);
        assert_eq!(value["error"]["fields"]["required"], 4);
    }

    #[test]
    fn rinex_spp_epoch_error_accessors_report_and_copy_row_owned_payload() {
        let handle = SidereonRinexSppSolutions {
            inner: vec![RinexSppEpochSolution {
                epoch_index: 0,
                epoch: sidereon_core::rinex::observations::ObsEpochTime {
                    year: 2024,
                    month: 1,
                    day: 1,
                    hour: 0,
                    minute: 0,
                    second: 0.0,
                },
                solution: Err(sidereon_core::positioning::SolvePolicyError::NoCoarseSolution),
            }],
        };
        let mut info = SidereonEngineErrorInfo {
            family: SidereonEngineErrorFamily::None,
            payload_len: 0,
        };
        unsafe {
            assert_eq!(
                sidereon_rinex_spp_solution_error_info(&handle, 0, &mut info),
                SidereonStatus::Ok
            );
            assert_eq!(info.family, SidereonEngineErrorFamily::SppPolicy);
            assert!(info.payload_len > 0);
            let mut written = usize::MAX;
            let mut required = 0;
            assert_eq!(
                sidereon_rinex_spp_solution_error_payload(
                    &handle,
                    0,
                    ptr::null_mut(),
                    0,
                    &mut written,
                    &mut required,
                ),
                SidereonStatus::Ok
            );
            assert_eq!(written, 0);
            assert_eq!(required, info.payload_len);
            let mut payload = vec![0u8; required];
            assert_eq!(
                sidereon_rinex_spp_solution_error_payload(
                    &handle,
                    0,
                    payload.as_mut_ptr(),
                    payload.len(),
                    &mut written,
                    &mut required,
                ),
                SidereonStatus::Ok
            );
            assert_eq!(written, payload.len());
            let value: serde_json::Value =
                serde_json::from_slice(&payload).expect("valid row payload");
            assert_eq!(value["error"]["kind"], "no_coarse_solution");
        }
    }

    const T_RX_J2000_S: f64 = 646_272_000.0;
    const T_RX_SOD_S: f64 = 43_200.0;
    const DAY_OF_YEAR: f64 = 176.5;
    const RECEIVER: [f64; 3] = [4_500_000.0, 500_000.0, 4_500_000.0];
    const RECEIVER_VELOCITY: [f64; 3] = [12.0, -7.0, 3.0];
    const CLOCK_BIAS_M: f64 = 8.0;
    const CLOCK_DRIFT_S_S: f64 = 1.0e-9;

    #[test]
    fn rejected_satellite_v2_retains_size_payload_and_variable_buffer_values() {
        let (converted, legacy_reason) = {
            let rejected = [sidereon_core::positioning::RejectedSat {
                satellite_id: GnssSatelliteId {
                    system: GnssSystem::Gps,
                    prn: 7,
                },
                reason: sidereon_core::positioning::RejectionReason::SsrCorrectionExceedsLimit(
                    sidereon_core::ssr::SsrCorrectionSize {
                        orbit_m: 130.25,
                        clock_m: -55.5,
                    },
                ),
            }];
            (
                rejected_sats_v2_to_c(&rejected),
                rejection_reason_to_c(rejected[0].reason),
            )
        };
        assert_eq!(converted.len(), 1);
        assert_eq!(
            legacy_reason,
            SidereonSppRejectionReason::SsrCorrectionExceedsLimit
        );
        assert_eq!(
            converted[0].reason,
            SidereonSppRejectionReason::SsrCorrectionExceedsLimit
        );
        assert!(converted[0].has_size);
        assert_eq!(converted[0].orbit_m, 130.25);
        assert_eq!(converted[0].clock_m, -55.5);

        let mut output = [SidereonSppRejectedSatV2 {
            sat_id: satellite_token(GnssSatelliteId {
                system: GnssSystem::Gps,
                prn: 1,
            }),
            reason: SidereonSppRejectionReason::NoEphemeris,
            has_size: false,
            orbit_m: 9.0,
            clock_m: 9.0,
        }];
        let mut written = 0;
        let mut required = 0;
        unsafe {
            copy_prefix_to_c(
                "test",
                "out",
                &converted,
                ptr::null_mut(),
                0,
                &mut written,
                &mut required,
            )
        }
        .unwrap();
        assert_eq!((written, required), (0, 1));
        unsafe {
            copy_prefix_to_c(
                "test",
                "out",
                &converted,
                output.as_mut_ptr(),
                output.len(),
                &mut written,
                &mut required,
            )
        }
        .unwrap();
        assert_eq!((written, required), (1, 1));
        assert_eq!(output[0].sat_id.bytes, converted[0].sat_id.bytes);
        assert_eq!(output[0].orbit_m.to_bits(), 130.25f64.to_bits());
        assert_eq!(output[0].clock_m.to_bits(), (-55.5f64).to_bits());
    }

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
            .take(8)
            .collect()
    }

    fn pseudorange(sp3: &Sp3, sat: GnssSatelliteId) -> f64 {
        let obs = observables_predict(sp3, sat, RECEIVER, T_RX_J2000_S, PredictOptions::default())
            .expect("predict pseudorange");
        obs.geometric_range_m - sidereon_core::constants::C_M_S * obs.sat_clock_s.unwrap_or(0.0)
            + CLOCK_BIAS_M
    }

    fn doppler(sp3: &Sp3, sat: GnssSatelliteId) -> f64 {
        let obs = observables_predict(sp3, sat, RECEIVER, T_RX_J2000_S, PredictOptions::default())
            .expect("predict Doppler");
        let receiver_projection = obs.los_unit[0] * RECEIVER_VELOCITY[0]
            + obs.los_unit[1] * RECEIVER_VELOCITY[1]
            + obs.los_unit[2] * RECEIVER_VELOCITY[2];
        let range_rate = obs.range_rate_m_s - receiver_projection
            + sidereon_core::constants::C_M_S * CLOCK_DRIFT_S_S;
        sidereon_core::velocity::range_rate_to_doppler(
            range_rate,
            sidereon_core::constants::F_L1_HZ,
        )
        .expect("range-rate to Doppler")
    }

    fn core_inputs(
        sp3: &Sp3,
        sats: &[GnssSatelliteId],
    ) -> (SolveInputs, Vec<CoreDopplerObservation>) {
        let observations = sats
            .iter()
            .copied()
            .map(|sat| Observation {
                satellite_id: sat,
                pseudorange_m: pseudorange(sp3, sat),
            })
            .collect::<Vec<_>>();
        let doppler_observations = sats
            .iter()
            .copied()
            .map(|sat| CoreDopplerObservation {
                satellite_id: sat,
                doppler_hz: doppler(sp3, sat),
                carrier_hz: sidereon_core::constants::F_L1_HZ,
                sat_clock_drift_s_s: 0.0,
            })
            .collect::<Vec<_>>();
        (
            SolveInputs {
                observations,
                t_rx_j2000_s: T_RX_J2000_S,
                t_rx_second_of_day_s: T_RX_SOD_S,
                day_of_year: DAY_OF_YEAR,
                initial_guess: [
                    RECEIVER[0] + 25.0,
                    RECEIVER[1] - 20.0,
                    RECEIVER[2] + 15.0,
                    0.0,
                ],
                corrections: Corrections::NONE,
                klobuchar: KlobucharCoeffs {
                    alpha: [0.0; 4],
                    beta: [0.0; 4],
                },
                beidou_klobuchar: None,
                galileo_nequick: None,
                sbas_iono: None,
                glonass_channels: BTreeMap::new(),
                met: SurfaceMet::default(),
                robust: None,
                pseudorange_code: sidereon_core::positioning::PseudorangeCode::SingleFrequency,
                troposphere_model: sidereon_core::positioning::TroposphereModel::Rtklib,
                qzss_clock: sidereon_core::positioning::QzssClock::Gps,
            },
            doppler_observations,
        )
    }

    fn c_inputs(
        inputs: &SolveInputs,
        doppler_observations: &[CoreDopplerObservation],
        tokens: &[CString],
    ) -> (
        Vec<SidereonObservation>,
        Vec<SidereonSppDopplerObservation>,
        SidereonSppInputsV2,
    ) {
        let observations = inputs
            .observations
            .iter()
            .zip(tokens)
            .map(|(obs, token)| SidereonObservation {
                sat_id: token.as_ptr(),
                pseudorange_m: obs.pseudorange_m,
            })
            .collect::<Vec<_>>();
        let c_doppler = doppler_observations
            .iter()
            .zip(tokens)
            .map(|(obs, token)| SidereonSppDopplerObservation {
                sat_id: token.as_ptr(),
                doppler_hz: obs.doppler_hz,
                carrier_hz: obs.carrier_hz,
                sat_clock_drift_s_s: obs.sat_clock_drift_s_s,
            })
            .collect::<Vec<_>>();

        let mut c_inputs = MaybeUninit::<SidereonSppInputsV2>::uninit();
        let status = unsafe { sidereon_spp_inputs_v2_init(c_inputs.as_mut_ptr()) };
        assert_eq!(status, SidereonStatus::Ok);
        let mut c_inputs = unsafe { c_inputs.assume_init() };
        c_inputs.base = SidereonSppInputs {
            observations: observations.as_ptr(),
            observation_count: observations.len(),
            t_rx_j2000_s: inputs.t_rx_j2000_s,
            t_rx_second_of_day_s: inputs.t_rx_second_of_day_s,
            day_of_year: inputs.day_of_year,
            initial_guess: inputs.initial_guess,
            ionosphere: false,
            troposphere: false,
            klobuchar_alpha: [0.0; 4],
            klobuchar_beta: [0.0; 4],
            pressure_hpa: SurfaceMet::default().pressure_hpa,
            temperature_k: SurfaceMet::default().temperature_k,
            relative_humidity: SurfaceMet::default().relative_humidity,
            with_geodetic: true,
            pseudorange_code: SidereonPseudorangeCode::SingleFrequency as u32,
        };
        (observations, c_doppler, c_inputs)
    }

    fn assert_same_bits(got: f64, want: f64) {
        assert_eq!(got.to_bits(), want.to_bits(), "got {got:e}, want {want:e}");
    }

    fn assert_engine_error_snapshot_eq(
        expected: &(crate::engine_error::SidereonEngineErrorInfo, String),
    ) {
        let actual = crate::engine_error::snapshot_engine_error_for_test()
            .expect("engine error snapshot remains populated");
        assert_eq!(actual.0.family, expected.0.family);
        assert_eq!(actual.0.payload_len, expected.0.payload_len);
        assert_eq!(actual.1, expected.1);
    }

    #[test]
    fn rinex_spp_mapper_retains_both_typed_error_variants() {
        crate::engine_error::clear_engine_error();
        assert_eq!(
            map_rinex_spp_error(
                "sidereon_spp_inputs_from_rinex_obs",
                RinexSppError::MissingApproxPosition,
            ),
            SidereonStatus::InvalidArgument
        );
        let (info, payload) = crate::engine_error::snapshot_engine_error_for_test()
            .expect("missing approximate position is typed");
        assert_eq!(info.family, SidereonEngineErrorFamily::RinexSpp);
        let value: serde_json::Value = serde_json::from_str(&payload).expect("JSON payload");
        assert_eq!(value["operation"], "sidereon_spp_inputs_from_rinex_obs");
        assert_eq!(value["error"]["kind"], "missing_approx_position");
        assert_eq!(value["error"]["fields"], serde_json::json!({}));

        crate::engine_error::clear_engine_error();
        assert_eq!(
            map_rinex_spp_error(
                "sidereon_solve_spp_from_rinex_obs",
                RinexSppError::Observation(sidereon_core::Error::InvalidInput(
                    "bad epoch value".into(),
                )),
            ),
            SidereonStatus::InvalidArgument
        );
        let (info, payload) = crate::engine_error::snapshot_engine_error_for_test()
            .expect("observation cause is typed");
        assert_eq!(info.family, SidereonEngineErrorFamily::RinexSpp);
        let value: serde_json::Value = serde_json::from_str(&payload).expect("JSON payload");
        assert_eq!(value["operation"], "sidereon_solve_spp_from_rinex_obs");
        assert_eq!(value["error"]["kind"], "observation");
        assert_eq!(value["error"]["fields"]["cause"]["kind"], "invalid_input");
        assert_eq!(
            value["error"]["fields"]["cause"]["fields"]["message"],
            "bad epoch value"
        );

        let operation = "sidereon_solve_spp_from_rinex_obs";
        assert_eq!(
            map_rinex_spp_error(
                operation,
                RinexSppError::Observation(sidereon_core::Error::Ut1OutsideCoverage(
                    sidereon_core::astro::time::DegradeReason::AfterCoverage,
                )),
            ),
            SidereonStatus::Ut1OutsideCoverage
        );
        let (info, payload) =
            crate::engine_error::snapshot_engine_error_for_test().expect("UT1 typed detail");
        assert_eq!(info.family, SidereonEngineErrorFamily::RinexSpp);
        let value: serde_json::Value = serde_json::from_str(&payload).expect("JSON payload");
        assert_eq!(value["error"]["kind"], "observation");
        assert_eq!(
            value["error"]["fields"]["cause"]["kind"],
            "ut1_outside_coverage"
        );
        assert_eq!(
            value["error"]["fields"]["cause"]["fields"]["reason"],
            "after_coverage"
        );
        let mut legacy = vec![0 as std::os::raw::c_char; 256];
        let needed =
            unsafe { crate::sidereon_last_error_message(legacy.as_mut_ptr(), legacy.len()) };
        assert!(needed > 0);
        let legacy = unsafe { CStr::from_ptr(legacy.as_ptr()) }
            .to_str()
            .expect("legacy UTF-8");
        assert_eq!(
            legacy,
            "sidereon_solve_spp_from_rinex_obs: RINEX SPP observation assembly failed: UT1 outside the table: instant follows the UT1 table coverage"
        );
        crate::engine_error::clear_engine_error();

        let undefined = RinexSppError::UndefinedReceiveTime {
            epoch_index: 1,
            observation_scale: TimeScale::Utc,
            target_scale: TimeScale::Gpst,
        };
        assert_eq!(
            map_rinex_spp_error("sidereon_spp_inputs_from_rinex_obs_v2", undefined),
            SidereonStatus::InvalidArgument
        );
        let (info, payload) = crate::engine_error::snapshot_engine_error_for_test()
            .expect("undefined receive time is typed");
        assert_eq!(info.family, SidereonEngineErrorFamily::RinexSpp);
        let value: serde_json::Value = serde_json::from_str(&payload).expect("JSON payload");
        assert_eq!(value["operation"], "sidereon_spp_inputs_from_rinex_obs_v2");
        assert_eq!(value["error"]["kind"], "undefined_receive_time");
        assert_eq!(
            value["error"]["fields"],
            serde_json::json!({
                "epoch_index": 1,
                "observation_scale": "UTC",
                "target_scale": "GPST",
            })
        );
        crate::engine_error::clear_engine_error();
    }

    #[test]
    fn rinex_spp_undefined_receive_time_matches_core_error() {
        let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/obs/ESBC00DNK_R_20201770000_01D_30S_MO_trim.rnx");
        let source = fs::read_to_string(fixture).expect("read RINEX OBS fixture");
        let mut mutated = String::with_capacity(source.len());
        let mut changed_header = false;
        let mut changed_epoch = false;
        for line in source.lines() {
            if line.contains("TIME OF FIRST OBS") {
                let updated = line.replacen("GPS", "UTC", 1);
                assert_ne!(updated, line, "replace GPS time system with UTC");
                mutated.push_str(&updated);
                changed_header = true;
            } else if !changed_epoch && line.starts_with("> 2020 ") {
                mutated.push_str(&line.replacen("> 2020 ", "> 1959 ", 1));
                changed_epoch = true;
            } else {
                mutated.push_str(line);
            }
            mutated.push('\n');
        }
        assert!(changed_header && changed_epoch);
        let obs = SidereonRinexObs {
            inner: RinexObs::parse(&mutated).expect("parse pre-1960 UTC observation file"),
        };

        let nav_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/nav/ESBC00DNK_R_20201770000_01D_MN.rnx");
        let nav = fs::read(nav_path).expect("read broadcast NAV fixture");
        let mut broadcast = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_broadcast_ephemeris_parse_nav(nav.as_ptr(), nav.len(), &mut broadcast)
            },
            SidereonStatus::Ok
        );
        let nav_ref = unsafe { &*broadcast };
        let core_opts = RinexSppOptions::default_for(&obs.inner).expect("default options");
        let core_err =
            sidereon::spp_inputs_from_rinex_obs(&obs.inner, nav_ref.inner.as_ref(), &core_opts)
                .expect_err("core refuses pre-1960 UTC receive time");
        let expected_error_json = crate::engine_error::rinex_spp_error_value(&core_err);
        assert_eq!(expected_error_json["kind"], "undefined_receive_time");
        assert_eq!(expected_error_json["fields"]["epoch_index"], 0);
        assert_eq!(expected_error_json["fields"]["observation_scale"], "UTC");
        assert_eq!(expected_error_json["fields"]["target_scale"], "GPST");

        let mut assembled = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_spp_inputs_from_rinex_obs_v2(&obs, broadcast, ptr::null(), &mut assembled)
            },
            SidereonStatus::InvalidArgument
        );
        assert!(assembled.is_null());
        let (info, payload) = crate::engine_error::snapshot_engine_error_for_test()
            .expect("v2 assembly retains typed undefined_receive_time");
        assert_eq!(info.family, SidereonEngineErrorFamily::RinexSpp);
        let value: serde_json::Value = serde_json::from_str(&payload).expect("JSON payload");
        assert_eq!(value["operation"], "sidereon_spp_inputs_from_rinex_obs_v2");
        assert_eq!(value["error"], expected_error_json);

        let mut solutions = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_solve_spp_from_rinex_obs_v2(
                    broadcast,
                    &obs,
                    ptr::null(),
                    false,
                    ptr::null(),
                    &mut solutions,
                )
            },
            SidereonStatus::InvalidArgument
        );
        assert!(solutions.is_null());
        let (info, payload) = crate::engine_error::snapshot_engine_error_for_test()
            .expect("v2 solve retains typed undefined_receive_time");
        assert_eq!(info.family, SidereonEngineErrorFamily::RinexSpp);
        let value: serde_json::Value = serde_json::from_str(&payload).expect("JSON payload");
        assert_eq!(value["operation"], "sidereon_solve_spp_from_rinex_obs_v2");
        assert_eq!(value["error"], expected_error_json);

        crate::engine_error::clear_engine_error();
        unsafe { sidereon_broadcast_ephemeris_free(broadcast) };
    }

    #[test]
    fn rinex_spp_missing_position_records_real_producer_error() {
        let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/obs/ESBC00DNK_R_20201770000_01D_30S_MO_trim.rnx");
        let source = fs::read_to_string(fixture).expect("read RINEX OBS fixture");
        let mut removed = 0;
        let mutated = source
            .lines()
            .filter(|line| {
                let is_approx = line.contains("APPROX POSITION XYZ");
                removed += usize::from(is_approx);
                !is_approx
            })
            .collect::<Vec<_>>()
            .join("\n");
        assert_eq!(removed, 1, "mutate only the fixture's approximate position");
        let obs = SidereonRinexObs {
            inner: RinexObs::parse(&mutated).expect("mutated observation file remains parseable"),
        };
        assert!(obs.inner.header().approx_position_m.is_none());

        let nav_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/nav/ESBC00DNK_R_20201770000_01D_MN.rnx");
        let nav = fs::read(nav_path).expect("read broadcast NAV fixture");
        let mut broadcast = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_broadcast_ephemeris_parse_nav(nav.as_ptr(), nav.len(), &mut broadcast)
            },
            SidereonStatus::Ok
        );
        assert!(!broadcast.is_null());

        let mut assembled = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_spp_inputs_from_rinex_obs(&obs, broadcast, ptr::null(), &mut assembled)
            },
            SidereonStatus::InvalidArgument
        );
        assert!(assembled.is_null());
        let (info, payload) = crate::engine_error::snapshot_engine_error_for_test()
            .expect("public producer retained its typed failure");
        assert_eq!(info.family, SidereonEngineErrorFamily::RinexSpp);
        let value: serde_json::Value = serde_json::from_str(&payload).expect("JSON payload");
        assert_eq!(value["operation"], "sidereon_spp_inputs_from_rinex_obs");
        assert_eq!(value["error"]["kind"], "missing_approx_position");
        assert_eq!(value["error"]["fields"], serde_json::json!({}));

        let mut assembled_with_models = ptr::null_mut();
        crate::engine_error::clear_engine_error();
        assert_eq!(
            unsafe {
                sidereon_spp_inputs_from_rinex_obs_with_models(
                    &obs,
                    broadcast,
                    ptr::null(),
                    ptr::null(),
                    &mut assembled_with_models,
                )
            },
            SidereonStatus::InvalidArgument
        );
        assert!(assembled_with_models.is_null());
        let (_, model_payload) = crate::engine_error::snapshot_engine_error_for_test()
            .expect("model route records missing position");
        let model_json: serde_json::Value = serde_json::from_str(&model_payload).expect("JSON");
        assert_eq!(
            model_json["operation"],
            "sidereon_spp_inputs_from_rinex_obs_with_models"
        );
        assert_eq!(model_json["error"]["kind"], "missing_approx_position");

        let mut solutions = ptr::null_mut();
        crate::engine_error::clear_engine_error();
        assert_eq!(
            unsafe {
                sidereon_solve_spp_from_rinex_obs(
                    broadcast,
                    &obs,
                    ptr::null(),
                    true,
                    ptr::null(),
                    &mut solutions,
                )
            },
            SidereonStatus::InvalidArgument
        );
        assert!(solutions.is_null());
        let (_, solve_payload) = crate::engine_error::snapshot_engine_error_for_test()
            .expect("solve route records missing position");
        let solve_json: serde_json::Value = serde_json::from_str(&solve_payload).expect("JSON");
        assert_eq!(solve_json["operation"], "sidereon_solve_spp_from_rinex_obs");
        assert_eq!(solve_json["error"]["kind"], "missing_approx_position");

        let mut solutions_with_models = ptr::null_mut();
        crate::engine_error::clear_engine_error();
        assert_eq!(
            unsafe {
                sidereon_solve_spp_from_rinex_obs_with_models(
                    broadcast,
                    &obs,
                    ptr::null(),
                    ptr::null(),
                    true,
                    ptr::null(),
                    &mut solutions_with_models,
                )
            },
            SidereonStatus::InvalidArgument
        );
        assert!(solutions_with_models.is_null());
        let (_, solve_models_payload) = crate::engine_error::snapshot_engine_error_for_test()
            .expect("model solve route records missing position");
        let solve_models_json: serde_json::Value =
            serde_json::from_str(&solve_models_payload).expect("JSON");
        assert_eq!(
            solve_models_json["operation"],
            "sidereon_solve_spp_from_rinex_obs_with_models"
        );
        assert_eq!(
            solve_models_json["error"]["kind"],
            "missing_approx_position"
        );

        assert_eq!(
            unsafe {
                sidereon_spp_inputs_from_rinex_obs(
                    ptr::null(),
                    broadcast,
                    ptr::null(),
                    &mut assembled,
                )
            },
            SidereonStatus::NullPointer
        );
        assert!(assembled.is_null());
        assert!(crate::engine_error::snapshot_engine_error_for_test().is_none());

        crate::engine_error::clear_engine_error();
        assert_eq!(
            unsafe {
                sidereon_spp_inputs_from_rinex_obs(&obs, broadcast, ptr::null(), &mut assembled)
            },
            SidereonStatus::InvalidArgument
        );
        assert!(crate::engine_error::snapshot_engine_error_for_test().is_some());
        let valid_obs = SidereonRinexObs {
            inner: RinexObs::parse(&source).expect("original observation fixture parses"),
        };
        assert_eq!(
            unsafe {
                sidereon_spp_inputs_from_rinex_obs(
                    &valid_obs,
                    broadcast,
                    ptr::null(),
                    &mut assembled,
                )
            },
            SidereonStatus::Ok
        );
        assert!(!assembled.is_null());
        assert!(crate::engine_error::snapshot_engine_error_for_test().is_none());

        crate::engine_error::clear_engine_error();
        assert_eq!(
            unsafe {
                sidereon_spp_inputs_from_rinex_obs(
                    &obs,
                    broadcast,
                    ptr::null(),
                    &mut assembled_with_models,
                )
            },
            SidereonStatus::InvalidArgument
        );
        let retained = crate::engine_error::snapshot_engine_error_for_test()
            .expect("live input reader retention seed");
        let mut count = usize::MAX;
        assert_eq!(
            unsafe { sidereon_rinex_spp_inputs_count(assembled, &mut count) },
            SidereonStatus::Ok
        );
        assert!(count > 0);
        let mut epoch = MaybeUninit::<SidereonRinexSppEpoch>::uninit();
        assert_eq!(
            unsafe { sidereon_rinex_spp_inputs_epoch(assembled, 0, epoch.as_mut_ptr()) },
            SidereonStatus::Ok
        );
        let epoch = unsafe { epoch.assume_init() };
        assert!(epoch.observation_count > 0);
        let mut row_inputs = MaybeUninit::<SidereonSppInputsV2>::uninit();
        assert_eq!(
            unsafe {
                sidereon_rinex_spp_inputs_epoch_inputs(assembled, 0, row_inputs.as_mut_ptr())
            },
            SidereonStatus::Ok
        );
        let row_inputs = unsafe { row_inputs.assume_init() };
        assert!(row_inputs.base.observation_count > 0);
        assert_engine_error_snapshot_eq(&retained);
        unsafe { sidereon_rinex_spp_inputs_free(assembled) };
        assert_engine_error_snapshot_eq(&retained);

        let mut valid_assembled_with_models = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_spp_inputs_from_rinex_obs_with_models(
                    &valid_obs,
                    broadcast,
                    ptr::null(),
                    ptr::null(),
                    &mut valid_assembled_with_models,
                )
            },
            SidereonStatus::Ok
        );
        assert!(!valid_assembled_with_models.is_null());
        assert!(crate::engine_error::snapshot_engine_error_for_test().is_none());
        unsafe { sidereon_rinex_spp_inputs_free(valid_assembled_with_models) };

        let mut refusal_seed = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_spp_inputs_from_rinex_obs(&obs, broadcast, ptr::null(), &mut refusal_seed)
            },
            SidereonStatus::InvalidArgument
        );
        assert!(crate::engine_error::snapshot_engine_error_for_test().is_some());
        let mut valid_solutions = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_solve_spp_from_rinex_obs(
                    broadcast,
                    &valid_obs,
                    ptr::null(),
                    true,
                    ptr::null(),
                    &mut valid_solutions,
                )
            },
            SidereonStatus::Ok
        );
        assert!(!valid_solutions.is_null());
        assert!(crate::engine_error::snapshot_engine_error_for_test().is_none());
        unsafe { sidereon_rinex_spp_solutions_free(valid_solutions) };

        assert_eq!(
            unsafe {
                sidereon_spp_inputs_from_rinex_obs(&obs, broadcast, ptr::null(), &mut refusal_seed)
            },
            SidereonStatus::InvalidArgument
        );
        assert!(crate::engine_error::snapshot_engine_error_for_test().is_some());
        let mut valid_solutions_with_models = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_solve_spp_from_rinex_obs_with_models(
                    broadcast,
                    &valid_obs,
                    ptr::null(),
                    ptr::null(),
                    true,
                    ptr::null(),
                    &mut valid_solutions_with_models,
                )
            },
            SidereonStatus::Ok
        );
        assert!(!valid_solutions_with_models.is_null());
        assert!(crate::engine_error::snapshot_engine_error_for_test().is_none());
        unsafe { sidereon_rinex_spp_solutions_free(valid_solutions_with_models) };
        unsafe { sidereon_broadcast_ephemeris_free(broadcast) };
    }

    #[test]
    fn rinex_spp_real_event_timeline_error_retains_nested_core_cause() {
        let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/obs/ESBC00DNK_R_20201770000_01D_30S_MO_trim.rnx");
        let source = fs::read_to_string(fixture).expect("read RINEX OBS fixture");
        let approx = source
            .lines()
            .find(|line| line.contains("APPROX POSITION XYZ"))
            .expect("fixture approximate position")
            .to_string();
        let last_epoch = source
            .lines()
            .rev()
            .find(|line| line.starts_with('>'))
            .expect("fixture epoch");
        let mut epoch_fields = last_epoch
            .split_whitespace()
            .map(str::to_owned)
            .collect::<Vec<_>>();
        assert_eq!(epoch_fields.first().map(String::as_str), Some(">"));
        assert!(epoch_fields.len() >= 9);
        epoch_fields[7] = "3".to_string();
        epoch_fields[8] = "1".to_string();
        let event_line = epoch_fields.join(" ");
        let event_input = format!("{}\n{}\n{}", source.trim_end(), event_line, approx);
        assert!(event_input.contains(&format!("\n{event_line}\n{approx}")));

        // Parsing accepts the valid fixture-derived event. Replacing its owned
        // header record afterward mirrors the core's post-parse timeline guard.
        let mut parsed = RinexObs::parse(&event_input).expect("fixture plus valid event parses");
        let last = parsed.epochs.last_mut().expect("event epoch");
        assert_eq!(last.flag, 3);
        assert_eq!(last.special_records, vec![approx.clone()]);
        let mut malformed = approx.clone();
        malformed.replace_range(..60, &format!("{:<60}", "not a position"));
        assert_ne!(malformed, approx);
        last.special_records[0] = malformed.clone();
        assert!(parsed.header_timeline().is_err());
        let obs = SidereonRinexObs { inner: parsed };

        let nav_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/nav/ESBC00DNK_R_20201770000_01D_MN.rnx");
        let nav = fs::read(nav_path).expect("read broadcast NAV fixture");
        let mut broadcast = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_broadcast_ephemeris_parse_nav(nav.as_ptr(), nav.len(), &mut broadcast)
            },
            SidereonStatus::Ok
        );
        let mut assembled = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_spp_inputs_from_rinex_obs(&obs, broadcast, ptr::null(), &mut assembled)
            },
            SidereonStatus::InvalidArgument
        );
        assert!(assembled.is_null());
        let (info, payload) = crate::engine_error::snapshot_engine_error_for_test()
            .expect("event timeline failure is typed");
        assert_eq!(info.family, SidereonEngineErrorFamily::RinexSpp);
        let value: serde_json::Value = serde_json::from_str(&payload).expect("JSON");
        assert_eq!(value["operation"], "sidereon_spp_inputs_from_rinex_obs");
        assert_eq!(value["error"]["kind"], "observation");
        assert_eq!(value["error"]["fields"]["cause"]["kind"], "parse");
        let message = value["error"]["fields"]["cause"]["fields"]["message"]
            .as_str()
            .expect("parse cause message");
        assert!(message.contains("event records"), "{message}");
        assert!(message.contains("not a position"), "{message}");

        let mut solutions = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_solve_spp_from_rinex_obs(
                    broadcast,
                    &obs,
                    ptr::null(),
                    true,
                    ptr::null(),
                    &mut solutions,
                )
            },
            SidereonStatus::InvalidArgument
        );
        assert!(solutions.is_null());
        let (solve_info, solve_payload) = crate::engine_error::snapshot_engine_error_for_test()
            .expect("event timeline solve failure is typed");
        assert_eq!(solve_info.family, SidereonEngineErrorFamily::RinexSpp);
        assert_eq!(solve_info.payload_len, solve_payload.len());
        let solve_value: serde_json::Value = serde_json::from_str(&solve_payload).expect("JSON");
        assert_eq!(
            solve_value["operation"],
            "sidereon_solve_spp_from_rinex_obs"
        );
        assert_eq!(solve_value["error"]["kind"], "observation");
        assert_eq!(solve_value["error"]["fields"]["cause"]["kind"], "parse");
        let solve_message = solve_value["error"]["fields"]["cause"]["fields"]["message"]
            .as_str()
            .expect("solve parse cause message");
        assert_eq!(solve_message, message);
        assert!(solve_message.contains("event records"), "{solve_message}");
        assert!(solve_message.contains("not a position"), "{solve_message}");
        unsafe { sidereon_broadcast_ephemeris_free(broadcast) };
        crate::engine_error::clear_engine_error();
    }

    #[test]
    fn spp_doppler_solution_surfaces_receiver_drift_and_covariance() {
        let sp3 = fixture_sp3();
        let sats = visible_gps(&sp3);
        assert!(sats.len() >= 4);
        let (inputs, doppler_observations) = core_inputs(&sp3, &sats);
        let expected = core_solve_with_doppler_velocity(&sp3, &inputs, &doppler_observations, true)
            .expect("core combined solve");
        assert!(expected.velocity.is_some());
        assert!(expected.receiver.rx_clock_drift_s_s.is_some());

        let tokens = sats
            .iter()
            .map(|sat| CString::new(sat.to_string()).expect("sat token"))
            .collect::<Vec<_>>();
        let (observations, c_doppler, c_inputs) = c_inputs(&inputs, &doppler_observations, &tokens);
        let sp3_handle = SidereonSp3::new(sp3);
        let mut solution = ptr::null_mut();
        let status = unsafe {
            sidereon_solve_spp_with_doppler_velocity(
                &sp3_handle,
                &c_inputs,
                c_doppler.as_ptr(),
                c_doppler.len(),
                &mut solution,
            )
        };
        assert_eq!(status, SidereonStatus::Ok);
        assert!(!solution.is_null());
        drop(observations);

        let mut has_velocity = false;
        let status =
            unsafe { sidereon_spp_doppler_solution_has_velocity(solution, &mut has_velocity) };
        assert_eq!(status, SidereonStatus::Ok);
        assert_eq!(has_velocity, expected.velocity.is_some());

        let mut velocity_error = SidereonSppDopplerVelocityErrorKind::InvalidInput;
        let status = unsafe {
            sidereon_spp_doppler_solution_velocity_error_kind(solution, &mut velocity_error)
        };
        assert_eq!(status, SidereonStatus::Ok);
        assert_eq!(velocity_error, SidereonSppDopplerVelocityErrorKind::None);
        let mut error_info = SidereonEngineErrorInfo {
            family: SidereonEngineErrorFamily::Spp,
            payload_len: 99,
        };
        assert_eq!(
            unsafe { sidereon_spp_doppler_solution_velocity_error_info(solution, &mut error_info) },
            SidereonStatus::Ok
        );
        assert_eq!(error_info.family, SidereonEngineErrorFamily::None);
        assert_eq!(error_info.payload_len, 0);
        let mut error_written = 99;
        let mut error_required = 99;
        assert_eq!(
            unsafe {
                sidereon_spp_doppler_solution_velocity_error_payload(
                    solution,
                    ptr::null_mut(),
                    0,
                    &mut error_written,
                    &mut error_required,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!((error_written, error_required), (0, 0));

        let mut receiver = ptr::null_mut();
        let status = unsafe { sidereon_spp_doppler_solution_receiver(solution, &mut receiver) };
        assert_eq!(status, SidereonStatus::Ok);
        assert!(!receiver.is_null());

        let mut validation = MaybeUninit::<SidereonSolutionValidationOptions>::uninit();
        assert_eq!(
            unsafe { sidereon_solution_validation_options_init(validation.as_mut_ptr()) },
            SidereonStatus::Ok
        );
        let mut validation = unsafe { validation.assume_init() };
        validation.min_plausible_radius_m = 1.0e99;
        validation.max_plausible_radius_m = 1.0e100;
        assert_eq!(
            unsafe { sidereon_validate_receiver_solution(receiver, &validation) },
            SidereonStatus::InvalidArgument
        );
        let (validation_info, validation_payload) =
            crate::engine_error::snapshot_engine_error_for_test()
                .expect("validation detail retained");
        assert_eq!(
            validation_info.family,
            SidereonEngineErrorFamily::SolutionValidation
        );
        let validation_json: serde_json::Value =
            serde_json::from_str(&validation_payload).expect("valid JSON");
        assert_eq!(
            validation_json["operation"],
            "sidereon_validate_receiver_solution"
        );
        let radius = expected
            .receiver
            .position
            .as_array()
            .iter()
            .map(|component| component * component)
            .sum::<f64>()
            .sqrt();
        assert_eq!(validation_json["error"]["kind"], "implausible_position");
        assert_eq!(
            validation_json["error"]["fields"]["radius_m"]["decimal"],
            radius.to_string()
        );
        assert_eq!(
            validation_json["error"]["fields"]["radius_m"]["bits_hex"],
            format!("{:016x}", radius.to_bits())
        );
        validation.min_plausible_radius_m = 1.0;
        validation.max_plausible_radius_m = 1.0e8;
        assert_eq!(
            unsafe { sidereon_validate_receiver_solution(receiver, &validation) },
            SidereonStatus::Ok
        );
        assert!(crate::engine_error::snapshot_engine_error_for_test().is_none());

        let mut position = [0.0; 3];
        let status = unsafe { sidereon_spp_solution_position(receiver, position.as_mut_ptr(), 3) };
        assert_eq!(status, SidereonStatus::Ok);
        for (got, want) in position.iter().zip(expected.receiver.position.as_array()) {
            assert_same_bits(*got, want);
        }

        let mut drift_present = false;
        let mut drift = 0.0;
        let status = unsafe {
            sidereon_spp_solution_rx_clock_drift_s_s(receiver, &mut drift_present, &mut drift)
        };
        assert_eq!(status, SidereonStatus::Ok);
        assert!(drift_present);
        assert_same_bits(
            drift,
            expected.receiver.rx_clock_drift_s_s.expect("clock drift"),
        );

        let mut covariance = [0.0; 9];
        let status = unsafe {
            sidereon_spp_solution_position_covariance_ecef_m2(receiver, covariance.as_mut_ptr(), 9)
        };
        assert_eq!(status, SidereonStatus::Ok);
        for (got, want) in covariance.iter().zip(flatten_spp_mat3(
            expected.receiver.position_covariance.ecef_m2,
        )) {
            assert_same_bits(*got, want);
        }

        let mut velocity = ptr::null_mut();
        let status = unsafe { sidereon_spp_doppler_solution_velocity(solution, &mut velocity) };
        assert_eq!(status, SidereonStatus::Ok);
        assert!(!velocity.is_null());

        let mut velocity_xyz = [0.0; 3];
        let status =
            unsafe { sidereon_velocity_solution_velocity(velocity, velocity_xyz.as_mut_ptr(), 3) };
        assert_eq!(status, SidereonStatus::Ok);
        let expected_velocity = expected.velocity.as_ref().expect("velocity");
        for (got, want) in velocity_xyz.iter().zip(expected_velocity.velocity_m_s) {
            assert_same_bits(*got, want);
        }

        unsafe {
            sidereon_velocity_solution_free(velocity);
            sidereon_spp_solution_free(receiver);
            sidereon_spp_doppler_solution_free(solution);
        }
    }

    #[test]
    fn spp_doppler_retains_typed_velocity_error_payload_on_owned_handle() {
        let sp3 = fixture_sp3();
        let sats = visible_gps(&sp3);
        assert!(sats.len() >= 4);
        let (inputs, doppler_observations) = core_inputs(&sp3, &sats);
        let expected =
            core_solve_with_doppler_velocity(&sp3, &inputs, &doppler_observations[..1], true)
                .expect("position solve keeps underdetermined Doppler as owned velocity error");
        assert!(expected.velocity.is_none());
        assert!(expected.velocity_error.is_some());

        let tokens = sats
            .iter()
            .map(|sat| CString::new(sat.to_string()).expect("sat token"))
            .collect::<Vec<_>>();
        let (_observations, c_doppler, c_inputs) =
            c_inputs(&inputs, &doppler_observations, &tokens);
        let sp3_handle = SidereonSp3::new(sp3);
        let mut solution = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_solve_spp_with_doppler_velocity(
                    &sp3_handle,
                    &c_inputs,
                    c_doppler.as_ptr(),
                    1,
                    &mut solution,
                )
            },
            SidereonStatus::Ok
        );
        assert!(!solution.is_null());
        // `c_inputs.base.observations` borrows this vector for the C calls below.

        let mut info = SidereonEngineErrorInfo {
            family: SidereonEngineErrorFamily::None,
            payload_len: 0,
        };
        assert_eq!(
            unsafe { sidereon_spp_doppler_solution_velocity_error_info(solution, &mut info) },
            SidereonStatus::Ok
        );
        assert_eq!(info.family, SidereonEngineErrorFamily::Facade);
        assert!(info.payload_len > 0);
        let mut velocity_kind = SidereonSppDopplerVelocityErrorKind::None;
        assert_eq!(
            unsafe {
                sidereon_spp_doppler_solution_velocity_error_kind(solution, &mut velocity_kind)
            },
            SidereonStatus::Ok
        );
        assert_eq!(
            velocity_kind,
            spp_doppler_velocity_error_to_c(
                expected.velocity_error.as_ref().expect("expected error")
            )
        );

        let mut written = usize::MAX;
        let mut required = 0;
        assert_eq!(
            unsafe {
                sidereon_spp_doppler_solution_velocity_error_payload(
                    solution,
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
        let mut short = vec![0xa5; required.saturating_sub(1)];
        assert_eq!(
            unsafe {
                sidereon_spp_doppler_solution_velocity_error_payload(
                    solution,
                    short.as_mut_ptr(),
                    short.len(),
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::InvalidArgument
        );
        assert_eq!(written, 0);
        assert!(short.iter().all(|byte| *byte == 0xa5));

        let mut payload = vec![0; required];
        assert_eq!(
            unsafe {
                sidereon_spp_doppler_solution_velocity_error_payload(
                    solution,
                    payload.as_mut_ptr(),
                    payload.len(),
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(written, payload.len());
        assert_eq!(info.payload_len, written);
        let original = payload.clone();
        let json: serde_json::Value = serde_json::from_slice(&payload).expect("payload JSON");
        assert_eq!(json["schema_version"], 1);
        assert_eq!(json["family"], "facade");
        assert_eq!(
            json["operation"],
            "sidereon_solve_spp_with_doppler_velocity"
        );
        assert_eq!(json["error"]["kind"], "velocity");
        let expected_error = expected
            .velocity_error
            .as_ref()
            .expect("core velocity error");
        assert_eq!(
            json["error"]["fields"]["cause"],
            crate::engine_error::velocity_error_value(expected_error)
        );
        let (used, required_satellites) = match expected_error {
            VelocityError::TooFewSatellites { used, required } => (*used, *required),
            other => panic!("expected selected-row velocity refusal, got {other:?}"),
        };
        assert!(used < required_satellites);
        assert_eq!(
            json["error"]["fields"]["cause"]["kind"],
            "too_few_satellites"
        );
        assert_eq!(json["error"]["fields"]["cause"]["fields"]["used"], used);
        assert_eq!(
            json["error"]["fields"]["cause"]["fields"]["required"],
            required_satellites
        );

        let mut succeeding_solution = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_solve_spp_with_doppler_velocity(
                    &sp3_handle,
                    &c_inputs,
                    c_doppler.as_ptr(),
                    c_doppler.len(),
                    &mut succeeding_solution,
                )
            },
            SidereonStatus::Ok
        );
        assert!(!succeeding_solution.is_null());
        unsafe { sidereon_spp_doppler_solution_free(succeeding_solution) };

        // The owned handle remains the source of its full JSON bytes after a
        // later successful producer has cleared/replaced generic TLS state.
        let mut reread_info = SidereonEngineErrorInfo {
            family: SidereonEngineErrorFamily::None,
            payload_len: 0,
        };
        assert_eq!(
            unsafe {
                sidereon_spp_doppler_solution_velocity_error_info(solution, &mut reread_info)
            },
            SidereonStatus::Ok
        );
        assert_eq!(reread_info.family, info.family);
        assert_eq!(reread_info.payload_len, original.len());
        let mut reread = vec![0; reread_info.payload_len];
        assert_eq!(
            unsafe {
                sidereon_spp_doppler_solution_velocity_error_payload(
                    solution,
                    reread.as_mut_ptr(),
                    reread.len(),
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(reread, original);

        // Seed independent TLS with a genuine public core SPP refusal while the
        // owned velocity-error handle stays live.
        let mut empty_inputs = inputs.clone();
        empty_inputs.observations.clear();
        let expected_spp_error =
            core_solve_with_doppler_velocity(&sp3_handle.inner, &empty_inputs, &[], true)
                .expect_err("empty receiver observation set must refuse");
        let mut invalid_c_inputs = c_inputs;
        invalid_c_inputs.base.observations = ptr::null();
        invalid_c_inputs.base.observation_count = 0;
        let mut failed_solution = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_solve_spp_with_doppler_velocity(
                    &sp3_handle,
                    &invalid_c_inputs,
                    ptr::null(),
                    0,
                    &mut failed_solution,
                )
            },
            SidereonStatus::Solve
        );
        assert!(failed_solution.is_null());
        let retained_tls = crate::engine_error::snapshot_engine_error_for_test()
            .expect("genuine SPP producer refusal seeds TLS");
        assert_eq!(retained_tls.0.family, SidereonEngineErrorFamily::Spp);
        assert_eq!(retained_tls.0.payload_len, retained_tls.1.len());
        let tls_json: serde_json::Value = serde_json::from_str(&retained_tls.1).expect("JSON");
        assert_eq!(
            tls_json["operation"],
            "sidereon_solve_spp_with_doppler_velocity"
        );
        assert_eq!(tls_json["family"], "spp");
        assert_eq!(
            tls_json["error"],
            crate::engine_error::spp_error_value(&expected_spp_error)
        );

        let mut retained_info = SidereonEngineErrorInfo {
            family: SidereonEngineErrorFamily::None,
            payload_len: 0,
        };
        assert_eq!(
            unsafe {
                sidereon_spp_doppler_solution_velocity_error_info(solution, &mut retained_info)
            },
            SidereonStatus::Ok
        );
        assert_eq!(retained_info.family, info.family);
        assert_eq!(retained_info.payload_len, info.payload_len);
        assert_engine_error_snapshot_eq(&retained_tls);
        let mut retained_payload = vec![0; retained_info.payload_len];
        assert_eq!(
            unsafe {
                sidereon_spp_doppler_solution_velocity_error_payload(
                    solution,
                    retained_payload.as_mut_ptr(),
                    retained_payload.len(),
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(retained_payload, original);
        assert_engine_error_snapshot_eq(&retained_tls);

        let mut null_info = SidereonEngineErrorInfo {
            family: SidereonEngineErrorFamily::Spp,
            payload_len: usize::MAX,
        };
        assert_eq!(
            unsafe {
                sidereon_spp_doppler_solution_velocity_error_info(ptr::null(), &mut null_info)
            },
            SidereonStatus::NullPointer
        );
        assert_eq!(null_info.family, SidereonEngineErrorFamily::None);
        assert_eq!(null_info.payload_len, 0);
        assert_engine_error_snapshot_eq(&retained_tls);
        written = usize::MAX;
        required = usize::MAX;
        assert_eq!(
            unsafe {
                sidereon_spp_doppler_solution_velocity_error_payload(
                    ptr::null(),
                    ptr::null_mut(),
                    0,
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::NullPointer
        );
        assert_eq!((written, required), (0, 0));
        assert_engine_error_snapshot_eq(&retained_tls);

        // Reader failure on a short output buffer is non-destructive and keeps
        // the complete independent producer error in generic TLS.
        let mut short_for_retention = vec![0x5a; original.len() - 1];
        assert_eq!(
            unsafe {
                sidereon_spp_doppler_solution_velocity_error_payload(
                    solution,
                    short_for_retention.as_mut_ptr(),
                    short_for_retention.len(),
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::InvalidArgument
        );
        assert_eq!(written, 0);
        assert_eq!(required, original.len());
        assert!(short_for_retention.iter().all(|byte| *byte == 0x5a));
        assert_engine_error_snapshot_eq(&retained_tls);
        unsafe { sidereon_spp_doppler_solution_free(solution) };
        assert_engine_error_snapshot_eq(&retained_tls);
        assert_eq!(payload, original);
    }

    #[test]
    fn both_combined_producers_record_real_spp_refusals_and_reset_on_success() {
        let sp3 = fixture_sp3();
        let mut empty_v2 = MaybeUninit::<SidereonSppInputsV2>::uninit();
        assert_eq!(
            unsafe { sidereon_spp_inputs_v2_init(empty_v2.as_mut_ptr()) },
            SidereonStatus::Ok
        );
        let mut empty_v2 = unsafe { empty_v2.assume_init() };
        empty_v2.base.observations = ptr::null();
        empty_v2.base.observation_count = 0;
        let empty_inputs = unsafe {
            build_spp_solve_inputs_with_models("test_empty_combined_inputs", &empty_v2, ptr::null())
        }
        .expect("initialized empty inputs parse");
        let expected_sp3 = core_solve_with_doppler_velocity(&sp3, &empty_inputs, &[], true)
            .expect_err("real SP3 producer has no usable observations");

        let nav_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/nav/ESBC00DNK_R_20201770000_01D_MN.rnx");
        let nav = fs::read(nav_path).expect("read broadcast NAV fixture");
        let mut broadcast = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_broadcast_ephemeris_parse_nav(nav.as_ptr(), nav.len(), &mut broadcast)
            },
            SidereonStatus::Ok
        );
        let expected_broadcast = core_solve_with_doppler_velocity(
            unsafe { (*broadcast).inner.as_ref() },
            &empty_inputs,
            &[],
            true,
        )
        .expect_err("real broadcast producer has no usable observations");

        let sp3_handle = SidereonSp3::new(sp3);
        let mut failed = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_solve_spp_with_doppler_velocity(
                    &sp3_handle,
                    &empty_v2,
                    ptr::null(),
                    0,
                    &mut failed,
                )
            },
            SidereonStatus::Solve
        );
        assert!(failed.is_null());
        let (sp3_info, sp3_payload) = crate::engine_error::snapshot_engine_error_for_test()
            .expect("SP3 combined producer records SppError");
        assert_eq!(sp3_info.family, SidereonEngineErrorFamily::Spp);
        let sp3_json: serde_json::Value = serde_json::from_str(&sp3_payload).expect("JSON");
        assert_eq!(
            sp3_json["operation"],
            "sidereon_solve_spp_with_doppler_velocity"
        );
        assert_eq!(
            sp3_json["error"],
            crate::engine_error::spp_error_value(&expected_sp3)
        );

        let mut failed_broadcast = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_solve_broadcast_with_doppler_velocity(
                    broadcast,
                    &empty_v2,
                    ptr::null(),
                    0,
                    &mut failed_broadcast,
                )
            },
            SidereonStatus::Solve
        );
        assert!(failed_broadcast.is_null());
        let (broadcast_info, broadcast_payload) =
            crate::engine_error::snapshot_engine_error_for_test()
                .expect("broadcast combined producer records SppError");
        assert_eq!(broadcast_info.family, SidereonEngineErrorFamily::Spp);
        let broadcast_json: serde_json::Value =
            serde_json::from_str(&broadcast_payload).expect("JSON");
        assert_eq!(
            broadcast_json["operation"],
            "sidereon_solve_broadcast_with_doppler_velocity"
        );
        assert_eq!(
            broadcast_json["error"],
            crate::engine_error::spp_error_value(&expected_broadcast)
        );

        let mut early_output = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_solve_spp_with_doppler_velocity(
                    ptr::null(),
                    &empty_v2,
                    ptr::null(),
                    0,
                    &mut early_output,
                )
            },
            SidereonStatus::NullPointer
        );
        assert!(crate::engine_error::snapshot_engine_error_for_test().is_none());
        let mut seed_broadcast = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_solve_broadcast_with_doppler_velocity(
                    broadcast,
                    &empty_v2,
                    ptr::null(),
                    0,
                    &mut seed_broadcast,
                )
            },
            SidereonStatus::Solve
        );
        assert!(seed_broadcast.is_null());
        let (seed_info, seed_payload) = crate::engine_error::snapshot_engine_error_for_test()
            .expect("broadcast refusal populates TLS before early-null reset");
        assert_eq!(seed_info.family, SidereonEngineErrorFamily::Spp);
        assert_eq!(seed_info.payload_len, seed_payload.len());
        assert_eq!(
            unsafe {
                sidereon_solve_broadcast_with_doppler_velocity(
                    ptr::null(),
                    &empty_v2,
                    ptr::null(),
                    0,
                    &mut early_output,
                )
            },
            SidereonStatus::NullPointer
        );
        assert!(crate::engine_error::snapshot_engine_error_for_test().is_none());

        let sats = visible_gps(&sp3_handle.inner);
        assert!(sats.len() >= 4);
        let (inputs, doppler_observations) = core_inputs(&sp3_handle.inner, &sats);
        let tokens = sats
            .iter()
            .map(|sat| CString::new(sat.to_string()).expect("sat token"))
            .collect::<Vec<_>>();
        let (observations, c_doppler, c_inputs) = c_inputs(&inputs, &doppler_observations, &tokens);
        let mut reset_seed = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_solve_spp_with_doppler_velocity(
                    &sp3_handle,
                    &empty_v2,
                    ptr::null(),
                    0,
                    &mut reset_seed,
                )
            },
            SidereonStatus::Solve
        );
        assert!(crate::engine_error::snapshot_engine_error_for_test().is_some());
        let mut sp3_success = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_solve_spp_with_doppler_velocity(
                    &sp3_handle,
                    &c_inputs,
                    c_doppler.as_ptr(),
                    c_doppler.len(),
                    &mut sp3_success,
                )
            },
            SidereonStatus::Ok
        );
        assert!(!sp3_success.is_null());
        assert!(crate::engine_error::snapshot_engine_error_for_test().is_none());
        unsafe { sidereon_spp_doppler_solution_free(sp3_success) };
        drop(observations);

        let obs_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/obs/ESBC00DNK_R_20201770000_01D_30S_MO_trim.rnx");
        let obs_text = fs::read_to_string(obs_path).expect("read matching OBS fixture");
        let obs = SidereonRinexObs {
            inner: RinexObs::parse(&obs_text).expect("parse matching OBS fixture"),
        };
        let mut assembled = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_spp_inputs_from_rinex_obs(&obs, broadcast, ptr::null(), &mut assembled)
            },
            SidereonStatus::Ok
        );
        let mut row = MaybeUninit::<SidereonSppInputsV2>::uninit();
        assert_eq!(
            unsafe { sidereon_rinex_spp_inputs_epoch_inputs(assembled, 0, row.as_mut_ptr()) },
            SidereonStatus::Ok
        );
        let row = unsafe { row.assume_init() };
        assert!(row.base.observation_count >= 4);
        let first = unsafe { &*row.base.observations };
        let doppler = [SidereonSppDopplerObservation {
            sat_id: first.sat_id,
            doppler_hz: 0.0,
            carrier_hz: sidereon_core::constants::F_L1_HZ,
            sat_clock_drift_s_s: 0.0,
        }];
        assert_eq!(
            unsafe {
                sidereon_solve_broadcast_with_doppler_velocity(
                    broadcast,
                    &empty_v2,
                    ptr::null(),
                    0,
                    &mut failed_broadcast,
                )
            },
            SidereonStatus::Solve
        );
        assert!(crate::engine_error::snapshot_engine_error_for_test().is_some());
        let mut broadcast_success = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_solve_broadcast_with_doppler_velocity(
                    broadcast,
                    &row,
                    doppler.as_ptr(),
                    doppler.len(),
                    &mut broadcast_success,
                )
            },
            SidereonStatus::Ok
        );
        assert!(!broadcast_success.is_null());
        assert!(crate::engine_error::snapshot_engine_error_for_test().is_none());
        let mut retained_velocity_info = SidereonEngineErrorInfo {
            family: SidereonEngineErrorFamily::None,
            payload_len: 0,
        };
        assert_eq!(
            unsafe {
                sidereon_spp_doppler_solution_velocity_error_info(
                    broadcast_success,
                    &mut retained_velocity_info,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(
            retained_velocity_info.family,
            SidereonEngineErrorFamily::Facade
        );
        assert!(retained_velocity_info.payload_len > 0);
        unsafe {
            sidereon_spp_doppler_solution_free(broadcast_success);
            sidereon_rinex_spp_inputs_free(assembled);
            sidereon_broadcast_ephemeris_free(broadcast);
        }
    }

    #[test]
    fn spp_batch_owned_error_info_and_payload_accessors_and_retention() {
        use crate::engine_error::{
            sidereon_last_engine_error_info, sidereon_last_engine_error_payload,
            SidereonEngineErrorFamily, SidereonEngineErrorInfo,
        };
        use crate::solve::{
            sidereon_solve_spp, sidereon_solve_spp_batch_parallel, sidereon_solve_spp_batch_serial,
        };
        use serde_json::Value;

        let sp3 = fixture_sp3();
        let sats = visible_gps(&sp3);
        assert!(sats.len() >= 4);

        // Epoch 0: all visible satellites (at least 4) -> success
        let (inputs0, doppler0) = core_inputs(&sp3, &sats);
        let tokens0: Vec<CString> = sats
            .iter()
            .map(|sat| CString::new(sat.to_string()).unwrap())
            .collect();
        let (obs0, _, c_inputs0) = c_inputs(&inputs0, &doppler0, &tokens0);

        // Epoch 1 supplies two satellites, but core selection uses only one at
        // the initial state, so the real refusal is TooFewSatellites { used: 1,
        // required: 4 }. Confirm that direct core outcome before checking C's
        // copied error payload and legacy text.
        let (inputs1, doppler1) = core_inputs(&sp3, &sats[..2]);
        let direct_error = sidereon::solve_spp(
            &sp3,
            &inputs1,
            true,
            sidereon_core::positioning::SolvePolicy::default(),
        )
        .expect_err("two supplied satellites leave only one usable at core selection");
        assert!(matches!(
            direct_error,
            sidereon::Error::Spp(sidereon_core::positioning::SolvePolicyError::Solve(
                sidereon_core::positioning::SppError::TooFewSatellites {
                    used: 1,
                    required: 4,
                }
            ))
        ));
        let tokens1: Vec<CString> = sats[..2]
            .iter()
            .map(|sat| CString::new(sat.to_string()).unwrap())
            .collect();
        let (obs1, _, c_inputs1) = c_inputs(&inputs1, &doppler1, &tokens1);

        let test_policy = SidereonSppSolvePolicy {
            use_validation_options: false,
            validation: SidereonSppValidationOptions {
                max_gdop_enabled: false,
                max_gdop: 0.0,
                max_pdop_enabled: false,
                max_pdop: 0.0,
                min_plausible_radius_m: 0.0,
                max_plausible_radius_m: 0.0,
                max_converged_residual_rms_m: 0.0,
            },
            coarse_search_enabled: false,
            coarse_search_seeds: 0,
        };

        let sp3_handle = SidereonSp3::new(sp3);
        let inputs_v2 = [c_inputs0, c_inputs1];

        unsafe fn run_batch_checks(
            batch_ptr: *mut SidereonSppBatch,
            sp3_handle: &SidereonSp3,
            c_inputs1: &SidereonSppInputsV2,
        ) -> (Vec<u8>, Vec<u8>) {
            // Seed generic TLS with real public refusal FIRST
            let mut seed_sol = ptr::null_mut();
            let status = sidereon_solve_spp(sp3_handle, &c_inputs1.base, &mut seed_sol);
            assert_eq!(status, SidereonStatus::Solve);
            assert!(seed_sol.is_null());

            let mut seed_info = SidereonEngineErrorInfo {
                family: SidereonEngineErrorFamily::None,
                payload_len: 0,
            };
            assert_eq!(
                sidereon_last_engine_error_info(&mut seed_info),
                SidereonStatus::Ok
            );
            assert_eq!(seed_info.family, SidereonEngineErrorFamily::Facade);
            assert!(seed_info.payload_len > 0);
            let mut seed_buf = vec![0u8; seed_info.payload_len];
            let mut seed_written = 0;
            let mut seed_req = 0;
            assert_eq!(
                sidereon_last_engine_error_payload(
                    seed_buf.as_mut_ptr(),
                    seed_buf.len(),
                    &mut seed_written,
                    &mut seed_req,
                ),
                SidereonStatus::Ok
            );
            assert_eq!(seed_written, seed_info.payload_len);

            let verify_generic_tls_intact = || {
                let mut cur_info = SidereonEngineErrorInfo {
                    family: SidereonEngineErrorFamily::None,
                    payload_len: 0,
                };
                assert_eq!(
                    sidereon_last_engine_error_info(&mut cur_info),
                    SidereonStatus::Ok
                );
                assert_eq!(cur_info.family, SidereonEngineErrorFamily::Facade);
                assert_eq!(cur_info.payload_len, seed_info.payload_len);
                let mut cur_buf = vec![0u8; cur_info.payload_len];
                let mut w = 0;
                let mut r = 0;
                assert_eq!(
                    sidereon_last_engine_error_payload(
                        cur_buf.as_mut_ptr(),
                        cur_buf.len(),
                        &mut w,
                        &mut r,
                    ),
                    SidereonStatus::Ok
                );
                assert_eq!(cur_buf, seed_buf);
            };

            // Count
            let mut count = 0;
            assert_eq!(
                sidereon_spp_batch_count(batch_ptr, &mut count),
                SidereonStatus::Ok
            );
            assert_eq!(count, 2);
            verify_generic_tls_intact();

            // Epoch ok
            let mut ok = false;
            assert_eq!(
                sidereon_spp_batch_epoch_ok(batch_ptr, 0, &mut ok),
                SidereonStatus::Ok
            );
            assert!(ok);
            verify_generic_tls_intact();

            assert_eq!(
                sidereon_spp_batch_epoch_ok(batch_ptr, 1, &mut ok),
                SidereonStatus::Ok
            );
            assert!(!ok);
            verify_generic_tls_intact();

            assert_eq!(
                sidereon_spp_batch_epoch_ok(batch_ptr, 2, &mut ok),
                SidereonStatus::InvalidArgument
            );
            verify_generic_tls_intact();

            // Solution getter on epoch 0 (success)
            let mut sol_handle = ptr::null_mut();
            assert_eq!(
                sidereon_spp_batch_solution(batch_ptr, 0, &mut sol_handle),
                SidereonStatus::Ok
            );
            assert!(!sol_handle.is_null());
            verify_generic_tls_intact();

            sidereon_spp_solution_free(sol_handle);
            verify_generic_tls_intact();

            // Epoch 0 error info (empty)
            let mut info0 = SidereonEngineErrorInfo {
                family: SidereonEngineErrorFamily::Spp,
                payload_len: 999,
            };
            assert_eq!(
                sidereon_spp_batch_error_info(batch_ptr, 0, &mut info0),
                SidereonStatus::Ok
            );
            assert_eq!(info0.family, SidereonEngineErrorFamily::None);
            assert_eq!(info0.payload_len, 0);
            verify_generic_tls_intact();

            // Epoch 0 error payload (empty)
            let mut written = 999;
            let mut required = 999;
            let mut dummy = [0u8; 16];
            assert_eq!(
                sidereon_spp_batch_error_payload(
                    batch_ptr,
                    0,
                    dummy.as_mut_ptr(),
                    dummy.len(),
                    &mut written,
                    &mut required,
                ),
                SidereonStatus::Ok
            );
            assert_eq!(written, 0);
            assert_eq!(required, 0);
            verify_generic_tls_intact();

            // Epoch 0 legacy error (empty)
            assert_eq!(
                sidereon_spp_batch_error(
                    batch_ptr,
                    0,
                    dummy.as_mut_ptr(),
                    dummy.len(),
                    &mut written,
                    &mut required,
                ),
                SidereonStatus::Ok
            );
            assert_eq!(written, 0);
            assert_eq!(required, 0);
            verify_generic_tls_intact();

            // Solution getter on failing epoch 1
            let mut sol_fail = ptr::null_mut();
            let status = sidereon_spp_batch_solution(batch_ptr, 1, &mut sol_fail);
            assert_eq!(status, SidereonStatus::Solve);
            assert!(sol_fail.is_null());

            // Assert documented failed-solution diagnostic
            let mut legacy_diag_buf = vec![0 as std::os::raw::c_char; 512];
            let diag_needed = crate::sidereon_last_error_message(
                legacy_diag_buf.as_mut_ptr(),
                legacy_diag_buf.len(),
            );
            assert!(diag_needed > 0);
            let legacy_diag_str = std::ffi::CStr::from_ptr(legacy_diag_buf.as_ptr())
                .to_str()
                .unwrap();
            assert_eq!(
                legacy_diag_str,
                "sidereon_spp_batch_solution: epoch 1 did not solve: SPP solve failed: only 1 usable satellites; need at least 4 (3 position + 1 clock per GNSS)"
            );
            verify_generic_tls_intact();

            // Error info getter on epoch 1
            let mut row1_info = SidereonEngineErrorInfo {
                family: SidereonEngineErrorFamily::None,
                payload_len: 0,
            };
            assert_eq!(
                sidereon_spp_batch_error_info(batch_ptr, 1, &mut row1_info),
                SidereonStatus::Ok
            );
            assert_eq!(row1_info.family, SidereonEngineErrorFamily::Spp);
            assert!(row1_info.payload_len > 0);
            let row1_len = row1_info.payload_len;
            verify_generic_tls_intact();

            // Sizing query on epoch 1
            let mut written = 999;
            let mut required = 0;
            assert_eq!(
                sidereon_spp_batch_error_payload(
                    batch_ptr,
                    1,
                    ptr::null_mut(),
                    0,
                    &mut written,
                    &mut required,
                ),
                SidereonStatus::Ok
            );
            assert_eq!(written, 0);
            assert_eq!(required, row1_len);
            verify_generic_tls_intact();

            // Short buffer with sentinel 0xA5 (must remain completely untouched)
            let mut short_buf = vec![0xA5u8; row1_len - 1];
            assert_eq!(
                sidereon_spp_batch_error_payload(
                    batch_ptr,
                    1,
                    short_buf.as_mut_ptr(),
                    short_buf.len(),
                    &mut written,
                    &mut required,
                ),
                SidereonStatus::InvalidArgument
            );
            assert_eq!(written, 0);
            assert_eq!(required, row1_len);
            assert!(
                short_buf.iter().all(|&b| b == 0xA5),
                "short buffer must remain untouched"
            );
            verify_generic_tls_intact();

            // Full buffer on epoch 1
            let mut full_buf1 = vec![0u8; row1_len];
            assert_eq!(
                sidereon_spp_batch_error_payload(
                    batch_ptr,
                    1,
                    full_buf1.as_mut_ptr(),
                    full_buf1.len(),
                    &mut written,
                    &mut required,
                ),
                SidereonStatus::Ok
            );
            assert_eq!(written, row1_len);
            assert_eq!(required, row1_len);
            verify_generic_tls_intact();

            let v1: Value = serde_json::from_slice(&full_buf1).expect("valid JSON");
            assert_eq!(v1["schema_version"], 1);
            assert_eq!(v1["family"], "spp");
            assert!(v1["operation"].as_str().unwrap().contains("epoch 1"));
            assert_eq!(v1["error"]["kind"], "too_few_satellites");
            assert_eq!(v1["error"]["fields"]["used"], 1);
            assert_eq!(v1["error"]["fields"]["required"], 4);

            // Legacy error getter on epoch 1
            let mut legacy_buf = vec![0u8; 256];
            assert_eq!(
                sidereon_spp_batch_error(
                    batch_ptr,
                    1,
                    legacy_buf.as_mut_ptr(),
                    legacy_buf.len(),
                    &mut written,
                    &mut required,
                ),
                SidereonStatus::Ok
            );
            assert!(written > 0);
            let legacy_msg = std::str::from_utf8(&legacy_buf[..written]).unwrap();
            assert_eq!(
                legacy_msg,
                "SPP solve failed: only 1 usable satellites; need at least 4 (3 position + 1 clock per GNSS)"
            );
            verify_generic_tls_intact();

            // Null checks and invalid index
            assert_eq!(
                sidereon_spp_batch_error_info(ptr::null(), 0, &mut row1_info),
                SidereonStatus::NullPointer
            );
            assert_eq!(
                sidereon_spp_batch_error_info(batch_ptr, 0, ptr::null_mut()),
                SidereonStatus::NullPointer
            );
            assert_eq!(
                sidereon_spp_batch_error_info(batch_ptr, 99, &mut row1_info),
                SidereonStatus::InvalidArgument
            );

            assert_eq!(
                sidereon_spp_batch_error_payload(
                    ptr::null(),
                    1,
                    full_buf1.as_mut_ptr(),
                    full_buf1.len(),
                    &mut written,
                    &mut required,
                ),
                SidereonStatus::NullPointer
            );
            assert_eq!(
                sidereon_spp_batch_error_payload(
                    batch_ptr,
                    1,
                    ptr::null_mut(),
                    10,
                    &mut written,
                    &mut required,
                ),
                SidereonStatus::NullPointer
            );
            assert_eq!(
                sidereon_spp_batch_error_payload(
                    batch_ptr,
                    99,
                    full_buf1.as_mut_ptr(),
                    full_buf1.len(),
                    &mut written,
                    &mut required,
                ),
                SidereonStatus::InvalidArgument
            );

            assert_eq!(
                sidereon_spp_batch_error(
                    ptr::null(),
                    1,
                    legacy_buf.as_mut_ptr(),
                    legacy_buf.len(),
                    &mut written,
                    &mut required,
                ),
                SidereonStatus::NullPointer
            );
            assert_eq!(
                sidereon_spp_batch_error(
                    batch_ptr,
                    1,
                    ptr::null_mut(),
                    10,
                    &mut written,
                    &mut required,
                ),
                SidereonStatus::NullPointer
            );
            assert_eq!(
                sidereon_spp_batch_error(
                    batch_ptr,
                    99,
                    legacy_buf.as_mut_ptr(),
                    legacy_buf.len(),
                    &mut written,
                    &mut required,
                ),
                SidereonStatus::InvalidArgument
            );

            verify_generic_tls_intact();

            (full_buf1, seed_buf)
        }

        unsafe {
            // 1. Real public serial batch producer
            let mut batch_serial = ptr::null_mut();
            let status = sidereon_solve_spp_batch_serial(
                &sp3_handle,
                inputs_v2.as_ptr(),
                inputs_v2.len(),
                true,
                &test_policy,
                &mut batch_serial,
            );
            assert_eq!(status, SidereonStatus::Ok);
            assert!(!batch_serial.is_null());

            let (full_buf_serial, seed_buf_serial) =
                run_batch_checks(batch_serial, &sp3_handle, &c_inputs1);
            let full_buf_serial_original = full_buf_serial.clone();
            let serial_value: Value = serde_json::from_slice(&full_buf_serial).expect("valid JSON");
            assert_eq!(
                serial_value["operation"],
                "sidereon_solve_spp_batch_serial epoch 1"
            );

            // Free retains generic TLS
            sidereon_spp_batch_free(batch_serial);

            let mut cur_info = SidereonEngineErrorInfo {
                family: SidereonEngineErrorFamily::None,
                payload_len: 0,
            };
            assert_eq!(
                sidereon_last_engine_error_info(&mut cur_info),
                SidereonStatus::Ok
            );
            assert_eq!(cur_info.family, SidereonEngineErrorFamily::Facade);
            assert_eq!(cur_info.payload_len, seed_buf_serial.len());
            let mut cur_buf = vec![0u8; cur_info.payload_len];
            let mut w = 0;
            let mut r = 0;
            assert_eq!(
                sidereon_last_engine_error_payload(
                    cur_buf.as_mut_ptr(),
                    cur_buf.len(),
                    &mut w,
                    &mut r,
                ),
                SidereonStatus::Ok
            );
            assert_eq!(cur_buf, seed_buf_serial);

            // Actual unrelated successful producer reset
            let mut success_sol = ptr::null_mut();
            let status = sidereon_solve_spp(&sp3_handle, &c_inputs0.base, &mut success_sol);
            assert_eq!(status, SidereonStatus::Ok);
            assert!(!success_sol.is_null());
            sidereon_spp_solution_free(success_sol);

            let mut reset_info = SidereonEngineErrorInfo {
                family: SidereonEngineErrorFamily::Spp,
                payload_len: 999,
            };
            assert_eq!(
                sidereon_last_engine_error_info(&mut reset_info),
                SidereonStatus::Ok
            );
            assert_eq!(reset_info.family, SidereonEngineErrorFamily::None);
            assert_eq!(reset_info.payload_len, 0);

            // Owned row bytes unchanged throughout
            let v_after: Value = serde_json::from_slice(&full_buf_serial).expect("valid JSON");
            assert_eq!(v_after["schema_version"], 1);
            assert_eq!(v_after["family"], "spp");
            assert_eq!(
                v_after["operation"],
                "sidereon_solve_spp_batch_serial epoch 1"
            );
            assert_eq!(v_after["error"], serial_value["error"]);
            assert_eq!(v_after["error"]["kind"], "too_few_satellites");
            assert_eq!(full_buf_serial, full_buf_serial_original);
            assert_eq!(v_after["error"]["fields"]["used"], 1);
            assert_eq!(v_after["error"]["fields"]["required"], 4);

            // 2. Real public parallel batch producer
            let mut batch_parallel = ptr::null_mut();
            let status = sidereon_solve_spp_batch_parallel(
                &sp3_handle,
                inputs_v2.as_ptr(),
                inputs_v2.len(),
                true,
                &test_policy,
                &mut batch_parallel,
            );
            assert_eq!(status, SidereonStatus::Ok);
            assert!(!batch_parallel.is_null());

            let (full_buf_parallel, seed_buf_parallel) =
                run_batch_checks(batch_parallel, &sp3_handle, &c_inputs1);
            let full_buf_parallel_original = full_buf_parallel.clone();
            let parallel_value: Value =
                serde_json::from_slice(&full_buf_parallel).expect("valid JSON");
            assert_eq!(
                parallel_value["operation"],
                "sidereon_solve_spp_batch_parallel epoch 1"
            );
            assert_eq!(
                parallel_value["schema_version"],
                serial_value["schema_version"]
            );
            assert_eq!(parallel_value["family"], serial_value["family"]);
            assert_eq!(parallel_value["error"], serial_value["error"]);

            sidereon_spp_batch_free(batch_parallel);

            let mut cur_info = SidereonEngineErrorInfo {
                family: SidereonEngineErrorFamily::None,
                payload_len: 0,
            };
            assert_eq!(
                sidereon_last_engine_error_info(&mut cur_info),
                SidereonStatus::Ok
            );
            assert_eq!(cur_info.family, SidereonEngineErrorFamily::Facade);
            assert_eq!(cur_info.payload_len, seed_buf_parallel.len());
            let mut cur_buf = vec![0u8; cur_info.payload_len];
            let mut w = 0;
            let mut r = 0;
            assert_eq!(
                sidereon_last_engine_error_payload(
                    cur_buf.as_mut_ptr(),
                    cur_buf.len(),
                    &mut w,
                    &mut r,
                ),
                SidereonStatus::Ok
            );
            assert_eq!(cur_buf, seed_buf_parallel);

            // Actual unrelated successful producer reset
            let mut success_sol2 = ptr::null_mut();
            let status = sidereon_solve_spp(&sp3_handle, &c_inputs0.base, &mut success_sol2);
            assert_eq!(status, SidereonStatus::Ok);
            assert!(!success_sol2.is_null());
            sidereon_spp_solution_free(success_sol2);

            let mut reset_info2 = SidereonEngineErrorInfo {
                family: SidereonEngineErrorFamily::Spp,
                payload_len: 999,
            };
            assert_eq!(
                sidereon_last_engine_error_info(&mut reset_info2),
                SidereonStatus::Ok
            );
            assert_eq!(reset_info2.family, SidereonEngineErrorFamily::None);
            assert_eq!(reset_info2.payload_len, 0);

            // This producer's complete owned row bytes survive reset.
            assert_eq!(full_buf_parallel, full_buf_parallel_original);

            // 3. Real public v2 serial batch producer
            let mut model_opts = MaybeUninit::<SidereonSppModelOptions>::uninit();
            assert_eq!(
                sidereon_spp_model_options_init(model_opts.as_mut_ptr()),
                SidereonStatus::Ok
            );
            let model_opts = model_opts.assume_init();

            let batch_v2_inputs = [
                SidereonSppBatchInputV2 {
                    inputs: c_inputs0,
                    models: model_opts,
                },
                SidereonSppBatchInputV2 {
                    inputs: c_inputs1,
                    models: model_opts,
                },
            ];

            let mut batch_v2 = ptr::null_mut();
            let status = sidereon_solve_spp_batch_v2_serial(
                &sp3_handle,
                batch_v2_inputs.as_ptr(),
                batch_v2_inputs.len(),
                &mut batch_v2,
            );
            assert_eq!(status, SidereonStatus::Ok);
            assert!(!batch_v2.is_null());

            let (full_buf_v2, seed_buf_v2) = run_batch_checks(batch_v2, &sp3_handle, &c_inputs1);
            let full_buf_v2_original = full_buf_v2.clone();
            let v2_value: Value = serde_json::from_slice(&full_buf_v2).expect("valid JSON");
            assert_eq!(
                v2_value["operation"],
                "sidereon_solve_spp_batch_v2_serial epoch 1"
            );
            assert_eq!(v2_value["schema_version"], serial_value["schema_version"]);
            assert_eq!(v2_value["family"], serial_value["family"]);
            assert_eq!(v2_value["error"], serial_value["error"]);

            sidereon_spp_batch_free(batch_v2);

            let mut cur_info = SidereonEngineErrorInfo {
                family: SidereonEngineErrorFamily::None,
                payload_len: 0,
            };
            assert_eq!(
                sidereon_last_engine_error_info(&mut cur_info),
                SidereonStatus::Ok
            );
            assert_eq!(cur_info.family, SidereonEngineErrorFamily::Facade);
            assert_eq!(cur_info.payload_len, seed_buf_v2.len());
            let mut cur_buf = vec![0u8; cur_info.payload_len];
            let mut w = 0;
            let mut r = 0;
            assert_eq!(
                sidereon_last_engine_error_payload(
                    cur_buf.as_mut_ptr(),
                    cur_buf.len(),
                    &mut w,
                    &mut r,
                ),
                SidereonStatus::Ok
            );
            assert_eq!(cur_buf, seed_buf_v2);

            // Actual unrelated successful producer reset
            let mut success_sol3 = ptr::null_mut();
            let status = sidereon_solve_spp(&sp3_handle, &c_inputs0.base, &mut success_sol3);
            assert_eq!(status, SidereonStatus::Ok);
            assert!(!success_sol3.is_null());
            sidereon_spp_solution_free(success_sol3);

            let mut reset_info3 = SidereonEngineErrorInfo {
                family: SidereonEngineErrorFamily::Spp,
                payload_len: 999,
            };
            assert_eq!(
                sidereon_last_engine_error_info(&mut reset_info3),
                SidereonStatus::Ok
            );
            assert_eq!(reset_info3.family, SidereonEngineErrorFamily::None);
            assert_eq!(reset_info3.payload_len, 0);

            // This producer's complete owned row bytes survive reset.
            assert_eq!(full_buf_v2, full_buf_v2_original);

            // 4. Pure mapping control for policy branch (NoCoarseSolution)
            let policy_err = spp_batch_row_error_from_facade(
                "test_policy epoch 0",
                sidereon::Error::Spp(
                    sidereon_core::positioning::SolvePolicyError::NoCoarseSolution,
                ),
            );
            let policy_batch = Box::into_raw(Box::new(SidereonSppBatch {
                inner: vec![Err(policy_err)],
            }));

            let mut policy_info = SidereonEngineErrorInfo {
                family: SidereonEngineErrorFamily::None,
                payload_len: 0,
            };
            assert_eq!(
                sidereon_spp_batch_error_info(policy_batch, 0, &mut policy_info),
                SidereonStatus::Ok
            );
            assert_eq!(policy_info.family, SidereonEngineErrorFamily::SppPolicy);
            assert!(policy_info.payload_len > 0);

            let mut policy_buf = vec![0u8; policy_info.payload_len];
            let mut written = 0;
            let mut required = 0;
            assert_eq!(
                sidereon_spp_batch_error_payload(
                    policy_batch,
                    0,
                    policy_buf.as_mut_ptr(),
                    policy_buf.len(),
                    &mut written,
                    &mut required,
                ),
                SidereonStatus::Ok
            );
            assert_eq!(written, policy_info.payload_len);
            let v_pol: Value = serde_json::from_slice(&policy_buf).expect("valid JSON");
            assert_eq!(v_pol["schema_version"], 1);
            assert_eq!(v_pol["family"], "spp_policy");
            assert_eq!(v_pol["operation"], "test_policy epoch 0");
            assert_eq!(v_pol["error"]["kind"], "no_coarse_solution");

            sidereon_spp_batch_free(policy_batch);
        }

        drop(obs0);
        drop(obs1);
    }
}

/// Ionosphere correction for Galileo pseudoranges in assembled epochs.
#[repr(C)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub enum SidereonGalileoIonosphereModel {
    /// Apply the GPS Klobuchar set, whatever the navigation product has.
    GpsKlobuchar = 0,
    /// Use Galileo NeQuick-G (European Commission OS SIS ICD Issue 1.2).
    /// Corrected Galileo measurements require GAL coefficients.
    NequickG = 1,
    /// NeQuick-G in an epoch where the navigation product has GAL coefficients, and the
    /// GPS Klobuchar set in one without. The default of
    /// sidereon_rinex_spp_options_v2_default; a struct filled with zeros states
    /// `GpsKlobuchar`.
    Broadcast = 2,
}

/// Model choices for RINEX and RTCM assembly. Initialize with
/// sidereon_rinex_spp_options_v2_default.
///
/// Assembled inputs do not carry a NeQuick-G arithmetic: a solve of them is exact
/// unless it is called with a `SidereonNequickGArithmetic` code itself.
#[repr(C)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub struct SidereonRinexSppOptionsV2 {
    pub base: SidereonRinexSppOptions,
    pub models: SidereonSppModelOptions,
    /// SidereonGalileoIonosphereModel code.
    pub galileo_ionosphere: u32,
}

/// Per-constellation ordered observation-code priority list for
/// `SidereonRinexSppOptionsV3`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSignalPolicyEntry {
    /// `SidereonGnssSystem` code.
    pub system: u32,
    /// Array of NUL-terminated RINEX pseudorange codes of the system (e.g. `"C1W"`,
    /// `"C1C"`, `"C1"`, `"P1"`), each at most once.
    pub codes: *const *const c_char,
    /// Number of entries in `codes`, at least 1. To leave out a system, state the
    /// satellites of the others.
    pub code_count: usize,
}

/// ABI version for `SidereonRinexSppOptionsV3`.
pub const SIDEREON_RINEX_SPP_OPTIONS_V3_ABI_VERSION: u32 = 1;

/// Complete RINEX and RTCM SPP assembly options mirroring every field of
/// `sidereon_core::positioning::RinexSppOptions`, including per-constellation
/// `signal_policy` code priorities and optional `satellites` allow-list.
/// Initialize with `sidereon_rinex_spp_options_v3_init`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRinexSppOptionsV3 {
    /// Must equal `SIDEREON_RINEX_SPP_OPTIONS_V3_ABI_VERSION` (1).
    pub abi_version: u32,
    /// V2 options (corrections, initial guess, met, robust, QZSS/tropo models, Galileo iono).
    pub base: SidereonRinexSppOptionsV2,
    /// When false, `signal_policy_entries` override systems on top of
    /// `SignalPolicy::default_for(version)`. When true, `signal_policy_entries`
    /// replace the entire per-system code table.
    pub replace_default_signal_policy: bool,
    /// Optional array of per-constellation code priority lists. May be NULL
    /// when `signal_policy_entry_count == 0`.
    pub signal_policy_entries: *const SidereonSignalPolicyEntry,
    /// Number of entries in `signal_policy_entries`.
    pub signal_policy_entry_count: usize,
    /// Whether `satellites` restricts assembly to an explicit satellite allow-list.
    /// When false, `satellites` and `satellite_count` are not read and all
    /// satellites participate.
    pub satellites_enabled: bool,
    /// Array of NUL-terminated satellite tokens (e.g. `"G01"`, `"E05"`) when
    /// `satellites_enabled` is true.
    pub satellites: *const *const c_char,
    /// Number of entries in `satellites` when `satellites_enabled` is true: at least
    /// 1, an empty list is refused with `SIDEREON_STATUS_INVALID_ARGUMENT`. To use
    /// every satellite, set `satellites_enabled` to false.
    pub satellite_count: usize,
}

/// Initialize a `SidereonRinexSppOptionsV3` struct with engine defaults.
///
/// Safety: `out_options` must point to writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rinex_spp_options_v3_init(
    out_options: *mut SidereonRinexSppOptionsV3,
) -> SidereonStatus {
    const OP: &str = "sidereon_rinex_spp_options_v3_init";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_uninit_out(out_options, OP, "out_options"));
        out.write(SidereonRinexSppOptionsV3 {
            abi_version: SIDEREON_RINEX_SPP_OPTIONS_V3_ABI_VERSION,
            base: sidereon_rinex_spp_options_v2_default(),
            replace_default_signal_policy: false,
            signal_policy_entries: ptr::null(),
            signal_policy_entry_count: 0,
            satellites_enabled: false,
            satellites: ptr::null(),
            satellite_count: 0,
        });
        SidereonStatus::Ok
    })
}

unsafe fn spp_assembly_options_v3(
    op: &str,
    obs: Option<&SidereonRinexObs>,
    options: *const SidereonRinexSppOptionsV3,
) -> Result<RinexSppOptions, SidereonStatus> {
    let Some(raw) = options.as_ref() else {
        return spp_assembly_options(op, obs, ptr::null());
    };
    if raw.abi_version != SIDEREON_RINEX_SPP_OPTIONS_V3_ABI_VERSION {
        return Err(extra_invalid_arg(
            op,
            format!(
                "unsupported SidereonRinexSppOptionsV3 abi_version {}",
                raw.abi_version
            ),
        ));
    }
    let mut opts = spp_assembly_options(op, obs, &raw.base)?;
    if raw.replace_default_signal_policy {
        opts.signal_policy.codes.clear();
    }
    let entries = require_slice(
        raw.signal_policy_entries,
        raw.signal_policy_entry_count,
        op,
        "signal_policy_entries",
    )?;
    let mut seen_systems = std::collections::BTreeSet::new();
    for (entry_idx, entry) in entries.iter().enumerate() {
        let system = gnss_system_from_c_code(op, "signal_policy_entries.system", entry.system)?;
        if !seen_systems.insert(system) {
            return Err(extra_invalid_arg(
                op,
                format!("duplicate signal_policy system at index {entry_idx}"),
            ));
        }
        let code_ptrs = require_slice(
            entry.codes,
            entry.code_count,
            op,
            "signal_policy_entries.codes",
        )?;
        let codes = code_ptrs
            .iter()
            .map(|&code| parse_c_string(op, "signal_policy_entries.codes", code))
            .collect::<Result<Vec<_>, _>>()?;
        opts.signal_policy = opts
            .signal_policy
            .with_codes([(system, codes)])
            .map_err(|err| extra_invalid_arg(op, format!("signal_policy_entries: {err}")))?;
    }
    if raw.satellites_enabled {
        if raw.satellite_count == 0 {
            return Err(extra_invalid_arg(
                op,
                "satellites must not be empty; set satellites_enabled to false to use every satellite",
            ));
        }
        let sat_ptrs = require_slice(raw.satellites, raw.satellite_count, op, "satellites")?;
        let mut sat_set = std::collections::BTreeSet::new();
        for &sat_ptr in sat_ptrs {
            let sat = parse_satellite_token(op, sat_ptr)?;
            if !sat_set.insert(sat) {
                return Err(extra_invalid_arg(
                    op,
                    format!("duplicate satellite {sat} in satellites allow-list"),
                ));
            }
        }
        opts.satellites = Some(sat_set);
    }
    Ok(opts)
}

#[no_mangle]
pub extern "C" fn sidereon_rinex_spp_options_v2_default() -> SidereonRinexSppOptionsV2 {
    SidereonRinexSppOptionsV2 {
        base: default_rinex_spp_options(),
        models: default_spp_model_options(),
        galileo_ionosphere: match sidereon_core::positioning::GalileoIonosphereModel::default() {
            sidereon_core::positioning::GalileoIonosphereModel::GpsKlobuchar => {
                SidereonGalileoIonosphereModel::GpsKlobuchar as u32
            }
            sidereon_core::positioning::GalileoIonosphereModel::NequickG => {
                SidereonGalileoIonosphereModel::NequickG as u32
            }
            _ => SidereonGalileoIonosphereModel::Broadcast as u32,
        },
    }
}

unsafe fn spp_assembly_options(
    op: &str,
    obs: Option<&SidereonRinexObs>,
    options: *const SidereonRinexSppOptionsV2,
) -> Result<RinexSppOptions, SidereonStatus> {
    use sidereon::positioning::GalileoIonosphereModel;
    let default = match obs {
        Some(file) => RinexSppOptions::default_for(&file.inner),
        None => Ok(RinexSppOptions::new(RinexSignalPolicy::rtcm_default())),
    }
    .map_err(|err| extra_invalid_arg(op, err))?;
    let Some(raw) = options.as_ref() else {
        return Ok(default);
    };
    let mut opts = apply_rinex_spp_options(default, &raw.base);
    (opts.qzss_clock, opts.troposphere_model) = spp_model_options_from_c(op, &raw.models)?;
    reject_unread_weather(op, opts.corrections, opts.met, opts.troposphere_model)?;
    let model = match raw.galileo_ionosphere {
        x if x == SidereonGalileoIonosphereModel::GpsKlobuchar as u32 => {
            GalileoIonosphereModel::GpsKlobuchar
        }
        x if x == SidereonGalileoIonosphereModel::NequickG as u32 => {
            GalileoIonosphereModel::NequickG
        }
        x if x == SidereonGalileoIonosphereModel::Broadcast as u32 => {
            GalileoIonosphereModel::Broadcast
        }
        _ => return Err(extra_invalid_arg(op, "invalid Galileo ionosphere model")),
    };
    Ok(opts.with_galileo_ionosphere(model))
}

/// The options with `arithmetic` for NeQuick-G where they select that model. A model that
/// takes it from the source leaves them as they are.
fn with_nequick_g_arithmetic(
    fn_name: &str,
    options: RinexSppOptions,
    arithmetic: NequickGArithmetic,
) -> Result<RinexSppOptions, SidereonStatus> {
    use sidereon::positioning::GalileoIonosphereModel;
    if arithmetic == NequickGArithmetic::default() || !options.corrections.ionosphere {
        return Ok(options);
    }
    match (options.galileo_ionosphere, arithmetic) {
        (GalileoIonosphereModel::NequickG, NequickGArithmetic::Fast) => {
            Ok(options.with_galileo_ionosphere(GalileoIonosphereModel::NequickGFast))
        }
        (GalileoIonosphereModel::Broadcast, _) => Ok(options),
        _ => Err(unused_nequick_g_arithmetic(fn_name)),
    }
}

// The handle slot may overlap caller-owned options, policy or epoch mappings.
// Finish reading them before writing either the result or a null handle.
unsafe fn spp_handle<T>(
    op: &'static str,
    out: *mut *mut T,
    name: &'static str,
    make: impl FnOnce() -> Result<T, SidereonStatus>,
) -> SidereonStatus {
    crate::engine_error::engine_error_operation_boundary(op, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, op, name));
        match make() {
            Ok(value) => {
                write_boxed_handle(out, value);
                SidereonStatus::Ok
            }
            Err(status) => {
                out.write(ptr::null_mut());
                status
            }
        }
    })
}

/// Assemble RINEX epochs with Galileo model selection. Release the result
/// with sidereon_rinex_spp_inputs_free.
///
/// Safety: handles must be live, options readable or NULL, and output writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_spp_inputs_from_rinex_obs_v2(
    obs: *const SidereonRinexObs,
    broadcast: *const SidereonBroadcastEphemeris,
    options: *const SidereonRinexSppOptionsV2,
    out_inputs: *mut *mut SidereonRinexSppInputs,
) -> SidereonStatus {
    const OP: &str = "sidereon_spp_inputs_from_rinex_obs_v2";
    spp_handle(OP, out_inputs, "out_inputs", || {
        let obs = require_ref(obs, OP, "obs")?;
        let nav = require_ref(broadcast, OP, "broadcast")?;
        let opts = spp_assembly_options(OP, Some(obs), options)?;
        sidereon::spp_inputs_from_rinex_obs(&obs.inner, nav.inner.as_ref(), &opts)
            .map(SidereonRinexSppInputs::from_core)
            .map_err(|err| map_rinex_spp_error(OP, err))
    })
}

/// Solve RINEX epochs with Galileo model selection. Release the result
/// with sidereon_rinex_spp_solutions_free.
///
/// Safety: handles must be live, options and policy readable or NULL, and output writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_spp_from_rinex_obs_v2(
    broadcast: *const SidereonBroadcastEphemeris,
    obs: *const SidereonRinexObs,
    options: *const SidereonRinexSppOptionsV2,
    with_geodetic: bool,
    policy: *const SidereonSppSolvePolicy,
    out_solutions: *mut *mut SidereonRinexSppSolutions,
) -> SidereonStatus {
    solve_spp_from_rinex_obs_v2_impl(
        "sidereon_solve_spp_from_rinex_obs_v2",
        broadcast,
        obs,
        options,
        with_geodetic,
        policy,
        crate::ionex::default_nequick_g_arithmetic(),
        out_solutions,
    )
}

/// `sidereon_solve_spp_from_rinex_obs_v2` with a choice of the NeQuick-G
/// arithmetic, a `SidereonNequickGArithmetic` code.
/// `sidereon_solve_spp_from_rinex_obs_v2` is exact. An unknown code is refused
/// with `SIDEREON_STATUS_INVALID_ARGUMENT`. NeQuick-G is evaluated where the
/// options correct the ionosphere with `SIDEREON_GALILEO_IONOSPHERE_MODEL_NEQUICK_G`,
/// or with `SIDEREON_GALILEO_IONOSPHERE_MODEL_BROADCAST` in epochs where the product
/// has Galileo coefficients. With `SIDEREON_GALILEO_IONOSPHERE_MODEL_GPS_KLOBUCHAR`
/// the fast code is refused with `SIDEREON_STATUS_INVALID_ARGUMENT`.
///
/// Safety: handles must be live, options and policy readable or NULL, and output writable.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_solve_spp_from_rinex_obs_v2_with_nequick_g_arithmetic(
    broadcast: *const SidereonBroadcastEphemeris,
    obs: *const SidereonRinexObs,
    options: *const SidereonRinexSppOptionsV2,
    with_geodetic: bool,
    policy: *const SidereonSppSolvePolicy,
    nequick_g_arithmetic: u32,
    out_solutions: *mut *mut SidereonRinexSppSolutions,
) -> SidereonStatus {
    solve_spp_from_rinex_obs_v2_impl(
        "sidereon_solve_spp_from_rinex_obs_v2_with_nequick_g_arithmetic",
        broadcast,
        obs,
        options,
        with_geodetic,
        policy,
        nequick_g_arithmetic,
        out_solutions,
    )
}

#[allow(clippy::too_many_arguments)]
unsafe fn solve_spp_from_rinex_obs_v2_impl(
    operation: &'static str,
    broadcast: *const SidereonBroadcastEphemeris,
    obs: *const SidereonRinexObs,
    options: *const SidereonRinexSppOptionsV2,
    with_geodetic: bool,
    policy: *const SidereonSppSolvePolicy,
    nequick_g_arithmetic: u32,
    out_solutions: *mut *mut SidereonRinexSppSolutions,
) -> SidereonStatus {
    spp_handle(operation, out_solutions, "out_solutions", || {
        let obs = require_ref(obs, operation, "obs")?;
        let nav = require_ref(broadcast, operation, "broadcast")?;
        let opts = spp_assembly_options(operation, Some(obs), options)?;
        let arithmetic = nequick_g_arithmetic_from_c(operation, nequick_g_arithmetic)?;
        let opts = with_nequick_g_arithmetic(operation, opts, arithmetic)?;
        let policy = match policy.as_ref() {
            None => SolvePolicy::default(),
            Some(raw) => crate::solve::solve_policy_from_c(operation, raw)?,
        };
        sidereon::solve_spp_from_rinex_obs(
            &NequickGArithmeticSource::new(nav.inner.as_ref(), arithmetic),
            &obs.inner,
            &opts,
            with_geodetic,
            policy,
        )
        .map(|inner| SidereonRinexSppSolutions { inner })
        .map_err(|err| map_rinex_spp_error(operation, err))
    })
}

/// Assemble RINEX epochs with full `SidereonRinexSppOptionsV3` (signal policy
/// overrides and satellite allow-list). Release the result with
/// `sidereon_rinex_spp_inputs_free`.
///
/// Safety: handles must be live, `options` readable or NULL, and `out_inputs`
/// writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_spp_inputs_from_rinex_obs_v3(
    obs: *const SidereonRinexObs,
    broadcast: *const SidereonBroadcastEphemeris,
    options: *const SidereonRinexSppOptionsV3,
    out_inputs: *mut *mut SidereonRinexSppInputs,
) -> SidereonStatus {
    const OP: &str = "sidereon_spp_inputs_from_rinex_obs_v3";
    spp_handle(OP, out_inputs, "out_inputs", || {
        let obs = require_ref(obs, OP, "obs")?;
        let nav = require_ref(broadcast, OP, "broadcast")?;
        let opts = spp_assembly_options_v3(OP, Some(obs), options)?;
        sidereon::spp_inputs_from_rinex_obs(&obs.inner, nav.inner.as_ref(), &opts)
            .map(SidereonRinexSppInputs::from_core)
            .map_err(|err| map_rinex_spp_error(OP, err))
    })
}

/// Solve RINEX epochs with full `SidereonRinexSppOptionsV3` (signal policy
/// overrides and satellite allow-list). Release the result with
/// `sidereon_rinex_spp_solutions_free`.
///
/// Safety: handles must be live, `options` and `policy` readable or NULL, and
/// `out_solutions` writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_spp_from_rinex_obs_v3(
    broadcast: *const SidereonBroadcastEphemeris,
    obs: *const SidereonRinexObs,
    options: *const SidereonRinexSppOptionsV3,
    with_geodetic: bool,
    policy: *const SidereonSppSolvePolicy,
    out_solutions: *mut *mut SidereonRinexSppSolutions,
) -> SidereonStatus {
    solve_spp_from_rinex_obs_v3_impl(
        "sidereon_solve_spp_from_rinex_obs_v3",
        broadcast,
        obs,
        options,
        with_geodetic,
        policy,
        crate::ionex::default_nequick_g_arithmetic(),
        out_solutions,
    )
}

/// `sidereon_solve_spp_from_rinex_obs_v3` with a choice of the NeQuick-G
/// arithmetic, a `SidereonNequickGArithmetic` code.
/// `sidereon_solve_spp_from_rinex_obs_v3` is exact. An unknown code is refused
/// with `SIDEREON_STATUS_INVALID_ARGUMENT`. NeQuick-G is evaluated where the
/// options correct the ionosphere with `SIDEREON_GALILEO_IONOSPHERE_MODEL_NEQUICK_G`,
/// or with `SIDEREON_GALILEO_IONOSPHERE_MODEL_BROADCAST` in epochs where the product
/// has Galileo coefficients. With `SIDEREON_GALILEO_IONOSPHERE_MODEL_GPS_KLOBUCHAR`
/// the fast code is refused with `SIDEREON_STATUS_INVALID_ARGUMENT`.
///
/// Safety: handles must be live, `options` and `policy` readable or NULL, and
/// `out_solutions` writable.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_solve_spp_from_rinex_obs_v3_with_nequick_g_arithmetic(
    broadcast: *const SidereonBroadcastEphemeris,
    obs: *const SidereonRinexObs,
    options: *const SidereonRinexSppOptionsV3,
    with_geodetic: bool,
    policy: *const SidereonSppSolvePolicy,
    nequick_g_arithmetic: u32,
    out_solutions: *mut *mut SidereonRinexSppSolutions,
) -> SidereonStatus {
    solve_spp_from_rinex_obs_v3_impl(
        "sidereon_solve_spp_from_rinex_obs_v3_with_nequick_g_arithmetic",
        broadcast,
        obs,
        options,
        with_geodetic,
        policy,
        nequick_g_arithmetic,
        out_solutions,
    )
}

#[allow(clippy::too_many_arguments)]
unsafe fn solve_spp_from_rinex_obs_v3_impl(
    operation: &'static str,
    broadcast: *const SidereonBroadcastEphemeris,
    obs: *const SidereonRinexObs,
    options: *const SidereonRinexSppOptionsV3,
    with_geodetic: bool,
    policy: *const SidereonSppSolvePolicy,
    nequick_g_arithmetic: u32,
    out_solutions: *mut *mut SidereonRinexSppSolutions,
) -> SidereonStatus {
    spp_handle(operation, out_solutions, "out_solutions", || {
        let obs = require_ref(obs, operation, "obs")?;
        let nav = require_ref(broadcast, operation, "broadcast")?;
        let opts = spp_assembly_options_v3(operation, Some(obs), options)?;
        let arithmetic = nequick_g_arithmetic_from_c(operation, nequick_g_arithmetic)?;
        let opts = with_nequick_g_arithmetic(operation, opts, arithmetic)?;
        let policy = match policy.as_ref() {
            None => SolvePolicy::default(),
            Some(raw) => crate::solve::solve_policy_from_c(operation, raw)?,
        };
        sidereon::solve_spp_from_rinex_obs(
            &NequickGArithmeticSource::new(nav.inner.as_ref(), arithmetic),
            &obs.inner,
            &opts,
            with_geodetic,
            policy,
        )
        .map(|inner| SidereonRinexSppSolutions { inner })
        .map_err(|err| map_rinex_spp_error(operation, err))
    })
}

/// Map one MSM constellation and raw epoch tag to a UTC label and receive time.
#[repr(C)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub struct SidereonRtcmSppEpochTime {
    /// SidereonGnssSystem code.
    pub system: u32,
    pub epoch_time: u32,
    pub t_rx_j2000_s: f64,
    pub epoch: SidereonCalendarEpoch,
}

/// Assemble MSM messages with the default signal priorities for RTCM. Mapped messages
/// are grouped by reference station, system, and epoch tag in stream order.
/// UTC mappings accept valid positive leap seconds and refuse skipped labels.
/// Release with sidereon_rinex_spp_inputs_free.
///
/// Safety: supply live handles, time_count readable mappings, readable options
/// or NULL for defaults, and writable output.
#[no_mangle]
pub unsafe extern "C" fn sidereon_spp_inputs_from_rtcm_msm(
    messages: *const SidereonRtcmMessages,
    broadcast: *const SidereonBroadcastEphemeris,
    options: *const SidereonRinexSppOptionsV2,
    times: *const SidereonRtcmSppEpochTime,
    time_count: usize,
    out_inputs: *mut *mut SidereonRinexSppInputs,
) -> SidereonStatus {
    use sidereon::rinex::observations::ObsEpochTime;
    const OP: &str = "sidereon_spp_inputs_from_rtcm_msm";
    spp_handle(OP, out_inputs, "out_inputs", || {
        let nav = require_ref(broadcast, OP, "broadcast")?;
        let messages = require_ref(messages, OP, "messages")?;
        let opts = spp_assembly_options(OP, None, options)?;
        let mut epochs = BTreeMap::new();
        for row in require_slice(times, time_count, OP, "times")? {
            let system = gnss_system_from_c_code(OP, "system", row.system)?;
            let e = row.epoch;
            if !row.t_rx_j2000_s.is_finite() {
                return Err(extra_invalid_arg(OP, "invalid MSM receive time"));
            }
            CoreTimeScales::from_utc(e.year, e.month, e.day, e.hour, e.minute, e.second).map_err(
                |err| {
                    map_rinex_spp_error(
                        OP,
                        RinexSppError::Observation(CoreError::InvalidInput(err.to_string())),
                    )
                },
            )?;
            let civil = ObsEpochTime {
                year: e.year,
                month: e.month as u8,
                day: e.day as u8,
                hour: e.hour as u8,
                minute: e.minute as u8,
                second: e.second,
            };
            if epochs
                .insert((system, row.epoch_time), (row.t_rx_j2000_s, civil))
                .is_some()
            {
                return Err(extra_invalid_arg(OP, "duplicate MSM epoch mapping"));
            }
        }
        let msm: Vec<_> = messages
            .messages
            .iter()
            .filter_map(|m| match m {
                RtcmMessage::Msm(msg) => Some(msg.clone()),
                _ => None,
            })
            .collect();
        let rows = sidereon::spp_inputs_from_rtcm_msm(&msm, nav.inner.as_ref(), &opts, |s, t| {
            epochs.get(&(s, t)).copied()
        })
        .map_err(|err| map_rinex_spp_error(OP, err))?;
        let inner = rows
            .into_iter()
            .map(|r| RinexSppEpochInputs {
                epoch_index: r.epoch_index,
                epoch: r.epoch,
                inputs: r.inputs,
            })
            .collect();
        Ok(SidereonRinexSppInputs::from_core(inner))
    })
}

/// Assemble MSM messages using `SidereonRinexSppOptionsV3` (supporting custom
/// signal-policy overrides and satellite allow-lists). Release with
/// `sidereon_rinex_spp_inputs_free`.
///
/// Safety: supply live handles, `time_count` readable mappings, readable
/// `options` or NULL for defaults, and writable output.
#[no_mangle]
pub unsafe extern "C" fn sidereon_spp_inputs_from_rtcm_msm_v2(
    messages: *const SidereonRtcmMessages,
    broadcast: *const SidereonBroadcastEphemeris,
    options: *const SidereonRinexSppOptionsV3,
    times: *const SidereonRtcmSppEpochTime,
    time_count: usize,
    out_inputs: *mut *mut SidereonRinexSppInputs,
) -> SidereonStatus {
    const OP: &str = "sidereon_spp_inputs_from_rtcm_msm_v2";
    spp_handle(OP, out_inputs, "out_inputs", || {
        let nav = require_ref(broadcast, OP, "broadcast")?;
        let (msm, opts, epochs) = rtcm_assembly(OP, messages, options, times, time_count)?;
        rtcm_spp_inputs(OP, nav.inner.as_ref(), &msm, &opts, &epochs)
    })
}

type RtcmEpochTimes =
    BTreeMap<(GnssSystem, u32), (f64, sidereon::rinex::observations::ObsEpochTime)>;

unsafe fn rtcm_assembly(
    op: &str,
    messages: *const SidereonRtcmMessages,
    options: *const SidereonRinexSppOptionsV3,
    times: *const SidereonRtcmSppEpochTime,
    time_count: usize,
) -> Result<
    (
        Vec<sidereon_core::rtcm::MsmMessage>,
        sidereon::RinexSppOptions,
        RtcmEpochTimes,
    ),
    SidereonStatus,
> {
    use sidereon::rinex::observations::ObsEpochTime;
    let messages = require_ref(messages, op, "messages")?;
    let opts = spp_assembly_options_v3(op, None, options)?;
    let mut epochs = BTreeMap::new();
    for row in require_slice(times, time_count, op, "times")? {
        let system = gnss_system_from_c_code(op, "system", row.system)?;
        let e = row.epoch;
        if !row.t_rx_j2000_s.is_finite() {
            return Err(extra_invalid_arg(op, "invalid MSM receive time"));
        }
        CoreTimeScales::from_utc(e.year, e.month, e.day, e.hour, e.minute, e.second).map_err(
            |err| {
                map_rinex_spp_error(
                    op,
                    RinexSppError::Observation(CoreError::InvalidInput(err.to_string())),
                )
            },
        )?;
        let civil = ObsEpochTime {
            year: e.year,
            month: e.month as u8,
            day: e.day as u8,
            hour: e.hour as u8,
            minute: e.minute as u8,
            second: e.second,
        };
        if epochs
            .insert((system, row.epoch_time), (row.t_rx_j2000_s, civil))
            .is_some()
        {
            return Err(extra_invalid_arg(op, "duplicate MSM epoch mapping"));
        }
    }
    let msm: Vec<_> = messages
        .messages
        .iter()
        .filter_map(|m| match m {
            RtcmMessage::Msm(msg) => Some(msg.clone()),
            _ => None,
        })
        .collect();
    Ok((msm, opts, epochs))
}

fn rtcm_spp_inputs<S: sidereon_core::positioning::RinexSppAssemblySource + ?Sized>(
    op: &str,
    source: &S,
    msm: &[sidereon_core::rtcm::MsmMessage],
    options: &sidereon::RinexSppOptions,
    epochs: &RtcmEpochTimes,
) -> Result<SidereonRinexSppInputs, SidereonStatus> {
    let rows = sidereon::spp_inputs_from_rtcm_msm(msm, source, options, |system, time| {
        epochs.get(&(system, time)).copied()
    })
    .map_err(|err| map_rinex_spp_error(op, err))?;
    Ok(SidereonRinexSppInputs::from_core(
        rows.into_iter()
            .map(|row| RinexSppEpochInputs {
                epoch_index: row.epoch_index,
                epoch: row.epoch,
                inputs: row.inputs,
            })
            .collect(),
    ))
}

/// Assemble MSM messages over any ephemeris source. options, times and the
/// result follow sidereon_spp_inputs_from_rtcm_msm_v2.
///
/// The receive times of the inputs are those of times, in the time scale the
/// source is queried in. An SP3 product brings no ionosphere coefficients and
/// no GLONASS channels; source->rinex_broadcast_context adds those of a
/// navigation file.
///
/// Safety: messages must be a live handle; source must be a live reference;
/// options must be NULL or readable; times must point to time_count entries;
/// out_inputs must point to a handle pointer.
#[no_mangle]
pub unsafe extern "C" fn sidereon_spp_inputs_from_rtcm_msm_with_source(
    messages: *const SidereonRtcmMessages,
    source: *const crate::ephemeris_source::SidereonEphemerisSourceRef,
    options: *const SidereonRinexSppOptionsV3,
    times: *const SidereonRtcmSppEpochTime,
    time_count: usize,
    out_inputs: *mut *mut SidereonRinexSppInputs,
) -> SidereonStatus {
    const OP: &str = "sidereon_spp_inputs_from_rtcm_msm_with_source";
    struct Visitor<'a> {
        msm: &'a [sidereon_core::rtcm::MsmMessage],
        options: &'a sidereon::RinexSppOptions,
        epochs: &'a RtcmEpochTimes,
    }
    impl
        crate::ephemeris_source::RinexSppSourceVisitor<
            Result<SidereonRinexSppInputs, SidereonStatus>,
        > for Visitor<'_>
    {
        fn visit<S: EphemerisSource + sidereon_core::positioning::RinexSppAssemblySource>(
            self,
            source: &S,
        ) -> Result<SidereonRinexSppInputs, SidereonStatus> {
            rtcm_spp_inputs(OP, source, self.msm, self.options, self.epochs)
        }
    }
    clear_outputs!(
        [out_inputs],
        [messages, source, options, times => time_count],
        [crate::source_ranges(source)]
    );
    spp_handle(OP, out_inputs, "out_inputs", || {
        let (msm, options, epochs) = rtcm_assembly(OP, messages, options, times, time_count)?;
        crate::ephemeris_source::with_rinex_spp_assembly_source(
            OP,
            source,
            Visitor {
                msm: &msm,
                options: &options,
                epochs: &epochs,
            },
        )?
    })
}

/// Read the optional NeQuick-G coefficients retained for an assembled epoch.
/// The legacy SidereonSppInputsV2 view omits these coefficients.
///
/// Safety: inputs must be live and out writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rinex_spp_inputs_galileo_nequick(
    inputs: *const SidereonRinexSppInputs,
    index: usize,
    out: *mut SidereonGalileoNequickCoeffs,
) -> SidereonStatus {
    const OP: &str = "sidereon_rinex_spp_inputs_galileo_nequick";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        out.write(SidereonGalileoNequickCoeffs {
            present: false,
            ai0: 0.0,
            ai1: 0.0,
            ai2: 0.0,
        });
        let inputs = c_try!(require_ref(inputs, OP, "inputs"));
        let row = c_try!(rinex_spp_input_at(OP, &inputs.inner, index));
        if let Some(c) = row.inputs.galileo_nequick {
            out.write(SidereonGalileoNequickCoeffs {
                present: true,
                ai0: c.ai0,
                ai1: c.ai1,
                ai2: c.ai2,
            });
        }
        SidereonStatus::Ok
    })
}

/// Solve assembled RINEX or MSM epochs with all selected corrections, including
/// per-epoch GAL coefficients. Release with sidereon_rinex_spp_solutions_free.
///
/// Safety: handles must be live, policy readable or NULL, and output writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rinex_spp_inputs_solve(
    inputs: *const SidereonRinexSppInputs,
    broadcast: *const SidereonBroadcastEphemeris,
    with_geodetic: bool,
    policy: *const SidereonSppSolvePolicy,
    out_solutions: *mut *mut SidereonRinexSppSolutions,
) -> SidereonStatus {
    rinex_spp_inputs_solve_impl(
        "sidereon_rinex_spp_inputs_solve",
        inputs,
        broadcast,
        with_geodetic,
        policy,
        crate::ionex::default_nequick_g_arithmetic(),
        out_solutions,
    )
}

/// `sidereon_rinex_spp_inputs_solve` with a choice of the NeQuick-G arithmetic,
/// a `SidereonNequickGArithmetic` code. `sidereon_rinex_spp_inputs_solve` is
/// exact. An unknown code is refused with `SIDEREON_STATUS_INVALID_ARGUMENT`.
/// NeQuick-G is evaluated where the epochs were assembled with
/// `SIDEREON_GALILEO_IONOSPHERE_MODEL_NEQUICK_G` and the ionosphere correction.
/// Where the ionosphere is corrected without it, the fast code is refused with
/// `SIDEREON_STATUS_INVALID_ARGUMENT`.
///
/// Safety: as `sidereon_rinex_spp_inputs_solve`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rinex_spp_inputs_solve_with_nequick_g_arithmetic(
    inputs: *const SidereonRinexSppInputs,
    broadcast: *const SidereonBroadcastEphemeris,
    with_geodetic: bool,
    policy: *const SidereonSppSolvePolicy,
    nequick_g_arithmetic: u32,
    out_solutions: *mut *mut SidereonRinexSppSolutions,
) -> SidereonStatus {
    rinex_spp_inputs_solve_impl(
        "sidereon_rinex_spp_inputs_solve_with_nequick_g_arithmetic",
        inputs,
        broadcast,
        with_geodetic,
        policy,
        nequick_g_arithmetic,
        out_solutions,
    )
}

unsafe fn rinex_spp_inputs_solve_impl(
    operation: &'static str,
    inputs: *const SidereonRinexSppInputs,
    broadcast: *const SidereonBroadcastEphemeris,
    with_geodetic: bool,
    policy: *const SidereonSppSolvePolicy,
    nequick_g_arithmetic: u32,
    out_solutions: *mut *mut SidereonRinexSppSolutions,
) -> SidereonStatus {
    spp_handle(operation, out_solutions, "out_solutions", || {
        let nav = require_ref(broadcast, operation, "broadcast")?;
        let rows = &require_ref(inputs, operation, "inputs")?.inner;
        let arithmetic = nequick_g_arithmetic_from_c(operation, nequick_g_arithmetic)?;
        reject_unused_nequick_g_arithmetic(
            operation,
            arithmetic,
            nav.inner.as_ref(),
            rows.iter().map(|epoch| &epoch.inputs),
        )?;
        let policy = match policy.as_ref() {
            None => SolvePolicy::default(),
            Some(raw) => crate::solve::solve_policy_from_c(operation, raw)?,
        };
        let epochs = rows.iter().map(|e| e.inputs.clone()).collect::<Vec<_>>();
        let solutions = sidereon::positioning::solve_spp_batch_serial(
            &NequickGArithmeticSource::new(nav.inner.as_ref(), arithmetic),
            &epochs,
            with_geodetic,
            policy,
        );
        let inner = rows
            .iter()
            .zip(solutions)
            .map(|(row, solution)| RinexSppEpochSolution {
                epoch_index: row.epoch_index,
                epoch: row.epoch,
                solution,
            })
            .collect();
        Ok(SidereonRinexSppSolutions { inner })
    })
}

#[cfg(test)]
mod galileo_tests {
    use super::*;
    use sidereon::positioning::{GalileoIonosphereModel, SolvePolicyError, SppError};

    const NAV: &str = include_str!("../tests/fixtures/nav/ESBC00DNK_R_20201770000_01D_MN.rnx");

    union Storage {
        options: SidereonRinexSppOptionsV2,
        policy: SidereonSppSolvePolicy,
        time: SidereonRtcmSppEpochTime,
        inputs: *mut SidereonRinexSppInputs,
        results: *mut SidereonRinexSppSolutions,
    }

    unsafe fn navigation(nav: &str) -> *mut SidereonBroadcastEphemeris {
        let mut handle = ptr::null_mut();
        assert_eq!(
            sidereon_broadcast_ephemeris_parse_nav(nav.as_ptr(), nav.len(), &mut handle),
            SidereonStatus::Ok
        );
        handle
    }

    unsafe fn check_coefficients(
        inputs: *const SidereonRinexSppInputs,
        expected: Option<GalileoNequickCoeffs>,
    ) {
        let mut out = std::mem::MaybeUninit::uninit();
        assert_eq!(
            sidereon_rinex_spp_inputs_galileo_nequick(inputs, 0, out.as_mut_ptr()),
            SidereonStatus::Ok
        );
        let got = out.assume_init();
        assert_eq!(got.present, expected.is_some());
        if let Some(c) = expected {
            assert_eq!(
                [got.ai0, got.ai1, got.ai2].map(f64::to_bits),
                [c.ai0, c.ai1, c.ai2].map(f64::to_bits)
            );
        }
    }

    fn first_epoch() -> SidereonRinexObs {
        let text =
            include_str!("../tests/fixtures/obs/ESBC00DNK_R_20201770000_01D_30S_MO_trim.rnx");
        let end = text
            .match_indices("\n>")
            .nth(1)
            .map_or(text.len(), |(i, _)| i + 1);
        SidereonRinexObs {
            inner: RinexObs::parse(&text[..end]).unwrap(),
        }
    }

    #[test]
    fn rinex_solves_apply_overlapping_policy() {
        let obs = first_epoch();
        let mut policy = default_solve_policy();
        policy.validation.min_plausible_radius_m = 6000000.0;
        policy.validation.max_plausible_radius_m = 6000001.0;
        unsafe {
            let nav = navigation(NAV);
            let mut inputs = ptr::null_mut();
            assert_eq!(
                sidereon_spp_inputs_from_rinex_obs_v2(&obs, nav, ptr::null(), &mut inputs),
                SidereonStatus::Ok
            );
            for assembled in [true, false] {
                let mut storage = Storage { policy };
                let policy_ptr = &raw const storage.policy;
                let out = &raw mut storage.results;
                let status = if assembled {
                    sidereon_rinex_spp_inputs_solve(inputs, nav, false, policy_ptr, out)
                } else {
                    sidereon_solve_spp_from_rinex_obs_v2(
                        nav,
                        &obs,
                        ptr::null(),
                        false,
                        policy_ptr,
                        out,
                    )
                };
                assert_eq!(status, SidereonStatus::Ok);
                assert!((&(*storage.results).inner)[0].solution.is_err());
                sidereon_rinex_spp_solutions_free(storage.results);
            }
            sidereon_rinex_spp_inputs_free(inputs);
            sidereon_broadcast_ephemeris_free(nav);
        }
    }

    #[test]
    fn galileo_rinex_preserves_coefficients_and_solution() {
        let obs = first_epoch();
        let mut opts = sidereon_rinex_spp_options_v2_default();
        unsafe {
            let broadcast = navigation(NAV);
            let source = (*broadcast).inner.as_ref();
            let mut inputs = ptr::null_mut();
            let mut results = ptr::null_mut();
            assert_eq!(
                sidereon_spp_inputs_from_rinex_obs_v2(&obs, broadcast, &opts, &mut inputs),
                SidereonStatus::Ok
            );
            // The default takes the coefficients of the product, and the GPS set where stated.
            check_coefficients(inputs, Some(source.iono_corrections().galileo.unwrap()));
            sidereon_rinex_spp_inputs_free(inputs);
            opts.galileo_ionosphere = SidereonGalileoIonosphereModel::GpsKlobuchar as u32;
            assert_eq!(
                sidereon_spp_inputs_from_rinex_obs_v2(&obs, broadcast, &opts, &mut inputs),
                SidereonStatus::Ok
            );
            check_coefficients(inputs, Some(GalileoNequickCoeffs::USE_GPS_KLOBUCHAR));
            sidereon_rinex_spp_inputs_free(inputs);
            opts.galileo_ionosphere = SidereonGalileoIonosphereModel::NequickG as u32;
            let reference = RinexSppOptions::default_for(&obs.inner)
                .unwrap()
                .with_galileo_ionosphere(GalileoIonosphereModel::NequickG);
            let expected = sidereon::solve_spp_from_rinex_obs(
                source,
                &obs.inner,
                &reference,
                false,
                SolvePolicy::default(),
            )
            .unwrap();
            let clock = expected[0].solution.as_ref().unwrap().rx_clock_s.to_bits();
            assert_eq!(
                sidereon_spp_inputs_from_rinex_obs_v2(&obs, broadcast, &opts, &mut inputs),
                SidereonStatus::Ok
            );
            check_coefficients(inputs, Some(source.iono_corrections().galileo.unwrap()));
            assert_eq!(
                sidereon_rinex_spp_inputs_solve(
                    inputs,
                    broadcast,
                    false,
                    ptr::null(),
                    &mut results
                ),
                SidereonStatus::Ok
            );
            assert_eq!(
                (&(*results).inner)[0]
                    .solution
                    .as_ref()
                    .unwrap()
                    .rx_clock_s
                    .to_bits(),
                clock
            );
            sidereon_rinex_spp_solutions_free(results);
            sidereon_rinex_spp_inputs_free(inputs);
            assert_eq!(
                sidereon_solve_spp_from_rinex_obs_v2(
                    broadcast,
                    &obs,
                    &opts,
                    false,
                    ptr::null(),
                    &mut results
                ),
                SidereonStatus::Ok
            );
            assert_eq!(
                (&(*results).inner)[0]
                    .solution
                    .as_ref()
                    .unwrap()
                    .rx_clock_s
                    .to_bits(),
                clock
            );
            sidereon_rinex_spp_solutions_free(results);
            sidereon_broadcast_ephemeris_free(broadcast);

            let stripped = NAV
                .lines()
                .filter(|line| !line.starts_with("GAL "))
                .collect::<Vec<_>>()
                .join("\n");
            let missing = navigation(&stripped);
            let mut storage = Storage { options: opts };
            assert_eq!(
                sidereon_spp_inputs_from_rinex_obs_v2(
                    &obs,
                    missing,
                    &raw const storage.options,
                    &raw mut storage.inputs
                ),
                SidereonStatus::InvalidArgument
            );
            assert!(storage.inputs.is_null());
            let (_, payload) = crate::engine_error::snapshot_engine_error_for_test().unwrap();
            let error: serde_json::Value = serde_json::from_str(&payload).unwrap();
            assert_eq!(
                error["error"]["kind"],
                "missing_galileo_nequick_coefficients"
            );
            assert_eq!(
                error["error"]["fields"]["epoch_index"],
                expected[0].epoch_index
            );
            storage.options = opts;
            assert_eq!(
                sidereon_solve_spp_from_rinex_obs_v2(
                    missing,
                    &obs,
                    &raw const storage.options,
                    false,
                    ptr::null(),
                    &raw mut storage.results
                ),
                SidereonStatus::InvalidArgument
            );
            assert!(storage.results.is_null());
            opts.base.ionosphere = false;
            assert_eq!(
                sidereon_spp_inputs_from_rinex_obs_v2(&obs, missing, &opts, &mut inputs),
                SidereonStatus::Ok
            );
            check_coefficients(inputs, None);
            sidereon_rinex_spp_inputs_free(inputs);
            sidereon_broadcast_ephemeris_free(missing);
        }
    }

    fn galileo_msm(station: u16, satellite: u8) -> RtcmMsmMessage {
        RtcmMsmMessage {
            message_number: 1094,
            system: GnssSystem::Galileo,
            kind: RtcmMsmKind::Msm4,
            header: core_rtcm::MsmHeader {
                reference_station_id: station,
                epoch_time: 12345,
                multiple_message: false,
                iods: 0,
                reserved: 0,
                clock_steering: 0,
                external_clock: 0,
                divergence_free_smoothing: false,
                smoothing_interval: 0,
            },
            signal_mask: 0x4000_0000,
            satellites: vec![RtcmMsmSatellite {
                id: satellite,
                rough_range_ms: Some(85),
                rough_range_mod1: 350,
                extended_info: None,
                rough_phase_range_rate_m_s: None,
            }],
            signals: vec![RtcmMsmSignal {
                satellite_id: satellite,
                signal_id: 2,
                fine_pseudorange: Some(13),
                lock_time_indicator: Some(0),
                half_cycle_ambiguity: Some(false),
                cnr: Some(0),
                fine_phase_range: Some(0),
                fine_phase_range_rate: None,
            }],
            trailing_bits: Vec::new(),
        }
    }

    #[test]
    fn msm_keeps_receivers_separate() {
        let messages = SidereonRtcmMessages {
            messages: vec![
                RtcmMessage::Msm(galileo_msm(2, 2)),
                RtcmMessage::Msm(galileo_msm(1, 1)),
            ],
        };
        let time = SidereonRtcmSppEpochTime {
            system: SidereonGnssSystem::Galileo as u32,
            epoch_time: 12345,
            t_rx_j2000_s: 646315212.345,
            epoch: SidereonCalendarEpoch {
                year: 2020,
                month: 6,
                day: 25,
                hour: 0,
                minute: 0,
                second: 12.345,
            },
        };
        unsafe {
            let nav = navigation(NAV);
            let mut out = ptr::null_mut();
            assert_eq!(
                sidereon_spp_inputs_from_rtcm_msm(&messages, nav, ptr::null(), &time, 1, &mut out),
                SidereonStatus::Ok
            );
            let rows = &(*out).inner;
            assert_eq!(rows.len(), 2);
            for (i, (row, satellite)) in rows.iter().zip(["E02", "E01"]).enumerate() {
                assert_eq!(row.epoch_index, i);
                assert_eq!(row.inputs.observations.len(), 1);
                assert_eq!(
                    row.inputs.observations[0].satellite_id,
                    satellite.parse().unwrap()
                );
            }
            // The same rows over a reference to the navigation product.
            let mut source = std::mem::MaybeUninit::uninit();
            assert_eq!(
                crate::ephemeris_source::sidereon_ephemeris_source_ref_broadcast(
                    nav,
                    source.as_mut_ptr()
                ),
                SidereonStatus::Ok
            );
            let mut over_source = ptr::null_mut();
            assert_eq!(
                sidereon_spp_inputs_from_rtcm_msm_with_source(
                    &messages,
                    &source.assume_init(),
                    ptr::null(),
                    &time,
                    1,
                    &mut over_source
                ),
                SidereonStatus::Ok
            );
            assert_eq!(
                format!("{:?}", (*over_source).inner),
                format!("{:?}", (*out).inner)
            );
            sidereon_rinex_spp_inputs_free(over_source);
            sidereon_rinex_spp_inputs_free(out);
            sidereon_broadcast_ephemeris_free(nav);
        }
    }

    /// Epochs of an RTCM message over an SBAS-corrected source have its grid and no
    /// coefficients in the inputs handed out.
    #[test]
    fn msm_epochs_take_the_grid_of_an_sbas_corrected_source() {
        use crate::sbas_source_ionosphere_tests::{store, Scene};
        let messages = SidereonRtcmMessages {
            messages: vec![RtcmMessage::Msm(galileo_msm(1, 1))],
        };
        let time = SidereonRtcmSppEpochTime {
            system: SidereonGnssSystem::Galileo as u32,
            epoch_time: 12345,
            t_rx_j2000_s: 646315212.345,
            epoch: SidereonCalendarEpoch {
                year: 2020,
                month: 6,
                day: 25,
                hour: 0,
                minute: 0,
                second: 12.345,
            },
        };
        let scene = Scene::new();
        let store = store(time.t_rx_j2000_s - 10.0);
        for (source, has_grid) in [
            (scene.corrected(&store), true),
            (scene.uncorrected(), false),
        ] {
            unsafe {
                let mut out = ptr::null_mut();
                assert_eq!(
                    sidereon_spp_inputs_from_rtcm_msm_with_source(
                        &messages,
                        &source,
                        ptr::null(),
                        &time,
                        1,
                        &mut out
                    ),
                    SidereonStatus::Ok
                );
                let mut row = std::mem::MaybeUninit::uninit();
                assert_eq!(
                    sidereon_rinex_spp_inputs_epoch_inputs_v3(out, 0, row.as_mut_ptr()),
                    SidereonStatus::Ok
                );
                let row = row.assume_init();
                assert_eq!(!row.sbas_iono.is_null(), has_grid);
                assert_eq!(row.galileo_nequick.present, !has_grid);
                assert_eq!(row.base.base.klobuchar_alpha == [0.0; 4], has_grid);
                sidereon_rinex_spp_inputs_free(out);
            }
        }
    }

    #[test]
    fn msm_epoch_mapping_keeps_galileo_model_and_range() {
        let msg = galileo_msm(1, 1);
        let messages = SidereonRtcmMessages {
            messages: vec![RtcmMessage::Msm(msg.clone())],
        };
        let time = SidereonRtcmSppEpochTime {
            system: SidereonGnssSystem::Galileo as u32,
            epoch_time: 12345,
            t_rx_j2000_s: 646315212.345,
            epoch: SidereonCalendarEpoch {
                year: 2020,
                month: 6,
                day: 25,
                hour: 0,
                minute: 0,
                second: 12.345,
            },
        };
        let mut opts = sidereon_rinex_spp_options_v2_default();
        opts.galileo_ionosphere = SidereonGalileoIonosphereModel::NequickG as u32;
        let reference = RinexSppOptions::new(RinexSignalPolicy::default_for(3.05).unwrap())
            .with_galileo_ionosphere(GalileoIonosphereModel::NequickG);
        unsafe {
            let nav = navigation(NAV);
            let expected = sidereon::spp_inputs_from_rtcm_msm(
                &[msg],
                (*nav).inner.as_ref(),
                &reference,
                |_, _| {
                    Some((
                        time.t_rx_j2000_s,
                        sidereon::rinex::observations::ObsEpochTime {
                            year: 2020,
                            month: 6,
                            day: 25,
                            hour: 0,
                            minute: 0,
                            second: 12.345,
                        },
                    ))
                },
            )
            .unwrap();
            for reuse_time in [true, false] {
                let mut storage = if reuse_time {
                    Storage { time }
                } else {
                    Storage { options: opts }
                };
                let mapping = if reuse_time {
                    &raw const storage.time
                } else {
                    &time
                };
                let options = if reuse_time {
                    &opts
                } else {
                    &raw const storage.options
                };
                assert_eq!(
                    sidereon_spp_inputs_from_rtcm_msm(
                        &messages,
                        nav,
                        options,
                        mapping,
                        1,
                        &raw mut storage.inputs
                    ),
                    SidereonStatus::Ok
                );
                let out = storage.inputs;
                assert_eq!((*out).inner.len(), expected.len());
                check_coefficients(out, Some(expected[0].inputs.galileo_nequick.unwrap()));
                let got = &(&(*out).inner)[0].inputs;
                assert_eq!(
                    got.observations[0].pseudorange_m.to_bits(),
                    expected[0].inputs.observations[0].pseudorange_m.to_bits()
                );
                sidereon_rinex_spp_inputs_free(out);
            }
            let mut out = ptr::null_mut();
            let historical = SidereonRtcmSppEpochTime {
                epoch: SidereonCalendarEpoch {
                    year: 1961,
                    month: 7,
                    day: 31,
                    hour: 23,
                    minute: 59,
                    second: 59.97,
                },
                ..time
            };
            assert_eq!(
                sidereon_spp_inputs_from_rtcm_msm(
                    &messages,
                    nav,
                    ptr::null(),
                    &historical,
                    1,
                    &mut out
                ),
                SidereonStatus::InvalidArgument
            );
            assert!(out.is_null());
            let (info, payload) = crate::engine_error::snapshot_engine_error_for_test().unwrap();
            assert_eq!(
                info.family,
                crate::engine_error::SidereonEngineErrorFamily::RinexSpp
            );
            let detail: serde_json::Value = serde_json::from_str(&payload).unwrap();
            assert_eq!(detail["error"]["kind"], "observation");
            assert_eq!(detail["error"]["fields"]["cause"]["kind"], "invalid_input");
            let mut before_skip = historical;
            before_skip.epoch.second = 59.94;
            assert_eq!(
                sidereon_spp_inputs_from_rtcm_msm(
                    &messages,
                    nav,
                    ptr::null(),
                    &before_skip,
                    1,
                    &mut out
                ),
                SidereonStatus::Ok
            );
            assert_eq!(
                (&(*out).inner)[0].epoch.second.to_bits(),
                59.94_f64.to_bits()
            );
            sidereon_rinex_spp_inputs_free(out);
            for (year, month, day, hour, minute, second, valid) in [
                (2016, 12, 31, 23, 59, 60.0, true),
                (2020, 6, 25, 23, 59, 60.0_f64.next_down(), true),
                (2020, 6, 25, 0, 0, 60.0, false),
                (2020, 6, 25, 23, 59, 60.0, false),
            ] {
                let row = SidereonRtcmSppEpochTime {
                    epoch: SidereonCalendarEpoch {
                        year,
                        month,
                        day,
                        hour,
                        minute,
                        second,
                    },
                    ..time
                };
                let status =
                    sidereon_spp_inputs_from_rtcm_msm(&messages, nav, &opts, &row, 1, &mut out);
                if valid {
                    assert_eq!(status, SidereonStatus::Ok);
                    let input = &(&(*out).inner)[0];
                    assert_eq!(input.epoch.second.to_bits(), second.to_bits());
                    assert_eq!(
                        input.inputs.t_rx_j2000_s.to_bits(),
                        row.t_rx_j2000_s.to_bits()
                    );
                    assert_eq!(
                        input.inputs.t_rx_second_of_day_s.to_bits(),
                        86400.0_f64.next_down().to_bits()
                    );
                    let mut solutions = ptr::null_mut();
                    assert_eq!(
                        sidereon_rinex_spp_inputs_solve(
                            out,
                            nav,
                            false,
                            ptr::null(),
                            &mut solutions
                        ),
                        SidereonStatus::Ok
                    );
                    let solution = &(&(*solutions).inner)[0];
                    assert_eq!(solution.epoch.second.to_bits(), second.to_bits());
                    assert!(matches!(
                        solution.solution,
                        Err(SolvePolicyError::Solve(SppError::TooFewSatellites { .. }))
                    ));
                    sidereon_rinex_spp_solutions_free(solutions);
                    sidereon_rinex_spp_inputs_free(out);
                } else {
                    assert_eq!(status, SidereonStatus::InvalidArgument);
                    assert!(out.is_null());
                }
            }
            sidereon_broadcast_ephemeris_free(nav);
        }
    }

    #[test]
    fn rinex_obs_spp_with_source_matches_core_for_sp3_broadcast_and_context() {
        use crate::ephemeris_source::{
            sidereon_ephemeris_source_ref_broadcast,
            sidereon_ephemeris_source_ref_set_rinex_broadcast_context,
            sidereon_ephemeris_source_ref_sp3, SidereonEphemerisSourceRef,
        };
        use sidereon_core::positioning::RinexSppSource;
        use std::mem::MaybeUninit;

        let manifest = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let sp3_bytes =
            std::fs::read(manifest.join("tests/fixtures/sp3/made_up_day_20201770000_01D_05M.sp3"))
                .expect("read SP3");
        let nav_bytes =
            std::fs::read(manifest.join("tests/fixtures/nav/ESBC00DNK_R_20201770000_01D_MN.rnx"))
                .expect("read NAV");
        let obs_bytes = std::fs::read(
            manifest.join("tests/fixtures/obs/ESBC00DNK_R_20201770000_01D_30S_MO_trim.rnx"),
        )
        .expect("read OBS");

        unsafe {
            let mut sp3: *mut SidereonSp3 = ptr::null_mut();
            let mut nav: *mut SidereonBroadcastEphemeris = ptr::null_mut();
            let mut obs: *mut SidereonRinexObs = ptr::null_mut();
            assert_eq!(
                sidereon_sp3_load(sp3_bytes.as_ptr(), sp3_bytes.len(), &mut sp3),
                SidereonStatus::Ok
            );
            assert_eq!(
                sidereon_broadcast_ephemeris_parse_nav(
                    nav_bytes.as_ptr(),
                    nav_bytes.len(),
                    &mut nav
                ),
                SidereonStatus::Ok
            );
            assert_eq!(
                sidereon_rinex_obs_parse(obs_bytes.as_ptr(), obs_bytes.len(), &mut obs),
                SidereonStatus::Ok
            );
            (*obs).inner.epochs.truncate(2);

            let core_opts =
                sidereon::RinexSppOptions::default_for(&(*obs).inner).expect("default_for");

            // 1. SP3 source directly
            let mut sp3_ref = MaybeUninit::<SidereonEphemerisSourceRef>::uninit();
            assert_eq!(
                sidereon_ephemeris_source_ref_sp3(sp3, sp3_ref.as_mut_ptr()),
                SidereonStatus::Ok
            );
            let mut sp3_ref = sp3_ref.assume_init();

            let mut c_sp3_inputs: *mut SidereonRinexSppInputs = ptr::null_mut();
            assert_eq!(
                sidereon_spp_inputs_from_rinex_obs_with_source(
                    obs,
                    &sp3_ref,
                    ptr::null(),
                    &mut c_sp3_inputs
                ),
                SidereonStatus::Ok
            );
            let core_sp3_inputs =
                sidereon::spp_inputs_from_rinex_obs(&(*obs).inner, &(*sp3).inner, &core_opts)
                    .expect("core sp3 inputs");
            assert_eq!((*c_sp3_inputs).inner.len(), core_sp3_inputs.len());
            assert_eq!(
                (&(*c_sp3_inputs).inner)[0].inputs.observations.len(),
                core_sp3_inputs[0].inputs.observations.len()
            );

            let mut c_sp3_sols: *mut SidereonRinexSppSolutions = ptr::null_mut();
            assert_eq!(
                sidereon_solve_spp_from_rinex_obs_with_source(
                    &sp3_ref,
                    obs,
                    ptr::null(),
                    true,
                    ptr::null(),
                    &mut c_sp3_sols
                ),
                SidereonStatus::Ok
            );
            let core_sp3_sols = sidereon::solve_spp_from_rinex_obs(
                &(*sp3).inner,
                &(*obs).inner,
                &core_opts,
                true,
                SolvePolicy::default(),
            )
            .expect("core sp3 solve");
            assert_eq!((*c_sp3_sols).inner.len(), core_sp3_sols.len());
            for (got, exp) in (*c_sp3_sols).inner.iter().zip(&core_sp3_sols) {
                match (&got.solution, &exp.solution) {
                    (Ok(g), Ok(e)) => {
                        assert_eq!(g.position.x_m.to_bits(), e.position.x_m.to_bits());
                        assert_eq!(g.position.y_m.to_bits(), e.position.y_m.to_bits());
                        assert_eq!(g.position.z_m.to_bits(), e.position.z_m.to_bits());
                    }
                    (Err(_), Err(_)) => {}
                    _ => panic!("SP3 rinex spp outcome mismatch"),
                }
            }

            // 2. SP3 source wrapped with broadcast context (RinexSppSource::with_broadcast_context)
            assert_eq!(
                sidereon_ephemeris_source_ref_set_rinex_broadcast_context(&mut sp3_ref, nav),
                SidereonStatus::Ok
            );
            let mut c_ctx_sols: *mut SidereonRinexSppSolutions = ptr::null_mut();
            assert_eq!(
                sidereon_solve_spp_from_rinex_obs_with_source(
                    &sp3_ref,
                    obs,
                    ptr::null(),
                    true,
                    ptr::null(),
                    &mut c_ctx_sols
                ),
                SidereonStatus::Ok
            );
            let core_ctx =
                RinexSppSource::with_broadcast_context(&(*sp3).inner, (*nav).inner.as_ref());
            let core_ctx_sols = sidereon::solve_spp_from_rinex_obs(
                &core_ctx,
                &(*obs).inner,
                &core_opts,
                true,
                SolvePolicy::default(),
            )
            .expect("core ctx solve");
            for (got, exp) in (*c_ctx_sols).inner.iter().zip(&core_ctx_sols) {
                let g = got.solution.as_ref().expect("got ctx ok");
                let e = exp.solution.as_ref().expect("exp ctx ok");
                assert_eq!(g.position.x_m.to_bits(), e.position.x_m.to_bits());
                assert_eq!(g.position.y_m.to_bits(), e.position.y_m.to_bits());
                assert_eq!(g.position.z_m.to_bits(), e.position.z_m.to_bits());
            }

            // 3. Broadcast source directly
            let mut nav_ref = MaybeUninit::<SidereonEphemerisSourceRef>::uninit();
            assert_eq!(
                sidereon_ephemeris_source_ref_broadcast(nav, nav_ref.as_mut_ptr()),
                SidereonStatus::Ok
            );
            let nav_ref = nav_ref.assume_init();
            let mut c_nav_sols: *mut SidereonRinexSppSolutions = ptr::null_mut();
            assert_eq!(
                sidereon_solve_spp_from_rinex_obs_with_source(
                    &nav_ref,
                    obs,
                    ptr::null(),
                    true,
                    ptr::null(),
                    &mut c_nav_sols
                ),
                SidereonStatus::Ok
            );
            let core_nav_sols = sidereon::solve_spp_from_rinex_obs(
                (*nav).inner.as_ref(),
                &(*obs).inner,
                &core_opts,
                true,
                SolvePolicy::default(),
            )
            .expect("core nav solve");
            for (got, exp) in (*c_nav_sols).inner.iter().zip(&core_nav_sols) {
                let g = got.solution.as_ref().expect("got nav ok");
                let e = exp.solution.as_ref().expect("exp nav ok");
                assert_eq!(g.position.x_m.to_bits(), e.position.x_m.to_bits());
                assert_eq!(g.position.y_m.to_bits(), e.position.y_m.to_bits());
                assert_eq!(g.position.z_m.to_bits(), e.position.z_m.to_bits());
            }

            sidereon_rinex_spp_inputs_free(c_sp3_inputs);
            sidereon_rinex_spp_solutions_free(c_sp3_sols);
            sidereon_rinex_spp_solutions_free(c_ctx_sols);
            sidereon_rinex_spp_solutions_free(c_nav_sols);
            sidereon_rinex_obs_free(obs);
            sidereon_broadcast_ephemeris_free(nav);
            sidereon_sp3_free(sp3);
        }
    }

    #[test]
    fn rinex_obs_spp_with_source_v2_nequick_g_matches_core() {
        use crate::ephemeris_source::{
            sidereon_ephemeris_source_ref_set_rinex_broadcast_context,
            sidereon_ephemeris_source_ref_sp3, SidereonEphemerisSourceRef,
        };
        use sidereon::positioning::GalileoIonosphereModel;
        use sidereon_core::positioning::RinexSppSource;
        use std::mem::MaybeUninit;

        let manifest = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let sp3_bytes =
            std::fs::read(manifest.join("tests/fixtures/sp3/made_up_day_20201770000_01D_05M.sp3"))
                .expect("read SP3");
        let nav_bytes =
            std::fs::read(manifest.join("tests/fixtures/nav/ESBC00DNK_R_20201770000_01D_MN.rnx"))
                .expect("read NAV");
        let obs_bytes = std::fs::read(
            manifest.join("tests/fixtures/obs/ESBC00DNK_R_20201770000_01D_30S_MO_trim.rnx"),
        )
        .expect("read OBS");

        unsafe {
            let mut sp3: *mut SidereonSp3 = ptr::null_mut();
            let mut nav: *mut SidereonBroadcastEphemeris = ptr::null_mut();
            let mut obs: *mut SidereonRinexObs = ptr::null_mut();
            assert_eq!(
                sidereon_sp3_load(sp3_bytes.as_ptr(), sp3_bytes.len(), &mut sp3),
                SidereonStatus::Ok
            );
            assert_eq!(
                sidereon_broadcast_ephemeris_parse_nav(
                    nav_bytes.as_ptr(),
                    nav_bytes.len(),
                    &mut nav
                ),
                SidereonStatus::Ok
            );
            assert_eq!(
                sidereon_rinex_obs_parse(obs_bytes.as_ptr(), obs_bytes.len(), &mut obs),
                SidereonStatus::Ok
            );
            (*obs).inner.epochs.truncate(2);

            let mut sp3_ctx_ref = MaybeUninit::<SidereonEphemerisSourceRef>::uninit();
            assert_eq!(
                sidereon_ephemeris_source_ref_sp3(sp3, sp3_ctx_ref.as_mut_ptr()),
                SidereonStatus::Ok
            );
            let mut sp3_ctx_ref = sp3_ctx_ref.assume_init();
            assert_eq!(
                sidereon_ephemeris_source_ref_set_rinex_broadcast_context(&mut sp3_ctx_ref, nav),
                SidereonStatus::Ok
            );

            let mut opts_v2 = sidereon_rinex_spp_options_v2_default();
            opts_v2.galileo_ionosphere = SidereonGalileoIonosphereModel::NequickG as u32;

            let core_opts = sidereon::RinexSppOptions::default_for(&(*obs).inner)
                .expect("default_for")
                .with_galileo_ionosphere(GalileoIonosphereModel::NequickG);
            let core_ctx =
                RinexSppSource::with_broadcast_context(&(*sp3).inner, (*nav).inner.as_ref());

            let mut c_inputs: *mut SidereonRinexSppInputs = ptr::null_mut();
            assert_eq!(
                sidereon_spp_inputs_from_rinex_obs_with_source_v2(
                    obs,
                    &sp3_ctx_ref,
                    &opts_v2,
                    &mut c_inputs
                ),
                SidereonStatus::Ok
            );
            let core_inputs =
                sidereon::spp_inputs_from_rinex_obs(&(*obs).inner, &core_ctx, &core_opts)
                    .expect("core nequick inputs");
            assert_eq!((*c_inputs).inner.len(), core_inputs.len());
            assert!(core_inputs[0].inputs.galileo_nequick.is_some());
            assert_eq!(
                (&(*c_inputs).inner)[0].inputs.galileo_nequick,
                core_inputs[0].inputs.galileo_nequick
            );

            let mut c_sols: *mut SidereonRinexSppSolutions = ptr::null_mut();
            assert_eq!(
                sidereon_solve_spp_from_rinex_obs_with_source_v2(
                    &sp3_ctx_ref,
                    obs,
                    &opts_v2,
                    true,
                    ptr::null(),
                    &mut c_sols
                ),
                SidereonStatus::Ok
            );
            let core_sols = sidereon::solve_spp_from_rinex_obs(
                &core_ctx,
                &(*obs).inner,
                &core_opts,
                true,
                SolvePolicy::default(),
            )
            .expect("core nequick solve");

            // Confirm NeQuick-G differs from GpsKlobuchar on this Galileo-bearing fixture.
            let mut opts_klob = sidereon_rinex_spp_options_v2_default();
            opts_klob.galileo_ionosphere = SidereonGalileoIonosphereModel::GpsKlobuchar as u32;
            let mut c_klob_sols: *mut SidereonRinexSppSolutions = ptr::null_mut();
            assert_eq!(
                sidereon_solve_spp_from_rinex_obs_with_source_v2(
                    &sp3_ctx_ref,
                    obs,
                    &opts_klob,
                    true,
                    ptr::null(),
                    &mut c_klob_sols
                ),
                SidereonStatus::Ok
            );

            for ((got, exp), klob) in (*c_sols)
                .inner
                .iter()
                .zip(&core_sols)
                .zip(&(*c_klob_sols).inner)
            {
                let g = got.solution.as_ref().expect("got nequick ok");
                let e = exp.solution.as_ref().expect("exp nequick ok");
                let k = klob.solution.as_ref().expect("klob ok");
                assert_eq!(g.position.x_m.to_bits(), e.position.x_m.to_bits());
                assert_eq!(g.position.y_m.to_bits(), e.position.y_m.to_bits());
                assert_eq!(g.position.z_m.to_bits(), e.position.z_m.to_bits());
                assert_ne!(
                    (
                        g.position.x_m.to_bits(),
                        g.position.y_m.to_bits(),
                        g.position.z_m.to_bits(),
                    ),
                    (
                        k.position.x_m.to_bits(),
                        k.position.y_m.to_bits(),
                        k.position.z_m.to_bits(),
                    )
                );
            }

            // Invalid Galileo ionosphere model is rejected.
            let mut bad_opts = sidereon_rinex_spp_options_v2_default();
            bad_opts.galileo_ionosphere = 99;
            let mut bad_inputs: *mut SidereonRinexSppInputs = ptr::null_mut();
            assert_eq!(
                sidereon_spp_inputs_from_rinex_obs_with_source_v2(
                    obs,
                    &sp3_ctx_ref,
                    &bad_opts,
                    &mut bad_inputs
                ),
                SidereonStatus::InvalidArgument
            );
            assert!(bad_inputs.is_null());

            sidereon_rinex_spp_inputs_free(c_inputs);
            sidereon_rinex_spp_solutions_free(c_sols);
            sidereon_rinex_spp_solutions_free(c_klob_sols);
            sidereon_rinex_obs_free(obs);
            sidereon_broadcast_ephemeris_free(nav);
            sidereon_sp3_free(sp3);
        }
    }
}

use sidereon_core::positioning::{
    solve_with_doppler_velocity_with_policy, solve_with_placement_pseudoranges_and_policy,
    DopplerEarthRotation, DopplerVelocityOptions, SppPlacementOptions,
};

#[repr(u32)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub enum SidereonDopplerEarthRotation {
    RtklibResdop = 0,
    RangeDerivative = 1,
}

#[repr(C)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub struct SidereonDopplerVelocityOptionsV1 {
    /// SidereonDopplerEarthRotation code.
    pub earth_rotation: u32,
}

/// The engine's defaults, which NULL options select too. A struct filled with
/// zeros states SIDEREON_DOPPLER_EARTH_ROTATION_RTKLIB_RESDOP.
#[no_mangle]
pub extern "C" fn sidereon_doppler_velocity_options_v1_default() -> SidereonDopplerVelocityOptionsV1
{
    SidereonDopplerVelocityOptionsV1 {
        earth_rotation: match DopplerVelocityOptions::default().earth_rotation {
            DopplerEarthRotation::RangeDerivative => SidereonDopplerEarthRotation::RangeDerivative,
            _ => SidereonDopplerEarthRotation::RtklibResdop,
        } as u32,
    }
}

pub(crate) fn doppler_options_from_c(
    op: &str,
    options: Option<&SidereonDopplerVelocityOptionsV1>,
) -> Result<DopplerVelocityOptions, SidereonStatus> {
    let Some(options) = options else {
        return Ok(DopplerVelocityOptions::default());
    };
    let model = match options.earth_rotation {
        0 => DopplerEarthRotation::RtklibResdop,
        1 => DopplerEarthRotation::RangeDerivative,
        _ => {
            return Err(extra_invalid_arg(
                op,
                "invalid Doppler Earth rotation convention",
            ))
        }
    };
    Ok(DopplerVelocityOptions::default().with_earth_rotation(model))
}

/// Solve SPP and Doppler velocity with an explicit Earth rotation convention.
/// NULL options select the derivative of the range.
///
/// `inputs->policy` applies to the position. One it refuses gives
/// `SIDEREON_STATUS_SOLVE` and no solution.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_spp_with_doppler_velocity_v2(
    sp3: *const SidereonSp3,
    inputs: *const SidereonSppInputsV2,
    doppler_observations: *const SidereonSppDopplerObservation,
    doppler_count: usize,
    options: *const SidereonDopplerVelocityOptionsV1,
    out_solution: *mut *mut SidereonSppDopplerSolution,
) -> SidereonStatus {
    const OP: &str = "sidereon_solve_spp_with_doppler_velocity_v2";
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_solution = c_try!(require_out(out_solution, OP, "out_solution"));
        *out_solution = ptr::null_mut();
        let config = c_try!(doppler_options_from_c(OP, options.as_ref()));
        let source = c_try!(require_ref(sp3, OP, "sp3"));
        solve_spp_with_doppler_common(
            OP,
            &source.inner,
            inputs,
            doppler_observations,
            doppler_count,
            out_solution,
            config,
        )
    })
}

/// Solve SPP and Doppler velocity with an explicit Earth rotation convention.
/// NULL options select the derivative of the range.
///
/// `inputs->policy` applies to the position. One it refuses gives
/// `SIDEREON_STATUS_SOLVE` and no solution.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_broadcast_with_doppler_velocity_v2(
    broadcast: *const SidereonBroadcastEphemeris,
    inputs: *const SidereonSppInputsV2,
    doppler_observations: *const SidereonSppDopplerObservation,
    doppler_count: usize,
    options: *const SidereonDopplerVelocityOptionsV1,
    out_solution: *mut *mut SidereonSppDopplerSolution,
) -> SidereonStatus {
    const OP: &str = "sidereon_solve_broadcast_with_doppler_velocity_v2";
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_solution = c_try!(require_out(out_solution, OP, "out_solution"));
        *out_solution = ptr::null_mut();
        let config = c_try!(doppler_options_from_c(OP, options.as_ref()));
        let source = c_try!(require_ref(broadcast, OP, "broadcast"));
        solve_spp_with_doppler_common(
            OP,
            source.inner.as_ref(),
            inputs,
            doppler_observations,
            doppler_count,
            out_solution,
            config,
        )
    })
}

/// Solve SPP and Doppler velocity from an SP3 source using `SidereonSppInputsV3`
/// (exposing Galileo NeQuick-G, SBAS iono grid, QZSS clock model, and
/// troposphere model) and explicit Doppler Earth-rotation options. NULL options
/// select the derivative of the range.
///
/// `inputs->base.policy` applies to the position. One it refuses gives
/// `SIDEREON_STATUS_SOLVE` and no solution.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_spp_with_doppler_velocity_v3(
    sp3: *const SidereonSp3,
    inputs: *const SidereonSppInputsV3,
    doppler_observations: *const SidereonSppDopplerObservation,
    doppler_count: usize,
    options: *const SidereonDopplerVelocityOptionsV1,
    out_solution: *mut *mut SidereonSppDopplerSolution,
) -> SidereonStatus {
    solve_spp_with_doppler_velocity_v3_impl(
        "sidereon_solve_spp_with_doppler_velocity_v3",
        sp3,
        inputs,
        doppler_observations,
        doppler_count,
        options,
        crate::ionex::default_nequick_g_arithmetic(),
        out_solution,
    )
}

/// `sidereon_solve_spp_with_doppler_velocity_v3` with a choice of the NeQuick-G
/// arithmetic, a `SidereonNequickGArithmetic` code.
/// `sidereon_solve_spp_with_doppler_velocity_v3` is exact. An unknown code is
/// refused with `SIDEREON_STATUS_INVALID_ARGUMENT`. NeQuick-G is evaluated
/// where `inputs.galileo_nequick.present` is set, the ionosphere is corrected
/// and no SBAS grid is given. Where the ionosphere is corrected without it, the
/// fast code is refused with `SIDEREON_STATUS_INVALID_ARGUMENT`.
///
/// Safety: as `sidereon_solve_spp_with_doppler_velocity_v3`.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_solve_spp_with_doppler_velocity_v3_with_nequick_g_arithmetic(
    sp3: *const SidereonSp3,
    inputs: *const SidereonSppInputsV3,
    doppler_observations: *const SidereonSppDopplerObservation,
    doppler_count: usize,
    options: *const SidereonDopplerVelocityOptionsV1,
    nequick_g_arithmetic: u32,
    out_solution: *mut *mut SidereonSppDopplerSolution,
) -> SidereonStatus {
    solve_spp_with_doppler_velocity_v3_impl(
        "sidereon_solve_spp_with_doppler_velocity_v3_with_nequick_g_arithmetic",
        sp3,
        inputs,
        doppler_observations,
        doppler_count,
        options,
        nequick_g_arithmetic,
        out_solution,
    )
}

#[allow(clippy::too_many_arguments)]
unsafe fn solve_spp_with_doppler_velocity_v3_impl(
    operation: &'static str,
    sp3: *const SidereonSp3,
    inputs: *const SidereonSppInputsV3,
    doppler_observations: *const SidereonSppDopplerObservation,
    doppler_count: usize,
    options: *const SidereonDopplerVelocityOptionsV1,
    nequick_g_arithmetic: u32,
    out_solution: *mut *mut SidereonSppDopplerSolution,
) -> SidereonStatus {
    crate::engine_error::engine_error_operation_boundary(operation, SidereonStatus::Panic, || {
        let out_solution = c_try!(require_out(out_solution, operation, "out_solution"));
        *out_solution = ptr::null_mut();
        let arithmetic = c_try!(nequick_g_arithmetic_from_c(operation, nequick_g_arithmetic));
        let config = c_try!(doppler_options_from_c(operation, options.as_ref()));
        let source = c_try!(require_ref(sp3, operation, "sp3"));
        solve_spp_with_doppler_v3_common(
            operation,
            &NequickGArithmeticSource::new(&source.inner, arithmetic),
            arithmetic,
            inputs,
            doppler_observations,
            doppler_count,
            out_solution,
            config,
        )
    })
}

/// Solve SPP and Doppler velocity from broadcast ephemeris using
/// `SidereonSppInputsV3` (exposing Galileo NeQuick-G, SBAS iono grid, QZSS
/// clock model, and troposphere model) and explicit Doppler Earth-rotation
/// options. NULL options select the derivative of the range.
///
/// `inputs->base.policy` applies to the position. One it refuses gives
/// `SIDEREON_STATUS_SOLVE` and no solution.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_broadcast_with_doppler_velocity_v3(
    broadcast: *const SidereonBroadcastEphemeris,
    inputs: *const SidereonSppInputsV3,
    doppler_observations: *const SidereonSppDopplerObservation,
    doppler_count: usize,
    options: *const SidereonDopplerVelocityOptionsV1,
    out_solution: *mut *mut SidereonSppDopplerSolution,
) -> SidereonStatus {
    solve_broadcast_with_doppler_velocity_v3_impl(
        "sidereon_solve_broadcast_with_doppler_velocity_v3",
        broadcast,
        inputs,
        doppler_observations,
        doppler_count,
        options,
        crate::ionex::default_nequick_g_arithmetic(),
        out_solution,
    )
}

/// `sidereon_solve_broadcast_with_doppler_velocity_v3` with a choice of the
/// NeQuick-G arithmetic, a `SidereonNequickGArithmetic` code.
/// `sidereon_solve_broadcast_with_doppler_velocity_v3` is exact. An unknown
/// code is refused with `SIDEREON_STATUS_INVALID_ARGUMENT`. NeQuick-G is
/// evaluated where the ionosphere is corrected without an SBAS grid and the
/// inputs or the navigation product state Galileo coefficients. Where the
/// ionosphere is corrected without them, the fast code is refused with
/// `SIDEREON_STATUS_INVALID_ARGUMENT`.
///
/// Safety: as `sidereon_solve_broadcast_with_doppler_velocity_v3`.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_solve_broadcast_with_doppler_velocity_v3_with_nequick_g_arithmetic(
    broadcast: *const SidereonBroadcastEphemeris,
    inputs: *const SidereonSppInputsV3,
    doppler_observations: *const SidereonSppDopplerObservation,
    doppler_count: usize,
    options: *const SidereonDopplerVelocityOptionsV1,
    nequick_g_arithmetic: u32,
    out_solution: *mut *mut SidereonSppDopplerSolution,
) -> SidereonStatus {
    solve_broadcast_with_doppler_velocity_v3_impl(
        "sidereon_solve_broadcast_with_doppler_velocity_v3_with_nequick_g_arithmetic",
        broadcast,
        inputs,
        doppler_observations,
        doppler_count,
        options,
        nequick_g_arithmetic,
        out_solution,
    )
}

#[allow(clippy::too_many_arguments)]
unsafe fn solve_broadcast_with_doppler_velocity_v3_impl(
    operation: &'static str,
    broadcast: *const SidereonBroadcastEphemeris,
    inputs: *const SidereonSppInputsV3,
    doppler_observations: *const SidereonSppDopplerObservation,
    doppler_count: usize,
    options: *const SidereonDopplerVelocityOptionsV1,
    nequick_g_arithmetic: u32,
    out_solution: *mut *mut SidereonSppDopplerSolution,
) -> SidereonStatus {
    crate::engine_error::engine_error_operation_boundary(operation, SidereonStatus::Panic, || {
        let out_solution = c_try!(require_out(out_solution, operation, "out_solution"));
        *out_solution = ptr::null_mut();
        let arithmetic = c_try!(nequick_g_arithmetic_from_c(operation, nequick_g_arithmetic));
        let config = c_try!(doppler_options_from_c(operation, options.as_ref()));
        let source = c_try!(require_ref(broadcast, operation, "broadcast"));
        solve_spp_with_doppler_v3_common(
            operation,
            &NequickGArithmeticSource::new(source.inner.as_ref(), arithmetic),
            arithmetic,
            inputs,
            doppler_observations,
            doppler_count,
            out_solution,
            config,
        )
    })
}

#[repr(C)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub struct SidereonSppPlacementPseudorange {
    pub satellite: *const c_char,
    pub pseudorange_m: f64,
}

#[repr(C)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub struct SidereonSppPlacementOptionsV1 {
    pub pseudoranges: *const SidereonSppPlacementPseudorange,
    pub count: usize,
    /// Set to 1 when fitted BeiDou ionosphere-free codes already account for
    /// broadcast code biases.
    pub beidou_if_bias_corrected: u8,
}

/// Whether limits are those of the engine, which the init functions write.
pub(crate) fn has_default_limits(
    use_validation_options: bool,
    validation: &SidereonSppValidationOptions,
) -> bool {
    let configured = validation_options_from_c(use_validation_options, validation);
    let default = SolutionValidationOptions::default();
    configured.max_gdop == default.max_gdop
        && configured.max_pdop == default.max_pdop
        && configured.min_plausible_radius_m.to_bits() == default.min_plausible_radius_m.to_bits()
        && configured.max_plausible_radius_m.to_bits() == default.max_plausible_radius_m.to_bits()
        && configured.max_converged_residual_rms_m.to_bits()
            == default.max_converged_residual_rms_m.to_bits()
}

/// The policy a caller stated: a coarse search or a limit that differs from the
/// engine's. Inputs as an init function leaves them state none.
pub(crate) fn stated_solve_policy(
    fn_name: &str,
    policy: &SidereonSppSolvePolicy,
) -> Result<Option<SolvePolicy>, SidereonStatus> {
    if !policy.coarse_search_enabled
        && has_default_limits(policy.use_validation_options, &policy.validation)
    {
        return Ok(None);
    }
    crate::solve::solve_policy_from_c(fn_name, policy).map(Some)
}

pub(crate) fn reject_non_default_solve_policy(
    op: &str,
    policy: &SidereonSppSolvePolicy,
    solve_kind: &str,
) -> Result<(), SidereonStatus> {
    if policy.coarse_search_enabled {
        return Err(extra_invalid_arg(
            op,
            format!("policy.coarse_search_enabled is not supported by {solve_kind}"),
        ));
    }
    if !has_default_limits(policy.use_validation_options, &policy.validation) {
        return Err(extra_invalid_arg(
            op,
            format!("non-default policy.validation is not supported by {solve_kind}"),
        ));
    }
    Ok(())
}

/// Solve SPP with raw code for satellite placement and the observations in
/// inputs for fitting. Duplicate satellites in `placement->pseudoranges` are
/// refused with `SIDEREON_STATUS_INVALID_ARGUMENT`.
/// `inputs.base.policy` applies.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_spp_with_placement_pseudoranges(
    source: *const SidereonEphemerisSourceRef,
    inputs: *const SidereonSppInputsV3,
    placement: *const SidereonSppPlacementOptionsV1,
    out: *mut *mut SidereonSppSolution,
) -> SidereonStatus {
    solve_spp_with_placement_pseudoranges_impl(
        "sidereon_solve_spp_with_placement_pseudoranges",
        source,
        inputs,
        placement,
        crate::ionex::default_nequick_g_arithmetic(),
        out,
    )
}

/// `sidereon_solve_spp_with_placement_pseudoranges` with a choice of the NeQuick-G
/// arithmetic, a `SidereonNequickGArithmetic` code.
/// `sidereon_solve_spp_with_placement_pseudoranges` is exact. An unknown code is
/// refused with `SIDEREON_STATUS_INVALID_ARGUMENT`. NeQuick-G is evaluated where the
/// ionosphere is corrected without an SBAS grid, stated or of the source, and the
/// inputs or the navigation product state Galileo coefficients. Where the ionosphere is
/// corrected otherwise, the fast code is refused with
/// `SIDEREON_STATUS_INVALID_ARGUMENT`.
///
/// Safety: as `sidereon_solve_spp_with_placement_pseudoranges`.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_solve_spp_with_placement_pseudoranges_with_nequick_g_arithmetic(
    source: *const SidereonEphemerisSourceRef,
    inputs: *const SidereonSppInputsV3,
    placement: *const SidereonSppPlacementOptionsV1,
    nequick_g_arithmetic: u32,
    out: *mut *mut SidereonSppSolution,
) -> SidereonStatus {
    solve_spp_with_placement_pseudoranges_impl(
        "sidereon_solve_spp_with_placement_pseudoranges_with_nequick_g_arithmetic",
        source,
        inputs,
        placement,
        nequick_g_arithmetic,
        out,
    )
}

#[allow(clippy::too_many_arguments)]
unsafe fn solve_spp_with_placement_pseudoranges_impl(
    operation: &'static str,
    source: *const SidereonEphemerisSourceRef,
    inputs: *const SidereonSppInputsV3,
    placement: *const SidereonSppPlacementOptionsV1,
    nequick_g_arithmetic: u32,
    out: *mut *mut SidereonSppSolution,
) -> SidereonStatus {
    crate::engine_error::engine_error_operation_boundary(operation, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, operation, "out"));
        *out = ptr::null_mut();
        let arithmetic = c_try!(nequick_g_arithmetic_from_c(operation, nequick_g_arithmetic));
        let inputs = c_try!(require_ref(inputs, operation, "inputs"));
        let placement = c_try!(require_ref(placement, operation, "placement"));
        let policy = c_try!(crate::solve::solve_policy_from_c(
            operation,
            &inputs.base.policy
        ));
        if placement.beidou_if_bias_corrected > 1 {
            return extra_invalid_arg(operation, "invalid BeiDou bias flag");
        }
        let rows = c_try!(require_slice(
            placement.pseudoranges,
            placement.count,
            operation,
            "pseudoranges"
        ));
        let mut pseudoranges = BTreeMap::new();
        for (idx, row) in rows.iter().enumerate() {
            let satellite = c_try!(parse_satellite_token(operation, row.satellite));
            if pseudoranges.insert(satellite, row.pseudorange_m).is_some() {
                return extra_invalid_arg(
                    operation,
                    format!("duplicate placement satellite {satellite} at index {idx}"),
                );
            }
        }
        let solve_inputs = c_try!(build_spp_solve_inputs_v3(operation, inputs));
        c_try!(reject_unused_nequick_g_arithmetic_with_source(
            operation,
            arithmetic,
            source,
            &solve_inputs
        ));
        let mut options = SppPlacementOptions::new(&pseudoranges);
        options.beidou_if_bias_corrected = placement.beidou_if_bias_corrected == 1;
        let result = c_try!(crate::ephemeris_source::with_ephemeris_source(
            operation,
            source,
            |eph| {
                let eph = &NequickGArithmeticSource::new(eph, arithmetic);
                solve_with_placement_pseudoranges_and_policy(
                    eph,
                    &solve_inputs,
                    options,
                    inputs.base.base.with_geodetic,
                    policy,
                )
            }
        ));
        let inner = c_try!(result.map_err(|err| {
            set_last_error(format!("{operation}: {err}"));
            match &err {
                SolvePolicyError::Solve(err) => {
                    crate::engine_error::RecordEngineError::record_engine_error(operation, err);
                }
                refused => {
                    crate::engine_error::RecordEngineError::record_engine_error(operation, refused);
                }
            }
            SidereonStatus::Solve
        }));
        write_boxed_handle(out, SidereonSppSolution { inner });
        SidereonStatus::Ok
    })
}

#[test]
fn spp_placement_pseudoranges_refuses_non_default_policy_and_matches_engine() {
    let nav_text = include_str!("../tests/fixtures/nav/ESBC00DNK_R_20201770000_01D_MN.rnx");
    let obs_text =
        include_str!("../tests/fixtures/obs/ESBC00DNK_R_20201770000_01D_30S_MO_trim.rnx");
    let broadcast = BroadcastEphemeris::from_nav(nav_text).unwrap();
    let rinex_obs = sidereon::parse_rinex_obs(obs_text).unwrap();
    let opts = sidereon_core::positioning::RinexSppOptions::default_for(&rinex_obs).unwrap();
    let epoch_inputs = sidereon::spp_inputs_from_rinex_obs(&rinex_obs, &broadcast, &opts).unwrap();
    let mut sample = epoch_inputs[0].inputs.clone();
    sample.corrections.ionosphere = false;
    sample.corrections.troposphere = false;
    let raw_names: Vec<std::ffi::CString> = sample
        .observations
        .iter()
        .map(|obs| std::ffi::CString::new(obs.satellite_id.to_string()).unwrap())
        .collect();
    let c_obs: Vec<SidereonObservation> = sample
        .observations
        .iter()
        .zip(&raw_names)
        .map(|(obs, name)| SidereonObservation {
            sat_id: name.as_ptr(),
            pseudorange_m: obs.pseudorange_m,
        })
        .collect();
    let raw_rows: Vec<SidereonSppPlacementPseudorange> = sample
        .observations
        .iter()
        .zip(&raw_names)
        .map(|(obs, name)| SidereonSppPlacementPseudorange {
            satellite: name.as_ptr(),
            pseudorange_m: obs.pseudorange_m + 3.5,
        })
        .collect();
    let mut raw_map = BTreeMap::new();
    for obs in &sample.observations {
        raw_map
            .entry(obs.satellite_id)
            .or_insert(obs.pseudorange_m + 3.5);
    }

    let expected = sidereon_core::positioning::solve_with_placement_pseudoranges(
        &broadcast,
        &sample,
        SppPlacementOptions::new(&raw_map),
        false,
    )
    .unwrap();

    let mut b_handle = ptr::null_mut();
    let mut v3 = std::mem::MaybeUninit::uninit();
    unsafe {
        assert_eq!(
            crate::broadcast::sidereon_broadcast_ephemeris_parse_nav(
                nav_text.as_ptr(),
                nav_text.len(),
                &mut b_handle
            ),
            SidereonStatus::Ok
        );
        let mut src_ref = std::mem::MaybeUninit::uninit();
        assert_eq!(
            crate::ephemeris_source::sidereon_ephemeris_source_ref_broadcast(
                b_handle,
                src_ref.as_mut_ptr()
            ),
            SidereonStatus::Ok
        );
        let src_ref = src_ref.assume_init();
        assert_eq!(
            sidereon_spp_inputs_v3_init(v3.as_mut_ptr()),
            SidereonStatus::Ok
        );
        let mut v3 = v3.assume_init();
        v3.base.base.observations = c_obs.as_ptr();
        v3.base.base.observation_count = c_obs.len();
        v3.base.base.t_rx_j2000_s = sample.t_rx_j2000_s;
        v3.base.base.t_rx_second_of_day_s = sample.t_rx_second_of_day_s;
        v3.base.base.day_of_year = sample.day_of_year;
        v3.base.base.initial_guess = sample.initial_guess;
        v3.base.base.ionosphere = sample.corrections.ionosphere;
        v3.base.base.troposphere = sample.corrections.troposphere;
        v3.base.base.pressure_hpa = sample.met.pressure_hpa;
        v3.base.base.temperature_k = sample.met.temperature_k;
        v3.base.base.relative_humidity = sample.met.relative_humidity;
        v3.base.base.with_geodetic = false;
        let placement = SidereonSppPlacementOptionsV1 {
            pseudoranges: raw_rows.as_ptr(),
            count: raw_rows.len(),
            beidou_if_bias_corrected: 0,
        };

        // 1. Default policy succeeds and matches engine bit for bit.
        let mut sol = ptr::null_mut();
        assert_eq!(
            sidereon_solve_spp_with_placement_pseudoranges(&src_ref, &v3, &placement, &mut sol),
            SidereonStatus::Ok
        );
        assert_eq!(
            (*sol).inner.position.as_array().map(f64::to_bits),
            expected.position.as_array().map(f64::to_bits)
        );
        assert_eq!(
            (*sol).inner.rx_clock_s.to_bits(),
            expected.rx_clock_s.to_bits()
        );
        sidereon_spp_solution_free(sol);

        // 2. A stated policy applies.
        let mut wide = v3;
        wide.base.policy.use_validation_options = true;
        wide.base.policy.validation.max_gdop_enabled = true;
        wide.base.policy.validation.max_gdop = 1_000.0;
        let mut coarse = v3;
        coarse.base.policy.coarse_search_enabled = true;
        coarse.base.policy.coarse_search_seeds = 4;
        let policy = sidereon_core::positioning::SolvePolicy::default();
        for (stated, policy) in [
            (wide, policy),
            (coarse, policy.with_coarse_search_seeds(Some(4))),
        ] {
            let expected = solve_with_placement_pseudoranges_and_policy(
                &broadcast,
                &sample,
                SppPlacementOptions::new(&raw_map),
                false,
                policy,
            )
            .unwrap();
            assert_eq!(
                sidereon_solve_spp_with_placement_pseudoranges(
                    &src_ref, &stated, &placement, &mut sol
                ),
                SidereonStatus::Ok
            );
            assert_eq!(
                (*sol).inner.position.as_array().map(f64::to_bits),
                expected.position.as_array().map(f64::to_bits)
            );
            sidereon_spp_solution_free(sol);
        }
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
            let mut stated = v3;
            stated.base.policy.use_validation_options = true;
            limit(&mut stated.base.policy.validation);
            assert_eq!(
                sidereon_solve_spp_with_placement_pseudoranges(
                    &src_ref, &stated, &placement, &mut sol
                ),
                SidereonStatus::Solve
            );
            assert!(sol.is_null());
        }

        // 3. Inactive validation fields when use_validation_options == false are NOT checked.
        let mut default_off = v3;
        default_off.base.policy.use_validation_options = false;
        default_off.base.policy.validation.max_gdop_enabled = true;
        default_off
            .base
            .policy
            .validation
            .max_converged_residual_rms_m = f64::NAN;
        assert_eq!(
            sidereon_solve_spp_with_placement_pseudoranges(
                &src_ref,
                &default_off,
                &placement,
                &mut sol
            ),
            SidereonStatus::Ok
        );
        assert_eq!(
            (*sol).inner.position.as_array().map(f64::to_bits),
            expected.position.as_array().map(f64::to_bits)
        );
        sidereon_spp_solution_free(sol);

        crate::broadcast::sidereon_broadcast_ephemeris_free(b_handle);
    }
}

#[test]
fn spp_and_broadcast_doppler_velocity_v2_match_engine() {
    use sidereon_core::positioning::{
        solve_with_doppler_velocity_with_options, DopplerEarthRotation, DopplerObservation,
        DopplerVelocityOptions,
    };

    let sp3_text = include_str!("../tests/fixtures/sp3/made_up_day_20201770000_01D_05M.sp3");
    let nav_text = include_str!("../tests/fixtures/nav/ESBC00DNK_R_20201770000_01D_MN.rnx");
    let obs_text =
        include_str!("../tests/fixtures/obs/ESBC00DNK_R_20201770000_01D_30S_MO_trim.rnx");
    let sp3 = Sp3::parse(sp3_text.as_bytes()).unwrap();
    let broadcast = BroadcastEphemeris::from_nav(nav_text).unwrap();
    let rinex_obs = sidereon::parse_rinex_obs(obs_text).unwrap();
    let opts = sidereon_core::positioning::RinexSppOptions::default_for(&rinex_obs).unwrap();
    let epoch_inputs = sidereon::spp_inputs_from_rinex_obs(&rinex_obs, &broadcast, &opts).unwrap();
    let mut sample = epoch_inputs[0].inputs.clone();
    sample.corrections.ionosphere = false;
    sample.corrections.troposphere = false;

    // Synthesize finite Doppler observations from the observed GPS satellites.
    let gps_obs: Vec<_> = sample
        .observations
        .iter()
        .filter(|o| o.satellite_id.system == GnssSystem::Gps)
        .cloned()
        .collect();
    sample.observations = gps_obs.clone();
    let core_doppler: Vec<DopplerObservation> = gps_obs
        .iter()
        .enumerate()
        .map(|(i, o)| DopplerObservation {
            satellite_id: o.satellite_id,
            doppler_hz: -1500.0 + i as f64 * 375.0,
            carrier_hz: sidereon_core::constants::F_L1_HZ,
            sat_clock_drift_s_s: 0.0,
        })
        .collect();
    let tokens: Vec<std::ffi::CString> = gps_obs
        .iter()
        .map(|o| std::ffi::CString::new(o.satellite_id.to_string()).unwrap())
        .collect();
    let c_obs: Vec<SidereonObservation> = gps_obs
        .iter()
        .zip(&tokens)
        .map(|(o, t)| SidereonObservation {
            sat_id: t.as_ptr(),
            pseudorange_m: o.pseudorange_m,
        })
        .collect();
    let c_doppler: Vec<SidereonSppDopplerObservation> = core_doppler
        .iter()
        .zip(&tokens)
        .map(|(d, t)| SidereonSppDopplerObservation {
            sat_id: t.as_ptr(),
            doppler_hz: d.doppler_hz,
            carrier_hz: d.carrier_hz,
            sat_clock_drift_s_s: d.sat_clock_drift_s_s,
        })
        .collect();

    let mut v2 = std::mem::MaybeUninit::uninit();
    unsafe {
        assert_eq!(
            sidereon_spp_inputs_v2_init(v2.as_mut_ptr()),
            SidereonStatus::Ok
        );
        let mut v2 = v2.assume_init();
        v2.base.observations = c_obs.as_ptr();
        v2.base.observation_count = c_obs.len();
        v2.base.t_rx_j2000_s = sample.t_rx_j2000_s;
        v2.base.t_rx_second_of_day_s = sample.t_rx_second_of_day_s;
        v2.base.day_of_year = sample.day_of_year;
        v2.base.initial_guess = sample.initial_guess;
        v2.base.ionosphere = false;
        v2.base.troposphere = false;
        v2.base.pressure_hpa = sample.met.pressure_hpa;
        v2.base.temperature_k = sample.met.temperature_k;
        v2.base.relative_humidity = sample.met.relative_humidity;
        v2.base.with_geodetic = true;

        let sp3_handle = SidereonSp3::new(sp3);
        let mut nav_handle = ptr::null_mut();
        assert_eq!(
            crate::broadcast::sidereon_broadcast_ephemeris_parse_nav(
                nav_text.as_ptr(),
                nav_text.len(),
                &mut nav_handle
            ),
            SidereonStatus::Ok
        );

        for (code, rotation) in [
            (
                SidereonDopplerEarthRotation::RtklibResdop as u32,
                DopplerEarthRotation::RtklibResdop,
            ),
            (
                SidereonDopplerEarthRotation::RangeDerivative as u32,
                DopplerEarthRotation::RangeDerivative,
            ),
        ] {
            let dop_opts = SidereonDopplerVelocityOptionsV1 {
                earth_rotation: code,
            };
            let core_opts = DopplerVelocityOptions::default().with_earth_rotation(rotation);

            // SP3 route
            let exp_sp3 = solve_with_doppler_velocity_with_options(
                &sp3_handle.inner,
                &sample,
                &core_doppler,
                true,
                core_opts,
            )
            .unwrap();
            let mut sol_sp3 = ptr::null_mut();
            assert_eq!(
                sidereon_solve_spp_with_doppler_velocity_v2(
                    &sp3_handle,
                    &v2,
                    c_doppler.as_ptr(),
                    c_doppler.len(),
                    &dop_opts,
                    &mut sol_sp3
                ),
                SidereonStatus::Ok
            );
            let got_vel = (*sol_sp3).velocity.as_ref().unwrap();
            let exp_vel = exp_sp3.velocity.as_ref().unwrap();
            assert_eq!(
                got_vel.velocity_m_s.map(f64::to_bits),
                exp_vel.velocity_m_s.map(f64::to_bits)
            );
            assert_eq!(
                got_vel.clock_drift_s_s.to_bits(),
                exp_vel.clock_drift_s_s.to_bits()
            );
            sidereon_spp_doppler_solution_free(sol_sp3);

            // Broadcast route
            let exp_nav = solve_with_doppler_velocity_with_options(
                &broadcast,
                &sample,
                &core_doppler,
                true,
                core_opts,
            )
            .unwrap();
            let mut sol_nav = ptr::null_mut();
            assert_eq!(
                sidereon_solve_broadcast_with_doppler_velocity_v2(
                    nav_handle,
                    &v2,
                    c_doppler.as_ptr(),
                    c_doppler.len(),
                    &dop_opts,
                    &mut sol_nav
                ),
                SidereonStatus::Ok
            );
            let got_vel = (*sol_nav).velocity.as_ref().unwrap();
            let exp_vel = exp_nav.velocity.as_ref().unwrap();
            assert_eq!(
                got_vel.velocity_m_s.map(f64::to_bits),
                exp_vel.velocity_m_s.map(f64::to_bits)
            );
            assert_eq!(
                got_vel.clock_drift_s_s.to_bits(),
                exp_vel.clock_drift_s_s.to_bits()
            );
            sidereon_spp_doppler_solution_free(sol_nav);
        }

        // Invalid earth_rotation code rejected.
        let bad = SidereonDopplerVelocityOptionsV1 { earth_rotation: 9 };
        let mut sol = ptr::null_mut();
        assert_eq!(
            sidereon_solve_broadcast_with_doppler_velocity_v2(
                nav_handle,
                &v2,
                c_doppler.as_ptr(),
                c_doppler.len(),
                &bad,
                &mut sol
            ),
            SidereonStatus::InvalidArgument
        );
        crate::broadcast::sidereon_broadcast_ephemeris_free(nav_handle);
    }
}

#[test]
fn doppler_velocity_solves_apply_a_stated_policy() {
    use sidereon_core::positioning::{
        solve_with_doppler_velocity_with_options, DopplerEarthRotation, DopplerObservation,
        DopplerVelocityOptions,
    };

    let sp3_text = include_str!("../tests/fixtures/sp3/made_up_day_20201770000_01D_05M.sp3");
    let nav_text = include_str!("../tests/fixtures/nav/ESBC00DNK_R_20201770000_01D_MN.rnx");
    let obs_text =
        include_str!("../tests/fixtures/obs/ESBC00DNK_R_20201770000_01D_30S_MO_trim.rnx");
    let sp3 = Sp3::parse(sp3_text.as_bytes()).unwrap();
    let broadcast = BroadcastEphemeris::from_nav(nav_text).unwrap();
    let rinex_obs = sidereon::parse_rinex_obs(obs_text).unwrap();
    let opts = sidereon_core::positioning::RinexSppOptions::default_for(&rinex_obs).unwrap();
    let epoch_inputs = sidereon::spp_inputs_from_rinex_obs(&rinex_obs, &broadcast, &opts).unwrap();
    let mut sample = epoch_inputs[0].inputs.clone();
    sample.corrections.ionosphere = false;
    sample.corrections.troposphere = false;
    let gps_obs: Vec<_> = sample
        .observations
        .iter()
        .filter(|o| o.satellite_id.system == GnssSystem::Gps)
        .cloned()
        .collect();
    sample.observations = gps_obs.clone();
    let core_doppler: Vec<DopplerObservation> = gps_obs
        .iter()
        .enumerate()
        .map(|(i, o)| DopplerObservation {
            satellite_id: o.satellite_id,
            doppler_hz: -1500.0 + i as f64 * 375.0,
            carrier_hz: sidereon_core::constants::F_L1_HZ,
            sat_clock_drift_s_s: 0.0,
        })
        .collect();
    let tokens: Vec<std::ffi::CString> = gps_obs
        .iter()
        .map(|o| std::ffi::CString::new(o.satellite_id.to_string()).unwrap())
        .collect();
    let c_obs: Vec<SidereonObservation> = gps_obs
        .iter()
        .zip(&tokens)
        .map(|(o, t)| SidereonObservation {
            sat_id: t.as_ptr(),
            pseudorange_m: o.pseudorange_m,
        })
        .collect();
    let c_doppler: Vec<SidereonSppDopplerObservation> = core_doppler
        .iter()
        .zip(&tokens)
        .map(|(d, t)| SidereonSppDopplerObservation {
            sat_id: t.as_ptr(),
            doppler_hz: d.doppler_hz,
            carrier_hz: d.carrier_hz,
            sat_clock_drift_s_s: d.sat_clock_drift_s_s,
        })
        .collect();

    let mut v2 = std::mem::MaybeUninit::uninit();
    unsafe {
        assert_eq!(
            sidereon_spp_inputs_v2_init(v2.as_mut_ptr()),
            SidereonStatus::Ok
        );
        let mut v2 = v2.assume_init();
        v2.base.observations = c_obs.as_ptr();
        v2.base.observation_count = c_obs.len();
        v2.base.t_rx_j2000_s = sample.t_rx_j2000_s;
        v2.base.t_rx_second_of_day_s = sample.t_rx_second_of_day_s;
        v2.base.day_of_year = sample.day_of_year;
        v2.base.initial_guess = sample.initial_guess;
        v2.base.ionosphere = false;
        v2.base.troposphere = false;
        v2.base.pressure_hpa = sample.met.pressure_hpa;
        v2.base.temperature_k = sample.met.temperature_k;
        v2.base.relative_humidity = sample.met.relative_humidity;
        v2.base.with_geodetic = true;

        let sp3_handle = SidereonSp3::new(sp3);
        let mut nav_handle = ptr::null_mut();
        assert_eq!(
            crate::broadcast::sidereon_broadcast_ephemeris_parse_nav(
                nav_text.as_ptr(),
                nav_text.len(),
                &mut nav_handle
            ),
            SidereonStatus::Ok
        );
        let dop_opts = SidereonDopplerVelocityOptionsV1 {
            earth_rotation: SidereonDopplerEarthRotation::RangeDerivative as u32,
        };
        let core_opts = DopplerVelocityOptions::default()
            .with_earth_rotation(DopplerEarthRotation::RangeDerivative);
        let exp_sp3 = solve_with_doppler_velocity_with_options(
            &sp3_handle.inner,
            &sample,
            &core_doppler,
            true,
            core_opts,
        )
        .unwrap();
        let exp_nav = solve_with_doppler_velocity_with_options(
            &broadcast,
            &sample,
            &core_doppler,
            true,
            core_opts,
        )
        .unwrap();

        let mut coarse = v2;
        coarse.policy.coarse_search_enabled = true;
        coarse.policy.coarse_search_seeds = 4;

        let mut wide_gdop = v2;
        wide_gdop.policy.validation.max_gdop_enabled = true;
        wide_gdop.policy.validation.max_gdop = 1_000.0;

        let mut narrow_gdop = v2;
        narrow_gdop.policy.validation.max_gdop_enabled = true;
        narrow_gdop.policy.validation.max_gdop = 0.1;

        let mut narrow_pdop = v2;
        narrow_pdop.policy.validation.max_pdop_enabled = true;
        narrow_pdop.policy.validation.max_pdop = 0.1;

        let mut high_min_radius = v2;
        high_min_radius.policy.validation.min_plausible_radius_m = 6_600_000.0;

        let mut low_max_radius = v2;
        low_max_radius.policy.validation.max_plausible_radius_m = 6_200_000.0;

        let mut low_rms = v2;
        low_rms.policy.validation.max_converged_residual_rms_m = 1.0e-12;

        let mut rms_nan = v2;
        rms_nan.policy.validation.max_converged_residual_rms_m = f64::NAN;

        // A stated policy is applied by every form, as the engine applies it.
        for (name, stated, accepted) in [
            ("coarse", &coarse, true),
            ("wide_gdop", &wide_gdop, true),
            ("narrow_gdop", &narrow_gdop, false),
            ("narrow_pdop", &narrow_pdop, false),
            ("high_min_radius", &high_min_radius, false),
            ("low_max_radius", &low_max_radius, false),
            ("low_rms", &low_rms, false),
            ("rms_nan", &rms_nan, false),
        ] {
            let policy = crate::solve::solve_policy_from_c("test", &stated.policy).unwrap();
            let mut v3 = std::mem::MaybeUninit::uninit();
            assert_eq!(
                sidereon_spp_inputs_v3_init(v3.as_mut_ptr()),
                SidereonStatus::Ok
            );
            let mut v3: SidereonSppInputsV3 = v3.assume_init();
            v3.base = *stated;
            let standard = DopplerVelocityOptions::default();
            let core_sp3 = |options| {
                solve_with_doppler_velocity_with_policy(
                    &sp3_handle.inner,
                    &sample,
                    &core_doppler,
                    true,
                    options,
                    policy,
                )
            };
            let core_nav = |options| {
                solve_with_doppler_velocity_with_policy(
                    &broadcast,
                    &sample,
                    &core_doppler,
                    true,
                    options,
                    policy,
                )
            };
            let (rows, count) = (c_doppler.as_ptr(), c_doppler.len());
            let mut out = [ptr::null_mut(); 6];
            let status = [
                sidereon_solve_spp_with_doppler_velocity(
                    &sp3_handle,
                    stated,
                    rows,
                    count,
                    &mut out[0],
                ),
                sidereon_solve_broadcast_with_doppler_velocity(
                    nav_handle,
                    stated,
                    rows,
                    count,
                    &mut out[1],
                ),
                sidereon_solve_spp_with_doppler_velocity_v2(
                    &sp3_handle,
                    stated,
                    rows,
                    count,
                    &dop_opts,
                    &mut out[2],
                ),
                sidereon_solve_broadcast_with_doppler_velocity_v2(
                    nav_handle,
                    stated,
                    rows,
                    count,
                    &dop_opts,
                    &mut out[3],
                ),
                sidereon_solve_spp_with_doppler_velocity_v3(
                    &sp3_handle,
                    &v3,
                    rows,
                    count,
                    &dop_opts,
                    &mut out[4],
                ),
                sidereon_solve_broadcast_with_doppler_velocity_v3(
                    nav_handle,
                    &v3,
                    rows,
                    count,
                    &dop_opts,
                    &mut out[5],
                ),
            ];
            let expected = [
                core_sp3(standard),
                core_nav(standard),
                core_sp3(core_opts),
                core_nav(core_opts),
                core_sp3(core_opts),
                core_nav(core_opts),
            ];
            for ((status, solution), expected) in status.into_iter().zip(out).zip(expected) {
                assert_eq!(expected.is_ok(), accepted, "{name}");
                match expected {
                    Ok(expected) => {
                        assert_eq!(status, SidereonStatus::Ok, "{name}");
                        let got = &*solution;
                        assert_eq!(
                            got.receiver.position.as_array().map(f64::to_bits),
                            expected.receiver.position.as_array().map(f64::to_bits),
                            "{name}"
                        );
                        assert_eq!(
                            got.velocity
                                .as_ref()
                                .map(|v| v.velocity_m_s.map(f64::to_bits)),
                            expected
                                .velocity
                                .as_ref()
                                .map(|v| v.velocity_m_s.map(f64::to_bits)),
                            "{name}"
                        );
                    }
                    Err(_) => {
                        assert_eq!(status, SidereonStatus::Solve, "{name}");
                        assert!(solution.is_null(), "{name}");
                    }
                }
                sidereon_spp_doppler_solution_free(solution);
            }
        }

        // Inactive validation fields when use_validation_options == false are not checked,
        // nor are inactive max_gdop/max_pdop/coarse_search_seeds values when disabled.
        let mut inactive_validation = v2;
        inactive_validation.policy.use_validation_options = false;
        inactive_validation.policy.coarse_search_seeds = 16;
        inactive_validation.policy.validation.max_gdop_enabled = true;
        inactive_validation.policy.validation.max_gdop = f64::NAN;
        inactive_validation.policy.validation.max_pdop_enabled = true;
        inactive_validation.policy.validation.max_pdop = f64::INFINITY;
        inactive_validation.policy.validation.min_plausible_radius_m = f64::NAN;
        inactive_validation.policy.validation.max_plausible_radius_m = f64::INFINITY;
        inactive_validation
            .policy
            .validation
            .max_converged_residual_rms_m = f64::NAN;

        let mut inactive_subfields = v2;
        inactive_subfields.policy.coarse_search_seeds = 16;
        inactive_subfields.policy.validation.max_gdop = f64::NAN;
        inactive_subfields.policy.validation.max_pdop = f64::INFINITY;

        for allowed in [&inactive_validation, &inactive_subfields] {
            let mut sol_sp3 = ptr::null_mut();
            assert_eq!(
                sidereon_solve_spp_with_doppler_velocity_v2(
                    &sp3_handle,
                    allowed,
                    c_doppler.as_ptr(),
                    c_doppler.len(),
                    &dop_opts,
                    &mut sol_sp3
                ),
                SidereonStatus::Ok
            );
            assert_eq!(
                (*sol_sp3)
                    .velocity
                    .as_ref()
                    .unwrap()
                    .velocity_m_s
                    .map(f64::to_bits),
                exp_sp3
                    .velocity
                    .as_ref()
                    .unwrap()
                    .velocity_m_s
                    .map(f64::to_bits)
            );
            sidereon_spp_doppler_solution_free(sol_sp3);

            let mut sol_nav = ptr::null_mut();
            assert_eq!(
                sidereon_solve_broadcast_with_doppler_velocity_v2(
                    nav_handle,
                    allowed,
                    c_doppler.as_ptr(),
                    c_doppler.len(),
                    &dop_opts,
                    &mut sol_nav
                ),
                SidereonStatus::Ok
            );
            assert_eq!(
                (*sol_nav)
                    .velocity
                    .as_ref()
                    .unwrap()
                    .velocity_m_s
                    .map(f64::to_bits),
                exp_nav
                    .velocity
                    .as_ref()
                    .unwrap()
                    .velocity_m_s
                    .map(f64::to_bits)
            );
            sidereon_spp_doppler_solution_free(sol_nav);
        }

        crate::broadcast::sidereon_broadcast_ephemeris_free(nav_handle);
    }
}

#[test]
fn doppler_velocity_v3_and_exact_epoch_v3_match_engine_with_models() {
    let sp3_bytes = include_bytes!("../tests/fixtures/sp3/GRG0MGXFIN_20201760000_01D_15M_ORB.SP3");
    let sp3 = Sp3::parse(sp3_bytes)
        .unwrap()
        .with_interpolation_options(Sp3InterpolationOptions::default());
    let sp3_handle = SidereonSp3::new(sp3);
    let nav_text = include_str!("../tests/fixtures/nav/ESBC00DNK_R_20201770000_01D_MN.rnx");
    let broadcast = BroadcastEphemeris::from_nav(nav_text).unwrap();

    let rx_true = [3_582_105.0_f64, 532_590.0, 5_232_754.0];
    let t_sp3 = 646_272_000.0 + 3600.0;
    let mut core_obs = Vec::new();
    let mut core_doppler = Vec::new();
    for sys in [GnssSystem::Gps, GnssSystem::Galileo] {
        for prn in 1..=36 {
            let Ok(sat) = GnssSatelliteId::new(sys, prn) else {
                continue;
            };
            if let Ok(pred) = observables_predict(
                &sp3_handle.inner,
                sat,
                rx_true,
                t_sp3,
                PredictOptions::default(),
            ) {
                if pred.elevation_deg > 12.0 {
                    let pr = pred.geometric_range_m
                        - pred.sat_clock_s.unwrap_or(0.0) * sidereon_core::constants::C_M_S
                        + 8.0;
                    core_obs.push(Observation {
                        satellite_id: sat,
                        pseudorange_m: pr,
                    });
                    core_doppler.push(sidereon_core::positioning::DopplerObservation {
                        satellite_id: sat,
                        doppler_hz: pred.doppler_hz,
                        carrier_hz: PredictOptions::default().carrier_hz,
                        sat_clock_drift_s_s: 0.0,
                    });
                }
            }
        }
    }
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
    let c_doppler: Vec<SidereonSppDopplerObservation> = core_doppler
        .iter()
        .zip(&sat_c)
        .map(|(d, s)| SidereonSppDopplerObservation {
            sat_id: s.as_ptr(),
            doppler_hz: d.doppler_hz,
            carrier_hz: d.carrier_hz,
            sat_clock_drift_s_s: d.sat_clock_drift_s_s,
        })
        .collect();

    unsafe {
        let mut v3 = std::mem::MaybeUninit::<SidereonSppInputsV3>::uninit();
        assert_eq!(
            sidereon_spp_inputs_v3_init(v3.as_mut_ptr()),
            SidereonStatus::Ok
        );
        let mut v3 = v3.assume_init();
        v3.base.base.observations = c_obs.as_ptr();
        v3.base.base.observation_count = c_obs.len();
        v3.base.base.t_rx_j2000_s = t_sp3;
        v3.base.base.t_rx_second_of_day_s = 3600.0;
        v3.base.base.initial_guess = [rx_true[0] + 40.0, rx_true[1] - 30.0, rx_true[2], 0.0];
        v3.base.base.ionosphere = true;
        v3.base.base.troposphere = true;
        v3.base.base.klobuchar_alpha = KlobucharCoeffs::GPS_2004_01_01.alpha;
        v3.base.base.klobuchar_beta = KlobucharCoeffs::GPS_2004_01_01.beta;
        v3.base.base.with_geodetic = true;
        v3.models.troposphere_model = SidereonTroposphereModel::SaastamoinenNiell as u32;
        v3.models.qzss_clock = SidereonQzssClock::Separate as u32;
        v3.galileo_nequick = SidereonGalileoNequickCoeffs {
            present: true,
            ai0: 63.7,
            ai1: 0.0,
            ai2: 0.0,
        };

        let core_inputs = build_spp_solve_inputs_v3("test", &v3).unwrap();
        let dop_opts_c = SidereonDopplerVelocityOptionsV1 {
            earth_rotation: SidereonDopplerEarthRotation::RangeDerivative as u32,
        };
        let dop_opts_core = DopplerVelocityOptions::default()
            .with_earth_rotation(sidereon_core::positioning::DopplerEarthRotation::RangeDerivative);

        let exp_sp3 = sidereon_core::positioning::solve_with_doppler_velocity_with_options(
            &sp3_handle.inner,
            &core_inputs,
            &core_doppler,
            true,
            dop_opts_core,
        )
        .unwrap();
        let mut sol_sp3 = ptr::null_mut();
        assert_eq!(
            sidereon_solve_spp_with_doppler_velocity_v3(
                &sp3_handle,
                &v3,
                c_doppler.as_ptr(),
                c_doppler.len(),
                &dop_opts_c,
                &mut sol_sp3,
            ),
            SidereonStatus::Ok
        );
        assert_eq!(
            (*sol_sp3).receiver.position.as_array().map(f64::to_bits),
            exp_sp3.receiver.position.as_array().map(f64::to_bits)
        );
        assert_eq!(
            (*sol_sp3)
                .velocity
                .as_ref()
                .unwrap()
                .velocity_m_s
                .map(f64::to_bits),
            exp_sp3
                .velocity
                .as_ref()
                .unwrap()
                .velocity_m_s
                .map(f64::to_bits)
        );
        sidereon_spp_doppler_solution_free(sol_sp3);

        // Broadcast V3 Doppler-SPP matches engine bit-for-bit.
        let mut nav_handle = ptr::null_mut();
        assert_eq!(
            crate::broadcast::sidereon_broadcast_ephemeris_parse_nav(
                nav_text.as_ptr(),
                nav_text.len(),
                &mut nav_handle,
            ),
            SidereonStatus::Ok
        );
        let t_bc = 646_358_400.0;
        let mut bc_obs = Vec::new();
        let mut bc_dop = Vec::new();
        for prn in 1..=32 {
            let sat = GnssSatelliteId::new(GnssSystem::Gps, prn).unwrap();
            if let Ok(pred) =
                observables_predict(&broadcast, sat, rx_true, t_bc, PredictOptions::default())
            {
                if pred.elevation_deg > 12.0 {
                    bc_obs.push(Observation {
                        satellite_id: sat,
                        pseudorange_m: pred.geometric_range_m
                            - pred.sat_clock_s.unwrap_or(0.0) * sidereon_core::constants::C_M_S,
                    });
                    bc_dop.push(sidereon_core::positioning::DopplerObservation {
                        satellite_id: sat,
                        doppler_hz: pred.doppler_hz,
                        carrier_hz: PredictOptions::default().carrier_hz,
                        sat_clock_drift_s_s: 0.0,
                    });
                }
            }
        }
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
        let bc_c_dop: Vec<SidereonSppDopplerObservation> = bc_dop
            .iter()
            .zip(&bc_sat_c)
            .map(|(d, s)| SidereonSppDopplerObservation {
                sat_id: s.as_ptr(),
                doppler_hz: d.doppler_hz,
                carrier_hz: d.carrier_hz,
                sat_clock_drift_s_s: d.sat_clock_drift_s_s,
            })
            .collect();
        let mut v3_bc = v3;
        v3_bc.base.base.observations = bc_c_obs.as_ptr();
        v3_bc.base.base.observation_count = bc_c_obs.len();
        v3_bc.base.base.t_rx_j2000_s = t_bc;
        v3_bc.base.base.ionosphere = false;
        v3_bc.galileo_nequick.present = false;
        let core_bc = build_spp_solve_inputs_v3("test", &v3_bc).unwrap();
        let exp_bc = sidereon_core::positioning::solve_with_doppler_velocity_with_options(
            &broadcast,
            &core_bc,
            &bc_dop,
            true,
            dop_opts_core,
        )
        .unwrap();
        let mut sol_bc = ptr::null_mut();
        assert_eq!(
            sidereon_solve_broadcast_with_doppler_velocity_v3(
                nav_handle,
                &v3_bc,
                bc_c_dop.as_ptr(),
                bc_c_dop.len(),
                &dop_opts_c,
                &mut sol_bc,
            ),
            SidereonStatus::Ok
        );
        assert_eq!(
            (*sol_bc).receiver.position.as_array().map(f64::to_bits),
            exp_bc.receiver.position.as_array().map(f64::to_bits)
        );
        sidereon_spp_doppler_solution_free(sol_bc);

        // Exact-epoch V3 matches solve_with_exact_epoch_and_policy bit-for-bit.
        let mut src_ref = std::mem::MaybeUninit::uninit();
        assert_eq!(
            crate::ephemeris_source::sidereon_ephemeris_source_ref_sp3(
                &sp3_handle,
                src_ref.as_mut_ptr()
            ),
            SidereonStatus::Ok
        );
        let src_ref = src_ref.assume_init();
        let mut exact_epoch = ptr::null_mut();
        assert_eq!(
            sidereon_exact_epoch_from_j2000_seconds(t_sp3, &mut exact_epoch),
            SidereonStatus::Ok
        );
        let mut core_exact = core_inputs.clone();
        core_exact.t_rx_j2000_s = (*exact_epoch).inner.j2000_seconds();
        let exp_exact = sidereon_core::positioning::solve_with_exact_epoch_and_policy(
            &sp3_handle.inner,
            &sidereon_core::positioning::ExactSolveInputs {
                inputs: core_exact,
                receive_epoch: (*exact_epoch).inner,
            },
            true,
            SolvePolicy::default(),
        )
        .unwrap();
        let mut exact_sol = ptr::null_mut();
        assert_eq!(
            sidereon_solve_spp_v3_at_exact_epoch(&src_ref, &v3, exact_epoch, &mut exact_sol),
            SidereonStatus::Ok
        );
        assert_eq!(
            (*exact_sol).inner.position.as_array().map(f64::to_bits),
            exp_exact.position.as_array().map(f64::to_bits)
        );
        sidereon_spp_solution_free(exact_sol);
        sidereon_exact_epoch_free(exact_epoch);
        crate::broadcast::sidereon_broadcast_ephemeris_free(nav_handle);
    }
}

#[test]
fn rinex_spp_options_v3_signal_policy_and_satellites_match_engine_bitwise() {
    let nav_text = include_str!("../tests/fixtures/nav/ESBC00DNK_R_20201770000_01D_MN.rnx");
    let obs_text =
        include_str!("../tests/fixtures/obs/ESBC00DNK_R_20201770000_01D_30S_MO_trim.rnx");
    let broadcast = BroadcastEphemeris::from_nav(nav_text).unwrap();
    let rinex_obs = sidereon::parse_rinex_obs(obs_text).unwrap();

    let mut obs_handle = ptr::null_mut();
    let mut nav_handle = ptr::null_mut();
    unsafe {
        assert_eq!(
            crate::rinex::sidereon_rinex_obs_parse(
                obs_text.as_ptr(),
                obs_text.len(),
                &mut obs_handle
            ),
            SidereonStatus::Ok
        );
        assert_eq!(
            crate::broadcast::sidereon_broadcast_ephemeris_parse_nav(
                nav_text.as_ptr(),
                nav_text.len(),
                &mut nav_handle
            ),
            SidereonStatus::Ok
        );
        let mut src_ref = std::mem::MaybeUninit::uninit();
        assert_eq!(
            crate::ephemeris_source::sidereon_ephemeris_source_ref_broadcast(
                nav_handle,
                src_ref.as_mut_ptr()
            ),
            SidereonStatus::Ok
        );
        let src_ref = src_ref.assume_init();

        // 1. Non-default signal policy (GPS C1W before C1C) + satellite allow-list.
        let c1w = std::ffi::CString::new("C1W").unwrap();
        let c1c = std::ffi::CString::new("C1C").unwrap();
        let gps_codes = [c1w.as_ptr(), c1c.as_ptr()];
        let policy_entries = [SidereonSignalPolicyEntry {
            system: SidereonGnssSystem::Gps as u32,
            codes: gps_codes.as_ptr(),
            code_count: gps_codes.len(),
        }];

        // Pick the GPS satellites present at epoch 0 as an explicit allow-list.
        let default_opts = sidereon::RinexSppOptions::default_for(&rinex_obs).unwrap();
        let default_rows =
            sidereon::spp_inputs_from_rinex_obs(&rinex_obs, &broadcast, &default_opts).unwrap();
        let gps_sats: Vec<GnssSatelliteId> = default_rows[0]
            .inputs
            .observations
            .iter()
            .map(|o| o.satellite_id)
            .filter(|s| s.system == GnssSystem::Gps)
            .collect();
        assert!(gps_sats.len() >= 5);
        assert!(gps_sats.len() < default_rows[0].inputs.observations.len());

        let sat_cstrings: Vec<std::ffi::CString> = gps_sats
            .iter()
            .map(|s| std::ffi::CString::new(s.to_string()).unwrap())
            .collect();
        let sat_ptrs: Vec<*const c_char> = sat_cstrings.iter().map(|s| s.as_ptr()).collect();

        let mut c_opts = std::mem::MaybeUninit::<SidereonRinexSppOptionsV3>::uninit();
        assert_eq!(
            sidereon_rinex_spp_options_v3_init(c_opts.as_mut_ptr()),
            SidereonStatus::Ok
        );
        let mut c_opts = c_opts.assume_init();
        c_opts.signal_policy_entries = policy_entries.as_ptr();
        c_opts.signal_policy_entry_count = policy_entries.len();
        c_opts.satellites_enabled = true;
        c_opts.satellites = sat_ptrs.as_ptr();
        c_opts.satellite_count = sat_ptrs.len();

        let mut core_opts = sidereon::RinexSppOptions::default_for(&rinex_obs)
            .unwrap()
            .with_satellites(gps_sats.iter().copied());
        core_opts.signal_policy = core_opts
            .signal_policy
            .with_override(GnssSystem::Gps, vec!["C1W".to_string(), "C1C".to_string()]);

        let exp_inputs =
            sidereon::spp_inputs_from_rinex_obs(&rinex_obs, &broadcast, &core_opts).unwrap();
        let exp_solutions = sidereon::solve_spp_from_rinex_obs(
            &broadcast,
            &rinex_obs,
            &core_opts,
            true,
            SolvePolicy::default(),
        )
        .unwrap();
        let default_solutions = sidereon::solve_spp_from_rinex_obs(
            &broadcast,
            &rinex_obs,
            &default_opts,
            true,
            SolvePolicy::default(),
        )
        .unwrap();
        // Verify the custom signal policy + satellite filter actually changed the solved position.
        assert_ne!(
            exp_solutions[0]
                .solution
                .as_ref()
                .unwrap()
                .position
                .x_m
                .to_bits(),
            default_solutions[0]
                .solution
                .as_ref()
                .unwrap()
                .position
                .x_m
                .to_bits()
        );

        let mut out_in = ptr::null_mut();
        assert_eq!(
            sidereon_spp_inputs_from_rinex_obs_v3(obs_handle, nav_handle, &c_opts, &mut out_in),
            SidereonStatus::Ok
        );
        assert_eq!((*out_in).inner.len(), exp_inputs.len());
        for (got, exp) in (*out_in).inner.iter().zip(&exp_inputs) {
            assert_eq!(got.inputs.observations.len(), exp.inputs.observations.len());
            for (go, eo) in got.inputs.observations.iter().zip(&exp.inputs.observations) {
                assert_eq!(go.satellite_id, eo.satellite_id);
                assert_eq!(go.pseudorange_m.to_bits(), eo.pseudorange_m.to_bits());
            }
        }
        sidereon_rinex_spp_inputs_free(out_in);

        let mut out_in_src = ptr::null_mut();
        assert_eq!(
            sidereon_spp_inputs_from_rinex_obs_with_source_v3(
                obs_handle,
                &src_ref,
                &c_opts,
                &mut out_in_src
            ),
            SidereonStatus::Ok
        );
        assert_eq!((*out_in_src).inner.len(), exp_inputs.len());
        sidereon_rinex_spp_inputs_free(out_in_src);

        let mut out_sols = ptr::null_mut();
        assert_eq!(
            sidereon_solve_spp_from_rinex_obs_v3(
                nav_handle,
                obs_handle,
                &c_opts,
                true,
                ptr::null(),
                &mut out_sols
            ),
            SidereonStatus::Ok
        );
        let mut out_sols_src = ptr::null_mut();
        assert_eq!(
            sidereon_solve_spp_from_rinex_obs_with_source_v3(
                &src_ref,
                obs_handle,
                &c_opts,
                true,
                ptr::null(),
                &mut out_sols_src
            ),
            SidereonStatus::Ok
        );
        for handle in [out_sols, out_sols_src] {
            assert_eq!((*handle).inner.len(), exp_solutions.len());
            for (got, exp) in (*handle).inner.iter().zip(&exp_solutions) {
                let g = got.solution.as_ref().unwrap();
                let e = exp.solution.as_ref().unwrap();
                assert_eq!(
                    g.position.as_array().map(f64::to_bits),
                    e.position.as_array().map(f64::to_bits)
                );
                assert_eq!(g.rx_clock_s.to_bits(), e.rx_clock_s.to_bits());
            }
        }
        sidereon_rinex_spp_solutions_free(out_sols);
        sidereon_rinex_spp_solutions_free(out_sols_src);

        // 2. replace_default_signal_policy = true drops unlisted systems (only GPS remains).
        let mut replace_opts = c_opts;
        replace_opts.satellites_enabled = false;
        replace_opts.replace_default_signal_policy = true;
        let mut replaced_in = ptr::null_mut();
        assert_eq!(
            sidereon_spp_inputs_from_rinex_obs_v3(
                obs_handle,
                nav_handle,
                &replace_opts,
                &mut replaced_in
            ),
            SidereonStatus::Ok
        );
        let replaced = &*replaced_in;
        assert!(replaced.inner[0]
            .inputs
            .observations
            .iter()
            .all(|o| o.satellite_id.system == GnssSystem::Gps));
        sidereon_rinex_spp_inputs_free(replaced_in);

        // 3. Typed validation refusals: empty allow-list, bad ABI, duplicate system, bad code,
        //    duplicate code, invalid satellite token, duplicate satellite.
        let check_err = |opts: &SidereonRinexSppOptionsV3, expected: SidereonStatus| {
            let mut h = ptr::null_mut();
            assert_eq!(
                sidereon_spp_inputs_from_rinex_obs_v3(obs_handle, nav_handle, opts, &mut h),
                expected
            );
            assert!(h.is_null());
        };
        for satellites in [ptr::null(), sat_ptrs.as_ptr()] {
            let mut empty_allow = c_opts;
            empty_allow.satellites = satellites;
            empty_allow.satellite_count = 0;
            check_err(&empty_allow, SidereonStatus::InvalidArgument);
            crate::optional_list_tests::last_error_says("satellites must not be empty");
        }

        let mut bad_abi = c_opts;
        bad_abi.abi_version = 7;
        check_err(&bad_abi, SidereonStatus::InvalidArgument);

        let dup_sys_entries = [policy_entries[0], policy_entries[0]];
        let mut dup_sys = c_opts;
        dup_sys.signal_policy_entries = dup_sys_entries.as_ptr();
        dup_sys.signal_policy_entry_count = dup_sys_entries.len();
        check_err(&dup_sys, SidereonStatus::InvalidArgument);

        let bad_code_str = std::ffi::CString::new("c1c").unwrap();
        let bad_codes = [bad_code_str.as_ptr()];
        let bad_code_entry = [SidereonSignalPolicyEntry {
            system: SidereonGnssSystem::Gps as u32,
            codes: bad_codes.as_ptr(),
            code_count: 1,
        }];
        let mut bad_code = c_opts;
        bad_code.signal_policy_entries = bad_code_entry.as_ptr();
        bad_code.signal_policy_entry_count = 1;
        check_err(&bad_code, SidereonStatus::InvalidArgument);

        let dup_codes = [c1w.as_ptr(), c1w.as_ptr()];
        let dup_code_entry = [SidereonSignalPolicyEntry {
            system: SidereonGnssSystem::Gps as u32,
            codes: dup_codes.as_ptr(),
            code_count: 2,
        }];
        let mut dup_code = c_opts;
        dup_code.signal_policy_entries = dup_code_entry.as_ptr();
        dup_code.signal_policy_entry_count = 1;
        check_err(&dup_code, SidereonStatus::InvalidArgument);

        let bad_sat_str = std::ffi::CString::new("Z99").unwrap();
        let bad_sats = [bad_sat_str.as_ptr()];
        let mut bad_sat = c_opts;
        bad_sat.satellites = bad_sats.as_ptr();
        bad_sat.satellite_count = 1;
        check_err(&bad_sat, SidereonStatus::InvalidToken);

        let dup_sats = [sat_ptrs[0], sat_ptrs[0]];
        let mut dup_sat = c_opts;
        dup_sat.satellites = dup_sats.as_ptr();
        dup_sat.satellite_count = 2;
        check_err(&dup_sat, SidereonStatus::InvalidArgument);

        // 5. RTCM MSM V2 respects V3 options (empty message set validates and succeeds cleanly; bad ABI rejected).
        let empty_rtcm = SidereonRtcmMessages {
            messages: Vec::new(),
        };
        let mut rtcm_out = ptr::null_mut();
        assert_eq!(
            sidereon_spp_inputs_from_rtcm_msm_v2(
                &empty_rtcm,
                nav_handle,
                &c_opts,
                ptr::null(),
                0,
                &mut rtcm_out,
            ),
            SidereonStatus::Ok
        );
        assert_eq!((*rtcm_out).inner.len(), 0);
        sidereon_rinex_spp_inputs_free(rtcm_out);

        assert_eq!(
            sidereon_spp_inputs_from_rtcm_msm_v2(
                &empty_rtcm,
                nav_handle,
                &dup_sat,
                ptr::null(),
                0,
                &mut rtcm_out,
            ),
            SidereonStatus::InvalidArgument
        );
        assert!(rtcm_out.is_null());

        crate::rinex::sidereon_rinex_obs_free(obs_handle);
        crate::broadcast::sidereon_broadcast_ephemeris_free(nav_handle);
    }
}

#[test]
fn spp_placement_pseudoranges_refuses_duplicate_satellites() {
    let nav_text = include_str!("../tests/fixtures/nav/ESBC00DNK_R_20201770000_01D_MN.rnx");
    let obs_text =
        include_str!("../tests/fixtures/obs/ESBC00DNK_R_20201770000_01D_30S_MO_trim.rnx");
    let broadcast = BroadcastEphemeris::from_nav(nav_text).unwrap();
    let rinex_obs = sidereon::parse_rinex_obs(obs_text).unwrap();
    let opts = sidereon_core::positioning::RinexSppOptions::default_for(&rinex_obs).unwrap();
    let epoch_inputs = sidereon::spp_inputs_from_rinex_obs(&rinex_obs, &broadcast, &opts).unwrap();
    let mut sample = epoch_inputs[0].inputs.clone();
    sample.corrections.ionosphere = false;
    sample.corrections.troposphere = false;

    let sat_names: Vec<std::ffi::CString> = sample
        .observations
        .iter()
        .map(|o| std::ffi::CString::new(o.satellite_id.to_string()).unwrap())
        .collect();
    let c_obs: Vec<SidereonObservation> = sample
        .observations
        .iter()
        .zip(&sat_names)
        .map(|(o, n)| SidereonObservation {
            sat_id: n.as_ptr(),
            pseudorange_m: o.pseudorange_m,
        })
        .collect();
    let mut dup_rows: Vec<SidereonSppPlacementPseudorange> = sample
        .observations
        .iter()
        .zip(&sat_names)
        .map(|(o, n)| SidereonSppPlacementPseudorange {
            satellite: n.as_ptr(),
            pseudorange_m: o.pseudorange_m + 3.5,
        })
        .collect();
    // Duplicate the first satellite with a distinct pseudorange.
    dup_rows.push(SidereonSppPlacementPseudorange {
        satellite: sat_names[0].as_ptr(),
        pseudorange_m: sample.observations[0].pseudorange_m + 103.5,
    });

    unsafe {
        let mut b_handle = ptr::null_mut();
        assert_eq!(
            crate::broadcast::sidereon_broadcast_ephemeris_parse_nav(
                nav_text.as_ptr(),
                nav_text.len(),
                &mut b_handle
            ),
            SidereonStatus::Ok
        );
        let mut src_ref = std::mem::MaybeUninit::uninit();
        assert_eq!(
            crate::ephemeris_source::sidereon_ephemeris_source_ref_broadcast(
                b_handle,
                src_ref.as_mut_ptr()
            ),
            SidereonStatus::Ok
        );
        let src_ref = src_ref.assume_init();

        let mut v3 = std::mem::MaybeUninit::<SidereonSppInputsV3>::uninit();
        assert_eq!(
            sidereon_spp_inputs_v3_init(v3.as_mut_ptr()),
            SidereonStatus::Ok
        );
        let mut v3 = v3.assume_init();
        v3.base.base.observations = c_obs.as_ptr();
        v3.base.base.observation_count = c_obs.len();
        v3.base.base.t_rx_j2000_s = sample.t_rx_j2000_s;
        v3.base.base.t_rx_second_of_day_s = sample.t_rx_second_of_day_s;
        v3.base.base.day_of_year = sample.day_of_year;
        v3.base.base.initial_guess = sample.initial_guess;

        let dup_placement = SidereonSppPlacementOptionsV1 {
            pseudoranges: dup_rows.as_ptr(),
            count: dup_rows.len(),
            beidou_if_bias_corrected: 0,
        };
        let mut sol = ptr::null_mut();
        assert_eq!(
            sidereon_solve_spp_with_placement_pseudoranges(&src_ref, &v3, &dup_placement, &mut sol),
            SidereonStatus::InvalidArgument
        );
        assert!(sol.is_null());

        crate::broadcast::sidereon_broadcast_ephemeris_free(b_handle);
    }
}

#[test]
fn spp_batch_v3_serial_galileo_nequick_sbas_iono_validation_and_defaults() {
    use crate::engine_error::sidereon_last_engine_error_info;
    use crate::sbas::{
        sidereon_sbas_iono_grid_free, sidereon_sbas_iono_grid_from_igps, SidereonSbasIgp,
        SidereonSbasIgpV2, SidereonSbasIonoGrid,
    };

    let sp3_bytes = include_bytes!("../tests/fixtures/sp3/GRG0MGXFIN_20201760000_01D_15M_ORB.SP3");
    let sp3 = Sp3::parse(sp3_bytes)
        .unwrap()
        .with_interpolation_options(Sp3InterpolationOptions::default());
    let sp3_handle = SidereonSp3::new(sp3);

    // Mid-day epoch covered by GRG0MGXFIN 2020-06-24 (J2000 seconds).
    let t_rx = 646_272_000.0 + 43_200.0;
    let rx_true = [3_582_105.0_f64, 532_590.0, 5_232_754.0];
    let guess = [rx_true[0] + 50.0, rx_true[1] - 30.0, rx_true[2] + 20.0, 0.0];

    // Synthesize visible GPS + Galileo observations above 10 deg elevation.
    let mut gps_obs = Vec::new();
    let mut gal_obs = Vec::new();
    for prn in 1..=36 {
        for (sys, out_vec) in [
            (GnssSystem::Gps, &mut gps_obs),
            (GnssSystem::Galileo, &mut gal_obs),
        ] {
            let Ok(sat) = GnssSatelliteId::new(sys, prn) else {
                continue;
            };
            if let Ok(pred) = observables_predict(
                &sp3_handle.inner,
                sat,
                rx_true,
                t_rx,
                // The epoch is one step after the last record.
                PredictOptions::default().with_extrapolate(true),
            ) {
                if pred.elevation_deg > 10.0 {
                    let pr = pred.geometric_range_m
                        - pred.sat_clock_s.unwrap_or(0.0) * sidereon_core::constants::C_M_S
                        + 15.0;
                    out_vec.push(Observation {
                        satellite_id: sat,
                        pseudorange_m: pr,
                    });
                }
            }
        }
    }
    assert!(gps_obs.len() >= 5, "need >=5 visible GPS satellites");
    assert!(gal_obs.len() >= 5, "need >=5 visible Galileo satellites");

    let gps_names: Vec<std::ffi::CString> = gps_obs
        .iter()
        .map(|o| std::ffi::CString::new(o.satellite_id.to_string()).unwrap())
        .collect();
    let gps_c_obs: Vec<SidereonObservation> = gps_obs
        .iter()
        .zip(&gps_names)
        .map(|(o, s)| SidereonObservation {
            sat_id: s.as_ptr(),
            pseudorange_m: o.pseudorange_m,
        })
        .collect();
    let gal_names: Vec<std::ffi::CString> = gal_obs
        .iter()
        .map(|o| std::ffi::CString::new(o.satellite_id.to_string()).unwrap())
        .collect();
    let gal_c_obs: Vec<SidereonObservation> = gal_obs
        .iter()
        .zip(&gal_names)
        .map(|(o, s)| SidereonObservation {
            sat_id: s.as_ptr(),
            pseudorange_m: o.pseudorange_m,
        })
        .collect();

    // Build a global-covering SBAS ionospheric grid with non-zero vertical delay and reference epoch.
    let mut c_igps = Vec::new();
    let mut core_igps = Vec::new();
    for lat in (-10..=80).step_by(5) {
        for lon in (-30..=50).step_by(5) {
            c_igps.push(SidereonSbasIgpV2 {
                base: SidereonSbasIgp {
                    lat_deg: lat as f64,
                    lon_deg: lon as f64,
                    vertical_delay_m: 3.25,
                    has_give_variance_m2: true,
                    give_variance_m2: 0.25,
                },
                t0_j2000_s: t_rx - 60.0,
            });
            core_igps.push(sidereon_core::sbas::SbasIgp {
                lat_deg: lat as f64,
                lon_deg: lon as f64,
                vertical_delay_m: 3.25,
                give_variance_m2: Some(0.25),
                t0_j2000_s: t_rx - 60.0,
            });
        }
    }

    unsafe {
        let mut sbas_grid: *mut SidereonSbasIonoGrid = ptr::null_mut();
        assert_eq!(
            sidereon_sbas_iono_grid_from_igps(2, c_igps.as_ptr(), c_igps.len(), &mut sbas_grid),
            SidereonStatus::Ok
        );

        // 1. Default initialization matches SolveInputs::default() and SidereonSppBatchInputV2.
        let mut row_default = std::mem::MaybeUninit::<SidereonSppBatchInputV3>::uninit();
        assert_eq!(
            sidereon_spp_batch_input_v3_init(row_default.as_mut_ptr()),
            SidereonStatus::Ok
        );
        let row_default = row_default.assume_init();
        assert_eq!(
            row_default.struct_size as usize,
            std::mem::size_of::<SidereonSppBatchInputV3>()
        );
        assert_eq!(
            row_default.abi_version,
            SIDEREON_SPP_BATCH_INPUT_V3_ABI_VERSION
        );
        assert_eq!(
            row_default.inputs.abi_version,
            SIDEREON_SPP_INPUTS_V3_ABI_VERSION
        );
        assert!(!row_default.inputs.galileo_nequick.present);
        assert!(row_default.inputs.sbas_iono.is_null());
        assert_eq!(
            row_default.inputs.base.base.day_of_year.to_bits(),
            SolveInputs::default().day_of_year.to_bits()
        );

        // Row 0: Galileo with non-default Galileo NeQuick-G coefficients (case showing galileo_nequick changes result vs V2).
        let mut row_gal = row_default;
        row_gal.inputs.base.base.observations = gal_c_obs.as_ptr();
        row_gal.inputs.base.base.observation_count = gal_c_obs.len();
        row_gal.inputs.base.base.t_rx_j2000_s = t_rx;
        row_gal.inputs.base.base.t_rx_second_of_day_s = 43_200.0;
        row_gal.inputs.base.base.day_of_year = 176.0;
        row_gal.inputs.base.base.initial_guess = guess;
        row_gal.inputs.base.base.ionosphere = true;
        row_gal.inputs.base.base.klobuchar_alpha = KlobucharCoeffs::GPS_2004_01_01.alpha;
        row_gal.inputs.base.base.klobuchar_beta = KlobucharCoeffs::GPS_2004_01_01.beta;
        row_gal.inputs.base.base.troposphere = true;
        row_gal.inputs.base.base.with_geodetic = true;
        row_gal.inputs.galileo_nequick = SidereonGalileoNequickCoeffs {
            present: true,
            ai0: 95.5,
            ai1: 0.4,
            ai2: 0.005,
        };
        row_gal.inputs.models.troposphere_model =
            SidereonTroposphereModel::SaastamoinenNiell as u32;

        // Row 1: GPS with SBAS ionospheric grid (case showing sbas_iono changes result vs V2).
        let mut row_sbas = row_default;
        row_sbas.inputs.base.base.observations = gps_c_obs.as_ptr();
        row_sbas.inputs.base.base.observation_count = gps_c_obs.len();
        row_sbas.inputs.base.base.t_rx_j2000_s = t_rx;
        row_sbas.inputs.base.base.t_rx_second_of_day_s = 43_200.0;
        row_sbas.inputs.base.base.day_of_year = 176.0;
        row_sbas.inputs.base.base.initial_guess = guess;
        row_sbas.inputs.base.base.ionosphere = true;
        row_sbas.inputs.base.base.troposphere = true;
        row_sbas.inputs.base.base.with_geodetic = false;
        row_sbas.inputs.sbas_iono = sbas_grid;
        row_sbas.inputs.models.qzss_clock = SidereonQzssClock::Separate as u32;

        // Row 2: Plain GPS baseline matching V2 bit-for-bit.
        let mut row_plain = row_sbas;
        row_plain.inputs.sbas_iono = ptr::null();
        row_plain.inputs.base.base.klobuchar_alpha = KlobucharCoeffs::GPS_2004_01_01.alpha;
        row_plain.inputs.base.base.klobuchar_beta = KlobucharCoeffs::GPS_2004_01_01.beta;
        row_plain.inputs.models.qzss_clock = SidereonQzssClock::Gps as u32;

        let batch_rows = [row_gal, row_sbas, row_plain];
        let mut batch_v3 = ptr::null_mut();
        assert_eq!(
            sidereon_solve_spp_batch_v3_serial(
                &sp3_handle,
                batch_rows.as_ptr(),
                batch_rows.len(),
                &mut batch_v3,
            ),
            SidereonStatus::Ok
        );

        // Compare Row 2 with V2 batch call for exact default equality, and compare Row 0 & Row 1
        // with V2 (which lacks galileo_nequick and sbas_iono) to confirm both new fields change results.
        // Without the grid the solve takes a GPS set.
        let mut sbas_with_gps_set = row_sbas.inputs.base;
        sbas_with_gps_set.base.klobuchar_alpha = KlobucharCoeffs::GPS_2004_01_01.alpha;
        sbas_with_gps_set.base.klobuchar_beta = KlobucharCoeffs::GPS_2004_01_01.beta;
        let v2_rows = [
            SidereonSppBatchInputV2 {
                inputs: row_gal.inputs.base,
                models: row_gal.inputs.models,
            },
            SidereonSppBatchInputV2 {
                inputs: sbas_with_gps_set,
                models: row_sbas.inputs.models,
            },
            SidereonSppBatchInputV2 {
                inputs: row_plain.inputs.base,
                models: row_plain.inputs.models,
            },
        ];
        let mut batch_v2 = ptr::null_mut();
        assert_eq!(
            sidereon_solve_spp_batch_v2_serial(
                &sp3_handle,
                v2_rows.as_ptr(),
                v2_rows.len(),
                &mut batch_v2,
            ),
            SidereonStatus::Ok
        );

        let core_gal = SolveInputs {
            observations: gal_obs.clone(),
            t_rx_j2000_s: t_rx,
            t_rx_second_of_day_s: 43_200.0,
            day_of_year: 176.0,
            initial_guess: guess,
            corrections: Corrections {
                ionosphere: true,
                troposphere: true,
            },
            klobuchar: KlobucharCoeffs::GPS_2004_01_01,
            galileo_nequick: Some(GalileoNequickCoeffs {
                ai0: 95.5,
                ai1: 0.4,
                ai2: 0.005,
            }),
            troposphere_model: sidereon_core::positioning::TroposphereModel::SaastamoinenNiell,
            ..SolveInputs::default()
        };
        let core_sbas = SolveInputs {
            observations: gps_obs.clone(),
            t_rx_j2000_s: t_rx,
            t_rx_second_of_day_s: 43_200.0,
            day_of_year: 176.0,
            initial_guess: guess,
            corrections: Corrections {
                ionosphere: true,
                troposphere: true,
            },
            sbas_iono: Some(sidereon_core::sbas::SbasIonoGrid::new(core_igps, 2)),
            qzss_clock: sidereon_core::positioning::QzssClock::Separate,
            ..SolveInputs::default()
        };
        let mut core_plain = core_sbas.clone();
        core_plain.sbas_iono = None;
        core_plain.klobuchar = KlobucharCoeffs::GPS_2004_01_01;
        core_plain.qzss_clock = sidereon_core::positioning::QzssClock::Gps;

        let exp0 = sidereon::solve_spp(&sp3_handle.inner, &core_gal, true, SolvePolicy::default())
            .expect("core gal solve");
        let exp1 =
            sidereon::solve_spp(&sp3_handle.inner, &core_sbas, false, SolvePolicy::default())
                .expect("core sbas solve");
        let exp2 = sidereon::solve_spp(
            &sp3_handle.inner,
            &core_plain,
            false,
            SolvePolicy::default(),
        )
        .expect("core plain solve");

        let read_pos_clk = |batch: *const SidereonSppBatch, idx: usize| -> ([f64; 3], f64) {
            let mut sol = ptr::null_mut();
            assert_eq!(
                sidereon_spp_batch_solution(batch, idx, &mut sol),
                SidereonStatus::Ok
            );
            let mut pos = [0.0_f64; 3];
            let mut clk = 0.0_f64;
            assert_eq!(
                sidereon_spp_solution_position(sol, pos.as_mut_ptr(), 3),
                SidereonStatus::Ok
            );
            assert_eq!(
                sidereon_spp_solution_rx_clock_s(sol, &mut clk),
                SidereonStatus::Ok
            );
            sidereon_spp_solution_free(sol);
            (pos, clk)
        };

        for (idx, exp) in [(0, &exp0), (1, &exp1), (2, &exp2)] {
            let (pos, clk) = read_pos_clk(batch_v3, idx);
            assert_eq!(pos[0].to_bits(), exp.position.x_m.to_bits());
            assert_eq!(pos[1].to_bits(), exp.position.y_m.to_bits());
            assert_eq!(pos[2].to_bits(), exp.position.z_m.to_bits());
            assert_eq!(clk.to_bits(), exp.rx_clock_s.to_bits());
        }

        // Row 0 (galileo_nequick) and Row 1 (sbas_iono) differ from V2; Row 2 matches V2 by bits.
        let (v3_p0, v3_c0) = read_pos_clk(batch_v3, 0);
        let (v2_p0, v2_c0) = read_pos_clk(batch_v2, 0);
        assert!(
            v3_p0[0].to_bits() != v2_p0[0].to_bits() || v3_c0.to_bits() != v2_c0.to_bits(),
            "galileo_nequick must change Galileo SPP solution relative to V2"
        );
        let (v3_p1, v3_c1) = read_pos_clk(batch_v3, 1);
        let (v2_p1, v2_c1) = read_pos_clk(batch_v2, 1);
        assert!(
            v3_p1[0].to_bits() != v2_p1[0].to_bits() || v3_c1.to_bits() != v2_c1.to_bits(),
            "sbas_iono must change GPS SPP solution relative to V2"
        );
        let (v3_p2, v3_c2) = read_pos_clk(batch_v3, 2);
        let (v2_p2, v2_c2) = read_pos_clk(batch_v2, 2);
        assert_eq!(v3_p2.map(f64::to_bits), v2_p2.map(f64::to_bits));
        assert_eq!(v3_c2.to_bits(), v2_c2.to_bits());

        sidereon_spp_batch_free(batch_v2);
        sidereon_spp_batch_free(batch_v3);

        // 2. Null, wrong struct_size, and wrong abi_version arguments are refused and clear prior engine errors.
        assert_eq!(
            sidereon_spp_batch_input_v3_init(ptr::null_mut()),
            SidereonStatus::NullPointer
        );
        assert_eq!(
            sidereon_solve_spp_batch_v3_serial(
                &sp3_handle,
                batch_rows.as_ptr(),
                batch_rows.len(),
                ptr::null_mut(),
            ),
            SidereonStatus::NullPointer
        );
        let mut out_err = ptr::null_mut();
        assert_eq!(
            sidereon_solve_spp_batch_v3_serial(
                ptr::null(),
                batch_rows.as_ptr(),
                batch_rows.len(),
                &mut out_err,
            ),
            SidereonStatus::NullPointer
        );
        assert_eq!(
            sidereon_solve_spp_batch_v3_serial(&sp3_handle, ptr::null(), 1, &mut out_err),
            SidereonStatus::NullPointer
        );

        let sz = std::mem::size_of::<SidereonSppBatchInputV3>() as u32;
        for bad_sz in [0, sz - 1, sz + 1] {
            let mut bad = row_plain;
            bad.struct_size = bad_sz;
            out_err = ptr::dangling_mut();
            assert_eq!(
                sidereon_solve_spp_batch_v3_serial(&sp3_handle, &bad, 1, &mut out_err),
                SidereonStatus::InvalidArgument
            );
            assert!(out_err.is_null());
            let mut info = SidereonEngineErrorInfo {
                family: SidereonEngineErrorFamily::Spp,
                payload_len: 99,
            };
            assert_eq!(
                sidereon_last_engine_error_info(&mut info),
                SidereonStatus::Ok
            );
            assert_eq!(info.family, SidereonEngineErrorFamily::None);
        }
        let mut bad_ver = row_plain;
        bad_ver.abi_version = 99;
        assert_eq!(
            sidereon_solve_spp_batch_v3_serial(&sp3_handle, &bad_ver, 1, &mut out_err),
            SidereonStatus::InvalidArgument
        );
        assert!(out_err.is_null());

        let mut bad_inner = row_plain;
        bad_inner.inputs.abi_version = 99;
        assert_eq!(
            sidereon_solve_spp_batch_v3_serial(&sp3_handle, &bad_inner, 1, &mut out_err),
            SidereonStatus::InvalidArgument
        );
        assert!(out_err.is_null());

        sidereon_sbas_iono_grid_free(sbas_grid);
    }
}

#[test]
fn spp_batch_v3_serial_rejects_overlapping_output_without_corrupting_inputs() {
    use crate::engine_error::sidereon_last_engine_error_info;
    use crate::sbas::{
        sidereon_sbas_iono_grid_free, sidereon_sbas_iono_grid_from_igps,
        sidereon_sbas_iono_grid_iodi, SidereonSbasIgp, SidereonSbasIgpV2, SidereonSbasIonoGrid,
    };
    use crate::sp3::{sidereon_sp3_free, sidereon_sp3_load};

    let sp3_bytes = include_bytes!("../tests/fixtures/sp3/GRG0MGXFIN_20201760000_01D_15M_ORB.SP3");
    let t_rx = 646_272_000.0 + 43_200.0;
    let rx_true = [3_582_105.0_f64, 532_590.0, 5_232_754.0];
    let guess = [rx_true[0] + 50.0, rx_true[1] - 30.0, rx_true[2] + 20.0, 0.0];

    unsafe {
        let mut sp3_ptr: *mut SidereonSp3 = ptr::null_mut();
        assert_eq!(
            sidereon_sp3_load(sp3_bytes.as_ptr(), sp3_bytes.len(), &mut sp3_ptr),
            SidereonStatus::Ok
        );

        let mut gps_obs = Vec::new();
        for prn in 1..=36 {
            let Ok(sat) = GnssSatelliteId::new(GnssSystem::Gps, prn) else {
                continue;
            };
            if let Ok(pred) = observables_predict(
                &(*sp3_ptr).inner,
                sat,
                rx_true,
                t_rx,
                // The epoch is one step after the last record.
                PredictOptions::default().with_extrapolate(true),
            ) {
                if pred.elevation_deg > 10.0 {
                    let pr = pred.geometric_range_m
                        - pred.sat_clock_s.unwrap_or(0.0) * sidereon_core::constants::C_M_S
                        + 15.0;
                    gps_obs.push(Observation {
                        satellite_id: sat,
                        pseudorange_m: pr,
                    });
                }
            }
        }
        assert!(gps_obs.len() >= 5, "need >=5 visible GPS satellites");
        let gps_names: Vec<std::ffi::CString> = gps_obs
            .iter()
            .map(|o| std::ffi::CString::new(o.satellite_id.to_string()).unwrap())
            .collect();
        let mut gps_c_obs: Vec<SidereonObservation> = gps_obs
            .iter()
            .zip(&gps_names)
            .map(|(o, s)| SidereonObservation {
                sat_id: s.as_ptr(),
                pseudorange_m: o.pseudorange_m,
            })
            .collect();

        let mut c_igps = Vec::new();
        for lat in (-10..=80).step_by(5) {
            for lon in (-30..=50).step_by(5) {
                c_igps.push(SidereonSbasIgpV2 {
                    base: SidereonSbasIgp {
                        lat_deg: lat as f64,
                        lon_deg: lon as f64,
                        vertical_delay_m: 3.25,
                        has_give_variance_m2: true,
                        give_variance_m2: 0.25,
                    },
                    t0_j2000_s: t_rx - 60.0,
                });
            }
        }
        let mut sbas_grid: *mut SidereonSbasIonoGrid = ptr::null_mut();
        assert_eq!(
            sidereon_sbas_iono_grid_from_igps(2, c_igps.as_ptr(), c_igps.len(), &mut sbas_grid),
            SidereonStatus::Ok
        );

        let mut row = std::mem::MaybeUninit::<SidereonSppBatchInputV3>::uninit();
        assert_eq!(
            sidereon_spp_batch_input_v3_init(row.as_mut_ptr()),
            SidereonStatus::Ok
        );
        let mut row = row.assume_init();
        let obs_ptr = gps_c_obs.as_mut_ptr();
        row.inputs.base.base.observations = obs_ptr.cast_const();
        row.inputs.base.base.observation_count = gps_c_obs.len();
        row.inputs.base.base.t_rx_j2000_s = t_rx;
        row.inputs.base.base.t_rx_second_of_day_s = 43_200.0;
        row.inputs.base.base.day_of_year = 176.0;
        row.inputs.base.base.initial_guess = guess;
        row.inputs.base.base.ionosphere = true;
        row.inputs.base.base.troposphere = true;
        row.inputs.sbas_iono = sbas_grid;

        // Capture baseline solve before aliasing calls.
        let read_last_error_text = || -> String {
            let mut buf = [0u8; 512];
            let written = sidereon_last_error_message(buf.as_mut_ptr().cast(), buf.len());
            String::from_utf8(buf[..written].to_vec()).expect("UTF-8 last error message")
        };
        let row_ptr = ptr::addr_of_mut!(row);
        let mut baseline_batch = ptr::null_mut();
        assert_eq!(
            sidereon_solve_spp_batch_v3_serial(
                sp3_ptr.cast_const(),
                row_ptr.cast_const(),
                1,
                &mut baseline_batch,
            ),
            SidereonStatus::Ok
        );
        let mut base_pos = [0.0_f64; 3];
        let mut base_clk = 0.0_f64;
        let mut base_sol = ptr::null_mut();
        assert_eq!(
            sidereon_spp_batch_solution(baseline_batch, 0, &mut base_sol),
            SidereonStatus::Ok
        );
        assert_eq!(
            sidereon_spp_solution_position(base_sol, base_pos.as_mut_ptr(), 3),
            SidereonStatus::Ok
        );
        assert_eq!(
            sidereon_spp_solution_rx_clock_s(base_sol, &mut base_clk),
            SidereonStatus::Ok
        );
        sidereon_spp_solution_free(base_sol);
        sidereon_spp_batch_free(baseline_batch);

        // Seed a prior engine error to verify overlap rejection clears it.
        let mut seed_rep: *mut crate::satellite_events::SidereonSatelliteEventReport =
            ptr::null_mut();
        assert_eq!(
            crate::satellite_events::sidereon_sp3_orbit_events(
                ptr::null(),
                0,
                ptr::null(),
                &mut seed_rep,
            ),
            SidereonStatus::InvalidArgument
        );
        let mut seeded_info = SidereonEngineErrorInfo {
            family: SidereonEngineErrorFamily::None,
            payload_len: 0,
        };
        assert_eq!(
            sidereon_last_engine_error_info(&mut seeded_info),
            SidereonStatus::Ok
        );
        assert_eq!(
            seeded_info.family,
            SidereonEngineErrorFamily::SatelliteEvents
        );

        // 1. out_batch overlapping live sp3 handle must be refused without corrupting sp3.
        let sp3_alias = sp3_ptr.cast::<*mut SidereonSppBatch>();
        assert_eq!(
            sidereon_solve_spp_batch_v3_serial(
                sp3_ptr.cast_const(),
                row_ptr.cast_const(),
                1,
                sp3_alias,
            ),
            SidereonStatus::InvalidArgument
        );
        assert!(read_last_error_text().contains("overlaps"));
        let mut info = SidereonEngineErrorInfo {
            family: SidereonEngineErrorFamily::Spp,
            payload_len: 99,
        };
        assert_eq!(
            sidereon_last_engine_error_info(&mut info),
            SidereonStatus::Ok
        );
        assert_eq!(info.family, SidereonEngineErrorFamily::None);

        // 2. out_batch overlapping epochs slice must be refused without modifying row header.
        let orig_size = (*row_ptr).struct_size;
        let orig_ver = (*row_ptr).abi_version;
        let epochs_alias = row_ptr.cast::<*mut SidereonSppBatch>();
        assert_eq!(
            sidereon_solve_spp_batch_v3_serial(
                sp3_ptr.cast_const(),
                row_ptr.cast_const(),
                1,
                epochs_alias,
            ),
            SidereonStatus::InvalidArgument
        );
        assert!(read_last_error_text().contains("overlaps"));
        assert_eq!((*row_ptr).struct_size, orig_size);
        assert_eq!((*row_ptr).abi_version, orig_ver);

        // 3. out_batch overlapping live sbas_iono handle must be refused without corrupting it.
        let sbas_alias = sbas_grid.cast::<*mut SidereonSppBatch>();
        assert_eq!(
            sidereon_solve_spp_batch_v3_serial(
                sp3_ptr.cast_const(),
                row_ptr.cast_const(),
                1,
                sbas_alias,
            ),
            SidereonStatus::InvalidArgument
        );
        assert!(read_last_error_text().contains("overlaps"));
        let mut iodi = 0u8;
        assert_eq!(
            sidereon_sbas_iono_grid_iodi(sbas_grid, &mut iodi),
            SidereonStatus::Ok
        );
        assert_eq!(iodi, 2);

        // 4. out_batch overlapping observations array must be refused without modifying observations.
        let orig_sat_ptr = (*obs_ptr).sat_id;
        let orig_pr_bits = (*obs_ptr).pseudorange_m.to_bits();
        let obs_alias = obs_ptr.cast::<*mut SidereonSppBatch>();
        assert_eq!(
            sidereon_solve_spp_batch_v3_serial(
                sp3_ptr.cast_const(),
                row_ptr.cast_const(),
                1,
                obs_alias,
            ),
            SidereonStatus::InvalidArgument
        );
        assert!(read_last_error_text().contains("overlaps"));
        assert_eq!((*obs_ptr).sat_id, orig_sat_ptr);
        assert_eq!((*obs_ptr).pseudorange_m.to_bits(), orig_pr_bits);

        // 5. All handles and inputs remain completely intact and reproduce the baseline by bits.
        let mut after_batch = ptr::null_mut();
        assert_eq!(
            sidereon_solve_spp_batch_v3_serial(
                sp3_ptr.cast_const(),
                row_ptr.cast_const(),
                1,
                &mut after_batch,
            ),
            SidereonStatus::Ok
        );
        let mut after_pos = [0.0_f64; 3];
        let mut after_clk = 0.0_f64;
        let mut after_sol = ptr::null_mut();
        assert_eq!(
            sidereon_spp_batch_solution(after_batch, 0, &mut after_sol),
            SidereonStatus::Ok
        );
        assert_eq!(
            sidereon_spp_solution_position(after_sol, after_pos.as_mut_ptr(), 3),
            SidereonStatus::Ok
        );
        assert_eq!(
            sidereon_spp_solution_rx_clock_s(after_sol, &mut after_clk),
            SidereonStatus::Ok
        );
        for i in 0..3 {
            assert_eq!(after_pos[i].to_bits(), base_pos[i].to_bits());
        }
        assert_eq!(after_clk.to_bits(), base_clk.to_bits());

        sidereon_spp_solution_free(after_sol);
        sidereon_spp_batch_free(after_batch);
        sidereon_sbas_iono_grid_free(sbas_grid);
        sidereon_sp3_free(sp3_ptr);
    }
}

#[test]
fn rinex_spp_inputs_epoch_inputs_v3_preserves_galileo_nequick_and_models() {
    let nav_text = include_str!("../tests/fixtures/nav/ESBC00DNK_R_20201770000_01D_MN.rnx");
    let obs_text =
        include_str!("../tests/fixtures/obs/ESBC00DNK_R_20201770000_01D_30S_MO_trim.rnx");
    let end = obs_text
        .match_indices("\n>")
        .nth(1)
        .map_or(obs_text.len(), |(i, _)| i + 1);
    let obs_first = &obs_text[..end];
    let obs = SidereonRinexObs {
        inner: RinexObs::parse(obs_first).unwrap(),
    };

    unsafe {
        let mut nav = ptr::null_mut();
        assert_eq!(
            crate::broadcast::sidereon_broadcast_ephemeris_parse_nav(
                nav_text.as_ptr(),
                nav_text.len(),
                &mut nav,
            ),
            SidereonStatus::Ok
        );
        let mut opts_v3 = std::mem::MaybeUninit::<SidereonRinexSppOptionsV3>::uninit();
        assert_eq!(
            sidereon_rinex_spp_options_v3_init(opts_v3.as_mut_ptr()),
            SidereonStatus::Ok
        );
        let mut opts_v3 = opts_v3.assume_init();
        opts_v3.base.galileo_ionosphere = SidereonGalileoIonosphereModel::NequickG as u32;
        opts_v3.base.models.qzss_clock = SidereonQzssClock::Separate as u32;
        opts_v3.base.models.troposphere_model = SidereonTroposphereModel::SaastamoinenNiell as u32;

        let mut assembled = ptr::null_mut();
        assert_eq!(
            sidereon_spp_inputs_from_rinex_obs_v3(&obs, nav, &opts_v3, &mut assembled),
            SidereonStatus::Ok
        );

        // Compare extracted SidereonSppInputsV3 against core assembly bit for bit.
        let mut core_opts =
            sidereon_core::positioning::RinexSppOptions::default_for(&obs.inner).unwrap();
        core_opts.galileo_ionosphere = sidereon_core::positioning::GalileoIonosphereModel::NequickG;
        core_opts.qzss_clock = sidereon_core::positioning::QzssClock::Separate;
        core_opts.troposphere_model =
            sidereon_core::positioning::TroposphereModel::SaastamoinenNiell;
        let core_assembled =
            sidereon::spp_inputs_from_rinex_obs(&obs.inner, (*nav).inner.as_ref(), &core_opts)
                .unwrap();
        let exp = &core_assembled[0].inputs;
        let exp_gal = exp
            .galileo_nequick
            .expect("ESBC NAV header carries Galileo NeQuick-G coefficients");

        let mut extracted_v3 = std::mem::MaybeUninit::<SidereonSppInputsV3>::uninit();
        assert_eq!(
            sidereon_rinex_spp_inputs_epoch_inputs_v3(assembled, 0, extracted_v3.as_mut_ptr()),
            SidereonStatus::Ok
        );
        let extracted_v3 = extracted_v3.assume_init();
        assert_eq!(extracted_v3.abi_version, SIDEREON_SPP_INPUTS_V3_ABI_VERSION);
        assert!(extracted_v3.galileo_nequick.present);
        assert_eq!(
            extracted_v3.galileo_nequick.ai0.to_bits(),
            exp_gal.ai0.to_bits()
        );
        assert_eq!(
            extracted_v3.galileo_nequick.ai1.to_bits(),
            exp_gal.ai1.to_bits()
        );
        assert_eq!(
            extracted_v3.galileo_nequick.ai2.to_bits(),
            exp_gal.ai2.to_bits()
        );
        assert!(extracted_v3.sbas_iono.is_null());
        assert_eq!(
            extracted_v3.models.qzss_clock,
            SidereonQzssClock::Separate as u32
        );
        assert_eq!(
            extracted_v3.models.troposphere_model,
            SidereonTroposphereModel::SaastamoinenNiell as u32
        );

        // Solving the extracted V3 row through sidereon_solve_spp_v3 matches core solve_spp by bits
        // and differs from solving the V2 view (which dropped galileo_nequick and models).
        let mut src_ref = std::mem::MaybeUninit::uninit();
        assert_eq!(
            crate::ephemeris_source::sidereon_ephemeris_source_ref_broadcast(
                nav,
                src_ref.as_mut_ptr()
            ),
            SidereonStatus::Ok
        );
        let src_ref = src_ref.assume_init();
        let mut sol_v3 = ptr::null_mut();
        assert_eq!(
            sidereon_solve_spp_v3(&src_ref, &extracted_v3, &mut sol_v3),
            SidereonStatus::Ok
        );
        let exp_sol =
            sidereon::solve_spp((*nav).inner.as_ref(), exp, false, SolvePolicy::default())
                .expect("core solve_spp");
        let mut got_pos = [0.0_f64; 3];
        let mut got_clk = 0.0_f64;
        assert_eq!(
            sidereon_spp_solution_position(sol_v3, got_pos.as_mut_ptr(), 3),
            SidereonStatus::Ok
        );
        assert_eq!(
            sidereon_spp_solution_rx_clock_s(sol_v3, &mut got_clk),
            SidereonStatus::Ok
        );
        assert_eq!(got_pos[0].to_bits(), exp_sol.position.x_m.to_bits());
        assert_eq!(got_pos[1].to_bits(), exp_sol.position.y_m.to_bits());
        assert_eq!(got_pos[2].to_bits(), exp_sol.position.z_m.to_bits());
        assert_eq!(got_clk.to_bits(), exp_sol.rx_clock_s.to_bits());
        sidereon_spp_solution_free(sol_v3);

        // Out-of-range index and null pointer checks.
        let mut oob_out = std::mem::MaybeUninit::<SidereonSppInputsV3>::uninit();
        assert_eq!(
            sidereon_rinex_spp_inputs_epoch_inputs_v3(assembled, 999, oob_out.as_mut_ptr()),
            SidereonStatus::InvalidArgument
        );
        let oob_out = oob_out.assume_init();
        assert_eq!(oob_out.abi_version, SIDEREON_SPP_INPUTS_V3_ABI_VERSION);
        assert!(!oob_out.galileo_nequick.present);
        let mut oob_copy = oob_out;
        assert_eq!(
            sidereon_rinex_spp_inputs_epoch_inputs_v3(ptr::null(), 0, &mut oob_copy),
            SidereonStatus::NullPointer
        );
        assert_eq!(
            sidereon_rinex_spp_inputs_epoch_inputs_v3(assembled, 0, ptr::null_mut()),
            SidereonStatus::NullPointer
        );

        sidereon_rinex_spp_inputs_free(assembled);
        crate::broadcast::sidereon_broadcast_ephemeris_free(nav);
    }
}

#[test]
fn spp_batch_input_v3_abi_size_and_offsets() {
    use std::mem::{align_of, offset_of, size_of};

    assert_eq!(offset_of!(SidereonSppBatchInputV3, struct_size), 0);
    assert_eq!(offset_of!(SidereonSppBatchInputV3, abi_version), 4);
    assert!(
        offset_of!(SidereonSppBatchInputV3, inputs)
            > offset_of!(SidereonSppBatchInputV3, abi_version)
    );
    assert_eq!(
        offset_of!(SidereonSppBatchInputV3, inputs) % align_of::<SidereonSppInputsV3>(),
        0
    );
    assert_eq!(
        size_of::<SidereonSppBatchInputV3>(),
        offset_of!(SidereonSppBatchInputV3, inputs) + size_of::<SidereonSppInputsV3>()
    );
    assert!(size_of::<SidereonSppBatchInputV3>() > size_of::<SidereonSppBatchInputV2>());

    // Existing V2 struct keeps its exact field layout.
    assert_eq!(offset_of!(SidereonSppBatchInputV2, inputs), 0);
    assert_eq!(
        offset_of!(SidereonSppBatchInputV2, models),
        size_of::<SidereonSppInputsV2>()
    );
}

#[test]
fn fallback_v2_applies_models_policy_and_broadcast_inputs() {
    use sidereon_core::positioning::{
        solve_with_fallback_with_options, FallbackOptions, SolvePolicy,
    };

    let sp3_text = include_str!("../tests/fixtures/sp3/made_up_day_20201770000_01D_05M.sp3");
    let nav_text = include_str!("../tests/fixtures/nav/ESBC00DNK_R_20201770000_01D_MN.rnx");
    let obs_text =
        include_str!("../tests/fixtures/obs/ESBC00DNK_R_20201770000_01D_30S_MO_trim.rnx");
    let sp3 = Sp3::parse(sp3_text.as_bytes()).unwrap();
    let broadcast = BroadcastEphemeris::from_nav(nav_text).unwrap();
    let rinex_obs = sidereon::parse_rinex_obs(obs_text).unwrap();
    let opts = sidereon_core::positioning::RinexSppOptions::default_for(&rinex_obs).unwrap();
    let epoch_inputs = sidereon::spp_inputs_from_rinex_obs(&rinex_obs, &broadcast, &opts).unwrap();
    let sample = &epoch_inputs[0].inputs;
    let rows: Vec<_> = sample
        .observations
        .iter()
        .filter(|o| o.satellite_id.system == GnssSystem::Gps)
        .collect();
    let tokens: Vec<std::ffi::CString> = rows
        .iter()
        .map(|o| std::ffi::CString::new(o.satellite_id.to_string()).unwrap())
        .collect();
    let c_obs: Vec<SidereonObservation> = rows
        .iter()
        .zip(&tokens)
        .map(|(o, t)| SidereonObservation {
            sat_id: t.as_ptr(),
            pseudorange_m: o.pseudorange_m,
        })
        .collect();

    unsafe {
        let mut v3 = std::mem::MaybeUninit::<SidereonSppInputsV3>::uninit();
        assert_eq!(
            sidereon_spp_inputs_v3_init(v3.as_mut_ptr()),
            SidereonStatus::Ok
        );
        let mut v3 = v3.assume_init();
        v3.base.base.observations = c_obs.as_ptr();
        v3.base.base.observation_count = c_obs.len();
        v3.base.base.t_rx_j2000_s = sample.t_rx_j2000_s;
        v3.base.base.t_rx_second_of_day_s = sample.t_rx_second_of_day_s;
        v3.base.base.day_of_year = sample.day_of_year;
        v3.base.base.initial_guess = sample.initial_guess;
        v3.base.base.ionosphere = true;
        v3.base.base.troposphere = true;
        v3.base.base.klobuchar_alpha = sample.klobuchar.alpha;
        v3.base.base.klobuchar_beta = sample.klobuchar.beta;
        v3.models.troposphere_model = SidereonTroposphereModel::SaastamoinenNiell as u32;
        // Another ionosphere on broadcast, for the same measurement.
        let mut other = v3;
        other.base.base.klobuchar_alpha = [0.0; 4];
        other.base.base.klobuchar_beta = [0.0; 4];
        let with_geodetic = v3.base.base.with_geodetic;
        let core_precise = build_spp_solve_inputs_v3("test", &v3).unwrap();
        let core_other = build_spp_solve_inputs_v3("test", &other).unwrap();

        let set = [sp3];
        let handle = SidereonSp3::new(set[0].clone());
        let products = [&handle as *const SidereonSp3];
        let mut nav = ptr::null_mut();
        assert_eq!(
            crate::broadcast::sidereon_broadcast_ephemeris_parse_nav(
                nav_text.as_ptr(),
                nav_text.len(),
                &mut nav
            ),
            SidereonStatus::Ok
        );
        let mut options = std::mem::MaybeUninit::<SidereonFallbackOptions>::uninit();
        assert_eq!(
            sidereon_fallback_options_init(options.as_mut_ptr()),
            SidereonStatus::Ok
        );
        let defaults = options.assume_init();
        let mut policy = v3.base.policy;
        policy.validation.max_pdop_enabled = true;
        policy.validation.max_pdop = 1_000.0;
        let core_policy = SolvePolicy::default()
            .with_validation(SolutionValidationOptions::default().with_max_pdop(Some(1_000.0)));
        let core_options = || FallbackOptions::default().with_geodetic(with_geodetic);
        let with_policy = SidereonFallbackOptions {
            policy: &policy,
            ..defaults
        };
        let with_inputs = SidereonFallbackOptions {
            broadcast_inputs: &other,
            ..defaults
        };
        let solve = |count: usize, options: *const SidereonFallbackOptions| {
            let mut out = ptr::null_mut();
            let status = sidereon_solve_with_fallback_v2(
                products.as_ptr(),
                count,
                nav,
                &v3,
                options,
                &mut out,
            );
            (status, out)
        };

        // The product, broadcast without a product, a policy, other inputs.
        for (count, options, core) in [
            (1, ptr::null(), core_options()),
            (0, &defaults as *const _, core_options()),
            (
                1,
                &with_policy,
                core_options().with_policy(Some(core_policy)),
            ),
            (
                0,
                &with_inputs,
                core_options().with_broadcast_inputs(Some(&core_other)),
            ),
        ] {
            let expected =
                solve_with_fallback_with_options(&set[..count], &broadcast, &core_precise, core)
                    .unwrap();
            let (status, out) = solve(count, options);
            assert_eq!(status, SidereonFallbackStatus::Ok);
            assert_eq!(
                (*out).solution.position.as_array().map(f64::to_bits),
                expected.solution.position.as_array().map(f64::to_bits)
            );
            assert_eq!((*out).source.is_precise(), expected.source.is_precise());
            assert_eq!((*out).source.is_precise(), count == 1);
            assert_eq!(
                (*out).solution.geodetic.is_some(),
                expected.solution.geodetic.is_some()
            );
            sidereon_sourced_solution_free(out);
        }

        // A refused fix of the product is not replaced by one from broadcast.
        policy.validation.max_pdop = 0.1;
        let narrow = SidereonFallbackOptions {
            policy: &policy,
            ..defaults
        };
        for (count, status) in [
            (1, SidereonFallbackStatus::PreciseSolve),
            (0, SidereonFallbackStatus::BroadcastSolve),
        ] {
            let (got, out) = solve(count, &narrow);
            assert_eq!(got, status);
            assert!(out.is_null());
        }

        // Broadcast inputs of another measurement, a policy inside the inputs, and
        // options that were not initialized are refused.
        other.base.base.t_rx_j2000_s += 1.0;
        let other_epoch = SidereonFallbackOptions {
            broadcast_inputs: &other,
            ..defaults
        };
        assert_eq!(
            solve(1, &other_epoch).0,
            SidereonFallbackStatus::InvalidArgument
        );
        other.base.base.t_rx_j2000_s = v3.base.base.t_rx_j2000_s;
        other.base.policy.coarse_search_enabled = true;
        let inner_policy = SidereonFallbackOptions {
            broadcast_inputs: &other,
            ..defaults
        };
        assert_eq!(
            solve(1, &inner_policy).0,
            SidereonFallbackStatus::InvalidArgument
        );
        let wrong_size = SidereonFallbackOptions {
            struct_size: 0,
            ..defaults
        };
        assert_eq!(
            solve(1, &wrong_size).0,
            SidereonFallbackStatus::InvalidArgument
        );
        crate::broadcast::sidereon_broadcast_ephemeris_free(nav);
    }
}
