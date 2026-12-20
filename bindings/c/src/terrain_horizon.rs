use super::*;
use sidereon_core::terrain_horizon::{
    horizon_mask, HorizonCoveragePolicy, HorizonEarthModel, HorizonMask, HorizonMaskError,
    HorizonMaskOptions, HorizonSector, HorizonStation, HorizonVerdict, TerrainSource,
    UnknownHorizonReason,
};

/// Station coordinates accepted by the terrain horizon calculator.
#[repr(u32)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub enum SidereonHorizonStationKind {
    Itrf = 0,
    Geodetic = 1,
    TerrainSurfaceRad = 2,
    TerrainSurfaceDeg = 3,
}

/// Interpret coordinates as XYZ metres for ITRF, or latitude, longitude and
/// ellipsoidal height for geodetic. Terrain stations use only the first two
/// coordinates, with angular units selected by kind.
#[repr(C)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub struct SidereonHorizonStation {
    /// SidereonHorizonStationKind code.
    pub kind: u32,
    pub coordinates: [f64; 3],
}

#[repr(u32)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub enum SidereonHorizonCoveragePolicy {
    RequireComplete = 0,
    AllowPartial = 1,
}

/// Initialize with sidereon_horizon_mask_options_v1_default. Use at most one
/// geoid handle, or leave both null to use the embedded one-degree EGM96.
#[repr(C)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub struct SidereonHorizonMaskOptionsV1 {
    pub azimuth_step_deg: f64,
    pub min_range_m: f64,
    pub max_range_m: f64,
    pub range_step_m: f64,
    pub antenna_height_m: f64,
    /// SidereonDtedInterpolation code.
    pub interpolation: u32,
    /// SidereonHorizonCoveragePolicy code.
    pub coverage: u32,
    pub geoid_grid: *const SidereonGeoidGrid,
    pub egm96_fifteen_minute: *const SidereonEgm96FifteenMinuteGeoid,
}

#[no_mangle]
pub extern "C" fn sidereon_horizon_mask_options_v1_default() -> SidereonHorizonMaskOptionsV1 {
    let defaults = HorizonMaskOptions::default();
    SidereonHorizonMaskOptionsV1 {
        azimuth_step_deg: defaults.azimuth_step_deg,
        min_range_m: defaults.min_range_m,
        max_range_m: defaults.max_range_m,
        range_step_m: defaults.range_step_m,
        antenna_height_m: defaults.antenna_height_m,
        interpolation: SidereonDtedInterpolation::Bilinear as u32,
        coverage: SidereonHorizonCoveragePolicy::RequireComplete as u32,
        geoid_grid: ptr::null(),
        egm96_fifteen_minute: ptr::null(),
    }
}

/// An immutable terrain horizon, independent of the terrain and geoid handles
/// used at construction. Release with sidereon_horizon_mask_free.
pub struct SidereonHorizonMask {
    inner: HorizonMask,
}

#[repr(u32)]
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidereonHorizonSectorStatus {
    Known = 0,
    AllSamplesVoid = 1,
    MissingTile = 2,
    GeoidNoData = 3,
    Unknown = 255,
}

#[repr(C)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub struct SidereonHorizonSector {
    pub azimuth_rad: f64,
    pub azimuth_deg: f64,
    pub status: SidereonHorizonSectorStatus,
    /// Elevation and ranges are present only when status is Known.
    pub elevation_rad: f64,
    pub range_m: f64,
    pub horizontal_range_m: f64,
    /// Tile indices are present only when status is MissingTile.
    pub lat_index: i32,
    pub lon_index: i32,
}

impl From<&HorizonSector> for SidereonHorizonSector {
    fn from(value: &HorizonSector) -> Self {
        use SidereonHorizonSectorStatus as Status;
        let mut sector = Self {
            azimuth_rad: value.azimuth_rad,
            azimuth_deg: value.azimuth_deg,
            status: Status::Unknown,
            elevation_rad: 0.0,
            range_m: 0.0,
            horizontal_range_m: 0.0,
            lat_index: 0,
            lon_index: 0,
        };
        if let Some(point) = value.status.limiting_point() {
            sector.status = Status::Known;
            sector.elevation_rad = point.elevation_rad;
            sector.range_m = point.range_m;
            sector.horizontal_range_m = point.horizontal_range_m;
        } else {
            sector.status = match value.status.unknown_reason() {
                Some(UnknownHorizonReason::AllSamplesVoid) => Status::AllSamplesVoid,
                Some(UnknownHorizonReason::MissingTile {
                    lat_index,
                    lon_index,
                }) => {
                    sector.lat_index = lat_index;
                    sector.lon_index = lon_index;
                    Status::MissingTile
                }
                Some(UnknownHorizonReason::GeoidNoData) => Status::GeoidNoData,
                _ => Status::Unknown,
            };
        }
        sector
    }
}

#[repr(u32)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub enum SidereonHorizonVerdict {
    Blocked = 0,
    Clear = 1,
    Unknown = 2,
}

impl From<HorizonVerdict> for SidereonHorizonVerdict {
    fn from(value: HorizonVerdict) -> Self {
        match value {
            HorizonVerdict::Blocked => Self::Blocked,
            HorizonVerdict::Clear => Self::Clear,
            _ => Self::Unknown,
        }
    }
}

#[repr(u32)]
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidereonHorizonMaskErrorKind {
    None = 0,
    InvalidInput = 1,
    UndefinedLocalFrame = 2,
    MissingTile = 3,
    Terrain = 4,
    StationElevationUnavailable = 5,
    GeoidNoData = 6,
    StationGeoidNoData = 7,
    SampleCountOverflow = 8,
    CoincidentSample = 9,
    NonFiniteSample = 10,
    Unknown = 255,
}

thread_local! {
    static LAST_HORIZON_ERROR: std::cell::Cell<SidereonHorizonMaskErrorKind> =
        const { std::cell::Cell::new(SidereonHorizonMaskErrorKind::None) };
}

fn horizon_error(op: &str, error: HorizonMaskError) -> SidereonStatus {
    use SidereonHorizonMaskErrorKind as Kind;
    let kind = match &error {
        HorizonMaskError::InvalidInput { .. } => Kind::InvalidInput,
        HorizonMaskError::UndefinedLocalFrame => Kind::UndefinedLocalFrame,
        HorizonMaskError::MissingTile { .. } => Kind::MissingTile,
        HorizonMaskError::Terrain(nested)
        | HorizonMaskError::StationElevationUnavailable(nested) => {
            crate::terrain::record_terrain_lookup_error(op, nested);
            match error {
                HorizonMaskError::Terrain(_) => Kind::Terrain,
                _ => Kind::StationElevationUnavailable,
            }
        }
        HorizonMaskError::GeoidNoData { .. } => Kind::GeoidNoData,
        HorizonMaskError::StationGeoidNoData { .. } => Kind::StationGeoidNoData,
        HorizonMaskError::SampleCountOverflow { .. } => Kind::SampleCountOverflow,
        HorizonMaskError::CoincidentSample { .. } => Kind::CoincidentSample,
        HorizonMaskError::NonFiniteSample { .. } => Kind::NonFiniteSample,
        _ => Kind::Unknown,
    };
    LAST_HORIZON_ERROR.set(kind);
    set_last_error(format!("{op}: {error}"));
    SidereonStatus::InvalidArgument
}

/// Return the last engine horizon error on this thread. The main error
/// message carries the coordinates and sample details. Terrain errors also
/// populate sidereon_last_terrain_lookup_error.
#[no_mangle]
pub extern "C" fn sidereon_last_horizon_mask_error_kind() -> SidereonHorizonMaskErrorKind {
    LAST_HORIZON_ERROR.get()
}

fn invalid_horizon_argument(op: &str, arg: &str) -> SidereonStatus {
    LAST_HORIZON_ERROR.set(SidereonHorizonMaskErrorKind::InvalidInput);
    set_last_error(format!("{op}: invalid {arg}"));
    SidereonStatus::InvalidArgument
}

fn station_from_c(
    op: &str,
    value: SidereonHorizonStation,
) -> Result<HorizonStation, SidereonStatus> {
    let [a, b, c] = value.coordinates;
    use SidereonHorizonStationKind as Kind;
    match value.kind {
        x if x == Kind::Itrf as u32 => ItrfPositionM::new(a, b, c)
            .map(HorizonStation::from)
            .map_err(|_| invalid_horizon_argument(op, "ITRF station")),
        x if x == Kind::Geodetic as u32 => Wgs84Geodetic::new(a, b, c)
            .map(HorizonStation::from)
            .map_err(|_| invalid_horizon_argument(op, "geodetic station")),
        x if x == Kind::TerrainSurfaceRad as u32 => {
            HorizonStation::terrain_surface_rad(a, b).map_err(|e| horizon_error(op, e))
        }
        x if x == Kind::TerrainSurfaceDeg as u32 => {
            HorizonStation::terrain_surface_deg(a, b).map_err(|e| horizon_error(op, e))
        }
        _ => Err(invalid_horizon_argument(op, "station kind")),
    }
}

unsafe fn compute_horizon(
    op: &str,
    terrain: impl TerrainSource,
    station: SidereonHorizonStation,
    options: *const SidereonHorizonMaskOptionsV1,
    out: *mut *mut SidereonHorizonMask,
) -> SidereonStatus {
    let station = c_try!(station_from_c(op, station));
    let mut converted = HorizonMaskOptions::default();
    if let Some(options) = options.as_ref() {
        converted.azimuth_step_deg = options.azimuth_step_deg;
        converted.min_range_m = options.min_range_m;
        converted.max_range_m = options.max_range_m;
        converted.range_step_m = options.range_step_m;
        converted.antenna_height_m = options.antenna_height_m;
        converted.interpolation = match options.interpolation {
            0 => DtedInterpolation::NearestPosting,
            1 => DtedInterpolation::Bilinear,
            _ => return invalid_horizon_argument(op, "DTED interpolation"),
        };
        converted.coverage = match options.coverage {
            0 => HorizonCoveragePolicy::RequireComplete,
            1 => HorizonCoveragePolicy::AllowPartial,
            _ => return invalid_horizon_argument(op, "coverage policy"),
        };
        converted.earth_model = match (
            options.geoid_grid.as_ref(),
            options.egm96_fifteen_minute.as_ref(),
        ) {
            (Some(grid), None) => HorizonEarthModel::Wgs84GeoidGrid(&grid.inner),
            (None, Some(geoid)) => HorizonEarthModel::Wgs84Egm96FifteenMinute(&geoid.inner),
            (None, None) => HorizonEarthModel::Wgs84Egm96OneDegree,
            (Some(_), Some(_)) => return invalid_horizon_argument(op, "geoid handles"),
        };
    }
    let inner =
        c_try!(horizon_mask(terrain, station, &converted).map_err(|e| horizon_error(op, e)));
    *out = Box::into_raw(Box::new(SidereonHorizonMask { inner }));
    SidereonStatus::Ok
}

/// Compute a mask from a DTED terrain directory. NULL options use defaults.
/// The terrain handle requires exclusive access during this call.
#[no_mangle]
pub unsafe extern "C" fn sidereon_terrain_horizon_from_dted(
    terrain: *mut SidereonDtedTerrain,
    station: SidereonHorizonStation,
    options: *const SidereonHorizonMaskOptionsV1,
    out: *mut *mut SidereonHorizonMask,
) -> SidereonStatus {
    const OP: &str = "sidereon_terrain_horizon_from_dted";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        LAST_HORIZON_ERROR.set(SidereonHorizonMaskErrorKind::None);
        let out = c_try!(require_out(out, OP, "out"));
        *out = ptr::null_mut();
        let terrain = c_try!(require_mut(terrain, OP, "terrain"));
        compute_horizon(OP, &mut terrain.inner, station, options, out)
    })
}

/// Compute a mask from a memory-mapped terrain store. NULL options use defaults.
#[no_mangle]
pub unsafe extern "C" fn sidereon_terrain_horizon_from_mmap(
    terrain: *const SidereonMmapTerrain,
    station: SidereonHorizonStation,
    options: *const SidereonHorizonMaskOptionsV1,
    out: *mut *mut SidereonHorizonMask,
) -> SidereonStatus {
    const OP: &str = "sidereon_terrain_horizon_from_mmap";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        LAST_HORIZON_ERROR.set(SidereonHorizonMaskErrorKind::None);
        let out = c_try!(require_out(out, OP, "out"));
        *out = ptr::null_mut();
        let terrain = c_try!(require_ref(terrain, OP, "terrain"));
        compute_horizon(OP, &terrain.inner, station, options, out)
    })
}

/// Copy sectors in ascending azimuth order using the variable-length output contract.
#[no_mangle]
pub unsafe extern "C" fn sidereon_horizon_mask_sectors(
    mask: *const SidereonHorizonMask,
    out: *mut SidereonHorizonSector,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_horizon_mask_sectors";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let mask = c_try!(require_ref(mask, OP, "mask"));
        let values: Vec<_> = mask
            .inner
            .sectors()
            .iter()
            .map(SidereonHorizonSector::from)
            .collect();
        c_try!(copy_prefix_to_c(
            OP,
            "out",
            &values,
            out,
            len,
            out_written,
            out_required
        ));
        SidereonStatus::Ok
    })
}

/// Query the nearest sector. Pass 0 for radians or 1 for degrees.
#[no_mangle]
pub unsafe extern "C" fn sidereon_horizon_mask_sector_at_azimuth(
    mask: *const SidereonHorizonMask,
    azimuth: f64,
    degrees: u8,
    out: *mut SidereonHorizonSector,
) -> SidereonStatus {
    const OP: &str = "sidereon_horizon_mask_sector_at_azimuth";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        LAST_HORIZON_ERROR.set(SidereonHorizonMaskErrorKind::None);
        let mask = c_try!(require_ref(mask, OP, "mask"));
        let out = c_try!(require_out(out, OP, "out"));
        let result = match degrees {
            0 => mask.inner.sector_at_azimuth_rad(azimuth),
            1 => mask.inner.sector_at_azimuth_deg(azimuth),
            _ => return invalid_horizon_argument(OP, "degrees flag"),
        };
        *out = c_try!(result.map_err(|e| horizon_error(OP, e))).into();
        SidereonStatus::Ok
    })
}

/// Classify a look direction. Pass 0 for radians or 1 for degrees.
#[no_mangle]
pub unsafe extern "C" fn sidereon_horizon_mask_verdict(
    mask: *const SidereonHorizonMask,
    azimuth: f64,
    elevation: f64,
    degrees: u8,
    out: *mut SidereonHorizonVerdict,
) -> SidereonStatus {
    const OP: &str = "sidereon_horizon_mask_verdict";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        LAST_HORIZON_ERROR.set(SidereonHorizonMaskErrorKind::None);
        let mask = c_try!(require_ref(mask, OP, "mask"));
        let out = c_try!(require_out(out, OP, "out"));
        let result = match degrees {
            0 => mask.inner.verdict_rad(azimuth, elevation),
            1 => mask.inner.verdict_deg(azimuth, elevation),
            _ => return invalid_horizon_argument(OP, "degrees flag"),
        };
        *out = c_try!(result.map_err(|e| horizon_error(OP, e))).into();
        SidereonStatus::Ok
    })
}

/// Classify an ITRF target given in metres.
#[no_mangle]
pub unsafe extern "C" fn sidereon_horizon_mask_verdict_for_target(
    mask: *const SidereonHorizonMask,
    x_m: f64,
    y_m: f64,
    z_m: f64,
    out: *mut SidereonHorizonVerdict,
) -> SidereonStatus {
    const OP: &str = "sidereon_horizon_mask_verdict_for_target";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        LAST_HORIZON_ERROR.set(SidereonHorizonMaskErrorKind::None);
        let mask = c_try!(require_ref(mask, OP, "mask"));
        let out = c_try!(require_out(out, OP, "out"));
        let target = c_try!(ItrfPositionM::new(x_m, y_m, z_m)
            .map_err(|_| invalid_horizon_argument(OP, "ITRF target")));
        *out = c_try!(mask
            .inner
            .verdict_for_target(target)
            .map_err(|e| horizon_error(OP, e)))
        .into();
        SidereonStatus::Ok
    })
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_horizon_mask_free(mask: *mut SidereonHorizonMask) {
    free_boxed(mask);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terrain_horizon_dted_sectors_match_engine() {
        let root =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/dted/tiles");
        let mut terrain = SidereonDtedTerrain {
            inner: DtedTerrain::new(&root),
        };
        let station = SidereonHorizonStation {
            kind: SidereonHorizonStationKind::TerrainSurfaceDeg as u32,
            coordinates: [36.5, -105.5, 0.0],
        };
        let mut options = sidereon_horizon_mask_options_v1_default();
        options.azimuth_step_deg = 90.0;
        options.max_range_m = 1200.0;
        let mut core_options = HorizonMaskOptions::default();
        core_options.azimuth_step_deg = options.azimuth_step_deg;
        core_options.max_range_m = options.max_range_m;
        let expected = horizon_mask(
            &mut DtedTerrain::new(&root),
            HorizonStation::terrain_surface_deg(36.5, -105.5).unwrap(),
            &core_options,
        )
        .unwrap();
        let mut mask = ptr::null_mut();
        unsafe {
            assert_eq!(
                sidereon_terrain_horizon_from_dted(&mut terrain, station, &options, &mut mask),
                SidereonStatus::Ok
            );
            let (mut written, mut required) = (0, 0);
            assert_eq!(
                sidereon_horizon_mask_sectors(
                    mask,
                    ptr::null_mut(),
                    0,
                    &mut written,
                    &mut required
                ),
                SidereonStatus::Ok
            );
            assert_eq!((written, required), (0, expected.len()));
            let mut sectors = Vec::with_capacity(required);
            assert_eq!(
                sidereon_horizon_mask_sectors(
                    mask,
                    sectors.as_mut_ptr(),
                    required,
                    &mut written,
                    &mut required
                ),
                SidereonStatus::Ok
            );
            sectors.set_len(written);
            sidereon_horizon_mask_free(mask);
            for (actual, expected) in sectors.iter().zip(expected.sectors()) {
                let point = expected.status.limiting_point().unwrap();
                assert_eq!(actual.status, SidereonHorizonSectorStatus::Known);
                assert_eq!(actual.azimuth_rad.to_bits(), expected.azimuth_rad.to_bits());
                assert_eq!(actual.azimuth_deg.to_bits(), expected.azimuth_deg.to_bits());
                assert_eq!(
                    actual.elevation_rad.to_bits(),
                    point.elevation_rad.to_bits()
                );
                assert_eq!(actual.range_m.to_bits(), point.range_m.to_bits());
                assert_eq!(
                    actual.horizontal_range_m.to_bits(),
                    point.horizontal_range_m.to_bits()
                );
            }
        }
    }
}

#[test]
fn terrain_horizon_geoid_gaps_preserve_policy() {
    use sidereon_core::geoid::GeoidGridSpec;
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/dted/tiles");
    let mut terrain = SidereonDtedTerrain {
        inner: DtedTerrain::new(&root),
    };
    let grid = SidereonGeoidGrid {
        inner: GeoidGrid::from_samples(
            &GeoidGridSpec::new(36.0, -106.0, 1.0, 1.0, 2, 2),
            &[0.0, -999.0, 0.0, 0.0],
            Some(-999.0),
        )
        .unwrap(),
    };
    let station = SidereonHorizonStation {
        kind: SidereonHorizonStationKind::Geodetic as u32,
        coordinates: [36.5_f64.to_radians(), -105.5_f64.to_radians(), 4000.0],
    };
    let mut options = sidereon_horizon_mask_options_v1_default();
    options.azimuth_step_deg = 90.0;
    options.max_range_m = 500.0;
    options.geoid_grid = &grid;
    let mut mask = ptr::null_mut();
    unsafe {
        assert_eq!(
            sidereon_terrain_horizon_from_dted(&mut terrain, station, &options, &mut mask),
            SidereonStatus::InvalidArgument
        );
        assert_eq!(
            sidereon_last_horizon_mask_error_kind(),
            SidereonHorizonMaskErrorKind::GeoidNoData
        );
        assert!(mask.is_null());
        options.coverage = SidereonHorizonCoveragePolicy::AllowPartial as u32;
        assert_eq!(
            sidereon_terrain_horizon_from_dted(&mut terrain, station, &options, &mut mask),
            SidereonStatus::Ok
        );
        let mut sector = std::mem::MaybeUninit::uninit();
        assert_eq!(
            sidereon_horizon_mask_sector_at_azimuth(mask, 0.0, 1, sector.as_mut_ptr()),
            SidereonStatus::Ok
        );
        assert_eq!(
            sector.assume_init().status,
            SidereonHorizonSectorStatus::GeoidNoData
        );
        sidereon_horizon_mask_free(mask);
    }
}
