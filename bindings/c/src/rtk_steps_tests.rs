//! The single steps of a baseline and the filter over epochs, against the engine.

use super::*;
use crate::estimation_strategy::*;
use crate::rtk::*;
use crate::rtk_steps::*;
use sidereon_core::rtk as core;
use sidereon_core::rtk_filter::{update_epoch, FilterState};
use std::mem::MaybeUninit;

const BASE: [f64; 3] = [4_075_580.0, 931_853.0, 4_801_569.0];
const ROVER: [f64; 3] = [4_075_590.5, 931_840.25, 4_801_575.75];
const WAVELENGTH_M: f64 = 0.190_293_672_798;

fn filled<T>(init: unsafe extern "C" fn(*mut T) -> SidereonStatus) -> T {
    let mut value = MaybeUninit::uninit();
    unsafe {
        assert_eq!(init(value.as_mut_ptr()), SidereonStatus::Ok);
        value.assume_init()
    }
}

/// A list: the size with no buffer, then the rows, then one row less.
fn listed<T: Copy>(
    call: impl Fn(*mut T, usize, *mut usize, *mut usize) -> SidereonStatus,
) -> Vec<T> {
    let (mut written, mut required) = (9, 0);
    assert_eq!(
        call(ptr::null_mut(), 0, &mut written, &mut required),
        SidereonStatus::Ok
    );
    assert_eq!(written, 0);
    let mut rows = Vec::<T>::with_capacity(required);
    let mut again = 0;
    assert_eq!(
        call(rows.as_mut_ptr(), required, &mut written, &mut again),
        SidereonStatus::Ok
    );
    assert_eq!((written, again), (required, required));
    unsafe { rows.set_len(required) };
    rows
}

fn token_text(token: &SidereonSatelliteToken) -> String {
    let bytes: Vec<u8> = token
        .bytes
        .iter()
        .map(|&b| c_char_to_u8(b))
        .take_while(|&b| b != 0)
        .collect();
    String::from_utf8(bytes).unwrap()
}

fn id_text(id: &SidereonRtkId) -> String {
    let bytes: Vec<u8> = id
        .bytes
        .iter()
        .map(|&b| c_char_to_u8(b))
        .take_while(|&b| b != 0)
        .collect();
    String::from_utf8(bytes).unwrap()
}

/// Satellites 26 600 km from the centre of the Earth, above the base.
fn satellites() -> Vec<(CString, [f64; 3])> {
    let up = {
        let norm = BASE.iter().map(|x| x * x).sum::<f64>().sqrt();
        BASE.map(|x| x / norm)
    };
    let east = {
        let norm = up[0].hypot(up[1]);
        [-up[1] / norm, up[0] / norm, 0.0]
    };
    let north = [
        up[1] * east[2] - up[2] * east[1],
        up[2] * east[0] - up[0] * east[2],
        up[0] * east[1] - up[1] * east[0],
    ];
    [
        (0.1, 0.2),
        (0.9, 0.7),
        (1.0, 2.0),
        (0.8, 3.1),
        (1.1, 4.4),
        (0.6, 5.5),
    ]
    .iter()
    .enumerate()
    .map(|(index, &(tilt, azimuth)): (usize, &(f64, f64))| {
        let position = [0, 1, 2].map(|axis| {
            26.6e6
                * (tilt.cos() * up[axis]
                    + tilt.sin() * (azimuth.cos() * north[axis] + azimuth.sin() * east[axis]))
        });
        (
            CString::new(format!("G{:02}", index + 1)).unwrap(),
            position,
        )
    })
    .collect()
}

fn range(from: [f64; 3], to: [f64; 3]) -> f64 {
    (0..3)
        .map(|i| (from[i] - to[i]).powi(2))
        .sum::<f64>()
        .sqrt()
}

fn observations(
    satellites: &[(CString, [f64; 3])],
    receiver: [f64; 3],
    slip: Option<usize>,
) -> Vec<SidereonRtkArcObservation> {
    satellites
        .iter()
        .enumerate()
        .map(|(index, (id, position))| {
            let distance = range(receiver, *position);
            SidereonRtkArcObservation {
                sat_id: id.as_ptr(),
                ambiguity_id: id.as_ptr(),
                code_m: distance + 0.1 * index as f64,
                phase_m: distance + WAVELENGTH_M * index as f64,
                has_lli: true,
                lli: i64::from(slip == Some(index)),
            }
        })
        .collect()
}

fn core_observations(rows: &[SidereonRtkArcObservation]) -> Vec<core::CodeSmoothingObservation> {
    rows.iter()
        .map(|row| unsafe {
            core::CodeSmoothingObservation {
                satellite_id: CStr::from_ptr(row.sat_id).to_str().unwrap().into(),
                ambiguity_id: CStr::from_ptr(row.ambiguity_id).to_str().unwrap().into(),
                code_m: row.code_m,
                phase_m: row.phase_m,
                lli: row.has_lli.then_some(row.lli),
            }
        })
        .collect()
}

unsafe fn assert_observations(
    epochs: *const SidereonRtkPreparedEpochs,
    index: usize,
    want: &core::CodeSmoothingEpoch,
) {
    for (receiver, want) in [(0, &want.base_observations), (1, &want.rover_observations)] {
        let got = listed(|out, len, written, required| {
            sidereon_rtk_prepared_epochs_observations(
                epochs, index, receiver, out, len, written, required,
            )
        });
        assert_eq!(got.len(), want.len());
        for (got, want) in got.iter().zip(want) {
            assert_eq!(token_text(&got.sat_id), want.satellite_id);
            assert_eq!(id_text(&got.ambiguity_id), want.ambiguity_id);
            assert_eq!(got.code_m.to_bits(), want.code_m.to_bits());
            assert_eq!(got.phase_m.to_bits(), want.phase_m.to_bits());
            assert_eq!(got.has_lli.then_some(got.lli), want.lli);
        }
    }
}

#[test]
fn smoothing_and_cycle_slips_match_the_engine() {
    let satellites = satellites();
    let rows: Vec<_> = (0..4)
        .map(|epoch| {
            let slip = (epoch == 2).then_some(3);
            (
                observations(&satellites, BASE, None),
                observations(&satellites, ROVER, slip),
            )
        })
        .collect();
    let epochs: Vec<_> = rows
        .iter()
        .map(|(base, rover)| SidereonRtkObservationEpoch {
            base: base.as_ptr(),
            base_count: base.len(),
            rover: rover.as_ptr(),
            rover_count: rover.len(),
        })
        .collect();
    let core_epochs: Vec<_> = rows
        .iter()
        .map(|(base, rover)| core::CodeSmoothingEpoch {
            base_observations: core_observations(base),
            rover_observations: core_observations(rover),
        })
        .collect();
    unsafe {
        let mut out = ptr::null_mut();
        assert_eq!(
            sidereon_rtk_smooth_baseline_code(epochs.as_ptr(), 4, 3, &mut out),
            SidereonStatus::Ok
        );
        let want = core::hatch_smooth_baseline_code_epochs(&core_epochs, 3).unwrap();
        let mut count = 0;
        sidereon_rtk_prepared_epochs_epoch_count(out, &mut count);
        assert_eq!(count, want.len());
        for (index, want) in want.iter().enumerate() {
            assert_observations(out, index, want);
        }
        let (mut written, mut required) = (9, 9);
        assert_eq!(
            sidereon_rtk_prepared_epochs_observations(
                out,
                4,
                0,
                ptr::null_mut(),
                0,
                &mut written,
                &mut required
            ),
            SidereonStatus::InvalidArgument
        );
        assert_eq!((written, required), (0, 0));
        sidereon_rtk_prepared_epochs_free(out);

        for (code, policy) in [
            (0, core::CycleSlipPolicy::Error),
            (1, core::CycleSlipPolicy::DropSatellite),
            (2, core::CycleSlipPolicy::SplitArc),
        ] {
            let want = core::prepare_cycle_slip_baseline_epochs(&core_epochs, policy);
            let mut out = ptr::null_mut();
            let status = sidereon_rtk_prepare_cycle_slips(epochs.as_ptr(), 4, code, &mut out);
            let Ok(want) = want else {
                assert_eq!(code, 0);
                assert_ne!(status, SidereonStatus::Ok);
                assert!(out.is_null());
                continue;
            };
            assert_eq!(status, SidereonStatus::Ok);
            for (index, want) in want.epochs.iter().enumerate() {
                assert_observations(out, index, want);
            }
            let dropped = listed(|rows, len, written, required| {
                sidereon_rtk_prepared_epochs_dropped_satellites(out, rows, len, written, required)
            });
            let dropped: Vec<_> = dropped.iter().map(token_text).collect();
            assert_eq!(dropped, want.dropped_sats);
            assert_eq!(dropped.len(), usize::from(code == 1));
            let split = listed(|rows, len, written, required| {
                sidereon_rtk_prepared_epochs_split_arcs(out, rows, len, written, required)
            });
            assert_eq!(split.len(), want.split_arcs.len());
            assert_eq!(split.is_empty(), code != 2);
            sidereon_rtk_prepared_epochs_free(out);
        }
        for (rows, count, policy) in [(epochs.as_ptr(), 0, 1), (epochs.as_ptr(), 4, 9)] {
            let mut out = ptr::null_mut();
            assert_eq!(
                sidereon_rtk_prepare_cycle_slips(rows, count, policy, &mut out),
                SidereonStatus::InvalidArgument
            );
            assert!(out.is_null());
        }
    }
}

#[test]
fn dual_cycle_slips_match_the_engine() {
    let satellites = satellites();
    let (f1, f2) = (1_575_420_000.0, 1_227_600_000.0);
    let light = sidereon_core::constants::C_M_S;
    let row = |receiver: [f64; 3], index: usize, slip: bool| {
        let (id, position) = &satellites[index];
        let distance = range(receiver, *position);
        SidereonRtkDualCycleSlipObservation {
            sat_id: id.as_ptr(),
            observation: SidereonRtkDualFrequencyObservation {
                ambiguity_id: id.as_ptr(),
                p1_m: distance,
                p2_m: distance + 1.0,
                phi1_cycles: distance * f1 / light + if slip { 40.0 } else { 0.0 },
                phi2_cycles: distance * f2 / light,
                f1_hz: f1,
                f2_hz: f2,
                has_lli1: false,
                lli1: 0,
                has_lli2: false,
                lli2: 0,
            },
        }
    };
    let rows: Vec<_> = (0..4)
        .map(|epoch| {
            let list = |receiver, slip: bool| -> Vec<_> {
                (0..satellites.len())
                    .map(|index| row(receiver, index, slip && index == 2 && epoch >= 2))
                    .collect()
            };
            let key = CString::new(format!("epoch {epoch}")).unwrap();
            (key, list(BASE, false), list(ROVER, true))
        })
        .collect();
    let epochs: Vec<_> = rows
        .iter()
        .enumerate()
        .map(
            |(index, (key, base, rover))| SidereonRtkDualObservationEpoch {
                epoch_sort_key: key.as_ptr(),
                has_gap_time_s: true,
                gap_time_s: 30.0 * index as f64,
                gap_epoch: ptr::null(),
                base: base.as_ptr(),
                base_count: base.len(),
                rover: rover.as_ptr(),
                rover_count: rover.len(),
            },
        )
        .collect();
    let core_rows = |rows: &[SidereonRtkDualCycleSlipObservation]| {
        rows.iter()
            .map(|row| core::DualCycleSlipObservation {
                satellite_id: unsafe { CStr::from_ptr(row.sat_id) }
                    .to_str()
                    .unwrap()
                    .into(),
                ambiguity_id: unsafe { CStr::from_ptr(row.sat_id) }
                    .to_str()
                    .unwrap()
                    .into(),
                p1_m: row.observation.p1_m,
                p2_m: row.observation.p2_m,
                phi1_cycles: row.observation.phi1_cycles,
                phi2_cycles: row.observation.phi2_cycles,
                f1_hz: f1,
                f2_hz: f2,
                lli1: None,
                lli2: None,
            })
            .collect::<Vec<_>>()
    };
    let core_epochs: Vec<_> = rows
        .iter()
        .enumerate()
        .map(|(index, (key, base, rover))| core::DualCycleSlipEpoch {
            epoch_sort_key: key.to_str().unwrap().into(),
            gap_time_s: Some(30.0 * index as f64),
            gap_epoch: None,
            base_observations: core_rows(base),
            rover_observations: core_rows(rover),
        })
        .collect();
    let options = filled(crate::combination::sidereon_cycle_slip_options_init);
    unsafe {
        for (code, policy) in [
            (1, core::CycleSlipPolicy::DropSatellite),
            (2, core::CycleSlipPolicy::SplitArc),
        ] {
            let want = core::prepare_dual_cycle_slip_baseline_epochs(
                &core_epochs,
                policy,
                cycle_slip_options_from_c(&options),
            )
            .unwrap();
            let config = SidereonRtkDualCycleSlipConfig {
                policy: code,
                options,
            };
            let mut out = ptr::null_mut();
            assert_eq!(
                sidereon_rtk_prepare_dual_cycle_slips(epochs.as_ptr(), 4, &config, &mut out),
                SidereonStatus::Ok
            );
            let mut count = 0;
            sidereon_rtk_prepared_dual_epochs_epoch_count(out, &mut count);
            assert_eq!(count, want.epochs.len());
            for (index, want) in want.epochs.iter().enumerate() {
                for (receiver, want) in
                    [(0, &want.base_observations), (1, &want.rover_observations)]
                {
                    let got = listed(|rows, len, written, required| {
                        sidereon_rtk_prepared_dual_epochs_observations(
                            out, index, receiver, rows, len, written, required,
                        )
                    });
                    assert_eq!(got.len(), want.len());
                    for (got, want) in got.iter().zip(want) {
                        assert_eq!(token_text(&got.sat_id), want.satellite_id);
                        assert_eq!(id_text(&got.observation.ambiguity_id), want.ambiguity_id);
                        assert_eq!(
                            got.observation.phi1_cycles.to_bits(),
                            want.phi1_cycles.to_bits()
                        );
                    }
                }
            }
            let dropped = listed(|rows, len, written, required| {
                sidereon_rtk_prepared_dual_epochs_dropped_satellites(
                    out, rows, len, written, required,
                )
            });
            let dropped: Vec<_> = dropped.iter().map(token_text).collect();
            assert_eq!(dropped, want.dropped_sats);
            assert_eq!(dropped.is_empty(), code != 1);
            let split = listed(|rows, len, written, required| {
                sidereon_rtk_prepared_dual_epochs_split_arcs(out, rows, len, written, required)
            });
            assert_eq!(split.len(), want.split_arcs.len());
            assert_eq!(split.is_empty(), code != 2);
            sidereon_rtk_prepared_dual_epochs_free(out);
        }
    }
}

#[test]
fn masks_references_and_differences_match_the_engine() {
    let satellites = satellites();
    let entries: Vec<_> = satellites
        .iter()
        .map(|(id, pos)| SidereonRtkArcPositionEntry {
            id: id.as_ptr(),
            pos: *pos,
        })
        .collect();
    let ids: Vec<_> = satellites.iter().map(|(id, _)| id.as_ptr()).collect();
    let names: Vec<String> = satellites
        .iter()
        .map(|(id, _)| id.to_str().unwrap().into())
        .collect();
    let positions: BTreeMap<String, [f64; 3]> = names
        .iter()
        .cloned()
        .zip(satellites.iter().map(|(_, pos)| *pos))
        .collect();
    let base = observations(&satellites, BASE, None);
    let rover = observations(&satellites, ROVER, None);
    let single = |rows: &[SidereonRtkArcObservation]| {
        core_observations(rows)
            .into_iter()
            .map(|row| core::Observation {
                satellite_id: row.satellite_id,
                ambiguity_id: row.ambiguity_id,
                code_m: row.code_m,
                phase_m: row.phase_m,
            })
            .collect::<Vec<_>>()
    };
    unsafe {
        let epoch = SidereonRtkPositionEpoch {
            positions: entries.as_ptr(),
            position_count: entries.len(),
        };
        let core_epoch = core::ElevationMaskEpoch {
            satellite_positions_m: positions.clone(),
        };
        let want = core::apply_elevation_mask(BASE, &[core_epoch], 30.0).unwrap();
        let mut out = ptr::null_mut();
        assert_eq!(
            sidereon_rtk_apply_elevation_mask(BASE.as_ptr(), &epoch, 1, 30.0, &mut out),
            SidereonStatus::Ok
        );
        let kept = listed(|rows, len, written, required| {
            sidereon_rtk_elevation_mask_result_kept_satellites(out, 0, rows, len, written, required)
        });
        let masked = listed(|rows, len, written, required| {
            sidereon_rtk_elevation_mask_result_masked_satellites(out, rows, len, written, required)
        });
        assert_eq!(
            kept.iter().map(token_text).collect::<Vec<_>>(),
            want.epochs[0].kept_satellite_ids
        );
        assert_eq!(
            masked.iter().map(token_text).collect::<Vec<_>>(),
            want.masked_satellite_ids
        );
        assert!(!kept.is_empty() && !masked.is_empty());
        sidereon_rtk_elevation_mask_result_free(out);

        let epoch = SidereonRtkReferenceEpoch {
            satellites: ids.as_ptr(),
            satellite_count: ids.len(),
            positions: entries.as_ptr(),
            position_count: entries.len(),
        };
        let core_epoch = core::BaselineReferenceEpoch {
            available_satellite_ids: names.clone(),
            satellite_positions_m: positions,
        };
        let want = core::baseline_reference_satellites(
            BASE,
            &[core_epoch],
            core::BaselineReferenceSelection::Auto,
        )
        .unwrap();
        let got = listed(|rows, len, written, required| {
            sidereon_rtk_baseline_reference_satellites(
                BASE.as_ptr(),
                &epoch,
                1,
                0,
                ptr::null(),
                ptr::null(),
                0,
                rows,
                len,
                written,
                required,
            )
        });
        assert_eq!(
            got.iter()
                .map(|row| token_text(&row.sat_id))
                .collect::<Vec<_>>(),
            want.values().cloned().collect::<Vec<_>>()
        );

        let elevations: Vec<_> = ids
            .iter()
            .enumerate()
            .map(|(index, &sat_id)| SidereonRtkSatelliteElevation {
                sat_id,
                elevation: 10.0 + index as f64,
            })
            .collect();
        let core_elevations: BTreeMap<String, f64> = names
            .iter()
            .enumerate()
            .map(|(index, name)| (name.clone(), 10.0 + index as f64))
            .collect();
        for count in [0, elevations.len()] {
            let list = if count == 0 {
                ptr::null()
            } else {
                elevations.as_ptr()
            };
            let auto = core::ReferenceSelection::Auto;
            let want = if count == 0 {
                core::double_differences(&single(&base), &single(&rover), auto)
            } else {
                core::double_differences_with_elevations(
                    &single(&base),
                    &single(&rover),
                    auto,
                    &core_elevations,
                )
            }
            .unwrap();
            let mut out = ptr::null_mut();
            assert_eq!(
                sidereon_rtk_double_differences(
                    base.as_ptr(),
                    base.len(),
                    rover.as_ptr(),
                    rover.len(),
                    0,
                    ptr::null(),
                    ptr::null(),
                    0,
                    list,
                    count,
                    &mut out,
                ),
                SidereonStatus::Ok
            );
            let rows = listed(|rows, len, written, required| {
                sidereon_rtk_double_differences_rows(out, rows, len, written, required)
            });
            assert_eq!(rows.len(), want.double_differences.len());
            for (got, want) in rows.iter().zip(&want.double_differences) {
                assert_eq!(token_text(&got.sat_id), want.satellite_id);
                assert_eq!(
                    token_text(&got.reference_sat_id),
                    want.reference_satellite_id
                );
                assert_eq!(got.code_m.to_bits(), want.code_m.to_bits());
                assert_eq!(got.phase_m.to_bits(), want.phase_m.to_bits());
            }
            let references = listed(|rows, len, written, required| {
                sidereon_rtk_double_differences_references(out, rows, len, written, required)
            });
            let expected = if count == 0 { "G01" } else { "G06" };
            assert_eq!(token_text(&references[0].sat_id), expected);
            sidereon_rtk_double_differences_free(out);
        }
        // An empty list that is stated is not the same as none.
        let mut out = ptr::null_mut();
        assert_eq!(
            sidereon_rtk_double_differences(
                base.as_ptr(),
                base.len(),
                rover.as_ptr(),
                rover.len(),
                0,
                ptr::null(),
                ptr::null(),
                0,
                elevations.as_ptr(),
                0,
                &mut out,
            ),
            SidereonStatus::InvalidArgument
        );
        assert!(out.is_null());
    }
}

fn measurement(id: &CStr, position: [f64; 3], cycles: f64) -> SidereonRtkSatMeasurement {
    let (base, rover) = (range(BASE, position), range(ROVER, position));
    SidereonRtkSatMeasurement {
        sat_id: id.as_ptr(),
        sd_ambiguity_id: id.as_ptr(),
        base_code_m: base,
        base_phase_m: base,
        rover_code_m: rover,
        rover_phase_m: rover + cycles * WAVELENGTH_M,
        base_tx_pos: position,
        rover_tx_pos: position,
        pos: position,
    }
}

#[test]
fn the_filter_follows_the_engine_over_epochs() {
    let satellites = satellites();
    let measured: Vec<_> = satellites
        .iter()
        .enumerate()
        .map(|(index, (id, pos))| measurement(id, *pos, 3.0 * index as f64))
        .collect();
    let epoch = SidereonRtkEpoch {
        references: measured.as_ptr(),
        reference_count: 1,
        nonref: measured[1..].as_ptr(),
        nonref_count: measured.len() - 1,
        has_velocity_mps: false,
        velocity_mps: [0.0; 3],
        dt_s: 1.0,
    };
    let scale: Vec<_> = satellites
        .iter()
        .map(|(id, _)| SidereonRtkFloatMapEntry {
            id: id.as_ptr(),
            value: WAVELENGTH_M,
        })
        .collect();
    let offsets: Vec<_> = scale
        .iter()
        .map(|entry| SidereonRtkFloatMapEntry {
            value: 0.0,
            ..*entry
        })
        .collect();
    let mut config = filled(sidereon_rtk_filter_update_config_init);
    config.base_ecef_m = BASE;
    config.wavelengths_m = scale.as_ptr();
    config.wavelength_count = scale.len();
    config.offsets_m = offsets.as_ptr();
    config.offset_count = offsets.len();
    let reference = SidereonRtkFilterReference {
        system: SidereonGnssSystem::Gps as u32,
        ambiguity_id: satellites[0].0.as_ptr(),
    };
    let start = [0, 1, 2].map(|i| ROVER[i] - BASE[i] + 0.5);
    unsafe {
        let mut filter = ptr::null_mut();
        assert_eq!(
            sidereon_rtk_filter_new(&reference, 1, start.as_ptr(), 10.0, 100.0, &mut filter),
            SidereonStatus::Ok
        );
        let mut state = FilterState::new(
            BTreeMap::from([("G".to_string(), "G01".to_string())]),
            start,
            10.0,
            100.0,
        )
        .unwrap();
        let core_epoch = rtk_epochs_from_c("test", &epoch, 1).unwrap().remove(0);
        let model = rtk_model_from_c("test", &config.model).unwrap();
        let options = rtk_arc_update_opts_from_c("test", &config.options).unwrap();
        let map = |value: f64| -> BTreeMap<String, f64> {
            satellites
                .iter()
                .map(|(id, _)| (id.to_str().unwrap().to_string(), value))
                .collect()
        };
        let mut was_fixed = false;
        for step in 1..=3 {
            let want = update_epoch(
                state,
                &core_epoch,
                BASE,
                &model,
                &map(WAVELENGTH_M),
                &map(0.0),
                &options,
            )
            .unwrap();
            let mut update = ptr::null_mut();
            assert_eq!(
                sidereon_rtk_filter_update(filter, &epoch, &config, &mut update),
                SidereonStatus::Ok
            );
            let mut info = MaybeUninit::uninit();
            sidereon_rtk_filter_update_info(update, info.as_mut_ptr());
            let info = info.assume_init();
            assert_eq!(
                info.reported_baseline_m.map(f64::to_bits),
                want.reported_baseline_m.map(f64::to_bits)
            );
            assert_eq!(info.integer_fixed, want.integer_fixed);
            was_fixed |= info.integer_fixed;
            let residuals = listed(|rows, len, written, required| {
                sidereon_rtk_filter_update_residuals(update, rows, len, written, required)
            });
            assert_eq!(residuals.len(), want.residuals.len());
            assert_eq!(residuals.len(), info.residual_count);
            let newly = listed(|rows, len, written, required| {
                sidereon_rtk_filter_update_newly_fixed(update, rows, len, written, required)
            });
            assert_eq!(
                newly.iter().map(id_text).collect::<Vec<_>>(),
                want.newly_fixed
            );
            sidereon_rtk_filter_update_free(update);

            let mut numbers = MaybeUninit::uninit();
            sidereon_rtk_filter_state(filter, numbers.as_mut_ptr());
            let numbers = numbers.assume_init();
            assert_eq!(numbers.epoch_count, step);
            assert_eq!(
                numbers.baseline_m.map(f64::to_bits),
                want.state.baseline_m.map(f64::to_bits)
            );
            let information = listed(|rows, len, written, required| {
                sidereon_rtk_filter_information(filter, rows, len, written, required)
            });
            let flat: Vec<f64> = want.state.information.clone();
            assert_eq!(information, flat);
            state = want.state;
        }
        assert!(was_fixed);

        // A filter made of the parts of another goes on in the same way.
        let numbers = {
            let mut numbers = MaybeUninit::uninit();
            sidereon_rtk_filter_state(filter, numbers.as_mut_ptr());
            numbers.assume_init()
        };
        let ambiguities = listed(|rows, len, written, required| {
            sidereon_rtk_filter_ambiguities(filter, rows, len, written, required)
        });
        let held = listed(|rows, len, written, required| {
            sidereon_rtk_filter_held_ambiguities(filter, rows, len, written, required)
        });
        let information = listed(|rows, len, written, required| {
            sidereon_rtk_filter_information(filter, rows, len, written, required)
        });
        assert!(!held.is_empty());
        let entries: Vec<_> = ambiguities
            .iter()
            .map(|row| SidereonRtkFloatMapEntry {
                id: row.id.bytes.as_ptr(),
                value: row.value_m,
            })
            .collect();
        let fixed: Vec<_> = held
            .iter()
            .map(|row| SidereonRtkHeldAmbiguity {
                id: row.id.bytes.as_ptr(),
                cycles: row.cycles,
                has_value_m: row.has_value_m,
                value_m: row.value_m,
            })
            .collect();
        let mut parts = SidereonRtkFilterState {
            version: numbers.version,
            references: &reference,
            reference_count: 1,
            baseline_m: numbers.baseline_m,
            ambiguities: entries.as_ptr(),
            ambiguity_count: entries.len(),
            information: information.as_ptr(),
            information_count: information.len(),
            ambiguity_prior_sigma_m: numbers.ambiguity_prior_sigma_m,
            epoch_count: numbers.epoch_count,
            fixed: fixed.as_ptr(),
            fixed_count: fixed.len(),
        };
        let mut second = ptr::null_mut();
        assert_eq!(
            sidereon_rtk_filter_from_state(&parts, &mut second),
            SidereonStatus::Ok
        );
        let mut ends = Vec::new();
        // An update refuses a state of another version.
        parts.version += 1;
        let mut newer = ptr::null_mut();
        assert_eq!(
            sidereon_rtk_filter_from_state(&parts, &mut newer),
            SidereonStatus::Ok
        );
        let mut update = ptr::null_mut();
        assert_eq!(
            sidereon_rtk_filter_update(newer, &epoch, &config, &mut update),
            SidereonStatus::InvalidArgument
        );
        assert!(crate::source_positioning_tests::last_message().contains("version"));
        sidereon_rtk_filter_free(newer);
        parts.version -= 1;
        for filter in [filter, second] {
            let mut update = ptr::null_mut();
            assert_eq!(
                sidereon_rtk_filter_update(filter, &epoch, &config, &mut update),
                SidereonStatus::Ok
            );
            sidereon_rtk_filter_update_free(update);
            ends.push(listed(|rows: *mut f64, len, written, required| {
                sidereon_rtk_filter_information(filter, rows, len, written, required)
            }));
            sidereon_rtk_filter_free(filter);
        }
        assert_eq!(ends[0], ends[1]);
        parts.information_count -= 1;
        let mut refused = ptr::null_mut();
        assert_eq!(
            sidereon_rtk_filter_from_state(&parts, &mut refused),
            SidereonStatus::InvalidArgument
        );
        assert!(refused.is_null());
    }
}

#[test]
fn strategies_name_the_recipe_of_the_engine() {
    unsafe {
        for technique in 0..3 {
            let mut strategy = MaybeUninit::uninit();
            assert_eq!(
                sidereon_estimation_strategy_canonical(technique, strategy.as_mut_ptr()),
                SidereonStatus::Ok
            );
            let mut strategy: SidereonEstimationStrategy = strategy.assume_init();
            assert!(strategy.canonical);
            let mut recipe = MaybeUninit::uninit();
            assert_eq!(
                sidereon_estimation_strategy_recipe(&strategy, recipe.as_mut_ptr()),
                SidereonStatus::Ok
            );
            // SciPy is a target of no technique.
            strategy.canonical = false;
            strategy.target = SidereonEstimationTarget::Scipy as u32;
            assert_ne!(
                sidereon_estimation_strategy_recipe(&strategy, recipe.as_mut_ptr()),
                SidereonStatus::Ok
            );
        }
        let mut strategy = MaybeUninit::<SidereonEstimationStrategy>::uninit();
        assert_eq!(
            sidereon_estimation_strategy_canonical(3, strategy.as_mut_ptr()),
            SidereonStatus::InvalidArgument
        );
    }
}
