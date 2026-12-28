use super::*;
use crate::engine_error::engine_error_operation_boundary;

/// A built-once fleet of already-initialized SGP4 satellites for repeated batch
/// operations. Opaque to C. Build it once with
/// sidereon_satellite_constellation_build from parsed TLE handles, then call
/// sidereon_satellite_constellation_propagate / _visible / _look_angle_arcs /
/// _ground_tracks / _passes as often as you like: it owns its satellites and
/// borrows them on each call, so the same constellation drives a live scene
/// across frames with no re-parse. Release with
/// sidereon_satellite_constellation_free. This is the C form of the WASM
/// Constellation and Elixir Sidereon.Constellation. It does no parsing or I/O:
/// TLE text becomes satellites at the sidereon_tle_load / sidereon_parse_tle_file
/// boundary; the constellation only batches the core geometry over the satellites
/// it was handed. The input order is the fleet order (the leading axis of every
/// batch result and the satellite_index of every pass).
pub struct SidereonSatelliteConstellation {
    pub(crate) satellites: Vec<Satellite>,
    pub(crate) ids: Vec<String>,
}

/// Per-satellite topocentric look-angle arcs over a fleet. Opaque to C. Create
/// with sidereon_satellite_constellation_look_angle_arcs and release with
/// sidereon_satellite_constellation_look_angles_free. Element i is satellite i's
/// arc, in fleet order. A failed arc keeps the legacy empty row and is available
/// as a typed payload through the indexed error accessor.
pub struct SidereonSatelliteConstellationLookAngles {
    pub(crate) inner: Vec<Vec<LookAngle>>,
    pub(crate) degraded: Vec<Option<sidereon_core::astro::time::DegradeReason>>,
    pub(crate) errors: Vec<Option<serde_json::Value>>,
}

/// Per-satellite sub-satellite (ground-track) arcs over a fleet. Opaque to C.
/// Create with sidereon_satellite_constellation_ground_tracks and release with
/// sidereon_satellite_constellation_ground_tracks_free. Element i is satellite
/// i's track, in fleet order. A failed track keeps the legacy empty row and is
/// available as a typed payload through the indexed error accessor.
pub struct SidereonSatelliteConstellationGroundTracks {
    pub(crate) inner: Vec<Vec<Wgs84Geodetic>>,
    pub(crate) errors: Vec<Option<serde_json::Value>>,
}

/// Flattened satellite passes over a fleet, each tagged with the fleet-order
/// satellite_index it belongs to. Opaque to C. Create with
/// sidereon_satellite_constellation_passes and release with
/// sidereon_satellite_constellation_passes_free.
pub struct SidereonSatelliteConstellationPasses {
    pub(crate) inner: Vec<SidereonFleetPass>,
    pub(crate) errors: Vec<Option<serde_json::Value>>,
}

/// One full-precision pass in a `sidereon_satellite_constellation_exact_passes`
/// result: the exact pass plus the fleet-order `satellite_index` of the
/// satellite it belongs to.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonFleetExactPass {
    /// Fleet-order index of the satellite this pass belongs to.
    pub satellite_index: usize,
    /// Full-precision pass geometry and event instants.
    pub pass: crate::tle::SidereonExactSatellitePass,
}

/// Flattened full-precision satellite passes over a fleet, each tagged with
/// the fleet-order `satellite_index` it belongs to. Opaque to C. Create with
/// `sidereon_satellite_constellation_exact_passes` and release with
/// `sidereon_satellite_constellation_exact_passes_free`.
pub struct SidereonSatelliteConstellationExactPasses {
    pub(crate) inner: Vec<(usize, ExactSatellitePass)>,
    pub(crate) degraded: Vec<Option<sidereon_core::astro::time::DegradeReason>>,
    pub(crate) errors: Vec<Option<serde_json::Value>>,
}

pub(crate) unsafe fn copy_constellation_error_payload(
    errors: &[Option<serde_json::Value>],
    satellite_index: usize,
    fn_name: &str,
    out_payload: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    let Some(error) = errors.get(satellite_index) else {
        set_last_error(format!(
            "{fn_name}: satellite_index {satellite_index} out of range"
        ));
        return SidereonStatus::InvalidArgument;
    };
    let Some(error) = error else {
        set_last_error(format!(
            "{fn_name}: satellite succeeded and has no error payload"
        ));
        return SidereonStatus::InvalidArgument;
    };
    let payload = match serde_json::to_vec(error) {
        Ok(payload) => payload,
        Err(error) => {
            set_last_error(format!("{fn_name}: could not serialize detail: {error}"));
            return SidereonStatus::Panic;
        }
    };
    c_try!(copy_prefix_to_c(
        fn_name,
        "out_payload",
        &payload,
        out_payload,
        len,
        out_written,
        out_required
    ));
    SidereonStatus::Ok
}

/// The refusal of a window that ends before it starts. It concerns every satellite
/// of the call.
pub(crate) const REVERSED_PASS_WINDOW: PassError = PassError::InvalidInput {
    field: "end_time",
    reason: "before start_time",
};

/// One pass in a sidereon_satellite_constellation_passes result: the pass
/// geometry plus the fleet-order satellite_index of the satellite it belongs to
/// (map that index to your own per-satellite metadata).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonFleetPass {
    /// Fleet-order index of the satellite this pass belongs to.
    pub satellite_index: usize,
    /// The pass geometry.
    pub pass: SidereonSatellitePass,
}

/// Build a satellite constellation from already-parsed TLE handles for repeated
/// batch operations. tles is an array of count live TLE handle pointers (each
/// carrying its own opsmode from sidereon_tle_load); the handles are borrowed,
/// not consumed, so the caller still owns and must free each one. Each
/// satellite's TLE-recorded NORAD catalog number is captured as its id (the id
/// reported by sidereon_satellite_constellation_visible), and the input order is
/// preserved as the fleet order. On success writes a newly owned handle to
/// *out_constellation. Release it with sidereon_satellite_constellation_free.
///
/// Safety: tles must point to count live TLE handle pointers; out_constellation
/// must point to handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_constellation_build(
    tles: *const *const SidereonTle,
    count: usize,
    out_constellation: *mut *mut SidereonSatelliteConstellation,
) -> SidereonStatus {
    clear_outputs!([out_constellation], [tles => count], [crate::pointee_ranges(tles, count)]);
    ffi_boundary(
        "sidereon_satellite_constellation_build",
        SidereonStatus::Panic,
        || {
            let out_constellation = c_try!(require_out(
                out_constellation,
                "sidereon_satellite_constellation_build",
                "out_constellation"
            ));
            *out_constellation = ptr::null_mut();
            let tle_ptrs = c_try!(require_slice(
                tles,
                count,
                "sidereon_satellite_constellation_build",
                "tles"
            ));
            let mut satellites = Vec::with_capacity(tle_ptrs.len());
            let mut ids = Vec::with_capacity(tle_ptrs.len());
            for (idx, tle_ptr) in tle_ptrs.iter().enumerate() {
                let tle = c_try!(require_ref(
                    *tle_ptr,
                    "sidereon_satellite_constellation_build",
                    &format!("tles[{idx}]")
                ));
                satellites.push(tle.satellite.clone());
                ids.push(tle.elements.catalog_number.clone());
            }
            write_boxed_handle(
                out_constellation,
                SidereonSatelliteConstellation { satellites, ids },
            );
            SidereonStatus::Ok
        },
    )
}

/// Write the number of satellites in a constellation to *out_count (the leading
/// axis of every batch result).
///
/// Safety: constellation must be a live handle; out_count must point to a size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_constellation_satellite_count(
    constellation: *const SidereonSatelliteConstellation,
    out_count: *mut usize,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_satellite_constellation_satellite_count",
        SidereonStatus::Panic,
        || {
            let out_count = c_try!(require_out(
                out_count,
                "sidereon_satellite_constellation_satellite_count",
                "out_count"
            ));
            *out_count = 0;
            let constellation = c_try!(require_ref(
                constellation,
                "sidereon_satellite_constellation_satellite_count",
                "constellation"
            ));
            *out_count = constellation.satellites.len();
            SidereonStatus::Ok
        },
    )
}

/// Copy the NORAD catalog number of the satellite at index into buf as a
/// null-terminated string. Always writes the required buffer size (including the
/// terminator) to *out_required; pass buf NULL with len 0 to query it. If len is
/// nonzero but smaller than out_required, returns InvalidArgument and leaves buf
/// null-terminated (empty) when len is positive. An out-of-range index returns
/// InvalidArgument.
///
/// Safety: constellation must be a live handle; buf must point to at least len
/// writable bytes or be NULL when len is 0; out_required must point to a size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_constellation_catalog_number(
    constellation: *const SidereonSatelliteConstellation,
    index: usize,
    buf: *mut c_char,
    len: usize,
    out_required: *mut usize,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_satellite_constellation_catalog_number",
        SidereonStatus::Panic,
        || {
            let out_required = c_try!(require_out(
                out_required,
                "sidereon_satellite_constellation_catalog_number",
                "out_required"
            ));
            *out_required = 0;
            if !buf.is_null() && len > 0 {
                *buf = 0;
            }
            let constellation = c_try!(require_ref(
                constellation,
                "sidereon_satellite_constellation_catalog_number",
                "constellation"
            ));
            let id = match constellation.ids.get(index) {
                Some(id) => id.as_bytes(),
                None => {
                    set_last_error(format!(
                        "sidereon_satellite_constellation_catalog_number: index {index} out of range ({} satellites)",
                        constellation.ids.len()
                    ));
                    return SidereonStatus::InvalidArgument;
                }
            };
            let required = id.len() + 1;
            *out_required = required;
            if buf.is_null() {
                if len == 0 {
                    return SidereonStatus::Ok;
                }
                set_last_error(
                    "sidereon_satellite_constellation_catalog_number: null buf".to_string(),
                );
                return SidereonStatus::NullPointer;
            }
            if len < required {
                set_last_error(format!(
                    "sidereon_satellite_constellation_catalog_number: buf needs room for {required} bytes"
                ));
                return SidereonStatus::InvalidArgument;
            }
            ptr::copy_nonoverlapping(id.as_ptr().cast::<c_char>(), buf, id.len());
            *buf.add(id.len()) = 0;
            SidereonStatus::Ok
        },
    )
}

/// Propagate the whole constellation over a shared UTC unix-microsecond epoch
/// grid, borrowing it (not consumed, so the same constellation drives every
/// frame). When parallel is true the engine's rayon batch path is used. Element
/// (i, j) of the result is satellite i propagated to epoch j, bit-for-bit
/// identical to the per-satellite sidereon_tle_propagate path. On success writes
/// a newly owned batch handle to *out_batch. Release it with
/// sidereon_tle_batch_propagation_free, and read it back with the
/// sidereon_tle_batch_propagation_* accessors. Fails (naming the satellite index)
/// if any satellite fails to propagate.
///
/// Safety: constellation must be a live handle; epochs_unix_us must point to
/// epoch_count int64_t values; out_batch must point to handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_constellation_propagate(
    constellation: *const SidereonSatelliteConstellation,
    epochs_unix_us: *const i64,
    epoch_count: usize,
    parallel: bool,
    out_batch: *mut *mut SidereonTleBatchPropagation,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_satellite_constellation_propagate",
        SidereonStatus::Panic,
        || {
            let out_batch = c_try!(require_out(
                out_batch,
                "sidereon_satellite_constellation_propagate",
                "out_batch"
            ));
            *out_batch = ptr::null_mut();
            let constellation = c_try!(require_ref(
                constellation,
                "sidereon_satellite_constellation_propagate",
                "constellation"
            ));
            let instants = c_try!(unix_instants_from_c(
                "sidereon_satellite_constellation_propagate",
                epochs_unix_us,
                epoch_count,
            ));
            let epoch_count = instants.len();
            let results = if parallel {
                propagate_teme_batch_parallel(&constellation.satellites, &instants)
            } else {
                propagate_teme_batch_serial(&constellation.satellites, &instants)
            };
            let inner = c_try!(unwrap_prediction_batch(
                "sidereon_satellite_constellation_propagate",
                results
            ));
            write_boxed_handle(
                out_batch,
                SidereonTleBatchPropagation { epoch_count, inner },
            );
            SidereonStatus::Ok
        },
    )
}

/// Find the constellation satellites visible above min_elevation_deg from a
/// ground station at one UTC unix-microsecond instant, each with its catalog
/// number and topocentric az/el/range, sorted by elevation descending. The
/// constellation form of sidereon_visible_from_satellites. The error of a
/// satellite that cannot be computed ends the call. On success writes a newly owned
/// handle to *out_visible. Release it with sidereon_visible_list_free, and read
/// it back with the sidereon_visible_list_* accessors.
///
/// Safety: constellation must be a live handle; station must point to a
/// SidereonGroundStation; out_visible must point to handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_constellation_visible(
    constellation: *const SidereonSatelliteConstellation,
    station: *const SidereonGroundStation,
    epoch_unix_us: i64,
    min_elevation_deg: f64,
    out_visible: *mut *mut SidereonVisibleList,
) -> SidereonStatus {
    engine_error_operation_boundary(
        "sidereon_satellite_constellation_visible",
        SidereonStatus::Panic,
        || {
            let out_visible = c_try!(require_out(
                out_visible,
                "sidereon_satellite_constellation_visible",
                "out_visible"
            ));
            *out_visible = ptr::null_mut();
            let constellation = c_try!(require_ref(
                constellation,
                "sidereon_satellite_constellation_visible",
                "constellation"
            ));
            let station = c_try!(require_ref(
                station,
                "sidereon_satellite_constellation_visible",
                "station"
            ));
            let inner = c_try!(visible_from_satellites(
                &constellation.satellites,
                &constellation.ids,
                ground_station_from_c(station),
                UtcInstant::from_unix_microseconds(epoch_unix_us),
                min_elevation_deg,
            )
            .map_err(|err| map_pass_error("sidereon_satellite_constellation_visible", err)));
            write_boxed_handle(out_visible, SidereonVisibleList { inner });
            SidereonStatus::Ok
        },
    )
}

/// Compute topocentric az/el/range arcs from a ground station for every satellite
/// in the constellation over a shared UTC unix-microsecond epoch grid, in fleet
/// order. When parallel is true the engine's rayon batch path is used. A
/// satellite that fails to propagate yields an empty arc so the result stays
/// index-aligned with the constellation. On success writes a newly owned handle
/// to *out_arcs. Release it with
/// sidereon_satellite_constellation_look_angles_free.
///
/// Safety: constellation must be a live handle; station must point to a
/// SidereonGroundStation; epochs_unix_us must point to epoch_count int64_t
/// values; out_arcs must point to handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_constellation_look_angle_arcs(
    constellation: *const SidereonSatelliteConstellation,
    station: *const SidereonGroundStation,
    epochs_unix_us: *const i64,
    epoch_count: usize,
    parallel: bool,
    out_arcs: *mut *mut SidereonSatelliteConstellationLookAngles,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_satellite_constellation_look_angle_arcs",
        SidereonStatus::Panic,
        || {
            let out_arcs = c_try!(require_out(
                out_arcs,
                "sidereon_satellite_constellation_look_angle_arcs",
                "out_arcs"
            ));
            *out_arcs = ptr::null_mut();
            let constellation = c_try!(require_ref(
                constellation,
                "sidereon_satellite_constellation_look_angle_arcs",
                "constellation"
            ));
            let station = c_try!(require_ref(
                station,
                "sidereon_satellite_constellation_look_angle_arcs",
                "station"
            ));
            let instants = c_try!(unix_instants_from_c(
                "sidereon_satellite_constellation_look_angle_arcs",
                epochs_unix_us,
                epoch_count,
            ));
            let ground_station = ground_station_from_c(station);
            let results = if parallel {
                look_angle_batch_parallel(&constellation.satellites, ground_station, &instants)
            } else {
                look_angle_batch_serial(&constellation.satellites, ground_station, &instants)
            };
            // A per-satellite failure becomes an empty arc, keeping the result
            // index-aligned with the fleet (the WASM/Elixir contract).
            let mut inner = Vec::with_capacity(results.len());
            let mut degraded = Vec::with_capacity(results.len());
            let mut errors = Vec::with_capacity(results.len());
            for arc in results {
                degraded.push(None);
                match arc {
                    Ok(arc) => {
                        inner.push(arc);
                        errors.push(None);
                    }
                    Err(error) => {
                        inner.push(Vec::new());
                        errors.push(Some(crate::tle::look_angle_error_value(&error)));
                    }
                }
            }
            write_boxed_handle(
                out_arcs,
                SidereonSatelliteConstellationLookAngles {
                    inner,
                    degraded,
                    errors,
                },
            );
            SidereonStatus::Ok
        },
    )
}

/// Compute topocentric az/el/range arcs from a ground station for every
/// satellite in the constellation over a shared grid of full-precision
/// scale-tagged instants (`SidereonClockEpoch`), in fleet order. `options` may
/// be NULL for strict UT1 validity. A satellite that fails to evaluate yields
/// an empty arc whose typed error is available through
/// `sidereon_satellite_constellation_look_angles_error_payload`. Release the
/// handle with `sidereon_satellite_constellation_look_angles_free`.
///
/// Safety: `constellation` must be a live handle; `station` must point to a
/// `SidereonGroundStation`; `instants` must point to `instant_count` entries
/// (or be NULL when `instant_count` is 0); `out_arcs` must point to handle
/// storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_constellation_look_angle_arcs_at_instants(
    constellation: *const SidereonSatelliteConstellation,
    station: *const SidereonGroundStation,
    instants: *const SidereonClockEpoch,
    instant_count: usize,
    parallel: bool,
    options: *const crate::tle::SidereonLookAngleOptionsV1,
    out_arcs: *mut *mut SidereonSatelliteConstellationLookAngles,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_constellation_look_angle_arcs_at_instants";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_arcs = c_try!(require_out(out_arcs, OP, "out_arcs"));
        *out_arcs = ptr::null_mut();
        let constellation = c_try!(require_ref(constellation, OP, "constellation"));
        let station = c_try!(require_ref(station, OP, "station"));
        let validity = c_try!(crate::tle::look_angle_options_v1_from_c(OP, options));
        let raw_instants = c_try!(require_slice(instants, instant_count, OP, "instants"));
        let mut core_instants = Vec::with_capacity(raw_instants.len());
        for (idx, epoch) in raw_instants.iter().enumerate() {
            core_instants.push(c_try!(crate::rinex_clock::clock_epoch_from_c(
                OP,
                &format!("instants[{idx}]"),
                epoch,
            )));
        }
        let ground_station = ground_station_from_c(station);
        let results = if parallel {
            look_angle_batch_at_instants_parallel_with_validity(
                &constellation.satellites,
                ground_station,
                &core_instants,
                validity,
            )
        } else {
            look_angle_batch_at_instants_serial_with_validity(
                &constellation.satellites,
                ground_station,
                &core_instants,
                validity,
            )
        };
        let mut inner = Vec::with_capacity(results.len());
        let mut degraded = Vec::with_capacity(results.len());
        let mut errors = Vec::with_capacity(results.len());
        for arc in results {
            match arc {
                Ok(validated) => {
                    inner.push(validated.value);
                    degraded.push(validated.degraded);
                    errors.push(None);
                }
                Err(error) => {
                    inner.push(Vec::new());
                    degraded.push(None);
                    errors.push(Some(crate::tle::look_angle_error_value(&error)));
                }
            }
        }
        write_boxed_handle(
            out_arcs,
            SidereonSatelliteConstellationLookAngles {
                inner,
                degraded,
                errors,
            },
        );
        SidereonStatus::Ok
    })
}

/// Report the UT1 degradation code (`SidereonUt1Degradation`) recorded for
/// `satellite_index` in a constellation look-angle result.
///
/// Safety: `arcs` must be a live handle; `out_degraded` must point to a `uint32_t`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_constellation_look_angles_ut1_degraded(
    arcs: *const SidereonSatelliteConstellationLookAngles,
    satellite_index: usize,
    out_degraded: *mut u32,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_constellation_look_angles_ut1_degraded";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out_degraded = c_try!(require_out(out_degraded, OP, "out_degraded"));
        *out_degraded = SidereonUt1Degradation::None as u32;
        let arcs = c_try!(require_ref(arcs, OP, "arcs"));
        let Some(degraded) = arcs.degraded.get(satellite_index) else {
            set_last_error(format!(
                "{OP}: satellite_index {satellite_index} out of range"
            ));
            return SidereonStatus::InvalidArgument;
        };
        *out_degraded = SidereonUt1Degradation::from_core(*degraded) as u32;
        SidereonStatus::Ok
    })
}

/// Write the number of satellites (arcs) in a constellation look-angle result to
/// *out_count.
///
/// Safety: arcs must be a live handle; out_count must point to a size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_constellation_look_angles_satellite_count(
    arcs: *const SidereonSatelliteConstellationLookAngles,
    out_count: *mut usize,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_satellite_constellation_look_angles_satellite_count",
        SidereonStatus::Panic,
        || {
            let out_count = c_try!(require_out(
                out_count,
                "sidereon_satellite_constellation_look_angles_satellite_count",
                "out_count"
            ));
            *out_count = 0;
            let arcs = c_try!(require_ref(
                arcs,
                "sidereon_satellite_constellation_look_angles_satellite_count",
                "arcs"
            ));
            *out_count = arcs.inner.len();
            SidereonStatus::Ok
        },
    )
}

/// Write the number of look angles in the arc of the satellite at index to
/// *out_len. An out-of-range index returns InvalidArgument. Use this to split the
/// flattened sidereon_satellite_constellation_look_angles_values output back into
/// per-satellite arcs (which may be ragged when a satellite failed).
///
/// Safety: arcs must be a live handle; out_len must point to a size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_constellation_look_angles_arc_len(
    arcs: *const SidereonSatelliteConstellationLookAngles,
    index: usize,
    out_len: *mut usize,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_satellite_constellation_look_angles_arc_len",
        SidereonStatus::Panic,
        || {
            let out_len = c_try!(require_out(
                out_len,
                "sidereon_satellite_constellation_look_angles_arc_len",
                "out_len"
            ));
            *out_len = 0;
            let arcs = c_try!(require_ref(
                arcs,
                "sidereon_satellite_constellation_look_angles_arc_len",
                "arcs"
            ));
            match arcs.inner.get(index) {
                Some(arc) => {
                    *out_len = arc.len();
                    SidereonStatus::Ok
                }
                None => {
                    set_last_error(format!(
                        "sidereon_satellite_constellation_look_angles_arc_len: index {index} out of range ({} satellites)",
                        arcs.inner.len()
                    ));
                    SidereonStatus::InvalidArgument
                }
            }
        },
    )
}

/// Copy the flattened satellite-major look-angle rows from a constellation
/// look-angle result. Rows are concatenated in fleet order; use
/// sidereon_satellite_constellation_look_angles_arc_len to recover per-satellite
/// boundaries. Uses the variable-length output contract documented at the top of
/// the header.
///
/// Safety: arcs must be a live handle; out must point to at least len writable
/// entries or be NULL when len is 0; out_written and out_required must point to
/// size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_constellation_look_angles_values(
    arcs: *const SidereonSatelliteConstellationLookAngles,
    out: *mut SidereonLookAngle,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [arcs]);
    ffi_boundary(
        "sidereon_satellite_constellation_look_angles_values",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_satellite_constellation_look_angles_values",
                out_written,
                out_required
            ));
            let arcs = c_try!(require_ref(
                arcs,
                "sidereon_satellite_constellation_look_angles_values",
                "arcs"
            ));
            c_try!(copy_flattened_rows_to_c(
                "sidereon_satellite_constellation_look_angles_values",
                &arcs.inner,
                look_angle_to_c,
                out,
                len,
                out_written,
                out_required,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Compute the per-satellite sub-satellite (ground-track) geodetic arcs for every
/// satellite in the constellation over a shared UTC unix-microsecond epoch grid,
/// in fleet order. A satellite that fails yields an empty track so the result
/// stays index-aligned with the constellation. On success writes a newly owned
/// handle to *out_tracks. Release it with
/// sidereon_satellite_constellation_ground_tracks_free.
///
/// Safety: constellation must be a live handle; epochs_unix_us must point to
/// epoch_count int64_t values; out_tracks must point to handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_constellation_ground_tracks(
    constellation: *const SidereonSatelliteConstellation,
    epochs_unix_us: *const i64,
    epoch_count: usize,
    out_tracks: *mut *mut SidereonSatelliteConstellationGroundTracks,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_satellite_constellation_ground_tracks",
        SidereonStatus::Panic,
        || {
            let out_tracks = c_try!(require_out(
                out_tracks,
                "sidereon_satellite_constellation_ground_tracks",
                "out_tracks"
            ));
            *out_tracks = ptr::null_mut();
            let constellation = c_try!(require_ref(
                constellation,
                "sidereon_satellite_constellation_ground_tracks",
                "constellation"
            ));
            let instants = c_try!(unix_instants_from_c(
                "sidereon_satellite_constellation_ground_tracks",
                epochs_unix_us,
                epoch_count,
            ));
            // Parallel core batch ground-track kernel; a per-satellite failure
            // becomes an empty track, keeping the result index-aligned with the
            // fleet while matching ground_track(sat, &instants) per satellite.
            let results = ground_track_batch_parallel(&constellation.satellites, &instants);
            let mut inner = Vec::with_capacity(results.len());
            let mut errors = Vec::with_capacity(results.len());
            for track in results {
                match track {
                    Ok(track) => {
                        inner.push(track);
                        errors.push(None);
                    }
                    Err(error) => {
                        inner.push(Vec::new());
                        errors.push(Some(crate::tle::look_angle_error_value(&error)));
                    }
                }
            }
            write_boxed_handle(
                out_tracks,
                SidereonSatelliteConstellationGroundTracks { inner, errors },
            );
            SidereonStatus::Ok
        },
    )
}

/// Write the number of satellites (tracks) in a constellation ground-track result
/// to *out_count.
///
/// Safety: tracks must be a live handle; out_count must point to a size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_constellation_ground_tracks_satellite_count(
    tracks: *const SidereonSatelliteConstellationGroundTracks,
    out_count: *mut usize,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_satellite_constellation_ground_tracks_satellite_count",
        SidereonStatus::Panic,
        || {
            let out_count = c_try!(require_out(
                out_count,
                "sidereon_satellite_constellation_ground_tracks_satellite_count",
                "out_count"
            ));
            *out_count = 0;
            let tracks = c_try!(require_ref(
                tracks,
                "sidereon_satellite_constellation_ground_tracks_satellite_count",
                "tracks"
            ));
            *out_count = tracks.inner.len();
            SidereonStatus::Ok
        },
    )
}

/// Write the number of points in the track of the satellite at index to
/// *out_len. An out-of-range index returns InvalidArgument. Use this to split the
/// flattened sidereon_satellite_constellation_ground_tracks_values output back
/// into per-satellite tracks (which may be ragged when a satellite failed).
///
/// Safety: tracks must be a live handle; out_len must point to a size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_constellation_ground_tracks_track_len(
    tracks: *const SidereonSatelliteConstellationGroundTracks,
    index: usize,
    out_len: *mut usize,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_satellite_constellation_ground_tracks_track_len",
        SidereonStatus::Panic,
        || {
            let out_len = c_try!(require_out(
                out_len,
                "sidereon_satellite_constellation_ground_tracks_track_len",
                "out_len"
            ));
            *out_len = 0;
            let tracks = c_try!(require_ref(
                tracks,
                "sidereon_satellite_constellation_ground_tracks_track_len",
                "tracks"
            ));
            match tracks.inner.get(index) {
                Some(track) => {
                    *out_len = track.len();
                    SidereonStatus::Ok
                }
                None => {
                    set_last_error(format!(
                        "sidereon_satellite_constellation_ground_tracks_track_len: index {index} out of range ({} satellites)",
                        tracks.inner.len()
                    ));
                    SidereonStatus::InvalidArgument
                }
            }
        },
    )
}

/// Copy the flattened satellite-major sub-satellite geodetic points from a
/// constellation ground-track result. Rows are concatenated in fleet order; use
/// sidereon_satellite_constellation_ground_tracks_track_len to recover
/// per-satellite boundaries. Uses the variable-length output contract documented
/// at the top of the header.
///
/// Safety: tracks must be a live handle; out must point to at least len writable
/// entries or be NULL when len is 0; out_written and out_required must point to
/// size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_constellation_ground_tracks_values(
    tracks: *const SidereonSatelliteConstellationGroundTracks,
    out: *mut SidereonGeodetic,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [tracks]);
    ffi_boundary(
        "sidereon_satellite_constellation_ground_tracks_values",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_satellite_constellation_ground_tracks_values",
                out_written,
                out_required
            ));
            let tracks = c_try!(require_ref(
                tracks,
                "sidereon_satellite_constellation_ground_tracks_values",
                "tracks"
            ));
            c_try!(copy_flattened_rows_to_c(
                "sidereon_satellite_constellation_ground_tracks_values",
                &tracks.inner,
                geodetic_to_c,
                out,
                len,
                out_written,
                out_required,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Find passes over a ground station within [start_unix_us, end_unix_us)
/// for every satellite in the constellation, flattened across the fleet: each
/// SidereonFleetPass carries the fleet-order satellite_index it belongs to.
/// options may be NULL for defaults. On success writes a newly owned handle to
/// *out_passes. Release it with sidereon_satellite_constellation_passes_free.
/// A window that ends before it starts is refused; one with equal ends holds no
/// pass. A satellite that fails to scan, one without an SGP4 state anywhere in the
/// window included, contributes no passes and records its typed error payload for
/// sidereon_satellite_constellation_passes_error_payload.
/// The field `time_tolerance_s` of the options says which dips and short passes a
/// search can miss.
/// A satellite whose search takes more than `1e8` sampling steps fails.
///
/// Safety: constellation must be a live handle; station must point to a
/// SidereonGroundStation; out_passes must point to handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_constellation_passes(
    constellation: *const SidereonSatelliteConstellation,
    station: *const SidereonGroundStation,
    start_unix_us: i64,
    end_unix_us: i64,
    options: *const SidereonPassFinderOptions,
    out_passes: *mut *mut SidereonSatelliteConstellationPasses,
) -> SidereonStatus {
    engine_error_operation_boundary(
        "sidereon_satellite_constellation_passes",
        SidereonStatus::Panic,
        || {
            let out_passes = c_try!(require_out(
                out_passes,
                "sidereon_satellite_constellation_passes",
                "out_passes"
            ));
            *out_passes = ptr::null_mut();
            if end_unix_us < start_unix_us {
                return map_pass_error(
                    "sidereon_satellite_constellation_passes",
                    REVERSED_PASS_WINDOW,
                );
            }
            let constellation = c_try!(require_ref(
                constellation,
                "sidereon_satellite_constellation_passes",
                "constellation"
            ));
            let station = c_try!(require_ref(
                station,
                "sidereon_satellite_constellation_passes",
                "station"
            ));
            let options = c_try!(pass_finder_options_from_c(
                "sidereon_satellite_constellation_passes",
                options
            ));
            let ground_station = ground_station_from_c(station);
            let start = UtcInstant::from_unix_microseconds(start_unix_us);
            let end = UtcInstant::from_unix_microseconds(end_unix_us);
            let mut inner = Vec::new();
            let mut errors = Vec::with_capacity(constellation.satellites.len());
            for (index, satellite) in constellation.satellites.iter().enumerate() {
                let passes =
                    match find_passes_for_satellite(satellite, ground_station, start, end, options)
                    {
                        Ok(passes) => {
                            errors.push(None);
                            passes
                        }
                        Err(error) => {
                            errors.push(Some(crate::pass_error_value(&error)));
                            continue;
                        }
                    };
                for pass in &passes {
                    inner.push(SidereonFleetPass {
                        satellite_index: index,
                        pass: satellite_pass_to_c(pass),
                    });
                }
            }
            write_boxed_handle(
                out_passes,
                SidereonSatelliteConstellationPasses { inner, errors },
            );
            SidereonStatus::Ok
        },
    )
}

/// Write the number of passes in a constellation pass result to *out_count.
///
/// Safety: passes must be a live handle; out_count must point to a size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_constellation_passes_count(
    passes: *const SidereonSatelliteConstellationPasses,
    out_count: *mut usize,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_satellite_constellation_passes_count",
        SidereonStatus::Panic,
        || {
            let out_count = c_try!(require_out(
                out_count,
                "sidereon_satellite_constellation_passes_count",
                "out_count"
            ));
            *out_count = 0;
            let passes = c_try!(require_ref(
                passes,
                "sidereon_satellite_constellation_passes_count",
                "passes"
            ));
            *out_count = passes.inner.len();
            SidereonStatus::Ok
        },
    )
}

/// Copy fleet pass rows. Uses the variable-length output contract documented at
/// the top of the header.
///
/// Safety: passes must be a live handle; out must point to at least len writable
/// entries or be NULL when len is 0; out_written and out_required must point to
/// size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_constellation_passes_values(
    passes: *const SidereonSatelliteConstellationPasses,
    out: *mut SidereonFleetPass,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [passes]);
    ffi_boundary(
        "sidereon_satellite_constellation_passes_values",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_satellite_constellation_passes_values",
                out_written,
                out_required
            ));
            let passes = c_try!(require_ref(
                passes,
                "sidereon_satellite_constellation_passes_values",
                "passes"
            ));
            c_try!(copy_prefix_to_c(
                "sidereon_satellite_constellation_passes_values",
                "out",
                &passes.inner,
                out,
                len,
                out_written,
                out_required,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Copy the complete typed error payload for a failed satellite look-angle arc.
/// Query the required byte count with a NULL output and zero capacity, then retry
/// with a caller buffer. A successful satellite or invalid index is rejected.
///
/// Safety: arcs must be a live handle; when `len` is nonzero, `out_payload` must
/// point to `len` writable bytes; both count outputs must be writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_constellation_look_angles_error_payload(
    arcs: *const SidereonSatelliteConstellationLookAngles,
    satellite_index: usize,
    out_payload: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_satellite_constellation_look_angles_error_payload";
    clear_outputs!([out_written, out_required; out_payload => len], [arcs]);
    ffi_boundary(FN_NAME, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(FN_NAME, out_written, out_required));
        let arcs = c_try!(require_ref(arcs, FN_NAME, "arcs"));
        copy_constellation_error_payload(
            &arcs.errors,
            satellite_index,
            FN_NAME,
            out_payload,
            len,
            out_written,
            out_required,
        )
    })
}

/// Copy the complete typed SGP4/transform error payload for a failed satellite
/// ground track, using the caller-buffer contract documented above.
///
/// Safety: tracks must be a live handle; when `len` is nonzero, `out_payload`
/// must point to `len` writable bytes; both count outputs must be writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_constellation_ground_tracks_error_payload(
    tracks: *const SidereonSatelliteConstellationGroundTracks,
    satellite_index: usize,
    out_payload: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_satellite_constellation_ground_tracks_error_payload";
    clear_outputs!([out_written, out_required; out_payload => len], [tracks]);
    ffi_boundary(FN_NAME, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(FN_NAME, out_written, out_required));
        let tracks = c_try!(require_ref(tracks, FN_NAME, "tracks"));
        copy_constellation_error_payload(
            &tracks.errors,
            satellite_index,
            FN_NAME,
            out_payload,
            len,
            out_written,
            out_required,
        )
    })
}

/// Copy the complete typed pass-search error payload for a satellite with a
/// failed scan, using the caller-buffer contract documented above.
///
/// Safety: passes must be a live handle; when `len` is nonzero, `out_payload`
/// must point to `len` writable bytes; both count outputs must be writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_constellation_passes_error_payload(
    passes: *const SidereonSatelliteConstellationPasses,
    satellite_index: usize,
    out_payload: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_satellite_constellation_passes_error_payload";
    clear_outputs!([out_written, out_required; out_payload => len], [passes]);
    ffi_boundary(FN_NAME, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(FN_NAME, out_written, out_required));
        let passes = c_try!(require_ref(passes, FN_NAME, "passes"));
        copy_constellation_error_payload(
            &passes.errors,
            satellite_index,
            FN_NAME,
            out_payload,
            len,
            out_written,
            out_required,
        )
    })
}

/// Release a satellite constellation handle. Null is a no-op. A non-null handle
/// must come from sidereon_satellite_constellation_build and must be freed
/// exactly once with this function. The TLE handles it was built from are
/// independent and unaffected.
///
/// Safety: constellation must be NULL or a live handle from
/// sidereon_satellite_constellation_build. Passing a handle after it has already
/// been freed is invalid.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_constellation_free(
    constellation: *mut SidereonSatelliteConstellation,
) {
    ffi_boundary("sidereon_satellite_constellation_free", (), || {
        free_boxed(constellation);
    });
}

/// Release a constellation look-angle result handle. Null is a no-op. A non-null
/// handle must come from sidereon_satellite_constellation_look_angle_arcs and
/// must be freed exactly once with this function.
///
/// Safety: arcs must be NULL or a live handle from
/// sidereon_satellite_constellation_look_angle_arcs. Passing a handle after it
/// has already been freed is invalid.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_constellation_look_angles_free(
    arcs: *mut SidereonSatelliteConstellationLookAngles,
) {
    ffi_boundary(
        "sidereon_satellite_constellation_look_angles_free",
        (),
        || {
            free_boxed(arcs);
        },
    );
}

/// Release a constellation ground-track result handle. Null is a no-op. A
/// non-null handle must come from sidereon_satellite_constellation_ground_tracks
/// and must be freed exactly once with this function.
///
/// Safety: tracks must be NULL or a live handle from
/// sidereon_satellite_constellation_ground_tracks. Passing a handle after it has
/// already been freed is invalid.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_constellation_ground_tracks_free(
    tracks: *mut SidereonSatelliteConstellationGroundTracks,
) {
    ffi_boundary(
        "sidereon_satellite_constellation_ground_tracks_free",
        (),
        || {
            free_boxed(tracks);
        },
    );
}

/// Release a constellation pass result handle. Null is a no-op. A non-null handle
/// must come from sidereon_satellite_constellation_passes and must be freed
/// exactly once with this function.
///
/// Safety: passes must be NULL or a live handle from
/// sidereon_satellite_constellation_passes. Passing a handle after it has already
/// been freed is invalid.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_constellation_passes_free(
    passes: *mut SidereonSatelliteConstellationPasses,
) {
    ffi_boundary("sidereon_satellite_constellation_passes_free", (), || {
        free_boxed(passes);
    });
}

/// Find full-precision satellite passes over a ground station within
/// `[start_unix_us, end_unix_us)` for every satellite in the constellation,
/// flattened across the fleet: each `SidereonFleetExactPass` carries the
/// fleet-order `satellite_index` it belongs to. `options` may be NULL for
/// strict defaults. A window that ends before it starts is refused; one with
/// equal ends holds no pass. A satellite that fails to scan, one without an SGP4
/// state anywhere in the window included, contributes no passes and records its
/// typed error payload for
/// `sidereon_satellite_constellation_exact_passes_error_payload`. Release the
/// handle with `sidereon_satellite_constellation_exact_passes_free`.
/// The field `time_tolerance_s` of the options says which dips and short passes a
/// search can miss.
/// A satellite whose search takes more than `1e8` sampling steps fails.
///
/// Safety: `constellation` must be a live handle; `station` must point to a
/// `SidereonGroundStation`; `out_passes` must point to handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_constellation_exact_passes(
    constellation: *const SidereonSatelliteConstellation,
    station: *const SidereonGroundStation,
    start_unix_us: i64,
    end_unix_us: i64,
    options: *const crate::tle::SidereonExactPassOptionsV1,
    out_passes: *mut *mut SidereonSatelliteConstellationExactPasses,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_constellation_exact_passes";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_passes = c_try!(require_out(out_passes, OP, "out_passes"));
        *out_passes = ptr::null_mut();
        if end_unix_us < start_unix_us {
            return map_pass_error(OP, REVERSED_PASS_WINDOW);
        }
        let constellation = c_try!(require_ref(constellation, OP, "constellation"));
        let station = c_try!(require_ref(station, OP, "station"));
        let (core_options, validity) =
            c_try!(crate::tle::exact_pass_options_v1_from_c(OP, options));
        let ground_station = ground_station_from_c(station);
        let start = UtcInstant::from_unix_microseconds(start_unix_us);
        let end = UtcInstant::from_unix_microseconds(end_unix_us);
        let mut inner = Vec::new();
        let mut degraded = Vec::with_capacity(constellation.satellites.len());
        let mut errors = Vec::with_capacity(constellation.satellites.len());
        for (index, satellite) in constellation.satellites.iter().enumerate() {
            match find_exact_passes_for_satellite_with_validity(
                satellite,
                ground_station,
                start,
                end,
                core_options,
                validity,
            ) {
                Ok(validated) => {
                    degraded.push(validated.degraded);
                    errors.push(None);
                    for pass in validated.value {
                        inner.push((index, pass));
                    }
                }
                Err(error) => {
                    degraded.push(None);
                    errors.push(Some(crate::pass_error_value(&error)));
                }
            }
        }
        write_boxed_handle(
            out_passes,
            SidereonSatelliteConstellationExactPasses {
                inner,
                degraded,
                errors,
            },
        );
        SidereonStatus::Ok
    })
}

/// Write the number of exact passes in a constellation pass handle to `*out_count`.
///
/// Safety: `passes` must be a live handle; `out_count` must point to a `size_t`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_constellation_exact_passes_count(
    passes: *const SidereonSatelliteConstellationExactPasses,
    out_count: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_constellation_exact_passes_count";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out_count = c_try!(require_out(out_count, OP, "out_count"));
        *out_count = 0;
        let passes = c_try!(require_ref(passes, OP, "passes"));
        *out_count = passes.inner.len();
        SidereonStatus::Ok
    })
}

/// Copy flattened fleet exact-pass rows. Uses the variable-length output contract.
///
/// Safety: `passes` must be a live handle; `out` must point to `len` writable
/// entries or be NULL when `len` is 0; `out_written` and `out_required` must
/// point to `size_t` values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_constellation_exact_passes_values(
    passes: *const SidereonSatelliteConstellationExactPasses,
    out: *mut SidereonFleetExactPass,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_constellation_exact_passes_values";
    clear_outputs!([out_written, out_required; out => len], [passes]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let passes = c_try!(require_ref(passes, OP, "passes"));
        let values: Vec<SidereonFleetExactPass> = passes
            .inner
            .iter()
            .map(|(satellite_index, pass)| SidereonFleetExactPass {
                satellite_index: *satellite_index,
                pass: crate::tle::exact_satellite_pass_to_c(pass),
            })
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

/// Convert every flattened exact pass in a constellation pass handle to its
/// microsecond UTC `SidereonFleetPass` form via `ExactSatellitePass::to_utc_pass`.
/// Uses the variable-length output contract.
///
/// Safety: `passes` must be a live handle; `out` must point to `len` writable
/// entries or be NULL when `len` is 0; `out_written` and `out_required` must
/// point to `size_t` values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_constellation_exact_passes_to_utc_passes(
    passes: *const SidereonSatelliteConstellationExactPasses,
    out: *mut SidereonFleetPass,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_constellation_exact_passes_to_utc_passes";
    clear_outputs!([out_written, out_required; out => len], [passes]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let passes = c_try!(require_ref(passes, OP, "passes"));
        let mut values = Vec::with_capacity(passes.inner.len());
        for (satellite_index, pass) in &passes.inner {
            let Some(utc_pass) = pass.to_utc_pass() else {
                return map_pass_error(
                    OP,
                    PassError::InvalidInput {
                        field: "pass",
                        reason: "exact pass instant cannot be represented as UtcInstant",
                    },
                );
            };
            values.push(SidereonFleetPass {
                satellite_index: *satellite_index,
                pass: satellite_pass_to_c(&utc_pass),
            });
        }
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

/// Report the UT1 degradation code (`SidereonUt1Degradation`) recorded for
/// `satellite_index` in a constellation exact-pass result.
///
/// Safety: `passes` must be a live handle; `out_degraded` must point to a `uint32_t`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_constellation_exact_passes_ut1_degraded(
    passes: *const SidereonSatelliteConstellationExactPasses,
    satellite_index: usize,
    out_degraded: *mut u32,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_constellation_exact_passes_ut1_degraded";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out_degraded = c_try!(require_out(out_degraded, OP, "out_degraded"));
        *out_degraded = SidereonUt1Degradation::None as u32;
        let passes = c_try!(require_ref(passes, OP, "passes"));
        let Some(degraded) = passes.degraded.get(satellite_index) else {
            set_last_error(format!(
                "{OP}: satellite_index {satellite_index} out of range"
            ));
            return SidereonStatus::InvalidArgument;
        };
        *out_degraded = SidereonUt1Degradation::from_core(*degraded) as u32;
        SidereonStatus::Ok
    })
}

/// Copy the complete typed error payload for a failed satellite exact-pass scan.
/// Uses the variable-length output contract.
///
/// Safety: `passes` must be a live handle; when `len` is nonzero, `out_payload`
/// must point to `len` writable bytes; `out_written` and `out_required` must
/// point to `size_t` values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_constellation_exact_passes_error_payload(
    passes: *const SidereonSatelliteConstellationExactPasses,
    satellite_index: usize,
    out_payload: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_constellation_exact_passes_error_payload";
    clear_outputs!([out_written, out_required; out_payload => len], [passes]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let passes = c_try!(require_ref(passes, OP, "passes"));
        copy_constellation_error_payload(
            &passes.errors,
            satellite_index,
            OP,
            out_payload,
            len,
            out_written,
            out_required,
        )
    })
}

/// Release a constellation exact-pass result handle. Null is a no-op.
///
/// Safety: `passes` must be NULL or a live handle from
/// `sidereon_satellite_constellation_exact_passes`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_constellation_exact_passes_free(
    passes: *mut SidereonSatelliteConstellationExactPasses,
) {
    ffi_boundary(
        "sidereon_satellite_constellation_exact_passes_free",
        (),
        || {
            free_boxed(passes);
        },
    );
}

/// A combined broadcast orbit + clock evaluation, mirroring
/// sidereon_core::ephemeris::SatelliteState.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSatelliteState {
    /// The orbit evaluation (ECEF position and all intermediates).
    pub orbit: SidereonOrbitState,
    /// The clock offset evaluation.
    pub clock: SidereonClockOffset,
}

/// Frequency-dependent satellite antenna calibration, mirroring
/// sidereon_core::ppp_corrections::SatelliteAntennaFrequency.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSatelliteAntennaFrequency {
    /// Null-terminated frequency label, for example "G01".
    pub label: *const c_char,
    /// Phase-center offset, meters.
    pub pco_m: [f64; 3],
    /// Pointer to noazi_count SidereonNoaziPcvSample.
    pub noazi_pcv: *const SidereonNoaziPcvSample,
    /// Number of PCV samples.
    pub noazi_count: usize,
}

/// Satellite antenna block selected by PRN and validity window, mirroring
/// sidereon_core::ppp_corrections::SatelliteAntenna.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSatelliteAntenna {
    /// Null-terminated satellite token.
    pub sat_id: *const c_char,
    /// Whether valid_from is set.
    pub has_valid_from: bool,
    /// Start of the validity window (used when has_valid_from).
    pub valid_from: SidereonCivilDateTime,
    /// Whether valid_until is set.
    pub has_valid_until: bool,
    /// End of the validity window (used when has_valid_until).
    pub valid_until: SidereonCivilDateTime,
    /// Pointer to frequency_count SidereonSatelliteAntennaFrequency.
    pub frequencies: *const SidereonSatelliteAntennaFrequency,
    /// Number of frequency calibrations.
    pub frequency_count: usize,
}

/// Satellite antenna correction options, mirroring
/// sidereon_core::ppp_corrections::SatelliteAntennaOptions.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSatelliteAntennaOptions {
    /// Null-terminated band-1 label.
    pub freq1_label: *const c_char,
    /// Band-1 carrier frequency, Hz.
    pub freq1_hz: f64,
    /// Null-terminated band-2 label.
    pub freq2_label: *const c_char,
    /// Band-2 carrier frequency, Hz.
    pub freq2_hz: f64,
    /// Pointer to antenna_count SidereonSatelliteAntenna.
    pub antennas: *const SidereonSatelliteAntenna,
    /// Number of antenna blocks.
    pub antenna_count: usize,
}

/// Apparent visual magnitude of a sunlit body from a diffuse-sphere phase law.
/// Delegates to sidereon_core::astro::observation::satellite_visual_magnitude.
///
/// Safety: out_magnitude points to a double.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_visual_magnitude(
    range_km: f64,
    phase_angle_deg: f64,
    standard_magnitude: f64,
    reference_range_km: f64,
    out_magnitude: *mut f64,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_satellite_visual_magnitude",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out_magnitude,
                "sidereon_satellite_visual_magnitude",
                "out_magnitude"
            ));
            *out = 0.0;
            match satellite_visual_magnitude(
                range_km,
                phase_angle_deg,
                standard_magnitude,
                reference_range_km,
            ) {
                Ok(value) => {
                    *out = value;
                    SidereonStatus::Ok
                }
                Err(err) => map_observation_error("sidereon_satellite_visual_magnitude", err),
            }
        },
    )
}

impl SidereonSatelliteState {
    pub(crate) fn from_core(s: &CoreSatelliteState) -> Self {
        Self {
            orbit: SidereonOrbitState::from_core(&s.orbit),
            clock: SidereonClockOffset::from_core(&s.clock),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_constellation_out_of_range_instants_report_invalid_datetime() {
        let l1 = b"1 25544U 98067A   18184.80969102  .00001614  00000-0  31745-4 0  9993\0";
        let l2 = b"2 25544  51.6414 295.8524 0003435 262.6267 204.2868 15.54005638121106\0";
        let mut tle: *mut SidereonTle = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_tle_load(
                    l1.as_ptr() as *const c_char,
                    l2.as_ptr() as *const c_char,
                    0,
                    &mut tle,
                )
            },
            SidereonStatus::Ok
        );
        let tles = [tle as *const SidereonTle];
        let mut constellation: *mut SidereonSatelliteConstellation = ptr::null_mut();
        assert_eq!(
            unsafe { sidereon_satellite_constellation_build(tles.as_ptr(), 1, &mut constellation) },
            SidereonStatus::Ok
        );
        let station = SidereonGroundStation {
            latitude_deg: 51.5074,
            longitude_deg: -0.1278,
            altitude_m: 80.0,
        };
        let valid_unix_us = 1_530_619_200_000_000i64;

        for &bad_epoch in &[i64::MIN, i64::MAX] {
            let epochs = [bad_epoch];

            let mut arcs: *mut SidereonSatelliteConstellationLookAngles = ptr::null_mut();
            assert_eq!(
                unsafe {
                    sidereon_satellite_constellation_look_angle_arcs(
                        constellation,
                        &station,
                        epochs.as_ptr(),
                        1,
                        true,
                        &mut arcs,
                    )
                },
                SidereonStatus::Ok
            );
            let (mut written, mut required) = (0, 0);
            assert_eq!(
                unsafe {
                    sidereon_satellite_constellation_look_angles_error_payload(
                        arcs,
                        0,
                        ptr::null_mut(),
                        0,
                        &mut written,
                        &mut required,
                    )
                },
                SidereonStatus::Ok
            );
            let mut buf = vec![0u8; required];
            assert_eq!(
                unsafe {
                    sidereon_satellite_constellation_look_angles_error_payload(
                        arcs,
                        0,
                        buf.as_mut_ptr(),
                        buf.len(),
                        &mut written,
                        &mut required,
                    )
                },
                SidereonStatus::Ok
            );
            let v: serde_json::Value = serde_json::from_slice(&buf).expect("valid json");
            assert_eq!(v["kind"], "invalid_input");
            assert_eq!(v["fields"]["field"], "datetime");
            assert_eq!(v["fields"]["reason"], "invalid UTC instant");
            unsafe { sidereon_satellite_constellation_look_angles_free(arcs) };

            let mut tracks: *mut SidereonSatelliteConstellationGroundTracks = ptr::null_mut();
            assert_eq!(
                unsafe {
                    sidereon_satellite_constellation_ground_tracks(
                        constellation,
                        epochs.as_ptr(),
                        1,
                        &mut tracks,
                    )
                },
                SidereonStatus::Ok
            );
            assert_eq!(
                unsafe {
                    sidereon_satellite_constellation_ground_tracks_error_payload(
                        tracks,
                        0,
                        ptr::null_mut(),
                        0,
                        &mut written,
                        &mut required,
                    )
                },
                SidereonStatus::Ok
            );
            let mut track_buf = vec![0u8; required];
            assert_eq!(
                unsafe {
                    sidereon_satellite_constellation_ground_tracks_error_payload(
                        tracks,
                        0,
                        track_buf.as_mut_ptr(),
                        track_buf.len(),
                        &mut written,
                        &mut required,
                    )
                },
                SidereonStatus::Ok
            );
            let tv: serde_json::Value = serde_json::from_slice(&track_buf).expect("valid json");
            assert_eq!(tv["kind"], "invalid_input");
            assert_eq!(tv["fields"]["field"], "datetime");
            assert_eq!(tv["fields"]["reason"], "invalid UTC instant");
            unsafe { sidereon_satellite_constellation_ground_tracks_free(tracks) };
        }

        for (start, end) in [(i64::MIN, valid_unix_us), (valid_unix_us, i64::MAX)] {
            let mut passes: *mut SidereonSatelliteConstellationPasses = ptr::null_mut();
            assert_eq!(
                unsafe {
                    sidereon_satellite_constellation_passes(
                        constellation,
                        &station,
                        start,
                        end,
                        ptr::null(),
                        &mut passes,
                    )
                },
                SidereonStatus::Ok
            );
            let (mut written, mut required) = (0, 0);
            assert_eq!(
                unsafe {
                    sidereon_satellite_constellation_passes_error_payload(
                        passes,
                        0,
                        ptr::null_mut(),
                        0,
                        &mut written,
                        &mut required,
                    )
                },
                SidereonStatus::Ok
            );
            let mut buf = vec![0u8; required];
            assert_eq!(
                unsafe {
                    sidereon_satellite_constellation_passes_error_payload(
                        passes,
                        0,
                        buf.as_mut_ptr(),
                        buf.len(),
                        &mut written,
                        &mut required,
                    )
                },
                SidereonStatus::Ok
            );
            let v: serde_json::Value = serde_json::from_slice(&buf).expect("valid json");
            assert_eq!(v["kind"], "invalid_input");
            assert_eq!(v["fields"]["field"], "datetime");
            assert_eq!(v["fields"]["reason"], "invalid UTC instant");
            unsafe { sidereon_satellite_constellation_passes_free(passes) };
        }

        unsafe {
            sidereon_satellite_constellation_free(constellation);
            sidereon_tle_free(tle);
        }
    }

    /// Two GLONASS satellites over a station on the equator, with a mask of 10
    /// degrees. COSMOS 2476 passes from 1,936 to 14,312 s and COSMOS 2485 from the
    /// window start to 11,701 s, and both are above the mask again at the window end.
    #[test]
    fn default_search_finds_passes_before_one_open_at_the_window_end() {
        let start_us: i64 = 1_797_984_000_000_000;
        let end_us = start_us + 6 * 3_600 * 1_000_000;
        let station = SidereonGroundStation {
            latitude_deg: 0.0,
            longitude_deg: 0.0,
            altitude_m: 0.0,
        };
        let expected_s = [(1_935.8, 14_312.0), (0.0, 11_701.0)];
        let ok = SidereonStatus::Ok;
        let empty = SidereonSatellitePass {
            aos_unix_us: 0,
            los_unix_us: 0,
            culmination_unix_us: 0,
            max_elevation_deg: 0.0,
            duration_s: 0.0,
        };
        let check = |satellite: usize, pass: &SidereonSatellitePass, what: &str| {
            let (rise_s, set_s) = expected_s[satellite];
            let seconds = |unix_us: i64| (unix_us - start_us) as f64 / 1.0e6;
            assert!((seconds(pass.aos_unix_us) - rise_s).abs() < 1.0, "{what}");
            assert!((seconds(pass.los_unix_us) - set_s).abs() < 1.0, "{what}");
        };
        let tles = [
            (
                "1 37867U 11064A   26356.28522569 -.00000020  00000+0  00000+0 0  9995",
                "2 37867  65.3846  66.5322 0025384 235.2461 232.4172  2.13103686117778",
            ),
            (
                "1 39155U 13019A   26357.02145418 -.00000017  00000+0  00000+0 0  9992",
                "2 39155  65.5335  67.2781 0025780 231.1007 128.7217  2.13102935106303",
            ),
        ]
        .map(|(line1, line2)| {
            let (line1, line2) = (CString::new(line1).unwrap(), CString::new(line2).unwrap());
            let mut tle: *mut SidereonTle = ptr::null_mut();
            let mode = SidereonTleOpsMode::Improved as u32;
            assert_eq!(
                unsafe { sidereon_tle_load(line1.as_ptr(), line2.as_ptr(), mode, &mut tle) },
                ok
            );
            tle
        });
        unsafe {
            let mut options = std::mem::MaybeUninit::uninit();
            assert_eq!(
                crate::tle::sidereon_pass_finder_options_init(options.as_mut_ptr()),
                ok
            );
            let mut options: SidereonPassFinderOptions = options.assume_init();
            options.elevation_mask_deg = 10.0;
            let mut exact_options = std::mem::MaybeUninit::uninit();
            assert_eq!(
                crate::tle::sidereon_exact_pass_options_v1_init(exact_options.as_mut_ptr()),
                ok
            );
            let mut exact_options: crate::tle::SidereonExactPassOptionsV1 =
                exact_options.assume_init();
            exact_options.elevation_mask_deg = 10.0;
            let (mut count, mut written, mut required) = (0, 0, 0);

            for (satellite, &tle) in tles.iter().enumerate() {
                let mut fine = options;
                fine.step_seconds = 120.0;
                fine.time_tolerance_s = 1.0e-3;
                for (options, what) in [(&options, "default"), (&fine, "fine")] {
                    let mut list = ptr::null_mut();
                    assert_eq!(
                        crate::tle::sidereon_tle_find_passes(
                            tle, &station, start_us, end_us, options, &mut list
                        ),
                        ok
                    );
                    let mut rows = [empty; 2];
                    assert_eq!(
                        crate::tle::sidereon_pass_list_values(
                            list,
                            rows.as_mut_ptr(),
                            rows.len(),
                            &mut written,
                            &mut required
                        ),
                        ok
                    );
                    assert_eq!(required, 1, "{what}");
                    check(satellite, &rows[0], what);
                    crate::tle::sidereon_pass_list_free(list);
                }
                for validity in [false, true] {
                    let mut list = ptr::null_mut();
                    let status = if validity {
                        crate::tle::sidereon_tle_find_exact_passes_with_validity(
                            tle,
                            &station,
                            start_us,
                            end_us,
                            &exact_options,
                            &mut list,
                        )
                    } else {
                        crate::tle::sidereon_tle_find_exact_passes(
                            tle, &station, start_us, end_us, &options, &mut list,
                        )
                    };
                    assert_eq!(status, ok);
                    let mut rows = [empty; 2];
                    assert_eq!(
                        crate::tle::sidereon_exact_pass_list_to_utc_passes(
                            list,
                            rows.as_mut_ptr(),
                            rows.len(),
                            &mut written,
                            &mut required
                        ),
                        ok
                    );
                    assert_eq!(required, 1);
                    check(satellite, &rows[0], "exact");
                    crate::tle::sidereon_exact_pass_list_free(list);
                }
            }

            let handles = tles.map(|tle| tle as *const SidereonTle);
            let mut constellation = ptr::null_mut();
            assert_eq!(
                sidereon_satellite_constellation_build(handles.as_ptr(), 2, &mut constellation),
                ok
            );
            let mut rows = [SidereonFleetPass {
                satellite_index: 9,
                pass: empty,
            }; 3];
            let mut fleet = ptr::null_mut();
            assert_eq!(
                sidereon_satellite_constellation_passes(
                    constellation,
                    &station,
                    start_us,
                    end_us,
                    &options,
                    &mut fleet
                ),
                ok
            );
            assert_eq!(
                sidereon_satellite_constellation_passes_count(fleet, &mut count),
                ok
            );
            assert_eq!(count, 2);
            assert_eq!(
                sidereon_satellite_constellation_passes_values(
                    fleet,
                    rows.as_mut_ptr(),
                    rows.len(),
                    &mut written,
                    &mut required
                ),
                ok
            );
            for (satellite, row) in rows[..2].iter().enumerate() {
                assert_eq!(row.satellite_index, satellite);
                check(satellite, &row.pass, "fleet");
            }
            sidereon_satellite_constellation_passes_free(fleet);

            let mut fleet = ptr::null_mut();
            assert_eq!(
                sidereon_satellite_constellation_exact_passes(
                    constellation,
                    &station,
                    start_us,
                    end_us,
                    &exact_options,
                    &mut fleet
                ),
                ok
            );
            assert_eq!(
                sidereon_satellite_constellation_exact_passes_to_utc_passes(
                    fleet,
                    rows.as_mut_ptr(),
                    rows.len(),
                    &mut written,
                    &mut required
                ),
                ok
            );
            assert_eq!(required, 2);
            for (satellite, row) in rows[..2].iter().enumerate() {
                assert_eq!(row.satellite_index, satellite);
                check(satellite, &row.pass, "exact fleet");
            }
            sidereon_satellite_constellation_exact_passes_free(fleet);
            sidereon_satellite_constellation_free(constellation);
            for tle in tles {
                sidereon_tle_free(tle);
            }
        }
    }

    #[test]
    fn constellation_exact_passes_and_look_angles_at_instants_match_engine_bitwise() {
        let l1 =
            CString::new("1 25544U 98067A   18184.80969102  .00001614  00000-0  31745-4 0  9993")
                .unwrap();
        let l2 =
            CString::new("2 25544  51.6414 295.8524 0003435 262.6267 204.2868 15.54005638121106")
                .unwrap();
        let mut tle: *mut SidereonTle = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_tle_load(
                    l1.as_ptr(),
                    l2.as_ptr(),
                    SidereonTleOpsMode::Improved as u32,
                    &mut tle,
                )
            },
            SidereonStatus::Ok
        );
        let tles = [tle as *const SidereonTle];
        let mut constellation: *mut SidereonSatelliteConstellation = ptr::null_mut();
        assert_eq!(
            unsafe { sidereon_satellite_constellation_build(tles.as_ptr(), 1, &mut constellation) },
            SidereonStatus::Ok
        );
        let station = SidereonGroundStation {
            latitude_deg: 37.7749,
            longitude_deg: -122.4194,
            altitude_m: 15.0,
        };
        let start_us: i64 = 1_530_576_000_000_000;
        let end_us: i64 = start_us + 86_400 * 1_000_000;

        let mut passes: *mut SidereonSatelliteConstellationExactPasses = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_satellite_constellation_exact_passes(
                    constellation,
                    &station,
                    start_us,
                    end_us,
                    ptr::null(),
                    &mut passes,
                )
            },
            SidereonStatus::Ok
        );
        let mut count = 0;
        assert_eq!(
            unsafe { sidereon_satellite_constellation_exact_passes_count(passes, &mut count) },
            SidereonStatus::Ok
        );
        let core_passes = find_exact_passes_for_satellite(
            unsafe { &(*tle).satellite },
            ground_station_from_c(&station),
            UtcInstant::from_unix_microseconds(start_us),
            UtcInstant::from_unix_microseconds(end_us),
            PassFinderOptions::default(),
        )
        .unwrap();
        assert_eq!(count, core_passes.len());
        assert!(count > 0);
        let mut rows = vec![
            SidereonFleetExactPass {
                satellite_index: 99,
                pass: crate::tle::exact_satellite_pass_to_c(&core_passes[0]),
            };
            count
        ];
        let (mut written, mut required) = (0, 0);
        assert_eq!(
            unsafe {
                sidereon_satellite_constellation_exact_passes_values(
                    passes,
                    rows.as_mut_ptr(),
                    rows.len(),
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(rows[0].satellite_index, 0);
        assert_eq!(
            rows[0].pass.culmination.jd_fraction.to_bits(),
            crate::tle::exact_satellite_pass_to_c(&core_passes[0])
                .culmination
                .jd_fraction
                .to_bits()
        );

        // Constellation UTC pass conversion matches to_utc_pass bit for bit.
        let mut utc_rows = vec![
            SidereonFleetPass {
                satellite_index: 0,
                pass: SidereonSatellitePass {
                    aos_unix_us: 0,
                    los_unix_us: 0,
                    culmination_unix_us: 0,
                    max_elevation_deg: 0.0,
                    duration_s: 0.0,
                },
            };
            count
        ];
        assert_eq!(
            unsafe {
                sidereon_satellite_constellation_exact_passes_to_utc_passes(
                    passes,
                    utc_rows.as_mut_ptr(),
                    utc_rows.len(),
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        let exp_utc = satellite_pass_to_c(&core_passes[0].to_utc_pass().unwrap());
        assert_eq!(utc_rows[0].pass.aos_unix_us, exp_utc.aos_unix_us);
        assert_eq!(utc_rows[0].pass.los_unix_us, exp_utc.los_unix_us);

        // Look-angle arcs at exact instants (serial and parallel).
        let instants = [rows[0].pass.aos, rows[0].pass.culmination, rows[0].pass.los];
        let core_instants = [
            core_passes[0].aos,
            core_passes[0].culmination,
            core_passes[0].los,
        ];
        let expected_arc = look_angle_arc_at_instants(
            unsafe { &(*tle).satellite },
            ground_station_from_c(&station),
            &core_instants,
        )
        .unwrap();
        for parallel in [false, true] {
            let mut arcs: *mut SidereonSatelliteConstellationLookAngles = ptr::null_mut();
            assert_eq!(
                unsafe {
                    sidereon_satellite_constellation_look_angle_arcs_at_instants(
                        constellation,
                        &station,
                        instants.as_ptr(),
                        instants.len(),
                        parallel,
                        ptr::null(),
                        &mut arcs,
                    )
                },
                SidereonStatus::Ok
            );
            let mut degraded = 99;
            assert_eq!(
                unsafe {
                    sidereon_satellite_constellation_look_angles_ut1_degraded(
                        arcs,
                        0,
                        &mut degraded,
                    )
                },
                SidereonStatus::Ok
            );
            assert_eq!(degraded, SidereonUt1Degradation::None as u32);
            let mut vals = [SidereonLookAngle {
                azimuth_deg: 0.0,
                elevation_deg: 0.0,
                range_km: 0.0,
            }; 3];
            assert_eq!(
                unsafe {
                    sidereon_satellite_constellation_look_angles_values(
                        arcs,
                        vals.as_mut_ptr(),
                        vals.len(),
                        &mut written,
                        &mut required,
                    )
                },
                SidereonStatus::Ok
            );
            for (c_look, exp) in vals.iter().zip(expected_arc.iter()) {
                assert_eq!(c_look.azimuth_deg.to_bits(), exp.azimuth_deg.to_bits());
                assert_eq!(c_look.elevation_deg.to_bits(), exp.elevation_deg.to_bits());
                assert_eq!(c_look.range_km.to_bits(), exp.range_km.to_bits());
            }
            unsafe { sidereon_satellite_constellation_look_angles_free(arcs) };
        }

        // Strict UT1 refusal records per-satellite error payload in exact passes.
        let far_start_us: i64 = 4_102_444_800_000_000;
        let far_end_us: i64 = far_start_us + 7_200 * 1_000_000;
        let mut far_passes: *mut SidereonSatelliteConstellationExactPasses = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_satellite_constellation_exact_passes(
                    constellation,
                    &station,
                    far_start_us,
                    far_end_us,
                    ptr::null(),
                    &mut far_passes,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(
            unsafe {
                sidereon_satellite_constellation_exact_passes_error_payload(
                    far_passes,
                    0,
                    ptr::null_mut(),
                    0,
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        let mut err_buf = vec![0u8; required];
        assert_eq!(
            unsafe {
                sidereon_satellite_constellation_exact_passes_error_payload(
                    far_passes,
                    0,
                    err_buf.as_mut_ptr(),
                    err_buf.len(),
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        let err_json: serde_json::Value = serde_json::from_slice(&err_buf).unwrap();
        assert_eq!(err_json["kind"], "ut1_outside_coverage");
        unsafe { sidereon_satellite_constellation_exact_passes_free(far_passes) };

        unsafe {
            sidereon_satellite_constellation_exact_passes_free(passes);
            sidereon_satellite_constellation_exact_passes_free(ptr::null_mut());
            sidereon_satellite_constellation_free(constellation);
            sidereon_tle_free(tle);
        }
    }
}
