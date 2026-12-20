use super::*;
use crate::engine_error::{
    engine_error_operation_boundary, engine_f64, field_error_value, record_engine_error,
    SidereonEngineErrorFamily,
};
use serde_json::{json, Value};
use sidereon_core::igs_erp::{
    ErpError, ErpEvalOptions, ErpNutationOffset, ErpOutOfRangePolicy, ErpZonalTidePolicy,
    IgsErpFile,
};

/// Parsed IGS Earth Rotation Parameters. Release with sidereon_igs_erp_free.
pub struct SidereonIgsErp {
    inner: IgsErpFile,
}

#[repr(C)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub struct SidereonIgsErpEvalOptionsV1 {
    /// 0 refuses regularized values and 1 restores IERS 2010 zonal tides.
    pub restore_zonal_tides: u8,
    /// 0 requires coverage and 1 uses RTKLIB extrapolation.
    pub extrapolate: u8,
}

#[repr(C)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub struct SidereonIgsErpValue {
    pub mjd_utc: f64,
    pub xp_rad: f64,
    pub yp_rad: f64,
    pub ut1_minus_utc_s: f64,
    pub ut1_minus_tai_s: f64,
    pub lod_s_d: f64,
    pub xpr_rad_d: f64,
    pub ypr_rad_d: f64,
    pub has_xpr: u8,
    pub has_ypr: u8,
    pub extrapolated: u8,
    pub zonal_tides_restored: u8,
}

fn erp_error(op: &str, error: impl std::fmt::Display) -> SidereonStatus {
    set_last_error(format!("{op}: {error}"));
    SidereonStatus::InvalidArgument
}

fn igs_erp_error_value(error: &ErpError) -> Value {
    match error {
        ErpError::EmptyInput => json!({
            "kind": "empty_input",
            "fields": {},
        }),
        ErpError::InvalidUtf8 => json!({
            "kind": "invalid_utf8",
            "fields": {},
        }),
        ErpError::UnsupportedVersion { line, reason } => json!({
            "kind": "unsupported_version",
            "fields": {"line": line, "reason": reason},
        }),
        ErpError::InvalidHeader { line, reason } => json!({
            "kind": "invalid_header",
            "fields": {"line": line, "reason": reason},
        }),
        ErpError::MixedConventions { line } => json!({
            "kind": "mixed_conventions",
            "fields": {"line": line},
        }),
        ErpError::MalformedLine { line, reason } => json!({
            "kind": "malformed_line",
            "fields": {"line": line, "reason": reason},
        }),
        ErpError::MalformedField { line, error } => json!({
            "kind": "malformed_field",
            "fields": {"line": line, "cause": field_error_value(error)},
        }),
        ErpError::ZonalTidesRemoved { ut1, lod } => json!({
            "kind": "zonal_tides_removed",
            "fields": {
                "ut1": format!("{ut1:?}"),
                "lod": format!("{lod:?}"),
            },
        }),
        ErpError::OutOfCoverage {
            requested_mjd,
            first_mjd,
            last_mjd,
        } => json!({
            "kind": "out_of_coverage",
            "fields": {
                "requested_mjd": engine_f64(*requested_mjd),
                "first_mjd": engine_f64(*first_mjd),
                "last_mjd": engine_f64(*last_mjd),
            },
        }),
        ErpError::InvalidInput { field, reason } => json!({
            "kind": "invalid_input",
            "fields": {"field": field, "reason": reason},
        }),
        ErpError::ProviderError(nested) => json!({
            "kind": "provider_error",
            "fields": {"cause": crate::orbit_fit::frame_transform_error_value(nested)},
        }),
        other => json!({
            "kind": "unknown",
            "fields": {"message": other.to_string()},
        }),
    }
}

fn map_igs_erp_error(op: &str, error: &ErpError) -> SidereonStatus {
    record_engine_error(
        SidereonEngineErrorFamily::IgsErp,
        op,
        igs_erp_error_value(error),
    );
    erp_error(op, error)
}

fn erp_tide_policy(op: &str, restore: u8) -> Result<ErpZonalTidePolicy, SidereonStatus> {
    match restore {
        0 => Ok(ErpZonalTidePolicy::RefuseRegularized),
        1 => Ok(ErpZonalTidePolicy::RestoreIers2010),
        _ => Err(erp_error(op, "invalid zonal tide policy")),
    }
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_igs_erp_parse(
    data: *const u8,
    len: usize,
    out: *mut *mut SidereonIgsErp,
) -> SidereonStatus {
    const OP: &str = "sidereon_igs_erp_parse";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        *out = ptr::null_mut();
        let bytes = c_try!(require_slice(data, len, OP, "data"));
        let inner = c_try!(IgsErpFile::parse_bytes(bytes).map_err(|e| map_igs_erp_error(OP, &e)));
        write_boxed_handle(out, SidereonIgsErp { inner });
        SidereonStatus::Ok
    })
}

/// Evaluate at UTC MJD. NULL options use strict coverage and require full UT1 and LOD.
#[no_mangle]
pub unsafe extern "C" fn sidereon_igs_erp_evaluate_at_utc_mjd(
    erp: *const SidereonIgsErp,
    mjd_utc: f64,
    options: *const SidereonIgsErpEvalOptionsV1,
    out: *mut SidereonIgsErpValue,
) -> SidereonStatus {
    const OP: &str = "sidereon_igs_erp_evaluate_at_utc_mjd";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let erp = c_try!(require_ref(erp, OP, "erp"));
        let out = c_try!(require_out(out, OP, "out"));
        let mut core = ErpEvalOptions::new();
        if let Some(options) = options.as_ref() {
            core.zonal_tide_policy = c_try!(erp_tide_policy(OP, options.restore_zonal_tides));
            core.out_of_range_policy = match options.extrapolate {
                0 => ErpOutOfRangePolicy::Strict,
                1 => ErpOutOfRangePolicy::ExtrapolateRtklib,
                _ => return erp_error(OP, "invalid extrapolation policy"),
            };
        }
        let value = c_try!(erp
            .inner
            .evaluate_at_utc_mjd(mjd_utc, core)
            .map_err(|e| map_igs_erp_error(OP, &e)));
        *out = SidereonIgsErpValue {
            mjd_utc: value.mjd_utc,
            xp_rad: value.xp_rad,
            yp_rad: value.yp_rad,
            ut1_minus_utc_s: value.ut1_minus_utc_s,
            ut1_minus_tai_s: value.ut1_minus_tai_s,
            lod_s_d: value.lod_s_d,
            xpr_rad_d: value.xpr_rad_d.unwrap_or(0.0),
            ypr_rad_d: value.ypr_rad_d.unwrap_or(0.0),
            has_xpr: u8::from(value.xpr_rad_d.is_some()),
            has_ypr: u8::from(value.ypr_rad_d.is_some()),
            extrapolated: u8::from(value.extrapolated),
            zonal_tides_restored: u8::from(value.zonal_tides_restored),
        };
        SidereonStatus::Ok
    })
}

/// Serialize the file's header and native rows as JSON. Absent measurements
/// are null. UT1 and LOD offsets use the conventions stated in the header.
#[no_mangle]
pub unsafe extern "C" fn sidereon_igs_erp_records_json(
    erp: *const SidereonIgsErp,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_igs_erp_records_json";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let erp = c_try!(require_ref(erp, OP, "erp"));
        let header = &erp.inner.header;
        let records: Vec<_> = erp.inner.records.iter().map(|r| {
            let nutation = match &r.nutation {
                Some(ErpNutationOffset::DpsiDeps { dpsi_rad, deps_rad, dpsi_sigma_rad, deps_sigma_rad, .. }) =>
                    json!({"dpsi_rad": dpsi_rad, "deps_rad": deps_rad, "dpsi_sigma_rad": dpsi_sigma_rad, "deps_sigma_rad": deps_sigma_rad}),
                Some(ErpNutationOffset::DxDy { dx_rad, dy_rad, dx_sigma_rad, dy_sigma_rad, .. }) =>
                    json!({"dx_rad": dx_rad, "dy_rad": dy_rad, "dx_sigma_rad": dx_sigma_rad, "dy_sigma_rad": dy_sigma_rad}),
                _ => serde_json::Value::Null,
            };
            json!({
                "mjd_utc": r.mjd_utc, "xp_rad": r.xp_rad, "yp_rad": r.yp_rad, "ut1_s": r.ut1_s, "lod_s_d": r.lod_s_d,
                "xp_sigma_rad": r.xp_sigma_rad, "yp_sigma_rad": r.yp_sigma_rad, "ut1_sigma_s": r.ut1_sigma_s,
                "lod_sigma_s_d": r.lod_sigma_s_d, "nr": r.nr, "nf": r.nf, "nt": r.nt,
                "xpr_rad_d": r.xpr_rad_d, "ypr_rad_d": r.ypr_rad_d,
                "xpr_sigma_rad_d": r.xpr_sigma_rad_d, "ypr_sigma_rad_d": r.ypr_sigma_rad_d,
                "correlations": r.correlations.map(|c| json!({"xy": c.xy, "x_ut1": c.x_ut1, "y_ut1": c.y_ut1})),
                "nutation": nutation,
            })
        }).collect();
        let text = json!({
            "version": header.version, "ut1_convention": format!("{:?}", header.ut1_convention),
            "lod_convention": format!("{:?}", header.lod_convention), "comments": header.comments,
            "records": records,
        })
        .to_string();
        c_try!(copy_prefix_to_c(
            OP,
            "out",
            text.as_bytes(),
            out,
            len,
            out_written,
            out_required
        ));
        SidereonStatus::Ok
    })
}

/// Convert ERP data to an Earth orientation provider for frame functions.
#[no_mangle]
pub unsafe extern "C" fn sidereon_igs_erp_to_iers2010_provider(
    erp: *const SidereonIgsErp,
    restore_zonal_tides: u8,
    out: *mut *mut SidereonIers2010EarthOrientationProvider,
) -> SidereonStatus {
    const OP: &str = "sidereon_igs_erp_to_iers2010_provider";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        *out = ptr::null_mut();
        let erp = c_try!(require_ref(erp, OP, "erp"));
        let policy = c_try!(erp_tide_policy(OP, restore_zonal_tides));
        let inner = c_try!(erp
            .inner
            .to_iers2010_provider(policy)
            .map_err(|e| map_igs_erp_error(OP, &e)));
        write_boxed_handle(
            out,
            SidereonIers2010EarthOrientationProvider {
                inner: Arc::new(inner),
            },
        );
        SidereonStatus::Ok
    })
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_igs_erp_free(erp: *mut SidereonIgsErp) {
    free_boxed(erp);
}

#[test]
fn igs_erp_interpolation_matches_engine() {
    let bytes = include_bytes!("../tests/fixtures/igs_erp/IGS0OPSFIN_20240350000_07D_01D_ERP.ERP");
    let expected = IgsErpFile::parse_bytes(bytes)
        .unwrap()
        .evaluate_at_utc_mjd(60345.75, ErpEvalOptions::new())
        .unwrap();
    unsafe {
        let mut handle = ptr::null_mut();
        let mut value = std::mem::MaybeUninit::uninit();
        assert_eq!(
            sidereon_igs_erp_parse(bytes.as_ptr(), bytes.len(), &mut handle),
            SidereonStatus::Ok
        );
        assert_eq!(
            sidereon_igs_erp_evaluate_at_utc_mjd(handle, 60345.75, ptr::null(), value.as_mut_ptr()),
            SidereonStatus::Ok
        );
        let value = value.assume_init();
        assert_eq!(
            value.ut1_minus_utc_s.to_bits(),
            expected.ut1_minus_utc_s.to_bits()
        );
        assert_eq!(value.xp_rad.to_bits(), expected.xp_rad.to_bits());
        assert_eq!(value.yp_rad.to_bits(), expected.yp_rad.to_bits());
        assert_eq!(value.lod_s_d.to_bits(), expected.lod_s_d.to_bits());
        sidereon_igs_erp_free(handle);
    }
}

#[test]
fn igs_erp_errors_record_engine_family_and_clear_stale_state() {
    unsafe {
        let mut handle = ptr::null_mut();
        assert_eq!(
            sidereon_igs_erp_parse(b"".as_ptr(), 0, &mut handle),
            SidereonStatus::InvalidArgument
        );
        let (info, payload) = crate::engine_error::snapshot_engine_error_for_test().unwrap();
        assert_eq!(info.family, SidereonEngineErrorFamily::IgsErp);
        let detail: serde_json::Value = serde_json::from_str(&payload).unwrap();
        assert_eq!(detail["error"]["kind"], "empty_input");

        let bytes =
            include_bytes!("../tests/fixtures/igs_erp/IGS0OPSFIN_20240350000_07D_01D_ERP.ERP");
        assert_eq!(
            sidereon_igs_erp_parse(bytes.as_ptr(), bytes.len(), &mut handle),
            SidereonStatus::Ok
        );
        assert!(crate::engine_error::snapshot_engine_error_for_test().is_none());

        // Strict out-of-coverage query records OutOfCoverage with exact MJD bounds.
        let mut value = std::mem::MaybeUninit::uninit();
        assert_eq!(
            sidereon_igs_erp_evaluate_at_utc_mjd(handle, 50000.0, ptr::null(), value.as_mut_ptr()),
            SidereonStatus::InvalidArgument
        );
        let (info, payload) = crate::engine_error::snapshot_engine_error_for_test().unwrap();
        assert_eq!(info.family, SidereonEngineErrorFamily::IgsErp);
        let detail: serde_json::Value = serde_json::from_str(&payload).unwrap();
        assert_eq!(detail["error"]["kind"], "out_of_coverage");
        assert!(detail["error"]["fields"]["requested_mjd"].is_object());
        assert!(detail["error"]["fields"]["first_mjd"].is_object());
        assert!(detail["error"]["fields"]["last_mjd"].is_object());

        // Early null failure clears stale engine error and zeroes counts.
        let (mut written, mut required) = (3, 3);
        assert_eq!(
            sidereon_igs_erp_records_json(
                ptr::null(),
                ptr::null_mut(),
                0,
                &mut written,
                &mut required
            ),
            SidereonStatus::NullPointer
        );
        assert_eq!((written, required), (0, 0));
        assert!(crate::engine_error::snapshot_engine_error_for_test().is_none());
        sidereon_igs_erp_free(handle);
    }
}
