//! RTCM streams that arrive in pieces, the reserved bits of a frame, the broadcast
//! record of an ephemeris message, GLONASS code-phase biases in metres and the
//! ionosphere of one VTEC message.

use super::*;
use crate::broadcast::broadcast_record_to_c_full;
use crate::geometry_source::write_list;
use crate::rtcm::{map_rtcm_error, rtcm_operation_boundary, rtcm_wrong_kind};
use crate::ssr::vtec_layer_to_c;
use sidereon_core::rtcm::{RtcmPolicy, SsrStreamAssembler};

/// Decodes an RTCM 3 stream that arrives in pieces and keeps the start of an unfinished
/// frame for the next piece. Release it with sidereon_rtcm_stream_assembler_free.
pub struct SidereonRtcmStreamAssembler {
    inner: SsrStreamAssembler,
}

/// Biases of the four signals of a 1230 message in metres. A signal that the message does
/// not carry, or marks as invalid, is not stated.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtcmGlonassCodePhaseBiasesM {
    pub has_l1_ca_m: bool,
    /// Bias of L1 C/A.
    pub l1_ca_m: f64,
    pub has_l1_p_m: bool,
    /// Bias of L1 P.
    pub l1_p_m: f64,
    pub has_l2_ca_m: bool,
    /// Bias of L2 C/A.
    pub l2_ca_m: f64,
    pub has_l2_p_m: bool,
    /// Bias of L2 P.
    pub l2_p_m: f64,
}

/// Ionosphere of one VTEC message along a line of sight.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonRtcmSsrVtecEvaluation {
    /// Number of layers.
    pub layer_count: usize,
    /// Slant TEC of all layers, TECU.
    pub stec_tecu: f64,
    /// Delay of a pseudorange at the frequency stated, metres.
    pub pseudorange_delay_m: f64,
    /// Advance of a carrier phase at the frequency stated, metres; negative or -0.0.
    pub phase_range_advance_m: f64,
}

/// Start decoding a stream. `policy` is a SidereonRtcmPolicy value: under
/// SIDEREON_RTCM_POLICY_STRICT a frame that departs from the format is refused, under
/// SIDEREON_RTCM_POLICY_LENIENT it is read and the departure recorded.
///
/// Safety: `out` points to a SidereonRtcmStreamAssembler*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtcm_stream_assembler_new(
    policy: u32,
    out: *mut *mut SidereonRtcmStreamAssembler,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtcm_stream_assembler_new";
    clear_outputs!([out], []);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        let policy = match policy {
            x if x == SidereonRtcmPolicy::Strict as u32 => RtcmPolicy::Strict,
            x if x == SidereonRtcmPolicy::Lenient as u32 => RtcmPolicy::Lenient,
            other => return extra_invalid_arg(OP, format!("unknown RTCM policy {other}")),
        };
        let inner = SsrStreamAssembler::with_policy(policy);
        write_boxed_handle(out, SidereonRtcmStreamAssembler { inner });
        SidereonStatus::Ok
    })
}

/// Add the next bytes of the stream and decode every frame that they complete.
///
/// `*out_messages` receives the messages in the order of the stream, an empty list when no
/// frame was completed; release it with sidereon_rtcm_messages_free.
/// `*out_refused_count` is the number of complete frames that were refused: they are the
/// last ones of the skipped frames in the diagnostics
/// (sidereon_rtcm_stream_assembler_diagnostics). A refused frame does not fail the call.
///
/// Safety: `assembler` is a live handle that no other thread uses during the call; `bytes`
/// points to `len` readable bytes or is NULL when `len` is 0; `out_messages` points to a
/// SidereonRtcmMessages* and `out_refused_count` to a size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtcm_stream_assembler_push(
    assembler: *mut SidereonRtcmStreamAssembler,
    bytes: *const u8,
    len: usize,
    out_messages: *mut *mut SidereonRtcmMessages,
    out_refused_count: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtcm_stream_assembler_push";
    clear_outputs!([out_messages, out_refused_count], [assembler, bytes => len]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let chunk = c_try!(require_slice(bytes, len, OP, "bytes"));
        assemble(OP, assembler, out_messages, out_refused_count, |inner| {
            inner.push(chunk)
        })
    })
}

/// End the stream: decode the frames among the bytes that were kept and count the others
/// as passed over. The outputs are those of sidereon_rtcm_stream_assembler_push. The
/// assembler then keeps no bytes and its diagnostics stay.
///
/// Safety: as for sidereon_rtcm_stream_assembler_push.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtcm_stream_assembler_finish(
    assembler: *mut SidereonRtcmStreamAssembler,
    out_messages: *mut *mut SidereonRtcmMessages,
    out_refused_count: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtcm_stream_assembler_finish";
    clear_outputs!([out_messages, out_refused_count], [assembler]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        assemble(
            OP,
            assembler,
            out_messages,
            out_refused_count,
            SsrStreamAssembler::finish,
        )
    })
}

unsafe fn assemble(
    fn_name: &str,
    assembler: *mut SidereonRtcmStreamAssembler,
    out_messages: *mut *mut SidereonRtcmMessages,
    out_refused_count: *mut usize,
    read: impl FnOnce(&mut SsrStreamAssembler) -> Vec<sidereon_core::Result<RtcmMessage>>,
) -> SidereonStatus {
    let out_messages = c_try!(require_out(out_messages, fn_name, "out_messages"));
    let out_refused_count = c_try!(require_out(out_refused_count, fn_name, "out_refused_count"));
    let assembler = c_try!(require_mut(assembler, fn_name, "assembler"));
    let frames = read(&mut assembler.inner);
    let count = frames.len();
    let messages: Vec<RtcmMessage> = frames.into_iter().flatten().collect();
    *out_refused_count = count - messages.len();
    write_boxed_handle(out_messages, SidereonRtcmMessages { messages });
    SidereonStatus::Ok
}

/// Number of bytes kept for the next piece.
///
/// Safety: `assembler` is a live handle; `out_len` points to a size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtcm_stream_assembler_retained_len(
    assembler: *const SidereonRtcmStreamAssembler,
    out_len: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtcm_stream_assembler_retained_len";
    clear_outputs!([out_len], [assembler]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out_len = c_try!(require_out(out_len, OP, "out_len"));
        *out_len = c_try!(require_ref(assembler, OP, "assembler"))
            .inner
            .retained_len();
        SidereonStatus::Ok
    })
}

/// Copy the diagnostics of all bytes so far; their offsets count from the first byte of
/// the stream. Release them with sidereon_rtcm_stream_diagnostics_free.
///
/// Safety: `assembler` is a live handle; `out_diagnostics` points to a
/// SidereonRtcmStreamDiagnostics*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtcm_stream_assembler_diagnostics(
    assembler: *const SidereonRtcmStreamAssembler,
    out_diagnostics: *mut *mut SidereonRtcmStreamDiagnostics,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtcm_stream_assembler_diagnostics";
    clear_outputs!([out_diagnostics], [assembler]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_diagnostics, OP, "out_diagnostics"));
        let assembler = c_try!(require_ref(assembler, OP, "assembler"));
        let diagnostics = assembler.inner.diagnostics().clone();
        write_boxed_handle(out, SidereonRtcmStreamDiagnostics { diagnostics });
        SidereonStatus::Ok
    })
}

/// Release a stream assembler. NULL is ignored.
///
/// Safety: `assembler` is a handle from sidereon_rtcm_stream_assembler_new or NULL.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtcm_stream_assembler_free(
    assembler: *mut SidereonRtcmStreamAssembler,
) {
    free_boxed(assembler);
}

/// sidereon_rtcm_encode_frame with the six reserved bits between the preamble and the
/// length, such as those that sidereon_rtcm_frame_reserved reads. A value above 63 is
/// refused.
///
/// Safety: as for sidereon_rtcm_encode_frame.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtcm_encode_frame_with_reserved(
    body: *const u8,
    body_len: usize,
    reserved: u8,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtcm_encode_frame_with_reserved";
    clear_outputs!([out_written, out_required; out => len], [body => body_len]);
    rtcm_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let body = c_try!(require_slice(body, body_len, OP, "body"));
        match sidereon_core::rtcm::encode_frame_with_reserved(body, reserved) {
            Ok(frame) => write_list(OP, &frame, out, len, out_written, out_required),
            Err(err) => map_rtcm_error(OP, err),
        }
    })
}

/// The six reserved bits of a scanned frame; the format sends them as zero.
///
/// Safety: `frames` is a live handle; `out_reserved` points to a byte.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtcm_frame_reserved(
    frames: *const SidereonRtcmFrames,
    index: usize,
    out_reserved: *mut u8,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtcm_frame_reserved";
    clear_outputs!([out_reserved], [frames]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_reserved, OP, "out_reserved"));
        let frames = c_try!(require_ref(frames, OP, "frames"));
        *out = c_try!(crate::broadcast_records::item_at(OP, &frames.frames, index)).reserved;
        SidereonStatus::Ok
    })
}

/// The broadcast record of a GPS (1019), BeiDou (1042), QZSS (1044), Galileo F/NAV (1045),
/// Galileo I/NAV (1046) or NavIC (1041) ephemeris message.
///
/// GPS, QZSS and NavIC messages carry ten bits of the week: `full_week` is the whole GPS
/// week and has to agree with them. Galileo and BeiDou messages carry the week of their
/// own scale, and a stated `full_week` is refused. A GLONASS message has a record of its
/// own kind: sidereon_rtcm_glonass_ephemeris_to_broadcast_record.
///
/// Message index 0 is the first. sidereon_rtcm_last_error_info has the details of a
/// message that gives no record.
///
/// Safety: `messages` is a live handle; `out_record` points to a SidereonBroadcastRecord.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtcm_message_to_broadcast_record(
    messages: *const SidereonRtcmMessages,
    index: usize,
    has_full_week: bool,
    full_week: u32,
    out_record: *mut SidereonBroadcastRecord,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtcm_message_to_broadcast_record";
    clear_outputs!([out_record], [messages]);
    rtcm_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_record, OP, "out_record"));
        let message = c_try!(rtcm_message_at(OP, messages, index));
        let carries_week = match message {
            RtcmMessage::GpsEphemeris(_)
            | RtcmMessage::QzssEphemeris(_)
            | RtcmMessage::NavicEphemeris(_) => false,
            RtcmMessage::BeidouEphemeris(_)
            | RtcmMessage::GalileoFnavEphemeris(_)
            | RtcmMessage::GalileoInavEphemeris(_) => true,
            _ => {
                return rtcm_wrong_kind(
                    OP,
                    "a GPS, QZSS, NavIC, Galileo or BeiDou ephemeris message",
                )
            }
        };
        if carries_week && has_full_week {
            return extra_invalid_arg(OP, "full_week is stated for a message with a whole week");
        }
        if !carries_week && !has_full_week {
            return extra_invalid_arg(OP, "full_week is required for a message with a short week");
        }
        let record = match message {
            RtcmMessage::GpsEphemeris(eph) => eph.to_broadcast_record(full_week),
            RtcmMessage::QzssEphemeris(eph) => eph.to_broadcast_record(full_week),
            RtcmMessage::NavicEphemeris(eph) => eph.to_broadcast_record(full_week),
            RtcmMessage::BeidouEphemeris(eph) => eph.to_broadcast_record(),
            RtcmMessage::GalileoFnavEphemeris(eph) => eph.to_broadcast_record(),
            RtcmMessage::GalileoInavEphemeris(eph) => eph.to_broadcast_record(),
            _ => return rtcm_wrong_kind(OP, "an ephemeris message"),
        };
        match record {
            Ok(record) => {
                *out = broadcast_record_to_c_full(&record);
                SidereonStatus::Ok
            }
            Err(err) => map_rtcm_error(OP, err),
        }
    })
}

/// The biases of a 1230 message in metres.
///
/// Safety: `biases` points to a SidereonRtcmGlonassCodePhaseBiases; `out` points to a
/// SidereonRtcmGlonassCodePhaseBiasesM.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtcm_glonass_code_phase_biases_m(
    biases: *const SidereonRtcmGlonassCodePhaseBiases,
    out: *mut SidereonRtcmGlonassCodePhaseBiasesM,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtcm_glonass_code_phase_biases_m";
    clear_outputs!([out], [biases]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        let raw = c_try!(require_ref(biases, OP, "biases"));
        let [l1_ca, l1_p, l2_ca, l2_p] = RtcmGlonassCodePhaseBiases {
            reference_station_id: raw.reference_station_id,
            aligned: raw.aligned,
            reserved: raw.reserved,
            l1_ca: raw.has_l1_ca.then_some(raw.l1_ca),
            l1_p: raw.has_l1_p.then_some(raw.l1_p),
            l2_ca: raw.has_l2_ca.then_some(raw.l2_ca),
            l2_p: raw.has_l2_p.then_some(raw.l2_p),
            trailing_bits: Vec::new(),
        }
        .biases_m();
        *out = SidereonRtcmGlonassCodePhaseBiasesM {
            has_l1_ca_m: l1_ca.is_some(),
            l1_ca_m: l1_ca.unwrap_or(0.0),
            has_l1_p_m: l1_p.is_some(),
            l1_p_m: l1_p.unwrap_or(0.0),
            has_l2_ca_m: l2_ca.is_some(),
            l2_ca_m: l2_ca.unwrap_or(0.0),
            has_l2_p_m: l2_p.is_some(),
            l2_p_m: l2_p.unwrap_or(0.0),
        };
        SidereonStatus::Ok
    })
}

/// Ionosphere of the VTEC message `index` between a receiver and a satellite, without a
/// correction store. sidereon_ssr_store_evaluate_vtec takes the time from a query epoch
/// and checks the age; this function evaluates the message as it is.
///
/// `gps_seconds_of_day` is the SSR epoch of the message modulo one day, from 0 to below
/// 86400. The satellite position is that at transmission. `out_layers` receives one entry
/// for each layer.
///
/// Safety: `messages` is a live handle; the positions point to 3 doubles each; `out` points
/// to a SidereonRtcmSsrVtecEvaluation; `out_layers` points to `layer_len` entries or is
/// NULL when `layer_len` is 0; `out_written` and `out_required` point to size_t values.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_rtcm_ssr_vtec_evaluate(
    messages: *const SidereonRtcmMessages,
    index: usize,
    receiver_ecef_m: *const f64,
    satellite_transmit_ecef_m: *const f64,
    gps_seconds_of_day: f64,
    frequency_hz: f64,
    out: *mut SidereonRtcmSsrVtecEvaluation,
    out_layers: *mut SidereonSsrVtecLayerEvaluation,
    layer_len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtcm_ssr_vtec_evaluate";
    clear_outputs!(
        [out, out_written, out_required; out_layers => layer_len],
        [messages, receiver_ecef_m => 3, satellite_transmit_ecef_m => 3]
    );
    rtcm_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let out = c_try!(require_out(out, OP, "out"));
        let RtcmMessage::SsrVtec(vtec) = c_try!(rtcm_message_at(OP, messages, index)) else {
            return rtcm_wrong_kind(OP, "an SSR VTEC message");
        };
        let receiver = *c_try!(require_f64_array::<3>(
            receiver_ecef_m,
            OP,
            "receiver_ecef_m"
        ));
        let satellite = *c_try!(require_f64_array::<3>(
            satellite_transmit_ecef_m,
            OP,
            "satellite_transmit_ecef_m"
        ));
        let evaluation = match vtec.evaluate(receiver, satellite, gps_seconds_of_day, frequency_hz)
        {
            Ok(evaluation) => evaluation,
            Err(err) => return map_rtcm_error(OP, err),
        };
        let layers: Vec<_> = evaluation.layers.iter().map(vtec_layer_to_c).collect();
        c_try!(copy_prefix_to_c(
            OP,
            "out_layers",
            &layers,
            out_layers,
            layer_len,
            out_written,
            out_required
        ));
        *out = SidereonRtcmSsrVtecEvaluation {
            layer_count: layers.len(),
            stec_tecu: evaluation.stec_tecu,
            pseudorange_delay_m: evaluation.pseudorange_delay_m,
            phase_range_advance_m: evaluation.phase_range_advance_m,
        };
        SidereonStatus::Ok
    })
}
