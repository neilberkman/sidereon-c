use super::*;

// --- Geoid undulation / orthometric height (sidereon_core::geoid) -------------

/// Stable kind of the most recent geoid construction or parsing error.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonGeoidErrorKind {
    /// No geoid error is recorded for this thread.
    None = 0,
    /// The supplied grid dimensions and sample count disagree.
    InvalidDimensions = 1,
    /// A grid origin or spacing is invalid.
    InvalidSpacing = 2,
    /// A row-major sample is not finite.
    NonFiniteValue = 3,
    /// A text, DAC, GTX or raster input could not be parsed.
    Parse = 4,
    /// A geoid error added by a later engine version.
    Unknown = 999,
}

/// Typed detail for the latest standalone or nested geoid construction error.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SidereonGeoidError {
    /// Error selector as SidereonGeoidErrorKind.
    pub kind: u32,
    /// Expected sample count for InvalidDimensions.
    pub expected: usize,
    /// Supplied sample count for InvalidDimensions.
    pub found: usize,
    /// Row-major sample index for NonFiniteValue.
    pub index: usize,
}

thread_local! {
    static LAST_GEOID_ERROR: RefCell<Option<SidereonGeoidError>> = const { RefCell::new(None) };
}

pub(crate) fn no_geoid_error() -> SidereonGeoidError {
    SidereonGeoidError {
        kind: SidereonGeoidErrorKind::None as u32,
        expected: 0,
        found: 0,
        index: 0,
    }
}

pub(crate) fn reset_geoid_error() {
    LAST_GEOID_ERROR.with(|slot| *slot.borrow_mut() = None);
    record_terrain_error_texts(SidereonTerrainErrorFamily::Geoid, Vec::new());
}

pub(crate) fn record_geoid_error(err: &GeoidError) -> SidereonGeoidError {
    let (typed, texts) = geoid_error_to_c(err);
    LAST_GEOID_ERROR.with(|slot| *slot.borrow_mut() = Some(typed));
    record_terrain_error_texts(SidereonTerrainErrorFamily::Geoid, texts);
    typed
}

pub(crate) fn geoid_error_to_c(err: &GeoidError) -> (SidereonGeoidError, Vec<(u32, String)>) {
    let mut out = no_geoid_error();
    let mut texts = Vec::new();
    match err {
        GeoidError::InvalidDimensions { expected, found } => {
            out.kind = SidereonGeoidErrorKind::InvalidDimensions as u32;
            out.expected = *expected;
            out.found = *found;
        }
        GeoidError::InvalidSpacing { field } => {
            out.kind = SidereonGeoidErrorKind::InvalidSpacing as u32;
            texts.push((SidereonTerrainErrorText::Field as u32, (*field).to_owned()));
        }
        GeoidError::NonFiniteValue { index } => {
            out.kind = SidereonGeoidErrorKind::NonFiniteValue as u32;
            out.index = *index;
        }
        GeoidError::Parse { reason } => {
            out.kind = SidereonGeoidErrorKind::Parse as u32;
            texts.push((SidereonTerrainErrorText::Reason as u32, reason.clone()));
        }
    }
    (out, texts)
}

/// Copy the last typed geoid construction error on this thread. Text details
/// are read with sidereon_last_terrain_error_text using the Geoid family.
///
/// Safety: out_error must point to a SidereonGeoidError.
#[no_mangle]
pub unsafe extern "C" fn sidereon_last_geoid_error(
    out_error: *mut SidereonGeoidError,
) -> SidereonStatus {
    clear_outputs!([out_error], []);
    ffi_boundary("sidereon_last_geoid_error", SidereonStatus::Panic, || {
        let out = c_try!(require_out(
            out_error,
            "sidereon_last_geoid_error",
            "out_error"
        ));
        *out = LAST_GEOID_ERROR
            .with(|slot| *slot.borrow())
            .unwrap_or_else(no_geoid_error);
        SidereonStatus::Ok
    })
}

/// A loaded geoid undulation grid. Opaque to C. Create with a
/// sidereon_geoid_grid_* constructor; release with sidereon_geoid_grid_free.
pub struct SidereonGeoidGrid {
    pub(crate) inner: GeoidGrid,
}

/// EGM2008 raster grid spacing selector.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonEgm2008GridSpacing {
    /// One-arcminute global raster.
    OneMinute = 0,
    /// Two-and-a-half-arcminute global raster.
    TwoPointFiveMinute = 1,
}

/// Floating-point evaluation recipe for PROJ vertical-grid interpolation.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonProjVgridshiftArithmetic {
    /// Round every multiplication and addition separately.
    SeparateMultiplyAdd = 0,
    /// Evaluate each accumulation with a fused multiply-add and one rounding.
    FusedMultiplyAdd = 1,
}

/// PROJ vertical-grid coordinate error category.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonProjVgridshiftErrorKind {
    /// No coordinate error occurred.
    None = 0,
    /// A coordinate was not finite.
    NonFiniteCoordinate = 1,
    /// A coordinate was outside the grid extent.
    CoordinateOutsideGrid = 2,
}

/// Coordinate identified by a PROJ vertical-grid error.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonProjVgridshiftCoordinate {
    /// No coordinate error occurred.
    None = 0,
    /// Latitude was invalid.
    Latitude = 1,
    /// Longitude was invalid.
    Longitude = 2,
}

/// Typed detail returned by sidereon_geoid_grid_undulation_proj_rad.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SidereonProjVgridshiftError {
    /// Error category as SidereonProjVgridshiftErrorKind.
    pub kind: u32,
    /// Offending coordinate as SidereonProjVgridshiftCoordinate.
    pub coordinate: u32,
}

/// EGM2008 raster window descriptor.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonEgm2008RasterWindow {
    /// Raster spacing as SidereonEgm2008GridSpacing.
    pub spacing: u32,
    /// Minimum latitude of the crop, degrees.
    pub lat_min_deg: f64,
    /// Minimum longitude of the crop, degrees.
    pub lon_min_deg: f64,
    /// Number of latitude samples.
    pub n_lat: usize,
    /// Number of longitude samples.
    pub n_lon: usize,
}

fn checked_geoid_value(operation: &str, value: f64) -> Result<f64, SidereonStatus> {
    if value.is_finite() {
        Ok(value)
    } else {
        Err(extra_invalid_arg(operation, "non-finite geoid result"))
    }
}

/// Geoid undulation N (metres above the WGS84 ellipsoid) at a geodetic position
/// in radians, from the coarse built-in global grid. Delegates to
/// sidereon_core::geoid::geoid_undulation.
///
/// Safety: out_undulation_m points to a double.
#[no_mangle]
pub unsafe extern "C" fn sidereon_geoid_undulation(
    lat_rad: f64,
    lon_rad: f64,
    out_undulation_m: *mut f64,
) -> SidereonStatus {
    clear_outputs!([out_undulation_m], []);
    ffi_boundary("sidereon_geoid_undulation", SidereonStatus::Panic, || {
        let out = c_try!(require_out(
            out_undulation_m,
            "sidereon_geoid_undulation",
            "out_undulation_m"
        ));
        *out = c_try!(checked_geoid_value(
            "sidereon_geoid_undulation",
            geoid_undulation(lat_rad, lon_rad)
        ));
        SidereonStatus::Ok
    })
}

/// Orthometric height H = h - N (metres above mean sea level) from an
/// ellipsoidal height and a geodetic position in radians, using the built-in
/// grid. Delegates to sidereon_core::geoid::orthometric_height_m.
///
/// Safety: out_height_m points to a double.
#[no_mangle]
pub unsafe extern "C" fn sidereon_orthometric_height_m(
    ellipsoidal_height_m_in: f64,
    lat_rad: f64,
    lon_rad: f64,
    out_height_m: *mut f64,
) -> SidereonStatus {
    clear_outputs!([out_height_m], []);
    ffi_boundary(
        "sidereon_orthometric_height_m",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out_height_m,
                "sidereon_orthometric_height_m",
                "out_height_m"
            ));
            *out = c_try!(checked_geoid_value(
                "sidereon_orthometric_height_m",
                orthometric_height_m(ellipsoidal_height_m_in, lat_rad, lon_rad)
            ));
            SidereonStatus::Ok
        },
    )
}

/// Ellipsoidal height h = H + N (metres above the WGS84 ellipsoid) from an
/// orthometric height and a geodetic position in radians, using the built-in
/// grid. Delegates to sidereon_core::geoid::ellipsoidal_height_m.
///
/// Safety: out_height_m points to a double.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ellipsoidal_height_m(
    orthometric_height_m_in: f64,
    lat_rad: f64,
    lon_rad: f64,
    out_height_m: *mut f64,
) -> SidereonStatus {
    clear_outputs!([out_height_m], []);
    ffi_boundary(
        "sidereon_ellipsoidal_height_m",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out_height_m,
                "sidereon_ellipsoidal_height_m",
                "out_height_m"
            ));
            *out = c_try!(checked_geoid_value(
                "sidereon_ellipsoidal_height_m",
                ellipsoidal_height_m(orthometric_height_m_in, lat_rad, lon_rad)
            ));
            SidereonStatus::Ok
        },
    )
}

/// Height above mean sea level in metres from a height above the ellipsoid and a position
/// in radians, with the coarse built-in grid. sidereon_orthometric_height_m takes the finer
/// one.
///
/// Safety: out_height_m is writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_coarse_orthometric_height_m(
    ellipsoidal_height_m: f64,
    lat_rad: f64,
    lon_rad: f64,
    out_height_m: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_coarse_orthometric_height_m";
    clear_outputs!([out_height_m], []);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_height_m, OP, "out_height_m"));
        *out = c_try!(checked_geoid_value(
            OP,
            sidereon_core::geoid::coarse_orthometric_height_m(
                ellipsoidal_height_m,
                lat_rad,
                lon_rad
            )
        ));
        SidereonStatus::Ok
    })
}

/// Height above the ellipsoid in metres from a height above mean sea level and a position
/// in radians, with the coarse built-in grid. sidereon_ellipsoidal_height_m takes the finer
/// one.
///
/// Safety: out_height_m is writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_coarse_ellipsoidal_height_m(
    orthometric_height_m: f64,
    lat_rad: f64,
    lon_rad: f64,
    out_height_m: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_coarse_ellipsoidal_height_m";
    clear_outputs!([out_height_m], []);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_height_m, OP, "out_height_m"));
        *out = c_try!(checked_geoid_value(
            OP,
            sidereon_core::geoid::coarse_ellipsoidal_height_m(
                orthometric_height_m,
                lat_rad,
                lon_rad
            )
        ));
        SidereonStatus::Ok
    })
}

/// Parse a geoid grid from the documented whitespace text format. On success
/// writes a newly owned handle to *out_grid. Delegates to
/// sidereon_core::geoid::GeoidGrid::from_text.
///
/// Safety: text points to len readable bytes; out_grid points to a
/// SidereonGeoidGrid*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_geoid_grid_from_text(
    text: *const u8,
    len: usize,
    out_grid: *mut *mut SidereonGeoidGrid,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_geoid_grid_from_text",
        SidereonStatus::Panic,
        || {
            reset_geoid_error();
            let out_grid = c_try!(require_out(
                out_grid,
                "sidereon_geoid_grid_from_text",
                "out_grid"
            ));
            *out_grid = ptr::null_mut();
            let bytes = c_try!(require_slice(
                text,
                len,
                "sidereon_geoid_grid_from_text",
                "text"
            ));
            let text = match str::from_utf8(bytes) {
                Ok(s) => s,
                Err(_) => {
                    set_last_error(
                        "sidereon_geoid_grid_from_text: text is not valid UTF-8".to_string(),
                    );
                    return SidereonStatus::InvalidToken;
                }
            };
            match GeoidGrid::from_text(text) {
                Ok(inner) => {
                    write_boxed_handle(out_grid, SidereonGeoidGrid { inner });
                    SidereonStatus::Ok
                }
                Err(err) => map_geoid_error("sidereon_geoid_grid_from_text", err),
            }
        },
    )
}

/// Parse PROJ's public EGM96 15-arcminute `egm96_15.gtx` byte stream. On
/// success writes a newly owned generic geoid-grid handle to *out_grid.
/// Delegates to sidereon_core::geoid::GeoidGrid::from_proj_egm96_gtx.
///
/// Safety: data points to len readable bytes; out_grid points to a
/// SidereonGeoidGrid*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_geoid_grid_from_proj_egm96_gtx(
    data: *const u8,
    len: usize,
    out_grid: *mut *mut SidereonGeoidGrid,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_geoid_grid_from_proj_egm96_gtx",
        SidereonStatus::Panic,
        || {
            reset_geoid_error();
            let out_grid = c_try!(require_out(
                out_grid,
                "sidereon_geoid_grid_from_proj_egm96_gtx",
                "out_grid"
            ));
            *out_grid = ptr::null_mut();
            let bytes = c_try!(require_slice(
                data,
                len,
                "sidereon_geoid_grid_from_proj_egm96_gtx",
                "data"
            ));
            match GeoidGrid::from_proj_egm96_gtx(bytes) {
                Ok(inner) => {
                    write_boxed_handle(out_grid, SidereonGeoidGrid { inner });
                    SidereonStatus::Ok
                }
                Err(err) => map_geoid_error("sidereon_geoid_grid_from_proj_egm96_gtx", err),
            }
        },
    )
}

/// Build a geoid grid from its origin, spacing, dimensions, and row-major
/// samples (metres, latitude ascending outer, longitude ascending inner). On
/// success writes a newly owned handle to *out_grid. Delegates to
/// sidereon_core::geoid::GeoidGrid::new.
///
/// Safety: values_m points to value_count readable doubles (must equal
/// n_lat * n_lon); out_grid points to a SidereonGeoidGrid*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_geoid_grid_new(
    lat_min_deg: f64,
    lon_min_deg: f64,
    dlat_deg: f64,
    dlon_deg: f64,
    n_lat: usize,
    n_lon: usize,
    values_m: *const f64,
    value_count: usize,
    out_grid: *mut *mut SidereonGeoidGrid,
) -> SidereonStatus {
    ffi_boundary("sidereon_geoid_grid_new", SidereonStatus::Panic, || {
        reset_geoid_error();
        let out_grid = c_try!(require_out(out_grid, "sidereon_geoid_grid_new", "out_grid"));
        *out_grid = ptr::null_mut();
        let values = c_try!(require_slice(
            values_m,
            value_count,
            "sidereon_geoid_grid_new",
            "values_m"
        ));
        match GeoidGrid::new(
            lat_min_deg,
            lon_min_deg,
            dlat_deg,
            dlon_deg,
            n_lat,
            n_lon,
            values.to_vec(),
        ) {
            Ok(inner) => {
                write_boxed_handle(out_grid, SidereonGeoidGrid { inner });
                SidereonStatus::Ok
            }
            Err(err) => map_geoid_error("sidereon_geoid_grid_new", err),
        }
    })
}

/// Bilinearly interpolated undulation N (metres) at a geodetic position in
/// degrees. Delegates to sidereon_core::geoid::GeoidGrid::undulation_deg.
///
/// Safety: grid is a live handle; out_undulation_m points to a double.
#[no_mangle]
pub unsafe extern "C" fn sidereon_geoid_grid_undulation_deg(
    grid: *const SidereonGeoidGrid,
    lat_deg: f64,
    lon_deg: f64,
    out_undulation_m: *mut f64,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_geoid_grid_undulation_deg",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out_undulation_m,
                "sidereon_geoid_grid_undulation_deg",
                "out_undulation_m"
            ));
            *out = 0.0;
            let grid = c_try!(require_ref(
                grid,
                "sidereon_geoid_grid_undulation_deg",
                "grid"
            ));
            *out = c_try!(checked_geoid_value(
                "sidereon_geoid_grid_undulation_deg",
                grid.inner.undulation_deg(lat_deg, lon_deg)
            ));
            SidereonStatus::Ok
        },
    )
}

/// Bilinearly interpolated undulation N (metres) at a geodetic position in
/// radians. Delegates to sidereon_core::geoid::GeoidGrid::undulation_rad.
///
/// Safety: grid is a live handle; out_undulation_m points to a double.
#[no_mangle]
pub unsafe extern "C" fn sidereon_geoid_grid_undulation_rad(
    grid: *const SidereonGeoidGrid,
    lat_rad: f64,
    lon_rad: f64,
    out_undulation_m: *mut f64,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_geoid_grid_undulation_rad",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out_undulation_m,
                "sidereon_geoid_grid_undulation_rad",
                "out_undulation_m"
            ));
            *out = 0.0;
            let grid = c_try!(require_ref(
                grid,
                "sidereon_geoid_grid_undulation_rad",
                "grid"
            ));
            *out = c_try!(checked_geoid_value(
                "sidereon_geoid_grid_undulation_rad",
                grid.inner.undulation_rad(lat_rad, lon_rad)
            ));
            SidereonStatus::Ok
        },
    )
}

/// Evaluate PROJ 9.3.0-compatible vertical-grid interpolation at geodetic
/// radians with an explicit floating-point recipe. Full-world grids wrap every
/// finite longitude. Invalid coordinates return typed detail through out_error
/// and SIDEREON_STATUS_INVALID_ARGUMENT; the output value remains zero.
///
/// Safety: grid is a live handle; out_error points to a
/// SidereonProjVgridshiftError; out_undulation_m points to a double.
#[no_mangle]
pub unsafe extern "C" fn sidereon_geoid_grid_undulation_proj_rad(
    grid: *const SidereonGeoidGrid,
    lat_rad: f64,
    lon_rad: f64,
    arithmetic: u32,
    out_error: *mut SidereonProjVgridshiftError,
    out_undulation_m: *mut f64,
) -> SidereonStatus {
    clear_outputs!([out_error, out_undulation_m], [grid]);
    ffi_boundary(
        "sidereon_geoid_grid_undulation_proj_rad",
        SidereonStatus::Panic,
        || {
            let out_error = c_try!(require_out(
                out_error,
                "sidereon_geoid_grid_undulation_proj_rad",
                "out_error"
            ));
            *out_error = proj_vgridshift_no_error();
            let out = c_try!(require_out(
                out_undulation_m,
                "sidereon_geoid_grid_undulation_proj_rad",
                "out_undulation_m"
            ));
            *out = 0.0;
            let grid = c_try!(require_ref(
                grid,
                "sidereon_geoid_grid_undulation_proj_rad",
                "grid"
            ));
            let arithmetic = c_try!(proj_vgridshift_arithmetic_from_c(
                "sidereon_geoid_grid_undulation_proj_rad",
                arithmetic
            ));
            match grid.inner.undulation_proj_rad(lat_rad, lon_rad, arithmetic) {
                Ok(value) => {
                    *out = c_try!(checked_geoid_value(
                        "sidereon_geoid_grid_undulation_proj_rad",
                        value
                    ));
                    SidereonStatus::Ok
                }
                Err(err) => map_proj_vgridshift_error(
                    "sidereon_geoid_grid_undulation_proj_rad",
                    err,
                    out_error,
                ),
            }
        },
    )
}

/// Release a geoid grid handle. Passing NULL is a no-op.
///
/// Safety: grid must be a handle from a sidereon_geoid_grid_* constructor or NULL.
#[no_mangle]
pub unsafe extern "C" fn sidereon_geoid_grid_free(grid: *mut SidereonGeoidGrid) {
    free_boxed(grid);
}

/// Loaded EGM96 15-arcminute geoid grid for terrain datum conversion. Create
/// with sidereon_egm96_15m_geoid_from_ww15mgh_dac_bytes or
/// sidereon_egm96_15m_geoid_from_ww15mgh_dac_path, and release with
/// sidereon_egm96_15m_geoid_free.
pub struct SidereonEgm96FifteenMinuteGeoid {
    pub(crate) inner: CoreEgm96FifteenMinuteGeoid,
}

/// Load WW15MGH.DAC bytes as an EGM96 15-arcminute geoid grid. This function
/// does not fall back to the embedded 1-degree grid.
///
/// Safety: bytes must point to len readable bytes; out_geoid must point to a
/// SidereonEgm96FifteenMinuteGeoid*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_egm96_15m_geoid_from_ww15mgh_dac_bytes(
    bytes: *const u8,
    len: usize,
    out_geoid: *mut *mut SidereonEgm96FifteenMinuteGeoid,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_egm96_15m_geoid_from_ww15mgh_dac_bytes",
        SidereonStatus::Panic,
        || {
            reset_geoid_error();
            let out = c_try!(require_out(
                out_geoid,
                "sidereon_egm96_15m_geoid_from_ww15mgh_dac_bytes",
                "out_geoid"
            ));
            *out = ptr::null_mut();
            let bytes = c_try!(require_slice(
                bytes,
                len,
                "sidereon_egm96_15m_geoid_from_ww15mgh_dac_bytes",
                "bytes"
            ));
            match CoreEgm96FifteenMinuteGeoid::from_ww15mgh_dac_bytes(bytes) {
                Ok(inner) => {
                    write_boxed_handle(out, SidereonEgm96FifteenMinuteGeoid { inner });
                    SidereonStatus::Ok
                }
                Err(err) => {
                    map_terrain_datum_error("sidereon_egm96_15m_geoid_from_ww15mgh_dac_bytes", err)
                }
            }
        },
    )
}

/// Read and load WW15MGH.DAC as an EGM96 15-arcminute geoid grid. A missing
/// file returns SidereonTerrainDatumErrorKind::MissingEgm96Dac through
/// sidereon_last_terrain_datum_error and does not fall back to the embedded
/// 1-degree grid.
///
/// Safety: path must be a non-empty UTF-8 C string; out_geoid must point to a
/// SidereonEgm96FifteenMinuteGeoid*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_egm96_15m_geoid_from_ww15mgh_dac_path(
    path: *const c_char,
    out_geoid: *mut *mut SidereonEgm96FifteenMinuteGeoid,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_egm96_15m_geoid_from_ww15mgh_dac_path",
        SidereonStatus::Panic,
        || {
            reset_geoid_error();
            let out = c_try!(require_out(
                out_geoid,
                "sidereon_egm96_15m_geoid_from_ww15mgh_dac_path",
                "out_geoid"
            ));
            *out = ptr::null_mut();
            let path = c_try!(parse_c_string(
                "sidereon_egm96_15m_geoid_from_ww15mgh_dac_path",
                "path",
                path
            ));
            match CoreEgm96FifteenMinuteGeoid::from_ww15mgh_dac_path(std::path::Path::new(&path)) {
                Ok(inner) => {
                    write_boxed_handle(out, SidereonEgm96FifteenMinuteGeoid { inner });
                    SidereonStatus::Ok
                }
                Err(err) => {
                    map_terrain_datum_error("sidereon_egm96_15m_geoid_from_ww15mgh_dac_path", err)
                }
            }
        },
    )
}

/// Release an EGM96 15-arcminute geoid grid handle. Passing NULL is a no-op.
///
/// Safety: geoid must be NULL or a live handle from sidereon_egm96_15m_geoid_*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_egm96_15m_geoid_free(
    geoid: *mut SidereonEgm96FifteenMinuteGeoid,
) {
    free_boxed(geoid);
}

// --- Embedded EGM96 geoid ---------------------------------------------------

/// Geoid undulation `N` (meters above the WGS84 ellipsoid) at a geodetic
/// position in radians, from the embedded genuine EGM96 1-degree grid, written
/// to *out. Latitude positive north, longitude positive east. Delegates to the
/// core `egm96_undulation`.
///
/// Safety: out must point to a double.
#[no_mangle]
pub unsafe extern "C" fn sidereon_egm96_undulation(
    lat_rad: f64,
    lon_rad: f64,
    out: *mut f64,
) -> SidereonStatus {
    clear_outputs!([out], []);
    ffi_boundary("sidereon_egm96_undulation", SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, "sidereon_egm96_undulation", "out"));
        *out = c_try!(checked_geoid_value(
            "sidereon_egm96_undulation",
            core_egm96_undulation(lat_rad, lon_rad)
        ));
        SidereonStatus::Ok
    })
}

/// Orthometric height `H = h - N` (meters above mean sea level) from an
/// ellipsoidal height and a geodetic position in radians, using the embedded
/// genuine EGM96 model, written to *out. Delegates to the core
/// `egm96_orthometric_height_m`.
///
/// Safety: out must point to a double.
#[no_mangle]
pub unsafe extern "C" fn sidereon_egm96_orthometric_height_m(
    ellipsoidal_height_m: f64,
    lat_rad: f64,
    lon_rad: f64,
    out: *mut f64,
) -> SidereonStatus {
    clear_outputs!([out], []);
    ffi_boundary(
        "sidereon_egm96_orthometric_height_m",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out,
                "sidereon_egm96_orthometric_height_m",
                "out"
            ));
            *out = c_try!(checked_geoid_value(
                "sidereon_egm96_orthometric_height_m",
                core_egm96_orthometric_height_m(ellipsoidal_height_m, lat_rad, lon_rad)
            ));
            SidereonStatus::Ok
        },
    )
}

/// Ellipsoidal height `h = H + N` (meters above the WGS84 ellipsoid) from an
/// orthometric height and a geodetic position in radians, using the embedded
/// genuine EGM96 model, written to *out. Delegates to the core
/// `egm96_ellipsoidal_height_m`.
///
/// Safety: out must point to a double.
#[no_mangle]
pub unsafe extern "C" fn sidereon_egm96_ellipsoidal_height_m(
    orthometric_height_m: f64,
    lat_rad: f64,
    lon_rad: f64,
    out: *mut f64,
) -> SidereonStatus {
    clear_outputs!([out], []);
    ffi_boundary(
        "sidereon_egm96_ellipsoidal_height_m",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out,
                "sidereon_egm96_ellipsoidal_height_m",
                "out"
            ));
            *out = c_try!(checked_geoid_value(
                "sidereon_egm96_ellipsoidal_height_m",
                core_egm96_ellipsoidal_height_m(orthometric_height_m, lat_rad, lon_rad)
            ));
            SidereonStatus::Ok
        },
    )
}

// === Round-2 geoid batches and grid conversions =============================

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonGeoidPoint {
    pub latitude: f64,
    pub longitude: f64,
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_geoid_undulations_rad(
    points: *const SidereonGeoidPoint,
    point_count: usize,
    out: *mut f64,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [points => point_count]);
    ffi_boundary(
        "sidereon_geoid_undulations_rad",
        SidereonStatus::Panic,
        || {
            let points = geoid_points_from_c("sidereon_geoid_undulations_rad", points, point_count);
            c_try!(init_copy_counts(
                "sidereon_geoid_undulations_rad",
                out_written,
                out_required
            ));
            let points = c_try!(points);
            let values = sidereon_core::geoid::geoid_undulations_rad(&points);
            copy_geoid_values(
                "sidereon_geoid_undulations_rad",
                &values,
                out,
                len,
                out_written,
                out_required,
            )
        },
    )
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_geoid_undulations_deg(
    points: *const SidereonGeoidPoint,
    point_count: usize,
    out: *mut f64,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [points => point_count]);
    ffi_boundary(
        "sidereon_geoid_undulations_deg",
        SidereonStatus::Panic,
        || {
            let points = geoid_points_from_c("sidereon_geoid_undulations_deg", points, point_count);
            c_try!(init_copy_counts(
                "sidereon_geoid_undulations_deg",
                out_written,
                out_required
            ));
            let points = c_try!(points);
            let values = sidereon_core::geoid::geoid_undulations_deg(&points);
            copy_geoid_values(
                "sidereon_geoid_undulations_deg",
                &values,
                out,
                len,
                out_written,
                out_required,
            )
        },
    )
}

/// Geoid undulation N in metres above the WGS84 ellipsoid from the coarse
/// built-in 30-degree grid, whose errors reach tens of metres. Use it to test code
/// that takes a geoid, and sidereon_geoid_undulation for heights.
///
/// Safety: out_undulation_m points to a double.
#[no_mangle]
pub unsafe extern "C" fn sidereon_coarse_geoid_undulation(
    lat_rad: f64,
    lon_rad: f64,
    out_undulation_m: *mut f64,
) -> SidereonStatus {
    clear_outputs!([out_undulation_m], []);
    ffi_boundary(
        "sidereon_coarse_geoid_undulation",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out_undulation_m,
                "sidereon_coarse_geoid_undulation",
                "out_undulation_m"
            ));
            *out = c_try!(checked_geoid_value(
                "sidereon_coarse_geoid_undulation",
                sidereon_core::geoid::coarse_geoid_undulation(lat_rad, lon_rad)
            ));
            SidereonStatus::Ok
        },
    )
}

/// sidereon_coarse_geoid_undulation for many points in radians.
///
/// Safety: as sidereon_geoid_undulations_rad.
#[no_mangle]
pub unsafe extern "C" fn sidereon_coarse_geoid_undulations_rad(
    points: *const SidereonGeoidPoint,
    point_count: usize,
    out: *mut f64,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [points => point_count]);
    ffi_boundary(
        "sidereon_coarse_geoid_undulations_rad",
        SidereonStatus::Panic,
        || {
            let points =
                geoid_points_from_c("sidereon_coarse_geoid_undulations_rad", points, point_count);
            c_try!(init_copy_counts(
                "sidereon_coarse_geoid_undulations_rad",
                out_written,
                out_required
            ));
            let points = c_try!(points);
            let values = sidereon_core::geoid::coarse_geoid_undulations_rad(&points);
            copy_geoid_values(
                "sidereon_coarse_geoid_undulations_rad",
                &values,
                out,
                len,
                out_written,
                out_required,
            )
        },
    )
}

/// sidereon_coarse_geoid_undulation for many points in degrees.
///
/// Safety: as sidereon_geoid_undulations_deg.
#[no_mangle]
pub unsafe extern "C" fn sidereon_coarse_geoid_undulations_deg(
    points: *const SidereonGeoidPoint,
    point_count: usize,
    out: *mut f64,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [points => point_count]);
    ffi_boundary(
        "sidereon_coarse_geoid_undulations_deg",
        SidereonStatus::Panic,
        || {
            let points =
                geoid_points_from_c("sidereon_coarse_geoid_undulations_deg", points, point_count);
            c_try!(init_copy_counts(
                "sidereon_coarse_geoid_undulations_deg",
                out_written,
                out_required
            ));
            let points = c_try!(points);
            let values = sidereon_core::geoid::coarse_geoid_undulations_deg(&points);
            copy_geoid_values(
                "sidereon_coarse_geoid_undulations_deg",
                &values,
                out,
                len,
                out_written,
                out_required,
            )
        },
    )
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_egm96_undulations_rad(
    points: *const SidereonGeoidPoint,
    point_count: usize,
    out: *mut f64,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [points => point_count]);
    ffi_boundary(
        "sidereon_egm96_undulations_rad",
        SidereonStatus::Panic,
        || {
            let points = geoid_points_from_c("sidereon_egm96_undulations_rad", points, point_count);
            c_try!(init_copy_counts(
                "sidereon_egm96_undulations_rad",
                out_written,
                out_required
            ));
            let points = c_try!(points);
            let values = sidereon_core::geoid::egm96_undulations_rad(&points);
            copy_geoid_values(
                "sidereon_egm96_undulations_rad",
                &values,
                out,
                len,
                out_written,
                out_required,
            )
        },
    )
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_egm96_undulations_deg(
    points: *const SidereonGeoidPoint,
    point_count: usize,
    out: *mut f64,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [points => point_count]);
    ffi_boundary(
        "sidereon_egm96_undulations_deg",
        SidereonStatus::Panic,
        || {
            let points = geoid_points_from_c("sidereon_egm96_undulations_deg", points, point_count);
            c_try!(init_copy_counts(
                "sidereon_egm96_undulations_deg",
                out_written,
                out_required
            ));
            let points = c_try!(points);
            let values = sidereon_core::geoid::egm96_undulations_deg(&points);
            copy_geoid_values(
                "sidereon_egm96_undulations_deg",
                &values,
                out,
                len,
                out_written,
                out_required,
            )
        },
    )
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_geoid_grid_from_egm96_dac(
    data: *const u8,
    len: usize,
    out_grid: *mut *mut SidereonGeoidGrid,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_geoid_grid_from_egm96_dac",
        SidereonStatus::Panic,
        || {
            reset_geoid_error();
            let out_grid = c_try!(require_out(
                out_grid,
                "sidereon_geoid_grid_from_egm96_dac",
                "out_grid"
            ));
            *out_grid = ptr::null_mut();
            let bytes = c_try!(require_slice(
                data,
                len,
                "sidereon_geoid_grid_from_egm96_dac",
                "data"
            ));
            match GeoidGrid::from_egm96_dac(bytes) {
                Ok(inner) => {
                    write_boxed_handle(out_grid, SidereonGeoidGrid { inner });
                    SidereonStatus::Ok
                }
                Err(err) => map_geoid_error("sidereon_geoid_grid_from_egm96_dac", err),
            }
        },
    )
}

/// Load a global EGM2008 raster into the generic geoid grid handle.
///
/// Safety: data must point to len readable bytes; out_grid must point to a
/// SidereonGeoidGrid*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_geoid_grid_from_egm2008_raster(
    data: *const u8,
    len: usize,
    spacing: u32,
    out_grid: *mut *mut SidereonGeoidGrid,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_geoid_grid_from_egm2008_raster",
        SidereonStatus::Panic,
        || {
            reset_geoid_error();
            let out_grid = c_try!(require_out(
                out_grid,
                "sidereon_geoid_grid_from_egm2008_raster",
                "out_grid"
            ));
            *out_grid = ptr::null_mut();
            let bytes = c_try!(require_slice(
                data,
                len,
                "sidereon_geoid_grid_from_egm2008_raster",
                "data"
            ));
            let spacing = c_try!(egm2008_spacing_from_c(
                "sidereon_geoid_grid_from_egm2008_raster",
                "spacing",
                spacing
            ));
            match GeoidGrid::from_egm2008_raster(bytes, spacing) {
                Ok(inner) => {
                    write_boxed_handle(out_grid, SidereonGeoidGrid { inner });
                    SidereonStatus::Ok
                }
                Err(err) => map_geoid_error("sidereon_geoid_grid_from_egm2008_raster", err),
            }
        },
    )
}

/// Load an EGM2008 raster crop into the generic geoid grid handle.
///
/// Safety: data and window must point to readable storage; out_grid must point
/// to a SidereonGeoidGrid*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_geoid_grid_from_egm2008_raster_window(
    data: *const u8,
    len: usize,
    window: *const SidereonEgm2008RasterWindow,
    out_grid: *mut *mut SidereonGeoidGrid,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_geoid_grid_from_egm2008_raster_window",
        SidereonStatus::Panic,
        || {
            reset_geoid_error();
            let out_grid = c_try!(require_out(
                out_grid,
                "sidereon_geoid_grid_from_egm2008_raster_window",
                "out_grid"
            ));
            *out_grid = ptr::null_mut();
            let bytes = c_try!(require_slice(
                data,
                len,
                "sidereon_geoid_grid_from_egm2008_raster_window",
                "data"
            ));
            let window = c_try!(require_ref(
                window,
                "sidereon_geoid_grid_from_egm2008_raster_window",
                "window"
            ));
            let window = c_try!(egm2008_window_from_c(
                "sidereon_geoid_grid_from_egm2008_raster_window",
                *window
            ));
            match GeoidGrid::from_egm2008_raster_window(bytes, window) {
                Ok(inner) => {
                    write_boxed_handle(out_grid, SidereonGeoidGrid { inner });
                    SidereonStatus::Ok
                }
                Err(err) => map_geoid_error("sidereon_geoid_grid_from_egm2008_raster_window", err),
            }
        },
    )
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_geoid_grid_undulations_rad(
    grid: *const SidereonGeoidGrid,
    points: *const SidereonGeoidPoint,
    point_count: usize,
    out: *mut f64,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [grid, points => point_count]);
    ffi_boundary(
        "sidereon_geoid_grid_undulations_rad",
        SidereonStatus::Panic,
        || {
            let points =
                geoid_points_from_c("sidereon_geoid_grid_undulations_rad", points, point_count);
            c_try!(init_copy_counts(
                "sidereon_geoid_grid_undulations_rad",
                out_written,
                out_required
            ));
            let grid = c_try!(require_ref(
                grid,
                "sidereon_geoid_grid_undulations_rad",
                "grid"
            ));
            let points = c_try!(points);
            let values = grid.inner.undulations_rad(&points);
            copy_geoid_values(
                "sidereon_geoid_grid_undulations_rad",
                &values,
                out,
                len,
                out_written,
                out_required,
            )
        },
    )
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_geoid_grid_undulations_deg(
    grid: *const SidereonGeoidGrid,
    points: *const SidereonGeoidPoint,
    point_count: usize,
    out: *mut f64,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [grid, points => point_count]);
    ffi_boundary(
        "sidereon_geoid_grid_undulations_deg",
        SidereonStatus::Panic,
        || {
            let points =
                geoid_points_from_c("sidereon_geoid_grid_undulations_deg", points, point_count);
            c_try!(init_copy_counts(
                "sidereon_geoid_grid_undulations_deg",
                out_written,
                out_required
            ));
            let grid = c_try!(require_ref(
                grid,
                "sidereon_geoid_grid_undulations_deg",
                "grid"
            ));
            let points = c_try!(points);
            let values = grid.inner.undulations_deg(&points);
            copy_geoid_values(
                "sidereon_geoid_grid_undulations_deg",
                &values,
                out,
                len,
                out_written,
                out_required,
            )
        },
    )
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_geoid_grid_orthometric_height_rad(
    grid: *const SidereonGeoidGrid,
    ellipsoidal_height_m: f64,
    lat_rad: f64,
    lon_rad: f64,
    out_height_m: *mut f64,
) -> SidereonStatus {
    clear_outputs!([out_height_m], [grid]);
    ffi_boundary(
        "sidereon_geoid_grid_orthometric_height_rad",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out_height_m,
                "sidereon_geoid_grid_orthometric_height_rad",
                "out_height_m"
            ));
            let grid = c_try!(require_ref(
                grid,
                "sidereon_geoid_grid_orthometric_height_rad",
                "grid"
            ));
            *out = c_try!(checked_geoid_value(
                "sidereon_geoid_grid_orthometric_height_rad",
                grid.inner
                    .orthometric_height_rad(ellipsoidal_height_m, lat_rad, lon_rad)
            ));
            SidereonStatus::Ok
        },
    )
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_geoid_grid_ellipsoidal_height_rad(
    grid: *const SidereonGeoidGrid,
    orthometric_height_m: f64,
    lat_rad: f64,
    lon_rad: f64,
    out_height_m: *mut f64,
) -> SidereonStatus {
    clear_outputs!([out_height_m], [grid]);
    ffi_boundary(
        "sidereon_geoid_grid_ellipsoidal_height_rad",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out_height_m,
                "sidereon_geoid_grid_ellipsoidal_height_rad",
                "out_height_m"
            ));
            let grid = c_try!(require_ref(
                grid,
                "sidereon_geoid_grid_ellipsoidal_height_rad",
                "grid"
            ));
            *out = c_try!(checked_geoid_value(
                "sidereon_geoid_grid_ellipsoidal_height_rad",
                grid.inner
                    .ellipsoidal_height_rad(orthometric_height_m, lat_rad, lon_rad)
            ));
            SidereonStatus::Ok
        },
    )
}

fn map_geoid_error(fn_name: &str, err: GeoidError) -> SidereonStatus {
    record_geoid_error(&err);
    set_last_error(format!("{fn_name}: {err}"));
    SidereonStatus::InvalidArgument
}

fn proj_vgridshift_no_error() -> SidereonProjVgridshiftError {
    SidereonProjVgridshiftError {
        kind: SidereonProjVgridshiftErrorKind::None as u32,
        coordinate: SidereonProjVgridshiftCoordinate::None as u32,
    }
}

fn proj_vgridshift_arithmetic_from_c(
    fn_name: &str,
    value: u32,
) -> Result<ProjVgridshiftArithmetic, SidereonStatus> {
    match value {
        value if value == SidereonProjVgridshiftArithmetic::SeparateMultiplyAdd as u32 => {
            Ok(ProjVgridshiftArithmetic::SeparateMultiplyAdd)
        }
        value if value == SidereonProjVgridshiftArithmetic::FusedMultiplyAdd as u32 => {
            Ok(ProjVgridshiftArithmetic::FusedMultiplyAdd)
        }
        _ => {
            set_last_error(format!(
                "{fn_name}: invalid PROJ vertical-grid arithmetic recipe"
            ));
            Err(SidereonStatus::InvalidArgument)
        }
    }
}

unsafe fn map_proj_vgridshift_error(
    fn_name: &str,
    err: ProjVgridshiftError,
    out_error: *mut SidereonProjVgridshiftError,
) -> SidereonStatus {
    let (kind, field) = match err {
        ProjVgridshiftError::NonFiniteCoordinate { field } => {
            (SidereonProjVgridshiftErrorKind::NonFiniteCoordinate, field)
        }
        ProjVgridshiftError::CoordinateOutsideGrid { field } => (
            SidereonProjVgridshiftErrorKind::CoordinateOutsideGrid,
            field,
        ),
    };
    let coordinate = match field {
        "latitude" => SidereonProjVgridshiftCoordinate::Latitude,
        "longitude" => SidereonProjVgridshiftCoordinate::Longitude,
        _ => SidereonProjVgridshiftCoordinate::None,
    };
    *out_error = SidereonProjVgridshiftError {
        kind: kind as u32,
        coordinate: coordinate as u32,
    };
    set_last_error(format!("{fn_name}: {err}"));
    SidereonStatus::InvalidArgument
}

fn egm2008_spacing_from_c(
    fn_name: &str,
    arg_name: &str,
    value: u32,
) -> Result<Egm2008GridSpacing, SidereonStatus> {
    match value {
        value if value == SidereonEgm2008GridSpacing::OneMinute as u32 => {
            Ok(Egm2008GridSpacing::OneMinute)
        }
        value if value == SidereonEgm2008GridSpacing::TwoPointFiveMinute as u32 => {
            Ok(Egm2008GridSpacing::TwoPointFiveMinute)
        }
        _ => {
            set_last_error(format!("{fn_name}: invalid {arg_name} EGM2008 spacing"));
            Err(SidereonStatus::InvalidArgument)
        }
    }
}

fn egm2008_window_from_c(
    fn_name: &str,
    window: SidereonEgm2008RasterWindow,
) -> Result<Egm2008RasterWindow, SidereonStatus> {
    let spacing = egm2008_spacing_from_c(fn_name, "window.spacing", window.spacing)?;
    Egm2008RasterWindow::new(
        spacing,
        window.lat_min_deg,
        window.lon_min_deg,
        window.n_lat,
        window.n_lon,
    )
    .map_err(|err| map_geoid_error(fn_name, err))
}

fn geoid_points_from_c(
    fn_name: &str,
    points: *const SidereonGeoidPoint,
    point_count: usize,
) -> Result<Vec<(f64, f64)>, SidereonStatus> {
    let points = unsafe { require_slice(points, point_count, fn_name, "points") }?;
    Ok(points
        .iter()
        .map(|point| (point.latitude, point.longitude))
        .collect())
}

unsafe fn copy_geoid_values(
    fn_name: &str,
    values: &[f64],
    out: *mut f64,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    if values.iter().any(|value| !value.is_finite()) {
        return extra_invalid_arg(fn_name, "non-finite geoid result");
    }
    c_try!(copy_prefix_to_c(
        fn_name,
        "out",
        values,
        out,
        len,
        out_written,
        out_required,
    ));
    SidereonStatus::Ok
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn geoid_batch_counts_can_reuse_point_storage() {
        union Storage {
            point: SidereonGeoidPoint,
            count: usize,
        }
        let mut grid = ptr::null_mut();
        let values = [1.0, 2.0, 3.0, 4.0];
        unsafe {
            assert_eq!(
                sidereon_geoid_grid_new(0.0, 0.0, 90.0, 90.0, 2, 2, values.as_ptr(), 4, &mut grid),
                SidereonStatus::Ok
            );
        }
        type Batch = unsafe extern "C" fn(
            *const SidereonGeoidPoint,
            usize,
            *mut f64,
            usize,
            *mut usize,
            *mut usize,
        ) -> SidereonStatus;
        let batch: [Batch; 4] = [
            sidereon_geoid_undulations_rad,
            sidereon_geoid_undulations_deg,
            sidereon_egm96_undulations_rad,
            sidereon_egm96_undulations_deg,
        ];
        let built_in = batch.map(|f| move |p, o, w, r| unsafe { f(p, 1, o, 1, w, r) });
        let grid_batch = [
            sidereon_geoid_grid_undulations_rad,
            sidereon_geoid_grid_undulations_deg,
        ];
        let loaded = grid_batch.map(|f| move |p, o, w, r| unsafe { f(grid, p, 1, o, 1, w, r) });
        let check = |compute: &dyn Fn(
            *const SidereonGeoidPoint,
            *mut f64,
            *mut usize,
            *mut usize,
        ) -> SidereonStatus,
                     lat| {
            let point = SidereonGeoidPoint {
                latitude: lat,
                longitude: 0.0,
            };
            let mut expected = 0.0_f64;
            let (mut written, mut required) = (1, 1);
            let status = compute(&point, &mut expected, &mut written, &mut required);
            for aliases_written in [true, false] {
                let mut storage = Storage { point };
                let mut count = 1;
                let mut actual = 0.0_f64;
                let alias = &raw mut storage.count;
                let (w, r) = if aliases_written {
                    (alias, &raw mut count)
                } else {
                    (&raw mut count, alias)
                };
                assert_eq!(compute(&raw const storage.point, &mut actual, w, r), status);
                assert_eq!(actual.to_bits(), expected.to_bits());
                assert_eq!((unsafe { storage.count }, count), (written, required));
            }
        };
        for latitude in [0.6, f64::INFINITY] {
            for compute in &built_in {
                check(compute, latitude);
            }
            for compute in &loaded {
                check(compute, latitude);
            }
        }
        unsafe { sidereon_geoid_grid_free(grid) };
    }

    #[test]
    fn constant_geoid_grid_preserves_finite_extreme_samples() {
        let mut grid = ptr::null_mut();
        let degrees = 0.2_f64;
        let radians = degrees.to_radians();
        for value in [f64::MAX, -f64::MAX] {
            let values = [value; 4];
            let core = GeoidGrid::new(0.0, 0.0, 1.0, 1.0, 2, 2, values.to_vec()).unwrap();
            let mut out = 0.0;
            unsafe {
                assert_eq!(
                    sidereon_geoid_grid_new(
                        0.0,
                        0.0,
                        1.0,
                        1.0,
                        2,
                        2,
                        values.as_ptr(),
                        values.len(),
                        &mut grid,
                    ),
                    SidereonStatus::Ok
                );
                for (scalar, batch, coord) in [
                    (
                        sidereon_geoid_grid_undulation_rad as unsafe extern "C" fn(_, _, _, _) -> _,
                        sidereon_geoid_grid_undulations_rad
                            as unsafe extern "C" fn(_, _, _, _, _, _, _) -> _,
                        radians,
                    ),
                    (
                        sidereon_geoid_grid_undulation_deg,
                        sidereon_geoid_grid_undulations_deg,
                        degrees,
                    ),
                ] {
                    assert_eq!(scalar(grid, coord, coord, &mut out), SidereonStatus::Ok);
                    assert_eq!(out.to_bits(), value.to_bits());
                    let point = SidereonGeoidPoint {
                        latitude: coord,
                        longitude: coord,
                    };
                    let (mut written, mut required) = (0, 0);
                    assert_eq!(
                        batch(grid, &point, 1, &mut out, 1, &mut written, &mut required),
                        SidereonStatus::Ok
                    );
                    assert_eq!((written, required), (1, 1));
                    assert_eq!(out.to_bits(), value.to_bits());
                }
                let mut error = proj_vgridshift_no_error();
                for arithmetic in [
                    SidereonProjVgridshiftArithmetic::SeparateMultiplyAdd,
                    SidereonProjVgridshiftArithmetic::FusedMultiplyAdd,
                ] {
                    let recipe =
                        proj_vgridshift_arithmetic_from_c("geoid", arithmetic as u32).unwrap();
                    let expected = core.undulation_proj_rad(radians, radians, recipe).unwrap();
                    assert_eq!(
                        sidereon_geoid_grid_undulation_proj_rad(
                            grid,
                            radians,
                            radians,
                            arithmetic as u32,
                            &mut error,
                            &mut out
                        ),
                        SidereonStatus::Ok
                    );
                    assert_eq!(error.kind, SidereonProjVgridshiftErrorKind::None as u32);
                    assert_eq!(out.to_bits(), expected.to_bits());
                    assert!(out.is_finite());
                }
                assert_eq!(
                    sidereon_geoid_grid_orthometric_height_rad(
                        grid, 0.0, radians, radians, &mut out
                    ),
                    SidereonStatus::Ok
                );
                assert_eq!(out.to_bits(), (-value).to_bits());
                assert_eq!(
                    sidereon_geoid_grid_ellipsoidal_height_rad(
                        grid, 0.0, radians, radians, &mut out
                    ),
                    SidereonStatus::Ok
                );
                assert_eq!(out.to_bits(), value.to_bits());
                sidereon_geoid_grid_free(grid);
            }
        }
    }

    #[test]
    fn geoid_grid_and_batch_reject_nonfinite_coordinates() {
        let mut grid = ptr::null_mut();
        let mut out = 0.0;
        let bad = f64::INFINITY;
        let points = [SidereonGeoidPoint {
            latitude: bad,
            longitude: 0.0,
        }];
        let (mut written, mut required) = (1, 1);
        unsafe {
            assert_eq!(
                sidereon_geoid_grid_new(0.0, 0.0, 1.0, 1.0, 2, 2, [1.0; 4].as_ptr(), 4, &mut grid),
                SidereonStatus::Ok
            );
            assert_eq!(
                sidereon_geoid_grid_undulation_deg(grid, bad, 0.0, &mut out),
                SidereonStatus::InvalidArgument
            );
            assert_eq!(
                sidereon_geoid_grid_orthometric_height_rad(grid, 100.0, bad, 0.0, &mut out),
                SidereonStatus::InvalidArgument
            );
            assert_eq!(
                sidereon_geoid_grid_undulations_deg(
                    grid,
                    points.as_ptr(),
                    1,
                    &mut out,
                    1,
                    &mut written,
                    &mut required
                ),
                SidereonStatus::InvalidArgument
            );
            assert_eq!((written, required), (0, 0));
            sidereon_geoid_grid_free(grid);
        }
    }

    #[test]
    fn geoid_rejects_nonfinite_coordinates() {
        let mut out = 0.0;
        for bad in [f64::INFINITY, f64::NEG_INFINITY, f64::NAN] {
            for (lat, lon) in [(bad, 0.0), (0.0, bad)] {
                for lookup in [sidereon_geoid_undulation, sidereon_egm96_undulation] {
                    assert_eq!(
                        unsafe { lookup(lat, lon, &mut out) },
                        SidereonStatus::InvalidArgument
                    );
                }
                for convert in [
                    sidereon_orthometric_height_m,
                    sidereon_ellipsoidal_height_m,
                    sidereon_egm96_orthometric_height_m,
                    sidereon_egm96_ellipsoidal_height_m,
                ] {
                    assert_eq!(
                        unsafe { convert(100.0, lat, lon, &mut out) },
                        SidereonStatus::InvalidArgument
                    );
                    assert_eq!(
                        unsafe { convert(bad, 0.0, 0.0, &mut out) },
                        SidereonStatus::InvalidArgument
                    );
                }
            }
        }
        assert_eq!(
            unsafe { sidereon_geoid_undulation(2.0, 0.0, &mut out) },
            SidereonStatus::Ok
        );
        assert_eq!(out.to_bits(), geoid_undulation(2.0, 0.0).to_bits());
    }

    fn synthetic_proj_egm96_gtx() -> Vec<u8> {
        const ROWS: usize = 721;
        const COLUMNS: usize = 1440;
        const HEADER_BYTES: usize = 40;
        let mut bytes = vec![0_u8; HEADER_BYTES + ROWS * COLUMNS * 4];
        bytes[0..8].copy_from_slice(&(-90.0_f64).to_be_bytes());
        bytes[8..16].copy_from_slice(&(-180.0_f64).to_be_bytes());
        bytes[16..24].copy_from_slice(&0.25_f64.to_be_bytes());
        bytes[24..32].copy_from_slice(&0.25_f64.to_be_bytes());
        bytes[32..36].copy_from_slice(&(ROWS as i32).to_be_bytes());
        bytes[36..40].copy_from_slice(&(COLUMNS as i32).to_be_bytes());
        for (index, value) in [(0, 1.0_f32), (1, 2.0), (COLUMNS, 3.0), (COLUMNS + 1, 4.0)] {
            let start = HEADER_BYTES + index * 4;
            bytes[start..start + 4].copy_from_slice(&value.to_be_bytes());
        }
        bytes
    }

    #[test]
    fn proj_vgridshift_binding_loads_selects_arithmetic_and_types_errors() {
        let bytes = synthetic_proj_egm96_gtx();
        let mut grid = ptr::null_mut();
        let load_status = unsafe {
            sidereon_geoid_grid_from_proj_egm96_gtx(bytes.as_ptr(), bytes.len(), &mut grid)
        };
        assert_eq!(load_status, SidereonStatus::Ok);
        assert!(!grid.is_null());
        // sidereon-core's own grid of the same bytes.
        let core = GeoidGrid::from_proj_egm96_gtx(&bytes).expect("core loads the grid");
        let (lat, lon) = (-89.875_f64.to_radians(), -179.875_f64.to_radians());

        let mut detail = proj_vgridshift_no_error();
        let mut value = 0.0;
        let status = unsafe {
            sidereon_geoid_grid_undulation_proj_rad(
                grid,
                lat,
                lon,
                SidereonProjVgridshiftArithmetic::FusedMultiplyAdd as u32,
                &mut detail,
                &mut value,
            )
        };
        assert_eq!(status, SidereonStatus::Ok);
        assert_eq!(detail.kind, SidereonProjVgridshiftErrorKind::None as u32);
        assert_eq!(
            value.to_bits(),
            core.undulation_proj_rad(lat, lon, ProjVgridshiftArithmetic::FusedMultiplyAdd)
                .expect("core undulation")
                .to_bits()
        );

        let status = unsafe {
            sidereon_geoid_grid_undulation_proj_rad(
                grid,
                f64::NAN,
                0.0,
                SidereonProjVgridshiftArithmetic::SeparateMultiplyAdd as u32,
                &mut detail,
                &mut value,
            )
        };
        // sidereon-core refuses the NaN latitude; map_proj_vgridshift_error
        // types that refusal.
        assert!(matches!(
            core.undulation_proj_rad(f64::NAN, 0.0, ProjVgridshiftArithmetic::SeparateMultiplyAdd),
            Err(ProjVgridshiftError::NonFiniteCoordinate { field: "latitude" })
        ));
        assert_eq!(status, SidereonStatus::InvalidArgument);
        assert_eq!(
            detail.kind,
            SidereonProjVgridshiftErrorKind::NonFiniteCoordinate as u32
        );
        assert_eq!(
            detail.coordinate,
            SidereonProjVgridshiftCoordinate::Latitude as u32
        );
        assert_eq!(value, 0.0);

        unsafe { sidereon_geoid_grid_free(grid) };
    }

    #[test]
    fn geoid_construction_errors_keep_typed_fields_and_reset_by_operation() {
        let mut grid = ptr::null_mut();
        let short_values = [1.0_f64];
        assert_eq!(
            unsafe {
                sidereon_geoid_grid_new(
                    0.0,
                    0.0,
                    1.0,
                    1.0,
                    0,
                    1,
                    short_values.as_ptr(),
                    0,
                    &mut grid,
                )
            },
            SidereonStatus::InvalidArgument
        );
        let mut error = no_geoid_error();
        assert_eq!(
            unsafe { sidereon_last_geoid_error(&mut error) },
            SidereonStatus::Ok
        );
        assert_eq!(error.kind, SidereonGeoidErrorKind::InvalidDimensions as u32);
        assert_eq!((error.expected, error.found), (1, 0));

        assert_eq!(
            unsafe {
                sidereon_geoid_grid_new(
                    0.0,
                    0.0,
                    1.0,
                    1.0,
                    2,
                    2,
                    short_values.as_ptr(),
                    short_values.len(),
                    &mut grid,
                )
            },
            SidereonStatus::InvalidArgument
        );
        assert_eq!(
            unsafe { sidereon_last_geoid_error(&mut error) },
            SidereonStatus::Ok
        );
        assert_eq!(error.kind, SidereonGeoidErrorKind::InvalidDimensions as u32);
        assert_eq!((error.expected, error.found), (4, 1));

        assert_eq!(
            unsafe {
                sidereon_geoid_grid_new(
                    0.0,
                    0.0,
                    0.0,
                    1.0,
                    1,
                    1,
                    short_values.as_ptr(),
                    1,
                    &mut grid,
                )
            },
            SidereonStatus::InvalidArgument
        );
        assert_eq!(
            unsafe { sidereon_last_geoid_error(&mut error) },
            SidereonStatus::Ok
        );
        assert_eq!(error.kind, SidereonGeoidErrorKind::InvalidSpacing as u32);
        assert_eq!(terrain_text(SidereonTerrainErrorText::Field), "dlat");

        let nonfinite = [f64::NAN];
        assert_eq!(
            unsafe {
                sidereon_geoid_grid_new(0.0, 0.0, 1.0, 1.0, 1, 1, nonfinite.as_ptr(), 1, &mut grid)
            },
            SidereonStatus::InvalidArgument
        );
        assert_eq!(
            unsafe { sidereon_last_geoid_error(&mut error) },
            SidereonStatus::Ok
        );
        assert_eq!(error.kind, SidereonGeoidErrorKind::NonFiniteValue as u32);
        assert_eq!(error.index, 0);

        let malformed = b"not a geoid grid";
        assert_eq!(
            unsafe {
                sidereon_geoid_grid_from_text(malformed.as_ptr(), malformed.len(), &mut grid)
            },
            SidereonStatus::InvalidArgument
        );
        assert_eq!(
            unsafe { sidereon_last_geoid_error(&mut error) },
            SidereonStatus::Ok
        );
        assert_eq!(error.kind, SidereonGeoidErrorKind::Parse as u32);
        assert!(!terrain_text(SidereonTerrainErrorText::Reason).is_empty());

        assert_eq!(
            unsafe {
                sidereon_geoid_grid_new(0.0, 0.0, 1.0, 1.0, 1, 1, ptr::null(), 1, ptr::null_mut())
            },
            SidereonStatus::NullPointer
        );
        assert_eq!(
            unsafe { sidereon_last_geoid_error(&mut error) },
            SidereonStatus::Ok
        );
        assert_eq!(error.kind, SidereonGeoidErrorKind::None as u32);
        assert!(terrain_text(SidereonTerrainErrorText::Reason).is_empty());

        let valid = [3.0_f64];
        assert_eq!(
            unsafe {
                sidereon_geoid_grid_new(0.0, 0.0, 1.0, 1.0, 1, 1, valid.as_ptr(), 1, &mut grid)
            },
            SidereonStatus::Ok
        );
        assert_eq!(
            unsafe { sidereon_last_geoid_error(&mut error) },
            SidereonStatus::Ok
        );
        assert_eq!(error.kind, SidereonGeoidErrorKind::None as u32);
        unsafe { sidereon_geoid_grid_free(grid) };

        let empty = [];
        let invalid_window = SidereonEgm2008RasterWindow {
            spacing: SidereonEgm2008GridSpacing::OneMinute as u32,
            lat_min_deg: -90.0,
            lon_min_deg: 0.0,
            n_lat: 0,
            n_lon: 1,
        };
        assert_eq!(
            unsafe {
                sidereon_geoid_grid_from_egm2008_raster_window(
                    empty.as_ptr(),
                    empty.len(),
                    &invalid_window,
                    &mut grid,
                )
            },
            SidereonStatus::InvalidArgument
        );
        assert_eq!(
            unsafe { sidereon_last_geoid_error(&mut error) },
            SidereonStatus::Ok
        );
        assert_eq!(error.kind, SidereonGeoidErrorKind::InvalidDimensions as u32);
        assert_eq!((error.expected, error.found), (1, 0));
    }

    #[test]
    fn malformed_dac_reports_nested_geoid_details() {
        let empty = [];
        let mut geoid = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_egm96_15m_geoid_from_ww15mgh_dac_bytes(
                    empty.as_ptr(),
                    empty.len(),
                    &mut geoid,
                )
            },
            SidereonStatus::InvalidArgument
        );
        let mut datum = unsafe { std::mem::zeroed::<SidereonTerrainDatumError>() };
        assert_eq!(
            unsafe { sidereon_last_terrain_datum_error(&mut datum) },
            SidereonStatus::Ok
        );
        assert_eq!(datum.kind, SidereonTerrainDatumErrorKind::Geoid as u32);
        assert_eq!(datum.geoid.kind, SidereonGeoidErrorKind::Parse as u32);
        assert!(!terrain_text(SidereonTerrainErrorText::Reason).is_empty());
    }

    fn terrain_text(part: SidereonTerrainErrorText) -> String {
        let mut written = 0usize;
        let mut required = 0usize;
        assert_eq!(
            unsafe {
                sidereon_last_terrain_error_text(
                    SidereonTerrainErrorFamily::Geoid as u32,
                    part as u32,
                    ptr::null_mut(),
                    0,
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        let mut bytes = vec![0; required];
        assert_eq!(
            unsafe {
                sidereon_last_terrain_error_text(
                    SidereonTerrainErrorFamily::Geoid as u32,
                    part as u32,
                    bytes.as_mut_ptr(),
                    bytes.len(),
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(written, required);
        String::from_utf8(bytes).expect("geoid error detail is UTF-8")
    }
}

use crate::engine_error::{
    engine_error_operation_boundary, record_engine_error, SidereonEngineErrorFamily,
};
use serde_json::{json, Value};
use sidereon_core::geoid::{
    GeoidGridSpec, GeoidInterpolation, GeoidLengthUnit, GeoidLookupError, GeoidReference,
    GeoidReferenceFrame, GridRegistration, GridRowOrder, VerticalDatum,
};

#[repr(u32)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub enum SidereonGeoidInterpolation {
    Bilinear = 0,
    BilinearProjFused = 1,
    NgsBiquadratic = 2,
    NgsIntgSpline = 3,
}

#[repr(u32)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub enum SidereonGeoidLengthUnit {
    Meters = 0,
    Millimeters = 1,
    Centimeters = 2,
    Feet = 3,
    UsSurveyFeet = 4,
}

#[repr(u32)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub enum SidereonGeoidReferenceField {
    ReferenceFrame = 0,
    VerticalDatum = 1,
    ModelName = 2,
    ModelYear = 3,
    ReferenceEllipsoid = 4,
    TideSystem = 5,
    EpsgCode = 6,
}

/// Metadata labels are UTF-8 C strings. NULL selects an unspecified frame or
/// datum or omits an optional field. The grid takes a copy of all labels.
#[repr(C)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub struct SidereonGeoidReferenceV1 {
    pub reference_frame: *const c_char,
    pub vertical_datum: *const c_char,
    pub model_name: *const c_char,
    pub model_year: *const c_char,
    pub reference_ellipsoid: *const c_char,
    pub tide_system: *const c_char,
    pub epsg_code: *const c_char,
    /// SidereonGeoidInterpolation code, or -1 when unspecified.
    pub prescribed_interpolation: i32,
}

fn geoid_invalid(op: &str, field: &str) -> SidereonStatus {
    set_last_error(format!("{op}: invalid {field}"));
    SidereonStatus::InvalidArgument
}

fn geoid_interpolation(op: &str, code: u32) -> Result<GeoidInterpolation, SidereonStatus> {
    match code {
        0 => Ok(GeoidInterpolation::Bilinear),
        1 => Ok(GeoidInterpolation::BilinearProjFused),
        2 => Ok(GeoidInterpolation::NgsBiquadratic),
        3 => Ok(GeoidInterpolation::NgsIntgSpline),
        _ => Err(geoid_invalid(op, "interpolation")),
    }
}

fn geoid_unit(op: &str, code: u32) -> Result<GeoidLengthUnit, SidereonStatus> {
    match code {
        0 => Ok(GeoidLengthUnit::Meters),
        1 => Ok(GeoidLengthUnit::Millimeters),
        2 => Ok(GeoidLengthUnit::Centimeters),
        3 => Ok(GeoidLengthUnit::Feet),
        4 => Ok(GeoidLengthUnit::UsSurveyFeet),
        _ => Err(geoid_invalid(op, "length unit")),
    }
}

unsafe fn geoid_label(op: &str, label: *const c_char) -> Result<Option<String>, SidereonStatus> {
    if label.is_null() {
        return Ok(None);
    }
    CStr::from_ptr(label)
        .to_str()
        .map(|s| Some(s.to_owned()))
        .map_err(|_| geoid_invalid(op, "UTF-8 label"))
}

unsafe fn geoid_reference(
    op: &str,
    value: &SidereonGeoidReferenceV1,
) -> Result<GeoidReference, SidereonStatus> {
    let frame = geoid_label(op, value.reference_frame)?.unwrap_or_default();
    let datum = geoid_label(op, value.vertical_datum)?.unwrap_or_default();
    let mut reference = GeoidReference::new(
        GeoidReferenceFrame::parse_label(&frame),
        VerticalDatum::parse_label(&datum),
    );
    reference.model_name = geoid_label(op, value.model_name)?;
    reference.model_year = geoid_label(op, value.model_year)?;
    reference.reference_ellipsoid = geoid_label(op, value.reference_ellipsoid)?;
    reference.tide_system = geoid_label(op, value.tide_system)?;
    reference.epsg_code = geoid_label(op, value.epsg_code)?;
    if value.prescribed_interpolation != -1 {
        reference.prescribed_interpolation = Some(geoid_interpolation(
            op,
            value.prescribed_interpolation as u32,
        )?);
    }
    Ok(reference)
}

/// Origin, spacing, sample order and metadata for a caller-provided grid.
/// Node registration is 0, cell registration is 1. Row order 0 starts in the
/// south and 1 starts in the north. Columns always start in the west.
#[repr(C)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub struct SidereonGeoidGridSpecV1 {
    pub lat_min_deg: f64,
    pub lon_min_deg: f64,
    pub dlat_deg: f64,
    pub dlon_deg: f64,
    pub n_lat: u32,
    pub n_lon: u32,
    pub registration: u32,
    pub row_order: u32,
    /// SidereonGeoidLengthUnit code.
    pub unit: u32,
    /// 1 enables the sentinel, in source units. 0 disables it.
    pub has_nodata: u8,
    pub nodata: f64,
    pub reference: *const SidereonGeoidReferenceV1,
}

fn geoid_operation_boundary<T>(op: &str, panic_value: T, body: impl FnOnce() -> T) -> T {
    reset_geoid_error();
    engine_error_operation_boundary(op, panic_value, body)
}

fn geoid_lookup_error_value(error: &GeoidLookupError) -> Value {
    match error {
        GeoidLookupError::NonFiniteCoordinate { field } => json!({
            "kind": "non_finite_coordinate",
            "fields": {"field": field},
        }),
        GeoidLookupError::CoordinateOutsideGrid { field } => json!({
            "kind": "coordinate_outside_grid",
            "fields": {"field": field},
        }),
        GeoidLookupError::NoData => json!({
            "kind": "no_data",
            "fields": {},
        }),
        GeoidLookupError::InsufficientGridSize {
            min_rows,
            min_cols,
            rows,
            cols,
        } => json!({
            "kind": "insufficient_grid_size",
            "fields": {
                "min_rows": min_rows,
                "min_cols": min_cols,
                "rows": rows,
                "cols": cols,
            },
        }),
        GeoidLookupError::ReferenceFrameMismatch {
            grid_frame,
            coordinate_frame,
        } => json!({
            "kind": "reference_frame_mismatch",
            "fields": {
                "grid_frame": grid_frame.to_string(),
                "coordinate_frame": coordinate_frame.to_string(),
            },
        }),
        GeoidLookupError::UnspecifiedGridFrame { coordinate_frame } => json!({
            "kind": "unspecified_grid_frame",
            "fields": {
                "coordinate_frame": coordinate_frame.to_string(),
            },
        }),
        other => json!({
            "kind": "unknown",
            "fields": {"message": other.to_string()},
        }),
    }
}

fn map_geoid_lookup_error(op: &str, error: &GeoidLookupError) -> SidereonStatus {
    record_engine_error(
        SidereonEngineErrorFamily::GeoidLookup,
        op,
        geoid_lookup_error_value(error),
    );
    set_last_error(format!("{op}: {error}"));
    SidereonStatus::InvalidArgument
}

unsafe fn geoid_construct(
    op: &str,
    out: *mut *mut SidereonGeoidGrid,
    build: impl FnOnce() -> Result<Result<GeoidGrid, GeoidError>, SidereonStatus>,
) -> SidereonStatus {
    geoid_operation_boundary(op, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, op, "out"));
        *out = ptr::null_mut();
        let inner = c_try!(c_try!(build()).map_err(|e| map_geoid_error(op, e)));
        write_boxed_handle(out, SidereonGeoidGrid { inner });
        SidereonStatus::Ok
    })
}

/// Read a regional or global PROJ GTX grid. Unit is a SidereonGeoidLengthUnit.
#[no_mangle]
pub unsafe extern "C" fn sidereon_geoid_grid_from_proj_gtx(
    data: *const u8,
    len: usize,
    unit: u32,
    out: *mut *mut SidereonGeoidGrid,
) -> SidereonStatus {
    const OP: &str = "sidereon_geoid_grid_from_proj_gtx";
    geoid_construct(OP, out, || {
        Ok(GeoidGrid::from_proj_gtx_with_unit(
            require_slice(data, len, OP, "data")?,
            geoid_unit(OP, unit)?,
        ))
    })
}

/// Read a NOAA NGS binary grid in either byte order. Use NULL for the
/// format's default metadata.
#[no_mangle]
pub unsafe extern "C" fn sidereon_geoid_grid_from_ngs_bin(
    data: *const u8,
    len: usize,
    reference: *const SidereonGeoidReferenceV1,
    out: *mut *mut SidereonGeoidGrid,
) -> SidereonStatus {
    const OP: &str = "sidereon_geoid_grid_from_ngs_bin";
    geoid_construct(OP, out, || {
        let bytes = require_slice(data, len, OP, "data")?;
        Ok(match reference.as_ref() {
            Some(reference) => {
                GeoidGrid::from_ngs_bin_with_reference(bytes, geoid_reference(OP, reference)?)
            }
            None => GeoidGrid::from_ngs_bin(bytes),
        })
    })
}

/// Read an ISG 2.0 text grid and its metadata from bytes.
#[no_mangle]
pub unsafe extern "C" fn sidereon_geoid_grid_from_isg(
    data: *const u8,
    len: usize,
    out: *mut *mut SidereonGeoidGrid,
) -> SidereonStatus {
    const OP: &str = "sidereon_geoid_grid_from_isg";
    geoid_construct(OP, out, || {
        Ok(GeoidGrid::from_isg(require_slice(data, len, OP, "data")?))
    })
}

/// Extent and spacing of a geoid grid. Angles are in degrees.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SidereonGeoidGridInfo {
    /// Number of rows, from south to north.
    pub n_lat: usize,
    /// Number of columns, from west to east.
    pub n_lon: usize,
    /// Difference of latitude between two rows.
    pub dlat_deg: f64,
    /// Difference of longitude between two columns.
    pub dlon_deg: f64,
    /// Stated southern origin: the first row, or the southern edge of its cells.
    pub lat_min_deg: f64,
    /// Stated western origin: the first column, or the western edge of its cells.
    pub lon_min_deg: f64,
    /// Latitude of the samples of the first row.
    pub node_lat_min_deg: f64,
    /// Longitude of the samples of the first column.
    pub node_lon_min_deg: f64,
    /// Latitude of the samples of the last row.
    pub node_lat_max_deg: f64,
    /// Longitude of the samples of the last column.
    pub node_lon_max_deg: f64,
    /// SidereonGeoidGridRegistration code.
    pub registration: u32,
    /// Number of samples without a value.
    pub nodata_count: usize,
}

/// Get the extent and the spacing of a geoid grid.
///
/// Safety: grid is live; out is writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_geoid_grid_info(
    grid: *const SidereonGeoidGrid,
    out: *mut SidereonGeoidGridInfo,
) -> SidereonStatus {
    const OP: &str = "sidereon_geoid_grid_info";
    clear_outputs!([out], [grid]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        let grid = &c_try!(require_ref(grid, OP, "grid")).inner;
        let registration = match grid.registration() {
            GridRegistration::NodeCentered => 0,
            GridRegistration::CellCentered => 1,
            _ => return extra_invalid_arg(OP, "the grid has a registration without a code"),
        };
        *out = SidereonGeoidGridInfo {
            n_lat: grid.n_lat(),
            n_lon: grid.n_lon(),
            dlat_deg: grid.dlat_deg(),
            dlon_deg: grid.dlon_deg(),
            lat_min_deg: grid.lat_min_deg(),
            lon_min_deg: grid.lon_min_deg(),
            node_lat_min_deg: grid.node_lat_min_deg(),
            node_lon_min_deg: grid.node_lon_min_deg(),
            node_lat_max_deg: grid.node_lat_max_deg(),
            node_lon_max_deg: grid.node_lon_max_deg(),
            registration,
            nodata_count: grid.nodata_count(),
        };
        SidereonStatus::Ok
    })
}

/// Get one sample of a geoid grid in metres. Rows go from south to north and columns from
/// west to east. `*out_present` is false for a sample without a value; a row or a column
/// outside the grid is refused.
///
/// Safety: grid is live; out_present and out_undulation_m are writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_geoid_grid_sample(
    grid: *const SidereonGeoidGrid,
    row: usize,
    column: usize,
    out_present: *mut bool,
    out_undulation_m: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_geoid_grid_sample";
    clear_outputs!([out_present, out_undulation_m], [grid]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let present = c_try!(require_out(out_present, OP, "out_present"));
        let out = c_try!(require_out(out_undulation_m, OP, "out_undulation_m"));
        let grid = &c_try!(require_ref(grid, OP, "grid")).inner;
        if row >= grid.n_lat() || column >= grid.n_lon() {
            return extra_invalid_arg(
                OP,
                format!(
                    "row {row}, column {column} is outside a grid of {} rows and {} columns",
                    grid.n_lat(),
                    grid.n_lon()
                ),
            );
        }
        if let Some(value) = grid.sample_m(row, column) {
            *present = true;
            *out = value;
        }
        SidereonStatus::Ok
    })
}

/// Construct a node- or cell-centred grid from caller-provided samples.
#[no_mangle]
pub unsafe extern "C" fn sidereon_geoid_grid_from_samples(
    spec: *const SidereonGeoidGridSpecV1,
    values: *const f64,
    len: usize,
    out: *mut *mut SidereonGeoidGrid,
) -> SidereonStatus {
    const OP: &str = "sidereon_geoid_grid_from_samples";
    geoid_construct(OP, out, || {
        let spec = require_ref(spec, OP, "spec")?;
        let mut core = GeoidGridSpec::new(
            spec.lat_min_deg,
            spec.lon_min_deg,
            spec.dlat_deg,
            spec.dlon_deg,
            spec.n_lat as usize,
            spec.n_lon as usize,
        );
        core.unit = geoid_unit(OP, spec.unit)?;
        core.registration = match spec.registration {
            0 => GridRegistration::NodeCentered,
            1 => GridRegistration::CellCentered,
            _ => return Err(geoid_invalid(OP, "registration")),
        };
        core.row_order = match spec.row_order {
            0 => GridRowOrder::SouthToNorth,
            1 => GridRowOrder::NorthToSouth,
            _ => return Err(geoid_invalid(OP, "row order")),
        };
        if let Some(reference) = spec.reference.as_ref() {
            core.reference = geoid_reference(OP, reference)?;
        }
        let sentinel = match spec.has_nodata {
            0 => None,
            1 => Some(spec.nodata),
            _ => return Err(geoid_invalid(OP, "no-data flag")),
        };
        Ok(GeoidGrid::from_samples(
            &core,
            require_slice(values, len, OP, "values")?,
            sentinel,
        ))
    })
}

/// Attach or replace datum and reference-frame metadata on an existing grid.
/// Passing NULL resets the grid metadata to unspecified. Requires exclusive
/// access to the grid handle for the duration of the call.
#[no_mangle]
pub unsafe extern "C" fn sidereon_geoid_grid_set_reference(
    grid: *mut SidereonGeoidGrid,
    reference: *const SidereonGeoidReferenceV1,
) -> SidereonStatus {
    const OP: &str = "sidereon_geoid_grid_set_reference";
    geoid_operation_boundary(OP, SidereonStatus::Panic, || {
        let grid = c_try!(require_mut(grid, OP, "grid"));
        let next = match reference.as_ref() {
            Some(reference) => c_try!(geoid_reference(OP, reference)),
            None => GeoidReference::unspecified(),
        };
        grid.inner.set_reference(next);
        SidereonStatus::Ok
    })
}

/// Check whether a coordinate reference frame label is compatible with the
/// grid's recorded reference frame. NULL selects an unspecified frame.
#[no_mangle]
pub unsafe extern "C" fn sidereon_geoid_grid_check_frame_compatibility(
    grid: *const SidereonGeoidGrid,
    coordinate_frame: *const c_char,
) -> SidereonStatus {
    const OP: &str = "sidereon_geoid_grid_check_frame_compatibility";
    geoid_operation_boundary(OP, SidereonStatus::Panic, || {
        let grid = &c_try!(require_ref(grid, OP, "grid")).inner;
        let label = c_try!(geoid_label(OP, coordinate_frame)).unwrap_or_default();
        let frame = GeoidReferenceFrame::parse_label(&label);
        c_try!(grid
            .check_frame_compatibility(&frame)
            .map_err(|error| map_geoid_lookup_error(OP, &error)));
        SidereonStatus::Ok
    })
}

/// Copy a reference metadata field as UTF-8 bytes. Missing metadata has
/// length zero. Use the variable-length output contract.
#[no_mangle]
pub unsafe extern "C" fn sidereon_geoid_grid_reference_text(
    grid: *const SidereonGeoidGrid,
    field: u32,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_geoid_grid_reference_text";
    clear_outputs!([out_written, out_required; out => len], [grid]);
    geoid_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let reference = c_try!(require_ref(grid, OP, "grid")).inner.reference();
        let label = match field {
            0 if reference.reference_frame != GeoidReferenceFrame::Unspecified => {
                reference.reference_frame.to_string()
            }
            1 if reference.vertical_datum != VerticalDatum::Unspecified => {
                reference.vertical_datum.to_string()
            }
            0 | 1 => String::new(),
            2 => reference.model_name.clone().unwrap_or_default(),
            3 => reference.model_year.clone().unwrap_or_default(),
            4 => reference.reference_ellipsoid.clone().unwrap_or_default(),
            5 => reference.tide_system.clone().unwrap_or_default(),
            6 => reference.epsg_code.clone().unwrap_or_default(),
            _ => return geoid_invalid(OP, "reference field"),
        };
        c_try!(copy_prefix_to_c(
            OP,
            "out",
            label.as_bytes(),
            out,
            len,
            out_written,
            out_required
        ));
        SidereonStatus::Ok
    })
}

/// Return the prescribed SidereonGeoidInterpolation code, or -1 when absent.
#[no_mangle]
pub unsafe extern "C" fn sidereon_geoid_grid_prescribed_interpolation(
    grid: *const SidereonGeoidGrid,
    out: *mut i32,
) -> SidereonStatus {
    const OP: &str = "sidereon_geoid_grid_prescribed_interpolation";
    clear_outputs!([out], [grid]);
    geoid_operation_boundary(OP, SidereonStatus::Panic, || {
        let reference = c_try!(require_ref(grid, OP, "grid")).inner.reference();
        let out = c_try!(require_out(out, OP, "out"));
        *out = match reference.prescribed_interpolation {
            Some(GeoidInterpolation::Bilinear) => SidereonGeoidInterpolation::Bilinear as i32,
            Some(GeoidInterpolation::BilinearProjFused) => {
                SidereonGeoidInterpolation::BilinearProjFused as i32
            }
            Some(GeoidInterpolation::NgsBiquadratic) => {
                SidereonGeoidInterpolation::NgsBiquadratic as i32
            }
            Some(GeoidInterpolation::NgsIntgSpline) => {
                SidereonGeoidInterpolation::NgsIntgSpline as i32
            }
            _ => -1,
        };
        SidereonStatus::Ok
    })
}

#[repr(u32)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub enum SidereonGeoidQueryKind {
    Undulation = 0,
    OrthometricHeight = 1,
    EllipsoidalHeight = 2,
}

/// Options for checked interpolation or height conversion. Coordinates are
/// radians when degrees is 0 and degrees when it is 1. A null coordinate
/// frame means unspecified. Frame matching applies to height conversions;
/// coordinate_frame must be NULL for Undulation queries.
#[repr(C)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub struct SidereonGeoidQueryV1 {
    /// SidereonGeoidQueryKind code.
    pub kind: u32,
    /// SidereonGeoidInterpolation code.
    pub method: u32,
    pub latitude: f64,
    pub longitude: f64,
    pub height_m: f64,
    pub coordinate_frame: *const c_char,
    pub degrees: u8,
    /// 1 reports a masked stencil as a successful gap.
    pub allow_gap: u8,
}

#[repr(C)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub struct SidereonGeoidQueryResult {
    pub has_value: u8,
    pub value_m: f64,
}

unsafe fn geoid_query_ranges(query: *const SidereonGeoidQueryV1) -> [crate::ByteRange; 1] {
    let frame = query
        .as_ref()
        .map_or(std::ptr::null(), |query| query.coordinate_frame);
    crate::text_ranges(usize::MAX, [frame])
}

/// Evaluate a grid with explicit interpolation and no-data handling.
#[no_mangle]
pub unsafe extern "C" fn sidereon_geoid_grid_query(
    grid: *const SidereonGeoidGrid,
    query: *const SidereonGeoidQueryV1,
    out: *mut SidereonGeoidQueryResult,
) -> SidereonStatus {
    const OP: &str = "sidereon_geoid_grid_query";
    clear_outputs!([out], [grid, query], [geoid_query_ranges(query)]);
    geoid_operation_boundary(OP, SidereonStatus::Panic, || {
        let grid = &c_try!(require_ref(grid, OP, "grid")).inner;
        let query = *c_try!(require_ref(query, OP, "query"));
        let out = c_try!(require_out(out, OP, "out"));
        if query.degrees > 1 || query.allow_gap > 1 {
            return geoid_invalid(OP, "query flag");
        }
        let method = c_try!(geoid_interpolation(OP, query.method));
        let (lat, lon, height) = (query.latitude, query.longitude, query.height_m);
        let result = match query.kind {
            0 => {
                if !query.coordinate_frame.is_null() {
                    return geoid_invalid(
                        OP,
                        "coordinate_frame (must be NULL for undulation queries)",
                    );
                }
                if query.degrees == 0 {
                    grid.undulation_checked_rad(lat, lon, method)
                } else {
                    grid.undulation_checked_deg(lat, lon, method)
                }
            }
            1 | 2 => {
                let label = c_try!(geoid_label(OP, query.coordinate_frame)).unwrap_or_default();
                let frame = GeoidReferenceFrame::parse_label(&label);
                match (query.kind, query.degrees) {
                    (1, 0) => grid.orthometric_height_checked_rad(height, lat, lon, &frame, method),
                    (1, _) => grid.orthometric_height_checked_deg(height, lat, lon, &frame, method),
                    (2, 0) => grid.ellipsoidal_height_checked_rad(height, lat, lon, &frame, method),
                    _ => grid.ellipsoidal_height_checked_deg(height, lat, lon, &frame, method),
                }
            }
            _ => return geoid_invalid(OP, "query kind"),
        };
        *out = match result {
            Ok(value_m) => SidereonGeoidQueryResult {
                has_value: 1,
                value_m,
            },
            Err(GeoidLookupError::NoData) if query.allow_gap == 1 => SidereonGeoidQueryResult {
                has_value: 0,
                value_m: 0.0,
            },
            Err(error) => return map_geoid_lookup_error(OP, &error),
        };
        SidereonStatus::Ok
    })
}

#[test]
fn regional_geoid_readers_and_methods_match_engine() {
    let fixtures = [
        include_bytes!("../tests/fixtures/geoid/geoid18_prvi_window.gtx").as_slice(),
        include_bytes!("../tests/fixtures/geoid/geoid18_prvi_window_le.bin").as_slice(),
        include_bytes!("../tests/fixtures/geoid/qgeoidcol2023_deg_window.isg").as_slice(),
    ];
    for (format, bytes) in fixtures.into_iter().enumerate() {
        let mut handle = ptr::null_mut();
        let (status, expected) = unsafe {
            match format {
                0 => (
                    sidereon_geoid_grid_from_proj_gtx(bytes.as_ptr(), bytes.len(), 0, &mut handle),
                    GeoidGrid::from_proj_gtx(bytes),
                ),
                1 => (
                    sidereon_geoid_grid_from_ngs_bin(
                        bytes.as_ptr(),
                        bytes.len(),
                        ptr::null(),
                        &mut handle,
                    ),
                    GeoidGrid::from_ngs_bin(bytes),
                ),
                _ => (
                    sidereon_geoid_grid_from_isg(bytes.as_ptr(), bytes.len(), &mut handle),
                    GeoidGrid::from_isg(bytes),
                ),
            }
        };
        assert_eq!(status, SidereonStatus::Ok);
        let expected = expected.unwrap();
        let lat = expected.lat_min_deg() + expected.dlat_deg() * 3.4;
        let lon = expected.lon_min_deg() + expected.dlon_deg() * 3.7;
        for (method, core) in [
            GeoidInterpolation::Bilinear,
            GeoidInterpolation::BilinearProjFused,
            GeoidInterpolation::NgsBiquadratic,
            GeoidInterpolation::NgsIntgSpline,
        ]
        .into_iter()
        .enumerate()
        {
            let query = SidereonGeoidQueryV1 {
                kind: SidereonGeoidQueryKind::Undulation as u32,
                method: method as u32,
                latitude: lat,
                longitude: lon,
                height_m: 0.0,
                coordinate_frame: ptr::null(),
                degrees: 1,
                allow_gap: 0,
            };
            let mut out = std::mem::MaybeUninit::uninit();
            assert_eq!(
                unsafe { sidereon_geoid_grid_query(handle, &query, out.as_mut_ptr()) },
                SidereonStatus::Ok
            );
            let out = unsafe { out.assume_init() };
            assert_eq!(out.has_value, 1);
            assert_eq!(
                out.value_m.to_bits(),
                expected
                    .undulation_checked_deg(lat, lon, core)
                    .unwrap()
                    .to_bits(),
            );
        }
        unsafe { sidereon_geoid_grid_free(handle) };
    }
}

#[test]
fn regional_geoid_frame_checked_height_matches_engine() {
    let bytes = include_bytes!("../tests/fixtures/geoid/geoid18_prvi_window_le.bin");
    let reference = SidereonGeoidReferenceV1 {
        reference_frame: c"NAD 83(2011)".as_ptr(),
        vertical_datum: c"PRVD02".as_ptr(),
        model_name: c"GEOID18".as_ptr(),
        model_year: ptr::null(),
        reference_ellipsoid: ptr::null(),
        tide_system: ptr::null(),
        epsg_code: ptr::null(),
        prescribed_interpolation: 3,
    };
    let mut handle = ptr::null_mut();
    unsafe {
        assert_eq!(
            sidereon_geoid_grid_from_ngs_bin(bytes.as_ptr(), bytes.len(), &reference, &mut handle),
            SidereonStatus::Ok
        );
        let core =
            GeoidGrid::from_ngs_bin_with_reference(bytes, GeoidReference::geoid18_prvi()).unwrap();
        let mut query = SidereonGeoidQueryV1 {
            kind: SidereonGeoidQueryKind::OrthometricHeight as u32,
            method: SidereonGeoidInterpolation::NgsIntgSpline as u32,
            latitude: core.lat_min_deg() + core.dlat_deg() * 3.4,
            longitude: core.lon_min_deg() + core.dlon_deg() * 3.7,
            height_m: 424.0,
            coordinate_frame: reference.reference_frame,
            degrees: 1,
            allow_gap: 1,
        };
        let expected = core
            .orthometric_height_checked_deg(
                query.height_m,
                query.latitude,
                query.longitude,
                &GeoidReferenceFrame::Nad83_2011,
                GeoidInterpolation::NgsIntgSpline,
            )
            .unwrap();
        let mut actual = std::mem::MaybeUninit::uninit();
        assert_eq!(
            sidereon_geoid_grid_query(handle, &query, actual.as_mut_ptr()),
            SidereonStatus::Ok
        );
        assert_eq!(actual.assume_init().value_m.to_bits(), expected.to_bits());
        query.coordinate_frame = c"WGS 84".as_ptr();
        assert_eq!(
            sidereon_geoid_grid_query(handle, &query, actual.as_mut_ptr()),
            SidereonStatus::InvalidArgument
        );
        let (info, payload) = crate::engine_error::snapshot_engine_error_for_test().unwrap();
        assert_eq!(info.family, SidereonEngineErrorFamily::GeoidLookup);
        let detail: serde_json::Value = serde_json::from_str(&payload).unwrap();
        assert_eq!(detail["error"]["kind"], "reference_frame_mismatch");
        assert_eq!(detail["error"]["fields"]["grid_frame"], "NAD 83(2011)");
        assert_eq!(detail["error"]["fields"]["coordinate_frame"], "WGS 84");
        sidereon_geoid_grid_free(handle);
    }
}

#[test]
fn geoid_gtx_set_reference_and_frame_compatibility_match_engine() {
    let bytes = include_bytes!("../tests/fixtures/geoid/geoid18_prvi_window.gtx");
    let reference = SidereonGeoidReferenceV1 {
        reference_frame: c"NAD 83(2011)".as_ptr(),
        vertical_datum: c"PRVD02".as_ptr(),
        model_name: c"GEOID18".as_ptr(),
        model_year: c"2018".as_ptr(),
        reference_ellipsoid: c"GRS 80".as_ptr(),
        tide_system: c"tide-free".as_ptr(),
        epsg_code: c"EPSG:6641".as_ptr(),
        prescribed_interpolation: SidereonGeoidInterpolation::NgsIntgSpline as i32,
    };
    let mut handle = ptr::null_mut();
    unsafe {
        assert_eq!(
            sidereon_geoid_grid_from_proj_gtx(bytes.as_ptr(), bytes.len(), 0, &mut handle),
            SidereonStatus::Ok
        );
        // Before attaching metadata, frame-checked compatibility fails with UnspecifiedGridFrame.
        assert_eq!(
            sidereon_geoid_grid_check_frame_compatibility(handle, c"NAD 83(2011)".as_ptr()),
            SidereonStatus::InvalidArgument
        );
        let (info, payload) = crate::engine_error::snapshot_engine_error_for_test().unwrap();
        assert_eq!(info.family, SidereonEngineErrorFamily::GeoidLookup);
        let detail: serde_json::Value = serde_json::from_str(&payload).unwrap();
        assert_eq!(detail["error"]["kind"], "unspecified_grid_frame");
        assert_eq!(
            detail["error"]["fields"]["coordinate_frame"],
            "NAD 83(2011)"
        );

        // Attach datum metadata via sidereon_geoid_grid_set_reference.
        assert_eq!(
            sidereon_geoid_grid_set_reference(handle, &reference),
            SidereonStatus::Ok
        );
        assert!(crate::engine_error::snapshot_engine_error_for_test().is_none());
        assert_eq!(
            sidereon_geoid_grid_check_frame_compatibility(handle, c"NAD 83(2011)".as_ptr()),
            SidereonStatus::Ok
        );
        assert_eq!(
            sidereon_geoid_grid_check_frame_compatibility(handle, c"WGS 84".as_ptr()),
            SidereonStatus::InvalidArgument
        );
        let (info, payload) = crate::engine_error::snapshot_engine_error_for_test().unwrap();
        assert_eq!(info.family, SidereonEngineErrorFamily::GeoidLookup);
        let detail: serde_json::Value = serde_json::from_str(&payload).unwrap();
        assert_eq!(detail["error"]["kind"], "reference_frame_mismatch");
        assert_eq!(detail["error"]["fields"]["grid_frame"], "NAD 83(2011)");
        assert_eq!(detail["error"]["fields"]["coordinate_frame"], "WGS 84");

        // Compare orthometric and ellipsoidal heights against the engine bit for bit.
        let core = GeoidGrid::from_proj_gtx(bytes)
            .unwrap()
            .with_reference(GeoidReference::geoid18_prvi());
        let lat = core.lat_min_deg() + core.dlat_deg() * 3.4;
        let lon = core.lon_min_deg() + core.dlon_deg() * 3.7;
        let query_ortho = SidereonGeoidQueryV1 {
            kind: SidereonGeoidQueryKind::OrthometricHeight as u32,
            method: SidereonGeoidInterpolation::Bilinear as u32,
            latitude: lat,
            longitude: lon,
            height_m: 125.5,
            coordinate_frame: c"NAD 83(2011)".as_ptr(),
            degrees: 1,
            allow_gap: 0,
        };
        let mut out = std::mem::MaybeUninit::uninit();
        assert_eq!(
            sidereon_geoid_grid_query(handle, &query_ortho, out.as_mut_ptr()),
            SidereonStatus::Ok
        );
        assert_eq!(
            out.assume_init().value_m.to_bits(),
            core.orthometric_height_checked_deg(
                125.5,
                lat,
                lon,
                &GeoidReferenceFrame::Nad83_2011,
                GeoidInterpolation::Bilinear,
            )
            .unwrap()
            .to_bits()
        );
        let query_ellip = SidereonGeoidQueryV1 {
            kind: SidereonGeoidQueryKind::EllipsoidalHeight as u32,
            ..query_ortho
        };
        assert_eq!(
            sidereon_geoid_grid_query(handle, &query_ellip, out.as_mut_ptr()),
            SidereonStatus::Ok
        );
        assert_eq!(
            out.assume_init().value_m.to_bits(),
            core.ellipsoidal_height_checked_deg(
                125.5,
                lat,
                lon,
                &GeoidReferenceFrame::Nad83_2011,
                GeoidInterpolation::Bilinear,
            )
            .unwrap()
            .to_bits()
        );

        // Passing NULL to set_reference clears the metadata back to unspecified.
        assert_eq!(
            sidereon_geoid_grid_set_reference(handle, ptr::null()),
            SidereonStatus::Ok
        );
        assert_eq!(
            sidereon_geoid_grid_check_frame_compatibility(handle, c"NAD 83(2011)".as_ptr()),
            SidereonStatus::InvalidArgument
        );
        sidereon_geoid_grid_free(handle);
    }
}

#[test]
fn geoid_query_undulation_rejects_frame_and_clears_stale_errors() {
    let bytes = include_bytes!("../tests/fixtures/geoid/geoid18_prvi_window_le.bin");
    let reference = SidereonGeoidReferenceV1 {
        reference_frame: c"NAD 83(2011)".as_ptr(),
        vertical_datum: c"PRVD02".as_ptr(),
        model_name: ptr::null(),
        model_year: ptr::null(),
        reference_ellipsoid: ptr::null(),
        tide_system: ptr::null(),
        epsg_code: ptr::null(),
        prescribed_interpolation: -1,
    };
    let mut handle = ptr::null_mut();
    unsafe {
        assert_eq!(
            sidereon_geoid_grid_from_ngs_bin(bytes.as_ptr(), bytes.len(), &reference, &mut handle),
            SidereonStatus::Ok
        );
        let core =
            GeoidGrid::from_ngs_bin_with_reference(bytes, GeoidReference::geoid18_prvi()).unwrap();
        let lat = core.lat_min_deg() + core.dlat_deg() * 2.5;
        let lon = core.lon_min_deg() + core.dlon_deg() * 2.5;

        // Seed LAST_GEOID_ERROR with a parse failure.
        let mut bad_handle = ptr::null_mut();
        assert_eq!(
            sidereon_geoid_grid_from_proj_gtx(b"short".as_ptr(), 5, 0, &mut bad_handle),
            SidereonStatus::InvalidArgument
        );
        let mut last_geoid = std::mem::MaybeUninit::uninit();
        assert_eq!(
            sidereon_last_geoid_error(last_geoid.as_mut_ptr()),
            SidereonStatus::Ok
        );
        assert_eq!(
            last_geoid.assume_init().kind,
            SidereonGeoidErrorKind::Parse as u32
        );

        // Undulation with a non-null coordinate_frame must be refused (never silently ignored),
        // and must clear stale LAST_GEOID_ERROR.
        let bad_undulation = SidereonGeoidQueryV1 {
            kind: SidereonGeoidQueryKind::Undulation as u32,
            method: SidereonGeoidInterpolation::Bilinear as u32,
            latitude: lat,
            longitude: lon,
            height_m: 0.0,
            coordinate_frame: c"WGS 84".as_ptr(),
            degrees: 1,
            allow_gap: 0,
        };
        let mut out = std::mem::MaybeUninit::uninit();
        assert_eq!(
            sidereon_geoid_grid_query(handle, &bad_undulation, out.as_mut_ptr()),
            SidereonStatus::InvalidArgument
        );
        assert!(crate::engine_error::snapshot_engine_error_for_test().is_none());
        assert_eq!(
            sidereon_last_geoid_error(last_geoid.as_mut_ptr()),
            SidereonStatus::Ok
        );
        assert_eq!(
            last_geoid.assume_init().kind,
            SidereonGeoidErrorKind::None as u32
        );

        // Non-finite and out-of-bounds lookups record typed GeoidLookup errors.
        let mut oob = bad_undulation;
        oob.coordinate_frame = ptr::null();
        oob.latitude = 85.0;
        assert_eq!(
            sidereon_geoid_grid_query(handle, &oob, out.as_mut_ptr()),
            SidereonStatus::InvalidArgument
        );
        let (info, payload) = crate::engine_error::snapshot_engine_error_for_test().unwrap();
        assert_eq!(info.family, SidereonEngineErrorFamily::GeoidLookup);
        let detail: serde_json::Value = serde_json::from_str(&payload).unwrap();
        assert_eq!(detail["error"]["kind"], "coordinate_outside_grid");
        assert_eq!(detail["error"]["fields"]["field"], "latitude");

        oob.latitude = f64::NAN;
        assert_eq!(
            sidereon_geoid_grid_query(handle, &oob, out.as_mut_ptr()),
            SidereonStatus::InvalidArgument
        );
        let (info, payload) = crate::engine_error::snapshot_engine_error_for_test().unwrap();
        assert_eq!(info.family, SidereonEngineErrorFamily::GeoidLookup);
        let detail: serde_json::Value = serde_json::from_str(&payload).unwrap();
        assert_eq!(detail["error"]["kind"], "non_finite_coordinate");
        assert_eq!(detail["error"]["fields"]["field"], "latitude");

        sidereon_geoid_grid_free(handle);
    }
}

#[test]
fn geoid_from_samples_metadata_radians_and_nodata_gap_match_engine() {
    // 1. from_samples covering NodeCentered/CellCentered, SouthToNorth/NorthToSouth,
    // all length units, nodata sentinel, reference_text (all 7 fields), and prescribed_interpolation.
    let values = [10.0, 20.0, 30.0, 40.0, 50.0, 60.0, 70.0, 80.0, -999.0];
    let reference = SidereonGeoidReferenceV1 {
        reference_frame: c"WGS 84".as_ptr(),
        vertical_datum: c"EGM2008".as_ptr(),
        model_name: c"SAMPLE_GRID".as_ptr(),
        model_year: c"2024".as_ptr(),
        reference_ellipsoid: c"WGS 84".as_ptr(),
        tide_system: c"tide-free".as_ptr(),
        epsg_code: c"EPSG:3855".as_ptr(),
        prescribed_interpolation: SidereonGeoidInterpolation::NgsBiquadratic as i32,
    };
    for (reg_code, reg) in [
        (0u32, GridRegistration::NodeCentered),
        (1u32, GridRegistration::CellCentered),
    ] {
        for (order_code, order) in [
            (0u32, GridRowOrder::SouthToNorth),
            (1u32, GridRowOrder::NorthToSouth),
        ] {
            for (unit_code, unit) in [
                (0u32, GeoidLengthUnit::Meters),
                (1u32, GeoidLengthUnit::Millimeters),
                (2u32, GeoidLengthUnit::Centimeters),
                (3u32, GeoidLengthUnit::Feet),
                (4u32, GeoidLengthUnit::UsSurveyFeet),
            ] {
                let spec = SidereonGeoidGridSpecV1 {
                    lat_min_deg: 10.0,
                    lon_min_deg: 20.0,
                    dlat_deg: 1.0,
                    dlon_deg: 1.0,
                    n_lat: 3,
                    n_lon: 3,
                    registration: reg_code,
                    row_order: order_code,
                    unit: unit_code,
                    has_nodata: 1,
                    nodata: -999.0,
                    reference: &reference,
                };
                let mut core_spec = GeoidGridSpec::new(10.0, 20.0, 1.0, 1.0, 3, 3);
                core_spec.registration = reg;
                core_spec.row_order = order;
                core_spec.unit = unit;
                let mut core_ref = GeoidReference::new(
                    GeoidReferenceFrame::Wgs84,
                    VerticalDatum::parse_label("EGM2008"),
                );
                core_ref.model_name = Some("SAMPLE_GRID".to_owned());
                core_ref.model_year = Some("2024".to_owned());
                core_ref.reference_ellipsoid = Some("WGS 84".to_owned());
                core_ref.tide_system = Some("tide-free".to_owned());
                core_ref.epsg_code = Some("EPSG:3855".to_owned());
                core_ref.prescribed_interpolation = Some(GeoidInterpolation::NgsBiquadratic);
                core_spec.reference = core_ref;
                let expected_grid =
                    GeoidGrid::from_samples(&core_spec, &values, Some(-999.0)).unwrap();

                let mut handle = ptr::null_mut();
                unsafe {
                    assert_eq!(
                        sidereon_geoid_grid_from_samples(
                            &spec,
                            values.as_ptr(),
                            values.len(),
                            &mut handle
                        ),
                        SidereonStatus::Ok
                    );
                    let lat: f64 = 10.75;
                    let lon: f64 = 20.6;
                    let q_rad = SidereonGeoidQueryV1 {
                        kind: SidereonGeoidQueryKind::Undulation as u32,
                        method: SidereonGeoidInterpolation::Bilinear as u32,
                        latitude: lat.to_radians(),
                        longitude: lon.to_radians(),
                        height_m: 0.0,
                        coordinate_frame: ptr::null(),
                        degrees: 0,
                        allow_gap: 0,
                    };
                    let mut out = std::mem::MaybeUninit::uninit();
                    let status = sidereon_geoid_grid_query(handle, &q_rad, out.as_mut_ptr());
                    match expected_grid.undulation_checked_rad(
                        lat.to_radians(),
                        lon.to_radians(),
                        GeoidInterpolation::Bilinear,
                    ) {
                        Ok(exp) => {
                            assert_eq!(status, SidereonStatus::Ok);
                            let out = out.assume_init();
                            assert_eq!(out.has_value, 1);
                            assert_eq!(out.value_m.to_bits(), exp.to_bits());
                        }
                        Err(GeoidLookupError::NoData) => {
                            assert_eq!(status, SidereonStatus::InvalidArgument);
                        }
                        Err(other) => panic!("unexpected engine error: {other}"),
                    }

                    // Check reference_text (all 7 fields) and prescribed_interpolation once.
                    if reg_code == 0 && order_code == 0 && unit_code == 0 {
                        let expected_texts = [
                            "WGS 84",
                            "EGM2008",
                            "SAMPLE_GRID",
                            "2024",
                            "WGS 84",
                            "tide-free",
                            "EPSG:3855",
                        ];
                        for (field, exp_str) in expected_texts.iter().enumerate() {
                            let mut buf = [0u8; 64];
                            let (mut written, mut required) = (0, 0);
                            assert_eq!(
                                sidereon_geoid_grid_reference_text(
                                    handle,
                                    field as u32,
                                    buf.as_mut_ptr(),
                                    buf.len(),
                                    &mut written,
                                    &mut required
                                ),
                                SidereonStatus::Ok
                            );
                            assert_eq!((written, required), (exp_str.len(), exp_str.len()));
                            assert_eq!(&buf[..written], exp_str.as_bytes());
                        }
                        let mut prescribed = -99;
                        assert_eq!(
                            sidereon_geoid_grid_prescribed_interpolation(handle, &mut prescribed),
                            SidereonStatus::Ok
                        );
                        assert_eq!(
                            prescribed,
                            SidereonGeoidInterpolation::NgsBiquadratic as i32
                        );

                        // Check EllipsoidalHeight & OrthometricHeight in radians.
                        for (kind, exp) in [
                            (
                                SidereonGeoidQueryKind::OrthometricHeight as u32,
                                expected_grid
                                    .orthometric_height_checked_rad(
                                        250.0,
                                        10.6_f64.to_radians(),
                                        20.4_f64.to_radians(),
                                        &GeoidReferenceFrame::Wgs84,
                                        GeoidInterpolation::Bilinear,
                                    )
                                    .unwrap(),
                            ),
                            (
                                SidereonGeoidQueryKind::EllipsoidalHeight as u32,
                                expected_grid
                                    .ellipsoidal_height_checked_rad(
                                        250.0,
                                        10.6_f64.to_radians(),
                                        20.4_f64.to_radians(),
                                        &GeoidReferenceFrame::Wgs84,
                                        GeoidInterpolation::Bilinear,
                                    )
                                    .unwrap(),
                            ),
                        ] {
                            let q = SidereonGeoidQueryV1 {
                                kind,
                                method: SidereonGeoidInterpolation::Bilinear as u32,
                                latitude: 10.6_f64.to_radians(),
                                longitude: 20.4_f64.to_radians(),
                                height_m: 250.0,
                                coordinate_frame: c"WGS 84".as_ptr(),
                                degrees: 0,
                                allow_gap: 0,
                            };
                            assert_eq!(
                                sidereon_geoid_grid_query(handle, &q, out.as_mut_ptr()),
                                SidereonStatus::Ok
                            );
                            assert_eq!(out.assume_init().value_m.to_bits(), exp.to_bits());
                        }
                    }
                    sidereon_geoid_grid_free(handle);
                }
            }
        }
    }

    // 2. Real NRCAN HT2 no-data GTX fixture: allow_gap = 0 fails with GeoidLookup::no_data,
    // allow_gap = 1 returns Ok with has_value = 0.
    let nodata_gtx = include_bytes!("../tests/fixtures/geoid/nrcan_ht2_nodata_window.gtx");
    let core_nodata = GeoidGrid::from_proj_gtx(nodata_gtx).unwrap();
    let mut nodata_pt = None;
    'search: for i in 0..core_nodata.n_lat() {
        for j in 0..core_nodata.n_lon() {
            let lat = core_nodata.lat_min_deg() + core_nodata.dlat_deg() * i as f64;
            let lon = core_nodata.lon_min_deg() + core_nodata.dlon_deg() * j as f64;
            if matches!(
                core_nodata.undulation_checked_deg(lat, lon, GeoidInterpolation::Bilinear),
                Err(GeoidLookupError::NoData)
            ) {
                nodata_pt = Some((lat, lon));
                break 'search;
            }
        }
    }
    let (gap_lat, gap_lon) = nodata_pt.expect("fixture contains a no-data node");
    let mut handle = ptr::null_mut();
    unsafe {
        assert_eq!(
            sidereon_geoid_grid_from_proj_gtx(
                nodata_gtx.as_ptr(),
                nodata_gtx.len(),
                0,
                &mut handle
            ),
            SidereonStatus::Ok
        );
        let mut prescribed = 99;
        assert_eq!(
            sidereon_geoid_grid_prescribed_interpolation(handle, &mut prescribed),
            SidereonStatus::Ok
        );
        let exp_prescribed = match core_nodata.reference().prescribed_interpolation {
            Some(GeoidInterpolation::Bilinear) => SidereonGeoidInterpolation::Bilinear as i32,
            Some(GeoidInterpolation::BilinearProjFused) => {
                SidereonGeoidInterpolation::BilinearProjFused as i32
            }
            Some(GeoidInterpolation::NgsBiquadratic) => {
                SidereonGeoidInterpolation::NgsBiquadratic as i32
            }
            Some(GeoidInterpolation::NgsIntgSpline) => {
                SidereonGeoidInterpolation::NgsIntgSpline as i32
            }
            _ => -1,
        };
        assert_eq!(prescribed, exp_prescribed);

        let mut q = SidereonGeoidQueryV1 {
            kind: SidereonGeoidQueryKind::Undulation as u32,
            method: SidereonGeoidInterpolation::Bilinear as u32,
            latitude: gap_lat,
            longitude: gap_lon,
            height_m: 0.0,
            coordinate_frame: ptr::null(),
            degrees: 1,
            allow_gap: 0,
        };
        let mut out = std::mem::MaybeUninit::uninit();
        assert_eq!(
            sidereon_geoid_grid_query(handle, &q, out.as_mut_ptr()),
            SidereonStatus::InvalidArgument
        );
        let (info, payload) = crate::engine_error::snapshot_engine_error_for_test().unwrap();
        assert_eq!(info.family, SidereonEngineErrorFamily::GeoidLookup);
        let detail: serde_json::Value = serde_json::from_str(&payload).unwrap();
        assert_eq!(detail["error"]["kind"], "no_data");

        q.allow_gap = 1;
        assert_eq!(
            sidereon_geoid_grid_query(handle, &q, out.as_mut_ptr()),
            SidereonStatus::Ok
        );
        let out = out.assume_init();
        assert_eq!(out.has_value, 0);
        assert_eq!(out.value_m.to_bits(), 0.0_f64.to_bits());
        sidereon_geoid_grid_free(handle);
    }
}
