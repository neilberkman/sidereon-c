//! A list that is left out is NULL. A stated list that is empty is refused.

use super::*;
use crate::broadcast::*;
use crate::satellite_events::*;
use crate::sgp4::*;
use crate::sp3::*;
use std::mem::MaybeUninit;

unsafe fn init<T>(function: unsafe extern "C" fn(*mut T) -> SidereonStatus) -> T {
    let mut out = std::mem::MaybeUninit::uninit();
    assert_eq!(function(out.as_mut_ptr()), SidereonStatus::Ok);
    out.assume_init()
}

#[track_caller]
fn refused_as_empty(status: SidereonStatus, field: &str) {
    assert_eq!(status, SidereonStatus::InvalidArgument);
    last_error_says(&format!("{field} must not be empty"));
}

#[track_caller]
pub(crate) fn last_error_says(expected: &str) {
    let mut message = [0u8; 512];
    let length = unsafe { sidereon_last_error_message(message.as_mut_ptr().cast(), message.len()) };
    let message = std::str::from_utf8(&message[..length]).expect("UTF-8 message");
    assert!(message.contains(expected), "{message}");
}

unsafe fn load_sp3() -> *mut SidereonSp3 {
    let bytes = include_bytes!("../tests/fixtures/sp3/made_up_day_20201770000_01D_05M.sp3");
    let mut sp3 = ptr::null_mut();
    assert_eq!(
        sidereon_sp3_load(bytes.as_ptr(), bytes.len(), &mut sp3),
        SidereonStatus::Ok
    );
    sp3
}

#[test]
fn merge_systems() {
    unsafe {
        let sp3 = load_sp3();
        let sources = [sp3.cast_const(); 2];
        let merge = |options: &SidereonSp3MergeOptions| {
            let (mut product, mut report) = (ptr::null_mut(), ptr::null_mut());
            let status =
                sidereon_sp3_merge(sources.as_ptr(), 2, options, &mut product, &mut report);
            assert_eq!(product.is_null(), status != SidereonStatus::Ok);
            assert_eq!(report.is_null(), status != SidereonStatus::Ok);
            let mut satellites = 0;
            if !product.is_null() {
                let mut written = 0;
                assert_eq!(
                    sidereon_sp3_satellites(
                        product,
                        ptr::null_mut(),
                        0,
                        &mut written,
                        &mut satellites
                    ),
                    SidereonStatus::Ok
                );
            }
            sidereon_sp3_free(product);
            sidereon_sp3_merge_report_free(report);
            (status, satellites)
        };
        let mut options = init(sidereon_sp3_merge_options_init);
        let (status, all) = merge(&options);
        assert_eq!(status, SidereonStatus::Ok);

        let gps = [SidereonGnssSystem::Gps as u32];
        options.systems = gps.as_ptr();
        options.system_count = 1;
        let (status, only_gps) = merge(&options);
        assert_eq!(status, SidereonStatus::Ok);
        assert!(0 < only_gps && only_gps < all);

        options.system_count = 0;
        refused_as_empty(merge(&options).0, "systems");
        assert_eq!(
            sp3_merge_options_from_c("test", &options).err(),
            Some(SidereonStatus::InvalidArgument)
        );
        options.systems = ptr::null();
        options.system_count = 1;
        assert_eq!(merge(&options).0, SidereonStatus::NullPointer);
        sidereon_sp3_free(sp3);
    }
}

#[test]
fn visibility_systems() {
    unsafe {
        let sp3 = load_sp3();
        let receiver = [4_075_580.0, 931_854.0, 4_801_568.0];
        let gps = [SidereonGnssSystem::Gps as u32];
        let (mut written, mut required) = (0, 0);
        let mut epochs = [0.0; 300];
        assert_eq!(
            sidereon_sp3_epochs_j2000_seconds(
                sp3,
                epochs.as_mut_ptr(),
                epochs.len(),
                &mut written,
                &mut required
            ),
            SidereonStatus::Ok
        );
        let (start, end) = (epochs[10], epochs[10] + 3600.0);
        let (r, s) = (receiver.as_ptr(), gps.as_ptr());
        for (systems, count, expected) in [
            (ptr::null(), 0, SidereonStatus::Ok),
            (s, 1, SidereonStatus::Ok),
            (s, 0, SidereonStatus::InvalidArgument),
            (ptr::null(), 1, SidereonStatus::NullPointer),
        ] {
            let visible = sidereon_sp3_geometry_visible(
                sp3,
                r,
                start,
                5.0,
                systems,
                count,
                ptr::null_mut(),
                0,
                &mut written,
                &mut required,
            );
            let series = sidereon_sp3_geometry_visibility_series(
                sp3,
                r,
                start,
                end,
                600,
                5.0,
                systems,
                count,
                ptr::null_mut(),
                0,
                &mut written,
                &mut required,
            );
            let passes = sidereon_sp3_geometry_passes(
                sp3,
                r,
                start,
                end,
                600,
                5.0,
                systems,
                count,
                ptr::null_mut(),
                0,
                &mut written,
                &mut required,
            );
            assert_eq!([visible, series, passes], [expected; 3]);
        }
        sidereon_sp3_free(sp3);
    }
}

#[test]
fn tle_fit_weights() {
    unsafe {
        let mut config = init(sidereon_sgp4_fit_config_init);
        let weight = 1.0;
        config.weights = &weight;
        config.weight_count = 0;
        let mut fit = ptr::null_mut();
        refused_as_empty(
            sidereon_sgp4_fit_tle(ptr::null(), 0, &config, &mut fit),
            "weights",
        );
        assert!(fit.is_null());
    }
}

/// An empty selection of satellites is refused in every function that takes one.
#[test]
fn event_satellites() {
    let nav = include_bytes!("../tests/fixtures/nav/ESBC00DNK_R_20201770000_01D_MN.rnx");
    unsafe {
        let sp3 = load_sp3();
        let mut broadcast = ptr::null_mut();
        assert_eq!(
            sidereon_broadcast_ephemeris_parse_nav(nav.as_ptr(), nav.len(), &mut broadcast),
            SidereonStatus::Ok
        );
        let products = [sp3.cast_const()];
        let mut token = SidereonSatelliteToken { bytes: [0; 17] };
        for (byte, character) in token.bytes.iter_mut().zip(b"G05") {
            *byte = *character as c_char;
        }
        let clocks: Vec<_> = (0..20)
            .map(|step| SidereonClockSample {
                epoch_j2000_s: 6.463e8 + 300.0 * f64::from(step),
                clock_s: if step < 10 { 1.0e-4 } else { 1.0e-4 + 5.0e-7 },
            })
            .collect();
        let mut jumps = ptr::null_mut();
        assert_eq!(
            sidereon_clock_series_jumps(
                token.bytes.as_ptr(),
                clocks.as_ptr(),
                clocks.len(),
                ptr::null(),
                &mut jumps
            ),
            SidereonStatus::Ok
        );
        let mut event = ptr::null_mut();
        assert_eq!(
            sidereon_satellite_timeline_event(jumps, 0, &mut event),
            SidereonStatus::Ok
        );
        sidereon_satellite_timeline_free(jumps);
        let search = |satellites: SidereonSatelliteSelection| {
            let mut orbit = sidereon_sp3_orbit_event_options_default();
            orbit.satellites = satellites;
            let mut orbit_v2 = sidereon_sp3_orbit_event_options_v2_default();
            orbit_v2.satellites = satellites;
            let mut clock = sidereon_clock_jump_options_default();
            clock.satellites = satellites;
            let mut navigation = sidereon_broadcast_event_options_default();
            navigation.satellites = satellites;
            let mut statuses = Vec::new();
            let mut done = |search: &dyn Fn(*mut *mut SidereonSatelliteEventReport) -> _| {
                let mut report = ptr::null_mut();
                let status = search(&mut report);
                assert_eq!(report.is_null(), status != SidereonStatus::Ok);
                if status == SidereonStatus::InvalidArgument {
                    last_error_says("satellites.satellites must not be empty");
                }
                sidereon_satellite_event_report_free(report);
                statuses.push(status);
            };
            done(&|out| sidereon_sp3_orbit_events(products.as_ptr(), 1, &orbit, out));
            done(&|out| sidereon_sp3_orbit_events_v2(products.as_ptr(), 1, &orbit_v2, out));
            done(&|out| {
                sidereon_sp3_orbit_events_v3(products.as_ptr(), 1, &orbit_v2, ptr::null(), out)
            });
            done(&|out| sidereon_sp3_clock_events(products.as_ptr(), 1, &clock, out));
            done(&|out| sidereon_broadcast_events(broadcast, &navigation, out));
            // A series and an event name their satellite: a list is refused, too.
            let empty = statuses[0] == SidereonStatus::InvalidArgument;
            let mut one_satellite = Vec::new();
            let mut done = |status| {
                if status == SidereonStatus::InvalidArgument {
                    last_error_says(if empty {
                        "satellites.satellites must not be empty"
                    } else {
                        "satellites: not read"
                    });
                }
                one_satellite.push(status);
            };
            let mut timeline = ptr::null_mut();
            done(sidereon_clock_series_jumps(
                token.bytes.as_ptr(),
                clocks.as_ptr(),
                clocks.len(),
                &clock,
                &mut timeline,
            ));
            sidereon_satellite_timeline_free(timeline);
            let mut seed = MaybeUninit::uninit();
            done(sidereon_post_event_broadcast_seed(
                broadcast,
                event,
                false,
                0.0,
                &navigation,
                seed.as_mut_ptr(),
            ));
            (statuses, one_satellite)
        };
        for (satellites, satellite_count, expected) in [
            (&token as *const _, 1, SidereonStatus::Ok),
            (&token, 0, SidereonStatus::InvalidArgument),
            (ptr::null(), 0, SidereonStatus::InvalidArgument),
            (ptr::null(), 1, SidereonStatus::NullPointer),
        ] {
            let (statuses, one_satellite) = search(SidereonSatelliteSelection {
                kind: SidereonSatelliteSelectionKind::Satellites as u32,
                satellites,
                satellite_count,
                ..sidereon_satellite_selection_default()
            });
            assert_eq!(statuses, [expected; 5]);
            let refused = if expected == SidereonStatus::Ok {
                SidereonStatus::InvalidArgument
            } else {
                expected
            };
            assert_eq!(one_satellite, [refused; 2]);
        }
        let (statuses, one_satellite) = search(sidereon_satellite_selection_default());
        assert_eq!(statuses, [SidereonStatus::Ok; 5]);
        assert_eq!(one_satellite, [SidereonStatus::Ok; 2]);
        sidereon_satellite_event_free(event);
        sidereon_broadcast_ephemeris_free(broadcast);
        sidereon_sp3_free(sp3);
    }
}
