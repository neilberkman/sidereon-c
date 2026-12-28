//! Scenarios over ephemeris sources, their digests, and simulated observations as input
//! of a solve and as a RINEX file.

use super::*;
use crate::ephemeris_source::*;
use crate::ionex::*;
use crate::rinex::*;
use crate::scenario::*;
use crate::scenario_tools::*;
use crate::source_positioning_tests::last_message;
use sidereon_core::scenario::*;
use std::mem::MaybeUninit;

const SP3: &[u8] = include_bytes!("../tests/fixtures/sp3/GRG0MGXFIN_20201760000_01D_15M_ORB.SP3");
const IONEX: &[u8] = include_bytes!("../tests/fixtures/ionex/synthetic_2map_7x7.20i");
const START: f64 = 646_268_400.0;

fn ok(status: SidereonStatus) {
    assert_eq!(status, SidereonStatus::Ok, "{}", last_message());
}

fn filled<T>(call: impl FnOnce(*mut T) -> SidereonStatus) -> T {
    let mut out = MaybeUninit::<T>::zeroed();
    ok(call(out.as_mut_ptr()));
    unsafe { out.assume_init() }
}

/// The rows of a list: the number of them first, then the rows.
fn list<T>(
    call: impl Fn(*mut T, usize, *mut usize, *mut usize) -> SidereonStatus,
) -> Result<Vec<T>, SidereonStatus> {
    let (mut written, mut required) = (9, 9);
    let status = call(ptr::null_mut(), 0, &mut written, &mut required);
    if status != SidereonStatus::Ok {
        assert_eq!((written, required), (0, 0));
        return Err(status);
    }
    let mut rows = Vec::with_capacity(required);
    ok(call(
        rows.as_mut_ptr(),
        required,
        &mut written,
        &mut required,
    ));
    unsafe { rows.set_len(written) };
    assert_eq!(written, required);
    Ok(rows)
}

fn scenario(kind: ScenarioExternalProductKind, digest: &str) -> Scenario {
    let satellites = [2, 5, 13, 15, 21, 29]
        .into_iter()
        .map(|prn| GnssSatelliteId::new(GnssSystem::Gps, prn).unwrap())
        .collect();
    Scenario {
        schema_version: SCENARIO_SCHEMA_VERSION,
        seed: DEFAULT_SCENARIO_SEED,
        epochs: ScenarioEpochRange {
            start_j2000_s: START,
            count: 2,
            cadence_s: 30.0,
        },
        receiver: ScenarioReceiver::StaticGeodetic {
            position: ScenarioGeodeticPosition {
                lat_rad: 0.88,
                lon_rad: 0.22,
                height_m: 300.0,
            },
        },
        constellation: ScenarioConstellation::ExternalProducts {
            source: ScenarioExternalProduct {
                kind,
                product_id: "orbits".into(),
                content_digest: digest.into(),
            },
            satellites,
        },
        signals: vec![ScenarioSignal::l1_ca(GnssSystem::Gps)],
        error_budget: ScenarioErrorBudget {
            elevation_mask_deg: -90.0,
            ..Default::default()
        },
    }
}

fn json(scenario: &Scenario) -> String {
    serde_json::to_string(scenario).unwrap()
}

fn fingerprint(
    json: &str,
    source: *const SidereonEphemerisSourceRef,
) -> Result<String, SidereonStatus> {
    list(|out, len, written, required| unsafe {
        sidereon_scenario_source_fingerprint(
            json.as_ptr(),
            json.len(),
            source,
            ptr::null(),
            0,
            out,
            len,
            written,
            required,
        )
    })
    .map(|text| String::from_utf8(text).unwrap())
}

fn simulate(
    json: &str,
    source: *const SidereonEphemerisSourceRef,
    max_epochs: u64,
) -> Result<*mut SidereonScenarioSimulation, SidereonStatus> {
    let mut out = ptr::null_mut();
    let status = unsafe {
        sidereon_scenario_simulate_json_with_source(
            json.as_ptr(),
            json.len(),
            source,
            ptr::null(),
            max_epochs,
            &mut out,
        )
    };
    if status == SidereonStatus::Ok {
        Ok(out)
    } else {
        assert!(out.is_null());
        Err(status)
    }
}

fn result_text(simulation: *const SidereonScenarioSimulation) -> Vec<u8> {
    list(|out, len, written, required| unsafe {
        sidereon_scenario_simulation_json(simulation, out, len, written, required)
    })
    .unwrap()
}

#[test]
fn a_source_with_its_digest_gives_the_simulation_of_the_product() {
    unsafe {
        let sp3 = filled(|out| sidereon_sp3_load(SP3.as_ptr(), SP3.len(), out));
        let source = filled(|out| sidereon_ephemeris_source_ref_sp3(sp3, out));
        let pending = json(&scenario(ScenarioExternalProductKind::Sp3, "pending"));
        let digest = fingerprint(&pending, &source).unwrap();
        assert_eq!(
            simulate(&pending, &source, 0),
            Err(SidereonStatus::InvalidArgument)
        );
        let text = json(&scenario(ScenarioExternalProductKind::Sp3, &digest));
        assert_eq!(fingerprint(&text, &source).unwrap(), digest);

        let of_source = simulate(&text, &source, 0).unwrap();
        let of_product = filled(|out| {
            sidereon_scenario_simulate_json_with_sp3(text.as_ptr(), text.len(), sp3, out)
        });
        assert_eq!(result_text(of_source), result_text(of_product));

        // The limit of epochs, and a source of another kind than the declared one.
        assert_ne!(simulate(&text, &source, 1).err(), None);
        let broadcast = json(&scenario(ScenarioExternalProductKind::Broadcast, &digest));
        assert_eq!(
            simulate(&broadcast, &source, 0),
            Err(SidereonStatus::InvalidArgument)
        );
        assert!(last_message().contains("kind"), "{}", last_message());
        assert!(simulate(&text, ptr::null(), 0).is_err());
        assert_eq!(
            fingerprint(&text, ptr::null()),
            Err(SidereonStatus::NullPointer)
        );

        let rows = |index| {
            list(|out, len, written, required| {
                sidereon_scenario_epoch_pseudoranges(of_source, index, out, len, written, required)
            })
        };
        let set = simulate_scenario_with_source(
            &serde_json::from_str(&text).unwrap(),
            &DeclaredScenarioSource::new(
                &(*sp3).inner,
                ScenarioExternalProduct {
                    kind: ScenarioExternalProductKind::Sp3,
                    product_id: "orbits".into(),
                    content_digest: digest.clone(),
                },
            ),
        )
        .unwrap();
        for index in 0..2 {
            let expected = set.spp_observations_for_epoch(index);
            let found = rows(index).unwrap();
            assert_eq!(found.len(), 6);
            for (found, expected) in found.iter().zip(&expected) {
                assert_eq!(
                    found.sat_id.bytes,
                    satellite_token(expected.satellite_id).bytes
                );
                assert_eq!(
                    found.pseudorange_m.to_bits(),
                    expected.pseudorange_m.to_bits()
                );
            }
        }
        assert_eq!(rows(2).err(), Some(SidereonStatus::InvalidArgument));

        let obs = filled(|out| sidereon_scenario_to_rinex_obs(of_source, out));
        let file = list(|out, len, written, required| {
            sidereon_rinex_obs_to_rinex_text(obs, out, len, written, required)
        })
        .unwrap_or_else(|_| panic!("{}", last_message()));
        let file = String::from_utf8(file).unwrap();
        assert_eq!(file.lines().filter(|line| line.starts_with('>')).count(), 2);
        assert!(file.contains("\nG13"), "{file}");
        sidereon_rinex_obs_free(obs);
        sidereon_scenario_simulation_free(of_source);
        sidereon_scenario_simulation_free(of_product);
        sidereon_sp3_free(sp3);
    }
}

#[test]
fn a_scenario_is_checked_and_listed_without_a_product() {
    let text = json(&scenario(ScenarioExternalProductKind::Tle, "pending"));
    let validate =
        |text: &str| unsafe { sidereon_scenario_validate_json(text.as_ptr(), text.len()) };
    ok(validate(&text));
    let mut broken = scenario(ScenarioExternalProductKind::Tle, "pending");
    broken.epochs.cadence_s = -1.0;
    assert_eq!(validate(&json(&broken)), SidereonStatus::InvalidArgument);
    assert_eq!(validate("{"), SidereonStatus::InvalidArgument);

    let epochs = |max_epochs| {
        list(|out, len, written, required| unsafe {
            sidereon_scenario_epochs_from_json(
                text.as_ptr(),
                text.len(),
                max_epochs,
                out,
                len,
                written,
                required,
            )
        })
    };
    assert_eq!(epochs(0).unwrap(), [START, START + 30.0]);
    assert_eq!(epochs(2).unwrap().len(), 2);
    assert!(epochs(1).is_err());
    let satellites: Vec<SidereonSatelliteToken> = list(|out, len, written, required| unsafe {
        sidereon_scenario_satellites_from_json(
            text.as_ptr(),
            text.len(),
            out,
            len,
            written,
            required,
        )
    })
    .unwrap();
    let expected: Vec<_> = scenario(ScenarioExternalProductKind::Tle, "pending")
        .satellites()
        .into_iter()
        .map(|sat| satellite_token(sat).bytes)
        .collect();
    assert_eq!(
        satellites.iter().map(|sat| sat.bytes).collect::<Vec<_>>(),
        expected
    );
}

#[test]
fn the_digest_of_an_ionosphere_product_is_that_of_the_engine() {
    unsafe {
        let ionex = filled(|out| sidereon_ionex_parse(IONEX.as_ptr(), IONEX.len(), out));
        let digest = list(|out, len, written, required| {
            sidereon_ionex_content_fingerprint(ionex, out, len, written, required)
        })
        .unwrap();
        assert_eq!(
            String::from_utf8(digest).unwrap(),
            ionex_content_fingerprint(&(*ionex).inner).unwrap()
        );
        sidereon_ionex_free(ionex);
    }
}
