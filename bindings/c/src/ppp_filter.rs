use super::*;
use crate::engine_error::{
    engine_error_operation_boundary, record_engine_error, SidereonEngineErrorFamily,
};
use sidereon::precise_positioning::{ppp_filter_update, PppFilterError};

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
fn ppp_update_follows_core_for_rank_deficient_innovations() {
    use crate::engine_error::snapshot_engine_error_for_test;

    let innovation = [1.0, 2.0];
    for (state, covariance, design, noise) in [
        (vec![1.0], vec![1.0], vec![0.3, 0.3], [0.0; 4]),
        (
            vec![1.0, f64::NAN],
            vec![1.0, 0.0, 0.0, 0.0],
            vec![0.3, 0.0, 0.3, 0.0],
            [0.0; 4],
        ),
        (vec![0.0], vec![1.0], vec![1.0; 2], [0.09; 4]),
        (vec![], vec![], vec![], [0.09; 4]),
        (vec![1.0], vec![2.0], vec![0.0; 2], [0.0; 4]),
    ] {
        let (mut x, mut p) = (state.clone(), covariance.clone());
        let (mut expected_x, mut expected_p) = (state, covariance);
        let status = unsafe {
            sidereon_ppp_filter_update(
                x.as_mut_ptr(),
                x.len(),
                p.as_mut_ptr(),
                p.len(),
                design.as_ptr(),
                design.len(),
                innovation.as_ptr(),
                innovation.len(),
                noise.as_ptr(),
                noise.len(),
            )
        };
        match ppp_filter_update(
            &mut expected_x,
            &mut expected_p,
            &design,
            &innovation,
            &noise,
        ) {
            Ok(()) => assert_eq!(status, SidereonStatus::Ok),
            Err(PppFilterError::SingularInnovation) => {
                assert_eq!(status, SidereonStatus::Solve);
                let (info, payload) = snapshot_engine_error_for_test().unwrap();
                assert_eq!(info.family, SidereonEngineErrorFamily::PppFilter);
                let detail: serde_json::Value = serde_json::from_str(&payload).unwrap();
                assert_eq!(detail["error"]["kind"], "singular_innovation");
            }
            Err(err) => panic!("{err}"),
        }
        let bits = |values: &[f64]| values.iter().map(|v| v.to_bits()).collect::<Vec<_>>();
        assert_eq!(bits(&x), bits(&expected_x));
        assert_eq!(bits(&p), bits(&expected_p));
    }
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
