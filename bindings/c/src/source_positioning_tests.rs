//! Every positioning call that takes an ephemeris source, against the call for an
//! SP3 product with the same inputs: with a reference to the product, and with
//! functions that hand on the states of the product.

use super::*;
use crate::dgnss::*;
use crate::ephemeris_source::*;
use crate::fde::*;
use crate::geometry_source::*;
use crate::observables::*;
use crate::positioning_source::*;
use crate::rinex::{sidereon_rinex_obs_free, sidereon_rinex_obs_parse, SidereonRinexObs};
use crate::rtk::*;
use crate::spp::*;
use crate::static_positioning::*;
use crate::velocity::*;
use sidereon_core::astro::time::ExactEpoch;
use sidereon_core::observables::{predict as observables_predict, ObservableEphemerisSource};
use sidereon_core::positioning::{ClockRelativity, EphemerisSource};
use std::fmt::Debug;
use std::mem::MaybeUninit;

const T_RX: f64 = 646_272_000.0;
const RECEIVER: [f64; 3] = [3_582_105.0, 532_590.0, 5_232_754.0];
const BASE: [f64; 3] = [3_582_605.0, 532_290.0, 5_232_454.0];

fn fixture(path: &str) -> Vec<u8> {
    std::fs::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(path)).unwrap()
}

/// The product with a gap policy of its own. With the default one the point solves
/// read an SP3 product by the time arithmetic of RTKLIB, which functions of the
/// caller cannot follow bit for bit.
fn product(path: &str) -> SidereonSp3 {
    let options = Sp3InterpolationOptions::new(1.75).unwrap();
    let sp3 = Sp3::parse(&fixture(path)).unwrap();
    SidereonSp3::new(sp3.with_interpolation_options(options))
}

fn filled<T>(init: unsafe extern "C" fn(*mut T) -> SidereonStatus) -> T {
    let mut value = MaybeUninit::uninit();
    unsafe {
        assert_eq!(init(value.as_mut_ptr()), SidereonStatus::Ok);
        value.assume_init()
    }
}

pub(super) fn last_message() -> String {
    LAST_ERROR.with(|slot| {
        slot.borrow()
            .as_ref()
            .map(|text| text.to_string_lossy().into_owned())
            .unwrap_or_default()
    })
}

/// The product, and after how many calls the function fails.
struct Handed<'a> {
    sp3: &'a Sp3,
    calls_left: std::cell::Cell<usize>,
}

unsafe extern "C" fn state_of_product(
    user_data: *mut std::ffi::c_void,
    sat_id: *const c_char,
    t_j2000_s: f64,
    t_remainder_s: f64,
    out: *mut SidereonEphemerisFunctionState,
) -> i32 {
    let handed = &*user_data.cast::<Handed>();
    let Some(left) = handed.calls_left.get().checked_sub(1) else {
        return 7;
    };
    handed.calls_left.set(left);
    let sat: GnssSatelliteId = CStr::from_ptr(sat_id).to_str().unwrap().parse().unwrap();
    let out = &mut *out;
    let sp3 = handed.sp3;
    if t_remainder_s != 0.0 {
        let epoch = ExactEpoch::from_binary_j2000_seconds(t_j2000_s)
            .unwrap()
            .checked_add_binary_seconds(t_remainder_s)
            .unwrap();
        let state = sp3.try_position_clock_group_delay_selected_at_epoch_query(sat, &epoch, &epoch);
        let Ok(Some(state)) = state else {
            return 0;
        };
        out.has_state = true;
        out.position_ecef_m = state.value.0;
        (out.has_clock, out.clock_s) = (true, state.value.1);
        if let ClockRelativity::Term(term) =
            sp3.clock_relativity_for_state_at_epoch_query(sat, &epoch, state.value.0)
        {
            (out.has_clock_relativity, out.clock_relativity_s) = (true, term);
        }
        if let Ok(velocity) = sp3.velocity_selected_at_epoch_query(sat, &epoch, t_j2000_s) {
            (out.has_velocity, out.velocity_ecef_m_s) = (true, velocity);
        }
        out.variance_m2 = sp3.ephemeris_variance_at_epoch_query(sat, &epoch, &epoch);
        return 0;
    }
    let Ok(state) = sp3.observable_state_at_j2000_s(sat, t_j2000_s) else {
        return 0;
    };
    out.has_state = true;
    out.position_ecef_m = state.position_ecef_m;
    (out.has_clock, out.clock_s) = (state.clock_s.is_some(), state.clock_s.unwrap_or(0.0));
    if let Some(Ok(velocity)) = sp3.velocity_at_j2000_s(sat, t_j2000_s) {
        (out.has_velocity, out.velocity_ecef_m_s) = (true, velocity);
    }
    if let ClockRelativity::Term(term) = EphemerisSource::clock_relativity_s(sp3, sat, t_j2000_s) {
        (out.has_clock_relativity, out.clock_relativity_s) = (true, term);
    }
    out.variance_m2 = sp3.ephemeris_variance_m2(sat, t_j2000_s, t_j2000_s);
    0
}

pub(super) type Source = *const SidereonEphemerisSourceRef;

/// Runs `check` with a reference to the product and with functions, each time
/// with whether the call has to succeed: once more with functions that fail.
pub(super) fn with_sources(sp3: &SidereonSp3, check: &dyn Fn(Source, bool)) {
    unsafe {
        let mut plain = MaybeUninit::uninit();
        assert_eq!(
            sidereon_ephemeris_source_ref_sp3(sp3, plain.as_mut_ptr()),
            SidereonStatus::Ok
        );
        let plain = plain.assume_init();
        check(&plain, true);
        let mut second = MaybeUninit::uninit();
        assert_eq!(
            sidereon_ephemeris_source_ref_v2_init(&plain, second.as_mut_ptr()),
            SidereonStatus::Ok
        );
        let second = second.assume_init();
        check(
            (&second as *const SidereonEphemerisSourceRefV2).cast(),
            true,
        );
        for (calls, good) in [(usize::MAX, true), (0, false), (3, false)] {
            let handed = Handed {
                sp3: &sp3.inner,
                calls_left: std::cell::Cell::new(calls),
            };
            let functions = SidereonEphemerisSourceFunctions {
                state: Some(state_of_product),
                user_data: (&handed as *const Handed).cast_mut().cast(),
                clock_includes_relativity: false,
                has_time_scale: true,
                time_scale: SidereonTimeScale::Gpst as u32,
            };
            let mut reference = MaybeUninit::uninit();
            assert_eq!(
                sidereon_ephemeris_source_ref_v2_functions(&functions, reference.as_mut_ptr()),
                SidereonStatus::Ok
            );
            let reference = reference.assume_init();
            check(
                (&reference as *const SidereonEphemerisSourceRefV2).cast(),
                good,
            );
        }
    }
}

pub(super) fn text(value: &impl Debug) -> String {
    format!("{value:?}")
}

/// One call that writes a handle: the same text as `expected` when the source is
/// good, otherwise a refusal that names the function and leaves the output NULL.
pub(super) unsafe fn handle_case<H>(
    good: bool,
    expected: &str,
    call: impl FnOnce(*mut *mut H) -> SidereonStatus,
    shown: impl FnOnce(&H) -> String,
) {
    let mut out = ptr::null_mut();
    let status = call(&mut out);
    if good {
        assert_eq!(status, SidereonStatus::Ok, "{}", last_message());
        assert_eq!(shown(&*out), expected);
        drop(Box::from_raw(out));
    } else {
        assert_eq!(
            status,
            SidereonStatus::InvalidArgument,
            "{}",
            last_message()
        );
        assert!(last_message().contains("returned 7"), "{}", last_message());
        assert!(out.is_null());
    }
}

pub(super) unsafe fn taken<H>(
    status: SidereonStatus,
    out: *mut H,
    shown: impl FnOnce(&H) -> String,
) -> String {
    assert_eq!(status, SidereonStatus::Ok, "{}", last_message());
    let text = shown(&*out);
    drop(Box::from_raw(out));
    text
}

struct Scene {
    sp3: SidereonSp3,
    tokens: Vec<CString>,
    rover: Vec<SidereonObservation>,
    rover_code: Vec<SidereonCodeObservation>,
    base_code: Vec<SidereonCodeObservation>,
    range_rates: Vec<SidereonVelocityObservation>,
    doppler: Vec<SidereonSppDopplerObservation>,
}

impl Scene {
    fn new() -> Self {
        let sp3 = product("tests/fixtures/sp3/GRG0MGXFIN_20201760000_01D_15M_ORB.SP3");
        let mut scene = Scene {
            tokens: Vec::new(),
            rover: Vec::new(),
            rover_code: Vec::new(),
            base_code: Vec::new(),
            range_rates: Vec::new(),
            doppler: Vec::new(),
            sp3,
        };
        for prn in 1..=32 {
            let sat = GnssSatelliteId::new(GnssSystem::Gps, prn).unwrap();
            let predict = |at| {
                observables_predict(&scene.sp3.inner, sat, at, T_RX, PredictOptions::default()).ok()
            };
            let (Some(rover), Some(base)) = (predict(RECEIVER), predict(BASE)) else {
                continue;
            };
            if rover.elevation_deg < 10.0 {
                continue;
            }
            let token = CString::new(sat.to_string()).unwrap();
            let sat_id = token.as_ptr();
            let clock_m = rover.sat_clock_s.unwrap() * sidereon_core::constants::C_M_S;
            let rover_m = rover.geometric_range_m - clock_m + 30.0;
            scene.tokens.push(token);
            scene.rover.push(SidereonObservation {
                sat_id,
                pseudorange_m: rover_m,
            });
            scene.rover_code.push(SidereonCodeObservation {
                sat_id,
                pseudorange_m: rover_m,
            });
            scene.base_code.push(SidereonCodeObservation {
                sat_id,
                pseudorange_m: base.geometric_range_m - clock_m + 6.0,
            });
            scene.range_rates.push(SidereonVelocityObservation {
                sat_id,
                value: rover.range_rate_m_s + 0.25,
                carrier_hz: sidereon_core::constants::F_L1_HZ,
                sat_clock_drift_s_s: 0.0,
            });
            scene.doppler.push(SidereonSppDopplerObservation {
                sat_id,
                doppler_hz: -rover.range_rate_m_s * sidereon_core::constants::F_L1_HZ
                    / sidereon_core::constants::C_M_S,
                carrier_hz: sidereon_core::constants::F_L1_HZ,
                sat_clock_drift_s_s: 0.0,
            });
        }
        assert!(scene.rover.len() >= 7, "{} satellites", scene.rover.len());
        scene
    }

    fn inputs(&self) -> SidereonSppInputsV3 {
        let mut inputs = filled(sidereon_spp_inputs_v3_init);
        let base = &mut inputs.base.base;
        base.observations = self.rover.as_ptr();
        base.observation_count = self.rover.len();
        base.t_rx_j2000_s = T_RX;
        base.t_rx_second_of_day_s = 0.0;
        base.day_of_year = 176.0;
        base.initial_guess = [
            RECEIVER[0] + 25.0,
            RECEIVER[1] - 20.0,
            RECEIVER[2] + 15.0,
            0.0,
        ];
        base.ionosphere = false;
        base.troposphere = false;
        base.with_geodetic = true;
        inputs
    }

    fn satellites(&self) -> Vec<*const c_char> {
        self.tokens.iter().map(|token| token.as_ptr()).collect()
    }
}

fn batch_text(batch: &SidereonSppBatch) -> String {
    text(&batch.inner)
}

fn fde_text(fde: &SidereonFdeSolution) -> String {
    text(&(&fde.solution, &fde.excluded, fde.iterations, &fde.raim))
}

fn doppler_text(out: &SidereonSppDopplerSolution) -> String {
    text(&(&out.receiver, &out.velocity, &out.velocity_error))
}

#[test]
fn point_solves_follow_the_product() {
    let scene = Scene::new();
    let inputs = scene.inputs();
    let exact = crate::ionex::SidereonNequickGArithmetic::Fast as u32;
    unsafe {
        let rows = [inputs, inputs];
        let policy = inputs.base.policy;
        let mut out = ptr::null_mut();
        let status = sidereon_solve_spp_batch_serial_v3_with_nequick_g_arithmetic(
            &scene.sp3,
            rows.as_ptr(),
            2,
            true,
            &policy,
            exact,
            &mut out,
        );
        let batch = taken(status, out, batch_text);
        // A refused epoch is named.
        let mut bad = rows;
        bad[1].abi_version = 0;
        let mut out = ptr::null_mut();
        let status = sidereon_solve_spp_batch_with_source(
            &sp3_reference(&scene.sp3),
            bad.as_ptr(),
            2,
            true,
            &policy,
            exact,
            false,
            &mut out,
        );
        assert_eq!(status, SidereonStatus::InvalidArgument);
        assert!(
            last_message().contains("epoch 1: unsupported"),
            "{}",
            last_message()
        );

        let options = filled(sidereon_fde_options_init);
        let mut out = ptr::null_mut();
        let status = sidereon_fde_solve_spp_v2(&scene.sp3, &inputs, &options, &mut out);
        let fde = taken(status, out, fde_text);
        let robust = inputs.base.robust;
        let mut out = ptr::null_mut();
        let status =
            sidereon_robust_fde_solve_spp_v2(&scene.sp3, &inputs, &robust, &options, &mut out);
        let robust_fde = taken(status, out, fde_text);

        let velocity_options = sidereon_doppler_velocity_options_v1_default();
        let mut out = ptr::null_mut();
        let status = sidereon_solve_spp_with_doppler_velocity_v3_with_nequick_g_arithmetic(
            &scene.sp3,
            &inputs,
            scene.doppler.as_ptr(),
            scene.doppler.len(),
            &velocity_options,
            exact,
            &mut out,
        );
        let doppler = taken(status, out, doppler_text);

        with_sources(&scene.sp3, &|source, good| {
            // Functions are called on one thread, so they have no parallel solve.
            let kind = (*source).kind;
            for parallel in [false, true] {
                if parallel && kind == SidereonEphemerisSourceKind::Functions as u32 {
                    let mut out = ptr::null_mut();
                    let status = sidereon_solve_spp_batch_with_source(
                        source,
                        rows.as_ptr(),
                        2,
                        true,
                        &policy,
                        exact,
                        true,
                        &mut out,
                    );
                    assert_eq!(status, SidereonStatus::InvalidArgument);
                    assert!(out.is_null());
                    continue;
                }
                handle_case(
                    good,
                    &batch,
                    |out| {
                        sidereon_solve_spp_batch_with_source(
                            source,
                            rows.as_ptr(),
                            2,
                            true,
                            &policy,
                            exact,
                            parallel,
                            out,
                        )
                    },
                    batch_text,
                );
            }
            handle_case(
                good,
                &fde,
                |out| sidereon_fde_solve_with_source(source, &inputs, &options, out),
                fde_text,
            );
            handle_case(
                good,
                &robust_fde,
                |out| {
                    sidereon_robust_fde_solve_with_source(source, &inputs, &robust, &options, out)
                },
                fde_text,
            );
            handle_case(
                good,
                &doppler,
                |out| {
                    sidereon_solve_spp_with_doppler_velocity_with_source(
                        source,
                        &inputs,
                        scene.doppler.as_ptr(),
                        scene.doppler.len(),
                        &velocity_options,
                        exact,
                        out,
                    )
                },
                doppler_text,
            );
        });
    }
}

#[test]
fn velocity_and_differential_solves_follow_the_product() {
    let scene = Scene::new();
    let inputs = scene.inputs();
    let options = SidereonVelocityOptions {
        observable: SidereonVelocityObservable::RangeRate as u32,
        light_time: true,
        sagnac: true,
    };
    let (rates, base, rover) = (&scene.range_rates, &scene.base_code, &scene.rover_code);
    unsafe {
        let mut out = ptr::null_mut();
        let status = sidereon_solve_velocity(
            &scene.sp3,
            rates.as_ptr(),
            rates.len(),
            RECEIVER.as_ptr(),
            T_RX,
            &options,
            &mut out,
        );
        let velocity = taken(status, out, |out| text(&out.inner));
        let mut out = ptr::null_mut();
        let status = sidereon_dgnss_pseudorange_corrections(
            &scene.sp3,
            BASE.as_ptr(),
            base.as_ptr(),
            base.len(),
            T_RX,
            &mut out,
        );
        let corrections = taken(status, out, |out| text(&out.inner));
        let mut out = ptr::null_mut();
        let status = sidereon_dgnss_position_solve_v3(
            &scene.sp3,
            BASE.as_ptr(),
            base.as_ptr(),
            base.len(),
            rover.as_ptr(),
            rover.len(),
            &inputs,
            &mut out,
        );
        let position = taken(status, out, |out| text(&out.inner));

        with_sources(&scene.sp3, &|source, good| {
            handle_case(
                good,
                &velocity,
                |out| {
                    sidereon_solve_velocity_with_source(
                        source,
                        rates.as_ptr(),
                        rates.len(),
                        RECEIVER.as_ptr(),
                        T_RX,
                        &options,
                        out,
                    )
                },
                |out: &SidereonVelocitySolution| text(&out.inner),
            );
            handle_case(
                good,
                &corrections,
                |out| {
                    sidereon_dgnss_pseudorange_corrections_with_source(
                        source,
                        BASE.as_ptr(),
                        base.as_ptr(),
                        base.len(),
                        T_RX,
                        out,
                    )
                },
                |out: &SidereonDgnssCorrections| text(&out.inner),
            );
            handle_case(
                good,
                &position,
                |out| {
                    sidereon_dgnss_position_solve_with_source(
                        source,
                        BASE.as_ptr(),
                        base.as_ptr(),
                        base.len(),
                        rover.as_ptr(),
                        rover.len(),
                        &inputs,
                        out,
                    )
                },
                |out: &SidereonDgnssSolution| text(&out.inner),
            );
        });
    }
}

#[test]
fn static_and_fallback_solves_follow_the_product() {
    let scene = Scene::new();
    let mut epoch = filled(sidereon_static_position_epoch_v3_init);
    epoch.inputs = scene.inputs();
    let epochs = [epoch, epoch];
    let mut options = filled(sidereon_static_position_options_v2_init);
    options.base.initial_position_m = [RECEIVER[0] + 50.0, RECEIVER[1] - 50.0, RECEIVER[2]];
    let arithmetic = crate::ionex::SidereonNequickGArithmetic::Fast as u32;
    let subproblem = crate::trls::sidereon_trust_region_subproblem_default() as u32;
    unsafe {
        let mut kind = SidereonStaticPositionErrorKind::None;
        let mut out = ptr::null_mut();
        let status = sidereon_solve_static_position_sp3_v3_with_subproblem(
            &scene.sp3,
            epochs.as_ptr(),
            2,
            &options,
            arithmetic,
            subproblem,
            &mut kind,
            &mut out,
        );
        let fixed = taken(status, out, |out| text(&out.inner));
        let mut out = ptr::null_mut();
        let mut plain = MaybeUninit::uninit();
        sidereon_ephemeris_source_ref_sp3(&scene.sp3, plain.as_mut_ptr());
        let plain = plain.assume_init();
        let status = sidereon_solve_spp_v3(&plain, &epoch.inputs, &mut out);
        let point = taken(status, out, |out| text(&out.inner));

        with_sources(&scene.sp3, &|source, good| {
            handle_case(
                good,
                &fixed,
                |out| {
                    let mut kind = SidereonStaticPositionErrorKind::None;
                    sidereon_solve_static_position_with_source(
                        source,
                        epochs.as_ptr(),
                        2,
                        &options,
                        arithmetic,
                        subproblem,
                        &mut kind,
                        out,
                    )
                },
                |out: &SidereonStaticPositionSolution| text(&out.inner),
            );
            let mut out = ptr::null_mut();
            let status = sidereon_solve_with_fallback_with_source(
                ptr::null(),
                0,
                source,
                &epoch.inputs,
                ptr::null(),
                &mut out,
            );
            if good {
                assert_eq!(status, SidereonFallbackStatus::Ok, "{}", last_message());
                assert_eq!(text(&(*out).solution), point);
                assert!(!(*out).source.is_precise());
                sidereon_sourced_solution_free(out);
            } else {
                assert_ne!(status, SidereonFallbackStatus::Ok);
                assert!(last_message().contains("returned 7"), "{}", last_message());
                assert!(out.is_null());
            }
        });
    }
}

#[test]
fn observables_and_geometry_follow_the_product() {
    let scene = Scene::new();
    let satellites = scene.satellites();
    let count = satellites.len();
    let ranges: Vec<_> = satellites
        .iter()
        .map(|&sat_id| SidereonRangePredictionRequest {
            sat_id,
            receiver_ecef_m: RECEIVER,
            t_rx_j2000_s: T_RX,
        })
        .collect();
    let requests: Vec<_> = satellites
        .iter()
        .map(|&sat_id| SidereonPredictRequest {
            sat_id,
            receiver_ecef_m: RECEIVER,
            t_rx_j2000_s: T_RX,
        })
        .collect();
    let options = filled(sidereon_observables_options_init);
    let mut media = filled(sidereon_media_predict_options_v1_init);
    media.troposphere_enabled = true;
    let all = scene.sp3.inner.satellites();
    let all_tokens: Vec<_> = all
        .iter()
        .map(|sat| CString::new(sat.to_string()).unwrap())
        .collect();
    let all_ids: Vec<_> = all_tokens.iter().map(|token| token.as_ptr()).collect();
    let gps = [SidereonGnssSystem::Gps as u32];
    unsafe {
        let mut want_range: Vec<SidereonRangePrediction> = vec![std::mem::zeroed(); count];
        assert_eq!(
            sidereon_sp3_predict_ranges(
                &scene.sp3,
                ranges.as_ptr(),
                count,
                &options,
                want_range.as_mut_ptr(),
            ),
            SidereonStatus::Ok
        );
        let mut want_media: Vec<SidereonMediaPredictedObservables> =
            vec![std::mem::zeroed(); count];
        let mut ok = vec![false; count];
        assert_eq!(
            sidereon_sp3_observables_batch_with_media(
                &scene.sp3,
                requests.as_ptr(),
                count,
                &media,
                want_media.as_mut_ptr(),
                ok.as_mut_ptr(),
            ),
            SidereonStatus::Ok
        );
        assert!(ok.iter().all(|&ok| ok));
        let range_bits = |row: &SidereonRangePrediction| {
            (
                row.geometric_range_m.to_bits(),
                row.has_sat_clock_s,
                row.sat_clock_s.to_bits(),
                row.transmit_time_j2000_s.to_bits(),
                row.sat_pos_ecef_m.map(f64::to_bits),
            )
        };

        // The geometry of the product.
        let (mut written, mut required) = (0, 0);
        let mut want_visible: Vec<SidereonGeometryVisible> = vec![std::mem::zeroed(); 64];
        assert_eq!(
            sidereon_sp3_geometry_visible(
                &scene.sp3,
                RECEIVER.as_ptr(),
                T_RX,
                5.0,
                gps.as_ptr(),
                1,
                want_visible.as_mut_ptr(),
                64,
                &mut written,
                &mut required,
            ),
            SidereonStatus::Ok
        );
        want_visible.truncate(written);
        assert!(written >= count);
        let (start, end) = (T_RX, T_RX + 21_600.0);
        let mut want_series: Vec<SidereonVisibilitySeriesPoint> = vec![std::mem::zeroed(); 64];
        assert_eq!(
            sidereon_sp3_geometry_visibility_series(
                &scene.sp3,
                RECEIVER.as_ptr(),
                start,
                end,
                900,
                5.0,
                gps.as_ptr(),
                1,
                want_series.as_mut_ptr(),
                64,
                &mut written,
                &mut required,
            ),
            SidereonStatus::Ok
        );
        want_series.truncate(written);
        let mut want_passes: Vec<SidereonVisibilityPass> = vec![std::mem::zeroed(); 128];
        assert_eq!(
            sidereon_sp3_geometry_passes(
                &scene.sp3,
                RECEIVER.as_ptr(),
                start,
                end,
                900,
                5.0,
                gps.as_ptr(),
                1,
                want_passes.as_mut_ptr(),
                128,
                &mut written,
                &mut required,
            ),
            SidereonStatus::Ok
        );
        want_passes.truncate(written);
        let mut window = MaybeUninit::uninit();
        assert_eq!(
            sidereon_geometry_series_window_init(start, end, 900, window.as_mut_ptr()),
            SidereonStatus::Ok
        );
        let window = window.assume_init();
        let reversed = SidereonGeometrySeriesWindow {
            start_j2000_s: end,
            end_j2000_s: start,
            ..window
        };
        let visible_bits = |rows: &[SidereonGeometryVisible]| {
            rows.iter()
                .map(|row| {
                    (
                        row.satellite.bytes,
                        row.elevation_deg.to_bits(),
                        row.azimuth_deg.to_bits(),
                    )
                })
                .collect::<Vec<_>>()
        };
        let pass_bits = |rows: &[SidereonVisibilityPass]| {
            rows.iter()
                .map(|row| {
                    (
                        row.satellite.bytes,
                        row.rise_step_index,
                        row.set_step_index,
                        row.peak_elevation_deg.to_bits(),
                        row.peak_step_index,
                    )
                })
                .collect::<Vec<_>>()
        };
        let series_rows = |rows: &[SidereonVisibilitySeriesPoint]| {
            rows.iter()
                .map(|row| (row.step_index, row.n_visible))
                .collect::<Vec<_>>()
        };

        with_sources(&scene.sp3, &|source, good| {
            let expected = if good {
                SidereonStatus::Ok
            } else {
                SidereonStatus::InvalidArgument
            };
            let mut got: Vec<SidereonRangePrediction> = vec![std::mem::zeroed(); count];
            let status = sidereon_predict_ranges_with_source(
                source,
                ranges.as_ptr(),
                count,
                &options,
                false,
                got.as_mut_ptr(),
            );
            assert_eq!(status, expected, "{}", last_message());
            let mut with_media: Vec<SidereonMediaPredictedObservables> =
                vec![std::mem::zeroed(); count];
            let mut ok = vec![false; count];
            let status = sidereon_ephemeris_source_observables_batch_with_media(
                source,
                requests.as_ptr(),
                count,
                &media,
                with_media.as_mut_ptr(),
                ok.as_mut_ptr(),
            );
            assert_eq!(status, expected, "{}", last_message());
            if good {
                for (got, want) in got.iter().zip(&want_range) {
                    assert_eq!(range_bits(got), range_bits(want));
                }
                for (got, want) in with_media.iter().zip(&want_media) {
                    assert_eq!(got.range_m.to_bits(), want.range_m.to_bits());
                    assert_eq!(
                        got.media.troposphere_m.to_bits(),
                        want.media.troposphere_m.to_bits()
                    );
                }
            } else {
                assert!(ok.iter().all(|&ok| !ok));
                assert!(got.iter().all(|row| row.geometric_range_m == 0.0));
            }

            // The lists: the size first, then the rows.
            let (mut written, mut required) = (9, 9);
            let status = sidereon_geometry_visible_with_source(
                source,
                all_ids.as_ptr(),
                all_ids.len(),
                RECEIVER.as_ptr(),
                T_RX,
                5.0,
                gps.as_ptr(),
                1,
                ptr::null_mut(),
                0,
                &mut written,
                &mut required,
            );
            assert_eq!(status, expected, "{}", last_message());
            assert_eq!(
                (written, required),
                (0, if good { want_visible.len() } else { 0 })
            );
            let mut rows: Vec<SidereonGeometryVisible> = vec![std::mem::zeroed(); 64];
            let status = sidereon_geometry_visible_with_source(
                source,
                all_ids.as_ptr(),
                all_ids.len(),
                RECEIVER.as_ptr(),
                T_RX,
                5.0,
                gps.as_ptr(),
                1,
                rows.as_mut_ptr(),
                64,
                &mut written,
                &mut required,
            );
            assert_eq!(status, expected);
            if good {
                assert_eq!(visible_bits(&rows[..written]), visible_bits(&want_visible));
            }
            let mut rows: Vec<SidereonVisibilitySeriesPoint> = vec![std::mem::zeroed(); 64];
            let status = sidereon_geometry_visibility_series_with_source(
                source,
                all_ids.as_ptr(),
                all_ids.len(),
                RECEIVER.as_ptr(),
                &window,
                5.0,
                gps.as_ptr(),
                1,
                rows.as_mut_ptr(),
                64,
                &mut written,
                &mut required,
            );
            assert_eq!(status, expected);
            if good {
                assert_eq!(series_rows(&rows[..written]), series_rows(&want_series));
            }
            let status = sidereon_geometry_visibility_series_with_source(
                source,
                all_ids.as_ptr(),
                all_ids.len(),
                RECEIVER.as_ptr(),
                &reversed,
                5.0,
                gps.as_ptr(),
                1,
                rows.as_mut_ptr(),
                64,
                &mut written,
                &mut required,
            );
            assert_eq!(status, SidereonStatus::InvalidArgument);
            assert_eq!((written, required), (0, 0));
            let mut rows: Vec<SidereonVisibilityPass> = vec![std::mem::zeroed(); 128];
            let status = sidereon_geometry_passes_with_source(
                source,
                all_ids.as_ptr(),
                all_ids.len(),
                RECEIVER.as_ptr(),
                &window,
                5.0,
                gps.as_ptr(),
                1,
                rows.as_mut_ptr(),
                128,
                &mut written,
                &mut required,
            );
            assert_eq!(status, expected);
            if good {
                assert_eq!(pass_bits(&rows[..written]), pass_bits(&want_passes));
            }
        });
    }
}

#[test]
fn rinex_baselines_follow_the_product() {
    let sp3 = product("tests/fixtures/sp3/made_up_day_20201770000_01D_05M.sp3");
    let load = |path| unsafe {
        let bytes = fixture(path);
        let mut obs: *mut SidereonRinexObs = ptr::null_mut();
        assert_eq!(
            sidereon_rinex_obs_parse(bytes.as_ptr(), bytes.len(), &mut obs),
            SidereonStatus::Ok
        );
        (*obs).inner.epochs.truncate(6);
        obs
    };
    let base = load("tests/fixtures/obs/WTZR00DEU_R_20201770000_01D_30S_MO_120epoch.rnx");
    let rover = load("tests/fixtures/obs/WTZZ00DEU_R_20201770000_01D_30S_MO_120epoch.rnx");
    let mut single = filled(sidereon_rtk_rinex_arc_options_init);
    let mut dual = filled(sidereon_rtk_rinex_dual_arc_options_init);
    let mut fixed = filled(sidereon_rtk_rinex_static_baseline_config_init);
    let mut station = filled(sidereon_static_reference_station_rinex_config_init);
    (single.has_max_epochs, single.max_epochs) = (true, 4);
    (dual.has_max_epochs, dual.max_epochs) = (true, 4);
    fixed.arc_options = single;
    station.carrier.arc_options = single;
    let reference = [4075580.4851, 931853.5954, 4801569.9576];
    fixed.base_m = reference;
    station.reference_position_m = reference;
    station.enable_code_dgnss = true;
    station.enable_carrier_rtk = true;
    unsafe {
        let mut out = ptr::null_mut();
        let status = sidereon_build_rinex_rtk_arc(&sp3, base, rover, &single, &mut out);
        let want_single = taken(status, out, |out| text(&out.inner));
        let mut out = ptr::null_mut();
        let status =
            sidereon_build_dual_frequency_rinex_rtk_arc(&sp3, base, rover, &dual, &mut out);
        let want_dual = taken(status, out, |out| text(&out.inner));
        let mut out = ptr::null_mut();
        let status = sidereon_solve_static_rinex_rtk_baseline(&sp3, base, rover, &fixed, &mut out);
        let want_fixed = taken(status, out, |out| text(&out.inner));
        let mut out = ptr::null_mut();
        let status =
            sidereon_solve_static_reference_station_rinex(&sp3, base, rover, &station, &mut out);
        let want_station = taken(status, out, |out| text(&out.inner));

        with_sources(&sp3, &|source, good| {
            handle_case(
                good,
                &want_single,
                |out| sidereon_build_rinex_rtk_arc_with_source(source, base, rover, &single, out),
                |out: &SidereonRtkRinexArc| text(&out.inner),
            );
            handle_case(
                good,
                &want_dual,
                |out| {
                    sidereon_build_dual_frequency_rinex_rtk_arc_with_source(
                        source, base, rover, &dual, out,
                    )
                },
                |out: &SidereonRtkRinexDualFrequencyArc| text(&out.inner),
            );
            handle_case(
                good,
                &want_fixed,
                |out| {
                    sidereon_solve_static_rinex_rtk_baseline_with_source(
                        source, base, rover, &fixed, out,
                    )
                },
                |out: &SidereonRtkStaticArcSolution| text(&out.inner),
            );
            handle_case(
                good,
                &want_station,
                |out| {
                    sidereon_solve_static_reference_station_rinex_with_source(
                        source,
                        base,
                        rover,
                        &station,
                        ptr::null(),
                        out,
                    )
                },
                |out: &SidereonStaticReferenceStationSolution| text(&out.inner),
            );
        });
        sidereon_rinex_obs_free(base);
        sidereon_rinex_obs_free(rover);
    }
}

#[test]
fn functions_that_give_no_number_are_refused() {
    unsafe extern "C" fn not_a_number(
        _: *mut std::ffi::c_void,
        _: *const c_char,
        _: f64,
        _: f64,
        out: *mut SidereonEphemerisFunctionState,
    ) -> i32 {
        (*out).has_state = true;
        (*out).position_ecef_m = [f64::NAN, 0.0, 0.0];
        0
    }
    let scene = Scene::new();
    let inputs = scene.inputs();
    let mut functions = SidereonEphemerisSourceFunctions {
        state: Some(not_a_number),
        user_data: ptr::null_mut(),
        clock_includes_relativity: false,
        has_time_scale: false,
        time_scale: 0,
    };
    unsafe {
        let mut reference = MaybeUninit::uninit();
        assert_eq!(
            sidereon_ephemeris_source_ref_v2_functions(&functions, reference.as_mut_ptr()),
            SidereonStatus::Ok
        );
        let source = reference.assume_init();
        let mut out = ptr::null_mut();
        assert_eq!(
            sidereon_solve_spp_v3(
                (&source as *const SidereonEphemerisSourceRefV2).cast(),
                &inputs,
                &mut out
            ),
            SidereonStatus::InvalidArgument
        );
        assert!(last_message().contains("not finite"), "{}", last_message());
        assert!(out.is_null());

        functions.has_time_scale = true;
        functions.time_scale = 999;
        assert_eq!(
            sidereon_ephemeris_source_ref_v2_functions(&functions, reference.as_mut_ptr()),
            SidereonStatus::InvalidArgument
        );
        functions.has_time_scale = false;
        functions.state = None;
        assert_eq!(
            sidereon_ephemeris_source_ref_v2_functions(&functions, reference.as_mut_ptr()),
            SidereonStatus::NullPointer
        );
    }
}

fn bits(values: &[f64]) -> Vec<u64> {
    values.iter().map(|value| value.to_bits()).collect()
}

pub(super) fn sp3_reference(sp3: &SidereonSp3) -> SidereonEphemerisSourceRef {
    let mut out = MaybeUninit::uninit();
    unsafe {
        assert_eq!(
            sidereon_ephemeris_source_ref_sp3(sp3, out.as_mut_ptr()),
            SidereonStatus::Ok
        );
        out.assume_init()
    }
}

#[test]
fn dop_values_match_the_engine() {
    use sidereon_core::dop as core;
    let scene = Scene::new();
    let receiver = Wgs84Geodetic::new(0.8, 0.15, 200.0).unwrap();
    let c_receiver = SidereonGeodetic {
        lat_rad: 0.8,
        lon_rad: 0.15,
        height_m: 200.0,
    };
    let rows: Vec<_> = scene
        .sp3
        .inner
        .satellites()
        .iter()
        .filter_map(|&sat| {
            let seen = observables_predict(
                &scene.sp3.inner,
                sat,
                RECEIVER,
                T_RX,
                PredictOptions::default(),
            )
            .ok()?;
            (seen.elevation_deg > 10.0).then_some(seen.los_unit)
        })
        .collect();
    let los: Vec<_> = rows
        .iter()
        .map(|unit| SidereonLineOfSight {
            e_x: unit[0],
            e_y: unit[1],
            e_z: unit[2],
        })
        .collect();
    let core_los: Vec<_> = rows
        .iter()
        .map(|unit| LineOfSight::new(unit[0], unit[1], unit[2]))
        .collect();
    let weights: Vec<f64> = (0..rows.len()).map(|i| 1.0 + 0.1 * i as f64).collect();
    let count = rows.len();
    let flat = |matrix: [[f64; 3]; 3]| bits(&matrix.concat());
    unsafe {
        let mut cofactor = MaybeUninit::<SidereonDopGeometryCofactor>::uninit();
        assert_eq!(
            sidereon_dop_geometry_cofactor(
                los.as_ptr(),
                weights.as_ptr(),
                count,
                c_receiver,
                0,
                cofactor.as_mut_ptr(),
            ),
            SidereonStatus::Ok
        );
        let cofactor = cofactor.assume_init();
        let want = core::geometry_cofactor_with_convention(
            &core_los,
            &weights,
            receiver,
            enu_convention_from_c("test", "convention", 0).unwrap(),
        )
        .unwrap();
        assert_eq!(bits(&cofactor.state), bits(&want.state.concat()));
        assert_eq!(bits(&cofactor.position_enu), flat(want.position_enu));

        let mut covariance = MaybeUninit::<SidereonDopPositionCovariance>::uninit();
        assert_eq!(
            sidereon_dop_position_covariance(
                los.as_ptr(),
                weights.as_ptr(),
                count,
                c_receiver,
                2.5,
                covariance.as_mut_ptr(),
            ),
            SidereonStatus::Ok
        );
        let covariance = covariance.assume_init();
        let want =
            core::position_covariance_from_geometry_m2(&core_los, &weights, receiver, 2.5).unwrap();
        assert_eq!(bits(&covariance.enu_m2), flat(want.enu_m2));

        let mut rotated = [0.0; 9];
        assert_eq!(
            sidereon_dop_rotate_covariance_ecef_to_enu(
                covariance.ecef_m2.as_ptr(),
                c_receiver,
                rotated.as_mut_ptr(),
            ),
            SidereonStatus::Ok
        );
        let want_rotated = core::rotate_covariance_ecef_to_enu_m2(want.ecef_m2, receiver).unwrap();
        assert_eq!(bits(&rotated), flat(want_rotated));

        let mut from_geometry = MaybeUninit::<SidereonErrorEllipse2>::uninit();
        assert_eq!(
            sidereon_dop_error_ellipse_from_geometry(
                los.as_ptr(),
                weights.as_ptr(),
                count,
                c_receiver,
                2.5,
                0.95,
                from_geometry.as_mut_ptr(),
            ),
            SidereonStatus::Ok
        );
        let from_geometry = from_geometry.assume_init();
        let mut from_covariance = MaybeUninit::<SidereonErrorEllipse2>::uninit();
        assert_eq!(
            sidereon_dop_horizontal_error_ellipse(
                covariance.enu_m2.as_ptr(),
                0.95,
                from_covariance.as_mut_ptr(),
            ),
            SidereonStatus::Ok
        );
        let from_covariance = from_covariance.assume_init();
        let want = core::horizontal_error_ellipse(want.enu_m2, 0.95).unwrap();
        assert_eq!(
            from_covariance.semi_major.to_bits(),
            want.semi_major_m.to_bits()
        );
        assert_eq!(
            from_geometry.semi_major.to_bits(),
            want.semi_major_m.to_bits()
        );
        assert_eq!(
            from_geometry.semi_minor.to_bits(),
            want.semi_minor_m.to_bits()
        );

        // The same geometry as rows of a design matrix.
        let mut rotation = [0.0; 9];
        assert_eq!(
            sidereon_dop_ecef_to_enu_rotation(c_receiver, rotation.as_mut_ptr()),
            SidereonStatus::Ok
        );
        assert_eq!(bits(&rotation), flat(core::ecef_to_enu_rotation(0.8, 0.15)));
        let design: Vec<f64> = rows
            .iter()
            .flat_map(|unit| [-unit[0], -unit[1], -unit[2], 1.0])
            .collect();
        let core_design: Vec<Vec<f64>> = design.chunks(4).map(<[f64]>::to_vec).collect();
        let matrix = core::ecef_to_enu_rotation(0.8, 0.15);
        let want = core::dop_from_design_rows(&core_design, &weights, 3, matrix).unwrap();
        let mut dop = MaybeUninit::<SidereonDop>::uninit();
        assert_eq!(
            sidereon_dop_from_design_rows(
                design.as_ptr(),
                weights.as_ptr(),
                count,
                3,
                rotation.as_ptr(),
                dop.as_mut_ptr(),
            ),
            SidereonStatus::Ok
        );
        let dop = dop.assume_init();
        assert_eq!(dop.gdop.to_bits(), want.gdop.to_bits());
        assert_eq!(dop.hdop.to_bits(), want.hdop.to_bits());
        let mut empty = MaybeUninit::<SidereonDop>::uninit();
        assert_ne!(
            sidereon_dop_from_design_rows(
                design.as_ptr(),
                weights.as_ptr(),
                0,
                3,
                rotation.as_ptr(),
                empty.as_mut_ptr(),
            ),
            SidereonStatus::Ok
        );
    }
}

#[test]
fn dop_over_sources_matches_the_engine() {
    use sidereon_core::geometry as core;
    let scene = Scene::new();
    let all = scene.sp3.inner.satellites().to_vec();
    let defaults = core::DopOptions::default();
    let want = core::dop_at_epoch(&scene.sp3.inner, &all, None, RECEIVER, T_RX, &defaults).unwrap();
    let series = core::dop_series(
        &scene.sp3.inner,
        &all,
        None,
        RECEIVER,
        (T_RX, T_RX + 7200.0),
        900,
        &defaults,
    )
    .unwrap();
    let source = sp3_reference(&scene.sp3);
    unsafe {
        let mut one = ptr::null_mut();
        assert_eq!(
            sidereon_geometry_dop_at_epoch(&source, RECEIVER.as_ptr(), T_RX, ptr::null(), &mut one),
            SidereonStatus::Ok
        );
        let mut window = MaybeUninit::uninit();
        sidereon_geometry_series_window_init(T_RX, T_RX + 7200.0, 900, window.as_mut_ptr());
        let mut window = window.assume_init();
        let mut many = ptr::null_mut();
        assert_eq!(
            sidereon_geometry_dop_series(
                &source,
                RECEIVER.as_ptr(),
                &window,
                ptr::null(),
                &mut many
            ),
            SidereonStatus::Ok
        );
        let read = |handle: *mut SidereonGeometryDopResult| {
            let (mut written, mut required) = (0, 0);
            let mut rows: Vec<SidereonGeometryDopPoint> = Vec::with_capacity(64);
            assert_eq!(
                sidereon_geometry_dop_result_points(
                    handle,
                    rows.as_mut_ptr(),
                    64,
                    &mut written,
                    &mut required
                ),
                SidereonStatus::Ok
            );
            rows.set_len(written);
            assert_eq!(written, required);
            rows
        };
        let point = &read(one)[0];
        assert_eq!(point.dop.gdop.to_bits(), want.dop.gdop.to_bits());
        assert_eq!(point.satellite_count, want.satellites.len());
        let (mut written, mut required) = (0, 0);
        assert_eq!(
            sidereon_geometry_dop_result_satellites(
                one,
                0,
                ptr::null_mut(),
                0,
                &mut written,
                &mut required
            ),
            SidereonStatus::Ok
        );
        assert_eq!(required, want.satellites.len());
        assert_eq!(
            sidereon_geometry_dop_result_satellites(
                one,
                1,
                ptr::null_mut(),
                0,
                &mut written,
                &mut required
            ),
            SidereonStatus::InvalidArgument
        );
        let points = read(many);
        assert_eq!(points.len(), series.len());
        for (got, want) in points.iter().zip(&series) {
            assert_eq!(got.step_index, want.step_index);
            assert_eq!(got.dop.pdop.to_bits(), want.geometry.dop.pdop.to_bits());
        }
        sidereon_geometry_dop_result_free(one);
        sidereon_geometry_dop_result_free(many);

        // Too many samples, and an empty list of satellites that was stated.
        window.max_samples = 2;
        let mut refused = ptr::null_mut();
        assert_ne!(
            sidereon_geometry_dop_series(
                &source,
                RECEIVER.as_ptr(),
                &window,
                ptr::null(),
                &mut refused
            ),
            SidereonStatus::Ok
        );
        let mut options = filled(sidereon_geometry_dop_options_init);
        let ids = scene.satellites();
        options.explicit_satellites = ids.as_ptr();
        options.explicit_satellite_count = 0;
        assert_eq!(
            sidereon_geometry_dop_at_epoch(
                &source,
                RECEIVER.as_ptr(),
                T_RX,
                &options,
                &mut refused
            ),
            SidereonStatus::InvalidArgument
        );
        assert!(refused.is_null());

        // A satellite that is stated twice.
        let twice = [ids[0], ids[1], ids[0]];
        options.explicit_satellites = twice.as_ptr();
        options.explicit_satellite_count = twice.len();
        window.max_samples = 100;
        let mut count = 0;
        let statuses = [
            sidereon_geometry_dop_at_epoch(
                &source,
                RECEIVER.as_ptr(),
                T_RX,
                &options,
                &mut refused,
            ),
            sidereon_geometry_dop_series(
                &source,
                RECEIVER.as_ptr(),
                &window,
                &options,
                &mut refused,
            ),
            sidereon_geometry_visible_with_source(
                &source,
                twice.as_ptr(),
                twice.len(),
                RECEIVER.as_ptr(),
                T_RX,
                5.0,
                ptr::null(),
                0,
                ptr::null_mut(),
                0,
                &mut written,
                &mut count,
            ),
            sidereon_geometry_visibility_series_with_source(
                &source,
                twice.as_ptr(),
                twice.len(),
                RECEIVER.as_ptr(),
                &window,
                5.0,
                ptr::null(),
                0,
                ptr::null_mut(),
                0,
                &mut written,
                &mut count,
            ),
            sidereon_geometry_passes_with_source(
                &source,
                twice.as_ptr(),
                twice.len(),
                RECEIVER.as_ptr(),
                &window,
                5.0,
                ptr::null(),
                0,
                ptr::null_mut(),
                0,
                &mut written,
                &mut count,
            ),
        ];
        assert_eq!(statuses, [SidereonStatus::InvalidArgument; 5]);
        let text = last_message();
        assert!(text.contains("is named twice"), "{text}");
        assert!(refused.is_null());
    }
}

#[test]
fn single_observable_values_match_the_engine() {
    use sidereon_core::observables as core;
    let scene = Scene::new();
    let source = sp3_reference(&scene.sp3);
    let sat: GnssSatelliteId = scene.tokens[0].to_str().unwrap().parse().unwrap();
    let pseudorange = scene.rover[0].pseudorange_m;
    let sp3 = &scene.sp3.inner;
    let t_tx = core::pseudorange_transmit_epoch_j2000_s(sp3, sat, T_RX, pseudorange).unwrap();
    let want =
        core::pseudorange_transmit_satellite_state(sp3, sat, RECEIVER, T_RX, t_tx, true).unwrap();
    unsafe {
        let mut state = MaybeUninit::<SidereonPseudorangeTransmitState>::uninit();
        assert_eq!(
            sidereon_pseudorange_transmit_state(
                &source,
                scene.tokens[0].as_ptr(),
                RECEIVER.as_ptr(),
                T_RX,
                pseudorange,
                true,
                state.as_mut_ptr(),
            ),
            SidereonStatus::Ok
        );
        let state = state.assume_init();
        assert_eq!(state.transmit_time_j2000_s.to_bits(), t_tx.to_bits());
        assert_eq!(
            bits(&state.position_ecef_m),
            bits(&want.transmit_position_ecef_m)
        );
        assert_eq!(
            state.geometric_range_m.to_bits(),
            want.geometric_range_m.to_bits()
        );

        let carrier = sidereon_core::constants::F_L1_HZ;
        let (mut rate, mut doppler) = (0.0, 0.0);
        assert_eq!(
            sidereon_doppler_to_range_rate(1234.5, carrier, &mut rate),
            SidereonStatus::Ok
        );
        assert_eq!(
            rate.to_bits(),
            sidereon_core::velocity::doppler_to_range_rate(1234.5, carrier)
                .unwrap()
                .to_bits()
        );
        assert_eq!(
            sidereon_range_rate_to_doppler(rate, carrier, &mut doppler),
            SidereonStatus::Ok
        );
        assert_eq!(
            doppler.to_bits(),
            sidereon_core::velocity::range_rate_to_doppler(rate, carrier)
                .unwrap()
                .to_bits()
        );
        assert_eq!(
            sidereon_doppler_to_range_rate(1.0, 0.0, &mut rate),
            SidereonStatus::InvalidArgument
        );
        assert_eq!(rate, 0.0);
    }
}

#[test]
fn stated_solvers_and_strategies_match_the_engine() {
    use crate::estimation_strategy::*;
    use sidereon_core::positioning::solve_with_solver_and_policy;
    let scene = Scene::new();
    let inputs = scene.inputs();
    let source = sp3_reference(&scene.sp3);
    let core_inputs = unsafe { build_spp_solve_inputs_v3("test", &inputs) }.unwrap();
    unsafe {
        let mut plain = ptr::null_mut();
        assert_eq!(
            sidereon_solve_spp_v3(&source, &inputs, &mut plain),
            SidereonStatus::Ok
        );
        let mut rms = 0.0;
        assert_eq!(
            sidereon_spp_solution_residual_rms_m(plain, &mut rms),
            SidereonStatus::Ok
        );
        assert_eq!(rms.to_bits(), (*plain).inner.residual_rms_m().to_bits());
        sidereon_spp_solution_free(plain);

        let mut strategy = MaybeUninit::uninit();
        assert_eq!(
            sidereon_estimation_strategy_reference(
                SidereonEstimationTechnique::Spp as u32,
                strategy.as_mut_ptr(),
            ),
            SidereonStatus::Ok
        );
        let strategy = strategy.assume_init();
        let mut recipe = MaybeUninit::uninit();
        assert_eq!(
            sidereon_estimation_strategy_recipe(&strategy, recipe.as_mut_ptr()),
            SidereonStatus::Ok
        );
        let recipe: SidereonEstimationRecipe = recipe.assume_init();
        let fast = crate::ionex::SidereonNequickGArithmetic::Fast as u32;
        let want = solve_with_solver_and_policy(
            &scene.sp3.inner,
            &core_inputs,
            true,
            solver_recipe_from_c("test", recipe.solver).unwrap(),
            SolvePolicy::default(),
        )
        .unwrap();
        let mut out = ptr::null_mut();
        let status =
            sidereon_solve_spp_with_solver(&source, &inputs, recipe.solver, fast, &mut out);
        assert_eq!(taken(status, out, |out| text(&out.inner)), text(&want));
        let mut out = ptr::null_mut();
        let status = sidereon_solve_spp_with_strategy(&source, &inputs, &strategy, fast, &mut out);
        assert_eq!(status, SidereonStatus::Ok, "{}", last_message());
        sidereon_spp_solution_free(out);

        // The threshold of a ratio test is 0 or at least 1.
        let mut policy = MaybeUninit::<SidereonEstimationAmbiguityPolicy>::uninit();
        for threshold in [0.0, 1.0, 3.0] {
            assert_eq!(
                sidereon_estimation_sequential_ambiguity_policy(threshold, policy.as_mut_ptr()),
                SidereonStatus::Ok
            );
            assert_eq!((*policy.as_ptr()).ratio_threshold, threshold);
        }
        for threshold in [0.5, -1.0, f64::NAN, f64::INFINITY] {
            for status in [
                sidereon_estimation_sequential_ambiguity_policy(threshold, policy.as_mut_ptr()),
                sidereon_estimation_strategy_ambiguity_policy(
                    &strategy,
                    threshold,
                    4,
                    policy.as_mut_ptr(),
                ),
            ] {
                assert_eq!(status, SidereonStatus::InvalidArgument);
                assert!(last_message().contains("ratio_threshold must be 0 or at least 1"));
            }
        }

        // A strategy of another technique, and a solver that is none.
        let mut other = strategy;
        other.technique = SidereonEstimationTechnique::Ppp as u32;
        let mut out = ptr::null_mut();
        assert_eq!(
            sidereon_solve_spp_with_strategy(&source, &inputs, &other, fast, &mut out),
            SidereonStatus::InvalidArgument
        );
        assert_eq!(
            sidereon_solve_spp_with_solver(&source, &inputs, 999, fast, &mut out),
            SidereonStatus::InvalidArgument
        );
        assert!(out.is_null());
    }
}

#[test]
fn integrity_values_match_the_engine() {
    use crate::araim::*;
    use crate::estimation::{sidereon_residual_diagnostics, SidereonResidualDiagnostics};
    use sidereon_core::araim::AraimGeometry;
    let residuals = [0.5, -1.25, 2.0, -0.75, 0.1, 1.5];
    let weights = [1.0, 0.5, 0.25, 1.0, 2.0, 0.8];
    let p_fa = 1.0e-3;
    let want =
        sidereon_core::quality::residual_diagnostics(&residuals, Some(&weights), 4, Some(p_fa))
            .unwrap();
    let scene = Scene::new();
    let inputs = scene.inputs();
    let source = sp3_reference(&scene.sp3);
    unsafe {
        let mut out = MaybeUninit::<SidereonResidualDiagnostics>::uninit();
        let mut normalized = [0.0; 6];
        let (mut written, mut required) = (0, 0);
        assert_eq!(
            sidereon_residual_diagnostics(
                residuals.as_ptr(),
                6,
                weights.as_ptr(),
                4,
                &p_fa,
                out.as_mut_ptr(),
                normalized.as_mut_ptr(),
                6,
                &mut written,
                &mut required,
            ),
            SidereonStatus::Ok
        );
        let out = out.assume_init();
        assert_eq!((written, required), (6, 6));
        assert_eq!(bits(&normalized), bits(&want.normalized_residuals));
        assert_eq!(out.degrees_of_freedom, 2);
        assert_eq!(Some(out.worst_index), want.worst_index);
        assert_eq!(
            out.chi_square_threshold.to_bits(),
            want.chi_square_threshold.unwrap().to_bits()
        );
        assert_eq!(Some(out.consistent), want.chi_square_consistent);
        let bad = [1.0, -1.0, 1.0, 1.0, 1.0, 1.0];
        let mut refused = MaybeUninit::<SidereonResidualDiagnostics>::uninit();
        assert_eq!(
            sidereon_residual_diagnostics(
                residuals.as_ptr(),
                6,
                weights.as_ptr(),
                4,
                &p_fa,
                refused.as_mut_ptr(),
                normalized.as_mut_ptr(),
                2,
                &mut written,
                &mut required,
            ),
            SidereonStatus::InvalidArgument
        );
        let short = refused.assume_init();
        assert_eq!((short.residual_count, short.rms_m), (0, 0.0));
        assert_eq!((written, required), (0, 6));
        assert_eq!(
            sidereon_residual_diagnostics(
                residuals.as_ptr(),
                6,
                bad.as_ptr(),
                4,
                ptr::null(),
                refused.as_mut_ptr(),
                ptr::null_mut(),
                0,
                &mut written,
                &mut required,
            ),
            SidereonStatus::InvalidArgument
        );

        let mut solution = ptr::null_mut();
        assert_eq!(
            sidereon_solve_spp_v3(&source, &inputs, &mut solution),
            SidereonStatus::Ok
        );
        let mut geometry = ptr::null_mut();
        assert_eq!(
            sidereon_araim_geometry_from_spp_solution(solution, &source, T_RX, &mut geometry),
            SidereonStatus::Ok,
            "{}",
            last_message()
        );
        let core_geometry =
            AraimGeometry::from_receiver_solution(&(*solution).inner, &scene.sp3.inner, T_RX)
                .unwrap();
        let mut view = MaybeUninit::<SidereonAraimGeometry>::uninit();
        assert_eq!(
            sidereon_araim_solution_geometry_view(geometry, view.as_mut_ptr()),
            SidereonStatus::Ok
        );
        let view = view.assume_init();
        let rows = std::slice::from_raw_parts(view.rows, view.row_count);
        assert_eq!(rows.len(), core_geometry.rows.len());
        for (got, want) in rows.iter().zip(&core_geometry.rows) {
            assert_eq!(
                CStr::from_ptr(got.sat_id).to_str().unwrap(),
                want.id.to_string()
            );
            assert_eq!(got.elevation_rad.to_bits(), want.elevation_rad.to_bits());
        }

        let constellation = SidereonAraimConstellationIsm {
            system: SidereonGnssSystem::Gps as u32,
            p_const: 1.0e-4,
            default_sat: SidereonAraimSatelliteIsmModel {
                sigma_ura_m: 2.0,
                sigma_ure_m: 1.0,
                has_effective_sigma_int_m: false,
                effective_sigma_int_m: 0.0,
                has_effective_sigma_acc_m: false,
                effective_sigma_acc_m: 0.0,
                b_nom_m: 0.25,
                p_sat: 1.0e-5,
            },
        };
        let ism = SidereonAraimIsm {
            constellations: &constellation,
            constellation_count: 1,
            satellites: ptr::null(),
            satellite_count: 0,
        };
        let allocation = SidereonAraimIntegrityAllocation {
            phmi_total: 1.0e-7,
            phmi_vert: 9.8e-8,
            phmi_hor: 2.0e-9,
            pfa_vert: 3.9e-6,
            pfa_hor: 9.0e-8,
            p_threshold_unmonitored: 8.0e-8,
            p_emt: 1.0e-5,
            max_fault_order: 1,
        };
        let mut modes = ptr::null_mut();
        assert_eq!(
            sidereon_araim_enumerate_fault_modes(&view, &ism, &allocation, &mut modes),
            SidereonStatus::Ok,
            "{}",
            last_message()
        );
        assert_eq!(
            sidereon_araim_fault_hypotheses_rows(
                modes,
                ptr::null_mut(),
                0,
                &mut written,
                &mut required
            ),
            SidereonStatus::Ok
        );
        assert!(required >= rows.len(), "{required} modes");
        let count = required;
        assert_eq!(
            sidereon_araim_fault_hypotheses_excluded_satellites(
                modes,
                count,
                ptr::null_mut(),
                0,
                &mut written,
                &mut required
            ),
            SidereonStatus::InvalidArgument
        );
        sidereon_araim_fault_hypotheses_free(modes);
        sidereon_araim_solution_geometry_free(geometry);
        sidereon_spp_solution_free(solution);
    }
}

/// The receive time counts in the time scale the functions state. Without one it can
/// be in any time scale of observation files, which leaves 18 s of a contradiction
/// between GPS time and UTC unseen.
#[test]
fn precise_epochs_state_one_instant_in_the_time_scale_of_the_functions() {
    unsafe extern "C" fn no_state(
        _: *mut std::ffi::c_void,
        _: *const c_char,
        _: f64,
        _: f64,
        out: *mut SidereonEphemerisFunctionState,
    ) -> i32 {
        (*out).has_state = false;
        0
    }
    let refusal = |time_scale: Option<SidereonTimeScale>, offset_s: f64| unsafe {
        let functions = SidereonEphemerisSourceFunctions {
            state: Some(no_state),
            user_data: ptr::null_mut(),
            clock_includes_relativity: false,
            has_time_scale: time_scale.is_some(),
            time_scale: time_scale.map_or(0, |scale| scale as u32),
        };
        let mut reference = MaybeUninit::uninit();
        assert_eq!(
            sidereon_ephemeris_source_ref_v2_functions(&functions, reference.as_mut_ptr()),
            SidereonStatus::Ok
        );
        let source = reference.assume_init();
        let mut config = filled(crate::option_defaults::sidereon_ppp_float_config_v2_init);
        // 2020-06-25 04:00:00.
        let epoch = SidereonPppEpoch {
            civil: SidereonPppCivilDateTime {
                year: 2020,
                month: 6,
                day: 25,
                hour: 4,
                minute: 0,
                second: 0.0,
            },
            jd_whole: 2_459_025.5,
            jd_fraction: 4.0 / 24.0,
            t_rx_j2000_s: 646_329_600.0 + offset_s,
            observations: ptr::null(),
            observation_count: 0,
        };
        config.legacy.epochs = &epoch;
        config.legacy.epoch_count = 1;
        let clocks = [0.0];
        config.legacy.initial_state.position_m = [3_582_105.0, 532_589.0, 5_232_754.0];
        config.legacy.initial_state.clocks_m = clocks.as_ptr();
        config.legacy.initial_state.clock_count = 1;
        let mut out = ptr::null_mut();
        assert_ne!(
            sidereon_solve_ppp_float_epoch_with_source(
                (&source as *const SidereonEphemerisSourceRefV2).cast(),
                &config,
                ptr::null(),
                &mut out
            ),
            SidereonStatus::Ok
        );
        assert!(out.is_null());
        last_message().contains("instant of t_rx_j2000_s")
    };
    let gps = Some(SidereonTimeScale::Gpst);
    assert!(!refusal(gps, 0.0), "{}", last_message());
    assert!(!refusal(None, 0.0), "{}", last_message());
    assert!(!refusal(None, -18.0), "{}", last_message());
    assert!(refusal(gps, -18.0), "{}", last_message());
    assert!(refusal(gps, 1.0), "{}", last_message());
    assert!(refusal(None, 1.0), "{}", last_message());
}
