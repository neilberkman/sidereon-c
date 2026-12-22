use super::*;
use crate::engine_error::engine_error_operation_boundary;
use sidereon_core::astro::frames::{Iers2010EarthOrientationProvider, Iers2010EopSample};
use sidereon_core::astro::time::ValidityMode;

/// Owned IERS 2010 orientation provider. Release with
/// sidereon_iers2010_earth_orientation_provider_free.
pub struct SidereonIers2010EarthOrientationProvider {
    pub(crate) inner: Arc<Iers2010EarthOrientationProvider>,
}

/// A daily IERS Earth orientation sample. Compare fields by value.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SidereonIers2010EopSample {
    /// UTC modified Julian date.
    pub mjd_utc: i32,
    /// Pole X in arcseconds.
    pub xp_arcsec: f64,
    /// Pole Y in arcseconds.
    pub yp_arcsec: f64,
    /// UT1 minus UTC in seconds.
    pub ut1_minus_utc_s: f64,
    /// Excess length of day in seconds.
    pub lod_s: f64,
    /// Celestial pole X correction in arcseconds.
    pub dx_arcsec: f64,
    /// Celestial pole Y correction in arcseconds.
    pub dy_arcsec: f64,
    /// Whether both pole rates are supplied.
    pub has_pole_rates: bool,
    /// Pole X and Y rates in radians per second when supplied.
    pub pole_rates_rad_s: [f64; 2],
}

impl From<SidereonIers2010EopSample> for Iers2010EopSample {
    fn from(sample: SidereonIers2010EopSample) -> Self {
        Self {
            mjd_utc: sample.mjd_utc,
            xp_arcsec: sample.xp_arcsec,
            yp_arcsec: sample.yp_arcsec,
            ut1_minus_utc_s: sample.ut1_minus_utc_s,
            lod_s: sample.lod_s,
            dx_arcsec: sample.dx_arcsec,
            dy_arcsec: sample.dy_arcsec,
            pole_rates_rad_s: sample.has_pole_rates.then_some(sample.pole_rates_rad_s),
        }
    }
}

/// Earth orientation at one instant. Matrices use row-major order.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonEarthOrientation {
    /// Time scales at the instant and UT1 coverage status.
    pub time_scales: SidereonTimeScales,
    /// Polar motion X and Y in radians.
    pub polar_motion_rad: [f64; 2],
    /// Earth spin vector in ITRF, in radians per second.
    pub earth_rotation_vector_itrf_rad_s: [f64; 3],
    /// Rotation from GCRF to ITRF.
    pub gcrf_to_itrf_matrix: [[f64; 3]; 3],
    /// Rotation from ITRF to GCRF.
    pub itrf_to_gcrf_matrix: [[f64; 3]; 3],
    /// Time derivative of the GCRF to ITRF rotation.
    pub gcrf_to_itrf_rotation_rate_matrix: [[f64; 3]; 3],
    /// Time derivative of the ITRF to GCRF rotation.
    pub itrf_to_gcrf_rotation_rate_matrix: [[f64; 3]; 3],
    /// Whether an IERS 2010 rotation quaternion is available.
    pub has_iers2010_quaternion: bool,
    /// IERS 2010 rotation quaternion in scalar-first order when available.
    pub iers2010_quaternion: [f64; 4],
}

pub(crate) fn orientation_to_c(
    value: &sidereon_core::astro::frames::EarthOrientation,
) -> SidereonEarthOrientation {
    let pole = value.polar_motion();
    let quaternion = value.iers2010_quaternion();
    SidereonEarthOrientation {
        time_scales: SidereonTimeScales::from_core(&value.time_scales()),
        polar_motion_rad: [pole.xp_rad, pole.yp_rad],
        earth_rotation_vector_itrf_rad_s: value.earth_rotation_vector_itrf_rad_s(),
        gcrf_to_itrf_matrix: value.gcrf_to_itrf_matrix(),
        itrf_to_gcrf_matrix: value.itrf_to_gcrf_matrix(),
        gcrf_to_itrf_rotation_rate_matrix: value.gcrf_to_itrf_rotation_rate_matrix(),
        itrf_to_gcrf_rotation_rate_matrix: value.itrf_to_gcrf_rotation_rate_matrix(),
        has_iers2010_quaternion: quaternion.is_some(),
        iers2010_quaternion: quaternion.unwrap_or_default(),
    }
}

/// Build an IERS 2010 orientation provider from daily samples.
///
/// Safety: samples points to count entries. out is disjoint writable handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_iers2010_earth_orientation_provider_new(
    samples: *const SidereonIers2010EopSample,
    count: usize,
    out: *mut *mut SidereonIers2010EarthOrientationProvider,
) -> SidereonStatus {
    const OP: &str = "sidereon_iers2010_earth_orientation_provider_new";
    clear_outputs!([out], [samples => count]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        out.write(ptr::null_mut());
        let samples = c_try!(require_slice(samples, count, OP, "samples"));
        let provider = c_try!(Iers2010EarthOrientationProvider::new(
            samples.iter().copied().map(Into::into).collect()
        )
        .map_err(|err| map_frame_transform_error(OP, err)));
        out.write(Box::into_raw(Box::new(
            SidereonIers2010EarthOrientationProvider {
                inner: Arc::new(provider),
            },
        )));
        SidereonStatus::Ok
    })
}

/// Copy an orientation provider with the selected UT1 validity policy.
///
/// Safety: provider is live and out is disjoint writable handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_iers2010_earth_orientation_provider_with_validity(
    provider: *const SidereonIers2010EarthOrientationProvider,
    permissive: bool,
    out: *mut *mut SidereonIers2010EarthOrientationProvider,
) -> SidereonStatus {
    const OP: &str = "sidereon_iers2010_earth_orientation_provider_with_validity";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        c_try!(reject_output_overlaps_handle(
            OP, out, "out", provider, "provider"
        ));
        out.write(ptr::null_mut());
        let provider = c_try!(require_ref(provider, OP, "provider"));
        let validity = if permissive {
            ValidityMode::Permissive
        } else {
            ValidityMode::Strict
        };
        let inner = Arc::new((*provider.inner).clone().with_validity(validity));
        out.write(Box::into_raw(Box::new(
            SidereonIers2010EarthOrientationProvider { inner },
        )));
        SidereonStatus::Ok
    })
}

/// Compare two IERS 2010 providers by value.
///
/// Safety: both handles are live and out points to disjoint writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_iers2010_earth_orientation_provider_equal(
    left: *const SidereonIers2010EarthOrientationProvider,
    right: *const SidereonIers2010EarthOrientationProvider,
    out: *mut bool,
) -> SidereonStatus {
    const OP: &str = "sidereon_iers2010_earth_orientation_provider_equal";
    clear_outputs!([out], [left, right]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        c_try!(reject_output_overlaps_handle(OP, out, "out", left, "left"));
        c_try!(reject_output_overlaps_handle(
            OP, out, "out", right, "right"
        ));
        let left = c_try!(require_ref(left, OP, "left"));
        let right = c_try!(require_ref(right, OP, "right"));
        out.write(left.inner == right.inner);
        SidereonStatus::Ok
    })
}

/// Evaluate the IERS 2010 orientation at a UTC MJD and seconds within that day.
///
/// Safety: provider is live and out is disjoint writable orientation storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_iers2010_earth_orientation_provider_orientation_at_utc_mjd(
    provider: *const SidereonIers2010EarthOrientationProvider,
    mjd_utc: i32,
    seconds_in_day: f64,
    out: *mut SidereonEarthOrientation,
) -> SidereonStatus {
    const OP: &str = "sidereon_iers2010_earth_orientation_provider_orientation_at_utc_mjd";
    clear_outputs!([out], [provider]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        c_try!(reject_output_overlaps_handle(
            OP, out, "out", provider, "provider"
        ));
        let provider = c_try!(require_ref(provider, OP, "provider"));
        let value = c_try!(provider
            .inner
            .orientation_at_utc_mjd(mjd_utc, seconds_in_day)
            .map_err(|err| map_frame_transform_error(OP, err)));
        out.write(orientation_to_c(&value));
        SidereonStatus::Ok
    })
}

/// Release an IERS 2010 orientation provider.
///
/// Safety: provider is NULL or a live owned provider.
#[no_mangle]
pub unsafe extern "C" fn sidereon_iers2010_earth_orientation_provider_free(
    provider: *mut SidereonIers2010EarthOrientationProvider,
) {
    ffi_boundary(
        "sidereon_iers2010_earth_orientation_provider_free",
        (),
        || free_boxed(provider),
    );
}

/// Evaluate IERS 2010 orientation at absolute TDB seconds past J2000.
///
/// Safety: provider is live and out is disjoint writable orientation storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_iers2010_earth_orientation_provider_orientation_at_tdb_seconds(
    provider: *const SidereonIers2010EarthOrientationProvider,
    epoch_tdb_seconds: f64,
    out: *mut SidereonEarthOrientation,
) -> SidereonStatus {
    clear_outputs!([out], [provider]);
    use sidereon_core::astro::frames::EarthOrientationProvider;
    const OP: &str = "sidereon_iers2010_earth_orientation_provider_orientation_at_tdb_seconds";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        c_try!(reject_output_overlaps_handle(
            OP, out, "out", provider, "provider"
        ));
        let provider = c_try!(require_ref(provider, OP, "provider"));
        let value = c_try!(provider
            .inner
            .orientation_at_tdb_seconds(epoch_tdb_seconds)
            .map_err(|err| map_frame_transform_error(OP, err)));
        out.write(orientation_to_c(&value));
        SidereonStatus::Ok
    })
}

/// Evaluate IERS 2010 orientation at a UTC MJD and seconds within that day and
/// rotate an ITRF position vector in metres into GCRF.
///
/// Safety: provider is live; position_itrf_m and out_position_gcrf_m point to
/// three doubles each; out_position_gcrf_m is disjoint from provider.
#[no_mangle]
pub unsafe extern "C" fn sidereon_iers2010_earth_orientation_provider_itrf_to_gcrf_position_m_at_utc_mjd(
    provider: *const SidereonIers2010EarthOrientationProvider,
    mjd_utc: i32,
    seconds_in_day: f64,
    position_itrf_m: *const f64,
    out_position_gcrf_m: *mut f64,
) -> SidereonStatus {
    const OP: &str =
        "sidereon_iers2010_earth_orientation_provider_itrf_to_gcrf_position_m_at_utc_mjd";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out_f64_array::<3>(
            out_position_gcrf_m,
            OP,
            "out_position_gcrf_m"
        ));
        c_try!(reject_output_overlaps_handle(
            OP,
            out,
            "out_position_gcrf_m",
            provider,
            "provider"
        ));
        *out = [0.0; 3];
        let provider = c_try!(require_ref(provider, OP, "provider"));
        let position = c_try!(read_vec3(OP, "position_itrf_m", position_itrf_m));
        let orientation = c_try!(provider
            .inner
            .orientation_at_utc_mjd(mjd_utc, seconds_in_day)
            .map_err(|err| map_frame_transform_error(OP, err)));
        let rotated = c_try!(orientation
            .itrf_to_gcrf_position_m(position)
            .map_err(|err| map_frame_transform_error(OP, err)));
        *out = rotated;
        SidereonStatus::Ok
    })
}

/// Evaluate IERS 2010 orientation at absolute TDB seconds past J2000 and rotate
/// an ITRF position vector in metres into GCRF.
///
/// Safety: provider is live; position_itrf_m and out_position_gcrf_m point to
/// three doubles each; out_position_gcrf_m is disjoint from provider.
#[no_mangle]
pub unsafe extern "C" fn sidereon_iers2010_earth_orientation_provider_itrf_to_gcrf_position_m_at_tdb_seconds(
    provider: *const SidereonIers2010EarthOrientationProvider,
    epoch_tdb_seconds: f64,
    position_itrf_m: *const f64,
    out_position_gcrf_m: *mut f64,
) -> SidereonStatus {
    use sidereon_core::astro::frames::EarthOrientationProvider;
    const OP: &str =
        "sidereon_iers2010_earth_orientation_provider_itrf_to_gcrf_position_m_at_tdb_seconds";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out_f64_array::<3>(
            out_position_gcrf_m,
            OP,
            "out_position_gcrf_m"
        ));
        c_try!(reject_output_overlaps_handle(
            OP,
            out,
            "out_position_gcrf_m",
            provider,
            "provider"
        ));
        *out = [0.0; 3];
        let provider = c_try!(require_ref(provider, OP, "provider"));
        let position = c_try!(read_vec3(OP, "position_itrf_m", position_itrf_m));
        let orientation = c_try!(provider
            .inner
            .orientation_at_tdb_seconds(epoch_tdb_seconds)
            .map_err(|err| map_frame_transform_error(OP, err)));
        let rotated = c_try!(orientation
            .itrf_to_gcrf_position_m(position)
            .map_err(|err| map_frame_transform_error(OP, err)));
        *out = rotated;
        SidereonStatus::Ok
    })
}

/// Rotate an ITRF position vector in metres into GCRF using Earth orientation
/// evaluated from time scales and polar motion in arcseconds.
///
/// Safety: ts points to a SidereonTimeScales; position_itrf_m and
/// out_position_gcrf_m point to three doubles each.
#[no_mangle]
pub unsafe extern "C" fn sidereon_earth_orientation_itrf_to_gcrf_position_m(
    ts: *const SidereonTimeScales,
    xp_arcsec: f64,
    yp_arcsec: f64,
    position_itrf_m: *const f64,
    out_position_gcrf_m: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_earth_orientation_itrf_to_gcrf_position_m";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out_f64_array::<3>(
            out_position_gcrf_m,
            OP,
            "out_position_gcrf_m"
        ));
        *out = [0.0; 3];
        let ts = c_try!(c_try!(require_ref(ts, OP, "ts")).to_core(OP));
        let pole = c_try!(
            sidereon_core::astro::frames::transforms::PolarMotion::from_arcseconds(
                xp_arcsec, yp_arcsec
            )
            .map_err(|err| map_frame_transform_error(OP, err))
        );
        let position = c_try!(read_vec3(OP, "position_itrf_m", position_itrf_m));
        let orientation = c_try!(
            sidereon_core::astro::frames::EarthOrientation::from_time_scales_with_polar_motion(
                &ts, pole
            )
            .map_err(|err| map_frame_transform_error(OP, err))
        );
        let rotated = c_try!(orientation
            .itrf_to_gcrf_position_m(position)
            .map_err(|err| map_frame_transform_error(OP, err)));
        *out = rotated;
        SidereonStatus::Ok
    })
}

/// Owned IAU 2006 orientation with separate celestial and terrestrial rotations
/// through the celestial intermediate reference system (CIRS). Create with
/// `sidereon_iau2006_rotation_new` or `sidereon_iau2006_rotation_from_utc` and
/// release with `sidereon_iau2006_rotation_free`.
pub struct SidereonIau2006Rotation {
    inner: sidereon_core::astro::frames::iau2006::Iau2006Rotation,
}

/// Evaluate an IAU 2006 rotation from two-part TT and UT1 Julian dates and
/// polar motion `[xp, yp]` in radians.
///
/// Safety: tt, ut1, and polar_motion_rad each point to two readable doubles;
/// out points to writable handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_iau2006_rotation_new(
    tt: *const f64,
    ut1: *const f64,
    polar_motion_rad: *const f64,
    out: *mut *mut SidereonIau2006Rotation,
) -> SidereonStatus {
    const OP: &str = "sidereon_iau2006_rotation_new";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        *out = ptr::null_mut();
        let tt = *c_try!(require_f64_array::<2>(tt, OP, "tt"));
        let ut1 = *c_try!(require_f64_array::<2>(ut1, OP, "ut1"));
        let polar_motion_rad = *c_try!(require_f64_array::<2>(
            polar_motion_rad,
            OP,
            "polar_motion_rad"
        ));
        let inner = c_try!(sidereon_core::astro::frames::iau2006::Iau2006Rotation::new(
            tt,
            ut1,
            polar_motion_rad
        )
        .map_err(|err| map_frame_transform_error(OP, err)));
        write_boxed_handle(out, SidereonIau2006Rotation { inner });
        SidereonStatus::Ok
    })
}

/// Evaluate an IAU 2006 rotation from a two-part UTC quasi-Julian date on or
/// after 1960-01-01 and the bracketing daily IERS EOP records.
///
/// Safety: utc points to two readable doubles; before and after point to
/// readable SidereonIers2010EopSample values; out points to writable handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_iau2006_rotation_from_utc(
    utc: *const f64,
    before: *const SidereonIers2010EopSample,
    after: *const SidereonIers2010EopSample,
    out: *mut *mut SidereonIau2006Rotation,
) -> SidereonStatus {
    const OP: &str = "sidereon_iau2006_rotation_from_utc";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        *out = ptr::null_mut();
        let utc = *c_try!(require_f64_array::<2>(utc, OP, "utc"));
        let before = *c_try!(require_ref(before, OP, "before"));
        let after = *c_try!(require_ref(after, OP, "after"));
        let inner = c_try!(
            sidereon_core::astro::frames::iau2006::Iau2006Rotation::from_utc(
                utc,
                before.into(),
                after.into()
            )
            .map_err(|err| map_frame_transform_error(OP, err))
        );
        write_boxed_handle(out, SidereonIau2006Rotation { inner });
        SidereonStatus::Ok
    })
}

/// Read the 3x3 GCRS-to-CIRS rotation matrix in row-major order.
///
/// Safety: rotation is live; out_matrix points to nine writable doubles disjoint from rotation.
#[no_mangle]
pub unsafe extern "C" fn sidereon_iau2006_rotation_gcrs_to_cirs_matrix(
    rotation: *const SidereonIau2006Rotation,
    out_matrix: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_iau2006_rotation_gcrs_to_cirs_matrix";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out_f64_array::<9>(out_matrix, OP, "out_matrix"));
        c_try!(reject_output_overlaps_handle(
            OP,
            out,
            "out_matrix",
            rotation,
            "rotation"
        ));
        *out = [0.0; 9];
        let rotation = c_try!(require_ref(rotation, OP, "rotation"));
        let m = rotation.inner.gcrs_to_cirs_matrix();
        *out = [
            m[0][0], m[0][1], m[0][2], m[1][0], m[1][1], m[1][2], m[2][0], m[2][1], m[2][2],
        ];
        SidereonStatus::Ok
    })
}

/// Read the 3x3 CIRS-to-ITRS rotation matrix in row-major order.
///
/// Safety: rotation is live; out_matrix points to nine writable doubles disjoint from rotation.
#[no_mangle]
pub unsafe extern "C" fn sidereon_iau2006_rotation_cirs_to_itrs_matrix(
    rotation: *const SidereonIau2006Rotation,
    out_matrix: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_iau2006_rotation_cirs_to_itrs_matrix";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out_f64_array::<9>(out_matrix, OP, "out_matrix"));
        c_try!(reject_output_overlaps_handle(
            OP,
            out,
            "out_matrix",
            rotation,
            "rotation"
        ));
        *out = [0.0; 9];
        let rotation = c_try!(require_ref(rotation, OP, "rotation"));
        let m = rotation.inner.cirs_to_itrs_matrix();
        *out = [
            m[0][0], m[0][1], m[0][2], m[1][0], m[1][1], m[1][2], m[2][0], m[2][1], m[2][2],
        ];
        SidereonStatus::Ok
    })
}

/// Rotate a GCRS vector into ITRS via CIRS.
///
/// Safety: rotation is live; vector and out_vector point to three doubles each;
/// out_vector is disjoint from rotation.
#[no_mangle]
pub unsafe extern "C" fn sidereon_iau2006_rotation_to_itrs(
    rotation: *const SidereonIau2006Rotation,
    vector: *const f64,
    out_vector: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_iau2006_rotation_to_itrs";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out_f64_array::<3>(out_vector, OP, "out_vector"));
        c_try!(reject_output_overlaps_handle(
            OP,
            out,
            "out_vector",
            rotation,
            "rotation"
        ));
        *out = [0.0; 3];
        let rotation = c_try!(require_ref(rotation, OP, "rotation"));
        let vector = c_try!(read_vec3(OP, "vector", vector));
        *out = rotation.inner.to_itrs(vector);
        SidereonStatus::Ok
    })
}

/// Rotate an ITRS vector into GCRS via CIRS.
///
/// Safety: rotation is live; vector and out_vector point to three doubles each;
/// out_vector is disjoint from rotation.
#[no_mangle]
pub unsafe extern "C" fn sidereon_iau2006_rotation_to_gcrs(
    rotation: *const SidereonIau2006Rotation,
    vector: *const f64,
    out_vector: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_iau2006_rotation_to_gcrs";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out_f64_array::<3>(out_vector, OP, "out_vector"));
        c_try!(reject_output_overlaps_handle(
            OP,
            out,
            "out_vector",
            rotation,
            "rotation"
        ));
        *out = [0.0; 3];
        let rotation = c_try!(require_ref(rotation, OP, "rotation"));
        let vector = c_try!(read_vec3(OP, "vector", vector));
        *out = rotation.inner.to_gcrs(vector);
        SidereonStatus::Ok
    })
}

/// Release an IAU 2006 rotation handle. Passing NULL is a no-op.
///
/// Safety: rotation is NULL or a live owned handle.
#[no_mangle]
pub unsafe extern "C" fn sidereon_iau2006_rotation_free(rotation: *mut SidereonIau2006Rotation) {
    ffi_boundary("sidereon_iau2006_rotation_free", (), || {
        free_boxed(rotation)
    });
}
