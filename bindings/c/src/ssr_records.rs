//! SSR biases with the reason when one cannot be used and the continuity of a phase, the
//! physical signal of a bias index, and the options of an SSR-corrected source.

use super::*;
use crate::ephemeris_source::with_ephemeris_source;
use crate::ppp::{
    empty_ssr_signal_key, empty_ssr_solution_id, raw_signal_to_c, ssr_signal_key_to_c,
    ssr_solution_id_to_c,
};
use crate::ssr::{ssr_operation_boundary, ssr_source_from_c};
use sidereon_core::ssr::{
    GnssSignal, PhaseDiscontinuityIndicator, SignalCode, SsrBiasResolutionDetails, SsrBiasStatus,
    SsrDiscontinuityDetails, SsrLifetime, SsrRawSignal, SsrSatelliteAttitude, SsrSignalKey,
    SsrSolution,
};

/// Attitude of the satellites for corrections that refer to the centre of mass.
#[repr(u32)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonSsrSatelliteAttitude {
    /// None. A satellite whose orbit correction refers to the centre of mass has no state.
    Unavailable = 0,
    /// The nominal attitude: one axis to the Earth, the solar panels turned to the Sun. It
    /// does not cover turns at noon, midnight or in the shadow.
    NominalSunFixed = 1,
}

/// More options of an SSR-corrected source, for SidereonEphemerisSourceRefV2::ssr_options.
/// All zeros state none.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSsrSourceOptions {
    /// Providers whose corrections in a regional reference frame are used, besides the one
    /// that the reference itself names. NULL for none; an empty list is refused.
    pub regional_providers: *const u16,
    /// Number of `regional_providers`.
    pub regional_provider_count: usize,
    /// Satellite antennas, to go from the centre of mass to the phase centre, or NULL.
    /// They go together with `satellite_attitude`; one without the other is refused.
    pub satellite_antennas: *const SidereonAntex,
    /// SidereonSsrSatelliteAttitude value.
    pub satellite_attitude: u32,
    /// Whether the direction of the Sun for the attitude may use the long-term UT1 at an
    /// instant outside the UT1 table. Without it such an instant is refused.
    pub ut1_permissive: bool,
    /// Where a call writes that it used the long-term UT1, as a SidereonDegradeReason
    /// value of its first use, or NULL. A call that did not leaves it as it is, so set it to
    /// SIDEREON_DEGRADE_REASON_NONE first.
    pub ut1_departure: *mut u32,
}

/// Why a bias has its status.
#[repr(u32)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonSsrBiasReason {
    /// It is valid.
    Available = 0,
    /// No record.
    NoRecord = 1,
    /// Sent as unavailable.
    TransmittedUnavailable = 2,
    /// The phase is there in cycles, but its carrier frequency is not known.
    ConversionUnavailable = 3,
    /// The time is before `reason_ref_epoch_j2000_s`.
    EpochBeforeReference = 4,
    /// The time is after `reason_expiry_epoch_j2000_s`.
    EpochExpired = 5,
    /// The satellite is excluded from `reason_ref_epoch_j2000_s` for
    /// `reason_validity_interval_s`.
    ExcludedByDoNotUse = 6,
    /// The phase does not continue; `discontinuity` says how.
    PhaseDiscontinuity = 7,
    /// The signal index names no physical signal.
    UnknownSignal = 8,
    /// A reason this interface has no name for.
    Unknown = 999,
}

/// How a phase bias relates to the arc before it.
#[repr(u32)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonSsrDiscontinuity {
    /// A new arc without one before it.
    InitialTokenEstablished = 0,
    /// The arc of the token goes on.
    Continuous = 1,
    /// The discontinuity indicator of Galileo HAS changed.
    HasPdiChanged = 2,
    /// The discontinuity counter of the RTCM or IGS message changed.
    RtcmCounterChanged = 3,
    /// The provider or the solution changed.
    SolutionChanged = 4,
    /// The token is from an earlier arc.
    StaleToken = 5,
    /// The token is from a later time.
    FutureToken = 6,
    /// The token is for another satellite, signal or provider.
    MismatchedToken = 7,
    /// A relation this interface has no name for.
    Unknown = 999,
}

/// A code or phase bias at one time. A value whose `has_` flag is false, or that `reason`
/// or `discontinuity` does not name, is zero.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSsrBiasQueryResult {
    /// SidereonSsrBiasStatus value.
    pub status: u32,
    /// Whether `bias_m` is stated. Only `status` says whether to use it.
    pub has_bias_m: bool,
    /// Bias in metres.
    pub bias_m: f64,
    /// Whether `bias_cycles` is stated, for a phase bias that is sent in cycles.
    pub has_bias_cycles: bool,
    /// Phase bias in cycles.
    pub bias_cycles: f64,
    /// Signal of the query: the physical signal where its index names one.
    pub signal: SidereonSsrSignalKey,
    /// Whether `source_signal` is stated.
    pub has_source_signal: bool,
    /// Source and index of the record found.
    pub source_signal: SidereonSsrSignalKey,
    /// Whether `solution` is stated.
    pub has_solution: bool,
    pub solution: SidereonSsrSolutionId,
    /// Whether `iod_ssr` is stated.
    pub has_iod_ssr: bool,
    pub iod_ssr: u8,
    /// Whether `ref_epoch_j2000_s` is stated. The age of the bias is the time of the query
    /// less this epoch.
    pub has_ref_epoch: bool,
    /// Reference epoch, seconds since J2000.
    pub ref_epoch_j2000_s: f64,
    /// Whether `lifetime_s` is stated.
    pub has_lifetime: bool,
    /// Whether `lifetime_s` limits the use, as the validity interval of Galileo HAS does.
    /// The update interval of RTCM and IGS SSR does not.
    pub lifetime_is_validity: bool,
    /// Validity or update interval in seconds.
    pub lifetime_s: f64,
    /// SidereonSsrBiasReason value.
    pub reason: u32,
    pub reason_ref_epoch_j2000_s: f64,
    pub reason_expiry_epoch_j2000_s: f64,
    pub reason_validity_interval_s: f64,
    /// Whether `discontinuity_indicator` is stated, for a phase bias.
    pub has_discontinuity_indicator: bool,
    /// Whether the indicator is that of Galileo HAS, 0 to 3, and not the counter of RTCM
    /// and IGS SSR, 0 to 15.
    pub discontinuity_indicator_is_has: bool,
    pub discontinuity_indicator: u8,
    /// Whether `discontinuity` is stated, for a phase bias.
    pub has_discontinuity: bool,
    /// SidereonSsrDiscontinuity value.
    pub discontinuity: u32,
    /// Indicator or counter before the change, for HAS_PDI_CHANGED and
    /// RTCM_COUNTER_CHANGED.
    pub previous_indicator: u8,
    /// Indicator or counter after the change.
    pub current_indicator: u8,
    /// Solution before the change, for SOLUTION_CHANGED.
    pub previous_solution: SidereonSsrSolutionId,
    /// Solution after the change.
    pub current_solution: SidereonSsrSolutionId,
}

/// What the token of a phase arc states.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSsrPhaseContinuityTokenInfo {
    pub satellite: SidereonSatelliteToken,
    pub signal: SidereonSsrSignalKey,
    pub solution: SidereonSsrSolutionId,
    /// Start of the arc, seconds since J2000.
    pub arc_start_j2000_s: f64,
    /// Discontinuity indicator or counter as sent.
    pub raw_indicator: u8,
    /// Number that tells arcs with the same start apart.
    pub generation: u32,
}

fn empty_bias() -> SidereonSsrBiasQueryResult {
    SidereonSsrBiasQueryResult {
        status: SidereonSsrBiasStatus::Unknown as u32,
        has_bias_m: false,
        bias_m: 0.0,
        has_bias_cycles: false,
        bias_cycles: 0.0,
        signal: empty_ssr_signal_key(),
        has_source_signal: false,
        source_signal: empty_ssr_signal_key(),
        has_solution: false,
        solution: empty_ssr_solution_id(),
        has_iod_ssr: false,
        iod_ssr: 0,
        has_ref_epoch: false,
        ref_epoch_j2000_s: 0.0,
        has_lifetime: false,
        lifetime_is_validity: false,
        lifetime_s: 0.0,
        reason: SidereonSsrBiasReason::Unknown as u32,
        reason_ref_epoch_j2000_s: 0.0,
        reason_expiry_epoch_j2000_s: 0.0,
        reason_validity_interval_s: 0.0,
        has_discontinuity_indicator: false,
        discontinuity_indicator_is_has: false,
        discontinuity_indicator: 0,
        has_discontinuity: false,
        discontinuity: 0,
        previous_indicator: 0,
        current_indicator: 0,
        previous_solution: empty_ssr_solution_id(),
        current_solution: empty_ssr_solution_id(),
    }
}

/// The values that the results of a code and of a phase query share.
struct Found<'a> {
    signal: SsrSignalKey,
    source_signal: Option<SsrRawSignal>,
    status: SsrBiasStatus,
    bias_m: Option<f64>,
    solution: Option<SsrSolution>,
    iod_ssr: Option<u8>,
    ref_epoch_j2000_s: Option<f64>,
    lifetime: Option<SsrLifetime>,
    details: &'a SsrBiasResolutionDetails,
}

fn found_to_c(found: Found<'_>) -> SidereonSsrBiasQueryResult {
    use SidereonSsrBiasReason as R;
    use SidereonSsrBiasStatus as S;
    let mut out = empty_bias();
    out.status = match found.status {
        SsrBiasStatus::Available => S::Available,
        SsrBiasStatus::Missing => S::Missing,
        SsrBiasStatus::Unavailable => S::Unavailable,
        SsrBiasStatus::NotYetValid => S::NotYetValid,
        SsrBiasStatus::Expired => S::Expired,
        SsrBiasStatus::Excluded => S::Excluded,
        SsrBiasStatus::PhaseDiscontinuityNeedsReset => S::PhaseDiscontinuityNeedsReset,
        SsrBiasStatus::InvalidEpoch => S::InvalidEpoch,
        SsrBiasStatus::UnknownSignal => S::UnknownSignal,
        _ => S::Unknown,
    } as u32;
    (out.has_bias_m, out.bias_m) = (found.bias_m.is_some(), found.bias_m.unwrap_or(0.0));
    out.signal = ssr_signal_key_to_c(found.signal);
    if let Some(raw) = found.source_signal {
        out.has_source_signal = true;
        out.source_signal = raw_signal_to_c(raw);
    }
    if let Some(solution) = found.solution {
        out.has_solution = true;
        out.solution = ssr_solution_id_to_c(&solution);
    }
    (out.has_iod_ssr, out.iod_ssr) = (found.iod_ssr.is_some(), found.iod_ssr.unwrap_or(0));
    out.has_ref_epoch = found.ref_epoch_j2000_s.is_some();
    out.ref_epoch_j2000_s = found.ref_epoch_j2000_s.unwrap_or(0.0);
    if let Some(lifetime) = found.lifetime {
        out.has_lifetime = true;
        out.lifetime_is_validity = lifetime.is_has();
        out.lifetime_s = lifetime.seconds();
    }
    out.reason = match found.details {
        SsrBiasResolutionDetails::Available => R::Available,
        SsrBiasResolutionDetails::NoRecord => R::NoRecord,
        SsrBiasResolutionDetails::TransmittedUnavailable => R::TransmittedUnavailable,
        SsrBiasResolutionDetails::ConversionUnavailable => R::ConversionUnavailable,
        SsrBiasResolutionDetails::EpochBeforeReference {
            ref_epoch_j2000_s, ..
        } => {
            out.reason_ref_epoch_j2000_s = *ref_epoch_j2000_s;
            R::EpochBeforeReference
        }
        SsrBiasResolutionDetails::EpochExpired {
            expiry_epoch_j2000_s,
            ..
        } => {
            out.reason_expiry_epoch_j2000_s = *expiry_epoch_j2000_s;
            R::EpochExpired
        }
        SsrBiasResolutionDetails::ExcludedByDoNotUse {
            ref_epoch_j2000_s,
            validity_interval_s,
        } => {
            out.reason_ref_epoch_j2000_s = *ref_epoch_j2000_s;
            out.reason_validity_interval_s = *validity_interval_s;
            R::ExcludedByDoNotUse
        }
        SsrBiasResolutionDetails::PhaseDiscontinuity(details) => {
            discontinuity_to_c(details, &mut out);
            R::PhaseDiscontinuity
        }
        SsrBiasResolutionDetails::UnknownSignal(_) => R::UnknownSignal,
        _ => R::Unknown,
    } as u32;
    out
}

fn discontinuity_to_c(details: &SsrDiscontinuityDetails, out: &mut SidereonSsrBiasQueryResult) {
    use SidereonSsrDiscontinuity as D;
    out.has_discontinuity = true;
    out.discontinuity = match details {
        SsrDiscontinuityDetails::InitialTokenEstablished => D::InitialTokenEstablished,
        SsrDiscontinuityDetails::Continuous => D::Continuous,
        SsrDiscontinuityDetails::HasPdiChanged { previous, current } => {
            (out.previous_indicator, out.current_indicator) = (*previous, *current);
            D::HasPdiChanged
        }
        SsrDiscontinuityDetails::RtcmDiscontinuityCounterChanged { previous, current } => {
            (out.previous_indicator, out.current_indicator) = (*previous, *current);
            D::RtcmCounterChanged
        }
        SsrDiscontinuityDetails::SolutionChanged { previous, current } => {
            out.previous_solution = ssr_solution_id_to_c(previous);
            out.current_solution = ssr_solution_id_to_c(current);
            D::SolutionChanged
        }
        SsrDiscontinuityDetails::StaleToken => D::StaleToken,
        SsrDiscontinuityDetails::FutureToken => D::FutureToken,
        SsrDiscontinuityDetails::MismatchedToken => D::MismatchedToken,
        _ => D::Unknown,
    } as u32;
}

unsafe fn signal_from_c(
    fn_name: &str,
    sat: GnssSatelliteId,
    signal: *const SidereonSsrSignalKey,
) -> Result<SsrSignalKey, SidereonStatus> {
    let signal = require_ref(signal, fn_name, "signal")?;
    let system = gnss_system_from_c_code(fn_name, "signal->system", signal.system)?;
    if system != sat.system {
        return Err(extra_invalid_arg(
            fn_name,
            format!("signal->system is not the system of {sat}"),
        ));
    }
    if !signal.is_physical {
        let source = ssr_source_from_c(fn_name, signal.source)?;
        return Ok(SsrRawSignal::new(source, system, signal.index).into());
    }
    let text = fixed_c_token_to_string(fn_name, "signal->code", &signal.code)?;
    SignalCode::parse(&text)
        .map(|code| GnssSignal::new(system, code).into())
        .ok_or_else(|| {
            extra_invalid_arg(
                fn_name,
                format!("signal->code {text:?} is no RINEX 3 band and attribute"),
            )
        })
}

fn finite_time(fn_name: &str, t_j2000_s: f64) -> Result<(), SidereonStatus> {
    if t_j2000_s.is_finite() {
        Ok(())
    } else {
        Err(extra_invalid_arg(fn_name, "t_j2000_s must be finite"))
    }
}

/// The code bias of a satellite and signal at `t_j2000_s`, seconds since J2000 in GPS
/// time, with the reason when it cannot be used. A signal that two sources index
/// differently is one signal: the answer is the record that the store holds for it,
/// whichever source sent it.
///
/// A bias that cannot be used does not fail the call; `out->status` tells.
///
/// Safety: `store` is a live handle; `sat_id` is a null-terminated string; `signal` points
/// to a SidereonSsrSignalKey; `out` points to a SidereonSsrBiasQueryResult.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ssr_store_query_code_bias(
    store: *const SidereonSsrCorrectionStore,
    sat_id: *const c_char,
    signal: *const SidereonSsrSignalKey,
    t_j2000_s: f64,
    out: *mut SidereonSsrBiasQueryResult,
) -> SidereonStatus {
    const OP: &str = "sidereon_ssr_store_query_code_bias";
    let cleared = clear_outputs!(
        [out],
        [store, signal],
        [crate::text_ranges(
            crate::MAX_SATELLITE_TOKEN_BYTES,
            [sat_id]
        )]
    );
    mark_refused(cleared, out, |out| *out = empty_bias());
    ssr_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        let store = c_try!(require_ref(store, OP, "store"));
        let sat = c_try!(parse_satellite_token(OP, sat_id));
        let signal = c_try!(signal_from_c(OP, sat, signal));
        c_try!(finite_time(OP, t_j2000_s));
        let found = store.inner.query_code_bias(sat, signal, t_j2000_s);
        *out = found_to_c(Found {
            signal: found.signal,
            source_signal: found.source_signal,
            status: found.status,
            bias_m: found.bias_m,
            solution: found.solution,
            iod_ssr: found.iod_ssr,
            ref_epoch_j2000_s: found.ref_epoch_j2000_s,
            lifetime: found.lifetime,
            details: &found.details,
        });
        SidereonStatus::Ok
    })
}

/// The phase bias of a satellite and signal at `t_j2000_s`, with its continuity. See
/// sidereon_ssr_store_query_code_bias for the signal and the time.
///
/// `acknowledged` is the token of the arc that the caller is in, or NULL to start one. A
/// bias that does not continue that arc has the status
/// SIDEREON_SSR_BIAS_STATUS_PHASE_DISCONTINUITY_NEEDS_RESET. `*out_token` receives the token
/// of the arc at this time, or NULL when there is no record; `acknowledged` stays the
/// caller's.
///
/// Safety: `store` is a live handle; `sat_id` is a null-terminated string; `signal` points
/// to a SidereonSsrSignalKey; `acknowledged` is a live token or NULL; `out` points to a
/// SidereonSsrBiasQueryResult and `out_token` to a SidereonSsrPhaseContinuityToken*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ssr_store_query_phase_bias(
    store: *const SidereonSsrCorrectionStore,
    sat_id: *const c_char,
    signal: *const SidereonSsrSignalKey,
    t_j2000_s: f64,
    acknowledged: *const SidereonSsrPhaseContinuityToken,
    out: *mut SidereonSsrBiasQueryResult,
    out_token: *mut *mut SidereonSsrPhaseContinuityToken,
) -> SidereonStatus {
    const OP: &str = "sidereon_ssr_store_query_phase_bias";
    let cleared = clear_outputs!(
        [out, out_token],
        [store, signal, acknowledged],
        [crate::text_ranges(
            crate::MAX_SATELLITE_TOKEN_BYTES,
            [sat_id]
        )]
    );
    mark_refused(cleared, out, |out| *out = empty_bias());
    ssr_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        let out_token = c_try!(require_out(out_token, OP, "out_token"));
        let store = c_try!(require_ref(store, OP, "store"));
        let sat = c_try!(parse_satellite_token(OP, sat_id));
        let signal = c_try!(signal_from_c(OP, sat, signal));
        c_try!(finite_time(OP, t_j2000_s));
        let acknowledged = acknowledged.as_ref().map(|token| token.inner);
        let found = store
            .inner
            .query_phase_bias(sat, signal, t_j2000_s, acknowledged);
        let mut result = found_to_c(Found {
            signal: found.signal,
            source_signal: found.source_signal,
            status: found.status,
            bias_m: found.bias_m,
            solution: found.solution,
            iod_ssr: found.iod_ssr,
            ref_epoch_j2000_s: found.ref_epoch_j2000_s,
            lifetime: found.lifetime,
            details: &found.details,
        });
        result.has_bias_cycles = found.bias_cycles.is_some();
        result.bias_cycles = found.bias_cycles.unwrap_or(0.0);
        if let Some(indicator) = found.discontinuity_indicator {
            result.has_discontinuity_indicator = true;
            result.discontinuity_indicator_is_has =
                matches!(indicator, PhaseDiscontinuityIndicator::GalileoHasPdi(_));
            result.discontinuity_indicator = indicator.raw_value();
        }
        if let Some(details) = &found.discontinuity_details {
            discontinuity_to_c(details, &mut result);
        }
        *out = result;
        if let Some(inner) = found.continuity_token {
            write_boxed_handle(out_token, SidereonSsrPhaseContinuityToken { inner });
        }
        SidereonStatus::Ok
    })
}

/// Read what a phase token states.
///
/// Safety: `token` is a live token; `out` points to a SidereonSsrPhaseContinuityTokenInfo.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ssr_phase_continuity_token_info(
    token: *const SidereonSsrPhaseContinuityToken,
    out: *mut SidereonSsrPhaseContinuityTokenInfo,
) -> SidereonStatus {
    const OP: &str = "sidereon_ssr_phase_continuity_token_info";
    clear_outputs!([out], [token]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        let token = &c_try!(require_ref(token, OP, "token")).inner;
        *out = SidereonSsrPhaseContinuityTokenInfo {
            satellite: satellite_token(token.satellite()),
            signal: ssr_signal_key_to_c(token.signal()),
            solution: ssr_solution_id_to_c(&SsrSolution {
                source: token.source(),
                provider_id: token.provider_id(),
                solution_id: token.solution_id(),
            }),
            arc_start_j2000_s: token.continuity_ref_epoch_j2000_s(),
            raw_indicator: token.raw_indicator(),
            generation: token.generation(),
        };
        SidereonStatus::Ok
    })
}

/// The signal behind an index of a bias message. `source` is 0 for RTCM SSR, 1 for Galileo
/// HAS and 2 for IGS SSR; each has a table of its own for every system. `out->is_physical`
/// is false, and `out` has the index itself, where the table leaves it reserved.
///
/// Safety: `out` points to a SidereonSsrSignalKey.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ssr_signal_physical(
    source: u32,
    system: u32,
    index: u8,
    out: *mut SidereonSsrSignalKey,
) -> SidereonStatus {
    const OP: &str = "sidereon_ssr_signal_physical";
    clear_outputs!([out], []);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        let source = c_try!(ssr_source_from_c(OP, source));
        let system = c_try!(gnss_system_from_c_code(OP, "system", system));
        *out = ssr_signal_key_to_c(SsrRawSignal::new(source, system, index).key());
        SidereonStatus::Ok
    })
}

/// The group delay in seconds that a single-frequency pseudorange takes with the clock of
/// a source at `t_j2000_s`: that of the broadcast record behind the state, also for a
/// state corrected by SBAS or SSR. `*out_present` is false where the source has no state,
/// or none with a group delay, as for a precise product.
///
/// Safety: `source` points to a source reference whose handles are live; `sat_id` is a
/// null-terminated string; `out_present` points to a bool and `out_group_delay_s` to a
/// double.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ephemeris_source_single_frequency_group_delay_s(
    source: *const SidereonEphemerisSourceRef,
    sat_id: *const c_char,
    t_j2000_s: f64,
    out_present: *mut bool,
    out_group_delay_s: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_ephemeris_source_single_frequency_group_delay_s";
    clear_outputs!(
        [out_present, out_group_delay_s],
        [source],
        [
            crate::source_ranges(source),
            crate::text_ranges(crate::MAX_SATELLITE_TOKEN_BYTES, [sat_id])
        ]
    );
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out_present = c_try!(require_out(out_present, OP, "out_present"));
        let out = c_try!(require_out(out_group_delay_s, OP, "out_group_delay_s"));
        let sat = c_try!(parse_satellite_token(OP, sat_id));
        c_try!(finite_time(OP, t_j2000_s));
        let delay = c_try!(with_ephemeris_source(OP, source, |source| {
            source.single_frequency_group_delay_s(sat, t_j2000_s)
        }));
        *out_present = delay.is_some();
        *out = delay.unwrap_or(0.0);
        SidereonStatus::Ok
    })
}

/// The options of an SSR-corrected source, checked.
pub(crate) struct SsrOptions<'a> {
    pub(crate) regional_providers: Vec<u16>,
    pub(crate) satellite_antennas: Option<&'a SidereonAntex>,
    pub(crate) attitude: SsrSatelliteAttitude,
    pub(crate) validity: ValidityMode,
    pub(crate) ut1_departure: *mut u32,
}

pub(crate) unsafe fn ssr_options_from_c<'a>(
    fn_name: &str,
    options: &SidereonSsrSourceOptions,
) -> Result<SsrOptions<'a>, SidereonStatus> {
    let regional_providers = optional_list(
        options.regional_providers,
        options.regional_provider_count,
        fn_name,
        "source.ssr_options.regional_providers",
    )?
    .map_or_else(Vec::new, <[u16]>::to_vec);
    let attitude = match options.satellite_attitude {
        x if x == SidereonSsrSatelliteAttitude::Unavailable as u32 => {
            SsrSatelliteAttitude::Unavailable
        }
        x if x == SidereonSsrSatelliteAttitude::NominalSunFixed as u32 => {
            SsrSatelliteAttitude::NominalSunFixed
        }
        other => {
            return Err(extra_invalid_arg(
                fn_name,
                format!("unknown source.ssr_options.satellite_attitude {other}"),
            ))
        }
    };
    let satellite_antennas = options.satellite_antennas.as_ref();
    if satellite_antennas.is_some() != (attitude == SsrSatelliteAttitude::NominalSunFixed) {
        return Err(extra_invalid_arg(
            fn_name,
            "source.ssr_options.satellite_antennas and satellite_attitude go together",
        ));
    }
    if options.ut1_permissive && satellite_antennas.is_none() {
        return Err(extra_invalid_arg(
            fn_name,
            "source.ssr_options.ut1_permissive is stated without satellite_antennas",
        ));
    }
    Ok(SsrOptions {
        regional_providers,
        satellite_antennas,
        attitude,
        validity: if options.ut1_permissive {
            ValidityMode::Permissive
        } else {
            ValidityMode::Strict
        },
        ut1_departure: options.ut1_departure,
    })
}
