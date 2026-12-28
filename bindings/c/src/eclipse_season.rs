//! C ABI for `sidereon::eclipse_season` (`sidereon_core::astro::events::season`):
//! eclipse seasons, shadow passes, season geometry, GNSS yaw-turn limits and
//! seasons, and serial/parallel constellation season sweeps.

use super::*;
use crate::almanac::SidereonEarthShadowModel;
use crate::engine_error::{
    engine_error_operation_boundary, engine_f64, record_engine_error, SidereonEngineErrorFamily,
};
use crate::gnss_attitude::{
    SidereonAttitudeMode, SidereonAttitudeSample, SidereonGnssAttitudeLaw,
    SidereonOrbitAttitudeTrajectory,
};
use sidereon_core::astro::attitude::gnss::{AttitudeMode, AttitudeSample};
use sidereon_core::astro::events::eclipse::EarthShadowModel;
use sidereon_core::astro::events::season::{
    constellation_seasons_parallel as core_constellation_seasons_parallel,
    constellation_seasons_serial as core_constellation_seasons_serial,
    eclipse_seasons as core_eclipse_seasons, gnss_turn_limits as core_gnss_turn_limits,
    gnss_turn_seasons as core_gnss_turn_seasons, season_geometry as core_season_geometry,
    yaw_rate_beta_limit_rad as core_yaw_rate_beta_limit_rad, BetaLimit as CoreBetaLimit,
    EclipseSeason as CoreEclipseSeason, EclipseSeasonLimit as CoreEclipseSeasonLimit,
    GnssTurnLimits as CoreGnssTurnLimits, GnssTurnSeasons as CoreGnssTurnSeasons,
    SatelliteSeasons as CoreSatelliteSeasons, SeasonError, SeasonGeometry as CoreSeasonGeometry,
    SeasonOptions as CoreSeasonOptions, SeasonSpan as CoreSeasonSpan, ShadowPass as CoreShadowPass,
    TurnLimit as CoreTurnLimit, YawTurnSeason as CoreYawTurnSeason,
};

/// ABI version for `SidereonSeasonOptions`.
pub const SIDEREON_SEASON_OPTIONS_ABI_VERSION: u32 = 1;

/// Which boundary defines an eclipse season (`EclipseSeasonLimit`).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidereonEclipseSeasonLimitKind {
    /// Osculating orbit reaches Earth's penumbra.
    Penumbra = 0,
    /// Osculating orbit reaches Earth's umbra.
    Umbra = 1,
    /// `|beta|` below a caller-supplied angle `limit_beta_rad` in `(0, pi/2]`.
    Beta = 2,
}

/// Controls for eclipse-season and yaw-turn-season searches (`SeasonOptions`).
/// Initialize with `sidereon_season_options_default`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SidereonSeasonOptions {
    /// Must equal `SIDEREON_SEASON_OPTIONS_ABI_VERSION`.
    pub abi_version: u32,
    /// `SidereonEclipseSeasonLimitKind` value.
    pub limit_kind: u32,
    /// Fixed `|beta|` angle in radians, read only when `limit_kind == Beta`.
    pub limit_beta_rad: f64,
    /// Earth shadow figure (`SidereonEarthShadowModel`).
    pub earth_model: u32,
    /// Whether `scan_step_s` overrides the default one-eighth orbital period step.
    pub has_scan_step_s: bool,
    /// Scan step in seconds when `has_scan_step_s` is true.
    pub scan_step_s: f64,
    /// Root-finding time tolerance in seconds (default 1e-3).
    pub time_tolerance_s: f64,
    /// Whether `sidereon_eclipse_seasons` also searches for per-revolution shadow passes.
    pub shadow_passes: bool,
    /// Gravitational parameter for osculating orbit elements, m^3/s^2.
    pub gm_m3_s2: f64,
}

/// Span in which `|beta|` remains below a limit (`SeasonSpan`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SidereonSeasonSpan {
    pub entry_s: f64,
    pub exit_s: f64,
    pub entry_in_window: bool,
    pub exit_in_window: bool,
    pub entry_beta_rad: f64,
    pub exit_beta_rad: f64,
    pub min_abs_beta_rad: f64,
    pub min_abs_beta_epoch_s: f64,
    /// `exit_s - entry_s` in seconds (`SeasonSpan::duration_s`).
    pub duration_s: f64,
}

/// One crossing of Earth's shadow (`ShadowPass`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SidereonShadowPass {
    pub penumbra_entry_s: f64,
    pub penumbra_exit_s: f64,
    pub has_umbra: bool,
    pub umbra_entry_s: f64,
    pub umbra_exit_s: f64,
    pub deepest_s: f64,
    pub beta_rad: f64,
    pub duration_s: f64,
    pub umbra_duration_s: f64,
}

/// Orbit and shadow geometry at one instant (`SeasonGeometry`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SidereonSeasonGeometry {
    pub beta_rad: f64,
    pub penumbra_function_rad: f64,
    pub umbra_function_rad: f64,
    pub penumbra_clearance_rad: f64,
    pub umbra_clearance_rad: f64,
    pub eccentricity: f64,
    pub period_s: f64,
    pub has_noon_rate_rad_s: bool,
    pub noon_rate_rad_s: f64,
    pub has_midnight_rate_rad_s: bool,
    pub midnight_rate_rad_s: f64,
}

/// Tag for `SidereonBetaLimit` (`BetaLimit`).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidereonBetaLimitKind {
    Fixed = 0,
    YawRate = 1,
    Hysteresis = 2,
}

/// Beta limit below which an attitude law leaves nominal yaw steering (`BetaLimit`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SidereonBetaLimit {
    /// `SidereonBetaLimitKind` value.
    pub kind: u32,
    /// Fixed angle limit in radians (`kind == Fixed`).
    pub limit_rad: f64,
    /// Maximum yaw rate in rad/s (`kind == YawRate`).
    pub yaw_rate_rad_s: f64,
    /// Falling `|beta|` switch angle in radians (`kind == Hysteresis`).
    pub enter_rad: f64,
    /// Rising `|beta|` switch angle in radians (`kind == Hysteresis`).
    pub exit_rad: f64,
}

/// One optional departure of an attitude law from nominal yaw steering (`Option<TurnLimit>`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SidereonTurnLimit {
    pub present: bool,
    pub mode: SidereonAttitudeMode,
    pub limit: SidereonBetaLimit,
}

/// Beta limits of a GNSS attitude law (`GnssTurnLimits`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SidereonGnssTurnLimits {
    pub noon: SidereonTurnLimit,
    pub midnight: SidereonTurnLimit,
    pub low_beta: SidereonTurnLimit,
}

/// One yaw-turn season span (`YawTurnSeason`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SidereonYawTurnSeason {
    pub mode: SidereonAttitudeMode,
    pub limit: SidereonBetaLimit,
    pub span: SidereonSeasonSpan,
}

/// Owned eclipse-season list returned by `sidereon_eclipse_seasons`.
/// Release with `sidereon_eclipse_seasons_free`.
pub struct SidereonEclipseSeasons {
    pub(crate) seasons: Vec<CoreEclipseSeason>,
}

/// Owned yaw-turn seasons returned by `sidereon_eclipse_season_gnss_turn_seasons`.
/// Release with `sidereon_gnss_turn_seasons_free`.
pub struct SidereonGnssTurnSeasons {
    pub(crate) turns: CoreGnssTurnSeasons,
}

/// Owned per-satellite constellation season results returned by
/// `sidereon_eclipse_season_constellation_serial` or
/// `sidereon_eclipse_season_constellation_parallel`.
/// Release with `sidereon_constellation_seasons_free`.
pub struct SidereonConstellationSeasons {
    pub(crate) results: Vec<Result<CoreSatelliteSeasons, SeasonError>>,
}

fn attitude_mode_to_c(mode: AttitudeMode) -> SidereonAttitudeMode {
    match mode {
        AttitudeMode::Nominal => SidereonAttitudeMode::Nominal,
        AttitudeMode::NoonTurn => SidereonAttitudeMode::NoonTurn,
        AttitudeMode::MidnightTurn => SidereonAttitudeMode::MidnightTurn,
        AttitudeMode::Shadow => SidereonAttitudeMode::Shadow,
        AttitudeMode::OrbitNormal => SidereonAttitudeMode::OrbitNormal,
        AttitudeMode::ModifiedYawSteering => SidereonAttitudeMode::ModifiedYawSteering,
        _ => SidereonAttitudeMode::Nominal,
    }
}

fn beta_limit_to_c(limit: CoreBetaLimit) -> SidereonBetaLimit {
    match limit {
        CoreBetaLimit::Fixed { limit_rad } => SidereonBetaLimit {
            kind: SidereonBetaLimitKind::Fixed as u32,
            limit_rad,
            yaw_rate_rad_s: 0.0,
            enter_rad: 0.0,
            exit_rad: 0.0,
        },
        CoreBetaLimit::YawRate { yaw_rate_rad_s } => SidereonBetaLimit {
            kind: SidereonBetaLimitKind::YawRate as u32,
            limit_rad: 0.0,
            yaw_rate_rad_s,
            enter_rad: 0.0,
            exit_rad: 0.0,
        },
        CoreBetaLimit::Hysteresis {
            enter_rad,
            exit_rad,
        } => SidereonBetaLimit {
            kind: SidereonBetaLimitKind::Hysteresis as u32,
            limit_rad: 0.0,
            yaw_rate_rad_s: 0.0,
            enter_rad,
            exit_rad,
        },
        _ => SidereonBetaLimit::default(),
    }
}

fn turn_limit_to_c(limit: Option<CoreTurnLimit>) -> SidereonTurnLimit {
    match limit {
        Some(t) => SidereonTurnLimit {
            present: true,
            mode: attitude_mode_to_c(t.mode),
            limit: beta_limit_to_c(t.limit),
        },
        None => SidereonTurnLimit::default(),
    }
}

fn gnss_turn_limits_to_c(limits: CoreGnssTurnLimits) -> SidereonGnssTurnLimits {
    SidereonGnssTurnLimits {
        noon: turn_limit_to_c(limits.noon),
        midnight: turn_limit_to_c(limits.midnight),
        low_beta: turn_limit_to_c(limits.low_beta),
    }
}

fn season_span_to_c(span: &CoreSeasonSpan) -> SidereonSeasonSpan {
    SidereonSeasonSpan {
        entry_s: span.entry_s,
        exit_s: span.exit_s,
        entry_in_window: span.entry_in_window,
        exit_in_window: span.exit_in_window,
        entry_beta_rad: span.entry_beta_rad,
        exit_beta_rad: span.exit_beta_rad,
        min_abs_beta_rad: span.min_abs_beta_rad,
        min_abs_beta_epoch_s: span.min_abs_beta_epoch_s,
        duration_s: span.duration_s(),
    }
}

fn shadow_pass_to_c(pass: &CoreShadowPass) -> SidereonShadowPass {
    SidereonShadowPass {
        penumbra_entry_s: pass.penumbra_entry_s,
        penumbra_exit_s: pass.penumbra_exit_s,
        has_umbra: pass.umbra_entry_s.is_some() && pass.umbra_exit_s.is_some(),
        umbra_entry_s: pass.umbra_entry_s.unwrap_or(0.0),
        umbra_exit_s: pass.umbra_exit_s.unwrap_or(0.0),
        deepest_s: pass.deepest_s,
        beta_rad: pass.beta_rad,
        duration_s: pass.duration_s,
        umbra_duration_s: pass.umbra_duration_s,
    }
}

fn yaw_turn_season_to_c(season: &CoreYawTurnSeason) -> SidereonYawTurnSeason {
    SidereonYawTurnSeason {
        mode: attitude_mode_to_c(season.mode),
        limit: beta_limit_to_c(season.limit),
        span: season_span_to_c(&season.span),
    }
}

fn season_geometry_to_c(geom: &CoreSeasonGeometry) -> SidereonSeasonGeometry {
    SidereonSeasonGeometry {
        beta_rad: geom.beta_rad,
        penumbra_function_rad: geom.penumbra_function_rad,
        umbra_function_rad: geom.umbra_function_rad,
        penumbra_clearance_rad: geom.penumbra_clearance_rad,
        umbra_clearance_rad: geom.umbra_clearance_rad,
        eccentricity: geom.eccentricity,
        period_s: geom.period_s,
        has_noon_rate_rad_s: geom.noon_rate_rad_s.is_some(),
        noon_rate_rad_s: geom.noon_rate_rad_s.unwrap_or(0.0),
        has_midnight_rate_rad_s: geom.midnight_rate_rad_s.is_some(),
        midnight_rate_rad_s: geom.midnight_rate_rad_s.unwrap_or(0.0),
    }
}

fn season_options_to_c(opts: &CoreSeasonOptions) -> SidereonSeasonOptions {
    let (limit_kind, limit_beta_rad) = match opts.limit {
        CoreEclipseSeasonLimit::Penumbra => (SidereonEclipseSeasonLimitKind::Penumbra as u32, 0.0),
        CoreEclipseSeasonLimit::Umbra => (SidereonEclipseSeasonLimitKind::Umbra as u32, 0.0),
        CoreEclipseSeasonLimit::Beta { limit_rad } => {
            (SidereonEclipseSeasonLimitKind::Beta as u32, limit_rad)
        }
        _ => (SidereonEclipseSeasonLimitKind::Penumbra as u32, 0.0),
    };
    let earth_model = match opts.earth {
        EarthShadowModel::Spherical => SidereonEarthShadowModel::Spherical as u32,
        EarthShadowModel::Wgs84Oblate => SidereonEarthShadowModel::Wgs84Oblate as u32,
    };
    SidereonSeasonOptions {
        abi_version: SIDEREON_SEASON_OPTIONS_ABI_VERSION,
        limit_kind,
        limit_beta_rad,
        earth_model,
        has_scan_step_s: opts.scan_step_s.is_some(),
        scan_step_s: opts.scan_step_s.unwrap_or(0.0),
        time_tolerance_s: opts.time_tolerance_s,
        shadow_passes: opts.shadow_passes,
        gm_m3_s2: opts.gm_m3_s2,
    }
}

fn season_options_from_c(
    fn_name: &str,
    opts: &SidereonSeasonOptions,
) -> Result<CoreSeasonOptions, SidereonStatus> {
    if opts.abi_version != SIDEREON_SEASON_OPTIONS_ABI_VERSION {
        set_last_error(format!(
            "{fn_name}: unsupported SidereonSeasonOptions abi_version {}",
            opts.abi_version
        ));
        return Err(SidereonStatus::InvalidArgument);
    }
    let limit = match opts.limit_kind {
        v if v == SidereonEclipseSeasonLimitKind::Penumbra as u32 => {
            CoreEclipseSeasonLimit::Penumbra
        }
        v if v == SidereonEclipseSeasonLimitKind::Umbra as u32 => CoreEclipseSeasonLimit::Umbra,
        v if v == SidereonEclipseSeasonLimitKind::Beta as u32 => CoreEclipseSeasonLimit::Beta {
            limit_rad: opts.limit_beta_rad,
        },
        other => {
            set_last_error(format!(
                "{fn_name}: unknown SidereonEclipseSeasonLimitKind {other}"
            ));
            return Err(SidereonStatus::InvalidArgument);
        }
    };
    let earth = match opts.earth_model {
        v if v == SidereonEarthShadowModel::Spherical as u32 => EarthShadowModel::Spherical,
        v if v == SidereonEarthShadowModel::Wgs84Oblate as u32 => EarthShadowModel::Wgs84Oblate,
        other => {
            set_last_error(format!(
                "{fn_name}: unknown SidereonEarthShadowModel {other}"
            ));
            return Err(SidereonStatus::InvalidArgument);
        }
    };
    let mut core = CoreSeasonOptions::default()
        .with_limit(limit)
        .with_earth(earth)
        .with_time_tolerance_s(opts.time_tolerance_s)
        .with_shadow_passes(opts.shadow_passes)
        .with_gm_m3_s2(opts.gm_m3_s2);
    if opts.has_scan_step_s {
        core = core.with_scan_step_s(opts.scan_step_s);
    }
    Ok(core)
}

fn season_error_value(err: &SeasonError) -> serde_json::Value {
    use SeasonError as E;
    match err {
        E::InvalidInput { field, reason } => serde_json::json!({
            "kind": "invalid_input",
            "fields": {"field": field, "reason": reason},
        }),
        E::TrajectoryUnavailable { t_s } => serde_json::json!({
            "kind": "trajectory_unavailable",
            "fields": {"t_s": engine_f64(*t_s)},
        }),
        E::DegenerateGeometry { t_s, reason } => serde_json::json!({
            "kind": "degenerate_geometry",
            "fields": {"t_s": t_s.map(engine_f64), "reason": reason},
        }),
        E::OpenOrbit { t_s, eccentricity } => serde_json::json!({
            "kind": "open_orbit",
            "fields": {
                "t_s": t_s.map(engine_f64),
                "eccentricity": engine_f64(*eccentricity),
            },
        }),
        E::Shadow { t_s, source } => serde_json::json!({
            "kind": "shadow",
            "fields": {"t_s": t_s.map(engine_f64), "message": source.to_string()},
        }),
        E::Law(law) => serde_json::json!({
            "kind": "law",
            "fields": {"message": law.to_string()},
        }),
        E::Finder(finder) => serde_json::json!({
            "kind": "finder",
            "fields": {"message": finder.to_string()},
        }),
        other => serde_json::json!({
            "kind": "unknown",
            "fields": {"message": other.to_string()},
        }),
    }
}

fn map_season_error(fn_name: &str, err: &SeasonError) -> SidereonStatus {
    set_last_error(format!("{fn_name}: {err}"));
    record_engine_error(
        SidereonEngineErrorFamily::EclipseSeason,
        fn_name,
        season_error_value(err),
    );
    match err {
        SeasonError::InvalidInput { .. } | SeasonError::Law(_) => SidereonStatus::InvalidArgument,
        _ => SidereonStatus::Solve,
    }
}

/// Initialize `SidereonSeasonOptions` with engine defaults (`SeasonOptions::default()`).
#[no_mangle]
pub unsafe extern "C" fn sidereon_season_options_default(
    out: *mut SidereonSeasonOptions,
) -> SidereonStatus {
    const OP: &str = "sidereon_season_options_default";
    clear_outputs!([out], []);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_uninit_out(out, OP, "out"));
        out.write(season_options_to_c(&CoreSeasonOptions::default()));
        SidereonStatus::Ok
    })
}

/// Compute the rate-limited turn beta limit `atan(orbital_rate / yaw_rate)` in
/// radians (`eclipse_season::yaw_rate_beta_limit_rad`).
#[no_mangle]
pub unsafe extern "C" fn sidereon_eclipse_season_yaw_rate_beta_limit_rad(
    orbital_rate_rad_s: f64,
    yaw_rate_rad_s: f64,
    out_limit_rad: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_eclipse_season_yaw_rate_beta_limit_rad";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_limit_rad, OP, "out_limit_rad"));
        *out = 0.0;
        match core_yaw_rate_beta_limit_rad(orbital_rate_rad_s, yaw_rate_rad_s) {
            Ok(v) => {
                *out = v;
                SidereonStatus::Ok
            }
            Err(err) => map_season_error(OP, &err),
        }
    })
}

/// Query the beta limits at which `law` leaves nominal yaw steering
/// (`eclipse_season::gnss_turn_limits`).
#[no_mangle]
pub unsafe extern "C" fn sidereon_eclipse_season_gnss_turn_limits(
    law: *const SidereonGnssAttitudeLaw,
    out_limits: *mut SidereonGnssTurnLimits,
) -> SidereonStatus {
    const OP: &str = "sidereon_eclipse_season_gnss_turn_limits";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_limits, OP, "out_limits"));
        *out = SidereonGnssTurnLimits::default();
        let law = c_try!(require_ref(law, OP, "law"));
        match core_gnss_turn_limits(&law.inner) {
            Ok(limits) => {
                *out = gnss_turn_limits_to_c(limits);
                SidereonStatus::Ok
            }
            Err(err) => map_season_error(OP, &err),
        }
    })
}

/// Evaluate orbit and shadow geometry at one attitude sample
/// (`eclipse_season::season_geometry`). Pass NULL for `options` to use defaults.
/// One sample has no window to search: `limit`, `scan_step_s`, `time_tolerance_s`
/// and `shadow_passes` other than those of `sidereon_season_options_default` are
/// refused.
#[no_mangle]
pub unsafe extern "C" fn sidereon_eclipse_season_geometry(
    sample: *const SidereonAttitudeSample,
    options: *const SidereonSeasonOptions,
    out_geometry: *mut SidereonSeasonGeometry,
) -> SidereonStatus {
    const OP: &str = "sidereon_eclipse_season_geometry";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_geometry, OP, "out_geometry"));
        *out = SidereonSeasonGeometry::default();
        let sample = c_try!(require_ref(sample, OP, "sample"));
        let core_opts = if options.is_null() {
            CoreSeasonOptions::default()
        } else {
            c_try!(season_options_from_c(OP, &*options))
        };
        let core_sample = AttitudeSample {
            position_m: sample.position_m,
            velocity_m_s: sample.velocity_m_s,
            sun_position_m: sample.sun_position_m,
        };
        match core_season_geometry(&core_sample, &core_opts) {
            Ok(geom) => {
                *out = season_geometry_to_c(&geom);
                SidereonStatus::Ok
            }
            Err(err) => map_season_error(OP, &err),
        }
    })
}

/// Find eclipse seasons (and optional shadow passes) of `trajectory` over
/// `[start_s, end_s]` (`eclipse_season::eclipse_seasons`). Equal ends give the
/// season under way at that instant. Pass NULL for `options` to use defaults. Release with `sidereon_eclipse_seasons_free`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_eclipse_seasons(
    trajectory: *const SidereonOrbitAttitudeTrajectory,
    start_s: f64,
    end_s: f64,
    options: *const SidereonSeasonOptions,
    out_seasons: *mut *mut SidereonEclipseSeasons,
) -> SidereonStatus {
    const OP: &str = "sidereon_eclipse_seasons";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_seasons, OP, "out_seasons"));
        *out = ptr::null_mut();
        let trajectory = c_try!(require_ref(trajectory, OP, "trajectory"));
        let core_opts = if options.is_null() {
            CoreSeasonOptions::default()
        } else {
            c_try!(season_options_from_c(OP, &*options))
        };
        let default_orientation = TdbEarthOrientationProvider::new();
        let core_traj = trajectory.core(&default_orientation);
        match core_eclipse_seasons(&core_traj, start_s, end_s, &core_opts) {
            Ok(seasons) => {
                write_boxed_handle(out, SidereonEclipseSeasons { seasons });
                SidereonStatus::Ok
            }
            Err(err) => map_season_error(OP, &err),
        }
    })
}

/// Number of eclipse seasons in a `SidereonEclipseSeasons` handle.
#[no_mangle]
pub unsafe extern "C" fn sidereon_eclipse_seasons_count(
    seasons: *const SidereonEclipseSeasons,
    out_count: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_eclipse_seasons_count";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_count, OP, "out_count"));
        *out = 0;
        let seasons = c_try!(require_ref(seasons, OP, "seasons"));
        *out = seasons.seasons.len();
        SidereonStatus::Ok
    })
}

/// Read the `SidereonSeasonSpan` of eclipse season `index`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_eclipse_seasons_span(
    seasons: *const SidereonEclipseSeasons,
    index: usize,
    out_span: *mut SidereonSeasonSpan,
) -> SidereonStatus {
    const OP: &str = "sidereon_eclipse_seasons_span";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_span, OP, "out_span"));
        *out = SidereonSeasonSpan::default();
        let seasons = c_try!(require_ref(seasons, OP, "seasons"));
        let Some(season) = seasons.seasons.get(index) else {
            set_last_error(format!("{OP}: index {index} out of range"));
            return SidereonStatus::InvalidArgument;
        };
        *out = season_span_to_c(&season.span);
        SidereonStatus::Ok
    })
}

/// Copy shadow passes of eclipse season `index`. Variable-length output contract.
#[no_mangle]
pub unsafe extern "C" fn sidereon_eclipse_seasons_passes(
    seasons: *const SidereonEclipseSeasons,
    index: usize,
    out: *mut SidereonShadowPass,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_eclipse_seasons_passes";
    clear_outputs!([out_written, out_required; out => len], [seasons]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let seasons = c_try!(require_ref(seasons, OP, "seasons"));
        let Some(season) = seasons.seasons.get(index) else {
            set_last_error(format!("{OP}: index {index} out of range"));
            return SidereonStatus::InvalidArgument;
        };
        let rows: Vec<SidereonShadowPass> = season.passes.iter().map(shadow_pass_to_c).collect();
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

/// Read the longest shadow pass of eclipse season `index` (`EclipseSeason::longest_pass`).
#[no_mangle]
pub unsafe extern "C" fn sidereon_eclipse_seasons_longest_pass(
    seasons: *const SidereonEclipseSeasons,
    index: usize,
    out_present: *mut bool,
    out_pass: *mut SidereonShadowPass,
) -> SidereonStatus {
    const OP: &str = "sidereon_eclipse_seasons_longest_pass";
    clear_outputs!([out_present, out_pass], [seasons]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out_present = c_try!(require_out(out_present, OP, "out_present"));
        let out_pass = c_try!(require_out(out_pass, OP, "out_pass"));
        *out_present = false;
        *out_pass = SidereonShadowPass::default();
        let seasons = c_try!(require_ref(seasons, OP, "seasons"));
        let Some(season) = seasons.seasons.get(index) else {
            set_last_error(format!("{OP}: index {index} out of range"));
            return SidereonStatus::InvalidArgument;
        };
        if let Some(pass) = season.longest_pass() {
            *out_present = true;
            *out_pass = shadow_pass_to_c(pass);
        }
        SidereonStatus::Ok
    })
}

/// Release a `SidereonEclipseSeasons` handle. Passing NULL is a no-op.
#[no_mangle]
pub unsafe extern "C" fn sidereon_eclipse_seasons_free(seasons: *mut SidereonEclipseSeasons) {
    ffi_boundary("sidereon_eclipse_seasons_free", (), || {
        free_boxed(seasons);
    });
}

/// Find yaw-turn seasons of a GNSS satellite under `law` over `[start_s, end_s]`
/// (`eclipse_season::gnss_turn_seasons`). Pass NULL for `options` to use
/// defaults. `limit`, `earth` and `shadow_passes` belong to eclipse seasons: values
/// other than those of `sidereon_season_options_default` are refused.
/// Release with `sidereon_gnss_turn_seasons_free`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_eclipse_season_gnss_turn_seasons(
    law: *const SidereonGnssAttitudeLaw,
    trajectory: *const SidereonOrbitAttitudeTrajectory,
    start_s: f64,
    end_s: f64,
    options: *const SidereonSeasonOptions,
    out_turns: *mut *mut SidereonGnssTurnSeasons,
) -> SidereonStatus {
    const OP: &str = "sidereon_eclipse_season_gnss_turn_seasons";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_turns, OP, "out_turns"));
        *out = ptr::null_mut();
        let law = c_try!(require_ref(law, OP, "law"));
        let trajectory = c_try!(require_ref(trajectory, OP, "trajectory"));
        let core_opts = if options.is_null() {
            CoreSeasonOptions::default()
        } else {
            c_try!(season_options_from_c(OP, &*options))
        };
        let default_orientation = TdbEarthOrientationProvider::new();
        let core_traj = trajectory.core(&default_orientation);
        match core_gnss_turn_seasons(&law.inner, &core_traj, start_s, end_s, &core_opts) {
            Ok(turns) => {
                write_boxed_handle(out, SidereonGnssTurnSeasons { turns });
                SidereonStatus::Ok
            }
            Err(err) => map_season_error(OP, &err),
        }
    })
}

unsafe fn copy_turn_list(
    op: &str,
    turns: *const SidereonGnssTurnSeasons,
    select: impl FnOnce(&CoreGnssTurnSeasons) -> &[CoreYawTurnSeason],
    out: *mut SidereonYawTurnSeason,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    ffi_boundary(op, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(op, out_written, out_required));
        let turns = c_try!(require_ref(turns, op, "turns"));
        let rows: Vec<SidereonYawTurnSeason> = select(&turns.turns)
            .iter()
            .map(yaw_turn_season_to_c)
            .collect();
        c_try!(copy_prefix_to_c(
            op,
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

/// Copy noon yaw-turn seasons (`GnssTurnSeasons::noon`).
#[no_mangle]
pub unsafe extern "C" fn sidereon_gnss_turn_seasons_noon(
    turns: *const SidereonGnssTurnSeasons,
    out: *mut SidereonYawTurnSeason,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [turns]);
    copy_turn_list(
        "sidereon_gnss_turn_seasons_noon",
        turns,
        |t| &t.noon,
        out,
        len,
        out_written,
        out_required,
    )
}

/// Copy midnight/shadow yaw-turn seasons (`GnssTurnSeasons::midnight`).
#[no_mangle]
pub unsafe extern "C" fn sidereon_gnss_turn_seasons_midnight(
    turns: *const SidereonGnssTurnSeasons,
    out: *mut SidereonYawTurnSeason,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [turns]);
    copy_turn_list(
        "sidereon_gnss_turn_seasons_midnight",
        turns,
        |t| &t.midnight,
        out,
        len,
        out_written,
        out_required,
    )
}

/// Copy low-beta yaw-turn seasons (`GnssTurnSeasons::low_beta`).
#[no_mangle]
pub unsafe extern "C" fn sidereon_gnss_turn_seasons_low_beta(
    turns: *const SidereonGnssTurnSeasons,
    out: *mut SidereonYawTurnSeason,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [turns]);
    copy_turn_list(
        "sidereon_gnss_turn_seasons_low_beta",
        turns,
        |t| &t.low_beta,
        out,
        len,
        out_written,
        out_required,
    )
}

/// Release a `SidereonGnssTurnSeasons` handle. Passing NULL is a no-op.
#[no_mangle]
pub unsafe extern "C" fn sidereon_gnss_turn_seasons_free(turns: *mut SidereonGnssTurnSeasons) {
    ffi_boundary("sidereon_gnss_turn_seasons_free", (), || {
        free_boxed(turns);
    });
}

#[allow(clippy::too_many_arguments)]
unsafe fn run_constellation_seasons(
    op: &str,
    parallel: bool,
    laws: *const *const SidereonGnssAttitudeLaw,
    trajectories: *const *const SidereonOrbitAttitudeTrajectory,
    count: usize,
    start_s: f64,
    end_s: f64,
    options: *const SidereonSeasonOptions,
    out_results: *mut *mut SidereonConstellationSeasons,
) -> SidereonStatus {
    engine_error_operation_boundary(op, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_results, op, "out_results"));
        *out = ptr::null_mut();
        let core_opts = if options.is_null() {
            CoreSeasonOptions::default()
        } else {
            c_try!(season_options_from_c(op, &*options))
        };
        let traj_ptrs = c_try!(require_slice(trajectories, count, op, "trajectories"));
        let mut traj_refs = Vec::with_capacity(count);
        for (i, &p) in traj_ptrs.iter().enumerate() {
            traj_refs.push(c_try!(require_ref(p, op, &format!("trajectories[{i}]"))));
        }
        let mut core_laws = Vec::with_capacity(count);
        if laws.is_null() {
            core_laws.resize(count, None);
        } else {
            let law_ptrs = c_try!(require_slice(laws, count, op, "laws"));
            for &p in law_ptrs {
                if p.is_null() {
                    core_laws.push(None);
                } else {
                    core_laws.push(Some((*p).inner));
                }
            }
        }
        // It concerns every satellite, and there may be none.
        if end_s < start_s {
            return map_season_error(
                op,
                &SeasonError::InvalidInput {
                    field: "end_s",
                    reason: "before start_s",
                },
            );
        }
        let default_orientation = TdbEarthOrientationProvider::new();
        let results = if parallel {
            core_constellation_seasons_parallel(
                &core_laws,
                |idx| traj_refs[idx].core(&default_orientation),
                start_s,
                end_s,
                &core_opts,
            )
        } else {
            core_constellation_seasons_serial(
                &core_laws,
                |idx| traj_refs[idx].core(&default_orientation),
                start_s,
                end_s,
                &core_opts,
            )
        };
        write_boxed_handle(out, SidereonConstellationSeasons { results });
        SidereonStatus::Ok
    })
}

/// Compute eclipse and yaw-turn seasons for a constellation serially
/// (`eclipse_season::constellation_seasons_serial`).
/// `laws` may be NULL (no attitude laws) or a `count`-element array whose
/// elements may individually be NULL. `trajectories` is a `count`-element array
/// of live `SidereonOrbitAttitudeTrajectory*` pointers.
/// A window that ends before it starts returns an error for the whole call and a
/// NULL handle, also with a `count` of 0. An error that the search of one satellite
/// meets is in the result of that satellite.
/// Release with `sidereon_constellation_seasons_free`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_eclipse_season_constellation_serial(
    laws: *const *const SidereonGnssAttitudeLaw,
    trajectories: *const *const SidereonOrbitAttitudeTrajectory,
    count: usize,
    start_s: f64,
    end_s: f64,
    options: *const SidereonSeasonOptions,
    out_results: *mut *mut SidereonConstellationSeasons,
) -> SidereonStatus {
    clear_outputs!(
        [out_results],
        [laws => count, trajectories => count, options],
        [crate::pointee_ranges(laws, count), crate::pointee_ranges(trajectories, count)]
    );
    run_constellation_seasons(
        "sidereon_eclipse_season_constellation_serial",
        false,
        laws,
        trajectories,
        count,
        start_s,
        end_s,
        options,
        out_results,
    )
}

/// Compute eclipse and yaw-turn seasons for a constellation in parallel
/// (`eclipse_season::constellation_seasons_parallel`).
/// Arguments and refusals are those of
/// `sidereon_eclipse_season_constellation_serial`.
/// Release with `sidereon_constellation_seasons_free`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_eclipse_season_constellation_parallel(
    laws: *const *const SidereonGnssAttitudeLaw,
    trajectories: *const *const SidereonOrbitAttitudeTrajectory,
    count: usize,
    start_s: f64,
    end_s: f64,
    options: *const SidereonSeasonOptions,
    out_results: *mut *mut SidereonConstellationSeasons,
) -> SidereonStatus {
    clear_outputs!(
        [out_results],
        [laws => count, trajectories => count, options],
        [crate::pointee_ranges(laws, count), crate::pointee_ranges(trajectories, count)]
    );
    run_constellation_seasons(
        "sidereon_eclipse_season_constellation_parallel",
        true,
        laws,
        trajectories,
        count,
        start_s,
        end_s,
        options,
        out_results,
    )
}

/// Number of satellite entries in a `SidereonConstellationSeasons` result.
#[no_mangle]
pub unsafe extern "C" fn sidereon_constellation_seasons_count(
    results: *const SidereonConstellationSeasons,
    out_count: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_constellation_seasons_count";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_count, OP, "out_count"));
        *out = 0;
        let results = c_try!(require_ref(results, OP, "results"));
        *out = results.results.len();
        SidereonStatus::Ok
    })
}

/// Check whether satellite `index` succeeded. If it failed, `*out_ok` is set to
/// false and the satellite's `SeasonError` message is copied into `out_error`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_constellation_seasons_item_status(
    results: *const SidereonConstellationSeasons,
    index: usize,
    out_ok: *mut bool,
    out_error: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_constellation_seasons_item_status";
    clear_outputs!([out_ok, out_written, out_required; out_error => len], [results]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out_ok = c_try!(require_out(out_ok, OP, "out_ok"));
        *out_ok = false;
        c_try!(init_copy_counts(OP, out_written, out_required));
        let results = c_try!(require_ref(results, OP, "results"));
        let Some(entry) = results.results.get(index) else {
            set_last_error(format!("{OP}: index {index} out of range"));
            return SidereonStatus::InvalidArgument;
        };
        match entry {
            Ok(_) => {
                *out_ok = true;
            }
            Err(err) => {
                let msg = err.to_string();
                c_try!(copy_prefix_to_c(
                    OP,
                    "out_error",
                    msg.as_bytes(),
                    out_error,
                    len,
                    out_written,
                    out_required,
                ));
            }
        }
        SidereonStatus::Ok
    })
}

/// Clone the eclipse seasons for satellite `index` as an owned
/// `SidereonEclipseSeasons` handle. Sets `*out_present = false` and
/// `*out_seasons = NULL` if satellite `index` failed.
#[no_mangle]
pub unsafe extern "C" fn sidereon_constellation_seasons_item_eclipse(
    results: *const SidereonConstellationSeasons,
    index: usize,
    out_present: *mut bool,
    out_seasons: *mut *mut SidereonEclipseSeasons,
) -> SidereonStatus {
    const OP: &str = "sidereon_constellation_seasons_item_eclipse";
    clear_outputs!([out_present, out_seasons], [results]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out_present = c_try!(require_out(out_present, OP, "out_present"));
        let out_seasons = c_try!(require_out(out_seasons, OP, "out_seasons"));
        *out_present = false;
        *out_seasons = ptr::null_mut();
        let results = c_try!(require_ref(results, OP, "results"));
        let Some(entry) = results.results.get(index) else {
            set_last_error(format!("{OP}: index {index} out of range"));
            return SidereonStatus::InvalidArgument;
        };
        if let Ok(sat) = entry {
            *out_present = true;
            write_boxed_handle(
                out_seasons,
                SidereonEclipseSeasons {
                    seasons: sat.eclipse.clone(),
                },
            );
        }
        SidereonStatus::Ok
    })
}

/// Clone the yaw-turn seasons for satellite `index` as an owned
/// `SidereonGnssTurnSeasons` handle. Sets `*out_present = false` and
/// `*out_turns = NULL` if satellite `index` failed.
#[no_mangle]
pub unsafe extern "C" fn sidereon_constellation_seasons_item_turns(
    results: *const SidereonConstellationSeasons,
    index: usize,
    out_present: *mut bool,
    out_turns: *mut *mut SidereonGnssTurnSeasons,
) -> SidereonStatus {
    const OP: &str = "sidereon_constellation_seasons_item_turns";
    clear_outputs!([out_present, out_turns], [results]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out_present = c_try!(require_out(out_present, OP, "out_present"));
        let out_turns = c_try!(require_out(out_turns, OP, "out_turns"));
        *out_present = false;
        *out_turns = ptr::null_mut();
        let results = c_try!(require_ref(results, OP, "results"));
        let Some(entry) = results.results.get(index) else {
            set_last_error(format!("{OP}: index {index} out of range"));
            return SidereonStatus::InvalidArgument;
        };
        if let Ok(sat) = entry {
            *out_present = true;
            write_boxed_handle(
                out_turns,
                SidereonGnssTurnSeasons {
                    turns: sat.turns.clone(),
                },
            );
        }
        SidereonStatus::Ok
    })
}

/// Release a `SidereonConstellationSeasons` handle. Passing NULL is a no-op.
#[no_mangle]
pub unsafe extern "C" fn sidereon_constellation_seasons_free(
    results: *mut SidereonConstellationSeasons,
) {
    ffi_boundary("sidereon_constellation_seasons_free", (), || {
        free_boxed(results);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analytic::{
        sidereon_eckstein_hechler_propagator_free,
        sidereon_eckstein_hechler_propagator_from_mean_elements, SidereonCircularElements,
        SidereonEcksteinHechlerPropagator, SidereonZonalHarmonics,
    };
    use crate::gnss_attitude::{
        sidereon_gnss_attitude_law_for_block, sidereon_gnss_attitude_law_free,
        sidereon_orbit_attitude_trajectory_free,
        sidereon_orbit_attitude_trajectory_from_eckstein_hechler, SidereonGnssBlock,
    };
    use std::mem::MaybeUninit;

    #[test]
    fn eclipse_seasons_turns_geometry_and_constellation_match_engine_bit_exact() {
        let start = 25.0 * 365.25 * 86_400.0;
        let end = start + 200.0 * 86_400.0;
        let harmonics = sidereon_core::astro::propagator::analytic::ZonalHarmonics::earth();
        let c_harmonics = SidereonZonalHarmonics {
            mu_km3_s2: harmonics.mu_km3_s2,
            re_km: harmonics.re_km,
            c20: harmonics.c20,
            c30: harmonics.c30,
            c40: harmonics.c40,
            c50: harmonics.c50,
            c60: harmonics.c60,
        };

        unsafe {
            let mut prop1: *mut SidereonEcksteinHechlerPropagator = ptr::null_mut();
            let mut prop2: *mut SidereonEcksteinHechlerPropagator = ptr::null_mut();
            let el1 = SidereonCircularElements {
                a_km: 26_560.0,
                ex: 0.0,
                ey: 0.0,
                i_rad: 55.0_f64.to_radians(),
                raan_rad: 0.0,
                mean_latitude_argument_rad: 0.0,
            };
            let mut el2 = el1;
            el2.raan_rad = 60.0_f64.to_radians();
            assert_eq!(
                sidereon_eckstein_hechler_propagator_from_mean_elements(
                    start,
                    el1,
                    c_harmonics,
                    &mut prop1
                ),
                SidereonStatus::Ok
            );
            assert_eq!(
                sidereon_eckstein_hechler_propagator_from_mean_elements(
                    start,
                    el2,
                    c_harmonics,
                    &mut prop2
                ),
                SidereonStatus::Ok
            );

            let mut traj1: *mut SidereonOrbitAttitudeTrajectory = ptr::null_mut();
            let mut traj2: *mut SidereonOrbitAttitudeTrajectory = ptr::null_mut();
            assert_eq!(
                sidereon_orbit_attitude_trajectory_from_eckstein_hechler(prop1, &mut traj1),
                SidereonStatus::Ok
            );
            assert_eq!(
                sidereon_orbit_attitude_trajectory_from_eckstein_hechler(prop2, &mut traj2),
                SidereonStatus::Ok
            );

            let mut law1: *mut SidereonGnssAttitudeLaw = ptr::null_mut();
            let mut law2: *mut SidereonGnssAttitudeLaw = ptr::null_mut();
            assert_eq!(
                sidereon_gnss_attitude_law_for_block(
                    SidereonGnssBlock::GpsIIF as u32,
                    0,
                    &mut law1
                ),
                SidereonStatus::Ok
            );
            assert_eq!(
                sidereon_gnss_attitude_law_for_block(
                    SidereonGnssBlock::GpsIII as u32,
                    0,
                    &mut law2
                ),
                SidereonStatus::Ok
            );

            // 1. yaw_rate_beta_limit_rad + gnss_turn_limits
            let mut limit_rad = 0.0;
            assert_eq!(
                sidereon_eclipse_season_yaw_rate_beta_limit_rad(
                    0.00836_f64.to_radians(),
                    0.11_f64.to_radians(),
                    &mut limit_rad
                ),
                SidereonStatus::Ok
            );
            assert_eq!(
                limit_rad.to_bits(),
                core_yaw_rate_beta_limit_rad(0.00836_f64.to_radians(), 0.11_f64.to_radians())
                    .unwrap()
                    .to_bits()
            );

            let mut limits = SidereonGnssTurnLimits::default();
            assert_eq!(
                sidereon_eclipse_season_gnss_turn_limits(law1, &mut limits),
                SidereonStatus::Ok
            );
            assert!(limits.noon.present);
            assert!(limits.midnight.present);
            assert!(!limits.low_beta.present);

            // 2. season_geometry on trajectory sample
            let default_ori = TdbEarthOrientationProvider::new();
            let core_traj1 = (*traj1).core(&default_ori);
            let sample_core = sidereon_core::astro::attitude::gnss::AttitudeTrajectory::sample(
                &core_traj1,
                start,
            )
            .expect("sample");
            let c_sample = SidereonAttitudeSample {
                position_m: sample_core.position_m,
                velocity_m_s: sample_core.velocity_m_s,
                sun_position_m: sample_core.sun_position_m,
            };
            let exp_geom =
                core_season_geometry(&sample_core, &CoreSeasonOptions::default()).expect("geom");
            let mut got_geom = SidereonSeasonGeometry::default();
            assert_eq!(
                sidereon_eclipse_season_geometry(&c_sample, ptr::null(), &mut got_geom),
                SidereonStatus::Ok
            );
            assert_eq!(got_geom.beta_rad.to_bits(), exp_geom.beta_rad.to_bits());
            assert_eq!(
                got_geom.penumbra_clearance_rad.to_bits(),
                exp_geom.penumbra_clearance_rad.to_bits()
            );
            assert_eq!(got_geom.period_s.to_bits(), exp_geom.period_s.to_bits());

            // 3. eclipse_seasons with shadow passes
            let mut opts = MaybeUninit::<SidereonSeasonOptions>::uninit();
            assert_eq!(
                sidereon_season_options_default(opts.as_mut_ptr()),
                SidereonStatus::Ok
            );
            let mut opts = opts.assume_init();
            let mut c_seasons: *mut SidereonEclipseSeasons = ptr::null_mut();
            assert_eq!(
                sidereon_eclipse_seasons(traj1, start, end, &opts, &mut c_seasons),
                SidereonStatus::Ok
            );
            let exp_seasons =
                core_eclipse_seasons(&core_traj1, start, end, &CoreSeasonOptions::default())
                    .expect("core seasons");
            let mut count = 0usize;
            assert_eq!(
                sidereon_eclipse_seasons_count(c_seasons, &mut count),
                SidereonStatus::Ok
            );
            assert_eq!(count, exp_seasons.len());
            assert!(count >= 1);
            let mut span = SidereonSeasonSpan::default();
            assert_eq!(
                sidereon_eclipse_seasons_span(c_seasons, 0, &mut span),
                SidereonStatus::Ok
            );
            assert_eq!(
                span.entry_s.to_bits(),
                exp_seasons[0].span.entry_s.to_bits()
            );
            assert_eq!(span.exit_s.to_bits(), exp_seasons[0].span.exit_s.to_bits());
            let mut has_longest = false;
            let mut longest = SidereonShadowPass::default();
            assert_eq!(
                sidereon_eclipse_seasons_longest_pass(c_seasons, 0, &mut has_longest, &mut longest),
                SidereonStatus::Ok
            );
            assert!(has_longest);
            let exp_longest = exp_seasons[0].longest_pass().expect("longest");
            assert_eq!(
                longest.duration_s.to_bits(),
                exp_longest.duration_s.to_bits()
            );
            sidereon_eclipse_seasons_free(c_seasons);

            // 4. gnss_turn_seasons
            opts.shadow_passes = false;
            let mut c_turns: *mut SidereonGnssTurnSeasons = ptr::null_mut();
            assert_eq!(
                sidereon_eclipse_season_gnss_turn_seasons(
                    law1,
                    traj1,
                    start,
                    end,
                    &opts,
                    &mut c_turns
                ),
                SidereonStatus::InvalidArgument
            );
            assert!(c_turns.is_null());
            let (_, payload) = crate::engine_error::snapshot_engine_error_for_test().unwrap();
            assert!(payload.contains("shadow_passes"), "{payload}");
            assert_eq!(
                sidereon_eclipse_season_geometry(&c_sample, &opts, &mut got_geom),
                SidereonStatus::InvalidArgument
            );
            assert_eq!(
                sidereon_eclipse_season_gnss_turn_seasons(
                    law1,
                    traj1,
                    start,
                    end,
                    ptr::null(),
                    &mut c_turns
                ),
                SidereonStatus::Ok
            );
            let exp_turns = core_gnss_turn_seasons(
                &(*law1).inner,
                &core_traj1,
                start,
                end,
                &CoreSeasonOptions::default(),
            )
            .expect("core turns");
            let (mut w, mut req) = (0usize, 0usize);
            assert_eq!(
                sidereon_gnss_turn_seasons_noon(c_turns, ptr::null_mut(), 0, &mut w, &mut req),
                SidereonStatus::Ok
            );
            assert_eq!(req, exp_turns.noon.len());
            sidereon_gnss_turn_seasons_free(c_turns);

            // 5. constellation serial & parallel match bit-for-bit
            let laws_arr = [law1 as *const _, law2 as *const _];
            let trajs_arr = [traj1 as *const _, traj2 as *const _];
            let mut serial_res: *mut SidereonConstellationSeasons = ptr::null_mut();
            let mut par_res: *mut SidereonConstellationSeasons = ptr::null_mut();
            assert_eq!(
                sidereon_eclipse_season_constellation_serial(
                    laws_arr.as_ptr(),
                    trajs_arr.as_ptr(),
                    2,
                    start,
                    end,
                    &opts,
                    &mut serial_res,
                ),
                SidereonStatus::Ok
            );
            assert_eq!(
                sidereon_eclipse_season_constellation_parallel(
                    laws_arr.as_ptr(),
                    trajs_arr.as_ptr(),
                    2,
                    start,
                    end,
                    &opts,
                    &mut par_res,
                ),
                SidereonStatus::Ok
            );
            assert_eq!((*serial_res).results, (*par_res).results);

            let mut item_ok = false;
            assert_eq!(
                sidereon_constellation_seasons_item_status(
                    par_res,
                    0,
                    &mut item_ok,
                    ptr::null_mut(),
                    0,
                    &mut w,
                    &mut req
                ),
                SidereonStatus::Ok
            );
            assert!(item_ok);

            sidereon_constellation_seasons_free(serial_res);
            sidereon_constellation_seasons_free(par_res);
            sidereon_gnss_attitude_law_free(law1);
            sidereon_gnss_attitude_law_free(law2);
            sidereon_orbit_attitude_trajectory_free(traj1);
            sidereon_orbit_attitude_trajectory_free(traj2);
            sidereon_eckstein_hechler_propagator_free(prop1);
            sidereon_eckstein_hechler_propagator_free(prop2);
        }
    }
    #[test]
    fn a_constellation_refuses_a_window_that_ends_before_it_starts() {
        type Search = unsafe extern "C" fn(
            *const *const SidereonGnssAttitudeLaw,
            *const *const SidereonOrbitAttitudeTrajectory,
            usize,
            f64,
            f64,
            *const SidereonSeasonOptions,
            *mut *mut SidereonConstellationSeasons,
        ) -> SidereonStatus;
        let start = 25.0 * 365.25 * 86_400.0;
        let harmonics = sidereon_core::astro::propagator::analytic::ZonalHarmonics::earth();
        unsafe {
            let mut propagator = ptr::null_mut();
            let status = sidereon_eckstein_hechler_propagator_from_mean_elements(
                start,
                SidereonCircularElements {
                    a_km: 26_560.0,
                    ex: 0.0,
                    ey: 0.0,
                    i_rad: 55.0_f64.to_radians(),
                    raan_rad: 0.0,
                    mean_latitude_argument_rad: 0.0,
                },
                SidereonZonalHarmonics {
                    mu_km3_s2: harmonics.mu_km3_s2,
                    re_km: harmonics.re_km,
                    c20: harmonics.c20,
                    c30: harmonics.c30,
                    c40: harmonics.c40,
                    c50: harmonics.c50,
                    c60: harmonics.c60,
                },
                &mut propagator,
            );
            assert_eq!(status, SidereonStatus::Ok);
            let mut trajectory = ptr::null_mut();
            let status = sidereon_orbit_attitude_trajectory_from_eckstein_hechler(
                propagator,
                &mut trajectory,
            );
            assert_eq!(status, SidereonStatus::Ok);
            let one = [trajectory as *const SidereonOrbitAttitudeTrajectory];
            for (name, search) in [
                (
                    "sidereon_eclipse_season_constellation_serial",
                    sidereon_eclipse_season_constellation_serial as Search,
                ),
                (
                    "sidereon_eclipse_season_constellation_parallel",
                    sidereon_eclipse_season_constellation_parallel,
                ),
            ] {
                for trajectories in [&[][..], &one[..]] {
                    let run = |end_s| {
                        let mut results = ptr::null_mut();
                        let status = search(
                            ptr::null(),
                            if trajectories.is_empty() {
                                ptr::null()
                            } else {
                                trajectories.as_ptr()
                            },
                            trajectories.len(),
                            start,
                            end_s,
                            ptr::null(),
                            &mut results,
                        );
                        (status, results)
                    };
                    let (status, results) = run(start - 1.0);
                    assert_eq!(status, SidereonStatus::InvalidArgument);
                    assert!(results.is_null());
                    let (_, error) = crate::engine_error::snapshot_engine_error_for_test()
                        .expect("an engine error");
                    let error: serde_json::Value = serde_json::from_str(&error).unwrap();
                    assert_eq!(error["operation"], name);
                    assert_eq!(error["error"]["fields"]["field"], "end_s");
                    assert_eq!(error["error"]["fields"]["reason"], "before start_s");

                    let (status, results) = run(start);
                    assert_eq!(status, SidereonStatus::Ok);
                    assert_eq!((*results).results.len(), trajectories.len());
                    assert!((*results).results.iter().all(|result| result.is_ok()));
                    sidereon_constellation_seasons_free(results);
                }
            }
            sidereon_orbit_attitude_trajectory_free(trajectory);
            sidereon_eckstein_hechler_propagator_free(propagator);
        }
    }
}
