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
    pub(crate) inner: IgsErpFile,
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

pub(crate) fn map_igs_erp_error(op: &str, error: &ErpError) -> SidereonStatus {
    record_engine_error(
        SidereonEngineErrorFamily::IgsErp,
        op,
        igs_erp_error_value(error),
    );
    erp_error(op, error);
    status_or_ut1(error, SidereonStatus::InvalidArgument)
}

pub(crate) fn erp_tide_policy(op: &str, restore: u8) -> Result<ErpZonalTidePolicy, SidereonStatus> {
    match restore {
        0 => Ok(ErpZonalTidePolicy::RefuseRegularized),
        1 => Ok(ErpZonalTidePolicy::RestoreIers2010),
        _ => Err(erp_error(op, "invalid zonal tide policy")),
    }
}

pub(crate) unsafe fn erp_options_from_c(
    op: &str,
    options: *const SidereonIgsErpEvalOptionsV1,
) -> Result<ErpEvalOptions, SidereonStatus> {
    let mut core = ErpEvalOptions::new();
    if let Some(options) = options.as_ref() {
        core.zonal_tide_policy = erp_tide_policy(op, options.restore_zonal_tides)?;
        core.out_of_range_policy = match options.extrapolate {
            0 => ErpOutOfRangePolicy::Strict,
            1 => ErpOutOfRangePolicy::ExtrapolateRtklib,
            _ => return Err(erp_error(op, "invalid extrapolation policy")),
        };
    }
    Ok(core)
}

pub(crate) fn erp_value_to_c(value: &sidereon_core::igs_erp::ErpValue) -> SidereonIgsErpValue {
    SidereonIgsErpValue {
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
    clear_outputs!([out], [erp, options]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let erp = c_try!(require_ref(erp, OP, "erp"));
        let out = c_try!(require_out(out, OP, "out"));
        let core = c_try!(erp_options_from_c(OP, options));
        let value = c_try!(erp
            .inner
            .evaluate_at_utc_mjd(mjd_utc, core)
            .map_err(|e| map_igs_erp_error(OP, &e)));
        *out = erp_value_to_c(&value);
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
    clear_outputs!([out_written, out_required; out => len], [erp]);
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

/// Convert ERP data to an Earth orientation provider for frame functions. A day
/// without celestial pole offsets gives no provider values;
/// `sidereon_igs_erp_to_iers2010_provider_with_policy` takes them as zero.
#[no_mangle]
pub unsafe extern "C" fn sidereon_igs_erp_to_iers2010_provider(
    erp: *const SidereonIgsErp,
    restore_zonal_tides: u8,
    out: *mut *mut SidereonIers2010EarthOrientationProvider,
) -> SidereonStatus {
    igs_erp_provider(
        "sidereon_igs_erp_to_iers2010_provider",
        erp,
        restore_zonal_tides,
        SidereonEopMissingFieldPolicy::Keep as u32,
        out,
    )
}

/// `sidereon_igs_erp_to_iers2010_provider` with a SidereonEopMissingFieldPolicy
/// for the days without celestial pole offsets. Zero offsets leave out up to
/// about 0.45 milliarcseconds: 14 mm on the ground and 60 mm at a GPS orbit.
///
/// Safety: erp must be a live handle; out must point to storage for a
/// SidereonIers2010EarthOrientationProvider*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_igs_erp_to_iers2010_provider_with_policy(
    erp: *const SidereonIgsErp,
    restore_zonal_tides: u8,
    missing_celestial_pole: u32,
    out: *mut *mut SidereonIers2010EarthOrientationProvider,
) -> SidereonStatus {
    igs_erp_provider(
        "sidereon_igs_erp_to_iers2010_provider_with_policy",
        erp,
        restore_zonal_tides,
        missing_celestial_pole,
        out,
    )
}

unsafe fn igs_erp_provider(
    op: &str,
    erp: *const SidereonIgsErp,
    restore_zonal_tides: u8,
    missing_celestial_pole: u32,
    out: *mut *mut SidereonIers2010EarthOrientationProvider,
) -> SidereonStatus {
    engine_error_operation_boundary(op, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, op, "out"));
        *out = ptr::null_mut();
        let erp = c_try!(require_ref(erp, op, "erp"));
        let policy = c_try!(erp_tide_policy(op, restore_zonal_tides));
        let missing = c_try!(crate::eop::missing_field_policy_from_c(
            op,
            "missing_celestial_pole",
            missing_celestial_pole
        ));
        let inner = c_try!(erp
            .inner
            .to_iers2010_provider_with_policy(policy, missing)
            .map_err(|e| map_igs_erp_error(op, &e)));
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

#[test]
fn igs_erp_records_provider_and_regularized_zonal_tides_match_engine() {
    use sidereon_core::astro::frames::EarthOrientationProvider;

    // 1. Regularized UT1R/LODR series (made_up_ut1r_lodr_1000.erp): refused by default, restored with flag = 1.
    let regularized_bytes = include_bytes!("../tests/fixtures/igs_erp/made_up_ut1r_lodr_1000.erp");
    let core_regularized = IgsErpFile::parse_bytes(regularized_bytes).unwrap();
    let mjd = core_regularized.records[2].mjd_utc + 0.25;
    unsafe {
        let mut handle = ptr::null_mut();
        assert_eq!(
            sidereon_igs_erp_parse(
                regularized_bytes.as_ptr(),
                regularized_bytes.len(),
                &mut handle
            ),
            SidereonStatus::Ok
        );

        // records_json preserves header conventions, correlations, and row count.
        let (mut written, mut required) = (0, 0);
        assert_eq!(
            sidereon_igs_erp_records_json(handle, ptr::null_mut(), 0, &mut written, &mut required),
            SidereonStatus::Ok
        );
        let mut buf = vec![0u8; required];
        assert_eq!(
            sidereon_igs_erp_records_json(
                handle,
                buf.as_mut_ptr(),
                buf.len(),
                &mut written,
                &mut required
            ),
            SidereonStatus::Ok
        );
        let parsed: serde_json::Value = serde_json::from_slice(&buf[..written]).unwrap();
        assert_eq!(parsed["version"], 2);
        assert_eq!(parsed["ut1_convention"], "Ut1rMinusUtc");
        assert_eq!(parsed["lod_convention"], "LodR");
        assert_eq!(
            parsed["records"].as_array().unwrap().len(),
            core_regularized.records.len()
        );
        assert!(parsed["records"][0]["correlations"]["xy"].is_f64());

        // Default evaluation refuses regularized UT1R with IgsErp::zonal_tides_removed.
        let mut val = std::mem::MaybeUninit::uninit();
        assert_eq!(
            sidereon_igs_erp_evaluate_at_utc_mjd(handle, mjd, ptr::null(), val.as_mut_ptr()),
            SidereonStatus::InvalidArgument
        );
        let (info, payload) = crate::engine_error::snapshot_engine_error_for_test().unwrap();
        assert_eq!(info.family, SidereonEngineErrorFamily::IgsErp);
        let detail: serde_json::Value = serde_json::from_str(&payload).unwrap();
        assert_eq!(detail["error"]["kind"], "zonal_tides_removed");
        assert_eq!(detail["error"]["fields"]["ut1"], "Ut1rMinusUtc");
        assert_eq!(detail["error"]["fields"]["lod"], "LodR");

        // to_iers2010_provider(restore_zonal_tides = 0) also refuses regularized series.
        let mut provider = ptr::null_mut();
        assert_eq!(
            sidereon_igs_erp_to_iers2010_provider(handle, 0, &mut provider),
            SidereonStatus::InvalidArgument
        );
        assert!(provider.is_null());

        // Restoring IERS 2010 zonal tides matches engine evaluate_at_utc_mjd bit for bit.
        let restore_opts = SidereonIgsErpEvalOptionsV1 {
            restore_zonal_tides: 1,
            extrapolate: 0,
        };
        let mut core_opts = ErpEvalOptions::new();
        core_opts.zonal_tide_policy = ErpZonalTidePolicy::RestoreIers2010;
        let exp_val = core_regularized
            .evaluate_at_utc_mjd(mjd, core_opts)
            .unwrap();
        assert_eq!(
            sidereon_igs_erp_evaluate_at_utc_mjd(handle, mjd, &restore_opts, val.as_mut_ptr()),
            SidereonStatus::Ok
        );
        let mut val = val.assume_init();
        assert_eq!(val.zonal_tides_restored, 1);
        assert_eq!(val.extrapolated, 0);
        assert_eq!(
            val.ut1_minus_utc_s.to_bits(),
            exp_val.ut1_minus_utc_s.to_bits()
        );
        assert_eq!(
            val.ut1_minus_tai_s.to_bits(),
            exp_val.ut1_minus_tai_s.to_bits()
        );
        assert_eq!(val.lod_s_d.to_bits(), exp_val.lod_s_d.to_bits());
        assert_eq!(val.xp_rad.to_bits(), exp_val.xp_rad.to_bits());
        assert_eq!(val.yp_rad.to_bits(), exp_val.yp_rad.to_bits());

        // Extrapolation outside coverage matches engine ExtrapolateRtklib bit for bit.
        let extrap_opts = SidereonIgsErpEvalOptionsV1 {
            restore_zonal_tides: 1,
            extrapolate: 1,
        };
        core_opts.out_of_range_policy = ErpOutOfRangePolicy::ExtrapolateRtklib;
        let late_mjd = core_regularized.records.last().unwrap().mjd_utc + 1.0;
        let exp_extrap = core_regularized
            .evaluate_at_utc_mjd(late_mjd, core_opts)
            .unwrap();
        assert_eq!(
            sidereon_igs_erp_evaluate_at_utc_mjd(
                handle,
                late_mjd,
                &extrap_opts,
                val_slot(&mut val)
            ),
            SidereonStatus::Ok
        );
        assert_eq!(val.extrapolated, 1);
        assert_eq!(
            val.ut1_minus_utc_s.to_bits(),
            exp_extrap.ut1_minus_utc_s.to_bits()
        );

        // to_iers2010_provider(restore_zonal_tides = 1) matches engine orientation bit for bit.
        assert_eq!(
            sidereon_igs_erp_to_iers2010_provider(handle, 1, &mut provider),
            SidereonStatus::Ok
        );
        let tdb_s = (mjd - 51544.5) * 86_400.0;
        // The file has no dX and dY: only the policy that takes them as zero
        // gives an orientation.
        let mut ori = std::mem::MaybeUninit::uninit();
        assert_ne!(
            crate::iers2010::sidereon_iers2010_earth_orientation_provider_orientation_at_tdb_seconds(
                provider,
                tdb_s,
                ori.as_mut_ptr()
            ),
            SidereonStatus::Ok
        );
        crate::iers2010::sidereon_iers2010_earth_orientation_provider_free(provider);
        assert_eq!(
            sidereon_igs_erp_to_iers2010_provider_with_policy(handle, 1, 3, &mut provider),
            SidereonStatus::InvalidArgument
        );
        assert!(provider.is_null());
        let zero = SidereonEopMissingFieldPolicy::Zero as u32;
        assert_eq!(
            sidereon_igs_erp_to_iers2010_provider_with_policy(handle, 1, zero, &mut provider),
            SidereonStatus::Ok
        );
        let core_prov = core_regularized
            .to_iers2010_provider_with_policy(
                ErpZonalTidePolicy::RestoreIers2010,
                sidereon_core::astro::time::eop::MissingFieldPolicy::Zero,
            )
            .unwrap();
        let exp_ori = core_prov.orientation_at_tdb_seconds(tdb_s).unwrap();
        assert_eq!(
            crate::iers2010::sidereon_iers2010_earth_orientation_provider_orientation_at_tdb_seconds(
                provider,
                tdb_s,
                ori.as_mut_ptr()
            ),
            SidereonStatus::Ok
        );
        let ori = ori.assume_init();
        let exp_pole = exp_ori.polar_motion();
        assert_eq!(
            ori.polar_motion_rad.map(f64::to_bits),
            [exp_pole.xp_rad.to_bits(), exp_pole.yp_rad.to_bits()]
        );
        assert_eq!(
            ori.earth_rotation_vector_itrf_rad_s.map(f64::to_bits),
            exp_ori.earth_rotation_vector_itrf_rad_s().map(f64::to_bits)
        );
        assert_eq!(
            ori.gcrf_to_itrf_matrix.map(|row| row.map(f64::to_bits)),
            exp_ori
                .gcrf_to_itrf_matrix()
                .map(|row| row.map(f64::to_bits))
        );
        crate::iers2010::sidereon_iers2010_earth_orientation_provider_free(provider);
        sidereon_igs_erp_free(handle);
    }
}

#[cfg(test)]
fn val_slot(v: &mut SidereonIgsErpValue) -> *mut SidereonIgsErpValue {
    v as *mut SidereonIgsErpValue
}
