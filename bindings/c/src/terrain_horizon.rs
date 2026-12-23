use super::*;
use crate::engine_error::{
    core_error_value, engine_error_operation_boundary, engine_f64, record_engine_error,
    SidereonEngineErrorFamily,
};
use serde_json::{json, Value};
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
        interpolation: match defaults.interpolation {
            sidereon_core::terrain::DtedInterpolation::NearestPosting => {
                SidereonDtedInterpolation::NearestPosting
            }
            sidereon_core::terrain::DtedInterpolation::Bilinear => {
                SidereonDtedInterpolation::Bilinear
            }
        } as u32,
        coverage: match defaults.coverage {
            HorizonCoveragePolicy::RequireComplete => {
                SidereonHorizonCoveragePolicy::RequireComplete
            }
            _ => SidereonHorizonCoveragePolicy::AllowPartial,
        } as u32,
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

fn horizon_operation_boundary<T>(op: &str, panic_value: T, body: impl FnOnce() -> T) -> T {
    crate::terrain::reset_terrain_lookup_error();
    engine_error_operation_boundary(op, panic_value, body)
}

fn horizon_mask_error_value(error: &HorizonMaskError) -> Value {
    match error {
        HorizonMaskError::InvalidInput { field, reason } => json!({
            "kind": "invalid_input",
            "fields": {"field": field, "reason": reason},
        }),
        HorizonMaskError::UndefinedLocalFrame => json!({
            "kind": "undefined_local_frame",
            "fields": {},
        }),
        HorizonMaskError::MissingTile {
            lat_index,
            lon_index,
            azimuth_deg,
            horizontal_range_m,
        } => json!({
            "kind": "missing_tile",
            "fields": {
                "lat_index": lat_index,
                "lon_index": lon_index,
                "azimuth_deg": engine_f64(*azimuth_deg),
                "horizontal_range_m": engine_f64(*horizontal_range_m),
            },
        }),
        HorizonMaskError::Terrain(nested) => json!({
            "kind": "terrain",
            "fields": {"cause": core_error_value(nested)},
        }),
        HorizonMaskError::StationElevationUnavailable(nested) => json!({
            "kind": "station_elevation_unavailable",
            "fields": {"cause": core_error_value(nested)},
        }),
        HorizonMaskError::GeoidNoData {
            lat_deg,
            lon_deg,
            azimuth_deg,
            horizontal_range_m,
        } => json!({
            "kind": "geoid_no_data",
            "fields": {
                "lat_deg": engine_f64(*lat_deg),
                "lon_deg": engine_f64(*lon_deg),
                "azimuth_deg": engine_f64(*azimuth_deg),
                "horizontal_range_m": engine_f64(*horizontal_range_m),
            },
        }),
        HorizonMaskError::StationGeoidNoData { lat_deg, lon_deg } => json!({
            "kind": "station_geoid_no_data",
            "fields": {
                "lat_deg": engine_f64(*lat_deg),
                "lon_deg": engine_f64(*lon_deg),
            },
        }),
        HorizonMaskError::SampleCountOverflow {
            sector_count,
            range_count,
        } => json!({
            "kind": "sample_count_overflow",
            "fields": {
                "sector_count": sector_count,
                "range_count": range_count,
            },
        }),
        HorizonMaskError::CoincidentSample {
            azimuth_deg,
            horizontal_range_m,
        } => json!({
            "kind": "coincident_sample",
            "fields": {
                "azimuth_deg": engine_f64(*azimuth_deg),
                "horizontal_range_m": engine_f64(*horizontal_range_m),
            },
        }),
        HorizonMaskError::NonFiniteSample {
            azimuth_deg,
            horizontal_range_m,
            reason,
        } => json!({
            "kind": "non_finite_sample",
            "fields": {
                "azimuth_deg": engine_f64(*azimuth_deg),
                "horizontal_range_m": engine_f64(*horizontal_range_m),
                "reason": reason,
            },
        }),
        other => json!({
            "kind": "unknown",
            "fields": {"message": other.to_string()},
        }),
    }
}

fn horizon_error(op: &str, error: HorizonMaskError) -> SidereonStatus {
    match &error {
        HorizonMaskError::Terrain(nested)
        | HorizonMaskError::StationElevationUnavailable(nested) => {
            crate::terrain::record_terrain_lookup_error(op, nested);
        }
        _ => {}
    }
    record_engine_error(
        SidereonEngineErrorFamily::HorizonMask,
        op,
        horizon_mask_error_value(&error),
    );
    set_last_error(format!("{op}: {error}"));
    SidereonStatus::InvalidArgument
}

fn invalid_horizon_argument(op: &str, arg: &str) -> SidereonStatus {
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
        let interpolation = match options.interpolation {
            0 => DtedInterpolation::NearestPosting,
            1 => DtedInterpolation::Bilinear,
            _ => return invalid_horizon_argument(op, "DTED interpolation"),
        };
        let coverage = match options.coverage {
            0 => HorizonCoveragePolicy::RequireComplete,
            1 => HorizonCoveragePolicy::AllowPartial,
            _ => return invalid_horizon_argument(op, "coverage policy"),
        };
        let earth_model = match (
            options.geoid_grid.as_ref(),
            options.egm96_fifteen_minute.as_ref(),
        ) {
            (Some(grid), None) => HorizonEarthModel::Wgs84GeoidGrid(&grid.inner),
            (None, Some(geoid)) => HorizonEarthModel::Wgs84Egm96FifteenMinute(&geoid.inner),
            (None, None) => HorizonEarthModel::Wgs84Egm96OneDegree,
            (Some(_), Some(_)) => return invalid_horizon_argument(op, "geoid handles"),
        };
        converted = converted
            .with_azimuth_step_deg(options.azimuth_step_deg)
            .with_min_range_m(options.min_range_m)
            .with_max_range_m(options.max_range_m)
            .with_range_step_m(options.range_step_m)
            .with_antenna_height_m(options.antenna_height_m)
            .with_interpolation(interpolation)
            .with_coverage(coverage)
            .with_earth_model(earth_model);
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
    horizon_operation_boundary(OP, SidereonStatus::Panic, || {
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
    horizon_operation_boundary(OP, SidereonStatus::Panic, || {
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
    clear_outputs!([out_written, out_required; out => len], [mask]);
    horizon_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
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
    clear_outputs!([out], [mask]);
    horizon_operation_boundary(OP, SidereonStatus::Panic, || {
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
    clear_outputs!([out], [mask]);
    horizon_operation_boundary(OP, SidereonStatus::Panic, || {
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
    clear_outputs!([out], [mask]);
    horizon_operation_boundary(OP, SidereonStatus::Panic, || {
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
        let (info, payload) = crate::engine_error::snapshot_engine_error_for_test().unwrap();
        assert_eq!(info.family, SidereonEngineErrorFamily::HorizonMask);
        let detail: serde_json::Value = serde_json::from_str(&payload).unwrap();
        assert_eq!(detail["error"]["kind"], "geoid_no_data");
        assert!(detail["error"]["fields"]["lat_deg"].is_object());
        assert!(detail["error"]["fields"]["lon_deg"].is_object());
        assert!(detail["error"]["fields"]["azimuth_deg"].is_object());
        assert!(detail["error"]["fields"]["horizontal_range_m"].is_object());
        assert!(mask.is_null());
        options.coverage = SidereonHorizonCoveragePolicy::AllowPartial as u32;
        assert_eq!(
            sidereon_terrain_horizon_from_dted(&mut terrain, station, &options, &mut mask),
            SidereonStatus::Ok
        );
        assert!(crate::engine_error::snapshot_engine_error_for_test().is_none());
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

#[test]
fn terrain_horizon_errors_record_engine_family_and_clear_stale_state() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/dted/tiles");
    let mut terrain = SidereonDtedTerrain {
        inner: DtedTerrain::new(&root),
    };
    let mut options = sidereon_horizon_mask_options_v1_default();
    options.azimuth_step_deg = 90.0;
    options.max_range_m = 500.0;

    // 1. Station on a missing tile populates HorizonMask AND LAST_TERRAIN_LOOKUP_ERROR.
    let off_tile_station = SidereonHorizonStation {
        kind: SidereonHorizonStationKind::TerrainSurfaceDeg as u32,
        coordinates: [10.5, 10.5, 0.0],
    };
    let mut mask = ptr::null_mut();
    unsafe {
        assert_eq!(
            sidereon_terrain_horizon_from_dted(&mut terrain, off_tile_station, &options, &mut mask),
            SidereonStatus::InvalidArgument
        );
        let (info, payload) = crate::engine_error::snapshot_engine_error_for_test().unwrap();
        assert_eq!(info.family, SidereonEngineErrorFamily::HorizonMask);
        let detail: serde_json::Value = serde_json::from_str(&payload).unwrap();
        assert_eq!(detail["error"]["kind"], "station_elevation_unavailable");
        assert!(detail["error"]["fields"]["cause"].is_object());
        let mut lookup_err = std::mem::MaybeUninit::uninit();
        assert_eq!(
            crate::terrain::sidereon_last_terrain_lookup_error(lookup_err.as_mut_ptr()),
            SidereonStatus::Ok
        );
        assert_eq!(
            lookup_err.assume_init().kind,
            SidereonTerrainLookupErrorKind::MissingTile
        );

        // 2. Early failure (null terrain) clears BOTH LAST_ENGINE_ERROR and LAST_TERRAIN_LOOKUP_ERROR.
        assert_eq!(
            sidereon_terrain_horizon_from_dted(
                ptr::null_mut(),
                off_tile_station,
                &options,
                &mut mask
            ),
            SidereonStatus::NullPointer
        );
        assert!(crate::engine_error::snapshot_engine_error_for_test().is_none());
        assert_eq!(
            crate::terrain::sidereon_last_terrain_lookup_error(lookup_err.as_mut_ptr()),
            SidereonStatus::Ok
        );
        assert_eq!(
            lookup_err.assume_init().kind,
            SidereonTerrainLookupErrorKind::None
        );

        // 3. MissingTile ray sample records structured tile/ray fields and clears lookup error.
        let edge_station = SidereonHorizonStation {
            kind: SidereonHorizonStationKind::Geodetic as u32,
            coordinates: [36.999_f64.to_radians(), -105.5_f64.to_radians(), 4000.0],
        };
        options.max_range_m = 5_000.0;
        assert_eq!(
            sidereon_terrain_horizon_from_dted(&mut terrain, edge_station, &options, &mut mask),
            SidereonStatus::InvalidArgument
        );
        let (info, payload) = crate::engine_error::snapshot_engine_error_for_test().unwrap();
        assert_eq!(info.family, SidereonEngineErrorFamily::HorizonMask);
        let detail: serde_json::Value = serde_json::from_str(&payload).unwrap();
        assert_eq!(detail["error"]["kind"], "missing_tile");
        assert_eq!(detail["error"]["fields"]["lat_index"], 37);
        assert_eq!(detail["error"]["fields"]["lon_index"], -106);
        assert!(detail["error"]["fields"]["azimuth_deg"].is_object());
        assert!(detail["error"]["fields"]["horizontal_range_m"].is_object());
        assert_eq!(
            crate::terrain::sidereon_last_terrain_lookup_error(lookup_err.as_mut_ptr()),
            SidereonStatus::Ok
        );
        assert_eq!(
            lookup_err.assume_init().kind,
            SidereonTerrainLookupErrorKind::None
        );

        // 4. Null mask on sidereon_horizon_mask_sectors clears engine error and zeroes counts.
        let (mut written, mut required) = (9, 9);
        assert_eq!(
            sidereon_horizon_mask_sectors(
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
    }
}

#[test]
fn terrain_horizon_mmap_stations_verdicts_and_partial_modes_match_engine() {
    use sidereon_core::terrain_store::{
        dted_tree_to_mmap_store, terrain_store_checksum64, MmapTerrain, TERRAIN_STORE_NULL_POSTING,
    };

    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/dted/tiles");
    let store_bytes = dted_tree_to_mmap_store(&root).unwrap();
    let mmap = SidereonMmapTerrain {
        inner: MmapTerrain::from_vec(store_bytes).unwrap(),
    };

    let mut opts = sidereon_horizon_mask_options_v1_default();
    opts.azimuth_step_deg = 90.0;
    opts.max_range_m = 1200.0;
    let mut core_opts = HorizonMaskOptions::default();
    core_opts.azimuth_step_deg = opts.azimuth_step_deg;
    core_opts.max_range_m = opts.max_range_m;

    // 1. MmapTerrain with TerrainSurfaceRad and Itrf station forms + verdicts (rad, deg, target).
    let rad_station = SidereonHorizonStation {
        kind: SidereonHorizonStationKind::TerrainSurfaceRad as u32,
        coordinates: [36.5_f64.to_radians(), -105.5_f64.to_radians(), 0.0],
    };
    let expected_rad = horizon_mask(
        &mmap.inner,
        HorizonStation::terrain_surface_rad(36.5_f64.to_radians(), -105.5_f64.to_radians())
            .unwrap(),
        &core_opts,
    )
    .unwrap();
    let itrf_pos = sidereon_core::frame::geodetic_to_itrf(
        Wgs84Geodetic::new(36.5_f64.to_radians(), -105.5_f64.to_radians(), 4000.0).unwrap(),
    )
    .unwrap();
    let itrf_station = SidereonHorizonStation {
        kind: SidereonHorizonStationKind::Itrf as u32,
        coordinates: itrf_pos.as_array(),
    };
    let expected_itrf =
        horizon_mask(&mmap.inner, HorizonStation::from(itrf_pos), &core_opts).unwrap();

    unsafe {
        for (station, expected) in [(rad_station, &expected_rad), (itrf_station, &expected_itrf)] {
            let mut mask = ptr::null_mut();
            assert_eq!(
                sidereon_terrain_horizon_from_mmap(&mmap, station, &opts, &mut mask),
                SidereonStatus::Ok
            );
            let mut sectors = vec![std::mem::zeroed::<SidereonHorizonSector>(); expected.len()];
            let (mut written, mut required) = (0, 0);
            assert_eq!(
                sidereon_horizon_mask_sectors(
                    mask,
                    sectors.as_mut_ptr(),
                    sectors.len(),
                    &mut written,
                    &mut required
                ),
                SidereonStatus::Ok
            );
            assert_eq!((written, required), (expected.len(), expected.len()));
            for (actual, exp) in sectors.iter().zip(expected.sectors()) {
                let pt = exp.status.limiting_point().unwrap();
                assert_eq!(actual.status, SidereonHorizonSectorStatus::Known);
                assert_eq!(actual.elevation_rad.to_bits(), pt.elevation_rad.to_bits());
                assert_eq!(actual.range_m.to_bits(), pt.range_m.to_bits());
                assert_eq!(
                    actual.horizontal_range_m.to_bits(),
                    pt.horizontal_range_m.to_bits()
                );
            }

            // Verdict in radians and degrees (both Blocked and Clear).
            let limit_el = expected.sectors()[0]
                .status
                .limiting_point()
                .unwrap()
                .elevation_rad;
            for (el_rad, degrees) in [
                (limit_el - 0.1, 0u8),
                (limit_el + 0.2, 0u8),
                ((limit_el - 0.1).to_degrees(), 1u8),
                ((limit_el + 0.2).to_degrees(), 1u8),
            ] {
                let mut verdict = std::mem::MaybeUninit::uninit();
                assert_eq!(
                    sidereon_horizon_mask_verdict(mask, 0.0, el_rad, degrees, verdict.as_mut_ptr()),
                    SidereonStatus::Ok
                );
                let exp_v = if degrees == 0 {
                    expected.verdict_rad(0.0, el_rad).unwrap()
                } else {
                    expected.verdict_deg(0.0, el_rad).unwrap()
                };
                assert_eq!(
                    verdict.assume_init() as u32,
                    SidereonHorizonVerdict::from(exp_v) as u32
                );
            }

            // Verdict for an ITRF target high overhead (Clear) and buried below station (Blocked).
            for target_h in [200_000.0, 100.0] {
                let target = sidereon_core::frame::geodetic_to_itrf(
                    Wgs84Geodetic::new(36.51_f64.to_radians(), -105.5_f64.to_radians(), target_h)
                        .unwrap(),
                )
                .unwrap();
                let [tx, ty, tz] = target.as_array();
                let mut verdict = std::mem::MaybeUninit::uninit();
                assert_eq!(
                    sidereon_horizon_mask_verdict_for_target(
                        mask,
                        tx,
                        ty,
                        tz,
                        verdict.as_mut_ptr()
                    ),
                    SidereonStatus::Ok
                );
                let exp_v = expected.verdict_for_target(target).unwrap();
                assert_eq!(
                    verdict.assume_init() as u32,
                    SidereonHorizonVerdict::from(exp_v) as u32
                );
            }
            sidereon_horizon_mask_free(mask);
        }

        // 2. AllowPartial with MissingTile records MissingTile status + tile indices + Unknown verdict.
        let mut partial_opts = opts;
        partial_opts.max_range_m = 5_000.0;
        partial_opts.coverage = SidereonHorizonCoveragePolicy::AllowPartial as u32;
        let edge_station = SidereonHorizonStation {
            kind: SidereonHorizonStationKind::Geodetic as u32,
            coordinates: [36.999_f64.to_radians(), -105.5_f64.to_radians(), 4000.0],
        };
        let mut mask = ptr::null_mut();
        assert_eq!(
            sidereon_terrain_horizon_from_mmap(&mmap, edge_station, &partial_opts, &mut mask),
            SidereonStatus::Ok
        );
        let mut north = std::mem::MaybeUninit::uninit();
        assert_eq!(
            sidereon_horizon_mask_sector_at_azimuth(mask, 0.0, 1, north.as_mut_ptr()),
            SidereonStatus::Ok
        );
        let north = north.assume_init();
        assert_eq!(north.status, SidereonHorizonSectorStatus::MissingTile);
        assert_eq!((north.lat_index, north.lon_index), (37, -106));
        let mut verdict = std::mem::MaybeUninit::uninit();
        assert_eq!(
            sidereon_horizon_mask_verdict(mask, 0.0, 0.5, 0, verdict.as_mut_ptr()),
            SidereonStatus::Ok
        );
        assert_eq!(
            verdict.assume_init() as u32,
            SidereonHorizonVerdict::Unknown as u32
        );
        sidereon_horizon_mask_free(mask);

        // 3. AllowPartial with AllSamplesVoid on a synthetic void-only MmapTerrain tile.
        let payload: Vec<u8> = [TERRAIN_STORE_NULL_POSTING; 4]
            .into_iter()
            .flat_map(i16::to_le_bytes)
            .collect();
        let data_offset = 4096usize;
        let mut raw = vec![0u8; data_offset + payload.len()];
        raw[..8].copy_from_slice(b"TMMAP001");
        raw[8..10].copy_from_slice(&1u16.to_le_bytes());
        raw[10] = 1;
        raw[12..16].copy_from_slice(&1u32.to_le_bytes());
        raw[16..24].copy_from_slice(&64u64.to_le_bytes());
        raw[24..32].copy_from_slice(&(data_offset as u64).to_le_bytes());
        let total = raw.len() as u64;
        raw[32..40].copy_from_slice(&total.to_le_bytes());
        let rec = &mut raw[64..64 + 80];
        rec[0..4].copy_from_slice(&36i32.to_le_bytes());
        rec[4..8].copy_from_slice(&(-106i32).to_le_bytes());
        rec[8..12].copy_from_slice(&2u32.to_le_bytes());
        rec[12..16].copy_from_slice(&2u32.to_le_bytes());
        rec[16..24].copy_from_slice(&(data_offset as u64).to_le_bytes());
        rec[24..32].copy_from_slice(&(payload.len() as u64).to_le_bytes());
        rec[32..40].copy_from_slice(&terrain_store_checksum64(&payload).to_le_bytes());
        rec[40..48].copy_from_slice(&36.0f64.to_le_bytes());
        rec[48..56].copy_from_slice(&(-106.0f64).to_le_bytes());
        rec[56..64].copy_from_slice(&37.0f64.to_le_bytes());
        rec[64..72].copy_from_slice(&(-105.0f64).to_le_bytes());
        rec[72] = 1;
        raw[data_offset..].copy_from_slice(&payload);
        let void_mmap = SidereonMmapTerrain {
            inner: MmapTerrain::from_vec(raw).unwrap(),
        };
        let void_station = SidereonHorizonStation {
            kind: SidereonHorizonStationKind::Geodetic as u32,
            coordinates: [36.5_f64.to_radians(), -105.5_f64.to_radians(), 4000.0],
        };
        let mut void_opts = opts;
        void_opts.coverage = SidereonHorizonCoveragePolicy::AllowPartial as u32;
        assert_eq!(
            sidereon_terrain_horizon_from_mmap(&void_mmap, void_station, &void_opts, &mut mask),
            SidereonStatus::Ok
        );
        let mut sec = std::mem::MaybeUninit::uninit();
        assert_eq!(
            sidereon_horizon_mask_sector_at_azimuth(mask, 0.0, 1, sec.as_mut_ptr()),
            SidereonStatus::Ok
        );
        assert_eq!(
            sec.assume_init().status,
            SidereonHorizonSectorStatus::AllSamplesVoid
        );
        sidereon_horizon_mask_free(mask);
    }
}
