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
    inner: GeoidGrid,
    scaled: Option<ScaledGeoidGrid>,
}

struct ScaledGeoidGrid {
    grid: GeoidGrid,
    min: f64,
    max: f64,
}

impl ScaledGeoidGrid {
    fn for_samples(
        samples: impl Iterator<Item = f64>,
        build_scaled: impl FnOnce() -> Result<GeoidGrid, GeoidError>,
    ) -> Result<Option<Self>, GeoidError> {
        let (min, max) = samples.fold((f64::INFINITY, f64::NEG_INFINITY), |(min, max), value| {
            (min.min(value), max.max(value))
        });
        // A convex sum of samples below this bound has room for rounding.
        if min >= -f64::MAX / 2.0 && max <= f64::MAX / 2.0 {
            return Ok(None);
        }
        Ok(Some(Self {
            grid: build_scaled()?,
            min,
            max,
        }))
    }
}

fn scaled_geoid_from_text(text: &str) -> Result<Option<ScaledGeoidGrid>, GeoidError> {
    use std::fmt::Write;

    // The grid has already been validated. Preserve the header tokens and
    // let the same parser build the grid with rescaled samples.
    let tokens = || {
        text.lines()
            .flat_map(|line| line.split('#').next().unwrap_or("").split_whitespace())
    };
    let samples = || tokens().skip(6).map(|token| token.parse::<f64>().unwrap());
    ScaledGeoidGrid::for_samples(samples(), || {
        let mut scaled = tokens().take(6).collect::<Vec<_>>().join(" ");
        for value in samples() {
            write!(scaled, " {}", value * 0.25).unwrap();
        }
        GeoidGrid::from_text(&scaled)
    })
}

impl SidereonGeoidGrid {
    fn from_bounded_grid(inner: GeoidGrid) -> Self {
        Self {
            inner,
            scaled: None,
        }
    }

    fn recover_undulation(&self, value: f64, evaluate: impl FnOnce(&GeoidGrid) -> f64) -> f64 {
        match &self.scaled {
            Some(scaled) if !value.is_finite() => {
                // A bilinear average is bounded by its samples. Clamp any
                // rounding overshoot at the finite endpoints after rescaling.
                (4.0 * evaluate(&scaled.grid)).clamp(scaled.min, scaled.max)
            }
            _ => value,
        }
    }

    fn undulation(&self, evaluate: impl Fn(&GeoidGrid) -> f64) -> f64 {
        self.recover_undulation(evaluate(&self.inner), evaluate)
    }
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
            let map_error = |err| map_geoid_error("sidereon_geoid_grid_from_text", err);
            let inner = c_try!(GeoidGrid::from_text(text).map_err(map_error));
            let scaled = c_try!(scaled_geoid_from_text(text).map_err(map_error));
            write_boxed_handle(out_grid, SidereonGeoidGrid { inner, scaled });
            SidereonStatus::Ok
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
                    write_boxed_handle(out_grid, SidereonGeoidGrid::from_bounded_grid(inner));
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
        let make_grid = |samples| {
            GeoidGrid::new(
                lat_min_deg,
                lon_min_deg,
                dlat_deg,
                dlon_deg,
                n_lat,
                n_lon,
                samples,
            )
        };
        let map_error = |err| map_geoid_error("sidereon_geoid_grid_new", err);
        let inner = c_try!(make_grid(values.to_vec()).map_err(map_error));
        let scaled = c_try!(ScaledGeoidGrid::for_samples(values.iter().copied(), || {
            make_grid(values.iter().map(|v| v * 0.25).collect())
        })
        .map_err(map_error));
        write_boxed_handle(out_grid, SidereonGeoidGrid { inner, scaled });
        SidereonStatus::Ok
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
                grid.undulation(|grid| grid.undulation_deg(lat_deg, lon_deg))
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
                grid.undulation(|grid| grid.undulation_rad(lat_rad, lon_rad))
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
                    let value = grid.recover_undulation(value, |scaled| {
                        scaled
                            .undulation_proj_rad(lat_rad, lon_rad, arithmetic)
                            .unwrap_or(f64::NAN)
                    });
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

#[no_mangle]
pub unsafe extern "C" fn sidereon_egm96_undulations_rad(
    points: *const SidereonGeoidPoint,
    point_count: usize,
    out: *mut f64,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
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
                    write_boxed_handle(out_grid, SidereonGeoidGrid::from_bounded_grid(inner));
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
                    write_boxed_handle(out_grid, SidereonGeoidGrid::from_bounded_grid(inner));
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
                    write_boxed_handle(out_grid, SidereonGeoidGrid::from_bounded_grid(inner));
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
            let values: Vec<_> = points
                .iter()
                .map(|&(lat, lon)| grid.undulation(|inner| inner.undulation_rad(lat, lon)))
                .collect();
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
            let values: Vec<_> = points
                .iter()
                .map(|&(lat, lon)| grid.undulation(|inner| inner.undulation_deg(lat, lon)))
                .collect();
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
                ellipsoidal_height_m
                    - grid.undulation(|inner| inner.undulation_rad(lat_rad, lon_rad))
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
            let value = grid
                .inner
                .ellipsoidal_height_rad(orthometric_height_m, lat_rad, lon_rad);
            let height = if value.is_finite() {
                value
            } else {
                let undulation = grid.recover_undulation(
                    grid.inner.ellipsoidal_height_rad(0.0, lat_rad, lon_rad),
                    |scaled| scaled.ellipsoidal_height_rad(0.0, lat_rad, lon_rad),
                );
                orthometric_height_m + undulation
            };
            *out = c_try!(checked_geoid_value(
                "sidereon_geoid_grid_ellipsoidal_height_rad",
                height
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
    fn geoid_grid_recovers_finite_extreme_interpolation() {
        unsafe {
            for peak in [f64::MAX, -f64::MAX] {
                let mut grid = ptr::null_mut();
                let values = [peak; 4];
                assert_eq!(
                    sidereon_geoid_grid_new(
                        0.0,
                        0.0,
                        1.0,
                        1.0,
                        2,
                        2,
                        values.as_ptr(),
                        4,
                        &mut grid
                    ),
                    SidereonStatus::Ok
                );
                let deg = 0.2_f64;
                let rad = deg.to_radians();
                let mut out = 0.0_f64;
                for (coord, scalar, batch) in [
                    (
                        deg,
                        sidereon_geoid_grid_undulation_deg as unsafe extern "C" fn(_, _, _, _) -> _,
                        sidereon_geoid_grid_undulations_deg
                            as unsafe extern "C" fn(_, _, _, _, _, _, _) -> _,
                    ),
                    (
                        rad,
                        sidereon_geoid_grid_undulation_rad,
                        sidereon_geoid_grid_undulations_rad,
                    ),
                ] {
                    assert_eq!(scalar(grid, coord, coord, &mut out), SidereonStatus::Ok);
                    // Bilinear weights sum to one, so a constant grid stays constant.
                    assert_eq!(out.to_bits(), peak.to_bits());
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
                    assert_eq!(out.to_bits(), peak.to_bits());
                }
                assert_eq!(
                    sidereon_geoid_grid_orthometric_height_rad(grid, 0.0, rad, rad, &mut out),
                    SidereonStatus::Ok
                );
                assert_eq!(out.to_bits(), (-peak).to_bits());
                assert_eq!(
                    sidereon_geoid_grid_ellipsoidal_height_rad(grid, 0.0, rad, rad, &mut out),
                    SidereonStatus::Ok
                );
                assert_eq!(out.to_bits(), peak.to_bits());
                let mut error = proj_vgridshift_no_error();
                assert_eq!(
                    sidereon_geoid_grid_undulation_proj_rad(
                        grid,
                        rad,
                        rad,
                        SidereonProjVgridshiftArithmetic::SeparateMultiplyAdd as u32,
                        &mut error,
                        &mut out,
                    ),
                    SidereonStatus::Ok
                );
                assert_eq!(out.to_bits(), peak.to_bits());
                sidereon_geoid_grid_free(grid);

                let text =
                    format!("0 0 1 1 2 2 # origin and dimensions\n{peak} {peak}\n{peak} {peak}");
                assert_eq!(
                    sidereon_geoid_grid_from_text(text.as_ptr(), text.len(), &mut grid),
                    SidereonStatus::Ok
                );
                assert_eq!(
                    sidereon_geoid_grid_undulation_rad(grid, rad, rad, &mut out),
                    SidereonStatus::Ok
                );
                assert_eq!(out.to_bits(), peak.to_bits());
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
