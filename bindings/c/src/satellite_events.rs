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
    orbit_fit_options_v2_from_c, orbit_fit_options_v2_from_core, orbit_fit_options_v3_from_c,
    orbit_fit_options_v3_from_core, SidereonOrbitFitOptionsV2, SidereonOrbitFitOptionsV3,
};
use crate::sp3::{
    orbit_residual_tolerance_from_c, SidereonSp3OrbitResidualTolerance,
    SidereonSp3ResidualToleranceKind,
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
/// ABI version for `SidereonGapFitOptionsV2`.
pub const SIDEREON_GAP_FIT_OPTIONS_V2_ABI_VERSION: u32 = 1;
/// ABI version for `SidereonSp3OrbitEventOptions`.
pub const SIDEREON_SP3_ORBIT_EVENT_OPTIONS_ABI_VERSION: u32 = 1;
/// ABI version for `SidereonSp3OrbitEventOptionsV2`.
pub const SIDEREON_SP3_ORBIT_EVENT_OPTIONS_V2_ABI_VERSION: u32 = 1;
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
    /// Orbit fit across the gap failed on its samples. Refused fit options are
    /// an error of the call instead.
    FitFailed = 2,
    /// Clock interval exceeds the series sampling spacing times `gap_factor`.
    ClockGap = 3,
    /// Two broadcast data sets lie too far apart to compare at one epoch.
    BroadcastExtrapolation = 4,
    /// Isolated defective broadcast data set skipped between agreeing neighbours.
    IsolatedDataSet = 5,
    /// Span lies at an end of a position run without centered hold-out stencils.
    RunEnd = 6,
    /// The interpolation error of the orbit at this spacing is too large for the
    /// hold-out check: the tolerance is above `maximum_m` of
    /// `SidereonSp3OrbitResidualTolerance`. A residual above the tolerance is
    /// still an event.
    ToleranceAboveMaximum = 7,
    /// The hold-out check has no orbit limits for the satellite.
    NoOrbitLimits = 8,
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
    /// `kind == Satellites`. Not read for the other kinds.
    pub satellites: *const SidereonSatelliteToken,
    /// Number of entries in `satellites` when `kind == Satellites`: at least 1, an
    /// empty list is refused with `SIDEREON_STATUS_INVALID_ARGUMENT`. To examine
    /// every satellite, set `kind` to `All`.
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
///
/// This V1 struct holds `SidereonOrbitFitOptionsV2` and uses the default
/// `OrbitFitOptions::geometry_thresholds`. To configure `geometry_thresholds`,
/// use `SidereonGapFitOptionsV2` inside `SidereonSp3OrbitEventOptionsV2` with
/// `sidereon_sp3_orbit_events_v2`.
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
    ///
    /// Options that no samples can be fitted with (such as a space-weather
    /// table without drag, or an Earth-orientation provider in `environment`
    /// with another UT1 policy) are refused with `SIDEREON_STATUS_INVALID_ARGUMENT`
    /// and `gap_fit_options` in `SIDEREON_ENGINE_ERROR_FAMILY_SATELLITE_EVENTS`,
    /// also when the series has no gap.
    pub fit: SidereonOrbitFitOptionsV2,
    /// Optional propagation environment used when `use_custom_fit` is true; may be NULL.
    pub environment: *const SidereonStatePropagationEnvironment,
    /// UT1 validity policy: true selects `ValidityMode::Permissive` (default),
    /// false selects `ValidityMode::Strict`. The built-in Earth-orientation
    /// provider, used by force models that need one when `environment` gives
    /// none, has this policy. A provider in `environment` must have it too.
    pub permissive_ut1: bool,
}

/// Extended arc-fit test configuration across SP3 position gaps (`GapFitOptions`),
/// carrying `SidereonOrbitFitOptionsV3` (including `geometry_thresholds`).
/// Initialize with `sidereon_gap_fit_options_v2_default`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonGapFitOptionsV2 {
    /// Must equal `sizeof(SidereonGapFitOptionsV2)`.
    pub struct_size: u32,
    /// Must equal `SIDEREON_GAP_FIT_OPTIONS_V2_ABI_VERSION`.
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
    /// Custom V3 orbit-fit options (including `geometry_thresholds`) used when
    /// `use_custom_fit` is true.
    ///
    /// Options that no samples can be fitted with (such as a space-weather
    /// table without drag, or an Earth-orientation provider in `environment`
    /// with another UT1 policy) are refused with `SIDEREON_STATUS_INVALID_ARGUMENT`
    /// and `gap_fit_options` in `SIDEREON_ENGINE_ERROR_FAMILY_SATELLITE_EVENTS`,
    /// also when the series has no gap.
    pub fit: SidereonOrbitFitOptionsV3,
    /// Optional propagation environment used when `use_custom_fit` is true; may be NULL.
    pub environment: *const SidereonStatePropagationEnvironment,
    /// UT1 validity policy: true selects `ValidityMode::Permissive` (default),
    /// false selects `ValidityMode::Strict`. The built-in Earth-orientation
    /// provider, used by force models that need one when `environment` gives
    /// none, has this policy. A provider in `environment` must have it too.
    pub permissive_ut1: bool,
}

/// Options for `sidereon_sp3_orbit_events` (`Sp3OrbitEventOptions`).
/// Initialize with `sidereon_sp3_orbit_event_options_default`.
///
/// This V1 struct holds `SidereonGapFitOptions` (which embeds V2 orbit-fit
/// options). Use `SidereonSp3OrbitEventOptionsV2` with
/// `sidereon_sp3_orbit_events_v2` to configure `OrbitFitOptions::geometry_thresholds`.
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
    /// The check of the hold-out interpolation residual, a
    /// `SidereonSp3ResidualToleranceKind` value: 0 skips it, 1 judges every sample
    /// by `hold_out_tolerance_m`, 2, the default, by the tolerance that follows the
    /// orbit of the satellite.
    pub has_hold_out_tolerance_m: u8,
    /// Flat hold-out interpolation residual tolerance, metres. Read when
    /// `has_hold_out_tolerance_m` is 1; with 2 it has to be 0 or NaN.
    ///
    /// A flat tolerance does not know the interpolation error, which grows with the
    /// spacing and the eccentricity. At 900 s it is up to 20 m for Galileo E14 and
    /// E18: a tolerance below that reports events they did not have.
    pub hold_out_tolerance_m: f64,
    /// Whether the arc-fit test across data gaps is enabled.
    pub enable_gap_fit: bool,
    /// Gap-fit options used when `enable_gap_fit` is true.
    pub gap_fit: SidereonGapFitOptions,
}

/// Extended options for `sidereon_sp3_orbit_events_v2` (`Sp3OrbitEventOptions`),
/// carrying `SidereonGapFitOptionsV2` with V3 orbit-fit options (including
/// `geometry_thresholds`). Initialize with `sidereon_sp3_orbit_event_options_v2_default`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSp3OrbitEventOptionsV2 {
    /// Must equal `sizeof(SidereonSp3OrbitEventOptionsV2)`.
    pub struct_size: u32,
    /// Must equal `SIDEREON_SP3_ORBIT_EVENT_OPTIONS_V2_ABI_VERSION`.
    pub abi_version: u32,
    /// Satellites examined.
    pub satellites: SidereonSatelliteSelection,
    /// Whether inter-product disagreement comparison is enabled.
    pub has_product_disagreement_bound_m: bool,
    /// Bound on the separation of two products at a shared epoch, metres.
    pub product_disagreement_bound_m: f64,
    /// The check of the hold-out interpolation residual, a
    /// `SidereonSp3ResidualToleranceKind` value: 0 skips it, 1 judges every sample
    /// by `hold_out_tolerance_m`, 2, the default, by the tolerance that follows the
    /// orbit of the satellite.
    pub has_hold_out_tolerance_m: u8,
    /// Flat hold-out interpolation residual tolerance, metres. Read when
    /// `has_hold_out_tolerance_m` is 1; with 2 it has to be 0 or NaN.
    ///
    /// A flat tolerance does not know the interpolation error, which grows with the
    /// spacing and the eccentricity. At 900 s it is up to 20 m for Galileo E14 and
    /// E18: a tolerance below that reports events they did not have.
    pub hold_out_tolerance_m: f64,
    /// Whether the arc-fit test across data gaps is enabled.
    pub enable_gap_fit: bool,
    /// V2 gap-fit options used when `enable_gap_fit` is true.
    pub gap_fit: SidereonGapFitOptionsV2,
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
/// Create with `sidereon_sp3_orbit_events`, `sidereon_sp3_orbit_events_v2`,
/// `sidereon_sp3_clock_events`, `sidereon_broadcast_events`, or
/// `sidereon_satellite_event_report_combine`; release with
/// `sidereon_satellite_event_report_free`.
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
        CoreUntestedReason::ToleranceAboveMaximum => {
            SidereonUntestedReason::ToleranceAboveMaximum as u32
        }
        CoreUntestedReason::NoOrbitLimits => SidereonUntestedReason::NoOrbitLimits as u32,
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
        E::GapFitOptions(cause) => serde_json::json!({
            "kind": "gap_fit_options",
            "fields": {
                "cause": crate::orbit_fit::orbit_fit_options_error_value(cause),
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
        | SatelliteEventError::GapFitOptions(_)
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
            if sel.satellite_count == 0 {
                return Err(extra_invalid_arg(
                    fn_name,
                    "satellites.satellites must not be empty; set kind to All to examine every satellite",
                ));
            }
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
    core.validity = if opts.permissive_ut1 {
        ValidityMode::Permissive
    } else {
        ValidityMode::Strict
    };
    if opts.use_custom_fit {
        core.fit =
            orbit_fit_options_v2_from_c(fn_name, &opts.fit, opts.environment, core.validity)?;
    }
    Ok(core)
}

unsafe fn gap_fit_options_v2_from_c(
    fn_name: &str,
    opts: &SidereonGapFitOptionsV2,
) -> Result<CoreGapFitOptions, SidereonStatus> {
    let expected_size = std::mem::size_of::<SidereonGapFitOptionsV2>();
    if opts.struct_size as usize != expected_size {
        set_last_error(format!(
            "{fn_name}: SidereonGapFitOptionsV2 struct_size must be {expected_size}"
        ));
        return Err(SidereonStatus::InvalidArgument);
    }
    if opts.abi_version != SIDEREON_GAP_FIT_OPTIONS_V2_ABI_VERSION {
        set_last_error(format!(
            "{fn_name}: unsupported SidereonGapFitOptionsV2 abi_version {}",
            opts.abi_version
        ));
        return Err(SidereonStatus::InvalidArgument);
    }
    let mut core = CoreGapFitOptions::default();
    core.side_s = opts.side_s;
    core.min_side_samples = opts.min_side_samples;
    core.max_gap_s = opts.max_gap_s;
    core.bound_m = opts.bound_m;
    core.validity = if opts.permissive_ut1 {
        ValidityMode::Permissive
    } else {
        ValidityMode::Strict
    };
    if opts.use_custom_fit {
        core.fit =
            orbit_fit_options_v3_from_c(fn_name, &opts.fit, opts.environment, core.validity)?;
    }
    Ok(core)
}

fn set_hold_out_tolerance(
    fn_name: &str,
    core: &mut CoreSp3OrbitEventOptions,
    kind: u8,
    tolerance_m: f64,
) -> Result<(), SidereonStatus> {
    let kind = u32::from(kind);
    core.hold_out_tolerance_m = None;
    if kind == SidereonSp3ResidualToleranceKind::Off as u32 {
        core.orbit_residual_tolerance = None;
    } else if kind == SidereonSp3ResidualToleranceKind::Fixed as u32 {
        core.hold_out_tolerance_m = Some(tolerance_m);
        core.orbit_residual_tolerance = None;
    } else if kind != SidereonSp3ResidualToleranceKind::Orbit as u32 {
        set_last_error(format!(
            "{fn_name}: has_hold_out_tolerance_m must be 0, 1 or 2, got {kind}"
        ));
        return Err(SidereonStatus::InvalidArgument);
    } else if !tolerance_m.is_nan() && tolerance_m != 0.0 {
        set_last_error(format!(
            "{fn_name}: hold_out_tolerance_m is not read with has_hold_out_tolerance_m 2; set \
             has_hold_out_tolerance_m to 1 to judge every sample by it"
        ));
        return Err(SidereonStatus::InvalidArgument);
    }
    Ok(())
}

fn hold_out_tolerance_kind(core: &CoreSp3OrbitEventOptions) -> u8 {
    let kind = if core.hold_out_tolerance_m.is_some() {
        SidereonSp3ResidualToleranceKind::Fixed
    } else if core.orbit_residual_tolerance.is_some() {
        SidereonSp3ResidualToleranceKind::Orbit
    } else {
        SidereonSp3ResidualToleranceKind::Off
    };
    kind as u8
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
    set_hold_out_tolerance(
        fn_name,
        &mut core,
        opts.has_hold_out_tolerance_m,
        opts.hold_out_tolerance_m,
    )?;
    core.gap_fit = if opts.enable_gap_fit {
        Some(gap_fit_options_from_c(fn_name, &opts.gap_fit)?)
    } else {
        None
    };
    Ok(core)
}

unsafe fn sp3_orbit_event_options_v2_from_c(
    fn_name: &str,
    opts: *const SidereonSp3OrbitEventOptionsV2,
) -> Result<CoreSp3OrbitEventOptions, SidereonStatus> {
    let Some(opts) = opts.as_ref() else {
        return Ok(CoreSp3OrbitEventOptions::default());
    };
    let expected_size = std::mem::size_of::<SidereonSp3OrbitEventOptionsV2>();
    if opts.struct_size as usize != expected_size {
        set_last_error(format!(
            "{fn_name}: SidereonSp3OrbitEventOptionsV2 struct_size must be {expected_size}"
        ));
        return Err(SidereonStatus::InvalidArgument);
    }
    if opts.abi_version != SIDEREON_SP3_ORBIT_EVENT_OPTIONS_V2_ABI_VERSION {
        set_last_error(format!(
            "{fn_name}: unsupported SidereonSp3OrbitEventOptionsV2 abi_version {}",
            opts.abi_version
        ));
        return Err(SidereonStatus::InvalidArgument);
    }
    let mut core = CoreSp3OrbitEventOptions::default();
    core.satellites = satellite_selection_from_c(fn_name, &opts.satellites)?;
    core.product_disagreement_bound_m = opts
        .has_product_disagreement_bound_m
        .then_some(opts.product_disagreement_bound_m);
    set_hold_out_tolerance(
        fn_name,
        &mut core,
        opts.has_hold_out_tolerance_m,
        opts.hold_out_tolerance_m,
    )?;
    core.gap_fit = if opts.enable_gap_fit {
        Some(gap_fit_options_v2_from_c(fn_name, &opts.gap_fit)?)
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
/// Use `sidereon_gap_fit_options_v2_default` for V3 orbit-fit options
/// (including `geometry_thresholds`).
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

/// Return default `SidereonGapFitOptionsV2` matching `GapFitOptions::default()`,
/// including `struct_size`, `abi_version`, and V3 orbit-fit defaults.
#[no_mangle]
pub extern "C" fn sidereon_gap_fit_options_v2_default() -> SidereonGapFitOptionsV2 {
    let d = CoreGapFitOptions::default();
    SidereonGapFitOptionsV2 {
        struct_size: std::mem::size_of::<SidereonGapFitOptionsV2>() as u32,
        abi_version: SIDEREON_GAP_FIT_OPTIONS_V2_ABI_VERSION,
        side_s: d.side_s,
        min_side_samples: d.min_side_samples,
        max_gap_s: d.max_gap_s,
        bound_m: d.bound_m,
        use_custom_fit: false,
        fit: orbit_fit_options_v3_from_core(&d.fit),
        environment: ptr::null(),
        permissive_ut1: matches!(d.validity, ValidityMode::Permissive),
    }
}

/// Return default `SidereonSp3OrbitEventOptions` matching `Sp3OrbitEventOptions::default()`.
/// Use `sidereon_sp3_orbit_event_options_v2_default` with
/// `sidereon_sp3_orbit_events_v2` to configure `OrbitFitOptions::geometry_thresholds`.
#[no_mangle]
pub extern "C" fn sidereon_sp3_orbit_event_options_default() -> SidereonSp3OrbitEventOptions {
    let d = CoreSp3OrbitEventOptions::default();
    SidereonSp3OrbitEventOptions {
        abi_version: SIDEREON_SP3_ORBIT_EVENT_OPTIONS_ABI_VERSION,
        satellites: sidereon_satellite_selection_default(),
        has_product_disagreement_bound_m: d.product_disagreement_bound_m.is_some(),
        product_disagreement_bound_m: d.product_disagreement_bound_m.unwrap_or(0.0),
        has_hold_out_tolerance_m: hold_out_tolerance_kind(&d),
        hold_out_tolerance_m: d.hold_out_tolerance_m.unwrap_or(0.0),
        enable_gap_fit: d.gap_fit.is_some(),
        gap_fit: sidereon_gap_fit_options_default(),
    }
}

/// Return default `SidereonSp3OrbitEventOptionsV2` matching
/// `Sp3OrbitEventOptions::default()`, including `struct_size`, `abi_version`,
/// and `SidereonGapFitOptionsV2`.
#[no_mangle]
pub extern "C" fn sidereon_sp3_orbit_event_options_v2_default() -> SidereonSp3OrbitEventOptionsV2 {
    let d = CoreSp3OrbitEventOptions::default();
    SidereonSp3OrbitEventOptionsV2 {
        struct_size: std::mem::size_of::<SidereonSp3OrbitEventOptionsV2>() as u32,
        abi_version: SIDEREON_SP3_ORBIT_EVENT_OPTIONS_V2_ABI_VERSION,
        satellites: sidereon_satellite_selection_default(),
        has_product_disagreement_bound_m: d.product_disagreement_bound_m.is_some(),
        product_disagreement_bound_m: d.product_disagreement_bound_m.unwrap_or(0.0),
        has_hold_out_tolerance_m: hold_out_tolerance_kind(&d),
        hold_out_tolerance_m: d.hold_out_tolerance_m.unwrap_or(0.0),
        enable_gap_fit: d.gap_fit.is_some(),
        gap_fit: sidereon_gap_fit_options_v2_default(),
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
/// This V1 entry point takes `SidereonSp3OrbitEventOptions` (whose `gap_fit`
/// embeds V2 orbit-fit options). Use `sidereon_sp3_orbit_events_v2` with
/// `SidereonSp3OrbitEventOptionsV2` to configure `OrbitFitOptions::geometry_thresholds`.
///
/// Gap-fit options that no samples can be fitted with return
/// `SIDEREON_STATUS_INVALID_ARGUMENT` with
/// `SIDEREON_ENGINE_ERROR_FAMILY_SATELLITE_EVENTS` (`gap_fit_options`, whose
/// `cause` is the refusal of the orbit fit), with or without a gap in the
/// series. Fixed space weather that is negative or not finite is refused the
/// same way when the fit of a gap reads it. A fit that fails on the samples of
/// one gap leaves that gap untested (`SIDEREON_UNTESTED_REASON_FIT_FAILED`).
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

unsafe fn reject_sp3_orbit_events_v2_output_overlaps(
    fn_name: &str,
    products: *const *const SidereonSp3,
    product_count: usize,
    options: *const SidereonSp3OrbitEventOptionsV2,
    out_report: *mut *mut SidereonSatelliteEventReport,
) -> Result<(), SidereonStatus> {
    let out_range = checked_output_range(fn_name, out_report, 1, "out_report")?;
    reject_output_overlaps_handle(fn_name, out_report, "out_report", options, "options")?;
    if !products.is_null() && product_count > 0 {
        let products_range =
            checked_output_range(fn_name, products.cast_mut(), product_count, "products")?;
        reject_overlapping_outputs(fn_name, out_range, products_range, "out_report", "products")?;
        let raw_ptrs = require_slice(products, product_count, fn_name, "products")?;
        for (idx, &sp3_ptr) in raw_ptrs.iter().enumerate() {
            let handle_name = format!("products[{idx}]");
            reject_output_overlaps_handle(
                fn_name,
                out_report,
                "out_report",
                sp3_ptr,
                &handle_name,
            )?;
        }
    }
    if let Some(opts) = options.as_ref() {
        let outer_size = std::mem::size_of::<SidereonSp3OrbitEventOptionsV2>();
        if opts.struct_size as usize == outer_size
            && opts.abi_version == SIDEREON_SP3_ORBIT_EVENT_OPTIONS_V2_ABI_VERSION
        {
            if opts.satellites.kind == SidereonSatelliteSelectionKind::Satellites as u32
                && !opts.satellites.satellites.is_null()
                && opts.satellites.satellite_count > 0
            {
                let sat_range = checked_output_range(
                    fn_name,
                    opts.satellites.satellites.cast_mut(),
                    opts.satellites.satellite_count,
                    "satellites.satellites",
                )?;
                reject_overlapping_outputs(
                    fn_name,
                    out_range,
                    sat_range,
                    "out_report",
                    "satellites.satellites",
                )?;
            }
            if opts.enable_gap_fit {
                let gap_size = std::mem::size_of::<SidereonGapFitOptionsV2>();
                if opts.gap_fit.struct_size as usize == gap_size
                    && opts.gap_fit.abi_version == SIDEREON_GAP_FIT_OPTIONS_V2_ABI_VERSION
                    && opts.gap_fit.use_custom_fit
                {
                    crate::force_models::reject_output_overlaps_propagation_environment(
                        fn_name,
                        out_report,
                        "out_report",
                        opts.gap_fit.environment,
                    )?;
                }
            }
        }
    }
    Ok(())
}

/// Detect orbit maneuvers and discontinuities over a series of SP3 products
/// (`sidereon::satellite_events::sp3_orbit_events`) using
/// `SidereonSp3OrbitEventOptionsV2`, which carries `SidereonGapFitOptionsV2`
/// and `SidereonOrbitFitOptionsV3` (including `geometry_thresholds`). Release
/// the report with `sidereon_satellite_event_report_free`.
///
/// Gap-fit options that no samples can be fitted with return
/// `SIDEREON_STATUS_INVALID_ARGUMENT` with
/// `SIDEREON_ENGINE_ERROR_FAMILY_SATELLITE_EVENTS` (`gap_fit_options`, whose
/// `cause` is the refusal of the orbit fit), with or without a gap in the
/// series. Fixed space weather that is negative or not finite is refused the
/// same way when the fit of a gap reads it. A fit that fails on the samples of
/// one gap leaves that gap untested (`SIDEREON_UNTESTED_REASON_FIT_FAILED`).
///
/// Safety: `products` points to `product_count` live `SidereonSp3*` handles (or
/// is NULL when `product_count == 0`); `options` is readable or NULL; `out_report`
/// points to disjoint writable handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sp3_orbit_events_v2(
    products: *const *const SidereonSp3,
    product_count: usize,
    options: *const SidereonSp3OrbitEventOptionsV2,
    out_report: *mut *mut SidereonSatelliteEventReport,
) -> SidereonStatus {
    sp3_orbit_events_with_tolerance(
        "sidereon_sp3_orbit_events_v2",
        products,
        product_count,
        options,
        ptr::null(),
        out_report,
    )
}

/// `sidereon_sp3_orbit_events_v2` with the constants and orbit limits of the
/// tolerance that follows the orbit. `orbit_tolerance` NULL takes the defaults;
/// otherwise `options->has_hold_out_tolerance_m` has to be 2, as in the defaults.
///
/// Safety: as `sidereon_sp3_orbit_events_v2`; `orbit_tolerance` must be NULL or
/// point to an initialized `SidereonSp3OrbitResidualTolerance`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sp3_orbit_events_v3(
    products: *const *const SidereonSp3,
    product_count: usize,
    options: *const SidereonSp3OrbitEventOptionsV2,
    orbit_tolerance: *const SidereonSp3OrbitResidualTolerance,
    out_report: *mut *mut SidereonSatelliteEventReport,
) -> SidereonStatus {
    sp3_orbit_events_with_tolerance(
        "sidereon_sp3_orbit_events_v3",
        products,
        product_count,
        options,
        orbit_tolerance,
        out_report,
    )
}

unsafe fn sp3_orbit_events_with_tolerance(
    fn_name: &'static str,
    products: *const *const SidereonSp3,
    product_count: usize,
    options: *const SidereonSp3OrbitEventOptionsV2,
    orbit_tolerance: *const SidereonSp3OrbitResidualTolerance,
    out_report: *mut *mut SidereonSatelliteEventReport,
) -> SidereonStatus {
    engine_error_operation_boundary(fn_name, SidereonStatus::Panic, || {
        let out_report = c_try!(require_out(out_report, fn_name, "out_report"));
        c_try!(reject_sp3_orbit_events_v2_output_overlaps(
            fn_name,
            products,
            product_count,
            options,
            out_report,
        ));
        c_try!(reject_orbit_tolerance_output_overlaps(
            fn_name,
            orbit_tolerance,
            out_report,
        ));
        let result = (|| -> Result<CoreSatelliteEventReport, SidereonStatus> {
            let core_products = read_sp3_products(fn_name, products, product_count)?;
            let mut core_opts = sp3_orbit_event_options_v2_from_c(fn_name, options)?;
            if let Some(tolerance) = orbit_tolerance.as_ref() {
                if core_opts.orbit_residual_tolerance.is_none() {
                    set_last_error(format!(
                        "{fn_name}: orbit_tolerance is read only with has_hold_out_tolerance_m 2"
                    ));
                    return Err(SidereonStatus::InvalidArgument);
                }
                core_opts.orbit_residual_tolerance =
                    Some(orbit_residual_tolerance_from_c(fn_name, tolerance)?);
            }
            core_sp3_orbit_events(&core_products, &core_opts)
                .map_err(|err| map_satellite_event_error(fn_name, &err))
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

unsafe fn reject_orbit_tolerance_output_overlaps(
    fn_name: &str,
    orbit_tolerance: *const SidereonSp3OrbitResidualTolerance,
    out_report: *mut *mut SidereonSatelliteEventReport,
) -> Result<(), SidereonStatus> {
    let Some(tolerance) = orbit_tolerance.as_ref() else {
        return Ok(());
    };
    reject_output_overlaps_handle(
        fn_name,
        out_report,
        "out_report",
        orbit_tolerance,
        "orbit_tolerance",
    )?;
    if tolerance.struct_size as usize != std::mem::size_of::<SidereonSp3OrbitResidualTolerance>()
        || tolerance.limits.is_null()
        || tolerance.limit_count == 0
    {
        return Ok(());
    }
    let out_range = checked_output_range(fn_name, out_report, 1, "out_report")?;
    let limits_range = checked_output_range(
        fn_name,
        tolerance.limits.cast_mut(),
        tolerance.limit_count,
        "orbit_tolerance.limits",
    )?;
    reject_overlapping_outputs(
        fn_name,
        out_range,
        limits_range,
        "out_report",
        "orbit_tolerance.limits",
    )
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
/// with `sidereon_satellite_timeline_free`. `options.satellites` other than all
/// satellites is refused, because `sat_id` names the satellite.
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
    clear_outputs!([out_written, out_required; out => len], [report]);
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
    clear_outputs!(
        [out_present, out_summary],
        [report],
        [crate::text_ranges(
            crate::MAX_SATELLITE_TOKEN_BYTES,
            [sat_id]
        )]
    );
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
    clear_outputs!(
        [out_present, out_timeline],
        [report],
        [crate::text_ranges(
            crate::MAX_SATELLITE_TOKEN_BYTES,
            [sat_id]
        )]
    );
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
    clear_outputs!([out_written, out_required; out => len], [report]);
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
    clear_outputs!([out_written, out_required; out => len], [report]);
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
    clear_outputs!([out_written, out_required; out => len], [report]);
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
    clear_outputs!([out_written, out_required; out => len], [timeline]);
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
    clear_outputs!([out_written, out_required; out => len], [timeline]);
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
    clear_outputs!([out_written, out_required; out => len], [timeline]);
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
    clear_outputs!([out_written, out_required; out => len], [timeline]);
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
    clear_outputs!([out_present, out_history_s], [timeline]);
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
    clear_outputs!([out_written, out_required; out => len], [timeline]);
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
    clear_outputs!([out_written, out_required; out => len], [event]);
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
/// `options.satellites` other than all satellites is refused, because the event names
/// the satellite.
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
    use sidereon_core::ephemeris::{
        ContinuityOptionRejection, ContinuityOptionsError, OrbitFitOptionsError,
    };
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
                SatelliteEventError::GapFitOptions(OrbitFitOptionsError::DidNotConverge {
                    iterations: 0,
                }),
                SidereonStatus::InvalidArgument,
                "gap_fit_options",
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

    fn read_last_error_text() -> String {
        let mut buf = [0u8; 512];
        let written = unsafe { sidereon_last_error_message(buf.as_mut_ptr().cast(), buf.len()) };
        String::from_utf8(buf[..written].to_vec()).expect("UTF-8 last error message")
    }

    unsafe fn assert_report_matches_core(
        report: *const SidereonSatelliteEventReport,
        expected: &CoreSatelliteEventReport,
    ) {
        let mut ts = 0u32;
        assert_eq!(
            sidereon_satellite_event_report_time_scale(report, &mut ts),
            SidereonStatus::Ok
        );
        assert_eq!(ts, time_scale_to_c_code(expected.time_scale));

        let mut sat_count = 0usize;
        assert_eq!(
            sidereon_satellite_event_report_satellite_count(report, &mut sat_count),
            SidereonStatus::Ok
        );
        assert_eq!(sat_count, expected.satellites.len());

        let mut ev_count = 0usize;
        assert_eq!(
            sidereon_satellite_event_report_event_count(report, &mut ev_count),
            SidereonStatus::Ok
        );
        assert_eq!(ev_count, expected.events().count());

        for (&sat, exp_tl) in &expected.satellites {
            let tok = satellite_token(sat);
            let mut present = false;
            let mut tl: *mut SidereonSatelliteTimeline = ptr::null_mut();
            assert_eq!(
                sidereon_satellite_event_report_timeline(
                    report,
                    tok.bytes.as_ptr(),
                    &mut present,
                    &mut tl,
                ),
                SidereonStatus::Ok
            );
            assert!(present && !tl.is_null());
            let mut summary: SidereonSatelliteTimelineSummary = std::mem::zeroed();
            assert_eq!(
                sidereon_satellite_timeline_summary(tl, &mut summary),
                SidereonStatus::Ok
            );
            assert_eq!(summary.satellite.bytes, tok.bytes);
            assert_eq!(
                summary.first_j2000_s.to_bits(),
                exp_tl.first_j2000_s.to_bits()
            );
            assert_eq!(
                summary.last_j2000_s.to_bits(),
                exp_tl.last_j2000_s.to_bits()
            );
            assert_eq!(summary.event_count, exp_tl.events.len());
            assert_eq!(summary.untested_count, exp_tl.untested.len());

            let mut ev_summaries = vec![
                std::mem::zeroed::<SidereonSatelliteEventSummary>();
                exp_tl.events.len().max(1)
            ];
            let mut ev_written = 0usize;
            let mut ev_required = 0usize;
            assert_eq!(
                sidereon_satellite_timeline_events(
                    tl,
                    ev_summaries.as_mut_ptr(),
                    ev_summaries.len(),
                    &mut ev_written,
                    &mut ev_required,
                ),
                SidereonStatus::Ok
            );
            assert_eq!(ev_written, exp_tl.events.len());
            assert_eq!(ev_required, exp_tl.events.len());

            for (ev_idx, exp_ev) in exp_tl.events.iter().enumerate() {
                let mut evidence =
                    vec![SidereonEventEvidence::default(); exp_ev.evidence.len().max(1)];
                let mut written = 0usize;
                let mut required = 0usize;
                assert_eq!(
                    sidereon_satellite_timeline_event_evidence(
                        tl,
                        ev_idx,
                        evidence.as_mut_ptr(),
                        evidence.len(),
                        &mut written,
                        &mut required,
                    ),
                    SidereonStatus::Ok
                );
                assert_eq!(written, exp_ev.evidence.len());
                assert_eq!(required, exp_ev.evidence.len());
                assert_event_matches_core(&ev_summaries[ev_idx], &evidence[..written], exp_ev);
            }

            let mut untested =
                vec![SidereonUntestedInterval::default(); exp_tl.untested.len().max(1)];
            let mut written = 0usize;
            let mut required = 0usize;
            assert_eq!(
                sidereon_satellite_timeline_untested(
                    tl,
                    untested.as_mut_ptr(),
                    untested.len(),
                    &mut written,
                    &mut required,
                ),
                SidereonStatus::Ok
            );
            assert_eq!(written, exp_tl.untested.len());
            assert_eq!(required, exp_tl.untested.len());
            for (g, e) in untested[..written].iter().zip(&exp_tl.untested) {
                assert_eq!(g.start_j2000_s.to_bits(), e.start_j2000_s.to_bits());
                assert_eq!(g.end_j2000_s.to_bits(), e.end_j2000_s.to_bits());
                assert_eq!(g.reason, untested_reason_to_c(e.reason));
            }
            sidereon_satellite_timeline_free(tl);
        }
    }

    fn load_g03_g04_g05_sp3_handles() -> [*mut SidereonSp3; 3] {
        let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let files = [
            "tests/fixtures/sp3/IGS0OPSFIN_20240040000_01D_15M_ORB_G03_G04_G05.SP3",
            "tests/fixtures/sp3/IGS0OPSFIN_20240050000_01D_15M_ORB_G03_G04_G05.SP3",
            "tests/fixtures/sp3/IGS0OPSFIN_20240060000_01D_15M_ORB_G03_G04_G05.SP3",
        ];
        let mut handles = [ptr::null_mut(); 3];
        for (slot, rel) in handles.iter_mut().zip(files) {
            let bytes = std::fs::read(manifest.join(rel)).expect("read SP3 fixture");
            assert_eq!(
                unsafe { sidereon_sp3_load(bytes.as_ptr(), bytes.len(), slot) },
                SidereonStatus::Ok
            );
        }
        handles
    }

    #[test]
    fn the_hold_out_check_has_the_three_kinds_and_its_own_orbit_tolerance() {
        let handles = load_g03_g04_g05_sp3_handles();
        let products = handles.map(|handle| handle.cast_const());
        let defaults = CoreSp3OrbitEventOptions::default();
        unsafe {
            let core_products = read_sp3_products("test", products.as_ptr(), 3).expect("handles");
            let run = |options: &SidereonSp3OrbitEventOptionsV2,
                       tolerance: *const SidereonSp3OrbitResidualTolerance| {
                let mut report = ptr::null_mut();
                let status = sidereon_sp3_orbit_events_v3(
                    products.as_ptr(),
                    3,
                    options,
                    tolerance,
                    &mut report,
                );
                if status != SidereonStatus::Ok {
                    assert!(report.is_null());
                    return Err(status);
                }
                let text = format!("{:?}", (*report).inner);
                sidereon_satellite_event_report_free(report);
                Ok(text)
            };
            let expected = |change: &dyn Fn(&mut CoreSp3OrbitEventOptions)| {
                let mut options = defaults.clone();
                change(&mut options);
                let report = core_sp3_orbit_events(&core_products, &options).expect("engine");
                Ok(format!("{report:?}"))
            };

            let mut options = sidereon_sp3_orbit_event_options_v2_default();
            assert_eq!(options.has_hold_out_tolerance_m, 2);
            assert_eq!(run(&options, ptr::null()), expected(&|_| {}));

            // The smallest tolerance for every sample, and no limits for any satellite.
            let mut tolerance = std::mem::MaybeUninit::uninit();
            assert_eq!(
                crate::sp3::sidereon_sp3_orbit_residual_tolerance_init(tolerance.as_mut_ptr()),
                SidereonStatus::Ok
            );
            let mut tolerance = tolerance.assume_init();
            tolerance.built_in_limits = false;
            let without_limits = run(&options, &tolerance);
            assert!(without_limits.as_ref().unwrap().contains("NoOrbitLimits"));
            assert_eq!(
                without_limits,
                expected(&|core| {
                    if let Some(orbit) = &mut core.orbit_residual_tolerance {
                        orbit.built_in_limits = false;
                    }
                })
            );

            // A flat value is stated together with its kind.
            options.hold_out_tolerance_m = 0.5;
            let refused = Err(SidereonStatus::InvalidArgument);
            assert_eq!(run(&options, ptr::null()), refused);
            options.has_hold_out_tolerance_m = 1;
            assert_eq!(
                run(&options, ptr::null()),
                expected(&|core| core.hold_out_tolerance_m = Some(0.5))
            );
            assert_eq!(run(&options, &tolerance), refused);

            options.has_hold_out_tolerance_m = 0;
            assert_eq!(
                run(&options, ptr::null()),
                expected(&|core| core.orbit_residual_tolerance = None)
            );
            assert_eq!(run(&options, &tolerance), refused);
            options.has_hold_out_tolerance_m = 3;
            assert_eq!(run(&options, ptr::null()), refused);
            for handle in handles {
                sidereon_sp3_free(handle);
            }
        }
        for (reason, code) in [
            (CoreUntestedReason::RunEnd, 6),
            (CoreUntestedReason::ToleranceAboveMaximum, 7),
            (CoreUntestedReason::NoOrbitLimits, 8),
        ] {
            assert_eq!(untested_reason_to_c(reason), code);
        }
    }

    /// Call V1 and V2 with the same gap fit and expect the engine's refusal of
    /// `sp3_orbit_events` from both. Returns the payload's `cause`.
    unsafe fn assert_gap_fit_refused(
        products: &[*const SidereonSp3],
        permissive_ut1: bool,
        environment: *const SidereonStatePropagationEnvironment,
        configure: impl Fn(&mut crate::orbit_fit::SidereonOrbitFitOptions),
    ) -> serde_json::Value {
        let mut v1 = sidereon_sp3_orbit_event_options_default();
        v1.gap_fit.use_custom_fit = true;
        v1.gap_fit.permissive_ut1 = permissive_ut1;
        v1.gap_fit.environment = environment;
        configure(&mut v1.gap_fit.fit.base);
        let mut v2 = sidereon_sp3_orbit_event_options_v2_default();
        v2.gap_fit.use_custom_fit = true;
        v2.gap_fit.permissive_ut1 = permissive_ut1;
        v2.gap_fit.environment = environment;
        configure(&mut v2.gap_fit.fit.base.base);

        let core_products =
            read_sp3_products("test", products.as_ptr(), products.len()).expect("live SP3 handles");
        let core_options =
            sp3_orbit_event_options_v2_from_c("test", &v2).expect("options reach the engine");
        let expected = core_sp3_orbit_events(&core_products, &core_options)
            .expect_err("the engine refuses the gap fit");
        assert!(matches!(expected, SatelliteEventError::GapFitOptions(_)));

        let mut cause = serde_json::Value::Null;
        for operation in ["sidereon_sp3_orbit_events", "sidereon_sp3_orbit_events_v2"] {
            let mut report: *mut SidereonSatelliteEventReport = ptr::dangling_mut();
            let (data, len) = (products.as_ptr(), products.len());
            let status = if operation.ends_with("_v2") {
                sidereon_sp3_orbit_events_v2(data, len, &v2, &mut report)
            } else {
                sidereon_sp3_orbit_events(data, len, &v1, &mut report)
            };
            assert_eq!(status, SidereonStatus::InvalidArgument, "{operation}");
            assert!(report.is_null(), "{operation}");
            assert_eq!(read_last_error_text(), format!("{operation}: {expected}"));
            let (family, json) = read_last_engine_error();
            assert_eq!(family, SidereonEngineErrorFamily::SatelliteEvents);
            assert_eq!(json["operation"], operation);
            assert_eq!(json["error"], satellite_event_error_value(&expected));
            assert_eq!(json["error"]["kind"], "gap_fit_options");
            cause = json["error"]["fields"]["cause"].clone();
        }
        cause
    }

    #[test]
    fn sp3_orbit_events_return_refused_gap_fit_options() {
        const SW_CSV: &str = "DATE,BSRN,ND,KP1,KP2,KP3,KP4,KP5,KP6,KP7,KP8,KP_SUM,AP1,AP2,AP3,AP4,AP5,AP6,AP7,AP8,AP_AVG,CP,C9,ISN,F10.7_OBS,F10.7_ADJ,F10.7_DATA_TYPE,F10.7_OBS_CENTER81,F10.7_OBS_LAST81,F10.7_ADJ_CENTER81,F10.7_ADJ_LAST81\n\
            2024-01-01,2551,1,,,,,,,,,,,,,,,,,,,,,118,171.0,168.0,PRM,153.0,152.0,150.0,149.0\n";
        let handles = load_g03_g04_g05_sp3_handles();
        unsafe {
            let products = handles.map(|handle| handle.cast_const());
            let mut table: *mut crate::space_weather::SidereonSpaceWeatherTable = ptr::null_mut();
            assert_eq!(
                crate::space_weather::sidereon_space_weather_table_parse_csv(
                    SW_CSV.as_ptr(),
                    SW_CSV.len(),
                    &mut table,
                ),
                SidereonStatus::Ok
            );
            let environment = SidereonStatePropagationEnvironment {
                gravity_tide_system: SidereonGravityTideSystem::TideFree as u32,
                solar_shadow: ptr::null(),
                earth_radiation_pressure: ptr::null(),
                context: ptr::null(),
                space_weather: table,
            };
            let eop_samples =
                [60312, 60316].map(|mjd_utc| crate::iers2010::SidereonIers2010EopSample {
                    mjd_utc,
                    xp_arcsec: 0.1,
                    yp_arcsec: 0.2,
                    ut1_minus_utc_s: -0.05,
                    lod_s: 0.001,
                    dx_arcsec: 0.0,
                    dy_arcsec: 0.0,
                    has_pole_rates: false,
                    pole_rates_rad_s: [0.0; 2],
                });
            let mut strict_provider = ptr::null_mut();
            assert_eq!(
                crate::iers2010::sidereon_iers2010_earth_orientation_provider_new(
                    eop_samples.as_ptr(),
                    eop_samples.len(),
                    &mut strict_provider,
                ),
                SidereonStatus::Ok
            );

            // The whole series has gaps; its first day alone has none.
            for series in [&products[..], &products[..1]] {
                // A space-weather table without drag.
                let cause = assert_gap_fit_refused(series, true, &environment, |_| {});
                assert_eq!(cause["kind"], "propagation");
                assert!(cause["fields"].get("satellite").is_none());

                let cause = assert_gap_fit_refused(series, true, ptr::null(), |fit| {
                    fit.max_steps = 0;
                });
                assert_eq!(cause["kind"], "propagation");

                let cause = assert_gap_fit_refused(series, true, ptr::null(), |fit| {
                    fit.min_ledger_samples = 0;
                });
                assert_eq!(cause["kind"], "invalid_option");
                assert_eq!(cause["fields"]["field"], "min_ledger_samples");

                // A provider of the caller keeps its own UT1 policy.
                for permissive in [true, false] {
                    let mut provider = ptr::null_mut();
                    assert_eq!(
                        crate::iers2010::sidereon_iers2010_earth_orientation_provider_with_validity(
                            strict_provider,
                            !permissive,
                            &mut provider,
                        ),
                        SidereonStatus::Ok
                    );
                    let context = crate::force_models::SidereonPropagationContext {
                        de_ephemeris: ptr::null(),
                        earth_orientation: provider,
                    };
                    let environment = SidereonStatePropagationEnvironment {
                        context: &context,
                        space_weather: ptr::null(),
                        ..environment
                    };
                    let cause = assert_gap_fit_refused(series, permissive, &environment, |fit| {
                        fit.force_model = SidereonPropagationForceModel::EarthPhaseB as u32;
                    });
                    let modes = ["strict", "permissive"];
                    assert_eq!(cause["kind"], "ut1_validity_mismatch");
                    assert_eq!(cause["fields"]["fit"], modes[usize::from(permissive)]);
                    assert_eq!(
                        cause["fields"]["provider_mode"],
                        modes[usize::from(!permissive)]
                    );
                    crate::iers2010::sidereon_iers2010_earth_orientation_provider_free(provider);
                }
            }
            crate::iers2010::sidereon_iers2010_earth_orientation_provider_free(strict_provider);

            crate::space_weather::sidereon_space_weather_table_free(table);
            for handle in handles {
                sidereon_sp3_free(handle);
            }
        }
    }

    /// Without a provider in the environment, a gap fit runs with the built-in
    /// one under the UT1 policy of the request, as the engine does with a
    /// provider of that policy.
    #[test]
    fn sp3_orbit_events_give_the_built_in_orientation_the_policy_of_the_gap_fit() {
        type Configure = fn(&mut crate::orbit_fit::SidereonOrbitFitOptions);
        let models: [Configure; 4] = [
            |fit| fit.force_model = SidereonPropagationForceModel::EarthPhaseB as u32,
            |fit| {
                fit.force_model = SidereonPropagationForceModel::Composite as u32;
                fit.force_components.has_two_body = true;
                fit.force_components.has_solid_earth_tide = true;
            },
            |fit| {
                fit.force_model = SidereonPropagationForceModel::Composite as u32;
                fit.force_components.has_two_body = true;
                fit.force_components.has_solid_earth_pole_tide = true;
            },
            |fit| {
                fit.force_model = SidereonPropagationForceModel::Composite as u32;
                fit.force_components.has_two_body = true;
                fit.force_components.has_spherical_harmonic = true;
                fit.force_components.spherical_harmonic_max_degree = 2;
                fit.force_components.spherical_harmonic_max_order = 2;
            },
        ];
        let handles = load_g03_g04_g05_sp3_handles();
        unsafe {
            let products = handles.map(|handle| handle.cast_const());
            let core_products = read_sp3_products("test", products.as_ptr(), products.len())
                .expect("live SP3 handles");
            let token = [satellite_token(
                GnssSatelliteId::new(GnssSystem::Gps, 3).expect("G03"),
            )];
            let selection = SidereonSatelliteSelection {
                kind: SidereonSatelliteSelectionKind::Satellites as u32,
                system: SidereonGnssSystem::Gps as u32,
                satellites: token.as_ptr(),
                satellite_count: token.len(),
            };
            for (index, configure) in models.into_iter().enumerate() {
                for permissive in [None, Some(false)] {
                    // One strict case is enough: the policy is all that differs.
                    if permissive.is_some() && index > 0 {
                        continue;
                    }
                    let mut v1 = sidereon_sp3_orbit_event_options_default();
                    let mut v2 = sidereon_sp3_orbit_event_options_v2_default();
                    v1.satellites = selection;
                    v2.satellites = selection;
                    v1.gap_fit.side_s = 5_400.0;
                    v2.gap_fit.side_s = 5_400.0;
                    v1.gap_fit.min_side_samples = 6;
                    v2.gap_fit.min_side_samples = 6;
                    v1.gap_fit.use_custom_fit = true;
                    v2.gap_fit.use_custom_fit = true;
                    for fit in [&mut v1.gap_fit.fit.base, &mut v2.gap_fit.fit.base.base] {
                        configure(fit);
                        fit.integrator = SidereonPropagationIntegrator::Rk4 as u32;
                        fit.initial_step_s = 600.0;
                    }
                    if let Some(permissive) = permissive {
                        v1.gap_fit.permissive_ut1 = permissive;
                        v2.gap_fit.permissive_ut1 = permissive;
                    }
                    let mode = match permissive {
                        Some(false) => ValidityMode::Strict,
                        _ => ValidityMode::Permissive,
                    };

                    let mut core = sp3_orbit_event_options_v2_from_c("test", &v2)
                        .expect("options reach the engine");
                    let gap_fit = core.gap_fit.as_mut().expect("the gap fit is enabled");
                    assert_eq!(gap_fit.validity, mode);
                    gap_fit.fit.propagation_context = PropagationContext::new()
                        .with_body_fixed_frame_provider(Arc::new(
                            TdbEarthOrientationProvider::new().with_validity(mode),
                        ));
                    let expected = core_sp3_orbit_events(&core_products, &core)
                        .expect("the engine accepts the gap fit");
                    // The gap in the series of G03 is tested.
                    assert!(expected
                        .satellites
                        .values()
                        .flat_map(|timeline| &timeline.untested)
                        .all(|span| !matches!(
                            span.reason,
                            CoreUntestedReason::FitFailed
                                | CoreUntestedReason::GapTooLong
                                | CoreUntestedReason::TooFewSamples
                        )));

                    let (data, len) = (products.as_ptr(), products.len());
                    let mut report = ptr::null_mut();
                    assert_eq!(
                        sidereon_sp3_orbit_events(data, len, &v1, &mut report),
                        SidereonStatus::Ok,
                        "model {index}, {mode:?}"
                    );
                    assert_report_matches_core(report, &expected);
                    sidereon_satellite_event_report_free(report);
                    report = ptr::null_mut();
                    assert_eq!(
                        sidereon_sp3_orbit_events_v2(data, len, &v2, &mut report),
                        SidereonStatus::Ok,
                        "model {index}, {mode:?}"
                    );
                    assert_report_matches_core(report, &expected);
                    sidereon_satellite_event_report_free(report);
                }
            }
            for handle in handles {
                sidereon_sp3_free(handle);
            }
        }
    }

    #[test]
    fn sp3_orbit_events_v2_defaults_and_old_call_match_engine_bit_for_bit() {
        let core_gap = CoreGapFitOptions::default();
        let core_opts = CoreSp3OrbitEventOptions::default();
        let v1_gap = sidereon_gap_fit_options_default();
        let v2_gap = sidereon_gap_fit_options_v2_default();
        let v1_opts = sidereon_sp3_orbit_event_options_default();
        let v2_opts = sidereon_sp3_orbit_event_options_v2_default();

        assert_eq!(
            v2_gap.struct_size as usize,
            std::mem::size_of::<SidereonGapFitOptionsV2>()
        );
        assert_eq!(v2_gap.abi_version, SIDEREON_GAP_FIT_OPTIONS_V2_ABI_VERSION);
        assert_eq!(v2_gap.side_s.to_bits(), core_gap.side_s.to_bits());
        assert_eq!(v2_gap.side_s.to_bits(), v1_gap.side_s.to_bits());
        assert_eq!(v2_gap.min_side_samples, core_gap.min_side_samples);
        assert_eq!(v2_gap.min_side_samples, v1_gap.min_side_samples);
        assert_eq!(v2_gap.max_gap_s.to_bits(), core_gap.max_gap_s.to_bits());
        assert_eq!(v2_gap.max_gap_s.to_bits(), v1_gap.max_gap_s.to_bits());
        assert_eq!(v2_gap.bound_m.to_bits(), core_gap.bound_m.to_bits());
        assert_eq!(v2_gap.bound_m.to_bits(), v1_gap.bound_m.to_bits());
        assert!(!v2_gap.use_custom_fit);
        assert!(v2_gap.environment.is_null());
        assert_eq!(
            v2_gap.permissive_ut1,
            matches!(core_gap.validity, ValidityMode::Permissive)
        );
        assert_eq!(v2_gap.permissive_ut1, v1_gap.permissive_ut1);
        assert_eq!(
            v2_gap.fit.abi_version,
            crate::orbit_fit::SIDEREON_ORBIT_FIT_OPTIONS_V3_ABI
        );
        assert_eq!(
            v2_gap.fit.geometry_thresholds.cond_cutoff.to_bits(),
            core_gap.fit.geometry_thresholds.cond_cutoff.to_bits()
        );
        assert_eq!(
            v2_gap.fit.geometry_thresholds.gdop_cutoff.to_bits(),
            core_gap.fit.geometry_thresholds.gdop_cutoff.to_bits()
        );

        assert_eq!(
            v2_opts.struct_size as usize,
            std::mem::size_of::<SidereonSp3OrbitEventOptionsV2>()
        );
        assert_eq!(
            v2_opts.abi_version,
            SIDEREON_SP3_ORBIT_EVENT_OPTIONS_V2_ABI_VERSION
        );
        assert_eq!(v2_opts.satellites.kind, v1_opts.satellites.kind);
        assert_eq!(
            v2_opts.has_product_disagreement_bound_m,
            core_opts.product_disagreement_bound_m.is_some()
        );
        assert_eq!(
            v2_opts.product_disagreement_bound_m.to_bits(),
            core_opts
                .product_disagreement_bound_m
                .unwrap_or(0.0)
                .to_bits()
        );
        assert_eq!(
            v2_opts.has_hold_out_tolerance_m,
            SidereonSp3ResidualToleranceKind::Orbit as u8
        );
        assert_eq!(
            v2_opts.hold_out_tolerance_m.to_bits(),
            core_opts.hold_out_tolerance_m.unwrap_or(0.0).to_bits()
        );
        assert_eq!(v2_opts.enable_gap_fit, core_opts.gap_fit.is_some());

        let handles = load_g03_g04_g05_sp3_handles();
        unsafe {
            let sp3_ptrs: [*const SidereonSp3; 3] = [handles[0], handles[1], handles[2]];
            let core_sp3s: [&Sp3; 3] = [
                &(*handles[0]).inner,
                &(*handles[1]).inner,
                &(*handles[2]).inner,
            ];
            let exp_default = core_sp3_orbit_events(&core_sp3s, &core_opts).expect("core default");

            let mut rep_v1: *mut SidereonSatelliteEventReport = ptr::null_mut();
            let mut rep_v2: *mut SidereonSatelliteEventReport = ptr::null_mut();
            let mut rep_v2_null: *mut SidereonSatelliteEventReport = ptr::null_mut();
            assert_eq!(
                sidereon_sp3_orbit_events(sp3_ptrs.as_ptr(), sp3_ptrs.len(), &v1_opts, &mut rep_v1),
                SidereonStatus::Ok
            );
            assert_eq!(
                sidereon_sp3_orbit_events_v2(
                    sp3_ptrs.as_ptr(),
                    sp3_ptrs.len(),
                    &v2_opts,
                    &mut rep_v2,
                ),
                SidereonStatus::Ok
            );
            assert_eq!(
                sidereon_sp3_orbit_events_v2(
                    sp3_ptrs.as_ptr(),
                    sp3_ptrs.len(),
                    ptr::null(),
                    &mut rep_v2_null,
                ),
                SidereonStatus::Ok
            );

            assert_report_matches_core(rep_v1, &exp_default);
            assert_report_matches_core(rep_v2, &exp_default);
            assert_report_matches_core(rep_v2_null, &exp_default);

            sidereon_satellite_event_report_free(rep_v2_null);
            sidereon_satellite_event_report_free(rep_v2);
            sidereon_satellite_event_report_free(rep_v1);
            for h in handles {
                sidereon_sp3_free(h);
            }
        }
    }

    #[test]
    fn sp3_orbit_events_v2_custom_fit_and_geometry_thresholds_match_engine_by_bits() {
        use sidereon_core::geometry_quality::{GeometryQualityThresholds, ObservabilityTier};

        let handles = load_g03_g04_g05_sp3_handles();
        unsafe {
            let sp3_ptrs: [*const SidereonSp3; 3] = [handles[0], handles[1], handles[2]];
            let core_sp3s: [&Sp3; 3] = [
                &(*handles[0]).inner,
                &(*handles[1]).inner,
                &(*handles[2]).inner,
            ];
            let g03 = GnssSatelliteId::new(GnssSystem::Gps, 3).expect("G03");
            let g03_tok = [satellite_token(g03)];

            // 1. Custom V3 fit (TwoBody force model + custom geometry_thresholds) shifts
            //    G03's gap-fit ArcFitResidual rms_3d_m relative to default EarthPhaseA and
            //    matches sidereon::satellite_events::sp3_orbit_events bit for bit.
            let mut v2_opts = sidereon_sp3_orbit_event_options_v2_default();
            v2_opts.satellites = SidereonSatelliteSelection {
                kind: SidereonSatelliteSelectionKind::Satellites as u32,
                system: SidereonGnssSystem::Gps as u32,
                satellites: g03_tok.as_ptr(),
                satellite_count: g03_tok.len(),
            };
            v2_opts.gap_fit.use_custom_fit = true;
            v2_opts.gap_fit.fit.base.base.force_model =
                SidereonPropagationForceModel::TwoBody as u32;
            v2_opts.gap_fit.fit.geometry_thresholds = SidereonGeometryQualityThresholds {
                cond_cutoff: 1.5e6,
                gdop_cutoff: 4.25,
            };

            let decoded = sp3_orbit_event_options_v2_from_c("test_decode", &v2_opts)
                .expect("decode V2 options");
            let decoded_gap = decoded.gap_fit.as_ref().expect("gap_fit enabled");
            assert_eq!(
                decoded_gap.fit.geometry_thresholds.cond_cutoff.to_bits(),
                1.5e6_f64.to_bits()
            );
            assert_eq!(
                decoded_gap.fit.geometry_thresholds.gdop_cutoff.to_bits(),
                4.25_f64.to_bits()
            );

            let mut core_opts = CoreSp3OrbitEventOptions::default();
            core_opts.satellites = CoreSatelliteSelection::Satellites(vec![g03]);
            let mut core_gap = CoreGapFitOptions::default();
            core_gap.fit.force_model = ForceModelKind::TwoBody {
                mu_km3_s2: MU_EARTH,
            };
            core_gap.fit.geometry_thresholds = GeometryQualityThresholds {
                cond_cutoff: 1.5e6,
                gdop_cutoff: 4.25,
            };
            core_opts.gap_fit = Some(core_gap);

            let mut exp_default_opts = CoreSp3OrbitEventOptions::default();
            exp_default_opts.satellites = CoreSatelliteSelection::Satellites(vec![g03]);
            let exp_default =
                core_sp3_orbit_events(&core_sp3s, &exp_default_opts).expect("core default G03");
            let exp_custom = core_sp3_orbit_events(&core_sp3s, &core_opts).expect("core custom");

            let default_rms = exp_default
                .events()
                .flat_map(|ev| ev.evidence.iter())
                .find_map(|e| match e {
                    CoreEventEvidence::ArcFitResidual { rms_3d_m, .. } => Some(*rms_3d_m),
                    _ => None,
                })
                .expect("default G03 ArcFitResidual");
            let custom_rms = exp_custom
                .events()
                .flat_map(|ev| ev.evidence.iter())
                .find_map(|e| match e {
                    CoreEventEvidence::ArcFitResidual { rms_3d_m, .. } => Some(*rms_3d_m),
                    _ => None,
                })
                .expect("custom TwoBody G03 ArcFitResidual");
            assert_ne!(
                default_rms.to_bits(),
                custom_rms.to_bits(),
                "TwoBody force model must change G03 gap-fit rms_3d_m"
            );

            let mut rep_custom: *mut SidereonSatelliteEventReport = ptr::null_mut();
            assert_eq!(
                sidereon_sp3_orbit_events_v2(
                    sp3_ptrs.as_ptr(),
                    sp3_ptrs.len(),
                    &v2_opts,
                    &mut rep_custom,
                ),
                SidereonStatus::Ok
            );
            assert_report_matches_core(rep_custom, &exp_custom);
            sidereon_satellite_event_report_free(rep_custom);

            // 2. Demonstrate each new geometry_thresholds field changing the fit result
            //    produced from the decoded GapFitOptions::fit. Inside sp3_orbit_events,
            //    fit_gaps reads only fit_rms_3d_m from fit_precise_ephemeris_sample_orbit_with_validity;
            //    passing the decoded GapFitOptions::fit directly to that engine fit on the
            //    2024-01-04 G03 SP3 arc proves both cutoffs change geometry_quality.tier:
            //    - Case A: tightening cond_cutoff below the arc's condition number (with loose
            //      gdop_cutoff) flips tier from Nominal to Weak.
            //    - Case B: tightening gdop_cutoff below the arc's GDOP (with loose cond_cutoff)
            //      flips tier from Nominal to Weak.
            let g03_samples: Vec<_> = (*handles[0])
                .inner
                .precise_ephemeris_samples()
                .into_iter()
                .filter(|s| s.sat == g03)
                .collect();
            let arc_samples = &g03_samples[..12];

            let mut base_opts = sidereon_sp3_orbit_event_options_v2_default();
            base_opts.gap_fit.use_custom_fit = true;
            base_opts.gap_fit.fit.base.base.force_model =
                SidereonPropagationForceModel::TwoBody as u32;
            let base_decoded =
                sp3_orbit_event_options_v2_from_c("test_base", &base_opts).expect("decode base");
            let base_gap = base_decoded.gap_fit.expect("gap_fit");
            let base_fit =
                sidereon::orbit_determination::fit_precise_ephemeris_sample_orbit_with_validity(
                    arc_samples,
                    g03,
                    &base_gap.fit,
                    base_gap.validity,
                )
                .expect("base G03 arc fit");
            let base_gq = base_fit.value.fits[&g03].geometry_quality;
            assert!(base_gq.condition_number.is_finite() && base_gq.condition_number > 0.0);
            assert!(base_gq.gdop.is_finite() && base_gq.gdop > 0.0);

            let loose_cond = base_gq.condition_number * 10.0 + 1.0;
            let loose_gdop = base_gq.gdop * 10.0 + 1.0;
            let tight_cond = base_gq.condition_number * 0.5;
            let tight_gdop = base_gq.gdop * 0.5;

            // Loose baseline: Nominal
            let mut loose_opts = base_opts;
            loose_opts.gap_fit.fit.geometry_thresholds = SidereonGeometryQualityThresholds {
                cond_cutoff: loose_cond,
                gdop_cutoff: loose_gdop,
            };
            let loose_gap = sp3_orbit_event_options_v2_from_c("test_loose", &loose_opts)
                .expect("decode loose")
                .gap_fit
                .expect("gap_fit");
            let loose_fit =
                sidereon::orbit_determination::fit_precise_ephemeris_sample_orbit_with_validity(
                    arc_samples,
                    g03,
                    &loose_gap.fit,
                    loose_gap.validity,
                )
                .expect("loose fit");
            assert_eq!(
                loose_fit.value.fits[&g03].geometry_quality.tier,
                ObservabilityTier::Nominal
            );

            // Case A: cond_cutoff alone flips Nominal -> Weak
            let mut cond_opts = base_opts;
            cond_opts.gap_fit.fit.geometry_thresholds = SidereonGeometryQualityThresholds {
                cond_cutoff: tight_cond,
                gdop_cutoff: loose_gdop,
            };
            let cond_gap = sp3_orbit_event_options_v2_from_c("test_cond", &cond_opts)
                .expect("decode cond")
                .gap_fit
                .expect("gap_fit");
            let cond_fit =
                sidereon::orbit_determination::fit_precise_ephemeris_sample_orbit_with_validity(
                    arc_samples,
                    g03,
                    &cond_gap.fit,
                    cond_gap.validity,
                )
                .expect("cond fit");
            let mut exp_cond_orbit = sidereon::orbit_determination::OrbitFitOptions::default();
            exp_cond_orbit.force_model = ForceModelKind::TwoBody {
                mu_km3_s2: MU_EARTH,
            };
            exp_cond_orbit.geometry_thresholds = GeometryQualityThresholds {
                cond_cutoff: tight_cond,
                gdop_cutoff: loose_gdop,
            };
            let exp_cond_fit =
                sidereon::orbit_determination::fit_precise_ephemeris_sample_orbit_with_validity(
                    arc_samples,
                    g03,
                    &exp_cond_orbit,
                    ValidityMode::Permissive,
                )
                .expect("expected cond fit");
            assert_eq!(
                cond_fit.value.fits[&g03].geometry_quality.tier,
                ObservabilityTier::Weak
            );
            assert_eq!(
                cond_fit.value.fits[&g03].geometry_quality,
                exp_cond_fit.value.fits[&g03].geometry_quality
            );
            assert_eq!(
                cond_fit.value.fits[&g03].fit_rms_3d_m.to_bits(),
                exp_cond_fit.value.fits[&g03].fit_rms_3d_m.to_bits()
            );

            // Case B: gdop_cutoff alone flips Nominal -> Weak
            let mut gdop_opts = base_opts;
            gdop_opts.gap_fit.fit.geometry_thresholds = SidereonGeometryQualityThresholds {
                cond_cutoff: loose_cond,
                gdop_cutoff: tight_gdop,
            };
            let gdop_gap = sp3_orbit_event_options_v2_from_c("test_gdop", &gdop_opts)
                .expect("decode gdop")
                .gap_fit
                .expect("gap_fit");
            let gdop_fit =
                sidereon::orbit_determination::fit_precise_ephemeris_sample_orbit_with_validity(
                    arc_samples,
                    g03,
                    &gdop_gap.fit,
                    gdop_gap.validity,
                )
                .expect("gdop fit");
            let mut exp_gdop_orbit = sidereon::orbit_determination::OrbitFitOptions::default();
            exp_gdop_orbit.force_model = ForceModelKind::TwoBody {
                mu_km3_s2: MU_EARTH,
            };
            exp_gdop_orbit.geometry_thresholds = GeometryQualityThresholds {
                cond_cutoff: loose_cond,
                gdop_cutoff: tight_gdop,
            };
            let exp_gdop_fit =
                sidereon::orbit_determination::fit_precise_ephemeris_sample_orbit_with_validity(
                    arc_samples,
                    g03,
                    &exp_gdop_orbit,
                    ValidityMode::Permissive,
                )
                .expect("expected gdop fit");
            assert_eq!(
                gdop_fit.value.fits[&g03].geometry_quality.tier,
                ObservabilityTier::Weak
            );
            assert_eq!(
                gdop_fit.value.fits[&g03].geometry_quality,
                exp_gdop_fit.value.fits[&g03].geometry_quality
            );
            assert_eq!(
                gdop_fit.value.fits[&g03].fit_rms_3d_m.to_bits(),
                exp_gdop_fit.value.fits[&g03].fit_rms_3d_m.to_bits()
            );

            // 3. Policy-attached space-weather table flows through environment.space_weather
            //    as SpaceWeatherSource::TableWithPolicy.
            const SW_CSV: &str = "DATE,BSRN,ND,KP1,KP2,KP3,KP4,KP5,KP6,KP7,KP8,KP_SUM,AP1,AP2,AP3,AP4,AP5,AP6,AP7,AP8,AP_AVG,CP,C9,ISN,F10.7_OBS,F10.7_ADJ,F10.7_DATA_TYPE,F10.7_OBS_CENTER81,F10.7_OBS_LAST81,F10.7_ADJ_CENTER81,F10.7_ADJ_LAST81\n\
                2024-01-01,2551,1,,,,,,,,,,,,,,,,,,,,,118,171.0,168.0,PRM,153.0,152.0,150.0,149.0\n";
            let mut strict_tbl: *mut crate::space_weather::SidereonSpaceWeatherTable =
                ptr::null_mut();
            assert_eq!(
                crate::space_weather::sidereon_space_weather_table_parse_csv(
                    SW_CSV.as_ptr(),
                    SW_CSV.len(),
                    &mut strict_tbl,
                ),
                SidereonStatus::Ok
            );
            let mut lenient_pol = std::mem::MaybeUninit::uninit();
            assert_eq!(
                crate::space_weather::sidereon_space_weather_policy_lenient(
                    lenient_pol.as_mut_ptr()
                ),
                SidereonStatus::Ok
            );
            let lenient_pol = lenient_pol.assume_init();
            let mut lenient_tbl: *mut crate::space_weather::SidereonSpaceWeatherTable =
                ptr::null_mut();
            assert_eq!(
                crate::space_weather::sidereon_space_weather_table_with_policy(
                    strict_tbl,
                    &lenient_pol,
                    &mut lenient_tbl,
                ),
                SidereonStatus::Ok
            );
            let env = SidereonStatePropagationEnvironment {
                gravity_tide_system: SidereonGravityTideSystem::TideFree as u32,
                solar_shadow: ptr::null(),
                earth_radiation_pressure: ptr::null(),
                context: ptr::null(),
                space_weather: lenient_tbl,
            };
            let mut sw_opts = v2_opts;
            sw_opts.gap_fit.fit.base.base.has_drag = true;
            sw_opts.gap_fit.environment = &env;
            let sw_decoded = sp3_orbit_event_options_v2_from_c("test_sw", &sw_opts)
                .expect("decode with space weather policy");
            assert!(matches!(
                sw_decoded.gap_fit.expect("gap_fit").fit.space_weather,
                Some(sidereon_core::astro::forces::SpaceWeatherSource::TableWithPolicy(_, _))
            ));
            let mut rep_sw: *mut SidereonSatelliteEventReport = ptr::null_mut();
            assert_eq!(
                sidereon_sp3_orbit_events_v2(
                    sp3_ptrs.as_ptr(),
                    sp3_ptrs.len(),
                    &sw_opts,
                    &mut rep_sw,
                ),
                SidereonStatus::Ok
            );
            let core_tbl = Arc::new(
                sidereon_core::astro::space_weather::parse_csv(SW_CSV)
                    .expect("parse SW CSV")
                    .value,
            );
            let mut exp_sw_opts = CoreSp3OrbitEventOptions::default();
            exp_sw_opts.satellites = CoreSatelliteSelection::Satellites(vec![g03]);
            let mut exp_sw_gap = CoreGapFitOptions::default();
            exp_sw_gap.fit.force_model = ForceModelKind::TwoBody {
                mu_km3_s2: MU_EARTH,
            };
            exp_sw_gap.fit.drag = Some(
                DragParameters::from_bc_factor_m2_kg(
                    0.01,
                    SpaceWeather::default(),
                    DragForce::DEFAULT_REENTRY_ALTITUDE_KM,
                )
                .expect("default drag"),
            );
            exp_sw_gap.fit.space_weather = Some(
                sidereon_core::astro::forces::SpaceWeatherSource::TableWithPolicy(
                    core_tbl,
                    sidereon_core::astro::space_weather::SpaceWeatherPolicy::lenient(),
                ),
            );
            exp_sw_gap.fit.geometry_thresholds = GeometryQualityThresholds {
                cond_cutoff: 1.5e6,
                gdop_cutoff: 4.25,
            };
            exp_sw_opts.gap_fit = Some(exp_sw_gap);
            let exp_sw =
                core_sp3_orbit_events(&core_sp3s, &exp_sw_opts).expect("core sw orbit events");
            assert_report_matches_core(rep_sw, &exp_sw);

            sidereon_satellite_event_report_free(rep_sw);
            crate::space_weather::sidereon_space_weather_table_free(lenient_tbl);
            crate::space_weather::sidereon_space_weather_table_free(strict_tbl);
            for h in handles {
                sidereon_sp3_free(h);
            }
        }
    }

    #[test]
    fn sp3_orbit_events_v2_validation_null_wrong_size_and_inactive_modes() {
        let handles = load_g03_g04_g05_sp3_handles();
        unsafe {
            let sp3_ptrs: [*const SidereonSp3; 3] = [handles[0], handles[1], handles[2]];
            let sp3_one = handles[0];

            // 1. Invalid geometry_thresholds and V3 ABI version match neighbouring
            //    sidereon_fit_sp3_precise_orbit_v3 in both status and error suffix,
            //    and clear any prior engine error.
            type MutateV3 = fn(&mut SidereonOrbitFitOptionsV3);
            let invalid_cases: [(&str, MutateV3); 9] = [
                ("cond_cutoff == 0.0", |f| {
                    f.geometry_thresholds.cond_cutoff = 0.0;
                }),
                ("cond_cutoff < 0.0", |f| {
                    f.geometry_thresholds.cond_cutoff = -1.0;
                }),
                ("cond_cutoff NaN", |f| {
                    f.geometry_thresholds.cond_cutoff = f64::NAN;
                }),
                ("cond_cutoff inf", |f| {
                    f.geometry_thresholds.cond_cutoff = f64::INFINITY;
                }),
                ("gdop_cutoff == 0.0", |f| {
                    f.geometry_thresholds.gdop_cutoff = 0.0;
                }),
                ("gdop_cutoff < 0.0", |f| {
                    f.geometry_thresholds.gdop_cutoff = -2.5;
                }),
                ("gdop_cutoff NaN", |f| {
                    f.geometry_thresholds.gdop_cutoff = f64::NAN;
                }),
                ("gdop_cutoff inf", |f| {
                    f.geometry_thresholds.gdop_cutoff = f64::INFINITY;
                }),
                ("V3 abi_version == 99", |f| {
                    f.abi_version = 99;
                }),
            ];

            for (label, mutate) in invalid_cases {
                let mut ref_fit = std::mem::MaybeUninit::<SidereonOrbitFitOptionsV3>::uninit();
                assert_eq!(
                    crate::orbit_fit::sidereon_orbit_fit_options_v3_init(ref_fit.as_mut_ptr()),
                    SidereonStatus::Ok
                );
                let mut ref_fit = ref_fit.assume_init();
                mutate(&mut ref_fit);

                let mut fit_rep: *mut crate::orbit_fit::SidereonOrbitFitReport = ptr::null_mut();
                let ref_status = crate::orbit_fit::sidereon_fit_sp3_precise_orbit_v3(
                    sp3_one,
                    c"G03".as_ptr(),
                    &ref_fit,
                    ptr::null(),
                    &mut fit_rep,
                );
                assert!(fit_rep.is_null(), "{label}: fit_rep must be null");
                let ref_msg = read_last_error_text();
                let ref_suffix = ref_msg
                    .strip_prefix("sidereon_fit_sp3_precise_orbit_v3: ")
                    .unwrap_or_else(|| panic!("{label}: unexpected orbit-fit message {ref_msg}"));

                // Seed a prior engine error (no_products) so we verify pre-engine failure clears it.
                let mut seed_rep: *mut SidereonSatelliteEventReport = ptr::null_mut();
                assert_eq!(
                    sidereon_sp3_orbit_events(ptr::null(), 0, ptr::null(), &mut seed_rep),
                    SidereonStatus::InvalidArgument
                );

                let mut opts = sidereon_sp3_orbit_event_options_v2_default();
                opts.gap_fit.use_custom_fit = true;
                mutate(&mut opts.gap_fit.fit);

                let mut rep: *mut SidereonSatelliteEventReport = ptr::dangling_mut();
                let got_status = sidereon_sp3_orbit_events_v2(
                    sp3_ptrs.as_ptr(),
                    sp3_ptrs.len(),
                    &opts,
                    &mut rep,
                );
                assert_eq!(got_status, ref_status, "{label}: status mismatch");
                assert_eq!(got_status, SidereonStatus::InvalidArgument);
                assert!(rep.is_null(), "{label}: out_report must be zeroed on error");

                let got_msg = read_last_error_text();
                assert_eq!(
                    got_msg,
                    format!("sidereon_sp3_orbit_events_v2: {ref_suffix}"),
                    "{label}: error message mismatch"
                );
                let mut info = SidereonEngineErrorInfo {
                    family: SidereonEngineErrorFamily::SatelliteEvents,
                    payload_len: 99,
                };
                assert_eq!(
                    sidereon_last_engine_error_info(&mut info),
                    SidereonStatus::Ok
                );
                assert_eq!(
                    info.family,
                    SidereonEngineErrorFamily::None,
                    "{label}: prior engine error must be cleared"
                );
            }

            // 2. Null pointers.
            let default_opts = sidereon_sp3_orbit_event_options_v2_default();
            assert_eq!(
                sidereon_sp3_orbit_events_v2(
                    sp3_ptrs.as_ptr(),
                    sp3_ptrs.len(),
                    &default_opts,
                    ptr::null_mut(),
                ),
                SidereonStatus::NullPointer
            );
            let mut rep: *mut SidereonSatelliteEventReport = ptr::null_mut();
            assert_eq!(
                sidereon_sp3_orbit_events_v2(ptr::null(), 1, &default_opts, &mut rep),
                SidereonStatus::NullPointer
            );
            assert!(rep.is_null());
            let with_null: [*const SidereonSp3; 1] = [ptr::null()];
            assert_eq!(
                sidereon_sp3_orbit_events_v2(with_null.as_ptr(), 1, &default_opts, &mut rep),
                SidereonStatus::NullPointer
            );
            assert!(rep.is_null());

            // 3. Wrong struct_size and abi_version on outer and nested gap_fit structs.
            let outer_sz = std::mem::size_of::<SidereonSp3OrbitEventOptionsV2>() as u32;
            for bad_sz in [0, outer_sz - 1, outer_sz + 1] {
                let mut bad = default_opts;
                bad.struct_size = bad_sz;
                assert_eq!(
                    sidereon_sp3_orbit_events_v2(sp3_ptrs.as_ptr(), sp3_ptrs.len(), &bad, &mut rep),
                    SidereonStatus::InvalidArgument
                );
                assert!(rep.is_null());
                assert!(read_last_error_text().contains("struct_size"));
            }
            let mut bad_outer_ver = default_opts;
            bad_outer_ver.abi_version = 99;
            assert_eq!(
                sidereon_sp3_orbit_events_v2(
                    sp3_ptrs.as_ptr(),
                    sp3_ptrs.len(),
                    &bad_outer_ver,
                    &mut rep,
                ),
                SidereonStatus::InvalidArgument
            );
            assert!(rep.is_null());

            let gap_sz = std::mem::size_of::<SidereonGapFitOptionsV2>() as u32;
            for bad_sz in [0, gap_sz - 1, gap_sz + 1] {
                let mut bad = default_opts;
                bad.gap_fit.struct_size = bad_sz;
                assert_eq!(
                    sidereon_sp3_orbit_events_v2(sp3_ptrs.as_ptr(), sp3_ptrs.len(), &bad, &mut rep),
                    SidereonStatus::InvalidArgument
                );
                assert!(rep.is_null());
                assert!(read_last_error_text().contains("struct_size"));
            }
            let mut bad_gap_ver = default_opts;
            bad_gap_ver.gap_fit.abi_version = 99;
            assert_eq!(
                sidereon_sp3_orbit_events_v2(
                    sp3_ptrs.as_ptr(),
                    sp3_ptrs.len(),
                    &bad_gap_ver,
                    &mut rep,
                ),
                SidereonStatus::InvalidArgument
            );
            assert!(rep.is_null());

            // 4. Inactive mode options are not checked:
            //    - enable_gap_fit == false ignores invalid gap_fit fields.
            let mut gap_off = default_opts;
            gap_off.enable_gap_fit = false;
            gap_off.gap_fit.struct_size = 0;
            gap_off.gap_fit.abi_version = 99;
            gap_off.gap_fit.fit.geometry_thresholds.cond_cutoff = f64::NAN;
            assert_eq!(
                sidereon_sp3_orbit_events_v2(sp3_ptrs.as_ptr(), sp3_ptrs.len(), &gap_off, &mut rep),
                SidereonStatus::Ok
            );
            sidereon_satellite_event_report_free(rep);

            //    - use_custom_fit == false ignores invalid gap_fit.fit fields.
            let mut fit_off = default_opts;
            fit_off.gap_fit.use_custom_fit = false;
            fit_off.gap_fit.fit.abi_version = 99;
            fit_off.gap_fit.fit.geometry_thresholds.cond_cutoff = 0.0;
            rep = ptr::null_mut();
            assert_eq!(
                sidereon_sp3_orbit_events_v2(sp3_ptrs.as_ptr(), sp3_ptrs.len(), &fit_off, &mut rep),
                SidereonStatus::Ok
            );
            sidereon_satellite_event_report_free(rep);

            for h in handles {
                sidereon_sp3_free(h);
            }
        }
    }

    #[test]
    fn sp3_orbit_events_v2_rejects_overlapping_output_without_clobbering_inputs() {
        let handles = load_g03_g04_g05_sp3_handles();
        const SW_CSV: &str = "DATE,BSRN,ND,KP1,KP2,KP3,KP4,KP5,KP6,KP7,KP8,KP_SUM,AP1,AP2,AP3,AP4,AP5,AP6,AP7,AP8,AP_AVG,CP,C9,ISN,F10.7_OBS,F10.7_ADJ,F10.7_DATA_TYPE,F10.7_OBS_CENTER81,F10.7_OBS_LAST81,F10.7_ADJ_CENTER81,F10.7_ADJ_LAST81\n\
            2024-01-01,2551,1,,,,,,,,,,,,,,,,,,,,,118,171.0,168.0,PRM,153.0,152.0,150.0,149.0\n";
        unsafe {
            let mut sp3_ptrs: [*const SidereonSp3; 3] = [handles[0], handles[1], handles[2]];
            let sp3_ptrs_ptr = sp3_ptrs.as_mut_ptr();
            let mut sw_tbl: *mut crate::space_weather::SidereonSpaceWeatherTable = ptr::null_mut();
            assert_eq!(
                crate::space_weather::sidereon_space_weather_table_parse_csv(
                    SW_CSV.as_ptr(),
                    SW_CSV.len(),
                    &mut sw_tbl,
                ),
                SidereonStatus::Ok
            );
            let mut baseline_sw_summary = std::mem::MaybeUninit::uninit();
            assert_eq!(
                crate::space_weather::sidereon_space_weather_table_summary(
                    sw_tbl,
                    baseline_sw_summary.as_mut_ptr(),
                ),
                SidereonStatus::Ok
            );
            let baseline_sw_summary = baseline_sw_summary.assume_init();
            assert!(baseline_sw_summary.day_count + baseline_sw_summary.monthly_count >= 1);
            let eop_samples = [
                crate::iers2010::SidereonIers2010EopSample {
                    mjd_utc: 60312,
                    xp_arcsec: 0.1,
                    yp_arcsec: 0.2,
                    ut1_minus_utc_s: -0.05,
                    lod_s: 0.001,
                    dx_arcsec: 0.0,
                    dy_arcsec: 0.0,
                    has_pole_rates: false,
                    pole_rates_rad_s: [0.0; 2],
                },
                crate::iers2010::SidereonIers2010EopSample {
                    mjd_utc: 60316,
                    xp_arcsec: 0.1,
                    yp_arcsec: 0.2,
                    ut1_minus_utc_s: -0.05,
                    lod_s: 0.001,
                    dx_arcsec: 0.0,
                    dy_arcsec: 0.0,
                    has_pole_rates: false,
                    pole_rates_rad_s: [0.0; 2],
                },
            ];
            let mut eop_provider: *mut crate::iers2010::SidereonIers2010EarthOrientationProvider =
                ptr::null_mut();
            assert_eq!(
                crate::iers2010::sidereon_iers2010_earth_orientation_provider_new(
                    eop_samples.as_ptr(),
                    eop_samples.len(),
                    &mut eop_provider,
                ),
                SidereonStatus::Ok
            );
            let mut ctx = crate::force_models::SidereonPropagationContext {
                de_ephemeris: ptr::null(),
                earth_orientation: eop_provider.cast_const(),
            };
            let ctx_ptr = ptr::addr_of_mut!(ctx);
            let mut env = SidereonStatePropagationEnvironment {
                gravity_tide_system: SidereonGravityTideSystem::ZeroTide as u32,
                solar_shadow: ptr::null(),
                earth_radiation_pressure: ptr::null(),
                context: ctx_ptr.cast_const(),
                space_weather: sw_tbl.cast_const(),
            };
            let env_ptr = ptr::addr_of_mut!(env);
            let g03 = GnssSatelliteId::new(GnssSystem::Gps, 3).expect("G03");
            let mut sat_tokens = [satellite_token(g03)];
            let sat_tokens_ptr = sat_tokens.as_mut_ptr();

            let mut opts = sidereon_sp3_orbit_event_options_v2_default();
            opts.satellites = SidereonSatelliteSelection {
                kind: SidereonSatelliteSelectionKind::Satellites as u32,
                system: SidereonGnssSystem::Gps as u32,
                satellites: sat_tokens_ptr.cast_const(),
                satellite_count: sat_tokens.len(),
            };
            opts.gap_fit.use_custom_fit = true;
            opts.gap_fit.fit.base.base.force_model = SidereonPropagationForceModel::TwoBody as u32;
            opts.gap_fit.fit.base.base.has_drag = true;
            opts.gap_fit.permissive_ut1 = false;
            opts.gap_fit.environment = env_ptr.cast_const();
            let opts_ptr = ptr::addr_of_mut!(opts);

            // Capture baseline report before aliasing calls.
            let core_sp3s: [&Sp3; 3] = [
                &(*handles[0]).inner,
                &(*handles[1]).inner,
                &(*handles[2]).inner,
            ];
            let baseline_core_opts =
                sp3_orbit_event_options_v2_from_c("test_baseline", opts_ptr.cast_const())
                    .expect("decode opts");
            let baseline_core =
                core_sp3_orbit_events(&core_sp3s, &baseline_core_opts).expect("core baseline");

            // Seed a prior engine error to verify overlap rejection clears it.
            let mut seed_rep: *mut SidereonSatelliteEventReport = ptr::null_mut();
            assert_eq!(
                sidereon_sp3_orbit_events(ptr::null(), 0, ptr::null(), &mut seed_rep),
                SidereonStatus::InvalidArgument
            );

            // 1. out_report overlapping options must fail without zeroing options.
            let orig_struct_size = (*opts_ptr).struct_size;
            let orig_abi_version = (*opts_ptr).abi_version;
            let opts_alias = opts_ptr.cast::<*mut SidereonSatelliteEventReport>();
            assert_eq!(
                sidereon_sp3_orbit_events_v2(
                    sp3_ptrs_ptr.cast_const(),
                    sp3_ptrs.len(),
                    opts_ptr.cast_const(),
                    opts_alias,
                ),
                SidereonStatus::InvalidArgument
            );
            assert!(read_last_error_text().contains("overlaps"));
            assert_eq!((*opts_ptr).struct_size, orig_struct_size);
            assert_eq!((*opts_ptr).abi_version, orig_abi_version);
            let mut info = SidereonEngineErrorInfo {
                family: SidereonEngineErrorFamily::SatelliteEvents,
                payload_len: 99,
            };
            assert_eq!(
                sidereon_last_engine_error_info(&mut info),
                SidereonStatus::Ok
            );
            assert_eq!(info.family, SidereonEngineErrorFamily::None);

            // 2. out_report overlapping products[0] handle must fail without corrupting it.
            let sp3_alias = handles[0].cast::<*mut SidereonSatelliteEventReport>();
            assert_eq!(
                sidereon_sp3_orbit_events_v2(
                    sp3_ptrs_ptr.cast_const(),
                    sp3_ptrs.len(),
                    opts_ptr.cast_const(),
                    sp3_alias,
                ),
                SidereonStatus::InvalidArgument
            );
            assert!(read_last_error_text().contains("overlaps"));

            // 3. out_report overlapping products pointer array must fail without modifying it.
            let products_alias = sp3_ptrs_ptr.cast::<*mut SidereonSatelliteEventReport>();
            assert_eq!(
                sidereon_sp3_orbit_events_v2(
                    sp3_ptrs_ptr.cast_const(),
                    sp3_ptrs.len(),
                    opts_ptr.cast_const(),
                    products_alias,
                ),
                SidereonStatus::InvalidArgument
            );
            assert!(read_last_error_text().contains("overlaps"));
            assert_eq!(*sp3_ptrs_ptr, handles[0].cast_const());

            // 4. out_report overlapping satellites token slice must fail without modifying it.
            let orig_tok_bytes = (*sat_tokens_ptr).bytes;
            let sat_alias = sat_tokens_ptr.cast::<*mut SidereonSatelliteEventReport>();
            assert_eq!(
                sidereon_sp3_orbit_events_v2(
                    sp3_ptrs_ptr.cast_const(),
                    sp3_ptrs.len(),
                    opts_ptr.cast_const(),
                    sat_alias,
                ),
                SidereonStatus::InvalidArgument
            );
            assert!(read_last_error_text().contains("overlaps"));
            assert_eq!((*sat_tokens_ptr).bytes, orig_tok_bytes);

            // 5. out_report overlapping environment, nested context, earth_orientation, and
            //    space_weather handles must each fail without modifying any of them.
            let orig_tide = (*env_ptr).gravity_tide_system;
            let env_alias = env_ptr.cast::<*mut SidereonSatelliteEventReport>();
            assert_eq!(
                sidereon_sp3_orbit_events_v2(
                    sp3_ptrs_ptr.cast_const(),
                    sp3_ptrs.len(),
                    opts_ptr.cast_const(),
                    env_alias,
                ),
                SidereonStatus::InvalidArgument
            );
            assert!(read_last_error_text().contains("overlaps"));
            assert_eq!((*env_ptr).gravity_tide_system, orig_tide);
            assert_eq!((*env_ptr).space_weather, sw_tbl.cast_const());

            let ctx_alias = ptr::addr_of_mut!((*ctx_ptr).earth_orientation)
                .cast::<*mut SidereonSatelliteEventReport>();
            assert_eq!(
                sidereon_sp3_orbit_events_v2(
                    sp3_ptrs_ptr.cast_const(),
                    sp3_ptrs.len(),
                    opts_ptr.cast_const(),
                    ctx_alias,
                ),
                SidereonStatus::InvalidArgument
            );
            assert!(read_last_error_text().contains("overlaps"));
            assert_eq!((*ctx_ptr).earth_orientation, eop_provider.cast_const());

            let eop_alias = eop_provider.cast::<*mut SidereonSatelliteEventReport>();
            assert_eq!(
                sidereon_sp3_orbit_events_v2(
                    sp3_ptrs_ptr.cast_const(),
                    sp3_ptrs.len(),
                    opts_ptr.cast_const(),
                    eop_alias,
                ),
                SidereonStatus::InvalidArgument
            );
            assert!(read_last_error_text().contains("overlaps"));

            let sw_alias = sw_tbl.cast::<*mut SidereonSatelliteEventReport>();
            assert_eq!(
                sidereon_sp3_orbit_events_v2(
                    sp3_ptrs_ptr.cast_const(),
                    sp3_ptrs.len(),
                    opts_ptr.cast_const(),
                    sw_alias,
                ),
                SidereonStatus::InvalidArgument
            );
            assert!(read_last_error_text().contains("overlaps"));
            let mut sw_summary = std::mem::MaybeUninit::uninit();
            assert_eq!(
                crate::space_weather::sidereon_space_weather_table_summary(
                    sw_tbl,
                    sw_summary.as_mut_ptr(),
                ),
                SidereonStatus::Ok
            );
            let sw_summary = sw_summary.assume_init();
            assert_eq!(sw_summary.day_count, baseline_sw_summary.day_count);
            assert_eq!(sw_summary.monthly_count, baseline_sw_summary.monthly_count);
            assert_eq!(sw_summary.skip_count, baseline_sw_summary.skip_count);
            assert_eq!(sw_summary.warning_count, baseline_sw_summary.warning_count);

            // 6. All inputs and handles remain intact and produce the exact baseline report.
            let mut rep: *mut SidereonSatelliteEventReport = ptr::null_mut();
            assert_eq!(
                sidereon_sp3_orbit_events_v2(
                    sp3_ptrs_ptr.cast_const(),
                    sp3_ptrs.len(),
                    opts_ptr.cast_const(),
                    &mut rep,
                ),
                SidereonStatus::Ok
            );
            assert_report_matches_core(rep, &baseline_core);

            sidereon_satellite_event_report_free(rep);
            crate::iers2010::sidereon_iers2010_earth_orientation_provider_free(eop_provider);
            crate::space_weather::sidereon_space_weather_table_free(sw_tbl);
            for h in handles {
                sidereon_sp3_free(h);
            }
        }
    }

    #[test]
    fn satellite_event_options_abi_size_and_offsets() {
        use std::mem::{align_of, offset_of, size_of};

        // V2 gap-fit options layout invariants.
        assert_eq!(offset_of!(SidereonGapFitOptionsV2, struct_size), 0);
        assert_eq!(offset_of!(SidereonGapFitOptionsV2, abi_version), 4);
        assert!(
            offset_of!(SidereonGapFitOptionsV2, side_s)
                > offset_of!(SidereonGapFitOptionsV2, abi_version)
        );
        assert!(
            offset_of!(SidereonGapFitOptionsV2, min_side_samples)
                > offset_of!(SidereonGapFitOptionsV2, side_s)
        );
        assert!(
            offset_of!(SidereonGapFitOptionsV2, max_gap_s)
                > offset_of!(SidereonGapFitOptionsV2, min_side_samples)
        );
        assert!(
            offset_of!(SidereonGapFitOptionsV2, bound_m)
                > offset_of!(SidereonGapFitOptionsV2, max_gap_s)
        );
        assert!(
            offset_of!(SidereonGapFitOptionsV2, use_custom_fit)
                > offset_of!(SidereonGapFitOptionsV2, bound_m)
        );
        assert!(
            offset_of!(SidereonGapFitOptionsV2, fit)
                > offset_of!(SidereonGapFitOptionsV2, use_custom_fit)
        );
        assert_eq!(
            offset_of!(SidereonGapFitOptionsV2, fit) % align_of::<SidereonOrbitFitOptionsV3>(),
            0
        );
        assert!(
            offset_of!(SidereonGapFitOptionsV2, environment)
                >= offset_of!(SidereonGapFitOptionsV2, fit)
                    + size_of::<SidereonOrbitFitOptionsV3>()
        );
        assert!(
            offset_of!(SidereonGapFitOptionsV2, permissive_ut1)
                >= offset_of!(SidereonGapFitOptionsV2, environment)
                    + size_of::<*const SidereonStatePropagationEnvironment>()
        );
        assert!(size_of::<SidereonGapFitOptionsV2>() > size_of::<SidereonGapFitOptions>());

        // V2 SP3 orbit event options layout invariants.
        assert_eq!(offset_of!(SidereonSp3OrbitEventOptionsV2, struct_size), 0);
        assert_eq!(offset_of!(SidereonSp3OrbitEventOptionsV2, abi_version), 4);
        assert!(
            offset_of!(SidereonSp3OrbitEventOptionsV2, satellites)
                > offset_of!(SidereonSp3OrbitEventOptionsV2, abi_version)
        );
        assert!(
            offset_of!(
                SidereonSp3OrbitEventOptionsV2,
                has_product_disagreement_bound_m
            ) >= offset_of!(SidereonSp3OrbitEventOptionsV2, satellites)
                + size_of::<SidereonSatelliteSelection>()
        );
        assert!(
            offset_of!(SidereonSp3OrbitEventOptionsV2, product_disagreement_bound_m)
                > offset_of!(
                    SidereonSp3OrbitEventOptionsV2,
                    has_product_disagreement_bound_m
                )
        );
        assert!(
            offset_of!(SidereonSp3OrbitEventOptionsV2, has_hold_out_tolerance_m)
                > offset_of!(SidereonSp3OrbitEventOptionsV2, product_disagreement_bound_m)
        );
        assert!(
            offset_of!(SidereonSp3OrbitEventOptionsV2, hold_out_tolerance_m)
                > offset_of!(SidereonSp3OrbitEventOptionsV2, has_hold_out_tolerance_m)
        );
        assert!(
            offset_of!(SidereonSp3OrbitEventOptionsV2, enable_gap_fit)
                > offset_of!(SidereonSp3OrbitEventOptionsV2, hold_out_tolerance_m)
        );
        assert!(
            offset_of!(SidereonSp3OrbitEventOptionsV2, gap_fit)
                > offset_of!(SidereonSp3OrbitEventOptionsV2, enable_gap_fit)
        );
        assert_eq!(
            offset_of!(SidereonSp3OrbitEventOptionsV2, gap_fit)
                % align_of::<SidereonGapFitOptionsV2>(),
            0
        );
        assert_eq!(
            size_of::<SidereonSp3OrbitEventOptionsV2>(),
            offset_of!(SidereonSp3OrbitEventOptionsV2, gap_fit)
                + size_of::<SidereonGapFitOptionsV2>()
        );
        assert!(
            size_of::<SidereonSp3OrbitEventOptionsV2>() > size_of::<SidereonSp3OrbitEventOptions>()
        );

        // Existing V1 structs keep their exact field offsets.
        assert_eq!(offset_of!(SidereonGapFitOptions, abi_version), 0);
        assert_eq!(offset_of!(SidereonSp3OrbitEventOptions, abi_version), 0);
    }
}
