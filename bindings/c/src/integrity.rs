use super::*;
use crate::engine_error::{
    engine_error_operation_boundary, record_engine_error, SidereonEngineErrorFamily,
};
use serde_json::json;
use sidereon::integrity::{
    erfc_inv as core_integrity_erfc_inv, error_ellipse_2x2 as core_integrity_error_ellipse_2x2,
    error_ellipse_2x2_unit as core_integrity_error_ellipse_2x2_unit,
    metric_cross as core_integrity_metric_cross, metric_sigma as core_integrity_metric_sigma,
    normal_q as core_integrity_normal_q, normal_q_inv as core_integrity_normal_q_inv,
    ErrorEllipse2 as CoreIntegrityErrorEllipse2, IntegrityError,
};

fn map_integrity_error(fn_name: &str, err: IntegrityError) -> SidereonStatus {
    let payload = match err {
        IntegrityError::NonFinite => json!({
            "kind": "non_finite",
            "fields": {},
        }),
        IntegrityError::NotPositiveSemidefinite => json!({
            "kind": "not_positive_semidefinite",
            "fields": {},
        }),
        IntegrityError::InvalidProbability { reason } => json!({
            "kind": "invalid_probability",
            "fields": { "reason": reason },
        }),
        IntegrityError::InvalidInput { field, reason } => json!({
            "kind": "invalid_input",
            "fields": { "field": field, "reason": reason },
        }),
        IntegrityError::Singular => json!({
            "kind": "singular",
            "fields": {},
        }),
    };
    record_engine_error(SidereonEngineErrorFamily::Integrity, fn_name, payload);
    set_last_error(format!("{fn_name}: {err:?}"));
    match err {
        IntegrityError::Singular => SidereonStatus::Solve,
        IntegrityError::NonFinite
        | IntegrityError::NotPositiveSemidefinite
        | IntegrityError::InvalidProbability { .. }
        | IntegrityError::InvalidInput { .. } => SidereonStatus::InvalidArgument,
    }
}

fn integrity_ellipse_to_c(ellipse: CoreIntegrityErrorEllipse2) -> SidereonErrorEllipse2 {
    SidereonErrorEllipse2 {
        confidence: ellipse.confidence,
        chi_square_scale: ellipse.chi_square_scale,
        semi_major: ellipse.semi_major,
        semi_minor: ellipse.semi_minor,
        orientation_rad: ellipse.orientation_rad,
    }
}

fn zero_integrity_ellipse() -> SidereonErrorEllipse2 {
    SidereonErrorEllipse2 {
        confidence: 0.0,
        chi_square_scale: 0.0,
        semi_major: 0.0,
        semi_minor: 0.0,
        orientation_rad: 0.0,
    }
}

/// Confidence ellipse for a symmetric 2x2 covariance block
/// (`sidereon::integrity::error_ellipse_2x2`).
///
/// Safety: covariance_row_major points to 4 doubles (row-major 2x2);
/// out_ellipse points to writable SidereonErrorEllipse2 storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_integrity_error_ellipse_2x2(
    covariance_row_major: *const f64,
    confidence: f64,
    out_ellipse: *mut SidereonErrorEllipse2,
) -> SidereonStatus {
    const OP: &str = "sidereon_integrity_error_ellipse_2x2";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_ellipse = c_try!(require_out(out_ellipse, OP, "out_ellipse"));
        let cov = match require_slice(covariance_row_major, 4, OP, "covariance_row_major") {
            Ok(raw) => [[raw[0], raw[1]], [raw[2], raw[3]]],
            Err(status) => {
                out_ellipse.write(zero_integrity_ellipse());
                return status;
            }
        };
        match core_integrity_error_ellipse_2x2(cov, confidence) {
            Ok(ellipse) => {
                out_ellipse.write(integrity_ellipse_to_c(ellipse));
                SidereonStatus::Ok
            }
            Err(err) => {
                out_ellipse.write(zero_integrity_ellipse());
                map_integrity_error(OP, err)
            }
        }
    })
}

/// One-sigma (unit chi-square scale) ellipse for a symmetric 2x2 covariance block
/// (`sidereon::integrity::error_ellipse_2x2_unit`).
///
/// Safety: covariance_row_major points to 4 doubles (row-major 2x2);
/// out_ellipse points to writable SidereonErrorEllipse2 storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_integrity_error_ellipse_2x2_unit(
    covariance_row_major: *const f64,
    out_ellipse: *mut SidereonErrorEllipse2,
) -> SidereonStatus {
    const OP: &str = "sidereon_integrity_error_ellipse_2x2_unit";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_ellipse = c_try!(require_out(out_ellipse, OP, "out_ellipse"));
        let cov = match require_slice(covariance_row_major, 4, OP, "covariance_row_major") {
            Ok(raw) => [[raw[0], raw[1]], [raw[2], raw[3]]],
            Err(status) => {
                out_ellipse.write(zero_integrity_ellipse());
                return status;
            }
        };
        match core_integrity_error_ellipse_2x2_unit(cov) {
            Ok(ellipse) => {
                out_ellipse.write(integrity_ellipse_to_c(ellipse));
                SidereonStatus::Ok
            }
            Err(err) => {
                out_ellipse.write(zero_integrity_ellipse());
                map_integrity_error(OP, err)
            }
        }
    })
}

/// Standard deviation for one gain row and per-measurement sigmas
/// (`sidereon::integrity::metric_sigma`).
///
/// Safety: gain_row and sigmas_m must each point to len doubles (or be NULL
/// when len is 0); out_sigma points to writable double storage.
/// `out_sigma` may alias an element of `gain_row` or `sigmas_m`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_integrity_metric_sigma(
    gain_row: *const f64,
    sigmas_m: *const f64,
    len: usize,
    out_sigma: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_integrity_metric_sigma";
    clear_outputs!([out_sigma], [gain_row => len, sigmas_m => len]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_sigma = c_try!(require_out(out_sigma, OP, "out_sigma"));
        let computed = (|| -> Result<f64, SidereonStatus> {
            let gain_row = require_slice(gain_row, len, OP, "gain_row")?;
            let sigmas_m = require_slice(sigmas_m, len, OP, "sigmas_m")?;
            Ok(core_integrity_metric_sigma(gain_row, sigmas_m))
        })();
        match computed {
            Ok(sigma) => {
                out_sigma.write(sigma);
                SidereonStatus::Ok
            }
            Err(status) => {
                out_sigma.write(0.0);
                status
            }
        }
    })
}

/// Covariance cross term for two gain rows and per-measurement sigmas
/// (`sidereon::integrity::metric_cross`).
///
/// Safety: gain_row_a, gain_row_b, and sigmas_m must each point to len doubles
/// (or be NULL when len is 0); out_cross points to writable double storage.
/// `out_cross` may alias an element of `gain_row_a`, `gain_row_b`, or `sigmas_m`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_integrity_metric_cross(
    gain_row_a: *const f64,
    gain_row_b: *const f64,
    sigmas_m: *const f64,
    len: usize,
    out_cross: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_integrity_metric_cross";
    clear_outputs!([out_cross], [gain_row_a => len, gain_row_b => len, sigmas_m => len]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_cross = c_try!(require_out(out_cross, OP, "out_cross"));
        let computed = (|| -> Result<f64, SidereonStatus> {
            let gain_row_a = require_slice(gain_row_a, len, OP, "gain_row_a")?;
            let gain_row_b = require_slice(gain_row_b, len, OP, "gain_row_b")?;
            let sigmas_m = require_slice(sigmas_m, len, OP, "sigmas_m")?;
            Ok(core_integrity_metric_cross(
                gain_row_a, gain_row_b, sigmas_m,
            ))
        })();
        match computed {
            Ok(cross) => {
                out_cross.write(cross);
                SidereonStatus::Ok
            }
            Err(status) => {
                out_cross.write(0.0);
                status
            }
        }
    })
}

/// Upper tail probability of the standard normal distribution
/// (`sidereon::integrity::normal_q`).
#[no_mangle]
pub extern "C" fn sidereon_integrity_normal_q(x: f64) -> f64 {
    core_integrity_normal_q(x)
}

/// Inverse complementary error function for `y` in `(0, 2)`
/// (`sidereon::integrity::erfc_inv`).
///
/// Safety: out_has_value and out_value must point to disjoint writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_integrity_erfc_inv(
    y: f64,
    out_has_value: *mut bool,
    out_value: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_integrity_erfc_inv";
    clear_outputs!([out_has_value, out_value], []);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        if !out_has_value.is_null() && !out_value.is_null() {
            let outputs = [
                Some((
                    c_try!(checked_output_range(OP, out_has_value, 1, "out_has_value")),
                    "out_has_value",
                )),
                Some((
                    c_try!(checked_output_range(OP, out_value, 1, "out_value")),
                    "out_value",
                )),
            ];
            c_try!(reject_overlapping_optional_outputs(OP, &outputs));
        }
        let out_has_value = c_try!(require_out(out_has_value, OP, "out_has_value"));
        let out_value = c_try!(require_out(out_value, OP, "out_value"));
        *out_has_value = false;
        *out_value = 0.0;
        if let Some(value) = core_integrity_erfc_inv(y) {
            *out_has_value = true;
            *out_value = value;
        }
        SidereonStatus::Ok
    })
}

/// Inverse standard normal upper tail probability for `p` in `(0, 1)`
/// (`sidereon::integrity::normal_q_inv`).
///
/// Safety: out_has_value and out_value must point to disjoint writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_integrity_normal_q_inv(
    p: f64,
    out_has_value: *mut bool,
    out_value: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_integrity_normal_q_inv";
    clear_outputs!([out_has_value, out_value], []);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        if !out_has_value.is_null() && !out_value.is_null() {
            let outputs = [
                Some((
                    c_try!(checked_output_range(OP, out_has_value, 1, "out_has_value")),
                    "out_has_value",
                )),
                Some((
                    c_try!(checked_output_range(OP, out_value, 1, "out_value")),
                    "out_value",
                )),
            ];
            c_try!(reject_overlapping_optional_outputs(OP, &outputs));
        }
        let out_has_value = c_try!(require_out(out_has_value, OP, "out_has_value"));
        let out_value = c_try!(require_out(out_value, OP, "out_value"));
        *out_has_value = false;
        *out_value = 0.0;
        if let Some(value) = core_integrity_normal_q_inv(p) {
            *out_has_value = true;
            *out_value = value;
        }
        SidereonStatus::Ok
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine_error::{
        sidereon_last_engine_error_info, sidereon_last_engine_error_payload,
    };

    fn read_last_engine_error_json() -> serde_json::Value {
        let mut info = SidereonEngineErrorInfo {
            family: SidereonEngineErrorFamily::None,
            payload_len: 0,
        };
        assert_eq!(
            unsafe { sidereon_last_engine_error_info(&mut info) },
            SidereonStatus::Ok
        );
        let mut buf = vec![0u8; info.payload_len + 1];
        let mut written = 0usize;
        let mut required = 0usize;
        assert_eq!(
            unsafe {
                sidereon_last_engine_error_payload(
                    buf.as_mut_ptr(),
                    buf.len(),
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        serde_json::from_slice(&buf[..written]).expect("valid engine error JSON")
    }

    #[test]
    fn integrity_surface_matches_engine_bit_for_bit() {
        let cov = [[4.0, 1.25], [1.25, 9.0]];
        let flat = [4.0, 1.25, 1.25, 9.0];

        let expected_95 = core_integrity_error_ellipse_2x2(cov, 0.95).expect("95% ellipse");
        let mut got_95 = zero_integrity_ellipse();
        assert_eq!(
            unsafe { sidereon_integrity_error_ellipse_2x2(flat.as_ptr(), 0.95, &mut got_95) },
            SidereonStatus::Ok
        );
        assert_eq!(
            got_95.confidence.to_bits(),
            expected_95.confidence.to_bits()
        );
        assert_eq!(
            got_95.chi_square_scale.to_bits(),
            expected_95.chi_square_scale.to_bits()
        );
        assert_eq!(
            got_95.semi_major.to_bits(),
            expected_95.semi_major.to_bits()
        );
        assert_eq!(
            got_95.semi_minor.to_bits(),
            expected_95.semi_minor.to_bits()
        );
        assert_eq!(
            got_95.orientation_rad.to_bits(),
            expected_95.orientation_rad.to_bits()
        );

        let expected_unit = core_integrity_error_ellipse_2x2_unit(cov).expect("unit ellipse");
        let mut got_unit = zero_integrity_ellipse();
        assert_eq!(
            unsafe { sidereon_integrity_error_ellipse_2x2_unit(flat.as_ptr(), &mut got_unit) },
            SidereonStatus::Ok
        );
        assert_eq!(
            got_unit.confidence.to_bits(),
            expected_unit.confidence.to_bits()
        );
        assert_eq!(
            got_unit.chi_square_scale.to_bits(),
            expected_unit.chi_square_scale.to_bits()
        );
        assert_eq!(
            got_unit.semi_major.to_bits(),
            expected_unit.semi_major.to_bits()
        );
        assert_eq!(
            got_unit.semi_minor.to_bits(),
            expected_unit.semi_minor.to_bits()
        );
        assert_eq!(
            got_unit.orientation_rad.to_bits(),
            expected_unit.orientation_rad.to_bits()
        );

        let bad_cov = [1.0, 5.0, 5.0, 1.0];
        assert_eq!(
            unsafe { sidereon_integrity_error_ellipse_2x2_unit(bad_cov.as_ptr(), &mut got_unit) },
            SidereonStatus::InvalidArgument
        );
        let mut info = SidereonEngineErrorInfo {
            family: SidereonEngineErrorFamily::None,
            payload_len: 0,
        };
        assert_eq!(
            unsafe { sidereon_last_engine_error_info(&mut info) },
            SidereonStatus::Ok
        );
        assert_eq!(info.family, SidereonEngineErrorFamily::Integrity);

        let ga = [0.25, -0.5, 0.75, 0.125];
        let gb = [-0.1, 0.4, 0.2, -0.3];
        let sigmas = [1.5, 2.0, 0.8, 1.2];
        let mut sigma = 0.0;
        let mut cross = 0.0;
        assert_eq!(
            unsafe {
                sidereon_integrity_metric_sigma(ga.as_ptr(), sigmas.as_ptr(), ga.len(), &mut sigma)
            },
            SidereonStatus::Ok
        );
        assert_eq!(
            sigma.to_bits(),
            core_integrity_metric_sigma(&ga, &sigmas).to_bits()
        );
        assert_eq!(
            unsafe {
                sidereon_integrity_metric_cross(
                    ga.as_ptr(),
                    gb.as_ptr(),
                    sigmas.as_ptr(),
                    ga.len(),
                    &mut cross,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(
            cross.to_bits(),
            core_integrity_metric_cross(&ga, &gb, &sigmas).to_bits()
        );

        for x in [-3.5, 0.0, 1.96, 5.0] {
            assert_eq!(
                sidereon_integrity_normal_q(x).to_bits(),
                core_integrity_normal_q(x).to_bits()
            );
        }

        for y in [0.0, 1.0e-7, 0.5, 1.0, 1.9, 2.0] {
            let mut has = false;
            let mut val = 0.0;
            assert_eq!(
                unsafe { sidereon_integrity_erfc_inv(y, &mut has, &mut val) },
                SidereonStatus::Ok
            );
            match core_integrity_erfc_inv(y) {
                Some(exp) => {
                    assert!(has);
                    assert_eq!(val.to_bits(), exp.to_bits());
                }
                None => assert!(!has),
            }
        }

        for p in [0.0, 1.0e-7, 0.025, 0.5, 0.99, 1.0] {
            let mut has = false;
            let mut val = 0.0;
            assert_eq!(
                unsafe { sidereon_integrity_normal_q_inv(p, &mut has, &mut val) },
                SidereonStatus::Ok
            );
            match core_integrity_normal_q_inv(p) {
                Some(exp) => {
                    assert!(has);
                    assert_eq!(val.to_bits(), exp.to_bits());
                }
                None => assert!(!has),
            }
        }

        // Schema v1 `"fields"` envelope on Integrity engine-error payloads.
        assert_eq!(
            unsafe { sidereon_integrity_error_ellipse_2x2(flat.as_ptr(), 1.5, &mut got_95) },
            SidereonStatus::InvalidArgument
        );
        let prob_json = read_last_engine_error_json();
        assert_eq!(prob_json["schema_version"], 1);
        assert_eq!(prob_json["family"], "integrity");
        assert_eq!(prob_json["error"]["kind"], "invalid_probability");
        assert!(prob_json["error"]["fields"].is_object());
        assert!(prob_json["error"]["fields"]["reason"].is_string());
        assert!(prob_json["error"].get("reason").is_none());

        let nan_cov = [f64::NAN, 0.0, 0.0, 1.0];
        assert_eq!(
            unsafe { sidereon_integrity_error_ellipse_2x2_unit(nan_cov.as_ptr(), &mut got_unit) },
            SidereonStatus::InvalidArgument
        );
        let nf_json = read_last_engine_error_json();
        assert_eq!(nf_json["schema_version"], 1);
        assert_eq!(nf_json["error"]["kind"], "non_finite");
        assert!(nf_json["error"]["fields"].is_object());

        assert_eq!(
            unsafe { sidereon_integrity_error_ellipse_2x2_unit(bad_cov.as_ptr(), &mut got_unit) },
            SidereonStatus::InvalidArgument
        );
        let psd_json = read_last_engine_error_json();
        assert_eq!(psd_json["error"]["kind"], "not_positive_semidefinite");
        assert!(psd_json["error"]["fields"].is_object());

        // Also pin the mapper for InvalidInput and Singular directly.
        assert_eq!(
            map_integrity_error(
                "test_op",
                IntegrityError::InvalidInput {
                    field: "covariance",
                    reason: "invalid",
                },
            ),
            SidereonStatus::InvalidArgument
        );
        let input_json = read_last_engine_error_json();
        assert_eq!(input_json["schema_version"], 1);
        assert_eq!(input_json["error"]["kind"], "invalid_input");
        assert_eq!(input_json["error"]["fields"]["field"], "covariance");
        assert_eq!(input_json["error"]["fields"]["reason"], "invalid");
        assert!(input_json["error"].get("field").is_none());
        assert!(input_json["error"].get("reason").is_none());

        assert_eq!(
            map_integrity_error("test_op", IntegrityError::Singular),
            SidereonStatus::Solve
        );
        let singular_json = read_last_engine_error_json();
        assert_eq!(singular_json["error"]["kind"], "singular");
        assert!(singular_json["error"]["fields"].is_object());

        // In-place aliasing for metric_sigma and metric_cross.
        let expected_sigma = core_integrity_metric_sigma(&ga, &sigmas);
        let expected_cross = core_integrity_metric_cross(&ga, &gb, &sigmas);
        let mut ga_alias = ga;
        assert_eq!(
            unsafe {
                sidereon_integrity_metric_sigma(
                    ga_alias.as_ptr(),
                    sigmas.as_ptr(),
                    ga_alias.len(),
                    ga_alias.as_mut_ptr(),
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(ga_alias[0].to_bits(), expected_sigma.to_bits());

        let mut sig_alias = sigmas;
        assert_eq!(
            unsafe {
                sidereon_integrity_metric_cross(
                    ga.as_ptr(),
                    gb.as_ptr(),
                    sig_alias.as_ptr(),
                    ga.len(),
                    sig_alias.as_mut_ptr(),
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(sig_alias[0].to_bits(), expected_cross.to_bits());
    }
}
