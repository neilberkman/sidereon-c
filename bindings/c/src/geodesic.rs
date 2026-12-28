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
                out.write(value.into());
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
                out.write(value.into());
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

use sidereon_core::geodesic::{
    GeodesicDirectResult, GeodesicEllipsoid, GeodesicError, GeodesicInverseResult, GeodesicPolygon,
    GeodesicPolygonOptions, GeodesicPolygonResult,
};

/// A Karney geodesic ellipsoid. Release with sidereon_geodesic_ellipsoid_free.
pub struct SidereonGeodesicEllipsoid {
    inner: GeodesicEllipsoid,
}

/// Initialize an ellipsoid from equatorial radius in metres and flattening.
/// Zero flattening describes a sphere. Negative values describe prolate ellipsoids.
#[no_mangle]
pub unsafe extern "C" fn sidereon_geodesic_ellipsoid_new(
    radius_m: f64,
    flattening: f64,
    out: *mut *mut SidereonGeodesicEllipsoid,
) -> SidereonStatus {
    const OP: &str = "sidereon_geodesic_ellipsoid_new";
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        *out = ptr::null_mut();
        let inner = c_try!(
            GeodesicEllipsoid::new(radius_m, flattening).map_err(|e| map_geodesic_error(OP, e))
        );
        write_boxed_handle(out, SidereonGeodesicEllipsoid { inner });
        SidereonStatus::Ok
    })
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_geodesic_ellipsoid_free(
    ellipsoid: *mut SidereonGeodesicEllipsoid,
) {
    free_boxed(ellipsoid);
}

/// Shape of an ellipsoid of revolution.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SidereonGeodesicEllipsoidProperties {
    /// Radius of the equator, metres.
    pub equatorial_radius_m: f64,
    /// Distance from the centre to a pole, metres.
    pub polar_radius_m: f64,
    /// Flattening: 1 minus the polar over the equatorial radius.
    pub flattening: f64,
    /// Area of the surface, square metres.
    pub total_area_m2: f64,
}

/// Get the radii, the flattening and the surface area of an ellipsoid. NULL selects WGS84.
///
/// Safety: ellipsoid is NULL or live; out is writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_geodesic_ellipsoid_properties(
    ellipsoid: *const SidereonGeodesicEllipsoid,
    out: *mut SidereonGeodesicEllipsoidProperties,
) -> SidereonStatus {
    const OP: &str = "sidereon_geodesic_ellipsoid_properties";
    clear_outputs!([out], [ellipsoid]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        let ellipsoid = selected_ellipsoid(ellipsoid.as_ref());
        *out = SidereonGeodesicEllipsoidProperties {
            equatorial_radius_m: ellipsoid.equatorial_radius_m(),
            polar_radius_m: ellipsoid.polar_radius_m(),
            flattening: ellipsoid.flattening(),
            total_area_m2: ellipsoid.total_area_m2(),
        };
        SidereonStatus::Ok
    })
}

/// Create the GRS80 ellipsoid.
///
/// Safety: out points to handle storage. Release the handle with
/// sidereon_geodesic_ellipsoid_free.
#[no_mangle]
pub unsafe extern "C" fn sidereon_geodesic_ellipsoid_grs80(
    out: *mut *mut SidereonGeodesicEllipsoid,
) -> SidereonStatus {
    const OP: &str = "sidereon_geodesic_ellipsoid_grs80";
    clear_outputs!([out], []);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        write_boxed_handle(
            out,
            SidereonGeodesicEllipsoid {
                inner: GeodesicEllipsoid::grs80(),
            },
        );
        SidereonStatus::Ok
    })
}

fn selected_ellipsoid(ellipsoid: Option<&SidereonGeodesicEllipsoid>) -> GeodesicEllipsoid {
    ellipsoid.map_or_else(GeodesicEllipsoid::wgs84, |value| value.inner)
}

impl From<GeodesicDirectResult> for SidereonGeodesicDirectDetailedResult {
    fn from(value: GeodesicDirectResult) -> Self {
        Self {
            lat2_deg: value.lat2_deg,
            lon2_deg: value.lon2_deg,
            azi2_deg: value.azi2_deg,
            s12_m: value.s12_m,
            a12_deg: value.a12_deg,
            m12_m: value.m12_m,
            scale12: value.scale12,
            scale21: value.scale21,
        }
    }
}

impl From<GeodesicInverseResult> for SidereonGeodesicInverseDetailedResult {
    fn from(value: GeodesicInverseResult) -> Self {
        Self {
            s12_m: value.s12_m,
            azi1_deg: value.azi1_deg,
            azi2_deg: value.azi2_deg,
            a12_deg: value.a12_deg,
            m12_m: value.m12_m,
            scale12: value.scale12,
            scale21: value.scale21,
        }
    }
}

/// Detailed direct geodesic on the supplied ellipsoid. NULL selects WGS84.
#[no_mangle]
pub unsafe extern "C" fn sidereon_geodesic_ellipsoid_direct(
    ellipsoid: *const SidereonGeodesicEllipsoid,
    lat_deg: f64,
    lon_deg: f64,
    azimuth_deg: f64,
    distance_m: f64,
    out: *mut SidereonGeodesicDirectDetailedResult,
) -> SidereonStatus {
    const OP: &str = "sidereon_geodesic_ellipsoid_direct";
    clear_outputs!([out], [ellipsoid]);
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        let result = selected_ellipsoid(ellipsoid.as_ref()).direct(
            lat_deg,
            lon_deg,
            azimuth_deg,
            distance_m,
        );
        *out = c_try!(result.map_err(|e| map_geodesic_error(OP, e))).into();
        SidereonStatus::Ok
    })
}

/// Detailed inverse geodesic on the supplied ellipsoid. NULL selects WGS84.
#[no_mangle]
pub unsafe extern "C" fn sidereon_geodesic_ellipsoid_inverse(
    ellipsoid: *const SidereonGeodesicEllipsoid,
    lat1_deg: f64,
    lon1_deg: f64,
    lat2_deg: f64,
    lon2_deg: f64,
    out: *mut SidereonGeodesicInverseDetailedResult,
) -> SidereonStatus {
    const OP: &str = "sidereon_geodesic_ellipsoid_inverse";
    clear_outputs!([out], [ellipsoid]);
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        let result =
            selected_ellipsoid(ellipsoid.as_ref()).inverse(lat1_deg, lon1_deg, lat2_deg, lon2_deg);
        *out = c_try!(result.map_err(|e| map_geodesic_error(OP, e))).into();
        SidereonStatus::Ok
    })
}

/// Polygon or polyline accumulator. Calls to add points or edges require
/// exclusive access. Release with sidereon_geodesic_polygon_free.
pub struct SidereonGeodesicPolygon {
    inner: GeodesicPolygon,
}

#[repr(C)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub struct SidereonGeodesicPolygonOptionsV1 {
    /// 1 counts clockwise traversal as positive. Default is 0.
    pub reverse: u8,
    /// 1 returns signed area. Default is 1.
    pub signed_area: u8,
}

#[repr(C)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub struct SidereonGeodesicPolygonResult {
    pub vertices: u64,
    pub perimeter_m: f64,
    /// 0 for an open polyline and 1 for a closed polygon.
    pub has_area: u8,
    pub area_m2: f64,
}

impl From<GeodesicPolygonResult> for SidereonGeodesicPolygonResult {
    fn from(value: GeodesicPolygonResult) -> Self {
        Self {
            vertices: value.vertices as u64,
            perimeter_m: value.perimeter_m,
            has_area: u8::from(value.area_m2.is_some()),
            area_m2: value.area_m2.unwrap_or(0.0),
        }
    }
}

/// Create a closed polygon (polyline = 0) or open polyline (polyline = 1).
/// NULL ellipsoid selects WGS84. The accumulator owns a copy of the ellipsoid.
#[no_mangle]
pub unsafe extern "C" fn sidereon_geodesic_polygon_new(
    ellipsoid: *const SidereonGeodesicEllipsoid,
    polyline: u8,
    out: *mut *mut SidereonGeodesicPolygon,
) -> SidereonStatus {
    const OP: &str = "sidereon_geodesic_polygon_new";
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        *out = ptr::null_mut();
        let ellipsoid = selected_ellipsoid(ellipsoid.as_ref());
        let inner = match polyline {
            0 => ellipsoid.polygon(),
            1 => ellipsoid.polyline(),
            _ => {
                set_last_error(format!("{OP}: invalid polyline flag"));
                return SidereonStatus::InvalidArgument;
            }
        };
        write_boxed_handle(out, SidereonGeodesicPolygon { inner });
        SidereonStatus::Ok
    })
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_geodesic_polygon_add_point(
    polygon: *mut SidereonGeodesicPolygon,
    lat_deg: f64,
    lon_deg: f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_geodesic_polygon_add_point";
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let polygon = c_try!(require_mut(polygon, OP, "polygon"));
        c_try!(polygon
            .inner
            .add_point(lat_deg, lon_deg)
            .map_err(|e| map_geodesic_error(OP, e)));
        SidereonStatus::Ok
    })
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_geodesic_polygon_add_edge(
    polygon: *mut SidereonGeodesicPolygon,
    azimuth_deg: f64,
    distance_m: f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_geodesic_polygon_add_edge";
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let polygon = c_try!(require_mut(polygon, OP, "polygon"));
        c_try!(polygon
            .inner
            .add_edge(azimuth_deg, distance_m)
            .map_err(|e| map_geodesic_error(OP, e)));
        SidereonStatus::Ok
    })
}

unsafe fn polygon_result(
    op: &str,
    polygon: *const SidereonGeodesicPolygon,
    options: *const SidereonGeodesicPolygonOptionsV1,
    out: *mut SidereonGeodesicPolygonResult,
    compute: impl FnOnce(
        &GeodesicPolygon,
        GeodesicPolygonOptions,
    ) -> Result<GeodesicPolygonResult, GeodesicError>,
) -> SidereonStatus {
    crate::engine_error::engine_error_operation_boundary(op, SidereonStatus::Panic, || {
        let polygon = c_try!(require_ref(polygon, op, "polygon"));
        let out = c_try!(require_out(out, op, "out"));
        let options = c_try!(polygon_options(op, options.as_ref()));
        *out =
            c_try!(compute(&polygon.inner, options).map_err(|e| map_geodesic_error(op, e))).into();
        SidereonStatus::Ok
    })
}

/// Measure the accumulated polygon or polyline. NULL options use defaults.
#[no_mangle]
pub unsafe extern "C" fn sidereon_geodesic_polygon_compute(
    polygon: *const SidereonGeodesicPolygon,
    options: *const SidereonGeodesicPolygonOptionsV1,
    out: *mut SidereonGeodesicPolygonResult,
) -> SidereonStatus {
    clear_outputs!([out], [polygon, options]);
    polygon_result(
        "sidereon_geodesic_polygon_compute",
        polygon,
        options,
        out,
        GeodesicPolygon::compute_with,
    )
}

/// Preview a final point without changing the accumulator. NULL options use defaults.
#[no_mangle]
pub unsafe extern "C" fn sidereon_geodesic_polygon_test_point(
    polygon: *const SidereonGeodesicPolygon,
    lat_deg: f64,
    lon_deg: f64,
    options: *const SidereonGeodesicPolygonOptionsV1,
    out: *mut SidereonGeodesicPolygonResult,
) -> SidereonStatus {
    clear_outputs!([out], [polygon, options]);
    polygon_result(
        "sidereon_geodesic_polygon_test_point",
        polygon,
        options,
        out,
        |polygon, options| polygon.test_point_with(lat_deg, lon_deg, options),
    )
}

/// Preview a final edge without changing the accumulator. NULL options use defaults.
#[no_mangle]
pub unsafe extern "C" fn sidereon_geodesic_polygon_test_edge(
    polygon: *const SidereonGeodesicPolygon,
    azimuth_deg: f64,
    distance_m: f64,
    options: *const SidereonGeodesicPolygonOptionsV1,
    out: *mut SidereonGeodesicPolygonResult,
) -> SidereonStatus {
    clear_outputs!([out], [polygon, options]);
    polygon_result(
        "sidereon_geodesic_polygon_test_edge",
        polygon,
        options,
        out,
        |polygon, options| polygon.test_edge_with(azimuth_deg, distance_m, options),
    )
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_geodesic_polygon_free(polygon: *mut SidereonGeodesicPolygon) {
    free_boxed(polygon);
}

#[test]
fn geodesic_polygon_octant_matches_engine() {
    let mut polygon = ptr::null_mut();
    let mut expected = GeodesicEllipsoid::wgs84().polygon();
    unsafe {
        assert_eq!(
            sidereon_geodesic_polygon_new(ptr::null(), 0, &mut polygon),
            SidereonStatus::Ok
        );
        for (lat, lon) in [(0.0, 0.0), (0.0, 90.0)] {
            expected.add_point(lat, lon).unwrap();
            assert_eq!(
                sidereon_geodesic_polygon_add_point(polygon, lat, lon),
                SidereonStatus::Ok
            );
        }
        let preview = expected.test_point(90.0, 0.0).unwrap();
        let mut result = std::mem::MaybeUninit::uninit();
        assert_eq!(
            sidereon_geodesic_polygon_test_point(
                polygon,
                90.0,
                0.0,
                ptr::null(),
                result.as_mut_ptr()
            ),
            SidereonStatus::Ok
        );
        let result = result.assume_init();
        assert_eq!(result.vertices, preview.vertices as u64);
        assert_eq!(result.perimeter_m.to_bits(), preview.perimeter_m.to_bits());
        assert_eq!(result.area_m2.to_bits(), preview.area_m2.unwrap().to_bits());
        assert_eq!(
            sidereon_geodesic_polygon_add_point(polygon, 90.0, 0.0),
            SidereonStatus::Ok
        );
        expected.add_point(90.0, 0.0).unwrap();
        let expected = expected.compute().unwrap();
        let mut result = std::mem::MaybeUninit::uninit();
        assert_eq!(
            sidereon_geodesic_polygon_compute(polygon, ptr::null(), result.as_mut_ptr()),
            SidereonStatus::Ok
        );
        let result = result.assume_init();
        assert_eq!(result.vertices, expected.vertices as u64);
        assert_eq!(result.perimeter_m.to_bits(), expected.perimeter_m.to_bits());
        assert_eq!(
            result.area_m2.to_bits(),
            expected.area_m2.unwrap().to_bits()
        );
        sidereon_geodesic_polygon_free(polygon);
    }
}

/// A building block for a polygon with separate exterior and hole rings.
/// Each vertex contains latitude and longitude in degrees.
#[repr(C)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub struct SidereonGeodesicRing {
    pub vertices_deg: *const [f64; 2],
    pub count: usize,
}

#[repr(C)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub struct SidereonGeodesicPolygonWithHolesResult {
    pub exterior_area_m2: f64,
    pub holes_area_m2: f64,
    pub area_m2: f64,
    pub perimeter_m: f64,
    pub hole_count: u64,
}

unsafe fn geodesic_ring(
    op: &str,
    ring: SidereonGeodesicRing,
) -> Result<Vec<(f64, f64)>, SidereonStatus> {
    Ok(
        require_slice(ring.vertices_deg, ring.count, op, "vertices_deg")?
            .iter()
            .map(|&[lat, lon]| (lat, lon))
            .collect(),
    )
}

unsafe fn ring_ranges(
    exterior: &SidereonGeodesicRing,
    holes: *const SidereonGeodesicRing,
    hole_count: usize,
) -> Vec<crate::ByteRange> {
    let vertices = |ring: &SidereonGeodesicRing| crate::byte_range(ring.vertices_deg, ring.count);
    let mut ranges = vec![vertices(exterior)];
    if !holes.is_null() && hole_count <= isize::MAX as usize / size_of::<SidereonGeodesicRing>() {
        ranges.extend(
            std::slice::from_raw_parts(holes, hole_count)
                .iter()
                .map(vertices),
        );
    }
    ranges
}

/// Measure a polygon with an exterior ring and zero or more hole rings.
/// NULL ellipsoid selects WGS84. NULL options use signed exterior area.
#[no_mangle]
pub unsafe extern "C" fn sidereon_geodesic_polygon_with_holes_area_perimeter(
    ellipsoid: *const SidereonGeodesicEllipsoid,
    exterior: SidereonGeodesicRing,
    holes: *const SidereonGeodesicRing,
    hole_count: usize,
    options: *const SidereonGeodesicPolygonOptionsV1,
    out: *mut SidereonGeodesicPolygonWithHolesResult,
) -> SidereonStatus {
    const OP: &str = "sidereon_geodesic_polygon_with_holes_area_perimeter";
    clear_outputs!(
        [out],
        [ellipsoid, holes => hole_count, options],
        [ring_ranges(&exterior, holes, hole_count)]
    );
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        let exterior = c_try!(geodesic_ring(OP, exterior));
        let holes = c_try!(require_slice(holes, hole_count, OP, "holes"));
        let holes = c_try!(holes
            .iter()
            .map(|&ring| geodesic_ring(OP, ring))
            .collect::<Result<Vec<_>, _>>());
        let holes: Vec<_> = holes.iter().map(Vec::as_slice).collect();
        let options = c_try!(polygon_options(OP, options.as_ref()));
        let value = c_try!(selected_ellipsoid(ellipsoid.as_ref())
            .polygon_with_holes_area_perimeter_with(&exterior, &holes, options,)
            .map_err(|e| map_geodesic_error(OP, e)));
        *out = SidereonGeodesicPolygonWithHolesResult {
            exterior_area_m2: value.exterior_area_m2,
            holes_area_m2: value.holes_area_m2,
            area_m2: value.area_m2,
            perimeter_m: value.perimeter_m,
            hole_count: value.hole_count as u64,
        };
        SidereonStatus::Ok
    })
}

fn polygon_options(
    op: &str,
    options: Option<&SidereonGeodesicPolygonOptionsV1>,
) -> Result<GeodesicPolygonOptions, SidereonStatus> {
    match options {
        Some(value) if value.reverse <= 1 && value.signed_area <= 1 => Ok(
            GeodesicPolygonOptions::new(value.reverse == 1, value.signed_area == 1),
        ),
        None => Ok(GeodesicPolygonOptions::default()),
        _ => Err(extra_invalid_arg(op, "invalid polygon options")),
    }
}

#[test]
fn geodesic_custom_ellipsoids_polylines_edges_and_holes_match_engine() {
    let cases = [
        (6_378_137.0, 1.0 / 298.257_222_101), // GRS80
        (6_371_000.0, 0.0),                   // sphere
        (6_378_137.0, -1.0 / 300.0),          // prolate
    ];
    unsafe {
        // Invalid ellipsoid rejected cleanly.
        let mut bad = ptr::null_mut();
        assert_eq!(
            sidereon_geodesic_ellipsoid_new(-1.0, 0.0, &mut bad),
            SidereonStatus::InvalidArgument
        );
        assert!(bad.is_null());

        for (a, f) in cases {
            let core_ell = GeodesicEllipsoid::new(a, f).unwrap();
            let mut ell = ptr::null_mut();
            assert_eq!(
                sidereon_geodesic_ellipsoid_new(a, f, &mut ell),
                SidereonStatus::Ok
            );

            // Direct & inverse on non-WGS84 ellipsoid.
            let exp_dir = core_ell.direct(37.5, -122.2, 42.75, 1_234_567.0).unwrap();
            let mut dir = std::mem::MaybeUninit::uninit();
            assert_eq!(
                sidereon_geodesic_ellipsoid_direct(
                    ell,
                    37.5,
                    -122.2,
                    42.75,
                    1_234_567.0,
                    dir.as_mut_ptr()
                ),
                SidereonStatus::Ok
            );
            let dir = dir.assume_init();
            assert_eq!(dir.lat2_deg.to_bits(), exp_dir.lat2_deg.to_bits());
            assert_eq!(dir.lon2_deg.to_bits(), exp_dir.lon2_deg.to_bits());
            assert_eq!(dir.azi2_deg.to_bits(), exp_dir.azi2_deg.to_bits());
            assert_eq!(dir.s12_m.to_bits(), exp_dir.s12_m.to_bits());
            assert_eq!(dir.a12_deg.to_bits(), exp_dir.a12_deg.to_bits());
            assert_eq!(dir.m12_m.to_bits(), exp_dir.m12_m.to_bits());
            assert_eq!(dir.scale12.to_bits(), exp_dir.scale12.to_bits());
            assert_eq!(dir.scale21.to_bits(), exp_dir.scale21.to_bits());

            let exp_inv = core_ell.inverse(37.5, -122.2, -33.86, 151.21).unwrap();
            let mut inv = std::mem::MaybeUninit::uninit();
            assert_eq!(
                sidereon_geodesic_ellipsoid_inverse(
                    ell,
                    37.5,
                    -122.2,
                    -33.86,
                    151.21,
                    inv.as_mut_ptr()
                ),
                SidereonStatus::Ok
            );
            let inv = inv.assume_init();
            assert_eq!(inv.s12_m.to_bits(), exp_inv.s12_m.to_bits());
            assert_eq!(inv.azi1_deg.to_bits(), exp_inv.azi1_deg.to_bits());
            assert_eq!(inv.azi2_deg.to_bits(), exp_inv.azi2_deg.to_bits());
            assert_eq!(inv.a12_deg.to_bits(), exp_inv.a12_deg.to_bits());
            assert_eq!(inv.m12_m.to_bits(), exp_inv.m12_m.to_bits());
            assert_eq!(inv.scale12.to_bits(), exp_inv.scale12.to_bits());
            assert_eq!(inv.scale21.to_bits(), exp_inv.scale21.to_bits());

            // Open polyline (polyline = 1) with add_point, add_edge, test_edge.
            let mut line = ptr::null_mut();
            let mut exp_line = core_ell.polyline();
            assert_eq!(
                sidereon_geodesic_polygon_new(ell, 1, &mut line),
                SidereonStatus::Ok
            );
            assert_eq!(
                sidereon_geodesic_polygon_add_point(line, 10.0, 20.0),
                SidereonStatus::Ok
            );
            exp_line.add_point(10.0, 20.0).unwrap();
            assert_eq!(
                sidereon_geodesic_polygon_add_edge(line, 60.0, 50_000.0),
                SidereonStatus::Ok
            );
            exp_line.add_edge(60.0, 50_000.0).unwrap();

            let mut preview = std::mem::MaybeUninit::uninit();
            assert_eq!(
                sidereon_geodesic_polygon_test_edge(
                    line,
                    120.0,
                    75_000.0,
                    ptr::null(),
                    preview.as_mut_ptr()
                ),
                SidereonStatus::Ok
            );
            let preview = preview.assume_init();
            let exp_preview = exp_line.test_edge(120.0, 75_000.0).unwrap();
            assert_eq!(preview.has_area, 0);
            assert_eq!(preview.vertices, exp_preview.vertices as u64);
            assert_eq!(
                preview.perimeter_m.to_bits(),
                exp_preview.perimeter_m.to_bits()
            );

            let mut after = std::mem::MaybeUninit::uninit();
            assert_eq!(
                sidereon_geodesic_polygon_compute(line, ptr::null(), after.as_mut_ptr()),
                SidereonStatus::Ok
            );
            let after = after.assume_init();
            let exp_after = exp_line.compute().unwrap();
            assert_eq!(after.has_area, 0);
            assert_eq!(after.vertices, exp_after.vertices as u64);
            assert_eq!(after.perimeter_m.to_bits(), exp_after.perimeter_m.to_bits());
            sidereon_geodesic_polygon_free(line);

            // Polygon with holes (and reverse/signed options).
            let exterior = [[0.0, 0.0], [0.0, 10.0], [10.0, 10.0], [10.0, 0.0]];
            let hole = [[2.0, 2.0], [2.0, 4.0], [4.0, 4.0], [4.0, 2.0]];
            let ext_ring = SidereonGeodesicRing {
                vertices_deg: exterior.as_ptr(),
                count: exterior.len(),
            };
            let hole_rings = [SidereonGeodesicRing {
                vertices_deg: hole.as_ptr(),
                count: hole.len(),
            }];
            let poly_opts = SidereonGeodesicPolygonOptionsV1 {
                reverse: 1,
                signed_area: 0,
            };
            let mut holes_out = std::mem::MaybeUninit::uninit();
            assert_eq!(
                sidereon_geodesic_polygon_with_holes_area_perimeter(
                    ell,
                    ext_ring,
                    hole_rings.as_ptr(),
                    hole_rings.len(),
                    &poly_opts,
                    holes_out.as_mut_ptr()
                ),
                SidereonStatus::Ok
            );
            let holes_out = holes_out.assume_init();
            let ext_pairs: Vec<_> = exterior.iter().map(|&[x, y]| (x, y)).collect();
            let hole_pairs: Vec<_> = hole.iter().map(|&[x, y]| (x, y)).collect();
            let exp_holes = core_ell
                .polygon_with_holes_area_perimeter_with(
                    &ext_pairs,
                    &[hole_pairs.as_slice()],
                    GeodesicPolygonOptions::new(true, false),
                )
                .unwrap();
            assert_eq!(
                holes_out.exterior_area_m2.to_bits(),
                exp_holes.exterior_area_m2.to_bits()
            );
            assert_eq!(
                holes_out.holes_area_m2.to_bits(),
                exp_holes.holes_area_m2.to_bits()
            );
            assert_eq!(holes_out.area_m2.to_bits(), exp_holes.area_m2.to_bits());
            assert_eq!(
                holes_out.perimeter_m.to_bits(),
                exp_holes.perimeter_m.to_bits()
            );
            assert_eq!(holes_out.hole_count, exp_holes.hole_count as u64);

            sidereon_geodesic_ellipsoid_free(ell);
        }
    }
}
