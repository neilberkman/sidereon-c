use std::collections::BTreeMap;

use sidereon_core::araim::{
    araim_detailed, araim_with_algorithm, AraimAlgorithm, AraimGeometry, AraimRow,
    ConstellationIsm, FaultModeStatus, IntegrityAllocation, Ism, SatelliteIsmModel,
};
use sidereon_core::astro::attitude::gnss::{
    gnss_attitude_with_turn_timing, AttitudeMode, AttitudeTrajectory, GnssAttitudeEvaluation,
    GnssAttitudeLaw, GnssBlock, OrbitAttitudeTrajectory, OrekitGnssAttitudeProvider, TurnTiming,
};
use sidereon_core::astro::bodies::sun_moon::sun_moon_gcrs_at_tdb_seconds;
use sidereon_core::astro::error::PropagationError;
use sidereon_core::astro::events::eclipse::{
    orekit_earth_lighting_ratio_m, orekit_earth_moon_lighting_ratio_m,
    orekit_earth_moon_shadow_fraction_m, orekit_moon_lighting_ratio_m, EarthShadowModel,
};
use sidereon_core::astro::forces::{IcgemGravityField, SolarRadiationPressure, TwoBodyGravity};
use sidereon_core::astro::frames::iau2006::Iau2006Rotation;
use sidereon_core::astro::frames::transforms::{
    gcrs_to_mean_of_date_vector, itrs_to_topocentric_skyfield, mean_of_date_to_gcrs_vector,
    GeodeticStationKm,
};
use sidereon_core::astro::frames::{
    EarthOrientation, EarthOrientationProvider, Iers2010EarthOrientationProvider, Iers2010EopSample,
};
use sidereon_core::astro::math::least_squares::{NetlibNumerics, SolveOptions};
use sidereon_core::astro::propagator::analytic::{
    brouwer_lyddane_mean_elements_with_orekit_terms,
    brouwer_lyddane_osculating_elements_with_orekit_terms, BrouwerLyddanePropagator,
    CircularElements, EcksteinHechlerPropagator, KeplerianElements, MeanConversionOptions,
    ZonalHarmonics,
};
use sidereon_core::astro::propagator::{
    propagate_variational, ForceModelKind, IntegrationMethod, IntegratorKind, IntegratorOptions,
    PropagationContext, StatePropagator, VariationalEpoch, VariationalEquations,
};
use sidereon_core::astro::state::CartesianState;
use sidereon_core::astro::time::scales::TimeScales;
use sidereon_core::astro::time::{j2000_seconds, Instant, RtklibEpoch, TimeScale};
use sidereon_core::ephemeris::{BroadcastEphemeris, Sp3};
use sidereon_core::frame::Wgs84Geodetic;
use sidereon_core::geometry::{dop_rtklib, try_azimuth_elevation_rtklib, LineOfSight};
use sidereon_core::orbit::{
    fit_gcrs_trust_region, position_velocity_gcrs_at_offset, CalendarEpoch, Elements, Model,
};
use sidereon_core::orbit_determination::{
    fit_inertial_orbit_parameters, fit_inertial_orbit_parameters_with_formal_covariance,
    fit_sp3_ecef_orbit_parameters_with_formal_covariance, InertialPositionSample,
    NormalizedQrOptions, OrbitParameterEstimator, OrbitParameterFitOptions,
};
use sidereon_core::orbit_scoring::{
    score_orbit_with_earth_orientation, score_orbit_with_hermite_reference, tnw_components,
    OrbitScoreOptions, OrbitTrajectory, TrajectorySample, TriadVelocity,
};
use sidereon_core::positioning::{
    solve_rtklib, Corrections, KlobucharCoeffs, Observation, PseudorangeCode, RtklibFaultExclusion,
    RtklibSppOptions, RtklibSppSolution, SolveInputs,
};
use sidereon_core::quality::{
    chi2_inv_accurate, chi2_inv_cephes, chi2_isf_accurate, chi2_isf_cephes,
};
use sidereon_core::rinex::observations::{pseudoranges, RinexObs, SignalPolicy};
use sidereon_core::tides::{ocean_tide_loading_rtklib, OceanLoadingBlq};
use sidereon_core::{GnssSatelliteId, GnssSystem};
use valgen::{bits, c_string, header_end, header_start, read, read_bytes, tests_path};

const GUARD: &str = "SIDEREON_REFERENCE_MODELS_PINS_H";

fn emit_u64_array(name: &str, values: impl IntoIterator<Item = f64>) {
    let items: Vec<_> = values.into_iter().map(bits).collect();
    println!(
        "static const uint64_t REF_{name}[{}] = {{ {} }};",
        items.len(),
        items.join(", ")
    );
}

fn emit_u32_array(name: &str, values: &[u32]) {
    let items: Vec<_> = values.iter().map(ToString::to_string).collect();
    println!(
        "static const uint32_t REF_{name}[{}] = {{ {} }};",
        items.len(),
        items.join(", ")
    );
}

fn emit_str_array(name: &str, values: &[String]) {
    let items: Vec<_> = values.iter().map(|s| c_string(s)).collect();
    println!(
        "static const char *const REF_{name}[{}] = {{ {} }};",
        items.len(),
        items.join(", ")
    );
}

fn attitude_mode_code(mode: AttitudeMode) -> u32 {
    match mode {
        AttitudeMode::Nominal => 0,
        AttitudeMode::NoonTurn => 1,
        AttitudeMode::MidnightTurn => 2,
        AttitudeMode::Shadow => 3,
        AttitudeMode::OrbitNormal => 4,
        AttitudeMode::ModifiedYawSteering => 5,
        other => panic!("unexpected AttitudeMode: {other:?}"),
    }
}

fn fault_mode_status_code(status: FaultModeStatus) -> u32 {
    match status {
        FaultModeStatus::Monitored => 0,
        FaultModeStatus::Unmonitorable => 1,
        FaultModeStatus::RemovedInAllocation => 2,
        other => panic!("unexpected FaultModeStatus: {other:?}"),
    }
}

fn eval_values(e: &GnssAttitudeEvaluation) -> [f64; 22] {
    let (d, y, b) = e
        .dyb
        .map_or(([0.0; 3], [0.0; 3], [0.0; 3]), |dyb| (dyb.d, dyb.y, dyb.b));
    [
        e.yaw_rad,
        e.nominal_yaw_rad.unwrap_or(0.0),
        e.beta_rad,
        e.orbit_angle_rad.unwrap_or(0.0),
        e.body_x[0],
        e.body_x[1],
        e.body_x[2],
        e.body_y[0],
        e.body_y[1],
        e.body_y[2],
        e.body_z[0],
        e.body_z[1],
        e.body_z[2],
        d[0],
        d[1],
        d[2],
        y[0],
        y[1],
        y[2],
        b[0],
        b[1],
        b[2],
    ]
}

fn emit_rtklib_spp(prefix: &str, sol: &RtklibSppSolution) {
    emit_u64_array(
        &format!("{prefix}_SCALARS"),
        sol.position_m
            .into_iter()
            .chain([sol.gps_clock_s])
            .chain(sol.inter_system_clock_s)
            .chain([sol.chi_square])
            .chain([
                sol.dop.gdop,
                sol.dop.pdop,
                sol.dop.hdop,
                sol.dop.vdop,
                sol.dop.tdop,
            ]),
    );
    println!("#define REF_{prefix}_ITERS {}", sol.iterations);
    println!(
        "#define REF_{prefix}_USED_COUNT {}",
        sol.used_satellites.len()
    );
    let sats: Vec<String> = sol
        .used_satellites
        .iter()
        .map(ToString::to_string)
        .collect();
    emit_str_array(&format!("{prefix}_USED_SATS"), &sats);
    emit_u64_array(&format!("{prefix}_RES"), sol.residuals_m.iter().copied());
    emit_u64_array(&format!("{prefix}_VAR"), sol.variances_m2.iter().copied());
    match sol.excluded {
        Some(sat) => {
            println!("#define REF_{prefix}_HAS_EXCLUDED 1");
            println!(
                "#define REF_{prefix}_EXCLUDED_SAT {}",
                c_string(&sat.to_string())
            );
        }
        None => {
            println!("#define REF_{prefix}_HAS_EXCLUDED 0");
            println!("#define REF_{prefix}_EXCLUDED_SAT \"\"");
        }
    }
}

fn rtklib_section() {
    let e0 = RtklibEpoch::new(646_272_000, 0.25).unwrap();
    let e1 = e0.checked_add_seconds(1.875).unwrap();
    let e_civil = RtklibEpoch::from_civil(2020, 6, 25, 0, 0, 12.5).unwrap();
    let e_near = RtklibEpoch::new(100, 0.0)
        .unwrap()
        .checked_add_seconds(-1.0e-30)
        .unwrap();

    println!("#define REF_RTK_E0_WHOLE INT64_C({})", e0.parts().0);
    println!("#define REF_RTK_E0_FRAC {}", bits(e0.parts().1));
    println!("#define REF_RTK_E1_WHOLE INT64_C({})", e1.parts().0);
    println!("#define REF_RTK_E1_FRAC {}", bits(e1.parts().1));
    println!(
        "#define REF_RTK_ECIVIL_WHOLE INT64_C({})",
        e_civil.parts().0
    );
    println!("#define REF_RTK_ECIVIL_FRAC {}", bits(e_civil.parts().1));
    println!(
        "#define REF_RTK_SECONDS_SINCE {}",
        bits(e1.seconds_since(e0))
    );
    println!("#define REF_RTK_NEAR_WHOLE INT64_C({})", e_near.parts().0);
    println!("#define REF_RTK_NEAR_FRAC {}", bits(e_near.parts().1));

    let sp3 = Sp3::parse(&read_bytes(&tests_path(
        "fixtures/sp3/IGS0OPSFIN_20261200945_02H30M_15M_ORB.SP3",
    )))
    .unwrap();
    let sat_g01: GnssSatelliteId = "G01".parse().unwrap();
    let sp3_epoch = RtklibEpoch::from_civil(2026, 4, 30, 11, 0, 0.25).unwrap();
    let pos_state = sp3.position_rtklib(sat_g01, sp3_epoch).unwrap();
    let (tx_epoch, tx_state) = sp3
        .transmit_state_rtklib(sat_g01, sp3_epoch, 21_500_000.0)
        .unwrap();
    emit_u64_array(
        "RTK_SP3_POS",
        pos_state
            .position
            .as_array()
            .into_iter()
            .chain(pos_state.velocity.unwrap().as_array())
            .chain([
                pos_state.clock_s.unwrap(),
                pos_state.clock_rate_s_s.unwrap(),
            ]),
    );
    println!(
        "#define REF_RTK_SP3_TX_WHOLE INT64_C({})",
        tx_epoch.parts().0
    );
    println!("#define REF_RTK_SP3_TX_FRAC {}", bits(tx_epoch.parts().1));
    emit_u64_array(
        "RTK_SP3_TX",
        tx_state
            .position
            .as_array()
            .into_iter()
            .chain([tx_state.clock_s.unwrap()]),
    );

    let nav = BroadcastEphemeris::from_nav(&read(&tests_path(
        "fixtures/nav/ESBC00DNK_R_20201770000_01D_MN.rnx",
    )))
    .unwrap();
    let obs_doc = RinexObs::parse(&read(&tests_path(
        "fixtures/obs/ESBC00DNK_R_20201770000_01D_30S_MO_trim.rnx",
    )))
    .unwrap();
    let first = &obs_doc.epochs[0];
    let first_epoch = first.epoch.unwrap();
    let rx_epoch = RtklibEpoch::from_civil(
        first_epoch.year,
        i32::from(first_epoch.month),
        i32::from(first_epoch.day),
        i32::from(first_epoch.hour),
        i32::from(first_epoch.minute),
        first_epoch.second,
    )
    .unwrap();
    let policy = SignalPolicy::default_for(obs_doc.header.version).unwrap();
    let observations: Vec<Observation> = pseudoranges(&obs_doc, first, &policy)
        .unwrap()
        .into_iter()
        .filter(|(sat, _)| sat.system == GnssSystem::Gps)
        .map(|(satellite_id, pseudorange_m)| Observation {
            satellite_id,
            pseudorange_m,
        })
        .collect();
    println!(
        "#define REF_RTK_SPP_RX_WHOLE INT64_C({})",
        rx_epoch.parts().0
    );
    println!("#define REF_RTK_SPP_RX_FRAC {}", bits(rx_epoch.parts().1));
    println!("#define REF_RTK_SPP_OBS_COUNT {}", observations.len());
    let obs_sats: Vec<String> = observations
        .iter()
        .map(|o| o.satellite_id.to_string())
        .collect();
    emit_str_array("RTK_SPP_OBS_SATS", &obs_sats);
    emit_u64_array(
        "RTK_SPP_OBS_PR",
        observations.iter().map(|o| o.pseudorange_m),
    );

    let inputs = SolveInputs {
        observations: observations.clone(),
        t_rx_j2000_s: 0.0,
        t_rx_second_of_day_s: 0.0,
        day_of_year: 0.0,
        initial_guess: [3_546_000.0, 527_000.0, 5_231_000.0, 0.0],
        corrections: Corrections {
            ionosphere: true,
            troposphere: true,
        },
        klobuchar: KlobucharCoeffs {
            alpha: [0.0; 4],
            beta: [0.0; 4],
        },
        beidou_klobuchar: None,
        galileo_nequick: None,
        sbas_iono: None,
        glonass_channels: BTreeMap::new(),
        met: Default::default(),
        troposphere_model: Default::default(),
        robust: None,
        pseudorange_code: PseudorangeCode::SingleFrequency,
        qzss_clock: Default::default(),
    };
    let rtk_def = RtklibSppOptions::default();
    println!(
        "#define REF_RTK_DEFAULT_ELEV_MASK {}",
        bits(rtk_def.elevation_mask_rad)
    );
    let spp_nom = solve_rtklib(&nav, &inputs, rx_epoch, rtk_def).unwrap();
    emit_rtklib_spp("RTK_SPP_NOM", &spp_nom);

    let mut faulted_inputs = inputs.clone();
    faulted_inputs.observations[0].pseudorange_m += 500.0;
    let mut excl_options = RtklibSppOptions::default();
    excl_options.fault_exclusion = RtklibFaultExclusion::Always;
    let spp_excl = solve_rtklib(&nav, &faulted_inputs, rx_epoch, excl_options).unwrap();
    emit_rtklib_spp("RTK_SPP_EXCL", &spp_excl);

    let mut off_options = RtklibSppOptions::default();
    off_options.fault_exclusion = RtklibFaultExclusion::Off;
    let spp_off = solve_rtklib(&nav, &faulted_inputs, rx_epoch, off_options).unwrap();
    emit_rtklib_spp("RTK_SPP_OFF", &spp_off);

    let receiver = [3_546_000.0, 527_000.0, 5_231_000.0];
    let sat_positions = [
        [20_200_000.0, 13_000_000.0, 21_500_000.0],
        [-21_300_000.0, 14_500_000.0, 20_700_000.0],
        [15_200_000.0, -22_000_000.0, 19_500_000.0],
        [-18_200_000.0, -16_000_000.0, 21_000_000.0],
        [22_000_000.0, -12_000_000.0, 20_200_000.0],
        [-12_000_000.0, 23_000_000.0, 18_000_000.0],
    ];
    let azels: Vec<[f64; 2]> = sat_positions
        .iter()
        .map(|&sat| try_azimuth_elevation_rtklib(receiver, sat).unwrap())
        .collect();
    emit_u64_array("RTK_AZEL", azels.iter().flat_map(|pair| *pair));
    let dop_0 = dop_rtklib(&azels, 0.0);
    let dop_10 = dop_rtklib(&azels, 10.0_f64.to_radians());
    emit_u64_array(
        "RTK_DOP0",
        [dop_0.gdop, dop_0.pdop, dop_0.hdop, dop_0.vdop, dop_0.tdop],
    );
    emit_u64_array(
        "RTK_DOP10",
        [
            dop_10.gdop,
            dop_10.pdop,
            dop_10.hdop,
            dop_10.vdop,
            dop_10.tdop,
        ],
    );

    let blq = OceanLoadingBlq {
        amplitude_m: [
            [
                0.00462, 0.00171, 0.00105, 0.00046, 0.00208, 0.00109, 0.00068, 0.00029, 0.00051,
                0.00028, 0.00026,
            ],
            [
                0.00148, 0.00046, 0.00033, 0.00013, 0.00055, 0.00044, 0.00018, 0.00011, 0.00017,
                0.00009, 0.00008,
            ],
            [
                0.00112, 0.00039, 0.00024, 0.00011, 0.00035, 0.00022, 0.00011, 0.00006, 0.00010,
                0.00005, 0.00004,
            ],
        ],
        phase_deg: [
            [
                -63.7, -33.2, -85.2, -31.1, -67.3, -152.9, -69.5, 160.2, 6.0, 3.1, 1.5,
            ],
            [
                57.1, 86.2, 34.0, 88.5, 92.3, 12.1, 89.4, -27.5, -173.4, -176.2, -178.1,
            ],
            [
                64.2, 95.3, 41.6, 97.2, 54.8, -45.2, 51.3, -98.1, 15.2, 9.8, 4.1,
            ],
        ],
    };
    let ocean_disp = ocean_tide_loading_rtklib(&receiver, 2024, 6, 15, 12.5, &blq).unwrap();
    emit_u64_array("RTK_OCEAN_TIDE", ocean_disp);
}

fn araim_section() {
    let receiver = Wgs84Geodetic::new(0.85, 0.15, 100.0).unwrap();
    let unit = |x: f64, y: f64, z: f64| {
        let n = (x * x + y * y + z * z).sqrt();
        LineOfSight::new(x / n, y / n, z / n)
    };
    let rows = vec![
        AraimRow {
            id: "G01".parse().unwrap(),
            line_of_sight: unit(0.6, 0.3, 0.7),
            system: GnssSystem::Gps,
            elevation_rad: 0.7,
        },
        AraimRow {
            id: "G02".parse().unwrap(),
            line_of_sight: unit(-0.5, 0.5, 0.7),
            system: GnssSystem::Gps,
            elevation_rad: 0.65,
        },
        AraimRow {
            id: "G03".parse().unwrap(),
            line_of_sight: unit(0.2, -0.7, 0.68),
            system: GnssSystem::Gps,
            elevation_rad: 0.6,
        },
        AraimRow {
            id: "G04".parse().unwrap(),
            line_of_sight: unit(-0.6, -0.4, 0.68),
            system: GnssSystem::Gps,
            elevation_rad: 0.55,
        },
        AraimRow {
            id: "G05".parse().unwrap(),
            line_of_sight: unit(0.1, 0.1, 0.99),
            system: GnssSystem::Gps,
            elevation_rad: 1.2,
        },
        AraimRow {
            id: "E01".parse().unwrap(),
            line_of_sight: unit(0.7, -0.2, 0.68),
            system: GnssSystem::Galileo,
            elevation_rad: 0.72,
        },
        AraimRow {
            id: "E02".parse().unwrap(),
            line_of_sight: unit(-0.3, 0.7, 0.65),
            system: GnssSystem::Galileo,
            elevation_rad: 0.62,
        },
        AraimRow {
            id: "E03".parse().unwrap(),
            line_of_sight: unit(-0.7, -0.1, 0.7),
            system: GnssSystem::Galileo,
            elevation_rad: 0.68,
        },
        AraimRow {
            id: "E04".parse().unwrap(),
            line_of_sight: unit(0.2, 0.65, 0.73),
            system: GnssSystem::Galileo,
            elevation_rad: 0.75,
        },
        AraimRow {
            id: "E05".parse().unwrap(),
            line_of_sight: unit(-0.1, -0.7, 0.7),
            system: GnssSystem::Galileo,
            elevation_rad: 0.66,
        },
    ];
    let geometry = AraimGeometry {
        rows,
        receiver,
        clock_systems: vec![GnssSystem::Gps, GnssSystem::Galileo],
        ut1_degraded: None,
    };
    let ism = Ism {
        constellations: vec![
            ConstellationIsm {
                system: GnssSystem::Gps,
                p_const: 1.0e-4,
                default_sat: SatelliteIsmModel {
                    sigma_ura_m: 1.0,
                    sigma_ure_m: 0.5,
                    effective_sigma_int_m: Some(1.0),
                    effective_sigma_acc_m: Some(0.5),
                    b_nom_m: 0.75,
                    p_sat: 1.0e-5,
                },
            },
            ConstellationIsm {
                system: GnssSystem::Galileo,
                p_const: 1.0e-4,
                default_sat: SatelliteIsmModel {
                    sigma_ura_m: 1.0,
                    sigma_ure_m: 0.5,
                    effective_sigma_int_m: Some(1.0),
                    effective_sigma_acc_m: Some(0.5),
                    b_nom_m: 0.75,
                    p_sat: 1.0e-5,
                },
            },
        ],
        satellites: Vec::new(),
    };
    let allocation = IntegrityAllocation {
        phmi_total: 1.0e-7,
        phmi_vert: 9.8e-8,
        phmi_hor: 2.0e-9,
        pfa_vert: 3.9e-6,
        pfa_hor: 9.0e-8,
        p_threshold_unmonitored: 8.0e-8,
        max_fault_order: 2,
        p_emt: 1.0e-5,
    };

    let limited = IntegrityAllocation {
        max_fault_order: 0,
        ..allocation
    };
    for (label, alg, allocation) in [
        ("ARAIM_CONS", AraimAlgorithm::Conservative, &allocation),
        ("ARAIM_AFP", AraimAlgorithm::AddFirstPass, &allocation),
        ("ARAIM_AUTO", AraimAlgorithm::MaastAutomatic, &limited),
    ] {
        let detailed = araim_detailed(&geometry, &ism, allocation, alg).unwrap();
        let simple = araim_with_algorithm(&geometry, &ism, allocation, alg).unwrap();
        assert_eq!(detailed.result, simple);
        emit_u64_array(
            label,
            [
                detailed.result.hpl_m,
                detailed.result.vpl_m,
                detailed.result.emt_m,
                detailed.result.p_unmonitored,
            ],
        );
        println!(
            "#define REF_{label}_AVAIL {}",
            u32::from(detailed.result.available)
        );
        println!(
            "#define REF_{label}_STATUS_COUNT {}",
            detailed.mode_statuses.len()
        );
        let codes: Vec<u32> = detailed
            .mode_statuses
            .iter()
            .copied()
            .map(fault_mode_status_code)
            .collect();
        emit_u32_array(&format!("{label}_STATUSES"), &codes);
    }
    let default_limited = sidereon_core::araim::araim(&geometry, &ism, &limited).unwrap();
    println!(
        "#define REF_ARAIM_LIMITED_MODE_COUNT {}",
        default_limited.fault_modes.len()
    );

    let small_geometry = AraimGeometry {
        rows: geometry.rows[..5].to_vec(),
        receiver,
        clock_systems: vec![GnssSystem::Gps],
        ut1_degraded: None,
    };
    let small_ism = Ism {
        constellations: vec![ism.constellations[0]],
        satellites: Vec::new(),
    };
    let small_alloc = IntegrityAllocation {
        phmi_total: 1.0e-4,
        phmi_vert: 9.0e-5,
        phmi_hor: 1.0e-5,
        pfa_vert: 3.9e-6,
        pfa_hor: 9.0e-8,
        p_threshold_unmonitored: 1.0e-12,
        max_fault_order: 2,
        p_emt: 1.0e-5,
    };
    let small_detailed = araim_detailed(
        &small_geometry,
        &small_ism,
        &small_alloc,
        AraimAlgorithm::Conservative,
    )
    .unwrap();
    let small_codes: Vec<u32> = small_detailed
        .mode_statuses
        .iter()
        .copied()
        .map(fault_mode_status_code)
        .collect();
    println!("#define REF_ARAIM_SMALL_STATUS_COUNT {}", small_codes.len());
    emit_u32_array("ARAIM_SMALL_STATUSES", &small_codes);
}

fn chi2_section() {
    emit_u64_array(
        "CHI2",
        [
            chi2_inv_accurate(0.95, 4).unwrap(),
            chi2_isf_accurate(0.05, 4).unwrap(),
            chi2_inv_cephes(0.95, 4).unwrap(),
            chi2_isf_cephes(0.05, 4).unwrap(),
            chi2_isf_accurate(1.0e-300, 5).unwrap(),
            chi2_isf_cephes(1.0e-300, 5).unwrap(),
            chi2_inv_accurate(1.0e-300, 5).unwrap(),
            chi2_inv_cephes(1.0e-300, 5).unwrap(),
        ],
    );
}

fn attitude_section() {
    let gravity = ZonalHarmonics::earth();
    let turn_orbit = EcksteinHechlerPropagator::from_mean_elements(
        0.0,
        CircularElements {
            a_km: 26560.0,
            ex: 0.0,
            ey: 0.0,
            i_rad: 0.409,
            raan_rad: 0.0,
            mean_latitude_argument_rad: 4.9,
        },
        &gravity,
    )
    .unwrap();
    let traj = OrbitAttitudeTrajectory::from_eckstein_hechler(&turn_orbit);
    let gps_iir = GnssAttitudeLaw::for_block(GnssBlock::GpsIIR, None).unwrap();
    let galileo_rate = GnssAttitudeLaw::GalileoIovYawRate {
        yaw_rate_rad_s: 0.002,
    };

    let emit_eval = |name: &str, e: &GnssAttitudeEvaluation| {
        emit_u64_array(name, eval_values(e));
        println!("#define REF_{name}_MODE {}", attitude_mode_code(e.mode));
        println!(
            "#define REF_{name}_HAS_NOM {}",
            u32::from(e.nominal_yaw_rad.is_some())
        );
        println!(
            "#define REF_{name}_HAS_ORB {}",
            u32::from(e.orbit_angle_rad.is_some())
        );
        println!("#define REF_{name}_HAS_DYB {}", u32::from(e.dyb.is_some()));
    };

    let geo = gnss_attitude_with_turn_timing(&gps_iir, &traj, 0.0, TurnTiming::Geometric).unwrap();
    let single =
        gnss_attitude_with_turn_timing(&gps_iir, &traj, 0.0, TurnTiming::OrekitSingleEpoch)
            .unwrap();
    let gal_eval =
        gnss_attitude_with_turn_timing(&galileo_rate, &traj, 0.0, TurnTiming::OrekitSingleEpoch)
            .unwrap();
    emit_eval("ATT_GEO", &geo);
    emit_eval("ATT_SINGLE", &single);
    emit_eval("ATT_GAL_RATE", &gal_eval);

    let seq_epochs = [-600.0, 0.0, 400.0, 800.0];
    let mut provider = OrekitGnssAttitudeProvider::new(gps_iir);
    let mut reused_vals = Vec::new();
    let mut reused_modes = Vec::new();
    let mut single_vals = Vec::new();
    let mut single_modes = Vec::new();
    for &t in &seq_epochs {
        let r = provider.attitude(&traj, t).unwrap();
        let s = gnss_attitude_with_turn_timing(&gps_iir, &traj, t, TurnTiming::OrekitSingleEpoch)
            .unwrap();
        reused_vals.extend_from_slice(&eval_values(&r));
        reused_modes.push(attitude_mode_code(r.mode));
        single_vals.extend_from_slice(&eval_values(&s));
        single_modes.push(attitude_mode_code(s.mode));
    }
    emit_u64_array("ATT_SEQ_REUSED", reused_vals);
    emit_u32_array("ATT_SEQ_REUSED_MODES", &reused_modes);
    emit_u64_array("ATT_SEQ_SINGLE", single_vals);
    emit_u32_array("ATT_SEQ_SINGLE_MODES", &single_modes);

    let sun0 = sun_moon_gcrs_at_tdb_seconds(0.0).unwrap().sun;
    let r0_km = sun0.map(|v| (v / 1000.0) * 2.0_f64.powi(-13));
    let v0_km_s = [-r0_km[1] * 1.0e-4, r0_km[0] * 1.0e-4, 0.0];
    let mut dense_opts = IntegratorOptions::default();
    dense_opts.method = None;
    dense_opts.dense_output = true;
    let radial_dense = StatePropagator::new(
        0.0,
        r0_km,
        v0_km_s,
        ForceModelKind::two_body(),
        IntegratorKind::Dp54,
    )
    .with_options(dense_opts)
    .propagate_to(300.0)
    .unwrap()
    .dense
    .unwrap();
    let radial_traj = OrbitAttitudeTrajectory::from_dense_output(&radial_dense);
    let radial_eval = gnss_attitude_with_turn_timing(
        &GnssAttitudeLaw::OrbitNormal,
        &radial_traj,
        0.0,
        TurnTiming::OrekitSingleEpoch,
    )
    .unwrap();
    assert!(radial_eval.nominal_yaw_rad.is_none());
    assert!(radial_eval.dyb.is_none());
    emit_u64_array("ATT_RADIAL_R0", r0_km);
    emit_u64_array("ATT_RADIAL_V0", v0_km_s);
    emit_eval("ATT_RADIAL", &radial_eval);
}

fn eclipse_srp_section() {
    let sun = [149_597_870_700.0, 0.0, 0.0];
    let sat_umbra = [-7_000_000.0, 0.0, 0.0];
    let sat_penumbra = [-10_000_000.0, 6_410_000.0, 0.0];
    let sat_sunlit = [7_000_000.0, 0.0, 0.0];
    let moon_eclipse = [384_400_000.0, 0.0, 0.0];
    let sat_lunar = [380_000_000.0, 1_500_000.0, 0.0];
    let moon_overlap = [-7_000_000.0 + 384_400_000.0, 6_410_000.0, 0.0];

    let srp_moon = SolarRadiationPressure::with_pressure_and_spacecraft(
        1.25,
        15.0,
        1200.0,
        4.56e-6,
        149_597_870_700.0,
    )
    .unwrap();
    let srp_no_moon = srp_moon.with_moon_eclipse(false);

    let acc_moon = srp_moon
        .acceleration_with_orekit_eclipse_m(sat_penumbra.into(), sun.into(), moon_overlap.into())
        .unwrap();
    let acc_no_moon = srp_no_moon
        .acceleration_with_orekit_eclipse_m(sat_penumbra.into(), sun.into(), moon_overlap.into())
        .unwrap();

    emit_u64_array(
        "ECLIPSE_RATIOS",
        [
            orekit_earth_lighting_ratio_m(sat_umbra, sun, EarthShadowModel::Spherical).unwrap(),
            orekit_earth_lighting_ratio_m(sat_penumbra, sun, EarthShadowModel::Wgs84Oblate)
                .unwrap(),
            orekit_earth_lighting_ratio_m(sat_sunlit, sun, EarthShadowModel::Spherical).unwrap(),
            orekit_moon_lighting_ratio_m(sat_lunar, sun, moon_eclipse).unwrap(),
            orekit_earth_moon_lighting_ratio_m(
                sat_penumbra,
                sun,
                moon_overlap,
                EarthShadowModel::Wgs84Oblate,
            )
            .unwrap(),
            orekit_earth_moon_shadow_fraction_m(
                sat_penumbra,
                sun,
                moon_overlap,
                EarthShadowModel::Wgs84Oblate,
            )
            .unwrap(),
        ],
    );
    emit_u64_array("SRP_ACC_MOON", [acc_moon.x, acc_moon.y, acc_moon.z]);
    emit_u64_array(
        "SRP_ACC_NO_MOON",
        [acc_no_moon.x, acc_no_moon.y, acc_no_moon.z],
    );
}

fn frames_section() {
    let ts = TimeScales::from_utc(2020, 6, 24, 12, 0, 0.0).unwrap();
    let vec = [7000.0, -1200.0, 3400.0];
    let to_mod = gcrs_to_mean_of_date_vector(vec, &ts).unwrap();
    let back_gcrs = mean_of_date_to_gcrs_vector(to_mod, &ts).unwrap();
    emit_u64_array("FRAME_GCRS_TO_MOD", to_mod);
    emit_u64_array("FRAME_MOD_TO_GCRS", back_gcrs);

    let station = GeodeticStationKm {
        latitude_deg: 51.4769,
        longitude_deg: -0.0005,
        altitude_km: 0.05,
    };
    let (az, el, rng) = itrs_to_topocentric_skyfield([4200.0, 1200.0, 5100.0], &station).unwrap();
    emit_u64_array("FRAME_TOPO_SKYFIELD", [az, el, rng]);

    let rot_new = Iau2006Rotation::new(
        [2_459_024.5, 0.5],
        [2_459_024.5, 0.499_998],
        [1.0e-6, 1.5e-6],
    )
    .unwrap();
    let before = Iers2010EopSample {
        mjd_utc: 59_024,
        xp_arcsec: 0.12,
        yp_arcsec: 0.34,
        ut1_minus_utc_s: -0.21,
        lod_s: 0.0005,
        dx_arcsec: 0.0,
        dy_arcsec: 0.0,
        pole_rates_rad_s: None,
    };
    let after = Iers2010EopSample {
        mjd_utc: 59_025,
        xp_arcsec: 0.13,
        yp_arcsec: 0.35,
        ut1_minus_utc_s: -0.211,
        lod_s: 0.0005,
        dx_arcsec: 0.0,
        dy_arcsec: 0.0,
        pole_rates_rad_s: None,
    };
    let rot_utc = Iau2006Rotation::from_utc([2_459_024.5, 0.5], before, after).unwrap();
    let rot_upper = Iau2006Rotation::from_utc([2_459_025.5, 0.0], before, after).unwrap();
    let pre72_lo = Iers2010EopSample {
        mjd_utc: 38_761,
        xp_arcsec: 0.05,
        yp_arcsec: 0.15,
        ut1_minus_utc_s: 0.01,
        lod_s: 0.0,
        dx_arcsec: 0.0,
        dy_arcsec: 0.0,
        pole_rates_rad_s: None,
    };
    let pre72_hi = Iers2010EopSample {
        mjd_utc: 38_762,
        xp_arcsec: 0.06,
        yp_arcsec: 0.16,
        ut1_minus_utc_s: 0.008,
        lod_s: 0.0,
        dx_arcsec: 0.0,
        dy_arcsec: 0.0,
        pole_rates_rad_s: None,
    };
    let rot_pre72 = Iau2006Rotation::from_utc([2_438_761.5, 0.25], pre72_lo, pre72_hi).unwrap();

    emit_u64_array(
        "IAU_GCRS_TO_CIRS",
        rot_new.gcrs_to_cirs_matrix().iter().flatten().copied(),
    );
    emit_u64_array(
        "IAU_CIRS_TO_ITRS",
        rot_new.cirs_to_itrs_matrix().iter().flatten().copied(),
    );
    emit_u64_array("IAU_NEW_TO_ITRS", rot_new.to_itrs(vec));
    emit_u64_array("IAU_NEW_TO_GCRS", rot_new.to_gcrs(vec));
    emit_u64_array("IAU_UTC_TO_ITRS", rot_utc.to_itrs(vec));
    emit_u64_array("IAU_UPPER_TO_GCRS", rot_upper.to_gcrs(vec));
    emit_u64_array("IAU_PRE72_TO_ITRS", rot_pre72.to_itrs(vec));

    let eop = Iers2010EarthOrientationProvider::new(vec![before, after]).unwrap();
    let itrf_m = [4_500_000.0, 500_000.0, 4_500_000.0];
    let orient_utc = eop.orientation_at_utc_mjd(59_024, 43_200.0).unwrap();
    let gcrf_utc = orient_utc.itrf_to_gcrf_position_m(itrf_m).unwrap();
    emit_u64_array("EO_ITRF_TO_GCRF_UTC", gcrf_utc);

    let tdb_s = j2000_seconds(2020, 6, 24, 12, 0, 0.0) + 69.184;
    let orient_tdb = eop.orientation_at_tdb_seconds(tdb_s).unwrap();
    let gcrf_tdb = orient_tdb.itrf_to_gcrf_position_m(itrf_m).unwrap();
    emit_u64_array("EO_ITRF_TO_GCRF_TDB", gcrf_tdb);

    let orient_mat = EarthOrientation::from_time_scales(&ts).unwrap();
    let gcrf_mat = orient_mat.itrf_to_gcrf_position_m(itrf_m).unwrap();
    emit_u64_array("EO_MATRIX_ITRF_TO_GCRF", gcrf_mat);
}

fn analytic_gravity_scoring_section() {
    let gravity = ZonalHarmonics::earth();
    let mean_kep = KeplerianElements {
        a_km: 7000.0,
        e: 0.03,
        i_rad: 0.7,
        arg_perigee_rad: 0.2,
        raan_rad: 0.3,
        mean_anomaly_rad: 0.4,
    };
    let prop_from_mean = BrouwerLyddanePropagator::from_mean_elements_with_orekit_terms(
        0.0, mean_kep, &gravity, 1e-17,
    )
    .unwrap();
    let s0 = prop_from_mean.propagate(0.0).unwrap();
    let s600 = prop_from_mean.propagate(600.0).unwrap();
    let prop_from_state = BrouwerLyddanePropagator::new_with_orekit_terms(
        &s0,
        &gravity,
        1e-17,
        MeanConversionOptions::BROUWER_LYDDANE_DEFAULT,
    )
    .unwrap();
    let mean_conv = brouwer_lyddane_mean_elements_with_orekit_terms(
        &s0,
        &gravity,
        MeanConversionOptions::BROUWER_LYDDANE_DEFAULT,
    )
    .unwrap();
    let osc_conv =
        brouwer_lyddane_osculating_elements_with_orekit_terms(&mean_kep, &gravity).unwrap();

    let kep_arr = |k: KeplerianElements| {
        [
            k.a_km,
            k.e,
            k.i_rad,
            k.arg_perigee_rad,
            k.raan_rad,
            k.mean_anomaly_rad,
        ]
    };
    emit_u64_array(
        "BL_OREKIT_S0",
        s0.position_array().into_iter().chain(s0.velocity_array()),
    );
    emit_u64_array(
        "BL_OREKIT_S600",
        s600.position_array()
            .into_iter()
            .chain(s600.velocity_array()),
    );
    emit_u64_array(
        "BL_OREKIT_FROM_STATE_MEAN",
        kep_arr(prop_from_state.mean_elements()),
    );
    println!("#define REF_BL_OREKIT_MEAN_ITERS {}", mean_conv.iterations);
    emit_u64_array("BL_OREKIT_MEAN", kep_arr(mean_conv.elements));
    emit_u64_array("BL_OREKIT_OSC", kep_arr(osc_conv));

    let gfc = "\
begin_of_head ================================================
product_type               gravity_field
modelname                  TEST_SI
earth_gravity_constant     3.9860044150e+14
radius                     6.3781363000e+06
max_degree                 2
errors                     no
norm                       fully_normalized
tide_system                tide_free
end_of_head ==================================================
gfc 0 0 1.0 0.0
gfc 1 0 0.0 0.0
gfc 1 1 0.0 0.0
gfc 2 0 -4.84165371736e-04 0.0
gfc 2 1 0.0 0.0
gfc 2 2 2.43914352398e-06 -1.40016683654e-06
";
    let field = IcgemGravityField::parse(gfc).unwrap();
    let shg = field.gravity(2, 2).unwrap();
    let (pot_si, acc_si) = shg
        .body_fixed_perturbation_at_si([6_800_000.0, 1_200_000.0, 2_100_000.0], 0.0)
        .unwrap();
    emit_u64_array("GRAVITY_SI", [pot_si, acc_si[0], acc_si[1], acc_si[2]]);

    let tnw = tnw_components(
        [1.5, -2.25, 0.75],
        [15_000_000.0, 20_000_000.0, 5_000_000.0],
        [-2_200.0, 1_900.0, 2_400.0],
    )
    .unwrap();
    emit_u64_array("TNW", tnw);

    let reference = Sp3::parse(&read_bytes(&tests_path(
        "fixtures/sp3/IGS0OPSFIN_20261200945_02H30M_15M_ORB.SP3",
    )))
    .unwrap();
    let sat: GnssSatelliteId = "G01".parse().unwrap();
    let origin = Instant::from_nanos(
        TimeScale::Gpst,
        (j2000_seconds(2026, 4, 30, 9, 45, 0.0) as i128) * 1_000_000_000,
    );
    let traj_samples: Vec<_> = (0..reference.epoch_count())
        .map(|idx| {
            let st = reference.state(sat, idx).unwrap();
            let pos = st.position.as_array();
            TrajectorySample {
                satellite: sat,
                epoch: reference.epochs[idx],
                position_ecef_m: [pos[0] + 1.0, pos[1] - 0.5, pos[2] + 0.25],
                clock_s: st.clock_s,
            }
        })
        .collect();
    let source = OrbitTrajectory::new(
        reference.header.coordinate_system.clone(),
        origin,
        traj_samples,
    )
    .unwrap();
    let eop = Iers2010EarthOrientationProvider::new(vec![
        Iers2010EopSample {
            mjd_utc: 61_159,
            xp_arcsec: 0.12,
            yp_arcsec: 0.24,
            ut1_minus_utc_s: 0.05,
            lod_s: 0.001,
            dx_arcsec: 0.0002,
            dy_arcsec: -0.0003,
            pole_rates_rad_s: None,
        },
        Iers2010EopSample {
            mjd_utc: 61_161,
            xp_arcsec: 0.14,
            yp_arcsec: 0.22,
            ut1_minus_utc_s: 0.048,
            lod_s: 0.0012,
            dx_arcsec: 0.0003,
            dy_arcsec: -0.0002,
            pole_rates_rad_s: None,
        },
    ])
    .unwrap();
    let options_inertial = OrbitScoreOptions::new(vec![-1.0, 9000.0]);
    let hermite_inertial =
        score_orbit_with_earth_orientation(&source, &reference, &[sat], &options_inertial, &eop)
            .unwrap();
    let mut options_ef = OrbitScoreOptions::new(vec![-1.0, 9000.0]);
    options_ef.triad = TriadVelocity::EarthFixed;
    let hermite_ef =
        score_orbit_with_hermite_reference(&source, &reference, &[sat], &options_ef, None).unwrap();

    emit_u64_array(
        "HERMITE_INERTIAL",
        [
            hermite_inertial.per_satellite[0].bins[0]
                .radial
                .unwrap()
                .rms_m,
            hermite_inertial.per_satellite[0].bins[0]
                .transverse
                .unwrap()
                .rms_m,
            hermite_inertial.per_satellite[0].bins[0]
                .normal
                .unwrap()
                .rms_m,
            hermite_inertial.per_satellite[0].bins[0]
                .orbit_3d
                .unwrap()
                .rms_m,
        ],
    );
    emit_u64_array(
        "HERMITE_EF",
        [
            hermite_ef.per_satellite[0].bins[0].radial.unwrap().rms_m,
            hermite_ef.per_satellite[0].bins[0]
                .transverse
                .unwrap()
                .rms_m,
            hermite_ef.per_satellite[0].bins[0].normal.unwrap().rms_m,
        ],
    );
}

fn fits_and_reduced_orbit_section() {
    let initial = CartesianState::new(0.0, [7000.0, 0.0, 0.0], [0.0, 7.5, 0.5]);
    let mut dp853_opts = IntegratorOptions::default();
    dp853_opts.method = Some(IntegrationMethod::DormandPrince853);
    let prop_dp853 = StatePropagator::new(
        0.0,
        initial.position_array(),
        initial.velocity_array(),
        ForceModelKind::two_body(),
        IntegratorKind::Dp54,
    )
    .with_options(dp853_opts);
    let dp853_state = prop_dp853.propagate_to(300.0).unwrap().final_state;
    emit_u64_array(
        "DP853_STATE",
        dp853_state
            .position_array()
            .into_iter()
            .chain(dp853_state.velocity_array()),
    );

    let mut dp853_dense_opts = dp853_opts;
    dp853_dense_opts.dense_output = true;
    let dp853_dense_res = StatePropagator::new(
        0.0,
        initial.position_array(),
        initial.velocity_array(),
        ForceModelKind::two_body(),
        IntegratorKind::Dp54,
    )
    .with_options(dp853_dense_opts)
    .propagate_to(300.0);
    assert!(matches!(
        dp853_dense_res,
        Err(PropagationError::InvalidInput(message)) if message.contains("dense interpolant")
    ));

    let mut dp54_dense_opts = IntegratorOptions::default();
    dp54_dense_opts.method = Some(IntegrationMethod::DormandPrince54);
    dp54_dense_opts.dense_output = true;
    let dp54_dense = StatePropagator::new(
        0.0,
        initial.position_array(),
        initial.velocity_array(),
        ForceModelKind::two_body(),
        IntegratorKind::Dp54,
    )
    .with_options(dp54_dense_opts)
    .propagate_to(300.0)
    .unwrap()
    .dense
    .unwrap();
    let mid = OrbitAttitudeTrajectory::from_dense_output(&dp54_dense)
        .sample(150.0)
        .unwrap();
    emit_u64_array(
        "DP54_DENSE_MID_SI",
        mid.position_m.into_iter().chain(mid.velocity_m_s),
    );

    let force = TwoBodyGravity::default();
    let var_epochs = [
        VariationalEpoch {
            tdb_j2000_s: 0.0,
            elapsed_tt_s: 0.0,
        },
        VariationalEpoch {
            tdb_j2000_s: 300.0,
            elapsed_tt_s: 300.0,
        },
    ];
    let var_eq = VariationalEquations {
        force: &force,
        parameters: &[],
        sensitivity_parameters: &[],
    };
    let var_states = propagate_variational(
        initial.clone(),
        &var_epochs,
        &var_eq,
        IntegratorKind::Dp54,
        &dp853_opts,
        &PropagationContext::default(),
    )
    .unwrap();
    emit_u64_array(
        "DP853_VAR_STATE",
        var_states[1]
            .state
            .position_array()
            .into_iter()
            .chain(var_states[1].state.velocity_array()),
    );
    emit_u64_array(
        "DP853_VAR_STM",
        (0..36).map(|i| var_states[1].state_transition[(i / 6, i % 6)]),
    );

    let epoch_seconds = [0, 120, 240, 360, 480];
    let sample_states = prop_dp853.ephemeris(&epoch_seconds.map(f64::from)).unwrap();
    let samples: Vec<_> = sample_states
        .iter()
        .zip(epoch_seconds)
        .map(|(st, sec)| InertialPositionSample {
            epoch: Instant::from_nanos(TimeScale::Tdb, i128::from(sec) * 1_000_000_000),
            position_gcrf_m: st.position_array().map(|v| v * 1000.0),
        })
        .collect();
    emit_u64_array(
        "INERTIAL_SAMPLES",
        samples.iter().flat_map(|s| s.position_gcrf_m),
    );

    let methods = [
        None,
        Some(IntegrationMethod::RungeKutta4),
        Some(IntegrationMethod::DormandPrince54),
        Some(IntegrationMethod::DormandPrince853),
    ];
    for (name, estimator) in [
        ("NORMALIZED_QR", OrbitParameterEstimator::default()),
        ("COLUMN_SCALED", OrbitParameterEstimator::ColumnScaled),
    ] {
        let mut options = OrbitParameterFitOptions::default();
        options.force_model = ForceModelKind::two_body();
        options.estimator = estimator;
        if name == "COLUMN_SCALED" {
            options.integrator_options = IntegratorOptions::default();
            options.max_iterations = 25;
        }
        let mut states = Vec::new();
        let mut iterations = Vec::new();
        for method in methods {
            options.integrator_options.method = method;
            let fit =
                fit_inertial_orbit_parameters(&samples, "G01".parse().unwrap(), None, &options)
                    .unwrap();
            states.extend(fit.initial_state.position_array());
            states.extend(fit.initial_state.velocity_array());
            states.push(fit.residual_stats.rms_3d_m);
            iterations.push(fit.iterations);
        }
        emit_u64_array(&format!("FIT_{name}_STATES"), states);
        println!(
            "static const size_t REF_FIT_{name}_ITERATIONS[] = {{ {}, {}, {}, {} }};",
            iterations[0], iterations[1], iterations[2], iterations[3]
        );
    }

    let mut qr_opts = NormalizedQrOptions::default();
    qr_opts.position_tolerance_m = Some(1.0e-6);
    let mut fit_opts = OrbitParameterFitOptions::default();
    fit_opts.force_model = ForceModelKind::two_body();
    fit_opts.estimator = OrbitParameterEstimator::NormalizedQr(qr_opts);
    let formal_fit = fit_inertial_orbit_parameters_with_formal_covariance(
        &samples,
        "G01".parse().unwrap(),
        None,
        &fit_opts,
    )
    .unwrap();
    let formal_cov = formal_fit.formal_covariance.as_ref().unwrap();
    emit_u64_array(
        "INERTIAL_FORMAL_MAT",
        (0..36).map(|i| formal_cov.matrix[(i / 6, i % 6)]),
    );
    emit_u64_array(
        "INERTIAL_FORMAL_CORR",
        (0..36).map(|i| formal_cov.correlation[(i / 6, i % 6)]),
    );
    emit_u64_array(
        "INERTIAL_FORMAL_SCALARS",
        [
            formal_cov.variance_factor.unwrap(),
            formal_fit.sigma("x_km").unwrap(),
            formal_fit.correlation("x_km", "vx_km_s").unwrap(),
        ],
    );
    println!(
        "#define REF_INERTIAL_FORMAL_DOF {}",
        formal_cov.degrees_of_freedom
    );
    println!(
        "#define REF_INERTIAL_FORMAL_EVALUATIONS {}",
        formal_fit.evaluations.unwrap()
    );
    let mut column_opts = OrbitParameterFitOptions::default();
    column_opts.force_model = ForceModelKind::two_body();
    column_opts.estimator = OrbitParameterEstimator::ColumnScaled;
    let column_formal = fit_inertial_orbit_parameters_with_formal_covariance(
        &samples,
        "G01".parse().unwrap(),
        None,
        &column_opts,
    )
    .unwrap();
    println!(
        "#define REF_COLUMN_SCALED_HAS_EVALUATIONS {}",
        u32::from(column_formal.evaluations.is_some())
    );

    let zero_dof = fit_inertial_orbit_parameters_with_formal_covariance(
        &samples[..2],
        "G01".parse().unwrap(),
        None,
        &fit_opts,
    )
    .unwrap();
    let zero_dof_cov = zero_dof.formal_covariance.as_ref().unwrap();
    assert!(zero_dof_cov.variance_factor.is_none());
    println!(
        "#define REF_ZERO_DOF_DOF {}",
        zero_dof_cov.degrees_of_freedom
    );
    println!(
        "#define REF_ZERO_DOF_SIGMA_X {}",
        bits(zero_dof.sigma("x_km").unwrap())
    );

    let sp3 = Sp3::parse(&read_bytes(&tests_path(
        "fixtures/sp3/IGS0OPSFIN_20261200945_02H30M_15M_ORB.SP3",
    )))
    .unwrap();
    let eop = Iers2010EarthOrientationProvider::new(vec![
        Iers2010EopSample {
            mjd_utc: 61_159,
            xp_arcsec: 0.0,
            yp_arcsec: 0.0,
            ut1_minus_utc_s: 0.0,
            lod_s: 0.0,
            dx_arcsec: 0.0,
            dy_arcsec: 0.0,
            pole_rates_rad_s: None,
        },
        Iers2010EopSample {
            mjd_utc: 61_161,
            xp_arcsec: 0.0,
            yp_arcsec: 0.0,
            ut1_minus_utc_s: 0.0,
            lod_s: 0.0,
            dx_arcsec: 0.0,
            dy_arcsec: 0.0,
            pole_rates_rad_s: None,
        },
    ])
    .unwrap();
    let mut sp3_opts = OrbitParameterFitOptions::default();
    sp3_opts.force_model = ForceModelKind::two_body();
    let sp3_formal = fit_sp3_ecef_orbit_parameters_with_formal_covariance(
        &sp3,
        "G01".parse().unwrap(),
        &eop,
        None,
        &sp3_opts,
    )
    .unwrap();
    let sp3_cov = sp3_formal.formal_covariance.as_ref().unwrap();
    println!("#define REF_SP3_FORMAL_DOF {}", sp3_cov.degrees_of_freedom);
    println!(
        "#define REF_SP3_FORMAL_EVALUATIONS {}",
        sp3_formal.evaluations.unwrap()
    );
    emit_u64_array(
        "SP3_FORMAL_SCALARS",
        [
            sp3_cov.variance_factor.unwrap(),
            sp3_formal.sigma("x_km").unwrap(),
            sp3_formal.correlation("x_km", "y_km").unwrap(),
        ],
    );

    let ref_epoch = CalendarEpoch::new(2026, 4, 30, 10, 0, 0.0);
    let truth_elements = Elements {
        model: Model::EccentricSecular,
        epoch: ref_epoch,
        a_m: 26_560_000.0,
        e: 0.01,
        i_rad: 0.96,
        raan_rad: 1.2,
        raan_rate_rad_s: -1.4e-8,
        raan_rate_j2_rad_s: 0.0,
        arg_lat_rad: 0.4,
        mean_motion_rad_s: 1.4585e-4,
        h: 0.006,
        k: 0.008,
        arg_perigee_rad: 0.006_f64.atan2(0.008),
    };
    let offsets = [0.0, 900.0, 1800.0, 2700.0, 3600.0, 4500.0, 5400.0, 6300.0];
    let gcrs_samples: Vec<(f64, [f64; 3])> = offsets
        .iter()
        .map(|&dt| {
            let (pos, _) =
                position_velocity_gcrs_at_offset(&truth_elements, dt, TimeScale::Utc).unwrap();
            (dt, pos)
        })
        .collect();
    emit_u64_array(
        "REDUCED_GCRS_SAMPLES",
        gcrs_samples.iter().flat_map(|(_, position)| *position),
    );
    let mut perturbed = truth_elements;
    perturbed.a_m += 200.0;
    perturbed.i_rad += 1.0e-5;
    perturbed.h += 1.0e-5;
    let scales = [
        1.0e5, 1.0e-3, 1.0e-3, 1.0e-9, 1.0e-3, 1.0e-3, 1.0e-3, 1.0e-7,
    ];
    let mut trf_opts = SolveOptions::default();
    trf_opts.max_nfev = 200;
    let fitted_gcrs = fit_gcrs_trust_region(
        &gcrs_samples,
        &perturbed,
        TimeScale::Utc,
        &scales,
        &trf_opts,
        &NetlibNumerics,
    )
    .unwrap();
    let (eval_pos, eval_vel) =
        position_velocity_gcrs_at_offset(&fitted_gcrs.elements, 1234.5, TimeScale::Utc).unwrap();
    emit_u64_array(
        "REDUCED_GCRS_FITTED",
        [
            fitted_gcrs.elements.a_m,
            fitted_gcrs.elements.i_rad,
            fitted_gcrs.elements.raan_rad,
            fitted_gcrs.elements.raan_rate_rad_s,
            fitted_gcrs.elements.h,
            fitted_gcrs.elements.k,
            fitted_gcrs.elements.arg_lat_rad,
            fitted_gcrs.elements.mean_motion_rad_s,
            fitted_gcrs.stats.rms_m,
            fitted_gcrs.stats.max_m,
        ],
    );
    emit_u64_array("REDUCED_GCRS_POS", eval_pos);
    emit_u64_array("REDUCED_GCRS_VEL", eval_vel);
}

fn main() {
    header_start("reference_models", GUARD);
    rtklib_section();
    araim_section();
    chi2_section();
    attitude_section();
    eclipse_srp_section();
    frames_section();
    analytic_gravity_scoring_section();
    fits_and_reduced_orbit_section();
    header_end(GUARD);
}
