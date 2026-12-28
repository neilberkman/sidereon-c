//! C ABI for `sidereon::prediction_quality`: predicted-vs-truth orbit/clock
//! assessment over a receiver grid (`assess_prediction`) and inter-prediction
//! continuity (`prediction_continuity`).

use super::*;
use crate::engine_error::{
    engine_error_operation_boundary, record_engine_error, SidereonEngineErrorFamily,
};
use crate::ephemeris_source::{with_ephemeris_source, SidereonEphemerisSourceRef};
use crate::orbit_scoring::{
    SidereonClockDatum, SidereonErrorStats, SidereonOrbitRegime, SidereonRtnComponents,
    SidereonSisreWeights, SidereonTriadVelocity,
};
use sidereon_core::orbit_scoring::{
    ClockDatum as CoreClockDatum, OrbitRegime as CoreOrbitRegime,
    SisreWeightSelection as CoreSisreWeightSelection, SisreWeights as CoreSisreWeights,
    TriadVelocity as CoreTriadVelocity,
};
use sidereon_core::prediction_quality::{
    assess_prediction as core_assess_prediction,
    prediction_continuity as core_prediction_continuity, ComparedSource,
    LineOfSightErrorStats as CoreLineOfSightErrorStats,
    PredictionContinuity as CorePredictionContinuity,
    PredictionContinuityReport as CorePredictionContinuityReport,
    PredictionEpochQuality as CorePredictionEpochQuality, PredictionQualityError,
    PredictionQualityOptions as CorePredictionQualityOptions,
    PredictionQualityReport as CorePredictionQualityReport, PredictionSpan as CorePredictionSpan,
    ReceiverGrid as CoreReceiverGrid, SatellitePredictionQuality as CoreSatellitePredictionQuality,
    DEFAULT_GRID_LATITUDE_BANDS, DEFAULT_GRID_LONGITUDES, MAX_GRID_RECEIVERS, MAX_SPAN_EPOCHS,
};

/// Largest number of epochs a `SidereonPredictionSpan` holds (`MAX_SPAN_EPOCHS`).
pub const SIDEREON_PREDICTION_MAX_SPAN_EPOCHS: usize = 1_000_000;
const _: () = assert!(SIDEREON_PREDICTION_MAX_SPAN_EPOCHS == MAX_SPAN_EPOCHS);

/// Latitude bands of the default `SidereonReceiverGrid`.
pub const SIDEREON_PREDICTION_DEFAULT_GRID_LATITUDE_BANDS: usize = 36;
const _: () =
    assert!(SIDEREON_PREDICTION_DEFAULT_GRID_LATITUDE_BANDS == DEFAULT_GRID_LATITUDE_BANDS);

/// Longitudes per band of the default `SidereonReceiverGrid`.
pub const SIDEREON_PREDICTION_DEFAULT_GRID_LONGITUDES: usize = 72;
const _: () = assert!(SIDEREON_PREDICTION_DEFAULT_GRID_LONGITUDES == DEFAULT_GRID_LONGITUDES);

/// Largest number of receivers a `SidereonReceiverGrid` holds (`MAX_GRID_RECEIVERS`).
pub const SIDEREON_PREDICTION_MAX_GRID_RECEIVERS: usize = 1_000_000;
const _: () = assert!(SIDEREON_PREDICTION_MAX_GRID_RECEIVERS == MAX_GRID_RECEIVERS);

/// ABI version for `SidereonPredictionQualityOptions`.
pub const SIDEREON_PREDICTION_QUALITY_OPTIONS_ABI_VERSION: u32 = 1;

/// Regularly sampled J2000 time span (`sidereon::prediction_quality::PredictionSpan`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SidereonPredictionSpan {
    pub start_j2000_s: f64,
    pub end_j2000_s: f64,
    pub step_s: f64,
}

/// Owned Earth-fixed receiver grid (`sidereon::prediction_quality::ReceiverGrid`).
/// Create with `sidereon_receiver_grid_default`,
/// `sidereon_receiver_grid_equal_area`, or `sidereon_receiver_grid_from_ecef_m`
/// and release with `sidereon_receiver_grid_free`.
pub struct SidereonReceiverGrid {
    pub(crate) inner: CoreReceiverGrid,
}

/// Options for `sidereon_prediction_quality_assess` and
/// `sidereon_prediction_quality_continuity`. Initialize with
/// `sidereon_prediction_quality_options_default`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonPredictionQualityOptions {
    /// Must equal `SIDEREON_PREDICTION_QUALITY_OPTIONS_ABI_VERSION`.
    pub abi_version: u32,
    /// `SidereonTriadVelocity` code (default `Inertial`).
    pub triad: u32,
    /// Half step for velocity and clock-rate differences, seconds.
    pub velocity_half_step_s: f64,
    /// When false, uses `SisreWeightSelection::Montenbruck2018`; when true, uses `sisre_weights`.
    pub use_custom_sisre_weights: bool,
    /// Caller-supplied SISRE weights when `use_custom_sisre_weights` is true.
    pub sisre_weights: SidereonSisreWeights,
    /// `SidereonClockDatum` code (default `EpochSystemMedian`).
    pub clock_datum: u32,
    /// Optional borrowed `SidereonReceiverGrid`; NULL uses the default 36x72 equal-area grid.
    pub grid: *const SidereonReceiverGrid,
    /// Elevation mask in degrees in `[-90, 90]` (default 0).
    pub elevation_mask_deg: f64,
    /// Code chip rate in chips/s (default GPS L1 C/A 1.023e6).
    pub chip_rate_hz: f64,
    /// Carrier frequency in Hz (default GPS L1 1575.42e6).
    pub carrier_hz: f64,
}

/// Line-of-sight range, range-rate, code-phase, and Doppler error statistics
/// (`Option<LineOfSightErrorStats>`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SidereonLineOfSightErrorStats {
    /// Whether any receiver saw the satellite.
    pub present: bool,
    pub count: usize,
    pub range_max_abs_m: f64,
    pub range_rms_m: f64,
    pub range_rate_max_abs_m_s: f64,
    pub range_rate_rms_m_s: f64,
    pub code_phase_max_abs_chips: f64,
    pub code_phase_rms_chips: f64,
    pub doppler_max_abs_hz: f64,
    pub doppler_rms_hz: f64,
}

/// Per-epoch quality differences for one satellite (`PredictionEpochQuality`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SidereonPredictionEpochQuality {
    pub epoch_index: usize,
    pub t_j2000_s: f64,
    pub components: SidereonRtnComponents,
    pub orbit_3d_m: f64,
    pub has_clock_m: bool,
    pub clock_m: f64,
    pub has_clock_rate_m_s: bool,
    pub clock_rate_m_s: f64,
    pub sisre_orbit_m: f64,
    pub has_sisre_m: bool,
    pub sisre_m: f64,
    pub line_of_sight_orbit: SidereonLineOfSightErrorStats,
    pub line_of_sight: SidereonLineOfSightErrorStats,
}

/// Coverage breakdown for one satellite over the span (`PredictionCoverage`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SidereonPredictionCoverage {
    pub epochs: usize,
    pub scored: usize,
    pub clocked: usize,
    pub truth_missing: usize,
    pub predicted_missing: usize,
}

/// Summary statistics for one satellite in a `SidereonPredictionQualityReport`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSatellitePredictionSummary {
    pub satellite: SidereonSatelliteToken,
    pub has_orbit_regime: bool,
    pub orbit_regime: SidereonOrbitRegime,
    pub has_sisre_weights: bool,
    pub sisre_weights: SidereonSisreWeights,
    pub epoch_count: usize,
    pub radial: SidereonErrorStats,
    pub transverse: SidereonErrorStats,
    pub normal: SidereonErrorStats,
    pub orbit_3d: SidereonErrorStats,
    pub sisre_orbit: SidereonErrorStats,
    pub clock: SidereonErrorStats,
    pub sisre: SidereonErrorStats,
    pub line_of_sight_orbit: SidereonLineOfSightErrorStats,
    pub line_of_sight: SidereonLineOfSightErrorStats,
    pub coverage: SidereonPredictionCoverage,
}

/// Continuity summary for one satellite (`PredictionContinuity`).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonPredictionContinuity {
    pub satellite: SidereonSatelliteToken,
    pub overlap_epochs: usize,
    pub has_overlap_start: bool,
    pub overlap_start_j2000_s: f64,
    pub has_overlap_end: bool,
    pub overlap_end_j2000_s: f64,
    pub has_orbit_3d_max_m: bool,
    pub orbit_3d_max_m: f64,
    pub has_clock_max_abs_m: bool,
    pub clock_max_abs_m: f64,
    pub line_of_sight_orbit: SidereonLineOfSightErrorStats,
    pub line_of_sight: SidereonLineOfSightErrorStats,
}

/// Owned assessment report returned by `sidereon_prediction_quality_assess`.
/// Release with `sidereon_prediction_quality_report_free`.
pub struct SidereonPredictionQualityReport {
    pub(crate) inner: CorePredictionQualityReport,
}

/// Owned continuity report returned by `sidereon_prediction_quality_continuity`.
/// Release with `sidereon_prediction_continuity_report_free`.
pub struct SidereonPredictionContinuityReport {
    pub(crate) inner: CorePredictionContinuityReport,
}

fn los_stats_to_c(stats: Option<CoreLineOfSightErrorStats>) -> SidereonLineOfSightErrorStats {
    match stats {
        Some(s) => SidereonLineOfSightErrorStats {
            present: true,
            count: s.count,
            range_max_abs_m: s.range_max_abs_m,
            range_rms_m: s.range_rms_m,
            range_rate_max_abs_m_s: s.range_rate_max_abs_m_s,
            range_rate_rms_m_s: s.range_rate_rms_m_s,
            code_phase_max_abs_chips: s.code_phase_max_abs_chips,
            code_phase_rms_chips: s.code_phase_rms_chips,
            doppler_max_abs_hz: s.doppler_max_abs_hz,
            doppler_rms_hz: s.doppler_rms_hz,
        },
        None => SidereonLineOfSightErrorStats::default(),
    }
}

fn epoch_quality_to_c(ep: &CorePredictionEpochQuality) -> SidereonPredictionEpochQuality {
    SidereonPredictionEpochQuality {
        epoch_index: ep.epoch_index,
        t_j2000_s: ep.t_j2000_s,
        components: SidereonRtnComponents {
            radial_m: ep.components.radial_m,
            transverse_m: ep.components.transverse_m,
            normal_m: ep.components.normal_m,
        },
        orbit_3d_m: ep.orbit_3d_m,
        has_clock_m: ep.clock_m.is_some(),
        clock_m: ep.clock_m.unwrap_or(0.0),
        has_clock_rate_m_s: ep.clock_rate_m_s.is_some(),
        clock_rate_m_s: ep.clock_rate_m_s.unwrap_or(0.0),
        sisre_orbit_m: ep.sisre_orbit_m,
        has_sisre_m: ep.sisre_m.is_some(),
        sisre_m: ep.sisre_m.unwrap_or(0.0),
        line_of_sight_orbit: los_stats_to_c(ep.line_of_sight_orbit),
        line_of_sight: los_stats_to_c(ep.line_of_sight),
    }
}

fn orbit_regime_to_c(regime: CoreOrbitRegime) -> SidereonOrbitRegime {
    match regime {
        CoreOrbitRegime::Meo => SidereonOrbitRegime::Meo,
        CoreOrbitRegime::Igso => SidereonOrbitRegime::Igso,
        CoreOrbitRegime::Geo => SidereonOrbitRegime::Geo,
    }
}

fn satellite_summary_to_c(
    sat: &CoreSatellitePredictionQuality,
) -> SidereonSatellitePredictionSummary {
    SidereonSatellitePredictionSummary {
        satellite: satellite_token(sat.satellite),
        has_orbit_regime: sat.orbit_regime.is_some(),
        orbit_regime: sat
            .orbit_regime
            .map_or(SidereonOrbitRegime::Meo, orbit_regime_to_c),
        has_sisre_weights: sat.sisre_weights.is_some(),
        sisre_weights: sat
            .sisre_weights
            .map_or_else(SidereonSisreWeights::default, SidereonSisreWeights::from),
        epoch_count: sat.epochs.len(),
        radial: SidereonErrorStats::from(sat.radial),
        transverse: SidereonErrorStats::from(sat.transverse),
        normal: SidereonErrorStats::from(sat.normal),
        orbit_3d: SidereonErrorStats::from(sat.orbit_3d),
        sisre_orbit: SidereonErrorStats::from(sat.sisre_orbit),
        clock: SidereonErrorStats::from(sat.clock),
        sisre: SidereonErrorStats::from(sat.sisre),
        line_of_sight_orbit: los_stats_to_c(sat.line_of_sight_orbit),
        line_of_sight: los_stats_to_c(sat.line_of_sight),
        coverage: SidereonPredictionCoverage {
            epochs: sat.coverage.epochs,
            scored: sat.coverage.scored,
            clocked: sat.coverage.clocked,
            truth_missing: sat.coverage.truth_missing,
            predicted_missing: sat.coverage.predicted_missing,
        },
    }
}

fn continuity_to_c(entry: &CorePredictionContinuity) -> SidereonPredictionContinuity {
    SidereonPredictionContinuity {
        satellite: satellite_token(entry.satellite),
        overlap_epochs: entry.overlap_epochs,
        has_overlap_start: entry.overlap_start_j2000_s.is_some(),
        overlap_start_j2000_s: entry.overlap_start_j2000_s.unwrap_or(0.0),
        has_overlap_end: entry.overlap_end_j2000_s.is_some(),
        overlap_end_j2000_s: entry.overlap_end_j2000_s.unwrap_or(0.0),
        has_orbit_3d_max_m: entry.orbit_3d_max_m.is_some(),
        orbit_3d_max_m: entry.orbit_3d_max_m.unwrap_or(0.0),
        has_clock_max_abs_m: entry.clock_max_abs_m.is_some(),
        clock_max_abs_m: entry.clock_max_abs_m.unwrap_or(0.0),
        line_of_sight_orbit: los_stats_to_c(entry.line_of_sight_orbit),
        line_of_sight: los_stats_to_c(entry.line_of_sight),
    }
}

fn compared_source_label(src: ComparedSource) -> &'static str {
    match src {
        ComparedSource::Predicted => "predicted",
        ComparedSource::Truth => "truth",
        _ => "unknown",
    }
}

fn prediction_quality_error_value(err: &PredictionQualityError) -> serde_json::Value {
    use PredictionQualityError as E;
    match err {
        E::InvalidInput { field, reason } => serde_json::json!({
            "kind": "invalid_input",
            "fields": {"field": field, "reason": reason},
        }),
        E::TimeScaleMismatch { predicted, truth } => serde_json::json!({
            "kind": "time_scale_mismatch",
            "fields": {"predicted": predicted.abbrev(), "truth": truth.abbrev()},
        }),
        E::SourceRefused {
            product,
            satellite,
            epoch_index,
            error,
        } => serde_json::json!({
            "kind": "source_refused",
            "fields": {
                "product": compared_source_label(*product),
                "satellite": satellite.to_string(),
                "epoch_index": epoch_index,
                "message": error.to_string(),
            },
        }),
        E::NonFiniteState {
            product,
            satellite,
            epoch_index,
        } => serde_json::json!({
            "kind": "non_finite_state",
            "fields": {
                "product": compared_source_label(*product),
                "satellite": satellite.to_string(),
                "epoch_index": epoch_index,
            },
        }),
        E::DegenerateTruthState {
            satellite,
            epoch_index,
        } => serde_json::json!({
            "kind": "degenerate_truth_state",
            "fields": {
                "satellite": satellite.to_string(),
                "epoch_index": epoch_index,
            },
        }),
        E::NoSisreWeights { satellite, regime } => serde_json::json!({
            "kind": "no_sisre_weights",
            "fields": {
                "satellite": satellite.to_string(),
                "regime": regime.to_string(),
            },
        }),
        E::UndeterminedOrbitRegime { satellite } => serde_json::json!({
            "kind": "undetermined_orbit_regime",
            "fields": {"satellite": satellite.to_string()},
        }),
        E::NonFiniteResult { satellite } => serde_json::json!({
            "kind": "non_finite_result",
            "fields": {"satellite": satellite.to_string()},
        }),
        other => serde_json::json!({
            "kind": "unknown",
            "fields": {"message": other.to_string()},
        }),
    }
}

fn map_prediction_quality_error(fn_name: &str, err: &PredictionQualityError) -> SidereonStatus {
    set_last_error(format!("{fn_name}: {err}"));
    record_engine_error(
        SidereonEngineErrorFamily::PredictionQuality,
        fn_name,
        prediction_quality_error_value(err),
    );
    match err {
        PredictionQualityError::InvalidInput { .. }
        | PredictionQualityError::TimeScaleMismatch { .. } => SidereonStatus::InvalidArgument,
        PredictionQualityError::SourceRefused {
            error: CoreError::Ut1OutsideCoverage(_),
            ..
        } => SidereonStatus::Ut1OutsideCoverage,
        _ => SidereonStatus::Solve,
    }
}

unsafe fn prediction_quality_options_from_c(
    fn_name: &str,
    opts: *const SidereonPredictionQualityOptions,
) -> Result<CorePredictionQualityOptions, SidereonStatus> {
    if opts.is_null() {
        return Ok(CorePredictionQualityOptions::default());
    }
    let opts = &*opts;
    if opts.abi_version != SIDEREON_PREDICTION_QUALITY_OPTIONS_ABI_VERSION {
        set_last_error(format!(
            "{fn_name}: unsupported SidereonPredictionQualityOptions abi_version {}",
            opts.abi_version
        ));
        return Err(SidereonStatus::InvalidArgument);
    }
    let triad = match opts.triad {
        v if v == SidereonTriadVelocity::Inertial as u32 => CoreTriadVelocity::Inertial,
        v if v == SidereonTriadVelocity::EarthFixed as u32 => CoreTriadVelocity::EarthFixed,
        other => {
            set_last_error(format!("{fn_name}: invalid triad velocity {other}"));
            return Err(SidereonStatus::InvalidArgument);
        }
    };
    let clock_datum = match opts.clock_datum {
        v if v == SidereonClockDatum::EpochSystemMedian as u32 => CoreClockDatum::EpochSystemMedian,
        v if v == SidereonClockDatum::Unadjusted as u32 => CoreClockDatum::Unadjusted,
        other => {
            set_last_error(format!("{fn_name}: invalid clock datum {other}"));
            return Err(SidereonStatus::InvalidArgument);
        }
    };
    let sisre_weights = if opts.use_custom_sisre_weights {
        let w = CoreSisreWeights::new(
            opts.sisre_weights.radial,
            opts.sisre_weights.transverse_normal_squared,
        )
        .map_err(|err| {
            set_last_error(format!("{fn_name}: invalid sisre_weights: {err}"));
            SidereonStatus::InvalidArgument
        })?;
        CoreSisreWeightSelection::Fixed(w)
    } else {
        CoreSisreWeightSelection::Montenbruck2018
    };
    let mut core = CorePredictionQualityOptions::default();
    core.triad = triad;
    core.velocity_half_step_s = opts.velocity_half_step_s;
    core.sisre_weights = sisre_weights;
    core.clock_datum = clock_datum;
    if !opts.grid.is_null() {
        core.grid = (*opts.grid).inner.clone();
    }
    core.elevation_mask_deg = opts.elevation_mask_deg;
    core.chip_rate_hz = opts.chip_rate_hz;
    core.carrier_hz = opts.carrier_hz;
    Ok(core)
}

unsafe fn parse_satellite_array(
    fn_name: &str,
    satellites: *const *const c_char,
    count: usize,
) -> Result<Vec<GnssSatelliteId>, SidereonStatus> {
    let ptrs = require_slice(satellites, count, fn_name, "satellites")?;
    let mut out = Vec::with_capacity(count);
    for &p in ptrs {
        out.push(parse_satellite_token(fn_name, p)?);
    }
    Ok(out)
}

// --- Span & ReceiverGrid constructors ---------------------------------------

/// Validate and construct a `SidereonPredictionSpan` (`PredictionSpan::new`).
#[no_mangle]
pub unsafe extern "C" fn sidereon_prediction_span_new(
    start_j2000_s: f64,
    end_j2000_s: f64,
    step_s: f64,
    out: *mut SidereonPredictionSpan,
) -> SidereonStatus {
    const OP: &str = "sidereon_prediction_span_new";
    clear_outputs!([out], []);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_uninit_out(out, OP, "out"));
        match CorePredictionSpan::new(start_j2000_s, end_j2000_s, step_s) {
            Ok(span) => {
                out.write(SidereonPredictionSpan {
                    start_j2000_s: span.start_j2000_s(),
                    end_j2000_s: span.end_j2000_s(),
                    step_s: span.step_s(),
                });
                SidereonStatus::Ok
            }
            Err(err) => map_prediction_quality_error(OP, &err),
        }
    })
}

/// Construct a single-epoch `SidereonPredictionSpan` (`PredictionSpan::instant`).
#[no_mangle]
pub unsafe extern "C" fn sidereon_prediction_span_instant(
    t_j2000_s: f64,
    out: *mut SidereonPredictionSpan,
) -> SidereonStatus {
    const OP: &str = "sidereon_prediction_span_instant";
    clear_outputs!([out], []);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_uninit_out(out, OP, "out"));
        match CorePredictionSpan::instant(t_j2000_s) {
            Ok(span) => {
                out.write(SidereonPredictionSpan {
                    start_j2000_s: span.start_j2000_s(),
                    end_j2000_s: span.end_j2000_s(),
                    step_s: span.step_s(),
                });
                SidereonStatus::Ok
            }
            Err(err) => map_prediction_quality_error(OP, &err),
        }
    })
}

/// Expand a `SidereonPredictionSpan` into its strictly increasing J2000 epoch
/// vector (`PredictionSpan::epochs_j2000_s`). Variable-length output contract.
#[no_mangle]
pub unsafe extern "C" fn sidereon_prediction_span_epochs(
    span: SidereonPredictionSpan,
    out: *mut f64,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_prediction_span_epochs";
    clear_outputs!([out_written, out_required; out => len], []);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let span = match CorePredictionSpan::new(span.start_j2000_s, span.end_j2000_s, span.step_s)
        {
            Ok(s) => s,
            Err(err) => return map_prediction_quality_error(OP, &err),
        };
        let epochs = span.epochs_j2000_s();
        c_try!(copy_prefix_to_c(
            OP,
            "out",
            &epochs,
            out,
            len,
            out_written,
            out_required
        ));
        SidereonStatus::Ok
    })
}

/// Build the default equal-area `SidereonReceiverGrid` (36 latitude bands x 72 longitudes).
/// Release with `sidereon_receiver_grid_free`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_receiver_grid_default(
    out_grid: *mut *mut SidereonReceiverGrid,
) -> SidereonStatus {
    const OP: &str = "sidereon_receiver_grid_default";
    clear_outputs!([out_grid], []);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_grid, OP, "out_grid"));
        *out = ptr::null_mut();
        write_boxed_handle(
            out,
            SidereonReceiverGrid {
                inner: CoreReceiverGrid::default(),
            },
        );
        SidereonStatus::Ok
    })
}

/// Build an equal-area `SidereonReceiverGrid` (`ReceiverGrid::equal_area`).
/// Release with `sidereon_receiver_grid_free`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_receiver_grid_equal_area(
    latitude_bands: usize,
    longitudes: usize,
    out_grid: *mut *mut SidereonReceiverGrid,
) -> SidereonStatus {
    const OP: &str = "sidereon_receiver_grid_equal_area";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_grid, OP, "out_grid"));
        *out = ptr::null_mut();
        match CoreReceiverGrid::equal_area(latitude_bands, longitudes) {
            Ok(inner) => {
                write_boxed_handle(out, SidereonReceiverGrid { inner });
                SidereonStatus::Ok
            }
            Err(err) => map_prediction_quality_error(OP, &err),
        }
    })
}

/// Build a `SidereonReceiverGrid` from `receiver_count` Earth-fixed `[x, y, z]`
/// coordinates in metres (`positions_ecef_m` points to `receiver_count * 3`
/// doubles). Release with `sidereon_receiver_grid_free`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_receiver_grid_from_ecef_m(
    positions_ecef_m: *const f64,
    receiver_count: usize,
    out_grid: *mut *mut SidereonReceiverGrid,
) -> SidereonStatus {
    const OP: &str = "sidereon_receiver_grid_from_ecef_m";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_grid, OP, "out_grid"));
        *out = ptr::null_mut();
        let Some(total_doubles) = receiver_count.checked_mul(3) else {
            set_last_error(format!("{OP}: receiver_count overflow"));
            return SidereonStatus::InvalidArgument;
        };
        let raw = c_try!(require_slice(
            positions_ecef_m,
            total_doubles,
            OP,
            "positions_ecef_m"
        ));
        let iter = raw.as_chunks::<3>().0.iter().copied();
        match CoreReceiverGrid::from_ecef_m(iter) {
            Ok(inner) => {
                write_boxed_handle(out, SidereonReceiverGrid { inner });
                SidereonStatus::Ok
            }
            Err(err) => map_prediction_quality_error(OP, &err),
        }
    })
}

/// Number of receivers in a `SidereonReceiverGrid`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_receiver_grid_receiver_count(
    grid: *const SidereonReceiverGrid,
    out_count: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_receiver_grid_receiver_count";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_count, OP, "out_count"));
        *out = 0;
        let grid = c_try!(require_ref(grid, OP, "grid"));
        *out = grid.inner.receiver_count();
        SidereonStatus::Ok
    })
}

/// Copy receiver ECEF positions as a flat array of `3 * receiver_count` doubles
/// (`[x0, y0, z0, x1, y1, z1, ...]`). Variable-length output contract in doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_receiver_grid_positions_ecef_m(
    grid: *const SidereonReceiverGrid,
    out_xyz_m: *mut f64,
    len_doubles: usize,
    out_written_doubles: *mut usize,
    out_required_doubles: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_receiver_grid_positions_ecef_m";
    clear_outputs!([out_written_doubles, out_required_doubles; out_xyz_m => len_doubles], [grid]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(
            OP,
            out_written_doubles,
            out_required_doubles
        ));
        let grid = c_try!(require_ref(grid, OP, "grid"));
        let mut flat = Vec::with_capacity(grid.inner.receiver_count() * 3);
        for pos in grid.inner.positions_ecef_m() {
            flat.extend_from_slice(&pos);
        }
        c_try!(copy_prefix_to_c(
            OP,
            "out_xyz_m",
            &flat,
            out_xyz_m,
            len_doubles,
            out_written_doubles,
            out_required_doubles,
        ));
        SidereonStatus::Ok
    })
}

/// Release a `SidereonReceiverGrid`. Passing NULL is a no-op.
#[no_mangle]
pub unsafe extern "C" fn sidereon_receiver_grid_free(grid: *mut SidereonReceiverGrid) {
    ffi_boundary("sidereon_receiver_grid_free", (), || {
        free_boxed(grid);
    });
}

/// Initialize `SidereonPredictionQualityOptions` with engine defaults (grid
/// pointer NULL, selecting the default 36x72 equal-area grid).
#[no_mangle]
pub unsafe extern "C" fn sidereon_prediction_quality_options_default(
    out: *mut SidereonPredictionQualityOptions,
) -> SidereonStatus {
    const OP: &str = "sidereon_prediction_quality_options_default";
    clear_outputs!([out], []);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_uninit_out(out, OP, "out"));
        let d = CorePredictionQualityOptions::default();
        out.write(SidereonPredictionQualityOptions {
            abi_version: SIDEREON_PREDICTION_QUALITY_OPTIONS_ABI_VERSION,
            triad: match d.triad {
                CoreTriadVelocity::Inertial => SidereonTriadVelocity::Inertial as u32,
                CoreTriadVelocity::EarthFixed => SidereonTriadVelocity::EarthFixed as u32,
            },
            velocity_half_step_s: d.velocity_half_step_s,
            use_custom_sisre_weights: false,
            sisre_weights: SidereonSisreWeights::default(),
            clock_datum: match d.clock_datum {
                CoreClockDatum::EpochSystemMedian => SidereonClockDatum::EpochSystemMedian as u32,
                CoreClockDatum::Unadjusted => SidereonClockDatum::Unadjusted as u32,
            },
            grid: ptr::null(),
            elevation_mask_deg: d.elevation_mask_deg,
            chip_rate_hz: d.chip_rate_hz,
            carrier_hz: d.carrier_hz,
        });
        SidereonStatus::Ok
    })
}

// --- Assess & Continuity entry points ---------------------------------------

/// Assess a predicted ephemeris against a truth ephemeris over `span` for
/// `satellites` (`sidereon::prediction_quality::assess_prediction`).
/// Pass NULL for `options` to use defaults.
/// Release with `sidereon_prediction_quality_report_free`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_prediction_quality_assess(
    predicted: *const SidereonEphemerisSourceRef,
    truth: *const SidereonEphemerisSourceRef,
    satellites: *const *const c_char,
    satellite_count: usize,
    span: SidereonPredictionSpan,
    options: *const SidereonPredictionQualityOptions,
    out_report: *mut *mut SidereonPredictionQualityReport,
) -> SidereonStatus {
    const OP: &str = "sidereon_prediction_quality_assess";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_report, OP, "out_report"));
        *out = ptr::null_mut();
        let sats = c_try!(parse_satellite_array(OP, satellites, satellite_count));
        let core_span =
            match CorePredictionSpan::new(span.start_j2000_s, span.end_j2000_s, span.step_s) {
                Ok(s) => s,
                Err(err) => return map_prediction_quality_error(OP, &err),
            };
        let core_opts = c_try!(prediction_quality_options_from_c(OP, options));
        let outer = with_ephemeris_source(OP, predicted, |pred_src| {
            with_ephemeris_source(OP, truth, |truth_src| {
                core_assess_prediction(pred_src, truth_src, &sats, &core_span, &core_opts)
            })
        });
        let inner = match outer {
            Ok(Ok(Ok(report))) => report,
            Ok(Ok(Err(err))) => return map_prediction_quality_error(OP, &err),
            Ok(Err(status)) | Err(status) => return status,
        };
        write_boxed_handle(out, SidereonPredictionQualityReport { inner });
        SidereonStatus::Ok
    })
}

/// Measure continuity between two predictions over `span` for `satellites`
/// (`sidereon::prediction_quality::prediction_continuity`).
/// Pass NULL for `options` to use defaults. The report has no SISRE: SISRE weights
/// other than the default are refused.
/// Release with `sidereon_prediction_continuity_report_free`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_prediction_quality_continuity(
    earlier: *const SidereonEphemerisSourceRef,
    later: *const SidereonEphemerisSourceRef,
    satellites: *const *const c_char,
    satellite_count: usize,
    span: SidereonPredictionSpan,
    options: *const SidereonPredictionQualityOptions,
    out_report: *mut *mut SidereonPredictionContinuityReport,
) -> SidereonStatus {
    const OP: &str = "sidereon_prediction_quality_continuity";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_report, OP, "out_report"));
        *out = ptr::null_mut();
        let sats = c_try!(parse_satellite_array(OP, satellites, satellite_count));
        let core_span =
            match CorePredictionSpan::new(span.start_j2000_s, span.end_j2000_s, span.step_s) {
                Ok(s) => s,
                Err(err) => return map_prediction_quality_error(OP, &err),
            };
        let core_opts = c_try!(prediction_quality_options_from_c(OP, options));
        let outer = with_ephemeris_source(OP, earlier, |earlier_src| {
            with_ephemeris_source(OP, later, |later_src| {
                core_prediction_continuity(earlier_src, later_src, &sats, &core_span, &core_opts)
            })
        });
        let inner = match outer {
            Ok(Ok(Ok(report))) => report,
            Ok(Ok(Err(err))) => return map_prediction_quality_error(OP, &err),
            Ok(Err(status)) | Err(status) => return status,
        };
        write_boxed_handle(out, SidereonPredictionContinuityReport { inner });
        SidereonStatus::Ok
    })
}

// --- Report accessors -------------------------------------------------------

/// Copy evaluated span epochs (seconds since J2000) from a
/// `SidereonPredictionQualityReport`. Variable-length output contract.
#[no_mangle]
pub unsafe extern "C" fn sidereon_prediction_quality_report_epochs(
    report: *const SidereonPredictionQualityReport,
    out: *mut f64,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_prediction_quality_report_epochs";
    clear_outputs!([out_written, out_required; out => len], [report]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let report = c_try!(require_ref(report, OP, "report"));
        c_try!(copy_prefix_to_c(
            OP,
            "out",
            &report.inner.epochs_j2000_s,
            out,
            len,
            out_written,
            out_required,
        ));
        SidereonStatus::Ok
    })
}

/// Number of per-satellite assessments in a `SidereonPredictionQualityReport`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_prediction_quality_report_satellite_count(
    report: *const SidereonPredictionQualityReport,
    out_count: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_prediction_quality_report_satellite_count";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_count, OP, "out_count"));
        *out = 0;
        let report = c_try!(require_ref(report, OP, "report"));
        *out = report.inner.per_satellite.len();
        SidereonStatus::Ok
    })
}

/// Read the summary statistics of satellite `index`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_prediction_quality_report_satellite_summary(
    report: *const SidereonPredictionQualityReport,
    index: usize,
    out_summary: *mut SidereonSatellitePredictionSummary,
) -> SidereonStatus {
    const OP: &str = "sidereon_prediction_quality_report_satellite_summary";
    clear_outputs!([out_summary], [report]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_uninit_out(out_summary, OP, "out_summary"));
        let report = c_try!(require_ref(report, OP, "report"));
        let Some(sat) = report.inner.per_satellite.get(index) else {
            set_last_error(format!("{OP}: index {index} out of range"));
            return SidereonStatus::InvalidArgument;
        };
        out.write(satellite_summary_to_c(sat));
        SidereonStatus::Ok
    })
}

/// Copy per-epoch scored differences for satellite `index`. Variable-length
/// output contract.
#[no_mangle]
pub unsafe extern "C" fn sidereon_prediction_quality_report_satellite_epochs(
    report: *const SidereonPredictionQualityReport,
    index: usize,
    out: *mut SidereonPredictionEpochQuality,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_prediction_quality_report_satellite_epochs";
    clear_outputs!([out_written, out_required; out => len], [report]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let report = c_try!(require_ref(report, OP, "report"));
        let Some(sat) = report.inner.per_satellite.get(index) else {
            set_last_error(format!("{OP}: index {index} out of range"));
            return SidereonStatus::InvalidArgument;
        };
        let rows: Vec<SidereonPredictionEpochQuality> =
            sat.epochs.iter().map(epoch_quality_to_c).collect();
        c_try!(copy_prefix_to_c(
            OP,
            "out",
            &rows,
            out,
            len,
            out_written,
            out_required,
        ));
        SidereonStatus::Ok
    })
}

/// Release a `SidereonPredictionQualityReport`. Passing NULL is a no-op.
#[no_mangle]
pub unsafe extern "C" fn sidereon_prediction_quality_report_free(
    report: *mut SidereonPredictionQualityReport,
) {
    ffi_boundary("sidereon_prediction_quality_report_free", (), || {
        free_boxed(report);
    });
}

/// Copy evaluated span epochs from a `SidereonPredictionContinuityReport`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_prediction_continuity_report_epochs(
    report: *const SidereonPredictionContinuityReport,
    out: *mut f64,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_prediction_continuity_report_epochs";
    clear_outputs!([out_written, out_required; out => len], [report]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let report = c_try!(require_ref(report, OP, "report"));
        c_try!(copy_prefix_to_c(
            OP,
            "out",
            &report.inner.epochs_j2000_s,
            out,
            len,
            out_written,
            out_required,
        ));
        SidereonStatus::Ok
    })
}

/// Copy per-satellite continuity rows from a `SidereonPredictionContinuityReport`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_prediction_continuity_report_satellites(
    report: *const SidereonPredictionContinuityReport,
    out: *mut SidereonPredictionContinuity,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_prediction_continuity_report_satellites";
    clear_outputs!([out_written, out_required; out => len], [report]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let report = c_try!(require_ref(report, OP, "report"));
        let rows: Vec<SidereonPredictionContinuity> = report
            .inner
            .per_satellite
            .iter()
            .map(continuity_to_c)
            .collect();
        c_try!(copy_prefix_to_c(
            OP,
            "out",
            &rows,
            out,
            len,
            out_written,
            out_required,
        ));
        SidereonStatus::Ok
    })
}

/// Release a `SidereonPredictionContinuityReport`. Passing NULL is a no-op.
#[no_mangle]
pub unsafe extern "C" fn sidereon_prediction_continuity_report_free(
    report: *mut SidereonPredictionContinuityReport,
) {
    ffi_boundary("sidereon_prediction_continuity_report_free", (), || {
        free_boxed(report);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ephemeris_source::{
        sidereon_ephemeris_source_ref_broadcast, sidereon_ephemeris_source_ref_sp3,
    };
    use std::mem::MaybeUninit;
    use std::path::PathBuf;

    #[test]
    fn assess_and_continuity_match_engine_bit_exact_on_public_sp3_and_nav() {
        let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let sp3_bytes =
            std::fs::read(manifest.join("tests/fixtures/sp3/igs21114.sp3")).expect("read SP3");
        let nav_bytes =
            std::fs::read(manifest.join("tests/fixtures/nav/ESBC00DNK_R_20201770000_01D_MN.rnx"))
                .expect("read NAV");

        unsafe {
            let mut sp3: *mut SidereonSp3 = ptr::null_mut();
            let mut nav: *mut SidereonBroadcastEphemeris = ptr::null_mut();
            assert_eq!(
                sidereon_sp3_load(sp3_bytes.as_ptr(), sp3_bytes.len(), &mut sp3),
                SidereonStatus::Ok
            );
            assert_eq!(
                sidereon_broadcast_ephemeris_parse_nav(
                    nav_bytes.as_ptr(),
                    nav_bytes.len(),
                    &mut nav,
                ),
                SidereonStatus::Ok
            );

            let mut sp3_ref = MaybeUninit::<SidereonEphemerisSourceRef>::uninit();
            let mut nav_ref = MaybeUninit::<SidereonEphemerisSourceRef>::uninit();
            assert_eq!(
                sidereon_ephemeris_source_ref_sp3(sp3, sp3_ref.as_mut_ptr()),
                SidereonStatus::Ok
            );
            assert_eq!(
                sidereon_ephemeris_source_ref_broadcast(nav, nav_ref.as_mut_ptr()),
                SidereonStatus::Ok
            );
            let sp3_ref = sp3_ref.assume_init();
            let nav_ref = nav_ref.assume_init();

            let mut grid: *mut SidereonReceiverGrid = ptr::null_mut();
            assert_eq!(
                sidereon_receiver_grid_equal_area(6, 12, &mut grid),
                SidereonStatus::Ok
            );
            let mut grid_count = 0usize;
            assert_eq!(
                sidereon_receiver_grid_receiver_count(grid, &mut grid_count),
                SidereonStatus::Ok
            );
            assert_eq!(grid_count, 72);

            let mut opts = MaybeUninit::<SidereonPredictionQualityOptions>::uninit();
            assert_eq!(
                sidereon_prediction_quality_options_default(opts.as_mut_ptr()),
                SidereonStatus::Ok
            );
            let mut opts = opts.assume_init();
            opts.grid = grid;

            let mut span = MaybeUninit::<SidereonPredictionSpan>::uninit();
            // 2020-06-25 02:00..03:00 GPST, every 15 minutes (5 epochs)
            assert_eq!(
                sidereon_prediction_span_new(
                    646_336_800.0,
                    646_340_400.0,
                    900.0,
                    span.as_mut_ptr(),
                ),
                SidereonStatus::Ok
            );
            let span = span.assume_init();

            let sats_c = [c"G01".as_ptr(), c"G02".as_ptr(), c"G03".as_ptr()];
            let sats_core: Vec<GnssSatelliteId> = ["G01", "G02", "G03"]
                .iter()
                .map(|s| s.parse().unwrap())
                .collect();

            let mut core_opts = CorePredictionQualityOptions::default();
            core_opts.grid = CoreReceiverGrid::equal_area(6, 12).unwrap();
            let core_span = CorePredictionSpan::new(646_336_800.0, 646_340_400.0, 900.0).unwrap();

            // 1. Assess broadcast vs SP3 truth
            let exp_report = core_assess_prediction(
                (*nav).inner.as_ref(),
                &(*sp3).inner,
                &sats_core,
                &core_span,
                &core_opts,
            )
            .expect("core assess");
            let mut c_report: *mut SidereonPredictionQualityReport = ptr::null_mut();
            assert_eq!(
                sidereon_prediction_quality_assess(
                    &nav_ref,
                    &sp3_ref,
                    sats_c.as_ptr(),
                    sats_c.len(),
                    span,
                    &opts,
                    &mut c_report,
                ),
                SidereonStatus::Ok
            );

            let mut sat_count = 0usize;
            assert_eq!(
                sidereon_prediction_quality_report_satellite_count(c_report, &mut sat_count),
                SidereonStatus::Ok
            );
            assert_eq!(sat_count, exp_report.per_satellite.len());

            for (i, exp_sat) in exp_report.per_satellite.iter().enumerate() {
                let mut sum = MaybeUninit::<SidereonSatellitePredictionSummary>::uninit();
                assert_eq!(
                    sidereon_prediction_quality_report_satellite_summary(
                        c_report,
                        i,
                        sum.as_mut_ptr()
                    ),
                    SidereonStatus::Ok
                );
                let sum = sum.assume_init();
                assert_eq!(sum.coverage.scored, exp_sat.coverage.scored);
                assert_eq!(sum.coverage.clocked, exp_sat.coverage.clocked);
                assert_eq!(
                    sum.orbit_3d.rms_m.to_bits(),
                    exp_sat.orbit_3d.unwrap().rms_m.to_bits()
                );
                assert_eq!(
                    sum.sisre.rms_m.to_bits(),
                    exp_sat.sisre.unwrap().rms_m.to_bits()
                );
                assert_eq!(
                    sum.line_of_sight.range_rms_m.to_bits(),
                    exp_sat.line_of_sight.unwrap().range_rms_m.to_bits()
                );
                assert_eq!(
                    sum.line_of_sight.doppler_max_abs_hz.to_bits(),
                    exp_sat.line_of_sight.unwrap().doppler_max_abs_hz.to_bits()
                );
            }

            // 2. Continuity broadcast vs SP3
            let exp_cont = core_prediction_continuity(
                &(*sp3).inner,
                (*nav).inner.as_ref(),
                &sats_core,
                &core_span,
                &core_opts,
            )
            .expect("core continuity");
            let mut c_cont: *mut SidereonPredictionContinuityReport = ptr::null_mut();
            assert_eq!(
                sidereon_prediction_quality_continuity(
                    &sp3_ref,
                    &nav_ref,
                    sats_c.as_ptr(),
                    sats_c.len(),
                    span,
                    &opts,
                    &mut c_cont,
                ),
                SidereonStatus::Ok
            );
            let mut rows = vec![
                MaybeUninit::<SidereonPredictionContinuity>::zeroed().assume_init();
                sats_c.len()
            ];
            let (mut written, mut required) = (0usize, 0usize);
            assert_eq!(
                sidereon_prediction_continuity_report_satellites(
                    c_cont,
                    rows.as_mut_ptr(),
                    rows.len(),
                    &mut written,
                    &mut required,
                ),
                SidereonStatus::Ok
            );
            assert_eq!(written, exp_cont.per_satellite.len());
            for (g, e) in rows.iter().zip(&exp_cont.per_satellite) {
                assert_eq!(g.overlap_epochs, e.overlap_epochs);
                assert_eq!(
                    g.orbit_3d_max_m.to_bits(),
                    e.orbit_3d_max_m.unwrap().to_bits()
                );
                assert_eq!(
                    g.clock_max_abs_m.to_bits(),
                    e.clock_max_abs_m.unwrap().to_bits()
                );
            }

            sidereon_prediction_continuity_report_free(c_cont);
            sidereon_prediction_quality_report_free(c_report);
            sidereon_receiver_grid_free(grid);
            sidereon_broadcast_ephemeris_free(nav);
            sidereon_sp3_free(sp3);
        }
    }
}
