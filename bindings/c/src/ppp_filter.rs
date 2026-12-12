use super::*;
use crate::engine_error::{
    engine_error_operation_boundary, record_engine_error, SidereonEngineErrorFamily,
};
use sidereon::raw::precise_positioning::{ppp_filter_update, PppFilterError};

// Check Hᵀ P H + R before the update can overwrite its prior. Use the same
// active subspace as the update. Inactive entries may contain NaNs.
fn singular_innovation(
    state: &[f64],
    covariance: &[f64],
    design: &[f64],
    innovation: &[f64],
    noise: &[f64],
) -> bool {
    use crate::exact_rank::{full_column_rank, invertible_innovation, scale, scaled};
    use nalgebra::DMatrix;

    let n = state.len();
    let m = innovation.len();
    let active: Vec<_> = (0..n)
        .filter(|&i| state[i] != 0.0 && covariance[i + n * i] > 0.0)
        .collect();
    let k = active.len();
    if m == 0
        || active.iter().any(|&i| !state[i].is_finite())
        || (k > 0 && innovation.iter().any(|value| !value.is_finite()))
    {
        return false;
    }
    let p = DMatrix::from_fn(k, k, |i, j| covariance[active[i] + n * active[j]]);
    let h = DMatrix::from_fn(k, m, |i, j| design[active[i] + n * j]);
    let values = p.iter().chain(h.iter()).chain(noise).copied();
    if !values.clone().all(f64::is_finite) {
        // Preserve the domain error for nonfinite measurements.
        return false;
    }
    if invertible_innovation(&p, &h, noise) {
        return false;
    }
    // A common power of two clears every denominator. Scale R by its
    // cube to match the three factors in the covariance product.
    let shift = scale(values);
    let p = p.map(|x| scaled(x, shift));
    let h = h.map(|x| scaled(x, shift));
    let r = DMatrix::from_iterator(m, m, noise.iter().map(|&x| scaled(x, 3 * shift)));
    !full_column_rank(h.tr_mul(&(p * &h)) + r)
}

/// Update n PPP states from m innovations in place. All matrices are column-major.
/// Covariance has n*n elements, design n*m, and noise m*m. The innovation is
/// observed minus modeled. A failure preserves state and covariance.
///
/// Safety: each pointer addresses its stated number of doubles and may be NULL
/// for length zero. State and covariance must be writable and disjoint from
/// each other and all inputs.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_filter_update(
    state: *mut f64,
    n: usize,
    covariance: *mut f64,
    covariance_len: usize,
    design: *const f64,
    design_len: usize,
    innovation: *const f64,
    m: usize,
    noise: *const f64,
    noise_len: usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_ppp_filter_update";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        if n.checked_mul(n) != Some(covariance_len)
            || n.checked_mul(m) != Some(design_len)
            || m.checked_mul(m) != Some(noise_len)
        {
            return filter_error(OP, PppFilterError::Dimensions);
        }
        let (state, covariance) = if n == 0 {
            (&mut [][..], &mut [][..])
        } else {
            let x = c_try!(checked_output_range(OP, state, n, "state"));
            let p = c_try!(checked_output_range(
                OP,
                covariance,
                covariance_len,
                "covariance"
            ));
            c_try!(reject_overlapping_outputs(OP, x, p, "state", "covariance"));
            for (data, len, name) in [
                (design, design_len, "design"),
                (innovation, m, "innovation"),
                (noise, noise_len, "noise"),
            ] {
                if len > 0 {
                    let range = c_try!(checked_output_range(OP, data.cast_mut(), len, name));
                    c_try!(reject_overlapping_outputs(OP, x, range, "state", name));
                    c_try!(reject_overlapping_outputs(OP, p, range, "covariance", name));
                }
            }
            (
                slice::from_raw_parts_mut(state, n),
                slice::from_raw_parts_mut(covariance, covariance_len),
            )
        };
        let design = c_try!(require_slice(design, design_len, OP, "design"));
        let innovation = c_try!(require_slice(innovation, m, OP, "innovation"));
        let noise = c_try!(require_slice(noise, noise_len, OP, "noise"));
        if singular_innovation(state, covariance, design, innovation, noise) {
            return filter_error(OP, PppFilterError::SingularInnovation);
        }
        match ppp_filter_update(state, covariance, design, innovation, noise) {
            Ok(()) => SidereonStatus::Ok,
            Err(err) => filter_error(OP, err),
        }
    })
}

fn filter_error(op: &str, err: PppFilterError) -> SidereonStatus {
    let (kind, status) = match err {
        PppFilterError::Dimensions => ("dimensions", SidereonStatus::InvalidArgument),
        PppFilterError::NonFiniteInput => ("non_finite_input", SidereonStatus::InvalidArgument),
        PppFilterError::SingularInnovation => ("singular_innovation", SidereonStatus::Solve),
        PppFilterError::NonFiniteResult => ("non_finite_result", SidereonStatus::Solve),
        _ => ("unknown", SidereonStatus::Solve),
    };
    record_engine_error(
        SidereonEngineErrorFamily::PppFilter,
        op,
        serde_json::json!({"kind": kind, "fields": {}}),
    );
    set_last_error(format!("{op}: {err}"));
    status
}

#[test]
fn singular_innovation_preserves_prior() {
    use crate::engine_error::snapshot_engine_error_for_test;

    let mut state = [1.0];
    let mut covariance = [1.0];
    let design = [0.3, 0.3];
    let innovation = [1.0, 2.0];
    let noise = [0.0; 4];
    let status = unsafe {
        sidereon_ppp_filter_update(
            state.as_mut_ptr(),
            1,
            covariance.as_mut_ptr(),
            1,
            design.as_ptr(),
            2,
            innovation.as_ptr(),
            2,
            noise.as_ptr(),
            4,
        )
    };
    assert_eq!(status, SidereonStatus::Solve);
    assert_eq!(state.map(f64::to_bits), [1.0_f64.to_bits()]);
    assert_eq!(covariance.map(f64::to_bits), [1.0_f64.to_bits()]);
    let (info, payload) = snapshot_engine_error_for_test().unwrap();
    assert_eq!(info.family, SidereonEngineErrorFamily::PppFilter);
    let detail: serde_json::Value = serde_json::from_str(&payload).unwrap();
    assert_eq!(detail["error"]["kind"], "singular_innovation");
}

#[test]
fn singular_innovation_ignores_inactive_nan() {
    let mut state = [1.0, f64::NAN];
    let mut covariance = [1.0, 0.0, 0.0, 0.0];
    let design = [0.3, 0.0, 0.3, 0.0];
    let innovation = [1.0, 2.0];
    let noise = [0.0; 4];
    let (expected_state, expected_covariance) = (state, covariance);
    let status = unsafe {
        sidereon_ppp_filter_update(
            state.as_mut_ptr(),
            state.len(),
            covariance.as_mut_ptr(),
            covariance.len(),
            design.as_ptr(),
            design.len(),
            innovation.as_ptr(),
            innovation.len(),
            noise.as_ptr(),
            noise.len(),
        )
    };
    assert_eq!(status, SidereonStatus::Solve);
    assert_eq!(state.map(f64::to_bits), expected_state.map(f64::to_bits));
    assert_eq!(
        covariance.map(f64::to_bits),
        expected_covariance.map(f64::to_bits)
    );
}

#[test]
fn singular_noise_is_checked_without_active_states() {
    let mut state = [0.0];
    let mut covariance = [1.0];
    let design = [1.0; 2];
    let innovation = [1.0, 2.0];
    let noise = [0.09; 4];
    for n in [1, 0] {
        let status = unsafe {
            sidereon_ppp_filter_update(
                state.as_mut_ptr(),
                n,
                covariance.as_mut_ptr(),
                n,
                design.as_ptr(),
                n * 2,
                innovation.as_ptr(),
                innovation.len(),
                noise.as_ptr(),
                noise.len(),
            )
        };
        assert_eq!(status, SidereonStatus::Solve, "{n} states");
        assert_eq!(state.map(f64::to_bits), [0.0_f64.to_bits()]);
        assert_eq!(covariance.map(f64::to_bits), [1.0_f64.to_bits()]);
    }
}

#[test]
fn innovation_rank_uses_active_states_and_noise() {
    let x = [1.0, 0.0];
    let p = [1.0, 0.0, 0.0, 1.0];
    let h = [0.3, 1.0, -0.6, 2.0];
    let v = [0.0; 2];
    assert!(singular_innovation(&x, &p, &h, &v, &[0.0; 4]));
    assert!(!singular_innovation(&[1.0; 2], &p, &h, &v, &[0.0; 4]));
    // The smallest positive noise on the second observation breaks the
    // dependency. A variance at the first prime multiple also needs the
    // exact check, since its residue vanishes.
    assert!(!singular_innovation(
        &x,
        &p,
        &h,
        &v,
        &[0.0, 0.0, 0.0, f64::from_bits(1)]
    ));
    assert!(!singular_innovation(
        &[1.0],
        &[1.0],
        &[1.0],
        &[0.0],
        &[65536.0]
    ));
    let h = [1.0, 0.0, 0.0, 1.0, 1.0, 1.0];
    assert!(singular_innovation(&[1.0; 2], &p, &h, &[0.0; 3], &[0.0; 9]));
}

#[test]
fn ppp_update_preserves_inactive_entries_and_rejected_priors() {
    let mut x = [3.0, -0.0, 2.0];
    let mut p = [4.0, 0.0, 0.25, 0.0, f64::NAN, 0.0, 0.25, -0.0, 2.0];
    let h = [0.1, f64::NAN, 1.5, 2.1, f64::NAN, 0.5];
    let v = [0.75, -0.3];
    let r = [0.4, 0.1, 0.1, 0.7];
    let (mut expected_x, mut expected_p) = (x, p);
    ppp_filter_update(&mut expected_x, &mut expected_p, &h, &v, &r).unwrap();
    let update = |x: &mut [f64], p: &mut [f64], h: &[f64], r: &[f64]| unsafe {
        sidereon_ppp_filter_update(
            x.as_mut_ptr(),
            x.len(),
            p.as_mut_ptr(),
            p.len(),
            h.as_ptr(),
            h.len(),
            v.as_ptr(),
            v.len(),
            r.as_ptr(),
            r.len(),
        )
    };
    assert_eq!(update(&mut x, &mut p, &h, &r), SidereonStatus::Ok);
    assert_eq!(x.map(f64::to_bits), expected_x.map(f64::to_bits));
    assert_eq!(p.map(f64::to_bits), expected_p.map(f64::to_bits));
    assert_eq!(
        update(&mut x, &mut p, &[0.0; 6], &[0.0; 4]),
        SidereonStatus::Solve
    );
    assert_eq!(
        update(&mut x, &mut p, &h[..5], &r),
        SidereonStatus::InvalidArgument
    );
    assert_eq!(x.map(f64::to_bits), expected_x.map(f64::to_bits));
    assert_eq!(p.map(f64::to_bits), expected_p.map(f64::to_bits));
}
