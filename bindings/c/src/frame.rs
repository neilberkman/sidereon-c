use super::*;
use crate::engine_error::engine_error_operation_boundary;

/// Convert a WGS84 geodetic position (latitude/longitude in radians, ellipsoidal
/// height in meters) to an ITRF/ECEF position in meters. Pure value in, value
/// out: no handle is allocated. Wraps the engine's single validated forward
/// converter; no conversion math lives here.
///
/// Safety: geodetic must point to a SidereonGeodetic; out_ecef must point to a
/// SidereonItrfPosition.
#[no_mangle]
pub unsafe extern "C" fn sidereon_geodetic_to_ecef(
    geodetic: *const SidereonGeodetic,
    out_ecef: *mut SidereonItrfPosition,
) -> SidereonStatus {
    engine_error_operation_boundary("sidereon_geodetic_to_ecef", SidereonStatus::Panic, || {
        let out_ecef = c_try!(require_out(
            out_ecef,
            "sidereon_geodetic_to_ecef",
            "out_ecef"
        ));
        *out_ecef = SidereonItrfPosition {
            x_m: 0.0,
            y_m: 0.0,
            z_m: 0.0,
        };
        let geodetic = c_try!(require_ref(
            geodetic,
            "sidereon_geodetic_to_ecef",
            "geodetic"
        ));
        let wgs84 = c_try!(Wgs84Geodetic::new(
            geodetic.lat_rad,
            geodetic.lon_rad,
            geodetic.height_m
        )
        .map_err(|err| {
            set_last_error(format!("sidereon_geodetic_to_ecef: {err}"));
            SidereonStatus::InvalidArgument
        }));
        let itrf = c_try!(geodetic_to_itrf(wgs84)
            .map_err(|err| map_frame_transform_error("sidereon_geodetic_to_ecef", err)));
        *out_ecef = SidereonItrfPosition {
            x_m: itrf.x_m,
            y_m: itrf.y_m,
            z_m: itrf.z_m,
        };
        SidereonStatus::Ok
    })
}

/// Convert an ITRF/ECEF position in meters to a WGS84 geodetic position
/// (latitude/longitude in radians, ellipsoidal height in meters). Pure value in,
/// value out: no handle is allocated. Wraps the engine's single validated inverse
/// converter; no conversion math lives here.
///
/// Safety: ecef must point to a SidereonItrfPosition; out_geodetic must point to
/// a SidereonGeodetic.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ecef_to_geodetic(
    ecef: *const SidereonItrfPosition,
    out_geodetic: *mut SidereonGeodetic,
) -> SidereonStatus {
    engine_error_operation_boundary("sidereon_ecef_to_geodetic", SidereonStatus::Panic, || {
        let out_geodetic = c_try!(require_out(
            out_geodetic,
            "sidereon_ecef_to_geodetic",
            "out_geodetic"
        ));
        *out_geodetic = empty_geodetic();
        let ecef = c_try!(require_ref(ecef, "sidereon_ecef_to_geodetic", "ecef"));
        let itrf = c_try!(
            ItrfPositionM::new(ecef.x_m, ecef.y_m, ecef.z_m).map_err(|err| {
                set_last_error(format!("sidereon_ecef_to_geodetic: {err}"));
                SidereonStatus::InvalidArgument
            })
        );
        let geodetic = c_try!(itrf_to_geodetic(itrf)
            .map_err(|err| map_frame_transform_error("sidereon_ecef_to_geodetic", err)));
        *out_geodetic = geodetic_to_c(&geodetic);
        SidereonStatus::Ok
    })
}

/// TEME->GCRS rotation matrix, row-major in out_matrix (9 doubles). Maps a
/// TEME position vector to GCRS via `r_gcrs = R * r_teme` and rotates a 3x3
/// TEME position covariance into GCRS via `P_gcrs = R * P_teme * R^T`.
/// Delegates to `sidereon_core::astro::frames::transforms::teme_to_gcrs_matrix`.
///
/// Safety: `ts` points to a `SidereonTimeScales`; `out_matrix` points to 9
/// writable doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_frame_teme_to_gcrs_matrix(
    ts: *const SidereonTimeScales,
    out_matrix: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_frame_teme_to_gcrs_matrix";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        write_frame_matrix(OP, ts, out_matrix, ft::teme_to_gcrs_matrix)
    })
}

/// GCRS to true equator and equinox of date rotation matrix, row-major in out_matrix (9
/// doubles): the bias, the precession and the nutation of the frame.
///
/// Safety: ts points to a SidereonTimeScales; out_matrix points to 9 doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_frame_gcrs_to_true_of_date_matrix(
    ts: *const SidereonTimeScales,
    out_matrix: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_frame_gcrs_to_true_of_date_matrix";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        write_frame_matrix(OP, ts, out_matrix, ft::gcrs_to_true_of_date_matrix)
    })
}

/// GCRS->ITRS rotation matrix, row-major in out_matrix (9 doubles). Delegates to
/// sidereon_core::astro::frames::transforms::gcrs_to_itrs_matrix.
///
/// Safety: ts points to a SidereonTimeScales; out_matrix points to 9 doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_frame_gcrs_to_itrs_matrix(
    ts: *const SidereonTimeScales,
    out_matrix: *mut f64,
) -> SidereonStatus {
    engine_error_operation_boundary(
        "sidereon_frame_gcrs_to_itrs_matrix",
        SidereonStatus::Panic,
        || {
            write_frame_matrix(
                "sidereon_frame_gcrs_to_itrs_matrix",
                ts,
                out_matrix,
                ft::gcrs_to_itrs_matrix,
            )
        },
    )
}

/// ITRS->GCRS rotation matrix, row-major in out_matrix (9 doubles). Delegates to
/// sidereon_core::astro::frames::transforms::itrs_to_gcrs_matrix.
///
/// Safety: ts points to a SidereonTimeScales; out_matrix points to 9 doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_frame_itrs_to_gcrs_matrix(
    ts: *const SidereonTimeScales,
    out_matrix: *mut f64,
) -> SidereonStatus {
    engine_error_operation_boundary(
        "sidereon_frame_itrs_to_gcrs_matrix",
        SidereonStatus::Panic,
        || {
            write_frame_matrix(
                "sidereon_frame_itrs_to_gcrs_matrix",
                ts,
                out_matrix,
                ft::itrs_to_gcrs_matrix,
            )
        },
    )
}

/// Mean-equator/equinox-of-date->ITRS rotation matrix, row-major in out_matrix (9
/// doubles). Delegates to
/// sidereon_core::astro::frames::transforms::mean_of_date_to_itrs_matrix.
///
/// Safety: ts points to a SidereonTimeScales; out_matrix points to 9 doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_frame_mean_of_date_to_itrs_matrix(
    ts: *const SidereonTimeScales,
    out_matrix: *mut f64,
) -> SidereonStatus {
    engine_error_operation_boundary(
        "sidereon_frame_mean_of_date_to_itrs_matrix",
        SidereonStatus::Panic,
        || {
            write_frame_matrix(
                "sidereon_frame_mean_of_date_to_itrs_matrix",
                ts,
                out_matrix,
                ft::mean_of_date_to_itrs_matrix,
            )
        },
    )
}

/// GCRS->ITRS rotation matrix with explicit polar motion (arcsec), row-major in
/// out_matrix. Delegates to
/// sidereon_core::astro::frames::transforms::gcrs_to_itrs_matrix_with_polar_motion.
///
/// Safety: ts points to a SidereonTimeScales; out_matrix points to 9 doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_frame_gcrs_to_itrs_matrix_with_polar_motion(
    ts: *const SidereonTimeScales,
    xp_arcsec: f64,
    yp_arcsec: f64,
    out_matrix: *mut f64,
) -> SidereonStatus {
    engine_error_operation_boundary(
        "sidereon_frame_gcrs_to_itrs_matrix_with_polar_motion",
        SidereonStatus::Panic,
        || {
            write_frame_matrix_polar(
                "sidereon_frame_gcrs_to_itrs_matrix_with_polar_motion",
                ts,
                xp_arcsec,
                yp_arcsec,
                out_matrix,
                ft::gcrs_to_itrs_matrix_with_polar_motion,
            )
        },
    )
}

/// ITRS->GCRS rotation matrix with explicit polar motion (arcsec), row-major in
/// out_matrix. Delegates to
/// sidereon_core::astro::frames::transforms::itrs_to_gcrs_matrix_with_polar_motion.
///
/// Safety: ts points to a SidereonTimeScales; out_matrix points to 9 doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_frame_itrs_to_gcrs_matrix_with_polar_motion(
    ts: *const SidereonTimeScales,
    xp_arcsec: f64,
    yp_arcsec: f64,
    out_matrix: *mut f64,
) -> SidereonStatus {
    engine_error_operation_boundary(
        "sidereon_frame_itrs_to_gcrs_matrix_with_polar_motion",
        SidereonStatus::Panic,
        || {
            write_frame_matrix_polar(
                "sidereon_frame_itrs_to_gcrs_matrix_with_polar_motion",
                ts,
                xp_arcsec,
                yp_arcsec,
                out_matrix,
                ft::itrs_to_gcrs_matrix_with_polar_motion,
            )
        },
    )
}

/// Mean-of-date->ITRS rotation matrix with explicit polar motion (arcsec),
/// row-major in out_matrix. Delegates to
/// sidereon_core::astro::frames::transforms::mean_of_date_to_itrs_matrix_with_polar_motion.
///
/// Safety: ts points to a SidereonTimeScales; out_matrix points to 9 doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_frame_mean_of_date_to_itrs_matrix_with_polar_motion(
    ts: *const SidereonTimeScales,
    xp_arcsec: f64,
    yp_arcsec: f64,
    out_matrix: *mut f64,
) -> SidereonStatus {
    engine_error_operation_boundary(
        "sidereon_frame_mean_of_date_to_itrs_matrix_with_polar_motion",
        SidereonStatus::Panic,
        || {
            write_frame_matrix_polar(
                "sidereon_frame_mean_of_date_to_itrs_matrix_with_polar_motion",
                ts,
                xp_arcsec,
                yp_arcsec,
                out_matrix,
                ft::mean_of_date_to_itrs_matrix_with_polar_motion,
            )
        },
    )
}

/// IERS polar-motion matrix W from xp/yp (arcseconds), row-major in out_matrix.
/// Delegates to sidereon_core::astro::frames::transforms::polar_motion_matrix.
///
/// Safety: out_matrix points to 9 doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_frame_polar_motion_matrix(
    xp_arcsec: f64,
    yp_arcsec: f64,
    out_matrix: *mut f64,
) -> SidereonStatus {
    engine_error_operation_boundary(
        "sidereon_frame_polar_motion_matrix",
        SidereonStatus::Panic,
        || {
            let out_matrix = c_try!(require_out(
                out_matrix,
                "sidereon_frame_polar_motion_matrix",
                "out_matrix"
            ));
            for idx in 0..9 {
                *out_matrix.add(idx) = 0.0;
            }
            let pole = c_try!(polar_motion_from_arcsec(
                "sidereon_frame_polar_motion_matrix",
                xp_arcsec,
                yp_arcsec
            ));
            match ft::polar_motion_matrix(pole) {
                Ok(m) => {
                    copy_flat9(out_matrix, m);
                    SidereonStatus::Ok
                }
                Err(err) => map_frame_transform_error("sidereon_frame_polar_motion_matrix", err),
            }
        },
    )
}

/// Greenwich Mean Sidereal Time (radians) for the given time scales.
/// Delegates to
/// sidereon_core::astro::frames::transforms::greenwich_mean_sidereal_time_radians.
///
/// Safety: ts points to a SidereonTimeScales; out points to a double.
#[no_mangle]
pub unsafe extern "C" fn sidereon_frame_gmst_radians(
    ts: *const SidereonTimeScales,
    out: *mut f64,
) -> SidereonStatus {
    engine_error_operation_boundary("sidereon_frame_gmst_radians", SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, "sidereon_frame_gmst_radians", "out"));
        *out = 0.0;
        let ts = c_try!(c_try!(require_ref(ts, "sidereon_frame_gmst_radians", "ts"))
            .to_core("sidereon_frame_gmst_radians"));
        match ft::greenwich_mean_sidereal_time_radians(&ts) {
            Ok(v) => {
                *out = v;
                SidereonStatus::Ok
            }
            Err(err) => map_frame_transform_error("sidereon_frame_gmst_radians", err),
        }
    })
}

/// Greenwich Apparent Sidereal Time (radians) for the given time scales.
/// Delegates to
/// sidereon_core::astro::frames::transforms::greenwich_apparent_sidereal_time_radians.
///
/// Safety: ts points to a SidereonTimeScales; out points to a double.
#[no_mangle]
pub unsafe extern "C" fn sidereon_frame_gast_radians(
    ts: *const SidereonTimeScales,
    out: *mut f64,
) -> SidereonStatus {
    engine_error_operation_boundary("sidereon_frame_gast_radians", SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, "sidereon_frame_gast_radians", "out"));
        *out = 0.0;
        let ts = c_try!(c_try!(require_ref(ts, "sidereon_frame_gast_radians", "ts"))
            .to_core("sidereon_frame_gast_radians"));
        match ft::greenwich_apparent_sidereal_time_radians(&ts) {
            Ok(v) => {
                *out = v;
                SidereonStatus::Ok
            }
            Err(err) => map_frame_transform_error("sidereon_frame_gast_radians", err),
        }
    })
}

/// Standard (non-FMA) 3x3 matrix times 3-vector. The matrix is row-major in r
/// (9 doubles), the vector in p (3 doubles), the product in out (3 doubles).
/// Delegates to sidereon_core::astro::frames::transforms::mat3_vec3_mul.
///
/// Safety: r points to 9 doubles; p and out point to 3 doubles each.
#[no_mangle]
pub unsafe extern "C" fn sidereon_frame_mat3_vec3_mul(
    r: *const f64,
    p: *const f64,
    out: *mut f64,
) -> SidereonStatus {
    engine_error_operation_boundary(
        "sidereon_frame_mat3_vec3_mul",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(out, "sidereon_frame_mat3_vec3_mul", "out"));
            for idx in 0..3 {
                *out.add(idx) = 0.0;
            }
            let r = c_try!(read_mat3("sidereon_frame_mat3_vec3_mul", "r", r));
            let p = c_try!(read_vec3("sidereon_frame_mat3_vec3_mul", "p", p));
            match ft::mat3_vec3_mul(&r, &p) {
                Ok(v) => {
                    copy_vec3(out, v);
                    SidereonStatus::Ok
                }
                Err(err) => map_frame_transform_error("sidereon_frame_mat3_vec3_mul", err),
            }
        },
    )
}

/// TEME position/velocity (km, km/s) to GCRS. skyfield_compat selects the
/// AU-scaled FMA path (true) or the direct km path (false). Delegates to
/// sidereon_core::astro::frames::transforms::teme_to_gcrs_compute.
///
/// Safety: position_km and velocity_km_s point to 3 doubles each; ts points to a
/// SidereonTimeScales; out_position_km and out_velocity_km_s point to disjoint
/// 3-double ranges. Either input vector may also be used as its corresponding
/// output vector; inputs are copied before outputs are initialized.
#[no_mangle]
pub unsafe extern "C" fn sidereon_frame_teme_to_gcrs(
    position_km: *const f64,
    velocity_km_s: *const f64,
    ts: *const SidereonTimeScales,
    skyfield_compat: bool,
    out_position_km: *mut f64,
    out_velocity_km_s: *mut f64,
) -> SidereonStatus {
    clear_outputs!(
        [out_position_km => 3, out_velocity_km_s => 3],
        [position_km => 3, velocity_km_s => 3, ts]
    );
    engine_error_operation_boundary("sidereon_frame_teme_to_gcrs", SidereonStatus::Panic, || {
        if !out_position_km.is_null() && !out_velocity_km_s.is_null() {
            let outputs = [
                Some((
                    c_try!(super::checked_output_range(
                        "sidereon_frame_teme_to_gcrs",
                        out_position_km,
                        3,
                        "out_position_km"
                    )),
                    "out_position_km",
                )),
                Some((
                    c_try!(super::checked_output_range(
                        "sidereon_frame_teme_to_gcrs",
                        out_velocity_km_s,
                        3,
                        "out_velocity_km_s"
                    )),
                    "out_velocity_km_s",
                )),
            ];
            c_try!(super::reject_overlapping_optional_outputs(
                "sidereon_frame_teme_to_gcrs",
                &outputs
            ));
        }
        // Read every borrowed input before initializing outputs so callers can
        // safely use an input buffer as an output buffer. Defer errors until
        // after the output slots have received their legacy zero reset.
        let inputs_result = (|| {
            let position = read_vec3("sidereon_frame_teme_to_gcrs", "position_km", position_km)?;
            let velocity = read_vec3(
                "sidereon_frame_teme_to_gcrs",
                "velocity_km_s",
                velocity_km_s,
            )?;
            let ts = require_ref(ts, "sidereon_frame_teme_to_gcrs", "ts")?
                .to_core("sidereon_frame_teme_to_gcrs")?;
            Ok((position, velocity, ts))
        })();
        let out_position_km = c_try!(require_out(
            out_position_km,
            "sidereon_frame_teme_to_gcrs",
            "out_position_km"
        ));
        let out_velocity_km_s = c_try!(require_out(
            out_velocity_km_s,
            "sidereon_frame_teme_to_gcrs",
            "out_velocity_km_s"
        ));
        for idx in 0..3 {
            *out_position_km.add(idx) = 0.0;
            *out_velocity_km_s.add(idx) = 0.0;
        }
        let (position_km, velocity_km_s, ts) = c_try!(inputs_result);
        let state = ft::TemeStateKm {
            position_km,
            velocity_km_s,
        };
        match ft::teme_to_gcrs_compute(&state, &ts, skyfield_compat) {
            Ok((p, v)) => {
                copy_vec3(out_position_km, [p.0, p.1, p.2]);
                copy_vec3(out_velocity_km_s, [v.0, v.1, v.2]);
                SidereonStatus::Ok
            }
            Err(err) => map_frame_transform_error("sidereon_frame_teme_to_gcrs", err),
        }
    })
}

/// GCRS position/velocity (km, km/s) to TEME, the inverse of
/// sidereon_frame_teme_to_gcrs with the same skyfield_compat.
///
/// Safety: every vector points to 3 doubles; ts points to a SidereonTimeScales.
#[no_mangle]
pub unsafe extern "C" fn sidereon_frame_gcrs_to_teme(
    position_km: *const f64,
    velocity_km_s: *const f64,
    ts: *const SidereonTimeScales,
    skyfield_compat: bool,
    out_position_km: *mut f64,
    out_velocity_km_s: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_frame_gcrs_to_teme";
    clear_outputs!(
        [out_position_km => 3, out_velocity_km_s => 3],
        [position_km => 3, velocity_km_s => 3, ts]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_position = c_try!(require_out_f64_array::<3>(
            out_position_km,
            OP,
            "out_position_km"
        ));
        let out_velocity = c_try!(require_out_f64_array::<3>(
            out_velocity_km_s,
            OP,
            "out_velocity_km_s"
        ));
        let state = ft::TemeStateKm {
            position_km: c_try!(read_vec3(OP, "position_km", position_km)),
            velocity_km_s: c_try!(read_vec3(OP, "velocity_km_s", velocity_km_s)),
        };
        let ts = c_try!(c_try!(require_ref(ts, OP, "ts")).to_core(OP));
        let (p, v) = c_try!(ft::gcrs_to_teme_compute(&state, &ts, skyfield_compat)
            .map_err(|error| map_frame_transform_error(OP, error)));
        *out_position = [p.0, p.1, p.2];
        *out_velocity = [v.0, v.1, v.2];
        SidereonStatus::Ok
    })
}

/// GCRS position (km) to ITRS (ECEF, km). Delegates to
/// sidereon_core::astro::frames::transforms::gcrs_to_itrs_compute.
///
/// Safety: position_km and out_position_km point to 3 doubles; ts points to a
/// SidereonTimeScales.
#[no_mangle]
pub unsafe extern "C" fn sidereon_frame_gcrs_to_itrs(
    position_km: *const f64,
    ts: *const SidereonTimeScales,
    skyfield_compat: bool,
    out_position_km: *mut f64,
) -> SidereonStatus {
    engine_error_operation_boundary("sidereon_frame_gcrs_to_itrs", SidereonStatus::Panic, || {
        let out_position_km = c_try!(require_out(
            out_position_km,
            "sidereon_frame_gcrs_to_itrs",
            "out_position_km"
        ));
        for idx in 0..3 {
            *out_position_km.add(idx) = 0.0;
        }
        let p = c_try!(read_vec3(
            "sidereon_frame_gcrs_to_itrs",
            "position_km",
            position_km
        ));
        let ts = c_try!(c_try!(require_ref(ts, "sidereon_frame_gcrs_to_itrs", "ts"))
            .to_core("sidereon_frame_gcrs_to_itrs"));
        match ft::gcrs_to_itrs_compute(p[0], p[1], p[2], &ts, skyfield_compat) {
            Ok((x, y, z)) => {
                copy_vec3(out_position_km, [x, y, z]);
                SidereonStatus::Ok
            }
            Err(err) => map_frame_transform_error("sidereon_frame_gcrs_to_itrs", err),
        }
    })
}

/// GCRS position (km) to ITRS (ECEF, km) with explicit polar motion (arcsec).
/// Delegates to
/// sidereon_core::astro::frames::transforms::gcrs_to_itrs_compute_with_polar_motion.
///
/// Safety: position_km and out_position_km point to 3 doubles; ts points to a
/// SidereonTimeScales.
#[no_mangle]
pub unsafe extern "C" fn sidereon_frame_gcrs_to_itrs_with_polar_motion(
    position_km: *const f64,
    ts: *const SidereonTimeScales,
    skyfield_compat: bool,
    xp_arcsec: f64,
    yp_arcsec: f64,
    out_position_km: *mut f64,
) -> SidereonStatus {
    engine_error_operation_boundary(
        "sidereon_frame_gcrs_to_itrs_with_polar_motion",
        SidereonStatus::Panic,
        || {
            let out_position_km = c_try!(require_out(
                out_position_km,
                "sidereon_frame_gcrs_to_itrs_with_polar_motion",
                "out_position_km"
            ));
            for idx in 0..3 {
                *out_position_km.add(idx) = 0.0;
            }
            let p = c_try!(read_vec3(
                "sidereon_frame_gcrs_to_itrs_with_polar_motion",
                "position_km",
                position_km
            ));
            let ts = c_try!(c_try!(require_ref(
                ts,
                "sidereon_frame_gcrs_to_itrs_with_polar_motion",
                "ts"
            ))
            .to_core("sidereon_frame_gcrs_to_itrs_with_polar_motion"));
            let pole = c_try!(polar_motion_from_arcsec(
                "sidereon_frame_gcrs_to_itrs_with_polar_motion",
                xp_arcsec,
                yp_arcsec
            ));
            match ft::gcrs_to_itrs_compute_with_polar_motion(
                p[0],
                p[1],
                p[2],
                &ts,
                skyfield_compat,
                pole,
            ) {
                Ok((x, y, z)) => {
                    copy_vec3(out_position_km, [x, y, z]);
                    SidereonStatus::Ok
                }
                Err(err) => {
                    map_frame_transform_error("sidereon_frame_gcrs_to_itrs_with_polar_motion", err)
                }
            }
        },
    )
}

/// ITRS (ECEF, km) position to GCRS (km). Delegates to
/// sidereon_core::astro::frames::transforms::itrs_to_gcrs_compute.
///
/// Safety: position_km and out_position_km point to 3 doubles; ts points to a
/// SidereonTimeScales.
#[no_mangle]
pub unsafe extern "C" fn sidereon_frame_itrs_to_gcrs(
    position_km: *const f64,
    ts: *const SidereonTimeScales,
    out_position_km: *mut f64,
) -> SidereonStatus {
    engine_error_operation_boundary("sidereon_frame_itrs_to_gcrs", SidereonStatus::Panic, || {
        let out_position_km = c_try!(require_out(
            out_position_km,
            "sidereon_frame_itrs_to_gcrs",
            "out_position_km"
        ));
        for idx in 0..3 {
            *out_position_km.add(idx) = 0.0;
        }
        let p = c_try!(read_vec3(
            "sidereon_frame_itrs_to_gcrs",
            "position_km",
            position_km
        ));
        let ts = c_try!(c_try!(require_ref(ts, "sidereon_frame_itrs_to_gcrs", "ts"))
            .to_core("sidereon_frame_itrs_to_gcrs"));
        match ft::itrs_to_gcrs_compute(p[0], p[1], p[2], &ts) {
            Ok((x, y, z)) => {
                copy_vec3(out_position_km, [x, y, z]);
                SidereonStatus::Ok
            }
            Err(err) => map_frame_transform_error("sidereon_frame_itrs_to_gcrs", err),
        }
    })
}

/// ITRS (ECEF, km) to GCRS (km) with explicit polar motion (arcsec). Delegates
/// to
/// sidereon_core::astro::frames::transforms::itrs_to_gcrs_compute_with_polar_motion.
///
/// Safety: position_km and out_position_km point to 3 doubles; ts points to a
/// SidereonTimeScales.
#[no_mangle]
pub unsafe extern "C" fn sidereon_frame_itrs_to_gcrs_with_polar_motion(
    position_km: *const f64,
    ts: *const SidereonTimeScales,
    xp_arcsec: f64,
    yp_arcsec: f64,
    out_position_km: *mut f64,
) -> SidereonStatus {
    engine_error_operation_boundary(
        "sidereon_frame_itrs_to_gcrs_with_polar_motion",
        SidereonStatus::Panic,
        || {
            let out_position_km = c_try!(require_out(
                out_position_km,
                "sidereon_frame_itrs_to_gcrs_with_polar_motion",
                "out_position_km"
            ));
            for idx in 0..3 {
                *out_position_km.add(idx) = 0.0;
            }
            let p = c_try!(read_vec3(
                "sidereon_frame_itrs_to_gcrs_with_polar_motion",
                "position_km",
                position_km
            ));
            let ts = c_try!(c_try!(require_ref(
                ts,
                "sidereon_frame_itrs_to_gcrs_with_polar_motion",
                "ts"
            ))
            .to_core("sidereon_frame_itrs_to_gcrs_with_polar_motion"));
            let pole = c_try!(polar_motion_from_arcsec(
                "sidereon_frame_itrs_to_gcrs_with_polar_motion",
                xp_arcsec,
                yp_arcsec
            ));
            match ft::itrs_to_gcrs_compute_with_polar_motion(p[0], p[1], p[2], &ts, pole) {
                Ok((x, y, z)) => {
                    copy_vec3(out_position_km, [x, y, z]);
                    SidereonStatus::Ok
                }
                Err(err) => {
                    map_frame_transform_error("sidereon_frame_itrs_to_gcrs_with_polar_motion", err)
                }
            }
        },
    )
}

/// ITRS/ECEF (km) to WGS84 geodetic. out_geodetic receives
/// (latitude_deg, longitude_deg, altitude_km). Delegates to
/// sidereon_core::astro::frames::transforms::itrs_to_geodetic_compute.
///
/// Safety: position_km and out_geodetic point to 3 doubles each.
#[no_mangle]
pub unsafe extern "C" fn sidereon_frame_itrs_to_geodetic(
    position_km: *const f64,
    out_geodetic: *mut f64,
) -> SidereonStatus {
    engine_error_operation_boundary(
        "sidereon_frame_itrs_to_geodetic",
        SidereonStatus::Panic,
        || {
            let out_geodetic = c_try!(require_out(
                out_geodetic,
                "sidereon_frame_itrs_to_geodetic",
                "out_geodetic"
            ));
            for idx in 0..3 {
                *out_geodetic.add(idx) = 0.0;
            }
            let p = c_try!(read_vec3(
                "sidereon_frame_itrs_to_geodetic",
                "position_km",
                position_km
            ));
            match ft::itrs_to_geodetic_compute(p[0], p[1], p[2]) {
                Ok((lat, lon, alt)) => {
                    copy_vec3(out_geodetic, [lat, lon, alt]);
                    SidereonStatus::Ok
                }
                Err(err) => map_frame_transform_error("sidereon_frame_itrs_to_geodetic", err),
            }
        },
    )
}

/// WGS84 geodetic (lat_deg, lon_deg, alt_km) to ITRS/ECEF (km). Delegates to
/// sidereon_core::astro::frames::transforms::geodetic_to_itrs.
///
/// Safety: out_position_km points to 3 doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_frame_geodetic_to_itrs(
    lat_deg: f64,
    lon_deg: f64,
    alt_km: f64,
    out_position_km: *mut f64,
) -> SidereonStatus {
    engine_error_operation_boundary(
        "sidereon_frame_geodetic_to_itrs",
        SidereonStatus::Panic,
        || {
            let out_position_km = c_try!(require_out(
                out_position_km,
                "sidereon_frame_geodetic_to_itrs",
                "out_position_km"
            ));
            for idx in 0..3 {
                *out_position_km.add(idx) = 0.0;
            }
            match ft::geodetic_to_itrs(lat_deg, lon_deg, alt_km) {
                Ok((x, y, z)) => {
                    copy_vec3(out_position_km, [x, y, z]);
                    SidereonStatus::Ok
                }
                Err(err) => map_frame_transform_error("sidereon_frame_geodetic_to_itrs", err),
            }
        },
    )
}

/// ECEF (meters) to geodetic via the PROJ-compatible closed form. out_geodetic
/// receives (longitude_deg, latitude_deg, altitude_m). Delegates to
/// sidereon_core::astro::frames::transforms::geodetic_from_ecef_proj.
///
/// Safety: ecef_m and out_geodetic point to 3 doubles each.
#[no_mangle]
pub unsafe extern "C" fn sidereon_frame_geodetic_from_ecef_proj(
    ecef_m: *const f64,
    out_geodetic: *mut f64,
) -> SidereonStatus {
    engine_error_operation_boundary(
        "sidereon_frame_geodetic_from_ecef_proj",
        SidereonStatus::Panic,
        || {
            let out_geodetic = c_try!(require_out(
                out_geodetic,
                "sidereon_frame_geodetic_from_ecef_proj",
                "out_geodetic"
            ));
            for idx in 0..3 {
                *out_geodetic.add(idx) = 0.0;
            }
            let p = c_try!(read_vec3(
                "sidereon_frame_geodetic_from_ecef_proj",
                "ecef_m",
                ecef_m
            ));
            match ft::geodetic_from_ecef_proj(p[0], p[1], p[2]) {
                Ok(g) => {
                    copy_vec3(out_geodetic, g);
                    SidereonStatus::Ok
                }
                Err(err) => {
                    map_frame_transform_error("sidereon_frame_geodetic_from_ecef_proj", err)
                }
            }
        },
    )
}

/// Topocentric az/el/range from a ground station to a satellite GCRS position.
/// out_topocentric receives (azimuth_deg, elevation_deg, range_km). Delegates to
/// sidereon_core::astro::frames::transforms::gcrs_to_topocentric_compute.
///
/// Safety: sat_gcrs_km and out_topocentric point to 3 doubles each; ts points to
/// a SidereonTimeScales.
#[no_mangle]
pub unsafe extern "C" fn sidereon_frame_gcrs_to_topocentric(
    sat_gcrs_km: *const f64,
    station_lat_deg: f64,
    station_lon_deg: f64,
    station_alt_km: f64,
    ts: *const SidereonTimeScales,
    skyfield_compat: bool,
    out_topocentric: *mut f64,
) -> SidereonStatus {
    engine_error_operation_boundary(
        "sidereon_frame_gcrs_to_topocentric",
        SidereonStatus::Panic,
        || {
            let out_topocentric = c_try!(require_out(
                out_topocentric,
                "sidereon_frame_gcrs_to_topocentric",
                "out_topocentric"
            ));
            for idx in 0..3 {
                *out_topocentric.add(idx) = 0.0;
            }
            let sat_gcrs_km = c_try!(read_vec3(
                "sidereon_frame_gcrs_to_topocentric",
                "sat_gcrs_km",
                sat_gcrs_km
            ));
            let ts = c_try!(
                c_try!(require_ref(ts, "sidereon_frame_gcrs_to_topocentric", "ts"))
                    .to_core("sidereon_frame_gcrs_to_topocentric")
            );
            let station = ft::GeodeticStationKm {
                latitude_deg: station_lat_deg,
                longitude_deg: station_lon_deg,
                altitude_km: station_alt_km,
            };
            match ft::gcrs_to_topocentric_compute(sat_gcrs_km, &station, &ts, skyfield_compat) {
                Ok((az, el, range)) => {
                    copy_vec3(out_topocentric, [az, el, range]);
                    SidereonStatus::Ok
                }
                Err(err) => map_frame_transform_error("sidereon_frame_gcrs_to_topocentric", err),
            }
        },
    )
}

// --- DOP with explicit ENU convention ---------------------------------------

/// The local ENU convention used for the DOP horizontal/vertical split.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonEnuConvention {
    /// Geodetic-ellipsoid-normal ENU (the GNSS-standard default, RTKLIB
    /// `xyz2enu`); identical to sidereon_dop.
    GeodeticNormal = 0,
    /// Geocentric-radial ENU whose up is `position / |position|`; changes only
    /// HDOP/VDOP (GDOP/PDOP/TDOP are identical).
    GeocentricRadial = 1,
}

unsafe fn write_frame_matrix(
    fn_name: &str,
    ts: *const SidereonTimeScales,
    out_matrix: *mut f64,
    compute: impl FnOnce(&CoreTimeScales) -> Result<[[f64; 3]; 3], FrameTransformError>,
) -> SidereonStatus {
    let out_matrix = c_try!(require_out(out_matrix, fn_name, "out_matrix"));
    for idx in 0..9 {
        *out_matrix.add(idx) = 0.0;
    }
    let ts = c_try!(c_try!(require_ref(ts, fn_name, "ts")).to_core(fn_name));
    match compute(&ts) {
        Ok(m) => {
            copy_flat9(out_matrix, m);
            SidereonStatus::Ok
        }
        Err(err) => map_frame_transform_error(fn_name, err),
    }
}

unsafe fn write_frame_matrix_polar(
    fn_name: &str,
    ts: *const SidereonTimeScales,
    xp_arcsec: f64,
    yp_arcsec: f64,
    out_matrix: *mut f64,
    compute: impl FnOnce(&CoreTimeScales, ft::PolarMotion) -> Result<[[f64; 3]; 3], FrameTransformError>,
) -> SidereonStatus {
    let out_matrix = c_try!(require_out(out_matrix, fn_name, "out_matrix"));
    for idx in 0..9 {
        *out_matrix.add(idx) = 0.0;
    }
    let ts = c_try!(c_try!(require_ref(ts, fn_name, "ts")).to_core(fn_name));
    let pole = c_try!(polar_motion_from_arcsec(fn_name, xp_arcsec, yp_arcsec));
    match compute(&ts, pole) {
        Ok(m) => {
            copy_flat9(out_matrix, m);
            SidereonStatus::Ok
        }
        Err(err) => map_frame_transform_error(fn_name, err),
    }
}

pub(crate) fn polar_motion_from_arcsec(
    fn_name: &str,
    xp_arcsec: f64,
    yp_arcsec: f64,
) -> Result<ft::PolarMotion, SidereonStatus> {
    ft::PolarMotion::from_arcseconds(xp_arcsec, yp_arcsec)
        .map_err(|err| map_frame_transform_error(fn_name, err))
}

/// GCRS to the mean equator and equinox of date rotation in row-major order.
///
/// Safety: ts points to a time-scales record and out_matrix to nine doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_frame_gcrs_to_mean_of_date_matrix(
    ts: *const SidereonTimeScales,
    out_matrix: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_frame_gcrs_to_mean_of_date_matrix";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        write_frame_matrix(OP, ts, out_matrix, ft::gcrs_to_mean_of_date_matrix)
    })
}

/// The mean equator and equinox of date to GCRS rotation in row-major order.
///
/// Safety: ts points to a time-scales record and out_matrix to nine doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_frame_mean_of_date_to_gcrs_matrix(
    ts: *const SidereonTimeScales,
    out_matrix: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_frame_mean_of_date_to_gcrs_matrix";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        write_frame_matrix(OP, ts, out_matrix, ft::mean_of_date_to_gcrs_matrix)
    })
}

/// Rotate a vector from GCRS to the mean equator and equinox of date at TT.
///
/// Safety: vector and out_vector point to three doubles each; ts points to a
/// SidereonTimeScales.
#[no_mangle]
pub unsafe extern "C" fn sidereon_frame_gcrs_to_mean_of_date_vector(
    vector: *const f64,
    ts: *const SidereonTimeScales,
    out_vector: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_frame_gcrs_to_mean_of_date_vector";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_vector = c_try!(require_out_f64_array::<3>(out_vector, OP, "out_vector"));
        *out_vector = [0.0; 3];
        let vector = c_try!(read_vec3(OP, "vector", vector));
        let ts = c_try!(c_try!(require_ref(ts, OP, "ts")).to_core(OP));
        match ft::gcrs_to_mean_of_date_vector(vector, &ts) {
            Ok(rotated) => {
                *out_vector = rotated;
                SidereonStatus::Ok
            }
            Err(err) => map_frame_transform_error(OP, err),
        }
    })
}

/// Rotate a vector from the mean equator and equinox of date to GCRS at TT.
///
/// Safety: vector and out_vector point to three doubles each; ts points to a
/// SidereonTimeScales.
#[no_mangle]
pub unsafe extern "C" fn sidereon_frame_mean_of_date_to_gcrs_vector(
    vector: *const f64,
    ts: *const SidereonTimeScales,
    out_vector: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_frame_mean_of_date_to_gcrs_vector";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_vector = c_try!(require_out_f64_array::<3>(out_vector, OP, "out_vector"));
        *out_vector = [0.0; 3];
        let vector = c_try!(read_vec3(OP, "vector", vector));
        let ts = c_try!(c_try!(require_ref(ts, OP, "ts")).to_core(OP));
        match ft::mean_of_date_to_gcrs_vector(vector, &ts) {
            Ok(rotated) => {
                *out_vector = rotated;
                SidereonStatus::Ok
            }
            Err(err) => map_frame_transform_error(OP, err),
        }
    })
}

/// Geometrical topocentric `(azimuth_deg, elevation_deg, range_km)` from ITRS
/// target coordinates in kilometres using Skyfield's astronomical-unit station
/// coordinates.
///
/// Safety: target_itrs_km and out_topocentric point to three doubles each.
#[no_mangle]
pub unsafe extern "C" fn sidereon_frame_itrs_to_topocentric_skyfield(
    target_itrs_km: *const f64,
    station_lat_deg: f64,
    station_lon_deg: f64,
    station_alt_km: f64,
    out_topocentric: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_frame_itrs_to_topocentric_skyfield";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_topocentric = c_try!(require_out_f64_array::<3>(
            out_topocentric,
            OP,
            "out_topocentric"
        ));
        *out_topocentric = [0.0; 3];
        let target = c_try!(read_vec3(OP, "target_itrs_km", target_itrs_km));
        let station = ft::GeodeticStationKm {
            latitude_deg: station_lat_deg,
            longitude_deg: station_lon_deg,
            altitude_km: station_alt_km,
        };
        match ft::itrs_to_topocentric_skyfield(target, &station) {
            Ok((az, el, range)) => {
                *out_topocentric = [az, el, range];
                SidereonStatus::Ok
            }
            Err(err) => map_frame_transform_error(OP, err),
        }
    })
}

/// Geocentric local vertical unit vector at a receiver ECEF position in metres
/// (`sidereon::frame::geocentric_up`). A zero-length position degenerates to `+Z`.
///
/// Safety: position_ecef_m and out_up must each point to three doubles.
/// In-place aliasing (`position_ecef_m == out_up`) is supported.
#[no_mangle]
pub unsafe extern "C" fn sidereon_frame_geocentric_up(
    position_ecef_m: *const f64,
    out_up: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_frame_geocentric_up";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_up = c_try!(require_out_f64_array::<3>(out_up, OP, "out_up"));
        let position = match read_vec3(OP, "position_ecef_m", position_ecef_m) {
            Ok(v) => v,
            Err(status) => {
                out_up.write([0.0; 3]);
                return status;
            }
        };
        out_up.write(sidereon::frame::geocentric_up(position));
        SidereonStatus::Ok
    })
}

/// Geocentric local east unit vector for a given local vertical vector
/// (`sidereon::frame::geocentric_east`). Degenerates to `+X` when `up` is parallel to `Z`.
///
/// Safety: up and out_east must each point to three doubles.
/// In-place aliasing (`up == out_east`) is supported.
#[no_mangle]
pub unsafe extern "C" fn sidereon_frame_geocentric_east(
    up: *const f64,
    out_east: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_frame_geocentric_east";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_east = c_try!(require_out_f64_array::<3>(out_east, OP, "out_east"));
        let up = match read_vec3(OP, "up", up) {
            Ok(v) => v,
            Err(status) => {
                out_east.write([0.0; 3]);
                return status;
            }
        };
        out_east.write(sidereon::frame::geocentric_east(up));
        SidereonStatus::Ok
    })
}

/// Geocentric local North-East-Up unit basis at a receiver ECEF position in metres
/// (`sidereon::frame::geocentric_neu_basis`).
///
/// Safety: position_ecef_m must point to three doubles; out_north, out_east, and
/// out_up must point to disjoint writable arrays of three doubles each.
/// `position_ecef_m` may alias one of the output arrays.
#[no_mangle]
pub unsafe extern "C" fn sidereon_frame_geocentric_neu_basis(
    position_ecef_m: *const f64,
    out_north: *mut f64,
    out_east: *mut f64,
    out_up: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_frame_geocentric_neu_basis";
    clear_outputs!([out_north => 3, out_east => 3, out_up => 3], [position_ecef_m => 3]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        if !out_north.is_null() && !out_east.is_null() && !out_up.is_null() {
            let outputs = [
                Some((
                    c_try!(checked_output_range(OP, out_north, 3, "out_north")),
                    "out_north",
                )),
                Some((
                    c_try!(checked_output_range(OP, out_east, 3, "out_east")),
                    "out_east",
                )),
                Some((
                    c_try!(checked_output_range(OP, out_up, 3, "out_up")),
                    "out_up",
                )),
            ];
            c_try!(reject_overlapping_optional_outputs(OP, &outputs));
        }
        let out_north = c_try!(require_out_f64_array::<3>(out_north, OP, "out_north"));
        let out_east = c_try!(require_out_f64_array::<3>(out_east, OP, "out_east"));
        let out_up = c_try!(require_out_f64_array::<3>(out_up, OP, "out_up"));
        let position = match read_vec3(OP, "position_ecef_m", position_ecef_m) {
            Ok(v) => v,
            Err(status) => {
                out_north.write([0.0; 3]);
                out_east.write([0.0; 3]);
                out_up.write([0.0; 3]);
                return status;
            }
        };
        let (north, east, up) = sidereon::frame::geocentric_neu_basis(position);
        out_north.write(north);
        out_east.write(east);
        out_up.write(up);
        SidereonStatus::Ok
    })
}

#[cfg(test)]
mod geocentric_basis_tests {
    use super::*;

    #[test]
    fn geocentric_basis_matches_engine_bit_for_bit() {
        let samples = [
            [4_075_578.385, 931_852.890, 4_801_570.154],
            [0.0, 0.0, 6_356_752.314_245],
            [0.0, 0.0, 0.0],
            [-2_706_115.2, -4_261_059.5, 3_885_725.4],
        ];
        for pos in samples {
            let expected_up = sidereon::frame::geocentric_up(pos);
            let expected_east = sidereon::frame::geocentric_east(expected_up);
            let (expected_n, expected_e, expected_u) = sidereon::frame::geocentric_neu_basis(pos);

            let mut up = [0.0; 3];
            assert_eq!(
                unsafe { sidereon_frame_geocentric_up(pos.as_ptr(), up.as_mut_ptr()) },
                SidereonStatus::Ok
            );
            assert_eq!(up.map(f64::to_bits), expected_up.map(f64::to_bits));

            let mut east = [0.0; 3];
            assert_eq!(
                unsafe { sidereon_frame_geocentric_east(up.as_ptr(), east.as_mut_ptr()) },
                SidereonStatus::Ok
            );
            assert_eq!(east.map(f64::to_bits), expected_east.map(f64::to_bits));

            let mut n = [0.0; 3];
            let mut e = [0.0; 3];
            let mut u = [0.0; 3];
            assert_eq!(
                unsafe {
                    sidereon_frame_geocentric_neu_basis(
                        pos.as_ptr(),
                        n.as_mut_ptr(),
                        e.as_mut_ptr(),
                        u.as_mut_ptr(),
                    )
                },
                SidereonStatus::Ok
            );
            assert_eq!(n.map(f64::to_bits), expected_n.map(f64::to_bits));
            assert_eq!(e.map(f64::to_bits), expected_e.map(f64::to_bits));
            assert_eq!(u.map(f64::to_bits), expected_u.map(f64::to_bits));
        }

        // Overlap rejection.
        let pos = [4_075_578.385, 931_852.890, 4_801_570.154];
        let mut buf = [0.0; 3];
        let mut other = [0.0; 3];
        assert_eq!(
            unsafe {
                sidereon_frame_geocentric_neu_basis(
                    pos.as_ptr(),
                    buf.as_mut_ptr(),
                    buf.as_mut_ptr(),
                    other.as_mut_ptr(),
                )
            },
            SidereonStatus::InvalidArgument
        );

        // In-place input/output aliasing preserves exact results without corruption.
        let expected_up = sidereon::frame::geocentric_up(pos);
        let expected_east = sidereon::frame::geocentric_east(expected_up);
        let (expected_n, expected_e, expected_u) = sidereon::frame::geocentric_neu_basis(pos);

        let mut alias_up = pos;
        assert_eq!(
            unsafe { sidereon_frame_geocentric_up(alias_up.as_ptr(), alias_up.as_mut_ptr()) },
            SidereonStatus::Ok
        );
        assert_eq!(alias_up.map(f64::to_bits), expected_up.map(f64::to_bits));

        let mut alias_east = expected_up;
        assert_eq!(
            unsafe { sidereon_frame_geocentric_east(alias_east.as_ptr(), alias_east.as_mut_ptr()) },
            SidereonStatus::Ok
        );
        assert_eq!(
            alias_east.map(f64::to_bits),
            expected_east.map(f64::to_bits)
        );

        let mut alias_n = pos;
        let mut e = [0.0; 3];
        let mut u = [0.0; 3];
        assert_eq!(
            unsafe {
                sidereon_frame_geocentric_neu_basis(
                    alias_n.as_ptr(),
                    alias_n.as_mut_ptr(),
                    e.as_mut_ptr(),
                    u.as_mut_ptr(),
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(alias_n.map(f64::to_bits), expected_n.map(f64::to_bits));
        assert_eq!(e.map(f64::to_bits), expected_e.map(f64::to_bits));
        assert_eq!(u.map(f64::to_bits), expected_u.map(f64::to_bits));
    }

    #[test]
    fn frame_teme_to_gcrs_matrix_matches_engine_bitwise_and_error_paths() {
        let mut ts = std::mem::MaybeUninit::<SidereonTimeScales>::uninit();
        assert_eq!(
            unsafe { sidereon_timescales_from_utc(2020, 7, 2, 17, 28, 42.0, ts.as_mut_ptr()) },
            SidereonStatus::Ok
        );
        let ts = unsafe { ts.assume_init() };
        let core_ts = CoreTimeScales::from_utc(2020, 7, 2, 17, 28, 42.0).unwrap();
        let expected = ft::teme_to_gcrs_matrix(&core_ts).unwrap();

        let mut got = [0.0; 9];
        assert_eq!(
            unsafe { sidereon_frame_teme_to_gcrs_matrix(&ts, got.as_mut_ptr()) },
            SidereonStatus::Ok
        );
        for row in 0..3 {
            for col in 0..3 {
                assert_eq!(got[row * 3 + col].to_bits(), expected[row][col].to_bits());
            }
        }

        // Non-finite time scales fails with FrameTransform engine error.
        let mut bad_ts = ts;
        bad_ts.jd_tt = f64::NAN;
        assert_eq!(
            unsafe { sidereon_frame_teme_to_gcrs_matrix(&bad_ts, got.as_mut_ptr()) },
            SidereonStatus::InvalidArgument
        );
        let mut info = std::mem::MaybeUninit::<SidereonEngineErrorInfo>::uninit();
        assert_eq!(
            unsafe { sidereon_last_engine_error_info(info.as_mut_ptr()) },
            SidereonStatus::Ok
        );
        assert_eq!(
            unsafe { info.assume_init() }.family,
            SidereonEngineErrorFamily::FrameTransform
        );

        // Pre-engine null pointer error clears prior engine error.
        assert_eq!(
            unsafe { sidereon_frame_teme_to_gcrs_matrix(ptr::null(), got.as_mut_ptr()) },
            SidereonStatus::NullPointer
        );
        assert_eq!(
            unsafe { sidereon_last_engine_error_info(info.as_mut_ptr()) },
            SidereonStatus::Ok
        );
        assert_eq!(
            unsafe { info.assume_init() }.family,
            SidereonEngineErrorFamily::None
        );
    }
}
