//! Reduced orbits with a stated rule for instants outside the UT1 table: the fits,
//! positions and drifts of samples, and those over an SP3 product or an SGP4 satellite.

use super::*;
use crate::body_positions::ut1_mode;
use crate::engine_error::engine_error_operation_boundary;
use crate::reduced::*;
use crate::sgp4_orbits::write_degraded;
use crate::sp3::SidereonSp3;
use crate::tle::SidereonTle;
use sidereon_core::astro::time::Validated;
use sidereon_core::orbit as engine;

/// The satellite that a fit or a drift samples. Exactly one of sp3 and tle is stated.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonReducedOrbitSource {
    /// SP3 product, sampled in the time scale of its header.
    pub sp3: *const SidereonSp3,
    /// Satellite of the SP3 product, null-terminated; NULL with tle.
    pub sat_id: *const c_char,
    /// SGP4 satellite, sampled in UTC.
    pub tle: *const SidereonTle,
}

unsafe fn held_ranges(source: *const SidereonReducedOrbitSource) -> Vec<ByteRange> {
    source.as_ref().map_or_else(Vec::new, |source| {
        let [satellite] = text_ranges(MAX_SATELLITE_TOKEN_BYTES, [source.sat_id]);
        vec![
            byte_range(source.sp3, 1),
            satellite,
            byte_range(source.tle, 1),
        ]
    })
}

/// The source and the time scale of its epochs.
unsafe fn source_from_c<'a>(
    fn_name: &str,
    source: *const SidereonReducedOrbitSource,
) -> Result<(ReducedOrbitSource<'a>, TimeScale), SidereonStatus> {
    let source = require_ref(source, fn_name, "source")?;
    match (source.sp3.as_ref(), source.tle.as_ref()) {
        (Some(sp3), None) => Ok((
            ReducedOrbitSource::Sp3 {
                product: &sp3.inner,
                satellite: parse_satellite_token(fn_name, source.sat_id)?,
            },
            sp3.inner.header.time_scale,
        )),
        (None, Some(tle)) if source.sat_id.is_null() => Ok((
            ReducedOrbitSource::Sgp4 {
                satellite: &tle.satellite,
            },
            TimeScale::Utc,
        )),
        (None, Some(_)) => Err(extra_invalid_arg(
            fn_name,
            "source.sat_id is not used with source.tle",
        )),
        _ => Err(extra_invalid_arg(
            fn_name,
            "source states not exactly one of sp3 and tle",
        )),
    }
}

/// An orbit whose epochs are in one time scale has no meaning over a source in another.
pub(crate) fn require_scale_of_source(
    fn_name: &str,
    orbit: TimeScale,
    source: TimeScale,
) -> Result<(), SidereonStatus> {
    if orbit == source {
        return Ok(());
    }
    Err(extra_invalid_arg(
        fn_name,
        format!(
            "the orbit is in {} and the source in {}",
            orbit.abbrev(),
            source.abbrev()
        ),
    ))
}

fn step_limit(max_steps: u64) -> u64 {
    match max_steps {
        0 => engine::DEFAULT_MAX_SOURCE_STEPS,
        stated => stated,
    }
}

fn fit_stats_to_c(stats: &engine::FitStats) -> SidereonReducedOrbitFitStats {
    SidereonReducedOrbitFitStats {
        rms_m: stats.rms_m,
        max_m: stats.max_m,
        n_samples: stats.n_samples,
    }
}

unsafe fn samples_from_c(
    fn_name: &str,
    arg_name: &str,
    samples: *const SidereonEcefSample,
    count: usize,
) -> Result<Vec<EcefSample>, SidereonStatus> {
    let rows = require_slice(samples, count, fn_name, arg_name)?;
    Ok(rows.iter().map(ecef_sample_from_c).collect())
}

/// Fit a reduced orbit as sidereon_reduced_orbit_fit, with a rule for samples outside the
/// UT1 table: they are refused with permissive_ut1 false, and used with the long-term UT1
/// with true. `*out_degraded` is the SidereonUt1Degradation of the first such sample; it
/// may be NULL.
///
/// Safety: samples must point to count SidereonEcefSample; out_elements and out_stats
/// must point to their structures; out_degraded must be NULL or writable.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_reduced_orbit_fit_with_validity(
    samples: *const SidereonEcefSample,
    count: usize,
    scale: u32,
    model: u32,
    permissive_ut1: bool,
    out_elements: *mut SidereonReducedOrbitElements,
    out_stats: *mut SidereonReducedOrbitFitStats,
    out_degraded: *mut u32,
) -> SidereonStatus {
    const OP: &str = "sidereon_reduced_orbit_fit_with_validity";
    clear_outputs!([out_elements, out_stats, out_degraded], [samples => count]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_elements = c_try!(require_out(out_elements, OP, "out_elements"));
        let out_stats = c_try!(require_out(out_stats, OP, "out_stats"));
        let samples = c_try!(samples_from_c(OP, "samples", samples, count));
        let scale = c_try!(time_scale_from_c_code(OP, "scale", scale));
        let model = c_try!(reduced_orbit_model_from_c(OP, "model", model));
        let found =
            c_try!(
                engine::fit_with_validity(&samples, scale, model, ut1_mode(permissive_ut1))
                    .map_err(|error| map_reduced_orbit_error(OP, error))
            );
        *out_elements = reduced_orbit_elements_to_c(&found.value.elements);
        *out_stats = fit_stats_to_c(&found.value.stats);
        write_degraded(out_degraded, found.degraded);
        SidereonStatus::Ok
    })
}

/// Fit a reduced orbit to samples of an SP3 or SGP4 satellite, with the rule of
/// sidereon_reduced_orbit_fit_with_validity for instants outside the UT1 table. A step of
/// the window at which the source has no position is an error, as is a window of more than
/// max_steps steps; 0 takes the limit of the engine. The epoch of the elements is in the
/// time scale of the source.
///
/// Safety: source must point to a structure with live handles; options, out_elements and
/// out_stats must point to their structures; out_degraded must be NULL or writable.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_reduced_orbit_fit_source_with_validity(
    source: *const SidereonReducedOrbitSource,
    options: *const SidereonReducedOrbitSourceFitOptions,
    max_steps: u64,
    permissive_ut1: bool,
    out_elements: *mut SidereonReducedOrbitElements,
    out_stats: *mut SidereonReducedOrbitSourceFitStats,
    out_degraded: *mut u32,
) -> SidereonStatus {
    const OP: &str = "sidereon_reduced_orbit_fit_source_with_validity";
    clear_outputs!(
        [out_elements, out_stats, out_degraded],
        [source, options],
        [held_ranges(source)]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_elements = c_try!(require_out(out_elements, OP, "out_elements"));
        let out_stats = c_try!(require_out(out_stats, OP, "out_stats"));
        let (source, _) = c_try!(source_from_c(OP, source));
        let options = c_try!(require_ref(options, OP, "options"));
        let options = c_try!(reduced_orbit_source_fit_options_from_c(OP, options))
            .with_max_steps(step_limit(max_steps));
        let found = c_try!(engine::fit_reduced_orbit_source_with_validity(
            source,
            options,
            ut1_mode(permissive_ut1)
        )
        .map_err(|error| map_reduced_orbit_source_error(OP, error)));
        *out_elements = reduced_orbit_elements_to_c(&found.value.orbit.elements);
        *out_stats = SidereonReducedOrbitSourceFitStats {
            fit: fit_stats_to_c(&found.value.orbit.stats),
            requested_samples: found.value.requested_samples,
        };
        write_degraded(out_degraded, found.degraded);
        SidereonStatus::Ok
    })
}

/// Evaluate a reduced orbit as sidereon_reduced_orbit_position, with a rule for an epoch
/// outside the UT1 table. Only the Earth-fixed frame reads UT1: with permissive_ut1 false
/// such an epoch is refused, with true the long-term UT1 is used and `*out_degraded` is
/// its SidereonUt1Degradation; it may be NULL. out_position_m takes three values, metres.
///
/// Safety: elements and epoch must point to their structures; out_position_m must point to
/// three doubles; out_degraded must be NULL or writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_reduced_orbit_position_with_validity(
    elements: *const SidereonReducedOrbitElements,
    epoch: *const SidereonCalendarEpoch,
    scale: u32,
    frame: u32,
    permissive_ut1: bool,
    out_position_m: *mut f64,
    out_degraded: *mut u32,
) -> SidereonStatus {
    const OP: &str = "sidereon_reduced_orbit_position_with_validity";
    clear_outputs!([out_position_m => 3, out_degraded], [elements, epoch]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(require_out_array(out_position_m, 3, OP, "out_position_m"));
        let elements = c_try!(require_ref(elements, OP, "elements"));
        let elements = c_try!(reduced_orbit_elements_from_c(OP, elements));
        let epoch = calendar_epoch_from_c(c_try!(require_ref(epoch, OP, "epoch")));
        let scale = c_try!(time_scale_from_c_code(OP, "scale", scale));
        let frame = c_try!(reduced_orbit_frame_from_c(OP, "frame", frame));
        let mode = ut1_mode(permissive_ut1);
        let found = c_try!(
            engine::position_with_validity(&elements, epoch, scale, frame, mode)
                .map_err(|error| map_reduced_orbit_error(OP, error))
        );
        ptr::copy_nonoverlapping(found.value.as_ptr(), out_position_m, 3);
        write_degraded(out_degraded, found.degraded);
        SidereonStatus::Ok
    })
}

/// Evaluate a reduced orbit as sidereon_reduced_orbit_position_velocity, with the rule of
/// sidereon_reduced_orbit_position_with_validity.
///
/// Safety: elements and epoch must point to their structures; out_position_m and
/// out_velocity_m_s must each point to three doubles; out_degraded must be NULL or
/// writable.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_reduced_orbit_position_velocity_with_validity(
    elements: *const SidereonReducedOrbitElements,
    epoch: *const SidereonCalendarEpoch,
    scale: u32,
    frame: u32,
    permissive_ut1: bool,
    out_position_m: *mut f64,
    out_velocity_m_s: *mut f64,
    out_degraded: *mut u32,
) -> SidereonStatus {
    const OP: &str = "sidereon_reduced_orbit_position_velocity_with_validity";
    clear_outputs!(
        [out_position_m => 3, out_velocity_m_s => 3, out_degraded],
        [elements, epoch]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(state_out(OP, out_position_m, out_velocity_m_s));
        let elements = c_try!(require_ref(elements, OP, "elements"));
        let elements = c_try!(reduced_orbit_elements_from_c(OP, elements));
        let epoch = calendar_epoch_from_c(c_try!(require_ref(epoch, OP, "epoch")));
        let scale = c_try!(time_scale_from_c_code(OP, "scale", scale));
        let frame = c_try!(reduced_orbit_frame_from_c(OP, "frame", frame));
        let mode = ut1_mode(permissive_ut1);
        let found = c_try!(engine::position_velocity_with_validity(
            &elements, epoch, scale, frame, mode
        )
        .map_err(|error| map_reduced_orbit_error(OP, error)));
        write_state(out, found, out_degraded);
        SidereonStatus::Ok
    })
}

type StateOut = (*mut f64, *mut f64);

unsafe fn state_out(
    fn_name: &str,
    position: *mut f64,
    velocity: *mut f64,
) -> Result<StateOut, SidereonStatus> {
    require_out_array(position, 3, fn_name, "out_position_m")?;
    require_out_array(velocity, 3, fn_name, "out_velocity_m_s")?;
    Ok((position, velocity))
}

unsafe fn write_state(
    (position, velocity): StateOut,
    found: Validated<engine::PositionVelocity>,
    out_degraded: *mut u32,
) {
    ptr::copy_nonoverlapping(found.value.0.as_ptr(), position, 3);
    ptr::copy_nonoverlapping(found.value.1.as_ptr(), velocity, 3);
    write_degraded(out_degraded, found.degraded);
}

/// Compare a reduced orbit with samples as sidereon_reduced_orbit_drift, with the rule of
/// sidereon_reduced_orbit_fit_with_validity for samples outside the UT1 table. Release the
/// report with sidereon_reduced_orbit_drift_report_free.
///
/// Safety: elements must point to its structure; truth must point to count
/// SidereonEcefSample; out_report must point to handle storage; out_degraded must be NULL
/// or writable.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_reduced_orbit_drift_with_validity(
    elements: *const SidereonReducedOrbitElements,
    truth: *const SidereonEcefSample,
    count: usize,
    scale: u32,
    threshold_m: f64,
    permissive_ut1: bool,
    out_report: *mut *mut SidereonReducedOrbitDriftReport,
    out_degraded: *mut u32,
) -> SidereonStatus {
    const OP: &str = "sidereon_reduced_orbit_drift_with_validity";
    clear_outputs!([out_report, out_degraded], [elements, truth => count]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_report, OP, "out_report"));
        let elements = c_try!(require_ref(elements, OP, "elements"));
        let elements = c_try!(reduced_orbit_elements_from_c(OP, elements));
        let truth = c_try!(samples_from_c(OP, "truth", truth, count));
        let scale = c_try!(time_scale_from_c_code(OP, "scale", scale));
        let mode = ut1_mode(permissive_ut1);
        let found =
            c_try!(
                engine::drift_with_validity(&elements, &truth, scale, threshold_m, mode)
                    .map_err(|error| map_reduced_orbit_error(OP, error))
            );
        write_degraded(out_degraded, found.degraded);
        write_boxed_handle(
            out,
            SidereonReducedOrbitDriftReport {
                inner: found.value,
                requested_samples: truth.len(),
            },
        );
        SidereonStatus::Ok
    })
}

/// Compare a reduced orbit with an SP3 or SGP4 satellite, with the rule of
/// sidereon_reduced_orbit_fit_with_validity for instants outside the UT1 table. scale is
/// the SidereonTimeScale of the epoch of the elements; one that is not that of the source
/// is refused. max_steps as sidereon_reduced_orbit_fit_source_with_validity.
///
/// Safety: elements and options must point to their structures; source must point to a
/// structure with live handles; out_report must point to handle storage; out_degraded must
/// be NULL or writable.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_reduced_orbit_drift_source_with_validity(
    elements: *const SidereonReducedOrbitElements,
    scale: u32,
    source: *const SidereonReducedOrbitSource,
    options: *const SidereonReducedOrbitSourceDriftOptions,
    max_steps: u64,
    permissive_ut1: bool,
    out_report: *mut *mut SidereonReducedOrbitDriftReport,
    out_degraded: *mut u32,
) -> SidereonStatus {
    const OP: &str = "sidereon_reduced_orbit_drift_source_with_validity";
    clear_outputs!(
        [out_report, out_degraded],
        [elements, source, options],
        [held_ranges(source)]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_report, OP, "out_report"));
        let elements = c_try!(require_ref(elements, OP, "elements"));
        let elements = c_try!(reduced_orbit_elements_from_c(OP, elements));
        let scale = c_try!(time_scale_from_c_code(OP, "scale", scale));
        let (source, source_scale) = c_try!(source_from_c(OP, source));
        c_try!(require_scale_of_source(OP, scale, source_scale));
        let options = c_try!(require_ref(options, OP, "options"));
        let options = reduced_orbit_source_drift_options_from_c(options)
            .with_max_steps(step_limit(max_steps));
        let mode = ut1_mode(permissive_ut1);
        let found = c_try!(engine::drift_reduced_orbit_source_with_validity(
            &elements, source, options, mode
        )
        .map_err(|error| map_reduced_orbit_source_error(OP, error)));
        write_source_drift(out, found, out_degraded);
        SidereonStatus::Ok
    })
}

unsafe fn write_source_drift(
    out: *mut *mut SidereonReducedOrbitDriftReport,
    found: Validated<engine::ReducedOrbitSourceDrift>,
    out_degraded: *mut u32,
) {
    write_degraded(out_degraded, found.degraded);
    write_boxed_handle(
        out,
        SidereonReducedOrbitDriftReport {
            inner: found.value.report,
            requested_samples: found.value.requested_samples,
        },
    );
}

/// Fit a piecewise reduced orbit as sidereon_reduced_orbit_fit_piecewise, with the rule of
/// sidereon_reduced_orbit_fit_with_validity for samples outside the UT1 table.
///
/// Safety: samples must point to count SidereonEcefSample; t0 and t1 must point to their
/// structures; out must point to handle storage; out_degraded must be NULL or writable.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_reduced_orbit_fit_piecewise_with_validity(
    samples: *const SidereonEcefSample,
    count: usize,
    scale: u32,
    model: u32,
    t0: *const SidereonCalendarEpoch,
    t1: *const SidereonCalendarEpoch,
    segment_s: i64,
    permissive_ut1: bool,
    out: *mut *mut SidereonReducedOrbitPiecewise,
    out_degraded: *mut u32,
) -> SidereonStatus {
    const OP: &str = "sidereon_reduced_orbit_fit_piecewise_with_validity";
    clear_outputs!([out, out_degraded], [samples => count, t0, t1]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        let samples = c_try!(samples_from_c(OP, "samples", samples, count));
        let scale = c_try!(time_scale_from_c_code(OP, "scale", scale));
        let model = c_try!(reduced_orbit_model_from_c(OP, "model", model));
        let t0 = calendar_epoch_from_c(c_try!(require_ref(t0, OP, "t0")));
        let t1 = calendar_epoch_from_c(c_try!(require_ref(t1, OP, "t1")));
        let mode = ut1_mode(permissive_ut1);
        let found = c_try!(engine::fit_piecewise_with_validity(
            &samples, scale, model, t0, t1, segment_s, mode
        )
        .map_err(|error| map_piecewise_orbit_error(OP, error)));
        write_degraded(out_degraded, found.degraded);
        let inner = found.value;
        write_boxed_handle(out, SidereonReducedOrbitPiecewise { inner, scale });
        SidereonStatus::Ok
    })
}

/// Fit a piecewise reduced orbit to samples of an SP3 or SGP4 satellite. The other
/// arguments follow sidereon_reduced_orbit_fit_source_with_validity.
///
/// Safety: source must point to a structure with live handles; options and out_stats must
/// point to their structures; out_piecewise must point to handle storage; out_degraded must
/// be NULL or writable.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_reduced_orbit_fit_piecewise_source_with_validity(
    source: *const SidereonReducedOrbitSource,
    options: *const SidereonReducedOrbitSourceFitOptions,
    segment_s: f64,
    max_steps: u64,
    permissive_ut1: bool,
    out_piecewise: *mut *mut SidereonReducedOrbitPiecewise,
    out_stats: *mut SidereonReducedOrbitPiecewiseSourceFitStats,
    out_degraded: *mut u32,
) -> SidereonStatus {
    const OP: &str = "sidereon_reduced_orbit_fit_piecewise_source_with_validity";
    clear_outputs!(
        [out_piecewise, out_stats, out_degraded],
        [source, options],
        [held_ranges(source)]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_piecewise, OP, "out_piecewise"));
        let out_stats = c_try!(require_out(out_stats, OP, "out_stats"));
        let (source, scale) = c_try!(source_from_c(OP, source));
        let options = c_try!(require_ref(options, OP, "options"));
        let options = c_try!(reduced_orbit_piecewise_source_fit_options_from_c(
            OP, options, segment_s
        ))
        .with_max_steps(step_limit(max_steps));
        let found = c_try!(engine::fit_piecewise_reduced_orbit_source_with_validity(
            source,
            options,
            ut1_mode(permissive_ut1)
        )
        .map_err(|error| map_reduced_orbit_source_error(OP, error)));
        let inner = found.value.orbit;
        *out_stats = SidereonReducedOrbitPiecewiseSourceFitStats {
            requested_samples: found.value.requested_samples,
            used_samples: reduced_orbit_piecewise_used_samples(&inner),
        };
        write_degraded(out_degraded, found.degraded);
        write_boxed_handle(out, SidereonReducedOrbitPiecewise { inner, scale });
        SidereonStatus::Ok
    })
}

/// Evaluate a piecewise reduced orbit as sidereon_reduced_orbit_piecewise_position, with
/// the rule of sidereon_reduced_orbit_position_with_validity.
///
/// Safety: piecewise must be a live handle; epoch must point to its structure;
/// out_position_m must point to three doubles; out_degraded must be NULL or writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_reduced_orbit_piecewise_position_with_validity(
    piecewise: *const SidereonReducedOrbitPiecewise,
    epoch: *const SidereonCalendarEpoch,
    frame: u32,
    permissive_ut1: bool,
    out_position_m: *mut f64,
    out_degraded: *mut u32,
) -> SidereonStatus {
    const OP: &str = "sidereon_reduced_orbit_piecewise_position_with_validity";
    clear_outputs!([out_position_m => 3, out_degraded], [piecewise, epoch]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(require_out_array(out_position_m, 3, OP, "out_position_m"));
        let piecewise = c_try!(require_ref(piecewise, OP, "piecewise"));
        let epoch = calendar_epoch_from_c(c_try!(require_ref(epoch, OP, "epoch")));
        let frame = c_try!(reduced_orbit_frame_from_c(OP, "frame", frame));
        let found = c_try!(engine::piecewise_position_with_validity(
            &piecewise.inner,
            epoch,
            piecewise.scale,
            frame,
            ut1_mode(permissive_ut1)
        )
        .map_err(|error| map_piecewise_orbit_error(OP, error)));
        ptr::copy_nonoverlapping(found.value.as_ptr(), out_position_m, 3);
        write_degraded(out_degraded, found.degraded);
        SidereonStatus::Ok
    })
}

/// Evaluate a piecewise reduced orbit as sidereon_reduced_orbit_piecewise_position_velocity,
/// with the rule of sidereon_reduced_orbit_position_with_validity.
///
/// Safety: piecewise must be a live handle; epoch must point to its structure;
/// out_position_m and out_velocity_m_s must each point to three doubles; out_degraded must
/// be NULL or writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_reduced_orbit_piecewise_position_velocity_with_validity(
    piecewise: *const SidereonReducedOrbitPiecewise,
    epoch: *const SidereonCalendarEpoch,
    frame: u32,
    permissive_ut1: bool,
    out_position_m: *mut f64,
    out_velocity_m_s: *mut f64,
    out_degraded: *mut u32,
) -> SidereonStatus {
    const OP: &str = "sidereon_reduced_orbit_piecewise_position_velocity_with_validity";
    clear_outputs!(
        [out_position_m => 3, out_velocity_m_s => 3, out_degraded],
        [piecewise, epoch]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(state_out(OP, out_position_m, out_velocity_m_s));
        let piecewise = c_try!(require_ref(piecewise, OP, "piecewise"));
        let epoch = calendar_epoch_from_c(c_try!(require_ref(epoch, OP, "epoch")));
        let frame = c_try!(reduced_orbit_frame_from_c(OP, "frame", frame));
        let found = c_try!(engine::piecewise_position_velocity_with_validity(
            &piecewise.inner,
            epoch,
            piecewise.scale,
            frame,
            ut1_mode(permissive_ut1)
        )
        .map_err(|error| map_piecewise_orbit_error(OP, error)));
        write_state(out, found, out_degraded);
        SidereonStatus::Ok
    })
}

/// Compare a piecewise reduced orbit with samples as
/// sidereon_reduced_orbit_piecewise_drift, with the rule of
/// sidereon_reduced_orbit_fit_with_validity for samples outside the UT1 table.
///
/// Safety: piecewise must be a live handle; truth must point to count SidereonEcefSample;
/// out_report must point to handle storage; out_degraded must be NULL or writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_reduced_orbit_piecewise_drift_with_validity(
    piecewise: *const SidereonReducedOrbitPiecewise,
    truth: *const SidereonEcefSample,
    count: usize,
    threshold_m: f64,
    permissive_ut1: bool,
    out_report: *mut *mut SidereonReducedOrbitDriftReport,
    out_degraded: *mut u32,
) -> SidereonStatus {
    const OP: &str = "sidereon_reduced_orbit_piecewise_drift_with_validity";
    clear_outputs!([out_report, out_degraded], [piecewise, truth => count]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_report, OP, "out_report"));
        let piecewise = c_try!(require_ref(piecewise, OP, "piecewise"));
        let truth = c_try!(samples_from_c(OP, "truth", truth, count));
        let found = c_try!(engine::piecewise_drift_with_validity(
            &piecewise.inner,
            &truth,
            piecewise.scale,
            threshold_m,
            ut1_mode(permissive_ut1)
        )
        .map_err(|error| map_piecewise_orbit_error(OP, error)));
        write_degraded(out_degraded, found.degraded);
        write_boxed_handle(
            out,
            SidereonReducedOrbitDriftReport {
                inner: found.value,
                requested_samples: truth.len(),
            },
        );
        SidereonStatus::Ok
    })
}

/// Compare a piecewise reduced orbit with an SP3 or SGP4 satellite. An orbit that was
/// fitted in another time scale than that of the source is refused. The other arguments
/// follow sidereon_reduced_orbit_drift_source_with_validity.
///
/// Safety: piecewise must be a live handle; source must point to a structure with live
/// handles; options must point to its structure; out_report must point to handle storage;
/// out_degraded must be NULL or writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_reduced_orbit_piecewise_drift_source_with_validity(
    piecewise: *const SidereonReducedOrbitPiecewise,
    source: *const SidereonReducedOrbitSource,
    options: *const SidereonReducedOrbitSourceDriftOptions,
    max_steps: u64,
    permissive_ut1: bool,
    out_report: *mut *mut SidereonReducedOrbitDriftReport,
    out_degraded: *mut u32,
) -> SidereonStatus {
    const OP: &str = "sidereon_reduced_orbit_piecewise_drift_source_with_validity";
    clear_outputs!(
        [out_report, out_degraded],
        [piecewise, source, options],
        [held_ranges(source)]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_report, OP, "out_report"));
        let piecewise = c_try!(require_ref(piecewise, OP, "piecewise"));
        let (source, source_scale) = c_try!(source_from_c(OP, source));
        c_try!(require_scale_of_source(OP, piecewise.scale, source_scale));
        let options = c_try!(require_ref(options, OP, "options"));
        let options = reduced_orbit_source_drift_options_from_c(options)
            .with_max_steps(step_limit(max_steps));
        let mode = ut1_mode(permissive_ut1);
        let found = c_try!(engine::drift_piecewise_reduced_orbit_source_with_validity(
            &piecewise.inner,
            source,
            options,
            mode
        )
        .map_err(|error| map_reduced_orbit_source_error(OP, error)));
        write_source_drift(out, found, out_degraded);
        SidereonStatus::Ok
    })
}
