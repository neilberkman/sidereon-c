//! Slant TEC and slant delay between two positions through a standalone TEC grid.

use super::*;
use crate::ionex::{
    empty_node_gap_c, ionex_node_gap_to_c, missing_node_policy_from_c, no_tec_grid_error,
    tec_grid_error_status, tec_grid_error_to_c, SidereonIonexNodeGap, SidereonTecGrid,
    SidereonTecGridError,
};
use sidereon_core::atmosphere::ionosphere::{
    TecGridDelayXyzConversion, TecGridDelayXyzStep, TecGridEvalOptions, TecGridEvaluation,
    TecGridShellGeometry, TecGridXyzConversion, TecGridXyzStep,
};
use std::ffi::c_void;

/// Function of the caller that converts an Earth-fixed position to geodetic coordinates.
///
/// `position_ecef_m` has 3 doubles in metres. `out_lon_lat_alt` receives the longitude and
/// the latitude in degrees and the altitude; it holds NaN when the function is called. An
/// answer with a NaN for the point where the ray meets the shell makes the call go on at the
/// place of the receiver, for which the function is then called.
///
/// Return 0. Any other value ends the call with `SIDEREON_STATUS_INVALID_ARGUMENT`; the
/// value is in the message. The function must not throw a C++ exception and must not free a
/// handle that the call uses.
pub type SidereonEcefToGeodeticFunction = Option<
    unsafe extern "C" fn(
        user_data: *mut c_void,
        position_ecef_m: *const f64,
        out_lon_lat_alt: *mut f64,
    ) -> i32,
>;

/// Options of the slant functions of a TEC grid. Fill it with
/// sidereon_tec_grid_slant_options_init.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonTecGridSlantOptions {
    /// Smallest elevation of the mapping, radians. A lower satellite takes this one.
    pub min_elevation_rad: f64,
    /// Radius of the Earth, metres.
    pub earth_radius_m: f64,
    /// Height of the shell above `earth_radius_m`, metres.
    pub shell_height_m: f64,
    /// Altitude in metres for the place of the receiver, where the point on the shell has no
    /// coordinates.
    pub nan_pierce_point_height_m: f64,
    /// SidereonIonexMissingNodePolicy value.
    pub missing_node_policy: u32,
    /// Converts positions to geodetic coordinates, or NULL for the WGS84 ellipsoid.
    pub to_geodetic: SidereonEcefToGeodeticFunction,
    /// Passed to every call of `to_geodetic` as it is.
    pub user_data: *mut c_void,
}

/// Vertical and slant TEC.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SidereonTecGridSlantTec {
    /// Vertical TEC where the ray meets the shell, TECU.
    pub vtec_tecu: f64,
    /// TEC along the ray, TECU.
    pub stec_tecu: f64,
    /// Nodes without a value that the policy Renormalize left out.
    pub degraded: SidereonIonexNodeGap,
}

/// Slant delay of a code.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SidereonTecGridSlantDelay {
    /// Delay in metres, positive.
    pub delay_m: f64,
    /// Nodes without a value that the policy Renormalize left out.
    pub degraded: SidereonIonexNodeGap,
}

fn default_options() -> SidereonTecGridSlantOptions {
    let defaults = TecGridEvalOptions::new(TecGridEpoch::new(0, 0), f64::NAN);
    SidereonTecGridSlantOptions {
        min_elevation_rad: defaults.min_elevation_rad,
        earth_radius_m: defaults.shell_geometry.earth_radius_m,
        shell_height_m: defaults.shell_geometry.shell_height_m,
        nan_pierce_point_height_m: defaults.nan_pierce_point_height_m,
        missing_node_policy: crate::ionex::SidereonIonexMissingNodePolicy::Strict as u32,
        to_geodetic: None,
        user_data: ptr::null_mut(),
    }
}

/// Fill `*out` with the default options: a smallest elevation of 5 degrees, the default
/// shell, no value where a node is missing, and WGS84.
///
/// Safety: `out` points to a SidereonTecGridSlantOptions.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tec_grid_slant_options_init(
    out: *mut SidereonTecGridSlantOptions,
) -> SidereonStatus {
    const OP: &str = "sidereon_tec_grid_slant_options_init";
    clear_outputs!([out], []);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(require_uninit_out(out, OP, "out")).write(default_options());
        SidereonStatus::Ok
    })
}

/// What a step of the engine gives: a position to convert, or the result.
enum Step<C, T> {
    Convert(C),
    Complete(TecGridEvaluation<T>),
}

unsafe fn to_geodetic(
    fn_name: &str,
    options: &SidereonTecGridSlantOptions,
    position: [f64; 3],
) -> Result<[f64; 3], SidereonStatus> {
    let mut answer = [f64::NAN; 3];
    let Some(function) = options.to_geodetic else {
        if let Some(geodetic) = ItrfPositionM::new(position[0], position[1], position[2])
            .ok()
            .and_then(|itrf| itrf_to_geodetic(itrf).ok())
        {
            answer = [
                geodetic.lon_rad.to_degrees(),
                geodetic.lat_rad.to_degrees(),
                geodetic.height_m,
            ];
        }
        return Ok(answer);
    };
    match function(options.user_data, position.as_ptr(), answer.as_mut_ptr()) {
        0 => Ok(answer),
        code => Err(extra_invalid_arg(
            fn_name,
            format!("options->to_geodetic returned {code}"),
        )),
    }
}

struct Ray {
    grid: TecGrid,
    options: SidereonTecGridSlantOptions,
    core: TecGridEvalOptions,
    policy: IonexMissingNodePolicy,
    satellite: [f64; 3],
    receiver: [f64; 3],
}

/// The checked arguments. The grid is copied, so that a function of the caller cannot
/// change it during the call.
unsafe fn ray_from_c(
    fn_name: &str,
    grid: *const SidereonTecGrid,
    unix_nanos: i64,
    frequency_hz: f64,
    satellite_ecef_m: *const f64,
    receiver_ecef_m: *const f64,
    options: *const SidereonTecGridSlantOptions,
) -> Result<Ray, SidereonStatus> {
    let grid = require_ref(grid, fn_name, "grid")?.inner.clone();
    let options = options.as_ref().copied().unwrap_or_else(default_options);
    if options.to_geodetic.is_none() && !options.user_data.is_null() {
        return Err(extra_invalid_arg(
            fn_name,
            "options->user_data is stated without to_geodetic",
        ));
    }
    let mut core = TecGridEvalOptions::new(TecGridEpoch::new(unix_nanos, 0), frequency_hz)
        .with_shell_geometry(TecGridShellGeometry::new(
            options.earth_radius_m,
            options.shell_height_m,
        ));
    core.min_elevation_rad = options.min_elevation_rad;
    core.nan_pierce_point_height_m = options.nan_pierce_point_height_m;
    Ok(Ray {
        grid,
        core,
        policy: missing_node_policy_from_c(fn_name, options.missing_node_policy)?,
        satellite: *require_f64_array::<3>(satellite_ecef_m, fn_name, "satellite_ecef_m")?,
        receiver: *require_f64_array::<3>(receiver_ecef_m, fn_name, "receiver_ecef_m")?,
        options,
    })
}

/// Answer the conversions of an evaluation until it is complete.
unsafe fn evaluate<C, T>(
    fn_name: &str,
    ray: &Ray,
    first: Result<C, TecGridError>,
    position: impl Fn(&C) -> [f64; 3],
    resume: impl Fn(C, [f64; 3]) -> Result<Step<C, T>, TecGridError>,
    out_error: &mut SidereonTecGridError,
) -> Result<TecGridEvaluation<T>, SidereonStatus> {
    let mut refuse = |err: TecGridError| {
        *out_error = tec_grid_error_to_c(&err);
        set_last_error(format!("{fn_name}: {err}"));
        tec_grid_error_status(&err)
    };
    let mut waiting = first.map_err(&mut refuse)?;
    loop {
        let answer = to_geodetic(fn_name, &ray.options, position(&waiting))?;
        waiting = match resume(waiting, answer).map_err(&mut refuse)? {
            Step::Convert(next) => next,
            Step::Complete(evaluation) => return Ok(evaluation),
        };
    }
}

/// Vertical and slant TEC between a satellite and a receiver at `unix_nanos`, nanoseconds
/// since 1970-01-01 as the epochs of the grid. The ray meets a thin shell, the grid is read
/// there, and the elevation at the receiver gives the mapping. A NULL `options` takes the
/// defaults.
///
/// `*out_error` describes what the grid refused and has the kind None in every other case.
///
/// Safety: `grid` is a live handle; the positions point to 3 doubles; `options` is NULL or
/// points to a SidereonTecGridSlantOptions whose function can be called; `out` and
/// `out_error` point to one value of their type.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tec_grid_slant_tec(
    grid: *const SidereonTecGrid,
    unix_nanos: i64,
    satellite_ecef_m: *const f64,
    receiver_ecef_m: *const f64,
    options: *const SidereonTecGridSlantOptions,
    out: *mut SidereonTecGridSlantTec,
    out_error: *mut SidereonTecGridError,
) -> SidereonStatus {
    const OP: &str = "sidereon_tec_grid_slant_tec";
    clear_outputs!(
        [out, out_error],
        [grid, satellite_ecef_m => 3, receiver_ecef_m => 3, options]
    );
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out_error = c_try!(require_out(out_error, OP, "out_error"));
        *out_error = no_tec_grid_error();
        let out = c_try!(require_out(out, OP, "out"));
        // The engine does not read a frequency for the TEC.
        let ray = c_try!(ray_from_c(
            OP,
            grid,
            unix_nanos,
            f64::NAN,
            satellite_ecef_m,
            receiver_ecef_m,
            options
        ));
        let found = c_try!(evaluate(
            OP,
            &ray,
            TecGridXyzConversion::prepare(ray.core, &ray.satellite, &ray.receiver, ray.policy),
            TecGridXyzConversion::xyz,
            |waiting, answer| {
                waiting.resume(&ray.grid, answer).map(|step| match step {
                    TecGridXyzStep::Convert(next) => Step::Convert(next),
                    TecGridXyzStep::Complete(value) => Step::Complete(value),
                })
            },
            &mut *out_error,
        ));
        *out = SidereonTecGridSlantTec {
            vtec_tecu: found.value.0,
            stec_tecu: found.value.1,
            degraded: found
                .degraded
                .map_or_else(empty_node_gap_c, ionex_node_gap_to_c),
        };
        SidereonStatus::Ok
    })
}

/// Delay of a code at `frequency_hz` between a satellite and a receiver, from the slant TEC
/// of sidereon_tec_grid_slant_tec.
///
/// Safety: as for sidereon_tec_grid_slant_tec.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_tec_grid_slant_delay(
    grid: *const SidereonTecGrid,
    unix_nanos: i64,
    frequency_hz: f64,
    satellite_ecef_m: *const f64,
    receiver_ecef_m: *const f64,
    options: *const SidereonTecGridSlantOptions,
    out: *mut SidereonTecGridSlantDelay,
    out_error: *mut SidereonTecGridError,
) -> SidereonStatus {
    const OP: &str = "sidereon_tec_grid_slant_delay";
    clear_outputs!(
        [out, out_error],
        [grid, satellite_ecef_m => 3, receiver_ecef_m => 3, options]
    );
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out_error = c_try!(require_out(out_error, OP, "out_error"));
        *out_error = no_tec_grid_error();
        let out = c_try!(require_out(out, OP, "out"));
        let ray = c_try!(ray_from_c(
            OP,
            grid,
            unix_nanos,
            frequency_hz,
            satellite_ecef_m,
            receiver_ecef_m,
            options
        ));
        let found = c_try!(evaluate(
            OP,
            &ray,
            TecGridDelayXyzConversion::prepare(ray.core, &ray.satellite, &ray.receiver, ray.policy),
            TecGridDelayXyzConversion::xyz,
            |waiting, answer| {
                waiting.resume(&ray.grid, answer).map(|step| match step {
                    TecGridDelayXyzStep::Convert(next) => Step::Convert(next),
                    TecGridDelayXyzStep::Complete(value) => Step::Complete(value),
                })
            },
            &mut *out_error,
        ));
        *out = SidereonTecGridSlantDelay {
            delay_m: found.value,
            degraded: found
                .degraded
                .map_or_else(empty_node_gap_c, ionex_node_gap_to_c),
        };
        SidereonStatus::Ok
    })
}
