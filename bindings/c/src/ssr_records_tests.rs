//! SSR biases with their reasons and continuity, signals of an index and the options of a
//! corrected source, against the engine.

use super::*;
use crate::ephemeris_source::*;
use crate::ppp::*;
use crate::ppp_ssr_bias_tests::message;
use crate::source_positioning_tests::last_message;
use crate::ssr_records::*;
use sidereon_core::astro::time::convert::{instant_from_gps_week_tow, instant_to_j2000_seconds};
use sidereon_core::rtcm::{
    SsrClockRecord, SsrCodeBiasRecord, SsrKind, SsrMessage, SsrOrbitRecord, SsrPhaseBiasRecord,
    SsrPhaseBiasSignal,
};
use sidereon_core::ssr::{
    GnssSignal, SignalCode, SsrCorrectedEphemeris, SsrCorrectionStore, SsrRawSignal,
    SsrReferencePoint, SsrSatelliteAttitude, SsrSource,
};
use std::mem::MaybeUninit;

pub(crate) const WEEK: u32 = 2425;
pub(crate) const TOW_S: f64 = 344_970.0;
const ANTEX: &str = include_str!("../tests/fixtures/antex/igs20_wettzell_trim.atx");

pub(crate) fn j2000(week: u32, tow_s: f64) -> f64 {
    instant_to_j2000_seconds(instant_from_gps_week_tow(week, tow_s).unwrap()).unwrap()
}

/// The records of 2026-07-02, `weeks` later.
pub(crate) fn broadcast(weeks: u32) -> SidereonBroadcastEphemeris {
    let mut nav =
        include_str!("../tests/fixtures/ssr/BRDC00WRD_S_20261820000_G30_G31.rnx").to_string();
    if weeks > 0 {
        assert_eq!(weeks, 61);
        nav = nav
            .replace("G30 2026 07 02", "G30 2027 09 02")
            .replace("2.425000000000e+03", "2.486000000000e+03");
        assert!(nav.contains("G30 2027 09 02") && nav.contains("2.486000000000e+03"));
    }
    let inner = BroadcastEphemeris::from_nav(&nav).unwrap();
    SidereonBroadcastEphemeris {
        inner: Arc::new(inner),
        leap_seconds: None,
    }
}

pub(crate) fn orbit(iode: u32, regional: bool) -> SsrMessage {
    let mut orbit = message(1060, SsrKind::CombinedOrbitClock);
    orbit.header.satellite_reference_datum = Some(regional);
    orbit.orbit.push(SsrOrbitRecord {
        satellite_id: 30,
        iode,
        iod_crc: None,
        delta_radial: 2_000,
        delta_along: 300,
        delta_cross: 0,
        dot_delta_radial: 0,
        dot_delta_along: 0,
        dot_delta_cross: 0,
    });
    orbit.clock.push(SsrClockRecord {
        satellite_id: 30,
        c0: 500,
        c1: 0,
        c2: 0,
    });
    orbit
}

fn code_biases() -> SsrMessage {
    let mut code = message(1059, SsrKind::CodeBias);
    code.code_bias.push(SsrCodeBiasRecord {
        satellite_id: 30,
        biases: vec![(0, 25), (11, -40)],
    });
    code
}

fn phase_biases(epoch_s: u32, counter: u8) -> SsrMessage {
    let mut phase = message(1265, SsrKind::PhaseBias);
    phase.header.epoch_time_s = epoch_s;
    phase.header.dispersive_bias_consistency = Some(true);
    phase.header.mw_consistency = Some(true);
    phase.phase_bias.push(SsrPhaseBiasRecord {
        satellite_id: 30,
        yaw_angle: 0,
        yaw_rate: 0,
        biases: vec![SsrPhaseBiasSignal {
            signal_id: 0,
            integer_indicator: 1,
            wide_lane_integer_indicator: 2,
            discontinuity_counter: counter,
            bias: 1200,
        }],
    });
    phase
}

fn ingest(store: &mut SidereonSsrCorrectionStore, week: u32, messages: Vec<SsrMessage>) {
    for message in messages {
        let at = f64::from(message.header.epoch_time_s);
        let received = GnssWeekTow::new(TimeScale::Gpst, week, at).unwrap();
        store
            .inner
            .ingest(&RtcmMessage::Ssr(message), received)
            .unwrap();
    }
}

pub(crate) fn store(
    point: SsrReferencePoint,
    week: u32,
    messages: Vec<SsrMessage>,
) -> SidereonSsrCorrectionStore {
    let mut store = SidereonSsrCorrectionStore {
        inner: SsrCorrectionStore::new().with_reference_point(point),
    };
    ingest(&mut store, week, messages);
    store
}

fn physical(code: &CStr) -> SidereonSsrSignalKey {
    let mut key: SidereonSsrSignalKey = unsafe { std::mem::zeroed() };
    key.is_physical = true;
    key.system = SidereonGnssSystem::Gps as u32;
    for (to, from) in key.code.iter_mut().zip(code.to_bytes()) {
        *to = *from as c_char;
    }
    key
}

fn code_query(
    store: &SidereonSsrCorrectionStore,
    signal: &SidereonSsrSignalKey,
    t: f64,
) -> (SidereonStatus, SidereonSsrBiasQueryResult) {
    let mut out = MaybeUninit::uninit();
    unsafe {
        let status =
            sidereon_ssr_store_query_code_bias(store, c"G30".as_ptr(), signal, t, out.as_mut_ptr());
        (status, out.assume_init())
    }
}

#[test]
fn a_code_bias_has_its_status_and_reason() {
    let store = store(
        SsrReferencePoint::rtcm_ssr_default(),
        WEEK,
        vec![code_biases()],
    );
    let sat: GnssSatelliteId = "G30".parse().unwrap();
    let t = j2000(WEEK, TOW_S);
    let l1 = GnssSignal::new(GnssSystem::Gps, SignalCode::parse("1C").unwrap());
    let want = store.inner.query_code_bias(sat, l1, t + 1.0);
    let raw = SidereonSsrSignalKey {
        is_physical: false,
        ..physical(c"")
    };
    // Index 0 of an RTCM message is L1 C/A.
    for signal in [physical(c"1C"), raw] {
        let (status, got) = code_query(&store, &signal, t + 1.0);
        assert_eq!(status, SidereonStatus::Ok);
        assert_eq!(got.status, SidereonSsrBiasStatus::Available as u32);
        assert_eq!(got.reason, SidereonSsrBiasReason::Available as u32);
        assert!(got.has_bias_m);
        assert_eq!(Some(got.bias_m), want.bias_m);
        assert!(got.signal.is_physical);
        assert_eq!((got.has_source_signal, got.source_signal.index), (true, 0));
        assert_eq!((got.solution.provider_id, got.solution.solution_id), (9, 1));
        assert_eq!((got.has_iod_ssr, got.iod_ssr), (true, 3));
        assert_eq!((got.has_ref_epoch, got.ref_epoch_j2000_s), (true, t));
        assert!(!got.has_bias_cycles && !got.has_discontinuity);
    }
    let (status, got) = code_query(&store, &physical(c"5Q"), t + 1.0);
    assert_eq!(status, SidereonStatus::Ok);
    assert_eq!(got.status, SidereonSsrBiasStatus::Missing as u32);
    assert_eq!(got.reason, SidereonSsrBiasReason::NoRecord as u32);
    assert!(!got.has_bias_m && !got.has_solution);
    let (_, got) = code_query(&store, &physical(c"1C"), t - 3600.0);
    assert_eq!(got.status, SidereonSsrBiasStatus::NotYetValid as u32);
    assert_eq!(
        got.reason,
        SidereonSsrBiasReason::EpochBeforeReference as u32
    );
    assert_eq!(got.reason_ref_epoch_j2000_s, t);
    let mut other = physical(c"1C");
    other.system = SidereonGnssSystem::Galileo as u32;
    for (signal, at) in [
        (other, t),
        (physical(c"1"), t),
        (physical(c"1C"), f64::NAN),
        (SidereonSsrSignalKey { source: 3, ..raw }, t),
    ] {
        let (status, got) = code_query(&store, &signal, at);
        assert_eq!(status, SidereonStatus::InvalidArgument);
        assert_eq!(got.status, SidereonSsrBiasStatus::Unknown as u32);
        assert_eq!(got.reason, SidereonSsrBiasReason::Unknown as u32);
    }
}

#[test]
fn a_phase_bias_keeps_its_arc_until_the_counter_changes() {
    let mut store = store(
        SsrReferencePoint::rtcm_ssr_default(),
        WEEK,
        vec![phase_biases(TOW_S as u32, 4)],
    );
    let t = j2000(WEEK, TOW_S);
    let query = |store: &SidereonSsrCorrectionStore, t, token| unsafe {
        let mut out = MaybeUninit::uninit();
        let mut next = ptr::null_mut();
        let status = sidereon_ssr_store_query_phase_bias(
            store,
            c"G30".as_ptr(),
            &physical(c"1C"),
            t,
            token,
            out.as_mut_ptr(),
            &mut next,
        );
        assert_eq!(status, SidereonStatus::Ok);
        let out: SidereonSsrBiasQueryResult = out.assume_init();
        (out, next)
    };
    let (first, token) = query(&store, t, ptr::null());
    assert_eq!(first.status, SidereonSsrBiasStatus::Available as u32);
    assert!(first.has_bias_m && first.has_discontinuity_indicator);
    assert!(!first.discontinuity_indicator_is_has);
    assert_eq!(first.discontinuity_indicator, 4);
    assert_eq!(
        first.discontinuity,
        SidereonSsrDiscontinuity::InitialTokenEstablished as u32
    );
    assert!(!token.is_null());
    let mut info = MaybeUninit::uninit();
    unsafe {
        assert_eq!(
            sidereon_ssr_phase_continuity_token_info(token, info.as_mut_ptr()),
            SidereonStatus::Ok
        );
        let info: SidereonSsrPhaseContinuityTokenInfo = info.assume_init();
        let inner = (*token).inner;
        assert_eq!(
            info.satellite.bytes,
            satellite_token("G30".parse().unwrap()).bytes
        );
        assert_eq!(
            (info.raw_indicator, info.generation),
            (4, inner.generation())
        );
        assert_eq!(info.arc_start_j2000_s, inner.continuity_ref_epoch_j2000_s());
        assert_eq!(info.solution.provider_id, 9);
    }
    let (same, again) = query(&store, t + 1.0, token);
    assert_eq!(same.status, SidereonSsrBiasStatus::Available as u32);
    assert_eq!(
        same.discontinuity,
        SidereonSsrDiscontinuity::Continuous as u32
    );
    unsafe { sidereon_ssr_phase_continuity_token_free(again) };
    ingest(&mut store, WEEK, vec![phase_biases(TOW_S as u32 + 5, 5)]);
    let (reset, next) = query(&store, t + 6.0, token);
    assert_eq!(
        reset.status,
        SidereonSsrBiasStatus::PhaseDiscontinuityNeedsReset as u32
    );
    assert_eq!(
        reset.reason,
        SidereonSsrBiasReason::PhaseDiscontinuity as u32
    );
    assert_eq!(
        reset.discontinuity,
        SidereonSsrDiscontinuity::RtcmCounterChanged as u32
    );
    assert_eq!((reset.previous_indicator, reset.current_indicator), (4, 5));
    let (acknowledged, last) = query(&store, t + 6.0, next);
    assert_eq!(acknowledged.status, SidereonSsrBiasStatus::Available as u32);
    unsafe {
        for token in [token, next, last] {
            sidereon_ssr_phase_continuity_token_free(token);
        }
    }
}

#[test]
fn an_index_names_its_signal() {
    let read = |source, system, index| unsafe {
        let mut out = MaybeUninit::uninit();
        let status = sidereon_ssr_signal_physical(source, system, index, out.as_mut_ptr());
        let out: SidereonSsrSignalKey = out.assume_init();
        (status, out)
    };
    let mut reserved = 0;
    for (source, core_source) in [
        (0, SsrSource::RtcmSsr),
        (1, SsrSource::GalileoHas),
        (2, SsrSource::IgsSsr),
    ] {
        for index in 0..32 {
            let want = SsrRawSignal::new(core_source, GnssSystem::Galileo, index).key();
            let (status, got) = read(source, SidereonGnssSystem::Galileo as u32, index);
            assert_eq!(status, SidereonStatus::Ok);
            let want = ssr_signal_key_to_c(want);
            assert_eq!(
                (got.is_physical, got.code, got.source, got.index),
                (want.is_physical, want.code, want.source, want.index)
            );
            reserved += usize::from(!got.is_physical);
        }
    }
    assert!(reserved > 0 && reserved < 96);
    assert_eq!(read(3, 0, 0).0, SidereonStatus::InvalidArgument);
    assert_eq!(read(0, 99, 0).0, SidereonStatus::InvalidArgument);
}

fn options() -> SidereonSsrSourceOptions {
    // All zeros state none.
    unsafe { std::mem::zeroed() }
}

pub(crate) fn source(
    broadcast: &SidereonBroadcastEphemeris,
    store: &SidereonSsrCorrectionStore,
    options: &SidereonSsrSourceOptions,
) -> SidereonEphemerisSourceRefV2 {
    unsafe {
        let mut base = MaybeUninit::uninit();
        assert_eq!(
            sidereon_ephemeris_source_ref_ssr(
                broadcast,
                store,
                120.0,
                SidereonSsrMissingCorrectionAction::Decline as u32,
                false,
                0,
                0,
                base.as_mut_ptr(),
            ),
            SidereonStatus::Ok
        );
        let mut out = MaybeUninit::uninit();
        assert_eq!(
            sidereon_ephemeris_source_ref_v2_init(base.as_ptr(), out.as_mut_ptr()),
            SidereonStatus::Ok
        );
        let mut out: SidereonEphemerisSourceRefV2 = out.assume_init();
        assert!(out.ssr_options.is_null());
        out.ssr_options = options;
        out
    }
}

fn position(
    source: &SidereonEphemerisSourceRefV2,
    t: f64,
) -> (SidereonStatus, SidereonEphemerisPositionOptionalClock) {
    let mut out = MaybeUninit::uninit();
    unsafe {
        let status = sidereon_ephemeris_source_position_optional_clock_selected_at_j2000_s(
            &source.base,
            c"G30".as_ptr(),
            t,
            t,
            out.as_mut_ptr(),
        );
        (status, out.assume_init())
    }
}

pub(crate) fn iode(broadcast: &SidereonBroadcastEphemeris, t: f64) -> u32 {
    let record = broadcast
        .inner
        .select_record_at("G30".parse().unwrap(), t)
        .unwrap();
    record.issue_of_data.unwrap().issue
}

#[test]
fn regional_corrections_go_with_their_providers() {
    let broadcast = broadcast(0);
    let t = j2000(WEEK, TOW_S) + 1.0;
    let store = store(
        SsrReferencePoint::rtcm_ssr_default(),
        WEEK,
        vec![orbit(iode(&broadcast, t), true)],
    );
    let providers = [4_u16, 9];
    let mut stated = options();
    let (status, state) = position(&source(&broadcast, &store, &stated), t);
    assert_eq!((status, state.has_state), (SidereonStatus::Ok, false));
    stated.regional_providers = providers.as_ptr();
    stated.regional_provider_count = 1;
    assert!(
        !position(&source(&broadcast, &store, &stated), t)
            .1
            .has_state
    );
    stated.regional_provider_count = 2;
    let (status, state) = position(&source(&broadcast, &store, &stated), t);
    assert_eq!((status, state.has_state), (SidereonStatus::Ok, true));
    let want = SsrCorrectedEphemeris::new(&broadcast.inner, &store.inner)
        .with_staleness(StalenessPolicy::seconds(120.0))
        .allow_regional_provider(9)
        .try_position_clock_group_delay_selected_at_j2000_s("G30".parse().unwrap(), t, t)
        .unwrap()
        .unwrap()
        .value;
    assert_eq!(state.position_ecef_m, want.0);
    stated.regional_provider_count = 0;
    assert_eq!(
        position(&source(&broadcast, &store, &stated), t).0,
        SidereonStatus::InvalidArgument
    );
    let mut plain = source(&broadcast, &store, &options());
    plain.base.kind = SidereonEphemerisSourceKind::Broadcast as u32;
    assert_eq!(position(&plain, t).0, SidereonStatus::InvalidArgument);
    assert!(last_message().contains("ssr_options"));
}

#[test]
fn a_centre_of_mass_orbit_takes_antennas_and_attitude() {
    let antex = SidereonAntex {
        inner: Antex::parse(ANTEX).unwrap(),
    };
    for (weeks, departs) in [(0, false), (61, true)] {
        let week = WEEK + weeks;
        let broadcast = broadcast(weeks);
        let t = j2000(week, TOW_S) + 1.0;
        let store = store(
            SsrReferencePoint::CenterOfMass,
            week,
            vec![orbit(iode(&broadcast, t), false)],
        );
        let mut mark = SidereonDegradeReason::None as u32;
        let mut stated = options();
        assert!(
            !position(&source(&broadcast, &store, &stated), t)
                .1
                .has_state
        );
        stated.satellite_antennas = &antex;
        assert_eq!(
            position(&source(&broadcast, &store, &stated), t).0,
            SidereonStatus::InvalidArgument
        );
        stated.satellite_attitude = SidereonSsrSatelliteAttitude::NominalSunFixed as u32;
        stated.ut1_departure = &mut mark;
        let (status, state) = position(&source(&broadcast, &store, &stated), t);
        if departs {
            assert_ne!(status, SidereonStatus::Ok, "after the UT1 table");
            assert!(!state.has_state);
        } else {
            assert_eq!((status, state.has_state), (SidereonStatus::Ok, true));
        }
        stated.ut1_permissive = true;
        let (status, state) = position(&source(&broadcast, &store, &stated), t);
        assert_eq!((status, state.has_state), (SidereonStatus::Ok, true));
        let reason = if departs {
            SidereonDegradeReason::AfterCoverage
        } else {
            SidereonDegradeReason::None
        };
        assert_eq!(unsafe { ptr::read_volatile(&mark) }, reason as u32);
        let want = SsrCorrectedEphemeris::new(&broadcast.inner, &store.inner)
            .with_staleness(StalenessPolicy::seconds(120.0))
            .with_satellite_antennas(&antex.inner)
            .with_satellite_attitude(SsrSatelliteAttitude::NominalSunFixed)
            .with_validity(ValidityMode::Permissive)
            .try_position_clock_group_delay_selected_at_j2000_s("G30".parse().unwrap(), t, t)
            .unwrap()
            .unwrap()
            .value;
        assert_eq!(state.position_ecef_m, want.0);
        stated.satellite_antennas = ptr::null();
        assert_eq!(
            position(&source(&broadcast, &store, &stated), t).0,
            SidereonStatus::InvalidArgument
        );
        stated.satellite_attitude = 2;
        assert_eq!(
            position(&source(&broadcast, &store, &stated), t).0,
            SidereonStatus::InvalidArgument
        );
    }
}

#[test]
fn the_group_delay_is_that_of_the_record() {
    let broadcast = broadcast(0);
    let t = j2000(WEEK, TOW_S) + 1.0;
    let store = store(
        SsrReferencePoint::rtcm_ssr_default(),
        WEEK,
        vec![orbit(iode(&broadcast, t), false)],
    );
    let stated = options();
    let source = source(&broadcast, &store, &stated);
    let read = |sat: &CStr, t| unsafe {
        let (mut present, mut delay) = (true, f64::NAN);
        let status = sidereon_ephemeris_source_single_frequency_group_delay_s(
            &source.base,
            sat.as_ptr(),
            t,
            &mut present,
            &mut delay,
        );
        (status, present, delay)
    };
    let want = broadcast
        .inner
        .single_frequency_group_delay_s("G30".parse().unwrap(), t)
        .unwrap();
    assert_ne!(want, 0.0);
    assert_eq!(read(c"G30", t), (SidereonStatus::Ok, true, want));
    assert_eq!(read(c"G29", t), (SidereonStatus::Ok, false, 0.0));
    assert_eq!(
        read(c"G30", f64::INFINITY),
        (SidereonStatus::InvalidArgument, false, 0.0)
    );
}
