//! RTCM streams in pieces, reserved bits, broadcast records of ephemeris messages, GLONASS
//! biases and the ionosphere of a message, against the engine.

use super::*;
use crate::rtcm::*;
use crate::rtcm_records::*;
use crate::source_positioning_tests::last_message;
use sidereon_core::rtcm::{SsrStreamAssembler, SsrVtecLayer, SsrVtecMessage};
use std::mem::MaybeUninit;

fn station(id: u16) -> RtcmMessage {
    RtcmMessage::GlonassCodePhaseBiases(RtcmGlonassCodePhaseBiases {
        reference_station_id: id,
        aligned: true,
        reserved: 0,
        l1_ca: Some(-250),
        l1_p: None,
        l2_ca: Some(75),
        l2_p: None,
        trailing_bits: Vec::new(),
    })
}

fn vtec() -> SsrVtecMessage {
    let layer = |height, first| SsrVtecLayer {
        height,
        degree: 2,
        order: 1,
        cosine: vec![first, 120, -60, 40, 30],
        sine: vec![25, -15],
    };
    SsrVtecMessage {
        message_number: 1264,
        igs_ssr_version: None,
        epoch_time_s: 50_400,
        update_interval: 2,
        multiple_message: false,
        iod_ssr: 1,
        provider_id: 256,
        solution_id: 1,
        quality_indicator: 0,
        layers: vec![layer(45, 6000), layer(70, 900)],
        trailing_bits: Vec::new(),
    }
}

unsafe fn count(messages: *const SidereonRtcmMessages) -> usize {
    (*messages).messages.len()
}

#[test]
fn a_stream_in_pieces_gives_the_messages_of_the_whole() {
    let frames: Vec<u8> = (1..=3)
        .flat_map(|id| station(id).to_frame().unwrap())
        .collect();
    let mut stream = vec![0x11, 0x22];
    stream.extend(&frames);
    let last = stream.len() - 1;
    // The last frame fails its checksum.
    stream[last] ^= 1;
    unsafe {
        let mut assembler = ptr::null_mut();
        assert_eq!(
            sidereon_rtcm_stream_assembler_new(2, &mut assembler),
            SidereonStatus::InvalidArgument
        );
        assert!(assembler.is_null());
        assert_eq!(
            sidereon_rtcm_stream_assembler_new(SidereonRtcmPolicy::Strict as u32, &mut assembler),
            SidereonStatus::Ok
        );
        let mut direct = SsrStreamAssembler::new();
        let mut got = Vec::new();
        for piece in stream.chunks(7) {
            let (mut messages, mut refused) = (ptr::null_mut(), usize::MAX);
            assert_eq!(
                sidereon_rtcm_stream_assembler_push(
                    assembler,
                    piece.as_ptr(),
                    piece.len(),
                    &mut messages,
                    &mut refused
                ),
                SidereonStatus::Ok
            );
            let want = direct.push(piece);
            assert_eq!(refused, want.iter().filter(|frame| frame.is_err()).count());
            assert_eq!(count(messages) + refused, want.len());
            got.append(&mut (*messages).messages);
            sidereon_rtcm_messages_free(messages);
            let mut retained = 0;
            assert_eq!(
                sidereon_rtcm_stream_assembler_retained_len(assembler, &mut retained),
                SidereonStatus::Ok
            );
            assert_eq!(retained, direct.retained_len());
        }
        let (mut messages, mut refused) = (ptr::null_mut(), usize::MAX);
        assert_eq!(
            sidereon_rtcm_stream_assembler_finish(assembler, &mut messages, &mut refused),
            SidereonStatus::Ok
        );
        assert_eq!(count(messages) + refused, direct.finish().len());
        sidereon_rtcm_messages_free(messages);
        assert_eq!(got, [station(1), station(2)]);
        let mut diagnostics = ptr::null_mut();
        assert_eq!(
            sidereon_rtcm_stream_assembler_diagnostics(assembler, &mut diagnostics),
            SidereonStatus::Ok
        );
        assert_eq!(
            format!("{:?}", (*diagnostics).diagnostics),
            format!("{:?}", direct.diagnostics())
        );
        let mut failures = 0;
        assert_eq!(
            sidereon_rtcm_stream_diagnostics_crc_failures(diagnostics, &mut failures),
            SidereonStatus::Ok
        );
        assert!(failures > 0);
        sidereon_rtcm_stream_diagnostics_free(diagnostics);
        assert_eq!(
            sidereon_rtcm_stream_assembler_push(
                ptr::null_mut(),
                stream.as_ptr(),
                1,
                &mut messages,
                &mut refused
            ),
            SidereonStatus::NullPointer
        );
        assert!(messages.is_null() && refused == 0);
        sidereon_rtcm_stream_assembler_free(assembler);
        sidereon_rtcm_stream_assembler_free(ptr::null_mut());
    }
}

#[test]
fn reserved_bits_of_a_frame_are_kept() {
    let frame = station(7).to_frame().unwrap();
    let body = &frame[3..frame.len() - 3];
    let encode = |reserved, out: &mut [u8]| unsafe {
        let (mut written, mut required) = (0, 0);
        let status = sidereon_rtcm_encode_frame_with_reserved(
            body.as_ptr(),
            body.len(),
            reserved,
            if out.is_empty() {
                ptr::null_mut()
            } else {
                out.as_mut_ptr()
            },
            out.len(),
            &mut written,
            &mut required,
        );
        (status, written, required)
    };
    let mut out = vec![0; frame.len()];
    assert_eq!(
        encode(0, &mut out),
        (SidereonStatus::Ok, frame.len(), frame.len())
    );
    assert_eq!(out, frame);
    assert_eq!(encode(41, &mut out).0, SidereonStatus::Ok);
    assert_eq!(
        out,
        sidereon_core::rtcm::encode_frame_with_reserved(body, 41).unwrap()
    );
    assert_eq!(encode(0, &mut []), (SidereonStatus::Ok, 0, frame.len()));
    unsafe {
        let mut frames = ptr::null_mut();
        assert_eq!(
            sidereon_rtcm_scan_frames(out.as_ptr(), out.len(), &mut frames),
            SidereonStatus::Ok
        );
        let mut reserved = 0;
        assert_eq!(
            sidereon_rtcm_frame_reserved(frames, 0, &mut reserved),
            SidereonStatus::Ok
        );
        assert_eq!(reserved, 41);
        assert_eq!(
            sidereon_rtcm_frame_reserved(frames, 1, &mut reserved),
            SidereonStatus::InvalidArgument
        );
        assert_eq!(reserved, 0);
        sidereon_rtcm_frames_free(frames);
    }
    assert_ne!(encode(64, &mut out).0, SidereonStatus::Ok);
}

/// Zero is a valid representation for every integer and bool of these messages.
fn blank<T: Copy>() -> T {
    unsafe { std::mem::zeroed() }
}

#[test]
fn ephemeris_messages_give_the_records_of_the_engine() {
    let mut gps = rtcm_gps_ephemeris_from_c(&blank());
    (gps.satellite_id, gps.week_number, gps.sqrt_a, gps.t_oe) =
        (5, 2425 % 1024, 2_702_000_000, 450);
    let mut qzss = rtcm_qzss_ephemeris_from_c(&blank());
    (qzss.satellite_id, qzss.week_number, qzss.sqrt_a) = (2, 2425 % 1024, 3_400_000_000);
    let mut navic = rtcm_navic_ephemeris_from_c(&blank());
    (navic.satellite_id, navic.week_number, navic.sqrt_a) = (3, 2425 % 1024, 3_400_000_000);
    let mut beidou = rtcm_beidou_ephemeris_from_c(&blank());
    (beidou.satellite_id, beidou.week_number, beidou.sqrt_a) = (11, 1069, 2_760_000_000);
    let mut fnav = rtcm_galileo_fnav_ephemeris_from_c(&blank());
    (fnav.satellite_id, fnav.week_number, fnav.sqrt_a) = (12, 1401, 2_852_000_000);
    let mut inav = rtcm_galileo_inav_ephemeris_from_c(&blank());
    (inav.satellite_id, inav.week_number, inav.sqrt_a) = (13, 1401, 2_852_000_000);
    let want = [
        gps.to_broadcast_record(2425),
        qzss.to_broadcast_record(2425),
        navic.to_broadcast_record(2425),
        beidou.to_broadcast_record(),
        fnav.to_broadcast_record(),
        inav.to_broadcast_record(),
    ];
    let messages = SidereonRtcmMessages {
        messages: vec![
            RtcmMessage::GpsEphemeris(gps),
            RtcmMessage::QzssEphemeris(qzss),
            RtcmMessage::NavicEphemeris(navic),
            RtcmMessage::BeidouEphemeris(beidou),
            RtcmMessage::GalileoFnavEphemeris(fnav),
            RtcmMessage::GalileoInavEphemeris(inav),
            station(1),
        ],
    };
    let read = |index, stated, week| unsafe {
        let mut out = MaybeUninit::uninit();
        let status = sidereon_rtcm_message_to_broadcast_record(
            &messages,
            index,
            stated,
            week,
            out.as_mut_ptr(),
        );
        (status, out.assume_init())
    };
    for (index, want) in want.into_iter().enumerate() {
        let want = crate::broadcast::broadcast_record_to_c_full(&want.unwrap());
        let stated = index < 3;
        let (status, got) = read(index, stated, if stated { 2425 } else { 0 });
        assert_eq!(status, SidereonStatus::Ok, "{index}");
        assert_eq!(got.sat_id.bytes, want.sat_id.bytes);
        assert_eq!(got.message, want.message);
        assert_eq!((got.week, got.toe.week), (want.week, want.toe.week));
        assert_eq!(
            [
                got.toe.tow_s,
                got.toc.tow_s,
                got.elements.sqrt_a,
                got.clock.af0
            ]
            .map(f64::to_bits),
            [
                want.toe.tow_s,
                want.toc.tow_s,
                want.elements.sqrt_a,
                want.clock.af0
            ]
            .map(f64::to_bits)
        );
        // The week is stated exactly where the message has only a part of it.
        assert_eq!(
            read(index, !stated, 2425).0,
            SidereonStatus::InvalidArgument
        );
        assert!(last_message().contains("full_week"));
    }
    assert_ne!(read(0, true, 2426).0, SidereonStatus::Ok);
    assert_ne!(read(6, false, 0).0, SidereonStatus::Ok);
    assert_ne!(read(7, false, 0).0, SidereonStatus::Ok);
}

#[test]
fn glonass_biases_are_in_metres() {
    let RtcmMessage::GlonassCodePhaseBiases(raw) = station(9) else {
        unreachable!()
    };
    let mut stated: SidereonRtcmGlonassCodePhaseBiases = blank();
    (stated.has_l1_ca, stated.l1_ca) = (true, -250);
    (stated.has_l2_ca, stated.l2_ca) = (true, 75);
    let mut out = MaybeUninit::uninit();
    unsafe {
        assert_eq!(
            sidereon_rtcm_glonass_code_phase_biases_m(&stated, out.as_mut_ptr()),
            SidereonStatus::Ok
        );
        let out: SidereonRtcmGlonassCodePhaseBiasesM = out.assume_init();
        let got = [
            out.has_l1_ca_m.then_some(out.l1_ca_m),
            out.has_l1_p_m.then_some(out.l1_p_m),
            out.has_l2_ca_m.then_some(out.l2_ca_m),
            out.has_l2_p_m.then_some(out.l2_p_m),
        ];
        assert_eq!(got, raw.biases_m());
        assert_eq!(got[1], None);
        assert_eq!(out.l1_p_m, 0.0);
    }
}

#[test]
fn the_ionosphere_of_a_message_matches_the_engine() {
    let message = vtec();
    let receiver = [4_075_580.0, 931_853.0, 4_801_568.0];
    let satellite = [15_600_000.0, 7_540_000.0, 20_140_000.0];
    let want = message
        .evaluate(receiver, satellite, 50_400.0, 1_575_420_000.0)
        .unwrap();
    let messages = SidereonRtcmMessages {
        messages: vec![RtcmMessage::SsrVtec(message), station(1)],
    };
    let evaluate = |index, frequency_hz, layers: &mut [MaybeUninit<_>]| unsafe {
        let mut out = MaybeUninit::uninit();
        let (mut written, mut required) = (0, 0);
        let status = sidereon_rtcm_ssr_vtec_evaluate(
            &messages,
            index,
            receiver.as_ptr(),
            satellite.as_ptr(),
            50_400.0,
            frequency_hz,
            out.as_mut_ptr(),
            if layers.is_empty() {
                ptr::null_mut()
            } else {
                layers.as_mut_ptr().cast::<SidereonSsrVtecLayerEvaluation>()
            },
            layers.len(),
            &mut written,
            &mut required,
        );
        (status, out.assume_init(), written, required)
    };
    let mut layers: [MaybeUninit<SidereonSsrVtecLayerEvaluation>; 2] =
        [MaybeUninit::uninit(), MaybeUninit::uninit()];
    let (status, out, written, required) = evaluate(0, 1_575_420_000.0, &mut layers);
    assert_eq!((status, written, required), (SidereonStatus::Ok, 2, 2));
    assert_eq!(out.layer_count, 2);
    assert_eq!(
        [
            out.stec_tecu,
            out.pseudorange_delay_m,
            out.phase_range_advance_m
        ]
        .map(f64::to_bits),
        [
            want.stec_tecu,
            want.pseudorange_delay_m,
            want.phase_range_advance_m
        ]
        .map(f64::to_bits)
    );
    assert!(out.stec_tecu > 0.0);
    for (got, want) in layers.iter().zip(&want.layers) {
        let got = unsafe { got.assume_init_ref() };
        assert_eq!(got.stec_tecu.to_bits(), want.stec_tecu.to_bits());
        assert_eq!(got.vtec_tecu.to_bits(), want.vtec_tecu.to_bits());
    }
    let (status, out, written, required) = evaluate(0, 1_575_420_000.0, &mut []);
    assert_eq!((status, written, required), (SidereonStatus::Ok, 0, 2));
    assert_eq!(out.stec_tecu.to_bits(), want.stec_tecu.to_bits());
    assert_ne!(evaluate(0, 0.0, &mut []).0, SidereonStatus::Ok);
    assert_ne!(evaluate(1, 1_575_420_000.0, &mut []).0, SidereonStatus::Ok);
}
