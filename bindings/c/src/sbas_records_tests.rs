//! SBAS logs with every line, messages under a policy, store options and the error budget,
//! against the engine.

use super::*;
use crate::sbas::*;
use crate::sbas_pl::*;
use crate::sbas_records::*;
use sidereon_core::astro::time::convert::{instant_from_gps_week_tow, instant_to_j2000_seconds};
use sidereon_core::sbas::{
    parse_rtklib_log, SbasCorrectionStore, SbasFastCorrections, SbasIgpDelay, SbasIgpMask,
    SbasIonoDelays, SbasLogOptions, SbasMessage, SbasPrnMask, SpareBits,
};
use sidereon_core::sbas_pl::{AirborneModel, DegradationParams, SbasErrorModel};
use std::mem::MaybeUninit;

const EMS: &str = "\
120 18 03 31 23 59 58 4 C611C003FC0003FF40000000000000000000000000039797BB80000017CA1640
120 18 03 31 23 59 59 4 A91EEE7E7EE7777EEEE777E777777EEEE77EEE700000000000000000234C75C0
120 18 04 01 00 00 00 4 C60AC000000003FCC003FFC000013FF8000000000003BB97BB9BBBBB805CAC40
";
const RTKLIB: &str = "\
# a comment

$FRMA,312,259200.0,120,0,0,5308DFFC010005FFC00DFFC009FFDFFC001FFDFFDFFFBABBBBBB9BBB80*79
$FRMA,312,259200.0,120,0,0,5308DFFC010005FFC00DFFC009FFDFFC001FFDFFDFFFBABBBBBB9BBB80*7A
";

fn list<T: Copy>(read: impl Fn(*mut T, usize, *mut usize, *mut usize) -> SidereonStatus) -> Vec<T> {
    let (mut written, mut required) = (0, 0);
    assert_eq!(
        read(ptr::null_mut(), 0, &mut written, &mut required),
        SidereonStatus::Ok
    );
    let mut out: Vec<MaybeUninit<T>> = vec![MaybeUninit::uninit(); required];
    assert_eq!(
        read(
            out.as_mut_ptr().cast(),
            out.len(),
            &mut written,
            &mut required
        ),
        SidereonStatus::Ok
    );
    assert_eq!((written, required), (out.len(), out.len()));
    out.into_iter()
        .map(|row| unsafe { row.assume_init() })
        .collect()
}

type ReadLog = unsafe extern "C" fn(
    *const u8,
    usize,
    *const SidereonSbasLogOptions,
    *mut *mut SidereonSbasLogBlocks,
) -> SidereonStatus;

fn log(
    read: ReadLog,
    text: &str,
    options: Option<SidereonSbasLogOptions>,
) -> (SidereonStatus, *mut SidereonSbasLogBlocks) {
    let mut out = ptr::null_mut();
    let options = options.as_ref().map_or(ptr::null(), ptr::from_ref);
    let status = unsafe { read(text.as_ptr(), text.len(), options, &mut out) };
    (status, out)
}

unsafe fn lines(
    blocks: *const SidereonSbasLogBlocks,
) -> (
    Vec<SidereonSbasSkippedLine>,
    Vec<SidereonSbasRefusedLine>,
    Vec<SidereonSbasDeparture>,
) {
    (
        list(|out, len, w, r| sidereon_sbas_log_blocks_skipped_lines(blocks, out, len, w, r)),
        list(|out, len, w, r| sidereon_sbas_log_blocks_refused_lines(blocks, out, len, w, r)),
        list(|out, len, w, r| sidereon_sbas_log_blocks_departures(blocks, out, len, w, r)),
    )
}

#[test]
fn an_ems_log_is_read_under_its_policy() {
    let strict = SidereonSbasLogOptions {
        policy: SidereonSbasPolicy::Strict as u32,
        has_reference_week: false,
        reference_week: 0,
    };
    for options in [
        None,
        Some(strict),
        Some(SidereonSbasLogOptions {
            policy: 2,
            ..strict
        }),
    ] {
        let (status, blocks) = log(sidereon_sbas_read_ems_log, EMS, options);
        assert_eq!(status, SidereonStatus::InvalidArgument);
        assert!(blocks.is_null());
    }
    let lenient = SidereonSbasLogOptions {
        policy: SidereonSbasPolicy::Lenient as u32,
        ..strict
    };
    let (status, blocks) = log(sidereon_sbas_read_ems_log, EMS, Some(lenient));
    assert_eq!(status, SidereonStatus::Ok);
    unsafe {
        let mut count = 0;
        assert_eq!(
            sidereon_sbas_log_blocks_count(blocks, &mut count),
            SidereonStatus::Ok
        );
        assert_eq!(count, 3);
        let (skipped, refused, departures) = lines(blocks);
        assert!(skipped.is_empty() && refused.is_empty());
        let got: Vec<_> = departures
            .iter()
            .map(|row| {
                assert_eq!(
                    row.kind,
                    SidereonSbasDepartureKind::DeclaredMessageType as u32
                );
                (
                    row.line,
                    row.declared_message_type,
                    row.carried_message_type,
                )
            })
            .collect();
        assert_eq!(got, [(2, 4, 7), (3, 4, 2)]);
        sidereon_sbas_log_blocks_free(blocks);
    }
}

#[test]
fn a_log_accounts_for_every_line() {
    let read = |options| {
        let (status, blocks) = log(sidereon_sbas_read_rtklib_log, RTKLIB, options);
        assert_eq!(status, SidereonStatus::Ok);
        blocks
    };
    unsafe {
        let blocks = read(None);
        let want = parse_rtklib_log(RTKLIB, SbasLogOptions::default()).unwrap();
        let (skipped, refused, departures) = lines(blocks);
        assert!(departures.is_empty() && (*blocks).blocks.is_empty());
        assert_eq!(
            skipped
                .iter()
                .map(|row| (row.line, row.kind))
                .collect::<Vec<_>>(),
            [
                (1, SidereonSbasSkippedLineKind::Comment as u32),
                (2, SidereonSbasSkippedLineKind::Blank as u32)
            ]
        );
        assert_eq!(refused.len(), want.refused_lines.len());
        assert_eq!((refused[0].line, refused[1].line), (3, 4));
        assert_eq!(
            refused[0].kind,
            SidereonSbasLineRefusalKind::AmbiguousWeek as u32
        );
        assert_eq!(refused[0].week, 312);
        sidereon_sbas_log_blocks_free(blocks);

        let blocks = read(Some(SidereonSbasLogOptions {
            policy: 0,
            has_reference_week: true,
            reference_week: 2360,
        }));
        let (_, refused, _) = lines(blocks);
        assert_eq!((*blocks).blocks.len(), 1);
        assert_eq!((&(*blocks).blocks)[0].epoch.week, 2360);
        assert_eq!(refused.len(), 1);
        assert_eq!(
            refused[0].kind,
            SidereonSbasLineRefusalKind::ChecksumMismatch as u32
        );
        assert_eq!(
            (
                refused[0].line,
                refused[0].has_written_checksum,
                refused[0].written_checksum,
                refused[0].computed_checksum
            ),
            (4, true, 0x7a, 0x79)
        );
        sidereon_sbas_log_blocks_free(blocks);

        // The readers without options keep no lines.
        let first = &EMS[..EMS.find('\n').unwrap() + 1];
        let mut blocks = ptr::null_mut();
        assert_eq!(
            sidereon_parse_sbas_ems_lines(first.as_ptr(), first.len(), &mut blocks),
            SidereonStatus::Ok
        );
        let (mut written, mut required) = (0, 0);
        assert_eq!(
            sidereon_sbas_log_blocks_skipped_lines(
                blocks,
                ptr::null_mut(),
                0,
                &mut written,
                &mut required
            ),
            SidereonStatus::InvalidArgument
        );
        sidereon_sbas_log_blocks_free(blocks);
        let mut blocks = ptr::null_mut();
        assert_eq!(
            sidereon_sbas_read_ems_log([0xff].as_ptr(), 1, ptr::null(), &mut blocks),
            SidereonStatus::InvalidToken
        );
    }
}

#[test]
fn an_unknown_preamble_is_read_and_written_back() {
    let mut body: Vec<u8> = (0..29)
        .map(|at| {
            let hex = "5308DFFC010005FFC00DFFC009FFDFFC001FFDFFDFFFBABBBBBB9BBB80";
            u8::from_str_radix(&hex[2 * at..2 * at + 2], 16).unwrap()
        })
        .collect();
    body[0] = 0x12;
    let form = SidereonSbasWireForm::Body226 as u32;
    let decode = |policy| unsafe {
        let mut block = ptr::null_mut();
        let status = sidereon_sbas_block_decode_with_policy(
            body.as_ptr(),
            body.len(),
            form,
            policy,
            &mut block,
        );
        (status, block)
    };
    assert_ne!(
        decode(SidereonSbasPolicy::Strict as u32).0,
        SidereonStatus::Ok
    );
    assert_eq!(decode(7).0, SidereonStatus::InvalidArgument);
    let (status, block) = decode(SidereonSbasPolicy::Lenient as u32);
    assert_eq!(status, SidereonStatus::Ok);
    unsafe {
        let departures: Vec<SidereonSbasDeparture> =
            list(|out, len, w, r| sidereon_sbas_block_departures(block, out, len, w, r));
        assert_eq!(departures.len(), 1);
        assert_eq!(
            departures[0].kind,
            SidereonSbasDepartureKind::UnrecognizedPreamble as u32
        );
        assert_eq!((departures[0].preamble, departures[0].line), (0x12, 0));
        let bytes: Vec<u8> =
            list(|out, len, w, r| sidereon_sbas_block_encode_with_policy(block, 1, out, len, w, r));
        assert_eq!(bytes, body);
        let (mut written, mut required) = (0, 0);
        assert_ne!(
            sidereon_sbas_block_encode_with_policy(
                block,
                0,
                ptr::null_mut(),
                0,
                &mut written,
                &mut required
            ),
            SidereonStatus::Ok
        );
        sidereon_sbas_block_free(block);
    }
}

fn geo() -> GnssSatelliteId {
    sidereon_core::sbas::sbas_prn_to_sat(120).unwrap()
}

fn j2000(week: u32, tow_s: f64) -> f64 {
    instant_to_j2000_seconds(instant_from_gps_week_tow(week, tow_s).unwrap()).unwrap()
}

fn epoch(tow_s: f64) -> f64 {
    j2000(2400, tow_s)
}

/// G01 to G04 with fast corrections and band 4 of the grid, at second 10 of week 2400.
/// The first grid points are not usable.
fn fill(store: &mut SbasCorrectionStore) {
    let at = GnssWeekTow::new(TimeScale::Gpst, 2400, 10.0).unwrap();
    let mut mask = [false; 210];
    mask[..4].fill(true);
    let mut messages = vec![
        SbasMessage::PrnMask(SbasPrnMask {
            preamble: 0x53,
            iodp: 1,
            mask,
            reserved: SpareBits::new(),
        }),
        SbasMessage::IgpMask(SbasIgpMask {
            preamble: 0x53,
            band_number: 4,
            iodi: 0,
            mask: [true; 201],
            reserved: SpareBits(vec![(0, 4), (0, 1)]),
        }),
    ];
    messages.extend((0..14).map(|block_id| {
        let entry = |index| match (block_id, index) {
            (0, 0) => (511, 3),
            (0, 1) => (16, 15),
            _ => (16, 3),
        };
        SbasMessage::IonoDelays(SbasIonoDelays {
            preamble: 0x53,
            band_number: 4,
            block_id,
            iodi: 0,
            entries: core::array::from_fn(|index| {
                let (vertical_delay, givei) = entry(index);
                SbasIgpDelay {
                    vertical_delay,
                    givei,
                }
            }),
            reserved: SpareBits(vec![(0, 7)]),
        })
    }));
    messages.push(SbasMessage::FastCorrections(SbasFastCorrections {
        preamble: 0x53,
        message_type: 2,
        iodf: 0,
        iodp: 1,
        prc: [0; 13],
        udrei: [1; 13],
        reserved: SpareBits::new(),
    }));
    for message in messages {
        store.ingest(&message, geo(), at).unwrap();
    }
}

fn store(options: SidereonSbasStoreOptions) -> *mut SidereonSbasCorrectionStore {
    let mut store = ptr::null_mut();
    unsafe {
        assert_eq!(
            sidereon_sbas_store_new_with_options(&options, &mut store),
            SidereonStatus::Ok
        );
        fill(&mut (*store).inner);
    }
    store
}

const PLAIN: SidereonSbasStoreOptions = SidereonSbasStoreOptions {
    allow_partial: false,
    has_max_staleness: false,
    max_staleness_s: 0.0,
};

#[test]
fn store_options_hold_for_corrected_states() {
    let nav = include_str!("../tests/fixtures/ssr/BRDC00WRD_S_20261820000_G30_G31.rnx");
    let broadcast = BroadcastEphemeris::from_nav(nav).unwrap();
    let sat: GnssSatelliteId = "G30".parse().unwrap();
    let received = GnssWeekTow::new(TimeScale::Gpst, 2425, 345_000.0).unwrap();
    let t0 = j2000(2425, 345_000.0);
    let state = |options: SidereonSbasStoreOptions, age_s: f64| unsafe {
        let mut store = ptr::null_mut();
        assert_eq!(
            sidereon_sbas_store_new_with_options(&options, &mut store),
            SidereonStatus::Ok
        );
        let mut mask = [false; 210];
        mask[29] = true;
        let fast = SbasFastCorrections {
            preamble: 0x53,
            message_type: 2,
            iodf: 0,
            iodp: 1,
            prc: [80; 13],
            udrei: [1; 13],
            reserved: SpareBits::new(),
        };
        for message in [
            SbasMessage::PrnMask(SbasPrnMask {
                preamble: 0x53,
                iodp: 1,
                mask,
                reserved: SpareBits::new(),
            }),
            SbasMessage::FastCorrections(fast),
        ] {
            (*store).inner.ingest(&message, geo(), received).unwrap();
        }
        let corrected =
            sidereon_core::sbas::SbasCorrectedEphemeris::new(&broadcast, &(*store).inner, geo());
        let t = t0 + age_s;
        let corrected_state = corrected
            .try_position_clock_group_delay_selected_at_j2000_s(sat, t, t)
            .unwrap()
            .map(|state| state.value.1);
        let plain = broadcast
            .try_position_clock_group_delay_selected_at_j2000_s(sat, t, t)
            .unwrap()
            .map(|state| state.value.1);
        sidereon_sbas_store_free(store);
        corrected_state != plain && corrected_state.is_some()
    };
    let partial = SidereonSbasStoreOptions {
        allow_partial: true,
        ..PLAIN
    };
    let longer = SidereonSbasStoreOptions {
        has_max_staleness: true,
        max_staleness_s: 100.0,
        ..partial
    };
    // Only a fast correction, 80 steps of 0.125 m.
    assert!(!state(PLAIN, 1.0));
    assert!(state(partial, 1.0));
    assert!(!state(partial, 90.0));
    assert!(state(longer, 90.0));
    assert!(!state(longer, 101.0));
    for limit in [-1.0, f64::NAN] {
        let mut out = ptr::null_mut();
        let options = SidereonSbasStoreOptions {
            max_staleness_s: limit,
            ..longer
        };
        assert_eq!(
            unsafe { sidereon_sbas_store_new_with_options(&options, &mut out) },
            SidereonStatus::InvalidArgument
        );
        assert!(out.is_null());
    }
}

#[test]
fn the_parts_of_the_budget_match_the_engine() {
    use sidereon_core::sbas_pl::{sbas_obliquity_factor, sigma_air_multipath_m};
    type Indicator = unsafe extern "C" fn(u8, *mut bool, *mut f64) -> SidereonStatus;
    type CoreIndicator = fn(u8) -> Option<f64>;
    let indicators: [(Indicator, CoreIndicator); 2] = [
        (
            sidereon_sbas_udre_variance_m2,
            sidereon_core::sbas::udre_variance_m2_for_udrei,
        ),
        (
            sidereon_sbas_give_variance_m2,
            sidereon_core::sbas::give_variance_m2_for_givei,
        ),
    ];
    for (read, core) in indicators {
        for value in 0..=16 {
            let (mut present, mut variance) = (true, f64::NAN);
            let status = unsafe { read(value, &mut present, &mut variance) };
            if value == 16 {
                assert_eq!(status, SidereonStatus::InvalidArgument);
                continue;
            }
            assert_eq!(status, SidereonStatus::Ok);
            assert_eq!(present.then_some(variance), core(value));
        }
    }
    type Elevation = unsafe extern "C" fn(f64, *mut f64) -> SidereonStatus;
    type CoreElevation = fn(f64) -> Option<f64>;
    let elevations: [(Elevation, CoreElevation); 2] = [
        (sidereon_sbas_sigma_air_multipath_m, sigma_air_multipath_m),
        (sidereon_sbas_obliquity_factor, sbas_obliquity_factor),
    ];
    for (read, core) in elevations {
        for elevation in [0.1, 0.7, 1.5, f64::NAN] {
            let mut out = 0.0;
            let status = unsafe { read(elevation, &mut out) };
            assert_eq!(
                (status == SidereonStatus::Ok).then_some(out),
                core(elevation)
            );
        }
    }
    let row = SidereonSbasSisError {
        sat_id: c"G01".as_ptr(),
        sigma_flt_m: 1.0,
        sigma_uire_m: 2.0,
        sigma_air_m: 3.0,
        sigma_tropo_m: 4.0,
    };
    let mut variance = 0.0;
    unsafe {
        assert_eq!(
            sidereon_sbas_sis_error_variance_m2(&row, &mut variance),
            SidereonStatus::Ok
        );
        assert_eq!(variance, 30.0);
        let negative = SidereonSbasSisError {
            sigma_air_m: -3.0,
            ..row
        };
        assert_eq!(
            sidereon_sbas_sis_error_variance_m2(&negative, &mut variance),
            SidereonStatus::InvalidArgument
        );
        assert_eq!(variance, 0.0);
    }
}

#[test]
fn a_geostationary_state_moves_with_its_rates() {
    let mut state: SidereonSbasGeoState = unsafe { std::mem::zeroed() };
    state.position_ecef_m = [42_164_000.0, 100.0, -50.0];
    state.velocity_ecef_m_s = [0.5, -1.0, 2.0];
    state.acceleration_ecef_m_s2 = [0.01, 0.0, -0.02];
    (state.clock_offset_s, state.clock_drift_s_s) = (1e-7, 1e-11);
    state.t0_j2000_s = 1000.0;
    let (mut position, mut clock) = ([0.0; 3], 0.0);
    let mut read = |t| unsafe {
        let status = sidereon_sbas_geo_state_at(&state, t, position.as_mut_ptr(), &mut clock);
        (status, position, clock)
    };
    assert_eq!(
        read(1010.0),
        (
            SidereonStatus::Ok,
            [42_164_005.5, 90.0, -31.0],
            1e-7 + 1e-11 * 10.0
        )
    );
    assert_eq!(
        read(f64::NAN),
        (SidereonStatus::InvalidArgument, [0.0; 3], 0.0)
    );
}

#[test]
fn the_grid_states_its_unusable_points() {
    let store = store(PLAIN);
    unsafe {
        let core = (*store).inner.iono_grid(geo()).unwrap().clone();
        let grid = SidereonSbasIonoGrid { inner: core };
        let points: Vec<SidereonSbasUnavailableIgp> =
            list(|out, len, w, r| sidereon_sbas_iono_grid_unavailable_igps(&grid, out, len, w, r));
        let want = grid.inner.unavailable_igps();
        assert_eq!(points.len(), want.len());
        let mut kinds: Vec<_> = points
            .iter()
            .zip(want)
            .map(|(point, want)| {
                assert_eq!((point.lat_deg, point.lon_deg), (want.lat_deg, want.lon_deg));
                (point.reason, point.vertical_delay, point.givei)
            })
            .collect();
        kinds.sort();
        assert_eq!(
            kinds,
            [
                (SidereonSbasIgpUnavailableReason::DoNotUse as u32, 511, 3),
                (
                    SidereonSbasIgpUnavailableReason::NotMonitored as u32,
                    16,
                    15
                )
            ]
        );
        let (mut present, mut variance) = (false, 0.0);
        let mut covered = 0;
        for (lat, lon) in [(42.5, 2.5), (47.0, 11.0), (-80.0, -170.0)] {
            assert_eq!(
                sidereon_sbas_iono_grid_variance_at_ipp_m2(
                    &grid,
                    lat,
                    lon,
                    &mut present,
                    &mut variance
                ),
                SidereonStatus::Ok
            );
            assert_eq!(
                present.then_some(variance),
                grid.inner.variance_at_ipp(lat, lon)
            );
            covered += usize::from(present);
        }
        assert!((1..3).contains(&covered));
        assert_eq!(
            sidereon_sbas_iono_grid_variance_at_ipp_m2(
                &grid,
                91.0,
                0.0,
                &mut present,
                &mut variance
            ),
            SidereonStatus::InvalidArgument
        );
        sidereon_sbas_store_free(store);
    }
}

#[test]
fn the_error_model_of_a_store_matches_the_engine() {
    let store = store(PLAIN);
    let receiver = SidereonGeodetic {
        lat_rad: 0.8,
        lon_rad: 0.1,
        height_m: 100.0,
    };
    let core_receiver = Wgs84Geodetic::new(0.8, 0.1, 100.0).unwrap();
    let ids = [c"G01", c"G02", c"G03", c"G04"];
    let rows: Vec<_> = [(90.0, 60.0), (270.0, 60.0), (0.0, 50.0), (180.0, 50.0)]
        .into_iter()
        .zip(ids)
        .map(|((azimuth, elevation), id): ((f64, f64), &CStr)| {
            let line = sidereon_core::geometry::line_of_sight_from_az_el_deg(
                azimuth,
                elevation,
                core_receiver,
            )
            .unwrap();
            SidereonSbasProtectionRow {
                sat_id: id.as_ptr(),
                line_of_sight: SidereonLineOfSight {
                    e_x: line.e_x,
                    e_y: line.e_y,
                    e_z: line.e_z,
                },
                system: SidereonGnssSystem::Gps as u32,
                elevation_rad: elevation.to_radians(),
            }
        })
        .collect();
    let systems = [SidereonGnssSystem::Gps as u32];
    let geometry = SidereonSbasProtectionGeometry {
        rows: rows.as_ptr(),
        row_count: rows.len(),
        receiver,
        clock_systems: systems.as_ptr(),
        clock_system_count: 1,
    };
    unsafe {
        let (mut airborne, mut degradation) = (MaybeUninit::uninit(), MaybeUninit::uninit());
        assert_eq!(
            sidereon_sbas_airborne_model_aad_a(airborne.as_mut_ptr()),
            SidereonStatus::Ok
        );
        assert_eq!(
            sidereon_sbas_degradation_params_none(degradation.as_mut_ptr()),
            SidereonStatus::Ok
        );
        let call = |tow_s, rows: &mut [MaybeUninit<SidereonSbasSisError>]| {
            let mut error = MaybeUninit::uninit();
            let (mut written, mut required) = (0, 0);
            let status = sidereon_sbas_error_model_from_store(
                store,
                c"S20".as_ptr(),
                &geometry,
                airborne.as_ptr(),
                epoch(tow_s),
                degradation.as_ptr(),
                if rows.is_empty() {
                    ptr::null_mut()
                } else {
                    rows.as_mut_ptr().cast()
                },
                rows.len(),
                &mut written,
                &mut required,
                error.as_mut_ptr(),
            );
            (status, written, required)
        };
        let mut out = vec![MaybeUninit::uninit(); 4];
        assert_eq!(call(12.0, &mut out), (SidereonStatus::Ok, 4, 4));
        assert_eq!(call(12.0, &mut []), (SidereonStatus::Ok, 0, 4));
        let want = SbasErrorModel::from_store(
            &(*store).inner,
            geo(),
            &sbas_protection_geometry_from_c("test", &geometry).unwrap(),
            &AirborneModel::aad_a(),
            epoch(12.0),
            &DegradationParams::none(),
        )
        .unwrap();
        for ((got, want), stated) in out.iter().zip(&want.rows).zip(&rows) {
            let got = got.assume_init_ref();
            assert_eq!(got.sat_id, stated.sat_id);
            assert_eq!(
                [
                    got.sigma_flt_m,
                    got.sigma_uire_m,
                    got.sigma_air_m,
                    got.sigma_tropo_m
                ],
                [
                    want.sigma_flt_m,
                    want.sigma_uire_m,
                    want.sigma_air_m,
                    want.sigma_tropo_m
                ]
            );
        }
        // Past the 360 s of a fast correction.
        assert_eq!(
            call(400.0, &mut out),
            (SidereonStatus::InvalidArgument, 0, 0)
        );
        sidereon_sbas_store_free(store);
    }
}

/// G01 with UDREI 5 and four grid points in the mask, at second 10 of week 2400: PRN mask,
/// fast corrections, IGP mask and delays as 226-bit messages. The points are 20 N 0 E with
/// GIVEI 15, 20 N 5 E with 5, 25 N 0 E with 7 and 25 N 5 E with 9, and their delays 0.625,
/// 1.5, 2.375 and 3.25 m.
const UNEQUAL_GRID: [&str; 4] = [
    "5306000000000000000000000000000000000000000000000000000040",
    "5308400000000000000000000000000000000000000155555555555540",
    "5348500000000000000000000000000000060000018000000000000000",
    "5369000be13706286a4000000000000000000000000000000000000000",
];

unsafe fn unequal_grid_store() -> *mut SidereonSbasCorrectionStore {
    let mut store = ptr::null_mut();
    assert_eq!(sidereon_sbas_store_new(&mut store), SidereonStatus::Ok);
    let at = SidereonGnssWeekTow {
        system: SidereonTimeScale::Gpst as u32,
        week: 2400,
        tow_s: 10.0,
    };
    for message in UNEQUAL_GRID {
        let bytes: Vec<u8> = (0..message.len())
            .step_by(2)
            .map(|index| u8::from_str_radix(&message[index..index + 2], 16).unwrap())
            .collect();
        let mut block = ptr::null_mut();
        assert_eq!(
            sidereon_sbas_block_decode(
                bytes.as_ptr(),
                bytes.len(),
                SidereonSbasWireForm::Body226 as u32,
                &mut block,
            ),
            SidereonStatus::Ok
        );
        assert_eq!(
            sidereon_sbas_store_ingest(store, block, c"S20".as_ptr(), &at),
            SidereonStatus::Ok
        );
        sidereon_sbas_block_free(block);
    }
    store
}

unsafe fn degradation(
    init: unsafe extern "C" fn(*mut SidereonDegradationParams) -> SidereonStatus,
) -> SidereonDegradationParams {
    let mut params = MaybeUninit::uninit();
    assert_eq!(init(params.as_mut_ptr()), SidereonStatus::Ok);
    params.assume_init()
}

fn last_message() -> String {
    LAST_ERROR.with(|slot| {
        slot.borrow()
            .as_ref()
            .map(|text| text.to_string_lossy().into_owned())
            .unwrap_or_default()
    })
}

/// The status is the same for both; the variance and the message tell them apart.
#[test]
fn invalid_degradation_is_told_from_an_unmonitored_satellite() {
    unsafe {
        let sigma = |udrei: u8, params: &SidereonDegradationParams| {
            let mut out = f64::NAN;
            let status = sidereon_sbas_sigma_flt_m_for_udrei(udrei, params, &mut out);
            (status, out)
        };
        let refused = (SidereonStatus::InvalidArgument, 0.0);
        let default = degradation(sidereon_sbas_degradation_params_default);
        for value in [0.0, -1.0, f64::NAN] {
            let factor = SidereonDegradationParams {
                delta_udre: value,
                ..default
            };
            let term = SidereonDegradationParams {
                eps_fc_m: value,
                ..default
            };
            for params in [factor, term] {
                if value == 0.0 && params.delta_udre == 1.0 {
                    continue;
                }
                assert_eq!(sigma(5, &params), refused);
                assert!(last_message().contains(
                    "delta_udre has to be positive, the other terms non-negative, all finite"
                ));
            }
        }
        for (udrei, monitored) in [(5, true), (14, false), (15, false)] {
            let (mut present, mut variance) = (false, 0.0);
            assert_eq!(
                sidereon_sbas_udre_variance_m2(udrei, &mut present, &mut variance),
                SidereonStatus::Ok
            );
            assert_eq!(present, monitored);
            if !monitored {
                assert_eq!(sigma(udrei, &default), refused);
                assert!(last_message().contains("this udrei has no variance"));
            }
        }
        let large = SidereonDegradationParams {
            eps_fc_m: 1e200,
            rss_udre: true,
            ..default
        };
        let (status, sigma_m) = sigma(5, &large);
        assert_eq!(status, SidereonStatus::Ok);
        near(sigma_m / 1e200, 1.0);
    }
}

fn near(got: f64, want: f64) {
    assert!((got - want).abs() < 1.0e-12, "{got} is not {want}");
}

/// The variance of UDREI 5 is 0.8315 m2, its root 0.911866218257919674 m.
#[test]
fn degradation_terms_are_added_or_squared() {
    unsafe {
        let sigma = |params: SidereonDegradationParams| {
            let mut out = 0.0;
            assert_eq!(
                sidereon_sbas_sigma_flt_m_for_udrei(5, &params, &mut out),
                SidereonStatus::Ok
            );
            out
        };
        let none = degradation(sidereon_sbas_degradation_params_none);
        let default = degradation(sidereon_sbas_degradation_params_default);
        assert_eq!(degradation_params_from_c(&none), DegradationParams::none());
        assert_eq!(
            degradation_params_from_c(&default),
            DegradationParams::default()
        );
        assert_eq!((none.eps_fc_m, default.eps_fc_m), (0.0, 8.0));
        near(sigma(none), 0.911_866_218_257_919_7);
        near(sigma(default), 8.911_866_218_257_92);
        let terms = SidereonDegradationParams {
            delta_udre: 3.0,
            eps_fc_m: 0.5,
            eps_rrc_m: 0.25,
            eps_ltc_m: 1.0,
            eps_er_m: 2.0,
            ..none
        };
        near(sigma(terms), 6.485_598_654_773_759);
        let squared = SidereonDegradationParams {
            rss_udre: true,
            ..terms
        };
        near(sigma(squared), 3.577_149_703_325_260_6);
        let factor = SidereonDegradationParams {
            delta_udre: 3.0,
            ..none
        };
        near(sigma(factor), 2.735_598_654_773_759);
    }
}

/// 23.75 N 3.5 E is inside the triangle of the three monitored points, 21.40625 N
/// 1.40625 E outside of it.
#[test]
fn a_store_gives_the_ionospheric_sigma_of_its_grid_points() {
    unsafe {
        let store = unequal_grid_store();
        let (mut present, mut grid) = (false, ptr::null_mut());
        assert_eq!(
            sidereon_sbas_store_iono_grid(store, c"S20".as_ptr(), &mut present, &mut grid),
            SidereonStatus::Ok
        );
        assert!(present);
        let look = |lat_deg: f64, lon_deg: f64| {
            let receiver = SidereonGeodetic {
                lat_rad: lat_deg.to_radians(),
                lon_rad: lon_deg.to_radians(),
                height_m: 0.0,
            };
            let (mut has_delay, mut delay) = (false, 0.0);
            let (mut has_variance, mut variance) = (false, 0.0);
            assert_eq!(
                sidereon_sbas_iono_grid_slant_delay_m(
                    grid,
                    &receiver,
                    std::f64::consts::FRAC_PI_2,
                    0.0,
                    1_575_420_000.0,
                    &mut has_delay,
                    &mut delay,
                ),
                SidereonStatus::Ok
            );
            assert_eq!(
                sidereon_sbas_iono_grid_variance_at_ipp_m2(
                    grid,
                    lat_deg,
                    lon_deg,
                    &mut has_variance,
                    &mut variance,
                ),
                SidereonStatus::Ok
            );
            (has_delay.then_some(delay), has_variance.then_some(variance))
        };
        let (delay, variance) = look(23.75, 3.5);
        near(delay.unwrap(), 2.55);
        near(variance.unwrap(), 0.608_685);
        assert_eq!(look(21.40625, 1.40625), (None, None));
        sidereon_sbas_iono_grid_free(grid);

        let model = |lat_deg: f64, lon_deg: f64, params: &SidereonDegradationParams| {
            let (lat_rad, lon_rad) = (lat_deg.to_radians(), lon_deg.to_radians());
            let row = SidereonSbasProtectionRow {
                sat_id: c"G01".as_ptr(),
                line_of_sight: SidereonLineOfSight {
                    e_x: lat_rad.cos() * lon_rad.cos(),
                    e_y: lat_rad.cos() * lon_rad.sin(),
                    e_z: lat_rad.sin(),
                },
                system: SidereonGnssSystem::Gps as u32,
                elevation_rad: std::f64::consts::FRAC_PI_2,
            };
            let systems = [SidereonGnssSystem::Gps as u32];
            let geometry = SidereonSbasProtectionGeometry {
                rows: &row,
                row_count: 1,
                receiver: SidereonGeodetic {
                    lat_rad,
                    lon_rad,
                    height_m: 0.0,
                },
                clock_systems: systems.as_ptr(),
                clock_system_count: 1,
            };
            let mut airborne = MaybeUninit::uninit();
            assert_eq!(
                sidereon_sbas_airborne_model_aad_a(airborne.as_mut_ptr()),
                SidereonStatus::Ok
            );
            let mut out = MaybeUninit::<SidereonSbasSisError>::uninit();
            let (mut written, mut required) = (0, 0);
            let mut error = SidereonSbasPlError::None;
            let status = sidereon_sbas_error_model_from_store(
                store,
                c"S20".as_ptr(),
                &geometry,
                airborne.as_ptr(),
                epoch(12.0),
                params,
                out.as_mut_ptr(),
                1,
                &mut written,
                &mut required,
                &mut error,
            );
            if status == SidereonStatus::Ok {
                assert_eq!(written, 1);
                let row = out.assume_init();
                Ok((row.sigma_flt_m, row.sigma_uire_m))
            } else {
                Err((status, error))
            }
        };
        let none = degradation(sidereon_sbas_degradation_params_none);
        let default = degradation(sidereon_sbas_degradation_params_default);
        let ionosphere = SidereonDegradationParams {
            eps_iono_m: 0.75,
            ..none
        };
        for (params, flt, uire) in [
            (none, 0.911_866_218_257_919_7, 0.780_182_670_917_523),
            (default, 8.911_866_218_257_92, 0.780_182_670_917_523),
            (ionosphere, 0.911_866_218_257_919_7, 1.523_210_206_539_390_7),
        ] {
            let (sigma_flt_m, sigma_uire_m) = model(23.75, 3.5, &params).unwrap();
            near(sigma_flt_m, flt);
            near(sigma_uire_m, uire);
            assert_eq!(
                model(21.40625, 1.40625, &params),
                Err((
                    SidereonStatus::InvalidArgument,
                    SidereonSbasPlError::InvalidErrorModel
                ))
            );
        }
        for delta_udre in [0.0, -1.0, f64::NAN] {
            assert_eq!(
                model(
                    23.75,
                    3.5,
                    &SidereonDegradationParams { delta_udre, ..none }
                ),
                Err((
                    SidereonStatus::InvalidArgument,
                    SidereonSbasPlError::InvalidErrorModel
                ))
            );
        }
        sidereon_sbas_store_free(store);
    }
}
