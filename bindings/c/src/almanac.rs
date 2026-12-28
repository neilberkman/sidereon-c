use super::*;
use crate::engine_error::{
    engine_error_operation_boundary, record_engine_error, SidereonEngineErrorFamily,
};

fn error_node(kind: &str, fields: serde_json::Value) -> serde_json::Value {
    serde_json::json!({
        "kind": kind,
        "fields": fields,
    })
}

pub(crate) fn sun_moon_error_value(
    error: &sidereon_core::astro::bodies::SunMoonError,
) -> serde_json::Value {
    use sidereon_core::astro::bodies::SunMoonError as E;
    match error {
        E::InvalidInput { field, reason } => error_node(
            "invalid_input",
            serde_json::json!({
                "field": field,
                "reason": reason,
            }),
        ),
        E::FrameTransform(inner) => error_node(
            "frame_transform",
            serde_json::json!({
                "cause": crate::orbit_fit::frame_transform_error_value(inner),
            }),
        ),
    }
}

pub(crate) fn map_sun_moon_error(
    fn_name: &str,
    err: sidereon_core::astro::bodies::SunMoonError,
) -> SidereonStatus {
    record_engine_error(
        SidereonEngineErrorFamily::SunMoon,
        fn_name,
        sun_moon_error_value(&err),
    );
    let ut1 = sun_moon_refuses_ut1(&err);
    let status = extra_invalid_arg(fn_name, err);
    if ut1 {
        SidereonStatus::Ut1OutsideCoverage
    } else {
        status
    }
}

/// Whether a frame transform was refused for an instant outside the UT1 table.
fn frame_refuses_ut1(
    error: &sidereon_core::astro::frames::transforms::FrameTransformError,
) -> bool {
    use sidereon_core::astro::frames::transforms::FrameTransformError as E;
    matches!(error, E::Ut1OutsideCoverage { .. })
}

fn sun_moon_refuses_ut1(error: &sidereon_core::astro::bodies::SunMoonError) -> bool {
    use sidereon_core::astro::bodies::SunMoonError as E;
    matches!(error, E::FrameTransform(cause) if frame_refuses_ut1(cause))
}

pub(crate) fn angle_error_value(
    error: &sidereon_core::astro::angles::AngleError,
) -> serde_json::Value {
    use sidereon_core::astro::angles::AngleError as E;
    match error {
        E::InvalidInput { field, reason } => error_node(
            "invalid_input",
            serde_json::json!({
                "field": field,
                "reason": reason,
            }),
        ),
    }
}

pub(crate) fn body_observation_error_value(
    error: &sidereon_core::astro::bodies::observe::BodyObservationError,
) -> serde_json::Value {
    use sidereon_core::astro::bodies::observe::BodyObservationError as E;
    match error {
        E::Ephemeris(inner) => error_node(
            "ephemeris",
            serde_json::json!({
                "cause": sun_moon_error_value(inner),
            }),
        ),
        E::FrameTransform(inner) => error_node(
            "frame_transform",
            serde_json::json!({
                "cause": crate::orbit_fit::frame_transform_error_value(inner),
            }),
        ),
        E::Angle(inner) => error_node(
            "angle",
            serde_json::json!({
                "cause": angle_error_value(inner),
            }),
        ),
    }
}

pub(crate) fn observe_error_value(
    error: &sidereon_core::astro::bodies::observe::ObserveError,
) -> serde_json::Value {
    use sidereon_core::astro::bodies::observe::ObserveError as E;
    match error {
        E::Spk(inner) => error_node(
            "spk",
            serde_json::json!({
                "cause": crate::spk::spk_error_value(inner),
            }),
        ),
        E::FrameTransform(inner) => error_node(
            "frame_transform",
            serde_json::json!({
                "cause": crate::orbit_fit::frame_transform_error_value(inner),
            }),
        ),
        E::SunMoon(inner) => error_node(
            "sun_moon",
            serde_json::json!({
                "cause": sun_moon_error_value(inner),
            }),
        ),
        E::Angle(inner) => error_node(
            "angle",
            serde_json::json!({
                "cause": angle_error_value(inner),
            }),
        ),
        E::NonFinite => error_node("non_finite", serde_json::json!({})),
        E::DegenerateGeometry => error_node("degenerate_geometry", serde_json::json!({})),
    }
}

pub(crate) fn almanac_error_value(
    error: &sidereon_core::astro::almanac::AlmanacError,
) -> serde_json::Value {
    use sidereon_core::astro::almanac::AlmanacError as E;
    match error {
        E::Finder(inner) => error_node(
            "finder",
            serde_json::json!({
                "cause": crate::tca::event_finder_error_value(inner),
            }),
        ),
        E::Spk(inner) => error_node(
            "spk",
            serde_json::json!({
                "cause": crate::spk::spk_error_value(inner),
            }),
        ),
        E::Frame(msg) => error_node(
            "frame",
            serde_json::json!({
                "message": msg,
            }),
        ),
        E::EphemerisRequired => error_node("ephemeris_required", serde_json::json!({})),
        E::InferiorPlanetOpposition => {
            error_node("inferior_planet_opposition", serde_json::json!({}))
        }
        E::InvalidInput { field, reason } => error_node(
            "invalid_input",
            serde_json::json!({
                "field": field,
                "reason": reason,
            }),
        ),
        E::Ut1OutsideCoverage(reason) => error_node(
            "ut1_outside_coverage",
            serde_json::json!({
                "reason": crate::engine_error::degrade_reason_name(*reason),
            }),
        ),
        other => error_node(
            "unknown",
            serde_json::json!({
                "message": other.to_string(),
            }),
        ),
    }
}

// --- Sun/Moon angles + eclipse (sidereon_core::astro::angles / events) -------

/// Eclipse status, mirroring sidereon_core::astro::events::eclipse::EclipseStatus.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonEclipseStatus {
    /// Fully sunlit.
    Sunlit = 0,
    /// Partial shadow.
    Penumbra = 1,
    /// Full shadow.
    Umbra = 2,
}

/// Earth figure used for eclipse shadow geometry.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonEarthShadowModel {
    /// Mean-radius spherical Earth.
    Spherical = 0,
    /// WGS84 oblate Earth approximation.
    Wgs84Oblate = 1,
}

/// Sun aspect angle in degrees between satellite and Sun directions. Delegates
/// to sidereon_core::astro::angles::sun_angle. Position vectors are in km.
///
/// Safety: sat_pos_km and sun_pos_km must point to 3 doubles; out to a double.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sun_angle_deg(
    sat_pos_km: *const f64,
    sun_pos_km: *const f64,
    out: *mut f64,
) -> SidereonStatus {
    ffi_boundary("sidereon_sun_angle_deg", SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, "sidereon_sun_angle_deg", "out"));
        *out = 0.0;
        let sat = c_try!(read_vec3(
            "sidereon_sun_angle_deg",
            "sat_pos_km",
            sat_pos_km
        ));
        let sun = c_try!(read_vec3(
            "sidereon_sun_angle_deg",
            "sun_pos_km",
            sun_pos_km
        ));
        match sidereon_core::astro::angles::sun_angle(sat, sun) {
            Ok(v) => {
                *out = v;
                SidereonStatus::Ok
            }
            Err(err) => extra_invalid_arg("sidereon_sun_angle_deg", err),
        }
    })
}

/// Moon aspect angle in degrees. Delegates to
/// sidereon_core::astro::angles::moon_angle.
///
/// Safety: sat_pos_km and moon_pos_km must point to 3 doubles; out to a double.
#[no_mangle]
pub unsafe extern "C" fn sidereon_moon_angle_deg(
    sat_pos_km: *const f64,
    moon_pos_km: *const f64,
    out: *mut f64,
) -> SidereonStatus {
    ffi_boundary("sidereon_moon_angle_deg", SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, "sidereon_moon_angle_deg", "out"));
        *out = 0.0;
        let sat = c_try!(read_vec3(
            "sidereon_moon_angle_deg",
            "sat_pos_km",
            sat_pos_km
        ));
        let moon = c_try!(read_vec3(
            "sidereon_moon_angle_deg",
            "moon_pos_km",
            moon_pos_km
        ));
        match sidereon_core::astro::angles::moon_angle(sat, moon) {
            Ok(v) => {
                *out = v;
                SidereonStatus::Ok
            }
            Err(err) => extra_invalid_arg("sidereon_moon_angle_deg", err),
        }
    })
}

/// Sun elevation in degrees at the satellite. Delegates to
/// sidereon_core::astro::angles::sun_elevation.
///
/// Safety: sat_pos_km and sun_pos_km must point to 3 doubles; out to a double.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sun_elevation_deg(
    sat_pos_km: *const f64,
    sun_pos_km: *const f64,
    out: *mut f64,
) -> SidereonStatus {
    ffi_boundary("sidereon_sun_elevation_deg", SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, "sidereon_sun_elevation_deg", "out"));
        *out = 0.0;
        let sat = c_try!(read_vec3(
            "sidereon_sun_elevation_deg",
            "sat_pos_km",
            sat_pos_km
        ));
        let sun = c_try!(read_vec3(
            "sidereon_sun_elevation_deg",
            "sun_pos_km",
            sun_pos_km
        ));
        match sidereon_core::astro::angles::sun_elevation(sat, sun) {
            Ok(v) => {
                *out = v;
                SidereonStatus::Ok
            }
            Err(err) => extra_invalid_arg("sidereon_sun_elevation_deg", err),
        }
    })
}

/// Earth angular radius in degrees as seen from the satellite. Delegates to
/// sidereon_core::astro::angles::earth_angular_radius.
///
/// Safety: sat_pos_km must point to 3 doubles; out to a double.
#[no_mangle]
pub unsafe extern "C" fn sidereon_earth_angular_radius_deg(
    sat_pos_km: *const f64,
    out: *mut f64,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_earth_angular_radius_deg",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(out, "sidereon_earth_angular_radius_deg", "out"));
            *out = 0.0;
            let sat = c_try!(read_vec3(
                "sidereon_earth_angular_radius_deg",
                "sat_pos_km",
                sat_pos_km
            ));
            match sidereon_core::astro::angles::earth_angular_radius(sat) {
                Ok(v) => {
                    *out = v;
                    SidereonStatus::Ok
                }
                Err(err) => extra_invalid_arg("sidereon_earth_angular_radius_deg", err),
            }
        },
    )
}

/// Fraction of the disc of the Sun that the Earth hides from the satellite, in [0, 1]: 0 in
/// full sunlight and 1 in full shadow. Delegates to
/// sidereon_core::astro::events::eclipse::shadow_fraction.
///
/// Safety: sat_pos_km and sun_pos_km must point to 3 doubles; out to a double.
#[no_mangle]
pub unsafe extern "C" fn sidereon_eclipse_shadow_fraction(
    sat_pos_km: *const f64,
    sun_pos_km: *const f64,
    out: *mut f64,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_eclipse_shadow_fraction",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(out, "sidereon_eclipse_shadow_fraction", "out"));
            *out = 0.0;
            let sat = c_try!(read_vec3(
                "sidereon_eclipse_shadow_fraction",
                "sat_pos_km",
                sat_pos_km
            ));
            let sun = c_try!(read_vec3(
                "sidereon_eclipse_shadow_fraction",
                "sun_pos_km",
                sun_pos_km
            ));
            match sidereon_core::astro::events::eclipse::shadow_fraction(sat, sun) {
                Ok(v) => {
                    *out = v;
                    SidereonStatus::Ok
                }
                Err(err) => extra_invalid_arg("sidereon_eclipse_shadow_fraction", err),
            }
        },
    )
}

/// Fraction of the disc of the Sun that the Earth hides from the satellite, in [0, 1], with
/// an explicit Earth model: 0 in full sunlight and 1 in full shadow.
///
/// Safety: sat_pos_km and sun_pos_km must point to 3 doubles; out must point
/// to a double.
#[no_mangle]
pub unsafe extern "C" fn sidereon_eclipse_shadow_fraction_with_model(
    sat_pos_km: *const f64,
    sun_pos_km: *const f64,
    model: u32,
    out: *mut f64,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_eclipse_shadow_fraction_with_model",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out,
                "sidereon_eclipse_shadow_fraction_with_model",
                "out"
            ));
            *out = 0.0;
            let sat = c_try!(read_vec3(
                "sidereon_eclipse_shadow_fraction_with_model",
                "sat_pos_km",
                sat_pos_km
            ));
            let sun = c_try!(read_vec3(
                "sidereon_eclipse_shadow_fraction_with_model",
                "sun_pos_km",
                sun_pos_km
            ));
            let model = c_try!(earth_shadow_model_from_c(
                "sidereon_eclipse_shadow_fraction_with_model",
                model
            ));
            match sidereon_core::astro::events::eclipse::shadow_fraction_with_model(sat, sun, model)
            {
                Ok(v) => {
                    *out = v;
                    SidereonStatus::Ok
                }
                Err(err) => extra_invalid_arg("sidereon_eclipse_shadow_fraction_with_model", err),
            }
        },
    )
}

/// Discrete eclipse status (sunlit / penumbra / umbra). Delegates to
/// sidereon_core::astro::events::eclipse::status.
///
/// Safety: sat_pos_km and sun_pos_km must point to 3 doubles; out must point to
/// a SidereonEclipseStatus.
#[no_mangle]
pub unsafe extern "C" fn sidereon_eclipse_status(
    sat_pos_km: *const f64,
    sun_pos_km: *const f64,
    out: *mut SidereonEclipseStatus,
) -> SidereonStatus {
    ffi_boundary("sidereon_eclipse_status", SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, "sidereon_eclipse_status", "out"));
        *out = SidereonEclipseStatus::Sunlit;
        let sat = c_try!(read_vec3(
            "sidereon_eclipse_status",
            "sat_pos_km",
            sat_pos_km
        ));
        let sun = c_try!(read_vec3(
            "sidereon_eclipse_status",
            "sun_pos_km",
            sun_pos_km
        ));
        match sidereon_core::astro::events::eclipse::status(sat, sun) {
            Ok(s) => {
                *out = match s {
                    sidereon_core::astro::events::eclipse::EclipseStatus::Sunlit => {
                        SidereonEclipseStatus::Sunlit
                    }
                    sidereon_core::astro::events::eclipse::EclipseStatus::Penumbra => {
                        SidereonEclipseStatus::Penumbra
                    }
                    sidereon_core::astro::events::eclipse::EclipseStatus::Umbra => {
                        SidereonEclipseStatus::Umbra
                    }
                };
                SidereonStatus::Ok
            }
            Err(err) => extra_invalid_arg("sidereon_eclipse_status", err),
        }
    })
}

/// Discrete eclipse status with an explicit Earth shadow model.
///
/// Safety: sat_pos_km and sun_pos_km must point to 3 doubles; out must point
/// to a SidereonEclipseStatus.
#[no_mangle]
pub unsafe extern "C" fn sidereon_eclipse_status_with_model(
    sat_pos_km: *const f64,
    sun_pos_km: *const f64,
    model: u32,
    out: *mut SidereonEclipseStatus,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_eclipse_status_with_model",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out,
                "sidereon_eclipse_status_with_model",
                "out"
            ));
            *out = SidereonEclipseStatus::Sunlit;
            let sat = c_try!(read_vec3(
                "sidereon_eclipse_status_with_model",
                "sat_pos_km",
                sat_pos_km
            ));
            let sun = c_try!(read_vec3(
                "sidereon_eclipse_status_with_model",
                "sun_pos_km",
                sun_pos_km
            ));
            let model = c_try!(earth_shadow_model_from_c(
                "sidereon_eclipse_status_with_model",
                model
            ));
            match sidereon_core::astro::events::eclipse::status_with_model(sat, sun, model) {
                Ok(s) => {
                    *out = eclipse_status_to_c(s);
                    SidereonStatus::Ok
                }
                Err(err) => extra_invalid_arg("sidereon_eclipse_status_with_model", err),
            }
        },
    )
}

pub(crate) fn earth_shadow_model_from_c(
    fn_name: &str,
    value: u32,
) -> Result<sidereon_core::astro::events::eclipse::EarthShadowModel, SidereonStatus> {
    match value {
        value if value == SidereonEarthShadowModel::Spherical as u32 => {
            Ok(sidereon_core::astro::events::eclipse::EarthShadowModel::Spherical)
        }
        value if value == SidereonEarthShadowModel::Wgs84Oblate as u32 => {
            Ok(sidereon_core::astro::events::eclipse::EarthShadowModel::Wgs84Oblate)
        }
        _ => {
            set_last_error(format!("{fn_name}: invalid Earth shadow model"));
            Err(SidereonStatus::InvalidArgument)
        }
    }
}

fn eclipse_status_to_c(
    status: sidereon_core::astro::events::eclipse::EclipseStatus,
) -> SidereonEclipseStatus {
    match status {
        sidereon_core::astro::events::eclipse::EclipseStatus::Sunlit => {
            SidereonEclipseStatus::Sunlit
        }
        sidereon_core::astro::events::eclipse::EclipseStatus::Penumbra => {
            SidereonEclipseStatus::Penumbra
        }
        sidereon_core::astro::events::eclipse::EclipseStatus::Umbra => SidereonEclipseStatus::Umbra,
    }
}

// --- Sun/Moon ephemeris (sidereon_core::astro::bodies) -----------------------

/// Geocentric Sun and Moon positions in meters (ECI, mean equator/equinox of
/// date) at a TT epoch expressed in Julian centuries since J2000. Delegates to
/// sidereon_core::astro::bodies::sun_moon_eci.
///
/// Safety: out_sun_m and out_moon_m must each point to 3 doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sun_moon_eci(
    tt_julian_centuries: f64,
    out_sun_m: *mut f64,
    out_moon_m: *mut f64,
) -> SidereonStatus {
    clear_outputs!([out_sun_m => 3, out_moon_m => 3], []);
    engine_error_operation_boundary("sidereon_sun_moon_eci", SidereonStatus::Panic, || {
        c_try!(copy_exact_f64s(
            "sidereon_sun_moon_eci",
            "out_sun_m",
            out_sun_m,
            3,
            &[0.0, 0.0, 0.0]
        ));
        c_try!(copy_exact_f64s(
            "sidereon_sun_moon_eci",
            "out_moon_m",
            out_moon_m,
            3,
            &[0.0, 0.0, 0.0]
        ));
        match sidereon_core::astro::bodies::sun_moon_eci(tt_julian_centuries) {
            Ok(sm) => {
                c_try!(copy_exact_f64s(
                    "sidereon_sun_moon_eci",
                    "out_sun_m",
                    out_sun_m,
                    3,
                    &sm.sun
                ));
                c_try!(copy_exact_f64s(
                    "sidereon_sun_moon_eci",
                    "out_moon_m",
                    out_moon_m,
                    3,
                    &sm.moon
                ));
                SidereonStatus::Ok
            }
            Err(err) => map_sun_moon_error("sidereon_sun_moon_eci", err),
        }
    })
}

fn try_time_scales_for_sun_moon(
    epoch_unix_us: i64,
) -> Result<
    sidereon_core::astro::time::scales::TimeScales,
    sidereon_core::astro::bodies::SunMoonError,
> {
    UtcInstant::from_unix_microseconds(epoch_unix_us)
        .try_time_scales()
        .ok_or(sidereon_core::astro::bodies::SunMoonError::FrameTransform(
            FrameTransformError::InvalidInput {
                field: "datetime",
                reason: "invalid UTC instant",
            },
        ))
}

/// Analytic Sun and Moon positions in Earth-fixed ECEF, metres, for one
/// unix-microsecond UTC epoch. Delegates to
/// sidereon_core::astro::bodies::sun_moon_ecef.
///
/// Safety: out_sun_m and out_moon_m must each point to 3 doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sun_moon_ecef(
    epoch_unix_us: i64,
    out_sun_m: *mut f64,
    out_moon_m: *mut f64,
) -> SidereonStatus {
    clear_outputs!([out_sun_m => 3, out_moon_m => 3], []);
    engine_error_operation_boundary("sidereon_sun_moon_ecef", SidereonStatus::Panic, || {
        c_try!(copy_exact_f64s(
            "sidereon_sun_moon_ecef",
            "out_sun_m",
            out_sun_m,
            3,
            &[0.0, 0.0, 0.0]
        ));
        c_try!(copy_exact_f64s(
            "sidereon_sun_moon_ecef",
            "out_moon_m",
            out_moon_m,
            3,
            &[0.0, 0.0, 0.0]
        ));
        let ts = match try_time_scales_for_sun_moon(epoch_unix_us) {
            Ok(ts) => ts,
            Err(err) => return map_sun_moon_error("sidereon_sun_moon_ecef", err),
        };
        match sidereon_core::astro::bodies::sun_moon_ecef(&ts) {
            Ok(sm) => {
                c_try!(copy_exact_f64s(
                    "sidereon_sun_moon_ecef",
                    "out_sun_m",
                    out_sun_m,
                    3,
                    &sm.sun
                ));
                c_try!(copy_exact_f64s(
                    "sidereon_sun_moon_ecef",
                    "out_moon_m",
                    out_moon_m,
                    3,
                    &sm.moon
                ));
                SidereonStatus::Ok
            }
            Err(err) => map_sun_moon_error("sidereon_sun_moon_ecef", err),
        }
    })
}

/// Analytic Sun and Moon positions in geocentric ECI, metres, for a batch of
/// unix-microsecond UTC epochs. Delegates to
/// sidereon_core::astro::bodies::sun_moon_eci_at.
///
/// Safety: epochs_unix_us must point to count int64_t values; out_sun_m and
/// out_moon_m must each point to at least 3 * count doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sun_moon_eci_batch(
    epochs_unix_us: *const i64,
    count: usize,
    out_sun_m: *mut f64,
    sun_len: usize,
    out_moon_m: *mut f64,
    moon_len: usize,
) -> SidereonStatus {
    clear_outputs!(
        [
            out_sun_m => sun_len.min(count.saturating_mul(3)),
            out_moon_m => moon_len.min(count.saturating_mul(3))
        ],
        [epochs_unix_us => count]
    );
    engine_error_operation_boundary("sidereon_sun_moon_eci_batch", SidereonStatus::Panic, || {
        sun_moon_epoch_batch(
            "sidereon_sun_moon_eci_batch",
            SunMoonEpochBatchArgs {
                epochs_unix_us,
                count,
                out_sun_m,
                sun_len,
                out_moon_m,
                moon_len,
            },
            sidereon_core::astro::bodies::sun_moon_eci_at,
        )
    })
}

/// Analytic Sun and Moon positions in Earth-fixed ECEF, metres, for a batch of
/// unix-microsecond UTC epochs. Delegates to
/// sidereon_core::astro::bodies::sun_moon_ecef.
///
/// Safety: epochs_unix_us must point to count int64_t values; out_sun_m and
/// out_moon_m must each point to at least 3 * count doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sun_moon_ecef_batch(
    epochs_unix_us: *const i64,
    count: usize,
    out_sun_m: *mut f64,
    sun_len: usize,
    out_moon_m: *mut f64,
    moon_len: usize,
) -> SidereonStatus {
    clear_outputs!(
        [
            out_sun_m => sun_len.min(count.saturating_mul(3)),
            out_moon_m => moon_len.min(count.saturating_mul(3))
        ],
        [epochs_unix_us => count]
    );
    engine_error_operation_boundary(
        "sidereon_sun_moon_ecef_batch",
        SidereonStatus::Panic,
        || {
            sun_moon_epoch_batch(
                "sidereon_sun_moon_ecef_batch",
                SunMoonEpochBatchArgs {
                    epochs_unix_us,
                    count,
                    out_sun_m,
                    sun_len,
                    out_moon_m,
                    moon_len,
                },
                sidereon_core::astro::bodies::sun_moon_ecef,
            )
        },
    )
}

/// IAU 2000A nutation in longitude (dpsi) and obliquity (deps), radians, at a TT
/// Julian date. Delegates to
/// sidereon_core::astro::frames::nutation::skyfield_iau2000a_radians.
///
/// Safety: out_dpsi_rad and out_deps_rad point to disjoint doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_nutation_iau2000a_radians(
    jd_tt: f64,
    out_dpsi_rad: *mut f64,
    out_deps_rad: *mut f64,
) -> SidereonStatus {
    clear_outputs!([out_dpsi_rad, out_deps_rad], []);
    ffi_boundary(
        "sidereon_nutation_iau2000a_radians",
        SidereonStatus::Panic,
        || {
            if !out_dpsi_rad.is_null() && !out_deps_rad.is_null() {
                let outputs = [
                    Some((
                        c_try!(super::checked_output_range(
                            "sidereon_nutation_iau2000a_radians",
                            out_dpsi_rad,
                            1,
                            "out_dpsi_rad"
                        )),
                        "out_dpsi_rad",
                    )),
                    Some((
                        c_try!(super::checked_output_range(
                            "sidereon_nutation_iau2000a_radians",
                            out_deps_rad,
                            1,
                            "out_deps_rad"
                        )),
                        "out_deps_rad",
                    )),
                ];
                c_try!(super::reject_overlapping_optional_outputs(
                    "sidereon_nutation_iau2000a_radians",
                    &outputs
                ));
            }
            let out_dpsi_rad = c_try!(require_out(
                out_dpsi_rad,
                "sidereon_nutation_iau2000a_radians",
                "out_dpsi_rad"
            ));
            *out_dpsi_rad = 0.0;
            let out_deps_rad = c_try!(require_out(
                out_deps_rad,
                "sidereon_nutation_iau2000a_radians",
                "out_deps_rad"
            ));
            *out_deps_rad = 0.0;
            match ft_nutation::skyfield_iau2000a_radians(jd_tt) {
                Ok((dpsi, deps)) => {
                    *out_dpsi_rad = dpsi;
                    *out_deps_rad = deps;
                    SidereonStatus::Ok
                }
                Err(err) => map_nutation_error("sidereon_nutation_iau2000a_radians", err),
            }
        },
    )
}

/// Mean obliquity of the ecliptic (radians) at a TDB Julian date. Delegates to
/// sidereon_core::astro::frames::nutation::skyfield_mean_obliquity_radians.
///
/// Safety: out points to a double.
#[no_mangle]
pub unsafe extern "C" fn sidereon_nutation_mean_obliquity_radians(
    jd_tdb: f64,
    out: *mut f64,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_nutation_mean_obliquity_radians",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out,
                "sidereon_nutation_mean_obliquity_radians",
                "out"
            ));
            *out = 0.0;
            match ft_nutation::skyfield_mean_obliquity_radians(jd_tdb) {
                Ok(v) => {
                    *out = v;
                    SidereonStatus::Ok
                }
                Err(err) => map_nutation_error("sidereon_nutation_mean_obliquity_radians", err),
            }
        },
    )
}

/// The five Delaunay fundamental arguments (radians) at Julian centuries t.
/// Delegates to
/// sidereon_core::astro::frames::nutation::skyfield_fundamental_arguments.
///
/// Safety: out points to 5 doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_nutation_fundamental_arguments(
    t_julian_centuries: f64,
    out: *mut f64,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_nutation_fundamental_arguments",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out,
                "sidereon_nutation_fundamental_arguments",
                "out"
            ));
            for idx in 0..5 {
                *out.add(idx) = 0.0;
            }
            match ft_nutation::skyfield_fundamental_arguments(t_julian_centuries) {
                Ok(v) => {
                    for (idx, value) in v.iter().enumerate() {
                        *out.add(idx) = *value;
                    }
                    SidereonStatus::Ok
                }
                Err(err) => map_nutation_error("sidereon_nutation_fundamental_arguments", err),
            }
        },
    )
}

/// Equation-of-the-equinoxes complementary terms (radians) at a TT Julian date.
/// Delegates to
/// sidereon_core::astro::frames::nutation::skyfield_equation_of_the_equinoxes_complimentary_terms.
///
/// Safety: out points to a double.
#[no_mangle]
pub unsafe extern "C" fn sidereon_nutation_equation_of_equinoxes_terms(
    jd_tt: f64,
    out: *mut f64,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_nutation_equation_of_equinoxes_terms",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out,
                "sidereon_nutation_equation_of_equinoxes_terms",
                "out"
            ));
            *out = 0.0;
            match ft_nutation::skyfield_equation_of_the_equinoxes_complimentary_terms(jd_tt) {
                Ok(v) => {
                    *out = v;
                    SidereonStatus::Ok
                }
                Err(err) => {
                    map_nutation_error("sidereon_nutation_equation_of_equinoxes_terms", err)
                }
            }
        },
    )
}

/// 3x3 nutation rotation matrix from mean obliquity, true obliquity, and the
/// nutation in longitude (psi), all radians, row-major in out_matrix. Delegates
/// to sidereon_core::astro::frames::nutation::build_skyfield_nutation_matrix.
///
/// Safety: out_matrix points to 9 doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_nutation_matrix(
    mean_obliquity_rad: f64,
    true_obliquity_rad: f64,
    psi_rad: f64,
    out_matrix: *mut f64,
) -> SidereonStatus {
    ffi_boundary("sidereon_nutation_matrix", SidereonStatus::Panic, || {
        let out_matrix = c_try!(require_out(
            out_matrix,
            "sidereon_nutation_matrix",
            "out_matrix"
        ));
        for idx in 0..9 {
            *out_matrix.add(idx) = 0.0;
        }
        match ft_nutation::build_skyfield_nutation_matrix(
            mean_obliquity_rad,
            true_obliquity_rad,
            psi_rad,
        ) {
            Ok(m) => {
                copy_flat9(out_matrix, m);
                SidereonStatus::Ok
            }
            Err(err) => map_nutation_error("sidereon_nutation_matrix", err),
        }
    })
}

/// IAU 2006 precession matrix at a TDB Julian date, row-major in out_matrix.
/// Delegates to
/// sidereon_core::astro::frames::precession::compute_skyfield_precession_matrix.
///
/// Safety: out_matrix points to 9 doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_precession_matrix(
    jd_tdb: f64,
    out_matrix: *mut f64,
) -> SidereonStatus {
    ffi_boundary("sidereon_precession_matrix", SidereonStatus::Panic, || {
        let out_matrix = c_try!(require_out(
            out_matrix,
            "sidereon_precession_matrix",
            "out_matrix"
        ));
        for idx in 0..9 {
            *out_matrix.add(idx) = 0.0;
        }
        match ft_precession::compute_skyfield_precession_matrix(jd_tdb) {
            Ok(m) => {
                copy_flat9(out_matrix, m);
                SidereonStatus::Ok
            }
            Err(err) => map_precession_error("sidereon_precession_matrix", err),
        }
    })
}

/// ICRS-to-J2000 frame-bias matrix, row-major in out_matrix (infallible).
/// Delegates to sidereon_core::astro::frames::precession::build_icrs_to_j2000.
///
/// Safety: out_matrix points to 9 doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_precession_icrs_to_j2000_matrix(
    out_matrix: *mut f64,
) -> SidereonStatus {
    clear_outputs!([out_matrix => 9], []);
    ffi_boundary(
        "sidereon_precession_icrs_to_j2000_matrix",
        SidereonStatus::Panic,
        || {
            let out_matrix = c_try!(require_out(
                out_matrix,
                "sidereon_precession_icrs_to_j2000_matrix",
                "out_matrix"
            ));
            copy_flat9(out_matrix, ft_precession::build_icrs_to_j2000());
            SidereonStatus::Ok
        },
    )
}

/// Solid-earth tide displacement of an ITRF station, metres ECEF. Delegates to
/// sidereon_core::tides::solid_earth_tide.
///
/// Safety: station_ecef_m, sun_ecef_m, moon_ecef_m, and out_m must each point
/// to 3 doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solid_earth_tide(
    station_ecef_m: *const f64,
    year: i32,
    month: i32,
    day: i32,
    fhr: f64,
    sun_ecef_m: *const f64,
    moon_ecef_m: *const f64,
    out_m: *mut f64,
) -> SidereonStatus {
    clear_outputs!([out_m => 3], [station_ecef_m => 3, sun_ecef_m => 3, moon_ecef_m => 3]);
    ffi_boundary("sidereon_solid_earth_tide", SidereonStatus::Panic, || {
        let station = c_try!(read_vec3(
            "sidereon_solid_earth_tide",
            "station_ecef_m",
            station_ecef_m
        ));
        let sun = c_try!(read_vec3(
            "sidereon_solid_earth_tide",
            "sun_ecef_m",
            sun_ecef_m
        ));
        let moon = c_try!(read_vec3(
            "sidereon_solid_earth_tide",
            "moon_ecef_m",
            moon_ecef_m
        ));
        match sidereon_core::tides::solid_earth_tide(&station, year, month, day, fhr, &sun, &moon) {
            Ok(displacement) => {
                c_try!(copy_exact_f64s(
                    "sidereon_solid_earth_tide",
                    "out_m",
                    out_m,
                    3,
                    &displacement
                ));
                SidereonStatus::Ok
            }
            Err(err) => crate::tides::station_tide_error("sidereon_solid_earth_tide", err),
        }
    })
}

/// Ocean tide loading displacement of an ITRF station, metres ECEF. Delegates
/// to sidereon_core::tides::ocean_tide_loading.
///
/// Safety: station_ecef_m and out_m must each point to 3 doubles; blq must
/// point to a SidereonOceanLoadingBlq.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ocean_tide_loading(
    station_ecef_m: *const f64,
    year: i32,
    month: i32,
    day: i32,
    fhr: f64,
    blq: *const SidereonOceanLoadingBlq,
    out_m: *mut f64,
) -> SidereonStatus {
    clear_outputs!([out_m => 3], [station_ecef_m => 3, blq]);
    ffi_boundary("sidereon_ocean_tide_loading", SidereonStatus::Panic, || {
        let station = c_try!(read_vec3(
            "sidereon_ocean_tide_loading",
            "station_ecef_m",
            station_ecef_m
        ));
        let blq = c_try!(require_ref(blq, "sidereon_ocean_tide_loading", "blq"));
        let blq = sidereon_core::tides::OceanLoadingBlq {
            amplitude_m: blq.amplitude_m,
            phase_deg: blq.phase_deg,
        };
        match sidereon_core::tides::ocean_tide_loading(&station, year, month, day, fhr, &blq) {
            Ok(displacement) => {
                c_try!(copy_exact_f64s(
                    "sidereon_ocean_tide_loading",
                    "out_m",
                    out_m,
                    3,
                    &displacement
                ));
                SidereonStatus::Ok
            }
            Err(err) => crate::tides::station_tide_error("sidereon_ocean_tide_loading", err),
        }
    })
}

/// WGS84 ECEF ocean tide loading displacement (m) using RTKLIB's HARDISP model
/// across 342 tidal constituents and nodal sidebands.
///
/// Safety: station_ecef_m and out_m must each point to 3 doubles; blq must
/// point to a SidereonOceanLoadingBlq.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ocean_tide_loading_rtklib(
    station_ecef_m: *const f64,
    year: i32,
    month: i32,
    day: i32,
    fhr: f64,
    blq: *const SidereonOceanLoadingBlq,
    out_m: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_ocean_tide_loading_rtklib";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out_f64_array::<3>(out_m, OP, "out_m"));
        *out = [0.0; 3];
        let station = c_try!(read_vec3(OP, "station_ecef_m", station_ecef_m));
        let blq = c_try!(require_ref(blq, OP, "blq"));
        let blq = sidereon_core::tides::OceanLoadingBlq {
            amplitude_m: blq.amplitude_m,
            phase_deg: blq.phase_deg,
        };
        match sidereon_core::tides::ocean_tide_loading_rtklib(&station, year, month, day, fhr, &blq)
        {
            Ok(displacement) => {
                *out = displacement;
                SidereonStatus::Ok
            }
            Err(err) => crate::tides::station_tide_error(OP, err),
        }
    })
}

/// Solid-earth pole tide displacement of an ITRF station, metres ECEF.
/// Delegates to sidereon_core::tides::solid_earth_pole_tide.
///
/// Safety: station_ecef_m and out_m must each point to 3 doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solid_earth_pole_tide(
    station_ecef_m: *const f64,
    year: i32,
    month: i32,
    day: i32,
    fhr: f64,
    xp_arcsec: f64,
    yp_arcsec: f64,
    out_m: *mut f64,
) -> SidereonStatus {
    clear_outputs!([out_m => 3], [station_ecef_m => 3]);
    ffi_boundary(
        "sidereon_solid_earth_pole_tide",
        SidereonStatus::Panic,
        || {
            let station = c_try!(read_vec3(
                "sidereon_solid_earth_pole_tide",
                "station_ecef_m",
                station_ecef_m
            ));
            match sidereon_core::tides::solid_earth_pole_tide(
                &station, year, month, day, fhr, xp_arcsec, yp_arcsec,
            ) {
                Ok(displacement) => {
                    c_try!(copy_exact_f64s(
                        "sidereon_solid_earth_pole_tide",
                        "out_m",
                        out_m,
                        3,
                        &displacement
                    ));
                    SidereonStatus::Ok
                }
                Err(err) => crate::tides::station_tide_error("sidereon_solid_earth_pole_tide", err),
            }
        },
    )
}

// --- General body observing (sidereon_core::astro::bodies::observe) ----------

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonEquatorial {
    pub right_ascension_deg: f64,
    pub right_ascension_hours: f64,
    pub declination_deg: f64,
    pub distance_km: f64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonHorizontal {
    pub azimuth_deg: f64,
    pub elevation_deg: f64,
    pub range_km: f64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonEcliptic {
    pub longitude_deg: f64,
    pub latitude_deg: f64,
    pub distance_km: f64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonBodyObservation {
    pub astrometric: SidereonEquatorial,
    pub apparent_icrs: SidereonEquatorial,
    pub apparent: SidereonEquatorial,
    pub horizontal: SidereonHorizontal,
    pub hour_angle_deg: f64,
    pub hour_angle_hours: f64,
    pub ecliptic: SidereonEcliptic,
    pub reduced: bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRefraction {
    pub pressure_mbar: f64,
    pub temperature_c: f64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonObserveOptions {
    /// Whether xp_rad and yp_rad are given. Refused for the analytic Sun and Moon,
    /// which do not use them.
    pub has_polar_motion: bool,
    pub xp_rad: f64,
    pub yp_rad: f64,
    pub has_refraction: bool,
    pub refraction: SidereonRefraction,
    pub deflection: bool,
    pub aberration: bool,
}

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonObserveTargetKind {
    Sun = 0,
    Moon = 1,
    Spk = 2,
    BarycentricState = 3,
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_observe_options_init(
    out: *mut SidereonObserveOptions,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_observe_options_init",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(out, "sidereon_observe_options_init", "out"));
            let defaults = sidereon_core::astro::bodies::ObserveOptions::default();
            *out = SidereonObserveOptions {
                has_polar_motion: false,
                xp_rad: 0.0,
                yp_rad: 0.0,
                has_refraction: false,
                refraction: SidereonRefraction {
                    pressure_mbar: 0.0,
                    temperature_c: 0.0,
                },
                deflection: defaults.deflection,
                aberration: defaults.aberration,
            };
            SidereonStatus::Ok
        },
    )
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_observe_spk_body(
    station: *const SidereonGeodeticStation,
    time_unix_us: i64,
    spk: *const SidereonSpk,
    naif_id: i32,
    out: *mut SidereonBodyObservation,
) -> SidereonStatus {
    clear_outputs!([out], [station, spk]);
    engine_error_operation_boundary("sidereon_observe_spk_body", SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, "sidereon_observe_spk_body", "out"));
        let station = c_try!(require_ref(station, "sidereon_observe_spk_body", "station"));
        let spk = c_try!(require_ref(spk, "sidereon_observe_spk_body", "spk"));
        let time = UtcInstant::from_unix_microseconds(time_unix_us);
        match sidereon_core::astro::bodies::observe_spk_body(
            &station_to_core(station),
            time,
            &spk.inner,
            naif_id,
        ) {
            Ok(obs) => {
                *out = body_observation_to_c(obs);
                SidereonStatus::Ok
            }
            Err(err) => map_observe_error("sidereon_observe_spk_body", err),
        }
    })
}

// --- Almanac events (sidereon_core::astro::almanac) -------------------------

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonSeasonKind {
    MarchEquinox = 0,
    JuneSolstice = 1,
    SeptemberEquinox = 2,
    DecemberSolstice = 3,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSeasonEvent {
    pub time_unix_us: i64,
    pub kind: SidereonSeasonKind,
}

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonMoonPhaseKind {
    New = 0,
    FirstQuarter = 1,
    Full = 2,
    LastQuarter = 3,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonMoonPhaseEvent {
    pub time_unix_us: i64,
    pub kind: SidereonMoonPhaseKind,
}

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonPlanet {
    Mercury = 0,
    Venus = 1,
    Mars = 2,
    Jupiter = 3,
    Saturn = 4,
    Uranus = 5,
    Neptune = 6,
}

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonPlanetaryEventKind {
    Conjunction = 0,
    Opposition = 1,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonPlanetaryEvent {
    pub time_unix_us: i64,
    pub planet: SidereonPlanet,
    pub kind: SidereonPlanetaryEventKind,
    pub elongation_deg: f64,
}

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonCulminationKind {
    Upper = 0,
    Lower = 1,
}

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonTransitBodyKind {
    Sun = 0,
    Moon = 1,
    Planet = 2,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonMeridianTransit {
    pub time_unix_us: i64,
    pub kind: SidereonCulminationKind,
    pub altitude_deg: f64,
}

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonAlmanacEclipseKind {
    LunarPenumbral = 0,
    LunarPartial = 1,
    LunarTotal = 2,
    SolarPartial = 3,
    SolarAnnular = 4,
    SolarTotal = 5,
    SolarHybrid = 6,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonAlmanacEclipseEvent {
    pub time_maximum_unix_us: i64,
    pub kind: SidereonAlmanacEclipseKind,
    pub magnitude: f64,
    pub moon_latitude_deg: f64,
    pub gamma: f64,
    pub uncertain: bool,
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_almanac_seasons(
    spk: *const SidereonSpk,
    start_unix_us: i64,
    end_unix_us: i64,
    step_seconds: f64,
    time_tolerance_seconds: f64,
    out: *mut SidereonSeasonEvent,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [spk]);
    engine_error_operation_boundary("sidereon_almanac_seasons", SidereonStatus::Panic, || {
        c_try!(init_copy_counts(
            "sidereon_almanac_seasons",
            out_written,
            out_required
        ));
        let source = c_try!(almanac_source_from_c("sidereon_almanac_seasons", spk));
        match sidereon_core::astro::almanac::seasons(
            source,
            UtcInstant::from_unix_microseconds(start_unix_us),
            UtcInstant::from_unix_microseconds(end_unix_us),
            step_seconds,
            time_tolerance_seconds,
        ) {
            Ok(events) => {
                let rows: Vec<SidereonSeasonEvent> = events
                    .into_iter()
                    .map(|event| SidereonSeasonEvent {
                        time_unix_us: event.time.unix_microseconds(),
                        kind: season_kind_to_c(event.kind),
                    })
                    .collect();
                c_try!(copy_prefix_to_c(
                    "sidereon_almanac_seasons",
                    "out",
                    &rows,
                    out,
                    len,
                    out_written,
                    out_required,
                ));
                SidereonStatus::Ok
            }
            Err(err) => map_almanac_error("sidereon_almanac_seasons", err),
        }
    })
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_almanac_moon_phases(
    spk: *const SidereonSpk,
    start_unix_us: i64,
    end_unix_us: i64,
    step_seconds: f64,
    time_tolerance_seconds: f64,
    out: *mut SidereonMoonPhaseEvent,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [spk]);
    engine_error_operation_boundary(
        "sidereon_almanac_moon_phases",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_almanac_moon_phases",
                out_written,
                out_required
            ));
            let source = c_try!(almanac_source_from_c("sidereon_almanac_moon_phases", spk));
            match sidereon_core::astro::almanac::moon_phases(
                source,
                UtcInstant::from_unix_microseconds(start_unix_us),
                UtcInstant::from_unix_microseconds(end_unix_us),
                step_seconds,
                time_tolerance_seconds,
            ) {
                Ok(events) => {
                    let rows: Vec<SidereonMoonPhaseEvent> = events
                        .into_iter()
                        .map(|event| SidereonMoonPhaseEvent {
                            time_unix_us: event.time.unix_microseconds(),
                            kind: moon_phase_kind_to_c(event.kind),
                        })
                        .collect();
                    c_try!(copy_prefix_to_c(
                        "sidereon_almanac_moon_phases",
                        "out",
                        &rows,
                        out,
                        len,
                        out_written,
                        out_required,
                    ));
                    SidereonStatus::Ok
                }
                Err(err) => map_almanac_error("sidereon_almanac_moon_phases", err),
            }
        },
    )
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_almanac_planetary_events(
    spk: *const SidereonSpk,
    planet: u32,
    kind: u32,
    start_unix_us: i64,
    end_unix_us: i64,
    step_seconds: f64,
    time_tolerance_seconds: f64,
    out: *mut SidereonPlanetaryEvent,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [spk]);
    engine_error_operation_boundary(
        "sidereon_almanac_planetary_events",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_almanac_planetary_events",
                out_written,
                out_required
            ));
            let source = c_try!(almanac_source_from_c(
                "sidereon_almanac_planetary_events",
                spk
            ));
            let planet = c_try!(planet_from_c("sidereon_almanac_planetary_events", planet));
            let kind = c_try!(planetary_kind_from_c(
                "sidereon_almanac_planetary_events",
                kind
            ));
            match sidereon_core::astro::almanac::planetary_events(
                source,
                planet,
                kind,
                UtcInstant::from_unix_microseconds(start_unix_us),
                UtcInstant::from_unix_microseconds(end_unix_us),
                step_seconds,
                time_tolerance_seconds,
            ) {
                Ok(events) => {
                    let rows: Vec<SidereonPlanetaryEvent> = events
                        .into_iter()
                        .map(|event| SidereonPlanetaryEvent {
                            time_unix_us: event.time.unix_microseconds(),
                            planet: planet_to_c(event.planet),
                            kind: match event.kind {
                                sidereon_core::astro::almanac::PlanetaryEventKind::Conjunction => {
                                    SidereonPlanetaryEventKind::Conjunction
                                }
                                sidereon_core::astro::almanac::PlanetaryEventKind::Opposition => {
                                    SidereonPlanetaryEventKind::Opposition
                                }
                                _ => SidereonPlanetaryEventKind::Conjunction,
                            },
                            elongation_deg: event.elongation_deg,
                        })
                        .collect();
                    c_try!(copy_prefix_to_c(
                        "sidereon_almanac_planetary_events",
                        "out",
                        &rows,
                        out,
                        len,
                        out_written,
                        out_required,
                    ));
                    SidereonStatus::Ok
                }
                Err(err) => map_almanac_error("sidereon_almanac_planetary_events", err),
            }
        },
    )
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_almanac_meridian_transits(
    spk: *const SidereonSpk,
    body_kind: u32,
    planet: u32,
    station: *const SidereonGeodeticStation,
    start_unix_us: i64,
    end_unix_us: i64,
    step_seconds: f64,
    time_tolerance_seconds: f64,
    out: *mut SidereonMeridianTransit,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [spk, station]);
    engine_error_operation_boundary(
        "sidereon_almanac_meridian_transits",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_almanac_meridian_transits",
                out_written,
                out_required
            ));
            let source = c_try!(almanac_source_from_c(
                "sidereon_almanac_meridian_transits",
                spk
            ));
            let body_kind = match SidereonTransitBodyKind::try_from(body_kind) {
                Ok(value) => value,
                Err(()) => {
                    set_last_error(
                        "sidereon_almanac_meridian_transits: invalid body_kind".to_string(),
                    );
                    return SidereonStatus::InvalidArgument;
                }
            };
            let body = match body_kind {
                SidereonTransitBodyKind::Sun => sidereon_core::astro::almanac::TransitBody::Sun,
                SidereonTransitBodyKind::Moon => sidereon_core::astro::almanac::TransitBody::Moon,
                SidereonTransitBodyKind::Planet => {
                    sidereon_core::astro::almanac::TransitBody::Planet(c_try!(planet_from_c(
                        "sidereon_almanac_meridian_transits",
                        planet
                    )))
                }
            };
            let station = c_try!(require_ref(
                station,
                "sidereon_almanac_meridian_transits",
                "station"
            ));
            match sidereon_core::astro::almanac::meridian_transits(
                source,
                body,
                &station_to_core(station),
                UtcInstant::from_unix_microseconds(start_unix_us),
                UtcInstant::from_unix_microseconds(end_unix_us),
                step_seconds,
                time_tolerance_seconds,
            ) {
                Ok(events) => {
                    let rows: Vec<SidereonMeridianTransit> = events
                        .into_iter()
                        .map(|event| SidereonMeridianTransit {
                            time_unix_us: event.time.unix_microseconds(),
                            kind: match event.kind {
                                sidereon_core::astro::almanac::CulminationKind::Upper => {
                                    SidereonCulminationKind::Upper
                                }
                                sidereon_core::astro::almanac::CulminationKind::Lower => {
                                    SidereonCulminationKind::Lower
                                }
                                _ => SidereonCulminationKind::Upper,
                            },
                            altitude_deg: event.altitude_deg,
                        })
                        .collect();
                    c_try!(copy_prefix_to_c(
                        "sidereon_almanac_meridian_transits",
                        "out",
                        &rows,
                        out,
                        len,
                        out_written,
                        out_required,
                    ));
                    SidereonStatus::Ok
                }
                Err(err) => map_almanac_error("sidereon_almanac_meridian_transits", err),
            }
        },
    )
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_almanac_lunar_solar_eclipses(
    spk: *const SidereonSpk,
    start_unix_us: i64,
    end_unix_us: i64,
    step_seconds: f64,
    time_tolerance_seconds: f64,
    out: *mut SidereonAlmanacEclipseEvent,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [spk]);
    engine_error_operation_boundary(
        "sidereon_almanac_lunar_solar_eclipses",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_almanac_lunar_solar_eclipses",
                out_written,
                out_required
            ));
            let source = c_try!(almanac_source_from_c(
                "sidereon_almanac_lunar_solar_eclipses",
                spk
            ));
            match sidereon_core::astro::almanac::lunar_solar_eclipses(
                source,
                UtcInstant::from_unix_microseconds(start_unix_us),
                UtcInstant::from_unix_microseconds(end_unix_us),
                step_seconds,
                time_tolerance_seconds,
            ) {
                Ok(events) => {
                    let rows: Vec<SidereonAlmanacEclipseEvent> = events
                        .into_iter()
                        .map(|event| SidereonAlmanacEclipseEvent {
                            time_maximum_unix_us: event.time_maximum.unix_microseconds(),
                            kind: almanac_eclipse_kind_to_c(event.kind),
                            magnitude: event.magnitude,
                            moon_latitude_deg: event.moon_latitude_deg,
                            gamma: event.gamma,
                            uncertain: event.uncertain,
                        })
                        .collect();
                    c_try!(copy_prefix_to_c(
                        "sidereon_almanac_lunar_solar_eclipses",
                        "out",
                        &rows,
                        out,
                        len,
                        out_written,
                        out_required,
                    ));
                    SidereonStatus::Ok
                }
                Err(err) => map_almanac_error("sidereon_almanac_lunar_solar_eclipses", err),
            }
        },
    )
}

// --- Observational-astronomy geometry (sidereon_core::astro::observation) -----

/// A surface point as geocentric latitude/longitude (degrees), mirroring
/// sidereon_core::astro::observation::SurfacePoint.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSurfacePoint {
    /// Geocentric latitude, degrees on [-90, 90].
    pub latitude_deg: f64,
    /// Longitude, degrees on (-180, 180].
    pub longitude_deg: f64,
}

/// Sub-solar point: the geographic point where the Sun is at the zenith.
/// `sun_ecef` is the geocentric Sun position in an Earth-fixed frame (only its
/// direction matters). Delegates to
/// sidereon_core::astro::observation::sub_solar_point.
///
/// Safety: sun_ecef points to 3 doubles; out points to a SidereonSurfacePoint.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sub_solar_point(
    sun_ecef: *const f64,
    out: *mut SidereonSurfacePoint,
) -> SidereonStatus {
    clear_outputs!([out], [sun_ecef => 3]);
    ffi_boundary("sidereon_sub_solar_point", SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, "sidereon_sub_solar_point", "out"));
        let sun = c_try!(read_vec3("sidereon_sub_solar_point", "sun_ecef", sun_ecef));
        match sub_solar_point(sun) {
            Ok(point) => {
                *out = surface_point_to_c(point);
                SidereonStatus::Ok
            }
            Err(err) => map_observation_error("sidereon_sub_solar_point", err),
        }
    })
}

/// Latitude (degrees) of the day-night terminator at a query longitude, given
/// the sub-solar point. Delegates to
/// sidereon_core::astro::observation::terminator_latitude_deg.
///
/// Safety: out_latitude_deg points to a double.
#[no_mangle]
pub unsafe extern "C" fn sidereon_terminator_latitude_deg(
    sub_solar_latitude_deg: f64,
    sub_solar_longitude_deg: f64,
    longitude_deg: f64,
    out_latitude_deg: *mut f64,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_terminator_latitude_deg",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out_latitude_deg,
                "sidereon_terminator_latitude_deg",
                "out_latitude_deg"
            ));
            *out = 0.0;
            let sub_solar = SurfacePoint {
                latitude_deg: sub_solar_latitude_deg,
                longitude_deg: sub_solar_longitude_deg,
            };
            match terminator_latitude_deg(sub_solar, longitude_deg) {
                Ok(value) => {
                    *out = value;
                    SidereonStatus::Ok
                }
                Err(err) => map_observation_error("sidereon_terminator_latitude_deg", err),
            }
        },
    )
}

/// Parallactic angle (degrees) of a target at a station. Delegates to
/// sidereon_core::astro::observation::parallactic_angle_deg.
///
/// Safety: out_angle_deg points to a double.
#[no_mangle]
pub unsafe extern "C" fn sidereon_parallactic_angle_deg(
    observer_latitude_deg: f64,
    hour_angle_deg: f64,
    declination_deg: f64,
    out_angle_deg: *mut f64,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_parallactic_angle_deg",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out_angle_deg,
                "sidereon_parallactic_angle_deg",
                "out_angle_deg"
            ));
            *out = 0.0;
            match parallactic_angle_deg(observer_latitude_deg, hour_angle_deg, declination_deg) {
                Ok(value) => {
                    *out = value;
                    SidereonStatus::Ok
                }
                Err(err) => map_observation_error("sidereon_parallactic_angle_deg", err),
            }
        },
    )
}

/// Sub-observer point (planetary central meridian) on a rotating body, from the
/// observer position relative to the body center (inertial frame) and the body's
/// IAU orientation (degrees). Delegates to
/// sidereon_core::astro::observation::sub_observer_point.
///
/// Safety: observer_from_body points to 3 doubles; out points to a
/// SidereonSurfacePoint.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sub_observer_point(
    observer_from_body: *const f64,
    pole_ra_deg: f64,
    pole_dec_deg: f64,
    prime_meridian_deg: f64,
    out: *mut SidereonSurfacePoint,
) -> SidereonStatus {
    clear_outputs!([out], [observer_from_body => 3]);
    ffi_boundary("sidereon_sub_observer_point", SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, "sidereon_sub_observer_point", "out"));
        let observer = c_try!(read_vec3(
            "sidereon_sub_observer_point",
            "observer_from_body",
            observer_from_body
        ));
        match sub_observer_point(observer, pole_ra_deg, pole_dec_deg, prime_meridian_deg) {
            Ok(point) => {
                *out = surface_point_to_c(point);
                SidereonStatus::Ok
            }
            Err(err) => map_observation_error("sidereon_sub_observer_point", err),
        }
    })
}

/// Topocentric look angle of a body (Sun or Moon) from a ground site.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonBodyAzEl {
    /// Azimuth, degrees clockwise from north on [0, 360).
    pub azimuth_deg: f64,
    /// Elevation above the local horizon, degrees on [-90, 90].
    pub elevation_deg: f64,
    /// Slant range from the site to the body, kilometers.
    pub range_km: f64,
}

/// The Moon's illuminated state as seen from a ground site.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonMoonIllumination {
    /// Sunlit fraction of the lunar disk on [0, 1] (0 = new, 1 = full).
    pub illuminated_fraction: f64,
    /// Sun-Moon-observer phase angle, degrees on [0, 180] (0 = full).
    pub phase_angle_deg: f64,
}

/// Direction of a Moon elevation threshold crossing.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonMoonRiseSetKind {
    /// The Moon crossed upward through the threshold (moonrise).
    Rising = 0,
    /// The Moon crossed downward through the threshold (moonset).
    Setting = 1,
}

/// One Moon elevation threshold crossing (moonrise / moonset).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonMoonElevationCrossing {
    /// Refined crossing instant, Unix microseconds.
    pub time_unix_us: i64,
    /// Crossing direction.
    pub kind: SidereonMoonRiseSetKind,
    /// Topocentric Moon elevation at the refined instant, degrees.
    pub elevation_deg: f64,
}

/// Options for the Moon rise/set finder. Pass NULL for the engine defaults
/// (-0.833 deg threshold, 300 s scan step, 1 s refinement tolerance).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonMoonElevationOptions {
    /// Topocentric Moon (disk-center) elevation threshold, degrees.
    pub elevation_threshold_deg: f64,
    /// Uniform event-finder scan step, seconds.
    pub step_seconds: f64,
    /// Crossing-time refinement tolerance, seconds.
    pub time_tolerance_seconds: f64,
}

/// Kind of a Moon meridian transit (culmination).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonMoonTransitKind {
    /// Upper culmination (azimuth through due south, highest in the sky).
    Upper = 0,
    /// Lower culmination (azimuth through due north, lowest in the sky).
    Lower = 1,
}

/// One Moon meridian transit (culmination).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonMoonTransit {
    /// Refined transit instant, Unix microseconds.
    pub time_unix_us: i64,
    /// Upper or lower culmination.
    pub kind: SidereonMoonTransitKind,
    /// Topocentric Moon elevation at the refined instant, degrees.
    pub elevation_deg: f64,
}

/// Topocentric azimuth/elevation/range of the Sun from a ground site at an
/// instant, written to *out. Delegates to the core `sun_az_el`.
///
/// Safety: station must point to a SidereonGeodeticStation; out must point to a
/// SidereonBodyAzEl.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sun_az_el(
    station: *const SidereonGeodeticStation,
    time_unix_us: i64,
    out: *mut SidereonBodyAzEl,
) -> SidereonStatus {
    engine_error_operation_boundary("sidereon_sun_az_el", SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, "sidereon_sun_az_el", "out"));
        *out = SidereonBodyAzEl {
            azimuth_deg: 0.0,
            elevation_deg: 0.0,
            range_km: 0.0,
        };
        let station = c_try!(require_ref(station, "sidereon_sun_az_el", "station"));
        let time = UtcInstant::from_unix_microseconds(time_unix_us);
        match core_sun_az_el(&station_to_core(station), time) {
            Ok(azel) => {
                *out = body_az_el_to_c(azel);
                SidereonStatus::Ok
            }
            Err(err) => map_body_observation_error("sidereon_sun_az_el", err),
        }
    })
}

/// Topocentric azimuth/elevation/range of the Moon from a ground site at an
/// instant, written to *out (includes topocentric parallax). Delegates to the
/// core `moon_az_el`.
///
/// Safety: station must point to a SidereonGeodeticStation; out must point to a
/// SidereonBodyAzEl.
#[no_mangle]
pub unsafe extern "C" fn sidereon_moon_az_el(
    station: *const SidereonGeodeticStation,
    time_unix_us: i64,
    out: *mut SidereonBodyAzEl,
) -> SidereonStatus {
    engine_error_operation_boundary("sidereon_moon_az_el", SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, "sidereon_moon_az_el", "out"));
        *out = SidereonBodyAzEl {
            azimuth_deg: 0.0,
            elevation_deg: 0.0,
            range_km: 0.0,
        };
        let station = c_try!(require_ref(station, "sidereon_moon_az_el", "station"));
        let time = UtcInstant::from_unix_microseconds(time_unix_us);
        match core_moon_az_el(&station_to_core(station), time) {
            Ok(azel) => {
                *out = body_az_el_to_c(azel);
                SidereonStatus::Ok
            }
            Err(err) => map_body_observation_error("sidereon_moon_az_el", err),
        }
    })
}

/// Illuminated fraction and phase angle of the Moon as seen from a ground site
/// at an instant, written to *out. Delegates to the core `moon_illumination`.
///
/// Safety: station must point to a SidereonGeodeticStation; out must point to a
/// SidereonMoonIllumination.
#[no_mangle]
pub unsafe extern "C" fn sidereon_moon_illumination(
    station: *const SidereonGeodeticStation,
    time_unix_us: i64,
    out: *mut SidereonMoonIllumination,
) -> SidereonStatus {
    engine_error_operation_boundary("sidereon_moon_illumination", SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, "sidereon_moon_illumination", "out"));
        *out = SidereonMoonIllumination {
            illuminated_fraction: 0.0,
            phase_angle_deg: 0.0,
        };
        let station = c_try!(require_ref(
            station,
            "sidereon_moon_illumination",
            "station"
        ));
        let time = UtcInstant::from_unix_microseconds(time_unix_us);
        match core_moon_illumination(&station_to_core(station), time) {
            Ok(illum) => {
                *out = SidereonMoonIllumination {
                    illuminated_fraction: illum.illuminated_fraction,
                    phase_angle_deg: illum.phase_angle_deg,
                };
                SidereonStatus::Ok
            }
            Err(err) => map_body_observation_error("sidereon_moon_illumination", err),
        }
    })
}

/// Topocentric geometric Moon (disk-center) elevation at a station and instant,
/// degrees, written to *out (includes topocentric parallax). Routes through the
/// core `moon_az_el` and returns its elevation, so a bad station maps to
/// SIDEREON_STATUS_INVALID_ARGUMENT rather than tripping the internal `expect`
/// in the core `moon_elevation_deg` convenience wrapper.
///
/// Safety: station must point to a SidereonGeodeticStation; out must point to a
/// double.
#[no_mangle]
pub unsafe extern "C" fn sidereon_moon_elevation_deg(
    station: *const SidereonGeodeticStation,
    time_unix_us: i64,
    out: *mut f64,
) -> SidereonStatus {
    engine_error_operation_boundary("sidereon_moon_elevation_deg", SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, "sidereon_moon_elevation_deg", "out"));
        *out = 0.0;
        let station = c_try!(require_ref(
            station,
            "sidereon_moon_elevation_deg",
            "station"
        ));
        let time = UtcInstant::from_unix_microseconds(time_unix_us);
        match core_moon_az_el(&station_to_core(station), time) {
            Ok(azel) => {
                *out = azel.elevation_deg;
                SidereonStatus::Ok
            }
            Err(err) => map_body_observation_error("sidereon_moon_elevation_deg", err),
        }
    })
}

/// Populate *out_options with the engine's default Moon rise/set finder options
/// (-0.833 deg threshold, 300 s scan step, 1 s refinement tolerance).
///
/// Safety: out_options must point to a SidereonMoonElevationOptions.
#[no_mangle]
pub unsafe extern "C" fn sidereon_moon_elevation_options_init(
    out_options: *mut SidereonMoonElevationOptions,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_moon_elevation_options_init",
        SidereonStatus::Panic,
        || {
            let out_options = c_try!(require_out(
                out_options,
                "sidereon_moon_elevation_options_init",
                "out_options"
            ));
            let defaults = CoreMoonElevationOptions::default();
            *out_options = SidereonMoonElevationOptions {
                elevation_threshold_deg: defaults.elevation_threshold_deg,
                step_seconds: defaults.step_seconds,
                time_tolerance_seconds: defaults.time_tolerance_seconds,
            };
            SidereonStatus::Ok
        },
    )
}

/// Find Moon elevation threshold crossings (moonrise / moonset) for a station
/// over a UTC window. Delegates to the core `find_moon_elevation_crossings`.
/// options may be NULL for the engine defaults. Variable-length output contract:
/// pass out NULL with len 0 to query the count via *out_required.
///
/// Safety: station must point to a SidereonGeodeticStation; options must be NULL
/// or point to a SidereonMoonElevationOptions; out must point to at least len
/// writable SidereonMoonElevationCrossing or be NULL when len is 0; out_written
/// and out_required must point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_find_moon_elevation_crossings(
    station: *const SidereonGeodeticStation,
    start_unix_us: i64,
    end_unix_us: i64,
    options: *const SidereonMoonElevationOptions,
    out: *mut SidereonMoonElevationCrossing,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [station, options]);
    engine_error_operation_boundary(
        "sidereon_find_moon_elevation_crossings",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_find_moon_elevation_crossings",
                out_written,
                out_required
            ));
            let station = c_try!(require_ref(
                station,
                "sidereon_find_moon_elevation_crossings",
                "station"
            ));
            let opts = c_try!(moon_elevation_options_from_c(
                "sidereon_find_moon_elevation_crossings",
                options
            ));
            let crossings = match core_find_moon_elevation_crossings(
                &station_to_core(station),
                UtcInstant::from_unix_microseconds(start_unix_us),
                UtcInstant::from_unix_microseconds(end_unix_us),
                opts,
            ) {
                Ok(crossings) => crossings,
                Err(err) => {
                    return map_event_finder_error("sidereon_find_moon_elevation_crossings", err);
                }
            };
            let values: Vec<SidereonMoonElevationCrossing> = crossings
                .iter()
                .map(|c| SidereonMoonElevationCrossing {
                    time_unix_us: c.time.unix_microseconds(),
                    kind: match c.kind {
                        MoonElevationCrossingKind::Rising => SidereonMoonRiseSetKind::Rising,
                        MoonElevationCrossingKind::Setting => SidereonMoonRiseSetKind::Setting,
                    },
                    elevation_deg: c.elevation_deg,
                })
                .collect();
            c_try!(copy_prefix_to_c(
                "sidereon_find_moon_elevation_crossings",
                "out",
                &values,
                out,
                len,
                out_written,
                out_required,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Find Moon meridian transits (upper and lower culminations) for a station over
/// a UTC window. Delegates to the core `find_moon_transits`. Variable-length
/// output contract: pass out NULL with len 0 to query the count via
/// *out_required.
///
/// Safety: station must point to a SidereonGeodeticStation; out must point to at
/// least len writable SidereonMoonTransit or be NULL when len is 0; out_written
/// and out_required must point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_find_moon_transits(
    station: *const SidereonGeodeticStation,
    start_unix_us: i64,
    end_unix_us: i64,
    step_seconds: f64,
    time_tolerance_seconds: f64,
    out: *mut SidereonMoonTransit,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [station]);
    engine_error_operation_boundary("sidereon_find_moon_transits", SidereonStatus::Panic, || {
        c_try!(init_copy_counts(
            "sidereon_find_moon_transits",
            out_written,
            out_required
        ));
        let station = c_try!(require_ref(
            station,
            "sidereon_find_moon_transits",
            "station"
        ));
        let transits = match core_find_moon_transits(
            &station_to_core(station),
            UtcInstant::from_unix_microseconds(start_unix_us),
            UtcInstant::from_unix_microseconds(end_unix_us),
            step_seconds,
            time_tolerance_seconds,
        ) {
            Ok(transits) => transits,
            Err(err) => return map_event_finder_error("sidereon_find_moon_transits", err),
        };
        let values: Vec<SidereonMoonTransit> = transits
            .iter()
            .map(|t| SidereonMoonTransit {
                time_unix_us: t.time.unix_microseconds(),
                kind: match t.kind {
                    MoonTransitKind::Upper => SidereonMoonTransitKind::Upper,
                    MoonTransitKind::Lower => SidereonMoonTransitKind::Lower,
                },
                elevation_deg: t.elevation_deg,
            })
            .collect();
        c_try!(copy_prefix_to_c(
            "sidereon_find_moon_transits",
            "out",
            &values,
            out,
            len,
            out_written,
            out_required,
        ));
        SidereonStatus::Ok
    })
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_observe(
    station: *const SidereonGeodeticStation,
    time_unix_us: i64,
    target_kind: u32,
    spk: *const SidereonSpk,
    naif_id: i32,
    barycentric_position_km: *const f64,
    barycentric_velocity_km_s: *const f64,
    options: *const SidereonObserveOptions,
    out: *mut SidereonBodyObservation,
) -> SidereonStatus {
    clear_outputs!(
        [out],
        [station, spk, barycentric_position_km => 3, barycentric_velocity_km_s => 3, options]
    );
    engine_error_operation_boundary("sidereon_observe", SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, "sidereon_observe", "out"));
        let station = c_try!(require_ref(station, "sidereon_observe", "station"));
        let station = station_to_core(station);
        let options = c_try!(observe_options_from_c(options));
        let time = UtcInstant::from_unix_microseconds(time_unix_us);
        let target = c_try!(observe_target_from_c(
            "sidereon_observe",
            target_kind,
            spk,
            naif_id,
            barycentric_position_km,
            barycentric_velocity_km_s,
            &options,
        ));
        let result = sidereon_core::astro::bodies::observe(&station, time, target, options);
        match result {
            Ok(obs) => {
                *out = body_observation_to_c(obs);
                SidereonStatus::Ok
            }
            Err(err) => map_observe_error("sidereon_observe", err),
        }
    })
}

/// The target of an observation. The analytic Sun and Moon do not use polar motion.
pub(crate) unsafe fn observe_target_from_c<'a>(
    fn_name: &str,
    target_kind: u32,
    spk: *const SidereonSpk,
    naif_id: i32,
    barycentric_position_km: *const f64,
    barycentric_velocity_km_s: *const f64,
    options: &sidereon_core::astro::bodies::ObserveOptions,
) -> Result<sidereon_core::astro::bodies::Target<'a>, SidereonStatus> {
    use sidereon_core::astro::bodies::Target;
    let target_kind = SidereonObserveTargetKind::try_from(target_kind)
        .map_err(|()| extra_invalid_arg(fn_name, "invalid target_kind"))?;
    if matches!(
        target_kind,
        SidereonObserveTargetKind::Sun | SidereonObserveTargetKind::Moon
    ) {
        reject_unused(
            fn_name,
            "a target other than the analytic Sun and Moon",
            &[("has_polar_motion", options.polar_motion.is_some())],
        )?;
    }
    Ok(match target_kind {
        SidereonObserveTargetKind::Sun => Target::Sun,
        SidereonObserveTargetKind::Moon => Target::Moon,
        SidereonObserveTargetKind::Spk => Target::Spk {
            kernel: &require_ref(spk, fn_name, "spk")?.inner,
            naif_id,
        },
        SidereonObserveTargetKind::BarycentricState => Target::BarycentricState {
            kernel: &require_ref(spk, fn_name, "spk")?.inner,
            position_km: read_vec3(fn_name, "barycentric_position_km", barycentric_position_km)?,
            velocity_km_s: read_vec3(
                fn_name,
                "barycentric_velocity_km_s",
                barycentric_velocity_km_s,
            )?,
        },
    })
}

// --- Ground-observer Sun/Moon geometry --------------------------------------

/// A geodetic ground station for the Sun/Moon observation helpers.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonGeodeticStation {
    /// Geodetic latitude, degrees (positive north).
    pub latitude_deg: f64,
    /// Geodetic longitude, degrees (positive east).
    pub longitude_deg: f64,
    /// Height above the ellipsoid, kilometers.
    pub altitude_km: f64,
}

/// On-sky angular separation in degrees between two direction vectors. Each
/// vector must point to three finite doubles and must be non-zero.
///
/// Safety: a and b must point to three doubles; out must point to a double.
#[no_mangle]
pub unsafe extern "C" fn sidereon_angular_separation_deg(
    a: *const f64,
    b: *const f64,
    out: *mut f64,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_angular_separation_deg",
        SidereonStatus::Panic,
        || {
            angle_scalar_vec3_2(
                "sidereon_angular_separation_deg",
                a,
                b,
                out,
                sidereon_core::astro::angles::angular_separation,
            )
        },
    )
}

/// On-sky angular separation in degrees between two coordinate pairs. Inputs are
/// `(lon_deg, lat_deg)` pairs, which also correspond to `(RA, Dec)` in the
/// astronomy convention. The second component must be in [-90, 90].
///
/// Safety: out must point to a double.
#[no_mangle]
pub unsafe extern "C" fn sidereon_angular_separation_coords_deg(
    a_lon_deg: f64,
    a_lat_deg: f64,
    b_lon_deg: f64,
    b_lat_deg: f64,
    out: *mut f64,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_angular_separation_coords_deg",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out,
                "sidereon_angular_separation_coords_deg",
                "out"
            ));
            *out = 0.0;
            match sidereon_core::astro::angles::angular_separation_coords(
                (a_lon_deg, a_lat_deg),
                (b_lon_deg, b_lat_deg),
            ) {
                Ok(value) => {
                    *out = value;
                    SidereonStatus::Ok
                }
                Err(err) => extra_invalid_arg("sidereon_angular_separation_coords_deg", err),
            }
        },
    )
}

/// Phase angle in degrees (Sun-satellite-observer). Delegates to
/// sidereon_core::astro::angles::phase_angle.
///
/// Safety: each pointer must point to 3 doubles; out to a double.
#[no_mangle]
pub unsafe extern "C" fn sidereon_phase_angle_deg(
    sat_pos_km: *const f64,
    sun_pos_km: *const f64,
    observer_pos_km: *const f64,
    out: *mut f64,
) -> SidereonStatus {
    ffi_boundary("sidereon_phase_angle_deg", SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, "sidereon_phase_angle_deg", "out"));
        *out = 0.0;
        let sat = c_try!(read_vec3(
            "sidereon_phase_angle_deg",
            "sat_pos_km",
            sat_pos_km
        ));
        let sun = c_try!(read_vec3(
            "sidereon_phase_angle_deg",
            "sun_pos_km",
            sun_pos_km
        ));
        let obs = c_try!(read_vec3(
            "sidereon_phase_angle_deg",
            "observer_pos_km",
            observer_pos_km
        ));
        match sidereon_core::astro::angles::phase_angle(sat, sun, obs) {
            Ok(v) => {
                *out = v;
                SidereonStatus::Ok
            }
            Err(err) => extra_invalid_arg("sidereon_phase_angle_deg", err),
        }
    })
}

/// Position angle in degrees, in [0, 360), of the `to` coordinate as seen from
/// `from`, measured from North through East. Inputs are `(lon_deg, lat_deg)`
/// pairs, which also correspond to `(RA, Dec)` in the astronomy convention.
///
/// Safety: out must point to a double.
#[no_mangle]
pub unsafe extern "C" fn sidereon_position_angle_deg(
    from_lon_deg: f64,
    from_lat_deg: f64,
    to_lon_deg: f64,
    to_lat_deg: f64,
    out: *mut f64,
) -> SidereonStatus {
    ffi_boundary("sidereon_position_angle_deg", SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, "sidereon_position_angle_deg", "out"));
        *out = 0.0;
        match sidereon_core::astro::angles::position_angle(
            (from_lon_deg, from_lat_deg),
            (to_lon_deg, to_lat_deg),
        ) {
            Ok(value) => {
                *out = value;
                SidereonStatus::Ok
            }
            Err(err) => extra_invalid_arg("sidereon_position_angle_deg", err),
        }
    })
}

unsafe fn sun_moon_epoch_batch(
    fn_name: &str,
    args: SunMoonEpochBatchArgs,
    compute: impl Fn(
        &sidereon_core::astro::time::scales::TimeScales,
    ) -> Result<
        sidereon_core::astro::bodies::SunMoon,
        sidereon_core::astro::bodies::SunMoonError,
    >,
) -> SidereonStatus {
    let epochs = c_try!(require_slice(
        args.epochs_unix_us,
        args.count,
        fn_name,
        "epochs_unix_us"
    ));
    let flat_len = c_try!(checked_epoch_vec3_output_len(fn_name, epochs.len()));
    let mut sun = Vec::with_capacity(flat_len);
    let mut moon = Vec::with_capacity(flat_len);
    for &epoch_unix_us in epochs {
        let ts = match try_time_scales_for_sun_moon(epoch_unix_us) {
            Ok(ts) => ts,
            Err(err) => return map_sun_moon_error(fn_name, err),
        };
        let sm = match compute(&ts) {
            Ok(sm) => sm,
            Err(err) => return map_sun_moon_error(fn_name, err),
        };
        sun.extend_from_slice(&sm.sun);
        moon.extend_from_slice(&sm.moon);
    }
    c_try!(require_room(
        fn_name,
        "out_moon_m",
        args.out_moon_m,
        args.moon_len,
        moon.len()
    ));
    c_try!(copy_exact_f64s(
        fn_name,
        "out_sun_m",
        args.out_sun_m,
        args.sun_len,
        &sun
    ));
    c_try!(copy_exact_f64s(
        fn_name,
        "out_moon_m",
        args.out_moon_m,
        args.moon_len,
        &moon
    ));
    SidereonStatus::Ok
}

// --- Nutation / precession (sidereon_core::astro::frames) --------------------

fn map_nutation_error(fn_name: &str, err: ft_nutation::NutationError) -> SidereonStatus {
    extra_invalid_arg(fn_name, err)
}

fn map_precession_error(fn_name: &str, err: ft_precession::PrecessionError) -> SidereonStatus {
    extra_invalid_arg(fn_name, err)
}

pub(crate) fn body_observation_to_c(
    value: sidereon_core::astro::bodies::Observation,
) -> SidereonBodyObservation {
    SidereonBodyObservation {
        astrometric: equatorial_to_c(value.astrometric),
        apparent_icrs: equatorial_to_c(value.apparent_icrs),
        apparent: equatorial_to_c(value.apparent),
        horizontal: horizontal_to_c(value.horizontal),
        hour_angle_deg: value.hour_angle_deg,
        hour_angle_hours: value.hour_angle_hours,
        ecliptic: ecliptic_to_c(value.ecliptic),
        reduced: value.reduced,
    }
}

pub(crate) fn observe_options_from_c(
    options: *const SidereonObserveOptions,
) -> Result<sidereon_core::astro::bodies::ObserveOptions, SidereonStatus> {
    let Some(options) = (unsafe { options.as_ref() }) else {
        return Ok(sidereon_core::astro::bodies::ObserveOptions::default());
    };
    Ok(sidereon_core::astro::bodies::ObserveOptions::default()
        .with_polar_motion(options.has_polar_motion.then_some(
            sidereon_core::astro::frames::transforms::PolarMotion {
                xp_rad: options.xp_rad,
                yp_rad: options.yp_rad,
            },
        ))
        .with_refraction(options.has_refraction.then_some(
            sidereon_core::astro::bodies::Refraction {
                pressure_mbar: options.refraction.pressure_mbar,
                temperature_c: options.refraction.temperature_c,
            },
        ))
        .with_deflection(options.deflection)
        .with_aberration(options.aberration))
}

pub(crate) fn map_observe_error(
    fn_name: &str,
    err: sidereon_core::astro::bodies::ObserveError,
) -> SidereonStatus {
    record_engine_error(
        SidereonEngineErrorFamily::Observe,
        fn_name,
        observe_error_value(&err),
    );
    set_last_error(format!("{fn_name}: {err}"));
    use sidereon_core::astro::bodies::ObserveError as E;
    match &err {
        E::FrameTransform(cause) if frame_refuses_ut1(cause) => SidereonStatus::Ut1OutsideCoverage,
        E::SunMoon(cause) if sun_moon_refuses_ut1(cause) => SidereonStatus::Ut1OutsideCoverage,
        _ => SidereonStatus::Solve,
    }
}

pub(crate) fn map_almanac_error(
    fn_name: &str,
    err: sidereon_core::astro::almanac::AlmanacError,
) -> SidereonStatus {
    record_engine_error(
        SidereonEngineErrorFamily::Almanac,
        fn_name,
        almanac_error_value(&err),
    );
    set_last_error(format!("{fn_name}: {err}"));
    use sidereon_core::astro::almanac::AlmanacError as E;
    use sidereon_core::astro::events::EventFinderError as F;
    match &err {
        E::Ut1OutsideCoverage(_) | E::Finder(F::Ut1OutsideCoverage(_)) => {
            SidereonStatus::Ut1OutsideCoverage
        }
        E::InvalidInput { .. } | E::Finder(F::InvalidInput { .. }) => {
            SidereonStatus::InvalidArgument
        }
        E::Spk(_) | E::Frame(_) | E::EphemerisRequired | E::InferiorPlanetOpposition => {
            SidereonStatus::Solve
        }
        // `AlmanacError` is non-exhaustive: a failure a later engine adds keeps
        // the engine's text, variant name included, in the message.
        other => {
            set_last_error(format!("{fn_name}: {other} ({other:?})"));
            SidereonStatus::Solve
        }
    }
}

pub(crate) fn planet_from_c(
    fn_name: &str,
    value: u32,
) -> Result<sidereon_core::astro::almanac::Planet, SidereonStatus> {
    match SidereonPlanet::try_from(value) {
        Ok(SidereonPlanet::Mercury) => Ok(sidereon_core::astro::almanac::Planet::Mercury),
        Ok(SidereonPlanet::Venus) => Ok(sidereon_core::astro::almanac::Planet::Venus),
        Ok(SidereonPlanet::Mars) => Ok(sidereon_core::astro::almanac::Planet::Mars),
        Ok(SidereonPlanet::Jupiter) => Ok(sidereon_core::astro::almanac::Planet::Jupiter),
        Ok(SidereonPlanet::Saturn) => Ok(sidereon_core::astro::almanac::Planet::Saturn),
        Ok(SidereonPlanet::Uranus) => Ok(sidereon_core::astro::almanac::Planet::Uranus),
        Ok(SidereonPlanet::Neptune) => Ok(sidereon_core::astro::almanac::Planet::Neptune),
        Err(()) => {
            set_last_error(format!("{fn_name}: invalid planet {value}"));
            Err(SidereonStatus::InvalidArgument)
        }
    }
}

fn planet_to_c(value: sidereon_core::astro::almanac::Planet) -> SidereonPlanet {
    match value {
        sidereon_core::astro::almanac::Planet::Mercury => SidereonPlanet::Mercury,
        sidereon_core::astro::almanac::Planet::Venus => SidereonPlanet::Venus,
        sidereon_core::astro::almanac::Planet::Mars => SidereonPlanet::Mars,
        sidereon_core::astro::almanac::Planet::Jupiter => SidereonPlanet::Jupiter,
        sidereon_core::astro::almanac::Planet::Saturn => SidereonPlanet::Saturn,
        sidereon_core::astro::almanac::Planet::Uranus => SidereonPlanet::Uranus,
        sidereon_core::astro::almanac::Planet::Neptune => SidereonPlanet::Neptune,
        _ => SidereonPlanet::Mercury,
    }
}

fn planetary_kind_from_c(
    fn_name: &str,
    value: u32,
) -> Result<sidereon_core::astro::almanac::PlanetaryEventKind, SidereonStatus> {
    match SidereonPlanetaryEventKind::try_from(value) {
        Ok(SidereonPlanetaryEventKind::Conjunction) => {
            Ok(sidereon_core::astro::almanac::PlanetaryEventKind::Conjunction)
        }
        Ok(SidereonPlanetaryEventKind::Opposition) => {
            Ok(sidereon_core::astro::almanac::PlanetaryEventKind::Opposition)
        }
        Err(()) => {
            set_last_error(format!("{fn_name}: invalid planetary event kind {value}"));
            Err(SidereonStatus::InvalidArgument)
        }
    }
}

fn season_kind_to_c(value: sidereon_core::astro::almanac::SeasonKind) -> SidereonSeasonKind {
    match value {
        sidereon_core::astro::almanac::SeasonKind::MarchEquinox => SidereonSeasonKind::MarchEquinox,
        sidereon_core::astro::almanac::SeasonKind::JuneSolstice => SidereonSeasonKind::JuneSolstice,
        sidereon_core::astro::almanac::SeasonKind::SeptemberEquinox => {
            SidereonSeasonKind::SeptemberEquinox
        }
        sidereon_core::astro::almanac::SeasonKind::DecemberSolstice => {
            SidereonSeasonKind::DecemberSolstice
        }
        _ => SidereonSeasonKind::MarchEquinox,
    }
}

fn moon_phase_kind_to_c(
    value: sidereon_core::astro::almanac::MoonPhaseKind,
) -> SidereonMoonPhaseKind {
    match value {
        sidereon_core::astro::almanac::MoonPhaseKind::New => SidereonMoonPhaseKind::New,
        sidereon_core::astro::almanac::MoonPhaseKind::FirstQuarter => {
            SidereonMoonPhaseKind::FirstQuarter
        }
        sidereon_core::astro::almanac::MoonPhaseKind::Full => SidereonMoonPhaseKind::Full,
        sidereon_core::astro::almanac::MoonPhaseKind::LastQuarter => {
            SidereonMoonPhaseKind::LastQuarter
        }
        _ => SidereonMoonPhaseKind::New,
    }
}

fn almanac_eclipse_kind_to_c(
    value: sidereon_core::astro::almanac::EclipseKind,
) -> SidereonAlmanacEclipseKind {
    match value {
        sidereon_core::astro::almanac::EclipseKind::LunarPenumbral => {
            SidereonAlmanacEclipseKind::LunarPenumbral
        }
        sidereon_core::astro::almanac::EclipseKind::LunarPartial => {
            SidereonAlmanacEclipseKind::LunarPartial
        }
        sidereon_core::astro::almanac::EclipseKind::LunarTotal => {
            SidereonAlmanacEclipseKind::LunarTotal
        }
        sidereon_core::astro::almanac::EclipseKind::SolarPartial => {
            SidereonAlmanacEclipseKind::SolarPartial
        }
        sidereon_core::astro::almanac::EclipseKind::SolarAnnular => {
            SidereonAlmanacEclipseKind::SolarAnnular
        }
        sidereon_core::astro::almanac::EclipseKind::SolarTotal => {
            SidereonAlmanacEclipseKind::SolarTotal
        }
        sidereon_core::astro::almanac::EclipseKind::SolarHybrid => {
            SidereonAlmanacEclipseKind::SolarHybrid
        }
        _ => SidereonAlmanacEclipseKind::LunarPenumbral,
    }
}

fn surface_point_to_c(point: SurfacePoint) -> SidereonSurfacePoint {
    SidereonSurfacePoint {
        latitude_deg: point.latitude_deg,
        longitude_deg: point.longitude_deg,
    }
}

pub(crate) fn station_to_core(station: &SidereonGeodeticStation) -> GeodeticStationKm {
    GeodeticStationKm {
        latitude_deg: station.latitude_deg,
        longitude_deg: station.longitude_deg,
        altitude_km: station.altitude_km,
    }
}

pub(crate) fn body_az_el_to_c(azel: sidereon_core::astro::bodies::BodyAzEl) -> SidereonBodyAzEl {
    SidereonBodyAzEl {
        azimuth_deg: azel.azimuth_deg,
        elevation_deg: azel.elevation_deg,
        range_km: azel.range_km,
    }
}

/// Map a ground-observer body error to a status code. A station/frame input
/// failure reports SIDEREON_STATUS_INVALID_ARGUMENT; an ephemeris or
/// phase-angle geometry failure reports SIDEREON_STATUS_SOLVE.
pub(crate) fn map_body_observation_error(
    fn_name: &str,
    err: BodyObservationError,
) -> SidereonStatus {
    record_engine_error(
        SidereonEngineErrorFamily::BodyObservation,
        fn_name,
        body_observation_error_value(&err),
    );
    set_last_error(format!("{fn_name}: {err}"));
    match err {
        BodyObservationError::FrameTransform(cause) if frame_refuses_ut1(&cause) => {
            SidereonStatus::Ut1OutsideCoverage
        }
        BodyObservationError::Ephemeris(cause) if sun_moon_refuses_ut1(&cause) => {
            SidereonStatus::Ut1OutsideCoverage
        }
        BodyObservationError::FrameTransform(_) => SidereonStatus::InvalidArgument,
        BodyObservationError::Ephemeris(_) | BodyObservationError::Angle(_) => {
            SidereonStatus::Solve
        }
    }
}

/// Map an event-finder error to a status code. Its only cause is an invalid
/// window/cadence input, reported as SIDEREON_STATUS_INVALID_ARGUMENT.
pub(crate) fn map_event_finder_error(fn_name: &str, err: EventFinderError) -> SidereonStatus {
    record_engine_error(
        SidereonEngineErrorFamily::EventFinder,
        fn_name,
        crate::tca::event_finder_error_value(&err),
    );
    set_last_error(format!("{fn_name}: {err}"));
    match err {
        EventFinderError::InvalidInput { .. } => SidereonStatus::InvalidArgument,
        EventFinderError::Ut1OutsideCoverage(_) => SidereonStatus::Ut1OutsideCoverage,
    }
}

pub(crate) unsafe fn moon_elevation_options_from_c(
    fn_name: &str,
    options: *const SidereonMoonElevationOptions,
) -> Result<CoreMoonElevationOptions, SidereonStatus> {
    if options.is_null() {
        return Ok(CoreMoonElevationOptions::default());
    }
    let options = require_ref(options, fn_name, "options")?;
    let mut o = CoreMoonElevationOptions::default();
    o.elevation_threshold_deg = options.elevation_threshold_deg;
    o.step_seconds = options.step_seconds;
    o.time_tolerance_seconds = options.time_tolerance_seconds;
    Ok(o)
}

fn checked_epoch_vec3_output_len(fn_name: &str, count: usize) -> Result<usize, SidereonStatus> {
    if count == 0 {
        set_last_error(format!("{fn_name}: epochs_unix_us must not be empty"));
        return Err(SidereonStatus::InvalidArgument);
    }
    let len = count.checked_mul(3).ok_or_else(|| {
        set_last_error(format!("{fn_name}: epoch count is too large"));
        SidereonStatus::InvalidArgument
    })?;
    validate_element_count::<f64>(fn_name, "epoch_count", len)?;
    Ok(len)
}

fn equatorial_to_c(value: sidereon_core::astro::bodies::Equatorial) -> SidereonEquatorial {
    SidereonEquatorial {
        right_ascension_deg: value.right_ascension_deg,
        right_ascension_hours: value.right_ascension_hours,
        declination_deg: value.declination_deg,
        distance_km: value.distance_km,
    }
}

fn horizontal_to_c(value: sidereon_core::astro::bodies::Horizontal) -> SidereonHorizontal {
    SidereonHorizontal {
        azimuth_deg: value.azimuth_deg,
        elevation_deg: value.elevation_deg,
        range_km: value.range_km,
    }
}

fn ecliptic_to_c(value: sidereon_core::astro::bodies::Ecliptic) -> SidereonEcliptic {
    SidereonEcliptic {
        longitude_deg: value.longitude_deg,
        latitude_deg: value.latitude_deg,
        distance_km: value.distance_km,
    }
}

/// Analytic geocentric positions of the Sun and Moon on GCRS axes.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SidereonSunMoon {
    /// Sun position in metres.
    pub sun_m: [f64; 3],
    /// Moon position in metres.
    pub moon_m: [f64; 3],
}

unsafe fn write_gcrs_sun_moon(
    operation: &str,
    out: *mut SidereonSunMoon,
    evaluate: impl FnOnce() -> Result<
        sidereon_core::astro::bodies::SunMoon,
        sidereon_core::astro::bodies::SunMoonError,
    >,
) -> SidereonStatus {
    engine_error_operation_boundary(operation, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, operation, "out"));
        out.write(SidereonSunMoon::default());
        let value = c_try!(evaluate().map_err(|err| map_sun_moon_error(operation, err)));
        out.write(SidereonSunMoon {
            sun_m: value.sun,
            moon_m: value.moon,
        });
        SidereonStatus::Ok
    })
}

/// Evaluate geocentric Sun and Moon positions in GCRS at TT Julian centuries past J2000.
///
/// Safety: out must point to writable storage for one position record.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sun_moon_gcrs(
    tt_julian_centuries: f64,
    out: *mut SidereonSunMoon,
) -> SidereonStatus {
    write_gcrs_sun_moon("sidereon_sun_moon_gcrs", out, || {
        sidereon_core::astro::bodies::sun_moon_gcrs(tt_julian_centuries)
    })
}

/// Evaluate geocentric Sun and Moon positions in GCRS at a UTC epoch in Unix microseconds.
///
/// Safety: out must point to writable storage for one position record.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sun_moon_gcrs_at(
    epoch_unix_us: i64,
    out: *mut SidereonSunMoon,
) -> SidereonStatus {
    write_gcrs_sun_moon("sidereon_sun_moon_gcrs_at", out, || {
        sidereon_core::astro::bodies::sun_moon_gcrs_at(&try_time_scales_for_sun_moon(
            epoch_unix_us,
        )?)
    })
}

/// Evaluate geocentric Sun and Moon positions in GCRS at TDB seconds past J2000.
///
/// Safety: out must point to writable storage for one position record.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sun_moon_gcrs_at_tdb_seconds(
    epoch_tdb_seconds: f64,
    out: *mut SidereonSunMoon,
) -> SidereonStatus {
    write_gcrs_sun_moon("sidereon_sun_moon_gcrs_at_tdb_seconds", out, || {
        sidereon_core::astro::bodies::sun_moon_gcrs_at_tdb_seconds(epoch_tdb_seconds)
    })
}

/// Solar lighting function for radiation pressure.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SidereonShadowFunction {
    /// Apparent-disc occultation.
    #[default]
    ApparentDisc = 0,
    /// Linear conical Earth shadow.
    Conical = 1,
}

/// Fraction in shadow and its derivative with respect to satellite position.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SidereonShadowGradient {
    /// Fraction of the solar disc in shadow.
    pub fraction: f64,
    /// Partial derivatives with respect to satellite coordinates, per km.
    pub gradient_per_km: [f64; 3],
}

fn eclipse_error_value(
    error: sidereon_core::astro::events::eclipse::EclipseError,
) -> serde_json::Value {
    let sidereon_core::astro::events::eclipse::EclipseError::InvalidInput { field, reason } = error;
    error_node(
        "invalid_input",
        serde_json::json!({"field":field, "reason":reason}),
    )
}

fn map_eclipse_error(
    operation: &str,
    error: sidereon_core::astro::events::eclipse::EclipseError,
) -> SidereonStatus {
    record_engine_error(
        SidereonEngineErrorFamily::Eclipse,
        operation,
        eclipse_error_value(error),
    );
    extra_invalid_arg(operation, error)
}

fn map_shadow_gradient_error(
    operation: &str,
    error: sidereon_core::astro::events::eclipse::ShadowGradientError,
) -> SidereonStatus {
    use sidereon_core::astro::events::eclipse::ShadowGradientError;
    let detail = match error {
        ShadowGradientError::Eclipse(cause) => error_node(
            "eclipse",
            serde_json::json!({"cause":eclipse_error_value(cause)}),
        ),
        ShadowGradientError::NumericalFailure => {
            error_node("numerical_failure", serde_json::json!({}))
        }
        _ => error_node("unknown", serde_json::json!({})),
    };
    record_engine_error(SidereonEngineErrorFamily::ShadowGradient, operation, detail);
    extra_invalid_arg(operation, error)
}

/// Evaluate the fraction in lunar shadow.
///
/// Safety: each position points to three doubles in km and out points to
/// writable storage for one result. The output and inputs must be disjoint.
#[no_mangle]
pub unsafe extern "C" fn sidereon_eclipse_moon_shadow_fraction(
    sat_pos_km: *const f64,
    sun_pos_km: *const f64,
    moon_pos_km: *const f64,
    out: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_eclipse_moon_shadow_fraction";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        out.write(0.0);
        let sat = c_try!(read_vec3(OP, "sat_pos_km", sat_pos_km));
        let sun = c_try!(read_vec3(OP, "sun_pos_km", sun_pos_km));
        let moon = c_try!(read_vec3(OP, "moon_pos_km", moon_pos_km));
        let value = c_try!(sidereon_core::astro::events::eclipse::moon_shadow_fraction(
            sat, sun, moon
        )
        .map_err(|err| map_eclipse_error(OP, err)));
        out.write(value);
        SidereonStatus::Ok
    })
}

/// Evaluate combined Earth and Moon occultation with spherical Earth.
///
/// Safety: each position points to three doubles in km and out points to
/// writable storage for one result. The output and inputs must be disjoint.
#[no_mangle]
pub unsafe extern "C" fn sidereon_eclipse_shadow_fraction_with_moon(
    sat_pos_km: *const f64,
    sun_pos_km: *const f64,
    moon_pos_km: *const f64,
    out: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_eclipse_shadow_fraction_with_moon";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        out.write(0.0);
        let sat = c_try!(read_vec3(OP, "sat_pos_km", sat_pos_km));
        let sun = c_try!(read_vec3(OP, "sun_pos_km", sun_pos_km));
        let moon = c_try!(read_vec3(OP, "moon_pos_km", moon_pos_km));
        let value = c_try!(
            sidereon_core::astro::events::eclipse::shadow_fraction_with_moon(sat, sun, moon)
                .map_err(|err| map_eclipse_error(OP, err))
        );
        out.write(value);
        SidereonStatus::Ok
    })
}

/// Evaluate combined Earth and Moon occultation with the selected Earth figure.
///
/// Safety: each position points to three doubles in km and out points to
/// writable storage for one result. The output and inputs must be disjoint.
#[no_mangle]
pub unsafe extern "C" fn sidereon_eclipse_shadow_fraction_with_model_and_moon(
    sat_pos_km: *const f64,
    sun_pos_km: *const f64,
    moon_pos_km: *const f64,
    model: u32,
    out: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_eclipse_shadow_fraction_with_model_and_moon";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        out.write(0.0);
        let sat = c_try!(read_vec3(OP, "sat_pos_km", sat_pos_km));
        let sun = c_try!(read_vec3(OP, "sun_pos_km", sun_pos_km));
        let moon = c_try!(read_vec3(OP, "moon_pos_km", moon_pos_km));
        let model = c_try!(earth_shadow_model_from_c(OP, model));
        let value = c_try!(
            sidereon_core::astro::events::eclipse::shadow_fraction_with_model_and_moon(
                sat, sun, moon, model
            )
            .map_err(|err| map_eclipse_error(OP, err))
        );
        out.write(value);
        SidereonStatus::Ok
    })
}

/// Classify combined Earth and Moon occultation with spherical Earth.
///
/// Safety: each position points to three doubles in km and out points to
/// writable storage for one result. The output and inputs must be disjoint.
#[no_mangle]
pub unsafe extern "C" fn sidereon_eclipse_status_with_moon(
    sat_pos_km: *const f64,
    sun_pos_km: *const f64,
    moon_pos_km: *const f64,
    out: *mut SidereonEclipseStatus,
) -> SidereonStatus {
    const OP: &str = "sidereon_eclipse_status_with_moon";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        out.write(SidereonEclipseStatus::Sunlit);
        let sat = c_try!(read_vec3(OP, "sat_pos_km", sat_pos_km));
        let sun = c_try!(read_vec3(OP, "sun_pos_km", sun_pos_km));
        let moon = c_try!(read_vec3(OP, "moon_pos_km", moon_pos_km));
        let value = c_try!(
            sidereon_core::astro::events::eclipse::status_with_moon(sat, sun, moon)
                .map_err(|err| map_eclipse_error(OP, err))
        );
        out.write(match value {
            sidereon_core::astro::events::eclipse::EclipseStatus::Sunlit => {
                SidereonEclipseStatus::Sunlit
            }
            sidereon_core::astro::events::eclipse::EclipseStatus::Penumbra => {
                SidereonEclipseStatus::Penumbra
            }
            sidereon_core::astro::events::eclipse::EclipseStatus::Umbra => {
                SidereonEclipseStatus::Umbra
            }
        });
        SidereonStatus::Ok
    })
}

/// Classify combined Earth and Moon occultation with the selected Earth figure.
///
/// Safety: each position points to three doubles in km and out points to
/// writable storage for one result. The output and inputs must be disjoint.
#[no_mangle]
pub unsafe extern "C" fn sidereon_eclipse_status_with_model_and_moon(
    sat_pos_km: *const f64,
    sun_pos_km: *const f64,
    moon_pos_km: *const f64,
    model: u32,
    out: *mut SidereonEclipseStatus,
) -> SidereonStatus {
    const OP: &str = "sidereon_eclipse_status_with_model_and_moon";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        out.write(SidereonEclipseStatus::Sunlit);
        let sat = c_try!(read_vec3(OP, "sat_pos_km", sat_pos_km));
        let sun = c_try!(read_vec3(OP, "sun_pos_km", sun_pos_km));
        let moon = c_try!(read_vec3(OP, "moon_pos_km", moon_pos_km));
        let model = c_try!(earth_shadow_model_from_c(OP, model));
        let value = c_try!(
            sidereon_core::astro::events::eclipse::status_with_model_and_moon(
                sat, sun, moon, model
            )
            .map_err(|err| map_eclipse_error(OP, err))
        );
        out.write(match value {
            sidereon_core::astro::events::eclipse::EclipseStatus::Sunlit => {
                SidereonEclipseStatus::Sunlit
            }
            sidereon_core::astro::events::eclipse::EclipseStatus::Penumbra => {
                SidereonEclipseStatus::Penumbra
            }
            sidereon_core::astro::events::eclipse::EclipseStatus::Umbra => {
                SidereonEclipseStatus::Umbra
            }
        });
        SidereonStatus::Ok
    })
}

/// Evaluate Earth apparent-disc solar lighting ratio in SI metres using Orekit's
/// masking formula.
///
/// Safety: each position points to three doubles in metres and out points to
/// writable storage for one result.
#[no_mangle]
pub unsafe extern "C" fn sidereon_orekit_earth_lighting_ratio_m(
    sat_pos_m: *const f64,
    sun_pos_m: *const f64,
    model: u32,
    out: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_orekit_earth_lighting_ratio_m";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        out.write(0.0);
        let sat = c_try!(read_vec3(OP, "sat_pos_m", sat_pos_m));
        let sun = c_try!(read_vec3(OP, "sun_pos_m", sun_pos_m));
        let model = c_try!(earth_shadow_model_from_c(OP, model));
        let value = c_try!(
            sidereon_core::astro::events::eclipse::orekit_earth_lighting_ratio_m(sat, sun, model)
                .map_err(|err| map_eclipse_error(OP, err))
        );
        out.write(value);
        SidereonStatus::Ok
    })
}

/// Evaluate lunar apparent-disc solar lighting ratio in SI metres using Orekit's
/// masking formula.
///
/// Safety: each position points to three doubles in metres and out points to
/// writable storage for one result.
#[no_mangle]
pub unsafe extern "C" fn sidereon_orekit_moon_lighting_ratio_m(
    sat_pos_m: *const f64,
    sun_pos_m: *const f64,
    moon_pos_m: *const f64,
    out: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_orekit_moon_lighting_ratio_m";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        out.write(0.0);
        let sat = c_try!(read_vec3(OP, "sat_pos_m", sat_pos_m));
        let sun = c_try!(read_vec3(OP, "sun_pos_m", sun_pos_m));
        let moon = c_try!(read_vec3(OP, "moon_pos_m", moon_pos_m));
        let value = c_try!(
            sidereon_core::astro::events::eclipse::orekit_moon_lighting_ratio_m(sat, sun, moon)
                .map_err(|err| map_eclipse_error(OP, err))
        );
        out.write(value);
        SidereonStatus::Ok
    })
}

/// Evaluate combined Earth and Moon apparent-disc solar lighting ratio in SI metres
/// using Orekit's mutual-eclipse formula.
///
/// Safety: each position points to three doubles in metres and out points to
/// writable storage for one result.
#[no_mangle]
pub unsafe extern "C" fn sidereon_orekit_earth_moon_lighting_ratio_m(
    sat_pos_m: *const f64,
    sun_pos_m: *const f64,
    moon_pos_m: *const f64,
    model: u32,
    out: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_orekit_earth_moon_lighting_ratio_m";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        out.write(0.0);
        let sat = c_try!(read_vec3(OP, "sat_pos_m", sat_pos_m));
        let sun = c_try!(read_vec3(OP, "sun_pos_m", sun_pos_m));
        let moon = c_try!(read_vec3(OP, "moon_pos_m", moon_pos_m));
        let model = c_try!(earth_shadow_model_from_c(OP, model));
        let value = c_try!(
            sidereon_core::astro::events::eclipse::orekit_earth_moon_lighting_ratio_m(
                sat, sun, moon, model
            )
            .map_err(|err| map_eclipse_error(OP, err))
        );
        out.write(value);
        SidereonStatus::Ok
    })
}

/// Evaluate combined Earth and Moon apparent-disc shadow fraction in SI metres
/// using Orekit's mutual-eclipse formula (`1 - lighting_ratio`).
///
/// Safety: each position points to three doubles in metres and out points to
/// writable storage for one result.
#[no_mangle]
pub unsafe extern "C" fn sidereon_orekit_earth_moon_shadow_fraction_m(
    sat_pos_m: *const f64,
    sun_pos_m: *const f64,
    moon_pos_m: *const f64,
    model: u32,
    out: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_orekit_earth_moon_shadow_fraction_m";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        out.write(0.0);
        let sat = c_try!(read_vec3(OP, "sat_pos_m", sat_pos_m));
        let sun = c_try!(read_vec3(OP, "sun_pos_m", sun_pos_m));
        let moon = c_try!(read_vec3(OP, "moon_pos_m", moon_pos_m));
        let model = c_try!(earth_shadow_model_from_c(OP, model));
        let value = c_try!(
            sidereon_core::astro::events::eclipse::orekit_earth_moon_shadow_fraction_m(
                sat, sun, moon, model
            )
            .map_err(|err| map_eclipse_error(OP, err))
        );
        out.write(value);
        SidereonStatus::Ok
    })
}

/// Evaluate spherical Earth conical shadow and its position derivative.
///
/// Safety: each position points to three doubles in km and out points to
/// writable storage for one result. The output and inputs must be disjoint.
#[no_mangle]
pub unsafe extern "C" fn sidereon_eclipse_shadow_fraction_with_gradient(
    sat_pos_km: *const f64,
    sun_pos_km: *const f64,
    out: *mut SidereonShadowGradient,
) -> SidereonStatus {
    const OP: &str = "sidereon_eclipse_shadow_fraction_with_gradient";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        out.write(SidereonShadowGradient::default());
        let sat = c_try!(read_vec3(OP, "sat_pos_km", sat_pos_km));
        let sun = c_try!(read_vec3(OP, "sun_pos_km", sun_pos_km));
        let value = c_try!(
            sidereon_core::astro::events::eclipse::shadow_fraction_with_gradient(sat, sun)
                .map_err(|err| map_shadow_gradient_error(OP, err))
        );
        out.write(SidereonShadowGradient {
            fraction: value.0,
            gradient_per_km: value.1,
        });
        SidereonStatus::Ok
    })
}

/// Evaluate conical shadow and its position derivative for the selected Earth figure.
///
/// Safety: each position points to three doubles in km and out points to
/// writable storage for one result. The output and inputs must be disjoint.
#[no_mangle]
pub unsafe extern "C" fn sidereon_eclipse_shadow_fraction_with_model_and_gradient(
    sat_pos_km: *const f64,
    sun_pos_km: *const f64,
    model: u32,
    out: *mut SidereonShadowGradient,
) -> SidereonStatus {
    const OP: &str = "sidereon_eclipse_shadow_fraction_with_model_and_gradient";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        out.write(SidereonShadowGradient::default());
        let sat = c_try!(read_vec3(OP, "sat_pos_km", sat_pos_km));
        let sun = c_try!(read_vec3(OP, "sun_pos_km", sun_pos_km));
        let model = c_try!(earth_shadow_model_from_c(OP, model));
        let value = c_try!(
            sidereon_core::astro::events::eclipse::shadow_fraction_with_model_and_gradient(
                sat, sun, model
            )
            .map_err(|err| map_shadow_gradient_error(OP, err))
        );
        out.write(SidereonShadowGradient {
            fraction: value.0,
            gradient_per_km: value.1,
        });
        SidereonStatus::Ok
    })
}

/// Evaluate the apparent-disc Earth and Moon shadow and its position derivative.
///
/// Safety: each position points to three doubles in km and out points to
/// writable storage for one result. The output and inputs must be disjoint.
#[no_mangle]
pub unsafe extern "C" fn sidereon_eclipse_shadow_fraction_with_model_moon_and_gradient(
    sat_pos_km: *const f64,
    sun_pos_km: *const f64,
    moon_pos_km: *const f64,
    model: u32,
    out: *mut SidereonShadowGradient,
) -> SidereonStatus {
    const OP: &str = "sidereon_eclipse_shadow_fraction_with_model_moon_and_gradient";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        out.write(SidereonShadowGradient::default());
        let sat = c_try!(read_vec3(OP, "sat_pos_km", sat_pos_km));
        let sun = c_try!(read_vec3(OP, "sun_pos_km", sun_pos_km));
        let moon = c_try!(read_vec3(OP, "moon_pos_km", moon_pos_km));
        let model = c_try!(earth_shadow_model_from_c(OP, model));
        let value = c_try!(
            sidereon_core::astro::events::eclipse::shadow_fraction_with_model_moon_and_gradient(
                sat, sun, moon, model
            )
            .map_err(|err| map_shadow_gradient_error(OP, err))
        );
        out.write(SidereonShadowGradient {
            fraction: value.0,
            gradient_per_km: value.1,
        });
        SidereonStatus::Ok
    })
}

/// IAU 2015 nominal solar radius in kilometres.
#[no_mangle]
pub extern "C" fn sidereon_iau_2015_solar_radius_km() -> f64 {
    sidereon_core::astro::constants::astro::IAU_2015_SOLAR_RADIUS_KM
}

#[cfg(test)]
mod shadow_error_tests {
    use super::*;
    use crate::engine_error::snapshot_engine_error_for_test;

    #[test]
    fn antumbra_axis_refuses_gradient() {
        let satellite = [-2_000_000.0, 0.0, 0.0];
        let sun = [150_000_000.0, 0.0, 0.0];
        let mut result = SidereonShadowGradient::default();
        assert_eq!(
            unsafe {
                sidereon_eclipse_shadow_fraction_with_gradient(
                    satellite.as_ptr(),
                    sun.as_ptr(),
                    &mut result,
                )
            },
            SidereonStatus::InvalidArgument,
        );
        let (info, detail) = snapshot_engine_error_for_test().unwrap();
        assert_eq!(info.family, SidereonEngineErrorFamily::ShadowGradient);
        let detail: serde_json::Value = serde_json::from_str(&detail).unwrap();
        assert_eq!(detail["error"]["kind"], "numerical_failure");
        assert_eq!(detail["error"]["fields"], serde_json::json!({}));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine_error::{
        clear_engine_error, snapshot_engine_error_for_test, SidereonEngineErrorFamily,
    };
    use serde_json::json;
    use sidereon_core::astro::almanac::AlmanacError;
    use sidereon_core::astro::angles::AngleError;
    use sidereon_core::astro::bodies::observe::{BodyObservationError, ObserveError};
    use sidereon_core::astro::bodies::SunMoonError;
    use sidereon_core::astro::events::EventFinderError;
    use sidereon_core::astro::frames::transforms::FrameTransformError;
    use sidereon_core::astro::spk::SpkError;
    use sidereon_core::astro::time::DegradeReason;

    #[test]
    fn test_sun_moon_error_value_variants() {
        let cases = [
            (
                SunMoonError::InvalidInput {
                    field: "t",
                    reason: "not finite",
                },
                json!({
                    "kind": "invalid_input",
                    "fields": { "field": "t", "reason": "not finite" }
                }),
            ),
            (
                SunMoonError::FrameTransform(FrameTransformError::Ut1OutsideCoverage {
                    reason: DegradeReason::BeforeCoverage,
                }),
                json!({
                    "kind": "frame_transform",
                    "fields": {
                        "cause": {
                            "kind": "ut1_outside_coverage",
                            "fields": { "reason": "before_coverage" }
                        }
                    }
                }),
            ),
            (
                SunMoonError::FrameTransform(FrameTransformError::InvalidInput {
                    field: "jd_tt",
                    reason: "out of range",
                }),
                json!({
                    "kind": "frame_transform",
                    "fields": {
                        "cause": {
                            "kind": "invalid_input",
                            "fields": { "field": "jd_tt", "reason": "out of range" }
                        }
                    }
                }),
            ),
        ];

        for (err, expected) in cases {
            assert_eq!(sun_moon_error_value(&err), expected);
        }
    }

    #[test]
    fn test_angle_error_value_variants() {
        let cases = [
            (
                AngleError::InvalidInput {
                    field: "a",
                    reason: "zero vector",
                },
                json!({
                    "kind": "invalid_input",
                    "fields": { "field": "a", "reason": "zero vector" }
                }),
            ),
            (
                AngleError::InvalidInput {
                    field: "latitude",
                    reason: "out of range",
                },
                json!({
                    "kind": "invalid_input",
                    "fields": { "field": "latitude", "reason": "out of range" }
                }),
            ),
        ];

        for (err, expected) in cases {
            assert_eq!(angle_error_value(&err), expected);
        }
    }

    #[test]
    fn test_body_observation_error_value_variants() {
        let cases = [
            (
                BodyObservationError::Ephemeris(SunMoonError::InvalidInput {
                    field: "jd_tt",
                    reason: "not finite",
                }),
                json!({
                    "kind": "ephemeris",
                    "fields": {
                        "cause": {
                            "kind": "invalid_input",
                            "fields": { "field": "jd_tt", "reason": "not finite" }
                        }
                    }
                }),
            ),
            (
                BodyObservationError::FrameTransform(FrameTransformError::Ut1OutsideCoverage {
                    reason: DegradeReason::AfterCoverage,
                }),
                json!({
                    "kind": "frame_transform",
                    "fields": {
                        "cause": {
                            "kind": "ut1_outside_coverage",
                            "fields": { "reason": "after_coverage" }
                        }
                    }
                }),
            ),
            (
                BodyObservationError::Angle(AngleError::InvalidInput {
                    field: "sat_pos",
                    reason: "not finite",
                }),
                json!({
                    "kind": "angle",
                    "fields": {
                        "cause": {
                            "kind": "invalid_input",
                            "fields": { "field": "sat_pos", "reason": "not finite" }
                        }
                    }
                }),
            ),
        ];

        for (err, expected) in cases {
            assert_eq!(body_observation_error_value(&err), expected);
        }
    }

    #[test]
    fn test_observe_error_value_variants() {
        let cases = [
            (
                ObserveError::Spk(SpkError::UnknownBody { body: 99999 }),
                json!({
                    "kind": "spk",
                    "fields": {
                        "cause": {
                            "kind": "unknown_body",
                            "fields": { "body": 99999 }
                        }
                    }
                }),
            ),
            (
                ObserveError::FrameTransform(FrameTransformError::Ut1OutsideCoverage {
                    reason: DegradeReason::BeforeCoverage,
                }),
                json!({
                    "kind": "frame_transform",
                    "fields": {
                        "cause": {
                            "kind": "ut1_outside_coverage",
                            "fields": { "reason": "before_coverage" }
                        }
                    }
                }),
            ),
            (
                ObserveError::SunMoon(SunMoonError::InvalidInput {
                    field: "t",
                    reason: "not finite",
                }),
                json!({
                    "kind": "sun_moon",
                    "fields": {
                        "cause": {
                            "kind": "invalid_input",
                            "fields": { "field": "t", "reason": "not finite" }
                        }
                    }
                }),
            ),
            (
                ObserveError::Angle(AngleError::InvalidInput {
                    field: "observer_pos",
                    reason: "zero vector",
                }),
                json!({
                    "kind": "angle",
                    "fields": {
                        "cause": {
                            "kind": "invalid_input",
                            "fields": { "field": "observer_pos", "reason": "zero vector" }
                        }
                    }
                }),
            ),
            (
                ObserveError::NonFinite,
                json!({
                    "kind": "non_finite",
                    "fields": {}
                }),
            ),
            (
                ObserveError::DegenerateGeometry,
                json!({
                    "kind": "degenerate_geometry",
                    "fields": {}
                }),
            ),
        ];

        for (err, expected) in cases {
            assert_eq!(observe_error_value(&err), expected);
        }
    }

    #[test]
    fn test_almanac_error_value_variants() {
        let cases = [
            (
                AlmanacError::Finder(EventFinderError::InvalidInput {
                    field: "step",
                    reason: "step must be positive",
                }),
                json!({
                    "kind": "finder",
                    "fields": {
                        "cause": {
                            "kind": "invalid_input",
                            "fields": { "field": "step", "reason": "step must be positive" }
                        }
                    }
                }),
            ),
            (
                AlmanacError::Spk(SpkError::UnknownBody { body: -1 }),
                json!({
                    "kind": "spk",
                    "fields": {
                        "cause": {
                            "kind": "unknown_body",
                            "fields": { "body": -1 }
                        }
                    }
                }),
            ),
            (
                AlmanacError::Frame("j2000_to_mod"),
                json!({
                    "kind": "frame",
                    "fields": { "message": "j2000_to_mod" }
                }),
            ),
            (
                AlmanacError::EphemerisRequired,
                json!({
                    "kind": "ephemeris_required",
                    "fields": {}
                }),
            ),
            (
                AlmanacError::InferiorPlanetOpposition,
                json!({
                    "kind": "inferior_planet_opposition",
                    "fields": {}
                }),
            ),
            (
                AlmanacError::InvalidInput {
                    field: "step_seconds",
                    reason: "not finite",
                },
                json!({
                    "kind": "invalid_input",
                    "fields": { "field": "step_seconds", "reason": "not finite" }
                }),
            ),
            (
                AlmanacError::Ut1OutsideCoverage(DegradeReason::BeforeCoverage),
                json!({
                    "kind": "ut1_outside_coverage",
                    "fields": { "reason": "before_coverage" }
                }),
            ),
            (
                AlmanacError::Ut1OutsideCoverage(DegradeReason::AfterCoverage),
                json!({
                    "kind": "ut1_outside_coverage",
                    "fields": { "reason": "after_coverage" }
                }),
            ),
        ];

        for (err, expected) in cases {
            assert_eq!(almanac_error_value(&err), expected);
        }
    }

    #[test]
    fn test_sun_az_el_valid_control_and_real_producer_refusal() {
        clear_engine_error();

        let station = SidereonGeodeticStation {
            latitude_deg: 0.0,
            longitude_deg: 0.0,
            altitude_km: 0.0,
        };
        let valid_time_us = 1_704_067_200_000_000i64; // 2024-01-01 00:00:00 UTC

        // 1. Valid control
        let mut azel = SidereonBodyAzEl {
            azimuth_deg: 0.0,
            elevation_deg: 0.0,
            range_km: 0.0,
        };
        let status = unsafe { sidereon_sun_az_el(&station, valid_time_us, &mut azel) };
        assert_eq!(status, SidereonStatus::Ok);
        assert!(azel.range_km > 1.4e8 && azel.range_km < 1.6e8);
        assert!(snapshot_engine_error_for_test().is_none());

        // 2. Real producer refusal: instant at Unix epoch 0 (1970-01-01) is before UT1 coverage
        let mut refusal_azel = SidereonBodyAzEl {
            azimuth_deg: 999.0,
            elevation_deg: 999.0,
            range_km: 999.0,
        };
        let status = unsafe { sidereon_sun_az_el(&station, 0, &mut refusal_azel) };
        assert_eq!(status, SidereonStatus::Ut1OutsideCoverage);
        let (info, payload) = snapshot_engine_error_for_test().expect("engine error recorded");
        assert_eq!(info.family, SidereonEngineErrorFamily::BodyObservation);
        let v: serde_json::Value = serde_json::from_str(&payload).expect("valid json");
        assert_eq!(v["family"], "body_observation");
        assert_eq!(v["operation"], "sidereon_sun_az_el");
        assert_eq!(v["error"]["kind"], "frame_transform");
        assert_eq!(
            v["error"]["fields"]["cause"]["kind"],
            "ut1_outside_coverage"
        );
        assert_eq!(
            v["error"]["fields"]["cause"]["fields"]["reason"],
            "before_coverage"
        );

        // 3. Real refusal seed followed by success reset
        let status = unsafe { sidereon_sun_az_el(&station, valid_time_us, &mut azel) };
        assert_eq!(status, SidereonStatus::Ok);
        assert!(snapshot_engine_error_for_test().is_none());

        // 4. Real refusal seed followed by early-null reset
        let status = unsafe { sidereon_sun_az_el(&station, 0, &mut refusal_azel) };
        assert_eq!(status, SidereonStatus::Ut1OutsideCoverage);
        let (info, _) = snapshot_engine_error_for_test().expect("real refusal recorded");
        assert_eq!(info.family, SidereonEngineErrorFamily::BodyObservation);

        let status = unsafe { sidereon_sun_az_el(&station, valid_time_us, std::ptr::null_mut()) };
        assert_eq!(status, SidereonStatus::NullPointer);
        assert!(snapshot_engine_error_for_test().is_none());
    }

    #[test]
    fn test_sun_moon_ecef_and_batch_lifecycle() {
        clear_engine_error();

        let valid_time_us = 1_704_067_200_000_000i64; // 2024-01-01 00:00:00 UTC
        let mut sun = [0.0; 3];
        let mut moon = [0.0; 3];

        // 1. Scalar valid control
        let status =
            unsafe { sidereon_sun_moon_ecef(valid_time_us, sun.as_mut_ptr(), moon.as_mut_ptr()) };
        assert_eq!(status, SidereonStatus::Ok);
        assert!(snapshot_engine_error_for_test().is_none());

        // 2. Scalar real refusal: Unix epoch 0 (1970-01-01) is before UT1 coverage
        let status = unsafe { sidereon_sun_moon_ecef(0, sun.as_mut_ptr(), moon.as_mut_ptr()) };
        assert_eq!(status, SidereonStatus::Ut1OutsideCoverage);
        let (info, payload) = snapshot_engine_error_for_test().expect("SunMoon error recorded");
        assert_eq!(info.family, SidereonEngineErrorFamily::SunMoon);
        let v: serde_json::Value = serde_json::from_str(&payload).expect("valid json");
        assert_eq!(v["family"], "sun_moon");
        assert_eq!(v["operation"], "sidereon_sun_moon_ecef");
        assert_eq!(v["error"]["kind"], "frame_transform");
        assert_eq!(
            v["error"]["fields"]["cause"]["kind"],
            "ut1_outside_coverage"
        );
        assert_eq!(
            v["error"]["fields"]["cause"]["fields"]["reason"],
            "before_coverage"
        );

        // 3. Scalar success reset
        let status =
            unsafe { sidereon_sun_moon_ecef(valid_time_us, sun.as_mut_ptr(), moon.as_mut_ptr()) };
        assert_eq!(status, SidereonStatus::Ok);
        assert!(snapshot_engine_error_for_test().is_none());

        // 4. Scalar early-null reset after real refusal
        let status = unsafe { sidereon_sun_moon_ecef(0, sun.as_mut_ptr(), moon.as_mut_ptr()) };
        assert_eq!(status, SidereonStatus::Ut1OutsideCoverage);
        assert!(snapshot_engine_error_for_test().is_some());
        let status = unsafe {
            sidereon_sun_moon_ecef(valid_time_us, std::ptr::null_mut(), moon.as_mut_ptr())
        };
        assert_eq!(status, SidereonStatus::NullPointer);
        assert!(snapshot_engine_error_for_test().is_none());

        // 5. Batch valid control
        let epochs = [valid_time_us];
        let status = unsafe {
            sidereon_sun_moon_ecef_batch(
                epochs.as_ptr(),
                1,
                sun.as_mut_ptr(),
                3,
                moon.as_mut_ptr(),
                3,
            )
        };
        assert_eq!(status, SidereonStatus::Ok);
        assert!(snapshot_engine_error_for_test().is_none());

        // 6. Batch real refusal: Unix epoch 0 (1970-01-01) is before UT1 coverage
        let bad_epochs = [0i64];
        let status = unsafe {
            sidereon_sun_moon_ecef_batch(
                bad_epochs.as_ptr(),
                1,
                sun.as_mut_ptr(),
                3,
                moon.as_mut_ptr(),
                3,
            )
        };
        assert_eq!(status, SidereonStatus::Ut1OutsideCoverage);
        let (info, payload) =
            snapshot_engine_error_for_test().expect("SunMoon batch error recorded");
        assert_eq!(info.family, SidereonEngineErrorFamily::SunMoon);
        let v: serde_json::Value = serde_json::from_str(&payload).expect("valid json");
        assert_eq!(v["family"], "sun_moon");
        assert_eq!(v["operation"], "sidereon_sun_moon_ecef_batch");
        assert_eq!(v["error"]["kind"], "frame_transform");
        assert_eq!(
            v["error"]["fields"]["cause"]["kind"],
            "ut1_outside_coverage"
        );
        assert_eq!(
            v["error"]["fields"]["cause"]["fields"]["reason"],
            "before_coverage"
        );

        // 7. Batch success reset
        let status = unsafe {
            sidereon_sun_moon_ecef_batch(
                epochs.as_ptr(),
                1,
                sun.as_mut_ptr(),
                3,
                moon.as_mut_ptr(),
                3,
            )
        };
        assert_eq!(status, SidereonStatus::Ok);
        assert!(snapshot_engine_error_for_test().is_none());

        // 8. Batch early-null reset after real refusal
        let status = unsafe {
            sidereon_sun_moon_ecef_batch(
                bad_epochs.as_ptr(),
                1,
                sun.as_mut_ptr(),
                3,
                moon.as_mut_ptr(),
                3,
            )
        };
        assert_eq!(status, SidereonStatus::Ut1OutsideCoverage);
        assert!(snapshot_engine_error_for_test().is_some());
        let status = unsafe {
            sidereon_sun_moon_ecef_batch(
                std::ptr::null(),
                1,
                sun.as_mut_ptr(),
                3,
                moon.as_mut_ptr(),
                3,
            )
        };
        assert_eq!(status, SidereonStatus::NullPointer);
        assert!(snapshot_engine_error_for_test().is_none());

        // 9. ECI real refusal: non-finite input yields invalid_input
        let status =
            unsafe { sidereon_sun_moon_eci(f64::NAN, sun.as_mut_ptr(), moon.as_mut_ptr()) };
        assert_eq!(status, SidereonStatus::InvalidArgument);
        let (info, payload) = snapshot_engine_error_for_test().expect("SunMoon ECI error recorded");
        assert_eq!(info.family, SidereonEngineErrorFamily::SunMoon);
        let v: serde_json::Value = serde_json::from_str(&payload).expect("valid json");
        assert_eq!(v["family"], "sun_moon");
        assert_eq!(v["operation"], "sidereon_sun_moon_eci");
        assert_eq!(v["error"]["kind"], "invalid_input");
        assert_eq!(v["error"]["fields"]["field"], "t");
        assert_eq!(v["error"]["fields"]["reason"], "not finite");

        // 10. ECI success reset
        let status = unsafe { sidereon_sun_moon_eci(0.0, sun.as_mut_ptr(), moon.as_mut_ptr()) };
        assert_eq!(status, SidereonStatus::Ok);
        assert!(snapshot_engine_error_for_test().is_none());

        // 11. Extreme out-of-range instants return typed invalid-datetime errors instead of panicking
        for &extreme_us in &[i64::MIN, i64::MAX] {
            let status =
                unsafe { sidereon_sun_moon_ecef(extreme_us, sun.as_mut_ptr(), moon.as_mut_ptr()) };
            assert_eq!(status, SidereonStatus::InvalidArgument);
            let (info, payload) = snapshot_engine_error_for_test().expect("SunMoon error recorded");
            assert_eq!(info.family, SidereonEngineErrorFamily::SunMoon);
            let v: serde_json::Value = serde_json::from_str(&payload).expect("valid json");
            assert_eq!(v["error"]["kind"], "frame_transform");
            assert_eq!(v["error"]["fields"]["cause"]["kind"], "invalid_input");
            assert_eq!(v["error"]["fields"]["cause"]["fields"]["field"], "datetime");
            assert_eq!(
                v["error"]["fields"]["cause"]["fields"]["reason"],
                "invalid UTC instant"
            );

            let extreme_epochs = [extreme_us];
            let status = unsafe {
                sidereon_sun_moon_ecef_batch(
                    extreme_epochs.as_ptr(),
                    1,
                    sun.as_mut_ptr(),
                    3,
                    moon.as_mut_ptr(),
                    3,
                )
            };
            assert_eq!(status, SidereonStatus::InvalidArgument);
            let (_, payload) = snapshot_engine_error_for_test().expect("SunMoon batch error");
            let v: serde_json::Value = serde_json::from_str(&payload).expect("valid json");
            assert_eq!(
                v["error"]["fields"]["cause"]["fields"]["reason"],
                "invalid UTC instant"
            );

            let status = unsafe {
                sidereon_sun_moon_eci_batch(
                    extreme_epochs.as_ptr(),
                    1,
                    sun.as_mut_ptr(),
                    3,
                    moon.as_mut_ptr(),
                    3,
                )
            };
            assert_eq!(status, SidereonStatus::InvalidArgument);
            let (_, payload) = snapshot_engine_error_for_test().expect("SunMoon ECI batch error");
            let v: serde_json::Value = serde_json::from_str(&payload).expect("valid json");
            assert_eq!(
                v["error"]["fields"]["cause"]["fields"]["reason"],
                "invalid UTC instant"
            );
        }
    }
}

/// IERS ARG2 displacement in ECEF metres from eleven ocean loading constituents.
/// The default ocean loading function uses HARDISP.
///
/// Safety: station_ecef_m and out_m each address three doubles. Supply a readable BLQ.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ocean_tide_loading_arg2(
    station_ecef_m: *const f64,
    year: i32,
    month: i32,
    day: i32,
    fhr: f64,
    blq: *const SidereonOceanLoadingBlq,
    out_m: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_ocean_tide_loading_arg2";
    clear_outputs!([out_m => 3], [station_ecef_m => 3, blq]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out_f64_array::<3>(out_m, OP, "out_m"));
        let station = c_try!(read_vec3(OP, "station_ecef_m", station_ecef_m));
        let blq = c_try!(require_ref(blq, OP, "blq"));
        let loading = sidereon::tides::OceanLoadingBlq {
            amplitude_m: blq.amplitude_m,
            phase_deg: blq.phase_deg,
        };
        out.write([0.0; 3]);
        match sidereon::tides::ocean_tide_loading_arg2(&station, year, month, day, fhr, &loading) {
            Ok(delta) => {
                out.write(delta);
                SidereonStatus::Ok
            }
            Err(err) => crate::tides::station_tide_error(OP, err),
        }
    })
}

#[test]
fn arg2_displacement_matches_all_components() {
    let blq = SidereonOceanLoadingBlq {
        amplitude_m: [[0.01; 11], [0.003; 11], [0.002; 11]],
        phase_deg: [[12.0; 11], [60.0; 11], [95.0; 11]],
    };
    let loading = sidereon::tides::OceanLoadingBlq {
        amplitude_m: blq.amplitude_m,
        phase_deg: blq.phase_deg,
    };
    let displacement = |station: [f64; 3]| {
        let mut out = [0.0; 3];
        assert_eq!(
            unsafe {
                sidereon_ocean_tide_loading_arg2(
                    station.as_ptr(),
                    2020,
                    6,
                    25,
                    3.25,
                    &blq,
                    out.as_mut_ptr(),
                )
            },
            SidereonStatus::Ok
        );
        assert!(out.iter().all(|value| value.is_finite()));
        out.map(f64::to_bits)
    };
    let station = [4075578.0, 931852.0, 4801570.0];
    let expected =
        sidereon::tides::ocean_tide_loading_arg2(&station, 2020, 6, 25, 3.25, &loading).unwrap();
    assert_eq!(displacement(station), expected.map(f64::to_bits));
    assert_eq!(
        displacement([1e154, 1e154, 0.0]),
        displacement([4.5e6, 4.5e6, 0.0])
    );
}

use sidereon_core::astro::almanac::AlmanacTimeScale;

#[repr(u32)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub enum SidereonAlmanacTimeScale {
    Tt = 0,
    Tdb = 1,
}

/// An integral Julian day and its fractional part.
#[repr(C)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub struct SidereonAlmanacJulianDate {
    pub jd_whole: f64,
    pub fraction: f64,
}

impl From<SidereonAlmanacJulianDate> for JulianDateSplit {
    fn from(value: SidereonAlmanacJulianDate) -> Self {
        Self {
            jd_whole: value.jd_whole,
            fraction: value.fraction,
        }
    }
}

impl From<JulianDateSplit> for SidereonAlmanacJulianDate {
    fn from(value: JulianDateSplit) -> Self {
        Self {
            jd_whole: value.jd_whole,
            fraction: value.fraction,
        }
    }
}

#[repr(C)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub struct SidereonAlmanacJdWindowV1 {
    pub start: SidereonAlmanacJulianDate,
    pub end: SidereonAlmanacJulianDate,
    /// SidereonAlmanacTimeScale code.
    pub scale: u32,
    pub step_seconds: f64,
    pub time_tolerance_seconds: f64,
}

fn almanac_scale(op: &str, scale: u32) -> Result<AlmanacTimeScale, SidereonStatus> {
    match scale {
        0 => Ok(AlmanacTimeScale::Tt),
        1 => Ok(AlmanacTimeScale::Tdb),
        _ => Err(extra_invalid_arg(op, "invalid almanac time scale")),
    }
}

#[repr(C)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub struct SidereonSeasonEventJd {
    pub time: SidereonAlmanacJulianDate,
    pub kind: SidereonSeasonKind,
}

/// Search a split Julian date interval. Results use the input dynamical scale.
/// Without a kernel (`spk` NULL) only dates from TT Julian date 2378495.0 to
/// 2524595.0 are accepted, two centuries around J2000.0.
#[no_mangle]
pub unsafe extern "C" fn sidereon_almanac_seasons_jd(
    spk: *const SidereonSpk,
    window: *const SidereonAlmanacJdWindowV1,
    out: *mut SidereonSeasonEventJd,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_almanac_seasons_jd";
    clear_outputs!([out_written, out_required; out => len], [spk, window]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let source = c_try!(almanac_source_from_c(OP, spk));
        let w = *c_try!(require_ref(window, OP, "window"));
        let scale = c_try!(almanac_scale(OP, w.scale));
        let events = c_try!(sidereon_core::astro::almanac::seasons_jd(
            source,
            scale,
            w.start.into(),
            w.end.into(),
            w.step_seconds,
            w.time_tolerance_seconds,
        )
        .map_err(|e| map_almanac_error(OP, e)));
        let rows: Vec<_> = events
            .into_iter()
            .map(|event| SidereonSeasonEventJd {
                time: event.time.into(),
                kind: season_kind_to_c(event.kind),
            })
            .collect();
        c_try!(copy_prefix_to_c(
            OP,
            "out",
            &rows,
            out,
            len,
            out_written,
            out_required
        ));
        SidereonStatus::Ok
    })
}

#[repr(C)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub struct SidereonMoonPhaseEventJd {
    pub time: SidereonAlmanacJulianDate,
    pub kind: SidereonMoonPhaseKind,
}

/// Search a split Julian date interval. Results use the input dynamical scale.
/// Without a kernel (`spk` NULL) only dates from TT Julian date 2378495.0 to
/// 2524595.0 are accepted, two centuries around J2000.0.
#[no_mangle]
pub unsafe extern "C" fn sidereon_almanac_moon_phases_jd(
    spk: *const SidereonSpk,
    window: *const SidereonAlmanacJdWindowV1,
    out: *mut SidereonMoonPhaseEventJd,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_almanac_moon_phases_jd";
    clear_outputs!([out_written, out_required; out => len], [spk, window]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let source = c_try!(almanac_source_from_c(OP, spk));
        let w = *c_try!(require_ref(window, OP, "window"));
        let scale = c_try!(almanac_scale(OP, w.scale));
        let events = c_try!(sidereon_core::astro::almanac::moon_phases_jd(
            source,
            scale,
            w.start.into(),
            w.end.into(),
            w.step_seconds,
            w.time_tolerance_seconds,
        )
        .map_err(|e| map_almanac_error(OP, e)));
        let rows: Vec<_> = events
            .into_iter()
            .map(|event| SidereonMoonPhaseEventJd {
                time: event.time.into(),
                kind: moon_phase_kind_to_c(event.kind),
            })
            .collect();
        c_try!(copy_prefix_to_c(
            OP,
            "out",
            &rows,
            out,
            len,
            out_written,
            out_required
        ));
        SidereonStatus::Ok
    })
}

#[repr(C)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub struct SidereonAlmanacEclipseEventJd {
    pub time_maximum: SidereonAlmanacJulianDate,
    pub kind: SidereonAlmanacEclipseKind,
    pub magnitude: f64,
    pub moon_latitude_deg: f64,
    pub gamma: f64,
    pub uncertain: u8,
}

/// Search a split Julian date interval. Results use the input dynamical scale.
/// Without a kernel (`spk` NULL) only dates from TT Julian date 2378495.0 to
/// 2524595.0 are accepted, two centuries around J2000.0.
#[no_mangle]
pub unsafe extern "C" fn sidereon_almanac_lunar_solar_eclipses_jd(
    spk: *const SidereonSpk,
    window: *const SidereonAlmanacJdWindowV1,
    out: *mut SidereonAlmanacEclipseEventJd,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_almanac_lunar_solar_eclipses_jd";
    clear_outputs!([out_written, out_required; out => len], [spk, window]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let source = c_try!(almanac_source_from_c(OP, spk));
        let w = *c_try!(require_ref(window, OP, "window"));
        let scale = c_try!(almanac_scale(OP, w.scale));
        let events = c_try!(sidereon_core::astro::almanac::lunar_solar_eclipses_jd(
            source,
            scale,
            w.start.into(),
            w.end.into(),
            w.step_seconds,
            w.time_tolerance_seconds,
        )
        .map_err(|e| map_almanac_error(OP, e)));
        let rows: Vec<_> = events
            .into_iter()
            .map(|event| SidereonAlmanacEclipseEventJd {
                time_maximum: event.time_maximum.into(),
                kind: almanac_eclipse_kind_to_c(event.kind),
                magnitude: event.magnitude,
                moon_latitude_deg: event.moon_latitude_deg,
                gamma: event.gamma,
                uncertain: u8::from(event.uncertain),
            })
            .collect();
        c_try!(copy_prefix_to_c(
            OP,
            "out",
            &rows,
            out,
            len,
            out_written,
            out_required
        ));
        SidereonStatus::Ok
    })
}

/// Compute the lunar phase angle in degrees at a split TT or TDB Julian date.
/// Without a kernel (`spk` NULL) only dates from TT Julian date 2378495.0 to
/// 2524595.0 are accepted, two centuries around J2000.0.
#[no_mangle]
pub unsafe extern "C" fn sidereon_almanac_moon_phase_deg_jd(
    spk: *const SidereonSpk,
    at: SidereonAlmanacJulianDate,
    scale: u32,
    out: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_almanac_moon_phase_deg_jd";
    clear_outputs!([out], [spk]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let source = c_try!(almanac_source_from_c(OP, spk));
        let scale = c_try!(almanac_scale(OP, scale));
        let out = c_try!(require_out(out, OP, "out"));
        *out = c_try!(
            sidereon_core::astro::almanac::moon_phase_deg_jd(source, scale, at.into())
                .map_err(|e| map_almanac_error(OP, e))
        );
        SidereonStatus::Ok
    })
}

#[test]
fn almanac_split_moon_phase_preserves_engine_bits() {
    use sidereon_core::astro::almanac::{moon_phase_deg_jd, EphemerisSource};
    let at = SidereonAlmanacJulianDate {
        jd_whole: 2460409.0,
        fraction: 0.254667,
    };
    for (code, scale) in [(0, AlmanacTimeScale::Tt), (1, AlmanacTimeScale::Tdb)] {
        let expected = moon_phase_deg_jd(EphemerisSource::Analytic, scale, at.into()).unwrap();
        let mut actual = 0.0;
        assert_eq!(
            unsafe { sidereon_almanac_moon_phase_deg_jd(ptr::null(), at, code, &mut actual) },
            SidereonStatus::Ok
        );
        assert_eq!(actual.to_bits(), expected.to_bits());
    }
}

#[test]
fn almanac_split_seasons_moon_phases_and_eclipses_jd_match_engine() {
    use sidereon_core::astro::almanac::{
        lunar_solar_eclipses_jd, moon_phases_jd, seasons_jd, EphemerisSource,
    };
    // 2024-03-01 to 2024-06-30 in JD (covers equinox, solstice, moon phases, and 2024 eclipses).
    let start = SidereonAlmanacJulianDate {
        jd_whole: 2460370.0,
        fraction: 0.5,
    };
    let end = SidereonAlmanacJulianDate {
        jd_whole: 2460491.0,
        fraction: 0.5,
    };
    for (code, scale) in [(0u32, AlmanacTimeScale::Tt), (1u32, AlmanacTimeScale::Tdb)] {
        let window = SidereonAlmanacJdWindowV1 {
            start,
            end,
            scale: code,
            step_seconds: 86_400.0,
            time_tolerance_seconds: 1.0,
        };
        let exp_seasons = seasons_jd(
            EphemerisSource::Analytic,
            scale,
            start.into(),
            end.into(),
            window.step_seconds,
            window.time_tolerance_seconds,
        )
        .unwrap();
        assert!(!exp_seasons.is_empty());

        let exp_phases = moon_phases_jd(
            EphemerisSource::Analytic,
            scale,
            start.into(),
            SidereonAlmanacJulianDate {
                jd_whole: 2460405.0,
                fraction: 0.5,
            }
            .into(),
            43_200.0,
            1.0,
        )
        .unwrap();
        assert!(!exp_phases.is_empty());

        let exp_eclipses = lunar_solar_eclipses_jd(
            EphemerisSource::Analytic,
            scale,
            start.into(),
            end.into(),
            43_200.0,
            1.0,
        )
        .unwrap();
        assert!(!exp_eclipses.is_empty());

        unsafe {
            // Seasons
            let mut seasons = vec![std::mem::zeroed::<SidereonSeasonEventJd>(); exp_seasons.len()];
            let (mut written, mut required) = (0, 0);
            assert_eq!(
                sidereon_almanac_seasons_jd(
                    ptr::null(),
                    &window,
                    seasons.as_mut_ptr(),
                    seasons.len(),
                    &mut written,
                    &mut required
                ),
                SidereonStatus::Ok
            );
            assert_eq!((written, required), (exp_seasons.len(), exp_seasons.len()));
            for (actual, exp) in seasons.iter().zip(&exp_seasons) {
                assert_eq!(actual.kind, season_kind_to_c(exp.kind));
                assert_eq!(actual.time.jd_whole.to_bits(), exp.time.jd_whole.to_bits());
                assert_eq!(actual.time.fraction.to_bits(), exp.time.fraction.to_bits());
            }

            // Moon phases
            let phase_win = SidereonAlmanacJdWindowV1 {
                end: SidereonAlmanacJulianDate {
                    jd_whole: 2460405.0,
                    fraction: 0.5,
                },
                step_seconds: 43_200.0,
                ..window
            };
            let mut phases = vec![std::mem::zeroed::<SidereonMoonPhaseEventJd>(); exp_phases.len()];
            assert_eq!(
                sidereon_almanac_moon_phases_jd(
                    ptr::null(),
                    &phase_win,
                    phases.as_mut_ptr(),
                    phases.len(),
                    &mut written,
                    &mut required
                ),
                SidereonStatus::Ok
            );
            assert_eq!((written, required), (exp_phases.len(), exp_phases.len()));
            for (actual, exp) in phases.iter().zip(&exp_phases) {
                assert_eq!(actual.kind, moon_phase_kind_to_c(exp.kind));
                assert_eq!(actual.time.jd_whole.to_bits(), exp.time.jd_whole.to_bits());
                assert_eq!(actual.time.fraction.to_bits(), exp.time.fraction.to_bits());
            }

            // Lunar & solar eclipses
            let ecl_win = SidereonAlmanacJdWindowV1 {
                step_seconds: 43_200.0,
                ..window
            };
            let mut eclipses =
                vec![std::mem::zeroed::<SidereonAlmanacEclipseEventJd>(); exp_eclipses.len()];
            assert_eq!(
                sidereon_almanac_lunar_solar_eclipses_jd(
                    ptr::null(),
                    &ecl_win,
                    eclipses.as_mut_ptr(),
                    eclipses.len(),
                    &mut written,
                    &mut required
                ),
                SidereonStatus::Ok
            );
            assert_eq!(
                (written, required),
                (exp_eclipses.len(), exp_eclipses.len())
            );
            for (actual, exp) in eclipses.iter().zip(&exp_eclipses) {
                assert_eq!(actual.kind, almanac_eclipse_kind_to_c(exp.kind));
                assert_eq!(
                    actual.time_maximum.jd_whole.to_bits(),
                    exp.time_maximum.jd_whole.to_bits()
                );
                assert_eq!(
                    actual.time_maximum.fraction.to_bits(),
                    exp.time_maximum.fraction.to_bits()
                );
                assert_eq!(actual.magnitude.to_bits(), exp.magnitude.to_bits());
                assert_eq!(
                    actual.moon_latitude_deg.to_bits(),
                    exp.moon_latitude_deg.to_bits()
                );
                assert_eq!(actual.gamma.to_bits(), exp.gamma.to_bits());
                assert_eq!(actual.uncertain, u8::from(exp.uncertain));
            }
        }
    }
}
