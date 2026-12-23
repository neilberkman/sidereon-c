use super::*;
use crate::engine_error::{
    engine_error_operation_boundary, record_engine_error, SidereonEngineErrorFamily,
};
use serde_json::json;
use trust_region_least_squares::lsq_linear::{
    lsq_linear_bvls, BvlsOptions, BvlsResult, LeastSquaresStart, LinearLeastSquaresError,
};
use trust_region_least_squares::nnls::{nnls_with_options, NnlsOptions, NnlsResult};
use trust_region_least_squares::qp::{
    solve_dense_qp, QpConstraint, QpError, QpOptions, QpResult, QpStatus,
};

/// Row-major design matrix and right-hand side for a dense linear fit.
#[repr(C)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub struct SidereonDenseLinearProblem {
    pub a: *const f64,
    pub b: *const f64,
    pub rows: usize,
    pub columns: usize,
}

#[repr(C)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub struct SidereonLinearLeastSquaresOptionsV1 {
    /// Optimality and relative cost tolerance of the steps in binary64. It does
    /// not change the minimum.
    pub tolerance: f64,
    /// Zero sets no limit: steps with exact decisions follow where the default
    /// number of iterations does not suffice.
    pub max_iterations: u64,
    /// Optional warm-start parameters of length columns.
    pub start_parameters: *const f64,
    /// Optional warm-start active mask of length columns. Supply only one
    /// start. Mask values are -1 lower bound, 0 free, and 1 upper bound.
    pub start_active_mask: *const i8,
}

#[no_mangle]
pub extern "C" fn sidereon_linear_least_squares_options_v1_default(
) -> SidereonLinearLeastSquaresOptionsV1 {
    SidereonLinearLeastSquaresOptionsV1 {
        tolerance: BvlsOptions::default().tol,
        max_iterations: 0,
        start_parameters: ptr::null(),
        start_active_mask: ptr::null(),
    }
}

enum LinearFit {
    Bvls(BvlsResult),
    Nnls(NnlsResult),
}

/// Owned result of BVLS or NNLS. Release with sidereon_linear_least_squares_free.
pub struct SidereonLinearLeastSquares {
    inner: LinearFit,
}

#[repr(C)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub struct SidereonLinearLeastSquaresSummary {
    /// 0 for BVLS and 1 for NNLS.
    pub kind: u32,
    pub factorizations: u64,
    /// BVLS-only fields.
    pub cost: f64,
    pub optimality: f64,
    pub iterations: u64,
    /// BVLS status: 0 budget, 1 optimality, 2 cost change, 3 unconstrained.
    pub status: u8,
    /// NNLS-only residual norm.
    pub residual_norm: f64,
}

fn linear_error(op: &str, error: LinearLeastSquaresError) -> SidereonStatus {
    let (kind, fields, status) = match &error {
        LinearLeastSquaresError::InvalidArgument { argument, reason } => (
            "invalid_argument",
            json!({"argument": argument, "reason": reason}),
            SidereonStatus::InvalidArgument,
        ),
        LinearLeastSquaresError::NumericalFailure { operation } => (
            "numerical_failure",
            json!({"operation": operation}),
            SidereonStatus::Solve,
        ),
        LinearLeastSquaresError::IterationLimit { limit } => (
            "iteration_limit",
            json!({"limit": limit}),
            SidereonStatus::Solve,
        ),
        _ => ("unknown", json!({}), SidereonStatus::Solve),
    };
    record_engine_error(
        SidereonEngineErrorFamily::Trls,
        op,
        json!({"kind": kind, "fields": fields}),
    );
    set_last_error(format!("{op}: {error}"));
    status
}

const MAX_F64_SLICE_LEN: usize = isize::MAX as usize / size_of::<f64>();

fn linear_invalid_arg(op: &str, argument: &'static str, reason: &'static str) -> SidereonStatus {
    linear_error(
        op,
        LinearLeastSquaresError::InvalidArgument { argument, reason },
    )
}

fn qp_invalid_arg(op: &str, argument: &'static str, reason: &'static str) -> SidereonStatus {
    qp_error(op, QpError::InvalidArgument { argument, reason })
}

fn checked_limit_with_cap(
    value: u64,
    max_limit: u64,
    on_overflow: impl FnOnce() -> SidereonStatus,
) -> Result<usize, SidereonStatus> {
    if value > max_limit {
        return Err(on_overflow());
    }
    usize::try_from(value).map_err(|_| on_overflow())
}

#[repr(C)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub struct SidereonNnlsOptionsV1 {
    /// Zero sets no limit: steps with exact decisions follow where the default
    /// number of iterations does not suffice.
    pub max_iterations: u64,
    /// Optional warm-start parameters of length columns.
    pub start_parameters: *const f64,
    /// Optional warm-start active mask of length columns. Supply only one
    /// start. Mask values are -1 lower bound and 0 free.
    pub start_active_mask: *const i8,
}

#[no_mangle]
pub extern "C" fn sidereon_nnls_options_v1_default() -> SidereonNnlsOptionsV1 {
    SidereonNnlsOptionsV1 {
        max_iterations: 0,
        start_parameters: ptr::null(),
        start_active_mask: ptr::null(),
    }
}

unsafe fn linear_start_from_c(
    op: &str,
    cols: usize,
    start_parameters: *const f64,
    start_active_mask: *const i8,
) -> Result<Option<LeastSquaresStart>, SidereonStatus> {
    match (start_parameters.is_null(), start_active_mask.is_null()) {
        (true, true) => Ok(None),
        (false, true) => Ok(Some(LeastSquaresStart::Parameters(
            require_slice(start_parameters, cols, op, "start parameters")?.to_vec(),
        ))),
        (true, false) => Ok(Some(LeastSquaresStart::ActiveMask(
            require_slice(start_active_mask, cols, op, "start active mask")?.to_vec(),
        ))),
        (false, false) => Err(linear_invalid_arg(
            op,
            "start",
            "supply only one starting point",
        )),
    }
}

type DenseLinearProblemView<'a> = (&'a [f64], &'a [f64], usize, usize);

unsafe fn dense_linear_problem_from_c<'a>(
    op: &str,
    problem: *const SidereonDenseLinearProblem,
) -> Result<DenseLinearProblemView<'a>, SidereonStatus> {
    let problem = require_ref(problem, op, "problem")?;
    let (rows, cols) = (problem.rows, problem.columns);
    let a_len = rows
        .checked_mul(cols)
        .filter(|&len| len <= MAX_F64_SLICE_LEN)
        .ok_or_else(|| linear_invalid_arg(op, "a", "matrix size overflows platform capacity"))?;
    if rows > MAX_F64_SLICE_LEN {
        return Err(linear_invalid_arg(
            op,
            "b",
            "vector length overflows platform capacity",
        ));
    }
    if cols > MAX_F64_SLICE_LEN {
        return Err(linear_invalid_arg(
            op,
            "a",
            "column count overflows platform capacity",
        ));
    }
    let a = require_slice(problem.a, a_len, op, "a")?;
    let b = require_slice(problem.b, rows, op, "b")?;
    Ok((a, b, rows, cols))
}

/// Solve bounded-variable least squares. Bounds each contain columns values.
/// Infinite bounds omit that side. Equal finite bounds fix a parameter.
///
/// Parameters, residuals and cost are those of the exact minimizer for the given
/// doubles, each rounded once to the nearest double. If dependent columns leave
/// more than one minimizer, it is the one with the least sum of squares. The
/// result is not the minimum if a max_iterations other than zero ends the solve;
/// the status is then 0. A start changes only the work, and whether
/// max_iterations or the limit of work is reached.
///
/// A result beyond the range of binary64, or a solve beyond a fixed limit of work,
/// returns `SIDEREON_STATUS_SOLVE`. On one core, a design with independent columns
/// takes about 0.02 s for 100 parameters and 1 to 3 s for 500. If columns depend
/// on others up to rounding errors and the bounds leave both free, 200 parameters
/// can take 2 s and 400 can take 30 s. Such designs, and numbers that differ in
/// size by hundreds of orders of magnitude, can reach the limit of work. The solve
/// needs up to 8 times the memory of a large design.
#[no_mangle]
pub unsafe extern "C" fn sidereon_lsq_linear_bvls(
    problem: *const SidereonDenseLinearProblem,
    lb: *const f64,
    ub: *const f64,
    options: *const SidereonLinearLeastSquaresOptionsV1,
    out: *mut *mut SidereonLinearLeastSquares,
) -> SidereonStatus {
    const OP: &str = "sidereon_lsq_linear_bvls";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        *out = ptr::null_mut();
        let (a, b, rows, cols) = c_try!(dense_linear_problem_from_c(OP, problem));
        let lb = c_try!(require_slice(lb, cols, OP, "lb"));
        let ub = c_try!(require_slice(ub, cols, OP, "ub"));
        let mut core = BvlsOptions::default();
        if let Some(options) = options.as_ref() {
            let limit = c_try!(checked_limit_with_cap(
                options.max_iterations,
                usize::MAX as u64,
                || linear_invalid_arg(
                    OP,
                    "max_iterations",
                    "iteration limit exceeds platform capacity",
                ),
            ));
            let start = c_try!(linear_start_from_c(
                OP,
                cols,
                options.start_parameters,
                options.start_active_mask
            ));
            core = core
                .with_tol(options.tolerance)
                .with_max_iter((limit != 0).then_some(limit))
                .with_start(start);
        }
        let inner = c_try!(lsq_linear_bvls(a, b, rows, cols, lb, ub, &core)
            .map(LinearFit::Bvls)
            .map_err(|e| linear_error(OP, e)));
        write_boxed_handle(out, SidereonLinearLeastSquares { inner });
        SidereonStatus::Ok
    })
}

/// Solve nonnegative least squares with an optional warm start.
///
/// Parameters and residual norm are exact and rounded once as in
/// `sidereon_lsq_linear_bvls`, whose limits, times and memory apply here too. A
/// max_iterations other than zero that is reached is an error. A start changes
/// only the work, and whether max_iterations or the limit of work is reached.
#[no_mangle]
pub unsafe extern "C" fn sidereon_nnls(
    problem: *const SidereonDenseLinearProblem,
    options: *const SidereonNnlsOptionsV1,
    out: *mut *mut SidereonLinearLeastSquares,
) -> SidereonStatus {
    const OP: &str = "sidereon_nnls";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        *out = ptr::null_mut();
        let (a, b, rows, cols) = c_try!(dense_linear_problem_from_c(OP, problem));
        let core = if let Some(options) = options.as_ref() {
            let limit = c_try!(checked_limit_with_cap(
                options.max_iterations,
                usize::MAX as u64,
                || linear_invalid_arg(
                    OP,
                    "max_iterations",
                    "iteration limit exceeds platform capacity",
                ),
            ));
            let start = c_try!(linear_start_from_c(
                OP,
                cols,
                options.start_parameters,
                options.start_active_mask
            ));
            NnlsOptions::default()
                .with_max_iter((limit != 0).then_some(limit))
                .with_start(start)
        } else {
            NnlsOptions::default()
        };
        let inner = c_try!(nnls_with_options(a, b, rows, cols, &core)
            .map(LinearFit::Nnls)
            .map_err(|e| linear_error(OP, e)));
        write_boxed_handle(out, SidereonLinearLeastSquares { inner });
        SidereonStatus::Ok
    })
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_linear_least_squares_summary(
    solution: *const SidereonLinearLeastSquares,
    out: *mut SidereonLinearLeastSquaresSummary,
) -> SidereonStatus {
    const OP: &str = "sidereon_linear_least_squares_summary";
    clear_outputs!([out], [solution]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let fit = c_try!(require_ref(solution, OP, "solution"));
        let out = c_try!(require_out(out, OP, "out"));
        *out = match &fit.inner {
            LinearFit::Bvls(fit) => SidereonLinearLeastSquaresSummary {
                kind: 0,
                factorizations: fit.factorizations as u64,
                cost: fit.cost,
                optimality: fit.optimality,
                iterations: fit.nit as u64,
                status: fit.status as u8,
                residual_norm: 0.0,
            },
            LinearFit::Nnls(fit) => SidereonLinearLeastSquaresSummary {
                kind: 1,
                factorizations: fit.factorizations as u64,
                cost: 0.0,
                optimality: 0.0,
                iterations: 0,
                status: 0,
                residual_norm: fit.residual_norm,
            },
        };
        SidereonStatus::Ok
    })
}

/// Copy parameters (field 0) or BVLS residuals (field 1).
#[no_mangle]
pub unsafe extern "C" fn sidereon_linear_least_squares_values(
    solution: *const SidereonLinearLeastSquares,
    field: u32,
    out: *mut f64,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_linear_least_squares_values";
    clear_outputs!([out_written, out_required; out => len], [solution]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let fit = c_try!(require_ref(solution, OP, "solution"));
        let values = match (&fit.inner, field) {
            (LinearFit::Bvls(fit), 0) => &fit.x,
            (LinearFit::Bvls(fit), 1) => &fit.fun,
            (LinearFit::Nnls(fit), 0) => &fit.x,
            _ => return extra_invalid_arg(OP, "invalid solution field"),
        };
        c_try!(copy_prefix_to_c(
            OP,
            "out",
            values,
            out,
            len,
            out_written,
            out_required
        ));
        SidereonStatus::Ok
    })
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_linear_least_squares_active_mask(
    solution: *const SidereonLinearLeastSquares,
    out: *mut i8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_linear_least_squares_active_mask";
    clear_outputs!([out_written, out_required; out => len], [solution]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let fit = c_try!(require_ref(solution, OP, "solution"));
        let mask = match &fit.inner {
            LinearFit::Bvls(fit) => &fit.active_mask,
            LinearFit::Nnls(fit) => &fit.active_mask,
        };
        c_try!(copy_prefix_to_c(
            OP,
            "out",
            mask,
            out,
            len,
            out_written,
            out_required
        ));
        SidereonStatus::Ok
    })
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_linear_least_squares_free(
    solution: *mut SidereonLinearLeastSquares,
) {
    free_boxed(solution);
}

/// A row-major constraint matrix and right-hand side. A block with zero rows
/// can use null pointers.
#[repr(C)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub struct SidereonDenseQpConstraintBlock {
    pub matrix: *const f64,
    pub rhs: *const f64,
    pub rows: usize,
}

#[repr(C)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub struct SidereonDenseQpProblem {
    /// Symmetric row-major Hessian with variables squared entries.
    pub hessian: *const f64,
    pub linear: *const f64,
    pub lower_bounds: *const f64,
    pub upper_bounds: *const f64,
    pub variables: usize,
    pub equalities: SidereonDenseQpConstraintBlock,
    /// Inequality rows use G x >= rhs.
    pub inequalities: SidereonDenseQpConstraintBlock,
}

#[repr(C)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub struct SidereonDenseQpOptionsV1 {
    /// If the equalities, inequalities and bounds have no common point, the
    /// right-hand sides of all equalities and inequalities are relaxed by this
    /// tolerance, relative to the size of their numbers. Bounds stay as they are.
    /// It is at least 0 and below 1, and 2^-46 by default. Zero refuses every
    /// contradiction. It changes no result of a feasible problem.
    pub tolerance: f64,
    /// Maximum number of active-set changes across all phases, 10000 by default.
    /// Nearly singular Hessians with hundreds of variables can take more, which
    /// returns `SIDEREON_STATUS_SOLVE` (`step_limit`).
    pub max_steps: u64,
}

#[no_mangle]
pub extern "C" fn sidereon_dense_qp_options_v1_default() -> SidereonDenseQpOptionsV1 {
    let options = QpOptions::default();
    SidereonDenseQpOptionsV1 {
        tolerance: options.tolerance,
        max_steps: options.max_steps as u64,
    }
}

/// Owned quadratic program optimum. Release with sidereon_dense_qp_free.
pub struct SidereonDenseQp {
    inner: QpResult,
}

fn qp_error(op: &str, error: QpError) -> SidereonStatus {
    let (kind, fields, status) = match &error {
        QpError::InvalidArgument { argument, reason } => (
            "invalid_argument",
            json!({"argument": argument, "reason": reason}),
            SidereonStatus::InvalidArgument,
        ),
        QpError::StepLimit { limit } => {
            ("step_limit", json!({"limit": limit}), SidereonStatus::Solve)
        }
        QpError::Infeasible => ("infeasible", json!({}), SidereonStatus::Solve),
        QpError::Unbounded => ("unbounded", json!({}), SidereonStatus::Solve),
        QpError::NonConvex => ("non_convex", json!({}), SidereonStatus::Solve),
        QpError::SemidefiniteHessian => ("semidefinite_hessian", json!({}), SidereonStatus::Solve),
        QpError::Cycling => ("cycling", json!({}), SidereonStatus::Solve),
        QpError::NumericalFailure => ("numerical_failure", json!({}), SidereonStatus::Solve),
        _ => ("unknown", json!({}), SidereonStatus::Solve),
    };
    record_engine_error(
        SidereonEngineErrorFamily::Trls,
        op,
        json!({"kind": kind, "fields": fields}),
    );
    set_last_error(format!("{op}: {error}"));
    status
}

type QpConstraintBlockView<'a> = (&'a [f64], &'a [f64]);

unsafe fn qp_block<'a>(
    op: &str,
    name: &'static str,
    block: SidereonDenseQpConstraintBlock,
    n: usize,
) -> Result<Option<QpConstraintBlockView<'a>>, SidereonStatus> {
    let size = block
        .rows
        .checked_mul(n)
        .filter(|&len| len <= MAX_F64_SLICE_LEN)
        .ok_or_else(|| {
            qp_invalid_arg(
                op,
                name,
                "constraint matrix size overflows platform capacity",
            )
        })?;
    if block.rows > MAX_F64_SLICE_LEN {
        return Err(qp_invalid_arg(
            op,
            name,
            "constraint row count overflows platform capacity",
        ));
    }
    let matrix = require_slice(block.matrix, size, op, "constraint matrix")?;
    let rhs = require_slice(block.rhs, block.rows, op, "constraint rhs")?;
    Ok((block.rows != 0).then_some((matrix, rhs)))
}

/// Minimize 0.5 x^T H x + c^T x subject to supplied constraints and bounds.
///
/// Solution, objective and multipliers are those of the exact minimizer for the
/// given doubles, each rounded once to the nearest double. Multipliers that are
/// not unique are those with the least sum of squares. Infeasible, unbounded and
/// nonconvex problems are decided on the exact problem, or on the relaxed one if
/// the constraints contradict each other.
///
/// Constraints can contradict each other because their numbers are rounded:
/// x = 0.1, y = 0.2 and x + y = 0.3 have no common point. If the equalities,
/// inequalities and bounds have no common point and the tolerance is not zero, the
/// right-hand sides b of all equalities and inequalities are relaxed by
/// tolerance * (|b| + max |a_j| + sum |a_j| m_j), where a is the row and m_j the
/// least size that the bounds of x_j admit: zero if they admit zero, and the size
/// of the value of a fixed variable. Bounds stay as they are. The result is the
/// exact one of this problem, and `sidereon_dense_qp_status` gives
/// `SIDEREON_DENSE_QP_STATUS_RELAXED`. Constraints that still contradict each other
/// return `SIDEREON_STATUS_SOLVE`. A feasible problem is never relaxed.
///
/// A result beyond the range of binary64, or a solve beyond a fixed limit of work,
/// returns `SIDEREON_STATUS_SOLVE`. The limit can be reached for numbers that
/// differ in size by hundreds of orders of magnitude, for hundreds of active
/// constraints that nearly depend on each other, for nearly singular matrices, and
/// for programs with hundreds of variables and thousands of rows whose equalities
/// depend on each other or whose constraints are relaxed.
///
/// On one core, a program with 100 variables and 200 rows takes about 0.02 s, and
/// one with 500 variables and 1000 rows about 2 s. Exact steps take longer: with
/// one equality that follows from others up to rounding, about 5 s for 300
/// variables and 40 s for 500. The limit of work ends a solve after one to two
/// minutes.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solve_dense_qp(
    problem: *const SidereonDenseQpProblem,
    options: *const SidereonDenseQpOptionsV1,
    out: *mut *mut SidereonDenseQp,
) -> SidereonStatus {
    const OP: &str = "sidereon_solve_dense_qp";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        *out = ptr::null_mut();
        let problem = c_try!(require_ref(problem, OP, "problem"));
        let n = problem.variables;
        let size = c_try!(n
            .checked_mul(n)
            .filter(|&len| len <= MAX_F64_SLICE_LEN)
            .ok_or_else(|| qp_invalid_arg(OP, "h", "Hessian size overflows platform capacity")));
        let h = c_try!(require_slice(problem.hessian, size, OP, "hessian"));
        let c = c_try!(require_slice(problem.linear, n, OP, "linear"));
        let lb = c_try!(require_slice(problem.lower_bounds, n, OP, "lower bounds"));
        let ub = c_try!(require_slice(problem.upper_bounds, n, OP, "upper bounds"));
        let eq = c_try!(qp_block(OP, "eq", problem.equalities, n));
        let ineq = c_try!(qp_block(OP, "ineq", problem.inequalities, n));
        let mut core = QpOptions::default();
        if let Some(options) = options.as_ref() {
            let steps = c_try!(checked_limit_with_cap(
                options.max_steps,
                usize::MAX as u64,
                || qp_invalid_arg(OP, "max_steps", "step limit exceeds platform capacity"),
            ));
            core = core.with_tolerance(options.tolerance).with_max_steps(steps);
        }
        let inner =
            c_try!(solve_dense_qp(h, c, eq, ineq, lb, ub, &core).map_err(|e| qp_error(OP, e)));
        write_boxed_handle(out, SidereonDenseQp { inner });
        SidereonStatus::Ok
    })
}

#[repr(C)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub struct SidereonDenseQpSummary {
    pub objective: f64,
    /// Active-set changes, including those of attempts in binary64 or with fewer
    /// bits that had to be continued with exact decisions.
    pub steps: u64,
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_dense_qp_summary(
    solution: *const SidereonDenseQp,
    out: *mut SidereonDenseQpSummary,
) -> SidereonStatus {
    const OP: &str = "sidereon_dense_qp_summary";
    clear_outputs!([out], [solution]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let fit = &c_try!(require_ref(solution, OP, "solution")).inner;
        let out = c_try!(require_out(out, OP, "out"));
        *out = SidereonDenseQpSummary {
            objective: fit.objective,
            steps: fit.steps as u64,
        };
        SidereonStatus::Ok
    })
}

/// What the solution of a dense quadratic program is optimal for.
#[repr(u32)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub enum SidereonDenseQpStatus {
    /// No solution was read. A refused `sidereon_dense_qp_status` writes this
    /// value; no solution has it.
    None = 0,
    /// The given problem.
    Optimal = 1,
    /// The given problem with all equalities and inequalities relaxed by the
    /// tolerance, because its constraints have no common point.
    Relaxed = 2,
}

/// Write the `SidereonDenseQpStatus` of a solution. A refused call writes
/// `SIDEREON_DENSE_QP_STATUS_NONE`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_dense_qp_status(
    solution: *const SidereonDenseQp,
    out: *mut u32,
) -> SidereonStatus {
    const OP: &str = "sidereon_dense_qp_status";
    clear_outputs!([out], [solution]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let fit = &c_try!(require_ref(solution, OP, "solution")).inner;
        let out = c_try!(require_out(out, OP, "out"));
        *out = match fit.status {
            QpStatus::Optimal => SidereonDenseQpStatus::Optimal as u32,
            QpStatus::Relaxed => SidereonDenseQpStatus::Relaxed as u32,
            _ => {
                return extra_invalid_arg(OP, "the engine returned an unknown solution status");
            }
        };
        SidereonStatus::Ok
    })
}

#[repr(u32)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub enum SidereonDenseQpValues {
    Parameters = 0,
    EqualityMultipliers = 1,
    InequalityMultipliers = 2,
    LowerMultipliers = 3,
    UpperMultipliers = 4,
}

/// Copy the selected vector of parameters or constraint multipliers.
#[no_mangle]
pub unsafe extern "C" fn sidereon_dense_qp_values(
    solution: *const SidereonDenseQp,
    field: u32,
    out: *mut f64,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_dense_qp_values";
    clear_outputs!([out_written, out_required; out => len], [solution]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let fit = &c_try!(require_ref(solution, OP, "solution")).inner;
        let values = match field {
            0 => &fit.x,
            1 => &fit.equality_multipliers,
            2 => &fit.inequality_multipliers,
            3 => &fit.lower_multipliers,
            4 => &fit.upper_multipliers,
            _ => return extra_invalid_arg(OP, "invalid QP result field"),
        };
        c_try!(copy_prefix_to_c(
            OP,
            "out",
            values,
            out,
            len,
            out_written,
            out_required
        ));
        SidereonStatus::Ok
    })
}

#[repr(u32)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub enum SidereonDenseQpConstraintKind {
    Equality = 0,
    Inequality = 1,
    LowerBound = 2,
    UpperBound = 3,
    FixedBound = 4,
}

#[repr(C)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub struct SidereonDenseQpConstraint {
    pub kind: SidereonDenseQpConstraintKind,
    /// Zero-based index into the corresponding constraint block or bounds.
    pub index: u64,
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_dense_qp_active_set(
    solution: *const SidereonDenseQp,
    out: *mut SidereonDenseQpConstraint,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_dense_qp_active_set";
    clear_outputs!([out_written, out_required; out => len], [solution]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let fit = &c_try!(require_ref(solution, OP, "solution")).inner;
        use SidereonDenseQpConstraintKind as Kind;
        let active = c_try!(fit
            .active_set
            .iter()
            .map(|row| {
                let (kind, index) = match *row {
                    QpConstraint::Equality(i) => (Kind::Equality, i),
                    QpConstraint::Inequality(i) => (Kind::Inequality, i),
                    QpConstraint::LowerBound(i) => (Kind::LowerBound, i),
                    QpConstraint::UpperBound(i) => (Kind::UpperBound, i),
                    QpConstraint::FixedBound(i) => (Kind::FixedBound, i),
                    _ => return Err(extra_invalid_arg(OP, "unknown active constraint")),
                };
                Ok(SidereonDenseQpConstraint {
                    kind,
                    index: index as u64,
                })
            })
            .collect::<Result<Vec<_>, _>>());
        c_try!(copy_prefix_to_c(
            OP,
            "out",
            &active,
            out,
            len,
            out_written,
            out_required
        ));
        SidereonStatus::Ok
    })
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_dense_qp_free(solution: *mut SidereonDenseQp) {
    free_boxed(solution);
}

#[test]
fn dense_optimization_warm_bvls_matches_engine() {
    let a = [1.0, 0.0, 0.0, 1.0];
    let b = [4.0, -1.0];
    let lb = [0.0, 0.0];
    let ub = [2.0, f64::INFINITY];
    let start = [0, -1];
    let problem = SidereonDenseLinearProblem {
        a: a.as_ptr(),
        b: b.as_ptr(),
        rows: 2,
        columns: 2,
    };
    let mut options = sidereon_linear_least_squares_options_v1_default();
    options.start_active_mask = start.as_ptr();
    let core =
        BvlsOptions::default().with_start(Some(LeastSquaresStart::ActiveMask(start.to_vec())));
    let expected = lsq_linear_bvls(&a, &b, 2, 2, &lb, &ub, &core).unwrap();
    unsafe {
        let mut handle = ptr::null_mut();
        let mut x = [0.0; 2];
        let (mut written, mut required) = (0, 0);
        assert_eq!(
            sidereon_lsq_linear_bvls(&problem, lb.as_ptr(), ub.as_ptr(), &options, &mut handle),
            SidereonStatus::Ok
        );
        assert_eq!(
            sidereon_linear_least_squares_values(
                handle,
                0,
                x.as_mut_ptr(),
                2,
                &mut written,
                &mut required
            ),
            SidereonStatus::Ok
        );
        assert_eq!(written, 2);
        assert_eq!(
            x.map(f64::to_bits).as_slice(),
            expected.x.iter().map(|x| x.to_bits()).collect::<Vec<_>>()
        );
        sidereon_linear_least_squares_free(handle);
    }
}

#[test]
fn dense_optimization_nnls_options_match_engine() {
    let a = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0];
    let b = [1.0, -2.0, 3.0];
    let problem = SidereonDenseLinearProblem {
        a: a.as_ptr(),
        b: b.as_ptr(),
        rows: 3,
        columns: 2,
    };
    let start_params = [0.5, 0.0];
    let start_mask = [0i8, -1i8];
    let mut opts = sidereon_nnls_options_v1_default();
    opts.start_parameters = start_params.as_ptr();
    let expected = nnls_with_options(
        &a,
        &b,
        3,
        2,
        &NnlsOptions::new(
            None,
            Some(LeastSquaresStart::Parameters(start_params.to_vec())),
        ),
    )
    .unwrap();
    unsafe {
        let mut handle = ptr::null_mut();
        assert_eq!(
            sidereon_nnls(&problem, &opts, &mut handle),
            SidereonStatus::Ok
        );
        let mut summary = std::mem::MaybeUninit::uninit();
        assert_eq!(
            sidereon_linear_least_squares_summary(handle, summary.as_mut_ptr()),
            SidereonStatus::Ok
        );
        let summary = summary.assume_init();
        assert_eq!(summary.kind, 1);
        assert_eq!(summary.factorizations, expected.factorizations as u64);
        assert_eq!(
            summary.residual_norm.to_bits(),
            expected.residual_norm.to_bits()
        );
        let mut x = [0.0; 2];
        let (mut written, mut required) = (0, 0);
        assert_eq!(
            sidereon_linear_least_squares_values(
                handle,
                0,
                x.as_mut_ptr(),
                2,
                &mut written,
                &mut required
            ),
            SidereonStatus::Ok
        );
        assert_eq!(written, 2);
        assert_eq!(
            x.map(f64::to_bits).as_slice(),
            expected.x.iter().map(|v| v.to_bits()).collect::<Vec<_>>()
        );
        // Field 1 (residuals) is BVLS-only and rejected on NNLS.
        assert_eq!(
            sidereon_linear_least_squares_values(
                handle,
                1,
                x.as_mut_ptr(),
                2,
                &mut written,
                &mut required
            ),
            SidereonStatus::InvalidArgument
        );
        assert_eq!((written, required), (0, 0));
        let mut mask = [0i8; 2];
        assert_eq!(
            sidereon_linear_least_squares_active_mask(
                handle,
                mask.as_mut_ptr(),
                2,
                &mut written,
                &mut required
            ),
            SidereonStatus::Ok
        );
        assert_eq!(mask.as_slice(), expected.active_mask.as_slice());
        sidereon_linear_least_squares_free(handle);

        // Passing both starts at once is rejected.
        opts.start_active_mask = start_mask.as_ptr();
        assert_eq!(
            sidereon_nnls(&problem, &opts, &mut handle),
            SidereonStatus::InvalidArgument
        );
        assert!(handle.is_null());
    }
}

#[test]
fn dense_optimization_qp_summary_values_active_set_and_errors_match_engine() {
    // 3-variable strictly convex QP with an equality, an inequality, a lower bound,
    // an upper bound, and a fixed variable.
    let h = [4.0, 1.0, 0.0, 1.0, 2.0, 0.0, 0.0, 0.0, 2.0];
    let c = [-10.0, -2.0, -3.0];
    let lb = [0.0, 0.0, 1.5];
    let ub = [1.0, 10.0, 1.5]; // x2 fixed at 1.5; x0 hits upper bound 1.0
    let eq_a = [1.0, 1.0, 0.0];
    let eq_b = [2.0];
    let ineq_g = [0.0, 1.0, 0.0];
    let ineq_h = [1.0];

    let expected = solve_dense_qp(
        &h,
        &c,
        Some((&eq_a, &eq_b)),
        Some((&ineq_g, &ineq_h)),
        &lb,
        &ub,
        &QpOptions::default(),
    )
    .unwrap();

    let problem = SidereonDenseQpProblem {
        hessian: h.as_ptr(),
        linear: c.as_ptr(),
        lower_bounds: lb.as_ptr(),
        upper_bounds: ub.as_ptr(),
        variables: 3,
        equalities: SidereonDenseQpConstraintBlock {
            matrix: eq_a.as_ptr(),
            rhs: eq_b.as_ptr(),
            rows: 1,
        },
        inequalities: SidereonDenseQpConstraintBlock {
            matrix: ineq_g.as_ptr(),
            rhs: ineq_h.as_ptr(),
            rows: 1,
        },
    };
    let opts = sidereon_dense_qp_options_v1_default();
    unsafe {
        let mut handle = ptr::null_mut();
        assert_eq!(
            sidereon_solve_dense_qp(&problem, &opts, &mut handle),
            SidereonStatus::Ok
        );
        let mut summary = std::mem::MaybeUninit::uninit();
        assert_eq!(
            sidereon_dense_qp_summary(handle, summary.as_mut_ptr()),
            SidereonStatus::Ok
        );
        let summary = summary.assume_init();
        assert_eq!(summary.objective.to_bits(), expected.objective.to_bits());
        assert_eq!(summary.steps, expected.steps as u64);

        let expected_vecs: [(u32, &[f64]); 5] = [
            (SidereonDenseQpValues::Parameters as u32, &expected.x),
            (
                SidereonDenseQpValues::EqualityMultipliers as u32,
                &expected.equality_multipliers,
            ),
            (
                SidereonDenseQpValues::InequalityMultipliers as u32,
                &expected.inequality_multipliers,
            ),
            (
                SidereonDenseQpValues::LowerMultipliers as u32,
                &expected.lower_multipliers,
            ),
            (
                SidereonDenseQpValues::UpperMultipliers as u32,
                &expected.upper_multipliers,
            ),
        ];
        for (field, exp) in expected_vecs {
            let (mut written, mut required) = (0, 0);
            assert_eq!(
                sidereon_dense_qp_values(
                    handle,
                    field,
                    ptr::null_mut(),
                    0,
                    &mut written,
                    &mut required
                ),
                SidereonStatus::Ok
            );
            assert_eq!((written, required), (0, exp.len()));
            let mut actual = vec![0.0; required];
            assert_eq!(
                sidereon_dense_qp_values(
                    handle,
                    field,
                    actual.as_mut_ptr(),
                    actual.len(),
                    &mut written,
                    &mut required
                ),
                SidereonStatus::Ok
            );
            assert_eq!(written, exp.len());
            assert_eq!(
                actual.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
                exp.iter().map(|v| v.to_bits()).collect::<Vec<_>>()
            );
        }

        let (mut written, mut required) = (0, 0);
        assert_eq!(
            sidereon_dense_qp_active_set(handle, ptr::null_mut(), 0, &mut written, &mut required),
            SidereonStatus::Ok
        );
        assert_eq!(required, expected.active_set.len());
        let mut active = vec![std::mem::zeroed::<SidereonDenseQpConstraint>(); required];
        assert_eq!(
            sidereon_dense_qp_active_set(
                handle,
                active.as_mut_ptr(),
                active.len(),
                &mut written,
                &mut required
            ),
            SidereonStatus::Ok
        );
        assert_eq!(written, expected.active_set.len());
        for (got, exp) in active.iter().zip(&expected.active_set) {
            let (exp_kind, exp_idx) = match *exp {
                QpConstraint::Equality(i) => (SidereonDenseQpConstraintKind::Equality as u32, i),
                QpConstraint::Inequality(i) => {
                    (SidereonDenseQpConstraintKind::Inequality as u32, i)
                }
                QpConstraint::LowerBound(i) => {
                    (SidereonDenseQpConstraintKind::LowerBound as u32, i)
                }
                QpConstraint::UpperBound(i) => {
                    (SidereonDenseQpConstraintKind::UpperBound as u32, i)
                }
                QpConstraint::FixedBound(i) => {
                    (SidereonDenseQpConstraintKind::FixedBound as u32, i)
                }
                _ => panic!("unexpected constraint variant"),
            };
            assert_eq!(got.kind as u32, exp_kind);
            assert_eq!(got.index, exp_idx as u64);
        }
        sidereon_dense_qp_free(handle);

        // Infeasible QP records Trls engine error with kind "infeasible".
        let bad_eq_b = [100.0];
        let infeasible = SidereonDenseQpProblem {
            equalities: SidereonDenseQpConstraintBlock {
                matrix: eq_a.as_ptr(),
                rhs: bad_eq_b.as_ptr(),
                rows: 1,
            },
            ..problem
        };
        assert_eq!(
            sidereon_solve_dense_qp(&infeasible, &opts, &mut handle),
            SidereonStatus::Solve
        );
        assert!(handle.is_null());
        let (info, payload) = crate::engine_error::snapshot_engine_error_for_test().unwrap();
        assert_eq!(info.family, SidereonEngineErrorFamily::Trls);
        let detail: serde_json::Value = serde_json::from_str(&payload).unwrap();
        assert_eq!(detail["error"]["kind"], "infeasible");
    }
}

#[test]
fn contradictions_by_rounding_are_relaxed_and_reported() {
    // 0.1 + 0.2 differs from 0.3.
    let h = [2.0, 0.5, 0.5, 1.0];
    let c = [-1.0, 3.0];
    let rows = [1.0, 0.0, 0.0, 1.0, 1.0, 1.0];
    let (lb, ub) = ([f64::NEG_INFINITY; 2], [f64::INFINITY; 2]);
    let none = SidereonDenseQpConstraintBlock {
        matrix: ptr::null(),
        rhs: ptr::null(),
        rows: 0,
    };
    let solve = |rhs: &[f64; 3], tolerance: f64, handle: &mut *mut SidereonDenseQp| {
        let problem = SidereonDenseQpProblem {
            hessian: h.as_ptr(),
            linear: c.as_ptr(),
            lower_bounds: lb.as_ptr(),
            upper_bounds: ub.as_ptr(),
            variables: 2,
            equalities: SidereonDenseQpConstraintBlock {
                matrix: rows.as_ptr(),
                rhs: rhs.as_ptr(),
                rows: 3,
            },
            inequalities: none,
        };
        let options = SidereonDenseQpOptionsV1 {
            tolerance,
            max_steps: 100,
        };
        unsafe { sidereon_solve_dense_qp(&problem, &options, handle) }
    };
    let status = |handle: *const SidereonDenseQp| {
        let mut status = u32::MAX;
        assert_eq!(
            unsafe { sidereon_dense_qp_status(handle, &mut status) },
            SidereonStatus::Ok
        );
        status
    };
    let tolerance = sidereon_dense_qp_options_v1_default().tolerance;
    let mut handle = ptr::null_mut();

    let rounded = [0.1, 0.2, 0.3];
    assert_eq!(solve(&rounded, 0.0, &mut handle), SidereonStatus::Solve);
    assert!(handle.is_null());
    let (_, payload) = crate::engine_error::snapshot_engine_error_for_test().unwrap();
    let detail: serde_json::Value = serde_json::from_str(&payload).unwrap();
    assert_eq!(detail["error"]["kind"], "infeasible");

    assert_eq!(solve(&rounded, tolerance, &mut handle), SidereonStatus::Ok);
    assert_eq!(status(handle), SidereonDenseQpStatus::Relaxed as u32);
    let mut x = [0.0; 2];
    let (mut written, mut required) = (0, 0);
    assert_eq!(
        unsafe {
            sidereon_dense_qp_values(
                handle,
                SidereonDenseQpValues::Parameters as u32,
                x.as_mut_ptr(),
                2,
                &mut written,
                &mut required,
            )
        },
        SidereonStatus::Ok
    );
    let expected = solve_dense_qp(
        &h,
        &c,
        Some((&rows, &rounded)),
        None,
        &lb,
        &ub,
        &QpOptions::new(tolerance, 100),
    )
    .unwrap();
    assert_eq!(
        x.map(f64::to_bits)[..],
        [expected.x[0].to_bits(), expected.x[1].to_bits()]
    );
    unsafe { sidereon_dense_qp_free(handle) };

    // The same rows without a contradiction are not relaxed.
    assert_eq!(
        solve(&[0.25, 0.5, 0.75], tolerance, &mut handle),
        SidereonStatus::Ok
    );
    assert_eq!(status(handle), SidereonDenseQpStatus::Optimal as u32);
    unsafe { sidereon_dense_qp_free(handle) };

    // A contradiction beyond the tolerance stays an error.
    assert_eq!(
        solve(&[0.1, 0.2, 0.4], tolerance, &mut handle),
        SidereonStatus::Solve
    );

    // A refused call does not say that a solution is optimal.
    let mut value = u32::MAX;
    assert_eq!(
        unsafe { sidereon_dense_qp_status(ptr::null(), &mut value) },
        SidereonStatus::NullPointer
    );
    assert_eq!(value, SidereonDenseQpStatus::None as u32);
    assert_ne!(value, SidereonDenseQpStatus::Optimal as u32);
}

#[test]
fn a_row_that_contradicts_fixed_variables_by_rounding_is_relaxed() {
    // The doubles nearest to 1000.1, 2000.2 and 3000.3 miss the row by 1.1e-13.
    // That is more than tolerance * (|b| + max |a_j|), so the sizes of the fixed
    // variables count.
    let h = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
    let fixed = [1000.1, 2000.2, 3000.3];
    let (linear, row, rhs) = ([0.0; 3], [1.0, 1.0, -1.0], [0.0]);
    let none = SidereonDenseQpConstraintBlock {
        matrix: ptr::null(),
        rhs: ptr::null(),
        rows: 0,
    };
    let problem = SidereonDenseQpProblem {
        hessian: h.as_ptr(),
        linear: linear.as_ptr(),
        lower_bounds: fixed.as_ptr(),
        upper_bounds: fixed.as_ptr(),
        variables: 3,
        equalities: SidereonDenseQpConstraintBlock {
            matrix: row.as_ptr(),
            rhs: rhs.as_ptr(),
            rows: 1,
        },
        inequalities: none,
    };
    let mut options = sidereon_dense_qp_options_v1_default();
    assert!(options.tolerance < 1e-13);
    let mut handle = ptr::null_mut();
    let mut status = u32::MAX;
    unsafe {
        assert_eq!(
            sidereon_solve_dense_qp(&problem, &options, &mut handle),
            SidereonStatus::Ok
        );
        assert_eq!(
            sidereon_dense_qp_status(handle, &mut status),
            SidereonStatus::Ok
        );
        sidereon_dense_qp_free(handle);
    }
    assert_eq!(status, SidereonDenseQpStatus::Relaxed as u32);
    options.tolerance = 0.0;
    assert_eq!(
        unsafe { sidereon_solve_dense_qp(&problem, &options, &mut handle) },
        SidereonStatus::Solve
    );
    assert!(handle.is_null());
}

#[test]
fn dense_optimization_overflows_record_trls_invalid_argument_errors() {
    let assert_trls_invalid_arg = |expected_arg: &str| {
        let (info, payload) = crate::engine_error::snapshot_engine_error_for_test()
            .expect("expected structured Trls error");
        assert_eq!(info.family, SidereonEngineErrorFamily::Trls);
        let detail: serde_json::Value = serde_json::from_str(&payload).unwrap();
        assert_eq!(detail["error"]["kind"], "invalid_argument");
        assert_eq!(detail["error"]["fields"]["argument"], expected_arg);
        assert!(detail["error"]["fields"]["reason"]
            .as_str()
            .is_some_and(|reason| !reason.is_empty()));
    };

    let dummy = [1.0f64];
    let h = [2.0, 0.0, 0.0, 2.0];
    let c = [-1.0, -1.0];
    let lb = [0.0, 0.0];
    let ub = [10.0, 10.0];
    let empty_block = SidereonDenseQpConstraintBlock {
        matrix: ptr::null(),
        rhs: ptr::null(),
        rows: 0,
    };
    let opts = sidereon_dense_qp_options_v1_default();

    unsafe {
        // 1. QP Hessian size overflow (usize overflow and > isize::MAX / 8).
        for bad_n in [usize::MAX, 1usize << (usize::BITS / 2 - 1)] {
            let problem = SidereonDenseQpProblem {
                hessian: dummy.as_ptr(),
                linear: dummy.as_ptr(),
                lower_bounds: dummy.as_ptr(),
                upper_bounds: dummy.as_ptr(),
                variables: bad_n,
                equalities: empty_block,
                inequalities: empty_block,
            };
            let mut handle = std::ptr::dangling_mut();
            assert_eq!(
                sidereon_solve_dense_qp(&problem, &opts, &mut handle),
                SidereonStatus::InvalidArgument
            );
            assert!(handle.is_null());
            assert_trls_invalid_arg("h");
        }

        // 2. QP equality constraint block overflow (mul overflow and byte-size overflow).
        for bad_rows in [usize::MAX, MAX_F64_SLICE_LEN / 2 + 1] {
            let problem = SidereonDenseQpProblem {
                hessian: h.as_ptr(),
                linear: c.as_ptr(),
                lower_bounds: lb.as_ptr(),
                upper_bounds: ub.as_ptr(),
                variables: 2,
                equalities: SidereonDenseQpConstraintBlock {
                    matrix: dummy.as_ptr(),
                    rhs: dummy.as_ptr(),
                    rows: bad_rows,
                },
                inequalities: empty_block,
            };
            let mut handle = std::ptr::dangling_mut();
            assert_eq!(
                sidereon_solve_dense_qp(&problem, &opts, &mut handle),
                SidereonStatus::InvalidArgument
            );
            assert!(handle.is_null());
            assert_trls_invalid_arg("eq");
        }

        // 3. QP inequality constraint block overflow.
        for bad_rows in [usize::MAX, MAX_F64_SLICE_LEN / 2 + 1] {
            let problem = SidereonDenseQpProblem {
                hessian: h.as_ptr(),
                linear: c.as_ptr(),
                lower_bounds: lb.as_ptr(),
                upper_bounds: ub.as_ptr(),
                variables: 2,
                equalities: empty_block,
                inequalities: SidereonDenseQpConstraintBlock {
                    matrix: dummy.as_ptr(),
                    rhs: dummy.as_ptr(),
                    rows: bad_rows,
                },
            };
            let mut handle = std::ptr::dangling_mut();
            assert_eq!(
                sidereon_solve_dense_qp(&problem, &opts, &mut handle),
                SidereonStatus::InvalidArgument
            );
            assert!(handle.is_null());
            assert_trls_invalid_arg("ineq");
        }

        // 4. BVLS and NNLS design matrix overflow (usize overflow and > isize::MAX / 8).
        for (bad_rows, bad_cols, expected_arg) in [
            (usize::MAX, 2, "a"),
            (
                1usize << (usize::BITS / 2 - 1),
                1usize << (usize::BITS / 2 - 1),
                "a",
            ),
            (usize::MAX, 0, "b"),
            (0, usize::MAX, "a"),
        ] {
            let problem = SidereonDenseLinearProblem {
                a: dummy.as_ptr(),
                b: dummy.as_ptr(),
                rows: bad_rows,
                columns: bad_cols,
            };
            let mut handle = std::ptr::dangling_mut();
            assert_eq!(
                sidereon_lsq_linear_bvls(
                    &problem,
                    dummy.as_ptr(),
                    dummy.as_ptr(),
                    ptr::null(),
                    &mut handle
                ),
                SidereonStatus::InvalidArgument
            );
            assert!(handle.is_null());
            assert_trls_invalid_arg(expected_arg);

            let mut handle = std::ptr::dangling_mut();
            assert_eq!(
                sidereon_nnls(&problem, ptr::null(), &mut handle),
                SidereonStatus::InvalidArgument
            );
            assert!(handle.is_null());
            assert_trls_invalid_arg(expected_arg);
        }

        // 5. Supplying both warm-start forms records Trls invalid_argument for "start".
        let a = [1.0, 0.0, 0.0, 1.0];
        let b = [1.0, 2.0];
        let start_p = [0.0, 0.0];
        let start_m = [0i8, 0i8];
        let small = SidereonDenseLinearProblem {
            a: a.as_ptr(),
            b: b.as_ptr(),
            rows: 2,
            columns: 2,
        };
        let mut nnls_opts = sidereon_nnls_options_v1_default();
        nnls_opts.start_parameters = start_p.as_ptr();
        nnls_opts.start_active_mask = start_m.as_ptr();
        let mut handle = std::ptr::dangling_mut();
        assert_eq!(
            sidereon_nnls(&small, &nnls_opts, &mut handle),
            SidereonStatus::InvalidArgument
        );
        assert!(handle.is_null());
        assert_trls_invalid_arg("start");
    }

    // 6. Step/iteration limit overflow records Trls invalid_argument for max_steps/max_iterations.
    let status =
        engine_error_operation_boundary("sidereon_solve_dense_qp", SidereonStatus::Panic, || {
            match checked_limit_with_cap(u64::from(u32::MAX) + 1, u64::from(u32::MAX), || {
                qp_invalid_arg(
                    "sidereon_solve_dense_qp",
                    "max_steps",
                    "step limit exceeds platform capacity",
                )
            }) {
                Ok(_) => SidereonStatus::Ok,
                Err(status) => status,
            }
        });
    assert_eq!(status, SidereonStatus::InvalidArgument);
    assert_trls_invalid_arg("max_steps");

    let status =
        engine_error_operation_boundary("sidereon_lsq_linear_bvls", SidereonStatus::Panic, || {
            match checked_limit_with_cap(u64::from(u32::MAX) + 1, u64::from(u32::MAX), || {
                linear_invalid_arg(
                    "sidereon_lsq_linear_bvls",
                    "max_iterations",
                    "iteration limit exceeds platform capacity",
                )
            }) {
                Ok(_) => SidereonStatus::Ok,
                Err(status) => status,
            }
        });
    assert_eq!(status, SidereonStatus::InvalidArgument);
    assert_trls_invalid_arg("max_iterations");
}
