//! Samples of Earth orientation and their providers, states, and the zonal tides.

use super::*;
use crate::eop::*;
use crate::frame_catalog::*;
use crate::iers2010::*;
use crate::igs_erp::*;
use crate::orientation_series::*;
use crate::source_positioning_tests::last_message;
use crate::time_convert::*;
use crate::time_tables::*;
use std::mem::MaybeUninit;

const C04: &[u8] = include_bytes!("../tests/fixtures/eop/eopc04_20_excerpt.txt");
const FINALS: &[u8] = include_bytes!("../tests/fixtures/eop/finals2000A_daily_excerpt.txt");
const LEAPS: &[u8] = include_bytes!("../tests/fixtures/eop/iers_leap-seconds.list");
const TAI_UTC: &[u8] = include_bytes!("../tests/fixtures/eop/tai-utc.dat");
const ERP: &[u8] =
    include_bytes!("../tests/fixtures/igs_erp/IGS0OPSFIN_20240350000_07D_01D_ERP.ERP");
const REGULARIZED: &[u8] = include_bytes!("../tests/fixtures/igs_erp/made_up_ut1r_lodr_1000.erp");

fn ok(status: SidereonStatus) {
    assert_eq!(status, SidereonStatus::Ok, "{}", last_message());
}

fn filled<T>(call: impl FnOnce(*mut T) -> SidereonStatus) -> T {
    let mut out = MaybeUninit::<T>::zeroed();
    ok(call(out.as_mut_ptr()));
    unsafe { out.assume_init() }
}

fn list<T: Copy>(
    mut call: impl FnMut(*mut T, usize, *mut usize, *mut usize) -> SidereonStatus,
) -> Vec<T> {
    let (mut written, mut required) = (9, 9);
    ok(call(ptr::null_mut(), 0, &mut written, &mut required));
    let mut rows = Vec::<T>::with_capacity(required);
    ok(call(
        rows.as_mut_ptr(),
        required,
        &mut written,
        &mut required,
    ));
    unsafe { rows.set_len(written) };
    rows
}

fn eop(bytes: &[u8], format: SidereonEopFileFormat) -> *mut SidereonEopFile {
    filled(|out| unsafe {
        sidereon_eop_file_parse(bytes.as_ptr(), bytes.len(), format as u32, out)
    })
}

fn erp(bytes: &[u8]) -> *mut SidereonIgsErp {
    filled(|out| unsafe { sidereon_igs_erp_parse(bytes.as_ptr(), bytes.len(), out) })
}

fn matrix_bits(orientation: &SidereonEarthOrientation) -> [[u64; 3]; 3] {
    orientation
        .gcrf_to_itrf_matrix
        .map(|row| row.map(f64::to_bits))
}

#[test]
fn a_leap_second_file_states_its_expiry() {
    unsafe {
        let file = eop(LEAPS, SidereonEopFileFormat::LeapSecondsList);
        let state = |file, mjd| {
            let (mut expires, mut days) = (9, 9);
            let expiration = filled(|out| {
                sidereon_eop_leap_second_expiration(file, mjd, out, &mut expires, &mut days)
            });
            (expiration, expires, days)
        };
        let (expiration, expires, days) = state(file, 58_000);
        assert_eq!((expiration, days), (SidereonLeapSecondExpiration::Valid, 0));
        assert_eq!(
            state(file, expires),
            (SidereonLeapSecondExpiration::Valid, expires, 0)
        );
        assert_eq!(
            state(file, expires + 5),
            (SidereonLeapSecondExpiration::Expired, expires, 5)
        );
        sidereon_eop_file_free(file);
        let file = eop(TAI_UTC, SidereonEopFileFormat::TaiUtcDat);
        assert_eq!(
            state(file, 58_000),
            (SidereonLeapSecondExpiration::Unspecified, 0, 0)
        );
        sidereon_eop_file_free(file);
        let file = eop(C04, SidereonEopFileFormat::Eop20C04);
        let mut refused = SidereonLeapSecondExpiration::Expired;
        assert_eq!(
            sidereon_eop_leap_second_expiration(
                file,
                58_000,
                &mut refused,
                ptr::null_mut(),
                ptr::null_mut()
            ),
            SidereonStatus::InvalidArgument
        );
        sidereon_eop_file_free(file);
    }
}

#[test]
fn the_samples_of_a_file_make_its_providers() {
    for (bytes, format) in [
        (C04, SidereonEopFileFormat::Eop20C04),
        (FINALS, SidereonEopFileFormat::Finals2000a),
    ] {
        let file = eop(bytes, format);
        unsafe {
            let ut1: Vec<SidereonUt1Entry> = list(|out, len, written, required| {
                sidereon_eop_ut1_entries(file, ptr::null(), out, len, written, required)
            });
            let poles = list(|out, len, written, required| {
                sidereon_eop_polar_motion_samples(
                    file,
                    ptr::null(),
                    ptr::null(),
                    out,
                    len,
                    written,
                    required,
                )
            });
            let days = list(|out, len, written, required| {
                sidereon_eop_iers2010_samples(file, ptr::null(), out, len, written, required)
            });
            assert!(ut1.len() > 1 && poles.len() > 1 && days.len() > 1);
            assert_eq!(ut1[0].ut1_minus_utc_s, days[0].ut1_minus_utc_s);

            let tables =
                filled(|out| sidereon_time_tables_from_eop(file, ptr::null(), ptr::null(), out));
            let made = filled(|out| {
                sidereon_eop_polar_motion_provider_new(
                    poles.as_ptr(),
                    poles.len(),
                    tables,
                    false,
                    out,
                )
            });
            let of_file = filled(|out| {
                sidereon_eop_to_polar_motion_provider(file, ptr::null(), ptr::null(), out)
            });
            let middle = 0.5 * (poles[0].epoch_tdb_seconds + poles[1].epoch_tdb_seconds);
            let [a, b] = [made, of_file].map(|provider: *mut SidereonEopPolarMotionProvider| {
                filled(|out| {
                    sidereon_eop_polar_motion_provider_orientation_at_tdb_seconds(
                        provider, middle, out,
                    )
                })
            });
            assert_eq!(matrix_bits(&a), matrix_bits(&b));
            let pole = filled(|out| {
                sidereon_eop_polar_motion_provider_polar_motion_at_tdb_seconds(made, middle, out)
            });
            assert!((pole.xp_rad - 0.5 * (poles[0].xp_rad + poles[1].xp_rad)).abs() < 1.0e-18);
            assert_eq!([pole.xp_rad, pole.yp_rad], a.polar_motion_rad);
            sidereon_eop_polar_motion_provider_free(made);
            sidereon_eop_polar_motion_provider_free(of_file);

            let mut one = ptr::null_mut();
            assert_eq!(
                sidereon_eop_polar_motion_provider_new(
                    poles.as_ptr(),
                    1,
                    ptr::null(),
                    false,
                    &mut one
                ),
                SidereonStatus::InvalidArgument
            );
            assert!(one.is_null());

            let made = filled(|out| {
                sidereon_iers2010_earth_orientation_provider_new_with_tables(
                    days.as_ptr(),
                    days.len(),
                    tables,
                    out,
                )
            });
            let of_file = filled(|out| {
                sidereon_eop_to_iers2010_provider(file, ptr::null(), ptr::null(), out)
            });
            assert!(filled(|out| {
                sidereon_iers2010_earth_orientation_provider_equal(made, of_file, out)
            }));
            sidereon_iers2010_earth_orientation_provider_free(made);
            sidereon_iers2010_earth_orientation_provider_free(of_file);
            sidereon_time_tables_free(tables);
            sidereon_eop_file_free(file);
        }
    }
}

#[test]
fn states_keep_the_rotation_of_the_earth() {
    let ts = filled(|out| unsafe { sidereon_timescales_from_utc_unix_seconds(1_795_003_200, out) });
    let state = [4_000.0, -2_500.0, 4_400.0, 0.0, 0.0, 0.0];
    let split = |values: &[f64; 6]| unsafe { (values.as_ptr(), values.as_ptr().add(3)) };
    unsafe {
        let mut degraded = 9;
        let orientation = filled(|out| {
            sidereon_earth_orientation_from_time_scales(&ts, 0.1, 0.3, false, out, &mut degraded)
        });
        assert_eq!(degraded, 0);
        let (mut inertial, mut back) = ([0.0; 6], [0.0; 6]);
        let (position, velocity) = split(&state);
        ok(sidereon_earth_orientation_itrf_to_gcrf_state_km(
            &ts,
            0.1,
            0.3,
            position,
            velocity,
            inertial.as_mut_ptr(),
            inertial.as_mut_ptr().add(3),
        ));
        for (found, row) in inertial.iter().zip(&orientation.itrf_to_gcrf_matrix) {
            let expected: f64 = row.iter().zip(&state).map(|(a, b)| a * b).sum();
            assert!((found - expected).abs() < 1.0e-9);
        }
        // A point at rest on the ground moves with 7.292e-5 rad/s about the axis.
        let speed = inertial[3..].iter().map(|v| v * v).sum::<f64>().sqrt();
        let radius = state[0].hypot(state[1]);
        assert!(
            (speed / (7.292_115e-5 * radius) - 1.0).abs() < 1.0e-4,
            "{speed}"
        );
        let (position, velocity) = split(&inertial);
        ok(sidereon_earth_orientation_gcrf_to_itrf_state_km(
            &ts,
            0.1,
            0.3,
            position,
            velocity,
            back.as_mut_ptr(),
            back.as_mut_ptr().add(3),
        ));
        for (found, expected) in back.iter().zip(state) {
            assert!((found - expected).abs() < 1.0e-9);
        }

        let file = eop(C04, SidereonEopFileFormat::Eop20C04);
        let provider =
            filled(|out| sidereon_eop_to_iers2010_provider(file, ptr::null(), ptr::null(), out));
        let et = list(|out, len, written, required| {
            sidereon_eop_polar_motion_samples(
                file,
                ptr::null(),
                ptr::null(),
                out,
                len,
                written,
                required,
            )
        });
        let et = et[et.len() / 2].epoch_tdb_seconds;
        let (position, velocity) = split(&state);
        ok(
            sidereon_iers2010_earth_orientation_provider_itrf_to_gcrf_state_km_at_tdb_seconds(
                provider,
                et,
                position,
                velocity,
                inertial.as_mut_ptr(),
                inertial.as_mut_ptr().add(3),
            ),
        );
        let speed = inertial[3..].iter().map(|v| v * v).sum::<f64>().sqrt();
        assert!(
            (speed / (7.292_115e-5 * radius) - 1.0).abs() < 1.0e-4,
            "{speed}"
        );
        let (position, velocity) = split(&inertial);
        ok(
            sidereon_iers2010_earth_orientation_provider_gcrf_to_itrf_state_km_at_tdb_seconds(
                provider,
                et,
                position,
                velocity,
                back.as_mut_ptr(),
                back.as_mut_ptr().add(3),
            ),
        );
        for (found, expected) in back.iter().zip(state) {
            assert!((found - expected).abs() < 1.0e-9);
        }
        sidereon_iers2010_earth_orientation_provider_free(provider);
        sidereon_eop_file_free(file);
    }
}

#[test]
fn an_igs_file_is_read_at_instants_and_as_samples() {
    let file = erp(ERP);
    unsafe {
        // 2024-02-05 12:00 UTC, a record of the file, in two time scales.
        let seconds = 1_707_134_400;
        let mjd = 60_345.5;
        let expected =
            filled(|out| sidereon_igs_erp_evaluate_at_utc_mjd(file, mjd, ptr::null(), out));
        for scale in [SidereonTimeScale::Utc, SidereonTimeScale::Gpst] {
            let instant =
                filled(|out| sidereon_instant_from_utc_unix_seconds(scale as u32, seconds, out));
            let found = filled(|out| sidereon_igs_erp_evaluate(file, &instant, ptr::null(), out));
            assert!((found.mjd_utc - mjd).abs() < 1.0e-9);
            assert!((found.xp_rad - expected.xp_rad).abs() < 1.0e-15);
            assert!((found.ut1_minus_utc_s - expected.ut1_minus_utc_s).abs() < 1.0e-9);
        }
        let poles = list(|out, len, written, required| {
            sidereon_igs_erp_polar_motion_samples(file, out, len, written, required)
        });
        assert!(poles.iter().any(|sample| sample.xp_rad == expected.xp_rad));
        assert!(!filled(|out| sidereon_igs_erp_has_zonal_tides_removed(
            file, out
        )));
        sidereon_igs_erp_free(file);
    }
}

#[test]
fn the_zonal_tides_of_a_file_are_restored() {
    let removed = erp(REGULARIZED);
    unsafe {
        assert!(filled(|out| sidereon_igs_erp_has_zonal_tides_removed(
            removed, out
        )));
        let restored = filled(|out| sidereon_igs_erp_restore_zonal_tides(removed, out));
        assert!(!filled(|out| sidereon_igs_erp_has_zonal_tides_removed(
            restored, out
        )));
        let keep = SidereonEopMissingFieldPolicy::Keep as u32;
        let (mut written, mut required) = (9, 9);
        assert_eq!(
            sidereon_igs_erp_iers2010_samples(
                removed,
                0,
                keep,
                ptr::null_mut(),
                0,
                &mut written,
                &mut required
            ),
            SidereonStatus::InvalidArgument
        );
        let samples = |file, restore| {
            list(|out, len, written, required| {
                sidereon_igs_erp_iers2010_samples(file, restore, keep, out, len, written, required)
            })
        };
        let (a, b) = (samples(removed, 1), samples(restored, 0));
        assert_eq!(a.len(), b.len());
        for (a, b) in a.iter().zip(&b) {
            assert!((a.ut1_minus_utc_s - b.ut1_minus_utc_s).abs() < 1.0e-12);
        }

        // The restored part of the first record is the correction at its time.
        let mjd = 51_244.5;
        let plain = sidereon_core::igs_erp::IgsErpFile::parse_bytes(REGULARIZED).expect("a file");
        let value =
            filled(|out| sidereon_igs_erp_evaluate_at_utc_mjd(restored, mjd, ptr::null(), out));
        let correction = filled(|out| {
            sidereon_zonal_tide_ut1r_correction(plain.records[0].tt_julian_centuries(), out)
        });
        let part = value.ut1_minus_utc_s - plain.records[0].ut1_s;
        assert!(
            (part - correction.dut1_s).abs() < 1.0e-9,
            "{part} {correction:?}"
        );
        sidereon_igs_erp_free(removed);
        sidereon_igs_erp_free(restored);

        // IERS Conventions 2010, section 8.1: up to 2.5 ms with short periods, and up to
        // 0.8 s with all of them; the test program of RG_ZONT2 at t = 0.07995893223819302.
        let century = 0.079_958_932_238_193_02;
        let all = filled(|out| sidereon_zonal_tide_ut1s_correction(century, out));
        assert!((all.dut1_s - 7.983_287_678_576_557e-2).abs() < 1.0e-13);
        assert!((all.dlod_s_d - 5.035_331_113_978_199e-5).abs() < 1.0e-15);
        assert!((all.domega_rad_s + 4.249_711_616_463_017e-14).abs() < 1.0e-25);
        let mut arguments = [0.0; 5];
        ok(sidereon_lunisolar_fundamental_arguments(
            century,
            arguments.as_mut_ptr(),
        ));
        assert_eq!(
            arguments,
            sidereon_core::igs_erp::lunisolar_fundamental_arguments(century).unwrap()
        );
        let mut refused = MaybeUninit::uninit();
        assert_eq!(
            sidereon_zonal_tide_ut1r_correction(f64::INFINITY, refused.as_mut_ptr()),
            SidereonStatus::InvalidArgument
        );
    }
}

#[test]
fn a_transformation_has_parameters_at_a_year() {
    let (from, to) = (
        SidereonTerrestrialFrame::Itrf2020 as u32,
        SidereonTerrestrialFrame::Itrf2014 as u32,
    );
    unsafe {
        let entry = filled(|out| sidereon_frame_catalog_entry(from, to, out));
        let at = |year| filled(|out| sidereon_frame_catalog_parameters_at(from, to, year, out));
        let reference = at(entry.reference_epoch_year);
        assert_eq!(reference.translation_mm, entry.parameters.translation_mm);
        let later = at(entry.reference_epoch_year + 10.0);
        for axis in 0..3 {
            let expected = entry.parameters.translation_mm[axis]
                + 10.0 * entry.rates.translation_mm_per_year[axis];
            assert!((later.translation_mm[axis] - expected).abs() < 1.0e-12);
        }
        let mut refused = MaybeUninit::uninit();
        assert_eq!(
            sidereon_frame_catalog_parameters_at(from, from, 2_020.0, refused.as_mut_ptr()),
            SidereonStatus::InvalidArgument
        );
        assert_eq!(
            sidereon_frame_catalog_parameters_at(from, to, f64::NAN, refused.as_mut_ptr()),
            SidereonStatus::InvalidArgument
        );
    }
}
