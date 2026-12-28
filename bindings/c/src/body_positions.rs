//! The Sun, the Moon and the planets at a station, with a stated treatment of instants
//! outside the UT1 table, and their apparent positions.

use super::*;
use crate::almanac::*;
use crate::engine_error::engine_error_operation_boundary;
use crate::geometry_source::write_list;
use crate::sgp4_orbits::write_degraded;
use sidereon_core::astro::time::{Validated, ValidityMode};
use sidereon_core::astro::{almanac as core_almanac, apparent, bodies};

pub(crate) fn ut1_mode(permissive: bool) -> ValidityMode {
    if permissive {
        ValidityMode::Permissive
    } else {
        ValidityMode::Strict
    }
}

/// Copy a list with the UT1 record of the search that found it.
unsafe fn write_found<T, C: Copy>(
    fn_name: &str,
    found: &Validated<Vec<T>>,
    row: impl Fn(&T) -> C,
    (out, len, out_written, out_required): (*mut C, usize, *mut usize, *mut usize),
    out_degraded: *mut u32,
) -> SidereonStatus {
    let rows: Vec<C> = found.value.iter().map(row).collect();
    let status = write_list(fn_name, &rows, out, len, out_written, out_required);
    if status == SidereonStatus::Ok {
        write_degraded(out_degraded, found.degraded);
    }
    status
}

/// Topocentric direction and range of the Sun as sidereon_sun_az_el. With permissive_ut1
/// false an instant outside the UT1 table is refused; with true it takes the long-term
/// UT1. `*out_degraded`, which may be NULL, is the SidereonUt1Degradation of the instant.
///
/// Safety: station and out point to their structures; out_degraded is NULL or writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sun_az_el_with_validity(
    station: *const SidereonGeodeticStation,
    time_unix_us: i64,
    permissive_ut1: bool,
    out: *mut SidereonBodyAzEl,
    out_degraded: *mut u32,
) -> SidereonStatus {
    body_az_el(
        "sidereon_sun_az_el_with_validity",
        station,
        time_unix_us,
        permissive_ut1,
        out,
        out_degraded,
        bodies::sun_az_el_with_validity,
    )
}

/// Topocentric direction and range of the Moon as sidereon_moon_az_el. With
/// permissive_ut1 false an instant outside the UT1 table is refused; with true it takes
/// the long-term UT1. `*out_degraded`, which may be NULL, is the SidereonUt1Degradation of
/// the instant.
///
/// Safety: station and out point to their structures; out_degraded is NULL or writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_moon_az_el_with_validity(
    station: *const SidereonGeodeticStation,
    time_unix_us: i64,
    permissive_ut1: bool,
    out: *mut SidereonBodyAzEl,
    out_degraded: *mut u32,
) -> SidereonStatus {
    body_az_el(
        "sidereon_moon_az_el_with_validity",
        station,
        time_unix_us,
        permissive_ut1,
        out,
        out_degraded,
        bodies::moon_az_el_with_validity,
    )
}

type AzElOf = fn(
    &GeodeticStationKm,
    UtcInstant,
    ValidityMode,
) -> Result<Validated<bodies::BodyAzEl>, BodyObservationError>;

unsafe fn body_az_el(
    fn_name: &str,
    station: *const SidereonGeodeticStation,
    time_unix_us: i64,
    permissive_ut1: bool,
    out: *mut SidereonBodyAzEl,
    out_degraded: *mut u32,
    az_el: AzElOf,
) -> SidereonStatus {
    clear_outputs!([out, out_degraded], [station]);
    engine_error_operation_boundary(fn_name, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, fn_name, "out"));
        let station = c_try!(require_ref(station, fn_name, "station"));
        let time = UtcInstant::from_unix_microseconds(time_unix_us);
        let found = c_try!(
            az_el(&station_to_core(station), time, ut1_mode(permissive_ut1))
                .map_err(|error| map_body_observation_error(fn_name, error))
        );
        *out = body_az_el_to_c(found.value);
        write_degraded(out_degraded, found.degraded);
        SidereonStatus::Ok
    })
}

/// Illuminated fraction and phase angle of the Moon as sidereon_moon_illumination. With
/// permissive_ut1 false an instant outside the UT1 table is refused; with true it takes
/// the long-term UT1. `*out_degraded`, which may be NULL, is the SidereonUt1Degradation of
/// the instant.
///
/// Safety: station and out point to their structures; out_degraded is NULL or writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_moon_illumination_with_validity(
    station: *const SidereonGeodeticStation,
    time_unix_us: i64,
    permissive_ut1: bool,
    out: *mut SidereonMoonIllumination,
    out_degraded: *mut u32,
) -> SidereonStatus {
    const OP: &str = "sidereon_moon_illumination_with_validity";
    clear_outputs!([out, out_degraded], [station]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        let station = c_try!(require_ref(station, OP, "station"));
        let found = c_try!(bodies::moon_illumination_with_validity(
            &station_to_core(station),
            UtcInstant::from_unix_microseconds(time_unix_us),
            ut1_mode(permissive_ut1),
        )
        .map_err(|error| map_body_observation_error(OP, error)));
        *out = SidereonMoonIllumination {
            illuminated_fraction: found.value.illuminated_fraction,
            phase_angle_deg: found.value.phase_angle_deg,
        };
        write_degraded(out_degraded, found.degraded);
        SidereonStatus::Ok
    })
}

/// Direction of a crossing of an elevation by the Sun.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonSunRiseSetKind {
    /// Upwards: sunrise, or dawn for a threshold of twilight.
    Rising = 0,
    /// Downwards: sunset, or dusk for a threshold of twilight.
    Setting = 1,
}

/// One crossing of an elevation by the Sun.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSunElevationCrossing {
    /// Time of the crossing, Unix microseconds.
    pub time_unix_us: i64,
    /// Direction of the crossing.
    pub kind: SidereonSunRiseSetKind,
    /// Topocentric elevation of the Sun at that time, degrees.
    pub elevation_deg: f64,
}

/// Options of sidereon_find_sun_elevation_crossings.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSunElevationOptions {
    /// Topocentric elevation of the centre of the Sun, degrees: -0.833 for sunrise and
    /// sunset with refraction, 0 without, and -6, -12 and -18 for civil, nautical and
    /// astronomical twilight.
    pub elevation_threshold_deg: f64,
    /// Sampling step of the search, seconds.
    pub step_seconds: f64,
    /// Tolerance of a time, seconds.
    pub time_tolerance_seconds: f64,
}

/// Fill the options of sidereon_find_sun_elevation_crossings with the engine's defaults:
/// -0.833 degrees, a step of 300 s and a tolerance of 1 s.
///
/// Safety: out points to a SidereonSunElevationOptions.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sun_elevation_options_init(
    out: *mut SidereonSunElevationOptions,
) -> SidereonStatus {
    const OP: &str = "sidereon_sun_elevation_options_init";
    clear_outputs!([out], []);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        let defaults = bodies::SunElevationOptions::default();
        *out = SidereonSunElevationOptions {
            elevation_threshold_deg: defaults.elevation_threshold_deg,
            step_seconds: defaults.step_seconds,
            time_tolerance_seconds: defaults.time_tolerance_seconds,
        };
        SidereonStatus::Ok
    })
}

/// Find where the Sun crosses an elevation over a station in a UTC window: sunrise and
/// sunset, or the ends of a twilight. NULL options take the defaults. With permissive_ut1
/// false a window with an instant outside the UT1 table is refused; with true it takes the
/// long-term UT1. `*out_degraded`, which may be NULL, is the SidereonUt1Degradation of the
/// search. Variable-length output contract.
///
/// Safety: station points to its structure; options is NULL or points to its structure;
/// out points to len entries or is NULL when len is 0; out_written and out_required point
/// to size_t; out_degraded is NULL or writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_find_sun_elevation_crossings(
    station: *const SidereonGeodeticStation,
    start_unix_us: i64,
    end_unix_us: i64,
    options: *const SidereonSunElevationOptions,
    permissive_ut1: bool,
    out: *mut SidereonSunElevationCrossing,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
    out_degraded: *mut u32,
) -> SidereonStatus {
    const OP: &str = "sidereon_find_sun_elevation_crossings";
    clear_outputs!([out_written, out_required, out_degraded; out => len], [station, options]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let station = c_try!(require_ref(station, OP, "station"));
        let mut search = bodies::SunElevationOptions::default();
        if let Some(options) = options.as_ref() {
            search.elevation_threshold_deg = options.elevation_threshold_deg;
            search.step_seconds = options.step_seconds;
            search.time_tolerance_seconds = options.time_tolerance_seconds;
        }
        let found = c_try!(bodies::find_sun_elevation_crossings_with_validity(
            &station_to_core(station),
            UtcInstant::from_unix_microseconds(start_unix_us),
            UtcInstant::from_unix_microseconds(end_unix_us),
            search,
            ut1_mode(permissive_ut1),
        )
        .map_err(|error| map_event_finder_error(OP, error)));
        write_found(
            OP,
            &found,
            |crossing| SidereonSunElevationCrossing {
                time_unix_us: crossing.time.unix_microseconds(),
                kind: match crossing.kind {
                    bodies::SunElevationCrossingKind::Rising => SidereonSunRiseSetKind::Rising,
                    bodies::SunElevationCrossingKind::Setting => SidereonSunRiseSetKind::Setting,
                },
                elevation_deg: crossing.elevation_deg,
            },
            (out, len, out_written, out_required),
            out_degraded,
        )
    })
}

/// Find moonrise and moonset as sidereon_find_moon_elevation_crossings. With
/// permissive_ut1 false a window with an instant outside the UT1 table is refused; with
/// true it takes the long-term UT1. `*out_degraded`, which may be NULL, is the
/// SidereonUt1Degradation of the search. Variable-length output contract.
///
/// Safety: station points to its structure; options is NULL or points to its structure;
/// out points to len entries or is NULL when len is 0; out_written and out_required point
/// to size_t; out_degraded is NULL or writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_find_moon_elevation_crossings_with_validity(
    station: *const SidereonGeodeticStation,
    start_unix_us: i64,
    end_unix_us: i64,
    options: *const SidereonMoonElevationOptions,
    permissive_ut1: bool,
    out: *mut SidereonMoonElevationCrossing,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
    out_degraded: *mut u32,
) -> SidereonStatus {
    const OP: &str = "sidereon_find_moon_elevation_crossings_with_validity";
    clear_outputs!([out_written, out_required, out_degraded; out => len], [station, options]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let station = c_try!(require_ref(station, OP, "station"));
        let options = c_try!(moon_elevation_options_from_c(OP, options));
        let found = c_try!(bodies::find_moon_elevation_crossings_with_validity(
            &station_to_core(station),
            UtcInstant::from_unix_microseconds(start_unix_us),
            UtcInstant::from_unix_microseconds(end_unix_us),
            options,
            ut1_mode(permissive_ut1),
        )
        .map_err(|error| map_event_finder_error(OP, error)));
        write_found(
            OP,
            &found,
            |crossing| SidereonMoonElevationCrossing {
                time_unix_us: crossing.time.unix_microseconds(),
                kind: match crossing.kind {
                    MoonElevationCrossingKind::Rising => SidereonMoonRiseSetKind::Rising,
                    MoonElevationCrossingKind::Setting => SidereonMoonRiseSetKind::Setting,
                },
                elevation_deg: crossing.elevation_deg,
            },
            (out, len, out_written, out_required),
            out_degraded,
        )
    })
}

/// Find the meridian transits of the Moon as sidereon_find_moon_transits. With
/// permissive_ut1 false a window with an instant outside the UT1 table is refused; with
/// true it takes the long-term UT1. `*out_degraded`, which may be NULL, is the
/// SidereonUt1Degradation of the search. Variable-length output contract.
///
/// Safety: station points to its structure; out points to len entries or is NULL when len
/// is 0; out_written and out_required point to size_t; out_degraded is NULL or writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_find_moon_transits_with_validity(
    station: *const SidereonGeodeticStation,
    start_unix_us: i64,
    end_unix_us: i64,
    step_seconds: f64,
    time_tolerance_seconds: f64,
    permissive_ut1: bool,
    out: *mut SidereonMoonTransit,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
    out_degraded: *mut u32,
) -> SidereonStatus {
    const OP: &str = "sidereon_find_moon_transits_with_validity";
    clear_outputs!([out_written, out_required, out_degraded; out => len], [station]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let station = c_try!(require_ref(station, OP, "station"));
        let found = c_try!(bodies::find_moon_transits_with_validity(
            &station_to_core(station),
            UtcInstant::from_unix_microseconds(start_unix_us),
            UtcInstant::from_unix_microseconds(end_unix_us),
            step_seconds,
            time_tolerance_seconds,
            ut1_mode(permissive_ut1),
        )
        .map_err(|error| map_event_finder_error(OP, error)));
        write_found(
            OP,
            &found,
            |transit| SidereonMoonTransit {
                time_unix_us: transit.time.unix_microseconds(),
                kind: match transit.kind {
                    MoonTransitKind::Upper => SidereonMoonTransitKind::Upper,
                    MoonTransitKind::Lower => SidereonMoonTransitKind::Lower,
                },
                elevation_deg: transit.elevation_deg,
            },
            (out, len, out_written, out_required),
            out_degraded,
        )
    })
}

/// Find the meridian transits of the Sun, the Moon or a planet as
/// sidereon_almanac_meridian_transits. With permissive_ut1 false a window with an instant
/// outside the UT1 table is refused; with true it takes the long-term UT1.
/// `*out_degraded`, which may be NULL, is the SidereonUt1Degradation of the search.
/// Variable-length output contract.
///
/// Safety: spk is NULL or a live handle; station points to its structure; out points to
/// len entries or is NULL when len is 0; out_written and out_required point to size_t;
/// out_degraded is NULL or writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_almanac_meridian_transits_with_validity(
    spk: *const SidereonSpk,
    body_kind: u32,
    planet: u32,
    station: *const SidereonGeodeticStation,
    start_unix_us: i64,
    end_unix_us: i64,
    step_seconds: f64,
    time_tolerance_seconds: f64,
    permissive_ut1: bool,
    out: *mut SidereonMeridianTransit,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
    out_degraded: *mut u32,
) -> SidereonStatus {
    const OP: &str = "sidereon_almanac_meridian_transits_with_validity";
    clear_outputs!([out_written, out_required, out_degraded; out => len], [spk, station]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let source = c_try!(almanac_source_from_c(OP, spk));
        let body = match c_try!(SidereonTransitBodyKind::try_from(body_kind)
            .map_err(|()| extra_invalid_arg(OP, "invalid body_kind")))
        {
            SidereonTransitBodyKind::Sun => core_almanac::TransitBody::Sun,
            SidereonTransitBodyKind::Moon => core_almanac::TransitBody::Moon,
            SidereonTransitBodyKind::Planet => {
                core_almanac::TransitBody::Planet(c_try!(planet_from_c(OP, planet)))
            }
        };
        let station = c_try!(require_ref(station, OP, "station"));
        let found = c_try!(core_almanac::meridian_transits_with_validity(
            source,
            body,
            &station_to_core(station),
            UtcInstant::from_unix_microseconds(start_unix_us),
            UtcInstant::from_unix_microseconds(end_unix_us),
            step_seconds,
            time_tolerance_seconds,
            ut1_mode(permissive_ut1),
        )
        .map_err(|error| map_almanac_error(OP, error)));
        write_found(
            OP,
            &found,
            |transit| SidereonMeridianTransit {
                time_unix_us: transit.time.unix_microseconds(),
                kind: match transit.kind {
                    core_almanac::CulminationKind::Lower => SidereonCulminationKind::Lower,
                    _ => SidereonCulminationKind::Upper,
                },
                altitude_deg: transit.altitude_deg,
            },
            (out, len, out_written, out_required),
            out_degraded,
        )
    })
}

/// Observe a body as sidereon_observe. With permissive_ut1 false an instant outside the
/// UT1 table is refused; with true it takes the long-term UT1. `*out_degraded`, which may
/// be NULL, is the SidereonUt1Degradation of the instant.
///
/// Safety: as sidereon_observe; out_degraded is NULL or writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_observe_with_validity(
    station: *const SidereonGeodeticStation,
    time_unix_us: i64,
    target_kind: u32,
    spk: *const SidereonSpk,
    naif_id: i32,
    barycentric_position_km: *const f64,
    barycentric_velocity_km_s: *const f64,
    options: *const SidereonObserveOptions,
    permissive_ut1: bool,
    out: *mut SidereonBodyObservation,
    out_degraded: *mut u32,
) -> SidereonStatus {
    const OP: &str = "sidereon_observe_with_validity";
    clear_outputs!(
        [out, out_degraded],
        [station, spk, barycentric_position_km => 3, barycentric_velocity_km_s => 3, options]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        let station = c_try!(require_ref(station, OP, "station"));
        let options = c_try!(observe_options_from_c(options));
        let target = c_try!(observe_target_from_c(
            OP,
            target_kind,
            spk,
            naif_id,
            barycentric_position_km,
            barycentric_velocity_km_s,
            &options,
        ));
        let found = c_try!(bodies::observe_with_validity(
            &station_to_core(station),
            UtcInstant::from_unix_microseconds(time_unix_us),
            target,
            options,
            ut1_mode(permissive_ut1),
        )
        .map_err(|error| map_observe_error(OP, error)));
        *out = body_observation_to_c(found.value);
        write_degraded(out_degraded, found.degraded);
        SidereonStatus::Ok
    })
}

/// Observe a body as sidereon_observe at the time scales of the caller, such as those of
/// sidereon_timescales_from_scale_with_tables with own UT1 values. Time scales whose
/// ut1_degraded is set are refused; sidereon_with_ut1_validity accepts them.
///
/// Safety: as sidereon_observe; ts points to a SidereonTimeScales.
#[no_mangle]
pub unsafe extern "C" fn sidereon_observe_with_time_scales(
    station: *const SidereonGeodeticStation,
    ts: *const SidereonTimeScales,
    target_kind: u32,
    spk: *const SidereonSpk,
    naif_id: i32,
    barycentric_position_km: *const f64,
    barycentric_velocity_km_s: *const f64,
    options: *const SidereonObserveOptions,
    out: *mut SidereonBodyObservation,
) -> SidereonStatus {
    const OP: &str = "sidereon_observe_with_time_scales";
    clear_outputs!(
        [out],
        [station, ts, spk, barycentric_position_km => 3, barycentric_velocity_km_s => 3, options]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        let station = c_try!(require_ref(station, OP, "station"));
        let ts = c_try!(c_try!(require_ref(ts, OP, "ts")).to_core(OP));
        let options = c_try!(observe_options_from_c(options));
        let target = c_try!(observe_target_from_c(
            OP,
            target_kind,
            spk,
            naif_id,
            barycentric_position_km,
            barycentric_velocity_km_s,
            &options,
        ));
        let found = c_try!(bodies::observe_with_time_scales(
            &station_to_core(station),
            &ts,
            target,
            options
        )
        .map_err(|error| map_observe_error(OP, error)));
        *out = body_observation_to_c(found);
        SidereonStatus::Ok
    })
}

/// Observe a body of a kernel as sidereon_observe_spk_body. With permissive_ut1 false an
/// instant outside the UT1 table is refused; with true it takes the long-term UT1.
/// `*out_degraded`, which may be NULL, is the SidereonUt1Degradation of the instant.
///
/// Safety: station and out point to their structures; spk is a live handle; out_degraded
/// is NULL or writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_observe_spk_body_with_validity(
    station: *const SidereonGeodeticStation,
    time_unix_us: i64,
    spk: *const SidereonSpk,
    naif_id: i32,
    permissive_ut1: bool,
    out: *mut SidereonBodyObservation,
    out_degraded: *mut u32,
) -> SidereonStatus {
    const OP: &str = "sidereon_observe_spk_body_with_validity";
    clear_outputs!([out, out_degraded], [station, spk]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        let station = c_try!(require_ref(station, OP, "station"));
        let spk = c_try!(require_ref(spk, OP, "spk"));
        let found = c_try!(bodies::observe_spk_body_with_validity(
            &station_to_core(station),
            UtcInstant::from_unix_microseconds(time_unix_us),
            &spk.inner,
            naif_id,
            ut1_mode(permissive_ut1),
        )
        .map_err(|error| map_observe_error(OP, error)));
        *out = body_observation_to_c(found.value);
        write_degraded(out_degraded, found.degraded);
        SidereonStatus::Ok
    })
}

/// Analytic positions of the Sun and the Moon in the Earth-fixed frame with polar motion,
/// metres, at the time scales of the caller. xp_rad and yp_rad are the coordinates of the
/// pole in radians; with 0 the result is that of sidereon_sun_moon_ecef.
///
/// Safety: ts points to a SidereonTimeScales; out_sun_m and out_moon_m point to three
/// doubles each.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sun_moon_ecef_with_polar_motion(
    ts: *const SidereonTimeScales,
    xp_rad: f64,
    yp_rad: f64,
    out_sun_m: *mut f64,
    out_moon_m: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_sun_moon_ecef_with_polar_motion";
    clear_outputs!([out_sun_m => 3, out_moon_m => 3], [ts]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_sun = c_try!(require_out_f64_array::<3>(out_sun_m, OP, "out_sun_m"));
        let out_moon = c_try!(require_out_f64_array::<3>(out_moon_m, OP, "out_moon_m"));
        let ts = c_try!(c_try!(require_ref(ts, OP, "ts")).to_core(OP));
        let pole = c_try!(ft::PolarMotion::from_radians(xp_rad, yp_rad)
            .map_err(|error| map_frame_transform_error(OP, error)));
        let found = c_try!(bodies::sun_moon_ecef_with_polar_motion(&ts, pole)
            .map_err(|error| map_sun_moon_error(OP, error)));
        *out_sun = found.sun;
        *out_moon = found.moon;
        SidereonStatus::Ok
    })
}

/// Phase angle of the Moon at a UTC instant in Unix microseconds, degrees in [0, 360): the
/// ecliptic longitude of the Moon less that of the Sun, 0 at new moon and 180 at full moon.
/// NULL spk takes the analytic Sun and Moon.
///
/// Safety: spk is NULL or a live handle; out points to a double.
#[no_mangle]
pub unsafe extern "C" fn sidereon_almanac_moon_phase_deg(
    spk: *const SidereonSpk,
    time_unix_us: i64,
    out: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_almanac_moon_phase_deg";
    clear_outputs!([out], [spk]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        let source = c_try!(almanac_source_from_c(OP, spk));
        *out = c_try!(core_almanac::moon_phase_deg(
            source,
            UtcInstant::from_unix_microseconds(time_unix_us)
        )
        .map_err(|error| map_almanac_error(OP, error)));
        SidereonStatus::Ok
    })
}

/// Apparent geocentric position of a body in the true equator and equinox of date, metres,
/// as sidereon_almanac_geocentric_ecliptic takes it. NULL spk takes the analytic Sun (NAIF
/// 10) and Moon (NAIF 301); every other body has to be in a kernel.
///
/// Safety: spk is NULL or a live handle; ts points to a SidereonTimeScales;
/// out_position_m points to three doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_apparent_geocentric(
    spk: *const SidereonSpk,
    naif_id: i32,
    ts: *const SidereonTimeScales,
    out_position_m: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_apparent_geocentric";
    clear_outputs!([out_position_m => 3], [spk, ts]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out_f64_array::<3>(
            out_position_m,
            OP,
            "out_position_m"
        ));
        let source = c_try!(almanac_source_from_c(OP, spk));
        let ts = c_try!(c_try!(require_ref(ts, OP, "ts")).to_core(OP));
        *out = c_try!(apparent::apparent_geocentric(naif_id, &ts, source)
            .map_err(|error| map_almanac_error(OP, error)));
        SidereonStatus::Ok
    })
}

/// Apparent topocentric direction of a body.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SidereonTopocentricApparent {
    /// Right ascension of date, degrees in [0, 360).
    pub right_ascension_deg: f64,
    /// Declination of date, degrees.
    pub declination_deg: f64,
    /// Distance from the station, kilometres.
    pub distance_km: f64,
    /// Hour angle at the station, degrees in [-180, 180], positive to the west.
    pub hour_angle_deg: f64,
    /// Altitude without refraction, degrees.
    pub altitude_deg: f64,
}

/// Apparent right ascension, declination, hour angle and altitude of a body at a station.
/// NULL spk takes the analytic Sun (NAIF 10) and Moon (NAIF 301); every other body has to
/// be in a kernel. Time scales whose ut1_degraded is set are refused;
/// sidereon_with_ut1_validity accepts them.
///
/// Safety: spk is NULL or a live handle; station, ts and out point to their structures.
#[no_mangle]
pub unsafe extern "C" fn sidereon_topocentric_apparent(
    spk: *const SidereonSpk,
    naif_id: i32,
    station: *const SidereonGeodeticStation,
    ts: *const SidereonTimeScales,
    out: *mut SidereonTopocentricApparent,
) -> SidereonStatus {
    const OP: &str = "sidereon_topocentric_apparent";
    clear_outputs!([out], [spk, station, ts]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        let source = c_try!(almanac_source_from_c(OP, spk));
        let station = c_try!(require_ref(station, OP, "station"));
        let ts = c_try!(c_try!(require_ref(ts, OP, "ts")).to_core(OP));
        let found =
            c_try!(
                apparent::topocentric_apparent(naif_id, &station_to_core(station), &ts, source)
                    .map_err(|error| map_almanac_error(OP, error))
            );
        *out = SidereonTopocentricApparent {
            right_ascension_deg: found.radec.right_ascension_deg,
            declination_deg: found.radec.declination_deg,
            distance_km: found.radec.distance_km,
            hour_angle_deg: found.hour_angle_deg,
            altitude_deg: found.altitude_deg,
        };
        SidereonStatus::Ok
    })
}

/// Convert a geocentric apparent position in the true equator and equinox of date, metres,
/// to the true ecliptic longitude in [0, 360) and latitude of date, degrees.
///
/// Safety: position_m points to three doubles; ts points to a SidereonTimeScales;
/// out_longitude_deg and out_latitude_deg point to doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_almanac_geocentric_ecliptic(
    position_m: *const f64,
    ts: *const SidereonTimeScales,
    out_longitude_deg: *mut f64,
    out_latitude_deg: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_almanac_geocentric_ecliptic";
    clear_outputs!([out_longitude_deg, out_latitude_deg], [position_m => 3, ts]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_longitude = c_try!(require_out(out_longitude_deg, OP, "out_longitude_deg"));
        let out_latitude = c_try!(require_out(out_latitude_deg, OP, "out_latitude_deg"));
        let position = c_try!(read_vec3(OP, "position_m", position_m));
        let ts = c_try!(c_try!(require_ref(ts, OP, "ts")).to_core(OP));
        let found = c_try!(core_almanac::geocentric_ecliptic(position, &ts)
            .map_err(|error| map_almanac_error(OP, error)));
        *out_longitude = found.longitude_deg;
        *out_latitude = found.latitude_deg;
        SidereonStatus::Ok
    })
}
