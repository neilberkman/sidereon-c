use super::*;

/// Why the fallback produced a fix from broadcast ephemeris. Mirrors
/// sidereon_core::positioning::BroadcastReason.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonBroadcastReasonKind {
    /// The precise staleness selection declined outright; the carried selection
    /// status is the exact reason.
    PreciseUnavailable = 0,
    /// A stale (within-cap) precise product was selected but could not serve the
    /// requested epoch, so broadcast was used; the attempted product's staleness
    /// is carried.
    PreciseDegradedUnusable = 1,
}

/// A broadcast (navigation-message) ephemeris source for the supported real-time
/// / offline SPP mode. Opaque to C. Create with
/// sidereon_broadcast_ephemeris_parse_nav and release with
/// sidereon_broadcast_ephemeris_free.
pub struct SidereonBroadcastEphemeris {
    pub(crate) inner: Arc<BroadcastEphemeris>,
    pub(crate) nav_text: Box<str>,
    pub(crate) extra_modern: Vec<sidereon_core::rinex::nav::ModernBroadcastRecord>,
    pub(crate) from_modern_only: bool,
    // BroadcastStore intentionally keeps this header value private. Keep the
    // parsed header value beside the public store handle so the C surface does
    // not replace an optional value with a sentinel.
    pub(crate) leap_seconds: Option<f64>,
    pub(crate) beidou_signals: (BeidouSppSignal, BeidouSppSignal),
}

pub(crate) fn rebuild_broadcast_inner(
    op: &str,
    broadcast: &SidereonBroadcastEphemeris,
) -> Result<BroadcastEphemeris, SidereonStatus> {
    let mut inner = if broadcast.from_modern_only {
        BroadcastEphemeris::new(Vec::new()).map_err(|e| {
            crate::engine_error::record_engine_error(
                crate::engine_error::SidereonEngineErrorFamily::RinexNav,
                op,
                crate::engine_error::core_error_value(&e),
            );
            extra_invalid_arg(op, e)
        })?
    } else {
        BroadcastEphemeris::from_nav(&broadcast.nav_text).map_err(|e| {
            crate::engine_error::record_engine_error(
                crate::engine_error::SidereonEngineErrorFamily::Facade,
                op,
                crate::engine_error::facade_error_value(&sidereon::Error::RinexNav(e.clone())),
            );
            extra_invalid_arg(op, e)
        })?
    };
    if !broadcast.extra_modern.is_empty() {
        inner
            .extend_modern_records(broadcast.extra_modern.iter().cloned())
            .map_err(|e| {
                crate::engine_error::record_engine_error(
                    crate::engine_error::SidereonEngineErrorFamily::RinexNav,
                    op,
                    crate::engine_error::core_error_value(&e),
                );
                extra_invalid_arg(op, e)
            })?;
    }
    inner.set_message_preference(broadcast.inner.message_preference());
    inner.set_selection_policy(broadcast.inner.selection_policy());
    let (first, second) = broadcast.beidou_signals;
    inner
        .set_beidou_spp_signals(first, second)
        .map_err(|e| extra_invalid_arg(op, e))?;
    Ok(inner)
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_state_at_epoch_queries(
    broadcast: *const SidereonBroadcastEphemeris,
    sat_id: *const c_char,
    state_epoch: *const SidereonExactEpochQuery,
    selection_epoch: *const SidereonExactEpochQuery,
    out: *mut SidereonEphemerisSourceState,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_broadcast_state_at_epoch_queries";
    crate::engine_error::engine_error_operation_boundary(FN_NAME, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, FN_NAME, "out"));
        *out = SidereonEphemerisSourceState::default();
        record_degrade_reason(None);
        let broadcast = c_try!(require_ref(broadcast, FN_NAME, "broadcast"));
        let satellite = c_try!(parse_satellite_token(FN_NAME, sat_id));
        let state_epoch = c_try!(require_ref(state_epoch, FN_NAME, "state_epoch"));
        let selection_epoch = c_try!(require_ref(selection_epoch, FN_NAME, "selection_epoch"));
        let state = c_try!(guard_core(
            || {
                sidereon_core::positioning::EphemerisSource::try_position_clock_group_delay_selected_at_epoch_query(
                broadcast.inner.as_ref(), satellite, &state_epoch.inner, &selection_epoch.inner,
            )
            },
            |error| crate::precise::precise_source_error_to_status(FN_NAME, error),
        ));
        if let Some(state) = state {
            record_degrade_reason(state.degraded);
            *out = SidereonEphemerisSourceState {
                has_state: true,
                position_ecef_m: state.value.0,
                clock_s: state.value.1,
                has_group_delay: state.value.2.is_some(),
                group_delay_s: state.value.2.unwrap_or_default(),
                degraded: state.degraded.is_some(),
            };
        }
        SidereonStatus::Ok
    })
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_transmit_epoch_clock_at_epoch_queries(
    broadcast: *const SidereonBroadcastEphemeris,
    sat_id: *const c_char,
    transmit_epoch: *const SidereonExactEpochQuery,
    selection_epoch: *const SidereonExactEpochQuery,
    out_has_clock: *mut bool,
    out_clock_s: *mut f64,
    out_degraded: *mut bool,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_broadcast_transmit_epoch_clock_at_epoch_queries";
    clear_outputs!(
        [out_has_clock, out_clock_s, out_degraded],
        [broadcast, transmit_epoch, selection_epoch],
        [crate::text_ranges(
            crate::MAX_SATELLITE_TOKEN_BYTES,
            [sat_id]
        )]
    );
    crate::engine_error::engine_error_operation_boundary(FN_NAME, SidereonStatus::Panic, || {
        if !out_has_clock.is_null() && !out_clock_s.is_null() && !out_degraded.is_null() {
            let outputs = [
                Some((
                    c_try!(checked_output_range(
                        FN_NAME,
                        out_has_clock,
                        1,
                        "out_has_clock"
                    )),
                    "out_has_clock",
                )),
                Some((
                    c_try!(checked_output_range(FN_NAME, out_clock_s, 1, "out_clock_s")),
                    "out_clock_s",
                )),
                Some((
                    c_try!(checked_output_range(
                        FN_NAME,
                        out_degraded,
                        1,
                        "out_degraded"
                    )),
                    "out_degraded",
                )),
            ];
            c_try!(reject_overlapping_optional_outputs(FN_NAME, &outputs));
        }
        let out_has_clock = c_try!(require_out(out_has_clock, FN_NAME, "out_has_clock"));
        let out_clock_s = c_try!(require_out(out_clock_s, FN_NAME, "out_clock_s"));
        let out_degraded = c_try!(require_out(out_degraded, FN_NAME, "out_degraded"));
        *out_has_clock = false;
        *out_clock_s = 0.0;
        *out_degraded = false;
        record_degrade_reason(None);
        let broadcast = c_try!(require_ref(broadcast, FN_NAME, "broadcast"));
        let satellite = c_try!(parse_satellite_token(FN_NAME, sat_id));
        let transmit_epoch = c_try!(require_ref(transmit_epoch, FN_NAME, "transmit_epoch"));
        let selection_epoch = c_try!(require_ref(selection_epoch, FN_NAME, "selection_epoch"));
        let clock = c_try!(guard_core(
            || sidereon_core::positioning::EphemerisSource::try_transmit_epoch_clock_at_epoch_query(
                broadcast.inner.as_ref(),
                satellite,
                &transmit_epoch.inner,
                &selection_epoch.inner,
            ),
            |error| crate::precise::precise_source_error_to_status(FN_NAME, error),
        ));
        if let Some(clock) = clock {
            *out_has_clock = true;
            *out_clock_s = clock.value;
            record_degrade_reason(clock.degraded);
            *out_degraded = clock.degraded.is_some();
        }
        SidereonStatus::Ok
    })
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_clock_relativity_at_epoch_query(
    broadcast: *const SidereonBroadcastEphemeris,
    sat_id: *const c_char,
    epoch: *const SidereonExactEpochQuery,
    position_ecef_m: *const f64,
    out_kind: *mut SidereonClockRelativityKind,
    out_term_s: *mut f64,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_broadcast_clock_relativity_at_epoch_query";
    clear_outputs!(
        [out_kind, out_term_s],
        [broadcast, epoch, position_ecef_m => 3],
        [crate::text_ranges(crate::MAX_SATELLITE_TOKEN_BYTES, [sat_id])]
    );
    ffi_boundary(FN_NAME, SidereonStatus::Panic, || {
        if !out_kind.is_null() && !out_term_s.is_null() {
            let outputs = [
                Some((
                    c_try!(checked_output_range(FN_NAME, out_kind, 1, "out_kind")),
                    "out_kind",
                )),
                Some((
                    c_try!(checked_output_range(FN_NAME, out_term_s, 1, "out_term_s")),
                    "out_term_s",
                )),
            ];
            c_try!(reject_overlapping_optional_outputs(FN_NAME, &outputs));
        }
        let out_kind = c_try!(require_out(out_kind, FN_NAME, "out_kind"));
        let out_term_s = c_try!(require_out(out_term_s, FN_NAME, "out_term_s"));
        *out_kind = SidereonClockRelativityKind::NotApplicable;
        *out_term_s = 0.0;
        let broadcast = c_try!(require_ref(broadcast, FN_NAME, "broadcast"));
        let satellite = c_try!(parse_satellite_token(FN_NAME, sat_id));
        let epoch = c_try!(require_ref(epoch, FN_NAME, "epoch"));
        let position = c_try!(require_slice(
            position_ecef_m,
            3,
            FN_NAME,
            "position_ecef_m"
        ));
        match sidereon_core::positioning::EphemerisSource::clock_relativity_for_state_at_epoch_query(
            broadcast.inner.as_ref(),
            satellite,
            &epoch.inner,
            [position[0], position[1], position[2]],
        ) {
            sidereon_core::positioning::ClockRelativity::NotApplicable => {}
            sidereon_core::positioning::ClockRelativity::Term(term) => {
                *out_kind = SidereonClockRelativityKind::Term;
                *out_term_s = term;
            }
            sidereon_core::positioning::ClockRelativity::Unavailable => {
                *out_kind = SidereonClockRelativityKind::Unavailable;
            }
        }
        SidereonStatus::Ok
    })
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_ephemeris_variance_at_epoch_queries(
    broadcast: *const SidereonBroadcastEphemeris,
    sat_id: *const c_char,
    state_epoch: *const SidereonExactEpochQuery,
    selection_epoch: *const SidereonExactEpochQuery,
    out_variance_m2: *mut f64,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_broadcast_ephemeris_variance_at_epoch_queries";
    ffi_boundary(FN_NAME, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_variance_m2, FN_NAME, "out_variance_m2"));
        *out = 0.0;
        let broadcast = c_try!(require_ref(broadcast, FN_NAME, "broadcast"));
        let satellite = c_try!(parse_satellite_token(FN_NAME, sat_id));
        let state_epoch = c_try!(require_ref(state_epoch, FN_NAME, "state_epoch"));
        let selection_epoch = c_try!(require_ref(selection_epoch, FN_NAME, "selection_epoch"));
        *out = sidereon_core::positioning::EphemerisSource::ephemeris_variance_at_epoch_query(
            broadcast.inner.as_ref(),
            satellite,
            &state_epoch.inner,
            &selection_epoch.inner,
        );
        SidereonStatus::Ok
    })
}

/// Query the time scale this broadcast ephemeris source is queried in
/// (`EphemerisSource::query_time_scale`), writing a `SidereonTimeScale` code
/// when present.
///
/// Safety: broadcast must be live; output pointers must be non-null and disjoint.
#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_query_time_scale(
    broadcast: *const SidereonBroadcastEphemeris,
    out_has_time_scale: *mut bool,
    out_time_scale: *mut u32,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_broadcast_query_time_scale";
    clear_outputs!([out_has_time_scale, out_time_scale], [broadcast]);
    write_optional_time_scale_result(FN_NAME, out_has_time_scale, out_time_scale, || {
        let broadcast = require_ref(broadcast, FN_NAME, "broadcast")?;
        Ok(sidereon_core::positioning::EphemerisSource::query_time_scale(broadcast.inner.as_ref()))
    })
}

/// Query the receive time scale RINEX SPP assembly uses with this broadcast
/// source (`RinexSppAssemblySource::rinex_spp_receive_time_scale`), writing a
/// `SidereonTimeScale` code when present.
///
/// Safety: broadcast must be live; output pointers must be non-null and disjoint.
#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_rinex_spp_receive_time_scale(
    broadcast: *const SidereonBroadcastEphemeris,
    out_has_time_scale: *mut bool,
    out_time_scale: *mut u32,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_broadcast_rinex_spp_receive_time_scale";
    clear_outputs!([out_has_time_scale, out_time_scale], [broadcast]);
    write_optional_time_scale_result(FN_NAME, out_has_time_scale, out_time_scale, || {
        let broadcast = require_ref(broadcast, FN_NAME, "broadcast")?;
        Ok(
            sidereon_core::positioning::RinexSppAssemblySource::rinex_spp_receive_time_scale(
                broadcast.inner.as_ref(),
            ),
        )
    })
}

/// Evaluate ECEF satellite velocity in m/s at a split transmission epoch for
/// the broadcast record selected at `selection_j2000_s`
/// (`ObservableEphemerisSource::velocity_selected_at_epoch_query`).
///
/// Safety: broadcast and epoch must be live; sat_id must be a NUL-terminated
/// satellite token; out_velocity_ecef_m_s must point to 3 writable doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_velocity_selected_at_epoch_query(
    broadcast: *const SidereonBroadcastEphemeris,
    sat_id: *const c_char,
    epoch: *const SidereonExactEpochQuery,
    selection_j2000_s: f64,
    out_velocity_ecef_m_s: *mut f64,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_broadcast_velocity_selected_at_epoch_query";
    clear_outputs!(
        [out_velocity_ecef_m_s => 3],
        [broadcast, epoch],
        [crate::text_ranges(crate::MAX_SATELLITE_TOKEN_BYTES, [sat_id])]
    );
    crate::engine_error::observables_error_operation_boundary(
        FN_NAME,
        SidereonStatus::Panic,
        || {
            let broadcast = c_try!(require_ref(broadcast, FN_NAME, "broadcast"));
            c_try!(velocity_selected_at_epoch_query_common(
                FN_NAME,
                broadcast.inner.as_ref(),
                sat_id,
                epoch,
                selection_j2000_s,
                out_velocity_ecef_m_s,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Evaluate broadcast ECEF satellite velocity in m/s at a split transmission
/// epoch for the record selected at `selection_epoch` and, when `has_iode` is
/// true, by GPS IODE (`IssueAwareBroadcast::record_velocity_at_epoch_query`).
///
/// Safety: broadcast, epoch and selection_epoch must be live; sat_id must be a
/// NUL-terminated satellite token; out_velocity_ecef_m_s must point to 3
/// writable doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_record_velocity_at_epoch_queries(
    broadcast: *const SidereonBroadcastEphemeris,
    sat_id: *const c_char,
    has_iode: bool,
    iode: u8,
    epoch: *const SidereonExactEpochQuery,
    selection_epoch: *const SidereonExactEpochQuery,
    out_velocity_ecef_m_s: *mut f64,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_broadcast_record_velocity_at_epoch_queries";
    crate::engine_error::observables_error_operation_boundary(
        FN_NAME,
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out_f64_array::<3>(
                out_velocity_ecef_m_s,
                FN_NAME,
                "out_velocity_ecef_m_s"
            ));
            out.write([0.0; 3]);
            let broadcast = c_try!(require_ref(broadcast, FN_NAME, "broadcast"));
            let satellite = c_try!(parse_satellite_token(FN_NAME, sat_id));
            let epoch = c_try!(require_ref(epoch, FN_NAME, "epoch"));
            let selection_epoch = c_try!(require_ref(selection_epoch, FN_NAME, "selection_epoch"));
            let velocity = c_try!(
                sidereon_core::sbas::IssueAwareBroadcast::record_velocity_at_epoch_query(
                    broadcast.inner.as_ref(),
                    satellite,
                    has_iode.then_some(iode),
                    &epoch.inner,
                    &selection_epoch.inner,
                )
                .map_err(|err| map_observables_error(FN_NAME, err))
            );
            out.write(velocity);
            SidereonStatus::Ok
        },
    )
}

/// Parse a RINEX navigation file into a broadcast ephemeris source, keeping the
/// records usable for single-frequency positioning (the engine's default
/// usability policy). On success writes a newly owned handle to *out_broadcast.
/// Release it with sidereon_broadcast_ephemeris_free.
///
/// Safety: data must point to len readable bytes; out_broadcast must point to
/// storage for a SidereonBroadcastEphemeris*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_ephemeris_parse_nav(
    data: *const u8,
    len: usize,
    out_broadcast: *mut *mut SidereonBroadcastEphemeris,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_broadcast_ephemeris_parse_nav",
        SidereonStatus::Panic,
        || {
            let out_broadcast = c_try!(require_out(
                out_broadcast,
                "sidereon_broadcast_ephemeris_parse_nav",
                "out_broadcast"
            ));
            *out_broadcast = ptr::null_mut();
            let bytes = c_try!(require_slice(
                data,
                len,
                "sidereon_broadcast_ephemeris_parse_nav",
                "data"
            ));
            let text = match str::from_utf8(bytes) {
                Ok(text) => text,
                Err(_) => {
                    set_last_error(
                        "sidereon_broadcast_ephemeris_parse_nav: data is not valid UTF-8"
                            .to_string(),
                    );
                    return SidereonStatus::InvalidToken;
                }
            };
            let inner = match BroadcastEphemeris::from_nav(text) {
                Ok(inner) => inner,
                Err(err) => {
                    set_last_error(format!("sidereon_broadcast_ephemeris_parse_nav: {err}"));
                    return SidereonStatus::InvalidArgument;
                }
            };
            let leap_seconds = match sidereon_core::rinex::nav::parse_leap_seconds(text) {
                Ok(value) => value,
                Err(err) => {
                    set_last_error(format!("sidereon_broadcast_ephemeris_parse_nav: {err}"));
                    return SidereonStatus::InvalidArgument;
                }
            };
            write_boxed_handle(
                out_broadcast,
                SidereonBroadcastEphemeris {
                    inner: Arc::new(inner),
                    nav_text: text.into(),
                    extra_modern: Vec::new(),
                    from_modern_only: false,
                    leap_seconds,
                    beidou_signals: (BeidouSppSignal::B1i, BeidouSppSignal::B3i),
                },
            );
            SidereonStatus::Ok
        },
    )
}

/// Read and parse a RINEX navigation file from a UTF-8 filesystem path into a
/// broadcast ephemeris source. On success writes a newly owned handle to
/// *out_broadcast. Release it with sidereon_broadcast_ephemeris_free. Reads the
/// file once as bytes, validates UTF-8 once, then delegates to
/// sidereon::parse_rinex_nav and sidereon_core::rinex::nav::parse_leap_seconds
/// using that same text.
///
/// Safety: path must be a non-empty UTF-8 C string; out_broadcast must point to
/// storage for a SidereonBroadcastEphemeris*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_ephemeris_load_nav(
    path: *const c_char,
    out_broadcast: *mut *mut SidereonBroadcastEphemeris,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_broadcast_ephemeris_load_nav",
        SidereonStatus::Panic,
        || {
            let out_broadcast = c_try!(require_out(
                out_broadcast,
                "sidereon_broadcast_ephemeris_load_nav",
                "out_broadcast"
            ));
            *out_broadcast = ptr::null_mut();
            let path = c_try!(parse_c_string(
                "sidereon_broadcast_ephemeris_load_nav",
                "path",
                path
            ));
            let source = match std::fs::read(&path) {
                Ok(source) => source,
                Err(err) => {
                    set_last_error(format!("sidereon_broadcast_ephemeris_load_nav: {err}"));
                    return SidereonStatus::InvalidArgument;
                }
            };
            let source = match str::from_utf8(&source) {
                Ok(source) => source,
                Err(_) => {
                    set_last_error(
                        "sidereon_broadcast_ephemeris_load_nav: source is not valid UTF-8"
                            .to_string(),
                    );
                    return SidereonStatus::InvalidToken;
                }
            };
            let inner = match sidereon::parse_rinex_nav(source) {
                Ok(inner) => inner,
                Err(err) => {
                    set_last_error(format!("sidereon_broadcast_ephemeris_load_nav: {err}"));
                    return SidereonStatus::InvalidArgument;
                }
            };
            let leap_seconds = match sidereon_core::rinex::nav::parse_leap_seconds(source) {
                Ok(value) => value,
                Err(err) => {
                    set_last_error(format!("sidereon_broadcast_ephemeris_load_nav: {err}"));
                    return SidereonStatus::InvalidArgument;
                }
            };
            write_boxed_handle(
                out_broadcast,
                SidereonBroadcastEphemeris {
                    inner: Arc::new(inner),
                    nav_text: source.into(),
                    extra_modern: Vec::new(),
                    from_modern_only: false,
                    leap_seconds,
                    beidou_signals: (BeidouSppSignal::B1i, BeidouSppSignal::B3i),
                },
            );
            SidereonStatus::Ok
        },
    )
}

/// Release a broadcast ephemeris handle from
/// sidereon_broadcast_ephemeris_parse_nav. Passing NULL is a no-op.
///
/// Safety: broadcast must be NULL or a live handle from
/// sidereon_broadcast_ephemeris_parse_nav that has not already been freed.
#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_ephemeris_free(
    broadcast: *mut SidereonBroadcastEphemeris,
) {
    ffi_boundary("sidereon_broadcast_ephemeris_free", (), || {
        free_boxed(broadcast);
    });
}

/// Predict one satellite's observables from a loaded broadcast (navigation
/// message) source. Delegates to sidereon_core::observables::predict. options
/// may be NULL for the engine defaults.
///
/// Safety: broadcast must be a live handle from
/// sidereon_broadcast_ephemeris_parse_nav; sat_id must be a null-terminated
/// token; receiver_ecef_m must point to three readable doubles; options must be
/// NULL or point to a SidereonObservablesOptions; out must point to a
/// SidereonPredictedObservables.
#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_observables(
    broadcast: *const SidereonBroadcastEphemeris,
    sat_id: *const c_char,
    receiver_ecef_m: *const f64,
    t_rx_j2000_s: f64,
    options: *const SidereonObservablesOptions,
    out: *mut SidereonPredictedObservables,
) -> SidereonStatus {
    clear_outputs!(
        [out],
        [broadcast, receiver_ecef_m => 3, options],
        [crate::text_ranges(crate::MAX_SATELLITE_TOKEN_BYTES, [sat_id])]
    );
    crate::engine_error::observables_error_operation_boundary(
        "sidereon_broadcast_observables",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(out, "sidereon_broadcast_observables", "out"));
            let broadcast = c_try!(require_ref(
                broadcast,
                "sidereon_broadcast_observables",
                "broadcast"
            ));
            let satellite = c_try!(parse_satellite_token(
                "sidereon_broadcast_observables",
                sat_id
            ));
            let receiver = c_try!(require_slice(
                receiver_ecef_m,
                3,
                "sidereon_broadcast_observables",
                "receiver_ecef_m"
            ));
            let receiver_ecef_m = [receiver[0], receiver[1], receiver[2]];
            let opts = c_try!(predict_options_from_c(
                "sidereon_broadcast_observables",
                options
            ));
            let obs = match observables_predict(
                broadcast.inner.as_ref(),
                satellite,
                receiver_ecef_m,
                t_rx_j2000_s,
                opts,
            ) {
                Ok(obs) => obs,
                Err(err) => return map_observables_error("sidereon_broadcast_observables", err),
            };
            *out = predicted_observables_to_c(&obs);
            SidereonStatus::Ok
        },
    )
}

// --- Broadcast orbit/clock evaluation (sidereon_core::ephemeris / observables) -

/// Solve Kepler's equation for the eccentric anomaly (radians). Writes the
/// converged value to *out_eccentric_anomaly_rad and the iteration count to
/// *out_iterations. Delegates to sidereon_core::ephemeris::eccentric_anomaly.
///
/// Safety: out_eccentric_anomaly_rad points to a double; out_iterations points to
/// a size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_eccentric_anomaly(
    mean_anomaly_rad: f64,
    eccentricity: f64,
    out_eccentric_anomaly_rad: *mut f64,
    out_iterations: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_eccentric_anomaly_rad, out_iterations], []);
    ffi_boundary(
        "sidereon_broadcast_eccentric_anomaly",
        SidereonStatus::Panic,
        || {
            if !out_eccentric_anomaly_rad.is_null() && !out_iterations.is_null() {
                let outputs = [
                    Some((
                        c_try!(checked_output_range(
                            "sidereon_broadcast_eccentric_anomaly",
                            out_eccentric_anomaly_rad,
                            1,
                            "out_eccentric_anomaly_rad",
                        )),
                        "out_eccentric_anomaly_rad",
                    )),
                    Some((
                        c_try!(checked_output_range(
                            "sidereon_broadcast_eccentric_anomaly",
                            out_iterations,
                            1,
                            "out_iterations",
                        )),
                        "out_iterations",
                    )),
                ];
                c_try!(reject_overlapping_optional_outputs(
                    "sidereon_broadcast_eccentric_anomaly",
                    &outputs
                ));
            }
            let out_value = c_try!(require_out(
                out_eccentric_anomaly_rad,
                "sidereon_broadcast_eccentric_anomaly",
                "out_eccentric_anomaly_rad"
            ));
            *out_value = 0.0;
            let out_iterations = c_try!(require_out(
                out_iterations,
                "sidereon_broadcast_eccentric_anomaly",
                "out_iterations"
            ));
            *out_iterations = 0;
            match sidereon_core::ephemeris::eccentric_anomaly(mean_anomaly_rad, eccentricity) {
                Ok(ea) => {
                    *out_value = ea.value;
                    *out_iterations = ea.iterations;
                    SidereonStatus::Ok
                }
                Err(err) => {
                    set_last_error(format!("sidereon_broadcast_eccentric_anomaly: {err}"));
                    SidereonStatus::InvalidArgument
                }
            }
        },
    )
}

/// Evaluate a broadcast ephemeris at a J2000 second for one satellite, writing
/// the ECEF position (meters) and, when present, the satellite clock offset
/// (seconds). Delegates to the engine ObservableEphemerisSource implementation on
/// the broadcast store
/// (sidereon_core::observables::ObservableEphemerisSource::observable_state_at_j2000_s).
///
/// Safety: eph is a live broadcast handle; satellite_id is a null-terminated
/// token; out_position_ecef_m points to 3 doubles; out_clock_s points to a
/// double; out_has_clock points to a bool.
#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_observable_state(
    eph: *const SidereonBroadcastEphemeris,
    satellite_id: *const c_char,
    t_j2000_s: f64,
    out_position_ecef_m: *mut f64,
    out_clock_s: *mut f64,
    out_has_clock: *mut bool,
) -> SidereonStatus {
    clear_outputs!(
        [out_position_ecef_m => 3, out_clock_s, out_has_clock],
        [eph],
        [crate::text_ranges(crate::MAX_SATELLITE_TOKEN_BYTES, [satellite_id])]
    );
    crate::engine_error::observables_error_operation_boundary(
        "sidereon_broadcast_observable_state",
        SidereonStatus::Panic,
        || {
            let eph = c_try!(require_ref(
                eph,
                "sidereon_broadcast_observable_state",
                "eph"
            ));
            observable_state_common(
                "sidereon_broadcast_observable_state",
                eph.inner.as_ref(),
                satellite_id,
                t_j2000_s,
                out_position_ecef_m,
                out_clock_s,
                out_has_clock,
            )
        },
    )
}

// --- Broadcast-vs-precise comparison (sidereon_core::broadcast_comparison) ----

/// One comparison epoch, mirroring
/// sidereon_core::broadcast_comparison::EpochInputs. The precise/plus/minus
/// fields are split Julian dates (whole + fraction) at which the precise SP3 is
/// evaluated for the central, look-ahead, and look-back samples.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonCompareEpoch {
    /// Broadcast evaluation epoch in J2000 seconds.
    pub broadcast_t_j2000_s: f64,
    /// Central precise epoch, whole Julian day.
    pub precise_jd_whole: f64,
    /// Central precise epoch, Julian-day fraction.
    pub precise_jd_fraction: f64,
    /// Look-ahead precise epoch, whole Julian day.
    pub precise_plus_jd_whole: f64,
    /// Look-ahead precise epoch, Julian-day fraction.
    pub precise_plus_jd_fraction: f64,
    /// Look-back precise epoch, whole Julian day.
    pub precise_minus_jd_whole: f64,
    /// Look-back precise epoch, Julian-day fraction.
    pub precise_minus_jd_fraction: f64,
}

/// SISRE comparison statistics, mirroring
/// sidereon_core::broadcast_comparison::CompareStats. Each optional metric is NaN
/// when undefined for the sample.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonCompareStats {
    /// Number of compared samples.
    pub count: usize,
    /// 3D orbit error RMS, meters (NaN if undefined).
    pub orbit_3d_rms_m: f64,
    /// 3D orbit error max, meters.
    pub orbit_3d_max_m: f64,
    /// Radial error RMS, meters.
    pub radial_rms_m: f64,
    /// Radial error max, meters.
    pub radial_max_m: f64,
    /// Along-track error RMS, meters.
    pub along_rms_m: f64,
    /// Along-track error max, meters.
    pub along_max_m: f64,
    /// Cross-track error RMS, meters.
    pub cross_rms_m: f64,
    /// Cross-track error max, meters.
    pub cross_max_m: f64,
    /// Clock error RMS, meters.
    pub clock_rms_m: f64,
    /// Clock error max, meters.
    pub clock_max_m: f64,
    /// Datum-removed clock error RMS, meters.
    pub clock_datum_removed_rms_m: f64,
    /// Datum-removed clock error max, meters.
    pub clock_datum_removed_max_m: f64,
}

/// A broadcast-vs-precise comparison report. Opaque to C. Create with
/// sidereon_broadcast_comparison_compare; release with
/// sidereon_broadcast_comparison_free.
pub struct SidereonBroadcastComparison {
    pub(crate) inner: sidereon_core::broadcast_comparison::CompareReport,
}

/// A caller's split Julian date in the header time scale of the SP3 product.
/// The accepted range of the two parts stays that of `JulianDateSplit::new`; a
/// pair that stores a `:60` label is kept, any other is normalized.
fn precise_split_from_c(
    fn_name: &str,
    product: &sidereon_core::ephemeris::Sp3,
    jd_whole: f64,
    fraction: f64,
) -> Result<JulianDateSplit, SidereonStatus> {
    use sidereon_core::astro::time as core_time;
    let stored = JulianDateSplit::new(jd_whole, fraction).map_err(|err| {
        let legacy_message = format!("{fn_name}: {err}");
        crate::engine_error::time_model_error(fn_name, err, legacy_message)
    })?;
    let scale = product.header.time_scale;
    let instant =
        core_time::instant_from_julian_date_split(scale, jd_whole, fraction).map_err(|err| {
            let message = format!("{fn_name}: {err}");
            crate::engine_error::time_conversion_error(fn_name, err, message)
        })?;
    Ok(instant.julian_date().unwrap_or(stored))
}

/// Compare a broadcast ephemeris against a precise SP3 product over a set of
/// satellites and epochs. On success writes a newly owned report handle.
/// Delegates to sidereon_core::broadcast_comparison::compare.
///
/// Safety: broadcast and precise are live handles; satellites points to
/// satellite_count null-terminated tokens; epochs points to epoch_count
/// SidereonCompareEpoch; out_report points to a SidereonBroadcastComparison*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_comparison_compare(
    broadcast: *const SidereonBroadcastEphemeris,
    precise: *const SidereonSp3,
    satellites: *const *const c_char,
    satellite_count: usize,
    epochs: *const SidereonCompareEpoch,
    epoch_count: usize,
    velocity_half_s: f64,
    out_report: *mut *mut SidereonBroadcastComparison,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_broadcast_comparison_compare",
        SidereonStatus::Panic,
        || {
            let fn_name = "sidereon_broadcast_comparison_compare";
            let out_report = c_try!(require_out(out_report, fn_name, "out_report"));
            *out_report = ptr::null_mut();
            let broadcast = c_try!(require_ref(broadcast, fn_name, "broadcast"));
            let precise = c_try!(require_ref(precise, fn_name, "precise"));
            let sat_ptrs = c_try!(require_slice(
                satellites,
                satellite_count,
                fn_name,
                "satellites"
            ));
            let mut sats = Vec::with_capacity(satellite_count);
            for ptr in sat_ptrs {
                sats.push(c_try!(parse_satellite_token(fn_name, *ptr)));
            }
            let epoch_rows = c_try!(require_slice(epochs, epoch_count, fn_name, "epochs"));
            let mut epochs_vec = Vec::with_capacity(epoch_count);
            let product = &precise.inner;
            for e in epoch_rows {
                let precise = c_try!(precise_split_from_c(
                    fn_name,
                    product,
                    e.precise_jd_whole,
                    e.precise_jd_fraction
                ));
                let precise_plus = c_try!(precise_split_from_c(
                    fn_name,
                    product,
                    e.precise_plus_jd_whole,
                    e.precise_plus_jd_fraction
                ));
                let precise_minus = c_try!(precise_split_from_c(
                    fn_name,
                    product,
                    e.precise_minus_jd_whole,
                    e.precise_minus_jd_fraction
                ));
                epochs_vec.push(sidereon_core::broadcast_comparison::EpochInputs {
                    broadcast_t_j2000_s: e.broadcast_t_j2000_s,
                    precise,
                    precise_plus,
                    precise_minus,
                });
            }
            match sidereon_core::broadcast_comparison::compare(
                broadcast.inner.as_ref(),
                &precise.inner,
                &sats,
                &epochs_vec,
                velocity_half_s,
            ) {
                Ok(report) => {
                    write_boxed_handle(out_report, SidereonBroadcastComparison { inner: report });
                    SidereonStatus::Ok
                }
                Err(err) => {
                    set_last_error(format!("{fn_name}: {err}"));
                    SidereonStatus::InvalidArgument
                }
            }
        },
    )
}

/// Write the overall (all-satellite) comparison statistics to *out_stats.
///
/// Safety: report is a live handle; out_stats points to a SidereonCompareStats.
#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_comparison_overall(
    report: *const SidereonBroadcastComparison,
    out_stats: *mut SidereonCompareStats,
) -> SidereonStatus {
    clear_outputs!([out_stats], [report]);
    ffi_boundary(
        "sidereon_broadcast_comparison_overall",
        SidereonStatus::Panic,
        || {
            let out_stats = c_try!(require_out(
                out_stats,
                "sidereon_broadcast_comparison_overall",
                "out_stats"
            ));
            let report = c_try!(require_ref(
                report,
                "sidereon_broadcast_comparison_overall",
                "report"
            ));
            *out_stats = compare_stats_to_c(&report.inner.overall);
            SidereonStatus::Ok
        },
    )
}

/// Write the number of per-satellite comparison rows to *out_count.
///
/// Safety: report is a live handle; out_count points to a size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_comparison_satellite_count(
    report: *const SidereonBroadcastComparison,
    out_count: *mut usize,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_broadcast_comparison_satellite_count",
        SidereonStatus::Panic,
        || {
            let out_count = c_try!(require_out(
                out_count,
                "sidereon_broadcast_comparison_satellite_count",
                "out_count"
            ));
            *out_count = 0;
            let report = c_try!(require_ref(
                report,
                "sidereon_broadcast_comparison_satellite_count",
                "report"
            ));
            *out_count = report.inner.per_satellite.len();
            SidereonStatus::Ok
        },
    )
}

/// Read one per-satellite comparison row: its token (null-terminated) into
/// out_sat_id and its statistics into out_stats.
///
/// Safety: report is a live handle; out_sat_id points to sat_id_len bytes;
/// out_stats points to a SidereonCompareStats.
#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_comparison_satellite(
    report: *const SidereonBroadcastComparison,
    index: usize,
    out_sat_id: *mut c_char,
    sat_id_len: usize,
    out_stats: *mut SidereonCompareStats,
) -> SidereonStatus {
    clear_outputs!([out_stats; out_sat_id => sat_id_len], [report]);
    ffi_boundary(
        "sidereon_broadcast_comparison_satellite",
        SidereonStatus::Panic,
        || {
            let fn_name = "sidereon_broadcast_comparison_satellite";
            let out_stats = c_try!(require_out(out_stats, fn_name, "out_stats"));
            let report = c_try!(require_ref(report, fn_name, "report"));
            let (sat, stats) = match report.inner.per_satellite.get(index) {
                Some(row) => row,
                None => {
                    set_last_error(format!("{fn_name}: index out of range"));
                    return SidereonStatus::InvalidArgument;
                }
            };
            c_try!(write_c_token(
                fn_name,
                out_sat_id,
                sat_id_len,
                &sat.to_string()
            ));
            *out_stats = compare_stats_to_c(stats);
            SidereonStatus::Ok
        },
    )
}

/// Release a broadcast-comparison report handle. Passing NULL is a no-op.
///
/// Safety: report must be a handle from sidereon_broadcast_comparison_compare or
/// NULL.
#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_comparison_free(
    report: *mut SidereonBroadcastComparison,
) {
    free_boxed(report);
}

// ============================================================================
// Round 2 capability-parity additions: harder-to-marshal core capabilities.
// Each function below is a thin extern-C wrapper: it normalizes C input,
// marshals it into the cited sidereon-core type, calls the reference function,
// and copies the result back. No modeling logic lives here.

/// Evaluate the broadcast ECEF orbit at a seconds-of-week from Keplerian
/// elements. Delegates to
/// sidereon_core::ephemeris::satellite_position_ecef.
///
/// Safety: elements points to a SidereonKeplerianElements; consts to a
/// SidereonConstellationConstants; out to a SidereonOrbitState.
#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_satellite_position_ecef(
    elements: *const SidereonKeplerianElements,
    consts: *const SidereonConstellationConstants,
    t_sow_s: f64,
    is_geo: bool,
    out: *mut SidereonOrbitState,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_broadcast_satellite_position_ecef",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out,
                "sidereon_broadcast_satellite_position_ecef",
                "out"
            ));
            *out = SidereonOrbitState::ZERO;
            let elements = c_try!(require_ref(
                elements,
                "sidereon_broadcast_satellite_position_ecef",
                "elements"
            ))
            .to_core();
            let consts = c_try!(require_ref(
                consts,
                "sidereon_broadcast_satellite_position_ecef",
                "consts"
            ))
            .to_core();
            match sidereon_core::ephemeris::satellite_position_ecef(
                &elements, &consts, t_sow_s, is_geo,
            ) {
                Ok(o) => {
                    *out = SidereonOrbitState::from_core(&o);
                    SidereonStatus::Ok
                }
                Err(err) => extra_invalid_arg("sidereon_broadcast_satellite_position_ecef", err),
            }
        },
    )
}

/// Evaluate the broadcast satellite-clock offset at a seconds-of-week.
/// Delegates to sidereon_core::ephemeris::satellite_clock_offset_s.
///
/// Safety: clock points to a SidereonClockPolynomial; consts to a
/// SidereonConstellationConstants; elements to a SidereonKeplerianElements; out
/// to a SidereonClockOffset.
#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_satellite_clock_offset_s(
    clock: *const SidereonClockPolynomial,
    consts: *const SidereonConstellationConstants,
    elements: *const SidereonKeplerianElements,
    sin_e: f64,
    t_sow_s: f64,
    tgd_s: f64,
    out: *mut SidereonClockOffset,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_broadcast_satellite_clock_offset_s",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out,
                "sidereon_broadcast_satellite_clock_offset_s",
                "out"
            ));
            *out = SidereonClockOffset::ZERO;
            let clock = c_try!(require_ref(
                clock,
                "sidereon_broadcast_satellite_clock_offset_s",
                "clock"
            ))
            .to_core();
            let consts = c_try!(require_ref(
                consts,
                "sidereon_broadcast_satellite_clock_offset_s",
                "consts"
            ))
            .to_core();
            let elements = c_try!(require_ref(
                elements,
                "sidereon_broadcast_satellite_clock_offset_s",
                "elements"
            ))
            .to_core();
            match sidereon_core::ephemeris::satellite_clock_offset_s(
                &clock, &consts, &elements, sin_e, t_sow_s, tgd_s,
            ) {
                Ok(c) => {
                    *out = SidereonClockOffset::from_core(&c);
                    SidereonStatus::Ok
                }
                Err(err) => extra_invalid_arg("sidereon_broadcast_satellite_clock_offset_s", err),
            }
        },
    )
}

/// Evaluate the broadcast orbit and clock at the same instant. Delegates to
/// sidereon_core::ephemeris::satellite_state.
///
/// Safety: elements/clock/consts point to their respective structs; out to a
/// SidereonSatelliteState.
#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_satellite_state(
    elements: *const SidereonKeplerianElements,
    clock: *const SidereonClockPolynomial,
    consts: *const SidereonConstellationConstants,
    t_sow_s: f64,
    tgd_s: f64,
    is_geo: bool,
    out: *mut SidereonSatelliteState,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_broadcast_satellite_state",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out,
                "sidereon_broadcast_satellite_state",
                "out"
            ));
            *out = SidereonSatelliteState {
                orbit: SidereonOrbitState::ZERO,
                clock: SidereonClockOffset::ZERO,
            };
            let elements = c_try!(require_ref(
                elements,
                "sidereon_broadcast_satellite_state",
                "elements"
            ))
            .to_core();
            let clock = c_try!(require_ref(
                clock,
                "sidereon_broadcast_satellite_state",
                "clock"
            ))
            .to_core();
            let consts = c_try!(require_ref(
                consts,
                "sidereon_broadcast_satellite_state",
                "consts"
            ))
            .to_core();
            match sidereon_core::ephemeris::satellite_state(
                &elements, &clock, &consts, t_sow_s, tgd_s, is_geo,
            ) {
                Ok(s) => {
                    *out = SidereonSatelliteState::from_core(&s);
                    SidereonStatus::Ok
                }
                Err(err) => extra_invalid_arg("sidereon_broadcast_satellite_state", err),
            }
        },
    )
}

// --- GPS LNAV navigation message (sidereon_core::navigation::lnav) ------------

/// GPS LNAV clock and ephemeris parameters in engineering units, mirroring
/// sidereon_core::navigation::lnav::LnavParams. Integer-typed IS-GPS-200 fields
/// are int64_t; scaled fields are double. The codec is exact-power-of-two
/// arithmetic, so a given parameter set encodes to one exact bit pattern.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonLnavParams {
    /// GPS week number (10-bit).
    pub week_number: i64,
    /// L2 code flag.
    pub l2_code: i64,
    /// L2 P data flag (encode-only; not recovered by decode).
    pub l2_p_data_flag: i64,
    /// User range accuracy index.
    pub ura_index: i64,
    /// SV health.
    pub sv_health: i64,
    /// Issue of data, clock.
    pub iodc: i64,
    /// Group delay differential T_GD, seconds.
    pub tgd: f64,
    /// Clock data reference time t_oc, seconds.
    pub toc: i64,
    /// Clock bias a_f0, seconds.
    pub af0: f64,
    /// Clock drift a_f1, seconds/second.
    pub af1: f64,
    /// Clock drift rate a_f2, seconds/second^2.
    pub af2: f64,
    /// Issue of data, ephemeris.
    pub iode: i64,
    /// Orbit radius sine correction C_rs, meters.
    pub crs: f64,
    /// Mean motion difference delta_n, semicircles/second.
    pub delta_n: f64,
    /// Mean anomaly M_0, semicircles.
    pub m0: f64,
    /// Latitude cosine correction C_uc, radians.
    pub cuc: f64,
    /// Eccentricity (dimensionless).
    pub eccentricity: f64,
    /// Latitude sine correction C_us, radians.
    pub cus: f64,
    /// Square root of semi-major axis, sqrt(meters).
    pub sqrt_a: f64,
    /// Ephemeris reference time t_oe, seconds.
    pub toe: i64,
    /// Fit interval flag.
    pub fit_interval_flag: i64,
    /// Age of data offset, seconds.
    pub aodo: i64,
    /// Inclination cosine correction C_ic, radians.
    pub cic: f64,
    /// Longitude of ascending node Omega_0, semicircles.
    pub omega0: f64,
    /// Inclination sine correction C_is, radians.
    pub cis: f64,
    /// Inclination angle i_0, semicircles.
    pub i0: f64,
    /// Orbit radius cosine correction C_rc, meters.
    pub crc: f64,
    /// Argument of perigee omega, semicircles.
    pub omega: f64,
    /// Rate of right ascension Omega_dot, semicircles/second.
    pub omega_dot: f64,
    /// Rate of inclination IDOT, semicircles/second.
    pub idot: f64,
}

/// LNAV TLM/HOW options accompanying an encode, mirroring
/// sidereon_core::navigation::lnav::LnavOptions. All fields are integer-typed.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonLnavOptions {
    /// Time of week count (17-bit).
    pub tow: i64,
    /// Alert flag.
    pub alert: i64,
    /// Anti-spoof flag.
    pub anti_spoof: i64,
    /// Integrity status flag.
    pub integrity: i64,
    /// TLM message (14-bit).
    pub tlm_message: i64,
}

/// Decoded LNAV clock and ephemeris parameters, mirroring
/// sidereon_core::navigation::lnav::LnavDecoded. Integer fields are recovered
/// exactly; scaled fields are the transmitted integer times the IS-GPS-200 LSB.
/// (l2_p_data_flag is an encode-only field and is not recovered.)
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonLnavDecoded {
    /// GPS week number.
    pub week_number: i64,
    /// L2 code flag.
    pub l2_code: i64,
    /// User range accuracy index.
    pub ura_index: i64,
    /// SV health.
    pub sv_health: i64,
    /// Issue of data, clock.
    pub iodc: i64,
    /// Group delay differential T_GD, seconds.
    pub tgd: f64,
    /// Clock data reference time t_oc, seconds.
    pub toc: i64,
    /// Clock bias a_f0, seconds.
    pub af0: f64,
    /// Clock drift a_f1, seconds/second.
    pub af1: f64,
    /// Clock drift rate a_f2, seconds/second^2.
    pub af2: f64,
    /// Issue of data, ephemeris.
    pub iode: i64,
    /// Orbit radius sine correction C_rs, meters.
    pub crs: f64,
    /// Mean motion difference delta_n, semicircles/second.
    pub delta_n: f64,
    /// Mean anomaly M_0, semicircles.
    pub m0: f64,
    /// Latitude cosine correction C_uc, radians.
    pub cuc: f64,
    /// Eccentricity (dimensionless).
    pub eccentricity: f64,
    /// Latitude sine correction C_us, radians.
    pub cus: f64,
    /// Square root of semi-major axis, sqrt(meters).
    pub sqrt_a: f64,
    /// Ephemeris reference time t_oe, seconds.
    pub toe: i64,
    /// Fit interval flag.
    pub fit_interval_flag: i64,
    /// Age of data offset, seconds.
    pub aodo: i64,
    /// Inclination cosine correction C_ic, radians.
    pub cic: f64,
    /// Longitude of ascending node Omega_0, semicircles.
    pub omega0: f64,
    /// Inclination sine correction C_is, radians.
    pub cis: f64,
    /// Inclination angle i_0, semicircles.
    pub i0: f64,
    /// Orbit radius cosine correction C_rc, meters.
    pub crc: f64,
    /// Argument of perigee omega, semicircles.
    pub omega: f64,
    /// Rate of right ascension Omega_dot, semicircles/second.
    pub omega_dot: f64,
    /// Rate of inclination IDOT, semicircles/second.
    pub idot: f64,
}

/// Bit length of a single LNAV subframe (IS-GPS-200 Section 20.3.2). Each encode
/// output buffer and each decode input must hold exactly this many bytes (one
/// 0/1 bit per byte, most significant first).
pub const SIDEREON_LNAV_SUBFRAME_LENGTH: usize = 300;

// Pin the exported constant to the core definition: a divergence is a build error.

/// Extract the 17-bit time-of-week count from a 30-bit HOW word or a 300-bit
/// LNAV subframe. Delegates to `sidereon_core::navigation::lnav::tow` and
/// rejects every other input length through the normal status path.
///
/// Safety: bits points to exactly `bits_len` readable bytes; out_tow points to
/// a uint64_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_lnav_tow(
    bits: *const u8,
    bits_len: usize,
    out_tow: *mut u64,
) -> SidereonStatus {
    ffi_boundary("sidereon_lnav_tow", SidereonStatus::Panic, || {
        let bits_result =
            require_slice(bits, bits_len, "sidereon_lnav_tow", "bits").map(|bits| bits.to_vec());
        let out_tow = c_try!(require_out(out_tow, "sidereon_lnav_tow", "out_tow"));
        *out_tow = 0;
        let bits = c_try!(bits_result);
        match sidereon_core::navigation::lnav::tow(&bits) {
            Some(value) => {
                *out_tow = value;
                SidereonStatus::Ok
            }
            None => {
                set_last_error(
                    "sidereon_lnav_tow: bits must contain exactly 30 or 300 bytes".to_string(),
                );
                SidereonStatus::InvalidArgument
            }
        }
    })
}

/// Extract the 3-bit subframe identifier from a 30-bit HOW word or a 300-bit
/// LNAV subframe. Delegates to `sidereon_core::navigation::lnav::subframe_id`
/// and rejects every other input length through the normal status path.
///
/// Safety: bits points to exactly `bits_len` readable bytes; out_subframe_id
/// points to a uint64_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_lnav_subframe_id(
    bits: *const u8,
    bits_len: usize,
    out_subframe_id: *mut u64,
) -> SidereonStatus {
    ffi_boundary("sidereon_lnav_subframe_id", SidereonStatus::Panic, || {
        let bits_result = require_slice(bits, bits_len, "sidereon_lnav_subframe_id", "bits")
            .map(|bits| bits.to_vec());
        let out_subframe_id = c_try!(require_out(
            out_subframe_id,
            "sidereon_lnav_subframe_id",
            "out_subframe_id"
        ));
        *out_subframe_id = 0;
        let bits = c_try!(bits_result);
        match sidereon_core::navigation::lnav::subframe_id(&bits) {
            Some(value) => {
                *out_subframe_id = value;
                SidereonStatus::Ok
            }
            None => {
                set_last_error(
                    "sidereon_lnav_subframe_id: bits must contain exactly 30 or 300 bytes"
                        .to_string(),
                );
                SidereonStatus::InvalidArgument
            }
        }
    })
}

/// Compute the six transmitted parity bytes `[D25..D30]` from 24 source data
/// bits and the previous word's D29/D30 bits. Delegates to
/// `sidereon_core::navigation::lnav::parity` without changing those dependency
/// bits or the bit-byte representation.
///
/// Safety: data24 points to exactly `data24_len` readable bytes; out_parity
/// points to exactly six writable bytes and `parity_len` must be six.
#[no_mangle]
pub unsafe extern "C" fn sidereon_lnav_parity(
    data24: *const u8,
    data24_len: usize,
    d29_prev: u8,
    d30_prev: u8,
    out_parity: *mut u8,
    parity_len: usize,
) -> SidereonStatus {
    clear_outputs!([out_parity => parity_len.min(6)], [data24 => data24_len]);
    ffi_boundary("sidereon_lnav_parity", SidereonStatus::Panic, || {
        if parity_len != 6 {
            set_last_error(format!(
                "sidereon_lnav_parity: parity_len must be 6, got {parity_len}"
            ));
            return SidereonStatus::InvalidArgument;
        }
        c_try!(require_out_array(
            out_parity,
            parity_len,
            "sidereon_lnav_parity",
            "out_parity"
        ));
        let data_result = require_slice(data24, data24_len, "sidereon_lnav_parity", "data24")
            .map(|data| data.to_vec());
        for index in 0..6 {
            out_parity.add(index).write(0);
        }
        let data24 = c_try!(data_result);
        match sidereon_core::navigation::lnav::parity(&data24, d29_prev, d30_prev) {
            Ok(value) => {
                for (index, parity_bit) in value.into_iter().enumerate() {
                    out_parity.add(index).write(parity_bit);
                }
                SidereonStatus::Ok
            }
            Err(err) => {
                set_last_error(format!("sidereon_lnav_parity: {err:?}"));
                SidereonStatus::InvalidArgument
            }
        }
    })
}

/// Verify the six parity bits in one transmitted 30-bit LNAV word. Delegates
/// to `sidereon_core::navigation::lnav::parity_valid`, preserving D29/D30
/// dependency semantics; only the required 30-byte input shape is checked at
/// the ABI boundary.
///
/// Safety: word30 points to exactly `word30_len` readable bytes; out_valid
/// points to a bool.
#[no_mangle]
pub unsafe extern "C" fn sidereon_lnav_parity_valid(
    word30: *const u8,
    word30_len: usize,
    d29_prev: u8,
    d30_prev: u8,
    out_valid: *mut bool,
) -> SidereonStatus {
    ffi_boundary("sidereon_lnav_parity_valid", SidereonStatus::Panic, || {
        let word_result = require_slice(word30, word30_len, "sidereon_lnav_parity_valid", "word30")
            .map(|word| word.to_vec());
        let out_valid = c_try!(require_out(
            out_valid,
            "sidereon_lnav_parity_valid",
            "out_valid"
        ));
        *out_valid = false;
        let word30 = c_try!(word_result);
        if word30_len != sidereon_core::navigation::lnav::WORD_LENGTH {
            set_last_error(format!(
                "sidereon_lnav_parity_valid: word30_len must be {}, got {word30_len}",
                sidereon_core::navigation::lnav::WORD_LENGTH
            ));
            return SidereonStatus::InvalidArgument;
        }
        *out_valid = sidereon_core::navigation::lnav::parity_valid(&word30, d29_prev, d30_prev);
        SidereonStatus::Ok
    })
}

/// Encode GPS LNAV subframes 1-3 from clock and ephemeris parameters. Writes the
/// three 300-bit subframes (one 0/1 bit per byte, most significant first) into
/// out_sf1/out_sf2/out_sf3, each of which must hold subframe_len ==
/// SIDEREON_LNAV_SUBFRAME_LENGTH bytes. Out-of-range parameters report
/// SIDEREON_STATUS_INVALID_ARGUMENT. Delegates to
/// sidereon_core::navigation::lnav::encode.
///
/// Safety: params and opts point to valid structs; out_sf1/out_sf2/out_sf3 each
/// point to subframe_len writable bytes.
#[no_mangle]
pub unsafe extern "C" fn sidereon_lnav_encode(
    params: *const SidereonLnavParams,
    opts: *const SidereonLnavOptions,
    out_sf1: *mut u8,
    out_sf2: *mut u8,
    out_sf3: *mut u8,
    subframe_len: usize,
) -> SidereonStatus {
    clear_outputs!(
        [
            out_sf1 => subframe_len.min(SIDEREON_LNAV_SUBFRAME_LENGTH),
            out_sf2 => subframe_len.min(SIDEREON_LNAV_SUBFRAME_LENGTH),
            out_sf3 => subframe_len.min(SIDEREON_LNAV_SUBFRAME_LENGTH),
        ],
        [params, opts]
    );
    ffi_boundary("sidereon_lnav_encode", SidereonStatus::Panic, || {
        let fn_name = "sidereon_lnav_encode";
        // Copy inputs before any output processing so output buffers may safely
        // overlap either input record.
        let params = *c_try!(require_ref(params, fn_name, "params"));
        let opts = *c_try!(require_ref(opts, fn_name, "opts"));
        if subframe_len < SIDEREON_LNAV_SUBFRAME_LENGTH {
            set_last_error(format!(
                "{fn_name}: subframe_len must be at least {SIDEREON_LNAV_SUBFRAME_LENGTH}"
            ));
            return SidereonStatus::InvalidArgument;
        }
        let range1 = c_try!(checked_output_range(
            fn_name,
            out_sf1,
            SIDEREON_LNAV_SUBFRAME_LENGTH,
            "out_sf1",
        ));
        let range2 = c_try!(checked_output_range(
            fn_name,
            out_sf2,
            SIDEREON_LNAV_SUBFRAME_LENGTH,
            "out_sf2",
        ));
        let range3 = c_try!(checked_output_range(
            fn_name,
            out_sf3,
            SIDEREON_LNAV_SUBFRAME_LENGTH,
            "out_sf3",
        ));
        c_try!(reject_overlapping_outputs(
            fn_name, range1, range2, "out_sf1", "out_sf2"
        ));
        c_try!(reject_overlapping_outputs(
            fn_name, range1, range3, "out_sf1", "out_sf3"
        ));
        c_try!(reject_overlapping_outputs(
            fn_name, range2, range3, "out_sf2", "out_sf3"
        ));
        let core_params = lnav_params_from_c(&params);
        let core_opts = lnav_options_from_c(&opts);
        let subframes = match sidereon_core::navigation::lnav::encode(&core_params, &core_opts) {
            Ok(subframes) => subframes,
            Err(err) => {
                set_last_error(format!("{fn_name}: {err:?}"));
                return SidereonStatus::InvalidArgument;
            }
        };
        for (dst, sf) in [out_sf1, out_sf2, out_sf3]
            .into_iter()
            .zip(subframes.iter())
        {
            ptr::copy_nonoverlapping(sf.as_ptr(), dst, sf.len());
        }
        SidereonStatus::Ok
    })
}

/// Decode GPS LNAV subframes 1-3 back into engineering-unit parameters. Each of
/// sf1/sf2/sf3 must hold exactly SIDEREON_LNAV_SUBFRAME_LENGTH 0/1 bit bytes. A
/// parity failure reports SIDEREON_STATUS_INVALID_ARGUMENT. Delegates to
/// sidereon_core::navigation::lnav::decode.
///
/// Safety: sf1/sf2/sf3 each point to their *_len readable bytes; out points to a
/// SidereonLnavDecoded.
#[no_mangle]
pub unsafe extern "C" fn sidereon_lnav_decode(
    sf1: *const u8,
    sf1_len: usize,
    sf2: *const u8,
    sf2_len: usize,
    sf3: *const u8,
    sf3_len: usize,
    out: *mut SidereonLnavDecoded,
) -> SidereonStatus {
    clear_outputs!([out], [sf1 => sf1_len, sf2 => sf2_len, sf3 => sf3_len]);
    ffi_boundary("sidereon_lnav_decode", SidereonStatus::Panic, || {
        let fn_name = "sidereon_lnav_decode";
        if out.is_null() {
            set_last_error(format!("{fn_name}: null out"));
            return SidereonStatus::NullPointer;
        }
        // Snapshot every readable input before writing the result, allowing the
        // C result storage to share memory with any source subframe.
        let sf1 = c_try!(require_slice(sf1, sf1_len, fn_name, "sf1")).to_vec();
        let sf2 = c_try!(require_slice(sf2, sf2_len, fn_name, "sf2")).to_vec();
        let sf3 = c_try!(require_slice(sf3, sf3_len, fn_name, "sf3")).to_vec();
        match sidereon_core::navigation::lnav::decode(&sf1, &sf2, &sf3) {
            Ok(decoded) => {
                out.write(lnav_decoded_to_c(&decoded));
                SidereonStatus::Ok
            }
            Err(err) => {
                set_last_error(format!("{fn_name}: {err:?}"));
                SidereonStatus::InvalidArgument
            }
        }
    })
}

// --- Broadcast-vs-precise comparison over a sampled window -------------------

/// A regularly sampled comparison window, mirroring
/// sidereon_core::broadcast_comparison::CompareWindow. The broadcast product is
/// queried on the continuous J2000-second axis; the precise product is queried by
/// split Julian date advanced from precise_start in lockstep.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonCompareWindow {
    /// Inclusive broadcast query window start, continuous seconds since J2000.
    pub broadcast_window_start_j2000_s: f64,
    /// Inclusive broadcast query window end, continuous seconds since J2000.
    pub broadcast_window_end_j2000_s: f64,
    /// Precise query for the window start, whole Julian day.
    pub precise_start_jd_whole: f64,
    /// Precise query for the window start, Julian-day fraction.
    pub precise_start_jd_fraction: f64,
    /// Sampling step between consecutive epochs, seconds.
    pub step_s: f64,
    /// Velocity finite-difference half step, seconds.
    pub velocity_half_s: f64,
}

/// Compare a broadcast ephemeris against a precise SP3 product over a sampled
/// window. On success writes a newly owned report handle (read with the
/// sidereon_broadcast_comparison_* accessors, released with
/// sidereon_broadcast_comparison_free). Delegates to
/// sidereon_core::broadcast_comparison::compare_window.
///
/// Safety: broadcast and precise are live handles; satellites points to
/// satellite_count null-terminated tokens; window points to a
/// SidereonCompareWindow; out_report points to a SidereonBroadcastComparison*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_comparison_compare_window(
    broadcast: *const SidereonBroadcastEphemeris,
    precise: *const SidereonSp3,
    satellites: *const *const c_char,
    satellite_count: usize,
    window: *const SidereonCompareWindow,
    out_report: *mut *mut SidereonBroadcastComparison,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_broadcast_comparison_compare_window",
        SidereonStatus::Panic,
        || {
            let fn_name = "sidereon_broadcast_comparison_compare_window";
            let out_report = c_try!(require_out(out_report, fn_name, "out_report"));
            *out_report = ptr::null_mut();
            let broadcast = c_try!(require_ref(broadcast, fn_name, "broadcast"));
            let precise = c_try!(require_ref(precise, fn_name, "precise"));
            let window = c_try!(require_ref(window, fn_name, "window"));
            let sat_ptrs = c_try!(require_slice(
                satellites,
                satellite_count,
                fn_name,
                "satellites"
            ));
            let mut sats = Vec::with_capacity(satellite_count);
            for ptr in sat_ptrs {
                sats.push(c_try!(parse_satellite_token(fn_name, *ptr)));
            }
            let product = &precise.inner;
            let precise_start = c_try!(precise_split_from_c(
                fn_name,
                product,
                window.precise_start_jd_whole,
                window.precise_start_jd_fraction
            ));
            let core_window = sidereon_core::broadcast_comparison::CompareWindow {
                broadcast_window_j2000_s: (
                    window.broadcast_window_start_j2000_s,
                    window.broadcast_window_end_j2000_s,
                ),
                precise_start,
                step_s: window.step_s,
                velocity_half_s: window.velocity_half_s,
            };
            match sidereon_core::broadcast_comparison::compare_window(
                broadcast.inner.as_ref(),
                &precise.inner,
                &sats,
                &core_window,
            ) {
                Ok(report) => {
                    write_boxed_handle(out_report, SidereonBroadcastComparison { inner: report });
                    SidereonStatus::Ok
                }
                Err(err) => {
                    set_last_error(format!("{fn_name}: {err}"));
                    SidereonStatus::InvalidArgument
                }
            }
        },
    )
}

/// Predict observables for many `(satellite, receiver, epoch)` requests from a
/// loaded broadcast (navigation message) source in one call. Mirror of
/// sidereon_sp3_observables_batch for the broadcast source; same per-request
/// out/out_ok contract. Delegates to the core serial `predict_batch`.
///
/// Safety: broadcast must be a live handle; requests must point to count entries
/// (each with a valid sat_id); out and out_ok must each point to count writable
/// entries (or be NULL when count is 0); options must be NULL or point to a
/// SidereonObservablesOptions.
#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_observables_batch(
    broadcast: *const SidereonBroadcastEphemeris,
    requests: *const SidereonPredictRequest,
    count: usize,
    options: *const SidereonObservablesOptions,
    out: *mut SidereonPredictedObservables,
    out_ok: *mut bool,
) -> SidereonStatus {
    const OP: &str = "sidereon_broadcast_observables_batch";
    clear_outputs!([out => count, out_ok => count], [broadcast, requests => count, options]);
    crate::engine_error::observables_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let broadcast = c_try!(require_ref(broadcast, OP, "broadcast"));
        crate::observables::predict_batch_common(
            OP,
            broadcast.inner.as_ref(),
            requests,
            count,
            options,
            out,
            out_ok,
        )
    })
}

/// Sample a loaded broadcast-navigation source over a regular grid.
///
/// Safety: broadcast must be a live handle; satellites points to satellite_count
/// null-terminated tokens; out points to len SidereonEphemerisSampleRow or NULL
/// when len is 0; out_written and out_required point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_ephemeris_sample(
    broadcast: *const SidereonBroadcastEphemeris,
    satellites: *const *const c_char,
    satellite_count: usize,
    start_j2000_s: f64,
    stop_j2000_s: f64,
    step_s: f64,
    out: *mut SidereonEphemerisSampleRow,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!(
        [out_written, out_required; out => len],
        [broadcast, satellites => satellite_count]
    );
    crate::engine_error::observables_error_operation_boundary(
        "sidereon_broadcast_ephemeris_sample",
        SidereonStatus::Panic,
        || {
            let broadcast = c_try!(require_ref(
                broadcast,
                "sidereon_broadcast_ephemeris_sample",
                "broadcast"
            ));
            ephemeris_sample_common(
                "sidereon_broadcast_ephemeris_sample",
                broadcast.inner.as_ref(),
                satellites,
                satellite_count,
                start_j2000_s,
                stop_j2000_s,
                step_s,
                out,
                len,
                out_written,
                out_required,
            )
        },
    )
}

/// Evaluate many broadcast-ephemeris observable states with per-satellite
/// epochs. The output arrays follow
/// sidereon_sp3_observable_states_at_j2000_s.
///
/// Safety: broadcast is a live handle; all array pointers follow the SP3 batch
/// state contract.
#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_observable_states_at_j2000_s(
    broadcast: *const SidereonBroadcastEphemeris,
    satellites: *const *const c_char,
    epochs_j2000_s: *const f64,
    count: usize,
    out_positions_ecef_m: *mut f64,
    out_clocks_s: *mut f64,
    out_has_clocks_s: *mut bool,
    out_element_statuses: *mut SidereonObservableStateElementStatus,
    out_result_statuses: *mut SidereonStatus,
) -> SidereonStatus {
    crate::engine_error::observables_error_operation_boundary(
        "sidereon_broadcast_observable_states_at_j2000_s",
        SidereonStatus::Panic,
        || {
            if broadcast.is_null() {
                let _ = initialize_observable_state_outputs(
                    "sidereon_broadcast_observable_states_at_j2000_s",
                    count,
                    out_positions_ecef_m,
                    out_clocks_s,
                    out_has_clocks_s,
                    out_element_statuses,
                    out_result_statuses,
                );
            }
            let broadcast = c_try!(require_ref(
                broadcast,
                "sidereon_broadcast_observable_states_at_j2000_s",
                "broadcast"
            ));
            observable_states_at_j2000_s_common(
                "sidereon_broadcast_observable_states_at_j2000_s",
                broadcast.inner.as_ref(),
                satellites,
                epochs_j2000_s,
                count,
                out_positions_ecef_m,
                out_clocks_s,
                out_has_clocks_s,
                out_element_statuses,
                out_result_statuses,
            )
        },
    )
}

/// Evaluate many broadcast-ephemeris observable states at one shared epoch.
///
/// Safety: same output-array contract as
/// sidereon_sp3_observable_states_at_j2000_s.
#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_observable_states_at_shared_j2000_s(
    broadcast: *const SidereonBroadcastEphemeris,
    satellites: *const *const c_char,
    satellite_count: usize,
    epoch_j2000_s: f64,
    out_positions_ecef_m: *mut f64,
    out_clocks_s: *mut f64,
    out_has_clocks_s: *mut bool,
    out_element_statuses: *mut SidereonObservableStateElementStatus,
    out_result_statuses: *mut SidereonStatus,
) -> SidereonStatus {
    crate::engine_error::observables_error_operation_boundary(
        "sidereon_broadcast_observable_states_at_shared_j2000_s",
        SidereonStatus::Panic,
        || {
            if broadcast.is_null() {
                let _ = initialize_observable_state_outputs(
                    "sidereon_broadcast_observable_states_at_shared_j2000_s",
                    satellite_count,
                    out_positions_ecef_m,
                    out_clocks_s,
                    out_has_clocks_s,
                    out_element_statuses,
                    out_result_statuses,
                );
            }
            let broadcast = c_try!(require_ref(
                broadcast,
                "sidereon_broadcast_observable_states_at_shared_j2000_s",
                "broadcast"
            ));
            observable_states_at_shared_j2000_s_common(
                "sidereon_broadcast_observable_states_at_shared_j2000_s",
                broadcast.inner.as_ref(),
                satellites,
                satellite_count,
                epoch_j2000_s,
                out_positions_ecef_m,
                out_clocks_s,
                out_has_clocks_s,
                out_element_statuses,
                out_result_statuses,
            )
        },
    )
}

// === Round-2 CNAV and RINEX-4 broadcast accessors ===========================

/// Navigation message a broadcast record carries, as the `message` and
/// `issue_message` fields of the broadcast record structs state it. Mirrors
/// sidereon_core::rinex::nav::NavMessage.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonNavMessage {
    GpsLnav = 0,
    GpsCnav = 1,
    GpsCnav2 = 2,
    QzssCnav = 3,
    QzssCnav2 = 4,
    GalileoInav = 5,
    GalileoFnav = 6,
    BeidouD1 = 7,
    BeidouD2 = 8,
    QzssLnav = 9,
    /// A Galileo record whose data-source word names neither I/NAV nor F/NAV
    /// alone.
    GalileoUnclassified = 10,
    /// NavIC (IRNSS) legacy navigation message.
    NavicLnav = 11,
}

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonNavMessagePreference {
    PreferLegacy = 0,
    PreferModern = 1,
}

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonBroadcastGroupDelayTerm {
    GpsTgd = 0,
    GalileoBgdE5aE1 = 1,
    GalileoBgdE5bE1 = 2,
    BeidouTgd1 = 3,
    BeidouTgd2 = 4,
    CnavIscL1Ca = 5,
    CnavIscL2C = 6,
    CnavIscL5I5 = 7,
    CnavIscL5Q5 = 8,
    CnavIscL1Cd = 9,
    CnavIscL1Cp = 10,
}

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonCnavSignal {
    L1Ca = 0,
    L2C = 1,
    L5I5 = 2,
    L5Q5 = 3,
    L1Cp = 4,
    L1Cd = 5,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonCnavParameters {
    pub present: bool,
    pub adot_m_s: f64,
    pub delta_n0_dot_rad_s2: f64,
    pub top_week: u32,
    pub top_tow_s: f64,
    pub ura_ed_index: i8,
    pub ura_ned0_index: i8,
    pub ura_ned1_index: u8,
    pub ura_ned2_index: u8,
    pub transmission_time_sow: f64,
    pub has_flags: bool,
    pub flags: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonBroadcastRecordInfo {
    pub sat_id: SidereonSatelliteToken,
    pub message: u32,
    /// Whether the record carries an issue of data. GPS/QZSS CNAV-family
    /// records carry none, and then issue and issue_message are zero.
    pub has_issue: bool,
    pub issue: u32,
    pub issue_message: u32,
    pub week: u32,
    pub toe_week: u32,
    pub toe_tow_s: f64,
    pub toc_week: u32,
    pub toc_tow_s: f64,
    pub sv_health: f64,
    /// Whether sv_accuracy_m is present. CNAV URA_ED indices 15 and -16 carry
    /// no accuracy prediction.
    pub has_sv_accuracy_m: bool,
    pub sv_accuracy_m: f64,
    pub has_fit_interval_s: bool,
    pub fit_interval_s: f64,
    pub default_group_delay_s: f64,
    pub cnav: SidereonCnavParameters,
}

/// All optional group-delay fields carried by one broadcast navigation record.
/// A `has_*` flag distinguishes an absent header/record field from a zero
/// delay. This is the lossless value form used by the raw NAV list routes.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonBroadcastGroupDelays {
    /// Whether `gps_tgd_s` is present.
    pub has_gps_tgd_s: bool,
    /// GPS LNAV TGD, seconds.
    pub gps_tgd_s: f64,
    /// Whether `galileo_bgd_e5a_e1_s` is present.
    pub has_galileo_bgd_e5a_e1_s: bool,
    /// Galileo BGD E5a/E1, seconds.
    pub galileo_bgd_e5a_e1_s: f64,
    /// Whether `galileo_bgd_e5b_e1_s` is present.
    pub has_galileo_bgd_e5b_e1_s: bool,
    /// Galileo BGD E5b/E1, seconds.
    pub galileo_bgd_e5b_e1_s: f64,
    /// Whether `beidou_tgd1_s` is present.
    pub has_beidou_tgd1_s: bool,
    /// BeiDou TGD1, seconds.
    pub beidou_tgd1_s: f64,
    /// Whether `beidou_tgd2_s` is present.
    pub has_beidou_tgd2_s: bool,
    /// BeiDou TGD2, seconds.
    pub beidou_tgd2_s: f64,
    /// Whether `cnav_isc_l1ca_s` is present.
    pub has_cnav_isc_l1ca_s: bool,
    /// GPS/QZSS CNAV ISC for L1 C/A, seconds.
    pub cnav_isc_l1ca_s: f64,
    /// Whether `cnav_isc_l2c_s` is present.
    pub has_cnav_isc_l2c_s: bool,
    /// GPS/QZSS CNAV ISC for L2C, seconds.
    pub cnav_isc_l2c_s: f64,
    /// Whether `cnav_isc_l5i5_s` is present.
    pub has_cnav_isc_l5i5_s: bool,
    /// GPS/QZSS CNAV ISC for L5 I5, seconds.
    pub cnav_isc_l5i5_s: f64,
    /// Whether `cnav_isc_l5q5_s` is present.
    pub has_cnav_isc_l5q5_s: bool,
    /// GPS/QZSS CNAV ISC for L5 Q5, seconds.
    pub cnav_isc_l5q5_s: f64,
    /// Whether `cnav_isc_l1cd_s` is present.
    pub has_cnav_isc_l1cd_s: bool,
    /// GPS/QZSS CNAV-2 ISC for L1C data, seconds.
    pub cnav_isc_l1cd_s: f64,
    /// Whether `cnav_isc_l1cp_s` is present.
    pub has_cnav_isc_l1cp_s: bool,
    /// GPS/QZSS CNAV-2 ISC for L1C pilot, seconds.
    pub cnav_isc_l1cp_s: f64,
}

/// Complete CNAV/CNAV-2 extension carried by a broadcast record.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonBroadcastCnavParameters {
    /// Whether this record has a CNAV extension.
    pub present: bool,
    /// Semi-major axis rate ADOT (m/s).
    pub adot_m_s: f64,
    /// Rate of change of mean motion, rad/s².
    pub delta_n0_dot_rad_s2: f64,
    /// Scale of `top`.
    pub top: SidereonGnssWeekTow,
    /// Delta URA ED index.
    pub ura_ed_index: i8,
    /// Nominal URA NED0 index.
    pub ura_ned0_index: i8,
    /// Nominal URA NED1 index.
    pub ura_ned1_index: u8,
    /// Nominal URA NED2 index.
    pub ura_ned2_index: u8,
    /// Transmission time, seconds of week.
    pub transmission_time_sow: f64,
    /// Whether `flags` is present.
    pub has_flags: bool,
    /// CNAV flags when present.
    pub flags: u32,
}

/// Complete broadcast navigation record. The scale is carried by `toe`,
/// `toc`, and (when present) the CNAV `top` value; optional fields use explicit
/// presence flags.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonBroadcastRecord {
    /// Transmitting satellite token.
    pub sat_id: SidereonSatelliteToken,
    /// Navigation message as SidereonNavMessage.
    pub message: u32,
    /// Whether the record carries an issue of data. GPS/QZSS CNAV-family
    /// records carry none; issue and issue_message are then zero and ignored.
    pub has_issue: bool,
    /// Native issue-of-data value.
    pub issue: u32,
    /// Message carrying the issue value, as SidereonNavMessage.
    pub issue_message: u32,
    /// Native broadcast week number.
    pub week: u32,
    /// Scale-tagged ephemeris reference epoch.
    pub toe: SidereonGnssWeekTow,
    /// Scale-tagged clock reference epoch.
    pub toc: SidereonGnssWeekTow,
    /// Complete Keplerian orbit fields.
    pub elements: SidereonKeplerianElements,
    /// Complete clock polynomial fields.
    pub clock: SidereonClockPolynomial,
    /// Complete optional group-delay fields.
    pub group_delays: SidereonBroadcastGroupDelays,
    /// Complete optional CNAV fields.
    pub cnav: SidereonBroadcastCnavParameters,
    /// Satellite health word.
    pub sv_health: f64,
    /// Whether `sv_accuracy_m` is present. CNAV URA_ED indices 15 and -16
    /// carry no accuracy prediction.
    pub has_sv_accuracy_m: bool,
    /// Signal-in-space accuracy, meters, when present.
    pub sv_accuracy_m: f64,
    /// Whether `fit_interval_s` is present.
    pub has_fit_interval_s: bool,
    /// GPS curve-fit interval, seconds, when present.
    pub fit_interval_s: f64,
    /// Record fields the orbit and clock models do not read, as stated.
    pub stated: SidereonStatedNavFields,
}

/// Fields of a legacy broadcast record that the orbit and clock models do not
/// read, as the record states them. Each `has_*` flag is false for a blank
/// field or one the source does not carry. Mirrors
/// sidereon_core::rinex::nav::StatedNavFields.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonStatedNavFields {
    /// Whether `orbit5_field2` is present.
    pub has_orbit5_field2: bool,
    /// BROADCAST ORBIT-5 field 2: GPS/QZSS codes on L2, the Galileo data-source
    /// word, spare for BeiDou and NavIC.
    pub orbit5_field2: f64,
    /// Whether `orbit5_field4` is present.
    pub has_orbit5_field4: bool,
    /// BROADCAST ORBIT-5 field 4: GPS/QZSS L2 P data flag, spare elsewhere.
    pub orbit5_field4: f64,
    /// Whether `orbit6_field4` is present.
    pub has_orbit6_field4: bool,
    /// BROADCAST ORBIT-6 field 4: GPS/QZSS IODC, NavIC spare.
    pub orbit6_field4: f64,
    /// Whether `transmission_time_sow` is present.
    pub has_transmission_time_sow: bool,
    /// BROADCAST ORBIT-7 field 1: transmission time of message, seconds of
    /// week, as stated (including a `.9999E+09` not-known value).
    pub transmission_time_sow: f64,
    /// Whether `orbit7_field2` is present.
    pub has_orbit7_field2: bool,
    /// BROADCAST ORBIT-7 field 2: GPS fit interval, QZSS fit flag, BeiDou
    /// AODC, spare for Galileo and NavIC, as stated.
    pub orbit7_field2: f64,
    /// Whether `orbit7_field3` is present.
    pub has_orbit7_field3: bool,
    /// BROADCAST ORBIT-7 field 3 (spare).
    pub orbit7_field3: f64,
    /// Whether `orbit7_field4` is present.
    pub has_orbit7_field4: bool,
    /// BROADCAST ORBIT-7 field 4 (spare).
    pub orbit7_field4: f64,
}

/// One GLONASS state-vector broadcast record.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonGlonassRecord {
    /// Transmitting satellite token.
    pub sat_id: SidereonSatelliteToken,
    /// Reference epoch, seconds past J2000 in UTC.
    pub toe_utc_j2000_s: f64,
    /// ECEF position, meters.
    pub pos_m: [f64; 3],
    /// ECEF velocity, meters/second.
    pub vel_m_s: [f64; 3],
    /// ECEF acceleration, meters/second².
    pub acc_m_s2: [f64; 3],
    /// Broadcast clock bias, seconds.
    pub clk_bias: f64,
    /// Relative frequency offset.
    pub gamma_n: f64,
    /// Satellite health word.
    pub sv_health: f64,
    /// FDMA frequency-channel number. A stated value above 128 is read as that
    /// value less 256, as RTKLIB `decode_geph` reads it.
    pub freq_channel: i32,
    /// The record epoch as stated, seconds past J2000 in UTC.
    pub epoch_utc_j2000_s: f64,
    /// The frequency-channel field as stated, before a value above 128 is
    /// folded into freq_channel.
    pub stated_freq_channel: i32,
    /// Whether `message_frame_time_s` is present.
    pub has_message_frame_time_s: bool,
    /// Message frame time as stated: seconds of the UTC week in RINEX 3 and 4,
    /// seconds of the UTC day in RINEX 2.
    pub message_frame_time_s: f64,
    /// Whether `age_days` is present.
    pub has_age_days: bool,
    /// Age of operational information E_n, days.
    pub age_days: f64,
    /// Whether `status_flags` is present.
    pub has_status_flags: bool,
    /// Status flags (BROADCAST ORBIT-4 field 1) as stated.
    pub status_flags: f64,
    /// Whether `l1_l2_group_delay_field_s` is present.
    pub has_l1_l2_group_delay_field_s: bool,
    /// L1/L2 group delay difference field, seconds, as stated, including the
    /// `.999999999999E+09` value for an unknown delay.
    pub l1_l2_group_delay_field_s: f64,
    /// Whether `urai` is present.
    pub has_urai: bool,
    /// Raw accuracy index URAI as stated.
    pub urai: f64,
    /// Whether `health_flags` is present.
    pub has_health_flags: bool,
    /// Health flags (BROADCAST ORBIT-4 field 4) as stated.
    pub health_flags: f64,
}

/// One optional Klobuchar alpha/beta coefficient set.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonKlobucharAlphaBeta {
    /// Whether the coefficient set is present.
    pub present: bool,
    /// Alpha coefficients a0..a3.
    pub alpha: [f64; 4],
    /// Beta coefficients b0..b3.
    pub beta: [f64; 4],
}

/// One optional Galileo NeQuick-G coefficient set.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonGalileoNequickCoeffs {
    /// Whether the coefficient set is present.
    pub present: bool,
    /// Constant effective-ionisation coefficient.
    pub ai0: f64,
    /// Linear MODIP coefficient.
    pub ai1: f64,
    /// Quadratic MODIP coefficient.
    pub ai2: f64,
}

/// Broadcast ionosphere coefficients of a navigation file: the sets of the header,
/// each replaced by the latest RINEX 4 ionosphere frame of its system and model. A
/// Klobuchar set of eight zeros counts as not transmitted: an earlier frame or the
/// header gives the set, and without one `present` is false. Zeros of `galileo` are
/// kept, since the Galileo model has a default for them.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonIonoCorrections {
    /// GPS Klobuchar coefficients.
    pub gps: SidereonKlobucharAlphaBeta,
    /// BeiDou Klobuchar coefficients.
    pub beidou: SidereonKlobucharAlphaBeta,
    /// Galileo NeQuick-G coefficients.
    pub galileo: SidereonGalileoNequickCoeffs,
    /// Whether `galileo_disturbance_flags` is present.
    pub has_galileo_disturbance_flags: bool,
    /// Galileo ionospheric disturbance flags (the fourth `GAL` value) as stated.
    pub galileo_disturbance_flags: f64,
    /// QZSS Klobuchar coefficients (`QZSA`/`QZSB`).
    pub qzss: SidereonKlobucharAlphaBeta,
    /// NavIC Klobuchar coefficients (`IRNA`/`IRNB`).
    pub navic: SidereonKlobucharAlphaBeta,
    /// Whether `beidou_bdgim` is present.
    pub has_beidou_bdgim: bool,
    /// BeiDou global ionospheric model coefficients alpha1..alpha9 from a
    /// RINEX 4 `CNVX` ionosphere frame.
    pub beidou_bdgim: [f64; 9],
}

/// One GLONASS slot-to-FDMA-channel entry from a broadcast store.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonFrequencyChannel {
    /// GLONASS slot/PRN number.
    pub slot: u8,
    /// FDMA channel number.
    pub channel: i8,
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_ephemeris_record_count(
    broadcast: *const SidereonBroadcastEphemeris,
    out_count: *mut usize,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_broadcast_ephemeris_record_count",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out_count,
                "sidereon_broadcast_ephemeris_record_count",
                "out_count"
            ));
            *out = 0;
            let broadcast = c_try!(require_ref(
                broadcast,
                "sidereon_broadcast_ephemeris_record_count",
                "broadcast"
            ));
            *out = broadcast.inner.records().len();
            SidereonStatus::Ok
        },
    )
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_ephemeris_records(
    broadcast: *const SidereonBroadcastEphemeris,
    out: *mut SidereonBroadcastRecordInfo,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [broadcast]);
    ffi_boundary(
        "sidereon_broadcast_ephemeris_records",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_broadcast_ephemeris_records",
                out_written,
                out_required
            ));
            let broadcast = c_try!(require_ref(
                broadcast,
                "sidereon_broadcast_ephemeris_records",
                "broadcast"
            ));
            let values: Vec<_> = broadcast
                .inner
                .records()
                .iter()
                .map(broadcast_record_to_c)
                .collect();
            c_try!(copy_prefix_to_c(
                "sidereon_broadcast_ephemeris_records",
                "out",
                &values,
                out,
                len,
                out_written,
                out_required,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Copy complete broadcast records held by the store. The records are returned
/// in the engine's deterministic record order and the output uses the standard
/// caller-buffer convention. Unlike `sidereon_broadcast_ephemeris_records`,
/// this route exposes every orbit, clock, optional delay, and CNAV field.
///
/// Safety: broadcast is a live handle; out points to `len` writable
/// SidereonBroadcastRecord values or is NULL when len is zero; the count
/// pointers point to writable size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_ephemeris_records_full(
    broadcast: *const SidereonBroadcastEphemeris,
    out: *mut SidereonBroadcastRecord,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [broadcast]);
    ffi_boundary(
        "sidereon_broadcast_ephemeris_records_full",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_broadcast_ephemeris_records_full",
                out_written,
                out_required
            ));
            let broadcast = c_try!(require_ref(
                broadcast,
                "sidereon_broadcast_ephemeris_records_full",
                "broadcast"
            ));
            let values: Vec<_> = broadcast
                .inner
                .records()
                .iter()
                .map(broadcast_record_to_c_full)
                .collect();
            c_try!(copy_prefix_to_c(
                "sidereon_broadcast_ephemeris_records_full",
                "out",
                &values,
                out,
                len,
                out_written,
                out_required,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Write the number of GLONASS state-vector records held by a broadcast store.
///
/// Safety: broadcast is a live handle; out_count points to a size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_ephemeris_glonass_record_count(
    broadcast: *const SidereonBroadcastEphemeris,
    out_count: *mut usize,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_broadcast_ephemeris_glonass_record_count",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out_count,
                "sidereon_broadcast_ephemeris_glonass_record_count",
                "out_count"
            ));
            *out = 0;
            let broadcast = c_try!(require_ref(
                broadcast,
                "sidereon_broadcast_ephemeris_glonass_record_count",
                "broadcast"
            ));
            *out = broadcast.inner.glonass_records().len();
            SidereonStatus::Ok
        },
    )
}

/// Copy GLONASS state-vector records held by a broadcast store.
///
/// Safety: broadcast is a live handle; out points to `len` writable
/// SidereonGlonassRecord values or is NULL when len is zero; the count pointers
/// point to writable size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_ephemeris_glonass_records(
    broadcast: *const SidereonBroadcastEphemeris,
    out: *mut SidereonGlonassRecord,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [broadcast]);
    ffi_boundary(
        "sidereon_broadcast_ephemeris_glonass_records",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_broadcast_ephemeris_glonass_records",
                out_written,
                out_required
            ));
            let broadcast = c_try!(require_ref(
                broadcast,
                "sidereon_broadcast_ephemeris_glonass_records",
                "broadcast"
            ));
            let values: Vec<_> = broadcast
                .inner
                .glonass_records()
                .iter()
                .map(glonass_record_to_c)
                .collect();
            c_try!(copy_prefix_to_c(
                "sidereon_broadcast_ephemeris_glonass_records",
                "out",
                &values,
                out,
                len,
                out_written,
                out_required,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Copy the broadcast ionosphere coefficients of the product, as
/// `SidereonIonoCorrections` describes them.
///
/// Safety: broadcast is a live handle; out points to a SidereonIonoCorrections.
#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_ephemeris_iono_corrections(
    broadcast: *const SidereonBroadcastEphemeris,
    out: *mut SidereonIonoCorrections,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_broadcast_ephemeris_iono_corrections",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out,
                "sidereon_broadcast_ephemeris_iono_corrections",
                "out"
            ));
            *out = empty_iono_corrections();
            let broadcast = c_try!(require_ref(
                broadcast,
                "sidereon_broadcast_ephemeris_iono_corrections",
                "broadcast"
            ));
            *out = iono_corrections_to_c(&broadcast.inner.iono_corrections());
            SidereonStatus::Ok
        },
    )
}

/// Return the optional GPS-minus-UTC leap-second header value. `out_present`
/// distinguishes an absent header from a present zero value.
///
/// Safety: broadcast is a live handle; both output pointers point to writable
/// values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_ephemeris_leap_seconds(
    broadcast: *const SidereonBroadcastEphemeris,
    out_leap_seconds: *mut f64,
    out_present: *mut bool,
) -> SidereonStatus {
    clear_outputs!([out_leap_seconds, out_present], [broadcast]);
    ffi_boundary(
        "sidereon_broadcast_ephemeris_leap_seconds",
        SidereonStatus::Panic,
        || {
            if !out_leap_seconds.is_null() && !out_present.is_null() {
                let outputs = [
                    Some((
                        c_try!(checked_output_range(
                            "sidereon_broadcast_ephemeris_leap_seconds",
                            out_leap_seconds,
                            1,
                            "out_leap_seconds",
                        )),
                        "out_leap_seconds",
                    )),
                    Some((
                        c_try!(checked_output_range(
                            "sidereon_broadcast_ephemeris_leap_seconds",
                            out_present,
                            1,
                            "out_present",
                        )),
                        "out_present",
                    )),
                ];
                c_try!(reject_overlapping_optional_outputs(
                    "sidereon_broadcast_ephemeris_leap_seconds",
                    &outputs
                ));
            }
            let out_value = c_try!(require_out(
                out_leap_seconds,
                "sidereon_broadcast_ephemeris_leap_seconds",
                "out_leap_seconds"
            ));
            *out_value = 0.0;
            let out_present = c_try!(require_out(
                out_present,
                "sidereon_broadcast_ephemeris_leap_seconds",
                "out_present"
            ));
            *out_present = false;
            let broadcast = c_try!(require_ref(
                broadcast,
                "sidereon_broadcast_ephemeris_leap_seconds",
                "broadcast"
            ));
            if let Some(value) = broadcast.leap_seconds {
                *out_value = value;
                *out_present = true;
            }
            SidereonStatus::Ok
        },
    )
}

/// Write the number of GLONASS frequency-channel map entries.
///
/// Safety: broadcast is a live handle; out_count points to a size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_ephemeris_glonass_frequency_channel_count(
    broadcast: *const SidereonBroadcastEphemeris,
    out_count: *mut usize,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_broadcast_ephemeris_glonass_frequency_channel_count",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out_count,
                "sidereon_broadcast_ephemeris_glonass_frequency_channel_count",
                "out_count"
            ));
            *out = 0;
            let broadcast = c_try!(require_ref(
                broadcast,
                "sidereon_broadcast_ephemeris_glonass_frequency_channel_count",
                "broadcast"
            ));
            *out = broadcast.inner.glonass_frequency_channels().len();
            SidereonStatus::Ok
        },
    )
}

/// Copy the deterministic GLONASS slot-to-frequency-channel map.
///
/// Safety: broadcast is a live handle; out points to `len` writable entries or
/// is NULL when len is zero; the count pointers point to writable size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_ephemeris_glonass_frequency_channels(
    broadcast: *const SidereonBroadcastEphemeris,
    out: *mut SidereonFrequencyChannel,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [broadcast]);
    ffi_boundary(
        "sidereon_broadcast_ephemeris_glonass_frequency_channels",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_broadcast_ephemeris_glonass_frequency_channels",
                out_written,
                out_required
            ));
            let broadcast = c_try!(require_ref(
                broadcast,
                "sidereon_broadcast_ephemeris_glonass_frequency_channels",
                "broadcast"
            ));
            let values: Vec<_> = broadcast
                .inner
                .glonass_frequency_channels()
                .into_iter()
                .map(|(slot, channel)| SidereonFrequencyChannel { slot, channel })
                .collect();
            c_try!(copy_prefix_to_c(
                "sidereon_broadcast_ephemeris_glonass_frequency_channels",
                "out",
                &values,
                out,
                len,
                out_written,
                out_required,
            ));
            SidereonStatus::Ok
        },
    )
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_ephemeris_set_nav_message_preference(
    broadcast: *mut SidereonBroadcastEphemeris,
    preference: u32,
) -> SidereonStatus {
    const OP: &str = "sidereon_broadcast_ephemeris_set_nav_message_preference";
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let broadcast = c_try!(require_mut(broadcast, OP, "broadcast"));
        let preference = match preference {
            x if x == SidereonNavMessagePreference::PreferLegacy as u32 => {
                sidereon_core::rinex::nav::NavMessagePreference::PreferLegacy
            }
            x if x == SidereonNavMessagePreference::PreferModern as u32 => {
                sidereon_core::rinex::nav::NavMessagePreference::PreferModern
            }
            _ => {
                set_last_error(format!("{OP}: invalid preference {preference}"));
                return SidereonStatus::InvalidArgument;
            }
        };
        if let Some(inner) = Arc::get_mut(&mut broadcast.inner) {
            inner.set_message_preference(preference);
        } else {
            // Existing orbit sources keep the navigation data and
            // preference they were constructed with.
            let mut inner = c_try!(rebuild_broadcast_inner(OP, broadcast));
            inner.set_message_preference(preference);
            broadcast.inner = Arc::new(inner);
        }
        SidereonStatus::Ok
    })
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_ephemeris_nav_message_preference(
    broadcast: *const SidereonBroadcastEphemeris,
    out_preference: *mut u32,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_broadcast_ephemeris_nav_message_preference",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out_preference,
                "sidereon_broadcast_ephemeris_nav_message_preference",
                "out_preference"
            ));
            *out = 0;
            let broadcast = c_try!(require_ref(
                broadcast,
                "sidereon_broadcast_ephemeris_nav_message_preference",
                "broadcast"
            ));
            *out = match broadcast.inner.message_preference() {
                sidereon_core::rinex::nav::NavMessagePreference::PreferLegacy => {
                    SidereonNavMessagePreference::PreferLegacy as u32
                }
                sidereon_core::rinex::nav::NavMessagePreference::PreferModern => {
                    SidereonNavMessagePreference::PreferModern as u32
                }
            };
            SidereonStatus::Ok
        },
    )
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_ephemeris_record_group_delay(
    broadcast: *const SidereonBroadcastEphemeris,
    index: usize,
    term: u32,
    out_value_s: *mut f64,
    out_present: *mut bool,
) -> SidereonStatus {
    clear_outputs!([out_value_s, out_present], [broadcast]);
    ffi_boundary(
        "sidereon_broadcast_ephemeris_record_group_delay",
        SidereonStatus::Panic,
        || {
            let out_value = c_try!(require_out(
                out_value_s,
                "sidereon_broadcast_ephemeris_record_group_delay",
                "out_value_s"
            ));
            *out_value = 0.0;
            let out_present = c_try!(require_out(
                out_present,
                "sidereon_broadcast_ephemeris_record_group_delay",
                "out_present"
            ));
            *out_present = false;
            let broadcast = c_try!(require_ref(
                broadcast,
                "sidereon_broadcast_ephemeris_record_group_delay",
                "broadcast"
            ));
            let term = c_try!(group_delay_term_from_c(
                "sidereon_broadcast_ephemeris_record_group_delay",
                term
            ));
            let Some(record) = broadcast.inner.records().get(index) else {
                set_last_error(format!(
                    "sidereon_broadcast_ephemeris_record_group_delay: index {index} out of range"
                ));
                return SidereonStatus::InvalidArgument;
            };
            if let Some(value) = record.group_delays.get(term) {
                *out_value = value;
                *out_present = true;
            }
            SidereonStatus::Ok
        },
    )
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_ephemeris_record_cnav_correction(
    broadcast: *const SidereonBroadcastEphemeris,
    index: usize,
    signal: u32,
    out_value_s: *mut f64,
    out_present: *mut bool,
) -> SidereonStatus {
    clear_outputs!([out_value_s, out_present], [broadcast]);
    ffi_boundary(
        "sidereon_broadcast_ephemeris_record_cnav_correction",
        SidereonStatus::Panic,
        || {
            let out_value = c_try!(require_out(
                out_value_s,
                "sidereon_broadcast_ephemeris_record_cnav_correction",
                "out_value_s"
            ));
            *out_value = 0.0;
            let out_present = c_try!(require_out(
                out_present,
                "sidereon_broadcast_ephemeris_record_cnav_correction",
                "out_present"
            ));
            *out_present = false;
            let broadcast = c_try!(require_ref(
                broadcast,
                "sidereon_broadcast_ephemeris_record_cnav_correction",
                "broadcast"
            ));
            let signal = c_try!(cnav_signal_from_c(
                "sidereon_broadcast_ephemeris_record_cnav_correction",
                signal
            ));
            let Some(record) = broadcast.inner.records().get(index) else {
                set_last_error(format!(
                    "sidereon_broadcast_ephemeris_record_cnav_correction: index {index} out of range"
                ));
                return SidereonStatus::InvalidArgument;
            };
            if let Some(value) = record
                .group_delays
                .cnav_single_frequency_correction_s(signal)
            {
                *out_value = value;
                *out_present = true;
            }
            SidereonStatus::Ok
        },
    )
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_ephemeris_select_by_issue(
    broadcast: *const SidereonBroadcastEphemeris,
    sat_id: *const c_char,
    issue: u32,
    message: u32,
    epoch_j2000_s: f64,
    out_record: *mut SidereonBroadcastRecordInfo,
    out_present: *mut bool,
) -> SidereonStatus {
    clear_outputs!(
        [out_record, out_present],
        [broadcast],
        [crate::text_ranges(
            crate::MAX_SATELLITE_TOKEN_BYTES,
            [sat_id]
        )]
    );
    ffi_boundary(
        "sidereon_broadcast_ephemeris_select_by_issue",
        SidereonStatus::Panic,
        || {
            let out_record = c_try!(require_out(
                out_record,
                "sidereon_broadcast_ephemeris_select_by_issue",
                "out_record"
            ));
            *out_record = empty_broadcast_record_info();
            let out_present = c_try!(require_out(
                out_present,
                "sidereon_broadcast_ephemeris_select_by_issue",
                "out_present"
            ));
            *out_present = false;
            let broadcast = c_try!(require_ref(
                broadcast,
                "sidereon_broadcast_ephemeris_select_by_issue",
                "broadcast"
            ));
            let sat = c_try!(parse_satellite_token(
                "sidereon_broadcast_ephemeris_select_by_issue",
                sat_id
            ));
            let message = c_try!(nav_message_from_c(
                "sidereon_broadcast_ephemeris_select_by_issue",
                message
            ));
            let issue = sidereon_core::ephemeris::BroadcastIssue { issue, message };
            if let Some(record) =
                broadcast
                    .inner
                    .select_by_issue_at(sat, issue, message, epoch_j2000_s)
            {
                *out_record = broadcast_record_to_c(record);
                *out_present = true;
            }
            SidereonStatus::Ok
        },
    )
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_cnav_ura_nominal_m(
    index: i8,
    out_value_m: *mut f64,
    out_present: *mut bool,
) -> SidereonStatus {
    clear_outputs!([out_value_m, out_present], []);
    ffi_boundary("sidereon_cnav_ura_nominal_m", SidereonStatus::Panic, || {
        let out_value = c_try!(require_out(
            out_value_m,
            "sidereon_cnav_ura_nominal_m",
            "out_value_m"
        ));
        *out_value = 0.0;
        let out_present = c_try!(require_out(
            out_present,
            "sidereon_cnav_ura_nominal_m",
            "out_present"
        ));
        *out_present = false;
        if let Some(value) = sidereon_core::rinex::nav::cnav_ura_nominal_m(index) {
            *out_value = value;
            *out_present = true;
        }
        SidereonStatus::Ok
    })
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_cnav_ura_ned_m(
    params: *const SidereonCnavParameters,
    query_week: u32,
    query_tow_s: f64,
    out_value_m: *mut f64,
    out_present: *mut bool,
) -> SidereonStatus {
    clear_outputs!([out_value_m, out_present], [params]);
    ffi_boundary("sidereon_cnav_ura_ned_m", SidereonStatus::Panic, || {
        let out_value = c_try!(require_out(
            out_value_m,
            "sidereon_cnav_ura_ned_m",
            "out_value_m"
        ));
        *out_value = 0.0;
        let out_present = c_try!(require_out(
            out_present,
            "sidereon_cnav_ura_ned_m",
            "out_present"
        ));
        *out_present = false;
        let params = c_try!(require_ref(params, "sidereon_cnav_ura_ned_m", "params"));
        if !params.present {
            set_last_error("sidereon_cnav_ura_ned_m: params.present is false".to_string());
            return SidereonStatus::InvalidArgument;
        }
        let params = sidereon_core::rinex::nav::CnavParameters {
            adot_m_s: params.adot_m_s,
            delta_n0_dot_rad_s2: params.delta_n0_dot_rad_s2,
            top: GnssWeekTow {
                system: TimeScale::Gpst,
                week: params.top_week,
                tow_s: params.top_tow_s,
            },
            ura_ed_index: params.ura_ed_index,
            ura_ned0_index: params.ura_ned0_index,
            ura_ned1_index: params.ura_ned1_index,
            ura_ned2_index: params.ura_ned2_index,
            transmission_time_sow: params.transmission_time_sow,
            flags: params.has_flags.then_some(params.flags),
        };
        if let Some(value) = sidereon_core::rinex::nav::cnav_ura_ned_m(
            &params,
            GnssWeekTow {
                system: TimeScale::Gpst,
                week: query_week,
                tow_s: query_tow_s,
            },
        ) {
            *out_value = value;
            *out_present = true;
        }
        SidereonStatus::Ok
    })
}

fn compare_stats_to_c(
    s: &sidereon_core::broadcast_comparison::CompareStats,
) -> SidereonCompareStats {
    SidereonCompareStats {
        count: s.count,
        orbit_3d_rms_m: none_to_nan(s.orbit_3d_rms_m),
        orbit_3d_max_m: none_to_nan(s.orbit_3d_max_m),
        radial_rms_m: none_to_nan(s.radial_rms_m),
        radial_max_m: none_to_nan(s.radial_max_m),
        along_rms_m: none_to_nan(s.along_rms_m),
        along_max_m: none_to_nan(s.along_max_m),
        cross_rms_m: none_to_nan(s.cross_rms_m),
        cross_max_m: none_to_nan(s.cross_max_m),
        clock_rms_m: none_to_nan(s.clock_rms_m),
        clock_max_m: none_to_nan(s.clock_max_m),
        clock_datum_removed_rms_m: none_to_nan(s.clock_datum_removed_rms_m),
        clock_datum_removed_max_m: none_to_nan(s.clock_datum_removed_max_m),
    }
}

fn lnav_params_from_c(params: &SidereonLnavParams) -> sidereon_core::navigation::lnav::LnavParams {
    use sidereon_core::navigation::lnav::LnavNumber::{Float, Int};
    sidereon_core::navigation::lnav::LnavParams {
        week_number: Int(params.week_number),
        l2_code: Int(params.l2_code),
        l2_p_data_flag: Int(params.l2_p_data_flag),
        ura_index: Int(params.ura_index),
        sv_health: Int(params.sv_health),
        iodc: Int(params.iodc),
        tgd: Float(params.tgd),
        toc: Int(params.toc),
        af0: Float(params.af0),
        af1: Float(params.af1),
        af2: Float(params.af2),
        iode: Int(params.iode),
        crs: Float(params.crs),
        delta_n: Float(params.delta_n),
        m0: Float(params.m0),
        cuc: Float(params.cuc),
        eccentricity: Float(params.eccentricity),
        cus: Float(params.cus),
        sqrt_a: Float(params.sqrt_a),
        toe: Int(params.toe),
        fit_interval_flag: Int(params.fit_interval_flag),
        aodo: Int(params.aodo),
        cic: Float(params.cic),
        omega0: Float(params.omega0),
        cis: Float(params.cis),
        i0: Float(params.i0),
        crc: Float(params.crc),
        omega: Float(params.omega),
        omega_dot: Float(params.omega_dot),
        idot: Float(params.idot),
    }
}

fn lnav_options_from_c(opts: &SidereonLnavOptions) -> sidereon_core::navigation::lnav::LnavOptions {
    use sidereon_core::navigation::lnav::LnavNumber::Int;
    sidereon_core::navigation::lnav::LnavOptions::new(
        Int(opts.tow),
        Int(opts.alert),
        Int(opts.anti_spoof),
        Int(opts.integrity),
        Int(opts.tlm_message),
    )
}

fn lnav_decoded_to_c(d: &sidereon_core::navigation::lnav::LnavDecoded) -> SidereonLnavDecoded {
    SidereonLnavDecoded {
        week_number: d.week_number,
        l2_code: d.l2_code,
        ura_index: d.ura_index,
        sv_health: d.sv_health,
        iodc: d.iodc,
        tgd: d.tgd,
        toc: d.toc,
        af0: d.af0,
        af1: d.af1,
        af2: d.af2,
        iode: d.iode,
        crs: d.crs,
        delta_n: d.delta_n,
        m0: d.m0,
        cuc: d.cuc,
        eccentricity: d.eccentricity,
        cus: d.cus,
        sqrt_a: d.sqrt_a,
        toe: d.toe,
        fit_interval_flag: d.fit_interval_flag,
        aodo: d.aodo,
        cic: d.cic,
        omega0: d.omega0,
        cis: d.cis,
        i0: d.i0,
        crc: d.crc,
        omega: d.omega,
        omega_dot: d.omega_dot,
        idot: d.idot,
    }
}

fn empty_broadcast_record_info() -> SidereonBroadcastRecordInfo {
    SidereonBroadcastRecordInfo {
        sat_id: SidereonSatelliteToken {
            bytes: [0; SATELLITE_TOKEN_C_BYTES],
        },
        message: 0,
        has_issue: false,
        issue: 0,
        issue_message: 0,
        week: 0,
        toe_week: 0,
        toe_tow_s: 0.0,
        toc_week: 0,
        toc_tow_s: 0.0,
        sv_health: 0.0,
        has_sv_accuracy_m: false,
        sv_accuracy_m: 0.0,
        has_fit_interval_s: false,
        fit_interval_s: 0.0,
        default_group_delay_s: 0.0,
        cnav: empty_cnav_parameters(),
    }
}

pub(crate) fn empty_broadcast_record() -> SidereonBroadcastRecord {
    SidereonBroadcastRecord {
        sat_id: satellite_token_from_text(""),
        message: 0,
        has_issue: false,
        issue: 0,
        issue_message: 0,
        week: 0,
        toe: SidereonGnssWeekTow {
            system: SidereonTimeScale::Gpst as u32,
            week: 0,
            tow_s: 0.0,
        },
        toc: SidereonGnssWeekTow {
            system: SidereonTimeScale::Gpst as u32,
            week: 0,
            tow_s: 0.0,
        },
        elements: SidereonKeplerianElements {
            sqrt_a: 0.0,
            e: 0.0,
            m0: 0.0,
            delta_n: 0.0,
            omega0: 0.0,
            i0: 0.0,
            omega: 0.0,
            omega_dot: 0.0,
            idot: 0.0,
            cuc: 0.0,
            cus: 0.0,
            crc: 0.0,
            crs: 0.0,
            cic: 0.0,
            cis: 0.0,
            toe_sow: 0.0,
        },
        clock: SidereonClockPolynomial {
            af0: 0.0,
            af1: 0.0,
            af2: 0.0,
            toc_sow: 0.0,
        },
        group_delays: empty_broadcast_group_delays(),
        cnav: empty_broadcast_cnav_parameters(),
        sv_health: 0.0,
        has_sv_accuracy_m: false,
        sv_accuracy_m: 0.0,
        has_fit_interval_s: false,
        fit_interval_s: 0.0,
        stated: empty_stated_nav_fields(),
    }
}

pub(crate) fn empty_glonass_record() -> SidereonGlonassRecord {
    SidereonGlonassRecord {
        sat_id: satellite_token_from_text(""),
        toe_utc_j2000_s: 0.0,
        pos_m: [0.0; 3],
        vel_m_s: [0.0; 3],
        acc_m_s2: [0.0; 3],
        clk_bias: 0.0,
        gamma_n: 0.0,
        sv_health: 0.0,
        freq_channel: 0,
        epoch_utc_j2000_s: 0.0,
        stated_freq_channel: 0,
        has_message_frame_time_s: false,
        message_frame_time_s: 0.0,
        has_age_days: false,
        age_days: 0.0,
        has_status_flags: false,
        status_flags: 0.0,
        has_l1_l2_group_delay_field_s: false,
        l1_l2_group_delay_field_s: 0.0,
        has_urai: false,
        urai: 0.0,
        has_health_flags: false,
        health_flags: 0.0,
    }
}

fn nav_message_from_c(
    fn_name: &str,
    message: u32,
) -> Result<sidereon_core::rinex::nav::NavMessage, SidereonStatus> {
    use sidereon_core::rinex::nav::NavMessage as M;
    match message {
        x if x == SidereonNavMessage::GpsLnav as u32 => Ok(M::GpsLnav),
        x if x == SidereonNavMessage::GpsCnav as u32 => Ok(M::GpsCnav),
        x if x == SidereonNavMessage::GpsCnav2 as u32 => Ok(M::GpsCnav2),
        x if x == SidereonNavMessage::QzssCnav as u32 => Ok(M::QzssCnav),
        x if x == SidereonNavMessage::QzssCnav2 as u32 => Ok(M::QzssCnav2),
        x if x == SidereonNavMessage::QzssLnav as u32 => Ok(M::QzssLnav),
        x if x == SidereonNavMessage::GalileoInav as u32 => Ok(M::GalileoInav),
        x if x == SidereonNavMessage::GalileoFnav as u32 => Ok(M::GalileoFnav),
        x if x == SidereonNavMessage::BeidouD1 as u32 => Ok(M::BeidouD1),
        x if x == SidereonNavMessage::BeidouD2 as u32 => Ok(M::BeidouD2),
        x if x == SidereonNavMessage::GalileoUnclassified as u32 => Ok(M::GalileoUnclassified),
        x if x == SidereonNavMessage::NavicLnav as u32 => Ok(M::NavicLnav),
        _ => {
            set_last_error(format!("{fn_name}: invalid nav message {message}"));
            Err(SidereonStatus::InvalidArgument)
        }
    }
}

fn group_delay_term_from_c(
    fn_name: &str,
    term: u32,
) -> Result<sidereon_core::rinex::nav::BroadcastGroupDelayTerm, SidereonStatus> {
    use sidereon_core::rinex::nav::BroadcastGroupDelayTerm as T;
    match term {
        x if x == SidereonBroadcastGroupDelayTerm::GpsTgd as u32 => Ok(T::GpsTgd),
        x if x == SidereonBroadcastGroupDelayTerm::GalileoBgdE5aE1 as u32 => Ok(T::GalileoBgdE5aE1),
        x if x == SidereonBroadcastGroupDelayTerm::GalileoBgdE5bE1 as u32 => Ok(T::GalileoBgdE5bE1),
        x if x == SidereonBroadcastGroupDelayTerm::BeidouTgd1 as u32 => Ok(T::BeidouTgd1),
        x if x == SidereonBroadcastGroupDelayTerm::BeidouTgd2 as u32 => Ok(T::BeidouTgd2),
        x if x == SidereonBroadcastGroupDelayTerm::CnavIscL1Ca as u32 => Ok(T::CnavIscL1Ca),
        x if x == SidereonBroadcastGroupDelayTerm::CnavIscL2C as u32 => Ok(T::CnavIscL2C),
        x if x == SidereonBroadcastGroupDelayTerm::CnavIscL5I5 as u32 => Ok(T::CnavIscL5I5),
        x if x == SidereonBroadcastGroupDelayTerm::CnavIscL5Q5 as u32 => Ok(T::CnavIscL5Q5),
        x if x == SidereonBroadcastGroupDelayTerm::CnavIscL1Cd as u32 => Ok(T::CnavIscL1Cd),
        x if x == SidereonBroadcastGroupDelayTerm::CnavIscL1Cp as u32 => Ok(T::CnavIscL1Cp),
        _ => {
            set_last_error(format!("{fn_name}: invalid group-delay term {term}"));
            Err(SidereonStatus::InvalidArgument)
        }
    }
}

fn cnav_signal_from_c(
    fn_name: &str,
    signal: u32,
) -> Result<sidereon_core::rinex::nav::CnavSignal, SidereonStatus> {
    use sidereon_core::rinex::nav::CnavSignal as S;
    match signal {
        x if x == SidereonCnavSignal::L1Ca as u32 => Ok(S::L1Ca),
        x if x == SidereonCnavSignal::L2C as u32 => Ok(S::L2C),
        x if x == SidereonCnavSignal::L5I5 as u32 => Ok(S::L5I5),
        x if x == SidereonCnavSignal::L5Q5 as u32 => Ok(S::L5Q5),
        x if x == SidereonCnavSignal::L1Cp as u32 => Ok(S::L1Cp),
        x if x == SidereonCnavSignal::L1Cd as u32 => Ok(S::L1Cd),
        _ => {
            set_last_error(format!("{fn_name}: invalid CNAV signal {signal}"));
            Err(SidereonStatus::InvalidArgument)
        }
    }
}

fn broadcast_record_to_c(
    record: &sidereon_core::rinex::nav::BroadcastRecord,
) -> SidereonBroadcastRecordInfo {
    SidereonBroadcastRecordInfo {
        sat_id: satellite_token(record.satellite_id),
        message: nav_message_to_c(record.message),
        has_issue: record.issue_of_data.is_some(),
        issue: record.issue_of_data.map_or(0, |issue| issue.issue),
        issue_message: record
            .issue_of_data
            .map_or(0, |issue| nav_message_to_c(issue.message)),
        week: record.week,
        toe_week: record.toe.week,
        toe_tow_s: record.toe.tow_s,
        toc_week: record.toc.week,
        toc_tow_s: record.toc.tow_s,
        sv_health: record.sv_health,
        has_sv_accuracy_m: record.sv_accuracy_m.is_some(),
        sv_accuracy_m: record.sv_accuracy_m.unwrap_or(0.0),
        has_fit_interval_s: record.fit_interval_s.is_some(),
        fit_interval_s: record.fit_interval_s.unwrap_or(0.0),
        default_group_delay_s: record.broadcast_clock_group_delay_s(),
        cnav: cnav_parameters_to_c(record.cnav),
    }
}

pub(crate) fn nav_message_to_c(message: sidereon_core::rinex::nav::NavMessage) -> u32 {
    use sidereon_core::rinex::nav::NavMessage as M;
    match message {
        M::GpsLnav => SidereonNavMessage::GpsLnav as u32,
        M::GpsCnav => SidereonNavMessage::GpsCnav as u32,
        M::GpsCnav2 => SidereonNavMessage::GpsCnav2 as u32,
        M::QzssCnav => SidereonNavMessage::QzssCnav as u32,
        M::QzssCnav2 => SidereonNavMessage::QzssCnav2 as u32,
        M::QzssLnav => SidereonNavMessage::QzssLnav as u32,
        M::GalileoInav => SidereonNavMessage::GalileoInav as u32,
        M::GalileoFnav => SidereonNavMessage::GalileoFnav as u32,
        M::BeidouD1 => SidereonNavMessage::BeidouD1 as u32,
        M::BeidouD2 => SidereonNavMessage::BeidouD2 as u32,
        M::GalileoUnclassified => SidereonNavMessage::GalileoUnclassified as u32,
        M::NavicLnav => SidereonNavMessage::NavicLnav as u32,
    }
}

fn cnav_parameters_to_c(
    cnav: Option<sidereon_core::rinex::nav::CnavParameters>,
) -> SidereonCnavParameters {
    if let Some(cnav) = cnav {
        SidereonCnavParameters {
            present: true,
            adot_m_s: cnav.adot_m_s,
            delta_n0_dot_rad_s2: cnav.delta_n0_dot_rad_s2,
            top_week: cnav.top.week,
            top_tow_s: cnav.top.tow_s,
            ura_ed_index: cnav.ura_ed_index,
            ura_ned0_index: cnav.ura_ned0_index,
            ura_ned1_index: cnav.ura_ned1_index,
            ura_ned2_index: cnav.ura_ned2_index,
            transmission_time_sow: cnav.transmission_time_sow,
            has_flags: cnav.flags.is_some(),
            flags: cnav.flags.unwrap_or(0),
        }
    } else {
        empty_cnav_parameters()
    }
}

fn broadcast_group_delays_to_c(
    delays: &sidereon_core::rinex::nav::BroadcastGroupDelays,
) -> SidereonBroadcastGroupDelays {
    SidereonBroadcastGroupDelays {
        has_gps_tgd_s: delays.gps_tgd_s.is_some(),
        gps_tgd_s: delays.gps_tgd_s.unwrap_or(0.0),
        has_galileo_bgd_e5a_e1_s: delays.galileo_bgd_e5a_e1_s.is_some(),
        galileo_bgd_e5a_e1_s: delays.galileo_bgd_e5a_e1_s.unwrap_or(0.0),
        has_galileo_bgd_e5b_e1_s: delays.galileo_bgd_e5b_e1_s.is_some(),
        galileo_bgd_e5b_e1_s: delays.galileo_bgd_e5b_e1_s.unwrap_or(0.0),
        has_beidou_tgd1_s: delays.beidou_tgd1_s.is_some(),
        beidou_tgd1_s: delays.beidou_tgd1_s.unwrap_or(0.0),
        has_beidou_tgd2_s: delays.beidou_tgd2_s.is_some(),
        beidou_tgd2_s: delays.beidou_tgd2_s.unwrap_or(0.0),
        has_cnav_isc_l1ca_s: delays.cnav_isc_l1ca_s.is_some(),
        cnav_isc_l1ca_s: delays.cnav_isc_l1ca_s.unwrap_or(0.0),
        has_cnav_isc_l2c_s: delays.cnav_isc_l2c_s.is_some(),
        cnav_isc_l2c_s: delays.cnav_isc_l2c_s.unwrap_or(0.0),
        has_cnav_isc_l5i5_s: delays.cnav_isc_l5i5_s.is_some(),
        cnav_isc_l5i5_s: delays.cnav_isc_l5i5_s.unwrap_or(0.0),
        has_cnav_isc_l5q5_s: delays.cnav_isc_l5q5_s.is_some(),
        cnav_isc_l5q5_s: delays.cnav_isc_l5q5_s.unwrap_or(0.0),
        has_cnav_isc_l1cd_s: delays.cnav_isc_l1cd_s.is_some(),
        cnav_isc_l1cd_s: delays.cnav_isc_l1cd_s.unwrap_or(0.0),
        has_cnav_isc_l1cp_s: delays.cnav_isc_l1cp_s.is_some(),
        cnav_isc_l1cp_s: delays.cnav_isc_l1cp_s.unwrap_or(0.0),
    }
}

fn broadcast_cnav_parameters_to_c(
    cnav: Option<sidereon_core::rinex::nav::CnavParameters>,
) -> SidereonBroadcastCnavParameters {
    match cnav {
        Some(cnav) => SidereonBroadcastCnavParameters {
            present: true,
            adot_m_s: cnav.adot_m_s,
            delta_n0_dot_rad_s2: cnav.delta_n0_dot_rad_s2,
            top: SidereonGnssWeekTow {
                system: time_scale_to_c_code(cnav.top.system),
                week: cnav.top.week,
                tow_s: cnav.top.tow_s,
            },
            ura_ed_index: cnav.ura_ed_index,
            ura_ned0_index: cnav.ura_ned0_index,
            ura_ned1_index: cnav.ura_ned1_index,
            ura_ned2_index: cnav.ura_ned2_index,
            transmission_time_sow: cnav.transmission_time_sow,
            has_flags: cnav.flags.is_some(),
            flags: cnav.flags.unwrap_or(0),
        },
        None => empty_broadcast_cnav_parameters(),
    }
}

pub(crate) fn broadcast_record_to_c_full(
    record: &sidereon_core::rinex::nav::BroadcastRecord,
) -> SidereonBroadcastRecord {
    SidereonBroadcastRecord {
        sat_id: satellite_token(record.satellite_id),
        message: nav_message_to_c(record.message),
        has_issue: record.issue_of_data.is_some(),
        issue: record.issue_of_data.map_or(0, |issue| issue.issue),
        issue_message: record
            .issue_of_data
            .map_or(0, |issue| nav_message_to_c(issue.message)),
        week: record.week,
        toe: SidereonGnssWeekTow {
            system: time_scale_to_c_code(record.toe.system),
            week: record.toe.week,
            tow_s: record.toe.tow_s,
        },
        toc: SidereonGnssWeekTow {
            system: time_scale_to_c_code(record.toc.system),
            week: record.toc.week,
            tow_s: record.toc.tow_s,
        },
        elements: SidereonKeplerianElements {
            sqrt_a: record.elements.sqrt_a,
            e: record.elements.e,
            m0: record.elements.m0,
            delta_n: record.elements.delta_n,
            omega0: record.elements.omega0,
            i0: record.elements.i0,
            omega: record.elements.omega,
            omega_dot: record.elements.omega_dot,
            idot: record.elements.idot,
            cuc: record.elements.cuc,
            cus: record.elements.cus,
            crc: record.elements.crc,
            crs: record.elements.crs,
            cic: record.elements.cic,
            cis: record.elements.cis,
            toe_sow: record.elements.toe_sow,
        },
        clock: SidereonClockPolynomial {
            af0: record.clock.af0,
            af1: record.clock.af1,
            af2: record.clock.af2,
            toc_sow: record.clock.toc_sow,
        },
        group_delays: broadcast_group_delays_to_c(&record.group_delays),
        cnav: broadcast_cnav_parameters_to_c(record.cnav),
        sv_health: record.sv_health,
        has_sv_accuracy_m: record.sv_accuracy_m.is_some(),
        sv_accuracy_m: record.sv_accuracy_m.unwrap_or(0.0),
        has_fit_interval_s: record.fit_interval_s.is_some(),
        fit_interval_s: record.fit_interval_s.unwrap_or(0.0),
        stated: stated_nav_fields_to_c(&record.stated),
    }
}

fn stated_nav_fields_to_c(
    stated: &sidereon_core::rinex::nav::StatedNavFields,
) -> SidereonStatedNavFields {
    SidereonStatedNavFields {
        has_orbit5_field2: stated.orbit5_field2.is_some(),
        orbit5_field2: stated.orbit5_field2.unwrap_or(0.0),
        has_orbit5_field4: stated.orbit5_field4.is_some(),
        orbit5_field4: stated.orbit5_field4.unwrap_or(0.0),
        has_orbit6_field4: stated.orbit6_field4.is_some(),
        orbit6_field4: stated.orbit6_field4.unwrap_or(0.0),
        has_transmission_time_sow: stated.transmission_time_sow.is_some(),
        transmission_time_sow: stated.transmission_time_sow.unwrap_or(0.0),
        has_orbit7_field2: stated.orbit7_field2.is_some(),
        orbit7_field2: stated.orbit7_field2.unwrap_or(0.0),
        has_orbit7_field3: stated.orbit7_field3.is_some(),
        orbit7_field3: stated.orbit7_field3.unwrap_or(0.0),
        has_orbit7_field4: stated.orbit7_field4.is_some(),
        orbit7_field4: stated.orbit7_field4.unwrap_or(0.0),
    }
}

fn stated_nav_fields_from_c(
    stated: &SidereonStatedNavFields,
) -> sidereon_core::rinex::nav::StatedNavFields {
    sidereon_core::rinex::nav::StatedNavFields {
        orbit5_field2: stated.has_orbit5_field2.then_some(stated.orbit5_field2),
        orbit5_field4: stated.has_orbit5_field4.then_some(stated.orbit5_field4),
        orbit6_field4: stated.has_orbit6_field4.then_some(stated.orbit6_field4),
        transmission_time_sow: stated
            .has_transmission_time_sow
            .then_some(stated.transmission_time_sow),
        orbit7_field2: stated.has_orbit7_field2.then_some(stated.orbit7_field2),
        orbit7_field3: stated.has_orbit7_field3.then_some(stated.orbit7_field3),
        orbit7_field4: stated.has_orbit7_field4.then_some(stated.orbit7_field4),
    }
}

fn empty_stated_nav_fields() -> SidereonStatedNavFields {
    stated_nav_fields_to_c(&sidereon_core::rinex::nav::StatedNavFields::default())
}

pub(crate) fn glonass_record_to_c(
    record: &sidereon_core::rinex::nav::GlonassRecord,
) -> SidereonGlonassRecord {
    SidereonGlonassRecord {
        sat_id: satellite_token(record.satellite_id),
        toe_utc_j2000_s: record.toe_utc_j2000_s,
        pos_m: record.pos_m,
        vel_m_s: record.vel_m_s,
        acc_m_s2: record.acc_m_s2,
        clk_bias: record.clk_bias,
        gamma_n: record.gamma_n,
        sv_health: record.sv_health,
        freq_channel: record.freq_channel,
        epoch_utc_j2000_s: record.epoch_utc_j2000_s,
        stated_freq_channel: record.stated_freq_channel,
        has_message_frame_time_s: record.message_frame_time_s.is_some(),
        message_frame_time_s: record.message_frame_time_s.unwrap_or(0.0),
        has_age_days: record.age_days.is_some(),
        age_days: record.age_days.unwrap_or(0.0),
        has_status_flags: record.status_flags.is_some(),
        status_flags: record.status_flags.unwrap_or(0.0),
        has_l1_l2_group_delay_field_s: record.l1_l2_group_delay_field_s.is_some(),
        l1_l2_group_delay_field_s: record.l1_l2_group_delay_field_s.unwrap_or(0.0),
        has_urai: record.urai.is_some(),
        urai: record.urai.unwrap_or(0.0),
        has_health_flags: record.health_flags.is_some(),
        health_flags: record.health_flags.unwrap_or(0.0),
    }
}

pub(crate) fn iono_corrections_to_c(
    iono: &sidereon_core::rinex::nav::IonoCorrections,
) -> SidereonIonoCorrections {
    let klobuchar = |value: Option<sidereon_core::rinex::nav::KlobucharAlphaBeta>| {
        value
            .map(|value| SidereonKlobucharAlphaBeta {
                present: true,
                alpha: value.alpha,
                beta: value.beta,
            })
            .unwrap_or_else(empty_klobuchar_alpha_beta)
    };
    let galileo = iono
        .galileo
        .map(|value| SidereonGalileoNequickCoeffs {
            present: true,
            ai0: value.ai0,
            ai1: value.ai1,
            ai2: value.ai2,
        })
        .unwrap_or_else(empty_galileo_nequick_coeffs);
    SidereonIonoCorrections {
        gps: klobuchar(iono.gps),
        beidou: klobuchar(iono.beidou),
        galileo,
        has_galileo_disturbance_flags: iono.galileo_disturbance_flags.is_some(),
        galileo_disturbance_flags: iono.galileo_disturbance_flags.unwrap_or(0.0),
        qzss: klobuchar(iono.qzss),
        navic: klobuchar(iono.navic),
        has_beidou_bdgim: iono.beidou_bdgim.is_some(),
        beidou_bdgim: iono.beidou_bdgim.unwrap_or([0.0; 9]),
    }
}

fn empty_broadcast_cnav_parameters() -> SidereonBroadcastCnavParameters {
    SidereonBroadcastCnavParameters {
        present: false,
        adot_m_s: 0.0,
        delta_n0_dot_rad_s2: 0.0,
        top: SidereonGnssWeekTow {
            system: SidereonTimeScale::Gpst as u32,
            week: 0,
            tow_s: 0.0,
        },
        ura_ed_index: 0,
        ura_ned0_index: 0,
        ura_ned1_index: 0,
        ura_ned2_index: 0,
        transmission_time_sow: 0.0,
        has_flags: false,
        flags: 0,
    }
}

fn empty_broadcast_group_delays() -> SidereonBroadcastGroupDelays {
    SidereonBroadcastGroupDelays {
        has_gps_tgd_s: false,
        gps_tgd_s: 0.0,
        has_galileo_bgd_e5a_e1_s: false,
        galileo_bgd_e5a_e1_s: 0.0,
        has_galileo_bgd_e5b_e1_s: false,
        galileo_bgd_e5b_e1_s: 0.0,
        has_beidou_tgd1_s: false,
        beidou_tgd1_s: 0.0,
        has_beidou_tgd2_s: false,
        beidou_tgd2_s: 0.0,
        has_cnav_isc_l1ca_s: false,
        cnav_isc_l1ca_s: 0.0,
        has_cnav_isc_l2c_s: false,
        cnav_isc_l2c_s: 0.0,
        has_cnav_isc_l5i5_s: false,
        cnav_isc_l5i5_s: 0.0,
        has_cnav_isc_l5q5_s: false,
        cnav_isc_l5q5_s: 0.0,
        has_cnav_isc_l1cd_s: false,
        cnav_isc_l1cd_s: 0.0,
        has_cnav_isc_l1cp_s: false,
        cnav_isc_l1cp_s: 0.0,
    }
}

fn empty_klobuchar_alpha_beta() -> SidereonKlobucharAlphaBeta {
    SidereonKlobucharAlphaBeta {
        present: false,
        alpha: [0.0; 4],
        beta: [0.0; 4],
    }
}

fn empty_galileo_nequick_coeffs() -> SidereonGalileoNequickCoeffs {
    SidereonGalileoNequickCoeffs {
        present: false,
        ai0: 0.0,
        ai1: 0.0,
        ai2: 0.0,
    }
}

pub(crate) fn empty_iono_corrections() -> SidereonIonoCorrections {
    SidereonIonoCorrections {
        gps: empty_klobuchar_alpha_beta(),
        beidou: empty_klobuchar_alpha_beta(),
        galileo: empty_galileo_nequick_coeffs(),
        has_galileo_disturbance_flags: false,
        galileo_disturbance_flags: 0.0,
        qzss: empty_klobuchar_alpha_beta(),
        navic: empty_klobuchar_alpha_beta(),
        has_beidou_bdgim: false,
        beidou_bdgim: [0.0; 9],
    }
}

pub(crate) fn broadcast_group_delays_from_c(
    delays: &SidereonBroadcastGroupDelays,
) -> sidereon_core::rinex::nav::BroadcastGroupDelays {
    sidereon_core::rinex::nav::BroadcastGroupDelays {
        gps_tgd_s: delays.has_gps_tgd_s.then_some(delays.gps_tgd_s),
        galileo_bgd_e5a_e1_s: delays
            .has_galileo_bgd_e5a_e1_s
            .then_some(delays.galileo_bgd_e5a_e1_s),
        galileo_bgd_e5b_e1_s: delays
            .has_galileo_bgd_e5b_e1_s
            .then_some(delays.galileo_bgd_e5b_e1_s),
        beidou_tgd1_s: delays.has_beidou_tgd1_s.then_some(delays.beidou_tgd1_s),
        beidou_tgd2_s: delays.has_beidou_tgd2_s.then_some(delays.beidou_tgd2_s),
        cnav_isc_l1ca_s: delays.has_cnav_isc_l1ca_s.then_some(delays.cnav_isc_l1ca_s),
        cnav_isc_l2c_s: delays.has_cnav_isc_l2c_s.then_some(delays.cnav_isc_l2c_s),
        cnav_isc_l5i5_s: delays.has_cnav_isc_l5i5_s.then_some(delays.cnav_isc_l5i5_s),
        cnav_isc_l5q5_s: delays.has_cnav_isc_l5q5_s.then_some(delays.cnav_isc_l5q5_s),
        cnav_isc_l1cd_s: delays.has_cnav_isc_l1cd_s.then_some(delays.cnav_isc_l1cd_s),
        cnav_isc_l1cp_s: delays.has_cnav_isc_l1cp_s.then_some(delays.cnav_isc_l1cp_s),
    }
}

fn broadcast_cnav_parameters_from_c(
    fn_name: &str,
    cnav: &SidereonBroadcastCnavParameters,
) -> Result<Option<sidereon_core::rinex::nav::CnavParameters>, SidereonStatus> {
    if !cnav.present {
        return Ok(None);
    }
    let top = gnss_week_tow_from_c(fn_name, &cnav.top)?;
    Ok(Some(sidereon_core::rinex::nav::CnavParameters {
        adot_m_s: cnav.adot_m_s,
        delta_n0_dot_rad_s2: cnav.delta_n0_dot_rad_s2,
        top,
        ura_ed_index: cnav.ura_ed_index,
        ura_ned0_index: cnav.ura_ned0_index,
        ura_ned1_index: cnav.ura_ned1_index,
        ura_ned2_index: cnav.ura_ned2_index,
        transmission_time_sow: cnav.transmission_time_sow,
        flags: cnav.has_flags.then_some(cnav.flags),
    }))
}

pub(crate) fn broadcast_record_from_c(
    fn_name: &str,
    record: &SidereonBroadcastRecord,
) -> Result<sidereon_core::rinex::nav::BroadcastRecord, SidereonStatus> {
    let sat_text = fixed_c_token_to_string(fn_name, "record.sat_id.bytes", &record.sat_id.bytes)?;
    let satellite_id = GnssSatelliteId::from_str(&sat_text).map_err(|_| {
        set_last_error(format!("{fn_name}: invalid satellite token: {sat_text}"));
        SidereonStatus::InvalidToken
    })?;
    let message = nav_message_from_c(fn_name, record.message)?;
    let issue_of_data = if record.has_issue {
        Some(sidereon_core::ephemeris::BroadcastIssue {
            issue: record.issue,
            message: nav_message_from_c(fn_name, record.issue_message)?,
        })
    } else {
        None
    };
    let toe = gnss_week_tow_from_c(fn_name, &record.toe)?;
    let toc = gnss_week_tow_from_c(fn_name, &record.toc)?;
    let cnav = broadcast_cnav_parameters_from_c(fn_name, &record.cnav)?;
    Ok(sidereon_core::rinex::nav::BroadcastRecord {
        satellite_id,
        message,
        issue_of_data,
        week: record.week,
        toe,
        toc,
        elements: record.elements.to_core(),
        clock: record.clock.to_core(),
        group_delays: broadcast_group_delays_from_c(&record.group_delays),
        cnav,
        sv_health: record.sv_health,
        sv_accuracy_m: record.has_sv_accuracy_m.then_some(record.sv_accuracy_m),
        fit_interval_s: record.has_fit_interval_s.then_some(record.fit_interval_s),
        stated: stated_nav_fields_from_c(&record.stated),
    })
}

#[cfg(test)]
mod lnav_word_tests {
    use super::*;

    fn set_bits(bits: &mut [u8], offset: usize, width: usize, value: u64) {
        for index in 0..width {
            bits[offset + index] = ((value >> (width - index - 1)) & 1) as u8;
        }
    }

    #[test]
    fn lnav_routes_extract_how_fields_and_reject_wrong_lengths() {
        let mut how = [0u8; 30];
        set_bits(&mut how, 0, 17, 12_345);
        set_bits(&mut how, 19, 3, 5);
        let mut tow = 0;
        let mut subframe_id = 0;
        assert_eq!(
            unsafe { sidereon_lnav_tow(how.as_ptr(), how.len(), &mut tow) },
            SidereonStatus::Ok
        );
        assert_eq!(tow, 12_345);
        assert_eq!(
            unsafe { sidereon_lnav_subframe_id(how.as_ptr(), how.len(), &mut subframe_id) },
            SidereonStatus::Ok
        );
        assert_eq!(subframe_id, 5);

        let mut subframe = vec![0u8; 300];
        subframe[30..60].copy_from_slice(&how);
        assert_eq!(
            unsafe { sidereon_lnav_tow(subframe.as_ptr(), subframe.len(), &mut tow) },
            SidereonStatus::Ok
        );
        assert_eq!(tow, 12_345);
        assert_eq!(
            unsafe {
                sidereon_lnav_subframe_id(subframe.as_ptr(), subframe.len(), &mut subframe_id)
            },
            SidereonStatus::Ok
        );
        assert_eq!(subframe_id, 5);

        // The HOW fields read back as written (set_bits above); sidereon-core
        // reads a 29-byte slice as no HOW word.
        let malformed = [0u8; 29];
        assert_eq!(sidereon_core::navigation::lnav::tow(&malformed), None);
        assert_eq!(
            unsafe { sidereon_lnav_tow(malformed.as_ptr(), malformed.len(), &mut tow) },
            SidereonStatus::InvalidArgument
        );
    }

    #[test]
    fn lnav_routes_restore_complemented_full_subframe_how() {
        let mut source_how = [0u8; 30];
        set_bits(&mut source_how, 0, 17, 54_321);
        set_bits(&mut source_how, 19, 3, 1);

        let mut subframe = [0u8; 300];
        subframe[29] = 1;
        for (transmitted, source) in subframe[30..54].iter_mut().zip(source_how[..24].iter()) {
            *transmitted = source ^ 1;
        }
        subframe[54..60].copy_from_slice(&source_how[24..30]);

        let mut tow = 0;
        let mut subframe_id = 0;
        assert_eq!(
            unsafe { sidereon_lnav_tow(subframe.as_ptr(), subframe.len(), &mut tow) },
            SidereonStatus::Ok
        );
        assert_eq!(tow, 54_321);
        assert_eq!(
            unsafe {
                sidereon_lnav_subframe_id(subframe.as_ptr(), subframe.len(), &mut subframe_id)
            },
            SidereonStatus::Ok
        );
        assert_eq!(subframe_id, 1);
    }

    #[test]
    fn lnav_routes_preserve_parity_dependency_bits_and_validity() {
        use sidereon_core::navigation::lnav::{parity, parity_valid};
        let source = [0u8; 24];
        let mut parity_bits = [0u8; 6];
        assert_eq!(
            unsafe {
                sidereon_lnav_parity(
                    source.as_ptr(),
                    source.len(),
                    0,
                    0,
                    parity_bits.as_mut_ptr(),
                    parity_bits.len(),
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(parity_bits, parity(&source, 0, 0).expect("core parity"));

        assert_eq!(
            unsafe {
                sidereon_lnav_parity(
                    source.as_ptr(),
                    source.len(),
                    1,
                    0,
                    parity_bits.as_mut_ptr(),
                    parity_bits.len(),
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(parity_bits, parity(&source, 1, 0).expect("core parity"));
        let mut word = [0u8; 30];
        word[24..].copy_from_slice(&parity_bits);
        let mut valid = false;
        assert_eq!(
            unsafe { sidereon_lnav_parity_valid(word.as_ptr(), word.len(), 1, 0, &mut valid) },
            SidereonStatus::Ok
        );
        assert_eq!(valid, parity_valid(&word, 1, 0));
        word[0] = 1;
        assert_eq!(
            unsafe { sidereon_lnav_parity_valid(word.as_ptr(), word.len(), 1, 0, &mut valid) },
            SidereonStatus::Ok
        );
        assert_eq!(valid, parity_valid(&word, 1, 0));

        let source_transmitted = [1u8; 24];
        assert_eq!(
            unsafe {
                sidereon_lnav_parity(
                    source.as_ptr(),
                    source.len(),
                    1,
                    1,
                    parity_bits.as_mut_ptr(),
                    parity_bits.len(),
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(parity_bits, parity(&source, 1, 1).expect("core parity"));
        word[..24].copy_from_slice(&source_transmitted);
        word[24..].copy_from_slice(&parity_bits);
        assert_eq!(
            unsafe { sidereon_lnav_parity_valid(word.as_ptr(), word.len(), 1, 1, &mut valid) },
            SidereonStatus::Ok
        );
        assert_eq!(valid, parity_valid(&word, 1, 1));

        let short_source = [0u8; 23];
        assert!(parity(&short_source, 0, 0).is_err());
        assert_eq!(
            unsafe {
                sidereon_lnav_parity(
                    short_source.as_ptr(),
                    short_source.len(),
                    0,
                    0,
                    parity_bits.as_mut_ptr(),
                    parity_bits.len(),
                )
            },
            SidereonStatus::InvalidArgument
        );
        assert_eq!(
            unsafe {
                sidereon_lnav_parity_valid(
                    short_source.as_ptr(),
                    short_source.len(),
                    0,
                    0,
                    &mut valid,
                )
            },
            SidereonStatus::InvalidArgument
        );
    }

    #[test]
    fn broadcast_time_scale_and_split_epoch_velocity_match_core() {
        use sidereon_core::astro::time::ExactEpoch;
        use sidereon_core::observables::ObservableEphemerisSource as CoreObservableSource;
        use sidereon_core::positioning::{
            EphemerisSource as CoreEphemerisSource,
            RinexSppAssemblySource as CoreRinexSppAssemblySource,
        };
        use sidereon_core::sbas::IssueAwareBroadcast as CoreIssueAwareBroadcast;

        let nav_bytes = include_bytes!("../tests/fixtures/nav/ESBC00DNK_R_20201770000_01D_MN.rnx");
        let mut handle = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_broadcast_ephemeris_parse_nav(
                    nav_bytes.as_ptr(),
                    nav_bytes.len(),
                    &mut handle,
                )
            },
            SidereonStatus::Ok
        );
        let nav = unsafe { &*handle };

        let mut has_scale = false;
        let mut scale_code = 999u32;
        assert_eq!(
            unsafe { sidereon_broadcast_query_time_scale(handle, &mut has_scale, &mut scale_code) },
            SidereonStatus::Ok
        );
        let core_query_scale = CoreEphemerisSource::query_time_scale(nav.inner.as_ref());
        assert_eq!(has_scale, core_query_scale.is_some());
        assert_eq!(
            scale_code,
            time_scale_to_c_code(core_query_scale.expect("broadcast query scale"))
        );

        let mut has_rx_scale = false;
        let mut rx_scale_code = 999u32;
        assert_eq!(
            unsafe {
                sidereon_broadcast_rinex_spp_receive_time_scale(
                    handle,
                    &mut has_rx_scale,
                    &mut rx_scale_code,
                )
            },
            SidereonStatus::Ok
        );
        let core_rx_scale =
            CoreRinexSppAssemblySource::rinex_spp_receive_time_scale(nav.inner.as_ref());
        assert_eq!(has_rx_scale, core_rx_scale.is_some());
        assert_eq!(
            rx_scale_code,
            time_scale_to_c_code(core_rx_scale.expect("broadcast rinex rx scale"))
        );

        let sat: GnssSatelliteId = "G01".parse().expect("G01");
        let rec = nav
            .inner
            .records()
            .iter()
            .find(|r| r.satellite_id == sat && r.issue_of_data.is_some())
            .expect("G01 broadcast record");
        let iode = rec.issue_of_data.expect("issue").issue as u8;
        let selection_s = 646_329_600.0;
        let tx_query = ExactEpoch::from_binary_j2000_seconds(646_329_599.0)
            .expect("tx base")
            .checked_add_binary_seconds(0.925_123_456)
            .expect("tx query");
        let rx_query = ExactEpoch::from_binary_j2000_seconds(646_329_600.0).expect("rx query");
        let tx_handle = SidereonExactEpochQuery {
            inner: tx_query.clone(),
        };
        let rx_handle = SidereonExactEpochQuery {
            inner: rx_query.clone(),
        };

        let core_vel_selected = CoreObservableSource::velocity_selected_at_epoch_query(
            nav.inner.as_ref(),
            sat,
            &tx_query,
            selection_s,
        )
        .expect("core velocity_selected_at_epoch_query");
        let mut got_vel = [0.0; 3];
        assert_eq!(
            unsafe {
                sidereon_broadcast_velocity_selected_at_epoch_query(
                    handle,
                    c"G01".as_ptr(),
                    &tx_handle,
                    selection_s,
                    got_vel.as_mut_ptr(),
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(
            got_vel.map(f64::to_bits),
            core_vel_selected.map(f64::to_bits)
        );

        for maybe_iode in [None, Some(iode)] {
            let core_rec_vel = CoreIssueAwareBroadcast::record_velocity_at_epoch_query(
                nav.inner.as_ref(),
                sat,
                maybe_iode,
                &tx_query,
                &rx_query,
            )
            .expect("core record_velocity_at_epoch_query");
            let mut got_rec_vel = [0.0; 3];
            assert_eq!(
                unsafe {
                    sidereon_broadcast_record_velocity_at_epoch_queries(
                        handle,
                        c"G01".as_ptr(),
                        maybe_iode.is_some(),
                        maybe_iode.unwrap_or(0),
                        &tx_handle,
                        &rx_handle,
                        got_rec_vel.as_mut_ptr(),
                    )
                },
                SidereonStatus::Ok
            );
            assert_eq!(
                got_rec_vel.map(f64::to_bits),
                core_rec_vel.map(f64::to_bits)
            );
        }

        // Missing IODE maps to SidereonStatus::Solve with Observables engine error.
        let missing_iode = iode.wrapping_add(17);
        assert!(CoreIssueAwareBroadcast::record_velocity_at_epoch_query(
            nav.inner.as_ref(),
            sat,
            Some(missing_iode),
            &tx_query,
            &rx_query,
        )
        .is_err());
        let mut err_vel = [1.0; 3];
        assert_eq!(
            unsafe {
                sidereon_broadcast_record_velocity_at_epoch_queries(
                    handle,
                    c"G01".as_ptr(),
                    true,
                    missing_iode,
                    &tx_handle,
                    &rx_handle,
                    err_vel.as_mut_ptr(),
                )
            },
            SidereonStatus::Solve
        );
        assert_eq!(err_vel, [0.0; 3]);

        unsafe { sidereon_broadcast_ephemeris_free(handle) };
    }
}

use sidereon_core::rinex::nav::{BeidouSppSignal, BroadcastSelectionPolicy};

#[repr(u32)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub enum SidereonBroadcastSelectionPolicy {
    RtklibNearestReference = 0,
    LatestUsable = 1,
}

#[repr(u32)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub enum SidereonBeidouSppSignal {
    B1i = 0,
    B2i = 1,
    B3i = 2,
    B1c = 3,
    B1cData = 4,
    B1cPilot = 5,
    B2aData = 6,
    B2aPilot = 7,
    B2bI = 8,
}

#[repr(C)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub struct SidereonBroadcastOptionsV1 {
    /// SidereonBroadcastSelectionPolicy code.
    pub selection_policy: u32,
    /// SidereonBeidouSppSignal codes for the dual-frequency combination.
    pub beidou_first: u32,
    pub beidou_second: u32,
}

#[no_mangle]
pub extern "C" fn sidereon_broadcast_options_v1_default() -> SidereonBroadcastOptionsV1 {
    SidereonBroadcastOptionsV1 {
        selection_policy: match BroadcastSelectionPolicy::default() {
            BroadcastSelectionPolicy::LatestUsable => {
                SidereonBroadcastSelectionPolicy::LatestUsable as u32
            }
            _ => SidereonBroadcastSelectionPolicy::RtklibNearestReference as u32,
        },
        beidou_first: SidereonBeidouSppSignal::B1i as u32,
        beidou_second: SidereonBeidouSppSignal::B3i as u32,
    }
}

pub(crate) fn beidou_signal(op: &str, code: u32) -> Result<BeidouSppSignal, SidereonStatus> {
    match code {
        0 => Ok(BeidouSppSignal::B1i),
        1 => Ok(BeidouSppSignal::B2i),
        2 => Ok(BeidouSppSignal::B3i),
        3 => Ok(BeidouSppSignal::B1c),
        4 => Ok(BeidouSppSignal::B1cData),
        5 => Ok(BeidouSppSignal::B1cPilot),
        6 => Ok(BeidouSppSignal::B2aData),
        7 => Ok(BeidouSppSignal::B2aPilot),
        8 => Ok(BeidouSppSignal::B2bI),
        _ => Err(extra_invalid_arg(op, "invalid BeiDou signal")),
    }
}

/// Apply a selection policy and BeiDou carrier pair. Existing source handles
/// sharing the underlying navigation store retain their original configuration.
#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_ephemeris_set_options_v1(
    broadcast: *mut SidereonBroadcastEphemeris,
    options: *const SidereonBroadcastOptionsV1,
) -> SidereonStatus {
    const OP: &str = "sidereon_broadcast_ephemeris_set_options_v1";
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let options = *c_try!(require_ref(options, OP, "options"));
        let broadcast = c_try!(require_mut(broadcast, OP, "broadcast"));
        let policy = match options.selection_policy {
            0 => BroadcastSelectionPolicy::RtklibNearestReference,
            1 => BroadcastSelectionPolicy::LatestUsable,
            _ => return extra_invalid_arg(OP, "invalid broadcast selection policy"),
        };
        let first = c_try!(beidou_signal(OP, options.beidou_first));
        let second = c_try!(beidou_signal(OP, options.beidou_second));
        if let Some(inner) = Arc::get_mut(&mut broadcast.inner) {
            c_try!(inner
                .set_beidou_spp_signals(first, second)
                .map_err(|e| extra_invalid_arg(OP, e)));
            inner.set_selection_policy(policy);
        } else {
            let mut inner = c_try!(rebuild_broadcast_inner(OP, broadcast));
            c_try!(inner
                .set_beidou_spp_signals(first, second)
                .map_err(|e| extra_invalid_arg(OP, e)));
            inner.set_selection_policy(policy);
            broadcast.inner = Arc::new(inner);
        }
        broadcast.beidou_signals = (first, second);
        SidereonStatus::Ok
    })
}

/// One delay for a selected BeiDou code, and the combined delay for a
/// two-carrier ionosphere-free pseudorange.
#[repr(C)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub struct SidereonBeidouGroupDelay {
    pub first_delay_m: f64,
    pub second_delay_m: f64,
    pub first_frequency_hz: f64,
    pub second_frequency_hz: f64,
    pub has_ionosphere_free_delay: u8,
    pub ionosphere_free_delay_m: f64,
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_beidou_group_delays(
    delays: *const SidereonBroadcastGroupDelays,
    first: u32,
    second: u32,
    out: *mut SidereonBeidouGroupDelay,
) -> SidereonStatus {
    const OP: &str = "sidereon_broadcast_beidou_group_delays";
    clear_outputs!([out], [delays]);
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let delays = broadcast_group_delays_from_c(c_try!(require_ref(delays, OP, "delays")));
        let first = c_try!(beidou_signal(OP, first));
        let second = c_try!(beidou_signal(OP, second));
        let out = c_try!(require_out(out, OP, "out"));
        let first_delay_m = delays.beidou_code_delay_m(first);
        let second_delay_m = delays.beidou_code_delay_m(second);
        if !first_delay_m.is_finite() || !second_delay_m.is_finite() {
            if !first_delay_m.is_finite() {
                if let Err(err) = delays.try_beidou_code_delay_m(first) {
                    crate::engine_error::record_engine_error(
                        crate::engine_error::SidereonEngineErrorFamily::RinexNav,
                        OP,
                        crate::engine_error::core_error_value(&err),
                    );
                    return extra_invalid_arg(OP, err);
                }
            }
            if !second_delay_m.is_finite() {
                if let Err(err) = delays.try_beidou_code_delay_m(second) {
                    crate::engine_error::record_engine_error(
                        crate::engine_error::SidereonEngineErrorFamily::RinexNav,
                        OP,
                        crate::engine_error::core_error_value(&err),
                    );
                    return extra_invalid_arg(OP, err);
                }
            }
            return extra_invalid_arg(OP, "BeiDou group delay is not finite");
        }
        let combined = delays.beidou_ionosphere_free_delay_m(first, second);
        *out = SidereonBeidouGroupDelay {
            first_delay_m,
            second_delay_m,
            first_frequency_hz: first.frequency_hz(),
            second_frequency_hz: second.frequency_hz(),
            has_ionosphere_free_delay: u8::from(combined.is_some()),
            ionosphere_free_delay_m: combined.unwrap_or(0.0),
        };
        SidereonStatus::Ok
    })
}

/// Form the bias-corrected BeiDou ionosphere-free code using the navigation
/// record selected at a split GPST epoch in seconds since J2000.
#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_beidou_ionosphere_free_code_at(
    broadcast: *const SidereonBroadcastEphemeris,
    satellite: *const c_char,
    receive_whole_j2000_s: i64,
    receive_fraction_s: f64,
    first_m: f64,
    second_m: f64,
    out: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_broadcast_beidou_ionosphere_free_code_at";
    clear_outputs!(
        [out],
        [broadcast],
        [crate::text_ranges(
            crate::MAX_SATELLITE_TOKEN_BYTES,
            [satellite]
        )]
    );
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let broadcast = c_try!(require_ref(broadcast, OP, "broadcast"));
        let satellite = c_try!(parse_satellite_token(OP, satellite));
        let out = c_try!(require_out(out, OP, "out"));
        let epoch =
            sidereon_core::astro::time::RtklibEpoch::new(receive_whole_j2000_s, receive_fraction_s);
        let Some(epoch) = epoch else {
            return extra_invalid_arg(OP, "invalid receive epoch");
        };
        let Some(value) = broadcast
            .inner
            .beidou_ionosphere_free_code_at(satellite, epoch, first_m, second_m)
        else {
            return extra_invalid_arg(OP, "no bias-corrected code for this satellite and epoch");
        };
        *out = value;
        SidereonStatus::Ok
    })
}

/// A broadcast transmission time has independent stated and usable values.
#[repr(C)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub struct SidereonBroadcastTransmissionTime {
    pub satellite: SidereonSatelliteToken,
    /// 0 is Keplerian broadcast, 1 GLONASS, 2 SBAS, 3 system time offset,
    /// and 4 Earth orientation.
    pub record_kind: u32,
    pub record_index: u64,
    pub has_stated: u8,
    pub has_known: u8,
    pub stated_s: f64,
    pub known_s: f64,
}

fn transmission_time(
    satellite: GnssSatelliteId,
    kind: u32,
    index: usize,
    stated: Option<f64>,
    known: Option<f64>,
) -> SidereonBroadcastTransmissionTime {
    SidereonBroadcastTransmissionTime {
        satellite: satellite_token(satellite),
        record_kind: kind,
        record_index: index as u64,
        has_stated: u8::from(stated.is_some()),
        has_known: u8::from(known.is_some()),
        stated_s: stated.unwrap_or(0.0),
        known_s: known.unwrap_or(0.0),
    }
}

/// Copy transmission times in store order within each record kind. Unknown
/// sentinel values are retained in stated_s but have has_known set to zero.
#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_ephemeris_transmission_times(
    broadcast: *const SidereonBroadcastEphemeris,
    out: *mut SidereonBroadcastTransmissionTime,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_broadcast_ephemeris_transmission_times";
    clear_outputs!([out_written, out_required; out => len], [broadcast]);
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let store = &c_try!(require_ref(broadcast, OP, "broadcast")).inner;
        let rows: Vec<_> = store
            .records()
            .iter()
            .enumerate()
            .map(|(i, row)| {
                let stated = row
                    .cnav
                    .map(|c| c.transmission_time_sow)
                    .or(row.stated.transmission_time_sow);
                transmission_time(row.satellite_id, 0, i, stated, row.transmission_time_sow())
            })
            .chain(store.glonass_records().iter().enumerate().map(|(i, row)| {
                transmission_time(
                    row.satellite_id,
                    1,
                    i,
                    row.message_frame_time_s,
                    row.known_message_frame_time_s(),
                )
            }))
            .chain(store.sbas_records().iter().enumerate().map(|(i, row)| {
                transmission_time(
                    row.satellite_id,
                    2,
                    i,
                    row.message_frame_time_s,
                    row.known_message_frame_time_s(),
                )
            }))
            .collect();
        c_try!(copy_prefix_to_c(
            OP,
            "out",
            &rows,
            out,
            len,
            out_written,
            out_required
        ));
        SidereonStatus::Ok
    })
}

#[test]
fn broadcast_beidou_group_delays_match_engine() {
    let mut delays: SidereonBroadcastGroupDelays = unsafe { std::mem::zeroed() };
    delays.has_beidou_tgd1_s = true;
    delays.beidou_tgd1_s = -2.346e-9;
    delays.has_beidou_tgd2_s = true;
    delays.beidou_tgd2_s = 4.09e-9;
    let engine = broadcast_group_delays_from_c(&delays);
    let mut out = std::mem::MaybeUninit::uninit();
    assert_eq!(
        unsafe { sidereon_broadcast_beidou_group_delays(&delays, 0, 1, out.as_mut_ptr()) },
        SidereonStatus::Ok
    );
    let out = unsafe { out.assume_init() };
    assert_eq!(
        out.first_delay_m.to_bits(),
        engine.beidou_code_delay_m(BeidouSppSignal::B1i).to_bits()
    );
    assert_eq!(
        out.ionosphere_free_delay_m.to_bits(),
        engine
            .beidou_ionosphere_free_delay_m(BeidouSppSignal::B1i, BeidouSppSignal::B2i)
            .unwrap()
            .to_bits(),
    );
}

/// Read the transmission times of RINEX 4 system time offset and Earth
/// orientation frames, in original file order. Record indices refer to body
/// entries, including entries of other kinds. Stated sentinel values are kept.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rinex_nav_frame_transmission_times(
    data: *const u8,
    data_len: usize,
    out: *mut SidereonBroadcastTransmissionTime,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_rinex_nav_frame_transmission_times";
    clear_outputs!([out_written, out_required; out => len], [data => data_len]);
    use sidereon_core::rinex::nav::{parse_nav_file, NavItem};
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let bytes = c_try!(require_slice(data, data_len, OP, "data"));
        let text = c_try!(str::from_utf8(bytes).map_err(|e| extra_invalid_arg(OP, e)));
        let file = c_try!(parse_nav_file(text).map_err(|e| {
            crate::engine_error::record_engine_error(
                crate::engine_error::SidereonEngineErrorFamily::Facade,
                OP,
                crate::engine_error::facade_error_value(&sidereon::Error::RinexNav(e.clone())),
            );
            extra_invalid_arg(OP, e)
        }));
        let rows: Vec<_> = file
            .entries
            .iter()
            .enumerate()
            .filter_map(|(index, entry)| match &entry.item {
                NavItem::SystemTimeOffset(row) => Some(transmission_time(
                    row.satellite_id,
                    3,
                    index,
                    Some(row.transmission_time_sow),
                    row.known_transmission_time_sow(),
                )),
                NavItem::EarthOrientation(row) => Some(transmission_time(
                    row.satellite_id,
                    4,
                    index,
                    Some(row.transmission_time_sow),
                    row.known_transmission_time_sow(),
                )),
                _ => None,
            })
            .collect();
        c_try!(copy_prefix_to_c(
            OP,
            "out",
            &rows,
            out,
            len,
            out_written,
            out_required
        ));
        SidereonStatus::Ok
    })
}

#[test]
fn rinex_nav_frame_transmission_times_records_nav_parse_error_and_clears_stale_state() {
    let invalid =
        b"     4.00           N: GNSS NAV DATA    M: MIXED            RINEX VERSION / TYPE\n";
    let (mut written, mut required) = (9, 9);
    unsafe {
        assert_eq!(
            sidereon_rinex_nav_frame_transmission_times(
                invalid.as_ptr(),
                invalid.len(),
                ptr::null_mut(),
                0,
                &mut written,
                &mut required
            ),
            SidereonStatus::InvalidArgument
        );
        assert_eq!((written, required), (0, 0));
        let (info, payload) = crate::engine_error::snapshot_engine_error_for_test().unwrap();
        assert_eq!(
            info.family,
            crate::engine_error::SidereonEngineErrorFamily::Facade
        );
        let detail: serde_json::Value = serde_json::from_str(&payload).unwrap();
        assert_eq!(detail["error"]["kind"], "rinex_nav");
        assert_eq!(
            detail["error"]["fields"]["cause"]["kind"],
            "missing_header_end"
        );

        // Subsequent invalid-arg call clears stale engine error.
        let mut out = std::mem::MaybeUninit::uninit();
        assert_eq!(
            sidereon_broadcast_beidou_group_delays(ptr::null(), 0, 1, out.as_mut_ptr()),
            SidereonStatus::NullPointer
        );
        assert!(crate::engine_error::snapshot_engine_error_for_test().is_none());
    }
}

#[test]
fn broadcast_options_beidou_if_code_and_transmission_times_match_engine() {
    let nav_text = include_str!("../tests/fixtures/nav/ESBC00DNK_R_20201770000_01D_MN.rnx");
    let mut core_store = BroadcastEphemeris::from_nav(nav_text).unwrap();
    core_store
        .set_beidou_spp_signals(BeidouSppSignal::B1i, BeidouSppSignal::B2i)
        .unwrap();
    core_store.set_selection_policy(BroadcastSelectionPolicy::LatestUsable);

    let mut handle = ptr::null_mut();
    unsafe {
        assert_eq!(
            sidereon_broadcast_ephemeris_parse_nav(nav_text.as_ptr(), nav_text.len(), &mut handle),
            SidereonStatus::Ok
        );
        let opts = SidereonBroadcastOptionsV1 {
            selection_policy: SidereonBroadcastSelectionPolicy::LatestUsable as u32,
            beidou_first: SidereonBeidouSppSignal::B1i as u32,
            beidou_second: SidereonBeidouSppSignal::B2i as u32,
        };
        assert_eq!(
            sidereon_broadcast_ephemeris_set_options_v1(handle, &opts),
            SidereonStatus::Ok
        );
        assert_eq!(
            (*handle).inner.selection_policy(),
            BroadcastSelectionPolicy::LatestUsable
        );

        // Equal BeiDou carriers refused.
        let bad_opts = SidereonBroadcastOptionsV1 {
            beidou_second: SidereonBeidouSppSignal::B1i as u32,
            ..opts
        };
        assert_eq!(
            sidereon_broadcast_ephemeris_set_options_v1(handle, &bad_opts),
            SidereonStatus::InvalidArgument
        );

        // Find a BeiDou record in ESBC nav and compare beidou_ionosphere_free_code_at bit for bit.
        let bds = core_store
            .records()
            .iter()
            .find(|r| r.satellite_id.system == GnssSystem::BeiDou)
            .expect("ESBC nav contains BeiDou records");
        let sat_c = std::ffi::CString::new(bds.satellite_id.to_string()).unwrap();
        let toe = sidereon_core::astro::time::instant_from_beidou_week_tow(
            bds.toe.week,
            bds.toe.tow_s.floor(),
        )
        .unwrap();
        let whole_s = sidereon_core::astro::time::instant_to_whole_j2000_seconds(toe).unwrap() + 74;
        let frac_s = 0.25;
        let core_epoch = sidereon_core::astro::time::RtklibEpoch::new(whole_s, frac_s).unwrap();
        let p1 = 23_456_789.125;
        let p2 = 23_456_792.625;
        let expected_if = core_store
            .beidou_ionosphere_free_code_at(bds.satellite_id, core_epoch, p1, p2)
            .unwrap();
        let mut actual_if = 0.0;
        assert_eq!(
            sidereon_broadcast_beidou_ionosphere_free_code_at(
                handle,
                sat_c.as_ptr(),
                whole_s,
                frac_s,
                p1,
                p2,
                &mut actual_if
            ),
            SidereonStatus::Ok
        );
        assert_eq!(actual_if.to_bits(), expected_if.to_bits());

        // transmission_times matches every Keplerian, GLONASS, and SBAS record in store order.
        let (mut written, mut required) = (0, 0);
        assert_eq!(
            sidereon_broadcast_ephemeris_transmission_times(
                handle,
                ptr::null_mut(),
                0,
                &mut written,
                &mut required
            ),
            SidereonStatus::Ok
        );
        let expected_len = core_store.records().len()
            + core_store.glonass_records().len()
            + core_store.sbas_records().len();
        assert_eq!((written, required), (0, expected_len));
        let mut rows = vec![std::mem::zeroed::<SidereonBroadcastTransmissionTime>(); required];
        assert_eq!(
            sidereon_broadcast_ephemeris_transmission_times(
                handle,
                rows.as_mut_ptr(),
                rows.len(),
                &mut written,
                &mut required
            ),
            SidereonStatus::Ok
        );
        assert_eq!(written, expected_len);
        for (i, row) in core_store.records().iter().enumerate() {
            assert_eq!(rows[i].record_kind, 0);
            assert_eq!(rows[i].record_index, i as u64);
            let known = row.transmission_time_sow();
            assert_eq!(rows[i].has_known, u8::from(known.is_some()));
            if let Some(val) = known {
                assert_eq!(rows[i].known_s.to_bits(), val.to_bits());
            }
        }
        sidereon_broadcast_ephemeris_free(handle);

        // RINEX 4 STO + EOP frames, including unknown .9999E+09 sentinel.
        let v4_text = concat!(
            "     4.00           N: GNSS NAV DATA    M: MIXED            RINEX VERSION / TYPE\n",
            "                                                            END OF HEADER       \n",
            "> STO G26 LNAV\n",
            "    2022 06 10 19 56 48 GPUT                                  UTC(USNO)         \n",
            "     2.952840000000E+05 9.313225746155E-10 2.664535259100E-15 0.000000000000E+00\n",
            "> EOP G01 CNVX\n",
            "    2020 06 25 00 00 00 1.000000000000E-01 2.000000000000E-03 0.000000000000E+00\n",
            "                        3.000000000000E-01-4.000000000000E-03 0.000000000000E+00\n",
            "     9.999000000000E+08-2.000000000000E-01 5.000000000000E-04 0.000000000000E+00\n",
        );
        let mut frame_rows = [std::mem::zeroed::<SidereonBroadcastTransmissionTime>(); 2];
        assert_eq!(
            sidereon_rinex_nav_frame_transmission_times(
                v4_text.as_ptr(),
                v4_text.len(),
                frame_rows.as_mut_ptr(),
                frame_rows.len(),
                &mut written,
                &mut required
            ),
            SidereonStatus::Ok
        );
        assert_eq!((written, required), (2, 2));
        assert_eq!(frame_rows[0].record_kind, 3);
        assert_eq!(frame_rows[0].has_stated, 1);
        assert_eq!(frame_rows[0].has_known, 1);
        assert_eq!(frame_rows[0].known_s.to_bits(), 295_284.0_f64.to_bits());
        assert_eq!(frame_rows[1].record_kind, 4);
        assert_eq!(frame_rows[1].has_stated, 1);
        assert_eq!(frame_rows[1].has_known, 0);
        assert_eq!(frame_rows[1].stated_s.to_bits(), 9.999e8_f64.to_bits());
    }
}

#[test]
fn broadcast_beidou_group_delays_rejects_non_finite_and_overflowing_active_delays() {
    fn empty_delays() -> SidereonBroadcastGroupDelays {
        SidereonBroadcastGroupDelays {
            has_gps_tgd_s: false,
            gps_tgd_s: 0.0,
            has_galileo_bgd_e5a_e1_s: false,
            galileo_bgd_e5a_e1_s: 0.0,
            has_galileo_bgd_e5b_e1_s: false,
            galileo_bgd_e5b_e1_s: 0.0,
            has_beidou_tgd1_s: false,
            beidou_tgd1_s: 0.0,
            has_beidou_tgd2_s: false,
            beidou_tgd2_s: 0.0,
            has_cnav_isc_l1ca_s: false,
            cnav_isc_l1ca_s: 0.0,
            has_cnav_isc_l2c_s: false,
            cnav_isc_l2c_s: 0.0,
            has_cnav_isc_l5i5_s: false,
            cnav_isc_l5i5_s: 0.0,
            has_cnav_isc_l5q5_s: false,
            cnav_isc_l5q5_s: 0.0,
            has_cnav_isc_l1cd_s: false,
            cnav_isc_l1cd_s: 0.0,
            has_cnav_isc_l1cp_s: false,
            cnav_isc_l1cp_s: 0.0,
        }
    }

    let b1i = SidereonBeidouSppSignal::B1i as u32;
    let b2i = SidereonBeidouSppSignal::B2i as u32;
    let b3i = SidereonBeidouSppSignal::B3i as u32;
    let b1c = SidereonBeidouSppSignal::B1c as u32;

    let sentinel = SidereonBeidouGroupDelay {
        first_delay_m: 123.0,
        second_delay_m: 456.0,
        first_frequency_hz: 789.0,
        second_frequency_hz: 1011.0,
        has_ionosphere_free_delay: 7,
        ionosphere_free_delay_m: 1213.0,
    };

    // Active non-finite or overflowing B1i / B2i delays must fail and leave zero, not NaN/inf, in out.
    for bad in [
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        1.0e305,
        -1.0e305,
    ] {
        let mut d1 = empty_delays();
        d1.has_beidou_tgd1_s = true;
        d1.beidou_tgd1_s = bad;
        for (first, second) in [(b1i, b2i), (b2i, b1i), (b1i, b3i)] {
            let mut out = sentinel;
            assert_eq!(
                unsafe { sidereon_broadcast_beidou_group_delays(&d1, first, second, &mut out) },
                SidereonStatus::InvalidArgument
            );
            assert_eq!(out.first_delay_m.to_bits(), 0);
            assert_eq!(out.second_delay_m.to_bits(), 0);
        }

        let mut d2 = empty_delays();
        d2.has_beidou_tgd2_s = true;
        d2.beidou_tgd2_s = bad;
        for (first, second) in [(b1i, b2i), (b2i, b1i), (b3i, b2i)] {
            let mut out = sentinel;
            assert_eq!(
                unsafe { sidereon_broadcast_beidou_group_delays(&d2, first, second, &mut out) },
                SidereonStatus::InvalidArgument
            );
            assert_eq!(out.first_delay_m.to_bits(), 0);
            assert_eq!(out.second_delay_m.to_bits(), 0);
        }
    }

    // Inactive and unselected fields must not be checked.
    let mut inactive = empty_delays();
    inactive.has_gps_tgd_s = true;
    inactive.gps_tgd_s = f64::NAN;
    inactive.has_galileo_bgd_e5a_e1_s = true;
    inactive.galileo_bgd_e5a_e1_s = f64::INFINITY;
    inactive.has_beidou_tgd1_s = false;
    inactive.beidou_tgd1_s = f64::NAN;
    inactive.has_beidou_tgd2_s = false;
    inactive.beidou_tgd2_s = f64::INFINITY;
    let core_inactive = broadcast_group_delays_from_c(&inactive);
    let mut out = sentinel;
    assert_eq!(
        unsafe { sidereon_broadcast_beidou_group_delays(&inactive, b1i, b2i, &mut out) },
        SidereonStatus::Ok
    );
    assert_eq!(
        out.first_delay_m.to_bits(),
        core_inactive
            .beidou_code_delay_m(BeidouSppSignal::B1i)
            .to_bits()
    );
    assert_eq!(
        out.second_delay_m.to_bits(),
        core_inactive
            .beidou_code_delay_m(BeidouSppSignal::B2i)
            .to_bits()
    );
    assert_eq!(out.has_ionosphere_free_delay, 1);
    assert_eq!(
        out.ionosphere_free_delay_m.to_bits(),
        core_inactive
            .beidou_ionosphere_free_delay_m(BeidouSppSignal::B1i, BeidouSppSignal::B2i)
            .unwrap()
            .to_bits()
    );

    // Unselected B2i with NaN/overflow is ignored when querying (B1i, B3i).
    let mut only_b1i = empty_delays();
    only_b1i.has_beidou_tgd1_s = true;
    only_b1i.beidou_tgd1_s = 1.25e-8;
    only_b1i.has_beidou_tgd2_s = true;
    only_b1i.beidou_tgd2_s = f64::NAN;
    let core_b1i = broadcast_group_delays_from_c(&only_b1i);
    assert_eq!(
        unsafe { sidereon_broadcast_beidou_group_delays(&only_b1i, b1i, b3i, &mut out) },
        SidereonStatus::Ok
    );
    assert_eq!(
        out.first_delay_m.to_bits(),
        core_b1i.beidou_code_delay_m(BeidouSppSignal::B1i).to_bits()
    );
    assert_eq!(
        out.second_delay_m.to_bits(),
        core_b1i.beidou_code_delay_m(BeidouSppSignal::B3i).to_bits()
    );
    assert_eq!(out.has_ionosphere_free_delay, 1);
    assert_eq!(
        out.ionosphere_free_delay_m.to_bits(),
        core_b1i
            .beidou_ionosphere_free_delay_m(BeidouSppSignal::B1i, BeidouSppSignal::B3i)
            .unwrap()
            .to_bits()
    );

    // Unselected B1i and B2i with NaN/overflow are ignored when querying (B3i, B1c).
    let mut both_bad = empty_delays();
    both_bad.has_beidou_tgd1_s = true;
    both_bad.beidou_tgd1_s = f64::NAN;
    both_bad.has_beidou_tgd2_s = true;
    both_bad.beidou_tgd2_s = 1.0e305;
    let core_both_bad = broadcast_group_delays_from_c(&both_bad);
    assert_eq!(
        unsafe { sidereon_broadcast_beidou_group_delays(&both_bad, b3i, b1c, &mut out) },
        SidereonStatus::Ok
    );
    assert_eq!(
        out.first_delay_m.to_bits(),
        core_both_bad
            .beidou_code_delay_m(BeidouSppSignal::B3i)
            .to_bits()
    );
    assert_eq!(
        out.second_delay_m.to_bits(),
        core_both_bad
            .beidou_code_delay_m(BeidouSppSignal::B1c)
            .to_bits()
    );
    assert_eq!(out.has_ionosphere_free_delay, 1);
    assert_eq!(
        out.ionosphere_free_delay_m.to_bits(),
        core_both_bad
            .beidou_ionosphere_free_delay_m(BeidouSppSignal::B3i, BeidouSppSignal::B1c)
            .unwrap()
            .to_bits()
    );

    // Finite individual delays whose ionosphere-free combination overflows f64 report
    // finite code delays and has_ionosphere_free_delay = 0 matching the engine.
    let mut large_finite = empty_delays();
    large_finite.has_beidou_tgd1_s = true;
    large_finite.beidou_tgd1_s = 5.0e299;
    let core_large = broadcast_group_delays_from_c(&large_finite);
    assert!(core_large
        .beidou_code_delay_m(BeidouSppSignal::B1i)
        .is_finite());
    assert!(core_large
        .beidou_ionosphere_free_delay_m(BeidouSppSignal::B1i, BeidouSppSignal::B2i)
        .is_none());
    assert_eq!(
        unsafe { sidereon_broadcast_beidou_group_delays(&large_finite, b1i, b2i, &mut out) },
        SidereonStatus::Ok
    );
    assert_eq!(
        out.first_delay_m.to_bits(),
        core_large
            .beidou_code_delay_m(BeidouSppSignal::B1i)
            .to_bits()
    );
    assert_eq!(out.second_delay_m.to_bits(), 0.0_f64.to_bits());
    assert_eq!(out.has_ionosphere_free_delay, 0);
    assert_eq!(out.ionosphere_free_delay_m.to_bits(), 0.0_f64.to_bits());
}
