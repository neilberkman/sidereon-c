//! The defaults of the engine, the ionosphere sets of a solve and what is refused.

use super::*;
use crate::atmosphere::*;
use crate::broadcast::*;
use crate::ephemeris_source::*;
use crate::ntrip::*;
use crate::ppp::SidereonPppMeasurementWeights;
use crate::rinex::SidereonRinexObs;
use crate::solve_defaults::*;
use crate::source_positioning_tests::last_message;
use crate::sp3::*;
use crate::spp::*;
use crate::ssr::*;
use crate::static_positioning::*;
use sidereon_core::positioning::{BroadcastIonosphere, EphemerisSource, NequickGArithmeticSource};
use std::mem::MaybeUninit;

const OBS: &str = include_str!("../tests/fixtures/obs/ESBC00DNK_R_20201770000_01D_30S_MO_trim.rnx");
const NAV: &str = include_str!("../tests/fixtures/nav/ESBC00DNK_R_20201770000_01D_MN.rnx");
const SP3: &[u8] = include_bytes!("../tests/fixtures/sp3/GRG0MGXFIN_20201760000_01D_15M_ORB.SP3");

fn filled<T>(init: unsafe extern "C" fn(*mut T) -> SidereonStatus) -> T {
    let mut value = MaybeUninit::uninit();
    unsafe {
        assert_eq!(init(value.as_mut_ptr()), SidereonStatus::Ok);
        value.assume_init()
    }
}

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

/// The first epoch of the observation file, assembled over its navigation file.
struct Epoch {
    broadcast: *mut SidereonBroadcastEphemeris,
    assembled: *mut SidereonRinexSppInputs,
    inputs: SidereonSppInputsV3,
}

impl Epoch {
    fn new() -> Self {
        let obs = SidereonRinexObs {
            inner: RinexObs::parse(OBS).expect("observation file"),
        };
        let mut broadcast = ptr::null_mut();
        let mut assembled = ptr::null_mut();
        let mut inputs = MaybeUninit::uninit();
        unsafe {
            assert_eq!(
                sidereon_broadcast_ephemeris_parse_nav(NAV.as_ptr(), NAV.len(), &mut broadcast),
                SidereonStatus::Ok
            );
            assert_eq!(
                sidereon_spp_inputs_from_rinex_obs_v2(&obs, broadcast, ptr::null(), &mut assembled),
                SidereonStatus::Ok
            );
            assert_eq!(
                sidereon_rinex_spp_inputs_epoch_inputs_v3(assembled, 0, inputs.as_mut_ptr()),
                SidereonStatus::Ok
            );
            let mut inputs = inputs.assume_init();
            // Midday, where the sets differ.
            inputs.base.base.t_rx_second_of_day_s = 46_800.0;
            Self {
                broadcast,
                assembled,
                inputs,
            }
        }
    }

    fn unstated(&self) -> SidereonSppInputsV3 {
        let mut inputs = self.inputs;
        inputs.base.base.klobuchar_alpha = [0.0; 4];
        inputs.base.base.klobuchar_beta = [0.0; 4];
        inputs.galileo_nequick.present = false;
        inputs
    }

    fn reference(&self) -> SidereonEphemerisSourceRefV2 {
        let mut first = MaybeUninit::uninit();
        let mut second = MaybeUninit::uninit();
        unsafe {
            assert_eq!(
                sidereon_ephemeris_source_ref_broadcast(self.broadcast, first.as_mut_ptr()),
                SidereonStatus::Ok
            );
            assert_eq!(
                sidereon_ephemeris_source_ref_v2_init(first.as_ptr(), second.as_mut_ptr()),
                SidereonStatus::Ok
            );
            second.assume_init()
        }
    }
}

impl Drop for Epoch {
    fn drop(&mut self) {
        unsafe {
            sidereon_rinex_spp_inputs_free(self.assembled);
            sidereon_broadcast_ephemeris_free(self.broadcast);
        }
    }
}

struct Solved {
    text: String,
    models: Vec<(u32, u32)>,
}

fn solve(source: &SidereonEphemerisSourceRefV2, inputs: &SidereonSppInputsV3) -> Solved {
    let mut out = ptr::null_mut();
    unsafe {
        assert_eq!(
            sidereon_solve_spp_v3(&source.base, inputs, &mut out),
            SidereonStatus::Ok,
            "{}",
            last_message()
        );
        let mut rows = [SidereonSystemIonosphere {
            system: 99,
            model: 99,
        }; 8];
        let (mut written, mut required) = (0, 0);
        assert_eq!(
            sidereon_spp_solution_ionosphere_models(
                out,
                rows.as_mut_ptr(),
                rows.len(),
                &mut written,
                &mut required
            ),
            SidereonStatus::Ok
        );
        assert_eq!(written, required);
        let solved = Solved {
            text: format!("{:?}", (*out).inner),
            models: rows[..written]
                .iter()
                .map(|row| (row.system, row.model))
                .collect(),
        };
        sidereon_spp_solution_free(out);
        solved
    }
}

fn model_of(solved: &Solved, system: SidereonGnssSystem) -> Option<u32> {
    solved
        .models
        .iter()
        .find(|(held, _)| *held == system as u32)
        .map(|(_, model)| *model)
}

#[test]
fn a_solve_takes_the_sets_of_the_product_and_names_them() {
    let epoch = Epoch::new();
    let source = epoch.reference();
    let of_product = solve(&source, &epoch.unstated());
    let galileo = SidereonGnssSystem::Galileo;
    assert_eq!(
        model_of(&of_product, galileo),
        Some(SidereonAppliedIonosphere::NequickG as u32)
    );
    assert_eq!(
        model_of(&of_product, SidereonGnssSystem::Gps),
        Some(SidereonAppliedIonosphere::GpsKlobuchar as u32)
    );
    assert_eq!(of_product.text, solve(&source, &epoch.inputs).text);

    let mut gps_for_galileo = epoch.unstated();
    gps_for_galileo.galileo_nequick = filled(sidereon_galileo_nequick_use_gps_klobuchar);
    let gps = solve(&source, &gps_for_galileo);
    assert_eq!(
        model_of(&gps, galileo),
        Some(SidereonAppliedIonosphere::GpsKlobuchar as u32)
    );
    assert_ne!(gps.text, of_product.text);

    let mut off = epoch.unstated();
    off.base.base.ionosphere = false;
    assert!(solve(&source, &off).models.is_empty());
}

#[test]
fn a_reference_states_the_sets_of_a_solve() {
    let epoch = Epoch::new();
    let core = unsafe { &(*epoch.broadcast).inner };
    let t = epoch.inputs.base.base.t_rx_j2000_s;
    let mut source = epoch.reference();
    let read = |source: &SidereonEphemerisSourceRefV2| {
        let mut sets = MaybeUninit::uninit();
        unsafe {
            assert_eq!(
                sidereon_ephemeris_source_ionosphere_at(&source.base, t, sets.as_mut_ptr()),
                SidereonStatus::Ok,
                "{}",
                last_message()
            );
            sets.assume_init()
        }
    };
    let mut sets = read(&source);
    let expected = core.broadcast_ionosphere_at_gpst_j2000_s(t);
    assert_eq!(ionosphere_from_c("test", &sets), Ok(expected));

    let gps = filled(sidereon_klobuchar_gps_2004_01_01);
    assert_eq!(gps.alpha, KlobucharCoeffs::GPS_2004_01_01.alpha);
    assert_eq!(gps.beta, KlobucharCoeffs::GPS_2004_01_01.beta);
    sets.gps = gps;
    sets.galileo.present = false;
    sets.qzss_wide_area = gps;
    sets.navic = gps;
    source.ionosphere = &sets;
    let stated = ionosphere_from_c("test", &sets).expect("sets");
    assert_eq!(ionosphere_from_c("test", &read(&source)), Ok(stated));
    assert_eq!(stated.navic, Some(KlobucharCoeffs::GPS_2004_01_01));

    // The NavIC L1 set goes with its area, which has to be one.
    let mut l1 = sets;
    l1.navic_l1 = SidereonNavicL1Klobuchar {
        coefficients: gps,
        area: SidereonKlobucharArea {
            longitude_deg: [60.0, 100.0],
            latitude_deg: [0.0, 40.0],
        },
    };
    source.ionosphere = &l1;
    let with_l1 = ionosphere_from_c("test", &l1).expect("sets");
    assert_eq!(with_l1.navic_l1.unwrap().area.longitude_deg, [60.0, 100.0]);
    assert_eq!(ionosphere_from_c("test", &read(&source)), Ok(with_l1));
    source.ionosphere = &sets;
    for (longitude_deg, latitude_deg) in [
        ([100.0, 60.0], [0.0, 40.0]),
        ([60.0, 100.0], [0.0, f64::NAN]),
    ] {
        l1.navic_l1.area = SidereonKlobucharArea {
            longitude_deg,
            latitude_deg,
        };
        assert!(ionosphere_from_c("test", &l1).is_err());
        assert!(last_message().contains("navic_l1.area"));
    }
    l1.navic_l1.coefficients.present = false;
    assert_eq!(ionosphere_from_c("test", &l1), Ok(stated));

    // The solves over the reference follow the engine's over the same sets.
    let inputs = epoch.unstated();
    let core_inputs = unsafe { build_spp_solve_inputs_v3("test", &inputs) }.expect("inputs");
    let over = NequickGArithmeticSource::new(core.as_ref(), Default::default())
        .with_broadcast_ionosphere(stated);
    let expected = sidereon::solve_spp(
        &over,
        &core_inputs,
        inputs.base.base.with_geodetic,
        SolvePolicy::default(),
    )
    .expect("engine solve");
    let solved = solve(&source, &inputs);
    assert_eq!(solved.text, format!("{expected:?}"));
    assert_ne!(solved.text, solve(&epoch.reference(), &inputs).text);

    // Coefficients in the inputs come first.
    let of_inputs = solve(&source, &epoch.inputs);
    assert_eq!(
        of_inputs.text,
        solve(&epoch.reference(), &epoch.inputs).text
    );

    // The epochs of a file take them too.
    let obs = SidereonRinexObs {
        inner: RinexObs::parse(OBS).expect("observation file"),
    };
    unsafe {
        let mut out = ptr::null_mut();
        assert_eq!(
            sidereon_solve_spp_from_rinex_obs_with_source_v2(
                &source.base,
                &obs,
                ptr::null(),
                false,
                ptr::null(),
                &mut out
            ),
            SidereonStatus::Ok
        );
        let expected = sidereon::solve_spp_from_rinex_obs(
            &over,
            &obs.inner,
            &RinexSppOptions::default_for(&obs.inner).expect("options"),
            false,
            SolvePolicy::default(),
        )
        .expect("engine solve");
        assert_eq!(format!("{:?}", (*out).inner), format!("{expected:?}"));
        sidereon_rinex_spp_solutions_free(out);

        sets.gps.alpha[0] = f64::NAN;
        source.ionosphere = &sets;
        let mut solution = ptr::null_mut();
        let status = sidereon_solve_spp_v3(&source.base, &inputs, &mut solution);
        refused(status, "source.ionosphere.gps");
    }
    let nothing = BroadcastIonosphere::default();
    assert_ne!(nothing, stated);
    for set in [
        &mut sets.gps,
        &mut sets.beidou,
        &mut sets.qzss_wide_area,
        &mut sets.navic,
    ] {
        set.present = false;
    }
    sets.qzss_japan_area.present = false;
    assert!(ionosphere_from_c("test", &sets).is_err());
    assert!(last_message().contains("states no set"));
}

#[test]
fn a_solve_without_any_set_is_refused() {
    let epoch = Epoch::new();
    let sp3 = SidereonSp3::new(Sp3::parse(SP3).expect("SP3"));
    let mut source = MaybeUninit::uninit();
    let mut inputs = epoch.unstated();
    unsafe {
        assert_eq!(
            sidereon_ephemeris_source_ref_sp3(&sp3, source.as_mut_ptr()),
            SidereonStatus::Ok
        );
        let source = source.assume_init();
        let mut out = ptr::null_mut();
        assert_ne!(
            sidereon_solve_spp_v3(&source, &inputs, &mut out),
            SidereonStatus::Ok
        );
        assert!(last_message().contains("klobuchar"), "{}", last_message());
        // Nothing gives Galileo coefficients here, so the fast arithmetic has no use.
        inputs.base.base.klobuchar_alpha = KlobucharCoeffs::GPS_2004_01_01.alpha;
        let fast = crate::ionex::SidereonNequickGArithmetic::Fast as u32;
        refused(
            sidereon_solve_spp_v3_with_nequick_g_arithmetic(&source, &inputs, fast, &mut out),
            "nequick_g_arithmetic",
        );
        let over_product = epoch.reference();
        assert_eq!(
            sidereon_solve_spp_v3_with_nequick_g_arithmetic(
                &over_product.base,
                &inputs,
                fast,
                &mut out
            ),
            SidereonStatus::Ok
        );
        sidereon_spp_solution_free(out);

        inputs.base.base.pseudorange_code = SidereonPseudorangeCode::IonosphereFree as u32;
        refused(
            sidereon_solve_spp_v3(&source, &inputs, &mut out),
            "ionosphere must be false",
        );
    }
}

#[test]
fn a_static_solve_starts_at_the_guess_of_the_first_epoch() {
    let epoch = Epoch::new();
    let mut row = filled(sidereon_static_position_epoch_v3_init);
    row.inputs = epoch.inputs;
    let mut options = filled(sidereon_static_position_options_v2_init);
    assert_eq!(options.base.initial_position_m, [0.0; 3]);
    let guess = row.inputs.base.base.initial_guess;
    assert_ne!(guess, [0.0; 4]);
    let run = |options: &SidereonStaticPositionOptionsV2| unsafe {
        let mut out = ptr::null_mut();
        let mut error = SidereonStaticPositionErrorKind::None;
        assert_eq!(
            sidereon_solve_static_position_broadcast_v3(
                epoch.broadcast,
                &row,
                1,
                options,
                &mut error,
                &mut out
            ),
            SidereonStatus::Ok,
            "{}",
            last_message()
        );
        let text = format!("{:?}", (*out).inner);
        sidereon_static_position_solution_free(out);
        text
    };
    let unstated = run(&options);
    options.base.initial_position_m = [guess[0], guess[1], guess[2]];
    assert_eq!(unstated, run(&options));
}

#[test]
fn values_of_a_solution_are_checked_as_the_solution() {
    let epoch = Epoch::new();
    let source = epoch.reference();
    let mut solution = ptr::null_mut();
    unsafe {
        assert_eq!(
            sidereon_solve_spp_v3(&source.base, &epoch.inputs, &mut solution),
            SidereonStatus::Ok
        );
        let inner = &(*solution).inner;
        let mut values = SidereonSolutionValues {
            position_ecef_m: inner.position.as_array(),
            residuals_m: inner.residuals_m.as_ptr(),
            residual_count: inner.residuals_m.len(),
            has_pdop: true,
            pdop: inner.dop.as_ref().expect("DOP").pdop,
            has_single_clock_gdop: false,
            single_clock_gdop: 0.0,
        };
        let mut options = filled(sidereon_solution_validation_options_init);
        for limit in [1.0e-3, 1.0e3] {
            options.has_max_pdop = true;
            options.max_pdop = limit;
            let expected = sidereon_validate_receiver_solution(solution, &options);
            let expected_text = last_message();
            assert_eq!(expected == SidereonStatus::Ok, limit > 1.0);
            assert_eq!(
                sidereon_validate_solution_values(&values, &options),
                expected
            );
            if expected != SidereonStatus::Ok {
                let reason = |text: &str| text.split_once(": ").expect("reason").1.to_owned();
                assert_eq!(reason(&last_message()), reason(&expected_text));
            }
        }
        values.has_pdop = false;
        refused(sidereon_validate_solution_values(&values, &options), "rank");
        sidereon_spp_solution_free(solution);
    }
}

#[test]
fn stated_lists_are_checked() {
    let codes = [c"C1C".as_ptr(), c"C1C".as_ptr()];
    let foreign = [c"L1C".as_ptr()];
    let one = [c"C5Q".as_ptr()];
    let obs = SidereonRinexObs {
        inner: RinexObs::parse(OBS).expect("observation file"),
    };
    let epoch = Epoch::new();
    let mut options = filled(sidereon_rinex_spp_options_v3_init);
    let mut assemble = |codes: &[*const c_char], count: usize| unsafe {
        let entry = SidereonSignalPolicyEntry {
            system: SidereonGnssSystem::Galileo as u32,
            codes: codes.as_ptr(),
            code_count: count,
        };
        options.signal_policy_entries = &entry;
        options.signal_policy_entry_count = 1;
        let mut out = ptr::null_mut();
        let status =
            sidereon_spp_inputs_from_rinex_obs_v3(&obs, epoch.broadcast, &options, &mut out);
        sidereon_rinex_spp_inputs_free(out);
        status
    };
    refused(assemble(&codes, 2), "C1C twice");
    refused(assemble(&foreign, 1), "no pseudorange code");
    refused(assemble(&one, 0), "lists no code");
    assert_eq!(assemble(&one, 1), SidereonStatus::Ok);

    let weight = SidereonFdeRaimWeight {
        sat_id: c"G05".as_ptr(),
        weight: 1.0,
    };
    let same = SidereonFdeRaimWeight {
        sat_id: c"G5".as_ptr(),
        weight: 2.0,
    };
    let mode = SidereonRaimWeightsMode::BySatellite as u32;
    let read = |rows: &[SidereonFdeRaimWeight]| unsafe {
        crate::raim::raim_weights_from_c("test", mode, rows.as_ptr(), rows.len())
    };
    assert!(read(&[weight]).is_ok());
    refused(read(&[weight, same]).expect_err("twice"), "more than once");

    let position = SidereonRtkArcPositionEntry {
        id: c"G05".as_ptr(),
        pos: [1.0, 2.0, 3.0],
    };
    let read = |rows: *const SidereonRtkArcPositionEntry, count| unsafe {
        rtk_receiver_positions_from_c("test", rows, count, "base_satellite_positions")
    };
    assert_eq!(read(ptr::null(), 0).expect("left out").len(), 0);
    assert_eq!(read(&position, 1).expect("one").len(), 1);
    refused(
        read(&position, 0).expect_err("empty"),
        "base_satellite_positions",
    );
}

#[test]
fn indices_of_the_atmosphere_are_required() {
    let mut input = sidereon_atmosphere_input_default();
    input.year = 2024;
    input.doy = 100;
    input.alt_km = 400.0;
    let mut out = SidereonAtmosphereOutput {
        density_kg_m3: 0.0,
        temperature_k: 0.0,
    };
    let reference = sidereon_atmosphere_reference_indices();
    assert_eq!(
        [reference.f107, reference.f107a, reference.ap],
        [DEFAULT_F107, DEFAULT_F107A, DEFAULT_AP]
    );
    unsafe {
        assert_eq!(
            sidereon_atmosphere_nrlmsise00(&input, &mut out),
            SidereonStatus::InvalidArgument
        );
        input.f107 = reference.f107;
        input.f107a = reference.f107a;
        assert_eq!(
            sidereon_atmosphere_nrlmsise00(&input, &mut out),
            SidereonStatus::InvalidArgument
        );
        input.ap = reference.ap;
        assert_eq!(
            sidereon_atmosphere_nrlmsise00(&input, &mut out),
            SidereonStatus::Ok
        );
    }
    assert!(out.density_kg_m3 > 0.0);
}

#[test]
fn defaults_are_those_of_the_engine() {
    use sidereon_core::astro::almanac as core;
    let almanac = sidereon_almanac_search_defaults();
    assert_eq!(
        [
            almanac.step_seconds,
            almanac.transit_step_seconds,
            almanac.time_tolerance_seconds
        ],
        [
            core::DEFAULT_STEP_SECONDS,
            core::DEFAULT_TRANSIT_STEP_SECONDS,
            core::DEFAULT_TIME_TOLERANCE_SECONDS
        ]
    );
    assert_eq!(sidereon_standard_magnitude_range_km(), 1000.0);
    for version in [
        sidereon_oem_default_version(),
        sidereon_opm_default_version(),
        sidereon_tdm_default_version(),
    ] {
        assert_eq!(unsafe { CStr::from_ptr(version) }, c"2.0");
    }
    let gga = filled(sidereon_ntrip_gga_position_init);
    assert_eq!(
        (gga.fix_quality, gga.num_satellites, gga.hdop),
        (1, 10, 1.0)
    );

    let mut weights = SidereonPppMeasurementWeights {
        code: 9.0,
        phase: 9.0,
        elevation_weighting: false,
    };
    unsafe {
        assert_eq!(
            sidereon_ppp_measurement_weights_from_sigmas(0.5, 0.004, true, &mut weights),
            SidereonStatus::Ok
        );
        assert_eq!(
            (weights.code, weights.phase, weights.elevation_weighting),
            (2.0, 250.0, true)
        );
        assert_eq!(
            sidereon_ppp_measurement_weights_from_sigmas(0.0, 0.004, true, &mut weights),
            SidereonStatus::InvalidArgument
        );
        assert_eq!(weights.code, 0.0);

        let mut merge = filled(sidereon_sp3_merge_options_init);
        assert_eq!(
            sidereon_sp3_merge_options_validate(&merge),
            SidereonStatus::Ok
        );
        merge.position_tolerance_m = f64::NAN;
        refused(
            sidereon_sp3_merge_options_validate(&merge),
            "sidereon_sp3_merge_options_validate",
        );
    }
}

#[test]
fn the_store_states_how_old_a_correction_may_be() {
    let epoch = Epoch::new();
    unsafe {
        let mut store = ptr::null_mut();
        let point = SidereonSsrReferencePoint::AntennaPhaseCenter as u32;
        assert_eq!(
            sidereon_ssr_store_new(point, &mut store),
            SidereonStatus::Ok
        );
        let mut staleness = 0.0;
        assert_eq!(
            sidereon_ssr_store_staleness_s(store, &mut staleness),
            SidereonStatus::Ok
        );
        assert_eq!(staleness, 90.0);
        assert_eq!(
            sidereon_ssr_store_set_staleness_s(store, 45.0),
            SidereonStatus::Ok
        );
        refused(
            sidereon_ssr_store_set_staleness_s(store, -1.0),
            "staleness_s",
        );
        let mut reference = MaybeUninit::uninit();
        assert_eq!(
            sidereon_ephemeris_source_ref_ssr_with_store_staleness(
                epoch.broadcast,
                store,
                0,
                false,
                0,
                0,
                reference.as_mut_ptr()
            ),
            SidereonStatus::Ok
        );
        assert_eq!(reference.assume_init().ssr_staleness_s, 45.0);
        sidereon_ssr_store_free(store);
    }
}

#[test]
fn a_broadcast_model_gives_the_delay_at_an_instant() {
    use sidereon_core::astro::time::{Instant, JulianDateSplit, TimeScale};
    use sidereon_core::atmosphere::{ionosphere_delay, GalileoNequickCoeffs, IonoModel};
    let receiver = SidereonGeodetic {
        lat_rad: 0.4,
        lon_rad: 1.0,
        height_m: 0.0,
    };
    let coefficients = GalileoNequickCoeffs {
        ai0: 90.0,
        ai1: 0.1,
        ai2: 0.01,
    };
    let none = SidereonKlobucharAlphaBeta {
        present: false,
        alpha: [0.0; 4],
        beta: [0.0; 4],
    };
    let galileo = SidereonGalileoNequickCoeffs {
        present: true,
        ai0: 90.0,
        ai1: 0.1,
        ai2: 0.01,
    };
    let klobuchar = filled(sidereon_klobuchar_gps_2004_01_01);
    let mut absent = galileo;
    absent.present = false;
    let delay = |scale, seconds_from_midnight: f64, model| {
        let split = JulianDateSplit::new(2_458_849.5, seconds_from_midnight / 86_400.0).unwrap();
        let epoch = Instant::from_julian_date(scale, split);
        let stated = crate::rinex_clock::instant_to_clock_epoch(&epoch);
        let mut out = f64::NAN;
        let status = unsafe {
            sidereon_broadcast_ionosphere_delay_m(
                &receiver,
                0.7,
                0.5,
                &stated,
                1_575_420_000.0,
                &model,
                &mut out,
            )
        };
        (status, out, epoch)
    };
    let of = |klobuchar, galileo_nequick| SidereonBroadcastIonosphereModel {
        klobuchar,
        galileo_nequick,
    };
    let utc = delay(TimeScale::Utc, -6.0, of(none, galileo));
    let gpst = delay(TimeScale::Gpst, 12.0, of(none, galileo));
    assert_eq!((utc.0, gpst.0), (SidereonStatus::Ok, SidereonStatus::Ok));
    assert_eq!(utc.1.to_bits(), gpst.1.to_bits());
    let site = sidereon_core::Wgs84Geodetic::new(0.4, 1.0, 0.0).unwrap();
    let expected = |epoch, model| {
        ionosphere_delay(site, 0.7, 0.5, epoch, 1_575_420_000.0, &model).expect("delay")
    };
    assert_eq!(
        utc.1.to_bits(),
        expected(utc.2, IonoModel::GalileoNequickG(coefficients)).to_bits()
    );
    let of_klobuchar = delay(TimeScale::Gpst, 50_400.0, of(klobuchar, absent));
    assert_eq!(of_klobuchar.0, SidereonStatus::Ok);
    let params = sidereon_core::atmosphere::KlobucharParams {
        alpha: klobuchar.alpha,
        beta: klobuchar.beta,
    };
    assert_eq!(
        of_klobuchar.1.to_bits(),
        expected(of_klobuchar.2, IonoModel::Klobuchar(params)).to_bits()
    );
    for model in [of(klobuchar, galileo), of(none, absent)] {
        let (status, out, _) = delay(TimeScale::Gpst, 12.0, model);
        refused(status, "exactly one set");
        assert_eq!(out, 0.0);
    }
}

#[test]
fn an_area_of_a_set_contains_a_receiver_or_not() {
    let place = |lat: f64, lon: f64| SidereonGeodetic {
        lat_rad: lat.to_radians(),
        lon_rad: lon.to_radians(),
        height_m: 0.0,
    };
    let mut area = SidereonKlobucharArea {
        longitude_deg: [60.0, 100.0],
        latitude_deg: [0.0, 40.0],
    };
    let mut inside = false;
    for (receiver, expected) in [(place(13.0, 77.6), true), (place(50.0, 77.6), false)] {
        let status = unsafe { sidereon_klobuchar_area_contains(&area, &receiver, &mut inside) };
        assert_eq!((status, inside), (SidereonStatus::Ok, expected));
    }
    let receiver = place(13.0, 77.6);
    area.latitude_deg = [40.0, 0.0];
    inside = true;
    let status = unsafe { sidereon_klobuchar_area_contains(&area, &receiver, &mut inside) };
    refused(status, "area.latitude_deg");
    assert!(!inside);
}
