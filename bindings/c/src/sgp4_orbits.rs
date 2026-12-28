//! Satellites from element sets without lines, and searches, look angles and ground
//! tracks with a stated treatment of instants outside the UT1 table.

use super::*;
use crate::engine_error::{
    engine_error_operation_boundary, record_engine_error, tle_error_value,
    SidereonEngineErrorFamily,
};
use crate::geometry_source::write_list;
use crate::omm::{omm_element_set_to_c, SidereonOmmElementSet};
use crate::satellite::{
    SidereonFleetPass, SidereonSatelliteConstellation, SidereonSatelliteConstellationGroundTracks,
    SidereonSatelliteConstellationPasses, REVERSED_PASS_WINDOW,
};
use crate::tle::*;
use sidereon_core::astro::coverage::look_angles_batch_with_validity;
use sidereon_core::astro::passes::{
    find_passes_for_satellite_with_validity, ground_track_batch_parallel_with_validity,
    ground_track_batch_serial_with_validity, ground_track_with_validity,
    visible_from_satellites_outcomes, visible_from_satellites_with_validity,
};
use sidereon_core::astro::sgp4::ElementSet;
use sidereon_core::astro::time::{DegradeReason, ValidityMode};
use sidereon_core::astro::tle as core_tle;

fn map_tle_error(fn_name: &str, error: core_tle::TleError) -> SidereonStatus {
    record_engine_error(
        SidereonEngineErrorFamily::Catalog,
        fn_name,
        serde_json::json!({"kind": "tle", "fields": {"cause": tle_error_value(&error)}}),
    );
    extra_invalid_arg(fn_name, error)
}

pub(crate) unsafe fn write_degraded(out: *mut u32, reason: Option<DegradeReason>) {
    if let Some(out) = out.as_mut() {
        *out = SidereonUt1Degradation::from_core(reason) as u32;
    }
}

/// Initialize an SGP4 satellite from an element set without TLE lines. The optional items
/// count where their `_present` flag is true; sidereon_omm_to_element_set and
/// sidereon_sgp4_satellite_element_set give such a set. opsmode is one of
/// SidereonTleOpsMode_*. Release the handle with sidereon_sgp4_satellite_free.
///
/// Safety: elements points to a SidereonOmmElementSet; out_satellite points to handle
/// storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sgp4_satellite_from_elements(
    elements: *const SidereonOmmElementSet,
    opsmode: u32,
    out_satellite: *mut *mut SidereonSgp4Satellite,
) -> SidereonStatus {
    const OP: &str = "sidereon_sgp4_satellite_from_elements";
    clear_outputs!([out_satellite], [elements]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_satellite, OP, "out_satellite"));
        let elements = c_try!(require_ref(elements, OP, "elements"));
        let mode = c_try!(tle_ops_mode_from_c(OP, opsmode));
        let elements = ElementSet {
            epoch: TcaJulianDate(elements.epoch_whole, elements.epoch_fraction),
            bstar: elements.bstar,
            mean_motion_dot: elements
                .mean_motion_dot_present
                .then_some(elements.mean_motion_dot),
            mean_motion_double_dot: elements
                .mean_motion_double_dot_present
                .then_some(elements.mean_motion_double_dot),
            eccentricity: elements.eccentricity,
            argument_of_perigee_deg: elements.argument_of_perigee_deg,
            inclination_deg: elements.inclination_deg,
            mean_anomaly_deg: elements.mean_anomaly_deg,
            mean_motion_rev_per_day: elements.mean_motion_rev_per_day,
            right_ascension_deg: elements.right_ascension_deg,
            catalog_number: elements
                .catalog_number_present
                .then_some(elements.catalog_number),
            omm_epoch_days: elements
                .omm_epoch_days_present
                .then_some(elements.omm_epoch_days),
        };
        let inner = c_try!(
            Satellite::from_elements_with_opsmode(&elements, mode).map_err(|error| {
                record_engine_error(
                    SidereonEngineErrorFamily::Sgp4,
                    OP,
                    sgp4_error_value(&error),
                );
                map_sgp4_error(OP, error)
            })
        );
        write_boxed_handle(out, SidereonSgp4Satellite { inner });
        SidereonStatus::Ok
    })
}

/// Make a satellite for the sidereon_sgp4_satellite_* functions from a TLE handle, with
/// its elements and operation mode. The TLE stays with the caller. Release the new handle
/// with sidereon_sgp4_satellite_free.
///
/// Safety: tle is a live handle; out_satellite points to handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sgp4_satellite_from_tle(
    tle: *const SidereonTle,
    out_satellite: *mut *mut SidereonSgp4Satellite,
) -> SidereonStatus {
    const OP: &str = "sidereon_sgp4_satellite_from_tle";
    clear_outputs!([out_satellite], [tle]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_satellite, OP, "out_satellite"));
        let inner = c_try!(require_ref(tle, OP, "tle")).satellite.clone();
        write_boxed_handle(out, SidereonSgp4Satellite { inner });
        SidereonStatus::Ok
    })
}

/// Read the elements that a satellite was initialized from.
///
/// Safety: satellite is a live handle; out points to a SidereonOmmElementSet.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sgp4_satellite_element_set(
    satellite: *const SidereonSgp4Satellite,
    out: *mut SidereonOmmElementSet,
) -> SidereonStatus {
    const OP: &str = "sidereon_sgp4_satellite_element_set";
    clear_outputs!([out], [satellite]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        let satellite = c_try!(require_ref(satellite, OP, "satellite"));
        *out = omm_element_set_to_c(satellite.inner.elements());
        SidereonStatus::Ok
    })
}

/// Make a TLE handle from an SGP4 satellite, such as one from an OMM or from own elements,
/// for the functions that take a SidereonTle: passes, look angles, ground tracks,
/// visibility, coverage, constellations and reduced orbits. The satellite stays with the
/// caller. `id` names it in a constellation; NULL takes its catalog number, and a
/// satellite without one is refused then. A satellite that did not come from TLE lines
/// has none: sidereon_tle_to_lines, sidereon_tle_metadata and sidereon_omm_from_tle refuse
/// such a handle. Release it with sidereon_tle_free.
///
/// Safety: satellite is a live handle; id is NULL or null-terminated within 64 bytes;
/// out_tle points to handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tle_from_sgp4_satellite(
    satellite: *const SidereonSgp4Satellite,
    id: *const c_char,
    out_tle: *mut *mut SidereonTle,
) -> SidereonStatus {
    const OP: &str = "sidereon_tle_from_sgp4_satellite";
    clear_outputs!(
        [out_tle],
        [satellite],
        [crate::text_ranges(MAX_VISIBLE_ID_BYTES, [id])]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_tle, OP, "out_tle"));
        let satellite = c_try!(require_ref(satellite, OP, "satellite"))
            .inner
            .clone();
        let mut elements = None;
        let mut checksum_warnings = Vec::new();
        if !satellite.line1().is_empty() {
            let parsed = c_try!(core_tle::parse_with_policy(
                satellite.line1(),
                satellite.line2(),
                TlePolicy::Lenient
            )
            .map_err(|error| map_tle_error(OP, error)));
            elements = Some(parsed.elements);
            checksum_warnings = parsed.checksum_warnings;
        }
        let id = if !id.is_null() {
            c_try!(parse_bounded_c_string(OP, "id", id, MAX_VISIBLE_ID_BYTES))
        } else if let Some(elements) = &elements {
            elements.catalog_number.clone()
        } else if let Some(number) = satellite.elements().catalog_number {
            number.to_string()
        } else {
            return extra_invalid_arg(OP, "id has to be stated: no catalog number");
        };
        write_boxed_handle(
            out,
            SidereonTle {
                elements,
                id,
                satellite,
                checksum_warnings,
            },
        );
        SidereonStatus::Ok
    })
}

/// Write a catalog number in the five characters of a TLE: digits up to 99999, and a
/// letter with four digits (Alpha-5) up to 339999. A larger one is refused.
///
/// Safety: out points to 6 writable bytes; the last one becomes the terminator.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tle_encode_catalog_number(
    catalog_number: u32,
    out: *mut c_char,
) -> SidereonStatus {
    const OP: &str = "sidereon_tle_encode_catalog_number";
    clear_outputs!([out => 6], []);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(require_out(out, OP, "out"));
        let text = c_try!(core_tle::encode_catalog_number(catalog_number)
            .map_err(|error| map_tle_error(OP, error)));
        ptr::copy_nonoverlapping(text.as_ptr().cast::<c_char>(), out, text.len().min(5));
        SidereonStatus::Ok
    })
}

/// Read the catalog number of a TLE field, in digits or in the Alpha-5 form. Blanks at
/// both ends count for nothing.
///
/// Safety: field is null-terminated within 32 bytes; out points to a uint32_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tle_decode_catalog_number(
    field: *const c_char,
    out: *mut u32,
) -> SidereonStatus {
    const OP: &str = "sidereon_tle_decode_catalog_number";
    clear_outputs!([out], [], [crate::text_ranges(32, [field])]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        let field = c_try!(parse_bounded_c_string(OP, "field", field, 32));
        *out = c_try!(
            core_tle::decode_catalog_number(&field).map_err(|error| map_tle_error(OP, error))
        );
        SidereonStatus::Ok
    })
}

/// The checksum digit for a TLE line: the sum over its first 68 characters modulo 10, a
/// digit with its value and a minus sign with 1.
///
/// Safety: line is null-terminated within 128 bytes; out points to a uint8_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tle_line_checksum(
    line: *const c_char,
    out: *mut u8,
) -> SidereonStatus {
    const OP: &str = "sidereon_tle_line_checksum";
    clear_outputs!(
        [out],
        [],
        [crate::text_ranges(crate::MAX_TLE_LINE_BYTES, [line])]
    );
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        let line = c_try!(tle_line_from_c(OP, "line", line));
        *out = core_tle::line_checksum(&line);
        SidereonStatus::Ok
    })
}

/// Write the two lines of an element set with their checksums. The texts of `elements`
/// are null-terminated; an item whose `has_` flag is false stays blank. A value that its
/// columns cannot hold is refused.
///
/// Safety: elements points to a SidereonTleMetadata; out_lines points to a
/// SidereonTleLines.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tle_encode(
    elements: *const SidereonTleMetadata,
    out_lines: *mut SidereonTleLines,
) -> SidereonStatus {
    const OP: &str = "sidereon_tle_encode";
    clear_outputs!([out_lines], [elements]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_lines, OP, "out_lines"));
        let c = c_try!(require_ref(elements, OP, "elements"));
        let text = |name: &str, field: &[c_char; 32]| {
            let bytes = field.map(|byte| byte.to_ne_bytes()[0]);
            let end = bytes.iter().position(|byte| *byte == 0).ok_or_else(|| {
                extra_invalid_arg(OP, format!("elements.{name} is not null-terminated"))
            })?;
            str::from_utf8(&bytes[..end])
                .map(str::to_owned)
                .map_err(|_| extra_invalid_arg(OP, format!("elements.{name} is not valid UTF-8")))
        };
        let elements = TleElements {
            catalog_number: c_try!(text("catalog_number", &c.catalog_number)),
            classification: c_try!(text("classification", &c.classification)),
            international_designator: c_try!(text(
                "international_designator",
                &c.international_designator
            )),
            epoch_year: c.epoch_year,
            epoch_day_of_year: c.epoch_day_of_year,
            mean_motion_dot: c.mean_motion_dot,
            mean_motion_double_dot: c.mean_motion_double_dot,
            mean_motion_double_dot_text: None,
            bstar: c.bstar,
            bstar_text: None,
            ephemeris_type: c.has_ephemeris_type.then_some(c.ephemeris_type),
            elset_number: c.has_elset_number.then_some(c.elset_number),
            inclination_deg: c.inclination_deg,
            raan_deg: c.raan_deg,
            eccentricity: c.eccentricity,
            arg_perigee_deg: c.arg_perigee_deg,
            mean_anomaly_deg: c.mean_anomaly_deg,
            mean_motion: c.mean_motion_rev_per_day,
            rev_number: c.has_rev_number.then_some(c.rev_number),
        };
        let (line1, line2) =
            c_try!(core_tle::encode(&elements).map_err(|error| map_tle_error(OP, error)));
        *out = SidereonTleLines {
            line1: SidereonTleLine {
                bytes: fixed_c_chars(&line1),
            },
            line2: SidereonTleLine {
                bytes: fixed_c_chars(&line2),
            },
        };
        SidereonStatus::Ok
    })
}

/// Find passes as sidereon_tle_find_passes, with a stated treatment of instants outside
/// the UT1 table. `options` has the search options and `permissive_ut1`; NULL takes the
/// defaults, which refuse such instants with SIDEREON_STATUS_UT1_OUTSIDE_COVERAGE.
/// `*out_degraded` is the SidereonUt1Degradation of the result; it may be NULL. Release
/// the list with sidereon_pass_list_free.
///
/// Safety: tle is a live handle; station and options point to their structures, options
/// may be NULL; out_degraded is NULL or, like out_passes, writable and disjoint.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tle_find_passes_with_validity(
    tle: *const SidereonTle,
    station: *const SidereonGroundStation,
    start_unix_us: i64,
    end_unix_us: i64,
    options: *const SidereonExactPassOptionsV1,
    out_degraded: *mut u32,
    out_passes: *mut *mut SidereonPassList,
) -> SidereonStatus {
    const OP: &str = "sidereon_tle_find_passes_with_validity";
    clear_outputs!([out_degraded, out_passes], [tle, station, options]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_passes = c_try!(require_out(out_passes, OP, "out_passes"));
        let tle = c_try!(require_ref(tle, OP, "tle"));
        let station = c_try!(require_ref(station, OP, "station"));
        let (options, mode) = c_try!(exact_pass_options_v1_from_c(OP, options));
        let found = c_try!(find_passes_for_satellite_with_validity(
            &tle.satellite,
            ground_station_from_c(station),
            UtcInstant::from_unix_microseconds(start_unix_us),
            UtcInstant::from_unix_microseconds(end_unix_us),
            options,
            mode,
        )
        .map_err(|error| map_pass_error(OP, error)));
        write_degraded(out_degraded, found.degraded);
        write_boxed_handle(out_passes, SidereonPassList { inner: found.value });
        SidereonStatus::Ok
    })
}

/// Compute a ground track as sidereon_tle_ground_track, with a stated treatment of
/// instants outside the UT1 table. NULL options refuse them. `*out_degraded` is the
/// SidereonUt1Degradation of the track; it may be NULL. Release the track with
/// sidereon_ground_track_free.
///
/// Safety: tle is a live handle; epochs_unix_us points to epoch_count int64_t values;
/// options is NULL or points to its structure; out_degraded is NULL or, like out_track,
/// writable and disjoint.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tle_ground_track_with_validity(
    tle: *const SidereonTle,
    epochs_unix_us: *const i64,
    epoch_count: usize,
    options: *const SidereonLookAngleOptionsV1,
    out_degraded: *mut u32,
    out_track: *mut *mut SidereonGroundTrack,
) -> SidereonStatus {
    const OP: &str = "sidereon_tle_ground_track_with_validity";
    clear_outputs!([out_degraded, out_track], [tle, epochs_unix_us => epoch_count, options]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_track = c_try!(require_out(out_track, OP, "out_track"));
        let tle = c_try!(require_ref(tle, OP, "tle"));
        let mode = c_try!(look_angle_options_v1_from_c(OP, options));
        let instants = c_try!(unix_instants_from_c(OP, epochs_unix_us, epoch_count));
        let track = c_try!(ground_track_with_validity(&tle.satellite, &instants, mode)
            .map_err(|error| map_look_angle_error(OP, error)));
        write_degraded(out_degraded, track.degraded);
        write_boxed_handle(out_track, SidereonGroundTrack { inner: track.value });
        SidereonStatus::Ok
    })
}

/// Compute ground tracks of several satellites as sidereon_tle_batch_ground_tracks, from
/// TLE handles and with a stated treatment of instants outside the UT1 table. NULL options
/// refuse them. `out_degraded` is NULL or has room for one SidereonUt1Degradation per
/// satellite. The error of a satellite ends the call. Release the batch with
/// sidereon_tle_batch_ground_tracks_free.
///
/// Safety: tles points to tle_count live handles; epochs_unix_us points to epoch_count
/// int64_t values; options is NULL or points to its structure; out_degraded is NULL or
/// points to tle_count uint32_t values; out_batch points to handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tle_batch_ground_tracks_with_validity(
    tles: *const *const SidereonTle,
    tle_count: usize,
    epochs_unix_us: *const i64,
    epoch_count: usize,
    options: *const SidereonLookAngleOptionsV1,
    parallel: bool,
    out_degraded: *mut u32,
    out_batch: *mut *mut SidereonTleBatchGroundTracks,
) -> SidereonStatus {
    const OP: &str = "sidereon_tle_batch_ground_tracks_with_validity";
    clear_outputs!(
        [out_degraded => tle_count, out_batch],
        [tles => tle_count, epochs_unix_us => epoch_count, options],
        [crate::pointee_ranges(tles, tle_count)]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_batch = c_try!(require_out(out_batch, OP, "out_batch"));
        let satellites = c_try!(satellites_of_tles(OP, tles, tle_count));
        let mode = c_try!(look_angle_options_v1_from_c(OP, options));
        let instants = c_try!(unix_instants_from_c(OP, epochs_unix_us, epoch_count));
        let tracks = if parallel {
            ground_track_batch_parallel_with_validity(&satellites, &instants, mode)
        } else {
            ground_track_batch_serial_with_validity(&satellites, &instants, mode)
        };
        let mut inner = Vec::with_capacity(tracks.len());
        let mut degraded = Vec::with_capacity(tracks.len());
        for (index, track) in tracks.into_iter().enumerate() {
            let track = c_try!(track.map_err(|error| {
                let status = map_look_angle_error(OP, error.clone());
                set_last_error(format!("{OP}: satellite {index}: {error}"));
                status
            }));
            degraded.push(track.degraded);
            inner.push(track.value);
        }
        if !out_degraded.is_null() {
            for (index, reason) in degraded.into_iter().enumerate() {
                write_degraded(out_degraded.add(index), reason);
            }
        }
        write_boxed_handle(
            out_batch,
            SidereonTleBatchGroundTracks { epoch_count, inner },
        );
        SidereonStatus::Ok
    })
}

unsafe fn satellites_of_tles(
    fn_name: &str,
    tles: *const *const SidereonTle,
    count: usize,
) -> Result<Vec<Satellite>, SidereonStatus> {
    require_slice(tles, count, fn_name, "tles")?
        .iter()
        .enumerate()
        .map(|(index, tle)| {
            require_ref(*tle, fn_name, &format!("tles[{index}]")).map(|tle| tle.satellite.clone())
        })
        .collect()
}

/// Whether a satellite is visible at one instant, or its error.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidereonVisibility {
    /// Below the least elevation.
    Hidden = 0,
    /// At or above the least elevation.
    Visible = 1,
    /// The satellite has no position at the instant.
    Failed = 2,
}

/// The satellites that are visible at one instant, with the outcome of each. Opaque to C.
/// Release with sidereon_visibility_outcomes_free.
pub struct SidereonVisibilityOutcomes {
    rows: Vec<Result<Option<VisibleSatellite>, serde_json::Value>>,
}

/// Find the satellites that are visible from a station at one instant, as
/// sidereon_visible_from_satellites, and keep the outcome of each: a satellite that cannot
/// be computed does not end the call. NULL `ids` takes the ids of the handles. NULL
/// options refuse an instant outside the UT1 table. `*out_degraded` is the
/// SidereonUt1Degradation of the instant; it may be NULL. The rows are in the order of
/// `tles`.
///
/// Safety: tles points to count live handles; ids is NULL or points to count texts,
/// null-terminated within 64 bytes; station points to its structure; options is NULL or
/// points to its structure; out_degraded is NULL or, like out, writable and disjoint.
#[no_mangle]
pub unsafe extern "C" fn sidereon_visibility_outcomes_from_satellites(
    tles: *const *const SidereonTle,
    ids: *const *const c_char,
    count: usize,
    station: *const SidereonGroundStation,
    epoch_unix_us: i64,
    min_elevation_deg: f64,
    options: *const SidereonLookAngleOptionsV1,
    out_degraded: *mut u32,
    out: *mut *mut SidereonVisibilityOutcomes,
) -> SidereonStatus {
    const OP: &str = "sidereon_visibility_outcomes_from_satellites";
    clear_outputs!(
        [out_degraded, out],
        [tles => count, station, options],
        [crate::pointee_ranges(tles, count)]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        let satellites = c_try!(satellites_of_tles(OP, tles, count));
        let ids = c_try!(visible_ids(OP, tles, ids, count));
        let station = c_try!(require_ref(station, OP, "station"));
        let mode = c_try!(look_angle_options_v1_from_c(OP, options));
        let found = c_try!(visible_from_satellites_outcomes(
            &satellites,
            &ids,
            ground_station_from_c(station),
            UtcInstant::from_unix_microseconds(epoch_unix_us),
            min_elevation_deg,
            mode,
        )
        .map_err(|error| map_pass_error(OP, error)));
        write_degraded(out_degraded, found.degraded);
        let rows = found
            .value
            .into_iter()
            .map(|row| row.map_err(|error| pass_error_value(&error)))
            .collect();
        write_boxed_handle(out, SidereonVisibilityOutcomes { rows });
        SidereonStatus::Ok
    })
}

unsafe fn visible_ids(
    fn_name: &str,
    tles: *const *const SidereonTle,
    ids: *const *const c_char,
    count: usize,
) -> Result<Vec<String>, SidereonStatus> {
    if ids.is_null() {
        return require_slice(tles, count, fn_name, "tles")?
            .iter()
            .map(|tle| require_ref(*tle, fn_name, "tles").map(|tle| tle.id.clone()))
            .collect();
    }
    require_slice(ids, count, fn_name, "ids")?
        .iter()
        .enumerate()
        .map(|(index, id)| {
            parse_bounded_c_string(fn_name, &format!("ids[{index}]"), *id, MAX_VISIBLE_ID_BYTES)
        })
        .collect()
}

/// Copy the SidereonVisibility code of each satellite. Variable-length output contract.
///
/// Safety: outcomes is a live handle; out points to len uint32_t values or is NULL when
/// len is 0; out_written and out_required point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_visibility_outcomes_codes(
    outcomes: *const SidereonVisibilityOutcomes,
    out: *mut u32,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_visibility_outcomes_codes";
    clear_outputs!([out_written, out_required; out => len], [outcomes]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let outcomes = c_try!(require_ref(outcomes, OP, "outcomes"));
        let codes: Vec<_> = outcomes
            .rows
            .iter()
            .map(|row| match row {
                Ok(None) => SidereonVisibility::Hidden as u32,
                Ok(Some(_)) => SidereonVisibility::Visible as u32,
                Err(_) => SidereonVisibility::Failed as u32,
            })
            .collect();
        write_list(OP, &codes, out, len, out_written, out_required)
    })
}

/// Read the row of a visible satellite. A satellite with another code is refused.
///
/// Safety: outcomes is a live handle; out points to a SidereonVisibleSatellite.
#[no_mangle]
pub unsafe extern "C" fn sidereon_visibility_outcomes_satellite(
    outcomes: *const SidereonVisibilityOutcomes,
    index: usize,
    out: *mut SidereonVisibleSatellite,
) -> SidereonStatus {
    const OP: &str = "sidereon_visibility_outcomes_satellite";
    clear_outputs!([out], [outcomes]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        let outcomes = c_try!(require_ref(outcomes, OP, "outcomes"));
        match outcomes.rows.get(index) {
            Some(Ok(Some(satellite))) => {
                *out = visible_satellite_to_c(satellite);
                SidereonStatus::Ok
            }
            Some(_) => extra_invalid_arg(OP, format!("satellite {index} is not visible")),
            None => extra_invalid_arg(OP, format!("index {index} out of range")),
        }
    })
}

/// Copy the error of a satellite that could not be computed as JSON, UTF-8 without a
/// terminator. A satellite with another code is refused. Variable-length output contract.
///
/// Safety: outcomes is a live handle; out points to len bytes or is NULL when len is 0;
/// out_written and out_required point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_visibility_outcomes_error_payload(
    outcomes: *const SidereonVisibilityOutcomes,
    index: usize,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_visibility_outcomes_error_payload";
    clear_outputs!([out_written, out_required; out => len], [outcomes]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let outcomes = c_try!(require_ref(outcomes, OP, "outcomes"));
        match outcomes.rows.get(index) {
            Some(Err(error)) => write_list(
                OP,
                error.to_string().as_bytes(),
                out,
                len,
                out_written,
                out_required,
            ),
            Some(_) => extra_invalid_arg(OP, format!("satellite {index} has no error")),
            None => extra_invalid_arg(OP, format!("index {index} out of range")),
        }
    })
}

/// Release a visibility result. NULL is allowed.
///
/// Safety: outcomes is a handle of sidereon_visibility_outcomes_from_satellites or NULL.
#[no_mangle]
pub unsafe extern "C" fn sidereon_visibility_outcomes_free(
    outcomes: *mut SidereonVisibilityOutcomes,
) {
    ffi_boundary("sidereon_visibility_outcomes_free", (), || {
        free_boxed(outcomes)
    });
}

/// Find the visible satellites of a constellation as
/// sidereon_satellite_constellation_visible, with a stated treatment of an instant outside
/// the UT1 table. NULL options refuse it. `*out_degraded` is the SidereonUt1Degradation of
/// the instant; it may be NULL. Release the list with sidereon_visible_list_free.
///
/// Safety: constellation is a live handle; station points to its structure; options is
/// NULL or points to its structure; out_degraded is NULL or, like out_visible, writable
/// and disjoint.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_constellation_visible_with_validity(
    constellation: *const SidereonSatelliteConstellation,
    station: *const SidereonGroundStation,
    epoch_unix_us: i64,
    min_elevation_deg: f64,
    options: *const SidereonLookAngleOptionsV1,
    out_degraded: *mut u32,
    out_visible: *mut *mut SidereonVisibleList,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_constellation_visible_with_validity";
    clear_outputs!(
        [out_degraded, out_visible],
        [constellation, station, options]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_visible = c_try!(require_out(out_visible, OP, "out_visible"));
        let constellation = c_try!(require_ref(constellation, OP, "constellation"));
        let station = c_try!(require_ref(station, OP, "station"));
        let mode = c_try!(look_angle_options_v1_from_c(OP, options));
        let found = c_try!(visible_from_satellites_with_validity(
            &constellation.satellites,
            &constellation.ids,
            ground_station_from_c(station),
            UtcInstant::from_unix_microseconds(epoch_unix_us),
            min_elevation_deg,
            mode,
        )
        .map_err(|error| map_pass_error(OP, error)));
        write_degraded(out_degraded, found.degraded);
        write_boxed_handle(out_visible, SidereonVisibleList { inner: found.value });
        SidereonStatus::Ok
    })
}

/// Compute the ground tracks of a constellation as
/// sidereon_satellite_constellation_ground_tracks, with a stated treatment of instants
/// outside the UT1 table. NULL options refuse them. A satellite that fails has an empty
/// track and its error. sidereon_satellite_constellation_ground_tracks_ut1_degraded gives
/// the SidereonUt1Degradation of each satellite. Release the tracks with
/// sidereon_satellite_constellation_ground_tracks_free.
///
/// Safety: constellation is a live handle; epochs_unix_us points to epoch_count int64_t
/// values; options is NULL or points to its structure; out_tracks points to handle
/// storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_constellation_ground_tracks_with_validity(
    constellation: *const SidereonSatelliteConstellation,
    epochs_unix_us: *const i64,
    epoch_count: usize,
    options: *const SidereonLookAngleOptionsV1,
    out_tracks: *mut *mut SidereonSatelliteConstellationGroundTracks,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_constellation_ground_tracks_with_validity";
    clear_outputs!([out_tracks], [constellation, epochs_unix_us => epoch_count, options]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_tracks = c_try!(require_out(out_tracks, OP, "out_tracks"));
        let constellation = c_try!(require_ref(constellation, OP, "constellation"));
        let mode = c_try!(look_angle_options_v1_from_c(OP, options));
        let instants = c_try!(unix_instants_from_c(OP, epochs_unix_us, epoch_count));
        write_boxed_handle(
            out_tracks,
            constellation_ground_tracks(&constellation.satellites, &instants, mode),
        );
        SidereonStatus::Ok
    })
}

pub(crate) fn constellation_ground_tracks(
    satellites: &[Satellite],
    instants: &[UtcInstant],
    mode: ValidityMode,
) -> SidereonSatelliteConstellationGroundTracks {
    let mut tracks = SidereonSatelliteConstellationGroundTracks {
        inner: Vec::with_capacity(satellites.len()),
        degraded: Vec::with_capacity(satellites.len()),
        errors: Vec::with_capacity(satellites.len()),
    };
    for track in ground_track_batch_parallel_with_validity(satellites, instants, mode) {
        let (track, degraded, error) = match track {
            Ok(track) => (track.value, track.degraded, None),
            Err(error) => (Vec::new(), None, Some(look_angle_error_value(&error))),
        };
        tracks.inner.push(track);
        tracks.degraded.push(degraded);
        tracks.errors.push(error);
    }
    tracks
}

/// Read the SidereonUt1Degradation of the ground track of a satellite.
///
/// Safety: tracks is a live handle; out_degraded points to a uint32_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_constellation_ground_tracks_ut1_degraded(
    tracks: *const SidereonSatelliteConstellationGroundTracks,
    satellite_index: usize,
    out_degraded: *mut u32,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_constellation_ground_tracks_ut1_degraded";
    clear_outputs!([out_degraded], [tracks]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(require_out(out_degraded, OP, "out_degraded"));
        let tracks = c_try!(require_ref(tracks, OP, "tracks"));
        satellite_degradation(OP, &tracks.degraded, satellite_index, out_degraded)
    })
}

unsafe fn satellite_degradation(
    fn_name: &str,
    degraded: &[Option<DegradeReason>],
    satellite_index: usize,
    out: *mut u32,
) -> SidereonStatus {
    let Some(reason) = degraded.get(satellite_index) else {
        return extra_invalid_arg(
            fn_name,
            format!("satellite_index {satellite_index} out of range"),
        );
    };
    write_degraded(out, *reason);
    SidereonStatus::Ok
}

/// Find the passes of a constellation as sidereon_satellite_constellation_passes, with a
/// stated treatment of instants outside the UT1 table. `options` has the search options
/// and `permissive_ut1`; NULL takes the defaults, which refuse such instants. A satellite
/// that fails has no passes and its error.
/// sidereon_satellite_constellation_passes_ut1_degraded gives the SidereonUt1Degradation
/// of each satellite. Release the passes with sidereon_satellite_constellation_passes_free.
///
/// Safety: constellation is a live handle; station points to its structure; options is
/// NULL or points to its structure; out_passes points to handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_constellation_passes_with_validity(
    constellation: *const SidereonSatelliteConstellation,
    station: *const SidereonGroundStation,
    start_unix_us: i64,
    end_unix_us: i64,
    options: *const SidereonExactPassOptionsV1,
    out_passes: *mut *mut SidereonSatelliteConstellationPasses,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_constellation_passes_with_validity";
    clear_outputs!([out_passes], [constellation, station, options]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_passes = c_try!(require_out(out_passes, OP, "out_passes"));
        if end_unix_us < start_unix_us {
            return map_pass_error(OP, REVERSED_PASS_WINDOW);
        }
        let constellation = c_try!(require_ref(constellation, OP, "constellation"));
        let station = c_try!(require_ref(station, OP, "station"));
        let (options, mode) = c_try!(exact_pass_options_v1_from_c(OP, options));
        let mut passes = SidereonSatelliteConstellationPasses {
            inner: Vec::new(),
            degraded: Vec::with_capacity(constellation.satellites.len()),
            errors: Vec::with_capacity(constellation.satellites.len()),
        };
        for (satellite_index, satellite) in constellation.satellites.iter().enumerate() {
            let found = find_passes_for_satellite_with_validity(
                satellite,
                ground_station_from_c(station),
                UtcInstant::from_unix_microseconds(start_unix_us),
                UtcInstant::from_unix_microseconds(end_unix_us),
                options,
                mode,
            );
            match found {
                Ok(found) => {
                    passes
                        .inner
                        .extend(found.value.iter().map(|pass| SidereonFleetPass {
                            satellite_index,
                            pass: satellite_pass_to_c(pass),
                        }));
                    passes.degraded.push(found.degraded);
                    passes.errors.push(None);
                }
                Err(error) => {
                    passes.degraded.push(None);
                    passes.errors.push(Some(pass_error_value(&error)));
                }
            }
        }
        write_boxed_handle(out_passes, passes);
        SidereonStatus::Ok
    })
}

/// Read the SidereonUt1Degradation of the pass search of a satellite.
///
/// Safety: passes is a live handle; out_degraded points to a uint32_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_satellite_constellation_passes_ut1_degraded(
    passes: *const SidereonSatelliteConstellationPasses,
    satellite_index: usize,
    out_degraded: *mut u32,
) -> SidereonStatus {
    const OP: &str = "sidereon_satellite_constellation_passes_ut1_degraded";
    clear_outputs!([out_degraded], [passes]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(require_out(out_degraded, OP, "out_degraded"));
        let passes = c_try!(require_ref(passes, OP, "passes"));
        satellite_degradation(OP, &passes.degraded, satellite_index, out_degraded)
    })
}

/// Build a grid of look angles as sidereon_coverage_look_angles, with a stated treatment
/// of an instant outside the UT1 table. NULL options refuse it: every cell has the error
/// then. `*out_degraded` is the SidereonUt1Degradation of the instant; it may be NULL.
/// Release the grid with sidereon_coverage_grid_free.
///
/// Safety: tles points to tle_count live handles; stations points to station_count
/// structures; options is NULL or points to its structure; out_degraded is NULL or, like
/// out_grid, writable and disjoint.
#[no_mangle]
pub unsafe extern "C" fn sidereon_coverage_look_angles_with_validity(
    tles: *const *const SidereonTle,
    tle_count: usize,
    stations: *const SidereonGroundStation,
    station_count: usize,
    epoch_unix_us: i64,
    options: *const SidereonLookAngleOptionsV1,
    out_degraded: *mut u32,
    out_grid: *mut *mut SidereonCoverageGrid,
) -> SidereonStatus {
    const OP: &str = "sidereon_coverage_look_angles_with_validity";
    clear_outputs!(
        [out_degraded, out_grid],
        [tles => tle_count, stations => station_count, options],
        [crate::pointee_ranges(tles, tle_count)]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_grid = c_try!(require_out(out_grid, OP, "out_grid"));
        let satellites = c_try!(satellites_of_tles(OP, tles, tle_count));
        let stations: Vec<_> = c_try!(require_slice(stations, station_count, OP, "stations"))
            .iter()
            .map(ground_station_from_c)
            .collect();
        let mode = c_try!(look_angle_options_v1_from_c(OP, options));
        let grid = look_angles_batch_with_validity(
            &satellites,
            &stations,
            UtcInstant::from_unix_microseconds(epoch_unix_us),
            mode,
        );
        write_degraded(out_degraded, grid.degraded);
        write_boxed_handle(
            out_grid,
            SidereonCoverageGrid {
                inner: grid.value,
                station_count,
            },
        );
        SidereonStatus::Ok
    })
}
