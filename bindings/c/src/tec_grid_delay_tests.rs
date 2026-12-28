use super::*;
use crate::ionex::{empty_node_gap_c, no_tec_grid_error, SidereonTecGrid, SidereonTecGridError};
use crate::ionex::{SidereonIonexMissingNodePolicy, SidereonTecGridErrorKind};
use sidereon_core::atmosphere::ionosphere::{
    regular_tec_grid_delay_xyz_with_policy, regular_tec_xyz_with_policy,
};
use sidereon_core::atmosphere::ionosphere::{TecGridEvalOptions, TecGridShellGeometry};
use std::ffi::c_void;

const L1_HZ: f64 = 1575.42e6;
const NANOS: i64 = 250;
const SATELLITE: [f64; 3] = [15_600_000.0, 7_540_000.0, 20_140_000.0];
const RECEIVER: [f64; 3] = [3_582_105.0, 532_590.0, 5_232_755.0];

/// Two epochs, latitudes from 40 to 70 and longitudes from 0 to 60 degrees.
fn grid(missing: bool) -> SidereonTecGrid {
    let mut values: Vec<_> = (0..32).map(|index| Some(5.0 + f64::from(index))).collect();
    if missing {
        // One corner of the cell at 45 to 60 degrees latitude, first epoch.
        values[5] = None;
    }
    SidereonTecGrid {
        inner: TecGrid::new(
            vec![0.0, 1000.0],
            vec![40.0, 50.0, 60.0, 70.0],
            vec![0.0, 20.0, 40.0, 60.0],
            values,
        )
        .unwrap(),
    }
}

fn options() -> SidereonTecGridSlantOptions {
    let mut out = std::mem::MaybeUninit::uninit();
    unsafe {
        assert_eq!(
            sidereon_tec_grid_slant_options_init(out.as_mut_ptr()),
            SidereonStatus::Ok
        );
        out.assume_init()
    }
}

type Outcome<T> = Result<T, Box<(SidereonStatus, SidereonTecGridError)>>;

fn tec(
    grid: &SidereonTecGrid,
    options: Option<&SidereonTecGridSlantOptions>,
) -> Outcome<SidereonTecGridSlantTec> {
    let mut out = SidereonTecGridSlantTec {
        vtec_tecu: 9.0,
        stec_tecu: 9.0,
        degraded: empty_node_gap_c(),
    };
    let mut error = no_tec_grid_error();
    let status = unsafe {
        sidereon_tec_grid_slant_tec(
            grid,
            NANOS,
            SATELLITE.as_ptr(),
            RECEIVER.as_ptr(),
            options.map_or(ptr::null(), ptr::from_ref),
            &mut out,
            &mut error,
        )
    };
    if status == SidereonStatus::Ok {
        assert_eq!(error.kind, SidereonTecGridErrorKind::None);
        return Ok(out);
    }
    assert_eq!((out.vtec_tecu, out.stec_tecu), (0.0, 0.0));
    Err(Box::new((status, error)))
}

fn delay(
    grid: &SidereonTecGrid,
    frequency_hz: f64,
    options: Option<&SidereonTecGridSlantOptions>,
) -> Outcome<SidereonTecGridSlantDelay> {
    let mut out = SidereonTecGridSlantDelay {
        delay_m: 9.0,
        degraded: empty_node_gap_c(),
    };
    let mut error = no_tec_grid_error();
    let status = unsafe {
        sidereon_tec_grid_slant_delay(
            grid,
            NANOS,
            frequency_hz,
            SATELLITE.as_ptr(),
            RECEIVER.as_ptr(),
            options.map_or(ptr::null(), ptr::from_ref),
            &mut out,
            &mut error,
        )
    };
    if status == SidereonStatus::Ok {
        return Ok(out);
    }
    assert_eq!(out.delay_m, 0.0);
    Err(Box::new((status, error)))
}

fn wgs84(position: &[f64; 3]) -> [f64; 3] {
    let itrf = ItrfPositionM::new(position[0], position[1], position[2]).unwrap();
    let geodetic = itrf_to_geodetic(itrf).unwrap();
    [
        geodetic.lon_rad.to_degrees(),
        geodetic.lat_rad.to_degrees(),
        geodetic.height_m,
    ]
}

fn sphere(position: &[f64; 3]) -> [f64; 3] {
    let [x, y, z] = *position;
    [
        y.atan2(x).to_degrees(),
        z.atan2(x.hypot(y)).to_degrees(),
        0.0,
    ]
}

#[derive(Default)]
struct Calls {
    positions: Vec<[f64; 3]>,
    /// Answers NaN for the first position.
    no_first: bool,
    code: i32,
}

unsafe extern "C" fn sphere_function(
    user_data: *mut c_void,
    position: *const f64,
    out: *mut f64,
) -> i32 {
    let calls = &mut *user_data.cast::<Calls>();
    let position = *position.cast::<[f64; 3]>();
    calls.positions.push(position);
    if !(calls.no_first && calls.positions.len() == 1) {
        *out.cast::<[f64; 3]>() = sphere(&position);
    }
    calls.code
}

#[test]
fn slant_values_match_the_engine() {
    let grid = grid(false);
    let core = TecGridEvalOptions::new(TecGridEpoch::new(NANOS, 0), L1_HZ);
    let strict = IonexMissingNodePolicy::Strict;
    let want = regular_tec_xyz_with_policy(&grid.inner, core, &SATELLITE, &RECEIVER, wgs84, strict)
        .unwrap()
        .value;
    let got = tec(&grid, None).unwrap();
    assert_eq!((got.vtec_tecu, got.stec_tecu), want);
    assert!(got.stec_tecu > got.vtec_tecu && got.vtec_tecu > 5.0);
    assert!(!got.degraded.has_gap);
    assert_eq!(tec(&grid, Some(&options())).unwrap(), got);
    let want = regular_tec_grid_delay_xyz_with_policy(
        &grid.inner,
        core,
        &SATELLITE,
        &RECEIVER,
        wgs84,
        strict,
    );
    assert_eq!(
        delay(&grid, L1_HZ, None).unwrap().delay_m,
        want.unwrap().value
    );

    // Every option.
    let mut calls = Calls::default();
    let mut own = options();
    own.min_elevation_rad = 1.2;
    own.earth_radius_m = 6_371_000.0;
    own.shell_height_m = 350_000.0;
    own.to_geodetic = Some(sphere_function);
    own.user_data = (&raw mut calls).cast();
    let mut core = core.with_shell_geometry(TecGridShellGeometry::new(6_371_000.0, 350_000.0));
    core.min_elevation_rad = 1.2;
    let want =
        regular_tec_xyz_with_policy(&grid.inner, core, &SATELLITE, &RECEIVER, sphere, strict)
            .unwrap();
    let got = tec(&grid, Some(&own)).unwrap();
    assert_eq!((got.vtec_tecu, got.stec_tecu), want.value);
    assert_eq!(calls.positions.len(), 1);
}

#[test]
fn a_function_can_give_no_place_for_the_shell() {
    let grid = grid(false);
    let mut calls = Calls {
        no_first: true,
        ..Calls::default()
    };
    let mut own = options();
    own.to_geodetic = Some(sphere_function);
    own.user_data = (&raw mut calls).cast();
    let got = tec(&grid, Some(&own)).unwrap();
    assert_eq!(calls.positions.len(), 2);
    assert_eq!(calls.positions[1], RECEIVER);
    let place = sphere(&RECEIVER);
    let vtec = grid
        .inner
        .vtec_at_pierce_point(TecGridEpoch::new(NANOS, 0), place[0], place[1])
        .unwrap();
    assert_eq!(got.vtec_tecu, vtec);

    let mut calls = Calls {
        code: 7,
        ..Calls::default()
    };
    own.user_data = (&raw mut calls).cast();
    let (status, error) = *delay(&grid, L1_HZ, Some(&own)).unwrap_err();
    assert_eq!(status, SidereonStatus::InvalidArgument);
    assert_eq!(error.kind, SidereonTecGridErrorKind::None);
    assert!(crate::source_positioning_tests::last_message().contains("returned 7"));
    assert_eq!(calls.positions.len(), 1);
}

#[test]
fn slant_functions_say_what_the_grid_lacks() {
    let grid = grid(true);
    let (status, error) = *tec(&grid, None).unwrap_err();
    assert_eq!(status, SidereonStatus::Solve);
    assert_eq!(error.kind, SidereonTecGridErrorKind::NodesNotAvailable);
    assert!(error.has_gap && error.gap.earlier.has_missing);
    let mut own = options();
    own.missing_node_policy = SidereonIonexMissingNodePolicy::Renormalize as u32;
    let got = delay(&grid, L1_HZ, Some(&own)).unwrap();
    assert!(got.degraded.has_gap);
    assert!(tec(&grid, Some(&own)).unwrap().degraded.has_gap);

    let refused = |change: &dyn Fn(&mut SidereonTecGridSlantOptions), kind| {
        let mut own = options();
        change(&mut own);
        let (status, error) = *tec(&grid, Some(&own)).unwrap_err();
        assert_eq!(
            (status, error.kind),
            (SidereonStatus::InvalidArgument, kind)
        );
    };
    use SidereonTecGridErrorKind::{InvalidField, None as NoKind};
    refused(&|own| own.earth_radius_m = 0.0, InvalidField);
    refused(&|own| own.shell_height_m = f64::NAN, InvalidField);
    refused(&|own| own.min_elevation_rad = f64::NAN, InvalidField);
    refused(
        &|own| own.nan_pierce_point_height_m = f64::NAN,
        InvalidField,
    );
    refused(&|own| own.missing_node_policy = 9, NoKind);
    refused(
        &|own| own.user_data = ptr::without_provenance_mut(8),
        NoKind,
    );
    let (status, error) = *delay(&grid, 0.0, None).unwrap_err();
    assert_eq!(
        (status, error.kind),
        (SidereonStatus::InvalidArgument, InvalidField)
    );
}
