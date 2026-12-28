use super::*;

/// A lenient OMM catalog: the records that resolved to the requested system plus
/// the OMM entries that did not. Opaque to C. Create with
/// sidereon_omm_catalog_build_lenient and release with sidereon_omm_catalog_free.
pub struct SidereonOmmCatalog {
    pub(crate) inner: ConstCatalog,
    /// Count of JSON array elements that did not parse into an OMM object at all
    /// (a non-object element, or one that failed field validation). Distinct from
    /// inner.skipped, which holds OMMs that parsed but did not resolve to a record
    /// for the requested system. Surfaced via
    /// sidereon_omm_catalog_malformed_count so a wholly malformed feed is
    /// distinguishable from an empty one.
    pub(crate) malformed: usize,
    /// Parser-level malformed records with their input index and complete cause.
    pub(crate) parser_skipped: Vec<sidereon_core::astro::omm::OmmSkippedRecord>,
}

/// Build a lenient identity catalog for one constellation from a CelesTrak
/// OMM/JSON array. system is one of SidereonGnssSystem and selects which
/// constellation's identity adapter resolves the OMM OBJECT_NAMEs. Every entry
/// that resolves to a PRN for system becomes a record (read with
/// sidereon_omm_catalog_record_count / sidereon_omm_catalog_record); every entry
/// that does not is kept as a skipped identity (read with
/// sidereon_omm_catalog_skipped_count / sidereon_omm_catalog_skipped). Array
/// elements that do not parse into an OMM at all (malformed JSON objects) are
/// neither records nor skipped identities; their count is reported by
/// sidereon_omm_catalog_malformed_count so a wholly malformed feed is
/// distinguishable from an empty one. Unlike sidereon_constellation_build this
/// never fails on an unresolvable name, so it is what a caller feeds a raw
/// combined `gnss` feed. On success writes a newly owned handle to *out_catalog;
/// release it with sidereon_omm_catalog_free.
///
/// Safety: omm_json must point to omm_len readable bytes; out_catalog must point
/// to storage for a SidereonOmmCatalog*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_omm_catalog_build_lenient(
    system: u32,
    omm_json: *const u8,
    omm_len: usize,
    out_catalog: *mut *mut SidereonOmmCatalog,
) -> SidereonStatus {
    crate::engine_error::engine_error_operation_boundary(
        "sidereon_omm_catalog_build_lenient",
        SidereonStatus::Panic,
        || {
            let out_catalog = c_try!(require_out(
                out_catalog,
                "sidereon_omm_catalog_build_lenient",
                "out_catalog"
            ));
            let inputs = (|| {
                let system = gnss_system_from_c_code(
                    "sidereon_omm_catalog_build_lenient",
                    "system",
                    system,
                )?;
                let bytes = require_slice(
                    omm_json,
                    omm_len,
                    "sidereon_omm_catalog_build_lenient",
                    "omm_json",
                )?;
                let text = str::from_utf8(bytes)
                    .map_err(|_| {
                        set_last_error(
                            "sidereon_omm_catalog_build_lenient: omm_json is not valid UTF-8"
                                .to_string(),
                        );
                        SidereonStatus::InvalidToken
                    })?
                    .to_owned();
                Ok::<_, SidereonStatus>((system, text))
            })();
            *out_catalog = ptr::null_mut();
            let (system, omm_text) = c_try!(inputs);
            let omm_array = match parse_omm_json_array(&omm_text) {
                Ok(omm_array) => omm_array,
                Err(err) => {
                    crate::engine_error::record_engine_error(
                        crate::engine_error::SidereonEngineErrorFamily::Omm,
                        "sidereon_omm_catalog_build_lenient",
                        crate::engine_error::omm_error_value(&err),
                    );
                    set_last_error(format!("sidereon_omm_catalog_build_lenient: {err}"));
                    return SidereonStatus::InvalidArgument;
                }
            };
            let malformed = omm_array.skipped.len();
            let catalog = from_celestrak_omm_lenient(system, &omm_array.omms);
            write_boxed_handle(
                out_catalog,
                SidereonOmmCatalog {
                    inner: catalog,
                    malformed,
                    parser_skipped: omm_array.skipped,
                },
            );
            SidereonStatus::Ok
        },
    )
}

/// Return one parser-level malformed JSON array record as owned JSON detail.
/// This collection is distinct from catalog identity skips, available through
/// sidereon_omm_catalog_skipped_count and sidereon_omm_catalog_skipped.
/// The payload preserves the original zero-based index and recursively typed
/// OMM parse error. Uses the standard two-pass byte-copy contract.
///
/// Safety: catalog is a live catalog handle; out_index, out_written and
/// out_required point to writable size_t values; out is NULL only when len is 0
/// or points to len writable bytes.
#[no_mangle]
pub unsafe extern "C" fn sidereon_omm_catalog_malformed_record(
    catalog: *const SidereonOmmCatalog,
    index: usize,
    out_index: *mut usize,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_index, out_written, out_required; out => len], [catalog]);
    ffi_boundary(
        "sidereon_omm_catalog_malformed_record",
        SidereonStatus::Panic,
        || {
            c_try!(reject_output_overlaps_handle(
                "sidereon_omm_catalog_malformed_record",
                out_index,
                "out_index",
                catalog,
                "catalog"
            ));
            c_try!(reject_output_overlaps_handle(
                "sidereon_omm_catalog_malformed_record",
                out_written,
                "out_written",
                catalog,
                "catalog"
            ));
            c_try!(reject_output_overlaps_handle(
                "sidereon_omm_catalog_malformed_record",
                out_required,
                "out_required",
                catalog,
                "catalog"
            ));
            c_try!(reject_outputs_overlapping_handle(
                "sidereon_omm_catalog_malformed_record",
                &[
                    (out.cast(), size_of::<u8>(), len, "out"),
                    (out_index.cast(), size_of::<usize>(), 1, "out_index"),
                    (out_written.cast(), size_of::<usize>(), 1, "out_written"),
                    (out_required.cast(), size_of::<usize>(), 1, "out_required")
                ],
                catalog,
                "catalog"
            ));
            let out_index = c_try!(require_out(
                out_index,
                "sidereon_omm_catalog_malformed_record",
                "out_index"
            ));
            *out_index = 0;
            c_try!(init_copy_counts(
                "sidereon_omm_catalog_malformed_record",
                out_written,
                out_required
            ));
            let catalog = c_try!(require_ref(
                catalog,
                "sidereon_omm_catalog_malformed_record",
                "catalog"
            ));
            let Some(skipped) = catalog.parser_skipped.get(index) else {
                set_last_error(format!("sidereon_omm_catalog_malformed_record: index {index} out of range ({} records)", catalog.parser_skipped.len()));
                return SidereonStatus::InvalidArgument;
            };
            let payload = serde_json::json!({
                "index": skipped.index,
                "error": crate::engine_error::omm_error_value(&skipped.reason),
            })
            .to_string();
            c_try!(copy_prefix_to_c(
                "sidereon_omm_catalog_malformed_record",
                "out",
                payload.as_bytes(),
                out,
                len,
                out_written,
                out_required
            ));
            *out_index = skipped.index;
            SidereonStatus::Ok
        },
    )
}

/// Write the number of resolved records in the catalog to *out_count.
///
/// Safety: catalog must be a live handle from sidereon_omm_catalog_build_lenient;
/// out_count must point to a size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_omm_catalog_record_count(
    catalog: *const SidereonOmmCatalog,
    out_count: *mut usize,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_omm_catalog_record_count",
        SidereonStatus::Panic,
        || {
            let out_count = c_try!(require_out(
                out_count,
                "sidereon_omm_catalog_record_count",
                "out_count"
            ));
            c_try!(reject_output_overlaps_handle(
                "sidereon_omm_catalog_record_count",
                out_count,
                "out_count",
                catalog,
                "catalog"
            ));
            *out_count = 0;
            let catalog = c_try!(require_ref(
                catalog,
                "sidereon_omm_catalog_record_count",
                "catalog"
            ));
            *out_count = catalog.inner.records.len();
            SidereonStatus::Ok
        },
    )
}

/// Copy one resolved record (by zero-based index, ascending (system, prn) order)
/// into *out_record. The fields match sidereon_constellation_record. Fails with
/// SIDEREON_STATUS_INVALID_ARGUMENT if index is out of range (see
/// sidereon_omm_catalog_record_count).
///
/// Safety: catalog must be a live handle; out_record must point to a
/// SidereonConstellationRecord.
#[no_mangle]
pub unsafe extern "C" fn sidereon_omm_catalog_record(
    catalog: *const SidereonOmmCatalog,
    index: usize,
    out_record: *mut SidereonConstellationRecord,
) -> SidereonStatus {
    clear_outputs!([out_record], [catalog]);
    ffi_boundary("sidereon_omm_catalog_record", SidereonStatus::Panic, || {
        let out_record = c_try!(require_out(
            out_record,
            "sidereon_omm_catalog_record",
            "out_record"
        ));
        c_try!(reject_output_overlaps_handle(
            "sidereon_omm_catalog_record",
            out_record,
            "out_record",
            catalog,
            "catalog"
        ));
        let catalog = c_try!(require_ref(
            catalog,
            "sidereon_omm_catalog_record",
            "catalog"
        ));
        let Some(record) = catalog.inner.records.get(index) else {
            set_last_error(format!(
                "sidereon_omm_catalog_record: index {index} out of range ({} records)",
                catalog.inner.records.len()
            ));
            return SidereonStatus::InvalidArgument;
        };
        *out_record = const_record_to_c(record);
        SidereonStatus::Ok
    })
}

/// Write the number of skipped (unresolved) OMM entries to *out_count.
///
/// Safety: catalog must be a live handle; out_count must point to a size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_omm_catalog_skipped_count(
    catalog: *const SidereonOmmCatalog,
    out_count: *mut usize,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_omm_catalog_skipped_count",
        SidereonStatus::Panic,
        || {
            let out_count = c_try!(require_out(
                out_count,
                "sidereon_omm_catalog_skipped_count",
                "out_count"
            ));
            c_try!(reject_output_overlaps_handle(
                "sidereon_omm_catalog_skipped_count",
                out_count,
                "out_count",
                catalog,
                "catalog"
            ));
            *out_count = 0;
            let catalog = c_try!(require_ref(
                catalog,
                "sidereon_omm_catalog_skipped_count",
                "catalog"
            ));
            *out_count = catalog.inner.skipped.len();
            SidereonStatus::Ok
        },
    )
}

/// Write the number of JSON array elements that did not parse into an OMM object
/// at all to *out_count. These are neither records nor skipped identities (the
/// element carried no usable OMM); a nonzero count on an otherwise empty catalog
/// means the feed was malformed rather than empty.
///
/// Safety: catalog must be a live handle; out_count must point to a size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_omm_catalog_malformed_count(
    catalog: *const SidereonOmmCatalog,
    out_count: *mut usize,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_omm_catalog_malformed_count",
        SidereonStatus::Panic,
        || {
            let out_count = c_try!(require_out(
                out_count,
                "sidereon_omm_catalog_malformed_count",
                "out_count"
            ));
            c_try!(reject_output_overlaps_handle(
                "sidereon_omm_catalog_malformed_count",
                out_count,
                "out_count",
                catalog,
                "catalog"
            ));
            *out_count = 0;
            let catalog = c_try!(require_ref(
                catalog,
                "sidereon_omm_catalog_malformed_count",
                "catalog"
            ));
            *out_count = catalog.malformed;
            SidereonStatus::Ok
        },
    )
}

/// Copy one skipped OMM entry (by zero-based index, in input order) into *out.
/// The object name itself, when present, is retrieved with
/// sidereon_omm_catalog_skipped_object_name. Fails with
/// SIDEREON_STATUS_INVALID_ARGUMENT if index is out of range (see
/// sidereon_omm_catalog_skipped_count).
///
/// Safety: catalog must be a live handle; out must point to a SidereonSkippedOmm.
#[no_mangle]
pub unsafe extern "C" fn sidereon_omm_catalog_skipped(
    catalog: *const SidereonOmmCatalog,
    index: usize,
    out: *mut SidereonSkippedOmm,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_omm_catalog_skipped",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(out, "sidereon_omm_catalog_skipped", "out"));
            c_try!(reject_output_overlaps_handle(
                "sidereon_omm_catalog_skipped",
                out,
                "out",
                catalog,
                "catalog"
            ));
            *out = SidereonSkippedOmm {
                norad_id_present: false,
                norad_id: 0,
                object_name_present: false,
            };
            let catalog = c_try!(require_ref(
                catalog,
                "sidereon_omm_catalog_skipped",
                "catalog"
            ));
            let Some(skipped) = catalog.inner.skipped.get(index) else {
                set_last_error(format!(
                    "sidereon_omm_catalog_skipped: index {index} out of range ({} entries)",
                    catalog.inner.skipped.len()
                ));
                return SidereonStatus::InvalidArgument;
            };
            *out = SidereonSkippedOmm {
                norad_id_present: skipped.norad_id.is_some(),
                norad_id: skipped.norad_id.unwrap_or(0),
                object_name_present: skipped.object_name.is_some(),
            };
            SidereonStatus::Ok
        },
    )
}

/// Copy the OBJECT_NAME of one skipped OMM entry (by zero-based index) into out
/// using the variable-length output contract documented at the top of the header.
/// The output is the UTF-8 name bytes and is not null-terminated. When the entry
/// carried no object name (object_name_present is false in
/// sidereon_omm_catalog_skipped), *out_required is 0 and nothing is written. Fails
/// with SIDEREON_STATUS_INVALID_ARGUMENT if index is out of range.
///
/// Safety: catalog must be a live handle; out must point to at least len writable
/// bytes or be NULL when len is 0; out_written and out_required must point to
/// size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_omm_catalog_skipped_object_name(
    catalog: *const SidereonOmmCatalog,
    index: usize,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [catalog]);
    ffi_boundary(
        "sidereon_omm_catalog_skipped_object_name",
        SidereonStatus::Panic,
        || {
            c_try!(reject_output_overlaps_handle(
                "sidereon_omm_catalog_skipped_object_name",
                out_written,
                "out_written",
                catalog,
                "catalog"
            ));
            c_try!(reject_output_overlaps_handle(
                "sidereon_omm_catalog_skipped_object_name",
                out_required,
                "out_required",
                catalog,
                "catalog"
            ));
            c_try!(reject_outputs_overlapping_handle(
                "sidereon_omm_catalog_skipped_object_name",
                &[
                    (out.cast(), size_of::<u8>(), len, "out"),
                    (out_written.cast(), size_of::<usize>(), 1, "out_written"),
                    (out_required.cast(), size_of::<usize>(), 1, "out_required")
                ],
                catalog,
                "catalog"
            ));
            c_try!(init_copy_counts(
                "sidereon_omm_catalog_skipped_object_name",
                out_written,
                out_required
            ));
            let catalog = c_try!(require_ref(
                catalog,
                "sidereon_omm_catalog_skipped_object_name",
                "catalog"
            ));
            let Some(skipped) = catalog.inner.skipped.get(index) else {
                set_last_error(format!(
                    "sidereon_omm_catalog_skipped_object_name: index {index} out of range ({} entries)",
                    catalog.inner.skipped.len()
                ));
                return SidereonStatus::InvalidArgument;
            };
            let name_bytes: &[u8] = skipped
                .object_name
                .as_deref()
                .map(str::as_bytes)
                .unwrap_or(&[]);
            c_try!(copy_prefix_to_c(
                "sidereon_omm_catalog_skipped_object_name",
                "out",
                name_bytes,
                out,
                len,
                out_written,
                out_required,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Release a lenient OMM catalog handle from sidereon_omm_catalog_build_lenient.
/// Passing NULL is a no-op.
///
/// Safety: catalog must be NULL or a live handle from
/// sidereon_omm_catalog_build_lenient that has not already been freed.
#[no_mangle]
pub unsafe extern "C" fn sidereon_omm_catalog_free(catalog: *mut SidereonOmmCatalog) {
    ffi_boundary("sidereon_omm_catalog_free", (), || {
        free_boxed(catalog);
    });
}

// === Integer least-squares (LAMBDA) ambiguity kernel =======================
//
// Wraps sidereon_core::ils::{lambda_ils_search, bounded_ils_search}: the
// standalone integer-ambiguity resolution kernels. Inputs are the float
// ambiguity vector and its covariance (row-major, n x n); outputs are the best
// integer vector plus the ratio-test verdict and scores. These are pure compute
// (no engine state), exposed here so a C caller can resolve ambiguities without
// the full RTK/PPP solve.

// --- OMM (sidereon_core::astro::omm) reader + serializers --------------------

/// A parsed Orbit Mean-Elements Message. Opaque to C. Create with
/// sidereon_omm_parse_kvn / _xml / _json; serialize with sidereon_omm_to_kvn /
/// _xml / _json; release with sidereon_omm_free.
pub struct SidereonOmm {
    pub(crate) inner: sidereon_core::astro::omm::Omm,
}

/// Detached numeric result of bridging an OMM into SGP4 elements.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct SidereonOmmElementSet {
    /// Split Julian-date whole component.
    pub epoch_whole: f64,
    /// Split Julian-date fractional component.
    pub epoch_fraction: f64,
    /// SGP4 B-star drag term after OMM bridge policy.
    pub bstar: f64,
    /// Whether mean_motion_dot is present.
    pub mean_motion_dot_present: bool,
    /// First mean-motion derivative when present, otherwise zero.
    pub mean_motion_dot: f64,
    /// Whether mean_motion_double_dot is present.
    pub mean_motion_double_dot_present: bool,
    /// Second mean-motion derivative when present, otherwise zero.
    pub mean_motion_double_dot: f64,
    /// Dimensionless eccentricity.
    pub eccentricity: f64,
    /// Argument of perigee in degrees.
    pub argument_of_perigee_deg: f64,
    /// Inclination in degrees.
    pub inclination_deg: f64,
    /// Mean anomaly in degrees.
    pub mean_anomaly_deg: f64,
    /// Mean motion in revolutions per day.
    pub mean_motion_rev_per_day: f64,
    /// Right ascension of ascending node in degrees.
    pub right_ascension_deg: f64,
    /// Whether catalog_number is present.
    pub catalog_number_present: bool,
    /// NORAD catalog number when present, otherwise zero.
    pub catalog_number: u32,
    /// Whether omm_epoch_days is present.
    pub omm_epoch_days_present: bool,
    /// python-sgp4 OMM initialization epoch when present, otherwise zero.
    pub omm_epoch_days: f64,
}

/// Copy the complete parsed OMM value, including non-wire in-memory SGP4
/// side channels, as detached JSON. Unlike the CCSDS serializers this snapshot
/// retains comments by block, exact_sgp4_epoch, and the derived-field policy.
///
/// Safety: omm is a live handle; out points to len writable bytes or NULL when
/// len is zero; out_written and out_required point to writable size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_omm_snapshot_json(
    omm: *const SidereonOmm,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [omm]);
    crate::engine_error::engine_error_operation_boundary(
        "sidereon_omm_snapshot_json",
        SidereonStatus::Panic,
        || {
            omm_encode(
                "sidereon_omm_snapshot_json",
                omm,
                out,
                len,
                out_written,
                out_required,
                |value| {
                    if !omm_numeric_fields_finite(value) {
                        return Err(sidereon_core::astro::omm::OmmError::Field(
                            "snapshot contains a non-finite numeric field".to_owned(),
                        ));
                    }
                    let mut snapshot = serde_json::to_value(value).map_err(|error| {
                        sidereon_core::astro::omm::OmmError::Field(format!(
                            "snapshot serialization failed: {error}"
                        ))
                    })?;
                    let object = snapshot.as_object_mut().ok_or_else(|| {
                        sidereon_core::astro::omm::OmmError::Field(
                            "snapshot serialization did not produce an object".to_owned(),
                        )
                    })?;
                    for (key, default) in [
                        ("ccsds_omm_vers", serde_json::Value::Null),
                        ("classification", serde_json::Value::Null),
                        ("creation_date", serde_json::Value::Null),
                        ("originator", serde_json::Value::Null),
                        ("message_id", serde_json::Value::Null),
                        ("object_name", serde_json::Value::Null),
                        ("object_id", serde_json::Value::Null),
                        ("center_name", serde_json::Value::Null),
                        ("ref_frame", serde_json::Value::Null),
                        ("ref_frame_epoch", serde_json::Value::Null),
                        ("time_system", serde_json::Value::Null),
                        ("mean_element_theory", serde_json::Value::Null),
                        ("mean_motion", serde_json::Value::Null),
                        ("semi_major_axis_km", serde_json::Value::Null),
                        ("gm_km3_s2", serde_json::Value::Null),
                        ("spacecraft", serde_json::Value::Null),
                        ("ephemeris_type", serde_json::Value::Null),
                        ("classification_type", serde_json::Value::Null),
                        ("norad_cat_id", serde_json::Value::Null),
                        ("element_set_no", serde_json::Value::Null),
                        ("rev_at_epoch", serde_json::Value::Null),
                        ("bstar", serde_json::Value::Null),
                        ("bterm_m2_kg", serde_json::Value::Null),
                        ("mean_motion_dot", serde_json::Value::Null),
                        ("mean_motion_ddot", serde_json::Value::Null),
                        ("agom_m2_kg", serde_json::Value::Null),
                        ("covariance", serde_json::Value::Null),
                        ("user_defined", serde_json::json!([])),
                        (
                            "comments",
                            serde_json::json!({
                                "header": [], "metadata": [], "mean_elements": [],
                                "tle_parameters": [], "user_defined": []
                            }),
                        ),
                    ] {
                        object.entry(key.to_owned()).or_insert(default);
                    }
                    if let Some(spacecraft) =
                        object.get_mut("spacecraft").and_then(|v| v.as_object_mut())
                    {
                        spacecraft
                            .entry("comments")
                            .or_insert(serde_json::json!([]));
                    }
                    if let Some(covariance) =
                        object.get_mut("covariance").and_then(|v| v.as_object_mut())
                    {
                        covariance
                            .entry("comments")
                            .or_insert(serde_json::json!([]));
                    }
                    if let Some(epoch) = object.get_mut("epoch").and_then(|v| v.as_object_mut()) {
                        epoch.entry("femtosecond").or_insert(serde_json::json!(0));
                    }
                    if let Some(comments) =
                        object.get_mut("comments").and_then(|v| v.as_object_mut())
                    {
                        for key in [
                            "header",
                            "metadata",
                            "mean_elements",
                            "tle_parameters",
                            "user_defined",
                        ] {
                            comments.entry(key).or_insert(serde_json::json!([]));
                        }
                    }
                    object.insert(
                        "exact_sgp4_epoch".to_owned(),
                        value.exact_sgp4_epoch.map_or(
                            serde_json::Value::Null,
                            |epoch| serde_json::json!({ "whole": epoch.0, "fraction": epoch.1 }),
                        ),
                    );
                    object.insert(
                        "quantize_tle_derived_fields".to_owned(),
                        serde_json::Value::Bool(value.quantize_tle_derived_fields),
                    );
                    serde_json::to_string(&snapshot).map_err(|error| {
                        sidereon_core::astro::omm::OmmError::Field(format!(
                            "snapshot serialization failed: {error}"
                        ))
                    })
                },
            )
        },
    )
}

fn omm_numeric_fields_finite(value: &sidereon_core::astro::omm::Omm) -> bool {
    let finite = |v: Option<f64>| v.is_none_or(f64::is_finite);
    [
        value.eccentricity,
        value.inclination_deg,
        value.ra_of_asc_node_deg,
        value.arg_of_pericenter_deg,
        value.mean_anomaly_deg,
    ]
    .into_iter()
    .all(f64::is_finite)
        && [
            value.mean_motion,
            value.semi_major_axis_km,
            value.gm_km3_s2,
            value.bstar,
            value.bterm_m2_kg,
            value.mean_motion_dot,
            value.mean_motion_ddot,
            value.agom_m2_kg,
        ]
        .into_iter()
        .all(finite)
        && finite(value.spacecraft.as_ref().and_then(|s| s.mass_kg))
        && finite(value.spacecraft.as_ref().and_then(|s| s.solar_rad_area_m2))
        && finite(value.spacecraft.as_ref().and_then(|s| s.solar_rad_coeff))
        && finite(value.spacecraft.as_ref().and_then(|s| s.drag_area_m2))
        && finite(value.spacecraft.as_ref().and_then(|s| s.drag_coeff))
        && value
            .covariance
            .as_ref()
            .is_none_or(|c| c.lower_triangle.iter().all(|v| v.is_finite()))
        && value
            .exact_sgp4_epoch
            .is_none_or(|e| e.0.is_finite() && e.1.is_finite())
}

struct StrictOmmJsonValue;

impl<'de> serde::de::DeserializeSeed<'de> for StrictOmmJsonValue {
    type Value = serde_json::Value;

    fn deserialize<D: serde::Deserializer<'de>>(
        self,
        deserializer: D,
    ) -> Result<Self::Value, D::Error> {
        deserializer.deserialize_any(StrictOmmJsonVisitor)
    }
}

struct StrictOmmJsonVisitor;

impl<'de> serde::de::Visitor<'de> for StrictOmmJsonVisitor {
    type Value = serde_json::Value;

    fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("a JSON value with unique object keys")
    }

    fn visit_unit<E: serde::de::Error>(self) -> Result<Self::Value, E> {
        Ok(serde_json::Value::Null)
    }
    fn visit_none<E: serde::de::Error>(self) -> Result<Self::Value, E> {
        Ok(serde_json::Value::Null)
    }
    fn visit_bool<E: serde::de::Error>(self, value: bool) -> Result<Self::Value, E> {
        Ok(serde_json::Value::Bool(value))
    }
    fn visit_i64<E: serde::de::Error>(self, value: i64) -> Result<Self::Value, E> {
        Ok(serde_json::Value::Number(value.into()))
    }
    fn visit_u64<E: serde::de::Error>(self, value: u64) -> Result<Self::Value, E> {
        Ok(serde_json::Value::Number(value.into()))
    }
    fn visit_f64<E: serde::de::Error>(self, value: f64) -> Result<Self::Value, E> {
        serde_json::Number::from_f64(value)
            .map(serde_json::Value::Number)
            .ok_or_else(|| E::custom("non-finite JSON number"))
    }
    fn visit_str<E: serde::de::Error>(self, value: &str) -> Result<Self::Value, E> {
        Ok(serde_json::Value::String(value.to_owned()))
    }
    fn visit_string<E: serde::de::Error>(self, value: String) -> Result<Self::Value, E> {
        Ok(serde_json::Value::String(value))
    }

    fn visit_seq<A: serde::de::SeqAccess<'de>>(
        self,
        mut sequence: A,
    ) -> Result<Self::Value, A::Error> {
        let mut values = Vec::new();
        while let Some(value) = sequence.next_element_seed(StrictOmmJsonValue)? {
            values.push(value);
        }
        Ok(serde_json::Value::Array(values))
    }

    fn visit_map<A: serde::de::MapAccess<'de>>(
        self,
        mut entries: A,
    ) -> Result<Self::Value, A::Error> {
        let mut values = serde_json::Map::new();
        while let Some(key) = entries.next_key::<String>()? {
            let value = entries.next_value_seed(StrictOmmJsonValue)?;
            if let Some(first) = values.get(&key) {
                return Err(serde::de::Error::custom(format!(
                    "duplicate JSON key {key:?}: first={}, second={value}",
                    first
                )));
            }
            values.insert(key, value);
        }
        Ok(serde_json::Value::Object(values))
    }
}

/// Construct an OMM from the exact detached snapshot schema emitted by
/// sidereon_omm_snapshot_json. Unknown or missing keys are refused.
///
/// Safety: data points to len readable UTF-8 bytes; out_omm points to writable
/// storage for a SidereonOmm pointer.
#[no_mangle]
pub unsafe extern "C" fn sidereon_omm_from_snapshot_json(
    data: *const u8,
    len: usize,
    out_omm: *mut *mut SidereonOmm,
) -> SidereonStatus {
    crate::engine_error::engine_error_operation_boundary(
        "sidereon_omm_from_snapshot_json",
        SidereonStatus::Panic,
        || {
            let out_omm = c_try!(require_out(
                out_omm,
                "sidereon_omm_from_snapshot_json",
                "out_omm"
            ));
            let out_range = c_try!(checked_output_range(
                "sidereon_omm_from_snapshot_json",
                out_omm,
                1,
                "out_omm"
            ));
            if len != 0 && !data.is_null() {
                let data_range = c_try!(checked_output_range(
                    "sidereon_omm_from_snapshot_json",
                    data.cast_mut(),
                    len,
                    "data"
                ));
                c_try!(reject_overlapping_outputs(
                    "sidereon_omm_from_snapshot_json",
                    data_range,
                    out_range,
                    "data",
                    "out_omm"
                ));
            }
            let bytes_result = require_slice(data, len, "sidereon_omm_from_snapshot_json", "data");
            *out_omm = ptr::null_mut();
            let bytes = c_try!(bytes_result).to_vec();
            let parsed = (|| -> Result<_, sidereon_core::astro::omm::OmmError> {
                let mut deserializer = serde_json::Deserializer::from_slice(&bytes);
                let mut value: serde_json::Value =
                    serde::de::DeserializeSeed::deserialize(StrictOmmJsonValue, &mut deserializer)
                        .map_err(|e| {
                            sidereon_core::astro::omm::OmmError::Field(format!(
                                "invalid snapshot JSON: {e}"
                            ))
                        })?;
                deserializer.end().map_err(|e| {
                    sidereon_core::astro::omm::OmmError::Field(format!(
                        "invalid trailing snapshot JSON: {e}"
                    ))
                })?;
                let object = value.as_object_mut().ok_or_else(|| {
                    sidereon_core::astro::omm::OmmError::Field("snapshot must be an object".into())
                })?;
                const REQUIRED: &[&str] = &[
                    "ccsds_omm_vers",
                    "classification",
                    "creation_date",
                    "originator",
                    "message_id",
                    "object_name",
                    "object_id",
                    "center_name",
                    "ref_frame",
                    "ref_frame_epoch",
                    "time_system",
                    "mean_element_theory",
                    "epoch",
                    "mean_motion",
                    "semi_major_axis_km",
                    "eccentricity",
                    "inclination_deg",
                    "ra_of_asc_node_deg",
                    "arg_of_pericenter_deg",
                    "mean_anomaly_deg",
                    "gm_km3_s2",
                    "spacecraft",
                    "ephemeris_type",
                    "classification_type",
                    "norad_cat_id",
                    "element_set_no",
                    "rev_at_epoch",
                    "bstar",
                    "bterm_m2_kg",
                    "mean_motion_dot",
                    "mean_motion_ddot",
                    "agom_m2_kg",
                    "covariance",
                    "user_defined",
                    "comments",
                    "exact_sgp4_epoch",
                    "quantize_tle_derived_fields",
                ];
                if object.len() != REQUIRED.len()
                    || object.keys().any(|key| !REQUIRED.contains(&key.as_str()))
                    || REQUIRED.iter().any(|key| !object.contains_key(*key))
                {
                    return Err(sidereon_core::astro::omm::OmmError::Field(
                        "snapshot keys do not match the complete OMM schema".into(),
                    ));
                }
                let validate = |field: &str, value: &serde_json::Value, keys: &[&str]| {
                    let object = value.as_object().ok_or_else(|| {
                        sidereon_core::astro::omm::OmmError::Field(format!(
                            "{field} must be an object"
                        ))
                    })?;
                    if object.len() != keys.len()
                        || object.keys().any(|key| !keys.contains(&key.as_str()))
                        || keys.iter().any(|key| !object.contains_key(*key))
                    {
                        return Err(sidereon_core::astro::omm::OmmError::Field(format!(
                            "{field} keys do not match its schema"
                        )));
                    }
                    Ok::<(), sidereon_core::astro::omm::OmmError>(())
                };
                validate(
                    "epoch",
                    &object["epoch"],
                    &[
                        "year",
                        "month",
                        "day",
                        "hour",
                        "minute",
                        "second",
                        "microsecond",
                        "femtosecond",
                    ],
                )?;
                validate(
                    "comments",
                    &object["comments"],
                    &[
                        "header",
                        "metadata",
                        "mean_elements",
                        "tle_parameters",
                        "user_defined",
                    ],
                )?;
                let user_defined = object["user_defined"].as_array().ok_or_else(|| {
                    sidereon_core::astro::omm::OmmError::Field(
                        "user_defined must be an array".into(),
                    )
                })?;
                for (index, row) in user_defined.iter().enumerate() {
                    validate(
                        &format!("user_defined[{index}]"),
                        row,
                        &["parameter", "value"],
                    )?;
                }
                for field in ["spacecraft", "covariance"] {
                    if let Some(nested) = object[field].as_object() {
                        let keys: &[&str] = if field == "spacecraft" {
                            &[
                                "comments",
                                "mass_kg",
                                "solar_rad_area_m2",
                                "solar_rad_coeff",
                                "drag_area_m2",
                                "drag_coeff",
                            ]
                        } else {
                            &["comments", "cov_ref_frame", "lower_triangle"]
                        };
                        validate(field, &serde_json::Value::Object(nested.clone()), keys)?;
                    } else if !object[field].is_null() {
                        return Err(sidereon_core::astro::omm::OmmError::Field(format!(
                            "{field} must be null or an object"
                        )));
                    }
                }
                let exact = object.get("exact_sgp4_epoch").unwrap();
                if let Some(epoch) = exact.as_object() {
                    validate(
                        "exact_sgp4_epoch",
                        &serde_json::Value::Object(epoch.clone()),
                        &["whole", "fraction"],
                    )?;
                } else if !exact.is_null() {
                    return Err(sidereon_core::astro::omm::OmmError::Field(
                        "exact_sgp4_epoch must be null or a split epoch".into(),
                    ));
                }
                let epoch_json = object.get("exact_sgp4_epoch").cloned().unwrap();
                let quantize = object
                    .get("quantize_tle_derived_fields")
                    .and_then(serde_json::Value::as_bool)
                    .ok_or_else(|| {
                        sidereon_core::astro::omm::OmmError::Field(
                            "quantize_tle_derived_fields must be boolean".into(),
                        )
                    })?;
                object.remove("exact_sgp4_epoch");
                object.remove("quantize_tle_derived_fields");
                let mut omm: sidereon_core::astro::omm::Omm = serde_json::from_value(value)
                    .map_err(|e| {
                        sidereon_core::astro::omm::OmmError::Field(format!(
                            "invalid OMM snapshot: {e}"
                        ))
                    })?;
                if let Some(epoch) = epoch_json.as_object() {
                    let whole = epoch
                        .get("whole")
                        .and_then(serde_json::Value::as_f64)
                        .ok_or_else(|| {
                            sidereon_core::astro::omm::OmmError::Field(
                                "exact epoch whole must be numeric".into(),
                            )
                        })?;
                    let fraction = epoch
                        .get("fraction")
                        .and_then(serde_json::Value::as_f64)
                        .ok_or_else(|| {
                            sidereon_core::astro::omm::OmmError::Field(
                                "exact epoch fraction must be numeric".into(),
                            )
                        })?;
                    if !whole.is_finite() || !fraction.is_finite() {
                        return Err(sidereon_core::astro::omm::OmmError::Field(
                            "exact epoch must be finite".into(),
                        ));
                    }
                    omm.exact_sgp4_epoch =
                        Some(sidereon_core::astro::sgp4::JulianDate(whole, fraction));
                }
                omm.quantize_tle_derived_fields = quantize;
                if !omm_numeric_fields_finite(&omm) {
                    return Err(sidereon_core::astro::omm::OmmError::Field(
                        "snapshot contains a non-finite numeric field".into(),
                    ));
                }
                let mut validation = omm.clone();
                validation.comments = Default::default();
                if let Some(spacecraft) = validation.spacecraft.as_mut() {
                    spacecraft.comments.clear();
                }
                if let Some(covariance) = validation.covariance.as_mut() {
                    covariance.comments.clear();
                }
                sidereon_core::astro::omm::encode_json_discarding_comments(&validation)?;
                Ok(omm)
            })();
            match parsed {
                Ok(inner) => {
                    write_boxed_handle(out_omm, SidereonOmm { inner });
                    SidereonStatus::Ok
                }
                Err(error) => {
                    crate::engine_error::record_engine_error(
                        crate::engine_error::SidereonEngineErrorFamily::Omm,
                        "sidereon_omm_from_snapshot_json",
                        crate::engine_error::omm_error_value(&error),
                    );
                    set_last_error(format!("sidereon_omm_from_snapshot_json: {error}"));
                    SidereonStatus::InvalidArgument
                }
            }
        },
    )
}

/// Convert an OMM to its exact core SGP4 ElementSet, retaining optional values
/// with explicit presence flags. On bridge refusal the typed OMM error is
/// available through the engine-error payload API.
///
/// Safety: omm is a live handle and out points to writable
/// SidereonOmmElementSet storage disjoint from omm.
#[no_mangle]
pub unsafe extern "C" fn sidereon_omm_to_element_set(
    omm: *const SidereonOmm,
    out: *mut SidereonOmmElementSet,
) -> SidereonStatus {
    crate::engine_error::engine_error_operation_boundary(
        "sidereon_omm_to_element_set",
        SidereonStatus::Panic,
        || {
            c_try!(reject_output_overlaps_handle(
                "sidereon_omm_to_element_set",
                out,
                "out",
                omm,
                "omm",
            ));
            let out = c_try!(require_out(out, "sidereon_omm_to_element_set", "out"));
            *out = SidereonOmmElementSet::default();
            let omm = c_try!(require_ref(omm, "sidereon_omm_to_element_set", "omm"));
            let elements = match omm.inner.to_element_set() {
                Ok(elements) => elements,
                Err(error) => {
                    crate::engine_error::record_engine_error(
                        crate::engine_error::SidereonEngineErrorFamily::Omm,
                        "sidereon_omm_to_element_set",
                        crate::engine_error::omm_error_value(&error),
                    );
                    set_last_error(format!("sidereon_omm_to_element_set: {error}"));
                    return SidereonStatus::InvalidArgument;
                }
            };
            *out = omm_element_set_to_c(&elements);
            SidereonStatus::Ok
        },
    )
}

/// Parse an OMM from KVN text. On success writes a newly owned handle to
/// *out_omm. Delegates to sidereon_core::astro::omm::parse_kvn.
///
/// Safety: data points to len readable bytes; out_omm points to a SidereonOmm*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_omm_parse_kvn(
    data: *const u8,
    len: usize,
    out_omm: *mut *mut SidereonOmm,
) -> SidereonStatus {
    crate::engine_error::engine_error_operation_boundary(
        "sidereon_omm_parse_kvn",
        SidereonStatus::Panic,
        || {
            omm_parse(
                "sidereon_omm_parse_kvn",
                data,
                len,
                out_omm,
                sidereon_core::astro::omm::parse_kvn,
            )
        },
    )
}

/// Parse an OMM from XML text. On success writes a newly owned handle to
/// *out_omm. Delegates to sidereon_core::astro::omm::parse_xml.
///
/// Safety: data points to len readable bytes; out_omm points to a SidereonOmm*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_omm_parse_xml(
    data: *const u8,
    len: usize,
    out_omm: *mut *mut SidereonOmm,
) -> SidereonStatus {
    crate::engine_error::engine_error_operation_boundary(
        "sidereon_omm_parse_xml",
        SidereonStatus::Panic,
        || {
            omm_parse(
                "sidereon_omm_parse_xml",
                data,
                len,
                out_omm,
                sidereon_core::astro::omm::parse_xml,
            )
        },
    )
}

/// Parse an OMM from JSON text (a single OMM object). On success writes a newly
/// owned handle to *out_omm. Delegates to sidereon_core::astro::omm::parse_json.
///
/// Safety: data points to len readable bytes; out_omm points to a SidereonOmm*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_omm_parse_json(
    data: *const u8,
    len: usize,
    out_omm: *mut *mut SidereonOmm,
) -> SidereonStatus {
    crate::engine_error::engine_error_operation_boundary(
        "sidereon_omm_parse_json",
        SidereonStatus::Panic,
        || {
            omm_parse(
                "sidereon_omm_parse_json",
                data,
                len,
                out_omm,
                sidereon_core::astro::omm::parse_json,
            )
        },
    )
}

/// Serialize an OMM to KVN text (not null-terminated). Round-trips with
/// sidereon_omm_parse_kvn. Variable-length output contract. Delegates to
/// sidereon_core::astro::omm::encode_kvn.
/// Fails with SIDEREON_STATUS_INVALID_ARGUMENT when the writer refuses the
/// message, naming the item it cannot write.
///
/// Safety: omm is a live handle; out points to len writable bytes or NULL when
/// len is 0; out_written and out_required point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_omm_to_kvn(
    omm: *const SidereonOmm,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [omm]);
    crate::engine_error::engine_error_operation_boundary(
        "sidereon_omm_to_kvn",
        SidereonStatus::Panic,
        || {
            omm_encode(
                "sidereon_omm_to_kvn",
                omm,
                out,
                len,
                out_written,
                out_required,
                sidereon_core::astro::omm::encode_kvn,
            )
        },
    )
}

/// Serialize an OMM to XML text (not null-terminated). Round-trips with
/// sidereon_omm_parse_xml. Variable-length output contract. Delegates to
/// sidereon_core::astro::omm::encode_xml.
/// Fails with SIDEREON_STATUS_INVALID_ARGUMENT when the writer refuses the
/// message, naming the item it cannot write.
///
/// Safety: omm is a live handle; out points to len writable bytes or NULL when
/// len is 0; out_written and out_required point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_omm_to_xml(
    omm: *const SidereonOmm,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [omm]);
    crate::engine_error::engine_error_operation_boundary(
        "sidereon_omm_to_xml",
        SidereonStatus::Panic,
        || {
            omm_encode(
                "sidereon_omm_to_xml",
                omm,
                out,
                len,
                out_written,
                out_required,
                sidereon_core::astro::omm::encode_xml,
            )
        },
    )
}

/// Serialize an OMM to KVN without requiring a complete CCSDS message.
/// Output uses the variable-length byte buffer contract.
///
/// Safety: omm is a live handle; out points to len writable bytes or NULL when
/// len is 0; out_written and out_required point to writable size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_omm_to_kvn_lenient(
    omm: *const SidereonOmm,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [omm]);
    crate::engine_error::engine_error_operation_boundary(
        "sidereon_omm_to_kvn_lenient",
        SidereonStatus::Panic,
        || {
            omm_encode(
                "sidereon_omm_to_kvn_lenient",
                omm,
                out,
                len,
                out_written,
                out_required,
                sidereon_core::astro::omm::encode_kvn_lenient,
            )
        },
    )
}

/// Serialize an OMM to XML without requiring a complete CCSDS message.
/// Output uses the variable-length byte buffer contract.
///
/// Safety: omm is a live handle; out points to len writable bytes or NULL when
/// len is 0; out_written and out_required point to writable size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_omm_to_xml_lenient(
    omm: *const SidereonOmm,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [omm]);
    crate::engine_error::engine_error_operation_boundary(
        "sidereon_omm_to_xml_lenient",
        SidereonStatus::Panic,
        || {
            omm_encode(
                "sidereon_omm_to_xml_lenient",
                omm,
                out,
                len,
                out_written,
                out_required,
                sidereon_core::astro::omm::encode_xml_lenient,
            )
        },
    )
}

/// Serialize an OMM to JSON text (not null-terminated). Round-trips with
/// sidereon_omm_parse_json. Variable-length output contract. Delegates to
/// sidereon_core::astro::omm::encode_json.
/// Fails with SIDEREON_STATUS_INVALID_ARGUMENT when the writer refuses the
/// message, naming the item it cannot write.
///
/// Safety: omm is a live handle; out points to len writable bytes or NULL when
/// len is 0; out_written and out_required point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_omm_to_json(
    omm: *const SidereonOmm,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [omm]);
    crate::engine_error::engine_error_operation_boundary(
        "sidereon_omm_to_json",
        SidereonStatus::Panic,
        || {
            omm_encode(
                "sidereon_omm_to_json",
                omm,
                out,
                len,
                out_written,
                out_required,
                sidereon_core::astro::omm::encode_json,
            )
        },
    )
}

/// Release an OMM handle. Passing NULL is a no-op.
///
/// Safety: omm must be a handle from a sidereon_omm_parse_* call or NULL.
#[no_mangle]
pub unsafe extern "C" fn sidereon_omm_free(omm: *mut SidereonOmm) {
    free_boxed(omm);
}

/// One OMM entry that the lenient build could not resolve to a record for the
/// requested system, read back as a value struct. The object name (when present)
/// is copied separately with sidereon_omm_catalog_skipped_object_name because it
/// is variable length.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSkippedOmm {
    /// True when the entry stated a NORAD_CAT_ID. CCSDS 502.0-B-3 requires it
    /// only for SGP/SGP4 element sets, so an OMM may omit it.
    pub norad_id_present: bool,
    /// The OMM NORAD_CAT_ID of the skipped entry, zero when absent.
    pub norad_id: u32,
    /// True when the entry carried an OBJECT_NAME (retrievable with
    /// sidereon_omm_catalog_skipped_object_name). False means the OMM had no
    /// object name at all, distinct from an empty name.
    pub object_name_present: bool,
}

unsafe fn omm_parse(
    fn_name: &str,
    data: *const u8,
    len: usize,
    out_omm: *mut *mut SidereonOmm,
    parse: impl FnOnce(
        &str,
    )
        -> Result<sidereon_core::astro::omm::Omm, sidereon_core::astro::omm::OmmError>,
) -> SidereonStatus {
    let out_omm = c_try!(require_out(out_omm, fn_name, "out_omm"));
    let text = require_slice(data, len, fn_name, "data")
        .map(|bytes| str::from_utf8(bytes).map(str::to_owned));
    *out_omm = ptr::null_mut();
    let text = match c_try!(text) {
        Ok(text) => text,
        Err(_) => {
            set_last_error(format!("{fn_name}: data is not valid UTF-8"));
            return SidereonStatus::InvalidToken;
        }
    };
    match parse(&text) {
        Ok(inner) => {
            write_boxed_handle(out_omm, SidereonOmm { inner });
            SidereonStatus::Ok
        }
        Err(err) => {
            crate::engine_error::record_engine_error(
                crate::engine_error::SidereonEngineErrorFamily::Omm,
                fn_name,
                crate::engine_error::omm_error_value(&err),
            );
            set_last_error(format!("{fn_name}: {err}"));
            SidereonStatus::InvalidArgument
        }
    }
}

unsafe fn omm_encode(
    fn_name: &str,
    omm: *const SidereonOmm,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
    encode: impl FnOnce(
        &sidereon_core::astro::omm::Omm,
    ) -> Result<String, sidereon_core::astro::omm::OmmError>,
) -> SidereonStatus {
    c_try!(reject_output_overlaps_handle(
        fn_name,
        out_written,
        "out_written",
        omm,
        "omm"
    ));
    c_try!(reject_output_overlaps_handle(
        fn_name,
        out_required,
        "out_required",
        omm,
        "omm"
    ));
    c_try!(reject_outputs_overlapping_handle(
        fn_name,
        &[
            (out.cast(), size_of::<u8>(), len, "out"),
            (out_written.cast(), size_of::<usize>(), 1, "out_written"),
            (out_required.cast(), size_of::<usize>(), 1, "out_required"),
        ],
        omm,
        "omm",
    ));
    c_try!(init_copy_counts(fn_name, out_written, out_required));
    let omm = c_try!(require_ref(omm, fn_name, "omm"));
    let text = match encode(&omm.inner) {
        Ok(text) => text,
        Err(err) => {
            crate::engine_error::record_engine_error(
                crate::engine_error::SidereonEngineErrorFamily::Omm,
                fn_name,
                crate::engine_error::omm_error_value(&err),
            );
            set_last_error(format!("{fn_name}: {err}"));
            return SidereonStatus::InvalidArgument;
        }
    };
    c_try!(copy_prefix_to_c(
        fn_name,
        "out",
        text.as_bytes(),
        out,
        len,
        out_written,
        out_required,
    ));
    SidereonStatus::Ok
}

/// Convert the parsed TLE into an independently owned OMM. A null name with
/// zero length selects no object name. A handle without lines is refused.
///
/// Safety: tle is live; name points to name_len bytes, or is NULL for zero;
/// out points to writable handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_omm_from_tle(
    tle: *const crate::tle::SidereonTle,
    name: *const u8,
    name_len: usize,
    out: *mut *mut SidereonOmm,
) -> SidereonStatus {
    crate::engine_error::engine_error_operation_boundary(
        "sidereon_omm_from_tle",
        SidereonStatus::Panic,
        || {
            let output_range = c_try!(checked_output_range("sidereon_omm_from_tle", out, 1, "out"));
            if !name.is_null() && name_len != 0 {
                let input_range = c_try!(checked_output_range(
                    "sidereon_omm_from_tle",
                    name.cast_mut(),
                    name_len,
                    "name"
                ));
                c_try!(reject_overlapping_outputs(
                    "sidereon_omm_from_tle",
                    output_range,
                    input_range,
                    "out",
                    "name"
                ));
            }
            c_try!(reject_output_overlaps_handle(
                "sidereon_omm_from_tle",
                out,
                "out",
                tle,
                "tle"
            ));
            let out = c_try!(require_out(out, "sidereon_omm_from_tle", "out"));
            *out = ptr::null_mut();
            let tle = c_try!(require_ref(tle, "sidereon_omm_from_tle", "tle"));
            let name = c_try!(require_slice(
                name,
                name_len,
                "sidereon_omm_from_tle",
                "name"
            ));
            let name = match str::from_utf8(name) {
                Ok(value) => value,
                Err(_) => {
                    set_last_error("sidereon_omm_from_tle: name is not valid UTF-8".to_string());
                    return SidereonStatus::InvalidToken;
                }
            };
            let elements = c_try!(tle.line_elements("sidereon_omm_from_tle"));
            match sidereon_core::astro::omm::Omm::from_tle(
                elements,
                (!name.is_empty()).then(|| name.to_owned()),
            ) {
                Ok(inner) => {
                    write_boxed_handle(out, SidereonOmm { inner });
                    SidereonStatus::Ok
                }
                Err(error) => {
                    crate::engine_error::record_engine_error(
                        crate::engine_error::SidereonEngineErrorFamily::Omm,
                        "sidereon_omm_from_tle",
                        serde_json::json!({"kind":"tle", "fields":{"cause":crate::engine_error::tle_error_value(&error)}}),
                    );
                    set_last_error(format!("sidereon_omm_from_tle: {error}"));
                    SidereonStatus::InvalidArgument
                }
            }
        },
    )
}

/// Return a copy with validated CCSDS header fields.
///
/// Safety: omm is live; each string points to its given byte count; out points
/// to writable handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_omm_with_ccsds_header(
    omm: *const SidereonOmm,
    version: *const u8,
    version_len: usize,
    creation_date: *const u8,
    creation_date_len: usize,
    originator: *const u8,
    originator_len: usize,
    out: *mut *mut SidereonOmm,
) -> SidereonStatus {
    crate::engine_error::engine_error_operation_boundary(
        "sidereon_omm_with_ccsds_header",
        SidereonStatus::Panic,
        || {
            let output_range = c_try!(checked_output_range(
                "sidereon_omm_with_ccsds_header",
                out,
                1,
                "out"
            ));
            for (input, len, label) in [
                (version, version_len, "version"),
                (creation_date, creation_date_len, "creation_date"),
                (originator, originator_len, "originator"),
            ] {
                if !input.is_null() && len != 0 {
                    let input_range = c_try!(checked_output_range(
                        "sidereon_omm_with_ccsds_header",
                        input.cast_mut(),
                        len,
                        label
                    ));
                    c_try!(reject_overlapping_outputs(
                        "sidereon_omm_with_ccsds_header",
                        output_range,
                        input_range,
                        "out",
                        label
                    ));
                }
            }
            c_try!(reject_output_overlaps_handle(
                "sidereon_omm_with_ccsds_header",
                out,
                "out",
                omm,
                "omm"
            ));
            let out = c_try!(require_out(out, "sidereon_omm_with_ccsds_header", "out"));
            *out = ptr::null_mut();
            let omm = c_try!(require_ref(omm, "sidereon_omm_with_ccsds_header", "omm"));
            let version = c_try!(require_slice(
                version,
                version_len,
                "sidereon_omm_with_ccsds_header",
                "version"
            ));
            let creation_date = c_try!(require_slice(
                creation_date,
                creation_date_len,
                "sidereon_omm_with_ccsds_header",
                "creation_date"
            ));
            let originator = c_try!(require_slice(
                originator,
                originator_len,
                "sidereon_omm_with_ccsds_header",
                "originator"
            ));
            let (Ok(version), Ok(creation_date), Ok(originator)) = (
                str::from_utf8(version),
                str::from_utf8(creation_date),
                str::from_utf8(originator),
            ) else {
                set_last_error("sidereon_omm_with_ccsds_header: invalid UTF-8".to_string());
                return SidereonStatus::InvalidToken;
            };
            match omm
                .inner
                .clone()
                .with_ccsds_header(version, creation_date, originator)
            {
                Ok(inner) => {
                    write_boxed_handle(out, SidereonOmm { inner });
                    SidereonStatus::Ok
                }
                Err(error) => {
                    crate::engine_error::record_engine_error(
                        crate::engine_error::SidereonEngineErrorFamily::Omm,
                        "sidereon_omm_with_ccsds_header",
                        crate::engine_error::omm_error_value(&error),
                    );
                    set_last_error(format!("sidereon_omm_with_ccsds_header: {error}"));
                    SidereonStatus::InvalidArgument
                }
            }
        },
    )
}

pub(crate) fn omm_element_set_to_c(
    elements: &sidereon_core::astro::sgp4::ElementSet,
) -> SidereonOmmElementSet {
    SidereonOmmElementSet {
        epoch_whole: elements.epoch.0,
        epoch_fraction: elements.epoch.1,
        bstar: elements.bstar,
        mean_motion_dot_present: elements.mean_motion_dot.is_some(),
        mean_motion_dot: elements.mean_motion_dot.unwrap_or_default(),
        mean_motion_double_dot_present: elements.mean_motion_double_dot.is_some(),
        mean_motion_double_dot: elements.mean_motion_double_dot.unwrap_or_default(),
        eccentricity: elements.eccentricity,
        argument_of_perigee_deg: elements.argument_of_perigee_deg,
        inclination_deg: elements.inclination_deg,
        mean_anomaly_deg: elements.mean_anomaly_deg,
        mean_motion_rev_per_day: elements.mean_motion_rev_per_day,
        right_ascension_deg: elements.right_ascension_deg,
        catalog_number_present: elements.catalog_number.is_some(),
        catalog_number: elements.catalog_number.unwrap_or_default(),
        omm_epoch_days_present: elements.omm_epoch_days.is_some(),
        omm_epoch_days: elements.omm_epoch_days.unwrap_or_default(),
    }
}

/// Compare two OMM handles using core value equality.
///
/// Safety: left and right are live and out points to writable bool storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_omm_equal(
    left: *const SidereonOmm,
    right: *const SidereonOmm,
    out: *mut bool,
) -> SidereonStatus {
    clear_outputs!([out], [left, right]);
    ffi_boundary("sidereon_omm_equal", SidereonStatus::Panic, || {
        c_try!(reject_output_overlaps_handle(
            "sidereon_omm_equal",
            out,
            "out",
            left,
            "left"
        ));
        c_try!(reject_output_overlaps_handle(
            "sidereon_omm_equal",
            out,
            "out",
            right,
            "right"
        ));
        let out = c_try!(require_out(out, "sidereon_omm_equal", "out"));
        let left = c_try!(require_ref(left, "sidereon_omm_equal", "left"));
        let right = c_try!(require_ref(right, "sidereon_omm_equal", "right"));
        *out = left.inner == right.inner;
        SidereonStatus::Ok
    })
}

#[cfg(test)]
mod codec_error_tests {
    use super::*;
    use crate::engine_error::{
        clear_engine_error, snapshot_engine_error_for_test, SidereonEngineErrorFamily,
    };

    fn last_error() -> String {
        let required = unsafe { crate::sidereon_last_error_message(ptr::null_mut(), 0) };
        let mut bytes = vec![0 as std::ffi::c_char; required + 1];
        unsafe {
            crate::sidereon_last_error_message(bytes.as_mut_ptr(), bytes.len());
            std::ffi::CStr::from_ptr(bytes.as_ptr())
                .to_string_lossy()
                .into_owned()
        }
    }

    fn assert_snapshot_eq(expected: &(crate::SidereonEngineErrorInfo, String)) {
        let (actual_info, actual_payload) =
            snapshot_engine_error_for_test().expect("retained detail");
        assert_eq!(actual_info.family, expected.0.family);
        assert_eq!(actual_info.payload_len, expected.0.payload_len);
        assert_eq!(actual_payload, expected.1);
    }

    fn seed_real_oem_refusal() {
        let duplicate = include_str!("../tests/fixtures/oem/gps.kvn").replace(
            "ORIGINATOR = SIDEREON TEST\n",
            "ORIGINATOR = SIDEREON TEST\nORIGINATOR = OTHER\n",
        );
        let mut out = ptr::null_mut();
        assert_eq!(
            unsafe { sidereon_oem_parse_kvn(duplicate.as_ptr(), duplicate.len(), &mut out) },
            SidereonStatus::InvalidArgument
        );
    }

    fn read_malformed_record(
        catalog: *const SidereonOmmCatalog,
        index: usize,
        expected_snapshot: Option<&(crate::SidereonEngineErrorInfo, String)>,
    ) -> (usize, serde_json::Value) {
        let mut record_index = usize::MAX;
        let mut written = 0;
        let mut required = 0;
        assert_eq!(
            unsafe {
                sidereon_omm_catalog_malformed_record(
                    catalog,
                    index,
                    &mut record_index,
                    ptr::null_mut(),
                    0,
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(written, 0);
        if let Some(expected) = expected_snapshot {
            assert_snapshot_eq(expected);
        }
        let mut canary = vec![0xA5u8; required.saturating_sub(1)];
        if !canary.is_empty() {
            assert_eq!(
                unsafe {
                    sidereon_omm_catalog_malformed_record(
                        catalog,
                        index,
                        &mut record_index,
                        canary.as_mut_ptr(),
                        canary.len(),
                        &mut written,
                        &mut required,
                    )
                },
                SidereonStatus::InvalidArgument
            );
            assert_eq!(written, 0);
            assert_eq!(required, canary.len() + 1);
            assert!(canary.iter().all(|byte| *byte == 0xA5));
            if let Some(expected) = expected_snapshot {
                assert_snapshot_eq(expected);
            }
        }
        let mut output = vec![0u8; required];
        assert_eq!(
            unsafe {
                sidereon_omm_catalog_malformed_record(
                    catalog,
                    index,
                    &mut record_index,
                    output.as_mut_ptr(),
                    output.len(),
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(written, required);
        if let Some(expected) = expected_snapshot {
            assert_snapshot_eq(expected);
        }
        (
            record_index,
            serde_json::from_slice(&output[..written]).expect("well-formed skipped-record JSON"),
        )
    }

    #[test]
    fn omm_duplicate_metadata_and_catalog_parser_skips_keep_full_owned_causes() {
        clear_engine_error();
        let source = include_str!("../tests/fixtures/omm/24876.kvn");
        let duplicate = source.replacen(
            "MEAN_MOTION    = 2.00563771",
            "MEAN_MOTION    = 2.00563771\nMEAN_MOTION = 2.0057",
            1,
        );
        let mut failed = ptr::null_mut();
        assert_eq!(
            unsafe { sidereon_omm_parse_kvn(duplicate.as_ptr(), duplicate.len(), &mut failed) },
            SidereonStatus::InvalidArgument
        );
        assert!(failed.is_null());
        let (info, payload) = snapshot_engine_error_for_test().expect("OMM parser detail");
        assert_eq!(info.family, SidereonEngineErrorFamily::Omm);
        assert!(payload.contains("\"operation\":\"sidereon_omm_parse_kvn\""));
        assert!(payload.contains("\"kind\":\"duplicate_field\""));
        assert!(payload.contains("\"field\":\"MEAN_MOTION\""));
        assert_eq!(
            last_error(),
            "sidereon_omm_parse_kvn: OMM keyword MEAN_MOTION occurs with different values \"2.00563771\" and \"2.0057\""
        );

        let valid_array = include_str!("../tests/fixtures/omm/25544.json");
        let valid_object = valid_array
            .trim()
            .strip_prefix('[')
            .expect("fixture array starts with bracket")
            .strip_suffix(']')
            .expect("fixture array ends with bracket")
            .to_string();
        let duplicate_json = valid_object.replace(
            "\"NORAD_CAT_ID\":25544",
            "\"NORAD_CAT_ID\":25544,\"NORAD_CAT_ID\":25545",
        );
        let mut failed_json = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_omm_parse_json(
                    duplicate_json.as_ptr(),
                    duplicate_json.len(),
                    &mut failed_json,
                )
            },
            SidereonStatus::InvalidArgument
        );
        let (json_info, json_payload) = snapshot_engine_error_for_test().expect("OMM JSON detail");
        assert_eq!(json_info.family, SidereonEngineErrorFamily::Omm);
        assert!(json_payload.contains("\"operation\":\"sidereon_omm_parse_json\""));
        assert!(json_payload.contains("\"kind\":\"duplicate_field\""));
        assert!(json_payload.contains("\"field\":\"NORAD_CAT_ID\""));
        let feed = format!("[{valid_object},{{}}]");
        let mut catalog = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_omm_catalog_build_lenient(
                    SidereonGnssSystem::Gps as u32,
                    feed.as_ptr(),
                    feed.len(),
                    &mut catalog,
                )
            },
            SidereonStatus::Ok
        );
        assert!(snapshot_engine_error_for_test().is_none());
        let mut malformed_count = 0;
        assert_eq!(
            unsafe { sidereon_omm_catalog_malformed_count(catalog, &mut malformed_count) },
            SidereonStatus::Ok
        );
        assert_eq!(malformed_count, 1);
        seed_real_oem_refusal();
        let seeded_snapshot = snapshot_engine_error_for_test().expect("genuine OEM refusal");
        let (record_index, detail) = read_malformed_record(catalog, 0, Some(&seeded_snapshot));
        assert_eq!(record_index, 1);
        assert_eq!(
            detail,
            serde_json::json!({
                "index": 1,
                "error": {
                    "kind": "missing_field",
                    "fields": {"field": "EPOCH"}
                }
            })
        );
        let (mut out_of_range_index, mut out_of_range_written, mut out_of_range_required) =
            (usize::MAX, 0, 0);
        let mut out_of_range_payload = [0xA5u8; 8];
        assert_eq!(
            unsafe {
                sidereon_omm_catalog_malformed_record(
                    catalog,
                    1,
                    &mut out_of_range_index,
                    out_of_range_payload.as_mut_ptr(),
                    out_of_range_payload.len(),
                    &mut out_of_range_written,
                    &mut out_of_range_required,
                )
            },
            SidereonStatus::InvalidArgument
        );
        assert_eq!(out_of_range_written, 0);
        assert!(out_of_range_payload.iter().all(|byte| *byte == 0xA5));
        assert_snapshot_eq(&seeded_snapshot);
        let mut records = 0;
        let mut identity_skips = 0;
        assert_eq!(
            unsafe { sidereon_omm_catalog_record_count(catalog, &mut records) },
            SidereonStatus::Ok
        );
        assert_eq!(
            unsafe { sidereon_omm_catalog_skipped_count(catalog, &mut identity_skips) },
            SidereonStatus::Ok
        );
        assert_eq!(records + identity_skips, 1);

        let mut count = 0;
        assert_eq!(
            unsafe { sidereon_omm_catalog_malformed_count(catalog, &mut count) },
            SidereonStatus::Ok
        );
        assert_eq!(count, 1);
        assert_snapshot_eq(&seeded_snapshot);
        let valid_kvn = include_str!("../tests/fixtures/opm/osprey.kvn");
        let mut unrelated = ptr::null_mut();
        assert_eq!(
            unsafe { sidereon_opm_parse_kvn(valid_kvn.as_ptr(), valid_kvn.len(), &mut unrelated) },
            SidereonStatus::Ok
        );
        assert!(snapshot_engine_error_for_test().is_none());
        unsafe { sidereon_opm_free(unrelated) };
        let (retained_index, retained_detail) = read_malformed_record(catalog, 0, None);
        assert_eq!(retained_index, 1);
        assert_eq!(retained_detail, detail);

        let duplicate = source.replacen(
            "MEAN_MOTION    = 2.00563771",
            "MEAN_MOTION    = 2.00563771\nMEAN_MOTION = 2.0057",
            1,
        );
        let mut failed = ptr::null_mut();
        assert_eq!(
            unsafe { sidereon_omm_parse_kvn(duplicate.as_ptr(), duplicate.len(), &mut failed) },
            SidereonStatus::InvalidArgument
        );
        let free_snapshot = snapshot_engine_error_for_test().expect("genuine OMM refusal");
        unsafe { sidereon_omm_catalog_free(catalog) };
        assert_snapshot_eq(&free_snapshot);

        seed_real_oem_refusal();
        assert_eq!(
            unsafe { sidereon_omm_parse_json(b"{}".as_ptr(), 2, ptr::null_mut()) },
            SidereonStatus::NullPointer
        );
        assert!(snapshot_engine_error_for_test().is_none());
        seed_real_oem_refusal();
        let fixture = include_str!("../tests/fixtures/omm/25544.json");
        let mut success = ptr::null_mut();
        assert_eq!(
            unsafe { sidereon_omm_parse_json(fixture.as_ptr(), fixture.len(), &mut success) },
            SidereonStatus::Ok
        );
        assert!(snapshot_engine_error_for_test().is_none());
        unsafe { sidereon_omm_free(success) };
        clear_engine_error();
    }

    #[test]
    fn omm_xml_and_catalog_refusals_keep_real_typed_errors() {
        clear_engine_error();
        let source = include_str!("../tests/fixtures/omm/24876.xml");
        let duplicate = source.replace(
            "<EPOCH>2026-06-16T04:54:23.504544</EPOCH>",
            "<EPOCH>2026-06-16T04:54:23.504544</EPOCH><EPOCH>2026-06-16T04:54:23.504545</EPOCH>",
        );
        let mut failed = ptr::null_mut();
        assert_eq!(
            unsafe { sidereon_omm_parse_xml(duplicate.as_ptr(), duplicate.len(), &mut failed) },
            SidereonStatus::InvalidArgument
        );
        let (xml_info, xml_payload) =
            snapshot_engine_error_for_test().expect("OMM XML parser refusal");
        assert_eq!(xml_info.family, SidereonEngineErrorFamily::Omm);
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&xml_payload).expect("OMM XML payload"),
            serde_json::json!({
                "schema_version": 1,
                "family": "omm",
                "operation": "sidereon_omm_parse_xml",
                "error": {
                    "kind": "duplicate_field",
                    "fields": {
                        "field": "EPOCH",
                        "first": "2026-06-16T04:54:23.504544",
                        "second": "2026-06-16T04:54:23.504545"
                    }
                }
            })
        );

        let mut parsed = ptr::null_mut();
        assert_eq!(
            unsafe { sidereon_omm_parse_xml(source.as_ptr(), source.len(), &mut parsed) },
            SidereonStatus::Ok
        );
        assert!(snapshot_engine_error_for_test().is_none());
        unsafe { sidereon_omm_free(parsed) };

        let null_json = b"null";
        let mut catalog = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_omm_catalog_build_lenient(
                    SidereonGnssSystem::Gps as u32,
                    null_json.as_ptr(),
                    null_json.len(),
                    &mut catalog,
                )
            },
            SidereonStatus::InvalidArgument
        );
        let (catalog_info, catalog_payload) =
            snapshot_engine_error_for_test().expect("top-level catalog parse refusal");
        assert_eq!(catalog_info.family, SidereonEngineErrorFamily::Omm);
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&catalog_payload)
                .expect("catalog payload JSON"),
            serde_json::json!({
                "schema_version": 1,
                "family": "omm",
                "operation": "sidereon_omm_catalog_build_lenient",
                "error": {
                    "kind": "field",
                    "fields": {"message": "expected a JSON object or array"}
                }
            })
        );
        assert_eq!(
            last_error(),
            "sidereon_omm_catalog_build_lenient: OMM field error: expected a JSON object or array"
        );

        seed_real_oem_refusal();
        let valid = include_str!("../tests/fixtures/omm/25544.json");
        assert_eq!(
            unsafe {
                sidereon_omm_catalog_build_lenient(
                    SidereonGnssSystem::Gps as u32,
                    valid.as_ptr(),
                    valid.len(),
                    &mut catalog,
                )
            },
            SidereonStatus::Ok
        );
        assert!(snapshot_engine_error_for_test().is_none());
        unsafe { sidereon_omm_catalog_free(catalog) };
    }

    #[test]
    fn omm_json_line_break_round_trips_but_kvn_writer_refuses_it() {
        clear_engine_error();
        let source = include_str!("../tests/fixtures/omm/25544.json");
        let newline_value = "ISS\n(ZARYA)";
        let with_newline = source.replace(
            "\"OBJECT_NAME\":\"ISS (ZARYA)\"",
            "\"OBJECT_NAME\":\"ISS\\n(ZARYA)\"",
        );
        seed_real_oem_refusal();
        let mut parsed = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_omm_parse_json(with_newline.as_ptr(), with_newline.len(), &mut parsed)
            },
            SidereonStatus::Ok
        );
        assert!(snapshot_engine_error_for_test().is_none());

        let mut output = vec![0u8; 8192];
        let (mut written, mut required) = (0, 0);
        seed_real_oem_refusal();
        assert!(snapshot_engine_error_for_test().is_some());
        assert_eq!(
            unsafe {
                sidereon_omm_to_json(
                    parsed,
                    output.as_mut_ptr(),
                    output.len(),
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        assert!(written > 0);
        assert!(snapshot_engine_error_for_test().is_none());
        seed_real_oem_refusal();
        let (mut written, mut required) = (usize::MAX, usize::MAX);
        assert_eq!(
            unsafe {
                sidereon_omm_to_kvn_lenient(
                    parsed,
                    output.as_mut_ptr(),
                    output.len(),
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::InvalidArgument
        );
        assert_eq!((written, required), (0, 0));
        let (info, payload) = snapshot_engine_error_for_test().expect("OMM KVN writer refusal");
        assert_eq!(info.family, SidereonEngineErrorFamily::Omm);
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&payload).expect("typed OMM payload"),
            serde_json::json!({
                "schema_version": 1,
                "family": "omm",
                "operation": "sidereon_omm_to_kvn_lenient",
                "error": {
                    "kind": "unwritable_text",
                    "fields": {
                        "field": "OBJECT_NAME",
                        "value": newline_value,
                        "issue": "line_break"
                    }
                }
            })
        );
        assert_eq!(
            last_error(),
            "sidereon_omm_to_kvn_lenient: OMM OBJECT_NAME value \"ISS\\n(ZARYA)\" contains a line break"
        );
        unsafe { sidereon_omm_free(parsed) };
        assert_snapshot_eq(&(info, payload));
    }
}

#[cfg(test)]
mod tle_omm_tests {
    use super::*;

    #[test]
    fn strict_writers_match_literals() {
        let json = br#"{"OBJECT_NAME":"TEST","OBJECT_ID":"2026-001A","CENTER_NAME":"EARTH","REF_FRAME":"TEME","TIME_SYSTEM":"UTC","MEAN_ELEMENT_THEORY":"OTHER","EPOCH":"2026-01-01T00:00:00","MEAN_MOTION":1,"ECCENTRICITY":0.1,"INCLINATION":2,"RA_OF_ASC_NODE":3,"ARG_OF_PERICENTER":4,"MEAN_ANOMALY":5}"#;
        let mut source = ptr::null_mut();
        assert_eq!(
            unsafe { sidereon_omm_parse_json(json.as_ptr(), json.len(), &mut source) },
            SidereonStatus::Ok
        );
        let mut headed = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_omm_with_ccsds_header(
                    source,
                    b"3.0".as_ptr(),
                    3,
                    b"2026-01-01T00:00:00".as_ptr(),
                    19,
                    b"TEST".as_ptr(),
                    4,
                    &mut headed,
                )
            },
            SidereonStatus::Ok
        );
        let mut bytes = [0; 2048];
        let (mut written, mut required) = (0, 0);
        assert_eq!(
            unsafe {
                sidereon_omm_to_kvn(
                    headed,
                    bytes.as_mut_ptr(),
                    bytes.len(),
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(
            &bytes[..written],
            include_bytes!("../tests/fixtures/omm/strict_expected.kvn")
        );
        assert_eq!(
            unsafe {
                sidereon_omm_to_xml(
                    headed,
                    bytes.as_mut_ptr(),
                    bytes.len(),
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(
            &bytes[..written],
            include_bytes!("../tests/fixtures/omm/strict_expected.xml")
        );
        unsafe {
            sidereon_omm_free(headed);
            sidereon_omm_free(source);
        }
    }

    #[test]
    fn tle_conversion_header_and_strict_writer() {
        let line1 = b"1 25544U 98067A   26095.55331950  .00008543  00000+0  16420-3 0  9998\0";
        let line2 = b"2 25544  51.6328 299.5432 0006351 274.8255  85.2008 15.48786980560492\0";
        let mut tle = ptr::null_mut();
        assert_eq!(
            unsafe {
                crate::tle::sidereon_tle_load(
                    line1.as_ptr().cast(),
                    line2.as_ptr().cast(),
                    0,
                    &mut tle,
                )
            },
            SidereonStatus::Ok
        );
        let mut omm = ptr::null_mut();
        assert_eq!(
            unsafe { sidereon_omm_from_tle(tle, b"ISS".as_ptr(), 3, &mut omm) },
            SidereonStatus::Ok
        );
        assert_eq!(unsafe { &*omm }.inner.object_name.as_deref(), Some("ISS"));
        let value = &unsafe { &*omm }.inner;
        assert_eq!(value.ccsds_omm_vers, None);
        assert_eq!(value.classification, None);
        assert_eq!(value.creation_date, None);
        assert_eq!(value.originator, None);
        assert_eq!(value.message_id, None);
        assert_eq!(value.object_id.as_deref(), Some("1998-067A"));
        assert_eq!(value.center_name.as_deref(), Some("EARTH"));
        assert_eq!(value.ref_frame.as_deref(), Some("TEME"));
        assert_eq!(value.ref_frame_epoch, None);
        assert_eq!(value.time_system.as_deref(), Some("UTC"));
        assert_eq!(value.mean_element_theory.as_deref(), Some("SGP4"));
        assert_eq!(
            (
                value.epoch.year,
                value.epoch.month,
                value.epoch.day,
                value.epoch.hour,
                value.epoch.minute,
                value.epoch.second,
                value.epoch.microsecond,
                value.epoch.femtosecond
            ),
            (2026, 4, 5, 13, 16, 46, 804800, 0)
        );
        assert_eq!(value.mean_motion, Some(15.48786980));
        assert_eq!(value.semi_major_axis_km, None);
        assert_eq!(value.eccentricity, 0.0006351);
        assert_eq!(value.inclination_deg, 51.6328);
        assert_eq!(value.ra_of_asc_node_deg, 299.5432);
        assert_eq!(value.arg_of_pericenter_deg, 274.8255);
        assert_eq!(value.mean_anomaly_deg, 85.2008);
        assert_eq!(value.gm_km3_s2, None);
        assert_eq!(value.spacecraft, None);
        assert_eq!(value.ephemeris_type, Some(0));
        assert_eq!(value.classification_type.as_deref(), Some("U"));
        assert_eq!(value.norad_cat_id, Some(25544));
        assert_eq!(value.element_set_no, Some(999));
        assert_eq!(value.rev_at_epoch, Some(56049));
        assert_eq!(value.bstar, Some(0.00016420));
        assert_eq!(value.bterm_m2_kg, None);
        assert_eq!(value.mean_motion_dot, Some(0.00008543));
        assert_eq!(value.mean_motion_ddot, Some(0.0));
        assert_eq!(value.agom_m2_kg, None);
        assert_eq!(value.covariance, None);
        assert!(value.user_defined.is_empty());
        assert_eq!(
            value.comments,
            sidereon_core::astro::omm::OmmComments::default()
        );
        assert_eq!(value.exact_sgp4_epoch, None);
        assert!(value.quantize_tle_derived_fields);
        let (mut written, mut required) = (0, 0);
        assert_eq!(
            unsafe { sidereon_omm_to_kvn(omm, ptr::null_mut(), 0, &mut written, &mut required) },
            SidereonStatus::InvalidArgument
        );
        let (info, payload) = crate::engine_error::snapshot_engine_error_for_test().unwrap();
        assert_eq!(
            info.family,
            crate::engine_error::SidereonEngineErrorFamily::Omm
        );
        let payload: serde_json::Value = serde_json::from_str(&payload).unwrap();
        assert_eq!(payload["error"]["kind"], "missing_field");
        assert_eq!(payload["error"]["fields"]["field"], "CCSDS_OMM_VERS");
        let mut headed = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_omm_with_ccsds_header(
                    omm,
                    b"3.0".as_ptr(),
                    3,
                    b"2026-11-15T00:00:00".as_ptr(),
                    19,
                    b"TEST".as_ptr(),
                    4,
                    &mut headed,
                )
            },
            SidereonStatus::Ok
        );
        let mut equal = true;
        assert_eq!(
            unsafe { sidereon_omm_equal(omm, headed, &mut equal) },
            SidereonStatus::Ok
        );
        assert!(!equal);
        assert_eq!(
            unsafe { sidereon_omm_equal(omm, omm, &mut equal) },
            SidereonStatus::Ok
        );
        assert!(equal);
        unsafe {
            sidereon_omm_free(headed);
            sidereon_omm_free(omm);
            crate::tle::sidereon_tle_free(tle);
        }
    }
}

#[cfg(test)]
mod output_reset_tests {
    use super::*;

    #[test]
    fn failed_conversions_clear_outputs() {
        let mut out = std::ptr::dangling_mut();
        assert_eq!(
            unsafe { sidereon_omm_from_tle(ptr::null(), ptr::null(), 0, &mut out) },
            SidereonStatus::NullPointer
        );
        assert!(out.is_null());
        out = std::ptr::dangling_mut();
        assert_eq!(
            unsafe {
                sidereon_omm_with_ccsds_header(
                    ptr::null(),
                    ptr::null(),
                    0,
                    ptr::null(),
                    0,
                    ptr::null(),
                    0,
                    &mut out,
                )
            },
            SidereonStatus::NullPointer
        );
        assert!(out.is_null());
    }
}
