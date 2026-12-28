//! Options and accessors whose effect shows only in a solve.

use super::*;
use crate::option_defaults::*;
use crate::precise_artifact::*;
use crate::rtk::*;
use crate::solve::*;
use crate::sp3::*;
use crate::spp::*;
use sidereon_core::positioning::EphemerisSource;

const SP3: &[u8] = include_bytes!("../tests/fixtures/sp3/GRG0MGXFIN_20201760000_01D_15M_ORB.SP3");
const STATION: [f64; 3] = [3_582_105.0, 532_589.0, 5_232_754.0];

unsafe fn init<T>(function: unsafe extern "C" fn(*mut T) -> SidereonStatus) -> T {
    let mut out = std::mem::MaybeUninit::uninit();
    assert_eq!(function(out.as_mut_ptr()), SidereonStatus::Ok);
    out.assume_init()
}

#[track_caller]
fn ok(status: SidereonStatus) {
    let mut message = [0u8; 512];
    let length = unsafe { sidereon_last_error_message(message.as_mut_ptr().cast(), message.len()) };
    assert_eq!(
        status,
        SidereonStatus::Ok,
        "{}",
        String::from_utf8_lossy(&message[..length])
    );
}

fn range_m(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// The GPS satellites of `source` above the station at `t`, with ranges that are
/// good to a few hundred metres.
fn ranges(source: &dyn EphemerisSource, t: f64) -> Vec<(CString, f64)> {
    (1..=32)
        .filter_map(|prn| {
            let satellite = GnssSatelliteId::new(GnssSystem::Gps, prn).expect("GPS satellite");
            let (position, clock_s) = source.position_clock_at_j2000_s(satellite, t - 0.075)?;
            let range = range_m(position, STATION);
            let up: f64 = (0..3)
                .map(|i| (position[i] - STATION[i]) * STATION[i])
                .sum::<f64>()
                / range
                / range_m(STATION, [0.0; 3]);
            (up > 0.15).then(|| {
                let token = CString::new(satellite.to_string()).expect("token");
                (token, range - 299_792_458.0 * clock_s)
            })
        })
        .collect()
}

fn observations(ranges: &[(CString, f64)]) -> Vec<SidereonObservation> {
    ranges
        .iter()
        .map(|(token, pseudorange_m)| SidereonObservation {
            sat_id: token.as_ptr(),
            pseudorange_m: *pseudorange_m,
        })
        .collect()
}

/// The solutions name the satellites whose state lies after the last record.
#[test]
fn solutions_name_extrapolated_satellites() {
    use crate::extrapolation::*;
    use crate::velocity::*;
    unsafe {
        let mut sp3 = ptr::null_mut();
        ok(sidereon_sp3_load(SP3.as_ptr(), SP3.len(), &mut sp3));
        let last = *(*sp3)
            .inner
            .epochs_j2000_seconds()
            .last()
            .expect("the last epoch");
        for (t, extrapolated) in [(last - 600.0, false), (last + 300.0, true)] {
            let ranges = ranges(&(*sp3).inner, t);
            assert!(ranges.len() >= 5, "{}", ranges.len());
            let observations = observations(&ranges);
            let mut inputs = init(sidereon_spp_inputs_init);
            inputs.observations = observations.as_ptr();
            inputs.observation_count = observations.len();
            inputs.t_rx_j2000_s = t;
            inputs.day_of_year = 176.0;
            inputs.initial_guess = [STATION[0], STATION[1], STATION[2], 0.0];
            inputs.ionosphere = false;
            inputs.troposphere = false;
            let mut solution = ptr::null_mut();
            ok(sidereon_solve_spp(sp3, &inputs, &mut solution));
            let used: Vec<String> = (&*solution)
                .inner
                .used_sats
                .iter()
                .map(ToString::to_string)
                .collect();

            let rates: Vec<SidereonVelocityObservation> = ranges
                .iter()
                .map(|(token, _)| SidereonVelocityObservation {
                    sat_id: token.as_ptr(),
                    value: 100.0,
                    carrier_hz: 1_575.42e6,
                    sat_clock_drift_s_s: 0.0,
                })
                .collect();
            let options = init(sidereon_velocity_options_init);
            let mut velocity = ptr::null_mut();
            ok(sidereon_solve_velocity(
                sp3,
                rates.as_ptr(),
                rates.len(),
                STATION.as_ptr(),
                t,
                &options,
                &mut velocity,
            ));
            let all: Vec<String> = ranges
                .iter()
                .map(|(token, _)| token.to_str().expect("text").to_owned())
                .collect();

            let names = |copy: &dyn Fn(
                *mut SidereonSatelliteToken,
                usize,
                *mut usize,
                *mut usize,
            ) -> SidereonStatus| {
                let mut tokens = [satellite_token_from_text(""); 32];
                let (mut written, mut required) = (0, 0);
                ok(copy(
                    tokens.as_mut_ptr(),
                    tokens.len(),
                    &mut written,
                    &mut required,
                ));
                assert_eq!(written, required);
                tokens[..written]
                    .iter()
                    .map(|token| {
                        CStr::from_ptr(token.bytes.as_ptr().cast())
                            .to_str()
                            .expect("text")
                            .to_owned()
                    })
                    .collect::<Vec<_>>()
            };
            let from_position = names(&|out, len, written, required| {
                sidereon_spp_solution_extrapolated_sat_ids(solution, out, len, written, required)
            });
            let from_velocity = names(&|out, len, written, required| {
                sidereon_velocity_solution_extrapolated_sat_ids(
                    velocity, out, len, written, required,
                )
            });
            if extrapolated {
                assert_eq!(from_position, used);
                assert_eq!(from_velocity, all);
            } else {
                assert!(from_position.is_empty() && from_velocity.is_empty());
            }
            sidereon_velocity_solution_free(velocity);
            sidereon_spp_solution_free(solution);
        }

        // An artifact follows its own setting.
        let bytes = (*sp3)
            .inner
            .precise_interpolant_store_bytes()
            .expect("artifact");
        let mut error = SidereonPreciseInterpolantArtifactErrorKind::None;
        let mut artifact = ptr::null_mut();
        ok(sidereon_precise_interpolant_artifact_open_owned(
            bytes.as_ptr(),
            bytes.len(),
            &mut error,
            &mut artifact,
        ));
        let predicts = |artifact: *mut SidereonPreciseInterpolantArtifact| {
            observables_predict(
                &(*artifact).inner,
                GnssSatelliteId::new(GnssSystem::Gps, 1).expect("G01"),
                STATION,
                last + 300.0,
                PredictOptions::default(),
            )
            .is_ok()
        };
        assert!(!predicts(artifact));
        for extrapolate in [true, false] {
            ok(sidereon_precise_interpolant_artifact_set_extrapolation(
                artifact,
                extrapolate,
            ));
            assert_eq!(predicts(artifact), extrapolate);
        }
        sidereon_precise_interpolant_artifact_free(artifact);
        sidereon_sp3_free(sp3);
    }
}

/// An SBAS solve corrects the ionosphere exactly when its inputs ask for it.
#[test]
fn sbas_solve_takes_the_stated_ionosphere() {
    use crate::sbas::*;
    unsafe {
        let nav = include_bytes!("../tests/fixtures/nav/ESBC00DNK_R_20201770000_01D_MN.rnx");
        let mut broadcast = ptr::null_mut();
        ok(crate::broadcast::sidereon_broadcast_ephemeris_parse_nav(
            nav.as_ptr(),
            nav.len(),
            &mut broadcast,
        ));
        let store = SidereonSbasCorrectionStore {
            inner: sidereon_core::sbas::SbasCorrectionStore::new(),
        };
        // 12:00 on 2020-06-25, in the middle of the navigation data.
        let t = 646_358_400.0;
        let ranges = ranges((*broadcast).inner.as_ref(), t);
        let observations = observations(&ranges);
        let mut inputs = init(sidereon_spp_inputs_init);
        inputs.observations = observations.as_ptr();
        inputs.observation_count = observations.len();
        inputs.t_rx_j2000_s = t;
        inputs.t_rx_second_of_day_s = 43_200.0;
        inputs.day_of_year = 177.0;
        inputs.initial_guess = [STATION[0], STATION[1], STATION[2], 0.0];
        inputs.klobuchar_alpha = [1.0e-8, 0.0, 0.0, 0.0];
        inputs.klobuchar_beta = [9.0e4, 0.0, 0.0, 0.0];
        let epoch = SidereonExactEpoch {
            inner: sidereon_core::astro::time::ExactEpoch::new(646_358_400, 0)
                .expect("exact epoch"),
        };
        let mut solve = |store: &SidereonSbasCorrectionStore, ionosphere: bool| {
            inputs.ionosphere = ionosphere;
            let mut wide = init(sidereon_spp_inputs_v2_init);
            wide.base = inputs;
            let models = default_spp_model_options();
            let mode = SidereonSbasSolveMode::MixedAugmentation as u32;
            let geo = c"S20".as_ptr();
            let mut solutions = [ptr::null_mut(); 4];
            ok(sidereon_solve_broadcast(
                broadcast,
                &inputs,
                &mut solutions[0],
            ));
            ok(sidereon_sbas_solve_broadcast(
                broadcast,
                store,
                geo,
                mode,
                &inputs,
                &mut solutions[1],
            ));
            ok(sidereon_sbas_solve_broadcast_at_exact_epoch(
                broadcast,
                store,
                geo,
                mode,
                &inputs,
                &epoch,
                &mut solutions[2],
            ));
            ok(sidereon_sbas_solve_broadcast_v2_with_models_at_exact_epoch(
                broadcast,
                store,
                geo,
                mode,
                &wide,
                &models,
                &epoch,
                &mut solutions[3],
            ));
            solutions.map(|solution| {
                let position = (&*solution).inner.position;
                sidereon_spp_solution_free(solution);
                [position.x_m, position.y_m, position.z_m]
            })
        };
        // A store without corrections leaves the broadcast solve as it is.
        let (with, without) = (solve(&store, true), solve(&store, false));
        for (with, without) in with.iter().zip(&without) {
            assert!(range_m(*with, *without) > 0.1);
        }
        for solutions in [with, without] {
            for position in &solutions[1..] {
                assert!(range_m(*position, solutions[0]) < 1.0e-6, "{solutions:?}");
            }
        }

        // A usable grid is not taken where the inputs decline the correction.
        let store = sbas_mask_c_tests::store_with_grid(2111, 388_800.0);
        let mut usable = false;
        ok(sidereon_sbas_store_has_usable_iono_grid(
            &store,
            c"S20".as_ptr(),
            t,
            &mut usable,
        ));
        assert!(usable);
        for position in solve(&store, false) {
            assert!(range_m(position, without[0]) < 1.0e-6, "{position:?}");
        }
        crate::broadcast::sidereon_broadcast_ephemeris_free(broadcast);
    }
}

/// One satellite slips in the last epoch. The part of one epoch stays only where
/// the caller asks for parts of that length.
#[test]
fn rtk_arcs_take_the_least_length_of_an_ambiguity_part() {
    const WAVELENGTH_M: f64 = 0.190_293_672_798_365;
    let base = [-2_700_000.0, -4_300_000.0, 3_850_000.0];
    let rover = [base[0] + 12.0, base[1] - 7.0, base[2] + 5.0];
    let satellites: [(&CStr, [f64; 3], f64); 7] = [
        (c"G01", [15.0e6, 7.0e6, 21.0e6], 0.0),
        (c"G02", [-12.0e6, 18.0e6, 19.0e6], 4.0),
        (c"G03", [20.0e6, -10.0e6, 17.0e6], -7.0),
        (c"G04", [-19.0e6, -13.0e6, 20.0e6], 9.0),
        (c"G05", [9.0e6, 22.0e6, 16.0e6], -3.0),
        (c"G06", [-20.0e6, -16.0e6, 7.0e6], 2.0),
        (c"G07", [3.0e6, -24.0e6, 10.0e6], 5.0),
    ];
    let observe = |receiver: [f64; 3], slipped: bool| {
        satellites.map(|(token, position, cycles)| {
            let range = range_m(position, receiver);
            let slip = slipped && token == c"G07";
            let cycles = if receiver == base { 0.0 } else { cycles };
            SidereonRtkArcObservation {
                sat_id: token.as_ptr(),
                ambiguity_id: token.as_ptr(),
                code_m: range,
                phase_m: range + (cycles + if slip { 6.0 } else { 0.0 }) * WAVELENGTH_M,
                has_lli: slip,
                lli: i32::from(slip) as _,
            }
        })
    };
    let positions = satellites.map(|(token, pos, _)| SidereonRtkArcPositionEntry {
        id: token.as_ptr(),
        pos,
    });
    let entries = |value: f64| {
        satellites.map(|(token, _, _)| SidereonRtkFloatMapEntry {
            id: token.as_ptr(),
            value,
        })
    };
    let (wavelengths, offsets) = (entries(WAVELENGTH_M), entries(0.0));
    let at_base = observe(base, false);
    let at_rover = [observe(rover, false), observe(rover, true)];
    let epochs: Vec<SidereonRtkArcEpochV2> = [0, 0, 0, 1]
        .into_iter()
        .map(|k: usize| SidereonRtkArcEpochV2 {
            legacy: SidereonRtkArcEpoch {
                base: at_base.as_ptr(),
                base_count: at_base.len(),
                rover: at_rover[k].as_ptr(),
                rover_count: at_rover[k].len(),
                satellite_positions: positions.as_ptr(),
                satellite_position_count: positions.len(),
                base_satellite_positions: ptr::null(),
                base_satellite_position_count: 0,
                rover_satellite_positions: ptr::null(),
                rover_satellite_position_count: 0,
                has_velocity_mps: false,
                velocity_mps: [0.0; 3],
                has_prediction_time: false,
                prediction_time_s: 0.0,
            },
            has_prediction_epoch: false,
            prediction_epoch: ptr::null(),
        })
        .collect();
    unsafe {
        let mut config = init(sidereon_rtk_static_arc_config_init);
        config.arc.base_m = base;
        config.arc.wavelengths_m = wavelengths.as_ptr();
        config.arc.wavelength_count = wavelengths.len();
        config.arc.offsets_m = offsets.as_ptr();
        config.arc.offset_count = offsets.len();
        let arc = |least: usize| {
            let mut out = ptr::null_mut();
            ok(sidereon_solve_rtk_arc_v3(
                epochs.as_ptr(),
                epochs.len(),
                &config.arc,
                least,
                &mut out,
            ));
            let inner = (&*out).inner.clone();
            sidereon_rtk_arc_solution_free(out);
            inner
        };
        let static_arc = |least: usize| {
            let mut out = ptr::null_mut();
            ok(sidereon_solve_static_rtk_arc_v3(
                epochs.as_ptr(),
                epochs.len(),
                &config,
                least,
                &mut out,
            ));
            let inner = (&*out).inner.clone();
            sidereon_rtk_static_arc_solution_free(out);
            inner
        };
        // A satellite that the rover or the base of one epoch names twice.
        let doubled: Vec<_> = at_base.iter().chain(&at_base[..1]).copied().collect();
        for at_rover in [true, false] {
            let mut epochs = epochs.clone();
            let epoch = &mut epochs[1].legacy;
            if at_rover {
                (epoch.rover, epoch.rover_count) = (doubled.as_ptr(), doubled.len());
            } else {
                (epoch.base, epoch.base_count) = (doubled.as_ptr(), doubled.len());
            }
            let (mut out, mut static_out) = (ptr::null_mut(), ptr::null_mut());
            for status in [
                sidereon_solve_rtk_arc_v2(epochs.as_ptr(), epochs.len(), &config.arc, &mut out),
                sidereon_solve_static_rtk_arc_v2(
                    epochs.as_ptr(),
                    epochs.len(),
                    &config,
                    &mut static_out,
                ),
            ] {
                assert_eq!(status, SidereonStatus::InvalidArgument);
                let text = crate::source_positioning_tests::last_message();
                assert!(text.contains("twice in one epoch"), "{text}");
            }
            assert!(out.is_null() && static_out.is_null());
        }

        // The default leaves a part of one epoch out.
        let (mut v2, mut static_v2) = (ptr::null_mut(), ptr::null_mut());
        ok(sidereon_solve_rtk_arc_v2(
            epochs.as_ptr(),
            epochs.len(),
            &config.arc,
            &mut v2,
        ));
        ok(sidereon_solve_static_rtk_arc_v2(
            epochs.as_ptr(),
            epochs.len(),
            &config,
            &mut static_v2,
        ));
        let least = SIDEREON_DEFAULT_RTK_MIN_AMBIGUITY_EPOCHS;
        assert!(least > 1);
        assert!(arc(least) == (*v2).inner);
        assert!(static_arc(least) == (*static_v2).inner);
        assert!(arc(1) != (*v2).inner);
        assert!(static_arc(1) != (*static_v2).inner);
        sidereon_rtk_arc_solution_free(v2);
        sidereon_rtk_static_arc_solution_free(static_v2);
    }
}
