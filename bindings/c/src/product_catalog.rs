//! The product catalog: centers and their conventions, the issues and dates to
//! try, archive listings, station observations, terrain tiles, space weather
//! files, and the commit record of a cache entry.

use std::ffi::c_char;

use serde_json::{json, Value};
use sidereon_core::data::{
    self as catalog, AnalysisCenter, ArchiveCompression, ArchiveLayout, ArchiveProtocol,
    CenterCatalogEntry, HgtConversionError, ProductDate, ProductDateTime, ProductFilenameKind,
    ProductSpec, PublishedObject, PublishedProduct, SpaceWeatherProduct, UltraIssue,
};
use sidereon_core::exact_cache;

use super::{
    init_copy_counts, optional_list, parse_bounded_c_string, require_out, require_ref,
    require_slice, set_last_error, SidereonStatus,
};
use crate::acquisition::SidereonUltraIssue;
use crate::data_distribution::{
    center_from_c, fixed_text, fixed_text_from_c, identity_from_c, map_cache_error,
    map_catalog_error, map_generic_error, source_from_c, SidereonProductIdentity,
    ANALYSIS_CENTER_C_BYTES, PRODUCT_TOKEN_C_BYTES,
};
use crate::engine_error::{
    engine_error_operation_boundary, record_engine_error, SidereonEngineErrorFamily,
};
use crate::geometry_source::write_list;

/// The largest archive listing read, bytes.
const LISTING_C_BYTES: usize = 64 * 1024 * 1024;
/// The longest identifier of a station or a terrain tile, terminator included.
const CATALOG_NAME_C_BYTES: usize = 64;

/// Space weather file of the CelesTrak archive.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidereonSpaceWeatherProduct {
    /// All records since 1957.
    All = 0,
    /// The records of the last five years.
    Last5Years = 1,
}

/// The contents of a checked commit record.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonExactCacheCommit {
    /// Null-terminated identifier of the entry, 32 lower-case hexadecimal digits.
    pub entry_id: [c_char; 33],
    /// SidereonDistributionSource value of the entry.
    pub distribution_source: u32,
    /// Null-terminated SHA-256 of the product identity.
    pub identity_sha256: [c_char; 65],
    /// Null-terminated SHA-256 of the product bytes.
    pub product_sha256: [c_char; 65],
    /// Number of product bytes.
    pub product_byte_length: u64,
    /// Null-terminated SHA-256 of the archive bytes.
    pub archive_sha256: [c_char; 65],
    /// Number of archive bytes.
    pub archive_byte_length: u64,
    /// Null-terminated SHA-256 of the provenance bytes.
    pub provenance_sha256: [c_char; 65],
    /// Number of provenance bytes.
    pub provenance_byte_length: u64,
}

unsafe fn write_bytes(
    fn_name: &str,
    out: *mut u8,
    out_len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
    body: impl FnOnce() -> Result<Vec<u8>, SidereonStatus>,
) -> SidereonStatus {
    engine_error_operation_boundary(fn_name, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(fn_name, out_written, out_required));
        let bytes = c_try!(body());
        write_list(fn_name, &bytes, out, out_len, out_written, out_required)
    })
}

unsafe fn write_json(
    fn_name: &str,
    out: *mut u8,
    out_len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
    body: impl FnOnce() -> Result<Value, SidereonStatus>,
) -> SidereonStatus {
    write_bytes(fn_name, out, out_len, out_written, out_required, || {
        serde_json::to_vec(&body()?).map_err(|error| map_generic_error(fn_name, error))
    })
}

fn date_from_c(
    fn_name: &str,
    year: i32,
    month: u8,
    day: u8,
) -> Result<ProductDate, SidereonStatus> {
    ProductDate::new(year, month, day).map_err(|error| map_catalog_error(fn_name, error))
}

fn date_time_from_c(
    fn_name: &str,
    [year, month, day, hour, minute, second]: [i32; 6],
) -> Result<ProductDateTime, SidereonStatus> {
    // The parts come from u8 arguments and fit again.
    let date = date_from_c(fn_name, year, month as u8, day as u8)?;
    ProductDateTime::new(date, hour as u8, minute as u8, second as u8)
        .map_err(|error| map_catalog_error(fn_name, error))
}

unsafe fn optional_token(
    fn_name: &str,
    label: &str,
    token: *const c_char,
) -> Result<Option<String>, SidereonStatus> {
    if token.is_null() {
        return Ok(None);
    }
    parse_bounded_c_string(fn_name, label, token, PRODUCT_TOKEN_C_BYTES).map(Some)
}

unsafe fn listing_from_c(
    fn_name: &str,
    listing_body: *const c_char,
) -> Result<Vec<PublishedObject>, SidereonStatus> {
    let body = parse_bounded_c_string(fn_name, "listing_body", listing_body, LISTING_C_BYTES)?;
    catalog::parse_archive_listing(&body).map_err(|error| map_catalog_error(fn_name, error))
}

fn date_text(date: ProductDate) -> String {
    format!("{:04}-{:02}-{:02}", date.year, date.month, date.day)
}

fn spec_json(fn_name: &str, spec: &ProductSpec) -> Result<Value, SidereonStatus> {
    let refused = |error| map_catalog_error(fn_name, error);
    Ok(json!({
        "center": spec.center.code(),
        "date": date_text(spec.date),
        "sample": spec.sample,
        "issue": spec.issue,
        "filename": spec.canonical_filename().map_err(refused)?,
        "url": spec.archive_url().map_err(refused)?,
    }))
}

fn source_json(
    protocol: ArchiveProtocol,
    host: &str,
    compression: ArchiveCompression,
    root_url: &str,
) -> Value {
    json!({
        "protocol": protocol.as_str(),
        "host": host,
        "compression": compression.as_str(),
        "root_url": root_url,
    })
}

fn layout_code(layout: ArchiveLayout) -> &'static str {
    match layout {
        ArchiveLayout::GfzRapidWeek => "gfz_rapid_week",
        ArchiveLayout::GfzUltraWeek => "gfz_ultra_week",
        ArchiveLayout::GpsWeek => "gps_week",
        ArchiveLayout::BkgProductsWeek => "bkg_products_week",
        ArchiveLayout::BkgBrdcYearDoy => "bkg_brdc_year_doy",
        ArchiveLayout::BkgObsYearDoy => "bkg_obs_year_doy",
        ArchiveLayout::AiubCodeMgexYear => "aiub_code_mgex_year",
        ArchiveLayout::AiubCodeYear => "aiub_code_year",
        ArchiveLayout::AiubCodeRoot => "aiub_code_root",
    }
}

fn center_json(entry: &CenterCatalogEntry) -> Value {
    let center = entry.center;
    let products: Vec<Value> = entry
        .products
        .iter()
        .map(|product| {
            json!({
                "product_type": product.product_type.code(),
                "solution_class": catalog::product_solution_class(center, product.product_type)
                    .ok()
                    .map(|class| class.code()),
                "token": product.token,
                "layout": layout_code(product.layout),
                "span": product.span,
                "default_sample": product.default_sample,
                "compression": product.compression.as_str(),
            })
        })
        .collect();
    json!({
        "center": entry.center.code(),
        "code": entry.code,
        "publisher": center.publisher().code(),
        "solution_class": center.solution_class().code(),
        "solution_token": center.solution_class().filename_token(),
        "prediction_horizon_days": center.prediction_horizon_days(),
        "protocol": entry.protocol.as_str(),
        "host": entry.host,
        "root_url": entry.root_url,
        "issues": entry.issues,
        "products": products,
    })
}

fn space_weather_from_c(fn_name: &str, value: u32) -> Result<SpaceWeatherProduct, SidereonStatus> {
    match value {
        v if v == SidereonSpaceWeatherProduct::All as u32 => Ok(SpaceWeatherProduct::All),
        v if v == SidereonSpaceWeatherProduct::Last5Years as u32 => {
            Ok(SpaceWeatherProduct::Last5Years)
        }
        _ => Err(crate::extra_invalid_arg(
            fn_name,
            format!("product {value} is no SidereonSpaceWeatherProduct value"),
        )),
    }
}

fn map_hgt_error(fn_name: &str, error: HgtConversionError) -> SidereonStatus {
    let value = match error {
        HgtConversionError::BadLength { expected, got } => {
            json!({"kind": "bad_length", "expected": expected, "got": got})
        }
        HgtConversionError::InvalidTileIndex {
            lat_index,
            lon_index,
        } => json!({"kind": "invalid_tile_index", "lat_index": lat_index, "lon_index": lon_index}),
    };
    record_engine_error(SidereonEngineErrorFamily::Catalog, fn_name, value);
    set_last_error(format!("{fn_name}: {error}"));
    SidereonStatus::InvalidArgument
}

unsafe fn available_issues_from_c(
    fn_name: &str,
    issues: *const SidereonUltraIssue,
    count: usize,
) -> Result<Option<Vec<UltraIssue>>, SidereonStatus> {
    optional_list(issues, count, fn_name, "available_issues")?
        .map(|issues| {
            issues
                .iter()
                .map(|issue| {
                    let date = date_from_c(fn_name, issue.year, issue.month, issue.day)?;
                    let time = fixed_text_from_c(fn_name, "available_issues.issue", &issue.issue)?;
                    UltraIssue::new(date, &time).map_err(|error| map_catalog_error(fn_name, error))
                })
                .collect()
        })
        .transpose()
}

/// Copy the whole product catalog as a JSON object.
///
/// `centers` has one object per analysis center: its code `center` and `code`,
/// `publisher`, `solution_class`, `solution_token` (the token of a long file name
/// or null), `prediction_horizon_days` (or null), `protocol`, `host`, `root_url`,
/// `issues` (HHMM, empty for daily products) and `products`, each with
/// `product_type`, `solution_class`, `token`, `layout`, `span`, `default_sample`
/// and `compression`. `product_types` has the `content_code`, `extension` and
/// `filename_kind` ("sampled" or "nav") of every product type. `no_open_mirrors`
/// has the pairs of `center` and `product_type` that sidereon_data_open_mirror
/// refuses.
///
/// The output uses the variable-length byte contract and is not null-terminated.
///
/// Safety: no input pointers; out must point to out_len bytes or be NULL
/// when out_len is 0; out_written and out_required must point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_data_catalog_json(
    out: *mut u8,
    out_len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_data_catalog_json";
    clear_outputs!([out_written, out_required; out => out_len], []);
    write_json(OP, out, out_len, out_written, out_required, || {
        let product_types: Vec<Value> = catalog::product_types()
            .iter()
            .map(|entry| {
                json!({
                    "product_type": entry.product_type.code(),
                    "content_code": entry.content_code,
                    "extension": entry.extension,
                    "filename_kind": match entry.kind {
                        ProductFilenameKind::Sampled => "sampled",
                        ProductFilenameKind::Nav => "nav",
                    },
                })
            })
            .collect();
        let withheld: Vec<Value> = catalog::no_open_mirrors()
            .iter()
            .map(|entry| json!({"center": entry.center, "product_type": entry.product_type}))
            .collect();
        Ok(json!({
            "centers": catalog::catalog().iter().map(center_json).collect::<Vec<_>>(),
            "product_types": product_types,
            "no_open_mirrors": withheld,
        }))
    })
}

/// Copy the catalog entry of one analysis center, the object that `centers` of
/// sidereon_data_catalog_json has for it.
///
/// The output uses the variable-length byte contract and is not null-terminated.
///
/// Safety: text arguments must be null-terminated UTF-8; out must point to out_len bytes or be NULL
/// when out_len is 0; out_written and out_required must point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_data_center_catalog_json(
    center: *const c_char,
    out: *mut u8,
    out_len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_data_center_catalog_json";
    clear_outputs!([out_written, out_required; out => out_len], [],
        [crate::text_ranges(ANALYSIS_CENTER_C_BYTES, [center])]);
    write_json(OP, out, out_len, out_written, out_required, || {
        let center = center_from_c(OP, "center", center)?;
        let entry = catalog::center_catalog(center).ok_or_else(|| {
            crate::extra_invalid_arg(OP, format!("{} is not in the catalog", center.code()))
        })?;
        Ok(center_json(entry))
    })
}

/// Check that a product of a center has an open mirror. Both arguments are codes
/// as `sidereon_data_catalog_json` lists them, and a center outside the catalog
/// is accepted: a pair of `no_open_mirrors` returns
/// SIDEREON_STATUS_INVALID_ARGUMENT with the reason, every other pair
/// SIDEREON_STATUS_OK.
///
/// Safety: center and product_type must be null-terminated UTF-8.
#[no_mangle]
pub unsafe extern "C" fn sidereon_data_open_mirror(
    center: *const c_char,
    product_type: *const c_char,
) -> SidereonStatus {
    const OP: &str = "sidereon_data_open_mirror";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let center = c_try!(parse_bounded_c_string(
            OP,
            "center",
            center,
            ANALYSIS_CENTER_C_BYTES
        ));
        let product_type = c_try!(parse_bounded_c_string(
            OP,
            "product_type",
            product_type,
            PRODUCT_TOKEN_C_BYTES
        ));
        match catalog::open_mirror_code(&center, &product_type) {
            Ok(()) => SidereonStatus::Ok,
            Err(error) => map_catalog_error(OP, error),
        }
    })
}

/// Copy the issues of an ultra-rapid orbit at or before a UTC time as a JSON
/// array of objects with `date` (YYYY-MM-DD) and `issue` (HHMM), newest first.
///
/// The output uses the variable-length byte contract and is not null-terminated.
///
/// Safety: text arguments must be null-terminated UTF-8; out must point to out_len bytes or be NULL
/// when out_len is 0; out_written and out_required must point to size_t values.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_data_ultra_issue_candidates_json(
    center: *const c_char,
    year: i32,
    month: u8,
    day: u8,
    hour: u8,
    minute: u8,
    second: u8,
    out: *mut u8,
    out_len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_data_ultra_issue_candidates_json";
    clear_outputs!([out_written, out_required; out => out_len], [],
        [crate::text_ranges(ANALYSIS_CENTER_C_BYTES, [center])]);
    write_json(OP, out, out_len, out_written, out_required, || {
        let center = center_from_c(OP, "center", center)?;
        let target = date_time_from_c(
            OP,
            [
                year,
                month.into(),
                day.into(),
                hour.into(),
                minute.into(),
                second.into(),
            ],
        )?;
        let issues = catalog::ultra_issue_candidates(center, target)
            .map_err(|error| map_catalog_error(OP, error))?;
        Ok(issues
            .iter()
            .map(|issue| json!({"date": date_text(issue.date), "issue": issue.issue}))
            .collect())
    })
}

/// Copy the latest ultra-rapid orbit of a center at or before a UTC time as a
/// JSON object with `center`, `date`, `sample`, `issue`, `filename` and `url`.
///
/// sample NULL takes the default of the catalog. available_issues lists the issues
/// that an archive has; NULL takes the newest one of the schedule, and an empty
/// list is refused.
///
/// The output uses the variable-length byte contract and is not null-terminated.
///
/// Safety: text arguments must be null-terminated UTF-8; available_issues must be NULL or
/// point to available_issue_count entries; out must point to out_len bytes or be NULL
/// when out_len is 0; out_written and out_required must point to size_t values.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_data_latest_ultra_sp3_json(
    center: *const c_char,
    year: i32,
    month: u8,
    day: u8,
    hour: u8,
    minute: u8,
    second: u8,
    sample: *const c_char,
    available_issues: *const SidereonUltraIssue,
    available_issue_count: usize,
    out: *mut u8,
    out_len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_data_latest_ultra_sp3_json";
    clear_outputs!([out_written, out_required; out => out_len], [available_issues => available_issue_count],
    [
        crate::text_ranges(ANALYSIS_CENTER_C_BYTES, [center]),
        crate::text_ranges(PRODUCT_TOKEN_C_BYTES, [sample])
    ]);
    write_json(OP, out, out_len, out_written, out_required, || {
        let center = center_from_c(OP, "center", center)?;
        let target = date_time_from_c(
            OP,
            [
                year,
                month.into(),
                day.into(),
                hour.into(),
                minute.into(),
                second.into(),
            ],
        )?;
        let sample = optional_token(OP, "sample", sample)?;
        let available = available_issues_from_c(OP, available_issues, available_issue_count)?;
        let spec =
            catalog::latest_ops_ultra_sp3(center, target, sample.as_deref(), available.as_deref())
                .map_err(|error| map_catalog_error(OP, error))?;
        spec_json(OP, &spec)
    })
}

/// Copy the places where one issue of an ultra-rapid orbit may be stored, in the
/// order to try them, as a JSON array of objects with `pattern`, `span`, `sample`,
/// `filename`, `url` and `compression`.
///
/// The output uses the variable-length byte contract and is not null-terminated.
///
/// Safety: text arguments must be null-terminated UTF-8; out must point to out_len bytes or be NULL
/// when out_len is 0; out_written and out_required must point to size_t values.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_data_ultra_sp3_locations_json(
    center: *const c_char,
    year: i32,
    month: u8,
    day: u8,
    issue: *const c_char,
    out: *mut u8,
    out_len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_data_ultra_sp3_locations_json";
    clear_outputs!([out_written, out_required; out => out_len], [],
    [
        crate::text_ranges(ANALYSIS_CENTER_C_BYTES, [center]),
        crate::text_ranges(PRODUCT_TOKEN_C_BYTES, [issue])
    ]);
    write_json(OP, out, out_len, out_written, out_required, || {
        let center = center_from_c(OP, "center", center)?;
        let date = date_from_c(OP, year, month, day)?;
        let issue = parse_bounded_c_string(OP, "issue", issue, PRODUCT_TOKEN_C_BYTES)?;
        let places = catalog::ultra_sp3_locations(center, date, &issue)
            .map_err(|error| map_catalog_error(OP, error))?;
        Ok(places
            .iter()
            .map(|place| {
                json!({
                    "pattern": place.pattern,
                    "span": place.span,
                    "sample": place.sample,
                    "filename": place.filename,
                    "url": place.url,
                    "compression": place.compression.as_str(),
                })
            })
            .collect())
    })
}

/// Copy the dates of ionosphere maps to try for a date as a JSON array of
/// YYYY-MM-DD texts, newest first: the date itself, moved by
/// sidereon_data_predicted_day_offset, and lookback days before it.
///
/// The output uses the variable-length byte contract and is not null-terminated.
///
/// Safety: text arguments must be null-terminated UTF-8; out must point to out_len bytes or be NULL
/// when out_len is 0; out_written and out_required must point to size_t values.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_data_gim_date_candidates_json(
    center: *const c_char,
    year: i32,
    month: u8,
    day: u8,
    lookback: u32,
    out: *mut u8,
    out_len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_data_gim_date_candidates_json";
    clear_outputs!([out_written, out_required; out => out_len], [],
        [crate::text_ranges(ANALYSIS_CENTER_C_BYTES, [center])]);
    write_json(OP, out, out_len, out_written, out_required, || {
        let center = center_from_c(OP, "center", center)?;
        let date = date_from_c(OP, year, month, day)?;
        let dates = catalog::gim_date_candidates(center, date, lookback)
            .map_err(|error| map_catalog_error(OP, error))?;
        Ok(dates.into_iter().map(date_text).collect())
    })
}

/// Write the days between the day a predicted map of the center is made for and
/// the date in its file name: 1 for the two-day prediction, 0 for every other
/// center.
///
/// Safety: center must be null-terminated UTF-8; out_days must be writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_data_predicted_day_offset(
    center: *const c_char,
    out_days: *mut i64,
) -> SidereonStatus {
    const OP: &str = "sidereon_data_predicted_day_offset";
    clear_outputs!(
        [out_days],
        [],
        [crate::text_ranges(ANALYSIS_CENTER_C_BYTES, [center])]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_days, OP, "out_days"));
        let center: AnalysisCenter = c_try!(center_from_c(OP, "center", center));
        *out = catalog::predicted_day_offset(center);
        SidereonStatus::Ok
    })
}

/// Copy the objects of an archive listing as a JSON array, each with `path` and
/// `observed_at` (the time as the archive writes it, or null). A body of no known
/// listing format is refused.
///
/// The output uses the variable-length byte contract and is not null-terminated.
///
/// Safety: text arguments must be null-terminated UTF-8; out must point to out_len bytes or be NULL
/// when out_len is 0; out_written and out_required must point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_data_parse_archive_listing_json(
    listing_body: *const c_char,
    out: *mut u8,
    out_len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_data_parse_archive_listing_json";
    clear_outputs!([out_written, out_required; out => out_len], [],
        [crate::text_ranges(LISTING_C_BYTES, [listing_body])]);
    write_json(OP, out, out_len, out_written, out_required, || {
        let objects = listing_from_c(OP, listing_body)?;
        Ok(objects
            .iter()
            .map(|object| json!({"path": object.path, "observed_at": object.observed_at}))
            .collect())
    })
}

/// Find the first of several products, in their order, that an archive listing
/// has. *out_found is false when the listing has none of them, and *out_index is
/// 0 then. An empty list of products is refused.
///
/// Safety: identities must point to identity_count entries; listing_body must be
/// null-terminated UTF-8; out_found and out_index must be writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_data_resolve_first_published(
    identities: *const SidereonProductIdentity,
    identity_count: usize,
    listing_body: *const c_char,
    out_found: *mut bool,
    out_index: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_data_resolve_first_published";
    clear_outputs!(
        [out_found, out_index],
        [identities => identity_count],
        [crate::text_ranges(LISTING_C_BYTES, [listing_body])]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let found = c_try!(require_out(out_found, OP, "out_found"));
        let index = c_try!(require_out(out_index, OP, "out_index"));
        let identities = c_try!(crate::require_filled_slice(
            identities,
            identity_count,
            OP,
            "identities"
        ));
        let mut candidates = Vec::with_capacity(identities.len());
        for identity in identities {
            let identity = c_try!(identity_from_c(OP, identity));
            // The identity of a product with one issue a day states "0000";
            // the catalog takes no issue for it.
            let one_issue = catalog::center_catalog(identity.analysis_center)
                .is_some_and(|center| center.issues.is_empty());
            let issue = identity
                .issue
                .as_deref()
                .filter(|issue| !(one_issue && *issue == "0000"));
            candidates.push(c_try!(catalog::product(
                identity.analysis_center,
                identity.family,
                identity.date,
                Some(&identity.sample),
                issue,
            )
            .map_err(|error| map_catalog_error(OP, error))));
        }
        let objects = c_try!(listing_from_c(OP, listing_body));
        let place = c_try!(catalog::resolve_first_published(&candidates, &objects)
            .map_err(|error| map_catalog_error(OP, error)));
        *found = place.is_some();
        *index = place.unwrap_or(0);
        SidereonStatus::Ok
    })
}

/// Write the whole minutes from the nominal time of an issue to a UTC time;
/// negative for an issue in the future. year, month, day and issue are those of
/// sidereon_data_newest_published_product_json.
///
/// Safety: issue must be null-terminated UTF-8; out_minutes must be writable.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_data_published_issue_age_minutes(
    year: i32,
    month: u8,
    day: u8,
    issue: *const c_char,
    now_year: i32,
    now_month: u8,
    now_day: u8,
    now_hour: u8,
    now_minute: u8,
    now_second: u8,
    out_minutes: *mut i64,
) -> SidereonStatus {
    const OP: &str = "sidereon_data_published_issue_age_minutes";
    clear_outputs!(
        [out_minutes],
        [],
        [crate::text_ranges(PRODUCT_TOKEN_C_BYTES, [issue])]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_minutes, OP, "out_minutes"));
        let published = PublishedProduct {
            date: c_try!(date_from_c(OP, year, month, day)),
            issue: c_try!(parse_bounded_c_string(
                OP,
                "issue",
                issue,
                PRODUCT_TOKEN_C_BYTES
            )),
            filename: String::new(),
            observed_at: None,
        };
        let now = c_try!(date_time_from_c(
            OP,
            [
                now_year,
                now_month.into(),
                now_day.into(),
                now_hour.into(),
                now_minute.into(),
                now_second.into(),
            ],
        ));
        *out = c_try!(catalog::published_issue_age_minutes(&published, now)
            .map_err(|error| map_catalog_error(OP, error)));
        SidereonStatus::Ok
    })
}

/// Copy the file name and address of the daily observations of a station as a
/// JSON object with `station`, `date`, `sample`, `filename`, `url` and `protocol`.
/// station is the long name of nine characters, as WTZR00DEU; sample NULL takes the
/// default of the engine.
///
/// The output uses the variable-length byte contract and is not null-terminated.
///
/// Safety: text arguments must be null-terminated UTF-8; out must point to out_len bytes or be NULL
/// when out_len is 0; out_written and out_required must point to size_t values.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_data_station_observations_json(
    station: *const c_char,
    year: i32,
    month: u8,
    day: u8,
    sample: *const c_char,
    out: *mut u8,
    out_len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_data_station_observations_json";
    clear_outputs!([out_written, out_required; out => out_len], [],
    [
        crate::text_ranges(CATALOG_NAME_C_BYTES, [station]),
        crate::text_ranges(PRODUCT_TOKEN_C_BYTES, [sample])
    ]);
    write_json(OP, out, out_len, out_written, out_required, || {
        let station = parse_bounded_c_string(OP, "station", station, CATALOG_NAME_C_BYTES)?;
        let date = date_from_c(OP, year, month, day)?;
        let sample = optional_token(OP, "sample", sample)?;
        let refused = |error| map_catalog_error(OP, error);
        let spec = catalog::station_obs(&station, date, sample.as_deref()).map_err(refused)?;
        Ok(json!({
            "station": spec.station,
            "date": date_text(spec.date),
            "sample": spec.sample,
            "filename": spec.canonical_filename().map_err(refused)?,
            "url": spec.archive_url().map_err(refused)?,
            "protocol": catalog::station_obs_protocol().as_str(),
        }))
    })
}

/// Copy the file name and address of a space weather file as a JSON object with
/// `code`, `filename`, `url`, `cache_relpath` and `source` (`protocol`, `host`,
/// `compression`, `root_url`). product is a SidereonSpaceWeatherProduct value.
///
/// The output uses the variable-length byte contract and is not null-terminated.
///
/// Safety: no input pointers; out must point to out_len bytes or be NULL
/// when out_len is 0; out_written and out_required must point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_data_space_weather_json(
    product: u32,
    out: *mut u8,
    out_len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_data_space_weather_json";
    clear_outputs!([out_written, out_required; out => out_len], []);
    write_json(OP, out, out_len, out_written, out_required, || {
        let product = space_weather_from_c(OP, product)?;
        let source = catalog::space_weather_source_entry();
        Ok(json!({
            "code": product.code(),
            "filename": catalog::space_weather_filename(product),
            "url": catalog::space_weather_archive_url(product),
            "cache_relpath": catalog::space_weather_cache_relpath(product),
            "source": source_json(
                source.protocol,
                source.host,
                source.compression,
                source.root_url,
            ),
        }))
    })
}

/// Copy the names and address of a terrain tile of one degree as a JSON object:
/// `tile_id` (as N46E007), `band`, `url` of the SRTM tile, `dted_filename`,
/// `dted_block_dir`, `dted_cache_relpath` and `source` (`protocol`, `host`,
/// `compression`, `root_url`). lat_index and lon_index are the whole degrees of the
/// south-west corner.
///
/// The output uses the variable-length byte contract and is not null-terminated.
///
/// Safety: no input pointers; out must point to out_len bytes or be NULL
/// when out_len is 0; out_written and out_required must point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_data_terrain_tile_json(
    lat_index: i32,
    lon_index: i32,
    out: *mut u8,
    out_len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_data_terrain_tile_json";
    clear_outputs!([out_written, out_required; out => out_len], []);
    write_json(OP, out, out_len, out_written, out_required, || {
        let refused = |error| map_catalog_error(OP, error);
        let source = catalog::skadi_source_entry();
        Ok(json!({
            "tile_id": catalog::skadi_tile_id(lat_index, lon_index).map_err(refused)?,
            "band": catalog::skadi_band(lat_index).map_err(refused)?,
            "url": catalog::skadi_archive_url(lat_index, lon_index).map_err(refused)?,
            "dted_filename": catalog::dted_tile_filename(lat_index, lon_index).map_err(refused)?,
            "dted_block_dir": catalog::dted_block_dir(lat_index, lon_index).map_err(refused)?,
            "dted_cache_relpath": catalog::dted_cache_relpath(lat_index, lon_index)
                .map_err(refused)?,
            "source": source_json(
                source.protocol,
                source.host,
                source.compression,
                source.root_url,
            ),
        }))
    })
}

/// Write the terrain tile that a point is on, from its latitude and longitude in
/// degrees.
///
/// Safety: out_lat_index and out_lon_index must be writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_data_terrain_tile_index(
    lat_deg: f64,
    lon_deg: f64,
    out_lat_index: *mut i32,
    out_lon_index: *mut i32,
) -> SidereonStatus {
    const OP: &str = "sidereon_data_terrain_tile_index";
    clear_outputs!([out_lat_index, out_lon_index], []);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let lat = c_try!(require_out(out_lat_index, OP, "out_lat_index"));
        let lon = c_try!(require_out(out_lon_index, OP, "out_lon_index"));
        let index = catalog::terrain_tile_index(lat_deg, lon_deg);
        (*lat, *lon) = c_try!(index.map_err(|error| map_catalog_error(OP, error)));
        SidereonStatus::Ok
    })
}

/// Write the tile of an SRTM tile identifier as N46E007.
///
/// Safety: tile_id must be null-terminated UTF-8; out_lat_index and out_lon_index must be writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_data_parse_terrain_tile_id(
    tile_id: *const c_char,
    out_lat_index: *mut i32,
    out_lon_index: *mut i32,
) -> SidereonStatus {
    const OP: &str = "sidereon_data_parse_terrain_tile_id";
    clear_outputs!(
        [out_lat_index, out_lon_index],
        [],
        [crate::text_ranges(CATALOG_NAME_C_BYTES, [tile_id])]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let lat = c_try!(require_out(out_lat_index, OP, "out_lat_index"));
        let lon = c_try!(require_out(out_lon_index, OP, "out_lon_index"));
        let id = c_try!(parse_bounded_c_string(
            OP,
            "tile_id",
            tile_id,
            CATALOG_NAME_C_BYTES
        ));
        let index = catalog::parse_skadi_tile_id(&id);
        (*lat, *lon) = c_try!(index.map_err(|error| map_catalog_error(OP, error)));
        SidereonStatus::Ok
    })
}

/// Convert the uncompressed bytes of an SRTM tile (HGT, one arc second, 3601 by
/// 3601 heights) to a DTED tile. Missing heights stay missing. The result has
/// 25981042 bytes.
///
/// The output uses the variable-length byte contract and is not null-terminated.
///
/// Safety: hgt must point to hgt_len bytes; out must point to out_len bytes or be NULL
/// when out_len is 0; out_written and out_required must point to size_t values.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_data_hgt_to_dted(
    lat_index: i32,
    lon_index: i32,
    hgt: *const u8,
    hgt_len: usize,
    out: *mut u8,
    out_len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_data_hgt_to_dted";
    clear_outputs!([out_written, out_required; out => out_len], [hgt => hgt_len]);
    write_bytes(OP, out, out_len, out_written, out_required, || {
        let hgt = require_slice(hgt, hgt_len, OP, "hgt")?;
        catalog::hgt_to_dted(lat_index, lon_index, hgt).map_err(|error| map_hgt_error(OP, error))
    })
}

/// Copy the SHA-256 of a product identity as 64 hexadecimal digits, the one a
/// commit record has.
///
/// The output uses the variable-length byte contract and is not null-terminated.
///
/// Safety: identity must point to an initialized SidereonProductIdentity; out must point to out_len bytes or be NULL
/// when out_len is 0; out_written and out_required must point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_exact_cache_identity_sha256(
    identity: *const SidereonProductIdentity,
    out: *mut u8,
    out_len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_exact_cache_identity_sha256";
    clear_outputs!([out_written, out_required; out => out_len], [identity]);
    write_bytes(OP, out, out_len, out_written, out_required, || {
        let identity = identity_from_c(OP, require_ref(identity, OP, "identity")?)?;
        exact_cache::identity_sha256(&identity)
            .map(String::into_bytes)
            .map_err(|error| map_cache_error(OP, error))
    })
}

/// Copy the commit record that ties the bytes of a cache entry to its product
/// identity, for a program that stores the entry itself. entry_id has 32 lower-case
/// hexadecimal digits and must be new for every entry; source is a
/// SidereonDistributionSource value.
///
/// The output uses the variable-length byte contract and is not null-terminated.
///
/// Safety: identity must point to an initialized SidereonProductIdentity; entry_id
/// must be null-terminated UTF-8; every byte pointer must point to its number of
/// bytes or be NULL when that is 0; out must point to out_len bytes or be NULL
/// when out_len is 0; out_written and out_required must point to size_t values.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_exact_cache_build_commit_record(
    identity: *const SidereonProductIdentity,
    source: u32,
    entry_id: *const c_char,
    product: *const u8,
    product_len: usize,
    archive: *const u8,
    archive_len: usize,
    provenance: *const u8,
    provenance_len: usize,
    out: *mut u8,
    out_len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_exact_cache_build_commit_record";
    clear_outputs!([out_written, out_required; out => out_len], [
            identity,
            product => product_len,
            archive => archive_len,
            provenance => provenance_len
        ],
        [crate::text_ranges(CATALOG_NAME_C_BYTES, [entry_id])]);
    write_bytes(OP, out, out_len, out_written, out_required, || {
        let identity = identity_from_c(OP, require_ref(identity, OP, "identity")?)?;
        let source = source_from_c(OP, "source", source)?;
        let entry_id = parse_bounded_c_string(OP, "entry_id", entry_id, CATALOG_NAME_C_BYTES)?;
        exact_cache::build_commit_record(
            &identity,
            source,
            &entry_id,
            require_slice(product, product_len, OP, "product")?,
            require_slice(archive, archive_len, OP, "archive")?,
            require_slice(provenance, provenance_len, OP, "provenance")?,
        )
        .map_err(|error| map_cache_error(OP, error))
    })
}

/// Check that a commit record and the bytes of an entry belong to a product
/// identity and a distribution source, and write what the record holds. A record
/// that does not match is refused, and *out_commit stays zeroed.
///
/// Safety: identity must point to an initialized SidereonProductIdentity; every
/// byte pointer must point to its number of bytes or be NULL when that is 0;
/// out_commit must be writable.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_exact_cache_verify_commit_record(
    identity: *const SidereonProductIdentity,
    source: u32,
    record: *const u8,
    record_len: usize,
    product: *const u8,
    product_len: usize,
    archive: *const u8,
    archive_len: usize,
    provenance: *const u8,
    provenance_len: usize,
    out_commit: *mut SidereonExactCacheCommit,
) -> SidereonStatus {
    const OP: &str = "sidereon_exact_cache_verify_commit_record";
    clear_outputs!(
        [out_commit],
        [
            identity,
            record => record_len,
            product => product_len,
            archive => archive_len,
            provenance => provenance_len
        ]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_commit, OP, "out_commit"));
        let identity = c_try!(require_ref(identity, OP, "identity"));
        let identity = c_try!(identity_from_c(OP, identity));
        let core_source = c_try!(source_from_c(OP, "source", source));
        let commit = c_try!(exact_cache::verify_commit_record(
            &identity,
            core_source,
            c_try!(require_slice(record, record_len, OP, "record")),
            c_try!(require_slice(product, product_len, OP, "product")),
            c_try!(require_slice(archive, archive_len, OP, "archive")),
            c_try!(require_slice(provenance, provenance_len, OP, "provenance")),
        )
        .map_err(|error| map_cache_error(OP, error)));
        let digests = &commit.digests;
        *out = SidereonExactCacheCommit {
            entry_id: c_try!(fixed_text(OP, "entry_id", &commit.entry_id)),
            distribution_source: source,
            identity_sha256: c_try!(fixed_text(OP, "identity_sha256", &digests.identity_sha256)),
            product_sha256: c_try!(fixed_text(OP, "product_sha256", &digests.product_sha256)),
            product_byte_length: digests.product_byte_length,
            archive_sha256: c_try!(fixed_text(OP, "archive_sha256", &digests.archive_sha256)),
            archive_byte_length: digests.archive_byte_length,
            provenance_sha256: c_try!(fixed_text(
                OP,
                "provenance_sha256",
                &digests.provenance_sha256
            )),
            provenance_byte_length: digests.provenance_byte_length,
        };
        SidereonStatus::Ok
    })
}
