//! Estimation strategies: which model and which linear solver a solve takes.

use super::*;
use crate::ephemeris_source::SourceArg;
use crate::positioning_source::SidereonSolverRecipe;
use crate::spp::SidereonSppInputsV3;
use sidereon_core::estimation::recipe::{
    AmbiguityIdPolicy, DifferencingMode, EstimationRecipe, FrameRecipe, NormalRecipe,
    PartialResolution, RangeRecipe, ReferenceTarget, ResidualNormRecipe, SagnacRecipe, ScreenKind,
    SolverRecipe, StrategyId, Technique,
};
use sidereon_core::estimation::{
    estimate, EstimateError, EstimateInput, EstimateOptions, EstimateOutput, ResolvedStrategy,
};

/// What a strategy estimates.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidereonEstimationTechnique {
    /// A single-point position.
    Spp = 0,
    /// A baseline from double differences.
    Rtk = 1,
    /// A precise point position.
    Ppp = 2,
}

/// The program whose results a reference strategy reproduces.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidereonEstimationTarget {
    /// Skyfield, for single-point positions.
    Skyfield = 0,
    /// RTKLIB, for baselines.
    Rtklib = 1,
    /// SciPy. No technique has this strategy; it is refused.
    Scipy = 2,
    /// The frozen results of the engine, for precise point positions.
    PppOracle = 3,
    /// The own solver with operations in a fixed order, for single-point
    /// positions.
    OwnedDeterministic = 4,
}

/// How the transmission time and the range of a satellite are formed.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidereonEstimationRange {
    /// Transmission time from the pseudorange, as RTKLIB places it.
    RtklibSatpossPseudorange = 0,
    /// Transmission time by a fixed number of light-time steps from the measured
    /// pseudorange.
    SppMeasuredPseudorangeFixedIter = 1,
    /// Transmission time by a fixed number of light-time steps, rounded to a
    /// microsecond.
    ObservableRoundedMicrosecondFixedIter = 2,
    /// Stated satellite positions with the first-order correction for the
    /// rotation of the Earth.
    RtkProvidedTxFirstOrderSagnac = 3,
    /// Light time until it settles, with the rotation of the Earth in closed
    /// form.
    CanonicalLightTimeClosedFormSagnac = 4,
}

/// How the rotation of the Earth during the flight of the signal enters.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidereonEstimationSagnac {
    /// Rotation of the satellite position about the axis of the Earth.
    ClosedFormZRotation = 0,
    /// First-order range correction as in RTKLIB.
    RtklibFirstOrderScalar = 1,
    /// Not at all.
    Off = 2,
}

/// How the local frame at the receiver is formed.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidereonEstimationFrame {
    /// Geodetic position by three steps in astronomical units, as in Skyfield.
    SppSkyfieldAuThreeIter = 0,
    /// East, north and up as for a DOP.
    DopEnuRotation = 1,
    /// Geodetic position on WGS84 in meters.
    CanonicalWgs84 = 2,
}

/// How the normal equations are formed.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidereonEstimationNormal {
    /// Weighted residuals with finite differences.
    SppWeightedResidualFiniteDifference = 0,
    /// Blocks of double differences, the first of equal pivots.
    RtkDoubleDifferenceBlockFirstTie = 1,
    /// A dense matrix, the last of equal pivots.
    PppDenseLastTie = 2,
    /// Square root of the information matrix.
    CanonicalSquareRoot = 3,
}

/// Which check of the residuals belongs to a strategy.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidereonEstimationScreen {
    /// Chi-square test of a single-point position.
    RaimChiSquare = 0,
    /// Check of the residuals of a fixed baseline.
    RtkFixedResidualValidation = 1,
    /// Leaving out one observation of a precise point position at a time.
    PppFloatLeaveOneOut = 2,
}

/// How a check of the residuals normalizes them.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidereonEstimationResidualNorm {
    /// Not one by one.
    None = 0,
    /// Residual over its standard deviation.
    RtkInverseSigmaResidual = 1,
    /// Magnitude of the residual over its standard deviation.
    PppInverseSigmaMagnitude = 2,
}

/// Which differences the integer ambiguities belong to.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidereonEstimationDifferencing {
    /// Double differences with one reference satellite for each constellation.
    DoubleDifferencePerSystemReference = 0,
    /// No differences.
    Undifferenced = 1,
}

/// The name of a strategy. Initialize it with
/// sidereon_estimation_strategy_reference or
/// sidereon_estimation_strategy_canonical.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SidereonEstimationStrategy {
    /// Whether this is the canonical model: the most rigorous one, which
    /// reproduces no other program.
    pub canonical: bool,
    /// SidereonEstimationTechnique code.
    pub technique: u32,
    /// SidereonEstimationTarget code. A canonical strategy has no target and
    /// refuses one other than 0.
    pub target: u32,
}

/// What a strategy consists of.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SidereonEstimationRecipe {
    /// SidereonEstimationRange code.
    pub range: u32,
    /// SidereonEstimationSagnac code.
    pub sagnac: u32,
    /// SidereonEstimationFrame code.
    pub frame: u32,
    /// SidereonEstimationNormal code.
    pub normal: u32,
    /// SidereonSolverRecipe code.
    pub solver: u32,
    /// SidereonEstimationScreen code.
    pub screen: u32,
    /// SidereonEstimationResidualNorm code of the screen.
    pub residual_norm: u32,
}

/// How a strategy resolves integer ambiguities.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SidereonEstimationAmbiguityPolicy {
    /// Whether the technique has integer ambiguities at all; a single-point
    /// position has none and the other fields are 0.
    pub present: bool,
    /// SidereonEstimationDifferencing code.
    pub differencing: u32,
    /// Whether constellations can be left out of the integer search.
    pub float_only_gating: bool,
    /// Whether a part of the ambiguities may be fixed.
    pub partial: bool,
    /// Fewest ambiguities of such a part.
    pub partial_min_ambiguities: usize,
    /// Least ratio that accepts an integer solution; 0 where there is no ratio test.
    pub ratio_threshold: f64,
}

fn technique_code(technique: Technique) -> u32 {
    match technique {
        Technique::Spp => SidereonEstimationTechnique::Spp as u32,
        Technique::Rtk => SidereonEstimationTechnique::Rtk as u32,
        Technique::Ppp => SidereonEstimationTechnique::Ppp as u32,
    }
}

fn target_code(target: ReferenceTarget) -> u32 {
    match target {
        ReferenceTarget::Skyfield => SidereonEstimationTarget::Skyfield as u32,
        ReferenceTarget::Rtklib => SidereonEstimationTarget::Rtklib as u32,
        ReferenceTarget::Scipy => SidereonEstimationTarget::Scipy as u32,
        ReferenceTarget::PppOracle => SidereonEstimationTarget::PppOracle as u32,
        ReferenceTarget::OwnedDeterministic => SidereonEstimationTarget::OwnedDeterministic as u32,
    }
}

fn solver_code(solver: SolverRecipe) -> u32 {
    match solver {
        SolverRecipe::OwnedDeterministicTrf => SidereonSolverRecipe::OwnedDeterministicTrf as u32,
        SolverRecipe::NalgebraTrfLegacy => SidereonSolverRecipe::NalgebraTrfLegacy as u32,
        SolverRecipe::FlatGaussianFirstTie => SidereonSolverRecipe::FlatGaussianFirstTie as u32,
        SolverRecipe::DenseGaussianLastTie => SidereonSolverRecipe::DenseGaussianLastTie as u32,
        SolverRecipe::ScipyHostLapackReference => {
            SidereonSolverRecipe::ScipyHostLapackReference as u32
        }
        SolverRecipe::OwnedDeterministicCholesky => {
            SidereonSolverRecipe::OwnedDeterministicCholesky as u32
        }
    }
}

fn recipe_to_c(recipe: &EstimationRecipe, screens: &[ScreenKind]) -> SidereonEstimationRecipe {
    // Every technique has one check of the residuals.
    let screen = screens[0];
    SidereonEstimationRecipe {
        range: match recipe.range {
            RangeRecipe::RtklibSatpossPseudorange => {
                SidereonEstimationRange::RtklibSatpossPseudorange as u32
            }
            RangeRecipe::SppMeasuredPseudorangeFixedIter => {
                SidereonEstimationRange::SppMeasuredPseudorangeFixedIter as u32
            }
            RangeRecipe::ObservableRoundedMicrosecondFixedIter => {
                SidereonEstimationRange::ObservableRoundedMicrosecondFixedIter as u32
            }
            RangeRecipe::RtkProvidedTxFirstOrderSagnac => {
                SidereonEstimationRange::RtkProvidedTxFirstOrderSagnac as u32
            }
            RangeRecipe::CanonicalLightTimeClosedFormSagnac => {
                SidereonEstimationRange::CanonicalLightTimeClosedFormSagnac as u32
            }
        },
        sagnac: match recipe.sagnac {
            SagnacRecipe::ClosedFormZRotation => {
                SidereonEstimationSagnac::ClosedFormZRotation as u32
            }
            SagnacRecipe::RtklibFirstOrderScalar => {
                SidereonEstimationSagnac::RtklibFirstOrderScalar as u32
            }
            SagnacRecipe::Off => SidereonEstimationSagnac::Off as u32,
        },
        frame: match recipe.frame {
            FrameRecipe::SppSkyfieldAuThreeIter => {
                SidereonEstimationFrame::SppSkyfieldAuThreeIter as u32
            }
            FrameRecipe::DopEnuRotation => SidereonEstimationFrame::DopEnuRotation as u32,
            FrameRecipe::CanonicalWgs84 => SidereonEstimationFrame::CanonicalWgs84 as u32,
        },
        normal: match recipe.normal {
            NormalRecipe::SppWeightedResidualFiniteDifference => {
                SidereonEstimationNormal::SppWeightedResidualFiniteDifference as u32
            }
            NormalRecipe::RtkDoubleDifferenceBlockFirstTie => {
                SidereonEstimationNormal::RtkDoubleDifferenceBlockFirstTie as u32
            }
            NormalRecipe::PppDenseLastTie => SidereonEstimationNormal::PppDenseLastTie as u32,
            NormalRecipe::CanonicalSquareRoot => {
                SidereonEstimationNormal::CanonicalSquareRoot as u32
            }
        },
        solver: solver_code(recipe.solver),
        screen: match screen {
            ScreenKind::RaimChiSquare => SidereonEstimationScreen::RaimChiSquare,
            ScreenKind::RtkFixedResidualValidation => {
                SidereonEstimationScreen::RtkFixedResidualValidation
            }
            ScreenKind::PppFloatLeaveOneOut => SidereonEstimationScreen::PppFloatLeaveOneOut,
        } as u32,
        residual_norm: match screen.residual_norm() {
            None => SidereonEstimationResidualNorm::None,
            Some(ResidualNormRecipe::RtkInverseSigmaResidual) => {
                SidereonEstimationResidualNorm::RtkInverseSigmaResidual
            }
            Some(ResidualNormRecipe::PppInverseSigmaMagnitude) => {
                SidereonEstimationResidualNorm::PppInverseSigmaMagnitude
            }
        } as u32,
    }
}

fn policy_to_c(policy: Option<AmbiguityIdPolicy>) -> SidereonEstimationAmbiguityPolicy {
    let Some(policy) = policy else {
        return SidereonEstimationAmbiguityPolicy {
            present: false,
            differencing: 0,
            float_only_gating: false,
            partial: false,
            partial_min_ambiguities: 0,
            ratio_threshold: 0.0,
        };
    };
    let (partial, partial_min_ambiguities) = match policy.partial {
        PartialResolution::Disabled => (false, 0),
        PartialResolution::Exhaustive { min_ambiguities } => (true, min_ambiguities),
    };
    SidereonEstimationAmbiguityPolicy {
        present: true,
        differencing: match policy.differencing {
            DifferencingMode::DoubleDifferencePerSystemReference => {
                SidereonEstimationDifferencing::DoubleDifferencePerSystemReference
            }
            DifferencingMode::Undifferenced => SidereonEstimationDifferencing::Undifferenced,
        } as u32,
        float_only_gating: policy.float_only_gating,
        partial,
        partial_min_ambiguities,
        ratio_threshold: policy.ratio_threshold,
    }
}

fn technique_from_c(fn_name: &str, code: u32) -> Result<Technique, SidereonStatus> {
    [Technique::Spp, Technique::Rtk, Technique::Ppp]
        .into_iter()
        .find(|technique| technique_code(*technique) == code)
        .ok_or_else(|| {
            extra_invalid_arg(
                fn_name,
                format!("unknown SidereonEstimationTechnique {code}"),
            )
        })
}

/// The strategy of a name, which the engine has.
unsafe fn resolved(
    fn_name: &str,
    strategy: *const SidereonEstimationStrategy,
) -> Result<ResolvedStrategy, SidereonStatus> {
    let raw = require_ref(strategy, fn_name, "strategy")?;
    let technique = technique_from_c(fn_name, raw.technique)?;
    let id = if raw.canonical {
        reject_unused(
            fn_name,
            "a reference strategy",
            &[("strategy.target", raw.target != 0)],
        )?;
        StrategyId::Canonical { technique }
    } else {
        let target = [
            ReferenceTarget::Skyfield,
            ReferenceTarget::Rtklib,
            ReferenceTarget::Scipy,
            ReferenceTarget::PppOracle,
            ReferenceTarget::OwnedDeterministic,
        ]
        .into_iter()
        .find(|target| target_code(*target) == raw.target)
        .ok_or_else(|| {
            extra_invalid_arg(
                fn_name,
                format!("unknown SidereonEstimationTarget {}", raw.target),
            )
        })?;
        StrategyId::Reference { technique, target }
    };
    ResolvedStrategy::resolve(id)
        .map_err(|_| extra_invalid_arg(fn_name, format!("the engine has no strategy {id:?}")))
}

/// The strategy of a name for one technique.
unsafe fn strategy_for(
    fn_name: &str,
    strategy: *const SidereonEstimationStrategy,
    technique: Technique,
) -> Result<StrategyId, SidereonStatus> {
    let resolved = resolved(fn_name, strategy)?;
    if resolved.technique != technique {
        return Err(extra_invalid_arg(
            fn_name,
            format!(
                "the strategy is for {:?}, not for {technique:?}",
                resolved.technique
            ),
        ));
    }
    Ok(resolved.id)
}

/// Name the strategy that the solves of a technique take without a stated one.
///
/// Safety: out_strategy must point to a SidereonEstimationStrategy.
#[no_mangle]
pub unsafe extern "C" fn sidereon_estimation_strategy_reference(
    technique: u32,
    out_strategy: *mut SidereonEstimationStrategy,
) -> SidereonStatus {
    const OP: &str = "sidereon_estimation_strategy_reference";
    clear_outputs!([out_strategy], []);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_strategy, OP, "out_strategy"));
        let id = match c_try!(technique_from_c(OP, technique)) {
            Technique::Spp => StrategyId::spp_reference(),
            Technique::Rtk => StrategyId::rtk_reference(),
            Technique::Ppp => StrategyId::ppp_reference(),
        };
        if let StrategyId::Reference { target, .. } = id {
            *out = SidereonEstimationStrategy {
                canonical: false,
                technique,
                target: target_code(target),
            };
        }
        SidereonStatus::Ok
    })
}

/// Name the canonical strategy of a technique.
///
/// Safety: out_strategy must point to a SidereonEstimationStrategy.
#[no_mangle]
pub unsafe extern "C" fn sidereon_estimation_strategy_canonical(
    technique: u32,
    out_strategy: *mut SidereonEstimationStrategy,
) -> SidereonStatus {
    const OP: &str = "sidereon_estimation_strategy_canonical";
    clear_outputs!([out_strategy], []);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_strategy, OP, "out_strategy"));
        c_try!(technique_from_c(OP, technique));
        *out = SidereonEstimationStrategy {
            canonical: true,
            technique,
            target: 0,
        };
        SidereonStatus::Ok
    })
}

/// Tell what a strategy consists of. A name the engine has no strategy for is
/// refused.
///
/// Safety: strategy must point to a SidereonEstimationStrategy and out_recipe
/// to a SidereonEstimationRecipe.
#[no_mangle]
pub unsafe extern "C" fn sidereon_estimation_strategy_recipe(
    strategy: *const SidereonEstimationStrategy,
    out_recipe: *mut SidereonEstimationRecipe,
) -> SidereonStatus {
    const OP: &str = "sidereon_estimation_strategy_recipe";
    clear_outputs!([out_recipe], [strategy]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_recipe, OP, "out_recipe"));
        let resolved = c_try!(resolved(OP, strategy));
        *out = recipe_to_c(&resolved.recipe, resolved.screens);
        SidereonStatus::Ok
    })
}

/// The threshold of a ratio test is 0 or at least 1, as in the solves that take it.
fn check_ratio_threshold(fn_name: &str, ratio_threshold: f64) -> Result<(), SidereonStatus> {
    if ratio_threshold == 0.0 || (ratio_threshold.is_finite() && ratio_threshold >= 1.0) {
        return Ok(());
    }
    Err(extra_invalid_arg(
        fn_name,
        format!("ratio_threshold must be 0 or at least 1, not {ratio_threshold}"),
    ))
}

/// Tell how a strategy resolves integer ambiguities with a ratio threshold and,
/// for a baseline, the fewest ambiguities of a part that may be fixed.
///
/// ratio_threshold is 0, which turns the ratio test off, or at least 1. A value between
/// them, a negative one and one that is not finite are refused.
///
/// Safety: strategy must point to a SidereonEstimationStrategy and out_policy
/// to a SidereonEstimationAmbiguityPolicy.
#[no_mangle]
pub unsafe extern "C" fn sidereon_estimation_strategy_ambiguity_policy(
    strategy: *const SidereonEstimationStrategy,
    ratio_threshold: f64,
    partial_min_ambiguities: usize,
    out_policy: *mut SidereonEstimationAmbiguityPolicy,
) -> SidereonStatus {
    const OP: &str = "sidereon_estimation_strategy_ambiguity_policy";
    clear_outputs!([out_policy], [strategy]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_policy, OP, "out_policy"));
        let resolved = c_try!(resolved(OP, strategy));
        c_try!(check_ratio_threshold(OP, ratio_threshold));
        *out = policy_to_c(resolved.ambiguity_id_policy(ratio_threshold, partial_min_ambiguities));
        SidereonStatus::Ok
    })
}

/// Tell how the baseline solve that takes one epoch at a time resolves integer
/// ambiguities with a ratio threshold: 0, which turns the ratio test off, or at least 1.
/// A value between them, a negative one and one that is not finite are refused.
///
/// Safety: out_policy must point to a SidereonEstimationAmbiguityPolicy.
#[no_mangle]
pub unsafe extern "C" fn sidereon_estimation_sequential_ambiguity_policy(
    ratio_threshold: f64,
    out_policy: *mut SidereonEstimationAmbiguityPolicy,
) -> SidereonStatus {
    const OP: &str = "sidereon_estimation_sequential_ambiguity_policy";
    clear_outputs!([out_policy], []);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_policy, OP, "out_policy"));
        c_try!(check_ratio_threshold(OP, ratio_threshold));
        *out = policy_to_c(Some(AmbiguityIdPolicy::rtk_sequential(ratio_threshold)));
        SidereonStatus::Ok
    })
}

/// Solve one position over any ephemeris source under a stated strategy.
/// inputs and nequick_g_arithmetic follow sidereon_solve_spp_with_solver.
///
/// Safety: source must be a live reference; inputs must point to a valid
/// SidereonSppInputsV3; strategy must point to a SidereonEstimationStrategy;
/// out_solution must point to a handle pointer. Release the solution with
/// sidereon_spp_solution_free.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_spp_with_strategy(
    source: *const SidereonEphemerisSourceRef,
    inputs: *const SidereonSppInputsV3,
    strategy: *const SidereonEstimationStrategy,
    nequick_g_arithmetic: u32,
    out_solution: *mut *mut SidereonSppSolution,
) -> SidereonStatus {
    const OP: &str = "sidereon_solve_spp_with_strategy";
    clear_outputs!(
        [out_solution],
        [source, inputs, strategy],
        [crate::source_ranges(source)]
    );
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_solution, OP, "out_solution"));
        let strategy = c_try!(strategy_for(OP, strategy, Technique::Spp));
        c_try!(crate::positioning_source::solve_spp_stated(
            OP,
            source,
            inputs,
            nequick_g_arithmetic,
            out,
            |source, inputs, with_geodetic, policy| {
                let input = EstimateInput::Spp {
                    eph: source,
                    inputs,
                    with_geodetic,
                    policy,
                };
                match estimate(input, EstimateOptions::new(strategy)) {
                    Ok(EstimateOutput::Spp(solution)) => Ok(*solution),
                    Err(EstimateError::Spp(error)) => Err(error),
                    _ => unreachable!("the strategy was checked"),
                }
            },
        ));
        SidereonStatus::Ok
    })
}

/// Solve a float baseline under a stated strategy. config and the result follow
/// sidereon_solve_rtk_float.
///
/// Safety: config must point to a valid SidereonRtkFloatConfig; strategy must
/// point to a SidereonEstimationStrategy; out_solution must point to a handle
/// pointer.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_rtk_float_with_strategy(
    config: *const SidereonRtkFloatConfig,
    strategy: *const SidereonEstimationStrategy,
    out_solution: *mut *mut SidereonRtkFloatSolution,
) -> SidereonStatus {
    const OP: &str = "sidereon_solve_rtk_float_with_strategy";
    clear_outputs!([out_solution], [config, strategy]);
    let strategy = c_try!(ffi_boundary(OP, Err(SidereonStatus::Panic), || {
        strategy_for(OP, strategy, Technique::Rtk)
    }));
    crate::solve::solve_rtk_float_impl(OP, Some(strategy), config, out_solution)
}

/// Solve a fixed baseline under a stated strategy. config and the result follow
/// sidereon_solve_rtk_fixed.
///
/// Safety: config must point to a valid SidereonRtkFixedConfig; strategy must
/// point to a SidereonEstimationStrategy; out_solution must point to a handle
/// pointer.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_rtk_fixed_with_strategy(
    config: *const SidereonRtkFixedConfig,
    strategy: *const SidereonEstimationStrategy,
    out_solution: *mut *mut SidereonRtkFixedSolution,
) -> SidereonStatus {
    const OP: &str = "sidereon_solve_rtk_fixed_with_strategy";
    clear_outputs!([out_solution], [config, strategy]);
    let strategy = c_try!(ffi_boundary(OP, Err(SidereonStatus::Panic), || {
        strategy_for(OP, strategy, Technique::Rtk)
    }));
    crate::solve::solve_rtk_fixed_impl(OP, Some(strategy), config, out_solution)
}

/// Solve a float precise point position over any ephemeris source under a stated
/// strategy. The other arguments and the result follow
/// sidereon_solve_ppp_float_with_source.
///
/// Safety: source must be a live reference; config must be readable;
/// correction_lookup must be NULL or a live handle; strategy must point to a
/// SidereonEstimationStrategy; out_solution must point to a handle pointer.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_ppp_float_with_strategy(
    source: *const SidereonEphemerisSourceRef,
    config: *const SidereonPppFloatConfigV2,
    correction_lookup: *const SidereonPppCorrectionLookup,
    strategy: *const SidereonEstimationStrategy,
    out_solution: *mut *mut SidereonPppFloatSolution,
) -> SidereonStatus {
    const OP: &str = "sidereon_solve_ppp_float_with_strategy";
    clear_outputs!(
        [out_solution],
        [source, config, correction_lookup, strategy],
        [crate::source_ranges(source)]
    );
    let strategy = c_try!(ffi_boundary(OP, Err(SidereonStatus::Panic), || {
        strategy_for(OP, strategy, Technique::Ppp)
    }));
    crate::solve::solve_ppp_float_impl(
        OP,
        Some(strategy),
        SourceArg::Any(source),
        config,
        correction_lookup,
        out_solution,
    )
}

/// Fix the ambiguities of a float solution over any ephemeris source under a
/// stated strategy. The other arguments and the result follow
/// sidereon_solve_ppp_fixed_with_source.
///
/// Safety: source must be a live reference; float_solution must be a live
/// handle; config must be readable; correction_lookup must be NULL or a live
/// handle; strategy must point to a SidereonEstimationStrategy; out_solution
/// must point to a handle pointer.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_ppp_fixed_with_strategy(
    source: *const SidereonEphemerisSourceRef,
    float_solution: *const SidereonPppFloatSolution,
    config: *const SidereonPppFixedConfigV2,
    correction_lookup: *const SidereonPppCorrectionLookup,
    strategy: *const SidereonEstimationStrategy,
    out_solution: *mut *mut SidereonPppFixedSolution,
) -> SidereonStatus {
    const OP: &str = "sidereon_solve_ppp_fixed_with_strategy";
    clear_outputs!(
        [out_solution],
        [source, float_solution, config, correction_lookup, strategy],
        [crate::source_ranges(source)]
    );
    let strategy = c_try!(ffi_boundary(OP, Err(SidereonStatus::Panic), || {
        strategy_for(OP, strategy, Technique::Ppp)
    }));
    crate::solve::solve_ppp_fixed_impl(
        OP,
        Some(strategy),
        SourceArg::Any(source),
        float_solution,
        config,
        correction_lookup,
        out_solution,
    )
}
