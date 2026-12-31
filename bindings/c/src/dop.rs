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
/// than four satellites pass the elevation mask, when the normal matrix is
/// singular, when a DOP is beyond the range of a double, and for a NaN mask.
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
    clear_outputs!([out_dop], [azimuth_elevation_rad => count]);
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

pub(crate) fn enu_convention_from_c(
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

/// Cofactor matrices of a satellite geometry with one receiver clock: the
/// covariance for ranges of unit variance. All matrices are row by row.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SidereonDopGeometryCofactor {
    /// 4 by 4 cofactor of X, Y, Z and the clock.
    pub state: [f64; 16],
    /// 3 by 3 position block, Earth-fixed.
    pub position_ecef: [f64; 9],
    /// 3 by 3 position block in east, north and up.
    pub position_enu: [f64; 9],
}

/// Cofactor matrices of stated design rows. All matrices are row by row.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SidereonDopDesignCofactor {
    /// Rows and columns of state: position_dimension + 1.
    pub state_dimension: usize,
    /// Cofactor in the order of the columns. The first state_dimension squared
    /// values are set.
    pub state: [f64; 16],
    /// 3 by 3 position block; axes without a column are zero.
    pub position: [f64; 9],
    /// The position block turned by position_rotation.
    pub position_rotated: [f64; 9],
}

/// Position covariance of a satellite geometry, 3 by 3 row by row.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SidereonDopPositionCovariance {
    /// Earth-fixed, square metres.
    pub ecef_m2: [f64; 9],
    /// In east, north and up, square metres.
    pub enu_m2: [f64; 9],
}

fn flat3(m: [[f64; 3]; 3]) -> [f64; 9] {
    std::array::from_fn(|i| m[i / 3][i % 3])
}

unsafe fn read_matrix3(
    fn_name: &str,
    arg_name: &str,
    values: *const f64,
) -> Result<[[f64; 3]; 3], SidereonStatus> {
    let values = require_slice(values, 9, fn_name, arg_name)?;
    Ok(std::array::from_fn(|i| {
        std::array::from_fn(|j| values[3 * i + j])
    }))
}

unsafe fn write_matrix3(out: *mut f64, matrix: [[f64; 3]; 3]) {
    ptr::copy_nonoverlapping(flat3(matrix).as_ptr(), out, 9);
}

unsafe fn geometry_rows<'a>(
    fn_name: &str,
    los: *const SidereonLineOfSight,
    weights: *const f64,
    count: usize,
) -> Result<(Vec<LineOfSight>, &'a [f64]), SidereonStatus> {
    let rows = require_slice(los, count, fn_name, "los")?
        .iter()
        .map(|l| LineOfSight::new(l.e_x, l.e_y, l.e_z))
        .collect();
    Ok((rows, require_slice(weights, count, fn_name, "weights")?))
}

unsafe fn design_rows(
    fn_name: &str,
    rows: *const f64,
    row_count: usize,
    position_dimension: usize,
) -> Result<Vec<Vec<f64>>, SidereonStatus> {
    if !(2..=3).contains(&position_dimension) {
        return Err(extra_invalid_arg(
            fn_name,
            format!("position_dimension must be 2 or 3, not {position_dimension}"),
        ));
    }
    let columns = position_dimension + 1;
    let count = row_count
        .checked_mul(columns)
        .ok_or_else(|| extra_invalid_arg(fn_name, "row_count is too large"))?;
    Ok(require_slice(rows, count, fn_name, "rows")?
        .chunks_exact(columns)
        .map(<[f64]>::to_vec)
        .collect())
}

/// Form DOP values from stated design rows.
///
/// rows has row_count rows of position_dimension + 1 values: the derivatives by
/// the position and, last, by the clock. position_dimension is 2 or 3.
/// position_rotation is a 3 by 3 matrix, row by row, applied before the
/// horizontal and vertical values are formed: the identity for a local frame,
/// or sidereon_dop_ecef_to_enu_rotation for Earth-fixed rows. A geometry
/// without a DOP returns SIDEREON_STATUS_SOLVE.
///
/// Safety: rows must point to row_count * (position_dimension + 1) doubles;
/// weights must point to row_count doubles; position_rotation must point to
/// nine doubles; out_dop must point to a SidereonDop.
#[no_mangle]
pub unsafe extern "C" fn sidereon_dop_from_design_rows(
    rows: *const f64,
    weights: *const f64,
    row_count: usize,
    position_dimension: usize,
    position_rotation: *const f64,
    out_dop: *mut SidereonDop,
) -> SidereonStatus {
    const OP: &str = "sidereon_dop_from_design_rows";
    clear_outputs!(
        [out_dop],
        [rows => row_count.saturating_mul(position_dimension.saturating_add(1)),
         weights => row_count, position_rotation => 9]
    );
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_dop, OP, "out_dop"));
        let rows = c_try!(design_rows(OP, rows, row_count, position_dimension));
        let weights = c_try!(require_slice(weights, row_count, OP, "weights"));
        let rotation = c_try!(read_matrix3(OP, "position_rotation", position_rotation));
        *out = dop_to_c(c_try!(guard_dop(OP, || {
            sidereon_core::dop::dop_from_design_rows(&rows, weights, position_dimension, rotation)
        })));
        SidereonStatus::Ok
    })
}

/// Form the cofactor matrices of stated design rows. The arguments follow
/// sidereon_dop_from_design_rows.
///
/// Safety: rows must point to row_count * (position_dimension + 1) doubles;
/// weights must point to row_count doubles; position_rotation must point to
/// nine doubles; out_cofactor must point to a SidereonDopDesignCofactor.
#[no_mangle]
pub unsafe extern "C" fn sidereon_dop_geometry_cofactor_from_design_rows(
    rows: *const f64,
    weights: *const f64,
    row_count: usize,
    position_dimension: usize,
    position_rotation: *const f64,
    out_cofactor: *mut SidereonDopDesignCofactor,
) -> SidereonStatus {
    const OP: &str = "sidereon_dop_geometry_cofactor_from_design_rows";
    clear_outputs!(
        [out_cofactor],
        [rows => row_count.saturating_mul(position_dimension.saturating_add(1)),
         weights => row_count, position_rotation => 9]
    );
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_cofactor, OP, "out_cofactor"));
        let rows = c_try!(design_rows(OP, rows, row_count, position_dimension));
        let weights = c_try!(require_slice(weights, row_count, OP, "weights"));
        let rotation = c_try!(read_matrix3(OP, "position_rotation", position_rotation));
        let cofactor = c_try!(guard_dop(OP, || {
            sidereon_core::dop::geometry_cofactor_from_design_rows(
                &rows,
                weights,
                position_dimension,
                rotation,
            )
        }));
        let mut state = [0.0; 16];
        for (slot, value) in state.iter_mut().zip(cofactor.state.iter().flatten()) {
            *slot = *value;
        }
        *out = SidereonDopDesignCofactor {
            state_dimension: cofactor.state.len(),
            state,
            position: flat3(cofactor.position),
            position_rotated: flat3(cofactor.position_rotated),
        };
        SidereonStatus::Ok
    })
}

/// Form the cofactor matrices of a satellite geometry with one receiver clock.
/// convention is a SidereonEnuConvention code. The other arguments and the
/// refusals follow sidereon_dop.
///
/// Safety: los and weights must each point to count entries; out_cofactor must
/// point to a SidereonDopGeometryCofactor.
#[no_mangle]
pub unsafe extern "C" fn sidereon_dop_geometry_cofactor(
    los: *const SidereonLineOfSight,
    weights: *const f64,
    count: usize,
    receiver: SidereonGeodetic,
    convention: u32,
    out_cofactor: *mut SidereonDopGeometryCofactor,
) -> SidereonStatus {
    const OP: &str = "sidereon_dop_geometry_cofactor";
    clear_outputs!([out_cofactor], [los => count, weights => count]);
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_cofactor, OP, "out_cofactor"));
        let convention = c_try!(enu_convention_from_c(OP, "convention", convention));
        let (rows, weights) = c_try!(geometry_rows(OP, los, weights, count));
        let receiver = c_try!(geodetic_to_wgs84(OP, "receiver", receiver));
        let cofactor = c_try!(guard_dop(OP, || {
            sidereon_core::dop::geometry_cofactor_with_convention(
                &rows, weights, receiver, convention,
            )
        }));
        *out = SidereonDopGeometryCofactor {
            state: std::array::from_fn(|i| cofactor.state[i / 4][i % 4]),
            position_ecef: flat3(cofactor.position_ecef),
            position_enu: flat3(cofactor.position_enu),
        };
        SidereonStatus::Ok
    })
}

/// Form the position covariance of a satellite geometry with one receiver
/// clock. range_variance_scale_m2 multiplies the cofactor: the variance of a
/// range where the weights are 1, or 1 where the weights are inverse variances.
///
/// Safety: los and weights must each point to count entries; out_covariance
/// must point to a SidereonDopPositionCovariance.
#[no_mangle]
pub unsafe extern "C" fn sidereon_dop_position_covariance(
    los: *const SidereonLineOfSight,
    weights: *const f64,
    count: usize,
    receiver: SidereonGeodetic,
    range_variance_scale_m2: f64,
    out_covariance: *mut SidereonDopPositionCovariance,
) -> SidereonStatus {
    const OP: &str = "sidereon_dop_position_covariance";
    clear_outputs!([out_covariance], [los => count, weights => count]);
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_covariance, OP, "out_covariance"));
        let (rows, weights) = c_try!(geometry_rows(OP, los, weights, count));
        let receiver = c_try!(geodetic_to_wgs84(OP, "receiver", receiver));
        let covariance = c_try!(guard_dop(OP, || {
            sidereon_core::dop::position_covariance_from_geometry_m2(
                &rows,
                weights,
                receiver,
                range_variance_scale_m2,
            )
        }));
        *out = SidereonDopPositionCovariance {
            ecef_m2: flat3(covariance.ecef_m2),
            enu_m2: flat3(covariance.enu_m2),
        };
        SidereonStatus::Ok
    })
}

/// Write the 3 by 3 matrix, row by row, that turns Earth-fixed differences into
/// east, north and up at the receiver.
///
/// Safety: out_rotation must point to nine doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_dop_ecef_to_enu_rotation(
    receiver: SidereonGeodetic,
    out_rotation: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_dop_ecef_to_enu_rotation";
    clear_outputs!([out_rotation => 9], []);
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(require_out_array(out_rotation, 9, OP, "out_rotation"));
        let receiver = c_try!(geodetic_to_wgs84(OP, "receiver", receiver));
        write_matrix3(
            out_rotation,
            sidereon_core::dop::ecef_to_enu_rotation(receiver.lat_rad, receiver.lon_rad),
        );
        SidereonStatus::Ok
    })
}

/// Turn an Earth-fixed 3 by 3 position covariance, row by row, into east, north
/// and up at the receiver.
///
/// Safety: covariance_ecef_m2 and out_covariance_enu_m2 must each point to nine
/// doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_dop_rotate_covariance_ecef_to_enu(
    covariance_ecef_m2: *const f64,
    receiver: SidereonGeodetic,
    out_covariance_enu_m2: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_dop_rotate_covariance_ecef_to_enu";
    clear_outputs!([out_covariance_enu_m2 => 9], [covariance_ecef_m2 => 9]);
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(require_out_array(
            out_covariance_enu_m2,
            9,
            OP,
            "out_covariance_enu_m2"
        ));
        let covariance = c_try!(read_matrix3(OP, "covariance_ecef_m2", covariance_ecef_m2));
        let receiver = c_try!(geodetic_to_wgs84(OP, "receiver", receiver));
        let enu = c_try!(guard_dop(OP, || {
            sidereon_core::dop::rotate_covariance_ecef_to_enu_m2(covariance, receiver)
        }));
        write_matrix3(out_covariance_enu_m2, enu);
        SidereonStatus::Ok
    })
}

fn horizontal_ellipse_to_c(
    ellipse: sidereon_core::dop::HorizontalErrorEllipse,
) -> SidereonErrorEllipse2 {
    SidereonErrorEllipse2 {
        confidence: ellipse.confidence,
        chi_square_scale: ellipse.chi_square_scale,
        semi_major: ellipse.semi_major_m,
        semi_minor: ellipse.semi_minor_m,
        orientation_rad: ellipse.azimuth_rad,
    }
}

/// Form the horizontal confidence ellipse of a 3 by 3 position covariance in
/// east, north and up, row by row. The axes are metres and the orientation of
/// the major axis counts from east toward north.
///
/// Safety: covariance_enu_m2 must point to nine doubles; out_ellipse must point
/// to a SidereonErrorEllipse2.
#[no_mangle]
pub unsafe extern "C" fn sidereon_dop_horizontal_error_ellipse(
    covariance_enu_m2: *const f64,
    confidence: f64,
    out_ellipse: *mut SidereonErrorEllipse2,
) -> SidereonStatus {
    const OP: &str = "sidereon_dop_horizontal_error_ellipse";
    clear_outputs!([out_ellipse], [covariance_enu_m2 => 9]);
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_ellipse, OP, "out_ellipse"));
        let covariance = c_try!(read_matrix3(OP, "covariance_enu_m2", covariance_enu_m2));
        *out = horizontal_ellipse_to_c(c_try!(guard_dop(OP, || {
            sidereon_core::dop::horizontal_error_ellipse(covariance, confidence)
        })));
        SidereonStatus::Ok
    })
}

/// Form the horizontal confidence ellipse of a satellite geometry with one
/// receiver clock. range_variance_scale_m2 follows
/// sidereon_dop_position_covariance and the ellipse
/// sidereon_dop_horizontal_error_ellipse.
///
/// Safety: los and weights must each point to count entries; out_ellipse must
/// point to a SidereonErrorEllipse2.
#[no_mangle]
pub unsafe extern "C" fn sidereon_dop_error_ellipse_from_geometry(
    los: *const SidereonLineOfSight,
    weights: *const f64,
    count: usize,
    receiver: SidereonGeodetic,
    range_variance_scale_m2: f64,
    confidence: f64,
    out_ellipse: *mut SidereonErrorEllipse2,
) -> SidereonStatus {
    const OP: &str = "sidereon_dop_error_ellipse_from_geometry";
    clear_outputs!([out_ellipse], [los => count, weights => count]);
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_ellipse, OP, "out_ellipse"));
        let (rows, weights) = c_try!(geometry_rows(OP, los, weights, count));
        let receiver = c_try!(geodetic_to_wgs84(OP, "receiver", receiver));
        *out = horizontal_ellipse_to_c(c_try!(guard_dop(OP, || {
            sidereon_core::dop::error_ellipse_from_geometry(
                &rows,
                weights,
                receiver,
                range_variance_scale_m2,
                confidence,
            )
        })));
        SidereonStatus::Ok
    })
}

#[cfg(test)]
mod dop_engine_error_tests {
    use super::*;
    use crate::engine_error::{clear_engine_error, snapshot_engine_error_for_test};

    #[test]
    fn checked_dop_rejects_dependent_rays() {
        use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, TAU};

        for pairs in [
            [[0.0, 0.2], [1.4, 0.4], [3.0, 0.6], [3.0, 0.6]],
            [[0.0, 1.2], [1.4, 1.2], [3.0, 1.2], [4.7, 1.2]],
            [[0.0, 0.2], [1.4, 0.4], [3.0, FRAC_PI_2], [0.6, FRAC_PI_2]],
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
            let status =
                unsafe { sidereon_try_dop_rtklib(rows.as_ptr(), rows.len(), 0.0, &mut out) };
            let bits = |d: SidereonDop| [d.gdop, d.pdop, d.hdop, d.vdop, d.tdop].map(f64::to_bits);
            assert_eq!(status, SidereonStatus::Solve, "{pairs:?}");
            assert_eq!(bits(out), bits(empty_dop()));
            assert_error(
                "sidereon_try_dop_rtklib",
                serde_json::json!({"kind":"singular","fields":{}}),
                "sidereon_try_dop_rtklib: singular or ill-conditioned geometry: no finite DOP",
            );
        }
    }

    #[test]
    fn a_dop_beyond_the_range_is_zero() {
        use std::f64::consts::FRAC_PI_2;

        let dop = |elevation: f64| {
            let rows = [0.0, 1.0, 2.0, 3.0].map(|quarter| SidereonAzimuthElevationRad {
                azimuth_rad: quarter * FRAC_PI_2,
                elevation_rad: elevation * (1.0 + quarter % 2.0),
            });
            let mut out = empty_dop();
            assert_eq!(
                unsafe { sidereon_dop_rtklib(rows.as_ptr(), rows.len(), 0.0, &mut out) },
                SidereonStatus::Ok
            );
            [out.gdop, out.pdop, out.hdop, out.vdop, out.tdop]
        };
        let largest = dop(f64::MIN_POSITIVE / 2.0)[0];
        assert!(largest > 8e307 && largest.is_finite());
        assert_eq!(dop(f64::MIN_POSITIVE / 4.0), [0.0; 5]);
    }

    #[test]
    fn checked_dop_preserves_distinct_nearby_elevations() {
        let elevation = 1.41_f64;
        let pairs = [
            [0.0, elevation],
            [1.4, elevation],
            [3.0, elevation],
            [4.7, elevation.next_up()],
        ];
        let rows = pairs.map(|[azimuth_rad, elevation_rad]| SidereonAzimuthElevationRad {
            azimuth_rad,
            elevation_rad,
        });
        let expected = sidereon::dop::try_dop_rtklib(&pairs, 0.0).unwrap();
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
                expected.tdop,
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
