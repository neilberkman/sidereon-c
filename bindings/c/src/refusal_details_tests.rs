//! What a refused call tells: the status of the UT1 coverage, the epoch and the argument
//! in the message, and nothing in the outputs beside a list that has no room.

use super::*;
use crate::almanac::*;
use crate::ephemeris_source::*;
use crate::estimation::*;
use crate::ionex::SidereonNequickGArithmetic;
use crate::orbit::*;
use crate::positioning_source::*;
use crate::rtcm::*;
use crate::sbas_source_ionosphere_tests::{filled, Scene};
use crate::signal::*;
use crate::solve::*;
use crate::solve_defaults::*;
use crate::source_positioning_tests::last_message;
use crate::spp::*;
use crate::static_positioning::*;
use crate::tle::*;
use std::ffi::c_void;
use std::mem::MaybeUninit;

const EXACT: u32 = SidereonNequickGArithmetic::Exact as u32;

#[track_caller]
fn refused(status: SidereonStatus, text: &str) {
    assert_eq!(
        status,
        SidereonStatus::InvalidArgument,
        "{}",
        last_message()
    );
    assert!(last_message().contains(text), "{}", last_message());
}

/// Ground tracks and look angles after the UT1 table have the status of the coverage, for
/// one satellite and for several.
#[test]
fn tracks_after_the_ut1_table_have_the_status_of_the_coverage() {
    let line1 = c"1 25544U 98067A   50001.00000000  .00001614  00000-0  31745-4 0  9991";
    let line2 = c"2 25544  51.6414 295.8524 0003435 262.6267 204.2868 15.54005638121106";
    let opsmode = SidereonTleOpsMode::Improved as u32;
    // 2050-01-01 01:00:00.
    let epochs = [2_524_611_600_000_000_i64];
    let station = SidereonGroundStation {
        latitude_deg: 50.0,
        longitude_deg: 14.0,
        altitude_m: 200.0,
    };
    let outside = SidereonStatus::Ut1OutsideCoverage;
    unsafe {
        let tle: *mut SidereonTle = filled(|out| {
            sidereon_tle_load_with_policy(
                line1.as_ptr(),
                line2.as_ptr(),
                opsmode,
                SidereonTlePolicy::Lenient as u32,
                out,
            )
        });
        let mut track = ptr::null_mut();
        assert_eq!(
            sidereon_tle_ground_track(tle, epochs.as_ptr(), 1, &mut track),
            outside
        );
        assert!(track.is_null());
        let mut looks = ptr::null_mut();
        assert_eq!(
            sidereon_tle_look_angles(tle, &station, epochs.as_ptr(), 1, &mut looks),
            outside
        );
        assert!(looks.is_null());
        sidereon_tle_free(tle);
    }
    // A Doppler shift with time scales outside the table.
    let time: SidereonTimeScales = filled(|out| unsafe {
        crate::time_convert::sidereon_timescales_from_utc_unix_microseconds(epochs[0], out)
    });
    let mut shift = MaybeUninit::uninit();
    let status = unsafe {
        crate::doppler::sidereon_doppler_shift(
            [7_000.0, 0.0, 0.0].as_ptr(),
            [0.0, 7.5, 0.0].as_ptr(),
            50.0,
            14.0,
            0.2,
            &time,
            1.0e9,
            shift.as_mut_ptr(),
        )
    };
    assert_eq!(status, outside, "{}", last_message());
}

/// A refusal of one epoch of several names it, counted from 0.
#[test]
fn a_refused_epoch_is_named() {
    let scene = Scene::new();
    let source = scene.uncorrected();
    let good = scene.unstated(0);
    let mut policy = good.base.policy;
    policy.coarse_search_enabled = true;
    policy.coarse_search_seeds = 4;
    let mut other_policy = scene.unstated(1);
    other_policy.base.policy = policy;
    policy.coarse_search_seeds = 5;
    let mut no_model = scene.unstated(1);
    no_model.models.troposphere_model = 99;
    let mut no_rows = scene.unstated(1);
    no_rows.base.base.observations = ptr::null();
    let batch = "sidereon_solve_spp_batch_with_source epoch 1: ";
    unsafe {
        for row in [other_policy, no_model, no_rows] {
            let rows = [good, row];
            let mut out = ptr::null_mut();
            let status = sidereon_solve_spp_batch_with_source(
                &source,
                rows.as_ptr(),
                2,
                false,
                &policy,
                EXACT,
                false,
                &mut out,
            );
            assert_ne!(status, SidereonStatus::Ok);
            assert!(last_message().starts_with(batch), "{}", last_message());
            assert!(out.is_null());
        }
        for row in [no_model, no_rows] {
            let epochs = [good, row].map(|inputs| {
                let mut epoch: SidereonStaticPositionEpochV3 =
                    filled(|out| sidereon_static_position_epoch_v3_init(out));
                epoch.inputs = inputs;
                epoch
            });
            let mut kind = SidereonStaticPositionErrorKind::None;
            let mut out = ptr::null_mut();
            let status = sidereon_solve_static_position_with_source(
                &source,
                epochs.as_ptr(),
                2,
                ptr::null(),
                EXACT,
                crate::trls::sidereon_trust_region_subproblem_default() as u32,
                &mut kind,
                &mut out,
            );
            assert_ne!(status, SidereonStatus::Ok);
            assert!(
                last_message().starts_with("sidereon_solve_static_position_with_source epoch 1: "),
                "{}",
                last_message()
            );
            assert!(out.is_null());
        }

        // The fallback solve names itself and which of its inputs it means.
        let mut options: SidereonFallbackOptions =
            filled(|out| sidereon_fallback_options_init(out));
        let solve = |inputs, options| {
            let mut out = ptr::null_mut();
            let status = sidereon_solve_with_fallback_with_source(
                ptr::null(),
                0,
                &source,
                inputs,
                options,
                &mut out,
            );
            assert_ne!(status, SidereonFallbackStatus::Ok);
            assert!(out.is_null());
            last_message()
        };
        let own = "sidereon_solve_with_fallback_with_source: null observations";
        assert_eq!(solve(&no_rows, ptr::null()), own);
        options.broadcast_inputs = &no_rows;
        assert_eq!(
            solve(&good, &options),
            "sidereon_solve_with_fallback_with_source broadcast_inputs: null observations"
        );
    }
}

/// Beside a list that is too short the other outputs are zero, and the needed length is
/// there.
#[test]
fn a_short_list_leaves_the_other_outputs_empty() {
    unsafe {
        let body = [0x41_u8, 0x20, 0x00, 0x00];
        let mut frame = [0_u8; 32];
        let (mut written, mut required) = (0, 0);
        assert_eq!(
            sidereon_rtcm_encode_frame(
                body.as_ptr(),
                body.len(),
                frame.as_mut_ptr(),
                frame.len(),
                &mut written,
                &mut required
            ),
            SidereonStatus::Ok
        );
        let mut found = [9_u8; 3];
        let mut frame_len = 9;
        refused(
            sidereon_rtcm_decode_frame(
                frame.as_ptr(),
                written,
                found.as_mut_ptr(),
                found.len(),
                &mut written,
                &mut required,
                &mut frame_len,
            ),
            "needs room for 4",
        );
        assert_eq!((written, required, frame_len), (0, 4, 0));

        let options = SidereonAcquisitionOptions {
            sample_rate_hz: 2_046_000.0,
            doppler_min_hz: -500.0,
            doppler_max_hz: 500.0,
            doppler_step_hz: 500.0,
        };
        let samples = [SidereonIqSample { i: 1.0, q: 0.5 }; 2_046];
        let mut result = MaybeUninit::<SidereonAcquisitionResult>::uninit();
        let mut bins = [9.0; 2];
        refused(
            sidereon_signal_acquire(
                samples.as_ptr(),
                samples.len(),
                1,
                &options,
                result.as_mut_ptr(),
                bins.as_mut_ptr(),
                bins.len(),
                &mut written,
                &mut required,
            ),
            "needs room for 3",
        );
        let result = result.assume_init();
        assert_eq!((written, required), (0, 3));
        assert_eq!(
            (result.peak_metric, result.grid_doppler_bin_count),
            (0.0, 0)
        );

        let mut sun = [9.0; 3];
        let mut moon = [9.0; 2];
        refused(
            sidereon_sun_moon_eci_batch(
                [1_600_000_000_000_000].as_ptr(),
                1,
                sun.as_mut_ptr(),
                3,
                moon.as_mut_ptr(),
                2,
            ),
            "out_moon_m needs room for 3",
        );
        assert_eq!(sun, [0.0; 3]);

        let elements = SidereonEquinoctialElements {
            a: 7_000.0,
            ..std::mem::zeroed()
        };
        let mut position = [9.0; 3];
        assert_eq!(
            sidereon_eq2rv(
                &elements,
                398_600.441_8,
                position.as_mut_ptr(),
                ptr::null_mut()
            ),
            SidereonStatus::NullPointer
        );
        assert_eq!(position, [0.0; 3]);
    }
}

/// The satellites of one test, by index from 1, at a fixed place.
unsafe extern "C" fn fixed_places(
    places: *mut c_void,
    sat_id: *const c_char,
    _t_j2000_s: f64,
    _t_remainder_s: f64,
    out: *mut SidereonEphemerisFunctionState,
) -> i32 {
    let places = &*places.cast::<Vec<[f64; 3]>>();
    let token = CStr::from_ptr(sat_id).to_str().unwrap();
    let index: usize = token[1..].parse().unwrap();
    if let Some(place) = places.get(index - 1) {
        (*out).has_state = true;
        (*out).position_ecef_m = *place;
        (*out).has_clock = true;
    }
    0
}

/// QZSS and NavIC satellites alone are solved with the set of their system inside of its
/// area, and refused outside of it, without a GPS set in both cases.
#[test]
fn a_regional_system_alone_takes_its_own_set() {
    use sidereon_core::{geodetic_to_itrf, Wgs84Geodetic};
    let gps = filled(|out| unsafe { sidereon_klobuchar_gps_2004_01_01(out) });
    let solve = |system: char, latitude_deg: f64, longitude_deg: f64| {
        let (lat, lon) = (latitude_deg.to_radians(), longitude_deg.to_radians());
        let receiver = geodetic_to_itrf(Wgs84Geodetic::new(lat, lon, 100.0).unwrap())
            .unwrap()
            .as_array();
        let up = [lat.cos() * lon.cos(), lat.cos() * lon.sin(), lat.sin()];
        let east = [-lon.sin(), lon.cos(), 0.0];
        let north = [-lat.sin() * lon.cos(), -lat.sin() * lon.sin(), lat.cos()];
        // Six satellites 36000 km away, spread over the sky.
        let mut places: Vec<[f64; 3]> = (0..6)
            .map(|index| {
                let azimuth = f64::from(index) * 1.05;
                let elevation = 0.6 + 0.15 * f64::from(index);
                std::array::from_fn(|axis| {
                    receiver[axis]
                        + 3.6e7
                            * (elevation.cos()
                                * (azimuth.sin() * east[axis] + azimuth.cos() * north[axis])
                                + elevation.sin() * up[axis])
                })
            })
            .collect();
        let tokens: Vec<CString> = (1..=places.len())
            .map(|index| CString::new(format!("{system}{index:02}")).unwrap())
            .collect();
        let rows: Vec<_> = places
            .iter()
            .zip(&tokens)
            .map(|(place, token)| SidereonObservation {
                sat_id: token.as_ptr(),
                pseudorange_m: (0..3)
                    .map(|axis| (place[axis] - receiver[axis]).powi(2))
                    .sum::<f64>()
                    .sqrt(),
            })
            .collect();
        let functions = SidereonEphemerisSourceFunctions {
            state: Some(fixed_places),
            user_data: ptr::from_mut(&mut places).cast(),
            clock_includes_relativity: true,
            has_time_scale: false,
            time_scale: 0,
        };
        let mut sets: SidereonBroadcastIonosphere = unsafe { std::mem::zeroed() };
        sets.qzss_wide_area = gps;
        sets.navic = gps;
        let mut source: SidereonEphemerisSourceRefV2 =
            filled(|out| unsafe { sidereon_ephemeris_source_ref_v2_functions(&functions, out) });
        source.ionosphere = &sets;
        let mut inputs: SidereonSppInputsV3 =
            filled(|out| unsafe { sidereon_spp_inputs_v3_init(out) });
        let base = &mut inputs.base.base;
        base.observations = rows.as_ptr();
        base.observation_count = rows.len();
        base.t_rx_j2000_s = 646_272_000.0;
        base.t_rx_second_of_day_s = 43_200.0;
        base.day_of_year = 177.0;
        base.initial_guess = [receiver[0] + 100.0, receiver[1] - 100.0, receiver[2], 0.0];
        let mut out = ptr::null_mut();
        let status = unsafe { sidereon_solve_spp_v3(&source.base, &inputs, &mut out) };
        if status != SidereonStatus::Ok {
            assert!(out.is_null());
            return Err(last_message());
        }
        let mut models = [SidereonSystemIonosphere {
            system: 99,
            model: 99,
        }; 2];
        let (mut written, mut required) = (0, 0);
        unsafe {
            assert_eq!(
                sidereon_spp_solution_ionosphere_models(
                    out,
                    models.as_mut_ptr(),
                    2,
                    &mut written,
                    &mut required
                ),
                SidereonStatus::Ok
            );
            sidereon_spp_solution_free(out);
        }
        assert_eq!(written, 1);
        Ok(models[0].model)
    };
    let navic = SidereonAppliedIonosphere::NavicKlobuchar as u32;
    let qzss = SidereonAppliedIonosphere::QzssWideAreaKlobuchar as u32;
    assert_eq!(solve('I', 12.97, 77.59), Ok(navic));
    assert_eq!(solve('J', 35.68, 139.77), Ok(qzss));
    for system in ['I', 'J'] {
        let message = solve(system, 50.08, 14.42).unwrap_err();
        assert!(message.contains("klobuchar"), "{message}");
    }
}

/// Matrices without rows are refused by the engine with a reason.
#[test]
fn a_matrix_without_rows_is_refused() {
    let empty: [f64; 0] = [];
    let mut out = [9.0; 1];
    let (mut written, mut required) = (9, 9);
    refused(
        unsafe {
            crate::fusion_steps::sidereon_fusion_joseph_covariance_update(
                empty.as_ptr(),
                0,
                empty.as_ptr(),
                0,
                empty.as_ptr(),
                empty.as_ptr(),
                out.as_mut_ptr(),
                1,
                &mut written,
                &mut required,
            )
        },
        "empty",
    );
    assert_eq!((written, required), (0, 0));
}

/// The two-list outputs of a filter are checked before the first is written.
#[test]
fn a_short_innovation_covariance_leaves_the_innovation_alone() {
    unsafe {
        let config: *mut SidereonTrackFilterConfig = filled(|out| {
            sidereon_track_filter_config_from_position(
                SidereonTrackCoordinateFrame::Enu as u32,
                0.0,
                [0.0; 3].as_ptr(),
                3,
                [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0].as_ptr(),
                9,
                1.0,
                1.0,
                out,
            )
        });
        let filter: *mut SidereonTrackFilter = filled(|out| sidereon_track_filter_new(config, out));
        let mut innovation = [9.0; 3];
        let mut covariance = [9.0; 8];
        let mut report = MaybeUninit::uninit();
        refused(
            sidereon_track_filter_position_innovation(
                filter,
                [1.0, 2.0, 3.0].as_ptr(),
                3,
                [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0].as_ptr(),
                9,
                innovation.as_mut_ptr(),
                3,
                covariance.as_mut_ptr(),
                8,
                report.as_mut_ptr(),
            ),
            "innovation_covariance needs room for 9",
        );
        assert_eq!(innovation, [9.0; 3]);
        sidereon_track_filter_free(filter);
        sidereon_track_filter_config_free(config);
    }
}
