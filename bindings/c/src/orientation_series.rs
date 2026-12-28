//! Samples and providers of Earth orientation, the conversion of states, and the zonal
//! tides of UT1.

use super::*;
use crate::body_positions::ut1_mode;
use crate::engine_error::engine_error_operation_boundary;
use crate::eop::{
    eop_error, eop_iers2010_samples, eop_leap_steps, eop_polar_motion_samples, eop_ut1_entries,
    missing_field_policy_from_c,
};
use crate::geometry_source::write_list;
use crate::iers2010::orientation_to_c;
use crate::igs_erp::{erp_options_from_c, erp_tide_policy, erp_value_to_c, map_igs_erp_error};
use crate::rinex_clock::clock_epoch_from_c;
use crate::sgp4_orbits::write_degraded;
use crate::time_tables::{ut1_entry_to_c, SidereonTimeTables, SidereonUt1Entry};
use sidereon_core::astro::frames::{
    EarthOrientation, EarthOrientationProvider, Iers2010EarthOrientationProvider,
    Iers2010EopSample, PolarMotionSample, PolarMotionSeriesEarthOrientationProvider,
};
use sidereon_core::astro::time::eop::LeapSecondExpirationStatus;
use sidereon_core::igs_erp::{
    lunisolar_fundamental_arguments, zonal_tide_ut1r_correction, zonal_tide_ut1s_correction,
    ErpError, ZonalTideCorrection,
};

/// Pole coordinates at one time.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SidereonPolarMotionSample {
    /// TDB seconds since J2000.
    pub epoch_tdb_seconds: f64,
    /// Pole X, radians.
    pub xp_rad: f64,
    /// Pole Y, radians.
    pub yp_rad: f64,
}

fn polar_motion_to_c(sample: &PolarMotionSample) -> SidereonPolarMotionSample {
    SidereonPolarMotionSample {
        epoch_tdb_seconds: sample.epoch_tdb_seconds,
        xp_rad: sample.polar_motion.xp_rad,
        yp_rad: sample.polar_motion.yp_rad,
    }
}

fn iers2010_sample_to_c(sample: &Iers2010EopSample) -> SidereonIers2010EopSample {
    SidereonIers2010EopSample {
        mjd_utc: sample.mjd_utc,
        xp_arcsec: sample.xp_arcsec,
        yp_arcsec: sample.yp_arcsec,
        ut1_minus_utc_s: sample.ut1_minus_utc_s,
        lod_s: sample.lod_s,
        dx_arcsec: sample.dx_arcsec,
        dy_arcsec: sample.dy_arcsec,
        has_pole_rates: sample.pole_rates_rad_s.is_some(),
        pole_rates_rad_s: sample.pole_rates_rad_s.unwrap_or_default(),
    }
}

/// Whether a file of leap seconds has expired.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonLeapSecondExpiration {
    /// The expiry date of the file is on or after the stated date.
    Valid = 0,
    /// The expiry date of the file is before the stated date: a later leap second may be
    /// missing.
    Expired = 1,
    /// The file states no expiry date, as a USNO tai-utc.dat.
    Unspecified = 2,
}

/// State whether a leap second file has expired at a UTC Modified Julian Date.
/// `*out_expires_mjd` is the expiry date and `*out_days_expired` the whole days since then;
/// both are 0 where they do not apply, and both may be NULL.
///
/// Safety: file is a live handle; out_expiration points to storage; out_expires_mjd and
/// out_days_expired are NULL or writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_eop_leap_second_expiration(
    file: *const SidereonEopFile,
    mjd_utc: i32,
    out_expiration: *mut SidereonLeapSecondExpiration,
    out_expires_mjd: *mut i32,
    out_days_expired: *mut i32,
) -> SidereonStatus {
    const OP: &str = "sidereon_eop_leap_second_expiration";
    clear_outputs!([out_expiration, out_expires_mjd, out_days_expired], [file]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_expiration, OP, "out_expiration"));
        let file = c_try!(require_ref(file, OP, "file"));
        let Some(table) = file.leap_seconds() else {
            return extra_invalid_arg(OP, "expected a leap-second file");
        };
        let (expiration, expires, days) = match table.expiration_status_at_mjd(mjd_utc) {
            LeapSecondExpirationStatus::Valid { expires_mjd } => {
                (SidereonLeapSecondExpiration::Valid, expires_mjd, 0)
            }
            LeapSecondExpirationStatus::Expired {
                expires_mjd,
                days_expired,
            } => (
                SidereonLeapSecondExpiration::Expired,
                expires_mjd,
                days_expired,
            ),
            _ => (SidereonLeapSecondExpiration::Unspecified, 0, 0),
        };
        *out = expiration;
        if let Some(out) = out_expires_mjd.as_mut() {
            *out = expires;
        }
        if let Some(out) = out_days_expired.as_mut() {
            *out = days;
        }
        SidereonStatus::Ok
    })
}

/// Copy the UT1 entries of a C04 or finals file. NULL options take the defaults; the options
/// are those of sidereon_timescales_from_scale_with_eop. Variable-length output contract.
///
/// Safety: file is a live handle; options is NULL or points to its structure; out points to
/// len entries or is NULL when len is 0; out_written and out_required point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_eop_ut1_entries(
    file: *const SidereonEopFile,
    options: *const SidereonEopConversionOptionsV1,
    out: *mut SidereonUt1Entry,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_eop_ut1_entries";
    clear_outputs!([out_written, out_required; out => len], [file, options]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let file = c_try!(require_ref(file, OP, "file"));
        let rows: Vec<_> = c_try!(eop_ut1_entries(OP, file, options, "UT1 entries"))
            .iter()
            .map(ut1_entry_to_c)
            .collect();
        write_list(OP, &rows, out, len, out_written, out_required)
    })
}

/// Copy the pole coordinates of a C04 or finals file. NULL leap_file takes the built-in
/// leap seconds; the options are those of sidereon_eop_to_polar_motion_provider.
/// Variable-length output contract.
///
/// Safety: file is a live handle; leap_file is NULL or a live handle; options is NULL or
/// points to its structure; out points to len entries or is NULL when len is 0; out_written
/// and out_required point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_eop_polar_motion_samples(
    file: *const SidereonEopFile,
    leap_file: *const SidereonEopFile,
    options: *const SidereonEopConversionOptionsV1,
    out: *mut SidereonPolarMotionSample,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_eop_polar_motion_samples";
    clear_outputs!([out_written, out_required; out => len], [file, leap_file, options]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let file = c_try!(require_ref(file, OP, "file"));
        let leaps = c_try!(eop_leap_steps(OP, leap_file.as_ref()));
        let samples = c_try!(c_try!(eop_polar_motion_samples(OP, file, options, &leaps))
            .map_err(|error| eop_error(OP, error)));
        let rows: Vec<_> = samples.iter().map(polar_motion_to_c).collect();
        write_list(OP, &rows, out, len, out_written, out_required)
    })
}

/// Copy the daily samples of a C04 or finals file for an IERS 2010 provider. A length of day
/// or a pole offset that the file leaves out is NaN when the options keep it. The options
/// are those of sidereon_eop_to_iers2010_provider. Variable-length output contract.
///
/// Safety: file is a live handle; options is NULL or points to its structure; out points to
/// len entries or is NULL when len is 0; out_written and out_required point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_eop_iers2010_samples(
    file: *const SidereonEopFile,
    options: *const SidereonEopConversionOptionsV1,
    out: *mut SidereonIers2010EopSample,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_eop_iers2010_samples";
    clear_outputs!([out_written, out_required; out => len], [file, options]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let file = c_try!(require_ref(file, OP, "file"));
        let samples =
            c_try!(c_try!(eop_iers2010_samples(OP, file, options))
                .map_err(|error| eop_error(OP, error)));
        let rows: Vec<_> = samples.iter().map(iers2010_sample_to_c).collect();
        write_list(OP, &rows, out, len, out_written, out_required)
    })
}

/// Make a polar motion provider from own samples, at least two in order of time. NULL tables
/// take the built-in time tables. With permissive_ut1 false the provider refuses an epoch
/// outside the UT1 table; with true it takes the long-term UT1. Release the provider with
/// sidereon_eop_polar_motion_provider_free.
///
/// Safety: samples points to count entries; tables is NULL or a live handle, copied;
/// out_provider points to storage for a SidereonEopPolarMotionProvider*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_eop_polar_motion_provider_new(
    samples: *const SidereonPolarMotionSample,
    count: usize,
    tables: *const SidereonTimeTables,
    permissive_ut1: bool,
    out_provider: *mut *mut SidereonEopPolarMotionProvider,
) -> SidereonStatus {
    const OP: &str = "sidereon_eop_polar_motion_provider_new";
    clear_outputs!([out_provider], [samples => count, tables]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_provider, OP, "out_provider"));
        let samples = c_try!(require_slice(samples, count, OP, "samples"));
        let map = |error| map_frame_transform_error(OP, error);
        let samples = c_try!(samples
            .iter()
            .map(|sample| {
                PolarMotionSample::from_radians(
                    sample.epoch_tdb_seconds,
                    sample.xp_rad,
                    sample.yp_rad,
                )
            })
            .collect::<Result<Vec<_>, _>>()
            .map_err(map));
        let mut inner =
            c_try!(PolarMotionSeriesEarthOrientationProvider::new(samples).map_err(map));
        if let Some(tables) = tables.as_ref() {
            inner = c_try!(inner
                .with_time_tables(tables.leap_seconds.clone(), tables.ut1.clone())
                .map_err(map));
        }
        let inner = inner.with_validity(ut1_mode(permissive_ut1));
        write_boxed_handle(out, SidereonEopPolarMotionProvider { inner });
        SidereonStatus::Ok
    })
}

/// Pole coordinates of a polar motion provider at TDB seconds since J2000, interpolated
/// linearly between its samples.
///
/// Safety: provider is a live handle; out points to a SidereonPolarMotionSample.
#[no_mangle]
pub unsafe extern "C" fn sidereon_eop_polar_motion_provider_polar_motion_at_tdb_seconds(
    provider: *const SidereonEopPolarMotionProvider,
    epoch_tdb_seconds: f64,
    out: *mut SidereonPolarMotionSample,
) -> SidereonStatus {
    const OP: &str = "sidereon_eop_polar_motion_provider_polar_motion_at_tdb_seconds";
    clear_outputs!([out], [provider]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        let provider = c_try!(require_ref(provider, OP, "provider"));
        let pole = c_try!(provider
            .inner
            .polar_motion_at_tdb_seconds(epoch_tdb_seconds)
            .map_err(|error| map_frame_transform_error(OP, error)));
        *out = SidereonPolarMotionSample {
            epoch_tdb_seconds,
            xp_rad: pole.xp_rad,
            yp_rad: pole.yp_rad,
        };
        SidereonStatus::Ok
    })
}

/// Build an IERS 2010 provider as sidereon_iers2010_earth_orientation_provider_new with the
/// leap seconds of time tables. The UT1 entries of the tables are not used: UT1 comes from
/// the samples.
///
/// Safety: samples points to count entries; tables is a live handle, copied; out_provider
/// points to storage for the handle.
#[no_mangle]
pub unsafe extern "C" fn sidereon_iers2010_earth_orientation_provider_new_with_tables(
    samples: *const SidereonIers2010EopSample,
    count: usize,
    tables: *const SidereonTimeTables,
    out_provider: *mut *mut SidereonIers2010EarthOrientationProvider,
) -> SidereonStatus {
    const OP: &str = "sidereon_iers2010_earth_orientation_provider_new_with_tables";
    clear_outputs!([out_provider], [samples => count, tables]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_provider, OP, "out_provider"));
        let samples = c_try!(require_slice(samples, count, OP, "samples"));
        let tables = c_try!(require_ref(tables, OP, "tables"));
        let inner = c_try!(Iers2010EarthOrientationProvider::new_with_leap_seconds(
            samples.iter().copied().map(Into::into).collect(),
            tables.leap_seconds.clone(),
        )
        .map_err(|error| map_frame_transform_error(OP, error)));
        write_boxed_handle(
            out,
            SidereonIers2010EarthOrientationProvider {
                inner: Arc::new(inner),
            },
        );
        SidereonStatus::Ok
    })
}

/// Earth orientation at time scales with pole coordinates in arcseconds. With
/// permissive_ut1 false time scales whose ut1_degraded is set are refused; with true their
/// UT1 is taken. `*out_degraded`, which may be NULL, is the SidereonUt1Degradation of ts.
///
/// Safety: ts points to a SidereonTimeScales; out points to a SidereonEarthOrientation;
/// out_degraded is NULL or writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_earth_orientation_from_time_scales(
    ts: *const SidereonTimeScales,
    xp_arcsec: f64,
    yp_arcsec: f64,
    permissive_ut1: bool,
    out: *mut SidereonEarthOrientation,
    out_degraded: *mut u32,
) -> SidereonStatus {
    const OP: &str = "sidereon_earth_orientation_from_time_scales";
    clear_outputs!([out, out_degraded], [ts]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        let map = |error| map_frame_transform_error(OP, error);
        let ts = c_try!(c_try!(require_ref(ts, OP, "ts")).to_core(OP));
        let pole = c_try!(ft::PolarMotion::from_arcseconds(xp_arcsec, yp_arcsec).map_err(map));
        let found = c_try!(EarthOrientation::from_time_scales_with_validity(
            &ts,
            pole,
            ut1_mode(permissive_ut1)
        )
        .map_err(map));
        *out = orientation_to_c(&found.value);
        write_degraded(out_degraded, found.degraded);
        SidereonStatus::Ok
    })
}

type ConvertState =
    fn(&EarthOrientation, [f64; 3], [f64; 3]) -> Result<([f64; 3], [f64; 3]), FrameTransformError>;

type StateIn = (*const f64, *const f64);
type StateOut = (*mut f64, *mut f64);

unsafe fn convert_state(
    fn_name: &str,
    (position, velocity): StateIn,
    (out_position, out_velocity): StateOut,
    convert: ConvertState,
    orientation: impl FnOnce() -> Result<EarthOrientation, SidereonStatus>,
) -> SidereonStatus {
    engine_error_operation_boundary(fn_name, SidereonStatus::Panic, || {
        let out_position = c_try!(require_out_f64_array::<3>(
            out_position,
            fn_name,
            "out_position_km"
        ));
        let out_velocity = c_try!(require_out_f64_array::<3>(
            out_velocity,
            fn_name,
            "out_velocity_km_s"
        ));
        let position = c_try!(read_vec3(fn_name, "position_km", position));
        let velocity = c_try!(read_vec3(fn_name, "velocity_km_s", velocity));
        let orientation = c_try!(orientation());
        let (position, velocity) = c_try!(convert(&orientation, position, velocity)
            .map_err(|error| map_frame_transform_error(fn_name, error)));
        *out_position = position;
        *out_velocity = velocity;
        SidereonStatus::Ok
    })
}

unsafe fn orientation_of(
    fn_name: &str,
    ts: *const SidereonTimeScales,
    pole_arcsec: [f64; 2],
) -> Result<EarthOrientation, SidereonStatus> {
    let map = |error| map_frame_transform_error(fn_name, error);
    let ts = require_ref(ts, fn_name, "ts")?.to_core(fn_name)?;
    let pole = ft::PolarMotion::from_arcseconds(pole_arcsec[0], pole_arcsec[1]).map_err(map)?;
    EarthOrientation::from_time_scales_with_polar_motion(&ts, pole).map_err(map)
}

/// Convert a state from ITRF to GCRF, km and km/s, at time scales with pole coordinates in
/// arcseconds. The velocity contains the rotation of the Earth.
///
/// Safety: ts points to a SidereonTimeScales; every vector points to three doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_earth_orientation_itrf_to_gcrf_state_km(
    ts: *const SidereonTimeScales,
    xp_arcsec: f64,
    yp_arcsec: f64,
    position_km: *const f64,
    velocity_km_s: *const f64,
    out_position_km: *mut f64,
    out_velocity_km_s: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_earth_orientation_itrf_to_gcrf_state_km";
    clear_outputs!(
        [out_position_km => 3, out_velocity_km_s => 3],
        [ts, position_km => 3, velocity_km_s => 3]
    );
    convert_state(
        OP,
        (position_km, velocity_km_s),
        (out_position_km, out_velocity_km_s),
        EarthOrientation::itrf_to_gcrf_state_km,
        || orientation_of(OP, ts, [xp_arcsec, yp_arcsec]),
    )
}

/// Convert a state from GCRF to ITRF, km and km/s, at time scales with pole coordinates in
/// arcseconds. The velocity is relative to the rotating Earth.
///
/// Safety: ts points to a SidereonTimeScales; every vector points to three doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_earth_orientation_gcrf_to_itrf_state_km(
    ts: *const SidereonTimeScales,
    xp_arcsec: f64,
    yp_arcsec: f64,
    position_km: *const f64,
    velocity_km_s: *const f64,
    out_position_km: *mut f64,
    out_velocity_km_s: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_earth_orientation_gcrf_to_itrf_state_km";
    clear_outputs!(
        [out_position_km => 3, out_velocity_km_s => 3],
        [ts, position_km => 3, velocity_km_s => 3]
    );
    convert_state(
        OP,
        (position_km, velocity_km_s),
        (out_position_km, out_velocity_km_s),
        EarthOrientation::gcrf_to_itrf_state_km,
        || orientation_of(OP, ts, [xp_arcsec, yp_arcsec]),
    )
}

unsafe fn provider_orientation(
    fn_name: &str,
    provider: *const SidereonIers2010EarthOrientationProvider,
    epoch_tdb_seconds: f64,
) -> Result<EarthOrientation, SidereonStatus> {
    require_ref(provider, fn_name, "provider")?
        .inner
        .orientation_at_tdb_seconds(epoch_tdb_seconds)
        .map_err(|error| map_frame_transform_error(fn_name, error))
}

/// Convert a state from ITRF to GCRF, km and km/s, with an IERS 2010 provider at TDB seconds
/// since J2000.
///
/// Safety: provider is a live handle; every vector points to three doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_iers2010_earth_orientation_provider_itrf_to_gcrf_state_km_at_tdb_seconds(
    provider: *const SidereonIers2010EarthOrientationProvider,
    epoch_tdb_seconds: f64,
    position_km: *const f64,
    velocity_km_s: *const f64,
    out_position_km: *mut f64,
    out_velocity_km_s: *mut f64,
) -> SidereonStatus {
    const OP: &str =
        "sidereon_iers2010_earth_orientation_provider_itrf_to_gcrf_state_km_at_tdb_seconds";
    clear_outputs!(
        [out_position_km => 3, out_velocity_km_s => 3],
        [provider, position_km => 3, velocity_km_s => 3]
    );
    convert_state(
        OP,
        (position_km, velocity_km_s),
        (out_position_km, out_velocity_km_s),
        EarthOrientation::itrf_to_gcrf_state_km,
        || provider_orientation(OP, provider, epoch_tdb_seconds),
    )
}

/// Convert a state from GCRF to ITRF, km and km/s, with an IERS 2010 provider at TDB seconds
/// since J2000.
///
/// Safety: provider is a live handle; every vector points to three doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_iers2010_earth_orientation_provider_gcrf_to_itrf_state_km_at_tdb_seconds(
    provider: *const SidereonIers2010EarthOrientationProvider,
    epoch_tdb_seconds: f64,
    position_km: *const f64,
    velocity_km_s: *const f64,
    out_position_km: *mut f64,
    out_velocity_km_s: *mut f64,
) -> SidereonStatus {
    const OP: &str =
        "sidereon_iers2010_earth_orientation_provider_gcrf_to_itrf_state_km_at_tdb_seconds";
    clear_outputs!(
        [out_position_km => 3, out_velocity_km_s => 3],
        [provider, position_km => 3, velocity_km_s => 3]
    );
    convert_state(
        OP,
        (position_km, velocity_km_s),
        (out_position_km, out_velocity_km_s),
        EarthOrientation::gcrf_to_itrf_state_km,
        || provider_orientation(OP, provider, epoch_tdb_seconds),
    )
}

/// Evaluate IGS Earth rotation parameters at an instant of any time scale. NULL options are
/// those of sidereon_igs_erp_evaluate_at_utc_mjd.
///
/// Safety: erp is a live handle; instant points to a SidereonClockEpoch; options is NULL or
/// points to its structure; out points to a SidereonIgsErpValue.
#[no_mangle]
pub unsafe extern "C" fn sidereon_igs_erp_evaluate(
    erp: *const SidereonIgsErp,
    instant: *const SidereonClockEpoch,
    options: *const SidereonIgsErpEvalOptionsV1,
    out: *mut SidereonIgsErpValue,
) -> SidereonStatus {
    const OP: &str = "sidereon_igs_erp_evaluate";
    clear_outputs!([out], [erp, instant, options]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        let erp = c_try!(require_ref(erp, OP, "erp"));
        let instant = c_try!(require_ref(instant, OP, "instant"));
        let instant = c_try!(clock_epoch_from_c(OP, "instant", instant));
        let options = c_try!(erp_options_from_c(OP, options));
        let value = c_try!(erp
            .inner
            .evaluate_with_options(instant, options)
            .map_err(|error| map_igs_erp_error(OP, &error)));
        *out = erp_value_to_c(&value);
        SidereonStatus::Ok
    })
}

/// State whether the UT1 or the length of day of a file has the zonal tides removed.
///
/// Safety: erp is a live handle; out points to a bool.
#[no_mangle]
pub unsafe extern "C" fn sidereon_igs_erp_has_zonal_tides_removed(
    erp: *const SidereonIgsErp,
    out: *mut bool,
) -> SidereonStatus {
    const OP: &str = "sidereon_igs_erp_has_zonal_tides_removed";
    clear_outputs!([out], [erp]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        *out = c_try!(require_ref(erp, OP, "erp"))
            .inner
            .has_zonal_tides_removed();
        SidereonStatus::Ok
    })
}

/// Make a copy of a file with the zonal tides of the IERS Conventions 2010 restored in UT1
/// and the length of day. A file without removed tides is copied as it is. Release the copy
/// with sidereon_igs_erp_free.
///
/// Safety: erp is a live handle; out_erp points to storage for a SidereonIgsErp*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_igs_erp_restore_zonal_tides(
    erp: *const SidereonIgsErp,
    out_erp: *mut *mut SidereonIgsErp,
) -> SidereonStatus {
    const OP: &str = "sidereon_igs_erp_restore_zonal_tides";
    clear_outputs!([out_erp], [erp]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_erp, OP, "out_erp"));
        let erp = c_try!(require_ref(erp, OP, "erp"));
        let inner = c_try!(erp
            .inner
            .restore_zonal_tides()
            .map_err(|error| map_igs_erp_error(OP, &error)));
        write_boxed_handle(out, SidereonIgsErp { inner });
        SidereonStatus::Ok
    })
}

/// Copy the pole coordinates of an IGS file. Variable-length output contract.
///
/// Safety: erp is a live handle; out points to len entries or is NULL when len is 0;
/// out_written and out_required point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_igs_erp_polar_motion_samples(
    erp: *const SidereonIgsErp,
    out: *mut SidereonPolarMotionSample,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_igs_erp_polar_motion_samples";
    clear_outputs!([out_written, out_required; out => len], [erp]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let erp = c_try!(require_ref(erp, OP, "erp"));
        let samples = c_try!(erp
            .inner
            .to_polar_motion_samples()
            .map_err(|error| map_igs_erp_error(OP, &error)));
        let rows: Vec<_> = samples.iter().map(polar_motion_to_c).collect();
        write_list(OP, &rows, out, len, out_written, out_required)
    })
}

/// Copy the daily samples of an IGS file for an IERS 2010 provider.
/// restore_zonal_tides and missing_celestial_pole are those of
/// sidereon_igs_erp_to_iers2010_provider_with_policy; a pole offset that the file leaves out
/// is NaN when it is kept. Variable-length output contract.
///
/// Safety: erp is a live handle; out points to len entries or is NULL when len is 0;
/// out_written and out_required point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_igs_erp_iers2010_samples(
    erp: *const SidereonIgsErp,
    restore_zonal_tides: u8,
    missing_celestial_pole: u32,
    out: *mut SidereonIers2010EopSample,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_igs_erp_iers2010_samples";
    clear_outputs!([out_written, out_required; out => len], [erp]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let erp = c_try!(require_ref(erp, OP, "erp"));
        let tides = c_try!(erp_tide_policy(OP, restore_zonal_tides));
        let missing = c_try!(missing_field_policy_from_c(
            OP,
            "missing_celestial_pole",
            missing_celestial_pole
        ));
        let samples = c_try!(erp
            .inner
            .to_iers2010_eop_samples_with_policy(tides, missing)
            .map_err(|error| map_igs_erp_error(OP, &error)));
        let rows: Vec<_> = samples.iter().map(iers2010_sample_to_c).collect();
        write_list(OP, &rows, out, len, out_written, out_required)
    })
}

/// Effect of the zonal tides on the rotation of the Earth.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SidereonZonalTideCorrection {
    /// Part of UT1, seconds.
    pub dut1_s: f64,
    /// Part of the length of day, seconds per day.
    pub dlod_s_d: f64,
    /// Part of the rotation rate, radians per second.
    pub domega_rad_s: f64,
}

unsafe fn zonal_tide(
    fn_name: &str,
    centuries_tt: f64,
    out: *mut SidereonZonalTideCorrection,
    correction: fn(f64) -> Result<ZonalTideCorrection, ErpError>,
) -> SidereonStatus {
    clear_outputs!([out], []);
    engine_error_operation_boundary(fn_name, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, fn_name, "out"));
        let found =
            c_try!(correction(centuries_tt).map_err(|error| map_igs_erp_error(fn_name, &error)));
        *out = SidereonZonalTideCorrection {
            dut1_s: found.dut1_s,
            dlod_s_d: found.dlod_s_d,
            domega_rad_s: found.domega_rad_s,
        };
        SidereonStatus::Ok
    })
}

/// Zonal tides with periods up to 35 days, UT1 minus UT1R, at TT Julian centuries since
/// J2000.
///
/// Safety: out points to a SidereonZonalTideCorrection.
#[no_mangle]
pub unsafe extern "C" fn sidereon_zonal_tide_ut1r_correction(
    centuries_tt: f64,
    out: *mut SidereonZonalTideCorrection,
) -> SidereonStatus {
    zonal_tide(
        "sidereon_zonal_tide_ut1r_correction",
        centuries_tt,
        out,
        zonal_tide_ut1r_correction,
    )
}

/// Zonal tides of all periods, UT1 minus UT1S, at TT Julian centuries since J2000.
///
/// Safety: out points to a SidereonZonalTideCorrection.
#[no_mangle]
pub unsafe extern "C" fn sidereon_zonal_tide_ut1s_correction(
    centuries_tt: f64,
    out: *mut SidereonZonalTideCorrection,
) -> SidereonStatus {
    zonal_tide(
        "sidereon_zonal_tide_ut1s_correction",
        centuries_tt,
        out,
        zonal_tide_ut1s_correction,
    )
}

/// Fundamental arguments of the Sun and the Moon at TT Julian centuries since J2000: l, l',
/// F, D and Omega, radians.
///
/// Safety: out_arguments_rad points to five doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_lunisolar_fundamental_arguments(
    centuries_tt: f64,
    out_arguments_rad: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_lunisolar_fundamental_arguments";
    clear_outputs!([out_arguments_rad => 5], []);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out_f64_array::<5>(
            out_arguments_rad,
            OP,
            "out_arguments_rad"
        ));
        *out = c_try!(lunisolar_fundamental_arguments(centuries_tt)
            .map_err(|error| map_igs_erp_error(OP, &error)));
        SidereonStatus::Ok
    })
}
