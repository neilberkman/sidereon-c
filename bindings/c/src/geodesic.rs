use super::*;

/// Geodesic inverse solution on WGS84.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonGeodesicInverseResult {
    /// Ellipsoidal distance in meters.
    pub distance_m: f64,
    /// Forward azimuth at the first point, degrees clockwise from north.
    pub initial_azimuth_deg: f64,
    /// Forward azimuth at the second point, degrees clockwise from north.
    pub final_azimuth_deg: f64,
}

/// Geodesic direct solution on WGS84.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonGeodesicDirectResult {
    /// Destination latitude in degrees.
    pub latitude_deg: f64,
    /// Destination longitude in degrees.
    pub longitude_deg: f64,
    /// Forward azimuth at the destination, degrees clockwise from north.
    pub final_azimuth_deg: f64,
}

/// Solve the WGS84 Karney inverse geodesic from point 1 to point 2.
///
/// Safety: out_result must point to writable SidereonGeodesicInverseResult
/// storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_geodesic_inverse(
    lat1_deg: f64,
    lon1_deg: f64,
    lat2_deg: f64,
    lon2_deg: f64,
    out_result: *mut SidereonGeodesicInverseResult,
) -> SidereonStatus {
    ffi_boundary("sidereon_geodesic_inverse", SidereonStatus::Panic, || {
        let out = c_try!(require_out(
            out_result,
            "sidereon_geodesic_inverse",
            "out_result"
        ));
        *out = SidereonGeodesicInverseResult {
            distance_m: 0.0,
            initial_azimuth_deg: 0.0,
            final_azimuth_deg: 0.0,
        };
        match sidereon_core::geodesic::geodesic_inverse(lat1_deg, lon1_deg, lat2_deg, lon2_deg) {
            Ok((distance_m, initial_azimuth_deg, final_azimuth_deg)) => {
                *out = SidereonGeodesicInverseResult {
                    distance_m,
                    initial_azimuth_deg,
                    final_azimuth_deg,
                };
                SidereonStatus::Ok
            }
            Err(err) => map_geodesic_error("sidereon_geodesic_inverse", err),
        }
    })
}

/// Solve the WGS84 Karney direct geodesic from a point, azimuth, and distance.
///
/// Safety: out_result must point to writable SidereonGeodesicDirectResult
/// storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_geodesic_direct(
    lat1_deg: f64,
    lon1_deg: f64,
    initial_azimuth_deg: f64,
    distance_m: f64,
    out_result: *mut SidereonGeodesicDirectResult,
) -> SidereonStatus {
    ffi_boundary("sidereon_geodesic_direct", SidereonStatus::Panic, || {
        let out = c_try!(require_out(
            out_result,
            "sidereon_geodesic_direct",
            "out_result"
        ));
        *out = SidereonGeodesicDirectResult {
            latitude_deg: 0.0,
            longitude_deg: 0.0,
            final_azimuth_deg: 0.0,
        };
        match sidereon_core::geodesic::geodesic_direct(
            lat1_deg,
            lon1_deg,
            initial_azimuth_deg,
            distance_m,
        ) {
            Ok((latitude_deg, longitude_deg, final_azimuth_deg)) => {
                *out = SidereonGeodesicDirectResult {
                    latitude_deg,
                    longitude_deg,
                    final_azimuth_deg,
                };
                SidereonStatus::Ok
            }
            Err(err) => map_geodesic_error("sidereon_geodesic_direct", err),
        }
    })
}

fn map_geodesic_error(
    fn_name: &str,
    err: sidereon_core::geodesic::GeodesicError,
) -> SidereonStatus {
    set_last_error(format!("{fn_name}: {err}"));
    SidereonStatus::InvalidArgument
}

/// WGS84 direct geodesic with differential quantities.
#[repr(C)]
#[non_exhaustive]
#[derive(Clone, Copy, Default)]
pub struct SidereonGeodesicDirectDetailedResult {
    /// Destination latitude in degrees.
    pub lat2_deg: f64,
    /// Destination longitude in degrees.
    pub lon2_deg: f64,
    /// Forward azimuth at the destination in degrees.
    pub azi2_deg: f64,
    /// Geodesic distance in metres.
    pub s12_m: f64,
    /// Auxiliary arc in degrees.
    pub a12_deg: f64,
    /// Reduced length in metres.
    pub m12_m: f64,
    /// Geodesic scale from point one to point two.
    pub scale12: f64,
    /// Geodesic scale from point two to point one.
    pub scale21: f64,
}

/// Solve the WGS84 direct problem including the auxiliary arc, reduced length and scales.
///
/// Safety: out_result must point to writable result storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_geodesic_direct_detailed(
    lat1_deg: f64,
    lon1_deg: f64,
    azi1_deg: f64,
    distance_m: f64,
    out_result: *mut SidereonGeodesicDirectDetailedResult,
) -> SidereonStatus {
    const OP: &str = "sidereon_geodesic_direct_detailed";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_result, OP, "out_result"));
        out.write(SidereonGeodesicDirectDetailedResult::default());
        match sidereon::geodesic_direct_detailed(lat1_deg, lon1_deg, azi1_deg, distance_m) {
            Ok(value) => {
                out.write(SidereonGeodesicDirectDetailedResult {
                    lat2_deg: value.lat2_deg,
                    lon2_deg: value.lon2_deg,
                    azi2_deg: value.azi2_deg,
                    s12_m: value.s12_m,
                    a12_deg: value.a12_deg,
                    m12_m: value.m12_m,
                    scale12: value.scale12,
                    scale21: value.scale21,
                });
                SidereonStatus::Ok
            }
            Err(err) => map_geodesic_error(OP, err),
        }
    })
}

/// WGS84 inverse geodesic with differential quantities.
#[repr(C)]
#[non_exhaustive]
#[derive(Clone, Copy, Default)]
pub struct SidereonGeodesicInverseDetailedResult {
    /// Geodesic distance in metres.
    pub s12_m: f64,
    /// Initial azimuth in degrees.
    pub azi1_deg: f64,
    /// Forward azimuth at the destination in degrees.
    pub azi2_deg: f64,
    /// Auxiliary arc in degrees.
    pub a12_deg: f64,
    /// Reduced length in metres.
    pub m12_m: f64,
    /// Geodesic scale from point one to point two.
    pub scale12: f64,
    /// Geodesic scale from point two to point one.
    pub scale21: f64,
}

/// Solve the WGS84 inverse problem including the auxiliary arc, reduced length and scales.
///
/// Safety: out_result must point to writable result storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_geodesic_inverse_detailed(
    lat1_deg: f64,
    lon1_deg: f64,
    lat2_deg: f64,
    lon2_deg: f64,
    out_result: *mut SidereonGeodesicInverseDetailedResult,
) -> SidereonStatus {
    const OP: &str = "sidereon_geodesic_inverse_detailed";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_result, OP, "out_result"));
        out.write(SidereonGeodesicInverseDetailedResult::default());
        match sidereon::geodesic_inverse_detailed(lat1_deg, lon1_deg, lat2_deg, lon2_deg) {
            Ok(value) => {
                out.write(SidereonGeodesicInverseDetailedResult {
                    s12_m: value.s12_m,
                    azi1_deg: value.azi1_deg,
                    azi2_deg: value.azi2_deg,
                    a12_deg: value.a12_deg,
                    m12_m: value.m12_m,
                    scale12: value.scale12,
                    scale21: value.scale21,
                });
                SidereonStatus::Ok
            }
            Err(err) => map_geodesic_error(OP, err),
        }
    })
}

#[test]
fn detailed_geodesics_preserve_endpoints_and_scales() {
    let mut result = SidereonGeodesicDirectDetailedResult::default();
    let expected = sidereon::geodesic_direct_detailed(48.0, -0.0, -180.0, 123456.7).unwrap();
    assert_eq!(
        unsafe { sidereon_geodesic_direct_detailed(48.0, -0.0, -180.0, 123456.7, &mut result) },
        SidereonStatus::Ok
    );
    assert_eq!(result.lat2_deg.to_bits(), expected.lat2_deg.to_bits());
    assert_eq!(result.lon2_deg.to_bits(), expected.lon2_deg.to_bits());
    assert_eq!(result.azi2_deg.to_bits(), expected.azi2_deg.to_bits());
    assert_eq!(result.s12_m.to_bits(), expected.s12_m.to_bits());
    assert_eq!(result.a12_deg.to_bits(), expected.a12_deg.to_bits());
    assert_eq!(result.m12_m.to_bits(), expected.m12_m.to_bits());
    assert_eq!(result.scale12.to_bits(), expected.scale12.to_bits());
    assert_eq!(result.scale21.to_bits(), expected.scale21.to_bits());
    let mut result = SidereonGeodesicInverseDetailedResult::default();
    let expected = sidereon::geodesic_inverse_detailed(48.0, -0.0, -48.0, 179.9999).unwrap();
    assert_eq!(
        unsafe { sidereon_geodesic_inverse_detailed(48.0, -0.0, -48.0, 179.9999, &mut result) },
        SidereonStatus::Ok
    );
    assert_eq!(result.s12_m.to_bits(), expected.s12_m.to_bits());
    assert_eq!(result.azi1_deg.to_bits(), expected.azi1_deg.to_bits());
    assert_eq!(result.azi2_deg.to_bits(), expected.azi2_deg.to_bits());
    assert_eq!(result.a12_deg.to_bits(), expected.a12_deg.to_bits());
    assert_eq!(result.m12_m.to_bits(), expected.m12_m.to_bits());
    assert_eq!(result.scale12.to_bits(), expected.scale12.to_bits());
    assert_eq!(result.scale21.to_bits(), expected.scale21.to_bits());
}
