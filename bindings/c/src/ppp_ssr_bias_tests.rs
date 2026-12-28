//! The biases of an SSR stream for a precise point position, against the engine.

use super::*;
use crate::broadcast::{sidereon_broadcast_ephemeris_free, sidereon_broadcast_ephemeris_parse_nav};
use crate::ephemeris_source::*;
use crate::ppp_ssr_bias::*;
use crate::ssr::*;
use sidereon_core::constants::{GPS_EPOCH_TO_J2000_S, SECONDS_PER_WEEK};
use sidereon_core::precise_positioning::{PppCorrectionLookup, SsrPppBiasOptions};
use sidereon_core::rtcm::{
    Message, SsrClockRecord, SsrCodeBiasRecord, SsrHeader, SsrKind, SsrMessage, SsrOrbitRecord,
    SsrPhaseBiasRecord, SsrPhaseBiasSignal,
};
use std::mem::MaybeUninit;

const WEEK: u32 = 2425;
const TOW_S: f64 = 344_970.0;

pub(crate) fn message(number: u16, kind: SsrKind) -> SsrMessage {
    SsrMessage {
        message_number: number,
        igs_ssr_version: None,
        system: GnssSystem::Gps,
        kind,
        header: SsrHeader {
            epoch_time_s: TOW_S as u32,
            update_interval: 0,
            multiple_message: false,
            iod_ssr: 3,
            provider_id: 9,
            solution_id: 1,
            satellite_reference_datum: None,
            dispersive_bias_consistency: None,
            mw_consistency: None,
            satellite_count: 1,
        },
        orbit: Vec::new(),
        clock: Vec::new(),
        code_bias: Vec::new(),
        phase_bias: Vec::new(),
        ura: Vec::new(),
        padding_bits: Vec::new(),
    }
}

/// Orbit and clock, code biases and phase biases of G30.
pub(crate) fn stream(iode: u32) -> Vec<u8> {
    let mut orbit = message(1060, SsrKind::CombinedOrbitClock);
    orbit.header.satellite_reference_datum = Some(false);
    orbit.orbit.push(SsrOrbitRecord {
        satellite_id: 30,
        iode,
        iod_crc: None,
        delta_radial: 100,
        delta_along: 0,
        delta_cross: 0,
        dot_delta_radial: 0,
        dot_delta_along: 0,
        dot_delta_cross: 0,
    });
    orbit.clock.push(SsrClockRecord {
        satellite_id: 30,
        c0: 0,
        c1: 0,
        c2: 0,
    });
    // 0 is L1 C/A and 11 L2 Z-tracking.
    let mut code = message(1059, SsrKind::CodeBias);
    code.code_bias.push(SsrCodeBiasRecord {
        satellite_id: 30,
        biases: vec![(0, 25), (11, -40)],
    });
    let mut phase = message(1265, SsrKind::PhaseBias);
    phase.header.dispersive_bias_consistency = Some(true);
    phase.header.mw_consistency = Some(true);
    phase.phase_bias.push(SsrPhaseBiasRecord {
        satellite_id: 30,
        yaw_angle: 0,
        yaw_rate: 0,
        biases: [(0, 1200), (11, -900)]
            .map(|(signal_id, bias)| SsrPhaseBiasSignal {
                signal_id,
                integer_indicator: 1,
                wide_lane_integer_indicator: 2,
                discontinuity_counter: 4,
                bias,
            })
            .to_vec(),
    });
    [orbit, code, phase]
        .into_iter()
        .flat_map(|message| Message::Ssr(message).to_frame().unwrap())
        .collect()
}

#[test]
fn stream_biases_match_the_engine() {
    let nav = include_bytes!("../tests/fixtures/ssr/BRDC00WRD_S_20261820000_G30_G31.rnx");
    let t = f64::from(WEEK) * SECONDS_PER_WEEK + TOW_S - GPS_EPOCH_TO_J2000_S;
    let sat: GnssSatelliteId = "G30".parse().unwrap();
    unsafe {
        let mut broadcast = ptr::null_mut();
        assert_eq!(
            sidereon_broadcast_ephemeris_parse_nav(nav.as_ptr(), nav.len(), &mut broadcast),
            SidereonStatus::Ok
        );
        let record = (*broadcast).inner.select_record_at(sat, t).unwrap();
        let frames = stream(record.issue_of_data.unwrap().issue as u32);
        let week_tow = SidereonGnssWeekTow {
            system: SidereonTimeScale::Gpst as u32,
            week: WEEK,
            tow_s: TOW_S,
        };
        let mut store = ptr::null_mut();
        assert_eq!(
            sidereon_ssr_store_from_rtcm(frames.as_ptr(), frames.len(), &week_tow, &mut store),
            SidereonStatus::Ok
        );
        let mut source = MaybeUninit::uninit();
        assert_eq!(
            sidereon_ephemeris_source_ref_ssr(
                broadcast,
                store,
                120.0,
                SidereonSsrMissingCorrectionAction::Decline as u32,
                false,
                0,
                0,
                source.as_mut_ptr(),
            ),
            SidereonStatus::Ok
        );
        let source = source.assume_init();
        let civil = SidereonPppCivilDateTime {
            year: 2026,
            month: 7,
            day: 1,
            hour: 23,
            minute: 49,
            second: 31.0,
        };
        let observation = SidereonPppObservation {
            sat_id: c"G30".as_ptr(),
            ambiguity_id: c"G30".as_ptr(),
            code_m: 22_000_000.0,
            phase_m: 22_000_000.0,
            freq1_hz: 1_575_420_000.0,
            freq2_hz: 1_227_600_000.0,
            code1_signal: c"1C".as_ptr(),
            code2_signal: c"2W".as_ptr(),
            phase1_signal: c"1C".as_ptr(),
            phase2_signal: c"2W".as_ptr(),
            has_glonass_channel: false,
            glonass_channel: 0,
        };
        let epoch = SidereonPppEpoch {
            civil,
            jd_whole: 2_461_223.0,
            jd_fraction: 0.5,
            t_rx_j2000_s: t + 1.0,
            observations: &observation,
            observation_count: 1,
        };
        let core_epochs = crate::solve::ppp_epochs_from_c("test", &epoch, 1).unwrap();
        let mut options = MaybeUninit::uninit();
        assert_eq!(
            sidereon_ppp_ssr_bias_options_init(options.as_mut_ptr()),
            SidereonStatus::Ok
        );
        let mut options: SidereonPppSsrBiasOptions = options.assume_init();
        assert!(options.apply_code_biases && options.apply_phase_biases);
        let build = |options: &SidereonPppSsrBiasOptions| {
            let (mut lookup, mut report) = (ptr::null_mut(), ptr::null_mut());
            let status = sidereon_ppp_correction_lookup_with_ssr_biases(
                ptr::null(),
                &source,
                &epoch,
                1,
                options,
                &mut lookup,
                &mut report,
            );
            (status, lookup, report)
        };
        let (status, lookup, report) = build(&options);
        assert_eq!(status, SidereonStatus::Ok);
        let (want, want_report) =
            with_source("test", &source, |any| match any {
                AnySource::Ssr(_, corrected, _) => Ok(PppCorrectionLookup::default()
                    .with_ssr_biases(corrected, &core_epochs, &SsrPppBiasOptions::default())),
                _ => unreachable!(),
            })
            .unwrap();
        assert_eq!(format!("{:?}", (*lookup).inner), format!("{want:?}"));
        let mut summary = MaybeUninit::uninit();
        assert_eq!(
            sidereon_ppp_ssr_bias_report_summary(report, summary.as_mut_ptr()),
            SidereonStatus::Ok
        );
        let summary = summary.assume_init();
        assert_eq!(summary.code_applied_count, want_report.code_applied_count);
        assert_eq!(summary.phase_applied_count, want_report.phase_applied_count);
        assert_eq!(
            (summary.code_applied_count, summary.phase_applied_count),
            (1, 1)
        );
        assert_eq!(summary.status, SidereonPppSsrBiasStatus::AllApplied);
        let mut rows = [MaybeUninit::<SidereonPppSsrBias>::uninit()];
        let (mut written, mut required) = (0, 0);
        assert_eq!(
            sidereon_ppp_correction_lookup_ssr_biases(
                lookup,
                rows[0].as_mut_ptr(),
                1,
                &mut written,
                &mut required
            ),
            SidereonStatus::Ok
        );
        assert_eq!((written, required), (1, 1));
        let row = rows[0].assume_init();
        assert!(row.has_code_bias_m && row.has_phase_bias_m);
        assert!(row.code_records[0].present && row.phase_records[1].present);

        // The arc of a phase bias goes back in with the next epochs.
        let mut token = ptr::null_mut();
        assert_eq!(
            sidereon_ppp_ssr_bias_report_phase_continuity(report, 0, 0, &mut token),
            SidereonStatus::Ok
        );
        let arc = SidereonPppPhaseContinuity {
            ambiguity_id: c"G30".as_ptr(),
            signal: c"1C".as_ptr(),
            token,
        };
        options.continuity = &arc;
        options.continuity_count = 1;
        let (status, next_lookup, next_report) = build(&options);
        assert_eq!(status, SidereonStatus::Ok);
        let mut next = MaybeUninit::uninit();
        sidereon_ppp_ssr_bias_report_summary(next_report, next.as_mut_ptr());
        assert_eq!(next.assume_init().phase_discontinuity_count, 0);
        sidereon_ppp_correction_lookup_free(next_lookup);
        sidereon_ppp_ssr_bias_report_free(next_report);

        // Refused: an arc without phase biases, one arc twice, an empty list.
        let twice = [arc, arc];
        let mut without_phase = options;
        without_phase.apply_phase_biases = false;
        let mut doubled = options;
        (doubled.continuity, doubled.continuity_count) = (twice.as_ptr(), 2);
        let mut empty = options;
        empty.continuity_count = 0;
        for refused in [without_phase, doubled, empty] {
            let (status, lookup, report) = build(&refused);
            assert_eq!(status, SidereonStatus::InvalidArgument);
            assert!(lookup.is_null() && report.is_null());
        }
        sidereon_ssr_phase_continuity_token_free(token);
        sidereon_ppp_correction_lookup_free(lookup);
        sidereon_ppp_ssr_bias_report_free(report);
        sidereon_ssr_store_free(store);
        sidereon_broadcast_ephemeris_free(broadcast);
    }
}
