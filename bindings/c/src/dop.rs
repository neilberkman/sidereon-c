use super::*;

// === Standalone DOP =========================================================

/// An ECEF line-of-sight unit vector from the receiver toward a satellite.
///
/// The design-matrix row this contributes is `[-e_x, -e_y, -e_z, 1]`. The
/// vector must be unit length to the engine's tolerance.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonLineOfSight {
    /// ECEF X component of the unit line-of-sight vector.
    pub e_x: f64,
    /// ECEF Y component of the unit line-of-sight vector.
    pub e_y: f64,
    /// ECEF Z component of the unit line-of-sight vector.
    pub e_z: f64,
}

/// Compute the dilution-of-precision scalars from line-of-sight unit vectors,
/// diagonal weights, and the receiver geodetic position. Writes the result to
/// *out_dop. This is the standalone DOP entry; the buried per-solution DOP is
/// also available via sidereon_spp_solution_dop. The numbers are exactly what
/// the engine's dop kernel produces.
///
/// `los` and `weights` must each point to `count` entries (`count` at least
/// four). A rank-deficient or singular geometry returns SIDEREON_STATUS_SOLVE.
///
/// Safety: los and weights must each point to count readable entries (or be
/// NULL when count is 0); out_dop must point to a SidereonDop.
#[no_mangle]
pub unsafe extern "C" fn sidereon_dop(
    los: *const SidereonLineOfSight,
    weights: *const f64,
    count: usize,
    receiver: SidereonGeodetic,
    out_dop: *mut SidereonDop,
) -> SidereonStatus {
    crate::engine_error::engine_error_operation_boundary(
        "sidereon_dop",
        SidereonStatus::Panic,
        || {
            let out_dop = c_try!(require_uninit_out(out_dop, "sidereon_dop", "out_dop"));
            out_dop.write(empty_dop());
            let los = c_try!(require_slice(los, count, "sidereon_dop", "los"));
            let weights = c_try!(require_slice(weights, count, "sidereon_dop", "weights"));
            let receiver = c_try!(geodetic_to_wgs84("sidereon_dop", "receiver", receiver));
            let rows: Vec<LineOfSight> = los
                .iter()
                .map(|l| LineOfSight::new(l.e_x, l.e_y, l.e_z))
                .collect();
            let dop = match core_dop(&rows, weights, receiver) {
                Ok(dop) => dop,
                Err(err) => return map_dop_error("sidereon_dop", err),
            };
            out_dop.write(dop_to_c(dop));
            SidereonStatus::Ok
        },
    )
}

/// Construct an ECEF line-of-sight unit vector from topocentric azimuth and
/// elevation in degrees at the receiver, writing it to *out_los. Azimuth is
/// clockwise from geodetic north; elevation is positive above the horizon.
///
/// Safety: out_los must point to a SidereonLineOfSight.
#[no_mangle]
pub unsafe extern "C" fn sidereon_line_of_sight_from_az_el_deg(
    azimuth_deg: f64,
    elevation_deg: f64,
    receiver: SidereonGeodetic,
    out_los: *mut SidereonLineOfSight,
) -> SidereonStatus {
    crate::engine_error::engine_error_operation_boundary(
        "sidereon_line_of_sight_from_az_el_deg",
        SidereonStatus::Panic,
        || {
            let out_los = c_try!(require_out(
                out_los,
                "sidereon_line_of_sight_from_az_el_deg",
                "out_los"
            ));
            *out_los = SidereonLineOfSight {
                e_x: 0.0,
                e_y: 0.0,
                e_z: 0.0,
            };
            let receiver = c_try!(geodetic_to_wgs84(
                "sidereon_line_of_sight_from_az_el_deg",
                "receiver",
                receiver
            ));
            let los = match line_of_sight_from_az_el_deg(azimuth_deg, elevation_deg, receiver) {
                Ok(los) => los,
                Err(err) => return map_dop_error("sidereon_line_of_sight_from_az_el_deg", err),
            };
            *out_los = SidereonLineOfSight {
                e_x: los.e_x,
                e_y: los.e_y,
                e_z: los.e_z,
            };
            SidereonStatus::Ok
        },
    )
}

/// Dilution-of-precision scalars with an explicit ENU convention. Like
/// sidereon_dop but the horizontal/vertical split uses `convention`. Delegates
/// to the core `dop_with_convention`.
///
/// Safety: los and weights must each point to count readable entries (or be
/// NULL when count is 0); out_dop must point to a SidereonDop.
#[no_mangle]
pub unsafe extern "C" fn sidereon_dop_with_convention(
    los: *const SidereonLineOfSight,
    weights: *const f64,
    count: usize,
    receiver: SidereonGeodetic,
    convention: u32,
    out_dop: *mut SidereonDop,
) -> SidereonStatus {
    crate::engine_error::engine_error_operation_boundary(
        "sidereon_dop_with_convention",
        SidereonStatus::Panic,
        || {
            let out_dop = c_try!(require_uninit_out(
                out_dop,
                "sidereon_dop_with_convention",
                "out_dop"
            ));
            out_dop.write(empty_dop());
            let convention = c_try!(enu_convention_from_c(
                "sidereon_dop_with_convention",
                "convention",
                convention
            ));
            let los = c_try!(require_slice(
                los,
                count,
                "sidereon_dop_with_convention",
                "los"
            ));
            let weights = c_try!(require_slice(
                weights,
                count,
                "sidereon_dop_with_convention",
                "weights"
            ));
            let receiver = c_try!(geodetic_to_wgs84(
                "sidereon_dop_with_convention",
                "receiver",
                receiver
            ));
            let rows: Vec<LineOfSight> = los
                .iter()
                .map(|l| LineOfSight::new(l.e_x, l.e_y, l.e_z))
                .collect();
            let dop = match core_dop_with_convention(&rows, weights, receiver, convention) {
                Ok(dop) => dop,
                Err(err) => return map_dop_error("sidereon_dop_with_convention", err),
            };
            out_dop.write(dop_to_c(dop));
            SidereonStatus::Ok
        },
    )
}

/// A satellite topocentric azimuth and elevation pair in radians. Compare fields by value.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SidereonAzimuthElevationRad {
    /// Azimuth clockwise from north, radians.
    pub azimuth_rad: f64,
    /// Elevation above the local horizon, radians.
    pub elevation_rad: f64,
}

/// Compute single-clock ENU dilution-of-precision scalars using RTKLIB's
/// design matrix and scaled-pivot LU inversion. Returns all zeros when fewer
/// than four satellites pass the elevation mask or when the normal matrix is
/// singular.
///
/// Safety: azimuth_elevation_rad points to count readable entries (or is NULL
/// when count is 0); out_dop points to writable SidereonDop storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_dop_rtklib(
    azimuth_elevation_rad: *const SidereonAzimuthElevationRad,
    count: usize,
    elevation_mask_rad: f64,
    out_dop: *mut SidereonDop,
) -> SidereonStatus {
    const OP: &str = "sidereon_dop_rtklib";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out_dop = c_try!(require_uninit_out(out_dop, OP, "out_dop"));
        let pairs = azimuth_elevation_pairs(OP, azimuth_elevation_rad, count);
        out_dop.write(empty_dop());
        let pairs = c_try!(pairs);
        let dop = sidereon_core::geometry::dop_rtklib(&pairs, elevation_mask_rad);
        out_dop.write(dop_to_c(dop));
        SidereonStatus::Ok
    })
}

pub(crate) unsafe fn azimuth_elevation_pairs(
    op: &str,
    rows: *const SidereonAzimuthElevationRad,
    count: usize,
) -> Result<Vec<[f64; 2]>, SidereonStatus> {
    Ok(require_slice(rows, count, op, "azimuth_elevation_rad")?
        .iter()
        .map(|row| [row.azimuth_rad, row.elevation_rad])
        .collect())
}

// Check independence of east, north, up and clock before accepting the
// inverse of the normal matrix. At zenith every azimuth is the same ray.
fn full_rank_geometry(pairs: &[[f64; 2]], mask: f64) -> bool {
    use crate::exact_rank::{full_column_rank, scale, scaled};
    use nalgebra::DMatrix;
    use num_bigint::BigInt;
    use std::collections::HashMap;
    use std::f64::consts::{FRAC_PI_2, PI};

    let visible = pairs
        .iter()
        .take(SIDEREON_RTKLIB_MAXSAT)
        .filter(|[_, el]| *el > 0.0 && *el >= mask);
    let Some(&[_, reference_el]) = visible.clone().next() else {
        return false;
    };
    let angle_shift = scale(visible.clone().map(|p| p[0]).chain([FRAC_PI_2]));
    let quarter = scaled(FRAC_PI_2, angle_shift);
    let half = &quarter * 2_u8;
    let turn = &half * 2_u8;
    let mut bearings = HashMap::new();
    let rows: Vec<_> = visible
        .map(|&[az, el]| {
            // Subtract one reference ray's height from the up column. The
            // sine difference retains distinct elevations near the zenith
            // even when their separately rounded sines coincide.
            let middle = 0.5 * el + 0.5 * reference_el;
            let cos_middle = if el <= FRAC_PI_2 && reference_el <= FRAC_PI_2 {
                (0.5 * (FRAC_PI_2 - el) + 0.5 * (FRAC_PI_2 - reference_el)).sin()
            } else {
                middle.cos()
            };
            let up = (2.0 * ((el - reference_el) * 0.5).sin()) * cos_middle;
            if el == FRAC_PI_2 {
                return [0.0, 0.0, up, 0.0];
            }
            // Equivalent azimuths share a direction. Opposite azimuths
            // share its exact negation. Reduce the binary angles as integers
            // so nearby directions cannot round to the same meridian.
            let bearing = (scaled(az, angle_shift) % &turn + &turn) % &turn;
            let sign = if bearing >= half { -1.0 } else { 1.0 };
            let meridian = bearing % &half;
            let (sin_az, cos_az) = *bearings.entry(meridian.clone()).or_insert_with(|| {
                if meridian == BigInt::ZERO {
                    (0.0, 1.0)
                } else if meridian == quarter {
                    (1.0, 0.0)
                } else {
                    let (sin, cos) = (az % (2.0 * PI)).sin_cos();
                    (sign * sin, sign * cos)
                }
            });
            [sign * sin_az, sign * cos_az, up, el.cos()]
        })
        .collect();
    let shift = scale(rows.iter().flatten().copied());
    let design = DMatrix::from_fn(rows.len(), 4, |i, j| match j {
        0 | 1 => scaled(rows[i][j], shift) * scaled(rows[i][3], shift),
        2 => scaled(rows[i][2], shift),
        _ => BigInt::from(1),
    });
    full_column_rank(design)
}

/// Compute RTKLIB DOP with typed errors for invalid angles, too few satellites
/// and singular geometry. See SIDEREON_ENGINE_ERROR_FAMILY_DOP.
///
/// Safety: supply count readable pairs and writable out_dop storage.
/// The result may overlap the input pairs.
#[no_mangle]
pub unsafe extern "C" fn sidereon_try_dop_rtklib(
    azimuth_elevation_rad: *const SidereonAzimuthElevationRad,
    count: usize,
    elevation_mask_rad: f64,
    out_dop: *mut SidereonDop,
) -> SidereonStatus {
    const OP: &str = "sidereon_try_dop_rtklib";
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_dop, OP, "out_dop"));
        let pairs = azimuth_elevation_pairs(OP, azimuth_elevation_rad, count);
        out.write(empty_dop());
        let pairs = c_try!(pairs);
        match sidereon::dop::try_dop_rtklib(&pairs, elevation_mask_rad) {
            Ok(_) if !full_rank_geometry(&pairs, elevation_mask_rad) => {
                map_dop_error(OP, DopError::Singular)
            }
            Ok(value) => {
                out.write(dop_to_c(value));
                SidereonStatus::Ok
            }
            Err(err) => map_dop_error(OP, err),
        }
    })
}

#[test]
fn checked_rtklib_geometry_reports_undefined_dop() {
    let pairs = [[0.0, 0.2], [1.4, 0.4], [3.0, 0.6], [4.7, 0.9], [0.2, 1.3]];
    let rows = pairs.map(|[azimuth_rad, elevation_rad]| SidereonAzimuthElevationRad {
        azimuth_rad,
        elevation_rad,
    });
    let expected = sidereon::dop::try_dop_rtklib(&pairs, 0.0).unwrap();
    let mut d = empty_dop();
    let check = |n, mask, out| unsafe { sidereon_try_dop_rtklib(rows.as_ptr(), n, mask, out) };
    assert_eq!(check(5, 0.0, &mut d), SidereonStatus::Ok);
    assert_eq!(
        [d.gdop, d.pdop, d.hdop, d.vdop, d.tdop].map(f64::to_bits),
        [
            expected.gdop,
            expected.pdop,
            expected.hdop,
            expected.vdop,
            expected.tdop
        ]
        .map(f64::to_bits)
    );
    assert_eq!(check(3, 0.0, &mut d), SidereonStatus::Solve);
    assert_eq!(check(5, f64::NAN, &mut d), SidereonStatus::InvalidArgument);
}

fn enu_convention_from_c(
    fn_name: &str,
    arg_name: &str,
    convention: u32,
) -> Result<EnuConvention, SidereonStatus> {
    match convention {
        value if value == SidereonEnuConvention::GeodeticNormal as u32 => {
            Ok(EnuConvention::GeodeticNormal)
        }
        value if value == SidereonEnuConvention::GeocentricRadial as u32 => {
            Ok(EnuConvention::GeocentricRadial)
        }
        _ => {
            set_last_error(format!("{fn_name}: invalid {arg_name} ENU convention"));
            Err(SidereonStatus::InvalidArgument)
        }
    }
}

#[cfg(test)]
mod dop_engine_error_tests {
    use super::*;
    use crate::engine_error::{clear_engine_error, snapshot_engine_error_for_test};

    #[test]
    fn checked_dop_rejects_three_distinct_directions() {
        let pairs = [[0.0, 0.2], [1.4, 0.4], [3.0, 0.6], [3.0, 0.6], [4.7, 0.1]];
        let rows = pairs.map(|[azimuth_rad, elevation_rad]| SidereonAzimuthElevationRad {
            azimuth_rad,
            elevation_rad,
        });
        let mut out = empty_dop();
        for (count, mask) in [(4, 0.0), (5, 0.2)] {
            assert_eq!(
                unsafe { sidereon_try_dop_rtklib(rows.as_ptr(), count, mask, &mut out) },
                SidereonStatus::Solve
            );
            assert_error(
                "sidereon_try_dop_rtklib",
                serde_json::json!({"kind":"singular","fields":{}}),
                "sidereon_try_dop_rtklib: singular or ill-conditioned geometry: no finite DOP",
            );
        }
        assert_eq!(
            unsafe { sidereon_try_dop_rtklib(rows.as_ptr(), rows.len(), 0.0, &mut out) },
            SidereonStatus::Ok
        );
        let expected = sidereon::dop::try_dop_rtklib(&pairs, 0.0).unwrap();
        assert_eq!(out.gdop.to_bits(), expected.gdop.to_bits());
    }

    #[test]
    fn checked_dop_rejects_dependent_columns_and_zenith_duplicates() {
        use std::f64::consts::FRAC_PI_2;
        for pairs in [
            [[0.0, 1.2], [1.4, 1.2], [3.0, 1.2], [4.7, 1.2]],
            [[0.0, 0.2], [1.4, 0.4], [3.0, FRAC_PI_2], [0.6, FRAC_PI_2]],
            [[0.7, 0.2], [0.7, 0.4], [0.7, 0.6], [0.7, 1.2]],
        ] {
            let rows = pairs.map(|[azimuth_rad, elevation_rad]| SidereonAzimuthElevationRad {
                azimuth_rad,
                elevation_rad,
            });
            let mut out = empty_dop();
            assert_eq!(
                unsafe { sidereon_try_dop_rtklib(rows.as_ptr(), rows.len(), 0.0, &mut out) },
                SidereonStatus::Solve,
                "{pairs:?}"
            );
            assert_error(
                "sidereon_try_dop_rtklib",
                serde_json::json!({"kind":"singular","fields":{}}),
                "sidereon_try_dop_rtklib: singular or ill-conditioned geometry: no finite DOP",
            );
            let mut extended = pairs.to_vec();
            extended.push([2.3, 0.8]);
            assert!(full_rank_geometry(&extended, 0.0));
        }
    }

    #[test]
    fn checked_dop_rejects_wrapped_and_opposite_bearings() {
        use std::f64::consts::{FRAC_PI_4, TAU};
        for pairs in [
            [
                [FRAC_PI_4, 0.2],
                [5.0 * FRAC_PI_4, 0.4],
                [FRAC_PI_4, 0.6],
                [5.0 * FRAC_PI_4, 1.2],
            ],
            [[0.0, 0.2], [1.4, 0.4], [1.0, 0.6], [1.0 - TAU, 0.6]],
        ] {
            let rows = pairs.map(|[azimuth_rad, elevation_rad]| SidereonAzimuthElevationRad {
                azimuth_rad,
                elevation_rad,
            });
            let mut out = empty_dop();
            assert_eq!(
                unsafe { sidereon_try_dop_rtklib(rows.as_ptr(), rows.len(), 0.0, &mut out) },
                SidereonStatus::Solve,
                "{pairs:?}"
            );
            assert_error(
                "sidereon_try_dop_rtklib",
                serde_json::json!({"kind":"singular","fields":{}}),
                "sidereon_try_dop_rtklib: singular or ill-conditioned geometry: no finite DOP",
            );
        }
    }

    #[test]
    fn checked_dop_preserves_distinct_elevations_with_equal_sines() {
        let elevation = 1.41_f64;
        let higher = f64::from_bits(elevation.to_bits() + 1);
        let pairs = [
            [0.0, elevation],
            [1.4, elevation],
            [3.0, elevation],
            [4.7, higher],
        ];
        let expected = sidereon::dop::try_dop_rtklib(&pairs, 0.0).unwrap();
        let rows = pairs.map(|[azimuth_rad, elevation_rad]| SidereonAzimuthElevationRad {
            azimuth_rad,
            elevation_rad,
        });
        let mut out = empty_dop();
        assert_eq!(
            unsafe { sidereon_try_dop_rtklib(rows.as_ptr(), rows.len(), 0.0, &mut out) },
            SidereonStatus::Ok
        );
        assert_eq!(
            [out.gdop, out.pdop, out.hdop, out.vdop, out.tdop].map(f64::to_bits),
            [
                expected.gdop,
                expected.pdop,
                expected.hdop,
                expected.vdop,
                expected.tdop
            ]
            .map(f64::to_bits)
        );
    }

    #[test]
    fn checked_dop_can_reuse_pair_storage() {
        union Storage {
            rows: [SidereonAzimuthElevationRad; 5],
            dop: SidereonDop,
        }
        let pairs = [[0.0, 0.2], [1.4, 0.4], [3.0, 0.6], [4.7, 0.9], [0.2, 1.3]];
        let rows = pairs.map(|[azimuth_rad, elevation_rad]| SidereonAzimuthElevationRad {
            azimuth_rad,
            elevation_rad,
        });
        let expected = sidereon::dop::try_dop_rtklib(&pairs, 0.0).unwrap();
        let bits = |d: SidereonDop| [d.gdop, d.pdop, d.hdop, d.vdop, d.tdop].map(f64::to_bits);
        let expected = bits(dop_to_c(expected));
        for compute in [sidereon_try_dop_rtklib, sidereon_dop_rtklib] {
            let mut storage = Storage { rows };
            let actual = unsafe {
                assert_eq!(
                    compute(
                        (&raw const storage.rows).cast(),
                        pairs.len(),
                        0.0,
                        &raw mut storage.dop,
                    ),
                    SidereonStatus::Ok
                );
                storage.dop
            };
            assert_eq!(bits(actual), expected);
        }
    }

    fn receiver() -> SidereonGeodetic {
        SidereonGeodetic {
            lat_rad: 0.0,
            lon_rad: 0.0,
            height_m: 0.0,
        }
    }

    fn tetrahedron() -> [SidereonLineOfSight; 4] {
        let s = 1.0 / 3.0_f64.sqrt();
        [
            SidereonLineOfSight {
                e_x: s,
                e_y: s,
                e_z: s,
            },
            SidereonLineOfSight {
                e_x: s,
                e_y: -s,
                e_z: -s,
            },
            SidereonLineOfSight {
                e_x: -s,
                e_y: s,
                e_z: -s,
            },
            SidereonLineOfSight {
                e_x: -s,
                e_y: -s,
                e_z: s,
            },
        ]
    }

    fn assert_error(operation: &str, error: serde_json::Value, legacy: &str) {
        let (info, payload) = snapshot_engine_error_for_test().expect("typed DOP detail");
        assert_eq!(
            info.family,
            crate::engine_error::SidereonEngineErrorFamily::Dop
        );
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&payload).expect("DOP JSON"),
            serde_json::json!({
                "schema_version": 1,
                "family": "dop",
                "operation": operation,
                "error": error,
            })
        );
        let required = unsafe { crate::sidereon_last_error_message(ptr::null_mut(), 0) };
        let mut message = vec![0 as std::ffi::c_char; required + 1];
        unsafe { crate::sidereon_last_error_message(message.as_mut_ptr(), message.len()) };
        assert_eq!(
            unsafe { std::ffi::CStr::from_ptr(message.as_ptr()) }
                .to_str()
                .expect("legacy utf-8"),
            legacy
        );
    }

    fn seed_too_few_dop(los: &[SidereonLineOfSight], weights: &[f64]) {
        let mut output = empty_dop();
        assert_eq!(
            unsafe {
                sidereon_dop(
                    los.as_ptr(),
                    weights.as_ptr(),
                    los.len(),
                    receiver(),
                    &mut output,
                )
            },
            SidereonStatus::Solve
        );
        assert!(snapshot_engine_error_for_test().is_some());
    }

    #[test]
    fn dop_producers_keep_full_errors_and_clear_on_success_or_early_null() {
        clear_engine_error();
        let valid = tetrahedron();
        let weights = [1.0; 4];
        let too_few = &valid[..3];
        let few_weights = &weights[..3];
        let mut output = empty_dop();
        assert_eq!(
            unsafe {
                sidereon_dop(
                    too_few.as_ptr(),
                    few_weights.as_ptr(),
                    too_few.len(),
                    receiver(),
                    &mut output,
                )
            },
            SidereonStatus::Solve
        );
        assert_error(
            "sidereon_dop",
            serde_json::json!({"kind":"too_few_satellites","fields":{}}),
            "sidereon_dop: fewer satellites than parameters: geometry is rank-deficient",
        );
        let singular = [SidereonLineOfSight {
            e_x: 1.0,
            e_y: 0.0,
            e_z: 0.0,
        }; 4];
        assert_eq!(
            unsafe {
                sidereon_dop(
                    singular.as_ptr(),
                    weights.as_ptr(),
                    singular.len(),
                    receiver(),
                    &mut output,
                )
            },
            SidereonStatus::Solve
        );
        assert_error(
            "sidereon_dop",
            serde_json::json!({"kind":"singular","fields":{}}),
            "sidereon_dop: singular or ill-conditioned geometry: no finite DOP",
        );
        seed_too_few_dop(too_few, few_weights);
        assert_eq!(
            unsafe {
                sidereon_dop(
                    valid.as_ptr(),
                    weights.as_ptr(),
                    valid.len(),
                    receiver(),
                    &mut output,
                )
            },
            SidereonStatus::Ok
        );
        assert!(snapshot_engine_error_for_test().is_none());
        seed_too_few_dop(too_few, few_weights);
        assert_eq!(
            unsafe {
                sidereon_dop(
                    valid.as_ptr(),
                    weights.as_ptr(),
                    valid.len(),
                    receiver(),
                    ptr::null_mut(),
                )
            },
            SidereonStatus::NullPointer
        );
        assert!(snapshot_engine_error_for_test().is_none());

        let bad_los = [SidereonLineOfSight {
            e_x: 2.0,
            e_y: 0.0,
            e_z: 0.0,
        }; 4];
        assert_eq!(
            unsafe {
                sidereon_dop_with_convention(
                    bad_los.as_ptr(),
                    weights.as_ptr(),
                    bad_los.len(),
                    receiver(),
                    SidereonEnuConvention::GeodeticNormal as u32,
                    &mut output,
                )
            },
            SidereonStatus::InvalidArgument
        );
        assert_error(
            "sidereon_dop_with_convention",
            serde_json::json!({"kind":"invalid_input","fields":{"field":"los","reason":"not unit length"}}),
            "sidereon_dop_with_convention: invalid DOP input los: not unit length",
        );
        seed_too_few_dop(too_few, few_weights);
        assert_eq!(
            unsafe {
                sidereon_dop_with_convention(
                    valid.as_ptr(),
                    weights.as_ptr(),
                    valid.len(),
                    receiver(),
                    SidereonEnuConvention::GeodeticNormal as u32,
                    &mut output,
                )
            },
            SidereonStatus::Ok
        );
        assert!(snapshot_engine_error_for_test().is_none());
        seed_too_few_dop(too_few, few_weights);
        assert_eq!(
            unsafe {
                sidereon_dop_with_convention(
                    valid.as_ptr(),
                    weights.as_ptr(),
                    valid.len(),
                    receiver(),
                    SidereonEnuConvention::GeodeticNormal as u32,
                    ptr::null_mut(),
                )
            },
            SidereonStatus::NullPointer
        );
        assert!(snapshot_engine_error_for_test().is_none());

        let mut los_out = SidereonLineOfSight {
            e_x: 0.0,
            e_y: 0.0,
            e_z: 0.0,
        };
        assert_eq!(
            unsafe {
                sidereon_line_of_sight_from_az_el_deg(f64::NAN, 10.0, receiver(), &mut los_out)
            },
            SidereonStatus::InvalidArgument
        );
        assert_error(
            "sidereon_line_of_sight_from_az_el_deg",
            serde_json::json!({"kind":"invalid_input","fields":{"field":"azimuth_deg","reason":"not finite"}}),
            "sidereon_line_of_sight_from_az_el_deg: invalid DOP input azimuth_deg: not finite",
        );
        seed_too_few_dop(too_few, few_weights);
        assert_eq!(
            unsafe { sidereon_line_of_sight_from_az_el_deg(0.0, 10.0, receiver(), &mut los_out) },
            SidereonStatus::Ok
        );
        assert!(snapshot_engine_error_for_test().is_none());
        seed_too_few_dop(too_few, few_weights);
        assert_eq!(
            unsafe {
                sidereon_line_of_sight_from_az_el_deg(0.0, 10.0, receiver(), ptr::null_mut())
            },
            SidereonStatus::NullPointer
        );
        assert!(snapshot_engine_error_for_test().is_none());
        clear_engine_error();
    }
}
