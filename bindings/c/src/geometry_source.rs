//! Geometry and observables over any ephemeris source.

use super::*;
use crate::ephemeris_source::{with_source, AnySource};
use crate::sp3::{
    geometry_visible_to_c, system_filter_from_c, visibility_options_from_c, visibility_pass_to_c,
    visibility_series_point_to_c,
};
use sidereon_core::geometry::{
    DopAtEpoch, DopOptions, DopWeighting, VisibilityOptions, DEFAULT_MAX_SERIES_SAMPLES,
};

/// The sampled times of a series: from start_j2000_s on in steps of
/// step_seconds, and end_j2000_s itself. Initialize it with
/// sidereon_geometry_series_window_init.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SidereonGeometrySeriesWindow {
    /// First sampled reception time, seconds since J2000.
    pub start_j2000_s: f64,
    /// Last sampled reception time, seconds since J2000. A window that ends
    /// before it starts is refused.
    pub end_j2000_s: f64,
    /// Distance of the samples, seconds; at least 1.
    pub step_seconds: u64,
    /// Most samples the window may hold, its end included. A longer window is
    /// refused before a sample is evaluated.
    pub max_samples: u64,
}

/// How the rows of a DOP are weighted.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidereonDopWeighting {
    /// All rows alike.
    Unit = 0,
    /// By the squared sine of the elevation.
    Elevation = 1,
}

/// Which satellites a DOP is formed of, and how. Initialize it with
/// sidereon_geometry_dop_options_init.
///
/// With explicit_satellites those satellites are taken, each as far as it is
/// above the horizon and the elevation mask. Without them the visible ones of
/// scan_satellites are taken, or of all satellites of the source where
/// scan_satellites is NULL. Beside explicit_satellites neither scan_satellites
/// nor systems is read, so stating them is refused.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct SidereonGeometryDopOptions {
    /// Smallest elevation, degrees.
    pub elevation_mask_deg: f64,
    /// SidereonGnssSystem codes to keep, or NULL for all systems. A list
    /// without entries is refused.
    pub systems: *const u32,
    /// Number of entries of systems.
    pub systems_len: usize,
    /// SidereonDopWeighting code.
    pub weighting: u32,
    /// Correct the line of sight for light time and Earth rotation.
    pub light_time: bool,
    /// Satellites to look for, or NULL. A list without entries is refused.
    pub scan_satellites: *const *const c_char,
    /// Number of entries of scan_satellites.
    pub scan_satellite_count: usize,
    /// The satellites to form the DOP of, or NULL. A list without entries is
    /// refused.
    pub explicit_satellites: *const *const c_char,
    /// Number of entries of explicit_satellites.
    pub explicit_satellite_count: usize,
}

/// DOP values of sampled times with the satellites of each. Opaque to C.
/// Create it with sidereon_geometry_dop_at_epoch or
/// sidereon_geometry_dop_series and release it with
/// sidereon_geometry_dop_result_free.
pub struct SidereonGeometryDopResult {
    points: Vec<(usize, DopAtEpoch)>,
}

/// One DOP of a SidereonGeometryDopResult.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonGeometryDopPoint {
    /// Zero-based index of the sampled time from the start of the window; 0
    /// from sidereon_geometry_dop_at_epoch.
    pub step_index: usize,
    /// The DOP values.
    pub dop: SidereonDop,
    /// Number of satellites that contributed a row.
    pub satellite_count: usize,
    /// Number of entries of sidereon_geometry_dop_result_system_tdops.
    pub system_tdop_count: usize,
}

/// Transmission of a measured pseudorange as the positioning functions place
/// it: the satellite clock is read at clock_epoch_j2000_s, and the
/// transmission is that epoch less the clock. No light time is iterated.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SidereonPseudorangeTransmitState {
    /// Reception time less pseudorange over the speed of light, seconds since
    /// J2000: where the satellite clock is read.
    pub clock_epoch_j2000_s: f64,
    /// Transmission time, seconds since J2000.
    pub transmit_time_j2000_s: f64,
    /// Reception time less transmission time, seconds. It holds the offsets of
    /// both clocks.
    pub signal_flight_time_s: f64,
    /// signal_flight_time_s in whole microseconds, for display.
    pub transmit_offset_us: i64,
    /// Whether clock_s is present.
    pub has_clock_s: bool,
    /// Satellite clock offset at the transmission time, seconds.
    pub clock_s: f64,
    /// Satellite position at the transmission time in the Earth-fixed frame of
    /// that time, not rotated, metres.
    pub position_ecef_m: [f64; 3],
    /// Satellite velocity in the same frame, metres per second.
    pub velocity_m_s: [f64; 3],
    /// Distance to the receiver, metres, with the first-order Earth rotation
    /// term where sagnac was stated.
    pub geometric_range_m: f64,
    /// Unit vector from the receiver to the satellite.
    pub los_unit: [f64; 3],
    /// Elevation, degrees.
    pub elevation_deg: f64,
    /// Azimuth, degrees.
    pub azimuth_deg: f64,
}

/// A predicted range with the delays of the atmosphere.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonMediaRangePrediction {
    /// The prediction from the geometry alone.
    pub prediction: SidereonRangePrediction,
    /// The geometric range with the selected delays, metres.
    pub range_m: f64,
    /// The delays.
    pub media: SidereonAppliedMediaCorrections,
}

/// Write one list by the size query rule.
pub(crate) unsafe fn write_list<T: Copy>(
    fn_name: &str,
    values: &[T],
    out: *mut T,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    match copy_prefix_to_c(fn_name, "out", values, out, len, out_written, out_required) {
        Ok(()) => SidereonStatus::Ok,
        Err(status) => status,
    }
}

/// A stated list of satellites, or None for a NULL list. An empty list is refused.
pub(crate) unsafe fn stated_satellites(
    fn_name: &str,
    arg_name: &str,
    satellites: *const *const c_char,
    count: usize,
) -> Result<Option<Vec<GnssSatelliteId>>, SidereonStatus> {
    optional_list(satellites, count, fn_name, arg_name)?
        .map(|tokens| {
            tokens
                .iter()
                .map(|&token| parse_satellite_token(fn_name, token))
                .collect()
        })
        .transpose()
}

/// The stated satellites, or all of the source.
fn scanned_satellites(
    fn_name: &str,
    arg_name: &str,
    source: &AnySource<'_>,
    stated: Option<Vec<GnssSatelliteId>>,
) -> Result<Vec<GnssSatelliteId>, SidereonStatus> {
    stated.or_else(|| source.satellites()).ok_or_else(|| {
        extra_invalid_arg(
            fn_name,
            format!("{arg_name} has to be stated for a source of functions"),
        )
    })
}

unsafe fn series_window(
    fn_name: &str,
    window: *const SidereonGeometrySeriesWindow,
) -> Result<SidereonGeometrySeriesWindow, SidereonStatus> {
    require_ref(window, fn_name, "window").copied()
}

/// Fill *out_window with a window and the engine's largest number of samples.
///
/// Safety: out_window must point to a SidereonGeometrySeriesWindow.
#[no_mangle]
pub unsafe extern "C" fn sidereon_geometry_series_window_init(
    start_j2000_s: f64,
    end_j2000_s: f64,
    step_seconds: u64,
    out_window: *mut SidereonGeometrySeriesWindow,
) -> SidereonStatus {
    const OP: &str = "sidereon_geometry_series_window_init";
    clear_outputs!([out_window], []);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_window, OP, "out_window"));
        *out = SidereonGeometrySeriesWindow {
            start_j2000_s,
            end_j2000_s,
            step_seconds,
            max_samples: DEFAULT_MAX_SERIES_SAMPLES,
        };
        SidereonStatus::Ok
    })
}

/// List the satellites visible from a receiver at one time, over any ephemeris
/// source.
///
/// satellites are the ones to look for, or NULL with satellite_count 0 for all
/// of the source. A source of functions cannot list its satellites, so there
/// they have to be stated. A satellite stated twice is refused with
/// SIDEREON_STATUS_INVALID_ARGUMENT. systems keeps the stated SidereonGnssSystem codes;
/// NULL with systems_len 0 keeps all. Empty stated lists are refused.
///
/// Safety: source must be a live reference; satellites must point to
/// satellite_count tokens; receiver_ecef_m must point to three doubles; systems
/// must point to systems_len codes; out must point to len entries or be NULL
/// when len is 0; out_written and out_required must point to size_t values.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_geometry_visible_with_source(
    source: *const SidereonEphemerisSourceRef,
    satellites: *const *const c_char,
    satellite_count: usize,
    receiver_ecef_m: *const f64,
    t_rx_j2000_s: f64,
    elevation_mask_deg: f64,
    systems: *const u32,
    systems_len: usize,
    out: *mut SidereonGeometryVisible,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_geometry_visible_with_source";
    clear_outputs!(
        [out_written, out_required; out => len],
        [source, satellites => satellite_count, receiver_ecef_m => 3, systems => systems_len],
        [crate::source_ranges(source)]
    );
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let receiver = c_try!(read_vec3(OP, "receiver_ecef_m", receiver_ecef_m));
        let options = c_try!(visibility_options_from_c(
            OP,
            elevation_mask_deg,
            systems,
            systems_len
        ));
        let stated = c_try!(stated_satellites(
            OP,
            "satellites",
            satellites,
            satellite_count
        ));
        let rows = c_try!(with_source(OP, source, |any| {
            let satellites = scanned_satellites(OP, "satellites", any, stated)?;
            guard_dop(OP, || {
                geometry_visible(
                    any.observable(),
                    &satellites,
                    receiver,
                    t_rx_j2000_s,
                    &options,
                )
            })
        }));
        let values: Vec<_> = rows.iter().map(geometry_visible_to_c).collect();
        write_list(OP, &values, out, len, out_written, out_required)
    })
}

/// Count the visible satellites at each sampled time of a window, over any
/// ephemeris source. satellites and systems follow
/// sidereon_geometry_visible_with_source.
///
/// Safety: source must be a live reference; satellites must point to
/// satellite_count tokens; receiver_ecef_m must point to three doubles; window
/// must point to a SidereonGeometrySeriesWindow; systems must point to
/// systems_len codes; out must point to len entries or be NULL when len is 0;
/// out_written and out_required must point to size_t values.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_geometry_visibility_series_with_source(
    source: *const SidereonEphemerisSourceRef,
    satellites: *const *const c_char,
    satellite_count: usize,
    receiver_ecef_m: *const f64,
    window: *const SidereonGeometrySeriesWindow,
    elevation_mask_deg: f64,
    systems: *const u32,
    systems_len: usize,
    out: *mut SidereonVisibilitySeriesPoint,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_geometry_visibility_series_with_source";
    clear_outputs!(
        [out_written, out_required; out => len],
        [source, satellites => satellite_count, receiver_ecef_m => 3, window, systems => systems_len],
        [crate::source_ranges(source)]
    );
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let receiver = c_try!(read_vec3(OP, "receiver_ecef_m", receiver_ecef_m));
        let window = c_try!(series_window(OP, window));
        let options = c_try!(visibility_options_from_c(
            OP,
            elevation_mask_deg,
            systems,
            systems_len
        ));
        let stated = c_try!(stated_satellites(
            OP,
            "satellites",
            satellites,
            satellite_count
        ));
        let points = c_try!(with_source(OP, source, |any| {
            let satellites = scanned_satellites(OP, "satellites", any, stated)?;
            guard_dop(OP, || {
                sidereon_core::geometry::visibility_series_with_limit(
                    any.observable(),
                    &satellites,
                    receiver,
                    (window.start_j2000_s, window.end_j2000_s),
                    window.step_seconds,
                    &options,
                    window.max_samples,
                )
            })
        }));
        let values: Vec<_> = points.iter().map(visibility_series_point_to_c).collect();
        write_list(OP, &values, out, len, out_written, out_required)
    })
}

/// Find the passes of the satellites in a window from the sampled elevations,
/// over any ephemeris source. satellites and systems follow
/// sidereon_geometry_visible_with_source.
///
/// Safety: source must be a live reference; satellites must point to
/// satellite_count tokens; receiver_ecef_m must point to three doubles; window
/// must point to a SidereonGeometrySeriesWindow; systems must point to
/// systems_len codes; out must point to len entries or be NULL when len is 0;
/// out_written and out_required must point to size_t values.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_geometry_passes_with_source(
    source: *const SidereonEphemerisSourceRef,
    satellites: *const *const c_char,
    satellite_count: usize,
    receiver_ecef_m: *const f64,
    window: *const SidereonGeometrySeriesWindow,
    elevation_mask_deg: f64,
    systems: *const u32,
    systems_len: usize,
    out: *mut SidereonVisibilityPass,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_geometry_passes_with_source";
    clear_outputs!(
        [out_written, out_required; out => len],
        [source, satellites => satellite_count, receiver_ecef_m => 3, window, systems => systems_len],
        [crate::source_ranges(source)]
    );
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let receiver = c_try!(read_vec3(OP, "receiver_ecef_m", receiver_ecef_m));
        let window = c_try!(series_window(OP, window));
        let options = c_try!(visibility_options_from_c(
            OP,
            elevation_mask_deg,
            systems,
            systems_len
        ));
        let stated = c_try!(stated_satellites(
            OP,
            "satellites",
            satellites,
            satellite_count
        ));
        let passes = c_try!(with_source(OP, source, |any| {
            let satellites = scanned_satellites(OP, "satellites", any, stated)?;
            guard_dop(OP, || {
                sidereon_core::geometry::passes_with_limit(
                    any.observable(),
                    &satellites,
                    receiver,
                    (window.start_j2000_s, window.end_j2000_s),
                    window.step_seconds,
                    &options,
                    window.max_samples,
                )
            })
        }));
        let values: Vec<_> = passes.iter().map(visibility_pass_to_c).collect();
        write_list(OP, &values, out, len, out_written, out_required)
    })
}

/// Fill *out_options with the engine's defaults: all satellites of the source
/// above the default mask, rows weighted alike, no light time.
///
/// Safety: out_options must point to a SidereonGeometryDopOptions.
#[no_mangle]
pub unsafe extern "C" fn sidereon_geometry_dop_options_init(
    out_options: *mut SidereonGeometryDopOptions,
) -> SidereonStatus {
    const OP: &str = "sidereon_geometry_dop_options_init";
    clear_outputs!([out_options], []);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_options, OP, "out_options"));
        let defaults = DopOptions::default();
        *out = SidereonGeometryDopOptions {
            elevation_mask_deg: defaults.visibility.elevation_mask_deg,
            systems: ptr::null(),
            systems_len: 0,
            weighting: match defaults.weighting {
                DopWeighting::Unit => SidereonDopWeighting::Unit as u32,
                DopWeighting::Elevation => SidereonDopWeighting::Elevation as u32,
            },
            light_time: defaults.light_time,
            scan_satellites: ptr::null(),
            scan_satellite_count: 0,
            explicit_satellites: ptr::null(),
            explicit_satellite_count: 0,
        };
        SidereonStatus::Ok
    })
}

struct DopRequest {
    options: DopOptions,
    scan: Option<Vec<GnssSatelliteId>>,
    explicit: Option<Vec<GnssSatelliteId>>,
}

unsafe fn dop_request_from_c(
    fn_name: &str,
    options: *const SidereonGeometryDopOptions,
) -> Result<DopRequest, SidereonStatus> {
    let Some(options) = options.as_ref() else {
        return Ok(DopRequest {
            options: DopOptions::default(),
            scan: None,
            explicit: None,
        });
    };
    let scan = stated_satellites(
        fn_name,
        "options.scan_satellites",
        options.scan_satellites,
        options.scan_satellite_count,
    )?;
    let explicit = stated_satellites(
        fn_name,
        "options.explicit_satellites",
        options.explicit_satellites,
        options.explicit_satellite_count,
    )?;
    let systems = system_filter_from_c(fn_name, options.systems, options.systems_len)?;
    if explicit.is_some() && (scan.is_some() || systems.is_some()) {
        return Err(extra_invalid_arg(
            fn_name,
            "options.scan_satellites and options.systems are not read beside \
             options.explicit_satellites",
        ));
    }
    let mut visibility = VisibilityOptions::default();
    visibility.elevation_mask_deg = options.elevation_mask_deg;
    visibility.systems = systems;
    let mut dop = DopOptions::default();
    dop.visibility = visibility;
    dop.weighting = match options.weighting {
        code if code == SidereonDopWeighting::Unit as u32 => DopWeighting::Unit,
        code if code == SidereonDopWeighting::Elevation as u32 => DopWeighting::Elevation,
        code => {
            return Err(extra_invalid_arg(
                fn_name,
                format!("unknown SidereonDopWeighting {code}"),
            ))
        }
    };
    dop.light_time = options.light_time;
    Ok(DopRequest {
        options: dop,
        scan,
        explicit,
    })
}

impl DopRequest {
    /// The satellites to scan; none are read beside explicit ones.
    fn scanned(
        &mut self,
        fn_name: &str,
        any: &AnySource<'_>,
    ) -> Result<Vec<GnssSatelliteId>, SidereonStatus> {
        if self.explicit.is_some() {
            return Ok(Vec::new());
        }
        scanned_satellites(fn_name, "options.scan_satellites", any, self.scan.take())
    }
}

/// Form the DOP of a receiver at one time over any ephemeris source. The result
/// has one entry. options may be NULL for the defaults of
/// sidereon_geometry_dop_options_init. Fewer than four usable satellites and
/// a geometry without a DOP return SIDEREON_STATUS_SOLVE, a satellite stated twice
/// SIDEREON_STATUS_INVALID_ARGUMENT.
///
/// Safety: source must be a live reference; receiver_ecef_m must point to three
/// doubles; options must be NULL or point to a SidereonGeometryDopOptions with
/// valid lists; out_result must point to a handle pointer.
#[no_mangle]
pub unsafe extern "C" fn sidereon_geometry_dop_at_epoch(
    source: *const SidereonEphemerisSourceRef,
    receiver_ecef_m: *const f64,
    t_rx_j2000_s: f64,
    options: *const SidereonGeometryDopOptions,
    out_result: *mut *mut SidereonGeometryDopResult,
) -> SidereonStatus {
    const OP: &str = "sidereon_geometry_dop_at_epoch";
    clear_outputs!(
        [out_result],
        [source, receiver_ecef_m => 3, options],
        [crate::source_ranges(source)]
    );
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_result = c_try!(require_out(out_result, OP, "out_result"));
        let receiver = c_try!(read_vec3(OP, "receiver_ecef_m", receiver_ecef_m));
        let mut request = c_try!(dop_request_from_c(OP, options));
        let point = c_try!(with_source(OP, source, |any| {
            let scan = request.scanned(OP, any)?;
            guard_dop(OP, || {
                sidereon_core::geometry::dop_at_epoch(
                    any.observable(),
                    &scan,
                    request.explicit.as_deref(),
                    receiver,
                    t_rx_j2000_s,
                    &request.options,
                )
            })
        }));
        write_boxed_handle(
            out_result,
            SidereonGeometryDopResult {
                points: vec![(0, point)],
            },
        );
        SidereonStatus::Ok
    })
}

/// Form the DOP at each sampled time of a window over any ephemeris source.
/// Times without a DOP have no entry; step_index tells which time an entry
/// belongs to. options follows sidereon_geometry_dop_at_epoch.
///
/// Safety: source must be a live reference; receiver_ecef_m must point to three
/// doubles; window must point to a SidereonGeometrySeriesWindow; options must
/// be NULL or point to a SidereonGeometryDopOptions with valid lists;
/// out_result must point to a handle pointer.
#[no_mangle]
pub unsafe extern "C" fn sidereon_geometry_dop_series(
    source: *const SidereonEphemerisSourceRef,
    receiver_ecef_m: *const f64,
    window: *const SidereonGeometrySeriesWindow,
    options: *const SidereonGeometryDopOptions,
    out_result: *mut *mut SidereonGeometryDopResult,
) -> SidereonStatus {
    const OP: &str = "sidereon_geometry_dop_series";
    clear_outputs!(
        [out_result],
        [source, receiver_ecef_m => 3, window, options],
        [crate::source_ranges(source)]
    );
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_result = c_try!(require_out(out_result, OP, "out_result"));
        let receiver = c_try!(read_vec3(OP, "receiver_ecef_m", receiver_ecef_m));
        let window = c_try!(series_window(OP, window));
        let mut request = c_try!(dop_request_from_c(OP, options));
        let points = c_try!(with_source(OP, source, |any| {
            let scan = request.scanned(OP, any)?;
            guard_dop(OP, || {
                sidereon_core::geometry::dop_series_with_limit(
                    any.observable(),
                    &scan,
                    request.explicit.as_deref(),
                    receiver,
                    (window.start_j2000_s, window.end_j2000_s),
                    window.step_seconds,
                    &request.options,
                    window.max_samples,
                )
            })
        }));
        write_boxed_handle(
            out_result,
            SidereonGeometryDopResult {
                points: points
                    .into_iter()
                    .map(|point| (point.step_index, point.geometry))
                    .collect(),
            },
        );
        SidereonStatus::Ok
    })
}

/// Copy the DOP values of all entries in the order of time.
///
/// Safety: result must be a live handle; out must point to len entries or be
/// NULL when len is 0; out_written and out_required must point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_geometry_dop_result_points(
    result: *const SidereonGeometryDopResult,
    out: *mut SidereonGeometryDopPoint,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_geometry_dop_result_points";
    clear_outputs!([out_written, out_required; out => len], [result]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let result = c_try!(require_ref(result, OP, "result"));
        let values: Vec<_> = result
            .points
            .iter()
            .map(|(step_index, point)| SidereonGeometryDopPoint {
                step_index: *step_index,
                satellite_count: point.satellites.len(),
                system_tdop_count: point.dop.system_tdops.len(),
                dop: dop_to_c(point.dop.clone()),
            })
            .collect();
        write_list(OP, &values, out, len, out_written, out_required)
    })
}

unsafe fn dop_result_point<'a>(
    fn_name: &str,
    result: *const SidereonGeometryDopResult,
    index: usize,
) -> Result<&'a DopAtEpoch, SidereonStatus> {
    let result: &'a SidereonGeometryDopResult = require_ref(result, fn_name, "result")?;
    result
        .points
        .get(index)
        .map(|(_, point)| point)
        .ok_or_else(|| {
            extra_invalid_arg(
                fn_name,
                format!(
                    "index {index} out of range ({} entries)",
                    result.points.len()
                ),
            )
        })
}

/// Copy the satellites that contributed to the entry with the zero-based index.
///
/// Safety: result must be a live handle; out must point to len entries or be
/// NULL when len is 0; out_written and out_required must point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_geometry_dop_result_satellites(
    result: *const SidereonGeometryDopResult,
    index: usize,
    out: *mut SidereonSatelliteToken,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_geometry_dop_result_satellites";
    clear_outputs!([out_written, out_required; out => len], [result]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let point = c_try!(dop_result_point(OP, result, index));
        let values: Vec<_> = point
            .satellites
            .iter()
            .copied()
            .map(satellite_token)
            .collect();
        write_list(OP, &values, out, len, out_written, out_required)
    })
}

/// Copy the time DOP of each system for the entry with the zero-based index.
/// The list has no entries where the DOP was formed with one receiver clock and
/// without systems.
///
/// Safety: result must be a live handle; out must point to len entries or be
/// NULL when len is 0; out_written and out_required must point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_geometry_dop_result_system_tdops(
    result: *const SidereonGeometryDopResult,
    index: usize,
    out: *mut SidereonSppSystemTdop,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_geometry_dop_result_system_tdops";
    clear_outputs!([out_written, out_required; out => len], [result]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let point = c_try!(dop_result_point(OP, result, index));
        let values: Vec<_> = point
            .dop
            .system_tdops
            .iter()
            .map(|&(system, tdop)| SidereonSppSystemTdop {
                system: gnss_system_to_c(system),
                tdop,
            })
            .collect();
        write_list(OP, &values, out, len, out_written, out_required)
    })
}

/// Release a DOP result. NULL is a no-op.
///
/// Safety: result must be NULL or a live handle, released once.
#[no_mangle]
pub unsafe extern "C" fn sidereon_geometry_dop_result_free(result: *mut SidereonGeometryDopResult) {
    ffi_boundary("sidereon_geometry_dop_result_free", (), || {
        free_boxed(result);
    });
}

fn require_finite(fn_name: &str, arg_name: &str, values: &[f64]) -> Result<(), SidereonStatus> {
    if values.iter().all(|value| value.is_finite()) {
        Ok(())
    } else {
        Err(extra_invalid_arg(
            fn_name,
            format!("{arg_name} must be finite"),
        ))
    }
}

/// Distance of a satellite and a receiver with the first-order Earth rotation
/// term, metres: the distance plus rotation_rate_rad_s times (x_s y_r - y_s
/// x_r) over speed_of_light_m_s. The two constants are read where the pointers
/// are not NULL; without them the engine takes the WGS84 rotation rate and the
/// speed of light.
///
/// Safety: both positions must point to three doubles; rotation_rate_rad_s and
/// speed_of_light_m_s must each be NULL or point to a double; out_range_m must
/// point to a double.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sagnac_range_m(
    satellite_ecef_m: *const f64,
    receiver_ecef_m: *const f64,
    rotation_rate_rad_s: *const f64,
    speed_of_light_m_s: *const f64,
    out_range_m: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_sagnac_range_m";
    clear_outputs!(
        [out_range_m],
        [satellite_ecef_m => 3, receiver_ecef_m => 3, rotation_rate_rad_s, speed_of_light_m_s]
    );
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_range_m, OP, "out_range_m"));
        let satellite = c_try!(read_vec3(OP, "satellite_ecef_m", satellite_ecef_m));
        let receiver = c_try!(read_vec3(OP, "receiver_ecef_m", receiver_ecef_m));
        c_try!(require_finite(OP, "satellite_ecef_m", &satellite));
        c_try!(require_finite(OP, "receiver_ecef_m", &receiver));
        let rate = rotation_rate_rad_s
            .as_ref()
            .copied()
            .unwrap_or(sidereon_core::constants::OMEGA_E_DOT_RAD_S);
        let light = speed_of_light_m_s
            .as_ref()
            .copied()
            .unwrap_or(sidereon_core::constants::C_M_S);
        c_try!(require_finite(OP, "rotation_rate_rad_s", &[rate]));
        if !(light.is_finite() && light > 0.0) {
            return extra_invalid_arg(OP, "speed_of_light_m_s must be finite and positive");
        }
        *out = sidereon_core::geometry::sagnac_range_first_order_m_with_rate(
            satellite, receiver, rate, light,
        );
        SidereonStatus::Ok
    })
}

/// Turn a satellite position from the Earth-fixed frame of the transmission
/// into the one of the reception: by the angle that Earth rotates in
/// signal_flight_time_s about the Z axis. rotation_rate_rad_s may be NULL for
/// the WGS84 rate.
///
/// Safety: position_ecef_m must point to three doubles; rotation_rate_rad_s
/// must be NULL or point to a double; out_position_ecef_m must point to three
/// doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sagnac_rotate_ecef_m(
    position_ecef_m: *const f64,
    signal_flight_time_s: f64,
    rotation_rate_rad_s: *const f64,
    out_position_ecef_m: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_sagnac_rotate_ecef_m";
    clear_outputs!(
        [out_position_ecef_m => 3],
        [position_ecef_m => 3, rotation_rate_rad_s]
    );
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(require_out_array(
            out_position_ecef_m,
            3,
            OP,
            "out_position_ecef_m"
        ));
        let position = c_try!(read_vec3(OP, "position_ecef_m", position_ecef_m));
        let rate = rotation_rate_rad_s
            .as_ref()
            .copied()
            .unwrap_or(sidereon_core::constants::OMEGA_E_DOT_RAD_S);
        c_try!(require_finite(OP, "position_ecef_m", &position));
        c_try!(require_finite(
            OP,
            "signal_flight_time_s",
            &[signal_flight_time_s]
        ));
        c_try!(require_finite(OP, "rotation_rate_rad_s", &[rate]));
        let rotated = sidereon_core::geometry::sagnac_rotate_ecef_m_with_rate(
            position,
            signal_flight_time_s,
            rate,
        );
        ptr::copy_nonoverlapping(rotated.as_ptr(), out_position_ecef_m, 3);
        SidereonStatus::Ok
    })
}

/// Evaluate satellite states over any ephemeris source, one stated time for
/// each satellite. The outputs follow sidereon_sp3_observable_states_at_j2000_s.
///
/// Safety: source must be a live reference; satellites and epochs_j2000_s must
/// point to count entries; the output arrays must hold count entries,
/// out_positions_ecef_m three times as many.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_observable_states_at_j2000_s_with_source(
    source: *const SidereonEphemerisSourceRef,
    satellites: *const *const c_char,
    epochs_j2000_s: *const f64,
    count: usize,
    out_positions_ecef_m: *mut f64,
    out_clocks_s: *mut f64,
    out_has_clocks_s: *mut bool,
    out_element_statuses: *mut SidereonObservableStateElementStatus,
    out_result_statuses: *mut SidereonStatus,
) -> SidereonStatus {
    const OP: &str = "sidereon_observable_states_at_j2000_s_with_source";
    crate::engine_error::observables_error_operation_boundary(OP, SidereonStatus::Panic, || {
        with_source(OP, source, |any| {
            Ok(observable_states_at_j2000_s_common(
                OP,
                any.observable(),
                satellites,
                epochs_j2000_s,
                count,
                out_positions_ecef_m,
                out_clocks_s,
                out_has_clocks_s,
                out_element_statuses,
                out_result_statuses,
            ))
        })
        .unwrap_or_else(|status| {
            reset_observable_state_outputs(
                count,
                out_positions_ecef_m,
                out_clocks_s,
                out_has_clocks_s,
                out_element_statuses,
                out_result_statuses,
            );
            status
        })
    })
}

/// Evaluate satellite states over any ephemeris source at one time. The outputs
/// follow sidereon_sp3_observable_states_at_shared_j2000_s.
///
/// Safety: source must be a live reference; satellites must point to
/// satellite_count tokens; the output arrays must hold satellite_count entries,
/// out_positions_ecef_m three times as many.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_observable_states_at_shared_j2000_s_with_source(
    source: *const SidereonEphemerisSourceRef,
    satellites: *const *const c_char,
    satellite_count: usize,
    epoch_j2000_s: f64,
    out_positions_ecef_m: *mut f64,
    out_clocks_s: *mut f64,
    out_has_clocks_s: *mut bool,
    out_element_statuses: *mut SidereonObservableStateElementStatus,
    out_result_statuses: *mut SidereonStatus,
) -> SidereonStatus {
    const OP: &str = "sidereon_observable_states_at_shared_j2000_s_with_source";
    crate::engine_error::observables_error_operation_boundary(OP, SidereonStatus::Panic, || {
        with_source(OP, source, |any| {
            Ok(observable_states_at_shared_j2000_s_common(
                OP,
                any.observable(),
                satellites,
                satellite_count,
                epoch_j2000_s,
                out_positions_ecef_m,
                out_clocks_s,
                out_has_clocks_s,
                out_element_statuses,
                out_result_statuses,
            ))
        })
        .unwrap_or_else(|status| {
            reset_observable_state_outputs(
                satellite_count,
                out_positions_ecef_m,
                out_clocks_s,
                out_has_clocks_s,
                out_element_statuses,
                out_result_statuses,
            );
            status
        })
    })
}

/// Evaluate satellite states at the times of transmission, with their clocks
/// and the delays of the atmosphere, over any ephemeris source. The options and
/// outputs follow sidereon_sp3_emission_media_batch_at_j2000_s_v2.
///
/// Safety: source must be a live reference; satellites and
/// emission_epochs_j2000_s must point to count entries; receiver_ecef_m must
/// point to three doubles; options must be NULL or point to a
/// SidereonEmissionMediaOptionsV2; the output arrays must hold count entries,
/// out_positions_ecef_m three times as many.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_emission_media_batch_with_source(
    source: *const SidereonEphemerisSourceRef,
    satellites: *const *const c_char,
    emission_epochs_j2000_s: *const f64,
    count: usize,
    receiver_ecef_m: *const f64,
    options: *const SidereonEmissionMediaOptionsV2,
    out_positions_ecef_m: *mut f64,
    out_has_positions: *mut bool,
    out_clocks_s: *mut f64,
    out_has_clocks_s: *mut bool,
    out_ionosphere_slant_delays_m: *mut f64,
    out_has_ionosphere_slant_delays_m: *mut bool,
    out_troposphere_delays_m: *mut f64,
    out_has_troposphere_delays_m: *mut bool,
    out_statuses: *mut SidereonEmissionMediaStatus,
    out_result_statuses: *mut SidereonStatus,
) -> SidereonStatus {
    const OP: &str = "sidereon_emission_media_batch_with_source";
    crate::engine_error::observables_error_operation_boundary(OP, SidereonStatus::Panic, || {
        with_source(OP, source, |any| {
            Ok(crate::observables::emission_media_batch_v2_common(
                OP,
                any.observable(),
                satellites,
                emission_epochs_j2000_s,
                count,
                receiver_ecef_m,
                options,
                out_positions_ecef_m,
                out_has_positions,
                out_clocks_s,
                out_has_clocks_s,
                out_ionosphere_slant_delays_m,
                out_has_ionosphere_slant_delays_m,
                out_troposphere_delays_m,
                out_has_troposphere_delays_m,
                out_statuses,
                out_result_statuses,
            ))
        })
        .unwrap_or_else(|status| {
            crate::observables::reset_emission_media_outputs(
                count,
                out_positions_ecef_m,
                out_has_positions,
                out_clocks_s,
                out_has_clocks_s,
                out_ionosphere_slant_delays_m,
                out_has_ionosphere_slant_delays_m,
                out_troposphere_delays_m,
                out_has_troposphere_delays_m,
                out_statuses,
                out_result_statuses,
            );
            status
        })
    })
}

fn media_corrections_to_c(
    media: sidereon_core::observables::AppliedMediaCorrections,
) -> SidereonAppliedMediaCorrections {
    SidereonAppliedMediaCorrections {
        troposphere_m: media.troposphere_m,
        ionosphere_m: media.ionosphere_m,
        total_m: media.total_m,
    }
}

/// Evaluate the delays of the atmosphere for a stated direction: the selected
/// troposphere, then the ionosphere on options.carrier_hz. Both are zero with
/// options NULL. options.min_elevation_enabled belongs to batches and is
/// refused here.
///
/// Safety: options must be NULL or point to a SidereonEmissionMediaOptionsV2;
/// out_corrections must point to a SidereonAppliedMediaCorrections.
#[no_mangle]
pub unsafe extern "C" fn sidereon_observable_media_corrections(
    receiver: SidereonGeodetic,
    elevation_rad: f64,
    azimuth_rad: f64,
    t_rx_j2000_s: f64,
    options: *const SidereonEmissionMediaOptionsV2,
    out_corrections: *mut SidereonAppliedMediaCorrections,
) -> SidereonStatus {
    const OP: &str = "sidereon_observable_media_corrections";
    clear_outputs!([out_corrections], [options]);
    crate::engine_error::observables_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_corrections, OP, "out_corrections"));
        let receiver = c_try!(geodetic_to_wgs84(OP, "receiver", receiver));
        let options = c_try!(crate::observables::emission_media_options_v2_from_c(
            OP, options
        ));
        if options.min_elevation_rad.is_some() {
            return extra_invalid_arg(
                OP,
                "options.min_elevation_enabled is not read for a stated direction",
            );
        }
        match sidereon_core::observables::observable_media_corrections(
            receiver,
            elevation_rad,
            azimuth_rad,
            t_rx_j2000_s,
            options.carrier_hz,
            options.media,
        ) {
            Ok(media) => {
                *out = media_corrections_to_c(media);
                SidereonStatus::Ok
            }
            Err(err) => map_observables_error(OP, err),
        }
    })
}

/// Predict the ranges of many requests over any ephemeris source. The outputs
/// follow sidereon_sp3_predict_ranges. extrapolate also predicts from an
/// interpolated product where reception and transmission both lie outside the
/// records of the satellite, which is refused otherwise.
///
/// Safety: source must be a live reference; requests must point to count
/// entries; options must be NULL or point to a SidereonObservablesOptions; out
/// must hold count entries.
#[no_mangle]
pub unsafe extern "C" fn sidereon_predict_ranges_with_source(
    source: *const SidereonEphemerisSourceRef,
    requests: *const SidereonRangePredictionRequest,
    count: usize,
    options: *const SidereonObservablesOptions,
    extrapolate: bool,
    out: *mut SidereonRangePrediction,
) -> SidereonStatus {
    const OP: &str = "sidereon_predict_ranges_with_source";
    clear_outputs!(
        [out => count],
        [source, requests => count, options],
        [crate::source_ranges(source)]
    );
    crate::engine_error::observables_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let raw = c_try!(require_slice(requests, count, OP, "requests"));
        c_try!(require_out_array(out, count, OP, "out"));
        let options = c_try!(predict_options_from_c(OP, options)).with_extrapolate(extrapolate);
        let requests = c_try!(range_prediction_requests_from_c(OP, raw));
        let mut results = vec![zero_range_prediction_core(); count];
        c_try!(with_source(OP, source, |any| {
            observables_predict_ranges(any.observable(), &requests, options, &mut results)
                .map_err(|err| map_observables_error(OP, err))
        }));
        for (index, prediction) in results.iter().enumerate() {
            out.add(index).write(range_prediction_to_c(prediction));
        }
        SidereonStatus::Ok
    })
}

/// Predict the ranges of many requests with the delays of the atmosphere, over
/// any ephemeris source. The first request that fails fails the call.
/// extrapolate follows sidereon_predict_ranges_with_source.
///
/// Safety: source must be a live reference; requests must point to count
/// entries; options must be NULL or point to a SidereonMediaPredictOptionsV1;
/// out must hold count entries.
#[no_mangle]
pub unsafe extern "C" fn sidereon_predict_ranges_with_media(
    source: *const SidereonEphemerisSourceRef,
    requests: *const SidereonRangePredictionRequest,
    count: usize,
    options: *const SidereonMediaPredictOptionsV1,
    extrapolate: bool,
    out: *mut SidereonMediaRangePrediction,
) -> SidereonStatus {
    const OP: &str = "sidereon_predict_ranges_with_media";
    clear_outputs!(
        [out => count],
        [source, requests => count, options],
        [crate::source_ranges(source), crate::media_ranges(options)]
    );
    crate::engine_error::observables_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let raw = c_try!(require_slice(requests, count, OP, "requests"));
        c_try!(require_out_array(out, count, OP, "out"));
        let mut options = c_try!(crate::observables::media_predict_options_from_c(
            OP, options
        ));
        options.prediction = options.prediction.with_extrapolate(extrapolate);
        let requests = c_try!(range_prediction_requests_from_c(OP, raw));
        let mut results = vec![
            sidereon_core::observables::MediaRangePrediction {
                prediction: zero_range_prediction_core(),
                range_m: 0.0,
                media: Default::default(),
            };
            count
        ];
        c_try!(with_source(OP, source, |any| {
            sidereon_core::observables::predict_ranges_with_media(
                any.observable(),
                &requests,
                options,
                &mut results,
            )
            .map_err(|err| map_observables_error(OP, err))
        }));
        for (index, prediction) in results.iter().enumerate() {
            out.add(index).write(SidereonMediaRangePrediction {
                prediction: range_prediction_to_c(&prediction.prediction),
                range_m: prediction.range_m,
                media: media_corrections_to_c(prediction.media),
            });
        }
        SidereonStatus::Ok
    })
}

/// Place the transmission of a measured pseudorange and evaluate the satellite
/// there, over any ephemeris source, as the positioning functions do.
///
/// A pseudorange that is not a positive number is refused. A satellite without
/// a clock or a state returns SIDEREON_STATUS_SOLVE, and so does an
/// interpolated product where reception and transmission both lie outside the
/// records of the satellite, unless the product was read to extrapolate.
///
/// Safety: source must be a live reference; sat_id must be a null-terminated
/// token; receiver_ecef_m must point to three doubles; out_state must point to
/// a SidereonPseudorangeTransmitState.
#[no_mangle]
pub unsafe extern "C" fn sidereon_pseudorange_transmit_state(
    source: *const SidereonEphemerisSourceRef,
    sat_id: *const c_char,
    receiver_ecef_m: *const f64,
    t_rx_j2000_s: f64,
    pseudorange_m: f64,
    sagnac: bool,
    out_state: *mut SidereonPseudorangeTransmitState,
) -> SidereonStatus {
    const OP: &str = "sidereon_pseudorange_transmit_state";
    clear_outputs!(
        [out_state],
        [source, receiver_ecef_m => 3],
        [
            crate::source_ranges(source),
            crate::text_ranges(crate::MAX_SATELLITE_TOKEN_BYTES, [sat_id])
        ]
    );
    crate::engine_error::observables_error_operation_boundary(OP, SidereonStatus::Panic, || {
        use sidereon_core::observables as core;
        let out = c_try!(require_out(out_state, OP, "out_state"));
        let satellite = c_try!(parse_satellite_token(OP, sat_id));
        let receiver = c_try!(read_vec3(OP, "receiver_ecef_m", receiver_ecef_m));
        *out = c_try!(with_source(OP, source, |any| {
            let source = any.observable();
            let placed = (|| {
                let t_tx = core::pseudorange_transmit_epoch_j2000_s(
                    source,
                    satellite,
                    t_rx_j2000_s,
                    pseudorange_m,
                )?;
                let state = core::pseudorange_transmit_satellite_state(
                    source,
                    satellite,
                    receiver,
                    t_rx_j2000_s,
                    t_tx,
                    sagnac,
                )?;
                let geometry = core::pseudorange_transmit_geometry(
                    source,
                    satellite,
                    receiver,
                    t_rx_j2000_s,
                    t_tx,
                    sagnac,
                )?;
                Ok((state, geometry))
            })();
            let (state, geometry) = placed.map_err(|err| map_observables_error(OP, err))?;
            Ok(SidereonPseudorangeTransmitState {
                clock_epoch_j2000_s: core::pseudorange_clock_epoch_j2000_s(
                    t_rx_j2000_s,
                    pseudorange_m,
                ),
                transmit_time_j2000_s: state.transmit_time_j2000_s,
                signal_flight_time_s: state.signal_flight_time_s,
                transmit_offset_us: state.transmit_offset_us,
                has_clock_s: state.clock_s.is_some(),
                clock_s: state.clock_s.unwrap_or(0.0),
                position_ecef_m: state.transmit_position_ecef_m,
                velocity_m_s: state.velocity_m_s,
                geometric_range_m: state.geometric_range_m,
                los_unit: state.los_unit,
                elevation_deg: geometry.elevation_deg,
                azimuth_deg: geometry.azimuth_deg,
            })
        }));
        SidereonStatus::Ok
    })
}
