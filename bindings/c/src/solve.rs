use super::*;
use crate::ephemeris_source::SourceArg;
use sidereon_core::estimation::{
    estimate, EstimateError, EstimateInput, EstimateOptions, EstimateOutput, StrategyId,
};
use sidereon_core::positioning::{
    solve_with_fallback_with_options, FallbackOptions, FallbackPolicyError,
};

fn ppp_auto_init_error_value(
    error: &sidereon_core::precise_positioning::PppAutoInitError,
) -> serde_json::Value {
    use sidereon_core::precise_positioning::PppAutoInitError as E;
    match error {
        E::EmptyEpochs => serde_json::json!({"kind": "empty_epochs", "fields": {}}),
        E::CodeSeedFailed {
            epoch_index,
            source,
        } => serde_json::json!({
            "kind": "code_seed_failed",
            "fields": {
                "epoch_index": epoch_index,
                "cause": crate::engine_error::spp_error_value(source),
            },
        }),
        E::Float(source) => serde_json::json!({
            "kind": "float",
            "fields": {
                "cause": crate::engine_error::ppp_float_solve_error_value(source),
            },
        }),
        E::Fixed(source) => serde_json::json!({
            "kind": "fixed",
            "fields": {
                "cause": crate::engine_error::ppp_fixed_solve_error_value(source),
            },
        }),
    }
}

/// Solve a static multi-epoch float RTK baseline. On success writes a newly
/// owned solution handle to *out_solution. Release it with
/// sidereon_rtk_float_solution_free.
///
/// Safety: config must point to a valid SidereonRtkFloatConfig and
/// out_solution must point to storage for a SidereonRtkFloatSolution*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_rtk_float(
    config: *const SidereonRtkFloatConfig,
    out_solution: *mut *mut SidereonRtkFloatSolution,
) -> SidereonStatus {
    solve_rtk_float_impl("sidereon_solve_rtk_float", None, config, out_solution)
}

/// The float solve, under the reference strategy or a stated one for RTK.
pub(crate) unsafe fn solve_rtk_float_impl(
    fn_name: &str,
    strategy: Option<StrategyId>,
    config: *const SidereonRtkFloatConfig,
    out_solution: *mut *mut SidereonRtkFloatSolution,
) -> SidereonStatus {
    engine_error_operation_boundary(fn_name, SidereonStatus::Panic, || {
        let out_solution = c_try!(require_out(out_solution, fn_name, "out_solution"));
        let input_result = (|| {
            let config = require_ref(config, fn_name, "config")?;
            let epochs = rtk_epochs_from_c(fn_name, config.epochs, config.epoch_count)?;
            let ambiguity_ids = rtk_id_list_from_c(
                fn_name,
                config.ambiguity_ids,
                config.ambiguity_id_count,
                "ambiguity_ids",
            )?;
            let model = rtk_model_from_c(fn_name, &config.model)?;
            let receiver_antenna = rtk_receiver_antenna_from_c(fn_name, config.receiver_antenna)?;
            let opts = rtk_float_options_from_c(&config.options);
            Ok((
                epochs,
                ambiguity_ids,
                model,
                receiver_antenna,
                opts,
                config.base_ecef_m,
                config.initial_baseline_m,
            ))
        })();
        *out_solution = ptr::null_mut();
        let (epochs, ambiguity_ids, model, receiver_antenna, opts, base_ecef_m, initial_baseline_m) =
            c_try!(input_result);

        let inner = c_try!(guard(fn_name, SidereonStatus::Solve, || {
            let Some(strategy) = strategy else {
                return sidereon::solve_rtk_float(
                    &epochs,
                    base_ecef_m,
                    &ambiguity_ids,
                    initial_baseline_m,
                    &model,
                    opts,
                    receiver_antenna.as_ref(),
                );
            };
            let input = EstimateInput::RtkFloat {
                epochs: &epochs,
                base: base_ecef_m,
                ambiguity_ids: &ambiguity_ids,
                initial_baseline_m,
                model: &model,
                opts,
                receiver_antenna_corrections: receiver_antenna.as_ref(),
            };
            match estimate(input, EstimateOptions::new(strategy)) {
                Ok(EstimateOutput::RtkFloat(solution)) => Ok(*solution),
                Err(EstimateError::RtkFloat(error)) => Err(sidereon::Error::RtkFloat(error)),
                _ => unreachable!("the strategy was checked"),
            }
        }));
        write_boxed_handle(
            out_solution,
            SidereonRtkFloatSolution { inner, base_ecef_m },
        );
        SidereonStatus::Ok
    })
}

/// Solve a static integer-fixed RTK baseline with residual validation. On
/// success writes a newly owned solution handle to *out_solution. Release it
/// with sidereon_rtk_fixed_solution_free.
///
/// Safety: config must point to a valid SidereonRtkFixedConfig and
/// out_solution must point to storage for a SidereonRtkFixedSolution*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_rtk_fixed(
    config: *const SidereonRtkFixedConfig,
    out_solution: *mut *mut SidereonRtkFixedSolution,
) -> SidereonStatus {
    solve_rtk_fixed_impl("sidereon_solve_rtk_fixed", None, config, out_solution)
}

/// The fixed solve, under the reference strategy or a stated one for RTK.
pub(crate) unsafe fn solve_rtk_fixed_impl(
    fn_name: &str,
    strategy: Option<StrategyId>,
    config: *const SidereonRtkFixedConfig,
    out_solution: *mut *mut SidereonRtkFixedSolution,
) -> SidereonStatus {
    engine_error_operation_boundary(fn_name, SidereonStatus::Panic, || {
        let out_solution = c_try!(require_out(out_solution, fn_name, "out_solution"));
        let input_result = (|| {
            let config = require_ref(config, fn_name, "config")?;
            let epochs = rtk_epochs_from_c(fn_name, config.epochs, config.epoch_count)?;
            let ambiguity_ids = rtk_id_list_from_c(
                fn_name,
                config.ambiguity_ids,
                config.ambiguity_id_count,
                "ambiguity_ids",
            )?;
            let ambiguity_satellites = rtk_ambiguity_satellite_map_from_c(
                fn_name,
                config.ambiguity_satellites,
                config.ambiguity_satellite_count,
            )?;
            let wavelengths_m = rtk_f64_map_from_c(
                fn_name,
                config.wavelengths_m,
                config.wavelength_count,
                "wavelengths_m",
            )?;
            let offsets_m =
                rtk_f64_map_from_c(fn_name, config.offsets_m, config.offset_count, "offsets_m")?;
            let model = rtk_model_from_c(fn_name, &config.model)?;
            let receiver_antenna = rtk_receiver_antenna_from_c(fn_name, config.receiver_antenna)?;
            let float_only_systems = rtk_float_only_systems_from_c(
                fn_name,
                config.float_only_systems,
                config.float_only_system_count,
            )?;
            let float_options = rtk_float_options_from_c(&config.float_options);
            let fixed_options = rtk_fixed_options_from_c(&config.fixed_options);
            let residual_options = rtk_residual_options_from_c(&config.residual_options);
            Ok((
                epochs,
                ambiguity_ids,
                ambiguity_satellites,
                wavelengths_m,
                offsets_m,
                model,
                receiver_antenna,
                float_only_systems,
                float_options,
                fixed_options,
                residual_options,
                config.base_ecef_m,
                config.initial_baseline_m,
            ))
        })();
        *out_solution = ptr::null_mut();
        let (
            epochs,
            ambiguity_ids,
            ambiguity_satellites,
            wavelengths_m,
            offsets_m,
            model,
            receiver_antenna,
            float_only_systems,
            float_options,
            fixed_options,
            residual_options,
            base_ecef_m,
            initial_baseline_m,
        ) = c_try!(input_result);
        let ambiguities = AmbiguitySet {
            ids: &ambiguity_ids,
            satellites: &ambiguity_satellites,
            scale: AmbiguityScale {
                wavelengths_m: &wavelengths_m,
                offsets_m: &offsets_m,
            },
            float_only_systems: &float_only_systems,
        };
        let opts = ValidatedFixedSolveOpts {
            float: float_options,
            fixed: fixed_options,
            residual: residual_options,
        };

        let inner = c_try!(guard(fn_name, SidereonStatus::Solve, || {
            let Some(strategy) = strategy else {
                return sidereon::solve_rtk_fixed(
                    &epochs,
                    base_ecef_m,
                    ambiguities,
                    initial_baseline_m,
                    &model,
                    opts,
                    receiver_antenna.as_ref(),
                );
            };
            let input = EstimateInput::RtkFixed {
                epochs: &epochs,
                base: base_ecef_m,
                initial_ambiguities: ambiguities,
                initial_baseline_m,
                model: &model,
                opts,
                receiver_antenna_corrections: receiver_antenna.as_ref(),
            };
            match estimate(input, EstimateOptions::new(strategy)) {
                Ok(EstimateOutput::RtkFixed(solution)) => Ok(*solution),
                Err(EstimateError::RtkFixed(error)) => Err(sidereon::Error::RtkFixed(error)),
                _ => unreachable!("the strategy was checked"),
            }
        }));
        write_boxed_handle(
            out_solution,
            SidereonRtkFixedSolution { inner, base_ecef_m },
        );
        SidereonStatus::Ok
    })
}

/// Solve a static multi-epoch float PPP arc. On success writes a newly owned
/// solution handle to *out_solution. Release it with
/// sidereon_ppp_float_solution_free.
/// A refused input, including no epochs, is `SIDEREON_STATUS_INVALID_ARGUMENT`, and a
/// solve that does not succeed is `SIDEREON_STATUS_SOLVE`.
///
/// Safety: sp3 and config must point to live handles/structs, and out_solution
/// must point to storage for a SidereonPppFloatSolution*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_ppp_float(
    sp3: *const SidereonSp3,
    config: *const SidereonPppFloatConfig,
    out_solution: *mut *mut SidereonPppFloatSolution,
) -> SidereonStatus {
    let fn_name = "sidereon_solve_ppp_float";
    engine_error_operation_boundary(fn_name, SidereonStatus::Panic, || {
        let out_solution = c_try!(require_out(out_solution, fn_name, "out_solution"));
        c_try!(reject_output_overlaps_handle(
            fn_name,
            out_solution,
            "out_solution",
            sp3,
            "sp3"
        ));
        let input_result = (|| {
            let sp3 = require_ref(sp3, fn_name, "sp3")?;
            let config = require_ref(config, fn_name, "config")?;
            let epochs = ppp_epochs_from_c(fn_name, config.epochs, config.epoch_count)?;
            let initial_state =
                ppp_float_state_from_c(fn_name, &config.initial_state, epochs.len())?;
            let solve_config = ppp_float_config_from_c(fn_name, config)?;
            Ok((sp3, epochs, initial_state, solve_config))
        })();
        *out_solution = ptr::null_mut();
        let (sp3, epochs, initial_state, solve_config) = c_try!(input_result);
        let inner =
            match sidereon::solve_ppp_float(&sp3.inner, &epochs, initial_state, solve_config) {
                Ok(inner) => inner,
                Err(error) => return map_ppp_facade_error(fn_name, &error, error.to_string()),
            };
        write_boxed_handle(out_solution, SidereonPppFloatSolution { inner });
        SidereonStatus::Ok
    })
}

/// Solve a static multi-epoch float PPP arc with the additive residual-ionosphere
/// configuration. This delegates to the same engine solve as the legacy route.
/// A refused input, including no epochs, is `SIDEREON_STATUS_INVALID_ARGUMENT`, and a
/// solve that does not succeed is `SIDEREON_STATUS_SOLVE`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_ppp_float_v2(
    sp3: *const SidereonSp3,
    config: *const SidereonPppFloatConfigV2,
    out_solution: *mut *mut SidereonPppFloatSolution,
) -> SidereonStatus {
    const FN: &str = "sidereon_solve_ppp_float_v2";
    solve_ppp_float_impl(
        FN,
        None,
        SourceArg::Sp3(sp3),
        config,
        ptr::null(),
        out_solution,
    )
}

/// `sidereon_solve_ppp_float_v2` with precomputed correction tables (tides, phase
/// wind-up, satellite antenna, code bias), indexed like the epochs of config.
/// correction_lookup is NULL for none.
/// A refused input, including no epochs, is `SIDEREON_STATUS_INVALID_ARGUMENT`, and a
/// solve that does not succeed is `SIDEREON_STATUS_SOLVE`.
///
/// Safety: sp3 and config must point to live handles/structs,
/// correction_lookup must be NULL or a live handle, and out_solution must point
/// to storage for a SidereonPppFloatSolution*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_ppp_float_v3(
    sp3: *const SidereonSp3,
    config: *const SidereonPppFloatConfigV2,
    correction_lookup: *const SidereonPppCorrectionLookup,
    out_solution: *mut *mut SidereonPppFloatSolution,
) -> SidereonStatus {
    const FN: &str = "sidereon_solve_ppp_float_v3";
    solve_ppp_float_impl(
        FN,
        None,
        SourceArg::Sp3(sp3),
        config,
        correction_lookup,
        out_solution,
    )
}

pub(crate) unsafe fn solve_ppp_float_impl(
    fn_name: &str,
    strategy: Option<StrategyId>,
    source: SourceArg,
    config: *const SidereonPppFloatConfigV2,
    correction_lookup: *const SidereonPppCorrectionLookup,
    out_solution: *mut *mut SidereonPppFloatSolution,
) -> SidereonStatus {
    engine_error_operation_boundary(fn_name, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_solution, fn_name, "out_solution"));
        *out = ptr::null_mut();
        c_try!(source.reject_output(fn_name, out, "out_solution"));
        let source = c_try!(source.open(fn_name));
        let config = c_try!(require_ref(config, fn_name, "config"));
        let epochs = c_try!(ppp_epochs_from_c(
            fn_name,
            config.legacy.epochs,
            config.legacy.epoch_count
        ));
        let initial_state = c_try!(ppp_float_state_from_c(
            fn_name,
            &config.legacy.initial_state,
            epochs.len()
        ));
        let mut solve_config = c_try!(ppp_float_config_from_c(fn_name, &config.legacy));
        solve_config.estimate_residual_ionosphere = config.estimate_residual_ionosphere;
        solve_config.corrections.ppp = correction_tables(correction_lookup);
        let solved = c_try!(source.run(fn_name, |any| {
            let Some(strategy) = strategy else {
                return sidereon_core::precise_positioning::solve_float_epochs(
                    any.observable(),
                    &epochs,
                    initial_state,
                    solve_config,
                );
            };
            let input = EstimateInput::PppFloat {
                source: any.observable(),
                epochs: &epochs,
                initial_state,
                config: solve_config,
            };
            match estimate(input, EstimateOptions::new(strategy)) {
                Ok(EstimateOutput::PppFloat(solution)) => Ok(*solution),
                Err(EstimateError::PppFloat(error)) => Err(error),
                _ => unreachable!("the strategy was checked"),
            }
        }));
        let inner = match solved {
            Ok(inner) => inner,
            Err(error) => return map_ppp_float_core_error(fn_name, &error),
        };
        write_boxed_handle(out, SidereonPppFloatSolution { inner });
        SidereonStatus::Ok
    })
}

/// Solve exactly one float PPP epoch. `config.legacy.epoch_count` must be one;
/// unlike the multi-epoch route this delegates to the core single-epoch entry point.
/// A refused input is `SIDEREON_STATUS_INVALID_ARGUMENT`, and a solve that does not
/// succeed is `SIDEREON_STATUS_SOLVE`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_ppp_float_epoch(
    sp3: *const SidereonSp3,
    config: *const SidereonPppFloatConfigV2,
    out_solution: *mut *mut SidereonPppFloatSolution,
) -> SidereonStatus {
    solve_ppp_float_epoch_impl(
        "sidereon_solve_ppp_float_epoch",
        SourceArg::Sp3(sp3),
        config,
        ptr::null(),
        out_solution,
    )
}

/// `sidereon_solve_ppp_float_epoch` with precomputed correction tables (tides,
/// phase wind-up, satellite antenna, code bias). correction_lookup is NULL for none;
/// the rows of epoch 0 apply.
/// A refused input is `SIDEREON_STATUS_INVALID_ARGUMENT`, and a solve that does not
/// succeed is `SIDEREON_STATUS_SOLVE`.
///
/// Safety: as `sidereon_solve_ppp_float_epoch`; correction_lookup must be NULL or a
/// live handle.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_ppp_float_epoch_v2(
    sp3: *const SidereonSp3,
    config: *const SidereonPppFloatConfigV2,
    correction_lookup: *const SidereonPppCorrectionLookup,
    out_solution: *mut *mut SidereonPppFloatSolution,
) -> SidereonStatus {
    solve_ppp_float_epoch_impl(
        "sidereon_solve_ppp_float_epoch_v2",
        SourceArg::Sp3(sp3),
        config,
        correction_lookup,
        out_solution,
    )
}

pub(crate) unsafe fn solve_ppp_float_epoch_impl(
    fn_name: &str,
    source: SourceArg,
    config: *const SidereonPppFloatConfigV2,
    correction_lookup: *const SidereonPppCorrectionLookup,
    out_solution: *mut *mut SidereonPppFloatSolution,
) -> SidereonStatus {
    engine_error_operation_boundary(fn_name, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_solution, fn_name, "out_solution"));
        *out = ptr::null_mut();
        c_try!(source.reject_output(fn_name, out, "out_solution"));
        let source = c_try!(source.open(fn_name));
        let config = c_try!(require_ref(config, fn_name, "config"));
        if config.legacy.epoch_count != 1 {
            set_last_error(format!(
                "{fn_name}: config.legacy.epoch_count must be 1, got {}",
                config.legacy.epoch_count
            ));
            return SidereonStatus::InvalidArgument;
        }
        let mut epochs = c_try!(ppp_epochs_from_c(fn_name, config.legacy.epochs, 1));
        let initial_state = c_try!(ppp_float_state_from_c(
            fn_name,
            &config.legacy.initial_state,
            1
        ));
        let mut solve_config = c_try!(ppp_float_config_from_c(fn_name, &config.legacy));
        solve_config.estimate_residual_ionosphere = config.estimate_residual_ionosphere;
        solve_config.corrections.ppp = correction_tables(correction_lookup);
        let epoch = epochs.pop().expect("one validated PPP epoch");
        let solved = c_try!(source.run(fn_name, |any| {
            sidereon_core::precise_positioning::solve_float_epoch(
                any.observable(),
                epoch,
                initial_state,
                solve_config,
            )
        }));
        let inner = match solved {
            Ok(inner) => inner,
            Err(error) => return map_ppp_float_core_error(fn_name, &error),
        };
        write_boxed_handle(out, SidereonPppFloatSolution { inner });
        SidereonStatus::Ok
    })
}

/// Solve a static integer-fixed PPP arc from a PPP float solution. On success
/// writes a newly owned solution handle to *out_solution. Release it with
/// sidereon_ppp_fixed_solution_free.
/// A refused input, including no epochs and an ambiguity without a wavelength or an
/// offset, is `SIDEREON_STATUS_INVALID_ARGUMENT`, and a solve that does not succeed is
/// `SIDEREON_STATUS_SOLVE`.
///
/// Safety: sp3, float_solution, and config must point to live handles/structs,
/// and out_solution must point to storage for a SidereonPppFixedSolution*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_ppp_fixed(
    sp3: *const SidereonSp3,
    float_solution: *const SidereonPppFloatSolution,
    config: *const SidereonPppFixedConfig,
    out_solution: *mut *mut SidereonPppFixedSolution,
) -> SidereonStatus {
    let fn_name = "sidereon_solve_ppp_fixed";
    engine_error_operation_boundary(fn_name, SidereonStatus::Panic, || {
        let out_solution = c_try!(require_out(out_solution, fn_name, "out_solution"));
        c_try!(reject_output_overlaps_handle(
            fn_name,
            out_solution,
            "out_solution",
            sp3,
            "sp3"
        ));
        c_try!(reject_output_overlaps_handle(
            fn_name,
            out_solution,
            "out_solution",
            float_solution,
            "float_solution"
        ));
        let input_result = (|| {
            let sp3 = require_ref(sp3, fn_name, "sp3")?;
            let float_solution = require_ref(float_solution, fn_name, "float_solution")?;
            let config = require_ref(config, fn_name, "config")?;
            let epochs = ppp_epochs_from_c(fn_name, config.epochs, config.epoch_count)?;
            let solve_config = ppp_fixed_config_from_c(fn_name, config)?;
            Ok((sp3, float_solution.inner.clone(), epochs, solve_config))
        })();
        *out_solution = ptr::null_mut();
        let (sp3, float_solution, epochs, solve_config) = c_try!(input_result);
        // The engine checks the float solution against these epochs: one
        // clock per solved epoch, and solved epochs that are ascending indices
        // of the epochs given. A float solve can leave an epoch unsolved, so
        // the epoch count need not equal the clock count.
        let inner =
            match sidereon::solve_ppp_fixed(&sp3.inner, &epochs, float_solution, solve_config) {
                Ok(inner) => inner,
                Err(error) => {
                    let message = format!("{fn_name}: {error}");
                    return map_ppp_facade_error(fn_name, &error, message);
                }
            };
        write_boxed_handle(out_solution, SidereonPppFixedSolution { inner });
        SidereonStatus::Ok
    })
}

/// Solve a fixed PPP arc with the additive residual-ionosphere configuration.
/// A refused input, including no epochs and an ambiguity without a wavelength or an
/// offset, is `SIDEREON_STATUS_INVALID_ARGUMENT`, and a solve that does not succeed is
/// `SIDEREON_STATUS_SOLVE`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_ppp_fixed_v2(
    sp3: *const SidereonSp3,
    float_solution: *const SidereonPppFloatSolution,
    config: *const SidereonPppFixedConfigV2,
    out_solution: *mut *mut SidereonPppFixedSolution,
) -> SidereonStatus {
    const FN: &str = "sidereon_solve_ppp_fixed_v2";
    solve_ppp_fixed_impl(
        FN,
        None,
        SourceArg::Sp3(sp3),
        float_solution,
        config,
        ptr::null(),
        out_solution,
    )
}

/// `sidereon_solve_ppp_fixed_v2` with precomputed correction tables (tides, phase
/// wind-up, satellite antenna, code bias), indexed like the epochs of config.
/// correction_lookup is NULL for none.
/// A refused input, including no epochs and an ambiguity without a wavelength or an
/// offset, is `SIDEREON_STATUS_INVALID_ARGUMENT`, and a solve that does not succeed is
/// `SIDEREON_STATUS_SOLVE`.
///
/// Safety: sp3, float_solution, and config must point to live handles/structs,
/// correction_lookup must be NULL or a live handle, and out_solution must point
/// to storage for a SidereonPppFixedSolution*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_ppp_fixed_v3(
    sp3: *const SidereonSp3,
    float_solution: *const SidereonPppFloatSolution,
    config: *const SidereonPppFixedConfigV2,
    correction_lookup: *const SidereonPppCorrectionLookup,
    out_solution: *mut *mut SidereonPppFixedSolution,
) -> SidereonStatus {
    const FN: &str = "sidereon_solve_ppp_fixed_v3";
    solve_ppp_fixed_impl(
        FN,
        None,
        SourceArg::Sp3(sp3),
        float_solution,
        config,
        correction_lookup,
        out_solution,
    )
}

pub(crate) unsafe fn solve_ppp_fixed_impl(
    fn_name: &str,
    strategy: Option<StrategyId>,
    source: SourceArg,
    float_solution: *const SidereonPppFloatSolution,
    config: *const SidereonPppFixedConfigV2,
    correction_lookup: *const SidereonPppCorrectionLookup,
    out_solution: *mut *mut SidereonPppFixedSolution,
) -> SidereonStatus {
    engine_error_operation_boundary(fn_name, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_solution, fn_name, "out_solution"));
        *out = ptr::null_mut();
        c_try!(source.reject_output(fn_name, out, "out_solution"));
        c_try!(reject_output_overlaps_handle(
            fn_name,
            out,
            "out_solution",
            float_solution,
            "float_solution"
        ));
        let source = c_try!(source.open(fn_name));
        let float_solution = c_try!(require_ref(float_solution, fn_name, "float_solution"));
        let config = c_try!(require_ref(config, fn_name, "config"));
        let epochs = c_try!(ppp_epochs_from_c(
            fn_name,
            config.legacy.epochs,
            config.legacy.epoch_count
        ));
        let mut solve_config = c_try!(ppp_fixed_config_from_c(fn_name, &config.legacy));
        solve_config.estimate_residual_ionosphere = config.estimate_residual_ionosphere;
        solve_config.corrections.ppp = correction_tables(correction_lookup);
        let solved = c_try!(source.run(fn_name, |any| {
            let Some(strategy) = strategy else {
                return sidereon_core::precise_positioning::solve_fixed_from_float(
                    any.observable(),
                    &epochs,
                    float_solution.inner.clone(),
                    solve_config,
                );
            };
            let input = EstimateInput::PppFixed {
                source: any.observable(),
                epochs: &epochs,
                float_solution: float_solution.inner.clone(),
                config: solve_config,
            };
            match estimate(input, EstimateOptions::new(strategy)) {
                Ok(EstimateOutput::PppFixed(solution)) => Ok(*solution),
                Err(EstimateError::PppFixed(error)) => Err(error),
                _ => unreachable!("the strategy was checked"),
            }
        }));
        let inner = match solved {
            Ok(inner) => inner,
            Err(error) => return map_ppp_fixed_core_error(fn_name, &error),
        };
        write_boxed_handle(out, SidereonPppFixedSolution { inner });
        SidereonStatus::Ok
    })
}

/// Run single-point positioning. On success writes a newly owned solution handle
/// to *out_solution. Release it with sidereon_spp_solution_free.
///
/// Safety: sp3 must be a live handle; inputs must point to a valid
/// SidereonSppInputs whose observations field points to observation_count valid
/// entries with null-terminated sat_id values whose terminator appears within
/// 16 bytes; out_solution must point to storage for a SidereonSppSolution*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_spp(
    sp3: *const SidereonSp3,
    inputs: *const SidereonSppInputs,
    out_solution: *mut *mut SidereonSppSolution,
) -> SidereonStatus {
    let fn_name = "sidereon_solve_spp";
    engine_error_operation_boundary(fn_name, SidereonStatus::Panic, || {
        let out_solution = c_try!(require_out(out_solution, fn_name, "out_solution"));
        c_try!(reject_output_overlaps_handle(
            fn_name,
            out_solution,
            "out_solution",
            sp3,
            "sp3"
        ));
        let input_result = (|| {
            let sp3 = require_ref(sp3, fn_name, "sp3")?;
            let inputs = require_ref(inputs, fn_name, "inputs")?;
            let solve_inputs =
                build_spp_solve_inputs(fn_name, inputs, None, None, BTreeMap::new())?;
            Ok((sp3, solve_inputs, inputs.with_geodetic))
        })();
        *out_solution = ptr::null_mut();
        let (sp3, solve_inputs, with_geodetic) = c_try!(input_result);
        // The legacy entry point exposes no GLONASS channel array, so it solves
        // with an empty channel map: GPS/Galileo/BeiDou stay bit-identical and a
        // GLONASS observation with the ionosphere correction is rejected by the
        // engine. Use sidereon_solve_spp_v2 to supply channels.
        let inner = c_try!(guard(fn_name, SidereonStatus::Solve, || {
            sidereon::solve_spp(
                &sp3.inner,
                &solve_inputs,
                with_geodetic,
                SolvePolicy::default(),
            )
        }));
        write_boxed_handle(out_solution, SidereonSppSolution { inner });
        SidereonStatus::Ok
    })
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_spp_at_exact_epoch(
    sp3: *const SidereonSp3,
    inputs: *const SidereonSppInputs,
    receive_epoch: *const SidereonExactEpoch,
    out_solution: *mut *mut SidereonSppSolution,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_solve_spp_at_exact_epoch";
    engine_error_operation_boundary(FN_NAME, SidereonStatus::Panic, || {
        let out_solution = c_try!(require_out(out_solution, FN_NAME, "out_solution"));
        c_try!(reject_output_overlaps_handle(
            FN_NAME,
            out_solution,
            "out_solution",
            sp3,
            "sp3"
        ));
        let input_result = (|| {
            let sp3 = require_ref(sp3, FN_NAME, "sp3")?;
            let inputs = require_ref(inputs, FN_NAME, "inputs")?;
            let receive_epoch = require_ref(receive_epoch, FN_NAME, "receive_epoch")?;
            let solve_inputs =
                build_spp_solve_inputs(FN_NAME, inputs, None, None, BTreeMap::new())?;
            Ok((sp3, solve_inputs, receive_epoch.inner, inputs.with_geodetic))
        })();
        *out_solution = ptr::null_mut();
        let (sp3, solve_inputs, receive_epoch_inner, with_geodetic) = c_try!(input_result);
        let exact_inputs = sidereon_core::positioning::ExactSolveInputs {
            inputs: solve_inputs,
            receive_epoch: receive_epoch_inner,
        };
        let solution = c_try!(guard_result(FN_NAME, SidereonStatus::Solve, || {
            sidereon_core::positioning::solve_with_exact_epoch(
                &sp3.inner,
                &exact_inputs,
                with_geodetic,
            )
        }));
        write_boxed_handle(out_solution, SidereonSppSolution { inner: solution });
        SidereonStatus::Ok
    })
}

/// Run single-point positioning with extended V2 controls. On success writes a
/// newly owned solution handle to *out_solution. Release it with
/// sidereon_spp_solution_free.
///
/// Safety: sp3 must be a live handle; inputs must point to a valid
/// SidereonSppInputsV2 whose base observations field points to
/// observation_count valid entries with null-terminated sat_id values whose
/// terminator appears within 16 bytes; out_solution must point to storage for a
/// SidereonSppSolution*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_spp_v2(
    sp3: *const SidereonSp3,
    inputs: *const SidereonSppInputsV2,
    out_solution: *mut *mut SidereonSppSolution,
) -> SidereonStatus {
    let fn_name = "sidereon_solve_spp_v2";
    engine_error_operation_boundary(fn_name, SidereonStatus::Panic, || {
        let out_solution = c_try!(require_out(out_solution, fn_name, "out_solution"));
        c_try!(reject_output_overlaps_handle(
            fn_name,
            out_solution,
            "out_solution",
            sp3,
            "sp3"
        ));
        let input_result = (|| {
            let sp3 = require_ref(sp3, fn_name, "sp3")?;
            let inputs = require_ref(inputs, fn_name, "inputs")?;
            let glonass_channels = glonass_channels_from_c(fn_name, inputs)?;
            let solve_inputs = build_spp_solve_inputs(
                fn_name,
                &inputs.base,
                beidou_klobuchar_from_c(inputs),
                robust_config_from_c(inputs),
                glonass_channels,
            )?;
            let policy = solve_policy_from_c(fn_name, &inputs.policy)?;
            Ok((sp3, solve_inputs, policy, inputs.base.with_geodetic))
        })();
        *out_solution = ptr::null_mut();
        let (sp3, solve_inputs, policy, with_geodetic) = c_try!(input_result);

        let inner = c_try!(guard(fn_name, SidereonStatus::Solve, || {
            sidereon::solve_spp(&sp3.inner, &solve_inputs, with_geodetic, policy)
        }));
        write_boxed_handle(out_solution, SidereonSppSolution { inner });
        SidereonStatus::Ok
    })
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_spp_v2_at_exact_epoch(
    sp3: *const SidereonSp3,
    inputs: *const SidereonSppInputsV2,
    receive_epoch: *const SidereonExactEpoch,
    out_solution: *mut *mut SidereonSppSolution,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_solve_spp_v2_at_exact_epoch";
    engine_error_operation_boundary(FN_NAME, SidereonStatus::Panic, || {
        let out_solution = c_try!(require_out(out_solution, FN_NAME, "out_solution"));
        c_try!(reject_output_overlaps_handle(
            FN_NAME,
            out_solution,
            "out_solution",
            sp3,
            "sp3"
        ));
        let input_result = (|| {
            let sp3 = require_ref(sp3, FN_NAME, "sp3")?;
            let inputs = require_ref(inputs, FN_NAME, "inputs")?;
            let receive_epoch = require_ref(receive_epoch, FN_NAME, "receive_epoch")?;
            let glonass_channels = glonass_channels_from_c(FN_NAME, inputs)?;
            let mut solve_inputs = build_spp_solve_inputs(
                FN_NAME,
                &inputs.base,
                beidou_klobuchar_from_c(inputs),
                robust_config_from_c(inputs),
                glonass_channels,
            )?;
            solve_inputs.t_rx_j2000_s = receive_epoch.inner.j2000_seconds();
            let policy = solve_policy_from_c(FN_NAME, &inputs.policy)?;
            Ok((
                sp3,
                solve_inputs,
                receive_epoch.inner,
                policy,
                inputs.base.with_geodetic,
            ))
        })();
        *out_solution = ptr::null_mut();
        let (sp3, solve_inputs, receive_epoch_inner, policy, with_geodetic) = c_try!(input_result);
        let exact_inputs = sidereon_core::positioning::ExactSolveInputs {
            inputs: solve_inputs,
            receive_epoch: receive_epoch_inner,
        };
        let solution = c_try!(guard_result(FN_NAME, SidereonStatus::Solve, || {
            sidereon_core::positioning::solve_with_exact_epoch_and_policy(
                &sp3.inner,
                &exact_inputs,
                with_geodetic,
                policy,
            )
        }));
        write_boxed_handle(out_solution, SidereonSppSolution { inner: solution });
        SidereonStatus::Ok
    })
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_spp_v2_with_models(
    sp3: *const SidereonSp3,
    inputs: *const SidereonSppInputsV2,
    models: *const SidereonSppModelOptions,
    out_solution: *mut *mut SidereonSppSolution,
) -> SidereonStatus {
    const FN: &str = "sidereon_solve_spp_v2_with_models";
    engine_error_operation_boundary(FN, SidereonStatus::Panic, || {
        let out_solution = c_try!(require_out(out_solution, FN, "out_solution"));
        c_try!(reject_output_overlaps_handle(
            FN,
            out_solution,
            "out_solution",
            sp3,
            "sp3"
        ));
        let input_result = (|| {
            let sp3 = require_ref(sp3, FN, "sp3")?;
            let inputs = require_ref(inputs, FN, "inputs")?;
            let solve_inputs = crate::spp::build_spp_solve_inputs_with_models(FN, inputs, models)?;
            let policy = solve_policy_from_c(FN, &inputs.policy)?;
            Ok((sp3, solve_inputs, policy, inputs.base.with_geodetic))
        })();
        *out_solution = ptr::null_mut();
        let (sp3, solve_inputs, policy, with_geodetic) = c_try!(input_result);
        let solution = c_try!(guard_result(FN, SidereonStatus::Solve, || {
            sidereon::solve_spp(&sp3.inner, &solve_inputs, with_geodetic, policy)
        }));
        write_boxed_handle(out_solution, SidereonSppSolution { inner: solution });
        SidereonStatus::Ok
    })
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_spp_v2_with_models_at_exact_epoch(
    sp3: *const SidereonSp3,
    inputs: *const SidereonSppInputsV2,
    models: *const SidereonSppModelOptions,
    receive_epoch: *const SidereonExactEpoch,
    out_solution: *mut *mut SidereonSppSolution,
) -> SidereonStatus {
    const FN: &str = "sidereon_solve_spp_v2_with_models_at_exact_epoch";
    engine_error_operation_boundary(FN, SidereonStatus::Panic, || {
        let out_solution = c_try!(require_out(out_solution, FN, "out_solution"));
        c_try!(reject_output_overlaps_handle(
            FN,
            out_solution,
            "out_solution",
            sp3,
            "sp3"
        ));
        let input_result = (|| {
            let sp3 = require_ref(sp3, FN, "sp3")?;
            let inputs = require_ref(inputs, FN, "inputs")?;
            let receive_epoch = require_ref(receive_epoch, FN, "receive_epoch")?;
            let mut solve_inputs =
                crate::spp::build_spp_solve_inputs_with_models(FN, inputs, models)?;
            solve_inputs.t_rx_j2000_s = receive_epoch.inner.j2000_seconds();
            let policy = solve_policy_from_c(FN, &inputs.policy)?;
            Ok((
                sp3,
                solve_inputs,
                receive_epoch.inner,
                policy,
                inputs.base.with_geodetic,
            ))
        })();
        *out_solution = ptr::null_mut();
        let (sp3, solve_inputs, receive_epoch_inner, policy, with_geodetic) = c_try!(input_result);
        let exact_inputs = sidereon_core::positioning::ExactSolveInputs {
            inputs: solve_inputs,
            receive_epoch: receive_epoch_inner,
        };
        let solution = c_try!(guard_result(FN, SidereonStatus::Solve, || {
            sidereon_core::positioning::solve_with_exact_epoch_and_policy(
                &sp3.inner,
                &exact_inputs,
                with_geodetic,
                policy,
            )
        }));
        write_boxed_handle(out_solution, SidereonSppSolution { inner: solution });
        SidereonStatus::Ok
    })
}

/// Run single-point positioning from broadcast ephemeris ALONE: the supported
/// real-time / offline mode. On success writes a newly owned solution handle to
/// *out_solution (a SidereonSppSolution usable with the spp solution accessors
/// and released with sidereon_spp_solution_free). The legacy SidereonSppInputs
/// ABI is used, so this path supplies no GLONASS channels or BeiDou Klobuchar
/// coefficients, matching sidereon_solve_spp. With the ionosphere on, BeiDou takes
/// the coefficients of the product valid at reception, or the GPS ones where the
/// product has none.
///
/// Safety: broadcast must be a live handle; inputs must point to a valid
/// SidereonSppInputs whose observations field points to observation_count valid
/// entries with bounded null-terminated sat_id values; out_solution must point to
/// storage for a SidereonSppSolution*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_broadcast(
    broadcast: *const SidereonBroadcastEphemeris,
    inputs: *const SidereonSppInputs,
    out_solution: *mut *mut SidereonSppSolution,
) -> SidereonStatus {
    engine_error_operation_boundary("sidereon_solve_broadcast", SidereonStatus::Panic, || {
        let out_solution = c_try!(require_out(
            out_solution,
            "sidereon_solve_broadcast",
            "out_solution"
        ));
        c_try!(reject_output_overlaps_handle(
            "sidereon_solve_broadcast",
            out_solution,
            "out_solution",
            broadcast,
            "broadcast"
        ));
        let input_result = (|| {
            let broadcast = require_ref(broadcast, "sidereon_solve_broadcast", "broadcast")?;
            let inputs = require_ref(inputs, "sidereon_solve_broadcast", "inputs")?;
            let solve_inputs = build_spp_solve_inputs(
                "sidereon_solve_broadcast",
                inputs,
                None,
                None,
                BTreeMap::new(),
            )?;
            Ok((broadcast, solve_inputs, inputs.with_geodetic))
        })();
        *out_solution = ptr::null_mut();
        let (broadcast, solve_inputs, with_geodetic) = c_try!(input_result);
        let inner = match solve_broadcast(broadcast.inner.as_ref(), &solve_inputs, with_geodetic) {
            Ok(solution) => solution,
            Err(err) => {
                set_last_error(format!("sidereon_solve_broadcast: {err}"));
                crate::engine_error::record_engine_error(
                    crate::engine_error::SidereonEngineErrorFamily::Spp,
                    "sidereon_solve_broadcast",
                    crate::engine_error::spp_error_value(&err),
                );
                return status_or_ut1(&err, SidereonStatus::Solve);
            }
        };
        write_boxed_handle(out_solution, SidereonSppSolution { inner });
        SidereonStatus::Ok
    })
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_broadcast_with_models(
    broadcast: *const SidereonBroadcastEphemeris,
    inputs: *const SidereonSppInputsV2,
    models: *const SidereonSppModelOptions,
    out_solution: *mut *mut SidereonSppSolution,
) -> SidereonStatus {
    const FN: &str = "sidereon_solve_broadcast_with_models";
    engine_error_operation_boundary(FN, SidereonStatus::Panic, || {
        let out_solution = c_try!(require_out(out_solution, FN, "out_solution"));
        c_try!(reject_output_overlaps_handle(
            FN,
            out_solution,
            "out_solution",
            broadcast,
            "broadcast"
        ));
        let input_result = (|| {
            let broadcast = require_ref(broadcast, FN, "broadcast")?;
            let inputs = require_ref(inputs, FN, "inputs")?;
            let solve_inputs = crate::spp::build_spp_solve_inputs_with_models(FN, inputs, models)?;
            let policy = solve_policy_from_c(FN, &inputs.policy)?;
            Ok((broadcast, solve_inputs, inputs.base.with_geodetic, policy))
        })();
        *out_solution = ptr::null_mut();
        let (broadcast, solve_inputs, with_geodetic, policy) = c_try!(input_result);
        let solution = match sidereon::solve_spp(
            broadcast.inner.as_ref(),
            &solve_inputs,
            with_geodetic,
            policy,
        ) {
            Ok(solution) => solution,
            Err(sidereon::Error::Spp(sidereon_core::positioning::SolvePolicyError::Solve(
                error,
            ))) => {
                set_last_error(format!("{FN}: {error}"));
                crate::engine_error::record_engine_error(
                    crate::engine_error::SidereonEngineErrorFamily::Spp,
                    FN,
                    crate::engine_error::spp_error_value(&error),
                );
                return status_or_ut1(&error, SidereonStatus::Solve);
            }
            Err(error) => {
                set_last_error(format!("{FN}: {error}"));
                crate::engine_error::RecordEngineError::record_engine_error(FN, &error);
                return status_or_ut1(&error, SidereonStatus::Solve);
            }
        };
        write_boxed_handle(out_solution, SidereonSppSolution { inner: solution });
        SidereonStatus::Ok
    })
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_broadcast_with_models_at_exact_epoch(
    broadcast: *const SidereonBroadcastEphemeris,
    inputs: *const SidereonSppInputsV2,
    models: *const SidereonSppModelOptions,
    receive_epoch: *const SidereonExactEpoch,
    out_solution: *mut *mut SidereonSppSolution,
) -> SidereonStatus {
    const FN: &str = "sidereon_solve_broadcast_with_models_at_exact_epoch";
    engine_error_operation_boundary(FN, SidereonStatus::Panic, || {
        let out_solution = c_try!(require_out(out_solution, FN, "out_solution"));
        c_try!(reject_output_overlaps_handle(
            FN,
            out_solution,
            "out_solution",
            broadcast,
            "broadcast"
        ));
        let input_result = (|| {
            let broadcast = require_ref(broadcast, FN, "broadcast")?;
            let inputs = require_ref(inputs, FN, "inputs")?;
            let receive_epoch = require_ref(receive_epoch, FN, "receive_epoch")?;
            let mut solve_inputs =
                crate::spp::build_spp_solve_inputs_with_models(FN, inputs, models)?;
            solve_inputs.t_rx_j2000_s = receive_epoch.inner.j2000_seconds();
            let policy = solve_policy_from_c(FN, &inputs.policy)?;
            Ok((
                broadcast,
                solve_inputs,
                receive_epoch.inner,
                policy,
                inputs.base.with_geodetic,
            ))
        })();
        *out_solution = ptr::null_mut();
        let (broadcast, solve_inputs, receive_epoch_inner, policy, with_geodetic) =
            c_try!(input_result);
        let exact_inputs = sidereon_core::positioning::ExactSolveInputs {
            inputs: solve_inputs,
            receive_epoch: receive_epoch_inner,
        };
        let solution = c_try!(guard_result(FN, SidereonStatus::Solve, || {
            sidereon_core::positioning::solve_with_exact_epoch_and_policy(
                broadcast.inner.as_ref(),
                &exact_inputs,
                with_geodetic,
                policy,
            )
        }));
        write_boxed_handle(out_solution, SidereonSppSolution { inner: solution });
        SidereonStatus::Ok
    })
}

/// Solve a receiver position, preferring precise SP3 products and falling back to
/// broadcast ephemeris, reporting which source was used and how stale it is. On
/// success writes a newly owned SidereonSourcedSolution to *out_solution (release
/// with sidereon_sourced_solution_free); query the provenance with the
/// sidereon_sourced_solution_* accessors and copy the receiver solution out with
/// sidereon_sourced_solution_solution.
///
/// Safety: precise must point to precise_count readable SidereonSp3 pointers (or
/// be NULL when precise_count is 0); broadcast and inputs must be live; out_solution
/// must point to storage for a SidereonSourcedSolution*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_with_fallback(
    precise: *const *const SidereonSp3,
    precise_count: usize,
    broadcast: *const SidereonBroadcastEphemeris,
    inputs: *const SidereonSppInputs,
    policy: SidereonStalenessPolicy,
    out_solution: *mut *mut SidereonSourcedSolution,
) -> SidereonFallbackStatus {
    engine_error_operation_boundary(
        "sidereon_solve_with_fallback",
        SidereonFallbackStatus::Panic,
        || {
            let out_solution = fb_try!(require_out(
                out_solution,
                "sidereon_solve_with_fallback",
                "out_solution"
            ));
            fb_try!(reject_output_overlaps_handle(
                "sidereon_solve_with_fallback",
                out_solution,
                "out_solution",
                broadcast,
                "broadcast"
            ));
            let product_handles_result = require_slice(
                precise,
                precise_count,
                "sidereon_solve_with_fallback",
                "products",
            );
            if let Ok(product_handles) = product_handles_result.as_ref() {
                for (index, &handle) in product_handles.iter().enumerate() {
                    fb_try!(reject_output_overlaps_handle(
                        "sidereon_solve_with_fallback",
                        out_solution,
                        "out_solution",
                        handle,
                        &format!("products[{index}]"),
                    ));
                }
            }
            let refs_result = (|| {
                let broadcast =
                    require_ref(broadcast, "sidereon_solve_with_fallback", "broadcast")?;
                let inputs = require_ref(inputs, "sidereon_solve_with_fallback", "inputs")?;
                Ok((broadcast, inputs))
            })();
            let input_result = refs_result.and_then(|(broadcast, inputs)| {
                let _product_handles = product_handles_result?;
                let set =
                    sp3_products_from_c("sidereon_solve_with_fallback", precise, precise_count)?;
                let solve_inputs = build_spp_solve_inputs(
                    "sidereon_solve_with_fallback",
                    inputs,
                    None,
                    None,
                    BTreeMap::new(),
                )?;
                Ok((broadcast, set, solve_inputs, inputs.with_geodetic))
            });
            *out_solution = ptr::null_mut();
            let (broadcast, set, solve_inputs, with_geodetic) = fb_try!(input_result);
            let policy = StalenessPolicy {
                max_staleness_s: policy.max_staleness_s,
            };
            match solve_with_fallback(
                &set,
                broadcast.inner.as_ref(),
                &solve_inputs,
                policy,
                with_geodetic,
            ) {
                Ok(sourced) => {
                    write_boxed_handle(
                        out_solution,
                        SidereonSourcedSolution {
                            solution: sourced.solution,
                            source: sourced.source,
                        },
                    );
                    SidereonFallbackStatus::Ok
                }
                Err(err) => {
                    set_last_error(format!("sidereon_solve_with_fallback: {err}"));
                    let (path, cause) = match &err {
                        FallbackError::Precise(cause) => ("precise", cause),
                        FallbackError::Broadcast(cause) => ("broadcast", cause),
                    };
                    crate::engine_error::record_engine_error(
                        crate::engine_error::SidereonEngineErrorFamily::Spp,
                        "sidereon_solve_with_fallback",
                        serde_json::json!({
                            "kind": format!("fallback_{path}"),
                            "fields": {
                                "message": err.to_string(),
                                "cause": crate::engine_error::spp_error_value(cause),
                            },
                        }),
                    );
                    if ut1_refusal(&err) {
                        return SidereonFallbackStatus::Ut1OutsideCoverage;
                    }
                    match &err {
                        FallbackError::Precise(_) => SidereonFallbackStatus::PreciseSolve,
                        FallbackError::Broadcast(_) => SidereonFallbackStatus::BroadcastSolve,
                    }
                }
            }
        },
    )
}

/// ABI version for SidereonFallbackOptions.
pub const SIDEREON_FALLBACK_OPTIONS_ABI_VERSION: u32 = 1;

/// Options of `sidereon_solve_with_fallback_v2`. Initialize with
/// `sidereon_fallback_options_init`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonFallbackOptions {
    /// Must remain the initialized `sizeof(SidereonFallbackOptions)`.
    pub struct_size: u32,
    /// Must remain SIDEREON_FALLBACK_OPTIONS_ABI_VERSION.
    pub abi_version: u32,
    /// How old a precise product may be before broadcast is used.
    pub staleness: SidereonStalenessPolicy,
    /// Arithmetic of NeQuick-G on both sources, a SidereonNequickGArithmetic
    /// code.
    pub nequick_g_arithmetic: u32,
    /// Limits and coarse search for the solve on either source. NULL is the
    /// engine's default limits and no coarse search.
    pub policy: *const SidereonSppSolvePolicy,
    /// Inputs of the solve on broadcast, or NULL for those of the precise
    /// solve. They are for models that depend on the source, such as ionosphere
    /// coefficients of the navigation product.
    pub broadcast_inputs: *const SidereonSppInputsV3,
}

/// Initialize fallback options with the engine's defaults: the default
/// staleness limit, exact NeQuick-G, no policy and no separate broadcast inputs.
///
/// Safety: `out_options` must point to writable storage for one
/// SidereonFallbackOptions.
#[no_mangle]
pub unsafe extern "C" fn sidereon_fallback_options_init(
    out_options: *mut SidereonFallbackOptions,
) -> SidereonStatus {
    const FN: &str = "sidereon_fallback_options_init";
    ffi_boundary(FN, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_options, FN, "out_options"));
        *out = default_fallback_options();
        SidereonStatus::Ok
    })
}

fn default_fallback_options() -> SidereonFallbackOptions {
    let defaults = FallbackOptions::default();
    SidereonFallbackOptions {
        struct_size: std::mem::size_of::<SidereonFallbackOptions>() as u32,
        abi_version: SIDEREON_FALLBACK_OPTIONS_ABI_VERSION,
        staleness: SidereonStalenessPolicy {
            max_staleness_s: defaults.staleness.max_staleness_s,
        },
        nequick_g_arithmetic: crate::ionex::default_nequick_g_arithmetic(),
        policy: ptr::null(),
        broadcast_inputs: ptr::null(),
    }
}

/// `sidereon_solve_with_fallback` with the complete SPP inputs and with
/// options: limits and a coarse search for the solve on either source, and
/// separate inputs for the solve on broadcast.
///
/// `options` may be NULL for the defaults. Without `options->policy` and
/// `options->broadcast_inputs` the solution, its source and the status are those
/// of `sidereon_solve_with_fallback` for the same inputs.
///
/// `options->policy` applies to the fix of either source. The source is chosen by
/// whether a product can give a fix, not by whether the policy accepts it: a fix
/// of the selected precise product that the policy refuses is
/// `SIDEREON_FALLBACK_STATUS_PRECISE_SOLVE`, also for a stale product, and
/// broadcast is not tried in its place. A refused broadcast fix is
/// `SIDEREON_FALLBACK_STATUS_BROADCAST_SOLVE`. With a coarse search the fix can
/// come from another start than the initial guess.
///
/// A stated `sbas_iono` corrects the solve on either source. A row that
/// `sidereon_rinex_spp_inputs_epoch_inputs_v3` gives for an epoch over an SBAS-corrected
/// source states the grid. To solve on precise products without it, give a copy of the row
/// with `sbas_iono` NULL as `inputs` and the row itself as `options->broadcast_inputs`.
///
/// `options->broadcast_inputs` must state the same measurement bit for bit:
/// observations and their order, pseudorange code, receive time, second of day
/// and day of year, and the same `with_geodetic`. Anything else is
/// `SIDEREON_FALLBACK_STATUS_INVALID_ARGUMENT` before any solve. The policy inside
/// either inputs struct is not used here; a value other than that of the init
/// function is refused with the same status.
///
/// The typed error is in `SIDEREON_ENGINE_ERROR_FAMILY_SPP` with the kind
/// `fallback_precise` or `fallback_broadcast` and the refused limit or solve error
/// as `cause`, or `fallback_broadcast_inputs` with the name of the field.
///
/// Safety: precise must point to precise_count readable SidereonSp3 pointers (or
/// be NULL when precise_count is 0); broadcast and inputs must be live; options and
/// the structs it points to must be readable; out_solution must point to storage
/// for a SidereonSourcedSolution*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_with_fallback_v2(
    precise: *const *const SidereonSp3,
    precise_count: usize,
    broadcast: *const SidereonBroadcastEphemeris,
    inputs: *const SidereonSppInputsV3,
    options: *const SidereonFallbackOptions,
    out_solution: *mut *mut SidereonSourcedSolution,
) -> SidereonFallbackStatus {
    solve_with_fallback_impl(
        "sidereon_solve_with_fallback_v2",
        precise,
        precise_count,
        SourceArg::Broadcast(broadcast),
        inputs,
        options,
        out_solution,
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) unsafe fn solve_with_fallback_impl(
    fn_name: &str,
    precise: *const *const SidereonSp3,
    precise_count: usize,
    source: SourceArg,
    inputs: *const SidereonSppInputsV3,
    options: *const SidereonFallbackOptions,
    out_solution: *mut *mut SidereonSourcedSolution,
) -> SidereonFallbackStatus {
    engine_error_operation_boundary(fn_name, SidereonFallbackStatus::Panic, || {
        let out_solution = fb_try!(require_out(out_solution, fn_name, "out_solution"));
        fb_try!(source.reject_output(fn_name, out_solution, "out_solution"));
        let handles = require_slice(precise, precise_count, fn_name, "products");
        for (index, &handle) in handles.iter().copied().flatten().enumerate() {
            fb_try!(reject_output_overlaps_handle(
                fn_name,
                out_solution,
                "out_solution",
                handle,
                &format!("products[{index}]"),
            ));
        }
        let read = (|| {
            handles?;
            let source = source.open(fn_name)?;
            let inputs = require_ref(inputs, fn_name, "inputs")?;
            let options = match options.as_ref() {
                Some(options) => *options,
                None => default_fallback_options(),
            };
            check_fallback_options(fn_name, &options)?;
            let arithmetic = nequick_g_arithmetic_from_c(fn_name, options.nequick_g_arithmetic)?;
            let policy = match options.policy.as_ref() {
                Some(policy) => Some(solve_policy_from_c(fn_name, policy)?),
                None => None,
            };
            let set = sp3_products_from_c(fn_name, precise, precise_count)?;
            let precise_inputs = fallback_inputs_from_c(fn_name, inputs)?;
            let broadcast_inputs = match options.broadcast_inputs.as_ref() {
                Some(other) => {
                    if other.base.base.with_geodetic != inputs.base.base.with_geodetic {
                        set_last_error(format!(
                            "{fn_name}: the broadcast inputs differ from the precise inputs in with_geodetic"
                        ));
                        return Err(SidereonStatus::InvalidArgument);
                    }
                    Some(fallback_inputs_from_c(
                        &format!("{fn_name} broadcast_inputs"),
                        other,
                    )?)
                }
                None => None,
            };
            // The solve on precise products takes the coefficients of the broadcast
            // product, not the SBAS grid of a corrected one.
            let precise_solve = (precise_count > 0).then_some((&precise_inputs, false));
            let broadcast_solve = (broadcast_inputs.as_ref().unwrap_or(&precise_inputs), true);
            crate::spp::reject_nequick_g_arithmetic_unless_read(
                fn_name,
                arithmetic,
                precise_solve
                    .into_iter()
                    .chain([broadcast_solve])
                    .map(|(inputs, source_grid)| {
                        (
                            inputs.corrections.ionosphere,
                            crate::spp::takes_nequick_g(
                                source.ephemeris(),
                                &inputs.into(),
                                source_grid,
                            ),
                        )
                    }),
            )?;
            let staleness = StalenessPolicy {
                max_staleness_s: options.staleness.max_staleness_s,
            };
            Ok((
                source,
                set,
                precise_inputs,
                broadcast_inputs,
                FallbackOptions::default()
                    .with_staleness(staleness)
                    .with_geodetic(inputs.base.base.with_geodetic)
                    .with_policy(policy),
                arithmetic,
            ))
        })();
        *out_solution = ptr::null_mut();
        let (source, set, precise_inputs, broadcast_inputs, core_options, arithmetic) =
            fb_try!(read);
        let solved = fb_try!(source.run(fn_name, |any| solve_with_fallback_with_options(
            &set,
            &NequickGArithmeticSource::new(any.ephemeris(), arithmetic),
            &precise_inputs,
            core_options.with_broadcast_inputs(broadcast_inputs.as_ref()),
        )));
        match solved {
            Ok(sourced) => {
                write_boxed_handle(
                    out_solution,
                    SidereonSourcedSolution {
                        solution: sourced.solution,
                        source: sourced.source,
                    },
                );
                SidereonFallbackStatus::Ok
            }
            Err(err) => map_fallback_policy_error(fn_name, &err),
        }
    })
}

fn check_fallback_options(
    fn_name: &str,
    options: &SidereonFallbackOptions,
) -> Result<(), SidereonStatus> {
    let expected_size = std::mem::size_of::<SidereonFallbackOptions>();
    if options.struct_size as usize != expected_size {
        set_last_error(format!(
            "{fn_name}: options struct_size must be {expected_size}"
        ));
        return Err(SidereonStatus::InvalidArgument);
    }
    if options.abi_version != SIDEREON_FALLBACK_OPTIONS_ABI_VERSION {
        set_last_error(format!(
            "{fn_name}: unsupported options abi_version {}",
            options.abi_version
        ));
        return Err(SidereonStatus::InvalidArgument);
    }
    Ok(())
}

unsafe fn fallback_inputs_from_c(
    fn_name: &str,
    inputs: &SidereonSppInputsV3,
) -> Result<SolveInputs, SidereonStatus> {
    crate::spp::reject_non_default_solve_policy(
        fn_name,
        &inputs.base.policy,
        "the inputs of the fallback solve, state it in options.policy",
    )?;
    crate::spp::build_spp_solve_inputs_v3(fn_name, inputs)
}

fn map_fallback_policy_error(fn_name: &str, err: &FallbackPolicyError) -> SidereonFallbackStatus {
    use crate::engine_error::solve_policy_error_value;
    set_last_error(format!("{fn_name}: {err}"));
    let message = err.to_string();
    let (status, error) = match err {
        FallbackPolicyError::Precise(cause) => (
            SidereonFallbackStatus::PreciseSolve,
            serde_json::json!({
                "kind": "fallback_precise",
                "fields": {"message": message, "cause": solve_policy_error_value(cause)},
            }),
        ),
        FallbackPolicyError::Broadcast(cause) => (
            SidereonFallbackStatus::BroadcastSolve,
            serde_json::json!({
                "kind": "fallback_broadcast",
                "fields": {"message": message, "cause": solve_policy_error_value(cause)},
            }),
        ),
        FallbackPolicyError::BroadcastInputs { field } => (
            SidereonFallbackStatus::InvalidArgument,
            serde_json::json!({
                "kind": "fallback_broadcast_inputs",
                "fields": {"message": message, "field": field},
            }),
        ),
        _ => (
            SidereonFallbackStatus::InvalidArgument,
            serde_json::json!({"kind": "unknown", "fields": {"message": message}}),
        ),
    };
    crate::engine_error::record_engine_error(
        crate::engine_error::SidereonEngineErrorFamily::Spp,
        fn_name,
        error,
    );
    if ut1_refusal(err) {
        return SidereonFallbackStatus::Ut1OutsideCoverage;
    }
    status
}

/// Solve a moving-baseline RTK arc: each epoch carries its own base ECEF
/// position. On success writes a newly owned solution handle to *out_solution.
/// Release it with sidereon_moving_baseline_solution_free. Delegates to
/// sidereon_core::rtk_filter::moving_baseline::solve_moving_baseline (the
/// single-epoch solver is reachable with epoch_count = 1).
///
/// Safety: config points to a valid SidereonMovingBaselineConfig and
/// out_solution points to a SidereonMovingBaselineSolution*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_moving_baseline(
    config: *const SidereonMovingBaselineConfig,
    out_solution: *mut *mut SidereonMovingBaselineSolution,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_solve_moving_baseline",
        SidereonStatus::Panic,
        || {
            let out_solution = c_try!(require_out(
                out_solution,
                "sidereon_solve_moving_baseline",
                "out_solution"
            ));
            let epochs_result = (|| {
                let config = require_ref(config, "sidereon_solve_moving_baseline", "config")?;
                run_moving_baseline(config)
            })();
            *out_solution = ptr::null_mut();
            let epochs = c_try!(epochs_result);
            write_boxed_handle(out_solution, SidereonMovingBaselineSolution { epochs });
            SidereonStatus::Ok
        },
    )
}

/// Solve a static multi-epoch float PPP arc from raw epochs, auto-initializing
/// the float state from the SPP seed (no caller initial FloatState needed). The
/// epochs and float settings come from `float_config` (its `initial_state` is
/// ignored). On success writes a newly owned solution handle to *out_solution;
/// release it with sidereon_ppp_float_solution_free. Delegates to
/// sidereon_core::precise_positioning::solve_ppp_auto_init_float.
/// A refused input, including no epochs, is `SIDEREON_STATUS_INVALID_ARGUMENT`, and a
/// solve that does not succeed is `SIDEREON_STATUS_SOLVE`. The point solves of
/// the start, which run without an initial guess, give the same statuses.
///
/// Safety: sp3, float_config, and options must point to live handles/structs;
/// out_solution must point to storage for a SidereonPppFloatSolution*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_ppp_auto_init_float(
    sp3: *const SidereonSp3,
    float_config: *const SidereonPppFloatConfig,
    options: *const SidereonPppAutoInitOptions,
    out_solution: *mut *mut SidereonPppFloatSolution,
) -> SidereonStatus {
    engine_error_operation_boundary(
        "sidereon_solve_ppp_auto_init_float",
        SidereonStatus::Panic,
        || {
            let out_solution = c_try!(require_out(
                out_solution,
                "sidereon_solve_ppp_auto_init_float",
                "out_solution"
            ));
            c_try!(reject_output_overlaps_handle(
                "sidereon_solve_ppp_auto_init_float",
                out_solution,
                "out_solution",
                sp3,
                "sp3",
            ));
            let input_result = (|| {
                let sp3 = require_ref(sp3, "sidereon_solve_ppp_auto_init_float", "sp3")?;
                let float_config = require_ref(
                    float_config,
                    "sidereon_solve_ppp_auto_init_float",
                    "float_config",
                )?;
                let options =
                    require_ref(options, "sidereon_solve_ppp_auto_init_float", "options")?;
                let epochs = ppp_epochs_from_c(
                    "sidereon_solve_ppp_auto_init_float",
                    float_config.epochs,
                    float_config.epoch_count,
                )?;
                let solve_config =
                    ppp_float_config_from_c("sidereon_solve_ppp_auto_init_float", float_config)?;
                let auto_options = checked_ppp_auto_init_options_from_c(
                    "sidereon_solve_ppp_auto_init_float",
                    options,
                )?;
                Ok((sp3, epochs, solve_config, auto_options))
            })();
            *out_solution = ptr::null_mut();
            let (sp3, epochs, solve_config, auto_options) = c_try!(input_result);
            let inner =
                match solve_ppp_auto_init_float(&sp3.inner, &epochs, auto_options, solve_config) {
                    Ok(inner) => inner,
                    Err(err) => {
                        set_last_error(format!("sidereon_solve_ppp_auto_init_float: {err}"));
                        crate::engine_error::record_engine_error(
                            crate::engine_error::SidereonEngineErrorFamily::PppAutoInit,
                            "sidereon_solve_ppp_auto_init_float",
                            ppp_auto_init_error_value(&err),
                        );
                        return ppp_auto_init_status(&err);
                    }
                };
            write_boxed_handle(out_solution, SidereonPppFloatSolution { inner });
            SidereonStatus::Ok
        },
    )
}

/// Solve a float PPP arc with the selected auto-init strategy. The strategy is
/// validated as a SidereonPppAutoInitStrategy value before delegation.
/// A refused input, including no epochs, is `SIDEREON_STATUS_INVALID_ARGUMENT`, and a
/// solve that does not succeed is `SIDEREON_STATUS_SOLVE`. The point solves of
/// the start, which run without an initial guess, give the same statuses.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_ppp_auto_init_float_with_strategy(
    sp3: *const SidereonSp3,
    float_config: *const SidereonPppFloatConfig,
    options: *const SidereonPppAutoInitOptions,
    strategy: u32,
    out_solution: *mut *mut SidereonPppFloatSolution,
) -> SidereonStatus {
    const FN: &str = "sidereon_solve_ppp_auto_init_float_with_strategy";
    engine_error_operation_boundary(FN, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_solution, FN, "out_solution"));
        *out = ptr::null_mut();
        c_try!(reject_output_overlaps_handle(
            FN,
            out,
            "out_solution",
            sp3,
            "sp3"
        ));
        let sp3 = c_try!(require_ref(sp3, FN, "sp3"));
        let config = c_try!(require_ref(float_config, FN, "float_config"));
        let options = c_try!(require_ref(options, FN, "options"));
        let epochs = c_try!(ppp_epochs_from_c(FN, config.epochs, config.epoch_count));
        let solve_config = c_try!(ppp_float_config_from_c(FN, config));
        let strategy = c_try!(ppp_auto_init_strategy_from_c(FN, strategy));
        match solve_ppp_auto_init_float_with_strategy(
            &sp3.inner,
            &epochs,
            c_try!(checked_ppp_auto_init_options_from_c(
                "sidereon_solve_ppp_auto_init_float_with_strategy",
                options
            )),
            solve_config,
            strategy,
        ) {
            Ok(inner) => write_boxed_handle(out, SidereonPppFloatSolution { inner }),
            Err(error) => {
                set_last_error(format!("{FN}: {error}"));
                crate::engine_error::record_engine_error(
                    crate::engine_error::SidereonEngineErrorFamily::PppAutoInit,
                    FN,
                    ppp_auto_init_error_value(&error),
                );
                return ppp_auto_init_status(&error);
            }
        }
        SidereonStatus::Ok
    })
}

/// Solve a static integer-fixed PPP arc from raw epochs: the SPP auto-init seed,
/// the float solve, then the LAMBDA integer fix and ambiguity-conditioned
/// re-solve. The epochs and float settings come from `float_config`; the
/// ambiguity and fixed settings from `fixed_config` (both configs' epoch lists
/// must describe the same arc, and the auto-init reads `float_config`). On
/// success writes a newly owned solution handle to *out_solution; release it with
/// sidereon_ppp_fixed_solution_free. Delegates to
/// sidereon_core::precise_positioning::solve_ppp_auto_init_fixed.
/// A refused input, including no epochs and an ambiguity without a wavelength or an
/// offset, is `SIDEREON_STATUS_INVALID_ARGUMENT`, and a solve that does not succeed is
/// `SIDEREON_STATUS_SOLVE`. The point solves of the start, which run without an initial
/// guess, give the same statuses.
///
/// Safety: sp3, float_config, fixed_config, and options must point to live
/// handles/structs; out_solution must point to storage for a
/// SidereonPppFixedSolution*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_ppp_auto_init_fixed(
    sp3: *const SidereonSp3,
    float_config: *const SidereonPppFloatConfig,
    fixed_config: *const SidereonPppFixedConfig,
    options: *const SidereonPppAutoInitOptions,
    out_solution: *mut *mut SidereonPppFixedSolution,
) -> SidereonStatus {
    engine_error_operation_boundary(
        "sidereon_solve_ppp_auto_init_fixed",
        SidereonStatus::Panic,
        || {
            let out_solution = c_try!(require_out(
                out_solution,
                "sidereon_solve_ppp_auto_init_fixed",
                "out_solution"
            ));
            c_try!(reject_output_overlaps_handle(
                "sidereon_solve_ppp_auto_init_fixed",
                out_solution,
                "out_solution",
                sp3,
                "sp3",
            ));
            let input_result = (|| {
                let sp3 = require_ref(sp3, "sidereon_solve_ppp_auto_init_fixed", "sp3")?;
                let float_config = require_ref(
                    float_config,
                    "sidereon_solve_ppp_auto_init_fixed",
                    "float_config",
                )?;
                let fixed_config = require_ref(
                    fixed_config,
                    "sidereon_solve_ppp_auto_init_fixed",
                    "fixed_config",
                )?;
                let options =
                    require_ref(options, "sidereon_solve_ppp_auto_init_fixed", "options")?;
                let epochs = ppp_epochs_from_c(
                    "sidereon_solve_ppp_auto_init_fixed",
                    float_config.epochs,
                    float_config.epoch_count,
                )?;
                let float_solve_config =
                    ppp_float_config_from_c("sidereon_solve_ppp_auto_init_fixed", float_config)?;
                let fixed_solve_config =
                    ppp_fixed_config_from_c("sidereon_solve_ppp_auto_init_fixed", fixed_config)?;
                let auto_options = checked_ppp_auto_init_options_from_c(
                    "sidereon_solve_ppp_auto_init_fixed",
                    options,
                )?;
                Ok((
                    sp3,
                    epochs,
                    float_solve_config,
                    fixed_solve_config,
                    auto_options,
                ))
            })();
            *out_solution = ptr::null_mut();
            let (sp3, epochs, float_solve_config, fixed_solve_config, auto_options) =
                c_try!(input_result);
            let inner = match solve_ppp_auto_init_fixed(
                &sp3.inner,
                &epochs,
                auto_options,
                float_solve_config,
                fixed_solve_config,
            ) {
                Ok(inner) => inner,
                Err(err) => {
                    set_last_error(format!("sidereon_solve_ppp_auto_init_fixed: {err}"));
                    crate::engine_error::record_engine_error(
                        crate::engine_error::SidereonEngineErrorFamily::PppAutoInit,
                        "sidereon_solve_ppp_auto_init_fixed",
                        ppp_auto_init_error_value(&err),
                    );
                    return ppp_auto_init_status(&err);
                }
            };
            write_boxed_handle(out_solution, SidereonPppFixedSolution { inner });
            SidereonStatus::Ok
        },
    )
}

/// Solve an integer-fixed PPP arc with the selected auto-init strategy. The
/// strategy is validated before the engine performs either solve.
/// A refused input, including no epochs and an ambiguity without a wavelength or an
/// offset, is `SIDEREON_STATUS_INVALID_ARGUMENT`, and a solve that does not succeed is
/// `SIDEREON_STATUS_SOLVE`. The point solves of the start, which run without an initial
/// guess, give the same statuses.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_ppp_auto_init_fixed_with_strategy(
    sp3: *const SidereonSp3,
    float_config: *const SidereonPppFloatConfig,
    fixed_config: *const SidereonPppFixedConfig,
    options: *const SidereonPppAutoInitOptions,
    strategy: u32,
    out_solution: *mut *mut SidereonPppFixedSolution,
) -> SidereonStatus {
    const FN: &str = "sidereon_solve_ppp_auto_init_fixed_with_strategy";
    engine_error_operation_boundary(FN, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_solution, FN, "out_solution"));
        *out = ptr::null_mut();
        c_try!(reject_output_overlaps_handle(
            FN,
            out,
            "out_solution",
            sp3,
            "sp3"
        ));
        let sp3 = c_try!(require_ref(sp3, FN, "sp3"));
        let float_config = c_try!(require_ref(float_config, FN, "float_config"));
        let fixed_config = c_try!(require_ref(fixed_config, FN, "fixed_config"));
        let options = c_try!(require_ref(options, FN, "options"));
        let epochs = c_try!(ppp_epochs_from_c(
            FN,
            float_config.epochs,
            float_config.epoch_count
        ));
        let float_solve_config = c_try!(ppp_float_config_from_c(FN, float_config));
        let fixed_solve_config = c_try!(ppp_fixed_config_from_c(FN, fixed_config));
        let strategy = c_try!(ppp_auto_init_strategy_from_c(FN, strategy));
        match solve_ppp_auto_init_fixed_with_strategy(
            &sp3.inner,
            &epochs,
            c_try!(checked_ppp_auto_init_options_from_c(
                "sidereon_solve_ppp_auto_init_fixed_with_strategy",
                options
            )),
            float_solve_config,
            fixed_solve_config,
            strategy,
        ) {
            Ok(inner) => write_boxed_handle(out, SidereonPppFixedSolution { inner }),
            Err(error) => {
                set_last_error(format!("{FN}: {error}"));
                crate::engine_error::record_engine_error(
                    crate::engine_error::SidereonEngineErrorFamily::PppAutoInit,
                    FN,
                    ppp_auto_init_error_value(&error),
                );
                return ppp_auto_init_status(&error);
            }
        }
        SidereonStatus::Ok
    })
}

/// Solve a float PPP arc from raw epochs using SPP auto-initialization against
/// any `EphemerisSource + ObservableEphemerisSource` described by
/// `SidereonEphemerisSourceRef`. Delegates to
/// `sidereon_core::precise_positioning::solve_ppp_auto_init_float`.
/// A refused input, including no epochs, is `SIDEREON_STATUS_INVALID_ARGUMENT`, and a
/// solve that does not succeed is `SIDEREON_STATUS_SOLVE`. The point solves of
/// the start, which run without an initial guess, give the same statuses.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_ppp_auto_init_float_with_source(
    source: *const crate::ephemeris_source::SidereonEphemerisSourceRef,
    float_config: *const SidereonPppFloatConfig,
    options: *const SidereonPppAutoInitOptions,
    out_solution: *mut *mut SidereonPppFloatSolution,
) -> SidereonStatus {
    const FN: &str = "sidereon_solve_ppp_auto_init_float_with_source";
    struct Visitor<'a> {
        epochs: &'a [PppFloatEpoch],
        auto_options: PppAutoInitOptions,
        solve_config: PppFloatSolveConfigInner,
    }
    impl
        crate::ephemeris_source::ObservableSourceVisitor<
            Result<PppFloatSolutionInner, sidereon_core::precise_positioning::PppAutoInitError>,
        > for Visitor<'_>
    {
        fn visit<S>(
            self,
            source: &S,
        ) -> Result<PppFloatSolutionInner, sidereon_core::precise_positioning::PppAutoInitError>
        where
            S: EphemerisSource + ObservableEphemerisSource,
        {
            solve_ppp_auto_init_float(source, self.epochs, self.auto_options, self.solve_config)
        }
    }
    engine_error_operation_boundary(FN, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_solution, FN, "out_solution"));
        *out = ptr::null_mut();
        let config = c_try!(require_ref(float_config, FN, "float_config"));
        let options = c_try!(require_ref(options, FN, "options"));
        let epochs = c_try!(ppp_epochs_from_c(FN, config.epochs, config.epoch_count));
        let solve_config = c_try!(ppp_float_config_from_c(FN, config));
        let auto_options = c_try!(checked_ppp_auto_init_options_from_c(
            "sidereon_solve_ppp_auto_init_float_with_source",
            options
        ));
        let outcome = c_try!(crate::ephemeris_source::with_observable_ephemeris_source(
            FN,
            source,
            Visitor {
                epochs: &epochs,
                auto_options,
                solve_config,
            },
        ));
        match outcome {
            Ok(inner) => {
                write_boxed_handle(out, SidereonPppFloatSolution { inner });
                SidereonStatus::Ok
            }
            Err(error) => {
                set_last_error(format!("{FN}: {error}"));
                crate::engine_error::record_engine_error(
                    crate::engine_error::SidereonEngineErrorFamily::PppAutoInit,
                    FN,
                    ppp_auto_init_error_value(&error),
                );
                ppp_auto_init_status(&error)
            }
        }
    })
}

/// Solve a float PPP arc with the selected auto-init strategy against any
/// `EphemerisSource + ObservableEphemerisSource` described by
/// `SidereonEphemerisSourceRef`. Delegates to
/// `sidereon_core::precise_positioning::solve_ppp_auto_init_float_with_strategy`.
/// A refused input, including no epochs, is `SIDEREON_STATUS_INVALID_ARGUMENT`, and a
/// solve that does not succeed is `SIDEREON_STATUS_SOLVE`. The point solves of
/// the start, which run without an initial guess, give the same statuses.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_ppp_auto_init_float_with_source_and_strategy(
    source: *const crate::ephemeris_source::SidereonEphemerisSourceRef,
    float_config: *const SidereonPppFloatConfig,
    options: *const SidereonPppAutoInitOptions,
    strategy: u32,
    out_solution: *mut *mut SidereonPppFloatSolution,
) -> SidereonStatus {
    const FN: &str = "sidereon_solve_ppp_auto_init_float_with_source_and_strategy";
    engine_error_operation_boundary(FN, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_solution, FN, "out_solution"));
        *out = ptr::null_mut();
        let options = c_try!(require_ref(options, FN, "options"));
        solve_ppp_auto_init_float_impl(
            FN,
            source,
            float_config,
            false,
            ptr::null(),
            c_try!(checked_ppp_auto_init_options_from_c(
                "sidereon_solve_ppp_auto_init_float_with_source_and_strategy",
                options
            )),
            strategy,
            out,
        )
    })
}

/// `sidereon_solve_ppp_auto_init_float_with_source_and_strategy` with
/// residual-ionosphere states and precomputed correction tables (tides, phase
/// wind-up, satellite antenna, code bias). correction_lookup is NULL for none;
/// it is indexed like the epochs.
/// A refused input, including no epochs, is `SIDEREON_STATUS_INVALID_ARGUMENT`, and a
/// solve that does not succeed is `SIDEREON_STATUS_SOLVE`. The point solves of
/// the start, which run without an initial guess, give the same statuses.
///
/// Safety: source, the configurations and options must point to live structs,
/// correction_lookup must be NULL or a live handle, and out_solution must point
/// to storage for a SidereonPppFloatSolution*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_ppp_auto_init_float_v2(
    source: *const crate::ephemeris_source::SidereonEphemerisSourceRef,
    float_config: *const SidereonPppFloatConfigV2,
    correction_lookup: *const SidereonPppCorrectionLookup,
    options: *const SidereonPppAutoInitOptionsV2,
    strategy: u32,
    out_solution: *mut *mut SidereonPppFloatSolution,
) -> SidereonStatus {
    const FN: &str = "sidereon_solve_ppp_auto_init_float_v2";
    engine_error_operation_boundary(FN, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_solution, FN, "out_solution"));
        *out = ptr::null_mut();
        let float_config = c_try!(require_ref(float_config, FN, "float_config"));
        solve_ppp_auto_init_float_impl(
            FN,
            source,
            &float_config.legacy,
            float_config.estimate_residual_ionosphere,
            correction_lookup,
            c_try!(ppp_auto_init_options_v2_from_c(FN, options)),
            strategy,
            out,
        )
    })
}

#[allow(clippy::too_many_arguments)]
unsafe fn solve_ppp_auto_init_float_impl(
    fn_name: &str,
    source: *const crate::ephemeris_source::SidereonEphemerisSourceRef,
    float_config: *const SidereonPppFloatConfig,
    residual_ionosphere: bool,
    correction_lookup: *const SidereonPppCorrectionLookup,
    auto_options: PppAutoInitOptions,
    strategy: u32,
    out_solution: *mut *mut SidereonPppFloatSolution,
) -> SidereonStatus {
    struct Visitor<'a> {
        epochs: &'a [PppFloatEpoch],
        auto_options: PppAutoInitOptions,
        solve_config: PppFloatSolveConfigInner,
        strategy: PppAutoInitStrategy,
    }
    impl
        crate::ephemeris_source::ObservableSourceVisitor<
            Result<PppFloatSolutionInner, sidereon_core::precise_positioning::PppAutoInitError>,
        > for Visitor<'_>
    {
        fn visit<S>(
            self,
            source: &S,
        ) -> Result<PppFloatSolutionInner, sidereon_core::precise_positioning::PppAutoInitError>
        where
            S: EphemerisSource + ObservableEphemerisSource,
        {
            solve_ppp_auto_init_float_with_strategy(
                source,
                self.epochs,
                self.auto_options,
                self.solve_config,
                self.strategy,
            )
        }
    }
    engine_error_operation_boundary(fn_name, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_solution, fn_name, "out_solution"));
        *out = ptr::null_mut();
        let config = c_try!(require_ref(float_config, fn_name, "float_config"));
        let epochs = c_try!(ppp_epochs_from_c(
            fn_name,
            config.epochs,
            config.epoch_count
        ));
        let mut solve_config = c_try!(ppp_float_config_from_c(fn_name, config));
        solve_config.estimate_residual_ionosphere = residual_ionosphere;
        solve_config.corrections.ppp = correction_tables(correction_lookup);
        let strategy = c_try!(ppp_auto_init_strategy_from_c(fn_name, strategy));
        let outcome = c_try!(crate::ephemeris_source::with_observable_ephemeris_source(
            fn_name,
            source,
            Visitor {
                epochs: &epochs,
                auto_options,
                solve_config,
                strategy,
            },
        ));
        match outcome {
            Ok(inner) => {
                write_boxed_handle(out, SidereonPppFloatSolution { inner });
                SidereonStatus::Ok
            }
            Err(error) => {
                set_last_error(format!("{fn_name}: {error}"));
                crate::engine_error::record_engine_error(
                    crate::engine_error::SidereonEngineErrorFamily::PppAutoInit,
                    fn_name,
                    ppp_auto_init_error_value(&error),
                );
                ppp_auto_init_status(&error)
            }
        }
    })
}

/// Solve an integer-fixed PPP arc from raw epochs using SPP auto-initialization
/// against any `EphemerisSource + ObservableEphemerisSource` described by
/// `SidereonEphemerisSourceRef`. Delegates to
/// `sidereon_core::precise_positioning::solve_ppp_auto_init_fixed`.
/// A refused input, including no epochs and an ambiguity without a wavelength or an
/// offset, is `SIDEREON_STATUS_INVALID_ARGUMENT`, and a solve that does not succeed is
/// `SIDEREON_STATUS_SOLVE`. The point solves of the start, which run without an initial
/// guess, give the same statuses.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_ppp_auto_init_fixed_with_source(
    source: *const crate::ephemeris_source::SidereonEphemerisSourceRef,
    float_config: *const SidereonPppFloatConfig,
    fixed_config: *const SidereonPppFixedConfig,
    options: *const SidereonPppAutoInitOptions,
    out_solution: *mut *mut SidereonPppFixedSolution,
) -> SidereonStatus {
    const FN: &str = "sidereon_solve_ppp_auto_init_fixed_with_source";
    struct Visitor<'a> {
        epochs: &'a [PppFloatEpoch],
        auto_options: PppAutoInitOptions,
        float_solve_config: PppFloatSolveConfigInner,
        fixed_solve_config: PppFixedSolveConfigInner,
    }
    impl
        crate::ephemeris_source::ObservableSourceVisitor<
            Result<PppFixedSolutionInner, sidereon_core::precise_positioning::PppAutoInitError>,
        > for Visitor<'_>
    {
        fn visit<S>(
            self,
            source: &S,
        ) -> Result<PppFixedSolutionInner, sidereon_core::precise_positioning::PppAutoInitError>
        where
            S: EphemerisSource + ObservableEphemerisSource,
        {
            solve_ppp_auto_init_fixed(
                source,
                self.epochs,
                self.auto_options,
                self.float_solve_config,
                self.fixed_solve_config,
            )
        }
    }
    engine_error_operation_boundary(FN, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_solution, FN, "out_solution"));
        *out = ptr::null_mut();
        let float_config = c_try!(require_ref(float_config, FN, "float_config"));
        let fixed_config = c_try!(require_ref(fixed_config, FN, "fixed_config"));
        let options = c_try!(require_ref(options, FN, "options"));
        let epochs = c_try!(ppp_epochs_from_c(
            FN,
            float_config.epochs,
            float_config.epoch_count,
        ));
        let float_solve_config = c_try!(ppp_float_config_from_c(FN, float_config));
        let fixed_solve_config = c_try!(ppp_fixed_config_from_c(FN, fixed_config));
        let auto_options = c_try!(checked_ppp_auto_init_options_from_c(
            "sidereon_solve_ppp_auto_init_fixed_with_source",
            options
        ));
        let outcome = c_try!(crate::ephemeris_source::with_observable_ephemeris_source(
            FN,
            source,
            Visitor {
                epochs: &epochs,
                auto_options,
                float_solve_config,
                fixed_solve_config,
            },
        ));
        match outcome {
            Ok(inner) => {
                write_boxed_handle(out, SidereonPppFixedSolution { inner });
                SidereonStatus::Ok
            }
            Err(error) => {
                set_last_error(format!("{FN}: {error}"));
                crate::engine_error::record_engine_error(
                    crate::engine_error::SidereonEngineErrorFamily::PppAutoInit,
                    FN,
                    ppp_auto_init_error_value(&error),
                );
                ppp_auto_init_status(&error)
            }
        }
    })
}

/// Solve an integer-fixed PPP arc with the selected auto-init strategy against
/// any `EphemerisSource + ObservableEphemerisSource` described by
/// `SidereonEphemerisSourceRef`. Delegates to
/// `sidereon_core::precise_positioning::solve_ppp_auto_init_fixed_with_strategy`.
/// A refused input, including no epochs and an ambiguity without a wavelength or an
/// offset, is `SIDEREON_STATUS_INVALID_ARGUMENT`, and a solve that does not succeed is
/// `SIDEREON_STATUS_SOLVE`. The point solves of the start, which run without an initial
/// guess, give the same statuses.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_ppp_auto_init_fixed_with_source_and_strategy(
    source: *const crate::ephemeris_source::SidereonEphemerisSourceRef,
    float_config: *const SidereonPppFloatConfig,
    fixed_config: *const SidereonPppFixedConfig,
    options: *const SidereonPppAutoInitOptions,
    strategy: u32,
    out_solution: *mut *mut SidereonPppFixedSolution,
) -> SidereonStatus {
    const FN: &str = "sidereon_solve_ppp_auto_init_fixed_with_source_and_strategy";
    engine_error_operation_boundary(FN, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_solution, FN, "out_solution"));
        *out = ptr::null_mut();
        let options = c_try!(require_ref(options, FN, "options"));
        solve_ppp_auto_init_fixed_impl(
            FN,
            source,
            float_config,
            fixed_config,
            [false; 2],
            ptr::null(),
            c_try!(checked_ppp_auto_init_options_from_c(
                "sidereon_solve_ppp_auto_init_fixed_with_source_and_strategy",
                options
            )),
            strategy,
            out,
        )
    })
}

/// `sidereon_solve_ppp_auto_init_fixed_with_source_and_strategy` with
/// residual-ionosphere states and precomputed correction tables (tides, phase
/// wind-up, satellite antenna, code bias). correction_lookup is NULL for none;
/// it is used by the float and the fixed solve and is indexed like the epochs of float_config.
/// A refused input, including no epochs and an ambiguity without a wavelength or an
/// offset, is `SIDEREON_STATUS_INVALID_ARGUMENT`, and a solve that does not succeed is
/// `SIDEREON_STATUS_SOLVE`. The point solves of the start, which run without an initial
/// guess, give the same statuses.
///
/// Safety: source, the configurations and options must point to live structs,
/// correction_lookup must be NULL or a live handle, and out_solution must point
/// to storage for a SidereonPppFixedSolution*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_ppp_auto_init_fixed_v2(
    source: *const crate::ephemeris_source::SidereonEphemerisSourceRef,
    float_config: *const SidereonPppFloatConfigV2,
    fixed_config: *const SidereonPppFixedConfigV2,
    correction_lookup: *const SidereonPppCorrectionLookup,
    options: *const SidereonPppAutoInitOptionsV2,
    strategy: u32,
    out_solution: *mut *mut SidereonPppFixedSolution,
) -> SidereonStatus {
    const FN: &str = "sidereon_solve_ppp_auto_init_fixed_v2";
    engine_error_operation_boundary(FN, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_solution, FN, "out_solution"));
        *out = ptr::null_mut();
        let float_config = c_try!(require_ref(float_config, FN, "float_config"));
        let fixed_config = c_try!(require_ref(fixed_config, FN, "fixed_config"));
        solve_ppp_auto_init_fixed_impl(
            FN,
            source,
            &float_config.legacy,
            &fixed_config.legacy,
            [
                float_config.estimate_residual_ionosphere,
                fixed_config.estimate_residual_ionosphere,
            ],
            correction_lookup,
            c_try!(ppp_auto_init_options_v2_from_c(FN, options)),
            strategy,
            out,
        )
    })
}

#[allow(clippy::too_many_arguments)]
unsafe fn solve_ppp_auto_init_fixed_impl(
    fn_name: &str,
    source: *const crate::ephemeris_source::SidereonEphemerisSourceRef,
    float_config: *const SidereonPppFloatConfig,
    fixed_config: *const SidereonPppFixedConfig,
    residual_ionosphere: [bool; 2],
    correction_lookup: *const SidereonPppCorrectionLookup,
    auto_options: PppAutoInitOptions,
    strategy: u32,
    out_solution: *mut *mut SidereonPppFixedSolution,
) -> SidereonStatus {
    struct Visitor<'a> {
        epochs: &'a [PppFloatEpoch],
        auto_options: PppAutoInitOptions,
        float_solve_config: PppFloatSolveConfigInner,
        fixed_solve_config: PppFixedSolveConfigInner,
        strategy: PppAutoInitStrategy,
    }
    impl
        crate::ephemeris_source::ObservableSourceVisitor<
            Result<PppFixedSolutionInner, sidereon_core::precise_positioning::PppAutoInitError>,
        > for Visitor<'_>
    {
        fn visit<S>(
            self,
            source: &S,
        ) -> Result<PppFixedSolutionInner, sidereon_core::precise_positioning::PppAutoInitError>
        where
            S: EphemerisSource + ObservableEphemerisSource,
        {
            solve_ppp_auto_init_fixed_with_strategy(
                source,
                self.epochs,
                self.auto_options,
                self.float_solve_config,
                self.fixed_solve_config,
                self.strategy,
            )
        }
    }
    engine_error_operation_boundary(fn_name, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_solution, fn_name, "out_solution"));
        *out = ptr::null_mut();
        let float_config = c_try!(require_ref(float_config, fn_name, "float_config"));
        let fixed_config = c_try!(require_ref(fixed_config, fn_name, "fixed_config"));
        let epochs = c_try!(ppp_epochs_from_c(
            fn_name,
            float_config.epochs,
            float_config.epoch_count,
        ));
        let mut float_solve_config = c_try!(ppp_float_config_from_c(fn_name, float_config));
        float_solve_config.estimate_residual_ionosphere = residual_ionosphere[0];
        float_solve_config.corrections.ppp = correction_tables(correction_lookup);
        let mut fixed_solve_config = c_try!(ppp_fixed_config_from_c(fn_name, fixed_config));
        fixed_solve_config.estimate_residual_ionosphere = residual_ionosphere[1];
        fixed_solve_config.corrections.ppp = correction_tables(correction_lookup);
        let strategy = c_try!(ppp_auto_init_strategy_from_c(fn_name, strategy));
        let outcome = c_try!(crate::ephemeris_source::with_observable_ephemeris_source(
            fn_name,
            source,
            Visitor {
                epochs: &epochs,
                auto_options,
                float_solve_config,
                fixed_solve_config,
                strategy,
            },
        ));
        match outcome {
            Ok(inner) => {
                write_boxed_handle(out, SidereonPppFixedSolution { inner });
                SidereonStatus::Ok
            }
            Err(error) => {
                set_last_error(format!("{fn_name}: {error}"));
                crate::engine_error::record_engine_error(
                    crate::engine_error::SidereonEngineErrorFamily::PppAutoInit,
                    fn_name,
                    ppp_auto_init_error_value(&error),
                );
                ppp_auto_init_status(&error)
            }
        }
    })
}

/// Solve a sequential RTK baseline arc from raw rover+base epochs. On success
/// writes a newly owned solution handle to *out_solution. Release it with
/// sidereon_rtk_arc_solution_free. Delegates to
/// sidereon_core::rtk_filter::solve_rtk_arc.
///
/// Safety: epochs points to epoch_count SidereonRtkArcEpoch (or NULL when 0);
/// config points to a SidereonRtkArcConfig; out_solution to a
/// SidereonRtkArcSolution*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_rtk_arc(
    epochs: *const SidereonRtkArcEpoch,
    epoch_count: usize,
    config: *const SidereonRtkArcConfig,
    out_solution: *mut *mut SidereonRtkArcSolution,
) -> SidereonStatus {
    engine_error_operation_boundary("sidereon_solve_rtk_arc", SidereonStatus::Panic, || {
        let out_solution = c_try!(require_out(
            out_solution,
            "sidereon_solve_rtk_arc",
            "out_solution"
        ));
        let input_result = (|| {
            let config = require_ref(config, "sidereon_solve_rtk_arc", "config")?;
            let core_config = rtk_arc_config_from_c("sidereon_solve_rtk_arc", config)?;
            let core_epochs = rtk_arc_epochs_from_c(
                "sidereon_solve_rtk_arc",
                epochs,
                epoch_count,
                core_config.preprocessing.cycle_slip.is_some(),
            )?;
            Ok((core_config, core_epochs))
        })();
        *out_solution = ptr::null_mut();
        let (core_config, core_epochs) = c_try!(input_result);
        match solve_rtk_arc(&core_epochs, &core_config) {
            Ok(inner) => {
                write_boxed_handle(out_solution, SidereonRtkArcSolution { inner });
                SidereonStatus::Ok
            }
            Err(err) => map_rtk_arc_error("sidereon_solve_rtk_arc", &err),
        }
    })
}

/// Solve one static float+fixed RTK baseline over a raw rover+base arc. On
/// success writes a newly owned solution handle to *out_solution. Release it
/// with sidereon_rtk_static_arc_solution_free. Delegates to
/// sidereon_core::rtk_filter::solve_static_rtk_arc.
///
/// Safety: epochs points to epoch_count SidereonRtkArcEpoch (or NULL when 0);
/// config points to a SidereonRtkStaticArcConfig; out_solution to a
/// SidereonRtkStaticArcSolution*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_static_rtk_arc(
    epochs: *const SidereonRtkArcEpoch,
    epoch_count: usize,
    config: *const SidereonRtkStaticArcConfig,
    out_solution: *mut *mut SidereonRtkStaticArcSolution,
) -> SidereonStatus {
    engine_error_operation_boundary(
        "sidereon_solve_static_rtk_arc",
        SidereonStatus::Panic,
        || {
            let out_solution = c_try!(require_out(
                out_solution,
                "sidereon_solve_static_rtk_arc",
                "out_solution"
            ));
            let input_result = (|| {
                let config = require_ref(config, "sidereon_solve_static_rtk_arc", "config")?;
                let core_config =
                    rtk_static_arc_config_from_c("sidereon_solve_static_rtk_arc", config)?;
                let core_epochs = rtk_arc_epochs_from_c(
                    "sidereon_solve_static_rtk_arc",
                    epochs,
                    epoch_count,
                    core_config.arc.preprocessing.cycle_slip.is_some(),
                )?;
                Ok((core_config, core_epochs))
            })();
            *out_solution = ptr::null_mut();
            let (core_config, core_epochs) = c_try!(input_result);
            match solve_static_rtk_arc(&core_epochs, &core_config) {
                Ok(inner) => {
                    write_boxed_handle(out_solution, SidereonRtkStaticArcSolution { inner });
                    SidereonStatus::Ok
                }
                Err(err) => map_rtk_static_arc_error("sidereon_solve_static_rtk_arc", &err),
            }
        },
    )
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_rtk_arc_v2(
    epochs: *const SidereonRtkArcEpochV2,
    epoch_count: usize,
    config: *const SidereonRtkArcConfig,
    out_solution: *mut *mut SidereonRtkArcSolution,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_solve_rtk_arc_v2";
    engine_error_operation_boundary(FN_NAME, SidereonStatus::Panic, || {
        let out_solution = c_try!(require_out(out_solution, FN_NAME, "out_solution"));
        let input_result = (|| {
            let config = require_ref(config, FN_NAME, "config")?;
            let core_config = rtk_arc_config_from_c(FN_NAME, config)?;
            let core_epochs = rtk_arc_epochs_v2_from_c(
                FN_NAME,
                epochs,
                epoch_count,
                core_config.preprocessing.cycle_slip.is_some(),
            )?;
            Ok((core_config, core_epochs))
        })();
        *out_solution = ptr::null_mut();
        let (core_config, core_epochs) = c_try!(input_result);
        match solve_rtk_arc(&core_epochs, &core_config) {
            Ok(inner) => {
                write_boxed_handle(out_solution, SidereonRtkArcSolution { inner });
                SidereonStatus::Ok
            }
            Err(error) => map_rtk_arc_error(FN_NAME, &error),
        }
    })
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_static_rtk_arc_v2(
    epochs: *const SidereonRtkArcEpochV2,
    epoch_count: usize,
    config: *const SidereonRtkStaticArcConfig,
    out_solution: *mut *mut SidereonRtkStaticArcSolution,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_solve_static_rtk_arc_v2";
    engine_error_operation_boundary(FN_NAME, SidereonStatus::Panic, || {
        let out_solution = c_try!(require_out(out_solution, FN_NAME, "out_solution"));
        let input_result = (|| {
            let config = require_ref(config, FN_NAME, "config")?;
            let core_config = rtk_static_arc_config_from_c(FN_NAME, config)?;
            let core_epochs = rtk_arc_epochs_v2_from_c(
                FN_NAME,
                epochs,
                epoch_count,
                core_config.arc.preprocessing.cycle_slip.is_some(),
            )?;
            Ok((core_config, core_epochs))
        })();
        *out_solution = ptr::null_mut();
        let (core_config, core_epochs) = c_try!(input_result);
        match solve_static_rtk_arc(&core_epochs, &core_config) {
            Ok(inner) => {
                write_boxed_handle(out_solution, SidereonRtkStaticArcSolution { inner });
                SidereonStatus::Ok
            }
            Err(error) => map_rtk_static_arc_error(FN_NAME, &error),
        }
    })
}

/// Fewest epochs of an ambiguity in an RTK arc where the caller states no other
/// number.
pub const SIDEREON_DEFAULT_RTK_MIN_AMBIGUITY_EPOCHS: usize = 2;

const _: () = assert!(
    SIDEREON_DEFAULT_RTK_MIN_AMBIGUITY_EPOCHS
        == sidereon_core::rtk_filter::defaults::MIN_AMBIGUITY_EPOCHS
);

/// `sidereon_solve_rtk_arc_v2` with the fewest epochs an ambiguity may have. The
/// observations of a shorter part of an arc, as between two cycle slips, are left
/// out. The functions without this argument take
/// `SIDEREON_DEFAULT_RTK_MIN_AMBIGUITY_EPOCHS`; 1 keeps every part.
///
/// Safety: as `sidereon_solve_rtk_arc_v2`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_rtk_arc_v3(
    epochs: *const SidereonRtkArcEpochV2,
    epoch_count: usize,
    config: *const SidereonRtkArcConfig,
    min_ambiguity_epochs: usize,
    out_solution: *mut *mut SidereonRtkArcSolution,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_solve_rtk_arc_v3";
    engine_error_operation_boundary(FN_NAME, SidereonStatus::Panic, || {
        let out_solution = c_try!(require_out(out_solution, FN_NAME, "out_solution"));
        let input_result = (|| {
            let config = require_ref(config, FN_NAME, "config")?;
            let core_config = rtk_arc_config_from_c(FN_NAME, config)?
                .with_min_ambiguity_epochs(min_ambiguity_epochs);
            let core_epochs = rtk_arc_epochs_v2_from_c(
                FN_NAME,
                epochs,
                epoch_count,
                core_config.preprocessing.cycle_slip.is_some(),
            )?;
            Ok((core_config, core_epochs))
        })();
        *out_solution = ptr::null_mut();
        let (core_config, core_epochs) = c_try!(input_result);
        match solve_rtk_arc(&core_epochs, &core_config) {
            Ok(inner) => {
                write_boxed_handle(out_solution, SidereonRtkArcSolution { inner });
                SidereonStatus::Ok
            }
            Err(error) => map_rtk_arc_error(FN_NAME, &error),
        }
    })
}

/// `sidereon_solve_static_rtk_arc_v2` with the fewest epochs an ambiguity may
/// have; see `sidereon_solve_rtk_arc_v3`.
///
/// Safety: as `sidereon_solve_static_rtk_arc_v2`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_static_rtk_arc_v3(
    epochs: *const SidereonRtkArcEpochV2,
    epoch_count: usize,
    config: *const SidereonRtkStaticArcConfig,
    min_ambiguity_epochs: usize,
    out_solution: *mut *mut SidereonRtkStaticArcSolution,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_solve_static_rtk_arc_v3";
    engine_error_operation_boundary(FN_NAME, SidereonStatus::Panic, || {
        let out_solution = c_try!(require_out(out_solution, FN_NAME, "out_solution"));
        let input_result = (|| {
            let config = require_ref(config, FN_NAME, "config")?;
            let mut core_config = rtk_static_arc_config_from_c(FN_NAME, config)?;
            core_config.arc = core_config
                .arc
                .with_min_ambiguity_epochs(min_ambiguity_epochs);
            let core_epochs = rtk_arc_epochs_v2_from_c(
                FN_NAME,
                epochs,
                epoch_count,
                core_config.arc.preprocessing.cycle_slip.is_some(),
            )?;
            Ok((core_config, core_epochs))
        })();
        *out_solution = ptr::null_mut();
        let (core_config, core_epochs) = c_try!(input_result);
        match solve_static_rtk_arc(&core_epochs, &core_config) {
            Ok(inner) => {
                write_boxed_handle(out_solution, SidereonRtkStaticArcSolution { inner });
                SidereonStatus::Ok
            }
            Err(error) => map_rtk_static_arc_error(FN_NAME, &error),
        }
    })
}

/// Solve a batch of independent SPP epochs serially over a shared ephemeris. On
/// success writes a newly owned batch handle to *out_batch. Delegates to
/// sidereon_core::positioning::solve_spp_batch_serial.
///
/// Safety: sp3 is a live handle; inputs points to input_count SidereonSppInputsV2
/// (or NULL when 0); policy points to a SidereonSppSolvePolicy; out_batch points
/// to storage for a SidereonSppBatch*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_spp_batch_serial(
    sp3: *const SidereonSp3,
    inputs: *const SidereonSppInputsV2,
    input_count: usize,
    with_geodetic: bool,
    policy: *const SidereonSppSolvePolicy,
    out_batch: *mut *mut SidereonSppBatch,
) -> SidereonStatus {
    engine_error_operation_boundary(
        "sidereon_solve_spp_batch_serial",
        SidereonStatus::Panic,
        || {
            solve_spp_batch_impl(
                "sidereon_solve_spp_batch_serial",
                sp3,
                inputs,
                input_count,
                with_geodetic,
                policy,
                out_batch,
                false,
            )
        },
    )
}

/// Solve a batch of independent SPP epochs in parallel over a shared ephemeris.
/// Element i is byte-for-byte identical to the serial element i. On success
/// writes a newly owned batch handle to *out_batch. Delegates to
/// sidereon_core::positioning::solve_spp_batch_parallel.
///
/// Safety: sp3 is a live handle; inputs points to input_count SidereonSppInputsV2
/// (or NULL when 0); policy points to a SidereonSppSolvePolicy; out_batch points
/// to storage for a SidereonSppBatch*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_spp_batch_parallel(
    sp3: *const SidereonSp3,
    inputs: *const SidereonSppInputsV2,
    input_count: usize,
    with_geodetic: bool,
    policy: *const SidereonSppSolvePolicy,
    out_batch: *mut *mut SidereonSppBatch,
) -> SidereonStatus {
    engine_error_operation_boundary(
        "sidereon_solve_spp_batch_parallel",
        SidereonStatus::Panic,
        || {
            solve_spp_batch_impl(
                "sidereon_solve_spp_batch_parallel",
                sp3,
                inputs,
                input_count,
                with_geodetic,
                policy,
                out_batch,
                true,
            )
        },
    )
}

/// Solve a batch of independent SPP epochs serially over a shared ephemeris
/// using `SidereonSppInputsV3` (exposing Galileo NeQuick-G, SBAS iono grid,
/// QZSS clock model, and troposphere model per epoch). A policy stated in
/// `inputs[i].base.policy` applies to its row, and `policy` to the rows that
/// state none. If both are stated and differ, the call is refused with
/// `SIDEREON_STATUS_INVALID_ARGUMENT`. On success writes a newly owned
/// batch handle to `*out_batch`. Release with `sidereon_spp_batch_free`.
///
/// Safety: `sp3` is a live handle; `inputs` points to `input_count`
/// `SidereonSppInputsV3` (or NULL when 0); `policy` points to a
/// `SidereonSppSolvePolicy`; `out_batch` points to storage for a
/// `SidereonSppBatch*`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_spp_batch_serial_v3(
    sp3: *const SidereonSp3,
    inputs: *const SidereonSppInputsV3,
    input_count: usize,
    with_geodetic: bool,
    policy: *const SidereonSppSolvePolicy,
    out_batch: *mut *mut SidereonSppBatch,
) -> SidereonStatus {
    solve_spp_batch_serial_v3_impl(
        "sidereon_solve_spp_batch_serial_v3",
        sp3,
        inputs,
        input_count,
        with_geodetic,
        policy,
        crate::ionex::default_nequick_g_arithmetic(),
        out_batch,
    )
}

/// `sidereon_solve_spp_batch_serial_v3` with a choice of the NeQuick-G
/// arithmetic, a `SidereonNequickGArithmetic` code.
/// `sidereon_solve_spp_batch_serial_v3` is exact. An unknown code is refused
/// with `SIDEREON_STATUS_INVALID_ARGUMENT`. The choice holds for every epoch.
/// NeQuick-G is evaluated where an epoch has `galileo_nequick.present`,
/// corrects the ionosphere and has no SBAS grid. Where the ionosphere is
/// corrected without it, the fast code is refused with
/// `SIDEREON_STATUS_INVALID_ARGUMENT`.
///
/// Safety: `sp3` is a live handle; `inputs` points to `input_count`
/// `SidereonSppInputsV3` (or NULL when 0); `policy` points to a
/// `SidereonSppSolvePolicy`; `out_batch` points to storage for a
/// `SidereonSppBatch*`.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_solve_spp_batch_serial_v3_with_nequick_g_arithmetic(
    sp3: *const SidereonSp3,
    inputs: *const SidereonSppInputsV3,
    input_count: usize,
    with_geodetic: bool,
    policy: *const SidereonSppSolvePolicy,
    nequick_g_arithmetic: u32,
    out_batch: *mut *mut SidereonSppBatch,
) -> SidereonStatus {
    solve_spp_batch_serial_v3_impl(
        "sidereon_solve_spp_batch_serial_v3_with_nequick_g_arithmetic",
        sp3,
        inputs,
        input_count,
        with_geodetic,
        policy,
        nequick_g_arithmetic,
        out_batch,
    )
}

#[allow(clippy::too_many_arguments)]
unsafe fn solve_spp_batch_serial_v3_impl(
    operation: &'static str,
    sp3: *const SidereonSp3,
    inputs: *const SidereonSppInputsV3,
    input_count: usize,
    with_geodetic: bool,
    policy: *const SidereonSppSolvePolicy,
    nequick_g_arithmetic: u32,
    out_batch: *mut *mut SidereonSppBatch,
) -> SidereonStatus {
    engine_error_operation_boundary(operation, SidereonStatus::Panic, || {
        solve_spp_batch_v3_impl(
            operation,
            SourceArg::Sp3(sp3),
            inputs,
            input_count,
            with_geodetic,
            policy,
            nequick_g_arithmetic,
            out_batch,
            false,
        )
    })
}

/// Solve a batch of independent SPP epochs in parallel over a shared ephemeris
/// using `SidereonSppInputsV3` (exposing Galileo NeQuick-G, SBAS iono grid,
/// QZSS clock model, and troposphere model per epoch). A policy stated in
/// `inputs[i].base.policy` applies to its row, and `policy` to the rows that
/// state none. If both are stated and differ, the call is refused with
/// `SIDEREON_STATUS_INVALID_ARGUMENT`. Element i is byte-for-byte
/// identical to the serial element i. Release with `sidereon_spp_batch_free`.
///
/// Safety: `sp3` is a live handle; `inputs` points to `input_count`
/// `SidereonSppInputsV3` (or NULL when 0); `policy` points to a
/// `SidereonSppSolvePolicy`; `out_batch` points to storage for a
/// `SidereonSppBatch*`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_spp_batch_parallel_v3(
    sp3: *const SidereonSp3,
    inputs: *const SidereonSppInputsV3,
    input_count: usize,
    with_geodetic: bool,
    policy: *const SidereonSppSolvePolicy,
    out_batch: *mut *mut SidereonSppBatch,
) -> SidereonStatus {
    solve_spp_batch_parallel_v3_impl(
        "sidereon_solve_spp_batch_parallel_v3",
        sp3,
        inputs,
        input_count,
        with_geodetic,
        policy,
        crate::ionex::default_nequick_g_arithmetic(),
        out_batch,
    )
}

/// `sidereon_solve_spp_batch_parallel_v3` with a choice of the NeQuick-G
/// arithmetic, a `SidereonNequickGArithmetic` code.
/// `sidereon_solve_spp_batch_parallel_v3` is exact. An unknown code is refused
/// with `SIDEREON_STATUS_INVALID_ARGUMENT`. The choice holds for every epoch.
/// NeQuick-G is evaluated where an epoch has `galileo_nequick.present`,
/// corrects the ionosphere and has no SBAS grid. Where the ionosphere is
/// corrected without it, the fast code is refused with
/// `SIDEREON_STATUS_INVALID_ARGUMENT`.
///
/// Safety: `sp3` is a live handle; `inputs` points to `input_count`
/// `SidereonSppInputsV3` (or NULL when 0); `policy` points to a
/// `SidereonSppSolvePolicy`; `out_batch` points to storage for a
/// `SidereonSppBatch*`.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_solve_spp_batch_parallel_v3_with_nequick_g_arithmetic(
    sp3: *const SidereonSp3,
    inputs: *const SidereonSppInputsV3,
    input_count: usize,
    with_geodetic: bool,
    policy: *const SidereonSppSolvePolicy,
    nequick_g_arithmetic: u32,
    out_batch: *mut *mut SidereonSppBatch,
) -> SidereonStatus {
    solve_spp_batch_parallel_v3_impl(
        "sidereon_solve_spp_batch_parallel_v3_with_nequick_g_arithmetic",
        sp3,
        inputs,
        input_count,
        with_geodetic,
        policy,
        nequick_g_arithmetic,
        out_batch,
    )
}

#[allow(clippy::too_many_arguments)]
unsafe fn solve_spp_batch_parallel_v3_impl(
    operation: &'static str,
    sp3: *const SidereonSp3,
    inputs: *const SidereonSppInputsV3,
    input_count: usize,
    with_geodetic: bool,
    policy: *const SidereonSppSolvePolicy,
    nequick_g_arithmetic: u32,
    out_batch: *mut *mut SidereonSppBatch,
) -> SidereonStatus {
    engine_error_operation_boundary(operation, SidereonStatus::Panic, || {
        solve_spp_batch_v3_impl(
            operation,
            SourceArg::Sp3(sp3),
            inputs,
            input_count,
            with_geodetic,
            policy,
            nequick_g_arithmetic,
            out_batch,
            true,
        )
    })
}

/// Solve a data-driven least-squares problem, transferring a solution handle to
/// `*out_solution`. Delegates to the core `solve_data_problem` (native backend)
/// or `solve_data_problem_with` (host-LAPACK backend). The trust-region loop
/// runs entirely in the core; read the result with the
/// sidereon_trls_solution_* accessors and release it with
/// sidereon_trls_solution_free.
///
/// A cost, the gradient, a sum of squared parameters or another number inside a
/// step beyond the range of binary64 can end a solve with SIDEREON_STATUS_SOLVE.
/// The error message and the engine error then name the number. Residuals or
/// parameters above about 1e154 have squares beyond that range, and higher powers
/// inside a step can leave it earlier. Scale such a problem.
///
/// Safety: problem must point to a SidereonDataProblem whose data pointers are
/// valid for their stated lengths; out_solution must point to storage for a
/// SidereonTrlsSolution*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_data_problem(
    problem: *const SidereonDataProblem,
    out_solution: *mut *mut SidereonTrlsSolution,
) -> SidereonStatus {
    engine_error_operation_boundary("sidereon_solve_data_problem", SidereonStatus::Panic, || {
        let out_solution = c_try!(require_out(
            out_solution,
            "sidereon_solve_data_problem",
            "out_solution"
        ));
        let input_result = (|| {
            let backend_raw =
                require_ref(problem, "sidereon_solve_data_problem", "problem")?.backend;
            let backend =
                trls_backend_from_c("sidereon_solve_data_problem", "backend", backend_raw)?;
            let parsed = data_problem_from_c("sidereon_solve_data_problem", problem)?;
            Ok((backend, parsed))
        })();
        *out_solution = ptr::null_mut();
        let (backend, parsed) = c_try!(input_result);
        let result = match backend {
            SidereonTrlsBackend::Native => core_solve_data_problem(&parsed),
            SidereonTrlsBackend::HostLapack => {
                core_solve_data_problem_with(&parsed, &LapackSvd::from_env())
            }
        };
        let inner = match result {
            Ok(inner) => inner,
            Err(err) => return map_trls_error("sidereon_solve_data_problem", err),
        };
        write_boxed_handle(out_solution, SidereonTrlsSolution { inner });
        SidereonStatus::Ok
    })
}

/// Solve a data-driven problem and every leave-one-out re-solve (RAIM / FDE),
/// transferring a report handle to *out_report. Delegates to the core
/// `solve_data_problem_drop_one` (native) or `_with` (host-LAPACK). The report
/// carries the base solve, one re-solve per masked residual row, and the cost
/// delta for each masked row. Numbers beyond the range of binary64 are reported as
/// by sidereon_solve_data_problem.
///
/// Safety: problem must point to a SidereonDataProblem whose data pointers are
/// valid for their stated lengths; out_report must point to storage for a
/// SidereonTrlsDropOne*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_data_problem_drop_one(
    problem: *const SidereonDataProblem,
    out_report: *mut *mut SidereonTrlsDropOne,
) -> SidereonStatus {
    engine_error_operation_boundary(
        "sidereon_solve_data_problem_drop_one",
        SidereonStatus::Panic,
        || {
            let out_report = c_try!(require_out(
                out_report,
                "sidereon_solve_data_problem_drop_one",
                "out_report"
            ));
            let input_result = (|| {
                let backend_raw =
                    require_ref(problem, "sidereon_solve_data_problem_drop_one", "problem")?
                        .backend;
                let backend = trls_backend_from_c(
                    "sidereon_solve_data_problem_drop_one",
                    "backend",
                    backend_raw,
                )?;
                let parsed = data_problem_from_c("sidereon_solve_data_problem_drop_one", problem)?;
                Ok((backend, parsed))
            })();
            *out_report = ptr::null_mut();
            let (backend, parsed) = c_try!(input_result);
            let result = match backend {
                SidereonTrlsBackend::Native => core_solve_drop_one(&parsed),
                SidereonTrlsBackend::HostLapack => {
                    core_solve_drop_one_with(&parsed, &LapackSvd::from_env())
                }
            };
            let inner = match result {
                Ok(inner) => inner,
                Err(err) => return map_trls_error("sidereon_solve_data_problem_drop_one", err),
            };
            write_boxed_handle(out_report, SidereonTrlsDropOne { inner });
            SidereonStatus::Ok
        },
    )
}

pub(crate) unsafe fn ppp_epochs_from_c(
    fn_name: &str,
    epochs: *const SidereonPppEpoch,
    epoch_count: usize,
) -> Result<Vec<PppFloatEpoch>, SidereonStatus> {
    let raw_epochs = require_slice(epochs, epoch_count, fn_name, "epochs")?;
    validate_element_count::<PppFloatEpoch>(fn_name, "epoch_count", raw_epochs.len())?;
    let mut out = Vec::with_capacity(raw_epochs.len());
    for (epoch_idx, epoch) in raw_epochs.iter().enumerate() {
        let observations = require_slice(
            epoch.observations,
            epoch.observation_count,
            fn_name,
            &format!("epochs[{epoch_idx}].observations"),
        )?;
        validate_element_count::<PppFloatObservation>(
            fn_name,
            &format!("epochs[{epoch_idx}].observation_count"),
            observations.len(),
        )?;
        let mut core_observations = Vec::with_capacity(observations.len());
        for row in observations {
            core_observations.push(ppp_observation_from_c(fn_name, row)?);
        }
        out.push(PppFloatEpoch {
            epoch: CivilDateTime {
                year: epoch.civil.year,
                month: epoch.civil.month,
                day: epoch.civil.day,
                hour: epoch.civil.hour,
                minute: epoch.civil.minute,
                second: epoch.civil.second,
            },
            jd_whole: epoch.jd_whole,
            jd_fraction: epoch.jd_fraction,
            t_rx_j2000_s: epoch.t_rx_j2000_s,
            observations: core_observations,
        });
    }
    Ok(out)
}

pub(crate) unsafe fn ppp_float_state_from_c(
    fn_name: &str,
    state: &SidereonPppFloatState,
    epoch_count: usize,
) -> Result<PppFloatStateInner, SidereonStatus> {
    let clocks = require_slice(
        state.clocks_m,
        state.clock_count,
        fn_name,
        "initial_state.clocks_m",
    )?;
    validate_element_count::<f64>(fn_name, "initial_state.clock_count", clocks.len())?;
    if clocks.len() != epoch_count {
        set_last_error(format!(
            "{fn_name}: initial_state.clock_count must equal epoch_count"
        ));
        return Err(SidereonStatus::InvalidArgument);
    }
    let ambiguities_m = ppp_f64_map_from_c(
        fn_name,
        state.ambiguities_m,
        state.ambiguity_count,
        "initial_state.ambiguities_m",
    )?;
    Ok(PppFloatStateInner {
        position_m: state.position_m,
        clocks_m: clocks.to_vec(),
        ambiguities_m,
        ztd_m: state.ztd_m,
        tropo_gradient_north_m: state.tropo_gradient_north_m,
        tropo_gradient_east_m: state.tropo_gradient_east_m,
        residual_ionosphere_m: BTreeMap::new(),
    })
}

pub(crate) unsafe fn ppp_float_config_from_c(
    fn_name: &str,
    config: &SidereonPppFloatConfig,
) -> Result<PppFloatSolveConfigInner, SidereonStatus> {
    reject_unused_ztd_tolerance(fn_name, &config.tropo, &config.options)?;
    Ok(PppFloatSolveConfigInner::new(
        ppp_weights_from_c(&config.weights),
        ppp_tropo_from_c(fn_name, &config.tropo)?,
        ppp_range_corrections_from_c(fn_name, &config.corrections)?,
        ppp_float_options_from_c(&config.options),
        config
            .has_elevation_cutoff_deg
            .then_some(config.elevation_cutoff_deg),
        config.residual_screen,
        false,
    ))
}

pub(crate) fn map_ppp_float_core_error(
    fn_name: &str,
    error: &sidereon_core::precise_positioning::FloatSolveError,
) -> SidereonStatus {
    crate::engine_error::record_engine_error(
        SidereonEngineErrorFamily::Facade,
        fn_name,
        crate::engine_error::facade_error_value(&sidereon::Error::PppFloat(error.clone())),
    );
    set_last_error(format!("{fn_name}: {error}"));
    ppp_float_status(error)
}

fn map_ppp_facade_error(fn_name: &str, error: &sidereon::Error, message: String) -> SidereonStatus {
    crate::engine_error::record_engine_error(
        SidereonEngineErrorFamily::Facade,
        fn_name,
        crate::engine_error::facade_error_value(error),
    );
    set_last_error(message);
    match error {
        sidereon::Error::PppFloat(inner) => ppp_float_status(inner),
        sidereon::Error::PppFixed(inner) => ppp_fixed_status(inner),
        _ => status_or_ut1(error, SidereonStatus::Solve),
    }
}

/// The status of a failed PPP solve: a refused input, UT1 outside its table, or a solve
/// that did not succeed. Every PPP function takes it from here.
pub(crate) fn ppp_float_status(
    error: &sidereon_core::precise_positioning::FloatSolveError,
) -> SidereonStatus {
    use sidereon_core::precise_positioning::FloatSolveError as Error;
    match error {
        Error::InvalidClockCount { .. }
        | Error::InvalidSolveOption { .. }
        | Error::InvalidInput { .. } => SidereonStatus::InvalidArgument,
        Error::Ut1OutsideCoverage(_) => SidereonStatus::Ut1OutsideCoverage,
        _ => SidereonStatus::Solve,
    }
}

fn ppp_fixed_status(error: &sidereon_core::precise_positioning::FixedSolveError) -> SidereonStatus {
    match error {
        sidereon_core::precise_positioning::FixedSolveError::Float(inner) => {
            ppp_float_status(inner)
        }
        sidereon_core::precise_positioning::FixedSolveError::MissingWavelength(_)
        | sidereon_core::precise_positioning::FixedSolveError::MissingOffset(_) => {
            SidereonStatus::InvalidArgument
        }
        _ => SidereonStatus::Solve,
    }
}

fn ppp_auto_init_status(
    error: &sidereon_core::precise_positioning::PppAutoInitError,
) -> SidereonStatus {
    use sidereon_core::positioning::SppError;
    use sidereon_core::precise_positioning::PppAutoInitError as Error;
    match error {
        Error::Float(inner) => ppp_float_status(inner),
        Error::Fixed(inner) => ppp_fixed_status(inner),
        Error::EmptyEpochs => SidereonStatus::InvalidArgument,
        Error::CodeSeedFailed { source, .. } => match source {
            SppError::InvalidInput { .. } | SppError::DuplicateObservation { .. } => {
                SidereonStatus::InvalidArgument
            }
            SppError::Ut1OutsideCoverage(_) => SidereonStatus::Ut1OutsideCoverage,
            _ => SidereonStatus::Solve,
        },
    }
}

fn map_ppp_fixed_core_error(
    fn_name: &str,
    error: &sidereon_core::precise_positioning::FixedSolveError,
) -> SidereonStatus {
    crate::engine_error::record_engine_error(
        SidereonEngineErrorFamily::Facade,
        fn_name,
        crate::engine_error::facade_error_value(&sidereon::Error::PppFixed(error.clone())),
    );
    set_last_error(format!("{fn_name}: {error}"));
    ppp_fixed_status(error)
}

/// The tables of a lookup, none for NULL.
pub(crate) unsafe fn correction_tables(
    lookup: *const SidereonPppCorrectionLookup,
) -> sidereon_core::precise_positioning::PppCorrectionLookup {
    lookup
        .as_ref()
        .map_or_else(Default::default, |lookup| lookup.inner.clone())
}

unsafe fn ppp_fixed_config_from_c(
    fn_name: &str,
    config: &SidereonPppFixedConfig,
) -> Result<PppFixedSolveConfigInner, SidereonStatus> {
    reject_unused_ztd_tolerance(fn_name, &config.tropo, &config.options)?;
    let wavelengths_m = ppp_f64_map_from_c(
        fn_name,
        config.ambiguity.wavelengths_m,
        config.ambiguity.wavelength_count,
        "ambiguity.wavelengths_m",
    )?;
    let offsets_m = ppp_f64_map_from_c(
        fn_name,
        config.ambiguity.offsets_m,
        config.ambiguity.offset_count,
        "ambiguity.offsets_m",
    )?;
    let mut ambiguity = PppFixedAmbiguityOptionsInner::new(config.ambiguity.ratio_threshold);
    ambiguity.wavelengths_m = wavelengths_m;
    ambiguity.offsets_m = offsets_m;
    ambiguity.ratio_threshold = config.ambiguity.ratio_threshold;
    Ok(PppFixedSolveConfigInner::new(
        ppp_weights_from_c(&config.weights),
        ppp_tropo_from_c(fn_name, &config.tropo)?,
        ppp_range_corrections_from_c(fn_name, &config.corrections)?,
        ppp_float_options_from_c(&config.options),
        config
            .has_elevation_cutoff_deg
            .then_some(config.elevation_cutoff_deg),
        ambiguity,
        false,
    ))
}

#[allow(clippy::type_complexity)]
unsafe fn run_moving_baseline(
    config: &SidereonMovingBaselineConfig,
) -> Result<Vec<MovingBaselineEpochSolution>, SidereonStatus> {
    let fn_name = "sidereon_solve_moving_baseline";
    let raw_epochs = require_slice(config.epochs, config.epoch_count, fn_name, "epochs")?;
    validate_element_count::<MovingBaselineEpoch>(fn_name, "epoch_count", raw_epochs.len())?;

    // Owned per-epoch storage, built fully before any MovingBaselineEpoch borrows
    // into it. The borrows below are valid for the duration of the solve.
    let mut bases: Vec<[f64; 3]> = Vec::with_capacity(raw_epochs.len());
    let mut obs_epochs: Vec<RtkEpoch> = Vec::with_capacity(raw_epochs.len());
    let mut ids_per: Vec<Vec<String>> = Vec::with_capacity(raw_epochs.len());
    let mut sats_per: Vec<BTreeMap<String, String>> = Vec::with_capacity(raw_epochs.len());
    let mut wavelengths_per: Vec<BTreeMap<String, f64>> = Vec::with_capacity(raw_epochs.len());
    let mut offsets_per: Vec<BTreeMap<String, f64>> = Vec::with_capacity(raw_epochs.len());
    let mut float_only_per: Vec<Vec<String>> = Vec::with_capacity(raw_epochs.len());

    for epoch in raw_epochs {
        bases.push(epoch.base_position_m);
        let mut single = rtk_epochs_from_c(fn_name, &epoch.epoch, 1)?;
        let observation = single.pop().ok_or_else(|| {
            set_last_error(format!("{fn_name}: epoch produced no observation"));
            SidereonStatus::InvalidArgument
        })?;
        obs_epochs.push(observation);
        ids_per.push(rtk_id_list_from_c(
            fn_name,
            epoch.ambiguity_ids,
            epoch.ambiguity_id_count,
            "ambiguity_ids",
        )?);
        sats_per.push(rtk_ambiguity_satellite_map_from_c(
            fn_name,
            epoch.ambiguity_satellites,
            epoch.ambiguity_satellite_count,
        )?);
        wavelengths_per.push(rtk_f64_map_from_c(
            fn_name,
            epoch.wavelengths_m,
            epoch.wavelength_count,
            "wavelengths_m",
        )?);
        offsets_per.push(rtk_f64_map_from_c(
            fn_name,
            epoch.offsets_m,
            epoch.offset_count,
            "offsets_m",
        )?);
        float_only_per.push(rtk_float_only_systems_from_c(
            fn_name,
            epoch.float_only_systems,
            epoch.float_only_system_count,
        )?);
    }

    let mb_epochs: Vec<MovingBaselineEpoch> = (0..raw_epochs.len())
        .map(|idx| MovingBaselineEpoch {
            base_position_m: bases[idx],
            epoch: &obs_epochs[idx],
            ambiguities: AmbiguitySet {
                ids: &ids_per[idx],
                satellites: &sats_per[idx],
                scale: AmbiguityScale {
                    wavelengths_m: &wavelengths_per[idx],
                    offsets_m: &offsets_per[idx],
                },
                float_only_systems: &float_only_per[idx],
            },
        })
        .collect();

    let model = rtk_model_from_c(fn_name, &config.model)?;
    let receiver_antenna = rtk_receiver_antenna_from_c(fn_name, config.receiver_antenna)?;
    let opts = MovingBaselineOpts {
        model,
        float: rtk_float_options_from_c(&config.float_options),
        fixed: rtk_fixed_options_from_c(&config.fixed_options),
        initial_baseline_m: config.initial_baseline_m,
        warm_start: config.warm_start,
    };

    solve_moving_baseline(&mb_epochs, opts, receiver_antenna.as_ref()).map_err(|err| {
        set_last_error(format!("{fn_name}: {err}"));
        SidereonStatus::Solve
    })
}

/// Refuse the options of the seed solve beside an explicit seed, with which no
/// seed solve runs.
fn reject_seed_options_beside_guess(
    fn_name: &str,
    options: &SidereonPppAutoInitOptions,
) -> Result<(), SidereonStatus> {
    let default = PppAutoInitOptions::default();
    reject_unused(
        fn_name,
        "has_initial_guess false",
        &[
            (
                "spp_initial_guess",
                options.has_initial_guess && options.spp_initial_guess != default.spp_initial_guess,
            ),
            (
                "spp_troposphere",
                options.has_initial_guess && options.spp_troposphere && !default.spp_troposphere,
            ),
        ],
    )
}

/// The auto-init options of a solve.
fn checked_ppp_auto_init_options_from_c(
    fn_name: &str,
    options: &SidereonPppAutoInitOptions,
) -> Result<PppAutoInitOptions, SidereonStatus> {
    reject_seed_options_beside_guess(fn_name, options)?;
    Ok(ppp_auto_init_options_from_c(options))
}

/// Refuse a tolerance of the zenith delay where the solve does not estimate it.
fn reject_unused_ztd_tolerance(
    fn_name: &str,
    tropo: &SidereonPppTroposphereOptions,
    options: &SidereonPppFloatOptions,
) -> Result<(), SidereonStatus> {
    let default = PppFloatSolveOptions::default().ztd_tolerance_m;
    reject_unused(
        fn_name,
        "tropo.estimate_ztd",
        &[(
            "options.ztd_tolerance_m",
            !(tropo.enabled && tropo.estimate_ztd) && is_stated(options.ztd_tolerance_m, default),
        )],
    )
}

fn ppp_auto_init_options_from_c(options: &SidereonPppAutoInitOptions) -> PppAutoInitOptions {
    let mut o = PppAutoInitOptions::default();
    o.initial_guess = options.has_initial_guess.then_some(PppInitialGuess {
        position_m: options.initial_guess_position_m,
        clock_m: options.initial_guess_clock_m,
    });
    o.spp_initial_guess = options.spp_initial_guess;
    o.spp_troposphere = options.spp_troposphere;
    o.spp_met = SurfaceMet {
        pressure_hpa: options.spp_pressure_hpa,
        temperature_k: options.spp_temperature_k,
        relative_humidity: options.spp_relative_humidity,
    };
    o
}

pub(crate) unsafe fn ppp_auto_init_options_v2_from_c(
    fn_name: &str,
    options: *const SidereonPppAutoInitOptionsV2,
) -> Result<PppAutoInitOptions, SidereonStatus> {
    let Some(options) = options.as_ref() else {
        return Ok(PppAutoInitOptions::default());
    };
    if options.struct_size as usize != std::mem::size_of::<SidereonPppAutoInitOptionsV2>()
        || options.abi_version != SIDEREON_PPP_AUTO_INIT_OPTIONS_V2_ABI_VERSION
    {
        return Err(extra_invalid_arg(
            fn_name,
            format!(
                "unsupported options struct_size {} or abi_version {}",
                options.struct_size, options.abi_version
            ),
        ));
    }
    let mut out = checked_ppp_auto_init_options_from_c(fn_name, &options.base)?;
    out.follow_ppp_troposphere = options.follow_ppp_troposphere;
    out.spp_policy = solve_policy_from_c(fn_name, &options.spp_policy)?;
    reject_unused(
        fn_name,
        "has_initial_guess false",
        &[(
            "spp_policy",
            options.base.has_initial_guess
                && crate::spp::stated_solve_policy(fn_name, &options.spp_policy)?.is_some(),
        )],
    )?;
    Ok(out)
}

unsafe fn ppp_write_equal<T: PartialEq>(
    fn_name: &str,
    left: T,
    right: T,
    out_equal: *mut bool,
) -> SidereonStatus {
    let out = c_try!(require_out(out_equal, fn_name, "out_equal"));
    *out = left == right;
    SidereonStatus::Ok
}

unsafe fn ppp_reject_equal_overlap<L, R>(
    fn_name: &str,
    left: *const L,
    right: *const R,
    out_equal: *mut bool,
) -> Result<(), SidereonStatus> {
    reject_output_overlaps_handle(fn_name, out_equal, "out_equal", left, "left")?;
    reject_output_overlaps_handle(fn_name, out_equal, "out_equal", right, "right")?;
    Ok(())
}

/// Compare two PPP auto-init option values by their complete core value.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_auto_init_options_equal(
    left: *const SidereonPppAutoInitOptions,
    right: *const SidereonPppAutoInitOptions,
    out_equal: *mut bool,
) -> SidereonStatus {
    const FN: &str = "sidereon_ppp_auto_init_options_equal";
    clear_outputs!([out_equal], [left, right]);
    ffi_boundary(FN, SidereonStatus::Panic, || {
        c_try!(ppp_reject_equal_overlap(FN, left, right, out_equal));
        let left = c_try!(require_ref(left, FN, "left"));
        let right = c_try!(require_ref(right, FN, "right"));
        ppp_write_equal(
            FN,
            ppp_auto_init_options_from_c(left),
            ppp_auto_init_options_from_c(right),
            out_equal,
        )
    })
}

/// Compare two PPP observations by complete core value, including signal codes.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_observation_equal(
    left: *const SidereonPppObservation,
    right: *const SidereonPppObservation,
    out_equal: *mut bool,
) -> SidereonStatus {
    const FN: &str = "sidereon_ppp_observation_equal";
    clear_outputs!([out_equal], [left, right]);
    ffi_boundary(FN, SidereonStatus::Panic, || {
        c_try!(ppp_reject_equal_overlap(FN, left, right, out_equal));
        let left = c_try!(require_ref(left, FN, "left"));
        let right = c_try!(require_ref(right, FN, "right"));
        ppp_write_equal(
            FN,
            c_try!(ppp_observation_from_c(FN, left)),
            c_try!(ppp_observation_from_c(FN, right)),
            out_equal,
        )
    })
}

/// Compare two PPP epochs by complete core value and pointed-to observations.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_epoch_equal(
    left: *const SidereonPppEpoch,
    right: *const SidereonPppEpoch,
    out_equal: *mut bool,
) -> SidereonStatus {
    const FN: &str = "sidereon_ppp_epoch_equal";
    let status = ffi_boundary(FN, SidereonStatus::Panic, || {
        c_try!(ppp_reject_equal_overlap(FN, left, right, out_equal));
        let left = c_try!(require_ref(left, FN, "left"));
        let right = c_try!(require_ref(right, FN, "right"));
        let left = c_try!(ppp_epochs_from_c(FN, left, 1)).remove(0);
        let right = c_try!(ppp_epochs_from_c(FN, right, 1)).remove(0);
        ppp_write_equal(FN, left, right, out_equal)
    });
    if status != SidereonStatus::Ok {
        clear_outputs!([out_equal], [left, right]);
    }
    status
}

/// Compare PPP measurement weights by core value.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_measurement_weights_equal(
    left: *const SidereonPppMeasurementWeights,
    right: *const SidereonPppMeasurementWeights,
    out_equal: *mut bool,
) -> SidereonStatus {
    const FN: &str = "sidereon_ppp_measurement_weights_equal";
    clear_outputs!([out_equal], [left, right]);
    ffi_boundary(FN, SidereonStatus::Panic, || {
        c_try!(ppp_reject_equal_overlap(FN, left, right, out_equal));
        let left = c_try!(require_ref(left, FN, "left"));
        let right = c_try!(require_ref(right, FN, "right"));
        ppp_write_equal(
            FN,
            ppp_weights_from_c(left),
            ppp_weights_from_c(right),
            out_equal,
        )
    })
}

/// Compare PPP float solve options by core value.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_float_options_equal(
    left: *const SidereonPppFloatOptions,
    right: *const SidereonPppFloatOptions,
    out_equal: *mut bool,
) -> SidereonStatus {
    const FN: &str = "sidereon_ppp_float_options_equal";
    clear_outputs!([out_equal], [left, right]);
    ffi_boundary(FN, SidereonStatus::Panic, || {
        c_try!(ppp_reject_equal_overlap(FN, left, right, out_equal));
        let left = c_try!(require_ref(left, FN, "left"));
        let right = c_try!(require_ref(right, FN, "right"));
        ppp_write_equal(
            FN,
            ppp_float_options_from_c(left),
            ppp_float_options_from_c(right),
            out_equal,
        )
    })
}

/// Compare PPP troposphere options by core value after enum validation.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_troposphere_options_equal(
    left: *const SidereonPppTroposphereOptions,
    right: *const SidereonPppTroposphereOptions,
    out_equal: *mut bool,
) -> SidereonStatus {
    const FN: &str = "sidereon_ppp_troposphere_options_equal";
    clear_outputs!([out_equal], [left, right]);
    ffi_boundary(FN, SidereonStatus::Panic, || {
        c_try!(ppp_reject_equal_overlap(FN, left, right, out_equal));
        let left = c_try!(require_ref(left, FN, "left"));
        let right = c_try!(require_ref(right, FN, "right"));
        ppp_write_equal(
            FN,
            c_try!(ppp_tropo_from_c(FN, left)),
            c_try!(ppp_tropo_from_c(FN, right)),
            out_equal,
        )
    })
}

/// Compare PPP range-correction inputs by complete core value.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_range_corrections_equal(
    left: *const SidereonPppRangeCorrections,
    right: *const SidereonPppRangeCorrections,
    out_equal: *mut bool,
) -> SidereonStatus {
    const FN: &str = "sidereon_ppp_range_corrections_equal";
    clear_outputs!([out_equal], [left, right]);
    ffi_boundary(FN, SidereonStatus::Panic, || {
        c_try!(ppp_reject_equal_overlap(FN, left, right, out_equal));
        let left = c_try!(require_ref(left, FN, "left"));
        let right = c_try!(require_ref(right, FN, "right"));
        ppp_write_equal(
            FN,
            c_try!(ppp_range_corrections_from_c(FN, left)),
            c_try!(ppp_range_corrections_from_c(FN, right)),
            out_equal,
        )
    })
}

/// Compare additive PPP float solve configurations by complete core value.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_float_config_v2_equal(
    left: *const SidereonPppFloatConfigV2,
    right: *const SidereonPppFloatConfigV2,
    out_equal: *mut bool,
) -> SidereonStatus {
    const FN: &str = "sidereon_ppp_float_config_v2_equal";
    let status = ffi_boundary(FN, SidereonStatus::Panic, || {
        c_try!(ppp_reject_equal_overlap(FN, left, right, out_equal));
        let left = c_try!(require_ref(left, FN, "left"));
        let right = c_try!(require_ref(right, FN, "right"));
        let mut left_core = c_try!(ppp_float_config_from_c(FN, &left.legacy));
        let mut right_core = c_try!(ppp_float_config_from_c(FN, &right.legacy));
        left_core.estimate_residual_ionosphere = left.estimate_residual_ionosphere;
        right_core.estimate_residual_ionosphere = right.estimate_residual_ionosphere;
        ppp_write_equal(FN, left_core, right_core, out_equal)
    });
    if status != SidereonStatus::Ok {
        clear_outputs!([out_equal], [left, right]);
    }
    status
}

/// Compare fixed ambiguity options by complete pointed-to map content.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_fixed_ambiguity_options_equal(
    left: *const SidereonPppFixedAmbiguityOptions,
    right: *const SidereonPppFixedAmbiguityOptions,
    out_equal: *mut bool,
) -> SidereonStatus {
    const FN: &str = "sidereon_ppp_fixed_ambiguity_options_equal";
    clear_outputs!([out_equal], [left, right]);
    ffi_boundary(FN, SidereonStatus::Panic, || {
        c_try!(ppp_reject_equal_overlap(FN, left, right, out_equal));
        let left = c_try!(require_ref(left, FN, "left"));
        let right = c_try!(require_ref(right, FN, "right"));
        let convert = |value: &SidereonPppFixedAmbiguityOptions| {
            let mut core = PppFixedAmbiguityOptionsInner::new(value.ratio_threshold);
            core.wavelengths_m = ppp_f64_map_from_c(
                FN,
                value.wavelengths_m,
                value.wavelength_count,
                "wavelengths_m",
            )?;
            core.offsets_m =
                ppp_f64_map_from_c(FN, value.offsets_m, value.offset_count, "offsets_m")?;
            Ok::<_, SidereonStatus>(core)
        };
        ppp_write_equal(FN, c_try!(convert(left)), c_try!(convert(right)), out_equal)
    })
}

/// Compare additive PPP fixed solve configurations by complete core value.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_fixed_config_v2_equal(
    left: *const SidereonPppFixedConfigV2,
    right: *const SidereonPppFixedConfigV2,
    out_equal: *mut bool,
) -> SidereonStatus {
    const FN: &str = "sidereon_ppp_fixed_config_v2_equal";
    let status = ffi_boundary(FN, SidereonStatus::Panic, || {
        c_try!(ppp_reject_equal_overlap(FN, left, right, out_equal));
        let left = c_try!(require_ref(left, FN, "left"));
        let right = c_try!(require_ref(right, FN, "right"));
        let mut left_core = c_try!(ppp_fixed_config_from_c(FN, &left.legacy));
        let mut right_core = c_try!(ppp_fixed_config_from_c(FN, &right.legacy));
        left_core.estimate_residual_ionosphere = left.estimate_residual_ionosphere;
        right_core.estimate_residual_ionosphere = right.estimate_residual_ionosphere;
        ppp_write_equal(FN, left_core, right_core, out_equal)
    });
    if status != SidereonStatus::Ok {
        clear_outputs!([out_equal], [left, right]);
    }
    status
}

fn map_rtk_arc_error(
    fn_name: &str,
    err: &sidereon_core::rtk_filter::RtkArcError,
) -> SidereonStatus {
    use sidereon_core::rtk::DoubleDifferenceError;
    use sidereon_core::rtk_filter::RtkArcError;
    crate::engine_error::record_engine_error(
        SidereonEngineErrorFamily::Rtk,
        fn_name,
        crate::engine_error::rtk_arc_error_value(err),
    );
    set_last_error(format!("{fn_name}: {err}"));
    match err {
        RtkArcError::EmptyEpochs
        | RtkArcError::TooFewSatellites { .. }
        | RtkArcError::InvalidEpochTime { .. }
        | RtkArcError::MissingPosition { .. }
        | RtkArcError::Reference(DoubleDifferenceError::DuplicateObservation(_)) => {
            SidereonStatus::InvalidArgument
        }
        RtkArcError::Reference { .. }
        | RtkArcError::FilterState { .. }
        | RtkArcError::Update { .. }
        | RtkArcError::CycleSlipPrep { .. }
        | RtkArcError::CodeSmoothing { .. }
        | RtkArcError::ElevationMask { .. } => SidereonStatus::Solve,
    }
}

unsafe fn rtk_arc_epochs_from_c(
    fn_name: &str,
    epochs: *const SidereonRtkArcEpoch,
    epoch_count: usize,
    read_lli: bool,
) -> Result<Vec<RtkArcEpoch>, SidereonStatus> {
    let raw_epochs = require_slice(epochs, epoch_count, fn_name, "epochs")?;
    validate_element_count::<RtkArcEpoch>(fn_name, "epoch_count", raw_epochs.len())?;
    let mut out = Vec::with_capacity(raw_epochs.len());
    for (idx, epoch) in raw_epochs.iter().enumerate() {
        let base = rtk_arc_observations_from_c(
            fn_name,
            epoch.base,
            epoch.base_count,
            &format!("epochs[{idx}].base"),
            read_lli,
        )?;
        let rover = rtk_arc_observations_from_c(
            fn_name,
            epoch.rover,
            epoch.rover_count,
            &format!("epochs[{idx}].rover"),
            read_lli,
        )?;
        let satellite_positions_m = rtk_arc_positions_from_c(
            fn_name,
            epoch.satellite_positions,
            epoch.satellite_position_count,
            &format!("epochs[{idx}].satellite_positions"),
        )?;
        let base_satellite_positions_m = rtk_receiver_positions_from_c(
            fn_name,
            epoch.base_satellite_positions,
            epoch.base_satellite_position_count,
            &format!("epochs[{idx}].base_satellite_positions"),
        )?;
        let rover_satellite_positions_m = rtk_receiver_positions_from_c(
            fn_name,
            epoch.rover_satellite_positions,
            epoch.rover_satellite_position_count,
            &format!("epochs[{idx}].rover_satellite_positions"),
        )?;
        out.push(RtkArcEpoch {
            base,
            rover,
            satellite_positions_m,
            base_satellite_positions_m,
            rover_satellite_positions_m,
            velocity_mps: epoch.has_velocity_mps.then_some(epoch.velocity_mps),
            prediction_time_s: epoch.has_prediction_time.then_some(epoch.prediction_time_s),
            prediction_epoch: None,
        });
    }
    Ok(out)
}

unsafe fn rtk_arc_epochs_v2_from_c(
    fn_name: &str,
    epochs: *const SidereonRtkArcEpochV2,
    epoch_count: usize,
    read_lli: bool,
) -> Result<Vec<RtkArcEpoch>, SidereonStatus> {
    let raw_epochs = require_slice(epochs, epoch_count, fn_name, "epochs")?;
    validate_element_count::<SidereonRtkArcEpochV2>(fn_name, "epoch_count", raw_epochs.len())?;
    let mut converted = Vec::with_capacity(raw_epochs.len());
    for (index, epoch) in raw_epochs.iter().enumerate() {
        let mut core_epoch = rtk_arc_epochs_from_c(fn_name, &epoch.legacy, 1, read_lli)?
            .pop()
            .ok_or_else(|| {
                set_last_error(format!("{fn_name}: missing converted epoch {index}"));
                SidereonStatus::InvalidArgument
            })?;
        core_epoch.prediction_epoch = if epoch.has_prediction_epoch {
            Some(
                require_ref(
                    epoch.prediction_epoch,
                    fn_name,
                    &format!("epochs[{index}].prediction_epoch"),
                )?
                .inner,
            )
        } else {
            None
        };
        converted.push(core_epoch);
    }
    Ok(converted)
}

pub(crate) fn rtk_static_arc_config_from_c(
    fn_name: &str,
    config: &SidereonRtkStaticArcConfig,
) -> Result<RtkStaticArcConfig, SidereonStatus> {
    reject_filter_options_in_static_rtk(
        fn_name,
        config.arc.baseline_prior_sigma_m,
        config.arc.ambiguity_prior_sigma_m,
        &config.arc.update_options,
    )?;
    reject_unused_partial_ambiguities(fn_name, &config.fixed_options)?;
    let arc = unsafe { rtk_arc_config_from_c(fn_name, &config.arc)? };
    let opts = ValidatedFixedSolveOpts {
        float: rtk_float_options_from_c(&config.float_options),
        fixed: rtk_fixed_options_from_c(&config.fixed_options),
        residual: rtk_residual_options_from_c(&config.residual_options),
    };
    Ok(RtkStaticArcConfig::new(arc, opts))
}

fn map_rtk_static_arc_error(fn_name: &str, err: &RtkStaticArcError) -> SidereonStatus {
    use sidereon_core::rtk::DoubleDifferenceError;
    crate::engine_error::record_engine_error(
        SidereonEngineErrorFamily::Rtk,
        fn_name,
        crate::engine_error::rtk_static_arc_error_value(err),
    );
    set_last_error(format!("{fn_name}: {err}"));
    match err {
        RtkStaticArcError::Arc(RtkArcError::EmptyEpochs)
        | RtkStaticArcError::Arc(RtkArcError::TooFewSatellites { .. })
        | RtkStaticArcError::Arc(RtkArcError::InvalidEpochTime { .. })
        | RtkStaticArcError::Arc(RtkArcError::MissingPosition { .. })
        | RtkStaticArcError::Arc(RtkArcError::Reference(
            DoubleDifferenceError::DuplicateObservation(_),
        )) => SidereonStatus::InvalidArgument,
        _ => SidereonStatus::Solve,
    }
}

/// The policy of one batch row: the one stated in the row, else that of the
/// batch. Two that differ cannot both apply.
fn batch_row_policy(
    fn_name: &str,
    row_fn: &str,
    batch: &SidereonSppSolvePolicy,
    row: &SidereonSppSolvePolicy,
) -> Result<SolvePolicy, SidereonStatus> {
    let common = solve_policy_from_c(fn_name, batch)?;
    let Some(stated) = crate::spp::stated_solve_policy(row_fn, row)? else {
        return Ok(common);
    };
    if stated != common && crate::spp::stated_solve_policy(fn_name, batch)?.is_some() {
        return Err(extra_invalid_arg(
            row_fn,
            "the row and the batch state different policies",
        ));
    }
    Ok(stated)
}

/// Shared implementation of the serial and parallel batch SPP solves. Builds one
/// SolveInputs per V2 input row (its own corrections, robust config, BeiDou
/// Klobuchar, GLONASS channels and stated policy) and applies the batch-level
/// `with_geodetic`, and `policy` to the rows that state none.
#[allow(clippy::too_many_arguments)]
unsafe fn solve_spp_batch_impl(
    fn_name: &str,
    sp3: *const SidereonSp3,
    inputs: *const SidereonSppInputsV2,
    input_count: usize,
    with_geodetic: bool,
    policy: *const SidereonSppSolvePolicy,
    out_batch: *mut *mut SidereonSppBatch,
    parallel: bool,
) -> SidereonStatus {
    let out_batch = c_try!(require_out(out_batch, fn_name, "out_batch"));
    c_try!(reject_output_overlaps_handle(
        fn_name,
        out_batch,
        "out_batch",
        sp3,
        "sp3"
    ));
    let input_result = (|| {
        let sp3 = require_ref(sp3, fn_name, "sp3")?;
        let policy = require_ref(policy, fn_name, "policy")?;
        solve_policy_from_c(fn_name, policy)?;
        let rows = require_slice(inputs, input_count, fn_name, "inputs")?;
        let mut epochs = Vec::with_capacity(rows.len());
        let mut row_policies = Vec::with_capacity(rows.len());
        for (index, row) in rows.iter().enumerate() {
            let row_fn = format!("{fn_name} epoch {index}");
            row_policies.push(batch_row_policy(fn_name, &row_fn, policy, &row.policy)?);
            let glonass = glonass_channels_from_c(&row_fn, row)?;
            let solve_inputs = build_spp_solve_inputs(
                &row_fn,
                &row.base,
                beidou_klobuchar_from_c(row),
                robust_config_from_c(row),
                glonass,
            )?;
            epochs.push(solve_inputs);
        }
        Ok((sp3, row_policies, epochs))
    })();
    *out_batch = ptr::null_mut();
    let (sp3, row_policies, epochs) = c_try!(input_result);
    let mut results = Vec::with_capacity(epochs.len());
    // The engine takes one policy, so rows in succession with the same one go together.
    for rows in row_policies.chunk_by(|a, b| a == b) {
        let rows_end = results.len() + rows.len();
        let epochs = &epochs[results.len()..rows_end];
        results.extend(if parallel {
            sidereon::solve_spp_batch(&sp3.inner, epochs, with_geodetic, rows[0])
        } else {
            sidereon::solve_spp_batch_serial(&sp3.inner, epochs, with_geodetic, rows[0])
        });
    }
    let inner = results
        .into_iter()
        .enumerate()
        .map(|(index, r)| {
            let row_fn = format!("{fn_name} epoch {index}");
            r.map_err(|err| crate::spp::spp_batch_row_error_from_facade(&row_fn, err))
        })
        .collect();
    write_boxed_handle(out_batch, SidereonSppBatch { inner });
    SidereonStatus::Ok
}

#[allow(clippy::too_many_arguments)]
pub(crate) unsafe fn solve_spp_batch_v3_impl(
    fn_name: &str,
    source: SourceArg,
    inputs: *const SidereonSppInputsV3,
    input_count: usize,
    with_geodetic: bool,
    policy: *const SidereonSppSolvePolicy,
    nequick_g_arithmetic: u32,
    out_batch: *mut *mut SidereonSppBatch,
    parallel: bool,
) -> SidereonStatus {
    let out_batch = c_try!(require_out(out_batch, fn_name, "out_batch"));
    c_try!(source.reject_output(fn_name, out_batch, "out_batch"));
    let input_result = (|| {
        let source = source.open(fn_name)?;
        let policy = require_ref(policy, fn_name, "policy")?;
        let arithmetic = nequick_g_arithmetic_from_c(fn_name, nequick_g_arithmetic)?;
        solve_policy_from_c(fn_name, policy)?;
        let rows = require_slice(inputs, input_count, fn_name, "inputs")?;
        let mut epochs = Vec::with_capacity(rows.len());
        let mut row_policies = Vec::with_capacity(rows.len());
        for (index, row) in rows.iter().enumerate() {
            let row_fn = format!("{fn_name} epoch {index}");
            row_policies.push(batch_row_policy(
                fn_name,
                &row_fn,
                policy,
                &row.base.policy,
            )?);
            epochs.push(crate::spp::build_spp_solve_inputs_v3(&row_fn, row)?);
        }
        crate::spp::reject_unused_nequick_g_arithmetic(
            fn_name,
            arithmetic,
            source.ephemeris(),
            &epochs,
        )?;
        Ok((source, arithmetic, row_policies, epochs))
    })();
    *out_batch = ptr::null_mut();
    let (source, arithmetic, row_policies, epochs) = c_try!(input_result);
    if parallel && !source.is_shared() {
        return extra_invalid_arg(
            fn_name,
            "a source of functions is called on one thread and has no parallel solve",
        );
    }
    let results = c_try!(source.run(fn_name, |any| {
        let mut results = Vec::with_capacity(epochs.len());
        // The engine takes one policy, so rows in succession with the same one go together.
        for rows in row_policies.chunk_by(|a, b| a == b) {
            let rows_end = results.len() + rows.len();
            let epochs = &epochs[results.len()..rows_end];
            let shared = parallel.then(|| {
                any.with_shared(|shared| {
                    sidereon::solve_spp_batch(
                        &NequickGArithmeticSource::new(shared, arithmetic),
                        epochs,
                        with_geodetic,
                        rows[0],
                    )
                })
            });
            results.extend(shared.flatten().unwrap_or_else(|| {
                sidereon::solve_spp_batch_serial(
                    &NequickGArithmeticSource::new(any.ephemeris(), arithmetic),
                    epochs,
                    with_geodetic,
                    rows[0],
                )
            }));
        }
        results
    }));
    let inner = results
        .into_iter()
        .enumerate()
        .map(|(index, r)| {
            let row_fn = format!("{fn_name} epoch {index}");
            r.map_err(|err| crate::spp::spp_batch_row_error_from_facade(&row_fn, err))
        })
        .collect();
    write_boxed_handle(out_batch, SidereonSppBatch { inner });
    SidereonStatus::Ok
}

fn trls_backend_from_c(
    fn_name: &str,
    arg_name: &str,
    backend: u32,
) -> Result<SidereonTrlsBackend, SidereonStatus> {
    match backend {
        value if value == SidereonTrlsBackend::Native as u32 => Ok(SidereonTrlsBackend::Native),
        value if value == SidereonTrlsBackend::HostLapack as u32 => {
            Ok(SidereonTrlsBackend::HostLapack)
        }
        _ => {
            set_last_error(format!("{fn_name}: invalid {arg_name} TRLS backend"));
            Err(SidereonStatus::InvalidArgument)
        }
    }
}

/// Map a TRLS solver error to a status code. Shape/configuration errors report
/// SIDEREON_STATUS_INVALID_ARGUMENT; runtime numeric failures (non-finite
/// initial residual, SVD backend failure) report SIDEREON_STATUS_SOLVE.
fn map_trls_error(fn_name: &str, err: TrfError) -> SidereonStatus {
    crate::engine_error::record_engine_error(
        SidereonEngineErrorFamily::Trls,
        fn_name,
        crate::engine_error::trls_error_value(&err),
    );
    set_last_error(format!("{fn_name}: {err}"));
    match err {
        TrfError::NonFiniteInitialResidual
        | TrfError::InvalidSvdOutput(_)
        | TrfError::Backend(_) => SidereonStatus::Solve,
        TrfError::EmptyResidual
        | TrfError::EmptyParameters
        | TrfError::NonFiniteParameters
        | TrfError::InsufficientRows { .. }
        | TrfError::SizeOverflow { .. }
        | TrfError::DegreeOverflow { .. }
        | TrfError::InvalidMaxNfev
        | TrfError::InvalidFScale { .. }
        | TrfError::InvalidXScaleLength { .. }
        | TrfError::InvalidXScaleValue { .. }
        | TrfError::InvalidJacobianLength { .. }
        | TrfError::InvalidResidualLength { .. }
        | TrfError::InvalidSliceLength { .. } => SidereonStatus::InvalidArgument,
    }
}

unsafe fn data_problem_from_c(
    fn_name: &str,
    problem: *const SidereonDataProblem,
) -> Result<DataProblem, SidereonStatus> {
    let problem = require_ref(problem, fn_name, "problem")?;

    let kind = match trls_kind_from_c(fn_name, "kind", problem.kind)? {
        SidereonTrlsKind::Linear => {
            let a = require_slice(problem.a, problem.a_len, fn_name, "a")?;
            let b = require_slice(problem.b, problem.b_len, fn_name, "b")?;
            BuiltinResidual::Linear {
                a: a.to_vec(),
                b: b.to_vec(),
                m: problem.m,
                n: problem.n,
            }
        }
        SidereonTrlsKind::Polynomial => {
            let t = require_slice(problem.t, problem.t_len, fn_name, "t")?;
            let y = require_slice(problem.y, problem.y_len, fn_name, "y")?;
            BuiltinResidual::Polynomial {
                degree: problem.degree,
                t: t.to_vec(),
                y: y.to_vec(),
            }
        }
        SidereonTrlsKind::Exponential => {
            let t = require_slice(problem.t, problem.t_len, fn_name, "t")?;
            let y = require_slice(problem.y, problem.y_len, fn_name, "y")?;
            BuiltinResidual::Exponential {
                t: t.to_vec(),
                y: y.to_vec(),
            }
        }
    };

    let x0 = require_slice(problem.x0, problem.x0_len, fn_name, "x0")?.to_vec();
    let x_scale = match trls_xscale_from_c(fn_name, "x_scale_mode", problem.x_scale_mode)? {
        SidereonTrlsXScale::Unit => XScale::Unit,
        SidereonTrlsXScale::Jac => XScale::Jac,
        SidereonTrlsXScale::Values => {
            let values = require_slice(
                problem.x_scale_values,
                problem.x_scale_values_len,
                fn_name,
                "x_scale_values",
            )?;
            XScale::Values(values.to_vec())
        }
    };
    let max_nfev = if problem.max_nfev < 0 {
        None
    } else {
        Some(problem.max_nfev as usize)
    };

    Ok(DataProblem {
        kind,
        x0,
        loss: {
            let loss = trls_loss_from_c(fn_name, "loss", problem.loss)?;
            if problem.loss == SidereonTrlsLoss::Linear as u32 {
                reject_unused(
                    fn_name,
                    "a loss other than linear",
                    &[("f_scale", is_stated(problem.f_scale, 1.0))],
                )?;
            }
            loss
        },
        f_scale: problem.f_scale,
        x_scale,
        max_nfev,
        ftol: problem.ftol,
        xtol: problem.xtol,
        gtol: problem.gtol,
    })
}

pub(crate) fn solve_policy_from_c(
    fn_name: &str,
    policy: &SidereonSppSolvePolicy,
) -> Result<SolvePolicy, SidereonStatus> {
    let validation = validation_options_from_c(policy.use_validation_options, &policy.validation);
    let coarse_search_seeds = if policy.coarse_search_enabled {
        validate_element_count::<[f64; 4]>(
            fn_name,
            "policy.coarse_search_seeds",
            policy.coarse_search_seeds,
        )?;
        Some(policy.coarse_search_seeds)
    } else {
        None
    };
    Ok(SolvePolicy::default()
        .with_validation(validation)
        .with_coarse_search_seeds(coarse_search_seeds))
}

pub(crate) unsafe fn rtk_epochs_from_c(
    fn_name: &str,
    epochs: *const SidereonRtkEpoch,
    epoch_count: usize,
) -> Result<Vec<RtkEpoch>, SidereonStatus> {
    let raw_epochs = require_slice(epochs, epoch_count, fn_name, "epochs")?;
    validate_element_count::<RtkEpoch>(fn_name, "epoch_count", raw_epochs.len())?;
    let mut out = Vec::with_capacity(raw_epochs.len());
    for (epoch_idx, epoch) in raw_epochs.iter().enumerate() {
        let references = require_slice(
            epoch.references,
            epoch.reference_count,
            fn_name,
            &format!("epochs[{epoch_idx}].references"),
        )?;
        let nonref = require_slice(
            epoch.nonref,
            epoch.nonref_count,
            fn_name,
            &format!("epochs[{epoch_idx}].nonref"),
        )?;
        validate_element_count::<SatMeas>(
            fn_name,
            &format!("epochs[{epoch_idx}].reference_count"),
            references.len(),
        )?;
        validate_element_count::<SatMeas>(
            fn_name,
            &format!("epochs[{epoch_idx}].nonref_count"),
            nonref.len(),
        )?;
        let mut core_references = Vec::with_capacity(references.len());
        for row in references {
            core_references.push(rtk_sat_measurement_from_c(fn_name, row)?);
        }
        let mut core_nonref = Vec::with_capacity(nonref.len());
        for row in nonref {
            core_nonref.push(rtk_sat_measurement_from_c(fn_name, row)?);
        }
        out.push(RtkEpoch {
            references: core_references,
            nonref: core_nonref,
            velocity_mps: epoch.has_velocity_mps.then_some(epoch.velocity_mps),
            dt_s: epoch.dt_s,
        });
    }
    Ok(out)
}

unsafe fn rtk_id_list_from_c(
    fn_name: &str,
    values: *const *const c_char,
    count: usize,
    arg_name: &str,
) -> Result<Vec<String>, SidereonStatus> {
    let raw_values = require_slice(values, count, fn_name, arg_name)?;
    validate_element_count::<String>(fn_name, arg_name, raw_values.len())?;
    raw_values
        .iter()
        .copied()
        .enumerate()
        .map(|(idx, value)| {
            parse_bounded_c_string(
                fn_name,
                &format!("{arg_name}[{idx}]"),
                value,
                MAX_RTK_ID_BYTES,
            )
        })
        .collect()
}

unsafe fn rtk_ambiguity_satellite_map_from_c(
    fn_name: &str,
    values: *const SidereonRtkAmbiguitySatellite,
    count: usize,
) -> Result<BTreeMap<String, String>, SidereonStatus> {
    let raw_values = require_slice(values, count, fn_name, "ambiguity_satellites")?;
    validate_element_count::<SidereonRtkAmbiguitySatellite>(
        fn_name,
        "ambiguity_satellite_count",
        raw_values.len(),
    )?;
    let mut out = BTreeMap::new();
    for (idx, value) in raw_values.iter().enumerate() {
        let id = parse_bounded_c_string(
            fn_name,
            &format!("ambiguity_satellites[{idx}].id"),
            value.id,
            MAX_RTK_ID_BYTES,
        )?;
        let sat = parse_satellite_token(fn_name, value.sat_id)?.to_string();
        insert_unique_string_key(fn_name, "ambiguity_satellites", idx, &mut out, id, sat)?;
    }
    Ok(out)
}

fn rtk_float_options_from_c(options: &SidereonRtkFloatOptions) -> FloatSolveOpts {
    FloatSolveOpts {
        position_tol_m: options.position_tol_m,
        ambiguity_tol_m: options.ambiguity_tol_m,
        max_iterations: options.max_iterations,
    }
}

fn rtk_fixed_options_from_c(options: &SidereonRtkFixedOptions) -> FixedSolveOpts {
    FixedSolveOpts {
        position_tol_m: options.position_tol_m,
        ambiguity_tol_m: options.ambiguity_tol_m,
        max_iterations: options.max_iterations,
        ratio_threshold: options.ratio_threshold,
        partial_ambiguity_resolution: options.partial_ambiguity_resolution,
        partial_min_ambiguities: options.partial_min_ambiguities,
    }
}

fn rtk_residual_options_from_c(
    options: &SidereonRtkResidualValidationOptions,
) -> ResidualValidationOpts {
    ResidualValidationOpts {
        threshold_sigma: options
            .threshold_sigma_enabled
            .then_some(options.threshold_sigma),
        max_exclusions: options.max_exclusions,
    }
}

unsafe fn ppp_observation_from_c(
    fn_name: &str,
    row: &SidereonPppObservation,
) -> Result<PppFloatObservation, SidereonStatus> {
    let sat = parse_satellite_token(fn_name, row.sat_id)?;
    let satellite_id = sat.to_string();
    let ambiguity_id =
        parse_bounded_c_string(fn_name, "ambiguity_id", row.ambiguity_id, MAX_PPP_ID_BYTES)?;
    Ok(PppFloatObservation {
        sat,
        satellite_id,
        ambiguity_id,
        code_m: row.code_m,
        phase_m: row.phase_m,
        freq1_hz: row.freq1_hz,
        freq2_hz: row.freq2_hz,
        glonass_channel: row.has_glonass_channel.then_some(row.glonass_channel),
        signals: ppp_observation_signals_from_c(fn_name, row)?,
    })
}

unsafe fn ppp_observation_signals_from_c(
    fn_name: &str,
    row: &SidereonPppObservation,
) -> Result<Option<sidereon_core::precise_positioning::FloatObservationSignals>, SidereonStatus> {
    let fields = [
        ("code1_signal", row.code1_signal),
        ("code2_signal", row.code2_signal),
        ("phase1_signal", row.phase1_signal),
        ("phase2_signal", row.phase2_signal),
    ];
    if fields.iter().all(|(_, ptr)| ptr.is_null()) {
        return Ok(None);
    }
    let mut codes = Vec::with_capacity(fields.len());
    for (name, ptr) in fields {
        if ptr.is_null() {
            set_last_error(format!(
                "{fn_name}: {name} is NULL while another signal field is set; set all four or none"
            ));
            return Err(SidereonStatus::NullPointer);
        }
        let text = parse_bounded_c_string(fn_name, name, ptr, 3)?;
        let code = sidereon_core::ssr::SignalCode::parse(&text).ok_or_else(|| {
            set_last_error(format!(
                "{fn_name}: {name} {text:?} is not a RINEX 3 signal code"
            ));
            SidereonStatus::InvalidArgument
        })?;
        codes.push(code);
    }
    Ok(Some(
        sidereon_core::precise_positioning::FloatObservationSignals {
            code1: codes[0],
            code2: codes[1],
            phase1: codes[2],
            phase2: codes[3],
        },
    ))
}

unsafe fn ppp_f64_map_from_c(
    fn_name: &str,
    values: *const SidereonPppFloatMapEntry,
    count: usize,
    arg_name: &str,
) -> Result<BTreeMap<String, f64>, SidereonStatus> {
    let raw_values = require_slice(values, count, fn_name, arg_name)?;
    validate_element_count::<SidereonPppFloatMapEntry>(fn_name, arg_name, raw_values.len())?;
    let mut out = BTreeMap::new();
    for (idx, value) in raw_values.iter().enumerate() {
        let id = parse_bounded_c_string(
            fn_name,
            &format!("{arg_name}[{idx}].id"),
            value.id,
            MAX_PPP_ID_BYTES,
        )?;
        insert_unique_string_key(fn_name, arg_name, idx, &mut out, id, value.value)?;
    }
    Ok(out)
}

pub(crate) fn ppp_weights_from_c(
    weights: &SidereonPppMeasurementWeights,
) -> PppMeasurementWeightsInner {
    PppMeasurementWeightsInner {
        code: weights.code,
        phase: weights.phase,
        elevation_weighting: weights.elevation_weighting,
    }
}

pub(crate) fn ppp_tropo_from_c(
    fn_name: &str,
    tropo: &SidereonPppTroposphereOptions,
) -> Result<PppTroposphereOptionsInner, SidereonStatus> {
    if tropo.enabled {
        // The core validates the surface meteorology and rejects non-physical
        // values; map that rejection to a status code rather than unwrapping.
        let stated = [
            tropo.pressure_hpa,
            tropo.temperature_k,
            tropo.relative_humidity,
        ];
        let met = if stated == [0.0; 3] {
            Met::UNSTATED
        } else {
            Met::new(stated[0], stated[1], stated[2]).map_err(|err| {
                set_last_error(format!("{fn_name}: {err}"));
                SidereonStatus::InvalidArgument
            })?
        };
        let mapping = ppp_tropo_mapping_from_c(fn_name, tropo)?;
        let mut o = PppTroposphereOptionsInner::new(met);
        o.enabled = true;
        o.estimate_ztd = tropo.estimate_ztd;
        o.estimate_tropo_gradients = tropo.estimate_tropo_gradients;
        o.mapping = mapping;
        Ok(o)
    } else {
        reject_unused(
            fn_name,
            "tropo.enabled",
            &[
                ("tropo.estimate_ztd", tropo.estimate_ztd),
                (
                    "tropo.estimate_tropo_gradients",
                    tropo.estimate_tropo_gradients,
                ),
            ],
        )?;
        Ok(PppTroposphereOptionsInner::disabled())
    }
}

pub(crate) unsafe fn ppp_range_corrections_from_c(
    fn_name: &str,
    corrections: &SidereonPppRangeCorrections,
) -> Result<RangeCorrections, SidereonStatus> {
    reject_unsupported_ppp_correction(
        fn_name,
        corrections.solid_earth_tide,
        "solid_earth_tide",
        "the tables come from a SidereonPppCorrectionLookup given to the solve",
    )?;
    reject_unsupported_ppp_correction(
        fn_name,
        corrections.phase_windup,
        "phase_windup",
        "the tables come from a SidereonPppCorrectionLookup given to the solve",
    )?;
    reject_unsupported_ppp_correction(
        fn_name,
        corrections.satellite_antenna,
        "satellite_antenna",
        "the tables come from a SidereonPppCorrectionLookup given to the solve",
    )?;
    Ok(RangeCorrections {
        receiver_antenna: ppp_receiver_antenna_from_c(fn_name, corrections.receiver_antenna)?,
        sat_clock_relativity: corrections.sat_clock_relativity,
        satellite_clock: ppp_satellite_clock_from_c(
            fn_name,
            corrections.satellite_clock_records,
            corrections.satellite_clock_record_count,
        )?,
        ppp: Default::default(),
    })
}

fn ppp_float_options_from_c(options: &SidereonPppFloatOptions) -> PppFloatSolveOptions {
    let mut o = PppFloatSolveOptions::default();
    o.max_iterations = options.max_iterations;
    o.position_tolerance_m = options.position_tolerance_m;
    o.clock_tolerance_m = options.clock_tolerance_m;
    o.ambiguity_tolerance_m = options.ambiguity_tolerance_m;
    o.ztd_tolerance_m = options.ztd_tolerance_m;
    o
}

pub(crate) unsafe fn rtk_arc_observations_from_c(
    fn_name: &str,
    ptr: *const SidereonRtkArcObservation,
    count: usize,
    arg_name: &str,
    read_lli: bool,
) -> Result<Vec<RtkArcObservation>, SidereonStatus> {
    let raw = require_slice(ptr, count, fn_name, arg_name)?;
    validate_element_count::<RtkArcObservation>(fn_name, arg_name, raw.len())?;
    let mut out = Vec::with_capacity(raw.len());
    for (idx, obs) in raw.iter().enumerate() {
        let satellite_id = parse_satellite_token(fn_name, obs.sat_id)?.to_string();
        let ambiguity_id = parse_bounded_c_string(
            fn_name,
            &format!("{arg_name}[{idx}].ambiguity_id"),
            obs.ambiguity_id,
            MAX_RTK_ID_BYTES,
        )?;
        out.push(RtkArcObservation {
            satellite_id,
            ambiguity_id,
            code_m: obs.code_m,
            phase_m: obs.phase_m,
            lli: (read_lli && obs.has_lli).then_some(obs.lli),
        });
    }
    Ok(out)
}

pub(crate) unsafe fn rtk_arc_config_from_c(
    fn_name: &str,
    config: &SidereonRtkArcConfig,
) -> Result<RtkArcConfig, SidereonStatus> {
    let reference = rtk_arc_reference_from_c(fn_name, config)?;
    let model = rtk_model_from_c(fn_name, &config.model)?;
    let wavelengths_m = rtk_f64_map_from_c(
        fn_name,
        config.wavelengths_m,
        config.wavelength_count,
        "wavelengths_m",
    )?;
    let offsets_m =
        rtk_f64_map_from_c(fn_name, config.offsets_m, config.offset_count, "offsets_m")?;
    let update_opts = rtk_arc_update_opts_from_c(fn_name, &config.update_options)?;
    let preprocessing = rtk_arc_preprocessing_from_c(fn_name, &config.preprocessing)?;
    Ok(RtkArcConfig::new(
        config.base_m,
        reference,
        model,
        config.baseline_prior_sigma_m,
        config.ambiguity_prior_sigma_m,
        config.initial_baseline_m,
        wavelengths_m,
        offsets_m,
        update_opts,
        preprocessing,
    ))
}

fn trls_loss_from_c(fn_name: &str, arg_name: &str, loss: u32) -> Result<TrlsLoss, SidereonStatus> {
    match loss {
        value if value == SidereonTrlsLoss::Linear as u32 => Ok(TrlsLoss::Linear),
        value if value == SidereonTrlsLoss::SoftL1 as u32 => Ok(TrlsLoss::SoftL1),
        value if value == SidereonTrlsLoss::Huber as u32 => Ok(TrlsLoss::Huber),
        value if value == SidereonTrlsLoss::Cauchy as u32 => Ok(TrlsLoss::Cauchy),
        value if value == SidereonTrlsLoss::Arctan as u32 => Ok(TrlsLoss::Arctan),
        _ => {
            set_last_error(format!("{fn_name}: invalid {arg_name} TRLS loss"));
            Err(SidereonStatus::InvalidArgument)
        }
    }
}

fn trls_xscale_from_c(
    fn_name: &str,
    arg_name: &str,
    mode: u32,
) -> Result<SidereonTrlsXScale, SidereonStatus> {
    match mode {
        value if value == SidereonTrlsXScale::Unit as u32 => Ok(SidereonTrlsXScale::Unit),
        value if value == SidereonTrlsXScale::Jac as u32 => Ok(SidereonTrlsXScale::Jac),
        value if value == SidereonTrlsXScale::Values as u32 => Ok(SidereonTrlsXScale::Values),
        _ => {
            set_last_error(format!("{fn_name}: invalid {arg_name} TRLS x_scale mode"));
            Err(SidereonStatus::InvalidArgument)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rtk_arc_v2_preserves_exact_prediction_epoch_and_refuses_missing_handle() {
        let epoch = SidereonExactEpoch {
            inner: sidereon_core::astro::time::ExactEpoch::new(12_345, 678).unwrap(),
        };
        let row = SidereonRtkArcEpochV2 {
            legacy: SidereonRtkArcEpoch {
                base: ptr::null(),
                base_count: 0,
                rover: ptr::null(),
                rover_count: 0,
                satellite_positions: ptr::null(),
                satellite_position_count: 0,
                base_satellite_positions: ptr::null(),
                base_satellite_position_count: 0,
                rover_satellite_positions: ptr::null(),
                rover_satellite_position_count: 0,
                has_velocity_mps: false,
                velocity_mps: [0.0; 3],
                has_prediction_time: true,
                prediction_time_s: 12_345.0,
            },
            has_prediction_epoch: true,
            prediction_epoch: &epoch,
        };
        let converted = unsafe { rtk_arc_epochs_v2_from_c("test", &row, 1, false) }
            .expect("exact RTK epoch conversion");
        assert_eq!(converted[0].prediction_epoch, Some(epoch.inner));
        assert_eq!(converted[0].prediction_time_s, Some(12_345.0));

        let absent = SidereonRtkArcEpochV2 {
            has_prediction_epoch: false,
            prediction_epoch: ptr::null(),
            ..row
        };
        let converted = unsafe { rtk_arc_epochs_v2_from_c("test", &absent, 1, false) }
            .expect("explicitly absent exact RTK epoch");
        assert_eq!(converted[0].prediction_epoch, None);
        assert_eq!(converted[0].prediction_time_s, Some(12_345.0));

        let invalid = SidereonRtkArcEpochV2 {
            prediction_epoch: ptr::null(),
            ..row
        };
        assert_eq!(
            unsafe { rtk_arc_epochs_v2_from_c("test", &invalid, 1, false) },
            Err(SidereonStatus::NullPointer)
        );
    }

    fn c_weights() -> SidereonPppMeasurementWeights {
        SidereonPppMeasurementWeights {
            code: 1.0,
            phase: 100.0,
            elevation_weighting: false,
        }
    }

    fn c_tropo(estimate_tropo_gradients: bool) -> SidereonPppTroposphereOptions {
        SidereonPppTroposphereOptions {
            enabled: true,
            estimate_ztd: true,
            estimate_tropo_gradients,
            pressure_hpa: 1013.25,
            temperature_k: 288.15,
            relative_humidity: 0.5,
            mapping: SidereonPppTropoMapping::Niell as u32,
            vmf_sample_count: 0,
            vmf_samples: [SidereonPppVmfSiteSample {
                mjd: 0.0,
                ah: 0.0,
                aw: 0.0,
            }; SIDEREON_PPP_VMF_SITE_MAX_SAMPLES],
        }
    }

    fn c_options() -> SidereonPppFloatOptions {
        SidereonPppFloatOptions {
            max_iterations: 8,
            position_tolerance_m: 1.0e-4,
            clock_tolerance_m: 1.0e-4,
            ambiguity_tolerance_m: 1.0e-4,
            ztd_tolerance_m: 1.0e-4,
        }
    }

    fn c_corrections() -> SidereonPppRangeCorrections {
        SidereonPppRangeCorrections {
            receiver_antenna: ptr::null(),
            sat_clock_relativity: false,
            satellite_clock_records: ptr::null(),
            satellite_clock_record_count: 0,
            solid_earth_tide: false,
            phase_windup: false,
            satellite_antenna: false,
        }
    }

    #[test]
    fn ppp_float_state_marshals_tropo_gradient_initial_state() {
        let clocks = [0.1, 0.2];
        let state = SidereonPppFloatState {
            position_m: [1.0, 2.0, 3.0],
            clocks_m: clocks.as_ptr(),
            clock_count: clocks.len(),
            ambiguities_m: ptr::null(),
            ambiguity_count: 0,
            ztd_m: 0.3,
            tropo_gradient_north_m: 0.04,
            tropo_gradient_east_m: -0.05,
        };

        let core_state = unsafe { ppp_float_state_from_c("test_ppp_state", &state, clocks.len()) }
            .expect("state");

        assert_eq!(core_state.tropo_gradient_north_m, 0.04);
        assert_eq!(core_state.tropo_gradient_east_m, -0.05);
        assert!(core_state.residual_ionosphere_m.is_empty());
    }

    #[test]
    fn ppp_configs_marshal_elevation_cutoff_and_tropo_gradient_toggle() {
        let float_config = SidereonPppFloatConfig {
            epochs: ptr::null(),
            epoch_count: 0,
            initial_state: SidereonPppFloatState {
                position_m: [0.0; 3],
                clocks_m: ptr::null(),
                clock_count: 0,
                ambiguities_m: ptr::null(),
                ambiguity_count: 0,
                ztd_m: 0.0,
                tropo_gradient_north_m: 0.0,
                tropo_gradient_east_m: 0.0,
            },
            weights: c_weights(),
            tropo: c_tropo(true),
            corrections: c_corrections(),
            options: c_options(),
            has_elevation_cutoff_deg: true,
            elevation_cutoff_deg: 12.5,
            residual_screen: true,
        };
        let core_float = unsafe { ppp_float_config_from_c("test_ppp_float_config", &float_config) }
            .expect("float config");
        assert_eq!(core_float.elevation_cutoff_deg, Some(12.5));
        assert!(core_float.tropo.estimate_tropo_gradients);
        assert!(core_float.residual_screen);
        assert!(!core_float.estimate_residual_ionosphere);

        let fixed_config = SidereonPppFixedConfig {
            epochs: ptr::null(),
            epoch_count: 0,
            weights: c_weights(),
            tropo: c_tropo(true),
            corrections: c_corrections(),
            options: c_options(),
            has_elevation_cutoff_deg: true,
            elevation_cutoff_deg: 15.0,
            ambiguity: SidereonPppFixedAmbiguityOptions {
                wavelengths_m: ptr::null(),
                wavelength_count: 0,
                offsets_m: ptr::null(),
                offset_count: 0,
                ratio_threshold: 3.0,
            },
        };
        let core_fixed = unsafe { ppp_fixed_config_from_c("test_ppp_fixed_config", &fixed_config) }
            .expect("fixed config");
        assert_eq!(core_fixed.elevation_cutoff_deg, Some(15.0));
        assert!(core_fixed.tropo.estimate_tropo_gradients);
        assert!(!core_fixed.estimate_residual_ionosphere);
    }

    fn make_test_rtk_config() -> SidereonRtkArcConfig {
        SidereonRtkArcConfig {
            base_m: [-2700000.0, -4300000.0, 3850000.0],
            reference_mode: SidereonRtkArcReferenceMode::Auto as u32,
            reference_satellite: ptr::null(),
            reference_per_system: ptr::null(),
            reference_per_system_count: 0,
            model: SidereonRtkMeasurementModel {
                code_sigma_m: 1.0,
                phase_sigma_m: 0.01,
                sagnac: false,
                stochastic: SidereonRtkStochasticModel::Simple as u32,
                elevation_weighting: false,
            },
            baseline_prior_sigma_m: 100.0,
            ambiguity_prior_sigma_m: 100.0,
            initial_baseline_m: [0.0; 3],
            wavelengths_m: ptr::null(),
            wavelength_count: 0,
            offsets_m: ptr::null(),
            offset_count: 0,
            update_options: SidereonRtkArcUpdateOptions {
                hold_sigma_m: RTK_AMBIGUITY_TOL_M,
                position_tol_m: RTK_POSITION_TOL_M,
                ambiguity_tol_m: RTK_AMBIGUITY_TOL_M,
                max_iterations: RTK_MAX_ITERATIONS,
                process_noise_baseline_sigma_m: 0.0,
                dynamics_velocity_propagated: false,
                float_only_systems: ptr::null(),
                float_only_system_count: 0,
                report_residuals: false,
                has_ar_arming_sigma_m: false,
                ar_arming_sigma_m: 0.0,
                ratio_threshold: RTK_RATIO_THRESHOLD,
                receiver_antenna: ptr::null(),
            },
            preprocessing: SidereonRtkArcPreprocessing {
                has_cycle_slip: false,
                cycle_slip: SidereonRtkCycleSlipPolicy::Error as u32,
                has_hatch_window_cap: false,
                hatch_window_cap: 0,
                has_elevation_mask_deg: false,
                elevation_mask_deg: 0.0,
            },
        }
    }

    fn trigger_genuine_refusal() {
        let config = make_test_rtk_config();
        let mut out_sol = ptr::null_mut();
        let status = unsafe { sidereon_solve_rtk_arc(ptr::null(), 0, &config, &mut out_sol) };
        assert_eq!(status, SidereonStatus::InvalidArgument);
        assert!(out_sol.is_null());
    }

    #[test]
    fn rtk_arc_producer_resets_and_controls() {
        use crate::engine_error::{
            clear_engine_error, sidereon_last_engine_error_info,
            sidereon_last_engine_error_payload, SidereonEngineErrorFamily, SidereonEngineErrorInfo,
        };
        use crate::rtk::{
            sidereon_rtk_arc_solution_free, SidereonRtkArcObservation, SidereonRtkArcPositionEntry,
            SidereonRtkFloatMapEntry,
        };
        use serde_json::Value;
        use std::os::raw::c_char;

        clear_engine_error();

        // 1. Preload an unrelated error with a real public refusal
        trigger_genuine_refusal();

        let config = make_test_rtk_config();

        // 2. Early invalid out pointer clears preloaded engine error
        unsafe {
            let status = sidereon_solve_rtk_arc(ptr::null(), 0, &config, ptr::null_mut());
            assert_eq!(status, SidereonStatus::NullPointer);

            let mut info = SidereonEngineErrorInfo {
                family: SidereonEngineErrorFamily::Rtk,
                payload_len: 123,
            };
            assert_eq!(
                sidereon_last_engine_error_info(&mut info),
                SidereonStatus::Ok
            );
            assert_eq!(info.family, SidereonEngineErrorFamily::None);
            assert_eq!(info.payload_len, 0);

            // 3. Genuine empty epochs failure records Rtk family error
            let mut out_sol = ptr::null_mut();
            let status = sidereon_solve_rtk_arc(ptr::null(), 0, &config, &mut out_sol);
            assert_eq!(status, SidereonStatus::InvalidArgument);
            assert!(out_sol.is_null());

            assert_eq!(
                sidereon_last_engine_error_info(&mut info),
                SidereonStatus::Ok
            );
            assert_eq!(info.family, SidereonEngineErrorFamily::Rtk);
            assert!(info.payload_len > 0);

            let mut buf = vec![0u8; info.payload_len];
            let mut written = 0;
            let mut required = 0;
            assert_eq!(
                sidereon_last_engine_error_payload(
                    buf.as_mut_ptr(),
                    buf.len(),
                    &mut written,
                    &mut required
                ),
                SidereonStatus::Ok
            );
            let payload: Value = serde_json::from_slice(&buf).expect("valid JSON payload");
            assert_eq!(payload["schema_version"], 1);
            assert_eq!(payload["family"], "rtk");
            assert_eq!(payload["operation"], "sidereon_solve_rtk_arc");
            assert_eq!(payload["error"]["kind"], "empty_epochs");

            // 4. Valid-pointer producer control: TooFewSatellites (1 satellite arc)
            let g01_cstr = b"G01\0";
            let g01_ptr = g01_cstr.as_ptr() as *const c_char;
            let one_obs = SidereonRtkArcObservation {
                sat_id: g01_ptr,
                ambiguity_id: g01_ptr,
                code_m: 20_000_000.0,
                phase_m: 20_000_000.0,
                has_lli: false,
                lli: 0,
            };
            let one_pos = SidereonRtkArcPositionEntry {
                id: g01_ptr,
                pos: [15_000_000.0, 7_000_000.0, 21_000_000.0],
            };
            let one_epoch = SidereonRtkArcEpoch {
                base: &one_obs,
                base_count: 1,
                rover: &one_obs,
                rover_count: 1,
                satellite_positions: &one_pos,
                satellite_position_count: 1,
                base_satellite_positions: ptr::null(),
                base_satellite_position_count: 0,
                rover_satellite_positions: ptr::null(),
                rover_satellite_position_count: 0,
                has_velocity_mps: false,
                velocity_mps: [0.0; 3],
                has_prediction_time: false,
                prediction_time_s: 0.0,
            };
            let status = sidereon_solve_rtk_arc(&one_epoch, 1, &config, &mut out_sol);
            assert_eq!(status, SidereonStatus::InvalidArgument);
            assert!(out_sol.is_null());
            assert_eq!(
                sidereon_last_engine_error_info(&mut info),
                SidereonStatus::Ok
            );
            assert_eq!(info.family, SidereonEngineErrorFamily::Rtk);
            let mut buf = vec![0u8; info.payload_len];
            assert_eq!(
                sidereon_last_engine_error_payload(
                    buf.as_mut_ptr(),
                    buf.len(),
                    &mut written,
                    &mut required
                ),
                SidereonStatus::Ok
            );
            let payload: Value = serde_json::from_slice(&buf).expect("valid JSON payload");
            assert_eq!(payload["schema_version"], 1);
            assert_eq!(payload["family"], "rtk");
            assert_eq!(payload["operation"], "sidereon_solve_rtk_arc");
            assert_eq!(payload["error"]["kind"], "too_few_satellites");
            assert_eq!(payload["error"]["fields"]["count"], 1);
            assert_eq!(payload["error"]["fields"]["minimum"], 4);

            // 5. Build full 5-satellite synthetic geometry for missing_position and success
            struct SatDef {
                id: &'static [u8],
                pos: [f64; 3],
                cycles: i32,
            }
            let sats = [
                SatDef {
                    id: b"G01\0",
                    pos: [15000000.0, 7000000.0, 21000000.0],
                    cycles: 0,
                },
                SatDef {
                    id: b"G02\0",
                    pos: [-12000000.0, 18000000.0, 19000000.0],
                    cycles: 4,
                },
                SatDef {
                    id: b"G03\0",
                    pos: [20000000.0, -10000000.0, 17000000.0],
                    cycles: -7,
                },
                SatDef {
                    id: b"G04\0",
                    pos: [-19000000.0, -13000000.0, 20000000.0],
                    cycles: 9,
                },
                SatDef {
                    id: b"G05\0",
                    pos: [9000000.0, 22000000.0, 16000000.0],
                    cycles: -3,
                },
            ];
            let base_xyz = [-2700000.0, -4300000.0, 3850000.0];
            let baseline = [12.0, -7.0, 5.0];
            let rover_xyz = [
                base_xyz[0] + baseline[0],
                base_xyz[1] + baseline[1],
                base_xyz[2] + baseline[2],
            ];
            let lambda = 0.190293672798365;

            let mut base_obs = Vec::new();
            let mut rover_obs = Vec::new();
            let mut positions = Vec::new();
            let mut wavelengths = Vec::new();
            let mut offsets = Vec::new();

            for s in &sats {
                let db = ((s.pos[0] - base_xyz[0]).powi(2)
                    + (s.pos[1] - base_xyz[1]).powi(2)
                    + (s.pos[2] - base_xyz[2]).powi(2))
                .sqrt();
                let dr = ((s.pos[0] - rover_xyz[0]).powi(2)
                    + (s.pos[1] - rover_xyz[1]).powi(2)
                    + (s.pos[2] - rover_xyz[2]).powi(2))
                .sqrt();
                let sat_ptr = s.id.as_ptr() as *const c_char;
                base_obs.push(SidereonRtkArcObservation {
                    sat_id: sat_ptr,
                    ambiguity_id: sat_ptr,
                    code_m: db,
                    phase_m: db,
                    has_lli: false,
                    lli: 0,
                });
                rover_obs.push(SidereonRtkArcObservation {
                    sat_id: sat_ptr,
                    ambiguity_id: sat_ptr,
                    code_m: dr,
                    phase_m: dr + (s.cycles as f64) * lambda,
                    has_lli: false,
                    lli: 0,
                });
                positions.push(SidereonRtkArcPositionEntry {
                    id: sat_ptr,
                    pos: s.pos,
                });
                wavelengths.push(SidereonRtkFloatMapEntry {
                    id: sat_ptr,
                    value: lambda,
                });
                offsets.push(SidereonRtkFloatMapEntry {
                    id: sat_ptr,
                    value: 0.0,
                });
            }

            // 6. Valid-pointer producer control: InvalidEpochTime (strict velocity-propagated dynamics without comparable prediction time)
            let mut strict_config = config;
            strict_config.wavelengths_m = wavelengths.as_ptr();
            strict_config.wavelength_count = wavelengths.len();
            strict_config.offsets_m = offsets.as_ptr();
            strict_config.offset_count = offsets.len();
            strict_config.update_options.dynamics_velocity_propagated = true;

            let strict_epochs = [
                SidereonRtkArcEpoch {
                    base: base_obs.as_ptr(),
                    base_count: 5,
                    rover: rover_obs.as_ptr(),
                    rover_count: 5,
                    satellite_positions: positions.as_ptr(),
                    satellite_position_count: 5,
                    base_satellite_positions: ptr::null(),
                    base_satellite_position_count: 0,
                    rover_satellite_positions: ptr::null(),
                    rover_satellite_position_count: 0,
                    has_velocity_mps: true,
                    velocity_mps: [0.0; 3],
                    has_prediction_time: true,
                    prediction_time_s: 100.0,
                },
                SidereonRtkArcEpoch {
                    base: base_obs.as_ptr(),
                    base_count: 5,
                    rover: rover_obs.as_ptr(),
                    rover_count: 5,
                    satellite_positions: positions.as_ptr(),
                    satellite_position_count: 5,
                    base_satellite_positions: ptr::null(),
                    base_satellite_position_count: 0,
                    rover_satellite_positions: ptr::null(),
                    rover_satellite_position_count: 0,
                    has_velocity_mps: true,
                    velocity_mps: [0.0; 3],
                    has_prediction_time: false,
                    prediction_time_s: 0.0,
                },
            ];
            let status =
                sidereon_solve_rtk_arc(strict_epochs.as_ptr(), 2, &strict_config, &mut out_sol);
            assert_eq!(status, SidereonStatus::InvalidArgument);
            assert!(out_sol.is_null());
            assert_eq!(
                sidereon_last_engine_error_info(&mut info),
                SidereonStatus::Ok
            );
            assert_eq!(info.family, SidereonEngineErrorFamily::Rtk);
            let mut buf = vec![0u8; info.payload_len];
            assert_eq!(
                sidereon_last_engine_error_payload(
                    buf.as_mut_ptr(),
                    buf.len(),
                    &mut written,
                    &mut required
                ),
                SidereonStatus::Ok
            );
            let payload: Value = serde_json::from_slice(&buf).expect("valid JSON payload");
            assert_eq!(payload["schema_version"], 1);
            assert_eq!(payload["family"], "rtk");
            assert_eq!(payload["operation"], "sidereon_solve_rtk_arc");
            assert_eq!(payload["error"]["kind"], "invalid_epoch_time");
            assert_eq!(payload["error"]["fields"]["epoch_index"], 1);

            // 7. Genuine successful producer solve clearing preloaded error and retained through free
            trigger_genuine_refusal();

            let valid_epochs = [
                SidereonRtkArcEpoch {
                    base: base_obs.as_ptr(),
                    base_count: 5,
                    rover: rover_obs.as_ptr(),
                    rover_count: 5,
                    satellite_positions: positions.as_ptr(),
                    satellite_position_count: 5,
                    base_satellite_positions: ptr::null(),
                    base_satellite_position_count: 0,
                    rover_satellite_positions: ptr::null(),
                    rover_satellite_position_count: 0,
                    has_velocity_mps: false,
                    velocity_mps: [0.0; 3],
                    has_prediction_time: false,
                    prediction_time_s: 0.0,
                },
                SidereonRtkArcEpoch {
                    base: base_obs.as_ptr(),
                    base_count: 5,
                    rover: rover_obs.as_ptr(),
                    rover_count: 5,
                    satellite_positions: positions.as_ptr(),
                    satellite_position_count: 5,
                    base_satellite_positions: ptr::null(),
                    base_satellite_position_count: 0,
                    rover_satellite_positions: ptr::null(),
                    rover_satellite_position_count: 0,
                    has_velocity_mps: false,
                    velocity_mps: [0.0; 3],
                    has_prediction_time: false,
                    prediction_time_s: 0.0,
                },
            ];

            let mut solve_config = config;
            solve_config.wavelengths_m = wavelengths.as_ptr();
            solve_config.wavelength_count = wavelengths.len();
            solve_config.offsets_m = offsets.as_ptr();
            solve_config.offset_count = offsets.len();

            let status =
                sidereon_solve_rtk_arc(valid_epochs.as_ptr(), 2, &solve_config, &mut out_sol);
            assert_eq!(status, SidereonStatus::Ok);
            assert!(!out_sol.is_null());

            // Successful producer clears generic error slot
            assert_eq!(
                sidereon_last_engine_error_info(&mut info),
                SidereonStatus::Ok
            );
            assert_eq!(info.family, SidereonEngineErrorFamily::None);
            assert_eq!(info.payload_len, 0);

            // Free retains the cleared slot (does not re-seed or corrupt)
            sidereon_rtk_arc_solution_free(out_sol);
            assert_eq!(
                sidereon_last_engine_error_info(&mut info),
                SidereonStatus::Ok
            );
            assert_eq!(info.family, SidereonEngineErrorFamily::None);
            assert_eq!(info.payload_len, 0);
        }
    }

    #[test]
    fn trls_accepts_wide_systems_and_reports_invalid_lengths() {
        use crate::engine_error::{
            clear_engine_error, sidereon_last_engine_error_info,
            sidereon_last_engine_error_payload, SidereonEngineErrorFamily, SidereonEngineErrorInfo,
        };
        use serde_json::Value;

        clear_engine_error();

        let a = [1.0, 2.0];
        let b = [3.0];
        let x0 = [0.0, 0.0];
        let problem = SidereonDataProblem {
            kind: SidereonTrlsKind::Linear as u32,
            backend: SidereonTrlsBackend::Native as u32,
            loss: SidereonTrlsLoss::Linear as u32,
            f_scale: 1.0,
            m: 1,
            n: 2,
            a: a.as_ptr(),
            a_len: a.len(),
            b: b.as_ptr(),
            b_len: b.len(),
            degree: 0,
            t: ptr::null(),
            t_len: 0,
            y: ptr::null(),
            y_len: 0,
            x0: x0.as_ptr(),
            x0_len: x0.len(),
            x_scale_mode: SidereonTrlsXScale::Unit as u32,
            x_scale_values: ptr::null(),
            x_scale_values_len: 0,
            max_nfev: -1,
            ftol: 1e-8,
            xtol: 1e-8,
            gtol: 1e-8,
        };

        // 1. Preload an error with a real public refusal
        trigger_genuine_refusal();

        unsafe {
            // 2. Early invalid out pointer clears preloaded engine error
            let status = sidereon_solve_data_problem(&problem, ptr::null_mut());
            assert_eq!(status, SidereonStatus::NullPointer);

            let mut info = SidereonEngineErrorInfo {
                family: SidereonEngineErrorFamily::Rtk,
                payload_len: 123,
            };
            assert_eq!(
                sidereon_last_engine_error_info(&mut info),
                SidereonStatus::Ok
            );
            assert_eq!(info.family, SidereonEngineErrorFamily::None);
            assert_eq!(info.payload_len, 0);

            let mut out_sol = ptr::null_mut();
            let input = data_problem_from_c("linear", &problem).unwrap();
            let expected = core_solve_data_problem(&input).unwrap();
            assert_eq!(
                sidereon_solve_data_problem(&problem, &mut out_sol),
                SidereonStatus::Ok
            );
            let actual = &(*out_sol).inner;
            assert_eq!(actual.cost.to_bits(), expected.cost.to_bits());
            assert_eq!(
                actual.x.iter().map(|x| x.to_bits()).collect::<Vec<_>>(),
                expected.x.iter().map(|x| x.to_bits()).collect::<Vec<_>>()
            );
            sidereon_trls_solution_free(out_sol);

            let problem = SidereonDataProblem {
                a_len: 1,
                ..problem
            };
            let status = sidereon_solve_data_problem(&problem, &mut out_sol);
            assert_eq!(status, SidereonStatus::InvalidArgument);
            assert!(out_sol.is_null());

            assert_eq!(
                sidereon_last_engine_error_info(&mut info),
                SidereonStatus::Ok
            );
            assert_eq!(info.family, SidereonEngineErrorFamily::Trls);
            assert!(info.payload_len > 0);

            let mut buf = vec![0u8; info.payload_len];
            let mut written = 0;
            let mut required = 0;
            assert_eq!(
                sidereon_last_engine_error_payload(
                    buf.as_mut_ptr(),
                    buf.len(),
                    &mut written,
                    &mut required
                ),
                SidereonStatus::Ok
            );
            let payload: Value = serde_json::from_slice(&buf).expect("valid JSON payload");
            assert_eq!(payload["schema_version"], 1);
            assert_eq!(payload["family"], "trls");
            assert_eq!(payload["operation"], "sidereon_solve_data_problem");
            assert_eq!(payload["error"]["kind"], "invalid_slice_length");
            assert_eq!(payload["error"]["fields"]["expected"], a.len());
            assert_eq!(payload["error"]["fields"]["got"], problem.a_len);

            let mut out_report = ptr::null_mut();
            let status = sidereon_solve_data_problem_drop_one(&problem, &mut out_report);
            assert_eq!(status, SidereonStatus::InvalidArgument);
            assert!(out_report.is_null());
            assert_eq!(
                sidereon_last_engine_error_info(&mut info),
                SidereonStatus::Ok
            );
            assert_eq!(info.family, SidereonEngineErrorFamily::Trls);
        }
    }

    #[test]
    fn test_solve_producers_clear_tls_before_early_validation() {
        use crate::engine_error::{
            clear_engine_error, sidereon_last_engine_error_info, SidereonEngineErrorFamily,
            SidereonEngineErrorInfo,
        };

        unsafe {
            let mut info = SidereonEngineErrorInfo {
                family: SidereonEngineErrorFamily::None,
                payload_len: 0,
            };

            // 1. sidereon_solve_spp with null out pointer clears TLS
            trigger_genuine_refusal();
            assert_eq!(
                sidereon_last_engine_error_info(&mut info),
                SidereonStatus::Ok
            );
            assert_eq!(info.family, SidereonEngineErrorFamily::Rtk);

            let status = sidereon_solve_spp(ptr::null(), ptr::null(), ptr::null_mut());
            assert_eq!(status, SidereonStatus::NullPointer);
            assert_eq!(
                sidereon_last_engine_error_info(&mut info),
                SidereonStatus::Ok
            );
            assert_eq!(info.family, SidereonEngineErrorFamily::None);
            assert_eq!(info.payload_len, 0);

            // 2. sidereon_solve_rtk_float with null out pointer clears TLS
            trigger_genuine_refusal();
            assert_eq!(
                sidereon_last_engine_error_info(&mut info),
                SidereonStatus::Ok
            );
            assert_eq!(info.family, SidereonEngineErrorFamily::Rtk);

            let status = sidereon_solve_rtk_float(ptr::null(), ptr::null_mut());
            assert_eq!(status, SidereonStatus::NullPointer);
            assert_eq!(
                sidereon_last_engine_error_info(&mut info),
                SidereonStatus::Ok
            );
            assert_eq!(info.family, SidereonEngineErrorFamily::None);
            assert_eq!(info.payload_len, 0);

            // 3. sidereon_solve_spp_batch_serial with null out pointer clears TLS
            trigger_genuine_refusal();
            assert_eq!(
                sidereon_last_engine_error_info(&mut info),
                SidereonStatus::Ok
            );
            assert_eq!(info.family, SidereonEngineErrorFamily::Rtk);

            let status = sidereon_solve_spp_batch_serial(
                ptr::null(),
                ptr::null(),
                0,
                false,
                ptr::null(),
                ptr::null_mut(),
            );
            assert_eq!(status, SidereonStatus::NullPointer);
            assert_eq!(
                sidereon_last_engine_error_info(&mut info),
                SidereonStatus::Ok
            );
            assert_eq!(info.family, SidereonEngineErrorFamily::None);
            assert_eq!(info.payload_len, 0);

            // 4. sidereon_solve_ppp_fixed with null out pointer clears TLS
            trigger_genuine_refusal();
            assert_eq!(
                sidereon_last_engine_error_info(&mut info),
                SidereonStatus::Ok
            );
            assert_eq!(info.family, SidereonEngineErrorFamily::Rtk);

            let status =
                sidereon_solve_ppp_fixed(ptr::null(), ptr::null(), ptr::null(), ptr::null_mut());
            assert_eq!(status, SidereonStatus::NullPointer);
            assert_eq!(
                sidereon_last_engine_error_info(&mut info),
                SidereonStatus::Ok
            );
            assert_eq!(info.family, SidereonEngineErrorFamily::None);
            assert_eq!(info.payload_len, 0);

            clear_engine_error();
        }
    }

    #[test]
    fn test_sp3_public_control_refusal_and_early_null() {
        use crate::engine_error::{
            clear_engine_error, sidereon_last_engine_error_info,
            sidereon_last_engine_error_payload, SidereonEngineErrorFamily, SidereonEngineErrorInfo,
        };
        use crate::sp3::{
            sidereon_sp3_epoch_count, sidereon_sp3_free, sidereon_sp3_load, SidereonSp3,
        };
        use serde_json::Value;
        use std::fs;
        use std::os::raw::c_char;
        use std::path::PathBuf;

        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/sp3/GRG0MGXFIN_20201760000_01D_15M_ORB.SP3");
        let valid_bytes = fs::read(path).expect("read SP3 fixture");
        let malformed = b"INVALID SP3 BYTES";

        unsafe {
            // 1. Preseed generic TLS with real public refusal
            let mut refused_sp3: *mut SidereonSp3 = ptr::null_mut();
            let status = sidereon_sp3_load(malformed.as_ptr(), malformed.len(), &mut refused_sp3);
            assert_eq!(status, SidereonStatus::Sp3Parse);
            assert!(refused_sp3.is_null());

            // Legacy error preserved
            let mut legacy_buf = vec![0 as c_char; 512];
            let needed =
                crate::sidereon_last_error_message(legacy_buf.as_mut_ptr(), legacy_buf.len());
            assert!(needed > 0);
            let legacy_str = std::ffi::CStr::from_ptr(legacy_buf.as_ptr())
                .to_str()
                .unwrap();
            assert!(!legacy_str.is_empty());

            // Generic TLS recorded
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

            let mut seed_payload = vec![0u8; seed_info.payload_len];
            let mut written = 0;
            let mut required = 0;
            assert_eq!(
                sidereon_last_engine_error_payload(
                    seed_payload.as_mut_ptr(),
                    seed_payload.len(),
                    &mut written,
                    &mut required
                ),
                SidereonStatus::Ok
            );
            assert_eq!(written, seed_info.payload_len);
            let payload: Value = serde_json::from_slice(&seed_payload).expect("valid JSON payload");
            assert_eq!(payload["schema_version"], 1);
            assert_eq!(payload["family"], "facade");
            assert_eq!(
                payload["operation"],
                "sidereon_sp3_load_with_gap_threshold_factor"
            );
            assert_eq!(payload["error"]["kind"], "sp3");
            assert_eq!(payload["error"]["fields"]["cause"]["kind"], "parse");

            // 2. Early null out pointer resets TLS
            let status = sidereon_sp3_load(malformed.as_ptr(), malformed.len(), ptr::null_mut());
            assert_eq!(status, SidereonStatus::NullPointer);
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

            // 3. Re-seed with real public refusal
            let status = sidereon_sp3_load(malformed.as_ptr(), malformed.len(), &mut refused_sp3);
            assert_eq!(status, SidereonStatus::Sp3Parse);
            assert_eq!(
                sidereon_last_engine_error_info(&mut info),
                SidereonStatus::Ok
            );
            assert_eq!(info.family, SidereonEngineErrorFamily::Facade);
            assert!(info.payload_len > 0);

            // 4. Successful producer genuinely resets TLS and produces live handle
            let mut out_sp3: *mut SidereonSp3 = ptr::null_mut();
            let status = sidereon_sp3_load(valid_bytes.as_ptr(), valid_bytes.len(), &mut out_sp3);
            assert_eq!(status, SidereonStatus::Ok);
            assert!(!out_sp3.is_null());
            assert_eq!(
                sidereon_last_engine_error_info(&mut info),
                SidereonStatus::Ok
            );
            assert_eq!(info.family, SidereonEngineErrorFamily::None);
            assert_eq!(info.payload_len, 0);

            // 5. While holding live handle, seed real public refusal into TLS
            let status = sidereon_sp3_load(malformed.as_ptr(), malformed.len(), &mut refused_sp3);
            assert_eq!(status, SidereonStatus::Sp3Parse);
            assert_eq!(
                sidereon_last_engine_error_info(&mut seed_info),
                SidereonStatus::Ok
            );
            assert_eq!(seed_info.family, SidereonEngineErrorFamily::Facade);
            assert!(seed_info.payload_len > 0);
            let mut seed_payload = vec![0u8; seed_info.payload_len];
            assert_eq!(
                sidereon_last_engine_error_payload(
                    seed_payload.as_mut_ptr(),
                    seed_payload.len(),
                    &mut written,
                    &mut required,
                ),
                SidereonStatus::Ok
            );
            assert_eq!(written, seed_info.payload_len);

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
                assert_eq!(w, cur_info.payload_len);
                assert_eq!(cur_buf, seed_payload);
            };

            // 6. Live reader on out_sp3 retains generic TLS
            let mut epoch_count = 0usize;
            let status = sidereon_sp3_epoch_count(out_sp3, &mut epoch_count);
            assert_eq!(status, SidereonStatus::Ok);
            assert!(epoch_count > 0);
            verify_generic_tls_intact();

            // 7. Free retains generic TLS
            sidereon_sp3_free(out_sp3);
            verify_generic_tls_intact();

            // 8. Unrelated successful producer genuinely resets TLS
            let mut reset_sp3: *mut SidereonSp3 = ptr::null_mut();
            let status = sidereon_sp3_load(valid_bytes.as_ptr(), valid_bytes.len(), &mut reset_sp3);
            assert_eq!(status, SidereonStatus::Ok);
            assert!(!reset_sp3.is_null());
            sidereon_sp3_free(reset_sp3);
            assert_eq!(
                sidereon_last_engine_error_info(&mut info),
                SidereonStatus::Ok
            );
            assert_eq!(info.family, SidereonEngineErrorFamily::None);
            assert_eq!(info.payload_len, 0);
        }
        clear_engine_error();
    }

    #[test]
    fn ppp_auto_init_with_source_matches_core_across_ephemeris_sources() {
        use crate::ephemeris_source::{
            sidereon_ephemeris_source_ref_broadcast,
            sidereon_ephemeris_source_ref_precise_artifact,
            sidereon_ephemeris_source_ref_precise_interpolant, sidereon_ephemeris_source_ref_sp3,
            SidereonEphemerisSourceRef,
        };
        use crate::precise::{
            sidereon_precise_ephemeris_interpolant_free, SidereonPreciseEphemerisInterpolant,
        };
        use crate::precise_artifact::{
            sidereon_precise_interpolant_artifact_free, SidereonPreciseInterpolantArtifact,
        };
        use sidereon_core::ephemeris::{
            MmapPreciseEphemerisInterpolant, PreciseEphemerisInterpolant,
        };
        use std::ffi::CString;
        use std::mem::MaybeUninit;
        use std::path::PathBuf;

        const C_LIGHT: f64 = 299_792_458.0;

        let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let sp3_bytes =
            std::fs::read(manifest.join("tests/fixtures/sp3/igs21114.sp3")).expect("read SP3");
        let nav_bytes =
            std::fs::read(manifest.join("tests/fixtures/nav/ESBC00DNK_R_20201770000_01D_MN.rnx"))
                .expect("read NAV");

        unsafe {
            let mut sp3: *mut SidereonSp3 = ptr::null_mut();
            let mut nav: *mut SidereonBroadcastEphemeris = ptr::null_mut();
            assert_eq!(
                sidereon_sp3_load(sp3_bytes.as_ptr(), sp3_bytes.len(), &mut sp3),
                SidereonStatus::Ok
            );
            assert_eq!(
                sidereon_broadcast_ephemeris_parse_nav(
                    nav_bytes.as_ptr(),
                    nav_bytes.len(),
                    &mut nav,
                ),
                SidereonStatus::Ok
            );

            // Build PreciseEphemerisInterpolant + MmapPreciseEphemerisInterpolant from SP3
            let interp_core = PreciseEphemerisInterpolant::from_sp3(&(*sp3).inner);
            let mmap_bytes = interp_core.to_mmap_store_bytes().expect("mmap bytes");
            let artifact_core =
                MmapPreciseEphemerisInterpolant::from_vec(mmap_bytes).expect("open mmap artifact");

            let interp_handle = Box::into_raw(Box::new(SidereonPreciseEphemerisInterpolant {
                inner: interp_core,
            }));
            let artifact_handle = Box::into_raw(Box::new(SidereonPreciseInterpolantArtifact {
                inner: artifact_core,
            }));

            // Generate 3 clean synthetic epochs at Esbjerg from the SP3 orbits & clocks so
            // SP3, PreciseInterpolant, PreciseArtifact, and Broadcast all solve cleanly.
            let rx_ecef = [3_582_105.29, 532_589.73, 5_232_754.81];
            let rx_clock_m = 12.5;
            let sats: Vec<String> = (1u8..=32).map(|p| format!("G{p:02}")).collect();
            let base_t = 646_329_600.0; // 2020-06-25 04:00:00 GPST
            let jd_whole = 2_459_025.5;
            let wl_m = 0.106_953_378_142_146_7;

            let mut core_epochs = Vec::new();
            let mut c_sat_strings: Vec<Vec<CString>> = Vec::new();
            let mut c_obs_rows: Vec<Vec<SidereonPppObservation>> = Vec::new();
            let mut active_sats: Vec<String> = Vec::new();
            for step in 0..3usize {
                let dt = (step as f64) * 30.0;
                let t_rx = base_t + dt;
                let civil = CivilDateTime {
                    year: 2020,
                    month: 6,
                    day: 25,
                    hour: 4,
                    minute: (step as u8) / 2,
                    second: ((step % 2) as f64) * 30.0,
                };
                let mut obs_core = Vec::new();
                let mut s_strs = Vec::new();
                let mut obs_c = Vec::new();
                for (k, sat_name) in sats.iter().enumerate() {
                    let sat_c = CString::new(sat_name.as_str()).unwrap();
                    let req = SidereonRangePredictionRequest {
                        sat_id: sat_c.as_ptr(),
                        receiver_ecef_m: rx_ecef,
                        t_rx_j2000_s: t_rx,
                    };
                    let mut pred = MaybeUninit::<SidereonRangePrediction>::uninit();
                    if sidereon_sp3_predict_ranges(sp3, &req, 1, ptr::null(), pred.as_mut_ptr())
                        != SidereonStatus::Ok
                    {
                        continue;
                    }
                    let pred = pred.assume_init();
                    if !pred.has_sat_clock_s {
                        continue;
                    }
                    let mut az_el = SidereonAzimuthElevationRad::default();
                    let _ = sidereon_azimuth_elevation_rtklib(
                        rx_ecef.as_ptr(),
                        pred.sat_pos_ecef_m.as_ptr(),
                        &mut az_el,
                    );
                    if az_el.elevation_rad.to_degrees() < 10.0 {
                        continue;
                    }
                    let sat_id: GnssSatelliteId = sat_name.parse().unwrap();
                    let integer_cycles = (k as i64) + 5;
                    let pr_m = pred.geometric_range_m - pred.sat_clock_s * C_LIGHT + rx_clock_m;
                    let code_m = pr_m;
                    let phase_m = pr_m + (integer_cycles as f64) * wl_m;
                    if !active_sats.iter().any(|s| s == sat_name) {
                        active_sats.push(sat_name.clone());
                    }
                    obs_core.push(PppFloatObservation {
                        sat: sat_id,
                        satellite_id: sat_name.clone(),
                        ambiguity_id: sat_name.clone(),
                        code_m,
                        phase_m,
                        freq1_hz: 1_575_420_000.0,
                        freq2_hz: 1_227_600_000.0,
                        signals: None,
                        glonass_channel: None,
                    });
                    s_strs.push(sat_c);
                    obs_c.push(SidereonPppObservation {
                        sat_id: ptr::null(),
                        ambiguity_id: ptr::null(),
                        code_m,
                        phase_m,
                        freq1_hz: 1_575_420_000.0,
                        freq2_hz: 1_227_600_000.0,
                        code1_signal: ptr::null(),
                        code2_signal: ptr::null(),
                        phase1_signal: ptr::null(),
                        phase2_signal: ptr::null(),
                        has_glonass_channel: false,
                        glonass_channel: 0,
                    });
                }
                for (o, s) in obs_c.iter_mut().zip(&s_strs) {
                    o.sat_id = s.as_ptr();
                    o.ambiguity_id = s.as_ptr();
                }
                core_epochs.push(PppFloatEpoch {
                    epoch: civil,
                    jd_whole,
                    jd_fraction: (4.0 * 3_600.0 + dt) / 86_400.0,
                    t_rx_j2000_s: t_rx,
                    observations: obs_core,
                });
                c_sat_strings.push(s_strs);
                c_obs_rows.push(obs_c);
            }
            assert!(active_sats.len() >= 5, "need >= 5 visible GPS satellites");

            let c_epochs: Vec<SidereonPppEpoch> = core_epochs
                .iter()
                .zip(&c_obs_rows)
                .map(|(e, rows)| SidereonPppEpoch {
                    civil: SidereonPppCivilDateTime {
                        year: e.epoch.year,
                        month: e.epoch.month,
                        day: e.epoch.day,
                        hour: e.epoch.hour,
                        minute: e.epoch.minute,
                        second: e.epoch.second,
                    },
                    jd_whole: e.jd_whole,
                    jd_fraction: e.jd_fraction,
                    t_rx_j2000_s: e.t_rx_j2000_s,
                    observations: rows.as_ptr(),
                    observation_count: rows.len(),
                })
                .collect();

            let zero_clocks = vec![0.0_f64; c_epochs.len()];
            let wl_cstrings: Vec<CString> = active_sats
                .iter()
                .map(|s| CString::new(s.as_str()).unwrap())
                .collect();
            let wl_entries: Vec<SidereonPppFloatMapEntry> = wl_cstrings
                .iter()
                .map(|s| SidereonPppFloatMapEntry {
                    id: s.as_ptr(),
                    value: wl_m,
                })
                .collect();
            let offset_entries: Vec<SidereonPppFloatMapEntry> = wl_cstrings
                .iter()
                .map(|s| SidereonPppFloatMapEntry {
                    id: s.as_ptr(),
                    value: 0.0,
                })
                .collect();

            let float_cfg = SidereonPppFloatConfig {
                epochs: c_epochs.as_ptr(),
                epoch_count: c_epochs.len(),
                initial_state: SidereonPppFloatState {
                    position_m: [0.0; 3],
                    clocks_m: zero_clocks.as_ptr(),
                    clock_count: zero_clocks.len(),
                    ambiguities_m: ptr::null(),
                    ambiguity_count: 0,
                    ztd_m: 0.0,
                    tropo_gradient_north_m: 0.0,
                    tropo_gradient_east_m: 0.0,
                },
                weights: SidereonPppMeasurementWeights {
                    code: 1.0,
                    phase: 100.0,
                    elevation_weighting: false,
                },
                tropo: SidereonPppTroposphereOptions {
                    enabled: false,
                    pressure_hpa: 1013.25,
                    temperature_k: 288.15,
                    relative_humidity: 0.5,
                    estimate_ztd: false,
                    estimate_tropo_gradients: false,
                    mapping: SidereonPppTropoMapping::Niell as u32,
                    vmf_sample_count: 0,
                    vmf_samples: [SidereonPppVmfSiteSample {
                        mjd: 0.0,
                        ah: 0.0,
                        aw: 0.0,
                    }; SIDEREON_PPP_VMF_SITE_MAX_SAMPLES],
                },
                corrections: SidereonPppRangeCorrections {
                    receiver_antenna: ptr::null(),
                    sat_clock_relativity: false,
                    satellite_clock_records: ptr::null(),
                    satellite_clock_record_count: 0,
                    solid_earth_tide: false,
                    phase_windup: false,
                    satellite_antenna: false,
                },
                options: SidereonPppFloatOptions {
                    max_iterations: 12,
                    position_tolerance_m: 1.0e-4,
                    clock_tolerance_m: 1.0e-4,
                    ambiguity_tolerance_m: 1.0e-4,
                    ztd_tolerance_m: 1.0e-4,
                },
                has_elevation_cutoff_deg: false,
                elevation_cutoff_deg: 0.0,
                residual_screen: false,
            };

            let fixed_cfg = SidereonPppFixedConfig {
                epochs: c_epochs.as_ptr(),
                epoch_count: c_epochs.len(),
                weights: float_cfg.weights,
                tropo: float_cfg.tropo,
                corrections: float_cfg.corrections,
                options: float_cfg.options,
                has_elevation_cutoff_deg: false,
                elevation_cutoff_deg: 0.0,
                ambiguity: SidereonPppFixedAmbiguityOptions {
                    wavelengths_m: wl_entries.as_ptr(),
                    wavelength_count: wl_entries.len(),
                    offsets_m: offset_entries.as_ptr(),
                    offset_count: offset_entries.len(),
                    ratio_threshold: 2.0,
                },
            };

            let mut auto_opts = MaybeUninit::<SidereonPppAutoInitOptions>::uninit();
            assert_eq!(
                sidereon_ppp_auto_init_options_init(auto_opts.as_mut_ptr()),
                SidereonStatus::Ok
            );
            let mut auto_opts = auto_opts.assume_init();
            auto_opts.spp_troposphere = false;

            let core_auto_opts = ppp_auto_init_options_from_c(&auto_opts);
            let core_float_cfg = ppp_float_config_from_c("test", &float_cfg).expect("float cfg");
            let core_fixed_cfg = ppp_fixed_config_from_c("test", &fixed_cfg).expect("fixed cfg");

            let mut sp3_ref = MaybeUninit::<SidereonEphemerisSourceRef>::uninit();
            let mut interp_ref = MaybeUninit::<SidereonEphemerisSourceRef>::uninit();
            let mut artifact_ref = MaybeUninit::<SidereonEphemerisSourceRef>::uninit();
            let mut nav_ref = MaybeUninit::<SidereonEphemerisSourceRef>::uninit();
            assert_eq!(
                sidereon_ephemeris_source_ref_sp3(sp3, sp3_ref.as_mut_ptr()),
                SidereonStatus::Ok
            );
            assert_eq!(
                sidereon_ephemeris_source_ref_precise_interpolant(
                    interp_handle,
                    interp_ref.as_mut_ptr()
                ),
                SidereonStatus::Ok
            );
            assert_eq!(
                sidereon_ephemeris_source_ref_precise_artifact(
                    artifact_handle,
                    artifact_ref.as_mut_ptr()
                ),
                SidereonStatus::Ok
            );
            assert_eq!(
                sidereon_ephemeris_source_ref_broadcast(nav, nav_ref.as_mut_ptr()),
                SidereonStatus::Ok
            );
            let sp3_ref = sp3_ref.assume_init();
            let interp_ref = interp_ref.assume_init();
            let artifact_ref = artifact_ref.assume_init();
            let nav_ref = nav_ref.assume_init();

            // Float & Fixed on PreciseInterpolant (non-SP3 source)
            let exp_interp_float = solve_ppp_auto_init_float(
                &(*interp_handle).inner,
                &core_epochs,
                core_auto_opts,
                core_float_cfg.clone(),
            )
            .expect("core interp float");
            let mut got_interp_float: *mut SidereonPppFloatSolution = ptr::null_mut();
            assert_eq!(
                sidereon_solve_ppp_auto_init_float_with_source(
                    &interp_ref,
                    &float_cfg,
                    &auto_opts,
                    &mut got_interp_float,
                ),
                SidereonStatus::Ok
            );
            assert_eq!(
                (*got_interp_float).inner.position_m.map(f64::to_bits),
                exp_interp_float.position_m.map(f64::to_bits)
            );
            sidereon_ppp_float_solution_free(got_interp_float);

            // Float with strategy on MmapPreciseEphemerisInterpolant
            let exp_art_float = solve_ppp_auto_init_float_with_strategy(
                &(*artifact_handle).inner,
                &core_epochs,
                core_auto_opts,
                core_float_cfg.clone(),
                PppAutoInitStrategy::Canonical,
            )
            .expect("core artifact float");
            let mut got_art_float: *mut SidereonPppFloatSolution = ptr::null_mut();
            assert_eq!(
                sidereon_solve_ppp_auto_init_float_with_source_and_strategy(
                    &artifact_ref,
                    &float_cfg,
                    &auto_opts,
                    SidereonPppAutoInitStrategy::Canonical as u32,
                    &mut got_art_float,
                ),
                SidereonStatus::Ok
            );
            assert_eq!(
                (*got_art_float).inner.position_m.map(f64::to_bits),
                exp_art_float.position_m.map(f64::to_bits)
            );
            sidereon_ppp_float_solution_free(got_art_float);

            // Fixed on PreciseInterpolant
            let exp_interp_fixed = solve_ppp_auto_init_fixed(
                &(*interp_handle).inner,
                &core_epochs,
                core_auto_opts,
                core_float_cfg.clone(),
                core_fixed_cfg.clone(),
            )
            .expect("core interp fixed");
            let mut got_interp_fixed: *mut SidereonPppFixedSolution = ptr::null_mut();
            assert_eq!(
                sidereon_solve_ppp_auto_init_fixed_with_source(
                    &interp_ref,
                    &float_cfg,
                    &fixed_cfg,
                    &auto_opts,
                    &mut got_interp_fixed,
                ),
                SidereonStatus::Ok
            );
            assert_eq!(
                (*got_interp_fixed).inner.position_m.map(f64::to_bits),
                exp_interp_fixed.position_m.map(f64::to_bits)
            );
            sidereon_ppp_fixed_solution_free(got_interp_fixed);

            // Fixed with strategy on SP3
            let exp_sp3_fixed = solve_ppp_auto_init_fixed_with_strategy(
                &(*sp3).inner,
                &core_epochs,
                core_auto_opts,
                core_float_cfg.clone(),
                core_fixed_cfg.clone(),
                PppAutoInitStrategy::Reference,
            )
            .expect("core sp3 fixed");
            let mut got_sp3_fixed: *mut SidereonPppFixedSolution = ptr::null_mut();
            assert_eq!(
                sidereon_solve_ppp_auto_init_fixed_with_source_and_strategy(
                    &sp3_ref,
                    &float_cfg,
                    &fixed_cfg,
                    &auto_opts,
                    SidereonPppAutoInitStrategy::Reference as u32,
                    &mut got_sp3_fixed,
                ),
                SidereonStatus::Ok
            );
            assert_eq!(
                (*got_sp3_fixed).inner.position_m.map(f64::to_bits),
                exp_sp3_fixed.position_m.map(f64::to_bits)
            );
            sidereon_ppp_fixed_solution_free(got_sp3_fixed);

            // Residual-ionosphere states and correction tables reach the engine.
            let mut tables = sidereon_core::precise_positioning::PppCorrectionLookup {
                tide_enabled: true,
                ..Default::default()
            };
            for index in 0..core_epochs.len() {
                tables.tide.insert(index, [0.3, -0.2, 0.1]);
            }
            let lookup = SidereonPppCorrectionLookup {
                inner: tables.clone(),
                degraded: SidereonPppCorrectionsDegradeReason::None,
            };
            let reference = SidereonPppAutoInitStrategy::Reference as u32;
            let mut auto_opts_v2 = std::mem::MaybeUninit::uninit();
            assert_eq!(
                sidereon_ppp_auto_init_options_v2_init(auto_opts_v2.as_mut_ptr()),
                SidereonStatus::Ok
            );
            let mut auto_opts_v2: SidereonPppAutoInitOptionsV2 = auto_opts_v2.assume_init();
            assert_eq!(
                ppp_auto_init_options_v2_from_c("test", &auto_opts_v2),
                Ok(PppAutoInitOptions::default())
            );
            auto_opts_v2.follow_ppp_troposphere = false;
            auto_opts_v2.spp_policy.validation.max_pdop_enabled = true;
            auto_opts_v2.spp_policy.validation.max_pdop = 7.0;
            let stated = ppp_auto_init_options_v2_from_c("test", &auto_opts_v2).expect("options");
            assert!(!stated.follow_ppp_troposphere);
            assert_eq!(stated.spp_policy.validation.max_pdop, Some(7.0));
            auto_opts_v2.follow_ppp_troposphere = true;
            auto_opts_v2.spp_policy = default_solve_policy();
            auto_opts_v2.base = auto_opts;
            auto_opts_v2.abi_version += 1;
            assert_eq!(
                ppp_auto_init_options_v2_from_c("test", &auto_opts_v2),
                Err(SidereonStatus::InvalidArgument)
            );
            auto_opts_v2.abi_version -= 1;
            let mut singles = 0;
            for residual in [false, true] {
                for with_tables in [false, true] {
                    let lookup: *const SidereonPppCorrectionLookup =
                        if with_tables { &lookup } else { ptr::null() };
                    let mut core_float = core_float_cfg.clone();
                    let mut core_fixed = core_fixed_cfg.clone();
                    core_float.estimate_residual_ionosphere = residual;
                    core_fixed.estimate_residual_ionosphere = residual;
                    if with_tables {
                        core_float.corrections.ppp = tables.clone();
                        core_fixed.corrections.ppp = tables.clone();
                    }
                    let mut float_v2 = SidereonPppFloatConfigV2 {
                        legacy: ptr::read(&float_cfg),
                        estimate_residual_ionosphere: residual,
                    };
                    float_v2.legacy.initial_state.position_m = rx_ecef.map(|value| value + 10.0);
                    let fixed_v2 = SidereonPppFixedConfigV2 {
                        legacy: ptr::read(&fixed_cfg),
                        estimate_residual_ionosphere: residual,
                    };
                    let want = solve_ppp_auto_init_float(
                        &(*sp3).inner,
                        &core_epochs,
                        core_auto_opts,
                        core_float.clone(),
                    )
                    .expect("core float");
                    assert_eq!(!want.residual_ionosphere_m.is_empty(), residual);
                    let mut got = ptr::null_mut();
                    assert_eq!(
                        sidereon_solve_ppp_auto_init_float_v2(
                            &sp3_ref,
                            &float_v2,
                            lookup,
                            &auto_opts_v2,
                            reference,
                            &mut got,
                        ),
                        SidereonStatus::Ok
                    );
                    assert_eq!((&*got).inner, want);
                    if with_tables {
                        let mut plain = ptr::null_mut();
                        assert_eq!(
                            sidereon_solve_ppp_auto_init_float_v2(
                                &sp3_ref,
                                &float_v2,
                                ptr::null(),
                                &auto_opts_v2,
                                reference,
                                &mut plain,
                            ),
                            SidereonStatus::Ok
                        );
                        assert_ne!((&*plain).inner.position_m, want.position_m);
                        sidereon_ppp_float_solution_free(plain);
                    }

                    // One epoch from the state of the arc, with and without RAIM.
                    let ids: Vec<std::ffi::CString> = want
                        .ambiguities_m
                        .keys()
                        .map(|id| std::ffi::CString::new(id.as_str()).expect("id"))
                        .collect();
                    let entries: Vec<SidereonPppFloatMapEntry> = ids
                        .iter()
                        .zip(want.ambiguities_m.values())
                        .map(|(id, value)| SidereonPppFloatMapEntry {
                            id: id.as_ptr(),
                            value: *value,
                        })
                        .collect();
                    let mut one = SidereonPppFloatConfigV2 {
                        legacy: ptr::read(&float_v2.legacy),
                        estimate_residual_ionosphere: residual,
                    };
                    one.legacy.epoch_count = 1;
                    one.legacy.initial_state.position_m = want.position_m;
                    one.legacy.initial_state.clocks_m = want.epoch_clocks_m.as_ptr();
                    one.legacy.initial_state.clock_count = 1;
                    one.legacy.initial_state.ambiguities_m = entries.as_ptr();
                    one.legacy.initial_state.ambiguity_count = entries.len();
                    let state = ppp_float_state_from_c("test", &one.legacy.initial_state, 1)
                        .expect("state");
                    let mut raim = std::mem::zeroed();
                    assert_eq!(
                        crate::ppp_raim::sidereon_ppp_raim_config_default(&mut raim),
                        SidereonStatus::Ok
                    );
                    let core_raim = sidereon_core::precise_positioning::RaimConfig::default();
                    let mut single = ptr::null_mut();
                    let status = sidereon_solve_ppp_float_epoch_v2(sp3, &one, lookup, &mut single);
                    match sidereon_core::precise_positioning::solve_float_epoch(
                        &(*sp3).inner,
                        core_epochs[0].clone(),
                        state.clone(),
                        core_float.clone(),
                    ) {
                        Ok(want) => assert_eq!((&*single).inner, want),
                        Err(error) => assert_eq!(status, SidereonStatus::Solve, "{error}"),
                    }
                    singles += usize::from(status == SidereonStatus::Ok);
                    sidereon_ppp_float_solution_free(single);
                    let mut checked = ptr::null_mut();
                    let status = crate::ppp_raim::sidereon_ppp_solve_float_epoch_with_raim_v2(
                        sp3,
                        &one,
                        lookup,
                        raim,
                        &mut checked,
                    );
                    match sidereon_core::precise_positioning::solve_float_epoch_with_raim(
                        &(*sp3).inner,
                        core_epochs[0].clone(),
                        state.clone(),
                        core_float.clone(),
                        core_raim,
                    ) {
                        Ok(want) => assert_eq!((&*checked).inner, want),
                        Err(error) => assert_ne!(status, SidereonStatus::Ok, "{error}"),
                    }
                    singles += usize::from(status == SidereonStatus::Ok);
                    crate::ppp_raim::sidereon_ppp_raim_fde_result_free(checked);
                    let mut checked = ptr::null_mut();
                    let status = crate::ppp_raim::sidereon_ppp_raim_fde_float_epoch_v2(
                        sp3,
                        &one,
                        lookup,
                        raim,
                        &mut checked,
                    );
                    match sidereon_core::precise_positioning::raim::fde_float_epoch(
                        &(*sp3).inner,
                        core_epochs[0].clone(),
                        state,
                        core_float.clone(),
                        core_raim,
                    ) {
                        Ok(want) => assert_eq!((&*checked).inner, want),
                        Err(error) => assert_ne!(status, SidereonStatus::Ok, "{error}"),
                    }
                    singles += usize::from(status == SidereonStatus::Ok);
                    crate::ppp_raim::sidereon_ppp_raim_fde_result_free(checked);

                    let mut got_static = ptr::null_mut();
                    let want_static = sidereon_core::precise_positioning::solve_fixed_from_float(
                        &(*sp3).inner,
                        &core_epochs,
                        want,
                        core_fixed.clone(),
                    );
                    let status =
                        sidereon_solve_ppp_fixed_v3(sp3, got, &fixed_v2, lookup, &mut got_static);
                    assert_eq!(
                        status == SidereonStatus::Ok,
                        want_static.is_ok(),
                        "{:?}",
                        want_static.as_ref().err()
                    );
                    // A fixed solve refuses the states.
                    assert_eq!(want_static.is_ok(), !residual);
                    if let Ok(want) = want_static {
                        assert_eq!((&*got_static).inner, want);
                    }
                    sidereon_ppp_fixed_solution_free(got_static);
                    sidereon_ppp_float_solution_free(got);

                    let want = solve_ppp_auto_init_fixed(
                        &(*sp3).inner,
                        &core_epochs,
                        core_auto_opts,
                        core_float.clone(),
                        core_fixed,
                    );
                    let mut got = ptr::null_mut();
                    let status = sidereon_solve_ppp_auto_init_fixed_v2(
                        &sp3_ref,
                        &float_v2,
                        &fixed_v2,
                        lookup,
                        &auto_opts_v2,
                        reference,
                        &mut got,
                    );
                    assert_eq!(
                        status == SidereonStatus::Ok,
                        want.is_ok(),
                        "{:?}",
                        want.as_ref().err()
                    );
                    assert_eq!(want.is_ok(), !residual);
                    if let Ok(want) = want {
                        assert_eq!((&*got).inner, want);
                    }
                    sidereon_ppp_fixed_solution_free(got);

                    let want = sidereon_core::precise_positioning::solve_float_epochs(
                        &(*sp3).inner,
                        &core_epochs,
                        ppp_float_state_from_c(
                            "test",
                            &float_v2.legacy.initial_state,
                            core_epochs.len(),
                        )
                        .unwrap(),
                        core_float,
                    );
                    let mut got = ptr::null_mut();
                    let status = sidereon_solve_ppp_float_v3(sp3, &float_v2, lookup, &mut got);
                    assert_eq!(
                        status == SidereonStatus::Ok,
                        want.is_ok(),
                        "{:?}",
                        want.as_ref().err()
                    );
                    assert!(want.is_ok());
                    if let Ok(want) = want {
                        assert_eq!((&*got).inner, want);
                    }
                    sidereon_ppp_float_solution_free(got);
                }
            }
            assert!(singles > 0);

            // Broadcast source dispatch matches core outcome
            let exp_nav_float = solve_ppp_auto_init_float(
                (*nav).inner.as_ref(),
                &core_epochs,
                core_auto_opts,
                core_float_cfg,
            );
            let mut got_nav_float: *mut SidereonPppFloatSolution = ptr::null_mut();
            let nav_status = sidereon_solve_ppp_auto_init_float_with_source(
                &nav_ref,
                &float_cfg,
                &auto_opts,
                &mut got_nav_float,
            );
            match exp_nav_float {
                Ok(exp) => {
                    assert_eq!(nav_status, SidereonStatus::Ok);
                    assert_eq!(
                        (*got_nav_float).inner.position_m.map(f64::to_bits),
                        exp.position_m.map(f64::to_bits)
                    );
                    sidereon_ppp_float_solution_free(got_nav_float);
                }
                Err(_) => {
                    assert_eq!(nav_status, SidereonStatus::Solve);
                    assert!(got_nav_float.is_null());
                }
            }

            sidereon_precise_interpolant_artifact_free(artifact_handle);
            sidereon_precise_ephemeris_interpolant_free(interp_handle);
            sidereon_broadcast_ephemeris_free(nav);
            sidereon_sp3_free(sp3);
        }
    }
}

use trust_region_least_squares::model::{solve_model_with_host_and_options, ResidualModel};
use trust_region_least_squares::trf::{
    BackendError, DiffStep, FiniteDiffScaling, HostNumerics, TrfOptions, TrfSolveOptions,
    TrustRegionSubproblem,
};
use trust_region_least_squares::NetlibNumerics;

unsafe fn trls_options_from_c(
    op: &str,
    options: *const SidereonTrlsSolveOptionsV1,
    base: TrfOptions,
) -> Result<TrfSolveOptions, SidereonStatus> {
    let Some(options) = options.as_ref() else {
        return Ok(base.into_solve_options());
    };
    let subproblem: TrustRegionSubproblem =
        crate::trls::trust_region_subproblem_from_c(op, options.subproblem)?;
    let step = match options.diff_step {
        0 => {
            if options.diff_step_scalar != 0.0
                || !options.diff_step_values.is_null()
                || options.diff_step_len != 0
            {
                return Err(extra_invalid_arg(
                    op,
                    "diff_step_scalar and diff_step_values must be unset when diff_step is Default",
                ));
            }
            DiffStep::Default
        }
        1 => {
            if !options.diff_step_values.is_null() || options.diff_step_len != 0 {
                return Err(extra_invalid_arg(
                    op,
                    "diff_step_values must be null and diff_step_len 0 when diff_step is Scalar",
                ));
            }
            DiffStep::Scalar(options.diff_step_scalar)
        }
        2 => {
            if options.diff_step_scalar != 0.0 {
                return Err(extra_invalid_arg(
                    op,
                    "diff_step_scalar must be 0 when diff_step is PerParameter",
                ));
            }
            DiffStep::PerParameter(
                require_slice(
                    options.diff_step_values,
                    options.diff_step_len,
                    op,
                    "diff_step_values",
                )?
                .to_vec(),
            )
        }
        _ => return Err(extra_invalid_arg(op, "invalid finite difference step")),
    };
    let scaling = match options.diff_step_scaling {
        0 => FiniteDiffScaling::Unscaled,
        1 => FiniteDiffScaling::FromXScale,
        _ => return Err(extra_invalid_arg(op, "invalid finite difference scaling")),
    };
    Ok(base
        .with_subproblem(subproblem)
        .with_diff_step(step)
        .with_diff_step_scaling(scaling))
}

unsafe fn solve_data_with_options<T>(
    op: &str,
    problem: *const SidereonDataProblem,
    options: *const SidereonTrlsSolveOptionsV1,
    out: *mut *mut T,
    solve: impl FnOnce(DataProblem, &dyn HostNumerics, &TrfSolveOptions) -> Result<T, TrfError>,
) -> SidereonStatus {
    engine_error_operation_boundary(op, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, op, "out"));
        let parsed = (|| {
            let backend_raw = require_ref(problem, op, "problem")?.backend;
            let backend = trls_backend_from_c(op, "backend", backend_raw)?;
            let problem = data_problem_from_c(op, problem)?;
            let options = trls_options_from_c(op, options, problem.options())?;
            Ok((backend, problem, options))
        })();
        *out = ptr::null_mut();
        let (backend, problem, options) = c_try!(parsed);
        c_try!(problem
            .kind
            .validate(&problem.x0)
            .map_err(|e| map_trls_error(op, e)));
        let result = match backend {
            SidereonTrlsBackend::Native => solve(problem, &NetlibNumerics, &options),
            SidereonTrlsBackend::HostLapack => solve(problem, &LapackSvd::from_env(), &options),
        };
        write_boxed_handle(out, c_try!(result.map_err(|e| map_trls_error(op, e))));
        SidereonStatus::Ok
    })
}

/// Solve a data problem with configurable trust-region and finite difference options.
/// Every number of the solution is finite: a final cost beyond the range of binary64
/// returns SIDEREON_STATUS_SOLVE, where sidereon_solve_data_problem can report it as
/// infinity. Other numbers beyond the range are reported as by that call.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_data_problem_with_options(
    problem: *const SidereonDataProblem,
    options: *const SidereonTrlsSolveOptionsV1,
    out: *mut *mut SidereonTrlsSolution,
) -> SidereonStatus {
    solve_data_with_options(
        "sidereon_solve_data_problem_with_options",
        problem,
        options,
        out,
        |problem, host, options| {
            let inner =
                solve_model_with_host_and_options(&problem.kind, &problem.x0, host, options)?;
            Ok(SidereonTrlsSolution { inner })
        },
    )
}

struct DataProblemWithoutRow<'a> {
    model: &'a BuiltinResidual,
    row: usize,
}

impl ResidualModel for DataProblemWithoutRow<'_> {
    fn residual(&self, x: &[f64], out: &mut Vec<f64>) {
        self.model.residual(x, out);
        out.remove(self.row);
    }
}

/// Solve a data problem and each leave-one-out problem with the same solver
/// options. Re-solves run in residual row order. Numbers beyond the range of
/// binary64 are reported as by sidereon_solve_data_problem_with_options.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_data_problem_drop_one_with_options(
    problem: *const SidereonDataProblem,
    options: *const SidereonTrlsSolveOptionsV1,
    out: *mut *mut SidereonTrlsDropOne,
) -> SidereonStatus {
    solve_data_with_options(
        "sidereon_solve_data_problem_drop_one_with_options",
        problem,
        options,
        out,
        |problem, host, options| {
            let base =
                solve_model_with_host_and_options(&problem.kind, &problem.x0, host, options)?;
            let drops: Vec<_> = (0..base.fun.len())
                .map(|row| {
                    let model = DataProblemWithoutRow {
                        model: &problem.kind,
                        row,
                    };
                    solve_model_with_host_and_options(&model, &problem.x0, host, options)
                })
                .collect::<Result<_, _>>()?;
            let cost_delta: Vec<_> = drops.iter().map(|drop| drop.cost - base.cost).collect();
            if cost_delta.iter().any(|delta| delta.is_nan()) {
                return Err(BackendError::Failed("undefined cost difference".to_owned()).into());
            }
            Ok(SidereonTrlsDropOne {
                inner: DropOneReport {
                    base,
                    drops,
                    cost_delta,
                },
            })
        },
    )
}

#[test]
fn dense_optimization_minpack_and_diff_step_match_engine() {
    let a = [1.0, 2.0, 3.0];
    let b = [0.4, 0.8, 1.2];
    let x0 = [0.1];
    let mut input = std::mem::MaybeUninit::uninit();
    unsafe {
        assert_eq!(
            sidereon_data_problem_init(SidereonTrlsKind::Linear as u32, input.as_mut_ptr()),
            SidereonStatus::Ok
        );
        let mut input = input.assume_init();
        input.a = a.as_ptr();
        input.a_len = a.len();
        input.b = b.as_ptr();
        input.b_len = b.len();
        input.m = 3;
        input.n = 1;
        input.x0 = x0.as_ptr();
        input.x0_len = x0.len();
        let mut options = sidereon_trls_solve_options_v1_default();
        options.subproblem = SidereonTrustRegionSubproblem::MinpackLmpar as u32;
        options.diff_step = SidereonDiffStep::Scalar as u32;
        options.diff_step_scalar = 1e-6;
        options.diff_step_scaling = SidereonFiniteDiffScaling::FromXScale as u32;
        let parsed = data_problem_from_c("test", &input).unwrap();
        let core_options = parsed
            .options()
            .with_subproblem(TrustRegionSubproblem::MinpackLmpar)
            .with_diff_step(DiffStep::Scalar(1e-6))
            .with_diff_step_scaling(FiniteDiffScaling::FromXScale);
        let expected = solve_model_with_host_and_options(
            &parsed.kind,
            &parsed.x0,
            &NetlibNumerics,
            &core_options,
        )
        .unwrap();
        let mut handle = ptr::null_mut();
        assert_eq!(
            sidereon_solve_data_problem_with_options(&input, &options, &mut handle),
            SidereonStatus::Ok
        );
        let actual = &(*handle).inner;
        assert_eq!(actual.x[0].to_bits(), expected.x[0].to_bits());
        assert_eq!(actual.cost.to_bits(), expected.cost.to_bits());
        sidereon_trls_solution_free(handle);
    }
}

#[test]
fn trls_solve_options_refuse_inactive_diff_step_fields() {
    let a = [1.0, 2.0, 3.0];
    let b = [0.4, 0.8, 1.2];
    let x0 = [0.1];
    let step_vals = [1e-6];
    let mut input = std::mem::MaybeUninit::uninit();
    unsafe {
        assert_eq!(
            sidereon_data_problem_init(SidereonTrlsKind::Linear as u32, input.as_mut_ptr()),
            SidereonStatus::Ok
        );
        let mut input = input.assume_init();
        input.a = a.as_ptr();
        input.a_len = a.len();
        input.b = b.as_ptr();
        input.b_len = b.len();
        input.m = 3;
        input.n = 1;
        input.x0 = x0.as_ptr();
        input.x0_len = x0.len();

        let mut handle = ptr::null_mut();

        // Default with non-zero scalar (finite and NaN) or values/len must fail.
        for bad_scalar in [1e-6, f64::NAN, f64::INFINITY] {
            let mut opts = sidereon_trls_solve_options_v1_default();
            opts.diff_step_scalar = bad_scalar;
            assert_eq!(
                sidereon_solve_data_problem_with_options(&input, &opts, &mut handle),
                SidereonStatus::InvalidArgument
            );
            assert!(handle.is_null());
        }
        let mut opts = sidereon_trls_solve_options_v1_default();
        opts.diff_step_values = step_vals.as_ptr();
        opts.diff_step_len = 1;
        assert_eq!(
            sidereon_solve_data_problem_with_options(&input, &opts, &mut handle),
            SidereonStatus::InvalidArgument
        );

        // Scalar with non-null values or non-zero len must fail.
        let mut opts = sidereon_trls_solve_options_v1_default();
        opts.diff_step = SidereonDiffStep::Scalar as u32;
        opts.diff_step_scalar = 1e-6;
        opts.diff_step_values = step_vals.as_ptr();
        assert_eq!(
            sidereon_solve_data_problem_with_options(&input, &opts, &mut handle),
            SidereonStatus::InvalidArgument
        );
        opts.diff_step_values = ptr::null();
        opts.diff_step_len = 1;
        assert_eq!(
            sidereon_solve_data_problem_with_options(&input, &opts, &mut handle),
            SidereonStatus::InvalidArgument
        );

        // PerParameter with non-zero scalar (including NaN) must fail.
        for bad_scalar in [1e-6, f64::NAN] {
            let mut opts = sidereon_trls_solve_options_v1_default();
            opts.diff_step = SidereonDiffStep::PerParameter as u32;
            opts.diff_step_scalar = bad_scalar;
            opts.diff_step_values = step_vals.as_ptr();
            opts.diff_step_len = 1;
            assert_eq!(
                sidereon_solve_data_problem_with_options(&input, &opts, &mut handle),
                SidereonStatus::InvalidArgument
            );
        }

        // Valid PerParameter succeeds and matches engine bit for bit.
        let mut opts = sidereon_trls_solve_options_v1_default();
        opts.diff_step = SidereonDiffStep::PerParameter as u32;
        opts.diff_step_values = step_vals.as_ptr();
        opts.diff_step_len = 1;
        assert_eq!(
            sidereon_solve_data_problem_with_options(&input, &opts, &mut handle),
            SidereonStatus::Ok
        );
        let parsed = data_problem_from_c("test", &input).unwrap();
        let expected = solve_model_with_host_and_options(
            &parsed.kind,
            &parsed.x0,
            &NetlibNumerics,
            &parsed
                .options()
                .with_diff_step(DiffStep::PerParameter(vec![1e-6])),
        )
        .unwrap();
        let actual = &(*handle).inner;
        assert_eq!(actual.x[0].to_bits(), expected.x[0].to_bits());
        assert_eq!(actual.cost.to_bits(), expected.cost.to_bits());
        sidereon_trls_solution_free(handle);
    }
}

#[test]
fn trls_drop_one_with_options_matches_engine() {
    let t = [0.0, 1.0, 2.0, 3.0, 4.0];
    let y = [1.1, 2.9, 5.2, 6.8, 9.1];
    let x0 = [0.5, 1.5];
    let steps = [1e-6, 2e-6];
    let mut input = std::mem::MaybeUninit::uninit();
    unsafe {
        assert_eq!(
            sidereon_data_problem_init(SidereonTrlsKind::Polynomial as u32, input.as_mut_ptr()),
            SidereonStatus::Ok
        );
        let mut input = input.assume_init();
        input.t = t.as_ptr();
        input.t_len = t.len();
        input.y = y.as_ptr();
        input.y_len = y.len();
        input.degree = 1;
        input.x0 = x0.as_ptr();
        input.x0_len = x0.len();

        let mut opts = sidereon_trls_solve_options_v1_default();
        opts.subproblem = SidereonTrustRegionSubproblem::MinpackLmpar as u32;
        opts.diff_step = SidereonDiffStep::PerParameter as u32;
        opts.diff_step_values = steps.as_ptr();
        opts.diff_step_len = steps.len();
        opts.diff_step_scaling = SidereonFiniteDiffScaling::FromXScale as u32;

        let parsed = data_problem_from_c("test", &input).unwrap();
        let core_opts = parsed
            .options()
            .with_subproblem(TrustRegionSubproblem::MinpackLmpar)
            .with_diff_step(DiffStep::PerParameter(steps.to_vec()))
            .with_diff_step_scaling(FiniteDiffScaling::FromXScale);
        let exp_base = solve_model_with_host_and_options(
            &parsed.kind,
            &parsed.x0,
            &NetlibNumerics,
            &core_opts,
        )
        .unwrap();
        let exp_drops: Vec<_> = (0..t.len())
            .map(|row| {
                let model = DataProblemWithoutRow {
                    model: &parsed.kind,
                    row,
                };
                solve_model_with_host_and_options(&model, &parsed.x0, &NetlibNumerics, &core_opts)
                    .unwrap()
            })
            .collect();

        let mut handle = ptr::null_mut();
        assert_eq!(
            sidereon_solve_data_problem_drop_one_with_options(&input, &opts, &mut handle),
            SidereonStatus::Ok
        );
        let actual = &(*handle).inner;
        assert_eq!(
            actual
                .base
                .x
                .iter()
                .map(|v| v.to_bits())
                .collect::<Vec<_>>(),
            exp_base.x.iter().map(|v| v.to_bits()).collect::<Vec<_>>()
        );
        assert_eq!(actual.base.cost.to_bits(), exp_base.cost.to_bits());
        assert_eq!(actual.drops.len(), exp_drops.len());
        for (got_drop, exp_drop) in actual.drops.iter().zip(&exp_drops) {
            assert_eq!(
                got_drop.x.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
                exp_drop.x.iter().map(|v| v.to_bits()).collect::<Vec<_>>()
            );
            assert_eq!(got_drop.cost.to_bits(), exp_drop.cost.to_bits());
        }
        for (got_delta, exp_drop) in actual.cost_delta.iter().zip(&exp_drops) {
            assert_eq!(
                got_delta.to_bits(),
                (exp_drop.cost - exp_base.cost).to_bits()
            );
        }
        sidereon_trls_drop_one_free(handle);
    }
}

#[test]
fn spp_batch_v3_serial_and_parallel_match_engine_with_models_and_defaults() {
    let sp3_bytes = include_bytes!("../tests/fixtures/sp3/GRG0MGXFIN_20201760000_01D_15M_ORB.SP3");
    let sp3 = Sp3::parse(sp3_bytes)
        .unwrap()
        .with_interpolation_options(Sp3InterpolationOptions::default());
    let sp3_handle = SidereonSp3::new(sp3);

    let rx_true = [3_582_105.0_f64, 532_590.0, 5_232_754.0];
    let t_rx = 646_272_000.0 + 3600.0;
    let mut core_obs = Vec::new();
    for prn in 1..=32 {
        let sat = GnssSatelliteId::new(GnssSystem::Gps, prn).unwrap();
        if let Ok(pred) = observables_predict(
            &sp3_handle.inner,
            sat,
            rx_true,
            t_rx,
            PredictOptions::default(),
        ) {
            if pred.elevation_deg > 10.0 {
                let pr = pred.geometric_range_m
                    - pred.sat_clock_s.unwrap_or(0.0) * sidereon_core::constants::C_M_S
                    + 15.0;
                core_obs.push(Observation {
                    satellite_id: sat,
                    pseudorange_m: pr,
                });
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

    unsafe {
        // 1. Default-initialized SidereonSppInputsV3 has valid day_of_year (1.0) and SurfaceMet
        //    so enabling troposphere + SaastamoinenNiell succeeds without setting day_of_year or met.
        let mut row0 = std::mem::MaybeUninit::<SidereonSppInputsV3>::uninit();
        assert_eq!(
            sidereon_spp_inputs_v3_init(row0.as_mut_ptr()),
            SidereonStatus::Ok
        );
        let mut row0 = row0.assume_init();
        assert_eq!(
            row0.base.base.day_of_year.to_bits(),
            SolveInputs::default().day_of_year.to_bits()
        );
        assert_eq!(
            row0.base.base.pressure_hpa.to_bits(),
            SurfaceMet::default().pressure_hpa.to_bits()
        );
        assert_eq!(
            row0.base.base.temperature_k.to_bits(),
            SurfaceMet::default().temperature_k.to_bits()
        );
        assert_eq!(
            row0.base.base.relative_humidity.to_bits(),
            SurfaceMet::default().relative_humidity.to_bits()
        );

        row0.base.base.observations = c_obs.as_ptr();
        row0.base.base.observation_count = c_obs.len();
        row0.base.base.t_rx_j2000_s = t_rx;
        row0.base.base.t_rx_second_of_day_s = 3600.0;
        row0.base.base.initial_guess = [rx_true[0] + 100.0, rx_true[1] - 50.0, rx_true[2], 0.0];
        row0.base.base.ionosphere = false;
        row0.base.base.troposphere = true;
        row0.models.troposphere_model = SidereonTroposphereModel::SaastamoinenNiell as u32;
        row0.models.qzss_clock = SidereonQzssClock::Separate as u32;
        row0.galileo_nequick = SidereonGalileoNequickCoeffs {
            present: true,
            ai0: 63.7,
            ai1: 0.0,
            ai2: 0.0,
        };

        // Row 1 uses RTKLIB troposphere to verify per-row model selection differs.
        let mut row1 = row0;
        row1.models.troposphere_model = SidereonTroposphereModel::Rtklib as u32;

        let rows = [row0, row1];
        let core_row0 = SolveInputs {
            observations: core_obs.clone(),
            t_rx_j2000_s: t_rx,
            t_rx_second_of_day_s: 3600.0,
            initial_guess: row0.base.base.initial_guess,
            corrections: Corrections {
                ionosphere: false,
                troposphere: true,
            },
            troposphere_model: sidereon_core::positioning::TroposphereModel::SaastamoinenNiell,
            qzss_clock: sidereon_core::positioning::QzssClock::Separate,
            galileo_nequick: Some(GalileoNequickCoeffs {
                ai0: 63.7,
                ai1: 0.0,
                ai2: 0.0,
            }),
            ..SolveInputs::default()
        };
        let mut core_row1 = core_row0.clone();
        core_row1.troposphere_model = sidereon_core::positioning::TroposphereModel::Rtklib;
        let core_epochs = [core_row0, core_row1];

        let expected = sidereon::solve_spp_batch_serial(
            &sp3_handle.inner,
            &core_epochs,
            true,
            SolvePolicy::default(),
        );
        let exp0 = expected[0].as_ref().unwrap();
        let exp1 = expected[1].as_ref().unwrap();
        assert_ne!(exp0.position.x_m.to_bits(), exp1.position.x_m.to_bits());

        let policy = default_solve_policy();
        let mut batch_serial = ptr::null_mut();
        assert_eq!(
            sidereon_solve_spp_batch_serial_v3(
                &sp3_handle,
                rows.as_ptr(),
                rows.len(),
                true,
                &policy,
                &mut batch_serial,
            ),
            SidereonStatus::Ok
        );
        let mut batch_parallel = ptr::null_mut();
        assert_eq!(
            sidereon_solve_spp_batch_parallel_v3(
                &sp3_handle,
                rows.as_ptr(),
                rows.len(),
                true,
                &policy,
                &mut batch_parallel,
            ),
            SidereonStatus::Ok
        );
        for batch in [batch_serial, batch_parallel] {
            for (i, exp) in [exp0, exp1].iter().enumerate() {
                let mut sol = ptr::null_mut();
                assert_eq!(
                    sidereon_spp_batch_solution(batch, i, &mut sol),
                    SidereonStatus::Ok
                );
                let mut pos = [0.0_f64; 3];
                assert_eq!(
                    sidereon_spp_solution_position(sol, pos.as_mut_ptr(), 3),
                    SidereonStatus::Ok
                );
                assert_eq!(pos[0].to_bits(), exp.position.x_m.to_bits());
                assert_eq!(pos[1].to_bits(), exp.position.y_m.to_bits());
                assert_eq!(pos[2].to_bits(), exp.position.z_m.to_bits());
                sidereon_spp_solution_free(sol);
            }
        }
        sidereon_spp_batch_free(batch_serial);
        sidereon_spp_batch_free(batch_parallel);

        // Bad ABI version rejected cleanly.
        let mut bad_row = row0;
        bad_row.abi_version = 99;
        let mut bad_batch = ptr::null_mut();
        assert_eq!(
            sidereon_solve_spp_batch_serial_v3(
                &sp3_handle,
                &bad_row,
                1,
                false,
                &policy,
                &mut bad_batch,
            ),
            SidereonStatus::InvalidArgument
        );
        assert!(bad_batch.is_null());

        // A policy stated in a row applies to that row, on both entry points.
        let limited = |configure: fn(&mut SidereonSppSolvePolicy)| {
            let mut row = row0;
            configure(&mut row.base.policy);
            row
        };
        let pdop = limited(|policy| {
            policy.validation.max_pdop_enabled = true;
            policy.validation.max_pdop = 0.01;
        });
        let gdop = limited(|policy| {
            policy.validation.max_gdop_enabled = true;
            policy.validation.max_gdop = 0.01;
        });
        let radius = limited(|policy| policy.validation.min_plausible_radius_m = 7.0e6);
        let rms = limited(|policy| policy.validation.max_converged_residual_rms_m = 1.0e-15);
        let coarse = limited(|policy| {
            policy.coarse_search_enabled = true;
            policy.coarse_search_seeds = 4;
        });
        let rows = [row0, pdop, gdop, radius, rms, coarse, row1];
        let mut other = policy;
        other.validation.max_pdop_enabled = true;
        other.validation.max_pdop = 1_000.0;
        for call_fn in [
            sidereon_solve_spp_batch_serial_v3
                as unsafe extern "C" fn(
                    *const SidereonSp3,
                    *const SidereonSppInputsV3,
                    usize,
                    bool,
                    *const SidereonSppSolvePolicy,
                    *mut *mut SidereonSppBatch,
                ) -> SidereonStatus,
            sidereon_solve_spp_batch_parallel_v3,
        ] {
            let mut batch = ptr::null_mut();
            assert_eq!(
                call_fn(
                    &sp3_handle,
                    rows.as_ptr(),
                    rows.len(),
                    true,
                    &policy,
                    &mut batch
                ),
                SidereonStatus::Ok
            );
            let bits = |solution: &ReceiverSolution| {
                [
                    solution.position.x_m,
                    solution.position.y_m,
                    solution.position.z_m,
                ]
                .map(f64::to_bits)
            };
            for (index, row) in rows.iter().enumerate() {
                let core = &core_epochs[usize::from(index == rows.len() - 1)];
                let want = sidereon_core::positioning::solve_with_policy(
                    &sp3_handle.inner,
                    core,
                    true,
                    solve_policy_from_c("test", &row.base.policy).unwrap(),
                );
                let got = (&*batch).inner[index].as_ref();
                assert_eq!(got.is_ok(), want.is_ok(), "row {index}");
                assert_eq!(got.is_ok(), index == 0 || index >= 5, "row {index}");
                if let (Ok(got), Ok(want)) = (got, want) {
                    assert_eq!(bits(got), bits(&want), "row {index}");
                }
            }
            sidereon_spp_batch_free(batch);

            // Two policies that differ cannot both apply; the same one twice can.
            let mut batch = ptr::null_mut();
            assert_eq!(
                call_fn(&sp3_handle, &pdop, 1, true, &other, &mut batch),
                SidereonStatus::InvalidArgument
            );
            assert!(batch.is_null());
            let mut same = row0;
            same.base.policy = other;
            assert_eq!(
                call_fn(&sp3_handle, &same, 1, true, &other, &mut batch),
                SidereonStatus::Ok
            );
            assert!((&*batch).inner[0].is_ok());
            sidereon_spp_batch_free(batch);
        }
        // The V2 rows go the same way.
        let mut v2 = [row0.base, pdop.base];
        v2[0].base.ionosphere = false;
        let mut batch = ptr::null_mut();
        assert_eq!(
            sidereon_solve_spp_batch_serial(
                &sp3_handle,
                v2.as_ptr(),
                v2.len(),
                true,
                &policy,
                &mut batch,
            ),
            SidereonStatus::Ok
        );
        assert!((&*batch).inner[0].is_ok() && (&*batch).inner[1].is_err());
        sidereon_spp_batch_free(batch);
    }
}

#[test]
fn a_cost_beyond_binary64_is_named_in_the_error() {
    use trust_region_least_squares::trf::OutOfRange;
    let solve = |a: [f64; 3], b: [f64; 3], options: Option<&SidereonTrlsSolveOptionsV1>| {
        let x0 = [0.1];
        let mut input = std::mem::MaybeUninit::uninit();
        let mut handle: *mut SidereonTrlsSolution = ptr::null_mut();
        unsafe {
            assert_eq!(
                sidereon_data_problem_init(SidereonTrlsKind::Linear as u32, input.as_mut_ptr()),
                SidereonStatus::Ok
            );
            let mut input = input.assume_init();
            input.a = a.as_ptr();
            input.a_len = a.len();
            input.b = b.as_ptr();
            input.b_len = b.len();
            input.m = 3;
            input.n = 1;
            input.x0 = x0.as_ptr();
            input.x0_len = x0.len();
            let parsed = data_problem_from_c("test", &input).unwrap();
            let (status, expected) = match options {
                Some(options) => (
                    sidereon_solve_data_problem_with_options(&input, options, &mut handle),
                    solve_model_with_host_and_options(
                        &parsed.kind,
                        &parsed.x0,
                        &NetlibNumerics,
                        &parsed.options().into(),
                    ),
                ),
                None => (
                    sidereon_solve_data_problem(&input, &mut handle),
                    core_solve_data_problem(&parsed),
                ),
            };
            match expected {
                Ok(expected) => {
                    assert_eq!(status, SidereonStatus::Ok);
                    let cost = (*handle).inner.cost;
                    assert_eq!(cost.to_bits(), expected.cost.to_bits());
                    sidereon_trls_solution_free(handle);
                    Some(cost)
                }
                Err(error) => {
                    assert_eq!(status, SidereonStatus::Solve);
                    assert!(handle.is_null());
                    assert_eq!(error.out_of_range(), Some(OutOfRange::InitialCost));
                    let (_, payload) =
                        crate::engine_error::snapshot_engine_error_for_test().unwrap();
                    let detail: serde_json::Value = serde_json::from_str(&payload).unwrap();
                    assert_eq!(detail["error"]["kind"], "backend");
                    let reason = &detail["error"]["fields"]["cause"]["fields"]["reason"];
                    assert_eq!(reason, &serde_json::json!(error.to_string()));
                    None
                }
            }
        }
    };
    let options = sidereon_trls_solve_options_v1_default();
    // Every finite difference is zero, so the solve ends where it starts, with the
    // cost it cannot state.
    let (a, b) = ([1.0, 2.0, 3.0], [1e160; 3]);
    assert_eq!(solve(a, b, None), None);
    assert_eq!(solve(a, b, Some(&options)), None);
    // The minimum has a cost within binary64, the start has none.
    let (a, b) = ([1e160, 2e160, 3e160], [4e159, 8e159, 1.2e160]);
    assert!(solve(a, b, None).unwrap().is_finite());
    assert!(solve(a, b, Some(&options)).unwrap().is_finite());
}

/// The errors of the engine are built here, not provoked by a solve.
#[cfg(test)]
mod ppp_status_tests {
    use super::*;
    use sidereon_core::astro::time::DegradeReason;
    use sidereon_core::positioning::SppError;
    use sidereon_core::precise_positioning::{FixedSolveError, FloatSolveError, PppAutoInitError};

    #[test]
    fn ut1_outside_its_table_has_one_status() {
        let float = || FloatSolveError::Ut1OutsideCoverage(DegradeReason::AfterCoverage);
        let fixed = || FixedSolveError::Float(float());
        let start = PppAutoInitError::CodeSeedFailed {
            epoch_index: 0,
            source: SppError::Ut1OutsideCoverage(DegradeReason::AfterCoverage),
        };
        for status in [
            map_ppp_float_core_error("test", &float()),
            map_ppp_fixed_core_error("test", &fixed()),
            map_ppp_facade_error("test", &sidereon::Error::PppFloat(float()), String::new()),
            map_ppp_facade_error("test", &sidereon::Error::PppFixed(fixed()), String::new()),
            ppp_auto_init_status(&PppAutoInitError::Float(float())),
            ppp_auto_init_status(&PppAutoInitError::Fixed(fixed())),
            ppp_auto_init_status(&start),
        ] {
            assert_eq!(status, SidereonStatus::Ut1OutsideCoverage);
        }
    }
}
