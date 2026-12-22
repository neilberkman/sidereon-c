use super::*;

// ===========================================================================

/// One satellite visible above the elevation mask at one epoch, from
/// sidereon_sp3_geometry_visible.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonGeometryVisible {
    /// Satellite identifier (RINEX token, for example G08).
    pub satellite: SidereonSatelliteToken,
    /// Topocentric elevation, degrees.
    pub elevation_deg: f64,
    /// Topocentric azimuth, degrees in [0, 360).
    pub azimuth_deg: f64,
}

/// Visible-satellite count for one sampled epoch, from
/// sidereon_sp3_geometry_visibility_series.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonVisibilitySeriesPoint {
    /// Zero-based sample index from the window start.
    pub step_index: usize,
    /// Number of satellites visible at this sample.
    pub n_visible: usize,
}

/// One sampled visibility pass, from sidereon_sp3_geometry_passes.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonVisibilityPass {
    /// Satellite identifier (RINEX token, for example G08).
    pub satellite: SidereonSatelliteToken,
    /// Zero-based sample index of the first above-mask sample.
    pub rise_step_index: usize,
    /// Zero-based sample index of the last above-mask sample.
    pub set_step_index: usize,
    /// Maximum sampled elevation in the pass, degrees.
    pub peak_elevation_deg: f64,
    /// Zero-based sample index of the maximum sampled elevation.
    pub peak_step_index: usize,
}

/// Copy the stable lowercase label for a SidereonObservabilityTier enum value
/// into out. Mirrors Python's ObservabilityTier.label and wasm's
/// observabilityTierLabel in the C naming convention.
///
/// Safety: out points to len writable bytes or is NULL when len is 0;
/// out_written and out_required point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_observability_tier_label(
    tier: u32,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], []);
    ffi_boundary(
        "sidereon_observability_tier_label",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_observability_tier_label",
                out_written,
                out_required
            ));
            let label = match tier {
                value if value == SidereonObservabilityTier::RankDeficient as u32 => {
                    "rank_deficient"
                }
                value if value == SidereonObservabilityTier::ZeroRedundancy as u32 => {
                    "zero_redundancy"
                }
                value if value == SidereonObservabilityTier::Weak as u32 => "weak",
                value if value == SidereonObservabilityTier::Nominal as u32 => "nominal",
                _ => {
                    set_last_error(format!(
                        "sidereon_observability_tier_label: invalid tier {tier}"
                    ));
                    return SidereonStatus::InvalidArgument;
                }
            };
            c_try!(copy_prefix_to_c(
                "sidereon_observability_tier_label",
                "out",
                label.as_bytes(),
                out,
                len,
                out_written,
                out_required,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Compute topocentric azimuth and elevation in radians using RTKLIB's
/// ECEF-to-ENU rotation and line-of-sight geometry.
/// Undefined angles are returned as NaNs.
///
/// Safety: receiver_ecef_m and satellite_ecef_m must each point to three
/// readable doubles in metres; out_az_el_rad must point to writable
/// SidereonAzimuthElevationRad storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_azimuth_elevation_rtklib(
    receiver_ecef_m: *const f64,
    satellite_ecef_m: *const f64,
    out_az_el_rad: *mut SidereonAzimuthElevationRad,
) -> SidereonStatus {
    const OP: &str = "sidereon_azimuth_elevation_rtklib";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_az_el_rad, OP, "out_az_el_rad"));
        *out = SidereonAzimuthElevationRad::default();
        let receiver = c_try!(read_vec3(OP, "receiver_ecef_m", receiver_ecef_m));
        let satellite = c_try!(read_vec3(OP, "satellite_ecef_m", satellite_ecef_m));
        let [azimuth_rad, elevation_rad] =
            sidereon_core::geometry::azimuth_elevation_rtklib(receiver, satellite);
        *out = SidereonAzimuthElevationRad {
            azimuth_rad,
            elevation_rad,
        };
        SidereonStatus::Ok
    })
}

/// Compute RTKLIB topocentric azimuth and elevation in radians. Non-finite
/// coordinates and undefined angles report a typed DOP error.
///
/// Safety: receiver_ecef_m and satellite_ecef_m must each point to three
/// readable doubles in metres; out_az_el_rad must point to disjoint writable
/// SidereonAzimuthElevationRad storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_try_azimuth_elevation_rtklib(
    receiver_ecef_m: *const f64,
    satellite_ecef_m: *const f64,
    out_az_el_rad: *mut SidereonAzimuthElevationRad,
) -> SidereonStatus {
    const OP: &str = "sidereon_try_azimuth_elevation_rtklib";
    engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_az_el_rad, OP, "out_az_el_rad"));
        out.write(SidereonAzimuthElevationRad::default());
        let receiver = c_try!(read_vec3(OP, "receiver_ecef_m", receiver_ecef_m));
        let satellite = c_try!(read_vec3(OP, "satellite_ecef_m", satellite_ecef_m));
        let [azimuth_rad, elevation_rad] = c_try!(guard_dop(OP, || {
            sidereon_core::geometry::try_azimuth_elevation_rtklib(receiver, satellite)
        }));
        out.write(SidereonAzimuthElevationRad {
            azimuth_rad,
            elevation_rad,
        });
        SidereonStatus::Ok
    })
}

/// Configurable cutoffs for `sidereon_geometry_quality_classify`, mirroring
/// `sidereon::geometry_quality::GeometryQualityThresholds`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SidereonGeometryQualityThresholds {
    /// Maximum accepted singular-value condition number for a full-rank solve
    /// with positive redundancy.
    pub cond_cutoff: f64,
    /// Maximum accepted GDOP for a full-rank solve with positive redundancy.
    pub gdop_cutoff: f64,
}

/// Return the default geometry-quality classification thresholds
/// (`GeometryQualityThresholds::default()`).
#[no_mangle]
pub extern "C" fn sidereon_geometry_quality_thresholds_default() -> SidereonGeometryQualityThresholds
{
    let defaults = sidereon::geometry_quality::GeometryQualityThresholds::default();
    SidereonGeometryQualityThresholds {
        cond_cutoff: defaults.cond_cutoff,
        gdop_cutoff: defaults.gdop_cutoff,
    }
}

/// Classify geometry observability and covariance validation from scalar
/// diagnostics, delegating to `sidereon::geometry_quality::classify`.
///
/// Pass NULL for `thresholds` to use `GeometryQualityThresholds::default()`.
///
/// Safety: `thresholds` must be NULL or point to a readable
/// `SidereonGeometryQualityThresholds`; `out_quality` must point to writable
/// `SidereonGeometryQuality` storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_geometry_quality_classify(
    rank: usize,
    n_params: usize,
    redundancy: i32,
    condition_number: f64,
    gdop: f64,
    has_valid_prior: bool,
    thresholds: *const SidereonGeometryQualityThresholds,
    out_quality: *mut SidereonGeometryQuality,
) -> SidereonStatus {
    const OP: &str = "sidereon_geometry_quality_classify";
    clear_outputs!([out_quality], [thresholds]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_uninit_out(out_quality, OP, "out_quality"));
        let core_thresholds = if thresholds.is_null() {
            sidereon::geometry_quality::GeometryQualityThresholds::default()
        } else {
            let t = *thresholds;
            sidereon::geometry_quality::GeometryQualityThresholds {
                cond_cutoff: t.cond_cutoff,
                gdop_cutoff: t.gdop_cutoff,
            }
        };
        let quality = sidereon::geometry_quality::classify(
            rank,
            n_params,
            redundancy,
            condition_number,
            gdop,
            has_valid_prior,
            core_thresholds,
        );
        out.write(geometry_quality_to_c(&quality));
        SidereonStatus::Ok
    })
}

#[cfg(test)]
mod geometry_quality_tests {
    use super::*;
    use std::mem::MaybeUninit;

    fn assert_matches_core(
        rank: usize,
        n_params: usize,
        redundancy: i32,
        cond: f64,
        gdop: f64,
        has_valid_prior: bool,
        thresholds: Option<SidereonGeometryQualityThresholds>,
    ) {
        let core_t = thresholds.map_or_else(
            sidereon::geometry_quality::GeometryQualityThresholds::default,
            |t| sidereon::geometry_quality::GeometryQualityThresholds {
                cond_cutoff: t.cond_cutoff,
                gdop_cutoff: t.gdop_cutoff,
            },
        );
        let expected = sidereon::geometry_quality::classify(
            rank,
            n_params,
            redundancy,
            cond,
            gdop,
            has_valid_prior,
            core_t,
        );
        let mut out = MaybeUninit::<SidereonGeometryQuality>::uninit();
        let t_ptr = thresholds.as_ref().map_or(ptr::null(), |t| t as *const _);
        let status = unsafe {
            sidereon_geometry_quality_classify(
                rank,
                n_params,
                redundancy,
                cond,
                gdop,
                has_valid_prior,
                t_ptr,
                out.as_mut_ptr(),
            )
        };
        assert_eq!(status, SidereonStatus::Ok);
        let got = unsafe { out.assume_init() };
        let exp_c = geometry_quality_to_c(&expected);
        assert_eq!(got.tier, exp_c.tier);
        assert_eq!(got.redundancy, exp_c.redundancy);
        assert_eq!(got.rank, exp_c.rank);
        assert_eq!(
            got.condition_number.to_bits(),
            exp_c.condition_number.to_bits()
        );
        assert_eq!(got.gdop.to_bits(), exp_c.gdop.to_bits());
        assert_eq!(got.raim_checkable, exp_c.raim_checkable);
        assert_eq!(got.covariance_validated, exp_c.covariance_validated);
    }

    #[test]
    fn classify_matches_core_across_all_tiers_and_boundaries() {
        let defaults = sidereon_geometry_quality_thresholds_default();
        let core_defaults = sidereon::geometry_quality::GeometryQualityThresholds::default();
        assert_eq!(
            defaults.cond_cutoff.to_bits(),
            core_defaults.cond_cutoff.to_bits()
        );
        assert_eq!(
            defaults.gdop_cutoff.to_bits(),
            core_defaults.gdop_cutoff.to_bits()
        );

        let custom = Some(SidereonGeometryQualityThresholds {
            cond_cutoff: 100.0,
            gdop_cutoff: 10.0,
        });
        assert_matches_core(3, 4, 2, 5.0, 2.0, true, custom);
        assert_matches_core(4, 4, 0, 5.0, 2.0, false, custom);
        assert_matches_core(4, 4, 0, 5.0, 2.0, true, custom);
        assert_matches_core(4, 4, 3, 100.0, 10.0, false, custom);
        assert_matches_core(4, 4, 3, 100.0001, 2.0, false, custom);
        assert_matches_core(4, 4, 3, 5.0, 10.0001, false, custom);
        assert_matches_core(4, 4, 3, f64::NAN, 2.0, false, custom);
        assert_matches_core(4, 4, 3, 5.0, f64::INFINITY, false, None);
        assert_matches_core(4, 4, 3, 5.0, 2.0, false, None);

        assert_eq!(
            unsafe {
                sidereon_geometry_quality_classify(
                    4,
                    4,
                    3,
                    5.0,
                    2.0,
                    false,
                    ptr::null(),
                    ptr::null_mut(),
                )
            },
            SidereonStatus::NullPointer
        );
    }
}
