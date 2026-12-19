//! Named numerical tolerances re-exported by `sidereon::tolerances`.

use sidereon::tolerances as core_tol;

/// Linear-algebra pivot tolerance (`sidereon::tolerances::PIVOT_EPSILON`).
pub const SIDEREON_TOLERANCE_PIVOT_EPSILON: f64 = 1.0e-12;
const _: () =
    assert!(SIDEREON_TOLERANCE_PIVOT_EPSILON.to_bits() == core_tol::PIVOT_EPSILON.to_bits());

/// Frequency difference accepted when checking matching carrier frequencies, Hz.
pub const SIDEREON_TOLERANCE_FREQUENCY_MATCH_EPS_HZ: f64 = 1.0e-6;
const _: () = assert!(
    SIDEREON_TOLERANCE_FREQUENCY_MATCH_EPS_HZ.to_bits()
        == core_tol::FREQUENCY_MATCH_EPS_HZ.to_bits()
);

/// Frequency denominator threshold below which carrier combinations are degenerate, Hz.
pub const SIDEREON_TOLERANCE_FREQUENCY_DENOMINATOR_EPS_HZ: f64 = 1.0;
const _: () = assert!(
    SIDEREON_TOLERANCE_FREQUENCY_DENOMINATOR_EPS_HZ.to_bits()
        == core_tol::FREQUENCY_DENOMINATOR_EPS_HZ.to_bits()
);

/// Tolerance for comparing SP3 epoch instants carried as f64 seconds.
pub const SIDEREON_TOLERANCE_WHOLE_SECOND_EPS_S: f64 = 1.0e-6;
const _: () = assert!(
    SIDEREON_TOLERANCE_WHOLE_SECOND_EPS_S.to_bits() == core_tol::WHOLE_SECOND_EPS_S.to_bits()
);

/// Threshold below which a fitted eccentricity uses the circular fast path.
pub const SIDEREON_TOLERANCE_ECCENTRICITY_ZERO_EPS: f64 = 1.0e-12;
const _: () = assert!(
    SIDEREON_TOLERANCE_ECCENTRICITY_ZERO_EPS.to_bits() == core_tol::ECCENTRICITY_ZERO_EPS.to_bits()
);

/// Degenerate vector-norm threshold for geometry setup.
pub const SIDEREON_TOLERANCE_VECTOR_NORM_ZERO_EPS: f64 = 1.0e-12;
const _: () = assert!(
    SIDEREON_TOLERANCE_VECTOR_NORM_ZERO_EPS.to_bits() == core_tol::VECTOR_NORM_ZERO_EPS.to_bits()
);

/// Satellite-yaw singularity threshold, rad.
pub const SIDEREON_TOLERANCE_YAW_SINGULARITY_EPS_RAD: f64 = 1.0e-12;
const _: () = assert!(
    SIDEREON_TOLERANCE_YAW_SINGULARITY_EPS_RAD.to_bits()
        == core_tol::YAW_SINGULARITY_EPS_RAD.to_bits()
);

/// GLONASS fixed-step residual-time loop tolerance, s.
pub const SIDEREON_TOLERANCE_GLONASS_TIME_EPS_S: f64 = 1.0e-9;
const _: () = assert!(
    SIDEREON_TOLERANCE_GLONASS_TIME_EPS_S.to_bits() == core_tol::GLONASS_TIME_EPS_S.to_bits()
);

/// Signal Doppler-grid endpoint tolerance, Hz.
pub const SIDEREON_TOLERANCE_DOPPLER_GRID_EDGE_EPS_HZ: f64 = 1.0e-9;
const _: () = assert!(
    SIDEREON_TOLERANCE_DOPPLER_GRID_EDGE_EPS_HZ.to_bits()
        == core_tol::DOPPLER_GRID_EDGE_EPS_HZ.to_bits()
);

/// SBAS IGP coordinate equality tolerance for grid merge and lookups, deg.
pub const SIDEREON_TOLERANCE_SBAS_IGP_COORD_EPS_DEG: f64 = 1.0e-9;
const _: () = assert!(
    SIDEREON_TOLERANCE_SBAS_IGP_COORD_EPS_DEG.to_bits()
        == core_tol::SBAS_IGP_COORD_EPS_DEG.to_bits()
);

/// Relative carrier-frequency tolerance for PPP code-bias observable checks.
pub const SIDEREON_TOLERANCE_PPP_FREQUENCY_REL_EPS: f64 = 1.0e-12;
const _: () = assert!(
    SIDEREON_TOLERANCE_PPP_FREQUENCY_REL_EPS.to_bits() == core_tol::PPP_FREQUENCY_REL_EPS.to_bits()
);

/// Absolute carrier-frequency tolerance floor for PPP observable matching, Hz.
pub const SIDEREON_TOLERANCE_PPP_FREQUENCY_ABS_EPS_HZ: f64 = 1.0e-3;
const _: () = assert!(
    SIDEREON_TOLERANCE_PPP_FREQUENCY_ABS_EPS_HZ.to_bits()
        == core_tol::PPP_FREQUENCY_ABS_EPS_HZ.to_bits()
);

/// RTKLIB LAMBDA reduction permutation hysteresis.
pub const SIDEREON_TOLERANCE_LAMBDA_REDUCTION_EPS: f64 = 1.0e-6;
const _: () = assert!(
    SIDEREON_TOLERANCE_LAMBDA_REDUCTION_EPS.to_bits() == core_tol::LAMBDA_REDUCTION_EPS.to_bits()
);

/// Reduced-orbit trust-region solve convergence tolerance.
pub const SIDEREON_TOLERANCE_REDUCED_ORBIT_SOLVER_TOL: f64 = 1.0e-12;
const _: () = assert!(
    SIDEREON_TOLERANCE_REDUCED_ORBIT_SOLVER_TOL.to_bits()
        == core_tol::REDUCED_ORBIT_SOLVER_TOL.to_bits()
);

/// Reduced-orbit eccentric-anomaly Newton-step convergence threshold, rad.
pub const SIDEREON_TOLERANCE_REDUCED_ORBIT_KEPLER_STEP_EPS_RAD: f64 = 1.0e-14;
const _: () = assert!(
    SIDEREON_TOLERANCE_REDUCED_ORBIT_KEPLER_STEP_EPS_RAD.to_bits()
        == core_tol::REDUCED_ORBIT_KEPLER_STEP_EPS_RAD.to_bits()
);

/// Snapshot of every named tolerance in `sidereon::tolerances`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SidereonTolerances {
    /// Linear-algebra pivot tolerance.
    pub pivot_epsilon: f64,
    /// Frequency difference accepted for matching carrier frequencies, Hz.
    pub frequency_match_eps_hz: f64,
    /// Degenerate carrier-combination frequency denominator threshold, Hz.
    pub frequency_denominator_eps_hz: f64,
    /// Tolerance for comparing SP3 epoch instants carried as f64 seconds.
    pub whole_second_eps_s: f64,
    /// Circular fast-path eccentricity threshold.
    pub eccentricity_zero_eps: f64,
    /// Degenerate vector-norm threshold for geometry setup.
    pub vector_norm_zero_eps: f64,
    /// Satellite-yaw singularity threshold, rad.
    pub yaw_singularity_eps_rad: f64,
    /// GLONASS fixed-step residual-time loop tolerance, s.
    pub glonass_time_eps_s: f64,
    /// Signal Doppler-grid endpoint tolerance, Hz.
    pub doppler_grid_edge_eps_hz: f64,
    /// SBAS IGP coordinate equality tolerance, deg.
    pub sbas_igp_coord_eps_deg: f64,
    /// Relative carrier-frequency tolerance for PPP code-bias checks.
    pub ppp_frequency_rel_eps: f64,
    /// Absolute carrier-frequency tolerance floor for PPP observable matching, Hz.
    pub ppp_frequency_abs_eps_hz: f64,
    /// RTKLIB LAMBDA reduction permutation hysteresis.
    pub lambda_reduction_eps: f64,
    /// Reduced-orbit trust-region solve convergence tolerance.
    pub reduced_orbit_solver_tol: f64,
    /// Reduced-orbit eccentric-anomaly Newton-step convergence threshold, rad.
    pub reduced_orbit_kepler_step_eps_rad: f64,
}

/// Return all named tolerances from `sidereon::tolerances`.
#[no_mangle]
pub extern "C" fn sidereon_tolerances() -> SidereonTolerances {
    SidereonTolerances {
        pivot_epsilon: core_tol::PIVOT_EPSILON,
        frequency_match_eps_hz: core_tol::FREQUENCY_MATCH_EPS_HZ,
        frequency_denominator_eps_hz: core_tol::FREQUENCY_DENOMINATOR_EPS_HZ,
        whole_second_eps_s: core_tol::WHOLE_SECOND_EPS_S,
        eccentricity_zero_eps: core_tol::ECCENTRICITY_ZERO_EPS,
        vector_norm_zero_eps: core_tol::VECTOR_NORM_ZERO_EPS,
        yaw_singularity_eps_rad: core_tol::YAW_SINGULARITY_EPS_RAD,
        glonass_time_eps_s: core_tol::GLONASS_TIME_EPS_S,
        doppler_grid_edge_eps_hz: core_tol::DOPPLER_GRID_EDGE_EPS_HZ,
        sbas_igp_coord_eps_deg: core_tol::SBAS_IGP_COORD_EPS_DEG,
        ppp_frequency_rel_eps: core_tol::PPP_FREQUENCY_REL_EPS,
        ppp_frequency_abs_eps_hz: core_tol::PPP_FREQUENCY_ABS_EPS_HZ,
        lambda_reduction_eps: core_tol::LAMBDA_REDUCTION_EPS,
        reduced_orbit_solver_tol: core_tol::REDUCED_ORBIT_SOLVER_TOL,
        reduced_orbit_kepler_step_eps_rad: core_tol::REDUCED_ORBIT_KEPLER_STEP_EPS_RAD,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tolerances_match_engine_bit_for_bit() {
        let t = sidereon_tolerances();
        assert_eq!(t.pivot_epsilon.to_bits(), core_tol::PIVOT_EPSILON.to_bits());
        assert_eq!(
            t.frequency_match_eps_hz.to_bits(),
            core_tol::FREQUENCY_MATCH_EPS_HZ.to_bits()
        );
        assert_eq!(
            t.frequency_denominator_eps_hz.to_bits(),
            core_tol::FREQUENCY_DENOMINATOR_EPS_HZ.to_bits()
        );
        assert_eq!(
            t.whole_second_eps_s.to_bits(),
            core_tol::WHOLE_SECOND_EPS_S.to_bits()
        );
        assert_eq!(
            t.eccentricity_zero_eps.to_bits(),
            core_tol::ECCENTRICITY_ZERO_EPS.to_bits()
        );
        assert_eq!(
            t.vector_norm_zero_eps.to_bits(),
            core_tol::VECTOR_NORM_ZERO_EPS.to_bits()
        );
        assert_eq!(
            t.yaw_singularity_eps_rad.to_bits(),
            core_tol::YAW_SINGULARITY_EPS_RAD.to_bits()
        );
        assert_eq!(
            t.glonass_time_eps_s.to_bits(),
            core_tol::GLONASS_TIME_EPS_S.to_bits()
        );
        assert_eq!(
            t.doppler_grid_edge_eps_hz.to_bits(),
            core_tol::DOPPLER_GRID_EDGE_EPS_HZ.to_bits()
        );
        assert_eq!(
            t.sbas_igp_coord_eps_deg.to_bits(),
            core_tol::SBAS_IGP_COORD_EPS_DEG.to_bits()
        );
        assert_eq!(
            t.ppp_frequency_rel_eps.to_bits(),
            core_tol::PPP_FREQUENCY_REL_EPS.to_bits()
        );
        assert_eq!(
            t.ppp_frequency_abs_eps_hz.to_bits(),
            core_tol::PPP_FREQUENCY_ABS_EPS_HZ.to_bits()
        );
        assert_eq!(
            t.lambda_reduction_eps.to_bits(),
            core_tol::LAMBDA_REDUCTION_EPS.to_bits()
        );
        assert_eq!(
            t.reduced_orbit_solver_tol.to_bits(),
            core_tol::REDUCED_ORBIT_SOLVER_TOL.to_bits()
        );
        assert_eq!(
            t.reduced_orbit_kepler_step_eps_rad.to_bits(),
            core_tol::REDUCED_ORBIT_KEPLER_STEP_EPS_RAD.to_bits()
        );
        assert_eq!(
            SIDEREON_TOLERANCE_PIVOT_EPSILON.to_bits(),
            t.pivot_epsilon.to_bits()
        );
        assert_eq!(
            SIDEREON_TOLERANCE_REDUCED_ORBIT_KEPLER_STEP_EPS_RAD.to_bits(),
            t.reduced_orbit_kepler_step_eps_rad.to_bits()
        );
    }
}
