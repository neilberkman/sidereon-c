//! C ABI for `sidereon::satellite_events`: satellite maneuvers, clock jumps,
//! broadcast outages, event-free fit arcs, report combination, and post-event
//! broadcast state recovery.

use super::*;
use crate::broadcast::nav_message_to_c;
use crate::engine_error::{
    continuity_options_error_value, engine_error_operation_boundary, engine_f64,
    record_engine_error, SidereonEngineErrorFamily,
};
use crate::orbit_fit::{
    orbit_fit_options_v2_from_c, orbit_fit_options_v2_from_core, SidereonOrbitFitOptionsV2,
};
use sidereon::satellite_events::{
    broadcast_events as core_broadcast_events, clock_series_jumps as core_clock_series_jumps,
    post_event_broadcast_seed as core_post_event_broadcast_seed,
    sp3_clock_events as core_sp3_clock_events, sp3_orbit_events as core_sp3_orbit_events,
    BroadcastEventOptions as CoreBroadcastEventOptions, ClockJumpOptions as CoreClockJumpOptions,
    ClockSample as CoreClockSample, EventEvidence as CoreEventEvidence,
    EventFreeArc as CoreEventFreeArc, EventSize as CoreEventSize, FitTarget as CoreFitTarget,
    GapFitOptions as CoreGapFitOptions, PostEventSeed as CorePostEventSeed,
    SatelliteEvent as CoreSatelliteEvent, SatelliteEventError,
    SatelliteEventKind as CoreSatelliteEventKind, SatelliteEventReport as CoreSatelliteEventReport,
    SatelliteSelection as CoreSatelliteSelection, SatelliteTimeline as CoreSatelliteTimeline,
    Sp3OrbitEventOptions as CoreSp3OrbitEventOptions, UntestedInterval as CoreUntestedInterval,
    UntestedReason as CoreUntestedReason,
};
use sidereon_core::astro::time::ValidityMode;
use sidereon_core::ephemeris::Sp3;

/// ABI version for `SidereonGapFitOptions`.
pub const SIDEREON_GAP_FIT_OPTIONS_ABI_VERSION: u32 = 1;
/// ABI version for `SidereonSp3OrbitEventOptions`.
pub const SIDEREON_SP3_ORBIT_EVENT_OPTIONS_ABI_VERSION: u32 = 1;
/// ABI version for `SidereonClockJumpOptions`.
pub const SIDEREON_CLOCK_JUMP_OPTIONS_ABI_VERSION: u32 = 1;
/// ABI version for `SidereonBroadcastEventOptions`.
pub const SIDEREON_BROADCAST_EVENT_OPTIONS_ABI_VERSION: u32 = 1;

/// What a satellite event is (`sidereon::satellite_events::SatelliteEventKind`).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidereonSatelliteEventKind {
    /// Flagged maneuver or unflagged orbit discontinuity.
    Maneuver = 0,
    /// Flagged clock event, phase jump, or reset.
    ClockJump = 1,
    /// Broadcast unusable interval without an established orbit or clock step.
    Outage = 2,
}

/// Kind of evidence supporting a satellite event (`EventEvidence`).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidereonEventEvidenceKind {
    /// SP3 records carried the maneuver flag `M`.
    Sp3ManeuverFlag = 0,
    /// SP3 records carried the clock-event flag `E`.
    Sp3ClockEventFlag = 1,
    /// Two SP3 products disagree at a shared epoch.
    ProductDisagreement = 2,
    /// Hold-out interpolation residual exceeded the tolerance.
    HoldOutResidual = 3,
    /// One orbit fitted across a data gap exceeded the RMS bound.
    ArcFitResidual = 4,
    /// Broadcast records marked the satellite unhealthy.
    BroadcastHealth = 5,
    /// Closing broadcast data set has an off-hour `toe` upload signature.
    BroadcastUpload = 6,
    /// Consecutive healthy broadcast data sets disagree in orbit.
    BroadcastOrbitStep = 7,
    /// Consecutive healthy broadcast clock polynomials disagree.
    BroadcastClockStep = 8,
    /// First difference of a clock series departed from the series rate.
    ClockSeriesStep = 9,
}

/// Unit/kind of an event's strongest measured size (`Option<EventSize>`).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidereonEventSizeKind {
    /// No quantitative size was measured (for example a flag or health word alone).
    None = 0,
    /// Position departure, metres (`EventSize::PositionM`).
    PositionM = 1,
    /// Along-track velocity change, metres per second (`EventSize::AlongTrackDeltaVMS`).
    AlongTrackDeltaVMS = 2,
    /// Clock phase step, seconds (`EventSize::ClockS`).
    ClockS = 3,
}

/// Why a span of a series was not tested (`UntestedReason`).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidereonUntestedReason {
    /// Too few samples on one side of a gap, or too few first differences.
    TooFewSamples = 0,
    /// Data gap exceeds `GapFitOptions::max_gap_s`.
    GapTooLong = 1,
    /// Orbit fit across the gap failed to produce a result.
    FitFailed = 2,
    /// Clock interval exceeds the series sampling spacing times `gap_factor`.
    ClockGap = 3,
    /// Two broadcast data sets lie too far apart to compare at one epoch.
    BroadcastExtrapolation = 4,
    /// Isolated defective broadcast data set skipped between agreeing neighbours.
    IsolatedDataSet = 5,
    /// Span lies at an end of a position run without centered hold-out stencils.
    RunEnd = 6,
}

/// What an event-free arc is requested for (`FitTarget`).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidereonFitTarget {
    /// Orbit fit: arcs split at maneuvers and outages.
    Orbit = 0,
    /// Clock fit: arcs split at clock jumps and outages.
    Clock = 1,
    /// Joint fit: arcs split at every event.
    OrbitAndClock = 2,
}

/// Which satellites a detector examines (`SatelliteSelection`).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidereonSatelliteSelectionKind {
    /// Every satellite present in the supplied products.
    All = 0,
    /// Every satellite of one constellation (`SidereonGnssSystem`).
    System = 1,
    /// Explicit list of satellite tokens.
    Satellites = 2,
}

/// Satellite selector passed inside event detector options (`SatelliteSelection`).
/// Initialize with `sidereon_satellite_selection_default`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSatelliteSelection {
    /// Active selection variant as `SidereonSatelliteSelectionKind`.
    pub kind: u32,
    /// Constellation as `SidereonGnssSystem` when `kind == System`.
    pub system: u32,
    /// Pointer to `satellite_count` `SidereonSatelliteToken` values when
    /// `kind == Satellites` (may be NULL when `satellite_count == 0`).
    pub satellites: *const SidereonSatelliteToken,
    /// Number of entries in `satellites` when `kind == Satellites`.
    pub satellite_count: usize,
}

/// One sample of a satellite clock series (`ClockSample`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SidereonClockSample {
    /// Epoch, seconds since J2000.
    pub epoch_j2000_s: f64,
    /// Clock offset, seconds.
    pub clock_s: f64,
}

/// Arc-fit test configuration across SP3 position gaps (`GapFitOptions`).
/// Initialize with `sidereon_gap_fit_options_default`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonGapFitOptions {
    /// Must equal `SIDEREON_GAP_FIT_OPTIONS_ABI_VERSION`.
    pub abi_version: u32,
    /// Span of samples taken on each side of a gap, seconds.
    pub side_s: f64,
    /// Fewest samples required on each side of a gap.
    pub min_side_samples: usize,
    /// Longest gap tested, seconds.
    pub max_gap_s: f64,
    /// Bound on the three-dimensional RMS residual of the fit, metres.
    pub bound_m: f64,
    /// When false, uses `OrbitFitOptions::default()`; when true, reads `fit`
    /// and optional `environment`.
    pub use_custom_fit: bool,
    /// Custom orbit-fit options used when `use_custom_fit` is true.
    pub fit: SidereonOrbitFitOptionsV2,
    /// Optional propagation environment used when `use_custom_fit` is true; may be NULL.
    pub environment: *const SidereonStatePropagationEnvironment,
    /// UT1 validity policy: true selects `ValidityMode::Permissive` (default),
    /// false selects `ValidityMode::Strict`.
    pub permissive_ut1: bool,
}

/// Options for `sidereon_sp3_orbit_events` (`Sp3OrbitEventOptions`).
/// Initialize with `sidereon_sp3_orbit_event_options_default`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSp3OrbitEventOptions {
    /// Must equal `SIDEREON_SP3_ORBIT_EVENT_OPTIONS_ABI_VERSION`.
    pub abi_version: u32,
    /// Satellites examined.
    pub satellites: SidereonSatelliteSelection,
    /// Whether inter-product disagreement comparison is enabled.
    pub has_product_disagreement_bound_m: bool,
    /// Bound on the separation of two products at a shared epoch, metres.
    pub product_disagreement_bound_m: f64,
    /// Whether hold-out interpolation residual checking is enabled.
    pub has_hold_out_tolerance_m: bool,
    /// Hold-out interpolation residual tolerance, metres.
    pub hold_out_tolerance_m: f64,
    /// Whether the arc-fit test across data gaps is enabled.
    pub enable_gap_fit: bool,
    /// Gap-fit options used when `enable_gap_fit` is true.
    pub gap_fit: SidereonGapFitOptions,
}

/// Options for `sidereon_clock_series_jumps` and `sidereon_sp3_clock_events`
/// (`ClockJumpOptions`). Initialize with `sidereon_clock_jump_options_default`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonClockJumpOptions {
    /// Must equal `SIDEREON_CLOCK_JUMP_OPTIONS_ABI_VERSION`.
    pub abi_version: u32,
    /// Satellites examined by `sidereon_sp3_clock_events`.
    pub satellites: SidereonSatelliteSelection,
    /// Multiple of the robust standard deviation a rate must depart from the median by.
    pub threshold_sigmas: f64,
    /// Smallest phase step reported, seconds.
    pub min_step_s: f64,
    /// Fewest first differences required for the jump test to run.
    pub min_differences: usize,
    /// Maximum spacing multiple of the series' smallest step before leaving a clock gap.
    pub gap_factor: f64,
}

/// Options for `sidereon_broadcast_events` and `sidereon_post_event_broadcast_seed`
/// (`BroadcastEventOptions`). Initialize with `sidereon_broadcast_event_options_default`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonBroadcastEventOptions {
    /// Must equal `SIDEREON_BROADCAST_EVENT_OPTIONS_ABI_VERSION`.
    pub abi_version: u32,
    /// Satellites examined by `sidereon_broadcast_events`.
    pub satellites: SidereonSatelliteSelection,
    /// Bound on separation between consecutive healthy broadcast data sets, metres.
    pub orbit_step_bound_m: f64,
    /// Bound on clock difference between consecutive healthy broadcast data sets, seconds.
    pub clock_step_bound_s: f64,
    /// Maximum extrapolation beyond the system age limit, seconds.
    pub max_extrapolation_s: f64,
}

/// Strongest measured magnitude of an event (`Option<EventSize>`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SidereonEventSize {
    /// Active size variant as `SidereonEventSizeKind`.
    pub kind: u32,
    /// Size value in the unit implied by `kind`, or 0.0 when `kind == None`.
    pub value: f64,
}

/// One piece of evidence supporting an event (`EventEvidence`).
/// Fields unused by the active `kind` are zeroed.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SidereonEventEvidence {
    /// Active evidence variant as `SidereonEventEvidenceKind`.
    pub kind: u32,
    /// Consecutive record count (`Sp3ManeuverFlag`, `Sp3ClockEventFlag`, `BroadcastHealth`).
    pub records: usize,
    /// Fitted sample count (`ArcFitResidual`).
    pub samples: usize,
    /// Raw broadcast health word (`BroadcastHealth`).
    pub health: u32,
    /// Position separation, metres (`ProductDisagreement`, `BroadcastOrbitStep`).
    pub separation_m: f64,
    /// Position bound, metres (`ProductDisagreement`, `ArcFitResidual`, `BroadcastOrbitStep`).
    pub bound_m: f64,
    /// Hold-out interpolation residual, metres (`HoldOutResidual`).
    pub residual_m: f64,
    /// Hold-out interpolation tolerance, metres (`HoldOutResidual`).
    pub tolerance_m: f64,
    /// 3D RMS residual of the arc fit, metres (`ArcFitResidual`).
    pub rms_3d_m: f64,
    /// Offset of `toe` from the nearest hour, seconds (`BroadcastUpload`).
    pub toe_offset_s: f64,
    /// Semi-major axis step between healthy data sets, metres (`BroadcastOrbitStep`).
    pub semi_major_axis_step_m: f64,
    /// Implied circular-orbit along-track delta-v, m/s (`BroadcastOrbitStep`).
    pub along_track_delta_v_m_s: f64,
    /// Clock phase step, seconds (`BroadcastClockStep`, `ClockSeriesStep`).
    pub step_s: f64,
    /// Clock step bound, seconds (`BroadcastClockStep`).
    pub bound_s: f64,
    /// Robust noise of one difference at the interval, seconds (`ClockSeriesStep`).
    pub noise_s: f64,
    /// Sigma threshold multiple (`ClockSeriesStep`).
    pub threshold_sigmas: f64,
}

/// Summary fields of one satellite event (`SatelliteEvent`).
/// `has_end_j2000_s == false` distinguishes an event with no end from an ended event.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSatelliteEventSummary {
    /// Satellite token.
    pub satellite: SidereonSatelliteToken,
    /// Event kind as `SidereonSatelliteEventKind`.
    pub kind: u32,
    /// Last epoch known to precede the event, seconds since J2000.
    pub start_j2000_s: f64,
    /// True when the event has ended; false when the data ends before the event does.
    pub has_end_j2000_s: bool,
    /// First epoch known to follow the event, seconds since J2000, when `has_end_j2000_s` is true.
    pub end_j2000_s: f64,
    /// Strongest measured size of the event (`SatelliteEvent::size`).
    pub size: SidereonEventSize,
    /// Number of `SidereonEventEvidence` entries attached to this event.
    pub evidence_count: usize,
}

/// Span a detector could not examine (`UntestedInterval`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SidereonUntestedInterval {
    /// Start of the span, seconds since J2000.
    pub start_j2000_s: f64,
    /// End of the span, seconds since J2000.
    pub end_j2000_s: f64,
    /// Reason as `SidereonUntestedReason`.
    pub reason: u32,
}

/// Maximal event-free span of one satellite (`EventFreeArc`).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonEventFreeArc {
    /// Satellite token.
    pub satellite: SidereonSatelliteToken,
    /// First usable epoch of the arc, seconds since J2000.
    pub start_j2000_s: f64,
    /// Last usable epoch of the arc, seconds since J2000.
    pub end_j2000_s: f64,
    /// Arc length (`EventFreeArc::duration_s`), seconds.
    pub duration_s: f64,
}

/// Summary metadata of one satellite's timeline (`SatelliteTimeline`).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSatelliteTimelineSummary {
    /// Satellite token.
    pub satellite: SidereonSatelliteToken,
    /// First epoch of the data examined, seconds since J2000.
    pub first_j2000_s: f64,
    /// Last epoch of the data examined, seconds since J2000.
    pub last_j2000_s: f64,
    /// Number of events in the timeline.
    pub event_count: usize,
    /// Number of untested spans in the timeline.
    pub untested_count: usize,
}

/// Post-event satellite state seeded from the first clean healthy broadcast
/// data set transmitted after an event (`PostEventSeed`).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonPostEventSeed {
    /// Satellite token.
    pub satellite: SidereonSatelliteToken,
    /// Epoch of the state, seconds since J2000, GPS time.
    pub epoch_j2000_s: f64,
    /// ECEF position of the antenna phase center, metres.
    pub position_ecef_m: [f64; 3],
    /// ECEF velocity, metres per second.
    pub velocity_ecef_m_s: [f64; 3],
    /// Satellite clock offset, seconds, with relativistic term and without group delay.
    pub clock_s: f64,
    /// Satellite clock drift, seconds per second.
    pub clock_drift_s_s: f64,
    /// Reference epoch `toe` of the data set, seconds since J2000, GPS time.
    pub toe_j2000_s: f64,
    /// Transmission epoch of the data set, seconds since J2000, GPS time.
    pub transmitted_j2000_s: f64,
    /// Post-event epoch placed by the broadcast product, seconds since J2000, GPS time.
    pub post_event_j2000_s: f64,
    /// Whether `issue_of_data_issue` / `issue_of_data_message` are present.
    pub has_issue_of_data: bool,
    /// Native issue-of-data value when `has_issue_of_data` is true.
    pub issue_of_data_issue: u32,
    /// Message carrying the issue value as `SidereonNavMessage` when `has_issue_of_data` is true.
    pub issue_of_data_message: u32,
    /// Whether `sv_accuracy_m` is present.
    pub has_sv_accuracy_m: bool,
    /// Signal-in-space accuracy stated by the data set, metres, when present.
    pub sv_accuracy_m: f64,
    /// Broadcast history after the event, seconds.
    pub broadcast_history_s: f64,
}

/// Owned multi-satellite event report (`SatelliteEventReport`).
/// Create with `sidereon_sp3_orbit_events`, `sidereon_sp3_clock_events`,
/// `sidereon_broadcast_events`, or `sidereon_satellite_event_report_combine`;
/// release with `sidereon_satellite_event_report_free`.
pub struct SidereonSatelliteEventReport {
    pub(crate) inner: CoreSatelliteEventReport,
}

/// Owned single-satellite event timeline (`SatelliteTimeline`).
/// Create with `sidereon_clock_series_jumps` or
/// `sidereon_satellite_event_report_timeline`; release with
/// `sidereon_satellite_timeline_free`.
pub struct SidereonSatelliteTimeline {
    pub(crate) inner: CoreSatelliteTimeline,
}

/// Owned satellite event (`SatelliteEvent`).
/// Create with `sidereon_satellite_event_report_event` or
/// `sidereon_satellite_timeline_event`; pass to `sidereon_post_event_broadcast_seed`
/// and release with `sidereon_satellite_event_free`.
pub struct SidereonSatelliteEvent {
    pub(crate) inner: CoreSatelliteEvent,
}

// --- Conversions and error mapping -----------------------------------------

fn empty_sat_token() -> SidereonSatelliteToken {
    SidereonSatelliteToken {
        bytes: [0; SATELLITE_TOKEN_C_BYTES],
    }
}

fn empty_event_summary() -> SidereonSatelliteEventSummary {
    SidereonSatelliteEventSummary {
        satellite: empty_sat_token(),
        kind: 0,
        start_j2000_s: 0.0,
        has_end_j2000_s: false,
        end_j2000_s: 0.0,
        size: SidereonEventSize::default(),
        evidence_count: 0,
    }
}

fn empty_timeline_summary() -> SidereonSatelliteTimelineSummary {
    SidereonSatelliteTimelineSummary {
        satellite: empty_sat_token(),
        first_j2000_s: 0.0,
        last_j2000_s: 0.0,
        event_count: 0,
        untested_count: 0,
    }
}

fn empty_post_event_seed() -> SidereonPostEventSeed {
    SidereonPostEventSeed {
        satellite: empty_sat_token(),
        epoch_j2000_s: 0.0,
        position_ecef_m: [0.0; 3],
        velocity_ecef_m_s: [0.0; 3],
        clock_s: 0.0,
        clock_drift_s_s: 0.0,
        toe_j2000_s: 0.0,
        transmitted_j2000_s: 0.0,
        post_event_j2000_s: 0.0,
        has_issue_of_data: false,
        issue_of_data_issue: 0,
        issue_of_data_message: 0,
        has_sv_accuracy_m: false,
        sv_accuracy_m: 0.0,
        broadcast_history_s: 0.0,
    }
}

fn gnss_system_label(system: GnssSystem) -> &'static str {
    match system {
        GnssSystem::Gps => "gps",
        GnssSystem::Glonass => "glonass",
        GnssSystem::Galileo => "galileo",
        GnssSystem::BeiDou => "beidou",
        GnssSystem::Qzss => "qzss",
        GnssSystem::Navic => "navic",
        GnssSystem::Sbas => "sbas",
    }
}

fn satellite_event_kind_to_c(kind: CoreSatelliteEventKind) -> u32 {
    match kind {
        CoreSatelliteEventKind::Maneuver => SidereonSatelliteEventKind::Maneuver as u32,
        CoreSatelliteEventKind::ClockJump => SidereonSatelliteEventKind::ClockJump as u32,
        CoreSatelliteEventKind::Outage => SidereonSatelliteEventKind::Outage as u32,
        _ => SidereonSatelliteEventKind::Outage as u32,
    }
}

fn satellite_event_kind_from_c(
    fn_name: &str,
    code: u32,
) -> Result<CoreSatelliteEventKind, SidereonStatus> {
    match code {
        x if x == SidereonSatelliteEventKind::Maneuver as u32 => {
            Ok(CoreSatelliteEventKind::Maneuver)
        }
        x if x == SidereonSatelliteEventKind::ClockJump as u32 => {
            Ok(CoreSatelliteEventKind::ClockJump)
        }
        x if x == SidereonSatelliteEventKind::Outage as u32 => Ok(CoreSatelliteEventKind::Outage),
        _ => {
            set_last_error(format!(
                "{fn_name}: invalid SidereonSatelliteEventKind {code}"
            ));
            Err(SidereonStatus::InvalidArgument)
        }
    }
}

fn fit_target_from_c(fn_name: &str, code: u32) -> Result<CoreFitTarget, SidereonStatus> {
    match code {
        x if x == SidereonFitTarget::Orbit as u32 => Ok(CoreFitTarget::Orbit),
        x if x == SidereonFitTarget::Clock as u32 => Ok(CoreFitTarget::Clock),
        x if x == SidereonFitTarget::OrbitAndClock as u32 => Ok(CoreFitTarget::OrbitAndClock),
        _ => {
            set_last_error(format!("{fn_name}: invalid SidereonFitTarget {code}"));
            Err(SidereonStatus::InvalidArgument)
        }
    }
}

fn untested_reason_to_c(reason: CoreUntestedReason) -> u32 {
    match reason {
        CoreUntestedReason::TooFewSamples => SidereonUntestedReason::TooFewSamples as u32,
        CoreUntestedReason::GapTooLong => SidereonUntestedReason::GapTooLong as u32,
        CoreUntestedReason::FitFailed => SidereonUntestedReason::FitFailed as u32,
        CoreUntestedReason::ClockGap => SidereonUntestedReason::ClockGap as u32,
        CoreUntestedReason::BroadcastExtrapolation => {
            SidereonUntestedReason::BroadcastExtrapolation as u32
        }
        CoreUntestedReason::IsolatedDataSet => SidereonUntestedReason::IsolatedDataSet as u32,
        CoreUntestedReason::RunEnd => SidereonUntestedReason::RunEnd as u32,
        _ => SidereonUntestedReason::TooFewSamples as u32,
    }
}

fn event_size_to_c(size: Option<CoreEventSize>) -> SidereonEventSize {
    match size {
        None => SidereonEventSize {
            kind: SidereonEventSizeKind::None as u32,
            value: 0.0,
        },
        Some(CoreEventSize::PositionM(v)) => SidereonEventSize {
            kind: SidereonEventSizeKind::PositionM as u32,
            value: v,
        },
        Some(CoreEventSize::AlongTrackDeltaVMS(v)) => SidereonEventSize {
            kind: SidereonEventSizeKind::AlongTrackDeltaVMS as u32,
            value: v,
        },
        Some(CoreEventSize::ClockS(v)) => SidereonEventSize {
            kind: SidereonEventSizeKind::ClockS as u32,
            value: v,
        },
        Some(_) => SidereonEventSize::default(),
    }
}

fn event_evidence_to_c(ev: &CoreEventEvidence) -> SidereonEventEvidence {
    let mut out = SidereonEventEvidence::default();
    match *ev {
        CoreEventEvidence::Sp3ManeuverFlag { records } => {
            out.kind = SidereonEventEvidenceKind::Sp3ManeuverFlag as u32;
            out.records = records;
        }
        CoreEventEvidence::Sp3ClockEventFlag { records } => {
            out.kind = SidereonEventEvidenceKind::Sp3ClockEventFlag as u32;
            out.records = records;
        }
        CoreEventEvidence::ProductDisagreement {
            separation_m,
            bound_m,
        } => {
            out.kind = SidereonEventEvidenceKind::ProductDisagreement as u32;
            out.separation_m = separation_m;
            out.bound_m = bound_m;
        }
        CoreEventEvidence::HoldOutResidual {
            residual_m,
            tolerance_m,
        } => {
            out.kind = SidereonEventEvidenceKind::HoldOutResidual as u32;
            out.residual_m = residual_m;
            out.tolerance_m = tolerance_m;
        }
        CoreEventEvidence::ArcFitResidual {
            rms_3d_m,
            bound_m,
            samples,
        } => {
            out.kind = SidereonEventEvidenceKind::ArcFitResidual as u32;
            out.rms_3d_m = rms_3d_m;
            out.bound_m = bound_m;
            out.samples = samples;
        }
        CoreEventEvidence::BroadcastHealth { health, records } => {
            out.kind = SidereonEventEvidenceKind::BroadcastHealth as u32;
            out.health = health;
            out.records = records;
        }
        CoreEventEvidence::BroadcastUpload { toe_offset_s } => {
            out.kind = SidereonEventEvidenceKind::BroadcastUpload as u32;
            out.toe_offset_s = toe_offset_s;
        }
        CoreEventEvidence::BroadcastOrbitStep {
            separation_m,
            bound_m,
            semi_major_axis_step_m,
            along_track_delta_v_m_s,
        } => {
            out.kind = SidereonEventEvidenceKind::BroadcastOrbitStep as u32;
            out.separation_m = separation_m;
            out.bound_m = bound_m;
            out.semi_major_axis_step_m = semi_major_axis_step_m;
            out.along_track_delta_v_m_s = along_track_delta_v_m_s;
        }
        CoreEventEvidence::BroadcastClockStep { step_s, bound_s } => {
            out.kind = SidereonEventEvidenceKind::BroadcastClockStep as u32;
            out.step_s = step_s;
            out.bound_s = bound_s;
        }
        CoreEventEvidence::ClockSeriesStep {
            step_s,
            noise_s,
            threshold_sigmas,
        } => {
            out.kind = SidereonEventEvidenceKind::ClockSeriesStep as u32;
            out.step_s = step_s;
            out.noise_s = noise_s;
            out.threshold_sigmas = threshold_sigmas;
        }
        _ => {}
    }
    out
}

fn event_summary_to_c(event: &CoreSatelliteEvent) -> SidereonSatelliteEventSummary {
    SidereonSatelliteEventSummary {
        satellite: satellite_token(event.satellite),
        kind: satellite_event_kind_to_c(event.kind),
        start_j2000_s: event.start_j2000_s,
        has_end_j2000_s: event.end_j2000_s.is_some(),
        end_j2000_s: event.end_j2000_s.unwrap_or(0.0),
        size: event_size_to_c(event.size()),
        evidence_count: event.evidence.len(),
    }
}

fn untested_to_c(span: &CoreUntestedInterval) -> SidereonUntestedInterval {
    SidereonUntestedInterval {
        start_j2000_s: span.start_j2000_s,
        end_j2000_s: span.end_j2000_s,
        reason: untested_reason_to_c(span.reason),
    }
}

fn arc_to_c(arc: &CoreEventFreeArc) -> SidereonEventFreeArc {
    SidereonEventFreeArc {
        satellite: satellite_token(arc.satellite),
        start_j2000_s: arc.start_j2000_s,
        end_j2000_s: arc.end_j2000_s,
        duration_s: arc.duration_s(),
    }
}

fn timeline_summary_to_c(timeline: &CoreSatelliteTimeline) -> SidereonSatelliteTimelineSummary {
    SidereonSatelliteTimelineSummary {
        satellite: satellite_token(timeline.satellite),
        first_j2000_s: timeline.first_j2000_s,
        last_j2000_s: timeline.last_j2000_s,
        event_count: timeline.events.len(),
        untested_count: timeline.untested.len(),
    }
}

fn post_event_seed_to_c(seed: &CorePostEventSeed) -> SidereonPostEventSeed {
    SidereonPostEventSeed {
        satellite: satellite_token(seed.satellite),
        epoch_j2000_s: seed.epoch_j2000_s,
        position_ecef_m: seed.position_ecef_m,
        velocity_ecef_m_s: seed.velocity_ecef_m_s,
        clock_s: seed.clock_s,
        clock_drift_s_s: seed.clock_drift_s_s,
        toe_j2000_s: seed.toe_j2000_s,
        transmitted_j2000_s: seed.transmitted_j2000_s,
        post_event_j2000_s: seed.post_event_j2000_s,
        has_issue_of_data: seed.issue_of_data.is_some(),
        issue_of_data_issue: seed.issue_of_data.map_or(0, |i| i.issue),
        issue_of_data_message: seed
            .issue_of_data
            .map_or(0, |i| nav_message_to_c(i.message)),
        has_sv_accuracy_m: seed.sv_accuracy_m.is_some(),
        sv_accuracy_m: seed.sv_accuracy_m.unwrap_or(0.0),
        broadcast_history_s: seed.broadcast_history_s,
    }
}

fn satellite_event_error_value(err: &SatelliteEventError) -> serde_json::Value {
    use SatelliteEventError as E;
    match err {
        E::NoProducts => serde_json::json!({
            "kind": "no_products",
            "fields": {},
        }),
        E::EmptySeries => serde_json::json!({
            "kind": "empty_series",
            "fields": {},
        }),
        E::MixedTimeScales { first, other } => serde_json::json!({
            "kind": "mixed_time_scales",
            "fields": {
                "first": first.abbrev(),
                "other": other.abbrev(),
            },
        }),
        E::InvalidOption { field, reason } => serde_json::json!({
            "kind": "invalid_option",
            "fields": {
                "field": field,
                "reason": reason,
            },
        }),
        E::InvalidSample { index, reason } => serde_json::json!({
            "kind": "invalid_sample",
            "fields": {
                "index": index,
                "reason": reason,
            },
        }),
        E::Continuity(cause) => serde_json::json!({
            "kind": "continuity",
            "fields": {
                "cause": continuity_options_error_value(cause),
            },
        }),
        E::EventNotEnded { satellite } => serde_json::json!({
            "kind": "event_not_ended",
            "fields": {
                "satellite": satellite.to_string(),
            },
        }),
        E::NoPostEventEphemeris { satellite } => serde_json::json!({
            "kind": "no_post_event_ephemeris",
            "fields": {
                "satellite": satellite.to_string(),
            },
        }),
        E::SeedEpochOutsideEphemeris {
            epoch_j2000_s,
            distance_s,
            limit_s,
        } => serde_json::json!({
            "kind": "seed_epoch_outside_ephemeris",
            "fields": {
                "epoch_j2000_s": engine_f64(*epoch_j2000_s),
                "distance_s": engine_f64(*distance_s),
                "limit_s": engine_f64(*limit_s),
            },
        }),
        E::UnsupportedSystem(system) => serde_json::json!({
            "kind": "unsupported_system",
            "fields": {
                "system": gnss_system_label(*system),
            },
        }),
        E::SeedStateUnavailable { satellite } => serde_json::json!({
            "kind": "seed_state_unavailable",
            "fields": {
                "satellite": satellite.to_string(),
            },
        }),
        E::InvalidEvent { satellite, reason } => serde_json::json!({
            "kind": "invalid_event",
            "fields": {
                "satellite": satellite.to_string(),
                "reason": reason,
            },
        }),
        E::InvalidTimeline { satellite, reason } => serde_json::json!({
            "kind": "invalid_timeline",
            "fields": {
                "satellite": satellite.to_string(),
                "reason": reason,
            },
        }),
        E::NumericOverflow {
            satellite,
            quantity,
        } => serde_json::json!({
            "kind": "numeric_overflow",
            "fields": {
                "satellite": satellite.to_string(),
                "quantity": quantity,
            },
        }),
        other => serde_json::json!({
            "kind": "unknown",
            "fields": {
                "message": other.to_string(),
            },
        }),
    }
}

fn map_satellite_event_error(fn_name: &str, err: &SatelliteEventError) -> SidereonStatus {
    set_last_error(format!("{fn_name}: {err}"));
    record_engine_error(
        SidereonEngineErrorFamily::SatelliteEvents,
        fn_name,
        satellite_event_error_value(err),
    );
    match err {
        SatelliteEventError::NoProducts
        | SatelliteEventError::EmptySeries
        | SatelliteEventError::MixedTimeScales { .. }
        | SatelliteEventError::InvalidOption { .. }
        | SatelliteEventError::InvalidSample { .. }
        | SatelliteEventError::Continuity(_)
        | SatelliteEventError::EventNotEnded { .. }
        | SatelliteEventError::SeedEpochOutsideEphemeris { .. }
        | SatelliteEventError::UnsupportedSystem(_)
        | SatelliteEventError::InvalidEvent { .. }
        | SatelliteEventError::InvalidTimeline { .. } => SidereonStatus::InvalidArgument,
        SatelliteEventError::NoPostEventEphemeris { .. }
        | SatelliteEventError::SeedStateUnavailable { .. }
        | SatelliteEventError::NumericOverflow { .. } => SidereonStatus::Solve,
        _ => SidereonStatus::Solve,
    }
}

unsafe fn satellite_selection_from_c(
    fn_name: &str,
    sel: &SidereonSatelliteSelection,
) -> Result<CoreSatelliteSelection, SidereonStatus> {
    match sel.kind {
        x if x == SidereonSatelliteSelectionKind::All as u32 => Ok(CoreSatelliteSelection::All),
        x if x == SidereonSatelliteSelectionKind::System as u32 => {
            let sys = gnss_system_from_c_code(fn_name, "satellites.system", sel.system)?;
            Ok(CoreSatelliteSelection::System(sys))
        }
        x if x == SidereonSatelliteSelectionKind::Satellites as u32 => {
            let slice = require_slice(
                sel.satellites,
                sel.satellite_count,
                fn_name,
                "satellites.satellites",
            )?;
            let mut ids = Vec::with_capacity(slice.len());
            for token in slice {
                ids.push(parse_satellite_token(fn_name, token.bytes.as_ptr())?);
            }
            Ok(CoreSatelliteSelection::Satellites(ids))
        }
        other => {
            set_last_error(format!(
                "{fn_name}: invalid SidereonSatelliteSelectionKind {other}"
            ));
            Err(SidereonStatus::InvalidArgument)
        }
    }
}

unsafe fn gap_fit_options_from_c(
    fn_name: &str,
    opts: &SidereonGapFitOptions,
) -> Result<CoreGapFitOptions, SidereonStatus> {
    if opts.abi_version != SIDEREON_GAP_FIT_OPTIONS_ABI_VERSION {
        set_last_error(format!(
            "{fn_name}: unsupported SidereonGapFitOptions abi_version {}",
            opts.abi_version
        ));
        return Err(SidereonStatus::InvalidArgument);
    }
    let mut core = CoreGapFitOptions::default();
    core.side_s = opts.side_s;
    core.min_side_samples = opts.min_side_samples;
    core.max_gap_s = opts.max_gap_s;
    core.bound_m = opts.bound_m;
    if opts.use_custom_fit {
        core.fit = orbit_fit_options_v2_from_c(fn_name, &opts.fit, opts.environment)?;
    }
    core.validity = if opts.permissive_ut1 {
        ValidityMode::Permissive
    } else {
        ValidityMode::Strict
    };
    Ok(core)
}

unsafe fn sp3_orbit_event_options_from_c(
    fn_name: &str,
    opts: *const SidereonSp3OrbitEventOptions,
) -> Result<CoreSp3OrbitEventOptions, SidereonStatus> {
    let Some(opts) = opts.as_ref() else {
        return Ok(CoreSp3OrbitEventOptions::default());
    };
    if opts.abi_version != SIDEREON_SP3_ORBIT_EVENT_OPTIONS_ABI_VERSION {
        set_last_error(format!(
            "{fn_name}: unsupported SidereonSp3OrbitEventOptions abi_version {}",
            opts.abi_version
        ));
        return Err(SidereonStatus::InvalidArgument);
    }
    let mut core = CoreSp3OrbitEventOptions::default();
    core.satellites = satellite_selection_from_c(fn_name, &opts.satellites)?;
    core.product_disagreement_bound_m = opts
        .has_product_disagreement_bound_m
        .then_some(opts.product_disagreement_bound_m);
    core.hold_out_tolerance_m = opts
        .has_hold_out_tolerance_m
        .then_some(opts.hold_out_tolerance_m);
    core.gap_fit = if opts.enable_gap_fit {
        Some(gap_fit_options_from_c(fn_name, &opts.gap_fit)?)
    } else {
        None
    };
    Ok(core)
}

unsafe fn clock_jump_options_from_c(
    fn_name: &str,
    opts: *const SidereonClockJumpOptions,
) -> Result<CoreClockJumpOptions, SidereonStatus> {
    let Some(opts) = opts.as_ref() else {
        return Ok(CoreClockJumpOptions::default());
    };
    if opts.abi_version != SIDEREON_CLOCK_JUMP_OPTIONS_ABI_VERSION {
        set_last_error(format!(
            "{fn_name}: unsupported SidereonClockJumpOptions abi_version {}",
            opts.abi_version
        ));
        return Err(SidereonStatus::InvalidArgument);
    }
    let mut core = CoreClockJumpOptions::default();
    core.satellites = satellite_selection_from_c(fn_name, &opts.satellites)?;
    core.threshold_sigmas = opts.threshold_sigmas;
    core.min_step_s = opts.min_step_s;
    core.min_differences = opts.min_differences;
    core.gap_factor = opts.gap_factor;
    Ok(core)
}

unsafe fn broadcast_event_options_from_c(
    fn_name: &str,
    opts: *const SidereonBroadcastEventOptions,
) -> Result<CoreBroadcastEventOptions, SidereonStatus> {
    let Some(opts) = opts.as_ref() else {
        return Ok(CoreBroadcastEventOptions::default());
    };
    if opts.abi_version != SIDEREON_BROADCAST_EVENT_OPTIONS_ABI_VERSION {
        set_last_error(format!(
            "{fn_name}: unsupported SidereonBroadcastEventOptions abi_version {}",
            opts.abi_version
        ));
        return Err(SidereonStatus::InvalidArgument);
    }
    let mut core = CoreBroadcastEventOptions::default();
    core.satellites = satellite_selection_from_c(fn_name, &opts.satellites)?;
    core.orbit_step_bound_m = opts.orbit_step_bound_m;
    core.clock_step_bound_s = opts.clock_step_bound_s;
    core.max_extrapolation_s = opts.max_extrapolation_s;
    Ok(core)
}

unsafe fn read_sp3_products<'a>(
    fn_name: &str,
    products: *const *const SidereonSp3,
    product_count: usize,
) -> Result<Vec<&'a Sp3>, SidereonStatus> {
    let raw_ptrs = require_slice(products, product_count, fn_name, "products")?;
    let mut out = Vec::with_capacity(raw_ptrs.len());
    for (idx, &ptr_item) in raw_ptrs.iter().enumerate() {
        let Some(sp3) = ptr_item.as_ref() else {
            set_last_error(format!("{fn_name}: null products[{idx}]"));
            return Err(SidereonStatus::NullPointer);
        };
        out.push(&sp3.inner);
    }
    Ok(out)
}

// --- Option defaults --------------------------------------------------------

/// Return default `SidereonSatelliteSelection` (`SatelliteSelection::All`).
#[no_mangle]
pub extern "C" fn sidereon_satellite_selection_default() -> SidereonSatelliteSelection {
    SidereonSatelliteSelection {
        kind: SidereonSatelliteSelectionKind::All as u32,
        system: SidereonGnssSystem::Gps as u32,
        satellites: ptr::null(),
        satellite_count: 0,
    }
}

/// Return default `SidereonGapFitOptions` matching `GapFitOptions::default()`.
#[no_mangle]
pub extern "C" fn sidereon_gap_fit_options_default() -> SidereonGapFitOptions {
    let d = CoreGapFitOptions::default();
    SidereonGapFitOptions {
        abi_version: SIDEREON_GAP_FIT_OPTIONS_ABI_VERSION,
        side_s: d.side_s,
        min_side_samples: d.min_side_samples,
        max_gap_s: d.max_gap_s,
        bound_m: d.bound_m,
        use_custom_fit: false,
        fit: orbit_fit_options_v2_from_core(&d.fit),
        environment: ptr::null(),
        permissive_ut1: matches!(d.validity, ValidityMode::Permissive),
    }
}

/// Return default `SidereonSp3OrbitEventOptions` matching `Sp3OrbitEventOptions::default()`.
#[no_mangle]
pub extern "C" fn sidereon_sp3_orbit_event_options_default() -> SidereonSp3OrbitEventOptions {
    let d = CoreSp3OrbitEventOptions::default();
    SidereonSp3OrbitEventOptions {
        abi_version: SIDEREON_SP3_ORBIT_EVENT_OPTIONS_ABI_VERSION,
        satellites: sidereon_satellite_selection_default(),
        has_product_disagreement_bound_m: d.product_disagreement_bound_m.is_some(),
        product_disagreement_bound_m: d.product_disagreement_bound_m.unwrap_or(0.0),
        has_hold_out_tolerance_m: d.hold_out_tolerance_m.is_some(),
        hold_out_tolerance_m: d.hold_out_tolerance_m.unwrap_or(0.0),
        enable_gap_fit: d.gap_fit.is_some(),
        gap_fit: sidereon_gap_fit_options_default(),
    }
}

/// Return default `SidereonClockJumpOptions` matching `ClockJumpOptions::default()`.
#[no_mangle]
pub extern "C" fn sidereon_clock_jump_options_default() -> SidereonClockJumpOptions {
    let d = CoreClockJumpOptions::default();
    SidereonClockJumpOptions {
        abi_version: SIDEREON_CLOCK_JUMP_OPTIONS_ABI_VERSION,
        satellites: sidereon_satellite_selection_default(),
        threshold_sigmas: d.threshold_sigmas,
        min_step_s: d.min_step_s,
        min_differences: d.min_differences,
        gap_factor: d.gap_factor,
    }
}

/// Return default `SidereonBroadcastEventOptions` matching `BroadcastEventOptions::default()`.
#[no_mangle]
pub extern "C" fn sidereon_broadcast_event_options_default() -> SidereonBroadcastEventOptions {
    let d = CoreBroadcastEventOptions::default();
    SidereonBroadcastEventOptions {
        abi_version: SIDEREON_BROADCAST_EVENT_OPTIONS_ABI_VERSION,
        satellites: sidereon_satellite_selection_default(),
        orbit_step_bound_m: d.orbit_step_bound_m,
        clock_step_bound_s: d.clock_step_bound_s,
        max_extrapolation_s: d.max_extrapolation_s,
    }
}

// --- Detectors --------------------------------------------------------------

/// Detect orbit maneuvers and discontinuities over a series of SP3 products
/// (`sidereon::satellite_events::sp3_orbit_events`). Release the report with
/// `sidereon_satellite_event_report_free`.
///
/// Safety: `products` points to `product_count` live `SidereonSp3*` handles (or
/// is NULL when `product_count == 0`); `options` is readable or NULL; `out_report`
/// points to writable handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sp3_orbit_events(
    products: *const *const SidereonSp3,
    product_count: usize,
    options: *const SidereonSp3OrbitEventOptions,
    out_report: *mut *mut SidereonSatelliteEventReport,
) -> SidereonStatus {
    const OP: &str = "sidereon_sp3_orbit_events";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_report = c_try!(require_out(out_report, OP, "out_report"));
        let result = (|| -> Result<CoreSatelliteEventReport, SidereonStatus> {
            let core_products = read_sp3_products(OP, products, product_count)?;
            let core_opts = sp3_orbit_event_options_from_c(OP, options)?;
            core_sp3_orbit_events(&core_products, &core_opts)
                .map_err(|err| map_satellite_event_error(OP, &err))
        })();
        match result {
            Ok(inner) => {
                write_boxed_handle(out_report, SidereonSatelliteEventReport { inner });
                SidereonStatus::Ok
            }
            Err(status) => {
                out_report.write(ptr::null_mut());
                status
            }
        }
    })
}

/// Detect clock events and phase jumps over a series of SP3 products
/// (`sidereon::satellite_events::sp3_clock_events`). Release the report with
/// `sidereon_satellite_event_report_free`.
///
/// Safety: `products` points to `product_count` live `SidereonSp3*` handles (or
/// is NULL when `product_count == 0`); `options` is readable or NULL; `out_report`
/// points to writable handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sp3_clock_events(
    products: *const *const SidereonSp3,
    product_count: usize,
    options: *const SidereonClockJumpOptions,
    out_report: *mut *mut SidereonSatelliteEventReport,
) -> SidereonStatus {
    const OP: &str = "sidereon_sp3_clock_events";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_report = c_try!(require_out(out_report, OP, "out_report"));
        let result = (|| -> Result<CoreSatelliteEventReport, SidereonStatus> {
            let core_products = read_sp3_products(OP, products, product_count)?;
            let core_opts = clock_jump_options_from_c(OP, options)?;
            core_sp3_clock_events(&core_products, &core_opts)
                .map_err(|err| map_satellite_event_error(OP, &err))
        })();
        match result {
            Ok(inner) => {
                write_boxed_handle(out_report, SidereonSatelliteEventReport { inner });
                SidereonStatus::Ok
            }
            Err(status) => {
                out_report.write(ptr::null_mut());
                status
            }
        }
    })
}

/// Detect phase jumps in one satellite's clock sample series
/// (`sidereon::satellite_events::clock_series_jumps`). Release the timeline
/// with `sidereon_satellite_timeline_free`.
///
/// Safety: `sat_id` is a bounded null-terminated satellite token; `samples`
/// points to `sample_count` readable `SidereonClockSample` rows (or is NULL
/// when `sample_count == 0`); `options` is readable or NULL; `out_timeline`
/// points to writable handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_clock_series_jumps(
    sat_id: *const c_char,
    samples: *const SidereonClockSample,
    sample_count: usize,
    options: *const SidereonClockJumpOptions,
    out_timeline: *mut *mut SidereonSatelliteTimeline,
) -> SidereonStatus {
    const OP: &str = "sidereon_clock_series_jumps";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_timeline = c_try!(require_out(out_timeline, OP, "out_timeline"));
        let result = (|| -> Result<CoreSatelliteTimeline, SidereonStatus> {
            let sat = parse_satellite_token(OP, sat_id)?;
            let raw_samples = require_slice(samples, sample_count, OP, "samples")?;
            let core_samples: Vec<CoreClockSample> = raw_samples
                .iter()
                .map(|s| CoreClockSample::new(s.epoch_j2000_s, s.clock_s))
                .collect();
            let core_opts = clock_jump_options_from_c(OP, options)?;
            core_clock_series_jumps(sat, &core_samples, &core_opts)
                .map_err(|err| map_satellite_event_error(OP, &err))
        })();
        match result {
            Ok(inner) => {
                write_boxed_handle(out_timeline, SidereonSatelliteTimeline { inner });
                SidereonStatus::Ok
            }
            Err(status) => {
                out_timeline.write(ptr::null_mut());
                status
            }
        }
    })
}

/// Detect outages, maneuvers, and clock steps in a broadcast navigation product
/// (`sidereon::satellite_events::broadcast_events`). Release the report with
/// `sidereon_satellite_event_report_free`.
///
/// Safety: `broadcast` is a live handle; `options` is readable or NULL;
/// `out_report` points to writable handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_events(
    broadcast: *const SidereonBroadcastEphemeris,
    options: *const SidereonBroadcastEventOptions,
    out_report: *mut *mut SidereonSatelliteEventReport,
) -> SidereonStatus {
    const OP: &str = "sidereon_broadcast_events";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_report = c_try!(require_out(out_report, OP, "out_report"));
        let result = (|| -> Result<CoreSatelliteEventReport, SidereonStatus> {
            let broadcast = require_ref(broadcast, OP, "broadcast")?;
            let core_opts = broadcast_event_options_from_c(OP, options)?;
            core_broadcast_events(broadcast.inner.as_ref(), &core_opts)
                .map_err(|err| map_satellite_event_error(OP, &err))
        })();
        match result {
            Ok(inner) => {
                write_boxed_handle(out_report, SidereonSatelliteEventReport { inner });
                SidereonStatus::Ok
            }
            Err(status) => {
                out_report.write(ptr::null_mut());
                status
            }
        }
    })
}

// --- Report accessors and combination ---------------------------------------

/// Read the report's `SidereonTimeScale` code (`SatelliteEventReport::time_scale`).
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_event_report_time_scale(
    report: *const SidereonSatelliteEventReport,
    out_time_scale: *mut u32,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_event_report_time_scale";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_time_scale, OP, "out_time_scale"));
        out.write(0);
        let report = c_try!(require_ref(report, OP, "report"));
        out.write(time_scale_to_c_code(report.inner.time_scale));
        SidereonStatus::Ok
    })
}

/// Read the number of satellites with timelines in `report`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_event_report_satellite_count(
    report: *const SidereonSatelliteEventReport,
    out_count: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_event_report_satellite_count";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_count, OP, "out_count"));
        out.write(0);
        let report = c_try!(require_ref(report, OP, "report"));
        out.write(report.inner.satellites.len());
        SidereonStatus::Ok
    })
}

/// Copy the satellite tokens present in `report` in sorted order using the
/// variable-length output contract.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_event_report_satellites(
    report: *const SidereonSatelliteEventReport,
    out: *mut SidereonSatelliteToken,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_event_report_satellites";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let report = c_try!(require_ref(report, OP, "report"));
        let values: Vec<SidereonSatelliteToken> = report
            .inner
            .satellites
            .keys()
            .copied()
            .map(satellite_token)
            .collect();
        c_try!(copy_prefix_to_c(
            OP,
            "out",
            &values,
            out,
            len,
            out_written,
            out_required,
        ));
        SidereonStatus::Ok
    })
}

/// Read summary metadata for one satellite's timeline in `report`
/// (`SatelliteEventReport::timeline`).
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_event_report_timeline_summary(
    report: *const SidereonSatelliteEventReport,
    sat_id: *const c_char,
    out_present: *mut bool,
    out_summary: *mut SidereonSatelliteTimelineSummary,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_event_report_timeline_summary";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        if !out_present.is_null() && !out_summary.is_null() {
            let outputs = [
                Some((
                    c_try!(checked_output_range(OP, out_present, 1, "out_present")),
                    "out_present",
                )),
                Some((
                    c_try!(checked_output_range(OP, out_summary, 1, "out_summary")),
                    "out_summary",
                )),
            ];
            c_try!(reject_overlapping_optional_outputs(OP, &outputs));
        }
        let out_present = c_try!(require_out(out_present, OP, "out_present"));
        let out_summary = c_try!(require_out(out_summary, OP, "out_summary"));
        out_present.write(false);
        out_summary.write(empty_timeline_summary());
        let report = c_try!(require_ref(report, OP, "report"));
        let sat = c_try!(parse_satellite_token(OP, sat_id));
        if let Some(timeline) = report.inner.timeline(sat) {
            out_present.write(true);
            out_summary.write(timeline_summary_to_c(timeline));
        }
        SidereonStatus::Ok
    })
}

/// Clone one satellite's timeline out of `report` as an owned
/// `SidereonSatelliteTimeline` handle (`SatelliteEventReport::timeline`).
/// Release with `sidereon_satellite_timeline_free`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_event_report_timeline(
    report: *const SidereonSatelliteEventReport,
    sat_id: *const c_char,
    out_present: *mut bool,
    out_timeline: *mut *mut SidereonSatelliteTimeline,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_event_report_timeline";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        if !out_present.is_null() && !out_timeline.is_null() {
            let outputs = [
                Some((
                    c_try!(checked_output_range(OP, out_present, 1, "out_present")),
                    "out_present",
                )),
                Some((
                    c_try!(checked_output_range(OP, out_timeline, 1, "out_timeline")),
                    "out_timeline",
                )),
            ];
            c_try!(reject_overlapping_optional_outputs(OP, &outputs));
        }
        let out_present = c_try!(require_out(out_present, OP, "out_present"));
        let out_timeline = c_try!(require_out(out_timeline, OP, "out_timeline"));
        out_present.write(false);
        out_timeline.write(ptr::null_mut());
        let report = c_try!(require_ref(report, OP, "report"));
        let sat = c_try!(parse_satellite_token(OP, sat_id));
        if let Some(timeline) = report.inner.timeline(sat) {
            out_present.write(true);
            write_boxed_handle(
                out_timeline,
                SidereonSatelliteTimeline {
                    inner: timeline.clone(),
                },
            );
        }
        SidereonStatus::Ok
    })
}

/// Read the total number of events across all satellites in `report`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_event_report_event_count(
    report: *const SidereonSatelliteEventReport,
    out_count: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_event_report_event_count";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_count, OP, "out_count"));
        out.write(0);
        let report = c_try!(require_ref(report, OP, "report"));
        out.write(report.inner.events().count());
        SidereonStatus::Ok
    })
}

/// Copy every event summary across all satellites in `report` in report order
/// (`SatelliteEventReport::events`).
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_event_report_events(
    report: *const SidereonSatelliteEventReport,
    out: *mut SidereonSatelliteEventSummary,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_event_report_events";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let report = c_try!(require_ref(report, OP, "report"));
        let values: Vec<SidereonSatelliteEventSummary> =
            report.inner.events().map(event_summary_to_c).collect();
        c_try!(copy_prefix_to_c(
            OP,
            "out",
            &values,
            out,
            len,
            out_written,
            out_required,
        ));
        SidereonStatus::Ok
    })
}

/// Clone the `flat_event_index`-th event across `report` as an owned
/// `SidereonSatelliteEvent` handle. Release with `sidereon_satellite_event_free`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_event_report_event(
    report: *const SidereonSatelliteEventReport,
    flat_event_index: usize,
    out_event: *mut *mut SidereonSatelliteEvent,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_event_report_event";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_event = c_try!(require_out(out_event, OP, "out_event"));
        out_event.write(ptr::null_mut());
        let report = c_try!(require_ref(report, OP, "report"));
        let Some(event) = report.inner.events().nth(flat_event_index) else {
            set_last_error(format!(
                "{OP}: flat_event_index {flat_event_index} out of range"
            ));
            return SidereonStatus::InvalidArgument;
        };
        write_boxed_handle(
            out_event,
            SidereonSatelliteEvent {
                inner: event.clone(),
            },
        );
        SidereonStatus::Ok
    })
}

/// Copy the evidence rows of the `flat_event_index`-th event across `report`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_event_report_event_evidence(
    report: *const SidereonSatelliteEventReport,
    flat_event_index: usize,
    out: *mut SidereonEventEvidence,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_event_report_event_evidence";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let report = c_try!(require_ref(report, OP, "report"));
        let Some(event) = report.inner.events().nth(flat_event_index) else {
            set_last_error(format!(
                "{OP}: flat_event_index {flat_event_index} out of range"
            ));
            return SidereonStatus::InvalidArgument;
        };
        let values: Vec<SidereonEventEvidence> =
            event.evidence.iter().map(event_evidence_to_c).collect();
        c_try!(copy_prefix_to_c(
            OP,
            "out",
            &values,
            out,
            len,
            out_written,
            out_required,
        ));
        SidereonStatus::Ok
    })
}

/// Copy the event-free arcs of every satellite in `report` for `target`
/// (`SatelliteEventReport::event_free_arcs`).
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_event_report_event_free_arcs(
    report: *const SidereonSatelliteEventReport,
    target: u32,
    out: *mut SidereonEventFreeArc,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_event_report_event_free_arcs";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let report = c_try!(require_ref(report, OP, "report"));
        let target = c_try!(fit_target_from_c(OP, target));
        let arcs = report.inner.event_free_arcs(target);
        let values: Vec<SidereonEventFreeArc> = arcs.iter().map(arc_to_c).collect();
        c_try!(copy_prefix_to_c(
            OP,
            "out",
            &values,
            out,
            len,
            out_written,
            out_required,
        ));
        SidereonStatus::Ok
    })
}

/// Combine two reports in the same time scale into a newly owned report
/// (`SatelliteEventReport::combine`). Both inputs remain owned by the caller;
/// release the combined report with `sidereon_satellite_event_report_free`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_event_report_combine(
    first: *const SidereonSatelliteEventReport,
    other: *const SidereonSatelliteEventReport,
    out_combined: *mut *mut SidereonSatelliteEventReport,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_event_report_combine";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_combined = c_try!(require_out(out_combined, OP, "out_combined"));
        let result = (|| -> Result<CoreSatelliteEventReport, SidereonStatus> {
            let first = require_ref(first, OP, "first")?;
            let other = require_ref(other, OP, "other")?;
            first
                .inner
                .clone()
                .combine(other.inner.clone())
                .map_err(|err| map_satellite_event_error(OP, &err))
        })();
        match result {
            Ok(inner) => {
                write_boxed_handle(out_combined, SidereonSatelliteEventReport { inner });
                SidereonStatus::Ok
            }
            Err(status) => {
                out_combined.write(ptr::null_mut());
                status
            }
        }
    })
}

/// Release an owned `SidereonSatelliteEventReport`. Passing NULL is a no-op.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_event_report_free(
    report: *mut SidereonSatelliteEventReport,
) {
    ffi_boundary("sidereon_satellite_event_report_free", (), || {
        free_boxed(report);
    });
}

// --- Timeline accessors -----------------------------------------------------

/// Read summary metadata of a `SidereonSatelliteTimeline`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_timeline_summary(
    timeline: *const SidereonSatelliteTimeline,
    out_summary: *mut SidereonSatelliteTimelineSummary,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_timeline_summary";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_summary, OP, "out_summary"));
        out.write(empty_timeline_summary());
        let timeline = c_try!(require_ref(timeline, OP, "timeline"));
        out.write(timeline_summary_to_c(&timeline.inner));
        SidereonStatus::Ok
    })
}

/// Copy all events in `timeline` in start order (`SatelliteTimeline::events`).
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_timeline_events(
    timeline: *const SidereonSatelliteTimeline,
    out: *mut SidereonSatelliteEventSummary,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_timeline_events";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let timeline = c_try!(require_ref(timeline, OP, "timeline"));
        let values: Vec<SidereonSatelliteEventSummary> = timeline
            .inner
            .events
            .iter()
            .map(event_summary_to_c)
            .collect();
        c_try!(copy_prefix_to_c(
            OP,
            "out",
            &values,
            out,
            len,
            out_written,
            out_required,
        ));
        SidereonStatus::Ok
    })
}

/// Copy events of one `SidereonSatelliteEventKind` in `timeline` in order
/// (`SatelliteTimeline::events_of`).
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_timeline_events_of(
    timeline: *const SidereonSatelliteTimeline,
    kind: u32,
    out: *mut SidereonSatelliteEventSummary,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_timeline_events_of";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let timeline = c_try!(require_ref(timeline, OP, "timeline"));
        let kind = c_try!(satellite_event_kind_from_c(OP, kind));
        let values: Vec<SidereonSatelliteEventSummary> = timeline
            .inner
            .events_of(kind)
            .map(event_summary_to_c)
            .collect();
        c_try!(copy_prefix_to_c(
            OP,
            "out",
            &values,
            out,
            len,
            out_written,
            out_required,
        ));
        SidereonStatus::Ok
    })
}

/// Clone the `event_index`-th event of `timeline` as an owned
/// `SidereonSatelliteEvent` handle. Release with `sidereon_satellite_event_free`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_timeline_event(
    timeline: *const SidereonSatelliteTimeline,
    event_index: usize,
    out_event: *mut *mut SidereonSatelliteEvent,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_timeline_event";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_event = c_try!(require_out(out_event, OP, "out_event"));
        out_event.write(ptr::null_mut());
        let timeline = c_try!(require_ref(timeline, OP, "timeline"));
        let Some(event) = timeline.inner.events.get(event_index) else {
            set_last_error(format!("{OP}: event_index {event_index} out of range"));
            return SidereonStatus::InvalidArgument;
        };
        write_boxed_handle(
            out_event,
            SidereonSatelliteEvent {
                inner: event.clone(),
            },
        );
        SidereonStatus::Ok
    })
}

/// Copy the evidence entries attached to the `event_index`-th event of `timeline`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_timeline_event_evidence(
    timeline: *const SidereonSatelliteTimeline,
    event_index: usize,
    out: *mut SidereonEventEvidence,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_timeline_event_evidence";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let timeline = c_try!(require_ref(timeline, OP, "timeline"));
        let Some(event) = timeline.inner.events.get(event_index) else {
            set_last_error(format!("{OP}: event_index {event_index} out of range"));
            return SidereonStatus::InvalidArgument;
        };
        let values: Vec<SidereonEventEvidence> =
            event.evidence.iter().map(event_evidence_to_c).collect();
        c_try!(copy_prefix_to_c(
            OP,
            "out",
            &values,
            out,
            len,
            out_written,
            out_required,
        ));
        SidereonStatus::Ok
    })
}

/// Copy spans of `timeline` no test could examine (`SatelliteTimeline::untested`).
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_timeline_untested(
    timeline: *const SidereonSatelliteTimeline,
    out: *mut SidereonUntestedInterval,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_timeline_untested";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let timeline = c_try!(require_ref(timeline, OP, "timeline"));
        let values: Vec<SidereonUntestedInterval> =
            timeline.inner.untested.iter().map(untested_to_c).collect();
        c_try!(copy_prefix_to_c(
            OP,
            "out",
            &values,
            out,
            len,
            out_written,
            out_required,
        ));
        SidereonStatus::Ok
    })
}

/// Length of event-free data after the `event_index`-th event in `timeline`,
/// seconds (`SatelliteTimeline::clean_history_after_s`). Sets `*out_present`
/// to false when `event_index` is out of range, when the event has no end, or
/// when bounds are invalid.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_timeline_clean_history_after_s(
    timeline: *const SidereonSatelliteTimeline,
    event_index: usize,
    out_present: *mut bool,
    out_history_s: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_timeline_clean_history_after_s";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        if !out_present.is_null() && !out_history_s.is_null() {
            let outputs = [
                Some((
                    c_try!(checked_output_range(OP, out_present, 1, "out_present")),
                    "out_present",
                )),
                Some((
                    c_try!(checked_output_range(OP, out_history_s, 1, "out_history_s")),
                    "out_history_s",
                )),
            ];
            c_try!(reject_overlapping_optional_outputs(OP, &outputs));
        }
        let out_present = c_try!(require_out(out_present, OP, "out_present"));
        let out_history_s = c_try!(require_out(out_history_s, OP, "out_history_s"));
        out_present.write(false);
        out_history_s.write(0.0);
        let timeline = c_try!(require_ref(timeline, OP, "timeline"));
        if let Some(history_s) = timeline.inner.clean_history_after_s(event_index) {
            out_present.write(true);
            out_history_s.write(history_s);
        }
        SidereonStatus::Ok
    })
}

/// Copy maximal event-free arcs of `timeline` for `target`
/// (`SatelliteTimeline::event_free_arcs`).
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_timeline_event_free_arcs(
    timeline: *const SidereonSatelliteTimeline,
    target: u32,
    out: *mut SidereonEventFreeArc,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_timeline_event_free_arcs";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let timeline = c_try!(require_ref(timeline, OP, "timeline"));
        let target = c_try!(fit_target_from_c(OP, target));
        let arcs = timeline.inner.event_free_arcs(target);
        let values: Vec<SidereonEventFreeArc> = arcs.iter().map(arc_to_c).collect();
        c_try!(copy_prefix_to_c(
            OP,
            "out",
            &values,
            out,
            len,
            out_written,
            out_required,
        ));
        SidereonStatus::Ok
    })
}

/// Release an owned `SidereonSatelliteTimeline`. Passing NULL is a no-op.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_timeline_free(
    timeline: *mut SidereonSatelliteTimeline,
) {
    ffi_boundary("sidereon_satellite_timeline_free", (), || {
        free_boxed(timeline);
    });
}

// --- Event handle accessors -------------------------------------------------

/// Read summary fields of an owned `SidereonSatelliteEvent`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_event_summary(
    event: *const SidereonSatelliteEvent,
    out_summary: *mut SidereonSatelliteEventSummary,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_event_summary";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_summary, OP, "out_summary"));
        out.write(empty_event_summary());
        let event = c_try!(require_ref(event, OP, "event"));
        out.write(event_summary_to_c(&event.inner));
        SidereonStatus::Ok
    })
}

/// Read the strongest measured size of an owned `SidereonSatelliteEvent`
/// (`SatelliteEvent::size`).
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_event_size(
    event: *const SidereonSatelliteEvent,
    out_size: *mut SidereonEventSize,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_event_size";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_size, OP, "out_size"));
        out.write(SidereonEventSize::default());
        let event = c_try!(require_ref(event, OP, "event"));
        out.write(event_size_to_c(event.inner.size()));
        SidereonStatus::Ok
    })
}

/// Copy the evidence list of an owned `SidereonSatelliteEvent`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_event_evidence(
    event: *const SidereonSatelliteEvent,
    out: *mut SidereonEventEvidence,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_event_evidence";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let event = c_try!(require_ref(event, OP, "event"));
        let values: Vec<SidereonEventEvidence> = event
            .inner
            .evidence
            .iter()
            .map(event_evidence_to_c)
            .collect();
        c_try!(copy_prefix_to_c(
            OP,
            "out",
            &values,
            out,
            len,
            out_written,
            out_required,
        ));
        SidereonStatus::Ok
    })
}

/// Update `start_j2000_s` and optional `end_j2000_s` on an owned
/// `SidereonSatelliteEvent` (`has_end_j2000_s == false` marks an open-ended event).
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_event_set_bounds(
    event: *mut SidereonSatelliteEvent,
    start_j2000_s: f64,
    has_end_j2000_s: bool,
    end_j2000_s: f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_event_set_bounds";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let event = c_try!(require_mut(event, OP, "event"));
        event.inner.start_j2000_s = start_j2000_s;
        event.inner.end_j2000_s = has_end_j2000_s.then_some(end_j2000_s);
        SidereonStatus::Ok
    })
}

/// Release an owned `SidereonSatelliteEvent`. Passing NULL is a no-op.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_event_free(event: *mut SidereonSatelliteEvent) {
    ffi_boundary("sidereon_satellite_event_free", (), || {
        free_boxed(event);
    });
}

// --- Post-event recovery seed -----------------------------------------------

/// Seed the orbit and clock state of a satellite after `event` from the first
/// clean healthy broadcast data set following it
/// (`sidereon::satellite_events::post_event_broadcast_seed`).
///
/// When `has_epoch_j2000_s` is false, evaluates at the selected data set's `toe`.
///
/// Safety: `broadcast` and `event` must be live handles; `options` is readable
/// or NULL for defaults; `out_seed` points to writable `SidereonPostEventSeed`
/// storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_post_event_broadcast_seed(
    broadcast: *const SidereonBroadcastEphemeris,
    event: *const SidereonSatelliteEvent,
    has_epoch_j2000_s: bool,
    epoch_j2000_s: f64,
    options: *const SidereonBroadcastEventOptions,
    out_seed: *mut SidereonPostEventSeed,
) -> SidereonStatus {
    const OP: &str = "sidereon_post_event_broadcast_seed";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_seed = c_try!(require_out(out_seed, OP, "out_seed"));
        let result = (|| -> Result<CorePostEventSeed, SidereonStatus> {
            let broadcast = require_ref(broadcast, OP, "broadcast")?;
            let event = require_ref(event, OP, "event")?;
            let core_opts = broadcast_event_options_from_c(OP, options)?;
            let epoch = has_epoch_j2000_s.then_some(epoch_j2000_s);
            core_post_event_broadcast_seed(
                broadcast.inner.as_ref(),
                &event.inner,
                epoch,
                &core_opts,
            )
            .map_err(|err| map_satellite_event_error(OP, &err))
        })();
        match result {
            Ok(seed) => {
                out_seed.write(post_event_seed_to_c(&seed));
                SidereonStatus::Ok
            }
            Err(status) => {
                out_seed.write(empty_post_event_seed());
                status
            }
        }
    })
}

/// Post-event history a fit has at `epoch_j2000_s`, seconds
/// (`PostEventSeed::history_s_at`).
///
/// Safety: `seed` points to a readable `SidereonPostEventSeed`; `out_history_s`
/// points to writable double storage (`out_history_s` may alias a field of `seed`).
#[no_mangle]
pub unsafe extern "C" fn sidereon_post_event_seed_history_s_at(
    seed: *const SidereonPostEventSeed,
    epoch_j2000_s: f64,
    out_history_s: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_post_event_seed_history_s_at";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_history_s, OP, "out_history_s"));
        let post_event_s = match require_ref(seed, OP, "seed") {
            Ok(seed) => seed.post_event_j2000_s,
            Err(status) => {
                out.write(0.0);
                return status;
            }
        };
        out.write((epoch_j2000_s - post_event_s).max(0.0));
        SidereonStatus::Ok
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine_error::{
        sidereon_last_engine_error_info, sidereon_last_engine_error_payload,
    };
    use sidereon_core::astro::time::model::TimeScale;
    use sidereon_core::ephemeris::{ContinuityOptionRejection, ContinuityOptionsError};
    use std::path::PathBuf;

    fn read_last_engine_error() -> (SidereonEngineErrorFamily, serde_json::Value) {
        let mut info = SidereonEngineErrorInfo {
            family: SidereonEngineErrorFamily::None,
            payload_len: 0,
        };
        assert_eq!(
            unsafe { sidereon_last_engine_error_info(&mut info) },
            SidereonStatus::Ok
        );
        let mut buf = vec![0u8; info.payload_len + 1];
        let mut written = 0usize;
        let mut required = 0usize;
        assert_eq!(
            unsafe {
                sidereon_last_engine_error_payload(
                    buf.as_mut_ptr(),
                    buf.len(),
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        let json: serde_json::Value =
            serde_json::from_slice(&buf[..written]).expect("valid satellite_events error JSON");
        (info.family, json)
    }

    fn assert_event_matches_core(
        got_summary: &SidereonSatelliteEventSummary,
        got_evidence: &[SidereonEventEvidence],
        exp: &CoreSatelliteEvent,
    ) {
        assert_eq!(
            got_summary.satellite.bytes,
            satellite_token(exp.satellite).bytes
        );
        assert_eq!(got_summary.kind, satellite_event_kind_to_c(exp.kind));
        assert_eq!(
            got_summary.start_j2000_s.to_bits(),
            exp.start_j2000_s.to_bits()
        );
        assert_eq!(got_summary.has_end_j2000_s, exp.end_j2000_s.is_some());
        if let Some(end_s) = exp.end_j2000_s {
            assert_eq!(got_summary.end_j2000_s.to_bits(), end_s.to_bits());
        } else {
            assert_eq!(got_summary.end_j2000_s.to_bits(), 0.0_f64.to_bits());
        }
        let exp_size = event_size_to_c(exp.size());
        assert_eq!(got_summary.size.kind, exp_size.kind);
        assert_eq!(got_summary.size.value.to_bits(), exp_size.value.to_bits());
        assert_eq!(got_summary.evidence_count, exp.evidence.len());
        assert_eq!(got_evidence.len(), exp.evidence.len());
        for (g, e) in got_evidence.iter().zip(&exp.evidence) {
            let ec = event_evidence_to_c(e);
            assert_eq!(g.kind, ec.kind);
            assert_eq!(g.records, ec.records);
            assert_eq!(g.samples, ec.samples);
            assert_eq!(g.health, ec.health);
            assert_eq!(g.separation_m.to_bits(), ec.separation_m.to_bits());
            assert_eq!(g.bound_m.to_bits(), ec.bound_m.to_bits());
            assert_eq!(g.residual_m.to_bits(), ec.residual_m.to_bits());
            assert_eq!(g.tolerance_m.to_bits(), ec.tolerance_m.to_bits());
            assert_eq!(g.rms_3d_m.to_bits(), ec.rms_3d_m.to_bits());
            assert_eq!(g.toe_offset_s.to_bits(), ec.toe_offset_s.to_bits());
            assert_eq!(
                g.semi_major_axis_step_m.to_bits(),
                ec.semi_major_axis_step_m.to_bits()
            );
            assert_eq!(
                g.along_track_delta_v_m_s.to_bits(),
                ec.along_track_delta_v_m_s.to_bits()
            );
            assert_eq!(g.step_s.to_bits(), ec.step_s.to_bits());
            assert_eq!(g.bound_s.to_bits(), ec.bound_s.to_bits());
            assert_eq!(g.noise_s.to_bits(), ec.noise_s.to_bits());
            assert_eq!(g.threshold_sigmas.to_bits(), ec.threshold_sigmas.to_bits());
        }
    }

    fn assert_seed_matches_core(got: &SidereonPostEventSeed, exp: &CorePostEventSeed) {
        assert_eq!(got.satellite.bytes, satellite_token(exp.satellite).bytes);
        assert_eq!(got.epoch_j2000_s.to_bits(), exp.epoch_j2000_s.to_bits());
        for i in 0..3 {
            assert_eq!(
                got.position_ecef_m[i].to_bits(),
                exp.position_ecef_m[i].to_bits()
            );
            assert_eq!(
                got.velocity_ecef_m_s[i].to_bits(),
                exp.velocity_ecef_m_s[i].to_bits()
            );
        }
        assert_eq!(got.clock_s.to_bits(), exp.clock_s.to_bits());
        assert_eq!(got.clock_drift_s_s.to_bits(), exp.clock_drift_s_s.to_bits());
        assert_eq!(got.toe_j2000_s.to_bits(), exp.toe_j2000_s.to_bits());
        assert_eq!(
            got.transmitted_j2000_s.to_bits(),
            exp.transmitted_j2000_s.to_bits()
        );
        assert_eq!(
            got.post_event_j2000_s.to_bits(),
            exp.post_event_j2000_s.to_bits()
        );
        assert_eq!(got.has_issue_of_data, exp.issue_of_data.is_some());
        if let Some(issue) = exp.issue_of_data {
            assert_eq!(got.issue_of_data_issue, issue.issue);
            assert_eq!(got.issue_of_data_message, nav_message_to_c(issue.message));
        }
        assert_eq!(got.has_sv_accuracy_m, exp.sv_accuracy_m.is_some());
        if let Some(acc) = exp.sv_accuracy_m {
            assert_eq!(got.sv_accuracy_m.to_bits(), acc.to_bits());
        }
        assert_eq!(
            got.broadcast_history_s.to_bits(),
            exp.broadcast_history_s.to_bits()
        );
    }

    #[test]
    fn g03_maneuver_2024_01_05_matches_engine_bit_for_bit() {
        let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let sp3_004_bytes = std::fs::read(
            manifest.join("tests/fixtures/sp3/IGS0OPSFIN_20240040000_01D_15M_ORB_G03_G04_G05.SP3"),
        )
        .expect("read SP3 2024004");
        let sp3_005_bytes = std::fs::read(
            manifest.join("tests/fixtures/sp3/IGS0OPSFIN_20240050000_01D_15M_ORB_G03_G04_G05.SP3"),
        )
        .expect("read SP3 2024005");
        let sp3_006_bytes = std::fs::read(
            manifest.join("tests/fixtures/sp3/IGS0OPSFIN_20240060000_01D_15M_ORB_G03_G04_G05.SP3"),
        )
        .expect("read SP3 2024006");
        let nav_005_bytes = std::fs::read(
            manifest.join("tests/fixtures/nav/BRDC00IGS_R_20240050000_01D_MN_G03_G04_G05.rnx"),
        )
        .expect("read NAV 2024005");

        unsafe {
            let mut sp3_004: *mut SidereonSp3 = ptr::null_mut();
            let mut sp3_005: *mut SidereonSp3 = ptr::null_mut();
            let mut sp3_006: *mut SidereonSp3 = ptr::null_mut();
            let mut nav_005: *mut SidereonBroadcastEphemeris = ptr::null_mut();
            assert_eq!(
                sidereon_sp3_load(sp3_004_bytes.as_ptr(), sp3_004_bytes.len(), &mut sp3_004),
                SidereonStatus::Ok
            );
            assert_eq!(
                sidereon_sp3_load(sp3_005_bytes.as_ptr(), sp3_005_bytes.len(), &mut sp3_005),
                SidereonStatus::Ok
            );
            assert_eq!(
                sidereon_sp3_load(sp3_006_bytes.as_ptr(), sp3_006_bytes.len(), &mut sp3_006),
                SidereonStatus::Ok
            );
            assert_eq!(
                sidereon_broadcast_ephemeris_parse_nav(
                    nav_005_bytes.as_ptr(),
                    nav_005_bytes.len(),
                    &mut nav_005,
                ),
                SidereonStatus::Ok
            );

            let sp3_ptrs: [*const SidereonSp3; 3] = [sp3_004, sp3_005, sp3_006];
            let core_sp3s: [&Sp3; 3] = [&(*sp3_004).inner, &(*sp3_005).inner, &(*sp3_006).inner];
            let core_nav = (*nav_005).inner.as_ref();
            let g03 = GnssSatelliteId::new(GnssSystem::Gps, 3).expect("G03");

            // 1. sp3_orbit_events across 2024-01-04..06
            let orbit_opts = sidereon_sp3_orbit_event_options_default();
            let mut orbit_report: *mut SidereonSatelliteEventReport = ptr::null_mut();
            assert_eq!(
                sidereon_sp3_orbit_events(
                    sp3_ptrs.as_ptr(),
                    sp3_ptrs.len(),
                    &orbit_opts,
                    &mut orbit_report,
                ),
                SidereonStatus::Ok
            );
            let exp_orbit = core_sp3_orbit_events(&core_sp3s, &CoreSp3OrbitEventOptions::default())
                .expect("core sp3_orbit_events");

            let mut ts = 0u32;
            assert_eq!(
                sidereon_satellite_event_report_time_scale(orbit_report, &mut ts),
                SidereonStatus::Ok
            );
            assert_eq!(ts, time_scale_to_c_code(exp_orbit.time_scale));

            let mut sat_count = 0usize;
            assert_eq!(
                sidereon_satellite_event_report_satellite_count(orbit_report, &mut sat_count),
                SidereonStatus::Ok
            );
            assert_eq!(sat_count, exp_orbit.satellites.len());

            let mut sat_tokens = vec![empty_sat_token(); sat_count];
            let (mut w, mut r) = (0usize, 0usize);
            assert_eq!(
                sidereon_satellite_event_report_satellites(
                    orbit_report,
                    sat_tokens.as_mut_ptr(),
                    sat_tokens.len(),
                    &mut w,
                    &mut r,
                ),
                SidereonStatus::Ok
            );
            assert_eq!(w, sat_count);
            assert_eq!(r, sat_count);
            for (got_tok, &exp_sat) in sat_tokens.iter().zip(exp_orbit.satellites.keys()) {
                assert_eq!(got_tok.bytes, satellite_token(exp_sat).bytes);
            }

            // Inspect G03 orbit timeline, event, evidence, untested spans, clean history, and arcs
            let mut has_tl = false;
            let mut tl_sum = empty_timeline_summary();
            assert_eq!(
                sidereon_satellite_event_report_timeline_summary(
                    orbit_report,
                    c"G03".as_ptr(),
                    &mut has_tl,
                    &mut tl_sum,
                ),
                SidereonStatus::Ok
            );
            assert!(has_tl);
            let exp_g03_orbit = exp_orbit.timeline(g03).expect("G03 orbit timeline");
            assert_eq!(
                tl_sum.first_j2000_s.to_bits(),
                exp_g03_orbit.first_j2000_s.to_bits()
            );
            assert_eq!(
                tl_sum.last_j2000_s.to_bits(),
                exp_g03_orbit.last_j2000_s.to_bits()
            );
            assert_eq!(tl_sum.event_count, exp_g03_orbit.events.len());
            assert_eq!(tl_sum.untested_count, exp_g03_orbit.untested.len());
            assert_eq!(tl_sum.event_count, 1);

            let mut g03_tl: *mut SidereonSatelliteTimeline = ptr::null_mut();
            assert_eq!(
                sidereon_satellite_event_report_timeline(
                    orbit_report,
                    c"G03".as_ptr(),
                    &mut has_tl,
                    &mut g03_tl,
                ),
                SidereonStatus::Ok
            );
            assert!(has_tl && !g03_tl.is_null());

            let mut evs = vec![empty_event_summary(); tl_sum.event_count];
            assert_eq!(
                sidereon_satellite_timeline_events(
                    g03_tl,
                    evs.as_mut_ptr(),
                    evs.len(),
                    &mut w,
                    &mut r,
                ),
                SidereonStatus::Ok
            );
            assert_eq!(w, 1);
            let mut ev_evidence = vec![SidereonEventEvidence::default(); evs[0].evidence_count];
            assert_eq!(
                sidereon_satellite_timeline_event_evidence(
                    g03_tl,
                    0,
                    ev_evidence.as_mut_ptr(),
                    ev_evidence.len(),
                    &mut w,
                    &mut r,
                ),
                SidereonStatus::Ok
            );
            assert_eq!(w, evs[0].evidence_count);
            assert_event_matches_core(&evs[0], &ev_evidence, &exp_g03_orbit.events[0]);

            // events_of filter
            let mut maneuver_evs = vec![empty_event_summary(); 4];
            assert_eq!(
                sidereon_satellite_timeline_events_of(
                    g03_tl,
                    SidereonSatelliteEventKind::Maneuver as u32,
                    maneuver_evs.as_mut_ptr(),
                    maneuver_evs.len(),
                    &mut w,
                    &mut r,
                ),
                SidereonStatus::Ok
            );
            assert_eq!(w, 1);
            assert_eq!(
                sidereon_satellite_timeline_events_of(
                    g03_tl,
                    SidereonSatelliteEventKind::ClockJump as u32,
                    maneuver_evs.as_mut_ptr(),
                    maneuver_evs.len(),
                    &mut w,
                    &mut r,
                ),
                SidereonStatus::Ok
            );
            assert_eq!(w, 0);

            // Untested spans match bit-for-bit
            let mut untested = vec![SidereonUntestedInterval::default(); tl_sum.untested_count];
            assert_eq!(
                sidereon_satellite_timeline_untested(
                    g03_tl,
                    untested.as_mut_ptr(),
                    untested.len(),
                    &mut w,
                    &mut r,
                ),
                SidereonStatus::Ok
            );
            assert_eq!(w, exp_g03_orbit.untested.len());
            for (g, e) in untested.iter().zip(&exp_g03_orbit.untested) {
                assert_eq!(g.start_j2000_s.to_bits(), e.start_j2000_s.to_bits());
                assert_eq!(g.end_j2000_s.to_bits(), e.end_j2000_s.to_bits());
                assert_eq!(g.reason, untested_reason_to_c(e.reason));
            }

            // clean_history_after_s matches bit-for-bit
            let mut has_hist = false;
            let mut hist_s = 0.0;
            assert_eq!(
                sidereon_satellite_timeline_clean_history_after_s(
                    g03_tl,
                    0,
                    &mut has_hist,
                    &mut hist_s,
                ),
                SidereonStatus::Ok
            );
            let exp_hist = exp_g03_orbit
                .clean_history_after_s(0)
                .expect("clean_history_after_s");
            assert!(has_hist);
            assert_eq!(hist_s.to_bits(), exp_hist.to_bits());

            // event_free_arcs for all 3 FitTargets match bit-for-bit on both timeline and report
            for (c_target, core_target) in [
                (SidereonFitTarget::Orbit as u32, CoreFitTarget::Orbit),
                (SidereonFitTarget::Clock as u32, CoreFitTarget::Clock),
                (
                    SidereonFitTarget::OrbitAndClock as u32,
                    CoreFitTarget::OrbitAndClock,
                ),
            ] {
                let exp_tl_arcs = exp_g03_orbit.event_free_arcs(core_target);
                assert_eq!(
                    sidereon_satellite_timeline_event_free_arcs(
                        g03_tl,
                        c_target,
                        ptr::null_mut(),
                        0,
                        &mut w,
                        &mut r,
                    ),
                    SidereonStatus::Ok
                );
                assert_eq!(r, exp_tl_arcs.len());
                let mut got_arcs = vec![
                    SidereonEventFreeArc {
                        satellite: empty_sat_token(),
                        start_j2000_s: 0.0,
                        end_j2000_s: 0.0,
                        duration_s: 0.0,
                    };
                    r
                ];
                assert_eq!(
                    sidereon_satellite_timeline_event_free_arcs(
                        g03_tl,
                        c_target,
                        got_arcs.as_mut_ptr(),
                        got_arcs.len(),
                        &mut w,
                        &mut r,
                    ),
                    SidereonStatus::Ok
                );
                for (g, e) in got_arcs.iter().zip(&exp_tl_arcs) {
                    assert_eq!(g.satellite.bytes, satellite_token(e.satellite).bytes);
                    assert_eq!(g.start_j2000_s.to_bits(), e.start_j2000_s.to_bits());
                    assert_eq!(g.end_j2000_s.to_bits(), e.end_j2000_s.to_bits());
                    assert_eq!(g.duration_s.to_bits(), e.duration_s().to_bits());
                }

                let exp_rep_arcs = exp_orbit.event_free_arcs(core_target);
                assert_eq!(
                    sidereon_satellite_event_report_event_free_arcs(
                        orbit_report,
                        c_target,
                        ptr::null_mut(),
                        0,
                        &mut w,
                        &mut r,
                    ),
                    SidereonStatus::Ok
                );
                assert_eq!(r, exp_rep_arcs.len());
            }

            // 2. sp3_clock_events
            let clk_opts = sidereon_clock_jump_options_default();
            let mut clk_report: *mut SidereonSatelliteEventReport = ptr::null_mut();
            assert_eq!(
                sidereon_sp3_clock_events(
                    sp3_ptrs.as_ptr(),
                    sp3_ptrs.len(),
                    &clk_opts,
                    &mut clk_report,
                ),
                SidereonStatus::Ok
            );
            let exp_clk = core_sp3_clock_events(&core_sp3s, &CoreClockJumpOptions::default())
                .expect("core sp3_clock_events");
            let mut clk_ev_count = 0usize;
            assert_eq!(
                sidereon_satellite_event_report_event_count(clk_report, &mut clk_ev_count),
                SidereonStatus::Ok
            );
            assert_eq!(clk_ev_count, exp_clk.events().count());
            let mut clk_evs = vec![empty_event_summary(); clk_ev_count];
            assert_eq!(
                sidereon_satellite_event_report_events(
                    clk_report,
                    clk_evs.as_mut_ptr(),
                    clk_evs.len(),
                    &mut w,
                    &mut r,
                ),
                SidereonStatus::Ok
            );
            for (idx, (g, e)) in clk_evs.iter().zip(exp_clk.events()).enumerate() {
                let mut ev_ev = vec![SidereonEventEvidence::default(); g.evidence_count];
                assert_eq!(
                    sidereon_satellite_event_report_event_evidence(
                        clk_report,
                        idx,
                        ev_ev.as_mut_ptr(),
                        ev_ev.len(),
                        &mut w,
                        &mut r,
                    ),
                    SidereonStatus::Ok
                );
                assert_event_matches_core(g, &ev_ev, e);
            }

            // 3. clock_series_jumps over synthetic step matching core bit-for-bit
            let c_samples: Vec<SidereonClockSample> = (0..40)
                .map(|i| {
                    let t = 30.0 * f64::from(i);
                    let step = if i > 20 { 5.0e-9 } else { 0.0 };
                    SidereonClockSample {
                        epoch_j2000_s: 7.5e8 + t,
                        clock_s: 1.0e-4 + 1.0e-11 * t + step,
                    }
                })
                .collect();
            let core_samples: Vec<CoreClockSample> = c_samples
                .iter()
                .map(|s| CoreClockSample::new(s.epoch_j2000_s, s.clock_s))
                .collect();
            let mut jump_tl: *mut SidereonSatelliteTimeline = ptr::null_mut();
            assert_eq!(
                sidereon_clock_series_jumps(
                    c"G03".as_ptr(),
                    c_samples.as_ptr(),
                    c_samples.len(),
                    &clk_opts,
                    &mut jump_tl,
                ),
                SidereonStatus::Ok
            );
            let exp_jump_tl =
                core_clock_series_jumps(g03, &core_samples, &CoreClockJumpOptions::default())
                    .expect("core clock_series_jumps");
            let mut jsum = empty_timeline_summary();
            assert_eq!(
                sidereon_satellite_timeline_summary(jump_tl, &mut jsum),
                SidereonStatus::Ok
            );
            assert_eq!(jsum.event_count, exp_jump_tl.events.len());
            assert_eq!(jsum.event_count, 1);
            let mut jevs = vec![empty_event_summary(); 1];
            assert_eq!(
                sidereon_satellite_timeline_events(
                    jump_tl,
                    jevs.as_mut_ptr(),
                    jevs.len(),
                    &mut w,
                    &mut r,
                ),
                SidereonStatus::Ok
            );
            let mut jev_ev = vec![SidereonEventEvidence::default(); jevs[0].evidence_count];
            assert_eq!(
                sidereon_satellite_timeline_event_evidence(
                    jump_tl,
                    0,
                    jev_ev.as_mut_ptr(),
                    jev_ev.len(),
                    &mut w,
                    &mut r,
                ),
                SidereonStatus::Ok
            );
            assert_event_matches_core(&jevs[0], &jev_ev, &exp_jump_tl.events[0]);

            // 4. broadcast_events on 2024-01-05 IGS broadcast nav
            let bcast_opts = sidereon_broadcast_event_options_default();
            let mut bcast_report: *mut SidereonSatelliteEventReport = ptr::null_mut();
            assert_eq!(
                sidereon_broadcast_events(nav_005, &bcast_opts, &mut bcast_report),
                SidereonStatus::Ok
            );
            let exp_bcast = core_broadcast_events(core_nav, &CoreBroadcastEventOptions::default())
                .expect("core broadcast_events");
            let mut bcast_ev_count = 0usize;
            assert_eq!(
                sidereon_satellite_event_report_event_count(bcast_report, &mut bcast_ev_count),
                SidereonStatus::Ok
            );
            assert_eq!(bcast_ev_count, exp_bcast.events().count());
            assert!(bcast_ev_count >= 1);
            let mut bcast_evs = vec![empty_event_summary(); bcast_ev_count];
            assert_eq!(
                sidereon_satellite_event_report_events(
                    bcast_report,
                    bcast_evs.as_mut_ptr(),
                    bcast_evs.len(),
                    &mut w,
                    &mut r,
                ),
                SidereonStatus::Ok
            );
            for (idx, (g, e)) in bcast_evs.iter().zip(exp_bcast.events()).enumerate() {
                let mut ev_ev = vec![SidereonEventEvidence::default(); g.evidence_count];
                assert_eq!(
                    sidereon_satellite_event_report_event_evidence(
                        bcast_report,
                        idx,
                        ev_ev.as_mut_ptr(),
                        ev_ev.len(),
                        &mut w,
                        &mut r,
                    ),
                    SidereonStatus::Ok
                );
                assert_event_matches_core(g, &ev_ev, e);
            }

            // 5. Combine orbit + clock + broadcast reports and verify bit-for-bit
            let mut combined_oc: *mut SidereonSatelliteEventReport = ptr::null_mut();
            assert_eq!(
                sidereon_satellite_event_report_combine(orbit_report, clk_report, &mut combined_oc),
                SidereonStatus::Ok
            );
            let mut combined_all: *mut SidereonSatelliteEventReport = ptr::null_mut();
            assert_eq!(
                sidereon_satellite_event_report_combine(
                    combined_oc,
                    bcast_report,
                    &mut combined_all,
                ),
                SidereonStatus::Ok
            );
            let exp_combined = exp_orbit
                .clone()
                .combine(exp_clk.clone())
                .expect("combine orbit+clock")
                .combine(exp_bcast.clone())
                .expect("combine +broadcast");
            let mut comb_ev_count = 0usize;
            assert_eq!(
                sidereon_satellite_event_report_event_count(combined_all, &mut comb_ev_count),
                SidereonStatus::Ok
            );
            assert_eq!(comb_ev_count, exp_combined.events().count());
            let mut comb_evs = vec![empty_event_summary(); comb_ev_count];
            assert_eq!(
                sidereon_satellite_event_report_events(
                    combined_all,
                    comb_evs.as_mut_ptr(),
                    comb_evs.len(),
                    &mut w,
                    &mut r,
                ),
                SidereonStatus::Ok
            );
            for (idx, (g, e)) in comb_evs.iter().zip(exp_combined.events()).enumerate() {
                let mut ev_ev = vec![SidereonEventEvidence::default(); g.evidence_count];
                assert_eq!(
                    sidereon_satellite_event_report_event_evidence(
                        combined_all,
                        idx,
                        ev_ev.as_mut_ptr(),
                        ev_ev.len(),
                        &mut w,
                        &mut r,
                    ),
                    SidereonStatus::Ok
                );
                assert_event_matches_core(g, &ev_ev, e);
            }

            // 6. post_event_broadcast_seed from both the SP3 orbit event and broadcast event
            let mut orbit_ev_handle: *mut SidereonSatelliteEvent = ptr::null_mut();
            assert_eq!(
                sidereon_satellite_timeline_event(g03_tl, 0, &mut orbit_ev_handle),
                SidereonStatus::Ok
            );
            let mut ev_sum = empty_event_summary();
            assert_eq!(
                sidereon_satellite_event_summary(orbit_ev_handle, &mut ev_sum),
                SidereonStatus::Ok
            );
            let mut ev_sz = SidereonEventSize::default();
            assert_eq!(
                sidereon_satellite_event_size(orbit_ev_handle, &mut ev_sz),
                SidereonStatus::Ok
            );
            assert_eq!(ev_sz.kind, ev_sum.size.kind);
            assert_eq!(ev_sz.value.to_bits(), ev_sum.size.value.to_bits());

            let mut seed_toe = empty_post_event_seed();
            assert_eq!(
                sidereon_post_event_broadcast_seed(
                    nav_005,
                    orbit_ev_handle,
                    false,
                    0.0,
                    &bcast_opts,
                    &mut seed_toe,
                ),
                SidereonStatus::Ok
            );
            let exp_seed_toe = core_post_event_broadcast_seed(
                core_nav,
                &exp_g03_orbit.events[0],
                None,
                &CoreBroadcastEventOptions::default(),
            )
            .expect("core seed at toe");
            assert_seed_matches_core(&seed_toe, &exp_seed_toe);

            // Explicit epoch seed + history_s_at (including in-place aliasing)
            let explicit_epoch = exp_seed_toe.toe_j2000_s + 900.0;
            let mut seed_exp = empty_post_event_seed();
            assert_eq!(
                sidereon_post_event_broadcast_seed(
                    nav_005,
                    orbit_ev_handle,
                    true,
                    explicit_epoch,
                    &bcast_opts,
                    &mut seed_exp,
                ),
                SidereonStatus::Ok
            );
            let exp_seed_explicit = core_post_event_broadcast_seed(
                core_nav,
                &exp_g03_orbit.events[0],
                Some(explicit_epoch),
                &CoreBroadcastEventOptions::default(),
            )
            .expect("core seed at explicit epoch");
            assert_seed_matches_core(&seed_exp, &exp_seed_explicit);

            let mut hist_at = 0.0;
            assert_eq!(
                sidereon_post_event_seed_history_s_at(&seed_exp, explicit_epoch, &mut hist_at),
                SidereonStatus::Ok
            );
            assert_eq!(
                hist_at.to_bits(),
                exp_seed_explicit.history_s_at(explicit_epoch).to_bits()
            );

            // In-place aliasing of history_s_at output onto seed.post_event_j2000_s
            let mut alias_seed = seed_exp;
            let alias_out = &mut alias_seed.post_event_j2000_s as *mut f64;
            assert_eq!(
                sidereon_post_event_seed_history_s_at(&alias_seed, explicit_epoch, alias_out),
                SidereonStatus::Ok
            );
            assert_eq!(
                alias_seed.post_event_j2000_s.to_bits(),
                exp_seed_explicit.history_s_at(explicit_epoch).to_bits()
            );

            // 7. Real open-ended outage from truncated 2024-01-05 broadcast nav
            // (cut before the 13:59:44 recovery data set so G03 ends while unhealthy).
            let truncated_nav_text: String = std::str::from_utf8(&nav_005_bytes)
                .expect("UTF-8 nav")
                .lines()
                .take(151)
                .collect::<Vec<_>>()
                .join("\n")
                + "\n";
            let mut trunc_nav: *mut SidereonBroadcastEphemeris = ptr::null_mut();
            assert_eq!(
                sidereon_broadcast_ephemeris_parse_nav(
                    truncated_nav_text.as_ptr(),
                    truncated_nav_text.len(),
                    &mut trunc_nav,
                ),
                SidereonStatus::Ok
            );
            let mut open_rep: *mut SidereonSatelliteEventReport = ptr::null_mut();
            assert_eq!(
                sidereon_broadcast_events(trunc_nav, &bcast_opts, &mut open_rep),
                SidereonStatus::Ok
            );
            let exp_open_rep = core_broadcast_events(
                (*trunc_nav).inner.as_ref(),
                &CoreBroadcastEventOptions::default(),
            )
            .expect("core open broadcast_events");
            let mut open_tl: *mut SidereonSatelliteTimeline = ptr::null_mut();
            let mut open_tl_present = false;
            assert_eq!(
                sidereon_satellite_event_report_timeline(
                    open_rep,
                    c"G03".as_ptr(),
                    &mut open_tl_present,
                    &mut open_tl,
                ),
                SidereonStatus::Ok
            );
            assert!(open_tl_present);
            let mut open_evs = vec![empty_event_summary(); 4];
            assert_eq!(
                sidereon_satellite_timeline_events(
                    open_tl,
                    open_evs.as_mut_ptr(),
                    open_evs.len(),
                    &mut w,
                    &mut r,
                ),
                SidereonStatus::Ok
            );
            let exp_open_g03 = exp_open_rep.timeline(g03).expect("open G03 timeline");
            assert_eq!(w, exp_open_g03.events.len());
            assert!(exp_open_g03.events[0].end_j2000_s.is_none());
            assert!(!open_evs[0].has_end_j2000_s);
            assert_eq!(open_evs[0].end_j2000_s.to_bits(), 0.0_f64.to_bits());
            let mut open_hist_present = true;
            let mut open_hist_s = 123.0;
            assert_eq!(
                sidereon_satellite_timeline_clean_history_after_s(
                    open_tl,
                    0,
                    &mut open_hist_present,
                    &mut open_hist_s,
                ),
                SidereonStatus::Ok
            );
            assert!(!open_hist_present);
            assert_eq!(open_hist_s.to_bits(), 0.0_f64.to_bits());
            assert_eq!(
                sidereon_satellite_timeline_event_free_arcs(
                    open_tl,
                    SidereonFitTarget::Orbit as u32,
                    ptr::null_mut(),
                    0,
                    &mut w,
                    &mut r,
                ),
                SidereonStatus::Ok
            );
            assert_eq!(r, exp_open_g03.event_free_arcs(CoreFitTarget::Orbit).len());

            // Event handle with set_bounds -> EventNotEnded on non-overlapping nav
            let mut open_ev: *mut SidereonSatelliteEvent = ptr::null_mut();
            assert_eq!(
                sidereon_satellite_event_report_event(orbit_report, 0, &mut open_ev),
                SidereonStatus::Ok
            );
            assert_eq!(
                sidereon_satellite_event_set_bounds(
                    open_ev,
                    exp_seed_toe.transmitted_j2000_s + 36000.0,
                    false,
                    999.0,
                ),
                SidereonStatus::Ok
            );
            let mut open_sum = empty_event_summary();
            assert_eq!(
                sidereon_satellite_event_summary(open_ev, &mut open_sum),
                SidereonStatus::Ok
            );
            assert!(!open_sum.has_end_j2000_s);
            assert_eq!(open_sum.end_j2000_s.to_bits(), 0.0_f64.to_bits());

            let mut failed_seed = empty_post_event_seed();
            assert_eq!(
                sidereon_post_event_broadcast_seed(
                    nav_005,
                    open_ev,
                    false,
                    0.0,
                    &bcast_opts,
                    &mut failed_seed,
                ),
                SidereonStatus::InvalidArgument
            );
            let (fam, payload) = read_last_engine_error();
            assert_eq!(fam, SidereonEngineErrorFamily::SatelliteEvents);
            assert_eq!(payload["schema_version"], 1);
            assert_eq!(payload["family"], "satellite_events");
            assert_eq!(payload["error"]["kind"], "event_not_ended");
            assert_eq!(payload["error"]["fields"]["satellite"], "G03");

            // Selection filtering by System and Satellites + custom gap_fit options
            let g03_tok = [satellite_token(g03)];
            let mut filtered_opts = sidereon_broadcast_event_options_default();
            filtered_opts.satellites = SidereonSatelliteSelection {
                kind: SidereonSatelliteSelectionKind::Satellites as u32,
                system: SidereonGnssSystem::Gps as u32,
                satellites: g03_tok.as_ptr(),
                satellite_count: g03_tok.len(),
            };
            let mut filtered_rep: *mut SidereonSatelliteEventReport = ptr::null_mut();
            assert_eq!(
                sidereon_broadcast_events(nav_005, &filtered_opts, &mut filtered_rep),
                SidereonStatus::Ok
            );
            let mut fcount = 0usize;
            assert_eq!(
                sidereon_satellite_event_report_satellite_count(filtered_rep, &mut fcount),
                SidereonStatus::Ok
            );
            assert_eq!(fcount, 1);

            let mut sys_opts = sidereon_sp3_orbit_event_options_default();
            sys_opts.satellites.kind = SidereonSatelliteSelectionKind::System as u32;
            sys_opts.satellites.system = SidereonGnssSystem::Gps as u32;
            sys_opts.gap_fit.use_custom_fit = true;
            let mut sys_rep: *mut SidereonSatelliteEventReport = ptr::null_mut();
            assert_eq!(
                sidereon_sp3_orbit_events(
                    sp3_ptrs.as_ptr(),
                    sp3_ptrs.len(),
                    &sys_opts,
                    &mut sys_rep,
                ),
                SidereonStatus::Ok
            );
            let mut sys_ev_count = 0usize;
            assert_eq!(
                sidereon_satellite_event_report_event_count(sys_rep, &mut sys_ev_count),
                SidereonStatus::Ok
            );
            assert_eq!(sys_ev_count, exp_orbit.events().count());

            // Cleanup
            sidereon_satellite_event_report_free(sys_rep);
            sidereon_satellite_timeline_free(open_tl);
            sidereon_satellite_event_report_free(open_rep);
            sidereon_broadcast_ephemeris_free(trunc_nav);
            sidereon_satellite_event_report_free(filtered_rep);
            sidereon_satellite_event_free(open_ev);
            sidereon_satellite_event_free(orbit_ev_handle);
            sidereon_satellite_event_report_free(combined_all);
            sidereon_satellite_event_report_free(combined_oc);
            sidereon_satellite_event_report_free(bcast_report);
            sidereon_satellite_timeline_free(jump_tl);
            sidereon_satellite_event_report_free(clk_report);
            sidereon_satellite_timeline_free(g03_tl);
            sidereon_satellite_event_report_free(orbit_report);
            sidereon_broadcast_ephemeris_free(nav_005);
            sidereon_sp3_free(sp3_006);
            sidereon_sp3_free(sp3_005);
            sidereon_sp3_free(sp3_004);
        }
    }

    #[test]
    fn every_satellite_event_error_maps_to_schema_v1_envelope() {
        let g03 = GnssSatelliteId::new(GnssSystem::Gps, 3).expect("G03");

        // Exercise FFI-reachable errors directly as well as every variant through mapper.
        let mut rep: *mut SidereonSatelliteEventReport = ptr::null_mut();
        assert_eq!(
            unsafe { sidereon_sp3_orbit_events(ptr::null(), 0, ptr::null(), &mut rep) },
            SidereonStatus::InvalidArgument
        );
        let (fam, json) = read_last_engine_error();
        assert_eq!(fam, SidereonEngineErrorFamily::SatelliteEvents);
        assert_eq!(json["schema_version"], 1);
        assert_eq!(json["error"]["kind"], "no_products");
        assert!(json["error"]["fields"].is_object());

        let mut tl: *mut SidereonSatelliteTimeline = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_clock_series_jumps(c"G03".as_ptr(), ptr::null(), 0, ptr::null(), &mut tl)
            },
            SidereonStatus::InvalidArgument
        );
        let (fam, json) = read_last_engine_error();
        assert_eq!(fam, SidereonEngineErrorFamily::SatelliteEvents);
        assert_eq!(json["error"]["kind"], "empty_series");
        assert!(json["error"]["fields"].is_object());

        let cases: Vec<(SatelliteEventError, SidereonStatus, &str)> = vec![
            (
                SatelliteEventError::NoProducts,
                SidereonStatus::InvalidArgument,
                "no_products",
            ),
            (
                SatelliteEventError::EmptySeries,
                SidereonStatus::InvalidArgument,
                "empty_series",
            ),
            (
                SatelliteEventError::MixedTimeScales {
                    first: TimeScale::Gpst,
                    other: TimeScale::Utc,
                },
                SidereonStatus::InvalidArgument,
                "mixed_time_scales",
            ),
            (
                SatelliteEventError::InvalidOption {
                    field: "bound_m",
                    reason: "not positive",
                },
                SidereonStatus::InvalidArgument,
                "invalid_option",
            ),
            (
                SatelliteEventError::InvalidSample {
                    index: 2,
                    reason: "not finite",
                },
                SidereonStatus::InvalidArgument,
                "invalid_sample",
            ),
            (
                SatelliteEventError::Continuity(ContinuityOptionsError {
                    field: "hold_out_tolerance_m",
                    value: -1.0,
                    reason: ContinuityOptionRejection::Negative,
                }),
                SidereonStatus::InvalidArgument,
                "continuity",
            ),
            (
                SatelliteEventError::EventNotEnded { satellite: g03 },
                SidereonStatus::InvalidArgument,
                "event_not_ended",
            ),
            (
                SatelliteEventError::NoPostEventEphemeris { satellite: g03 },
                SidereonStatus::Solve,
                "no_post_event_ephemeris",
            ),
            (
                SatelliteEventError::SeedEpochOutsideEphemeris {
                    epoch_j2000_s: 7.5e8,
                    distance_s: 10000.0,
                    limit_s: 7201.0,
                },
                SidereonStatus::InvalidArgument,
                "seed_epoch_outside_ephemeris",
            ),
            (
                SatelliteEventError::UnsupportedSystem(GnssSystem::Glonass),
                SidereonStatus::InvalidArgument,
                "unsupported_system",
            ),
            (
                SatelliteEventError::SeedStateUnavailable { satellite: g03 },
                SidereonStatus::Solve,
                "seed_state_unavailable",
            ),
            (
                SatelliteEventError::InvalidEvent {
                    satellite: g03,
                    reason: "start epoch follows end epoch",
                },
                SidereonStatus::InvalidArgument,
                "invalid_event",
            ),
            (
                SatelliteEventError::InvalidTimeline {
                    satellite: g03,
                    reason: "first epoch follows last epoch",
                },
                SidereonStatus::InvalidArgument,
                "invalid_timeline",
            ),
            (
                SatelliteEventError::NumericOverflow {
                    satellite: g03,
                    quantity: "broadcast_history_s",
                },
                SidereonStatus::Solve,
                "numeric_overflow",
            ),
        ];

        for (err, expected_status, expected_kind) in cases {
            assert_eq!(map_satellite_event_error("test_op", &err), expected_status);
            let (fam, json) = read_last_engine_error();
            assert_eq!(fam, SidereonEngineErrorFamily::SatelliteEvents);
            assert_eq!(json["schema_version"], 1);
            assert_eq!(json["family"], "satellite_events");
            assert_eq!(json["error"]["kind"], expected_kind);
            assert!(
                json["error"]["fields"].is_object(),
                "missing fields object for {expected_kind}"
            );
        }
    }
}
