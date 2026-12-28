//! Records of a broadcast product against the engine.

use super::*;
use crate::broadcast_records::*;
use crate::rinex_nav_file_tests::mixed_text;
use sidereon_core::broadcast_comparison::{
    compare_window_epochs, compare_window_with_limit, CompareWindow,
};
use sidereon_core::ephemeris::{is_beidou_geo, satellite_state_cnav, CnavRates};
use sidereon_core::rinex::nav::BroadcastRecord;
use std::ffi::CString;
use std::mem::MaybeUninit;

const ESBC: &str = include_str!("../tests/fixtures/nav/ESBC00DNK_R_20201770000_01D_MN.rnx");

/// 2020-06-25 02:00:00 in GPS time.
const T: f64 = 646_322_400.0;

unsafe fn last() -> String {
    let mut buffer = [0 as c_char; 512];
    let _ = sidereon_last_error_message(buffer.as_mut_ptr(), buffer.len());
    std::ffi::CStr::from_ptr(buffer.as_ptr())
        .to_string_lossy()
        .into_owned()
}

unsafe fn load(text: &str) -> *mut SidereonBroadcastEphemeris {
    let mut out = ptr::null_mut();
    assert_eq!(
        sidereon_broadcast_ephemeris_parse_nav(text.as_ptr(), text.len(), &mut out),
        SidereonStatus::Ok,
        "{}",
        last()
    );
    out
}

fn token(satellite: GnssSatelliteId) -> CString {
    CString::new(satellite.to_string()).unwrap()
}

unsafe fn text(read: impl Fn(*mut u8, usize, *mut usize, *mut usize) -> SidereonStatus) -> String {
    let (mut written, mut required) = (0, 0);
    assert_eq!(
        read(ptr::null_mut(), 0, &mut written, &mut required),
        SidereonStatus::Ok
    );
    let mut out = vec![0; required];
    assert_eq!(
        read(out.as_mut_ptr(), required, &mut written, &mut required),
        SidereonStatus::Ok
    );
    String::from_utf8(out).unwrap()
}

/// The record in C, read back into the engine.
unsafe fn same_record(record: &SidereonBroadcastRecord, expected: &BroadcastRecord) {
    let back = crate::broadcast::broadcast_record_from_c("test", record).unwrap();
    assert_eq!(&back, expected);
}

#[test]
fn the_record_that_holds_and_its_group_delay_are_those_of_the_engine() {
    let store = BroadcastEphemeris::from_nav(ESBC).unwrap();
    let mut seen = [0; 3];
    unsafe {
        let broadcast = load(ESBC);
        let satellites: std::collections::BTreeSet<_> = store
            .records()
            .iter()
            .map(|record| record.satellite_id)
            .chain(store.glonass_records().iter().map(|r| r.satellite_id))
            .collect();
        for satellite in satellites {
            let sat = token(satellite);
            for t in [T, T + 7200.0, T + 40_000.0, T - 1.0e8] {
                let mut found = true;
                let mut record = MaybeUninit::uninit();
                assert_eq!(
                    sidereon_broadcast_ephemeris_select_record_at(
                        broadcast,
                        sat.as_ptr(),
                        t,
                        &mut found,
                        record.as_mut_ptr()
                    ),
                    SidereonStatus::Ok
                );
                let expected = store.select_record_at(satellite, t);
                assert_eq!(found, expected.is_some());
                if let Some(expected) = expected {
                    same_record(&record.assume_init(), expected);
                    seen[0] += 1;
                }

                let (mut present, mut delay) = (true, 9.0);
                assert_eq!(
                    sidereon_broadcast_ephemeris_single_frequency_group_delay_s(
                        broadcast,
                        sat.as_ptr(),
                        t,
                        &mut present,
                        &mut delay
                    ),
                    SidereonStatus::Ok
                );
                let expected = store.single_frequency_group_delay_s(satellite, t);
                assert_eq!(present.then_some(delay), expected);
                seen[1] += usize::from(present);

                for iode in [0_u8, 7, 40, 87] {
                    let iode = match store.select_record_at(satellite, t) {
                        Some(record) if iode == 0 => {
                            record.issue_of_data.map_or(0, |issue| issue.issue as u8)
                        }
                        _ => iode,
                    };
                    let (mut found, mut position, mut clock) = (true, [9.0; 3], 9.0);
                    assert_eq!(
                        sidereon_broadcast_ephemeris_state_by_iode_at(
                            broadcast,
                            sat.as_ptr(),
                            iode,
                            t,
                            &mut found,
                            position.as_mut_ptr(),
                            &mut clock
                        ),
                        SidereonStatus::Ok
                    );
                    let expected = store.state_by_iode_at(satellite, iode, t);
                    assert_eq!(found.then_some((position, clock)), expected);
                    assert!(found || (position == [0.0; 3] && clock == 0.0));
                    seen[2] += usize::from(found);
                    assert_eq!(
                        sidereon_broadcast_ephemeris_select_by_iode_at(
                            broadcast,
                            sat.as_ptr(),
                            iode,
                            t,
                            &mut found,
                            record.as_mut_ptr()
                        ),
                        SidereonStatus::Ok
                    );
                    let expected = store.select_by_iode_at(satellite, iode, t);
                    assert_eq!(found, expected.is_some());
                    if let Some(expected) = expected {
                        same_record(&record.assume_init(), expected);
                    }
                }
            }
        }
        assert!(seen.iter().all(|&count| count > 20), "{seen:?}");
        let sat = CString::new("G01").unwrap();
        let mut found = true;
        let mut record = MaybeUninit::uninit();
        assert_eq!(
            sidereon_broadcast_ephemeris_select_record_at(
                broadcast,
                sat.as_ptr(),
                f64::NAN,
                &mut found,
                record.as_mut_ptr()
            ),
            SidereonStatus::InvalidArgument
        );
        assert!(!found);
        sidereon_broadcast_ephemeris_free(broadcast);
    }
}

#[test]
fn glonass_values_follow_from_the_record() {
    let gop = include_str!("../tests/fixtures/nav/BRDC00GOP_R_20210010000_01D_MN.rnx");
    let mut records = Vec::new();
    for text in [gop, &mixed_text()] {
        let store = BroadcastEphemeris::from_nav(text).unwrap();
        assert_eq!(store.glonass_records().len(), 1);
        let record = store.glonass_records()[0];
        records.push(record);
        for flags in [None, Some(0.0), Some(1.0), Some(2.0), Some(4.0), Some(-1.0)] {
            for field in [None, Some(5.0e-9), Some(999_999_999_999.0)] {
                records.push(sidereon_core::rinex::nav::GlonassRecord {
                    health_flags: flags,
                    status_flags: flags,
                    l1_l2_group_delay_field_s: field,
                    message_frame_time_s: field,
                    ..record
                });
            }
        }
    }
    for record in &records {
        let c = crate::broadcast::glonass_record_to_c(record);
        assert_eq!(&glonass_record_from_c("test", &c).unwrap(), record);
        let mut values = MaybeUninit::uninit();
        let mut clock = 9.0;
        let t = record.toe_gpst_j2000_s() + 300.0;
        unsafe {
            assert_eq!(
                sidereon_broadcast_glonass_record_values(&c, values.as_mut_ptr()),
                SidereonStatus::Ok
            );
            let values = values.assume_init();
            assert_eq!(values.is_healthy, record.is_healthy());
            assert_eq!(values.toe_gpst_j2000_s, record.toe_gpst_j2000_s());
            assert_eq!(
                values
                    .has_single_frequency_group_delay_s
                    .then_some(values.single_frequency_group_delay_s),
                record.single_frequency_group_delay_s()
            );
            assert_eq!(
                values
                    .has_l1_l2_group_delay_s
                    .then_some(values.l1_l2_group_delay_s),
                record.l1_l2_group_delay_s()
            );
            assert_eq!(
                values
                    .has_message_frame_time_s
                    .then_some(values.message_frame_time_s),
                record.known_message_frame_time_s()
            );
            assert_eq!(
                values.has_status_flags.then_some(values.status_flags),
                record.status_flags_word()
            );
            assert_eq!(
                values.has_health_flags.then_some(values.health_flags),
                record.health_flags_word()
            );
            assert_eq!(
                sidereon_broadcast_glonass_record_clock_bias_s(&c, t, &mut clock),
                SidereonStatus::Ok
            );
        }
        assert_eq!(clock, record.clock_bias_s(t));
    }
}

#[test]
fn a_cnav_state_and_the_delay_of_a_message_are_those_of_the_engine() {
    let text = include_str!("../tests/fixtures/nav/BRD400DLR_S_20261800000_01H_MN_trim.rnx");
    let store = BroadcastEphemeris::from_nav(text).unwrap();
    let mut states = 0;
    for record in store.records() {
        let c = crate::broadcast::broadcast_record_to_c_full(record);
        let system = gnss_system_to_c(record.satellite_id.system) as u32;
        let (mut present, mut delay) = (true, 9.0);
        unsafe {
            assert_eq!(
                sidereon_broadcast_group_delay_for_message(
                    &c.group_delays,
                    system,
                    c.message,
                    &mut present,
                    &mut delay
                ),
                SidereonStatus::Ok
            );
        }
        assert_eq!(
            present.then_some(delay),
            record
                .group_delays
                .for_message(record.satellite_id.system, record.message)
        );
        let Some(cnav) = record.cnav else { continue };
        let consts = record.constants();
        let consts_c = SidereonConstellationConstants {
            gm_m3_s2: consts.gm_m3_s2,
            omega_e_rad_s: consts.omega_e_rad_s,
            dtr_f: consts.dtr_f,
        };
        let t = record.elements.toe_sow + 600.0;
        let expected = satellite_state_cnav(
            &record.elements,
            &CnavRates {
                adot_m_s: cnav.adot_m_s,
                delta_n0_dot_rad_s2: cnav.delta_n0_dot_rad_s2,
            },
            &record.clock,
            &consts,
            t,
            1.0e-9,
        )
        .unwrap();
        let mut out = MaybeUninit::uninit();
        unsafe {
            assert_eq!(
                sidereon_broadcast_satellite_state_cnav(
                    &c.elements,
                    cnav.adot_m_s,
                    cnav.delta_n0_dot_rad_s2,
                    &c.clock,
                    &consts_c,
                    t,
                    1.0e-9,
                    out.as_mut_ptr()
                ),
                SidereonStatus::Ok
            );
            let out: SidereonSatelliteState = out.assume_init();
            assert_eq!(
                [out.orbit.x_m, out.orbit.y_m, out.orbit.z_m],
                [expected.orbit.x_m, expected.orbit.y_m, expected.orbit.z_m]
            );
            assert_eq!(out.clock.dt_clock_total_s, expected.clock.dt_clock_total_s);
            let mut out = MaybeUninit::uninit();
            assert_eq!(
                sidereon_broadcast_satellite_state_cnav(
                    &c.elements,
                    f64::NAN,
                    0.0,
                    &c.clock,
                    &consts_c,
                    t,
                    0.0,
                    out.as_mut_ptr()
                ),
                SidereonStatus::InvalidArgument
            );
        }
        states += 1;
    }
    assert!(states > 0);

    for name in ["C01", "C05", "C06", "C19", "C59", "C60", "G01"] {
        let satellite = GnssSatelliteId::from_str(name).unwrap();
        let sat = token(satellite);
        let mut geo = false;
        assert_eq!(
            unsafe { sidereon_broadcast_is_beidou_geo(sat.as_ptr(), &mut geo) },
            SidereonStatus::Ok
        );
        assert_eq!(geo, is_beidou_geo(satellite), "{name}");
    }
}

struct Chosen {
    system: u8,
    seen: usize,
    stop_at: usize,
}

unsafe extern "C" fn of_system(
    user_data: *mut std::ffi::c_void,
    record: *const SidereonBroadcastRecord,
    out_keep: *mut bool,
) -> i32 {
    let chosen = &mut *user_data.cast::<Chosen>();
    chosen.seen += 1;
    if chosen.seen == chosen.stop_at {
        return 17;
    }
    *out_keep = c_char_to_u8((*record).sat_id.bytes[0]) == chosen.system;
    0
}

#[test]
fn only_chosen_records_stay_and_later_settings_keep_the_choice() {
    unsafe {
        let broadcast = load(ESBC);
        let all = (*broadcast).inner.records().len();
        let source = Arc::clone(&(*broadcast).inner);
        let mut chosen = Chosen {
            system: b'G',
            seen: 0,
            stop_at: 5,
        };
        let data: *mut Chosen = &mut chosen;
        assert_eq!(
            sidereon_broadcast_ephemeris_retain(broadcast, Some(of_system), data.cast()),
            SidereonStatus::InvalidArgument
        );
        assert!(last().contains("the filter returned 17"));
        assert_eq!((*data).seen, 5);
        assert_eq!((*broadcast).inner.records().len(), all);
        assert_eq!(
            sidereon_broadcast_ephemeris_retain(broadcast, None, data.cast()),
            SidereonStatus::NullPointer
        );

        (*data).stop_at = 0;
        assert_eq!(
            sidereon_broadcast_ephemeris_retain(broadcast, Some(of_system), data.cast()),
            SidereonStatus::Ok
        );
        let mut expected = BroadcastEphemeris::from_nav(ESBC).unwrap();
        expected.retain(|record| record.satellite_id.system == GnssSystem::Gps);
        assert_eq!((*broadcast).inner.records(), expected.records());
        assert!(expected.records().len() < all);
        assert_eq!(source.records().len(), all);

        // With a second holder of the product, a setting works on a copy of it.
        let held = Arc::clone(&(*broadcast).inner);
        let options = SidereonBroadcastOptionsV1 {
            selection_policy: 0,
            beidou_first: 0,
            beidou_second: 1,
        };
        assert_eq!(
            sidereon_broadcast_ephemeris_set_options_v1(broadcast, &options),
            SidereonStatus::Ok
        );
        assert_eq!(
            sidereon_broadcast_ephemeris_set_nav_message_preference(broadcast, 1),
            SidereonStatus::Ok
        );
        assert_eq!((*broadcast).inner.records(), expected.records());
        assert_ne!(
            (*broadcast).inner.selection_policy(),
            held.selection_policy()
        );
        assert_ne!(
            (*broadcast).inner.message_preference(),
            held.message_preference()
        );
        sidereon_broadcast_ephemeris_free(broadcast);
    }
}

#[test]
fn sbas_records_ionosphere_and_the_report_of_a_product() {
    let source = mixed_text();
    let store = BroadcastEphemeris::from_nav(&source).unwrap();
    unsafe {
        let broadcast = load(&source);
        let mut count = 0;
        assert_eq!(
            sidereon_broadcast_ephemeris_sbas_record_count(broadcast, &mut count),
            SidereonStatus::Ok
        );
        assert_eq!((count, store.sbas_records().len()), (1, 1));
        let mut record = MaybeUninit::uninit();
        let (mut written, mut required) = (0, 0);
        assert_eq!(
            sidereon_broadcast_ephemeris_sbas_records(
                broadcast,
                record.as_mut_ptr(),
                1,
                &mut written,
                &mut required
            ),
            SidereonStatus::Ok
        );
        assert_eq!((written, required), (1, 1));
        let record: SidereonSbasRecord = record.assume_init();
        let engine = store.sbas_records()[0];
        assert_eq!(sbas_record_from_c("test", &record).unwrap(), engine);
        let t = engine.t0_j2000_s() + 30.0;
        let (mut position, mut clock) = ([9.0; 3], 9.0);
        assert_eq!(
            sidereon_broadcast_sbas_record_position_clock(
                &record,
                t,
                position.as_mut_ptr(),
                &mut clock
            ),
            SidereonStatus::Ok
        );
        assert_eq!((position, clock), engine.position_clock_at_j2000_s(t));
        let mut bad = record;
        bad.epoch.day = 31;
        assert_eq!(
            sidereon_broadcast_sbas_record_position_clock(
                &bad,
                t,
                position.as_mut_ptr(),
                &mut clock
            ),
            SidereonStatus::InvalidArgument
        );
        assert!(last().contains("record.epoch is no date and time"));
        assert_eq!((position, clock), ([0.0; 3], 0.0));

        // The frames were sent at 03:00; before that the header holds.
        let frame = engine.t0_j2000_s() + 10_000.0;
        for t in [frame, frame + 10_000.0] {
            let mut iono = MaybeUninit::uninit();
            assert_eq!(
                sidereon_broadcast_ephemeris_iono_corrections_at(broadcast, t, iono.as_mut_ptr()),
                SidereonStatus::Ok
            );
            let iono = iono.assume_init();
            let engine = store.iono_corrections_at(t);
            assert_eq!(iono.gps.alpha, engine.gps.unwrap().alpha);
            assert_eq!(iono.has_beidou_bdgim, engine.beidou_bdgim.is_some());
            assert_eq!(iono.has_beidou_bdgim, t > frame);
        }

        let (mut skipped, mut departures) = (0, 0);
        assert_eq!(
            sidereon_broadcast_ephemeris_report_counts(broadcast, &mut skipped, &mut departures),
            SidereonStatus::Ok
        );
        assert_eq!(
            (skipped, departures),
            (store.skipped().len(), store.departures().len())
        );
        assert!(skipped > 0);
        let mut block = MaybeUninit::uninit();
        assert_eq!(
            sidereon_broadcast_ephemeris_skipped(broadcast, 0, block.as_mut_ptr()),
            SidereonStatus::Ok
        );
        let block = block.assume_init();
        assert_eq!(block.line, store.skipped()[0].line);
        assert_eq!(block.satellite.bytes[..3], [71, 48, 57]);
        let message = text(|out, len, written, required| {
            sidereon_broadcast_ephemeris_skipped_message(broadcast, 0, out, len, written, required)
        });
        assert_eq!(message, store.skipped()[0].message);
        for (index, expected) in store.departures().iter().enumerate() {
            let mut departure = MaybeUninit::uninit();
            assert_eq!(
                sidereon_broadcast_ephemeris_departure(broadcast, index, departure.as_mut_ptr()),
                SidereonStatus::Ok
            );
            assert_eq!(departure.assume_init().line, expected.line);
            let message = text(|out, len, written, required| {
                sidereon_broadcast_ephemeris_departure_message(
                    broadcast, index, out, len, written, required,
                )
            });
            assert_eq!(message, expected.error.to_string());
        }
        assert_eq!(
            sidereon_broadcast_ephemeris_skipped(
                broadcast,
                skipped,
                MaybeUninit::uninit().as_mut_ptr()
            ),
            SidereonStatus::InvalidArgument
        );
        sidereon_broadcast_ephemeris_free(broadcast);
    }

    // One line too many in a record that the product takes.
    let extra = ESBC.replacen("END OF HEADER       \n", "END OF HEADER       \nstray\n", 1);
    let store = BroadcastEphemeris::from_nav(&extra).unwrap();
    unsafe {
        let broadcast = load(&extra);
        let (mut skipped, mut departures) = (9, 9);
        assert_eq!(
            sidereon_broadcast_ephemeris_report_counts(broadcast, &mut skipped, &mut departures),
            SidereonStatus::Ok
        );
        assert_eq!(
            (skipped, departures),
            (store.skipped().len(), store.departures().len())
        );
        sidereon_broadcast_ephemeris_free(broadcast);
    }
}

#[test]
fn the_epochs_of_a_comparison_window() {
    let sp3 = include_bytes!("../tests/fixtures/sp3/GRG0MGXFIN_20201760000_01D_15M_ORB.SP3");
    // 2020-06-24 12:00:00.
    let start = 646_272_000.0;
    let window = SidereonCompareWindow {
        broadcast_window_start_j2000_s: start,
        broadcast_window_end_j2000_s: start + 4000.0,
        precise_start_jd_whole: 2_459_024.5,
        precise_start_jd_fraction: 0.5,
        step_s: 900.0,
        velocity_half_s: 1.0,
    };
    let engine_window = CompareWindow {
        broadcast_window_j2000_s: (start, start + 4000.0),
        precise_start: JulianDateSplit::new(2_459_024.5, 0.5).unwrap(),
        step_s: 900.0,
        velocity_half_s: 1.0,
    };
    let expected = compare_window_epochs(&engine_window).unwrap();
    unsafe {
        let (mut written, mut required) = (9, 9);
        let limit = sidereon_broadcast_comparison_default_max_epochs();
        assert_eq!(
            sidereon_broadcast_comparison_window_epochs(
                &window,
                limit,
                ptr::null_mut(),
                0,
                &mut written,
                &mut required
            ),
            SidereonStatus::Ok
        );
        assert_eq!((written, required), (0, 6));
        let mut epochs: Vec<SidereonCompareEpoch> = Vec::with_capacity(required);
        assert_eq!(
            sidereon_broadcast_comparison_window_epochs(
                &window,
                6,
                epochs.as_mut_ptr(),
                required,
                &mut written,
                &mut required
            ),
            SidereonStatus::Ok
        );
        epochs.set_len(written);
        for (epoch, expected) in epochs.iter().zip(&expected) {
            assert_eq!(epoch.broadcast_t_j2000_s, expected.broadcast_t_j2000_s);
            for (jd, split) in [
                (
                    (epoch.precise_jd_whole, epoch.precise_jd_fraction),
                    expected.precise,
                ),
                (
                    (epoch.precise_plus_jd_whole, epoch.precise_plus_jd_fraction),
                    expected.precise_plus,
                ),
                (
                    (
                        epoch.precise_minus_jd_whole,
                        epoch.precise_minus_jd_fraction,
                    ),
                    expected.precise_minus,
                ),
            ] {
                assert_eq!(jd, (split.jd_whole, split.fraction));
            }
        }
        let mut reversed = window;
        reversed.broadcast_window_end_j2000_s = start - 1.0;
        for (window, limit) in [(&window, 5), (&reversed, limit)] {
            assert_eq!(
                sidereon_broadcast_comparison_window_epochs(
                    window,
                    limit,
                    ptr::null_mut(),
                    0,
                    &mut written,
                    &mut required
                ),
                SidereonStatus::InvalidArgument
            );
            assert_eq!(required, 0);
        }

        let broadcast = load(ESBC);
        let mut precise = ptr::null_mut();
        assert_eq!(
            sidereon_sp3_load(sp3.as_ptr(), sp3.len(), &mut precise),
            SidereonStatus::Ok
        );
        let satellites = [CString::new("G01").unwrap(), CString::new("G08").unwrap()];
        let tokens: Vec<_> = satellites.iter().map(|sat| sat.as_ptr()).collect();
        let compare = |count, limit| {
            let mut report = ptr::null_mut();
            let status = sidereon_broadcast_comparison_compare_window_with_limit(
                broadcast,
                precise,
                tokens.as_ptr(),
                count,
                &window,
                limit,
                &mut report,
            );
            (status, report)
        };
        let (status, report) = compare(2, 6);
        assert_eq!(status, SidereonStatus::Ok, "{}", last());
        let ids = ["G01", "G08"].map(|name| GnssSatelliteId::from_str(name).unwrap());
        let expected = compare_window_with_limit(
            &(*broadcast).inner,
            &(*precise).inner,
            &ids,
            &engine_window,
            6,
        )
        .unwrap();
        assert_eq!(format!("{:?}", (*report).inner), format!("{expected:?}"));
        sidereon_broadcast_comparison_free(report);
        for (count, limit) in [(2, 5), (0, 6)] {
            let (status, report) = compare(count, limit);
            assert_eq!(status, SidereonStatus::InvalidArgument);
            assert!(report.is_null());
        }
        sidereon_sp3_free(precise);
        sidereon_broadcast_ephemeris_free(broadcast);
    }
}
